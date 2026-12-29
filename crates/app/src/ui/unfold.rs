//! `Unfold`: a row that opens to its full height, or closes, and moves what's
//! below it along. When it started is the caller's to know, so rows that are
//! just there, on a page opened again, don't move. It asks for frames only
//! while it moves.
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{Operation, Tree, Widget};
use iced::advanced::{mouse, overlay, Clipboard, Shell};
use iced::{window, Element, Event, Length, Rectangle, Size, Vector};
use std::time::Instant;

/// How long it takes, in seconds.
pub const TAKES: f32 = 0.2;

/// How much of it shows `t` seconds after it began to open or close.
fn share(t: f32, opening: bool) -> f32 {
    let left = (1.0 - t / TAKES).clamp(0.0, 1.0).powi(3);
    if opening { 1.0 - left } else { left }
}

pub struct Unfold<'a, Message> {
    content: Element<'a, Message>,
    since: Instant,
    opening: bool,
    done: Message,
}

/// `content`, opening or closing `since` then. `done` is sent when it's over.
pub fn unfold<'a, Message>(content: Element<'a, Message>, since: Instant, opening: bool, done: Message) -> Unfold<'a, Message> {
    Unfold { content, since, opening, done }
}

impl<Message> Unfold<'_, Message> {
    fn share(&self) -> f32 {
        share(self.since.elapsed().as_secs_f32(), self.opening)
    }
}

impl<Message: Clone> Widget<Message, iced::Theme, iced::Renderer> for Unfold<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let content = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        let full = content.size();
        layout::Node::with_children(Size::new(full.width, (full.height * self.share()).round()), vec![content])
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        if let Some(content) = layout.children().next() {
            self.content.as_widget_mut().operate(&mut tree.children[0], content, renderer, operation);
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
        if let Event::Window(window::Event::RedrawRequested(_)) = event {
            if self.since.elapsed().as_secs_f32() < TAKES {
                shell.invalidate_layout();
                shell.request_redraw();
            } else {
                shell.publish(self.done.clone());
            }
        }
        // What's still folded away can't be pressed.
        let cursor = if cursor.is_over(layout.bounds()) { cursor } else { mouse::Cursor::Unavailable };
        if let Some(content) = layout.children().next() {
            self.content.as_widget_mut().update(&mut tree.children[0], event, content, cursor, renderer, clipboard, shell, viewport);
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        match layout.children().next().filter(|_| cursor.is_over(layout.bounds())) {
            Some(content) => self.content.as_widget().mouse_interaction(&tree.children[0], content, cursor, viewport, renderer),
            None => mouse::Interaction::default(),
        }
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
        let (Some(clip), Some(content)) = (layout.bounds().intersection(viewport), layout.children().next()) else { return };
        renderer.with_layer(clip, |renderer| self.content.as_widget().draw(&tree.children[0], renderer, theme, style, content, cursor, &clip));
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout.children().next()?, renderer, viewport, translation)
    }
}

impl<'a, Message: Clone + 'a> From<Unfold<'a, Message>> for Element<'a, Message> {
    fn from(u: Unfold<'a, Message>) -> Self {
        Element::new(u)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_opens_fully_and_closes_fully() {
        assert_eq!((share(0.0, true), share(TAKES, true), share(0.0, false), share(9.0, false)), (0.0, 1.0, 1.0, 0.0));
        assert!((1..200).all(|ms| share(ms as f32 / 1000.0, true) >= share((ms - 1) as f32 / 1000.0, true)));
    }
}
