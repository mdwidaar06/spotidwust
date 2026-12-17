//! Step 3 of the port: the devices menu (Spotify Connect), the sleep timer
//! and the equalizer.
//!
//! Like the rest of the app, nothing here ticks. The sleep timer is a chain
//! of one-shot delays, at most one a minute, each carrying a sequence number
//! so that a changed or cancelled timer ignores the delays still on their
//! way. While a band is dragged, the equalizer reaches the core at most every
//! 60 ms, and once more when the button comes up.
use super::{err, App, Message};
use iced::{Rectangle, Size, Task};
use serde_json::{json, Value};
use spotidwid_core::engine::PlayerState;
use spotidwid_core::eq::{EqSettings, Preset};
use spotidwid_core::Transport;
use std::time::{Duration, Instant};

/// How often a dragged band or preamp reaches the core.
const EQ_THROTTLE: Duration = Duration::from_millis(60);
/// Songs handed over to another device: the one playing here and what follows.
const HANDOVER: usize = 300;
/// The sleep timer's choices, in minutes.
pub const SLEEP_MINUTES: [u32; 7] = [5, 10, 15, 30, 45, 60, 90];

#[derive(Debug, Clone)]
pub enum Ctl {
    /// A popover's button was pressed, at this place on screen.
    Open(Popover),
    Close,
    // Devices
    RefreshDevices,
    Devices(u64, Result<Found, String>),
    UseDevice(Output),
    Switched(Output, Result<(), String>),
    // Sleep timer
    Sleep(SleepChoice),
    SleepWake(u64),
    // Equalizer
    EqEnabled(bool),
    /// A band's gain; `done` when the drag ended (or there was no drag).
    EqBand { band: usize, db: f64, done: bool },
    EqPreamp { db: f64, done: bool },
    /// A preset by id; "flat" resets.
    EqPreset(&'static str),
    EqFlush(u64),
}

impl From<Ctl> for Message {
    fn from(c: Ctl) -> Self {
        Message::Ctl(c)
    }
}

/// All of it, kept on the app.
#[derive(Debug, Default)]
pub struct Controls {
    pub popover: Option<Popover>,
    pub devices: DeviceMenu,
    pub sleep: SleepTimer,
    pub eq: EqEditor,
}

impl Controls {
    pub fn new(eq: EqSettings) -> Self {
        Controls { eq: EqEditor::new(eq), ..Controls::default() }
    }
}

// --- Popovers ----------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopoverKind {
    Devices,
    Sleep,
}

/// An open popover, above the button that opened it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Popover {
    pub kind: PopoverKind,
    /// From the window's right edge to the middle of the button, and from
    /// the window's bottom edge to the top of the button. The player bar
    /// keeps these buttons at the bottom right, so the popover stays above
    /// its button when the window is resized.
    pub right: f32,
    pub bottom: f32,
}

impl Popover {
    pub fn above(kind: PopoverKind, button: Rectangle, window: Size) -> Self {
        Popover { kind, right: window.width - button.center_x(), bottom: window.height - button.y }
    }
}

// --- Devices -----------------------------------------------------------------

/// Where playback goes: the built-in player, or a Spotify Connect device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    Here,
    Device(String),
}

/// A Spotify Connect device.
#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// Spotify's device type: "Smartphone", "Speaker", "TV"…
    pub kind: String,
    pub volume: Option<u32>,
    pub active: bool,
}

/// What a look for devices found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    pub list: Vec<Device>,
    /// The active device is playing.
    pub playing: bool,
}

/// The devices menu, and which device plays.
#[derive(Debug, Default)]
pub struct DeviceMenu {
    pub list: Vec<Device>,
    pub loading: bool,
    pub error: Option<String>,
    seq: u64,
    /// The switch under way.
    pub switching: Option<Output>,
    /// The device in use instead of this computer, if any.
    pub remote: Option<Device>,
    pub remote_playing: bool,
}

impl DeviceMenu {
    /// The device in use instead of this computer. Music playing here means
    /// this computer is the one in use, whatever Spotify last reported.
    pub fn elsewhere(&self, playing_here: bool) -> Option<&Device> {
        self.remote.as_ref().filter(|_| !playing_here)
    }
    fn output(&self) -> Output {
        match &self.remote {
            Some(d) => Output::Device(d.id.clone()),
            None => Output::Here,
        }
    }
}

