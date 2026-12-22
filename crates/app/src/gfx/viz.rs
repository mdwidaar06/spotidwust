//! The visualisers: the spectrum and the oscilloscope of the Now Playing
//! views, the one over the player bar, and their pictures in Settings. Each
//! is one quad, drawn by a program for its style alone (the texts in `viz/`
//! say how they look); the one behind the player bar is drawn by the same text
//! inside the glass (`glass.rs`).
//!
//! Here the music is laid out for the shader, once for each picture and
//! without allocating: which heights the bars or the curve's points have,
//! how much room they get, the colours of the moment. That is done as the
//! renderer prepares the picture, from what [`live`] has heard by then.
use super::programs::Programs;
use crate::app::Message;
use crate::live;
use crate::prefs::{Reaction, VisualiserStyle, VizStyle};
use crate::ui::theme;
use iced::advanced::graphics::Viewport;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{Tree, Widget};
use iced::advanced::mouse;
use iced::wgpu;
use iced::widget::shader::{self, Primitive};
use iced::{Color, Element, Length, Rectangle, Size};
use spotidwid_core::listen::{BANDS, SCOPE};
use spotidwid_core::meters::Meters;
use std::cell::Cell;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

/// What the shader can draw, by the number it knows each by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Liquid = 0,
    Bars = 1,
    Line = 2,
    Flat = 3,
    Blocks = 4,
    Ribbon = 5,
    Mirror = 6,
    Beams = 7,
    Steps = 8,
    Needles = 9,
    Radial = 10,
    Scope = 11,
    /// Any of them, blurred: only `Show::drawn` says it.
    Soft = 12,
}

impl From<VisualiserStyle> for Kind {
    fn from(style: VisualiserStyle) -> Self {
        match style {
            VisualiserStyle::Liquid => Kind::Liquid,
            VisualiserStyle::Bars => Kind::Bars,
            VisualiserStyle::Spectrum => Kind::Line,
            VisualiserStyle::Flat => Kind::Flat,
            VisualiserStyle::Blocks => Kind::Blocks,
            VisualiserStyle::Ribbon => Kind::Ribbon,
        }
    }
}

impl From<VizStyle> for Kind {
    fn from(style: VizStyle) -> Self {
        match style {
            VizStyle::Bars => Kind::Bars,
            VizStyle::Mirror => Kind::Mirror,
            VizStyle::Glow => Kind::Beams,
            VizStyle::Dots => Kind::Blocks,
            VizStyle::Wave => Kind::Liquid,
            VizStyle::Radial => Kind::Radial,
            VizStyle::Flat => Kind::Flat,
            VizStyle::Steps => Kind::Steps,
            VizStyle::Needles => Kind::Needles,
        }
    }
}

impl Kind {
    /// Its shapes grow from a line through the middle, not from the floor.
    fn centred(self) -> bool {
        matches!(self, Kind::Needles | Kind::Scope | Kind::Radial)
    }

    /// One curve through the heights rather than a bar for each.
    fn curve(self) -> bool {
        matches!(self, Kind::Liquid | Kind::Line | Kind::Ribbon)
    }

    /// The shader's text that says how it looks.
    fn text(self) -> &'static str {
        match self {
            Kind::Liquid => include_str!("viz/liquid.wgsl"),
            Kind::Bars | Kind::Mirror => include_str!("viz/bars.wgsl"),
            Kind::Line => include_str!("viz/line.wgsl"),
            Kind::Flat => include_str!("viz/flat.wgsl"),
            Kind::Blocks => include_str!("viz/blocks.wgsl"),
            Kind::Ribbon => include_str!("viz/ribbon.wgsl"),
            Kind::Beams => include_str!("viz/beams.wgsl"),
            Kind::Steps => include_str!("viz/steps.wgsl"),
            Kind::Needles => include_str!("viz/needles.wgsl"),
            Kind::Radial => include_str!("viz/radial.wgsl"),
            Kind::Scope => include_str!("viz/scope.wgsl"),
            Kind::Soft => include_str!("viz/soft.wgsl"),
        }
    }
}

/// The text of a program that draws a visualiser of this kind, or none: what
/// all have in common, then the one style. A program that knew them all took
/// DirectX many seconds to make, at every start.
pub fn shapes(kind: Option<Kind>, rest: &str) -> String {
    let style = kind.map_or("fn vz_style(at: VzAt) -> vec4<f32> { return vec4<f32>(0.0); }\n", Kind::text);
    [include_str!("viz/shared.wgsl"), style, rest].concat()
}

/// How the visualisers take the music, as chosen in Settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    pub reaction: Reaction,
    /// Tips and glow light up with the beat.
    pub beat: bool,
    /// The colours drift along with the music.
    pub colours: bool,
}

thread_local! {
    static OPTIONS: Cell<Options> = const { Cell::new(Options { reaction: Reaction::Normal, beat: true, colours: true }) };
}

/// The app sets them as its settings change.
pub fn set_options(options: Options) {
    OPTIONS.with(|o| o.set(options));
}

fn options() -> Options {
    OPTIONS.with(Cell::get)
}

/// Where a visualiser is shown: it decides how much room the shapes get.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// The strip under the big cover in the side panel.
    Strip,
    /// The full-screen view: it has the space, and fades out at its sides.
    Full,
    /// A small picture of a spectrum style in Settings.
    Tile,
    /// Over the player bar, see-through, inside its rounded corners.
    Front { radius: f32, strength: f32 },
    /// A small picture of one of the bar's styles in Settings.
    BarTile,
    /// Under the player bar's glass, or along the bottom of the window:
    /// `reach` is how high full level stands. `soft`: blurred, like light
    /// behind frosted glass.
    Behind { reach: f32, strength: f32, soft: bool },
}

/// What the shader is given: `Viz` in `viz/shared.wgsl`, where each field is explained.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Block {
    stage: [f32; 4],
    lit: [f32; 4],
    shape: [f32; 4],
    music: [f32; 4],
    low: [f32; 4],
    mid: [f32; 4],
    high: [f32; 4],
    opts: [f32; 4],
    more: [f32; 4],
    data: [[f32; 4]; 80],
}

