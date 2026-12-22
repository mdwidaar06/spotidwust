//! The panel on the right of the window (the queue, lyrics, or the song that
//! is playing) and the full-screen Now Playing view.
//!
//! The queue is the core's own, so all of it can be edited: drag rows to
//! reorder them (between "Next in queue" and the rest, too), drop songs,
//! albums or playlists in, remove, jump, clear, or save it as a playlist.
//! Demo mode keeps a real `Queue` here and edits it the same way.
//!
//! Synced lyrics follow the song: the line being sung lights up and glides
//! to the middle. Scrolling by hand pauses that for a moment; clicking a
//! line seeks to it.
//!
//! The full view can show a spectrum or an oscilloscope instead of the
//! lyrics, and the Now Playing panel has a small spectrum. Their frames run
//! only while one is on screen.
use super::library::{Lib, Payload, Target};
use super::{err, App, Message};
use crate::prefs::{Panel, VizStyle};
use crate::ui::progress::{Progress, RESULT_FOR};
use crate::view::{GAP, PLAYER_HEIGHT, TITLE_BAR};
use iced::advanced::text::Paragraph as _;
use iced::widget::operation::{self as op, AbsoluteOffset};
use iced::widget::scrollable::Viewport;
use iced::{Pixels, Size, Task};
use serde_json::Value;
use spotidwid_core::lyrics::Lyrics;
use spotidwid_core::queue::{Item, List, Queue};
use spotidwid_core::Transport;
use crate::ui::spring::Spring;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

// --- Geometry, shared with the view so scrolling lands exactly ------------------

/// Padding inside the right panel.
pub const PANEL_PAD: f32 = 8.0;
/// The panel's heading row.
pub const PANEL_HEAD: f32 = 44.0;
/// The line under the lyrics ("Lyrics from …").
pub const LYRICS_FOOT: f32 = 30.0;
/// A lyric line's padding (the line is a button you can click).
pub const LINE_PAD_X: f32 = 12.0;
pub const LINE_PAD_Y: f32 = 6.0;
pub const LINE_HEIGHT: f32 = 1.3;
/// The glide to the next line: a spring that keeps its speed when the next
/// line comes mid-glide, nearly there in about 0.4 s.
const GLIDE_STIFFNESS: f32 = 110.0;
const GLIDE_DAMPING: f32 = 21.0;
/// Each line further from the one being sung trails the glide by this much,
/// up to `TRAIL_LINES` lines away.
const TRAIL_STEP: f32 = 0.028;
const TRAIL_LINES: usize = 6;
/// Padding around the full-screen view and the gap between its two columns.
pub const FULL_PAD: f32 = 48.0;
pub const FULL_GAP: f32 = 56.0;
/// The Lyrics / Spectrum / Oscilloscope chips above the full view's right column, with their gap.
pub const FULL_TABS: f32 = 44.0;

/// Queue rows and headings have fixed heights, so only what is on screen is built.
pub const QUEUE_ROW: f32 = 52.0;
pub const QUEUE_HEAD: f32 = 40.0;
/// "Next from" lists this many songs, then "and N more".
pub const UPCOMING_MAX: usize = 1000;

/// The right panel is 280–340 px wide, narrower in small windows (as in the Tauri app).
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
        spotidwid_core::web::thumb(url, 640)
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

// --- State and messages ------------------------------------------------------------

/// What the right column of the full-screen view shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Lyrics,
    Spectrum,
    Scope,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Lyrics, Tab::Spectrum, Tab::Scope];
    pub fn label(self) -> &'static str {
        match self {
            Tab::Lyrics => "Lyrics",
            Tab::Spectrum => "Spectrum",
            Tab::Scope => "Oscilloscope",
        }
    }
}

const BANDS: usize = spotidwid_core::analysis::BANDS;
/// Points on the oscilloscope line.
pub const SCOPE_POINTS: usize = 128;

