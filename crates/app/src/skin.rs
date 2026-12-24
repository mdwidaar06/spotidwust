//! Classic Winamp 2 skins (.wsz): a zip of BMP sprite sheets plus two small
//! text files, viscolor.txt (the visualiser's colours) and pledit.txt (the
//! playlist's). Files match by
//! case-insensitive basename in any folder, Mac metadata is ignored, and
//! missing or broken text files fall back to the defaults. Sprite sheets are
//! decoded to RGBA once, when the skin loads, so drawing is plain copying.
use crate::pixelfont::plain;
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::Path;

pub type Rgb = [u8; 3];

/// Skin files bigger than this are refused.
const MAX_FILE: u64 = 20 * 1024 * 1024;
/// Guards against zip bombs: entries bigger than this are skipped, and the
/// whole archive may unpack to at most `MAX_TOTAL`.
const MAX_ENTRY: u64 = 8 * 1024 * 1024;
const MAX_TOTAL: u64 = 64 * 1024 * 1024;
const MAX_ENTRIES: usize = 1024;
/// Sprite sheets are small; anything bigger than this isn't one.
const MAX_SIDE: u32 = 4096;
/// The sheets the mini player draws (the main window and the playlist). Skins
/// carry more (the equalizer, the media library, pictures), which are skipped.
pub const SHEETS: [&str; 13] = ["main", "cbuttons", "titlebar", "text", "numbers", "nums_ex", "playpaus", "monoster", "posbar", "volume", "balance", "shufrep", "pledit"];

/// A decoded sprite sheet, RGBA.
pub struct Sprite {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

/// The playlist's colours and font, from pledit.txt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pledit {
    pub normal: Rgb,
    pub current: Rgb,
    pub normal_bg: Rgb,
    pub selected_bg: Rgb,
    pub font: Option<String>,
}

pub const DEFAULT_PLEDIT: Pledit = Pledit { normal: [0x00, 0xFF, 0x00], current: [0xFF, 0xFF, 0xFF], normal_bg: [0, 0, 0], selected_bg: [0x00, 0x00, 0xC6], font: None };

/// A neutral palette for skins without viscolor.txt (or with a short one):
/// 0 background, 1 grid dots, 2..=17 spectrum from the top (hot) down,
/// 18..=22 oscilloscope from the brightest, 23 peak dots.
pub const DEFAULT_VISCOLOR: [Rgb; 24] = [
    [0, 0, 0],
    [40, 40, 48],
    [238, 64, 40],
    [234, 84, 40],
    [230, 104, 40],
    [226, 124, 40],
    [222, 146, 40],
    [216, 166, 40],
    [204, 184, 40],
    [184, 196, 40],
    [160, 204, 40],
    [134, 206, 44],
    [108, 204, 48],
    [84, 198, 52],
    [64, 188, 56],
    [48, 176, 60],
    [36, 160, 62],
    [28, 142, 62],
    [255, 255, 255],
    [214, 222, 230],
    [176, 188, 200],
    [138, 152, 168],
    [100, 116, 134],
    [200, 200, 210],
];

pub struct Skin {
    pub name: String,
    /// Lowercase basename without the extension ("main", "cbuttons", ...).
    pub images: HashMap<String, Sprite>,
    /// text.bmp's letters, when it has them.
    pub letters: Option<Letters>,
    /// Their colour, or the one for other letters on the skin when it has none.
    pub ink: Rgb,
    pub viscolor: [Rgb; 24],
    pub pledit: Pledit,
}

impl Skin {
    pub fn sprite(&self, key: &str) -> Option<&Sprite> {
        self.images.get(key)
    }
}

impl std::fmt::Debug for Skin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut sheets: Vec<&str> = self.images.keys().map(String::as_str).collect();
        sheets.sort_unstable();
        f.debug_struct("Skin").field("name", &self.name).field("sheets", &sheets).finish_non_exhaustive()
    }
}

/// Reads a skin file from disk and parses it.
pub fn load(path: &Path) -> Result<Skin, String> {
    let lower = path.to_string_lossy().to_lowercase();
    if !(lower.ends_with(".wsz") || lower.ends_with(".zip")) {
        return Err("Choose a Winamp skin (.wsz)".into());
    }
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_FILE {
        return Err("That skin file is too large".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    parse_wsz(&bytes, name.as_deref())
}

/// Only a skin file's main window, for its picture in the library: nothing
/// else is unpacked, and the limits are the same.
pub fn main_picture(path: &Path) -> Option<Sprite> {
    let file = std::fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX_FILE {
        return None;
    }
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file)).ok()?;
    [("main.bmp", image::ImageFormat::Bmp), ("main.png", image::ImageFormat::Png)].into_iter().find_map(|(want, format)| {
        // The shallowest wins, and on a tie the later one, as in `parse_wsz`.
        let names = zip.file_names_raw().take(MAX_ENTRIES).enumerate().filter_map(|(i, raw)| {
            let path = String::from_utf8_lossy(raw).to_lowercase();
            let mac = path.split(['/', '\\']).any(|part| part == "__macosx");
            (!mac && path.rsplit(['/', '\\']).next() == Some(want)).then(|| (path.matches(['/', '\\']).count(), usize::MAX - i))
        });
        let index = usize::MAX - names.min()?.1;
        let entry = zip.by_index(index).ok()?;
        if entry.size() > MAX_ENTRY {
            return None;
        }
        let mut data = Vec::with_capacity(entry.size() as usize);
        entry.take(MAX_ENTRY).read_to_end(&mut data).ok()?;
        decode(&data, format)
    })
}

