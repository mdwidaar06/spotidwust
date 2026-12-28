//! A Mac's three window buttons, close, minimise and zoom, for whoever likes
//! them: on a Mac they're the usual ones, elsewhere a choice in Settings. The
//! signs show while the pointer is on any of them, and the colours only while
//! the window is the one in use, as on a Mac.
use super::icons::{self, Icon};
use super::theme;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad, Renderer as _};
use iced::advanced::svg::{Renderer as _, Svg};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::{Border, Color, Element, Event, Length, Rectangle, Size};

/// How big one is, and how far it is from the next.
const DOT: f32 = 12.0;
const STEP: f32 = 20.0;

const COLORS: [Color; 3] = [Color::from_rgb8(0xff, 0x5f, 0x57), Color::from_rgb8(0xfe, 0xbc, 0x2e), Color::from_rgb8(0x28, 0xc8, 0x40)];
/// The sign on each, how large it is and how thick its line (tenths of a pixel at 24).
const SIGNS: [(Icon, f32, bool, u8); 3] = [(Icon::WindowClose, 10.0, false, 30), (Icon::WindowMinimize, 10.0, false, 30), (Icon::WindowZoom, 9.0, true, 10)];

pub struct Lights<Message> {
    /// Close, minimise, zoom.
    messages: [Message; 3],
    /// The window is the one in use.
    focused: bool,
    height: f32,
}

#[derive(Default, Clone, Copy)]
struct State {
    /// The pointer is on them.
    over: bool,
    pressed: Option<usize>,
}

/// `messages`: for close, minimise and zoom. They can be pressed over the whole `height`.
pub fn lights<Message>(messages: [Message; 3], focused: bool, height: f32) -> Lights<Message> {
    Lights { messages, focused, height }
}

/// Which one is there, `x` pixels from the left.
fn at(x: f32) -> Option<usize> {
    (0.0..STEP * 3.0).contains(&x).then_some((x / STEP) as usize)
}

impl<Message: Clone> Widget<Message, iced::Theme, iced::Renderer> for Lights<Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(STEP * 3.0), Length::Fixed(self.height))
    }

    fn layout(&mut self, _: &mut Tree, _: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, STEP * 3.0, self.height)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, _: &iced::Renderer, _: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, _: &Rectangle) {
        let state = tree.state.downcast_mut::<State>();
        let on = cursor.position_in(layout.bounds()).and_then(|p| at(p.x));
        if state.over != on.is_some() {
            state.over = on.is_some();
            shell.request_redraw();
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if on.is_some() => {
                state.pressed = on;
                // The bar under them would move the window.
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(pressed) = state.pressed.take() {
                    if on == Some(pressed) {
                        shell.publish(self.messages[pressed].clone());
                        shell.capture_event();
                    }
                    shell.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, _: &iced::Theme, _: &renderer::Style, layout: Layout<'_>, _: mouse::Cursor, _: &Rectangle) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        for (i, (sign, size, fill, stroke)) in SIGNS.into_iter().enumerate() {
            let dot = Rectangle { x: bounds.x + STEP * i as f32 + (STEP - DOT) / 2.0, y: bounds.y + ((bounds.height - DOT) / 2.0).round(), width: DOT, height: DOT };
            let lit = self.focused || state.over;
            let mut color = if lit { COLORS[i] } else { theme::with_alpha(theme::text(), 0.22) };
            if state.pressed == Some(i) {
                color = theme::mix(color, Color::BLACK, 0.25);
            }
            let line = if lit { theme::with_alpha(Color::BLACK, 0.14) } else { Color::TRANSPARENT };
            renderer.fill_quad(Quad { bounds: dot, border: Border { radius: (DOT / 2.0).into(), width: 0.5, color: line }, ..Quad::default() }, color);
            if state.over {
                let inset = (DOT - size) / 2.0;
                let place = Rectangle { x: dot.x + inset, y: dot.y + inset, width: size, height: size };
                renderer.draw_svg(Svg::new(icons::handle(sign, fill, stroke)).color(theme::with_alpha(Color::BLACK, 0.6)), place, place);
            }
        }
    }

    fn mouse_interaction(&self, _: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _: &Rectangle, _: &iced::Renderer) -> mouse::Interaction {
        // Over the bar it may be another one.
        if cursor.is_over(layout.bounds()) { mouse::Interaction::Idle } else { mouse::Interaction::None }
    }
}

impl<'a, Message: Clone + 'a> From<Lights<Message>> for Element<'a, Message> {
    fn from(lights: Lights<Message>) -> Self {
        Element::new(lights)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_has_its_place_and_nothing_is_between_them() {
        assert_eq!([1.0, 19.9, 20.0, 45.0].map(at), [Some(0), Some(0), Some(1), Some(2)]);
        assert_eq!([-1.0, 60.0].map(at), [None, None]);
    }
}
