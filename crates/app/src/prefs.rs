//! Interface preferences of the native app, kept inside settings.json under
//! `ui.native` (the core keeps `ui` as free-form JSON for the interface).
use crate::app::shown::LibLook;
use crate::logo::Logo;
use serde::{Deserialize, Serialize};
use spotidwid_core::color::Rgb;
use std::collections::HashMap;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Performance {
    /// No glass blur, no hue drift, and no visualiser but one you open: lowest CPU and GPU.
    Low,
    #[default]
    Balanced,
    /// A smoother drift, and as many pictures in the background as in front.
    Rich,
}

impl Performance {
    pub const ALL: [Performance; 3] = [Performance::Low, Performance::Balanced, Performance::Rich];

    pub fn label(self) -> &'static str {
        match self {
            Performance::Low => "Low",
            Performance::Balanced => "Balanced",
            Performance::Rich => "Rich",
        }
    }
    /// Whether floating surfaces blur what is under them.
    pub fn blur(self) -> bool {
        self != Performance::Low
    }
    /// Whether the window itself moves with the music: the visualiser in the
    /// player bar, the pulse behind it, the small spectrum.
    pub fn visuals(self) -> bool {
        self != Performance::Low
    }
    /// How often the gradient moves on when nothing else brings pictures
    /// (None: it stands still).
    pub fn drift(self) -> Option<Duration> {
        match self {
            Performance::Low => None,
            Performance::Balanced => Some(Duration::from_millis(250)),
            Performance::Rich => Some(Duration::from_millis(50)),
        }
    }
}

/// How many pictures a second what moves with the music gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FrameRate {
    /// 60, but 30 while another window is in front, at the Low performance
    /// setting, or where the computer doesn't manage more.
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "30")]
    Thirty,
    #[serde(rename = "60")]
    Sixty,
    #[serde(rename = "120")]
    OneTwenty,
    /// As many as the screen shows.
    #[serde(rename = "screen")]
    Screen,
}

impl FrameRate {
    pub const ALL: [FrameRate; 5] = [FrameRate::Auto, FrameRate::Thirty, FrameRate::Sixty, FrameRate::OneTwenty, FrameRate::Screen];

    pub fn label(self) -> &'static str {
        match self {
            FrameRate::Auto => "Auto",
            FrameRate::Thirty => "30",
            FrameRate::Sixty => "60",
            FrameRate::OneTwenty => "120",
            FrameRate::Screen => "Screen",
        }
    }

    /// Pictures a second, or `None` for as many as the screen shows.
    /// `front`: the window is the one in use.
    pub fn pictures(self, performance: Performance, front: bool) -> Option<f32> {
        match self {
            FrameRate::Auto => Some(match performance {
                Performance::Low => 30.0,
                Performance::Balanced if !front => 30.0,
                _ => 60.0,
            }),
            FrameRate::Thirty => Some(30.0),
            FrameRate::Sixty => Some(60.0),
            FrameRate::OneTwenty => Some(120.0),
            FrameRate::Screen => None,
        }
    }
}

/// What the interface is made of. All of them share one layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    /// Liquid Glass: floating pieces are lenses that bend what is under them.
    #[default]
    Glass,
    /// Windows' own frosted material: an even blur, a tint and a fine grain.
    Acrylic,
    /// Google's current design: tonal surfaces in the cover's colour, big round shapes.
    Material,
    /// Flat panels and hairlines, nothing blurred.
    Clean,
}

impl Look {
    pub const ALL: [Look; 4] = [Look::Glass, Look::Acrylic, Look::Material, Look::Clean];
    pub fn label(self) -> &'static str {
        match self {
            Look::Glass => "Liquid Glass",
            Look::Acrylic => "Acrylic",
            Look::Material => "Material",
            Look::Clean => "Clean",
        }
    }
    /// Floating surfaces show what is under them, so lists run on below the player bar.
    pub fn floats(self) -> bool {
        matches!(self, Look::Glass | Look::Acrylic)
    }
}

/// Whether the windows are light or dark. Every theme has both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Shade {
    #[default]
    Dark,
    Light,
    /// As the system is, also when that changes.
    System,
}

impl Shade {
    pub const ALL: [Shade; 3] = [Shade::Dark, Shade::Light, Shade::System];
    pub fn label(self) -> &'static str {
        match self {
            Shade::Dark => "Dark",
            Shade::Light => "Light",
            Shade::System => "Match system",
        }
    }
}

/// How the whole app is drawn and moves, whichever theme it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Design {
    /// Quiet colours, few lines, and movement without a bounce.
    #[default]
    New,
    /// As it was up to 0.7.
    Classic,
}

impl Design {
    pub const ALL: [Design; 2] = [Design::New, Design::Classic];
    pub fn label(self) -> &'static str {
        match self {
            Design::New => "New",
            Design::Classic => "Classic",
        }
    }
}

/// Which buttons close, minimise and enlarge the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum WindowButtons {
    /// Those of the computer it runs on.
    #[default]
    Auto,
    /// Three round ones on the left.
    Mac,
    /// Three flat ones on the right.
    Windows,
}

impl WindowButtons {
    pub const ALL: [WindowButtons; 3] = [WindowButtons::Auto, WindowButtons::Mac, WindowButtons::Windows];
    pub fn label(self) -> &'static str {
        match self {
            WindowButtons::Auto => "Automatic",
            WindowButtons::Mac => "Mac",
            WindowButtons::Windows => "Windows",
        }
    }
    /// Whether they are a Mac's.
    pub fn mac(self) -> bool {
        match self {
            WindowButtons::Auto => cfg!(target_os = "macos"),
            WindowButtons::Mac => true,
            WindowButtons::Windows => false,
        }
    }
}

/// How the backdrop of the window moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Background {
    /// Soft fields of colour that drift round each other.
    #[default]
    Flow,
    /// Curtains of light hanging from the top.
    Aurora,
    /// One glow rising from under the player.
    Spotlight,
    /// A single quiet colour.
    Solid,
}

impl Background {
    pub const ALL: [Background; 4] = [Background::Flow, Background::Aurora, Background::Spotlight, Background::Solid];
    pub fn label(self) -> &'static str {
        match self {
            Background::Flow => "Flow",
            Background::Aurora => "Aurora",
            Background::Spotlight => "Spotlight",
            Background::Solid => "Solid",
        }
    }
}

/// The typeface of the interface (the Winamp player has its own).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Typeface {
    /// The computer's own.
    #[default]
    System,
    /// Google Sans, which goes with the Material look.
    Google,
    /// The same with round ends.
    Rounded,
    /// Pixels, as on an old console.
    Pixel,
}

impl Typeface {
    pub const ALL: [Typeface; 4] = [Typeface::System, Typeface::Google, Typeface::Rounded, Typeface::Pixel];
    pub fn label(self) -> &'static str {
        match self {
            Typeface::System => "System",
            Typeface::Google => "Google Sans",
            Typeface::Rounded => "Rounded",
            Typeface::Pixel => "Pixel",
        }
    }
}

/// A font of your own for the interface, in place of the typeface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OwnFont {
    /// One installed on the computer: its family name.
    Installed(String),
    /// A file brought in to the app's `fonts` folder: its file name.
    Imported(String),
}

impl OwnFont {
    /// What to call it in Settings.
    pub fn name(&self) -> &str {
        match self {
            OwnFont::Installed(family) => family,
            OwnFont::Imported(file) => file.rsplit_once('.').map_or(file.as_str(), |(name, _)| name),
        }
    }
}

/// How heavy the interface's text is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TextWeight {
    Light,
    #[default]
    Regular,
    Strong,
}

impl TextWeight {
    pub const ALL: [TextWeight; 3] = [TextWeight::Light, TextWeight::Regular, TextWeight::Strong];
    pub fn label(self) -> &'static str {
        match self {
            TextWeight::Light => "Light",
            TextWeight::Regular => "Regular",
            TextWeight::Strong => "Strong",
        }
    }
    /// How many steps of a hundred lighter or heavier than regular.
    pub fn shift(self) -> i32 {
        match self {
            TextWeight::Light => -1,
            TextWeight::Regular => 0,
            TextWeight::Strong => 1,
        }
    }
}

/// How large everything in the window is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum InterfaceSize {
    Small,
    #[default]
    Standard,
    Large,
    Larger,
}

impl InterfaceSize {
    pub const ALL: [InterfaceSize; 4] = [InterfaceSize::Small, InterfaceSize::Standard, InterfaceSize::Large, InterfaceSize::Larger];
    pub fn label(self) -> &'static str {
        match self {
            InterfaceSize::Small => "90%",
            InterfaceSize::Standard => "100%",
            InterfaceSize::Large => "110%",
            InterfaceSize::Larger => "125%",
        }
    }
    /// What the window is scaled by, on top of the display's own scaling.
    pub fn scale(self) -> f32 {
        match self {
            InterfaceSize::Small => 0.9,
            InterfaceSize::Standard => 1.0,
            InterfaceSize::Large => 1.1,
            InterfaceSize::Larger => 1.25,
        }
    }
}

/// How round the corners of panels, cards and buttons are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Corners {
    /// No rounding anywhere.
    Square,
    Tighter,
    #[default]
    Standard,
    Rounder,
}

impl Corners {
    pub const ALL: [Corners; 4] = [Corners::Square, Corners::Tighter, Corners::Standard, Corners::Rounder];
    pub fn label(self) -> &'static str {
        match self {
            Corners::Square => "Square",
            Corners::Tighter => "Tighter",
            Corners::Standard => "Standard",
            Corners::Rounder => "Rounder",
        }
    }
    /// What each look's own corners are multiplied by.
    pub fn scale(self) -> f32 {
        match self {
            Corners::Square => 0.0,
            Corners::Tighter => 0.6,
            Corners::Standard => 1.0,
            Corners::Rounder => 1.35,
        }
    }
}

/// A button on the right of the player bar that can be left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarButton {
    NowPlaying,
    Lyrics,
    Queue,
    Sleep,
    Devices,
    PopOut,
    FullScreen,
}

impl BarButton {
    pub const ALL: [BarButton; 7] = [BarButton::NowPlaying, BarButton::Lyrics, BarButton::Queue, BarButton::Sleep, BarButton::Devices, BarButton::PopOut, BarButton::FullScreen];
    pub fn label(self) -> &'static str {
        match self {
            BarButton::NowPlaying => "Now playing",
            BarButton::Lyrics => "Lyrics",
            BarButton::Queue => "Queue",
            BarButton::Sleep => "Sleep timer",
            BarButton::Devices => "Devices",
            BarButton::PopOut => "Pop-out player",
            BarButton::FullScreen => "Full screen",
        }
    }
}

/// Interface animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Motion {
    /// On, unless the system asks for reduced motion (on Windows, Settings →
    /// Accessibility → Visual effects → Animation effects).
    #[default]
    System,
    /// On, whatever the system says.
    On,
    Off,
}

impl Motion {
    pub const ALL: [Motion; 3] = [Motion::System, Motion::On, Motion::Off];
    pub fn label(self) -> &'static str {
        match self {
            Motion::System => "System",
            Motion::On => "On",
            Motion::Off => "Off",
        }
    }
}

/// Where the gradient and accent colours come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ColorSource {
    /// The cover of the song playing.
    #[default]
    Album,
    /// A colour you choose.
    Custom,
    /// A palette of several colours: `Prefs::palette`.
    Palette,
}

/// The colours of a palette: three for the background, the strongest first,
/// and one for buttons and highlights.
pub type Colours = [Rgb; 4];

/// Which of a palette's colours is the one for buttons and highlights.
pub const BUTTONS: usize = 3;

/// A palette that comes with the app.
#[derive(Debug)]
pub struct Swatch {
    /// How it is saved.
    pub key: &'static str,
    pub name: &'static str,
    pub colours: Colours,
}

const fn swatch(key: &'static str, name: &'static str, c: [u32; 4]) -> Swatch {
    const fn rgb(v: u32) -> Rgb {
        Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }
    Swatch { key, name, colours: [rgb(c[0]), rgb(c[1]), rgb(c[2]), rgb(c[3])] }
}

/// Each a mood of its own, told apart at a glance. The colour for buttons
/// reads on dark panels and under text (see the tests).
pub const PALETTES: [Swatch; 10] = [
    swatch("ember", "Ember", [0xf2542d, 0x9e1b32, 0xf5a65b, 0xff7a4d]),
    swatch("tide", "Tide", [0x1380c4, 0x1b2f7a, 0x2ec4b6, 0x4cc2ff]),
    swatch("moss", "Moss", [0x3d8b5a, 0x16482c, 0xc2a85a, 0x7ed39a]),
    swatch("orchid", "Orchid", [0x9a4df0, 0x43208f, 0xe0559f, 0xc79bff]),
    swatch("dusk", "Dusk", [0xef6f5e, 0x6a2fc4, 0x2345a8, 0xff9a8b]),
    swatch("citrus", "Citrus", [0xe9b10c, 0xe5681a, 0x7fb41c, 0xf7c948]),
    swatch("blossom", "Blossom", [0xe8748a, 0xe9b89a, 0x8f5a86, 0xffa8b8]),
    swatch("velvet", "Velvet", [0x8c1c2c, 0x4a0f4f, 0xb5491c, 0xf0546c]),
    swatch("neon", "Neon", [0x16c5dc, 0xc93be0, 0xe8c020, 0x5ee6f5]),
    swatch("graphite", "Graphite", [0x6c7480, 0x343b46, 0x9aa3ad, 0xe4e7eb]),
];