/// The devices worth listing from `/me/player/devices` (restricted ones
/// can't be controlled, and one without an id can't be picked), and whether
/// the active one is playing, from `/me/player`.
pub fn parse_devices(devices: &[Value], playback: &Value) -> Found {
    let list: Vec<Device> = devices
        .iter()
        .filter(|d| !d["is_restricted"].as_bool().unwrap_or(false))
        .filter_map(|d| {
            Some(Device {
                id: d["id"].as_str().filter(|id| !id.is_empty())?.to_string(),
                name: d["name"].as_str().unwrap_or("Unknown device").to_string(),
                kind: d["type"].as_str().unwrap_or_default().to_string(),
                volume: d["volume_percent"].as_u64().map(|v| v.min(100) as u32),
                active: d["is_active"].as_bool().unwrap_or(false),
            })
        })
        .collect();
    let playing_id = playback["device"]["id"].as_str();
    let playing = playback["is_playing"].as_bool().unwrap_or(false) && list.iter().any(|d| d.active && Some(d.id.as_str()) == playing_id);
    Found { list, playing }
}

// --- Sleep timer -------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepChoice {
    Off,
    Minutes(u32),
    EndOfSong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sleep {
    #[default]
    Off,
    /// Pauses at `until`; `minutes` is what was picked.
    At { until: Instant, minutes: u32 },
    /// Pauses when the song changes.
    EndOfSong,
}

/// What a wake-up of the sleep timer means.
#[derive(Debug, PartialEq, Eq)]
pub enum Wake {
    /// From an earlier setting: nothing to do.
    Stale,
    /// Not yet: wake again after this long.
    Again(Duration),
    /// Time's up: the timer is off now.
    Expired,
}

#[derive(Debug, Default)]
pub struct SleepTimer {
    pub mode: Sleep,
    seq: u64,
}

impl SleepTimer {
    /// Sets the timer. Returns the first wake-up to schedule, if it needs one.
    pub fn set(&mut self, choice: SleepChoice, now: Instant) -> Option<(u64, Duration)> {
        self.seq += 1;
        self.mode = match choice {
            SleepChoice::Off => Sleep::Off,
            SleepChoice::EndOfSong => Sleep::EndOfSong,
            SleepChoice::Minutes(minutes) => Sleep::At { until: now + Duration::from_secs(minutes as u64 * 60), minutes },
        };
        match self.mode {
            Sleep::At { until, .. } => Some((self.seq, next_wake(until.saturating_duration_since(now)))),
            _ => None,
        }
    }

    pub fn wake(&mut self, seq: u64, now: Instant) -> Wake {
        let Sleep::At { until, .. } = self.mode else { return Wake::Stale };
        if seq != self.seq {
            return Wake::Stale;
        }
        if now >= until {
            self.off();
            return Wake::Expired;
        }
        Wake::Again(next_wake(until - now))
    }

    /// The song changed. True when the timer was waiting for that; it's off now.
    pub fn song_changed(&mut self) -> bool {
        if self.mode != Sleep::EndOfSong {
            return false;
        }
        self.off();
        true
    }

    /// Whole minutes left, rounded up: "Stops in 1 min" until the very end.
    pub fn minutes_left(&self, now: Instant) -> Option<u32> {
        match self.mode {
            Sleep::At { until, .. } => Some(until.saturating_duration_since(now).as_nanos().div_ceil(60_000_000_000) as u32),
            _ => None,
        }
    }

    pub fn choice(&self) -> SleepChoice {
        match self.mode {
            Sleep::Off => SleepChoice::Off,
            Sleep::At { minutes, .. } => SleepChoice::Minutes(minutes),
            Sleep::EndOfSong => SleepChoice::EndOfSong,
        }
    }

    fn off(&mut self) {
        self.mode = Sleep::Off;
        self.seq += 1;
    }
}