impl Block {
    /// One that draws nothing.
    pub fn none() -> Self {
        bytemuck::Zeroable::zeroed()
    }

    /// Whether anything of it is lit.
    pub fn shows(&self) -> bool {
        self.shape[2] > 0.0
    }

    fn set(&mut self, layer: usize, i: usize, v: f32) {
        let j = layer * 64 + i;
        self.data[j / 4][j % 4] = v;
    }

    fn get(&self, layer: usize, i: usize) -> f32 {
        let j = layer * 64 + i;
        self.data[j / 4][j % 4]
    }

    /// Fills the last layer with the first one's `n` heights without their
    /// small waves.
    fn calm(&mut self, n: usize) {
        let points = n.min(64);
        let mut row: [f32; 64] = std::array::from_fn(|i| {
            // As many as there are, or the mean of a few.
            let (from, to) = (i * n / points, (i + 1) * n / points);
            if i < points { (from..to).map(|k| self.get(0, k)).sum::<f32>() / (to - from) as f32 } else { 0.0 }
        });
        soften(&mut row[..points]);
        soften(&mut row[..points]);
        for (i, v) in row[..points].iter().enumerate() {
            self.set(4, i, *v);
        }
    }
}

/// Takes the smallest waves out of `row`: each value with the two on either side of it.
fn soften(row: &mut [f32]) {
    let end = row.len() - 1;
    let (mut before, mut far) = (row[0], row[0]);
    for i in 0..=end {
        let here = row[i];
        row[i] = here * 0.375 + (before + row[(i + 1).min(end)]) / 4.0 + (far + row[(i + 2).min(end)]) / 16.0;
        (far, before) = (before, here);
    }
}

/// What a visualiser shows of the music.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Show {
    pub kind: Kind,
    pub place: Place,
    /// The colour it's drawn in; the theme's other colours follow it along the ramp.
    pub ramp: [Color; 3],
    /// The bass in the middle and the treble at both ends, rather than from left to right.
    pub bass_middle: bool,
    /// A moment of some song that stands still, for the pictures in Settings.
    pub still: bool,
}

/// The music a picture is made from.
struct Music<'a> {
    levels: &'a [f32; BANDS],
    peaks: &'a [f32; BANDS],
    trail: &'a [[f32; BANDS]; 2],
    calm: &'a [f32; BANDS],
    scope: &'a [f32; SCOPE],
    beat: f32,
    bass: f32,
    level: f32,
    tide: f32,
    tilt: f32,
    flow: f32,
}

impl Show {
    /// What draws it: blurred, all styles are drawn by one program.
    pub fn drawn(&self) -> Kind {
        if matches!(self.place, Place::Behind { soft: true, .. }) { Kind::Soft } else { self.kind }
    }

    /// The shader's block for this visualiser in the box `stage` (logical px
    /// in the window), at `px` pixels a px.
    pub fn block(&self, stage: Rectangle, px: f32) -> Block {
        if self.still {
            let sample = live::sample_spectrum();
            // Peaks a little above, so their caps show in the picture.
            let peaks = sample.map(|v| (v * 1.12 + 0.05).min(1.0));
            let scope: [f32; SCOPE] = std::array::from_fn(|i| {
                let x = i as f32 / SCOPE as f32 * TAU;
                0.55 * (x * 3.0).sin() + 0.3 * (x * 7.0 + 1.0).sin() + 0.12 * (x * 17.0).sin()
            });
            let music = Music { levels: &sample, peaks: &peaks, trail: &[sample; 2], scope: &scope, beat: 0.0, bass: 0.3, level: 0.4, tide: 0.4, calm: &sample, tilt: 0.0, flow: 0.0 };
            // A picture of a style shows the style, not the settings beside it.
            self.laid_out(&music, Options { reaction: Reaction::Normal, beat: false, colours: false }, stage, px)
        } else {
            live::meters(|m| self.laid_out(&Music::of(m), options(), stage, px))
        }
    }

