//! MilkDrop, in the full-screen view and behind the whole app: which presets
//! there are, and which one plays. That is made when MilkDrop is to be seen,
//! and gone once it isn't. The show itself runs in `gfx::projector`.
//!
//! There are eight presets of our own, thousands from the pack that comes with
//! the app, and whatever `.milk` files are in the `milkdrop` folder next to
//! the settings.
use super::controls::PopoverKind;
use super::panel::Tab;
use super::{App, Message};
use crate::gfx::projector::Projector;
use crate::live;
use crate::prefs::{FrameRate, Performance, Sharpness, Shelf};
use crate::ui::theme;
use iced::widget::operation::{self as op, AbsoluteOffset};
use iced::{Size, Task};
use spotidwid_core::color::Rgb;
use spotidwid_core::milk::{Pack, Preset};
use std::cell::RefCell;
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

macro_rules! ours {
    ($($name:literal),*) => { [$(($name, include_str!(concat!("../../assets/milk/", $name, ".milk")))),*] };
}

/// Ours, from calm to wild.
const OURS: [(&str, &str); 8] = ours!["Slow Tide", "Northern Veil", "Ink and Gold", "Night Garden", "Halo", "Glass Rain", "Neon Canyon", "Solar Storm"];

/// "Cream of the Crop", packed by `core/examples/milk_pack.rs`. It's part of
/// the program's file: the system only reads the parts of it that are used.
static LIBRARY: &[u8] = include_bytes!("../../assets/milk/library.pack");

/// How the settings tell the pack's presets from files in the folder.
const PACKED: &str = "library:";

/// What is read of the folder at most: this many files, of this size, this deep.
const MOST_FILES: usize = 5000;
const LARGEST: u64 = 1 << 20;
const DEEPEST: usize = 5;

/// The choices for changing by itself, in seconds (0: never).
pub const EVERY: [u32; 4] = [0, 15, 30, 60];

/// No picture is larger than that, on whatever screen.
const MOST_PIXELS: f32 = 3840.0;

/// The height of the list's rows, in px.
pub const ROW: f32 = 44.0;

/// The longer side of the pictures behind the app, in pixels.
pub const BEHIND: f32 = 640.0;

/// How much of the list shows: less in low windows, so all of its card fits above the bar.
pub fn list_height(window: Size) -> f32 {
    (window.height - 348.0).clamp(ROW * 3.0, ROW * 9.5)
}

pub fn list_id() -> iced::widget::Id {
    iced::widget::Id::from("milkdrop-presets")
}

/// A preset from the folder.
#[derive(Debug, Clone, PartialEq)]
pub struct File {
    /// Its path inside the folder.
    path: String,
    /// It has shaders that want picture files, so it runs without them.
    simplified: bool,
}

fn stem(path: &str) -> &str {
    Path::new(path).file_stem().and_then(|stem| stem.to_str()).unwrap_or(path)
}

/// Every preset there is, by its number: ours, the pack's, the folder's.
pub struct Library {
    pack: Option<Pack>,
    folder: PathBuf,
    files: Vec<File>,
}

