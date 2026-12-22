//! `Trail`: the rows of a menu with one highlight that follows the pointer.
//! It glides from row to row on a spring instead of each row lighting up by
//! itself, and fades out when the pointer leaves. Frames are asked for only
//! while it moves; with motion off it jumps.
use crate::ui::spring::Spring;
use crate::ui::theme;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad, Renderer as _};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, overlay, Clipboard, Shell};
use iced::{window, Background, Border, Element, Event, Length, Point, Rectangle, Size, Vector};
use std::time::Instant;

/// Anything thinner than this in the list is a divider, not a row.
const THIN: f32 = 12.0;

pub struct Trail<'a, Message> {
    rows: Element<'a, Message>,
    enabled: bool,
}

/// `rows` is a column. Its thin children are dividers; the rest light up under
/// the pointer, so they shouldn't do that themselves. `enabled` is the motion setting.
pub fn trail<'a, Message>(rows: impl Into<Element<'a, Message>>, enabled: bool) -> Trail<'a, Message> {
    Trail { rows: rows.into(), enabled }
}

#[derive(Debug, Clone, Copy)]
struct State {
    /// The highlight's top and height, from the top of the list.
    top: Spring,
    height: Spring,
    /// How much of it shows (0..1).
    shown: Spring,
    last: Option<Instant>,
}

impl Default for State {
    fn default() -> Self {
        Self { top: Spring::with(0.0, 900.0, 56.0), height: Spring::with(0.0, 900.0, 56.0), shown: Spring::with(0.0, 700.0, 53.0), last: None }
    }
}

impl State {
    fn moving(&self) -> bool {
        !self.top.settled() || !self.height.settled() || !self.shown.settled()
    }

    /// Points the highlight at a row (none: the pointer left the list).
    /// Reports whether anything changed.
    fn aim(&mut self, row: Option<(f32, f32)>, enabled: bool) -> bool {
        let before = (self.top.target, self.height.target, self.shown.target);
        match row {
            Some((top, height)) => {
                // Out of sight it doesn't glide in from where it was last.
                if enabled && self.shown.value > 0.02 {
                    self.top.set(top);
                    self.height.set(height);
                } else {
                    self.top.snap(top);
                    self.height.snap(height);
                }
                self.shown.set(1.0);
            }
            None => self.shown.set(0.0),
        }
        if !enabled {
            self.shown.snap(self.shown.target);
        }
        before != (self.top.target, self.height.target, self.shown.target)
    }

    fn step(&mut self, dt: f32) {
        for spring in [&mut self.top, &mut self.height, &mut self.shown] {
            spring.step(dt);
        }
        // Within a fraction of a pixel, it's there.
        for spring in [&mut self.top, &mut self.height] {
            if (spring.value - spring.target).abs() < 0.2 && spring.velocity.abs() < 6.0 {
                spring.snap(spring.target);
            }
        }
    }
}

/// The row at `y`: its top and height. Over a divider, the row nearest to it.
fn row_at(rows: impl Iterator<Item = (f32, f32)>, y: f32) -> Option<(f32, f32)> {
    rows.filter(|(_, height)| *height >= THIN).min_by(|a, b| {
        let away = |(top, height): &(f32, f32)| (top - y).max(y - top - height).max(0.0);
        away(a).total_cmp(&away(b))
    })
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Trail<'_, Message> {
    fn size(&self) -> Size<Length> {
        self.rows.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.rows.as_widget().size_hint()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.rows)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.rows));
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let rows = self.rows.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(rows.size(), vec![rows])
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
        let Some(rows) = layout.children().next() else { return };
        let state = tree.state.downcast_ref::<State>();
        let shown = state.shown.value.clamp(0.0, 1.0);
        if shown > 0.01 && state.height.value > 0.0 {
            let b = layout.bounds();
            renderer.fill_quad(
                Quad {
                    bounds: Rectangle::new(Point::new(b.x, b.y + state.top.value), Size::new(b.width, state.height.value)),
                    border: Border { radius: theme::radius_row().into(), ..Border::default() },
                    ..Quad::default()
                },
                Background::Color(theme::fade(theme::active(), shown)),
            );
        }
        self.rows.as_widget().draw(&tree.children[0], renderer, theme, style, rows, cursor, viewport);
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
        let Some(rows) = layout.children().next() else { return };
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorEntered | mouse::Event::CursorLeft) => {
                let b = layout.bounds();
                let row = cursor.position_over(b).and_then(|p| row_at(rows.children().map(|r| (r.bounds().y - b.y, r.bounds().height)), p.y - b.y));
                if state.aim(row, self.enabled) {
                    shell.request_redraw();
                }
            }
            Event::Window(window::Event::RedrawRequested(now)) => {
                if state.moving() {
                    let dt = state.last.map_or(1.0 / 60.0, |l| now.saturating_duration_since(l).as_secs_f32()).min(0.05);
                    state.step(dt);
                    state.last = Some(*now);
                    shell.request_redraw();
                } else {
                    state.last = None;
                }
            }
            _ => {}
        }
        self.rows.as_widget_mut().update(&mut tree.children[0], event, rows, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        layout
            .children()
            .next()
            .map(|rows| self.rows.as_widget().mouse_interaction(&tree.children[0], rows, cursor, viewport, renderer))
            .unwrap_or_default()
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        if let Some(rows) = layout.children().next() {
            self.rows.as_widget_mut().operate(&mut tree.children[0], rows, renderer, operation);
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
        let rows = layout.children().next()?;
        self.rows.as_widget_mut().overlay(&mut tree.children[0], rows, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<Trail<'a, Message>> for Element<'a, Message> {
    fn from(t: Trail<'a, Message>) -> Self {
        Element::new(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_row_lights_up_and_dividers_never_do() {
        let rows = [(0.0, 32.0), (34.0, 9.0), (45.0, 32.0)];
        assert_eq!(row_at(rows.into_iter(), 10.0), Some((0.0, 32.0)));
        assert_eq!(row_at(rows.into_iter(), 36.0), Some((0.0, 32.0)), "the top of the divider belongs to the row above");
        assert_eq!(row_at(rows.into_iter(), 43.0), Some((45.0, 32.0)));
        assert_eq!(row_at(std::iter::empty(), 5.0), None);
    }

    #[test]
    fn it_appears_in_place_glides_on_and_fades_out() {
        let mut state = State::default();
        assert!(state.aim(Some((40.0, 32.0)), true));
        assert_eq!((state.top.value, state.height.value), (40.0, 32.0), "no gliding in from the top");
        assert!(!state.aim(Some((40.0, 32.0)), true), "the same row again changes nothing");
        while state.moving() {
            state.step(1.0 / 60.0);
        }
        assert!(state.aim(Some((74.0, 32.0)), true));
        state.step(1.0 / 60.0);
        assert!(state.top.value > 40.0 && state.top.value < 74.0);
        let mut frames = 0;
        while state.moving() {
            state.step(1.0 / 60.0);
            frames += 1;
        }
        assert!(frames < 30, "took {frames} frames");
        assert!(state.aim(None, true) && state.moving());
        assert_eq!(state.top.target, 74.0, "it fades where it is");
        // With motion off everything is there at once.
        let mut state = State::default();
        state.aim(Some((40.0, 32.0)), false);
        state.aim(Some((74.0, 32.0)), false);
        assert!(!state.moving() && state.top.value == 74.0 && state.shown.value == 1.0);
    }
}
