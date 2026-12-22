//! The mini player's own pixel letters: a little 8-bit font for its look
//! without a skin, and for skins without usable letters of their own
//! (text.bmp, see `skin`). Letters are up to 8 dots wide and stand on a
//! shared baseline: capitals are 7 dots tall and small letters 5, with 2 dots
//! for accents above the capitals and 2 below the baseline. Digits are all as
//! wide, so times don't jump about.
//!
//! The plain letters are drawn below; accented Latin letters are put together
//! from a letter and its accent.
use std::collections::HashMap;
use std::sync::LazyLock;

/// A line's height, in dots.
pub const HEIGHT: usize = 11;
/// Rows above the baseline: a capital fills `CAP..BASE`, a small letter `X..BASE`.
pub const BASE: usize = 9;
const CAP: usize = 2;
const X: usize = 4;
/// The gap after a letter, and a space's width without it.
pub const GAP: i32 = 1;
const SPACE: u8 = 3;
/// The dots a row has room for.
const WIDEST: u8 = 8;

/// A letter's dots, a row a byte, the leftmost dot in the highest bit.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Glyph {
    pub w: u8,
    rows: [u8; HEIGHT],
}

impl Glyph {
    /// From rows of `#` and `.`: the 9 from a capital's top down, or all 11.
    fn drawn<'a>(rows: impl ExactSizeIterator<Item = &'a str>) -> Self {
        let mut glyph = Glyph::default();
        let top = HEIGHT - rows.len();
        for (y, row) in rows.enumerate() {
            glyph.w = row.len() as u8;
            glyph.rows[top + y] = bits(row);
        }
        glyph
    }

    /// The letter's dots, from its top left corner.
    pub fn dots(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.rows.iter().enumerate().flat_map(|(y, row)| (0..8).filter(move |x| row & (0x80 >> x) != 0).map(move |x| (x, y as i32)))
    }

    /// The first row with a dot in it.
    fn top(&self) -> usize {
        self.rows.iter().position(|r| *r != 0).unwrap_or(HEIGHT)
    }

    /// The letter with its dots moved to the right, `by` dots wider.
    fn moved(self, by: u8) -> Self {
        Glyph { w: self.w + by, rows: self.rows.map(|r| r >> by) }
    }

    /// The letter with `mark` on it.
    fn with(self, mark: Mark) -> Self {
        match mark {
            Mark::Above { even, odd } => self.under(if self.w.is_multiple_of(2) { even } else { odd }),
            Mark::Below(rows) => {
                let mut g = self;
                for (y, row) in rows.iter().enumerate() {
                    g.rows[BASE + y] |= bits(row) >> (g.w.saturating_sub(row.len() as u8) / 2);
                }
                g
            }
            Mark::Ogonek => {
                let mut g = Glyph { w: self.w.max(2), ..self };
                g.rows[BASE] |= 0x80 >> (g.w - 2);
                g.rows[BASE + 1] |= 0x80 >> (g.w - 1);
                g
            }
            Mark::Horn => {
                let top = self.top();
                // There has to be a letter, and room above and beside it.
                if !(1..HEIGHT).contains(&top) || self.w == WIDEST {
                    return self;
                }
                let mut g = Glyph { w: self.w + 1, ..self };
                g.rows[top] |= 0x80 >> (self.w - 1);
                g.rows[top - 1] |= 0x80 >> self.w;
                g
            }
            Mark::Comma => {
                // Two dots right of the stem's top: how a caron looks on ď, ľ and ť.
                let x = 9 - self.rows[self.top()].trailing_zeros() as u8;
                let mut g = Glyph { w: self.w.max(x + 1), ..self };
                g.rows[CAP] |= 0x80 >> x;
                g.rows[CAP + 1] |= 0x80 >> x;
                g
            }
        }
    }

    /// The letter with an accent over it, a row apart. A tall letter gives up
    /// a row for an accent of two or three; a second accent (Vietnamese) goes
    /// up beside the first, over the next letter if it's wide, or is left out
    /// where there's no room.
    fn under(self, accent: &[&str]) -> Self {
        let wide = accent[0].len() as u8;
        let mut g = if wide > self.w { Glyph { w: wide, rows: self.moved((wide - self.w) / 2).rows } } else { self };
        let top = if self.rows[X - 1].count_ones() <= 1 && self.rows[..X - 1].iter().all(|r| *r == 0) { X } else { self.top() };
        let mut x = (g.w - wide) / 2;
        let y = match top {
            X => X - 1 - accent.len(),
            CAP if accent.len() == 1 => 0,
            CAP => {
                let same = (CAP..BASE - 1).find(|y| g.rows[*y] == g.rows[*y + 1]).unwrap_or(CAP);
                g.rows.copy_within(CAP..same, CAP + 1);
                g.rows[CAP] = 0;
                0
            }
            1 if self.w < WIDEST => {
                x = self.w - 1;
                g.w = self.w + 1;
                0
            }
            _ => return self,
        };
        for (row, dots) in g.rows[y..].iter_mut().zip(accent) {
            *row |= bits(dots) >> x;
        }
        g
    }
}

