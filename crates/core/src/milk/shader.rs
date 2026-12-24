//! Turns the pixel shaders MilkDrop 2 presets bring along into WGSL.
//!
//! They are HLSL as pixel shaders 2 and 3 had it: a few functions and variables,
//! then `shader_body { … }`, which sets `ret` to a colour. One bends the last
//! picture (`Kind::Warp`), one makes what is shown of the new one (`Kind::Comp`).
//!
//! HLSL widens and narrows numbers by itself, writes to parts of vectors and
//! changes variables in the middle of a sum; WGSL does none of that. So every
//! value is known by its type here, and what can't stay inside a sum goes into a
//! line of its own before it.
//!
//! The files come from anywhere: work, depth and size all have an end, and so
//! has every loop on the graphics card. What isn't understood is an error.
use super::Preset;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;

/// The longest shader that is read, in bytes, and written.
const LONGEST: usize = 1 << 17;
const MOST_WRITTEN: usize = 1 << 20;
/// Tokens there may be once macros are spelled out, and steps to get there.
const MOST_TOKENS: usize = 100_000;
const MOST_WORK: usize = 1_000_000;
/// How deep things may be inside each other.
const DEEPEST: usize = 60;
/// A sum with more inside each other than this is cut in two.
const DEEP_SUM: u16 = 20;
/// Rounds all loops together may go for one pixel.
const ROUNDS: u32 = 1024;
/// Rounds a loop is counted as if nothing says how many it takes.
const USUAL_ROUNDS: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Warp,
    Comp,
}

/// The textures shaders can read, by their place in `Shader::textures` (one bit
/// each) and, counted from 1, in the bindings.
pub const TEXTURES: [&str; 10] = ["main", "blur1", "blur2", "blur3", "noise_lq", "noise_mq", "noise_hq", "noise_lq_lite", "noisevol_lq", "noisevol_hq"];
/// The side of each; 0 for those that go by the picture.
pub const SIDES: [u32; 10] = [0, 0, 0, 0, 256, 256, 256, 32, 32, 32];
/// From here on they have three dimensions.
pub const SOLID: usize = 8;

/// How many vectors of four `Values` are.
pub const VALUES: usize = 123;
/// Where the rotations start in them, and how many there are.
pub const ROTATIONS: usize = 27;
/// What a shader can read, in the order `Program::values` has it.
const HEAD: &str = "struct Values {
    now: vec4<f32>, heard: vec4<f32>, heard_att: vec4<f32>, aspect: vec4<f32>, texsize: vec4<f32>,
    rand_frame: vec4<f32>, rand_preset: vec4<f32>,
    roam_cos: vec4<f32>, roam_sin: vec4<f32>, slow_roam_cos: vec4<f32>, slow_roam_sin: vec4<f32>,
    q: array<vec4<f32>, 8>, hue: array<vec4<f32>, 4>, blur: array<vec4<f32>, 3>, way: vec4<f32>,
    rot: array<vec4<f32>, 96>,
}
@group(0) @binding(0) var<uniform> u: Values;
@group(0) @binding(1) var t_main: texture_2d<f32>;
@group(0) @binding(2) var t_blur1: texture_2d<f32>;
@group(0) @binding(3) var t_blur2: texture_2d<f32>;
@group(0) @binding(4) var t_blur3: texture_2d<f32>;
@group(0) @binding(5) var t_noise_lq: texture_2d<f32>;
@group(0) @binding(6) var t_noise_mq: texture_2d<f32>;
@group(0) @binding(7) var t_noise_hq: texture_2d<f32>;
@group(0) @binding(8) var t_noise_lq_lite: texture_2d<f32>;
@group(0) @binding(9) var t_noisevol_lq: texture_3d<f32>;
@group(0) @binding(10) var t_noisevol_hq: texture_3d<f32>;
@group(0) @binding(11) var s_fw: sampler;
@group(0) @binding(12) var s_fc: sampler;
@group(0) @binding(13) var s_pw: sampler;
@group(0) @binding(14) var s_pc: sampler;
struct Way { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) still: vec2<f32> }
var<private> uv: vec2<f32>;
var<private> uv_orig: vec2<f32>;
var<private> rad: f32;
var<private> ang: f32;
var<private> hue_shader: vec3<f32>;
var<private> ret: vec3<f32>;
var<private> rounds: u32;
";
/// The same grid as in the app's `milk.wgsl`.
const VERTEX_WARP: &str = "@vertex fn vs(@builtin(vertex_index) i: u32, @location(0) source: vec4<f32>) -> Way {
    let at = vec2<f32>(f32(i % 49u) / 24.0 - 1.0, f32(i / 49u) / 18.0 - 1.0);
    return Way(vec4<f32>(at, 0.0, 1.0), source.xy, vec2<f32>(at.x * 0.5 + 0.5, 0.5 - at.y * 0.5));
}
";
const VERTEX_COMP: &str = "@vertex fn vs(@builtin(vertex_index) i: u32) -> Way {
    let at = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return Way(vec4<f32>(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0), at, at);
}
";
/// Something that isn't a number would spread over the whole picture, frame by frame.
const CLEAN: &str = "fn clean(c: vec3<f32>) -> vec4<f32> {
    let odd = (bitcast<vec3<u32>>(c) & vec3<u32>(0x7f800000u)) == vec3<u32>(0x7f800000u);
    return vec4<f32>(clamp(select(c, vec3<f32>(0.0), odd), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
";

/// A shader, ready for the graphics card: `vs` and `fs`.
#[derive(Debug, Clone)]
pub struct Shader {
    pub code: String,
    /// Which of `TEXTURES` it reads.
    pub textures: u16,
    /// It reads picture files, which there are none of.
    pub pictures: bool,
    /// It uses the rotations, `rot_s1` and so on.
    pub rotations: bool,
    /// About how many colours it reads for one pixel; other work counts a little, too.
    pub cost: f32,
}

/// The shaders of a preset.
#[derive(Debug)]
pub struct Program {
    pub warp: Option<Shader>,
    pub comp: Option<Shader>,
}

impl Program {
    /// Takes far less than a frame, but not nothing: best not done while one is drawn.
    pub fn new(preset: &Preset) -> Result<Self, String> {
        if preset.simplified() {
            return Err("it needs pictures of its own".into());
        }
        let [warp, comp] = [Kind::Warp, Kind::Comp].map(|kind| {
            let source = &preset.shaders[kind as usize];
            (!source.is_empty()).then(|| translate(source, kind)).transpose()
        });
        let program = Self { warp: warp.map_err(|e| format!("warp shader: {e}"))?, comp: comp.map_err(|e| format!("comp shader: {e}"))? };
        if [&program.warp, &program.comp].into_iter().flatten().any(|shader| shader.pictures) {
            return Err("it needs pictures of its own".into());
        }
        Ok(program)
    }

    /// What costs more than this is best left out.
    pub const MOST: f32 = 100.0;

    /// About how many colours are read for one pixel of a picture. Nine in ten
    /// presets are below 35; hundreds are too much for a small graphics card.
    pub fn cost(&self) -> f32 {
        // A blur is read from much smaller pictures.
        let blurs = [0.0, 3.0, 4.0, 4.5][self.blurs()];
        [&self.warp, &self.comp].into_iter().flatten().map(|shader| shader.cost).sum::<f32>() + blurs
    }

    /// Which of `TEXTURES` they read.
    pub fn textures(&self) -> u16 {
        [&self.warp, &self.comp].into_iter().flatten().fold(0, |all, shader| all | shader.textures)
    }

    /// How many of the blurs have to be made, as each is made from the one before.
    pub fn blurs(&self) -> usize {
        (1..=3).rev().find(|i| self.textures() >> i & 1 == 1).unwrap_or(0)
    }

    pub fn rotations(&self) -> bool {
        [&self.warp, &self.comp].into_iter().flatten().any(|shader| shader.rotations)
    }
}

/// Whether shaders read pictures from files; a quick look at their text.
pub fn wants_pictures(source: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let plain = without_comments(source);
    let found = plain.split(|c| !word(c)).filter_map(|word| word.strip_prefix("sampler_")).any(|name| name != "state" && texture(name).0.is_none());
    found
}

/// Which texture a sampler's name (without `sampler_`) means, whether it goes
/// round at the edges if the name says so, and whether it blends between pixels.
fn texture(name: &str) -> (Option<usize>, Option<bool>, bool) {
    let known = |name: &str| TEXTURES.iter().position(|known| *known == name);
    let (wrap, blend, rest) = match name.split_once('_') {
        Some(("fw" | "wf" | "FW" | "WF", rest)) => (Some(true), true, rest),
        Some(("fc" | "cf" | "FC" | "CF", rest)) => (Some(false), true, rest),
        Some(("pw" | "wp" | "PW" | "WP", rest)) => (Some(true), false, rest),
        Some(("pc" | "cp" | "PC" | "CP", rest)) => (Some(false), false, rest),
        _ => (None, true, name),
    };
    (known(rest), wrap, blend)
}

type Res<T> = Result<T, String>;

fn fail<T>(why: impl Into<String>) -> Res<T> {
    Err(why.into())
}

// ---- Words ----

#[derive(Debug, Clone, Copy, PartialEq)]
enum Token<'a> {
    Word(&'a str),
    Number(&'a str),
    Sign(&'a str),
}

impl<'a> Token<'a> {
    fn text(self) -> &'a str {
        let (Token::Word(text) | Token::Number(text) | Token::Sign(text)) = self;
        text
    }
}

fn without_comments(source: &str) -> String {
    let mut plain = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(at) = rest.find('/') {
        plain.push_str(&rest[..at]);
        rest = &rest[at..];
        if rest.starts_with("//") {
            rest = &rest[rest.find('\n').unwrap_or(rest.len())..];
        } else if rest.starts_with("/*") {
            plain.push(' ');
            rest = rest.get(2..).and_then(|inside| inside.split_once("*/")).map_or("", |(_, after)| after);
        } else {
            plain.push('/');
            rest = &rest[1..];
        }
    }
    plain.push_str(rest);
    plain
}

fn lex<'a>(text: &'a str, out: &mut Vec<Token<'a>>) -> Res<()> {
    let bytes = text.as_bytes();
    let at = |i: usize| bytes.get(i).copied().unwrap_or(0);
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        match bytes[i] {
            c if c.is_ascii_whitespace() || c == b'`' || c == 0 => i += 1,
            c if c.is_ascii_alphabetic() || c == b'_' => {
                while word(at(i)) {
                    i += 1;
                }
                out.push(Token::Word(&text[start..i]));
            }
            c if c.is_ascii_digit() || (c == b'.' && at(i + 1).is_ascii_digit()) => {
                if c == b'0' && matches!(at(i + 1), b'x' | b'X') {
                    i += 2;
                    while at(i).is_ascii_hexdigit() {
                        i += 1;
                    }
                } else {
                    while at(i).is_ascii_digit() {
                        i += 1;
                    }
                    if at(i) == b'.' {
                        i += 1;
                        while at(i).is_ascii_digit() {
                            i += 1;
                        }
                    }
                    let sign = usize::from(matches!(at(i + 1), b'+' | b'-'));
                    if matches!(at(i), b'e' | b'E') && at(i + 1 + sign).is_ascii_digit() {
                        i += 1 + sign;
                        while at(i).is_ascii_digit() {
                            i += 1;
                        }
                    }
                }
                if matches!(at(i), b'f' | b'F' | b'h' | b'H' | b'u' | b'U' | b'l' | b'L') && !word(at(i + 1)) {
                    i += 1;
                }
                out.push(Token::Number(&text[start..i]));
            }
            c if c.is_ascii() => {
                let two = text.get(i..i + 2).is_some_and(|two| ["==", "!=", "<=", ">=", "&&", "||", "++", "--", "+=", "-=", "*=", "/=", "%=", "<<", ">>", "##"].contains(&two));
                i += 1 + usize::from(two);
                out.push(Token::Sign(&text[start..i]));
            }
            _ => {
                // Authors' names and the like. HLSL has nothing beyond ASCII.
                i += 1;
                while !text.is_char_boundary(i) {
                    i += 1;
                }
            }
        }
        if out.len() > MOST_TOKENS {
            return fail("too long");
        }
    }
    Ok(())
}

struct Macro<'a> {
    /// None if it's used without brackets.
    takes: Option<Vec<&'a str>>,
    body: Vec<Token<'a>>,
}

