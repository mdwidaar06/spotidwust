//! Colours, spacing, type, shapes and widget styles.
//!
//! Four looks share one layout, and each is bold in one place only.
//! Liquid Glass: the lens. Floating pieces bend what is under them; small
//! things are beads of glass with a lit rim; panels stay quiet.
//! Acrylic: Windows 11. Frost and grain, 8 and 4 px corners, a line round
//! everything that is lighter along the top, and a short accent bar that
//! marks what is chosen.
//! Material: the cover's colour. Tonal surfaces with no lines, full pills,
//! and shapes that turn from round to square when they are on.
//! Clean: nothing floats. Flat panels, hairlines, no shadows inside the
//! window; the only colour is the cover's, on the play button.
//! What differs between them is decided here (and in `gfx::glass`), so the
//! views don't have to ask which look is on.
use crate::prefs::Look;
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
pub const T_CAPTION: f32 = 12.0;
pub const T_SMALL: f32 = 13.0;
pub const T_BODY: f32 = 14.0;
pub const T_LABEL: f32 = 15.0;
pub const T_HEADING: f32 = 18.0;
pub const T_TITLE: f32 = 28.0;

// --- Icon sizes (whole pixels) and Lucide stroke --------------------------
pub const ICON_ROW: f32 = 16.0;
pub const ICON_PLAYER: f32 = 18.0;
/// Lucide stroke width in tenths of a pixel at 24 px.
pub const STROKE: u8 = 17;

pub const ROSE: Color = Color::from_rgb(0.98, 0.176, 0.282);
/// Text on something dark whatever the window is (the Winamp player).
pub const PALE: Color = Color::from_rgb(0.96, 0.96, 0.97);

/// What is written: pale on a dark window, all but black on a light one.
pub fn text() -> Color {
    by_light(PALE, Color::from_rgb(0.085, 0.085, 0.1))
}

/// Text that says less.
pub fn dim() -> Color {
    by_light(Color::from_rgba(0.93, 0.93, 0.96, 0.82), Color::from_rgba(0.09, 0.09, 0.13, 0.78))
}

/// Placeholders, row numbers and what is switched off: not for text that must be read.
pub fn faint() -> Color {
    by_light(Color::from_rgba(0.93, 0.93, 0.96, 0.58), Color::from_rgba(0.09, 0.09, 0.13, 0.58))
}

const fn grey(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

// Clean's own colours.
fn clean_bg() -> Color {
    by_light(grey(0x12, 0x12, 0x14), grey(0xf1, 0xf1, 0xf4))
}

fn clean_panel() -> Color {
    by_light(grey(0x1a, 0x1a, 0x1d), Color::WHITE)
}

fn clean_divider() -> Color {
    by_light(grey(0x2a, 0x2a, 0x2f), grey(0xdd, 0xdd, 0xe3))
}

/// Menus and dialogs in Clean: a step lighter than anything under them, so
/// they lift off the page even where the shadow has little dark to show on.
fn clean_popup() -> Color {
    by_light(grey(0x28, 0x28, 0x2d), Color::WHITE)
}

/// What Material's palette is made from: the source colour, and a palette's other two.
type Sources = (Color, Option<[Color; 2]>, bool);

thread_local! {
    /// The window is light, and what is written on it dark.
    static LIGHT: Cell<bool> = const { Cell::new(false) };
    /// The new design rather than the classic one.
    static FRESH: Cell<bool> = const { Cell::new(false) };
    static LOOK: Cell<Look> = const { Cell::new(Look::Glass) };
    static ACCENT: Cell<Color> = const { Cell::new(ROSE) };
    static TINT: Cell<Option<Color>> = const { Cell::new(None) };
    /// The colour the accent was made from, as it is on the cover.
    static SOURCE: Cell<Color> = const { Cell::new(ROSE) };
    static PANEL_ALPHA: Cell<f32> = const { Cell::new(0.5) };
    /// How much of their usual tint the panels take (1: the standard).
    static PANEL_TINT: Cell<f32> = const { Cell::new(1.0) };
    /// What every corner is multiplied by (1: the look's own).
    static CORNERS: Cell<f32> = const { Cell::new(1.0) };
    /// A palette's second and third colour, light enough to draw with (none: one colour).
    static OTHERS: Cell<Option<[Color; 2]>> = const { Cell::new(None) };
    /// Material's palette, and the colours it was made from.
    static TONES: Cell<Option<(Sources, Tones)>> = const { Cell::new(None) };
    static SOFTWARE: Cell<bool> = const { Cell::new(false) };
}

/// Whether a window is being drawn without a graphics card: set as each
/// window starts to draw.
pub fn set_software(renderer: &iced::Renderer) {
    SOFTWARE.with(|s| s.set(matches!(renderer, iced::Renderer::Secondary(_))));
}

pub fn software() -> bool {
    SOFTWARE.with(Cell::get)
}

/// A shadow cast `down` pixels, `blur` pixels soft. The software renderer
/// gets none: it would add to a shadow with each small redraw, up to black.
pub fn shadow(color: Color, down: f32, blur: f32) -> Shadow {
    if software() {
        return Shadow::default();
    }
    // On a light window the same shadow looks much darker.
    let color = fade(color, by_light(1.0, 0.45));
    Shadow { color, offset: Vector::new(0.0, down), blur_radius: blur }
}

/// Whether the window is light: set before anything else here, as the colours
/// that follow are made to be seen on it.
pub fn set_light(light: bool) {
    LIGHT.with(|l| l.set(light));
}

pub fn light() -> bool {
    LIGHT.with(Cell::get)
}

/// Whether the app has the new design: quieter colours, fewer lines, and
/// movement that stops where it's going. It goes over any look and theme.
pub fn set_fresh(fresh: bool) {
    FRESH.with(|f| f.set(fresh));
}

pub fn fresh() -> bool {
    FRESH.with(Cell::get)
}

/// One of two values by the design.
pub fn if_fresh<T>(new: T, classic: T) -> T {
    if fresh() { new } else { classic }
}

fn by_light<T>(dark: T, on_light: T) -> T {
    if light() { on_light } else { dark }
}

/// Set once per frame by the view; styles read it when they are drawn.
pub fn set_look(look: Look) {
    LOOK.with(|l| l.set(look));
}

pub fn look() -> Look {
    LOOK.with(|l| l.get())
}

// --- Shapes -------------------------------------------------------------------

/// By look: Liquid Glass, Acrylic, Material, Clean.
fn by_look<T: Copy>(values: [T; 4]) -> T {
    values[look() as usize]
}

/// The Corners setting: every corner tighter or rounder than the look's own.
pub fn set_corners(scale: f32) {
    CORNERS.with(|c| c.set(scale.clamp(0.0, 1.6)));
}

/// A corner of the look's own, as the Corners setting has it, in whole pixels.
fn corner(values: [f32; 4]) -> f32 {
    // Glass and Clean are round enough with a little less in the new design.
    let less = if matches!(look(), Look::Glass | Look::Clean) { if_fresh(0.75, 1.0) } else { 1.0 };
    (by_look(values) * less * CORNERS.with(Cell::get)).round()
}

/// Fixed corners, and anything round: `r`, unless the Corners setting is square.
pub fn round(r: f32) -> f32 {
    if CORNERS.with(Cell::get) > 0.0 { r } else { 0.0 }
}

/// The corners of panels, dialogs and cards.
pub fn radius() -> f32 {
    corner([16.0, 8.0, 24.0, 16.0])
}

/// Menus, wells, fields and small cards.
pub fn radius_sm() -> f32 {
    corner([10.0, 6.0, 16.0, 10.0])
}

/// Rows in lists and menus.
pub fn radius_row() -> f32 {
    corner([6.0, 4.0, 12.0, 6.0])
}

/// The player bar.
pub fn radius_bar() -> f32 {
    corner([26.0, 8.0, 28.0, 18.0])
}

/// Covers in the player bar and in rows.
pub fn radius_cover() -> f32 {
    corner([10.0, 4.0, 12.0, 8.0])
}

/// An option in a segmented control.
fn radius_segment() -> f32 {
    corner([8.0, 4.0, 14.0, 7.0])
}

/// Buttons with a label: pills, except in Acrylic.
pub fn radius_button() -> f32 {
    round(by_look([999.0, 4.0, 999.0, 999.0]))
}

// --- Material's palette ----------------------------------------------------------

/// The colours of a Material scheme, all from one source colour. The numbers
/// in Google's scheme are tones: how light the eye sees a colour (L*, 0..100).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tones {
    pub primary: Color,
    pub on_primary: Color,
    pub container: Color,
    pub on_container: Color,
    pub secondary: Color,
    /// What is chosen among a few: a chip, an option. The palette's third colour.
    pub tertiary: Color,
    pub on_tertiary: Color,
    pub surface: Color,
    low: Color,
    mid: Color,
    high: Color,
    outline: Color,
}