fn bits(row: &str) -> u8 {
    row.bytes().enumerate().fold(0, |b, (x, dot)| if dot == b'#' { b | 0x80 >> x } else { b })
}

/// The glyph for a character, if the font has it.
pub fn glyph(c: char) -> Option<Glyph> {
    GLYPHS.get(&c).copied()
}

/// The letter with a combining accent (U+0300 and on) put on it; one the font
/// doesn't have changes nothing.
pub fn accented(letter: Glyph, accent: char) -> Glyph {
    COMBINING.iter().find(|(c, _)| *c == accent).map_or(letter, |(_, mark)| letter.with(*mark))
}

/// Characters that show nothing by themselves: accents for the letter before
/// them, joiners, direction marks and the like.
pub fn unseen(c: char) -> bool {
    let marks = matches!(c, '\u{300}'..='\u{36f}' | '\u{20e3}' | '\u{fe00}'..='\u{fe0f}');
    let format = matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    marks || format || c.is_control()
}

/// A small letter without its accents, for fonts that have none.
pub fn plain(c: char) -> char {
    if c.is_ascii() {
        return c;
    }
    let under = |letters: &str, plain: &str| letters.chars().position(|l| l == c).and_then(|i| plain.chars().nth(i));
    match ACCENTED.iter().find_map(|(_, letters, plain)| under(letters, plain)) {
        // Vietnamese letters have two.
        Some(letter) => plain(letter),
        None => under("ıȷđðħłŀøŧßƒ", "ijddhllotsf").unwrap_or(c),
    }
}

static GLYPHS: LazyLock<HashMap<char, Glyph>> = LazyLock::new(|| {
    let mut all = HashMap::new();
    for (letters, rows) in DRAWN {
        for (i, c) in letters.chars().enumerate() {
            all.insert(c, Glyph::drawn(rows.iter().map(|row| row.split(' ').nth(i).unwrap_or_default())));
        }
    }
    let space = Glyph { w: SPACE, ..Glyph::default() };
    all.extend(SPACES.chars().map(|c| (c, space)));
    for (letters, like) in ALIKE {
        let same = all[like];
        all.extend(letters.chars().map(|c| (c, same)));
    }
    for (mark, letters, plain) in ACCENTED {
        for (c, plain) in letters.chars().zip(plain.chars()) {
            // An accent takes the place of the dot.
            let plain = match (plain, mark) {
                ('i', Mark::Above { .. }) => 'ı',
                ('j', Mark::Above { .. }) => 'ȷ',
                _ => plain,
            };
            all.insert(c, all[&plain].with(*mark));
        }
    }
    all
});