    fn laid_out(&self, music: &Music, options: Options, stage: Rectangle, px: f32) -> Block {
        let mut block = Block::none();
        let mut lay = Lay::of(self.kind, self.place, stage);
        let soft = self.drawn() == Kind::Soft;
        if soft {
            // All of it rises and sinks with how loud it is: it breathes.
            lay.lift = lay.reach * (0.08 + 0.32 * music.tide.clamp(0.0, 1.0));
            lay.more = [if self.kind == Kind::Ribbon { 2.0 } else if self.kind.curve() { 0.0 } else { 1.0 }, 0.0, 0.0, 0.0];
        } else if self.kind == Kind::Liquid && lay.span == Span::Bar {
            // Along the bar the liquid stands a little higher the louder it
            // is, so it's a body of liquid and not a line on the floor.
            lay.lift += lay.reach * 0.2 * music.level.clamp(0.0, 1.0);
            lay.reach *= 0.85;
        }
        let stage = lay.stage;
        if stage.width < 4.0 || stage.height < 4.0 || lay.strength < 0.004 {
            return block;
        }
        let (kind, n) = (self.kind, lay.count);
        let mut most = 0.0f32;
        if kind == Kind::Scope {
            // The wave without its finest trembling, between two fixed ends, like a string.
            let mut wave = *music.scope;
            soften(&mut wave);
            for i in 0..n {
                let at = i as f32 / (n - 1) as f32;
                let ends = (at * 12.0).min((1.0 - at) * 12.0).clamp(0.0, 1.0);
                let v = wave_at(&wave, at) * ends * options.reaction.gain();
                block.set(0, i, v.clamp(-1.0, 1.0));
            }
        } else {
            for i in 0..n {
                // A curve's points lie from end to end, bars in the middle of their slots.
                let (from, to) = if kind.curve() { ((i as f32 - 0.5) / (n - 1) as f32, (i as f32 + 0.5) / (n - 1) as f32) } else { (i as f32 / n as f32, (i + 1) as f32 / n as f32) };
                let pick = |bands: &[f32; BANDS]| lay.span.pick(bands, from, to, self.bass_middle);
                let (now, after, later) = (pick(music.levels), pick(&music.trail[0]), pick(&music.trail[1]));
                let shown = if soft { options.reaction.swells(pick(music.calm), later) } else { options.reaction.shown(now, after, later) };
                block.set(0, i, shown);
                if kind == Kind::Liquid {
                    block.set(1, i, after.max(shown * 0.6));
                    block.set(2, i, later.max(shown * 0.6));
                    most = most.max(shown).max(after * 1.1).max(later * 1.22);
                } else {
                    // The peak is never under the bar that's shown. Round bars along the
                    // player bar go without: lines over its text would only be in the way.
                    let peak = if kind == Kind::Bars && lay.span == Span::Bar { shown } else { pick(music.peaks).max(shown) };
                    block.set(1, i, peak);
                    most = most.max(shown);
                }
            }
        }
        if soft || kind.curve() || matches!(kind, Kind::Steps | Kind::Scope) {
            block.calm(n);
        }
        // Blurred it fills the window: that must never flash.
        let beat = if options.beat && !soft { (music.beat * options.reaction.light()).clamp(0.0, 1.0) } else { 0.0 };
        let [low, mid, high] = colours(self.ramp, if options.colours { Some((music.tilt, music.flow)) } else { None });
        let rgb = |c: Color, a: f32| [c.r, c.g, c.b, a];
        block.stage = [stage.x, stage.y, stage.width, stage.height];
        // What rises from the floor shows nothing above its highest point and its glow.
        let top = if kind.centred() || kind == Kind::Mirror {
            stage.y
        } else {
            let highest = lay.lift + if kind == Kind::Ribbon { 1.0 } else { most.min(1.0) } * lay.reach;
            let glow = if soft { lay.reach } else { lay.reach * 0.4 + 28.0 };
            (stage.y + stage.height - highest - glow).max(stage.y)
        };
        block.lit = [stage.x, top, stage.x + stage.width, stage.y + stage.height];
        block.shape = [self.drawn() as u8 as f32, n as f32, lay.strength, px];
        block.music = [beat, music.bass, music.level, music.flow];
        (block.low, block.mid, block.high) = (rgb(low, lay.ink), rgb(mid, lay.glow), rgb(high, if self.bass_middle && lay.span != Span::Whole { 1.0 } else { 0.0 }));
        block.opts = [lay.fade, lay.taper, lay.reach, lay.lift];
        block.more = lay.more;
        block
    }
}

impl<'a> Music<'a> {
    fn of(m: &'a Meters) -> Self {
        Self { levels: &m.levels, peaks: &m.peaks, trail: &m.trail, scope: &m.scope, beat: m.beat, bass: m.bass, level: m.level, tide: m.tide, calm: &m.calm, tilt: m.tilt, flow: m.flow }
    }
}

impl Reaction {
    /// What is shown of a height that is `now`, was `after` a moment ago and
    /// `later` a moment before that. Calm follows a little behind, so
    /// nothing twitches; Lively leans into every rise.
    fn shown(self, now: f32, after: f32, later: f32) -> f32 {
        match self {
            Reaction::Calm => (0.5 * after + 0.5 * later) * 0.92,
            Reaction::Normal => now,
            Reaction::Lively => (now + (now - later).max(0.0) * 0.45).min(1.0),
        }
    }

    /// The same for the blurred light behind the app, which only ever swells
    /// and ebbs. Lively is a little quicker. A swell never gets as high as the
    /// beats it follows, so it stands higher here.
    fn swells(self, calm: f32, later: f32) -> f32 {
        let swell = match self {
            Reaction::Calm => calm * 0.85,
            Reaction::Normal => calm,
            Reaction::Lively => (calm + later) / 2.0,
        };
        (swell * 1.4).min(1.0)
    }

    /// How strong the light of a beat is.
    fn light(self) -> f32 {
        match self {
            Reaction::Calm => 0.55,
            Reaction::Normal => 0.85,
            Reaction::Lively => 1.0,
        }
    }

    /// How far the oscilloscope's wave swings.
    fn gain(self) -> f32 {
        match self {
            Reaction::Calm => 0.7,
            Reaction::Normal => 0.9,
            Reaction::Lively => 1.0,
        }
    }
}

/// Which part of the spectrum runs across the stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Span {
    /// All of it, from the lowest pitch to the highest.
    Whole,
    /// As along the player bar: the pitches that carry most music, either
    /// from the left or mirrored round the bass in the middle.
    Bar,
}

impl Span {
    /// The height between `from` and `to` (0..1 across the stage).
    fn pick(self, bands: &[f32; BANDS], from: f32, to: f32, bass_middle: bool) -> f32 {
        match self {
            Span::Whole => between(bands, from, to),
            Span::Bar => {
                // The mean of three places in it, so a wide slot doesn't miss what's between.
                let at = |x: f32| if bass_middle { surface_at(bands, x) } else { analyser_at(bands, x) };
                (at(from * 0.75 + to * 0.25) + at((from + to) / 2.0) + at(from * 0.25 + to * 0.75)) / 3.0
            }
        }
    }
}

/// How a visualiser is laid out in its box.
struct Lay {
    stage: Rectangle,
    /// How many bars, or points of a curve.
    count: usize,
    reach: f32,
    lift: f32,
    strength: f32,
    ink: f32,
    glow: f32,
    fade: f32,
    taper: f32,
    span: Span,
    more: [f32; 4],
}

