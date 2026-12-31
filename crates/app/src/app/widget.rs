//! The pop-out player (Ctrl Shift P): a small window of its own with the
//! song, the controls and the waveform, and a drawer that pulls down with
//! the queue or the lyrics. Its view is in view/widget.rs.
//!
//! The app runs as an iced daemon so it can have two windows. `App::window`
//! stays the main window and `Widget::id` is this one. Window events, keys
//! and drags are routed by window id in `App::subscription`, so nothing meant
//! for one window reaches the other.
//!
//! The window never resizes frame by frame: to open the drawer it grows
//! first and the drawer then slides out on a spring; to close it the drawer
//! slides back and the window shrinks after.
//!
//! On a Mac the same window also opens under the menu bar's icon, taller and
//! with the big cover (`Drawer::bar`). It closes when anything else is
//! clicked, always has the same size, and what's in it slides over the cover.
use super::library::{Crossing, Lib, Payload, Target};
use super::panel::LyricsGeom;
use super::saving::is_song;
use super::shown::Line;
use super::{glide, App, Message};
use crate::platform::Ext;
use crate::prefs::{DrawerTab, InterfaceSize, Prefs, WidgetPrefs};
use crate::ui::probe::{self, Area};
use crate::ui::spring::Spring;
use iced::keyboard::{key::Named, Key, Modifiers};
use iced::mouse::ScrollDelta;
use iced::widget::scrollable::Viewport;
use iced::{window, Point, Rectangle, Size, Subscription, Task};
use spotidwid_core::queue::{Item, List};
use spotidwid_core::Transport;
use std::time::{Duration, Instant};

// --- Sizes, shared with the view ----------------------------------------------------

/// Room around the card and the drawer for their shadows.
pub const MARGIN: f32 = 8.0;
/// The window's width.
pub const WIDTH: f32 = 380.0;
/// The card: cover, names, controls, waveform and the drawer's tabs.
pub const CARD: f32 = 148.0;
/// Between the card and the drawer.
pub const GAP: f32 = 8.0;
/// The window's height with the drawer out.
pub const EXPANDED: f32 = 520.0;
/// The drawer's height.
pub const DRAWER: f32 = EXPANDED - 2.0 * MARGIN - CARD - GAP;
/// Padding inside the drawer.
pub const DRAWER_PAD: f32 = 8.0;
/// The line under the lyrics ("Lyrics from …").
pub const DRAWER_FOOT: f32 = 26.0;
/// The height of the one under the menu bar's icon.
pub const BAR: f32 = 548.0;
/// Its padding, and the side of its big cover: the room for the queue and the lyrics, too.
pub const BAR_PAD: f32 = DRAWER_PAD * 2.0;
pub const STAGE: f32 = DRAWER - 2.0 * DRAWER_PAD;
/// A click on the icon takes the focus away, which closes it: it isn't opened again by the same click.
const SAME_CLICK: Duration = Duration::from_millis(350);
/// Lyrics in the drawer are a little smaller than in the panel.
pub const LYRICS_SIZE: f32 = 18.0;
/// Room kept free under the window for a taskbar when the drawer opens.
const SCREEN_MARGIN: f32 = 48.0;
/// If the system never reports the new size, the drawer comes out anyway.
const GROW_TIMEOUT: Duration = Duration::from_millis(250);
/// About how long the main window takes to come back from the mini player.
const MINI_EXIT: Duration = Duration::from_millis(400);

/// The window's height with the drawer in.
pub fn collapsed() -> f32 {
    CARD + 2.0 * MARGIN
}

/// Where the drawer's lyrics are drawn, for measuring them.
pub fn lyrics_geom(prefs: &Prefs) -> LyricsGeom {
    LyricsGeom::new(prefs, LYRICS_SIZE, WIDTH - 2.0 * MARGIN - 2.0 * DRAWER_PAD, DRAWER - 2.0 * DRAWER_PAD - DRAWER_FOOT)
}

/// The top right of the screen the main window is on. The window's size comes
/// in its own pixels, which the interface size makes larger or smaller.
fn corner(size: InterfaceSize) -> window::Position {
    fn at<const PERCENT: u16>(window: Size, screen: Size) -> Point {
        Point::new((screen.width - window.width * f32::from(PERCENT) / 100.0 - 24.0).max(0.0), 64.0)
    }
    window::Position::SpecificWith(match size {
        InterfaceSize::Small => at::<90>,
        InterfaceSize::Standard => at::<100>,
        InterfaceSize::Large => at::<110>,
        InterfaceSize::Larger => at::<125>,
    })
}

/// Where the menu bar's icon is, in points: its middle, the bar's lower edge, and the screen's two sides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Icon {
    pub middle: f32,
    pub below: f32,
    pub sides: (f32, f32),
}

/// The left upper corner of a window `width` wide under it: in the middle, but not over the screen's edge.
fn under(icon: Icon, width: f32) -> Point {
    let (left, right) = icon.sides;
    Point::new((icon.middle - width / 2.0).min(right - width).max(left), icon.below)
}

/// The window, sized for the drawer in or out.
pub fn settings(prefs: &WidgetPrefs, size: InterfaceSize, height: f32) -> window::Settings {
    #[allow(unused_mut)]
    let mut settings = window::Settings {
        size: Size::new(WIDTH, height),
        position: match prefs.position {
            Some((x, y)) if crate::platform::on_a_screen(x, y, WIDTH * size.scale()) => window::Position::Specific(Point::new(x, y)),
            _ => corner(size),
        },
        resizable: false,
        minimizable: false,
        decorations: false,
        transparent: true,
        level: if prefs.pinned { window::Level::AlwaysOnTop } else { window::Level::Normal },
        exit_on_close_request: false,
        icon: crate::platform::icon::picture(),
        ..window::Settings::default()
    };
    // A small tool window: no taskbar button of its own (not possible on Linux).
    #[cfg(target_os = "windows")]
    {
        settings.platform_specific.skip_taskbar = true;
    }
    settings
}