/// The letters, drawn: each block names its letters, then has their rows from
/// a capital's top down to two dots under the baseline (blocks of 11 rows
/// start with the two for accents).
const DRAWN: &[(&str, &[&str])] = &[
    (
        "ABCDEFGHIJKLM",
        &[
            ".##. ###. .### ###. #### #### .### #..# ### ...# #..# #... #...#",
            "#..# #..# #... #..# #... #... #... #..# .#. ...# #..# #... ##.##",
            "#..# #..# #... #..# #... #... #... #..# .#. ...# #.#. #... #.#.#",
            "#### ###. #... #..# ###. ###. #.## #### .#. ...# ##.. #... #.#.#",
            "#..# #..# #... #..# #... #... #..# #..# .#. ...# #.#. #... #...#",
            "#..# #..# #... #..# #... #... #..# #..# .#. #..# #..# #... #...#",
            "#..# ###. .### ###. #### #... .### #..# ### .##. #..# #### #...#",
            ".... .... .... .... .... .... .... .... ... .... .... .... .....",
            ".... .... .... .... .... .... .... .... ... .... .... .... .....",
        ],
    ),
    (
        "NOPQRSTUVWXYZ",
        &[
            "#..# .###. ###. .###. ###. .### ##### #..# #...# #...# #...# #...# ####",
            "##.# #...# #..# #...# #..# #... ..#.. #..# #...# #...# #...# #...# ...#",
            "##.# #...# #..# #...# #..# #... ..#.. #..# #...# #...# .#.#. .#.#. ..#.",
            "#.## #...# ###. #...# ###. .##. ..#.. #..# #...# #.#.# ..#.. ..#.. ..#.",
            "#.## #...# #... #.#.# #.#. ...# ..#.. #..# .#.#. #.#.# .#.#. ..#.. .#..",
            "#..# #...# #... #..#. #..# ...# ..#.. #..# .#.#. ##.## #...# ..#.. #...",
            "#..# .###. #... .##.# #..# ###. ..#.. .##. ..#.. #...# #...# ..#.. ####",
            ".... ..... .... ..... .... .... ..... .... ..... ..... ..... ..... ....",
            ".... ..... .... ..... .... .... ..... .... ..... ..... ..... ..... ....",
        ],
    ),
    (
        "abcdefghijklm",
        &[
            ".... #... .... ...# .... .## .... #... # .# #... #. .....",
            ".... #... .... ...# .... .#. .... #... . .. #... #. .....",
            ".##. ###. .### .### .##. ### .### ###. # .# #..# #. ####.",
            "...# #..# #... #..# #..# .#. #..# #..# # .# #.#. #. #.#.#",
            ".### #..# #... #..# #### .#. #..# #..# # .# ##.. #. #.#.#",
            "#..# #..# #... #..# #... .#. #..# #..# # .# #.#. #. #.#.#",
            ".### ###. .### .### .### .#. .### #..# # .# #..# .# #.#.#",
            ".... .... .... .... .... ... ...# .... . .# .... .. .....",
            ".... .... .... .... .... ... ###. .... . #. .... .. .....",
        ],
    ),
    (
        "nopqrstuvwxyz",
        &[
            ".... .... .... .... ... .... ... .... ..... ..... .... .... ....",
            ".... .... .... .... ... .... .#. .... ..... ..... .... .... ....",
            "###. .##. ###. .### #.# .### ### #..# #...# #...# #..# #..# ####",
            "#..# #..# #..# #..# ##. #... .#. #..# #...# #...# #..# #..# ...#",
            "#..# #..# #..# #..# #.. .##. .#. #..# .#.#. #.#.# .##. #..# .##.",
            "#..# #..# #..# #..# #.. ...# .#. #..# .#.#. #.#.# #..# #..# #...",
            "#..# .##. ###. .### #.. ###. ..# .### ..#.. .#.#. #..# .### ####",
            ".... .... #... ...# ... .... ... .... ..... ..... .... ...# ....",
            ".... .... #... ...# ... .... ... .... ..... ..... .... ###. ....",
        ],
    ),
    (
        "0123456789",
        &[
            ".##. ..#. .##. .##. ...# #### .##. #### .##. .##.",
            "#..# .##. #..# #..# ..## #... #... ...# #..# #..#",
            "#..# ..#. ...# ...# .#.# #... #... ...# #..# #..#",
            "#..# ..#. ..#. .##. #..# ###. ###. ..#. .##. .###",
            "#..# ..#. .#.. ...# #### ...# #..# ..#. #..# ...#",
            "#..# ..#. #... #..# ...# #..# #..# .#.. #..# ...#",
            ".##. .### #### .##. ...# .##. .##. .#.. .##. .##.",
            ".... .... .... .... .... .... .... .... .... ....",
            ".... .... .... .... .... .... .... .... .... ....",
        ],
    ),
    (
        ".,:;!?'\"()[]{}<>/\\|",
        &[
            ". .. . .. # .##. # #.# .# #. ## ## ..# #.. ... ... ..# #.. #",
            ". .. . .. # #..# # #.# #. .# #. .# .#. .#. ... ... ..# #.. #",
            ". .. # .# # ...# . ... #. .# #. .# .#. .#. ..# #.. .#. .#. #",
            ". .. . .. # ..#. . ... #. .# #. .# #.. ..# .#. .#. .#. .#. #",
            ". .. . .. # ..#. . ... #. .# #. .# .#. .#. #.. ..# .#. .#. #",
            ". .. . .. . .... . ... #. .# #. .# .#. .#. .#. .#. #.. ..# #",
            "# .# # .# # ..#. . ... .# #. ## ## ..# #.. ..# #.. #.. ..# #",
            ". #. . #. . .... . ... .. .. .. .. ... ... ... ... ... ... #",
            ". .. . .. . .... . ... .. .. .. .. ... ... ... ... ... ... .",
        ],
    ),
    (
        "-_+=*&%#$@^~`",
        &[
            "... .... ..... .... ..... .##.. ##..# .#.#. ..#.. .###. .#. .... #.",
            "... .... ..... .... ..#.. #..#. ##..# .#.#. .#### #...# #.# .... .#",
            "... .... ..#.. .... #.#.# #.#.. ...#. ##### #.#.. #.### ... .... ..",
            "... .... ..#.. #### .###. .#... ..#.. .#.#. .###. #.#.# ... .#.# ..",
            "### .... ##### .... #.#.# #.#.# .#... ##### ..#.# #.##. ... #.#. ..",
            "... .... ..#.. #### ..#.. #..#. #..## .#.#. ####. #.... ... .... ..",
            "... .... ..#.. .... ..... .##.# #..## .#.#. ..#.. .###. ... .... ..",
            "... #### ..... .... ..... ..... ..... ..... ..... ..... ... .... ..",
            "... .... ..... .... ..... ..... ..... ..... ..... ..... ... .... ..",
        ],
    ),
    (
        "…–—·•„«»¡¿°²³¹ºª",
        &[
            "..... .... ...... . ... .... ..... ..... . .... .#. ##. ##. .#. .#. ##.",
            "..... .... ...... . ... .... ..... ..... . .... #.# ..# ..# ##. #.# ..#",
            "..... .... ...... . ... .... ..#.# #.#.. # ..#. .#. .#. .#. .#. .#. .##",
            "..... .... ...... . ### .... .#.#. .#.#. . .... ... #.. ..# .#. ... #.#",
            "..... #### ###### # ### .... #.#.. ..#.# # ..#. ... ### ##. ### ### .##",
            "..... .... ...... . ### .... .#.#. .#.#. # .#.. ... ... ... ... ... ...",
            "#.#.# .... ...... . ... .#.# ..#.# #.#.. # #... ... ... ... ... ... ...",
            "..... .... ...... . ... #.#. ..... ..... # #..# ... ... ... ... ... ...",
            "..... .... ...... . ... .... ..... ..... # .##. ... ... ... ... ... ...",
        ],
    ),
    (
        "£€¥¢×÷±½©®™§†µ",
        &[
            "..##. ..### #...# .... ... ..... ..#.. #...#.. .#####. .#####. ###.#.# .### .#. ....",
            ".#..# .#... .#.#. ..#. ... ..#.. ..#.. #...#.. #.....# #.....# .#..### #... .#. ....",
            ".#... ####. ..#.. .### ... ..... ##### #..#... #..##.# #.##..# .#..#.# .##. ### #..#",
            "###.. .#... ##### #.#. #.# ##### ..#.. ...#.## #.#...# #.#.#.# ....... #..# .#. #..#",
            ".#... ####. ..#.. #.#. .#. ..... ..#.. ..#...# #.#...# #.##..# ....... .##. .#. #..#",
            ".#... .#... ##### .### #.# ..#.. ..... .#...#. #..##.# #.#.#.# ....... ...# .#. #..#",
            "##### ..### ..#.. ..#. ... ..... ##### .#...## #.....# #.....# ....... ###. .#. ###.",
            "..... ..... ..... .... ... ..... ..... ....... .#####. .#####. ....... .... ... #...",
            "..... ..... ..... .... ... ..... ..... ....... ....... ....... ....... .... ... #...",
        ],
    ),
    (
        "♪♫♭♥♡★☆▶✓←→↑↓",
        &[
            "..#.. ..#### #.. ....... ....... ...#... ...#... ... ..... ..... ..... ..#.. ..#..",
            "..##. ..#..# #.. .##.##. .##.##. ...#... ..#.#.. ... ..... ..... ..... .###. ..#..",
            "..#.# ..#..# #.. ####### #..#..# ####### ###.### #.. ..... ..#.. ..#.. #.#.# ..#..",
            "..#.. ..#..# ##. ####### #.....# .#####. .#...#. ##. ....# .#... ...#. ..#.. ..#..",
            "..#.. ..#..# #.# .#####. .#...#. ..###.. .#.#.#. ### ...#. ##### ##### ..#.. #.#.#",
            "###.. .##.## #.# ..###.. ..#.#.. .##.##. .##.##. ##. #.#.. .#... ...#. ..#.. .###.",
            "##... .##.## ##. ...#... ...#... .#...#. .#...#. #.. .#... ..#.. ..#.. ..#.. ..#..",
            "..... ...... ... ....... ....... ....... ....... ... ..... ..... ..... ..... .....",
            "..... ...... ... ....... ....... ....... ....... ... ..... ..... ..... ..... .....",
        ],
    ),
    (
        "ıȷßæÆœŒøØłŁđĐðþÞħĦŧŦŋŊəƏ",
        &[
            ". .. .##. ....... .###### ....... .###### ..... .#### .#. .#... ...#. .###. #.#. #... #... .#... .#..#. ... ##### .... #..# .... ###.",
            ". .. #..# ....... #..#... ....... #..#... ..... #..## .#. .#... ..### .#..# .#.. #... ###. ###.. ###### .#. ..#.. .... ##.# .... ...#",
            "# .# #.#. .##.##. #..#... .##.##. #..#... .#### #..## .## .#.#. .###. .#..# #.#. ###. #..# .###. .#..#. ### ..#.. ###. ##.# .##. ...#",
            "# .# #..# ...#..# ######. #..#..# #..###. #..## #.#.# ##. .##.. #..#. ###.# .### #..# #..# .#..# .####. .#. .###. #..# #.## ...# ####",
            "# .# #..# .###### #..#... #..#### #..#... #.#.# ##..# .#. ##... #..#. .#..# #..# #..# #..# .#..# .#..#. ### ..#.. #..# #.## #### #..#",
            "# .# #..# #..#... #..#... #..#... #..#... ##..# ##..# .#. .#... #..#. .#..# #..# #..# ###. .#..# .#..#. .#. ..#.. #..# #..# #..# #..#",
            "# .# #.#. .###### #..#### .##.### .###### ####. ####. .#. .#### .###. .###. .##. ###. #... .#..# .#..#. ..# ..#.. #..# #..# .##. .##.",
            ". .# .... ....... ....... ....... ....... ..... ..... ... ..... ..... ..... .... #... .... ..... ...... ... ..... ...# ...# .... ....",
            ". #. .... ....... ....... ....... ....... ..... ..... ... ..... ..... ..... .... #... .... ..... ...... ... ..... ..#. ..#. .... ....",
        ],
    ),
    // The ring sits right on the A.
    (
        "Å",
        &[
            ".##.",
            "#..#",
            ".##.",
            "#..#",
            "#..#",
            "####",
            "#..#",
            "#..#",
            "#..#",
            "....",
            "....",
        ],
    ),
];

