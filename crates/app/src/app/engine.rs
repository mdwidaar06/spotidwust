//! Settings → Playback engine: the built-in player, or Spotify Soloist
//! (Spotify's own Spotify Connect player for desktops; see
//! `spotidwid_core::soloist`).
//!
//! Switching to Soloist: the choice is saved and,
//! once Soloist and an API key are there, Soloist starts in the background.
//! As soon as it shows up as a Spotify Connect device, what plays here moves
//! to it, through the devices menu's own hand-over. Back to the built-in
//! player: Soloist stops, the player bar comes back here if it showed
//! Soloist, and the built-in player starts if it hasn't yet.
//!
//! With Soloist as the engine, Spotidwid starts it at launch instead of the
//! built-in player. Then Soloist only becomes the device the controls drive:
//! nothing starts playing by itself, and music playing
//! on another device stays there.
//!
//! The API key goes straight from the field to the system keyring
//! (`secrets::set`). The interface only ever learns where a key comes from,
//! never its value, and the field's text never reaches a log. Demo mode keeps
//! a pretend key in memory instead, so a demo profile never writes to the
//! real keyring, and it pretends to start Soloist.
//!
//! Nothing here ticks unless Settings shows Soloist: then its status is read
//! every 4 s.
use super::controls::{parse_devices, Ctl, Found, Output};
use super::{err, App, Message, Page};
use crate::ui::progress::{Progress, RESULT_FOR};
use iced::keyboard::{self, key::Named, Key};
use iced::widget::operation as op;
use iced::{event, mouse, time, Event, Subscription, Task};
use serde_json::Value;
use spotidwid_core::config::Settings;
use spotidwid_core::engine::MOST_CROSSFADE;
use spotidwid_core::secrets::{self, Secret, Source};
use spotidwid_core::soloist::{self, Status};
use std::path::PathBuf;
use std::time::Duration;

/// How often Settings reads Soloist's status while it shows it.
const POLL: Duration = Duration::from_secs(4);
/// After Soloist starts: how many times, and how often, to look for it
/// among the Spotify Connect devices (it takes a few seconds to appear).
const LOOKS: u32 = 20;
const LOOK_EVERY: Duration = Duration::from_millis(1500);
/// How long the demo pretends a start takes.
const DEMO_START: Duration = Duration::from_millis(900);
/// Where Soloist is downloaded.
pub const DOWNLOAD_URL: &str = "https://developer.spotify.com/documentation/soloist";
/// Longest shown path, in characters, before its middle gives way to "…".
const PATH_CHARS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    BuiltIn,
    Soloist,
}

impl Engine {
    pub const ALL: [Engine; 2] = [Engine::BuiltIn, Engine::Soloist];

    pub fn label(self) -> &'static str {
        match self {
            Engine::BuiltIn => "Built-in",
            Engine::Soloist => "Spotify Soloist",
        }
    }

    /// The value kept in settings.json.
    pub fn setting(self) -> &'static str {
        match self {
            Engine::BuiltIn => "librespot",
            Engine::Soloist => "soloist",
        }
    }

    pub fn from_setting(value: &str) -> Engine {
        if value == "soloist" {
            Engine::Soloist
        } else {
            Engine::BuiltIn
        }
    }

    /// The Engine row's note: what each one means for the rest of the app.
    pub fn note(self) -> &'static str {
        match self {
            Engine::BuiltIn => "Plays here, with the live waveform, spectrum and EQ.",
            Engine::Soloist => "Spotify's own player, run in the background. Spotify's rules don't let other apps listen to it, so visualisers, MilkDrop, the live waveform, the equalizer and changing the queue need the built-in player.",
        }
    }
}

/// An API key typed into Settings. Its `Debug` never shows it, so it can't
/// reach a log by way of a message.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct KeyDraft(String);

impl KeyDraft {
    pub fn new(text: String) -> Self {
        KeyDraft(text)
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn is_blank(&self) -> bool {
        self.0.trim().is_empty()
    }
}

impl std::fmt::Debug for KeyDraft {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_empty() { "KeyDraft(empty)" } else { "KeyDraft(hidden)" })
    }
}