/// The visualisers' smoothed values. They step at 60 Hz like the Tauri app's
/// (twice per frame at 30 fps), so they move the same at any frame rate.
pub struct VizState {
    pub levels: [f32; BANDS],
    /// Peak caps: they hold for a moment, then fall faster and faster.
    pub peaks: [f32; BANDS],
    hold: [u8; BANDS],
    fall: [f32; BANDS],
    pub scope: [f32; SCOPE_POINTS],
    /// Not yet at rest: frames keep coming after a pause until everything has fallen.
    pub active: bool,
}

impl Default for VizState {
    fn default() -> Self {
        Self { levels: [0.0; BANDS], peaks: [0.0; BANDS], hold: [0; BANDS], fall: [0.0; BANDS], scope: [0.0; SCOPE_POINTS], active: false }
    }
}

impl VizState {
    /// One 60 Hz step towards a spectrum (0..1 per band) and scope points (-1..1).
    fn step(&mut self, spectrum: &[f32], points: Option<&[f32; SCOPE_POINTS]>) {
        for i in 0..BANDS {
            let target = spectrum.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            let l = self.levels[i];
            // Rise quickly, fall gently.
            self.levels[i] = if target > l { l + (target - l) * 0.6 } else { target.max(l - (l * 0.08).max(0.012)) };
            if self.levels[i] >= self.peaks[i] {
                self.peaks[i] = self.levels[i];
                self.hold[i] = 18;
                self.fall[i] = 0.0;
            } else if self.hold[i] > 0 {
                self.hold[i] -= 1;
            } else {
                self.fall[i] += 0.0016;
                self.peaks[i] = self.levels[i].max(self.peaks[i] - self.fall[i]);
            }
        }
        let (k, target) = match points {
            Some(p) => (0.55, *p),
            None => (0.18, [0.0; SCOPE_POINTS]),
        };
        for (p, t) in self.scope.iter_mut().zip(target) {
            *p += (t - *p) * k;
        }
        self.active = self.levels.iter().chain(&self.peaks).any(|v| *v > 0.002) || self.scope.iter().any(|v| v.abs() > 0.002);
    }
}