/// Where the drawer's queue shows in the window, pushed up by `hidden` px
/// while the drawer slides, and scrolled down by `offset`.
pub fn drawer_queue(bar: bool, hidden: f32, offset: f32) -> Area {
    let inset = MARGIN + DRAWER_PAD;
    let top = if bar { MARGIN + BAR_PAD } else { MARGIN + CARD + GAP + DRAWER_PAD } - hidden;
    Area { bounds: Rectangle::new(Point::new(inset, top), Size::new(WIDTH - 2.0 * inset, DRAWER - 2.0 * DRAWER_PAD)), offset }
}

/// Whether a drag's pointer is over the other window: `there` is the pointer
/// in that window's coordinates, `at` in its own. Where the two windows
/// overlap, the one in front has it.
pub fn over_other(at: Point, own: Size, there: Point, other: Size, other_in_front: bool) -> bool {
    let inside = |p: Point, s: Size| p.x >= 0.0 && p.y >= 0.0 && p.x < s.width && p.y < s.height;
    inside(there, other) && (other_in_front || !inside(at, own))
}

/// A wheel turn over the volume button: 5 % a notch, finer on a touchpad.
pub fn next_volume(volume: f64, delta: ScrollDelta) -> f64 {
    let notches = match delta {
        ScrollDelta::Lines { y, .. } => y,
        ScrollDelta::Pixels { y, .. } => y / 60.0,
    };
    (volume + f64::from(notches) * 0.05).clamp(0.0, 1.0)
}

// --- The drawer ------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The window is card-sized.
    Closed,
    /// The window is growing; the drawer waits until there is room.
    Growing,
    /// Out, or sliding out.
    Open,
    /// Sliding back; the window shrinks once it is in.
    Closing,
}

/// What the window has to do after the drawer changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    None,
    /// Grow to make room, then report `Wgt::Grown`.
    Grow,
    /// Shrink back to the card.
    Shrink,
}

#[derive(Debug, Clone, Copy)]
pub struct Drawer {
    /// The one under the menu bar's icon: there's always room.
    pub bar: bool,
    pub phase: Phase,
    pub tab: DrawerTab,
    /// How far out it is: 0 tucked under the card, 1 all the way down.
    pub slide: Spring,
}

impl Drawer {
    pub fn new(open: bool, tab: DrawerTab) -> Self {
        let v = if open { 1.0 } else { 0.0 };
        // Close to critically damped: a sheet that wobbles looks loose.
        Self { bar: false, phase: if open { Phase::Open } else { Phase::Closed }, tab, slide: Spring::with(v, 280.0, 31.0) }
    }

    /// Out (or on its way out).
    pub fn is_open(&self) -> bool {
        matches!(self.phase, Phase::Growing | Phase::Open)
    }

    /// Something still moves: keep frames coming.
    pub fn moving(&self) -> bool {
        self.phase == Phase::Closing || !self.slide.settled()
    }

    /// Pull it out on `tab`.
    pub fn open(&mut self, tab: DrawerTab, motion: bool) -> Effect {
        self.tab = tab;
        match self.phase {
            Phase::Closed if self.bar => {
                self.phase = Phase::Open;
                glide(motion, &mut self.slide, 1.0);
                Effect::None
            }
            Phase::Closed => {
                self.phase = Phase::Growing;
                Effect::Grow
            }
            // The window is still big: just turn around.
            Phase::Closing => {
                self.phase = Phase::Open;
                glide(motion, &mut self.slide, 1.0);
                Effect::None
            }
            Phase::Growing | Phase::Open => Effect::None,
        }
    }

    pub fn close(&mut self, motion: bool) -> Effect {
        match self.phase {
            Phase::Open if motion && (self.slide.value > 0.001 || !self.slide.settled()) => {
                self.phase = Phase::Closing;
                self.slide.set(0.0);
                Effect::None
            }
            Phase::Open | Phase::Growing => {
                self.phase = Phase::Closed;
                self.slide.snap(0.0);
                self.shrink()
            }
            Phase::Closed | Phase::Closing => Effect::None,
        }
    }

    pub fn toggle(&mut self, motion: bool) -> Effect {
        if self.is_open() {
            self.close(motion)
        } else {
            self.open(self.tab, motion)
        }
    }

    /// A tab: opens the drawer on it, switches to it, or closes the drawer
    /// when it is the tab showing.
    pub fn press_tab(&mut self, tab: DrawerTab, motion: bool) -> Effect {
        if self.is_open() && self.tab == tab {
            self.close(motion)
        } else {
            self.open(tab, motion)
        }
    }

    /// The window has room now: slide out. False if it wasn't waiting.
    pub fn grown(&mut self, motion: bool) -> bool {
        if self.phase != Phase::Growing {
            return false;
        }
        self.phase = Phase::Open;
        glide(motion, &mut self.slide, 1.0);
        true
    }

    /// One animation step.
    pub fn step(&mut self, dt: f32) -> Effect {
        self.slide.step(dt);
        if self.phase == Phase::Closing && self.slide.settled() {
            self.phase = Phase::Closed;
            return self.shrink();
        }
        Effect::None
    }

    fn shrink(&self) -> Effect {
        if self.bar { Effect::None } else { Effect::Shrink }
    }

    /// Motion turned off: straight to where it was going.
    pub fn snap(&mut self) -> Effect {
        self.slide.snap(self.slide.target);
        self.step(0.0)
    }

    /// The window height this phase needs.
    pub fn window_height(&self) -> f32 {
        if self.bar {
            BAR
        } else if self.phase == Phase::Closed {
            collapsed()
        } else {
            EXPANDED
        }
    }

