//! A handle you click or pull. Dragged a few pixels up or down, it reports
//! which way (once per press); pressed and let go without that, it is a
//! click. The press is its own, so the window behind it doesn't start moving.
use crate::ui::theme;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::{Border, Element, Event, Length, Point, Rectangle, Size};

/// How far the pointer moves before a press becomes a pull.
const THRESHOLD: f32 = 8.0;

pub struct Pull<'a, Message> {
    content: Element<'a, Message>,
    on_click: Option<Message>,
    on_pull: Option<Box<dyn Fn(bool) -> Message + 'a>>,
}

#[derive(Default)]
struct State {
    pressed_at: Option<Point>,
    pulled: bool,
    hovered: bool,
}

pub fn pull<'a, Message>(content: impl Into<Element<'a, Message>>) -> Pull<'a, Message> {
    Pull { content: content.into(), on_click: None, on_pull: None }
}

impl<'a, Message> Pull<'a, Message> {
    pub fn on_click(mut self, message: Message) -> Self {
        self.on_click = Some(message);
        self
    }
    /// Pulled down (`true`) or up.
    pub fn on_pull(mut self, f: impl Fn(bool) -> Message + 'a) -> Self {
        self.on_pull = Some(Box::new(f));
        self
    }
}

/// Which way a pull went once the pointer is far enough from where it was pressed.
pub fn direction(from: Point, to: Point) -> Option<bool> {
    let dy = to.y - from.y;
    (dy.abs() >= THRESHOLD && dy.abs() >= (to.x - from.x).abs()).then_some(dy > 0.0)
}

impl<Message: Clone> Widget<Message, iced::Theme, iced::Renderer> for Pull<'_, Message> {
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
        use iced::advanced::Renderer as _;
        let state = tree.state.downcast_ref::<State>();
        if state.pressed_at.is_some() || state.hovered {
            renderer.fill_quad(
                renderer::Quad { bounds: layout.bounds(), border: Border { radius: 999.0.into(), ..Border::default() }, ..Default::default() },
                theme::hover(),
            );
        }
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        // Touches here are this widget's: see `touch`.
        crate::ui::touch::claim(crate::ui::touch::Zone::Direct, cursor, layout.bounds());
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(p) = cursor.position_over(layout.bounds()) {
                    state.pressed_at = Some(p);
                    state.pulled = false;
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let (Some(start), false) = (state.pressed_at, state.pulled) {
                    if let Some(down) = direction(start, cursor.position().unwrap_or(*position)) {
                        state.pulled = true;
                        if let Some(f) = &self.on_pull {
                            shell.publish(f(down));
                        }
                    }
                }
                let over = cursor.is_over(layout.bounds());
                if over != state.hovered {
                    // The hover fill comes and goes.
                    state.hovered = over;
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorLeft) if state.hovered => {
                state.hovered = false;
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.pressed_at.is_some() => {
                state.pressed_at = None;
                if !state.pulled && cursor.is_over(layout.bounds()) {
                    if let Some(m) = &self.on_click {
                        shell.publish(m.clone());
                    }
                }
                state.pulled = false;
                shell.capture_event();
                shell.request_redraw();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if tree.state.downcast_ref::<State>().pressed_at.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::None
        }
    }
}

impl<'a, Message: Clone + 'a> From<Pull<'a, Message>> for Element<'a, Message> {
    fn from(p: Pull<'a, Message>) -> Self {
        Element::new(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pull_needs_a_few_pixels_mostly_up_or_down() {
        let at = Point::new(100.0, 50.0);
        assert_eq!(direction(at, Point::new(101.0, 54.0)), None, "a wobble is still a click");
        assert_eq!(direction(at, Point::new(102.0, 60.0)), Some(true));
        assert_eq!(direction(at, Point::new(98.0, 38.0)), Some(false));
        assert_eq!(direction(at, Point::new(130.0, 60.0)), None, "sideways isn't a pull");
    }
}
