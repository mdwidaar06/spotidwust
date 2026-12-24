//! The library of Winamp skins: the folder `skins` beside the settings. Skins
//! are copied into it, listed for Settings and the mini player, and only files
//! in it are ever removed. Nothing is read while neither is on screen.
use super::{App, Message, Mini, Page};
use iced::widget::image;
use iced::Task;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The biggest a tile's picture of a skin is.
const PICTURE: (u32, u32) = (138, 58);
/// Dropped files come one at a time: those this close together are one lot.
const GATHER: Duration = Duration::from_millis(200);

/// A skin in the library.
#[derive(Debug, Clone)]
pub struct Entry {
    pub path: String,
    /// The file's name without its ending.
    pub name: String,
    /// Its main window in small, only while Settings shows it.
    pub picture: Option<image::Handle>,
}

/// What became of the files given to be added.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// Copied into the library.
    pub added: Vec<String>,
    /// In it already.
    pub there: Vec<String>,
    /// How many couldn't be read.
    pub bad: usize,
}

impl Report {
    /// The skin to put on: the only one added, or the only one given.
    fn chosen(&self) -> Option<&String> {
        match (self.added.as_slice(), self.there.as_slice()) {
            ([one], _) | ([], [one]) => Some(one),
            _ => None,
        }
    }

    fn words(&self) -> String {
        let skins = |n: usize| if n == 1 { "1 skin".to_string() } else { format!("{n} skins") };
        match (self.added.len(), self.there.len(), self.bad) {
            (0, 1, 0) => "That skin is already there.".into(),
            (0, _, 0) => "Those skins are already there.".into(),
            (0, _, bad) => format!("{} couldn't be read.", skins(bad)),
            (n, _, 0) => format!("Added {}.", skins(n)),
            (n, _, bad) => format!("Added {}. {bad} couldn't be read.", skins(n)),
        }
    }
}

#[derive(Debug, Clone)]
pub enum Skn {
    /// The library as read, and a skin from elsewhere that was copied in: (from, to).
    Listed(u64, Vec<Entry>, Option<(String, String)>),
    Imported(Report),
    /// The dropped files have all arrived.
    Gathered,
    /// The box of tiles in Settings was scrolled.
    Scrolled(f32),
    OpenFolder,
    /// The chosen skin, from the library.
    Remove,
}

impl From<Skn> for Message {
    fn from(s: Skn) -> Self {
        Message::Skins(s)
    }
}

/// What is on screen of the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Seen {
    /// The mini player, which goes through them.
    Names,
    /// Settings.
    Pictures,
}

#[derive(Default)]
pub struct Skins {
    /// By name. Kept once read.
    pub list: Vec<Entry>,
    /// How far the box of tiles is scrolled.
    pub offset: f32,
    seen: Option<Seen>,
    /// Counts the readings: only the latest counts.
    asked: u64,
    dropped: Vec<PathBuf>,
}

/// Whether the file is one of the library's own.
pub fn inside(folder: &Path, path: &str) -> bool {
    let path = Path::new(path);
    path.parent() == Some(folder) && path.file_name().is_some()
}

fn skin_file(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("wsz") || e.eq_ignore_ascii_case("zip"))
}