#[derive(Debug, Clone)]
pub enum Eng {
    /// The Engine segmented control.
    Use(Engine),
    /// How the built-in player plays.
    Quality(u16),
    Levelling(bool),
    /// The slider, 0..1: heard and saved when it's let go.
    Crossfade(f32),
    Play,
    Played(Result<(), String>),
    /// Browse… for soloist.exe, and what the dialog returned.
    Browse,
    Picked(Option<PathBuf>),
    /// Forget the chosen path: look next to Spotidwid and on PATH again.
    ResetPath,
    KeyInput(KeyDraft),
    SaveKey,
    RemoveKey,
    DeviceName(String),
    SaveDeviceName,
    /// A click or Escape while the device name has unsaved edits: did the
    /// field lose focus? (iced's text input has no blur message.)
    CheckBlur,
    Focused(bool),
    Start,
    Started(Result<Status, String>),
    /// Look for Soloist among the Spotify Connect devices: which run of
    /// looks, and which look of it.
    Look { run: u64, attempt: u32 },
    Looked { run: u64, attempt: u32, result: Result<Found, String> },
    Stop,
    /// Read Soloist's status again (Settings shows it).
    Refresh,
    /// The tick or cross on the Start button has shown long enough.
    Ready,
}

impl From<Eng> for Message {
    fn from(e: Eng) -> Self {
        Message::Engine(e)
    }
}

/// Where the API key is kept: the system keyring (with `.env` read as a
/// fallback), or, in demo mode, only in memory.
#[derive(Debug)]
enum KeyStore {
    System,
    Demo { saved: bool },
}

impl KeyStore {
    fn source(&self) -> Option<Source> {
        match self {
            KeyStore::System => secrets::source(Secret::SoloistApiKey),
            KeyStore::Demo { saved } => saved.then_some(Source::Keyring),
        }
    }

    fn save(&mut self, value: &str) -> anyhow::Result<()> {
        match self {
            KeyStore::System => secrets::set(Secret::SoloistApiKey, value),
            KeyStore::Demo { saved } => {
                *saved = !value.trim().is_empty();
                Ok(())
            }
        }
    }

    fn clear(&mut self) -> anyhow::Result<()> {
        match self {
            KeyStore::System => secrets::clear(Secret::SoloistApiKey),
            KeyStore::Demo { saved } => {
                *saved = false;
                Ok(())
            }
        }
    }
}

/// The Playback engine section, kept on the app.
#[derive(Debug)]
pub struct EngineState {
    pub engine: Engine,
    /// How the built-in player plays: the stream's kbps, every song about as
    /// loud as the others, and for how many seconds one runs into the next.
    pub kbps: u16,
    pub levelling: bool,
    pub crossfade: f32,
    /// Soloist's status as last read (never while drawing).
    pub status: Status,
    /// The path chosen in Settings; empty: next to Spotidwid, then PATH.
    pub path: String,
    /// Where the API key comes from, if there is one.
    pub key: Option<Source>,
    pub key_input: KeyDraft,
    pub device_input: String,
    /// The device name as saved, cleaned.
    pub device_saved: String,
    pub start: Progress,
    /// Looking for Soloist among the devices after it started.
    pub looking: bool,
    look_run: u64,
    /// Once Soloist shows up, play there (started from Settings), rather
    /// than only drive it (started at launch).
    take_over: bool,
    /// Why the last start failed.
    pub error: Option<String>,
    /// Soloist has been started once at launch.
    autostarted: bool,
    store: KeyStore,
    /// Demo mode's pretend Soloist is running.
    demo_running: bool,
}

impl EngineState {
    /// From the saved settings. Reads nothing else: `App::engine_refresh`
    /// fills in Soloist's status and the key.
    pub fn new(settings: &Settings, demo: bool) -> Self {
        let device = soloist::clean_device_name(&settings.soloist_device_name);
        EngineState {
            engine: Engine::from_setting(&settings.engine),
            kbps: settings.bitrate,
            levelling: settings.normalisation,
            crossfade: settings.crossfade,
            status: Status::default(),
            path: settings.soloist_path.clone(),
            key: None,
            key_input: KeyDraft::default(),
            device_input: device.clone(),
            device_saved: device,
            start: Progress::Idle,
            looking: false,
            look_run: 0,
            take_over: false,
            error: None,
            autostarted: false,
            store: if demo { KeyStore::Demo { saved: false } } else { KeyStore::System },
            demo_running: false,
        }
    }

