//! The Winamp-style mini player (Ctrl M, or the tray's "Mini player").
//!
//! One window, two modes. In mini mode the window becomes exactly the classic
//! player's size (275×116, with the 275×116 playlist under it) times a whole
//! number of the screen's pixels, so every skin pixel stays crisp: 1×, 2× or
//! 3×, times the system's scale (125 %, 150 %...) rounded to a whole number.
//! It stays on top and can't be resized, and leaving puts the window back as
//! it was. A `.wsz` skin draws it from its sprite sheets; without one it
//! wears Spotidwid's own built-in look. On Windows 11 its corners are
//! square, so the system's rounding doesn't cut into the skin.
//!
//! Redraws: the marquee ticks only while the title scrolls, music plays and
//! the window is visible. The visualiser runs only while it's showing and
//! music plays (see `App::pace`). Paused, nothing redraws.
use super::controls::next_repeat;
use super::{App, Message, Pnl, MIN_SIZE};
use crate::prefs::Geometry;
use crate::skin::Skin;
use iced::keyboard::{key::Named, Key, Modifiers};
use iced::widget::operation::{self as op, AbsoluteOffset};
use iced::widget::scrollable::Viewport;
use iced::{time, window, Point, Size, Subscription, Task};
use spotidwid_core::queue::{Item, List};
use spotidwid_core::Transport;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(windows)]
mod corners;

/// The classic main window, its window-shade strip and the playlist, in skin pixels.
pub const W: f32 = 275.0;
pub const H: f32 = 116.0;
pub const SHADE_H: f32 = 14.0;
pub const PL_H: f32 = 116.0;
/// Playlist rows, its heading and the list's padding, in skin pixels.
pub const PL_ROW: f32 = 11.0;
pub const PL_HEAD: f32 = 12.0;
pub const PL_PAD: f32 = 1.0;
/// A skin's own playlist (pledit.bmp): rows of 13 px from y = 23, as many
/// whole ones as fit (4 at the classic size), as in Winamp.
pub const SKIN_ROW: f32 = 13.0;
pub const SKIN_ROWS_TOP: f32 = 23.0;
pub const SKIN_ROWS: usize = 4;
/// The right-click menu, in skin pixels.
pub const MENU_W: f32 = 152.0;
pub const MENU_ROW: f32 = 14.0;
pub const MENU_SEP: f32 = 5.0;
pub const MENU_H: f32 = MENU_ROW * 7.0 + MENU_SEP * 2.0 + 4.0;
// The main window is 116 px tall: only window shade needs more room.
const _: () = assert!(MENU_H <= H);
/// The marquee's width, and how far it moves at a time: a letter of a skin's.
pub const MARQUEE_W: i32 = 154;
const MARQUEE_STEP: i32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VizMode {
    #[default]
    Spectrum,
    Scope,
    Off,
}

/// Which half the keyboard talks to: the one clicked last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Part {
    #[default]
    Main,
    Playlist,
}

/// The main window's controls (and a skin's playlist's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    /// The little button top left, and a skin's "O": the menu.
    Options,
    Menu,
    /// A skin's "A": always on top.
    OnTop,
    /// A skin's "I": what's playing.
    Info,
    /// A skin's "D": double size.
    Double,
    /// A skin's playlist: window shade and close.
    PlShade,
    PlClose,
    Minimize,
    Shade,
    Close,
    Prev,
    Play,
    Pause,
    Stop,
    Next,
    Eject,
    Shuffle,
    Repeat,
    Playlist,
    /// Elapsed or remaining time.
    Time,
    /// Spectrum, oscilloscope or off.
    Visualiser,
}

