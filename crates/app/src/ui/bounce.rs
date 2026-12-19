//! `Bounce`: a rubber band at the ends of a scrolling list. Wheel or touchpad
//! movement the list can't take at its top or bottom pulls the content a
//! little past the edge, and a spring settles it back, with less give the
//! further it's pulled. It reads the list's scroll position before and after
//! each wheel step (through a widget operation), so it only stretches when
//! the list really is at an end. Frames are asked for only while it moves,
//! and with motion off it is just the list.
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::operation::Scrollable;
use iced::advanced::widget::{tree, Id, Operation, Tree, Widget};
use iced::advanced::{mouse, overlay, Clipboard, Shell};
use iced::{window, Element, Event, Length, Rectangle, Size, Vector};
use std::time::Instant;

/// A critically damped spring: out and back without wobbling.
const STIFFNESS: f32 = 320.0;
const DAMPING: f32 = 35.8;
/// It never stretches further than this.
const MAX: f32 = 72.0;
/// Velocity per pixel of movement the list couldn't take.
const KICK: f32 = 14.0;

pub struct Bounce<'a, Message> {
    content: Element<'a, Message>,
    enabled: bool,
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
    Bounce { content: content.into(), enabled }
}

/// Where the list is scrolled to, and how far it can go.
#[derive(Debug, Clone, Copy)]
struct Scroll {
    y: f32,
    max: f32,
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

impl<Message> Bounce<'_, Message> {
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
        let state = tree.state.downcast_ref::<(State, bool)>().0;
        let mut want = want;
        if state.pulled != 0.0 && want * state.pulled < 0.0 {
            let pulled = state.pulled + want;
            if pulled * state.pulled > 0.0 {
                tree.state.downcast_mut::<(State, bool)>().0.hold(pulled);
                shell.request_redraw();
                return;
            }
            // Back past the end: the rest scrolls the list.
            tree.state.downcast_mut::<(State, bool)>().0 = State::default();
            want = pulled;
            shell.request_redraw();
        }
        let before = self.probe(tree, layout, renderer);
        let event = Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -want } });
        let offset = tree.state.downcast_ref::<(State, bool)>().0.offset;
        self.content.as_widget_mut().update(&mut tree.children[0], &event, layout, shifted(cursor, offset), renderer, clipboard, shell, viewport);
        let after = self.probe(tree, layout, renderer);
        if let (Some(before), Some(after)) = (before, after) {
            let leftover = want - (after.y - before.y);
            let at_top = leftover < 0.0 && after.y <= 0.5;
            let at_bottom = leftover > 0.0 && after.y >= after.max - 0.5;
            if (at_top || at_bottom) && leftover.abs() > 0.5 {
                let pulled = tree.state.downcast_ref::<(State, bool)>().0.pulled + leftover;
                tree.state.downcast_mut::<(State, bool)>().0.hold(pulled);
                shell.request_redraw();
            }
        }
    }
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
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<(State, bool)>()
    }

    fn state(&self) -> tree::State {
        // The state, and whether Shift is held.
        tree::State::new((State::default(), false))
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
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
        let offset = tree.state.downcast_ref::<(State, bool)>().0.offset.round();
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

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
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
        let (state, shift) = *tree.state.downcast_ref::<(State, bool)>();
        match event {
            Event::Keyboard(iced::keyboard::Event::ModifiersChanged(mods)) => {
                tree.state.downcast_mut::<(State, bool)>().1 = mods.shift();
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
                tree.state.downcast_mut::<(State, bool)>().0 = next;
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta: delta @ mouse::ScrollDelta::Pixels { .. } }) if self.enabled && crate::ui::touch::scrolling() && cursor.is_over(layout.bounds()) => {
                self.follow(tree, wanted(delta, shift), layout, cursor, renderer, clipboard, shell, viewport);
                return;
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if self.enabled && cursor.is_over(layout.bounds()) => {
                let want = wanted(delta, shift);
                let before = self.probe(tree, layout, renderer);
                self.content
                    .as_widget_mut()
                    .update(&mut tree.children[0], event, layout, shifted(cursor, state.offset), renderer, clipboard, shell, viewport);
                let after = self.probe(tree, layout, renderer);
                if let (Some(before), Some(after)) = (before, after) {
                    let leftover = want - (after.y - before.y);
                    let at_top = leftover < 0.0 && after.y <= 0.5;
                    let at_bottom = leftover > 0.0 && after.y >= after.max - 0.5;
                    if (at_top || at_bottom) && leftover.abs() > 0.5 {
                        let mut next = state;
                        next.pull(leftover);
                        next.last = None;
                        tree.state.downcast_mut::<(State, bool)>().0 = next;
                        shell.request_redraw();
                    }
                }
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
        let offset = tree.state.downcast_ref::<(State, bool)>().0.offset;
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, shifted(cursor, offset), viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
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
