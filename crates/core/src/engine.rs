//! The built-in player: librespot fetches and decodes Spotify's own streams,
//! [`Output`] plays them, and Spotidwid decides what comes next (`queue.rs`).
//!
//! A song is decoded some seconds before it is heard. So when the player is
//! done with one it's given the next while the first is still playing, and the
//! output joins the two. What's shown goes by what is heard: the queue moves on
//! when the next song starts, not when the player gets it.
use crate::analysis::Analyzer;
use crate::auth::Grant;
use crate::eq::Equalizer;
use crate::events::{Event, Events};
use crate::listen::SAMPLE_RATE;
use crate::output::{Feed, Follow, Now, Output, Place, Told, SOON};
use crate::queue::{Item, List, Queue, Repeat, Snapshot};
use anyhow::{anyhow, Context, Result};
use librespot_core::{authentication::Credentials, cache::Cache, config::SessionConfig, session::Session, SpotifyUri};
use librespot_playback::{
    config::{Bitrate, PlayerConfig},
    mixer::NoOpVolume,
    player::{Player, PlayerEvent, PlayerEventChannel},
};
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    pub ready: bool,
    /// Playing, or asked to play (the button shows pause).
    pub playing: bool,
    /// Asked to play, but there's no sound yet (loading or buffering).
    /// The position stands still until there is.
    pub buffering: bool,
    pub position_ms: u32,
    /// How long until the position is heard, and starts to move.
    pub lead_ms: u32,
    pub item: Option<Item>,
    pub volume: f64,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub bitrate: u16,
}

/// What can be chosen in Settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub kbps: u16,
    /// Every song about as loud as the others.
    pub levelling: bool,
    /// For how many seconds one song runs into the next.
    pub crossfade: f32,
}

/// The longest crossfade, in seconds.
pub const MOST_CROSSFADE: f32 = 12.0;

/// The clock may be this far off, in ms, before the app hears about it.
const DRIFT: i64 = 60;

/// After this many songs in a row that won't play, playback stops instead of
/// racing through the rest of the list.
const GIVE_UP: u32 = 10;

/// The song that was given to the player to come after the one that's heard.
struct Next {
    load: u64,
    item: Item,
    /// The player has decoded it to its end, too.
    done: bool,
}

/// What was asked of the player, and what's heard of that.
#[derive(Default)]
struct Flow {
    /// The button shows pause.
    playing: bool,
    /// The last thing asked of the player.
    asked: Place,
    /// The number of the song that's heard, and whether the player has
    /// decoded it to its end.
    now: u64,
    done: bool,
    next: Option<Next>,
    /// A song that couldn't be loaded ahead of time. It gets another chance when it's its turn.
    refused: Option<u64>,
    /// Where the song is to start, until it is heard.
    waits: Option<u32>,
    /// There should be sound by now, but there isn't.
    late: bool,
    /// The list ended, so Play has to load the song again.
    stopped: bool,
    /// The position the app was told last, and when that was or will be true.
    said: Option<(u32, Instant)>,
}

pub struct Engine {
    me: Weak<Self>,
    session: Mutex<Session>,
    /// What can't be chosen.
    config: PlayerConfig,
    /// Held while reconnecting, so it happens once however many ask for it.
    reconnecting: tokio::sync::Mutex<()>,
    player: Mutex<Option<Arc<Player>>>,
    output: Output,
    volume: Mutex<f64>,
    options: Mutex<Options>,
    /// Locked before the queue where both are needed.
    flow: Mutex<Flow>,
    pub queue: Mutex<Queue>,
    events: Events,
    analyzer: Arc<Analyzer>,
    grant: Arc<Grant>,
    cache_dir: PathBuf,
    /// Songs in a row that wouldn't play.
    failures: AtomicU32,
    /// Pause when the song playing has ended (the sleep timer).
    pause_after: AtomicBool,
    /// Not shut down: after that, nothing more is said about this player.
    open: Arc<AtomicBool>,
    /// Songs whose whole-file waveform is being measured.
    measuring: Mutex<HashSet<String>>,
    /// The thread that plays the sound starts tasks, too.
    runtime: tokio::runtime::Handle,
}

fn bitrate(kbps: u16) -> Bitrate {
    match kbps {
        96 => Bitrate::Bitrate96,
        160 => Bitrate::Bitrate160,
        _ => Bitrate::Bitrate320,
    }
}

async fn connect(grant: &Grant, cache_dir: &Path) -> Result<Session> {
    let token = grant.token().await.context("playback isn't signed in")?;
    let cache = Cache::new(None::<PathBuf>, None, Some(cache_dir.join("audio")), Some(2 * 1024 * 1024 * 1024)).ok();
    let config = SessionConfig { device_id: device_id(cache_dir), ..SessionConfig::default() };
    let session = Session::new(config, cache);
    if let Err(e) = session.connect(Credentials::with_access_token(token), false).await {
        // It may be the token: the next try gets a new one.
        grant.invalidate();
        return Err(anyhow!("Spotify refused the playback session: {e}"));
    }
    Ok(session)
}

