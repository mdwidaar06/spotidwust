//! Text in the mini player, as pixel letters: the skin's own (text.bmp) when
//! it has them, else the built-in font (`pixelfont`). A line is laid out in
//! skin pixels and drawn on a 1× picture, which is shown with nearest-neighbour
//! scaling like the skin's sprites, so its dots are whole screen pixels at any
//! scale. What neither font has (Japanese, Cyrillic, emoji...) stays readable:
//! those stretches of a line go over the picture in a system font (see `over`).
use super::{cached, show};
use crate::app::Message;
use crate::pixelfont::{self, Glyph, BASE, GAP, HEIGHT};
use crate::skin::{self, Letters, Pixmap, Rect, Skin, Sprite};
use iced::widget::canvas::{self, Cache, Frame, Geometry};
use iced::widget::text::{Alignment as TextAlign, LineHeight, Shaping, Wrapping};
use iced::widget::{container, image, stack, Space};
use iced::{alignment, mouse, Color, Element, Font, Padding, Pixels, Point, Rectangle, Renderer, Size, Theme};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

/// The size of a system font next to the pixel letters, in skin pixels: its
/// small letters come out about as tall as theirs.
const SYSTEM: f32 = 9.0;
/// The skin's letters are 5 wide with their gap.
const CELL: i32 = 5;

/// The pixel letters a text is in.
#[derive(Clone, Copy)]
pub enum Face<'a> {
    Skin(&'a Letters),
    BuiltIn,
}

impl<'a> Face<'a> {
    pub fn of(skin: Option<&'a Skin>) -> Self {
        skin.and_then(|s| s.letters.as_ref()).map_or(Face::BuiltIn, Face::Skin)
    }

    /// The baseline (the row under the letters) that puts capitals in the
    /// middle of a space this tall.
    pub fn middle(self, height: i32) -> i32 {
        let capital = match self {
            Face::Skin(letters) => letters.base - letters.top,
            Face::BuiltIn => 7,
        };
        (height + capital) / 2
    }

    /// Which letters these are, for cache keys.
    pub fn id(self) -> usize {
        match self {
            Face::Skin(letters) => std::ptr::from_ref(letters) as usize,
            Face::BuiltIn => 0,
        }
    }
}

/// How letters are drawn.
#[derive(Clone, Copy)]
pub enum Ink<'a> {
    /// The skin's letters as they are on its sheet, and any others in their colour.
    Sheet(&'a Sprite),
    Flat([u8; 4]),
}

#[derive(Debug, Clone, PartialEq, Hash)]
enum Piece {
    /// A glyph of the skin's sheet.
    Cell((u32, u32)),
    /// One of the built-in font.
    Dots(Glyph),
    /// A stretch in a system font.
    System(String),
}

/// A line of text, laid out in skin pixels.
#[derive(Debug, Clone, Default, PartialEq, Hash)]
pub struct Line {
    pieces: Vec<(i32, Piece)>,
    /// How wide it is, and where a text after it would start.
    pub w: i32,
    pub advance: i32,
}

impl Line {
    /// Lays out a text; `font` is for what the pixel letters don't have.
    pub fn new(text: &str, face: Face, font: Font) -> Self {
        Self::lay(text, face, |run| system_width(run, font))
    }

    fn lay(text: &str, face: Face, measure: impl Fn(&str) -> i32) -> Self {
        let mut line = Line::default();
        // Spaces inside a system font's stretch belong to it: words that run
        // from right to left keep their order.
        let (mut run, mut spaces) = (String::new(), 0);
        for c in text.chars() {
            let space = pixelfont::glyph(c).is_some_and(|g| g.dots().next().is_none());
            if space && !run.is_empty() {
                spaces += 1;
            } else if space || pixelfont::glyph(c).is_some() {
                line.system(&mut run, &mut spaces, face, &measure);
                line.letter(c, face);
            } else if !pixelfont::unseen(c) {
                run.extend(std::iter::repeat_n(' ', std::mem::take(&mut spaces)));
                run.push(c);
            } else if !run.is_empty() && spaces == 0 {
                run.push(c);
            } else if let (Face::BuiltIn, Some((x, Piece::Dots(glyph)))) = (face, line.pieces.last_mut()) {
                *glyph = pixelfont::accented(*glyph, c);
                line.w = *x + glyph.w as i32;
                line.advance = line.w + GAP;
            }
        }
        line.system(&mut run, &mut spaces, face, &measure);
        line
    }