impl Tones {
    /// The outline at a strength that shows as a control's own edge (3:1 on
    /// the surfaces).
    fn outline_strong(&self) -> Color {
        mix(self.outline, self.on_container, 0.42)
    }

    /// One source colour makes them all. A palette's second colour gives
    /// the secondary tones and its third the tertiary ones, as in Google's
    /// schemes; without a palette they are the source's own.
    fn from(source: Color, others: Option<[Color; 2]>) -> Self {
        // A grey cover makes a grey scheme.
        let strength = |saturation: f32| if saturation < 0.06 { 0.12 } else { (0.55 + saturation * 0.6).min(1.0) };
        let (hue, saturation) = hue_of(source);
        let k = strength(saturation);
        let of = |c: Color| {
            let (hue, saturation) = hue_of(c);
            (hue, strength(saturation))
        };
        let (second, third) = others.map_or(((hue, k), (hue, k)), |[b, c]| (of(b), of(c)));
        let tone = |s: f32, t: f32| tone(hue, s * k, t);
        if light() {
            return Self {
                primary: tone(0.72, 40.0),
                on_primary: Color::WHITE,
                container: tone(0.6, 88.0),
                on_container: tone(0.7, 12.0),
                secondary: self::tone(second.0, 0.4 * second.1, 88.0),
                tertiary: self::tone(third.0, 0.6 * third.1, 86.0),
                on_tertiary: self::tone(third.0, 0.7 * third.1, 12.0),
                surface: tone(0.3, 91.0),
                low: tone(0.35, 97.5),
                mid: tone(0.3, 92.0),
                high: tone(0.3, 88.5),
                outline: tone(0.14, 76.0),
            };
        }
        Self {
            primary: tone(0.72, 80.0),
            on_primary: tone(0.6, 16.0),
            container: tone(0.55, 32.0),
            on_container: tone(0.7, 91.0),
            secondary: self::tone(second.0, 0.3 * second.1, 29.0),
            tertiary: self::tone(third.0, 0.55 * third.1, 32.0),
            on_tertiary: self::tone(third.0, 0.7 * third.1, 91.0),
            surface: tone(0.2, 6.0),
            low: tone(0.18, 10.5),
            mid: tone(0.17, 14.0),
            high: tone(0.16, 18.0),
            outline: tone(0.14, 34.0),
        }
    }
}

/// Material's palette for the current accent.
pub fn tones() -> Tones {
    let source = (SOURCE.with(|s| s.get()), OTHERS.with(|o| o.get()), light());
    TONES.with(|cached| match cached.get() {
        Some((from, tones)) if from == source => tones,
        _ => {
            let tones = Tones::from(source.0, source.1);
            cached.set(Some((source, tones)));
            tones
        }
    })
}

/// How light the eye sees a colour (CIE L*, 0..100).
fn lightness(c: Color) -> f32 {
    let y = luminance(c);
    if y <= 0.008_856 { y * 903.3 } else { 116.0 * y.cbrt() - 16.0 }
}

/// The colour of this hue (0..1) and saturation that the eye sees as `t` light.
fn tone(hue: f32, saturation: f32, t: f32) -> Color {
    let (mut dark, mut light) = (0.0, 1.0);
    for _ in 0..14 {
        let middle = (dark + light) / 2.0;
        if lightness(hsl(hue, saturation, middle)) < t { dark = middle } else { light = middle }
    }
    hsl(hue, saturation, (dark + light) / 2.0)
}

/// Hue (0..1) and saturation (0..1, as in HSL) of a colour.
fn hue_of(c: Color) -> (f32, f32) {
    let (max, min) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
    let d = max - min;
    if d < 1e-4 {
        return (0.0, 0.0);
    }
    let sum = max + min;
    let s = d / if sum > 1.0 { 2.0 - sum } else { sum };
    let h = if max == c.r {
        ((c.g - c.b) / d).rem_euclid(6.0)
    } else if max == c.g {
        (c.b - c.r) / d + 2.0
    } else {
        (c.r - c.g) / d + 4.0
    };
    (h / 6.0, s.min(1.0))
}

fn hsl(h: f32, s: f32, l: f32) -> Color {
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let channel = |t: f32| {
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
    Color::from_rgb(channel(h + 1.0 / 3.0), channel(h), channel(h - 1.0 / 3.0))
}

// --- Colours ------------------------------------------------------------------------

/// How solid the panels are over the backdrop (the Panel opacity setting).
pub fn set_panel_alpha(a: f32) {
    PANEL_ALPHA.with(|p| p.set(a.clamp(0.15, 0.95)));
}

/// Where the interface's colours come from.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Source {
    /// The colour of buttons and highlights (none: the house rose).
    pub accent: Option<[f32; 3]>,
    /// A palette's second and third colour. With them the accent is used as
    /// chosen, not made vivid.
    pub others: Option<[[f32; 3]; 2]>,
}

