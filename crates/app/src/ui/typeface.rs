//! The interface's typeface. Every text asks for "the sans-serif"; this says
//! which font that is, so a change reaches all of them at once: one of the
//! typefaces that come with the app, a font installed on the computer, or a
//! font file brought in to the app's `fonts` folder.
use crate::prefs::{OwnFont, Prefs, TextWeight, Typeface};
use iced::advanced::graphics::text::cosmic_text::fontdb::{self, Database, Source, Stretch};
use iced::advanced::graphics::text::cosmic_text::{Family, Style};
use iced::advanced::graphics::text::{font_system, FontSystem};
use iced::font::{Font, Weight};
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// Regular, semibold and bold of each: open fonts, cut down to the Latin,
/// Greek and Cyrillic letters they have (see `assets/fonts/README.md`).
/// Anything else comes from the system's fonts, as always.
static FILES: [&[u8]; 9] = [
    include_bytes!("../../assets/fonts/GoogleSans-Regular.ttf"),
    include_bytes!("../../assets/fonts/GoogleSans-SemiBold.ttf"),
    include_bytes!("../../assets/fonts/GoogleSans-Bold.ttf"),
    include_bytes!("../../assets/fonts/GoogleSansRounded-Regular.ttf"),
    include_bytes!("../../assets/fonts/GoogleSansRounded-SemiBold.ttf"),
    include_bytes!("../../assets/fonts/GoogleSansRounded-Bold.ttf"),
    include_bytes!("../../assets/fonts/PixelifySans-Regular.ttf"),
    include_bytes!("../../assets/fonts/PixelifySans-SemiBold.ttf"),
    include_bytes!("../../assets/fonts/PixelifySans-Bold.ttf"),
];

/// The font each system draws its own windows with, the best first. The text
/// engine asks for "Open Sans", which most don't have.
const SYSTEM_FONTS: &[&str] = if cfg!(windows) {
    &["Segoe UI Variable", "Segoe UI"]
} else if cfg!(target_os = "macos") {
    &[".SF NS", "Helvetica Neue"]
} else {
    &["Open Sans", "Adwaita Sans", "Inter", "Cantarell", "Ubuntu Sans", "Ubuntu", "Noto Sans", "DejaVu Sans"]
};

/// The weights the interface uses.
const WEIGHTS: [u16; 3] = [400, 600, 700];

/// The system's font.
static SYSTEM: OnceLock<&'static str> = OnceLock::new();

/// What has been done to the font database so far.
#[derive(Default)]
struct Known {
    /// A family's faces as the files have them, before any were added for
    /// the weights it lacks.
    real: HashMap<String, Vec<fontdb::FaceInfo>>,
    /// Font files brought in this session: file name to family and faces.
    loaded: HashMap<String, (String, Vec<fontdb::ID>)>,
}

static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

/// The name a typeface goes by in the font database.
fn family(face: Typeface, fonts: &mut FontSystem, known: &mut Known) -> &'static str {
    let system = SYSTEM.get_or_init(|| {
        let db = fonts.raw().db_mut();
        for file in FILES {
            db.load_font_source(Source::Binary(Arc::new(file)));
        }
        match SYSTEM_FONTS.iter().find(|name| upright(db, name).next().is_some()) {
            Some(name) => {
                complete(db, &mut known.real, name);
                name
            }
            None => Box::leak(db.family_name(&Family::SansSerif).to_string().into_boxed_str()),
        }
    });
    match face {
        Typeface::System => system,
        Typeface::Google => "Google Sans",
        Typeface::Rounded => "Google Sans Rounded",
        Typeface::Pixel => "Pixelify Sans",
    }
}

/// A family's ordinary faces: neither italic nor condensed.
fn upright<'a>(db: &'a Database, family: &'a str) -> impl Iterator<Item = &'a fontdb::FaceInfo> {
    db.faces().filter(move |f| f.style == Style::Normal && f.stretch == Stretch::Normal && f.families.iter().any(|(name, _)| name == family))
}