    /// The line with its letters `by` pixels further apart.
    pub fn spaced(mut self, by: i32) -> Self {
        for ((x, _), i) in self.pieces.iter_mut().zip(0..) {
            *x += i * by;
        }
        let more = by * (self.pieces.len() as i32 - 1).max(0);
        self.w += more;
        self.advance += more;
        self
    }

    /// Adds a character one of the pixel fonts has.
    fn letter(&mut self, c: char, face: Face) {
        let Face::Skin(letters) = face else {
            let glyph = pixelfont::glyph(c).unwrap_or_default();
            return self.push(Piece::Dots(glyph), glyph.w as i32, face);
        };
        // An all-capitals font spells these out.
        let spelled = match c {
            'æ' | 'Æ' => "ae",
            'œ' | 'Œ' => "oe",
            'þ' | 'Þ' => "th",
            'ß' | 'ẞ' => "ss",
            _ => "",
        };
        if !spelled.is_empty() {
            spelled.chars().for_each(|c| self.letter(c, face));
        } else if letters.has(c) {
            self.push(Piece::Cell(skin::glyph(c)), CELL, face);
        } else {
            let glyph = pixelfont::glyph(c).unwrap_or_default();
            self.push(Piece::Dots(glyph), glyph.w as i32, face);
        }
    }

    /// Adds the collected system font's stretch and the spaces after it.
    fn system(&mut self, run: &mut String, spaces: &mut usize, face: Face, measure: impl Fn(&str) -> i32) {
        if !run.is_empty() {
            let run = std::mem::take(run);
            let w = measure(&run);
            self.push(Piece::System(run), w, face);
        }
        for _ in 0..std::mem::take(spaces) {
            self.letter(' ', face);
        }
    }

    /// Adds a piece `w` wide. A skin's letters stand in cells, so anything
    /// else takes up whole ones, in the middle of them.
    fn push(&mut self, piece: Piece, w: i32, face: Face) {
        let (cells, gap) = match face {
            Face::Skin(_) => ((w + CELL - 1) / CELL * CELL, 0),
            Face::BuiltIn => (w, GAP),
        };
        self.pieces.push((self.advance + (cells - w) / 2, piece));
        self.w = self.advance + cells;
        self.advance = self.w + gap;
    }

    /// Draws the pixel letters from `x` on, standing on the baseline `base`,
    /// cut off at `clip`.
    pub fn paint(&self, pm: &mut Pixmap, face: Face, ink: Ink, (x, base): (i32, i32), clip: Rect) {
        let [r, g, b, a] = match (ink, face) {
            (Ink::Flat(c), _) => c,
            (Ink::Sheet(_), Face::Skin(Letters { color: [r, g, b], .. })) => [*r, *g, *b, 255],
            (Ink::Sheet(_), Face::BuiltIn) => return,
        };
        for (at, piece) in &self.pieces {
            let x = x + at;
            match (piece, ink, face) {
                (Piece::Cell((gx, gy)), Ink::Sheet(sheet), Face::Skin(letters)) => {
                    pm.blit_clip(sheet, *gx as i32, *gy as i32, 5, 6, x, base - letters.base, clip);
                }
                (Piece::Cell(cell), _, Face::Skin(letters)) => {
                    for (dx, dy, ink) in letters.dots(*cell) {
                        pm.dot(x + dx, base - letters.base + dy, [r, g, b, (ink as u32 * a as u32 / 255) as u8], clip);
                    }
                }
                (Piece::Dots(glyph), _, _) => {
                    for (dx, dy) in glyph.dots() {
                        pm.dot(x + dx, base - BASE as i32 + dy, [r, g, b, a], clip);
                    }
                }
                _ => {}
            }
        }
    }

    /// The stretches for a system font, and where they start.
    fn system_runs(&self) -> impl Iterator<Item = (i32, &str)> {
        self.pieces.iter().filter_map(|(x, piece)| if let Piece::System(run) = piece { Some((*x, run.as_str())) } else { None })
    }
}

/// A line in its place on a picture, in skin pixels.
#[derive(Clone, Hash)]
pub struct Placed {
    pub line: Line,
    /// Its left edge, and the baseline it stands on.
    pub at: (i32, i32),
    /// Where it's cut off.
    pub clip: Rect,
    pub color: [u8; 4],
}

impl Placed {
    /// Draws its pixel letters.
    pub fn paint(&self, pm: &mut Pixmap, face: Face) {
        self.line.paint(pm, face, Ink::Flat(self.color), self.at, self.clip);
    }
}

