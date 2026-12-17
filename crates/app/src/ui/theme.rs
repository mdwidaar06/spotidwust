//! Colours and widget styles. Dark "Liquid Glass" look: translucent panels
//! over the backdrop, rose-red accent, album colour only on the player bar and
//! the visualisers.
use iced::border::Radius;
use iced::widget::{button, container, scrollable, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

pub const ROSE: Color = Color::from_rgb(0.98, 0.176, 0.282);
pub const TEXT: Color = Color::from_rgb(0.96, 0.96, 0.97);
pub const DIM: Color = Color::from_rgba(0.92, 0.92, 0.96, 0.62);
pub const FAINT: Color = Color::from_rgba(0.92, 0.92, 0.96, 0.36);
pub const SURFACE: Color = Color::from_rgba(0.11, 0.11, 0.125, 0.52);
pub const SURFACE_STRONG: Color = Color::from_rgba(0.14, 0.14, 0.165, 0.86);
pub const HOVER: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.075);
pub const ACTIVE: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.13);
pub const BORDER: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.09);

pub const RADIUS: f32 = 22.0;
pub const RADIUS_SM: f32 = 12.0;

pub fn rgb(c: [f32; 3]) -> Color {
    Color::from_rgb(c[0], c[1], c[2])
}

pub fn with_alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

/// Readable text on top of a colour.
pub fn on(c: Color) -> Color {
    let l = 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
    if l > 0.62 { Color::from_rgb(0.08, 0.08, 0.1) } else { Color::WHITE }
}

pub fn theme() -> Theme {
    Theme::custom(
        "Spotidwid".to_string(),
        iced::theme::Palette {
            background: Color::from_rgb(0.055, 0.055, 0.07),
            text: TEXT,
            primary: ROSE,
            success: Color::from_rgb(0.2, 0.8, 0.45),
            warning: Color::from_rgb(1.0, 0.75, 0.2),
            danger: Color::from_rgb(1.0, 0.35, 0.35),
        },
    )
}

/// A translucent panel: no live blur (cheap), just a tinted surface with a
/// hairline border and a soft top highlight.
pub fn panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SURFACE)),
        border: Border { color: BORDER, width: 1.0, radius: RADIUS.into() },
        text_color: Some(TEXT),
        ..container::Style::default()
    }
}

pub fn card(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SURFACE_STRONG)),
        border: Border { color: BORDER, width: 1.0, radius: RADIUS.into() },
        text_color: Some(TEXT),
        shadow: Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.35), offset: Vector::new(0.0, 12.0), blur_radius: 40.0 },
        ..container::Style::default()
    }
}

pub fn rounded(radius: f32, color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(color)),
        border: Border { radius: radius.into(), ..Border::default() },
        ..container::Style::default()
    }
}

/// Window controls; the close button turns red on hover.
pub fn window_button(close: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered if close => Some(Color::from_rgb(0.9, 0.17, 0.2)),
            button::Status::Pressed if close => Some(Color::from_rgb(0.75, 0.12, 0.16)),
            button::Status::Hovered => Some(HOVER),
            button::Status::Pressed => Some(ACTIVE),
            _ => None,
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: TEXT,
            border: Border { radius: 8.0.into(), ..Border::default() },
            ..button::Style::default()
        }
    }
}

/// A filled pill (primary actions).
pub fn pill(color: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let c = match status {
            button::Status::Hovered => Color { r: (color.r * 1.08).min(1.0), g: (color.g * 1.08).min(1.0), b: (color.b * 1.08).min(1.0), a: 1.0 },
            button::Status::Pressed => Color { r: color.r * 0.9, g: color.g * 0.9, b: color.b * 0.9, a: 1.0 },
            button::Status::Disabled => with_alpha(color, 0.4),
            _ => color,
        };
        button::Style {
            background: Some(Background::Color(c)),
            text_color: on(color),
            border: Border { radius: Radius::new(999.0), ..Border::default() },
            shadow: Shadow { color: with_alpha(color, 0.35), offset: Vector::new(0.0, 6.0), blur_radius: 18.0 },
            ..button::Style::default()
        }
    }
}

/// A quiet outlined pill (secondary actions).
pub fn ghost(_: &Theme, status: button::Status) -> button::Style {
    button::Style {
        background: Some(Background::Color(match status {
            button::Status::Hovered => ACTIVE,
            button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.18),
            _ => HOVER,
        })),
        text_color: TEXT,
        border: Border { color: BORDER, width: 1.0, radius: Radius::new(999.0) },
        ..button::Style::default()
    }
}

pub fn input(_: &Theme, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: Background::Color(Color::from_rgba(1.0, 1.0, 1.0, if focused { 0.1 } else { 0.06 })),
        border: Border { color: if focused { with_alpha(ROSE, 0.7) } else { BORDER }, width: 1.0, radius: RADIUS_SM.into() },
        icon: DIM,
        placeholder: FAINT,
        value: TEXT,
        selection: with_alpha(ROSE, 0.35),
    }
}

/// Thin, quiet scrollbars that appear over the content.
pub fn scroll(_: &Theme, status: scrollable::Status) -> scrollable::Style {
    let hovered = matches!(status, scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. });
    let rail = scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller {
            background: Background::Color(Color::from_rgba(1.0, 1.0, 1.0, if hovered { 0.28 } else { 0.14 })),
            border: Border { radius: 4.0.into(), ..Border::default() },
        },
    };
    scrollable::Style {
        container: container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: None,
        auto_scroll: scrollable::AutoScroll {
            background: Background::Color(SURFACE_STRONG),
            border: Border { radius: 999.0.into(), width: 1.0, color: BORDER },
            shadow: Shadow::default(),
            icon: TEXT,
        },
    }
}

pub fn tooltip(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.12, 0.12, 0.14, 0.96))),
        border: Border { color: BORDER, width: 1.0, radius: 8.0.into() },
        text_color: Some(TEXT),
        shadow: Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.4), offset: Vector::new(0.0, 4.0), blur_radius: 14.0 },
        ..container::Style::default()
    }
}