/// How long until the next wake-up: to the next whole minute of the
/// countdown, so "Stops in 23 min" stays true, or to the end.
pub fn next_wake(remaining: Duration) -> Duration {
    let minute = Duration::from_secs(60);
    if remaining <= minute {
        return remaining;
    }
    let past = Duration::from_nanos((remaining.as_nanos() % minute.as_nanos()) as u64);
    if past.is_zero() {
        minute
    } else {
        past
    }
}

// --- Equalizer -----------------------------------------------------------------

/// The equalizer as Settings shows it, and when it last reached the core.
#[derive(Debug, Default)]
pub struct EqEditor {
    pub settings: EqSettings,
    /// A change is waiting for the next flush.
    pending: bool,
    seq: u64,
}

impl EqEditor {
    pub fn new(settings: EqSettings) -> Self {
        EqEditor { settings: settings.sanitized(), ..EqEditor::default() }
    }

    /// Sets a band. Editing a band makes the curve your own, and turns the
    /// equalizer on. False when nothing changed.
    pub fn set_band(&mut self, band: usize, db: f64) -> bool {
        let db = snap_db(db);
        let Some(gain) = self.settings.bands.get_mut(band) else { return false };
        if *gain == db {
            return false;
        }
        *gain = db;
        self.settings.preset = "custom".into();
        self.settings.enabled = true;
        true
    }

    /// Sets the preamp. Presets come with one that can be tuned without
    /// losing the preset; changing flat's makes it custom.
    pub fn set_preamp(&mut self, db: f64) -> bool {
        let db = snap_db(db);
        if self.settings.preamp == db {
            return false;
        }
        self.settings.preamp = db;
        if self.settings.preset == "flat" {
            self.settings.preset = "custom".into();
        }
        true
    }

    /// Takes a preset's bands and preamp. Any preset but flat turns the
    /// equalizer on.
    pub fn use_preset(&mut self, p: &Preset) {
        let enabled = p.id != "flat" || self.settings.enabled;
        self.settings = EqSettings { enabled, bands: p.bands.to_vec(), preamp: p.preamp, preset: p.id.to_string() };
    }

    /// A change while dragging: the flush to schedule, unless one is on its way.
    fn throttle(&mut self) -> Option<u64> {
        if self.pending {
            return None;
        }
        self.pending = true;
        Some(self.seq)
    }

    fn flush_due(&self, seq: u64) -> bool {
        self.pending && seq == self.seq
    }

    /// Applying now: flushes still on their way have nothing left to do.
    fn applying(&mut self) {
        self.pending = false;
        self.seq += 1;
    }
}

/// Gains move in half decibels, within ±12 dB.
pub fn snap_db(db: f64) -> f64 {
    if db.is_finite() {
        ((db * 2.0).round() / 2.0).clamp(-12.0, 12.0)
    } else {
        0.0
    }
}

// --- Update ----------------------------------------------------------------------

