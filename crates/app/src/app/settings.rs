//! Settings: which tab is open, and what its controls change.
use super::panel::LyricsView;
use super::{App, Message, Page};
use crate::prefs::{
    self, BassAt, ColorSource, CoverChange, CoverStyle, GradientColors, Look, LyricsAlign, LyricsMotion, LyricsSize, Motion, Performance, Prefs, SeekStyle, Styles, Typeface, Visualiser, VisualiserStyle,
};
use iced::widget::operation::{self as op, AbsoluteOffset};
use iced::Task;
use crate::ui::picker::Hsv;
use spotidwid_core::color::Rgb;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Look,
    Colours,
    Player,
    Lyrics,
    Sound,
    App,
}

impl Tab {
    pub const ALL: [Tab; 6] = [Tab::Look, Tab::Colours, Tab::Player, Tab::Lyrics, Tab::Sound, Tab::App];
    pub fn label(self) -> &'static str {
        match self {
            Tab::Look => "Look",
            Tab::Colours => "Colours",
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

/// The colour of a palette that is being changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Editing {
    /// Which of the palette's colours.
    pub slot: usize,
    /// It, as the picker holds it.
    pub hsv: Hsv,
    /// What is typed in its code field so far.
    pub code: Option<String>,
}

/// The page's own state.
#[derive(Debug, Default)]
pub struct State {
    pub tab: Tab,
    /// The rows for fine-tuning the look are unfolded.
    pub fine: bool,
    /// What is typed in the colour field so far.
    pub colour: Option<String>,
    /// The colour being changed in the palette of yours that is in use.
    pub editing: Option<Editing>,
    /// The lyrics that show what the Lyrics tab's settings do.
    pub sample: Sample,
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
    /// A palette: one that comes with the app, or one of yours (its key).
    Palette(String),
    /// A palette of your own, starting from the colours in use.
    PaletteNew,
    /// Which of its colours to change.
    PaletteSlot(usize),
    /// The picker moved (applied live, saved by `Save` on release).
    PalettePick(Hsv),
    /// Typing in the code field (applied as soon as it's a whole colour).
    PaletteCode(String),
    PaletteName(String),
    PaletteDelete,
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
    /// Look for new versions by itself.
    AutoUpdates(bool),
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
                self.prefs.keep_mix();
                self.prefs.set_styles(styles);
            }
            Set::Surprise => {
                self.prefs.keep_mix();
                let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_nanos() as u64);
                let styles = Styles::random(seed);
                self.prefs.surprise = Some(styles);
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
                self.settings.editing = None;
                self.apply_colors();
            }
            Set::Palette(key) => {
                self.prefs.palette = key;
                self.prefs.color_source = ColorSource::Palette;
                self.edit_slot(0);
                self.apply_colors();
            }
            Set::PaletteNew => {
                if self.prefs.add_palette(self.colours_now()).is_none() {
                    self.toast(format!("That's the most palettes there is room for ({}). Delete one to make another.", prefs::PALETTES_MOST));
                    return Task::none();
                }
                self.edit_slot(0);
                self.apply_colors();
            }
            Set::PaletteSlot(slot) => {
                self.edit_slot(slot);
                return Task::none();
            }
            Set::PalettePick(hsv) => {
                let Some(slot) = self.settings.editing.as_ref().map(|e| e.slot) else { return Task::none() };
                self.settings.editing = Some(Editing { slot, hsv, code: None });
                self.palette_color(slot, hsv.rgb());
                // Saved when the knob is let go.
                return Task::none();
            }
            Set::PaletteCode(text) => {
                let Some(editing) = self.settings.editing.as_mut() else { return Task::none() };
                let slot = editing.slot;
                editing.code = Some(text.chars().take(7).collect());
                match Rgb::parse(&text) {
                    Some(c) => {
                        editing.hsv = editing.hsv.following(c);
                        self.palette_color(slot, c);
                    }
                    None => return Task::none(),
                }
            }
            Set::PaletteName(name) => match self.prefs.own_palette() {
                Some(i) => self.prefs.palettes[i].name = name.chars().take(prefs::PALETTE_NAME).collect(),
                None => return Task::none(),
            },
            Set::PaletteDelete => {
                self.prefs.delete_palette();
                self.settings.editing = None;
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
                (p.blur, p.panel_opacity, p.flow_speed) = (start.blur, start.panel_opacity, start.flow_speed);
            }
            Set::CloseToTray(on) => return self.set_core(|s| s.close_to_tray = on),
            Set::Notifications(on) => return self.set_core(|s| s.notifications = on),
            Set::AutoUpdates(on) => return self.set_auto_updates(on),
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

    /// Points the palette editor at one of the colours of the palette in
    /// use, if that is one of yours.
    fn edit_slot(&mut self, slot: usize) {
        let slot = slot.min(prefs::BUTTONS);
        self.settings.editing = self.prefs.own_palette().map(|i| {
            let now = self.prefs.palettes[i].colours()[slot];
            // The hue the picker was at stays, if this colour has none.
            let hsv = self.settings.editing.as_ref().map_or(Hsv::of(now), |e| e.hsv.following(now));
            Editing { slot, hsv, code: None }
        });
    }

    /// Changes one colour of the palette in use, and shows it.
    fn palette_color(&mut self, slot: usize, c: Rgb) {
        if let Some(i) = self.prefs.own_palette() {
            self.prefs.palettes[i].colours[slot.min(prefs::BUTTONS)] = c.hex();
            self.apply_colors();
        }
    }

    /// The colours in use, as a palette: what a new one starts from.
    fn colours_now(&self) -> prefs::Colours {
        if let Some(colours) = self.prefs.colours() {
            return colours;
        }
        let [a, b, c] = self.backdrop_colors();
        let accent = crate::ui::theme::accent();
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        [a, b, c, Rgb(byte(accent.r), byte(accent.g), byte(accent.b))]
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

    #[test]
    fn the_lyrics_source_is_saved_as_the_core_reads_it() {
        assert_eq!(LyricsFrom::ALL.map(|from| from.label().to_lowercase()), ["auto", "spotify", "lrclib", "off"]);
        assert!(LyricsFrom::ALL.into_iter().all(|from| LyricsFrom::saved(&from.label().to_lowercase()) == from));
        assert_eq!(LyricsFrom::saved("genius"), LyricsFrom::Auto);
        assert_eq!(LyricsFrom::saved(&spotidwid_core::config::Settings::default().lyrics_source), LyricsFrom::Auto);
    }
}