impl Lay {
    fn of(kind: Kind, place: Place, area: Rectangle) -> Self {
        let mut stage = area;
        let (w, h) = (area.width.max(1.0), area.height.max(1.0));
        // How wide a bar and its gap are, how much of the height full level
        // takes, how solid and how bright, and how far the sides fade out.
        let (mut each, mut reach, mut lift, mut strength, mut ink, mut glow, fade, taper, span) = match place {
            Place::Strip => (9.5, h * 0.8, 2.0, 1.0, 1.0, 1.0, 0.0, 0.0, Span::Whole),
            Place::Full => ((w / 46.0).clamp(11.0, 24.0), h * 0.66, 3.0, 1.0, 1.0, 1.0, w * 0.07, 0.0, Span::Whole),
            Place::Tile => (7.0, h * 0.84, 1.5, 1.0, 1.0, 0.7, 0.0, 0.0, Span::Whole),
            Place::Front { radius, strength } => {
                // Clear of the rounded corners: it runs on level and fades out
                // before them, rather than sinking to the floor in a cliff.
                let clear = radius * 0.3;
                stage.x += clear;
                stage.width = (w - 2.0 * clear).max(1.0);
                (20.0, h * 0.47, h * 0.03, strength.min(1.0), 0.3, 0.5, (radius * 3.5).min(w * 0.12), 0.0, Span::Bar)
            }
            Place::BarTile => (7.0, h * 0.86, h * 0.06, 1.0, 1.0, 0.7, 0.0, 0.0, Span::Bar),
            Place::Behind { reach, strength, .. } => (20.0, reach, reach * 0.08, strength, 0.8, 1.0, 0.0, 0.0, Span::Bar),
        };
        let w = stage.width;
        let mut more = [0.0; 4];
        match kind {
            Kind::Flat | Kind::Steps => each *= 0.85,
            Kind::Beams => each *= 1.2,
            // Along the bar they are bars first, as clear as the square ones, and their glow comes second.
            Kind::Bars if matches!(place, Place::Front { .. }) => (ink, glow) = (0.42, 0.3),
            Kind::Needles => {
                each *= 0.6;
                (reach, lift) = (h * 0.4, 1.0);
            }
            Kind::Scope => (reach, lift) = (h * 0.44, 0.0),
            Kind::Mirror => reach = reach.min(h * 0.6),
            Kind::Blocks => {
                // Whole blocks only.
                let block = match place {
                    Place::Full => (h / 46.0).clamp(7.0, 13.0),
                    Place::Behind { reach, .. } => (reach / 12.0).max(4.0),
                    _ => (h / 11.0).clamp(3.0, 6.0),
                };
                let rows = ((reach + lift) / block).floor().max(2.0);
                (reach, lift) = (rows * block - block * 0.6, block * 0.6);
                more[0] = block;
                if span == Span::Whole {
                    // Wide ones: few enough to tell apart.
                    each *= 1.4;
                }
            }
            Kind::Radial => {
                // A whole ring where there's room for one, half a ring over the floor of a wide strip.
                if w > h * 2.2 {
                    // A wide strip: the top of a large ring whose middle lies
                    // under the floor, like a sun coming up, its bars a fan
                    // as wide as the strip allows.
                    let under = h * 2.2;
                    let outer = h + under - 3.0;
                    let inner = under + h * 0.14;
                    // As far round as a full bar still shows above the floor and inside the sides.
                    let angle = (under / outer).acos().min((w / 2.0 / outer).min(1.0).asin()) * 0.96;
                    (reach, lift) = ((outer - inner) * 0.9, 1.5);
                    more = [angle, inner, w / 2.0, h + under];
                } else {
                    let outer = w.min(h) / 2.0 - 4.0;
                    let inner = outer * 0.4;
                    (reach, lift) = ((outer - inner) * 0.88, 1.5);
                    more = [PI, inner, w / 2.0, h / 2.0];
                }
                let [angle, inner, ..] = more;
                // A bar for about every 7 px along the ring, on each side.
                let count = ((angle * inner / 7.0).round() as usize).clamp(10, 64);
                return Self { stage, count, reach, lift, strength: strength.clamp(0.0, 2.0), ink, glow, fade: 0.0, taper, span, more };
            }
            _ => {}
        }
        if matches!(place, Place::Tile | Place::BarTile) {
            // Pictures are small and stand on the tile's own colour: no light spilling out of them.
            glow *= 0.6;
            ink = 1.0;
        }
        strength = strength.clamp(0.0, 2.0);
        let count = if kind == Kind::Scope {
            ((w / 3.0).round() as usize).clamp(32, SCOPE)
        } else if kind.curve() {
            // Few enough for a soft surface, each the mean of the pitches round it.
            ((w / if span == Span::Bar { 25.0 } else { 14.0 }).round() as usize).clamp(12, 50)
        } else {
            ((w / each).round() as usize).clamp(8, 64)
        };
        Self { stage, count, reach, lift, strength, ink, glow, fade, taper, span, more }
    }
}

/// The mean of `bands` between `from` and `to` (0..1 of all of them); between
/// two of them where that is less than one band.
fn between(bands: &[f32; BANDS], from: f32, to: f32) -> f32 {
    let m = BANDS as f32;
    let (a, b) = ((from * m).clamp(0.0, m), (to * m).clamp(0.0, m));
    if b - a <= 1.0 {
        let x = ((a + b) / 2.0 - 0.5).clamp(0.0, m - 1.0);
        let lo = x.floor() as usize;
        let t = x - lo as f32;
        return bands[lo] * (1.0 - t) + bands[(lo + 1).min(BANDS - 1)] * t;
    }
    let (mut sum, mut weight) = (0.0, 0.0);
    for (k, v) in bands.iter().enumerate().take(b.ceil() as usize).skip(a.floor() as usize) {
        let cover = b.min(k as f32 + 1.0) - a.max(k as f32);
        sum += v * cover;
        weight += cover;
    }
    if weight > 0.0 { sum / weight } else { 0.0 }
}