/// Set once per frame by the view. Rose, or a vivid album colour when the
/// interface follows the album (then panels also take a faint tint of it),
/// or a palette's colours.
pub fn set_accent(from: Source) {
    let c = match (from.accent, from.others) {
        (Some(c), Some(_)) => lifted(rgb(c)),
        (Some(c), None) => vivid(c),
        (None, _) => house(),
    };
    ACCENT.with(|a| a.set(c));
    TINT.with(|t| t.set(from.accent.map(|_| c)));
    SOURCE.with(|s| s.set(from.accent.map_or(ROSE, rgb)));
    OTHERS.with(|o| o.set(from.others.map(|others| others.map(|c| lifted(rgb(c))))));
}

/// The least light (L*) a colour that draws on dark panels may be: 3:1 on
/// the lightest of them. And the most it may be on light ones.
const DRAWN: f32 = 58.0;
const DRAWN_ON_LIGHT: f32 = 50.0;

/// `c`, made light enough to draw with on dark panels, or dark enough on
/// light ones. Its hue and how colourful it is stay, so a grey stays grey.
pub fn lifted(c: Color) -> Color {
    let (l, on_light) = (lightness(c), light());
    if on_light && l <= DRAWN_ON_LIGHT || !on_light && l >= DRAWN {
        return c;
    }
    let (hue, saturation) = hue_of(c);
    tone(hue, saturation, by_light(DRAWN, DRAWN_ON_LIGHT))
}

/// What a line of colour runs through from its start to its end: the
/// palette's colours from `key` on, or `key` alone without a palette. The
/// seek bar and the visualisers draw with it.
pub fn ramp(key: Color) -> [Color; 3] {
    match OTHERS.with(|o| o.get()) {
        Some([second, third]) => [key, second, third],
        None => [key; 3],
    }
}

/// The colour `t` of the way (0 to 1) along a ramp.
pub fn along(ramp: [Color; 3], t: f32) -> Color {
    let t = t.clamp(0.0, 1.0) * 2.0;
    if t < 1.0 { mix(ramp[0], ramp[1], t) } else { mix(ramp[1], ramp[2], t - 1.0) }
}

/// The accent colour: highlights, the active page, primary buttons, toggles.
pub fn accent() -> Color {
    if look() == Look::Material { tones().primary } else { ACCENT.with(|a| a.get()) }
}

/// The colour of the play button and the part of the song played: the
/// cover's own, or Material's main colour.
pub fn key(album: [f32; 3]) -> Color {
    if look() == Look::Material {
        tones().primary
    } else if OTHERS.with(|o| o.get()).is_some() {
        // A palette has a colour of its own for this; `album` is its backdrop's.
        ACCENT.with(|a| a.get())
    } else {
        let c = rgb(album);
        // On quiet panels a dark cover's colour has to be lifted to be seen.
        let c = if fresh() { lifted(quieter(c, 0.25)) } else { c };
        by_light(c, lifted(c))
    }
}

/// An album colour made bright and saturated enough to read as an accent
/// on dark panels.
/// (or on light ones).
pub fn vivid(c: [f32; 3]) -> Color {
    let (hue, saturation) = hue_of(rgb(c));
    let (max, min) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    if max - min < 0.04 {
        // Near grey: fall back to the house rose rather than a dull accent.
        return house();
    }
    let l = (max + min) / 2.0;
    by_light(hsl(hue, saturation.max(0.6), l.clamp(0.56, 0.66)), lifted(hsl(hue, saturation.max(0.6), l.clamp(0.34, 0.5))))
}

/// The app's own accent, a little softer in the new design.
fn house() -> Color {
    let rose = if_fresh(Color::from_rgb(0.94, 0.31, 0.39), ROSE);
    by_light(rose, lifted(rose))
}

/// A colour with a part of its colourfulness taken away, as bright as before.
fn quieter(c: Color, by: f32) -> Color {
    let grey = c.r * 0.3 + c.g * 0.59 + c.b * 0.11;
    mix(c, Color { r: grey, g: grey, b: grey, a: c.a }, by)
}

/// How much of the accent colour the panels take: 1 is the standard tint,
/// 0 none, up to 4 (the "Colour in panels" setting).
pub fn set_panel_tint(k: f32) {
    PANEL_TINT.with(|p| p.set(k.clamp(0.0, 4.0)));
}

fn tinted(base: Color, amount: f32) -> Color {
    match TINT.with(|t| t.get()) {
        Some(t) => Color { a: base.a, ..mix(base, t, amount * PANEL_TINT.with(Cell::get) * if_fresh(0.4, 1.0)) },
        None => base,
    }
}

/// A thin layer that stands out from the window under it: white over dark,
/// black over light, where less of it shows as much.
pub fn wash(alpha: f32) -> Color {
    by_light(Color { a: alpha, ..Color::WHITE }, Color { a: alpha * 0.8, ..Color::BLACK })
}

/// The window's own colour, under the backdrop's colours.
pub fn ground() -> Color {
    match look() {
        Look::Glass => by_light(Color::from_rgb(0.045, 0.045, 0.058), Color::from_rgb(0.93, 0.93, 0.95)),
        Look::Acrylic => by_light(Color::from_rgb(0.075, 0.075, 0.082), Color::from_rgb(0.92, 0.92, 0.93)),
        Look::Material => tones().surface,
        Look::Clean => clean_bg(),
    }
}

/// The panels: the sidebar, the page, the panel on the right.
pub fn surface() -> Color {
    let alpha = PANEL_ALPHA.with(|p| p.get());
    // Without blurred glass over them, panels are more solid; light ones are
    // too, as what is behind them has more to say on a light window.
    let solid = if_fresh(0.72 + alpha * 0.28, 0.5 + alpha * 0.5);
    // The new design's are nearly solid on a dark window too.
    let dark = |alpha: f32| if_fresh(solid, alpha);
    match look() {
        Look::Glass => tinted(with_alpha(by_light(Color::from_rgb(0.11, 0.11, 0.125), Color::from_rgb(0.99, 0.99, 1.0)), by_light(dark(alpha), solid)), 0.06),
        Look::Acrylic => tinted(with_alpha(by_light(Color::from_rgb(0.17, 0.17, 0.175), Color::from_rgb(0.98, 0.98, 0.985)), by_light(dark((alpha + 0.1).min(0.95)), solid)), 0.05),
        Look::Material => with_alpha(tones().low, solid),
        Look::Clean => tinted(with_alpha(clean_panel(), solid), 0.04),
    }
}

