//! An on/off switch whose knob travels on a spring. It stretches a little
//! while it moves, squashes against the end of the track when it arrives,
//! and widens while it is held down (the press anticipates the flip, which
//! happens on release, over the switch). The track takes the accent colour
//! as the knob crosses it. Frames are asked for only while the knob moves;
//! with motion off it jumps, as a plain switch does.
use crate::ui::theme;
use iced::widget::canvas::{self, Action, Frame, Geometry, Path};
use iced::{mouse, window, Color, Element, Event, Point, Rectangle, Renderer, Size, Theme};
use std::time::Instant;

/// The switch is this tall and twice as wide, as iced's toggler at size 18.
const HEIGHT: f32 = 18.0;
const WIDTH: f32 = 36.0;
const PAD: f32 = 1.8;
const KNOB: f32 = HEIGHT - 2.0 * PAD;
/// How far the knob's centre moves from off to on.
const TRAVEL: f32 = WIDTH - 2.0 * PAD - KNOB;
/// A lively spring: about 6 % past the end, which becomes the squash.
const STIFFNESS: f32 = 520.0;
const DAMPING: f32 = 30.0;
/// Widest stretch, in px, at this speed (track lengths a second) and above.
const STRETCH: f32 = 5.0;
const FAST: f32 = 14.0;
/// Held down, the knob is this much wider.
const HELD: f32 = 3.5;

pub struct Switch<'a, Message> {
    on: bool,
    motion: bool,
    on_toggle: Option<Box<dyn Fn(bool) -> Message + 'a>>,
}

/// A switch showing `on`. `motion` is the motion setting. Without
/// `on_toggle` it is greyed out and takes no clicks.
pub fn switch<'a, Message>(on: bool, motion: bool) -> Switch<'a, Message> {
    Switch { on, motion, on_toggle: None }
}

