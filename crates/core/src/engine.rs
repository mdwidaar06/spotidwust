//! The built-in player: librespot plays Spotify's own streams on this
//! computer, and Spotidwid decides what plays next (see `queue.rs`).
use crate::analysis::Analyzer;
use crate::auth::Grant;
use crate::eq::Equalizer;
use crate::kept::Kept;
use crate::queue::{Item, List, Queue, Repeat, Snapshot};
use crate::sink::{Speaking, TapSink, Wanted};
use anyhow::{anyhow, bail, Context, Result};
use librespot_core::{authentication::Credentials, cache::Cache, config::SessionConfig, error::ErrorKind, session::Session, SpotifyUri};
use librespot_playback::{
    audio_backend::{self, Sink},
    config::{AudioFormat, Bitrate, PlayerConfig},
    mixer::VolumeGetter,
    player::{Player, PlayerEvent},
};
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use crate::events::{Event, Events};

#[derive(Clone, Debug, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    pub ready: bool,
    /// Playing, or asked to play (the button shows pause).
    pub playing: bool,
    /// Asked to play, but the audio hasn't started yet (loading or buffering).
    /// The position stands still until it has.
    pub buffering: bool,
    pub position_ms: u32,
    /// How long until the position is heard, and starts to move: after a seek
    /// or a change of songs the output first plays what it already has.
    pub lead_ms: u32,
    pub item: Option<Item>,
    pub volume: f64,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// What the song's file is ("Ogg Vorbis") and its kbps. Empty and 0 until it's open.
    pub codec: &'static str,
    pub bitrate: u16,
}

/// Playback settings read when the engine starts.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub kbps: u16,
    pub normalisation: bool,
    pub gapless: bool,
    pub volume: f64,
}

struct Volume(Arc<AtomicU64>);

