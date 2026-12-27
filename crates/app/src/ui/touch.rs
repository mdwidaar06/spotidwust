//! Touch: the window's fingers turned into what the interface already knows.
//!
//! [`layer`] sits at the root of each window and owns every touch. A finger
//! that lifts again where it went down is a click there, with a soft ripple
//! under it. One that moves scrolls whatever list is under it, the content
//! following the finger, and a flick carries on with momentum and eases to a
//! stop (the lists' rubber band takes over at their ends). Held still for a
//! moment, it presses what it's on. On a song (anything with a menu or that
//! can be dragged: see `grab`) a longer hold picks it up: move to drag it, or
//! let go to open its menu. Sliders, the seek bar and the player bar take
//! touches straight away ([`direct`]); covers and the player's song can be
//! swiped sideways to skip ([`swipe`]). A small window is moved by its empty
//! space, and a dial without a track turns up and down ([`Zone`]).
//!
//! The widgets inside only ever see the mouse: a press, a move, a release,
//! a right click or a wheel turn in pixels. After a touch the pointer is
//! gone rather than left hovering where the finger was. Windows also turns
//! touches into mouse clicks of its own; those are dropped, so a tap never
//! counts twice.
//!
//! Which kind of place a finger lands on is asked of the widgets under it
//! when it goes down: they [`claim`] the touch, the innermost one winning.
use crate::ui::spring::Spring;
use iced::advanced::layout::Layout;
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::{keyboard, touch, window, Background, Border, Color, Element, Event, Point, Rectangle, Vector};
use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// How far a finger moves before it is scrolling rather than pressing.
pub const SLOP: f32 = 10.0;
/// A finger held still this long presses what it's on.
pub const PRESS_DELAY: Duration = Duration::from_millis(140);
/// Held this long on a song, it picks the song up.
pub const LONG_PRESS: Duration = Duration::from_millis(500);
/// A second tap this soon and this close is a double tap on the first one's spot.
const DOUBLE_TAP: Duration = Duration::from_millis(320);
const DOUBLE_TAP_REACH: f32 = 28.0;
/// The finger's speed is taken over its last moments.
const VELOCITY_WINDOW: Duration = Duration::from_millis(90);
/// A finger that stopped this long before lifting has no speed left.
const STILL_BEFORE_LIFT: Duration = Duration::from_millis(60);
/// A flick slower than this just stops; faster than the cap is capped (px/s).
const FLING_MIN: f32 = 150.0;
const FLING_MAX: f32 = 7000.0;
/// How fast a flick eases off: its speed falls by e every `FLING_TAU` seconds,
/// so it travels its starting speed times this in all.
const FLING_TAU: f32 = 0.42;
/// A flick slower than this has stopped (px/s).
const FLING_STOP: f32 = 18.0;
/// A finger landing on a flick faster than this stops it, and does nothing else.
const FLING_CATCH: f32 = 80.0;
/// A swipe this far, or a flick this fast, skips.
const SWIPE_COMMIT: f32 = 64.0;
const SWIPE_FLICK: f32 = 450.0;
/// A dial's finger counts for this many times its way: 200 px from silent to full.
const DIAL_GAIN: f32 = 6.0;
/// Touches this soon after the last one are the system's own mouse copies.
const ECHO: Duration = Duration::from_millis(500);
/// The wheel button, held this long or moved this far while down, scrolls
/// until it's let go. A short click scrolls until the next one.
const WHEEL_HELD: Duration = Duration::from_millis(250);
const WHEEL_MOVED: f32 = 24.0;

fn was_held(down: Duration, from: Point, to: Option<Point>) -> bool {
    down >= WHEEL_HELD || to.is_none_or(|to| from.distance(to) >= WHEEL_MOVED)
}

/// What a finger landed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    /// The usual: tap, press or scroll.
    Plain,
    /// A song or card that can be dragged and has a menu: a long hold picks it up.
    Grab,
    /// Straight through: the press now, every move, the release (sliders, the player bar).
    Direct,
    /// Sideways drags swipe this widget (its token); up and down still scroll.
    Swipe(u64),
    /// A window's empty space: a drag moves it, from where the finger landed.
    /// With `menu`, a long hold opens the menu there.
    Handle { menu: bool },
    /// A knob without a track: up is more, down is less.
    Dial,
}

/// What the gestures ask of the interface, in order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Out {
    /// The pointer is at this point (where a press is about to land).
    Hover(Point),
    /// The left button goes down here.
    Press(Point),
    /// The left button comes up here: a click on what it went down on.
    Release(Point),
    /// The press is called off: the pointer goes, then the button comes up.
    Cancel,
    /// The pointer moves here (holding the button, after a press).
    Move(Point),
    /// A right click here: the menu.
    Context(Point),
    /// A wheel turn of `delta` pixels at `at`; the content moves with it.
    Scroll { at: Point, delta: Vector },
    /// Swipe widget `token` is pulled `dx` pixels sideways.
    Swipe { token: u64, dx: f32 },
    /// The swipe let go: -1 to the left (next), 1 to the right (back), 0 neither.
    SwipeEnd { token: u64, commit: i8 },
    /// The finger is gone and so is the pointer.
    Leave,
    /// The same, a moment later: a dragged song is dropped where the pointer
    /// is, so it stays there until the drop is done.
    LeaveSoon,
    /// A ripple under a tap or press.
    Ripple(Point),
    /// A ring that says a long hold picked something up.
    Ring(Point),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Axis {
    X,
    Y,
}

impl Axis {
    fn of(v: Vector) -> Axis {
        if v.x.abs() > v.y.abs() * 1.15 {
            Axis::X
        } else {
            Axis::Y
        }
    }

