//! `Grow` opens a menu or popover out of the point that was clicked: the
//! content is drawn scaled about that point on a short damped spring, from
//! 80 % to full size with a 1 % overshoot. Only drawing is scaled; layout and
//! hit-testing use the final size, and the cursor is mapped back so hover
//! matches what is drawn. It asks for frames only while it grows (a third of
//! a second), and with motion off it draws the content as it is.
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, overlay, Clipboard, Shell};
use iced::{window, Element, Event, Length, Point, Rectangle, Size, Transformation, Vector};
use std::time::Instant;

/// After this the content is at full size (the spring is within 0.2 %).
const SETTLE: f32 = 0.34;

/// The scale `t` seconds after opening.
pub fn scale(t: f32) -> f32 {
    if t >= SETTLE {
        return 1.0;
    }
    1.0 - 0.2 * (-t / 0.055).exp() * (t * 19.0).cos()
}

pub struct Grow<'a, Message> {
    content: Element<'a, Message>,
    origin: Point,
    enabled: bool,
}

struct State {
    origin: Point,
    opened: Instant,
}

/// Grows `content` out of `origin` (window coordinates) when it first shows,
/// and again whenever the origin moves. `enabled` is the motion setting.
pub fn grow<'a, Message>(content: impl Into<Element<'a, Message>>, origin: Point, enabled: bool) -> Grow<'a, Message> {
    Grow { content: content.into(), origin, enabled }
}

impl<Message> Grow<'_, Message> {
    fn transformation(&self, state: &State) -> Option<Transformation> {
        if !self.enabled {
            return None;
        }
        let s = scale(state.opened.elapsed().as_secs_f32());
        (s != 1.0).then(|| {
            let o = state.origin;
            Transformation::translate(o.x, o.y) * Transformation::scale(s) * Transformation::translate(-o.x, -o.y)
        })
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Grow<'_, Message> {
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
        let state = tree.state.downcast_mut::<State>();
        if state.origin != self.origin {
            *state = State { origin: self.origin, opened: Instant::now() };
        }
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State { origin: self.origin, opened: Instant::now() })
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
        match self.transformation(tree.state.downcast_ref::<State>()) {
            None => self.content.as_widget().draw(content, renderer, theme, style, layout, cursor, viewport),
            Some(t) => {
                let inverse = t.inverse();
                let cursor = match cursor {
                    mouse::Cursor::Available(p) => mouse::Cursor::Available(p * inverse),
                    mouse::Cursor::Levitating(p) => mouse::Cursor::Levitating(p * inverse),
                    mouse::Cursor::Unavailable => mouse::Cursor::Unavailable,
                };
                let viewport = *viewport * inverse;
                renderer.with_transformation(t, |renderer| {
                    self.content.as_widget().draw(content, renderer, theme, style, layout, cursor, &viewport);
                });
            }
        }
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
        if let Event::Window(window::Event::RedrawRequested(_)) = event {
            let state = tree.state.downcast_ref::<State>();
            if self.enabled && state.opened.elapsed().as_secs_f32() < SETTLE {
                shell.request_redraw();
            }
        }
        self.content
            .as_widget_mut()
            .update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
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

impl<'a, Message: 'a> From<Grow<'a, Message>> for Element<'a, Message> {
    fn from(g: Grow<'a, Message>) -> Self {
        Element::new(g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grows_from_eighty_percent_and_settles_at_full_size() {
        assert!((scale(0.0) - 0.8).abs() < 1e-6);
        // Past full size for a moment, by about 1 %.
        let peak = (0..340).map(|ms| scale(ms as f32 / 1000.0)).fold(0.0, f32::max);
        assert!(peak > 1.005 && peak < 1.015, "peak {peak}");
        assert!((scale(SETTLE - 0.001) - 1.0).abs() < 0.002);
        assert_eq!(scale(SETTLE), 1.0);
    }
}