#[derive(Debug, Clone)]
pub enum Mini {
    /// Ctrl M, the close button and "Back to Spotidwid".
    Toggle,
    /// The tray's "Mini player": show the window in mini mode.
    Open,
    Click(Control),
    /// The position bar was let go here (0..1).
    Seek(f32),
    /// The volume slider moved (`false`: while dragging) or was let go.
    Volume(f32, bool),
    VolumeBy(f32),
    Focus(Part),
    /// A playlist row was clicked, or double-clicked to play it.
    Select(usize),
    Jump(usize),
    PlaylistScrolled(Viewport),
    /// The right-click menu at a point, or closed.
    Menu(Option<Point>),
    Scale(u8),
    LoadSkin,
    SkinPicked(Vec<PathBuf>),
    /// Puts on a skin of the library's.
    Pick(String),
    /// Built-in, then the library's one after another.
    NextSkin,
    SkinLoaded(String, Result<Arc<Skin>, String>),
    /// Back to the built-in look.
    BuiltIn,
    /// The marquee moves on.
    Tick,
    /// The system's scale for the window (125 % is 1.25).
    Rescaled(f32),
    /// The window is dragged from the main window or the playlist, which
    /// takes the keyboard (and a skin's lit title bar).
    Drag(Part),
    /// A skin's playlist scrolled by whole rows, or to a place (0..1).
    Scroll(i32),
    ScrollTo(f32),
}

impl From<Mini> for Message {
    fn from(m: Mini) -> Self {
        Message::Mini(m)
    }
}

/// The window as it was before mini mode.
#[derive(Debug, Clone, Copy)]
struct Saved {
    geometry: Option<Geometry>,
    maximized: bool,
    size: Size,
}

#[derive(Default)]
pub struct MiniState {
    pub open: bool,
    pub skin: Option<Arc<Skin>>,
    pub shaded: bool,
    pub playlist: bool,
    pub remaining: bool,
    /// Stopped with the stop button: no time shown until it plays again.
    pub stopped: bool,
    pub viz: VizMode,
    pub focus: Part,
    pub selected: Option<usize>,
    /// The marquee's title (a hash) and how far it has scrolled, in skin pixels.
    pub marquee: (u64, i32),
    pub menu: Option<Point>,
    /// The playlist's scroll offset and visible height, in window pixels.
    pub pl_offset: f32,
    pub pl_height: f32,
    /// A skin's playlist: the first row shown, and window shade.
    pub pl_top: usize,
    pub pl_shaded: bool,
    /// On top of other windows (a skin's "A" turns it off).
    pub on_top: bool,
    /// The system's scale, kept between visits (0 until it's known).
    os_scale: f32,
    saved: Option<Saved>,
    /// The size last asked of the window.
    applied: Option<Size>,
    /// How often it was asked again because the window had another one, and when last.
    refits: (u8, Option<Instant>),
    volume_sent: Option<Instant>,
    /// The skin file being read.
    loading: Option<String>,
    /// Where `skin` came from.
    skin_path: Option<String>,
}

impl MiniState {
    fn fresh() -> Self {
        Self { open: true, playlist: true, on_top: true, ..Self::default() }
    }

    /// The system's scale (1 until it's known).
    pub fn os_scale(&self) -> f32 {
        if self.os_scale > 0.0 { self.os_scale } else { 1.0 }
    }

    /// The visualiser is on screen.
    pub fn viz_showing(&self) -> bool {
        self.open && !self.shaded && self.viz != VizMode::Off
    }
}

/// A playlist row: the song and where it sits in the queue.
pub struct Row<'a> {
    pub item: &'a Item,
    pub list: List,
    pub index: usize,
}

/// "1:02:03" or "4:05".
pub fn fmt(ms: u64) -> String {
    let s = ms / 1000;
    let (h, m, sec) = (s / 3600, s % 3600 / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m}:{sec:02}")
    }
}

/// The artists, or the show for a podcast episode.
pub fn artists(item: &Item) -> String {
    if item.artists.is_empty() {
        item.show.as_ref().map(|s| s.name.clone()).unwrap_or_default()
    } else {
        item.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
    }
}

/// "Artist - Song", as the playlist shows it.
pub fn row_text(item: &Item) -> String {
    let a = artists(item);
    if a.is_empty() {
        item.name.clone()
    } else {
        format!("{a} - {}", item.name)
    }
}

/// Text that follows the title: the marquee loops with this gap.
pub const MARQUEE_GAP: &str = "  ***  ";

/// The zoom for a size (1×, 2× or 3×) at the system's scale: whole screen
/// pixels per skin pixel (the nearest, so 2× at 125 % is 3), and what that is
/// in the window's logical pixels. A window `n` skin pixels wide is then
/// exactly `n` × zoom screen pixels wide: nothing is cut off or blurred.
pub fn zoom(scale: u8, os: f32) -> (u32, f32) {
    let os = if os.is_finite() && os > 0.0 { os } else { 1.0 };
    let device = (scale.clamp(1, 3) as f32 * os).round().max(1.0) as u32;
    (device, device as f32 / os)
}