    fn keep(self, v: Vector) -> Vector {
        match self {
            Axis::X => Vector::new(v.x, 0.0),
            Axis::Y => Vector::new(0.0, v.y),
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Phase {
    Idle,
    /// Down, not pressing yet: it may still turn out to be a scroll.
    Pending { start: Point, t0: Instant, zone: Zone, catch: bool },
    /// Held still: the button is down where it landed.
    Pressed { start: Point, t0: Instant, zone: Zone },
    /// Held long on a song: it moves the song, or opens its menu if let go.
    Held { start: Point, moved: bool },
    /// Held long where only a menu is: it opens when let go.
    Menu { start: Point },
    /// Moving a list, along one axis.
    Scrolling { anchor: Point, last: Point, axis: Axis },
    /// Turning a dial up or down.
    Turning { anchor: Point, last: f32 },
    /// Pulling a swipe widget sideways.
    Swiping { token: u64, start: f32 },
    /// Straight through to the widget.
    Direct { start: Point, moved: bool },
}

#[derive(Debug, Clone, Copy)]
struct Fling {
    at: Point,
    velocity: Vector,
    last: Instant,
}

/// One finger's gestures. The first finger down is followed; others are
/// ignored until it lifts.
#[derive(Debug)]
pub struct Gestures {
    finger: Option<u64>,
    phase: Phase,
    samples: VecDeque<(Instant, Point)>,
    fling: Option<Fling>,
    last_tap: Option<(Instant, Point)>,
}

impl Default for Gestures {
    fn default() -> Self {
        Gestures { finger: None, phase: Phase::Idle, samples: VecDeque::new(), fling: None, last_tap: None }
    }
}

impl Gestures {
    /// A finger went down on `zone`.
    pub fn down(&mut self, finger: u64, at: Point, now: Instant, zone: Zone) -> Vec<Out> {
        let mut out = Vec::new();
        if let Some(followed) = self.finger {
            // A press that moves the window hands the finger to the system,
            // which may not say when it lifts.
            let gone = followed == finger || matches!(self.phase, Phase::Pressed { zone: Zone::Handle { .. }, .. });
            if !gone {
                return out;
            }
            out = self.lost(followed);
        }
        self.finger = Some(finger);
        self.samples.clear();
        self.samples.push_back((now, at));
        // A finger on a moving list stops it, and that's all it does.
        let catch = self.fling.take().is_some_and(|f| f.velocity.x.hypot(f.velocity.y) > FLING_CATCH);
        if zone == Zone::Direct {
            self.phase = Phase::Direct { start: at, moved: false };
            out.extend([Out::Hover(at), Out::Press(at)]);
            return out;
        }
        self.phase = Phase::Pending { start: at, t0: now, zone, catch };
        out
    }

    /// The finger moved.
    pub fn moved(&mut self, finger: u64, at: Point, now: Instant) -> Vec<Out> {
        if self.finger != Some(finger) {
            return Vec::new();
        }
        self.sample(now, at);
        match self.phase {
            Phase::Idle => Vec::new(),
            Phase::Pending { start, zone, .. } | Phase::Pressed { start, zone, .. } => {
                let travel = at - start;
                if travel.x.hypot(travel.y) <= SLOP {
                    return Vec::new();
                }
                let mut out = Vec::new();
                if matches!(self.phase, Phase::Pressed { .. }) {
                    out.push(Out::Cancel);
                }
                if let Zone::Handle { .. } = zone {
                    // The press is what moves the window. From there on the system
                    // has the finger, and may not say when it lifts.
                    if matches!(self.phase, Phase::Pending { .. }) {
                        out.extend([Out::Hover(start), Out::Press(start), Out::Cancel]);
                    }
                    out.push(Out::Leave);
                    self.phase = Phase::Idle;
                    self.finger = None;
                    return out;
                }
                let axis = Axis::of(travel);
                // The slop isn't part of the movement: the content starts from where it is.
                let along = axis.keep(travel);
                let length = along.x.hypot(along.y);
                let slop = along * (SLOP / length);
                match zone {
                    Zone::Swipe(token) if axis == Axis::X => {
                        let start = start.x + slop.x;
                        self.phase = Phase::Swiping { token, start };
                        out.push(Out::Swipe { token, dx: at.x - start });
                    }
                    Zone::Dial => {
                        self.phase = Phase::Turning { anchor: start, last: at.y };
                        out.push(Out::Scroll { at: start, delta: Vector::new(0.0, (start.y - at.y) * DIAL_GAIN) });
                    }
                    _ => {
                        let last = start + slop;
                        self.phase = Phase::Scrolling { anchor: start, last: at, axis };
                        out.push(Out::Scroll { at: start, delta: axis.keep(at - last) });
                    }
                }
                out
            }
            Phase::Held { start, moved } => {
                let travel = at - start;
                if !moved && travel.x.hypot(travel.y) <= SLOP {
                    return Vec::new();
                }
                self.phase = Phase::Held { start, moved: true };
                vec![Out::Move(at)]
            }
            Phase::Menu { .. } => Vec::new(),
            Phase::Scrolling { anchor, last, axis } => {
                let delta = axis.keep(at - last);
                self.phase = Phase::Scrolling { anchor, last: at, axis };
                if delta == Vector::ZERO {
                    Vec::new()
                } else {
                    vec![Out::Scroll { at: anchor, delta }]
                }
            }
            Phase::Turning { anchor, last } => {
                self.phase = Phase::Turning { anchor, last: at.y };
                if at.y == last {
                    Vec::new()
                } else {
                    vec![Out::Scroll { at: anchor, delta: Vector::new(0.0, (last - at.y) * DIAL_GAIN) }]
                }
            }
            Phase::Swiping { token, start } => vec![Out::Swipe { token, dx: at.x - start }],
            Phase::Direct { start, moved } => {
                let travel = at - start;
                self.phase = Phase::Direct { start, moved: moved || travel.x.hypot(travel.y) > SLOP };
                vec![Out::Move(at)]
            }
        }
    }

    /// The finger lifted.
    pub fn up(&mut self, finger: u64, at: Point, now: Instant) -> Vec<Out> {
        if self.finger != Some(finger) {
            return Vec::new();
        }
        self.sample(now, at);
        let velocity = self.velocity(now);
        let phase = std::mem::replace(&mut self.phase, Phase::Idle);
        self.finger = None;
        self.samples.clear();
        match phase {
            Phase::Idle => Vec::new(),
            Phase::Pending { catch: true, .. } => vec![Out::Leave],
            Phase::Pending { start, .. } => {
                let spot = self.tap_spot(start, now);
                vec![Out::Hover(spot), Out::Press(spot), Out::Release(spot), Out::Ripple(spot), Out::Leave]
            }
            Phase::Pressed { start, .. } => {
                self.last_tap = Some((now, start));
                vec![Out::Release(start), Out::Leave]
            }
            Phase::Held { start, moved: false } => vec![Out::Cancel, Out::Context(start), Out::Leave],
            Phase::Menu { start } => vec![Out::Context(start), Out::Leave],
            Phase::Held { moved: true, .. } => vec![Out::Release(at), Out::LeaveSoon],
            Phase::Scrolling { anchor, axis, .. } => {
                let v = axis.keep(velocity);
                let speed = v.x.hypot(v.y);
                if speed > FLING_MIN {
                    let v = if speed > FLING_MAX { v * (FLING_MAX / speed) } else { v };
                    self.fling = Some(Fling { at: anchor, velocity: v, last: now });
                }
                vec![Out::Leave]
            }
            Phase::Turning { .. } => vec![Out::Leave],
            Phase::Swiping { token, start } => {
                let dx = at.x - start;
                let side = dx.signum();
                let far = dx.abs() > SWIPE_COMMIT;
                let flick = velocity.x * side > SWIPE_FLICK;
                let back = velocity.x * side < -SWIPE_FLICK;
                let commit = if (far && !back) || (flick && dx.abs() > SLOP) { side as i8 } else { 0 };
                vec![Out::SwipeEnd { token, commit }, Out::Leave]
            }
            Phase::Direct { start, moved } => {
                let mut out = vec![Out::Release(at)];
                if !moved {
                    out.push(Out::Ripple(start));
                }
                out.push(Out::Leave);
                out
            }
        }
    }

    /// The system took the finger away (a palm, a gesture of its own).
    pub fn lost(&mut self, finger: u64) -> Vec<Out> {
        if self.finger != Some(finger) {
            return Vec::new();
        }
        let phase = std::mem::replace(&mut self.phase, Phase::Idle);
        self.finger = None;
        self.samples.clear();
        match phase {
            Phase::Idle => Vec::new(),
            Phase::Pending { .. } | Phase::Menu { .. } | Phase::Scrolling { .. } | Phase::Turning { .. } => vec![Out::Leave],
            Phase::Pressed { .. } | Phase::Held { .. } | Phase::Direct { .. } => vec![Out::Cancel, Out::Leave],
            Phase::Swiping { token, .. } => vec![Out::SwipeEnd { token, commit: 0 }, Out::Leave],
        }
    }

    /// Time passing: presses and long holds come due, a flick moves on.
    pub fn tick(&mut self, now: Instant) -> Vec<Out> {
        let mut out = Vec::new();
        match self.phase {
            // Pressing it would already move the window, so the menu comes first.
            Phase::Pending { zone: Zone::Handle { menu: true }, start, t0, catch: false } => {
                if now.saturating_duration_since(t0) >= LONG_PRESS {
                    self.phase = Phase::Menu { start };
                    out.push(Out::Ring(start));
                }
            }
            Phase::Pending { start, t0, zone, catch: false } if now.saturating_duration_since(t0) >= PRESS_DELAY => {
                self.phase = Phase::Pressed { start, t0, zone };
                out.extend([Out::Hover(start), Out::Press(start), Out::Ripple(start)]);
            }
            Phase::Pressed { start, t0, zone: Zone::Grab } if now.saturating_duration_since(t0) >= LONG_PRESS => {
                self.phase = Phase::Held { start, moved: false };
                out.push(Out::Ring(start));
            }
            _ => {}
        }
        if let Some(mut f) = self.fling {
            let dt = now.saturating_duration_since(f.last).as_secs_f32().min(0.1);
            if dt > 0.0 {
                // The distance a speed easing off exponentially covers in `dt`.
                let fade = (-dt / FLING_TAU).exp();
                let delta = f.velocity * (FLING_TAU * (1.0 - fade));
                f.velocity *= fade;
                f.last = now;
                out.push(Out::Scroll { at: f.at, delta });
                self.fling = (f.velocity.x.hypot(f.velocity.y) > FLING_STOP).then_some(f);
            }
        }
        out
    }

    /// When `tick` next has something to do: `Some(now)` for every frame
    /// (a flick), a later time for a press or long hold coming due.
    pub fn due(&self, now: Instant) -> Option<Instant> {
        if self.fling.is_some() {
            return Some(now);
        }
        match self.phase {
            Phase::Pending { t0, zone: Zone::Handle { menu: true }, catch: false, .. } => Some(t0 + LONG_PRESS),
            Phase::Pending { t0, catch: false, .. } => Some(t0 + PRESS_DELAY),
            Phase::Pressed { t0, zone: Zone::Grab, .. } => Some(t0 + LONG_PRESS),
            _ => None,
        }
    }

    /// Whether a finger is moving a list right now (the rubber band follows it).
    pub fn scrolling(&self) -> bool {
        matches!(self.phase, Phase::Scrolling { .. })
    }

    /// Whether a finger is down, or a flick still moving.
    #[cfg(test)]
    fn active(&self) -> bool {
        self.finger.is_some() || self.fling.is_some()
    }

    /// Stops a flick.
    pub fn stop(&mut self) {
        self.fling = None;
    }

    fn sample(&mut self, now: Instant, at: Point) {
        self.samples.push_back((now, at));
        while self.samples.len() > 2 && self.samples.front().is_some_and(|(t, _)| now.saturating_duration_since(*t) > VELOCITY_WINDOW) {
            self.samples.pop_front();
        }
    }

    /// The finger's speed over its last moments, in px/s.
    fn velocity(&self, now: Instant) -> Vector {
        let (Some(&(t0, p0)), Some(&(t1, p1))) = (self.samples.front(), self.samples.back()) else {
            return Vector::ZERO;
        };
        // A finger that came to rest before lifting has no speed.
        let still = self.samples.iter().rev().nth(1).is_some_and(|(t, p)| now.saturating_duration_since(*t) > STILL_BEFORE_LIFT && (*p - p1).x.hypot((*p - p1).y) < 2.0);
        let dt = t1.saturating_duration_since(t0).as_secs_f32();
        if dt < 0.008 || still {
            return Vector::ZERO;
        }
        (p1 - p0) * (1.0 / dt)
    }

    /// Where a tap lands: on the last tap's spot when it follows it closely,
    /// so a double tap with a finger counts as one.
    fn tap_spot(&mut self, at: Point, now: Instant) -> Point {
        let spot = match self.last_tap {
            Some((t, p)) if now.saturating_duration_since(t) < DOUBLE_TAP && p.distance(at) < DOUBLE_TAP_REACH => p,
            _ => at,
        };
        self.last_tap = Some((now, spot));
        spot
    }
}

// --- Asking the widgets -------------------------------------------------------------

thread_local! {
    static PROBING: Cell<bool> = const { Cell::new(false) };
    /// The zone claimed so far, and whether it was claimed under a layer above (levitating).
    static CLAIM: Cell<Option<(Zone, bool)>> = const { Cell::new(None) };
    static SWIPE: Cell<Option<(u64, SwipeNote)>> = const { Cell::new(None) };
    static SCROLLING: Cell<bool> = const { Cell::new(false) };
}

/// Called from a widget's `update`: while a finger is landing on `bounds`,
/// the touch there is `zone`'s. Inner widgets ask after outer ones, so the
/// innermost wins; one under a layer above (a menu, a popover) only counts
/// when nothing on top claimed it.
pub fn claim(zone: Zone, cursor: mouse::Cursor, bounds: Rectangle) {
    if !PROBING.with(Cell::get) {
        return;
    }
    let (at, under) = match cursor {
        mouse::Cursor::Available(p) => (p, false),
        mouse::Cursor::Levitating(p) => (p, true),
        mouse::Cursor::Unavailable => return,
    };
    if bounds.contains(at) {
        CLAIM.with(|c| {
            if !(under && c.get().is_some_and(|(_, was_under)| !was_under)) {
                c.set(Some((zone, under)));
            }
        });
    }
}

/// Whether a finger is moving a list now: the rubber band follows it
/// rather than springing back.
pub fn scrolling() -> bool {
    SCROLLING.with(Cell::get)
}

#[derive(Debug, Clone, Copy)]
enum SwipeNote {
    Follow(f32),
    End(i8),
}

/// Whether the mouse stands in for a finger (`SPOTIDWID_TOUCH_MOUSE=1`), to try
/// touch on a computer without a touch screen.
fn mouse_is_touch() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("SPOTIDWID_TOUCH_MOUSE").is_ok_and(|v| v == "1"))
}

// --- The layer at the root ------------------------------------------------------------

/// How long a ripple and a ring last.
const RIPPLE: Duration = Duration::from_millis(420);
const RING: Duration = Duration::from_millis(520);

#[derive(Debug, Clone, Copy)]
struct Mark {
    at: Point,
    since: Instant,
    ring: bool,
}

#[derive(Default)]
struct State {
    gestures: Gestures,
    /// The last input was a finger: the pointer is where touches put it.
    touch: bool,
    /// Where the widgets see the pointer while `touch` (none: it's gone).
    pointer: Option<Point>,
    last_touch: Option<Instant>,
    modifiers: keyboard::Modifiers,
    marks: Vec<Mark>,
    /// When and where the wheel button went down.
    wheel: Option<(Instant, Point)>,
    /// The mouse standing in for a finger is down.
    mouse_down: bool,
    /// When the pointer left after a drop goes.
    leave_at: Option<Instant>,
}

/// How long the pointer stays where a dragged song was dropped.
const DROP_HOLD: Duration = Duration::from_millis(150);


pub struct Layer<'a, Message> {
    content: Element<'a, Message>,
    motion: bool,
}

