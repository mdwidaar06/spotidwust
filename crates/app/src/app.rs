//! The application: state, messages, update and subscriptions. Views live
//! in `view/`.
//!
//! Redraw policy (the efficiency rules): nothing ticks while idle. Timers run
//! only while they have something to show: the clock while a song plays, the
//! visualiser while it is on screen and the window is visible, the hue drift
//! at a low rate when motion is on, and animation frames only while a spring
//! is moving. Everything stops while the window is minimised or hidden (and
//! the pop-out player is closed: it keeps the clock and its springs going).
use crate::covers::{self, Covers};
use crate::gfx::glass::Scene;
use crate::live::{self, Pace, Playhead};
use crate::platform::{self, media, usage::Usage, Ext};
use crate::prefs::{Shade, FrameRate, Geometry, Look, Prefs, Styles};
use crate::ui::spring::{Clock, Spring};
use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::widget::operation::{self as op, AbsoluteOffset};
use iced::{event, mouse, time, touch, window, Event, Point, Size, Subscription, Task};
use serde_json::Value;
use spotidwid_core::auth::Kind;
use spotidwid_core::color::Rgb;
use spotidwid_core::engine::PlayerState;
use spotidwid_core::kept::Kept;
use spotidwid_core::queue::{Item, Snapshot};
use spotidwid_core::service::AuthStatus;
use spotidwid_core::{Core, Event as CoreEvent, Transport};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub mod account;
pub mod controls;
pub mod browse;
pub mod engine;
pub mod friends;
pub mod jam;
pub mod last;
pub mod library;
pub mod menu;
pub mod milk;
pub mod mini;
pub mod panel;
pub mod report;
pub mod saving;
pub mod settings;
pub mod similar;
pub mod shown;
pub mod skins;
pub mod stats;
pub mod updates;
pub mod widget;

pub use account::Acc;
pub use controls::Ctl;
pub use browse::Browse;
pub use engine::Eng;
pub use friends::Fr;
pub use jam::Jm;
pub use library::Lib;
use library::{Collection, Drag, Edit, Library, Search};
use menu::{Menu, Mnu};
pub use panel::Pnl;
use panel::PanelState;
pub use settings::Set;
pub use mini::Mini;
pub use skins::Skn;
pub use updates::Upd;
use mini::MiniState;
pub use widget::Wgt;

pub const ROW_HEIGHT: f32 = 48.0;
/// How far the play button leans toward the pointer, at most (px).
const MAGNET_X: f32 = 2.0;
/// The gradient before any song has played: the house rose with violet and
/// coral (the same colours the springs start at).
/// Of the Liked Songs cover.
const LIKED_COLOR: Rgb = Rgb(0x4f, 0x2d, 0xf5);
const HOUSE_COLORS: [Rgb; 3] = [Rgb(0xfa, 0x2d, 0x48), Rgb(140, 51, 191), Rgb(242, 115, 77)];
const MAGNET_Y: f32 = 1.0;

/// A Spotify id (22 base62 characters), stored inline so `Page` stays `Copy`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Sid {
    len: u8,
    bytes: [u8; 32],
}

impl Sid {
    pub fn new(id: &str) -> Option<Sid> {
        if id.is_empty() || id.len() > 32 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        let mut bytes = [0u8; 32];
        bytes[..id.len()].copy_from_slice(id.as_bytes());
        Some(Sid { len: id.len() as u8, bytes })
    }
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or_default()
    }
}

impl std::fmt::Debug for Sid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    Home,
    Search,
    Library,
    Liked,
    Settings,
    Playlist(Sid),
    Album(Sid),
    Artist(Sid),
    /// A podcast.
    Show(Sid),
    /// Your Episodes: saved podcast episodes.
    Episodes,
    /// Your top music.
    Top,
}

impl Page {
    pub fn key(self) -> String {
        match self {
            Page::Home => "home".into(),
            Page::Search => "search".into(),
            Page::Library => "library".into(),
            Page::Liked => "liked".into(),
            Page::Settings => "settings".into(),
            Page::Playlist(id) => format!("playlist:{}", id.as_str()),
            Page::Album(id) => format!("album:{}", id.as_str()),
            Page::Artist(id) => format!("artist:{}", id.as_str()),
            Page::Show(id) => format!("show:{}", id.as_str()),
            Page::Episodes => "episodes".into(),
            Page::Top => "top".into(),
        }
    }
    pub fn parse(s: &str) -> Option<Page> {
        if let Some((kind, id)) = s.split_once(':') {
            let id = Sid::new(id)?;
            return match kind {
                "playlist" => Some(Page::Playlist(id)),
                "album" => Some(Page::Album(id)),
                "artist" => Some(Page::Artist(id)),
                "show" => Some(Page::Show(id)),
                _ => None,
            };
        }
        Some(match s {
            "home" => Page::Home,
            "search" => Page::Search,
            "library" => Page::Library,
            "liked" => Page::Liked,
            "settings" => Page::Settings,
            "episodes" => Page::Episodes,
            "top" => Page::Top,
            _ => return None,
        })
    }
    pub fn scroll_id(self) -> iced::widget::Id {
        iced::widget::Id::from(format!("scroll-{}", self.key()))
    }
}

/// A list of playable songs shown on a page, with its selection.
#[derive(Debug, Default)]
pub struct TrackList {
    pub items: Vec<Item>,
    pub loading: bool,
    pub error: Option<String>,
    pub selected: Option<usize>,
    pub hovered: Option<usize>,
    /// Scroll offset and visible height, for virtualisation.
    pub offset: f32,
    pub height: f32,
    pub name: Option<String>,
    pub uri: Option<String>,
    /// Where the rows start inside the page's scrollable, when a header
    /// scrolls with them (artist, podcast and top music pages).
    pub top: f32,
    /// Row height when it isn't `ROW_HEIGHT` (episodes); 0 means `ROW_HEIGHT`.
    pub row_height: f32,
}

impl TrackList {
    pub fn row(&self) -> f32 {
        if self.row_height > 0.0 { self.row_height } else { ROW_HEIGHT }
    }

    /// The rows worth building: what is on screen plus a few either side.
    pub fn window(&self) -> std::ops::Range<usize> {
        let row = self.row();
        let first = ((self.offset - self.top) / row).floor().max(0.0) as usize;
        let count = ((self.height.max(600.0)) / row).ceil() as usize + 8;
        let start = first.saturating_sub(4).min(self.items.len());
        start..(start + count).min(self.items.len())
    }
}

/// Animated bits of the interface.
pub struct Motion {
    pub clock: Clock,
    /// Nav selector position (index), glides between items.
    pub nav: Spring,
    /// Magnetic play button offset.
    pub play_x: Spring,
    pub play_y: Spring,
    pub play_scale: Spring,
    /// 0 while paused, 1 while playing: Material's play button changes shape.
    pub play_shape: Spring,
    pub heart: Spring,
    /// Album colour channels.
    pub album: [Spring; 3],
    /// The colour of the page shown, and how much of it.
    pub page: [Spring; 4],
    /// The two other gradient colours (rgb, rgb).
    pub palette: [Spring; 6],
    /// Visualiser strength (fades in/out with playback).
    pub viz: Spring,
    /// Sidebar width: 0 open, 1 collapsed to icons and covers.
    pub side: Spring,
    /// The search field: 0 a small pill, 1 open full width.
    pub search: Spring,
    /// The full-screen view: 0 down in the player bar, 1 covering the window.
    pub full: Spring,
    /// The panel on the right: 0 out of sight, 1 all the way in.
    pub panel: Spring,
}

impl Motion {
    fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        [&mut self.nav, &mut self.play_x, &mut self.play_y, &mut self.play_scale, &mut self.play_shape, &mut self.heart, &mut self.viz, &mut self.side, &mut self.search, &mut self.full, &mut self.panel]
            .into_iter()
            .chain(self.album.iter_mut())
            .chain(self.palette.iter_mut())
            .chain(self.page.iter_mut())
    }
    pub fn moving(&self) -> bool {
        let s = [&self.nav, &self.play_x, &self.play_y, &self.play_scale, &self.play_shape, &self.heart, &self.viz, &self.side, &self.search, &self.full, &self.panel];
        s.iter().any(|s| !s.settled()) || self.album.iter().chain(&self.palette).chain(&self.page).any(|s| !s.settled())
    }
}

pub struct App {
    pub core: Arc<Core>,
    pub window: Option<window::Id>,
    pub prefs: Prefs,
    pub reduced_motion_os: bool,
    /// The search field is open (it starts as a small pill).
    pub search_open: bool,
    /// The last panel open on the right, drawn while it slides away.
    pub panel_last: Option<crate::prefs::Panel>,
    /// The distinct colours of the playing song's cover, strongest first
    /// (none yet: the house colours).
    pub cover_colors: Vec<Rgb>,
    /// The cover they were last asked of, and how often in vain.
    colors_of: Option<(String, u8)>,
    /// The Settings page: its tab, and what is typed there.
    pub settings: settings::State,
    /// When the clear button was last pressed: that click shouldn't fold the field.
    search_cleared: Option<Instant>,
    pub auth: AuthStatus,
    pub client_id_input: String,
    pub busy: Option<&'static str>,
    /// The sign-in waiting for the browser. Its button starts it again.
    pub signing_in: Option<Kind>,
    /// Spotify refused the built-in player a song's key, and nothing has played since.
    pub key_refused: bool,
    pub player: PlayerState,
    /// When `player.position_ms` was, or will be, true: a song that has just
    /// begun or been moved is heard once the output gets to it.
    pub anchor: Instant,
    pub queue: Snapshot,
    /// With Soloist: what played before the app was closed, until something plays.
    last: Option<Kept>,
    pub waveform: Vec<f32>,
    pub waveform_track: String,
    /// The waveform was measured from the whole file, not filled in by playback.
    pub waveform_full: bool,
    /// Seek preview while dragging the seek bar (0..1).
    pub seeking: Option<f32>,
    pub volume_preview: Option<f32>,
    pub page: Page,
    pub back: Vec<Page>,
    pub forward: Vec<Page>,
    pub home: TrackList,
    /// Which songs are in Liked Songs, and the Save in picker.
    pub saving: saving::Saving,
    pub library: Library,
    pub search: Search,
    /// Playlist and album pages visited this session.
    pub collections: std::collections::HashMap<Page, Collection>,
    pub edit: Option<Edit>,
    pub drag: Option<Drag>,
    pub menu: Option<Menu>,
    /// The right panel and the full-screen Now Playing view.
    pub panel: PanelState,
    /// The Winamp-style mini player (Ctrl M).
    pub mini: MiniState,
    /// The library of Winamp skins.
    pub skins: skins::Skins,
    /// The devices menu, the sleep timer and the equalizer.
    pub ctl: controls::Controls,
    /// Visible height of a page's list before it first scrolls.
    pub list_height: f32,
    pub window_size: Size,
    pub me_id: Option<String>,
    pub user_name: Option<String>,
    /// The account button and its menu: picture, plan, profile link.
    pub account: account::Account,
    /// The friend activity panel.
    pub friends: friends::Friends,
    pub jam: jam::Jam,
    pub covers: Covers,
    /// Artist, podcast, Your Episodes and top music pages.
    pub browse: browse::State,
    pub scene: Scene,
    pub motion: Motion,
    /// The main window, for what only Windows does, and how many pictures a
    /// second the screen it is on shows.
    hwnd: Option<usize>,
    screen_rate: Option<f32>,
    /// When the title bar was last pressed, and where the window was then.
    bar_pressed: Option<(Instant, Option<(f32, f32)>)>,
    pub visible: bool,
    /// Closed to the tray: the main window is hidden, so nothing animates for
    /// it, and it draws nothing. (X11 still draws a hidden window whenever
    /// anything changes, and with the pop-out player open, its clock changes
    /// things four times a second.)
    pub in_tray: bool,
    /// Nothing of the window can be seen, says the system.
    covered: bool,
    /// The main window was closed to the tray where windows can't hide
    /// (Wayland) while the mini player was open: it comes back as the mini player.
    reopen_mini: bool,
    pub focused: bool,
    pub maximized: bool,
    pub geometry: Option<Geometry>,
    pub toasts: Vec<String>,
    /// What was just copied: its button shows a tick for a moment.
    pub copied: Option<String>,
    /// What the built-in player really plays, as last looked at for the stats.
    pub stream: spotidwid_core::engine::Stream,
    /// How many toasts have gone: each new oldest one gets its own time.
    toasts_gone: u64,
    /// The keyboard shortcuts sheet is open.
    pub shortcuts: bool,
    /// The sidebar opened by hand while the window is too narrow for it.
    pub sidebar_peek: bool,
    pub see_through: bool,
    started: Instant,
    tray: Option<platform::tray::Tray>,
    /// What the Mac's menu bar says beside its icon.
    bar_says: Option<String>,
    _keys: Option<platform::hotkeys::Keys>,
    pub demo: bool,
    /// The pop-out player: its window, while open, and its drawer.
    pub widget: widget::Widget,
    /// Settings → Playback engine: the built-in player or Spotify Soloist.
    pub engine: engine::EngineState,
    /// New versions: the card, the check and the download.
    pub updates: updates::Updates,
    /// What the app uses of the computer, while Settings show it.
    pub usage: Usage,
}