    /// How far the drawer is pushed up out of sight, in px.
    pub fn hidden(&self) -> f32 {
        (1.0 - self.slide.value.clamp(0.0, 1.0)) * (DRAWER + GAP)
    }
}

// --- State and messages ------------------------------------------------------------

pub struct Widget {
    /// The window, while it is open.
    pub id: Option<window::Id>,
    pub focused: bool,
    /// Minimised by the system (show desktop): nothing of it is on screen.
    minimized: bool,
    /// Physical pixels in a logical one.
    pub scale: f32,
    pub drawer: Drawer,
    /// The play button's squash when pressed (no lean: it is the plain one).
    pub press: Spring,
    /// The drawer's queue: scroll position and visible height, for virtualisation.
    pub queue_offset: f32,
    pub queue_height: f32,
    pub hovered: Option<(List, usize)>,
    /// A drag began in this window: it follows this window's pointer.
    pub dragging: bool,
    /// Where the window is.
    position: Option<Point>,
    /// Where it was before it moved up to make room for the drawer.
    lifted: Option<Point>,
    /// The pop-out player was open before the one under the menu bar's icon: it comes back after.
    again: bool,
    /// When the one under the icon closed because something else was clicked.
    left: Option<Instant>,
}

impl Widget {
    pub fn new(prefs: &WidgetPrefs) -> Self {
        Self {
            id: None,
            focused: false,
            minimized: false,
            scale: 1.0,
            drawer: Drawer::new(prefs.drawer, prefs.tab),
            press: Spring::bouncy(1.0),
            queue_offset: 0.0,
            queue_height: DRAWER,
            hovered: None,
            dragging: false,
            position: prefs.position.map(|(x, y)| Point::new(x, y)),
            lifted: None,
            again: false,
            left: None,
        }
    }

    /// It's the one under the menu bar's icon, and open.
    pub fn in_bar(&self) -> bool {
        self.id.is_some() && self.drawer.bar
    }

    /// Open and not minimised.
    pub fn shown(&self) -> bool {
        self.id.is_some() && !self.minimized
    }

    /// A spring of its own is moving.
    pub fn moving(&self) -> bool {
        self.id.is_some() && (self.drawer.moving() || !self.press.settled())
    }

    /// The drawer is out on the lyrics.
    pub fn lyrics_shown(&self) -> bool {
        self.shown() && self.drawer.phase == Phase::Open && self.drawer.tab == DrawerTab::Lyrics
    }

    /// The drawer is out on the queue.
    pub fn queue_shown(&self) -> bool {
        self.shown() && self.drawer.phase == Phase::Open && self.drawer.tab == DrawerTab::Queue
    }
}

#[derive(Debug, Clone)]
pub enum Wgt {
    /// Open the pop-out player, or close it when it is open (Ctrl Shift P).
    Toggle,
    /// The menu bar's icon was clicked: open the player under it, or close it.
    Bar(Icon),
    /// Where the window is and the size of the screen it is on, asked for
    /// when the drawer opens.
    Room(Option<Point>, Option<Size>),
    /// An event of its window.
    Window(window::Event),
    /// A key pressed while it has the focus.
    Key(Key, Modifiers),
    Close,
    /// Where the window was as it closes (to open there next time).
    Shut(Option<Point>),
    /// Bring the main window forward.
    ShowMain,
    /// Keep it above other windows, or stop.
    Pin,
    /// Pressed on the card's background: move the window.
    Drag,
    /// The play button.
    Play,
    /// The add button: saves the song; once saved, opens Save in (in the main window).
    Save,
    /// Save in for this song, once the main window is back from the mini player.
    SaveIn(Box<Item>),
    /// A tab under the card.
    Tab(DrawerTab),
    /// The handle between the tabs, clicked.
    Handle,
    /// The handle pulled down (true) or up.
    Pull(bool),
    /// The window has grown: the drawer can come out.
    Grown,
    /// The wheel over the volume button.
    Volume(ScrollDelta),
    QueueScrolled(Viewport),
    Hover(List, usize),
    Leave(List, usize),
    /// A drag moved over a queue row in the drawer: past its middle (true), the drop goes below it.
    DragOver(List, usize, bool),
    /// A queue row in the drawer is being dragged.
    DragBegin(Payload, Point),
}

impl App {
    /// Each window's title.
    pub fn title(&self, window: window::Id) -> String {
        if self.widget.id == Some(window) && self.widget.drawer.bar {
            "Menu bar player · Spotidwid".into()
        } else if self.widget.id == Some(window) {
            "Pop-out player · Spotidwid".into()
        } else {
            "Spotidwid".into()
        }
    }

    /// Some window of the app is on screen: the main one, or the pop-out player.
    pub fn on_screen(&self) -> bool {
        self.visible || self.widget.shown()
    }