/// Puts the touch layer under a window's content. `motion` is the motion
/// setting: without it there are no ripples.
pub fn layer<'a, Message>(content: impl Into<Element<'a, Message>>, motion: bool) -> Layer<'a, Message> {
    Layer { content: content.into(), motion }
}

impl<Message> Layer<'_, Message> {
    /// Hands `event` to the content with the pointer at `cursor`, in its own
    /// shell so one event being taken doesn't hide the next from anyone.
    #[allow(clippy::too_many_arguments)]
    fn send(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let mut messages = Vec::new();
        let mut inner = Shell::new(&mut messages);
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, &mut inner, viewport);
        shell.merge(inner, |m| m);
    }

    /// Asks the widgets under `at` what kind of place it is.
    fn zone(&mut self, tree: &mut Tree, at: Point, layout: Layout<'_>, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, viewport: &Rectangle) -> Zone {
        let modifiers = tree.state.downcast_ref::<State>().modifiers;
        PROBING.with(|p| p.set(true));
        CLAIM.with(|c| c.set(None));
        // Nothing changes on a modifier "change" to what they already are, and
        // whatever the probe makes the widgets publish (a hover) is dropped.
        let mut messages = Vec::new();
        let mut quiet = Shell::new(&mut messages);
        let event = Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers));
        self.content.as_widget_mut().update(&mut tree.children[0], &event, layout, mouse::Cursor::Available(at), renderer, clipboard, &mut quiet, viewport);
        PROBING.with(|p| p.set(false));
        CLAIM.with(Cell::take).map_or(Zone::Plain, |(zone, _)| zone)
    }

    /// Carries out what the gestures asked.
    #[allow(clippy::too_many_arguments)]
    fn apply(
        &mut self,
        outs: Vec<Out>,
        now: Instant,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        use mouse::{Button, Cursor, Event as M};
        for out in outs {
            let state = tree.state.downcast_mut::<State>();
            let modifiers = state.modifiers;
            let moved = |state: &mut State, p: Point| {
                let changed = state.pointer != Some(p);
                state.pointer = Some(p);
                changed
            };
            match out {
                Out::Hover(p) | Out::Move(p) => {
                    if moved(state, p) || matches!(out, Out::Move(_)) {
                        self.send(tree, &Event::Mouse(M::CursorMoved { position: p }), layout, Cursor::Available(p), renderer, clipboard, shell, viewport);
                    }
                }
                Out::Press(p) | Out::Release(p) => {
                    if moved(state, p) {
                        self.send(tree, &Event::Mouse(M::CursorMoved { position: p }), layout, Cursor::Available(p), renderer, clipboard, shell, viewport);
                    }
                    let button = if matches!(out, Out::Press(_)) { M::ButtonPressed(Button::Left) } else { M::ButtonReleased(Button::Left) };
                    self.send(tree, &Event::Mouse(button), layout, Cursor::Available(p), renderer, clipboard, shell, viewport);
                }
                Out::Cancel => {
                    state.pointer = None;
                    self.send(tree, &Event::Mouse(M::CursorLeft), layout, Cursor::Unavailable, renderer, clipboard, shell, viewport);
                    self.send(tree, &Event::Mouse(M::ButtonReleased(Button::Left)), layout, Cursor::Unavailable, renderer, clipboard, shell, viewport);
                }
                Out::Context(p) => {
                    moved(state, p);
                    for event in [M::CursorMoved { position: p }, M::ButtonPressed(Button::Right), M::ButtonReleased(Button::Right)] {
                        self.send(tree, &Event::Mouse(event), layout, Cursor::Available(p), renderer, clipboard, shell, viewport);
                    }
                }
                Out::Scroll { at, delta } => {
                    let event = Event::Mouse(M::WheelScrolled { delta: mouse::ScrollDelta::Pixels { x: delta.x, y: delta.y } });
                    self.send(tree, &event, layout, Cursor::Available(at), renderer, clipboard, shell, viewport);
                }
                Out::Swipe { token, dx } => {
                    SWIPE.with(|s| s.set(Some((token, SwipeNote::Follow(dx)))));
                    let event = Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers));
                    self.send(tree, &event, layout, Cursor::Unavailable, renderer, clipboard, shell, viewport);
                    SWIPE.with(|s| s.set(None));
                }
                Out::SwipeEnd { token, commit } => {
                    SWIPE.with(|s| s.set(Some((token, SwipeNote::End(commit)))));
                    let event = Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers));
                    self.send(tree, &event, layout, Cursor::Unavailable, renderer, clipboard, shell, viewport);
                    SWIPE.with(|s| s.set(None));
                }
                Out::Leave => {
                    state.pointer = None;
                    state.leave_at = None;
                    self.send(tree, &Event::Mouse(M::CursorLeft), layout, Cursor::Unavailable, renderer, clipboard, shell, viewport);
                }
                Out::LeaveSoon => {
                    state.leave_at = Some(now + DROP_HOLD);
                    shell.request_redraw_at(now + DROP_HOLD);
                }
                Out::Ripple(p) | Out::Ring(p) => {
                    if self.motion {
                        state.marks.push(Mark { at: p, since: now, ring: matches!(out, Out::Ring(_)) });
                        shell.request_redraw();
                    }
                }
            }
        }
    }

    /// A finger event, from a touch screen or the mouse standing in for one.
    #[allow(clippy::too_many_arguments)]
    fn finger(
        &mut self,
        event: touch::Event,
        now: Instant,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        {
            let state = tree.state.downcast_mut::<State>();
            state.last_touch = Some(now);
            if !state.touch {
                state.touch = true;
                state.pointer = None;
            }
        }
        let outs = match event {
            touch::Event::FingerPressed { id, position } => {
                tree.state.downcast_mut::<State>().leave_at = None;
                let zone = self.zone(tree, position, layout, renderer, clipboard, viewport);
                tree.state.downcast_mut::<State>().gestures.down(id.0, position, now, zone)
            }
            touch::Event::FingerMoved { id, position } => tree.state.downcast_mut::<State>().gestures.moved(id.0, position, now),
            touch::Event::FingerLifted { id, position } => tree.state.downcast_mut::<State>().gestures.up(id.0, position, now),
            touch::Event::FingerLost { id, .. } => tree.state.downcast_mut::<State>().gestures.lost(id.0),
        };
        SCROLLING.with(|s| s.set(tree.state.downcast_ref::<State>().gestures.scrolling()));
        self.apply(outs, now, tree, layout, renderer, clipboard, shell, viewport);
        self.schedule(tree, now, shell);
        // The lists' rubber band lets go when the finger does.
        shell.request_redraw();
    }

    fn schedule(&self, tree: &Tree, now: Instant, shell: &mut Shell<'_, Message>) {
        let state = tree.state.downcast_ref::<State>();
        match state.gestures.due(now) {
            Some(at) if at <= now => shell.request_redraw(),
            Some(at) => shell.request_redraw_at(at),
            None => {}
        }
        if !state.marks.is_empty() {
            shell.request_redraw();
        }
    }

    /// The pointer as the widgets see it.
    fn cursor(&self, tree: &Tree, cursor: mouse::Cursor) -> mouse::Cursor {
        let state = tree.state.downcast_ref::<State>();
        if !state.touch {
            return cursor;
        }
        match state.pointer {
            Some(p) => mouse::Cursor::Available(p),
            None => mouse::Cursor::Unavailable,
        }
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Layer<'_, Message> {
    crate::ui::pass_on!(size, children, diff, operate, overlay);

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &iced::advanced::layout::Limits) -> iced::advanced::layout::Node {
        let _step = crate::slow::Step::new("laying out the window");
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        // Every window draws through here.
        super::theme::set_software(renderer);
        let _step = crate::slow::Step::new("drawing the window");
        let cursor = self.cursor(tree, cursor);
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
        let state = tree.state.downcast_ref::<State>();
        if state.marks.is_empty() {
            return;
        }
        let now = Instant::now();
        renderer.with_layer(*viewport, |renderer| {
            for mark in &state.marks {
                let life = if mark.ring { RING } else { RIPPLE };
                let t = now.saturating_duration_since(mark.since).as_secs_f32() / life.as_secs_f32();
                if t >= 1.0 {
                    continue;
                }
                let ease = 1.0 - (1.0 - t).powi(3);
                let (from, to) = if mark.ring { (14.0, 44.0) } else { (10.0, 34.0) };
                let r = from + (to - from) * ease;
                let fade = (1.0 - t).powi(2);
                let bounds = Rectangle { x: mark.at.x - r, y: mark.at.y - r, width: r * 2.0, height: r * 2.0 };
                let (border, fill) = if mark.ring {
                    (Border { radius: r.into(), width: 2.0, color: Color { a: 0.55 * fade, ..crate::ui::theme::accent() } }, Color::TRANSPARENT)
                } else {
                    (Border { radius: r.into(), ..Border::default() }, Color { a: 0.16 * fade, ..crate::ui::theme::text() })
                };
                renderer.fill_quad(renderer::Quad { bounds, border, ..renderer::Quad::default() }, Background::Color(fill));
            }
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let now = Instant::now();
        match event {
            // A field would write the comma of Ctrl , and keep Settings shut.
            Event::Keyboard(keyboard::Event::KeyPressed { modifiers, text: Some(_), .. }) if shortcut(*modifiers) => {
                let mut event = event.clone();
                if let Event::Keyboard(keyboard::Event::KeyPressed { text, .. }) = &mut event {
                    *text = None;
                }
                self.content.as_widget_mut().update(&mut tree.children[0], &event, layout, cursor, renderer, clipboard, shell, viewport);
                return;
            }
            Event::Touch(e) => {
                self.finger(*e, now, tree, layout, renderer, clipboard, shell, viewport);
                return;
            }
            Event::Mouse(e) if mouse_is_touch() && matches!(e, mouse::Event::ButtonPressed(mouse::Button::Left) | mouse::Event::ButtonReleased(mouse::Button::Left) | mouse::Event::CursorMoved { .. }) => {
                let down = tree.state.downcast_ref::<State>().mouse_down;
                let Some(position) = cursor.position() else { return };
                let id = touch::Finger(0);
                let finger = match e {
                    mouse::Event::ButtonPressed(_) => {
                        tree.state.downcast_mut::<State>().mouse_down = true;
                        touch::Event::FingerPressed { id, position }
                    }
                    mouse::Event::ButtonReleased(_) if down => {
                        tree.state.downcast_mut::<State>().mouse_down = false;
                        touch::Event::FingerLifted { id, position }
                    }
                    mouse::Event::CursorMoved { position } if down => touch::Event::FingerMoved { id, position: *position },
                    _ => return,
                };
                self.finger(finger, now, tree, layout, renderer, clipboard, shell, viewport);
                return;
            }
            Event::Mouse(e) => {
                let state = tree.state.downcast_mut::<State>();
                match e {
                    mouse::Event::ButtonPressed(mouse::Button::Middle) => state.wheel = cursor.position().map(|at| (now, at)),
                    mouse::Event::ButtonReleased(mouse::Button::Middle) => {
                        let held = state.wheel.take().is_some_and(|(since, from)| was_held(now.saturating_duration_since(since), from, cursor.position()));
                        if held {
                            // Any key ends a list's scrolling with the wheel button. This one means nothing to anyone else.
                            let nothing = Event::Keyboard(keyboard::Event::KeyReleased {
                                key: keyboard::Key::Unidentified,
                                modified_key: keyboard::Key::Unidentified,
                                physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
                                location: keyboard::Location::Standard,
                                modifiers: state.modifiers,
                            });
                            self.content.as_widget_mut().update(&mut tree.children[0], &nothing, layout, cursor, renderer, clipboard, shell, viewport);
                        }
                    }
                    _ => {}
                }
                let state = tree.state.downcast_mut::<State>();
                // The system's mouse copy of a touch: already handled as one.
                let echo = state.gestures.finger.is_some() || state.last_touch.is_some_and(|t| now.saturating_duration_since(t) < ECHO);
                if echo && state.touch {
                    return;
                }
                if state.touch {
                    // A real mouse (or touchpad) again: it hovers and scrolls as it always did.
                    state.touch = false;
                    state.pointer = None;
                    state.leave_at = None;
                    state.gestures.stop();
                }
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                tree.state.downcast_mut::<State>().modifiers = *m;
            }
            Event::Window(window::Event::RedrawRequested(at)) => {
                let state = tree.state.downcast_mut::<State>();
                let mut outs = state.gestures.tick(*at);
                match state.leave_at {
                    Some(when) if when <= *at => outs.push(Out::Leave),
                    Some(when) => shell.request_redraw_at(when),
                    None => {}
                }
                SCROLLING.with(|s| s.set(tree.state.downcast_ref::<State>().gestures.scrolling()));
                if !outs.is_empty() {
                    self.apply(outs, *at, tree, layout, renderer, clipboard, shell, viewport);
                }
                let state = tree.state.downcast_mut::<State>();
                state.marks.retain(|m| at.saturating_duration_since(m.since) < if m.ring { RING } else { RIPPLE });
                self.schedule(tree, *at, shell);
            }
            _ => {}
        }
        let cursor = self.cursor(tree, cursor);
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, self.cursor(tree, cursor), viewport, renderer)
    }
}

