//! `Bounce`: a rubber band at the ends of a scrolling list. Wheel or touchpad
//! movement the list can't take at its top or bottom pulls the content a
//! little past the edge, and a spring settles it back, with less give the
//! further it's pulled. It reads the list's scroll position before and after
//! each wheel step (through a widget operation), so it only stretches when
//! the list really is at an end. A notch of a mouse wheel also glides: the
//! list goes the same way as it would at once, over a moment. Touchpads and
//! fingers send small steps of their own, so those go straight through.
//! Frames are asked for only while it moves, and with motion off it is just
//! the list.
use iced::advanced::layout::Layout;
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::operation::Scrollable;
use iced::advanced::widget::{tree, Id, Operation, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::widget::scrollable::AbsoluteOffset;
use iced::{window, Element, Event, Rectangle, Vector};
use std::cell::Cell;
use std::time::Instant;

/// A critically damped spring: out and back without wobbling.
const STIFFNESS: f32 = 320.0;
const DAMPING: f32 = 35.8;
/// It never stretches further than this.
const MAX: f32 = 72.0;
/// Velocity per pixel of movement the list couldn't take.
const KICK: f32 = 14.0;

/// How quickly a glide gets there: most of the way in an eighth of a second.
const OMEGA: f32 = 22.0;
/// How much of its speed a notch gives it at once, so that it answers the finger.
const START: f32 = 0.5;
/// This close to the end of the list, what it can't take starts to stretch it.
const NEAR: f32 = 16.0;

pub struct Bounce<'a, Message> {
    content: Element<'a, Message>,
    enabled: bool,
    stretches: bool,
}

thread_local! {
    /// A list has taken the wheel's movement: one around it leaves it alone.
    static TAKEN: Cell<bool> = const { Cell::new(false) };
}

/// The stretch, whether Shift is held, and the way the wheel still has to go.
type Kept = (State, bool, Glide);

/// What is left of the way the wheel asked for, in pixels, positive downwards.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Glide {
    left: f32,
    speed: f32,
    /// What the list has no room for: it stretches by that once it's there.
    over: f32,
    /// Where it left the list. Elsewhere, something else has moved it since.
    at: f32,
    last: Option<Instant>,
}

impl Glide {
    fn moving(&self) -> bool {
        self.left != 0.0
    }

    /// Another `want` pixels for a list that is at `list.y`.
    fn add(&mut self, want: f32, list: Scroll) {
        if self.left * want < 0.0 {
            // The other way: at once, not after the rest of this one.
            *self = Self { last: self.last, ..Self::default() };
        }
        let wished = list.y + self.left + want;
        let to = wished.clamp(0.0, list.max);
        self.left = to - list.y;
        self.over += wished - to;
        self.speed += want * OMEGA * START;
        self.steady();
        self.at = list.y;
    }

    /// Never so fast that it would go past its end.
    fn steady(&mut self) {
        let most = self.left.abs() * OMEGA;
        self.speed = self.speed.clamp(-most, most);
    }