fn device_id(dir: &Path) -> String {
    let path = dir.join("device-id");
    if let Ok(id) = std::fs::read_to_string(&path) {
        if !id.trim().is_empty() {
            return id.trim().to_string();
        }
    }
    let id: String = (0..40).map(|_| format!("{:x}", rand::random::<u8>() % 16)).collect();
    let _ = std::fs::write(&path, &id);
    id
}

/// Songs that follow one another on an album belong together, so they don't run
/// into each other.
fn belong_together(a: &Item, b: &Item) -> bool {
    a.album.as_ref().zip(b.album.as_ref()).is_some_and(|(a, b)| !a.id.is_empty() && a.id == b.id)
}

/// A place in the song that there certainly is, however exact its length is known.
fn within(item: &Item, ms: u32) -> u32 {
    if item.duration_ms == 0 { ms } else { ms.min(item.duration_ms.saturating_sub(1000)) }
}

/// How loud the slider at `volume` is. Halfway sounds about half as loud.
fn loudness(volume: f64) -> f32 {
    (volume * volume) as f32
}

impl Engine {
    pub async fn start(events: Events, grant: Arc<Grant>, analyzer: Arc<Analyzer>, eq: Arc<Equalizer>, cache_dir: PathBuf, options: Options, volume: f64) -> Result<Arc<Self>> {
        let session = connect(&grant, &cache_dir).await?;
        Ok(Self::new(session, PlayerConfig::default(), events, grant, analyzer, cache_dir, options, volume, |tell| Output::new(eq, tell)))
    }

    #[allow(clippy::too_many_arguments)]
    fn new(session: Session, config: PlayerConfig, events: Events, grant: Arc<Grant>, analyzer: Arc<Analyzer>, cache_dir: PathBuf, options: Options, volume: f64, output: impl FnOnce(Box<dyn Fn(Told) + Send>) -> Output) -> Arc<Self> {
        let open = Arc::new(AtomicBool::new(true));
        let events: Events = {
            let open = open.clone();
            Arc::new(move |event| {
                if open.load(Ordering::Relaxed) {
                    events(event);
                }
            })
        };
        let engine = Arc::new_cyclic(|me: &Weak<Self>| {
            let engine = me.clone();
            let output = output(Box::new(move |told| {
                if let Some(engine) = engine.upgrade() {
                    engine.hear(told);
                }
            }));
            output.set_volume(loudness(volume));
            output.set_blend(options.crossfade);
            analyzer.listen_to(output.ring().clone());
            Self {
                me: me.clone(),
                session: Mutex::new(session),
                config,
                reconnecting: tokio::sync::Mutex::new(()),
                player: Mutex::new(None),
                output,
                volume: Mutex::new(volume),
                options: Mutex::new(options),
                flow: Mutex::default(),
                queue: Mutex::new(Queue::default()),
                events,
                analyzer,
                grant,
                cache_dir,
                failures: AtomicU32::new(0),
                pause_after: AtomicBool::new(false),
                open,
                measuring: Mutex::default(),
                runtime: tokio::runtime::Handle::current(),
            }
        });
        engine.make_player(0);
        engine
    }

    /// A player with the options as they are now, in place of the one there
    /// was, which has been given `loads` songs.
    fn make_player(&self, loads: u64) {
        let options = *self.options.lock();
        let config = PlayerConfig { bitrate: bitrate(options.kbps), normalisation: options.levelling, ..self.config.clone() };
        let analyzer = self.analyzer.clone();
        let says = Arc::new(Mutex::new(None));
        let feed = Feed::new(&self.output, says.clone(), loads, Box::new(move |uri, at, frames| analyzer.measure(&uri_id(uri), at, frames)));
        let player = Player::new(config, self.session(), Box::new(NoOpVolume), move || Box::new(feed));
        *says.lock() = Some(player.get_player_event_channel());
        self.listen(player.get_player_event_channel(), loads);
        let old = self.player.lock().replace(player);
        // This waits until it's done with whatever it's doing.
        std::thread::spawn(move || drop(old));
    }

    fn listen(&self, mut events: PlayerEventChannel, loads: u64) {
        let engine = self.me.clone();
        self.runtime.spawn(async move {
            let mut follow = Follow::new(loads);
            while let Some(event) = events.recv().await {
                let Some(engine) = engine.upgrade() else { break };
                follow.hear(&event);
                engine.handle(event, follow.place);
            }
        });
    }

    fn ask(&self, what: impl FnOnce(&Player)) {
        if let Some(player) = &*self.player.lock() {
            what(player);
        }
    }