impl<'a, Message: 'a> From<Layer<'a, Message>> for Element<'a, Message> {
    fn from(layer: Layer<'a, Message>) -> Self {
        Element::new(layer)
    }
}

// --- Places that claim touches ----------------------------------------------------------

/// A place where touches go straight through: `content` gets the press at
/// once and every move (sliders, the seek bar, the player bar).
pub fn direct<'a, Message: 'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    zone(content, Zone::Direct)
}

/// A place whose touches are `zone`'s, unless something in it wants them otherwise.
pub fn zone<'a, Message: 'a>(content: impl Into<Element<'a, Message>>, zone: Zone) -> Element<'a, Message> {
    Element::new(Claim { content: content.into(), zone })
}

struct Claim<'a, Message> {
    zone: Zone,
    content: Element<'a, Message>,
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Claim<'_, Message> {
    crate::ui::pass_on!(size, children, diff, layout, operate, mouse_interaction, overlay);

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        claim(self.zone, cursor, layout.bounds());
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }
}

// --- Swiping --------------------------------------------------------------------------

/// How much of the finger's sideways travel the content follows.
const SWIPE_FOLLOW: f32 = 0.55;
/// It never moves further than this.
const SWIPE_MAX: f32 = 110.0;
/// After a skip, the next song's content comes in from this far on the other side.
const SWIPE_ENTER: f32 = 36.0;