/// Where the preset of that number is.
enum Place<'a> {
    Ours(usize),
    Pack(&'a Pack, usize),
    File(&'a File),
}

impl Library {
    fn open(folder: PathBuf) -> Self {
        Self { pack: Pack::open(LIBRARY), folder, files: Vec::new() }
    }

    pub fn len(&self) -> usize {
        self.packed() + self.files.len()
    }

    /// How many there are without the folder's.
    fn packed(&self) -> usize {
        OURS.len() + self.pack.as_ref().map_or(0, Pack::len)
    }

    fn place(&self, preset: usize) -> Place<'_> {
        match &self.pack {
            _ if preset < OURS.len() => Place::Ours(preset),
            Some(pack) if preset < self.packed() => Place::Pack(pack, preset - OURS.len()),
            _ => Place::File(&self.files[preset - self.packed()]),
        }
    }

    /// Its whole name, usually with who made it: `Geiss - Bipolar`.
    pub fn name(&self, preset: usize) -> &str {
        match self.place(preset) {
            Place::Ours(i) => OURS[i].0,
            Place::Pack(pack, i) => pack.name(i),
            Place::File(file) => stem(&file.path),
        }
    }

    /// Its own name, and who made it if that's known.
    pub fn title(&self, preset: usize) -> (&str, Option<&str>) {
        let name = self.name(preset);
        match name.split_once(" - ").map(|(by, title)| (by.trim(), title.trim())) {
            Some((by, title)) if !by.is_empty() && !title.is_empty() => (title, Some(by)),
            _ => (name, matches!(self.place(preset), Place::Ours(_)).then_some("Spotidwid")),
        }
    }

    /// The folder it's in.
    pub fn folder(&self, preset: usize) -> &str {
        match self.place(preset) {
            Place::Ours(_) => "",
            Place::Pack(pack, i) => pack.folder(i),
            Place::File(file) => file.path.rsplit_once(['/', '\\']).map_or("", |(folder, _)| folder),
        }
    }

    pub fn simplified(&self, preset: usize) -> bool {
        matches!(self.place(preset), Place::File(file) if file.simplified)
    }

    /// What the settings call it.
    pub fn id(&self, preset: usize) -> String {
        match self.place(preset) {
            Place::Ours(i) => OURS[i].0.into(),
            Place::Pack(pack, i) => format!("{PACKED}{}/{}", pack.folder(i), pack.name(i)),
            Place::File(file) => file.path.clone(),
        }
    }

    fn find(&self, id: &str) -> Option<usize> {
        if let Some((folder, name)) = id.strip_prefix(PACKED).and_then(|inside| inside.rsplit_once('/')) {
            return self.pack.as_ref()?.find(folder, name).map(|i| OURS.len() + i);
        }
        let file = || self.files.iter().position(|file| file.path == id).map(|i| self.packed() + i);
        OURS.iter().position(|(name, _)| *name == id).or_else(file)
    }

    fn read(&self, preset: usize) -> Option<Preset> {
        match self.place(preset) {
            Place::Ours(i) => Preset::read(OURS[i].1.as_bytes()),
            Place::Pack(pack, i) => Preset::read(&pack.read(i)?),
            Place::File(file) => Preset::read(&std::fs::read(self.folder.join(&file.path)).ok()?),
        }
    }

    /// The shelves of the library: which presets can be picked together.
    pub fn shelves(&self) -> Vec<Shelf> {
        let themes = self.pack.iter().flat_map(Pack::themes).map(|theme| Shelf::Theme(theme.into()));
        let mut all = vec![Shelf::All, Shelf::Favourites, Shelf::Ours];
        all.extend((!self.files.is_empty()).then_some(Shelf::Yours));
        all.extend(themes);
        all
    }

    /// The presets on a shelf.
    fn on(&self, shelf: &Shelf, favourites: &[String]) -> Vec<usize> {
        match shelf {
            Shelf::All => (0..self.len()).collect(),
            Shelf::Favourites => {
                let mut found: Vec<_> = favourites.iter().filter_map(|id| self.find(id)).collect();
                found.sort_unstable();
                found.dedup();
                found
            }
            Shelf::Ours => (0..OURS.len()).collect(),
            Shelf::Yours => (self.packed()..self.len()).collect(),
            Shelf::Theme(theme) => self.pack.iter().flat_map(|pack| (0..pack.len()).filter(|i| pack.theme(*i) == theme)).map(|i| OURS.len() + i).collect(),
        }
    }

    /// Whether every one of the words, in lower case, is in its name or its folder's.
    fn matches(&self, preset: usize, words: &[String]) -> bool {
        let (name, folder) = (self.name(preset).to_lowercase(), self.folder(preset).to_lowercase());
        words.iter().all(|word| name.contains(word) || folder.contains(word))
    }
}

