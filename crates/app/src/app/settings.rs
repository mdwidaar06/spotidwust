//! Settings: which tab is open, and what its controls change.
use super::panel::LyricsView;
use super::{App, Message, Page};
use crate::prefs::{
    self, BassAt, ColorSource, CoverChange, CoverStyle, GradientColors, Look, LyricsAlign, LyricsMotion, LyricsSize, Motion, Performance, Prefs, SeekStyle, Styles, Typeface, Visualiser, VisualiserStyle,
};
use iced::widget::operation::{self as op, AbsoluteOffset};
use iced::Task;
use spotidwid_core::color::Rgb;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Look,
    Player,
    Lyrics,
    Sound,
    App,
}

impl Tab {
    pub const ALL: [Tab; 5] = [Tab::Look, Tab::Player, Tab::Lyrics, Tab::Sound, Tab::App];
    pub fn label(self) -> &'static str {
        match self {
            Tab::Look => "Look",
            Tab::Player => "Player",
            Tab::Lyrics => "Lyrics",
            Tab::Sound => "Sound",
            Tab::App => "App",
        }
    }
}

/// Where lyrics come from: `lyrics_source` in the core's settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LyricsFrom {
    /// Spotify, then LRCLIB.
    Auto,
    Spotify,
    Lrclib,
    Off,
}

impl LyricsFrom {
    pub const ALL: [LyricsFrom; 4] = [LyricsFrom::Auto, LyricsFrom::Spotify, LyricsFrom::Lrclib, LyricsFrom::Off];
    pub fn label(self) -> &'static str {
        match self {
            LyricsFrom::Auto => "Auto",
            LyricsFrom::Spotify => "Spotify",
            LyricsFrom::Lrclib => "LRCLIB",
            LyricsFrom::Off => "Off",
        }
    }
    /// The one saved as `name`: the label in lower case.
    pub fn saved(name: &str) -> Self {
        Self::ALL.into_iter().find(|from| from.label().eq_ignore_ascii_case(name)).unwrap_or(LyricsFrom::Auto)
    }
}

/// Where the lyrics on the Lyrics tab are: at `ms` since `since`.
#[derive(Debug, Clone, Copy)]
pub struct Sample {
    pub ms: u32,
    pub since: Instant,
}

impl Default for Sample {
    fn default() -> Self {
        Sample { ms: 0, since: Instant::now() }
    }
}

/// The page's own state.
#[derive(Debug, Default)]
pub struct State {
    pub tab: Tab,
    /// The rows for fine-tuning the look are unfolded.
    pub fine: bool,
    /// What is typed in the colour field so far.
    pub colour: Option<String>,
    /// The lyrics that show what the Lyrics tab's settings do.
    pub sample: Sample,
    /// The last mix from "Surprise me", which isn't worth keeping as yours.
    surprise: Option<Styles>,
}

impl State {
    /// A mix someone made: not a theme, and not one that "Surprise me" made.
    fn worth_keeping(&self, styles: &Styles) -> bool {
        styles.preset().is_none() && self.surprise != Some(*styles)
    }
}

#[derive(Debug, Clone)]
pub enum Set {
    Tab(Tab),
    Fine(bool),
    /// A theme, or your own mix again.
    Styles(Styles),
    Surprise,
    Look(Look),
    Typeface(Typeface),
    Background(prefs::Background),
    Visualiser(Visualiser),
    VisualiserStyle(VisualiserStyle),
    Bass(BassAt),
    SeekStyle(SeekStyle),
    /// The big cover flat or tilted, and how it changes with the song.
    CoverStyle(CoverStyle),
    CoverChange(CoverChange),
    LyricsMotion(LyricsMotion),
    LyricsSize(LyricsSize),
    LyricsAlign(LyricsAlign),
    LyricsBlur(bool),
    LyricsFrom(LyricsFrom),
    /// The Lyrics tab's own lyrics go on from this many ms.
    Sample(u32),
    Performance(Performance),
    Motion(Motion),
    Pulse(bool),
    AlbumColors(bool),
    /// Colours from the album or your own.
    ColorSource(ColorSource),
    /// A swatch was picked: #rrggbb.
    Color(String),
    /// Typing in the colour field (applied as soon as it's a whole colour).
    ColorDraft(String),
    GradientColors(GradientColors),
    /// Sliders: applied live while dragging, saved by `Save` on release.
    ColorStrength(f32),
    Blur(f32),
    PanelOpacity(f32),
    FlowSpeed(f32),
    Save,
    /// The sliders back to where they start.
    ResetFine,
    CloseToTray(bool),
    Notifications(bool),
    /// Your Library collapsed to icons and covers, or open.
    SidebarCollapsed(bool),
}