pub fn surface_strong() -> Color {
    match look() {
        Look::Glass => tinted(with_alpha(by_light(Color::from_rgb(0.14, 0.14, 0.165), Color::from_rgb(0.985, 0.985, 0.995)), PANEL_ALPHA.with(|p| p.get()).max(0.9)), 0.06),
        Look::Acrylic => tinted(with_alpha(by_light(Color::from_rgb(0.18, 0.18, 0.185), Color::from_rgb(0.975, 0.975, 0.98)), 0.95), 0.05),
        Look::Material => tones().mid,
        Look::Clean => tinted(clean_panel(), 0.06),
    }
}

/// The line round a panel (none in Material).
fn outline() -> Color {
    if look() == Look::Material { Color::TRANSPARENT } else { border() }
}

/// Dividers and the lines round fields and wells.
pub fn border() -> Color {
    match look() {
        Look::Glass | Look::Acrylic if fresh() => wash(0.045),
        Look::Glass => wash(0.05),
        Look::Acrylic => wash(0.07),
        Look::Material => with_alpha(tones().outline, 0.5),
        Look::Clean => clean_divider(),
    }
}

pub fn hover() -> Color {
    // Washes rather than greys, so a hover shows on a menu as on a panel.
    by_look([wash(0.06), wash(0.06), wash(0.07), wash(0.045)])
}

pub fn active() -> Color {
    by_look([wash(0.11), wash(0.1), wash(0.12), wash(0.075)])
}

/// What menus and dialogs of glass are tinted with, enough that rows of text
/// read easily over whatever is under them; the pop-out player's drawer too.
pub fn glass_tint() -> [f32; 3] {
    match look() {
        Look::Acrylic => by_light([0.165, 0.165, 0.17], [0.97, 0.97, 0.975]),
        _ => by_light([0.055, 0.055, 0.07], [0.98, 0.98, 0.99]),
    }
}

/// The brightest a colour behind the window gets (its luminance).
const BEHIND: f32 = 0.28;

/// A colour for behind the window: as it is, unless it is so bright that
/// the text on the panels over it would be hard to read. Then the same
/// colour, deeper.
/// On a light window they are as they are: the backdrop makes them pale.
pub fn calmed(c: [f32; 3]) -> [f32; 3] {
    let l = luminance(Color::from_rgb(c[0], c[1], c[2]));
    if l <= BEHIND || light() {
        return c;
    }
    // Scaled in linear light, where luminance is counted.
    let k = BEHIND / l;
    let deeper = |v: f32| {
        let lin = linear(v) * k;
        if lin <= 0.0031308 { lin * 12.92 } else { 1.055 * lin.powf(1.0 / 2.4) - 0.055 }
    };
    c.map(deeper)
}

/// The same behind light panels: as much white in it as dark text over it needs.
fn paled(c: [f32; 3]) -> Color {
    let c = rgb(c);
    let l = lightness(c);
    mix(c, Color::WHITE, ((82.0 - l) / (100.0 - l).max(1.0)).clamp(0.0, 1.0))
}

/// Under the pointer while it is held down.
pub fn pressed() -> Color {
    by_look([wash(0.16), wash(0.15), wash(0.17), wash(0.11)])
}

/// A quiet fill for wells (segmented controls, placeholders).
pub fn well() -> Color {
    match look() {
        Look::Material => tones().mid,
        _ => by_look([wash(0.05), wash(0.055), wash(0.0), wash(0.04)]),
    }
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

/// `wash` laid over a solid `base`.
fn over(base: Color, wash: Color) -> Color {
    Color { a: base.a, ..mix(base, Color { a: base.a, ..wash }, wash.a) }
}

/// What is drawn on bright colours: all but black, so it reads on every
/// colour that white doesn't.
const INK: Color = Color::from_rgb(0.02, 0.02, 0.024);

/// One channel of an sRGB colour in linear light.
fn linear(v: f32) -> f32 {
    if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// How bright a colour is, as the contrast rules count it (0 to 1).
pub fn luminance(c: Color) -> f32 {
    0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
}

/// How far apart two solid colours are, from 1 (the same) to 21 (black on
/// white). Text wants 4.5, icons and the edges of controls 3 (WCAG).
fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (luminance(a) + 0.05, luminance(b) + 0.05);
    (a / b).max(b / a)
}

/// An icon on top of a colour: white where it stands out well (3:1 and a
/// little more), ink on anything brighter.
pub fn on(c: Color) -> Color {
    if contrast(Color::WHITE, c) >= 3.5 { Color::WHITE } else { INK }
}

/// A colour to write on, and what to write with (4.5:1). White stays white
/// where it nearly reads: the colour goes a little deeper under it.
pub fn filled(c: Color) -> (Color, Color) {
    let text = on(c);
    if text == INK || contrast(text, c) >= 4.5 {
        return (c, text);
    }
    // Deeper in even steps until white reads; the hue stays.
    let mut fill = c;
    for _ in 0..24 {
        fill = Color { r: fill.r * 0.97, g: fill.g * 0.97, b: fill.b * 0.97, a: c.a };
        if contrast(text, fill) >= 4.5 {
            break;
        }
    }
    (fill, text)
}

/// A panel: no live blur (cheap), a tinted surface with a hairline round it.
pub fn panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(surface())),
        border: Border { color: outline(), width: 1.0, radius: radius().into() },
        text_color: Some(text()),
        ..container::Style::default()
    }
}

/// The page's panel, in the colour of the album or playlist it shows: most at
/// the top, a hint of it further down. The last of `colour` is how much.
pub fn page(theme: &Theme, colour: [f32; 4]) -> container::Style {
    let plain = panel(theme);
    let [r, g, b, much] = colour;
    let much = much * if_fresh(0.45, 1.0);
    if much < 0.005 {
        return plain;
    }
    let base = surface();
    let colour = by_light(rgb(calmed([r, g, b])), paled([r, g, b]));
    let with = |part: f32, solid: f32| {
        let part = part * much;
        Color { a: base.a + (1.0 - base.a) * solid * much, ..mix(base, colour, part) }
    };
    let down = iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI)).add_stop(0.0, with(0.8, 0.55)).add_stop(0.4, with(0.4, 0.35)).add_stop(1.0, with(0.2, 0.2));
    container::Style { background: Some(Background::Gradient(down.into())), ..plain }
}

pub fn card(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(surface_strong())),
        border: Border { color: outline(), width: 1.0, radius: radius().into() },
        text_color: Some(text()),
        shadow: if look() == Look::Clean { Shadow::default() } else { shadow(Color::from_rgba(0.0, 0.0, 0.0, 0.3), 8.0, 28.0) },
        ..container::Style::default()
    }
}

