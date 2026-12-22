//! `Slide` shows its content pushed up by some pixels and cut off at its own
//! top edge, so a drawer can slide out from under the piece above it.
//!
//! The content is laid out where it is drawn (no renderer translation), so
//! glass inside it lands in the right place, and the part out of sight takes
//! no clicks. Everything, glass included, is clipped by drawing the content
//! in a layer of its own.
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{Operation, Tree, Widget};
use iced::advanced::{mouse, overlay, Clipboard, Shell};
use iced::{Element, Event, Length, Point, Rectangle, Size, Vector};

pub struct Slide<'a, Message> {
    content: Element<'a, Message>,
    /// How far the content is pushed up, in px.
    hidden: f32,
}

/// `content`, `hidden` px above its place and cut off at the top. It fills
/// the space it is given; the content keeps its own height.
pub fn slide<'a, Message>(content: impl Into<Element<'a, Message>>, hidden: f32) -> Slide<'a, Message> {
    Slide { content: content.into(), hidden: hidden.max(0.0) }
}

/// The cursor for the content: none outside the visible part.
pub(super) fn inside(cursor: mouse::Cursor, bounds: Rectangle) -> mouse::Cursor {
    if cursor.is_over(bounds) {
        cursor
    } else {
        mouse::Cursor::Unavailable
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Slide<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let size = limits.resolve(Length::Fill, Length::Fill, Size::ZERO);
        let child_limits = layout::Limits::new(Size::ZERO, Size::new(size.width, f32::INFINITY));
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, &child_limits).move_to(Point::new(0.0, -self.hidden));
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
        use iced::advanced::Renderer as _;
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else { return };
        let child = layout.children().next().unwrap();
        if child.bounds().y + child.bounds().height <= bounds.y {
            // Tucked away entirely.
            return;
        }
        renderer.with_layer(clip, |renderer| {
            self.content.as_widget().draw(&tree.children[0], renderer, theme, style, child, inside(cursor, bounds), &clip);
        });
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
        let bounds = layout.bounds();
        let child = layout.children().next().unwrap();
        let clip = bounds.intersection(viewport).unwrap_or(Rectangle::new(bounds.position(), Size::ZERO));
        self.content
            .as_widget_mut()
            .update(&mut tree.children[0], event, child, inside(cursor, bounds), renderer, clipboard, shell, &clip);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let bounds = layout.bounds();
        if !cursor.is_over(bounds) {
            return mouse::Interaction::None;
        }
        let child = layout.children().next().unwrap();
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

impl<'a, Message: 'a> From<Slide<'a, Message>> for Element<'a, Message> {
    fn from(s: Slide<'a, Message>) -> Self {
        Element::new(s)
    }
}