/// What the pixel letters don't have, in a system font: widgets to stack on
/// the picture of these lines, for those with any. Each is a layer of its own,
/// as the software renderer cuts text off at the edges of layers only.
pub fn over<'a>(lines: &[Placed], s: f32, font: Font) -> Vec<Element<'a, Message>> {
    let shows = |text: &&Placed| text.line.system_runs().any(|(x, _)| text.at.0 + x < text.clip.x + text.clip.w);
    let widget = |text: &Placed| {
        let clip = text.clip;
        let (w, h) = (clip.w as f32 * s, clip.h as f32 * s);
        let runs = canvas::Canvas::new(System { text: text.clone(), s, font }).width(w).height(h);
        let layer = stack![Space::new().width(w).height(h), runs].clip(true);
        container(layer).padding(Padding { left: clip.x as f32 * s, top: clip.y as f32 * s, ..Padding::ZERO }).into()
    };
    lines.iter().filter(shows).map(widget).collect()
}

/// A line's stretches in a system font, on a canvas as big as its clip.
struct System {
    text: Placed,
    s: f32,
    font: Font,
}

impl canvas::Program<Message> for System {
    type State = (Cache, Cell<u64>);

    fn draw(&self, (cache, last): &Self::State, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&self.text, self.s.to_bits(), self.font).hash(&mut h);
        vec![cached(cache, last, h.finish(), renderer, bounds.size(), |f| self.fill(f))]
    }
}

impl System {
    fn fill(&self, f: &mut Frame) {
        let Placed { line, at: (x, base), clip, color: [r, g, b, a] } = &self.text;
        for (at, run) in line.system_runs() {
            f.fill_text(canvas::Text {
                content: run.to_string(),
                position: Point::new((x + at - clip.x) as f32 * self.s, (base - BASE as i32 - clip.y) as f32 * self.s),
                max_width: f32::INFINITY,
                color: Color::from_rgba8(*r, *g, *b, *a as f32 / 255.0),
                size: Pixels(SYSTEM * self.s),
                line_height: LineHeight::Absolute(Pixels(HEIGHT as f32 * self.s)),
                font: self.font,
                // Not Left, which leaves right-to-left text at the far end of an endless line.
                align_x: TextAlign::Default,
                align_y: alignment::Vertical::Top,
                shaping: Shaping::Advanced,
            });
        }
    }
}

/// How wide a text is in a system font, in skin pixels. Kept, as the marquee
/// asks on every frame.
fn system_width(text: &str, font: Font) -> i32 {
    use iced::advanced::text::Paragraph as _;
    thread_local!(static WIDTHS: RefCell<HashMap<(String, Font), i32>> = RefCell::default());
    WIDTHS.with_borrow_mut(|widths| {
        if let Some(w) = widths.get(&(text.to_string(), font)) {
            return *w;
        }
        let measured = <Renderer as iced::advanced::text::Renderer>::Paragraph::with_text(iced::advanced::Text {
            content: text,
            bounds: Size::INFINITE,
            size: Pixels(SYSTEM),
            line_height: LineHeight::Relative(1.0),
            font,
            align_x: TextAlign::Default,
            align_y: alignment::Vertical::Top,
            shaping: Shaping::Advanced,
            wrapping: Wrapping::None,
        });
        let w = measured.min_width().ceil() as i32;
        if widths.len() > 500 {
            widths.clear();
        }
        widths.insert((text.to_string(), font), w);
        w
    })
}

/// Breaks a text into lines at most `width` skin pixels wide, between words
/// where there are any.
pub fn wrap(text: &str, width: i32, face: Face, font: Font) -> Vec<String> {
    wrap_with(text, width, |s| Line::new(s, face, font).w)
}

fn wrap_with(text: &str, width: i32, measure: impl Fn(&str) -> i32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let longer = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if measure(&longer) <= width {
                line = longer;
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            // A word too long for a line, or a text without spaces.
            for c in word.chars() {
                line.push(c);
                if line.chars().count() > 1 && measure(&line) > width {
                    line.pop();
                    lines.push(std::mem::take(&mut line));
                    line.push(c);
                }
            }
        }
        lines.push(line);
    }
    lines
}

/// A row of a [`label`]: a text on the left, cut off before one on the right.
pub struct Row {
    /// Its baseline, from the label's top.
    pub base: i32,
    pub left: String,
    pub right: String,
    /// The two texts' colours.
    pub colors: [[u8; 4]; 2],
}

