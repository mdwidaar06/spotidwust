//! Synced lyrics: one list of lines, in every style (`LyricsMotion`).
//!
//! The app says which line is being sung and where the list is scrolled to;
//! getting there is up to this widget. The scroll position changes at once,
//! and each line is drawn away from its place by as much as it still has to
//! go, on a spring of its own. So the app builds nothing while the lines
//! move, and a line sent on again half way keeps its speed.
//!
//! A line whose words have times is lit word by word as they're sung, with a
//! soft edge that crosses each word in the time it takes. A line that only
//! has its start lights up as a whole.
//!
//! A line is one text layout, drawn a few times: offset copies for the blur
//! and the glow, and the sung words clipped out of a bright one. A line that
//! swells is drawn larger, never laid out again, so its text can't wrap
//! differently. Frames are asked for only while something moves or a word is
//! being sung; paused, or between lines, the lyrics cost nothing.
use crate::app::panel::{LyricsGeom, LINE_HEIGHT, LINE_PAD_X, LINE_PAD_Y};
use crate::live::{self, Playhead};
use crate::prefs::{LyricsAlign, LyricsMotion};
use crate::ui::spring::Spring;
use crate::ui::theme::{self, fade, mix};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::{self, Paragraph as _, Renderer as _};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::widget::text::LineHeight;
use iced::{window, Border, Color, Element, Event, Font, Length, Pixels, Point, Rectangle, Size, Transformation, Vector};
use spotidwid_core::lyrics::{Line, Lyrics, Word};
use std::time::{Duration, Instant};

type Paragraph = <iced::Renderer as text::Renderer>::Paragraph;

/// How much a line grows as it starts in the Pulse style, and the share of
/// that it keeps while it's sung.
pub const SWELL: f32 = 0.05;
const SUNG: f32 = 0.4;
/// The swell's springs (stiffness, damping): up as the line starts, back to
/// where it stays, and away when the line is over. It is at its largest about
/// when the singing starts, a quarter of a second after the light moves on.
const RISE: (f32, f32) = (260.0, 31.0);
const SETTLE: (f32, f32) = (46.0, 13.5);
const LET_GO: (f32, f32) = (90.0, 19.0);

/// The light on a line as it starts; it lets go like the swell.
const LIGHT: (f32, f32) = (170.0, 26.0);

/// The glide to the next line: nearly there in about 0.4 s.
const GLIDE: (f32, f32) = (110.0, 21.0);
/// The lines behind the one being sung start this much later each, up to
/// `TRAIL_LINES` of them.
const TRAIL: f32 = 0.028;
const TRAIL_LINES: usize = 6;
/// Bounce: a stiffer spring that goes this many pixels too far, each line
/// starting a beat after the one before.
const HOP: f32 = 210.0;
const HOP_OVER: f32 = 7.0;
const BEAT: f32 = 0.038;
const BEATS: usize = 9;
/// Fade and Slide: how long the lines take to go and come back in their new
/// places, and how much later that starts at the ends of the view.
const CROSS: f32 = 0.36;
const RIPPLE: f32 = 0.1;
/// Slide: how far to the side they go, as a share of the text size.
const ASIDE: f32 = 1.4;

/// Grow: how much larger the line being sung is, and its spring.
const GROWN: f32 = 0.16;
const GROWS: (f32, f32) = (120.0, 21.0);
/// Sweep: the light runs along a line in about 0.7 s.
const RUN: (f32, f32) = (52.0, 14.4);
/// Depth: how much smaller and fainter each line further away is, up to
/// `DEEPEST` lines.
const SMALLER: f32 = 0.075;
const FAINTER: f32 = 0.17;
const DEEPEST: f32 = 4.0;

/// How much wider than its place a line gets while it's sung.
pub fn swells(motion: LyricsMotion) -> f32 {
    match motion {
        LyricsMotion::Pulse => SWELL,
        LyricsMotion::Grow => GROWN,
        _ => 0.0,
    }
}

/// Stage: how much larger its line is than in a list, and the size of the
/// one waiting below against it.
const STAGE: f32 = 1.5;
const WAITING: f32 = 0.56;
/// How far down the stage is, and the most of the height its line takes.
const STAGE_AT: f32 = 0.45;
const STAGE_MAX: f32 = 0.6;
const STAGE_GAP: f32 = 22.0;
const ENTER: (f32, f32) = (105.0, 19.0);

/// How bright words not sung yet are, against sung ones.
const UNSUNG: f32 = 0.42;
/// The light's soft edge, as a share of the text size.
const EDGE: f32 = 0.9;
/// How long a word's glow lingers after it, in ms.
const LINGER: f32 = 700.0;
/// How often the light moves on.
const LIGHT_FRAME: f32 = 20.0;
/// How much a line one away is blurred, as a share of the text size.
const BLUR: f32 = 0.035;

/// Eight directions, and eight more that fall between them.
const D: f32 = std::f32::consts::FRAC_1_SQRT_2;
const RING: [(f32, f32); 8] = [(1.0, 0.0), (D, D), (0.0, 1.0), (-D, D), (-1.0, 0.0), (-D, -D), (0.0, -1.0), (D, -D)];
const C: f32 = 0.923_879_5;
const S: f32 = 0.382_683_43;
const INNER: [(f32, f32); 8] = [(C, S), (S, C), (-S, C), (-C, S), (-C, -S), (-S, -C), (S, -C), (C, -S)];
/// Rings of faint copies: how far out, which directions and how strong.
type Rings = &'static [(f32, [(f32, f32); 8], f32)];
/// Out of focus: a fainter copy in place, eight half way out between the
/// main directions and eight at the full distance. Two rings spread the
/// letters smoothly where one leaves a ghosted outline.
const SOFT: Rings = &[(0.5, INNER, 0.13), (1.0, RING, 0.07)];
/// The glow round lit text, as a share of its size: thickest a little way
/// out, so the letters keep their edges.
const GLOW: Rings = &[(0.1, INNER, 0.022), (0.22, RING, 0.027), (0.36, INNER, 0.013)];
const GLOW_REACH: f32 = 0.36;

fn paragraph(content: &str, size: f32, width: f32, align: LyricsAlign) -> text::Text<&str, Font> {
    text::Text {
        content,
        bounds: Size::new(width, f32::INFINITY),
        size: Pixels(size),
        line_height: LineHeight::Relative(LINE_HEIGHT),
        font: crate::ui::typeface::lyrics(),
        align_x: match align {
            LyricsAlign::Left => text::Alignment::Left,
            LyricsAlign::Centre => text::Alignment::Center,
        },
        align_y: iced::alignment::Vertical::Top,
        shaping: text::Shaping::default(),
        wrapping: text::Wrapping::WordOrGlyph,
    }
}

/// Where a list of these lines is scrolled to with line `active` in its middle.
pub fn middle(lyrics: &Lyrics, geom: LyricsGeom, active: usize) -> f32 {
    let tall = |line: &Line| height(&line.text, geom.size, geom.text_width);
    lyrics.lines[..active].iter().map(tall).sum::<f32>() + lyrics.lines.get(active).map_or(0.0, tall) / 2.0
}

/// The height of a line in the list, its padding included.
pub fn height(content: &str, size: f32, width: f32) -> f32 {
    padded(Paragraph::with_text(paragraph(content, size, width, LyricsAlign::Left)).min_height(), size)
}

fn padded(text: f32, size: f32) -> f32 {
    text.max(size * LINE_HEIGHT) + LINE_PAD_Y * 2.0
}

// --- Words -------------------------------------------------------------------------

/// When the light crosses each word, in ms, the next line starting at `until`.
fn times(line: &Line, until: u32) -> Vec<(usize, f32, f32)> {
    line.words.iter().enumerate().map(|(i, w)| (w.at, w.t as f32, line.word_end(i, until).max(w.t) as f32)).collect()
}

/// A row of a wrapped line: its box and its baseline, from the top of the
/// text, how far its letters reach, and the words on it.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    top: f32,
    height: f32,
    baseline: f32,
    left: f32,
    right: f32,
    /// Right to left.
    rtl: bool,
    words: Vec<Piece>,
}

/// The part of a row a word covers, and when the light crosses it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Piece {
    word: usize,
    left: f32,
    right: f32,
    /// Right to left.
    rtl: bool,
    from: f32,
    to: f32,
}