    /// The player always plays, as far as it knows. Pausing is up to the output.
    fn load(&self, uri: SpotifyUri, position_ms: u32) {
        let album = {
            let queue = self.queue.lock();
            !queue.shuffle && queue.context_uri().is_some_and(|uri| uri.contains(":album:"))
        };
        self.ask(|player| {
            // An album in its order keeps its soft songs soft.
            player.set_auto_normalise_as_album(album);
            if position_ms > 0 {
                // If it has this song open already it would only seek, and end
                // the whole program should that fail.
                player.stop();
            }
            player.load(uri, true, position_ms);
        });
    }

    /// The player says something about what was asked of it at `place`.
    fn handle(&self, event: PlayerEvent, place: Place) {
        match event {
            PlayerEvent::TimeToPreloadNextTrack { .. } => {
                let next = self.queue.lock().peek_next();
                if let Some(uri) = next.and_then(|next| SpotifyUri::from_uri(&next.uri).ok()) {
                    self.ask(|player| player.preload(uri));
                }
            }
            PlayerEvent::EndOfTrack { .. } => self.decoded(place),
            PlayerEvent::Unavailable { track_id, .. } => self.unavailable(&uri_id(&track_id), place),
            _ => {}
        }
    }

    /// The player has decoded a song to its end.
    fn decoded(&self, place: Place) {
        let mut flow = self.flow.lock();
        if let Some(next) = flow.next.as_mut().filter(|next| next.load == place.load) {
            // The one after it has to wait until this one is heard.
            if !std::mem::replace(&mut next.done, true) {
                self.output.end(place);
            }
            return;
        }
        if place.load != flow.now || flow.done {
            return;
        }
        if place < flow.asked && flow.asked.load == flow.now {
            if let Some(ms) = flow.waits {
                // It was done with the song when it was asked to go to another place in it.
                let (item, playing) = (self.queue.lock().current().cloned(), flow.playing);
                if let Some(item) = item {
                    self.start_song(&mut flow, &item, playing, ms);
                }
                return;
            }
        }
        self.output.end(place);
        flow.done = true;
        self.load_next(&mut flow);
    }

    /// Gives the player the song after the one that's heard, once it's done with that.
    fn load_next(&self, flow: &mut Flow) {
        if !flow.done || flow.next.is_some() || flow.stopped {
            return;
        }
        let (item, together) = {
            let mut queue = self.queue.lock();
            let Some(item) = queue.peek_next() else { return };
            let together = !queue.shuffle && queue.current().is_some_and(|current| belong_together(current, &item));
            (item, together)
        };
        let Ok(uri) = SpotifyUri::from_uri(&item.uri) else { return };
        let place = Place { load: flow.asked.load + 1, seek: 0 };
        if flow.refused == Some(item.uid) || !self.output.follow(place, !together) {
            return;
        }
        flow.asked = place;
        flow.next = Some(Next { load: place.load, item, done: false });
        self.load(uri, 0);
    }

    /// The list has changed: the song given to the player may not be next any more.
    fn check_next(&self) {
        let mut flow = self.flow.lock();
        let Some(next) = &flow.next else { return self.load_next(&mut flow) };
        if self.queue.lock().peek_next().is_some_and(|item| item.uid == next.item.uid) {
            return;
        }
        let place = Place { load: flow.asked.load + 1, seek: 0 };
        // If it can be heard already, that's found out when it starts.
        if self.output.follow(place, false) {
            flow.next = None;
            self.load_next(&mut flow);
            if flow.next.is_none() {
                self.ask(|player| player.stop());
            }
        }
    }

    /// The output says what can be heard.
    fn hear(&self, told: Told) {
        match told {
            Told::Starts(place) => {
                let mut flow = self.flow.lock();
                let mut moved = false;
                if place.load != flow.now {
                    let Some(next) = flow.next.take_if(|next| next.load == place.load) else { return };
                    moved = true;
                    if !self.move_on(&mut flow, next) {
                        drop(flow);
                        self.emit_queue();
                        return self.emit_state();
                    }
                } else if flow.asked.load == flow.now && place < flow.asked {
                    return; // another place in it was asked for meanwhile
                }
                (flow.waits, flow.late) = (None, false);
                self.failures.store(0, Ordering::Relaxed);
                // It may be so short that the player is done with it already.
                self.load_next(&mut flow);
                drop(flow);
                if moved {
                    self.emit_queue();
                }
                self.emit_state();
                self.measure_wave();
            }
            Told::Stalls => {
                self.flow.lock().late = true;
                self.emit_state();
            }
            Told::Ends(place) => self.ended(place),
            Told::Plays => {
                let off = {
                    let mut flow = self.flow.lock();
                    flow.late = false;
                    let (position, _) = self.position(&flow);
                    let now = Instant::now();
                    // How long ago that was, or how long it still is until then.
                    let since = |at: Instant| (now - at).as_millis() as i64 - (at - now).as_millis() as i64;
                    flow.said.is_none_or(|(ms, at)| (i64::from(ms) + since(at) - i64::from(position)).abs() > DRIFT)
                };
                if off {
                    self.emit_state();
                }
            }
            Told::On(device) => (self.events)(Event::PlaysOn(device)),
            Told::Mute(why) => (self.events)(Event::PlayerError(format!("There's no sound: {why}"))),
        }
    }