    pub(super) fn widget_update(&mut self, message: Wgt) -> Task<Message> {
        let motion = self.motion_on();
        match message {
            Wgt::Toggle => {
                if self.widget.in_bar() {
                    // Asked for from there: the pop-out player takes its place.
                    self.widget.again = true;
                    return self.close_widget();
                }
                return if self.widget.id.is_some() { self.close_widget() } else { self.open_widget() };
            }
            Wgt::Bar(icon) => {
                if self.widget.in_bar() {
                    return self.close_widget();
                }
                if self.widget.left.take().is_some_and(|at| at.elapsed() < SAME_CLICK) {
                    return Task::none();
                }
                return self.open_bar(icon);
            }
            Wgt::Room(at, screen) => {
                if let (Some(at), None, false) = (at, self.widget.lifted, self.widget.drawer.bar) {
                    self.widget.position = Some(at);
                }
                if self.widget.drawer.phase == Phase::Growing {
                    return self.grow(screen);
                }
            }
            Wgt::Window(event) => return self.widget_window(event),
            Wgt::Key(key, mods) => return self.widget_key(key, mods),
            Wgt::Close => return self.close_widget(),
            Wgt::Shut(at) => return self.shut_widget(at),
            Wgt::ShowMain => return self.show_main(),
            Wgt::Pin => {
                self.prefs.widget.pinned = !self.prefs.widget.pinned;
                self.save_prefs();
                if let Some(id) = self.widget.id {
                    let level = if self.prefs.widget.pinned { window::Level::AlwaysOnTop } else { window::Level::Normal };
                    return window::set_level(id, level);
                }
            }
            Wgt::Drag => {
                if let Some(id) = self.widget.id.filter(|_| !self.widget.drawer.bar) {
                    // Moved by hand: it stays where it is put, also when the drawer closes.
                    self.widget.lifted = None;
                    return window::drag(id);
                }
            }
            Wgt::Play => {
                if motion && self.player.item.is_some() {
                    self.widget.press.kick(-3.0);
                }
                return self.update(Message::Transport(Transport::Toggle));
            }
            Wgt::Save => return self.widget_save(),
            Wgt::SaveIn(item) => return self.save_in_main(*item),
            Wgt::Tab(tab) => {
                let effect = self.widget.drawer.press_tab(tab, motion);
                return self.after_drawer(effect);
            }
            Wgt::Handle => {
                let effect = self.widget.drawer.toggle(motion);
                return self.after_drawer(effect);
            }
            Wgt::Pull(down) => {
                let d = &mut self.widget.drawer;
                let effect = if down { d.open(d.tab, motion) } else { d.close(motion) };
                return self.after_drawer(effect);
            }
            Wgt::Grown => {
                if self.widget.drawer.grown(motion) {
                    return self.after_drawer(Effect::None);
                }
            }
            Wgt::Volume(delta) => {
                let v = next_volume(self.player.volume, delta);
                if (v - self.player.volume).abs() > 1e-4 {
                    return self.update(Message::VolumeCommit(v as f32));
                }
            }
            Wgt::QueueScrolled(v) => {
                self.widget.queue_offset = v.absolute_offset().y;
                self.widget.queue_height = v.bounds().height;
                return self.queue_covers();
            }
            Wgt::Hover(list, index) => {
                self.widget.hovered = Some((list, index));
                return self.queue_drag_over((list, index), index);
            }
            Wgt::Leave(list, index) => {
                // Leaving carries its own row: moving up, the next row's enter comes first.
                if self.widget.hovered == Some((list, index)) {
                    self.widget.hovered = None;
                }
                return self.queue_drag_leave((list, index));
            }
            Wgt::DragOver(list, index, below) => return self.queue_drag_over((list, index), index + below as usize),
            Wgt::DragBegin(payload, at) => {
                self.widget.dragging = true;
                let begin = self.update(Message::Lib(Lib::DragBegin(payload, at)));
                // The row under the pointer takes the drop from the start: its
                // hover can come in just before the drag does.
                let Some((list, index)) = self.widget.hovered else { return begin };
                let enter = self.update(Message::Lib(Lib::DropEnter(super::library::Target::Queue(list, index))));
                return Task::batch([begin, enter]);
            }
        }
        Task::none()
    }

    /// The interface size changed: the pop-out player is as many of its own
    /// pixels across as before, so its window grows or shrinks.
    pub(super) fn widget_rescaled(&self) -> Task<Message> {
        match self.widget.id {
            Some(id) => window::resize(id, Size::new(WIDTH, self.widget.drawer.window_height())),
            None => Task::none(),
        }
    }

    fn open_widget(&mut self) -> Task<Message> {
        let mut widget = Widget::new(&self.prefs.widget);
        let (id, open) = window::open(settings(&self.prefs.widget, self.prefs.interface_size, widget.drawer.window_height()));
        widget.id = Some(id);
        self.widget = widget;
        // Changes of its scale are reported, the one it starts with isn't.
        let open = open.then(window::scale_factor).map(|scale| Message::Widget(Wgt::Window(window::Event::Rescaled(scale))));
        let icon = window::run(id, |w| crate::platform::icon::sharpen(super::hwnd_of(w))).discard();
        // Lyrics, covers and the bigger cover for whatever it shows.
        Task::batch([open, icon, self.drawer_follow(), self.widget_art()])
    }

    /// The player under the menu bar's icon.
    fn open_bar(&mut self, icon: Icon) -> Task<Message> {
        // One small player at a time: the pop-out player makes room, and comes back after.
        let before = self.widget.id;
        let shut = match before {
            Some(id) => self.shut_widget_at(id, None),
            None => Task::none(),
        };
        let mut widget = Widget::new(&self.prefs.widget);
        widget.again = before.is_some();
        widget.drawer = Drawer { bar: true, ..Drawer::new(false, self.prefs.widget.tab) };
        let (id, open) = window::open(window::Settings {
            position: window::Position::Specific(under(icon, WIDTH * self.interface_scale())),
            level: window::Level::AlwaysOnTop,
            ..settings(&self.prefs.widget, self.prefs.interface_size, BAR)
        });
        widget.id = Some(id);
        self.widget = widget;
        let open = open.then(window::scale_factor).map(|scale| Message::Widget(Wgt::Window(window::Event::Rescaled(scale))));
        // In front of everything, with the keys: a click elsewhere then closes it.
        let front = window::run(id, crate::platform::screen::in_front).discard();
        Task::batch([shut.chain(open).chain(front).chain(window::gain_focus(id)), self.panel_follow_song()])
    }

    /// Closes the pop-out player, once its place is known: not every window
    /// manager reports moves.
    fn close_widget(&mut self) -> Task<Message> {
        let Some(id) = self.widget.id else { return Task::none() };
        window::position(id).map(|at| Message::Widget(Wgt::Shut(at)))
    }