#[derive(Debug, Clone)]
pub enum Message {
    Ext(Ext),
    WindowOpened(window::Id),
    WindowEvent(window::Event),
    Minimized(Option<bool>),
    /// Nothing of the window can be seen, or some of it again.
    Covered(bool),
    /// The system is light (or dark), if it says.
    SystemShade(Option<bool>),
    PlatformReady { see_through: bool, hwnd: Option<usize> },
    /// The app has been up long enough to say that it started.
    Started,
    Drag,
    Minimize,
    ToggleMaximize,
    Close,
    ResizeFrom(window::Direction),
    /// The pop-out player (its window and everything in it).
    Widget(Wgt),
    Milk(milk::Mlk),
    // Animation and timers
    Frame(Instant),
    /// The clock shows another second (what moves in between is in `live`).
    Clock,
    // Navigation
    Go(Page),
    Back,
    Forward,
    Scrolled(Page, iced::widget::scrollable::Viewport),
    // Sign-in and setup
    ClientId(String),
    SaveClientId,
    SignIn(Kind),
    /// False: it gave way to a newer one.
    SignedIn(Kind, Result<bool, String>),
    Auth(AuthStatus),
    EngineStarted(Result<PlayerState, String>),
    OpenUrl(String),
    // Data
    Me(Result<Value, String>),
    Recent(Result<Vec<Item>, String>),
    /// The Save in picker and the add buttons.
    Save(saving::Save),
    Cover(String, Option<covers::Loaded>),
    AlbumColor(String, Option<covers::Loaded>),
    /// A cover whose colours couldn't be fetched is tried again.
    ColorsAgain(String),
    /// The edge of the panel on the right (true) or of Your Library was dragged.
    PullEdge(bool, crate::ui::edge::Pull),
    /// Read the account again, after a try that failed.
    AskMe,
    /// The window moved here; whether it's maximised.
    Placed(Point, bool),
    /// The window has this size; whether it's maximised.
    Sized(Size, bool),
    // Playback
    Transport(Transport),
    Done(Result<(), String>),
    SeekPreview(f32),
    SeekCommit(f32),
    VolumePreview(f32),
    VolumeCommit(f32),
    ToggleMute,
    ToggleLike,
    PlayRow(Page, usize),
    SelectRow(Page, usize),
    HoverRow(Page, Option<usize>),
    /// The pointer left a row (it names the row: moving up, the next row's enter comes first).
    LeaveRow(Page, usize),
    /// While dragging, the pointer moved over a row: `true` in its lower half, where a drop
    /// lands after it.
    DragOverRow(Page, usize, bool),
    PlayHover(Option<Point>),
    PlayPress,
    /// Settings.
    Set(Set),
    /// Song length or time left, under the seek bar.
    ToggleRemaining,
    /// Open (and focus) or fold the search pill.
    SearchPill(bool),
    /// A click or Escape while search is open: is the field still focused?
    SearchCheck,
    SearchFocused(bool),
    /// The clear button: empties the field and keeps typing in it.
    SearchClear,
    /// The sidebar's button or Ctrl B: fold it, or open it (for now, if the
    /// window is narrow).
    ToggleSidebar,
    SignOut,
    Key(keyboard::Key, Modifiers),
    Mouse(mouse::Button),
    /// The keyboard shortcuts sheet open or closed.
    Shortcuts(bool),
    DismissToast,
    /// Time to look at what the app uses.
    Usage,
    /// The graphics card has something it lacked for the last picture.
    DrawAgain,
    /// Something without a page was clicked.
    CantOpen,
    /// Your Library, Search, playlist pages, drag and drop.
    Lib(Lib),
    /// The right-click menu.
    Menu(Mnu),
    /// The devices menu, the sleep timer and the equalizer.
    Ctl(Ctl),
    /// Artist, podcast, Your Episodes and top music pages.
    Browse(Browse),
    /// Songs of a dropped album or playlist, fetched: add them.
    AddItems(Page, Vec<Item>, Option<usize>),
    /// The queue, lyrics and Now Playing panels, and the full-screen view.
    Panel(Pnl),
    /// The Winamp-style mini player.
    Mini(Mini),
    /// The library of Winamp skins.
    Skins(Skn),
    /// Settings → Playback engine.
    Engine(Eng),
    /// The account button and its menu.
    Account(Acc),
    /// The friend activity panel.
    Friends(Fr),
    /// Joining and leaving a Jam.
    Jam(Jm),
    /// Looking for new versions.
    Updates(Upd),
}

