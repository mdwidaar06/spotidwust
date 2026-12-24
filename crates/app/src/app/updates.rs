//! New versions: when to look, what to say about one and fetching it. With
//! "Look for updates automatically" off there is no timer and no request: only
//! the button in Settings → App asks.
use super::settings::Tab;
use super::{App, Message, Page};
use crate::prefs::LOOK_EVERY;
use iced::futures::SinkExt;
use iced::widget::operation::{self as op, AbsoluteOffset};
use iced::Task;
use spotidwid_core::update::{self, Block, Download, Platform, Update, Version};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long after the start the one-time question waits for the window to settle.
const ASK_AFTER: Duration = Duration::from_secs(4);

/// A newer version, ready to show.
#[derive(Debug)]
pub struct Found {
    pub update: Update,
    /// "Version 0.8.0".
    pub title: String,
    /// The same for each version above this one, with its notes.
    pub notes: Vec<(String, Vec<Block>)>,
}

impl Found {
    fn new(update: Update) -> Self {
        let title = |v: &Version| format!("Version {v}");
        let notes = update.notes.iter().map(|(v, notes)| (title(v), update::blocks(notes))).collect();
        Found { title: title(&update.version), notes, update }
    }
}

#[derive(Debug, Default)]
pub enum Check {
    #[default]
    Idle,
    Newest,
    Failed(String),
    Found(Box<Found>),
}

#[derive(Debug, Default)]
pub enum Fetch {
    #[default]
    Not,
    Running {
        done: u64,
        total: u64,
    },
    Done(PathBuf),
    Failed(String),
}

/// The small card in the corner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Card {
    /// May Spotidwid look by itself?
    Ask,
    /// There is a new version: its number.
    New(String),
    /// How far the new version is that installs by itself.
    Own,
}

/// What to do with a file once it is here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Install,
    Open,
    Show,
}

impl Step {
    pub fn of(file: &str) -> Step {
        // The name may carry a number: "Setup-x64 (1).exe".
        if file.contains("Spotidwid-Setup-x64") {
            Step::Install
        } else if file.ends_with(".dmg") || file.ends_with(".deb") {
            Step::Open
        } else {
            Step::Show
        }
    }
}

/// A downloaded version to install as the program ends, and whether to start it.
static KEPT: Mutex<Option<(PathBuf, bool)>> = Mutex::new(None);

/// Installs what is kept. For the very end of the program.
pub fn install_kept() {
    let Some((file, restart)) = KEPT.lock().ok().and_then(|mut kept| kept.take()) else { return };
    log::info!("installing the new version, then {}", if restart { "starting it" } else { "that's it" });
    if let Err(e) = update::apply(Platform::here(), &file, restart) {
        log::error!("couldn't install the new version: {e}");
    }
}

#[derive(Debug, Default)]
pub struct Updates {
    /// This copy can put a new version in its own place: a restart is all it takes.
    pub by_itself: bool,
    pub check: Check,
    pub fetch: Fetch,
    pub card: Option<Card>,
    /// The button was pressed and the answer isn't in yet.
    pub checking: bool,
    /// A request is on its way.
    looking: bool,
    /// The sign-in at the start has been heard of.
    signed_in_known: bool,
    /// The sleep until the next look; dropping it ends it.
    waiting: Option<iced::task::Handle>,
}

#[derive(Debug, Clone)]
pub enum Upd {
    /// Time to ask the question.
    Ask,
    /// "Yes" or "No thanks".
    Answer(bool),
    /// The card's cross, or "Not now".
    CloseCard,
    WhatsNew,
    /// The words in the title bar.
    Badge,
    /// "Restart to update".
    Restart,
    /// The button in Settings.
    Check,
    /// The automatic look is due.
    Look,
    Checked(Result<Option<Update>, String>),
    Download,
    Progress(u64, u64),
    Downloaded(Result<PathBuf, String>),
    /// Install, open or show the file.
    Next,
    /// Where the Updates part is on the Settings page.
    Place(Option<f32>),
}

impl From<Upd> for Message {
    fn from(message: Upd) -> Self {
        Message::Updates(message)
    }
}

/// The version running.
pub fn running() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version(0, 0, 0))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs())
}

/// The Updates part of the App tab, to scroll to.
pub fn place_id() -> iced::widget::Id {
    iced::widget::Id::new("updates")
}

impl Updates {
    pub(super) fn begin(&mut self, cache: &Path, demo: bool) {
        self.by_itself = demo || update::replaces_itself(Platform::here());
        if !demo {
            let cache = cache.to_path_buf();
            std::thread::spawn(move || update::tidy(&cache, running()));
        }
    }