    fn shut_widget(&mut self, at: Option<Point>) -> Task<Message> {
        let Some(id) = self.widget.id else { return Task::none() };
        if !self.widget.drawer.bar {
            return self.shut_widget_at(id, at);
        }
        if self.widget.dragging {
            self.drag = None;
        }
        let (again, left) = (self.widget.again, self.widget.left);
        self.widget = Widget { left, ..Widget::new(&self.prefs.widget) };
        let close = window::close(id);
        if again { Task::batch([close, self.open_widget()]) } else { close }
    }

    fn shut_widget_at(&mut self, id: window::Id, at: Option<Point>) -> Task<Message> {
        // Lifted for the drawer: next time it opens where it was before.
        if let Some(at) = self.widget.lifted.or(at) {
            self.prefs.widget.position = Some((at.x, at.y));
        }
        self.prefs.widget.drawer = self.widget.drawer.is_open();
        self.prefs.widget.tab = self.widget.drawer.tab;
        if self.widget.dragging {
            self.drag = None;
        }
        self.widget = Widget::new(&self.prefs.widget);
        self.save_prefs();
        window::close(id)
    }

    fn widget_window(&mut self, event: window::Event) -> Task<Message> {
        match event {
            window::Event::Moved(_) if self.widget.drawer.bar => {}
            window::Event::Moved(p) => {
                // Told in the window's own scaled pixels; kept in the screen's, as it is asked for.
                let p = Point::new(p.x * self.interface_scale(), p.y * self.interface_scale());
                self.widget.position = Some(p);
                // Not while it is lifted for the drawer: it goes back down after.
                if self.widget.lifted.is_none() {
                    self.prefs.widget.position = Some((p.x, p.y));
                }
            }
            window::Event::Resized(size) => {
                // A zero size is how Windows reports minimising.
                self.widget.minimized = size.width < 1.0 || size.height < 1.0;
                if size.height >= EXPANDED - 1.0 {
                    return self.update(Message::Widget(Wgt::Grown));
                }
            }
            window::Event::Rescaled(scale) => self.widget.scale = scale,
            window::Event::Focused => {
                self.widget.focused = true;
                self.widget.minimized = false;
            }
            window::Event::Unfocused if self.widget.in_bar() && self.widget.focused => {
                self.widget.left = Some(Instant::now());
                return self.shut_widget(None);
            }
            window::Event::Unfocused => self.widget.focused = false,
            window::Event::CloseRequested => return self.close_widget(),
            // Closed by the system.
            window::Event::Closed => {
                if self.widget.dragging {
                    self.drag = None;
                }
                self.widget = Widget::new(&self.prefs.widget);
            }
            _ => {}
        }
        Task::none()
    }

    /// The drawer changed: remember it, resize the window if needed, and
    /// fetch what it shows.
    fn after_drawer(&mut self, effect: Effect) -> Task<Message> {
        if !self.widget.drawer.bar {
            self.prefs.widget.drawer = self.widget.drawer.is_open();
        }
        self.prefs.widget.tab = self.widget.drawer.tab;
        Task::batch([self.drawer_effect(effect), self.drawer_follow()])
    }

    /// Lyrics and covers for the drawer, when it is out.
    fn drawer_follow(&mut self) -> Task<Message> {
        if self.widget.lyrics_shown() {
            return self.want_lyrics_on(&[super::panel::Surface::Drawer]);
        }
        if self.widget.queue_shown() {
            return self.queue_covers();
        }
        Task::none()
    }

    fn drawer_effect(&mut self, effect: Effect) -> Task<Message> {
        let Some(id) = self.widget.id else { return Task::none() };
        match effect {
            Effect::None => Task::none(),
            // First where it is and the screen it is on, to see whether there is room below.
            Effect::Grow => window::position(id).then(move |at| window::monitor_size(id).map(move |screen| Message::Widget(Wgt::Room(at, screen)))),
            Effect::Shrink => {
                let mut tasks = vec![window::resize(id, Size::new(WIDTH, collapsed()))];
                if let Some(at) = self.widget.lifted.take() {
                    tasks.push(window::move_to(id, at));
                }
                Task::batch(tasks)
            }
        }
    }

    /// Grows the window for the drawer. Too close to the bottom of the screen,
    /// it moves up first, and back down when the drawer closes.
    fn grow(&mut self, screen: Option<Size>) -> Task<Message> {
        let Some(id) = self.widget.id else { return Task::none() };
        let mut tasks = Vec::new();
        if let (Some(at), Some(screen), None) = (self.widget.position, screen, self.widget.lifted) {
            // The window's place is in the screen's pixels; its height and the
            // screen's own size come in the window's scaled ones.
            let scale = self.interface_scale();
            let room = screen.height * scale - SCREEN_MARGIN;
            if at.y + EXPANDED * scale > room {
                self.widget.lifted = Some(at);
                tasks.push(window::move_to(id, Point::new(at.x, (room - EXPANDED * scale).max(0.0))));
            }
        }
        tasks.push(window::resize(id, Size::new(WIDTH, EXPANDED)));
        tasks.push(Task::perform(tokio::time::sleep(GROW_TIMEOUT), |_| Message::Widget(Wgt::Grown)));
        Task::batch(tasks)
    }

    /// One animation frame for the pop-out player's springs.
    pub(super) fn widget_frame(&mut self, dt: f32) -> Task<Message> {
        if self.widget.id.is_none() {
            return Task::none();
        }
        self.widget.press.step(dt);
        let effect = self.widget.drawer.step(dt);
        self.drawer_effect(effect)
    }

    /// Motion turned off: everything of the pop-out player where it was going.
    pub(super) fn widget_settle(&mut self) -> Task<Message> {
        self.widget.press.snap(1.0);
        let effect = self.widget.drawer.snap();
        self.drawer_effect(effect)
    }