/// A palette of your own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Palette {
    /// Tells it from the others, whatever it is called.
    pub id: u32,
    pub name: String,
    /// As #rrggbb, in the order of `Colours`.
    pub colours: [String; 4],
}

impl Palette {
    /// Its colours (the house rose where one doesn't parse).
    pub fn colours(&self) -> Colours {
        [0, 1, 2, 3].map(|i| Rgb::parse(&self.colours[i]).unwrap_or(Rgb::ROSE))
    }
    /// How it is saved as the chosen one.
    pub fn key(&self) -> String {
        format!("own-{}", self.id)
    }
}

/// The most palettes of your own that are kept, and the longest a name gets.
pub const PALETTES_MOST: usize = 24;
pub const PALETTE_NAME: usize = 24;

/// How many colours the background gradient uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum GradientColors {
    #[default]
    Auto,
    One,
    Two,
    Three,
}

impl GradientColors {
    pub const ALL: [GradientColors; 4] = [GradientColors::Auto, GradientColors::One, GradientColors::Two, GradientColors::Three];
    pub fn label(self) -> &'static str {
        match self {
            GradientColors::Auto => "Auto",
            GradientColors::One => "1",
            GradientColors::Two => "2",
            GradientColors::Three => "3",
        }
    }
    pub fn blend(self) -> spotidwid_core::color::Blend {
        use spotidwid_core::color::Blend;
        match self {
            GradientColors::Auto => Blend::Auto,
            GradientColors::One => Blend::One,
            GradientColors::Two => Blend::Two,
            GradientColors::Three => Blend::Three,
        }
    }
}

/// Presets for the custom colour: the house rose first.
pub const SWATCHES: [&str; 10] = ["#fa2d48", "#ff6b4a", "#f5a524", "#84cc16", "#1ed760", "#14b8a6", "#38bdf8", "#6366f1", "#a855f7", "#ec4899"];

/// How strongly the visualisers take the music.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Reaction {
    /// A little behind the music, so nothing twitches.
    Calm,
    #[default]
    Normal,
    /// Leans into every rise.
    Lively,
    /// As lively as the slider says.
    Custom,
}

/// How lively the visualisers are: 0 calm, 1 normal, 2 lively, up to `MOST`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Liveliness(pub f32);

impl Liveliness {
    pub const CALM: Liveliness = Liveliness(0.0);
    pub const NORMAL: Liveliness = Liveliness(1.0);
    pub const MOST: f32 = 4.0;

    /// The value here, given those at calm, normal and lively. Past lively it
    /// goes on the same way.
    pub fn between(self, calm: f32, normal: f32, lively: f32) -> f32 {
        if self.0 < 1.0 { calm + (normal - calm) * self.0 } else { normal + (lively - normal) * (self.0 - 1.0) }
    }
}

impl Reaction {
    pub const ALL: [Reaction; 4] = [Reaction::Calm, Reaction::Normal, Reaction::Lively, Reaction::Custom];
    pub fn label(self) -> &'static str {
        match self {
            Reaction::Calm => "Calm",
            Reaction::Normal => "Normal",
            Reaction::Lively => "Lively",
            Reaction::Custom => "Custom",
        }
    }
}

/// Where the liquid visualiser goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Visualiser {
    Off,
    /// Rising behind the player bar, seen through its glass.
    #[default]
    Behind,
    /// A see-through surface drawn over the player bar.
    Front,
    Both,
}

impl Visualiser {
    pub const ALL: [Visualiser; 4] = [Visualiser::Off, Visualiser::Behind, Visualiser::Front, Visualiser::Both];
    pub fn label(self) -> &'static str {
        match self {
            Visualiser::Off => "Off",
            Visualiser::Behind => "Behind",
            Visualiser::Front => "In front",
            Visualiser::Both => "Both",
        }
    }
    pub fn on(self) -> bool {
        self != Visualiser::Off
    }
    pub fn behind(self) -> bool {
        matches!(self, Visualiser::Behind | Visualiser::Both)
    }
    pub fn front(self) -> bool {
        matches!(self, Visualiser::Front | Visualiser::Both)
    }
}

/// How the visualiser along the player bar is drawn, behind it and in front.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum VisualiserStyle {
    /// A liquid in three sheets, light along its surface.
    #[default]
    Liquid,
    /// Rounded bars with bright tips and a glow.
    Bars,
    /// A glowing analyser line.
    Spectrum,
    /// Square bars, side by side.
    Flat,
    /// Stacked blocks, like the lights of a meter.
    Blocks,
    /// A tube of light round the middle that swells both ways.
    Ribbon,
    /// One fine line, and no glow.
    Thread,
    /// Soft hills one behind the other.
    Hills,
    /// A row of small dots that swell.
    Pearls,
    /// Thin strokes round the middle.
    Slim,
}

impl VisualiserStyle {
    pub const ALL: [VisualiserStyle; 10] =
        [VisualiserStyle::Liquid, VisualiserStyle::Bars, VisualiserStyle::Flat, VisualiserStyle::Blocks, VisualiserStyle::Spectrum, VisualiserStyle::Ribbon, VisualiserStyle::Thread, VisualiserStyle::Hills, VisualiserStyle::Pearls, VisualiserStyle::Slim];
    pub fn label(self) -> &'static str {
        match self {
            VisualiserStyle::Liquid => "Liquid",
            VisualiserStyle::Bars => "Round bars",
            VisualiserStyle::Spectrum => "Line",
            VisualiserStyle::Flat => "Flat bars",
            VisualiserStyle::Blocks => "Blocks",
            VisualiserStyle::Ribbon => "Ribbon",
            VisualiserStyle::Thread => "Thread",
            VisualiserStyle::Hills => "Hills",
            VisualiserStyle::Pearls => "Pearls",
            VisualiserStyle::Slim => "Slim",
        }
    }
}

/// Where the bass sits in the visualiser along the player bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BassAt {
    /// In the middle, the spectrum mirrored out to both ends.
    #[default]
    Middle,
    /// On the left, running to the treble on the right.
    Left,
}

impl BassAt {
    pub const ALL: [BassAt; 2] = [BassAt::Middle, BassAt::Left];
    pub fn label(self) -> &'static str {
        match self {
            BassAt::Middle => "Middle",
            BassAt::Left => "Left",
        }
    }
}

/// Older settings saved some choices as a switch: `on` and `off` are what those meant.
fn once_a_switch<'de, D: serde::Deserializer<'de>, T: Deserialize<'de> + Default>(d: D, on: T, off: T) -> Result<T, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved<T> {
        Switch(bool),
        Choice(T),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Saved::deserialize(d)? {
        Saved::Switch(true) => on,
        Saved::Switch(false) => off,
        Saved::Choice(v) => v,
        Saved::Other(_) => T::default(),
    })
}

/// On meant behind the bar.
fn visualiser_compat<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Visualiser, D::Error> {
    once_a_switch(d, Visualiser::Behind, Visualiser::Off)
}

/// On meant "unless the system asks for reduced motion".
fn motion_compat<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Motion, D::Error> {
    once_a_switch(d, Motion::System, Motion::Off)
}

/// How the seek bar in the player looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SeekStyle {
    /// Bars centred on the line.
    #[default]
    Wave,
    /// Bars rising from the bottom, SoundCloud style.
    Peaks,
    /// A row of dots sized by loudness.
    Dots,
    /// Square blocks stacked by loudness.
    Blocks,
    /// A wave that runs along the part played, as in Android's player.
    Wavy,
    /// No waveform: a plain line.
    Line,
}

impl SeekStyle {
    pub const ALL: [SeekStyle; 6] = [SeekStyle::Wave, SeekStyle::Peaks, SeekStyle::Dots, SeekStyle::Blocks, SeekStyle::Wavy, SeekStyle::Line];
    pub fn label(self) -> &'static str {
        match self {
            SeekStyle::Wave => "Waveform",
            SeekStyle::Peaks => "Peaks",
            SeekStyle::Dots => "Dots",
            SeekStyle::Blocks => "Blocks",
            SeekStyle::Wavy => "Wavy",
            SeekStyle::Line => "Line",
        }
    }
    /// The seek bar's height; the styles made from the waveform need one `measured`.
    pub fn height(self, measured: bool) -> f32 {
        match self {
            SeekStyle::Line => 12.0,
            SeekStyle::Wavy => 18.0,
            _ => if measured { 18.0 } else { 12.0 },
        }
    }
    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|s| *s == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

/// How the spectrum visualisers of the Now Playing panel and the full-screen
/// view draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum VizStyle {
    /// Rounded bars with bright tips and a glow.
    Bars,
    /// The same standing on a floor that shows them again.
    Mirror,
    /// Bars of light: a bright column for every pitch, with a soft beam round it.
    Glow,
    /// The lights of a meter: columns of blocks, the highest staying lit a while.
    Dots,
    /// A liquid in three sheets, light along its surface.
    #[default]
    Wave,
    /// Bars round a ring, the bass at the top.
    Radial,
    /// Square bars, side by side, each under the line of its peak.
    Flat,
    /// The bars' outline as one stepped line of light.
    Steps,
    /// Thin lines that grow both ways from the middle, a bead at each end.
    Needles,
    /// Bursts of sparks, set off by the beats.
    Fireworks,
    /// Rings that run towards you out of the middle.
    Tunnel,
    /// A calm field of glowing dots.
    Particles,
    /// A record that turns, bars round its edge.
    Record,
    /// One fine line, and no glow.
    Thread,
    /// Soft hills one behind the other.
    Hills,
    /// A row of small dots that swell.
    Pearls,
    /// Thin strokes round the middle.
    Slim,
}

impl VizStyle {
    pub const ALL: [VizStyle; 17] =
        [VizStyle::Bars, VizStyle::Flat, VizStyle::Mirror, VizStyle::Glow, VizStyle::Dots, VizStyle::Steps, VizStyle::Needles, VizStyle::Wave, VizStyle::Radial, VizStyle::Fireworks, VizStyle::Tunnel, VizStyle::Particles, VizStyle::Record, VizStyle::Thread, VizStyle::Hills, VizStyle::Pearls, VizStyle::Slim];
    pub fn label(self) -> &'static str {
        match self {
            VizStyle::Bars => "Round bars",
            VizStyle::Flat => "Flat bars",
            VizStyle::Steps => "Steps",
            VizStyle::Needles => "Needles",
            VizStyle::Mirror => "Mirrored",
            VizStyle::Glow => "Glow",
            VizStyle::Dots => "Blocks",
            VizStyle::Wave => "Wave",
            VizStyle::Radial => "Radial",
            VizStyle::Fireworks => "Fireworks",
            VizStyle::Tunnel => "Tunnel",
            VizStyle::Particles => "Particles",
            VizStyle::Record => "Record",
            VizStyle::Thread => "Thread",
            VizStyle::Hills => "Hills",
            VizStyle::Pearls => "Pearls",
            VizStyle::Slim => "Slim",
        }
    }
}

/// A choice this version doesn't know (saved by a newer one) falls back to
/// the default rather than resetting every setting.
pub fn known_or_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved<T> {
        Known(T),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Saved::deserialize(d)? {
        Saved::Known(value) => value,
        Saved::Other(_) => T::default(),
    })
}

/// How the big cover (Now Playing panel, full-screen view) stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CoverStyle {
    /// Square on, as printed.
    #[default]
    Flat,
    /// Turned to the side in 3-D over a glossy reflection, like an old iPod.
    Tilted,
}

impl CoverStyle {
    pub const ALL: [CoverStyle; 2] = [CoverStyle::Flat, CoverStyle::Tilted];
    pub fn label(self) -> &'static str {
        match self {
            CoverStyle::Flat => "Flat",
            CoverStyle::Tilted => "Tilted",
        }
    }
}

/// How the big cover changes to the next song's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CoverChange {
    /// The old cover sinks away as the new one fades in over it, like automix.
    #[default]
    Fade,
    /// Covers glide along a curve, the neighbours turning at the sides.
    Carousel,
    /// The old cover is swiped off sideways and the new one follows it in.
    Swipe,
    /// The covers are faces of a cube that turns to the next one.
    Cube,
}

impl CoverChange {
    pub const ALL: [CoverChange; 4] = [CoverChange::Fade, CoverChange::Carousel, CoverChange::Swipe, CoverChange::Cube];
    pub fn label(self) -> &'static str {
        match self {
            CoverChange::Fade => "Fade",
            CoverChange::Carousel => "Carousel",
            CoverChange::Swipe => "Swipe",
            CoverChange::Cube => "Cube",
        }
    }
}

/// How the lyrics move on to the next line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LyricsMotion {
    /// They glide up, and the next line swells and glows for a moment as it starts.
    #[default]
    Pulse,
    /// They glide up, the lines further away trailing a little.
    Glide,
    /// Nothing moves: they cross-fade to their new places.
    Fade,
    /// The lines hop up one after the other, a little too far, and settle.
    Bounce,
    /// One line at a time, large, with the next one waiting below it.
    Stage,
    /// They change places from side to side: the old ones leave to the left.
    Slide,
    /// The line being sung grows, and stays large while it's sung.
    Grow,
    /// The light runs along the next line as it starts.
    Sweep,
    /// The lines get smaller and fainter the further away they are.
    Depth,
}

