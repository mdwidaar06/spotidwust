//! The panel on the right of the window (the queue, lyrics, or the song that
//! is playing) and the full-screen Now Playing view.
//!
//! The queue is the core's own, so all of it can be edited: drag rows to
//! reorder them (between "Next in queue" and the rest, too), drop songs,
//! albums or playlists in, remove, jump, clear, or save it as a playlist.
//! Demo mode keeps a real `Queue` here and edits it the same way.
//!
//! Synced lyrics follow the song: the line being sung lights up and moves
//! to the middle (how is `LyricsMotion`). Scrolling by hand pauses that for a
//! moment; clicking a line seeks to it.
//!
//! The full view can show a spectrum or an oscilloscope instead of the
//! lyrics, and the Now Playing panel has a small spectrum. Their frames run
//! only while one is on screen.
use super::library::{Lib, Payload, Target};
use super::{err, App, Message};
use crate::prefs::{CoverStyle, NowShows, Panel, Prefs, VizStyle};
use crate::ui::edge::Pull;
use crate::ui::lyric;
use crate::ui::progress::{Progress, RESULT_FOR};
use crate::view::{GAP, PLAYER_HEIGHT, TITLE_BAR};
use iced::widget::operation::{self as op, AbsoluteOffset};
use iced::widget::scrollable::Viewport;
use iced::Task;
use serde_json::Value;
use spotidwid_core::lyrics::Lyrics;
use spotidwid_core::queue::{Item, List, Queue, Snapshot};
use spotidwid_core::reorder::Edit;
use spotidwid_core::Transport;
use std::time::{Duration, Instant};

// --- Geometry, shared with the view so scrolling lands exactly ------------------

/// Padding inside the right panel.
pub const PANEL_PAD: f32 = 8.0;
/// The panel's heading row.
pub const PANEL_HEAD: f32 = 44.0;
/// The line under the lyrics ("Lyrics from …").
pub const LYRICS_FOOT: f32 = 30.0;
/// A lyric line's padding.
pub const LINE_PAD_X: f32 = 12.0;
pub const LINE_PAD_Y: f32 = 6.0;
pub const LINE_HEIGHT: f32 = 1.3;
/// Your Library: its usual width, folded to covers, and how far it can be dragged.
pub const SIDEBAR: f32 = 220.0;
pub const SIDEBAR_NARROW: f32 = 76.0;
const SIDEBAR_LEAST: f32 = 180.0;
const SIDEBAR_MOST: f32 = 420.0;
const PANEL_LEAST: f32 = 260.0;
const PANEL_MOST: f32 = 640.0;
/// The page between them keeps at least this.
const PAGE_LEAST: f32 = 530.0;
/// Padding around the full-screen view and the gap between its two columns.
pub const FULL_PAD: f32 = 48.0;
pub const FULL_GAP: f32 = 56.0;
/// The Lyrics / Visualiser / MilkDrop chips above the full view's right column, with their gap.
pub const FULL_TABS: f32 = 44.0;

/// Queue rows and headings have fixed heights, so only what is on screen is built.
pub const QUEUE_ROW: f32 = 52.0;
pub const QUEUE_HEAD: f32 = 40.0;
/// "Next from" lists this many songs, then "and N more".
pub const UPCOMING_MAX: usize = 1000;

/// The right panel is 280–340 px wide, narrower in small windows, until it's dragged.
pub fn panel_width(window_width: f32) -> f32 {
    if window_width >= 1400.0 {
        340.0
    } else if window_width >= 1100.0 {
        320.0
    } else {
        280.0
    }
}

/// The cover column of the full-screen view.
pub fn full_art_width(inner_width: f32) -> f32 {
    (inner_width * 0.4).clamp(220.0, 460.0)
}

/// The big cover: Spotify's 640 px picture (demo covers have their own).
pub fn big_art(url: &str) -> String {
    if url.starts_with("demo://") {
        format!("{url}/big")
    } else {
        let big = spotidwid_core::web::thumb(url, 640);
        // One address for every size: kept apart from the thumbnail.
        if big == crate::covers::thumb_url(url) {
            format!("{big}#640")
        } else {
            big
        }
    }
}

pub fn lyrics_id() -> iced::widget::Id {
    iced::widget::Id::from("lyrics")
}

pub fn queue_id() -> iced::widget::Id {
    iced::widget::Id::from("queue")
}

pub fn sidebar_id() -> iced::widget::Id {
    iced::widget::Id::from("sidebar-playlists")
}

/// Where the queue or the lyrics are on screen: the right panel (the lyrics
/// also in the full-screen view), or the pop-out player's drawer. Each
/// scrolls on its own, under its own ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Surface {
    Panel,
    Drawer,
}

impl Surface {
    pub const ALL: [Surface; 2] = [Surface::Panel, Surface::Drawer];

    pub fn lyrics_id(self) -> iced::widget::Id {
        match self {
            Surface::Panel => lyrics_id(),
            Surface::Drawer => iced::widget::Id::from("drawer-lyrics"),
        }
    }

    pub fn queue_id(self) -> iced::widget::Id {
        match self {
            Surface::Panel => queue_id(),
            Surface::Drawer => iced::widget::Id::from("drawer-queue"),
        }
    }
}

/// Where the lyrics are drawn: text size, the width a line wraps at, and the
/// height of the scrolling area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LyricsGeom {
    pub size: f32,
    pub text_width: f32,
    pub viewport: f32,
}

impl LyricsGeom {
    /// Lyrics in a column `width` wide, at `size` before the size setting.
    pub fn new(prefs: &Prefs, size: f32, width: f32, viewport: f32) -> Self {
        // A line that swells wraps a little earlier, so it has room to.
        let room = 1.0 + lyric::swells(prefs.lyrics_motion);
        let text_width = ((width - LINE_PAD_X * 2.0) / room).floor().max(80.0);
        LyricsGeom { size: prefs.lyrics_size.of(size), text_width, viewport: viewport.max(80.0) }
    }
}