/// Rows of text as a widget `size` skin pixels big.
pub fn label<'a>(rows: Vec<Row>, size: (i32, i32), s: f32, face: Face<'a>, font: Font) -> Element<'a, Message> {
    let (w, h) = size;
    let place = |row: Row| {
        let (left, right) = (Line::new(&row.left, face, font), Line::new(&row.right, face, font));
        let start = w - right.w;
        let edge = if right.w > 0 { start - 4 } else { w };
        [
            Placed { line: left, at: (0, row.base), clip: Rect::new(0, 0, edge, h), color: row.colors[0] },
            Placed { line: right, at: (start, row.base), clip: Rect::new(0, 0, w, h), color: row.colors[1] },
        ]
    };
    let lines: Vec<Placed> = rows.into_iter().flat_map(place).collect();
    let over = over(&lines, s, font);
    stack![canvas::Canvas::new(Label { lines, size, s, face }).width(w as f32 * s).height(h as f32 * s)].extend(over).into()
}

struct Label<'a> {
    lines: Vec<Placed>,
    size: (i32, i32),
    s: f32,
    face: Face<'a>,
}

impl canvas::Program<Message> for Label<'_> {
    type State = (Cache, Cell<u64>);

    fn draw(&self, (cache, last): &Self::State, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&self.lines, self.size, self.s.to_bits(), self.face.id()).hash(&mut h);
        vec![cached(cache, last, h.finish(), renderer, bounds.size(), |f| {
            let mut pm = Pixmap::new(self.size.0 as u32, self.size.1 as u32);
            self.lines.iter().for_each(|line| line.paint(&mut pm, self.face));
            picture(f, pm, self.s);
        })]
    }
}