impl App {
    pub(super) fn controls_update(&mut self, msg: Ctl) -> Task<Message> {
        match msg {
            Ctl::Open(p) => {
                if self.ctl.popover.take().is_some_and(|o| o.kind == p.kind) {
                    return Task::none();
                }
                self.ctl.popover = Some(p);
                self.menu = None;
                if p.kind == PopoverKind::Devices {
                    return self.fetch_devices();
                }
            }
            Ctl::Close => self.ctl.popover = None,
            Ctl::RefreshDevices => return self.fetch_devices(),
            Ctl::Devices(seq, _) if seq != self.ctl.devices.seq => {}
            Ctl::Devices(_, result) => {
                let playing_here = self.player.playing;
                let d = &mut self.ctl.devices;
                d.loading = false;
                match result {
                    Ok(found) => {
                        d.error = None;
                        // The built-in player isn't a Spotify Connect device, so
                        // Spotify can't tell when it plays: then it's in use.
                        d.remote = if playing_here { None } else { found.list.iter().find(|x| x.active).cloned() };
                        d.remote_playing = d.remote.is_some() && found.playing;
                        d.list = found.list;
                    }
                    Err(e) => d.error = Some(e),
                }
            }
            Ctl::UseDevice(to) => return self.use_device(to),
            Ctl::Switched(to, result) => {
                self.ctl.devices.switching = None;
                match result {
                    Ok(()) => {
                        self.switched(to);
                        self.ctl.popover = None;
                    }
                    Err(e) => self.toast(format!("Couldn't switch devices: {e}")),
                }
            }
            Ctl::Sleep(choice) => {
                self.ctl.popover = None;
                let was_on = self.ctl.sleep.mode != Sleep::Off;
                let wake = self.ctl.sleep.set(choice, Instant::now());
                match choice {
                    SleepChoice::Off if was_on => self.toast("Sleep timer off"),
                    SleepChoice::Off => {}
                    SleepChoice::EndOfSong => self.toast("Pausing at the end of this song"),
                    SleepChoice::Minutes(m) => self.toast(format!("Pausing in {m} minutes")),
                }
                if let Some((seq, after)) = wake {
                    return wake_after(seq, after);
                }
            }
            Ctl::SleepWake(seq) => match self.ctl.sleep.wake(seq, Instant::now()) {
                Wake::Stale => {}
                Wake::Again(after) => return wake_after(seq, after),
                Wake::Expired => return self.sleep_pause("Sleep timer: paused"),
            },
            Ctl::EqEnabled(_) | Ctl::EqBand { .. } | Ctl::EqPreamp { .. } | Ctl::EqPreset(_) if self.eq_locked() => {}
            Ctl::EqEnabled(on) => {
                self.ctl.eq.settings.enabled = on;
                self.apply_eq();
            }
            Ctl::EqBand { band, db, done } => {
                let changed = self.ctl.eq.set_band(band, db);
                return self.eq_changed(changed, done);
            }
            Ctl::EqPreamp { db, done } => {
                let changed = self.ctl.eq.set_preamp(db);
                return self.eq_changed(changed, done);
            }
            Ctl::EqPreset(id) => {
                if let Some(p) = Preset::find(id) {
                    self.ctl.eq.use_preset(p);
                    self.apply_eq();
                }
            }
            Ctl::EqFlush(seq) => {
                if self.ctl.eq.flush_due(seq) {
                    self.apply_eq();
                }
            }
        }
        Task::none()
    }

    /// Escape: closes an open popover. True when there was one.
    pub(super) fn close_popover(&mut self) -> bool {
        self.ctl.popover.take().is_some()
    }

    /// Called by `after_player_change` with the state before the change.
    pub(super) fn controls_after_player(&mut self, old: &PlayerState) -> Task<Message> {
        if self.player.playing && !old.playing {
            // Playing here again: this computer is the device in use.
            self.ctl.devices.remote = None;
            self.ctl.devices.remote_playing = false;
        }
        let uri = |p: &PlayerState| p.item.as_ref().map(|i| i.uri.clone());
        let next_song = old.item.is_some() && self.player.item.is_some() && uri(old) != uri(&self.player);
        if next_song && self.ctl.sleep.song_changed() {
            self.toast("Sleep timer: paused at the end of the song");
            if self.player.playing {
                // `after_player_change` goes on to fade the visualiser out.
                self.player.position_ms = self.position_ms();
                self.player.playing = false;
                self.anchor = Instant::now();
                return self.transport(Transport::Pause);
            }
        }
        Task::none()
    }

    fn fetch_devices(&mut self) -> Task<Message> {
        let d = &mut self.ctl.devices;
        d.seq += 1;
        d.loading = true;
        d.error = None;
        let seq = d.seq;
        if self.demo {
            let mut found = parse_devices(&crate::demo::devices(), &Value::Null);
            let remote = d.remote.as_ref().map(|r| r.id.as_str());
            for x in &mut found.list {
                x.active = Some(x.id.as_str()) == remote;
            }
            found.playing = d.remote_playing;
            return Task::done(Ctl::Devices(seq, Ok(found)).into());
        }
        let core = self.core.clone();
        Task::perform(
            async move {
                let (devices, playback) = tokio::join!(core.web.devices(), core.web.playback());
                Ok(parse_devices(&devices.map_err(err)?, &playback.unwrap_or(Value::Null)))
            },
            move |r| Ctl::Devices(seq, r).into(),
        )
    }