/// The Now Playing panel with lyrics in it: it doesn't scroll, only they do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NowLay {
    /// How large the cover is. None: a small one beside the title.
    pub cover: Option<f32>,
    /// How high the box of the lyrics is.
    pub lyrics: f32,
}

impl NowLay {
    pub const GAP: f32 = 12.0;
    pub const TITLE: f32 = 52.0;
    pub const SMALL: f32 = 64.0;
    pub const CHOICE: f32 = 34.0;
    pub const VISUALISER: f32 = 56.0;

    /// In a panel with that much room, for a cover `tilt` times as high as it's wide.
    fn new(width: f32, height: f32, tilt: f32, visualiser: bool) -> Self {
        let rest = height - Self::CHOICE - Self::GAP * 3.0 - if visualiser { Self::VISUALISER + Self::GAP } else { 0.0 };
        // The lyrics come first, then the cover gets what is left.
        let cover = ((rest - (rest * 0.45).max(200.0) - Self::TITLE - Self::GAP) / tilt).min(width);
        let (cover, top) = if cover < 130.0 { (None, Self::SMALL) } else { (Some(cover), cover * tilt + Self::GAP + Self::TITLE) };
        Self { cover, lyrics: (rest - top).max(80.0) }
    }
}

// --- State and messages ------------------------------------------------------------

/// What the right column of the full-screen view shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Lyrics,
    Visualiser,
    MilkDrop,
}

/// What the full-screen view's list of visualisers offers: every style of the
/// spectrum, and the oscilloscope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullViz {
    Style(VizStyle),
    Scope,
}

impl FullViz {
    pub fn all() -> Vec<FullViz> {
        VizStyle::ALL.into_iter().map(FullViz::Style).chain([FullViz::Scope]).collect()
    }
    pub fn of(prefs: &Prefs) -> FullViz {
        if prefs.full_scope { FullViz::Scope } else { FullViz::Style(prefs.viz_style) }
    }
}

impl std::fmt::Display for FullViz {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            FullViz::Style(style) => style.label(),
            FullViz::Scope => "Oscilloscope",
        })
    }
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Lyrics, Tab::Visualiser, Tab::MilkDrop];
    pub fn label(self) -> &'static str {
        match self {
            Tab::Lyrics => "Lyrics",
            Tab::Visualiser => "Visualiser",
            Tab::MilkDrop => "MilkDrop",
        }
    }
}

pub struct PanelState {
    /// The full-screen Now Playing view.
    pub full: bool,
    pub lyrics: LyricsView,
    /// Queue scroll position and visible height, for virtualisation.
    pub queue_offset: f32,
    pub queue_height: f32,
    pub hovered: Option<(List, usize)>,
    /// The queue row (in the panel or the drawer) whose half under a drag
    /// set where the drop goes: only leaving that row clears it.
    pub drop_row: Option<(List, usize)>,
    /// "Save as playlist": spinner, then a tick or a cross.
    pub save: Progress,
    /// Demo mode keeps a real queue here and edits it in place.
    pub demo_queue: Option<Queue>,
    pub tab: Tab,
    /// MilkDrop, while it's to be seen: in the full-screen view, or behind the app.
    pub milk: Option<super::milk::Milk>,
}

impl Default for PanelState {
    fn default() -> Self {
        Self {
            full: false,
            lyrics: LyricsView::default(),
            queue_offset: 0.0,
            queue_height: 600.0,
            hovered: None,
            drop_row: None,
            save: Progress::Idle,
            demo_queue: None,
            tab: Tab::Lyrics,
            milk: None,
        }
    }
}

#[derive(Default)]
pub struct LyricsView {
    /// The song these lyrics are for.
    pub uri: String,
    pub loading: bool,
    /// Lyrics are turned off in Settings.
    pub off: bool,
    /// As they are shown: moved by what is set in Settings.
    pub lyrics: Lyrics,
    /// As they came.
    came: Lyrics,
    /// The line being sung.
    pub active: Option<usize>,
    /// How the panel (or the full view) and the pop-out player's drawer scroll.
    pub panel: Follow,
    pub drawer: Follow,
}

impl LyricsView {
    pub fn follow(&self, s: Surface) -> &Follow {
        match s {
            Surface::Panel => &self.panel,
            Surface::Drawer => &self.drawer,
        }
    }

    fn follow_mut(&mut self, s: Surface) -> &mut Follow {
        match s {
            Surface::Panel => &mut self.panel,
            Surface::Drawer => &mut self.drawer,
        }
    }
}

/// How one view of the lyrics scrolls: line heights at its text size and
/// width, and where it is scrolled to. The list jumps there; the lines
/// themselves take their time (see `ui::lyric`).
#[derive(Default)]
pub struct Follow {
    /// Each line's height for the size and width in `measured`.
    heights: Vec<f32>,
    measured: (f32, f32),
    /// The scroll position with the line being sung in the middle, or where
    /// the reader scrolled to.
    pos: f32,
    /// The offset last sent to the scrollable (NaN: send on the next frame).
    sent: f32,
    /// When the lines last went straight to their places instead of moving there.
    pub placed: Option<Instant>,
    /// Following pauses for a moment after a scroll by hand.
    paused_until: Option<Instant>,
    /// The line it last went to (None: not yet, or new lyrics since).
    line: Option<Option<usize>>,
}

impl Follow {
    /// Line heights at this size and width, so the active line lands in the middle.
    fn measure(&mut self, lyrics: &Lyrics, geom: LyricsGeom) {
        if self.measured == (geom.size, geom.text_width) && self.heights.len() == lyrics.lines.len() {
            return;
        }
        self.measured = (geom.size, geom.text_width);
        self.heights = lyrics.lines.iter().map(|line| lyric::height(&line.text, geom.size, geom.text_width)).collect();
    }