#[derive(Default)]
struct Macros<'a> {
    known: HashMap<&'a str, Macro<'a>>,
    work: usize,
}

impl<'a> Macros<'a> {
    /// Spells out all macros in `tokens`, but for those that are being spelled out.
    fn spell(&mut self, tokens: &[Token<'a>], active: &mut Vec<&'a str>, out: &mut Vec<Token<'a>>) -> Res<()> {
        if active.len() > DEEPEST {
            return fail("macros too deep");
        }
        let mut i = 0;
        while i < tokens.len() {
            self.work += 1;
            if self.work > MOST_WORK || out.len() > MOST_TOKENS {
                return fail("macros too long");
            }
            let token = tokens[i];
            i += 1;
            let (name, found) = match token {
                Token::Word(name) if !active.contains(&name) => (name, self.known.get(name)),
                _ => ("", None),
            };
            let Some(found) = found else {
                out.push(token);
                continue;
            };
            let mut body = found.body.clone();
            if let Some(names) = found.takes.clone() {
                if tokens.get(i) != Some(&Token::Sign("(")) {
                    out.push(token);
                    continue;
                }
                let (mut depth, mut given) = (0, vec![Vec::new()]);
                loop {
                    let Some(token) = tokens.get(i).copied() else { return fail(format!("{name}( has no end")) };
                    i += 1;
                    match token.text() {
                        "(" | "[" | "{" => depth += 1,
                        ")" | "]" | "}" => depth -= 1,
                        _ => {}
                    }
                    match token {
                        Token::Sign("(") if depth == 1 => {}
                        Token::Sign(")") if depth == 0 => break,
                        Token::Sign(",") if depth == 1 => given.push(Vec::new()),
                        _ => given.last_mut().into_iter().for_each(|part| part.push(token)),
                    }
                }
                if given.len() != names.len().max(1) {
                    return fail(format!("{name}() takes {}", names.len()));
                }
                let mut filled = Vec::with_capacity(body.len());
                for token in body {
                    match names.iter().position(|name| token == Token::Word(name)) {
                        Some(which) => filled.extend_from_slice(&given[which]),
                        None => filled.push(token),
                    }
                    self.work += 1;
                    if filled.len() > MOST_TOKENS || self.work > MOST_WORK {
                        return fail("macros too long");
                    }
                }
                body = filled;
            }
            self.work += body.len();
            active.push(name);
            let done = self.spell(&body, active, out);
            active.pop();
            done?;
        }
        Ok(())
    }

    /// The value of what follows `#if`.
    fn holds(&mut self, line: &[Token<'a>]) -> Res<bool> {
        let mut plain = Vec::new();
        let mut i = 0;
        while i < line.len() {
            if line[i] == Token::Word("defined") {
                let name = line[i + 1..].iter().find(|token| matches!(token, Token::Word(_)));
                plain.push(Token::Number(if name.is_some_and(|name| self.known.contains_key(name.text())) { "1" } else { "0" }));
                i += if line.get(i + 1) == Some(&Token::Sign("(")) { 4 } else { 2 };
            } else {
                plain.push(line[i]);
                i += 1;
            }
        }
        let mut spelled = Vec::new();
        self.spell(&plain, &mut Vec::new(), &mut spelled)?;
        let mut at = 0;
        Ok(Self::sum(&spelled, &mut at, 0, 0)? != 0.0)
    }

    fn sum(tokens: &[Token], at: &mut usize, least: u8, depth: usize) -> Res<f64> {
        if depth > DEEPEST {
            return fail("#if too deep");
        }
        let token = tokens.get(*at).copied();
        *at += 1;
        let mut left = match token {
            Some(Token::Number(text)) => number(text).0,
            Some(Token::Sign("!")) => f64::from(Self::sum(tokens, at, 9, depth + 1)? == 0.0),
            Some(Token::Sign("-")) => -Self::sum(tokens, at, 9, depth + 1)?,
            Some(Token::Sign("(")) => {
                let value = Self::sum(tokens, at, 0, depth + 1)?;
                *at += 1;
                value
            }
            Some(Token::Word(_)) => 0.0,
            _ => return fail("#if"),
        };
        while let Some((sign, level)) = tokens.get(*at).and_then(|token| Some((token.text(), level(token.text())?))).filter(|(_, level)| *level >= least) {
            *at += 1;
            let right = Self::sum(tokens, at, level + 1, depth + 1)?;
            left = match sign {
                "+" => left + right,
                "-" => left - right,
                "*" => left * right,
                "/" => left / right,
                "%" => left % right,
                "==" => f64::from(left == right),
                "!=" => f64::from(left != right),
                "<" => f64::from(left < right),
                ">" => f64::from(left > right),
                "<=" => f64::from(left <= right),
                ">=" => f64::from(left >= right),
                "&&" => f64::from(left != 0.0 && right != 0.0),
                _ => f64::from(left != 0.0 || right != 0.0),
            };
        }
        Ok(left)
    }
}

/// How tightly a sign between two values holds them.
fn level(sign: &str) -> Option<u8> {
    Some(match sign {
        "||" => 1,
        "&&" => 2,
        "==" | "!=" => 3,
        "<" | ">" | "<=" | ">=" => 4,
        "+" | "-" => 5,
        "*" | "/" | "%" => 6,
        _ => return None,
    })
}

/// A number and whether it's a whole one.
fn number(text: &str) -> (f64, bool) {
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return (i64::from_str_radix(hex, 16).unwrap_or(0) as f64, true);
    }
    let digits = text.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let whole = digits.bytes().all(|c| c.is_ascii_digit()) && !text.ends_with(['f', 'F', 'h', 'H']);
    let value = digits.parse::<f64>().unwrap_or(0.0).min(f32::MAX.into());
    (value, whole && value <= i32::MAX.into())
}

/// All tokens of a shader, after `#define` and its kind did their work.
fn preprocess(plain: &str) -> Res<Vec<Token<'_>>> {
    let (mut macros, mut out, mut waiting) = (Macros::default(), Vec::new(), Vec::new());
    // Whether each `#if` around holds, and whether one of its branches did.
    let mut inside: Vec<(bool, bool)> = Vec::new();
    for line in plain.lines() {
        let on = inside.iter().all(|(on, _)| *on);
        let Some(order) = line.trim_start_matches(|c: char| c.is_whitespace() || c == '`').strip_prefix('#') else {
            if on {
                lex(line, &mut waiting)?;
            }
            continue;
        };
        macros.spell(&waiting, &mut Vec::new(), &mut out)?;
        waiting.clear();
        let mut words = Vec::new();
        lex(order, &mut words)?;
        let name = words.get(1).map_or("", |token| token.text());
        match words.first().map_or("", |token| token.text()) {
            "define" if on => {
                let after = words.get(2..).unwrap_or_default();
                // Only a bracket right after the name takes something.
                let takes = order.split_once(name).is_some_and(|(_, rest)| rest.starts_with('('));
                let (takes, body) = match after.iter().position(|token| *token == Token::Sign(")")) {
                    Some(end) if takes => (Some(after[1..end].iter().filter(|token| matches!(token, Token::Word(_))).map(|token| token.text()).collect()), &after[end + 1..]),
                    _ => (None, after),
                };
                macros.known.insert(name, Macro { takes, body: body.to_vec() });
            }
            "undef" if on => {
                macros.known.remove(name);
            }
            "ifdef" => inside.push([macros.known.contains_key(name); 2].into()),
            "ifndef" => inside.push([!macros.known.contains_key(name); 2].into()),
            "if" => inside.push([on && macros.holds(&words[1..])?; 2].into()),
            "elif" => {
                let holds = macros.holds(&words[1..])?;
                let Some((on, done)) = inside.last_mut() else { return fail("#elif") };
                *on = holds && !*done;
                *done |= holds;
            }
            "else" => {
                let Some((on, done)) = inside.last_mut() else { return fail("#else") };
                (*on, *done) = (!*done, true);
            }
            "endif" => {
                inside.pop();
            }
            _ => {}
        }
        if inside.len() > DEEPEST {
            return fail("#if too deep");
        }
    }
    macros.spell(&waiting, &mut Vec::new(), &mut out)?;
    Ok(out)
}

// ---- Values ----

#[derive(Debug, Clone, Copy, PartialEq)]
enum Base {
    Float,
    Int,
    Bool,
    Nothing,
}
use Base::{Bool, Float, Int, Nothing};

/// `rows` × `cols`; vectors have one column. `many` is the length of an array, or 0.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ty {
    base: Base,
    rows: u8,
    cols: u8,
    many: u16,
}

impl Ty {
    const fn vec(base: Base, rows: u8) -> Self {
        Self { base, rows, cols: 1, many: 0 }
    }

    fn matrix(self) -> bool {
        self.cols > 1
    }

    fn scalar(self) -> bool {
        self.rows == 1 && self.many == 0
    }

    fn parts(self) -> usize {
        self.rows as usize * self.cols as usize * self.many.max(1) as usize
    }

    fn based(self, base: Base) -> Self {
        Self { base, ..self }
    }

    /// What is in an array.
    fn one(self) -> Self {
        Self { many: 0, ..self }
    }

    /// A matrix is turned round: WGSL counts its columns first, so those are HLSL's rows.
    fn name(self) -> String {
        let base = match self.base {
            Float => "f32",
            Int => "i32",
            Bool | Nothing => "bool",
        };
        match self {
            Ty { many: 1.., .. } => format!("array<{}, {}>", self.one().name(), self.many),
            Ty { cols: 2.., .. } => format!("mat{}x{}<{base}>", self.rows, self.cols),
            Ty { rows: 1, .. } => base.into(),
            _ => format!("vec{}<{base}>", self.rows),
        }
    }

    /// The type a word names.
    fn read(word: &str) -> Option<Self> {
        let (base, rest) = [("float", Float), ("half", Float), ("double", Float), ("fixed", Float), ("int", Int), ("uint", Int), ("bool", Bool)].into_iter().find_map(|(name, base)| Some((base, word.strip_prefix(name)?)))?;
        let side = |c: u8| (b'1'..=b'4').contains(&c).then_some(c - b'0');
        let (rows, cols) = match rest.as_bytes() {
            [] => (1, 1),
            [rows] => (side(*rows)?, 1),
            [rows, b'x', cols] => (side(*rows)?, side(*cols)?),
            _ => return None,
        };
        // A matrix with a single row or column is as good as a vector.
        let (rows, cols) = if rows == 1 { (cols, 1) } else { (rows, cols) };
        (cols == 1 || base == Float).then_some(Self { base, rows, cols, many: 0 })
    }
}

