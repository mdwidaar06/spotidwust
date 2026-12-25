//! The little language MilkDrop presets are written in (NS-EEL):
//! `zoom = 1 + 0.1*sin(time);`
//!
//! A piece of code is read once and becomes a flat list of steps that work on
//! numbered cells. Variables, constants and in-between results all live in one
//! row of cells, so running a preset looks up no names and allocates nothing:
//! its per-vertex code runs about 1,800 times a frame.
//!
//! Presets were written by hand over twenty years, so reading is forgiving. A
//! statement that makes no sense is left out and the rest still runs. Loops
//! draw on a limited amount of work per frame, so no preset can hang the app.
use std::collections::HashMap;
use std::f64::consts::{E, PI};

/// Numbers closer together than this are equal, and closer to 0 mean "no".
const NEAR: f64 = 0.00001;
/// How deep brackets, and signs after `^`, may go; real presets stay far below it.
const DEEPEST: u32 = 100;
/// Places in `megabuf`.
const PLACES: f64 = 1_048_576.0;

/// The numbers a preset keeps by their place (`megabuf(3) = 7;`), as far as it
/// has written any.
#[derive(Debug, Default)]
struct Memory(Vec<f64>);

impl Memory {
    /// Places are cut to whole ones; the original also takes -0.5 for 0.
    fn place(at: f64) -> Option<usize> {
        let at = at + NEAR;
        (at > -1.0 && at < PLACES).then_some(at as usize)
    }

    fn get(&self, at: f64) -> f64 {
        Self::place(at).and_then(|place| self.0.get(place).copied()).unwrap_or(0.0)
    }

    fn set(&mut self, at: f64, value: f64) {
        let Some(place) = Self::place(at) else { return };
        if self.0.len() <= place {
            self.0.resize(place + 1, 0.0);
        }
        self.0[place] = value;
    }
}

/// What the parts of a preset share while it runs.
#[derive(Debug)]
pub struct Machine {
    /// Steps left for this frame. When it runs out, loops stop and nothing new starts.
    pub fuel: i64,
    seed: u64,
    registers: [f64; 100],
    memory: Memory,
}

impl Machine {
    pub fn new(seed: u64) -> Self {
        // Spread out, or small seeds would start with small numbers.
        Self { fuel: 0, seed: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, registers: [0.0; 100], memory: Memory::default() }
    }

    /// Anywhere from 0 up to 1.
    pub fn chance(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 32) as f64 / 4_294_967_296.0
    }
}

/// One part of a preset, with variables of its own.
#[derive(Debug, Default)]
pub struct Part {
    pub cells: Vec<f64>,
    names: HashMap<String, u32>,
    memory: Memory,
    /// `reg00` to `reg99` are the same in every part: the cells they have here.
    registers: Vec<(u32, usize)>,
}

impl Part {
    /// The cell of a variable, made the first time it's named.
    pub fn cell(&mut self, name: &str) -> u32 {
        if let Some(cell) = self.names.get(name) {
            return *cell;
        }
        let cell = self.cells.len() as u32;
        self.cells.push(0.0);
        self.names.insert(name.into(), cell);
        if let Some(number) = name.strip_prefix("reg").filter(|n| n.len() == 2).and_then(|n| n.parse().ok()) {
            self.registers.push((cell, number));
        }
        cell
    }

    /// The cell of a number written in the code. No name in the code has a `#`.
    fn number(&mut self, value: f64) -> u32 {
        let cell = self.cell(&format!("#{}", value.to_bits()));
        self.cells[cell as usize] = value;
        cell
    }

    /// What a variable holds; 0 if nothing ever named it.
    pub fn get(&self, name: &str) -> f64 {
        self.names.get(name).map_or(0.0, |cell| self.cells[*cell as usize])
    }
}

type One = fn(f64) -> f64;
type Two = fn(f64, f64) -> f64;

/// One thing to do. Cells go by number; jumps lead to the number of a step.
#[derive(Debug, Clone, Copy)]
enum Step {
    Copy { to: u32, from: u32 },
    Add { to: u32, a: u32, b: u32 },
    Subtract { to: u32, a: u32, b: u32 },
    Multiply { to: u32, a: u32, b: u32 },
    One { to: u32, a: u32, f: One },
    Two { to: u32, a: u32, b: u32, f: Two },
    Random { to: u32, below: u32 },
    Load { to: u32, place: u32, shared: bool },
    Store { place: u32, from: u32, shared: bool },
    /// Goes on at step `to` if `test` holds a yes, or a no.
    Jump { test: u32, yes: bool, to: u32 },
    /// The end of a loop.
    Back { to: u32 },
}