    /// Sets where to scroll to: the line `active` in the middle. With `snap`
    /// the lines are there at once.
    fn scroll(&mut self, active: Option<usize>, snap: bool) {
        if self.paused_until.is_some_and(|t| Instant::now() < t) {
            return;
        }
        self.paused_until = None;
        self.line = Some(active);
        self.pos = match active {
            Some(i) if i < self.heights.len() => self.heights[..i].iter().sum::<f32>() + self.heights[i] / 2.0,
            _ => 0.0,
        };
        if snap {
            self.placed = Some(Instant::now());
        }
        // Sent on the next frame, once the lyrics are on screen.
        self.sent = f32::NAN;
    }

    /// Where the lines belong (none: wherever the reader scrolled them).
    pub fn at(&self) -> Option<f32> {
        self.paused_until.is_none().then_some(self.pos)
    }

    /// The scrollable hasn't been told where to go yet.
    pub fn waiting(&self) -> bool {
        self.pos != self.sent
    }

    /// One animation frame: where the scrollable goes now.
    fn frame(&mut self) -> f32 {
        self.sent = self.pos;
        self.pos
    }

    /// The scrollable moved. It reports every change, ours included: only a
    /// position we didn't send is the reader scrolling by hand.
    fn scrolled(&mut self, y: f32, max: f32) {
        if self.sent.is_nan() || (y - self.sent.clamp(0.0, max)).abs() <= 1.5 {
            return;
        }
        // Let the reader look around for a moment.
        self.paused_until = Some(Instant::now() + Duration::from_secs(4));
        self.pos = y;
        self.sent = y;
    }

    /// New lyrics, or the same in a new place: measure again and follow at once.
    fn reset(&mut self) {
        self.heights.clear();
        self.paused_until = None;
        self.line = None;
    }
}

#[derive(Debug, Clone)]
pub enum Pnl {
    /// Open a panel, or close it when it's already open.
    Toggle(Panel),
    Close,
    /// The full-screen Now Playing view on or off.
    Full(bool),
    // Queue
    Jump(List, usize),
    Remove(List, usize),
    Clear,
    Hover(List, usize),
    Leave(List, usize),
    /// A drag moved over a queue row: past its middle (true), the drop goes below it.
    DragOver(List, usize, bool),
    QueueScrolled(Viewport),
    SaveAsPlaylist,
    Saved(Result<(Value, usize), String>),
    /// The tick (or cross) has shown long enough.
    SaveReady,
    /// Songs of an album or playlist dropped on the queue, fetched: insert them.
    Insert(Vec<Item>, List, usize),
    // Lyrics
    Lyrics(String, Lyrics),
    /// Then the times of their words, if there are any.
    Words(String, Option<Lyrics>),
    LyricsScrolled(Surface, Viewport),
    /// The next line starts.
    LineDue,
    SeekLine(u32),
    // Visualisers
    Tab(Tab),
    /// Picked from the full-screen view's list.
    FullViz(FullViz),
    VizStyle(VizStyle),
    /// Under the cover of the Now Playing panel.
    Shows(NowShows),
    /// Stats for nerds there, on or off; another look at them; and a copy.
    Stats(bool),
    StatsLook,
    StatsCopy,
}

impl From<Pnl> for Message {
    fn from(p: Pnl) -> Self {
        Message::Panel(p)
    }
}

/// Takes a song out of the queue shown.
fn taken(q: &mut Snapshot, list: List, index: usize) -> Option<Item> {
    let list = if list == List::Queue { &mut q.queue } else { &mut q.upcoming };
    (index < list.len()).then(|| list.remove(index))
}

impl App {
    /// The lyrics are on screen: the lyrics panel, or the full-screen view's Lyrics tab.
    pub fn lyrics_visible(&self) -> bool {
        if self.panel.full {
            self.panel.tab == Tab::Lyrics
        } else {
            self.prefs.panel == Some(Panel::Lyrics) || self.now_lyrics()
        }
    }

    /// The queue can be edited: playback runs on this computer.
    pub fn queue_editable(&self) -> bool {
        // In a Jam it's the host's.
        !self.jam.guest() && (self.demo || self.auth.engine_ready && self.ctl.devices.remote.is_none() || self.soloist_plays() && self.auth.playback)
    }

    /// Changes what Soloist has next (None: it isn't Soloist that plays). It
    /// shows at once; if Soloist doesn't take it, its own queue comes back.
    fn soloist_edit(&mut self, edit: Edit) -> Option<Task<Message>> {
        if self.demo || !self.soloist_plays() {
            return None;
        }
        let player = self.engine.bound.as_ref()?.id.clone();
        // Songs added by hand play before the list goes on: they can't move into it.
        let edit = match edit {
            Edit::Move { list: List::Queue, from, to_list: List::Context, .. } => Edit::Move { list: List::Queue, from, to_list: List::Queue, to: self.queue.queue.len().saturating_sub(1) },
            edit => edit,
        };
        let q = &mut self.queue;
        let uri = match edit {
            Edit::Clear => {
                q.queue.clear();
                None
            }
            Edit::Remove { list, index } => Some(taken(q, list, index)?.uri),
            Edit::Move { list, from, to_list, to } => {
                let item = taken(q, list, from)?;
                let uri = item.uri.clone();
                let list = if to_list == List::Queue { &mut q.queue } else { &mut q.upcoming };
                list.insert(to.min(list.len()), item);
                Some(uri)
            }
        };
        let core = self.core.clone();
        let done = |r: Result<(), String>| Message::Done(r.map_err(|e| format!("Soloist's queue stays as it was: {e}")));
        Some(Task::perform(async move { core.soloist_queue_edit(&player, edit, uri.as_deref()).await.map_err(err) }, done))
    }

    /// A song of the queue can be played at once.
    pub fn queue_playable(&self) -> bool {
        self.queue_editable() || self.ctl.devices.remote.is_some()
    }

    /// The lyrics are on screen there.
    pub fn lyrics_shown(&self, s: Surface) -> bool {
        match s {
            Surface::Panel => self.lyrics_visible(),
            Surface::Drawer => self.widget.lyrics_shown(),
        }
    }

