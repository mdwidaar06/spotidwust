//! Settings → Playback engine: the built-in player, or Spotify Soloist
//! (Spotify's own Spotify Connect player for desktops; see
//! `spotidwid_core::soloist`).
//!
//! Setting Soloist up is one card with one job at a time (`Stage`): the key,
//! the download, and choosing it once in the Spotify app. That's needed only
//! the first time. From then on Spotidwid starts Soloist by itself at launch,
//! instead of the built-in player, and it's connected a moment later: it
//! becomes the device the controls drive. Nothing starts playing by itself,
//! and music playing on another device stays there. If Soloist stops, it's
//! started again a few times, and what it played goes on. A song chosen while
//! it's away starts when it's back. What needs the user is said in a banner
//! over the page (`Banner`). All this follows Spotifast.
//!
//! The API key goes straight from the field to the system keyring
//! (`secrets::set`). The interface only ever learns where a key comes from,
//! never its value, and the field's text never reaches a log. Demo mode keeps
//! a pretend key in memory instead, so a demo profile never writes to the
//! real keyring, and it pretends to start Soloist.
//!
//! Nothing here ticks: Soloist's news comes by itself.
use super::controls::{parse_devices, Ctl, Device, Found, Output};
use super::{err, App, Message, Page};
use iced::keyboard::{self, key::Named, Key};
use iced::widget::operation as op;
use iced::{event, mouse, Event, Subscription, Task};
use serde_json::Value;
use spotidwid_core::auth::Kind;
use spotidwid_core::config::Settings;
use spotidwid_core::engine::MOST_CROSSFADE;
use spotidwid_core::secrets::{self, Secret, Source};
use spotidwid_core::queue::{Item, Snapshot};
use spotidwid_core::soloist::{Heard, self, Failure, Quality, Status};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Signed in, Soloist shows up among the devices about a second later.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// After this many looks it takes its time: look less often, and after some
/// minutes hardly ever.
const LOOKS: u32 = 20;
/// How long a start may take before a banner says what it's doing.
const GRACE: Duration = Duration::from_secs(10);
/// Every start is "not signed in" until Soloist has answered, and a lost
/// sign-in mostly comes back. Only after this does it need the user.
const PAIRING_GRACE: Duration = Duration::from_secs(20);
/// How long a step of the setup may be silent before it says why.
const SLOW: Duration = Duration::from_secs(20);
/// How long the setup waits to be paired before the help opens by itself.
const HELP_AFTER: Duration = Duration::from_secs(45);
/// The waits before a stopped Soloist is started again.
const RETRIES: [Duration; 3] = [Duration::from_secs(2), Duration::from_secs(10), Duration::from_secs(30)];
/// One that ran this long gets all of them again.
const STABLE: Duration = Duration::from_secs(60);
/// Where the user gets a key.
pub const KEY_URL: &str = "https://developer.spotify.com/dashboard/soloist";
/// The setup's steps.
pub const STEPS: usize = 3;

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
            Engine::BuiltIn => "Plays here at up to 320 kbps, with the live waveform, spectrum and equalizer.",
            Engine::Soloist => "Spotify's own player, in the background, up to lossless. The equalizer, and changing the order of the queue, need the built-in player.",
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
    Kbps(u16),
    Autoplay(bool),
    /// Soloist's last song is about to end, and what goes on after it.
    Ending(u64),
    GoesOn(String, Result<Vec<Item>, String>),
    Levelling(bool),
    /// The slider, 0..1: heard and saved when it's let go.
    Crossfade(f32),
    Play,
    Played(Result<(), String>),
    // The setup
    /// Open it, and go on as far as it gets.
    SetUp,
    NotNow,
    KeyInput(KeyDraft),
    SaveKey,
    /// Enter a different key.
    NewKey,
    /// "Soloist isn't in the list" was pressed.
    Help,
    /// Let other devices reach Soloist through the Windows firewall, and what came of it.
    Allow,
    Allowed(Result<(), String>),
    /// "Start listening".
    Finish,
    // Running
    /// Start it again, now.
    Retry,
    /// Start it again by itself, if it's still that run that failed.
    Again(u64),
    /// How good Soloist may play, and whether songs are brought to a like loudness.
    Quality(u8),
    Normalise(bool),
    /// Forget the sign-in and pair anew.
    PairAgain,
    /// What Soloist itself has come to, in which run.
    Told(u64, Status),
    /// It's time to look at the clock again: something may have taken long.
    Late,
    /// Look for Soloist among the Spotify Connect devices: which run of
    /// looks, and which look of it.
    Look { run: u64, attempt: u32 },
    Looked { run: u64, attempt: u32, result: Result<Found, String> },
    /// Something to play, once Soloist is there.
    Hold(Value),
    /// Songs of Soloist's queue it had no names for.
    Named(Vec<Item>),
    /// A button of the player while Soloist isn't there.
    NotYet,
    CloseRefused,
    /// The visualisers can't hear Soloist: let macOS ask again, or leave it.
    AskToHear,
    OpenHearing,
    CloseDeaf,
    // Settings
    RemoveKey,
    DeviceName(String),
    SaveDeviceName,
    /// A click or Escape while the device name has unsaved edits: did the
    /// field lose focus? (iced's text input has no blur message.)
    CheckBlur,
    Focused(bool),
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

/// Where the setup is.
#[derive(Debug, Clone, PartialEq)]
pub enum Stage {
    /// A key is needed; or why the last one didn't do.
    Key(Option<String>),
    Starting,
    /// How much of it, once that's known.
    Downloading(Option<f32>),
    /// To be chosen in the Spotify app under this name.
    Pairing(String),
    /// Signed in; Spotify has yet to list it.
    Verifying(String),
    Ready,
    Failed(Failure),
}

impl Stage {
    /// Which step that is; after the last one all are done.
    pub fn step(&self) -> usize {
        match self {
            Stage::Key(_) => 1,
            Stage::Starting | Stage::Downloading(_) | Stage::Failed(_) => 2,
            Stage::Pairing(_) | Stage::Verifying(_) => 3,
            Stage::Ready => STEPS + 1,
        }
    }
}

