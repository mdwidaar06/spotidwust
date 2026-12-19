//! Hold to confirm, for actions that can't be undone (as in the Tauri app):
//! a red fill follows your hold, letting go early springs it back, and
//! holding to the end fires and says "Done". The widget animates itself and
//! asks for frames only while the fill moves, so it costs nothing at rest.
use crate::ui::theme;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::text::{self, Paragraph as _, Renderer as _};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Renderer as _, Shell};
use iced::border::Radius;
use iced::{alignment, window, Border, Color, Element, Event, Font, Length, Pixels, Point, Rectangle, Size};
use std::time::{Duration, Instant};

const PAD_X: f32 = 14.0;
const PAD_Y: f32 = 6.0;
const GAP: f32 = 8.0;
const LABEL: f32 = theme::T_BODY;
const HINT: f32 = 11.0;
const CHIP_PAD: f32 = 7.0;
/// Seconds the fill takes to spring back after an early release.
const RELEASE: f32 = 0.28;
/// How long "Done" shows before the button is ready again.
const DONE_FOR: Duration = Duration::from_millis(900);
const RED: Color = Color { r: 1.0, g: 0.302, b: 0.302, a: 1.0 };
const SEMIBOLD: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };

pub struct Hold<Message> {
    label: String,
    on_confirm: Message,
    duration: Duration,
    danger: bool,
}

/// A button you hold for about a second; `on_confirm` is sent when the hold completes.
pub fn hold<Message>(label: impl Into<String>, on_confirm: Message) -> Hold<Message> {
    Hold { label: label.into(), on_confirm, duration: Duration::from_millis(1100), danger: false }
}

impl<Message> Hold<Message> {
    /// Red text and outline: for deleting and signing out.
    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Phase {
    #[default]
    Idle,
    Holding(Instant),
    /// Springing back from `from` (0..1), since `at`.
    Releasing { from: f32, at: Instant },
    Done(Instant),
}

#[derive(Default)]
struct State {
    phase: Phase,
    hovered: bool,
}

impl Phase {
    fn hint(self) -> &'static str {
        match self {
            Phase::Holding(_) => "Keep holding…",
            Phase::Done(_) => "Done",
            _ => "Hold",
        }
    }

    /// How full the button is (0..1) at `now`.
    fn fill(self, duration: Duration, now: Instant) -> f32 {
        match self {
            Phase::Idle => 0.0,
            // Slow in, fast finish, so the last stretch feels decisive.
            Phase::Holding(start) => smoothstep(progress(start, duration, now)),
            Phase::Releasing { from, at } => {
                let t = (now.saturating_duration_since(at).as_secs_f32() / RELEASE).min(1.0);
                from * (1.0 - t).powi(3)
            }
            Phase::Done(_) => 1.0,
        }
    }
}

fn progress(start: Instant, duration: Duration, now: Instant) -> f32 {
    (now.saturating_duration_since(start).as_secs_f32() / duration.as_secs_f32()).min(1.0)
}

fn smoothstep(p: f32) -> f32 {
    p * p * (3.0 - 2.0 * p)
}

fn width_of(content: &str, size: f32) -> f32 {
    type Paragraph = <iced::Renderer as text::Renderer>::Paragraph;
    Paragraph::with_text(text::Text {
        content,
        bounds: Size::INFINITE,
        size: Pixels(size),
        line_height: text::LineHeight::default(),
        font: SEMIBOLD,
        align_x: text::Alignment::Left,
        align_y: alignment::Vertical::Top,
        shaping: text::Shaping::default(),
        wrapping: text::Wrapping::None,
    })
    .min_bounds()
    .width
}

fn line(content: &str, size: f32) -> text::Text<String, Font> {
    text::Text {
        content: content.to_string(),
        bounds: Size::new(f32::INFINITY, size * 2.0),
        size: Pixels(size),
        line_height: text::LineHeight::default(),
        font: SEMIBOLD,
        align_x: text::Alignment::Left,
        align_y: alignment::Vertical::Center,
        shaping: text::Shaping::default(),
        wrapping: text::Wrapping::None,
    }
}