    /// The lyrics are on the screen there right now: not in a hidden or
    /// minimised window, nor under the mini player.
    pub fn lyrics_on_screen(&self, s: Surface) -> bool {
        match s {
            Surface::Panel => self.visible && !self.mini.open && self.lyrics_visible(),
            Surface::Drawer => self.widget.lyrics_shown(),
        }
    }

    pub fn lyrics_geom_on(&self, s: Surface) -> LyricsGeom {
        match s {
            Surface::Panel => self.lyrics_geom(),
            Surface::Drawer => super::widget::lyrics_geom(&self.prefs),
        }
    }

    /// Physical pixels in a logical one, in the window the lyrics are in.
    pub fn lyrics_scale(&self, s: Surface) -> f32 {
        match s {
            Surface::Panel => self.mini.os_scale() * self.interface_scale(),
            Surface::Drawer => self.widget.scale * self.interface_scale(),
        }
    }

    /// How wide the panel on the right is, with room left for the page.
    pub fn panel_width(&self) -> f32 {
        let window = self.window_size.width;
        let usual = panel_width(window);
        let Some(chosen) = self.prefs.panel_width else { return usual };
        let side = if self.sidebar_collapsed() { SIDEBAR_NARROW } else { self.sidebar_width() };
        chosen.clamp(PANEL_LEAST, (window - side - PAGE_LEAST - GAP * 4.0).clamp(usual, PANEL_MOST))
    }

    /// How wide Your Library is when it isn't folded.
    pub fn sidebar_width(&self) -> f32 {
        let Some(chosen) = self.prefs.sidebar_width else { return SIDEBAR };
        let panel = if self.prefs.panel.is_some() { panel_width(self.window_size.width) } else { 0.0 };
        chosen.clamp(SIDEBAR_LEAST, (self.window_size.width - panel - PAGE_LEAST - GAP * 4.0).clamp(SIDEBAR, SIDEBAR_MOST))
    }

    /// The edge of the panel on the right, or else of Your Library, was dragged.
    pub(super) fn pull_edge(&mut self, panel: bool, pull: Pull) -> Task<Message> {
        let width = match pull {
            Pull::To(width) => Some(width),
            Pull::Reset => None,
            Pull::Done => {
                // As far as it went, not as far as the pointer did.
                if panel {
                    self.prefs.panel_width = Some(self.panel_width());
                } else {
                    self.prefs.sidebar_width = Some(self.sidebar_width());
                }
                self.save_prefs();
                return self.panel_follow_song();
            }
        };
        if panel {
            self.prefs.panel_width = width;
        } else {
            self.prefs.sidebar_width = width;
        }
        if pull == Pull::Reset {
            self.save_prefs();
        }
        self.lyrics_relayout();
        Task::none()
    }

    pub fn lyrics_geom(&self) -> LyricsGeom {
        self.lyrics_geom_in(self.panel.full)
    }

    /// The lyrics' geometry in the full-screen view or in the panel (the
    /// full-screen view keeps its own while it sinks away).
    pub fn lyrics_geom_in(&self, full: bool) -> LyricsGeom {
        let (w, h) = (self.window_size.width, self.window_size.height);
        let body = (h - TITLE_BAR - PLAYER_HEIGHT - GAP * 2.0).max(160.0);
        if full {
            let inner = (w - GAP * 2.0 - FULL_PAD * 2.0).max(320.0);
            let column = inner - full_art_width(inner) - FULL_GAP;
            LyricsGeom::new(&self.prefs, 30.0, column, body - FULL_PAD * 2.0 - FULL_TABS)
        } else if self.now_lyrics() {
            let column = self.panel_width() - PANEL_PAD * 2.0;
            LyricsGeom::new(&self.prefs, 18.0, column, self.now_lay().lyrics)
        } else {
            let column = self.panel_width() - PANEL_PAD * 2.0;
            LyricsGeom::new(&self.prefs, 20.0, column, body - PANEL_PAD * 2.0 - PANEL_HEAD - LYRICS_FOOT)
        }
    }

    /// The Now Playing panel is open and has the lyrics.
    fn now_lyrics(&self) -> bool {
        self.prefs.panel == Some(Panel::NowPlaying) && self.prefs.now_shows.lyrics()
    }

    /// The Now Playing panel's visualiser is wanted, and there's music to show.
    pub fn now_visualiser(&self) -> bool {
        self.prefs.now_shows.visualiser() && self.panel_spectrum() && self.music_heard()
    }

    /// How the Now Playing panel is laid out when the lyrics are in it.
    pub fn now_lay(&self) -> NowLay {
        let body = (self.window_size.height - TITLE_BAR - PLAYER_HEIGHT - GAP * 2.0).max(160.0) - PANEL_PAD * 2.0 - PANEL_HEAD;
        let tilt = if self.prefs.cover_style == CoverStyle::Tilted { 1.12 } else { 1.0 };
        NowLay::new(self.panel_width() - PANEL_PAD * 4.0, body, tilt, self.now_visualiser())
    }

