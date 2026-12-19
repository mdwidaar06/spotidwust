//! Colours, spacing, type and widget styles.
//!
//! Two looks share one layout. Glass: translucent panels over the backdrop,
//! glass on floating pieces. Clean: flat opaque surfaces and 1 px dividers,
//! no glass anywhere. The album colour tints the player and the visualiser
//! (in Clean only the play button, the seek fill and the visualiser).
use crate::prefs::Look;
use iced::border::Radius;
use iced::widget::{button, container, scrollable, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};
use std::cell::Cell;

// --- Spacing scale --------------------------------------------------------
pub const S1: f32 = 4.0;
pub const S2: f32 = 8.0;
pub const S3: f32 = 12.0;
pub const S4: f32 = 16.0;
pub const S5: f32 = 24.0;

// --- Type scale -----------------------------------------------------------
pub const T_CAPTION: f32 = 11.0;
pub const T_SMALL: f32 = 12.0;
pub const T_BODY: f32 = 13.0;
pub const T_LABEL: f32 = 14.0;
pub const T_HEADING: f32 = 16.0;
pub const T_TITLE: f32 = 26.0;

// --- Icon sizes (whole pixels) and Lucide stroke --------------------------
pub const ICON_ROW: f32 = 16.0;
pub const ICON_PLAYER: f32 = 18.0;
/// Lucide stroke width in tenths of a pixel at 24 px.
pub const STROKE: u8 = 17;

pub const ROSE: Color = Color::from_rgb(0.98, 0.176, 0.282);
pub const TEXT: Color = Color::from_rgb(0.96, 0.96, 0.97);
pub const DIM: Color = Color::from_rgba(0.92, 0.92, 0.96, 0.62);
pub const FAINT: Color = Color::from_rgba(0.92, 0.92, 0.96, 0.36);

/// Clean surfaces: window, panels, raised (hover, selection, controls).
pub const CLEAN_BG: Color = Color::from_rgb(0x12 as f32 / 255.0, 0x12 as f32 / 255.0, 0x14 as f32 / 255.0);
pub const CLEAN_PANEL: Color = Color::from_rgb(0x1a as f32 / 255.0, 0x1a as f32 / 255.0, 0x1d as f32 / 255.0);
pub const CLEAN_RAISED: Color = Color::from_rgb(0x22 as f32 / 255.0, 0x22 as f32 / 255.0, 0x26 as f32 / 255.0);
/// Selection pills and hover beads in Clean: one step above raised.
pub const CLEAN_BEAD: Color = Color::from_rgb(0x2e as f32 / 255.0, 0x2e as f32 / 255.0, 0x33 as f32 / 255.0);
pub const CLEAN_DIVIDER: Color = Color::from_rgb(0x2a as f32 / 255.0, 0x2a as f32 / 255.0, 0x2f as f32 / 255.0);
/// Menus and dialogs in Clean: a step lighter than anything under them, so
/// they lift off the page even where the shadow has little dark to show on.
pub const CLEAN_POPUP: Color = Color::from_rgb(0x28 as f32 / 255.0, 0x28 as f32 / 255.0, 0x2d as f32 / 255.0);

pub const RADIUS: f32 = 16.0;
pub const RADIUS_SM: f32 = 10.0;

thread_local! {
    static LOOK: Cell<Look> = const { Cell::new(Look::Glass) };
    static ACCENT: Cell<Color> = const { Cell::new(ROSE) };
    static TINT: Cell<Option<Color>> = const { Cell::new(None) };
    static PANEL_ALPHA: Cell<f32> = const { Cell::new(0.5) };
}

/// How solid Glass panels are over the gradient (the Panel opacity setting).
pub fn set_panel_alpha(a: f32) {
    PANEL_ALPHA.with(|p| p.set(a.clamp(0.15, 0.95)));
}

/// Set once per frame by the view. Rose, or a vivid album colour when the
/// interface follows the album (then panels also take a faint tint of it).
pub fn set_accent(album: Option<[f32; 3]>) {
    let c = album.map(vivid).unwrap_or(ROSE);
    ACCENT.with(|a| a.set(c));
    TINT.with(|t| t.set(album.map(|_| c)));
}

