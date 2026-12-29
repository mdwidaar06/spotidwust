//! The devices menu (Spotify Connect), the sleep timer
//! and the equalizer.
//!
//! Like the rest of the app, nothing here ticks. The sleep timer is a chain
//! of one-shot delays, at most one a minute, each carrying a sequence number
//! so that a changed or cancelled timer ignores the delays still on their
//! way. While a band is dragged, the equalizer reaches the core at most every
//! 60 ms, and once more when the button comes up.
//!
//! While another device plays, the controls drive that device through the
//! Web API: play, pause, skip, seek, volume, shuffle,
//! repeat, playing a list and adding to its queue. Its state is polled every
//! 3 s (15 s while the window is hidden) and shown in the player bar; the
//! built-in player's own state waits aside until playback comes back here.
use super::engine::{Eng, Engine};
use super::last::OTHERWISE;
use super::{err, App, Message};
use crate::platform::Ext;
use iced::{Rectangle, Size, Task};
use serde_json::{json, Value};
use spotidwid_core::engine::PlayerState;
use spotidwid_core::eq::{EqSettings, Preset};
use spotidwid_core::queue::{Item, List, Repeat, Snapshot};
use spotidwid_core::speakers::{self, Speakers};
use spotidwid_core::{Event as CoreEvent, Transport};
use std::time::{Duration, Instant};

/// How often a dragged band or preamp reaches the core.
const EQ_THROTTLE: Duration = Duration::from_millis(60);
/// Songs handed over to another device: the one playing here and what follows.
const HANDOVER: usize = 300;
/// How often the device in use is asked what it plays.
pub const REMOTE_POLL: Duration = Duration::from_secs(3);
/// After a skip, the device needs a moment before it reports the new song.
const AFTER_SKIP: Duration = Duration::from_millis(500);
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
    // The device in use
    /// Ask the device in use what it plays.
    Poll,
    Polled(Result<Value, String>),
    /// What comes next on the device in use.
    Next(Result<Value, String>),
    // This computer's speakers
    /// The list of speakers was opened or closed.
    ShowSpeakers,
    /// Read again which there are.
    FindSpeakers,
    Speakers(Vec<Speakers>),
    /// Play on these; `None` for the computer's default ones.
    UseSpeakers(Option<Speakers>),
    /// The choice was saved, or wasn't.
    UsingSpeakers(Result<(), String>),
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
    /// MilkDrop's presets, from their bar in the full-screen view.
    Presets,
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

impl Found {
    /// During a Jam the built-in player is a device as well. Here it's
    /// "this computer", and not one among the others.
    fn without(mut self, own: &str) -> Self {
        self.playing &= !self.list.iter().any(|d| d.active && d.id == own);
        self.list.retain(|d| d.id != own);
        self
    }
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
    /// The built-in player's own state while the device's is shown.
    pub local: Option<PlayerState>,
    /// The speakers and headphones of this computer, and whether they're listed.
    pub speakers: Vec<Speakers>,
    pub show_speakers: bool,
}

