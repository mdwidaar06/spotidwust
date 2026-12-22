//! MilkDrop in the full-screen view: which presets there are, and which one
//! plays. That is made when MilkDrop is picked there, and gone once it's left.
//! The show itself runs in `gfx::projector`.
//!
//! There are eight presets of our own, and whatever `.milk` files are in the
//! `milkdrop` folder next to the settings.
use super::controls::PopoverKind;
use super::panel::Tab;
use super::{App, Message};
use crate::gfx::projector::Projector;
use crate::prefs::Performance;
use crate::ui::theme;
use iced::widget::operation::{self as op, AbsoluteOffset};
use iced::{Size, Task};
use spotidwid_core::milk::Preset;
use std::cell::RefCell;
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::rc::Rc;

macro_rules! ours {
    ($($name:literal),*) => { [$(($name, include_str!(concat!("../../assets/milk/", $name, ".milk")))),*] };
}

/// Ours, from calm to wild.
const OURS: [(&str, &str); 8] = ours!["Slow Tide", "Northern Veil", "Ink and Gold", "Night Garden", "Halo", "Glass Rain", "Neon Canyon", "Solar Storm"];

/// What is read of the folder at most: this many files, of this size, this deep.
const MOST_FILES: usize = 5000;
const LARGEST: u64 = 1 << 20;
const DEEPEST: usize = 5;

/// The choices for changing by itself, in seconds (0: never).
pub const EVERY: [u32; 4] = [0, 15, 30, 60];

/// The height of the list's rows, in px.
pub const ROW: f32 = 32.0;

/// How much of the list shows: less in low windows, so all of its card fits above the bar.
pub fn list_height(window: Size) -> f32 {
    (window.height - 312.0).clamp(ROW * 4.0, 336.0)
}

pub fn list_id() -> iced::widget::Id {
    iced::widget::Id::from("milkdrop-presets")
}

/// A preset in the list.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The name of one of ours, or a file's path inside the folder.
    pub id: String,
    /// It has shader code of its own, which it runs without.
    pub simplified: bool,
}

impl Entry {
    pub fn name(&self) -> String {
        Path::new(&self.id).file_stem().unwrap_or_default().to_string_lossy().into_owned()
    }

    fn read(&self, folder: &Path) -> Option<Preset> {
        match OURS.iter().find(|(name, _)| *name == self.id) {
            Some((_, text)) => Preset::read(text.as_bytes()),
            None => Preset::read(&std::fs::read(folder.join(&self.id)).ok()?),
        }
    }
}

fn ours() -> impl Iterator<Item = Entry> {
    OURS.iter().map(|(name, _)| Entry { id: name.to_string(), simplified: false })
}

/// The presets in the folder and the folders inside it, by name.
fn look(folder: &Path) -> Vec<Entry> {
    let mut found = Vec::new();
    let mut folders = vec![(folder.to_path_buf(), 1)];
    while let Some((inside, depth)) = folders.pop() {
        for path in std::fs::read_dir(inside).into_iter().flatten().flatten().map(|file| file.path()) {
            let Ok(about) = std::fs::metadata(&path) else { continue };
            if about.is_dir() && depth < DEEPEST {
                folders.push((path, depth + 1));
            } else if about.is_file() && about.len() <= LARGEST && found.len() < MOST_FILES && path.extension().is_some_and(|kind| kind.eq_ignore_ascii_case("milk")) {
                let preset = std::fs::read(&path).ok().and_then(|bytes| Preset::read(&bytes));
                let id = path.strip_prefix(folder).unwrap_or(&path).to_string_lossy().into_owned();
                found.extend(preset.map(|preset| Entry { id, simplified: preset.simplified() }));
            }
        }
    }
    found.sort_by_cached_key(|entry| entry.name().to_lowercase());
    found
}

#[derive(Debug, Clone)]
pub enum Mlk {
    /// This many presets further, or back.
    Go(isize),
    /// The time of this one is up.
    Next,
    Pick(usize),
    Found(Vec<Entry>),
    Every(u32),
    Shuffle(bool),
    /// Opens the folder for presets of your own.
    Folder,
    Scrolled(f32),
}

/// MilkDrop at work.
pub struct Milk {
    /// Shows the preset, by itself.
    pub projector: Rc<RefCell<Projector>>,
    pub list: Vec<Entry>,
    /// The way through the list, in its order or shuffled, and how far along it is.
    order: Vec<usize>,
    at: usize,
    /// How far the open list is scrolled.
    pub offset: f32,
}

impl Milk {
    /// Starts with `preset`, the `first` of the list.
    fn new(preset: &Preset, list: Vec<Entry>, first: usize, shuffle: bool) -> Self {
        let mut milk = Self { projector: Rc::new(RefCell::new(Projector::new(preset))), list, order: Vec::new(), at: 0, offset: 0.0 };
        milk.arrange(first, shuffle);
        milk
    }

    /// Where the preset that plays is in the list.
    pub fn current(&self) -> usize {
        self.order[self.at]
    }

    /// Takes the list from `first` on.
    fn arrange(&mut self, first: usize, shuffle: bool) {
        let count = self.list.len();
        self.order = (0..count).map(|i| (first + i) % count).collect();
        if shuffle {
            let dice = RandomState::new();
            self.order[1..].sort_by_cached_key(|i| dice.hash_one(i));
        }
        self.at = 0;
    }
}

impl App {
    fn milk_folder(&self) -> PathBuf {
        self.core.config_dir.join("milkdrop")
    }