    /// Moves playback. From here to a device, what's playing goes along: the
    /// song, at the same moment, and what's queued after it.
    fn use_device(&mut self, to: Output) -> Task<Message> {
        let d = &self.ctl.devices;
        if d.switching.is_some() {
            return Task::none();
        }
        let from = d.output();
        if to == from {
            self.ctl.popover = None;
            return Task::none();
        }
        let mut tasks = Vec::new();
        let handover = match (&from, &to) {
            (Output::Here, Output::Device(_)) => {
                let handover = self.player.item.as_ref().map(|i| {
                    let uris: Vec<String> = std::iter::once(&i.uri)
                        .chain(self.queue.queue.iter().map(|q| &q.uri))
                        .chain(self.queue.upcoming.iter().map(|q| &q.uri))
                        .take(HANDOVER)
                        .cloned()
                        .collect();
                    json!({ "uris": uris, "position_ms": self.position_ms() })
                });
                tasks.push(self.pause_here());
                handover
            }
            _ => None,
        };
        if self.demo {
            self.switched(to);
            self.ctl.popover = None;
            return Task::batch(tasks);
        }
        self.ctl.devices.switching = Some(to.clone());
        let core = self.core.clone();
        let remote = self.ctl.devices.remote.as_ref().map(|r| r.id.clone());
        let switch = Task::perform(
            {
                let to = to.clone();
                async move {
                    match to {
                        Output::Device(id) => {
                            if handover.is_some() {
                                // The engine is paused already; make sure before the device starts.
                                let _ = core.transport(Transport::Pause).await;
                            }
                            core.web.transfer(&id, true).await.map_err(err)?;
                            if let Some(body) = handover {
                                core.web.remote_play(&id, Some(body)).await.map_err(err)?;
                            }
                            Ok(())
                        }
                        Output::Here => {
                            let Some(id) = remote else { return Ok(()) };
                            let query = [("device_id", id)];
                            core.web.remote(reqwest::Method::PUT, "pause", &query).await.map_err(err)
                        }
                    }
                }
            },
            move |r| Ctl::Switched(to, r).into(),
        );
        tasks.push(switch);
        Task::batch(tasks)
    }

    /// A switch went through.
    fn switched(&mut self, to: Output) {
        let d = &mut self.ctl.devices;
        match to {
            Output::Here => {
                d.remote = None;
                d.remote_playing = false;
            }
            Output::Device(id) => {
                for x in &mut d.list {
                    x.active = x.id == id;
                }
                d.remote = d.list.iter().find(|x| x.id == id).cloned();
                d.remote_playing = true;
            }
        }
    }

    /// Pauses the built-in player at once, as the play button would.
    fn pause_here(&mut self) -> Task<Message> {
        if !self.player.playing {
            return Task::none();
        }
        let old = self.player.clone();
        self.player.position_ms = self.position_ms();
        self.player.playing = false;
        self.anchor = Instant::now();
        Task::batch([self.transport(Transport::Pause), self.after_player_change(&old)])
    }

    /// The sleep timer ran out: pause whatever plays, here or on the device in use.
    fn sleep_pause(&mut self, note: &str) -> Task<Message> {
        if let Some(remote) = self.ctl.devices.elsewhere(self.player.playing).cloned() {
            if !self.ctl.devices.remote_playing {
                return Task::none();
            }
            self.ctl.devices.remote_playing = false;
            self.toast(note);
            if self.demo {
                return Task::none();
            }
            let core = self.core.clone();
            return Task::perform(
                async move {
                    let query = [("device_id", remote.id)];
                    core.web.remote(reqwest::Method::PUT, "pause", &query).await.map_err(err)
                },
                Message::Done,
            );
        }
        if !self.player.playing {
            return Task::none();
        }
        self.toast(note);
        self.pause_here()
    }

    /// Spotify Soloist plays its own audio: the equalizer can't reach it.
    fn eq_locked(&self) -> bool {
        self.core.settings().engine == "soloist"
    }

    /// After an edit: apply now when a drag ended or there was none,
    /// otherwise at most every 60 ms.
    fn eq_changed(&mut self, changed: bool, done: bool) -> Task<Message> {
        if done {
            if changed || self.ctl.eq.pending {
                self.apply_eq();
            }
            return Task::none();
        }
        if !changed {
            return Task::none();
        }
        match self.ctl.eq.throttle() {
            Some(seq) => Task::perform(tokio::time::sleep(EQ_THROTTLE), move |_| Ctl::EqFlush(seq).into()),
            None => Task::none(),
        }
    }

