//! The built-in player: librespot plays Spotify's own streams on this
//! computer, and Spotidwid decides what plays next (see `queue.rs`).
use crate::analysis::Analyzer;
use crate::auth::Grant;
use crate::eq::Equalizer;
use crate::queue::{Item, List, Queue, Repeat, Snapshot};
use crate::sink::TapSink;
use anyhow::{anyhow, Context, Result};
use librespot_core::{authentication::Credentials, cache::Cache, config::SessionConfig, session::Session, SpotifyUri};
use librespot_playback::{
    audio_backend,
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
    /// Counts the times the player began to load, to tell one from the next.
    loads: AtomicU32,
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
/// A song that takes longer than this to load isn't going to.
const LOAD_LIMIT: Duration = Duration::from_secs(40);

async fn connect(grant: &Grant, cache_dir: &Path) -> Result<Session> {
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

impl Engine {
    pub async fn start(
        events: Events,
        grant: Arc<Grant>,
        analyzer: Arc<Analyzer>,
        eq: Arc<Equalizer>,
        cache_dir: PathBuf,
        options: Options,
    ) -> Result<Arc<Self>> {
        let Options { kbps, normalisation, gapless, volume } = options;
        let session = connect(&grant, &cache_dir).await?;
        let config = PlayerConfig {
            bitrate: bitrate(kbps),
            gapless,
            normalisation,
            position_update_interval: Some(Duration::from_millis(1000)),
            ..PlayerConfig::default()
        };
        let volume_bits = Arc::new(AtomicU64::new(volume.to_bits()));
        let tap = analyzer.clone();
        let backend = audio_backend::find(None).ok_or_else(|| anyhow!("no audio output available"))?;
        let gain = volume_bits.clone();
        let player = Player::new(config, session.clone(), Box::new(Volume(volume_bits.clone())), move || {
            let volume = Volume(gain.clone());
            let gain = Box::new(move || volume.attenuation_factor());
            Box::new(TapSink::new(backend(None, AudioFormat::default()), tap.clone(), eq, gain))
        });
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
            loads: AtomicU32::new(0),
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
                self.analyzer.check_position(&uri_id(&track_id), position_ms);
                self.follow_sound(true, false);
                self.emit_state();
                self.measure_wave(&track_id);
            }
            PlayerEvent::Paused { position_ms, .. } => {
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
                self.watch_load();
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
            PlayerEvent::Stopped { .. } => {
                self.set_clock(false, false, 0);
                self.emit_state();
            }
            _ => {}
        }
    }

    /// Says so when the song now loading never gets there, instead of
    /// showing it as loading for ever.
    fn watch_load(self: &Arc<Self>) {
        let load = self.loads.fetch_add(1, Ordering::Relaxed) + 1;
        let engine = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep(LOAD_LIMIT).await;
            let Some(engine) = engine.upgrade() else { return };
            if engine.loads.load(Ordering::Relaxed) != load || engine.flags() != (true, true) {
                return; // it plays, was paused, or something else was chosen
            }
            log::warn!("a song was still loading after {LOAD_LIMIT:?}");
            // The next try starts with a new connection.
            engine.session().shutdown();
            engine.stop();
            engine.emit_state();
            (engine.events)(Event::PlayerError("The song didn't load. Check the internet connection, then press Play again".into()));
        });
    }

    /// A song wouldn't load. The player also says so about the next song when
    /// it fetches that ahead of time: it's skipped when its turn comes, and the
    /// one playing goes on.
    fn unavailable(self: &Arc<Self>, id: &str) {
        let Some(item) = self.queue.lock().current().filter(|i| i.track_id() == id).cloned() else { return };
        if self.failures.fetch_add(1, Ordering::Relaxed) + 1 >= GIVE_UP {
            (self.events)(Event::PlayerError("Too many songs in a row wouldn't play, so playback stopped".into()));
            self.stop();
            self.emit_state();
        } else if self.session().is_invalid() {
            // Not the song's fault: the connection is gone. Reconnect and load it again.
            let engine = self.clone();
            let (_, position_ms) = self.position();
            tokio::spawn(async move {
                let result = engine.ensure_session().await;
                if engine.queue.lock().current().map(|i| i.uid) != Some(item.uid) {
                    return; // something else was chosen meanwhile
                }
                match result {
                    Ok(()) => engine.load(&item, true, position_ms),
                    Err(e) => {
                        (engine.events)(Event::PlayerError(format!("Lost the connection to Spotify: {e:#}")));
                        engine.stop();
                    }
                }
                engine.emit_state();
            });
        } else {
            (self.events)(Event::PlayerError(format!("{} isn't available to play", item.name)));
            self.advance(false, true);
        }
    }

    /// Measures the whole song from librespot's cache once it's downloaded,
    /// unless that's been done before.
    fn measure_wave(&self, uri: &SpotifyUri) {
        let track = uri_id(uri);
        let Ok(text) = uri.to_uri() else { return };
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
    fn advance(&self, auto: bool, play: bool) {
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
        let session = connect(&self.grant, &self.cache_dir).await?;
        self.player.set_session(session.clone());
        *self.session.lock() = session;
        Ok(())
    }

    pub fn session(&self) -> Session {
        self.session.lock().clone()
    }

    fn load(&self, item: &Item, play: bool, position_ms: u32) {
        match SpotifyUri::from_uri(&item.uri) {
            Ok(uri) => {
                self.analyzer.set_position(item.track_id(), position_ms);
                // Playing as far as the button goes, but the clock waits for
                // the player's Playing event: loading can take a while, or fail.
                self.set_clock(play, play, position_ms);
                self.stopped.store(false, Ordering::Relaxed);
                self.player.load(uri, play, position_ms);
            }
            Err(_) => {
                (self.events)(Event::PlayerError(format!("Can't play {}", item.uri)));
            }
        }
    }

    pub fn play_context(&self, items: Vec<Item>, start: usize, name: Option<String>, uri: Option<String>, position_ms: u32) {
        let first = self.queue.lock().play_context(items, start, name, uri);
        if let Some(item) = first {
            self.load(&item, true, position_ms);
        }
        self.emit_queue();
        self.emit_state();
    }

    pub fn jump(&self, list: List, index: usize) {
        let item = self.queue.lock().jump(list, index);
        if let Some(item) = item {
            self.load(&item, true, 0);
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
        let Some(item) = self.queue.lock().current().cloned() else { return };
        if self.stopped.load(Ordering::Relaxed) {
            self.load(&item, true, 0);
            self.emit_state();
        } else {
            self.player.play();
        }
    }

    pub fn pause(&self) {
        self.player.pause();
    }

    pub fn next(&self) {
        self.advance(false, true);
    }

    /// Pause when the song playing has ended (or don't).
    pub fn pause_after_song(&self, on: bool) {
        self.pause_after.store(on, Ordering::Relaxed);
    }

    pub fn previous(&self) {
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

    pub fn seek(&self, ms: u32) {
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
    uri.to_uri().map(|u| crate::web::id_of(&u).to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::Clock;
    use std::time::{Duration, Instant};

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
}