/// Copies a skin into the library, unless it's there. Nothing is overwritten:
/// another skin of the same name gets a number. (Its path there, and whether
/// it is new.)
fn add(folder: &Path, file: &Path) -> Result<(String, bool), String> {
    crate::skin::load(file)?;
    let text = |p: &Path| p.to_string_lossy().into_owned();
    if file.parent() == Some(folder) {
        return Ok((text(file), false));
    }
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
    let name = file.file_stem().ok_or("The file has no name")?;
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    for n in 1..1000 {
        let mut new = name.to_os_string();
        if n > 1 {
            new.push(format!(" ({n})"));
        }
        new.push(".wsz");
        let to = folder.join(new);
        match OpenOptions::new().write(true).create_new(true).open(&to) {
            Ok(mut out) => {
                if let Err(e) = out.write_all(&bytes) {
                    drop(out);
                    let _ = std::fs::remove_file(&to);
                    return Err(e.to_string());
                }
                return Ok((text(&to), true));
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                if std::fs::read(&to).is_ok_and(|old| old == bytes) {
                    return Ok((text(&to), false));
                }
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("Too many skins of that name".into())
}

fn import(folder: &Path, files: &[PathBuf]) -> Report {
    let mut report = Report::default();
    for file in files {
        match add(folder, file) {
            Ok((path, true)) => report.added.push(path),
            Ok((path, false)) => report.there.push(path),
            Err(e) => {
                log::debug!("skin {}: {e}", file.display());
                report.bad += 1;
            }
        }
    }
    report
}

/// The library's skins by name, broken files left out.
fn list(folder: &Path, pictures: bool) -> Vec<Entry> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|file| file.path());
    let mut found: Vec<Entry> = files
        .filter(|path| skin_file(path) && path.is_file())
        .filter_map(|path| {
            let main = crate::skin::main_picture(&path)?;
            let name = path.file_stem()?.to_string_lossy().into_owned();
            Some(Entry { path: path.to_string_lossy().into_owned(), name, picture: pictures.then(|| small(main)).flatten() })
        })
        .collect();
    found.sort_by_cached_key(|e| (e.name.to_lowercase(), e.path.clone()));
    found
}

fn small(main: crate::skin::Sprite) -> Option<image::Handle> {
    let full = ::image::RgbaImage::from_raw(main.w, main.h, main.px)?;
    let scale = (PICTURE.0 as f32 / main.w as f32).min(PICTURE.1 as f32 / main.h as f32).min(1.0);
    let side = |v: u32| ((v as f32 * scale).round() as u32).max(1);
    let small = ::image::imageops::thumbnail(&full, side(main.w), side(main.h));
    Some(image::Handle::from_rgba(small.width(), small.height(), small.into_raw()))
}

/// Deletes a skin of the library's, and nothing anywhere else.
fn remove(folder: &Path, path: &str) -> bool {
    inside(folder, path) && skin_file(Path::new(path)) && std::fs::remove_file(path).is_ok()
}

/// The skin after `now`: built-in (None), then the list, and round again.
pub fn after<'a>(list: &'a [Entry], now: Option<&str>) -> Option<&'a str> {
    let next = match now {
        None => 0,
        Some(now) => list.iter().position(|e| e.path == now).map_or(0, |i| i + 1),
    };
    list.get(next).map(|e| e.path.as_str())
}

/// Runs `job` off the interface's thread.
fn aside<T: Send + Default + 'static>(job: impl FnOnce() -> T + Send + 'static, then: impl Fn(T) -> Skn + Send + 'static) -> Task<Message> {
    Task::perform(async move { tokio::task::spawn_blocking(job).await.unwrap_or_default() }, move |done| then(done).into())
}

impl App {
    pub fn skins_folder(&self) -> PathBuf {
        self.core.config_dir.join("skins")
    }

    /// Reads the library when Settings or the mini player comes up, and lets
    /// the pictures go when Settings is left.
    pub(super) fn sync_skins(&mut self) -> Task<Message> {
        let seen = if self.mini.open {
            Some(Seen::Names)
        } else {
            (self.page == Page::Settings).then_some(Seen::Pictures)
        };
        if seen == self.skins.seen {
            return Task::none();
        }
        self.skins.seen = seen;
        if seen != Some(Seen::Pictures) {
            self.skins.offset = 0.0;
            for entry in &mut self.skins.list {
                entry.picture = None;
            }
        }
        self.skins_read()
    }

    fn skins_read(&mut self) -> Task<Message> {
        self.skins.asked += 1;
        let Some(seen) = self.skins.seen else { return Task::none() };
        let (asked, folder) = (self.skins.asked, self.skins_folder());
        // A skin chosen before there was a library is copied into it.
        let outside = self.prefs.mini_skin.clone().filter(|path| !inside(&folder, path));
        aside(
            move || {
                let moved = outside.and_then(|from| add(&folder, Path::new(&from)).ok().map(|(to, _)| (from, to)));
                (list(&folder, seen == Seen::Pictures), moved)
            },
            move |(list, moved)| Skn::Listed(asked, list, moved),
        )
    }

    /// Adds these files to the library.
    pub(super) fn skins_import(&mut self, files: Vec<PathBuf>) -> Task<Message> {
        if files.is_empty() {
            return Task::none();
        }
        let folder = self.skins_folder();
        aside(move || import(&folder, &files), Skn::Imported)
    }

    /// A file was dropped on the window: skins are added, others ignored.
    pub(super) fn skins_dropped(&mut self, file: PathBuf) -> Task<Message> {
        if !skin_file(&file) {
            return Task::none();
        }
        self.skins.dropped.push(file);
        if self.skins.dropped.len() > 1 {
            return Task::none();
        }
        Task::perform(tokio::time::sleep(GATHER), |_| Skn::Gathered.into())
    }