/// Spaces of any width.
const SPACES: &str = " \u{a0}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{200a}\u{202f}\u{205f}\u{3000}\t";

/// Characters drawn like another one.
const ALIKE: &[(&str, &char)] = &[
    ("’‘‛ʼʻ′´", &'\''),
    ("“”‟″", &'"'),
    ("‚", &','),
    ("‐‑", &'-'),
    ("‒−", &'–'),
    ("―", &'—'),
    ("‹", &'<'),
    ("›", &'>'),
    ("∙⋅‧", &'·'),
    ("●", &'•'),
    ("⁄∕", &'/'),
    ("¦", &'|'),
    ("♯", &'#'),
    ("♬", &'♫'),
    ("❤", &'♥'),
    ("►▸", &'▶'),
    ("✔", &'✓'),
    ("μ", &'µ'),
    ("ẞ", &'ß'),
    ("ƒ", &'f'),
    ("ŀ", &'l'),
    ("Ŀ", &'L'),
    ("Ð", &'Đ'),
];

#[derive(Clone, Copy)]
enum Mark {
    /// Over the letter: for letters an even and an odd number of dots wide.
    Above { even: &'static [&'static str], odd: &'static [&'static str] },
    /// Under the baseline.
    Below(&'static [&'static str]),
    Ogonek,
    Horn,
    Comma,
}