static TOKENS: AtomicU64 = AtomicU64::new(1);

struct SwipeState {
    token: u64,
    offset: Spring,
    last: Option<Instant>,
    following: bool,
}

/// `content` that a finger can swipe sideways: it follows the finger a
/// little, and a swipe far or fast enough to the left sends `on_left` (the
/// next song), to the right `on_right`. Taps and up-and-down scrolling still
/// reach the content. With motion off it doesn't move, but still skips.
pub struct Swipe<'a, Message> {
    content: Element<'a, Message>,
    on_left: Option<Message>,
    on_right: Option<Message>,
    motion: bool,
    clip: bool,
}

pub fn swipe<'a, Message>(content: impl Into<Element<'a, Message>>, on_left: Option<Message>, on_right: Option<Message>, motion: bool) -> Swipe<'a, Message> {
    Swipe { content: content.into(), on_left, on_right, motion, clip: false }
}

impl<Message> Swipe<'_, Message> {
    /// Cuts the content off at its own edges while it moves, as through a
    /// window (rather than letting it slide over what's beside it).
    pub fn clip(mut self, clip: bool) -> Self {
        self.clip = clip;
        self
    }
}

/// The swiped content's offset for a finger `dx` away: it follows less the
/// further it goes, up to [`SWIPE_MAX`].
fn swipe_offset(dx: f32) -> f32 {
    let x = dx.abs() * SWIPE_FOLLOW;
    dx.signum() * SWIPE_MAX * (1.0 - 1.0 / (x / SWIPE_MAX + 1.0))
}