/// Averages the latest samples into the oscilloscope's points.
fn scope_points(samples: &[f32]) -> Option<[f32; SCOPE_POINTS]> {
    if samples.is_empty() {
        return None;
    }
    let n = samples.len();
    let mut out = [0.0; SCOPE_POINTS];
    for (i, p) in out.iter_mut().enumerate() {
        let a = i * n / SCOPE_POINTS;
        let b = ((i + 1) * n / SCOPE_POINTS).max(a + 1).min(n);
        *p = (samples[a..b].iter().sum::<f32>() / (b - a) as f32).clamp(-1.0, 1.0);
    }
    Some(out)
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
    /// "Ogg Vorbis · 320 kbps", for the Now Playing panel.
    pub quality: String,
    /// Demo mode keeps a real queue here and edits it in place.
    pub demo_queue: Option<Queue>,
    pub tab: Tab,
    pub viz: VizState,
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
            quality: String::new(),
            demo_queue: None,
            tab: Tab::Lyrics,
            viz: VizState::default(),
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
    pub lyrics: Lyrics,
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
/// width, and the glide that keeps the line being sung in the middle.
#[derive(Default)]
pub struct Follow {
    /// Each line's height for the size and width in `measured`.
    pub heights: Vec<f32>,
    pub measured: (f32, f32),
    /// Scroll position, and the glide under way.
    pub pos: f32,
    glide: Option<Spring>,
    last_frame: Option<Instant>,
    /// Recent positions while gliding, for the lines that trail behind.
    trail: VecDeque<(Instant, f32)>,
    /// The offset last sent to the scrollable (NaN: send on the next frame).
    pub sent: f32,
    /// Following pauses for a moment after a scroll by hand.
    pub paused_until: Option<Instant>,
    /// The line it last went to (None: not yet, or new lyrics since).
    pub line: Option<Option<usize>>,
}

impl Follow {
    /// Line heights at this size and width, measured the way the view lays
    /// them out, so the active line lands in the middle.
    fn measure(&mut self, lyrics: &Lyrics, geom: LyricsGeom) {
        if self.measured == (geom.size, geom.text_width) && self.heights.len() == lyrics.lines.len() {
            return;
        }
        self.measured = (geom.size, geom.text_width);
        self.heights = lyrics.lines.iter().map(|line| measure(&line.text, geom.size, geom.text_width) + LINE_PAD_Y * 2.0).collect();
    }

    /// Sets where to scroll to: the line `active` in the middle.
    fn scroll(&mut self, active: Option<usize>, snap: bool, motion: bool) {
        if self.paused_until.is_some_and(|t| Instant::now() < t) {
            return;
        }
        self.paused_until = None;
        self.line = Some(active);
        let target = match active {
            Some(i) if i < self.heights.len() => self.heights[..i].iter().sum::<f32>() + self.heights[i] / 2.0,
            _ => 0.0,
        };
        if snap || !motion {
            self.glide = None;
            self.trail.clear();
            self.pos = target;
        } else if (target - self.pos).abs() > 0.5 {
            match &mut self.glide {
                Some(spring) => spring.set(target),
                None => {
                    let mut spring = Spring::with(self.pos, GLIDE_STIFFNESS, GLIDE_DAMPING);
                    spring.set(target);
                    self.glide = Some(spring);
                    self.last_frame = None;
                }
            }
        }
        // Sent on the next frame, once the lyrics are on screen.
        self.sent = f32::NAN;
    }

    /// Gliding, waiting to be sent, or with lines still catching up.
    pub fn moving(&self) -> bool {
        self.glide.is_some() || self.pos != self.sent || self.trailing(Instant::now())
    }

    /// Some line still trails behind the glide.
    fn trailing(&self, now: Instant) -> bool {
        let horizon = Duration::from_secs_f32(TRAIL_STEP * TRAIL_LINES as f32);
        self.trail.iter().any(|&(t, p)| now.saturating_duration_since(t) <= horizon && (p - self.pos).abs() > 0.25)
    }

    /// One animation frame: where the scrollable goes now. By the clock, so
    /// a slow machine glides in the same time.
    fn frame(&mut self) -> f32 {
        let now = Instant::now();
        let dt = self.last_frame.map_or(1.0 / 60.0, |l| now.saturating_duration_since(l).as_secs_f32()).min(0.05);
        self.last_frame = Some(now);
        if let Some(spring) = &mut self.glide {
            spring.step(dt);
            self.pos = spring.value;
            // Close enough to a pixel: land.
            if (spring.value - spring.target).abs() < 0.3 && spring.velocity.abs() < 4.0 {
                self.pos = spring.target;
                self.glide = None;
                self.last_frame = None;
            }
        }
        self.trail.push_back((now, self.pos));
        let horizon = Duration::from_secs_f32(TRAIL_STEP * TRAIL_LINES as f32 + 0.1);
        // Keep one position older than the horizon to read back to.
        while self.trail.len() > 2 && self.trail.get(1).is_some_and(|&(t, _)| now.saturating_duration_since(t) > horizon) {
            self.trail.pop_front();
        }
        self.sent = self.pos;
        self.pos.max(0.0)
    }

    /// How far a line `away` lines from the one being sung trails behind
    /// the glide, in px (down while the lyrics move up).
    pub fn lag(&self, away: usize, now: Instant) -> f32 {
        let delay = away.min(TRAIL_LINES) as f32 * TRAIL_STEP;
        if delay == 0.0 || self.trail.is_empty() {
            return 0.0;
        }
        let then = now.checked_sub(Duration::from_secs_f32(delay)).unwrap_or(now);
        self.pos - position_at(&self.trail, then)
    }

    /// The scrollable moved. It reports every change, ours included: only a
    /// position we didn't send is the reader scrolling by hand.
    fn scrolled(&mut self, y: f32, max: f32) {
        if self.sent.is_nan() || (y - self.sent.clamp(0.0, max)).abs() <= 1.5 {
            return;
        }
        // Let the reader look around for a moment.
        self.paused_until = Some(Instant::now() + Duration::from_secs(4));
        self.glide = None;
        self.trail.clear();
        self.pos = y;
        self.sent = y;
    }

    /// New lyrics, or the same in a new place: measure again and follow at once.
    fn reset(&mut self) {
        self.heights.clear();
        self.trail.clear();
        self.paused_until = None;
        self.line = None;
    }
}

/// Where the glide was at `t`, from its recent positions (oldest first).
fn position_at(trail: &VecDeque<(Instant, f32)>, t: Instant) -> f32 {
    let mut before = trail.front().map_or(0.0, |&(_, p)| p);
    let mut last = None;
    for &(at, p) in trail {
        if at >= t {
            return match last {
                Some((t0, p0)) => {
                    let span = at.saturating_duration_since(t0).as_secs_f32();
                    let k = if span > 0.0 { t.saturating_duration_since(t0).as_secs_f32() / span } else { 1.0 };
                    p0 + (p - p0) * k
                }
                None => p,
            };
        }
        before = p;
        last = Some((at, p));
    }
    before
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
    LyricsScrolled(Surface, Viewport),
    SeekLine(u32),
    // Visualisers
    Tab(Tab),
    VizStyle(VizStyle),
}

impl From<Pnl> for Message {
    fn from(p: Pnl) -> Self {
        Message::Panel(p)
    }
}

impl App {
    /// The lyrics are on screen: the lyrics panel, or the full-screen view's Lyrics tab.
    pub fn lyrics_visible(&self) -> bool {
        if self.panel.full {
            self.panel.tab == Tab::Lyrics
        } else {
            self.prefs.panel == Some(Panel::Lyrics)
        }
    }

    /// The queue can be edited: playback runs on this computer.
    pub fn queue_editable(&self) -> bool {
        self.demo || self.auth.engine_ready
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
            Surface::Drawer => super::widget::lyrics_geom(),
        }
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
            LyricsGeom { size: 30.0, text_width: (column - LINE_PAD_X * 2.0).max(80.0), viewport: (body - FULL_PAD * 2.0 - FULL_TABS).max(80.0) }
        } else {
            let column = panel_width(w) - PANEL_PAD * 2.0;
            LyricsGeom { size: 20.0, text_width: (column - LINE_PAD_X * 2.0).max(80.0), viewport: (body - PANEL_PAD * 2.0 - PANEL_HEAD - LYRICS_FOOT).max(80.0) }
        }
    }

    pub fn panel_update(&mut self, message: Pnl) -> Task<Message> {
        match message {
            Pnl::Toggle(p) => {
                // From the full-screen view, any panel button returns to the window.
                let was_full = std::mem::take(&mut self.panel.full);
                self.panel.viz = VizState::default();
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
                self.panel.viz = VizState::default();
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
                let core = self.core.clone();
                return Task::perform(async move { core.queue_remove(list, index).await.map_err(err) }, Message::Done);
            }
            Pnl::Clear => {
                if let Some(q) = &mut self.panel.demo_queue {
                    q.clear_queue();
                    self.queue = q.snapshot();
                    return Task::none();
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
                    let position = self.position_ms();
                    let l = &mut self.panel.lyrics;
                    l.loading = false;
                    l.lyrics = lyrics;
                    l.panel.reset();
                    l.drawer.reset();
                    l.active = l.lyrics.active(position);
                    self.recentre_lyrics(true);
                }
            }
            Pnl::LyricsScrolled(s, v) => {
                let y = v.absolute_offset().y;
                let max = (v.content_bounds().height - v.bounds().height).max(0.0);
                self.panel.lyrics.follow_mut(s).scrolled(y, max);
            }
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
                self.panel.viz = VizState::default();
                // Back on the lyrics: fetch them if the song changed meanwhile, and centre the line.
                return self.panel_follow_song();
            }
            Pnl::VizStyle(style) => {
                self.prefs.viz_style = style;
                self.save_prefs();
            }
        }
        Task::none()
    }

    /// Frames per second the visualisers on screen need: 0 when none is
    /// showing, or when the music stopped and the bars have fallen.
    pub(super) fn viz_rate(&self) -> u64 {
        let fps = self.prefs.performance.viz_fps();
        let full = self.panel.full && self.panel.tab != Tab::Lyrics;
        // The panel's small spectrum is decoration, so Low leaves it out; a visualiser you picked still runs.
        let side = !self.panel.full && self.prefs.panel == Some(Panel::NowPlaying) && fps > 0;
        // Another device's audio never reaches the visualisers.
        let playing = self.player.playing && self.ctl.devices.remote.is_none();
        // In the mini player only its own visualiser shows, and only while music plays.
        let showing = if self.mini.open { self.mini.viz_showing() && playing } else { full || side };
        if !self.visible || !showing || !(playing || self.panel.viz.active) {
            return 0;
        }
        fps.max(30)
    }

    /// The Now Playing panel shows its spectrum (not at the Low performance setting).
    pub fn panel_spectrum(&self) -> bool {
        self.prefs.performance.viz_fps() > 0
    }

    /// A visualiser frame: 64 spectrum bands and the latest samples. Both empty
    /// when the music stopped, so everything falls back to rest.
    pub(super) fn viz_step(&mut self, spectrum: &[f32], samples: &[f32]) {
        let fps = self.viz_rate();
        if fps == 0 {
            return;
        }
        let points = scope_points(samples);
        for _ in 0..(60.0 / fps as f32).round().max(1.0) as usize {
            self.panel.viz.step(spectrum, points.as_ref());
        }
    }

    /// Leaving the full-screen view, or a new main window after closing to
    /// the tray, builds the window's lists again, scrolled to the top: put
    /// them back where they were (their rows are virtualised by those offsets).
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
        self.panel.quality = if settings.engine == "soloist" { "Soloist · plays on this computer".into() } else { format!("Ogg Vorbis · {} kbps · plays on this computer", settings.bitrate) };
        self.panel.lyrics.off = settings.lyrics_source == "off";
        Task::batch([self.want_lyrics(), self.want_art(), self.queue_covers(), self.widget_art()])
    }

    /// The big cover of the song playing, and of the next one, so the cover
    /// change to it never waits for (or shows a blurry stand-in of) its picture.
    fn want_art(&mut self) -> Task<Message> {
        if !(self.panel.full || self.prefs.panel == Some(Panel::NowPlaying)) {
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

    /// On every clock or visualiser tick while playing: light up the line
    /// being sung and glide it to the middle.
    pub(super) fn follow_lyrics(&mut self) -> Task<Message> {
        let shown = Surface::ALL.map(|s| self.lyrics_on_screen(s));
        if !shown.contains(&true) || !self.panel.lyrics.lyrics.synced() {
            return Task::none();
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
        Task::none()
    }

    /// The window changed size: lines wrap differently, so centre again.
    pub(super) fn lyrics_relayout(&mut self) -> Task<Message> {
        let geom = self.lyrics_geom();
        let l = &self.panel.lyrics;
        if !self.lyrics_visible() || l.lyrics.lines.is_empty() || l.panel.measured == (geom.size, geom.text_width) {
            return Task::none();
        }
        self.scroll_lyrics(Surface::Panel, true);
        Task::none()
    }

    /// Sets where the lyrics scroll to on `s`: the active line in the middle.
    fn scroll_lyrics(&mut self, s: Surface, snap: bool) {
        let geom = self.lyrics_geom_on(s);
        let motion = self.motion_on();
        let l = &mut self.panel.lyrics;
        let follow = match s {
            Surface::Panel => &mut l.panel,
            Surface::Drawer => &mut l.drawer,
        };
        follow.measure(&l.lyrics, geom);
        follow.scroll(l.active, snap, motion);
    }

    /// Every view of the lyrics on screen: the line being sung to the middle.
    fn recentre_lyrics(&mut self, snap: bool) {
        for s in Surface::ALL {
            if self.lyrics_shown(s) {
                self.scroll_lyrics(s, snap);
            }
        }
    }

    /// The lyrics are gliding or waiting to be sent somewhere: keep frames coming.
    pub fn lyrics_moving(&self) -> bool {
        Surface::ALL.into_iter().any(|s| self.lyrics_on_screen(s) && self.panel.lyrics.follow(s).moving())
    }

    /// One animation frame: move the lyrics along, in the panel and the drawer.
    pub(super) fn panel_frame(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        for s in Surface::ALL {
            if self.lyrics_on_screen(s) && self.panel.lyrics.follow(s).moving() {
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
            let v = serde_json::json!({ "id": format!("demoqueue{:013}", self.library.lists[0].len()), "uri": "", "name": name, "owner": { "id": "demo", "display_name": "Demo" }, "images": [] });
            // As long as a real save takes, so the button shows its spinner.
            self.panel.save = Progress::Busy;
            return Task::perform(tokio::time::sleep(Duration::from_millis(900)), move |_| Message::Panel(Pnl::Saved(Ok((v.clone(), n)))));
        }
        let Some(me) = self.me_id.clone() else {
            self.toast("Still loading your account, try again in a moment.");
            return Task::none();
        };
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

/// The height of a wrapped lyric line, laid out as the view will draw it.
fn measure(text: &str, size: f32, width: f32) -> f32 {
    type Paragraph = <iced::Renderer as iced::advanced::text::Renderer>::Paragraph;
    let p = Paragraph::with_text(iced::advanced::text::Text {
        content: text,
        bounds: Size::new(width, f32::INFINITY),
        size: Pixels(size),
        line_height: iced::widget::text::LineHeight::Relative(LINE_HEIGHT),
        font: crate::view::BOLD,
        align_x: iced::advanced::text::Alignment::Left,
        align_y: iced::alignment::Vertical::Top,
        shaping: iced::widget::text::Shaping::default(),
        wrapping: iced::widget::text::Wrapping::Word,
    });
    p.min_bounds().height.max(size * LINE_HEIGHT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_of_the_lyrics_catches_up_when_it_shows_again() {
        let mut f = Follow { heights: vec![40.0; 10], ..Follow::default() };
        assert_eq!(f.line, None, "never scrolled");
        f.scroll(Some(3), true, true);
        assert_eq!((f.line, f.pos), (Some(Some(3)), 140.0));
        // Scrolled by hand: the line it went to stays, so it moves on once the pause ends.
        f.paused_until = Some(Instant::now() + Duration::from_secs(4));
        f.scroll(Some(4), false, true);
        assert_eq!(f.line, Some(Some(3)));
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

    #[test]
    fn visualiser_rises_fast_and_settles_after_a_pause() {
        let mut v = VizState::default();
        let loud = [1.0; BANDS];
        v.step(&loud, None);
        assert!((v.levels[0] - 0.6).abs() < 1e-6, "rises 60% of the way in one step");
        for _ in 0..10 {
            v.step(&loud, None);
        }
        assert!(v.levels[0] > 0.99 && v.peaks[0] > 0.99);
        // The music stops: the bars fall, the caps hold for a moment, then all comes to rest.
        v.step(&[], None);
        assert!(v.levels[0] < 0.95 && v.peaks[0] > 0.99 && v.active);
        for _ in 0..600 {
            v.step(&[], None);
        }
        assert!(!v.active, "at rest, so the frames stop");
    }

    #[test]
    fn scope_points_average_the_samples() {
        let samples: Vec<f32> = (0..256).map(|i| if i % 2 == 0 { 1.0 } else { 0.0 }).collect();
        let points = scope_points(&samples).expect("points");
        assert!(points.iter().all(|v| (v - 0.5).abs() < 1e-6));
        assert!(scope_points(&[]).is_none());
    }

    #[test]
    fn long_lines_wrap_taller() {
        let short = measure("Hold the light", 20.0, 260.0);
        let long = measure("Hold the light a little longer than the morning wants to give it back to us", 20.0, 260.0);
        assert!(short >= 20.0 * LINE_HEIGHT - 0.5, "{short}");
        assert!(long > short * 1.8, "{long} vs {short}");
    }
}

