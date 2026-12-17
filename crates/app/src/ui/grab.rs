//! `Grab` wraps a row or card and reports two gestures with the cursor's
//! window position: a drag (the left button held and moved a few pixels) and
//! a right-click. It never captures events, so the content still gets its
//! clicks and double-clicks. The app follows the drag from there with a
//! global listener that exists only while something is being dragged.
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, overlay, Clipboard, Shell};
use iced::{Element, Event, Length, Point, Rectangle, Size, Vector};

/// How far the pointer must travel with the button held before it is a drag.
const THRESHOLD: f32 = 6.0;

pub struct Grab<'a, Message> {
    content: Element<'a, Message>,
    on_drag: Option<Box<dyn Fn(Point) -> Message + 'a>>,
    on_context: Option<Box<dyn Fn(Point) -> Message + 'a>>,
}

#[derive(Default)]
struct State {
    pressed_at: Option<Point>,
    dragging: bool,
}

pub fn grab<'a, Message>(content: impl Into<Element<'a, Message>>) -> Grab<'a, Message> {
    Grab { content: content.into(), on_drag: None, on_context: None }
}

impl<'a, Message> Grab<'a, Message> {
    pub fn on_drag(mut self, f: impl Fn(Point) -> Message + 'a) -> Self {
        self.on_drag = Some(Box::new(f));
        self
    }
    pub fn on_context(mut self, f: impl Fn(Point) -> Message + 'a) -> Self {
        self.on_context = Some(Box::new(f));
        self
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Grab<'_, Message> {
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
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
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
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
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
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(p) = cursor.position_over(layout.bounds()) {
                    state.pressed_at = Some(p);
                    state.dragging = false;
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let (Some(start), false, Some(f)) = (state.pressed_at, state.dragging, &self.on_drag) {
                    // Inside a scrollable, `cursor` (like `start`) is shifted by the scroll offset but the
                    // event's position is not, so compare against the cursor. The message still gets the
                    // window position, which is where the drag ghost is drawn.
                    let now = match cursor {
                        mouse::Cursor::Available(p) | mouse::Cursor::Levitating(p) => p,
                        mouse::Cursor::Unavailable => *position,
                    };
                    if start.distance(now) > THRESHOLD {
                        state.dragging = true;
                        shell.publish(f(*position));
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.pressed_at = None;
                state.dragging = false;
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                if let (Some(p), Some(f)) = (cursor.position_over(layout.bounds()), &self.on_context) {
                    shell.publish(f(p));
                }
            }
            _ => {}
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
        let state = tree.state.downcast_ref::<State>();
        if state.dragging {
            return mouse::Interaction::Grabbing;
        }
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

impl<'a, Message: 'a> From<Grab<'a, Message>> for Element<'a, Message> {
    fn from(g: Grab<'a, Message>) -> Self {
        Element::new(g)
    }
}