/// What the banner over the page says about the player.
#[derive(Debug, Clone)]
pub struct Banner {
    pub title: &'static str,
    pub text: String,
    /// It's being worked on.
    pub busy: bool,
    /// The first is the one that helps most.
    pub buttons: Vec<(&'static str, Eng)>,
}

/// The playback engine, kept on the app.
#[derive(Debug)]
pub struct EngineState {
    pub engine: Engine,
    /// How the built-in player plays: the stream's kbps, every song about as
    /// loud as the others, and for how many seconds one runs into the next.
    pub kbps: u16,
    pub levelling: bool,
    pub crossfade: f32,
    /// Similar songs play on when a list has ended, in either player.
    pub autoplay: bool,
    /// Counts the looks at how long Soloist's last song still plays, and the
    /// one that similar songs were asked for.
    pub(super) end_run: u64,
    pub(super) gone_on: Option<String>,
    pub status: Status,
    /// Since when it's been that.
    since: Instant,
    /// Since when Soloist plays and nothing of it is heard, on a Mac; and that was seen.
    deaf: Option<Instant>,
    deaf_seen: bool,
    /// Counts the starts, to tell their news apart.
    pub(super) run: u64,
    /// Soloist among the devices, once Spotify lists it.
    pub bound: Option<Device>,
    bound_at: Option<Instant>,
    look_run: u64,
    /// It played when it stopped.
    resume: bool,
    /// Something chosen while it was away.
    held: Option<Value>,
    retries: usize,
    /// It will be started again by itself.
    pub retrying: bool,
    /// It has failed or been slow since it was last there.
    troubled: bool,
    /// Started once at launch.
    autostarted: bool,
    /// The setup is open; whether the user opened it, and the help in it.
    pub setup: bool,
    chosen: bool,
    pub new_key: bool,
    help: Option<bool>,
    /// The first question, which player to use, has been answered with the built-in one.
    pub declined: bool,
    /// Where the API key comes from, if there is one.
    pub key: Option<Source>,
    pub key_input: KeyDraft,
    key_error: Option<String>,
    pub device_input: String,
    /// The device name as saved, cleaned. Empty: one of Spotidwid's.
    pub device_saved: String,
    /// How good what Soloist plays is, once it has said so.
    pub quality: Option<Quality>,
    /// What it says it plays, and since when; and what comes next.
    pub heard: Option<Heard>,
    pub heard_at: Option<Instant>,
    pub next: Option<Snapshot>,
    store: KeyStore,
}

/// Where a Mac keeps who may hear other programs.
const HEARING: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

/// After this long without a sound from a song that plays, the visualisers' trouble is told.
const DEAF: Duration = Duration::from_secs(15);

impl EngineState {
    /// From the saved settings. Reads nothing else: `App::engine_refresh`
    /// looks for the key.
    pub fn new(settings: &Settings, demo: bool) -> Self {
        let device = soloist::clean_device_name(&settings.soloist_device_name);
        EngineState {
            engine: Engine::from_setting(&settings.engine),
            status: Status::Off,
            since: Instant::now(),
            deaf: None,
            deaf_seen: false,
            run: 0,
            bound: None,
            bound_at: None,
            look_run: 0,
            resume: false,
            held: None,
            retries: 0,
            retrying: false,
            troubled: false,
            autostarted: false,
            setup: false,
            chosen: false,
            new_key: false,
            help: None,
            declined: false,
            kbps: settings.bitrate,
            levelling: settings.normalisation,
            crossfade: settings.crossfade,
            autoplay: settings.autoplay,
            end_run: 0,
            gone_on: None,
            key: None,
            key_input: KeyDraft::default(),
            key_error: None,
            device_input: device.clone(),
            device_saved: device,
            quality: None,
            heard: None,
            heard_at: None,
            next: None,
            store: if demo { KeyStore::Demo { saved: false } } else { KeyStore::System },
        }
    }

    /// Soloist plays, and isn't there yet.
    pub fn waiting(&self) -> bool {
        self.engine == Engine::Soloist && self.bound.is_none()
    }

    pub fn stage(&self) -> Stage {
        if self.new_key {
            return Stage::Key(self.key_error.clone());
        }
        match &self.status {
            // Not in use yet: it starts with the key.
            Status::Off if self.engine == Engine::BuiltIn || self.key.is_none() => Stage::Key(self.key_error.clone()),
            Status::Off | Status::Starting => Stage::Starting,
            Status::NeedsKey => Stage::Key(self.key_error.clone()),
            Status::Downloading { received, total } => Stage::Downloading((*total > 0).then(|| (*received as f32 / *total as f32).clamp(0.0, 1.0))),
            Status::Failed(Failure::InvalidKey) => Stage::Key(Some(Failure::InvalidKey.message())),
            Status::Failed(_) if self.retrying => Stage::Starting,
            Status::Failed(failure) => Stage::Failed(failure.clone()),
            Status::Pairing { name, .. } => Stage::Pairing(name.clone()),
            Status::Ready { .. } if self.bound.is_some() => Stage::Ready,
            Status::Ready { name, .. } => Stage::Verifying(name.clone()),
        }
    }

    /// The setup's step takes longer than it should.
    pub fn slow(&self) -> bool {
        self.since.elapsed() >= SLOW
    }

    pub fn help_open(&self) -> bool {
        self.help.unwrap_or(self.since.elapsed() >= HELP_AFTER)
    }

    /// The program the Windows firewall has to let through, while it waits to be paired.
    pub fn program(&self) -> Option<&PathBuf> {
        match &self.status {
            Status::Pairing { program, .. } => Some(program),
            _ => None,
        }
    }

    /// In a few words, for the player bar and Settings.
    pub fn line(&self) -> String {
        match &self.status {
            Status::Off | Status::Starting => "Starting Soloist…".into(),
            Status::Failed(_) if self.retrying => "Starting Soloist again…".into(),
            Status::NeedsKey => "Soloist needs your key".into(),
            Status::Downloading { received, total } => format!("Downloading Soloist… {}%", received * 100 / (*total).max(1)),
            Status::Pairing { .. } if self.since.elapsed() < PAIRING_GRACE => "Connecting Soloist…".into(),
            Status::Pairing { name, .. } => format!("Choose “{name}” in the Spotify app"),
            Status::Ready { name, .. } if self.bound.is_some() => format!("Connected as “{name}”"),
            Status::Ready { .. } => "Connecting Soloist…".into(),
            Status::Failed(failure) => failure.message(),
        }
    }