impl std::fmt::Display for LyricsMotion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

impl LyricsMotion {
    pub const ALL: [LyricsMotion; 9] = [
        LyricsMotion::Pulse,
        LyricsMotion::Glide,
        LyricsMotion::Fade,
        LyricsMotion::Slide,
        LyricsMotion::Bounce,
        LyricsMotion::Grow,
        LyricsMotion::Sweep,
        LyricsMotion::Depth,
        LyricsMotion::Stage,
    ];
    pub fn label(self) -> &'static str {
        match self {
            LyricsMotion::Pulse => "Pulse",
            LyricsMotion::Glide => "Glide",
            LyricsMotion::Fade => "Fade",
            LyricsMotion::Bounce => "Bounce",
            LyricsMotion::Stage => "Stage",
            LyricsMotion::Slide => "Slide",
            LyricsMotion::Grow => "Grow",
            LyricsMotion::Sweep => "Sweep",
            LyricsMotion::Depth => "Depth",
        }
    }
}

/// How large the lyrics are, against their usual size in each place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LyricsSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl LyricsSize {
    pub const ALL: [LyricsSize; 3] = [LyricsSize::Small, LyricsSize::Medium, LyricsSize::Large];
    pub fn label(self) -> &'static str {
        match self {
            LyricsSize::Small => "Small",
            LyricsSize::Medium => "Medium",
            LyricsSize::Large => "Large",
        }
    }
    /// The text size where medium lyrics are `medium` px, in whole pixels.
    pub fn of(self, medium: f32) -> f32 {
        let scale = match self {
            LyricsSize::Small => 0.8,
            LyricsSize::Medium => 1.0,
            LyricsSize::Large => 1.25,
        };
        (medium * scale).round()
    }
}

/// Which way the lyrics line up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LyricsAlign {
    #[default]
    Left,
    Centre,
}

impl LyricsAlign {
    pub const ALL: [LyricsAlign; 2] = [LyricsAlign::Left, LyricsAlign::Centre];
    pub fn label(self) -> &'static str {
        match self {
            LyricsAlign::Left => "Left",
            LyricsAlign::Centre => "Centre",
        }
    }
}

/// Everything a theme sets: the shapes, what moves with the music, and how
/// each of them looks. What it leaves alone: your colours, sound, fonts of your
/// own, sizes, motion and performance. `Prefs` says what each one is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Styles {
    #[serde(deserialize_with = "known_or_default")]
    pub look: Look,
    #[serde(deserialize_with = "known_or_default")]
    pub typeface: Typeface,
    #[serde(deserialize_with = "known_or_default")]
    pub background: Background,
    #[serde(deserialize_with = "visualiser_compat")]
    pub visualiser: Visualiser,
    #[serde(deserialize_with = "known_or_default")]
    pub visualiser_style: VisualiserStyle,
    #[serde(deserialize_with = "known_or_default")]
    pub seek_style: SeekStyle,
    #[serde(deserialize_with = "known_or_default")]
    pub viz_style: VizStyle,
    #[serde(deserialize_with = "known_or_default")]
    pub cover_style: CoverStyle,
    #[serde(deserialize_with = "known_or_default")]
    pub lyrics_motion: LyricsMotion,
    #[serde(deserialize_with = "known_or_default")]
    pub corners: Corners,
    pub blur: f32,
    pub panel_opacity: f32,
    pub panel_tint: f32,
    pub flow_speed: f32,
    pub color_strength: f32,
    #[serde(deserialize_with = "known_or_default")]
    pub visualiser_bass: BassAt,
    pub pulse: bool,
    pub pulse_strength: f32,
    pub viz_soft: bool,
    pub viz_custom: bool,
    pub viz_blur: f32,
    pub viz_seen: f32,
    pub viz_light: f32,
    #[serde(deserialize_with = "known_or_default")]
    pub viz_reaction: Reaction,
    /// How lively they are with `Reaction::Custom` (see `Liveliness`).
    pub viz_lively: f32,
    pub viz_sensitivity: f32,
    pub viz_beat: bool,
    pub viz_light_high: bool,
    pub viz_light_bass: bool,
    pub viz_light_up: f32,
    pub viz_colours: bool,
    pub viz_wild: bool,
    pub wild_sensitivity: f32,
    pub wild_colours: f32,
    #[serde(deserialize_with = "known_or_default")]
    pub cover_change: CoverChange,
    #[serde(deserialize_with = "known_or_default")]
    pub lyrics_align: LyricsAlign,
    pub lyrics_blur: bool,
}

/// What a new user starts with, and what a theme leaves unsaid.
const USUAL: Styles = Styles {
    look: Look::Glass,
    typeface: Typeface::System,
    background: Background::Flow,
    visualiser: Visualiser::Behind,
    visualiser_style: VisualiserStyle::Liquid,
    seek_style: SeekStyle::Wave,
    viz_style: VizStyle::Wave,
    cover_style: CoverStyle::Flat,
    lyrics_motion: LyricsMotion::Pulse,
    corners: Corners::Standard,
    blur: 0.5,
    panel_opacity: 0.5,
    panel_tint: 0.25,
    flow_speed: 1.0,
    color_strength: 0.85,
    visualiser_bass: BassAt::Middle,
    pulse: true,
    pulse_strength: 1.0,
    viz_soft: true,
    viz_custom: false,
    viz_blur: 0.3,
    viz_seen: 1.0,
    viz_light: 1.0,
    viz_reaction: Reaction::Normal,
    viz_lively: 1.5,
    viz_sensitivity: 1.0,
    viz_beat: true,
    viz_light_high: false,
    viz_light_bass: false,
    viz_light_up: 1.0,
    viz_colours: true,
    viz_wild: false,
    wild_sensitivity: 1.0,
    wild_colours: 1.0,
    cover_change: CoverChange::Fade,
    lyrics_align: LyricsAlign::Left,
    lyrics_blur: true,
};

impl Default for Styles {
    fn default() -> Self {
        USUAL
    }
}

/// Styles that go together, picked with one click in Settings.
#[derive(Debug)]
pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    pub styles: Styles,
}

