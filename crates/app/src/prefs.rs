//! Interface preferences of the native app, kept inside settings.json under
//! `ui.native` (the core keeps `ui` as free-form JSON for the interface).
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Performance {
    /// No glass blur, no hue drift, visualisers off: lowest CPU and GPU.
    Low,
    #[default]
    Balanced,
    /// More blur taps, smoother hue drift and 60 fps visualisers.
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
    /// Blur taps per glass sample.
    pub fn taps(self) -> u32 {
        match self {
            Performance::Low => 0,
            Performance::Balanced => 12,
            Performance::Rich => 20,
        }
    }
    /// Visualiser frames per second (0: off).
    pub fn viz_fps(self) -> u64 {
        match self {
            Performance::Low => 0,
            Performance::Balanced => 30,
            Performance::Rich => 60,
        }
    }
    /// How often the background hue moves (None: never).
    pub fn drift_ms(self) -> Option<u64> {
        match self {
            Performance::Low => None,
            Performance::Balanced => Some(1000),
            Performance::Rich => Some(250),
        }
    }
}

/// The overall look. Both share one layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    /// Translucent panels, liquid glass on floating pieces.
    #[default]
    Glass,
    /// Flat opaque surfaces and 1 px dividers; no glass at all.
    Clean,
}

impl Look {
    pub const ALL: [Look; 2] = [Look::Glass, Look::Clean];
    pub fn label(self) -> &'static str {
        match self {
            Look::Glass => "Glass",
            Look::Clean => "Clean",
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
}

impl ColorSource {
    pub const ALL: [ColorSource; 2] = [ColorSource::Album, ColorSource::Custom];
    pub fn label(self) -> &'static str {
        match self {
            ColorSource::Album => "Album",
            ColorSource::Custom => "Custom",
        }
    }
}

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
    /// A liquid surface.
    #[default]
    Liquid,
    /// Rounded bars.
    Bars,
    /// A glowing analyser line.
    Spectrum,
}

impl VisualiserStyle {
    pub const ALL: [VisualiserStyle; 3] = [VisualiserStyle::Liquid, VisualiserStyle::Bars, VisualiserStyle::Spectrum];
    pub fn label(self) -> &'static str {
        match self {
            VisualiserStyle::Liquid => "Liquid",
            VisualiserStyle::Bars => "Bars",
            VisualiserStyle::Spectrum => "Spectrum",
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

/// Older settings saved the visualiser as a switch: on meant behind the bar.
fn visualiser_compat<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Visualiser, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Switch(bool),
        Choice(Visualiser),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Saved::deserialize(d)? {
        Saved::Switch(true) => Visualiser::Behind,
        Saved::Switch(false) => Visualiser::Off,
        Saved::Choice(v) => v,
        Saved::Other(_) => Visualiser::default(),
    })
}

/// Older settings saved motion as a switch: on meant "unless the system
/// asks for reduced motion".
fn motion_compat<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Motion, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Switch(bool),
        Choice(Motion),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Saved::deserialize(d)? {
        Saved::Switch(true) => Motion::System,
        Saved::Switch(false) => Motion::Off,
        Saved::Choice(m) => m,
        Saved::Other(_) => Motion::default(),
    })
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
    /// No waveform: a plain line.
    Line,
}

impl SeekStyle {
    pub const ALL: [SeekStyle; 4] = [SeekStyle::Wave, SeekStyle::Peaks, SeekStyle::Dots, SeekStyle::Line];
    pub fn label(self) -> &'static str {
        match self {
            SeekStyle::Wave => "Waveform",
            SeekStyle::Peaks => "Peaks",
            SeekStyle::Dots => "Dots",
            SeekStyle::Line => "Off",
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
    Bars,
    /// Bars over a faded reflection.
    Mirror,
    /// Mirrored, with a soft glow.
    #[default]
    Glow,
    /// An LED meter: columns of lit cells, with falling peak caps.
    Dots,
    /// A smooth filled curve with a glowing line along its top.
    Wave,
    /// Bars round a ring, the bass at the top.
    Radial,
}

impl VizStyle {
    pub const ALL: [VizStyle; 6] = [VizStyle::Bars, VizStyle::Mirror, VizStyle::Glow, VizStyle::Dots, VizStyle::Wave, VizStyle::Radial];
    pub fn label(self) -> &'static str {
        match self {
            VizStyle::Bars => "Bars",
            VizStyle::Mirror => "Mirrored",
            VizStyle::Glow => "Glow",
            VizStyle::Dots => "Dots",
            VizStyle::Wave => "Wave",
            VizStyle::Radial => "Radial",
        }
    }
}