    /// The bigger cover for the card (the 64 px one looks soft at its size).
    pub(super) fn widget_art(&mut self) -> Task<Message> {
        if self.widget.id.is_none() {
            return Task::none();
        }
        let Some(url) = self.player.item.as_ref().and_then(|i| i.image.clone()) else { return Task::none() };
        self.card_cover(&url)
    }

    /// The add button: a song not saved yet is saved right here (the tick is
    /// all the answer it needs). Once saved, Save in opens where it lives: in
    /// the main window, above its player bar's add button.
    fn widget_save(&mut self) -> Task<Message> {
        let Some(item) = self.player.item.clone() else { return Task::none() };
        if is_song(&item.uri) && !self.liked_now() {
            return self.set_liked(vec![item], true, false);
        }
        if self.mini.open {
            // Save in needs the big window: out of the mini player first, and
            // the picker once the window has its size back.
            let back = self.show_main();
            let later = Task::perform(tokio::time::sleep(MINI_EXIT), move |_| Message::Widget(Wgt::SaveIn(Box::new(item))));
            return Task::batch([back, later]);
        }
        self.save_in_main(item)
    }

    /// Save in, in the main window above its player bar's add button.
    fn save_in_main(&mut self, item: Item) -> Task<Message> {
        let at = self.player_add_button();
        let show = self.external(Ext::Show);
        Task::batch([show, self.open_save_in(vec![item], at)])
    }

    /// The whole app: the main window to the front, and out of the mini player.
    fn show_main(&mut self) -> Task<Message> {
        let show = self.external(Ext::Show);
        // A main window opened afresh (closed to the tray where windows can't
        // hide) comes back as the big window too, not the mini player.
        self.reopen_mini = false;
        if self.mini.open {
            return Task::batch([show, self.mini_update(super::Mini::Toggle)]);
        }
        show
    }

    /// Roughly where the main window's player bar has its add button: the
    /// right end of the bar's left part (three tenths of the bar).
    fn player_add_button(&self) -> Point {
        use crate::ui::theme::{S3, S4};
        let bar = crate::view::bar_rect(self.window_size);
        let inner = bar.width - 2.0 * S3 - 2.0 * S4;
        Point::new(bar.x + S3 + inner * 0.3 - 16.0, bar.center_y())
    }

    /// Keys pressed while the pop-out player has the focus: playback, as in
    /// the main window, and its drawer. Nothing reaches the main window.
    fn widget_key(&mut self, key: Key, mods: Modifiers) -> Task<Message> {
        if let Some(task) = self.player_key(&key, mods) {
            return task;
        }
        let ctrl = mods.command();
        let motion = self.motion_on();
        match key.as_ref() {
            Key::Named(Named::Space) if !ctrl => return self.update(Message::Widget(Wgt::Play)),
            Key::Named(Named::Escape) => {
                if self.widget.dragging && self.drag.take().is_some() {
                    return Task::none();
                }
                if self.widget.in_bar() && !self.widget.drawer.is_open() {
                    return self.close_widget();
                }
                let effect = self.widget.drawer.close(motion);
                return self.after_drawer(effect);
            }
            Key::Character(c) if ctrl => match c {
                "q" | "Q" if mods.shift() => return self.update(Message::Widget(Wgt::Tab(DrawerTab::Queue))),
                "l" | "L" if mods.shift() => return self.update(Message::Widget(Wgt::Tab(DrawerTab::Lyrics))),
                "p" | "P" if mods.shift() => return self.close_widget(),
                _ => {}
            },
            _ => {}
        }
        Task::none()
    }

    /// A drag began. With the pop-out player open, ask where both windows are
    /// (and, for a drag from the pop-out player, where the main window's
    /// playlists are), so the drag can be dropped in the other window.
    /// Wayland doesn't tell windows where they are: there it stays in its own.
    pub(super) fn ask_crossing(&self) -> Task<Message> {
        let (Some(main), Some(widget)) = (self.window, self.widget.id) else { return Task::none() };
        let sidebar = self.widget.dragging && !self.mini.open;
        window::position(main).then(move |m| {
            window::position(widget).then(move |w| {
                if sidebar {
                    probe::scroll_area(super::panel::sidebar_id()).map(move |s| Message::Lib(Lib::Crossing(m, w, s)))
                } else {
                    Task::done(Message::Lib(Lib::Crossing(m, w, None)))
                }
            })
        })
    }

    /// The pointer moved during a drag. Over the other window, the place
    /// under it there is found by position (that window sees no pointer while
    /// the button is held); back over its own window, its rows say.
    pub(super) fn drag_across(&mut self) {
        let from_widget = self.widget.dragging;
        let widget_size = Size::new(WIDTH, self.widget.drawer.window_height());
        let Some(d) = &self.drag else { return };
        let Some(c) = d.cross else { return };
        let (own, other, own_size, other_size) = if from_widget { (c.widget, c.main, widget_size, self.window_size) } else { (c.main, c.widget, self.window_size, widget_size) };
        // The windows' places are in the screen's pixels, the pointer in its
        // window's own, which the interface size scales (the Winamp player's never).
        let main_scale = if self.mini.open { 1.0 } else { self.interface_scale() };
        let (own_scale, other_scale) = if from_widget { (self.interface_scale(), main_scale) } else { (main_scale, self.interface_scale()) };
        let there = Point::new((own.x + d.at.x * own_scale - other.x) / other_scale, (own.y + d.at.y * own_scale - other.y) / other_scale);
        let showing = if from_widget { self.visible } else { self.widget.shown() };
        // The pinned pop-out player stays in front of the main window.
        let over = showing && over_other(d.at, own_size, there, other_size, !from_widget && self.prefs.widget.pinned);
        let target = match (over, from_widget) {
            (false, _) => None,
            (true, true) => self.main_target_at(there, c),
            (true, false) => self.widget_target_at(there),
        };
        let Some(d) = &mut self.drag else { return };
        d.across = over.then_some(there);
        d.target = if over { target } else { d.local.clone() };
    }