    pub fn panel_update(&mut self, message: Pnl) -> Task<Message> {
        match message {
            Pnl::Toggle(p) => {
                // From the full-screen view, any panel button returns to the window.
                let was_full = std::mem::take(&mut self.panel.full);
                self.prefs.panel = if self.prefs.panel == Some(p) && !was_full { None } else { Some(p) };
                self.save_prefs();
                let restore = if was_full { self.restore_scroll() } else { Task::none() };
                return Task::batch([self.panel_follow_song(), restore]);
            }
            Pnl::Close => {
                self.prefs.panel = None;
                self.save_prefs();
            }
            Pnl::Full(on) => {
                let was_full = std::mem::replace(&mut self.panel.full, on);
                let restore = if was_full && !on { self.restore_scroll() } else { Task::none() };
                return Task::batch([self.panel_follow_song(), restore]);
            }
            Pnl::Jump(list, index) => {
                if let Some(q) = &mut self.panel.demo_queue {
                    let item = q.jump(list, index);
                    self.queue = q.snapshot();
                    return match item {
                        Some(item) => self.demo_play(item),
                        None => Task::none(),
                    };
                }
                if let Some(task) = self.remote_jump(list, index) {
                    return task;
                }
                let core = self.core.clone();
                return Task::perform(async move { core.queue_jump(list, index).await.map_err(err) }, Message::Done);
            }
            Pnl::Remove(list, index) => {
                self.panel.hovered = None;
                self.widget.hovered = None;
                if let Some(q) = &mut self.panel.demo_queue {
                    q.remove(list, index);
                    self.queue = q.snapshot();
                    return Task::none();
                }
                if let Some(task) = self.soloist_edit(Edit::Remove { list, index }) {
                    return task;
                }
                let core = self.core.clone();
                return Task::perform(async move { core.queue_remove(list, index).await.map_err(err) }, Message::Done);
            }
            Pnl::Clear => {
                if let Some(q) = &mut self.panel.demo_queue {
                    q.clear_queue();
                    self.queue = q.snapshot();
                    return Task::none();
                }
                if let Some(task) = self.soloist_edit(Edit::Clear) {
                    return task;
                }
                let core = self.core.clone();
                return Task::perform(async move { core.queue_clear().await.map_err(err) }, Message::Done);
            }
            Pnl::Hover(list, index) => {
                self.panel.hovered = Some((list, index));
                return self.queue_drag_over((list, index), index);
            }
            Pnl::Leave(list, index) => {
                // Leaving carries its own row: moving up, the next row's enter comes first.
                if self.panel.hovered == Some((list, index)) {
                    self.panel.hovered = None;
                }
                return self.queue_drag_leave((list, index));
            }
            Pnl::DragOver(list, index, below) => return self.queue_drag_over((list, index), index + below as usize),
            Pnl::QueueScrolled(v) => {
                self.panel.queue_offset = v.absolute_offset().y;
                self.panel.queue_height = v.bounds().height;
                return self.queue_covers();
            }
            Pnl::SaveAsPlaylist => return self.save_queue(),
            Pnl::Saved(r) => {
                self.panel.save = if r.is_ok() { Progress::Done } else { Progress::Failed };
                match r {
                    Ok((v, n)) => {
                        if let Some(entry) = super::library::Entry::from_playlist(&v) {
                            self.toast(format!("Saved {n} songs to “{}”", entry.name));
                            self.library.lists[0].insert(0, entry);
                            self.library.refresh();
                        }
                    }
                    Err(e) => self.toast(format!("Couldn't save the queue: {e}")),
                }
                return Task::perform(tokio::time::sleep(RESULT_FOR), |_| Message::Panel(Pnl::SaveReady));
            }
            Pnl::SaveReady => self.panel.save = Progress::Idle,
            Pnl::Insert(items, list, at) => return self.queue_insert(items, list, at),
            Pnl::Lyrics(uri, lyrics) => {
                if uri == self.panel.lyrics.uri {
                    let l = &mut self.panel.lyrics;
                    l.loading = false;
                    l.came = lyrics;
                    self.lyrics_retime();
                    self.lyrics_restyle();
                    if let Some(item) = self.player.item.clone().filter(|item| item.uri == uri && !self.demo) {
                        let (core, lyrics) = (self.core.clone(), self.panel.lyrics.came.clone());
                        return Task::perform(async move { core.lyrics_by_word(&item, &lyrics).await }, move |l| Message::Panel(Pnl::Words(uri, l)));
                    }
                }
            }
            // The same lines, so they stay where they are.
            Pnl::Words(uri, lyrics) => {
                if let Some(lyrics) = lyrics.filter(|_| uri == self.panel.lyrics.uri) {
                    self.panel.lyrics.came = lyrics;
                    self.lyrics_retime();
                }
            }
            Pnl::LyricsScrolled(s, v) => {
                let y = v.absolute_offset().y;
                let max = (v.content_bounds().height - v.bounds().height).max(0.0);
                self.panel.lyrics.follow_mut(s).scrolled(y, max);
            }
            Pnl::LineDue => self.follow_lyrics(),
            Pnl::SeekLine(ms) => {
                self.player.position_ms = ms;
                self.anchor = Instant::now();
                let l = &mut self.panel.lyrics;
                l.panel.paused_until = None;
                l.drawer.paused_until = None;
                l.active = l.lyrics.active(ms);
                self.recentre_lyrics(false);
                return self.transport(Transport::Seek(ms));
            }
            Pnl::Tab(tab) => {
                self.panel.tab = tab;
                // Back on the lyrics: fetch them if the song changed meanwhile, and centre the line.
                return self.panel_follow_song();
            }
            Pnl::FullViz(what) => {
                self.prefs.full_scope = what == FullViz::Scope;
                if let FullViz::Style(style) = what {
                    self.prefs.viz_style = style;
                }
                self.save_prefs();
            }
            Pnl::VizStyle(style) => {
                self.prefs.viz_style = style;
                self.save_prefs();
            }
            Pnl::Stats(on) => self.stats_show(on),
            Pnl::StatsLook => self.stats_look(),
            Pnl::StatsCopy => {
                let text = self.stats_text();
                return self.copy(text);
            }
            Pnl::Shows(shows) => {
                self.prefs.now_shows = shows;
                self.save_prefs();
                return self.panel_follow_song();
            }
        }
        Task::none()
    }

    /// The Now Playing panel shows its spectrum (not at the Low performance setting).
    pub fn panel_spectrum(&self) -> bool {
        self.prefs.performance.visuals()
    }

    /// It's on screen.
    pub(super) fn panel_spectrum_showing(&self) -> bool {
        !self.panel.full && self.prefs.panel == Some(Panel::NowPlaying) && self.prefs.now_shows.visualiser() && self.panel_spectrum()
    }

    /// The whole window is built again, after the mini player or the tray:
    /// its lists and the lyrics go back to where they were.
    pub(super) fn back_in_place(&mut self) -> Task<Message> {
        let lyrics = self.want_lyrics_on(&[Surface::Panel]);
        Task::batch([self.restore_scroll(), lyrics])
    }

