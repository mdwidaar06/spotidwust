//! The right-hand panel's motion.
//!
//! `Drawer` slides the panel in from the window's edge and back out: its
//! width follows `shown` (0 to 1) times the panel's width plus the gap before
//! it, so the main panel beside it narrows and widens in step, while the
//! content keeps its full width and is cut off where the drawer ends.
//!
//! `Rise` lifts new content into place when `key` changes (the queue giving
//! way to the lyrics, say): it starts a few pixels low and rises on a
//! critically damped curve, cut off at its own edges so nothing spills. It
//! asks for frames only while it rises, and with motion off it does nothing.
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, overlay, Clipboard, Shell};
use iced::{window, Element, Event, Length, Point, Rectangle, Size, Transformation, Vector};
use std::time::Instant;

pub struct Drawer<'a, Message> {
    content: Element<'a, Message>,
    width: f32,
    shown: f32,
}

/// `content`, `width` px wide when open, with `shown` of it in sight.
pub fn drawer<'a, Message>(content: impl Into<Element<'a, Message>>, width: f32, shown: f32) -> Drawer<'a, Message> {
    Drawer { content: content.into(), width, shown: shown.clamp(0.0, 1.0) }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Drawer<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.width * self.shown), Length::Fill)
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let size = limits.resolve(Length::Fixed((self.width * self.shown).round()), Length::Fill, Size::ZERO);
        let full = Size::new(self.width, size.height);
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, &layout::Limits::new(full, full));
        layout::Node::with_children(size, vec![child])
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
        let Some(clip) = layout.bounds().intersection(viewport) else { return };
        let child = layout.children().next().unwrap();
        let cursor = if cursor.is_over(clip) { cursor } else { mouse::Cursor::Unavailable };
        if self.shown >= 1.0 {
            self.content.as_widget().draw(&tree.children[0], renderer, theme, style, child, cursor, viewport);
        } else {
            renderer.with_layer(clip, |renderer| {
                self.content.as_widget().draw(&tree.children[0], renderer, theme, style, child, cursor, &clip);
            });
        }
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        let child = layout.children().next().unwrap();
        self.content.as_widget_mut().operate(&mut tree.children[0], child, renderer, operation);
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
        let child = layout.children().next().unwrap();
        let cursor = if cursor.is_over(layout.bounds()) { cursor } else { mouse::Cursor::Unavailable };
        self.content.as_widget_mut().update(&mut tree.children[0], event, child, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let child = layout.children().next().unwrap();
        let cursor = if cursor.is_over(layout.bounds()) { cursor } else { mouse::Cursor::Unavailable };
        self.content.as_widget().mouse_interaction(&tree.children[0], child, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        let child = layout.children().next().unwrap();
        self.content.as_widget_mut().overlay(&mut tree.children[0], child, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<Drawer<'a, Message>> for Element<'a, Message> {
    fn from(d: Drawer<'a, Message>) -> Self {
        Element::new(d)
    }
}

/// How far below its place new content starts, in px.
const RISE: f32 = 22.0;
/// A critically damped rise, all but done after `SETTLE` seconds.
const OMEGA: f32 = 22.0;
const SETTLE: f32 = 0.36;

/// How far below its place the content is `t` seconds after it changed.
pub fn lift(t: f32) -> f32 {
    if t >= SETTLE {
        return 0.0;
    }
    let x = OMEGA * t.max(0.0);
    RISE * (1.0 + x) * (-x).exp()
}

pub struct Rise<'a, Message> {
    content: Element<'a, Message>,
    key: u64,
    enabled: bool,
}

struct State {
    key: u64,
    changed: Option<Instant>,
}

/// `content`, rising into place whenever `key` changes (not when it first
/// shows: the drawer brings it in then). `enabled` is the motion setting.
pub fn rise<'a, Message>(content: impl Into<Element<'a, Message>>, key: u64, enabled: bool) -> Rise<'a, Message> {
    Rise { content: content.into(), key, enabled }
}

impl<Message> Rise<'_, Message> {
    fn offset(&self, state: &State) -> f32 {
        match state.changed {
            Some(at) if self.enabled => lift(at.elapsed().as_secs_f32()),
            _ => 0.0,
        }
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Rise<'_, Message> {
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
        if state.key != self.key {
            *state = State { key: self.key, changed: Some(Instant::now()) };
            // A different panel starts afresh: it must not take over the last
            // one's scroll position just because its pieces sit in the same places.
            tree.children = vec![Tree::new(&self.content)];
            return;
        }
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State { key: self.key, changed: None })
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
        let dy = self.offset(tree.state.downcast_ref::<State>());
        if dy < 0.25 {
            self.content.as_widget().draw(content, renderer, theme, style, layout, cursor, viewport);
            return;
        }
        let Some(clip) = layout.bounds().intersection(viewport) else { return };
        let cursor = match cursor.position() {
            Some(p) => mouse::Cursor::Available(Point::new(p.x, p.y - dy)),
            None => cursor,
        };
        renderer.with_layer(clip, |renderer| {
            renderer.with_transformation(Transformation::translate(0.0, dy), |renderer| {
                let seen = clip - Vector::new(0.0, dy);
                self.content.as_widget().draw(content, renderer, theme, style, layout, cursor, &seen);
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
        if let Event::Window(window::Event::RedrawRequested(_)) = event {
            if self.offset(tree.state.downcast_ref::<State>()) > 0.0 {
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

impl<'a, Message: 'a> From<Rise<'a, Message>> for Element<'a, Message> {
    fn from(r: Rise<'a, Message>) -> Self {
        Element::new(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rises_from_below_and_settles_in_place() {
        assert!((lift(0.0) - RISE).abs() < 1e-4);
        let mut last = RISE;
        for ms in 1..=360 {
            let y = lift(ms as f32 / 1000.0);
            assert!(y <= last, "never dips back down");
            last = y;
        }
        // In place, to the pixel, before it stops asking for frames.
        assert!(lift(SETTLE - 0.001) < 0.1);
        assert_eq!(lift(SETTLE), 0.0);
    }
}