/// Catmull-Rom through the bands at fractional band `f`: a soft, rounded line.
fn smooth_band(bands: &[f32; BANDS], f: f32) -> f32 {
    let band = |i: isize| bands[i.clamp(0, BANDS as isize - 1) as usize];
    let (i, t) = (f.floor() as isize, f - f.floor());
    let (a, b, c, d) = (band(i - 1), band(i), band(i + 1), band(i + 2));
    let v = 0.5 * ((2.0 * b) + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (-a + 3.0 * b - 3.0 * c + d) * t * t * t);
    v.clamp(0.0, 1.0)
}

/// The spectrum at `x` (0..1) along the player bar, mirrored round the bass
/// in the middle.
pub fn surface_at(bands: &[f32; BANDS], x: f32) -> f32 {
    let m = (x * 2.0 - 1.0).abs();
    smooth_band(bands, m.powf(1.35) * (BANDS as f32 * 0.81) + 2.0)
}

/// The same from the bass on the left to the treble on the right.
pub fn analyser_at(bands: &[f32; BANDS], x: f32) -> f32 {
    smooth_band(bands, x.clamp(0.0, 1.0) * (BANDS as f32 * 0.81) + 2.0)
}

/// The wave at `at` (0..1 along it), between two of its points.
fn wave_at(scope: &[f32; SCOPE], at: f32) -> f32 {
    let x = at.clamp(0.0, 1.0) * (SCOPE - 1) as f32;
    let lo = x.floor() as usize;
    let t = x - lo as f32;
    scope[lo] * (1.0 - t) + scope[(lo + 1).min(SCOPE - 1)] * t
}

/// `c` with its hue turned by `degrees`, as light or dark as before.
fn turned(c: Color, degrees: f32) -> Color {
    // A turn round the grey axis in a space where that keeps the brightness.
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (y, i, q) = (0.299 * c.r + 0.587 * c.g + 0.114 * c.b, 0.596 * c.r - 0.274 * c.g - 0.322 * c.b, 0.211 * c.r - 0.523 * c.g + 0.312 * c.b);
    let (i, q) = (i * cos - q * sin, i * sin + q * cos);
    let fit = |v: f32| v.clamp(0.0, 1.0);
    Color { r: fit(y + 0.956 * i + 0.621 * q), g: fit(y - 0.272 * i - 0.647 * q), b: fit(y - 1.106 * i + 1.703 * q), a: c.a }
}

/// The colours of the bass, the middle and the treble. With the music's
/// `tilt` and slow clock they move a little: towards the ramp's end when the
/// treble leads, back when the bass does, and to and fro over half a minute.
/// A ramp of one colour is spread a few degrees of hue to either side instead.
fn colours(ramp: [Color; 3], moving: Option<(f32, f32)>) -> [Color; 3] {
    let (tilt, flow) = moving.unwrap_or((0.0, 0.0));
    // The clock counts seconds of full level: half a minute of music is about 18.
    let sway = (flow * TAU / 18.0).sin();
    if ramp[0] == ramp[1] && ramp[1] == ramp[2] {
        let by = tilt * 8.0 + sway * 7.0;
        return [turned(ramp[0], by - 10.0), turned(ramp[0], by), turned(ramp[0], by + 12.0)];
    }
    let by = tilt * 0.16 + sway * 0.14;
    // Past an end it comes back the way it went, so nothing ever jumps.
    let along = |t: f32| {
        let t = (t + by).rem_euclid(2.0);
        theme::along(ramp, if t > 1.0 { 2.0 - t } else { t })
    };
    [along(0.0), along(0.5), along(1.0)]
}

// --- Drawing ------------------------------------------------------------------------------

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    rect: [f32; 4],
    frame: [f32; 4],
    viz: Block,
}

#[derive(Debug)]
struct VizPrimitive {
    key: u64,
    show: Show,
}

struct Slot {
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    /// What the buffer holds, so that a picture like the one before isn't sent again.
    holds: Uniforms,
    idle: u8,
}

/// How many frames a visualiser's buffer outlives its last draw: all windows
/// draw through this one pipeline, each in its own frames.
const KEEP_FRAMES: u8 = 8;

pub struct Pipeline {
    programs: Programs<Kind>,
    layout: wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    slots: HashMap<u64, Slot>,
}

/// The program that draws a visualiser of this kind by itself.
fn program(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, format: wgpu::TextureFormat, kind: Kind) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("spotidwid visualiser"),
        source: wgpu::ShaderSource::Wgsl(shapes(Some(kind), include_str!("viz/stage.wgsl")).into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("spotidwid visualiser"), bind_group_layouts: &[layout], push_constant_ranges: &[] });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("spotidwid visualiser"),
        layout: Some(&layout),
        vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_main"), buffers: &[], compilation_options: Default::default() },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("spotidwid visualiser uniforms"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        Self { programs: Programs::default(), layout, format, slots: HashMap::new() }
    }

    fn trim(&mut self) {
        self.slots.retain(|_, slot| {
            slot.idle = slot.idle.saturating_add(1);
            slot.idle <= KEEP_FRAMES
        });
    }
}

impl Primitive for VizPrimitive {
    type Pipeline = Pipeline;

    fn prepare(&self, pipeline: &mut Pipeline, device: &wgpu::Device, queue: &wgpu::Queue, bounds: &Rectangle, viewport: &Viewport) {
        let scale = viewport.scale_factor();
        let uniforms = Uniforms { rect: [bounds.x, bounds.y, bounds.width, bounds.height], frame: [scale, 0.0, 0.0, 0.0], viz: self.show.block(*bounds, scale) };
        if uniforms.viz.shows() {
            let (device, layout, format, kind) = (device.clone(), pipeline.layout.clone(), pipeline.format, self.show.kind);
            pipeline.programs.want(kind, move || program(&device, &layout, format, kind));
        }
        match pipeline.slots.get_mut(&self.key) {
            Some(slot) => {
                slot.idle = 0;
                if slot.holds != uniforms {
                    queue.write_buffer(&slot.buffer, 0, bytemuck::bytes_of(&uniforms));
                    slot.holds = uniforms;
                }
            }
            None => {
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("spotidwid visualiser uniforms"),
                    size: std::mem::size_of::<Uniforms>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("spotidwid visualiser"),
                    layout: &pipeline.layout,
                    entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
                });
                queue.write_buffer(&buffer, 0, bytemuck::bytes_of(&uniforms));
                pipeline.slots.insert(self.key, Slot { buffer, bind_group, holds: uniforms, idle: 0 });
            }
        }
    }

    fn draw(&self, pipeline: &Pipeline, render_pass: &mut wgpu::RenderPass<'_>) -> bool {
        if let (Some(slot), Some(program)) = (pipeline.slots.get(&self.key), pipeline.programs.get(&self.show.kind)) {
            if slot.holds.viz.shows() {
                render_pass.set_pipeline(program);
                render_pass.set_bind_group(0, &slot.bind_group, &[]);
                render_pass.draw(0..4, 0..1);
            }
        }
        true
    }
}