impl<'a, Message> Switch<'a, Message> {
    pub fn on_toggle(mut self, f: impl Fn(bool) -> Message + 'a) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }

    pub fn on_toggle_maybe(mut self, f: Option<impl Fn(bool) -> Message + 'a>) -> Self {
        self.on_toggle = f.map(|f| Box::new(f) as Box<dyn Fn(bool) -> Message + 'a>);
        self
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Knob {
    /// 0 off, 1 on; past either end while it overshoots.
    x: f32,
    velocity: f32,
    last: Option<Instant>,
    /// Set at the first frame, so a switch first seen on doesn't slide there.
    placed: bool,
    pressed: bool,
    hovered: bool,
}

impl Knob {
    fn settled(&self, target: f32) -> bool {
        (self.x - target).abs() < 0.002 && self.velocity.abs() < 0.02
    }

    fn step(&mut self, target: f32, dt: f32) {
        let steps = (dt / 0.004).ceil().clamp(1.0, 16.0) as usize;
        let h = dt.min(0.05) / steps as f32;
        for _ in 0..steps {
            let force = -STIFFNESS * (self.x - target) - crate::ui::theme::if_fresh(46.0, DAMPING) * self.velocity;
            self.velocity += force * h;
            self.x += self.velocity * h;
        }
        if self.settled(target) {
            self.x = target;
            self.velocity = 0.0;
        }
    }

    /// Where the knob is drawn: its left edge and size, in px from the
    /// switch's top left.
    fn shape(&self, held: bool) -> (Point, Size) {
        let at = self.x.clamp(0.0, 1.0);
        let past = (self.x - at).abs() * TRAVEL;
        let stretch = (self.velocity.abs() / FAST).min(1.0) * STRETCH * crate::ui::theme::if_fresh(0.4, 1.0);
        let w = KNOB + stretch + if held { HELD } else { 0.0 } - past * 1.2;
        let h = KNOB - stretch * 0.12 + past * 0.6;
        let centre = PAD + KNOB / 2.0 + at * TRAVEL;
        let left = (centre - w / 2.0).clamp(PAD, WIDTH - PAD - w);
        (Point::new(left, (HEIGHT - h) / 2.0), Size::new(w, h))
    }
}


impl<Message> canvas::Program<Message> for Switch<'_, Message> {
    type State = Knob;

    fn update(&self, knob: &mut Knob, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<Message>> {
        let enabled = self.on_toggle.is_some();
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                let target = if self.on { 1.0 } else { 0.0 };
                if !knob.placed || !self.motion {
                    knob.x = target;
                    knob.velocity = 0.0;
                    knob.placed = true;
                    knob.last = None;
                    return None;
                }
                if knob.settled(target) {
                    knob.last = None;
                    return None;
                }
                let dt = knob.last.map_or(1.0 / 60.0, |l| now.saturating_duration_since(l).as_secs_f32());
                knob.step(target, dt);
                knob.last = Some(*now);
                Some(Action::request_redraw())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let over = cursor.is_over(bounds);
                (over != knob.hovered).then(|| {
                    knob.hovered = over;
                    Action::request_redraw()
                })
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if enabled && cursor.is_over(bounds) => {
                knob.pressed = true;
                Some(Action::request_redraw().and_capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if knob.pressed => {
                knob.pressed = false;
                match &self.on_toggle {
                    Some(f) if cursor.is_over(bounds) => Some(Action::publish(f(!self.on)).and_capture()),
                    _ => Some(Action::request_redraw()),
                }
            }
            _ => None,
        }
    }

    fn draw(&self, knob: &Knob, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let enabled = self.on_toggle.is_some();
        let mut frame = Frame::new(renderer, bounds.size());
        let mut knob = *knob;
        if !knob.placed {
            knob.x = if self.on { 1.0 } else { 0.0 };
        }
        // The track fills with the accent as the knob crosses; the rest is
        // the look's own (`theme::switch_paint`).
        let paint = theme::switch_paint(knob.x, knob.hovered && enabled);
        let dim = if enabled { 1.0 } else { 0.5 };
        frame.fill(&Path::rounded_rectangle(Point::ORIGIN, Size::new(WIDTH, HEIGHT), (HEIGHT / 2.0).into()), theme::fade(paint.track, dim));
        if paint.line.a > 0.0 && paint.line_width > 0.0 {
            let inset = paint.line_width / 2.0;
            let edge = Path::rounded_rectangle(Point::new(inset, inset), Size::new(WIDTH - 2.0 * inset, HEIGHT - 2.0 * inset), (HEIGHT / 2.0 - inset).into());
            frame.stroke(&edge, canvas::Stroke::default().with_width(paint.line_width).with_color(theme::fade(paint.line, dim)));
        }
        let (at, size) = knob.shape(knob.pressed && enabled);
        // Smaller knobs keep their centre.
        let k = paint.knob_scale;
        let at = Point::new(at.x + size.width * (1.0 - k) / 2.0, at.y + size.height * (1.0 - k) / 2.0);
        let size = Size::new(size.width * k, size.height * k);
        let radius = (size.height.min(size.width) / 2.0).into();
        if paint.shade > 0.0 {
            // A soft contact shadow under the knob gives it some body.
            let shade = Path::rounded_rectangle(Point::new(at.x, at.y + 0.8), size, radius);
            frame.fill(&shade, Color::from_rgba(0.0, 0.0, 0.0, paint.shade));
        }
        frame.fill(&Path::rounded_rectangle(at, size, radius), theme::fade(paint.knob, if enabled { 1.0 } else { 0.7 }));
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, _: &Knob, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if self.on_toggle.is_some() && cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

impl<'a, Message: 'a> From<Switch<'a, Message>> for Element<'a, Message> {
    fn from(s: Switch<'a, Message>) -> Self {
        canvas::Canvas::new(s).width(WIDTH).height(HEIGHT).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the knob towards `target` at 60 frames a second, noting the
    /// furthest it went and the fastest.
    fn run(knob: &mut Knob, target: f32) -> (f32, f32, f32) {
        let (mut furthest, mut fastest, mut t) = (knob.x, 0.0f32, 0.0);
        while !knob.settled(target) && t < 2.0 {
            knob.step(target, 1.0 / 60.0);
            furthest = if (knob.x - 0.5).abs() > (furthest - 0.5).abs() { knob.x } else { furthest };
            fastest = fastest.max(knob.velocity.abs());
            t += 1.0 / 60.0;
        }
        (furthest, fastest, t)
    }

    #[test]
    fn the_knob_overshoots_a_little_and_settles_quickly() {
        let mut knob = Knob { placed: true, ..Knob::default() };
        let (furthest, fastest, t) = run(&mut knob, 1.0);
        assert!(furthest > 1.02 && furthest < 1.12, "went to {furthest}");
        assert!(fastest > FAST * 0.5, "top speed {fastest}");
        assert!(t < 0.6, "took {t}s");
        assert_eq!(knob.x, 1.0);
    }

    #[test]
    fn it_stretches_while_moving_and_squashes_at_the_end() {
        let at_rest = Knob { x: 0.0, ..Knob::default() }.shape(false).1;
        assert_eq!(at_rest, Size::new(KNOB, KNOB));
        let moving = Knob { x: 0.5, velocity: FAST, ..Knob::default() }.shape(false).1;
        assert!(moving.width > KNOB + 4.0 && moving.height < KNOB);
        let squashed = Knob { x: 1.05, velocity: 0.0, ..Knob::default() }.shape(false).1;
        assert!(squashed.width < KNOB && squashed.height > KNOB);
    }

    #[test]
    fn it_stays_inside_the_track() {
        for x in [-0.1, 0.0, 0.3, 1.0, 1.1] {
            for held in [false, true] {
                let (at, size) = Knob { x, velocity: FAST, ..Knob::default() }.shape(held);
                assert!(at.x >= PAD - 0.01 && at.x + size.width <= WIDTH - PAD + 0.01, "x {x}: {at:?} {size:?}");
            }
        }
    }

    #[test]
    fn held_down_it_widens_towards_the_middle() {
        let (at, size) = Knob { x: 0.0, ..Knob::default() }.shape(true);
        assert_eq!(at.x, PAD);
        assert!(size.width > KNOB + 3.0);
        let (at, size) = Knob { x: 1.0, ..Knob::default() }.shape(true);
        assert!((at.x + size.width - (WIDTH - PAD)).abs() < 0.01);
    }
}