impl Piece {
    /// How much of it has been sung at `ms`, 0 to 1.
    fn sung(&self, ms: f32) -> f32 {
        if ms >= self.to {
            1.0
        } else {
            ((ms - self.from) / (self.to - self.from)).max(0.0)
        }
    }
}

fn rows(p: &Paragraph, words: &[(usize, f32, f32)]) -> Vec<Row> {
    let mut rows: Vec<Row> = p
        .buffer()
        .layout_runs()
        .map(|run| {
            let mut row = Row { top: run.line_top, height: run.line_height, baseline: run.line_y, left: f32::INFINITY, right: 0.0, rtl: run.rtl, words: Vec::new() };
            for g in run.glyphs.iter().filter(|g| !run.text[g.start..g.end].trim().is_empty()) {
                let (left, right) = (g.x, g.x + g.w);
                row.left = row.left.min(left);
                row.right = row.right.max(right);
                // The last word that starts before this letter.
                let Some(word) = words.partition_point(|w| w.0 <= g.start).checked_sub(1) else { continue };
                match row.words.iter_mut().find(|p| p.word == word) {
                    Some(p) => (p.left, p.right) = (p.left.min(left), p.right.max(right)),
                    None => row.words.push(Piece { word, left, right, rtl: g.level.is_rtl(), from: 0.0, to: 0.0 }),
                }
            }
            row.left = row.left.min(row.right);
            row.words.sort_by(|a, b| a.left.total_cmp(&b.left));
            row
        })
        .collect();
    // A word that wraps gives each of its rows a share of its time.
    for (i, (_, from, to)) in words.iter().enumerate() {
        let mut pieces: Vec<&mut Piece> = rows.iter_mut().flat_map(|r| &mut r.words).filter(|p| p.word == i).collect();
        let total: f32 = pieces.iter().map(|p| p.right - p.left).sum();
        let mut start = *from;
        for p in &mut pieces {
            p.from = start;
            start += (to - from) * (p.right - p.left) / total.max(1.0);
            p.to = start;
        }
    }
    rows
}

// --- State ---------------------------------------------------------------------------

/// Synced lyrics, for a scrolling list or in a place of their own.
pub struct Lines<'a, Message> {
    pub lyrics: &'a Lyrics,
    pub geom: LyricsGeom,
    /// They're in a scrollable. Otherwise they fill their place (Stage always does).
    pub scrolls: bool,
    pub motion: LyricsMotion,
    pub align: LyricsAlign,
    /// The line being sung.
    pub active: Option<usize>,
    /// Where the list is scrolled to (none: scrolled by hand, wherever it is).
    pub at: Option<f32>,
    /// Another view, with other places for its lines, has taken over: this one
    /// stays where it is while it leaves the screen.
    pub leaving: bool,
    /// When the lyrics last went straight to their place. Another time here,
    /// and they do it again rather than move there.
    pub placed: Option<Instant>,
    pub clock: Playhead,
    /// The other lines are out of focus.
    pub blur: bool,
    /// Blur and glow at all (not on Low performance).
    pub rich: bool,
    /// The motion setting. Off, every change is instant.
    pub moving: bool,
    /// Physical pixels in a logical one.
    pub scale: f32,
    /// A click on a line that starts at this many ms.
    pub on_seek: fn(u32) -> Message,
    /// The next line starts.
    pub on_next: Message,
}

struct State {
    lines: Vec<Shown>,
    /// What the last frame showed (`at` is NaN before the first).
    placed: Option<Instant>,
    active: Option<usize>,
    at: f32,
    /// How far the list is scrolled.
    offset: f32,
    now: Instant,
    /// The last frame's time, while something moves.
    last: Option<Instant>,
    cross: Option<Cross>,
    hovered: Option<usize>,
    pressed: Option<usize>,
}

impl State {
    fn new() -> Self {
        State { lines: Vec::new(), placed: None, active: None, at: f32::NAN, offset: 0.0, now: Instant::now(), last: None, cross: None, hovered: None, pressed: None }
    }
}

/// What Fade and Slide are changing from.
#[derive(Debug, Clone, Copy)]
struct Cross {
    start: Instant,
    active: Option<usize>,
    at: f32,
}

/// A line: its text, and how it looks at the moment.
struct Shown {
    text: text::paragraph::Plain<Paragraph>,
    words: Vec<Word>,
    rows: Vec<Row>,
    /// Its place in the list.
    top: f32,
    height: f32,
    /// The scroll position it is drawn at, and where it goes next and when.
    place: Spring,
    next: Option<(Instant, f32)>,
    /// 1: being sung.
    focus: Spring,
    blur: Spring,
    /// 1: as large as the pulse gets.
    swell: Spring,
    rising: bool,
    /// Stage: how many lines away from the one being sung (-1: gone, 2: not in sight yet).
    /// Depth: the same, up or down.
    slot: Spring,
}

impl Shown {
    fn new() -> Self {
        let spring = |(stiffness, damping): (f32, f32)| Spring::with(0.0, stiffness, damping);
        Shown {
            text: text::paragraph::Plain::default(),
            words: Vec::new(),
            rows: Vec::new(),
            top: 0.0,
            height: 0.0,
            place: spring(GLIDE),
            next: None,
            focus: spring(LIGHT),
            blur: spring((120.0, 22.0)),
            swell: spring(LET_GO),
            rising: false,
            slot: spring(ENTER),
        }
    }

    /// The height of its text.
    fn text_height(&self) -> f32 {
        self.height - LINE_PAD_Y * 2.0
    }

    /// The pulse: up, and then back to where it stays while the line is sung.
    fn pulse(&mut self) {
        self.rising = true;
        self.swell.tune(RISE);
        self.swell.set(1.0);
    }
}

/// One step of `spring`, landing once it is `close` and slow. True while it moves.
fn step(spring: &mut Spring, dt: f32, close: f32) -> bool {
    spring.step(dt);
    if (spring.value - spring.target).abs() < close && spring.velocity.abs() < close * 12.0 {
        spring.snap(spring.target);
    }
    !spring.settled()
}

/// How a line is drawn.
#[derive(Debug, Clone, Copy)]
struct Pose {
    /// How far to the side of its place it is, and the top of its text in the list.
    x: f32,
    y: f32,
    scale: f32,
    /// Its rows move apart as it grows; otherwise each grows where it is.
    apart: bool,
    alpha: f32,
    focus: f32,
    blur: f32,
    /// How strong its glow is (1: the soft one a sung line keeps).
    glow: f32,
}