impl DeviceMenu {
    /// The device in use instead of this computer. It's let go as soon as
    /// the built-in player plays again (see `local_state`).
    pub fn elsewhere(&self) -> Option<&Device> {
        self.remote.as_ref()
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

    /// The song ended. True when the timer was waiting for that; it's off now.
    pub fn song_ended(&mut self) -> bool {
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

const SONG_ENDED: &str = "Sleep timer: paused at the end of the song";

/// Whether the song in `old`, last seen `was_at` ms in, played to its end
/// before `new` (rather than being skipped).
fn song_over(old: &PlayerState, was_at: u32, new: &PlayerState) -> bool {
    let (Some(then), Some(now)) = (&old.item, &new.item) else { return false };
    let near_its_end = then.duration_ms > 0 && was_at + 2500 >= then.duration_ms;
    old.playing && near_its_end && (then.uri != now.uri || new.position_ms + 5000 < was_at)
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
    /// The headphones or speakers they are for, once something played.
    pub on: Option<String>,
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
                match p.kind {
                    PopoverKind::Devices => {
                        self.ctl.devices.show_speakers = false;
                        return Task::batch([self.fetch_devices(), self.fetch_speakers()]);
                    }
                    PopoverKind::Presets => return self.milk_list(),
                    PopoverKind::Sleep => {}
                }
            }
            Ctl::Close => self.ctl.popover = None,
            Ctl::RefreshDevices => return Task::batch([self.fetch_devices(), self.fetch_speakers()]),
            Ctl::ShowSpeakers => self.ctl.devices.show_speakers ^= true,
            Ctl::FindSpeakers => return self.fetch_speakers(),
            Ctl::Speakers(found) => self.ctl.devices.speakers = found,
            Ctl::UseSpeakers(chosen) => return self.use_speakers(chosen),
            Ctl::UsingSpeakers(saved) => return self.using_speakers(saved),
            Ctl::Devices(seq, _) if seq != self.ctl.devices.seq => {}
            Ctl::Devices(_, result) => {
                // While a device is shown, the player bar mirrors it: what plays
                // here is in `local`, and it isn't playing (or the device would
                // have been let go).
                let playing_here = self.ctl.devices.remote.is_none() && self.player.playing;
                let d = &mut self.ctl.devices;
                d.loading = false;
                match result {
                    Ok(found) => {
                        d.error = None;
                        // The built-in player isn't a Spotify Connect device, so
                        // Spotify can't tell when it plays: then it's in use.
                        // In a Jam it may name the host's.
                        let guest = self.jam.guest();
                        let active = if playing_here || guest { None } else { found.list.iter().find(|x| x.active).cloned() };
                        // Soloist is this computer's player, active or not.
                        let active = active.or_else(|| self.engine.bound.clone());
                        d.remote_playing = active.is_some() && found.playing;
                        d.list = found.list;
                        return self.set_remote(active);
                    }
                    Err(e) => d.error = Some(e),
                }
            }
            Ctl::UseDevice(to) => return self.use_device(to),
            // It isn't wanted any more: the player was changed meanwhile.
            Ctl::Switched(to, _) if self.ctl.devices.switching.as_ref() != Some(&to) => {}
            Ctl::Switched(to, result) => {
                self.ctl.devices.switching = None;
                match result {
                    Ok(()) => {
                        self.ctl.popover = None;
                        return self.switched(to);
                    }
                    Err(e) => {
                        self.toast(format!("Couldn't switch devices: {e}"));
                        // Soloist is this computer's player all the same.
                        if let (None, Some(bound)) = (&self.ctl.devices.remote, &self.engine.bound) {
                            return self.set_remote(Some(bound.clone()));
                        }
                    }
                }
            }
            Ctl::Poll => return self.poll_remote(),
            Ctl::Polled(Ok(playback)) => return self.apply_remote(&playback),
            // A missed poll changes nothing; the next one tries again.
            Ctl::Polled(Err(e)) => log::debug!("polling the device in use: {e}"),
            Ctl::Next(Ok(next)) if self.ctl.devices.remote.is_some() && !self.soloist_plays() && self.last.is_none() => {
                self.queue = remote_queue(&next, &self.player);
                return self.queue_covers();
            }
            Ctl::Next(Ok(_)) => {}
            Ctl::Next(Err(e)) => log::debug!("asking for the queue of the device in use: {e}"),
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
                // The built-in player does this one itself, so not a note of the
                // next song is heard.
                let core = self.core.clone();
                let tell = Task::perform(async move { core.pause_after_song(choice == SleepChoice::EndOfSong).await }, |()| Message::Done(Ok(())));
                return match wake {
                    Some((seq, after)) => Task::batch([tell, wake_after(seq, after)]),
                    None => tell,
                };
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

    /// The built-in player (or the demo's) paused at the end of a song, as asked.
    pub(super) fn sleep_song_ended(&mut self) {
        if self.ctl.sleep.song_ended() {
            self.toast(SONG_ENDED);
        }
    }

    /// What plays really is, after something it was asked to do failed.
    pub(super) fn resync_player(&self) -> Task<Message> {
        if self.demo {
            return Task::none();
        }
        if self.soloist_plays() {
            let core = self.core.clone();
            return Task::future(async move { core.soloist_say_again().await }).discard();
        }
        if self.ctl.devices.remote.is_some() {
            return self.poll_remote();
        }
        let core = self.core.clone();
        Task::perform(async move { core.player_state().await }, |state| Message::Ext(Ext::Core(Box::new(CoreEvent::PlayerState(state)))))
    }

    /// Lists the speakers, off the interface's thread: it may take a moment.
    pub(super) fn fetch_speakers(&self) -> Task<Message> {
        if self.demo {
            return Task::done(Ctl::Speakers(crate::demo::speakers()).into());
        }
        Task::perform(tokio::task::spawn_blocking(speakers::list), |found| Ctl::Speakers(found.unwrap_or_default()).into())
    }

    fn use_speakers(&mut self, chosen: Option<Speakers>) -> Task<Message> {
        self.ctl.devices.show_speakers = false;
        if self.core.settings().speakers == chosen {
            return Task::none();
        }
        let core = self.core.clone();
        Task::perform(async move { core.set_speakers(chosen).await.map_err(err) }, |result| Ctl::UsingSpeakers(result).into())
    }

    fn using_speakers(&mut self, saved: Result<(), String>) -> Task<Message> {
        if let Err(e) = saved {
            self.toast(format!("Couldn't save the setting: {e}"));
            return Task::none();
        }
        // Soloist only takes them up as it starts. It goes on where it was.
        if self.engine.engine == Engine::Soloist && self.engine.bound.is_some() && !self.demo {
            self.toast("Soloist starts again to use them. The music comes back in a moment.");
            return self.start_soloist();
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
                Ok(parse_devices(&devices.map_err(err)?, &playback.unwrap_or(Value::Null)).without(&core.own_device()))
            },
            move |r| Ctl::Devices(seq, r).into(),
        )
    }

    /// Moves playback. From here to a device, what's playing goes along: the
    /// song, at the same moment, and what's queued after it.
    pub(super) fn use_device(&mut self, to: Output) -> Task<Message> {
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
            self.ctl.popover = None;
            tasks.push(self.switched(to));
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

    /// Lets a device go on with what the account played last.
    pub(super) fn go_on_there(&mut self, id: String) -> Task<Message> {
        let to = Output::Device(id.clone());
        if self.demo {
            return self.switched(to);
        }
        self.ctl.devices.switching = Some(to.clone());
        let core = self.core.clone();
        Task::perform(async move { core.web.transfer(&id, true).await.map_err(err) }, move |r| Ctl::Switched(to, r).into())
    }

    /// A switch went through.
    fn switched(&mut self, to: Output) -> Task<Message> {
        let d = &mut self.ctl.devices;
        match to {
            Output::Here => self.set_remote(None),
            Output::Device(id) => {
                for x in &mut d.list {
                    x.active = x.id == id;
                }
                d.remote_playing = true;
                let device = d.list.iter().find(|x| x.id == id).cloned();
                let task = self.set_remote(device);
                // The device takes a moment to report what it plays now.
                // What plays there isn't the Jam.
                Task::batch([task, self.poll_after(AFTER_SKIP), self.leave_jam()])
            }
        }
    }

    /// Starts or stops showing a device in place of the built-in player.
    pub(super) fn set_remote(&mut self, device: Option<Device>) -> Task<Message> {
        let d = &mut self.ctl.devices;
        let was = d.remote.is_some();
        let same = d.remote.as_ref().map(|r| &r.id) == device.as_ref().map(|r| &r.id);
        d.remote = device;
        match (was, d.remote.is_some()) {
            (false, true) => {
                // Keep what the built-in player has, to put back later.
                d.local = Some(self.player.clone());
                if self.last.is_none() {
                    self.queue = Snapshot::default();
                }
                self.show_soloist().unwrap_or_else(|| self.poll_remote())
            }
            (true, false) => {
                d.remote_playing = false;
                let shown = match d.local.take() {
                    Some(local) => {
                        let old = std::mem::replace(&mut self.player, local);
                        self.anchor = Instant::now();
                        self.after_player_change(&old)
                    }
                    None => Task::none(),
                };
                Task::batch([shown, self.own_queue()])
            }
            (true, true) if !same => self.show_soloist().unwrap_or_else(|| self.poll_remote()),
            _ => Task::none(),
        }
    }

    /// Asks the built-in player for its queue, to show that again.
    pub(super) fn own_queue(&self) -> Task<Message> {
        if self.demo {
            return Task::none();
        }
        let core = self.core.clone();
        Task::perform(async move { core.queue().await }, |q| Message::Ext(Ext::Core(Box::new(CoreEvent::Queue(q)))))
    }

    /// Soloist is the device in use, and tells what it plays by itself.
    pub fn soloist_plays(&self) -> bool {
        self.on_soloist() && self.engine.heard.as_ref().is_some_and(|h| h.active)
    }

    /// The visualisers can hear what plays: the built-in player, or Soloist on Windows and a Mac.
    pub fn music_heard(&self) -> bool {
        self.ctl.devices.remote.is_none() || self.on_soloist() && (self.demo || self.core.hears_soloist())
    }

    /// Shows what Soloist plays, if it's the one in use.
    pub(super) fn show_soloist(&mut self) -> Option<Task<Message>> {
        if !self.soloist_plays() {
            return None;
        }
        let heard = self.engine.heard.clone()?;
        // It was said a moment ago at most, unless it's shown again.
        let mut state = heard.player;
        if state.playing && !state.buffering {
            let since = self.engine.heard_at.map_or(0, |at| at.elapsed().as_millis() as u32);
            state.position_ms = state.position_ms.saturating_add(since);
        }
        if state.item.is_some() || self.last.is_none() {
            if let Some(next) = &self.engine.next {
                self.queue = next.clone();
            }
            self.queue.current = state.item.clone();
        }
        Some(self.show_remote(state))
    }

    /// A state report from the built-in player. While a device is shown it
    /// is kept aside, unless the built-in player plays: then this computer is
    /// the one in use again, and its state is shown.
    pub(super) fn local_state(&mut self, state: PlayerState) -> Option<PlayerState> {
        let d = &mut self.ctl.devices;
        if d.remote.is_none() {
            return Some(state);
        }
        // With Soloist it's about to stop.
        if state.playing && self.engine.engine == Engine::BuiltIn {
            d.remote = None;
            d.remote_playing = false;
            d.local = None;
            return Some(state);
        }
        d.local = Some(state);
        None
    }

    /// Asks the device in use what comes next, if that's on screen or may be soon.
    pub(super) fn poll_queue(&self) -> Task<Message> {
        if self.demo || self.ctl.devices.remote.is_none() || self.soloist_plays() {
            return Task::none();
        }
        let core = self.core.clone();
        Task::perform(async move { core.web.playback_queue().await.map_err(err) }, |r| Ctl::Next(r).into())
    }

    fn poll_remote(&self) -> Task<Message> {
        // Soloist says it by itself, sooner than Spotify does.
        if self.soloist_plays() || self.demo || self.ctl.devices.remote.is_none() {
            return Task::none();
        }
        let core = self.core.clone();
        Task::perform(async move { core.web.playback().await.map_err(err) }, |r| Ctl::Polled(r).into())
    }

    pub(super) fn poll_after(&self, after: Duration) -> Task<Message> {
        if self.demo {
            return Task::none();
        }
        Task::perform(tokio::time::sleep(after), |_| Ctl::Poll.into())
    }

    /// What the device in use reported: show it in the player bar.
    fn apply_remote(&mut self, playback: &Value) -> Task<Message> {
        if self.soloist_plays() {
            return Task::none();
        }
        let Some(state) = remote_state(playback, &self.player) else {
            // Nothing plays: the song from last time waits, whatever was tried with it.
            if self.last.is_some() {
                self.player.position_ms = self.position_ms();
                (self.player.playing, self.player.buffering) = (false, false);
                self.anchor = Instant::now();
            }
            return Task::none();
        };
        let device = &playback["device"];
        let d = &mut self.ctl.devices;
        let Some(remote) = d.remote.as_mut() else { return Task::none() };
        // Playback moved on to another device (from a phone, say): follow it.
        if let Some(id) = device["id"].as_str().filter(|id| *id != remote.id) {
            remote.id = id.to_string();
            remote.name = device["name"].as_str().unwrap_or("Unknown device").to_string();
            remote.kind = device["type"].as_str().unwrap_or_default().to_string();
        }
        remote.volume = device["volume_percent"].as_u64().map(|v| v.min(100) as u32);
        self.show_remote(state)
    }

    /// Shows what the device in use plays.
    fn show_remote(&mut self, state: PlayerState) -> Task<Message> {
        let state = self.or_last_song(state);
        self.ctl.devices.remote_playing = state.playing;
        // Another device only says what it plays every few seconds: its song
        // ended if it was about to when something else (or it again) started.
        let was_at = self.position_ms();
        let old = std::mem::replace(&mut self.player, state);
        self.anchor = Instant::now();
        let ended = song_over(&old, was_at, &self.player);
        let mut after = self.after_player_change(&old);
        if old.item.as_ref().map(|i| &i.uri) != self.player.item.as_ref().map(|i| &i.uri) {
            after = Task::batch([after, self.poll_queue()]);
        }
        if ended && self.ctl.sleep.song_ended() {
            return Task::batch([after, self.sleep_pause(SONG_ENDED)]);
        }
        after
    }

    /// This would play, and Soloist isn't there to do it. What the built-in
    /// player still plays can be stopped until then, and the volume is kept.
    pub(super) fn soloist_away(&self, action: Transport) -> bool {
        let still = match action {
            Transport::Volume(_) | Transport::Pause => true,
            Transport::Toggle => self.player.playing,
            _ => false,
        };
        self.engine.waiting() && self.ctl.devices.remote.is_none() && !still
    }

    /// Sends a transport action to the device in use (None: none is).
    pub(super) fn remote_transport(&self, action: Transport) -> Option<Task<Message>> {
        // The buttons are the Jam's, but how loud it is here isn't.
        if self.jam.guest() && !(self.on_soloist() && matches!(action, Transport::Volume(_))) {
            return None;
        }
        // `Message::Transport` has already flipped `playing` to what's wanted.
        let stop = action == Transport::Pause || action == Transport::Toggle && !self.player.playing && self.player.item.is_some();
        let id = match (&self.ctl.devices.remote, &self.engine.bound) {
            (Some(remote), _) => remote.id.clone(),
            // Soloist is about to take over. What plays until then is the built-in player.
            (None, Some(bound)) if !stop => bound.id.clone(),
            _ if action != Transport::Toggle && self.soloist_away(action) => return Some(Task::done(Eng::NotYet.into())),
            _ => return None,
        };
        if self.demo {
            return Some(Task::none());
        }
        if self.soloist_plays() {
            // `Toggle` was flipped already, so it plays now if it's to stop.
            let core = self.core.clone();
            return Some(Task::perform(async move { core.soloist_transport(action, stop).await.map_err(err) }, Message::Done));
        }
        use reqwest::Method;
        let play = match action {
            Transport::Toggle => Some(self.player.playing || self.player.item.is_none()),
            Transport::Play => Some(true),
            Transport::Pause => Some(false),
            _ => None,
        };
        let device = ("device_id", id);
        let (method, path, query): (Method, &'static str, Vec<(&'static str, String)>) = match action {
            _ if play == Some(true) => (Method::PUT, "play", vec![device]),
            _ if play == Some(false) => (Method::PUT, "pause", vec![device]),
            Transport::Next => (Method::POST, "next", vec![device]),
            Transport::Previous => (Method::POST, "previous", vec![device]),
            Transport::Seek(ms) => (Method::PUT, "seek", vec![("position_ms", ms.to_string()), device]),
            Transport::Volume(v) => (Method::PUT, "volume", vec![("volume_percent", ((v.clamp(0.0, 1.0) * 100.0).round() as u32).to_string()), device]),
            Transport::Shuffle(on) => (Method::PUT, "shuffle", vec![("state", on.to_string()), device]),
            Transport::Repeat(r) => (Method::PUT, "repeat", vec![("state", repeat_state(r).to_string()), device]),
            Transport::Toggle | Transport::Play | Transport::Pause => unreachable!("handled above"),
        };
        let skip = matches!(action, Transport::Next | Transport::Previous);
        let core = self.core.clone();
        Some(Task::perform(
            async move {
                core.web.remote(method, path, &query).await.map_err(err)?;
                if skip {
                    tokio::time::sleep(AFTER_SKIP).await;
                }
                Ok(skip)
            },
            |r: Result<bool, String>| match r {
                Ok(true) => Ctl::Poll.into(),
                Ok(false) => Message::Done(Ok(())),
                Err(e) => Message::Done(Err(e)),
            },
        ))
    }

    /// Plays songs from `index` on, on the device in use or else right here.
    /// `at` starts the first one part-way in.
    pub(super) fn play_from(&self, items: Vec<Item>, index: usize, name: Option<String>, uri: Option<String>, at: u32) -> Task<Message> {
        if let Some(task) = self.remote_play(items.iter().map(|i| i.uri.clone()).collect(), index, uri.clone(), at) {
            return task;
        }
        let core = self.core.clone();
        Task::perform(async move { core.play_context(items, index, name, uri, at).await.map_err(err) }, Message::Done)
    }

    /// Plays songs on the device in use (None: none is). A playlist or album
    /// plays as itself, from the song picked; anything else as a list of songs.
    /// `at` starts the first one part-way in (an episode's resume point).
    pub(super) fn remote_play(&self, uris: Vec<String>, index: usize, context: Option<String>, at: u32) -> Option<Task<Message>> {
        let device = self.ctl.devices.remote.as_ref().or(self.engine.bound.as_ref());
        if device.is_none() && self.engine.engine != Engine::Soloist {
            return None;
        }
        let mut body = remote_play_body(&uris, index, context.as_deref());
        if at > 0 {
            body["position_ms"] = json!(at);
        }
        let play = match device {
            Some(device) => self.play_there(device.id.clone(), body),
            // It starts once Soloist is there.
            None => Task::done(Eng::Hold(body).into()),
        };
        // Something of one's own: that's leaving somebody else's Jam, and first.
        Some(if self.jam.guest() { self.leave_jam().chain(play) } else { play })
    }

    /// Plays that on a device.
    pub(super) fn play_there(&self, id: String, mut body: Value) -> Task<Message> {
        if self.demo {
            return Task::none();
        }
        let core = self.core.clone();
        // What to play if that can't be (see `last::body`).
        let other = body.as_object_mut().and_then(|b| b.remove(OTHERWISE));
        Task::perform(
            async move {
                match (core.web.remote_play(&id, Some(body)).await, other) {
                    (Err(_), Some(other)) => core.web.remote_play(&id, Some(other)).await.map_err(err)?,
                    (played, _) => played.map_err(err)?,
                };
                tokio::time::sleep(AFTER_SKIP).await;
                Ok(())
            },
            |r: Result<(), String>| match r {
                Ok(()) => Ctl::Poll.into(),
                Err(e) => Message::Done(Err(e)),
            },
        )
    }

    /// Adds songs to the end of the device's queue (None: no device in use).
    /// Other devices can't take a song to play next, only at the end.
    pub(super) fn remote_queue_add(&self, uris: Vec<String>, next: bool) -> Option<Task<Message>> {
        // In somebody else's Jam it's the Jam's queue.
        self.ctl.devices.remote.as_ref().filter(|_| !self.jam.guest())?;
        let note = if next { "Added to the queue, after what you added before" } else { "Added to queue" };
        let applied = move |r: Result<(), String>| Message::Lib(super::library::Lib::Applied(None, r.map(|()| note.to_string())));
        if self.demo {
            return Some(Task::done(applied(Ok(()))));
        }
        let core = self.core.clone();
        // Soloist itself only takes songs.
        if self.soloist_plays() && uris.iter().all(|uri| uri.starts_with("spotify:track:")) {
            return Some(Task::perform(async move { core.soloist_queue_add(&uris).await.map_err(err) }, applied));
        }
        let add = Task::perform(
            async move {
                for uri in uris {
                    core.web.remote(reqwest::Method::POST, "queue", &[("uri", uri)]).await.map_err(err)?;
                }
                Ok(())
            },
            applied,
        );
        Some(add.chain(self.poll_queue()))
    }

    /// Plays a song of the device's queue. In the playlist or album that plays,
    /// that goes at once; to one added by hand it skips there.
    pub(super) fn remote_jump(&self, list: List, index: usize) -> Option<Task<Message>> {
        let device = self.ctl.devices.remote.as_ref().filter(|_| !self.jam.guest())?;
        let core = self.core.clone();
        let q = &self.queue;
        if let (List::Context, Some(item), Some(context)) = (list, q.upcoming.get(index), &q.context_uri) {
            if starts_anywhere(context) {
                return Some(self.play_there(device.id.clone(), json!({ "context_uri": context, "offset": { "uri": item.uri } })));
            }
        }
        let n = index + 1 + if list == List::Context { q.queue.len() } else { 0 };
        if self.soloist_plays() {
            return Some(Task::perform(async move { core.soloist_skip(n).await.map_err(err) }, Message::Done));
        }
        // Elsewhere each skip goes through Spotify: as a list it's one step.
        let uris: Vec<&String> = q.queue.iter().chain(&q.upcoming).skip(n - 1).map(|i| &i.uri).collect();
        Some(self.play_there(device.id.clone(), json!({ "uris": uris })))
    }

    /// Shows the player as paused, right where it is. Returns how it was.
    pub(super) fn show_paused(&mut self) -> PlayerState {
        let old = self.player.clone();
        self.player.position_ms = self.position_ms();
        self.player.playing = false;
        self.anchor = Instant::now();
        old
    }

    /// Pauses the built-in player at once, as the play button would.
    pub(super) fn pause_here(&mut self) -> Task<Message> {
        if !self.player.playing {
            return Task::none();
        }
        let old = self.show_paused();
        Task::batch([self.transport(Transport::Pause), self.after_player_change(&old)])
    }

    /// The sleep timer ran out: pause whatever plays, here or on the device in use.
    fn sleep_pause(&mut self, note: &str) -> Task<Message> {
        if self.ctl.devices.elsewhere().is_some() {
            if !self.ctl.devices.remote_playing {
                return Task::none();
            }
            self.ctl.devices.remote_playing = false;
            self.toast(note);
            let old = self.show_paused();
            let pause = self.remote_transport(Transport::Pause).unwrap_or_else(Task::none);
            return Task::batch([pause, self.after_player_change(&old)]);
        }
        if !self.player.playing {
            return Task::none();
        }
        self.toast(note);
        self.pause_here()
    }

    /// Spotify Soloist plays its own audio: the equalizer can't reach it.
    fn eq_locked(&self) -> bool {
        self.engine.engine == Engine::Soloist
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

/// The player bar's state from `/me/player`, keeping what it doesn't say
/// (None: nothing is playing anywhere).
pub fn remote_state(playback: &Value, shown: &PlayerState) -> Option<PlayerState> {
    let device = &playback["device"];
    if !device.is_object() {
        return None;
    }
    let item = spotidwid_core::web::to_item(&playback["item"], None);
    Some(PlayerState {
        ready: true,
        playing: playback["is_playing"].as_bool().unwrap_or(false),
        buffering: false,
        position_ms: playback["progress_ms"].as_u64().unwrap_or(0).min(u32::MAX as u64) as u32,
        lead_ms: 0,
        volume: device["volume_percent"].as_f64().map(|v| (v / 100.0).clamp(0.0, 1.0)).unwrap_or(shown.volume),
        shuffle: playback["shuffle_state"].as_bool().unwrap_or(false),
        repeat: match playback["repeat_state"].as_str() {
            Some("context") => Repeat::Context,
            Some("track") => Repeat::Track,
            _ => Repeat::Off,
        },
        // The quality on another device isn't reported.
        codec: "",
        bitrate: 0,
        item,
    })
}

/// What comes next on another device, from `/me/player/queue`. It doesn't
/// tell songs added by hand from the list's own.
fn remote_queue(next: &Value, shown: &PlayerState) -> Snapshot {
    let item = |v: &Value| spotidwid_core::web::to_item(v, None).map(Item::fresh);
    Snapshot {
        current: item(&next["currently_playing"]).or_else(|| shown.item.clone()),
        upcoming: next["queue"].as_array().map(|all| all.iter().filter_map(item).collect()).unwrap_or_default(),
        shuffle: shown.shuffle,
        repeat: shown.repeat,
        ..Snapshot::default()
    }
}

fn repeat_state(r: spotidwid_core::queue::Repeat) -> &'static str {
    match r {
        Repeat::Off => "off",
        Repeat::Context => "context",
        Repeat::Track => "track",
    }
}

/// What the repeat button goes to next: off, the whole list, this song.
pub fn next_repeat(repeat: Repeat) -> Repeat {
    match repeat {
        Repeat::Off => Repeat::Context,
        Repeat::Context => Repeat::Track,
        Repeat::Track => Repeat::Off,
    }
}

/// Whether Spotify starts this at a song of one's choice. It refuses that for
/// artists ("Can't have offset for context type"), Liked Songs and the like.
fn starts_anywhere(context: &str) -> bool {
    [":playlist:", ":album:", ":show:"].iter().any(|kind| context.contains(kind))
}

/// The body of `PUT /me/player/play`: a playlist, album or podcast plays as
/// itself from the song picked, anything else as up to 500 songs from there.
pub fn remote_play_body(uris: &[String], index: usize, context: Option<&str>) -> Value {
    match (context.filter(|c| starts_anywhere(c)), uris.get(index)) {
        (Some(c), Some(uri)) => json!({ "context_uri": c, "offset": { "uri": uri } }),
        (Some(c), None) => json!({ "context_uri": c }),
        (None, _) => json!({ "uris": uris.iter().skip(index).take(500).collect::<Vec<_>>() }),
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
    fn end_of_song_pauses_once_when_the_song_ends() {
        let mut timer = SleepTimer::default();
        assert!(!timer.song_ended(), "off: nothing to do");
        assert_eq!(timer.set(SleepChoice::EndOfSong, Instant::now()), None);
        assert_eq!(timer.choice(), SleepChoice::EndOfSong);
        assert!(timer.song_ended());
        assert_eq!(timer.mode, Sleep::Off);
        assert!(!timer.song_ended());
        // A countdown doesn't care about songs.
        let (seq, _) = timer.set(SleepChoice::Minutes(10), Instant::now()).unwrap();
        assert!(!timer.song_ended());
        assert!(matches!(timer.wake(seq, Instant::now()), Wake::Again(_)));
    }

    #[test]
    fn a_song_is_over_when_it_ran_out_not_when_it_was_skipped() {
        let playing = |name: &str, position_ms: u32| PlayerState {
            item: Some(spotidwid_core::queue::Item { uri: format!("spotify:track:{name}"), duration_ms: 200_000, ..Default::default() }),
            playing: true,
            position_ms,
            ..PlayerState::default()
        };
        let old = playing("a", 197_000);
        assert!(song_over(&old, 199_800, &playing("b", 900)));
        assert!(song_over(&old, 199_800, &playing("a", 900)), "on repeat, it starts again");
        assert!(!song_over(&old, 199_800, &playing("a", 199_900)), "still going");
        assert!(!song_over(&playing("a", 60_000), 63_000, &playing("b", 0)), "skipped");
        assert!(!song_over(&playing("a", 60_000), 63_000, &playing("a", 0)), "started over");
        assert!(!song_over(&PlayerState { playing: false, ..old.clone() }, 199_800, &playing("b", 0)), "wasn't playing");
        assert!(!song_over(&PlayerState::default(), 0, &playing("b", 0)));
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
        assert_eq!(menu.elsewhere().map(|d| d.id.as_str()), Some("a"));
    }

    #[test]
    fn the_device_in_use_reports_into_the_player_bar() {
        let shown = PlayerState { volume: 0.3, ..PlayerState::default() };
        let playback = json!({
            "is_playing": true, "progress_ms": 61000, "shuffle_state": true, "repeat_state": "context",
            "device": { "id": "a", "volume_percent": 55 },
            "item": { "uri": "spotify:track:1", "id": "1", "name": "Song", "duration_ms": 200000, "artists": [], "album": { "name": "Album", "images": [] } }
        });
        let s = remote_state(&playback, &shown).expect("a device plays");
        assert!(s.playing && s.shuffle);
        assert_eq!((s.position_ms, s.repeat), (61000, Repeat::Context));
        assert!((s.volume - 0.55).abs() < 1e-9);
        assert_eq!(s.item.as_ref().map(|i| i.name.as_str()), Some("Song"));
        // No volume reported: the one shown stays.
        let quiet = json!({ "is_playing": false, "device": { "id": "a" } });
        assert!((remote_state(&quiet, &shown).unwrap().volume - 0.3).abs() < 1e-9);
        assert!(remote_state(&Value::Null, &shown).is_none(), "nothing playing anywhere");
    }

    #[test]
    fn lists_play_on_another_device_as_themselves_when_they_can() {
        let uris: Vec<String> = (0..3).map(|i| format!("spotify:track:{i}")).collect();
        let playlist = remote_play_body(&uris, 1, Some("spotify:playlist:p"));
        assert_eq!(playlist, json!({ "context_uri": "spotify:playlist:p", "offset": { "uri": "spotify:track:1" } }));
        let liked = remote_play_body(&uris, 1, Some("spotify:user:me:collection"));
        assert_eq!(liked, json!({ "uris": ["spotify:track:1", "spotify:track:2"] }));
        // Spotify can't start an artist at a song: the songs themselves, then.
        assert_eq!(remote_play_body(&uris, 1, Some("spotify:artist:a")), liked);
        assert_eq!(remote_play_body(&uris, 2, Some("spotify:show:s"))["context_uri"], "spotify:show:s");
        assert_eq!(remote_play_body(&uris, 0, None)["uris"].as_array().map(Vec::len), Some(3));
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
