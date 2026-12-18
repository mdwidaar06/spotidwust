//! Button to progress (as in the Tauri app): while the work runs the label
//! gives way to a spinner, then to a tick on an accent pill (or a cross on
//! red if it failed), then back. The label stays in place, invisible, so the
//! button keeps its size throughout.
use crate::app::Message;
use crate::ui::icons::Icon;
use crate::ui::theme;
use crate::view::icon;
use iced::widget::canvas::{self, Action, Frame, Geometry, LineCap, Path, Stroke};
use iced::widget::{button, container, row, stack, text};
use iced::{mouse, window, Alignment, Background, Border, Color, Element, Event, Length, Point, Radians, Rectangle, Renderer, Theme};
use std::time::{Duration, Instant};

/// How long the tick (or the cross) shows before the button is ready again.
pub const RESULT_FOR: Duration = Duration::from_millis(1300);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Progress {
    #[default]
    Idle,
    Busy,
    Done,
    Failed,
}

/// A chip with an icon and a label that shows `phase`; it sends `on_press` only when idle.
pub fn progress_button(glyph: Icon, label: &str, phase: Progress, on_press: Message) -> Element<'_, Message> {
    progress_button_maybe(glyph, label, phase, Some(on_press))
}

/// As `progress_button`; without `on_press` it is greyed out and does nothing.
pub fn progress_button_maybe(glyph: Icon, label: &str, phase: Progress, on_press: Option<Message>) -> Element<'_, Message> {
    let idle = phase == Progress::Idle;
    let enabled = on_press.is_some();
    // SVG tints ignore alpha, so a hidden icon is an empty space of its size.
    let glyph: Element<'_, Message> = if idle { icon(glyph, 14.0, if enabled { theme::DIM } else { theme::FAINT }) } else { iced::widget::Space::new().width(14).height(14).into() };
    let label_color = match (idle, enabled) {
        (false, _) => Color::TRANSPARENT,
        (true, true) => theme::TEXT,
        (true, false) => theme::FAINT,
    };
    let content = row![glyph, text(label).size(theme::T_SMALL).font(crate::view::SEMIBOLD).color(label_color)]
        .spacing(theme::S1 + 2.0)
        .align_y(Alignment::Center);
    let state: Element<'_, Message> = match phase {
        Progress::Idle => iced::widget::Space::new().into(),
        Progress::Busy => canvas::Canvas::new(Spinner).width(16).height(16).into(),
        Progress::Done => icon(Icon::Check, 16.0, theme::on(theme::accent())),
        Progress::Failed => icon(Icon::X, 16.0, Color::WHITE),
    };
    let body = stack![content, container(state).center(Length::Fill)];
    let style = move |t: &Theme, status: button::Status| match phase {
        Progress::Done => button::Style { background: Some(Background::Color(theme::accent())), text_color: theme::on(theme::accent()), border: Border { radius: 999.0.into(), ..Border::default() }, ..button::Style::default() },
        Progress::Failed => button::Style { background: Some(Background::Color(Color::from_rgb(0.898, 0.282, 0.302))), text_color: Color::WHITE, border: Border { radius: 999.0.into(), ..Border::default() }, ..button::Style::default() },
        _ => theme::chip(false)(t, status),
    };
    button(body).padding([5.0, 10.0]).style(style).on_press_maybe(on_press.filter(|_| idle)).into()
}

/// A turning arc. It asks for the next frame only while it is on screen.
struct Spinner;

impl canvas::Program<Message> for Spinner {
    type State = Option<Instant>;

    fn update(&self, start: &mut Option<Instant>, event: &Event, _: Rectangle, _: mouse::Cursor) -> Option<Action<Message>> {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            start.get_or_insert(*now);
            return Some(Action::request_redraw());
        }
        None
    }

    fn draw(&self, start: &Option<Instant>, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let turns = start.map_or(0.0, |s| s.elapsed().as_secs_f32() / 0.8);
        let a = turns * std::f32::consts::TAU;
        let r = bounds.width.min(bounds.height) / 2.0 - 1.5;
        let arc = Path::new(|p| p.arc(canvas::path::Arc { center: Point::new(bounds.width / 2.0, bounds.height / 2.0), radius: r, start_angle: Radians(a), end_angle: Radians(a + 4.2) }));
        frame.stroke(&arc, Stroke::default().with_color(theme::TEXT).with_width(2.2).with_line_cap(LineCap::Round));
        vec![frame.into_geometry()]
    }
}