/// While a sign-in waits for the browser.
const IN_BROWSER: &str = "Waiting for Spotify in your browser. Nothing opened? Click again.";

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl App {
    /// `died`: the last start never got through (see `start`).
    pub fn boot(core: Arc<Core>, bus: futures::channel::mpsc::UnboundedReceiver<Ext>, died: bool) -> (Self, Task<Message>) {
        let settings = core.settings();
        let prefs = Prefs::from_ui(&settings.ui);
        crate::logo::choose(prefs.logo);
        crate::ui::typeface::apply(crate::ui::typeface::Wanted::of(&prefs, &crate::ui::typeface::folder(&core.config_dir)));
        let page = prefs.last_page.as_deref().and_then(Page::parse).filter(|_| settings.start_page == "last");
        let page = page.unwrap_or(match settings.start_page.as_str() {
            "liked" => Page::Liked,
            "library" => Page::Library,
            _ => Page::Home,
        });
        let reduced_motion_os = platform::motion::os_prefers_reduced();
        let mut scene = Scene { blur: prefs.performance.blur(), ..Scene::default() };
        let rose = [0.98, 0.176, 0.282];
        scene.album = rose;
        let window_size = prefs.window.map(|g| Size::new(g.width, g.height)).unwrap_or(Size::new(1280.0, 820.0));
        // The main window, where the saved geometry puts it. The app runs as a
        // daemon (for the pop-out player's window), so it opens it itself.
        let (main, open) = window::open(window_settings(&prefs));
        let open = open.map(Message::WindowOpened);
        let widget = widget::Widget::new(&prefs.widget);
        let app = App {
            client_id_input: settings.client_id.clone(),
            core: core.clone(),
            window: Some(main),
            reduced_motion_os,
            search_open: false,
            panel_last: prefs.panel,
            search_cleared: None,
            cover_colors: Vec::new(),
            colors_of: None,
            settings: settings::State::default(),
            auth: AuthStatus::default(),
            busy: None,
            signing_in: None,
            key_refused: false,
            toasts_gone: 0,
            player: PlayerState { volume: settings.volume, ..PlayerState::default() },
            anchor: Instant::now(),
            queue: Snapshot::default(),
            last: None,
            waveform: Vec::new(),
            waveform_track: String::new(),
            waveform_full: false,
            seeking: None,
            volume_preview: None,
            page,
            back: Vec::new(),
            forward: Vec::new(),
            home: TrackList::default(),
            saving: saving::Saving::default(),
            library: Library::new(&prefs),
            search: Search::default(),
            collections: Default::default(),
            edit: None,
            drag: None,
            menu: None,
            panel: PanelState::default(),
            mini: MiniState::default(),
            skins: skins::Skins::default(),
            ctl: controls::Controls::new(settings.equalizer.clone()),
            list_height: 600.0,
            window_size,
            me_id: None,
            user_name: None,
            account: account::Account::default(),
            friends: friends::Friends::default(),
            jam: jam::Jam::default(),
            covers: Covers::default(),
            browse: browse::State::default(),
            scene,
            motion: Motion {
                clock: Clock::default(),
                nav: Spring::new(nav_index(page)),
                // Critically damped: the lean settles without overshooting.
                play_x: Spring::with(0.0, 300.0, 35.0),
                play_y: Spring::with(0.0, 300.0, 35.0),
                play_scale: Spring::bouncy(1.0),
                play_shape: Spring::bouncy(0.0),
                heart: Spring::bouncy(1.0),
                album: rose.map(Spring::new),
                page: [0.0; 4].map(Spring::new),
                palette: [0.55, 0.2, 0.75, 0.95, 0.45, 0.3].map(Spring::new),
                viz: Spring::new(0.0),
                // Close to critically damped: a width that overshoots looks loose.
                side: Spring::with(if library::sidebar_folds(&prefs, window_size.width, false) { 1.0 } else { 0.0 }, 320.0, 34.0),
                // A little overshoot as it opens, then it settles.
                search: Spring::with(0.0, 340.0, 26.0),
                // The sheet arrives quickly with a touch of overshoot, which it
                // never shows (it stops at the edge); a drawer that overshoots
                // looks loose, so the panel is all but critically damped.
                full: Spring::with(0.0, 300.0, 29.0),
                panel: Spring::with(if prefs.panel.is_some() { 1.0 } else { 0.0 }, 340.0, 36.0),
            },
            visible: true,
            covered: false,
            in_tray: false,
            reopen_mini: false,
            focused: true,
            maximized: prefs.window.map(|g| g.maximized).unwrap_or(false),
            geometry: prefs.window,
            prefs,
            toasts: Vec::new(),
            copied: None,
            stream: Default::default(),
            shortcuts: false,
            sidebar_peek: false,
            see_through: false,
            started: Instant::now(),
            hwnd: None,
            screen_rate: None,
            bar_pressed: None,
            tray: None,
            bar_says: None,
            _keys: None,
            demo: crate::demo::enabled(),
            widget,
            engine: engine::EngineState::new(&settings, crate::demo::enabled()),
            updates: updates::Updates::default(),
            usage: Usage::default(),
        };
        let auth = app.ask_auth();
        let bus = Task::run(bus, Message::Ext);
        let mut app = app;
        if died {
            app.toast("Spotidwid stopped while it was starting last time, so for now it draws without the graphics card. Close and open it to try again.");
        }
        app.engine_refresh();
        // A custom colour shows from the first frame.
        app.apply_colors();
        for s in app.motion.album.iter_mut().chain(app.motion.palette.iter_mut()) {
            s.snap(s.target);
        }
        app.sync_scene();
        app.updates.begin(&app.core.cache_dir, app.demo);
        if app.demo {
            crate::demo::fill(&mut app);
            app.set_cover_colors(crate::demo::album_palette().to_vec());
            for s in app.motion.album.iter_mut().chain(app.motion.palette.iter_mut()) {
                s.snap(s.target);
            }
            app.motion.viz.snap(1.0);
            app.sync_scene();
            let page = app.load_page(app.page);
            let panel = app.panel_follow_song();
            crate::demo::updates(&mut app);
            let open = open.then(crate::demo::open_at_start);
            return (app, Task::batch([open, bus, page, panel]));
        }
        let look = app.plan_look();
        let shade = if app.prefs.shade == Shade::System { platform::shade::now().map(Message::SystemShade) } else { Task::none() };
        (app, Task::batch([open, auth, bus, look, shade]))
    }

    fn quit(&self) -> Task<Message> {
        if let Some(soloists) = self.song_to_keep() {
            self.core.keep_song(soloists);
        }
        self.core.shutdown();
        crate::start::done();
        // A new version that's here is installed on the way out.
        self.updates.keep(false, self.demo);
        iced::exit()
    }

    /// Music is coming out: playing, and the audio has started.
    pub fn audible(&self) -> bool {
        self.player.playing && !self.player.buffering
    }

    pub fn motion_on(&self) -> bool {
        match self.prefs.motion {
            crate::prefs::Motion::System => !self.reduced_motion_os,
            crate::prefs::Motion::On => true,
            crate::prefs::Motion::Off => false,
        }
    }

    /// Where the song is, for whatever moves along with it. The clock runs
    /// only once the audio has really started.
    pub fn playhead(&self) -> Playhead {
        let end = self.player.item.as_ref().map(|i| i.duration_ms).filter(|ms| *ms > 0).unwrap_or(u32::MAX);
        Playhead { ms: self.player.position_ms, at: self.anchor, playing: self.audible(), end }
    }

    /// Where the song is now.
    pub fn position_ms(&self) -> u32 {
        self.playhead().ms(Instant::now()) as u32
    }

    /// The player's state is `state` from now on, which says where the song
    /// is once the output has played what it still has.
    fn follow_player(&mut self, state: PlayerState) -> PlayerState {
        self.anchor = Instant::now() + Duration::from_millis(state.lead_ms as u64);
        std::mem::replace(&mut self.player, state)
    }

    pub fn volume(&self) -> f32 {
        self.volume_preview.unwrap_or(self.player.volume as f32)
    }

    pub fn list(&self, page: Page) -> Option<&TrackList> {
        match page {
            Page::Home => Some(&self.home),
            Page::Search => Some(&self.search.songs),
            Page::Playlist(_) | Page::Album(_) | Page::Liked => self.collections.get(&page).map(|c| &c.list),
            Page::Artist(_) | Page::Show(_) | Page::Episodes | Page::Top => self.browse_list(page),
            _ => None,
        }
    }

    fn list_mut(&mut self, page: Page) -> Option<&mut TrackList> {
        match page {
            Page::Home => Some(&mut self.home),
            Page::Search => Some(&mut self.search.songs),
            Page::Playlist(_) | Page::Album(_) | Page::Liked => self.collections.get_mut(&page).map(|c| &mut c.list),
            Page::Artist(_) | Page::Show(_) | Page::Episodes | Page::Top => self.browse_list_mut(page),
            _ => None,
        }
    }

    fn transport(&self, action: Transport) -> Task<Message> {
        // Another device in use: the controls drive it.
        if let Some(task) = self.remote_transport(action) {
            return task;
        }
        if self.demo {
            // Nothing to play in demo mode; the interface already shows the change.
            return Task::none();
        }
        let core = self.core.clone();
        Task::perform(async move { core.transport(action).await.map_err(err) }, Message::Done)
    }

    fn cover(&mut self, url: &str, px: u32) -> Task<Message> {
        if !self.covers.want(url) {
            return Task::none();
        }
        let http = self.core.http.clone();
        let url = url.to_string();
        Task::perform(covers::fetch(http, url.clone(), px), move |l| Message::Cover(url, l))
    }

    /// A cover for a card or the top of a page, sharp on this screen.
    fn card_cover(&mut self, url: &str) -> Task<Message> {
        // The demo's, and a picture just chosen for a playlist, are here already.
        if !url.starts_with("http") {
            return Task::none();
        }
        let (key, px) = (self.covers.card_key(url), self.covers.card_px());
        self.cover(&key, px)
    }

    /// The window is on another screen, or the interface has another size:
    /// sharp covers for what is on show.
    pub(crate) fn covers_rescaled(&mut self) -> Task<Message> {
        if !self.covers.set_scale(self.interface_scale() * self.mini.os_scale()) {
            return Task::none();
        }
        let page = self.page;
        Task::batch([self.header_cover(page), self.browse_covers(page), self.entry_covers(), self.widget_art(), self.bar_cover()])
    }

    /// The player bar's cover.
    pub(crate) fn bar_cover(&mut self) -> Task<Message> {
        let Some(url) = self.player.item.as_ref().and_then(|i| i.image.clone()) else { return Task::none() };
        self.card_cover(&url)
    }

    /// Covers for the rows on screen.
    fn visible_covers(&mut self, page: Page) -> Task<Message> {
        let Some(list) = self.list(page) else { return Task::none() };
        let urls: Vec<String> = list.items[list.window()]
            .iter()
            .filter_map(|i| i.image.as_deref().map(covers::thumb_url))
            .collect();
        let mut tasks: Vec<Task<Message>> = urls.iter().map(|u| self.cover(u, covers::THUMB_PX)).collect();
        // The add buttons on these rows need to know which songs are in Liked Songs.
        tasks.push(self.ask_liked(page));
        Task::batch(tasks)
    }

    fn load_page(&mut self, page: Page) -> Task<Message> {
        if page == Page::Settings {
            return self.fetch_speakers();
        }
        if !self.auth.web && !self.demo {
            return Task::none();
        }
        let core = self.core.clone();
        match page {
            Page::Library => Task::batch([self.update(Message::Lib(Lib::Tab(self.library.tab))), self.entry_covers()]),
            Page::Search => Task::batch([op::focus(Search::input_id()), self.entry_covers()]),
            Page::Playlist(_) | Page::Album(_) | Page::Liked => self.load_collection(page),
            Page::Artist(_) | Page::Show(_) | Page::Episodes | Page::Top => self.load_browse(page),
            Page::Home => {
                let shelves = self.load_shelves();
                if !self.home.items.is_empty() || self.home.loading {
                    return shelves;
                }
                self.home.loading = true;
                let me = self.ask_me();
                let recent = Task::perform(
                    async move {
                        let r = core.web.recently_played().await.map_err(err)?;
                        let mut seen = std::collections::HashSet::new();
                        Ok(r["items"]
                            .as_array()
                            .map(|a| {
                                a.iter()
                                    .filter_map(|e| spotidwid_core::web::to_item(&e["track"], None))
                                    .filter(|i| seen.insert(i.uri.clone()))
                                    .collect()
                            })
                            .unwrap_or_default())
                    },
                    Message::Recent,
                );
                Task::batch([me, recent, shelves])
            }
            _ => Task::none(),
        }
    }

    fn go(&mut self, page: Page, record: bool) -> Task<Message> {
        // The setup makes way for the page. A banner leads back to it.
        self.engine.setup = false;
        // Going anywhere leaves the full-screen view, the page shown included.
        let leave = if self.panel.full { self.panel_update(Pnl::Full(false)) } else { Task::none() };
        if page == self.page {
            return leave;
        }
        if record {
            self.back.push(self.page);
            self.forward.clear();
        }
        self.page = page;
        // With news waiting, the Settings button leads to it.
        let news = page == Page::Settings && self.update_dot();
        if news {
            self.settings.tab = settings::Tab::App;
        }
        let show = if news { self.scroll_to_updates() } else { Task::none() };
        self.prefs.last_page = Some(page.key());
        let search = if page == Page::Search { self.open_search() } else { Task::none() };
        glide(self.motion_on(), &mut self.motion.nav, nav_index(page));
        self.menu = None;
        let offset = self.prefs.scroll.get(&page.key()).copied().unwrap_or(0.0);
        let restore = op::scroll_to(page.scroll_id(), AbsoluteOffset { x: 0.0, y: offset });
        Task::batch([self.load_page(page), restore.chain(show), self.visible_covers(page), search, leave])
    }

    /// The full-screen view and the right panel move to wherever the last
    /// message left them: on a spring, or at once with motion off.
    fn sync_surfaces(&mut self) {
        if let Some(p) = self.prefs.panel {
            self.panel_last = Some(p);
        }
        let animate = self.motion_on() && self.visible && !self.mini.open;
        let targets = [(&mut self.motion.full, self.panel.full), (&mut self.motion.panel, self.prefs.panel.is_some())];
        for (spring, on) in targets {
            glide(animate, spring, if on { 1.0 } else { 0.0 });
        }
    }

    /// Opens the search pill to its full width and puts the cursor in it.
    fn open_search(&mut self) -> Task<Message> {
        self.search_open = true;
        glide(self.motion_on(), &mut self.motion.search, 1.0);
        op::focus(Search::input_id())
    }

    fn fold_search(&mut self) {
        self.search_open = false;
        glide(self.motion_on(), &mut self.motion.search, 0.0);
    }

    fn toast(&mut self, text: impl Into<String>) {
        let text = text.into();
        log::warn!("{text}");
        if self.toasts.last() == Some(&text) {
            return; // it's on screen already
        }
        self.toasts.push(text);
        if self.toasts.len() > 3 {
            self.drop_toasts(1);
        }
    }

    /// Takes the oldest toasts away.
    fn drop_toasts(&mut self, n: usize) {
        let n = n.min(self.toasts.len());
        self.toasts.drain(..n);
        self.toasts_gone += n as u64;
    }

    /// Whether you are signed in, and what for.
    fn ask_auth(&self) -> Task<Message> {
        let core = self.core.clone();
        Task::perform(async move { core.auth_status().await }, Message::Auth)
    }

    /// Who is signed in: playlists you can change depend on it.
    fn ask_me(&self) -> Task<Message> {
        let core = self.core.clone();
        Task::perform(async move { core.web.me().await.map_err(err) }, Message::Me)
    }

    /// The main window was closed to the tray (where windows can't hide):
    /// open a new one where the old one was. It comes back as the big
    /// window; the mini player, if that was open, follows once it's up.
    fn reopen_main(&mut self) -> Task<Message> {
        if self.window.is_some() {
            return Task::none();
        }
        if self.mini.open {
            self.reopen_mini = true;
        }
        // The mini player starts over in the new window (its skin is kept).
        self.mini.open = false;
        let (id, open) = window::open(window_settings(&self.prefs));
        self.window = Some(id);
        self.visible = true;
        self.in_tray = false;
        open.map(Message::WindowOpened)
    }

    fn save_prefs(&mut self) {
        self.prefs.window = self.geometry.map(|g| Geometry { maximized: self.maximized, ..g });
        if self.prefs.scroll.len() > 100 {
            // Every playlist and album ever opened leaves its place here.
            self.prefs.scroll.retain(|page, _| !page.contains(':'));
        }
        self.core.update_settings_soon(|s| self.prefs.store(&mut s.ui));
    }

    fn after_player_change(&mut self, old: &PlayerState) -> Task<Message> {
        let mut tasks = Vec::new();
        let new_uri = self.player.item.as_ref().map(|i| i.uri.clone());
        let old_uri = old.item.as_ref().map(|i| i.uri.clone());
        if new_uri != old_uri {
            if let Some(item) = self.player.item.clone() {
                let track = item.track_id().to_string();
                self.waveform = self.core.waveform(&track);
                self.waveform_full = self.core.waveform_full(&track);
                self.waveform_track = track;
                tasks.push(self.ask_liked_now());
                let artist = mini::artists(&item);
                if let Some(tray) = &self.tray {
                    tray.set_tooltip(&format!("{} · {}", item.name, artist));
                }
                // Not while the window or the pop-out player shows the song anyway.
                if self.player.playing && self.core.settings().notifications && !(self.visible && self.focused) && !self.widget.shown() {
                    platform::notify::song(&item.name, &artist);
                }
            }
            tasks.push(self.panel_follow_song());
            tasks.push(self.keep_song());
        } else {
            // Paused, no clock tells the lyrics that the song was moved.
            self.follow_lyrics();
        }
        // The song may be known before its cover is.
        tasks.push(self.ask_cover_colors());
        tasks.push(self.bar_cover());
        let shown = self.player.playing && self.prefs.visualiser.on() && self.prefs.performance.visuals();
        let motion = self.motion_on();
        for (spring, on) in [(&mut self.motion.viz, shown), (&mut self.motion.play_shape, self.player.playing)] {
            glide(motion, spring, if on { 1.0 } else { 0.0 });
        }
        self.update_media();
        self.say_in_menu_bar();
        Task::batch(tasks)
    }

    /// The song beside the icon in the Mac's menu bar, as chosen.
    pub(crate) fn say_in_menu_bar(&mut self) {
        let says = self.player.item.as_ref().and_then(|item| self.prefs.menu_bar.says(&item.name, &mini::artists(item), self.player.playing));
        if let Some(tray) = self.tray.as_ref().filter(|_| says != self.bar_says) {
            tray.set_text(says.as_deref());
            self.bar_says = says;
        }
    }

    fn update_media(&mut self) {
        let now = match &self.player.item {
            Some(item) => media::NowPlaying {
                title: Some(item.name.clone()),
                artist: Some(mini::artists(item)),
                album: item.album.as_ref().map(|a| a.name.clone()),
                cover: item.image.clone(),
                duration_ms: Some(item.duration_ms as u64),
                position_ms: Some(self.position_ms() as u64),
                playing: self.player.playing,
            },
            None => media::NowPlaying::default(),
        };
        media::update(now);
    }

    /// Adds what playback has measured of the song since the last time.
    fn fill_waveform(&mut self) {
        let news = self.core.waveform_news();
        if news.track != self.waveform_track || self.waveform_full || news.values.is_empty() {
            return;
        }
        let end = news.start + news.values.len();
        if self.waveform.len() < end {
            self.waveform.resize(end, 0.0);
        }
        for (slot, value) in self.waveform[news.start..end].iter_mut().zip(news.values) {
            *slot = slot.max(value);
        }
    }

    /// The playing song's cover colours arrived (distinct, strongest first).
    /// Gets the colours of the cover of the song playing, once for each cover.
    fn ask_cover_colors(&mut self) -> Task<Message> {
        let Some(url) = self.player.item.as_ref().and_then(|item| item.image.as_deref()).map(covers::thumb_url) else { return Task::none() };
        if self.colors_of.as_ref().is_some_and(|(of, _)| *of == url) {
            return Task::none();
        }
        self.colors_of = Some((url.clone(), 0));
        self.fetch_cover_colors(url)
    }

    fn fetch_cover_colors(&self, url: String) -> Task<Message> {
        let (http, key) = (self.core.http.clone(), url.clone());
        Task::perform(covers::fetch(http, url, covers::THUMB_PX), move |l| Message::AlbumColor(key, l))
    }

    pub(crate) fn set_cover_colors(&mut self, found: Vec<Rgb>) {
        self.cover_colors = found;
        self.apply_colors();
    }

    /// Points the gradient at the colours Settings asks for: the cover's or
    /// your own, blended into as many colours as chosen.
    pub(crate) fn apply_colors(&mut self) {
        self.set_palette(self.backdrop_colors());
    }

    /// The three colours behind the window, as Settings asks for them: a
    /// palette's own, or the cover's or your one colour blended into as many
    /// as chosen.
    pub(crate) fn backdrop_colors(&self) -> [Rgb; 3] {
        use crate::prefs::ColorSource;
        if let Some(seen) = self.milk_colours() {
            return spotidwid_core::color::blend(seen, self.prefs.gradient_colors.blend());
        }
        if let Some([a, b, c, _]) = self.prefs.colours() {
            return [a, b, c];
        }
        if self.prefs.color_source == ColorSource::Custom {
            return spotidwid_core::color::blend(&[self.prefs.custom()], self.prefs.gradient_colors.blend());
        }
        self.cover_backdrop()
    }

    /// The same from the cover of the song playing, whatever is chosen.
    pub(crate) fn cover_backdrop(&self) -> [Rgb; 3] {
        let found = if self.cover_colors.is_empty() { &HOUSE_COLORS[..] } else { &self.cover_colors[..] };
        spotidwid_core::color::blend(found, self.prefs.gradient_colors.blend())
    }

    /// The colour the page shown takes from its cover: r, g, b and how much.
    pub fn page_colour(&self) -> [f32; 4] {
        [0, 1, 2, 3].map(|i| self.motion.page[i].value.clamp(0.0, 1.0))
    }

    /// Whichever way another page came up, or its cover: its colour follows.
    fn sync_page_colour(&mut self) {
        let shown = self.prefs.page_colors && self.auth.web && !self.engine.setup;
        let colour = match self.page {
            Page::Liked if shown => Some(LIKED_COLOR),
            Page::Album(_) | Page::Playlist(_) if shown => {
                let cover = self.collections.get(&self.page).and_then(|c| c.image.as_deref());
                cover.and_then(|url| self.covers.card_color(url))
            }
            _ => None,
        };
        let motion = self.motion_on();
        let page = &mut self.motion.page;
        let Some(Rgb(r, g, b)) = colour else {
            if page[3].target != 0.0 {
                glide(motion, &mut page[3], 0.0);
            }
            return;
        };
        let want = [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0];
        // From no colour it only fades in.
        let fresh = page[3].value < 0.01 && page[3].target == 0.0;
        for (i, (spring, want)) in page.iter_mut().zip(want).enumerate() {
            if spring.target != want {
                glide(motion && !(fresh && i < 3), spring, want);
            }
        }
    }

    fn set_palette(&mut self, p: [Rgb; 3]) {
        let f = |c: Rgb| [c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0];
        // The very bright ones calmed, so the text on the panels over them
        // still reads. What is drawn in a colour is lifted from it again.
        let f = |c: Rgb| crate::ui::theme::calmed(f(c));
        let target = f(p[0]).into_iter().chain(f(p[1])).chain(f(p[2]));
        let motion = self.motion_on();
        for (s, t) in self.motion.album.iter_mut().chain(self.motion.palette.iter_mut()).zip(target) {
            glide(motion, s, t);
        }
        self.sync_scene();
    }

    /// What the accent follows: your colour or palette, or the album's when
    /// "Use album colours" is on (always in Material, which is all made from
    /// one colour) and a song is playing; otherwise the house rose.
    pub fn accent_source(&self) -> crate::ui::theme::Source {
        self.accent_source_in(self.prefs.look)
    }

    fn accent_source_in(&self, look: Look) -> crate::ui::theme::Source {
        use crate::prefs::ColorSource;
        let f = |c: Rgb| [c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0];
        if self.milk_colours().is_some() {
            return crate::ui::theme::Source { accent: Some(self.scene.album), others: None };
        }
        if let Some([_, second, third, buttons]) = self.prefs.colours() {
            return crate::ui::theme::Source { accent: Some(f(buttons)), others: Some([f(second), f(third)]) };
        }
        let accent = match self.prefs.color_source {
            ColorSource::Custom => Some(f(self.prefs.custom())),
            _ => {
                let follow = self.prefs.album_colors || look == Look::Material;
                (follow && self.player.item.is_some()).then_some(self.scene.album)
            }
        };
        crate::ui::theme::Source { accent, others: None }
    }

    /// What the interface size scales a window by, on top of the display's
    /// own scaling. The Winamp player works out its own pixels: it stays at 1.
    pub fn scale_factor(&self, id: window::Id) -> f32 {
        if self.mini.open && self.window == Some(id) { 1.0 } else { self.interface_scale() }
    }

    /// The same for the main window as the big player, and the pop-out one.
    pub fn interface_scale(&self) -> f32 {
        self.prefs.interface_size.scale()
    }

    /// Where the maximise button is, in the screen's pixels: for the snap
    /// menu Windows shows over it.
    /// None: a Mac's buttons have no such menu.
    pub(crate) fn maximize_button(&self) -> Option<platform::frame::Button> {
        if self.prefs.window_buttons.mac() {
            return None;
        }
        let (b, scale) = (crate::view::MAXIMIZE_BUTTON, self.interface_scale());
        Some(platform::frame::Button { from_right: b.from_right * scale, width: b.width * scale, height: b.height * scale })
    }

    /// The interface size changed from `before`: the windows keep their size
    /// on screen, so they are now more or fewer of their own pixels across.
    pub(crate) fn rescaled(&mut self, before: f32) -> Task<Message> {
        let k = before / self.interface_scale();
        if (k - 1.0).abs() < 1e-4 {
            return Task::none();
        }
        if let Some(g) = &mut self.geometry {
            (g.width, g.height) = (g.width * k, g.height * k);
        }
        let Some(id) = self.window.filter(|_| !self.mini.open) else { return Task::none() };
        self.window_size = Size::new(self.window_size.width * k, self.window_size.height * k);
        self.set_list_heights((self.window_size.height - 100.0).max(300.0));
        platform::frame::set_maximize_button(self.maximize_button());
        // The smallest it may be is counted in its own pixels too.
        self.lyrics_relayout();
        Task::batch([window::set_min_size(id, Some(MIN_SIZE)), self.widget_rescaled()])
    }

    pub fn pulse_on(&self) -> bool {
        self.prefs.pulse && self.prefs.pulse_strength > 0.0 && self.motion_on() && self.prefs.performance.visuals()
    }

    /// Something in the main window shows the music.
    fn shows_music(&self) -> bool {
        if self.mini.open {
            return self.mini.viz_showing();
        }
        let window = self.prefs.visualiser.on() || self.pulse_on() || self.panel_spectrum_showing();
        let opened = match self.panel.tab {
            panel::Tab::Lyrics => false,
            // Without a graphics card there's only a note about that.
            panel::Tab::MilkDrop => self.panel.milk.is_some(),
            _ => true,
        };
        // At the Low performance setting only a visualiser you open does.
        window && self.prefs.performance.visuals() || self.panel.full && opened
    }

    /// What moves by itself in the main window or the pop-out player's, and
    /// how smoothly.
    pub fn pace(&self, pop_out: bool) -> Pace {
        let p = &self.prefs;
        // The gradient flows only while music plays: paused or idle, nothing redraws.
        let drift = p.performance.drift().filter(|_| self.motion_on() && (pop_out || !self.mini.open));
        let lasting = |rate: FrameRate| live::lasting(rate.pictures(p.performance, self.focused), self.screen_rate);
        // Out of sight nothing moves.
        let seen = pop_out || self.visible;
        let playhead = self.playhead();
        // MilkDrop behind the app needs fewer pictures than what else moves with the music.
        let (music, behind) = (self.shows_music(), !pop_out && self.milk_behind());
        let (usual, own) = (lasting(p.frame_rate), self.milk_each().filter(|_| !pop_out));
        let full = !pop_out && self.milk_full();
        let frame = match own {
            Some(own) if full || behind && !music => own,
            Some(own) if behind => own.min(usual),
            _ if behind && !music => usual.max(self.milk_behind_each()),
            _ => usual,
        };
        let auto = if own.is_some() && (full || behind) { p.milk.frame_rate } else { p.frame_rate } == FrameRate::Auto;
        Pace {
            frame,
            eased: auto.then(|| lasting(FrameRate::Thirty)),
            visuals: !pop_out && seen && (music || behind),
            // Another device's audio never reaches the visualisers.
            here: self.music_heard(),
            // Where MilkDrop is behind the app, the gradient isn't seen.
            flow: if drift.is_some() && !behind { p.flow_speed } else { 0.0 },
            drift: drift.unwrap_or_default(),
            playhead: Playhead { playing: playhead.playing && seen, ..playhead },
        }
    }

    pub fn screen_rate(&self) -> Option<f32> {
        self.screen_rate
    }

    /// Asks how many pictures a second the screen shows: again after a move,
    /// and when the window is come back to.
    fn look_at_screen(&mut self) {
        self.screen_rate = platform::screen::refresh_rate(self.hwnd);
    }

    /// The scene and the colours these styles would give the window, for
    /// their picture in Settings: `draw` runs with the theme set to them.
    pub fn in_styles<R>(&self, styles: &Styles, draw: impl FnOnce(Scene) -> R) -> R {
        let look = styles.look;
        crate::ui::theme::set_look(look);
        let shapes = |s: &Styles| {
            crate::ui::theme::set_panel_alpha(s.panel_opacity);
            crate::ui::theme::set_panel_tint(s.panel_tint * 4.0);
            crate::ui::theme::set_corners(s.corners.scale());
        };
        shapes(styles);
        crate::ui::theme::set_accent(self.accent_source_in(look));
        let ground = crate::ui::theme::ground();
        let scene = Scene {
            look,
            background: styles.background,
            viz_style: styles.visualiser_style,
            base: [ground.r, ground.g, ground.b, 1.0],
            hue: hue(look, styles.color_strength),
            ..self.scene
        };
        let drawn = draw(scene);
        crate::ui::theme::set_look(self.prefs.look);
        shapes(&self.prefs.styles());
        crate::ui::theme::set_accent(self.accent_source());
        drawn
    }

    /// Whether the windows are light now. With MilkDrop behind the app they
    /// are dark: its pictures are, and dark words couldn't be read over them.
    pub fn light(&self) -> bool {
        let wanted = match self.prefs.shade {
            Shade::Dark => false,
            Shade::Light => true,
            Shade::System => self.prefs.system_light,
        };
        wanted && !self.milk_behind()
    }

    /// The windows turned light or dark: the colours behind them follow, and
    /// Windows' own material does.
    pub(crate) fn reshade(&mut self) -> Task<Message> {
        self.apply_colors();
        let Some(id) = self.window.filter(|_| self.see_through) else { return Task::none() };
        let (effect, light) = (self.core.settings().window_effect, self.light());
        window::run(id, move |w| platform::vibrancy::apply(w, &effect, light)).discard()
    }

    /// Copies animated values into the scene the shaders read.
    fn sync_scene(&mut self) {
        self.scene.album = [self.motion.album[0].value, self.motion.album[1].value, self.motion.album[2].value];
        let p = &self.motion.palette;
        self.scene.palette = [[p[0].value, p[1].value, p[2].value], [p[3].value, p[4].value, p[5].value]];
        let look = self.prefs.look;
        self.scene.look = look;
        self.scene.background = self.prefs.background;
        self.scene.motion = self.motion_on();
        let light = self.light();
        self.scene.light = light;
        crate::ui::theme::set_light(light);
        crate::ui::theme::set_fresh(self.prefs.design == crate::prefs::Design::New);
        crate::ui::theme::set_look(look);
        crate::ui::theme::set_accent(self.accent_source());
        let base = crate::ui::theme::ground();
        self.scene.base[..3].copy_from_slice(&[base.r, base.g, base.b]);
        self.scene.hue = hue(look, self.prefs.color_strength);
        self.scene.blur_scale = (self.prefs.blur * 2.0).clamp(0.0, 2.0);
        crate::ui::theme::set_panel_alpha(self.prefs.panel_opacity);
        crate::ui::theme::set_panel_tint(self.prefs.panel_tint * 4.0);
        crate::ui::theme::set_corners(self.prefs.corners.scale());
        // The spring fades both places in and out; the shader draws only the one behind.
        self.scene.viz = if self.prefs.visualiser.behind() { self.motion.viz.value.clamp(0.0, 1.0) } else { 0.0 };
        self.scene.viz_style = self.prefs.visualiser_style;
        self.scene.viz_soft = match (self.prefs.viz_custom, self.prefs.viz_soft) {
            // All the way to one side it's just the clear one.
            (true, _) => Some(self.prefs.viz_blur.clamp(0.0, 1.0)).filter(|blur| *blur > 0.02),
            (false, soft) => soft.then_some(1.0),
        };
        if self.prefs.viz_custom {
            self.scene.viz *= self.prefs.viz_seen.clamp(0.0, 2.0);
        }
        self.scene.viz_light = self.prefs.viz_light.clamp(0.0, 2.0);
        live::set_sensitivity(self.prefs.viz_sensitivity.clamp(0.2, 2.0).powf(1.6));
        live::set_eager(self.prefs.wild_sensitivity);
        self.scene.pulse = if self.pulse_on() { self.prefs.pulse_strength.clamp(0.0, 2.0) * crate::ui::theme::if_fresh(0.5, 1.0) } else { 0.0 };
        self.scene.bass_left = self.prefs.visualiser_bass == crate::prefs::BassAt::Left;
        // With motion off they are as calm as they get.
        let moving = self.motion_on();
        crate::gfx::viz::set_options(crate::gfx::viz::Options {
            lively: if moving { self.prefs.liveliness() } else { crate::prefs::Liveliness::CALM },
            beat: moving && self.prefs.viz_beat,
            colours: moving && self.prefs.viz_colours,
            wild: moving && self.prefs.viz_wild,
            sharpen: self.prefs.wild_colours,
            high: if moving && self.prefs.viz_light_high { self.prefs.viz_light_up } else { 0.0 },
            low: if moving && self.prefs.viz_light_bass { self.prefs.viz_light_up } else { 0.0 },
            motion: moving,
        });
        self.scene.blur = self.prefs.performance.blur();
        self.scene.base[3] = if self.see_through { 0.72 } else { 1.0 };
    }

    fn play_list(&self, page: Page, index: usize) -> Task<Message> {
        if let Some(task) = self.browse_play(page, index) {
            // Episodes resume where you left off; demo mode plays locally.
            return task;
        }
        let Some(list) = self.list(page) else { return Task::none() };
        self.play_from(list.items.clone(), index, list.name.clone(), list.uri.clone(), 0)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let _step = crate::slow::Step::of(&message);
        let task = self.handle(message);
        let task = Task::batch([task, self.friends_first_load(), self.sync_updates()]);
        // The taskbar's Play / Pause button follows playback, however it changed
        // (Windows; it does nothing unless the state did change).
        platform::taskbar::set_playing(self.player.playing);
        // However a drag ends (dropped, cancelled, a window closed), the next
        // one starts in the main window unless the pop-out player says so.
        if self.drag.is_none() {
            self.widget.dragging = false;
        }
        self.sync_surfaces();
        let task = Task::batch([task, self.sync_milk(), self.sync_skins()]);
        self.sync_page_colour();
        // Whatever changed the window, the panel or the setting, the sidebar follows.
        match self.sync_sidebar() {
            Some(relayout) => Task::batch([task, relayout]),
            None => task,
        }
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Ext(ext) => return self.external(ext),
            Message::Widget(w) => return self.widget_update(w),
            Message::WindowOpened(id) => {
                self.window = Some(id);
                let (effect, light) = (self.core.settings().window_effect, self.light());
                let platform = window::run(id, move |w| {
                    let see_through = platform::vibrancy::apply(w, &effect, light);
                    let hwnd = hwnd_of(w);
                    (see_through, hwnd)
                })
                .map(|(see_through, hwnd)| Message::PlatformReady { see_through, hwnd });
                // Changes of its scale are reported, the one it starts with isn't.
                let scale = window::scale_factor(id).map(|scale| Message::WindowEvent(window::Event::Rescaled(scale)));
                let platform = Task::batch([platform, scale]);
                // Opened again after closing to the tray: back where it was.
                if self.tray.is_some() {
                    return Task::batch([platform, self.back_in_place(), if std::mem::take(&mut self.reopen_mini) { self.mini_update(Mini::Open) } else { Task::none() }]);
                }
                return platform;
            }
            Message::PlatformReady { see_through, hwnd } => {
                self.see_through = see_through;
                self.hwnd = hwnd;
                self.look_at_screen();
                self.sync_scene();
                // Every main window gets the taskbar's play buttons and the
                // snap menu on its maximise button (Windows).
                platform::taskbar::attach(hwnd, self.player.playing);
                platform::frame::set_maximize_button(self.maximize_button());
                platform::frame::attach(hwnd);
                platform::icon::sharpen(hwnd);
                // Once only: a main window opened again after closing to the
                // tray keeps the tray, media keys and overlay it had.
                if self.tray.is_some() {
                    return Task::none();
                }
                // The tray and the media overlay need the event loop running
                // (and the HWND on Windows), so they start here.
                self.tray = Some(platform::tray::start(self.prefs.logo));
                #[cfg(target_os = "macos")]
                platform::mac::attach(self.core.clone());
                if !media::init(hwnd.map(|h| h as *mut std::ffi::c_void)) {
                    self._keys = platform::hotkeys::register();
                }
                self.update_media();
                self.say_in_menu_bar();
                // Shaders are still being made for the first frames.
                return Task::perform(tokio::time::sleep(Duration::from_secs(20)), |_| Message::Started);
            }
            Message::Started => crate::start::done(),
            Message::WindowEvent(event) => match event {
                // The mini player keeps the big window's place for later.
                window::Event::Moved(p) => {
                    self.look_at_screen();
                    if let Some(id) = self.window.filter(|_| !self.mini.open) {
                        // A window's place is told in its own scaled pixels, and asked for in the screen's.
                        let p = Point::new(p.x * self.interface_scale(), p.y * self.interface_scale());
                        return is_maximized(id).map(move |m| Message::Placed(p, m));
                    }
                }
                window::Event::Resized(size) => {
                    // A zero size is how Windows reports minimising.
                    self.visible = !self.in_tray && !self.covered && size.width > 1.0 && size.height > 1.0;
                    self.window_size = size;
                    // Up to the bottom of the window: lists may run on under the player bar.
                    self.set_list_heights((size.height - 100.0).max(300.0));
                    self.lyrics_relayout();
                    return match self.window.filter(|_| self.visible) {
                        Some(_) if self.mini.open => self.mini_resized(size),
                        Some(id) => is_maximized(id).map(move |m| Message::Sized(size, m)),
                        None => Task::none(),
                    };
                }
                window::Event::Focused => {
                    platform::screen::forget();
                    self.look_at_screen();
                    self.focused = true;
                    self.visible = true;
                    (self.in_tray, self.covered) = (false, false);
                    self.motion.clock.reset();
                }
                window::Event::Unfocused => {
                    self.focused = false;
                    if let Some(id) = self.window {
                        return window::is_minimized(id).map(Message::Minimized);
                    }
                }
                window::Event::CloseRequested => return self.update(Message::Close),
                // Winamp skins dropped from the computer.
                window::Event::FileDropped(path) => return self.skins_dropped(path),
                window::Event::Rescaled(os) => {
                    platform::icon::sharpen(self.hwnd);
                    return self.mini_update(Mini::Rescaled(os));
                }
                _ => {}
            },
            // Snapping, a double click or a shortcut maximise the window without
            // asking: its own place and size are the ones from before.
            Message::Placed(p, maximized) => {
                // Windows parks a minimised window far off the screen.
                if !self.mini.open && (p.x > -6000.0 || p.y > -6000.0) {
                    self.maximized = maximized;
                    if !maximized {
                        let g = self.geometry.get_or_insert(Geometry { x: p.x, y: p.y, width: 1280.0, height: 820.0, maximized: false });
                        g.x = p.x;
                        g.y = p.y;
                    }
                }
            }
            Message::Sized(size, maximized) => {
                if !self.mini.open {
                    self.maximized = maximized;
                    if !maximized {
                        let g = self.geometry.get_or_insert(Geometry { x: 80.0, y: 60.0, width: size.width, height: size.height, maximized: false });
                        g.width = size.width;
                        g.height = size.height;
                    }
                }
            }
            Message::Minimized(m) => {
                // Hidden in the tray isn't minimised, but it isn't on screen either:
                // closing to the tray takes the focus away and asks this.
                if let Some(m) = m {
                    self.visible = !m && !self.in_tray && !self.covered;
                }
            }
            Message::SystemShade(light) => {
                let light = light.unwrap_or(false);
                if light != self.prefs.system_light {
                    self.prefs.system_light = light;
                    self.save_prefs();
                    self.sync_scene();
                    return self.reshade();
                }
            }
            Message::Covered(covered) => {
                if covered != self.covered {
                    self.covered = covered;
                    self.visible = !covered && !self.in_tray;
                    self.motion.clock.reset();
                }
            }
            Message::Drag => {
                // Twice in the time Windows gives a double click (iced's own is
                // too short for many), and the window wasn't dragged in between.
                let at = self.geometry.map(|g| (g.x, g.y));
                let twice = !self.mini.open && self.bar_pressed.take().is_some_and(|(when, before)| when.elapsed() <= Duration::from_millis(500) && before == at);
                if twice {
                    return self.update(Message::ToggleMaximize);
                }
                self.bar_pressed = Some((Instant::now(), at));
                if let Some(id) = self.window {
                    return window::drag(id);
                }
            }
            Message::ResizeFrom(direction) => {
                if let Some(id) = self.window {
                    return window::drag_resize(id, direction);
                }
            }
            Message::Minimize => {
                if let Some(id) = self.window {
                    self.visible = false;
                    return window::minimize(id, true);
                }
            }
            Message::ToggleMaximize => {
                if let Some(id) = self.window {
                    self.maximized = !self.maximized;
                    return window::maximize(id, self.maximized);
                }
            }
            Message::Close => {
                self.save_prefs();
                if self.core.settings().close_to_tray {
                    if let Some(id) = self.window {
                        self.visible = false;
                        self.in_tray = true;
                        if crate::platform::hides_windows() {
                            return window::set_mode(id, window::Mode::Hidden);
                        }
                        // Wayland can't hide a window: close it, keep running
                        // in the tray, and open a new one when it's shown.
                        self.window = None;
                        self.drag = None;
                        self.menu = None;
                        return window::close(id);
                    }
                }
                return self.quit();
            }
            Message::Frame(now) => {
                let dt = self.motion.clock.tick(now);
                let narrow = self.sidebar_narrow();
                for s in self.motion.springs() {
                    s.step(dt);
                }
                let widget = self.widget_frame(dt);
                self.sync_scene();
                let panel = Task::batch([self.panel_frame(), widget]);
                if self.sidebar_narrow() != narrow {
                    // Halfway through the glide the sidebar swaps names for covers.
                    return Task::batch([panel, self.sidebar_relayout(narrow)]);
                }
                return panel;
            }
            Message::Clock => {
                if let Some(task) = self.demo_ended() {
                    return task;
                }
                self.fill_waveform();
                self.update_media();
                self.watch_hearing();
                self.follow_lyrics();
            }
            Message::Milk(m) => return self.milk_update(m),
            Message::Go(page) => return self.go(page, true),
            Message::Back => {
                if let Some(page) = self.back.pop() {
                    self.forward.push(self.page);
                    return self.go(page, false);
                }
            }
            Message::Forward => {
                if let Some(page) = self.forward.pop() {
                    self.back.push(self.page);
                    return self.go(page, false);
                }
            }
            Message::Scrolled(page, viewport) => {
                let y = viewport.absolute_offset().y;
                self.prefs.scroll.insert(page.key(), y);
                if let Some(list) = self.list_mut(page) {
                    list.offset = y;
                    list.height = viewport.bounds().height;
                }
                if page == Page::Settings {
                    return self.settings_scrolled(viewport);
                }
                let more = self.near_the_end(page);
                return Task::batch([self.visible_covers(page), more]);
            }
            Message::ClientId(s) => self.client_id_input = s,
            Message::SaveClientId => {
                if let Err(e) = self.core.set_client_id(&self.client_id_input) {
                    self.toast(e.to_string());
                }
                return self.ask_auth();
            }
            Message::SignIn(kind) => {
                self.busy = Some(IN_BROWSER);
                self.signing_in = Some(kind);
                let core = self.core.clone();
                return Task::perform(
                    async move {
                        core.sign_in(kind, |url| {
                            let _ = open::that_detached(url);
                        })
                        .await
                        .map_err(err)
                    },
                    move |r| Message::SignedIn(kind, r),
                );
            }
            Message::SignedIn(_, Ok(false)) => {}
            Message::SignedIn(kind, result) => {
                self.busy = None;
                self.signing_in = None;
                let signed = result.is_ok();
                if let Err(e) = result {
                    self.toast(e);
                }
                let status = self.ask_auth();
                if kind == Kind::Playback {
                    let mut tasks = vec![status];
                    // Beside Soloist it's only for asking: what Home and an artist's page couldn't get, too.
                    if self.engine.engine == engine::Engine::Soloist {
                        if signed {
                            self.auth.playback = true;
                            tasks.push(self.load_shelves());
                            if matches!(self.page, Page::Artist(_)) {
                                tasks.push(self.update(Message::Browse(browse::Browse::Retry(self.page))));
                            }
                        }
                    } else {
                        tasks.push(self.start_engine());
                    }
                    return Task::batch(tasks);
                }
                return status;
            }
            Message::Auth(status) => {
                let first = !self.auth.web && status.web;
                // With Spotify Soloist as the engine, it starts instead of the built-in player.
                let soloist = self.engine.engine == engine::Engine::Soloist;
                let engine = status.playback && !status.engine_ready && !soloist;
                let ask = self.ask_about_updates(status.web);
                self.auth = status;
                let mut tasks = vec![ask];
                if first {
                    tasks.push(self.load_page(self.page));
                    tasks.push(self.load_playlists());
                    if self.page != Page::Home {
                        // The account comes with Home otherwise.
                        tasks.push(self.ask_me());
                    }
                }
                if engine {
                    tasks.push(self.start_engine());
                }
                if (engine || soloist && self.auth.web) && self.player.item.is_none() {
                    tasks.push(self.show_last_song());
                }
                if soloist && self.auth.web {
                    tasks.push(self.engine_autostart());
                }
                return Task::batch(tasks);
            }
            Message::EngineStarted(result) => {
                self.busy = self.signing_in.map(|_| IN_BROWSER);
                // Home's shelves waited for its connection. Without it they get one of their own.
                self.browse.shelves.may_ask = true;
                let shelves = if self.page == Page::Home { self.load_shelves() } else { Task::none() };
                match result {
                    Ok(state) => {
                        self.auth.engine_ready = true;
                        let old = self.follow_player(state);
                        return Task::batch([shelves, self.after_player_change(&old)]);
                    }
                    Err(e) => self.toast(format!("Playback couldn't start: {e}")),
                }
                return shelves;
            }
            Message::OpenUrl(url) => {
                let _ = open::that_detached(url);
            }
            Message::Me(_) if !self.auth.web => {} // signed out meanwhile
            Message::Me(Ok(me)) => {
                self.user_name = me["display_name"].as_str().map(str::to_string);
                self.me_id = me["id"].as_str().map(str::to_string);
                self.mark_saved_playlists();
                return self.account_from_me(&me);
            }
            Message::Me(Err(e)) => {
                log::warn!("reading the account: {e}");
                return Task::perform(tokio::time::sleep(Duration::from_secs(20)), |_| Message::AskMe);
            }
            Message::AskMe => {
                if self.auth.web && self.me_id.is_none() {
                    return self.ask_me();
                }
            }
            Message::Recent(r) => {
                self.home.loading = false;
                self.home.name = Some("Recently played".into());
                match r {
                    Ok(items) => self.home.items = items,
                    Err(e) => self.home.error = Some(e),
                }
                return self.visible_covers(Page::Home);
            }
            Message::Cover(url, loaded) => self.covers.put(url, loaded),
            Message::AlbumColor(url, loaded) => {
                // One that comes late, for a song that's over, changes nothing.
                let wanted = self.colors_of.as_ref().is_none_or(|(of, _)| *of == url);
                if let (None, Some((_, failed)), true) = (&loaded, &mut self.colors_of, wanted) {
                    // The network may only have hiccuped.
                    if *failed < 3 {
                        *failed += 1;
                        let wait = Duration::from_secs(2 << *failed);
                        return Task::perform(tokio::time::sleep(wait), move |()| Message::ColorsAgain(url.clone()));
                    }
                }
                if let Some(l) = loaded.as_ref().filter(|_| wanted) {
                    // The picked accent leads (it's the readable one); the rest add depth.
                    let first = l.color.unwrap_or(Rgb::ROSE);
                    let mut found = l.colors.clone();
                    match found.first_mut() {
                        Some(c) => *c = first,
                        None => found.push(first),
                    }
                    self.set_cover_colors(found);
                }
                self.covers.put(url, loaded);
            }
            Message::ColorsAgain(url) => {
                if self.colors_of.as_ref().is_some_and(|(of, _)| *of == url) {
                    return self.fetch_cover_colors(url);
                }
            }
            Message::PullEdge(panel, pull) => return self.pull_edge(panel, pull),
            Message::Save(msg) => return self.save_update(msg),
            Message::Transport(action) => {
                if let Some(task) = self.go_on_with_last(action) {
                    return task;
                }
                if self.soloist_away(action) {
                    return self.engine_update(Eng::NotYet);
                }
                // Answer at once; the engine confirms with a state event.
                match action {
                    Transport::Toggle if self.player.item.is_some() => {
                        let pos = self.position_ms();
                        self.player.playing = !self.player.playing;
                        // The button flips now; the bar waits until the player says the
                        // audio has started (demo mode has no player to wait for).
                        self.player.buffering = self.player.playing && !self.demo;
                        self.player.position_ms = pos;
                        self.anchor = Instant::now();
                        if self.motion_on() {
                            self.motion.play_scale.kick(-3.0);
                        }
                    }
                    Transport::Shuffle(on) => self.player.shuffle = on,
                    Transport::Repeat(r) => self.player.repeat = r,
                    _ => {}
                }
                let keep = if self.player.playing { Task::none() } else { self.keep_song() };
                if self.demo {
                    if let Some(task) = self.demo_skip(action) {
                        return task;
                    }
                }
                return Task::batch([keep, self.transport(action)]);
            }
            Message::Done(Ok(())) => {}
            Message::Done(Err(e)) => {
                self.toast(e);
                // The buttons had already changed: back to what really plays.
                return self.resync_player();
            }
            Message::SeekPreview(v) => self.seeking = Some(v),
            Message::SeekCommit(v) => {
                self.seeking = None;
                if let Some(item) = &self.player.item {
                    let ms = (v * item.duration_ms as f32) as u32;
                    self.player.position_ms = ms;
                    self.anchor = Instant::now();
                    self.follow_lyrics();
                    if let Some(task) = self.go_on_with_last(Transport::Seek(ms)) {
                        return task;
                    }
                    return self.transport(Transport::Seek(ms));
                }
            }
            Message::VolumePreview(v) => self.volume_preview = Some(v),
            Message::VolumeCommit(v) => {
                self.volume_preview = None;
                self.player.volume = v as f64;
                return self.transport(Transport::Volume(v as f64));
            }
            Message::ToggleMute => {
                let v = if self.player.volume > 0.001 {
                    self.prefs.volume_before_mute = self.player.volume;
                    0.0
                } else {
                    self.prefs.volume_before_mute.max(0.05)
                };
                self.player.volume = v;
                return self.transport(Transport::Volume(v));
            }
            Message::ToggleLike => {
                let Some(item) = self.player.item.clone() else { return Task::none() };
                let save = !self.liked_now();
                return self.set_liked(vec![item], save, true);
            }
            Message::PlayRow(page, index) => {
                if let Some(list) = self.list_mut(page) {
                    list.selected = Some(index);
                }
                return self.play_list(page, index);
            }
            Message::SelectRow(page, index) => {
                if let Some(list) = self.list_mut(page) {
                    list.selected = Some(index);
                }
            }
            Message::LeaveRow(page, index) => {
                let mut left = false;
                if let Some(list) = self.list_mut(page) {
                    if list.hovered == Some(index) {
                        list.hovered = None;
                        left = true;
                    }
                }
                // Only the row the pointer is on owns the drop place: when the next row's enter
                // came first, this leave changes nothing.
                if left {
                    return self.row_drop_leave(page);
                }
            }
            Message::HoverRow(page, index) => {
                let old = self.list(page).and_then(|l| l.hovered);
                if let Some(list) = self.list_mut(page) {
                    list.hovered = index;
                }
                // While dragging, a playlist row is a place to drop.
                if self.drag.is_some() {
                    return match (index, old) {
                        (Some(i), _) => self.update(Message::Lib(Lib::DropEnter(library::Target::Row(page, i)))),
                        (None, Some(_)) => self.row_drop_leave(page),
                        _ => Task::none(),
                    };
                }
            }
            Message::DragOverRow(page, index, below) => {
                // A drop lands in the gap nearest the pointer: before the row in its upper half,
                // after it in its lower half.
                let target = library::Target::Row(page, index + below as usize);
                let mine = self.list(page).is_some_and(|l| l.hovered == Some(index));
                if mine && self.drag.as_ref().is_some_and(|d| d.local.as_ref() != Some(&target)) {
                    return self.update(Message::Lib(Lib::DropEnter(target)));
                }
            }
            Message::PlayHover(point) => {
                // The play button leans a touch toward the pointer: at most
                // 2 px, without wobble.
                let (x, y) = point.map(|p| ((p.x - 24.0) * 0.1, (p.y - 20.0) * 0.06)).unwrap_or((0.0, 0.0));
                if self.motion_on() {
                    self.motion.play_x.set(x.clamp(-MAGNET_X, MAGNET_X));
                    self.motion.play_y.set(y.clamp(-MAGNET_Y, MAGNET_Y));
                    self.motion.play_scale.set(if point.is_some() { 1.03 } else { 1.0 });
                }
            }
            Message::PlayPress => return self.update(Message::Transport(Transport::Toggle)),
            Message::Set(set) => return self.settings_update(set),
            Message::SearchPill(true) => return self.open_search(),
            Message::SearchPill(false) => self.fold_search(),
            Message::SearchCheck => return op::is_focused(Search::input_id()).map(Message::SearchFocused),
            Message::SearchFocused(focused) => {
                // Clicked away from an empty field: back to the pill.
                let clearing = self.search_cleared.is_some_and(|t| t.elapsed() < Duration::from_millis(500));
                if !focused && self.query_is_empty() && !clearing {
                    self.fold_search();
                }
            }
            Message::SearchClear => {
                self.search_cleared = Some(Instant::now());
                let clear = self.update(Message::Lib(library::Lib::Query(String::new())));
                return Task::batch([clear, self.open_search()]);
            }
            Message::ToggleRemaining => {
                self.prefs.remaining_time = !self.prefs.remaining_time;
                self.save_prefs();
            }
            Message::ToggleSidebar => self.toggle_sidebar(),
            Message::SignOut => {
                let core = self.core.clone();
                self.auth = AuthStatus { client_id: std::mem::take(&mut self.auth.client_id), ..AuthStatus::default() };
                self.edit = None;
                self.menu = None;
                self.drag = None;
                self.home = TrackList::default();
                self.saving = saving::Saving::default();
                self.prefs.pins.clear();
                self.prefs.folders.clear();
                self.prefs.folders_open.clear();
                self.library = Library::new(&self.prefs);
                self.search = Search::default();
                self.collections.clear();
                self.browse = browse::State::default();
                self.me_id = None;
                self.user_name = None;
                self.account = account::Account::default();
                self.last = None;
                self.friends_forget();
                self.jam = jam::Jam::default();
                // The music stops with it.
                self.ctl.devices = controls::DeviceMenu::default();
                self.queue = Snapshot::default();
                let quiet = PlayerState { volume: self.player.volume, ..PlayerState::default() };
                let old = std::mem::replace(&mut self.player, quiet);
                let after = self.after_player_change(&old);
                let out = Task::perform(
                    async move {
                        let _ = core.sign_out().await;
                        core.auth_status().await
                    },
                    Message::Auth,
                );
                return Task::batch([after, self.engine_sign_out(), out]);
            }
            Message::Key(key, mods) => return self.key(key, mods),
            Message::Mouse(button) => match button {
                mouse::Button::Back => return self.update(Message::Back),
                mouse::Button::Forward => return self.update(Message::Forward),
                _ => {}
            },
            Message::CantOpen => self.toast("This can't be opened in Spotidwid."),
            Message::Lib(l) => return self.library_update(l),
            Message::Menu(m) => return self.menu_update(m),
            Message::Ctl(c) => return self.controls_update(c),
            Message::Browse(b) => return self.browse_update(b),
            Message::AddItems(page, items, position) => return self.add_items(page, items, position),
            Message::Panel(p) => return self.panel_update(p),
            Message::Mini(m) => return self.mini_update(m),
            Message::Skins(s) => return self.skins_update(s),
            Message::Engine(e) => return self.engine_update(e),
            Message::Account(a) => return self.account_update(a),
            Message::Friends(f) => return self.friends_update(f),
            Message::Jam(j) => return self.jam_update(j),
            Message::Updates(u) => return self.updates_update(u),
            Message::Shortcuts(open) => self.shortcuts = open,
            Message::DismissToast => {
                if !self.toasts.is_empty() {
                    self.drop_toasts(1);
                }
            }
            Message::Usage => self.usage.look(),
            // Any message does that.
            Message::DrawAgain => {}
        }
        Task::none()
    }

    /// This sign-in can begin: nothing else is going on, or only itself.
    pub fn may_sign_in(&self, kind: Kind) -> bool {
        self.busy.is_none() || self.signing_in == Some(kind)
    }

    fn start_engine(&mut self) -> Task<Message> {
        self.busy = Some("Starting playback…");
        let core = self.core.clone();
        Task::perform(async move { core.engine_start().await.map_err(err) }, Message::EngineStarted)
    }

    fn external(&mut self, ext: Ext) -> Task<Message> {
        match ext {
            Ext::Core(event) => match *event {
                CoreEvent::PlayerState(state) => {
                    // It may have been started by pressing Play.
                    self.auth.engine_ready |= state.ready;
                    self.key_refused &= !state.playing || state.buffering;
                    // Kept aside while another device is shown.
                    let Some(state) = self.local_state(state) else { return Task::none() };
                    let old = self.follow_player(state);
                    if self.prefs.stats {
                        self.stats_look();
                    }
                    return self.after_player_change(&old);
                }
                // The device in use has a queue of its own.
                CoreEvent::Queue(_) if self.ctl.devices.remote.is_some() => {}
                CoreEvent::Queue(snapshot) => {
                    self.queue = snapshot;
                    return self.queue_covers();
                }
                CoreEvent::PlaysOn(device) => {
                    log::info!("plays on {}", device.name);
                    self.ctl.eq.on = Some(device.name);
                    match self.core.keep_equalizer() {
                        Ok(eq) => self.ctl.eq.settings = eq,
                        Err(e) => self.toast(format!("Couldn't save the equalizer: {e}")),
                    }
                }
                CoreEvent::Jam(about) => return self.jam_is(about),
                CoreEvent::JamOver(why) => {
                    self.toast(why);
                    return self.jam_is(None);
                }
                CoreEvent::PlayerError(e) => self.toast(e),
                CoreEvent::KeyRefused => {
                    self.key_refused = true;
                    self.toast("Spotify won't let the built-in player play this.");
                }
                CoreEvent::PausedAfterSong => self.sleep_song_ended(),
                CoreEvent::Waveform { track, peaks } => {
                    if track == self.waveform_track {
                        self.waveform = peaks;
                        self.waveform_full = true;
                    }
                }
                CoreEvent::SoloistQuality(quality) => self.engine.quality = quality,
                CoreEvent::SoloistPlays(run, heard) => {
                    let shown = self.soloist_heard(run, heard);
                    return Task::batch([shown, self.watch_soloists_end()]);
                }
                CoreEvent::SoloistQueue(run, next) => {
                    let shown = self.soloist_queue(run, next);
                    return Task::batch([shown, self.watch_soloists_end()]);
                }
                CoreEvent::Soloist(run, status) => return self.engine_update(Eng::Told(run, status)),
            },
            Ext::Show => {
                if let Some(id) = self.window {
                    self.visible = true;
                    self.in_tray = false;
                    return Task::batch([window::set_mode(id, window::Mode::Windowed), window::minimize(id, false), window::gain_focus(id)]);
                }
                return self.reopen_main();
            }
            Ext::Covered => {
                if let Some(id) = self.window {
                    return window::run(id, platform::screen::covered).map(Message::Covered);
                }
            }
            Ext::Quit => {
                self.save_prefs();
                return self.quit();
            }
            Ext::Toggle => return self.update(Message::Transport(Transport::Toggle)),
            Ext::Play => return self.transport(Transport::Play),
            Ext::Pause => return self.transport(Transport::Pause),
            Ext::Next => return self.update(Message::Transport(Transport::Next)),
            Ext::Previous => return self.update(Message::Transport(Transport::Previous)),
            Ext::SeekBy(ms) => {
                let to = (self.position_ms() as i64 + ms).max(0) as u32;
                return self.transport(Transport::Seek(to));
            }
            Ext::SeekTo(ms) => return self.transport(Transport::Seek(ms as u32)),
            Ext::Volume(v) => return self.update(Message::VolumeCommit(v as f32)),
            Ext::MiniPlayer => return self.mini_update(Mini::Open),
            Ext::PopOut => return self.update(Message::Widget(Wgt::Toggle)),
            // Before anything can play there's only the app itself to show.
            Ext::Bar(_) if self.prefs.menu_bar.click == crate::prefs::BarClick::App || !self.auth.web && !self.demo => return self.external(Ext::Show),
            Ext::Bar(icon) => return self.update(Message::Widget(Wgt::Bar(icon))),
        }
        Task::none()
    }

    /// The keys that drive the player, the same in the main window and the
    /// pop-out player.
    fn player_key(&mut self, key: &Key, mods: Modifiers) -> Option<Task<Message>> {
        let ctrl = mods.command();
        let message = match key.as_ref() {
            Key::Named(Named::ArrowRight) if ctrl => Message::Transport(Transport::Next),
            Key::Named(Named::ArrowLeft) if ctrl => Message::Transport(Transport::Previous),
            Key::Named(Named::ArrowRight) if mods.shift() => return Some(self.external(Ext::SeekBy(10_000))),
            Key::Named(Named::ArrowLeft) if mods.shift() => return Some(self.external(Ext::SeekBy(-10_000))),
            Key::Named(Named::ArrowUp) if ctrl => Message::VolumeCommit((self.player.volume + 0.05).min(1.0) as f32),
            Key::Named(Named::ArrowDown) if ctrl => Message::VolumeCommit((self.player.volume - 0.05).max(0.0) as f32),
            // Alt Shift B saves the song playing, as in Spotify.
            Key::Character(c) if mods.alt() && mods.shift() && c.eq_ignore_ascii_case("b") => Message::ToggleLike,
            Key::Character("s") if ctrl => Message::Transport(Transport::Shuffle(!self.player.shuffle)),
            Key::Character("r") if ctrl => Message::Transport(Transport::Repeat(controls::next_repeat(self.player.repeat))),
            Key::Character("m" | "M") if ctrl && mods.shift() => Message::ToggleMute,
            _ => return None,
        };
        Some(self.update(message))
    }

    /// The keyboard shortcuts.
    fn key(&mut self, key: Key, mods: Modifiers) -> Task<Message> {
        let ctrl = mods.command();
        if self.mini.open {
            if let Some(task) = self.mini_key(&key, mods) {
                return task;
            }
        }
        if let Some(task) = self.player_key(&key, mods) {
            return task;
        }
        match key.as_ref() {
            Key::Named(Named::Space) if !ctrl => return self.update(Message::Transport(Transport::Toggle)),
            Key::Named(Named::ArrowLeft) if mods.alt() => return self.update(Message::Back),
            Key::Named(Named::ArrowRight) if mods.alt() => return self.update(Message::Forward),
            Key::Named(Named::ArrowDown | Named::ArrowUp) => {
                let down = matches!(key.as_ref(), Key::Named(Named::ArrowDown));
                let page = self.page;
                if let Some(list) = self.list_mut(page) {
                    if list.items.is_empty() {
                        return Task::none();
                    }
                    let last = list.items.len() - 1;
                    let next = match (list.selected, down) {
                        (None, _) => 0,
                        (Some(i), true) => (i + 1).min(last),
                        (Some(i), false) => i.saturating_sub(1),
                    };
                    list.selected = Some(next);
                    // Keep the selection on screen.
                    let row = list.row();
                    let top = list.top + next as f32 * row;
                    let view_top = list.offset;
                    let view_bottom = list.offset + list.height - row * 2.0;
                    if top < view_top || top > view_bottom {
                        let y = if top < view_top { top } else { top - list.height + row * 3.0 };
                        return op::scroll_to(page.scroll_id(), AbsoluteOffset { x: 0.0, y: y.max(0.0) });
                    }
                }
            }
            Key::Named(Named::Enter) => {
                let page = self.page;
                if let Some(i) = self.list(page).and_then(|l| l.selected) {
                    return self.play_list(page, i);
                }
            }
            Key::Named(Named::Escape) => {
                if self.drag.take().is_some()
                    || self.saving.picker.take().is_some()
                    || self.menu.take().is_some()
                    || self.account.menu.take().is_some()
                    || self.edit.take().is_some()
                    || std::mem::take(&mut self.shortcuts)
                    || self.close_popover()
                {
                    return Task::none();
                }
                if self.panel.full {
                    return self.update(Message::Panel(Pnl::Full(false)));
                }
                self.drop_toasts(usize::MAX);
            }
            Key::Character(c) if ctrl => match c {
                "m" | "M" => return self.mini_update(Mini::Toggle),
                "l" | "L" if mods.shift() => return self.update(Message::Panel(Pnl::Toggle(crate::prefs::Panel::Lyrics))),
                "q" | "Q" if mods.shift() => return self.update(Message::Panel(Pnl::Toggle(crate::prefs::Panel::Queue))),
                "f" | "F" if mods.shift() => return self.update(Message::Panel(Pnl::Full(!self.panel.full))),
                "p" | "P" if mods.shift() => return self.update(Message::Widget(Wgt::Toggle)),
                "k" | "l" => return Task::batch([self.update(Message::Go(Page::Search)), self.open_search()]),
                "," => return self.update(Message::Go(Page::Settings)),
                "b" | "B" if !mods.shift() => self.toggle_sidebar(),
                "/" => self.shortcuts = !self.shortcuts,
                _ => {}
            },
            Key::Character("?") => self.shortcuts = !self.shortcuts,
            _ => {}
        }
        Task::none()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            // The main window's events. The pop-out player's go to its own handler.
            window::events().with(self.window).filter_map(|(main, (id, e))| (Some(id) == main).then_some(Message::WindowEvent(e))),
            event::listen_with(|event, status, window| match (event, status) {
                (Event::Keyboard(keyboard::Event::KeyPressed { key, modified_key, modifiers, .. }), event::Status::Ignored) => {
                    // "?" is Shift / on some layouts and another key on others: go by what it types.
                    let key = if modified_key.as_ref() == Key::Character("?") { modified_key } else { key };
                    Some((window, Message::Key(key, modifiers)))
                }
                (Event::Mouse(mouse::Event::ButtonPressed(b @ (mouse::Button::Back | mouse::Button::Forward))), _) => Some((window, Message::Mouse(b))),
                _ => None,
            })
            // Keys pressed in the pop-out player drive it, never the main window.
            .with(self.widget.id)
            .filter_map(|(widget, (window, message))| match message {
                Message::Key(key, mods) if Some(window) == widget => Some(Message::Widget(Wgt::Key(key, mods))),
                Message::Mouse(_) if Some(window) == widget => None,
                message => Some(message),
            }),
        ];
        if self.drag.is_some() {
            // Follow the pointer only while something is being dragged, in the window it started in.
            let from = if self.widget.dragging { self.widget.id } else { self.window };
            subs.push(
                event::listen_with(|event, _, window| match event {
                    // A finger that picked a song up (a long hold) moves it the same way.
                    Event::Mouse(mouse::Event::CursorMoved { position }) | Event::Touch(touch::Event::FingerMoved { position, .. }) => Some((window, Message::Lib(Lib::DragMove(position)))),
                    Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) | Event::Touch(touch::Event::FingerLifted { .. }) => Some((window, Message::Lib(Lib::DragEnd))),
                    // The system took the touch over (a palm, a gesture of its own).
                    Event::Touch(touch::Event::FingerLost { .. }) => Some((window, Message::Lib(Lib::DragCancel))),
                    _ => None,
                })
                .with(from)
                .filter_map(|(from, (window, message))| (Some(window) == from).then_some(message)),
            );
        }
        if self.search_open {
            // Folds the pill when you click away from an empty field or press Escape.
            subs.push(
                event::listen_with(|event, _, window| match event {
                    Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                    | Event::Touch(touch::Event::FingerPressed { .. })
                    | Event::Keyboard(keyboard::Event::KeyPressed { key: Key::Named(Named::Escape), .. }) => Some((window, Message::SearchCheck)),
                    _ => None,
                })
                .with(self.window)
                .filter_map(|(main, (window, message))| (Some(window) == main).then_some(message)),
            );
        }
        subs.push(Subscription::run(crate::gfx::programs::ready).map(|()| Message::DrawAgain));
        if self.prefs.shade == Shade::System {
            subs.push(platform::shade::changes().map(Message::SystemShade));
        }
        subs.extend(self.widget_subscription());
        subs.extend(self.engine_subscription());
        if self.ctl.devices.remote.is_some() && !self.soloist_plays() && !self.demo {
            // Ask the device in use what it plays; less often while hidden or paused.
            let every = if self.on_screen() && self.player.playing { controls::REMOTE_POLL } else { controls::REMOTE_POLL * 5 };
            subs.push(time::every(every).map(|_| Message::Ctl(Ctl::Poll)));
        }
        if !self.on_screen() {
            // Minimised or hidden, and no pop-out player: no animation, no visualiser, no clock.
            return Subscription::batch(subs);
        }
        // The mini player shows none of the big window's animation, only its own;
        // the pop-out player's springs and lyrics move either way.
        let mini = self.mini.open;
        subs.extend(self.mini_subscription());
        subs.extend(self.stats_subscription());
        if (!mini && self.motion.moving()) || self.lyrics_waiting() || self.widget.moving() {
            subs.push(window::frames().map(Message::Frame));
        }
        if !self.toasts.is_empty() {
            subs.push(time::every(Duration::from_secs(6)).with(self.toasts_gone).map(|_| Message::DismissToast));
        }
        // Friend activity refreshes only while its panel is on screen.
        subs.extend(self.friends_subscription());
        if self.page == Page::Settings && self.settings.tab == settings::Tab::App && !mini {
            // A first look at once, to compare the next one with.
            subs.push(Subscription::run(|| {
                futures::stream::unfold(Duration::ZERO, |wait| async move {
                    tokio::time::sleep(wait).await;
                    Some((Message::Usage, Usage::EVERY))
                })
            }));
        }
        Subscription::batch(subs)
    }

}