/// A visualiser that fills the space it is given. It shows what is heard at
/// the moment it is drawn, and takes no part in anything else: no pointer,
/// no state.
pub struct Viz {
    show: Show,
    /// How far it is drawn past its box: left, top, right, bottom.
    past: [f32; 4],
}

/// The spectrum of the Now Playing views in `style`, in the shades of
/// `color` and what follows it along the theme's ramp.
pub fn spectrum(place: Place, style: VizStyle, color: Color) -> Viz {
    Viz { show: Show { kind: style.into(), place, ramp: theme::ramp(color), bass_middle: false, still: place == Place::Tile }, past: [0.0; 4] }
}

/// The wave as it is heard.
pub fn scope(place: Place, color: Color) -> Viz {
    Viz { show: Show { kind: Kind::Scope, place, ramp: theme::ramp(color), bass_middle: false, still: false }, past: [0.0; 4] }
}

/// The visualiser over the player bar, see-through so the bar stays
/// readable. `strength` fades it in and out with playback.
pub fn over_bar(style: VisualiserStyle, color: Color, strength: f32, radius: f32, bass_left: bool) -> Viz {
    Viz { show: Show { kind: style.into(), place: Place::Front { radius, strength }, ramp: theme::ramp(color), bass_middle: !bass_left, still: false }, past: [0.0; 4] }
}

/// A picture of one of the bar's styles, standing still.
pub fn bar_picture(style: VisualiserStyle, color: Color, bass_left: bool) -> Viz {
    Viz { show: Show { kind: style.into(), place: Place::BarTile, ramp: theme::ramp(color), bass_middle: !bass_left, still: true }, past: [0.0; 4] }
}

impl Viz {
    /// Drawn this far past its box on each side (left, top, right, bottom),
    /// where the box is laid out inside margins that it may shine across.
    pub fn past(mut self, past: [f32; 4]) -> Self {
        self.past = past;
        self
    }