    /// Has a version that's ready installed as the program ends.
    pub(super) fn keep(&self, restart: bool, demo: bool) {
        if let (Fetch::Done(file), true, false) = (&self.fetch, self.by_itself, demo) {
            *KEPT.lock().unwrap_or_else(|e| e.into_inner()) = Some((file.clone(), restart));
        }
    }

    /// The words in the title bar, and the version they're about.
    pub fn badge(&self) -> Option<String> {
        let Check::Found(found) = &self.check else { return None };
        if !self.by_itself || found.update.file.is_none() {
            return None;
        }
        Some(match self.fetch {
            Fetch::Running { .. } => "Downloading update…".into(),
            Fetch::Done(_) => "Update ready".into(),
            Fetch::Not | Fetch::Failed(_) => format!("Update to {}", found.update.version),
        })
    }
}

impl App {
    pub(super) fn updates_update(&mut self, message: Upd) -> Task<Message> {
        match message {
            Upd::Ask => {
                if self.prefs.updates.to_ask() && self.updates.card.is_none() {
                    self.updates.card = Some(Card::Ask);
                }
            }
            Upd::Answer(yes) => return self.set_auto_updates(yes),
            Upd::CloseCard => {
                if self.updates.card.take() == Some(Card::Ask) {
                    self.prefs.updates.asked = true;
                    self.save_prefs();
                }
            }
            Upd::WhatsNew => {
                self.updates.card = None;
                return self.show_updates();
            }
            Upd::Check => {
                if !matches!(self.updates.fetch, Fetch::Running { .. }) {
                    self.updates.checking = true;
                    return self.look();
                }
            }
            Upd::Look => {
                if self.prefs.updates.auto {
                    let look = self.look();
                    return Task::batch([look, self.plan_look()]);
                }
            }
            Upd::Checked(result) => {
                self.checked(result);
                if self.updates.by_itself && self.prefs.updates.auto && !matches!(self.updates.fetch, Fetch::Done(_)) {
                    return self.download();
                }
            }
            Upd::Badge => self.updates.card = if self.updates.card == Some(Card::Own) { None } else { Some(Card::Own) },
            Upd::Restart => {
                if self.demo || !matches!(self.updates.fetch, Fetch::Done(_)) {
                    return Task::none();
                }
                self.save_prefs();
                let quit = self.quit();
                self.updates.keep(true, false);
                return quit;
            }
            Upd::Download => return self.download(),
            Upd::Progress(done, total) => {
                if matches!(self.updates.fetch, Fetch::Running { .. }) {
                    self.updates.fetch = Fetch::Running { done, total };
                }
            }
            Upd::Downloaded(result) => {
                self.updates.fetch = match result {
                    Ok(path) => Fetch::Done(path),
                    Err(e) => Fetch::Failed(e),
                };
            }
            Upd::Next => return self.next_step(),
            Upd::Place(Some(y)) => return op::scroll_to(Page::Settings.scroll_id(), AbsoluteOffset { x: 0.0, y }),
            Upd::Place(None) => {}
        }
        Task::none()
    }

    /// Settings → App with the Updates part in view.
    fn show_updates(&mut self) -> Task<Message> {
        self.settings.tab = Tab::App;
        // `go` scrolls by itself when it goes there with the dot showing.
        let scrolls = self.page != Page::Settings && self.update_dot();
        let go = self.go(Page::Settings, true);
        if scrolls {
            return go;
        }
        go.chain(self.scroll_to_updates())
    }

    pub(super) fn scroll_to_updates(&self) -> Task<Message> {
        crate::ui::probe::place(Page::Settings.scroll_id(), place_id()).map(|y| Upd::Place(y).into())
    }

    pub(super) fn set_auto_updates(&mut self, on: bool) -> Task<Message> {
        self.prefs.updates.answer(on);
        self.updates.card = None;
        self.save_prefs();
        self.plan_look()
    }

    /// Sleeps until the next look, or not at all when it is off.
    pub(super) fn plan_look(&mut self) -> Task<Message> {
        if !self.prefs.updates.auto || self.demo {
            self.updates.waiting = None;
            return Task::none();
        }
        let wait = self.prefs.updates.wait(now(), self.started.elapsed().as_secs()).min(LOOK_EVERY);
        let (sleep, handle) = Task::perform(tokio::time::sleep(Duration::from_secs(wait)), |_| Message::Updates(Upd::Look)).abortable();
        self.updates.waiting = Some(handle.abort_on_drop());
        sleep
    }

    /// The question is for a start that finds you signed in already.
    pub(super) fn ask_about_updates(&mut self, signed_in: bool) -> Task<Message> {
        let first = !std::mem::replace(&mut self.updates.signed_in_known, true);
        if first && signed_in && self.prefs.updates.to_ask() && !self.demo {
            return Task::perform(tokio::time::sleep(ASK_AFTER), |_| Upd::Ask.into());
        }
        Task::none()
    }