    /// Dragged from the pop-out player over the main window: Liked Songs or
    /// one of your playlists in the sidebar.
    fn main_target_at(&self, at: Point, c: Crossing) -> Option<Target> {
        if self.mini.open {
            return None;
        }
        let list = c.sidebar?;
        let y = list.content_y(at)?;
        let p = match *self.library.side.get(self.sidebar_cells().at(at.x - list.bounds.x, y, list.bounds.width))? {
            Line::Liked => return Some(Target::Liked),
            Line::Entry { at, .. } => self.library.playlists().get(at)?,
            Line::Folder { .. } => return None,
        };
        self.editable_playlists().any(|e| e.id == p.id).then(|| Target::Playlist(p.id.clone()))
    }

    /// Dragged from the main window over the pop-out player: the row of the
    /// drawer's queue under the pointer, or anywhere else, the end of the queue.
    fn widget_target_at(&self, at: Point) -> Option<Target> {
        if !self.queue_editable() {
            return None;
        }
        if self.widget.queue_shown() {
            let area = drawer_queue(self.widget.drawer.bar, self.widget.drawer.hidden(), self.widget.queue_offset);
            if let Some(target) = area.content_y(at).and_then(|y| crate::view::queue_drop_at(self, y)) {
                return Some(target);
            }
        }
        Some(Target::Queue(List::Queue, self.queue.queue.len()))
    }