    /// Tells one visualiser's buffer from another's: no two alike are on screen at once.
    fn key(&self) -> u64 {
        let place = match self.show.place {
            Place::Strip => 0,
            Place::Full => 1,
            Place::Tile => 2,
            Place::Front { .. } => 3,
            Place::BarTile => 4,
            Place::Behind { .. } => 5,
        };
        place * 16 + self.show.kind as u64
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for Viz {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(&self, _: &Tree, renderer: &mut iced::Renderer, _: &iced::Theme, _: &renderer::Style, layout: Layout<'_>, _: mouse::Cursor, _: &Rectangle) {
        use iced_wgpu::primitive::Renderer as _;
        let bounds = layout.bounds();
        let [left, top, right, bottom] = self.past;
        let area = Rectangle { x: bounds.x - left, y: bounds.y - top, width: bounds.width + left + right, height: bounds.height + top + bottom };
        if theme::software() {
            // No shaders there: plain bars, or a plain line.
            crate::view::viz::plain(renderer, bounds, &self.show);
        } else {
            renderer.draw_primitive(area, VizPrimitive { key: self.key(), show: self.show });
        }
    }
}

impl<'a> From<Viz> for Element<'a, Message> {
    fn from(viz: Viz) -> Self {
        Element::new(viz)
    }
}

impl Show {
    /// The heights of `count` plain bars, 0..1, for where shaders don't
    /// draw; `wave` for the oscilloscope instead, -1..1.
    pub fn plainly(&self, count: usize, mut each: impl FnMut(usize, f32)) {
        let options = if self.still { Options { reaction: Reaction::Normal, beat: false, colours: false } } else { options() };
        let span = if matches!(self.place, Place::Front { .. } | Place::BarTile | Place::Behind { .. }) { Span::Bar } else { Span::Whole };
        let mut lay = |levels: &[f32; BANDS], trail: &[[f32; BANDS]; 2], scope: &[f32; SCOPE]| {
            for i in 0..count {
                let (from, to) = (i as f32 / count as f32, (i + 1) as f32 / count as f32);
                if self.kind == Kind::Scope {
                    each(i, wave_at(scope, (from + to) / 2.0) * options.reaction.gain());
                } else {
                    let pick = |bands: &[f32; BANDS]| span.pick(bands, from, to, self.bass_middle);
                    each(i, options.reaction.shown(pick(levels), pick(&trail[0]), pick(&trail[1])));
                }
            }
        };
        if self.still {
            let sample = live::sample_spectrum();
            lay(&sample, &[sample; 2], &[0.0; SCOPE]);
        } else {
            live::meters(|m| lay(&m.levels, &m.trail, &m.scope));
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn bands(f: impl Fn(usize) -> f32) -> [f32; BANDS] {
        std::array::from_fn(f)
    }

    fn show(kind: Kind, place: Place) -> Show {
        Show { kind, place, ramp: [Color::from_rgb(0.9, 0.2, 0.3); 3], bass_middle: true, still: false }
    }

    fn music<'a>(levels: &'a [f32; BANDS], trail: &'a [[f32; BANDS]; 2], scope: &'a [f32; SCOPE]) -> Music<'a> {
        Music { levels, peaks: levels, trail, scope, beat: 0.8, bass: 0.5, level: 0.5, tide: 0.5, calm: levels, tilt: 0.0, flow: 3.0 }
    }

    const NORMAL: Options = Options { reaction: Reaction::Normal, beat: true, colours: true };

    pub const KINDS: [Kind; 12] =
        [Kind::Liquid, Kind::Bars, Kind::Line, Kind::Flat, Kind::Blocks, Kind::Ribbon, Kind::Mirror, Kind::Beams, Kind::Steps, Kind::Needles, Kind::Radial, Kind::Scope];

    /// Checks a shader's text with the compiler wgpu uses, and that each of its
    /// programs is made in a moment. Returns how large its structures are.
    pub fn checked(text: &str) -> HashMap<String, usize> {
        use iced::wgpu::naga::{self, Function, Module, Statement};
        let module = naga::front::wgsl::parse_str(text).unwrap_or_else(|e| panic!("{}", e.emit_to_string(text)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::default()).validate(&module).expect("valid WGSL");
        // What a compiler has before it once every call is replaced by what it
        // calls. The time it takes grows with the square of that.
        fn whole(module: &Module, f: &Function) -> usize {
            fn calls(module: &Module, block: &naga::Block) -> usize {
                let inside = |s: &Statement| match s {
                    Statement::Call { function, .. } => whole(module, &module.functions[*function]),
                    Statement::Block(b) => calls(module, b),
                    Statement::If { accept, reject, .. } => calls(module, accept) + calls(module, reject),
                    Statement::Loop { body, continuing, .. } => calls(module, body) + calls(module, continuing),
                    Statement::Switch { cases, .. } => cases.iter().map(|c| calls(module, &c.body)).sum(),
                    _ => 0,
                };
                block.iter().map(inside).sum()
            }
            f.expressions.len() + calls(module, &f.body)
        }
        for entry in &module.entry_points {
            let size = whole(&module, &entry.function);
            assert!(size < 4000, "{} is too large a program: {size}", entry.name);
        }
        let sizes = module.types.iter().filter_map(|(_, t)| match (&t.name, &t.inner) {
            (Some(name), naga::TypeInner::Struct { span, .. }) => Some((name.clone(), *span as usize)),
            _ => None,
        });
        sizes.collect()
    }

    #[test]
    fn the_bar_is_mirrored_round_the_bass_or_runs_from_it() {
        let ramp = bands(|i| i as f32 / 64.0);
        for x in [0.1, 0.25, 0.4] {
            assert!((surface_at(&ramp, x) - surface_at(&ramp, 1.0 - x)).abs() < 1e-5);
        }
        assert!(surface_at(&ramp, 0.5) < surface_at(&ramp, 0.1), "the bass is in the middle");
        assert!(analyser_at(&ramp, 0.1) < analyser_at(&ramp, 0.5) && analyser_at(&ramp, 0.5) < analyser_at(&ramp, 0.9));
        // A flat spectrum is a flat surface.
        assert!((surface_at(&[0.6; BANDS], 0.3) - 0.6).abs() < 1e-5);
    }

    #[test]
    fn bars_show_all_of_the_spectrum() {
        // Fewer bars than bands: each the mean of its own. More: in between.
        let one = bands(|i| if i < 8 { 1.0 } else { 0.0 });
        assert_eq!((between(&one, 0.0, 0.125), between(&one, 0.125, 0.25), between(&one, 0.0, 0.25)), (1.0, 0.0, 0.5));
        let ramp = bands(|i| i as f32);
        assert!((between(&ramp, 0.5, 0.5 + 1.0 / 128.0) - 31.75).abs() < 1e-3);
        assert_eq!(between(&[0.4; BANDS], 0.3, 0.31), 0.4);
    }

    #[test]
    fn every_style_is_laid_out_in_every_place() {
        let levels = bands(|i| 0.9 - i as f32 / 90.0);
        let (trail, scope) = ([levels; 2], [0.5; SCOPE]);
        let places = [Place::Strip, Place::Full, Place::Tile, Place::Front { radius: 20.0, strength: 1.0 }, Place::BarTile, Place::Behind { reach: 60.0, strength: 1.0, soft: false }, Place::Behind { reach: 60.0, strength: 1.0, soft: true }];
        for kind in KINDS {
            for place in places {
                for (w, h) in [(300.0, 60.0), (1100.0, 700.0), (140.0, 40.0), (2.0, 2.0)] {
                    let stage = Rectangle { x: 30.0, y: 40.0, width: w, height: h };
                    let block = show(kind, place).laid_out(&music(&levels, &trail, &scope), NORMAL, stage, 1.0);
                    if w < 4.0 {
                        assert_eq!(block.shape[2], 0.0, "too small to show");
                        continue;
                    }
                    let n = block.shape[1];
                    assert!((8.0..=256.0).contains(&n) && (kind == Kind::Scope || n <= 64.0), "{kind:?} {place:?} {w}: {n}");
                    let given = matches!(place, Place::Behind { .. });
                    assert!(block.opts[2] > 0.0 && (given || block.opts[2] + block.opts[3] <= block.stage[3] + 0.01), "{kind:?} {place:?} {w}x{h}: it fits in the box");
                    assert!(block.lit[1] >= stage.y && block.lit[3] <= stage.y + h + 0.01 && block.lit[0] >= stage.x && block.lit[2] <= stage.x + w + 0.01);
                    assert!(block.data.iter().flatten().all(|v| (-1.0..=1.0).contains(v)));
                    if block.shape[0] == Kind::Soft as u8 as f32 {
                        assert!(matches!(place, Place::Behind { soft: true, .. }) && block.lit[1] <= block.lit[3]);
                        continue;
                    }
                    if kind == Kind::Blocks {
                        let rows = (block.opts[2] + block.opts[3]) / block.more[0];
                        assert!((rows - rows.round()).abs() < 1e-3 && rows >= 2.0, "whole blocks: {rows}");
                    }
                    if kind == Kind::Radial {
                        let [_, inner, cx, cy] = block.more;
                        let outer = inner + block.opts[2] + block.opts[3];
                        let [angle, ..] = block.more;
                        let wide = outer * angle.min(std::f32::consts::FRAC_PI_2).sin();
                        assert!(cx - wide >= -0.01 && cx + wide <= block.stage[2] + 0.01 && cy - outer >= -0.01, "{place:?} {w}x{h}: the ring fits");
                    }
                }
            }
        }
    }

    #[test]
    fn a_curve_comes_with_itself_without_the_small_waves() {
        let stage = Rectangle { x: 0.0, y: 0.0, width: 700.0, height: 300.0 };
        let block = |levels: &[f32; BANDS]| show(Kind::Liquid, Place::Full).laid_out(&music(levels, &[*levels; 2], &[0.0; SCOPE]), NORMAL, stage, 1.0);
        // An even surface has none.
        let even = block(&[0.6; BANDS]);
        let n = even.shape[1] as usize;
        assert!((0..n).all(|i| (even.get(4, i) - 0.6).abs() < 1e-5));
        // A single wave is spread over the ones beside it, and as much of it is there.
        let one = block(&bands(|i| if (30..34).contains(&i) { 1.0 } else { 0.0 }));
        let of = |layer: usize| (0..n).map(|i| one.get(layer, i)).fold((0.0f32, 0.0f32), |(sum, most), v| (sum + v, most.max(v)));
        let ((all, high), (calm, low)) = (of(0), of(4));
        assert!((all - calm).abs() < 1e-3 && low < high * 0.7 && low > 0.1, "{all} {calm} {high} {low}");
    }

    #[test]
    fn quiet_music_lights_only_the_floor() {
        let quiet = [0.05; BANDS];
        let stage = Rectangle { x: 0.0, y: 0.0, width: 1100.0, height: 700.0 };
        let block = show(Kind::Bars, Place::Full).laid_out(&music(&quiet, &[quiet; 2], &[0.0; SCOPE]), NORMAL, stage, 1.0);
        assert!(block.lit[1] > 400.0, "{:?}", block.lit);
        let loud = [1.0; BANDS];
        let block = show(Kind::Bars, Place::Full).laid_out(&music(&loud, &[loud; 2], &[0.0; SCOPE]), NORMAL, stage, 1.0);
        assert!(block.lit[1] < 60.0, "{:?}", block.lit);
    }

    #[test]
    fn reactions_differ_and_none_leaves_the_box() {
        // A rise: calm is behind it, lively ahead of it.
        let (now, after, later) = (0.8, 0.5, 0.3);
        let shown = |r: Reaction| r.shown(now, after, later);
        assert!(shown(Reaction::Calm) < shown(Reaction::Normal) && shown(Reaction::Normal) < shown(Reaction::Lively));
        for r in [Reaction::Calm, Reaction::Normal, Reaction::Lively] {
            assert!((0.0..=1.0).contains(&r.shown(1.0, 0.0, 0.0)) && r.shown(0.0, 0.0, 0.0) == 0.0);
            // Falling, nothing overshoots downwards.
            assert!(r.shown(0.2, 0.5, 0.7) >= 0.2 * 0.9);
        }
        // Off means off.
        let levels = [0.5; BANDS];
        let stage = Rectangle { x: 0.0, y: 0.0, width: 300.0, height: 60.0 };
        let plain = Options { reaction: Reaction::Calm, beat: false, colours: false };
        let block = show(Kind::Bars, Place::Strip).laid_out(&music(&levels, &[levels; 2], &[0.0; SCOPE]), plain, stage, 1.0);
        assert_eq!(block.music[0], 0.0);
        let lit = show(Kind::Bars, Place::Strip).laid_out(&music(&levels, &[levels; 2], &[0.0; SCOPE]), NORMAL, stage, 1.0);
        assert!(lit.music[0] > 0.5 && lit.get(0, 3) > block.get(0, 3));
    }

    #[test]
    fn colours_move_a_little_and_never_jump() {
        let rose = Color::from_rgb(0.98, 0.18, 0.28);
        let one = [rose; 3];
        // Still: a few degrees to either side of the one colour.
        let still = colours(one, None);
        let far = |a: Color, b: Color| (a.r - b.r).abs() + (a.g - b.g).abs() + (a.b - b.b).abs();
        assert!(far(still[1], rose) < 0.01 && far(still[0], rose) > 0.02 && far(still[0], rose) < 0.5, "{:?}", still[0]);
        // As bright as before.
        let light = |c: Color| 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
        assert!((light(turned(rose, 20.0)) - light(rose)).abs() < 0.03);
        let three = [rose, Color::from_rgb(0.3, 0.4, 0.9), Color::from_rgb(0.2, 0.8, 0.6)];
        assert_eq!(colours(three, None), three);
        // From one picture to the next the colours hardly change, wherever the clock stands.
        for ramp in [one, three] {
            let mut last = colours(ramp, Some((-1.0, 0.0)));
            for step in 1..4000 {
                let flow = step as f32 * 0.01;
                let next = colours(ramp, Some((-1.0 + step as f32 / 2000.0, flow)));
                for k in 0..3 {
                    assert!(far(last[k], next[k]) < 0.03, "{flow}: {:?} {:?}", last[k], next[k]);
                }
                last = next;
            }
        }
    }

    /// The shader and what it is given can only be checked by a compiler:
    /// here, by the one wgpu uses.
    #[test]
    fn the_shader_compiles_and_matches_the_uniforms() {
        for kind in KINDS.into_iter().chain([Kind::Soft]) {
            let sizes = checked(&shapes(Some(kind), include_str!("viz/stage.wgsl")));
            assert_eq!((sizes["Viz"], sizes["Uniforms"]), (std::mem::size_of::<Block>(), std::mem::size_of::<Uniforms>()), "{kind:?}");
        }
    }
}