/// The presets in the folder and the folders inside it, by name.
fn look(folder: &Path) -> Vec<File> {
    let mut found = Vec::new();
    let mut folders = vec![(folder.to_path_buf(), 1)];
    while let Some((inside, depth)) = folders.pop() {
        for path in std::fs::read_dir(inside).into_iter().flatten().flatten().map(|file| file.path()) {
            let Ok(about) = std::fs::metadata(&path) else { continue };
            if about.is_dir() && depth < DEEPEST {
                folders.push((path, depth + 1));
            } else if about.is_file() && about.len() <= LARGEST && found.len() < MOST_FILES && path.extension().is_some_and(|kind| kind.eq_ignore_ascii_case("milk")) {
                let preset = std::fs::read(&path).ok().and_then(|bytes| Preset::read(&bytes));
                let path = path.strip_prefix(folder).unwrap_or(&path).to_string_lossy().into_owned();
                found.extend(preset.map(|preset| File { path, simplified: preset.simplified() }));
            }
        }
    }
    found.sort_by_cached_key(|file| stem(&file.path).to_lowercase());
    found
}

#[derive(Debug, Clone)]
pub enum Mlk {
    /// This many presets further, or back.
    Go(isize),
    /// The time of this one is up.
    Next,
    Pick(usize),
    Found(Vec<File>),
    /// Only the presets on this shelf, in the list and to go through.
    Shelf(Shelf),
    /// Finds presets in the list.
    Find(String),
    /// Makes it a favourite, or no longer.
    Favourite(usize),
    Every(u32),
    Shuffle(bool),
    /// Behind the whole app.
    Behind(bool),
    /// How strong it is there.
    Strength(f32),
    /// The app takes its colours from it.
    Colours(bool),
    Sharpness(Sharpness),
    FrameRate(FrameRate),
    /// The colours it has at the moment.
    Seen(Vec<Rgb>),
    /// Opens the folder for presets of your own.
    Folder,
    Scrolled(f32),
}

/// MilkDrop at work.
pub struct Milk {
    /// Shows the preset, by itself.
    pub projector: Rc<RefCell<Projector>>,
    pub library: Library,
    /// The preset that plays.
    pub now: usize,
    /// The way through the presets of the shelf, in their order or shuffled,
    /// and how far along it is. None: the one that plays isn't among them.
    order: Vec<usize>,
    at: Option<usize>,
    /// What the list shows of the shelf, narrowed down by `find`.
    pub list: Vec<usize>,
    pub find: String,
    /// The favourites, to mark them in the list.
    pub hearts: Vec<usize>,
    /// How far the open list is scrolled.
    pub offset: f32,
    /// The colours the app has from it, and those it had when last looked at.
    pub colours: Vec<Rgb>,
    seen: Vec<Rgb>,
}

impl Milk {
    /// Starts with `preset`, which is `now` in the library.
    fn new(preset: &Preset, library: Library, now: usize) -> Self {
        let projector = Rc::new(RefCell::new(Projector::new(preset)));
        Self { projector, library, now, order: Vec::new(), at: None, list: Vec::new(), find: String::new(), hearts: Vec::new(), offset: 0.0, colours: Vec::new(), seen: Vec::new() }
    }

    /// Goes through the presets of the chosen shelf from here on.
    fn arrange(&mut self, prefs: &crate::prefs::MilkPrefs) {
        self.hearts = self.library.on(&Shelf::Favourites, &prefs.favourites);
        self.order = self.library.on(&prefs.shelf, &prefs.favourites);
        if prefs.shuffle {
            let dice = RandomState::new();
            self.order.sort_by_cached_key(|i| dice.hash_one(i));
        }
        self.at = self.order.iter().position(|i| *i == self.now);
        self.narrow(prefs);
    }

    /// Fills the list with what is looked for.
    fn narrow(&mut self, prefs: &crate::prefs::MilkPrefs) {
        let words: Vec<_> = self.find.to_lowercase().split_whitespace().map(String::from).collect();
        self.list = self.library.on(&prefs.shelf, &prefs.favourites);
        if !words.is_empty() {
            self.list.retain(|i| self.library.matches(*i, &words));
        }
    }

    /// Whether the app should change to the colours `seen` now: only once
    /// they've lasted, and not while its main colour is still among them.
    fn takes(&mut self, seen: Vec<Rgb>) -> bool {
        let Some(main) = seen.first().copied() else { return false };
        let near = |a: &Rgb, b: &Rgb| a.0.abs_diff(b.0) as u32 + a.1.abs_diff(b.1) as u32 + a.2.abs_diff(b.2) as u32 <= 110;
        let lasted = self.colours.is_empty() || self.seen.iter().any(|c| near(c, &main));
        let kept = self.colours.first().is_some_and(|own| seen.iter().any(|c| near(own, c)));
        self.seen = seen;
        if lasted && !kept {
            self.colours.clone_from(&self.seen);
        }
        lasted && !kept
    }