impl From<Set> for Message {
    fn from(set: Set) -> Self {
        Message::Set(set)
    }
}

impl App {
    pub(super) fn settings_update(&mut self, set: Set) -> Task<Message> {
        // What decides where the lines of lyrics are.
        let laid_out = |p: &Prefs| (p.typeface, p.lyrics_motion, p.lyrics_size, p.lyrics_align);
        let before = laid_out(&self.prefs);
        match set {
            Set::Tab(tab) => {
                self.settings.tab = tab;
                self.settings.sample = Sample::default();
                return op::scroll_to(Page::Settings.scroll_id(), AbsoluteOffset { x: 0.0, y: 0.0 });
            }
            Set::Fine(open) => {
                self.settings.fine = open;
                return Task::none();
            }
            Set::Styles(styles) => {
                self.keep_mix();
                self.prefs.set_styles(styles);
            }
            Set::Surprise => {
                self.keep_mix();
                let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_nanos() as u64);
                let styles = Styles::random(seed);
                self.settings.surprise = Some(styles);
                self.prefs.set_styles(styles);
            }
            Set::Look(look) => self.prefs.look = look,
            Set::Typeface(face) => self.prefs.typeface = face,
            Set::Background(background) => self.prefs.background = background,
            Set::Visualiser(place) => self.prefs.visualiser = place,
            Set::VisualiserStyle(style) => self.prefs.visualiser_style = style,
            Set::Bass(at) => self.prefs.visualiser_bass = at,
            Set::SeekStyle(style) => self.prefs.seek_style = style,
            Set::CoverStyle(style) => self.prefs.cover_style = style,
            Set::CoverChange(change) => self.prefs.cover_change = change,
            Set::LyricsMotion(motion) => self.prefs.lyrics_motion = motion,
            Set::LyricsSize(size) => self.prefs.lyrics_size = size,
            Set::LyricsAlign(align) => self.prefs.lyrics_align = align,
            Set::LyricsBlur(on) => self.prefs.lyrics_blur = on,
            Set::LyricsFrom(from) => {
                let saved = self.set_core(|s| s.lyrics_source = from.label().to_lowercase());
                // Look for this song's again, there.
                self.panel.lyrics = LyricsView::default();
                return Task::batch([saved, self.panel_follow_song()]);
            }
            Set::Sample(ms) => {
                self.settings.sample = Sample { ms, since: Instant::now() };
                return Task::none();
            }
            Set::Performance(p) => self.prefs.performance = p,
            Set::Motion(motion) => {
                self.prefs.motion = motion;
                if !self.motion_on() {
                    let targets: Vec<f32> = self.motion.springs().map(|s| s.target).collect();
                    for (s, t) in self.motion.springs().zip(targets) {
                        s.snap(t);
                    }
                    return Task::batch([self.restyle(), self.widget_settle()]);
                }
            }
            Set::Pulse(on) => {
                self.prefs.pulse = on;
                if !on {
                    self.scene.bass = 0.0;
                }
            }
            Set::AlbumColors(on) => self.prefs.album_colors = on,
            Set::ColorSource(source) => {
                self.prefs.color_source = source;
                self.apply_colors();
            }
            Set::Color(hex) => {
                self.settings.colour = None;
                self.own_color(&hex);
            }
            Set::ColorDraft(text) => {
                // A whole colour applies at once; anything else waits.
                self.own_color(&text);
                self.settings.colour = Some(text.chars().take(7).collect());
            }
            Set::GradientColors(n) => {
                self.prefs.gradient_colors = n;
                self.apply_colors();
            }
            Set::ColorStrength(_) | Set::Blur(_) | Set::PanelOpacity(_) | Set::FlowSpeed(_) => {
                match set {
                    Set::ColorStrength(v) => self.prefs.color_strength = v.clamp(0.0, 1.0),
                    Set::Blur(v) => self.prefs.blur = v.clamp(0.0, 1.0),
                    Set::PanelOpacity(v) => self.prefs.panel_opacity = v.clamp(0.15, 0.95),
                    Set::FlowSpeed(v) => self.prefs.flow_speed = v.clamp(0.0, 2.0),
                    _ => {}
                }
                self.sync_scene();
                return Task::none();
            }
            Set::Save => {}
            Set::ResetFine => {
                let start = Prefs::default();
                let p = &mut self.prefs;
                (p.color_strength, p.blur, p.panel_opacity, p.flow_speed) = (start.color_strength, start.blur, start.panel_opacity, start.flow_speed);
            }
            Set::CloseToTray(on) => return self.set_core(|s| s.close_to_tray = on),
            Set::Notifications(on) => return self.set_core(|s| s.notifications = on),
            Set::SidebarCollapsed(collapsed) => {
                self.prefs.sidebar_collapsed = collapsed;
                self.sidebar_peek = false;
            }
        }
        let restyled = self.restyle();
        if laid_out(&self.prefs) == before {
            return restyled;
        }
        Task::batch([restyled, self.lyrics_restyle()])
    }

    /// Before a theme replaces them: remembers styles of your own.
    fn keep_mix(&mut self) {
        let now = self.prefs.styles();
        if self.settings.worth_keeping(&now) {
            self.prefs.mine = Some(now);
        }
    }

    fn own_color(&mut self, hex: &str) {
        if let Some(c) = Rgb::parse(hex) {
            self.prefs.custom_color = c.hex();
            self.prefs.color_source = ColorSource::Custom;
            self.apply_colors();
        }
    }

    /// A setting changed: saves it, and brings everything it shows in to line.
    fn restyle(&mut self) -> Task<Message> {
        self.save_prefs();
        crate::ui::typeface::apply(self.prefs.typeface);
        self.sync_scene();
        let player = self.player.clone();
        self.after_player_change(&player)
    }

    fn set_core(&mut self, change: impl FnOnce(&mut spotidwid_core::config::Settings)) -> Task<Message> {
        if let Err(e) = self.core.update_settings(change) {
            self.toast(e.to_string());
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::PRESETS;

    #[test]
    fn the_lyrics_source_is_saved_as_the_core_reads_it() {
        assert_eq!(LyricsFrom::ALL.map(|from| from.label().to_lowercase()), ["auto", "spotify", "lrclib", "off"]);
        assert!(LyricsFrom::ALL.into_iter().all(|from| LyricsFrom::saved(&from.label().to_lowercase()) == from));
        assert_eq!(LyricsFrom::saved("genius"), LyricsFrom::Auto);
        assert_eq!(LyricsFrom::saved(&spotidwid_core::config::Settings::default().lyrics_source), LyricsFrom::Auto);
    }

    #[test]
    fn a_theme_only_replaces_a_mix_after_keeping_it() {
        let mut state = State::default();
        assert!(!state.worth_keeping(&PRESETS[2].styles), "themes are always there");
        let mix = Styles { look: Look::Clean, ..PRESETS[2].styles };
        assert!(state.worth_keeping(&mix));
        // A surprise replaced by the next one doesn't push out your own mix,
        // unless you changed something about it.
        state.surprise = Some(mix);
        assert!(!state.worth_keeping(&mix));
        assert!(state.worth_keeping(&Styles { seek_style: SeekStyle::Dots, ..mix }));
    }
}