impl<Message: Clone> Widget<Message, iced::Theme, iced::Renderer> for Swipe<'_, Message> {
    crate::ui::pass_on!(size, children, diff, layout, operate, mouse_interaction, overlay);

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<SwipeState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(SwipeState { token: TOKENS.fetch_add(1, Ordering::Relaxed), offset: Spring::with(0.0, 260.0, 26.0), last: None, following: false })
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let offset = tree.state.downcast_ref::<SwipeState>().offset.value.round();
        if offset == 0.0 {
            self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
            return;
        }
        let draw = |renderer: &mut iced::Renderer| {
            renderer.with_translation(Vector::new(offset, 0.0), |renderer| {
                self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, &(*viewport - Vector::new(offset, 0.0)));
            });
        };
        match self.clip.then(|| layout.bounds().intersection(viewport)).flatten() {
            Some(clip) => renderer.with_layer(clip, draw),
            None if self.clip => {}
            None => draw(renderer),
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<SwipeState>();
        claim(Zone::Swipe(state.token), cursor, layout.bounds());
        match SWIPE.with(Cell::get) {
            Some((token, SwipeNote::Follow(dx))) if token == state.token => {
                state.following = true;
                if self.motion {
                    state.offset.snap(swipe_offset(dx));
                    shell.request_redraw();
                }
            }
            Some((token, SwipeNote::End(commit))) if token == state.token => {
                state.following = false;
                let message = match commit {
                    -1 => self.on_left.clone(),
                    1 => self.on_right.clone(),
                    _ => None,
                };
                if let Some(message) = message {
                    shell.publish(message);
                    // The next song comes in from the other side.
                    if self.motion {
                        state.offset.snap(-f32::from(commit) * SWIPE_ENTER);
                    }
                }
                state.offset.set(0.0);
                state.last = None;
                shell.request_redraw();
            }
            _ => {}
        }
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let state = tree.state.downcast_mut::<SwipeState>();
            if !state.following && !state.offset.settled() {
                let dt = state.last.map(|l| now.saturating_duration_since(l).as_secs_f32()).unwrap_or(1.0 / 60.0);
                state.offset.step(dt);
                state.last = Some(*now);
                if state.offset.settled() {
                    state.offset.snap(0.0);
                    state.last = None;
                } else {
                    shell.request_redraw();
                }
            }
        }
        let offset = tree.state.downcast_ref::<SwipeState>().offset.value.round();
        let cursor = cursor + Vector::new(-offset, 0.0);
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }
}

impl<'a, Message: Clone + 'a> From<Swipe<'a, Message>> for Element<'a, Message> {
    fn from(swipe: Swipe<'a, Message>) -> Self {
        Element::new(swipe)
    }
}