/// The text engine takes a face only if it has exactly the weight asked for,
/// and else looks in another family: semibold headings came out in another
/// font. A variable font is listed once, under its regular weight, and many
/// families have no semibold. Every weight the interface uses gets an entry
/// here, which leads to the nearest there is (a variable font then takes on
/// the weight itself). `real` keeps the faces the family came with.
fn complete(db: &mut Database, real: &mut HashMap<String, Vec<fontdb::FaceInfo>>, family: &str) {
    real.entry(family.to_string()).or_insert_with(|| upright(db, family).cloned().collect());
    for weight in WEIGHTS {
        let nearest = upright(db, family).min_by_key(|f| (f.weight.0.abs_diff(weight), f.weight.0)).cloned();
        if let Some(face) = nearest.filter(|f| f.weight.0 != weight) {
            db.push_face_info(fontdb::FaceInfo { weight: fontdb::Weight(weight), ..face });
        }
    }
}

/// Lighter or stronger text is the same family under another name, whose
/// regular, semibold and bold lead to faces a step lighter or heavier. Gives
/// that name, or none if the family has no such faces (a variable font, which
/// takes the weight it is asked for, or a family with nothing lighter or
/// heavier than its regular).
fn shifted(db: &mut Database, real: &[fontdb::FaceInfo], family: &str, shift: i32) -> Option<String> {
    if shift == 0 || real.is_empty() {
        return None;
    }
    // The nearest face to a weight; of two as near, the one further the way asked.
    let nearest = |weight: i32, lean: i32| real.iter().min_by_key(|f| ((f.weight.0 as i32 - weight).abs(), -(f.weight.0 as i32) * lean)).expect("not empty");
    let faces = WEIGHTS.map(|w| {
        let (plain, moved) = (nearest(w as i32, 0), nearest(w as i32 + 100 * shift, shift));
        // Never the other way: a family without a lighter face keeps its own.
        if (moved.weight.0 as i32 - plain.weight.0 as i32) * shift > 0 { moved } else { plain }
    });
    // It is the ordinary text that is to change: headings alone don't count.
    if faces[0].id == nearest(WEIGHTS[0] as i32, 0).id {
        return None;
    }
    let name = format!("{family} ({})", if shift < 0 { "lighter" } else { "stronger" });
    if upright(db, &name).next().is_none() {
        for (weight, face) in WEIGHTS.into_iter().zip(faces) {
            let families = vec![(name.clone(), fontdb::Language::English_UnitedStates)];
            db.push_face_info(fontdb::FaceInfo { weight: fontdb::Weight(weight), families, ..face.clone() });
        }
    }
    Some(name)
}

/// What the interface asks to be set in.
#[derive(Debug, Clone, Copy)]
pub struct Wanted<'a> {
    pub face: Typeface,
    /// A font of your own, in place of the typeface.
    pub own: Option<&'a OwnFont>,
    pub weight: TextWeight,
    /// A typeface for the lyrics alone.
    pub lyrics: Option<Typeface>,
    /// Where font files brought in are kept.
    pub dir: &'a Path,
}

impl<'a> Wanted<'a> {
    pub fn of(prefs: &'a Prefs, dir: &'a Path) -> Self {
        Wanted { face: prefs.typeface, own: prefs.font.as_ref(), weight: prefs.text_weight, lyrics: prefs.lyrics_typeface, dir }
    }
}

/// What came of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Applied {
    /// The font of your own is there (or none was asked for). If not, the
    /// typeface is used.
    pub found: bool,
    /// It has Latin letters. If not, those come from the computer's fonts.
    pub latin: bool,
    /// The weight asked for could be given.
    pub weighted: bool,
}

static APPLIED: Mutex<Applied> = Mutex::new(Applied { found: true, latin: true, weighted: true });
/// The lyrics' own typeface.
static LYRICS: Mutex<Option<&'static str>> = Mutex::new(None);