/// Each is one idea carried through: how it looks, and how its visualisers,
/// its lyrics and its covers move. New ones go at the end.
pub const PRESETS: [Preset; 20] = [
    Preset { name: "Liquid Glass", note: "Lenses that bend light", styles: USUAL },
    // Level and exact, like a window of the system itself: flat bars that keep time without jumping.
    Preset {
        name: "Acrylic",
        note: "Windows' frost and grain",
        styles: Styles {
            look: Look::Acrylic,
            visualiser_style: VisualiserStyle::Flat,
            seek_style: SeekStyle::Line,
            viz_style: VizStyle::Flat,
            lyrics_motion: LyricsMotion::Slide,
            panel_opacity: 0.6,
            flow_speed: 0.6,
            color_strength: 0.75,
            pulse_strength: 0.5,
            viz_custom: true,
            viz_blur: 0.2,
            viz_seen: 0.9,
            viz_reaction: Reaction::Custom,
            viz_lively: 0.7,
            cover_change: CoverChange::Swipe,
            ..USUAL
        },
    },
    // Big round shapes with a spring in them: what moves overshoots a little and settles.
    Preset {
        name: "Material",
        note: "Round, in the cover's hue",
        styles: Styles {
            look: Look::Material,
            typeface: Typeface::Google,
            background: Background::Solid,
            visualiser_style: VisualiserStyle::Bars,
            seek_style: SeekStyle::Wavy,
            viz_style: VizStyle::Bars,
            lyrics_motion: LyricsMotion::Bounce,
            panel_opacity: 0.7,
            pulse_strength: 0.6,
            viz_custom: true,
            viz_blur: 0.15,
            viz_reaction: Reaction::Custom,
            viz_lively: 1.3,
            cover_change: CoverChange::Carousel,
            ..USUAL
        },
    },
    // One thin line does all the talking.
    Preset {
        name: "Clean",
        note: "Flat and quiet",
        styles: Styles {
            look: Look::Clean,
            visualiser_style: VisualiserStyle::Thread,
            viz_style: VizStyle::Slim,
            lyrics_motion: LyricsMotion::Glide,
            flow_speed: 0.5,
            color_strength: 0.55,
            pulse: false,
            viz_custom: true,
            viz_blur: 0.0,
            viz_seen: 0.85,
            viz_light: 0.6,
            viz_reaction: Reaction::Custom,
            viz_lively: 0.4,
            viz_beat: false,
            lyrics_blur: false,
            ..USUAL
        },
    },
    // Slow, wide and bright at the top, where the high notes live.
    Preset {
        name: "Aurora",
        note: "Curtains of light",
        styles: Styles {
            typeface: Typeface::Rounded,
            background: Background::Aurora,
            visualiser_style: VisualiserStyle::Ribbon,
            seek_style: SeekStyle::Dots,
            lyrics_motion: LyricsMotion::Fade,
            corners: Corners::Rounder,
            blur: 0.75,
            panel_opacity: 0.4,
            flow_speed: 0.6,
            color_strength: 1.0,
            pulse_strength: 0.6,
            viz_custom: true,
            viz_blur: 0.55,
            viz_seen: 1.3,
            viz_light: 1.2,
            viz_reaction: Reaction::Custom,
            viz_lively: 0.3,
            viz_light_high: true,
            viz_light_up: 0.8,
            lyrics_align: LyricsAlign::Centre,
            ..USUAL
        },
    },
    // The lights hit with the kick drum, and the words stand alone in the middle.
    Preset {
        name: "Stage",
        note: "A spotlight, a tilted cover",
        styles: Styles {
            look: Look::Acrylic,
            background: Background::Spotlight,
            visualiser_style: VisualiserStyle::Slim,
            seek_style: SeekStyle::Peaks,
            viz_style: VizStyle::Needles,
            cover_style: CoverStyle::Tilted,
            lyrics_motion: LyricsMotion::Stage,
            panel_opacity: 0.75,
            pulse_strength: 1.5,
            viz_custom: true,
            viz_blur: 0.0,
            viz_seen: 1.2,
            viz_light: 1.4,
            viz_reaction: Reaction::Custom,
            viz_lively: 1.7,
            viz_light_bass: true,
            viz_light_up: 1.2,
            viz_wild: true,
            cover_change: CoverChange::Swipe,
            lyrics_align: LyricsAlign::Centre,
            ..USUAL
        },
    },
    // Everything jumps in whole blocks, at once.
    Preset {
        name: "Arcade",
        note: "Pixels and square blocks",
        styles: Styles {
            look: Look::Clean,
            typeface: Typeface::Pixel,
            background: Background::Spotlight,
            visualiser_style: VisualiserStyle::Blocks,
            seek_style: SeekStyle::Blocks,
            viz_style: VizStyle::Dots,
            lyrics_motion: LyricsMotion::Bounce,
            corners: Corners::Square,
            pulse_strength: 1.2,
            viz_soft: false,
            viz_reaction: Reaction::Custom,
            viz_lively: 2.4,
            viz_sensitivity: 1.15,
            viz_light_high: true,
            viz_wild: true,
            cover_change: CoverChange::Cube,
            lyrics_blur: false,
            ..USUAL
        },
    },
    // Right angles and even steps, the bass on the left as on a mixing desk.
    Preset {
        name: "Squares",
        note: "Sharp, as in Windows 10",
        styles: Styles {
            look: Look::Acrylic,
            background: Background::Solid,
            visualiser_style: VisualiserStyle::Flat,
            seek_style: SeekStyle::Peaks,
            viz_style: VizStyle::Flat,
            lyrics_motion: LyricsMotion::Slide,
            corners: Corners::Square,
            blur: 0.15,
            panel_opacity: 0.8,
            panel_tint: 0.1,
            color_strength: 0.5,
            visualiser_bass: BassAt::Left,
            pulse: false,
            viz_custom: true,
            viz_blur: 0.0,
            viz_seen: 0.8,
            viz_light: 0.8,
            viz_beat: false,
            cover_change: CoverChange::Swipe,
            lyrics_blur: false,
            ..USUAL
        },
    },
    // Thin tubes of light on a dark street: bright edges, quick answers.
    Preset {
        name: "Neon",
        note: "Sharp lines that light up",
        styles: Styles {
            background: Background::Spotlight,
            visualiser_style: VisualiserStyle::Spectrum,
            seek_style: SeekStyle::Peaks,
            viz_style: VizStyle::Steps,
            lyrics_motion: LyricsMotion::Sweep,
            corners: Corners::Tighter,
            blur: 0.35,
            panel_opacity: 0.85,
            panel_tint: 0.0,
            color_strength: 0.75,
            pulse_strength: 1.3,
            viz_soft: false,
            viz_light: 1.5,
            viz_reaction: Reaction::Custom,
            viz_lively: 2.2,
            viz_light_high: true,
            viz_light_bass: true,
            viz_light_up: 1.7,
            viz_wild: true,
            wild_colours: 1.6,
            ..USUAL
        },
    },
    // Dim enough for a dark room: one faint thread, and nothing that flashes.
    Preset {
        name: "Midnight",
        note: "Nearly black, for the night",
        styles: Styles {
            look: Look::Clean,
            background: Background::Solid,
            visualiser_style: VisualiserStyle::Thread,
            seek_style: SeekStyle::Line,
            viz_style: VizStyle::Thread,
            lyrics_motion: LyricsMotion::Fade,
            panel_opacity: 0.9,
            panel_tint: 0.0,
            color_strength: 0.15,
            pulse: false,
            viz_custom: true,
            viz_blur: 0.0,
            viz_seen: 0.6,
            viz_light: 0.4,
            viz_reaction: Reaction::Custom,
            viz_lively: 0.15,
            viz_sensitivity: 0.8,
            viz_beat: false,
            ..USUAL
        },
    },
    // Lights behind a frozen window: you see them swell, never their edges.
    Preset {
        name: "Frost",
        note: "Thick, milky glass",
        styles: Styles {
            visualiser_style: VisualiserStyle::Bars,
            seek_style: SeekStyle::Dots,
            viz_style: VizStyle::Glow,
            lyrics_motion: LyricsMotion::Glide,
            blur: 1.0,
            panel_opacity: 0.3,
            panel_tint: 0.4,
            flow_speed: 0.6,
            pulse_strength: 0.6,
            viz_custom: true,
            viz_seen: 1.3,
            viz_reaction: Reaction::Custom,
            viz_lively: 0.6,
            ..USUAL
        },
    },
    // Small round things that hop along with the song.
    Preset {
        name: "Bubbles",
        note: "Round, soft and bouncy",
        styles: Styles {
            typeface: Typeface::Rounded,
            visualiser_style: VisualiserStyle::Pearls,
            seek_style: SeekStyle::Dots,
            viz_style: VizStyle::Radial,
            lyrics_motion: LyricsMotion::Bounce,
            corners: Corners::Rounder,
            blur: 0.6,
            panel_tint: 0.6,
            flow_speed: 1.3,
            pulse_strength: 1.2,
            viz_custom: true,
            viz_blur: 0.0,
            viz_seen: 1.3,
            viz_reaction: Reaction::Custom,
            viz_lively: 1.9,
            cover_change: CoverChange::Carousel,
            lyrics_align: LyricsAlign::Centre,
            ..USUAL
        },
    },
    // Warm and unhurried, like the needles of an old amplifier.
    Preset {
        name: "Vinyl",
        note: "A record that turns",
        styles: Styles {
            look: Look::Acrylic,
            background: Background::Spotlight,
            visualiser_style: VisualiserStyle::Slim,
            seek_style: SeekStyle::Peaks,
            viz_style: VizStyle::Record,
            cover_style: CoverStyle::Tilted,
            lyrics_motion: LyricsMotion::Glide,
            corners: Corners::Tighter,
            panel_opacity: 0.7,
            panel_tint: 0.5,
            flow_speed: 0.4,
            color_strength: 0.8,
            visualiser_bass: BassAt::Left,
            pulse_strength: 0.5,
            viz_custom: true,
            viz_blur: 0.0,
            viz_seen: 0.9,
            viz_light: 0.9,
            viz_reaction: Reaction::Custom,
            viz_lively: 0.5,
            viz_colours: false,
            ..USUAL
        },
    },
    // The loud one, on purpose.
    Preset {
        name: "Festival",
        note: "Everything moves, brightly",
        styles: Styles {
            background: Background::Aurora,
            viz_style: VizStyle::Fireworks,
            lyrics_motion: LyricsMotion::Grow,
            panel_opacity: 0.55,
            flow_speed: 1.8,
            color_strength: 0.95,
            pulse_strength: 2.0,
            viz_soft: false,
            viz_light: 1.4,
            viz_reaction: Reaction::Custom,
            viz_lively: 2.8,
            viz_sensitivity: 1.4,
            viz_light_high: true,
            viz_light_bass: true,
            viz_light_up: 1.4,
            viz_wild: true,
            wild_sensitivity: 1.6,
            wild_colours: 1.8,
            cover_change: CoverChange::Cube,
            ..USUAL
        },
    },
    // A meter, a line, no decoration.
    Preset {
        name: "Terminal",
        note: "Plain, square, to the point",
        styles: Styles {
            look: Look::Clean,
            typeface: Typeface::Pixel,
            background: Background::Solid,
            visualiser_style: VisualiserStyle::Blocks,
            seek_style: SeekStyle::Line,
            viz_style: VizStyle::Steps,
            lyrics_motion: LyricsMotion::Fade,
            corners: Corners::Square,
            panel_opacity: 0.95,
            panel_tint: 0.0,
            color_strength: 0.2,
            visualiser_bass: BassAt::Left,
            pulse: false,
            viz_soft: false,
            viz_light: 0.3,
            viz_reaction: Reaction::Custom,
            viz_lively: 1.2,
            viz_beat: false,
            viz_colours: false,
            lyrics_blur: false,
            ..USUAL
        },
    },
    // Far away and slow, until a deep note comes past.
    Preset {
        name: "Space",
        note: "Drifting through the dark",
        styles: Styles {
            look: Look::Acrylic,
            typeface: Typeface::Google,
            visualiser_style: VisualiserStyle::Spectrum,
            seek_style: SeekStyle::Wavy,
            viz_style: VizStyle::Tunnel,
            lyrics_motion: LyricsMotion::Depth,
            blur: 0.7,
            panel_opacity: 0.8,
            panel_tint: 0.1,
            flow_speed: 0.3,
            color_strength: 0.35,
            pulse_strength: 0.8,
            viz_custom: true,
            viz_blur: 0.0,
            viz_seen: 1.1,
            viz_reaction: Reaction::Custom,
            viz_lively: 0.5,
            viz_light_bass: true,
            viz_light_up: 0.8,
            lyrics_align: LyricsAlign::Centre,
            ..USUAL
        },
    },
    Preset {
        name: "Plain",
        note: "Regular dark or light",
        styles: Styles {
            look: Look::Clean,
            background: Background::Solid,
            visualiser: Visualiser::Off,
            seek_style: SeekStyle::Line,
            viz_style: VizStyle::Mirror,
            lyrics_motion: LyricsMotion::Glide,
            panel_opacity: 0.95,
            panel_tint: 0.0,
            flow_speed: 0.0,
            color_strength: 0.0,
            pulse: false,
            viz_light: 0.0,
            viz_reaction: Reaction::Custom,
            viz_lively: 0.5,
            viz_beat: false,
            lyrics_blur: false,
            ..USUAL
        },
    },
    Preset {
        name: "Still",
        note: "No visualiser, little motion",
        styles: Styles {
            look: Look::Clean,
            typeface: Typeface::Rounded,
            visualiser: Visualiser::Off,
            seek_style: SeekStyle::Line,
            viz_style: VizStyle::Particles,
            lyrics_motion: LyricsMotion::Fade,
            corners: Corners::Rounder,
            panel_opacity: 0.6,
            flow_speed: 0.2,
            color_strength: 0.6,
            pulse: false,
            viz_light: 0.5,
            viz_reaction: Reaction::Calm,
            viz_beat: false,
            ..USUAL
        },
    },
    // The glass of the first theme over quiet water: soft hills that breathe with the song, and no beat to jump at.
    Preset {
        name: "Calm Glass",
        note: "Clear glass, slow water",
        styles: Styles {
            visualiser_style: VisualiserStyle::Hills,
            seek_style: SeekStyle::Line,
            viz_style: VizStyle::Hills,
            lyrics_motion: LyricsMotion::Depth,
            blur: 0.7,
            panel_tint: 0.15,
            flow_speed: 0.35,
            color_strength: 0.55,
            pulse_strength: 0.3,
            viz_custom: true,
            viz_blur: 0.0,
            viz_seen: 0.7,
            viz_light: 0.7,
            viz_reaction: Reaction::Custom,
            viz_lively: 0.25,
            viz_sensitivity: 0.9,
            viz_beat: false,
            ..USUAL
        },
    },
    // Material's shapes without its bounce: small pearls, pale tones, lyrics that melt into each other.
    Preset {
        name: "Calm Material",
        note: "Round, soft and unhurried",
        styles: Styles {
            look: Look::Material,
            typeface: Typeface::Google,
            background: Background::Solid,
            visualiser_style: VisualiserStyle::Pearls,
            seek_style: SeekStyle::Dots,
            viz_style: VizStyle::Pearls,
            lyrics_motion: LyricsMotion::Fade,
            corners: Corners::Rounder,
            panel_opacity: 0.85,
            panel_tint: 0.1,
            color_strength: 0.45,
            pulse: false,
            viz_custom: true,
            viz_blur: 0.0,
            viz_seen: 0.9,
            viz_light: 0.5,
            viz_reaction: Reaction::Custom,
            viz_lively: 0.3,
            viz_sensitivity: 0.9,
            viz_beat: false,
            ..USUAL
        },
    },
];

impl Styles {
    /// The theme these are (its place in `PRESETS`), if they are one.
    pub fn preset(&self) -> Option<usize> {
        PRESETS.iter().position(|p| p.styles == *self)
    }

    /// Any mix at all. The same `seed` makes the same one.
    pub fn random(seed: u64) -> Self {
        let mut state = seed;
        // SplitMix64, by Sebastiano Vigna (public domain).
        let mut any = |n: usize| {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            ((z ^ (z >> 31)) % n as u64) as usize
        };
        Self {
            look: Look::ALL[any(Look::ALL.len())],
            typeface: Typeface::ALL[any(Typeface::ALL.len())],
            background: Background::ALL[any(Background::ALL.len())],
            // A surprise should show: never off.
            visualiser: Visualiser::ALL[1 + any(Visualiser::ALL.len() - 1)],
            visualiser_style: VisualiserStyle::ALL[any(VisualiserStyle::ALL.len())],
            seek_style: SeekStyle::ALL[any(SeekStyle::ALL.len())],
            viz_style: VizStyle::ALL[any(VizStyle::ALL.len())],
            cover_style: CoverStyle::ALL[any(CoverStyle::ALL.len())],
            lyrics_motion: LyricsMotion::ALL[any(LyricsMotion::ALL.len())],
            corners: Corners::ALL[any(Corners::ALL.len())],
            viz_soft: any(2) == 0,
            viz_light_high: any(2) == 0,
            cover_change: CoverChange::ALL[any(CoverChange::ALL.len())],
            ..USUAL
        }
    }
}

/// What Now Playing has under its cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum NowShows {
    Lyrics,
    #[default]
    Visualiser,
    Both,
}

impl NowShows {
    pub const ALL: [NowShows; 3] = [NowShows::Lyrics, NowShows::Visualiser, NowShows::Both];
    pub fn label(self) -> &'static str {
        match self {
            NowShows::Lyrics => "Lyrics",
            NowShows::Visualiser => "Visualiser",
            NowShows::Both => "Both",
        }
    }
    pub fn lyrics(self) -> bool {
        self != NowShows::Visualiser
    }
    pub fn visualiser(self) -> bool {
        self != NowShows::Lyrics
    }
}