    /// The song after the one that was heard is the one that's heard now. False
    /// if another one should have come: then that's started instead.
    fn move_on(&self, flow: &mut Flow, next: Next) -> bool {
        let right = self.queue.lock().next(true);
        (flow.now, flow.done, flow.refused) = (next.load, next.done, None);
        match right {
            Some(item) if item.uid == next.item.uid => {
                self.analyzer.show(item.track_id());
                return true;
            }
            Some(item) => {
                let playing = flow.playing;
                self.start_song(flow, &item, playing, 0);
            }
            None => self.stop(flow),
        }
        false
    }

    /// The song was heard to its end, and no other has followed.
    fn ended(&self, place: Place) {
        let pause = {
            let mut flow = self.flow.lock();
            if place.load != flow.now {
                return;
            }
            let pause = self.pause_after.swap(false, Ordering::Relaxed);
            if pause {
                flow.playing = false;
                self.output.play(false);
                self.output.hold(false);
            }
            if let Some(next) = flow.next.take() {
                // It's on its way, or waits because of the sleep timer.
                if self.move_on(&mut flow, next) {
                    (flow.waits, flow.late) = (Some(0), !pause);
                }
                drop(flow);
                self.emit_queue();
                self.emit_state();
            } else {
                drop(flow);
                self.advance(true, !pause);
            }
            pause
        };
        if pause {
            (self.events)(Event::PausedAfterSong);
        }
    }

    /// A song wouldn't load.
    fn unavailable(&self, id: &str, place: Place) {
        let (item, position_ms) = {
            let mut flow = self.flow.lock();
            if place.load != flow.asked.load {
                return;
            }
            if let Some(next) = flow.next.take_if(|next| next.item.track_id() == id) {
                // The one playing goes on, so there's time to connect again. If
                // it's the song's fault, it's skipped when its turn comes.
                if self.session().is_invalid() {
                    self.connect_again(|engine, _| engine.load_next(&mut engine.flow.lock()));
                } else {
                    flow.refused = Some(next.item.uid);
                }
                return;
            }
            // The player also says so about songs it only gets ready.
            let current = self.queue.lock().current().filter(|i| i.track_id() == id).cloned();
            let Some(it) = current.zip(flow.waits) else { return };
            it
        };
        if self.session().is_invalid() {
            // Not the song's fault either. Load it once more when it's back.
            self.connect_again(move |engine, back| {
                {
                    let mut flow = engine.flow.lock();
                    if flow.asked.load != place.load {
                        return; // something else was chosen meanwhile
                    }
                    let (playing, ms) = (flow.playing, flow.waits.unwrap_or(position_ms));
                    match back {
                        Ok(()) => engine.start_song(&mut flow, &item, playing, ms),
                        Err(e) => {
                            (engine.events)(Event::PlayerError(format!("Lost the connection to Spotify: {e:#}")));
                            engine.stop(&mut flow);
                        }
                    }
                }
                engine.emit_state();
            });
        } else if self.failures.fetch_add(1, Ordering::Relaxed) + 1 >= GIVE_UP {
            self.failures.store(0, Ordering::Relaxed);
            (self.events)(Event::PlayerError("Too many songs in a row wouldn't play, so playback stopped".into()));
            self.stop(&mut self.flow.lock());
            self.emit_state();
        } else {
            (self.events)(Event::PlayerError(format!("{} isn't available to play", item.name)));
            let playing = self.is_playing();
            self.advance(false, playing);
        }
    }

    fn connect_again(&self, then: impl FnOnce(&Self, Result<()>) + Send + 'static) {
        let Some(engine) = self.me.upgrade() else { return };
        self.runtime.spawn(async move {
            let back = engine.ensure_session().await;
            then(&engine, back);
        });
    }

    /// Measures the whole song from librespot's cache once it's downloaded,
    /// unless that's been done before.
    fn measure_wave(&self) {
        let Some((uri, track)) = self.queue.lock().current().map(|i| (i.uri.clone(), i.track_id().to_string())) else { return };
        if track.is_empty() || self.analyzer.has_full(&track) || !self.measuring.lock().insert(track.clone()) {
            return;
        }
        let Some(engine) = self.me.upgrade() else { return };
        let (session, kbps) = (self.session(), self.options.lock().kbps);
        self.runtime.spawn(async move {
            match crate::fullwave::measure(session, &uri, kbps).await {
                Ok(peaks) => {
                    engine.analyzer.set_full(&track, peaks.clone());
                    (engine.events)(Event::Waveform { track: track.clone(), peaks });
                }
                Err(e) => log::debug!("couldn't measure the waveform of {track}: {e:#}"),
            }
            engine.measuring.lock().remove(&track);
        });
    }

