//! `Glide`: a row of options with one pill behind the chosen one. When the
//! choice changes, the pill glides over to it on a spring, stretching to the
//! new option's width on the way, instead of jumping. The pill is laid out
//! where the spring has it each frame, so glass in it refracts from the right
//! place. Frames are asked for only while it moves; with motion off it jumps.
use crate::ui::spring::Spring;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, overlay, Clipboard, Shell};
use iced::{window, Element, Event, Length, Rectangle, Size, Vector};
use std::time::Instant;

/// Quick, with the slightest overshoot.
const STIFFNESS: f32 = 420.0;
const DAMPING: f32 = 34.0;

pub struct Glide<'a, Message> {
    pill: Element<'a, Message>,
    row: Element<'a, Message>,
    selected: usize,
    enabled: bool,
}

/// `row`, with `pill` behind its child number `selected`. The pill should
/// fill the space it is given. `enabled` is the motion setting.
pub fn glide<'a, Message>(pill: impl Into<Element<'a, Message>>, row: impl Into<Element<'a, Message>>, selected: usize, enabled: bool) -> Glide<'a, Message> {
    Glide { pill: pill.into(), row: row.into(), selected, enabled }
}

#[derive(Debug, Clone, Copy)]
struct State {
    x: Spring,
    width: Spring,
    /// Where the pill was told to go at the last layout.
    target: Option<Rectangle>,
    last: Option<Instant>,
}

impl Default for State {
    fn default() -> Self {
        Self { x: Spring::with(0.0, STIFFNESS, DAMPING), width: Spring::with(0.0, STIFFNESS, DAMPING), target: None, last: None }
    }
}

impl State {
    fn moving(&self) -> bool {
        !self.x.settled() || !self.width.settled()
    }

    /// Advances both springs; within a fraction of a pixel, they're there.
    fn step(&mut self, dt: f32) {
        self.x.step(dt);
        self.width.step(dt);
        let near = |s: &Spring| (s.value - s.target).abs() < 0.2 && s.velocity.abs() < 4.0;
        if near(&self.x) && near(&self.width) {
            self.x.snap(self.x.target);
            self.width.snap(self.width.target);
        }
    }

    /// Aims the pill at `to`; the first time, or with motion off, it is put there.
    fn aim(&mut self, to: Rectangle, enabled: bool) {
        if self.target.is_none() || !enabled {
            self.x.snap(to.x);
            self.width.snap(to.width);
        } else {
            self.x.set(to.x);
            self.width.set(to.width);
        }
        self.target = Some(to);
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Glide<'_, Message> {
    fn size(&self) -> Size<Length> {
        self.row.as_widget().size()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.pill), Tree::new(&self.row)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.pill, &self.row]);
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let row = self.row.as_widget_mut().layout(&mut tree.children[1], renderer, limits);
        let state = tree.state.downcast_mut::<State>();
        let Some(chosen) = row.children().get(self.selected).map(layout::Node::bounds) else {
            let pill = self.pill.as_widget_mut().layout(&mut tree.children[0], renderer, &layout::Limits::new(Size::ZERO, Size::ZERO));
            return layout::Node::with_children(row.size(), vec![pill, row]);
        };
        if state.target != Some(chosen) {
            state.aim(chosen, self.enabled);
        }
        let (x, width) = (state.x.value, state.width.value.max(0.0));
        let size = Size::new(width, chosen.height);
        let pill = self.pill.as_widget_mut().layout(&mut tree.children[0], renderer, &layout::Limits::new(size, size)).move_to((x, chosen.y));
        layout::Node::with_children(row.size(), vec![pill, row])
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
        let mut parts = layout.children();
        let (Some(pill), Some(row)) = (parts.next(), parts.next()) else { return };
        self.pill.as_widget().draw(&tree.children[0], renderer, theme, style, pill, cursor, viewport);
        self.row.as_widget().draw(&tree.children[1], renderer, theme, style, row, cursor, viewport);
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
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let state = tree.state.downcast_mut::<State>();
            // A change of layout has iced send the same event again: one step a frame is enough.
            let stepped = state.last == Some(*now);
            if state.moving() && !stepped {
                let dt = state.last.map_or(1.0 / 60.0, |l| now.saturating_duration_since(l).as_secs_f32());
                state.step(dt);
                state.last = Some(*now);
                shell.invalidate_layout();
            }
            if state.moving() || stepped {
                shell.request_redraw();
            } else {
                state.last = None;
            }
        }
        if let Some(row) = layout.children().nth(1) {
            self.row.as_widget_mut().update(&mut tree.children[1], event, row, cursor, renderer, clipboard, shell, viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        layout
            .children()
            .nth(1)
            .map(|row| self.row.as_widget().mouse_interaction(&tree.children[1], row, cursor, viewport, renderer))
            .unwrap_or_default()
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        if let Some(row) = layout.children().nth(1) {
            self.row.as_widget_mut().operate(&mut tree.children[1], row, renderer, operation);
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        let row = layout.children().nth(1)?;
        self.row.as_widget_mut().overlay(&mut tree.children[1], row, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<Glide<'a, Message>> for Element<'a, Message> {
    fn from(g: Glide<'a, Message>) -> Self {
        Element::new(g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, width: f32) -> Rectangle {
        Rectangle { x, y: 0.0, width, height: 26.0 }
    }

    #[test]
    fn the_pill_starts_on_the_choice_then_glides_to_the_next() {
        let mut state = State::default();
        state.aim(rect(2.0, 60.0), true);
        assert_eq!((state.x.value, state.width.value), (2.0, 60.0));
        assert!(!state.moving());
        state.aim(rect(64.0, 90.0), true);
        assert!(state.moving());
        let mut t = 0.0;
        let mut furthest = 0.0f32;
        while state.moving() && t < 1.0 {
            state.step(1.0 / 60.0);
            furthest = furthest.max(state.x.value);
            t += 1.0 / 60.0;
        }
        assert!(t < 0.6, "took {t}s");
        assert!(furthest < 64.0 + 3.0, "overshot to {furthest}");
        assert_eq!((state.x.value, state.width.value), (64.0, 90.0));
    }

    #[test]
    fn with_motion_off_it_jumps() {
        let mut state = State::default();
        state.aim(rect(2.0, 60.0), false);
        state.aim(rect(64.0, 90.0), false);
        assert!(!state.moving());
        assert_eq!(state.x.value, 64.0);
    }
}