    /// The preset `by` further along; the first (or last) if this one isn't on the shelf.
    fn along(&mut self, by: isize) -> Option<usize> {
        let count = self.order.len() as isize;
        if count == 0 {
            return None;
        }
        let from = self.at.map_or(if by > 0 { -1 } else { 0 }, |at| at as isize);
        let at = (from + by).rem_euclid(count) as usize;
        self.at = Some(at);
        Some(self.order[at])
    }
}

impl App {
    /// MilkDrop is to be seen in the full-screen view.
    pub fn milk_full(&self) -> bool {
        self.panel.full && self.panel.tab == Tab::MilkDrop
    }

    /// MilkDrop moves behind the whole app: where that is chosen, and nothing speaks against it.
    pub fn milk_behind(&self) -> bool {
        self.prefs.milk.behind && self.prefs.performance.visuals() && self.motion_on() && !self.mini.open && !self.in_tray && !theme::software()
    }

    /// Makes MilkDrop as it's to be seen, with the preset it had last, and lets go of it once it isn't.
    pub(super) fn sync_milk(&mut self) -> Task<Message> {
        let wanted = self.milk_full() && !theme::software() || self.milk_behind();
        if self.panel.milk.is_some() || !wanted {
            // The full-screen view first sinks out of sight.
            if !wanted && (self.panel.full || self.motion.full.settled()) {
                // The app gets its own colours back.
                if self.panel.milk.take().is_some_and(|milk| !milk.colours.is_empty()) {
                    self.apply_colors();
                }
            }
            return Task::none();
        }
        let mut library = Library::open(self.core.config_dir.join("milkdrop"));
        let last = &self.prefs.milk.preset;
        if library.find(last).is_none() && !last.is_empty() && !last.starts_with(PACKED) {
            // One from the folder, which is looked through later.
            library.files.push(File { path: last.clone(), simplified: false });
        }
        let last = library.find(last).unwrap_or(0);
        let Some((now, preset)) = [last, 0].into_iter().find_map(|i| Some((i, library.read(i)?))) else { return Task::none() };
        let mut milk = Milk::new(&preset, library, now);
        milk.arrange(&self.prefs.milk);
        self.panel.milk = Some(milk);
        self.milk_look()
    }

    /// The list opens, at the preset that plays, and has what is in the folder now.
    pub(super) fn milk_list(&mut self) -> Task<Message> {
        let Some(milk) = &mut self.panel.milk else { return Task::none() };
        milk.find.clear();
        milk.narrow(&self.prefs.milk);
        Task::batch([self.milk_show(), self.milk_look()])
    }

    /// Scrolls the list to the preset that plays, or to its top.
    fn milk_show(&mut self) -> Task<Message> {
        let height = list_height(self.window_size);
        let Some(milk) = &mut self.panel.milk else { return Task::none() };
        let below = milk.list.len() as f32 * ROW - height;
        let row = milk.list.iter().position(|i| *i == milk.now).unwrap_or(0);
        milk.offset = ((row as f32 + 0.5) * ROW - height / 2.0).min(below).max(0.0);
        op::scroll_to(list_id(), AbsoluteOffset { x: 0.0, y: milk.offset })
    }

    /// Looks through the folder, in the background.
    fn milk_look(&self) -> Task<Message> {
        let folder = self.core.config_dir.join("milkdrop");
        Task::perform(async move { tokio::task::spawn_blocking(move || look(&folder)).await.unwrap_or_default() }, |found| Message::Milk(Mlk::Found(found)))
    }

    /// After how many seconds of music the next preset comes, if it does: not
    /// while someone looks through the list.
    pub fn milk_every(&self) -> Option<f32> {
        let choosing = self.ctl.popover.as_ref().is_some_and(|open| open.kind == PopoverKind::Presets);
        (self.prefs.milk.every > 0 && !choosing).then_some(self.prefs.milk.every as f32)
    }

