//! A colour picker: a field of every shade of one hue, and the hues in a
//! strip under it. Drawn with three gradients; it asks for no frames.
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Renderer as _, Shell};
use iced::gradient::Linear;
use iced::{touch, Background, Border, Color, Element, Event, Length, Point, Radians, Rectangle, Size};
use spotidwid_core::color::Rgb;
use std::f32::consts::{FRAC_PI_2, PI};

/// A colour as the picker holds it: which hue (0 to 1 round the wheel), how
/// colourful and how bright (0 to 1). The hue stays when the colour is grey
/// or black, which a code like #000000 would forget.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

impl Hsv {
    pub fn of(c: Rgb) -> Self {
        let [r, g, b] = [c.0, c.1, c.2].map(|v| v as f32 / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let d = max - min;
        let h = if d < 1e-5 {
            0.0
        } else if max == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        Hsv { h: h / 6.0, s: if max > 0.0 { d / max } else { 0.0 }, v: max }
    }

    pub fn rgb(self) -> Rgb {
        let c = self.color();
        Rgb((c.r * 255.0).round() as u8, (c.g * 255.0).round() as u8, (c.b * 255.0).round() as u8)
    }

    fn color(self) -> Color {
        let (h, s, v) = (self.h.rem_euclid(1.0) * 6.0, self.s.clamp(0.0, 1.0), self.v.clamp(0.0, 1.0));
        let channel = |n: f32| {
            let k = (n + h).rem_euclid(6.0);
            v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
        };
        Color::from_rgb(channel(5.0), channel(3.0), channel(1.0))
    }

    /// The same colour, keeping this hue where `c` has none of its own.
    pub fn following(self, c: Rgb) -> Self {
        let next = Hsv::of(c);
        if next.s < 0.01 || next.v < 0.01 { Hsv { h: self.h, ..next } } else { next }
    }
}

/// How tall the field and the strip are, and the room between them.
const FIELD: f32 = 132.0;
const STRIP: f32 = 14.0;
const GAP: f32 = 12.0;
const KNOB: f32 = 16.0;
const CORNER: f32 = 8.0;

pub struct Picker<'a, Message> {
    value: Hsv,
    on_change: Box<dyn Fn(Hsv) -> Message + 'a>,
    on_release: Option<Message>,
}

/// A picker showing `value`. `on_change` is sent while a knob is dragged.
pub fn picker<'a, Message>(value: Hsv, on_change: impl Fn(Hsv) -> Message + 'a) -> Picker<'a, Message> {
    Picker { value, on_change: Box::new(on_change), on_release: None }
}

impl<Message> Picker<'_, Message> {
    /// Sent when a knob is let go: the moment to save.
    pub fn on_release(mut self, message: Message) -> Self {
        self.on_release = Some(message);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Held {
    #[default]
    Nothing,
    Field,
    Strip,
}

fn parts(b: Rectangle) -> (Rectangle, Rectangle) {
    let field = Rectangle::new(b.position(), Size::new(b.width, FIELD));
    let strip = Rectangle::new(Point::new(b.x, b.y + FIELD + GAP), Size::new(b.width, STRIP));
    (field, strip)
}

impl<Message: Clone> Picker<'_, Message> {
    fn value_at(&self, held: Held, b: Rectangle, p: Point) -> Hsv {
        let (field, strip) = parts(b);
        match held {
            Held::Field => Hsv { s: ((p.x - field.x) / field.width).clamp(0.0, 1.0), v: 1.0 - ((p.y - field.y) / field.height).clamp(0.0, 1.0), ..self.value },
            // Not quite all the way round, so the knob doesn't jump back to the start.
            Held::Strip => Hsv { h: ((p.x - strip.x) / strip.width).clamp(0.0, 0.999), ..self.value },
            Held::Nothing => self.value,
        }
    }
}