    /// Asks GitHub, unless it is being asked already.
    fn look(&mut self) -> Task<Message> {
        if std::mem::replace(&mut self.updates.looking, true) {
            return Task::none();
        }
        self.prefs.updates.last_check = now();
        self.save_prefs();
        if self.demo {
            return Task::done(Upd::Checked(Ok(crate::demo::update())).into());
        }
        Task::perform(
            async {
                let client = update::client()?;
                update::check(&client, update::RELEASES, running(), Platform::here()).await
            },
            |result| Upd::Checked(result).into(),
        )
    }

    pub(crate) fn checked(&mut self, result: Result<Option<Update>, String>) {
        self.updates.looking = false;
        // A look of its own says nothing when it fails or finds nothing new.
        let pressed = std::mem::take(&mut self.updates.checking);
        if matches!(self.updates.fetch, Fetch::Running { .. }) {
            return;
        }
        match result {
            Err(e) => {
                log::info!("looking for updates: {e}");
                if pressed {
                    self.updates.check = Check::Failed(e);
                }
                return;
            }
            Ok(None) => {
                self.prefs.updates.found = None;
                if matches!(self.updates.card, Some(Card::New(_) | Card::Own)) {
                    self.updates.card = None;
                }
                self.updates.check = Check::Newest;
                self.updates.fetch = Fetch::Not;
            }
            Ok(Some(update)) => {
                let version = update.version.to_string();
                let same = matches!(&self.updates.check, Check::Found(f) if f.update.version == update.version);
                if self.prefs.updates.told.as_ref() != Some(&version) {
                    self.prefs.updates.told = Some(version.clone());
                    // One that installs by itself says so in the title bar.
                    if !pressed && !self.updates.by_itself {
                        self.updates.card = Some(Card::New(version.clone()));
                    }
                }
                self.prefs.updates.found = Some(version);
                // A file fetched for an older version is no use for this one.
                if !same {
                    self.updates.fetch = Fetch::Not;
                }
                self.updates.check = Check::Found(Box::new(Found::new(update)));
            }
        }
        self.save_prefs();
    }

    /// A newer version that hasn't been looked at: the dot on Settings.
    pub fn update_dot(&self) -> bool {
        let seen = &self.prefs.updates;
        seen.found.as_deref().and_then(Version::parse).is_some_and(|v| v > running()) && seen.looked != seen.found
    }

    /// Once the App tab is on screen, its news has been seen.
    pub(super) fn sync_updates(&mut self) -> Task<Message> {
        if self.page != Page::Settings || !self.settings.sees(Tab::App) || self.mini.open || self.panel.full {
            return Task::none();
        }
        match &self.updates.check {
            Check::Found(found) => {
                let version = Some(found.update.version.to_string());
                if self.prefs.updates.looked != version {
                    self.prefs.updates.looked = version;
                    if matches!(self.updates.card, Some(Card::New(_))) {
                        self.updates.card = None;
                    }
                    self.save_prefs();
                }
            }
            // The dot is from before the restart: fetch what it was about.
            Check::Idle if self.update_dot() && self.prefs.updates.auto && !self.updates.looking => {
                self.updates.checking = true;
                return self.look();
            }
            _ => {}
        }
        Task::none()
    }

    fn download(&mut self) -> Task<Message> {
        let Check::Found(found) = &self.updates.check else { return Task::none() };
        let Some(file) = found.update.file.clone() else { return Task::none() };
        if matches!(self.updates.fetch, Fetch::Running { .. }) {
            return Task::none();
        }
        self.updates.fetch = Fetch::Running { done: 0, total: file.size };
        if self.demo {
            return Task::stream(demo_download(file)).map(Message::Updates);
        }
        let folder = if self.updates.by_itself { Some(update::kept(&self.core.cache_dir, found.update.version)) } else { update::downloads_dir() };
        Task::stream(real_download(file, folder)).map(Message::Updates)
    }

    fn next_step(&mut self) -> Task<Message> {
        let Fetch::Done(path) = &self.updates.fetch else { return Task::none() };
        if self.demo {
            return Task::none();
        }
        let step = Step::of(&path.to_string_lossy());
        let target = match step {
            Step::Show => path.parent().unwrap_or(path),
            _ => path,
        };
        if let Err(e) = open::that_detached(target) {
            self.toast(format!("Couldn't open it: {e}"));
        } else if step == Step::Install {
            // The installer can't replace a running program.
            self.save_prefs();
            return self.quit();
        }
        Task::none()
    }
}