/// Parses a Winamp 2 classic skin. Fails when the archive has no main.bmp.
pub fn parse_wsz(bytes: &[u8], name: Option<&str>) -> Result<Skin, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("Not a valid skin file (could not unzip): {e}"))?;

    // Basename (lowercase, with extension) → bytes, and how deep in folders it
    // was. Mac metadata is ignored. Of two files with one name the shallower
    // wins, and on a tie the later one, as when Winamp unpacks a skin onto a
    // disk that ignores case: some carry both main.bmp and main.BMP.
    let mut by_name: Vec<(String, Vec<u8>)> = Vec::new();
    let mut depths: Vec<usize> = Vec::new();
    let mut total = 0u64;
    for i in 0..zip.len().min(MAX_ENTRIES) {
        let Ok(file) = zip.by_index(i) else { continue };
        // Names that aren't UTF-8 (or CP437) are read as well as they can be.
        let path = match file.name() {
            Ok(name) => name.into_owned(),
            Err(_) => String::from_utf8_lossy(file.name_raw()).into_owned(),
        };
        if file.is_dir() || path.ends_with('/') || path.to_ascii_lowercase().split(['/', '\\']).any(|part| part == "__macosx") {
            continue;
        }
        let base = path.rsplit(['/', '\\']).next().unwrap_or_default().to_lowercase();
        if base.is_empty() || base.starts_with("._") {
            continue;
        }
        let depth = path.matches(['/', '\\']).count();
        let earlier = by_name.iter().position(|(b, _)| *b == base);
        if earlier.is_some_and(|i| depths[i] < depth) {
            continue;
        }
        let freed = earlier.map_or(0, |i| by_name[i].1.len() as u64);
        let size = file.size();
        if size > MAX_ENTRY || total - freed + size > MAX_TOTAL {
            continue;
        }
        let mut data = Vec::with_capacity(size as usize);
        if file.take(MAX_ENTRY).read_to_end(&mut data).is_err() {
            continue;
        }
        total = total - freed + data.len() as u64;
        match earlier {
            Some(i) => {
                by_name[i].1 = data;
                depths[i] = depth;
            }
            None => {
                by_name.push((base, data));
                depths.push(depth);
            }
        }
    }
    let find = |base: &str| by_name.iter().find(|(b, _)| b == base).map(|(_, d)| d.as_slice());

    if find("main.bmp").is_none() && find("main.png").is_none() {
        return Err("This skin has no main.bmp, so it is not a classic Winamp 2 skin.".into());
    }

    let mut images = HashMap::new();
    for (base, _) in &by_name {
        let Some((key, ext)) = base.rsplit_once('.') else { continue };
        if !(ext == "bmp" || ext == "png") || !SHEETS.contains(&key) || images.contains_key(key) {
            continue;
        }
        // Prefer the .bmp when both exist, and use the .png if the .bmp is broken.
        let bmp = find(&format!("{key}.bmp")).and_then(|d| decode(d, image::ImageFormat::Bmp));
        let sprite = bmp.or_else(|| find(&format!("{key}.png")).and_then(|d| decode(d, image::ImageFormat::Png)));
        match sprite {
            Some(s) => {
                images.insert(key.to_string(), s);
            }
            None => log::debug!("skin: couldn't read {base}"),
        }
    }
    if !images.contains_key("main") {
        return Err("This skin's main.bmp couldn't be read.".into());
    }

    let name = name.unwrap_or("Skin");
    let cut = name.len().saturating_sub(4);
    let name = match name.get(cut..) {
        Some(ext) if ext.eq_ignore_ascii_case(".wsz") || ext.eq_ignore_ascii_case(".zip") => &name[..cut],
        _ => name,
    };
    let letters = images.get("text").and_then(Letters::read);
    Ok(Skin {
        name: name.to_string(),
        ink: letters.as_ref().map_or_else(|| ink_on(&images["main"]), |l| l.color),
        letters,
        images,
        viscolor: find("viscolor.txt").map(|d| parse_viscolor(&decode_text(d))).unwrap_or(DEFAULT_VISCOLOR),
        pledit: find("pledit.txt").map(|d| parse_pledit(&decode_text(d))).unwrap_or(DEFAULT_PLEDIT),
    })
}

fn decode(bytes: &[u8], format: image::ImageFormat) -> Option<Sprite> {
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().ok()?.into_rgba8();
    Some(Sprite { w: img.width(), h: img.height(), px: img.into_raw() })
}

/// Skin text files are Windows-1252 (old skins) or UTF-8 (newer ones).
fn decode_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ',
        '\u{9d}', 'ž', 'Ÿ',
    ];
    bytes.iter().map(|&b| if (0x80..0xA0).contains(&b) { HIGH[(b - 0x80) as usize] } else { b as char }).collect()
}

/// viscolor.txt: lines like `24,33,41, // comment`. Missing or broken lines
/// keep the default colour.
pub fn parse_viscolor(text: &str) -> [Rgb; 24] {
    let mut out = DEFAULT_VISCOLOR;
    let mut i = 0;
    for raw in text.lines() {
        if i >= 24 {
            break;
        }
        let line = raw.split("//").next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        let nums = integers(line);
        if nums.len() >= 3 {
            out[i] = [byte(nums[0]), byte(nums[1]), byte(nums[2])];
        }
        i += 1;
    }
    out
}

/// The integers in a line (`-?\d+`), saturating.
fn integers(line: &str) -> Vec<i64> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let neg = bytes[i] == b'-' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit);
        if neg || bytes[i].is_ascii_digit() {
            let mut j = if neg { i + 1 } else { i };
            let mut n: i64 = 0;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                n = n.saturating_mul(10).saturating_add((bytes[j] - b'0') as i64);
                j += 1;
            }
            out.push(if neg { -n } else { n });
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

fn byte(n: i64) -> u8 {
    n.clamp(0, 255) as u8
}

/// "#00FF00", "00ff00" or "#abc"; anything else is the fallback. Winamp
/// reads only the first six digits, and some skins have more ("#00FF0000").
fn colour(value: Option<&String>, fallback: Rgb) -> Rgb {
    let Some(v) = value else { return fallback };
    let hex = v.trim();
    let hex = hex.strip_prefix('#').unwrap_or(hex);
    let len = hex.bytes().take_while(u8::is_ascii_hexdigit).count();
    let digit = |i: usize| u8::from_str_radix(&hex[i..i + 1], 16).unwrap_or(0);
    match len {
        6.. => [digit(0) * 16 + digit(1), digit(2) * 16 + digit(3), digit(4) * 16 + digit(5)],
        3 if hex.len() == 3 => [digit(0) * 17, digit(1) * 17, digit(2) * 17],
        _ => fallback,
    }
}

