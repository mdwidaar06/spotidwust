//! Settings: which tab is open, and what its controls change.
use super::{App, Message, Page};
use crate::prefs::{self, BassAt, ColorSource, CoverChange, CoverStyle, GradientColors, Look, Motion, Performance, Prefs, SeekStyle, Styles, Typeface, Visualiser, VisualiserStyle};
use iced::widget::operation::{self as op, AbsoluteOffset};
use iced::Task;
use spotidwid_core::color::Rgb;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Look,
    Player,
    Sound,
    App,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Look, Tab::Player, Tab::Sound, Tab::App];
    pub fn label(self) -> &'static str {
        match self {
            Tab::Look => "Look",
            Tab::Player => "Player",
            Tab::Sound => "Sound",
            Tab::App => "App",
        }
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
        match set {
            Set::Tab(tab) => {
                self.settings.tab = tab;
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
        self.restyle()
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