/// The download, reporting each new percent.
fn real_download(file: Download, folder: Option<PathBuf>) -> impl iced::futures::Stream<Item = Upd> {
    iced::stream::channel(8, async move |mut out: iced::futures::channel::mpsc::Sender<Upd>| {
        let mut ticks = out.clone();
        let result = async {
            let client = update::client()?;
            let folder = folder.ok_or("Couldn't find your Downloads folder.")?;
            let (mut last, mut said) = (u64::MAX, Instant::now());
            update::download(&client, &file, &folder, move |done, total| {
                // Without a total, a few times a second.
                let step = (done * 100).checked_div(total).unwrap_or_else(|| said.elapsed().as_millis() as u64 / 250);
                if step != last {
                    (last, said) = (step, if total > 0 { Instant::now() } else { said });
                    let _ = ticks.try_send(Upd::Progress(done, total));
                }
            })
            .await
        }
        .await;
        let _ = out.send(Upd::Downloaded(result)).await;
    })
}

/// Demo mode: the progress of a download, with nothing fetched.
fn demo_download(file: Download) -> impl iced::futures::Stream<Item = Upd> {
    iced::stream::channel(8, async move |mut out: iced::futures::channel::mpsc::Sender<Upd>| {
        for i in 1..=20 {
            tokio::time::sleep(Duration::from_millis(300)).await;
            let _ = out.send(Upd::Progress(file.size / 20 * i, file.size)).await;
        }
        let _ = out.send(Upd::Downloaded(Ok(PathBuf::from("Downloads").join(file.name)))).await;
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::{UpdatePrefs, LOOK_AFTER};

    #[test]
    fn any_answer_ends_the_question() {
        for auto in [true, false] {
            let mut prefs = UpdatePrefs::default();
            assert!(prefs.to_ask() && !prefs.auto, "off until said otherwise");
            prefs.answer(auto);
            assert!(!prefs.to_ask() && prefs.auto == auto);
        }
        let mut ui = serde_json::Value::Null;
        crate::prefs::Prefs { updates: UpdatePrefs { asked: true, ..UpdatePrefs::default() }, ..Default::default() }.store(&mut ui);
        assert!(!crate::prefs::Prefs::from_ui(&ui).updates.to_ask(), "remembered, also when closed");
    }

    #[test]
    fn looks_at_most_once_a_day_and_not_at_once() {
        let at = |last_check| UpdatePrefs { last_check, ..UpdatePrefs::default() };
        assert_eq!(at(0).wait(1_000_000, 0), LOOK_AFTER);
        assert_eq!(at(1_000_000).wait(1_000_000 + 3600, 0), LOOK_EVERY - 3600);
        assert_eq!(at(0).wait(1_000_000, 500), 0, "switched on later: at once");
        assert_eq!(at(2_000_000).wait(1_000_000, 0), LOOK_AFTER, "a clock set back doesn't stop it");
    }

    #[test]
    fn the_title_bar_says_how_far_an_update_is() {
        let found = |file: Option<Download>| Check::Found(Box::new(Found::new(Update { version: Version(9, 0, 0), notes: vec![], page: String::new(), file })));
        let file = Download { name: "Spotidwid-Setup-x64.exe", url: String::new(), sum_url: String::new(), size: 9 };
        let mut updates = Updates { by_itself: true, ..Updates::default() };
        assert_eq!(updates.badge(), None);
        updates.check = found(Some(file.clone()));
        assert_eq!(updates.badge().as_deref(), Some("Update to 9.0.0"));
        updates.fetch = Fetch::Running { done: 1, total: 9 };
        assert_eq!(updates.badge().as_deref(), Some("Downloading update…"));
        updates.fetch = Fetch::Done("setup.exe".into());
        assert_eq!(updates.badge().as_deref(), Some("Update ready"));
        // One the user has to install is told of by the card, as before.
        updates.by_itself = false;
        assert_eq!(updates.badge(), None);
        updates.keep(true, false);
        assert!(KEPT.lock().unwrap().is_none(), "and never installed by itself");
        updates = Updates { by_itself: true, check: found(None), ..Updates::default() };
        assert_eq!(updates.badge(), None);
    }

    #[test]
    fn the_file_says_the_next_step() {
        assert_eq!(Step::of("Spotidwid-Setup-x64.exe"), Step::Install);
        assert_eq!(Step::of("Spotidwid-Setup-x64 (1).exe"), Step::Install);
        assert_eq!(Step::of("Spotidwid-Portable-x64.exe"), Step::Show);
        assert_eq!(Step::of("Spotidwid-macOS.dmg"), Step::Open);
        assert_eq!(Step::of("Spotidwid-Linux-amd64 (2).deb"), Step::Open);
        assert_eq!(Step::of("Spotidwid-Linux-x86_64.AppImage"), Step::Show);
    }
}