    /// The banner over the page, if there's something to say about Soloist.
    pub fn banner(&self) -> Option<Banner> {
        if !self.waiting() || self.setup {
            return None;
        }
        const BROWSE: &str = "Keep browsing: a song you choose now starts when it's back.";
        let built_in = ("Use the built-in player", Eng::Use(Engine::BuiltIn));
        let long = |limit: Duration| self.troubled || self.since.elapsed() >= limit;
        let busy = |title, text: String| Some(Banner { title, text, busy: true, buttons: vec![] });
        match &self.status {
            Status::Failed(failure) if self.retrying => busy("Reconnecting Soloist…", format!("{} {BROWSE}", failure.message())),
            Status::Failed(failure) => {
                let mut buttons = vec![("Try again", Eng::Retry), built_in];
                if *failure == Failure::BadBuild {
                    buttons.reverse();
                }
                Some(Banner { title: "Soloist isn't running", text: failure.message(), busy: false, buttons })
            }
            Status::NeedsKey => Some(Banner { title: "Soloist needs your key", text: "The key you saved can't be found.".into(), busy: false, buttons: vec![("Add your key", Eng::SetUp), built_in] }),
            Status::Downloading { .. } => busy("Downloading Soloist", format!("{} Straight from Spotify.", self.line())),
            Status::Pairing { .. } if self.since.elapsed() >= PAIRING_GRACE => Some(Banner {
                title: "Connect Soloist in Spotify",
                text: "It has to be chosen in the Spotify app before it can play here.".into(),
                busy: false,
                buttons: vec![("Connect", Eng::SetUp), built_in],
            }),
            Status::Off | Status::Starting | Status::Pairing { .. } | Status::Ready { .. } if long(GRACE) => busy("Connecting Soloist…", BROWSE.into()),
            _ => None,
        }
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

    /// Takes in a new status. True when it's of another kind than the last.
    fn become_(&mut self, status: Status) -> bool {
        let new = std::mem::discriminant(&status) != std::mem::discriminant(&self.status);
        if new {
            self.since = Instant::now();
            self.help = None;
        }
        self.status = status;
        new
    }

    /// How long until it's started again after this, if at all.
    fn retry_after(&mut self, failure: &Failure, set_up: bool) -> Option<Duration> {
        if self.bound_at.take().is_some_and(|at| at.elapsed() >= STABLE) {
            self.retries = 0;
        }
        // While it's being set up, the user should read what went wrong.
        let wait = (set_up && failure.retries()).then(|| RETRIES.get(self.retries).copied()).flatten();
        self.retries += 1;
        self.retrying = wait.is_some();
        wait
    }
}

/// The API key row's note.
pub fn key_note(source: Option<Source>) -> &'static str {
    match source {
        Some(Source::Keyring) => "Saved in the system keyring",
        Some(Source::Env) => "Read from your .env file (SOLOIST_API_KEY). A key saved here takes its place.",
        None => "Not set. Yours is on Spotify's Soloist page.",
    }
}

/// The line under the cover: what plays the song, and how good it is.
pub fn quality_line(soloist: bool, quality: Option<Quality>, codec: &str, kbps: u16) -> String {
    let how = match quality {
        _ if !soloist => (kbps > 0).then(|| format!("{codec} · {kbps} kbps")),
        None => Some("Soloist".into()),
        Some(Quality::Low) => Some("Soloist · Low quality".into()),
        Some(Quality::Normal) => Some("Soloist · Normal quality".into()),
        Some(Quality::High) => Some("Soloist · High quality".into()),
        Some(Quality::VeryHigh) => Some("Soloist · Very high quality".into()),
        Some(Quality::Lossless(None)) => Some("Soloist · Lossless".into()),
        Some(Quality::Lossless(Some(bits))) => Some(format!("Soloist · Lossless, {bits}-bit")),
    };
    how.map_or_else(|| "Plays on this computer".into(), |how| format!("{how} · plays on this computer"))
}

/// The device name field, for the focus check.
pub fn device_input_id() -> iced::widget::Id {
    iced::widget::Id::new("soloist-device-name")
}

impl App {
    pub(super) fn engine_update(&mut self, msg: Eng) -> Task<Message> {
        match msg {
            Eng::Use(engine) => return self.use_engine(engine),
            Eng::SetUp => return self.set_up_soloist(),
            Eng::NotNow => {
                self.engine.setup = false;
                self.engine.new_key = false;
                self.engine.key_input = KeyDraft::default();
            }
            Eng::Kbps(kbps) => {
                self.engine.kbps = kbps;
                return self.play_so();
            }
            Eng::Levelling(on) => {
                self.engine.levelling = on;
                return self.play_so();
            }
            Eng::Crossfade(share) => self.engine.crossfade = (share * MOST_CROSSFADE).round(),
            Eng::Autoplay(on) => {
                self.engine.autoplay = on;
                self.engine.gone_on = None;
                return Task::batch([self.play_so(), self.watch_soloists_end()]);
            }
            Eng::Ending(run) => return self.soloist_ends_soon(run),
            Eng::GoesOn(last, found) => return self.soloist_goes_on(&last, found),
            Eng::Play => return self.play_so(),
            Eng::Played(Ok(())) => return self.panel_follow_song(),
            Eng::Played(Err(e)) => self.toast(format!("Couldn't save the setting: {e}")),
            Eng::KeyInput(draft) => {
                self.engine.key_error = None;
                self.engine.key_input = draft;
            }
            Eng::SaveKey => return self.save_key(),
            Eng::NewKey => {
                self.engine.new_key = true;
                self.engine.setup = true;
                self.engine.chosen = true;
            }
            Eng::Help => self.engine.help = Some(!self.engine.help_open()),
            Eng::Allow => {
                let Some(program) = self.engine.program().cloned() else { return Task::none() };
                let allow = async move { tokio::task::spawn_blocking(move || crate::platform::firewall::ask(&program)).await.map_err(err)? };
                return Task::perform(allow, |r| Eng::Allowed(r).into());
            }
            Eng::Allowed(Ok(())) => self.toast("Windows lets your devices reach Soloist now. Look for it in the Spotify app again."),
            Eng::Allowed(Err(e)) => self.toast(e),
            Eng::Finish => self.engine.setup = false,
            Eng::Retry => {
                self.engine.retries = 0;
                return self.start_soloist();
            }
            Eng::Again(run) => {
                if self.engine.retrying && run == self.engine.run {
                    return self.start_soloist();
                }
            }
            Eng::PairAgain => return self.pair_again(),
            Eng::Told(run, status) => return self.soloist_told(run, status),
            Eng::Late => {}
            Eng::Look { run, attempt } => return self.look_for_soloist(run, attempt),
            Eng::Looked { run, attempt, result } => return self.soloist_looked(run, attempt, result),
            Eng::Hold(body) => {
                self.engine.held = Some(body);
                self.toast(match self.engine.status {
                    Status::Pairing { .. } | Status::NeedsKey => self.engine.line(),
                    Status::Failed(_) if !self.engine.retrying => return self.not_running(),
                    _ => format!("{} Your music starts as soon as it's there.", self.engine.line()),
                });
            }
            Eng::Named(found) => return self.songs_named(&found),
            Eng::Quality(level) => return self.wish(|s| s.soloist_quality = level),
            Eng::Normalise(on) => return self.wish(|s| s.soloist_normalisation = on),
            Eng::NotYet => self.toast(self.engine.line()),
            Eng::CloseRefused => self.key_refused = false,
            Eng::AskToHear => {
                self.engine.deaf = None;
                std::thread::spawn(soloist::ask_to_hear);
            }
            Eng::OpenHearing => return Task::done(Message::OpenUrl(HEARING.into())),
            Eng::CloseDeaf => self.engine.deaf_seen = true,
            Eng::RemoveKey => {
                if let Err(e) = self.engine.store.clear() {
                    self.toast(format!("Couldn't remove the key: {e}"));
                }
                self.engine.key = self.engine.store.source();
            }
            Eng::DeviceName(name) => self.engine.device_input = name.chars().take(60).collect(),
            Eng::SaveDeviceName | Eng::Focused(false) => return self.save_device_name(),
            Eng::Focused(true) => {}
            Eng::CheckBlur => return op::is_focused(device_input_id()).map(|focused| Eng::Focused(focused).into()),
        }
        Task::none()
    }

    /// Has the built-in player play as Settings says.
    fn play_so(&self) -> Task<Message> {
        let (core, kbps, levelling, crossfade, autoplay) = (self.core.clone(), self.engine.kbps, self.engine.levelling, self.engine.crossfade, self.engine.autoplay);
        Task::perform(
            async move { core.update_playback(|s| (s.bitrate, s.normalisation, s.crossfade, s.autoplay) = (kbps, levelling, crossfade, autoplay)).await.map_err(err) },
            |result| Eng::Played(result).into(),
        )
    }

    /// Looks where the key comes from.
    pub(super) fn engine_refresh(&mut self) {
        self.engine.key = self.engine.store.source();
    }

    /// Signed in, with Soloist as the engine: start it, once per launch, as
    /// the built-in player would otherwise start.
    pub(super) fn engine_autostart(&mut self) -> Task<Message> {
        if self.engine.engine != Engine::Soloist || self.engine.autostarted || self.demo {
            return Task::none();
        }
        self.engine_refresh();
        // Never paired yet: the setup goes on where it was left.
        self.engine.setup |= !self.core.settings().soloist_ready;
        self.start_soloist()
    }

