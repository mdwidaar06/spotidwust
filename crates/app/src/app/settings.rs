//! Settings: which tab is open, and what its controls change.
use crate::designs::{self, Shelf};
use super::milk::Mlk;
use super::panel::LyricsView;
use super::{App, Message, Page};
use crate::prefs::{
    self, BassAt, Liveliness, ColorSource, CoverChange, CoverStyle, GradientColors, BarButton, Corners, Design, FrameRate, InterfaceSize, Look, LyricsAlign, LyricsMotion, LyricsSize, Motion, OwnFont, Performance, Prefs, Reaction, SeekStyle, Shade, Styles, TextWeight, Typeface, Visualiser, VisualiserStyle, WindowButtons,
};
use iced::widget::scrollable::Viewport;
use iced::widget::operation::{self as op, AbsoluteOffset};
use iced::{window, Task};
use crate::logo::Logo;
use crate::ui::picker::Hsv;
use crate::ui::typeface;
use spotidwid_core::color::Rgb;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Look,
    Colours,
    Text,
    Sound,
    Player,
    Visualisers,
    Lyrics,
    App,
}

/// Rows that stay folded away until asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fold {
    Look,
    Colours,
    Player,
    /// How the spectrum bursts in loud parts.
    Bursts,
    /// How the visualisers light up and move.
    Lights,
    Milk,
}

impl Tab {
    /// How it looks, then the music, then the app itself.
    pub const ALL: [Tab; 8] = [Tab::Look, Tab::Colours, Tab::Text, Tab::Sound, Tab::Player, Tab::Visualisers, Tab::Lyrics, Tab::App];

    /// Whether another kind of tab begins here: the list has a gap before it.
    pub fn begins(self) -> bool {
        matches!(self, Tab::Sound | Tab::App)
    }

    /// Where it starts on the page.
    pub fn place(self) -> iced::widget::Id {
        iced::widget::Id::new(match self {
            Tab::Look => "part-look",
            Tab::Colours => "part-colours",
            Tab::Text => "part-text",
            Tab::Sound => "part-sound",
            Tab::Player => "part-player",
            Tab::Visualisers => "part-visualisers",
            Tab::Lyrics => "part-lyrics",
            Tab::App => "part-app",
        })
    }

    /// What is in there, in a few words.
    pub fn about(self) -> &'static str {
        match self {
            Tab::Look => "The design, light or dark, themes, and the app's logo.",
            Tab::Colours => "Colours from the cover, or your own.",
            Tab::Text => "How large the text is, and its font.",
            Tab::Sound => "Where the music plays, how good it is, and the equalizer.",
            Tab::Player => "The player bar, the big cover, and the small players.",
            Tab::Visualisers => "Everything that moves with the music.",
            Tab::Lyrics => "How the words move, and their timing.",
            Tab::App => "The window, how light it runs, updates, and your account.",
        }
    }

    pub fn icon(self) -> crate::ui::icons::Icon {
        use crate::ui::icons::Icon;
        match self {
            Tab::Look => Icon::Paintbrush,
            Tab::Colours => Icon::Palette,
            Tab::Text => Icon::Type,
            Tab::Player => Icon::SquarePlay,
            Tab::Visualisers => Icon::AudioLines,
            Tab::Lyrics => Icon::MicVocal,
            Tab::Sound => Icon::Speaker,
            Tab::App => Icon::AppWindow,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Tab::Look => "Look",
            Tab::Colours => "Colours",
            Tab::Text => "Text",
            Tab::Player => "Player",
            Tab::Visualisers => "Visualisers",
            Tab::Lyrics => "Lyrics",
            Tab::Sound => "Sound",
            Tab::App => "App",
        }
    }
}