    /// Leaving the full-screen view (see also `back_in_place`) builds the
    /// window's lists again, scrolled to the top: put them back where they
    /// were (their rows are virtualised by those offsets).
    pub(super) fn restore_scroll(&self) -> Task<Message> {
        let page = self.page;
        let y = match page {
            super::Page::Search => self.search.rows.offset,
            _ => self.prefs.scroll.get(&page.key()).copied().unwrap_or(0.0),
        };
        let to = |y: f32| AbsoluteOffset { x: 0.0, y };
        Task::batch([op::scroll_to(page.scroll_id(), to(y)), op::scroll_to(sidebar_id(), to(self.library.sidebar.offset)), op::scroll_to(queue_id(), to(self.panel.queue_offset))])
    }

    /// After the song changes, or a panel opens: lyrics, the big cover and the
    /// audio line, for whatever is on screen.
    pub(super) fn panel_follow_song(&mut self) -> Task<Message> {
        let settings = self.core.settings();
        self.panel.lyrics.off = settings.lyrics_source == "off";
        Task::batch([self.want_lyrics(), self.want_art(), self.queue_covers(), self.widget_art()])
    }

    /// The big cover of the song playing, and of the next one, so the cover
    /// change to it never waits for (or shows a blurry stand-in of) its picture.
    fn want_art(&mut self) -> Task<Message> {
        if !(self.panel.full || self.prefs.panel == Some(Panel::NowPlaying) || self.widget.in_bar()) {
            return Task::none();
        }
        let q = &self.queue;
        let next = q.queue.first().or(q.upcoming.first());
        let urls: Vec<String> = self.player.item.iter().chain(next).filter_map(|i| i.image.clone()).filter(|u| !u.starts_with("demo://")).collect();
        Task::batch(urls.iter().map(|u| self.cover(&big_art(u), 640)).collect::<Vec<_>>())
    }

    /// Thumbnails for the queue rows on screen, in the panel and the pop-out
    /// player's drawer, and the next song's big cover when one is on screen.
    pub(super) fn queue_covers(&mut self) -> Task<Message> {
        let art = self.want_art();
        let mut views = Vec::new();
        if self.prefs.panel == Some(Panel::Queue) || self.prefs.panel == Some(Panel::NowPlaying) {
            views.push((self.panel.queue_offset, self.panel.queue_height));
        }
        if self.widget.queue_shown() {
            views.push((self.widget.queue_offset, self.widget.queue_height));
        }
        let q = &self.queue;
        let mut urls: Vec<String> = Vec::new();
        for (offset, height) in views {
            let first = (offset / QUEUE_ROW).floor().max(0.0) as usize;
            let count = (height.max(600.0) / QUEUE_ROW).ceil() as usize + 6;
            urls.extend(
                q.current
                    .iter()
                    .chain(q.queue.iter().chain(q.upcoming.iter()).skip(first.saturating_sub(3)).take(count))
                    .filter_map(|i| i.image.as_deref().map(crate::covers::thumb_url)),
            );
        }
        Task::batch(urls.iter().map(|u| self.cover(u, crate::covers::THUMB_PX)).chain([art]).collect::<Vec<_>>())
    }

    fn want_lyrics(&mut self) -> Task<Message> {
        self.want_lyrics_on(&Surface::ALL)
    }

    /// The song's lyrics for those of `surfaces` that show them.
    pub(super) fn want_lyrics_on(&mut self, surfaces: &[Surface]) -> Task<Message> {
        let shown: Vec<Surface> = surfaces.iter().copied().filter(|s| self.lyrics_shown(*s)).collect();
        if shown.is_empty() {
            return Task::none();
        }
        let Some(item) = self.player.item.clone() else {
            self.panel.lyrics = LyricsView { off: self.panel.lyrics.off, ..LyricsView::default() };
            return Task::none();
        };
        if self.panel.lyrics.uri == item.uri {
            // Same song, new place (panel, full screen or drawer): measure again and centre.
            let position = self.position_ms();
            let l = &mut self.panel.lyrics;
            l.active = l.lyrics.active(position);
            for s in shown {
                self.panel.lyrics.follow_mut(s).reset();
                self.scroll_lyrics(s, true);
            }
            return Task::none();
        }
        self.panel.lyrics = LyricsView { uri: item.uri.clone(), loading: !self.panel.lyrics.off, off: self.panel.lyrics.off, ..LyricsView::default() };
        if self.panel.lyrics.off {
            return Task::none();
        }
        let uri = item.uri.clone();
        if self.demo {
            return Task::done(Message::Panel(Pnl::Lyrics(uri, crate::demo::lyrics(&item))));
        }
        let core = self.core.clone();
        Task::perform(async move { core.lyrics(&item).await }, move |l| Message::Panel(Pnl::Lyrics(uri, l)))
    }

    /// On every clock or visualiser tick while playing, and as a line
    /// starts: light up the line being sung and move it to the middle.
    pub(super) fn follow_lyrics(&mut self) {
        let shown = Surface::ALL.map(|s| self.lyrics_on_screen(s));
        if !shown.contains(&true) || !self.panel.lyrics.lyrics.synced() {
            return;
        }
        let active = self.panel.lyrics.lyrics.active(self.position_ms());
        self.panel.lyrics.active = active;
        let now = Instant::now();
        // Each view by itself: one back on screen catches up with the song.
        for (s, shown) in Surface::ALL.into_iter().zip(shown) {
            let f = self.panel.lyrics.follow(s);
            let resume = f.paused_until.is_some_and(|t| now >= t);
            if shown && (f.line != Some(active) || resume) {
                // New lyrics since it last showed: straight there.
                let snap = f.line.is_none();
                self.scroll_lyrics(s, snap);
            }
        }
    }

    /// The window changed size: lines wrap differently, so centre again.
    pub(super) fn lyrics_relayout(&mut self) {
        let geom = self.lyrics_geom();
        let l = &self.panel.lyrics;
        if !self.lyrics_visible() || l.lyrics.lines.is_empty() || l.panel.measured == (geom.size, geom.text_width) {
            return;
        }
        self.scroll_lyrics(Surface::Panel, true);
    }