impl App {
    /// Logical pixels per skin pixel (see `zoom`).
    pub fn mini_scale(&self) -> f32 {
        zoom(self.prefs.mini_scale, self.mini.os_scale).1
    }

    /// The skin has its own playlist (pledit.bmp).
    pub fn mini_skinned_playlist(&self) -> bool {
        self.mini.skin.as_ref().is_some_and(|s| s.sprite("pledit").is_some())
    }

    /// Rows in the playlist: the song playing, then what's next.
    pub fn mini_display_rows(&self) -> usize {
        usize::from(self.mini_current().is_some()) + self.mini_rows_len()
    }

    /// How far a skin's playlist can scroll, in rows.
    pub fn mini_max_top(&self) -> usize {
        self.mini_display_rows().saturating_sub(SKIN_ROWS)
    }

    /// Whether the title has to scroll.
    pub fn mini_scrolls(&self, title: &str) -> bool {
        let skin = self.mini.skin.as_deref();
        title_scrolls(crate::view::mini_text_width(title, skin), skin.is_some_and(|s| s.letters.is_some()))
    }

    /// The marquee's text: "Artist - Song (3:45)", or "Spotidwid".
    pub fn mini_title(&self) -> String {
        match &self.player.item {
            Some(item) => format!("{} - {} ({})", artists(item), item.name, fmt(item.duration_ms as u64)),
            None => "Spotidwid".into(),
        }
    }

    /// Stopped with the stop button, and still at the start.
    pub fn mini_stopped(&self) -> bool {
        self.mini.stopped && !self.player.playing && self.position_ms() == 0
    }