/// The list of fonts in Settings, for scrolling it back to the top.
pub fn font_list_id() -> iced::widget::Id {
    iced::widget::Id::new("settings-fonts")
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

/// The fonts to choose from: read when the list is opened, not before.
#[derive(Debug, Default)]
pub struct Fonts {
    /// The families installed on the computer.
    pub installed: Vec<String>,
    /// The font files brought in.
    pub imported: Vec<String>,
    /// What is typed in the field to find one.
    pub find: String,
    /// How far the list is scrolled, in px.
    pub offset: f32,
}

impl Fonts {
    /// The installed families that match what is typed.
    pub fn found(&self) -> impl Iterator<Item = &String> {
        let find = self.find.trim().to_lowercase();
        self.installed.iter().filter(move |name| find.is_empty() || name.to_lowercase().contains(&find))
    }
}

/// The page's own state.
#[derive(Debug, Default)]
pub struct State {
    /// The tab that is open.
    /// The part of the page that is read: the last one that starts in its upper third.
    pub tab: Tab,
    /// The page goes to a tab that was pressed, or is where that took it: the
    /// tab stays lit even if the page ends before it could get to the top.
    pub jump: Option<Jump>,
    /// The parts that are on screen.
    pub seen: Vec<Tab>,
    /// The folds that are open.
    pub folds: Vec<Fold>,
    /// The one that is opening (true) or closing, and since when.
    pub folding: Option<(Fold, bool, Instant)>,
    /// What is typed in the field that finds a setting.
    pub find: String,
    /// What is typed in the colour field so far.
    pub colour: Option<String>,
    /// The colour being changed in the palette of yours that is in use.
    pub editing: Option<Editing>,
    /// The folder of themes that is open (none: the one with what's in use),
    /// and the design of yours that was chosen or saved last.
    pub shelf: Option<Shelf>,
    pub design: Option<u32>,
    /// The list of fonts to choose your own from, while it is open.
    pub fonts: Option<Fonts>,
    /// The lyrics that show what the Lyrics tab's settings do.
    pub sample: Sample,
}

impl State {
    /// Whether a tab's finer rows are unfolded.
    pub fn open(&self, fold: Fold) -> bool {
        self.folds.contains(&fold)
    }

    /// Whether something of that part is on screen.
    pub fn sees(&self, tab: Tab) -> bool {
        self.seen.contains(&tab)
    }

    /// The page shows this now: `tops` are where the parts start.
    fn reads(&mut self, view: PageView, tops: &[Option<f32>]) {
        let parts: Vec<(Tab, f32)> = Tab::ALL.into_iter().zip(tops).filter_map(|(tab, top)| Some((tab, (*top)?))).collect();
        // While settings are looked for there are none.
        if parts.is_empty() {
            return;
        }
        let ends = |i: usize| parts.get(i + 1).map_or(f32::INFINITY, |p| p.1);
        self.seen = (parts.iter().enumerate()).filter(|(i, p)| p.1 < view.y + view.height && ends(*i) > view.y + 1.0).map(|(_, p)| p.0).collect();
        match self.jump {
            Some(Jump::Going) => self.jump = Some(Jump::There(view.y)),
            Some(Jump::There(y)) if (y - view.y).abs() < 2.0 => {}
            _ => {
                self.jump = None;
                let end = view.y > 0.0 && view.y + view.height >= view.all - 2.0;
                let line = if end { f32::INFINITY } else { view.y + view.height / 3.0 };
                self.tab = parts.iter().rev().find(|p| p.1 <= line).map_or(parts[0].0, |p| p.0);
            }
        }
    }

    /// Its rows show: it's open, or not quite closed yet.
    pub fn shows(&self, fold: Fold) -> bool {
        self.open(fold) || self.folding.is_some_and(|(f, ..)| f == fold)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Jump {
    Going,
    /// Scrolled to there.
    There(f32),
}

/// How far the page is scrolled, how much of it shows, and how long it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageView {
    pub y: f32,
    pub height: f32,
    pub all: f32,
}

#[derive(Debug, Clone)]
pub enum Set {
    /// Where the parts of the page start, for what it shows.
    Parts(PageView, Vec<Option<f32>>),
    Tab(Tab),
    /// Unfold or fold a tab's finer rows.
    Fold(Fold, bool),
    /// The rows of the last one are open, or closed.
    Folded,
    /// What is typed to find a setting; then the one chosen: its tab, its
    /// fold opened, and its name there.
    Find(String),
    Found(Tab, Option<Fold>, &'static str),
    /// Where that setting is: it's scrolled there.
    GoTo(Option<f32>),
    Corners(Corners),
    Logo(Logo),
    PanelTint(f32),
    /// Show or leave out a button of the player bar.
    BarButton(BarButton, bool),
    /// The buttons of the player bar all back.
    ResetBar,
    /// A theme, or your own mix again.
    Styles(Styles),
    Surprise,
    /// A folder of themes to look into.
    Shelf(Shelf),
    /// Designs of your own: save how it looks now, use one, and change the one chosen.
    DesignSave,
    DesignUse(u32),
    DesignName(String),
    DesignMove(Option<u32>),
    DesignUpdate,
    DesignDelete,
    FolderNew,
    /// About the folder that is open.
    FolderName(String),
    FolderDelete,
    Shade(Shade),
    Design(Design),
    WindowButtons(WindowButtons),
    BarText(crate::prefs::BarText),
    BarLength(crate::prefs::BarLength),
    BarPaused(bool),
    BarClick(crate::prefs::BarClick),
    Look(Look),
    Typeface(Typeface),
    /// A font of your own in place of the typeface.
    Font(OwnFont),
    /// The list of fonts to choose from, open or closed.
    FontList(bool),
    FontFind(String),
    FontScrolled(f32),
    /// Choose a font file to bring in; then the file chosen, if one was.
    FontImport,
    FontPicked(Option<std::path::PathBuf>),
    /// Delete a font file that was brought in.
    FontRemove(String),
    TextWeight(TextWeight),
    InterfaceSize(InterfaceSize),
    /// A typeface for the lyrics alone (none: the interface's).
    LyricsTypeface(Option<Typeface>),
    /// Font, weight and sizes back to where they start.
    ResetText,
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
    /// In the full-screen view: soft behind the words, and light on them.
    LyricsHaze(bool),
    LyricsShine(bool),
    LyricsFrom(LyricsFrom),
    /// Word by word, where the times are known.
    LyricsWords(bool),
    /// The Lyrics tab's own lyrics go on from this many ms.
    Sample(u32),
    Performance(Performance),
    Motion(Motion),
    Pulse(bool),
    Reaction(Reaction),
    /// How lively it is with a slider of its own.
    Lively(f32),
    BeatLight(bool),
    LightHigh(bool),
    LightBass(bool),
    LightUp(f32),
    /// Behind the app: blurred, clear, or (none of both) as set.
    SoftVisualiser(Option<bool>),
    VizBlur(f32),
    NowShows(crate::prefs::NowShows),
    VizSeen(f32),
    Sensitivity(f32),
    MusicLight(f32),
    PulseStrength(f32),
    WildSensitivity(f32),
    WildColours(f32),
    Wild(bool),
    MovingColours(bool),
    FrameRate(FrameRate),
    /// What can be set of MilkDrop, here as well as in its own bar.
    Milk(Mlk),
    AlbumColors(bool),
    PageColors(bool),
    /// Colours from the album or your own.
    ColorSource(ColorSource),
    /// Whether they follow the song playing.
    FollowAlbum(bool),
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
    /// The lyrics this many ms later (below 0: earlier).
    LyricsLater(f32),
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

/// How far the lyrics can be moved either way, in ms.
pub const MOST_LATER: f32 = 3000.0;

/// To the nearest tenth of a second, as far as they can be moved.
fn later(ms: f32) -> i32 {
    ((ms / 100.0).round() * 100.0).clamp(-MOST_LATER, MOST_LATER) as i32
}

impl App {
    fn open_tab(&mut self, tab: Tab) {
        self.settings.find.clear();
        self.settings.tab = tab;
        self.settings.sample = Sample::default();
        self.settings.jump = Some(Jump::Going);
    }

    /// The page was scrolled, or laid out anew.
    pub(super) fn settings_scrolled(&self, viewport: Viewport) -> Task<Message> {
        let view = PageView { y: viewport.absolute_offset().y, height: viewport.bounds().height, all: viewport.content_bounds().height };
        crate::ui::probe::places(Page::Settings.scroll_id(), Tab::ALL.map(Tab::place).to_vec()).map(move |tops| Set::Parts(view, tops).into())
    }

    pub(super) fn settings_update(&mut self, set: Set) -> Task<Message> {
        // What decides where the lines of lyrics are.
        let laid_out = |p: &Prefs| (p.typeface, p.lyrics_motion, p.lyrics_size, p.lyrics_align, p.font.clone(), p.text_weight, p.lyrics_typeface);
        let before = laid_out(&self.prefs);
        let scale = self.interface_scale();
        match set {
            Set::Tab(tab) => {
                self.open_tab(tab);
                // With the results of a search gone, the page is laid out first.
                let list = Page::Settings.scroll_id();
                let ready = crate::ui::probe::scroll_area(list.clone()).discard();
                return ready.chain(crate::ui::probe::place(list, tab.place()).map(|y| Set::GoTo(y.map(|y| y + 60.0)).into()));
            }
            Set::Parts(view, tops) => {
                self.settings.reads(view, &tops);
                return Task::none();
            }
            Set::Fold(fold, open) => {
                self.settings.folds.retain(|f| *f != fold);
                if open {
                    self.settings.folds.push(fold);
                }
                self.settings.folding = self.motion_on().then(|| (fold, open, Instant::now()));
                return Task::none();
            }
            Set::Folded => {
                self.settings.folding = None;
                return Task::none();
            }
            Set::Find(find) => {
                self.settings.find = find.chars().take(40).collect();
                return op::scroll_to(Page::Settings.scroll_id(), AbsoluteOffset { x: 0.0, y: 0.0 });
            }
            Set::Found(tab, fold, name) => {
                self.open_tab(tab);
                if let Some(fold) = fold.filter(|f| !self.settings.folds.contains(f)) {
                    self.settings.folds.push(fold);
                }
                let list = Page::Settings.scroll_id();
                let top = op::scroll_to(list.clone(), AbsoluteOffset { x: 0.0, y: 0.0 });
                return top.chain(crate::ui::probe::place(list, name.into()).map(|y| Set::GoTo(y).into()));
            }
            Set::GoTo(None) => return Task::none(),
            // With what is above it still in sight.
            Set::GoTo(Some(y)) => return op::scroll_to(Page::Settings.scroll_id(), AbsoluteOffset { x: 0.0, y: (y - 60.0).max(0.0) }),
            Set::Corners(corners) => self.prefs.corners = corners,
            Set::Logo(logo) => {
                self.prefs.logo = logo;
                crate::logo::choose(logo);
                if let Some(tray) = &self.tray {
                    tray.set_logo(logo);
                }
                // Windows gets drawings for its own sizes, the others one that it makes smaller.
                #[cfg(windows)]
                {
                    crate::platform::icon::sharpen(self.hwnd);
                    self.save_prefs();
                    return self.widget.id.map_or(Task::none(), |id| window::run(id, |w| crate::platform::icon::sharpen(super::hwnd_of(w))).discard());
                }
                #[cfg(not(windows))]
                {
                    self.save_prefs();
                    let windows = [self.window, self.widget.id].into_iter().flatten();
                    return Task::batch(windows.filter_map(|id| Some(window::set_icon(id, crate::platform::icon::picture()?))));
                }
            }
            Set::PanelTint(tint) => self.prefs.panel_tint = tint.clamp(0.0, 1.0),
            Set::BarButton(button, show) => {
                self.prefs.bar_hidden.retain(|b| *b != button);
                if !show {
                    self.prefs.bar_hidden.push(button);
                }
            }
            Set::ResetBar => self.prefs.bar_hidden.clear(),
            Set::Styles(styles) => {
                self.prefs.keep_mix();
                self.settings.design = None;
                self.prefs.set_styles(styles);
            }
            Set::Surprise => {
                self.prefs.keep_mix();
                let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_nanos() as u64);
                let styles = Styles::random(seed);
                self.prefs.surprise = Some(styles);
                self.prefs.set_styles(styles);
                (self.settings.shelf, self.settings.design) = (Some(Shelf::Yours), None);
            }
            Set::Shelf(shelf) => {
                self.settings.shelf = Some(shelf);
                return Task::none();
            }
            Set::DesignSave => {
                let folder = match self.settings.shelf.unwrap_or(self.prefs.shelf_in_use()) {
                    Shelf::Own(id) => Some(id),
                    _ => None,
                };
                let Some(id) = self.prefs.save_design(folder) else {
                    self.toast(format!("That's the most designs there is room for ({}). Delete one to save another.", designs::MOST));
                    return Task::none();
                };
                (self.settings.shelf, self.settings.design) = (Some(folder.map_or(Shelf::Yours, Shelf::Own)), Some(id));
            }
            Set::DesignUse(id) => {
                self.prefs.use_design(id);
                self.settings.design = Some(id);
                self.edit_slot(0);
                self.apply_colors();
            }
            Set::DesignName(name) => {
                let Some(design) = self.chosen_design() else { return Task::none() };
                design.name = designs::named(&name);
            }
            Set::DesignMove(folder) => {
                let Some(design) = self.chosen_design() else { return Task::none() };
                design.folder = folder;
                self.settings.shelf = Some(folder.map_or(Shelf::Yours, Shelf::Own));
            }
            Set::DesignUpdate => {
                let Some(id) = self.chosen_design().map(|d| d.id) else { return Task::none() };
                self.prefs.update_design(id);
            }
            Set::DesignDelete => {
                let Some(id) = self.chosen_design().map(|d| d.id) else { return Task::none() };
                self.prefs.designs.retain(|d| d.id != id);
                self.settings.design = None;
            }
            Set::FolderNew => {
                let Some(id) = self.prefs.add_folder() else {
                    self.toast(format!("That's the most folders there is room for ({}).", designs::FOLDERS_MOST));
                    return Task::none();
                };
                self.settings.shelf = Some(Shelf::Own(id));
            }
            Set::FolderName(name) => {
                let Some(Shelf::Own(id)) = self.settings.shelf.or(Some(self.prefs.shelf_in_use())) else { return Task::none() };
                // Typing may take what's in use elsewhere: this one stays open.
                self.settings.shelf = Some(Shelf::Own(id));
                if let Some(folder) = self.prefs.design_folders.iter_mut().find(|f| f.id == id) {
                    folder.name = designs::named(&name);
                }
            }
            Set::FolderDelete => {
                let Some(Shelf::Own(id)) = self.settings.shelf.or(Some(self.prefs.shelf_in_use())) else { return Task::none() };
                self.prefs.delete_folder(id);
                self.settings.shelf = Some(Shelf::Yours);
            }
            Set::Shade(shade) => {
                self.prefs.shade = shade;
                let asked = if shade == Shade::System { crate::platform::shade::now().map(Message::SystemShade) } else { Task::none() };
                return Task::batch([asked, self.restyle(), self.reshade()]);
            }
            Set::Design(design) => {
                self.prefs.design = design;
                return Task::batch([self.restyle(), self.reshade()]);
            }
            Set::WindowButtons(buttons) => {
                self.prefs.window_buttons = buttons;
                crate::platform::frame::set_maximize_button(self.maximize_button());
            }
            Set::BarText(text) => {
                self.prefs.menu_bar.text = text;
                self.say_in_menu_bar();
            }
            Set::BarLength(length) => {
                self.prefs.menu_bar.length = length;
                self.say_in_menu_bar();
            }
            Set::BarPaused(on) => {
                self.prefs.menu_bar.paused = on;
                self.say_in_menu_bar();
            }
            Set::BarClick(click) => self.prefs.menu_bar.click = click,
            Set::Look(look) => self.prefs.look = look,
            Set::Typeface(face) => {
                self.prefs.typeface = face;
                self.prefs.font = None;
                self.settings.fonts = None;
            }
            Set::Font(font) => self.prefs.font = Some(font),
            Set::FontList(open) => {
                let dir = typeface::folder(&self.core.config_dir);
                self.settings.fonts = open.then(|| Fonts { installed: typeface::installed(), imported: typeface::imported(&dir), ..Fonts::default() });
                return Task::none();
            }
            Set::FontFind(find) => {
                if let Some(fonts) = &mut self.settings.fonts {
                    fonts.find = find.chars().take(40).collect();
                    fonts.offset = 0.0;
                }
                return op::scroll_to(font_list_id(), AbsoluteOffset { x: 0.0, y: 0.0 });
            }
            Set::FontScrolled(offset) => {
                if let Some(fonts) = &mut self.settings.fonts {
                    fonts.offset = offset;
                }
                return Task::none();
            }
            Set::FontImport => {
                let pick = async {
                    let file = rfd::AsyncFileDialog::new().set_title("Choose a font file").add_filter("Fonts", &typeface::KINDS).pick_file().await?;
                    Some(file.path().to_path_buf())
                };
                return Task::perform(pick, |path| Set::FontPicked(path).into());
            }
            Set::FontPicked(path) => {
                let Some(path) = path else { return Task::none() };
                let dir = typeface::folder(&self.core.config_dir);
                match typeface::import(&path, &dir) {
                    Ok(file) => {
                        if let Some(fonts) = &mut self.settings.fonts {
                            fonts.imported = typeface::imported(&dir);
                        }
                        self.prefs.font = Some(OwnFont::Imported(file));
                    }
                    Err(problem) => {
                        self.toast(problem.words());
                        return Task::none();
                    }
                }
            }
            Set::FontRemove(file) => {
                let dir = typeface::folder(&self.core.config_dir);
                if self.prefs.font == Some(OwnFont::Imported(file.clone())) {
                    self.prefs.font = None;
                    self.apply_fonts();
                }
                typeface::remove(&dir, &file);
                if let Some(fonts) = &mut self.settings.fonts {
                    fonts.imported = typeface::imported(&dir);
                }
            }
            Set::TextWeight(weight) => self.prefs.text_weight = weight,
            Set::InterfaceSize(size) => self.prefs.interface_size = size,
            Set::LyricsTypeface(face) => self.prefs.lyrics_typeface = face,
            Set::ResetText => {
                let start = Prefs::default();
                let p = &mut self.prefs;
                (p.typeface, p.font, p.text_weight, p.interface_size, p.lyrics_typeface) = (start.typeface, start.font, start.text_weight, start.interface_size, start.lyrics_typeface);
                self.settings.fonts = None;
            }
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
            Set::LyricsHaze(on) => self.prefs.lyrics_haze = on,
            Set::LyricsShine(on) => self.prefs.lyrics_shine = on,
            Set::LyricsFrom(from) => {
                let saved = self.set_core(|s| s.lyrics_source = from.label().to_lowercase());
                // Look for this song's again, there.
                self.panel.lyrics = LyricsView::default();
                return Task::batch([saved, self.panel_follow_song()]);
            }
            Set::LyricsWords(on) => {
                let saved = self.set_core(|s| s.lyrics_words = on);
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
            Set::Pulse(on) => self.prefs.pulse = on,
            Set::Wild(on) => self.prefs.viz_wild = on,
            Set::Reaction(reaction) => {
                // The slider starts from what was chosen until now.
                if reaction == Reaction::Custom && self.prefs.viz_reaction != Reaction::Custom {
                    self.prefs.viz_lively = self.prefs.liveliness().0;
                }
                self.prefs.viz_reaction = reaction;
            }
            Set::BeatLight(on) => self.prefs.viz_beat = on,
            Set::LightHigh(on) => self.prefs.viz_light_high = on,
            Set::LightBass(on) => self.prefs.viz_light_bass = on,
            Set::SoftVisualiser(soft) => {
                self.prefs.viz_custom = soft.is_none();
                self.prefs.viz_soft = soft.unwrap_or(self.prefs.viz_soft);
            }
            Set::MovingColours(on) => self.prefs.viz_colours = on,
            Set::FrameRate(rate) => self.prefs.frame_rate = rate,
            Set::NowShows(shows) => return self.panel_update(super::panel::Pnl::Shows(shows)),
            Set::Milk(message) => return self.milk_update(message),
            Set::AlbumColors(on) => self.prefs.album_colors = on,
            Set::PageColors(on) => self.prefs.page_colors = on,
            // Off, it goes back to the palette or the colour used before.
            Set::FollowAlbum(on) => {
                let own = if self.prefs.palette.is_empty() { ColorSource::Custom } else { ColorSource::Palette };
                return self.settings_update(Set::ColorSource(if on { ColorSource::Album } else { own }));
            }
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
            Set::ColorStrength(_) | Set::Blur(_) | Set::PanelOpacity(_) | Set::FlowSpeed(_) | Set::Sensitivity(_) | Set::MusicLight(_) | Set::PulseStrength(_) | Set::WildSensitivity(_) | Set::WildColours(_) | Set::LightUp(_) | Set::VizBlur(_) | Set::VizSeen(_) | Set::Lively(_) => {
                match set {
                    Set::ColorStrength(v) => self.prefs.color_strength = v.clamp(0.0, 1.0),
                    Set::Blur(v) => self.prefs.blur = v.clamp(0.0, 1.0),
                    Set::PanelOpacity(v) => self.prefs.panel_opacity = v.clamp(0.15, 0.95),
                    // In steps of 5 %, so that 100 % is easy to find again.
                    Set::Sensitivity(v) => self.prefs.viz_sensitivity = ((v * 20.0).round() / 20.0).clamp(0.2, 2.0),
                    Set::MusicLight(v) => self.prefs.viz_light = ((v * 20.0).round() / 20.0).clamp(0.0, 2.0),
                    Set::PulseStrength(v) => self.prefs.pulse_strength = ((v * 20.0).round() / 20.0).clamp(0.0, 2.0),
                    Set::WildSensitivity(v) => self.prefs.wild_sensitivity = ((v * 20.0).round() / 20.0).clamp(0.0, 2.0),
                    Set::WildColours(v) => self.prefs.wild_colours = ((v * 20.0).round() / 20.0).clamp(0.0, 2.0),
                    Set::LightUp(v) => self.prefs.viz_light_up = ((v * 20.0).round() / 20.0).clamp(0.0, 2.0),
                    Set::VizBlur(v) => self.prefs.viz_blur = ((v * 20.0).round() / 20.0).clamp(0.0, 1.0),
                    Set::VizSeen(v) => self.prefs.viz_seen = ((v * 20.0).round() / 20.0).clamp(0.1, 2.0),
                    Set::Lively(v) => self.prefs.viz_lively = ((v * 20.0).round() / 20.0).clamp(0.0, Liveliness::MOST),
                    Set::FlowSpeed(v) => self.prefs.flow_speed = v.clamp(0.0, 2.0),
                    _ => {}
                }
                self.sync_scene();
                return Task::none();
            }
            Set::LyricsLater(ms) => {
                self.prefs.lyrics_later = later(ms);
                self.lyrics_retime();
                self.recentre_lyrics(false);
                return Task::none();
            }
            Set::Save => {}
            Set::ResetFine => {
                let start = Prefs::default();
                let p = &mut self.prefs;
                (p.blur, p.panel_opacity, p.flow_speed, p.panel_tint, p.corners) = (start.blur, start.panel_opacity, start.flow_speed, start.panel_tint, start.corners);
            }
            Set::CloseToTray(on) => return self.set_core(|s| s.close_to_tray = on),
            Set::Notifications(on) => return self.set_core(|s| s.notifications = on),
            Set::AutoUpdates(on) => return self.set_auto_updates(on),
            Set::SidebarCollapsed(collapsed) => {
                self.prefs.sidebar_collapsed = collapsed;
                self.sidebar_peek = false;
            }
        }
        let restyled = Task::batch([self.restyle(), self.rescaled(scale)]);
        // A font that has just been chosen says at once what it can't do.
        if self.prefs.font.is_some() && self.prefs.font != before.4 {
            let applied = typeface::applied();
            if !applied.found {
                self.toast("That font isn't there any more, so the typeface is used.");
            } else if !applied.latin {
                self.toast("That font has no Latin letters. Those are set in your computer's font.");
            }
        }
        if laid_out(&self.prefs) != before {
            self.lyrics_restyle();
        }
        restyled
    }

    /// The design of yours that was chosen or saved last, or the one in use.
    fn chosen_design(&mut self) -> Option<&mut designs::Saved> {
        let id = self.settings.design.or(self.prefs.design_in_use().map(|d| d.id))?;
        self.prefs.designs.iter_mut().find(|d| d.id == id)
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
        self.apply_fonts();
        self.sync_scene();
        let covers = self.covers_rescaled();
        let player = self.player.clone();
        // On Windows 11 the window itself has corners too.
        let corners = match self.window.filter(|_| !self.mini.open) {
            Some(id) => super::mini::square_corners(id, self.prefs.corners == Corners::Square),
            None => Task::none(),
        };
        Task::batch([covers, corners, self.after_player_change(&player)])
    }

    /// Sets the interface in the fonts Settings asks for.
    fn apply_fonts(&mut self) -> typeface::Applied {
        typeface::apply(typeface::Wanted::of(&self.prefs, &typeface::folder(&self.core.config_dir)))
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
    fn the_lyrics_move_in_tenths_of_a_second() {
        assert_eq!([0.0, 49.0, -260.0, 1234.0, 9000.0, -9000.0].map(later), [0, 0, -300, 1200, 3000, -3000]);
    }

    #[test]
    fn the_lyrics_source_is_saved_as_the_core_reads_it() {
        assert_eq!(LyricsFrom::ALL.map(|from| from.label().to_lowercase()), ["auto", "spotify", "lrclib", "off"]);
        assert!(LyricsFrom::ALL.into_iter().all(|from| LyricsFrom::saved(&from.label().to_lowercase()) == from));
        assert_eq!(LyricsFrom::saved("genius"), LyricsFrom::Auto);
        assert_eq!(LyricsFrom::saved(&spotidwid_core::config::Settings::default().lyrics_source), LyricsFrom::Auto);
    }

    #[test]
    fn the_tab_that_is_read_is_lit() {
        let mut s = State::default();
        // Eight parts of 500 px each; the last is cut short by the end of the page.
        let tops: Vec<Option<f32>> = (0..8).map(|i| Some(i as f32 * 500.0)).collect();
        let at = |y: f32| PageView { y, height: 600.0, all: 3700.0 };
        for (y, tab) in [(0.0, Tab::ALL[0]), (290.0, Tab::ALL[0]), (310.0, Tab::ALL[1]), (1500.0, Tab::ALL[3]), (3100.0, Tab::App)] {
            s.reads(at(y), &tops);
            assert_eq!(s.tab, tab, "{y}");
        }
        s.reads(at(450.0), &tops);
        assert_eq!(s.seen, Tab::ALL[..3], "a bit of the first, all of the second and the start of the third");
        // Pressed, a tab stays lit where the page had to stop, until it's scrolled on.
        (s.tab, s.jump) = (Tab::ALL[6], Some(Jump::Going));
        s.reads(at(3100.0), &tops);
        s.reads(at(3100.0), &tops);
        assert_eq!(s.tab, Tab::ALL[6]);
        s.reads(at(1500.0), &tops);
        assert_eq!((s.tab, s.jump), (Tab::ALL[3], None));
        // While looking for a setting there are no parts.
        s.reads(at(0.0), &[None; 8]);
        assert_eq!(s.tab, Tab::ALL[3]);
    }
}