/// pledit.txt, an INI file: `[Text]` then `Normal=#00FF00`, `Current=`,
/// `NormalBG=`, `SelectedBG=` and `Font=`. Keys are case-insensitive and the
/// first one wins.
pub fn parse_pledit(text: &str) -> Pledit {
    let mut keys: HashMap<String, String> = HashMap::new();
    let mut section = String::new();
    for raw in text.lines() {
        let line = raw.split(';').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        if line.len() > 2 && line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_lowercase();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        if !section.is_empty() && section != "text" {
            continue;
        }
        keys.entry(k.trim().to_lowercase()).or_insert_with(|| v.trim().to_string());
    }
    Pledit {
        normal: colour(keys.get("normal"), DEFAULT_PLEDIT.normal),
        current: colour(keys.get("current"), DEFAULT_PLEDIT.current),
        normal_bg: colour(keys.get("normalbg"), DEFAULT_PLEDIT.normal_bg),
        selected_bg: colour(keys.get("selectedbg"), DEFAULT_PLEDIT.selected_bg),
        font: keys.get("font").filter(|f| !f.is_empty()).cloned(),
    }
}

// --- text.bmp: the skin's 5×6 pixel font ---------------------------------------

const ROW0: &str = "abcdefghijklmnopqrstuvwxyz\"@";
// Winamp's own order, 31 glyphs to the 155-px row.
const ROW1: &str = "0123456789….:()-'!_+\\/[]^&%,=$#";
const ROW2: &str = "ÅÖÄ?*";

/// The cell of the sheet a space shows: its background.
const SPACE: (u32, u32) = (150, 0);

/// Where a character's glyph sits in text.bmp: letters in either case, digits
/// and the punctuation the sheet has, with look-alikes for the rest (as in
/// Winamp and Webamp), accented letters as the plain letter. Anything else is
/// a space.
pub fn glyph(ch: char) -> (u32, u32) {
    let pos = |row: &str, c: char| row.chars().position(|r| r == c).map(|i| i as u32 * 5);
    if let Some(x) = ch.to_uppercase().next().and_then(|up| pos(ROW2, up)) {
        return (x, 12);
    }
    let c = match ch {
        '<' | '{' => '[',
        '>' | '}' => ']',
        ';' => ':',
        '`' | '’' | '‘' => '\'',
        '“' | '”' => '"',
        '~' | '–' | '—' => '-',
        '|' => '!',
        other => other,
    };
    let lower = c.to_lowercase().next().unwrap_or(c);
    if let Some(x) = pos(ROW0, lower).or_else(|| pos(ROW0, plain(lower))) {
        return (x, 0);
    }
    if let Some(x) = pos(ROW1, c) {
        return (x, 6);
    }
    SPACE
}

/// text.bmp's letters as shapes, so they can be drawn in other colours (the
/// playlist's). Skins draw them with shades, shadows and patterned or fading
/// backgrounds, so a dot's ink is how far its colour is from the background,
/// towards the colour of the letters.
pub struct Letters {
    /// How much ink each dot of the sheet's 155×18 has.
    ink: Vec<u8>,
    /// The letters' own colour.
    pub color: Rgb,
    /// The rows of a cell they fill, which differ between skins: the first
    /// one, and the one under the last.
    pub top: i32,
    pub base: i32,
}

/// The sheet's letters, digits and the rest: three rows of 31 cells of 5×6.
const TEXT_W: u32 = 155;
const TEXT_H: u32 = 18;

impl Letters {
    /// Reads the shapes off the sheet. None when letters or digits are
    /// missing, or can't be told from the background.
    pub fn read(sheet: &Sprite) -> Option<Self> {
        // The 26 letters, and the digits below them.
        let cells = || (0..26).map(|i| (i * 5, 0)).chain((0..10).map(|i| (i * 5, 6)));
        if sheet.w < 130 || sheet.h < 11 {
            return None;
        }
        // Colours with their alpha as a fourth part: see-through dots are background too.
        let at = |x: u32, y: u32| -> [f32; 4] {
            if x >= sheet.w || y >= sheet.h {
                return [0.0; 4];
            }
            let i = ((y * sheet.w + x) * 4) as usize;
            let a = sheet.px[i + 3] as f32;
            [sheet.px[i] as f32 * a / 255.0, sheet.px[i + 1] as f32 * a / 255.0, sheet.px[i + 2] as f32 * a / 255.0, a]
        };
        let paper = paper(sheet, at);
        let from_paper = |x: u32, y: u32| minus(at(x, y), paper[(y % 6) as usize]);

        // The ink: the commonest colour among those furthest from the
        // background (a tenth of a letter's dots at least), then each row's
        // own, as some fade from top to bottom.
        let dots = cells().flat_map(|(cx, cy)| (0..30).map(move |i| (cx + i % 5, cy + i / 5))).filter(|(_, y)| *y < sheet.h);
        let dots: Vec<(usize, [f32; 4])> = dots.map(|(x, y)| (y as usize % 6, from_paper(x, y))).collect();
        let far = |row: Option<usize>| {
            let mut far: Vec<f32> = dots.iter().filter(|(y, _)| row.is_none_or(|r| r == *y)).map(|(_, d)| length(*d)).collect();
            far.sort_unstable_by(f32::total_cmp);
            far.get(far.len() * 9 / 10).copied().unwrap_or(0.0)
        };
        let strongest = far(None);
        if strongest < MIN_CONTRAST {
            return None;
        }
        let ink = commonest(dots.iter().map(|(_, d)| *d).filter(|d| length(*d) > strongest * 0.75))?;
        let rows: [[f32; 4]; 6] = std::array::from_fn(|row| {
            let far = far(Some(row));
            let there = dots.iter().filter(|(y, d)| *y == row && length(*d) > far * 0.75 && dot(*d, ink) > 0.0).map(|(_, d)| *d);
            if far < strongest * 0.4 {
                ink
            } else {
                mean(there).unwrap_or(ink)
            }
        });
        let cover = |x: u32, y: u32| {
            if x >= sheet.w || y >= sheet.h {
                return 0;
            }
            let ink = rows[(y % 6) as usize];
            let share = dot(from_paper(x, y), ink) / dot(ink, ink);
            // Specks in the background go, and the letters' lighter dots gain a little.
            (((share - 0.12) / 0.6).clamp(0.0, 1.0) * 255.0) as u8
        };
        let mut letters = Letters {
            ink: (0..TEXT_W * TEXT_H).map(|i| cover(i % TEXT_W, i / TEXT_W)).collect(),
            color: {
                let c: [f32; 4] = std::array::from_fn(|i| paper[2][i] + ink[i]);
                std::array::from_fn(|i| (c[i] * 255.0 / c[3].max(1.0)).round().clamp(0.0, 255.0) as u8)
            },
            top: 0,
            base: 0,
        };
        // Letters have some ink, not all of it, and differ: anything else is a picture or a blank.
        let shape = |cell| letters.dots(cell).filter(|(_, _, ink)| *ink > 127).fold(0u32, |bits, (x, y, _)| bits | 1 << (y * 5 + x));
        let shapes: Vec<u32> = cells().map(shape).collect();
        let fine = shapes.iter().filter(|s| (3..=24).contains(&s.count_ones())).count();
        let distinct = shapes.iter().collect::<std::collections::HashSet<_>>().len();
        // A row counts when a third of them have a dot there (tails don't).
        let filled = |y: &i32| shapes.iter().filter(|s| *s >> (y * 5) & 31 != 0).count() * 3 >= shapes.len();
        letters.top = (0..6).find(filled)?;
        letters.base = (0..6).rfind(filled)? + 1;
        (fine >= 33 && distinct >= 24).then_some(letters)
    }