    /// Next in queue, then the rest of the list.
    pub fn mini_rows(&self) -> Vec<Row<'_>> {
        let q = &self.queue;
        let queue = q.queue.iter().enumerate().map(|(index, item)| Row { item, list: List::Queue, index });
        let rest = q.upcoming.iter().enumerate().map(|(index, item)| Row { item, list: List::Context, index });
        queue.chain(rest).collect()
    }

    pub fn mini_rows_len(&self) -> usize {
        self.queue.queue.len() + self.queue.upcoming.len()
    }

    /// The song playing, at the top of the playlist.
    pub fn mini_current(&self) -> Option<&Item> {
        self.queue.current.as_ref().or(self.player.item.as_ref())
    }

    /// The window's size in mini mode, in logical pixels.
    pub fn mini_size(&self) -> Size {
        let s = self.mini_scale();
        let m = &self.mini;
        let main = if m.shaded { SHADE_H } else { H };
        let playlist = match (m.playlist, m.pl_shaded && self.mini_skinned_playlist()) {
            (false, _) => 0.0,
            (true, true) => SHADE_H,
            (true, false) => PL_H,
        };
        let mut height = (main + playlist) * s;
        if m.menu.is_some() {
            // A short window (shaded, no playlist) grows while the menu is open.
            height = height.max(MENU_H * s);
        }
        Size::new(W * s, height)
    }

    pub fn mini_update(&mut self, message: Mini) -> Task<Message> {
        let task = match message {
            Mini::Toggle => {
                if self.mini.open {
                    self.mini_exit()
                } else {
                    self.mini_enter()
                }
            }
            Mini::Open => {
                let show = match self.window {
                    Some(id) => {
                        self.visible = true;
                        self.in_tray = false;
                        Task::batch([window::set_mode(id, window::Mode::Windowed), window::minimize(id, false), window::gain_focus(id)])
                    }
                    // Closed to the tray where windows can't hide: a new
                    // window, which turns into the mini player once it's up.
                    None => {
                        let open = self.reopen_main();
                        self.reopen_mini = true;
                        return open;
                    }
                };
                show.chain(self.mini_enter())
            }
            Mini::Click(control) => self.mini_click(control),
            Mini::Seek(f) => self.update(Message::SeekCommit(f.clamp(0.0, 1.0))),
            Mini::Volume(v, done) => {
                let v = v.clamp(0.0, 1.0);
                // While dragging, the volume follows at most every 50 ms.
                let due = self.mini.volume_sent.is_none_or(|t| t.elapsed() >= Duration::from_millis(50));
                if done || due {
                    self.mini.volume_sent = (!done).then(Instant::now);
                    self.update(Message::VolumeCommit(v))
                } else {
                    Task::none()
                }
            }
            Mini::VolumeBy(d) => {
                let v = (self.player.volume as f32 + d).clamp(0.0, 1.0);
                self.update(Message::VolumeCommit(v))
            }
            Mini::Focus(part) => {
                self.mini.focus = part;
                Task::none()
            }
            Mini::Select(i) => {
                self.mini.selected = Some(i);
                self.mini.focus = Part::Playlist;
                Task::none()
            }
            Mini::Jump(i) => self.mini_jump(i),
            Mini::PlaylistScrolled(v) => {
                self.mini.pl_offset = v.absolute_offset().y;
                self.mini.pl_height = v.bounds().height;
                Task::none()
            }
            Mini::Menu(at) => {
                self.mini.menu = at;
                Task::none()
            }
            Mini::Scale(n) => {
                self.mini.menu = None;
                self.prefs.mini_scale = n.clamp(1, 3);
                self.save_prefs();
                Task::none()
            }
            Mini::LoadSkin => {
                self.mini.menu = None;
                let pick = Task::perform(
                    async {
                        let files = rfd::AsyncFileDialog::new().set_title("Choose Winamp skins").add_filter("Winamp skins", &["wsz", "zip"]).pick_files().await;
                        files.unwrap_or_default().iter().map(|file| file.path().to_path_buf()).collect()
                    },
                    |files| Message::Mini(Mini::SkinPicked(files)),
                );
                // The dialog mustn't open under the mini player.
                self.mini_level(window::Level::Normal).chain(pick)
            }
            Mini::SkinPicked(files) => {
                let import = self.skins_import(files);
                Task::batch([self.mini_level(self.mini_top_level()), import])
            }
            Mini::Pick(path) => {
                self.mini.menu = None;
                self.mini_load(path)
            }
            Mini::NextSkin => {
                self.mini.menu = None;
                // From the one being read, so that pressing on goes on.
                let now = self.mini.loading.as_deref().or(self.prefs.mini_skin.as_deref());
                match super::skins::after(&self.skins.list, now).map(str::to_string) {
                    Some(path) => self.mini_load(path),
                    None if now.is_some() => self.mini_update(Mini::BuiltIn),
                    None => {
                        self.toast("No skins added yet. Right-click and choose Add skins.");
                        Task::none()
                    }
                }
            }
            Mini::SkinLoaded(path, result) => {
                if self.mini.loading.as_deref() != Some(path.as_str()) {
                    return Task::none();
                }
                self.mini.loading = None;
                match result {
                    Ok(skin) => {
                        if self.mini.open {
                            self.mini.skin = Some(skin);
                            self.mini.skin_path = Some(path.clone());
                        }
                        if self.prefs.mini_skin.as_deref() != Some(path.as_str()) {
                            self.prefs.mini_skin = Some(path);
                            self.save_prefs();
                        }
                    }
                    Err(e) => self.toast(format!("That skin couldn't be loaded: {e}")),
                }
                Task::none()
            }
            Mini::BuiltIn => {
                self.mini.menu = None;
                self.mini.loading = None;
                self.mini.skin = None;
                self.mini.skin_path = None;
                if self.prefs.mini_skin.take().is_some() {
                    self.save_prefs();
                }
                Task::none()
            }
            Mini::Drag(part) => {
                self.mini.focus = part;
                self.update(Message::Drag)
            }
            Mini::Rescaled(os) => {
                if os.is_finite() && os > 0.0 {
                    self.mini.os_scale = os;
                }
                self.covers_rescaled()
            }
            Mini::Scroll(by) => {
                self.mini.pl_top = (self.mini.pl_top as i64 + by as i64).clamp(0, self.mini_max_top() as i64) as usize;
                Task::none()
            }
            Mini::ScrollTo(f) => {
                self.mini.pl_top = (f.clamp(0.0, 1.0) * self.mini_max_top() as f32).round() as usize;
                Task::none()
            }
            Mini::Tick => {
                let title = self.mini_title();
                let key = crate::view::key_of(&title);
                let m = &mut self.mini.marquee;
                *m = if m.0 == key { (key, m.1 + MARQUEE_STEP) } else { (key, 0) };
                Task::none()
            }
        };
        Task::batch([task, self.mini_fit()])
    }

    fn mini_enter(&mut self) -> Task<Message> {
        let Some(id) = self.window else { return Task::none() };
        if self.mini.open {
            return Task::none();
        }
        let saved = Saved { geometry: self.geometry, maximized: self.maximized, size: self.window_size };
        let skin = (self.mini.skin.take(), self.mini.skin_path.take());
        self.mini = MiniState { saved: Some(saved), skin: skin.0, skin_path: skin.1, os_scale: self.mini.os_scale, ..MiniState::fresh() };
        // Overlays of the big window don't come along.
        self.menu = None;
        self.drag = None;
        self.shortcuts = false;
        let size = self.mini_size();
        self.mini.applied = Some(size);
        let unmaximize = if self.maximized { window::maximize(id, false) } else { Task::none() };
        // Off a side of the screen it was snapped to, and from now on Windows
        // neither maximises nor snaps it.
        crate::platform::frame::set_fixed(true);
        let window = unmaximize
            .chain(window::set_min_size(id, None))
            .chain(window::set_resizable(id, false))
            .chain(window::resize(id, size))
            .chain(window::set_level(id, window::Level::AlwaysOnTop))
            .chain(square_corners(id, true));
        // The size above assumed the scale of the last visit; this one fixes it if that changed.
        let os = window::scale_factor(id).map(|os| Message::Mini(Mini::Rescaled(os)));
        let skin = match self.prefs.mini_skin.clone() {
            Some(path) if self.mini.skin_path.as_deref() != Some(path.as_str()) => {
                self.mini.skin = None;
                self.mini.skin_path = None;
                self.mini_load(path)
            }
            Some(_) => Task::none(),
            None => {
                self.mini.skin = None;
                self.mini.skin_path = None;
                Task::none()
            }
        };
        Task::batch([window, os, skin])
    }

    fn mini_exit(&mut self) -> Task<Message> {
        if !self.mini.open {
            return Task::none();
        }
        let saved = self.mini.saved.take();
        // The skin's pictures aren't needed in the big window.
        self.mini = MiniState { os_scale: self.mini.os_scale, ..MiniState::default() };
        let Some(id) = self.window else { return Task::none() };
        let geometry = saved.and_then(|s| s.geometry);
        let size = geometry.map(|g| Size::new(g.width, g.height)).or(saved.map(|s| s.size)).unwrap_or(Size::new(1280.0, 820.0));
        crate::platform::frame::set_fixed(false);
        // Some systems keep the fixed size as the largest one: clear it.
        let mut task = window::set_level(id, window::Level::Normal)
            .chain(window::set_resizable(id, true))
            .chain(window::set_max_size(id, None))
            .chain(window::resize(id, size))
            .chain(window::set_min_size(id, Some(MIN_SIZE)))
            .chain(square_corners(id, self.prefs.corners == crate::prefs::Corners::Square));
        if let Some(g) = geometry {
            task = task.chain(window::move_to(id, Point::new(g.x, g.y)));
        }
        if saved.is_some_and(|s| s.maximized) {
            task = task.chain(window::maximize(id, true));
        }
        Task::batch([task, self.back_in_place()])
    }

    /// The mini player's window level (on top of other windows, but under dialogs).
    fn mini_level(&self, level: window::Level) -> Task<Message> {
        match self.window {
            Some(id) if self.mini.open => window::set_level(id, level),
            _ => Task::none(),
        }
    }

    fn mini_top_level(&self) -> window::Level {
        if self.mini.on_top {
            window::Level::AlwaysOnTop
        } else {
            window::Level::Normal
        }
    }

    /// Asks the window for the mini player's size when it changed (scale,
    /// window shade, playlist, a menu that needs room).
    fn mini_fit(&mut self) -> Task<Message> {
        let Some(id) = self.window else { return Task::none() };
        if !self.mini.open {
            return Task::none();
        }
        let size = self.mini_size();
        if self.mini.applied == Some(size) {
            return Task::none();
        }
        self.mini.applied = Some(size);
        window::resize(id, size)
    }

    /// The window has another size: the player's own, or one the system gave
    /// it (maximised, moved to a screen with another scale, or put back to
    /// what it was). Then it's asked again, a few times at most: some window
    /// managers insist.
    pub(super) fn mini_resized(&mut self, size: Size) -> Task<Message> {
        let Some(id) = self.window else { return Task::none() };
        let want = self.mini_size();
        let pixel = 1.0 / self.mini.os_scale();
        if (size.width - want.width).abs() < pixel && (size.height - want.height).abs() < pixel {
            return Task::none();
        }
        let (tries, since) = self.mini.refits;
        let tries = if since.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) { tries } else { 0 };
        if tries >= 4 {
            return Task::none();
        }
        self.mini.refits = (tries + 1, Some(Instant::now()));
        window::maximize(id, false).chain(window::resize(id, want))
    }

    /// The chosen skin's file was copied into the library.
    pub(super) fn mini_skin_moved(&mut self, from: &str, to: String) -> Task<Message> {
        if self.mini.loading.as_deref() == Some(from) {
            return self.mini_load(to);
        }
        if self.mini.skin_path.as_deref() == Some(from) {
            self.mini.skin_path = Some(to);
        }
        Task::none()
    }

    fn mini_load(&mut self, path: String) -> Task<Message> {
        self.mini.loading = Some(path.clone());
        Task::perform(
            {
                let path = path.clone();
                async move {
                    tokio::task::spawn_blocking(move || crate::skin::load(std::path::Path::new(&path)).map(Arc::new)).await.unwrap_or_else(|e| Err(e.to_string()))
                }
            },
            move |r| Message::Mini(Mini::SkinLoaded(path, r)),
        )
    }

    fn mini_click(&mut self, control: Control) -> Task<Message> {
        let has_item = self.player.item.is_some();
        let s = self.mini_scale();
        match control {
            // Winamp's main menu opens under its button.
            Control::Options => self.mini.menu = Some(Point::new(6.0 * s, 12.0 * s)),
            Control::Menu => self.mini.menu = Some(Point::new(18.0 * s, 25.0 * s)),
            Control::OnTop => {
                self.mini.on_top = !self.mini.on_top;
                return self.mini_level(self.mini_top_level());
            }
            Control::Info => {
                if let Some(item) = &self.player.item {
                    let album = item.album.as_ref().map(|a| format!(" · {}", a.name)).unwrap_or_default();
                    let text = format!("{}{album}", row_text(item));
                    self.toast(text);
                }
            }
            Control::Double => return self.mini_update(Mini::Scale(if self.prefs.mini_scale == 1 { 2 } else { 1 })),
            Control::PlShade => self.mini.pl_shaded = !self.mini.pl_shaded,
            Control::PlClose => self.mini.playlist = false,
            Control::Eject => return self.mini_update(Mini::LoadSkin),
            Control::Minimize => return self.update(Message::Minimize),
            Control::Shade => self.mini.shaded = !self.mini.shaded,
            Control::Close => return self.mini_exit(),
            Control::Prev => return self.update(Message::Transport(Transport::Previous)),
            Control::Next => return self.update(Message::Transport(Transport::Next)),
            Control::Play => {
                // Play while playing starts the song again, as in Winamp.
                self.mini.stopped = false;
                if self.player.playing {
                    return self.update(Message::SeekCommit(0.0));
                }
                return self.update(Message::Transport(if has_item { Transport::Toggle } else { Transport::Play }));
            }
            Control::Pause => {
                if self.player.playing || (has_item && !self.mini_stopped()) {
                    self.mini.stopped = false;
                    return self.update(Message::Transport(Transport::Toggle));
                }
            }
            Control::Stop => {
                self.mini.stopped = true;
                let pause = if self.player.playing { self.update(Message::Transport(Transport::Toggle)) } else { Task::none() };
                return Task::batch([pause, self.update(Message::SeekCommit(0.0))]);
            }
            Control::Shuffle => return self.update(Message::Transport(Transport::Shuffle(!self.player.shuffle))),
            Control::Repeat => {
                let next = next_repeat(self.player.repeat);
                return self.update(Message::Transport(Transport::Repeat(next)));
            }
            Control::Playlist => self.mini.playlist = !self.mini.playlist,
            Control::Time => self.mini.remaining = !self.mini.remaining,
            Control::Visualiser => {
                self.mini.viz = match self.mini.viz {
                    VizMode::Spectrum => VizMode::Scope,
                    VizMode::Scope => VizMode::Off,
                    VizMode::Off => VizMode::Spectrum,
                }
            }
        }
        Task::none()
    }

    fn mini_jump(&mut self, i: usize) -> Task<Message> {
        let Some((list, index)) = self.mini_rows().get(i).map(|r| (r.list, r.index)) else { return Task::none() };
        self.update(Message::Panel(Pnl::Jump(list, index)))
    }

    fn mini_seek_by(&mut self, ms: i64) -> Task<Message> {
        let Some(item) = &self.player.item else { return Task::none() };
        let to = (self.position_ms() as i64 + ms).clamp(0, item.duration_ms as i64) as u32;
        self.player.position_ms = to;
        self.anchor = Instant::now();
        self.transport(Transport::Seek(to))
    }

    /// Winamp's keys: Z X C V B for previous, play, pause, stop and next, ←/→
    /// to skip 5 seconds and ↑/↓ for the volume, or to pick a song once the
    /// playlist was clicked (Enter plays it). Ctrl D switches between 1× and
    /// 2×. Shortcuts that only make sense in the big window do nothing here.
    /// None: not a mini player key, the usual shortcuts apply.
    pub(super) fn mini_key(&mut self, key: &Key, mods: Modifiers) -> Option<Task<Message>> {
        let ctrl = mods.command();
        let plain = !mods.control() && !mods.logo() && !mods.alt();
        let click = |app: &mut App, c: Control| Some(app.mini_update(Mini::Click(c)));
        match key.as_ref() {
            Key::Named(Named::Escape) => Some(if self.mini.menu.is_some() { self.mini_update(Mini::Menu(None)) } else { Task::none() }),
            // The shortcuts sheet doesn't fit in here.
            Key::Character("?") => Some(Task::none()),
            Key::Character(c) if ctrl && !mods.shift() && c.eq_ignore_ascii_case("d") => {
                let next = if self.prefs.mini_scale == 1 { 2 } else { 1 };
                Some(self.mini_update(Mini::Scale(next)))
            }
            Key::Character(c) if plain => match c.to_lowercase().as_str() {
                "z" => click(self, Control::Prev),
                "x" => click(self, Control::Play),
                "c" => click(self, Control::Pause),
                "v" => click(self, Control::Stop),
                "b" => click(self, Control::Next),
                "k" => Some(self.mini_update(Mini::NextSkin)),
                _ => None,
            },
            Key::Named(Named::ArrowLeft | Named::ArrowRight) if plain && !mods.shift() => {
                let back = matches!(key.as_ref(), Key::Named(Named::ArrowLeft));
                Some(self.mini_seek_by(if back { -5000 } else { 5000 }))
            }
            Key::Named(Named::ArrowUp | Named::ArrowDown) if plain => {
                let down = matches!(key.as_ref(), Key::Named(Named::ArrowDown));
                if self.mini.focus == Part::Playlist && self.mini.playlist {
                    return Some(self.mini_move_selection(if down { 1 } else { -1 }));
                }
                Some(self.mini_update(Mini::VolumeBy(if down { -0.05 } else { 0.05 })))
            }
            Key::Named(Named::Enter) => {
                let pick = (self.mini.focus == Part::Playlist && self.mini.playlist).then_some(self.mini.selected).flatten();
                Some(pick.map(|i| self.mini_jump(i)).unwrap_or_else(Task::none))
            }
            Key::Named(Named::ArrowLeft | Named::ArrowRight) if mods.alt() => Some(Task::none()),
            Key::Character(c) if ctrl => match c.to_lowercase().as_str() {
                "k" | "," | "/" | "b" => Some(Task::none()),
                "l" | "q" | "f" => Some(Task::none()),
                _ => None,
            },
            _ => None,
        }
    }

    fn mini_move_selection(&mut self, by: i64) -> Task<Message> {
        let n = self.mini_rows_len();
        if n == 0 {
            return Task::none();
        }
        let next = (self.mini.selected.map_or(-1, |i| i as i64) + by).clamp(0, n as i64 - 1) as usize;
        self.mini.selected = Some(next);
        // Keep it on screen.
        let index = next + usize::from(self.mini_current().is_some());
        if self.mini_skinned_playlist() {
            let top = &mut self.mini.pl_top;
            if index < *top {
                *top = index;
            } else if index >= *top + SKIN_ROWS {
                *top = index + 1 - SKIN_ROWS;
            }
            return Task::none();
        }
        let s = self.mini_scale();
        let row = PL_ROW * s;
        let top = PL_PAD * s + index as f32 * row;
        let height = if self.mini.pl_height > 0.0 { self.mini.pl_height } else { (PL_H - PL_HEAD - 2.0) * s };
        let offset = self.mini.pl_offset;
        if top < offset || top + row > offset + height {
            let y = if top < offset { top - PL_PAD * s } else { top + row + PL_PAD * s - height };
            return op::scroll_to(playlist_id(), AbsoluteOffset { x: 0.0, y: y.max(0.0) });
        }
        Task::none()
    }

    /// The marquee's timer: only while the title scrolls, music plays and the window shows.
    pub(super) fn mini_subscription(&self) -> Option<Subscription<Message>> {
        let m = &self.mini;
        if !m.open || m.shaded || !self.player.playing || !self.visible {
            return None;
        }
        if !self.mini_scrolls(&self.mini_title()) {
            return None;
        }
        Some(time::every(Duration::from_millis(200)).map(|_| Message::Mini(Mini::Tick)))
    }
}