impl<Message> Lines<'_, Message> {
    fn stage(&self) -> bool {
        self.motion == LyricsMotion::Stage
    }

    /// The lines go and come back rather than move.
    fn crosses(&self) -> bool {
        matches!(self.motion, LyricsMotion::Fade | LyricsMotion::Slide)
    }

    fn fills(&self) -> bool {
        self.stage() || !self.scrolls
    }

    /// The size the text is laid out at. On the stage never so large that
    /// long words don't fit.
    fn size(&self) -> f32 {
        if self.stage() {
            (self.geom.size * STAGE).min(self.geom.text_width / 8.0).round()
        } else {
            self.geom.size
        }
    }

    /// Lays the lines out one under the other. Returns the list's height:
    /// half the view above and below, so any line can be in the middle.
    fn lay_out(&self, state: &mut State) -> f32 {
        let lines = &self.lyrics.lines;
        let size = self.size();
        let mut top = self.geom.viewport / 2.0;
        state.lines.resize_with(lines.len(), Shown::new);
        for (i, (line, shown)) in lines.iter().zip(&mut state.lines).enumerate() {
            let changed = shown.text.update(paragraph(&line.text, size, self.geom.text_width, self.align));
            if changed || shown.words != line.words {
                let until = lines[i + 1..].iter().find_map(|l| l.t).unwrap_or(self.clock.end);
                shown.rows = rows(shown.text.raw(), &times(line, until));
                shown.words.clone_from(&line.words);
            }
            shown.top = top;
            shown.height = padded(shown.text.min_height(), size);
            top += shown.height;
        }
        top + self.geom.viewport / 2.0
    }

    /// How much line `i` is blurred while `active` is sung.
    fn blur_of(&self, i: usize, active: Option<usize>) -> f32 {
        if self.blur && self.rich {
            i.abs_diff(active.unwrap_or(0)).min(3) as f32 * self.geom.size * BLUR
        } else {
            0.0
        }
    }

    /// Moves everything on to `now`, the list being scrolled to `offset`.
    /// True while something moves.
    fn advance(&self, state: &mut State, now: Instant, offset: f32) -> bool {
        let dt = state.last.map_or(1.0 / 60.0, |last| now.saturating_duration_since(last).as_secs_f32()).min(0.05);
        let still = !self.moving || state.at.is_nan() || state.placed != self.placed;
        let to = if self.leaving && !state.at.is_nan() { Some(state.at) } else { self.at };
        let at = to.map_or(offset, f32::round);
        let turned = !still && state.active != self.active;
        if still || self.stage() {
            for line in &mut state.lines {
                line.next = None;
                line.place.snap(at);
            }
        } else if to.is_none() {
            // The hand moves every line; one on its way gets there all the same.
            for line in &mut state.lines {
                line.place.value += at - state.offset;
                line.place.set(at);
                line.next = line.next.map(|(start, _)| (start, at));
            }
        } else if at != state.at && !self.crosses() {
            self.send(state, now, at);
        }
        if self.crosses() {
            if turned || !still && to.is_some() && at != state.at {
                state.cross = Some(Cross { start: now, active: state.active, at: state.at });
                state.lines.iter_mut().for_each(|line| line.place.snap(at));
            }
            // Scrolled by hand meanwhile, both go along.
            if let Some(cross) = state.cross.as_mut().filter(|_| to.is_none()) {
                cross.at = at;
            }
        }
        if still || state.cross.is_some_and(|c| now.saturating_duration_since(c.start).as_secs_f32() >= CROSS + RIPPLE) {
            state.cross = None;
        }

        let mut moving = state.cross.is_some();
        for (i, line) in state.lines.iter_mut().enumerate() {
            let active = self.active == Some(i);
            let focus = f32::from(u8::from(active));
            let blur = self.blur_of(i, self.active);
            let sung = match self.motion {
                LyricsMotion::Pulse if active => SUNG,
                LyricsMotion::Grow if active => 1.0,
                _ => 0.0,
            };
            let away = i as f32 - self.active.map_or(-1.0, |a| a as f32);
            let slot = if self.motion == LyricsMotion::Depth { away.abs().min(DEEPEST) } else { away.clamp(-1.0, 2.0) };
            if still || self.crosses() {
                line.focus.snap(focus);
                line.blur.snap(blur);
            }
            if still || !matches!(self.motion, LyricsMotion::Stage | LyricsMotion::Depth) {
                line.slot.snap(slot);
            }
            if still {
                line.rising = false;
                line.swell.snap(sung);
            } else if turned && self.motion == LyricsMotion::Pulse {
                // Words light up as they're sung: a line of them comes forward without the flash.
                if active && line.words.is_empty() {
                    line.pulse();
                } else {
                    line.rising = false;
                    line.swell.tune(LET_GO);
                    line.swell.set(sung);
                }
            }
            if !still && self.motion == LyricsMotion::Grow {
                line.swell.tune(GROWS);
                line.swell.set(sung);
            }
            line.focus.tune(match (active, self.motion) {
                (true, LyricsMotion::Sweep) => RUN,
                (true, _) => LIGHT,
                (false, _) => LET_GO,
            });
            line.focus.set(focus);
            line.blur.set(blur);
            line.slot.set(slot);
            if let Some((_, to)) = line.next.take_if(|(start, _)| now >= *start) {
                line.place.set(to);
            }
            moving |= line.next.is_some();
            moving |= step(&mut line.place, dt, 0.3);
            moving |= step(&mut line.focus, dt, 0.004);
            moving |= step(&mut line.blur, dt, 0.02);
            moving |= step(&mut line.slot, dt, 0.001);
            moving |= step(&mut line.swell, dt, 0.004);
            if line.rising && line.swell.value > 0.95 {
                line.rising = false;
                line.swell.tune(SETTLE);
                line.swell.set(sung);
                moving = true;
            }
        }
        state.placed = self.placed;
        state.active = self.active;
        state.at = at;
        state.offset = offset;
        state.now = now;
        state.last = moving.then_some(now);
        moving
    }

    /// Sends every line on to scroll position `at`, each in its turn.
    fn send(&self, state: &mut State, now: Instant, at: f32) {
        let way = at - state.at;
        let view = self.geom.viewport;
        if way.abs() > view * 0.75 {
            // Far away: only the last stretch of it, all together.
            for line in &mut state.lines {
                line.next = None;
                line.place.snap(at - way.signum() * view * 0.5);
                line.place.tune(GLIDE);
                line.place.set(at);
            }
            return;
        }
        let hop = self.motion == LyricsMotion::Bounce;
        // The lines in front, the upper ones on the way up, are never late:
        // the ones behind would run into them.
        let seen = |line: &Shown| line.top + line.height > at.min(state.at) && line.top < at.max(state.at) + view;
        let front = match self.active.filter(|_| !hop) {
            Some(active) => active,
            None if way > 0.0 => state.lines.iter().position(seen).unwrap_or(0),
            None => state.lines.iter().rposition(seen).unwrap_or(0),
        };
        for (i, line) in state.lines.iter_mut().enumerate() {
            let behind = if way > 0.0 { i.saturating_sub(front) } else { front.saturating_sub(i) };
            let delay = if hop {
                line.place.tune((HOP, hop_damping(way.abs())));
                BEAT * behind.min(BEATS) as f32
            } else {
                line.place.tune(GLIDE);
                TRAIL * behind.min(TRAIL_LINES) as f32
            };
            let start = now + Duration::from_secs_f32(delay);
            // One already waiting doesn't wait any longer for being sent further.
            let start = line.next.map_or(start, |(waiting, _)| waiting.min(start));
            line.next = Some((start, at));
        }
    }

    /// How long until the light on the words needs another frame, in ms.
    fn light_due(&self, state: &State) -> Option<f32> {
        let line = state.lines.get(self.active?)?;
        let ms = self.clock.ms(state.now);
        let linger = if self.rich { LINGER } else { 0.0 };
        let due = |p: &Piece| {
            if ms < p.from {
                Some(p.from - ms)
            } else {
                (self.moving && ms < p.to + linger).then_some(LIGHT_FRAME)
            }
        };
        line.rows.iter().flat_map(|r| &r.words).filter_map(due).min_by(f32::total_cmp)
    }

    /// How long until the light moves on to the next line, in ms.
    fn next_due(&self, now: Instant) -> Option<f32> {
        let start = (self.active.map_or(0, |a| a + 1)..self.lyrics.lines.len()).find_map(|i| self.lyrics.starts(i))?;
        // One after the end of the song never starts.
        (start < self.clock.end).then(|| start as f32 - self.clock.ms(now))
    }

    // --- Drawing ----------------------------------------------------------------------

    /// How line `i` is drawn right now (none: out of sight on the stage).
    fn pose(&self, state: &State, i: usize, bounds: Rectangle) -> Option<Pose> {
        let line = &state.lines[i];
        if self.stage() {
            return self.on_stage(state, i, bounds);
        }
        let swell = line.swell.value;
        let deep = if self.motion == LyricsMotion::Depth { line.slot.value.max(0.0) } else { 0.0 };
        Some(Pose {
            x: 0.0,
            y: bounds.y + line.top + LINE_PAD_Y + state.offset - line.place.value,
            scale: 1.0 + swells(self.motion) * swell - SMALLER * deep,
            apart: false,
            alpha: 1.0 - FAINTER * deep,
            focus: line.focus.value.clamp(0.0, 1.0),
            blur: line.blur.value.max(0.0),
            glow: if self.motion == LyricsMotion::Pulse { 1.0 + 2.4 * ((swell - SUNG) / (1.0 - SUNG)).clamp(0.0, 1.0) } else { 1.0 },
        })
    }

    /// Stage: line `i` between its places, in the middle, waiting below it,
    /// or leaving above. The places depend only on the lines beside it, so
    /// they stay put as the light moves on.
    fn on_stage(&self, state: &State, i: usize, bounds: Rectangle) -> Option<Pose> {
        let line = &state.lines[i];
        let slot = line.slot.value;
        if slot <= -0.99 || slot >= 1.99 {
            return None;
        }
        let room = bounds.height * STAGE_MAX;
        let blank = self.size() * LINE_HEIGHT;
        let large = |line: &Shown| (room / line.text_height()).min(1.0);
        let tall = |line: Option<&Shown>| line.map_or(blank, |l| l.text_height() * large(l));
        let own = line.text_height();
        let before = tall(i.checked_sub(1).map(|b| &state.lines[b]));
        let after = tall(state.lines.get(i + 1));
        // What's left below the line before it.
        let left = bounds.height * (1.0 - STAGE_AT) - before / 2.0 - STAGE_GAP;
        let small = (WAITING * large(line)).min(left / own).max(0.1);
        let below = before / 2.0 + STAGE_GAP + own * small / 2.0;
        let above = -(after / 2.0 + STAGE_GAP + own * large(line) / 2.0);
        // Its middle, from the middle of the stage, its size and how much it shows.
        let places = [(above, large(line) * 0.94, 0.0), (0.0, large(line), 1.0), (below, small, 1.0), (below + STAGE_GAP * 2.0, small, 0.0)];
        let from = slot.floor().clamp(-1.0, 1.0);
        let (a, b) = (places[(from + 1.0) as usize], places[(from + 2.0) as usize]);
        let t = slot - from;
        let between = |a: f32, b: f32| a + (b - a) * t;
        let scale = between(a.1, b.1);
        let middle = bounds.y + bounds.height * STAGE_AT + between(a.0, b.0);
        Some(Pose {
            x: 0.0,
            y: middle - own * scale / 2.0,
            scale,
            apart: true,
            alpha: between(a.2, b.2).clamp(0.0, 1.0),
            focus: (1.0 - slot).clamp(0.0, 1.0),
            blur: line.blur.value.max(0.0).min(self.geom.size * BLUR),
            glow: 1.0,
        })
    }

    /// Fade and Slide: how much a line in the list scrolled to `at` shows, 0 to 1,
    /// and how far to the side it is, with the old places going or the new ones
    /// coming. It starts in the middle and spreads. Old and new hardly overlap:
    /// two texts on top of each other are a mess.
    fn crossed(&self, cross: Cross, now: Instant, line: &Shown, at: f32, old: bool) -> (f32, f32) {
        let half = self.geom.viewport / 2.0;
        let out = ((line.top + line.height / 2.0 - at - half) / half).abs().min(1.0);
        let t = (now.saturating_duration_since(cross.start).as_secs_f32() - RIPPLE * out) / CROSS;
        let t = if old { 1.0 - t / 0.42 } else { (t - 0.32) / 0.68 }.clamp(0.0, 1.0);
        let aside = if self.motion == LyricsMotion::Slide { self.geom.size * ASIDE * (1.0 - t).powi(2) } else { 0.0 };
        (t * t * (3.0 - 2.0 * t), if old { -aside } else { aside })
    }

    /// The part of the list line `i` takes, as it's drawn right now.
    fn area(&self, state: &State, i: usize, bounds: Rectangle) -> Option<Rectangle> {
        let pose = self.pose(state, i, bounds)?;
        let line = &state.lines[i];
        // A line that swells keeps the box it has.
        let scale = if pose.apart { pose.scale } else { 1.0 };
        (pose.alpha > 0.5).then(|| Rectangle { y: pose.y - LINE_PAD_Y, height: line.text_height() * scale + LINE_PAD_Y * 2.0, ..bounds })
    }

    /// The line under the cursor that a click would play.
    fn under(&self, state: &State, bounds: Rectangle, cursor: mouse::Cursor) -> Option<usize> {
        let p = cursor.position_over(bounds)?;
        (0..state.lines.len()).find(|i| self.lyrics.lines[*i].t.is_some() && self.area(state, *i, bounds).is_some_and(|a| a.contains(p)))
    }

    /// How much of a line shows with its middle at `y` and half its height
    /// `half`: the lines of a list fade out towards the ends of it, or of the
    /// part that is `seen` where it scrolls, and are gone before they're cut.
    fn clear_of_ends(&self, y: f32, half: f32, bounds: Rectangle, seen: Rectangle) -> f32 {
        if self.stage() {
            return 1.0;
        }
        let size = self.geom.size;
        let to_end = |list: Rectangle| (y - list.y).min(list.y + list.height - y) / size;
        let shown = match self.scrolls {
            // The letters leave about 0.35 of their size free above and below.
            // One in the middle always shows, however many rows it has.
            true => to_end(seen) - half.min(seen.height / 2.0 - size * 0.65) / size + 0.35,
            false => to_end(bounds) / 1.8,
        };
        shown.clamp(0.0, 1.0)
    }

    fn draw_line(&self, brush: &mut Brush<'_>, state: &State, i: usize, active: Option<usize>, mut pose: Pose, bounds: Rectangle) {
        let line = &state.lines[i];
        let half = line.text_height() * pose.scale / 2.0;
        pose.alpha *= self.clear_of_ends(pose.y + half, half, bounds, brush.clip);
        let text = line.text.raw();
        let size = self.size() * pose.scale;
        let reach = if self.rich { size * GLOW_REACH } else { 0.0 }.max(pose.blur) + 4.0;
        let clip = brush.clip;
        if pose.alpha < 0.005 || pose.y + line.text_height() * pose.scale + reach < clip.y || pose.y - reach > clip.y + clip.height {
            return;
        }
        let left = match self.align {
            LyricsAlign::Left => bounds.x + LINE_PAD_X,
            LyricsAlign::Centre => bounds.center_x() - text.min_width() / 2.0,
        } + pose.x;
        // Where the text goes for its rows to sit on whole pixels.
        let top = |baseline: f32| level((pose.y - state.offset) * self.scale, baseline * self.scale, pose.scale, pose.apart) / self.scale + state.offset;
        let rows: Vec<(&Row, Print<'_>, Rectangle)> = line
            .rows
            .iter()
            .enumerate()
            .map(|(n, row)| {
                // It grows from its left edge, or from its middle where it's centred.
                let pivot = match self.align {
                    LyricsAlign::Left => 0.0,
                    LyricsAlign::Centre => (row.left + row.right) / 2.0,
                };
                let print = Print { text, at: Point::new(left + pivot * (1.0 - pose.scale), top(row.baseline)), scale: pose.scale };
                // Its part of the text, with room above the first row and below the last.
                let top = if n == 0 { clip.y } else { print.at.y + row.top * pose.scale };
                let bottom = if n + 1 == line.rows.len() { clip.y + clip.height } else { print.at.y + (row.top + row.height) * pose.scale };
                (row, print, Rectangle { y: top, height: (bottom - top).max(0.0), ..clip }.intersection(&clip).unwrap_or_default())
            })
            .collect();

        let worded = !line.words.is_empty();
        let rest = if active.is_some_and(|a| i < a) { theme::dim() } else { theme::faint() };
        // Sweep: the light runs along the line as it comes on, and goes as in the others.
        let runs = self.motion == LyricsMotion::Sweep && !worded && active == Some(i) && pose.focus < 0.995;
        let lit = if worded { fade(theme::text(), UNSUNG) } else { theme::text() };
        let color = fade(if runs { rest } else { mix(rest, lit, pose.focus) }, pose.alpha);
        let shows = pose.focus * pose.alpha;
        if self.rich && shows > 0.005 {
            if worded {
                for (row, print, clip) in &rows {
                    self.glow_words(brush, state.now, print, row, shows, *clip);
                }
            } else if let Some((_, print, _)) = rows.get(rows.len() / 2) {
                brush.glow(print, size, fade(shine(), pose.glow * shows), clip);
            }
        }
        if pose.scale == 1.0 && !pose.apart {
            // All in one go: its rows are where the layout has them.
            brush.soft(&Print { text, at: Point::new(left, top(0.0)), scale: 1.0 }, color, pose.blur, clip);
        } else {
            for (_, print, clip) in &rows {
                brush.soft(print, color, pose.blur, *clip);
            }
        }
        if worded && shows > 0.005 {
            for (row, print, clip) in &rows {
                self.light_words(brush, self.clock.ms(state.now), print, &row.words, shows, *clip);
            }
        }
        if runs {
            // Each row in its turn, for as long as it is.
            let all: f32 = line.rows.iter().map(|r| r.right - r.left).sum();
            let mut from = 0.0;
            for (row, print, clip) in &rows {
                let to = from + (row.right - row.left) / all.max(1.0);
                let whole = Piece { word: 0, left: row.left, right: row.right, rtl: row.rtl, from, to };
                self.light_words(brush, pose.focus, print, &[whole], pose.alpha, *clip);
                from = to;
            }
        }
    }

    /// How much of a word has been sung at `ms`. Without motion it lights up as a whole.
    fn sung(&self, p: &Piece, ms: f32) -> f32 {
        if self.moving { p.sung(ms) } else { f32::from(u8::from(ms >= p.from)) }
    }

    /// The glow round the words of a row that are sung: bright on the one being
    /// sung, then back to the soft one of the rest.
    fn glow_words(&self, brush: &mut Brush<'_>, now: Instant, print: &Print<'_>, row: &Row, shows: f32, clip: Rectangle) {
        let ms = self.clock.ms(now);
        let glow = |p: &Piece| {
            let after = if self.moving { ((ms - p.to) / LINGER).clamp(0.0, 1.0) } else { 1.0 };
            self.sung(p, ms) * (1.0 + 1.6 * (1.0 - after).powi(2))
        };
        let size = self.size() * print.scale;
        for (left, right, glow) in glows(&row.words, self.size() * GLOW_REACH, glow) {
            if let Some(clip) = print.part(left, right, clip).filter(|_| glow > 0.01) {
                brush.glow(print, size, fade(shine(), glow * shows), clip);
            }
        }
    }

    /// The words of a row sung by `ms`, bright, with the light's soft edge on the one
    /// being sung.
    fn light_words(&self, brush: &mut Brush<'_>, ms: f32, print: &Print<'_>, words: &[Piece], shows: f32, clip: Rectangle) {
        let lit = fade(theme::text(), shows);
        for (from, to) in stretches(words, |p| self.sung(p, ms) >= 1.0) {
            let (first, last) = (&words[from], &words[to - 1]);
            let sung = self.sung(first, ms);
            if sung >= 1.0 {
                // Letters can reach a little past their own width.
                if let Some(clip) = print.part(first.left - 2.0, last.right + 2.0, clip) {
                    brush.fill(print, Vector::ZERO, lit, clip);
                }
            } else if sung > 0.0 {
                for (from, to, strength) in edge(first.right - first.left, sung, self.size() * EDGE) {
                    let (left, right) = if first.rtl { (first.right - to, first.right - from) } else { (first.left + from, first.left + to) };
                    if let Some(clip) = print.part(left, right, clip) {
                        brush.fill(print, Vector::ZERO, fade(lit, strength), clip);
                    }
                }
            }
        }
    }
}