    /// How far it goes in `dt` seconds: a critically damped spring, exactly,
    /// so the pictures a second make no difference.
    fn step(&mut self, dt: f32) -> f32 {
        let (from, fall) = (self.left, (-OMEGA * dt).exp());
        let toward = self.speed - OMEGA * from;
        let rest = (from - toward * dt) * fall;
        self.speed = (toward + OMEGA * (from - toward * dt)) * fall;
        self.left = if rest.abs() < 0.5 || rest * from < 0.0 { 0.0 } else { rest };
        self.steady();
        from - self.left
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct State {
    offset: f32,
    velocity: f32,
    last: Option<Instant>,
    /// A finger's movement past the end, while it holds the list there.
    pulled: f32,
}

impl State {
    fn moving(&self) -> bool {
        self.offset.abs() > 0.05 || self.velocity.abs() > 0.5
    }

    /// Movement the list couldn't take: `leftover` pixels, positive when
    /// pushing down past the bottom.
    fn pull(&mut self, leftover: f32) {
        let give = (1.0 - self.offset.abs() / MAX).clamp(0.0, 1.0).powi(2);
        // Past the top the content moves down; past the bottom, up.
        self.velocity -= leftover.clamp(-120.0, 120.0) * KICK * give;
    }

    /// A finger holds the list `pulled` pixels past its end: the content
    /// follows, with less give the further it goes.
    fn hold(&mut self, pulled: f32) {
        self.pulled = pulled;
        let x = pulled.abs() * 0.55;
        self.offset = -pulled.signum() * MAX * (1.0 - 1.0 / (x / MAX + 1.0));
        self.velocity = 0.0;
        self.last = None;
    }

    fn step(&mut self, dt: f32) {
        let steps = (dt / 0.004).ceil().clamp(1.0, 16.0) as usize;
        let h = dt.min(0.05) / steps as f32;
        for _ in 0..steps {
            let force = -STIFFNESS * self.offset - DAMPING * self.velocity;
            self.velocity += force * h;
            self.offset = (self.offset + self.velocity * h).clamp(-MAX, MAX);
        }
        if !self.moving() {
            *self = State::default();
        }
    }
}

/// Gives the first scrolling list inside `content` a rubber band at its ends.
/// `enabled` is the motion setting.
pub fn bounce<'a, Message>(content: impl Into<Element<'a, Message>>, enabled: bool) -> Bounce<'a, Message> {
    Bounce { content: content.into(), enabled, stretches: true }
}

/// Where the list is scrolled to, and how far it can go.
#[derive(Debug, Clone, Copy)]
struct Scroll {
    y: f32,
    max: f32,
}

/// How many of the `want` pixels asked for were left over at an end of the
/// list, given where it was `before` and is `after`. None where it had room.
fn left_over(want: f32, before: Option<Scroll>, after: Option<Scroll>) -> Option<f32> {
    let (before, after) = (before?, after?);
    let leftover = want - (after.y - before.y);
    let at_top = leftover < 0.0 && after.y <= 0.5;
    let at_bottom = leftover > 0.0 && after.y >= after.max - 0.5;
    ((at_top || at_bottom) && leftover.abs() > 0.5).then_some(leftover)
}

#[derive(Default)]
struct Probe(Option<Scroll>);

impl Operation for Probe {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        if self.0.is_none() {
            operate(self);
        }
    }

    fn scrollable(&mut self, _id: Option<&Id>, bounds: Rectangle, content: Rectangle, translation: Vector, _state: &mut dyn Scrollable) {
        if self.0.is_none() {
            self.0 = Some(Scroll { y: translation.y, max: (content.height - bounds.height).max(0.0) });
        }
    }
}

/// Moves the first list by this much.
struct Move(Option<f32>);

impl Operation for Move {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        if self.0.is_some() {
            operate(self);
        }
    }

    fn scrollable(&mut self, _id: Option<&Id>, bounds: Rectangle, content: Rectangle, _translation: Vector, state: &mut dyn Scrollable) {
        if let Some(y) = self.0.take() {
            state.scroll_by(AbsoluteOffset { x: 0.0, y }, bounds, content);
        }
    }
}

impl<Message> Bounce<'_, Message> {
    /// For a list inside another one: at its end the other one goes on, so it doesn't stretch.
    pub fn inside(mut self) -> Self {
        self.stretches = false;
        self
    }

    fn scroll_by(&mut self, tree: &mut Tree, by: f32, layout: Layout<'_>, renderer: &iced::Renderer) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, &mut Move(Some(by)));
    }

    /// A picture's worth of the glide.
    fn glide(&mut self, tree: &mut Tree, now: Instant, layout: Layout<'_>, renderer: &iced::Renderer, shell: &mut Shell<'_, Message>) {
        let mut glide = tree.state.downcast_ref::<Kept>().2;
        let list = self.probe(tree, layout, renderer).filter(|list| (list.y - glide.at).abs() < 1.0);
        if list.is_none() {
            // Gone, or moved by something else, which then has its way.
            tree.state.downcast_mut::<Kept>().2 = Glide::default();
            return;
        }
        let dt = glide.last.map_or(1.0 / 60.0, |last| now.saturating_duration_since(last).as_secs_f32());
        glide.last = Some(now);
        let by = glide.step(dt);
        self.scroll_by(tree, by, layout, renderer);
        glide.at = self.probe(tree, layout, renderer).map_or(0.0, |list| list.y);
        let kept = tree.state.downcast_mut::<Kept>();
        if glide.over != 0.0 && glide.left.abs() < NEAR {
            if self.stretches {
                kept.0.pull(glide.over);
                kept.0.last = None;
            }
            glide.over = 0.0;
        }
        kept.2 = if glide.moving() { glide } else { Glide::default() };
        shell.request_redraw();
    }

    fn probe(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer) -> Option<Scroll> {
        let mut probe = Probe::default();
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, &mut probe);
        probe.0
    }
}