const GRAVE: Mark = Mark::Above { even: &["#.", ".#"], odd: &["#..", ".#."] };
const ACUTE: Mark = Mark::Above { even: &[".#", "#."], odd: &["..#", ".#."] };
const CIRCUMFLEX: Mark = Mark::Above { even: &[".##.", "#..#"], odd: &[".#.", "#.#"] };
const TILDE: Mark = Mark::Above { even: &[".#.#", "#.#."], odd: &[".#..#", "#.##."] };
const DIAERESIS: Mark = Mark::Above { even: &["#..#"], odd: &["#.#"] };
const RING: Mark = Mark::Above { even: &[".##.", "#..#", ".##."], odd: &[".#.", "#.#", ".#."] };
const MACRON: Mark = Mark::Above { even: &["####"], odd: &["###"] };
/// Also the breve: the same at this size.
const CARON: Mark = Mark::Above { even: &["#..#", ".##."], odd: &["#.#", ".#."] };
const DOT: Mark = Mark::Above { even: &["##"], odd: &["#"] };
const DOUBLE_ACUTE: Mark = Mark::Above { even: &[".#.#", ".#.#"], odd: &["#.#", "#.#"] };
const HOOK: Mark = Mark::Above { even: &["##", ".#"], odd: &["##.", ".#."] };
/// Also the comma below of Romanian.
const CEDILLA: Mark = Mark::Below(&[".#", "#."]);
const DOT_BELOW: Mark = Mark::Below(&["", "#"]);