/// What the last `apply` came to: for the notes in Settings.
pub fn applied() -> Applied {
    APPLIED.lock().map(|a| *a).unwrap_or(Applied { found: true, latin: true, weighted: true })
}

/// The font lyrics are set in: the interface's bold, or their own typeface's.
pub fn lyrics() -> Font {
    let bold = Font { weight: Weight::Bold, ..Font::DEFAULT };
    match LYRICS.lock().ok().and_then(|l| *l) {
        Some(name) => Font { family: iced::font::Family::Name(name), ..bold },
        None => bold,
    }
}

/// Sets the interface as `wanted`. A font file is read only here, and only
/// the one asked for.
pub fn apply(wanted: Wanted) -> Applied {
    let Ok(mut fonts) = font_system().write() else { return applied() };
    let Ok(mut known) = KNOWN.lock() else { return applied() };
    let known = known.get_or_insert_with(Known::default);
    let typeface = family(wanted.face, &mut fonts, known);
    let own = match wanted.own {
        Some(OwnFont::Installed(name)) => upright(fonts.raw().db(), name).next().is_some().then(|| name.clone()),
        Some(OwnFont::Imported(file)) => load(fonts.raw().db_mut(), known, wanted.dir, file),
        None => None,
    };
    let found = wanted.own.is_none() || own.is_some();
    let mut base = own.unwrap_or_else(|| typeface.to_string());
    complete(fonts.raw().db_mut(), &mut known.real, &base);
    let shift = wanted.weight.shift();
    let mut name = shifted(fonts.raw().db_mut(), &known.real[&base], &base, shift);
    if name.is_none() && shift != 0 && wanted.own.is_none() && wanted.face == Typeface::System {
        // The system's best font may be one that sets its own weight. An
        // older one with a face for each weight can be lighter or stronger.
        for other in SYSTEM_FONTS.iter().filter(|other| **other != base) {
            if upright(fonts.raw().db(), other).next().is_none() {
                continue;
            }
            complete(fonts.raw().db_mut(), &mut known.real, other);
            if let Some(found) = shifted(fonts.raw().db_mut(), &known.real[*other], other, shift) {
                (base, name) = (other.to_string(), Some(found));
                break;
            }
        }
    }
    let weighted = shift == 0 || name.is_some();
    let name = name.unwrap_or(base);
    // Whether it can write this very sentence.
    let face = upright(fonts.raw().db(), &name).next().map(|f| f.id);
    let latin = face.and_then(|id| fonts.raw().get_font(id, fontdb::Weight(400))).is_none_or(|font| font.as_swash().charmap().map('a') != 0);
    let lyrics = wanted.lyrics.map(|face| family(face, &mut fonts, known));
    let result = Applied { found, latin, weighted };
    if let Ok(mut applied) = APPLIED.lock() {
        *applied = result;
    }
    let lyrics_changed = LYRICS.lock().map(|mut l| std::mem::replace(&mut *l, lyrics) != lyrics).unwrap_or(false);
    let db = fonts.raw().db_mut();
    if db.family_name(&Family::SansSerif) == name && !lyrics_changed {
        return result;
    }
    db.set_sans_serif_family(name);
    // Loading a font is what tells every text to lay itself out again. This
    // is a collection with no fonts in it.
    fonts.load_font(Cow::Owned(b"ttcf\0\x01\0\0\0\0\0\0".to_vec()));
    result
}

/// `face` itself, whatever the interface is set in: for naming it in Settings.
pub fn sample(face: Typeface, weight: Weight) -> Font {
    let name = match (font_system().write(), KNOWN.lock()) {
        (Ok(mut fonts), Ok(mut known)) => family(face, &mut fonts, known.get_or_insert_with(Known::default)),
        _ => "",
    };
    Font { weight, ..Font::with_name(name) }
}

// --- Fonts of your own ---------------------------------------------------------------