/// Something that can be written to: a variable, or some of its parts.
#[derive(Debug, Clone)]
struct Place {
    text: String,
    ty: Ty,
    parts: Vec<u8>,
}

#[derive(Debug, Clone)]
struct Val {
    ty: Ty,
    text: String,
    depth: u16,
    place: Option<Place>,
    /// Its value, if it's a plain number.
    number: Option<f64>,
}

impl Val {
    fn new(ty: Ty, text: impl Into<String>, depth: u16) -> Self {
        Self { ty, text: text.into(), depth, place: None, number: None }
    }

    fn number(value: f64, base: Base) -> Self {
        let text = if base == Int { format!("{}", value as i64) } else { format!("{:?}", (value as f32).clamp(f32::MIN, f32::MAX)) };
        Self { number: Some(value), ..Self::new(Ty::vec(base, 1), if value < 0.0 { format!("({text})") } else { text }, 0) }
    }

    /// Can be written several times over without doing anything twice.
    fn simple(&self) -> bool {
        self.number.is_some() || self.text.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    }
}

const PARTS: [char; 4] = ['x', 'y', 'z', 'w'];

#[derive(Debug, Clone)]
struct Symbol {
    ty: Ty,
    text: String,
    /// The number it started with, for guessing how long loops take.
    number: Option<f64>,
}

#[derive(Debug, Clone)]
struct Function {
    name: String,
    gives: Ty,
    /// The types it takes, and whether it writes to them.
    takes: Vec<(Ty, bool)>,
    cost: f32,
}

/// How a sampler that the shader declared itself reads.
#[derive(Debug, Clone, Copy)]
struct Reads {
    texture: Option<usize>,
    wrap: Option<bool>,
    blend: bool,
}

struct Writer<'a> {
    tokens: Vec<Token<'a>>,
    at: usize,
    kind: Kind,
    /// Statements of the function that is being written.
    out: String,
    /// Statements before all others.
    first: String,
    globals: String,
    functions: String,
    helpers: BTreeSet<&'static str>,
    scopes: Vec<HashMap<&'a str, Symbol>>,
    known: HashMap<&'a str, Vec<Function>>,
    samplers: HashMap<&'a str, Reads>,
    names: usize,
    depth: usize,
    /// What the function that is being written gives back; none in `shader_body`.
    gives: Option<Ty>,
    loops: usize,
    /// A loop's body used `continue`.
    continued: bool,
    written: usize,
    textures: u16,
    pictures: bool,
    rotations: bool,
    cost: f32,
}

/// Turns the text of one shader into WGSL.
pub fn translate(source: &str, kind: Kind) -> Res<Shader> {
    if source.len() > LONGEST {
        return fail("too long");
    }
    let plain = without_comments(source).replace("\\\r\n", " ").replace("\\\n", " ");
    let tokens = preprocess(&plain)?;
    let mut writer = Writer {
        tokens,
        at: 0,
        kind,
        out: String::new(),
        first: String::new(),
        globals: String::new(),
        functions: String::new(),
        helpers: BTreeSet::new(),
        scopes: vec![HashMap::new()],
        known: HashMap::new(),
        samplers: HashMap::new(),
        names: 0,
        depth: 0,
        gives: None,
        loops: 0,
        continued: false,
        written: 0,
        textures: 0,
        pictures: false,
        rotations: false,
        cost: 0.0,
    };
    writer.whole().map_err(|why| {
        let from = writer.at.saturating_sub(8);
        let near = writer.tokens[from.min(writer.tokens.len())..].iter().take(12).map(|token| token.text()).collect::<Vec<_>>().join(" ");
        format!("{why} (near: {near})")
    })?;
    Ok(writer.finish())
}

impl<'a> Writer<'a> {
    // ---- Reading ----