/// Accented letters: the accent, the letters with it, and those without.
const ACCENTED: &[(Mark, &str, &str)] = &[
    (GRAVE, "ÀÈÌÒÙàèìòùǸǹẀẁỲỳ", "AEIOUaeiouNnWwYy"),
    (ACUTE, "ÁÉÍÓÚÝáéíóúýĆćĹĺŃńŔŕŚśŹźǴǵģḰḱḾḿṔṕẂẃǾǿǼǽ", "AEIOUYaeiouyCcLlNnRrSsZzGggKkMmPpWwØøÆæ"),
    (CIRCUMFLEX, "ÂÊÎÔÛâêîôûĈĉĜĝĤĥĴĵŜŝŴŵŶŷẐẑ", "AEIOUaeiouCcGgHhJjSsWwYyZz"),
    (TILDE, "ÃÑÕãñõĨĩŨũẼẽỸỹ", "ANOanoIiUuEeYy"),
    (DIAERESIS, "ÄËÏÖÜäëïöüÿŸẄẅẌẍ", "AEIOUaeiouyYWwXx"),
    (RING, "åŮů", "aUu"),
    (MACRON, "ĀĒĪŌŪāēīōūȲȳǢǣ", "AEIOUaeiouYyÆæ"),
    (CARON, "ĂĔĞĬŎŬăĕğĭŏŭ", "AEGIOUaegiou"),
    (CARON, "ČĎĚŇŘŠŤŽčěňřšžǍǎǏǐǑǒǓǔǦǧ", "CDENRSTZcenrszAaIiOoUuGg"),
    (Mark::Comma, "Ľľďť", "Lldt"),
    (DOT, "ĊĖĠİŻċėġżḂḃḊḋḞḟṀṁṖṗṠṡṪṫẊẋẎẏ", "CEGIZcegzBbDdFfMmPpSsTtXxYy"),
    (DOUBLE_ACUTE, "ŐŰőű", "OUou"),
    (CEDILLA, "ÇçŞşȘșŢţȚțĢĶķĻļŅņŖŗ", "CcSsSsTtTtGKkLlNnRr"),
    (Mark::Ogonek, "ĄąĘęĮįŲųǪǫ", "AaEeIiUuOo"),
    // Vietnamese: letters of their own first, then the tones on top.
    (Mark::Horn, "ƠơƯư", "OoUu"),
    (HOOK, "ẢảẺẻỈỉỎỏỦủỶỷ", "AaEeIiOoUuYy"),
    (DOT_BELOW, "ẠạẸẹỊịỌọỤụỴỵḌḍḤḥḲḳḶḷṂṃṆṇṚṛṢṣṬṭẈẉẒẓ", "AaEeIiOoUuYyDdHhKkLlMmNnRrSsTtWwZz"),
    (ACUTE, "ẤấẮắẾếỐốỚớỨứ", "ÂâĂăÊêÔôƠơƯư"),
    (GRAVE, "ẦầẰằỀềỒồỜờỪừ", "ÂâĂăÊêÔôƠơƯư"),
    (HOOK, "ẨẩẲẳỂểỔổỞởỬử", "ÂâĂăÊêÔôƠơƯư"),
    (TILDE, "ẪẫẴẵỄễỖỗỠỡỮữ", "ÂâĂăÊêÔôƠơƯư"),
    (DOT_BELOW, "ẬậẶặỆệỘộỢợỰự", "ÂâĂăÊêÔôƠơƯư"),
];