/// The families installed on the computer, by name. Read from the list the
/// text engine already has: no font file is opened for it.
pub fn installed() -> Vec<String> {
    let Ok(mut fonts) = font_system().write() else { return Vec::new() };
    let ours = ["Google Sans", "Google Sans Rounded", "Pixelify Sans"];
    let mut names: Vec<String> = (fonts.raw().db().faces())
        .filter(|f| matches!(f.source, Source::File(_) | Source::SharedFile(..)))
        .filter_map(|f| f.families.first().map(|(name, _)| name.clone()))
        // A leading dot hides a system's private fonts; ours are typefaces already.
        .filter(|name| !name.starts_with('.') && !name.ends_with(" (lighter)") && !name.ends_with(" (stronger)") && !ours.contains(&name.as_str()))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup();
    names
}

/// The kinds of font file that can be brought in.
pub const KINDS: [&str; 3] = ["ttf", "otf", "ttc"];
/// The largest font file taken, in bytes. The largest in use (East Asian
/// collections) are about half of this.
const LARGEST: u64 = 48 * 1024 * 1024;

fn is_font_name(file: &str) -> bool {
    Path::new(file).extension().and_then(|e| e.to_str()).is_some_and(|e| KINDS.iter().any(|k| e.eq_ignore_ascii_case(k)))
}

/// Why a font file wasn't brought in, in words for a toast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Kind,
    Large,
    Unreadable,
    NotAFont,
    NoRoom,
}

impl Problem {
    pub fn words(self) -> &'static str {
        match self {
            Problem::Kind => "That isn't a font file. Spotidwid takes .ttf, .otf and .ttc files.",
            Problem::Large => "That font file is too large to bring in (48 MB at most).",
            Problem::Unreadable => "That file couldn't be read. Check that it is still there.",
            Problem::NotAFont => "That file has a font's name, but no font in it that can be read.",
            Problem::NoRoom => "The font couldn't be copied to Spotidwid's fonts folder.",
        }
    }
}

/// Copies a font file in to `dir` after checking that it is one, and gives
/// the name it is kept under. One of the same name is replaced.
pub fn import(from: &Path, dir: &Path) -> Result<String, Problem> {
    let file = from.file_name().and_then(|n| n.to_str()).filter(|n| is_font_name(n)).ok_or(Problem::Kind)?;
    let size = std::fs::metadata(from).map_err(|_| Problem::Unreadable)?.len();
    if size > LARGEST {
        return Err(Problem::Large);
    }
    let bytes = std::fs::read(from).map_err(|_| Problem::Unreadable)?;
    let mut db = Database::new();
    db.load_font_source(Source::Binary(Arc::new(bytes.clone())));
    if db.faces().next().is_none() {
        return Err(Problem::NotAFont);
    }
    std::fs::create_dir_all(dir).map_err(|_| Problem::NoRoom)?;
    std::fs::write(dir.join(file), bytes).map_err(|_| Problem::NoRoom)?;
    // If one of this name was in use, the new file takes its place.
    forget(file);
    Ok(file.to_string())
}

/// The font files brought in, by name.
pub fn imported(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut files: Vec<String> = entries.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| is_font_name(n)).collect();
    files.sort_by_key(|name| name.to_lowercase());
    files
}

/// Deletes a font file that was brought in.
pub fn remove(dir: &Path, file: &str) {
    // Only ever a file of that folder, whatever the name says.
    if let Some(name) = Path::new(file).file_name() {
        let _ = std::fs::remove_file(dir.join(name));
    }
    forget(file);
}

/// Where font files brought in are kept: beside the settings.
pub fn folder(config: &Path) -> PathBuf {
    config.join("fonts")
}