/// The colour of the glow.
fn shine() -> Color {
    // Round dark words a strong one would only smudge them.
    if theme::light() { fade(theme::accent(), 0.4) } else { mix(theme::accent(), theme::text(), 0.3) }
}

/// Text to draw: where the top left of its layout goes, and how large.
struct Print<'a> {
    text: &'a Paragraph,
    at: Point,
    scale: f32,
}

impl Print<'_> {
    /// The part of `clip` between two places across the text.
    fn part(&self, left: f32, right: f32, clip: Rectangle) -> Option<Rectangle> {
        Rectangle { x: self.at.x + left * self.scale, width: (right - left) * self.scale, ..clip }.intersection(&clip)
    }
}

/// Draws text, inside `clip` or a part of it.
struct Brush<'a> {
    renderer: &'a mut iced::Renderer,
    clip: Rectangle,
    /// Physical pixels in a logical one.
    px: f32,
}

impl Brush<'_> {
    /// `print` in `color`, `by` away from its place.
    fn fill(&mut self, print: &Print<'_>, by: Vector, color: Color, clip: Rectangle) {
        let at = print.at + by;
        if color.a < 0.003 {
            return;
        }
        if print.scale == 1.0 {
            self.renderer.fill_paragraph(print.text, at, color, clip);
            return;
        }
        let t = Transformation::translate(at.x, at.y) * Transformation::scale(print.scale);
        self.renderer.with_transformation(t, |renderer| renderer.fill_paragraph(print.text, Point::ORIGIN, color, clip * t.inverse()));
    }

    /// Copies round `print`, `far` px out.
    fn rings(&mut self, print: &Print<'_>, rings: Rings, far: f32, color: Color, clip: Rectangle) {
        for (reach, ring, weight) in rings {
            let far = (far * reach).max(1.0) * self.px;
            for (x, y) in ring {
                // In whole pixels: all copies then use the same letters from the renderer's cache.
                let by = Vector::new((x * far).round() / self.px, (y * far).round() / self.px);
                self.fill(print, by, fade(color, *weight), clip);
            }
        }
    }

    /// `print` in `color`, blurred by about `r` px.
    fn soft(&mut self, print: &Print<'_>, color: Color, r: f32, clip: Rectangle) {
        let k = if r < 0.4 { 0.0 } else { (r / 2.5).min(1.0) };
        self.fill(print, Vector::ZERO, fade(color, 1.0 - 0.6 * k), clip);
        if k > 0.0 {
            self.rings(print, SOFT, r, fade(color, k), clip);
        }
    }

    /// Light round the letters of `print`, text of `size` px.
    fn glow(&mut self, print: &Print<'_>, size: f32, color: Color, clip: Rectangle) {
        self.rings(print, GLOW, size, color, clip);
    }
}