    /// The sheet has a character, or one that passes for it.
    pub fn has(&self, ch: char) -> bool {
        ch == ' ' || (glyph(ch) != SPACE && self.dots(glyph(ch)).any(|(_, _, ink)| ink > 127))
    }

    /// A glyph's dots with any ink, from its top left corner, and how much.
    pub fn dots(&self, (gx, gy): (u32, u32)) -> impl Iterator<Item = (i32, i32, u8)> + '_ {
        let dot = move |(x, y): (u32, u32)| (x as i32, y as i32, self.ink[((gy + y) * TEXT_W + gx + x) as usize]);
        (0..30).map(move |i| dot((i % 5, i / 5))).filter(|(_, _, ink)| *ink > 0)
    }
}

/// Letters closer to the background than this can't be told from it (about 20
/// steps of each colour).
const MIN_CONTRAST: f32 = 36.0;

/// A colour for letters on main.bmp's marquee: Winamp's green, or black where
/// the skin is too light for it.
fn ink_on(main: &Sprite) -> Rgb {
    let dots: Vec<f32> = (27..33.min(main.h))
        .flat_map(|y| (111..265.min(main.w)).map(move |x| ((y * main.w + x) * 4) as usize))
        .map(|i| 0.3 * main.px[i] as f32 + 0.59 * main.px[i + 1] as f32 + 0.11 * main.px[i + 2] as f32)
        .collect();
    let light = dots.iter().sum::<f32>() / dots.len().max(1) as f32;
    if light > 120.0 {
        [0, 0, 0]
    } else {
        [0, 224, 0]
    }
}

/// The background behind the letters, for each row of a cell: what the space
/// shows, or the sheet's commonest colour when it has no plain space.
fn paper(sheet: &Sprite, at: impl Fn(u32, u32) -> [f32; 4]) -> [[f32; 4]; 6] {
    let w = sheet.w.min(TEXT_W);
    if w == TEXT_W {
        let rows: [[f32; 4]; 6] = std::array::from_fn(|y| mean((0..5).map(|x| at(SPACE.0 + x, y as u32))).unwrap_or_default());
        if (0..30).all(|i| length(minus(at(SPACE.0 + i % 5, i / 5), rows[i as usize / 5])) < MIN_CONTRAST) {
            return rows;
        }
    }
    [commonest((0..w * 11).map(|i| at(i % w, i / w))).unwrap_or_default(); 6]
}

fn minus(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|i| a[i] - b[i])
}

fn dot(a: [f32; 4], b: [f32; 4]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn length(a: [f32; 4]) -> f32 {
    dot(a, a).sqrt()
}

fn mean(all: impl Iterator<Item = [f32; 4]>) -> Option<[f32; 4]> {
    let (sum, n) = all.fold(([0.0; 4], 0), |(sum, n), c| (std::array::from_fn(|i| sum[i] + c[i]), n + 1));
    (n > 0).then(|| sum.map(|v| v / n as f32))
}

/// The commonest colour, near ones counted together.
fn commonest(all: impl Iterator<Item = [f32; 4]>) -> Option<[f32; 4]> {
    let mut groups: HashMap<[i32; 4], Vec<[f32; 4]>> = HashMap::new();
    for c in all {
        groups.entry(c.map(|v| (v / 24.0).round() as i32)).or_default().push(c);
    }
    let (_, group) = groups.into_iter().max_by_key(|(key, group)| (group.len(), *key))?;
    mean(group.into_iter())
}

// --- A small RGBA canvas the mini player is composed on ------------------------

/// An RGBA picture at the skin's own 1× size.
#[derive(Clone, PartialEq, Eq)]
pub struct Pixmap {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

/// A rectangle in skin pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    fn intersect(self, o: Rect) -> Rect {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        let r = (self.x + self.w).min(o.x + o.w);
        let b = (self.y + self.h).min(o.y + o.h);
        Rect::new(x, y, (r - x).max(0), (b - y).max(0))
    }
}