/// A choice this version doesn't know (saved by a newer one) falls back to
/// the default rather than resetting every setting.
fn known_or_default<'de, D, T>(d: D) -> Result<T, D::Error>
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
    pub performance: Performance,
    /// Interface animation: follow the system, or always on or off.
    #[serde(deserialize_with = "motion_compat")]
    pub motion: Motion,
    /// The liquid visualiser: behind the player bar, in front of it, both or off.
    #[serde(deserialize_with = "visualiser_compat")]
    pub visualiser: Visualiser,
    /// How that visualiser looks: liquid, bars or a spectrum line.
    #[serde(deserialize_with = "known_or_default")]
    pub visualiser_style: VisualiserStyle,
    /// Where that visualiser puts the bass: in the middle or on the left.
    #[serde(deserialize_with = "known_or_default")]
    pub visualiser_bass: BassAt,
    /// The album gradient swells and brightens with the bass.
    pub pulse: bool,
    /// Accent and panels follow the colours of the album that's playing.
    pub album_colors: bool,
    /// The gradient (and accent) from the album's cover or a colour you choose.
    #[serde(deserialize_with = "known_or_default")]
    pub color_source: ColorSource,
    /// The colour you chose, as #rrggbb.
    pub custom_color: String,
    /// How many colours the gradient uses.
    #[serde(deserialize_with = "known_or_default")]
    pub gradient_colors: GradientColors,
    /// How strongly the gradient colours the window (0..1; Glass).
    pub color_strength: f32,
    /// How frosted floating glass is (0..1; 0.5 is the standard blur).
    pub blur: f32,
    /// How solid the panels are over the gradient (0.15..0.95; Glass).
    pub panel_opacity: f32,
    /// How fast the gradient flows (0..2; 1 is the standard speed).
    pub flow_speed: f32,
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
    /// The panel open on the right (none: closed). The queue, as in the Tauri app.
    pub panel: Option<Panel>,
    /// Your Library shrinks to icons and covers (Ctrl B).
    pub sidebar_collapsed: bool,
    /// The pop-out player (Ctrl Shift P).
    pub widget: WidgetPrefs,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            look: Look::Glass,
            performance: Performance::Balanced,
            motion: Motion::System,
            visualiser: Visualiser::Behind,
            visualiser_style: VisualiserStyle::Liquid,
            visualiser_bass: BassAt::Middle,
            pulse: true,
            album_colors: false,
            color_source: ColorSource::Album,
            custom_color: SWATCHES[0].to_string(),
            gradient_colors: GradientColors::Auto,
            color_strength: 0.85,
            blur: 0.5,
            panel_opacity: 0.5,
            flow_speed: 1.0,
            seek_style: SeekStyle::Wave,
            remaining_time: false,
            viz_style: VizStyle::Glow,
            cover_style: CoverStyle::Flat,
            cover_change: CoverChange::Fade,
            window: None,
            mini_scale: 2,
            mini_skin: None,
            last_page: None,
            scroll: HashMap::new(),
            volume_before_mute: 0.8,
            recent_searches: Vec::new(),
            panel: Some(Panel::Queue),
            sidebar_collapsed: false,
            widget: WidgetPrefs::default(),
        }
    }
}

impl Prefs {
    pub fn from_ui(ui: &serde_json::Value) -> Self {
        serde_json::from_value(ui["native"].clone()).unwrap_or_default()
    }

    /// The custom colour (the house rose if what's saved doesn't parse).
    pub fn custom(&self) -> spotidwid_core::color::Rgb {
        spotidwid_core::color::Rgb::parse(&self.custom_color).unwrap_or(spotidwid_core::color::Rgb::ROSE)
    }

    pub fn store(&self, ui: &mut serde_json::Value) {
        if !ui.is_object() {
            *ui = serde_json::Value::Object(Default::default());
        }
        ui["native"] = serde_json::to_value(self).unwrap_or_default();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_ui_json() {
        let mut ui = serde_json::json!({ "theme": "keep me" });
        let prefs = Prefs { performance: Performance::Rich, last_page: Some("liked".into()), panel: Some(Panel::NowPlaying), ..Prefs::default() };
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
    fn settings_from_before_the_new_spectrum_styles_still_load() {
        let load = |v: Option<serde_json::Value>| {
            let mut native = serde_json::json!({ "look": "clean", "seek_style": "dots" });
            if let Some(v) = v {
                native["viz_style"] = v;
            }
            Prefs::from_ui(&serde_json::json!({ "native": native }))
        };
        // Saved before the spectrum had a style, or with one of the first three.
        assert_eq!(load(None).viz_style, VizStyle::Glow);
        assert_eq!(load(Some(serde_json::json!("bars"))).viz_style, VizStyle::Bars);
        assert_eq!(load(Some(serde_json::json!("mirror"))).viz_style, VizStyle::Mirror);
        // A style from a newer version: the default, and the other settings are kept.
        let newer = load(Some(serde_json::json!("sparkles")));
        assert_eq!(newer.viz_style, VizStyle::Glow);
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
            "look": "holo", "performance": "ultra", "motion": "bouncy", "visualiser": "above",
            "visualiser_style": "plasma", "color_source": "wallpaper", "gradient_colors": "five",
            "seek_style": "ribbon", "viz_style": "sparkles", "cover_style": "spinning",
            "cover_change": "shatter", "visualiser_bass": "top",
            "blur": 0.8, "remaining_time": true, "custom_color": "#123456",
        } });
        let prefs = Prefs::from_ui(&newer);
        let fresh = Prefs::default();
        assert_eq!(
            (prefs.look, prefs.performance, prefs.motion, prefs.visualiser, prefs.visualiser_style),
            (fresh.look, fresh.performance, fresh.motion, fresh.visualiser, fresh.visualiser_style)
        );
        assert_eq!(
            (prefs.color_source, prefs.gradient_colors, prefs.seek_style),
            (fresh.color_source, fresh.gradient_colors, fresh.seek_style)
        );
        assert_eq!(
            (prefs.viz_style, prefs.cover_style, prefs.cover_change, prefs.visualiser_bass),
            (fresh.viz_style, fresh.cover_style, fresh.cover_change, fresh.visualiser_bass)
        );
        // Everything this version understands is kept.
        assert_eq!((prefs.blur, prefs.remaining_time, prefs.custom_color.as_str()), (0.8, true, "#123456"));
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