/// Shows a 1× picture that fills the canvas.
pub fn picture(f: &mut Frame, pm: Pixmap, s: f32) {
    let size = (pm.w, pm.h);
    show(f, image::Handle::from_rgba(pm.w, pm.h, pm.px), (0.0, 0.0), size, s);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line whose system font is 9 px a letter wide.
    fn lay(text: &str, face: Face) -> Line {
        Line::lay(text, face, |run| run.chars().count() as i32 * 9)
    }

    /// The stretches of a line that are left to a system font, and where they start.
    fn system(line: &Line) -> Vec<(i32, &str)> {
        line.system_runs().collect()
    }

    /// A skin's letters: white on black, and the sheet they're from.
    fn skin_letters() -> (Letters, Sprite) {
        let sheet = skin::test_sheet(155, 18, |_, _, ink| if ink { [250, 250, 250, 255] } else { [10, 10, 10, 255] });
        (Letters::read(&sheet).expect("letters"), sheet)
    }

    #[test]
    fn lines_are_as_wide_as_their_letters() {
        let wide = |s: &str| lay(s, Face::BuiltIn).w;
        assert_eq!(wide(""), 0);
        assert_eq!(wide("A"), 4);
        assert_eq!(wide("Ai"), 6);
        assert_eq!(wide("3:45"), 16);
        assert_eq!(wide("0:00"), wide("9:59"));
        assert_eq!(lay("Ai", Face::BuiltIn).advance, 7, "and a gap before the next text");
        assert_eq!(lay("Ai!", Face::BuiltIn).spaced(2).w, 12);
        // A skin's take 5 px each, whatever they are; a wide one of ours two cells.
        let (letters, _) = skin_letters();
        let wide = |s: &str| lay(s, Face::Skin(&letters)).w;
        assert_eq!(wide("3:45"), 20);
        assert_eq!(wide("i ♪"), 15);
        assert_eq!(wide("★"), 10);
        assert_eq!(wide("Straße"), 7 * 5);
    }

    #[test]
    fn letters_come_from_the_skin_then_the_built_in_font_then_the_system() {
        let (letters, _) = skin_letters();
        let kinds = |text: &str, face| {
            let line = lay(text, face);
            let kind = |p: &Piece| match p {
                Piece::Cell(_) => 'c',
                Piece::Dots(_) => 'd',
                Piece::System(_) => 's',
            };
            line.pieces.iter().map(|(_, p)| kind(p)).collect::<String>()
        };
        assert_eq!(kinds("Aé♪ж", Face::BuiltIn), "ddds");
        assert_eq!(kinds("Aé♪ж", Face::Skin(&letters)), "ccds");
        // A skin that has letters and digits but nothing else.
        let short = skin::test_sheet(140, 11, |x, y, ink| if ink && (y < 6 || x < 50) { [255; 4] } else { [0, 0, 0, 255] });
        let short = Letters::read(&short).expect("letters");
        assert_eq!(kinds("Ab 1 (?)", Face::Skin(&short)), "cccccddd");
        // A skin without letters, or none at all.
        assert!(matches!(Face::of(None), Face::BuiltIn));
    }

    #[test]
    fn other_scripts_stay_in_one_piece() {
        // Words with the spaces between them, but not the ones around them.
        let line = lay("Кино - Группа крови (4:47)", Face::BuiltIn);
        assert_eq!(system(&line).iter().map(|(_, run)| *run).collect::<Vec<_>>(), ["Кино", "Группа крови"]);
        assert_eq!(line.pieces[0].0, 0);
        // "Кино" is 36 px here, then a gap, a space and its gap: the dash is at 41.
        assert_eq!(line.pieces[2].0, 41);
        // Joined emoji and accents of their own go with their letters.
        assert_eq!(system(&lay("a👩\u{200d}🎤b", Face::BuiltIn)).len(), 1);
        assert_eq!(system(&lay("й", Face::BuiltIn)), [(0, "й")]);
        assert_eq!(system(&lay("\u{200e}abc\u{fe0f}", Face::BuiltIn)), []);
        assert_eq!(lay("Jo\u{301}ga", Face::BuiltIn), lay("Jóga", Face::BuiltIn));
        // Next to a skin's letters they take whole cells, in the middle of them.
        let (letters, _) = skin_letters();
        let line = lay("aжж b", Face::Skin(&letters));
        assert_eq!(system(&line), [(6, "жж")]);
        assert_eq!(line.w, 5 + 20 + 5 + 5);
    }

    #[test]
    fn only_other_scripts_need_a_layer() {
        let layers = |text: &str, x: i32| {
            let line = Placed { line: lay(text, Face::BuiltIn), at: (x, 9), clip: Rect::new(20, 0, 50, 11), color: [255; 4] };
            over(&[line], 2.0, Font::DEFAULT).len()
        };
        assert_eq!(layers("Jóga ♪ (Live)", 20), 0);
        assert_eq!(layers("Группа крови", 20), 1);
        // Past the end of its place there's nothing to show.
        assert_eq!(layers("a Группа крови", 70), 0);
    }

    #[test]
    fn letters_are_drawn_in_their_ink() {
        let (letters, sheet) = skin_letters();
        let face = Face::Skin(&letters);
        let all = Rect::new(0, 0, 10, 6);
        let draw = |ink, clip| {
            let mut pm = Pixmap::new(10, 6);
            lay("ab", face).paint(&mut pm, face, ink, (0, 5), clip);
            pm
        };
        // As on the sheet, background and all.
        let mut copy = Pixmap::new(10, 6);
        copy.blit(&sheet, 0, 0, 10, 6, 0, 0);
        assert!(draw(Ink::Sheet(&sheet), all) == copy);
        // In another colour, on nothing.
        let flat = draw(Ink::Flat([1, 2, 3, 255]), all);
        for (dot, sheet) in flat.px.chunks(4).zip(copy.px.chunks(4)) {
            assert_eq!(dot, if sheet[0] > 100 { [1, 2, 3, 255] } else { [0; 4] });
        }
        // Cut off.
        let half = draw(Ink::Flat([1, 2, 3, 255]), Rect::new(0, 0, 5, 6));
        assert!(half.px.chunks(4).enumerate().all(|(i, dot)| i % 10 < 5 || dot == [0; 4]));
        // The built-in font stands on the same line, two dots taller.
        let mut pm = Pixmap::new(10, 11);
        lay("I", Face::BuiltIn).paint(&mut pm, Face::BuiltIn, Ink::Flat([9, 9, 9, 255]), (0, 9), Rect::new(0, 0, 10, 11));
        let rows: Vec<usize> = pm.px.chunks(40).map(|row| row.iter().filter(|v| **v == 9).count() / 3).collect();
        assert_eq!(rows, [0, 0, 3, 1, 1, 1, 1, 1, 3, 0, 0]);
    }

    #[test]
    fn text_wraps_between_words() {
        let wrap = |text: &str, width| wrap_with(text, width, |s| s.chars().count() as i32);
        assert_eq!(wrap("That skin couldn't be loaded", 12), ["That skin", "couldn't be", "loaded"]);
        assert_eq!(wrap("one\ntwo", 12), ["one", "two"]);
        // A word that doesn't fit is broken up.
        assert_eq!(wrap("a skin-file-name.wsz", 8), ["a", "skin-fil", "e-name.w", "sz"]);
        assert_eq!(wrap("ab", 0), ["a", "b"]);
    }
}