impl<Message> Bounce<'_, Message> {
    /// A finger moving the list by `want` pixels (positive downwards). Past an
    /// end the stretch follows the finger; coming back, the stretch gives way
    /// before the list scrolls again.
    #[allow(clippy::too_many_arguments)]
    fn follow(
        &mut self,
        tree: &mut Tree,
        want: f32,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<Kept>().0;
        let mut want = want;
        if state.pulled != 0.0 && want * state.pulled < 0.0 {
            let pulled = state.pulled + want;
            if pulled * state.pulled > 0.0 {
                tree.state.downcast_mut::<Kept>().0.hold(pulled);
                shell.request_redraw();
                return;
            }
            // Back past the end: the rest scrolls the list.
            tree.state.downcast_mut::<Kept>().0 = State::default();
            want = pulled;
            shell.request_redraw();
        }
        let before = self.probe(tree, layout, renderer);
        let event = Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -want } });
        let offset = tree.state.downcast_ref::<Kept>().0.offset;
        self.content.as_widget_mut().update(&mut tree.children[0], &event, layout, shifted(cursor, offset), renderer, clipboard, shell, viewport);
        let after = self.probe(tree, layout, renderer);
        if let Some(leftover) = left_over(want, before, after) {
            let pulled = tree.state.downcast_ref::<Kept>().0.pulled + leftover;
            tree.state.downcast_mut::<Kept>().0.hold(pulled);
            shell.request_redraw();
        }
    }
}

impl<Message> Bounce<'_, Message> {
    /// The list went from `before` to `after` where `want` pixels were asked for.
    fn stretch(&self, tree: &mut Tree, mut state: State, want: f32, before: Option<Scroll>, after: Option<Scroll>, shell: &mut Shell<'_, Message>) {
        if let Some(leftover) = left_over(want, before, after).filter(|_| self.stretches && !TAKEN.get()) {
            state.pull(leftover);
            state.last = None;
            tree.state.downcast_mut::<Kept>().0 = state;
            shell.request_redraw();
        }
    }
}

/// Whether this is a click of a mouse wheel, rather than one of a touchpad's
/// many small steps. A Mac tells them apart itself.
fn notch(delta: &mouse::ScrollDelta) -> bool {
    matches!(delta, mouse::ScrollDelta::Lines { y, .. } if cfg!(target_os = "macos") || y.abs() >= 1.0)
}

/// The cursor as the stretched content sees it.
fn shifted(cursor: mouse::Cursor, offset: f32) -> mouse::Cursor {
    let by = Vector::new(0.0, -offset);
    match cursor {
        mouse::Cursor::Available(p) => mouse::Cursor::Available(p + by),
        mouse::Cursor::Levitating(p) => mouse::Cursor::Levitating(p + by),
        mouse::Cursor::Unavailable => mouse::Cursor::Unavailable,
    }
}