pub fn rounded(radius: f32, color: Color) -> impl Fn(&Theme) -> container::Style {
    let radius = round(radius);
    move |_| container::Style {
        background: Some(Background::Color(color)),
        border: Border { radius: radius.into(), ..Border::default() },
        ..container::Style::default()
    }
}

/// How thick the line round boxes on a panel is. In the new design their
/// fill is enough.
fn boxed() -> f32 {
    if_fresh(0.0, by_look([1.0, 1.0, 0.0, 1.0]))
}

/// Its colour. In the glass look it catches a little of the light the panels' edges have.
fn box_line() -> Color {
    if look() == Look::Glass { wash(0.1) } else { border() }
}

/// A box of related things on a panel: grouped settings, tiles, placeholders.
pub fn well_box(_: &Theme) -> container::Style {
    let line = boxed();
    container::Style {
        background: Some(Background::Color(well())),
        border: Border { radius: radius_sm().into(), width: line, color: box_line() },
        ..container::Style::default()
    }
}

/// The same box as a button: tiles, shortcuts, the top result.
pub fn well_button(_: &Theme, status: button::Status) -> button::Style {
    let lit = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: Some(Background::Color(if !lit { well() } else if look() == Look::Material { over(tones().mid, active()) } else { active() })),
        border: Border { radius: radius_sm().into(), width: boxed(), color: box_line() },
        text_color: text(),
        ..button::Style::default()
    }
}

/// A quick action in a menu. The `main` one (Play) carries the accent; the
/// others are quiet.
pub fn tile(main: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let lit = match status {
            button::Status::Hovered => 1.0,
            button::Status::Pressed => 1.6,
            _ => 0.0,
        };
        let material = look() == Look::Material;
        let fill = match (main, material) {
            (true, true) => over(tones().primary, wash(0.1 * lit)),
            (true, false) => with_alpha(accent(), 0.2 + 0.1 * lit),
            (false, true) => over(tones().secondary, wash(0.08 * lit)),
            (false, false) => wash(by_look([0.07, 0.055, 0.0, 0.05]) + 0.07 * lit),
        };
        // Glass beads have a lit rim; Windows draws a line; the rest have none.
        let rim = match look() {
            _ if fresh() => Color::TRANSPARENT,
            Look::Glass => wash(if main { 0.0 } else { 0.1 }),
            Look::Acrylic => wash(0.08),
            _ => Color::TRANSPARENT,
        };
        // Material's turn squarer while they are pressed.
        let radius = if material && lit > 1.0 { 10.0 } else { by_look([14.0, 4.0, 20.0, 8.0]) };
        button::Style {
            background: Some(Background::Color(fill)),
            border: Border { radius: radius.into(), width: if rim.a > 0.0 { 1.0 } else { 0.0 }, color: rim },
            text_color: text(),
            ..button::Style::default()
        }
    }
}

/// The label under a quiet tile's icon; Material's tiles are filled, so it is lighter there.
pub fn tile_label() -> Color {
    if look() == Look::Material { with_alpha(text(), 0.82) } else { dim() }
}

/// What is drawn on a menu's main tile.
pub fn on_tile(main: bool) -> Color {
    match (main, look()) {
        (true, Look::Material) => tones().on_primary,
        _ => text(),
    }
}

/// One of a few choices with a picture: ringed in the accent colour when chosen.
pub fn option(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let over = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let (width, color) = match (on, over) {
            (true, _) => (2.0, accent()),
            (false, _) if fresh() => (0.0, Color::TRANSPARENT),
            (false, true) => (1.0, wash(0.16)),
            (false, false) => (1.0, by_look([wash(0.06), wash(0.07), Color::TRANSPARENT, border()])),
        };
        button::Style {
            background: Some(Background::Color(match status {
                button::Status::Pressed if !on => active(),
                _ if over && !on => hover(),
                _ => wash(0.035),
            })),
            border: Border { radius: (radius_sm() + 2.0).into(), width, color },
            text_color: text(),
            ..button::Style::default()
        }
    }
}

/// The well of a segmented control.
pub fn segment_well(_: &Theme) -> container::Style {
    let material = look() == Look::Material;
    let radius = if material { round(999.0) } else { radius_segment() + round(2.0) };
    container::Style {
        background: Some(Background::Color(if material { tones().high } else { well() })),
        border: Border { radius: radius.into(), width: boxed(), color: border() },
        ..container::Style::default()
    }
}

/// The pill behind the chosen option of a segmented control: a bead of
/// glass, a raised key, a tonal pill, or a flat block.
pub fn segment_pill(_: &Theme) -> container::Style {
    let (fill, rim, shadow) = match look() {
        // On a light window the chosen one is a white key on a grey well.
        Look::Glass | Look::Acrylic | Look::Clean if light() => (Color::WHITE, wash(0.09), 0.25),
        Look::Glass | Look::Acrylic if fresh() => (wash(0.12), Color::TRANSPARENT, 0.0),
        Look::Glass => (wash(0.15), wash(0.2), 0.22),
        Look::Acrylic => (wash(0.09), wash(0.08), 0.0),
        Look::Material => (tones().container, Color::TRANSPARENT, 0.0),
        Look::Clean => (wash(0.1), Color::TRANSPARENT, 0.0),
    };
    container::Style {
        background: Some(Background::Color(fill)),
        border: Border { radius: if look() == Look::Material { round(999.0) } else { radius_segment() }.into(), width: if rim.a > 0.0 { 1.0 } else { 0.0 }, color: rim },
        shadow: self::shadow(Color::from_rgba(0.0, 0.0, 0.0, shadow), 1.0, 4.0),
        ..container::Style::default()
    }
}

/// The text of an option in a segmented control.
pub fn segment_text(on: bool) -> Color {
    match (on, look()) {
        (true, Look::Material) => tones().on_container,
        (true, _) => text(),
        (false, _) => dim(),
    }
}

/// Windows marks what is chosen with a short bar in the accent colour:
/// under an option, or at the left of a row. Its length and thickness;
/// nothing in the other looks.
pub fn marker() -> Option<(f32, f32, Color)> {
    (look() == Look::Acrylic).then(|| (16.0, 3.0, accent()))
}

/// How a switch is drawn, with the knob `x` of the way to on.
pub struct SwitchPaint {
    pub track: Color,
    /// The line round the track, and how thick it is.
    pub line: Color,
    pub line_width: f32,
    pub knob: Color,
    /// The knob's size, as a part of the room it has.
    pub knob_scale: f32,
    /// How dark the shadow under the knob is.
    pub shade: f32,
}