    pub(super) fn milk_update(&mut self, message: Mlk) -> Task<Message> {
        let prefs = &mut self.prefs.milk;
        let milk = self.panel.milk.as_mut();
        match message {
            Mlk::Go(by) => {
                self.milk_go(by);
                self.save_prefs();
            }
            // Only saved as the app closes: writing a file could make the fade stutter.
            Mlk::Next => self.milk_go(1),
            Mlk::Pick(preset) => {
                if let Some(milk) = milk {
                    milk.at = milk.order.iter().position(|i| *i == preset);
                    self.milk_play(preset);
                    self.save_prefs();
                }
            }
            Mlk::Found(found) => {
                if let Some(milk) = milk.filter(|milk| milk.library.files != found) {
                    let now = milk.library.id(milk.now);
                    milk.library.files = found;
                    milk.now = milk.library.find(&now).unwrap_or(0);
                    milk.arrange(prefs);
                }
            }
            Mlk::Shelf(shelf) => {
                prefs.shelf = shelf;
                if let Some(milk) = milk {
                    milk.arrange(prefs);
                }
                self.save_prefs();
                return self.milk_show();
            }
            Mlk::Find(words) => {
                if let Some(milk) = milk {
                    milk.find = words;
                    milk.narrow(prefs);
                }
                return self.milk_show();
            }
            Mlk::Favourite(preset) => {
                if let Some(milk) = milk {
                    let id = milk.library.id(preset);
                    match prefs.favourites.iter().position(|other| *other == id) {
                        Some(at) => drop(prefs.favourites.remove(at)),
                        None => prefs.favourites.push(id),
                    }
                    if prefs.shelf == Shelf::Favourites {
                        milk.arrange(prefs);
                    } else {
                        milk.hearts = milk.library.on(&Shelf::Favourites, &prefs.favourites);
                    }
                    self.save_prefs();
                }
            }
            Mlk::Every(seconds) => {
                prefs.every = seconds;
                if let Some(milk) = milk {
                    milk.projector.borrow_mut().count_anew();
                }
                self.save_prefs();
            }
            Mlk::Shuffle(shuffle) => {
                prefs.shuffle = shuffle;
                if let Some(milk) = milk {
                    milk.arrange(prefs);
                }
                self.save_prefs();
            }
            Mlk::Behind(on) => {
                prefs.behind = on;
                self.save_prefs();
            }
            // Saved as the slider is let go.
            Mlk::Strength(strength) => prefs.strength = ((strength * 20.0).round() / 20.0).clamp(0.0, 1.0),
            Mlk::Sharpness(sharpness) => {
                prefs.sharpness = sharpness;
                self.save_prefs();
            }
            Mlk::FrameRate(rate) => {
                prefs.frame_rate = rate;
                self.save_prefs();
            }
            Mlk::Colours(on) => {
                prefs.colours = on;
                if let Some(milk) = milk {
                    milk.colours.clear();
                    milk.seen.clear();
                }
                self.save_prefs();
                self.apply_colors();
            }
            Mlk::Seen(colours) => {
                if prefs.colours && milk.is_some_and(|milk| milk.takes(colours)) {
                    self.apply_colors();
                }
            }
            Mlk::Folder => {
                self.ctl.popover = None;
                let folder = self.core.config_dir.join("milkdrop");
                if std::fs::create_dir_all(&folder).and_then(|()| open::that_detached(&folder)).is_err() {
                    self.toast(format!("Couldn't open {}", folder.display()));
                }
            }
            Mlk::Scrolled(offset) => {
                if let Some(milk) = milk {
                    milk.offset = offset;
                }
            }
        }
        Task::none()
    }

    /// Changes to the preset that is `by` further along.
    fn milk_go(&mut self, by: isize) {
        if let Some(preset) = self.panel.milk.as_mut().and_then(|milk| milk.along(by)) {
            self.milk_play(preset);
        }
    }