fn yes(x: f64) -> bool {
    x.abs() > NEAR
}

fn flag(x: bool) -> f64 {
    f64::from(u8::from(x))
}

/// What can't be worked out is 0, so one bad sum doesn't spoil a variable for good.
fn tidy(x: f64) -> f64 {
    if x.is_finite() { x } else { 0.0 }
}

fn power(a: f64, b: f64) -> f64 {
    tidy(a.powf(b))
}

fn equal(a: f64, b: f64) -> f64 {
    flag((a - b).abs() < NEAR)
}

fn both(a: f64, b: f64) -> f64 {
    flag(yes(a) && yes(b))
}

fn either(a: f64, b: f64) -> f64 {
    flag(yes(a) || yes(b))
}

const ONES: [(&str, One); 20] = [
    ("sin", f64::sin), ("cos", f64::cos), ("tan", f64::tan), ("atan", f64::atan), ("asin", |x| x.clamp(-1.0, 1.0).asin()), ("acos", |x| x.clamp(-1.0, 1.0).acos()),
    ("sqr", |x| x * x), ("sqrt", |x| x.abs().sqrt()), ("invsqrt", |x| tidy(1.0 / x.sqrt())), ("exp", |x| tidy(x.exp())), ("log", |x| tidy(x.ln())), ("log10", |x| tidy(x.log10())),
    ("abs", f64::abs), ("sign", |x| if x == 0.0 { 0.0 } else { x.signum() }), ("int", f64::floor), ("floor", f64::floor), ("ceil", f64::ceil),
    ("bnot", |x| flag(!yes(x))), ("!", |x| flag(!yes(x))), ("-", |x| -x),
];

const TWOS: [(&str, Two); 10] = [
    ("pow", power), ("min", f64::min), ("max", f64::max), ("atan2", f64::atan2), ("above", |a, b| flag(a > b)), ("below", |a, b| flag(a < b)),
    ("equal", equal), ("band", both), ("bor", either), ("sigmoid", |x, steep| 1.0 / (1.0 + (-x * steep).exp())),
];

/// The signs between two values, what they do and how tightly they bind. As in
/// the original, `%` goes before `*` and `/`, and `^` before everything.
const BETWEEN: [(&str, u8, Two); 16] = [
    ("||", 1, either), ("&&", 1, both), ("==", 2, equal), ("!=", 2, |a, b| 1.0 - equal(a, b)),
    ("<=", 2, |a, b| flag(a <= b)), (">=", 2, |a, b| flag(a >= b)), ("<", 2, |a, b| flag(a < b)), (">", 2, |a, b| flag(a > b)),
    ("|", 3, |a, b| (a as i64 | b as i64) as f64), ("&", 3, |a, b| (a as i64 & b as i64) as f64), ("+", 4, |a, b| a + b), ("-", 4, |a, b| a - b),
    ("*", 5, |a, b| a * b), ("/", 5, |a, b| if b == 0.0 { 0.0 } else { a / b }), ("%", 6, |a, b| (a as i64).checked_rem(b as i64).unwrap_or(0) as f64), ("^", 7, power),
];