/// The panel on the right of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Panel {
    Queue,
    Lyrics,
    /// The song playing: big cover, what plays next.
    NowPlaying,
    /// What the people you follow are listening to.
    Friends,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Geometry {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub maximized: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    #[serde(deserialize_with = "known_or_default")]
    pub look: Look,
    #[serde(deserialize_with = "known_or_default")]
    pub typeface: Typeface,
    /// A font of your own, which then takes the typeface's place.
    #[serde(deserialize_with = "known_or_default")]
    pub font: Option<OwnFont>,
    #[serde(deserialize_with = "known_or_default")]
    pub text_weight: TextWeight,
    #[serde(deserialize_with = "known_or_default")]
    pub interface_size: InterfaceSize,
    /// A typeface for the lyrics alone (none: the interface's).
    #[serde(deserialize_with = "known_or_default")]
    pub lyrics_typeface: Option<Typeface>,
    /// What is behind the full-screen lyrics goes soft.
    pub lyrics_haze: bool,
    /// They glow there, in the colours near them.
    pub lyrics_shine: bool,
    /// How much later than they say the lyrics light up, in ms (below 0: earlier).
    #[serde(deserialize_with = "known_or_default")]
    pub lyrics_later: i32,
    #[serde(deserialize_with = "known_or_default")]
    pub shade: Shade,
    #[serde(deserialize_with = "known_or_default")]
    pub design: Design,
    pub window_buttons: WindowButtons,
    /// The system was light when it was last asked, so the first picture is right.
    pub system_light: bool,
    /// How the backdrop moves.
    #[serde(deserialize_with = "known_or_default")]
    pub background: Background,
    #[serde(deserialize_with = "known_or_default")]
    pub performance: Performance,
    /// How many pictures a second what moves with the music gets.
    #[serde(deserialize_with = "known_or_default")]
    pub frame_rate: FrameRate,
    /// Interface animation: follow the system, or always on or off.
    #[serde(deserialize_with = "motion_compat")]
    pub motion: Motion,
    /// The liquid visualiser: behind the player bar, in front of it, both or off.
    #[serde(deserialize_with = "visualiser_compat")]
    pub visualiser: Visualiser,
    /// How that visualiser looks.
    #[serde(deserialize_with = "known_or_default")]
    pub visualiser_style: VisualiserStyle,
    /// Where that visualiser puts the bass: in the middle or on the left.
    #[serde(deserialize_with = "known_or_default")]
    pub visualiser_bass: BassAt,
    /// The backdrop swells and brightens with the bass.
    pub pulse: bool,
    /// How hard: 1 gently, up to 2, 0 not at all.
    pub pulse_strength: f32,
    /// The full-screen spectrum bursts in loud passages.
    pub viz_wild: bool,
    /// How little it takes: 1 as usual, up to 2, 0 only the very loudest.
    pub wild_sensitivity: f32,
    /// How much purer the colours get then, 0..2.
    pub wild_colours: f32,
    /// The visualiser behind the app is blurred (else sharp).
    pub viz_soft: bool,
    /// Neither, but as blurred (0..1) and as easy to see (1 as usual, up to 2) as set here.
    pub viz_custom: bool,
    pub viz_blur: f32,
    pub viz_seen: f32,
    /// The full-screen view shows the oscilloscope instead of `viz_style`.
    pub full_scope: bool,
    #[serde(deserialize_with = "known_or_default")]
    pub now_shows: NowShows,
    /// Stats for nerds under the cover there.
    pub stats: bool,
    /// How strongly the visualisers take the music.
    #[serde(deserialize_with = "known_or_default")]
    pub viz_reaction: Reaction,
    /// How lively they are with `Reaction::Custom` (see `Liveliness`).
    pub viz_lively: f32,
    /// Their tips and glow light up with the beat.
    pub viz_beat: bool,
    /// What stands high lights up.
    pub viz_light_high: bool,
    /// All of it lights up with the bass.
    pub viz_light_bass: bool,
    /// How brightly: 1 as usual, up to 2.
    pub viz_light_up: f32,
    /// Their colours drift along with the music.
    pub viz_colours: bool,
    /// How high the visualisers stand for the same sound: 1 as heard, up to 2.
    pub viz_sensitivity: f32,
    /// How strongly what moves with the music colours the background: 1 as
    /// designed, up to 2.
    pub viz_light: f32,
    /// Accent and panels follow the colours of the album that's playing.
    pub album_colors: bool,
    /// An album's or playlist's page takes the colour of its own cover.
    pub page_colors: bool,
    /// The gradient (and accent) from the album's cover or a colour you choose.
    #[serde(deserialize_with = "known_or_default")]
    pub color_source: ColorSource,
    /// The colour you chose, as #rrggbb.
    pub custom_color: String,
    /// The palette chosen: a `Swatch`'s key, or `Palette::key` of one of yours.
    pub palette: String,
    /// Palettes of your own.
    #[serde(deserialize_with = "known_or_default")]
    pub palettes: Vec<Palette>,
    /// Designs of your own, and the folders for them.
    #[serde(deserialize_with = "known_or_default")]
    pub designs: Vec<crate::designs::Saved>,
    #[serde(deserialize_with = "known_or_default")]
    pub design_folders: Vec<crate::designs::Folder>,
    /// How many colours the gradient uses.
    #[serde(deserialize_with = "known_or_default")]
    pub gradient_colors: GradientColors,
    /// How strongly the backdrop colours the window (0..1).
    pub color_strength: f32,
    /// How soft what is under floating surfaces looks (0..1; 0.5 is the standard blur).
    pub blur: f32,
    /// How solid the panels are over the backdrop (0.15..0.95).
    pub panel_opacity: f32,
    /// How fast the backdrop moves (0..2; 1 is the standard speed).
    pub flow_speed: f32,
    /// How much of the accent colour the panels take (0..1; 0.25 is the standard tint).
    pub panel_tint: f32,
    #[serde(deserialize_with = "known_or_default")]
    pub corners: Corners,
    /// The logo in the title bar, the taskbar and the tray.
    #[serde(deserialize_with = "known_or_default")]
    pub logo: Logo,
    /// Buttons left out of the player bar. Their shortcuts still work.
    #[serde(deserialize_with = "known_or_default")]
    pub bar_hidden: Vec<BarButton>,
    #[serde(deserialize_with = "known_or_default")]
    pub seek_style: SeekStyle,
    /// The player shows the time left instead of the song's length.
    pub remaining_time: bool,
    /// The spectrum in the Now Playing panel and the full view.
    #[serde(deserialize_with = "known_or_default")]
    pub viz_style: VizStyle,
    /// The big cover: flat, or tilted in 3-D.
    #[serde(deserialize_with = "known_or_default")]
    pub cover_style: CoverStyle,
    /// How the big cover changes when the song does.
    #[serde(deserialize_with = "known_or_default")]
    pub cover_change: CoverChange,
    /// How the lyrics move on to the next line.
    #[serde(deserialize_with = "known_or_default")]
    pub lyrics_motion: LyricsMotion,
    #[serde(deserialize_with = "known_or_default")]
    pub lyrics_size: LyricsSize,
    #[serde(deserialize_with = "known_or_default")]
    pub lyrics_align: LyricsAlign,
    /// Lines away from the one being sung are softly out of focus.
    pub lyrics_blur: bool,
    /// Styles of your own that a theme took the place of, to go back to.
    pub mine: Option<Styles>,
    /// The last styles from "Surprise me", which aren't worth keeping as yours.
    pub surprise: Option<Styles>,
    pub window: Option<Geometry>,
    /// The mini player's size: 1×, 2× or 3× the classic 275×116.
    pub mini_scale: u8,
    /// The mini player's Winamp skin (.wsz); none: the built-in look.
    pub mini_skin: Option<String>,
    pub last_page: Option<String>,
    /// Scroll offset per page, in px.
    pub scroll: HashMap<String, f32>,
    pub volume_before_mute: f64,
    /// Recent search queries, newest first.
    pub recent_searches: Vec<String>,
    /// The panel open on the right (none: closed). The queue at first.
    pub panel: Option<Panel>,
    /// Your Library shrinks to icons and covers (Ctrl B).
    pub sidebar_collapsed: bool,
    /// How wide the panel on the right and Your Library were dragged (none: as usual).
    pub panel_width: Option<f32>,
    pub sidebar_width: Option<f32>,
    /// How the sidebar and Your Library's page show the library.
    pub sidebar_look: LibLook,
    pub library_look: LibLook,
    /// Playlists pinned to the top, by their ids.
    pub pins: Vec<String>,
    /// The folders the playlists are in, as Spotify had them last, and the open ones.
    pub folders: Vec<spotidwid_core::folders::Mark>,
    pub folders_open: Vec<String>,
    /// The Mac's menu bar.
    pub menu_bar: MenuBar,
    /// The pop-out player (Ctrl Shift P).
    pub widget: WidgetPrefs,
    pub milk: MilkPrefs,
    /// Looking for new versions.
    pub updates: UpdatePrefs,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            look: Look::Glass,
            typeface: Typeface::System,
            font: None,
            text_weight: TextWeight::Regular,
            interface_size: InterfaceSize::Standard,
            lyrics_typeface: None,
            lyrics_haze: false,
            lyrics_shine: false,
            lyrics_later: 0,
            shade: Shade::Dark,
            design: Design::New,
            window_buttons: WindowButtons::Auto,
            system_light: false,
            background: Background::Flow,
            performance: Performance::Balanced,
            frame_rate: FrameRate::Auto,
            motion: Motion::System,
            visualiser: Visualiser::Behind,
            visualiser_style: VisualiserStyle::Liquid,
            visualiser_bass: BassAt::Middle,
            pulse: true,
            pulse_strength: 1.0,
            viz_wild: false,
            wild_sensitivity: 1.0,
            wild_colours: 1.0,
            viz_soft: true,
            viz_custom: false,
            viz_blur: 0.3,
            viz_seen: 1.0,
            full_scope: false,
            now_shows: NowShows::default(),
            stats: false,
            viz_reaction: Reaction::Normal,
            viz_lively: 1.5,
            viz_beat: true,
            viz_light_high: false,
            viz_light_bass: false,
            viz_light_up: 1.0,
            viz_colours: true,
            viz_sensitivity: 1.0,
            viz_light: 1.0,
            album_colors: false,
            page_colors: true,
            color_source: ColorSource::Album,
            custom_color: SWATCHES[0].to_string(),
            palette: String::new(),
            palettes: Vec::new(),
            designs: Vec::new(),
            design_folders: Vec::new(),
            gradient_colors: GradientColors::Auto,
            color_strength: 0.85,
            blur: 0.5,
            panel_opacity: 0.5,
            flow_speed: 1.0,
            panel_tint: 0.25,
            corners: Corners::Standard,
            logo: Logo::default(),
            bar_hidden: Vec::new(),
            seek_style: SeekStyle::Wave,
            remaining_time: false,
            viz_style: VizStyle::Wave,
            cover_style: CoverStyle::Flat,
            cover_change: CoverChange::Fade,
            lyrics_motion: LyricsMotion::Pulse,
            lyrics_size: LyricsSize::Medium,
            lyrics_align: LyricsAlign::Left,
            lyrics_blur: true,
            mine: None,
            surprise: None,
            window: None,
            mini_scale: 2,
            mini_skin: None,
            last_page: None,
            scroll: HashMap::new(),
            volume_before_mute: 0.8,
            recent_searches: Vec::new(),
            panel: Some(Panel::Queue),
            sidebar_collapsed: false,
            panel_width: None,
            sidebar_width: None,
            sidebar_look: LibLook::default(),
            library_look: LibLook::default(),
            pins: Vec::new(),
            folders: Vec::new(),
            folders_open: Vec::new(),
            menu_bar: MenuBar::default(),
            widget: WidgetPrefs::default(),
            milk: MilkPrefs::default(),
            updates: UpdatePrefs::default(),
        }
    }
}

impl Prefs {
    /// How lively the visualisers are, as chosen.
    pub fn liveliness(&self) -> Liveliness {
        match self.viz_reaction {
            Reaction::Calm => Liveliness::CALM,
            Reaction::Normal => Liveliness::NORMAL,
            Reaction::Lively => Liveliness(2.0),
            Reaction::Custom => Liveliness(self.viz_lively.clamp(0.0, Liveliness::MOST)),
        }
    }

    pub fn from_ui(ui: &serde_json::Value) -> Self {
        let native = &ui["native"];
        let mut prefs: Self = serde_json::from_value(native.clone()).unwrap_or_default();
        // Liquid Glass came with the Glow spectrum up to 0.7.0, which didn't
        // save the reaction yet. Whoever is on that theme moves along with it.
        let liquid = PRESETS[0].styles;
        if native.get("viz_reaction").is_none() && prefs.styles() == (Styles { viz_style: VizStyle::Glow, ..liquid }) {
            prefs.set_styles(liquid);
        }
        // Up to 0.7.9 a mix had only the styles. What it doesn't say stays as it is.
        let now = prefs.styles();
        if let Some(mine) = prefs.mine.as_mut().filter(|_| native["mine"].get("corners").is_none()) {
            *mine = Styles {
                look: mine.look,
                typeface: mine.typeface,
                background: mine.background,
                visualiser: mine.visualiser,
                visualiser_style: mine.visualiser_style,
                seek_style: mine.seek_style,
                viz_style: mine.viz_style,
                cover_style: mine.cover_style,
                lyrics_motion: mine.lyrics_motion,
                ..now
            };
        }
        prefs
    }

    /// The styles in use, as a theme would set them.
    pub fn styles(&self) -> Styles {
        Styles {
            look: self.look,
            typeface: self.typeface,
            background: self.background,
            visualiser: self.visualiser,
            visualiser_style: self.visualiser_style,
            seek_style: self.seek_style,
            viz_style: self.viz_style,
            cover_style: self.cover_style,
            lyrics_motion: self.lyrics_motion,
            corners: self.corners,
            blur: self.blur,
            panel_opacity: self.panel_opacity,
            panel_tint: self.panel_tint,
            flow_speed: self.flow_speed,
            color_strength: self.color_strength,
            visualiser_bass: self.visualiser_bass,
            pulse: self.pulse,
            pulse_strength: self.pulse_strength,
            viz_soft: self.viz_soft,
            viz_custom: self.viz_custom,
            viz_blur: self.viz_blur,
            viz_seen: self.viz_seen,
            viz_light: self.viz_light,
            viz_reaction: self.viz_reaction,
            viz_lively: self.viz_lively,
            viz_sensitivity: self.viz_sensitivity,
            viz_beat: self.viz_beat,
            viz_light_high: self.viz_light_high,
            viz_light_bass: self.viz_light_bass,
            viz_light_up: self.viz_light_up,
            viz_colours: self.viz_colours,
            viz_wild: self.viz_wild,
            wild_sensitivity: self.wild_sensitivity,
            wild_colours: self.wild_colours,
            cover_change: self.cover_change,
            lyrics_align: self.lyrics_align,
            lyrics_blur: self.lyrics_blur,
        }
    }