    /// Hands the equalizer to the core, which saves it, and keeps what it kept.
    fn apply_eq(&mut self) {
        self.ctl.eq.applying();
        if self.demo {
            // Nothing to play in demo mode: the equalizer stays here.
            return;
        }
        match self.core.set_equalizer(self.ctl.eq.settings.clone()) {
            Ok(saved) => self.ctl.eq.settings = saved,
            Err(e) => self.toast(format!("Couldn't save the equalizer: {e}")),
        }
    }
}

fn wake_after(seq: u64, after: Duration) -> Task<Message> {
    Task::perform(tokio::time::sleep(after), move |_| Ctl::SleepWake(seq).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use spotidwid_core::eq::PRESETS;

    const MIN: Duration = Duration::from_secs(60);

    #[test]
    fn sleep_timer_wakes_once_a_minute_then_expires() {
        let t0 = Instant::now();
        let mut timer = SleepTimer::default();
        let (seq, first) = timer.set(SleepChoice::Minutes(3), t0).unwrap();
        assert_eq!(first, MIN);
        assert_eq!(timer.minutes_left(t0), Some(3));
        assert_eq!(timer.wake(seq, t0 + MIN), Wake::Again(MIN));
        assert_eq!(timer.minutes_left(t0 + MIN), Some(2));
        // A late wake-up puts the next one back on the minute.
        let late = Duration::from_millis(30);
        assert_eq!(timer.wake(seq, t0 + MIN + late), Wake::Again(MIN - late));
        assert_eq!(timer.minutes_left(t0 + MIN + late), Some(2));
        assert_eq!(timer.wake(seq, t0 + MIN * 2), Wake::Again(MIN));
        assert_eq!(timer.minutes_left(t0 + MIN * 2), Some(1));
        assert_eq!(timer.wake(seq, t0 + MIN * 3), Wake::Expired);
        assert_eq!(timer.mode, Sleep::Off);
        assert_eq!(timer.wake(seq, t0 + MIN * 4), Wake::Stale, "expires once");
    }

    #[test]
    fn changing_the_timer_makes_old_wake_ups_stale() {
        let t0 = Instant::now();
        let mut timer = SleepTimer::default();
        let (first, _) = timer.set(SleepChoice::Minutes(30), t0).unwrap();
        let (second, _) = timer.set(SleepChoice::Minutes(5), t0).unwrap();
        assert_ne!(first, second);
        assert_eq!(timer.wake(first, t0 + MIN * 30), Wake::Stale);
        assert_eq!(timer.choice(), SleepChoice::Minutes(5));
        assert_eq!(timer.set(SleepChoice::Off, t0), None);
        assert_eq!(timer.wake(second, t0 + MIN * 5), Wake::Stale, "turned off");
        assert_eq!(timer.minutes_left(t0), None);
    }

    #[test]
    fn end_of_song_pauses_once_when_the_song_changes() {
        let mut timer = SleepTimer::default();
        assert!(!timer.song_changed(), "off: nothing to do");
        assert_eq!(timer.set(SleepChoice::EndOfSong, Instant::now()), None);
        assert_eq!(timer.choice(), SleepChoice::EndOfSong);
        assert!(timer.song_changed());
        assert_eq!(timer.mode, Sleep::Off);
        assert!(!timer.song_changed());
        // A countdown doesn't care about songs.
        let (seq, _) = timer.set(SleepChoice::Minutes(10), Instant::now()).unwrap();
        assert!(!timer.song_changed());
        assert!(matches!(timer.wake(seq, Instant::now()), Wake::Again(_)));
    }

    #[test]
    fn wake_ups_land_on_whole_minutes_of_the_countdown() {
        assert_eq!(next_wake(MIN * 23 + Duration::from_secs(10)), Duration::from_secs(10));
        assert_eq!(next_wake(MIN * 23), MIN);
        assert_eq!(next_wake(Duration::from_secs(45)), Duration::from_secs(45));
        assert_eq!(next_wake(Duration::ZERO), Duration::ZERO);
        let t0 = Instant::now();
        let mut timer = SleepTimer::default();
        timer.set(SleepChoice::Minutes(1), t0);
        assert_eq!(timer.minutes_left(t0 + Duration::from_secs(59)), Some(1), "rounds up");
        assert_eq!(timer.minutes_left(t0 + MIN * 2), Some(0));
    }

    #[test]
    fn eq_reaches_the_core_at_most_once_per_window() {
        let mut eq = EqEditor::default();
        let first = eq.throttle().unwrap();
        assert_eq!(eq.throttle(), None, "one flush on its way at a time");
        assert!(eq.flush_due(first));
        eq.applying();
        assert!(!eq.flush_due(first));
        let second = eq.throttle().unwrap();
        // The drag ends: applied at once, so the flush on its way is stale.
        eq.applying();
        assert!(!eq.flush_due(second));
        assert!(eq.throttle().is_some());
    }

    #[test]
    fn editing_a_band_makes_the_curve_custom() {
        let mut eq = EqEditor::default();
        eq.use_preset(Preset::find("rock").unwrap());
        assert!(eq.settings.enabled && eq.settings.preset == "rock");
        assert_eq!(eq.settings.preamp, -3.0);
        assert!(eq.set_preamp(-2.0), "tuning a preset's preamp");
        assert_eq!(eq.settings.preset, "rock");
        assert!(!eq.set_band(3, 0.2), "snaps to the same half decibel");
        assert!(eq.set_band(3, 2.74));
        assert_eq!(eq.settings.bands[3], 2.5);
        assert_eq!(eq.settings.preset, "custom");
        assert!(!eq.set_band(10, 1.0), "no such band");
        assert!(eq.set_band(0, 40.0));
        assert_eq!(eq.settings.bands[0], 12.0);
        // Flat keeps it off; a band edit turns it on.
        let mut eq = EqEditor::default();
        eq.use_preset(&PRESETS[0]);
        assert!(!eq.settings.enabled);
        assert!(eq.set_preamp(1.0));
        assert_eq!(eq.settings.preset, "custom");
        assert!(eq.set_band(5, -3.0));
        assert!(eq.settings.enabled);
    }

    #[test]
    fn devices_skip_restricted_ones_and_know_who_plays() {
        let devices = vec![
            json!({ "id": "a", "name": "Phone", "type": "Smartphone", "volume_percent": 140, "is_active": true }),
            json!({ "id": "b", "name": "Car", "type": "Automobile", "is_restricted": true }),
            json!({ "id": null, "name": "Mystery", "type": "Speaker" }),
            json!({ "id": "c", "name": "TV", "type": "TV", "volume_percent": null }),
        ];
        let playback = json!({ "is_playing": true, "device": { "id": "a" } });
        let found = parse_devices(&devices, &playback);
        assert_eq!(found.list.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["Phone", "TV"]);
        assert_eq!(found.list[0].volume, Some(100));
        assert_eq!(found.list[1].volume, None);
        assert!(found.playing);
        assert!(!parse_devices(&devices, &Value::Null).playing, "nothing playing");
        let elsewhere = json!({ "is_playing": true, "device": { "id": "c" } });
        assert!(!parse_devices(&devices, &elsewhere).playing, "only the active device counts");
        let menu = DeviceMenu { remote: found.list.first().cloned(), ..DeviceMenu::default() };
        assert_eq!(menu.elsewhere(false).map(|d| d.id.as_str()), Some("a"));
        assert!(menu.elsewhere(true).is_none(), "playing here wins");
    }

    #[test]
    fn popovers_open_above_their_button() {
        let p = Popover::above(PopoverKind::Devices, Rectangle::new(iced::Point::new(1092.0, 738.0), Size::new(32.0, 32.0)), Size::new(1280.0, 800.0));
        assert_eq!((p.right, p.bottom), (172.0, 62.0));
    }

    #[test]
    fn gains_snap_to_half_decibels() {
        assert_eq!(snap_db(2.26), 2.5);
        assert_eq!(snap_db(-2.24), -2.0);
        assert_eq!(snap_db(-30.0), -12.0);
        assert_eq!(snap_db(f64::NAN), 0.0);
    }
}