/// The words from..to that can be drawn in one go: neighbours that are both
/// `done`, and every other one by itself.
fn stretches(words: &[Piece], done: impl Fn(&Piece) -> bool) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for i in 0..words.len() {
        match out.last_mut() {
            Some((_, to)) if done(&words[i - 1]) && done(&words[i]) => *to = i + 1,
            _ => out.push((i, i + 1)),
        }
    }
    out
}

/// The glow along a row whose words glow this strongly: strips (from, to,
/// strength) side by side, as glows that overlap would add up. Across the gap
/// between two words it changes in steps from the one's to the other's.
fn glows(words: &[Piece], reach: f32, glow: impl Fn(&Piece) -> f32) -> Vec<(f32, f32, f32)> {
    const STEPS: u8 = 3;
    let mut strips = Vec::new();
    let mut left = words.first().map_or(0.0, |w| w.left - reach);
    for (from, to) in stretches(words, |p| glow(p) == 1.0) {
        let (last, strength) = (&words[to - 1], glow(&words[from]));
        let Some(next) = words.get(to) else {
            strips.push((left, last.right + reach, strength));
            break;
        };
        strips.push((left, last.right, strength));
        let at = |step: u8| last.right + (next.left - last.right) * f32::from(step) / f32::from(STEPS);
        for step in 0..STEPS {
            let share = (f32::from(step) + 0.5) / f32::from(STEPS);
            strips.push((at(step), at(step + 1), strength + (glow(next) - strength) * share));
        }
        left = next.left;
    }
    strips
}

/// Where the top of a text drawn at `scale` goes so that the row with this
/// `baseline` (from the top, unscaled) sits on the pixel it should: the one
/// it has in a text at `top` that isn't scaled, or for one that grows as a
/// whole (`apart`), the nearest to where that puts it. All in physical pixels.
///
/// The renderer cuts a text's top down to a whole pixel and rounds each
/// baseline's distance from it, so a row in a text that just grows jumps a
/// pixel up and down. Taking that distance off first, it holds still.
fn level(top: f32, baseline: f32, scale: f32, apart: bool) -> f32 {
    let line = if apart { (top + baseline * scale).round() } else { top.trunc() + baseline.round() };
    line - (baseline * scale).round() + 0.5
}

/// How far over a hop of `way` px may go, as the damping that does it: a few
/// pixels however far it is.
fn hop_damping(way: f32) -> f32 {
    let over = (HOP_OVER / way.max(1.0)).clamp(0.01, 0.2).ln();
    let ratio = -over / (std::f32::consts::PI.powi(2) + over * over).sqrt();
    2.0 * HOP.sqrt() * ratio
}

/// The light on a word `width` px wide, `sung` of the way through it: strips
/// (from, to, strength), one of everything the light has passed and thin ones
/// across its soft edge. The edge comes in from outside the word and has left
/// it by the end, so the word starts dim and ends fully lit.
fn edge(width: f32, sung: f32, soft: f32) -> Vec<(f32, f32, f32)> {
    let passed = sung * (width + soft) - soft;
    let count = (soft / 3.0).ceil().max(1.0);
    let mut strips = vec![(0.0, passed.min(width), 1.0)];
    for n in 0..count as u16 {
        let at = |n: u16| passed + soft * f32::from(n) / count;
        let t = 1.0 - (f32::from(n) + 0.5) / count;
        strips.push((at(n).max(0.0), at(n + 1).min(width), t * t * (3.0 - 2.0 * t)));
    }
    strips.retain(|(from, to, _)| to > from);
    strips
}

