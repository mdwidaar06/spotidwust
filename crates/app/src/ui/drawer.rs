//! `Drawer` slides the panel in from the window's edge and back out: its
//! width follows `shown` (0 to 1) times the panel's width plus the gap before
//! it, so the main panel beside it narrows and widens in step, while the
//! content keeps its full width and is cut off where the drawer ends. (A
//! new panel in the same drawer rises into place: see `rise`.)
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{Operation, Tree, Widget};
use iced::advanced::{mouse, overlay, Clipboard, Shell};
use iced::{Element, Event, Length, Rectangle, Size, Vector};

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