/// The vertical movement a wheel event asks for, positive downwards, as
/// iced's scrollable measures it. Shift scrolls sideways, so it asks for none.
fn wanted(delta: &mouse::ScrollDelta, shift: bool) -> f32 {
    if shift {
        return 0.0;
    }
    match *delta {
        mouse::ScrollDelta::Lines { y, .. } => -y * 60.0,
        mouse::ScrollDelta::Pixels { y, .. } => -y,
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Bounce<'_, Message> {
    crate::ui::pass_on!(size, children, diff, layout, operate, overlay);

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Kept>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Kept::default())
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
        let content = &tree.children[0];
        let offset = tree.state.downcast_ref::<Kept>().0.offset.round();
        if offset == 0.0 {
            self.content.as_widget().draw(content, renderer, theme, style, layout, cursor, viewport);
            return;
        }
        let cursor = shifted(cursor, offset);
        let viewport = *viewport - Vector::new(0.0, offset);
        renderer.with_layer(layout.bounds(), |renderer| {
            renderer.with_translation(Vector::new(0.0, offset), |renderer| {
                self.content.as_widget().draw(content, renderer, theme, style, layout, cursor, &viewport);
            });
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
        let (state, shift, glide) = *tree.state.downcast_ref::<Kept>();
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            if glide.moving() {
                // Before the list hears of the picture, as it then tells where it is.
                self.glide(tree, *now, layout, renderer, shell);
            }
        }
        // It may just have begun to stretch.
        let state = if glide.moving() { tree.state.downcast_ref::<Kept>().0 } else { state };
        match event {
            // A press on the scrollbar, or on something in the list, holds it.
            Event::Mouse(mouse::Event::ButtonPressed(_)) | Event::Touch(_) => tree.state.downcast_mut::<Kept>().2 = Glide::default(),
            Event::Keyboard(iced::keyboard::Event::ModifiersChanged(mods)) => {
                tree.state.downcast_mut::<Kept>().1 = mods.shift();
            }
            // Held past the end by a finger: it stays where the finger has it.
            Event::Window(window::Event::RedrawRequested(_)) if state.pulled != 0.0 && crate::ui::touch::scrolling() => {}
            Event::Window(window::Event::RedrawRequested(now)) if state.moving() => {
                let mut next = state;
                // Let go: it springs back from wherever the finger left it.
                next.pulled = 0.0;
                let dt = state.last.map(|l| now.saturating_duration_since(l).as_secs_f32()).unwrap_or(1.0 / 60.0);
                next.step(dt);
                if next.moving() {
                    next.last = Some(*now);
                    shell.request_redraw();
                }
                tree.state.downcast_mut::<Kept>().0 = next;
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta: delta @ mouse::ScrollDelta::Pixels { .. } }) if self.enabled && crate::ui::touch::scrolling() && cursor.is_over(layout.bounds()) => {
                self.follow(tree, wanted(delta, shift), layout, cursor, renderer, clipboard, shell, viewport);
                return;
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if self.enabled && cursor.is_over(layout.bounds()) => {
                let want = wanted(delta, shift);
                let before = self.probe(tree, layout, renderer);
                TAKEN.set(false);
                if want != 0.0 && (glide.moving() || notch(delta)) {
                    // Something in the list may want the wheel for itself (a
                    // slider), and only the list knows. So it scrolls all the
                    // way, and if it did, back again to glide there.
                    let mut messages = Vec::new();
                    let mut inner = Shell::new(&mut messages);
                    self.content
                        .as_widget_mut()
                        .update(&mut tree.children[0], event, layout, shifted(cursor, state.offset), renderer, clipboard, &mut inner, viewport);
                    let after = self.probe(tree, layout, renderer);
                    if let (Some(before), Some(after)) = (before, after) {
                        if after.y != before.y {
                            self.scroll_by(tree, before.y - after.y, layout, renderer);
                            let glide = &mut tree.state.downcast_mut::<Kept>().2;
                            glide.add(want, before);
                            TAKEN.set(true);
                            shell.capture_event();
                            shell.request_redraw();
                            return;
                        }
                    }
                    shell.merge(inner, |message| message);
                    self.stretch(tree, state, want, before, after, shell);
                    return;
                }
                self.content
                    .as_widget_mut()
                    .update(&mut tree.children[0], event, layout, shifted(cursor, state.offset), renderer, clipboard, shell, viewport);
                let after = self.probe(tree, layout, renderer);
                self.stretch(tree, state, want, before, after, shell);
                return;
            }
            _ => {}
        }
        self.content
            .as_widget_mut()
            .update(&mut tree.children[0], event, layout, shifted(cursor, state.offset), renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let offset = tree.state.downcast_ref::<Kept>().0.offset;
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, shifted(cursor, offset), viewport, renderer)
    }
}