    /// On to the next song, playing or waiting at its start.
    fn advance(&self, auto: bool, play: bool) {
        {
            let mut flow = self.flow.lock();
            let next = self.queue.lock().next(auto);
            match next {
                Some(item) => self.start_song(&mut flow, &item, play, 0),
                None => self.stop(&mut flow),
            }
        }
        self.emit_queue();
        self.emit_state();
    }

    /// Nothing more to play. The last song stays where it is, for Play to start again.
    fn stop(&self, flow: &mut Flow) {
        self.analyzer.flush();
        self.output.play(false);
        self.output.cut(Place { load: flow.asked.load + 1, seek: 0 });
        self.ask(|player| player.stop());
        *flow = Flow { asked: flow.asked, now: flow.now, stopped: true, ..Flow::default() };
    }

    /// Where the song is, in ms, and how long until it goes on from there.
    fn position(&self, flow: &Flow) -> (u32, Duration) {
        if let Some(ms) = flow.waits {
            return (ms, SOON);
        }
        match self.output.heard() {
            Some(Now { place, at, lead }) if place.load == flow.now => ((at * 1000 / SAMPLE_RATE as u64) as u32, lead.unwrap_or(SOON)),
            // The next one has just begun, but that hasn't been said yet.
            Some(_) => (self.queue.lock().current().map_or(0, |i| i.duration_ms), Duration::ZERO),
            None => (0, Duration::ZERO),
        }
    }

    pub fn is_playing(&self) -> bool {
        self.flow.lock().playing
    }

    pub fn state(&self) -> PlayerState {
        self.say(&mut self.flow.lock())
    }

    fn say(&self, flow: &mut Flow) -> PlayerState {
        let (position_ms, lead) = self.position(flow);
        let buffering = flow.playing && flow.late;
        flow.said = (flow.playing && !buffering).then(|| (position_ms, Instant::now() + lead));
        let queue = self.queue.lock();
        PlayerState {
            ready: true,
            playing: flow.playing,
            buffering,
            position_ms,
            lead_ms: lead.as_millis() as u32,
            item: queue.current().cloned(),
            volume: *self.volume.lock(),
            shuffle: queue.shuffle,
            repeat: queue.repeat,
            bitrate: self.options.lock().kbps,
        }
    }

    pub fn emit_state(&self) {
        // One at a time, so that the last word is the right one.
        let mut flow = self.flow.lock();
        let state = self.say(&mut flow);
        (self.events)(Event::PlayerState(state));
    }

    pub fn emit_queue(&self) {
        self.check_next();
        let snapshot = self.queue.lock().snapshot();
        (self.events)(Event::Queue(snapshot));
    }

    pub fn snapshot(&self) -> Snapshot {
        self.queue.lock().snapshot()
    }

    /// Reconnects with a fresh token when Spotify has closed the session.
    pub async fn ensure_session(&self) -> Result<()> {
        if !self.session().is_invalid() {
            return Ok(());
        }
        let _turn = self.reconnecting.lock().await;
        if !self.session().is_invalid() {
            return Ok(()); // someone else just did it
        }
        let session = connect(&self.grant, &self.cache_dir).await?;
        self.ask(|player| player.set_session(session.clone()));
        *self.session.lock() = session;
        Ok(())
    }

    pub fn session(&self) -> Session {
        self.session.lock().clone()
    }

    /// Plays a song from `position_ms` on as soon as possible, instead of
    /// what's heard now. Or only gets it ready.
    fn start_song(&self, flow: &mut Flow, item: &Item, play: bool, position_ms: u32) {
        let Ok(uri) = SpotifyUri::from_uri(&item.uri) else {
            return (self.events)(Event::PlayerError(format!("Can't play {}", item.uri)));
        };
        let position_ms = within(item, position_ms);
        let place = Place { load: flow.asked.load + 1, seek: 0 };
        *flow = Flow { playing: play, asked: place, now: place.load, waits: Some(position_ms), ..Flow::default() };
        self.analyzer.show(item.track_id());
        self.output.cut(place);
        self.output.play(play);
        self.load(uri, position_ms);
    }

    pub fn play_context(&self, items: Vec<Item>, start: usize, name: Option<String>, uri: Option<String>, position_ms: u32) {
        {
            let mut flow = self.flow.lock();
            let first = self.queue.lock().play_context(items, start, name, uri);
            if let Some(item) = first {
                self.start_song(&mut flow, &item, true, position_ms);
            }
        }
        self.emit_queue();
        self.emit_state();
    }

    pub fn jump(&self, list: List, index: usize) {
        {
            let mut flow = self.flow.lock();
            let item = self.queue.lock().jump(list, index);
            if let Some(item) = item {
                self.start_song(&mut flow, &item, true, 0);
            }
        }
        self.emit_queue();
        self.emit_state();
    }