impl VolumeGetter for Volume {
    fn attenuation_factor(&self) -> f64 {
        let v = f64::from_bits(self.0.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        // A perceptual curve: halfway on the slider sounds about half as loud.
        v * v
    }
}

struct Clock {
    playing: bool,
    buffering: bool,
    position_ms: u32,
    /// When that position is heard: a moment ago, or soon.
    at: Instant,
}

impl Clock {
    /// Where the song is at `now`, and how long until it moves on from there.
    /// Time counts only while audio really plays.
    fn position(&self, now: Instant) -> (u32, u32) {
        if !self.playing || self.buffering {
            return (self.position_ms, 0);
        }
        let ms = |d: Duration| d.as_millis() as u32;
        (self.position_ms.saturating_add(ms(now.saturating_duration_since(self.at))), ms(self.at.saturating_duration_since(now)))
    }
}

/// The clock may be this far off, in ms, before the app hears about it.
const DRIFT: u32 = 100;

/// After this many songs in a row that won't play, playback stops instead of
/// racing through the rest of the list.
const GIVE_UP: u32 = 10;

pub struct Engine {
    session: Mutex<Session>,
    /// Held while reconnecting, so it happens once however many ask for it.
    reconnecting: tokio::sync::Mutex<()>,
    player: Arc<Player>,
    volume: Arc<AtomicU64>,
    pub queue: Mutex<Queue>,
    clock: Mutex<Clock>,
    events: Events,
    analyzer: Arc<Analyzer>,
    grant: Arc<Grant>,
    cache_dir: PathBuf,
    /// The kbps asked for, and what the song's file is. That stays until the next one is open.
    bitrate: u16,
    file: Mutex<(&'static str, u16)>,
    /// The player let go of the current song (the list ended), so Play has to
    /// load it again.
    stopped: AtomicBool,
    /// Songs in a row that wouldn't play.
    failures: AtomicU32,
    /// A song is on its way: asked for, and not playing or waiting at its start yet.
    loading: AtomicBool,
    /// Counts what was asked of the player, so that whoever waits for a song
    /// sees that it's about another one by now.
    loads: AtomicU32,
    /// The song (its uid) that was loaded again by itself. That happens once.
    retried: AtomicU64,
    /// Pause when the song playing has ended (the sleep timer).
    pause_after: AtomicBool,
    /// Not shut down: after that, nothing more is said about this player.
    open: Arc<AtomicBool>,
    /// Songs whose whole-file waveform is being measured.
    measuring: Arc<Mutex<HashSet<String>>>,
}

fn bitrate(kbps: u16) -> Bitrate {
    match kbps {
        96 => Bitrate::Bitrate96,
        160 => Bitrate::Bitrate160,
        _ => Bitrate::Bitrate320,
    }
}

/// Long enough to try all of the servers Spotify names, some of which a network may block.
const CONNECT_LIMIT: Duration = Duration::from_secs(60);
/// What the account is comes right after connecting. Without it, playing just tries.
const PLAN_LIMIT: Duration = Duration::from_secs(3);
/// Long enough to open any sound output.
const SOUND_LIMIT: Duration = Duration::from_secs(10);
/// A song that takes longer than this to load isn't going to. Not counted is
/// the time librespot leaves Spotify alone after it refused a song's key.
const LOAD_LIMIT: Duration = Duration::from_secs(20);
/// How often a song that is loading is looked after.
const LOOK: Duration = Duration::from_secs(1);
/// A song that isn't there says so at once. After this long it was the network.
const SLOW: Duration = Duration::from_secs(5);

pub(crate) async fn connect(grant: &Grant, cache_dir: &Path) -> Result<Session> {
    let token = grant.token().await.context("playback isn't signed in")?;
    let cache = Cache::new(None::<PathBuf>, None, Some(cache_dir.join("audio")), Some(2 * 1024 * 1024 * 1024)).ok();
    let config = SessionConfig { device_id: device_id(cache_dir), ..SessionConfig::default() };
    let session = Session::new(config, cache);
    // Once connected, librespot waits for Spotify's answer without end.
    let connecting = session.connect(Credentials::with_access_token(token), false);
    let Ok(connected) = tokio::time::timeout(CONNECT_LIMIT, connecting).await else {
        return Err(anyhow!("Spotify didn't answer. A firewall, a VPN or the network may be blocking it"));
    };
    if let Err(e) = connected {
        log::warn!("couldn't connect to Spotify: {e}");
        // It may be the token: the next try gets a new one.
        grant.invalidate();
        if e.kind == ErrorKind::PermissionDenied {
            bail!("Spotify refused the playback session: {}", e.error);
        }
        bail!("couldn't reach Spotify. A firewall, a VPN or the network may be blocking it ({})", e.error);
    }
    let plan = plan(&session).await;
    log::info!("connected to Spotify, account type: {}", plan.as_deref().unwrap_or("not said"));
    if !may_play(plan.as_deref()) {
        session.shutdown();
        bail!("playing here needs Spotify Premium, and the account signed in for playback doesn't have it");
    }
    Ok(session)
}

/// The account's kind, "premium" or "free", as soon as Spotify has said it.
async fn plan(session: &Session) -> Option<String> {
    let said = async {
        loop {
            if let Some(plan) = session.get_user_attribute("type") {
                return plan;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::time::timeout(PLAN_LIMIT, said).await.ok()
}

fn may_play(plan: Option<&str>) -> bool {
    plan.is_none_or(|plan| plan == "premium")
}

/// What to do about a song that is loading.
#[derive(Debug, PartialEq)]
enum Look {
    Wait(Duration),
    Again,
}

/// Looks after a song that has been given `left` more to load.
fn look(left: Duration, connected: bool, backing_off: bool) -> Look {
    match left.saturating_sub(LOOK) {
        _ if !connected => Look::Again,
        _ if backing_off => Look::Wait(left),
        Duration::ZERO => Look::Again,
        left => Look::Wait(left),
    }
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

impl Engine {
    #[allow(clippy::too_many_arguments)]
    pub async fn start(
        events: Events,
        grant: Arc<Grant>,
        analyzer: Arc<Analyzer>,
        eq: Arc<Equalizer>,
        cache_dir: PathBuf,
        speakers: Arc<Wanted>,
        kept: Option<Kept>,
        options: Options,
    ) -> Result<Arc<Self>> {
        let backend = audio_backend::find(None).ok_or_else(|| anyhow!("no audio output available"))?;
        let session = connect(&grant, &cache_dir).await?;
        Self::with(session, move || Box::new(Speaking::new(move |name| backend(name, AudioFormat::default()), speakers)), events, grant, analyzer, eq, cache_dir, options)
            .await
            .inspect(|engine| {
                if let Some(kept) = kept {
                    engine.restore(kept);
                }
            })
    }

    /// A player for this session that plays to what `output` opens.
    #[allow(clippy::too_many_arguments)]
    async fn with(
        session: Session,
        output: impl FnOnce() -> Box<dyn Sink> + Send + 'static,
        events: Events,
        grant: Arc<Grant>,
        analyzer: Arc<Analyzer>,
        eq: Arc<Equalizer>,
        cache_dir: PathBuf,
        options: Options,
    ) -> Result<Arc<Self>> {
        let Options { kbps, normalisation, gapless, volume } = options;
        let config = PlayerConfig {
            bitrate: bitrate(kbps),
            gapless,
            normalisation,
            position_update_interval: Some(Duration::from_millis(1000)),
            ..PlayerConfig::default()
        };
        let volume_bits = Arc::new(AtomicU64::new(volume.to_bits()));
        let tap = analyzer.clone();
        let gain = volume_bits.clone();
        let (opened, sound) = tokio::sync::oneshot::channel();
        let player = Player::new(config, session.clone(), Box::new(Volume(volume_bits.clone())), move || {
            let volume = Volume(gain.clone());
            let gain = Box::new(move || volume.attenuation_factor());
            let output = output();
            let _ = opened.send(());
            Box::new(TapSink::new(output, tap, eq, gain))
        });
        // Without a sound output the player's thread ends, and no song would ever load.
        if !matches!(tokio::time::timeout(SOUND_LIMIT, sound).await, Ok(Ok(()))) {
            session.shutdown();
            std::thread::spawn(move || drop(player)); // it waits for that thread
            bail!("the sound output didn't open. Check that speakers or headphones are connected and turned on");
        }
        let open = Arc::new(AtomicBool::new(true));
        let events: Events = {
            let open = open.clone();
            Arc::new(move |event| {
                if open.load(Ordering::Relaxed) {
                    events(event);
                }
            })
        };
        let engine = Arc::new(Self {
            session: Mutex::new(session),
            reconnecting: tokio::sync::Mutex::new(()),
            player,
            volume: volume_bits,
            queue: Mutex::new(Queue::default()),
            clock: Mutex::new(Clock { playing: false, buffering: false, position_ms: 0, at: Instant::now() }),
            events,
            analyzer,
            grant,
            cache_dir,
            bitrate: kbps,
            file: Mutex::default(),
            stopped: AtomicBool::new(false),
            failures: AtomicU32::new(0),
            loading: AtomicBool::new(false),
            loads: AtomicU32::new(0),
            retried: AtomicU64::new(0),
            pause_after: AtomicBool::new(false),
            open,
            measuring: Arc::default(),
        });
        engine.clone().spawn_events();
        Ok(engine)
    }

    fn spawn_events(self: Arc<Self>) {
        let mut events = self.player.get_player_event_channel();
        tokio::spawn(async move {
            while let Some(event) = events.recv().await {
                self.handle(event);
            }
        });
    }

    fn handle(self: &Arc<Self>, event: PlayerEvent) {
        match event {
            // Which of its files that is: not every song comes in the quality asked for.
            PlayerEvent::TrackChanged { audio_item } => {
                *self.file.lock() = crate::fullwave::played_as(&audio_item.files, self.bitrate).unwrap_or_default();
                self.emit_state();
            }
            PlayerEvent::Playing { track_id, position_ms, .. } => {
                self.failures.store(0, Ordering::Relaxed);
                self.retried.store(0, Ordering::Relaxed);
                self.loading.store(false, Ordering::Relaxed);
                self.analyzer.check_position(&uri_id(&track_id), position_ms);
                self.follow_sound(true, false);
                self.emit_state();
                self.measure_wave(&track_id);
            }
            PlayerEvent::Paused { position_ms, .. } => {
                self.loading.store(false, Ordering::Relaxed);
                self.set_clock(false, false, position_ms);
                self.emit_state();
            }
            PlayerEvent::Seeked { track_id, position_ms, .. } => {
                let (playing, buffering) = self.flags();
                self.analyzer.set_position(&uri_id(&track_id), position_ms);
                self.follow_sound(playing, buffering);
                self.emit_state();
            }
            // Where the player has got to with decoding: well ahead of what is heard.
            PlayerEvent::PositionCorrection { track_id, position_ms, .. } | PlayerEvent::PositionChanged { track_id, position_ms, .. } => {
                let (playing, buffering) = self.flags();
                let before = self.position().1;
                self.analyzer.check_position(&uri_id(&track_id), position_ms);
                self.follow_sound(playing, buffering);
                if self.position().1.abs_diff(before) > DRIFT {
                    self.emit_state();
                }
            }
            PlayerEvent::Loading { position_ms, .. } => {
                // A load or a buffer underrun: the position waits for the audio.
                let (playing, _) = self.flags();
                self.set_clock(playing, playing, position_ms);
                self.emit_state();
            }
            PlayerEvent::TimeToPreloadNextTrack { .. } => {
                if let Some(next) = self.queue.lock().peek_next().cloned() {
                    if let Ok(uri) = SpotifyUri::from_uri(&next.uri) {
                        self.player.preload(uri);
                    }
                }
            }
            PlayerEvent::EndOfTrack { .. } => {
                let pause = self.pause_after.swap(false, Ordering::Relaxed);
                self.advance(true, !pause);
                if pause {
                    (self.events)(Event::PausedAfterSong);
                }
            }
            PlayerEvent::Unavailable { track_id, .. } => self.unavailable(&uri_id(&track_id)),
            // The next songs would be refused as well, so it stays at this one.
            PlayerEvent::AudioKeyUnavailable { track_id, .. } if self.is_current(&uri_id(&track_id)) => {
                log::warn!("Spotify refuses this account the keys of songs, so the built-in player can't play now");
                self.stop();
                self.emit_state();
                (self.events)(Event::KeyRefused);
            }
            // Old news once the next song is on its way.
            PlayerEvent::Stopped { .. } if self.stopped.load(Ordering::Relaxed) => {
                self.set_clock(false, false, 0);
                self.emit_state();
            }
            _ => {}
        }
    }

    /// Looks after the song now loading: one that never gets there is loaded
    /// again with a new connection, and if that doesn't help either, it says
    /// so instead of showing it as loading for ever.
    fn watch_load(self: &Arc<Self>) {
        let load = self.loads.fetch_add(1, Ordering::Relaxed) + 1;
        let engine = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut left = LOAD_LIMIT;
            loop {
                tokio::time::sleep(LOOK).await;
                let Some(engine) = engine.upgrade() else { return };
                if engine.loads.load(Ordering::Relaxed) != load || engine.flags() != (true, true) {
                    return; // it plays, was paused, or something else was chosen
                }
                let session = engine.session();
                match look(left, !session.is_invalid(), session.audio_key().is_backing_off()) {
                    Look::Wait(more) => left = more,
                    Look::Again => {
                        log::warn!("a song is stuck loading ({}connected)", if session.is_invalid() { "not " } else { "" });
                        return engine.load_again().await;
                    }
                }
            }
        });
    }

    /// The song on its way won't get there: once more with a new connection,
    /// but only once.
    async fn load_again(self: &Arc<Self>) {
        let Some(item) = self.queue.lock().current().cloned() else { return };
        if self.retried.swap(item.uid, Ordering::Relaxed) != item.uid {
            return self.reload(item).await;
        }
        self.session().shutdown();
        self.stop();
        self.emit_state();
        (self.events)(Event::PlayerError("The song didn't load. Check the internet connection, then press Play again".into()));
    }

    /// Loads the song again where it was, with a new connection.
    async fn reload(self: &Arc<Self>, item: Item) {
        let load = self.loads.fetch_add(1, Ordering::Relaxed) + 1;
        let (_, position_ms) = self.position();
        self.session().shutdown();
        let result = tokio::time::timeout(LOAD_LIMIT, self.ensure_session()).await.unwrap_or_else(|_| Err(anyhow!("Spotify didn't answer")));
        if self.loads.load(Ordering::Relaxed) != load {
            return; // something else was chosen meanwhile
        }
        match result {
            // Unless it was paused by now.
            Ok(()) => self.load(&item, self.is_playing(), position_ms),
            Err(e) => {
                log::warn!("couldn't connect again: {e:#}");
                self.stop();
                (self.events)(Event::PlayerError(format!("Lost the connection to Spotify: {e:#}")));
            }
        }
        self.emit_state();
    }

    /// The song with this id is the one to play now. The player also tells
    /// about the next one, when it fetches that ahead of time.
    fn is_current(&self, id: &str) -> bool {
        self.queue.lock().current().is_some_and(|i| i.track_id() == id)
    }

    /// A song wouldn't load. The next one, fetched ahead of time, is skipped
    /// when its turn comes, and the one playing goes on.
    fn unavailable(self: &Arc<Self>, id: &str) {
        let Some(item) = self.queue.lock().current().filter(|i| i.track_id() == id).cloned() else { return };
        // Not the song's fault: the connection is gone, or so slow that a new one may do better.
        let lost = self.session().is_invalid();
        let slow = || self.clock.lock().at.elapsed() > SLOW && self.retried.swap(item.uid, Ordering::Relaxed) != item.uid;
        if self.failures.fetch_add(1, Ordering::Relaxed) + 1 >= GIVE_UP {
            (self.events)(Event::PlayerError("Too many songs in a row wouldn't play, so playback stopped".into()));
            self.stop();
            self.emit_state();
        } else if lost || slow() {
            log::warn!("a song didn't load ({}), trying again", if lost { "not connected" } else { "slow" });
            let engine = self.clone();
            tokio::spawn(async move { engine.reload(item).await });
        } else {
            (self.events)(Event::PlayerError(format!("{} isn't available to play", item.name)));
            self.advance(false, true);
        }
    }

    /// Measures the whole song from librespot's cache once it's downloaded,
    /// unless that's been done before.
    fn measure_wave(&self, uri: &SpotifyUri) {
        let track = uri_id(uri);
        let text = uri.to_uri();
        if track.is_empty() || self.analyzer.has_full(&track) || !self.measuring.lock().insert(track.clone()) {
            return;
        }
        let (session, analyzer, events, measuring, kbps) =
            (self.session(), self.analyzer.clone(), self.events.clone(), self.measuring.clone(), self.bitrate);
        tokio::spawn(async move {
            match crate::fullwave::measure(session, &text, kbps).await {
                Ok(peaks) => {
                    analyzer.set_full(&track, peaks.clone());
                    events(Event::Waveform { track: track.clone(), peaks });
                }
                Err(e) => log::debug!("couldn't measure the waveform of {track}: {e:#}"),
            }
            measuring.lock().remove(&track);
        });
    }

    /// On to the next song, playing or waiting at its start.
    fn advance(self: &Arc<Self>, auto: bool, play: bool) {
        let next = self.queue.lock().next(auto);
        match next {
            Some(item) => self.load(&item, play, 0),
            None => self.stop(),
        }
        self.emit_queue();
        self.emit_state();
    }

    /// Nothing more to play. The last song stays where it is, for Play to start again.
    fn stop(&self) {
        self.analyzer.flush();
        self.player.stop();
        self.loads.fetch_add(1, Ordering::Relaxed);
        self.loading.store(false, Ordering::Relaxed);
        self.retried.store(0, Ordering::Relaxed);
        self.stopped.store(true, Ordering::Relaxed);
        self.set_clock(false, false, 0);
    }

    fn set_clock(&self, playing: bool, buffering: bool, position_ms: u32) {
        *self.clock.lock() = Clock { playing, buffering, position_ms, at: Instant::now() };
    }

    /// Sets the clock to what is heard now.
    fn follow_sound(&self, playing: bool, buffering: bool) {
        let (position_ms, ahead) = self.analyzer.position();
        *self.clock.lock() = Clock { playing, buffering, position_ms, at: Instant::now() + ahead };
    }

    fn flags(&self) -> (bool, bool) {
        let clock = self.clock.lock();
        (clock.playing, clock.buffering)
    }

    fn position(&self) -> (bool, u32) {
        let clock = self.clock.lock();
        (clock.playing, clock.position(Instant::now()).0)
    }

    /// The player's thread is gone, so nothing plays any more.
    pub fn is_broken(&self) -> bool {
        self.player.is_invalid()
    }

    pub fn is_playing(&self) -> bool {
        self.clock.lock().playing
    }

    pub fn state(&self) -> PlayerState {
        let (playing, buffering, (position_ms, lead_ms)) = {
            let clock = self.clock.lock();
            (clock.playing, clock.buffering, clock.position(Instant::now()))
        };
        let (codec, bitrate) = *self.file.lock();
        let queue = self.queue.lock();
        PlayerState {
            ready: true,
            playing,
            buffering,
            position_ms,
            lead_ms,
            item: queue.current().cloned(),
            volume: f64::from_bits(self.volume.load(Ordering::Relaxed)),
            shuffle: queue.shuffle,
            repeat: queue.repeat,
            codec,
            bitrate,
        }
    }

    /// What to go on with the next time.
    pub fn kept(&self) -> Kept {
        Kept { queue: self.queue.lock().kept(), position_ms: self.position().1 }
    }

    /// Shows what was kept, paused. Play loads it.
    fn restore(&self, kept: Kept) {
        *self.queue.lock() = kept.queue;
        self.set_clock(false, false, kept.position_ms);
        self.stopped.store(true, Ordering::Relaxed);
    }

    pub fn emit_state(&self) {
        (self.events)(Event::PlayerState(self.state()));
    }

    pub fn emit_queue(&self) {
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
        log::info!("the connection to Spotify is gone, connecting again");
        let session = connect(&self.grant, &self.cache_dir).await?;
        self.player.set_session(session.clone());
        *self.session.lock() = session;
        Ok(())
    }

    pub fn session(&self) -> Session {
        self.session.lock().clone()
    }

    fn load(self: &Arc<Self>, item: &Item, play: bool, position_ms: u32) {
        match SpotifyUri::from_uri(&item.uri) {
            Ok(uri) => {
                self.analyzer.set_position(item.track_id(), position_ms);
                // Playing as far as the button goes, but the clock waits for
                // the player's Playing event: loading can take a while, or fail.
                self.set_clock(play, play, position_ms);
                self.stopped.store(false, Ordering::Relaxed);
                self.loading.store(true, Ordering::Relaxed);
                self.player.load(uri, play, position_ms);
                self.watch_load();
            }
            Err(_) => {
                (self.events)(Event::PlayerError(format!("Can't play {}", item.uri)));
            }
        }
    }

    pub fn play_context(self: &Arc<Self>, items: Vec<Item>, start: usize, name: Option<String>, uri: Option<String>, position_ms: u32) {
        let first = self.queue.lock().play_context(items, start, name, uri);
        if let Some(item) = first {
            self.load(&item, true, position_ms);
        }
        self.emit_queue();
        self.emit_state();
    }

    pub fn jump(self: &Arc<Self>, list: List, index: usize) {
        let item = self.queue.lock().jump(list, index);
        if let Some(item) = item {
            self.load(&item, true, 0);
        }
        self.emit_queue();
        self.emit_state();
    }

    pub fn toggle(self: &Arc<Self>) {
        if self.is_playing() {
            self.pause()
        } else {
            self.play()
        }
    }

    pub fn play(self: &Arc<Self>) {
        let Some(item) = self.queue.lock().current().cloned() else { return };
        if self.stopped.load(Ordering::Relaxed) {
            // The start, or where the song was when the app closed.
            self.load(&item, true, self.position().1);
            self.emit_state();
        } else {
            self.player.play();
            self.still_loading(true);
        }
    }

    pub fn pause(self: &Arc<Self>) {
        self.player.pause();
        self.still_loading(false);
    }

    /// The player says nothing about Play and Pause until it has the song.
    fn still_loading(self: &Arc<Self>, play: bool) {
        if self.loading.load(Ordering::Relaxed) && self.is_playing() != play {
            let (_, position_ms) = self.position();
            self.set_clock(play, play, position_ms);
            self.emit_state();
            if play {
                self.watch_load();
            }
        }
    }

    pub fn next(self: &Arc<Self>) {
        self.advance(false, true);
    }

    /// Pause when the song playing has ended (or don't).
    pub fn pause_after_song(&self, on: bool) {
        self.pause_after.store(on, Ordering::Relaxed);
    }

    pub fn previous(self: &Arc<Self>) {
        let (_, position) = self.position();
        if position > 3000 {
            self.seek(0);
            return;
        }
        let item = self.queue.lock().previous();
        if let Some(item) = item {
            self.load(&item, true, 0);
        } else {
            self.seek(0);
        }
        self.emit_queue();
        self.emit_state();
    }

    pub fn seek(self: &Arc<Self>, ms: u32) {
        let ended = self.queue.lock().current().filter(|_| self.stopped.load(Ordering::Relaxed)).cloned();
        match ended {
            Some(item) => self.load(&item, false, ms),
            None => self.player.seek(ms),
        }
    }

    pub fn set_volume(&self, volume: f64) {
        self.volume.store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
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

    pub fn shutdown(&self) {
        self.open.store(false, Ordering::Relaxed);
        self.analyzer.flush();
        self.player.stop();
        self.session.lock().shutdown();
    }
}

fn uri_id(uri: &SpotifyUri) -> String {
    crate::web::id_of(&uri.to_uri()).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_position_waits_for_the_audio() {
        let now = Instant::now();
        let half = Duration::from_millis(500);
        let clock = |playing, buffering, at| Clock { playing, buffering, position_ms: 1000, at }.position(now);
        // Asked to play, still loading: no time passes.
        assert_eq!(clock(true, true, now - half), (1000, 0));
        // Paused: no time passes.
        assert_eq!(clock(false, false, now - half), (1000, 0));
        // Playing: half a second has passed.
        assert_eq!(clock(true, false, now - half), (1500, 0));
        // Just sought: what was playing is heard for another half a second.
        assert_eq!(clock(true, false, now + half), (1000, 500));
    }

    #[test]
    fn a_song_gets_its_time_to_load() {
        // Connected: a second less each time, until it's loaded again.
        let (mut left, mut looks) = (LOAD_LIMIT, 1);
        while let Look::Wait(more) = look(left, true, false) {
            (left, looks) = (more, looks + 1);
        }
        assert_eq!(LOOK * looks, LOAD_LIMIT);
        // Waiting to ask for its key again: that's not counted.
        assert_eq!(look(LOOK, true, true), Look::Wait(LOOK));
        // No connection any more: no point in waiting.
        assert_eq!(look(LOAD_LIMIT, false, false), Look::Again);
        assert_eq!(look(LOAD_LIMIT, false, true), Look::Again);
    }

    #[tokio::test]
    async fn only_an_account_known_not_to_be_premium_is_turned_away() {
        let session = Session::new(SessionConfig::default(), None);
        assert!(may_play(None));
        session.set_user_attribute("type", "premium");
        assert!(may_play(plan(&session).await.as_deref()));
        // The program is still there after this.
        session.set_user_attribute("type", "free");
        assert!(!may_play(plan(&session).await.as_deref()));
    }

    struct Silence;
    impl Sink for Silence {
        fn write(&mut self, _: librespot_playback::decoder::AudioPacket, _: &mut librespot_playback::convert::Converter) -> audio_backend::SinkResult<()> {
            Ok(())
        }
    }

    /// A player with no way to Spotify, where every song loads without end:
    /// its proxy takes connections and says nothing.
    async fn stuck(output: impl FnOnce() -> Box<dyn Sink> + Send + 'static) -> Result<(Arc<Engine>, Arc<Mutex<Vec<Event>>>)> {
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let proxy = format!("http://{}", silent.local_addr()?).parse().ok();
        tokio::spawn(async move {
            let mut kept = Vec::new();
            while let Ok(connection) = silent.accept().await {
                kept.push(connection);
            }
        });
        let session = Session::new(SessionConfig { proxy, ..SessionConfig::default() }, None);
        let heard: Arc<Mutex<Vec<Event>>> = Arc::default();
        let tell = heard.clone();
        let dir = std::env::temp_dir().join(format!("spotidwid-test-{}", rand::random::<u32>()));
        let engine = Engine::with(
            session,
            output,
            Arc::new(move |event| tell.lock().push(event)),
            Arc::new(Grant::with_token("test", reqwest::Client::new())),
            Analyzer::new(dir.clone()),
            Arc::new(Equalizer::new(Default::default())),
            dir,
            Options { kbps: 320, normalisation: false, gapless: true, volume: 0.5 },
        )
        .await?;
        Ok((engine, heard))
    }

    fn song(id: &str) -> Item {
        let name = id.to_string();
        Item { uid: 0, uri: format!("spotify:track:{id}"), name, artists: vec![], album: None, show: None, image: None, duration_ms: 1000, explicit: false }
    }

    const ONE: &str = "14XWXWv5FoCbFzLksawpEe";
    const TWO: &str = "0000000000000000000002";

    fn refused(id: &str) -> PlayerEvent {
        PlayerEvent::AudioKeyUnavailable { play_request_id: 1, track_id: SpotifyUri::from_uri(&format!("spotify:track:{id}")).unwrap() }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_refused_key_stops_at_that_song() {
        let (engine, heard) = stuck(|| Box::new(Silence)).await.unwrap();
        engine.play_context(vec![song(ONE), song(TWO)], 0, None, None, 0);
        let refusals = || heard.lock().iter().filter(|e| matches!(e, Event::KeyRefused)).count();
        // About the next song, fetched ahead of time: not yet.
        engine.handle(refused(TWO));
        assert_eq!((refusals(), engine.flags()), (0, (true, true)));
        engine.handle(refused(ONE));
        assert_eq!((refusals(), engine.flags()), (1, (false, false)));
        assert!(!heard.lock().iter().any(|e| matches!(e, Event::PlayerError(_))));
        // The song is still there, and Play tries it again.
        assert!(engine.is_current(ONE));
        engine.play();
        engine.handle(PlayerEvent::Stopped { play_request_id: 1, track_id: SpotifyUri::from_uri(&format!("spotify:track:{ONE}")).unwrap() });
        assert_eq!(engine.flags(), (true, true));
        engine.shutdown();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_kept_song_waits_where_it_was() {
        let (engine, _) = stuck(|| Box::new(Silence)).await.unwrap();
        let mut queue = Queue::default();
        queue.play_context(vec![song(ONE), song(TWO)], 0, None, None);
        engine.restore(Kept { queue, position_ms: 700 });
        assert_eq!((engine.flags(), engine.position()), ((false, false), (false, 700)));
        assert_eq!(engine.kept().position_ms, 700);
        engine.play();
        assert_eq!((engine.flags(), engine.position()), ((true, true), (true, 700)));
        assert_eq!(engine.snapshot().upcoming.len(), 1);
        engine.shutdown();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_song_on_its_way_can_be_paused() {
        let (engine, _) = stuck(|| Box::new(Silence)).await.unwrap();
        engine.play_context(vec![song(ONE)], 0, None, None, 500);
        engine.pause();
        assert_eq!((engine.flags(), engine.position()), ((false, false), (false, 500)));
        engine.play();
        assert_eq!((engine.flags(), engine.position()), ((true, true), (true, 500)));
        engine.shutdown();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_song_that_never_loads_ends_with_a_message() {
        let (engine, heard) = stuck(|| Box::new(Silence)).await.unwrap();
        engine.play_context(vec![song(ONE)], 0, None, None, 0);
        // The second time it's stuck: the first one is loaded again, which needs Spotify.
        let uid = engine.queue.lock().current().unwrap().uid;
        engine.retried.store(uid, Ordering::Relaxed);
        engine.session().shutdown();
        for _ in 0..60 {
            if heard.lock().iter().any(|e| matches!(e, Event::PlayerError(_))) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(heard.lock().iter().any(|e| matches!(e, Event::PlayerError(_))));
        assert_eq!(engine.flags(), (false, false));
        assert!(engine.is_current(ONE));
        engine.shutdown();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn no_sound_output_is_an_error_and_not_a_song_that_loads_for_ever() {
        let error = stuck(|| panic!("no device")).await.err().unwrap();
        assert!(error.to_string().contains("sound output"));
    }
}