impl<'a, Message: 'a> From<Bounce<'a, Message>> for Element<'a, Message> {
    fn from(b: Bounce<'a, Message>) -> Self {
        Element::new(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(mut state: State) -> (f32, f32) {
        let mut peak = 0.0f32;
        let mut t = 0.0;
        while state.moving() && t < 2.0 {
            state.step(1.0 / 60.0);
            peak = if peak.abs() > state.offset.abs() { peak } else { state.offset };
            t += 1.0 / 60.0;
        }
        (peak, t)
    }

    fn glided(mut glide: Glide, rate: f32) -> (Vec<f32>, f32) {
        let mut steps = Vec::new();
        while glide.moving() && steps.len() < 500 {
            steps.push(glide.step(1.0 / rate));
        }
        let time = steps.len() as f32 / rate;
        (steps, time)
    }

    #[test]
    fn a_notch_glides_all_of_its_way_and_never_back() {
        for rate in [30.0, 60.0, 144.0, 240.0] {
            for want in [60.0, -60.0, 900.0] {
                let mut glide = Glide::default();
                glide.add(want, Scroll { y: 1000.0, max: 5000.0 });
                let (steps, time) = glided(glide, rate);
                assert!((steps.iter().sum::<f32>() - want).abs() < 0.01, "{want} at {rate}");
                assert!(steps.iter().all(|step| step * want >= 0.0), "{steps:?}");
                assert!((0.12..0.55).contains(&time), "{want} at {rate} took {time}");
            }
        }
    }

    #[test]
    fn notches_add_up_and_the_other_way_starts_at_once() {
        let list = Scroll { y: 1000.0, max: 5000.0 };
        let mut glide = Glide::default();
        for _ in 0..5 {
            glide.add(60.0, list);
        }
        assert_eq!(glide.left, 300.0);
        assert!((glided(glide, 60.0).0.iter().sum::<f32>() - 300.0).abs() < 0.01);
        glide.add(-60.0, list);
        assert_eq!(glide.left, -60.0);
        assert!(glide.speed < 0.0);
    }

    #[test]
    fn it_stops_at_the_end_and_keeps_what_was_too_much() {
        let mut glide = Glide::default();
        glide.add(60.0, Scroll { y: 4970.0, max: 5000.0 });
        assert_eq!((glide.left, glide.over), (30.0, 30.0));
        glide.add(60.0, Scroll { y: 4970.0, max: 5000.0 });
        assert_eq!((glide.left, glide.over), (30.0, 90.0));
        assert!((glided(glide, 60.0).0.iter().sum::<f32>() - 30.0).abs() < 0.01);
    }

    #[test]
    fn a_touchpad_is_let_through() {
        assert!(notch(&mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 }));
        assert!(!notch(&mouse::ScrollDelta::Pixels { x: 0.0, y: -40.0 }));
        assert_eq!(notch(&mouse::ScrollDelta::Lines { x: 0.0, y: 0.2 }), cfg!(target_os = "macos"));
    }

    #[test]
    fn a_wheel_notch_past_the_top_stretches_down_and_settles() {
        let mut state = State::default();
        state.pull(-60.0);
        let (peak, t) = settle(state);
        assert!(peak > 10.0 && peak < 30.0, "peak {peak}");
        assert!(t < 0.8, "took {t}s");
    }

    #[test]
    fn past_the_bottom_it_stretches_up() {
        let mut state = State::default();
        state.pull(60.0);
        assert!(settle(state).0 < -10.0);
    }

    #[test]
    fn it_gives_less_the_further_it_is_pulled() {
        let mut state = State { offset: MAX * 0.9, ..State::default() };
        state.pull(-120.0);
        assert!(state.velocity < 120.0 * KICK * 0.02);
        // And never past the limit.
        let mut wild = State::default();
        for _ in 0..50 {
            wild.pull(-120.0);
            wild.step(1.0 / 120.0);
        }
        assert!(wild.offset <= MAX);
    }
}