    pub fn toggle(&self) {
        if self.is_playing() {
            self.pause()
        } else {
            self.play()
        }
    }

    pub fn play(&self) {
        {
            let mut flow = self.flow.lock();
            let Some(item) = self.queue.lock().current().cloned() else { return };
            if flow.stopped {
                self.start_song(&mut flow, &item, true, 0);
            } else {
                (flow.playing, flow.late) = (true, false);
                self.output.play(true);
            }
        }
        self.emit_state();
    }

    pub fn pause(&self) {
        {
            let mut flow = self.flow.lock();
            flow.playing = false;
            self.output.play(false);
        }
        self.emit_state();
    }

    pub fn next(&self) {
        self.advance(false, true);
    }

    /// Pause when the song playing has ended (or don't).
    pub fn pause_after_song(&self, on: bool) {
        self.pause_after.store(on, Ordering::Relaxed);
        self.output.hold(on);
    }

    pub fn previous(&self) {
        let (position, _) = self.position(&self.flow.lock());
        if position > 3000 {
            self.seek(0);
            return;
        }
        let started = {
            let mut flow = self.flow.lock();
            let item = self.queue.lock().previous();
            item.map(|item| self.start_song(&mut flow, &item, true, 0)).is_some()
        };
        if !started {
            self.seek(0);
        }
        self.emit_queue();
        self.emit_state();
    }

    pub fn seek(&self, ms: u32) {
        {
            let mut flow = self.flow.lock();
            let Some(item) = self.queue.lock().current().cloned() else { return };
            if flow.stopped || flow.done || flow.asked.load != flow.now {
                // The player has let go of this song, or is at the next one already.
                let playing = flow.playing;
                self.start_song(&mut flow, &item, playing, ms);
            } else {
                let ms = within(&item, ms);
                flow.asked.seek += 1;
                (flow.waits, flow.late) = (Some(ms), false);
                self.output.cut(flow.asked);
                self.ask(|player| player.seek(ms));
            }
        }
        self.emit_state();
    }

    pub fn set_volume(&self, volume: f64) {
        let volume = volume.clamp(0.0, 1.0);
        *self.volume.lock() = volume;
        self.output.set_volume(loudness(volume));
        self.emit_state();
    }

    /// Plays on this device, by its id, or on the computer's default one.
    pub fn set_device(&self, id: Option<String>) {
        self.output.set_device(id);
    }

    /// Other options. The song playing goes on, with a short break if the
    /// player has to be made again.
    pub fn set_options(&self, options: Options) {
        let old = std::mem::replace(&mut *self.options.lock(), options);
        self.output.set_blend(options.crossfade);
        if (old.kbps, old.levelling) != (options.kbps, options.levelling) {
            let mut flow = self.flow.lock();
            let (position_ms, _) = self.position(&flow);
            self.make_player(flow.asked.load);
            let current = self.queue.lock().current().cloned();
            if let Some(item) = current.filter(|_| !flow.stopped) {
                let playing = flow.playing;
                self.start_song(&mut flow, &item, playing, position_ms);
            }
        }
        self.emit_state();
    }

    pub fn set_shuffle(&self, on: bool) {
        self.queue.lock().set_shuffle(on);
        self.emit_queue();
        self.emit_state();
    }

    pub fn set_repeat(&self, repeat: Repeat) {
        self.queue.lock().repeat = repeat;
        self.emit_queue();
        self.emit_state();
    }

    /// Playback ends for good.
    pub fn shutdown(&self) {
        self.open.store(false, Ordering::Relaxed);
        self.analyzer.flush();
        self.output.close();
        self.ask(|player| player.stop());
        self.session.lock().shutdown();
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // The player's own thread may be waiting for room there.
        self.output.close();
    }
}

fn uri_id(uri: &SpotifyUri) -> String {
    uri.to_uri().map(|u| crate::web::id_of(&u).to_string()).unwrap_or_default()
}