    /// The lyrics as they came, moved to where they fit the song.
    pub(super) fn lyrics_retime(&mut self) {
        let position = self.position_ms();
        let l = &mut self.panel.lyrics;
        l.lyrics = l.came.in_step().moved(self.prefs.lyrics_later);
        l.active = l.lyrics.active(position);
    }

    /// Their style, size or place changed in Settings: lay the lyrics out
    /// again and centre them, wherever they show.
    pub(super) fn lyrics_restyle(&mut self) {
        for s in Surface::ALL {
            self.panel.lyrics.follow_mut(s).reset();
        }
        self.recentre_lyrics(true);
    }

    /// Sets where the lyrics scroll to on `s`: the active line in the middle.
    fn scroll_lyrics(&mut self, s: Surface, snap: bool) {
        let geom = self.lyrics_geom_on(s);
        let l = &mut self.panel.lyrics;
        let follow = match s {
            Surface::Panel => &mut l.panel,
            Surface::Drawer => &mut l.drawer,
        };
        follow.measure(&l.lyrics, geom);
        follow.scroll(l.active, snap);
    }

    /// Every view of the lyrics on screen: the line being sung to the middle.
    pub(super) fn recentre_lyrics(&mut self, snap: bool) {
        for s in Surface::ALL {
            if self.lyrics_shown(s) {
                self.scroll_lyrics(s, snap);
            }
        }
    }

    /// The lyrics are waiting to be scrolled somewhere: a frame is needed for that.
    pub fn lyrics_waiting(&self) -> bool {
        Surface::ALL.into_iter().any(|s| self.lyrics_on_screen(s) && self.panel.lyrics.follow(s).waiting())
    }

    /// One animation frame: scroll the lyrics, in the panel and the drawer.
    pub(super) fn panel_frame(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        for s in Surface::ALL {
            if self.lyrics_on_screen(s) && self.panel.lyrics.follow(s).waiting() {
                let y = self.panel.lyrics.follow_mut(s).frame();
                tasks.push(op::scroll_to(s.lyrics_id(), AbsoluteOffset { x: 0.0, y }));
            }
        }
        Task::batch(tasks)
    }

    // --- The queue ---------------------------------------------------------------

    /// A drag over queue row `row`: the drop goes to `gap` in its list (the
    /// row's own place, or the next one once past the row's middle).
    pub(super) fn queue_drag_over(&mut self, row: (List, usize), gap: usize) -> Task<Message> {
        if self.drag.is_none() {
            return Task::none();
        }
        self.panel.drop_row = Some(row);
        let target = Target::Queue(row.0, gap);
        if self.drag.as_ref().is_some_and(|d| d.local.as_ref() == Some(&target)) {
            return Task::none();
        }
        self.update(Message::Lib(Lib::DropEnter(target)))
    }

    /// A drag left queue row `row`. Moving down, a row's exit comes before
    /// the next row's enter; moving up, after it: only the row that set the
    /// drop place takes it away.
    pub(super) fn queue_drag_leave(&mut self, row: (List, usize)) -> Task<Message> {
        if self.panel.drop_row != Some(row) {
            return Task::none();
        }
        self.panel.drop_row = None;
        match self.drag.as_ref().and_then(|d| d.local.clone()) {
            Some(target @ Target::Queue(..)) => self.update(Message::Lib(Lib::DropLeave(target))),
            _ => Task::none(),
        }
    }

    /// Something was dropped on the queue (or a queue row elsewhere).
    pub(super) fn queue_drop(&mut self, payload: Payload, target: Target) -> Task<Message> {
        let Target::Queue(to_list, to) = target else { return Task::none() };
        match payload {
            Payload::Queue { list, index, .. } => {
                // Moving down within one list: the row leaves its old place first.
                let dest = if list == to_list && to > index { to - 1 } else { to };
                if list == to_list && dest == index {
                    return Task::none();
                }
                if let Some(q) = &mut self.panel.demo_queue {
                    q.move_item(list, index, to_list, dest);
                    self.queue = q.snapshot();
                    return Task::none();
                }
                if let Some(task) = self.soloist_edit(Edit::Move { list, from: index, to_list, to: dest }) {
                    return task;
                }
                let core = self.core.clone();
                Task::perform(async move { core.queue_move(list, index, to_list, dest).await.map_err(err) }, Message::Done)
            }
            Payload::Tracks { uris, .. } => {
                let items = self.items_for(&uris);
                self.queue_insert(items, to_list, to)
            }
            Payload::Collection { kind, id, .. } => {
                if self.demo {
                    let (_, songs) = crate::demo::collection(kind, &id);
                    let items = songs.iter().filter_map(|t| spotidwid_core::web::to_item(spotidwid_core::web::entry_track(t), None)).collect();
                    return self.queue_insert(items, to_list, to);
                }
                let core = self.core.clone();
                Task::perform(async move { App::collection_uris(&core, kind, &id).await }, move |r| match r {
                    Ok(items) => Message::Panel(Pnl::Insert(items, to_list, to)),
                    Err(e) => Message::Lib(Lib::Applied(None, Err(e))),
                })
            }
        }
    }