/// Whether a key held with these is a shortcut and types nothing. Ctrl and
/// Alt together are how many keyboards write @ or €.
fn shortcut(held: keyboard::Modifiers) -> bool {
    held.command() && !held.alt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_type_nothing_and_alt_gr_does() {
        use keyboard::Modifiers;
        assert!(shortcut(Modifiers::COMMAND) && shortcut(Modifiers::COMMAND | Modifiers::SHIFT));
        assert!(!shortcut(Modifiers::CTRL | Modifiers::ALT) && !shortcut(Modifiers::SHIFT) && !shortcut(Modifiers::empty()));
    }

    fn at(x: f32, y: f32) -> Point {
        Point::new(x, y)
    }

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    #[test]
    fn the_wheel_button_scrolls_while_held_or_on_after_a_click() {
        let (from, ms) = (at(100.0, 100.0), Duration::from_millis);
        assert!(!was_held(ms(90), from, Some(at(103.0, 101.0))), "a short click goes on");
        assert!(was_held(ms(400), from, Some(from)));
        assert!(was_held(ms(120), from, Some(at(100.0, 150.0))), "a quick pull ends too");
        assert!(was_held(ms(120), from, None));
    }

    #[test]
    fn a_quick_tap_clicks_where_it_landed() {
        let mut g = Gestures::default();
        let t0 = Instant::now();
        assert!(g.down(1, at(50.0, 50.0), t0, Zone::Plain).is_empty());
        let out = g.up(1, at(52.0, 51.0), ms(t0, 60));
        assert_eq!(out, vec![Out::Hover(at(50.0, 50.0)), Out::Press(at(50.0, 50.0)), Out::Release(at(50.0, 50.0)), Out::Ripple(at(50.0, 50.0)), Out::Leave]);
        assert!(!g.active());
    }

    #[test]
    fn a_finger_held_still_presses_and_lifting_clicks() {
        let mut g = Gestures::default();
        let t0 = Instant::now();
        g.down(1, at(10.0, 10.0), t0, Zone::Plain);
        assert!(g.tick(ms(t0, 100)).is_empty());
        assert_eq!(g.due(ms(t0, 100)), Some(ms(t0, 140)));
        assert_eq!(g.tick(ms(t0, 150)), vec![Out::Hover(at(10.0, 10.0)), Out::Press(at(10.0, 10.0)), Out::Ripple(at(10.0, 10.0))]);
        // Not a song: holding on doesn't turn into anything else.
        assert!(g.tick(ms(t0, 900)).is_empty());
        assert_eq!(g.up(1, at(10.0, 10.0), ms(t0, 950)), vec![Out::Release(at(10.0, 10.0)), Out::Leave]);
    }

    #[test]
    fn moving_scrolls_from_past_the_slop_and_calls_off_a_press() {
        let mut g = Gestures::default();
        let t0 = Instant::now();
        g.down(1, at(100.0, 100.0), t0, Zone::Plain);
        g.tick(ms(t0, 150));
        // Within the slop: nothing.
        assert!(g.moved(1, at(100.0, 95.0), ms(t0, 160)).is_empty());
        let out = g.moved(1, at(100.0, 85.0), ms(t0, 170));
        assert_eq!(out, vec![Out::Cancel, Out::Scroll { at: at(100.0, 100.0), delta: Vector::new(0.0, -5.0) }]);
        assert!(g.scrolling());
        // Up and down only, at the spot where it began.
        assert_eq!(g.moved(1, at(104.0, 60.0), ms(t0, 180)), vec![Out::Scroll { at: at(100.0, 100.0), delta: Vector::new(0.0, -25.0) }]);
    }

    #[test]
    fn a_flick_carries_on_and_eases_to_a_stop() {
        let mut g = Gestures::default();
        let t0 = Instant::now();
        g.down(1, at(100.0, 400.0), t0, Zone::Plain);
        for (i, y) in [380.0, 350.0, 320.0, 290.0, 260.0].into_iter().enumerate() {
            g.moved(1, at(100.0, y), ms(t0, 10 + 10 * i as u64));
        }
        assert_eq!(g.up(1, at(100.0, 230.0), ms(t0, 60)), vec![Out::Leave]);
        assert!(g.active());
        let mut travelled = 0.0;
        let mut last = f32::INFINITY;
        let mut t = 60;
        while g.active() && t < 10_000 {
            t += 16;
            for out in g.tick(ms(t0, t)) {
                let Out::Scroll { at: spot, delta } = out else { panic!("{out:?}") };
                assert_eq!(spot, at(100.0, 400.0));
                assert_eq!(delta.x, 0.0);
                assert!(delta.y < 0.0 && -delta.y <= last + 1e-3, "it only slows down");
                last = -delta.y;
                travelled -= delta.y;
            }
        }
        assert!(!g.active(), "it stops");
        // About 3000 px/s times the easing time.
        assert!((travelled - 3000.0 * FLING_TAU).abs() < 120.0, "{travelled}");
    }

    #[test]
    fn a_finger_on_a_flick_stops_it_without_clicking() {
        let mut g = Gestures::default();
        let t0 = Instant::now();
        g.down(1, at(100.0, 400.0), t0, Zone::Plain);
        g.moved(1, at(100.0, 300.0), ms(t0, 20));
        g.up(1, at(100.0, 200.0), ms(t0, 40));
        g.tick(ms(t0, 56));
        assert!(g.down(2, at(80.0, 300.0), ms(t0, 70), Zone::Plain).is_empty());
        assert!(g.tick(ms(t0, 90)).is_empty(), "the flick stopped");
        assert!(g.tick(ms(t0, 400)).is_empty(), "and it doesn't press");
        assert_eq!(g.up(2, at(80.0, 300.0), ms(t0, 420)), vec![Out::Leave]);
    }

    #[test]
    fn a_long_hold_on_a_song_opens_its_menu_or_drags_it() {
        let t0 = Instant::now();
        let mut g = Gestures::default();
        g.down(1, at(20.0, 30.0), t0, Zone::Grab);
        g.tick(ms(t0, 150));
        assert_eq!(g.due(ms(t0, 150)), Some(ms(t0, 500)));
        assert_eq!(g.tick(ms(t0, 510)), vec![Out::Ring(at(20.0, 30.0))]);
        assert_eq!(g.up(1, at(21.0, 30.0), ms(t0, 700)), vec![Out::Cancel, Out::Context(at(20.0, 30.0)), Out::Leave]);

        let mut g = Gestures::default();
        g.down(1, at(20.0, 30.0), t0, Zone::Grab);
        g.tick(ms(t0, 150));
        g.tick(ms(t0, 510));
        assert!(g.moved(1, at(24.0, 30.0), ms(t0, 600)).is_empty());
        assert_eq!(g.moved(1, at(20.0, 80.0), ms(t0, 620)), vec![Out::Move(at(20.0, 80.0))]);
        assert_eq!(g.up(1, at(20.0, 90.0), ms(t0, 700)), vec![Out::Release(at(20.0, 90.0)), Out::LeaveSoon]);
    }

    #[test]
    fn a_direct_place_gets_every_move_at_once() {
        let mut g = Gestures::default();
        let t0 = Instant::now();
        assert_eq!(g.down(1, at(5.0, 5.0), t0, Zone::Direct), vec![Out::Hover(at(5.0, 5.0)), Out::Press(at(5.0, 5.0))]);
        assert_eq!(g.moved(1, at(40.0, 6.0), ms(t0, 10)), vec![Out::Move(at(40.0, 6.0))]);
        assert_eq!(g.up(1, at(60.0, 6.0), ms(t0, 20)), vec![Out::Release(at(60.0, 6.0)), Out::Leave]);
    }

    #[test]
    fn a_window_is_dragged_from_where_the_finger_landed() {
        let t0 = Instant::now();
        let mut g = Gestures::default();
        assert!(g.down(1, at(50.0, 5.0), t0, Zone::Handle { menu: true }).is_empty());
        assert_eq!(g.moved(1, at(70.0, 5.0), ms(t0, 30)), vec![Out::Hover(at(50.0, 5.0)), Out::Press(at(50.0, 5.0)), Out::Cancel, Out::Leave]);
        // The system has the finger now. If it never says that it lifted, the next one counts all the same.
        assert!(g.moved(1, at(90.0, 5.0), ms(t0, 40)).is_empty());
        g.down(2, at(50.0, 50.0), ms(t0, 900), Zone::Plain);
        assert!(g.up(2, at(50.0, 50.0), ms(t0, 950)).contains(&Out::Release(at(50.0, 50.0))));
        // Held first, then never heard of again.
        g.down(3, at(50.0, 5.0), ms(t0, 1000), Zone::Handle { menu: false });
        g.tick(ms(t0, 1200));
        assert_eq!(g.down(4, at(50.0, 50.0), ms(t0, 3000), Zone::Plain), vec![Out::Cancel, Out::Leave]);
        assert!(g.up(4, at(50.0, 50.0), ms(t0, 3050)).contains(&Out::Release(at(50.0, 50.0))));
    }

    #[test]
    fn a_window_held_still_opens_its_menu_without_a_press() {
        let t0 = Instant::now();
        let mut g = Gestures::default();
        g.down(1, at(50.0, 5.0), t0, Zone::Handle { menu: true });
        assert!(g.tick(ms(t0, 200)).is_empty());
        assert_eq!(g.due(ms(t0, 200)), Some(ms(t0, 500)));
        assert_eq!(g.tick(ms(t0, 510)), vec![Out::Ring(at(50.0, 5.0))]);
        assert_eq!(g.up(1, at(50.0, 5.0), ms(t0, 600)), vec![Out::Context(at(50.0, 5.0)), Out::Leave]);
        // Without a menu it's a press, as anywhere.
        g.down(1, at(50.0, 5.0), ms(t0, 2000), Zone::Handle { menu: false });
        assert!(g.tick(ms(t0, 2150)).contains(&Out::Press(at(50.0, 5.0))));
        assert_eq!(g.moved(1, at(80.0, 5.0), ms(t0, 2200)), vec![Out::Cancel, Out::Leave]);
    }

    #[test]
    fn a_dial_goes_up_with_the_finger_and_stops_with_it() {
        let t0 = Instant::now();
        let mut g = Gestures::default();
        g.down(1, at(10.0, 100.0), t0, Zone::Dial);
        assert_eq!(g.moved(1, at(10.0, 80.0), ms(t0, 10)), vec![Out::Scroll { at: at(10.0, 100.0), delta: Vector::new(0.0, 20.0 * DIAL_GAIN) }]);
        assert_eq!(g.moved(1, at(10.0, 90.0), ms(t0, 20)), vec![Out::Scroll { at: at(10.0, 100.0), delta: Vector::new(0.0, -10.0 * DIAL_GAIN) }]);
        assert_eq!(g.up(1, at(10.0, 90.0), ms(t0, 30)), vec![Out::Leave]);
        assert!(!g.active());
    }

    #[test]
    fn a_swipe_skips_only_when_far_or_fast_enough() {
        let t0 = Instant::now();
        // Far to the left: next.
        let mut g = Gestures::default();
        g.down(1, at(200.0, 50.0), t0, Zone::Swipe(7));
        assert_eq!(g.moved(1, at(180.0, 52.0), ms(t0, 100)), vec![Out::Swipe { token: 7, dx: -10.0 }]);
        g.moved(1, at(110.0, 52.0), ms(t0, 300));
        g.moved(1, at(110.0, 52.0), ms(t0, 400));
        assert_eq!(g.up(1, at(110.0, 52.0), ms(t0, 480)), vec![Out::SwipeEnd { token: 7, commit: -1 }, Out::Leave]);
        // A short slow pull to the right: springs back.
        let mut g = Gestures::default();
        g.down(1, at(200.0, 50.0), t0, Zone::Swipe(7));
        g.moved(1, at(215.0, 50.0), ms(t0, 100));
        g.moved(1, at(235.0, 50.0), ms(t0, 300));
        assert_eq!(g.up(1, at(235.0, 50.0), ms(t0, 420)), vec![Out::SwipeEnd { token: 7, commit: 0 }, Out::Leave]);
        // A short fast flick to the right: back.
        let mut g = Gestures::default();
        g.down(1, at(200.0, 50.0), t0, Zone::Swipe(7));
        g.moved(1, at(215.0, 50.0), ms(t0, 10));
        g.moved(1, at(235.0, 50.0), ms(t0, 20));
        assert_eq!(g.up(1, at(250.0, 50.0), ms(t0, 30)), vec![Out::SwipeEnd { token: 7, commit: 1 }, Out::Leave]);
        // Up and down on a swipe scrolls as usual.
        let mut g = Gestures::default();
        g.down(1, at(200.0, 50.0), t0, Zone::Swipe(7));
        assert!(matches!(g.moved(1, at(201.0, 80.0), ms(t0, 30)).as_slice(), [Out::Scroll { .. }]));
    }

    #[test]
    fn a_second_tap_nearby_lands_on_the_first_ones_spot() {
        let mut g = Gestures::default();
        let t0 = Instant::now();
        g.down(1, at(100.0, 100.0), t0, Zone::Plain);
        g.up(1, at(100.0, 100.0), ms(t0, 50));
        g.down(2, at(112.0, 96.0), ms(t0, 200), Zone::Plain);
        assert_eq!(g.up(2, at(112.0, 96.0), ms(t0, 250))[1], Out::Press(at(100.0, 100.0)));
        // Too late: its own spot.
        g.down(3, at(112.0, 96.0), ms(t0, 900), Zone::Plain);
        assert_eq!(g.up(3, at(112.0, 96.0), ms(t0, 950))[1], Out::Press(at(112.0, 96.0)));
    }

    #[test]
    fn a_second_finger_is_ignored() {
        let mut g = Gestures::default();
        let t0 = Instant::now();
        g.down(1, at(10.0, 10.0), t0, Zone::Plain);
        assert!(g.down(2, at(90.0, 90.0), ms(t0, 10), Zone::Direct).is_empty());
        assert!(g.moved(2, at(10.0, 200.0), ms(t0, 20)).is_empty());
        assert!(g.up(2, at(10.0, 200.0), ms(t0, 30)).is_empty());
        assert_eq!(g.up(1, at(10.0, 10.0), ms(t0, 40)).len(), 5);
    }

    #[test]
    fn the_swiped_content_follows_less_the_further_it_goes() {
        assert_eq!(swipe_offset(0.0), 0.0);
        assert!(swipe_offset(40.0) > 15.0 && swipe_offset(40.0) < 22.0);
        assert!(swipe_offset(-400.0) < -60.0 && swipe_offset(-400.0) > -SWIPE_MAX);
        assert!(swipe_offset(100_000.0) < SWIPE_MAX);
    }
}