    fn milk_play(&mut self, preset: usize) {
        let Some(milk) = &mut self.panel.milk else { return };
        milk.now = preset;
        match milk.library.read(preset) {
            Some(read) => {
                milk.projector.borrow_mut().change(&read);
                self.prefs.milk.preset = milk.library.id(preset);
            }
            None => {
                let name = milk.library.name(preset).to_string();
                self.toast(format!("Couldn't read the preset \"{name}\""));
            }
        }
    }

    /// How long each picture lasts, where MilkDrop has a frame rate of its own.
    pub fn milk_each(&self) -> Option<Duration> {
        let rate = Some(self.prefs.milk.frame_rate).filter(|rate| *rate != FrameRate::Auto)?;
        Some(live::lasting(rate.pictures(self.prefs.performance, true), self.screen_rate()))
    }

    /// How long a picture behind the app lasts at least: 30 a second are
    /// enough there, unless more were asked for.
    pub fn milk_behind_each(&self) -> Duration {
        if let Some(own) = self.milk_each() {
            return own;
        }
        let rate = match self.prefs.frame_rate {
            FrameRate::Auto | FrameRate::Thirty => 30.0,
            _ => 60.0,
        };
        Duration::from_secs_f32(1.0 / rate)
    }

    /// The colours the app takes from MilkDrop, if it does.
    pub fn milk_colours(&self) -> Option<&[Rgb]> {
        self.panel.milk.as_ref().map(|milk| &milk.colours[..]).filter(|colours| !colours.is_empty())
    }