/// Longer signs come first, so `<=` isn't read as `<`.
const SIGNS: [&str; 32] = [
    "&&", "||", "==", "!=", "<=", ">=", "+=", "-=", "*=", "/=", "%=", "^=", "|=", "&=", "+", "-", "*", "/", "%", "^", "|", "&", "<", ">", "=", "!", "?", ":", "(", ")", ",", ";",
];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Token<'a> {
    Number(f64),
    Name(&'a str),
    Sign(&'static str),
}

/// Cuts lower-case code into tokens. Comments, spaces and stray characters go.
fn tokens(text: &str) -> Vec<Token<'_>> {
    let bytes = text.as_bytes();
    let digit = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_digit);
    let digits = |from: usize| (from..).find(|i| !digit(*i)).unwrap_or(from);
    let (mut found, mut at) = (Vec::new(), 0);
    while at < bytes.len() {
        let (start, rest) = (at, &bytes[at..]);
        if rest.starts_with(b"//") || rest.starts_with(b"\\\\") {
            at += rest.iter().position(|b| *b == b'\n').unwrap_or(rest.len());
        } else if rest.starts_with(b"/*") {
            at = text[at + 2..].find("*/").map_or(bytes.len(), |end| at + end + 4);
        } else if digit(at) || (rest[0] == b'.' && digit(at + 1)) {
            at = digits(at);
            if bytes.get(at) == Some(&b'.') {
                at = digits(at + 1);
            }
            let exponent = at + 1 + usize::from(matches!(bytes.get(at + 1), Some(b'+' | b'-')));
            if bytes.get(at) == Some(&b'e') && digit(exponent) {
                at = digits(exponent);
            }
            found.push(Token::Number(text[start..at].parse().unwrap_or(0.0)));
        } else if rest[0].is_ascii_alphabetic() || matches!(rest[0], b'_' | b'$') {
            at += 1 + rest[1..].iter().take_while(|b| b.is_ascii_alphanumeric() || **b == b'_').count();
            found.push(Token::Name(&text[start..at]));
        } else if let Some(sign) = SIGNS.iter().find(|sign| rest.starts_with(sign.as_bytes())) {
            at += sign.len();
            found.push(Token::Sign(sign));
        } else {
            at += 1;
        }
    }
    found
}

/// For every `(`, where its `)` is; 0 for one that is never closed.
fn brackets(tokens: &[Token]) -> Vec<usize> {
    let (mut ends, mut open) = (vec![0; tokens.len()], Vec::new());
    for (i, token) in tokens.iter().enumerate() {
        if *token == Token::Sign("(") {
            open.push(i);
        } else if *token == Token::Sign(")") {
            if let Some(start) = open.pop() {
                ends[start] = i;
            }
        }
    }
    ends
}

/// Code, ready to run in the part it was read for.
#[derive(Debug, Default)]
pub struct Code {
    steps: Vec<Step>,
    /// Statements left out because they made no sense.
    pub skipped: usize,
}

impl Code {
    pub fn new(text: &str, part: &mut Part) -> Self {
        let text = text.to_ascii_lowercase();
        let tokens = tokens(&text);
        let mut reader = Reader { ends: brackets(&tokens), tokens, at: 0, part, steps: Vec::new(), spare: Vec::new(), used: 0, landing: 0, depth: 0 };
        let mut skipped = 0;
        while reader.at < reader.tokens.len() {
            if reader.take(";") || reader.take(",") || reader.take(")") {
                continue;
            }
            let (at, steps) = (reader.at, reader.steps.len());
            (reader.used, reader.depth) = (0, 0);
            if reader.expression().is_err() {
                reader.steps.truncate(steps);
                reader.landing = reader.landing.min(steps);
                reader.skip_statement(at);
                skipped += 1;
            }
        }
        Self { steps: reader.steps, skipped }
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Runs it once in `part`, unless the preset has used up its work for this frame.
    pub fn run(&self, part: &mut Part, machine: &mut Machine) {
        if self.steps.is_empty() || machine.fuel <= 0 {
            return;
        }
        machine.fuel -= self.steps.len() as i64;
        for (cell, register) in &part.registers {
            part.cells[*cell as usize] = machine.registers[*register];
        }
        self.go(&mut part.cells, &mut part.memory, machine);
        for (cell, register) in &part.registers {
            machine.registers[*register] = part.cells[*cell as usize];
        }
    }

    fn go(&self, cells: &mut [f64], own: &mut Memory, machine: &mut Machine) {
        let mut at = 0;
        while let Some(step) = self.steps.get(at) {
            at += 1;
            let get = |cell: u32| cells[cell as usize];
            let (to, value) = match *step {
                Step::Copy { to, from } => (to, get(from)),
                Step::Add { to, a, b } => (to, get(a) + get(b)),
                Step::Subtract { to, a, b } => (to, get(a) - get(b)),
                Step::Multiply { to, a, b } => (to, get(a) * get(b)),
                Step::One { to, a, f } => (to, f(get(a))),
                Step::Two { to, a, b, f } => (to, f(get(a), get(b))),
                Step::Random { to, below } => (to, (machine.chance() * get(below).floor().max(1.0)).floor()),
                Step::Load { to, place, shared } => (to, if shared { &machine.memory } else { &*own }.get(get(place))),
                Step::Store { place, from, shared } => {
                    if shared { &mut machine.memory } else { &mut *own }.set(get(place), get(from));
                    continue;
                }
                Step::Jump { test, yes: which, to } => {
                    at = if yes(get(test)) == which { to as usize } else { at };
                    continue;
                }
                Step::Back { to } => {
                    machine.fuel -= at as i64 - i64::from(to);
                    at = if machine.fuel > 0 { to as usize } else { at };
                    continue;
                }
            };
            cells[to as usize] = value;
        }
    }
}

/// Something with a value: a number, or where it will be once the code runs.
#[derive(Debug, Clone, Copy)]
enum Value {
    Number(f64),
    Cell(u32),
    Memory { place: u32, shared: bool },
}

/// The statement makes no sense from here on.
struct Nonsense;
type Read<T> = Result<T, Nonsense>;

/// Turns tokens into steps, in one go.
struct Reader<'a> {
    tokens: Vec<Token<'a>>,
    ends: Vec<usize>,
    at: usize,
    part: &'a mut Part,
    steps: Vec<Step>,
    /// Cells for what is worked out in between; the first `used` are taken.
    spare: Vec<u32>,
    used: usize,
    /// The last step that a jump leads to.
    landing: usize,
    depth: u32,
}