    /// The pop-out player's own window events, while it is open.
    pub(super) fn widget_subscription(&self) -> Option<Subscription<Message>> {
        self.widget.id?;
        Some(window::events().with(self.widget.id).filter_map(|(widget, (id, event))| (Some(id) == widget).then_some(Message::Widget(Wgt::Window(event)))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(d: &mut Drawer) -> Effect {
        let mut last = Effect::None;
        for _ in 0..240 {
            let e = d.step(1.0 / 60.0);
            if e != Effect::None {
                last = e;
            }
        }
        last
    }

    #[test]
    fn the_drawer_fits_under_the_card() {
        assert_eq!(collapsed() + GAP + DRAWER, EXPANDED);
        const { assert!(DRAWER > 300.0, "room for a few queue rows") };
        let g = lyrics_geom(&Prefs::default());
        assert!(g.viewport > 250.0 && g.text_width > 280.0, "{g:?}");
        assert!(g.text_width < WIDTH - 2.0 * MARGIN);
    }

    #[test]
    fn opening_grows_the_window_then_slides_out() {
        let mut d = Drawer::new(false, DrawerTab::Queue);
        assert_eq!(d.window_height(), collapsed());
        assert_eq!(d.hidden(), DRAWER + GAP, "tucked away");
        assert_eq!(d.open(DrawerTab::Lyrics, true), Effect::Grow);
        assert_eq!((d.phase, d.tab), (Phase::Growing, DrawerTab::Lyrics));
        assert_eq!(d.window_height(), EXPANDED);
        assert!(!d.moving(), "nothing slides before the window has room");
        assert!(d.grown(true));
        assert!(!d.grown(true), "a second report changes nothing");
        assert!(d.moving());
        assert_eq!(settle(&mut d), Effect::None);
        assert_eq!(d.phase, Phase::Open);
        assert!(d.hidden() < 0.5);
    }

    #[test]
    fn under_the_menu_bar_it_keeps_its_size_and_stays_on_the_screen() {
        let mut d = Drawer { bar: true, ..Drawer::new(false, DrawerTab::Queue) };
        assert_eq!((d.press_tab(DrawerTab::Lyrics, true), d.phase, d.window_height()), (Effect::None, Phase::Open, BAR));
        assert_eq!((settle(&mut d), d.press_tab(DrawerTab::Lyrics, true)), (Effect::None, Effect::None));
        assert_eq!((settle(&mut d), d.phase, d.window_height()), (Effect::None, Phase::Closed, BAR));
        let icon = |middle| Icon { middle, below: 25.0, sides: (0.0, 1440.0) };
        assert_eq!(under(icon(800.0), 380.0), Point::new(610.0, 25.0));
        assert_eq!((under(icon(1400.0), 380.0).x, under(icon(10.0), 380.0).x), (1060.0, 0.0));
        let q = drawer_queue(true, 0.0, 0.0).bounds;
        assert!(q.y + q.height < BAR - 170.0, "the controls have their room");
    }

    #[test]
    fn closing_slides_back_then_shrinks_the_window() {
        let mut d = Drawer::new(true, DrawerTab::Queue);
        assert_eq!(d.close(true), Effect::None);
        assert_eq!(d.phase, Phase::Closing);
        assert_eq!(d.window_height(), EXPANDED, "still big while it slides");
        assert_eq!(settle(&mut d), Effect::Shrink);
        assert_eq!(d.phase, Phase::Closed);
        assert_eq!(d.window_height(), collapsed());
        assert_eq!(d.close(true), Effect::None);
    }

    #[test]
    fn without_motion_it_is_instant() {
        let mut d = Drawer::new(false, DrawerTab::Queue);
        assert_eq!(d.open(DrawerTab::Queue, false), Effect::Grow);
        assert!(d.grown(false));
        assert!(!d.moving());
        assert_eq!(d.hidden(), 0.0);
        assert_eq!(d.close(false), Effect::Shrink);
        assert_eq!(d.phase, Phase::Closed);
    }

    #[test]
    fn tabs_switch_or_close() {
        let mut d = Drawer::new(true, DrawerTab::Queue);
        assert_eq!(d.press_tab(DrawerTab::Lyrics, true), Effect::None);
        assert_eq!((d.phase, d.tab), (Phase::Open, DrawerTab::Lyrics));
        // The tab showing closes it.
        d.slide.snap(1.0);
        assert_eq!(d.press_tab(DrawerTab::Lyrics, true), Effect::None);
        assert_eq!(d.phase, Phase::Closing);
        // Reopened while it slides back: it turns around, the window stays big.
        assert_eq!(d.press_tab(DrawerTab::Queue, true), Effect::None);
        assert_eq!((d.phase, d.tab), (Phase::Open, DrawerTab::Queue));
        assert_eq!(settle(&mut d), Effect::None);
        assert!(d.hidden() < 0.5);
    }

    #[test]
    fn closing_before_the_window_grew_shrinks_it_back() {
        let mut d = Drawer::new(false, DrawerTab::Lyrics);
        assert_eq!(d.toggle(true), Effect::Grow);
        assert_eq!(d.toggle(true), Effect::Shrink);
        assert_eq!(d.phase, Phase::Closed);
        assert!(!d.grown(true), "a late size report doesn't open it");
    }

    #[test]
    fn a_drawer_already_in_closes_at_once() {
        // Out but not yet moved (e.g. the window just grew): nothing to slide.
        let mut d = Drawer::new(false, DrawerTab::Queue);
        d.open(DrawerTab::Queue, true);
        d.phase = Phase::Open;
        assert_eq!(d.close(true), Effect::Shrink);
    }

    #[test]
    fn motion_off_finishes_a_slide() {
        let mut d = Drawer::new(true, DrawerTab::Queue);
        d.close(true);
        d.step(1.0 / 60.0);
        assert_eq!(d.snap(), Effect::Shrink);
        assert_eq!(d.phase, Phase::Closed);
    }

    #[test]
    fn a_drag_is_over_the_other_window_only_where_it_shows() {
        let main = Size::new(1280.0, 820.0);
        let pop = Size::new(WIDTH, collapsed());
        // Off the main window's right edge, onto the pop-out player beside it.
        assert!(over_other(Point::new(1300.0, 50.0), main, Point::new(20.0, 50.0), pop, false));
        // Still inside the main window, which is in front: not across.
        assert!(!over_other(Point::new(1200.0, 50.0), main, Point::new(20.0, 50.0), pop, false));
        // The pinned pop-out player is in front of the main window.
        assert!(over_other(Point::new(1200.0, 50.0), main, Point::new(20.0, 50.0), pop, true));
        // Past the pop-out player's bottom edge.
        assert!(!over_other(Point::new(1300.0, 400.0), main, Point::new(20.0, collapsed() + 1.0), pop, true));
    }

    #[test]
    fn the_drawer_queue_sits_under_the_card() {
        let q = drawer_queue(false, 0.0, 0.0);
        assert_eq!(q.bounds.y, MARGIN + CARD + GAP + DRAWER_PAD);
        assert!((q.bounds.y + q.bounds.height - (EXPANDED - MARGIN - DRAWER_PAD)).abs() < 0.01, "ends at the drawer's padding");
        assert_eq!(q.content_y(Point::new(WIDTH / 2.0, q.bounds.y + 10.0)), Some(10.0));
        // Scrolled, and pushed up while it slides.
        let q = drawer_queue(false, 30.0, 100.0);
        assert_eq!(q.content_y(Point::new(WIDTH / 2.0, MARGIN + CARD + GAP + DRAWER_PAD - 30.0)), Some(100.0));
        assert_eq!(q.content_y(Point::new(WIDTH / 2.0, MARGIN + CARD - 40.0)), None, "the card isn't the queue");
    }

    #[test]
    fn the_wheel_moves_the_volume_in_steps() {
        let v = next_volume(0.5, ScrollDelta::Lines { x: 0.0, y: 1.0 });
        assert!((v - 0.55).abs() < 1e-9);
        let v = next_volume(0.5, ScrollDelta::Lines { x: 0.0, y: -2.0 });
        assert!((v - 0.4).abs() < 1e-9);
        assert_eq!(next_volume(0.98, ScrollDelta::Lines { x: 0.0, y: 3.0 }), 1.0);
        assert_eq!(next_volume(0.02, ScrollDelta::Pixels { x: 0.0, y: -120.0 }), 0.0);
    }

    #[test]
    fn the_window_opens_where_it_was() {
        // A place that even a small screen has, as on GitHub's Windows machines.
        let prefs = WidgetPrefs { position: Some((120.0, 40.0)), pinned: false, ..WidgetPrefs::default() };
        let s = settings(&prefs, InterfaceSize::Standard, collapsed());
        assert!(matches!(s.position, window::Position::Specific(p) if p == Point::new(120.0, 40.0)));
        assert_eq!(s.level, window::Level::Normal);
        assert_eq!(s.size, Size::new(WIDTH, collapsed()));
        assert!(!s.resizable && !s.decorations && s.transparent && !s.exit_on_close_request);
        let s = settings(&WidgetPrefs::default(), InterfaceSize::Standard, EXPANDED);
        assert_eq!(s.level, window::Level::AlwaysOnTop);
        assert!(matches!(s.position, window::Position::SpecificWith(_)));
        // It is on the screen whatever the interface size: 24 px from its right edge.
        for size in InterfaceSize::ALL {
            let window::Position::SpecificWith(place) = corner(size) else { panic!("{size:?}") };
            let at = place(Size::new(WIDTH, EXPANDED), Size::new(1600.0, 1000.0));
            assert!((at.x + WIDTH * size.scale() - 1576.0).abs() < 0.01, "{size:?}: {at:?}");
        }
        // Only Windows says which screens there are.
        #[cfg(windows)]
        {
            let gone = WidgetPrefs { position: Some((90_000.0, 40.0)), ..WidgetPrefs::default() };
            assert!(matches!(settings(&gone, InterfaceSize::Standard, collapsed()).position, window::Position::SpecificWith(_)), "that screen is gone");
        }
    }
}