    fn peek(&self) -> &'a str {
        self.ahead(0)
    }

    fn ahead(&self, by: usize) -> &'a str {
        self.tokens.get(self.at + by).map_or("", |token| token.text())
    }

    fn eat(&mut self, text: &str) -> bool {
        let found = self.at < self.tokens.len() && self.peek() == text;
        self.at += usize::from(found);
        found
    }

    fn want(&mut self, text: &str) -> Res<()> {
        if self.eat(text) { Ok(()) } else { fail(format!("no '{text}'")) }
    }

    fn word(&mut self) -> Res<&'a str> {
        match self.tokens.get(self.at) {
            Some(Token::Word(word)) => {
                self.at += 1;
                Ok(word)
            }
            _ => fail("no name"),
        }
    }

    fn deeper<T>(&mut self, work: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        if self.depth >= DEEPEST {
            return fail("too deep");
        }
        self.depth += 1;
        let done = work(self);
        self.depth -= 1;
        done
    }

    // ---- Writing ----

    fn line(&mut self, text: &str) -> Res<()> {
        self.written += text.len();
        if self.written > MOST_WRITTEN {
            return fail("too much");
        }
        self.out.push_str(text);
        self.out.push('\n');
        Ok(())
    }

    fn name(&mut self, kind: char) -> String {
        self.names += 1;
        format!("{kind}{}", self.names)
    }

    /// Puts a value into a line of its own.
    fn apart(&mut self, value: Val) -> Res<Val> {
        if value.simple() {
            return Ok(Val { place: None, ..value });
        }
        let name = self.name('t');
        self.line(&format!("let {name}: {} = {};", value.ty.name(), value.text))?;
        Ok(Val::new(value.ty, name, 0))
    }

    /// A value made of others, `depth` deep.
    fn made(&mut self, ty: Ty, text: String, depth: u16) -> Res<Val> {
        self.cost += 0.02;
        let value = Val::new(ty, text, depth + 1);
        if depth < DEEP_SUM { Ok(value) } else { self.apart(value) }
    }

    /// The same value as another type, as HLSL would have it.
    fn turn(&mut self, value: Val, to: Ty) -> Res<Val> {
        let from = value.ty;
        if from == to {
            return Ok(value);
        }
        if from.many > 0 || to.many > 0 || from.base == Nothing || to.base == Nothing {
            return fail(format!("{} as {}", from.name(), to.name()));
        }
        let depth = value.depth;
        if from.matrix() || to.matrix() {
            let value = self.apart(value)?;
            let (t, name) = (&value.text, to.name());
            let row = |i: u8| if from.cols == to.cols { format!("{t}[{i}]") } else { format!("{t}[{i}].{}", &"xyzw"[..to.cols as usize]) };
            let text = match (from, to) {
                _ if from.scalar() => {
                    let value = self.turn(value, Ty::vec(Float, 1))?;
                    let row = format!("vec{}<f32>({})", to.cols, value.text);
                    format!("{name}({})", vec![row; to.rows as usize].join(", "))
                }
                _ if to.scalar() => format!("{t}[0].x"),
                _ if to.matrix() && from.matrix() && to.rows <= from.rows && to.cols <= from.cols => format!("{name}({})", (0..to.rows).map(row).collect::<Vec<_>>().join(", ")),
                (_, Ty { rows: 2, cols: 2, .. }) if from.rows == 4 && from.base == Float => format!("{name}({t}.xy, {t}.zw)"),
                (Ty { rows: 2, cols: 2, .. }, Ty { rows: 4, base: Float, .. }) => format!("{name}({t}[0], {t}[1])"),
                _ => return fail(format!("{} as {name}", from.name())),
            };
            return self.made(to, text, 1);
        }
        if let (Some(number), Float | Int, true) = (value.number, to.base, to.rows == 1) {
            return Ok(Val::number(if to.base == Int { number.trunc() } else { number }, to.base));
        }
        // First the kind of number, then how many.
        let mut value = value;
        let based = from.based(to.base);
        if from.base != to.base {
            let text = match (to.base, value.number) {
                (Float, Some(number)) => Val::number(number, Float).text,
                (Bool, _) if from.scalar() => format!("({} != {})", value.text, if from.base == Int { "0" } else { "0.0" }),
                (Bool, _) => format!("({} != {}())", value.text, from.name()),
                _ => format!("{}({})", based.name(), value.text),
            };
            value = self.made(based, text, depth)?;
        }
        match (from.rows, to.rows) {
            (a, b) if a == b => Ok(value),
            (1, _) => self.made(to, format!("{}({})", to.name(), value.text), value.depth),
            (a, b) if a > b => self.made(to, format!("{}.{}", value.text, &"xyzw"[..b as usize]), value.depth),
            _ => fail(format!("{} as {}", from.name(), to.name())),
        }
    }

    fn float(&mut self, value: Val) -> Res<Val> {
        let ty = value.ty.based(Float);
        self.turn(value, ty)
    }

    fn scalar(&mut self, value: Val, base: Base) -> Res<Val> {
        self.turn(value, Ty::vec(base, 1))
    }

    fn vector(&mut self, value: Val, rows: u8) -> Res<Val> {
        self.turn(value, Ty::vec(Float, rows))
    }

    /// The type two values take when they meet.
    fn common(a: Ty, b: Ty) -> Res<Ty> {
        if a.many > 0 || b.many > 0 || a.base == Nothing || b.base == Nothing {
            return fail("arrays in a sum");
        }
        let base = if a.base == Float || b.base == Float { Float } else { Int };
        let shape = match (a, b) {
            _ if a.scalar() => b,
            _ if b.scalar() => a,
            _ if a.matrix() != b.matrix() => return fail("a matrix and a vector in a sum"),
            _ => Ty { rows: a.rows.min(b.rows), cols: a.cols.min(b.cols), ..a },
        };
        Ok(shape.based(base))
    }

    /// Takes some parts of a value.
    fn swizzle(&mut self, value: Val, parts: &[u8]) -> Res<Val> {
        let ty = Ty::vec(value.ty.base, parts.len() as u8);
        if value.ty.scalar() {
            return if parts.len() == 1 { Ok(value) } else { self.turn(value, ty) };
        }
        if parts.len() == value.ty.rows as usize && parts.iter().enumerate().all(|(i, part)| i == *part as usize) {
            return Ok(value);
        }
        let letters: String = parts.iter().map(|part| PARTS[*part as usize]).collect();
        let mut taken = self.made(ty, format!("{}.{letters}", value.text), value.depth)?;
        taken.place = value.place.map(|place| {
            let parts = if place.parts.is_empty() { parts.to_vec() } else { parts.iter().map(|part| place.parts[*part as usize]).collect() };
            Place { parts, ..place }
        });
        Ok(taken)
    }

    fn assign(&mut self, place: &Place, value: Val) -> Res<()> {
        if place.parts.is_empty() {
            let value = self.turn(value, place.ty)?;
            return self.line(&format!("{} = {};", place.text, value.text));
        }
        let ty = Ty::vec(place.ty.base, place.parts.len() as u8);
        let value = self.turn(value, ty)?;
        if let [part] = place.parts[..] {
            return self.line(&format!("{}.{} = {};", place.text, PARTS[part as usize], value.text));
        }
        let mut value = self.apart(value)?;
        if value.text == place.text {
            // `uv.yx = uv`: the first part would be lost before the second is read.
            let name = self.name('t');
            self.line(&format!("let {name}: {} = {};", ty.name(), value.text))?;
            value.text = name;
        }
        for (part, letter) in place.parts.iter().zip(PARTS) {
            self.line(&format!("{}.{} = {}.{letter};", place.text, PARTS[*part as usize], value.text))?;
        }
        Ok(())
    }

    // ---- Sums ----

    /// With commas: the last one counts.
    fn list(&mut self) -> Res<Val> {
        let mut value = self.sum()?;
        while self.eat(",") {
            value = self.sum()?;
        }
        Ok(value)
    }

    fn sum(&mut self) -> Res<Val> {
        self.deeper(|w| {
            let left = w.choice()?;
            let sign = w.peek();
            if !matches!(sign, "=" | "+=" | "-=" | "*=" | "/=" | "%=") {
                return Ok(left);
            }
            w.at += 1;
            let Some(place) = left.place.clone() else { return fail("can't be written to") };
            let mut right = w.sum()?;
            if sign != "=" {
                right = w.binary(&sign[..1], Val { place: None, ..left.clone() }, right)?;
            }
            w.assign(&place, right)?;
            Ok(left)
        })
    }

    fn choice(&mut self) -> Res<Val> {
        let asked = self.level(1)?;
        if !self.eat("?") {
            return Ok(asked);
        }
        let yes = self.sum()?;
        self.want(":")?;
        let no = self.deeper(Self::choice)?;
        let mut ty = if yes.ty.base == Bool && no.ty.base == Bool { yes.ty } else { Self::common(yes.ty, no.ty)? };
        if ty.matrix() {
            return fail("a choice of matrices");
        }
        if asked.ty.rows > 1 && ty.rows != asked.ty.rows {
            ty.rows = if ty.rows == 1 { asked.ty.rows } else { ty.rows.min(asked.ty.rows) };
        }
        let asked = if asked.ty.rows > 1 { self.turn(asked, Ty::vec(Bool, ty.rows))? } else { self.scalar(asked, Bool)? };
        let (yes, no) = (self.turn(yes, ty)?, self.turn(no, ty)?);
        let depth = yes.depth.max(no.depth).max(asked.depth);
        self.made(ty, format!("select({}, {}, {})", no.text, yes.text, asked.text), depth)
    }

    fn level(&mut self, least: u8) -> Res<Val> {
        let mut left = self.unary()?;
        while let Some(found) = level(self.peek()).filter(|level| *level >= least) {
            let sign = self.peek();
            self.at += 1;
            let right = self.deeper(|w| w.level(found + 1))?;
            left = self.binary(sign, left, right)?;
        }
        Ok(left)
    }

    fn binary(&mut self, sign: &str, a: Val, b: Val) -> Res<Val> {
        let mut ty = Self::common(a.ty, b.ty)?;
        let logic = matches!(sign, "&&" | "||");
        if ty.matrix() {
            return self.matrices(sign, a, b, ty);
        }
        if logic {
            ty.base = Bool;
        }
        let compares = logic || level(sign).is_some_and(|level| level < 5);
        // A number beside a vector can stay one in a sum.
        let shape = |own: Ty| if own.scalar() && !compares { Ty::vec(ty.base, 1) } else { ty };
        let (a, b) = (self.turn(a.clone(), shape(a.ty))?, self.turn(b.clone(), shape(b.ty))?);
        let depth = a.depth.max(b.depth);
        let sign = match sign {
            "&&" if !ty.scalar() => "&",
            "||" if !ty.scalar() => "|",
            _ => sign,
        };
        // Plain numbers would be worked out right away, and that fails here.
        let by = if b.number == Some(0.0) && matches!(sign, "/" | "%") && ty.base == Float { "u.way.y" } else { &b.text };
        self.made(if compares { ty.based(Bool) } else { ty }, format!("({} {sign} {by})", a.text), depth)
    }

    fn matrices(&mut self, sign: &str, a: Val, b: Val, ty: Ty) -> Res<Val> {
        if !matches!(sign, "+" | "-" | "*" | "/") {
            return fail(format!("matrices and '{sign}'"));
        }
        let both = !a.ty.scalar() && !b.ty.scalar();
        let one = Ty::vec(Float, 1);
        let (a, b) = (if both || a.ty.matrix() { self.turn(a, ty)? } else { self.turn(a, one)? }, if both || b.ty.matrix() { self.turn(b, ty)? } else { self.turn(b, one)? });
        let (a, b) = (self.apart(a)?, self.apart(b)?);
        let part = |value: &Val, i: u8| if value.ty.matrix() { format!("{}[{i}]", value.text) } else { format!("vec{}<f32>({})", ty.cols, value.text) };
        let rows: Vec<String> = (0..ty.rows).map(|i| format!("{} {sign} {}", part(&a, i), part(&b, i))).collect();
        self.made(ty, format!("{}({})", ty.name(), rows.join(", ")), 1)
    }

    fn unary(&mut self) -> Res<Val> {
        let sign = self.peek();
        match sign {
            "-" | "+" | "!" => {
                self.at += 1;
                let value = self.deeper(Self::unary)?;
                let depth = value.depth;
                match (sign, value.number) {
                    ("+", _) => Ok(Val { place: None, ..value }),
                    ("-", Some(number)) => Ok(Val::number(-number, value.ty.base)),
                    ("-", _) if value.ty.matrix() => self.binary("*", value, Val::number(-1.0, Float)),
                    ("-", _) => {
                        let ty = value.ty.based(if value.ty.base == Bool { Int } else { value.ty.base });
                        let value = self.turn(value, ty)?;
                        self.made(ty, format!("(-{})", value.text), depth)
                    }
                    _ => {
                        let value = self.turn(value.clone(), value.ty.based(Bool))?;
                        self.made(value.ty, format!("(!{})", value.text), depth)
                    }
                }
            }
            "++" | "--" => {
                self.at += 1;
                let value = self.deeper(Self::unary)?;
                self.count(&value, sign)?;
                Ok(value)
            }
            // `(float3) x`
            "(" if Ty::read(self.ahead(1)).is_some() && self.ahead(2) == ")" => {
                let ty = Ty::read(self.ahead(1)).unwrap_or(Ty::vec(Float, 1));
                self.at += 3;
                let value = self.deeper(Self::unary)?;
                self.turn(value, ty)
            }
            _ => self.postfix(),
        }
    }

    /// `++` and `--`
    fn count(&mut self, value: &Val, sign: &str) -> Res<()> {
        let Some(place) = value.place.clone() else { return fail("can't be written to") };
        let next = self.binary(&sign[..1], Val { place: None, ..value.clone() }, Val::number(1.0, Int))?;
        self.assign(&place, next)
    }

    fn postfix(&mut self) -> Res<Val> {
        let mut value = self.primary()?;
        loop {
            match self.peek() {
                "." => {
                    self.at += 1;
                    let name = self.word()?;
                    value = self.member(value, name)?;
                }
                "[" => {
                    self.at += 1;
                    let index = self.list()?;
                    self.want("]")?;
                    value = self.index(value, index)?;
                }
                sign @ ("++" | "--") => {
                    self.at += 1;
                    let before = match self.peek() {
                        ";" | ")" => value.clone(),
                        _ => {
                            let name = self.name('t');
                            self.line(&format!("let {name} = {};", value.text))?;
                            Val::new(value.ty, name, 0)
                        }
                    };
                    self.count(&value, sign)?;
                    value = Val { place: None, ..before };
                }
                _ => return Ok(value),
            }
        }
    }

    fn member(&mut self, value: Val, name: &str) -> Res<Val> {
        if value.ty.matrix() {
            // `_m01` counts from 0, `_12` from 1.
            let (digits, from) = match name.strip_prefix("_m") {
                Some(digits) => (digits, b'0'),
                None => (name.strip_prefix('_').unwrap_or(""), b'1'),
            };
            let [row, col] = digits.as_bytes() else { return fail(format!(".{name}")) };
            let (row, col) = (row.wrapping_sub(from), col.wrapping_sub(from));
            if row >= value.ty.rows || col >= value.ty.cols {
                return fail(format!(".{name}"));
            }
            let place = value.place.as_ref().map(|place| Place { text: format!("{}[{row}][{col}]", place.text), ty: Ty::vec(Float, 1), parts: Vec::new() });
            return Ok(Val { place, ..Val::new(Ty::vec(Float, 1), format!("{}[{row}][{col}]", value.text), value.depth + 1) });
        }
        let parts: Option<Vec<u8>> = name.chars().map(|c| ["xyzw", "rgba", "stpq"].iter().find_map(|names| names.find(c)).map(|i| i as u8)).collect();
        match parts {
            Some(parts) if (1..=4).contains(&parts.len()) && value.ty.many == 0 && value.ty.base != Nothing && parts.iter().all(|part| *part < value.ty.rows) => self.swizzle(value, &parts),
            _ => fail(format!(".{name}")),
        }
    }

    fn index(&mut self, value: Val, index: Val) -> Res<Val> {
        let index = self.scalar(index, Int)?;
        let (one, count) = match value.ty {
            ty @ Ty { many: 1.., .. } => (ty.one(), ty.many as usize),
            ty if ty.matrix() => (Ty::vec(Float, ty.cols), ty.rows as usize),
            ty if ty.scalar() => return Ok(value),
            ty => (Ty::vec(ty.base, 1), ty.rows as usize),
        };
        if index.number.is_some_and(|i| !(0.0..count as f64).contains(&i)) {
            return fail("beyond the end");
        }
        // Only what is in a variable can be looked through.
        let text = if value.place.as_ref().is_some_and(|place| place.parts.is_empty()) || index.number.is_some() {
            value.text.clone()
        } else {
            let name = self.name('t');
            self.line(&format!("var {name} = {};", value.text))?;
            name
        };
        let depth = value.depth.max(index.depth);
        let place = value.place.filter(|place| place.parts.is_empty()).map(|place| Place { text: format!("{}[{}]", place.text, index.text), ty: one, parts: Vec::new() });
        let text = format!("{text}[{}]", index.text);
        self.cost += 0.02;
        Ok(Val { place, ..Val::new(one, text, depth + 1) })
    }

    fn primary(&mut self) -> Res<Val> {
        let Some(token) = self.tokens.get(self.at).copied() else { return fail("ends too soon") };
        self.at += 1;
        match token {
            Token::Number(text) => {
                let (value, whole) = number(text);
                Ok(Val::number(value, if whole { Int } else { Float }))
            }
            Token::Sign("(") => {
                let value = self.list()?;
                self.want(")")?;
                Ok(value)
            }
            Token::Word(name) if self.peek() == "(" => {
                self.at += 1;
                self.call(name)
            }
            Token::Word("true") => Ok(Val::new(Ty::vec(Bool, 1), "true", 0)),
            Token::Word("false") => Ok(Val::new(Ty::vec(Bool, 1), "false", 0)),
            Token::Word(name) => self.variable(name),
            Token::Sign(sign) => {
                self.at -= 1;
                fail(format!("a value, not '{sign}'"))
            }
        }
    }

    fn variable(&mut self, name: &'a str) -> Res<Val> {
        let found = self.found(name)?;
        let sign = if self.peek() == "." { self.ahead(2) } else { self.peek() };
        if found.place.is_some() || !matches!(sign, "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "++" | "--") {
            return Ok(found);
        }
        // Writing to what is only given makes it a variable for the rest of the shader.
        let (ty, text) = (found.ty, self.name('v'));
        writeln!(self.globals, "var<private> {text}: {};", ty.name()).ok();
        writeln!(self.first, "{text} = {};", found.text).ok();
        self.scopes[0].insert(name, Symbol { ty, text, number: None });
        self.found(name)
    }

    fn found(&mut self, name: &str) -> Res<Val> {
        if let Some(symbol) = self.scopes.iter().rev().find_map(|scope| scope.get(name)) {
            let place = Place { text: symbol.text.clone(), ty: symbol.ty, parts: Vec::new() };
            return Ok(Val { place: Some(place), ..Val::new(symbol.ty, symbol.text.clone(), 0) });
        }
        let own = |rows: u8| Val { place: Some(Place { text: name.into(), ty: Ty::vec(Float, rows), parts: Vec::new() }), ..Val::new(Ty::vec(Float, rows), name, 0) };
        let read = |rows: u8, text: &str| Ok(Val::new(Ty::vec(Float, rows), text, 1));
        let half_turn = std::f64::consts::PI;
        match name {
            "uv" | "uv_orig" => return Ok(own(2)),
            "ret" | "hue_shader" => return Ok(own(3)),
            "rad" | "ang" => return Ok(own(1)),
            "M_PI" => return Ok(Val::number(half_turn, Float)),
            "M_PI_2" => return Ok(Val::number(half_turn * 2.0, Float)),
            "M_INV_PI_2" => return Ok(Val::number(0.5 / half_turn, Float)),
            "aspect" | "texsize" | "rand_frame" | "rand_preset" | "roam_cos" | "roam_sin" | "slow_roam_cos" | "slow_roam_sin" => return read(4, &format!("u.{name}")),
            "texsize_main" => return read(4, "u.texsize"),
            _ => {}
        }
        for (group, names) in [("now", ["time", "fps", "frame", "progress"]), ("heard", ["bass", "mid", "treb", "vol"]), ("heard_att", ["bass_att", "mid_att", "treb_att", "vol_att"])] {
            if let Some(i) = names.iter().position(|known| *known == name) {
                return read(1, &format!("u.{group}.{}", PARTS[i]));
            }
        }
        if let Some(i) = name.strip_prefix('q').and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=32).contains(n)) {
            return read(1, &format!("u.q[{}].{}", (i - 1) / 4, PARTS[(i - 1) % 4]));
        }
        if let [b'_', b'q', group @ b'a'..=b'h'] = name.as_bytes() {
            return read(4, &format!("u.q[{}]", group - b'a'));
        }
        if let Some(name) = name.strip_prefix("texsize_") {
            let side = texture(name).0.map(|i| SIDES[i]).filter(|side| *side > 0).unwrap_or(256);
            self.pictures |= texture(name).0.is_none();
            return read(4, &format!("vec4<f32>({side}.0, {side}.0, 1.0 / {side}.0, 1.0 / {side}.0)"));
        }
        if let [b'b', b'l', b'u', b'r', n @ b'1'..=b'3', b'_', b'm', b'i' | b'a', end @ (b'n' | b'x')] = name.as_bytes() {
            return read(1, &format!("u.blur[{}].{}", n - b'1', if *end == b'n' { 'x' } else { 'y' }));
        }
        if let Some((group, n)) = name.strip_prefix("rot_").and_then(|name| Some((name.get(..name.len().checked_sub(1)?)?, name.as_bytes().last()?.wrapping_sub(b'1')))) {
            if let Some(group) = ["s", "d", "f", "vf", "uf", "rand"].iter().position(|known| *known == group).filter(|_| n < 4) {
                self.rotations = true;
                let rows: Vec<String> = (0..4).map(|row| format!("u.rot[{}].xyz", (group * 4 + n as usize) * 4 + row)).collect();
                return Ok(Val::new(Ty { base: Float, rows: 4, cols: 3, many: 0 }, format!("mat4x3<f32>({})", rows.join(", ")), 1));
            }
        }
        fail(format!("what is '{name}'"))
    }

    // ---- Calls ----

    /// Reads what is between the brackets of a call.
    fn given(&mut self) -> Res<Vec<Val>> {
        let mut given = Vec::new();
        if self.eat(")") {
            return Ok(given);
        }
        loop {
            given.push(self.sum()?);
            if self.eat(")") {
                return Ok(given);
            }
            self.want(",")?;
        }
    }

    fn call(&mut self, name: &'a str) -> Res<Val> {
        if self.known.contains_key(name) {
            let given = self.given()?;
            return self.own_function(name, given);
        }
        if name.starts_with("tex") && matches!(name.as_bytes().get(3), Some(b'1'..=b'3')) {
            return self.lookup(name);
        }
        let given = self.given()?;
        if let Some(ty) = Ty::read(name) {
            return self.build(ty, given);
        }
        self.intrinsic(name, given)
    }

    fn own_function(&mut self, name: &str, given: Vec<Val>) -> Res<Val> {
        let fits = |function: &&Function| function.takes.len() == given.len();
        let exact = |function: &&Function| function.takes.iter().zip(&given).filter(|((ty, _), value)| *ty == value.ty).count();
        let Some(function) = self.known[name].iter().rev().filter(fits).max_by_key(exact).cloned() else { return fail(format!("{name}() takes something else")) };
        self.cost += function.cost;
        let (mut texts, mut back) = (Vec::new(), Vec::new());
        for (value, (ty, writes)) in given.into_iter().zip(&function.takes) {
            let place = value.place.clone();
            let value = self.turn(value, *ty)?;
            if *writes {
                let Some(place) = place else { return fail("can't be written to") };
                let held = self.name('t');
                self.line(&format!("var {held}: {} = {};", ty.name(), value.text))?;
                texts.push(format!("&{held}"));
                back.push((place, Val::new(*ty, held, 0)));
            } else {
                texts.push(value.text);
            }
        }
        let call = format!("{}({})", function.name, texts.join(", "));
        let nothing = function.gives.base == Nothing;
        let result = if nothing {
            self.line(&format!("{call};"))?;
            Val::new(function.gives, "", 0)
        } else {
            // On its own line, as it may change other things on its way.
            self.apart(Val::new(function.gives, call, 1))?
        };
        for (place, value) in back {
            self.assign(&place, value)?;
        }
        Ok(result)
    }

    /// `float3(…)` and the like.
    fn build(&mut self, ty: Ty, given: Vec<Val>) -> Res<Val> {
        if let [only] = &given[..] {
            return self.turn(only.clone(), ty);
        }
        if given.iter().any(|value| value.ty.many > 0 || value.ty.base == Nothing) || given.iter().map(|value| value.ty.parts()).sum::<usize>() != ty.parts() {
            return fail(format!("{} from {}", ty.name(), given.iter().map(|value| value.ty.name()).collect::<Vec<_>>().join(", ")));
        }
        let depth = given.iter().map(|value| value.depth).max().unwrap_or(0);
        let mut texts = Vec::new();
        for value in given {
            if ty.one().matrix() || ty.many > 0 || value.ty.matrix() {
                texts.extend(self.spread(value, ty.base)?);
            } else {
                texts.push(self.turn(value.clone(), value.ty.based(ty.base))?.text);
            }
        }
        if ty.many > 0 {
            let one = ty.one();
            texts = texts.chunks(one.parts()).map(|part| if part.len() == 1 { part[0].clone() } else { format!("{}({})", one.name(), part.join(", ")) }).collect();
        }
        self.made(ty, format!("{}({})", ty.name(), texts.join(", ")), depth)
    }

    /// Every number in a value.
    fn spread(&mut self, value: Val, base: Base) -> Res<Vec<String>> {
        let ty = value.ty.based(base);
        let value = self.turn(value, ty)?;
        if ty.scalar() {
            return Ok(vec![value.text]);
        }
        let value = self.apart(value)?;
        let column = |text: String, count: u8| PARTS[..count as usize].iter().map(move |part| format!("{text}.{part}"));
        Ok(if ty.matrix() { (0..ty.rows).flat_map(|i| column(format!("{}[{i}]", value.text), ty.cols)).collect() } else { column(value.text, ty.rows).collect() })
    }

    /// `tex2D` and its kind.
    fn lookup(&mut self, call: &str) -> Res<Val> {
        // Some put the sampler in brackets.
        let brackets = (0..DEEPEST).take_while(|_| self.eat("(")).count();
        let name = self.word()?;
        for _ in 0..brackets {
            self.want(")")?;
        }
        self.want(",")?;
        let given = self.given()?;
        let reads = self.sampler(name);
        let Some(at) = given.into_iter().next() else { return fail(call) };
        let at = if call.ends_with("proj") {
            let at = self.vector(at, 4)?;
            let at = self.apart(at)?;
            self.made(Ty::vec(Float, 3), format!("({0}.xyz / {0}.w)", at.text), 1)?
        } else {
            at
        };
        self.read(reads, at, call.as_bytes()[3] == b'3')
    }

    fn sampler(&self, name: &str) -> Reads {
        self.samplers.get(name).copied().unwrap_or_else(|| {
            let (texture, wrap, blend) = texture(name.strip_prefix("sampler_").unwrap_or(name));
            Reads { texture, wrap, blend }
        })
    }

    fn read(&mut self, reads: Reads, at: Val, solid: bool) -> Res<Val> {
        let texture = match reads.texture {
            Some(i) if (i >= SOLID) == solid => i,
            Some(_) => return fail("a texture of another kind"),
            None => {
                self.pictures = true;
                if solid { SOLID } else { 4 }
            }
        };
        self.textures |= 1 << texture;
        self.cost += if solid { 2.0 } else { 1.0 };
        let at = self.vector(at, if solid { 3 } else { 2 })?;
        let name = TEXTURES[texture];
        let four = Ty::vec(Float, 4);
        // Whether the last picture goes round at its edges is up to the preset.
        if texture == 0 && reads.wrap.is_none() && self.kind == Kind::Warp {
            self.helpers.insert("fn last(at: vec2<f32>) -> vec4<f32> {
    if u.way.x > 0.5 { return min(textureSampleLevel(t_main, s_fw, at, 0.0), vec4<f32>(1.0)); }
    return min(textureSampleLevel(t_main, s_fc, at, 0.0), vec4<f32>(1.0));
}
");
            return self.made(four, format!("last({})", at.text), at.depth);
        }
        let sampler = match (reads.blend, reads.wrap.unwrap_or(!(1..=3).contains(&texture))) {
            (true, true) => "s_fw",
            (true, false) => "s_fc",
            (false, true) => "s_pw",
            (false, false) => "s_pc",
        };
        let text = format!("textureSampleLevel(t_{name}, {sampler}, {}, 0.0)", at.text);
        // Light adds up to white and no further.
        self.made(four, if texture == 0 { format!("min({text}, vec4<f32>(1.0))") } else { text }, at.depth + 1)
    }

    fn intrinsic(&mut self, name: &str, given: Vec<Val>) -> Res<Val> {
        let count = given.len();
        let mut given = given.into_iter();
        let mut next = || given.next().unwrap_or_else(|| Val::number(0.0, Float));
        let one = Ty::vec(Float, 1);
        let takes = match name {
            "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "sinh" | "cosh" | "tanh" | "exp" | "exp2" | "log" | "log2" | "log10" | "sqrt" | "rsqrt" | "floor" | "ceil" | "round" | "trunc" | "frac" | "abs" | "sign" | "saturate" | "degrees" | "radians" | "normalize" | "length"
            | "any" | "all" | "transpose" | "determinant" | "ddx" | "ddy" | "fwidth" | "lum" | "GetPixel" | "GetMain" | "GetBlur1" | "GetBlur2" | "GetBlur3" | "isnan" | "isinf" | "isfinite" | "noise" => 1,
            "min" | "max" | "pow" | "fmod" | "step" | "atan2" | "dot" | "cross" | "distance" | "reflect" | "mul" | "ldexp" | "modf" => 2,
            "lerp" | "clamp" | "smoothstep" | "refract" | "faceforward" | "sincos" | "mad" | "lit" => 3,
            _ => return fail(format!("what is '{name}()'")),
        };
        if count != takes {
            return fail(format!("{name}() takes {takes}"));
        }
        match name {
            "GetPixel" | "GetMain" => {
                let at = next();
                let color = self.read(Reads { texture: Some(0), wrap: None, blend: true }, at, false)?;
                self.vector(color, 3)
            }
            "GetBlur1" | "GetBlur2" | "GetBlur3" => {
                let (at, which) = (next(), usize::from(name.as_bytes()[7] - b'0'));
                let color = self.read(Reads { texture: Some(which), wrap: None, blend: true }, at, false)?;
                self.vector(color, 3)
            }
            "lum" => {
                let color = next();
                let rows = if color.ty.scalar() { 3 } else { color.ty.rows.min(3) };
                let color = self.vector(color, rows)?;
                self.made(one, format!("dot({}, vec{rows}<f32>({}))", color.text, &"0.32, 0.49, 0.29"[..rows as usize * 6 - 2]), color.depth)
            }
            "mul" => {
                let (a, b) = (next(), next());
                self.multiply(a, b)
            }
            "transpose" => {
                let m = next();
                let ty = Ty { rows: m.ty.cols, cols: m.ty.rows, ..m.ty };
                if m.ty.matrix() { self.made(ty, format!("transpose({})", m.text), m.depth) } else { Ok(m) }
            }
            "determinant" => {
                let m = next();
                if m.ty.cols != m.ty.rows || !m.ty.matrix() {
                    return fail(name);
                }
                self.made(one, format!("determinant({})", m.text), m.depth)
            }
            "any" | "all" => {
                let value = next();
                let value = self.turn(value.clone(), value.ty.based(Bool))?;
                if value.ty.scalar() { Ok(value) } else { self.made(Ty::vec(Bool, 1), format!("{name}({})", value.text), value.depth) }
            }
            "isnan" | "isinf" | "isfinite" => {
                let value = next();
                let value = self.float(value)?;
                let value = self.apart(value)?;
                let text = if value.ty.scalar() { format!("({0} != {0})", value.text) } else { return fail(name) };
                self.made(Ty::vec(Bool, 1), if name == "isfinite" { format!("(!{text})") } else { text }, 2)
            }
            "noise" => Ok(Val::number(0.0, Float)),
            "sincos" => {
                let angle = next();
                let angle = self.float(angle)?;
                let angle = self.apart(angle)?;
                for call in ["sin", "cos"] {
                    let Some(place) = next().place else { return fail("can't be written to") };
                    self.assign(&place, Val::new(angle.ty, format!("{call}({})", angle.text), 1))?;
                }
                Ok(Val::new(Ty::vec(Nothing, 1), "", 0))
            }
            "modf" => {
                let value = next();
                let value = self.float(value)?;
                let value = self.apart(value)?;
                let Some(place) = next().place else { return fail("can't be written to") };
                self.assign(&place, Val::new(value.ty, format!("trunc({})", value.text), 1))?;
                self.made(value.ty, format!("({0} - trunc({0}))", value.text), 1)
            }
            "lit" => {
                let [a, b, m] = [next(), next(), next()].map(|value| self.scalar(value, Float).and_then(|value| self.apart(value)));
                let (a, b, m) = (a?, b?, m?);
                self.made(Ty::vec(Float, 4), format!("vec4<f32>(1.0, max({0}, 0.0), select(pow(max({1}, 0.0), {2}), 0.0, {0} < 0.0 || {1} < 0.0), 1.0)", a.text, b.text, m.text), 2)
            }
            "cross" => {
                let (a, b) = (next(), next());
                let (a, b) = (self.vector(a, 3)?, self.vector(b, 3)?);
                self.made(Ty::vec(Float, 3), format!("cross({}, {})", a.text, b.text), a.depth.max(b.depth))
            }
            "refract" => {
                let (a, b, eta) = (next(), next(), next());
                let ty = Self::common(a.ty, b.ty)?.based(Float);
                let (a, b, eta) = (self.turn(a, ty)?, self.turn(b, ty)?, self.scalar(eta, Float)?);
                if ty.scalar() || ty.matrix() {
                    return fail(name);
                }
                self.made(ty, format!("refract({}, {}, {})", a.text, b.text, eta.text), a.depth.max(b.depth).max(eta.depth))
            }
            _ => {
                // All the others take numbers and vectors of any length, and all of the same.
                let mut values: Vec<Val> = (0..takes).map(|_| next()).collect();
                let mut ty = values[0].ty;
                for value in &values {
                    ty = Self::common(ty, value.ty)?;
                }
                if ty.matrix() {
                    return fail(format!("{name}() of a matrix"));
                }
                let whole = ty.base == Int && matches!(name, "abs" | "min" | "max" | "clamp" | "sign");
                ty.base = if whole { Int } else { Float };
                for value in &mut values {
                    *value = self.turn(value.clone(), ty)?;
                }
                let depth = values.iter().map(|value| value.depth).max().unwrap_or(0);
                self.plain(name, ty, values, depth)
            }
        }
    }

    /// Calls whose values all have one type, `ty`.
    fn plain(&mut self, name: &str, ty: Ty, mut values: Vec<Val>, depth: u16) -> Res<Val> {
        let (t, scalar, one) = (ty.name(), ty.scalar(), Ty::vec(Float, 1));
        if matches!(name, "smoothstep" | "atan2" | "normalize" | "reflect" | "ddx" | "ddy") {
            for value in &mut values {
                *value = self.apart(value.clone())?;
            }
        }
        let text = |i: usize| values[i].text.as_str();
        let (a, b, c) = (text(0), if values.len() > 1 { text(1) } else { "" }, if values.len() > 2 { text(2) } else { "" });
        // Where numbers run out of bounds, old graphics cards took the closest that works.
        let call = match name {
            "frac" => format!("fract({a})"),
            "rsqrt" => format!("inverseSqrt(abs({a}))"),
            "sqrt" | "log" | "log2" => format!("{name}(abs({a}))"),
            "log10" => format!("(log(abs({a})) * 0.4342944819)"),
            "asin" | "acos" => format!("{name}(clamp({a}, {t}(-1.0), {t}(1.0)))"),
            "saturate" => format!("clamp({a}, {t}(0.0), {t}(1.0))"),
            "exp" | "exp2" => format!("{name}(min({a}, {t}(80.0)))"),
            "pow" => format!("pow(abs({a}), {b})"),
            "fmod" => format!("({a} % {})", if values[1].number == Some(0.0) { "u.way.y" } else { b }),
            "lerp" => format!("mix({a}, {b}, {c})"),
            "clamp" => format!("min(max({a}, {b}), {c})"),
            "mad" => format!("({a} * {b} + {c})"),
            "ldexp" => format!("({a} * exp2({b}))"),
            "min" | "max" | "step" => format!("{name}({a}, {b})"),
            "ddx" => format!("dpdx({a})"),
            "ddy" => format!("dpdy({a})"),
            "atan2" => format!("atan2({a}, select({b}, {t}(1e-20), {b} == {t}(0.0)))"),
            "smoothstep" => {
                let held = self.name('t');
                let line = format!("let {held}: {t} = clamp(({c} - {a}) / ({b} - {a}), {t}(0.0), {t}(1.0));");
                let done = format!("({held} * {held} * (3.0 - 2.0 * {held}))");
                self.line(&line)?;
                done
            }
            "length" | "distance" => {
                let inner = if name == "length" { a.to_string() } else { format!("{a} - {b}") };
                let call = if scalar { format!("abs({inner})") } else { format!("length({inner})") };
                return self.made(one, call, depth + 1);
            }
            "dot" => {
                let call = if scalar { format!("({a} * {b})") } else { format!("dot({a}, {b})") };
                return self.made(one, call, depth);
            }
            "normalize" if scalar => format!("sign({a})"),
            "normalize" => format!("({a} * inverseSqrt(max(dot({a}, {a}), 1e-30)))"),
            "reflect" if !scalar => format!("({a} - 2.0 * dot({a}, {b}) * {b})"),
            "faceforward" if !scalar => format!("select(-{a}, {a}, dot({b}, {c}) < 0.0)"),
            "sin" | "cos" | "tan" | "atan" | "sinh" | "cosh" | "tanh" | "floor" | "ceil" | "round" | "trunc" | "abs" | "sign" | "degrees" | "radians" | "fwidth" => format!("{name}({a})"),
            _ => return fail(format!("{name}() of {t}")),
        };
        self.made(ty, call, depth + 1)
    }

    fn multiply(&mut self, a: Val, b: Val) -> Res<Val> {
        if a.ty.scalar() || b.ty.scalar() {
            return self.binary("*", a, b);
        }
        let (a, b) = (self.float(a)?, self.float(b)?);
        // Matrices are turned round here, and so is the order.
        let (a, b, ty) = match (a.ty.matrix(), b.ty.matrix()) {
            (false, false) => return self.intrinsic("dot", vec![a, b]),
            (false, true) => {
                let rows = a.ty.rows.min(b.ty.rows);
                let ty = Ty { rows, ..b.ty };
                (self.vector(a, rows)?, self.turn(b, ty)?, Ty::vec(Float, ty.cols))
            }
            (true, false) => {
                let cols = a.ty.cols.min(b.ty.rows);
                let ty = Ty { cols, ..a.ty };
                (self.turn(a, ty)?, self.vector(b, cols)?, Ty::vec(Float, ty.rows))
            }
            (true, true) => {
                let same = a.ty.cols.min(b.ty.rows);
                let (first, second) = (Ty { cols: same, ..a.ty }, Ty { rows: same, ..b.ty });
                (self.turn(a, first)?, self.turn(b, second)?, Ty { cols: second.cols, ..first })
            }
        };
        self.made(ty, format!("({} * {})", b.text, a.text), a.depth.max(b.depth))
    }

    // ---- Statements ----

    /// The type that starts a declaration, after `static`, `const` and so on.
    fn declares(&self) -> Option<(Ty, usize)> {
        let skip = (0..4).take_while(|i| matches!(self.ahead(*i), "static" | "const" | "uniform" | "extern" | "shared" | "volatile" | "precise" | "row_major" | "column_major")).count();
        let ty = if self.ahead(skip) == "void" { Ty::vec(Nothing, 1) } else { Ty::read(self.ahead(skip))? };
        matches!(self.tokens.get(self.at + skip + 1), Some(Token::Word(_))).then_some((ty, skip))
    }

    /// `= …` or `{ … }`
    fn start_value(&mut self, ty: Ty) -> Res<Val> {
        if !self.eat("{") {
            let value = self.sum()?;
            return self.turn(value, ty);
        }
        let (mut given, mut open) = (Vec::new(), 1);
        while open > 0 {
            match self.peek() {
                "{" => open += 1,
                "}" => open -= 1,
                "," => {}
                _ => {
                    given.push(self.sum()?);
                    continue;
                }
            }
            self.at += 1;
        }
        self.build(ty, given)
    }

    /// The variables after a type, up to the `;`.
    fn variables(&mut self, ty: Ty, global: bool) -> Res<()> {
        if ty.base == Nothing {
            return fail("a variable of nothing");
        }
        loop {
            let name = self.word()?;
            let mut ty = ty;
            if self.eat("[") {
                let count = self.list()?;
                self.want("]")?;
                match count.number.or_else(|| self.scopes.iter().flat_map(|scope| scope.values()).find(|symbol| symbol.text == count.text)?.number) {
                    Some(count) if (1.0..=1024.0).contains(&count) => ty.many = count as u16,
                    _ => return fail("an array of that size"),
                }
            }
            // `: register(c0)` and the like
            if self.eat(":") {
                while !matches!(self.peek(), "=" | "," | ";" | "") {
                    self.at += 1;
                }
            }
            let value = if self.eat("=") { Some(self.start_value(ty)?) } else { None };
            let text = self.name('v');
            if global {
                writeln!(self.globals, "var<private> {text}: {};", ty.name()).ok();
                if let Some(value) = &value {
                    self.line(&format!("{text} = {};", value.text))?;
                }
            } else {
                // Without a value it's 0, again in every round of a loop.
                let start = value.as_ref().map_or_else(|| format!("{}()", ty.name()), |value| value.text.clone());
                self.line(&format!("var {text}: {} = {start};", ty.name()))?;
            }
            let number = value.and_then(|value| value.number);
            if let Some(scope) = self.scopes.last_mut() {
                scope.insert(name, Symbol { ty, text, number });
            }
            if self.eat(";") {
                return Ok(());
            }
            self.want(",")?;
        }
    }

    /// One statement. Whether nothing after it is reached.
    fn statement(&mut self) -> Res<bool> {
        self.deeper(Self::statement_inside)
    }

    fn statement_inside(&mut self) -> Res<bool> {
        if let Some((ty, skip)) = self.declares() {
            self.at += skip + 1;
            self.variables(ty, false)?;
            return Ok(false);
        }
        match self.peek() {
            ";" => self.at += 1,
            "{" => {
                self.at += 1;
                return self.block();
            }
            "if" => {
                self.at += 1;
                self.want("(")?;
                let asked = self.list()?;
                self.want(")")?;
                let asked = self.scalar(asked, Bool)?;
                self.line(&format!("if {} {{", asked.text))?;
                let mut ends = self.scoped(Self::statement)?;
                if self.eat("else") {
                    self.line("} else {")?;
                    ends &= self.scoped(Self::statement)?;
                } else {
                    ends = false;
                }
                self.line("}")?;
                return Ok(ends);
            }
            "for" | "while" | "do" => return self.repeat(),
            "return" => {
                self.at += 1;
                let Some(gives) = self.gives else { return fail("return") };
                if self.eat(";") {
                    self.line("return;")?;
                    return Ok(true);
                }
                let value = self.list()?;
                self.want(";")?;
                let value = self.turn(value, gives)?;
                self.line(&format!("return {};", value.text))?;
                return Ok(true);
            }
            word @ ("break" | "continue") => {
                self.at += 1;
                self.want(";")?;
                if self.loops == 0 {
                    return fail(word);
                }
                self.continued |= word == "continue";
                self.line(&format!("{word};"))?;
                return Ok(true);
            }
            _ => {
                self.list()?;
                self.want(";")?;
            }
        }
        Ok(false)
    }

    fn scoped<T>(&mut self, work: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        self.scopes.push(HashMap::new());
        let done = work(self);
        self.scopes.pop();
        done
    }

    /// Up to the closing bracket.
    fn block(&mut self) -> Res<bool> {
        self.scoped(|w| {
            let mut ended = false;
            while !w.eat("}") {
                if w.at >= w.tokens.len() {
                    return fail("no '}'");
                }
                if ended {
                    // Nobody gets here, and WGSL wants to hear nothing of it.
                    let (kept, cost) = (std::mem::take(&mut w.out), w.cost);
                    w.statement()?;
                    (w.out, w.cost) = (kept, cost);
                } else {
                    ended = w.statement()?;
                }
            }
            Ok(ended)
        })
    }

    /// About how often a loop goes round, from where its condition starts.
    fn rounds(&self) -> f32 {
        let end = (0..64).find(|i| matches!(self.ahead(*i), ";" | "{" | "")).unwrap_or(0);
        let value = |token: &Token| match token {
            Token::Number(text) => Some(number(text).0),
            Token::Word(name) => self.scopes.iter().rev().find_map(|scope| scope.get(name)).and_then(|symbol| symbol.number),
            Token::Sign(_) => None,
        };
        let condition = &self.tokens[self.at.min(self.tokens.len())..(self.at + end).min(self.tokens.len())];
        let found = condition.windows(3).find_map(|three| match three {
            [from, Token::Sign("<" | "<=" | "!="), to] => Some(value(to)? - value(from).unwrap_or(0.0)),
            [from, Token::Sign(">" | ">="), to] => Some(value(from)? - value(to).unwrap_or(0.0)),
            _ => None,
        });
        found.map_or(USUAL_ROUNDS, |rounds| (rounds as f32 + 1.0).clamp(1.0, ROUNDS as f32))
    }

    fn repeat(&mut self) -> Res<bool> {
        self.scoped(|w| {
            let kind = w.peek();
            w.at += 1;
            let mut step = None;
            if kind == "for" {
                w.want("(")?;
                w.statement()?;
            } else if kind == "while" {
                w.want("(")?;
            }
            let (rounds, before) = (if kind == "do" { USUAL_ROUNDS } else { w.rounds() }, w.cost);
            w.line("loop {\nif rounds == 0u { break; }\nrounds -= 1u;")?;
            if kind != "do" && w.peek() != ";" {
                w.stop_unless()?;
            }
            if kind == "for" {
                w.want(";")?;
                step = Some(w.at);
                let mut open = 1;
                while open > 0 {
                    match w.peek() {
                        "(" => open += 1,
                        ")" => open -= 1,
                        "" => return fail("no ')'"),
                        _ => {}
                    }
                    w.at += 1;
                }
            } else if kind == "while" {
                w.want(")")?;
            }
            let outer = std::mem::replace(&mut w.continued, false);
            w.loops += 1;
            let ends = w.scoped(Self::statement);
            w.loops -= 1;
            let ends = ends?;
            // What happens after each round has a place of its own only if it's needed.
            let apart = std::mem::replace(&mut w.continued, outer);
            let after = w.at;
            if let Some(step) = step {
                w.at = step;
                if w.peek() != ")" && (apart || !ends) {
                    w.line(if apart { "continuing {" } else { "{" })?;
                    w.list()?;
                    w.line("}")?;
                }
                w.at = after;
            } else if kind == "do" {
                w.want("while")?;
                w.want("(")?;
                if apart {
                    return fail("continue in a do loop");
                }
                if !ends {
                    w.stop_unless()?;
                    w.want(")")?;
                } else {
                    return fail("a do loop that ends itself");
                }
                w.want(";")?;
            }
            w.line("}")?;
            w.cost = before + (w.cost - before) * rounds;
            Ok(false)
        })
    }

    fn stop_unless(&mut self) -> Res<()> {
        let asked = self.list()?;
        let asked = self.scalar(asked, Bool)?;
        self.line(&format!("if !{} {{ break; }}", if asked.simple() { asked.text } else { format!("({})", asked.text) }))
    }

    // ---- The whole of it ----

    fn whole(&mut self) -> Res<()> {
        while self.at < self.tokens.len() {
            if self.eat("shader_body") {
                self.want("{")?;
                self.block()?;
                return Ok(());
            }
            if self.eat(";") {
                continue;
            }
            let skip = usize::from(matches!(self.peek(), "uniform" | "static" | "const" | "extern"));
            if self.ahead(skip).to_ascii_lowercase().starts_with("sampler") || self.ahead(skip).starts_with("texture") {
                self.at += skip;
                self.declare_sampler()?;
                continue;
            }
            let Some((ty, skip)) = self.declares() else { return fail("neither a variable nor a function") };
            self.at += skip + 1;
            if self.ahead(1) == "(" { self.function(ty)? } else { self.variables(ty, true)? }
        }
        fail("no shader_body")
    }

    /// `sampler sampler_x;` or `sampler sampler_x = sampler_state { … };`
    fn declare_sampler(&mut self) -> Res<()> {
        self.at += 1;
        let name = self.word()?;
        let mut reads = self.sampler(name);
        let start = self.at;
        let mut open = 0;
        while !(open == 0 && self.peek() == ";") {
            match self.peek() {
                "{" => open += 1,
                "}" => open -= 1,
                "" => return fail("no ';'"),
                _ => {}
            }
            self.at += 1;
        }
        for i in start..self.at {
            let [Token::Word(what), Token::Sign("="), rest @ ..] = &self.tokens[i..self.at] else { continue };
            let value = rest.iter().find_map(|token| if let Token::Word(word) = token { Some(*word) } else { None }).unwrap_or("");
            match what.to_ascii_lowercase().as_str() {
                "texture" => reads.texture = texture(value.trim_start_matches("sampler_").trim_start_matches("texture_")).0,
                "addressu" | "addressv" => reads.wrap = Some(!["clamp", "border"].contains(&value.to_ascii_lowercase().as_str())),
                "minfilter" | "magfilter" => reads.blend = !value.eq_ignore_ascii_case("point"),
                _ => {}
            }
        }
        self.samplers.insert(name, reads);
        Ok(())
    }

    fn function(&mut self, gives: Ty) -> Res<()> {
        let name = self.word()?;
        self.want("(")?;
        let (mut takes, mut heads, mut scope) = (Vec::new(), Vec::new(), HashMap::new());
        let (outside, cost) = (std::mem::take(&mut self.out), std::mem::take(&mut self.cost));
        while !self.eat(")") {
            let mut writes = false;
            while let word @ ("in" | "out" | "inout" | "const" | "uniform") = self.peek() {
                writes |= word.ends_with("out");
                self.at += 1;
            }
            if self.peek() == "void" && self.ahead(1) == ")" {
                self.at += 1;
                continue;
            }
            let Some(ty) = Ty::read(self.peek()) else { return fail("takes something odd") };
            self.at += 1;
            let own = self.word()?;
            if self.eat(":") {
                self.at += 1;
            }
            let text = self.name('p');
            let inside = self.name('v');
            heads.push(if writes { format!("{text}: ptr<function, {}>", ty.name()) } else { format!("{text}: {}", ty.name()) });
            if !writes {
                self.line(&format!("var {inside} = {text};"))?;
            }
            scope.insert(own, Symbol { ty, text: if writes { format!("(*{text})") } else { inside }, number: None });
            takes.push((ty, writes));
            self.eat(",");
        }
        if self.eat(";") {
            // Only announced.
            (self.out, self.cost) = (outside, cost);
            return Ok(());
        }
        if self.eat(":") {
            self.at += 1;
        }
        self.want("{")?;
        self.scopes.push(scope);
        self.gives = Some(gives);
        let ended = self.block()?;
        self.gives = None;
        self.scopes.pop();
        let text = self.name('g');
        let back = if gives.base == Nothing { String::new() } else { format!(" -> {}", gives.name()) };
        write!(self.functions, "fn {text}({}){back} {{\n{}", heads.join(", "), self.out).ok();
        if !ended && gives.base != Nothing {
            writeln!(self.functions, "return {}();", gives.name()).ok();
        }
        self.functions.push_str("}\n");
        self.known.entry(name).or_default().push(Function { name: text, gives, takes, cost: self.cost });
        (self.out, self.cost) = (outside, cost);
        Ok(())
    }

    fn finish(self) -> Shader {
        let mut code = String::from(HEAD);
        code.push_str(&self.globals);
        self.helpers.iter().for_each(|helper| code.push_str(helper));
        code.push_str(CLEAN);
        code.push_str(&self.functions);
        let uses = |name: &str| self.tokens.contains(&Token::Word(name));
        code.push_str(if self.kind == Kind::Warp { VERTEX_WARP } else { VERTEX_COMP });
        writeln!(code, "@fragment fn fs(in: Way) -> @location(0) vec4<f32> {{\nuv = in.uv;\nuv_orig = in.still;\nrounds = {ROUNDS}u;").ok();
        if uses("rad") || uses("ang") {
            // Beside the grid it's as in the presets' code; the last pass has 1 in the corners.
            code.push_str("let out = (in.still * 2.0 - 1.0) * u.aspect.xy;\nang = atan2(out.y, select(out.x, 1e-20, out.x == 0.0));\nrad = length(out);\n");
            code.push_str(if self.kind == Kind::Warp { "ang = -ang;\n" } else { "rad /= length(u.aspect.xy);\n" });
            code.push_str("if ang < 0.0 { ang += 6.2831853; }\n");
        }
        if uses("hue_shader") {
            code.push_str("hue_shader = mix(mix(u.hue[0], u.hue[1], in.still.x), mix(u.hue[2], u.hue[3], in.still.x), in.still.y).rgb;\n");
        }
        code.push_str(&self.first);
        code.push_str(&self.out);
        code.push_str("return clean(ret);\n}\n");
        Shader { code, textures: self.textures, pictures: self.pictures, rotations: self.rotations, cost: self.cost }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(code: &str) -> Res<()> {
        let module = naga::front::wgsl::parse_str(code).map_err(|e| e.emit_to_string(code))?;
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).map_err(|e| e.emit_to_string(code))?;
        Ok(())
    }

    /// A bit of everything, as presets have it.
    const MIXED: &str = "#define sat(a) saturate((a))
        #define TWICE(a, b) \\
            (a + b*2)
        #if defined(sat) && !defined(other)
        static const float2x2 turn = {cos(q1), sin(q1), -sin(q1), cos(q1)}; // turns
        #else
        nonsense
        #endif
        sampler sampler_near = sampler_state { Texture = <sampler_noise_mq>; AddressU = CLAMP; MinFilter = POINT; };
        sampler sampler_pw_noise_lq;
        const float4 dots[2] = { 1, 2, 3, 4, float2(5,6), float2(7,8) };
        float3 pick (float2 at, out float far, inout int n) { far = length(at); n++; if (far > 1) return 0; return tex2D(sampler_near, at); }
        void nothing() {}
        shader_body { /* the
            whole */
            float2 p = mul(uv - .5, turn), at; int n = 3;
            float far, s, c; p.yx += 0.1; at = p*aspect; uv.x -= 1/3;
            ret = pick(at, far, n)*far + GetBlur2(uv) + dots[1].wzy*dots[n].x;
            ret = lerp(ret, GetPixel(uv_orig).zyx, sat(rad > 0.5 ? 1 : bass_att));
            for (int i = 0; i < 4; i++) { if (i == 2) continue; ret += tex3D(sampler_noisevol_hq, float3(p, time*i))/TWICE(1, i); }
            while (n > 0) n -= 1;
            do { ret *= 0.99; n++; } while (n < 3);
            sincos(ang, s, c); ret.xy *= float2(s, c)*q32; ret.x = ret.g = hue_shader;
            ret -= mul(float4(ret, 1), rot_rand3)*rand_frame.x + (0, 0.1) + pow(-ret, 2) + turn[0][1] + turn._m10 + _qa.w;
            texsize.zw *= 2; if (any(ret)) { ret += tex2D(sampler_pw_noise_lq, uv*texsize.xy*texsize_noise_lq.zw); } else ret = !n;
            nothing(); ret = float3(1.f, 5e-1, 0x1)*ret % 2;
        } ignored";

    #[test]
    fn all_of_the_language_that_presets_use_is_understood() {
        for kind in [Kind::Warp, Kind::Comp] {
            let shader = translate(MIXED, kind).unwrap();
            check(&shader.code).unwrap_or_else(|e| panic!("{e}\n{}", shader.code));
            assert_eq!((shader.textures, shader.pictures, shader.rotations), (0b10_0011_0101, false, true));
            assert!((14.0..20.0).contains(&shader.cost), "{}", shader.cost);
        }
    }

    #[test]
    fn numbers_change_their_type_as_in_the_original() {
        let body = |text: &str| {
            let shader = translate(&format!("shader_body {{ {text} }}"), Kind::Comp).unwrap();
            check(&shader.code).unwrap();
            shader.code.split("rounds = 1024u;\n").nth(1).unwrap().split("return clean").next().unwrap().replace('\n', " ")
        };
        assert_eq!(body("ret = 1/2;"), "ret = vec3<f32>(f32((1 / 2))); ");
        assert_eq!(body("ret = tex2D(sampler_fc_main, uv);"), "ret = min(textureSampleLevel(t_main, s_fc, uv, 0.0), vec4<f32>(1.0)).xyz; ");
        assert_eq!(body("uv.yx = uv;"), "let t1: vec2<f32> = uv; uv.y = t1.x; uv.x = t1.y; ");
        assert_eq!(body("ret.xy = mul(uv, float2x2(1,2,3,4));"), "let t1: vec2<f32> = (mat2x2<f32>(1.0, 2.0, 3.0, 4.0) * uv); ret.x = t1.x; ret.y = t1.y; ");
    }

    #[test]
    fn what_makes_no_sense_or_has_no_end_is_an_error() {
        let bomb = (0..40).fold(String::from("#define a0 x+x\n"), |all, i| format!("{all}#define a{} a{i} a{i}\n", i + 1)) + "shader_body { ret = a40; }";
        let empty_bomb = bomb.replace("x+x", "");
        let deep = format!("shader_body {{ ret = {}1{}; }}", "(".repeat(20_000), ")".repeat(20_000));
        let signs = format!("shader_body {{ ret = {}1; }}", "-".repeat(20_000));
        let blocks = format!("shader_body {}", "{".repeat(20_000));
        let long = format!("shader_body {{ {} }}", "ret += tan(ret);".repeat(9_000));
        let shapes = "shader_body { float2 a = 1; float3 b = a; }";
        for text in ["", "shader_body", "shader_body {", "shader_body { ret = nobody; }", "shader_body { ret = tex2D(sampler_noisevol_hq, uv); }", "shader_body { ret = ret.xyzw; }", "#if (\nshader_body{}", "#define a(b\na(", shapes, &bomb, &empty_bomb, &deep, &signs, &blocks, &long] {
            assert!(translate(text, Kind::Warp).is_err(), "{}", &text[..text.len().min(60)]);
        }
    }

    #[test]
    fn broken_shaders_do_no_harm() {
        for cut in (0..MIXED.len()).filter(|i| MIXED.is_char_boundary(*i)) {
            let _ = translate(&MIXED[..cut], Kind::Warp);
            for other in ["(", "}", ";", "é", "-1", "#", "[", " float3x3 ", ".xyxy"] {
                let _ = translate(&format!("{}{other}{}", &MIXED[..cut], &MIXED[(cut + 1).min(MIXED.len())..]), Kind::Warp);
            }
        }
    }

    #[test]
    fn long_sums_are_cut_so_nothing_reading_them_goes_too_deep() {
        let shader = translate(&format!("shader_body {{ ret = x{}; }}", " + q1*time".repeat(3000)).replace('x', "1"), Kind::Comp).unwrap();
        check(&shader.code).unwrap();
        assert!(shader.code.lines().all(|line| line.len() < 1500));
    }

    #[test]
    fn pictures_are_noticed() {
        for (text, wants) in [("tex2D(sampler_worms, uv)", true), ("tex2D(sampler_pw_noise_hq, uv) // sampler_worms", false), ("sampler sampler_rand00;", true), ("sampler_state sampler_fw_main sampler_blur1", false)] {
            assert_eq!(wants_pictures(text), wants, "{text}");
        }
    }

    /// Runs over a folder of presets: `MILK_PRESETS=… cargo test -p spotidwid-core --release every_preset -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a folder of presets"]
    fn every_preset() {
        let mut folders = vec![std::path::PathBuf::from(std::env::var("MILK_PRESETS").unwrap())];
        let (mut all, mut good, mut pictures, mut longest, mut spent) = (0, 0, 0, 0.0f64, 0.0f64);
        let (mut why, mut costs) = (HashMap::<String, (usize, String)>::new(), Vec::new());
        while let Some(folder) = folders.pop() {
            for path in std::fs::read_dir(folder).unwrap().map(|file| file.unwrap().path()) {
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                let Some(preset) = Preset::read(&std::fs::read(&path).unwrap()).filter(Preset::has_shaders) else { continue };
                all += 1;
                pictures += usize::from(preset.simplified());
                let start = std::time::Instant::now();
                let done: Vec<_> = [Kind::Warp, Kind::Comp].into_iter().zip(&preset.shaders).filter(|(_, text)| !text.is_empty()).map(|(kind, text)| translate(text, kind)).collect();
                let took = start.elapsed().as_secs_f64();
                (longest, spent) = (longest.max(took), spent + took);
                let done = done.into_iter().collect::<Res<Vec<_>>>().and_then(|shaders| {
                    assert_eq!(preset.simplified(), shaders.iter().any(|shader| shader.pictures) || preset.simplified(), "{}", path.display());
                    shaders.iter().try_for_each(|shader| check(&shader.code))?;
                    Ok(shaders.iter().map(|shader| shader.cost).sum::<f32>())
                });
                match done {
                    Ok(cost) => {
                        good += 1;
                        costs.push((cost, path));
                    }
                    Err(e) => {
                        let short = e.split(" (near").next().unwrap().lines().next().unwrap().to_string();
                        let entry = why.entry(short).or_default();
                        entry.0 += 1;
                        if entry.0 <= 5 {
                            entry.1 += &format!("    {}: {}\n", path.file_name().unwrap().to_string_lossy(), e.chars().take(600).collect::<String>());
                        }
                    }
                }
            }
        }
        let mut why: Vec<_> = why.into_iter().collect();
        why.sort_by_key(|(_, (count, _))| std::cmp::Reverse(*count));
        for (short, (count, examples)) in why.iter().take(25) {
            println!("{count} {short}\n{examples}");
        }
        costs.sort_by(|a, b| a.0.total_cmp(&b.0));
        for share in [10, 25, 50, 75, 90, 95, 98, 99, 100] {
            let (cost, path) = &costs[(costs.len() * share / 100).min(costs.len() - 1)];
            println!("{share} % cost at most {cost} ({})", path.file_name().unwrap().to_string_lossy());
        }
        println!("{good} of {all} work ({:.1} %), {pictures} want pictures; {:.2} ms each, at most {:.1}", 100.0 * good as f64 / all as f64, spent * 1000.0 / all as f64, longest * 1000.0);
        assert!(good * 100 > all * 95);
    }
}