impl Reader<'_> {
    fn next(&self) -> Option<&'static str> {
        self.tokens.get(self.at).and_then(|token| if let Token::Sign(sign) = token { Some(*sign) } else { None })
    }

    /// Moves past a sign if it's next.
    fn take(&mut self, sign: &str) -> bool {
        let there = self.next() == Some(sign);
        self.at += usize::from(there);
        there
    }

    /// Moves to the end of the statement that starts at `start`.
    fn skip_statement(&mut self, start: usize) {
        self.at = start;
        while self.at < self.tokens.len() && self.next() != Some(";") {
            self.at = self.at.max(self.ends[self.at]) + 1;
        }
    }

    fn spare_cell(&mut self) -> u32 {
        if self.used == self.spare.len() {
            self.spare.push(self.part.cell(&format!("#spare{}", self.used)));
        }
        self.used += 1;
        self.spare[self.used - 1]
    }

    /// The cell a value is in, after putting it in one if need be.
    fn cell(&mut self, value: Value) -> u32 {
        match value {
            Value::Number(value) => self.part.number(value),
            Value::Cell(cell) => cell,
            Value::Memory { place, shared } => {
                let to = self.spare_cell();
                self.steps.push(Step::Load { to, place, shared });
                to
            }
        }
    }

    /// Works out `f` of a value, now if it's a number. Only the first `used`
    /// spare cells are still needed after it.
    fn one(&mut self, used: usize, f: One, a: Value) -> Value {
        if let Value::Number(a) = a {
            return Value::Number(f(a));
        }
        let a = self.cell(a);
        self.used = used;
        let to = self.spare_cell();
        self.steps.push(Step::One { to, a, f });
        Value::Cell(to)
    }

    fn two(&mut self, used: usize, name: &str, f: Two, a: Value, b: Value) -> Value {
        if let (Value::Number(a), Value::Number(b)) = (a, b) {
            return Value::Number(f(a, b));
        }
        let (a, b) = (self.cell(a), self.cell(b));
        self.used = used;
        let to = self.spare_cell();
        self.steps.push(match name {
            "+" => Step::Add { to, a, b },
            "-" => Step::Subtract { to, a, b },
            "*" => Step::Multiply { to, a, b },
            _ => Step::Two { to, a, b, f },
        });
        Value::Cell(to)
    }

    fn copy(&mut self, to: u32, value: Value) {
        let from = self.cell(value);
        // The step that has just worked it out can leave it there itself.
        if self.landing < self.steps.len() && self.spare.contains(&from) {
            use Step::*;
            if let Some(Copy { to: last, .. } | Add { to: last, .. } | Subtract { to: last, .. } | Multiply { to: last, .. } | One { to: last, .. } | Two { to: last, .. } | Random { to: last, .. } | Load { to: last, .. }) = self.steps.last_mut() {
                if *last == from {
                    *last = to;
                    return;
                }
            }
        }
        self.steps.push(Step::Copy { to, from });
    }

    fn assign(&mut self, target: Value, value: Value) -> Read<Value> {
        match target {
            Value::Cell(to) if !self.spare.contains(&to) => {
                self.copy(to, value);
                Ok(target)
            }
            Value::Memory { place, shared } => {
                let from = self.cell(value);
                self.steps.push(Step::Store { place, from, shared });
                Ok(Value::Cell(from))
            }
            _ => Err(Nonsense),
        }
    }

    /// Adds a jump whose end isn't known yet; `land` sets it to what comes next.
    fn jump(&mut self, test: u32, yes: bool) -> usize {
        self.steps.push(Step::Jump { test, yes, to: 0 });
        self.steps.len() - 1
    }

    fn land(&mut self, jump: usize) {
        self.landing = self.steps.len();
        if let Step::Jump { to, .. } = &mut self.steps[jump] {
            *to = self.landing as u32;
        }
    }

    /// One level further in. Each takes some of the stack, so there is a last one.
    fn deeper(&mut self) -> Read<()> {
        self.depth += 1;
        if self.depth > DEEPEST { Err(Nonsense) } else { Ok(()) }
    }

    fn expression(&mut self) -> Read<Value> {
        self.deeper()?;
        let used = self.used;
        let left = self.operation(0)?;
        let value = match self.next() {
            Some("?") => {
                self.at += 1;
                self.choose(left, true, |me, _| {
                    me.take(":");
                    me.expression()
                })?
            }
            Some("=") => {
                self.at += 1;
                let right = self.expression()?;
                self.assign(left, right)?
            }
            Some(sign) if sign.len() == 2 && sign.ends_with('=') => {
                self.at += 1;
                let right = self.expression()?;
                let (sign, _, f) = BETWEEN.iter().find(|(known, ..)| *known == &sign[..1]).ok_or(Nonsense)?;
                // The place in the memory is still needed to put the sum there.
                let used = if let Value::Memory { .. } = left { self.used } else { used };
                let sum = self.two(used, sign, *f, left, right);
                self.assign(left, sum)?
            }
            _ => left,
        };
        self.depth -= 1;
        Ok(value)
    }

    /// Values with signs between them that bind tighter than `loosest`.
    fn operation(&mut self, loosest: u8) -> Read<Value> {
        let used = self.used;
        let mut left = self.signed()?;
        while let Some((sign, level, f)) = self.next().and_then(|sign| BETWEEN.iter().find(|(known, level, _)| *known == sign && *level > loosest)) {
            self.at += 1;
            if *level == 1 {
                left = self.if_needed(*sign == "&&", left)?;
            } else {
                let right = self.operation(*level)?;
                left = self.two(used, sign, *f, left, right);
            }
        }
        Ok(left)
    }

    /// `&&` and `||`: the right side only runs when it matters.
    fn if_needed(&mut self, and: bool, left: Value) -> Read<Value> {
        let (left, to) = (self.cell(left), self.spare_cell());
        self.steps.push(Step::One { to, a: left, f: |x| flag(yes(x)) });
        let out = self.jump(to, !and);
        let right = self.operation(1)?;
        let right = self.cell(right);
        self.steps.push(Step::One { to, a: right, f: |x| flag(yes(x)) });
        self.land(out);
        Ok(Value::Cell(to))
    }

    /// `if(test, this, that)` and `test ? this : that`: only one side runs.
    fn choose(&mut self, test: Value, closed: bool, side: fn(&mut Self, bool) -> Read<Value>) -> Read<Value> {
        let (test, to) = (self.cell(test), self.spare_cell());
        let other = self.jump(test, false);
        let this = side(self, closed)?;
        self.copy(to, this);
        let always = self.part.number(1.0);
        let out = self.jump(always, true);
        self.land(other);
        let that = side(self, closed)?;
        self.copy(to, that);
        self.land(out);
        Ok(Value::Cell(to))
    }

    /// A value with any signs in front of it. They bind looser than `^`: -2^2 is -4.
    fn signed(&mut self) -> Read<Value> {
        let (start, used) = (self.at, self.used);
        while let Some("-" | "+" | "!") = self.next() {
            self.at += 1;
        }
        if start == self.at {
            return self.primary();
        }
        let signs = start..self.at;
        self.deeper()?;
        let mut value = self.operation(6)?;
        self.depth -= 1;
        for i in signs.rev() {
            if let Some((_, f)) = ONES.iter().find(|(known, _)| Token::Sign(known) == self.tokens[i]) {
                value = self.one(used, *f, value);
            }
        }
        Ok(value)
    }

    fn primary(&mut self) -> Read<Value> {
        let token = *self.tokens.get(self.at).ok_or(Nonsense)?;
        self.at += 1;
        match token {
            Token::Number(value) => Ok(Value::Number(value)),
            Token::Name(name) if self.next() == Some("(") => self.call(name),
            Token::Name("$pi") => Ok(Value::Number(PI)),
            Token::Name("$e") => Ok(Value::Number(E)),
            Token::Name("$phi") => Ok(Value::Number((1.0 + 5f64.sqrt()) / 2.0)),
            Token::Name(name) => Ok(Value::Cell(self.part.cell(name))),
            Token::Sign("(") => {
                let end = self.ends[self.at - 1];
                let value = self.sequence(end > 0)?;
                self.at = self.at.max(end + 1);
                Ok(value)
            }
            Token::Sign(_) => Err(Nonsense),
        }
    }

    /// Statements up to the next comma or the end of the brackets; the value of
    /// the last one. Brackets that are never closed end with the statement.
    fn sequence(&mut self, closed: bool) -> Read<Value> {
        let used = self.used;
        let mut value = Value::Number(0.0);
        while self.at < self.tokens.len() {
            match self.next() {
                Some(")" | ",") => break,
                Some(";") if !closed => break,
                Some(";") => self.at += 1,
                _ => {
                    self.used = used;
                    value = self.expression()?;
                }
            }
        }
        Ok(value)
    }

    /// The next value between a function's brackets; 0 where there is none.
    fn argument(&mut self, closed: bool) -> Read<Value> {
        let value = self.sequence(closed)?;
        self.take(",");
        Ok(value)
    }

    /// The same, in a cell of its own or a variable's.
    fn argument_cell(&mut self, closed: bool) -> Read<u32> {
        let value = self.argument(closed)?;
        Ok(self.cell(value))
    }

    fn call(&mut self, name: &str) -> Read<Value> {
        let (end, used) = (self.ends[self.at], self.used);
        let closed = end > 0;
        self.at += 1;
        let value = match name {
            "if" => {
                let test = self.argument(closed)?;
                self.choose(test, closed, Self::argument)?
            }
            "exec2" | "exec3" => {
                for _ in 0..if name == "exec2" { 1 } else { 2 } {
                    self.argument(closed)?;
                }
                self.argument(closed)?
            }
            "assign" => {
                let (target, value) = (self.argument(closed)?, self.argument(closed)?);
                self.assign(target, value)?
            }
            "loop" => {
                let (turns, left, go_on) = (self.argument(closed)?, self.spare_cell(), self.spare_cell());
                self.copy(left, turns);
                let (top, one) = (self.steps.len() as u32, self.part.number(1.0));
                self.steps.push(Step::Two { to: go_on, a: left, b: one, f: |a, b| flag(a >= b) });
                let out = self.jump(go_on, false);
                self.steps.push(Step::Subtract { to: left, a: left, b: one });
                self.argument(closed)?;
                self.steps.push(Step::Back { to: top });
                self.land(out);
                Value::Number(0.0)
            }
            "while" => {
                // `while(work and test)`, or `while(test, work)` as newer players have it.
                let top = self.steps.len() as u32;
                let test = self.argument_cell(closed)?;
                let out = self.jump(test, false);
                self.argument(closed)?;
                self.steps.push(Step::Back { to: top });
                self.land(out);
                Value::Number(0.0)
            }
            "megabuf" | "gmegabuf" => Value::Memory { place: self.argument_cell(closed)?, shared: name == "gmegabuf" },
            "rand" => {
                let (below, to) = (self.argument_cell(closed)?, self.spare_cell());
                self.steps.push(Step::Random { to, below });
                Value::Cell(to)
            }
            _ => {
                if let Some((_, f)) = ONES.iter().find(|(known, _)| *known == name) {
                    let a = self.argument(closed)?;
                    self.one(used, *f, a)
                } else {
                    let (_, f) = TWOS.iter().find(|(known, _)| *known == name).ok_or(Nonsense)?;
                    let (a, b) = (self.argument(closed)?, self.argument(closed)?);
                    self.two(used, name, *f, a, b)
                }
            }
        };
        self.at = self.at.max(end + 1);
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A part after running code in it so many times.
    fn after(text: &str, times: usize) -> Part {
        let (mut part, mut machine) = (Part::default(), Machine::new(1));
        let code = Code::new(text, &mut part);
        for _ in 0..times {
            machine.fuel = 100_000;
            code.run(&mut part, &mut machine);
        }
        part
    }

    #[test]
    fn sums_come_out_as_in_the_original() {
        for (sum, value) in [
            ("2+3*4", 14.0), ("10-4-3", 3.0), ("8/2/2", 2.0), ("-2^2", -4.0), ("2*3%2", 2.0), ("7.9%4", 3.0), ("1+2<4", 1.0), ("6|1", 7.0), ("6&3", 2.0), ("!0", 1.0), ("- -3", 3.0),
            ("1==1.000001", 1.0), ("1!=2", 1.0), ("2>=2", 1.0), ("3 && 0", 0.0), ("0 || 5", 1.0), ("0 ? 1 : 2", 2.0), ("(1;2;3)", 3.0),
            ("above(2,1)", 1.0), ("below(2,1)", 0.0), ("equal(2,2)", 1.0), ("band(1,0)", 0.0), ("bor(1,0)", 1.0), ("bnot(1)", 0.0), ("if(3,4,5)", 4.0),
            ("int(-1.5)", -2.0), ("sign(-3)", -1.0), ("abs(-3)", 3.0), ("sqr(3)", 9.0), ("min(1,2)", 1.0), ("max(1,2)", 2.0), ("pow(2,3)", 8.0), ("atan2(1,0)", PI / 2.0), ("sigmoid(0,1)", 0.5), ("$PI", PI),
            (".5+1.+1e2", 101.5),
        ] {
            assert!((after(&format!("x={sum};"), 1).get("x") - value).abs() < 1e-9, "{sum}");
        }
    }

    #[test]
    fn the_memory_can_be_added_to_at_a_place_worked_out() {
        let part = after("n=4; megabuf(n+1)=2; megabuf(n+1) += megabuf(n+1)*3; megabuf(n+1) *= (1-n); gmegabuf(n*2) -= 5; x=megabuf(5); y=gmegabuf(8); z=megabuf(n+1)+=1;", 1);
        assert_eq!(["x", "y", "z"].map(|name| part.get(name)), [-24.0, -5.0, -23.0]);
    }

    #[test]
    fn what_cannot_be_worked_out_is_no_trouble() {
        for (sum, value) in [("1/0", 0.0), ("0/0", 0.0), ("5%0", 0.0), ("log(0)", 0.0), ("log(-1)", 0.0), ("exp(9999)", 0.0), ("pow(-8,1/3)", 0.0), ("invsqrt(0)", 0.0), ("sqrt(-4)", 2.0), ("asin(7)", PI / 2.0)] {
            assert_eq!(after(&format!("x={sum};"), 1).get("x"), value, "{sum}");
        }
    }

    #[test]
    fn names_ignore_case_start_at_nothing_and_keep_their_value() {
        let part = after("Count = COUNT + 1; y += 2; y *= 1.5; z -= count; w = never_set;", 2);
        assert_eq!(["count", "y", "z", "w"].map(|name| part.get(name)), [2.0, 7.5, -3.0, 0.0]);
    }

    #[test]
    fn sloppy_writing_is_understood() {
        let part = after("a = 1 ;; // b = 9;\n b=2; /* c = 9; */ c\n =\n3 ; \\\\ d = 9\n d=sin (0)+4; ; e=(2+3; f = max(1,(7;g=5", 1);
        assert_eq!(["a", "b", "c", "d", "e", "f", "g"].map(|name| part.get(name)), [1.0, 2.0, 3.0, 4.0, 5.0, 7.0, 5.0]);
    }

    #[test]
    fn a_line_that_makes_no_sense_is_left_out_and_the_rest_runs() {
        let mut part = Part::default();
        let code = Code::new("a=1; b=*3; no_such_thing(2); 5=c; a=a+1; if(1, a=a+1, d=); a=a+1;", &mut part);
        assert_eq!(code.skipped, 4);
        code.run(&mut part, &mut Machine { fuel: 100, ..Machine::new(1) });
        assert_eq!(part.get("a"), 3.0);
    }

    #[test]
    fn only_the_side_that_is_chosen_runs() {
        let part = after("if(1, a=1, b=1); if(0, c=1, d=1); 1 || (e=1); 0 && (f=1); 0 ? (g=1) : (h=1); i = if(1, 5);", 1);
        assert_eq!(["a", "b", "c", "d", "e", "f", "g", "h", "i"].map(|name| part.get(name)), [1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 5.0]);
    }

    #[test]
    fn loops_run_and_the_endless_ones_are_stopped() {
        assert_eq!(after("loop(10, x=x+1; loop(2, x=x+1));", 1).get("x"), 30.0);
        assert_eq!(after("x=5; while(x=x-1; y=y+1; x);", 1).get("y"), 5.0);
        let (mut part, mut machine) = (Part::default(), Machine::new(1));
        for endless in ["while(1);", "loop(1000000000, y=1);", "loop(100000, loop(100000, 1));"] {
            machine.fuel = 10_000;
            Code::new(endless, &mut part).run(&mut part, &mut machine);
            assert!((-100..=0).contains(&machine.fuel), "{endless}");
        }
        // Nothing else runs in this frame, and everything does in the next.
        let code = Code::new("after=after+1;", &mut part);
        code.run(&mut part, &mut machine);
        assert_eq!(part.get("after"), 0.0);
        machine.fuel = 10;
        code.run(&mut part, &mut machine);
        assert_eq!(part.get("after"), 1.0);
    }

    #[test]
    fn numbers_are_kept_by_their_place() {
        let part = after("megabuf(3)=7; megabuf(999999)=1; a = megabuf(3.4) + megabuf(4) + megabuf(999999); megabuf(-9)=1; megabuf(1e30)=1; megabuf(1048576)=1; b = megabuf(-9)+megabuf(1e30)+megabuf(1048576);", 1);
        assert_eq!([part.get("a"), part.get("b")], [8.0, 0.0]);
    }

    #[test]
    fn parts_share_registers_and_one_of_the_two_memories() {
        let (mut one, mut other, mut machine) = (Part::default(), Part::default(), Machine::new(1));
        machine.fuel = 1000;
        Code::new("reg07=7; x=1; megabuf(1)=1; gmegabuf(1)=2;", &mut one).run(&mut one, &mut machine);
        Code::new("a=reg07; b=x; c=megabuf(1); d=gmegabuf(1);", &mut other).run(&mut other, &mut machine);
        assert_eq!(["a", "b", "c", "d"].map(|name| other.get(name)), [7.0, 0.0, 0.0, 2.0]);
    }

    #[test]
    fn random_numbers_are_whole_and_below_the_limit() {
        let part = after("x=rand(4); megabuf(x)=1; top=max(top,x); parts=parts+abs(x-int(x)); y=megabuf(0)+megabuf(1)+megabuf(2)+megabuf(3); z=rand(0);", 200);
        assert_eq!(["top", "parts", "y", "z"].map(|name| part.get(name)), [3.0, 0.0, 4.0, 0.0]);
    }

    #[test]
    fn brackets_can_be_as_deep_as_anyone_likes() {
        for deep in ["(", "sin(", "-", "x=", "if(1,", "1+(", "a?", "2^-", "!2^-", "1+2^-"] {
            let part = after(&format!("before=1; x={}1; after=1;", deep.repeat(50_000)), 1);
            assert_eq!(part.get("before"), 1.0, "{deep}");
        }
    }

    #[test]
    fn any_jumble_of_pieces_is_safe_to_run() {
        const PIECES: [&str; 40] = [
            "x", "y", "q1", "reg01", "1", "2.5", "0", "1e9", "(", "(", "(", ")", ")", ")", ",", ",", ";", ";", "=", "=", "+=", "%=", "+", "-", "*", "/", "%", "^", "&&", "||", "?", ":", "!", "if(", "loop(", "while(", "megabuf(", "rand(", "sin(", "max(",
        ];
        let mut dice = Machine::new(3);
        for _ in 0..20_000 {
            let text: String = (0..30).map(|_| PIECES[(dice.chance() * PIECES.len() as f64) as usize]).collect::<Vec<_>>().join(" ");
            let (mut part, mut machine) = (Part::default(), Machine::new(1));
            let code = Code::new(&text, &mut part);
            machine.fuel = 2_000;
            code.run(&mut part, &mut machine);
            assert!(machine.fuel > -2_000, "{text}");
        }
    }
}