/// Sends a spring to `target`, or puts it there at once with motion off.
fn glide(motion: bool, spring: &mut Spring, target: f32) {
    if motion {
        spring.set(target);
    } else {
        spring.snap(target);
    }
}

/// The smallest the main window gets, in its own pixels.
pub const MIN_SIZE: Size = Size::new(760.0, 520.0);

pub fn window_settings(prefs: &Prefs) -> window::Settings {
    let g = prefs.window;
    // Sizes are in the window's own pixels; its place and smallest size at
    // the start are in the screen's.
    let scale = prefs.interface_size.scale();
    // Not where a screen was that has been unplugged since.
    let place = g.filter(|g| platform::on_a_screen(g.x, g.y, g.width * scale));
    #[allow(unused_mut)]
    let mut settings = window::Settings {
        size: g.map(|g| Size::new(g.width, g.height)).unwrap_or(Size::new(1280.0, 820.0)),
        position: place.map(|g| window::Position::Specific(Point::new(g.x, g.y))).unwrap_or(window::Position::Centered),
        maximized: g.map(|g| g.maximized).unwrap_or(false),
        min_size: Some(Size::new(MIN_SIZE.width * scale, MIN_SIZE.height * scale)),
        decorations: false,
        transparent: true,
        exit_on_close_request: false,
        icon: platform::icon::picture(),
        ..window::Settings::default()
    };
    // Windows 11 rounds a window without a title bar only when asked to.
    #[cfg(target_os = "windows")]
    {
        settings.platform_specific.corner_preference = window::settings::platform::CornerPreference::Round;
        if prefs.corners == crate::prefs::Corners::Square {
            settings.platform_specific.corner_preference = window::settings::platform::CornerPreference::DoNotRound;
        }
    }
    settings
}