/// Each look has the switch of the system it comes from: Apple's solid knob,
/// Windows' outlined track and small dot, Google's knob that grows as it
/// turns on, and a flat one.
pub fn switch_paint(x: f32, hovered: bool) -> SwitchPaint {
    let x = x.clamp(0.0, 1.0);
    let off = wash(if hovered { 0.22 } else { 0.16 });
    match look() {
        Look::Glass if !fresh() => SwitchPaint { track: mix(off, accent(), x), line: wash(0.14), line_width: 1.0, knob: Color::WHITE, knob_scale: 1.0, shade: 0.28 },
        Look::Acrylic => SwitchPaint {
            track: mix(wash(if hovered { 0.08 } else { 0.03 }), accent(), x),
            line: fade(wash(0.62), 1.0 - x),
            line_width: 1.0,
            knob: mix(wash(0.82), on(accent()), x),
            knob_scale: if hovered { 0.82 } else { 0.72 },
            shade: 0.0,
        },
        Look::Material => {
            let t = tones();
            SwitchPaint { track: mix(t.high, t.primary, x), line: fade(t.outline_strong(), 1.0 - x), line_width: 1.5, knob: mix(t.outline_strong(), t.on_primary, x), knob_scale: 0.6 + 0.4 * x, shade: 0.0 }
        }
        Look::Glass | Look::Clean => SwitchPaint { track: mix(off, accent(), x), line: Color::TRANSPARENT, line_width: 0.0, knob: Color::WHITE, knob_scale: 1.0, shade: 0.0 },
    }
}

/// A button that shows nothing of its own.
pub fn bare(_: &Theme, _: button::Status) -> button::Style {
    button::Style { text_color: text(), ..button::Style::default() }
}

/// The disc behind an icon button under the pointer or while it is on, and
/// the pill behind a chosen option. `tint` colours it by `amount` (0: plain);
/// `opacity` fades it in.
pub fn bead(radius: f32, tint: Color, amount: f32, opacity: f32) -> container::Style {
    let on = amount > 0.0;
    let bare = by_light(Color::WHITE, Color::BLACK);
    let (fill, rim, radius) = match look() {
        Look::Glass if fresh() => (with_alpha(mix(bare, tint, (amount * 2.0).min(0.5)), 0.08 + amount * 0.3), Color::TRANSPARENT, radius),
        Look::Glass => (with_alpha(mix(bare, tint, (amount * 2.5).min(0.6)), 0.11 + amount * 0.45), wash(0.15), radius),
        Look::Acrylic => (with_alpha(mix(bare, tint, (amount * 2.0).min(0.5)), 0.08 + amount * 0.3), wash(0.05), radius.min(5.0)),
        // On, a button turns from round to square, as Google's do.
        Look::Material if on => (tones().secondary, Color::TRANSPARENT, (radius * 0.65).max(8.0).min(radius)),
        Look::Material => (wash(0.09), Color::TRANSPARENT, radius),
        Look::Clean => (wash(0.085 + amount * 0.3), Color::TRANSPARENT, radius),
    };
    container::Style {
        background: Some(Background::Color(fade(fill, opacity))),
        border: Border { radius: radius.into(), width: if rim.a > 0.0 { 1.0 } else { 0.0 }, color: fade(rim, opacity) },
        ..container::Style::default()
    }
}

/// A floating surface where nothing under it is blurred: the player bar in
/// Material and Clean, and everything that floats without a GPU. It lets some
/// of the backdrop through when it is `see_through`; `reach` is its shadow's.
pub fn raised(radius: f32, tint: Color, amount: f32, see_through: bool, reach: f32) -> container::Style {
    let base = match look() {
        Look::Material => tones().high,
        Look::Clean => if see_through { clean_panel() } else { clean_popup() },
        _ => by_light(mix(Color::from_rgb(0.15, 0.15, 0.175), tint, amount * 0.4), mix(Color::from_rgb(0.985, 0.985, 0.99), tint, amount * 0.1)),
    };
    let alpha = match (see_through, look()) {
        (false, _) => 1.0,
        (true, Look::Material) => 0.74,
        (true, _) => 0.66,
    };
    container::Style {
        background: Some(Background::Color(with_alpha(base, alpha))),
        border: Border { radius: radius.into(), width: 1.0, color: if look() == Look::Material { Color::TRANSPARENT } else { wash(0.08) } },
        // A shadow would show through a see-through surface.
        shadow: if see_through { Shadow::default() } else { shadow(Color::from_rgba(0.0, 0.0, 0.0, 0.5), reach * 0.4, reach * 1.3) },
        ..container::Style::default()
    }
}

/// The play button's colour: the cover's, `album`, or in the new design as
/// what is written, so that nothing else on screen competes with it.
pub fn ball(album: Color) -> Color {
    if look() == Look::Material { album } else { if_fresh(text(), album) }
}

/// The play button, `d` px across, in `color`. In Material it turns from a
/// circle into a rounded square as the music starts (`playing` 0 to 1).
pub fn play_ball(color: Color, d: f32, playing: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(color)),
        border: Border { radius: round((d * by_look([0.5, 0.5, 0.5 - 0.2 * playing.clamp(-0.2, 1.4), 0.5])).max(0.0)).into(), ..Border::default() },
        shadow: if look().floats() { if_fresh(shadow(Color { a: 0.25, ..Color::BLACK }, 1.0, 6.0), shadow(with_alpha(color, 0.4), 3.0, 12.0)) } else { Shadow::default() },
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
            text_color: text(),
            border: Border { radius: 0.0.into(), ..Border::default() },
            ..button::Style::default()
        }
    }
}

/// A filled button (primary actions).
pub fn pill(color: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    let (color, text) = filled(color);
    move |_, status| {
        let c = match status {
            // Under white text it goes deeper, so the text reads as well as before.
            button::Status::Hovered if text == Color::WHITE => mix(color, Color::BLACK, 0.08),
            button::Status::Hovered => Color { r: (color.r * 1.08).min(1.0), g: (color.g * 1.08).min(1.0), b: (color.b * 1.08).min(1.0), a: 1.0 },
            button::Status::Pressed => Color { r: color.r * 0.9, g: color.g * 0.9, b: color.b * 0.9, a: 1.0 },
            button::Status::Disabled => with_alpha(color, 0.4),
            _ => color,
        };
        // Material's buttons turn squarer while they are pressed.
        let pressed = look() == Look::Material && matches!(status, button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(c)),
            text_color: text,
            border: Border { radius: if pressed { round(12.0) } else { radius_button() }.into(), ..Border::default() },
            shadow: if look() == Look::Glass && !fresh() { shadow(with_alpha(color, 0.35), 6.0, 18.0) } else { Shadow::default() },
            ..button::Style::default()
        }
    }
}