impl<Message: Clone> Widget<Message, iced::Theme, iced::Renderer> for Lines<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, if self.fills() { Length::Fill } else { Length::Shrink })
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::new())
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let height = self.lay_out(tree.state.downcast_mut::<State>());
        let max = limits.max();
        layout::Node::new(Size::new(max.width, if self.fills() { max.height } else { height }))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                // What the list shows starts as far down as it is scrolled.
                let offset = if self.fills() { 0.0 } else { viewport.y - bounds.y };
                if self.advance(state, *now, offset) {
                    shell.request_redraw();
                }
                if self.clock.playing {
                    let next = self.next_due(*now);
                    if next.is_some_and(|ms| ms <= 0.0) {
                        shell.publish(self.on_next.clone());
                    }
                    let after = |ms: f32| Duration::from_secs_f32(ms / 1000.0);
                    if let Some(ms) = self.light_due(state) {
                        // On its way across a word it goes with the visualisers' pictures.
                        shell.request_redraw_at(if ms > LIGHT_FRAME { *now + after(ms) } else { live::due_after(*now, after(LIGHT_FRAME)) });
                    }
                    if let Some(ms) = next {
                        shell.request_redraw_at(*now + after(ms.max(LIGHT_FRAME)));
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                state.pressed = self.under(state, bounds, cursor);
                if state.pressed.is_some() {
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(i) = state.pressed.take() {
                    if let Some(t) = self.lyrics.lines.get(i).and_then(|l| l.t).filter(|_| self.under(state, bounds, cursor) == Some(i)) {
                        shell.publish((self.on_seek)(t));
                    }
                    shell.capture_event();
                }
            }
            _ => {}
        }
        let hovered = self.under(state, bounds, cursor);
        if hovered != state.hovered {
            state.hovered = hovered;
            shell.request_redraw();
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else { return };
        if let Some(area) = state.hovered.and_then(|i| self.area(state, i, bounds)).and_then(|a| a.intersection(&clip)) {
            renderer.fill_quad(renderer::Quad { bounds: area, border: Border { radius: theme::radius_sm().into(), ..Border::default() }, ..renderer::Quad::default() }, theme::hover());
        }
        let brush = &mut Brush { renderer, clip, px: self.scale };
        for (i, line) in state.lines.iter().enumerate() {
            if let Some(cross) = state.cross {
                let (alpha, x) = self.crossed(cross, state.now, line, cross.at, true);
                let y = bounds.y + line.top + LINE_PAD_Y + state.offset - cross.at;
                let focus = f32::from(u8::from(cross.active == Some(i)));
                let pose = Pose { x, y, scale: 1.0, apart: false, alpha, focus, blur: self.blur_of(i, cross.active), glow: 1.0 };
                self.draw_line(brush, state, i, cross.active, pose, bounds);
            }
            if let Some(mut pose) = self.pose(state, i, bounds) {
                if let Some(cross) = state.cross {
                    (pose.alpha, pose.x) = self.crossed(cross, state.now, line, state.at, false);
                }
                self.draw_line(brush, state, i, self.active, pose, bounds);
            }
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &iced::Renderer) -> mouse::Interaction {
        match self.under(tree.state.downcast_ref::<State>(), layout.bounds(), cursor) {
            Some(_) => mouse::Interaction::Pointer,
            None => mouse::Interaction::default(),
        }
    }
}

impl<'a, Message: Clone + 'a> From<Lines<'a, Message>> for Element<'a, Message> {
    fn from(lines: Lines<'a, Message>) -> Self {
        Element::new(lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GEOM: LyricsGeom = LyricsGeom { size: 20.0, text_width: 280.0, viewport: 600.0 };

    fn song(by_word: bool) -> Lyrics {
        let line = |i: u32| {
            let t = 1000 + i * 4000;
            let words = [(0, 0), (5, 500), (9, 900), (15, 2000)].map(|(at, ms)| Word { at, t: t + ms, end: None });
            Line { t: Some(t), text: "Hold the light tonight".into(), words: if by_word { words.to_vec() } else { Vec::new() } }
        };
        Lyrics { lines: (0..20).map(line).collect(), source: String::new() }
    }

    fn lines(lyrics: &Lyrics, motion: LyricsMotion) -> Lines<'_, u32> {
        Lines {
            lyrics,
            geom: GEOM,
            scrolls: true,
            motion,
            align: LyricsAlign::Left,
            active: Some(4),
            at: Some(400.0),
            leaving: false,
            placed: None,
            clock: Playhead { ms: 17_000, at: Instant::now(), playing: true, end: 90_000 },
            blur: true,
            rich: true,
            moving: true,
            scale: 1.0,
            on_seek: |ms| ms,
            on_next: 0,
        }
    }

    fn state(lines: &Lines<'_, u32>) -> State {
        let mut state = State::new();
        lines.lay_out(&mut state);
        state
    }

    /// Frames at 60 Hz until nothing moves: how many, with `look` at each.
    fn run(lines: &Lines<'_, u32>, state: &mut State, start: Instant, mut look: impl FnMut(&State)) -> u32 {
        for n in 1..600 {
            let moving = lines.advance(state, start + Duration::from_secs_f32(n as f32 / 60.0), lines.at.unwrap_or(0.0));
            look(state);
            if !moving {
                return n;
            }
        }
        panic!("it never comes to rest");
    }

    /// The song has moved on to line `to`, whose middle is at `at`.
    fn go(lines: &mut Lines<'_, u32>, to: usize, at: f32) {
        (lines.active, lines.at) = (Some(to), Some(at));
    }

    #[test]
    fn a_word_lasts_until_the_next_or_its_own_end() {
        let word = |at, t, end| Word { at, t, end };
        let line = Line { t: Some(1000), text: "Oh no, tonight".into(), words: vec![word(0, 1000, Some(1200)), word(3, 1500, None), word(7, 2000, None)] };
        assert_eq!(times(&line, 9000), [(0, 1000.0, 1200.0), (3, 1500.0, 2000.0), (7, 2000.0, 2830.0)]);
        assert_eq!(times(&line, 2400)[2].2, 2400.0, "over when the next line starts");
    }

    #[test]
    fn words_know_their_place_in_a_wrapped_line() {
        let text = "Hold the light a little longer than the morning wants to";
        let words: Vec<_> = std::iter::once(0).chain(text.match_indices(' ').map(|(i, _)| i + 1)).enumerate().map(|(n, at)| (at, n as f32 * 100.0, n as f32 * 100.0 + 100.0)).collect();
        let p = Paragraph::with_text(paragraph(text, 20.0, 240.0, LyricsAlign::Left));
        let rows = rows(&p, &words);
        assert!(rows.len() > 1);
        assert_eq!(rows.iter().flat_map(|r| &r.words).map(|p| p.word).collect::<Vec<_>>(), (0..words.len()).collect::<Vec<_>>());
        for row in &rows {
            assert!(row.words.windows(2).all(|w| w[0].right < w[1].left), "a gap between words: {row:?}");
            assert!(row.left >= 0.0 && row.right <= 240.0 && row.baseline > row.top && row.baseline < row.top + row.height);
        }
        // A word too long for a row takes its time over both of its rows.
        let p = Paragraph::with_text(paragraph("Llanfairpwllgwyngyllgogerychwyrn", 20.0, 240.0, LyricsAlign::Left));
        let split = super::rows(&p, &[(0, 1000.0, 2000.0)]);
        let pieces: Vec<Piece> = split.iter().flat_map(|r| r.words.clone()).collect();
        assert!(pieces.len() == 2 && pieces[0].from == 1000.0 && pieces[0].to == pieces[1].from && (pieces[1].to - 2000.0).abs() < 0.1, "{pieces:?}");
    }

    #[test]
    fn the_light_crosses_a_word_from_dark_to_lit() {
        assert!(edge(60.0, 0.0, 18.0).is_empty(), "nothing lit as it starts");
        assert_eq!(edge(60.0, 1.0, 18.0), [(0.0, 60.0, 1.0)], "all of it at the end");
        let half = edge(60.0, 0.5, 18.0);
        assert!(half.windows(2).all(|w| w[0].1 == w[1].0 && w[0].2 > w[1].2), "no gaps, fainter ahead: {half:?}");
        assert!(half[0].0 == 0.0 && half[0].2 == 1.0 && half.last().unwrap().1 < 60.0);
    }

    #[test]
    fn the_glow_fades_from_word_to_word() {
        let word = |n: usize, left, right| Piece { word: n, left, right, rtl: false, from: 0.0, to: 0.0 };
        let words = [word(0, 0.0, 30.0), word(1, 36.0, 60.0), word(2, 66.0, 90.0), word(3, 96.0, 120.0)];
        // Two sung a while ago, one being sung, one not yet.
        let strength = [1.0, 1.0, 2.5, 0.0];
        let strips = glows(&words, 8.0, |p| strength[p.word]);
        assert_eq!((strips[0], strips.last().unwrap().1), ((-8.0, 60.0, 1.0), 128.0), "the first two in one go");
        assert!(strips.windows(2).all(|w| (w[0].1 - w[1].0).abs() < 0.001), "side by side: {strips:?}");
        let sung = strips.iter().position(|s| s.2 == 2.5).unwrap();
        assert_eq!((strips[sung].0, strips[sung].1), (66.0, 90.0));
        assert!(strips[..=sung].windows(2).all(|w| w[0].2 < w[1].2) && strips[sung..].windows(2).all(|w| w[0].2 > w[1].2), "{strips:?}");
        assert!(glows(&[], 8.0, |_| 1.0).is_empty());
    }

    #[test]
    fn a_row_holds_still_while_it_grows() {
        // As the renderer places it: the top cut down, the baseline rounded.
        let pixel = |top: f32, baseline: f32, scale: f32| top.trunc() + (baseline * scale).round();
        for px in [1.0, 1.25, 1.5, 2.0] {
            for (top, baseline) in [(100.0, 19.0), (333.4, 45.0), (512.7, 71.3)] {
                let (top, baseline) = (top * px, baseline * px);
                for n in 0..=100 {
                    let scale = 1.0 + SWELL * n as f32 / 100.0;
                    let drawn = pixel(level(top, baseline, scale, false), baseline, scale);
                    assert_eq!(drawn, pixel(top, baseline, 1.0), "at {px}, {top} + {baseline}, {scale}");
                }
            }
        }
    }

    #[test]
    fn the_next_line_pulses_and_the_last_one_lets_go() {
        let song = song(false);
        let mut lines = lines(&song, LyricsMotion::Pulse);
        let mut state = state(&lines);
        let start = Instant::now();
        assert_eq!(run(&lines, &mut state, start, |_| {}), 1, "in place at once, and no pulse as it opens");
        assert_eq!(state.lines[4].swell.value, SUNG);
        go(&mut lines, 5, 440.0);
        let (mut peak, mut at) = (0.0f32, 0);
        let mut n = 0;
        run(&lines, &mut state, start, |state| {
            n += 1;
            if state.lines[5].swell.value > peak {
                (peak, at) = (state.lines[5].swell.value, n);
            }
        });
        assert!((0.93..=1.02).contains(&peak), "{peak}");
        assert!((8..24).contains(&at), "largest about when it's sung: frame {at}");
        assert_eq!((state.lines[5].swell.value, state.lines[4].swell.value), (SUNG, 0.0));
        assert_eq!((state.lines[5].focus.value, state.lines[4].focus.value), (1.0, 0.0));
    }

    #[test]
    fn a_view_that_is_leaving_stays_where_it_is() {
        let song = song(false);
        for motion in LyricsMotion::ALL {
            let mut lines = lines(&song, motion);
            let mut state = state(&lines);
            run(&lines, &mut state, Instant::now(), |_| {});
            // The full-screen view opens over it: its lines are elsewhere, and its list goes there.
            (lines.leaving, lines.placed) = (true, Some(Instant::now()));
            go(&mut lines, 4, 900.0);
            run(&lines, &mut state, Instant::now(), |state| {
                assert!(state.lines.iter().all(|line| line.place.value == 400.0), "{motion:?} moved");
                assert_eq!(state.offset, 900.0);
            });
            // Back on its own.
            (lines.leaving, lines.placed) = (false, Some(Instant::now()));
            run(&lines, &mut state, Instant::now(), |_| {});
            assert!(state.lines.iter().all(|line| line.place.value == 900.0));
        }
    }

    #[test]
    fn a_line_lit_word_by_word_comes_forward_without_a_pulse() {
        let song = song(true);
        let mut lines = lines(&song, LyricsMotion::Pulse);
        let mut state = state(&lines);
        let start = Instant::now();
        run(&lines, &mut state, start, |_| {});
        go(&mut lines, 5, 440.0);
        run(&lines, &mut state, start, |state| assert!(state.lines[5].swell.value < SUNG * 1.05));
        assert_eq!(state.lines[5].swell.value, SUNG);
    }

    #[test]
    fn a_line_is_gone_before_the_end_of_the_list_cuts_it() {
        let lyrics = song(false);
        let mut lines = lines(&lyrics, LyricsMotion::Glide);
        let all = Rectangle { x: 0.0, y: -900.0, width: 280.0, height: 3000.0 };
        let seen = Rectangle { x: 0.0, y: 100.0, width: 280.0, height: 400.0 };
        let shown = |lines: &Lines<'_, u32>, y: f32, half: f32| lines.clear_of_ends(y, half, all, seen);
        // One row is 26 px high here, and its letters 12 px less.
        for (y, share) in [(300.0, 1.0), (140.0, 1.0), (460.0, 1.0), (113.0, 0.35), (487.0, 0.35), (106.0, 0.0), (494.0, 0.0), (0.0, 0.0)] {
            assert!((shown(&lines, y, 13.0) - share).abs() < 0.01, "{y}: {}", shown(&lines, y, 13.0));
        }
        // More rows than fit: it shows in the middle all the same.
        assert!(shown(&lines, 300.0, 260.0) > 0.99);
        // One that doesn't scroll goes by its own box.
        lines.scrolls = false;
        assert_eq!(shown(&lines, 113.0, 13.0), 1.0);
        assert_eq!(shown(&lines, -900.0, 13.0), 0.0);
    }

    #[test]
    fn lines_glide_one_behind_the_other() {
        let song = song(false);
        for motion in [LyricsMotion::Glide, LyricsMotion::Pulse] {
            let mut lines = lines(&song, motion);
            let mut state = state(&lines);
            let start = Instant::now();
            run(&lines, &mut state, start, |_| {});
            go(&mut lines, 5, 440.0);
            run(&lines, &mut state, start, |state| {
                let place = |i: usize| state.lines[i].place.value;
                assert!(place(5) >= place(6) && place(6) >= place(8), "further ones later");
                assert_eq!(place(3), place(5), "but none for the one being sung to run into");
                assert!((400.0..=440.0).contains(&place(5)), "and none too far: {}", place(5));
            });
            assert!(state.lines.iter().all(|l| l.place.value == 440.0));
        }
    }

    #[test]
    fn lines_hop_a_little_too_far() {
        let song = song(false);
        for (from, to) in [(400.0, 440.0), (440.0, 400.0), (400.0, 520.0)] {
            let mut lines = lines(&song, LyricsMotion::Bounce);
            lines.at = Some(from);
            let mut state = state(&lines);
            let start = Instant::now();
            run(&lines, &mut state, start, |_| {});
            go(&mut lines, 5, to);
            let mut over = 0.0f32;
            let mut top_led = 0;
            run(&lines, &mut state, start, |state| {
                let gone = |i: usize| (state.lines[i].place.value - from) / (to - from);
                over = over.max((gone(5) - 1.0) * (to - from).abs());
                top_led += i32::from(gone(4) > gone(7) + 0.02) - i32::from(gone(7) > gone(4) + 0.02);
            });
            assert!((3.0..=10.0).contains(&over), "{from} to {to}: {over}");
            assert_eq!(top_led > 0, to > from, "the one in front goes first");
            assert!(state.lines.iter().all(|l| l.place.value == to));
        }
    }

    #[test]
    fn a_far_jump_shows_only_its_end() {
        let song = song(false);
        for motion in [LyricsMotion::Pulse, LyricsMotion::Glide, LyricsMotion::Bounce] {
            let mut lines = lines(&song, motion);
            let mut state = state(&lines);
            let start = Instant::now();
            run(&lines, &mut state, start, |_| {});
            go(&mut lines, 18, 4000.0);
            run(&lines, &mut state, start, |state| assert!(state.lines.iter().all(|l| l.place.value >= 4000.0 - GEOM.viewport)));
            assert!(state.lines.iter().all(|l| l.place.value == 4000.0));
        }
    }

    #[test]
    fn lines_change_places_without_moving_up() {
        let song = song(false);
        for motion in [LyricsMotion::Fade, LyricsMotion::Slide] {
        let mut lines = lines(&song, motion);
        let mut state = state(&lines);
        let start = Instant::now();
        run(&lines, &mut state, start, |_| {});
        go(&mut lines, 5, 440.0);
        let frames = run(&lines, &mut state, start, |state| {
            assert!(state.lines.iter().all(|l| l.place.value == 440.0 && l.swell.value == 0.0));
            let Some(cross) = state.cross else { return };
            assert!(cross.at == 400.0 && cross.active == Some(4));
            for line in &state.lines {
                let (old, left) = lines.crossed(cross, state.now, line, 400.0, true);
                let (new, right) = lines.crossed(cross, state.now, line, 440.0, false);
                assert!(old.min(new) < 0.1, "never both at once: {old} and {new}");
                assert!(if motion == LyricsMotion::Fade { left == 0.0 && right == 0.0 } else { left <= 0.0 && right >= 0.0 });
            }
        });
        assert!((frames as f32 / 60.0 - CROSS - RIPPLE).abs() < 0.05, "{frames}");
        assert!(state.cross.is_none());
        }
    }

    #[test]
    fn a_line_grows_and_the_far_ones_are_small() {
        let song = song(false);
        let bounds = Rectangle { x: 0.0, y: 0.0, width: 304.0, height: 2000.0 };
        let sizes = |motion: LyricsMotion| {
            let mut lines = lines(&song, motion);
            let mut state = state(&lines);
            let start = Instant::now();
            run(&lines, &mut state, start, |_| {});
            go(&mut lines, 5, 440.0);
            assert!(run(&lines, &mut state, start, |_| {}) < 120, "and then it rests");
            [5, 4, 6, 15].map(|i| lines.pose(&state, i, bounds).map(|p| (p.scale, p.alpha)).unwrap())
        };
        let grown = sizes(LyricsMotion::Grow);
        assert_eq!(grown, [(1.0 + GROWN, 1.0), (1.0, 1.0), (1.0, 1.0), (1.0, 1.0)]);
        let deep = sizes(LyricsMotion::Depth);
        assert_eq!((deep[0], deep[1]), ((1.0, 1.0), deep[2]), "the same above and below");
        assert!(deep[1].0 < 1.0 && deep[3].0 < deep[1].0 && deep[3].1 > 0.25, "{deep:?}");
    }

    #[test]
    fn without_motion_everything_is_in_place_at_once() {
        let song = song(false);
        for motion in LyricsMotion::ALL {
            let mut lines = lines(&song, motion);
            lines.moving = false;
            let mut state = state(&lines);
            let start = Instant::now();
            assert!(!lines.advance(&mut state, start, 400.0));
            go(&mut lines, 5, 440.0);
            assert!(!lines.advance(&mut state, start, 440.0), "no frames asked for");
            assert!(state.cross.is_none());
            assert!(state.lines.iter().all(|l| l.place.value == 440.0));
            assert_eq!((state.lines[5].focus.value, state.lines[4].focus.value, state.lines[5].slot.value), (1.0, 0.0, 0.0));
        }
    }

    #[test]
    fn scrolled_by_hand_the_lines_follow_the_hand() {
        let song = song(false);
        for motion in [LyricsMotion::Pulse, LyricsMotion::Bounce, LyricsMotion::Fade] {
            let mut lines = lines(&song, motion);
            let mut state = state(&lines);
            let start = Instant::now();
            run(&lines, &mut state, start, |_| {});
            lines.at = None;
            for (n, offset) in [410.0, 430.0, 500.0].into_iter().enumerate() {
                assert!(!lines.advance(&mut state, start + Duration::from_millis(16 * n as u64), offset));
                assert!(state.lines.iter().all(|l| l.place.value == offset));
            }
            // Let go: back to the line being sung, from where the hand left it.
            lines.at = Some(400.0);
            lines.advance(&mut state, start + Duration::from_millis(100), 400.0);
            assert!(motion == LyricsMotion::Fade || state.lines[4].place.value > 480.0);
            run(&lines, &mut state, start + Duration::from_millis(100), |_| {});
            assert!(state.lines.iter().all(|l| l.place.value == 400.0));
        }
    }

    #[test]
    fn a_stage_has_one_line_and_the_next_below_it() {
        let song = song(false);
        for viewport in [260.0, 400.0, 600.0] {
            let mut lines = lines(&song, LyricsMotion::Stage);
            lines.geom.viewport = viewport;
            let bounds = Rectangle { x: 0.0, y: 50.0, width: 304.0, height: viewport };
            let mut state = state(&lines);
            let start = Instant::now();
            run(&lines, &mut state, start, |_| {});
            let areas = |state: &State| (0..20).filter_map(|i| lines.area(state, i, bounds).map(|a| (i, a))).collect::<Vec<_>>();
            let shown = areas(&state);
            assert_eq!(shown.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [4, 5]);
            let (now, next) = (shown[0].1, shown[1].1);
            assert!(now.y >= bounds.y && now.y + now.height <= next.y + LINE_PAD_Y * 2.0 && next.y + next.height <= bounds.y + bounds.height + 1.0, "{viewport}: {shown:?}");
            assert!(next.height < now.height * 0.75, "the next one is small");
        }
        // The next one comes up as the last one leaves.
        let mut lines = lines(&song, LyricsMotion::Stage);
        let bounds = Rectangle { x: 0.0, y: 0.0, width: 304.0, height: 600.0 };
        let mut state = state(&lines);
        let start = Instant::now();
        run(&lines, &mut state, start, |_| {});
        go(&mut lines, 5, 440.0);
        let mut last = f32::INFINITY;
        run(&lines, &mut state, start, |state| {
            let pose = lines.pose(state, 5, bounds).unwrap();
            assert!(pose.y < last + 1.0);
            last = pose.y;
        });
        assert!(lines.pose(&state, 4, bounds).is_none());
    }

    #[test]
    fn frames_are_asked_for_only_while_words_are_sung() {
        let song = song(true);
        let mut lines = lines(&song, LyricsMotion::Pulse);
        let mut state = state(&lines);
        let start = lines.clock.at;
        run(&lines, &mut state, start, |_| {});
        let mut due = |lines: &Lines<'_, u32>, ms: u32| {
            state.now = start + Duration::from_millis(ms as u64);
            (lines.light_due(&state), lines.next_due(state.now))
        };
        // Line 4 starts at 17 s; its last word, from 19 s, is lit within a second.
        assert_eq!(due(&lines, 100), (Some(LIGHT_FRAME), Some(3650.0)));
        assert_eq!(due(&lines, 3600), (None, Some(150.0)));
        // Without motion, only when the next word lights up.
        lines.moving = false;
        assert_eq!(due(&lines, 100).0, Some(400.0));
        assert_eq!(due(&lines, 2100).0, None);
        // The song ends before the next line would start.
        lines.clock.end = 20_000;
        assert_eq!(due(&lines, 2500).1, None);
        // Line by line, nothing but the next line's start.
        let song = self::song(false);
        let lines = self::lines(&song, LyricsMotion::Pulse);
        let state = self::state(&lines);
        assert_eq!(lines.light_due(&state), None);
    }

    #[test]
    fn a_click_finds_the_line_drawn_there() {
        let mut song = song(false);
        song.lines[3].text = "A line that is long enough to wrap onto the row below it".into();
        song.lines[6].t = None;
        let lines = lines(&song, LyricsMotion::Pulse);
        let mut state = state(&lines);
        run(&lines, &mut state, Instant::now(), |_| {});
        let bounds = Rectangle { x: 10.0, y: 40.0, width: 320.0, height: 2000.0 };
        assert!(state.lines[3].height > state.lines[2].height * 1.6);
        for i in 0..song.lines.len() {
            let line = &state.lines[i];
            for y in [line.top + 1.0, line.top + line.height - 1.0] {
                let cursor = mouse::Cursor::Available(Point::new(60.0, bounds.y + y));
                assert_eq!(lines.under(&state, bounds, cursor), (i != 6).then_some(i), "line {i}");
            }
        }
        let above = mouse::Cursor::Available(Point::new(60.0, bounds.y + 5.0));
        assert_eq!(lines.under(&state, bounds, above), None);
    }

    #[test]
    fn long_lines_wrap_taller() {
        let short = height("Hold the light", 20.0, 260.0);
        let long = height("Hold the light a little longer than the morning wants to give it back to us", 20.0, 260.0);
        assert!(short >= 20.0 * LINE_HEIGHT - 0.5, "{short}");
        assert!(long > short * 1.8, "{long} vs {short}");
    }
}