    /// Soloist can start: it's been found and there's a key.
    pub fn ready(&self) -> bool {
        self.status.binary.is_some() && self.key.is_some()
    }

    /// The device name field has changes that aren't saved yet.
    pub fn name_edited(&self) -> bool {
        soloist::clean_device_name(&self.device_input) != self.device_saved
    }

    /// Cleans the device name field. The name to save when it changed.
    pub fn take_device_name(&mut self) -> Option<String> {
        let name = soloist::clean_device_name(&self.device_input);
        self.device_input = name.clone();
        if name == self.device_saved {
            return None;
        }
        self.device_saved = name.clone();
        Some(name)
    }

    /// The name Soloist announces itself with: the one it was started with,
    /// while it runs, else the saved one.
    pub fn device_name(&self) -> &str {
        if self.status.running && !self.status.device_name.is_empty() {
            &self.status.device_name
        } else {
            &self.device_saved
        }
    }

    /// The live status line next to Start and Stop.
    pub fn status_line(&self) -> String {
        if self.start == Progress::Busy {
            return "Starting Soloist…".into();
        }
        if self.status.running {
            let name = self.device_name();
            return if self.looking {
                format!("Running as “{name}”. Waiting for it to show up in Spotify Connect…")
            } else if name != self.device_saved {
                format!("Running as “{name}”. Stop and start it to use “{}”.", self.device_saved)
            } else {
                format!("Running as “{name}”")
            };
        }
        if self.status.binary.is_none() {
            return "Not found. Choose it with Browse… above.".into();
        }
        if self.key.is_none() {
            return "No API key. Add yours above.".into();
        }
        match self.error.as_deref().or(self.status.error.as_deref()) {
            Some(e) => e.to_string(),
            None => "Stopped".into(),
        }
    }
}

/// The location row's label.
pub fn location_label() -> &'static str {
    if cfg!(windows) {
        "soloist.exe location"
    } else {
        "Soloist location"
    }
}

/// The location row's note: where Soloist was found, or that it wasn't.
pub fn location_note(found: Option<&str>, chosen: &str) -> String {
    let chosen = chosen.trim().trim_matches('"');
    match found {
        Some(path) => short_path(path, PATH_CHARS),
        None if chosen.is_empty() => "Not found next to Spotidwid or on PATH".into(),
        None => format!("Not found at {}", short_path(chosen, PATH_CHARS - 13)),
    }
}

/// A path of at most `max` characters: the start, "…", then the file name
/// (or as much of its end as fits).
pub fn short_path(path: &str, max: usize) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= max || max < 8 {
        return path.to_string();
    }
    let name = chars.iter().rposition(|c| matches!(c, '/' | '\\')).map_or(chars.len(), |i| chars.len() - i);
    let tail = name.min(max - 8);
    let head = max - 1 - tail;
    chars[..head].iter().chain(std::iter::once(&'…')).chain(&chars[chars.len() - tail..]).collect()
}

/// The API key row's note.
pub fn key_note(source: Option<Source>) -> &'static str {
    match source {
        Some(Source::Keyring) => "Saved in the system keyring",
        Some(Source::Env) => "Read from your .env file (SOLOIST_API_KEY). A key saved here takes its place.",
        None => "Not set. Create one in Spotify for Developers (needs Premium).",
    }
}

/// How to pair Soloist with your account the first time.
pub fn pairing_hint(device: &str) -> String {
    format!("The first time, open Spotify on your phone, tap the devices button and choose “{device}” to pair it.")
}

/// The device name field, for the focus check.
pub fn device_input_id() -> iced::widget::Id {
    iced::widget::Id::new("soloist-device-name")
}