    pub fn set_styles(&mut self, s: Styles) {
        self.look = s.look;
        self.typeface = s.typeface;
        self.background = s.background;
        self.visualiser = s.visualiser;
        self.visualiser_style = s.visualiser_style;
        self.seek_style = s.seek_style;
        self.viz_style = s.viz_style;
        self.cover_style = s.cover_style;
        self.lyrics_motion = s.lyrics_motion;
        self.corners = s.corners;
        self.blur = s.blur;
        self.panel_opacity = s.panel_opacity;
        self.panel_tint = s.panel_tint;
        self.flow_speed = s.flow_speed;
        self.color_strength = s.color_strength;
        self.visualiser_bass = s.visualiser_bass;
        self.pulse = s.pulse;
        self.pulse_strength = s.pulse_strength;
        self.viz_soft = s.viz_soft;
        self.viz_custom = s.viz_custom;
        self.viz_blur = s.viz_blur;
        self.viz_seen = s.viz_seen;
        self.viz_light = s.viz_light;
        self.viz_reaction = s.viz_reaction;
        self.viz_lively = s.viz_lively;
        self.viz_sensitivity = s.viz_sensitivity;
        self.viz_beat = s.viz_beat;
        self.viz_light_high = s.viz_light_high;
        self.viz_light_bass = s.viz_light_bass;
        self.viz_light_up = s.viz_light_up;
        self.viz_colours = s.viz_colours;
        self.viz_wild = s.viz_wild;
        self.wild_sensitivity = s.wild_sensitivity;
        self.wild_colours = s.wild_colours;
        self.cover_change = s.cover_change;
        self.lyrics_align = s.lyrics_align;
        self.lyrics_blur = s.lyrics_blur;
    }

    /// Keeps a mix someone made, before a theme or a surprise takes its place:
    /// not a theme, not saved already, and not what "Surprise me" made.
    pub fn keep_mix(&mut self) {
        let now = self.styles();
        if now.preset().is_none() && self.surprise != Some(now) && self.design_in_use().is_none() {
            self.mine = Some(now);
        }
    }

    /// The custom colour (the house rose if what's saved doesn't parse).
    pub fn custom(&self) -> Rgb {
        Rgb::parse(&self.custom_color).unwrap_or(Rgb::ROSE)
    }

    /// Whether a button of the player bar is shown.
    pub fn bar_shows(&self, button: BarButton) -> bool {
        !self.bar_hidden.contains(&button)
    }

    /// The palette in use, if the colours come from one: one of yours, or
    /// one that comes with the app. A key that names neither (a palette from
    /// a newer version, or one deleted by hand) gives none, and the colours
    /// come from the cover as they do at first.
    pub fn colours(&self) -> Option<Colours> {
        if self.color_source != ColorSource::Palette {
            return None;
        }
        let own = self.palettes.iter().find(|p| p.key() == self.palette).map(Palette::colours);
        own.or_else(|| PALETTES.iter().find(|p| p.key == self.palette).map(|p| p.colours))
    }

    /// Which of your palettes is in use (its place in `palettes`).
    pub fn own_palette(&self) -> Option<usize> {
        (self.color_source == ColorSource::Palette).then(|| self.palettes.iter().position(|p| p.key() == self.palette)).flatten()
    }

    /// Adds a palette of your own with these colours and puts it in use.
    /// Nothing happens once there are `PALETTES_MOST`.
    pub fn add_palette(&mut self, colours: Colours) -> Option<usize> {
        if self.palettes.len() >= PALETTES_MOST {
            return None;
        }
        let id = self.palettes.iter().map(|p| p.id).max().map_or(1, |id| id.wrapping_add(1));
        // "My palette", then "My palette 2" and so on.
        let name = (1..).map(|n| if n == 1 { "My palette".to_string() } else { format!("My palette {n}") }).find(|name| self.palettes.iter().all(|p| p.name != *name)).unwrap_or_default();
        let palette = Palette { id, name, colours: colours.map(Rgb::hex) };
        self.palette = palette.key();
        self.color_source = ColorSource::Palette;
        self.palettes.push(palette);
        Some(self.palettes.len() - 1)
    }

    /// Deletes the palette of yours that is in use. The colours come from
    /// the cover again.
    pub fn delete_palette(&mut self) {
        if let Some(i) = self.own_palette() {
            self.palettes.remove(i);
            self.palette.clear();
            self.color_source = ColorSource::Album;
        }
    }

    pub fn store(&self, ui: &mut serde_json::Value) {
        if !ui.is_object() {
            *ui = serde_json::Value::Object(Default::default());
        }
        ui["native"] = serde_json::to_value(self).unwrap_or_default();
    }
}

/// Looking for new versions: off until you say otherwise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct UpdatePrefs {
    /// The one-time question has been answered or closed.
    pub asked: bool,
    /// Look by itself, at most once a day.
    pub auto: bool,
    /// When it last looked (seconds since 1970).
    pub last_check: u64,
    /// The newest version found, the one the card has told of, and the one
    /// whose notes have been on screen.
    pub found: Option<String>,
    pub told: Option<String>,
    pub looked: Option<String>,
}

/// How long between two looks of its own.
pub const LOOK_EVERY: u64 = 24 * 60 * 60;
/// Not before the app has been up this long.
pub const LOOK_AFTER: u64 = 20;

impl UpdatePrefs {
    /// The one-time question is still open.
    pub fn to_ask(&self) -> bool {
        !self.asked && !self.auto
    }

    /// Turning it on or off answers the question too.
    pub fn answer(&mut self, auto: bool) {
        self.asked = true;
        self.auto = auto;
        if !auto {
            self.found = None;
        }
    }

    /// Seconds until the next look is due, `up` seconds after the start. A
    /// last look in the future (the clock was changed) doesn't hold it back.
    pub fn wait(&self, now: u64, up: u64) -> u64 {
        let since = now.checked_sub(self.last_check).unwrap_or(LOOK_EVERY);
        LOOK_EVERY.saturating_sub(since).max(LOOK_AFTER.saturating_sub(up))
    }
}

/// What the pop-out player's drawer shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DrawerTab {
    #[default]
    Queue,
    Lyrics,
}

/// What the Mac's menu bar says beside the app's icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarText {
    #[default]
    Off,
    Song,
    Artist,
    Both,
}

impl BarText {
    pub const ALL: [BarText; 4] = [BarText::Off, BarText::Song, BarText::Artist, BarText::Both];
    pub fn label(self) -> &'static str {
        match self {
            BarText::Off => "Only the icon",
            BarText::Song => "Song",
            BarText::Artist => "Artist",
            BarText::Both => "Both",
        }
    }
}

/// How much room that gets: a Mac hides what doesn't fit, the icon with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarLength {
    Short,
    #[default]
    Medium,
    Long,
}

impl BarLength {
    pub const ALL: [BarLength; 3] = [BarLength::Short, BarLength::Medium, BarLength::Long];
    pub fn label(self) -> &'static str {
        match self {
            BarLength::Short => "Short",
            BarLength::Medium => "Medium",
            BarLength::Long => "Long",
        }
    }
    fn letters(self) -> usize {
        match self {
            BarLength::Short => 16,
            BarLength::Medium => 28,
            BarLength::Long => 48,
        }
    }
}

/// What a click on the icon there opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarClick {
    #[default]
    Player,
    App,
}

impl BarClick {
    pub const ALL: [BarClick; 2] = [BarClick::Player, BarClick::App];
    pub fn label(self) -> &'static str {
        match self {
            BarClick::Player => "The player",
            BarClick::App => "Spotidwid",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MenuBar {
    pub text: BarText,
    pub length: BarLength,
    /// It stays while the music is paused.
    pub paused: bool,
    pub click: BarClick,
}

impl Default for MenuBar {
    fn default() -> Self {
        Self { text: BarText::Off, length: BarLength::Medium, paused: true, click: BarClick::Player }
    }
}

impl MenuBar {
    /// What it says of a song.
    pub fn says(&self, song: &str, artist: &str, playing: bool) -> Option<String> {
        if !playing && !self.paused {
            return None;
        }
        let all = match self.text {
            BarText::Off => return None,
            BarText::Song => song.to_string(),
            BarText::Artist => artist.to_string(),
            BarText::Both if artist.is_empty() => song.to_string(),
            BarText::Both => format!("{song} · {artist}"),
        };
        let all = all.split_whitespace().collect::<Vec<_>>().join(" ");
        let most = self.length.letters();
        if all.chars().count() <= most {
            return (!all.is_empty()).then_some(all);
        }
        let cut: String = all.chars().take(most - 1).collect();
        Some(format!("{}…", cut.trim_end_matches([' ', '·', ',', '-'])))
    }
}

/// The pop-out player: a small window of its own.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetPrefs {
    /// Where it was last, in logical px (none: the top right of the screen).
    pub position: Option<(f32, f32)>,
    /// Stays above other windows.
    pub pinned: bool,
    /// The drawer with the queue or the lyrics is pulled down.
    pub drawer: bool,
    pub tab: DrawerTab,
}

impl Default for WidgetPrefs {
    fn default() -> Self {
        Self { position: None, pinned: true, drawer: false, tab: DrawerTab::Queue }
    }
}

/// Which of MilkDrop's presets are gone through.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Shelf {
    #[default]
    All,
    Favourites,
    /// The ones made for Spotidwid.
    Ours,
    /// The files in the user's folder.
    Yours,
    /// A theme of the library, by its name.
    Theme(String),
}

impl Shelf {
    pub fn label(&self) -> &str {
        match self {
            Shelf::All => "All",
            Shelf::Favourites => "Favourites",
            Shelf::Ours => "Spotidwid",
            Shelf::Yours => "Your own",
            Shelf::Theme(name) => name,
        }
    }
}

/// How many pixels MilkDrop's pictures have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Sharpness {
    /// As the performance setting has it.
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "360p")]
    P360,
    #[serde(rename = "720p")]
    P720,
    #[serde(rename = "1080p")]
    P1080,
    #[serde(rename = "1440p")]
    P1440,
    /// As many as it's shown with.
    #[serde(rename = "screen")]
    Screen,
}

impl Sharpness {
    pub const ALL: [Sharpness; 6] = [Sharpness::Auto, Sharpness::P360, Sharpness::P720, Sharpness::P1080, Sharpness::P1440, Sharpness::Screen];

    pub fn label(self) -> &'static str {
        match self {
            Sharpness::Auto => "Auto",
            Sharpness::P360 => "360p",
            Sharpness::P720 => "720p",
            Sharpness::P1080 => "1080p",
            Sharpness::P1440 => "1440p",
            Sharpness::Screen => "Screen",
        }
    }

    /// The longer side of a picture in pixels (`None`: as performance has it).
    pub fn longest(self) -> Option<f32> {
        match self {
            Sharpness::Auto => None,
            Sharpness::P360 => Some(640.0),
            Sharpness::P720 => Some(1280.0),
            Sharpness::P1080 => Some(1920.0),
            Sharpness::P1440 => Some(2560.0),
            Sharpness::Screen => Some(f32::INFINITY),
        }
    }
}

/// MilkDrop, in the full-screen view and behind the app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MilkPrefs {
    /// The last preset, as `app::milk` calls it.
    pub preset: String,
    /// Seconds until the next one comes by itself (0: never).
    pub every: u32,
    pub shuffle: bool,
    pub shelf: Shelf,
    pub favourites: Vec<String>,
    /// It moves behind the whole app, too.
    pub behind: bool,
    /// How much of it there is behind the app, 0..1.
    pub strength: f32,
    /// The app takes its colours from it while it's to be seen.
    pub colours: bool,
    pub sharpness: Sharpness,
    /// Its own pictures a second (Auto: as the other visualisers, and 30 behind the app).
    pub frame_rate: FrameRate,
}