/// A quiet button (secondary actions).
pub fn ghost(_: &Theme, status: button::Status) -> button::Style {
    let layer = match status {
        button::Status::Hovered => active(),
        button::Status::Pressed => wash(0.18),
        _ => hover(),
    };
    let material = look() == Look::Material;
    let pressed = material && matches!(status, button::Status::Pressed);
    button::Style {
        background: Some(Background::Color(if material { over(tones().secondary, if matches!(status, button::Status::Active) { wash(0.0) } else { layer }) } else { layer })),
        text_color: text(),
        border: Border { color: outline(), width: if_fresh(0.0, 1.0), radius: if pressed { round(12.0) } else { radius_button() }.into() },
        ..button::Style::default()
    }
}

pub fn input(_: &Theme, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    let hovered = matches!(status, text_input::Status::Hovered);
    text_input::Style {
        background: Background::Color(if look() == Look::Material { tones().high } else { wash(if focused { 0.1 } else if hovered { 0.08 } else { 0.06 }) }),
        border: Border { color: if focused { with_alpha(accent(), 0.7) } else if hovered { wash(0.22) } else { outline() }, width: 1.0, radius: radius_sm().into() },
        icon: dim(),
        placeholder: faint(),
        value: text(),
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
            background: Background::Color(wash(if hovered { 0.28 } else { 0.14 })),
            border: Border { radius: round(4.0).into(), ..Border::default() },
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
            icon: text(),
        },
    }
}

pub fn tooltip(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(if look() == Look::Material { tones().high } else { by_light(Color::from_rgba(0.12, 0.12, 0.14, 0.96), Color::from_rgba(0.99, 0.99, 1.0, 0.97)) })),
        border: Border { color: outline(), width: 1.0, radius: by_look([8.0, 4.0, 10.0, 8.0]).into() },
        text_color: Some(text()),
        shadow: shadow(Color::from_rgba(0.0, 0.0, 0.0, 0.4), 4.0, 14.0),
        ..container::Style::default()
    }
}

/// A filter chip (Library tabs, search tabs): filled when chosen.
pub fn chip(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let (chosen, ink) = match look() {
            Look::Material => (tones().tertiary, tones().on_tertiary),
            Look::Acrylic => filled(accent()),
            _ => (text(), by_light(Color::from_rgb(0.07, 0.07, 0.08), Color::WHITE)),
        };
        // In Material a chip is square until it is chosen.
        let radius = if look() == Look::Material && !on { round(10.0) } else { radius_button() };
        button::Style {
            background: Some(Background::Color(if on { chosen } else if hovered { active() } else { well() })),
            text_color: if on { ink } else { text() },
            border: Border { radius: radius.into(), width: if on { 0.0 } else { boxed() }, color: border() },
            ..button::Style::default()
        }
    }
}

/// A row that highlights on hover (menu items, finder results).
pub fn row_button(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: match status {
            // A press answers at once, a shade past the hover.
            button::Status::Pressed => Some(Background::Color(pressed())),
            button::Status::Hovered => Some(Background::Color(active())),
            _ if selected => Some(Background::Color(hover())),
            _ => None,
        },
        text_color: text(),
        border: Border { radius: radius_row().into(), ..Border::default() },
        ..button::Style::default()
    }
}

pub fn pick(_: &Theme, status: iced::widget::pick_list::Status) -> iced::widget::pick_list::Style {
    let hovered = matches!(status, iced::widget::pick_list::Status::Hovered | iced::widget::pick_list::Status::Opened { .. });
    iced::widget::pick_list::Style {
        text_color: text(),
        placeholder_color: faint(),
        handle_color: dim(),
        background: Background::Color(if hovered { active() } else { well() }),
        border: Border { radius: radius_sm().into(), width: 1.0, color: border() },
    }
}

pub fn pick_menu(_: &Theme) -> iced::overlay::menu::Style {
    iced::overlay::menu::Style {
        background: Background::Color(popup_fill()),
        border: Border { radius: radius_sm().into(), width: 1.0, color: border() },
        text_color: text(),
        selected_text_color: text(),
        selected_background: Background::Color(active()),
        shadow: shadow(Color::from_rgba(0.0, 0.0, 0.0, 0.4), 8.0, 24.0),
    }
}

fn popup_fill() -> Color {
    match look() {
        Look::Glass => by_light(Color::from_rgb(0.12, 0.12, 0.14), Color::from_rgb(0.985, 0.985, 0.995)),
        Look::Acrylic => by_light(Color::from_rgb(0.17, 0.17, 0.175), Color::from_rgb(0.975, 0.975, 0.98)),
        Look::Material => tones().high,
        Look::Clean => clean_popup(),
    }
}

/// A small solid surface that floats: a drag pill, a toast.
pub fn popup(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(popup_fill())),
        border: Border { color: if look() == Look::Material { Color::TRANSPARENT } else { wash(0.09) }, width: 1.0, radius: radius_sm().into() },
        text_color: Some(text()),
        shadow: shadow(Color::from_rgba(0.0, 0.0, 0.0, if look() == Look::Clean { 0.55 } else { 0.45 }), 12.0, 34.0),
        ..container::Style::default()
    }
}