/// Takes a font file's faces out of the text engine again.
fn forget(file: &str) {
    let (Ok(mut fonts), Ok(mut known)) = (font_system().write(), KNOWN.lock()) else { return };
    if let Some((family, ids)) = known.as_mut().and_then(|k| k.loaded.remove(file)) {
        let db = fonts.raw().db_mut();
        // The file's own faces, and those added for its missing weights and
        // for lighter and stronger text: all that are read from its bytes.
        // (An installed font of the same name is another file.)
        let bytes: Vec<Source> = ids.iter().filter_map(|id| db.face(*id)).map(|f| f.source.clone()).collect();
        let its = |f: &fontdb::FaceInfo| bytes.iter().any(|b| matches!((b, &f.source), (Source::Binary(a), Source::Binary(b)) if Arc::ptr_eq(a, b)));
        let all: Vec<fontdb::ID> = db.faces().filter(|f| its(f)).map(|f| f.id).collect();
        for id in &all {
            db.remove_face(*id);
        }
        if let Some(real) = known.as_mut().and_then(|k| k.real.get_mut(&family)) {
            real.retain(|f| !all.contains(&f.id));
        }
    }
}

/// Reads a font file that was brought in, once, and gives its family.
fn load(db: &mut Database, known: &mut Known, dir: &Path, file: &str) -> Option<String> {
    if let Some((family, _)) = known.loaded.get(file) {
        return Some(family.clone());
    }
    let name = Path::new(file).file_name().filter(|_| is_font_name(file))?;
    let bytes = std::fs::read(dir.join(name)).ok()?;
    let ids = db.load_font_source(Source::Binary(Arc::new(bytes))).to_vec();
    let family = ids.iter().find_map(|id| db.face(*id)).and_then(|f| f.families.first()).map(|(name, _)| name.clone())?;
    known.loaded.insert(file.to_string(), (family.clone(), ids));
    Some(family)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(face: Typeface, dir: &Path) -> Wanted<'_> {
        Wanted { face, own: None, weight: TextWeight::Regular, lyrics: None, dir }
    }

    /// An empty folder of this test's own.
    fn folder_for(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("spotidwid-fonts-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    // Everything that applies a font is in this one test: the tests run at
    // the same time, on the same fonts.
    #[test]
    fn a_change_of_typeface_reaches_every_text() {
        let dir = folder_for("apply");
        let now = || {
            let mut fonts = font_system().write().unwrap();
            let version = fonts.version();
            (fonts.raw().db_mut().family_name(&Family::SansSerif).to_string(), version, fonts.raw().db().len())
        };
        apply(of(Typeface::System, &dir));
        let (system, before, faces) = now();
        apply(of(Typeface::Pixel, &dir));
        let (pixel, after, same) = now();
        assert_eq!(pixel, "Pixelify Sans");
        assert!(after > before, "texts are told to lay themselves out again");
        assert_eq!(faces, same, "and no font is added for it");
        // The same again changes nothing.
        apply(of(Typeface::Pixel, &dir));
        assert_eq!(now().1, after);

        // Stronger text: regular leads to the semibold face, semibold to the bold one.
        let strong = apply(Wanted { weight: TextWeight::Strong, ..of(Typeface::Pixel, &dir) });
        assert!(strong.weighted && strong.found && strong.latin);
        assert_eq!(now().0, "Pixelify Sans (stronger)");
        {
            let mut fonts = font_system().write().unwrap();
            let mut faces: Vec<(u16, String)> = upright(fonts.raw().db(), "Pixelify Sans (stronger)").map(|f| (f.weight.0, f.post_script_name.clone())).collect();
            faces.sort();
            assert_eq!(faces.iter().map(|f| f.0).collect::<Vec<_>>(), WEIGHTS);
            assert!(faces[0].1.contains("SemiBold") && faces[1].1.contains("Bold") && faces[1].1 == faces[2].1, "{faces:?}");
        }
        // There is no face lighter than its regular: it stays as it is, and says so.
        let light = apply(Wanted { weight: TextWeight::Light, ..of(Typeface::Pixel, &dir) });
        assert!(!light.weighted);
        assert_eq!(now().0, "Pixelify Sans");

        // A font file brought in is read when it is asked for, and not before.
        let source = folder_for("source").join("My Font.TTF");
        std::fs::write(&source, FILES[3]).unwrap();
        let faces = now().2;
        let file = import(&source, &dir).unwrap();
        assert_eq!((file.as_str(), imported(&dir)), ("My Font.TTF", vec!["My Font.TTF".to_string()]));
        assert_eq!(now().2, faces, "bringing it in loads nothing");
        let own = OwnFont::Imported(file.clone());
        let mine = apply(Wanted { own: Some(&own), ..of(Typeface::System, &dir) });
        assert_eq!(mine, Applied { found: true, latin: true, weighted: true });
        assert_eq!(now().0, "Google Sans Rounded");
        // Deleted, it is gone from the folder and the text engine, and the typeface is used.
        apply(of(Typeface::System, &dir));
        remove(&dir, &file);
        assert!(imported(&dir).is_empty());
        let gone = apply(Wanted { own: Some(&own), ..of(Typeface::Pixel, &dir) });
        assert!(!gone.found);
        assert_eq!(now().0, "Pixelify Sans");
        // So is an installed font that isn't installed any more.
        let missing = OwnFont::Installed("No Such Font".into());
        assert!(!apply(Wanted { own: Some(&missing), ..of(Typeface::Pixel, &dir) }).found);
        assert!(!installed().iter().any(|name| name == "Google Sans" || name.ends_with("(stronger)")), "the list has the computer's fonts only");

        // The lyrics in a typeface of their own.
        assert_eq!(lyrics(), Font { weight: Weight::Bold, ..Font::DEFAULT });
        apply(Wanted { lyrics: Some(Typeface::Google), ..of(Typeface::Pixel, &dir) });
        assert_eq!(lyrics(), Font { weight: Weight::Bold, ..Font::with_name("Google Sans") });
        apply(of(Typeface::System, &dir));
        assert_eq!(now().0, system);
        assert_eq!(lyrics(), Font { weight: Weight::Bold, ..Font::DEFAULT });
    }

    #[test]
    fn only_font_files_are_brought_in() {
        let (from, dir) = (folder_for("from"), folder_for("to"));
        let write = |name: &str, bytes: &[u8]| {
            std::fs::write(from.join(name), bytes).unwrap();
            from.join(name)
        };
        assert_eq!(import(&write("notes.txt", b"hello"), &dir), Err(Problem::Kind));
        assert_eq!(import(&write("fake.ttf", b"this is not a font at all"), &dir), Err(Problem::NotAFont));
        assert_eq!(import(&write("empty.otf", b""), &dir), Err(Problem::NotAFont));
        assert_eq!(import(&from.join("gone.ttf"), &dir), Err(Problem::Unreadable));
        assert_eq!(import(&from, &dir), Err(Problem::Kind));
        assert!(imported(&dir).is_empty(), "nothing was copied");
        // A real one, twice: the second takes the first one's place.
        assert_eq!(import(&write("Real.otf", FILES[0]), &dir).as_deref(), Ok("Real.otf"));
        assert_eq!(import(&write("Real.otf", FILES[1]), &dir).as_deref(), Ok("Real.otf"));
        assert_eq!(imported(&dir), ["Real.otf"]);
        assert_eq!(std::fs::read(dir.join("Real.otf")).unwrap(), FILES[1]);
        // Other files in the folder aren't listed, and a name can't reach outside it.
        std::fs::write(dir.join("readme.md"), b"x").unwrap();
        std::fs::write(from.join("keep.ttf"), b"x").unwrap();
        remove(&dir, "../from/keep.ttf");
        assert!(from.join("keep.ttf").exists());
        assert_eq!(imported(&dir), ["Real.otf"]);
        for problem in [Problem::Kind, Problem::Large, Problem::Unreadable, Problem::NotAFont, Problem::NoRoom] {
            assert!(problem.words().ends_with('.') && !problem.words().contains("rror"));
        }
    }

    #[test]
    fn every_typeface_has_its_three_weights() {
        // Nothing is applied here: the other test runs at the same time, on the same fonts.
        let mut fonts = font_system().write().unwrap();
        let mut known = Known::default();
        for face in [Typeface::Google, Typeface::Rounded, Typeface::Pixel] {
            let name = family(face, &mut fonts, &mut known);
            let mut weights: Vec<u16> = upright(fonts.raw().db(), name).map(|f| f.weight.0).collect();
            weights.sort_unstable();
            weights.dedup();
            assert_eq!(weights, WEIGHTS, "{name}");
        }
        // The system's font may have more, but never fewer.
        let system = family(Typeface::System, &mut fonts, &mut known);
        let weights: Vec<u16> = upright(fonts.raw().db(), system).map(|f| f.weight.0).collect();
        assert!(weights.is_empty() || WEIGHTS.iter().all(|w| weights.contains(w)), "{system}: {weights:?}");
    }

    #[test]
    fn a_family_short_of_weights_gets_the_nearest() {
        let mut db = Database::new();
        let mut real = HashMap::new();
        for file in [FILES[0], FILES[2]] {
            db.load_font_source(Source::Binary(Arc::new(file)));
        }
        complete(&mut db, &mut real, "Google Sans");
        let mut faces: Vec<(u16, String)> = upright(&db, "Google Sans").map(|f| (f.weight.0, f.post_script_name.clone())).collect();
        faces.sort();
        assert_eq!(faces.iter().map(|f| f.0).collect::<Vec<_>>(), WEIGHTS);
        assert_eq!(faces[1].1, faces[2].1, "semibold leads to bold, the nearer one");
        assert_eq!(real["Google Sans"].len(), 2, "what the files had is remembered");
        // Once is enough, and an unknown family stays unknown.
        complete(&mut db, &mut real, "Google Sans");
        complete(&mut db, &mut real, "No Such Font");
        assert_eq!(db.len(), 3);
    }

    #[test]
    fn lighter_and_stronger_text_use_the_faces_a_family_has() {
        let mut db = Database::new();
        for file in &FILES[..3] {
            db.load_font_source(Source::Binary(Arc::new(*file)));
        }
        let real: Vec<fontdb::FaceInfo> = upright(&db, "Google Sans").cloned().collect();
        let weights = |db: &Database, name: &str| {
            let mut all: Vec<(u16, u16)> = upright(db, name).map(|f| (f.weight.0, real.iter().find(|r| r.post_script_name == f.post_script_name).unwrap().weight.0)).collect();
            all.sort();
            all
        };
        // Regular, semibold and bold: stronger moves each up one, as far as there are faces.
        let strong = shifted(&mut db, &real, "Google Sans", 1).unwrap();
        assert_eq!(weights(&db, &strong), [(400, 600), (600, 700), (700, 700)]);
        // There is nothing below regular: lighter headings over the same text aren't lighter text.
        assert_eq!(shifted(&mut db, &real, "Google Sans", -1), None);
        // With a light face there is: the bold one is then the heaviest heading.
        let mut wider = real.clone();
        wider[1].weight = fontdb::Weight(300);
        let light = shifted(&mut db, &wider, "Google Sans", -1).unwrap();
        assert_eq!(upright(&db, &light).filter(|f| f.post_script_name == wider[1].post_script_name).map(|f| f.weight.0).collect::<Vec<_>>(), [400]);
        // A family of one face (as a variable font is listed) has nothing to move to.
        assert_eq!(shifted(&mut db, &real[..1], "Google Sans", 1), None);
        assert_eq!(shifted(&mut db, &real, "Google Sans", 0), None);
        // Asking again adds nothing.
        let faces = db.len();
        assert_eq!(shifted(&mut db, &real, "Google Sans", 1), Some(strong));
        assert_eq!(db.len(), faces);
    }
}