impl<Message: Clone> Widget<Message, iced::Theme, iced::Renderer> for Hold<Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn layout(&mut self, tree: &mut Tree, _: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let phase = tree.state.downcast_ref::<State>().phase;
        let chip = width_of(phase.hint(), HINT) + CHIP_PAD * 2.0;
        let size = Size::new(PAD_X * 2.0 + width_of(&self.label, LABEL) + GAP + chip, PAD_Y * 2.0 + (LABEL * 1.3).max(HINT * 1.3 + 4.0));
        layout::Node::new(limits.resolve(Length::Shrink, Length::Shrink, size))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &iced::Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        // Touches here are this widget's: see `touch`.
        crate::ui::touch::claim(crate::ui::touch::Zone::Direct, cursor, layout.bounds());
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let before = state.phase.hint();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if cursor.is_over(bounds) => {
                if !matches!(state.phase, Phase::Done(_)) {
                    state.phase = Phase::Holding(Instant::now());
                    shell.request_redraw();
                    shell.capture_event();
                }
            }
            // Letting go anywhere (the hold keeps going if the pointer wanders off, like pointer capture).
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Phase::Holding(_) = state.phase {
                    let now = Instant::now();
                    state.phase = Phase::Releasing { from: state.phase.fill(self.duration, now), at: now };
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let over = cursor.is_over(bounds);
                if over != state.hovered {
                    state.hovered = over;
                    shell.request_redraw();
                }
            }
            Event::Window(window::Event::RedrawRequested(now)) => match state.phase {
                Phase::Holding(start) if progress(start, self.duration, *now) >= 1.0 => {
                    state.phase = Phase::Done(*now);
                    shell.publish(self.on_confirm.clone());
                    shell.request_redraw_at(*now + DONE_FOR);
                }
                Phase::Holding(_) => shell.request_redraw(),
                Phase::Releasing { at, .. } => {
                    if now.saturating_duration_since(at).as_secs_f32() >= RELEASE {
                        state.phase = Phase::Idle;
                    } else {
                        shell.request_redraw();
                    }
                }
                Phase::Done(at) if now.saturating_duration_since(at) >= DONE_FOR => {
                    state.phase = Phase::Releasing { from: 1.0, at: *now };
                    shell.request_redraw();
                }
                Phase::Done(at) => shell.request_redraw_at(at + DONE_FOR),
                Phase::Idle => {}
            },
            _ => {}
        }
        // The hint's width changes with its words.
        if state.phase.hint() != before {
            shell.invalidate_layout();
        }
    }

    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, _: &iced::Theme, _: &renderer::Style, layout: Layout<'_>, _: mouse::Cursor, viewport: &Rectangle) {
        let state = tree.state.downcast_ref::<State>();
        let b = layout.bounds();
        let radius = b.height / 2.0;
        let danger_red = Color::from_rgb(0.92, 0.26, 0.29);
        let idle = matches!(state.phase, Phase::Idle);
        let background = if state.hovered && idle { if self.danger { theme::with_alpha(danger_red, 0.18) } else { theme::hover() } } else if self.danger { Color::TRANSPARENT } else { theme::well() };
        let border = if self.danger { Border { radius: Radius::new(radius), width: 1.0, color: theme::with_alpha(danger_red, 0.5) } } else { Border { radius: Radius::new(radius), ..Border::default() } };
        renderer.fill_quad(Quad { bounds: b, border, ..Quad::default() }, background);

        let fill = state.phase.fill(self.duration, Instant::now());
        if fill > 0.001 {
            let w = b.width * fill;
            // Round on the left like the pill; the right edge stays straight until it reaches the end.
            let right = (radius - (b.width - w)).clamp(0.0, radius).min(w / 2.0);
            let left = radius.min(w / 2.0);
            let radii = Radius { top_left: left, bottom_left: left, top_right: right, bottom_right: right };
            renderer.fill_quad(Quad { bounds: Rectangle { width: w, ..b }, border: Border { radius: radii, ..Border::default() }, ..Quad::default() }, theme::with_alpha(RED, 0.9));
        }

        let lit = matches!(state.phase, Phase::Holding(_) | Phase::Done(_)) || fill > 0.5;
        let colour = if lit { Color::WHITE } else if self.danger { danger_red } else { theme::TEXT };
        let cy = b.center_y();
        let label_w = width_of(&self.label, LABEL);
        renderer.fill_text(line(&self.label, LABEL), Point::new(b.x + PAD_X, cy), colour, *viewport);

        let hint = state.phase.hint();
        let chip = Rectangle { x: b.x + PAD_X + label_w + GAP, y: cy - (HINT * 1.3 + 4.0) / 2.0, width: width_of(hint, HINT) + CHIP_PAD * 2.0, height: HINT * 1.3 + 4.0 };
        renderer.fill_quad(Quad { bounds: chip, border: Border { radius: Radius::new(chip.height / 2.0), ..Border::default() }, ..Quad::default() }, theme::with_alpha(colour, 0.12));
        renderer.fill_text(line(hint, HINT), Point::new(chip.x + CHIP_PAD, cy), theme::with_alpha(colour, if lit { 1.0 } else { 0.6 }), *viewport);
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _: &Rectangle, _: &iced::Renderer) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if cursor.is_over(layout.bounds()) && !matches!(state.phase, Phase::Done(_)) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

impl<'a, Message: Clone + 'a> From<Hold<Message>> for Element<'a, Message> {
    fn from(h: Hold<Message>) -> Self {
        Element::new(h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fill_follows_the_hold_and_springs_back() {
        let d = Duration::from_millis(1000);
        let t0 = Instant::now();
        let holding = Phase::Holding(t0);
        assert_eq!(holding.fill(d, t0), 0.0);
        assert!((holding.fill(d, t0 + Duration::from_millis(500)) - 0.5).abs() < 1e-6, "halfway is half full");
        assert!(holding.fill(d, t0 + Duration::from_millis(250)) < 0.25, "slow in");
        assert_eq!(holding.fill(d, t0 + Duration::from_secs(3)), 1.0);
        let back = Phase::Releasing { from: 0.6, at: t0 };
        assert!((back.fill(d, t0) - 0.6).abs() < 1e-6);
        assert_eq!(back.fill(d, t0 + Duration::from_secs(1)), 0.0);
        assert_eq!(Phase::Done(t0).hint(), "Done");
        assert_eq!(Phase::Idle.hint(), "Hold");
    }
}