    /// Starts MilkDrop with the preset it had last, if it's to be seen and isn't there yet.
    pub(super) fn milk_open(&mut self) -> Task<Message> {
        if !self.panel.full || self.panel.tab != Tab::MilkDrop || self.panel.milk.is_some() || theme::software() {
            return Task::none();
        }
        let last = Entry { id: self.prefs.milk.preset.clone(), simplified: false };
        let mut list: Vec<Entry> = ours().collect();
        let first = list.iter().position(|entry| entry.id == last.id).or_else(|| {
            // One from the folder, which is looked through later.
            last.read(&self.milk_folder())?;
            list.push(last);
            Some(OURS.len())
        });
        let first = first.unwrap_or(0);
        let Some(preset) = list[first].read(&self.milk_folder()) else { return Task::none() };
        self.panel.milk = Some(Milk::new(&preset, list, first, self.prefs.milk.shuffle));
        self.milk_look()
    }

    /// The list opens, at the preset that plays, and has what is in the folder now.
    pub(super) fn milk_list(&mut self) -> Task<Message> {
        let height = list_height(self.window_size);
        let Some(milk) = &mut self.panel.milk else { return Task::none() };
        let below = milk.list.len() as f32 * ROW - height;
        milk.offset = ((milk.current() as f32 + 0.5) * ROW - height / 2.0).min(below).max(0.0);
        let to = AbsoluteOffset { x: 0.0, y: milk.offset };
        Task::batch([op::scroll_to(list_id(), to), self.milk_look()])
    }

    /// Looks through the folder, in the background.
    fn milk_look(&self) -> Task<Message> {
        let folder = self.milk_folder();
        Task::perform(async move { tokio::task::spawn_blocking(move || look(&folder)).await.unwrap_or_default() }, |found| Message::Milk(Mlk::Found(found)))
    }

    /// After how many seconds of music the next preset comes, if it does: not
    /// while someone looks through the list.
    pub fn milk_every(&self) -> Option<f32> {
        let choosing = self.ctl.popover.as_ref().is_some_and(|open| open.kind == PopoverKind::Presets);
        (self.prefs.milk.every > 0 && !choosing).then_some(self.prefs.milk.every as f32)
    }

    pub(super) fn milk_update(&mut self, message: Mlk) -> Task<Message> {
        let mut milk = self.panel.milk.as_mut();
        match message {
            Mlk::Go(by) => {
                self.milk_go(by);
                self.save_prefs();
            }
            // Only saved as the app closes: writing a file could make the fade stutter.
            Mlk::Next => self.milk_go(1),
            Mlk::Pick(index) => {
                let by = milk.and_then(|milk| Some(milk.order.iter().position(|i| *i == index)? as isize - milk.at as isize));
                self.milk_go(by.unwrap_or(0));
                self.save_prefs();
            }
            Mlk::Found(found) => {
                let list: Vec<Entry> = ours().chain(found).collect();
                if let Some(milk) = milk.filter(|milk| milk.list != list) {
                    let first = list.iter().position(|entry| entry.id == milk.list[milk.current()].id).unwrap_or(0);
                    milk.list = list;
                    milk.arrange(first, self.prefs.milk.shuffle);
                }
            }
            Mlk::Every(seconds) => {
                self.prefs.milk.every = seconds;
                if let Some(milk) = milk {
                    milk.projector.borrow_mut().count_anew();
                }
                self.save_prefs();
            }
            Mlk::Shuffle(shuffle) => {
                self.prefs.milk.shuffle = shuffle;
                if let Some(milk) = milk {
                    milk.arrange(milk.current(), shuffle);
                }
                self.save_prefs();
            }
            Mlk::Folder => {
                self.ctl.popover = None;
                let folder = self.milk_folder();
                if std::fs::create_dir_all(&folder).and_then(|()| open::that_detached(&folder)).is_err() {
                    self.toast(format!("Couldn't open {}", folder.display()));
                }
            }
            Mlk::Scrolled(offset) => {
                if let Some(milk) = &mut milk {
                    milk.offset = offset;
                }
            }
        }
        Task::none()
    }

    /// Changes to the preset that is `by` further along.
    fn milk_go(&mut self, by: isize) {
        let folder = self.milk_folder();
        let Some(milk) = &mut self.panel.milk else { return };
        milk.at = (milk.at as isize + by).rem_euclid(milk.order.len() as isize) as usize;
        let entry = milk.list[milk.current()].clone();
        match entry.read(&folder) {
            Some(preset) => {
                milk.projector.borrow_mut().change(&preset);
                self.prefs.milk.preset = entry.id;
            }
            None => self.toast(format!("Couldn't read the preset \"{}\"", entry.name())),
        }
    }

    /// The longer side of the pictures, in pixels.
    pub fn milk_longest(&self) -> f32 {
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
            assert!(!preset.simplified(), "{name}");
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
        std::fs::write(folder.join("A shader.milk"), "[preset00]\nzoom=1\ncomp_1=`shader_body { ret = 1; }\n").unwrap();
        std::fs::write(folder.join("notes.txt"), "[preset00]\nzoom=1\n").unwrap();
        std::fs::write(folder.join("picture.milk"), [0u8, 159, 146, 150]).unwrap();
        let found = look(&folder);
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(found.iter().map(|entry| (entry.name(), entry.simplified)).collect::<Vec<_>>(), [("A shader".to_string(), true), ("b plain".to_string(), false)]);
    }

    #[test]
    fn a_shuffled_list_has_every_preset_once_and_starts_where_it_was() {
        let preset = Preset::read(OURS[0].1.as_bytes()).unwrap();
        let mut milk = Milk::new(&preset, ours().collect(), 3, false);
        assert_eq!(milk.order, [3, 4, 5, 6, 7, 0, 1, 2]);
        milk.arrange(3, true);
        assert_eq!(milk.current(), 3);
        milk.order.sort();
        assert_eq!(milk.order, (0..8).collect::<Vec<_>>());
    }
}