impl App {
    pub(super) fn engine_update(&mut self, msg: Eng) -> Task<Message> {
        match msg {
            Eng::Use(engine) => return self.use_engine(engine),
            Eng::Quality(kbps) => {
                self.engine.kbps = kbps;
                return self.play_so();
            }
            Eng::Levelling(on) => {
                self.engine.levelling = on;
                return self.play_so();
            }
            Eng::Crossfade(share) => self.engine.crossfade = (share * MOST_CROSSFADE).round(),
            Eng::Play => return self.play_so(),
            Eng::Played(Ok(())) => return self.panel_follow_song(),
            Eng::Played(Err(e)) => self.toast(format!("Couldn't save the setting: {e}")),
            Eng::Browse => {
                let pick = async {
                    let mut dialog = rfd::AsyncFileDialog::new().set_title(if cfg!(windows) { "Choose soloist.exe" } else { "Choose Spotify Soloist" });
                    if cfg!(windows) {
                        dialog = dialog.add_filter("Spotify Soloist", &["exe"]);
                    }
                    let file = dialog.pick_file().await?;
                    Some(file.path().to_path_buf())
                };
                return Task::perform(pick, |path| Eng::Picked(path).into());
            }
            Eng::Picked(None) => {}
            Eng::Picked(Some(path)) => self.set_soloist_path(path.to_string_lossy().into_owned()),
            Eng::ResetPath => self.set_soloist_path(String::new()),
            Eng::KeyInput(draft) => self.engine.key_input = draft,
            Eng::SaveKey => {
                let draft = std::mem::take(&mut self.engine.key_input);
                if draft.is_blank() {
                    return Task::none();
                }
                match self.engine.store.save(draft.as_str()) {
                    Ok(()) => self.engine.error = None,
                    Err(e) => self.toast(format!("Couldn't save the key: {e}")),
                }
                self.engine.key = self.engine.store.source();
            }
            Eng::RemoveKey => {
                if let Err(e) = self.engine.store.clear() {
                    self.toast(format!("Couldn't remove the key: {e}"));
                }
                self.engine.key = self.engine.store.source();
            }
            Eng::DeviceName(name) => self.engine.device_input = name.chars().take(60).collect(),
            Eng::SaveDeviceName | Eng::Focused(false) => self.save_device_name(),
            Eng::Focused(true) => {}
            Eng::CheckBlur => return op::is_focused(device_input_id()).map(|focused| Eng::Focused(focused).into()),
            Eng::Start => return self.start_soloist(true),
            Eng::Started(result) => return self.soloist_started(result),
            Eng::Look { run, attempt } => return self.look_for_soloist(run, attempt),
            Eng::Looked { run, attempt, result } => return self.soloist_looked(run, attempt, result),
            Eng::Stop => return self.stop_soloist(),
            Eng::Refresh => self.read_soloist(),
            Eng::Ready => self.engine.start = Progress::Idle,
        }
        Task::none()
    }

    /// Has the built-in player play as Settings says.
    fn play_so(&self) -> Task<Message> {
        let (core, kbps, levelling, crossfade) = (self.core.clone(), self.engine.kbps, self.engine.levelling, self.engine.crossfade);
        Task::perform(
            async move { core.update_playback(|s| (s.bitrate, s.normalisation, s.crossfade) = (kbps, levelling, crossfade)).await.map_err(err) },
            |result| Eng::Played(result).into(),
        )
    }

    /// Reads Soloist's status and where the key comes from. At launch, and
    /// whenever Settings needs it fresh.
    pub(super) fn engine_refresh(&mut self) {
        self.engine.key = self.engine.store.source();
        self.read_soloist();
    }

    /// Signed in, with Soloist as the engine: start it, once per launch, as
    /// the built-in player would otherwise start.
    pub(super) fn engine_autostart(&mut self) -> Task<Message> {
        if self.engine.engine != Engine::Soloist || self.engine.autostarted || self.demo {
            return Task::none();
        }
        self.engine.autostarted = true;
        self.start_soloist(false)
    }