/// The accent colour: highlights, the active page, primary buttons, toggles.
pub fn accent() -> Color {
    ACCENT.with(|a| a.get())
}

/// An album colour made bright and saturated enough to read as an accent
/// on dark panels.
pub fn vivid(c: [f32; 3]) -> Color {
    let (r, g, b) = (c[0], c[1], c[2]);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d < 0.04 {
        // Near grey: fall back to the house rose rather than a dull accent.
        return ROSE;
    }
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } / 6.0;
    let (s, l) = (s.max(0.6), l.clamp(0.56, 0.66));
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let ch = |t: f32| {
        let t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    Color::from_rgb(ch(h + 1.0 / 3.0), ch(h), ch(h - 1.0 / 3.0))
}

fn tinted(base: Color, amount: f32) -> Color {
    match TINT.with(|t| t.get()) {
        Some(t) => Color { r: base.r + (t.r - base.r) * amount, g: base.g + (t.g - base.g) * amount, b: base.b + (t.b - base.b) * amount, a: base.a },
        None => base,
    }
}

/// Set once per frame by the view; styles read it when they are drawn.
pub fn set_look(look: Look) {
    LOOK.with(|l| l.set(look));
}

pub fn clean() -> bool {
    LOOK.with(|l| l.get()) == Look::Clean
}

pub fn surface() -> Color {
    tinted(if clean() { CLEAN_PANEL } else { Color::from_rgba(0.11, 0.11, 0.125, PANEL_ALPHA.with(|p| p.get())) }, 0.06)
}

pub fn surface_strong() -> Color {
    tinted(if clean() { CLEAN_PANEL } else { Color::from_rgba(0.14, 0.14, 0.165, PANEL_ALPHA.with(|p| p.get()).max(0.9)) }, 0.06)
}

/// Hairline borders: about 5 % white in Glass, a 1 px divider in Clean.
pub fn border() -> Color {
    if clean() { CLEAN_DIVIDER } else { Color::from_rgba(1.0, 1.0, 1.0, 0.05) }
}

pub fn hover() -> Color {
    // Washes rather than greys, so a hover shows on a menu as on a panel.
    if clean() { Color::from_rgba(1.0, 1.0, 1.0, 0.045) } else { Color::from_rgba(1.0, 1.0, 1.0, 0.06) }
}

pub fn active() -> Color {
    // In Clean, a quiet white wash: it shows on panels and on menus alike.
    if clean() { Color::from_rgba(1.0, 1.0, 1.0, 0.075) } else { Color::from_rgba(1.0, 1.0, 1.0, 0.11) }
}

/// A quiet fill for wells (segmented controls, placeholders).
pub fn well() -> Color {
    if clean() { CLEAN_RAISED } else { Color::from_rgba(1.0, 1.0, 1.0, 0.05) }
}

pub fn rgb(c: [f32; 3]) -> Color {
    Color::from_rgb(c[0], c[1], c[2])
}

pub fn with_alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

/// Part way from `a` to `b` (`t` 0 to 1), alpha included.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    Color { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: a.a + (b.a - a.a) * t }
}

/// `c` with its own alpha scaled by `k` (`with_alpha` replaces it).
pub fn fade(c: Color, k: f32) -> Color {
    Color { a: c.a * k, ..c }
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
        background: Some(Background::Color(surface())),
        border: Border { color: border(), width: 1.0, radius: RADIUS.into() },
        text_color: Some(TEXT),
        ..container::Style::default()
    }
}

pub fn card(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(surface_strong())),
        border: Border { color: border(), width: 1.0, radius: RADIUS.into() },
        text_color: Some(TEXT),
        shadow: if clean() { Shadow::default() } else { Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.3), offset: Vector::new(0.0, 8.0), blur_radius: 28.0 } },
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
            button::Status::Hovered => Some(hover()),
            button::Status::Pressed => Some(active()),
            _ => None,
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: TEXT,
            border: Border { radius: 0.0.into(), ..Border::default() },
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
            button::Status::Hovered => active(),
            button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.18),
            _ => hover(),
        })),
        text_color: TEXT,
        border: Border { color: border(), width: 1.0, radius: Radius::new(999.0) },
        ..button::Style::default()
    }
}

