//! `Edge` is the gap beside a panel, to drag for making the panel wider or
//! narrower. A double-click gives it its usual width again.
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::time::Instant;
use iced::{Border, Element, Event, Length, Rectangle, Size};
use std::time::Duration;

/// What was done with the edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pull {
    /// The panel is to be this wide.
    To(f32),
    /// The usual width again.
    Reset,
    /// Let go.
    Done,
}

/// Which side of the edge its panel is on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Side {
    Left,
    Right,
}

const DOUBLE: Duration = Duration::from_millis(400);

pub struct Edge<'a, Message> {
    gap: f32,
    side: Side,
    width: f32,
    on_pull: Box<dyn Fn(Pull) -> Message + 'a>,
}

/// `gap` px wide, beside a panel now `width` px wide.
pub fn edge<'a, Message>(gap: f32, side: Side, width: f32, on_pull: impl Fn(Pull) -> Message + 'a) -> Edge<'a, Message> {
    Edge { gap, side, width, on_pull: Box::new(on_pull) }
}

#[derive(Default)]
struct State {
    /// The pointer's place and the panel's width when it was pressed.
    from: Option<(f32, f32)>,
    moved: bool,
    clicked: Option<Instant>,
    over: bool,
}

/// How wide the panel gets when the pointer goes from `start` to `x`.
fn pulled(side: Side, (start, width): (f32, f32), x: f32) -> f32 {
    match side {
        Side::Left => width + x - start,
        Side::Right => width - (x - start),
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Edge<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.gap), Length::Fill)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn layout(&mut self, _: &mut Tree, _: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fixed(self.gap), Length::Fill, Size::ZERO))
    }

    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, _: &iced::Theme, _: &renderer::Style, layout: Layout<'_>, _: mouse::Cursor, _: &Rectangle) {
        let state = tree.state.downcast_ref::<State>();
        if !state.over && state.from.is_none() {
            return;
        }
        // A short grip in the middle, as on a drawer.
        let at = layout.bounds();
        let (wide, high) = (3.0, 48.0_f32.min(at.height));
        let bounds = Rectangle { x: at.center_x() - wide / 2.0, y: at.center_y() - high / 2.0, width: wide, height: high };
        let color = if state.from.is_some() { super::theme::accent() } else { super::theme::dim() };
        renderer.fill_quad(renderer::Quad { bounds, border: Border { radius: 1.5.into(), ..Border::default() }, ..renderer::Quad::default() }, color);
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, _: &iced::Renderer, _: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, _: &Rectangle) {
        super::touch::claim(super::touch::Zone::Direct, cursor, layout.bounds());
        let state = tree.state.downcast_mut::<State>();
        let over = cursor.is_over(layout.bounds());
        if over != state.over {
            state.over = over;
            shell.request_redraw();
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if over => {
                let Some(at) = cursor.position() else { return };
                let now = Instant::now();
                if state.clicked.take().is_some_and(|before| now - before < DOUBLE) {
                    shell.publish((self.on_pull)(Pull::Reset));
                } else {
                    state.clicked = Some(now);
                    (state.from, state.moved) = (Some((at.x, self.width)), false);
                }
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some(from) = state.from {
                    if state.moved || (position.x - from.0).abs() >= 2.0 {
                        (state.moved, state.clicked) = (true, None);
                        shell.publish((self.on_pull)(Pull::To(pulled(self.side, from, position.x))));
                    }
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.from.is_some() => {
                state.from = None;
                if state.moved {
                    shell.publish((self.on_pull)(Pull::Done));
                }
                shell.request_redraw();
            }
            _ => {}
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _: &Rectangle, _: &iced::Renderer) -> mouse::Interaction {
        if tree.state.downcast_ref::<State>().from.is_some() || cursor.is_over(layout.bounds()) {
            mouse::Interaction::ResizingHorizontally
        } else {
            mouse::Interaction::None
        }
    }
}

impl<'a, Message: 'a> From<Edge<'a, Message>> for Element<'a, Message> {
    fn from(e: Edge<'a, Message>) -> Self {
        Element::new(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_grows_away_from_its_own_side() {
        assert_eq!(pulled(Side::Left, (100.0, 220.0), 150.0), 270.0);
        assert_eq!(pulled(Side::Right, (100.0, 320.0), 50.0), 370.0);
    }
}