    /// The focus check while the device name has unsaved edits.
    pub(super) fn engine_subscription(&self) -> Vec<Subscription<Message>> {
        if self.page != Page::Settings || !self.engine.name_edited() {
            return Vec::new();
        }
        vec![event::listen_with(|event, _, _| match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) | Event::Keyboard(keyboard::Event::KeyPressed { key: Key::Named(Named::Escape | Named::Tab), .. }) => {
                Some(Message::Engine(Eng::CheckBlur))
            }
            _ => None,
        })]
    }

    /// Whether to ask first which player to use: signed in, and none is set up.
    pub fn soloist_welcome(&self) -> bool {
        self.auth.web && !self.auth.playback && self.engine.engine == Engine::BuiltIn && !self.engine.declined && soloist::supported()
    }

    fn save_engine(&mut self, engine: Engine) -> bool {
        if engine != self.engine.engine {
            if let Err(e) = self.core.update_settings(|s| s.engine = engine.setting().into()) {
                self.toast(format!("Couldn't save the setting: {e}"));
                return false;
            }
            self.engine.engine = engine;
        }
        true
    }

    fn use_engine(&mut self, engine: Engine) -> Task<Message> {
        if engine == Engine::Soloist {
            return if self.engine.engine == engine { Task::none() } else { self.set_up_soloist() };
        }
        self.engine.declined = true;
        self.engine.setup = false;
        self.engine.new_key = false;
        if !self.save_engine(engine) {
            return Task::none();
        }
        let stop = self.stop_soloist();
        let play = match (self.auth.playback, self.auth.engine_ready) {
            _ if self.demo => Task::none(),
            (true, false) => self.start_engine(),
            // It has a sign-in of its own.
            (false, _) if self.auth.web => self.update(Message::SignIn(Kind::Playback)),
            _ => Task::none(),
        };
        // Soloist lets go of the sound before the built-in player takes it.
        stop.chain(play)
    }

    /// Opens the setup, unless there's nothing left to set up.
    fn set_up_soloist(&mut self) -> Task<Message> {
        if !soloist::supported() {
            self.toast(Failure::Unsupported.message());
            return Task::none();
        }
        self.engine_refresh();
        self.engine.chosen = true;
        self.engine.new_key = false;
        self.engine.setup = !self.core.settings().soloist_ready || self.engine.key.is_none() || matches!(self.engine.status, Status::Pairing { .. });
        if self.engine.key.is_none() || matches!(self.engine.status, Status::Pairing { .. } | Status::Ready { .. } | Status::Downloading { .. }) {
            return Task::none();
        }
        if !self.save_engine(Engine::Soloist) {
            return Task::none();
        }
        self.engine.retries = 0;
        self.start_soloist()
    }

    fn save_key(&mut self) -> Task<Message> {
        if !soloist::looks_like_key(self.engine.key_input.as_str()) {
            self.engine.key_error = Some(Failure::InvalidKey.message());
            return Task::none();
        }
        let draft = std::mem::take(&mut self.engine.key_input);
        if let Err(e) = self.engine.store.save(draft.as_str()) {
            log::warn!("saving the Soloist key: {e:#}");
            self.engine.key_error = Some("The key couldn't be saved in this computer's keyring. Unlock it and try again.".into());
            self.engine.key_input = draft;
            return Task::none();
        }
        self.engine_refresh();
        self.engine.key_error = None;
        self.engine.new_key = false;
        if !self.save_engine(Engine::Soloist) {
            return Task::none();
        }
        self.engine.retries = 0;
        self.start_soloist()
    }

    fn save_device_name(&mut self) -> Task<Message> {
        let Some(name) = self.engine.take_device_name() else { return Task::none() };
        if let Err(e) = self.core.update_settings(|s| s.soloist_device_name = name) {
            self.toast(format!("Couldn't save the setting: {e}"));
        } else if self.engine.engine == Engine::Soloist && self.engine.status != Status::Off {
            // It goes by the new one from its next start on: now.
            return self.start_soloist();
        }
        Task::none()
    }

    fn pair_again(&mut self) -> Task<Message> {
        if let Err(e) = self.core.update_settings(|s| s.soloist_ready = false) {
            self.toast(format!("Couldn't save the setting: {e}"));
            return Task::none();
        }
        self.engine.setup = true;
        self.engine.chosen = true;
        self.engine.retries = 0;
        let away = self.unbind();
        let core = self.core.clone();
        let demo = self.demo;
        let forget = Task::future(async move {
            if !demo {
                core.soloist_forget().await;
            }
        });
        let start = self.start_soloist();
        Task::batch([away, forget.discard().chain(start)])
    }

    /// Once a second while music plays: whether a Mac lets the visualisers hear Soloist.
    pub(super) fn watch_hearing(&mut self) {
        let wanted = self.prefs.visualiser.on() || self.milk_behind() || self.panel.full;
        let deaf = cfg!(target_os = "macos") && !self.demo && wanted && self.on_soloist() && self.audible() && self.volume() > 0.0 && !self.core.hears_soloist();
        self.engine.deaf = if deaf { self.engine.deaf.or(Some(Instant::now())) } else { None };
    }

    /// They have heard nothing for so long that it's worth a word.
    pub fn deaf(&self) -> bool {
        !self.engine.deaf_seen && self.engine.deaf.is_some_and(|since| since.elapsed() > DEAF)
    }

    /// The device in use is Soloist.
    pub fn on_soloist(&self) -> bool {
        let id = |d: &Option<Device>| d.as_ref().map(|d| d.id.clone());
        self.engine.bound.is_some() && id(&self.engine.bound) == id(&self.ctl.devices.remote)
    }

    /// Starts Soloist, anew if it runs.
    pub(super) fn start_soloist(&mut self) -> Task<Message> {
        let e = &mut self.engine;
        e.autostarted = true;
        e.retrying = false;
        e.run += 1;
        let run = e.run;
        let told = self.soloist_told(run, Status::Starting);
        if self.demo {
            return Task::batch([told, crate::demo::soloist(run)]);
        }
        let core = self.core.clone();
        Task::batch([told, Task::future(async move { core.soloist_start(run).await }).discard()])
    }

    /// News from Soloist.
    fn soloist_told(&mut self, run: u64, status: Status) -> Task<Message> {
        if run != self.engine.run || self.engine.engine != Engine::Soloist {
            return Task::none();
        }
        let ready = matches!(status, Status::Ready { .. });
        let mut tasks = Vec::new();
        if !ready {
            tasks.push(self.unbind());
        }
        if let Status::Failed(failure) = &status {
            self.engine.troubled = true;
            let set_up = self.core.settings().soloist_ready;
            match self.engine.retry_after(failure, set_up) {
                Some(wait) => tasks.push(Task::perform(tokio::time::sleep(wait), move |()| Eng::Again(run).into())),
                None => self.give_up(),
            }
        }
        if status == Status::NeedsKey {
            self.engine_refresh();
            self.give_up();
        }
        if self.engine.become_(status) {
            // What's shown changes once this has taken long.
            for after in [GRACE, SLOW, HELP_AFTER] {
                tasks.push(Task::perform(tokio::time::sleep(after + Duration::from_millis(50)), |()| Eng::Late.into()));
            }
            if ready {
                self.engine.look_run += 1;
                let run = self.engine.look_run;
                tasks.push(self.look_for_soloist(run, 0));
            }
        }
        Task::batch(tasks)
    }

    /// Changes how Soloist plays. It only takes that up as it starts, and goes
    /// on where it was.
    fn wish(&mut self, change: impl FnOnce(&mut Settings)) -> Task<Message> {
        if let Err(e) = self.core.update_settings(change) {
            self.toast(format!("Couldn't save the setting: {e}"));
            return Task::none();
        }
        if self.demo || !matches!(self.engine.status, Status::Ready { .. } | Status::Pairing { .. }) {
            return Task::none();
        }
        self.toast("Saved. Soloist starts again, and the music comes back in a moment.");
        self.start_soloist()
    }

    /// Soloist said what it plays.
    pub(super) fn soloist_heard(&mut self, run: u64, heard: Heard) -> Task<Message> {
        if run != self.engine.run || self.engine.engine != Engine::Soloist {
            return Task::none();
        }
        let was = self.engine.heard.replace(heard.clone()).is_some_and(|h| h.active);
        self.engine.heard_at = Some(Instant::now());
        let Some(bound) = self.engine.bound.clone() else { return Task::none() };
        if let Some(shown) = self.show_soloist() {
            return shown;
        }
        match (was, heard.active) {
            // The music came to it from another device, by the Spotify app for one.
            (false, true) if !self.player.playing || self.ctl.devices.remote.is_some() => self.set_remote(Some(bound)),
            // It went to another one, and Spotify knows which. Nothing plays
            // here until it says so: Spotify may know of none at all.
            (true, false) if self.on_soloist() => {
                let old = self.show_paused();
                self.ctl.devices.remote_playing = false;
                Task::batch([self.after_player_change(&old), self.poll_after(Duration::from_millis(500))])
            }
            _ => Task::none(),
        }
    }

    /// Soloist said what comes next. It names the first ones only: the others
    /// are looked up, here if they're known, else at Spotify.
    pub(super) fn soloist_queue(&mut self, run: u64, mut next: Snapshot) -> Task<Message> {
        if run != self.engine.run || self.engine.engine != Engine::Soloist {
            return Task::none();
        }
        let mut unknown = Vec::new();
        for item in next.queue.iter_mut().chain(&mut next.upcoming).filter(|item| item.name.is_empty()) {
            match self.known_song(&item.uri) {
                Some(known) => *item = Item { uid: item.uid, ..known },
                None => unknown.push(item.uri.clone()),
            }
        }
        self.engine.next = Some(next.clone());
        let covers = if self.soloist_plays() && self.last.is_none() {
            self.queue = Snapshot { current: self.player.item.clone(), ..next };
            Task::batch([self.queue_covers(), self.keep_song()])
        } else {
            Task::none()
        };
        if unknown.is_empty() || self.demo {
            return covers;
        }
        let core = self.core.clone();
        Task::batch([covers, Task::perform(async move { core.songs(&unknown).await }, |found| Eng::Named(found).into())])
    }

    fn known_song(&self, uri: &str) -> Option<Item> {
        let next = self.engine.next.iter().flat_map(|q| q.queue.iter().chain(&q.upcoming).chain(&q.history));
        let lists = self.collections.values().flat_map(|c| &c.all).chain(&self.home.items);
        next.chain(lists).find(|item| item.uri == uri && !item.name.is_empty()).cloned()
    }

    fn songs_named(&mut self, found: &[Item]) -> Task<Message> {
        for q in [Some(&mut self.queue), self.engine.next.as_mut()].into_iter().flatten() {
            for item in q.queue.iter_mut().chain(&mut q.upcoming).filter(|item| item.name.is_empty()) {
                if let Some(known) = found.iter().find(|known| known.uri == item.uri) {
                    *item = Item { uid: item.uid, ..known.clone() };
                }
            }
        }
        self.queue_covers()
    }

    /// Nothing brings it back by itself: a song held for it would only start
    /// at some surprising later moment.
    fn give_up(&mut self) {
        self.engine.held = None;
        self.engine.resume = false;
    }

    /// Soloist isn't there (any more).
    fn unbind(&mut self) -> Task<Message> {
        self.engine.look_run += 1;
        (self.engine.heard, self.engine.heard_at, self.engine.next) = (None, None, None);
        let on = self.on_soloist();
        // It may stop in the middle of a song, which goes on when it's back.
        self.engine.resume |= on && self.ctl.devices.remote_playing;
        let Some(bound) = self.engine.bound.take() else { return Task::none() };
        self.ctl.devices.switching.take_if(|to| *to == Output::Device(bound.id));
        if !on {
            return Task::none();
        }
        self.set_remote(None)
    }

    /// One look for Soloist among the devices; the next follows until it's there.
    fn look_for_soloist(&mut self, run: u64, attempt: u32) -> Task<Message> {
        if run != self.engine.look_run {
            return Task::none();
        }
        if self.demo {
            return Task::done(Eng::Looked { run, attempt, result: Ok(crate::demo::soloist_found()) }.into());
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
        if run != self.engine.look_run {
            return Task::none();
        }
        let Status::Ready { name, .. } = &self.engine.status else { return Task::none() };
        match result {
            Ok(found) => {
                // Two of that name: one of them is somebody else, or gone soon.
                let mut named = found.list.iter().filter(|d| d.name == *name);
                if let (Some(device), None) = (named.next().cloned(), named.next()) {
                    self.ctl.devices.list = found.list.clone();
                    return self.bind(device, &found);
                }
            }
            Err(e) => log::warn!("looking for Soloist among the devices: {e}"),
        }
        if attempt == LOOKS {
            log::warn!("Soloist is signed in, but Spotify doesn't list it");
        }
        let wait = match attempt {
            0..LOOKS => LOOK_EVERY,
            LOOKS..50 => Duration::from_secs(10),
            _ => Duration::from_secs(60),
        };
        Task::perform(tokio::time::sleep(wait), move |()| Eng::Look { run, attempt: attempt + 1 }.into())
    }

    /// Soloist is there: the controls drive it from now on.
    fn bind(&mut self, device: Device, found: &Found) -> Task<Message> {
        let e = &mut self.engine;
        e.bound = Some(device.clone());
        e.bound_at = Some(Instant::now());
        e.troubled = false;
        // A setup left open by an earlier start has nothing left to show.
        e.setup &= e.chosen;
        let held = e.held.take();
        let resume = std::mem::take(&mut e.resume);
        if !self.demo && !self.core.settings().soloist_ready {
            if let Err(e) = self.core.update_settings(|s| s.soloist_ready = true) {
                log::warn!("couldn't note that Soloist is set up: {e:#}");
            }
        }
        // Whatever plays on another device stays there, unless something else is asked for.
        let elsewhere = found.playing && !device.active;
        if let Some(body) = held {
            let stop = self.pause_here();
            let show = self.set_remote(Some(device.clone()));
            return Task::batch([stop, show, self.play_there(device.id, body)]);
        }
        // Spotify may still think that the one before plays.
        if resume && !elsewhere {
            return self.go_on_there(device.id);
        }
        // What still plays in the built-in player moves over.
        if self.ctl.devices.remote.is_none() && self.player.playing {
            return self.update(Message::Ctl(Ctl::UseDevice(Output::Device(device.id))));
        }
        self.ctl.devices.remote_playing = found.playing;
        let shown = found.list.iter().find(|d| d.active && elsewhere).cloned().unwrap_or(device);
        self.set_remote(Some(shown))
    }

    fn not_running(&mut self) -> Task<Message> {
        self.engine.held = None;
        self.toast(self.engine.line());
        Task::none()
    }

    fn stop_soloist(&mut self) -> Task<Message> {
        // The player bar comes back to this computer's own player.
        let back = self.unbind();
        self.last = None;
        self.give_up();
        let e = &mut self.engine;
        e.run += 1;
        e.retrying = false;
        e.troubled = false;
        e.quality = None;
        e.become_(Status::Off);
        if self.demo {
            return back;
        }
        let core = self.core.clone();
        Task::batch([back, Task::future(async move { core.soloist_stop().await }).discard()])
    }

    /// Signed out: Soloist was that account's as well.
    pub(super) fn engine_sign_out(&mut self) -> Task<Message> {
        if let Err(e) = self.core.update_settings(|s| s.soloist_ready = false) {
            log::warn!("couldn't note that Soloist isn't set up any more: {e:#}");
        }
        self.engine.autostarted = false;
        self.engine.setup = false;
        self.stop_soloist()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quality_is_said_in_words() {
        assert_eq!(quality_line(false, None, "Ogg Vorbis", 160), "Ogg Vorbis · 160 kbps · plays on this computer");
        assert_eq!(quality_line(false, Some(Quality::High), "", 0), "Plays on this computer", "no song is open yet");
        assert_eq!(quality_line(true, Some(Quality::Lossless(Some(24))), "", 0), "Soloist · Lossless, 24-bit · plays on this computer");
        assert_eq!(quality_line(true, None, "Ogg Vorbis", 320), "Soloist · plays on this computer");
    }

    fn state() -> EngineState {
        let settings = Settings { engine: "soloist".into(), soloist_device_name: "Desk".into(), ..Settings::default() };
        EngineState { key: Some(Source::Keyring), ..EngineState::new(&settings, true) }
    }

    fn pairing() -> Status {
        Status::Pairing { name: "Desk".into(), program: "soloist".into() }
    }

    fn ready() -> Status {
        Status::Ready { name: "Desk".into(), version: "1".into() }
    }

    fn device() -> Device {
        Device { id: "d".into(), name: "Desk".into(), kind: "Computer".into(), volume: None, active: false }
    }

    /// As if the status had been that for this long.
    fn after(mut s: EngineState, waited: Duration) -> EngineState {
        s.since = Instant::now().checked_sub(waited).unwrap();
        s
    }

    #[test]
    fn the_engine_setting_round_trips() {
        for engine in Engine::ALL {
            assert_eq!(Engine::from_setting(engine.setting()), engine);
        }
        assert_eq!(Engine::from_setting("something else"), Engine::BuiltIn, "anything unknown is the built-in player");
    }

    #[test]
    fn the_setup_goes_one_step_at_a_time() {
        let mut s = state();
        s.key = None;
        assert_eq!(s.stage(), Stage::Key(None));
        s.key = Some(Source::Keyring);
        let steps = [
            (Status::Starting, Stage::Starting, 2),
            (Status::Downloading { received: 5, total: 0 }, Stage::Downloading(None), 2),
            (Status::Downloading { received: 5, total: 10 }, Stage::Downloading(Some(0.5)), 2),
            (pairing(), Stage::Pairing("Desk".into()), 3),
            (ready(), Stage::Verifying("Desk".into()), 3),
            (Status::Failed(Failure::Download), Stage::Failed(Failure::Download), 2),
            (Status::Failed(Failure::InvalidKey), Stage::Key(Some(Failure::InvalidKey.message())), 1),
        ];
        for (status, stage, step) in steps {
            s.become_(status);
            assert_eq!((s.stage(), s.stage().step()), (stage, step));
        }
        s.become_(ready());
        s.bound = Some(device());
        assert_eq!((s.stage(), s.stage().step()), (Stage::Ready, STEPS + 1));
        s.new_key = true;
        assert_eq!(s.stage().step(), 1, "another key was asked for");
    }

    /// Every start goes by quietly, unless it takes long or fails.
    #[test]
    fn a_banner_only_says_what_matters() {
        let mut s = state();
        for status in [Status::Starting, pairing(), ready()] {
            s.become_(status);
            assert!(s.banner().is_none());
        }
        s = after(s, GRACE);
        assert!(s.banner().unwrap().busy);
        s.bound = Some(device());
        assert!(s.banner().is_none(), "it's there");
        s.bound = None;
        s.become_(pairing());
        s = after(s, PAIRING_GRACE);
        let banner = s.banner().unwrap();
        assert!(!banner.busy && matches!(banner.buttons[0].1, Eng::SetUp));
        s.setup = true;
        assert!(s.banner().is_none(), "the setup says it");
        s.setup = false;
        s.become_(Status::Failed(Failure::Stopped));
        assert!(matches!(s.banner().unwrap().buttons[0].1, Eng::Retry));
        s.become_(Status::Failed(Failure::BadBuild));
        assert!(matches!(s.banner().unwrap().buttons[0].1, Eng::Use(Engine::BuiltIn)));
        s.engine = Engine::BuiltIn;
        assert!(s.banner().is_none());
    }

    #[test]
    fn it_is_started_again_a_few_times() {
        let mut s = state();
        for wait in RETRIES {
            assert_eq!(s.retry_after(&Failure::Stopped, true), Some(wait));
        }
        assert_eq!(s.retry_after(&Failure::Stopped, true), None);
        assert!(!s.retrying);
        // It held for a while in between.
        s.bound_at = Instant::now().checked_sub(STABLE);
        assert_eq!(s.retry_after(&Failure::Stopped, true), Some(RETRIES[0]));
        s.retries = 0;
        assert_eq!(s.retry_after(&Failure::Stopped, false), None, "in the setup, it's said");
        s.retries = 0;
        assert_eq!(s.retry_after(&Failure::Expired, true), None, "that wouldn't help");
    }

    #[test]
    fn the_help_opens_by_itself_and_stays_as_chosen() {
        let mut s = state();
        s.become_(pairing());
        assert!(!s.help_open());
        s = after(s, HELP_AFTER);
        assert!(s.help_open());
        s.help = Some(false);
        assert!(!s.help_open());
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
        // Without one, Soloist gets a name from Spotidwid.
        s.device_input = "   ".into();
        assert_eq!(s.take_device_name().as_deref(), Some(""));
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

    // --- The whole way, on the app ---------------------------------------------

    /// The app with Soloist as its player, on its way.
    fn app(name: &str) -> App {
        let dir = std::env::temp_dir().join(format!("spotidwid-engine-{name}-{}", std::process::id()));
        let core = spotidwid_core::Core::new(dir.join("config"), dir.join("cache"), spotidwid_core::events::ignore()).unwrap();
        core.update_settings(|s| s.engine = "soloist".into()).unwrap();
        let (_, bus) = futures::channel::mpsc::unbounded();
        let (mut app, _) = App::boot(core, bus, false);
        app.engine.run = 1;
        app.engine.key = Some(Source::Keyring);
        let _ = app.soloist_told(1, Status::Starting);
        let _ = app.soloist_told(1, ready());
        app
    }

    fn found(list: Vec<Device>, playing: bool) -> Found {
        Found { list, playing }
    }

    fn phone(active: bool) -> Device {
        Device { id: "p".into(), name: "Phone".into(), kind: "Smartphone".into(), volume: None, active }
    }

    fn look(app: &mut App, found: Found) {
        let run = app.engine.look_run;
        let _ = app.soloist_looked(run, 0, Ok(found));
    }

    fn remote(app: &App) -> Option<&str> {
        app.ctl.devices.remote.as_ref().map(|d| d.id.as_str())
    }

    fn song() -> Option<spotidwid_core::queue::Item> {
        serde_json::from_value(serde_json::json!({ "uid": 1, "uri": "spotify:track:x", "name": "x", "artists": [], "album": null, "show": null, "image": null, "duration_ms": 1000, "explicit": false })).ok()
    }

    #[tokio::test]
    async fn it_connects_by_itself() {
        use super::super::Transport;
        let mut app = app("connects");
        assert!(app.soloist_away(Transport::Play) && app.soloist_away(Transport::Toggle));
        look(&mut app, found(vec![phone(false)], false));
        assert_eq!(remote(&app), None, "not listed yet");
        look(&mut app, found(vec![device(), Device { id: "other".into(), ..device() }], false));
        assert_eq!(remote(&app), None, "which one?");
        look(&mut app, found(vec![phone(false), device()], false));
        assert_eq!(remote(&app), Some("d"));
        assert!(app.on_soloist() && !app.soloist_away(Transport::Play));
        assert!(app.ctl.devices.switching.is_none(), "nothing starts by itself");
        assert!(app.core.settings().soloist_ready, "from now on without the setup");
        // News of an earlier start changes nothing.
        let _ = app.soloist_told(0, Status::Failed(Failure::Stopped));
        assert!(app.on_soloist());
    }

    #[tokio::test]
    async fn the_colours_come_with_the_cover_even_when_it_is_late() {
        use crate::covers::{thumb_url, Loaded};
        use spotidwid_core::color::Rgb;
        let mut app = app("colours");
        let red = || Some(Loaded { handle: iced::widget::image::Handle::from_rgba(1, 1, vec![200, 20, 20, 255]), color: Some(Rgb(200, 20, 20)), colors: vec![Rgb(200, 20, 20)] });
        let show = |app: &mut App, image: Option<&str>| {
            let mut item = song().unwrap();
            item.image = image.map(str::to_string);
            let old = app.player.clone();
            app.player.item = Some(item);
            let _ = app.after_player_change(&old);
        };
        // The song first, its cover a moment later.
        show(&mut app, None);
        assert!(app.cover_colors.is_empty());
        let (one, two) = ("https://i.scdn.co/image/one", "https://i.scdn.co/image/two");
        show(&mut app, Some(one));
        let _ = app.update(Message::AlbumColor(thumb_url(one), red()));
        assert_eq!(app.cover_colors, [Rgb(200, 20, 20)]);
        // One that comes late, for a song that's over, changes nothing.
        show(&mut app, Some(two));
        app.cover_colors.clear();
        let _ = app.update(Message::AlbumColor(thumb_url(one), red()));
        assert!(app.cover_colors.is_empty());
        // A cover that is here stays when it can't be fetched again.
        for _ in 0..5 {
            let _ = app.update(Message::AlbumColor(thumb_url(one), None));
            let _ = app.update(Message::AlbumColor(thumb_url(two), None));
        }
        assert!(app.covers.get(&thumb_url(one)).is_some());
    }

    #[tokio::test]
    async fn music_on_another_device_stays_there() {
        let mut app = app("elsewhere");
        look(&mut app, found(vec![phone(true), device()], true));
        assert_eq!(remote(&app), Some("p"));
        assert!(app.engine.bound.is_some() && !app.on_soloist());
    }

    #[tokio::test]
    async fn what_plays_here_moves_over() {
        use super::super::Transport;
        let mut app = app("moves");
        app.player.item = song();
        assert!(app.player.item.is_some());
        app.player.playing = true;
        assert!(!app.soloist_away(Transport::Toggle) && !app.soloist_away(Transport::Pause), "it can be paused until then");
        look(&mut app, found(vec![device()], false));
        assert!(!app.player.playing, "paused here");
        assert!(app.ctl.devices.switching == Some(Output::Device("d".into())));
        // If that fails, the controls go to Soloist all the same.
        let _ = app.update(Ctl::Switched(Output::Device("d".into()), Err("no".into())).into());
        assert_eq!(remote(&app), Some("d"));
    }

    #[tokio::test]
    async fn a_song_chosen_early_waits_and_never_plays_twice() {
        let mut app = app("held");
        app.player.item = song();
        app.player.playing = true;
        let _ = app.update(Eng::Hold(serde_json::json!({ "uris": ["spotify:track:y"] })).into());
        assert!(app.engine.held.is_some());
        look(&mut app, found(vec![device()], false));
        assert!(app.engine.held.is_none() && !app.ctl.devices.local.as_ref().unwrap().playing);
        assert_eq!(remote(&app), Some("d"));
        // A late word from the built-in player doesn't take the controls back.
        let late = crate::app::PlayerState { playing: true, ..Default::default() };
        assert!(app.local_state(late).is_none());
        assert_eq!(remote(&app), Some("d"));
    }

    #[tokio::test]
    async fn after_a_crash_it_goes_on() {
        let mut app = app("crash");
        look(&mut app, found(vec![device()], false));
        app.ctl.devices.remote_playing = true;
        let _ = app.soloist_told(1, Status::Failed(Failure::Stopped));
        assert!(app.engine.retrying && app.engine.bound.is_none() && remote(&app).is_none());
        let _ = app.engine_update(Eng::Again(1));
        let run = app.engine.run;
        assert_eq!(run, 2);
        let _ = app.soloist_told(run, ready());
        // Spotify still lists it as playing, as it was before.
        look(&mut app, found(vec![Device { active: true, ..device() }], true));
        assert!(app.ctl.devices.switching == Some(Output::Device("d".into())));
        // Back to the built-in player meanwhile: the switch means nothing any more.
        let _ = app.use_engine(Engine::BuiltIn);
        let _ = app.update(Ctl::Switched(Output::Device("d".into()), Ok(())).into());
        assert_eq!(remote(&app), None);
    }

    #[tokio::test]
    async fn the_song_from_last_time_waits_for_play() {
        use super::super::Transport;
        use spotidwid_core::kept::Kept;
        let mut app = app("last");
        app.demo = false;
        app.last = Some(Kept::shown(song().unwrap(), &Snapshot::default(), 700));
        app.player.item = song();
        // Before Soloist is there, it's held for it.
        assert!(app.go_on_with_last(Transport::Toggle).is_some());
        let _ = app.go_on_with_last(Transport::Seek(500));
        app.demo = true;
        look(&mut app, found(vec![device()], false));
        app.demo = false;
        let shown = app.or_last_song(crate::app::PlayerState::default());
        assert_eq!((shown.item.unwrap().name.as_str(), shown.position_ms), ("x", 500), "Soloist has nothing");
        assert!(app.go_on_with_last(Transport::Toggle).is_some() && app.player.playing);
        assert!(app.go_on_with_last(Transport::Toggle).is_none(), "now it's to pause");
        assert!(app.song_to_keep().is_none(), "it's kept already");
        let _ = app.or_last_song(crate::app::PlayerState { item: song(), ..Default::default() });
        assert!(app.last.is_none() && app.song_to_keep().is_some(), "it plays: a new one to keep");
    }

    #[tokio::test]
    async fn dragged_panels_leave_room_for_the_page() {
        use crate::ui::edge::Pull;
        let mut app = app("edges");
        app.window_size = iced::Size::new(1600.0, 900.0);
        let usual = (app.panel_width(), app.sidebar_width());
        let _ = app.update(crate::app::Message::PullEdge(true, Pull::To(5000.0)));
        let _ = app.update(crate::app::Message::PullEdge(true, Pull::Done));
        assert_eq!((app.panel_width(), app.prefs.panel_width), (640.0, Some(640.0)));
        let _ = app.update(crate::app::Message::PullEdge(false, Pull::To(10.0)));
        assert_eq!(app.sidebar_width(), 180.0);
        // In a smaller window it gives way, and comes back with it.
        app.window_size.width = 1280.0;
        assert!(app.panel_width() < 640.0 && app.panel_width() >= 320.0);
        app.window_size.width = 1600.0;
        assert_eq!(app.panel_width(), 640.0);
        for panel in [true, false] {
            let _ = app.update(crate::app::Message::PullEdge(panel, Pull::Reset));
        }
        assert_eq!((app.panel_width(), app.sidebar_width()), usual);
    }

    fn named(uri: &str, name: &str) -> Item {
        Item { uri: format!("spotify:track:{uri}"), name: name.into(), duration_ms: 200_000, ..Item::default() }
    }

    /// Soloist saying that it plays that, 10 s in.
    fn plays(name: &str, active: bool, playing: bool) -> Heard {
        let player = crate::app::PlayerState { ready: true, playing, position_ms: 10_000, item: Some(named(name, name)), ..Default::default() };
        Heard { active, player, ..Heard::default() }
    }

    fn shown(app: &App) -> Option<&str> {
        app.player.item.as_ref().map(|item| item.name.as_str())
    }

    /// What `/me/player` says when that device plays that song.
    fn spotify_says(device: &str, song: &str) -> Value {
        serde_json::json!({
            "is_playing": true, "progress_ms": 5000, "device": { "id": device, "name": device, "type": "Smartphone" },
            "item": { "uri": format!("spotify:track:{song}"), "id": song, "name": song, "duration_ms": 200_000, "artists": [], "album": { "name": "Album", "images": [] } }
        })
    }

    #[tokio::test]
    async fn the_player_bar_shows_what_soloist_says() {
        let mut app = app("heard");
        look(&mut app, found(vec![device()], false));
        let _ = app.soloist_heard(1, plays("a", true, true));
        assert!(app.soloist_plays() && app.player.playing && app.ctl.devices.remote_playing);
        assert_eq!(shown(&app), Some("a"));
        assert!((10_000..11_000).contains(&app.position_ms()));
        // Spotify lags behind.
        let _ = app.update(Ctl::Polled(Ok(spotify_says("d", "b"))).into());
        assert_eq!(shown(&app), Some("a"));
        // An earlier run of Soloist has nothing to say any more.
        let _ = app.soloist_heard(0, plays("old", true, false));
        assert!(shown(&app) == Some("a") && app.player.playing);
        let _ = app.soloist_heard(1, plays("a", true, false));
        assert!(!app.player.playing && !app.ctl.devices.remote_playing);
        // With the built-in player it isn't listened to.
        let _ = app.use_engine(Engine::BuiltIn);
        let run = app.engine.run;
        let _ = app.soloist_heard(run, plays("late", true, true));
        assert!(shown(&app) != Some("late") && !app.player.playing);
    }

    #[tokio::test]
    async fn what_soloist_said_before_it_was_listed_is_shown_then() {
        let mut app = app("early");
        let _ = app.soloist_heard(1, plays("a", true, true));
        assert_eq!(shown(&app), None);
        look(&mut app, found(vec![Device { active: true, ..device() }], true));
        assert!(app.on_soloist() && app.player.playing);
        assert_eq!(shown(&app), Some("a"));
    }

    #[tokio::test]
    async fn nothing_plays_here_once_the_music_went_to_another_device() {
        let mut app = app("inactive");
        look(&mut app, found(vec![device()], false));
        let _ = app.soloist_heard(1, plays("a", true, true));
        // It may still say "playing", but not here.
        let _ = app.soloist_heard(1, plays("a", false, true));
        assert!(!app.soloist_plays() && !app.player.playing && !app.ctl.devices.remote_playing);
        // Spotify knows of nothing that plays: it stays that way.
        let _ = app.update(Ctl::Polled(Ok(Value::Null)).into());
        assert!(shown(&app) == Some("a") && !app.player.playing);
        // Or it knows where: the bar follows.
        let _ = app.update(Ctl::Polled(Ok(spotify_says("p", "b"))).into());
        assert_eq!((remote(&app), shown(&app)), (Some("p"), Some("b")));
        assert!(app.player.playing && !app.on_soloist());
        // And back again.
        let _ = app.soloist_heard(1, plays("c", true, true));
        assert_eq!((remote(&app), shown(&app)), (Some("d"), Some("c")));
    }

    #[tokio::test]
    async fn soloists_queue_is_shown_with_every_name() {
        let mut app = app("queue");
        look(&mut app, found(vec![device()], false));
        let _ = app.soloist_heard(1, plays("a", true, true));
        let next = Snapshot { queue: vec![named("b", "b")], upcoming: vec![Item { uid: 7, ..named("c", "") }, named("d", "d")], ..Snapshot::default() };
        let _ = app.soloist_queue(0, next.clone());
        assert!(app.queue.upcoming.is_empty(), "from an earlier run");
        let _ = app.soloist_queue(1, next.clone());
        assert_eq!(app.queue.current.as_ref().map(|item| item.name.as_str()), Some("a"));
        assert_eq!((app.queue.queue.len(), app.queue.upcoming.len()), (1, 2));
        assert_eq!(app.queue.upcoming[0].name, "");
        let _ = app.update(Eng::Named(vec![named("c", "Found")]).into());
        assert_eq!((app.queue.upcoming[0].uid, app.queue.upcoming[0].name.as_str()), (7, "Found"));
        // Said again, it's known already.
        let _ = app.soloist_queue(1, next);
        assert_eq!(app.queue.upcoming[0].name, "Found");
        // Spotify's own list is behind, and the built-in player's is another one.
        let _ = app.update(Ctl::Next(Ok(serde_json::json!({ "queue": [] }))).into());
        assert_eq!(app.queue.upcoming.len(), 2);
    }

    #[tokio::test]
    async fn milkdrop_can_have_its_own_pace_and_size() {
        use crate::prefs::{FrameRate, Sharpness};
        let mut app = app("milk-pace");
        app.window_size = iced::Size::new(1600.0, 900.0);
        let usual = (app.pace(false).frame, app.milk_longest(false));
        assert_eq!(app.milk_each(), None);
        assert!(app.milk_longest(true) < usual.1);
        app.prefs.milk.sharpness = Sharpness::P720;
        assert_eq!(app.milk_longest(false), 1280.0);
        app.prefs.milk.sharpness = Sharpness::P1440;
        assert_eq!(app.milk_longest(true), 1600.0, "not more than the window has");
        app.prefs.milk.frame_rate = FrameRate::OneTwenty;
        assert_eq!(app.pace(false).frame, usual.0, "only where MilkDrop is to be seen");
        app.panel.full = true;
        app.panel.tab = crate::app::panel::Tab::MilkDrop;
        let own = app.pace(false);
        assert!(own.frame < usual.0 && own.eased.is_none());
        app.prefs.milk.frame_rate = FrameRate::Thirty;
        assert!(app.pace(false).frame > usual.0);
    }

    #[tokio::test]
    async fn soloists_queue_can_be_changed() {
        use crate::app::library::{Payload, Target};
        use crate::app::panel::Pnl;
        use spotidwid_core::queue::List;
        let mut app = app("edit-queue");
        look(&mut app, found(vec![device()], false));
        let _ = app.soloist_heard(1, plays("a", true, true));
        let next = Snapshot { queue: vec![named("q", "q"), named("r", "r")], upcoming: vec![named("b", "b"), named("c", "c"), named("d", "d")], ..Snapshot::default() };
        let _ = app.soloist_queue(1, next);
        assert!(!app.queue_editable(), "not without a connection of the app's own");
        app.auth.playback = true;
        assert!(app.queue_editable());
        let shown = |app: &App| [&app.queue.queue, &app.queue.upcoming].map(|list| list.iter().map(|i| i.name.as_str()).collect::<String>());
        let drop = |app: &mut App, list, index, to_list, to| {
            let _ = app.queue_drop(Payload::Queue { list, index, uri: String::new(), label: String::new() }, Target::Queue(to_list, to));
        };
        // Before the row it's dropped on, wherever it comes from.
        drop(&mut app, List::Context, 0, List::Context, 2);
        assert_eq!(shown(&app), ["qr", "cbd"]);
        drop(&mut app, List::Context, 2, List::Queue, 1);
        assert_eq!(shown(&app), ["qdr", "cb"]);
        // What was added by hand plays first, so there it stays.
        drop(&mut app, List::Queue, 0, List::Context, 1);
        assert_eq!(shown(&app), ["drq", "cb"]);
        let _ = app.update(Pnl::Remove(List::Queue, 1).into());
        assert_eq!(shown(&app), ["dq", "cb"]);
        let _ = app.update(Pnl::Clear.into());
        assert_eq!(shown(&app), ["", "cb"]);
    }

    #[tokio::test]
    async fn another_device_shows_its_own_queue() {
        let mut app = app("their-queue");
        look(&mut app, found(vec![phone(true), device()], true));
        let _ = app.update(Ctl::Polled(Ok(spotify_says("p", "a"))).into());
        let song = |name: &str| spotify_says("p", name)["item"].clone();
        let _ = app.update(Ctl::Next(Ok(serde_json::json!({ "currently_playing": song("a"), "queue": [song("b"), song("c")] }))).into());
        let names = |app: &App| app.queue.upcoming.iter().map(|item| item.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&app), ["b", "c"]);
        assert_eq!(app.queue.current.as_ref().map(|item| item.name.as_str()), Some("a"));
        // What the built-in player and Soloist have next isn't what plays there.
        let own = Snapshot { upcoming: vec![named("x", "x")], ..Snapshot::default() };
        let _ = app.update(Message::Ext(crate::platform::Ext::Core(Box::new(spotidwid_core::Event::Queue(own.clone())))));
        let _ = app.soloist_queue(1, own.clone());
        assert_eq!(names(&app), ["b", "c"]);
        // Back here, it is.
        let _ = app.use_engine(Engine::BuiltIn);
        let _ = app.set_remote(None);
        let _ = app.update(Message::Ext(crate::platform::Ext::Core(Box::new(spotidwid_core::Event::Queue(own)))));
        assert_eq!(names(&app), ["x"]);
    }
}
