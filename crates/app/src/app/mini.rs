//! The Winamp-style mini player (Ctrl M, or the tray's "Mini player"). A port
//! of the Tauri app's `src/skins/WinampPlayer.svelte` and the mini mode in
//! `src/App.svelte`.
//!
//! One window, two modes. In mini mode the window becomes exactly the classic
//! player's size (275×116, with the 275×116 playlist under it) times a whole
//! number, 1×, 2× or 3×, so every skin pixel stays crisp. It stays on top and
//! can't be resized, and leaving puts the window back as it was. A `.wsz` skin
//! draws it from its sprite sheets; without one it wears Spotidwid's own
//! built-in look.
//!
//! Redraws: the marquee ticks only while the title scrolls, music plays and
//! the window is visible. The visualiser runs only while it's showing and
//! music plays (see `viz_rate`). Paused, nothing redraws.
use super::{App, Message, Pnl};
use crate::prefs::Geometry;
use crate::skin::Skin;
use iced::keyboard::{key::Named, Key, Modifiers};
use iced::widget::operation::{self as op, AbsoluteOffset};
use iced::widget::scrollable::Viewport;
use iced::{time, window, Point, Size, Subscription, Task};
use spotidwid_core::queue::{Item, List, Repeat};
use spotidwid_core::Transport;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The classic main window, its window-shade strip and the playlist, in skin pixels.
pub const W: f32 = 275.0;
pub const H: f32 = 116.0;
pub const SHADE_H: f32 = 14.0;
pub const PL_H: f32 = 116.0;
/// Playlist rows, its heading and the list's padding, in skin pixels.
pub const PL_ROW: f32 = 11.0;
pub const PL_HEAD: f32 = 12.0;
pub const PL_PAD: f32 = 1.0;
/// The right-click menu, in window pixels.
pub const MENU_W: f32 = 188.0;
pub const MENU_ROW: f32 = 16.0;
pub const MENU_SEP: f32 = 5.0;
pub const MENU_H: f32 = MENU_ROW * 6.0 + MENU_SEP * 2.0 + 6.0;
// 1× with the playlist closed is 116 px tall: only window shade needs more room.
const _: () = assert!(MENU_H <= H);
/// The window's smallest size outside mini mode (as in `window_settings`).
const MIN_SIZE: Size = Size::new(760.0, 520.0);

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

/// The main window's controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    /// The little button top left: load a skin.
    Options,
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
    SkinPicked(Option<PathBuf>),
    SkinLoaded(String, Result<Arc<Skin>, String>),
    /// Back to the built-in look.
    BuiltIn,
    /// The marquee moves on.
    Tick,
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
    /// The marquee's title (a hash) and how far it has scrolled.
    pub marquee: (u64, usize),
    pub menu: Option<Point>,
    /// The playlist's scroll offset and visible height, in window pixels.
    pub pl_offset: f32,
    pub pl_height: f32,
    saved: Option<Saved>,
    /// The size last asked of the window.
    applied: Option<Size>,
    volume_sent: Option<Instant>,
    /// The skin file being read.
    loading: Option<String>,
    /// Where `skin` came from.
    skin_path: Option<String>,
}