impl Default for MilkPrefs {
    fn default() -> Self {
        Self { preset: String::new(), every: 30, shuffle: false, shelf: Shelf::All, favourites: Vec::new(), behind: false, strength: 0.5, colours: false, sharpness: Sharpness::Auto, frame_rate: FrameRate::Auto }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_bar_says_what_was_chosen_and_no_more_than_fits() {
        let says = |text, length, playing| MenuBar { text, length, paused: false, ..MenuBar::default() }.says("Paper Satellites", "The Quiet Arcade", playing);
        assert_eq!(MenuBar::default().says("Paper Satellites", "The Quiet Arcade", true), None);
        assert_eq!(says(BarText::Song, BarLength::Short, true).as_deref(), Some("Paper Satellites"));
        assert_eq!(says(BarText::Both, BarLength::Short, true).as_deref(), Some("Paper Satellite…"));
        assert_eq!(says(BarText::Both, BarLength::Long, true).as_deref(), Some("Paper Satellites · The Quiet Arcade"));
        assert_eq!(says(BarText::Song, BarLength::Long, false), None, "paused");
        assert_eq!(MenuBar { text: BarText::Artist, ..MenuBar::default() }.says("", "", true), None);
    }

    #[test]
    fn round_trips_through_ui_json() {
        let mut ui = serde_json::json!({ "theme": "keep me" });
        let milk = MilkPrefs { preset: "pack/One.milk".into(), every: 0, shuffle: true, shelf: Shelf::Theme("Dancer".into()), favourites: vec!["Halo".into()], behind: true, strength: 0.3, colours: true, sharpness: Sharpness::P1080, frame_rate: FrameRate::Sixty };
        let prefs = Prefs { performance: Performance::Rich, last_page: Some("liked".into()), panel: Some(Panel::NowPlaying), milk, ..Prefs::default() };
        prefs.store(&mut ui);
        assert_eq!(ui["theme"], "keep me");
        assert_eq!(Prefs::from_ui(&ui), prefs);
        assert_eq!(Prefs::from_ui(&serde_json::Value::Null), Prefs::default());
        assert_eq!(ui["native"]["panel"], "nowplaying");
        let friends = Prefs { panel: Some(Panel::Friends), ..Prefs::default() };
        friends.store(&mut ui);
        assert_eq!(ui["native"]["panel"], "friends");
        assert_eq!(Prefs::from_ui(&ui).panel, Some(Panel::Friends));
        // Closing the panel is remembered too.
        let closed = Prefs { panel: None, ..Prefs::default() };
        closed.store(&mut ui);
        assert_eq!(Prefs::from_ui(&ui).panel, None);
    }

    /// What 0.7.0 wrote for someone who had changed a few things.
    fn saved_by_0_7_0() -> serde_json::Value {
        serde_json::json!({ "native": {
            "look": "acrylic", "typeface": "rounded", "background": "aurora", "performance": "rich", "motion": "on",
            "visualiser": "both", "visualiser_style": "ribbon", "visualiser_bass": "left", "pulse": false, "album_colors": true,
            "color_source": "custom", "custom_color": "#1ed760", "gradient_colors": "two", "color_strength": 0.6, "blur": 0.3,
            "panel_opacity": 0.7, "flow_speed": 1.5, "seek_style": "dots", "remaining_time": true, "viz_style": "wave",
            "cover_style": "tilted", "cover_change": "cube", "lyrics_motion": "stage", "lyrics_size": "large", "lyrics_align": "centre",
            "lyrics_blur": false, "mine": null, "surprise": null, "window": { "x": 10.0, "y": 20.0, "width": 1000.0, "height": 700.0, "maximized": false },
            "mini_scale": 3, "mini_skin": null, "last_page": "liked", "scroll": {}, "volume_before_mute": 0.5, "recent_searches": ["a"],
            "panel": "lyrics", "sidebar_collapsed": true
        } })
    }

    #[test]
    fn settings_saved_by_0_7_0_load_as_they_were() {
        let prefs = Prefs::from_ui(&saved_by_0_7_0());
        let expected = Prefs {
            look: Look::Acrylic,
            typeface: Typeface::Rounded,
            background: Background::Aurora,
            performance: Performance::Rich,
            motion: Motion::On,
            visualiser: Visualiser::Both,
            visualiser_style: VisualiserStyle::Ribbon,
            visualiser_bass: BassAt::Left,
            pulse: false,
            album_colors: true,
            color_source: ColorSource::Custom,
            custom_color: "#1ed760".into(),
            gradient_colors: GradientColors::Two,
            color_strength: 0.6,
            blur: 0.3,
            panel_opacity: 0.7,
            flow_speed: 1.5,
            seek_style: SeekStyle::Dots,
            remaining_time: true,
            viz_style: VizStyle::Wave,
            cover_style: CoverStyle::Tilted,
            cover_change: CoverChange::Cube,
            lyrics_motion: LyricsMotion::Stage,
            lyrics_size: LyricsSize::Large,
            lyrics_align: LyricsAlign::Centre,
            lyrics_blur: false,
            window: Some(Geometry { x: 10.0, y: 20.0, width: 1000.0, height: 700.0, maximized: false }),
            mini_scale: 3,
            last_page: Some("liked".into()),
            volume_before_mute: 0.5,
            recent_searches: vec!["a".into()],
            panel: Some(Panel::Lyrics),
            sidebar_collapsed: true,
            // Everything newer starts where 0.7.0 had it: no palette, and so on.
            ..Prefs::default()
        };
        assert_eq!(prefs, expected);
        assert_eq!(prefs.colours(), None, "one colour, as before");
        // And one that had touched nothing gets the same as a new user.
        assert_eq!(Prefs::from_ui(&serde_json::json!({ "native": {} })), Prefs::default());
    }

    #[test]
    fn palettes_are_kept_and_unknown_ones_fall_back() {
        let mut prefs = Prefs::default();
        assert_eq!(prefs.colours(), None, "from the cover at first");
        // One that comes with the app.
        prefs.color_source = ColorSource::Palette;
        prefs.palette = "tide".into();
        assert_eq!(prefs.colours(), Some(PALETTES[1].colours));
        assert_eq!(prefs.own_palette(), None);
        // A copy of it is yours, in use at once, and can be changed.
        let i = prefs.add_palette(prefs.colours().unwrap()).unwrap();
        assert_eq!((prefs.own_palette(), prefs.palettes[i].name.as_str()), (Some(i), "My palette"));
        prefs.palettes[i].colours[BUTTONS] = "#102030".into();
        assert_eq!(prefs.colours().unwrap()[BUTTONS], Rgb(0x10, 0x20, 0x30));
        let second = prefs.add_palette(PALETTES[0].colours).unwrap();
        assert_eq!(prefs.palettes[second].name, "My palette 2");
        assert_ne!(prefs.palettes[i].key(), prefs.palettes[second].key());
        // They come back from the file as they went in.
        let mut ui = serde_json::Value::Null;
        prefs.store(&mut ui);
        assert_eq!(Prefs::from_ui(&ui), prefs);
        assert_eq!(ui["native"]["color_source"], "palette");
        // Deleting the one in use goes back to the cover and keeps the other.
        prefs.delete_palette();
        assert_eq!((prefs.color_source, prefs.palettes.len(), prefs.colours()), (ColorSource::Album, 1, None));
        // A palette this version doesn't have, a colour that isn't one, and
        // a list that isn't a list: none of them loses the other settings.
        ui["native"]["palette"] = "holo".into();
        ui["native"]["look"] = "clean".into();
        let loaded = Prefs::from_ui(&ui);
        assert_eq!((loaded.colours(), loaded.look), (None, Look::Clean));
        ui["native"]["palette"] = prefs.palettes[0].key().into();
        ui["native"]["palettes"][0]["colours"][0] = "nope".into();
        assert_eq!(Prefs::from_ui(&ui).colours().unwrap()[0], Rgb::ROSE);
        ui["native"]["palettes"] = "many".into();
        let loaded = Prefs::from_ui(&ui);
        assert_eq!((loaded.palettes.len(), loaded.look), (0, Look::Clean));
        ui["native"]["color_source"] = "rainbow".into();
        assert_eq!(Prefs::from_ui(&ui).color_source, ColorSource::Album);
        // There is an end to them.
        let mut many = Prefs::default();
        while many.add_palette(PALETTES[0].colours).is_some() {}
        assert_eq!(many.palettes.len(), PALETTES_MOST);
    }

    #[test]
    fn finer_choices_are_kept_and_unknown_ones_fall_back() {
        // What 0.7.0 saved has none of them: corners, tint and the bar are as they were.
        let old: Prefs = serde_json::from_str(r#"{"look":"acrylic","panel_opacity":0.6}"#).unwrap();
        assert_eq!((old.corners, old.panel_tint, old.bar_hidden.len()), (Corners::Standard, 0.25, 0));
        assert_eq!(Corners::Standard.scale(), 1.0);
        let saved = Prefs { corners: Corners::Rounder, panel_tint: 0.6, bar_hidden: vec![BarButton::Sleep, BarButton::PopOut], ..Prefs::default() };
        let back: Prefs = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        assert_eq!((back.corners, back.panel_tint, back.bar_hidden.clone()), (Corners::Rounder, 0.6, vec![BarButton::Sleep, BarButton::PopOut]));
        assert!(!back.bar_shows(BarButton::Sleep) && back.bar_shows(BarButton::Queue));
        // From a later version: what isn't known is as if it weren't there.
        let later: Prefs = serde_json::from_str(r#"{"corners":"sharp","bar_hidden":["karaoke"],"look":"clean"}"#).unwrap();
        assert_eq!((later.corners, later.bar_hidden.len(), later.look), (Corners::Standard, 0, Look::Clean));
    }

    #[test]
    fn fonts_and_sizes_are_kept_and_unknown_ones_fall_back() {
        let prefs = Prefs {
            font: Some(OwnFont::Imported("Recursive.ttf".into())),
            text_weight: TextWeight::Strong,
            interface_size: InterfaceSize::Larger,
            lyrics_typeface: Some(Typeface::Pixel),
            ..Prefs::default()
        };
        let mut ui = serde_json::Value::Null;
        prefs.store(&mut ui);
        assert_eq!(ui["native"]["font"]["imported"], "Recursive.ttf");
        assert_eq!(Prefs::from_ui(&ui), prefs);
        assert_eq!(prefs.font.as_ref().unwrap().name(), "Recursive");
        assert_eq!(OwnFont::Installed("Inter".into()).name(), "Inter");
        // A theme leaves all of this alone.
        let mut themed = prefs.clone();
        themed.set_styles(PRESETS[6].styles);
        assert_eq!((themed.font, themed.text_weight, themed.interface_size), (prefs.font.clone(), prefs.text_weight, prefs.interface_size));
        // What a newer version might write.
        for (key, value) in [("font", serde_json::json!({ "cloud": "x" })), ("text_weight", "black".into()), ("interface_size", "huge".into()), ("lyrics_typeface", "serif".into())] {
            ui["native"][key] = value;
        }
        ui["native"]["look"] = "material".into();
        let loaded = Prefs::from_ui(&ui);
        assert_eq!((loaded.font, loaded.text_weight, loaded.interface_size, loaded.lyrics_typeface), (None, TextWeight::Regular, InterfaceSize::Standard, None));
        assert_eq!(loaded.look, Look::Material);
        assert_eq!(InterfaceSize::default().scale(), 1.0);
    }

    #[test]
    fn palettes_that_come_with_the_app_are_told_apart() {
        for (i, a) in PALETTES.iter().enumerate() {
            assert!(PALETTES.iter().skip(i + 1).all(|b| a.key != b.key && a.name != b.name && a.colours != b.colours), "{}", a.name);
            assert_eq!(a.key, a.name.to_lowercase());
        }
    }

    #[test]
    fn themes_set_every_style_and_nothing_else() {
        // The first theme is what a new user starts with.
        assert_eq!(Prefs::default().styles(), PRESETS[0].styles);
        let mine = Prefs { lyrics_size: LyricsSize::Large, custom_color: "#123456".into(), frame_rate: FrameRate::Thirty, ..Prefs::default() };
        for (i, preset) in PRESETS.iter().enumerate() {
            let mut prefs = mine.clone();
            prefs.set_styles(preset.styles);
            assert_eq!(prefs.styles().preset(), Some(i), "{}: themes differ, and are recognised", preset.name);
            assert_eq!((prefs.lyrics_size, prefs.custom_color.as_str(), prefs.frame_rate), (LyricsSize::Large, "#123456", FrameRate::Thirty));
        }
        // One change, and it is a mix of your own.
        let own = Styles { seek_style: SeekStyle::Dots, ..PRESETS[0].styles };
        assert_eq!(own.preset(), None);
        let mut ui = serde_json::Value::Null;
        Prefs { mine: Some(own), ..Prefs::default() }.store(&mut ui);
        assert_eq!(Prefs::from_ui(&ui).mine, Some(own));
        // One from a newer version keeps what this one knows.
        ui["native"]["mine"]["look"] = "holo".into();
        assert_eq!(Prefs::from_ui(&ui).mine, Some(Styles { look: Look::default(), ..own }));
        assert_eq!(Styles::default(), PRESETS[0].styles);
        // One from before themes set the finer things keeps yours as they are.
        ui["native"]["mine"] = serde_json::json!({ "look": "clean", "seek_style": "dots" });
        ui["native"]["blur"] = 0.75.into();
        assert_eq!(Prefs::from_ui(&ui).mine, Some(Styles { look: Look::Clean, seek_style: SeekStyle::Dots, blur: 0.75, ..USUAL }));
    }

    #[test]
    fn a_theme_only_replaces_a_mix_after_keeping_it() {
        let mut prefs = Prefs::default();
        prefs.set_styles(PRESETS[2].styles);
        prefs.keep_mix();
        assert_eq!(prefs.mine, None, "themes are always there");
        let mix = Styles { look: Look::Clean, ..PRESETS[2].styles };
        prefs.set_styles(mix);
        prefs.keep_mix();
        assert_eq!(prefs.mine, Some(mix));
        // A surprise doesn't push out your own mix, not even after a restart...
        let surprise = Styles { seek_style: SeekStyle::Dots, ..mix };
        prefs.set_styles(surprise);
        prefs.surprise = Some(surprise);
        let mut ui = serde_json::Value::Null;
        prefs.store(&mut ui);
        let mut prefs = Prefs::from_ui(&ui);
        prefs.keep_mix();
        assert_eq!(prefs.mine, Some(mix));
        // ...unless you changed something about it.
        prefs.look = Look::Acrylic;
        prefs.keep_mix();
        assert_eq!(prefs.mine, Some(Styles { look: Look::Acrylic, ..surprise }));
    }

    #[test]
    fn a_surprise_is_always_visible_and_rarely_the_same() {
        let mut seen: Vec<Styles> = Vec::new();
        for seed in 0..60 {
            let styles = Styles::random(seed);
            assert!(styles.visualiser.on());
            assert_eq!(styles, Styles::random(seed));
            if !seen.contains(&styles) {
                seen.push(styles);
            }
        }
        assert!(seen.len() > 55, "{} different ones", seen.len());
        for look in Look::ALL {
            assert!(seen.iter().any(|s| s.look == look), "{look:?} comes up");
        }
    }

    #[test]
    fn the_old_motion_switch_still_loads() {
        let load = |motion: serde_json::Value| Prefs::from_ui(&serde_json::json!({ "native": { "motion": motion } })).motion;
        assert_eq!(load(serde_json::json!(true)), Motion::System);
        assert_eq!(load(serde_json::json!(false)), Motion::Off);
        assert_eq!(load(serde_json::json!("on")), Motion::On);
        let mut ui = serde_json::Value::Null;
        Prefs { motion: Motion::On, ..Prefs::default() }.store(&mut ui);
        assert_eq!(ui["native"]["motion"], "on");
        assert_eq!(Prefs::from_ui(&ui).motion, Motion::On);
    }

    #[test]
    fn the_old_visualiser_switch_still_loads() {
        let load = |v: serde_json::Value| Prefs::from_ui(&serde_json::json!({ "native": { "visualiser": v } })).visualiser;
        assert_eq!(load(serde_json::json!(true)), Visualiser::Behind);
        assert_eq!(load(serde_json::json!(false)), Visualiser::Off);
        assert_eq!(load(serde_json::json!("front")), Visualiser::Front);
        assert!(Visualiser::Both.front() && Visualiser::Both.behind() && !Visualiser::Front.behind());
    }

    #[test]
    fn cover_settings_load_and_default() {
        // Settings saved before the cover options existed get the defaults.
        let old = serde_json::json!({ "native": { "look": "clean", "viz_style": "bars" } });
        let prefs = Prefs::from_ui(&old);
        assert_eq!(prefs.look, Look::Clean);
        assert_eq!(prefs.cover_style, CoverStyle::Flat);
        assert_eq!(prefs.cover_change, CoverChange::Fade);
        let mut ui = serde_json::Value::Null;
        Prefs { cover_style: CoverStyle::Tilted, cover_change: CoverChange::Cube, ..Prefs::default() }.store(&mut ui);
        assert_eq!(ui["native"]["cover_style"], "tilted");
        assert_eq!(ui["native"]["cover_change"], "cube");
        let back = Prefs::from_ui(&ui);
        assert_eq!((back.cover_style, back.cover_change), (CoverStyle::Tilted, CoverChange::Cube));
        assert_eq!(CoverChange::ALL.map(|c| c.label()), ["Fade", "Carousel", "Swipe", "Cube"]);
    }

    #[test]
    fn lyrics_settings_load_and_default() {
        let old = Prefs::from_ui(&serde_json::json!({ "native": { "look": "clean" } }));
        assert_eq!((old.lyrics_motion, old.lyrics_size, old.lyrics_align, old.lyrics_blur), (LyricsMotion::Pulse, LyricsSize::Medium, LyricsAlign::Left, true));
        for motion in LyricsMotion::ALL {
            for size in LyricsSize::ALL {
                for align in LyricsAlign::ALL {
                    let prefs = Prefs { lyrics_motion: motion, lyrics_size: size, lyrics_align: align, lyrics_blur: false, ..Prefs::default() };
                    let mut ui = serde_json::Value::Null;
                    prefs.store(&mut ui);
                    // Saved in lower case, as the labels read.
                    assert_eq!(ui["native"]["lyrics_motion"], motion.label().to_lowercase());
                    assert_eq!(ui["native"]["lyrics_size"], size.label().to_lowercase());
                    assert_eq!(ui["native"]["lyrics_align"], align.label().to_lowercase());
                    assert_eq!(Prefs::from_ui(&ui), prefs);
                }
            }
        }
        assert_eq!(LyricsSize::ALL.map(|s| s.of(20.0)), [16.0, 20.0, 25.0]);
    }

    #[test]
    fn settings_from_before_colour_options_get_the_old_look() {
        let p = Prefs::from_ui(&serde_json::json!({ "native": { "look": "glass", "pulse": false } }));
        assert_eq!(p.color_source, ColorSource::Album);
        assert_eq!(p.gradient_colors, GradientColors::Auto);
        assert_eq!((p.color_strength, p.blur, p.panel_opacity, p.flow_speed), (0.85, 0.5, 0.5, 1.0));
        assert_eq!(p.custom(), spotidwid_core::color::Rgb::ROSE);
        let p = Prefs { custom_color: "not a colour".into(), ..Prefs::default() };
        assert_eq!(p.custom(), spotidwid_core::color::Rgb::ROSE);
    }

    #[test]
    fn liquid_glass_from_before_0_7_1_gets_its_new_spectrum() {
        let liquid = PRESETS[0].styles;
        let old = |styles: Styles, saved_by_the_new: bool| {
            let mut prefs = Prefs::default();
            prefs.set_styles(styles);
            let mut ui = serde_json::Value::Null;
            prefs.store(&mut ui);
            if !saved_by_the_new {
                ui["native"].as_object_mut().unwrap().remove("viz_reaction").expect("it's always saved");
            }
            Prefs::from_ui(&ui).styles()
        };
        let glow = Styles { viz_style: VizStyle::Glow, ..liquid };
        assert_eq!(old(glow, false), liquid);
        // A mix of your own stays, and so does Glow once it has been picked again.
        let mix = Styles { seek_style: SeekStyle::Dots, ..glow };
        assert_eq!(old(mix, false), mix);
        assert_eq!(old(glow, true), glow);
    }

    #[test]
    fn settings_from_before_the_new_spectrum_styles_still_load() {
        let load = |v: Option<serde_json::Value>| {
            let mut native = serde_json::json!({ "look": "clean", "seek_style": "dots" });
            if let Some(v) = v {
                native["viz_style"] = v;
            }
            Prefs::from_ui(&serde_json::json!({ "native": native }))
        };
        // Saved before the spectrum had a style, or with one of the first three.
        assert_eq!(load(None).viz_style, VizStyle::Wave);
        assert_eq!(load(Some(serde_json::json!("bars"))).viz_style, VizStyle::Bars);
        assert_eq!(load(Some(serde_json::json!("mirror"))).viz_style, VizStyle::Mirror);
        // A style from a newer version: the default, and the other settings are kept.
        let newer = load(Some(serde_json::json!("sparkles")));
        assert_eq!(newer.viz_style, VizStyle::Wave);
        assert_eq!((newer.look, newer.seek_style), (Look::Clean, SeekStyle::Dots));
        for style in VizStyle::ALL {
            let mut ui = serde_json::Value::Null;
            Prefs { viz_style: style, ..Prefs::default() }.store(&mut ui);
            assert_eq!(Prefs::from_ui(&ui).viz_style, style);
        }
        assert_eq!(serde_json::to_value(VizStyle::Radial).unwrap(), "radial");
    }

    #[test]
    fn the_bass_stays_in_the_middle_unless_moved() {
        let old = serde_json::json!({ "native": { "visualiser_style": "bars" } });
        assert_eq!(Prefs::from_ui(&old).visualiser_bass, BassAt::Middle);
        let mut ui = serde_json::Value::Null;
        Prefs { visualiser_bass: BassAt::Left, ..Prefs::default() }.store(&mut ui);
        assert_eq!(ui["native"]["visualiser_bass"], "left");
        assert_eq!(Prefs::from_ui(&ui).visualiser_bass, BassAt::Left);
    }

    #[test]
    fn choices_from_a_newer_version_fall_back_one_by_one() {
        let newer = serde_json::json!({ "native": {
            "look": "holo", "background": "lava", "performance": "ultra", "motion": "bouncy", "visualiser": "above",
            "visualiser_style": "plasma", "color_source": "wallpaper", "gradient_colors": "five",
            "seek_style": "ribbon", "viz_style": "sparkles", "cover_style": "spinning",
            "cover_change": "shatter", "visualiser_bass": "top",
            "lyrics_motion": "karaoke", "lyrics_size": "huge", "lyrics_align": "right",
            "blur": 0.8, "remaining_time": true, "custom_color": "#123456",
        } });
        let prefs = Prefs::from_ui(&newer);
        let fresh = Prefs::default();
        assert_eq!(
            (prefs.look, prefs.performance, prefs.motion, prefs.visualiser, prefs.visualiser_style),
            (fresh.look, fresh.performance, fresh.motion, fresh.visualiser, fresh.visualiser_style)
        );
        assert_eq!(
            (prefs.color_source, prefs.gradient_colors, prefs.seek_style, prefs.background),
            (fresh.color_source, fresh.gradient_colors, fresh.seek_style, fresh.background)
        );
        assert_eq!(
            (prefs.viz_style, prefs.cover_style, prefs.cover_change, prefs.visualiser_bass),
            (fresh.viz_style, fresh.cover_style, fresh.cover_change, fresh.visualiser_bass)
        );
        assert_eq!((prefs.lyrics_motion, prefs.lyrics_size, prefs.lyrics_align), (fresh.lyrics_motion, fresh.lyrics_size, fresh.lyrics_align));
        // Everything this version understands is kept.
        assert_eq!((prefs.blur, prefs.remaining_time, prefs.custom_color.as_str()), (0.8, true, "#123456"));
    }

    #[test]
    fn how_the_visualisers_take_the_music_is_kept() {
        // From before there was a choice: as it was meant to look.
        let old = Prefs::from_ui(&serde_json::json!({ "native": { "look": "glass" } }));
        assert_eq!((old.viz_reaction, old.viz_beat, old.viz_colours, old.viz_soft), (Reaction::Normal, true, true, true));
        let mut ui = serde_json::json!({});
        Prefs { viz_reaction: Reaction::Calm, viz_beat: false, viz_colours: false, ..Prefs::default() }.store(&mut ui);
        assert_eq!(ui["native"]["viz_reaction"], "calm");
        let back = Prefs::from_ui(&ui);
        assert_eq!((back.viz_reaction, back.viz_beat, back.viz_colours), (Reaction::Calm, false, false));
        assert_eq!((old.viz_sensitivity, old.viz_light, old.pulse_strength, old.viz_wild, old.wild_sensitivity, old.wild_colours), (1.0, 1.0, 1.0, false, 1.0, 1.0));
        Prefs { viz_sensitivity: 1.5, viz_light: 0.5, pulse_strength: 1.75, viz_wild: true, wild_sensitivity: 1.6, wild_colours: 0.4, ..Prefs::default() }.store(&mut ui);
        let back = Prefs::from_ui(&ui);
        assert_eq!((back.viz_sensitivity, back.viz_light, back.pulse_strength, back.viz_wild, back.wild_sensitivity, back.wild_colours), (1.5, 0.5, 1.75, true, 1.6, 0.4));
        assert!(!old.viz_custom);
        Prefs { viz_custom: true, viz_blur: 0.6, viz_seen: 1.4, ..Prefs::default() }.store(&mut ui);
        let back = Prefs::from_ui(&ui);
        assert_eq!((back.viz_custom, back.viz_blur, back.viz_seen), (true, 0.6, 1.4));
        // Lighting up is off until it's chosen.
        assert_eq!((old.viz_light_high, old.viz_light_bass, old.viz_light_up), (false, false, 1.0));
        Prefs { viz_light_high: true, viz_light_bass: true, viz_light_up: 1.7, ..Prefs::default() }.store(&mut ui);
        let back = Prefs::from_ui(&ui);
        assert_eq!((back.viz_light_high, back.viz_light_bass, back.viz_light_up), (true, true, 1.7));
        // One that a newer version saved.
        let newer = Prefs::from_ui(&serde_json::json!({ "native": { "viz_reaction": "wild", "viz_beat": false } }));
        assert_eq!((newer.viz_reaction, newer.viz_beat), (Reaction::Normal, false));
    }

    #[test]
    fn settings_from_before_visualiser_styles_load_as_liquid() {
        let old = serde_json::json!({ "native": { "visualiser": "front", "viz_style": "bars" } });
        let prefs = Prefs::from_ui(&old);
        assert_eq!(prefs.visualiser_style, VisualiserStyle::Liquid);
        // The rest of the old settings are kept, not reset.
        assert_eq!(prefs.visualiser, Visualiser::Front);
        assert_eq!(prefs.viz_style, VizStyle::Bars);
        let mut ui = serde_json::Value::Null;
        Prefs { visualiser_style: VisualiserStyle::Spectrum, ..Prefs::default() }.store(&mut ui);
        assert_eq!(ui["native"]["visualiser_style"], "spectrum");
        assert_eq!(Prefs::from_ui(&ui).visualiser_style, VisualiserStyle::Spectrum);
    }

    #[test]
    fn pop_out_player_is_remembered() {
        let mut ui = serde_json::Value::Null;
        let widget = WidgetPrefs { position: Some((1200.0, 64.0)), pinned: false, drawer: true, tab: DrawerTab::Lyrics };
        Prefs { widget, ..Prefs::default() }.store(&mut ui);
        assert_eq!(ui["native"]["widget"]["tab"], "lyrics");
        assert_eq!(Prefs::from_ui(&ui).widget, widget);
        // Settings saved before the pop-out player existed get its defaults.
        let mut old = ui.clone();
        old["native"].as_object_mut().unwrap().remove("widget");
        assert_eq!(Prefs::from_ui(&old).widget, WidgetPrefs::default());
        assert!(WidgetPrefs::default().pinned);
    }
}