impl Pixmap {
    pub fn new(w: u32, h: u32) -> Self {
        Self { w, h, px: vec![0; (w * h * 4) as usize] }
    }

    fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.w as i32, self.h as i32)
    }

    /// Fills a rectangle (no blending).
    pub fn fill(&mut self, r: Rect, rgba: [u8; 4]) {
        let r = r.intersect(self.bounds());
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                let i = ((y as u32 * self.w + x as u32) * 4) as usize;
                self.px[i..i + 4].copy_from_slice(&rgba);
            }
        }
    }

    /// Lays a colour over one dot, if it's inside `clip`.
    pub fn dot(&mut self, x: i32, y: i32, [r, g, b, a]: [u8; 4], clip: Rect) {
        let inside = self.bounds().intersect(clip);
        if x < inside.x || y < inside.y || x >= inside.x + inside.w || y >= inside.y + inside.h || a == 0 {
            return;
        }
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        let over = a as u32 * 255;
        let under = self.px[i + 3] as u32 * (255 - a as u32);
        for (px, c) in self.px[i..i + 3].iter_mut().zip([r, g, b]) {
            *px = ((c as u32 * over + *px as u32 * under) / (over + under)) as u8;
        }
        self.px[i + 3] = ((over + under) / 255) as u8;
    }

    /// Copies a `w`×`h` part of a sprite sheet at (`sx`, `sy`) to (`dx`, `dy`),
    /// clipped to the sheet, the picture and `clip`. See-through pixels (PNG
    /// skins) are blended.
    #[allow(clippy::too_many_arguments)]
    pub fn blit_clip(&mut self, src: &Sprite, sx: i32, sy: i32, w: i32, h: i32, dx: i32, dy: i32, clip: Rect) {
        // The part of the sheet that exists, moved to where it lands.
        let have = Rect::new(sx, sy, w, h).intersect(Rect::new(0, 0, src.w as i32, src.h as i32));
        let dest = Rect::new(dx + have.x - sx, dy + have.y - sy, have.w, have.h).intersect(self.bounds()).intersect(clip);
        for y in dest.y..dest.y + dest.h {
            let src_y = (y - dy + sy) as u32;
            for x in dest.x..dest.x + dest.w {
                let src_x = (x - dx + sx) as u32;
                let s = ((src_y * src.w + src_x) * 4) as usize;
                let d = ((y as u32 * self.w + x as u32) * 4) as usize;
                let a = src.px[s + 3] as u32;
                if a == 255 {
                    self.px[d..d + 4].copy_from_slice(&src.px[s..s + 4]);
                } else if a > 0 {
                    for c in 0..3 {
                        self.px[d + c] = ((src.px[s + c] as u32 * a + self.px[d + c] as u32 * (255 - a)) / 255) as u8;
                    }
                    self.px[d + 3] = self.px[d + 3].max(a as u8);
                }
            }
        }
    }

    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub fn blit(&mut self, src: &Sprite, sx: i32, sy: i32, w: i32, h: i32, dx: i32, dy: i32) {
        let all = self.bounds();
        self.blit_clip(src, sx, sy, w, h, dx, dy, all);
    }
}

/// A made-up text.bmp for tests, every cell but the space with a shape of its
/// own: `color` says what a dot looks like, given if it's part of one.
/// A small skin file that loads, its main window all one colour.
#[cfg(test)]
pub fn test_skin(rgb: [u8; 3]) -> Vec<u8> {
    use std::io::Write;
    let mut bmp = Cursor::new(Vec::new());
    image::RgbImage::from_pixel(275, 116, image::Rgb(rgb)).write_to(&mut bmp, image::ImageFormat::Bmp).expect("encode bmp");
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("Skin/MAIN.BMP", zip::write::SimpleFileOptions::default()).expect("start file");
    zip.write_all(bmp.get_ref()).expect("write file");
    zip.finish().expect("finish zip").into_inner()
}

#[cfg(test)]
pub fn test_sheet(w: u32, h: u32, color: impl Fn(u32, u32, bool) -> [u8; 4]) -> Sprite {
    let px = (0..w * h).flat_map(|i| color(i % w, i / w, test_shape(i % w, i / w))).collect();
    Sprite { w, h, px }
}