    /// The longer side of the pictures in the full-screen view, or behind the
    /// app, in pixels. Never more than the window has.
    pub fn milk_longest(&self, behind: bool) -> f32 {
        if let Some(asked) = self.prefs.milk.sharpness.longest() {
            let shown = self.window_size.width.max(self.window_size.height) * self.interface_scale() * self.mini.os_scale();
            return asked.min(shown).clamp(64.0, MOST_PIXELS);
        }
        if behind {
            return BEHIND;
        }
        match self.prefs.performance {
            Performance::Low => 512.0,
            Performance::Balanced => 768.0,
            Performance::Rich => 1024.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spotidwid_core::milk::{Show, Sound};

    #[test]
    fn our_presets_read_run_and_need_no_shaders() {
        for (name, text) in OURS {
            let preset = Preset::read(text.as_bytes()).unwrap_or_else(|| panic!("{name} isn't a preset"));
            assert!(!preset.has_shaders(), "{name}");
            let mut show = Show::new(&preset, 1);
            for _ in 0..30 {
                let picture = show.step(1.0 / 30.0, [320, 200], Some(&Sound { energy: [1.2; 3], energy_att: [1.0; 3], wave: &[0.1; 576] }));
                assert!(picture.is_some_and(|picture| picture.frame.over.vertices.len() > 100), "{name} draws nothing");
            }
        }
    }

    #[test]
    fn presets_in_the_folder_are_found_and_others_left_alone() {
        let folder = std::env::temp_dir().join(format!("spotidwid-milk-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("pack")).unwrap();
        std::fs::write(folder.join("pack/b plain.MILK"), "[preset00]\r\nzoom=1.01\r\n").unwrap();
        std::fs::write(folder.join("A shader.milk"), "[preset00]\nzoom=1\ncomp_1=`shader_body { ret = tex2D(sampler_worms, uv); }\n").unwrap();
        std::fs::write(folder.join("notes.txt"), "[preset00]\nzoom=1\n").unwrap();
        std::fs::write(folder.join("picture.milk"), [0u8, 159, 146, 150]).unwrap();
        let found = look(&folder);
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(found.iter().map(|file| (stem(&file.path), file.simplified)).collect::<Vec<_>>(), [("A shader", true), ("b plain", false)]);
    }

    fn library() -> Library {
        let pack = spotidwid_core::milk::pack::pack(
            [("Dancer/Blobby", "Geiss - Bipolar"), ("Dancer/Wire", "Rovastar - Sea"), ("Waveform", "untitled"), ("Waveform", "Geiss - Größe")]
                .map(|(folder, name)| spotidwid_core::milk::pack::Source { folder: folder.into(), name: name.into(), text: b"[preset00]\nzoom=1".to_vec() })
                .into(),
        );
        Library { pack: Pack::open(pack.unwrap().leak()), folder: PathBuf::new(), files: vec![File { path: "mine/Own.milk".into(), simplified: true }] }
    }

    #[test]
    fn the_library_that_comes_along_opens_and_its_presets_read() {
        let library = Library::open(PathBuf::new());
        assert!(library.len() > 5000 && library.shelves().len() > 10, "{}", library.len());
        for i in (0..library.len()).step_by(97) {
            assert!(library.read(i).is_some() && library.find(&library.id(i)) == Some(i), "{}", library.id(i));
        }
    }

    #[test]
    fn presets_are_found_by_name_and_on_their_shelves() {
        let library = library();
        assert_eq!(library.len(), 13);
        for i in 0..13 {
            assert_eq!(library.find(&library.id(i)), Some(i), "{}", library.id(i));
        }
        assert_eq!([0, 8, 11, 12].map(|i| library.title(i)), [("Slow Tide", Some("Spotidwid")), ("Bipolar", Some("Geiss")), ("untitled", None), ("Own", None)]);
        let on = |shelf| library.on(&shelf, &["mine/Own.milk".into(), "gone.milk".into(), library.id(9)]);
        assert_eq!((on(Shelf::Favourites), on(Shelf::Yours), on(Shelf::Theme("Dancer".into())), on(Shelf::All).len()), (vec![9, 12], vec![12], vec![8, 9], 13));
        let find = |words: &str| (0..13).filter(|i| library.matches(*i, &words.split(' ').map(String::from).collect::<Vec<_>>())).collect::<Vec<_>>();
        assert_eq!((find("geiss"), find("geiss dancer"), find("größe"), find("nothing")), (vec![8, 10], vec![8], vec![10], vec![]));
    }

    #[test]
    fn the_app_takes_colours_that_last_and_keeps_them_while_they_are_there() {
        let mut milk = Milk::new(&Preset::read(OURS[0].1.as_bytes()).unwrap(), library(), 0);
        let [red, reddish, blue, green] = [Rgb(200, 40, 40), Rgb(190, 60, 30), Rgb(40, 60, 200), Rgb(30, 180, 60)];
        assert!(milk.takes(vec![red, blue]) && milk.colours == [red, blue]);
        // Still there, though it's no longer the strongest.
        assert!(!milk.takes(vec![blue, reddish]) && !milk.takes(vec![blue, reddish]));
        // Gone for a moment, then for good.
        assert!(!milk.takes(vec![green]) && !milk.takes(vec![red]) && !milk.takes(vec![]));
        assert!(!milk.takes(vec![green]) && milk.takes(vec![green, blue]));
        assert_eq!(milk.colours, [green, blue]);
    }

    #[test]
    fn it_goes_through_the_chosen_shelf_once_round() {
        let preset = Preset::read(OURS[0].1.as_bytes()).unwrap();
        let mut milk = Milk::new(&preset, library(), 9);
        let mut prefs = crate::prefs::MilkPrefs { shelf: Shelf::Theme("Dancer".into()), ..Default::default() };
        milk.arrange(&prefs);
        assert_eq!([1, 1, -1].map(|by| milk.along(by)), [Some(8), Some(9), Some(8)]);
        // From one that isn't on the shelf it goes to the shelf's first, or last.
        for (by, first) in [(1, 0), (-1, 7)] {
            prefs.shelf = Shelf::Ours;
            milk.arrange(&prefs);
            assert_eq!(milk.along(by), Some(first));
        }
        prefs.shelf = Shelf::Favourites;
        milk.arrange(&prefs);
        assert_eq!(milk.along(1), None);
        (prefs.shelf, prefs.shuffle) = (Shelf::All, true);
        milk.arrange(&prefs);
        assert_eq!(milk.order[milk.at.unwrap()], 9);
        let mut seen: Vec<_> = (0..13).filter_map(|_| milk.along(1)).collect();
        seen.sort();
        assert_eq!(seen, (0..13).collect::<Vec<_>>());
        milk.find = "Waveform".into();
        milk.narrow(&prefs);
        assert_eq!(milk.list, [10, 11]);
    }
}