pub fn input(_: &Theme, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: Background::Color(Color::from_rgba(1.0, 1.0, 1.0, if focused { 0.1 } else { 0.06 })),
        border: Border { color: if focused { with_alpha(accent(), 0.7) } else { border() }, width: 1.0, radius: RADIUS_SM.into() },
        icon: DIM,
        placeholder: FAINT,
        value: TEXT,
        selection: with_alpha(accent(), 0.35),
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
            background: Background::Color(surface_strong()),
            border: Border { radius: 999.0.into(), width: 1.0, color: border() },
            shadow: Shadow::default(),
            icon: TEXT,
        },
    }
}

pub fn tooltip(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.12, 0.12, 0.14, 0.96))),
        border: Border { color: border(), width: 1.0, radius: 8.0.into() },
        text_color: Some(TEXT),
        shadow: Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.4), offset: Vector::new(0.0, 4.0), blur_radius: 14.0 },
        ..container::Style::default()
    }
}

/// A filter chip (Library tabs, search tabs): filled when chosen.
pub fn chip(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let bg = if on { TEXT } else if hovered { active() } else { well() };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if on { Color::from_rgb(0.07, 0.07, 0.08) } else { TEXT },
            border: Border { radius: Radius::new(999.0), width: if clean() && !on { 1.0 } else { 0.0 }, color: border() },
            ..button::Style::default()
        }
    }
}

/// A row that highlights on hover (menu items, finder results).
pub fn row_button(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: match status {
            button::Status::Hovered | button::Status::Pressed => Some(Background::Color(active())),
            _ if selected => Some(Background::Color(hover())),
            _ => None,
        },
        text_color: TEXT,
        border: Border { radius: 6.0.into(), ..Border::default() },
        ..button::Style::default()
    }
}

/// A pill that turns red on hover: deleting.
pub fn pick(_: &Theme, status: iced::widget::pick_list::Status) -> iced::widget::pick_list::Style {
    let hovered = matches!(status, iced::widget::pick_list::Status::Hovered | iced::widget::pick_list::Status::Opened { .. });
    iced::widget::pick_list::Style {
        text_color: TEXT,
        placeholder_color: FAINT,
        handle_color: DIM,
        background: Background::Color(if hovered { active() } else { well() }),
        border: Border { radius: RADIUS_SM.into(), width: 1.0, color: border() },
    }
}

pub fn pick_menu(_: &Theme) -> iced::overlay::menu::Style {
    iced::overlay::menu::Style {
        background: Background::Color(if clean() { CLEAN_POPUP } else { Color::from_rgba(0.13, 0.13, 0.15, 0.98) }),
        border: Border { radius: RADIUS_SM.into(), width: 1.0, color: border() },
        text_color: TEXT,
        selected_text_color: TEXT,
        selected_background: Background::Color(active()),
        shadow: Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.4), offset: Vector::new(0.0, 8.0), blur_radius: 24.0 },
    }
}

/// The floating menu and dialog surface.
pub fn popup(_: &Theme) -> container::Style {
    let clean = clean();
    container::Style {
        background: Some(Background::Color(if clean { CLEAN_POPUP } else { Color::from_rgba(0.12, 0.12, 0.14, 0.97) })),
        border: Border { color: Color::from_rgba(1.0, 1.0, 1.0, if clean { 0.09 } else { 0.08 }), width: 1.0, radius: RADIUS_SM.into() },
        text_color: Some(TEXT),
        shadow: Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, if clean { 0.55 } else { 0.45 }), offset: Vector::new(0.0, 12.0), blur_radius: 34.0 },
        ..container::Style::default()
    }
}

pub fn scrim(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.5))), ..container::Style::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vivid_brightens_dark_album_colours_and_keeps_the_hue() {
        let c = vivid([0.3, 0.12, 0.02]); // a dark brown-orange
        let l = (c.r.max(c.g).max(c.b) + c.r.min(c.g).min(c.b)) / 2.0;
        assert!((0.55..=0.67).contains(&l), "lightness {l}");
        assert!(c.r > c.g && c.g > c.b, "hue kept: {c:?}");
        // Greys fall back to the house rose.
        assert_eq!(vivid([0.4, 0.4, 0.41]), ROSE);
    }
}