/// The shapes: a stem, and the cell's number in dots beside it.
#[cfg(test)]
fn test_shape(x: u32, y: u32) -> bool {
    let (cell, dx, dy) = (x / 5 + y / 6 * 31, x % 5, y % 6);
    let bit = (dx + dy * 3) % 7;
    (x / 5 * 5, y / 6 * 6) != SPACE && y < TEXT_H && dy < 5 && (dx == 0 || (dx < 4 && (cell + 1) >> bit & 1 == 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A real (tiny) BMP, so it decodes.
    fn bmp(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb(rgb));
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Bmp).expect("encode bmp");
        out.into_inner()
    }

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in files {
            w.start_file(*name, opts).expect("start file");
            w.write_all(data).expect("write file");
        }
        w.finish().expect("finish zip").into_inner()
    }

    fn viscolor() -> String {
        let mut lines = vec!["0,0,0, // background".to_string(), "24,33,41, // dots".to_string()];
        lines.extend((0..22).map(|i| format!("{},{},{} // colour {}", i * 10, 255 - i * 10, i, i + 2)));
        lines.join("\r\n")
    }

    const PLEDIT: &str = "[Text]\r\nNormal=#00FF00\r\nCurrent=#FFFFFF\r\nNormalBG=#000000\r\nSelectedBG=#0000FF\r\nFont=Arial";

    #[test]
    fn finds_files_case_insensitively_and_ignores_folders() {
        let main = bmp(275, 116, [10, 20, 30]);
        let small = bmp(4, 4, [200, 0, 0]);
        let png = {
            let mut out = Cursor::new(Vec::new());
            image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 4])).write_to(&mut out, image::ImageFormat::Png).expect("encode png");
            out.into_inner()
        };
        let vis = viscolor();
        let old = bmp(275, 116, [99, 99, 99]);
        let zip = zip_of(&[
            ("Skin/main.bmp", &old),
            ("Skin/MAIN.BMP", &main),
            ("Skin/Backup/main.bmp", &old),
            ("Skin/CButtons.bmp", &small),
            ("Skin/text.png", &png),
            ("Skin/EQMAIN.BMP", &small),
            ("__MACOSX/Skin/._main.bmp", b"junk"),
            ("viscolor.txt", vis.as_bytes()),
            ("pledit.txt", PLEDIT.as_bytes()),
        ]);
        let skin = parse_wsz(&zip, Some("Test.wsz")).expect("skin");
        assert_eq!(skin.name, "Test");
        let mut keys: Vec<&str> = skin.images.keys().map(String::as_str).collect();
        keys.sort();
        // Sheets the player doesn't draw (the equalizer here) aren't decoded.
        assert_eq!(keys, ["cbuttons", "main", "text"]);
        // Of the two main.bmp files side by side the later one wins, as in
        // Winamp; the one deeper down doesn't count.
        let main = skin.sprite("main").expect("main");
        assert_eq!((main.w, main.h), (275, 116));
        assert_eq!(&main.px[..4], &[10, 20, 30, 255]);
        assert_eq!(skin.viscolor.len(), 24);
        assert_eq!(skin.viscolor[0], [0, 0, 0]);
        assert_eq!(skin.viscolor[1], [24, 33, 41]);
        assert_eq!(skin.viscolor[2], [0, 255, 0]);
        assert_eq!(skin.viscolor[23], [210, 45, 21]);
        assert_eq!(
            skin.pledit,
            Pledit { normal: [0, 255, 0], current: [255, 255, 255], normal_bg: [0, 0, 0], selected_bg: [0, 0, 255], font: Some("Arial".into()) }
        );
    }

    #[test]
    fn uses_defaults_when_the_text_files_are_missing() {
        let skin = parse_wsz(&zip_of(&[("main.bmp", &bmp(2, 2, [0, 0, 0]))]), None).expect("skin");
        assert_eq!(skin.name, "Skin");
        assert_eq!(skin.viscolor, DEFAULT_VISCOLOR);
        assert_eq!(skin.pledit.normal, [0, 255, 0]);
        assert_eq!(skin.pledit, DEFAULT_PLEDIT);
    }

    #[test]
    fn fails_without_main_bmp() {
        let vis = viscolor();
        let zip = zip_of(&[("Skin/cbuttons.bmp", &bmp(2, 2, [0, 0, 0])), ("viscolor.txt", vis.as_bytes())]);
        let err = parse_wsz(&zip, None).expect_err("an error");
        assert!(err.contains("main.bmp"), "{err}");
    }

    #[test]
    fn fails_clearly_for_non_zip_data() {
        let err = parse_wsz(&[1, 2, 3, 4], None).expect_err("an error");
        assert!(err.to_lowercase().contains("skin"), "{err}");
    }

    #[test]
    fn skips_broken_sprites_but_not_a_broken_main() {
        let fake = [0x42, 0x4d, 1, 2, 3, 4, 5, 6];
        let skin = parse_wsz(&zip_of(&[("main.bmp", &bmp(2, 2, [0, 0, 0])), ("cbuttons.bmp", &fake)]), None).expect("skin");
        assert!(skin.sprite("cbuttons").is_none());
        let err = parse_wsz(&zip_of(&[("main.bmp", &fake)]), None).expect_err("an error");
        assert!(err.contains("main.bmp"), "{err}");
    }

    #[test]
    fn viscolor_falls_back_for_missing_or_broken_lines() {
        let colours = parse_viscolor("1,2,3\n\n// only a comment\n4,5\n300,-5,7");
        assert_eq!(colours[0], [1, 2, 3]);
        assert_eq!(colours[1], DEFAULT_VISCOLOR[1], "\"4,5\" has too few numbers");
        assert_eq!(colours[2], [255, 0, 7]);
        assert_eq!(colours[3], DEFAULT_VISCOLOR[3]);
        assert_eq!(colours.len(), 24);
    }

    #[test]
    fn pledit_reads_keys_case_insensitively_and_normalises_colours() {
        let p = parse_pledit("[text]\nnormal=00ff00\nCURRENT=#abcdef\nnormalbg=#101010\n");
        assert_eq!(p.normal, [0x00, 0xFF, 0x00]);
        assert_eq!(p.current, [0xAB, 0xCD, 0xEF]);
        assert_eq!(p.normal_bg, [0x10, 0x10, 0x10]);
        assert_eq!(p.selected_bg, [0x00, 0x00, 0xC6]);
        assert_eq!(p.font, None);
        // Other sections are ignored, shorthand colours expand, comments go.
        let p = parse_pledit("[Other]\nNormal=#123456\n[Text]\nNormal=#0f0 ; green\nFont=Arial\nfont=Tahoma");
        assert_eq!(p.normal, [0, 255, 0]);
        assert_eq!(p.font.as_deref(), Some("Arial"));
        // Winamp reads the first six digits of longer colours, and ignores broken ones.
        let p = parse_pledit("[Text]\nNormal=#00FF0080\nCurrent=12345\nNormalBG=zz0000");
        assert_eq!(p.normal, [0, 255, 0]);
        assert_eq!(p.current, DEFAULT_PLEDIT.current);
        assert_eq!(p.normal_bg, DEFAULT_PLEDIT.normal_bg);
    }

    /// An 8-bit, run-length encoded BMP (as Winamp's own base skin has):
    /// `rows` from the top, as palette indices.
    fn bmp_rle8(w: u32, palette: &[[u8; 3]], rows: &[&[u8]]) -> Vec<u8> {
        let mut data = Vec::new();
        for row in rows.iter().rev() {
            for &index in row.iter() {
                data.extend([1, index]);
            }
            data.extend([0, 0]);
        }
        data.extend([0, 1]);
        let offset = 14 + 40 + palette.len() as u32 * 4;
        let mut out = Vec::new();
        out.extend(b"BM");
        out.extend((offset + data.len() as u32).to_le_bytes());
        out.extend([0u8; 4]);
        out.extend(offset.to_le_bytes());
        out.extend(40u32.to_le_bytes());
        out.extend((w as i32).to_le_bytes());
        out.extend((rows.len() as i32).to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(8u16.to_le_bytes());
        out.extend(1u32.to_le_bytes()); // BI_RLE8
        out.extend((data.len() as u32).to_le_bytes());
        out.extend([0u8; 8]);
        out.extend((palette.len() as u32).to_le_bytes());
        out.extend([0u8; 4]);
        for c in palette {
            out.extend([c[2], c[1], c[0], 0]);
        }
        out.extend(data);
        out
    }

    #[test]
    fn reads_real_world_quirks() {
        // Run-length encoded 8-bit sheets, Windows paths with a folder that has
        // a space in it, mixed-case names, and no pledit.txt or viscolor.txt.
        let main = bmp_rle8(3, &[[0, 0, 0], [255, 0, 0], [0, 0, 255]], &[&[1, 2, 1], &[2, 1, 2]]);
        let zip = zip_of(&[("Zaxon Remake\\Main.BMP", &main), ("Zaxon Remake\\NUMBERS.bmp", &bmp(108, 13, [1, 2, 3]))]);
        let skin = parse_wsz(&zip, Some("ZaxonRemake1-0.WSZ")).expect("skin");
        assert_eq!(skin.name, "ZaxonRemake1-0");
        let main = skin.sprite("main").expect("main");
        assert_eq!((main.w, main.h), (3, 2));
        assert_eq!(&main.px[..8], &[255, 0, 0, 255, 0, 0, 255, 255], "the top row comes first");
        assert_eq!(&main.px[12..16], &[0, 0, 255, 255]);
        assert!(skin.sprite("numbers").is_some());
        assert!(skin.sprite("nums_ex").is_none());
        assert_eq!(skin.pledit, DEFAULT_PLEDIT);
        assert_eq!(skin.viscolor, DEFAULT_VISCOLOR);
    }

    #[test]
    fn text_glyphs() {
        assert_eq!(glyph('a'), (0, 0));
        assert_eq!(glyph('Z'), (125, 0));
        assert_eq!(glyph('@'), (135, 0));
        assert_eq!(glyph('0'), (0, 6));
        assert_eq!(glyph('…'), (50, 6));
        assert_eq!(glyph('.'), (55, 6));
        assert_eq!(glyph(':'), (60, 6));
        assert_eq!(glyph('-'), (75, 6));
        assert_eq!(glyph('—'), (75, 6));
        assert_eq!(glyph(','), (135, 6));
        assert_eq!(glyph('#'), (150, 6));
        assert_eq!(glyph('Å'), (0, 12));
        assert_eq!(glyph('ä'), (10, 12));
        assert_eq!(glyph('?'), (15, 12));
        assert_eq!(glyph('é'), glyph('e'));
        assert_eq!(glyph(' '), (150, 0));
        assert_eq!(glyph('漢'), (150, 0));
        // Look-alikes, as in Webamp: <> and {} are square brackets.
        assert_eq!(glyph('['), (110, 6));
        assert_eq!(glyph('<'), (110, 6));
        assert_eq!(glyph('}'), (115, 6));
        assert_eq!(glyph('ö'), (5, 12));
        assert_eq!(glyph('Ç'), glyph('c'));
    }

    /// Which dots of the sheet's first two rows are ink, as read and as they should be.
    fn read_shapes(sheet: &Sprite) -> Option<(Vec<bool>, Vec<bool>)> {
        let letters = Letters::read(sheet)?;
        let dots = || (0..TEXT_W * 12).map(|i| (i % TEXT_W, i / TEXT_W)).filter(|(x, y)| *x < sheet.w && *y < sheet.h);
        Some((dots().map(|(x, y)| letters.ink[(y * TEXT_W + x) as usize] > 127).collect(), dots().map(|(x, y)| test_shape(x, y)).collect()))
    }

    #[test]
    fn letters_come_off_their_background() {
        let grey = |v: u32| [v as u8, v as u8, v as u8, 255];
        // Light on dark, dark on light, fading from top to bottom, a noisy
        // background, see-through (PNG), and sheets taller or shorter than usual.
        let sheets: [(&str, Sprite); 7] = [
            ("light", test_sheet(155, 18, |_, _, ink| if ink { [0, 226, 0, 255] } else { [0, 0, 0, 255] })),
            ("dark", test_sheet(155, 18, |_, _, ink| if ink { [57, 57, 66, 255] } else { [0, 181, 255, 255] })),
            ("fading", test_sheet(155, 18, |_, y, ink| if ink { grey(150 + y % 6 * 20) } else { grey(y % 6 * 15) })),
            ("noisy", test_sheet(155, 18, |x, y, ink| if ink { grey(90) } else { grey(200 + (x * 7 + y * 13) % 5 * 4) })),
            ("see-through", test_sheet(155, 18, |_, _, ink| if ink { [0, 0, 0, 255] } else { [0, 0, 0, 0] })),
            ("tall", test_sheet(155, 74, |_, _, ink| if ink { grey(255) } else { grey(30) })),
            ("without a space", test_sheet(140, 12, |_, _, ink| if ink { grey(255) } else { grey(30) })),
        ];
        for (what, sheet) in &sheets {
            let (read, shapes) = read_shapes(sheet).unwrap_or_else(|| panic!("{what}: no letters"));
            assert!(read == shapes, "{what}: other shapes");
        }
        let letters = |i: usize| Letters::read(&sheets[i].1).expect("letters");
        assert_eq!(letters(0).color, [0, 226, 0]);
        assert_eq!(letters(1).color, [57, 57, 66]);
        assert_eq!(letters(4).color, [0, 0, 0]);
        // The rows they fill; some skins have theirs a row lower.
        assert_eq!((letters(0).top, letters(0).base), (0, 5));
        let lower = test_sheet(155, 18, |x, y, _| if y % 6 > 0 && test_shape(x, y - 1) { [255; 4] } else { [0, 0, 0, 255] });
        assert_eq!(Letters::read(&lower).map(|l| (l.top, l.base)), Some((1, 6)));
    }

    #[test]
    fn shadows_and_soft_edges_are_less_ink() {
        // White letters with a black shadow to their right, on blue.
        let sheet = test_sheet(155, 18, |x, y, ink| match ink {
            true => [255, 255, 255, 255],
            false if x % 5 > 0 && test_shape(x - 1, y) => [0, 0, 0, 255],
            false => [40, 40, 200, 255],
        });
        let (read, shapes) = read_shapes(&sheet).expect("letters");
        assert!(read == shapes);
        // Letters' dots half as dark as their stems are half ink.
        let sheet = test_sheet(155, 18, |x, _, ink| if !ink { [255; 4] } else if x % 5 == 3 { [150, 150, 150, 255] } else { [0, 0, 0, 255] });
        let letters = Letters::read(&sheet).expect("letters");
        let inks: std::collections::HashSet<(bool, bool)> = letters.dots(glyph('g')).map(|(x, _, ink)| (x == 3, ink == 255)).collect();
        assert_eq!(inks, [(false, true), (true, false)].into());
    }

    #[test]
    fn sheets_without_usable_letters_have_none() {
        let none = |sheet: Sprite| Letters::read(&sheet).is_none();
        assert!(none(test_sheet(155, 18, |_, _, _| [0, 0, 0, 255])), "blank");
        assert!(none(test_sheet(155, 18, |_, _, _| [0, 0, 0, 0])), "see-through");
        assert!(none(test_sheet(155, 18, |_, _, ink| if ink { [0, 0, 30, 255] } else { [0, 0, 20, 255] })), "ink like the background");
        assert!(none(test_sheet(155, 6, |_, _, ink| if ink { [255; 4] } else { [0, 0, 0, 255] })), "no digits");
        assert!(none(test_sheet(60, 18, |_, _, ink| if ink { [255; 4] } else { [0, 0, 0, 255] })), "half the letters");
        assert!(none(test_sheet(155, 18, |x, _, _| if x < 150 { [255; 4] } else { [0, 0, 0, 255] })), "all filled in");
        assert!(none(test_sheet(155, 18, |x, _, _| if x % 5 < 2 { [255; 4] } else { [0, 0, 0, 255] })), "stripes");
    }

    #[test]
    fn skins_have_an_ink() {
        let main = |c| bmp(275, 116, c);
        let sheet = |ink: [u8; 3]| {
            let s = test_sheet(155, 18, |_, _, on| if on { [ink[0], ink[1], ink[2], 255] } else { [0, 0, 0, 255] });
            let mut out = Cursor::new(Vec::new());
            image::RgbaImage::from_raw(s.w, s.h, s.px).expect("a picture").write_to(&mut out, image::ImageFormat::Png).expect("encode png");
            out.into_inner()
        };
        let skin = |files: &[(&str, &[u8])]| parse_wsz(&zip_of(files), None).expect("skin");
        // The letters' own colour; without letters green, or black on a light skin.
        let own = skin(&[("main.bmp", &main([0, 0, 0])), ("text.png", &sheet([200, 100, 0]))]);
        assert!(own.letters.is_some());
        assert_eq!(own.ink, [200, 100, 0]);
        let blank = skin(&[("main.bmp", &main([0, 0, 0])), ("text.png", &sheet([0, 0, 0]))]);
        assert!(blank.letters.is_none());
        assert_eq!(blank.ink, [0, 224, 0]);
        assert_eq!(skin(&[("main.bmp", &main([220, 220, 220]))]).ink, [0, 0, 0]);
    }

    #[test]
    fn dots_are_laid_over_the_picture() {
        let mut pm = Pixmap::new(2, 1);
        let all = Rect::new(0, 0, 2, 1);
        pm.dot(0, 0, [200, 100, 0, 128], all);
        assert_eq!(pm.px[..4], [200, 100, 0, 128]);
        pm.dot(0, 0, [0, 0, 0, 255], all);
        assert_eq!(pm.px[..4], [0, 0, 0, 255]);
        pm.dot(0, 0, [255, 255, 255, 51], all);
        assert_eq!(pm.px[..4], [51, 51, 51, 255]);
        // Outside the picture or the clip: nothing.
        pm.dot(2, 0, [255; 4], all);
        pm.dot(-1, 0, [255; 4], all);
        pm.dot(1, 0, [255; 4], Rect::new(0, 0, 1, 1));
        assert_eq!(pm.px[4..], [0; 4]);
    }

    #[test]
    fn blits_clip_to_the_sheet_and_the_picture() {
        let sheet = Sprite { w: 2, h: 2, px: [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [9, 9, 9, 255]].concat() };
        let mut pm = Pixmap::new(3, 3);
        // Asks for more than the sheet has, partly off the picture.
        pm.blit(&sheet, 0, 0, 5, 5, 1, 1);
        let at = |pm: &Pixmap, x: u32, y: u32| pm.px[((y * pm.w + x) * 4) as usize..][..4].to_vec();
        assert_eq!(at(&pm, 0, 0), [0, 0, 0, 0]);
        assert_eq!(at(&pm, 1, 1), [255, 0, 0, 255]);
        assert_eq!(at(&pm, 2, 2), [9, 9, 9, 255]);
        // A source offset, clipped to a rectangle.
        let mut pm = Pixmap::new(3, 3);
        pm.blit_clip(&sheet, 1, 0, 1, 2, 0, 0, Rect::new(0, 0, 3, 1));
        assert_eq!(at(&pm, 0, 0), [0, 255, 0, 255]);
        assert_eq!(at(&pm, 0, 1), [0, 0, 0, 0]);
    }
}

