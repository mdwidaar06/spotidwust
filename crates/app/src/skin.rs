//! Classic Winamp 2 skins (.wsz): a zip of BMP sprite sheets plus two small
//! text files, viscolor.txt (the visualiser's colours) and pledit.txt (the
//! playlist's). A port of the Tauri app's `src/skins/wsz.ts`: files match by
//! case-insensitive basename in any folder, Mac metadata is ignored, and
//! missing or broken text files fall back to the defaults. Sprite sheets are
//! decoded to RGBA once, when the skin loads, so drawing is plain copying.
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::Path;

pub type Rgb = [u8; 3];

/// Skin files bigger than this are refused (as in the Tauri app).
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
    Ok(Skin {
        name: name.to_string(),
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
// Winamp's own order, 31 glyphs to the 155-px row. (The Tauri app's table
// left out the "." after "…", so from there on it drew the glyph to the left.)
const ROW1: &str = "0123456789….:()-'!_+\\/[]^&%,=$#";
const ROW2: &str = "ÅÖÄ?*";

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
    (150, 0)
}

/// A lowercase accented Latin letter without its accent.
fn plain(c: char) -> char {
    const MAP: [(&str, char); 19] = [
        ("àáâãāăą", 'a'),
        ("çćĉċč", 'c'),
        ("ďđ", 'd'),
        ("èéêëēĕėęě", 'e'),
        ("ĝğġģ", 'g'),
        ("ĥħ", 'h'),
        ("ìíîïĩīĭįı", 'i'),
        ("ĵ", 'j'),
        ("ķ", 'k'),
        ("ĺļľŀł", 'l'),
        ("ñńņňŉ", 'n'),
        ("òóôõōŏő", 'o'),
        ("ŕŗř", 'r'),
        ("śŝşšß", 's'),
        ("ţťŧ", 't'),
        ("ùúûüũūŭůűų", 'u'),
        ("ŵ", 'w'),
        ("ýÿŷ", 'y'),
        ("źżž", 'z'),
    ];
    MAP.iter().find(|(set, _)| set.contains(c)).map(|(_, p)| *p).unwrap_or(c)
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