    /// Puts songs into the queue at a place: added at the end of "Next in
    /// queue" first, then moved where they were dropped.
    fn queue_insert(&mut self, items: Vec<Item>, list: List, at: usize) -> Task<Message> {
        let n = items.len();
        if n == 0 {
            return Task::none();
        }
        if let Some(task) = self.remote_queue_add(items.iter().map(|i| i.uri.clone()).collect(), list == List::Queue && at == 0) {
            return task;
        }
        if !self.queue_editable() {
            self.toast("Set up playback on this computer to edit the queue.");
            return Task::none();
        }
        let msg = if n == 1 { "Added to queue".to_string() } else { format!("Added {n} songs to the queue") };
        let len = self.queue.queue.len();
        // Where each new song is before it moves: a move into "Next from"
        // takes it out of "Next in queue", so the next one shifts up.
        let moves: Vec<(usize, usize)> = match list {
            List::Queue if at >= len => Vec::new(),
            List::Queue => (0..n).map(|k| (len + k, at + k)).collect(),
            List::Context => (0..n).map(|k| (len, at + k)).collect(),
        };
        if self.demo {
            let q = self.panel.demo_queue.get_or_insert_with(Queue::default);
            if q.current().is_none() {
                let first = q.play_context(items, 0, None, None);
                self.queue = q.snapshot();
                return first.map(|item| self.demo_play(item)).unwrap_or_else(Task::none);
            }
            q.add(items);
            for (from, to) in moves {
                q.move_item(List::Queue, from, list, to);
            }
            self.queue = q.snapshot();
            self.toast(msg);
            return Task::none();
        }
        let start = self.queue.current.is_none();
        let core = self.core.clone();
        Task::perform(
            async move {
                // With nothing playing, adding starts the songs instead.
                core.queue_add(items, false).await.map_err(err)?;
                if !start {
                    for (from, to) in moves {
                        core.queue_move(List::Queue, from, list, to).await.map_err(err)?;
                    }
                }
                Ok(msg)
            },
            |r| Message::Lib(Lib::Applied(None, r)),
        )
    }

    fn save_queue(&mut self) -> Task<Message> {
        let q = &self.queue;
        let uris: Vec<String> = q.current.iter().chain(&q.queue).chain(&q.upcoming).map(|i| i.uri.clone()).collect();
        if uris.is_empty() || self.panel.save != Progress::Idle {
            return Task::none();
        }
        let name = format!("Queue · {}", chrono::Local::now().format("%b %-d"));
        let n = uris.len();
        if self.demo {
            let v = super::library::demo_playlist(format!("demoqueue{:013}", self.library.lists[0].len()), &name);
            // As long as a real save takes, so the button shows its spinner.
            self.panel.save = Progress::Busy;
            return Task::perform(tokio::time::sleep(Duration::from_millis(900)), move |_| Message::Panel(Pnl::Saved(Ok((v.clone(), n)))));
        }
        let Some(me) = self.known_me() else { return Task::none() };
        self.panel.save = Progress::Busy;
        let core = self.core.clone();
        Task::perform(
            async move {
                let p = core.web.create_playlist(&me, &name, "Saved from Spotidwid", false).await.map_err(err)?;
                let id = p["id"].as_str().unwrap_or_default().to_string();
                core.web.add_to_playlist(&id, &uris, None).await.map_err(err)?;
                Ok((p, n))
            },
            |r| Message::Panel(Pnl::Saved(r)),
        )
    }

    // --- Demo mode ------------------------------------------------------------

    /// Demo mode's next and previous, from its own queue. True when handled.
    pub(super) fn demo_skip(&mut self, action: Transport) -> Option<Task<Message>> {
        let q = self.panel.demo_queue.as_mut()?;
        let item = match action {
            Transport::Next => q.next(false),
            Transport::Previous => q.previous(),
            _ => return None,
        };
        self.queue = q.snapshot();
        Some(item.map(|i| self.demo_play(i)).unwrap_or_else(Task::none))
    }

    /// Demo mode has no engine to finish a song, so at its end this starts the next one,
    /// or the same one again on repeat one, and stops after the last.
    pub(super) fn demo_ended(&mut self) -> Option<Task<Message>> {
        if !self.demo || !self.player.playing {
            return None;
        }
        let duration = self.player.item.as_ref()?.duration_ms;
        if duration == 0 || self.position_ms() < duration {
            return None;
        }
        let q = self.panel.demo_queue.as_mut()?;
        q.repeat = self.player.repeat;
        let next = q.next(true);
        self.queue = q.snapshot();
        Some(match next {
            Some(item) => {
                let play = self.demo_play(item);
                // The sleep timer can stop at the end of the song in demo mode too.
                if self.ctl.sleep.mode == super::controls::Sleep::EndOfSong {
                    let old = self.player.clone();
                    self.player.playing = false;
                    self.sleep_song_ended();
                    return Some(Task::batch([play, self.after_player_change(&old)]));
                }
                play
            }
            None => {
                let old = self.player.clone();
                self.player.playing = false;
                self.player.position_ms = duration;
                self.after_player_change(&old)
            }
        })
    }

    fn demo_play(&mut self, item: Item) -> Task<Message> {
        self.set_cover_colors(crate::demo::palette_for(&item).to_vec());
        crate::demo::play(self, item, 0);
        self.panel_follow_song()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_of_the_lyrics_catches_up_when_it_shows_again() {
        let mut f = Follow { heights: vec![40.0; 10], ..Follow::default() };
        assert_eq!(f.line, None, "never scrolled");
        f.scroll(Some(3), true);
        assert_eq!((f.line, f.at()), (Some(Some(3)), Some(140.0)));
        // Scrolled by hand: the line it went to stays, so it moves on once the pause ends.
        f.paused_until = Some(Instant::now() + Duration::from_secs(4));
        f.scroll(Some(4), false);
        assert_eq!((f.line, f.at()), (Some(Some(3)), None));
        // New lyrics: it goes straight to the line, wherever it was.
        f.reset();
        assert_eq!(f.line, None);
        assert!(f.paused_until.is_none());
    }

    #[test]
    fn panel_is_narrower_in_small_windows() {
        assert_eq!(panel_width(1600.0), 340.0);
        assert_eq!(panel_width(1280.0), 320.0);
        assert_eq!(panel_width(900.0), 280.0);
    }

    #[test]
    fn demo_covers_get_their_own_big_picture() {
        assert_eq!(big_art("demo://cover/2"), "demo://cover/2/big");
        let url = "https://i.scdn.co/image/ab67616d00004851abcdef";
        assert_eq!(big_art(url), "https://i.scdn.co/image/ab67616d0000b273abcdef");
    }
}