    /// The status poll while Settings shows Soloist, and the focus check
    /// while the device name has unsaved edits.
    pub(super) fn engine_subscription(&self) -> Vec<Subscription<Message>> {
        let mut subs = Vec::new();
        let shown = self.page == Page::Settings && self.visible && !self.in_tray && !self.mini.open;
        if shown && self.engine.engine == Engine::Soloist {
            subs.push(time::every(POLL).map(|_| Eng::Refresh.into()));
        }
        if self.engine.name_edited() {
            subs.push(event::listen_with(|event, _, _| match event {
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) | Event::Keyboard(keyboard::Event::KeyPressed { key: Key::Named(Named::Escape | Named::Tab), .. }) => {
                    Some(Message::Engine(Eng::CheckBlur))
                }
                _ => None,
            }));
        }
        subs
    }

    fn read_soloist(&mut self) {
        let mut status = self.core.soloist_status();
        if self.demo {
            // Nothing really runs in demo mode.
            let name = std::mem::take(&mut self.engine.status.device_name);
            status.running = self.engine.demo_running;
            status.device_name = if status.running { name } else { String::new() };
        }
        self.engine.status = status;
    }

    fn use_engine(&mut self, engine: Engine) -> Task<Message> {
        if engine == self.engine.engine {
            return Task::none();
        }
        if let Err(e) = self.core.update_settings(|s| s.engine = engine.setting().into()) {
            self.toast(format!("Couldn't save the setting: {e}"));
            return Task::none();
        }
        self.engine.engine = engine;
        self.engine.error = None;
        match engine {
            Engine::Soloist => {
                self.engine_refresh();
                if self.engine.ready() {
                    return self.start_soloist(true);
                }
                Task::none()
            }
            Engine::BuiltIn => {
                let mut tasks = vec![self.stop_soloist()];
                if self.auth.playback && !self.auth.engine_ready && !self.demo {
                    tasks.push(self.start_engine());
                }
                Task::batch(tasks)
            }
        }
    }

    fn set_soloist_path(&mut self, path: String) {
        if let Err(e) = self.core.update_settings(|s| s.soloist_path = path.clone()) {
            self.toast(format!("Couldn't save the setting: {e}"));
            return;
        }
        self.engine.path = path;
        self.engine.error = None;
        self.read_soloist();
    }

    fn save_device_name(&mut self) {
        let Some(name) = self.engine.take_device_name() else { return };
        if let Err(e) = self.core.update_settings(|s| s.soloist_device_name = name) {
            self.toast(format!("Couldn't save the setting: {e}"));
        }
    }

    /// The device in use is Soloist.
    pub(super) fn on_soloist(&self) -> bool {
        let names = [self.engine.status.device_name.as_str(), self.engine.device_saved.as_str()];
        self.ctl.devices.remote.as_ref().is_some_and(|r| names.contains(&r.name.as_str()))
    }

    /// Starts Soloist. `take_over`: once it shows up, play there.
    fn start_soloist(&mut self, take_over: bool) -> Task<Message> {
        if self.engine.start != Progress::Idle {
            return Task::none();
        }
        self.save_device_name();
        self.engine.take_over = take_over;
        self.engine.error = None;
        self.engine.start = Progress::Busy;
        if self.demo {
            // Nothing to start in demo mode: pretend, as long as a start takes.
            self.read_soloist();
            let result = if self.engine.status.binary.is_none() {
                Err(soloist::not_found_message())
            } else if self.engine.key.is_none() {
                Err(soloist::NO_KEY_MESSAGE.to_string())
            } else {
                Ok(Status { running: true, binary: self.engine.status.binary.clone(), device_name: self.engine.device_saved.clone(), ..Status::default() })
            };
            return Task::perform(tokio::time::sleep(DEMO_START), move |_| Eng::Started(result).into());
        }
        let core = self.core.clone();
        Task::perform(async move { core.soloist_start().await.map_err(err) }, |r| Eng::Started(r).into())
    }

    fn soloist_started(&mut self, result: Result<Status, String>) -> Task<Message> {
        let ready = Task::perform(tokio::time::sleep(RESULT_FOR), |_| Eng::Ready.into());
        match result {
            Ok(status) => {
                self.engine.start = Progress::Done;
                self.engine.demo_running = self.demo;
                self.engine.status = status;
                self.engine.look_run += 1;
                self.engine.looking = true;
                let look = self.look_for_soloist(self.engine.look_run, 0);
                Task::batch([ready, look])
            }
            Err(e) => {
                self.engine.start = Progress::Failed;
                self.toast(e.clone());
                self.engine.error = Some(e);
                self.read_soloist();
                ready
            }
        }
    }

    /// One look for Soloist among the devices; the next follows until it's
    /// there, Soloist stops, or the looks run out.
    fn look_for_soloist(&mut self, run: u64, attempt: u32) -> Task<Message> {
        if run != self.engine.look_run || !self.engine.looking {
            return Task::none();
        }
        self.read_soloist();
        // The demo has no devices to hand over to, and the devices need the library sign-in.
        if !self.engine.status.running || self.demo || !self.auth.web {
            self.engine.looking = false;
            return Task::none();
        }
        let core = self.core.clone();
        Task::perform(
            async move {
                let (devices, playback) = tokio::join!(core.web.devices(), core.web.playback());
                Ok(parse_devices(&devices.map_err(err)?, &playback.unwrap_or(Value::Null)))
            },
            move |result| Eng::Looked { run, attempt, result }.into(),
        )
    }

    fn soloist_looked(&mut self, run: u64, attempt: u32, result: Result<Found, String>) -> Task<Message> {
        if run != self.engine.look_run || !self.engine.looking {
            return Task::none();
        }
        match result {
            Ok(found) => {
                let name = self.engine.device_name().to_string();
                if let Some(device) = found.list.iter().find(|d| d.name == name).cloned() {
                    self.engine.looking = false;
                    self.ctl.devices.list = found.list;
                    if self.engine.take_over {
                        // Started from Settings: play there, taking along what plays here
                        // (the devices menu's hand-over).
                        return self.update(Message::Ctl(Ctl::UseDevice(Output::Device(device.id))));
                    }
                    // Started at launch: the controls drive Soloist from now on, without
                    // starting anything or taking over another device.
                    return self.set_remote(Some(device));
                }
            }
            Err(e) => log::debug!("looking for Soloist among the devices: {e}"),
        }
        if attempt + 1 >= LOOKS {
            self.engine.looking = false;
            let hint = pairing_hint(self.engine.device_name());
            self.toast(format!("Soloist is running but hasn't shown up as a device yet. {hint}"));
            return Task::none();
        }
        Task::perform(tokio::time::sleep(LOOK_EVERY), move |_| Eng::Look { run, attempt: attempt + 1 }.into())
    }

    fn stop_soloist(&mut self) -> Task<Message> {
        self.engine.looking = false;
        // The player bar comes back to this computer's own player.
        let back = if self.on_soloist() { self.set_remote(None) } else { Task::none() };
        if self.demo {
            self.engine.demo_running = false;
        } else {
            self.core.soloist_stop();
        }
        self.engine.error = None;
        self.read_soloist();
        back
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> EngineState {
        let settings = Settings { engine: "soloist".into(), soloist_device_name: "Desk".into(), ..Settings::default() };
        EngineState::new(&settings, true)
    }

    #[test]
    fn the_engine_setting_round_trips() {
        for engine in Engine::ALL {
            assert_eq!(Engine::from_setting(engine.setting()), engine);
        }
        assert_eq!(Engine::from_setting("librespot"), Engine::BuiltIn);
        assert_eq!(Engine::from_setting("something else"), Engine::BuiltIn, "anything unknown is the built-in player");
    }

    #[test]
    fn the_status_line_says_what_stops_soloist() {
        let mut s = state();
        assert_eq!(s.status_line(), "Not found. Choose it with Browse… above.");
        s.status.binary = Some("/opt/soloist/soloist".into());
        assert_eq!(s.status_line(), "No API key. Add yours above.");
        s.key = Some(Source::Keyring);
        assert!(s.ready());
        assert_eq!(s.status_line(), "Stopped");
        s.status.error = Some("Soloist stopped (exit status: 1)".into());
        assert_eq!(s.status_line(), "Soloist stopped (exit status: 1)");
        s.error = Some("couldn't start it".into());
        assert_eq!(s.status_line(), "couldn't start it", "the last start's error comes first");
        s.start = Progress::Busy;
        assert_eq!(s.status_line(), "Starting Soloist…");
    }

    #[test]
    fn the_status_line_follows_a_running_soloist() {
        let mut s = state();
        s.status = Status { running: true, binary: Some("soloist".into()), device_name: "Desk".into(), ..Status::default() };
        s.looking = true;
        assert_eq!(s.status_line(), "Running as “Desk”. Waiting for it to show up in Spotify Connect…");
        s.looking = false;
        assert_eq!(s.status_line(), "Running as “Desk”");
        // Renamed while it runs: the new name needs a restart.
        s.device_input = "Studio".into();
        assert_eq!(s.take_device_name().as_deref(), Some("Studio"));
        assert_eq!(s.device_name(), "Desk", "still announced as before");
        assert_eq!(s.status_line(), "Running as “Desk”. Stop and start it to use “Studio”.");
    }

    #[test]
    fn device_names_are_cleaned_when_saved_and_shown_as_saved() {
        let mut s = state();
        assert!(!s.name_edited());
        s.device_input = "  Living room\u{7} \n".into();
        assert!(s.name_edited());
        assert_eq!(s.take_device_name().as_deref(), Some("Living room"));
        assert_eq!(s.device_input, "Living room", "the field shows what was saved");
        assert!(!s.name_edited());
        assert_eq!(s.take_device_name(), None, "nothing new to save");
        // Cleaning what was saved changes nothing.
        assert_eq!(soloist::clean_device_name(&s.device_saved), s.device_saved);
        assert_eq!(pairing_hint(s.device_name()), "The first time, open Spotify on your phone, tap the devices button and choose “Living room” to pair it.");
        // An empty name falls back to Spotidwid.
        s.device_input = "   ".into();
        assert_eq!(s.take_device_name().as_deref(), Some("Spotidwid"));
        assert_eq!(s.device_input, "Spotidwid");
    }

    #[test]
    fn paths_show_whole_or_with_the_middle_left_out() {
        assert_eq!(location_note(Some("C:\\Tools\\soloist.exe"), ""), "C:\\Tools\\soloist.exe");
        assert_eq!(location_note(None, ""), "Not found next to Spotidwid or on PATH");
        assert_eq!(location_note(None, " \"D:\\gone\\soloist.exe\" "), "Not found at D:\\gone\\soloist.exe");
        let long = format!("C:\\Users\\someone\\{}\\soloist.exe", "Downloads\\".repeat(10));
        let short = short_path(&long, 40);
        assert_eq!(short.chars().count(), 40);
        assert!(short.starts_with("C:\\Users\\some"), "{short}");
        assert!(short.ends_with("…\\soloist.exe"), "{short}");
        // A very long file name keeps as much of its end as fits.
        let name = format!("/opt/{}", "x".repeat(80));
        let short = short_path(&name, 30);
        assert_eq!(short.chars().count(), 30);
        assert!(short.starts_with("/opt/x") && short.contains('…'), "{short}");
        // Multi-byte characters are never cut in half.
        assert_eq!(short_path(&"é".repeat(50), 20).chars().count(), 20);
    }

    #[test]
    fn the_key_note_says_where_the_key_is() {
        assert_eq!(key_note(Some(Source::Keyring)), "Saved in the system keyring");
        assert!(key_note(Some(Source::Env)).contains(".env"));
        assert!(key_note(None).starts_with("Not set"));
    }

    #[test]
    fn demo_keys_stay_in_memory() {
        let mut s = state();
        assert!(matches!(s.store, KeyStore::Demo { .. }), "demo mode never uses the system keyring");
        assert_eq!(s.store.source(), None);
        s.store.save("test-key-123").unwrap();
        assert_eq!(s.store.source(), Some(Source::Keyring));
        s.store.clear().unwrap();
        assert_eq!(s.store.source(), None);
        let real = EngineState::new(&Settings::default(), false);
        assert!(matches!(real.store, KeyStore::System));
    }

    #[test]
    fn typed_keys_never_show_in_debug_output() {
        let draft = KeyDraft::new("test-key-123".into());
        let shown = format!("{:?}", Eng::KeyInput(draft.clone()));
        assert!(!shown.contains("test-key-123"), "{shown}");
        assert!(!draft.is_blank() && KeyDraft::new("  ".into()).is_blank());
    }
}