/// These use librespot's own player, which plays songs from a folder.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::Kind;
    use crate::output::bench::{flac, frame, Speakers, BUSY};
    use crate::output::Frame;
    use crate::queue::Named;

    /// Song `n` lasts a little over `n` seconds.
    fn blocks(n: u64) -> u8 {
        (n * 44_100).div_ceil(4096) as u8
    }

    fn frames(n: u64) -> usize {
        blocks(n) as usize * 4096
    }

    fn song(n: u64, album: &str) -> Item {
        let named = Named { id: album.into(), name: album.into() };
        Item { uri: format!("spotify:local:nobody:{album}:song:{n}"), name: format!("Song {n}"), album: Some(named), duration_ms: (frames(n) * 10 / 441) as u32, ..Item::default() }
    }

    struct Bench {
        engine: Arc<Engine>,
        speakers: Speakers,
        said: Arc<Mutex<Vec<(Event, Instant)>>>,
    }

    impl Bench {
        /// The folder has the songs 1 to 3: two of the album "ab", and one of "c".
        fn new(name: &str, crossfade: f32) -> Self {
            let dir = std::env::temp_dir().join(format!("spotidwid-engine-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            for (n, album) in [(1, "ab"), (2, "ab"), (3, "c")] {
                std::fs::write(dir.join(format!("{n}.flac")), flac("song", album, blocks(n), |i| frame(n, i))).unwrap();
            }
            let said = Arc::<Mutex<Vec<_>>>::default();
            let list = said.clone();
            let events: Events = Arc::new(move |event| list.lock().push((event, Instant::now())));
            let speakers = Speakers::default();
            let session = Session::new(SessionConfig::default(), None);
            let config = PlayerConfig { local_file_directories: vec![dir.clone()], ..PlayerConfig::default() };
            let grant = Arc::new(Grant::new(Kind::Playback, "test", reqwest::Client::new()));
            let options = Options { kbps: 320, levelling: false, crossfade };
            let engine = Engine::new(session, config, events, grant, Analyzer::new(dir.join("waves")), dir, options, 1.0, |tell| speakers.output(tell));
            Self { engine, speakers, said }
        }

        fn play(&self, songs: &[(u64, &str)]) {
            self.engine.play_context(songs.iter().map(|(n, album)| song(*n, album)).collect(), 0, None, None, 0);
        }

        /// Waits until something is said that's true for this, and returns when.
        async fn until(&self, what: &str, is: impl Fn(&Event) -> bool) -> Instant {
            let start = Instant::now();
            loop {
                {
                    let mut said = self.said.lock();
                    if let Some(i) = said.iter().position(|(event, _)| is(event)) {
                        return said.drain(..=i).next_back().unwrap().1;
                    }
                }
                assert!(start.elapsed() < Duration::from_secs(10), "{what} never came: {:?}", self.engine.state());
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        }

        /// Waits until song `n` is heard.
        async fn until_heard(&self, n: u64) -> Instant {
            let name = format!("Song {n}");
            self.until(&name, |event| matches!(event, Event::PlayerState(s) if s.playing && !s.buffering && s.lead_ms < 50 && s.item.as_ref().is_some_and(|i| i.name == name))).await
        }

        fn position(&self) -> f64 {
            f64::from(self.engine.state().position_ms) / 1000.0
        }
    }

    async fn wait(seconds: f64) {
        tokio::time::sleep(Duration::from_secs_f64(seconds)).await;
    }

    /// Some of song `n`.
    fn part(n: u64, frames: std::ops::Range<usize>) -> Vec<Frame> {
        frames.map(|i| frame(n, i)).collect()
    }

    /// The first frame of `heard` that isn't as in `written`.
    fn differs(heard: &[Frame], written: &[Frame]) -> Option<usize> {
        heard.iter().zip(written).position(|(h, w)| (h[0] - w[0]).abs() > 1e-3 || (h[1] - w[1]).abs() > 1e-3)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_list_plays_to_its_end_without_a_gap() {
        let bench = Bench::new("list", 0.5);
        bench.play(&[(1, "ab"), (2, "ab"), (3, "c")]);
        let started = bench.until_heard(1).await;
        // Two songs of an album follow each other as they are, and the queue goes by the ear.
        let second = bench.until_heard(2).await;
        let off = (second - started).as_secs_f64() - frames(1) as f64 / 44_100.0;
        assert!(off.abs() < BUSY, "{off}");
        assert_eq!(bench.engine.snapshot().upcoming.len(), 1);
        let third = bench.until_heard(3).await;
        let off = (third - second).as_secs_f64() - (frames(2) as f64 / 44_100.0 - 0.5);
        assert!(off.abs() < BUSY, "{off}");
        bench.until("the end", |event| matches!(event, Event::PlayerState(s) if !s.playing && s.position_ms == 0)).await;
        let heard = bench.speakers.heard();
        let (one, two, three, blend) = (frames(1), frames(2), frames(3), 22_050);
        assert_eq!(heard.len(), one + two + three - blend);
        assert_eq!(differs(&heard[1000..one], &part(1, 1000..one)), None);
        assert_eq!(differs(&heard[one..one + two - blend], &part(2, 0..two - blend)), None);
        assert_eq!(differs(&heard[one + two..], &part(3, blend..three)), None);
        // Its waveform was measured on the way.
        assert_eq!(bench.engine.analyzer.waveform("2").len(), two / 4410);
        // Play starts the last one again.
        bench.engine.play();
        bench.until_heard(3).await;
        assert!(bench.position() < 0.5);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn one_song_repeats_without_a_gap() {
        let bench = Bench::new("repeat", 0.0);
        bench.engine.queue.lock().repeat = Repeat::Track;
        bench.play(&[(1, "ab"), (2, "ab")]);
        for _ in 0..3 {
            bench.until_heard(1).await;
            bench.until("its queue", |event| matches!(event, Event::Queue(_))).await;
        }
        let heard = bench.speakers.heard();
        let twice = [part(1, 0..frames(1)), part(1, 0..frames(1))].concat();
        assert_eq!(differs(&heard[1000..], &twice[1000..]), None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn it_goes_where_it_is_asked_to() {
        let bench = Bench::new("seek", 0.0);
        bench.play(&[(3, "c"), (1, "ab")]);
        bench.until_heard(3).await;
        // The player is still busy with the song.
        let asked = Instant::now();
        bench.engine.seek(800);
        assert_eq!(bench.engine.state().position_ms, 800);
        let there = bench.until_heard(3).await;
        assert!((there - asked).as_secs_f64() < 0.1 + BUSY, "{:?}", there - asked);
        wait(0.5).await;
        let at = bench.position() - 0.8 - there.elapsed().as_secs_f64();
        assert!(at.abs() < BUSY, "{at}");
        // Now it's done with it, and at the next one.
        wait(0.5).await;
        bench.engine.seek(1_500);
        let there = bench.until_heard(3).await;
        let at = bench.position() - 1.5 - there.elapsed().as_secs_f64();
        assert!(at.abs() < BUSY, "{at}");
        // Paused, it only goes there.
        bench.engine.pause();
        wait(0.3).await;
        let paused = bench.engine.state();
        wait(0.1).await;
        assert_eq!(bench.engine.state(), PlayerState { lead_ms: paused.lead_ms, ..paused });
        let played = bench.speakers.played.lock().len();
        bench.engine.seek(500);
        wait(0.2).await;
        assert!(!bench.engine.is_playing() && bench.engine.state().position_ms == 500);
        assert!(bench.speakers.played.lock()[played..].iter().all(|f| *f == [0.0; 2]));
        bench.said.lock().clear();
        bench.engine.play();
        bench.until_heard(3).await;
        // Past the end of a song there's nothing, so it stays within.
        bench.engine.seek(99_999);
        bench.until_heard(3).await;
        assert!((2.0..2.4).contains(&bench.position()), "{}", bench.position());
        bench.until_heard(1).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_next_song_can_change_until_it_is_heard() {
        let bench = Bench::new("change", 0.0);
        bench.play(&[(1, "ab"), (2, "ab")]);
        bench.until_heard(1).await;
        wait(0.4).await;
        // The second one waits on its deck by now.
        assert!(bench.engine.flow.lock().next.as_ref().is_some_and(|next| next.item.name == "Song 2"));
        bench.engine.queue.lock().play_next(vec![song(3, "c")]);
        bench.engine.emit_queue();
        bench.until_heard(3).await;
        let heard = bench.speakers.heard();
        assert_eq!(differs(&heard[1000..], &[part(1, 1000..frames(1)), part(3, 0..frames(3))].concat()), None);
        // Skipping goes on with the list, and back in it.
        bench.engine.next();
        bench.until_heard(2).await;
        bench.engine.previous();
        bench.until_heard(1).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_song_that_is_missing_is_skipped() {
        let bench = Bench::new("missing", 0.0);
        bench.play(&[(1, "ab"), (7, "none"), (2, "ab")]);
        let started = bench.until_heard(1).await;
        let said = bench.until("the reason", |event| matches!(event, Event::PlayerError(e) if e == "Song 7 isn't available to play")).await;
        // The one before it played to its end.
        assert!((said - started).as_secs_f64() > 0.95);
        bench.until_heard(2).await;
        let heard = bench.speakers.heard();
        assert_eq!(differs(&heard[1000..frames(1)], &part(1, 1000..frames(1))), None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn it_pauses_after_the_song_when_asked() {
        let bench = Bench::new("sleep", 0.5);
        bench.play(&[(1, "ab"), (3, "c")]);
        bench.until_heard(1).await;
        bench.engine.pause_after_song(true);
        bench.until("the pause", |event| matches!(event, Event::PausedAfterSong)).await;
        let state = bench.engine.state();
        assert!(!state.playing && state.position_ms == 0 && state.item.unwrap().name == "Song 3");
        assert_eq!(bench.speakers.heard().len(), frames(1));
        bench.engine.play();
        bench.until_heard(3).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn other_options_go_on_where_it_was() {
        let bench = Bench::new("options", 0.0);
        bench.play(&[(3, "c")]);
        bench.until_heard(3).await;
        wait(0.6).await;
        let before = bench.position();
        bench.engine.set_options(Options { kbps: 160, levelling: true, crossfade: 0.0 });
        let there = bench.until_heard(3).await;
        let off = bench.position() - before - there.elapsed().as_secs_f64();
        assert!(off.abs() < BUSY, "{off}");
        assert_eq!(bench.engine.state().bitrate, 160);
    }
}