impl<Message: Clone> Widget<Message, iced::Theme, iced::Renderer> for Picker<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Held>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Held::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(&mut self, _: &mut Tree, _: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, FIELD + GAP + STRIP, Size::ZERO))
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, _: &iced::Renderer, _: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, _: &Rectangle) {
        let held = tree.state.downcast_mut::<Held>();
        let b = layout.bounds();
        crate::ui::touch::claim(crate::ui::touch::Zone::Direct, cursor, b);
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) | Event::Touch(touch::Event::FingerPressed { .. }) => {
                let Some(p) = cursor.position() else { return };
                let (field, strip) = parts(b);
                // The strip is thin: a little above and below it counts too.
                let reach = Rectangle { y: strip.y - GAP / 2.0, height: strip.height + GAP, ..strip };
                *held = if field.contains(p) {
                    Held::Field
                } else if reach.contains(p) {
                    Held::Strip
                } else {
                    return;
                };
                shell.publish((self.on_change)(self.value_at(*held, b, p)));
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) | Event::Touch(touch::Event::FingerMoved { .. }) if *held != Held::Nothing => {
                if let Some(p) = cursor.position() {
                    shell.publish((self.on_change)(self.value_at(*held, b, p)));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. }) if *held != Held::Nothing => {
                *held = Held::Nothing;
                if let Some(message) = self.on_release.clone() {
                    shell.publish(message);
                }
            }
            _ => {}
        }
    }

    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, _: &iced::Theme, _: &renderer::Style, layout: Layout<'_>, _: mouse::Cursor, _: &Rectangle) {
        let held = *tree.state.downcast_ref::<Held>();
        let (field, strip) = parts(layout.bounds());
        let Hsv { h, s, v } = self.value;
        let round = |radius: f32| Border { radius: radius.into(), ..Border::default() };
        // Every shade of the hue: from white to the hue across, and down to black over that.
        let hue = Hsv { h, s: 1.0, v: 1.0 }.color();
        let across = Linear::new(Radians(FRAC_PI_2)).add_stop(0.0, Color::WHITE).add_stop(1.0, hue);
        let down = Linear::new(Radians(PI)).add_stop(0.0, Color::TRANSPARENT).add_stop(1.0, Color::BLACK);
        renderer.fill_quad(Quad { bounds: field, border: round(CORNER), ..Quad::default() }, Background::Gradient(across.into()));
        renderer.fill_quad(Quad { bounds: field, border: Border { color: Color::from_rgba(1.0, 1.0, 1.0, 0.1), width: 1.0, radius: CORNER.into() }, ..Quad::default() }, Background::Gradient(down.into()));
        // The hues, once round the wheel.
        let mut wheel = Linear::new(Radians(FRAC_PI_2));
        for i in 0..=6 {
            wheel = wheel.add_stop(i as f32 / 6.0, Hsv { h: i as f32 / 6.0, s: 1.0, v: 1.0 }.color());
        }
        renderer.fill_quad(Quad { bounds: strip, border: round(STRIP / 2.0), ..Quad::default() }, Background::Gradient(wheel.into()));
        // A knob on each: the colour itself in a white ring, larger while it is held.
        let mut knob = |at: Point, fill: Color, on: bool| {
            let d = if on { KNOB + 4.0 } else { KNOB };
            let bounds = Rectangle::new(Point::new(at.x - d / 2.0, at.y - d / 2.0), Size::new(d, d));
            renderer.fill_quad(
                Quad { bounds, border: Border { color: Color::WHITE, width: 2.5, radius: (d / 2.0).into() }, shadow: super::theme::shadow(Color::from_rgba(0.0, 0.0, 0.0, 0.45), 1.0, 5.0), ..Quad::default() },
                Background::Color(fill),
            );
        };
        // Kept inside the field, so the knob never hangs over its edge.
        let inside = |x: f32, from: f32, length: f32| from + (KNOB / 2.0).min(length / 2.0) + x * (length - KNOB).max(0.0);
        knob(Point::new(inside(s, field.x, field.width), inside(1.0 - v, field.y, field.height)), self.value.color(), held == Held::Field);
        knob(Point::new(inside(h, strip.x, strip.width), strip.center_y()), hue, held == Held::Strip);
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _: &Rectangle, _: &iced::Renderer) -> mouse::Interaction {
        if *tree.state.downcast_ref::<Held>() != Held::Nothing {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

impl<'a, Message: Clone + 'a> From<Picker<'a, Message>> for Element<'a, Message> {
    fn from(p: Picker<'a, Message>) -> Self {
        Element::new(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_come_back_as_they_went_in() {
        for hex in ["#fa2d48", "#1ed760", "#000000", "#ffffff", "#808080", "#0000ff", "#123456", "#e4e7eb"] {
            let c = Rgb::parse(hex).unwrap();
            assert_eq!(Hsv::of(c).rgb(), c, "{hex}");
        }
        // The primaries are where the strip shows them.
        assert_eq!(Hsv { h: 0.0, s: 1.0, v: 1.0 }.rgb(), Rgb(255, 0, 0));
        assert_eq!(Hsv { h: 1.0 / 3.0, s: 1.0, v: 1.0 }.rgb(), Rgb(0, 255, 0));
        assert_eq!(Hsv { h: 2.0 / 3.0, s: 1.0, v: 1.0 }.rgb(), Rgb(0, 0, 255));
    }

    #[test]
    fn a_grey_keeps_the_hue_it_was_picked_at() {
        let blue = Hsv { h: 0.6, s: 0.8, v: 0.9 };
        let grey = blue.following(Rgb(90, 90, 90));
        assert_eq!((grey.h, grey.s), (0.6, 0.0));
        assert_eq!(blue.following(Rgb(0, 0, 0)).h, 0.6);
        // A colour with a hue of its own brings it along.
        assert!((blue.following(Rgb(255, 0, 0)).h - 0.0).abs() < 1e-4);
    }
}