impl MiniState {
    fn fresh() -> Self {
        Self { open: true, playlist: true, ..Self::default() }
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

impl App {
    pub fn mini_scale(&self) -> f32 {
        self.prefs.mini_scale.clamp(1, 3) as f32
    }

    /// The skin has its own font (text.bmp), which fits 31 characters in the
    /// marquee instead of 36.
    pub fn mini_columns(&self) -> usize {
        if self.mini.skin.as_ref().is_some_and(|s| s.sprite("text").is_some()) {
            31
        } else {
            36
        }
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
        let mut height = (main + if m.playlist { PL_H } else { 0.0 }) * s;
        if m.menu.is_some() {
            // A short window (shaded, no playlist) grows while the menu is open.
            height = height.max(MENU_H);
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
                        Task::batch([window::set_mode(id, window::Mode::Windowed), window::minimize(id, false), window::gain_focus(id)])
                    }
                    None => Task::none(),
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
                        let file = rfd::AsyncFileDialog::new().set_title("Choose a Winamp skin").add_filter("Winamp skin", &["wsz", "zip"]).pick_file().await?;
                        Some(file.path().to_path_buf())
                    },
                    |p| Message::Mini(Mini::SkinPicked(p)),
                );
                // The dialog mustn't open under the mini player.
                self.mini_level(window::Level::Normal).chain(pick)
            }
            Mini::SkinPicked(path) => {
                let load = match path {
                    Some(path) => self.mini_load(path.to_string_lossy().into_owned()),
                    None => Task::none(),
                };
                Task::batch([self.mini_level(window::Level::AlwaysOnTop), load])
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
            Mini::Tick => {
                let title = self.mini_title();
                let key = crate::view::key_of(&title);
                let m = &mut self.mini.marquee;
                if m.0 == key {
                    m.1 = (m.1 + 1) % (title.chars().count() + MARQUEE_GAP.len());
                } else {
                    *m = (key, 0);
                }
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
        self.mini = MiniState { saved: Some(saved), skin: skin.0, skin_path: skin.1, ..MiniState::fresh() };
        // Overlays of the big window don't come along.
        self.menu = None;
        self.drag = None;
        self.shortcuts = false;
        let size = self.mini_size();
        self.mini.applied = Some(size);
        let unmaximize = if self.maximized { window::maximize(id, false) } else { Task::none() };
        let window = unmaximize
            .chain(window::set_min_size(id, None))
            .chain(window::set_resizable(id, false))
            .chain(window::resize(id, size))
            .chain(window::set_level(id, window::Level::AlwaysOnTop));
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
        Task::batch([window, skin])
    }

    fn mini_exit(&mut self) -> Task<Message> {
        if !self.mini.open {
            return Task::none();
        }
        let saved = self.mini.saved.take();
        // The skin's pictures aren't needed in the big window.
        self.mini = MiniState::default();
        let Some(id) = self.window else { return Task::none() };
        let geometry = saved.and_then(|s| s.geometry);
        let size = geometry.map(|g| Size::new(g.width, g.height)).or(saved.map(|s| s.size)).unwrap_or(Size::new(1280.0, 820.0));
        // Some systems keep the fixed size as the largest one: clear it.
        let mut task = window::set_level(id, window::Level::Normal)
            .chain(window::set_resizable(id, true))
            .chain(window::set_max_size(id, None))
            .chain(window::resize(id, size))
            .chain(window::set_min_size(id, Some(MIN_SIZE)));
        if let Some(g) = geometry {
            task = task.chain(window::move_to(id, Point::new(g.x, g.y)));
        }
        if saved.is_some_and(|s| s.maximized) {
            task = task.chain(window::maximize(id, true));
        }
        task
    }

    /// The mini player's window level (it's always on top, but for dialogs).
    fn mini_level(&self, level: window::Level) -> Task<Message> {
        match self.window {
            Some(id) if self.mini.open => window::set_level(id, level),
            _ => Task::none(),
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

    fn mini_load(&mut self, path: String) -> Task<Message> {
        self.mini.loading = Some(path.clone());
        Task::perform(
            {
                let path = path.clone();
                async move {
                    tokio::task::spawn_blocking(move || crate::skin::load(std::path::Path::new(&path)).map(Arc::new)).await.unwrap_or_else(|e| Err(e.to_string()))
                }
            },
            move |r| Message::Mini(Mini::SkinLoaded(path.clone(), r)),
        )
    }

    fn mini_click(&mut self, control: Control) -> Task<Message> {
        let has_item = self.player.item.is_some();
        match control {
            Control::Options | Control::Eject => return self.mini_update(Mini::LoadSkin),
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
                let next = match self.player.repeat {
                    Repeat::Off => Repeat::Context,
                    Repeat::Context => Repeat::Track,
                    Repeat::Track => Repeat::Off,
                };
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
                "k" | "," | "/" => Some(Task::none()),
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
        let s = self.mini_scale();
        let row = PL_ROW * s;
        let index = next + usize::from(self.mini_current().is_some());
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
        if self.mini_title().chars().count() <= self.mini_columns() {
            return None;
        }
        Some(time::every(Duration::from_millis(200)).map(|_| Message::Mini(Mini::Tick)))
    }

    /// The skin's name for Settings: the file's name, or None for the built-in look.
    pub fn mini_skin_name(&self) -> Option<&str> {
        self.prefs.mini_skin.as_deref().map(|p| p.rsplit(['/', '\\']).next().unwrap_or(p))
    }
}

pub fn playlist_id() -> iced::widget::Id {
    iced::widget::Id::from("mini-playlist")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_like_the_tauri_app() {
        assert_eq!(fmt(0), "0:00");
        assert_eq!(fmt(65_000), "1:05");
        assert_eq!(fmt(3_725_000), "1:02:05");
    }
}