/// Whether a title `width` skin pixels wide has to scroll: as in Winamp, one
/// that reaches a skin's cut-off 31st letter does.
fn title_scrolls(width: i32, skin_letters: bool) -> bool {
    width > if skin_letters { MARQUEE_W / 5 * 5 } else { MARQUEE_W }
}

/// Windows 11 rounds a window's corners, which would cut a skin's off: square
/// while it's the mini player or the Corners setting says so.
#[cfg(windows)]
pub(super) fn square_corners(id: window::Id, square: bool) -> Task<Message> {
    window::run(id, move |w| corners::set(w, square)).discard()
}

#[cfg(not(windows))]
pub(super) fn square_corners(_: window::Id, _: bool) -> Task<Message> {
    Task::none()
}

pub fn playlist_id() -> iced::widget::Id {
    iced::widget::Id::from("mini-playlist")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_scroll_as_in_winamp() {
        // 154 px of 5 px letters: the 31st is cut off, so 31 letters scroll.
        assert!(!title_scrolls(30 * 5, true));
        assert!(title_scrolls(31 * 5, true));
        // The built-in font's letters differ in width.
        assert!(!title_scrolls(154, false));
        assert!(title_scrolls(155, false));
    }

    #[test]
    fn zoom_lands_on_whole_screen_pixels() {
        for os in [1.0f32, 1.25, 1.5, 1.75, 2.0, 2.25, 3.0] {
            let mut last = 0;
            for scale in 1..=3 {
                let (device, logical) = zoom(scale, os);
                assert!(device > last, "{scale}× at {os} must be bigger than the size below it");
                last = device;
                // Every size the window takes comes out as whole screen pixels.
                for skin_px in [275.0f32, 116.0, 232.0, 130.0, 14.0] {
                    let screen = skin_px * logical * os;
                    assert!((screen - screen.round()).abs() < 1e-3, "{skin_px} px at {scale}× and {os}: {screen}");
                    assert_eq!(screen.round() as u32, skin_px as u32 * device);
                }
            }
        }
        assert_eq!(zoom(1, 1.0), (1, 1.0));
        assert_eq!(zoom(2, 1.25), (3, 2.4));
        assert_eq!(zoom(1, 1.5).0, 2);
        assert_eq!(zoom(9, f32::NAN), (3, 3.0));
    }

    #[test]
    fn durations_read_like_the_tauri_app() {
        assert_eq!(fmt(0), "0:00");
        assert_eq!(fmt(65_000), "1:05");
        assert_eq!(fmt(3_725_000), "1:02:05");
    }
}