/// The accents that come as characters of their own, after the letter.
const COMBINING: &[(char, Mark)] = &[
    ('\u{300}', GRAVE),
    ('\u{301}', ACUTE),
    ('\u{302}', CIRCUMFLEX),
    ('\u{303}', TILDE),
    ('\u{304}', MACRON),
    ('\u{306}', CARON),
    ('\u{307}', DOT),
    ('\u{308}', DIAERESIS),
    ('\u{309}', HOOK),
    ('\u{30a}', RING),
    ('\u{30b}', DOUBLE_ACUTE),
    ('\u{30c}', CARON),
    ('\u{31b}', Mark::Horn),
    ('\u{323}', DOT_BELOW),
    ('\u{326}', CEDILLA),
    ('\u{327}', CEDILLA),
    ('\u{328}', Mark::Ogonek),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn letters_are_drawn_in_full() {
        let mut seen = HashSet::new();
        for (letters, rows) in DRAWN {
            assert!(rows.len() == HEIGHT || rows.len() == HEIGHT - CAP, "{letters}: {} rows", rows.len());
            let widths: Vec<usize> = rows[0].split(' ').map(str::len).collect();
            assert_eq!(widths.len(), letters.chars().count(), "{letters}");
            assert!(widths.iter().all(|w| (1..=8).contains(w)), "{letters}: {widths:?}");
            for row in *rows {
                assert_eq!(row.split(' ').map(str::len).collect::<Vec<_>>(), widths, "{letters}: {row}");
                assert!(row.bytes().all(|b| b"#. ".contains(&b)), "{letters}: {row}");
            }
        }
        // Nothing is in two tables, and accents come with a letter each.
        let drawn = DRAWN.iter().map(|(letters, _)| *letters);
        let accented = ACCENTED.iter().map(|(_, letters, plain)| {
            assert_eq!(letters.chars().count(), plain.chars().count(), "{letters}");
            *letters
        });
        for c in drawn.chain(accented).chain(ALIKE.iter().map(|(letters, _)| *letters)).chain([SPACES]).flat_map(str::chars) {
            assert!(seen.insert(c), "{c:?} is there twice");
        }
    }

    #[test]
    fn has_what_titles_need() {
        let more = "…‘’“”–—·♪ÀÉÎÕÜÅÇÑßæœøłžğőșệ€£©®™";
        for c in (' '..='~').chain(more.chars()) {
            let g = glyph(c).unwrap_or_else(|| panic!("no {c:?}"));
            assert_eq!(g.dots().next().is_none(), c == ' ', "{c:?}");
            assert!(g.dots().all(|(x, y)| (0..g.w as i32).contains(&x) && (0..HEIGHT as i32).contains(&y)), "{c:?}");
        }
        for c in ['ж', '語', '한', 'ع', '🎵'] {
            assert_eq!(glyph(c), None);
        }
    }

    #[test]
    fn letters_can_be_told_apart() {
        let mut seen: HashMap<Glyph, char> = HashMap::new();
        for c in ('!'..='~').chain('À'..='Ö').chain('Ø'..='ö').chain('ø'..='ÿ') {
            if let Some(other) = glyph(c).and_then(|g| seen.insert(g, c)) {
                panic!("{c} looks like {other}");
            }
        }
        for (_, letters, plain) in ACCENTED {
            // There's no room for a dot under a small y, or for a capital's second accent.
            for (c, plain) in letters.chars().zip(plain.chars()).filter(|(c, plain)| *c != 'ỵ' && (plain.is_ascii() || plain.is_lowercase())) {
                assert_ne!(glyph(c), glyph(plain), "{c} has no accent");
            }
        }
        let digits: HashSet<u8> = ('0'..='9').filter_map(glyph).map(|g| g.w).collect();
        assert_eq!(digits.len(), 1, "times would jump about");
    }

    #[test]
    fn letters_stand_on_the_line() {
        let rows = |c: char| {
            let g = glyph(c).expect("a glyph");
            let ys: Vec<usize> = g.dots().map(|(_, y)| y as usize).collect();
            (ys.iter().min().copied(), ys.iter().max().copied())
        };
        for c in ('A'..='Z').chain('0'..='9') {
            assert_eq!(rows(c), (Some(CAP), Some(BASE - 1)), "{c}");
        }
        for c in "acemnorsuvwxz".chars() {
            assert_eq!(rows(c), (Some(X), Some(BASE - 1)), "{c}");
        }
        for c in "gjpqy".chars() {
            assert_eq!(rows(c).1, Some(HEIGHT - 1), "{c}");
        }
    }

    #[test]
    fn accents_go_on_letters() {
        // The accent, a free row, and the letter.
        let (e, acute) = (glyph('e').expect("e"), glyph('é').expect("é"));
        assert_eq!(acute.w, e.w);
        assert_eq!(acute.rows[..X], [0, bits("..#"), bits(".#"), 0]);
        assert_eq!(acute.rows[X..], e.rows[X..]);
        // Accents that come as characters of their own make the same letters.
        let pairs = [('e', '\u{301}', 'é'), ('U', '\u{308}', 'Ü'), ('n', '\u{303}', 'ñ'), ('a', '\u{30a}', 'å'), ('c', '\u{327}', 'ç'), ('o', '\u{31b}', 'ơ'), ('ê', '\u{323}', 'ệ')];
        for (letter, accent, both) in pairs {
            assert_eq!(accented(glyph(letter).expect("a letter"), accent), glyph(both).expect("a glyph"), "{both}");
        }
        assert_eq!(accented(e, '\u{489}'), e);
        // Any of them on anything, over and over: the dots stay in the letter.
        let mut seen: HashSet<Glyph> = GLYPHS.values().copied().collect();
        let mut new: Vec<Glyph> = seen.iter().copied().collect();
        while let Some(letter) = new.pop() {
            assert!((1..=WIDEST).contains(&letter.w), "{letter:?}");
            for (accent, _) in COMBINING {
                let g = accented(letter, *accent);
                if seen.insert(g) {
                    new.push(g);
                }
            }
        }
        assert_eq!(['é', 'É', 'ệ', 'ø', 'ł', 'x', 'я'].map(plain), ['e', 'E', 'e', 'o', 'l', 'x', 'я']);
    }
}