pub fn scrim(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, by_light(0.5, 0.28)))), ..container::Style::default() }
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

    #[test]
    fn tones_are_as_light_as_they_say_whatever_the_hue() {
        for step in 0..12 {
            let hue = step as f32 / 12.0;
            for t in [6.0, 18.0, 32.0, 80.0, 91.0] {
                let c = tone(hue, 0.6, t);
                assert!((lightness(c) - t).abs() < 0.2, "hue {hue}, tone {t}: {}", lightness(c));
            }
        }
        assert!((lightness(Color::WHITE) - 100.0).abs() < 0.1 && lightness(Color::BLACK) < 0.01);
    }

    /// A solid colour for what a see-through one looks like over the window's own.
    fn solid(c: Color) -> Color {
        let ground = ground();
        Color { r: ground.r + (c.r - ground.r) * c.a, g: ground.g + (c.g - ground.g) * c.a, b: ground.b + (c.b - ground.b) * c.a, a: 1.0 }
    }

    #[test]
    fn every_palette_reads_in_every_look() {
        use crate::prefs::{BUTTONS, PALETTES};
        let f = |c: spotidwid_core::color::Rgb| [c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0];
        // Palettes that come with the app, and what someone might make: all black, all white, a dark blue.
        let made = [[0x000000; 4], [0xffffff; 4], [0x0a1a5c; 4]].map(|c| c.map(|v: u32| spotidwid_core::color::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)));
        for (colours, light) in PALETTES.iter().map(|p| p.colours).chain(made).flat_map(|c| [(c, false), (c, true)]) {
            for look in Look::ALL {
                set_light(light);
                set_look(look);
                set_accent(Source { accent: Some(f(colours[BUTTONS])), others: Some([f(colours[1]), f(colours[2])]) });
                let panels = [solid(surface()), solid(surface_strong())];
                let named = format!("{colours:?} in {look:?}, light {light}");
                // The accent and the colours lines run through draw on the panels (3:1).
                let key = key(f(colours[0]));
                for c in [accent(), key].into_iter().chain(ramp(key)) {
                    assert!(panels.iter().all(|p| contrast(c, *p) >= 3.0), "{named}: {c:?} on a panel");
                }
                // Icons on the accent (3:1), and text on a button of it (4.5:1).
                assert!(contrast(on(key), key) >= 3.0 && contrast(on(accent()), accent()) >= 3.0, "{named}: an icon");
                let (fill, ink) = filled(accent());
                assert!(contrast(ink, fill) >= 4.5, "{named}: text on a button, {}", contrast(ink, fill));
                if look == Look::Material {
                    let t = tones();
                    for (ink, under) in [(t.on_primary, t.primary), (t.on_container, t.container), (t.on_tertiary, t.tertiary), (text(), t.secondary), (text(), t.high)] {
                        assert!(contrast(ink, under) >= 4.5, "{named}: {ink:?} on {under:?}");
                    }
                }
            }
        }
        set_light(false);
        set_look(Look::Glass);
        set_accent(Source::default());
    }

    #[test]
    fn text_on_a_colour_reads_whatever_the_colour() {
        // Every hue at every lightness: nothing falls between white and ink.
        for h in 0..36 {
            for l in 1..20 {
                let c = hsl(h as f32 / 36.0, 0.8, l as f32 / 20.0);
                assert!(contrast(on(c), c) >= 3.0, "{c:?}");
                let (fill, text) = filled(c);
                assert!(contrast(text, fill) >= 4.5, "{c:?}: {}", contrast(text, fill));
                // The fill is the colour asked for, or a little deeper.
                assert!(contrast(fill, c) < 1.4, "{c:?} became {fill:?}");
            }
        }
        // The house rose keeps its white text.
        assert_eq!(filled(ROSE).1, Color::WHITE);
        assert_eq!(on(ROSE), Color::WHITE);
    }

    #[test]
    fn a_bright_colour_is_calmed_behind_the_window() {
        // Dark and middling colours are as they are.
        for c in [[0.1, 0.1, 0.12], [0.9, 0.1, 0.2], [0.2, 0.4, 0.9]] {
            assert_eq!(calmed(c), c);
        }
        // Bright ones are deeper, in the same hue, and no brighter than allowed.
        for c in [[1.0, 0.85, 0.2], [1.0, 1.0, 1.0], [0.6, 1.0, 0.7]] {
            let d = calmed(c);
            assert!((luminance(Color::from_rgb(d[0], d[1], d[2])) - BEHIND).abs() < 0.01, "{c:?}");
            let most = |v: [f32; 3]| (0..3).max_by(|a, b| v[*a].total_cmp(&v[*b])).unwrap();
            assert_eq!(most(c), most(d));
        }
    }

    #[test]
    fn secondary_text_reads_on_every_panel() {
        // The lightest a panel gets: over the backdrop at its brightest, with
        // a row's highlight on top. The backdrop draws its colours deeper
        // than they are given: this is the brightest it was measured at, with
        // the brightest palette (Citrus) calmed as `calmed` does.
        let behind = Color::from_rgb8(120, 100, 28);
        // On a light window the backdrop is never darker than about this.
        let pale = Color::from_rgb(0.95, 0.68, 0.7);
        for (look, light) in Look::ALL.into_iter().flat_map(|look| [(look, false), (look, true)]) {
            set_light(light);
            set_look(look);
            set_accent(Source::default());
            let panel = over(over(by_light(behind, pale), surface()), active());
            assert!(contrast(over(panel, dim()), panel) >= 4.5, "{look:?}, light {light}: {}", contrast(over(panel, dim()), panel));
            assert!(contrast(over(panel, faint()), panel) >= 3.0, "{look:?}, light {light}: {}", contrast(over(panel, faint()), panel));
            assert!(contrast(text(), panel) >= 6.0, "{look:?}: {}", contrast(text(), panel));
        }
        set_light(false);
        // The type is no smaller than 12 px anywhere it is set from the scale.
        const { assert!(T_CAPTION >= 12.0 && T_SMALL > T_CAPTION && T_BODY > T_SMALL && T_LABEL > T_BODY && T_HEADING > T_LABEL && T_TITLE > T_HEADING) };
    }

    #[test]
    fn without_a_palette_everything_is_one_colour() {
        set_accent(Source { accent: Some([0.2, 0.5, 0.9]), others: None });
        let key = rgb([0.2, 0.5, 0.9]);
        assert_eq!(ramp(key), [key; 3]);
        assert_eq!(along(ramp(key), 0.7), key);
        set_accent(Source { accent: Some([0.2, 0.5, 0.9]), others: Some([[0.9, 0.2, 0.2], [0.1, 0.8, 0.3]]) });
        let line = ramp(key);
        for (t, c) in [(0.0, line[0]), (0.5, line[1]), (1.0, line[2])] {
            assert!(contrast(along(line, t), c) < 1.001, "{t}");
        }
        set_accent(Source::default());
    }

    #[test]
    fn a_material_scheme_keeps_the_hue_and_stays_readable() {
        for source in [Color::from_rgb(0.9, 0.2, 0.3), Color::from_rgb(0.2, 0.5, 0.9), Color::from_rgb(0.85, 0.8, 0.1), Color::from_rgb(0.5, 0.5, 0.5)] {
            let t = Tones::from(source, None);
            // Text on each pair is at least four and a half times lighter or darker (WCAG AA).
            let ratio = |a: Color, b: Color| {
                let y = |c: Color| ((lightness(c) + 16.0) / 116.0).powi(3) + 0.05;
                (y(a) / y(b)).max(y(b) / y(a))
            };
            assert!(ratio(t.on_primary, t.primary) > 4.5 && ratio(t.on_container, t.container) > 4.5, "{source:?}");
            assert!(ratio(text(), t.high) > 4.5 && ratio(text(), t.secondary) > 4.5, "{source:?}");
            // Surfaces step up in lightness.
            let steps = [t.surface, t.low, t.mid, t.high].map(lightness);
            assert!(steps.windows(2).all(|w| w[0] < w[1]), "{steps:?}");
            if hue_of(source).1 > 0.1 {
                let d = (hue_of(t.primary).0 - hue_of(source).0).abs();
                assert!(d.min(1.0 - d) < 0.02, "hue kept: {source:?}");
            }
        }
    }
}