pub fn nav_index(page: Page) -> f32 {
    match page {
        Page::Home => 0.0,
        Page::Search => 1.0,
        Page::Library => 2.0,
        Page::Settings => 3.0,
        // Liked Songs, playlist and album pages are marked in the sidebar's playlist list.
        Page::Liked | Page::Playlist(_) | Page::Album(_) | Page::Artist(_) | Page::Show(_) => 99.0,
        // Your Episodes and top music have no sidebar entry: nothing is marked.
        Page::Episodes | Page::Top => 99.0,
    }
}

/// Whether a window is maximised. On a Mac, iced's own question gives a window
/// without a frame another style for a moment, which counts as a new size: asked
/// at each new size, it would never end.
fn is_maximized(id: window::Id) -> Task<bool> {
    #[cfg(target_os = "macos")]
    return window::run(id, platform::screen::filled_by);
    #[cfg(not(target_os = "macos"))]
    window::is_maximized(id)
}

#[allow(unused_variables)]
fn hwnd_of(w: &dyn window::Window) -> Option<usize> {
    #[cfg(windows)]
    {
        use raw_window_handle::RawWindowHandle;
        if let Ok(handle) = w.window_handle() {
            if let RawWindowHandle::Win32(h) = handle.as_raw() {
                return Some(h.hwnd.get() as usize);
            }
        }
    }
    None
}

/// How strongly the backdrop colours the window. The flat looks are
/// quieter: their panels let the colours through unblurred.
fn hue(look: Look, strength: f32) -> f32 {
    strength.clamp(0.0, 1.0) * if look.floats() { 1.0 } else { 0.8 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::InterfaceSize;

    #[test]
    fn a_larger_interface_keeps_room_for_itself() {
        let saved = Geometry { x: 40.0, y: 30.0, width: 1000.0, height: 700.0, maximized: false };
        let standard = window_settings(&Prefs { window: Some(saved), ..Prefs::default() });
        assert_eq!((standard.size, standard.min_size), (Size::new(1000.0, 700.0), Some(MIN_SIZE)));
        // The saved size is in the window's own pixels, whatever their size; the
        // smallest it may be is given in the screen's, so it grows with them.
        let larger = window_settings(&Prefs { window: Some(saved), interface_size: InterfaceSize::Larger, ..Prefs::default() });
        assert_eq!(larger.size, Size::new(1000.0, 700.0));
        assert_eq!(larger.min_size, Some(Size::new(950.0, 650.0)));
    }
}