    pub(super) fn skins_update(&mut self, message: Skn) -> Task<Message> {
        match message {
            Skn::Listed(asked, list, moved) => {
                if asked == self.skins.asked {
                    self.skins.list = list;
                }
                // Unless another was chosen meanwhile.
                if let Some((from, to)) = moved.filter(|(from, _)| self.prefs.mini_skin.as_ref() == Some(from)) {
                    self.prefs.mini_skin = Some(to.clone());
                    self.save_prefs();
                    return self.mini_skin_moved(&from, to);
                }
            }
            Skn::Imported(report) => {
                self.toast(report.words());
                let choose = report.chosen().map_or_else(Task::none, |path| self.mini_update(Mini::Pick(path.clone())));
                return Task::batch([choose, self.skins_read()]);
            }
            Skn::Gathered => {
                let files = std::mem::take(&mut self.skins.dropped);
                return self.skins_import(files);
            }
            Skn::Scrolled(offset) => self.skins.offset = offset,
            Skn::OpenFolder => {
                let folder = self.skins_folder();
                if std::fs::create_dir_all(&folder).and_then(|()| open::that_detached(&folder)).is_err() {
                    self.toast(format!("Couldn't open {}", folder.display()));
                }
            }
            Skn::Remove => {
                let Some(path) = self.prefs.mini_skin.clone() else { return Task::none() };
                if !remove(&self.skins_folder(), &path) {
                    self.toast("That skin couldn't be removed.");
                    return Task::none();
                }
                self.skins.list.retain(|e| e.path != path);
                return Task::batch([self.mini_update(Mini::BuiltIn), self.skins_read()]);
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin::test_skin;

    /// A folder of its own, empty.
    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("spotidwid-skins-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn file(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn importing_copies_the_good_ones_and_overwrites_nothing() {
        let dir = temp("import");
        let library = dir.join("skins");
        let (red, blue) = (test_skin([200, 0, 0]), test_skin([0, 0, 200]));
        let files = [
            file(&dir, "b/Red.zip", &red),
            file(&dir, "Blue.wsz", &blue),
            file(&dir, "broken.wsz", b"not a zip"),
            file(&dir, "c/Red.wsz", &red),
        ];
        let report = import(&library, &files);
        let at = |name: &str| library.join(name).to_string_lossy().into_owned();
        assert_eq!(report.added, [at("Red.wsz"), at("Blue.wsz")]);
        assert_eq!((report.there.clone(), report.bad), (vec![at("Red.wsz")], 1));
        assert_eq!(report.words(), "Added 2 skins. 1 couldn't be read.");
        assert_eq!(report.chosen(), None);

        // The same name, other bytes: a number, and the first stays.
        let report = import(&library, &[file(&dir, "d/Red.wsz", &blue)]);
        assert_eq!(report.added, [at("Red (2).wsz")]);
        assert_eq!(report.words(), "Added 1 skin.");
        assert_eq!(report.chosen(), Some(&at("Red (2).wsz")));
        assert_eq!(std::fs::read(library.join("Red.wsz")).unwrap(), red);

        // A file of the library's own isn't copied.
        let report = import(&library, &[library.join("Blue.wsz")]);
        assert_eq!((report.added.len(), report.chosen()), (0, Some(&at("Blue.wsz"))));

        // Listed by name, the broken one left out.
        file(&library, "Broken.wsz", b"junk");
        file(&library, "aqua.zip", &blue);
        let found = list(&library, true);
        assert_eq!(found.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["aqua", "Blue", "Red", "Red (2)"]);
        assert!(found.iter().all(|e| e.picture.is_some()));
        assert!(list(&library, false).iter().all(|e| e.picture.is_none()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn next_skin_goes_round() {
        let entry = |p: &str| Entry { path: p.into(), name: p.into(), picture: None };
        let list = [entry("a"), entry("b")];
        assert_eq!(after(&list, None), Some("a"));
        assert_eq!(after(&list, Some("a")), Some("b"));
        assert_eq!(after(&list, Some("b")), None);
        assert_eq!(after(&list, Some("elsewhere")), Some("a"));
        assert_eq!(after(&[], None), None);
    }

    #[test]
    fn only_the_librarys_files_are_removed() {
        let dir = temp("remove");
        let library = dir.join("skins");
        let outside = file(&dir, "keep.wsz", b"x");
        let deep = file(&library, "more/deep.wsz", b"x");
        let other = file(&library, "notes.txt", b"x");
        let own = file(&library, "mine.wsz", b"x");
        for path in [&outside, &deep, &other, &library.join("..").join("keep.wsz"), &library.join(".."), &library] {
            assert!(!remove(&library, &path.to_string_lossy()), "{}", path.display());
        }
        assert!(outside.exists() && deep.exists() && other.exists());
        assert!(remove(&library, &own.to_string_lossy()));
        assert!(!own.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
