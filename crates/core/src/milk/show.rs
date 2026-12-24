//! Runs presets: every frame, how the picture so far moves and what is drawn on it.
//!
//! A MilkDrop picture is made from the one before it. That one is bent over a
//! grid (`Frame::mesh` says where each corner takes its colour from) and fades
//! a little; shapes and waves are drawn on top; and the result is shown through
//! a last pass that can brighten, mirror or invert it (`Look`).
//!
//! Presets were made for about 30 frames a second, and half of them count in
//! frames. So their code runs that often, however many pictures the screen
//! shows. Those in between move everything on by their share of a frame.
//!
//! In MilkDrop's code `y` runs down the screen for the grid but up for shapes
//! and waves; presets count on that (`cy = 1-wave_y`).
use super::draw::{smooth, Color, Drawing, Point, Shape, Stage, Wave, COLUMNS, PRINTED, ROWS};
use super::eel::{Code, Machine, Part};
use super::file::{Preset, Section, Setting, PICTURE, SHAPE, WAVE};
use super::shader::{Program, ROTATIONS, VALUES};
use rustfft::{num_complex::Complex, Fft, FftPlanner};
use std::ops::Range;
use std::sync::Arc;

/// Steps of code a preset may take when it starts, and in each frame after
/// that. Real ones stay far below; this is what stops one that never ends.
const FIRST_WORK: i64 = 50_000_000;
const WORK: i64 = 5_000_000;
/// Frames a second.
const RATE: f64 = 30.0;
/// How long one preset takes to turn into the next, in seconds.
const FADE: f32 = 2.5;
/// Colours that come from further away than this, in widths of the picture,
/// were meant to leap there.
const LEAP: f32 = 0.2;
/// In the original, bass, middle and treble run into each other: while one of
/// them plays, the others never seem quieter than this. Presets count on it.
const LEAST: f32 = 0.4;
/// Samples a wave is drawn from, and how many more are heard to line it up.
const HEARD: usize = 480;
const SLACK: usize = 64;
/// The app hears one channel. The other ear gets the same a moment later, so
/// what draws one against the other isn't a straight line.
const LAG: usize = 32;

// Every part's first cells, in this order: what is heard, `q1`…, `t1`…, then its own.
const INPUTS: [&str; 16] = ["time", "fps", "frame", "progress", "bass", "mid", "treb", "bass_att", "mid_att", "treb_att", "meshx", "meshy", "pixelsx", "pixelsy", "aspectx", "aspecty"];
const Q: Range<usize> = 16..48;
const T: Range<usize> = 48..56;
const OWN: usize = 56;

/// What the code for a corner of the grid, or a point of a wave, sees and sets.
const CORNER: [&str; 14] = ["zoom", "zoomexp", "rot", "warp", "cx", "cy", "dx", "dy", "sx", "sy", "x", "y", "rad", "ang"];
const POINT: [&str; 9] = ["sample", "value1", "value2", "x", "y", "r", "g", "b", "a"];

/// The sound of a moment.
#[derive(Debug, Clone, Copy)]
pub struct Sound<'a> {
    /// Bass, middle and treble against what is usual for them (1), now and smoothed.
    pub energy: [f32; 3],
    pub energy_att: [f32; 3],
    /// The latest samples.
    pub wave: &'a [f32],
}

/// How the picture fades and is shown, for the graphics card: `[decay, wrap, 0, 0]`,
/// `[gamma, echo zoom, echo alpha, echo orientation]`, `[brighten, darken,
/// solarize, invert]`, then the shade of each corner.
pub type Look = [[f32; 4]; 7];

/// One frame of a preset.
#[derive(Debug, Default)]
pub struct Frame {
    /// Where every corner of the grid takes its colour from in the last
    /// picture, and how the way there bends (see `bends`).
    pub mesh: Vec<[f32; 4]>,
    /// Goes onto the last picture, before it's bent.
    pub under: Drawing,
    /// Goes on top.
    pub over: Drawing,
    /// The shaders of the preset that goes and the one that comes, or of the only
    /// one; none if they have none, and then `Picture::look` is all there is.
    pub passes: Vec<Pass>,
    /// How much there is of the second of them, from 0 to 1.
    pub mix: f32,
    look: Look,
    /// It can't be taken in smaller steps.
    whole: bool,
}

/// What a preset's shaders bring to a frame.
#[derive(Debug)]
pub struct Pass {
    /// None if it has none, but the other one does.
    pub program: Option<Arc<Program>>,
    /// What they can read, laid out as `shader` has it.
    pub values: Box<[[f32; 4]; VALUES]>,
}

/// What makes the next picture out of the last.
#[derive(Debug, Clone)]
pub struct Picture {
    pub size: [u32; 2],
    pub frame: Arc<Frame>,
    pub look: Look,
    /// How much of the frame's movement is in it, from 0 to 1.
    pub share: f32,
    /// How far what is drawn has come from where it was a frame ago, 0 to 1.
    pub along: f32,
    /// What is left of the last picture after all of the frame (`look` has what is after this picture).
    pub decay: f32,
}

/// The sound, as the presets take it.
struct Ears {
    inputs: [f64; 16],
    /// The latest samples for either ear.
    waves: [Vec<f32>; 2],
    spectrum: Option<Spectrum>,
}

impl Ears {
    fn listen(&mut self, wave: &[f32]) {
        let mut latest = [0.0; HEARD + SLACK + LAG];
        let known = wave.len().min(latest.len());
        let gap = latest.len() - known;
        latest[gap..].copy_from_slice(&wave[wave.len() - known..]);
        // Start where it looks most like the last frame, so waves stand still.
        let miss = |shift: usize| self.waves[0].iter().zip(&latest[shift..]).step_by(4).map(|(a, b)| (a - b).abs()).sum::<f32>();
        let shift = (0..=SLACK).map(|shift| (miss(shift), shift)).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0, |(_, shift)| shift);
        for (ear, lag) in self.waves.iter_mut().zip([0, LAG]) {
            ear.clear();
            ear.extend_from_slice(&latest[shift + lag..][..HEARD]);
        }
        if let Some(spectrum) = &mut self.spectrum {
            spectrum.measure(&latest);
        }
    }
}

/// How strong each pitch is, for waves that draw that instead of the samples.
struct Spectrum {
    fft: Arc<dyn Fft<f32>>,
    room: Vec<Complex<f32>>,
    levels: Vec<f32>,
}

impl Spectrum {
    const SIZE: usize = 512;

    fn new() -> Self {
        Self { fft: FftPlanner::new().plan_fft_forward(Self::SIZE * 2), room: Vec::new(), levels: vec![0.0; Self::SIZE] }
    }

    fn measure(&mut self, wave: &[f32]) {
        self.room.clear();
        self.room.extend(wave.iter().enumerate().map(|(i, sample)| {
            let window = 0.5 - 0.5 * (i as f32 / wave.len() as f32 * std::f32::consts::TAU).cos();
            Complex::new(sample * 128.0 * window, 0.0)
        }));
        self.room.resize(Self::SIZE * 2, Complex::default());
        self.fft.process(&mut self.room);
        for (i, level) in self.levels.iter_mut().enumerate() {
            // Low notes are much louder than high ones; MilkDrop evens that out.
            *level = -0.02 * (1.0 - i as f32 / Self::SIZE as f32).ln() * self.room[i].norm();
        }
    }
}

fn part<'a>(own: impl Iterator<Item = &'a str>) -> Part {
    let mut part = Part::default();
    let shared = INPUTS.iter().map(|name| name.to_string()).chain((1..=32).map(|i| format!("q{i}"))).chain((1..=8).map(|i| format!("t{i}")));
    for name in shared {
        part.cell(&name);
    }
    for name in own {
        part.cell(name);
    }
    part
}

/// The picture, a wave or a shape at work.
struct Run {
    part: Part,
    frame: Code,
    points: Part,
    point: Code,
    /// What `q1`…, `t1`… and its own variables are at the start of every frame.
    start: Vec<f64>,
}

impl Run {
    fn new(section: &Section, table: &[Setting], points: &[&str], q: &[f64], inputs: &[f64; 16], machine: &mut Machine) -> Self {
        let (mut part, mut points) = (part(table.iter().map(|(_, name, _)| *name)), self::part(points.iter().copied()));
        let init = Code::new(&section.init, &mut part);
        let (frame, point) = (Code::new(&section.frame, &mut part), Code::new(&section.point, &mut points));
        part.cells[..Q.start].copy_from_slice(inputs);
        part.cells[Q].copy_from_slice(q);
        part.cells[OWN..][..table.len()].copy_from_slice(&section.values);
        init.run(&mut part, machine);
        let start = part.cells[Q.start..OWN].iter().chain(&section.values).copied().collect();
        Self { part, frame, points, point, start }
    }

    /// Sets everything back to its start, except what the code made up itself.
    fn reset(&mut self, inputs: &[f64; 16]) {
        self.part.cells[..Q.start].copy_from_slice(inputs);
        self.part.cells[Q.start..][..self.start.len()].copy_from_slice(&self.start);
    }

    /// Hands the results of the frame's code on to the code for corners or points.
    fn hand_on(&mut self, inputs: &[f64; 16]) {
        self.points.cells[..Q.start].copy_from_slice(inputs);
        self.points.cells[Q.start..OWN].copy_from_slice(&self.part.cells[Q.start..OWN]);
    }
}

/// Where a place, counted from the bottom left, takes its colour from: between
/// the four corners of the grid around it.
fn source(mesh: &[[f32; 4]], x: f32, y: f32) -> [f32; 2] {
    let (column, row) = (x.clamp(0.0, 0.9999) * COLUMNS as f32, y.clamp(0.0, 0.9999) * ROWS as f32);
    let corner = |i: usize, j: usize| mesh[(row as usize + j) * (COLUMNS + 1) + column as usize + i];
    std::array::from_fn(|k| {
        let side = |j: usize| corner(0, j)[k] * (1.0 - column.fract()) + corner(1, j)[k] * column.fract();
        side(0) * (1.0 - row.fract()) + side(1) * row.fract()
    })
}

/// Notes how the way of each corner bends: how a step from where it comes from
/// differs from its own. Halves of a turn are not halves of a straight line.
/// Whether many of them leap.
fn bends(mesh: &mut [[f32; 4]]) -> bool {
    let still = |i: usize| [(i % (COLUMNS + 1)) as f32 / COLUMNS as f32, 1.0 - (i / (COLUMNS + 1)) as f32 / ROWS as f32];
    let ways: Vec<[f32; 2]> = mesh.iter().enumerate().map(|(i, from)| [from[0] - still(i)[0], from[1] - still(i)[1]]).collect();
    if ways.iter().filter(|[x, y]| x.abs().max(y.abs()) > LEAP).count() > mesh.len() / 10 {
        return true;
    }
    let bends: Vec<[f32; 2]> = mesh
        .iter()
        .zip(&ways)
        .map(|(&[u, v, ..], way)| {
            let next = source(mesh, u, 1.0 - v);
            let bend = [next[0] - u - way[0], next[1] - v - way[1]];
            // Further off than the step itself, it goes somewhere else altogether.
            if bend[0].hypot(bend[1]) < way[0].hypot(way[1]) { bend } else { [0.0; 2] }
        })
        .collect();
    for (from, bend) in mesh.iter_mut().zip(bends) {
        from[2..].copy_from_slice(&bend);
    }
    false
}

/// A number for the drawing: 0 for what isn't one, or is too large. A picture is
/// made from the last, so one of those would never go away again.
fn finite(value: f64) -> f32 {
    Some(value as f32).filter(|v| v.is_finite()).unwrap_or(0.0)
}

/// The first cells of a part that are its own.
fn own<const N: usize>(part: &Part) -> [f32; N] {
    std::array::from_fn(|i| finite(part.cells[OWN + i]))
}

/// Colours of shapes and waves run over: 1.1 comes round to 0.1, as in the
/// original, which kept them in bytes. So less than one step of those is nothing.
fn color(rgba: [f32; 4], strength: f32) -> Color {
    let [r, g, b, a] = rgba.map(|v| if v.abs() < 1.0 / 255.0 { 0.0 } else { ((v * 255.0).rem_euclid(256.0) / 255.0).min(1.0) });
    [r, g, b, a * strength]
}

/// A preset that is running.
struct Running {
    machine: Machine,
    picture: Run,
    waves: Vec<Run>,
    shapes: Vec<Run>,
    began: f64,
    /// Four numbers from 0 to 1 that stay with it.
    chance: [f32; 4],
    /// Whether it comes with shaders, and the shaders if they work.
    shaders: [bool; 2],
    program: Option<Arc<Program>>,
}

impl Running {
    fn new(preset: &Preset, seed: u64, inputs: &[f64; 16]) -> Self {
        let mut machine = Machine::new(seed);
        let chance = std::array::from_fn(|_| machine.chance() as f32);
        machine.fuel = FIRST_WORK;
        let picture = Run::new(&preset.picture, &PICTURE, &CORNER, &[0.0; 32], inputs, &mut machine);
        let q = &picture.start[..Q.len()];
        let waves = preset.waves.iter().map(|wave| Run::new(wave, &WAVE, &POINT, q, inputs, &mut machine)).collect();
        let shapes = preset.shapes.iter().map(|shape| Run::new(shape, &SHAPE, &[], q, inputs, &mut machine)).collect();
        Self { waves, shapes, picture, machine, began: inputs[0], chance, shaders: preset.shaders.each_ref().map(|text| !text.is_empty()), program: None }
    }

    /// Runs the code for one frame of the whole picture.
    fn frame(&mut self, ears: &Ears) -> [f64; 16] {
        let mut inputs = ears.inputs;
        inputs[3] = ((inputs[0] - self.began) / 30.0).min(1.0); // `progress`
        self.machine.fuel = WORK;
        self.picture.reset(&inputs);
        self.picture.frame.run(&mut self.picture.part, &mut self.machine);
        self.picture.hand_on(&inputs);
        inputs
    }

    fn get(&self, name: &str) -> f32 {
        finite(self.picture.part.get(name))
    }

    fn look(&self, time: f64) -> Look {
        // Beside a shader of its own, these are leftovers the original never looks
        // at, and many would burn out or stay dark. So they are kept to what is usual.
        let [bends, shows] = self.shaders;
        let get = |name: &str| match name {
            "decay" if bends => self.get(name).clamp(0.9, 0.97),
            "gamma" if shows => self.get(name).clamp(1.0, 2.0),
            "echo_alpha" | "brighten" | "darken" | "solarize" | "invert" | "@shade" if shows => 0.0,
            _ => self.get(name),
        };
        // Eight bits, as the original had, or long trails would never go.
        let decay = (get("decay").clamp(0.0, 1.0) * 255.0).floor() / 255.0;
        let amount = get("@shade");
        let shade = |i: usize| self.shade(time, i, amount);
        [
            [decay, get("wrap").clamp(0.0, 1.0), 0.0, 0.0],
            [get("gamma").clamp(0.0, 8.0), get("echo_zoom").clamp(0.001, 1000.0), get("echo_alpha").clamp(0.0, 1.0), get("echo_orient").trunc().rem_euclid(4.0)],
            ["brighten", "darken", "solarize", "invert"].map(|name| f32::from(get(name) != 0.0)),
            shade(0),
            shade(1),
            shade(2),
            shade(3),
        ]
    }

    /// Every corner of the screen drifts through colours of its own.
    fn shade(&self, time: f64, i: usize, amount: f32) -> [f32; 4] {
        let wave = |speed: f64, from: f32, chance: f32| 0.6 + 0.3 * ((time * speed) as f32 + from + chance * 64.0).sin();
        let i = i as f32;
        let [r, g, b] = [wave(0.429, 3.0 + i * 21.0, self.chance[3]), wave(0.321, 1.0 + i * 13.0, self.chance[1]), wave(0.387, 6.0 + i * 9.0, self.chance[2])];
        let most = r.max(g).max(b);
        let [r, g, b] = [r, g, b].map(|v| 1.0 + amount * (0.5 * v / most - 0.5));
        [r, g, b, 1.0]
    }

    /// How dark and how bright each blur can be, and how much the first darkens at the edges.
    fn blurs(&self) -> [[f32; 4]; 3] {
        let edge = self.get("blur1_edge_darken").clamp(0.0, 1.0);
        [["blur1_min", "blur1_max"], ["blur2_min", "blur2_max"], ["blur3_min", "blur3_max"]].map(|names| {
            let [least, most] = names.map(|name| self.get(name));
            [least, most.max(least + 0.1), edge, 0.0]
        })
    }

    /// Everything its shaders can read, in the order of `Values` in `shader`.
    fn values(&mut self, stage: &Stage, inputs: &[f64; 16], blurs: &[[f32; 4]; 3]) -> Box<[[f32; 4]; VALUES]> {
        let mut values = Box::new([[0.0; 4]; VALUES]);
        let time = inputs[0] - self.began;
        let [bass, mid, treb, bass_att, mid_att, treb_att] = std::array::from_fn(|i| inputs[4 + i] as f32);
        let around = |speeds: [f64; 4], wave: fn(f64) -> f64| speeds.map(|speed| (0.5 + 0.5 * wave(time * speed)) as f32);
        let (fast, slow) = ([0.3, 1.3, 5.0, 20.0], [0.005, 0.008, 0.013, 0.022]);
        let ([wide, tall], [w, h]) = (stage.aspect, stage.size);
        values[..11].copy_from_slice(&[
            [time as f32, inputs[1] as f32, inputs[2] as f32, inputs[3] as f32],
            [bass, mid, treb, (bass + mid + treb) / 3.0],
            [bass_att, mid_att, treb_att, (bass_att + mid_att + treb_att) / 3.0],
            [wide, tall, 1.0 / wide, 1.0 / tall],
            [w, h, 1.0 / w, 1.0 / h],
            std::array::from_fn(|_| self.machine.chance() as f32),
            self.chance,
            around(fast, f64::cos),
            around(fast, f64::sin),
            around(slow, f64::cos),
            around(slow, f64::sin),
        ]);
        for (i, four) in values[11..19].iter_mut().enumerate() {
            *four = std::array::from_fn(|k| finite(self.picture.part.cells[Q.start + i * 4 + k]));
        }
        for (i, corner) in values[19..23].iter_mut().enumerate() {
            *corner = self.shade(inputs[0], i, 1.0);
        }
        values[23..26].copy_from_slice(blurs);
        values[26][0] = self.get("wrap");
        if self.program.as_ref().is_some_and(|program| program.rotations()) {
            self.rotations(time, &mut values[ROTATIONS..]);
        }
        values
    }

    /// Turns around some axis and a small shift each: four that stay, four each
    /// that turn slowly, faster, fast and very fast, and four that are new in every frame.
    fn rotations(&mut self, time: f64, rows: &mut [[f32; 4]]) {
        for (i, rows) in rows.chunks_mut(4).enumerate() {
            let speed = [0.0, 0.12, 0.6, 3.0, 15.0, 0.0][i / 4];
            let mut chance = |k: usize| match i / 4 {
                5 => self.machine.chance() as f32,
                // Always the same for this preset.
                _ => ((i * 6 + k) as f32 * 0.618_034 + self.chance[k % 4] * 97.0).fract(),
            };
            let [x, y, z] = std::array::from_fn(|k| (f64::from(chance(k) * std::f32::consts::TAU) + time * speed * f64::from(chance(k + 3) * 2.0 - 1.0)).sin_cos()).map(|(sin, cos)| (sin as f32, cos as f32));
            rows.copy_from_slice(&[
                [y.1 * z.1, y.1 * z.0, -y.0, 0.0],
                [x.0 * y.0 * z.1 - x.1 * z.0, x.0 * y.0 * z.0 + x.1 * z.1, x.0 * y.1, 0.0],
                [x.1 * y.0 * z.1 + x.0 * z.0, x.1 * y.0 * z.0 - x.0 * z.1, x.1 * y.1, 0.0],
                [chance(6) * 2.0 - 1.0, chance(7) * 2.0 - 1.0, chance(8) * 2.0 - 1.0, 0.0],
            ]);
        }
    }

    /// Works out where every corner of the grid takes its colour from.
    fn bend(&mut self, stage: &Stage, time: f64, mesh: &mut Vec<[f32; 4]>) {
        let time = (time * f64::from(self.get("@warp_speed"))) as f32;
        let scale = 1.0 / self.get("@warp_scale");
        let ripple = [(11.68, 4.0, 1.413, 10.0), (8.77, 3.0, 1.113, 7.0), (10.54, 3.0, 1.233, 3.0), (11.49, 4.0, 0.933, 5.0)].map(|(middle, reach, speed, from)| middle + reach * (time * speed + from as f32).cos());
        let base: [f64; 10] = std::array::from_fn(|i| self.picture.part.cells[OWN + i]);
        let [wide, tall] = stage.aspect;
        mesh.clear();
        for [x, y, radius, angle] in stage.corners.iter().copied() {
            let mut motion = base;
            if !self.picture.point.is_empty() {
                let cells = &mut self.picture.points.cells[OWN..];
                cells[..10].copy_from_slice(&base);
                cells[10..14].copy_from_slice(&[x * wide * 0.5 + 0.5, 0.5 - y * tall * 0.5, radius, angle].map(f64::from));
                self.picture.point.run(&mut self.picture.points, &mut self.machine);
                motion.copy_from_slice(&self.picture.points.cells[OWN..OWN + 10]);
            }
            let [zoom, zoom_curve, turn, warp, cx, cy, dx, dy, sx, sy] = motion.map(|v| v as f32);
            let zoom = if zoom_curve == 1.0 { zoom } else { zoom.powf(zoom_curve.powf(radius * 2.0 - 1.0)) };
            let mut u = (x * wide * 0.5 / zoom + 0.5 - cx) / sx;
            let mut v = (-y * tall * 0.5 / zoom + 0.5 - cy) / sy;
            if warp != 0.0 {
                let warp = warp * 0.0035;
                u += warp * ((time * 0.333 + scale * (x * ripple[0] - y * ripple[3])).sin() + (time * 0.753 - scale * (x * ripple[1] - y * ripple[2])).cos());
                v += warp * ((time * 0.375 - scale * (x * ripple[2] + y * ripple[1])).cos() + (time * 0.825 + scale * (x * ripple[0] + y * ripple[3])).sin());
            }
            let (sin, cos) = turn.sin_cos();
            let place = [(u * cos - v * sin + cx - dx - 0.5) / wide + 0.5, (u * sin + v * cos + cy - dy - 0.5) / tall + 0.5];
            let [u, v] = if place.iter().all(|v| v.is_finite()) { place.map(|v| v.clamp(-1000.0, 1000.0)) } else { [x * 0.5 + 0.5, 0.5 - y * 0.5] };
            mesh.push([u, v, 0.0, 0.0]);
        }
    }

    /// Little lines that show which way the picture is moving.
    fn arrows(&self, stage: &Stage, mesh: &[[f32; 4]], strength: f32, under: &mut Drawing) {
        let get = |name: &str| self.get(name);
        let tint = color(["mv_r", "mv_g", "mv_b", "mv_a"].map(get), strength);
        let ([across, down], length) = ([get("mv_x").clamp(0.0, 64.0), get("mv_y").clamp(0.0, 48.0)], get("mv_l"));
        if tint[3] < 0.001 || mesh.is_empty() {
            return;
        }
        let pixel = 1.0 / stage.size[0];
        let spread = |i: usize, all: f32, shift: f32| (i as f32 + 0.25) / (all + 0.25 - 1.0) + shift;
        for (x, y) in (0..down as usize).flat_map(|j| (0..across as usize).map(move |i| (i, j))).map(|(i, j)| (spread(i, across, get("mv_dx")), 1.0 - spread(j, down, -get("mv_dy")))) {
            if !(0.0001..0.9999).contains(&x) || !(0.0001..0.9999).contains(&y) {
                continue;
            }
            let from = source(mesh, x, y);
            let (dx, dy) = ((from[0] - x) * length, (1.0 - from[1] - y) * length);
            let far = dx.hypot(dy);
            let (dx, dy) = if far > pixel { (dx, dy) } else if far > 1e-8 { (dx * pixel / far, dy * pixel / far) } else { (pixel, pixel) };
            under.line(stage, &[([x * 2.0 - 1.0, y * 2.0 - 1.0], tint), ([(x + dx) * 2.0 - 1.0, (y + dy) * 2.0 - 1.0], tint)], 0.5, 0.0, false);
        }
    }

    /// Draws everything that goes on top, `strength` strong.
    fn draw(&mut self, stage: &Stage, ears: &Ears, inputs: &[f64; 16], strength: f32, over: &mut Drawing) {
        let q: [f64; 32] = std::array::from_fn(|i| self.picture.part.cells[Q.start + i]);
        for shape in &mut self.shapes {
            let copies = shape.start[Q.len() + T.len()].clamp(1.0, 1024.0) as usize;
            for copy in 0..copies {
                shape.reset(inputs);
                shape.part.cells[Q].copy_from_slice(&q);
                shape.part.cells[OWN + 1] = copy as f64;
                shape.frame.run(&mut shape.part, &mut self.machine);
                let [_, _, x, y, radius, angle, print_angle, print_zoom, sides, printed, glow, thick, r, g, b, a, r2, g2, b2, a2, r3, g3, b3, a3] = own(&shape.part);
                over.shape(
                    stage,
                    &Shape {
                        at: [x * 2.0 - 1.0, y * 2.0 - 1.0],
                        radius,
                        angle,
                        sides: (sides as usize).clamp(3, 100),
                        printed: (printed as i32 != 0).then_some((print_angle, print_zoom)),
                        middle: color([r, g, b, a], strength),
                        rim: color([r2, g2, b2, a2], strength),
                        border: if a3 > 0.0 { color([r3, g3, b3, a3], strength) } else { [0.0; 4] },
                        thick: thick != 0.0,
                        glow: f32::from(glow as i32 != 0),
                    },
                );
            }
        }
        for wave in &mut self.waves {
            wave.reset(inputs);
            wave.part.cells[Q].copy_from_slice(&q);
            wave.frame.run(&mut wave.part, &mut self.machine);
            wave.hand_on(inputs);
            let wide_scale = finite(self.picture.part.get("@wave_scale"));
            Self::draw_wave(wave, &mut self.machine, stage, ears, wide_scale, strength, over);
        }
        self.main_wave(stage, ears, inputs[0], strength, over);
        self.borders(stage, strength, over);
    }

    fn draw_wave(wave: &mut Run, machine: &mut Machine, stage: &Stage, ears: &Ears, scale: f32, strength: f32, over: &mut Drawing) {
        let [r, g, b, a, samples, apart, spectral, dots, thick, glow, scaling, smoothing] = own(&wave.part);
        let (data, reach) = match &ears.spectrum {
            Some(spectrum) if spectral != 0.0 => ([&spectrum.levels, &spectrum.levels], 0.15),
            _ => ([&ears.waves[0], &ears.waves[1]], 0.512),
        };
        let apart = apart.clamp(0.0, 256.0) as usize;
        let room = data[0].len() - apart;
        let count = (samples as usize).min(data[0].len()).saturating_sub(apart);
        if count < if dots != 0.0 { 1 } else { 2 } {
            return;
        }
        // A spectrum is squeezed into the points there are; a wave is cut to them.
        let (skip, stretch) = if spectral != 0.0 { ([0, 0], room as f32 / count as f32) } else { ([(room - count) / 2, (room - count) / 2 + apart], 1.0) };
        let keep = (smoothing * 0.98).max(0.0).sqrt();
        let values = [0, 1].map(|ear: usize| {
            let mut values: Vec<f32> = (0..count).map(|i| data[ear][(i as f32 * stretch) as usize + skip[ear]] * reach * scaling * scale).collect();
            for i in 1..count {
                values[i] = values[i] * (1.0 - keep) + values[i - 1] * keep;
            }
            for i in (0..count - 1).rev() {
                values[i] = values[i] * (1.0 - keep) + values[i + 1] * keep;
            }
            values
        });
        let points: Vec<Point> = (0..count)
            .map(|i| {
                let [a1, a2] = [values[0][i], values[1][i]];
                let along = i as f32 / (count - 1).max(1) as f32;
                wave.points.cells[OWN..][..9].copy_from_slice(&[along, a1, a2, 0.5 + a1, 0.5 + a2, r, g, b, a].map(f64::from));
                wave.point.run(&mut wave.points, machine);
                let [_, _, _, x, y, r, g, b, a] = own(&wave.points);
                ([(x * 2.0 - 1.0) / stage.aspect[0], (y * 2.0 - 1.0) / stage.aspect[1]], color([r, g, b, a], strength))
            })
            .collect();
        let glow = f32::from(glow != 0.0);
        if dots != 0.0 {
            over.dots(stage, &points, if thick != 0.0 { 1.5 } else { 1.0 }, glow);
        } else {
            over.line(stage, &smooth(&points), if thick != 0.0 { 1.0 } else { 0.5 }, glow, false);
        }
    }

    /// The wave every preset has.
    fn main_wave(&self, stage: &Stage, ears: &Ears, time: f64, strength: f32, over: &mut Drawing) {
        let get = |name: &str| self.get(name);
        let mode = (get("wave_mode") as i32).rem_euclid(8) as usize;
        // Those that draw over themselves a lot are faint.
        let big = stage.size[0] >= 1024.0;
        let mut alpha = get("wave_a")
            * match mode {
                1 => 1.25,
                2 | 5 => if big { 0.11 } else { 0.09 },
                3 => (if big { 0.286 } else { 0.195 }) * (ears.inputs[6] as f32).powi(2),
                _ => 1.0,
            };
        if get("@by_volume") != 0.0 {
            let loudness = ears.inputs[4..7].iter().sum::<f64>() as f32 / 3.0;
            alpha *= (loudness - get("@quiet")) / (get("@loud") - get("@quiet"));
        }
        let alpha = alpha.clamp(0.0, 1.0) * strength;
        if alpha.is_nan() || alpha <= 0.004 {
            return;
        }
        let mut tint = ["wave_r", "wave_g", "wave_b"].map(|name| get(name).clamp(0.0, 1.0));
        let most = tint.iter().copied().fold(0.0, f32::max);
        if get("wave_brighten") != 0.0 && most > 0.01 {
            tint = tint.map(|v| v / most);
        }
        let (scale, keep) = (get("@wave_scale"), get("@wave_smoothing"));
        let heard = [0, 1].map(|ear: usize| {
            let mut last = ears.waves[ear][0];
            ears.waves[ear].iter().map(|sample| { last = sample * (1.0 - keep) + last * keep; last * scale }).collect::<Vec<_>>()
        });
        let wave = Wave { mode, mystery: get("wave_mystery"), at: [get("wave_x"), get("wave_y")], time: time as f32, ears: [&heard[0], &heard[1]] };
        let (lines, closed) = wave.lines(stage);
        let (dots, glow) = (get("wave_usedots") != 0.0, f32::from(get("wave_additive") != 0.0));
        for line in lines {
            let points: Vec<Point> = line.iter().map(|at| (*at, [tint[0], tint[1], tint[2], alpha])).collect();
            let points = smooth(&points);
            if dots {
                over.dots(stage, &points, 1.0, glow);
            } else {
                over.line(stage, &points, if get("wave_thick") != 0.0 { 1.0 } else { 0.5 }, glow, closed);
            }
        }
    }

    fn borders(&self, stage: &Stage, strength: f32, over: &mut Drawing) {
        let get = |name: &str| self.get(name);
        if get("darken_center") != 0.0 {
            let shade = |alpha: f32| [0.0, 0.0, 0.0, alpha * strength];
            over.shape(stage, &Shape { at: [0.0; 2], radius: 0.05, angle: -std::f32::consts::FRAC_PI_4, sides: 4, printed: None, middle: shade(3.0 / 32.0), rim: shade(0.0), border: shade(0.0), thick: false, glow: 0.0 });
        }
        let (outer, inner) = (get("ob_size"), get("ib_size"));
        for (names, from, to) in [(["ob_r", "ob_g", "ob_b", "ob_a"], 1.0, 1.0 - outer), (["ib_r", "ib_g", "ib_b", "ib_a"], 1.0 - outer, 1.0 - outer - inner)] {
            let tint = color(names.map(get), strength);
            if tint[3] > 0.001 {
                for [x, y] in [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0f32]] {
                    // One side: towards (x, y), and as far either way along the edge.
                    over.quad([(from, 1.0), (from, -1.0), (to, -1.0), (to, 1.0)].map(|(out, along)| [x * out - y * out * along, y * out + x * out * along]), tint);
                }
            }
        }
    }
}

/// The preset that plays, and the one before while it fades out.
pub struct Show {
    stage: Stage,
    ears: Ears,
    now: Running,
    before: Option<Running>,
    /// How far the new one has come in, from 0 to 1.
    blend: f32,
    /// Whether the new one has drawn anything yet. Some never do without their shaders.
    pub seen: bool,
    seed: u64,
    /// The latest frame, and how the one before looked.
    frame: Arc<Frame>,
    last_look: Look,
    /// How much of the latest frame is still to come, and how long each lasts, in seconds.
    ahead: f64,
    lasts: f64,
}

impl std::fmt::Debug for Show {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Show at {:.1} s", self.ears.inputs[0])
    }
}

impl Show {
    pub fn new(preset: &Preset, seed: u64) -> Self {
        let mut inputs = [1.0; 16];
        inputs[..4].copy_from_slice(&[0.0, RATE, 0.0, 0.0]);
        let now = Running::new(preset, seed, &inputs);
        let ears = Ears { inputs, waves: Default::default(), spectrum: None };
        let mut show = Self { stage: Stage::default(), ears, now, before: None, blend: 1.0, seen: false, seed, frame: Arc::default(), last_look: Look::default(), ahead: 0.0, lasts: 1.0 / RATE };
        show.ears.listen(&[]);
        show.tune_in(preset);
        show
    }

    /// Fades over to another preset.
    pub fn change(&mut self, preset: &Preset) {
        self.seed = self.seed.wrapping_add(1);
        let now = Running::new(preset, self.seed, &self.ears.inputs);
        self.before = Some(std::mem::replace(&mut self.now, now));
        (self.blend, self.seen) = (0.0, false);
        self.tune_in(preset);
    }

    /// Gives the preset that came last its shaders, which `Program::new` made of it.
    /// Until then it does without.
    pub fn dress(&mut self, program: Arc<Program>) {
        self.now.program = Some(program);
    }

    /// Whether one preset is still turning into the next.
    pub fn fading(&self) -> bool {
        self.before.is_some()
    }

    /// Only measures pitches if some wave draws them.
    fn tune_in(&mut self, preset: &Preset) {
        let place = WAVE.iter().position(|(_, name, _)| *name == "@spectrum").unwrap_or(0);
        if self.ears.spectrum.is_none() && preset.waves.iter().any(|wave| wave.values[place] != 0.0) {
            self.ears.spectrum = Some(Spectrum::new());
        }
    }

    /// The next picture, `seconds` after the last; none if that one stays.
    /// Without a `sound` it still hears the last one.
    pub fn step(&mut self, seconds: f64, size: [u32; 2], sound: Option<&Sound>) -> Option<Picture> {
        if seconds <= 0.0 {
            return None;
        }
        // If about a whole number of pictures go into a frame, exactly that
        // many do, so that each moves as far as the next.
        let part = (seconds * RATE).min(1.0);
        let even = 1.0 / (1.0 / part).round();
        let in_step = (part / even - 1.0).abs() < 0.1;
        let share = if in_step { even } else { part };
        self.lasts += (seconds / share - self.lasts) * 0.1;
        self.ahead -= share;
        let new = self.ahead < -0.01;
        if new {
            self.next_frame(size, sound);
            self.ahead = if in_step { 1.0 - share } else { self.ahead + 1.0 };
        }
        let (frame, mut look) = (self.frame.clone(), self.frame.look);
        let decay = look[0][0];
        if frame.whole {
            return new.then_some(Picture { size, frame, look, share: 1.0, along: 1.0, decay });
        }
        let (share, along) = (share as f32, (1.0 - self.ahead as f32).min(1.0));
        // An echo that turned over has no place in between.
        if self.last_look[1][3] == look[1][3] {
            look = blend(&self.last_look, &look, along);
        }
        look[0][0] = decay.powf(share);
        Some(Picture { size, frame, look, share, along, decay })
    }

    /// Runs the code for another frame.
    fn next_frame(&mut self, size: [u32; 2], sound: Option<&Sound>) {
        self.stage.resize(size);
        if let Some(sound) = sound {
            for (inputs, energy) in self.ears.inputs[4..].chunks_mut(3).zip([sound.energy, sound.energy_att]) {
                let least = LEAST * energy.iter().copied().fold(0.0, f32::max).min(1.0);
                for (input, energy) in inputs.iter_mut().zip(energy) {
                    *input = energy.max(least).into();
                }
            }
            self.ears.listen(sound.wave);
        }
        let [time, _, count, ..] = self.ears.inputs;
        let time = time + self.lasts;
        self.ears.inputs[..3].copy_from_slice(&[time, 1.0 / self.lasts, count + 1.0]);
        let [wide, tall] = self.stage.aspect.map(f64::from);
        self.ears.inputs[10..].copy_from_slice(&[48.0, 36.0, size[0].into(), size[1].into(), 1.0 / wide, 1.0 / tall]);
        self.blend = if self.before.is_some() { self.blend + self.lasts as f32 / FADE } else { 1.0 };
        if self.blend >= 1.0 {
            self.before = None;
        }
        let mix = 0.5 - 0.5 * (self.blend.clamp(0.0, 1.0) * std::f32::consts::PI).cos();

        let mut frame = Frame::default();
        let mut meshes = [Vec::new(), Vec::new()];
        let blurs = match &self.before {
            Some(before) => {
                let (before, now) = (before.blurs(), self.now.blurs());
                std::array::from_fn(|i| std::array::from_fn(|k| before[i][k] + (now[i][k] - before[i][k]) * mix))
            }
            None => self.now.blurs(),
        };
        let shaded = self.now.program.is_some() || self.before.as_ref().is_some_and(|before| before.program.is_some());
        let (mut looks, mut from) = (Vec::new(), [0, 0]);
        for ((running, strength), mesh) in self.before.iter_mut().map(|old| (old, 1.0 - mix)).chain([(&mut self.now, mix)]).zip(&mut meshes) {
            let inputs = running.frame(&self.ears);
            looks.push(running.look(time));
            if shaded {
                let values = running.values(&self.stage, &inputs, &blurs);
                frame.passes.push(Pass { program: running.program.clone(), values });
            }
            from = [&frame.under, &frame.over].map(|drawing| drawing.vertices.len());
            running.arrows(&self.stage, &self.frame.mesh, strength, &mut frame.under);
            running.bend(&self.stage, time, mesh);
            running.draw(&self.stage, &self.ears, &inputs, strength, &mut frame.over);
        }
        let drawn = frame.under.vertices[from[0]..].iter().chain(&frame.over.vertices[from[1]..]);
        self.seen = self.seen || self.now.program.is_some() || drawn.into_iter().any(|[_, _, _, _, r, g, b, a, edge, ..]| *edge != PRINTED && a * r.max(*g).max(*b) > 0.0);
        let [old, new] = meshes;
        (frame.mesh, frame.look) = match looks[..] {
            [before, now] => (old.iter().zip(&new).map(|(a, b)| std::array::from_fn(|k| a[k] + (b[k] - a[k]) * mix)).collect(), blend(&before, &now, mix)),
            _ => (old, looks[0]),
        };
        // A picture made of copies of itself belongs to whole frames, too.
        // So do shaders, which take whole steps.
        frame.whole = bends(&mut frame.mesh) || frame.over.copied > 0.1 || shaded;
        frame.mix = mix;
        frame.under.follow(&self.frame.under);
        frame.over.follow(&self.frame.over);
        self.last_look = if self.frame.mesh.is_empty() { frame.look } else { self.frame.look };
        self.frame = Arc::new(frame);
    }
}

fn blend(before: &Look, now: &Look, mix: f32) -> Look {
    let mut look: Look = std::array::from_fn(|i| std::array::from_fn(|k| before[i][k] + (now[i][k] - before[i][k]) * mix));
    // An echo can't turn from one way up to another, so it goes and comes back.
    if before[1][3] != now[1][3] {
        look[1][3] = if mix < 0.5 { before[1][3] } else { now[1][3] };
        look[1][2] *= (mix * 2.0 - 1.0).abs();
    }
    look
}

#[cfg(test)]
mod tests {
    use super::super::draw::Vertex;
    use super::*;

    const SIZE: [u32; 2] = [640, 400];
    /// Nothing moves and nothing is drawn, but for what a test adds.
    const STILL: &str = "warp=0\nfWaveAlpha=0\nfDecay=1\n";

    fn show(text: &str) -> Show {
        Show::new(&Preset::read(format!("{STILL}{text}").as_bytes()).unwrap(), 1)
    }

    fn picture(show: &mut Show, seconds: f64, wave: &[f32]) -> Option<Picture> {
        show.step(seconds, SIZE, Some(&Sound { energy: [2.0, 1.0, 0.5], energy_att: [1.5, 1.0, 0.7], wave }))
    }

    /// A whole frame in one step.
    fn step(show: &mut Show, wave: &[f32]) -> Arc<Frame> {
        picture(show, 1.0 / RATE, wave).unwrap().frame
    }

    /// Where the corner that far right and down takes its colour from. The grid starts at the bottom.
    fn from(frame: &Frame, column: usize, row: usize) -> [f32; 2] {
        let [u, v, ..] = frame.mesh[(ROWS - row) * (COLUMNS + 1) + column];
        [u, v]
    }

    fn near(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4
    }

    fn middle(vertices: &[Vertex]) -> [f32; 2] {
        [0, 1].map(|k| vertices.iter().map(|v| v[k]).sum::<f32>() / vertices.len() as f32)
    }

    #[test]
    fn shaders_get_what_they_read_and_take_whole_frames() {
        let preset = |text: &str| Preset::read(format!("{STILL}{text}").as_bytes()).unwrap();
        let shaded = preset("b1n=0.2\nper_frame_1=q6=time+bass;\ncomp_1=`shader_body { ret = rot_s1[0] + GetBlur2(uv); }");
        let mut show = Show::new(&shaded, 1);
        assert!(step(&mut show, &[]).passes.is_empty(), "not without shaders that are ready");
        show.dress(Arc::new(Program::new(&shaded).unwrap()));
        let counts = [(); 8].map(|()| picture(&mut show, 0.25 / RATE, &[]).map(|picture| picture.share));
        assert_eq!(counts.iter().flatten().collect::<Vec<_>>(), [&1.0; 2], "a picture for every whole frame");
        let frame = step(&mut show, &[]);
        let [pass] = &frame.passes[..] else { panic!("one preset, one pass") };
        let values = &pass.values;
        assert!(pass.program.as_ref().unwrap().rotations() && pass.program.as_ref().unwrap().blurs() == 2);
        assert_eq!((values[1][0], values[3], values[4][..2].to_vec()), (2.0, [1.0, 0.625, 1.0, 1.6], vec![640.0, 400.0]));
        assert!((values[12][1] - values[0][0] - 2.0).abs() < 1e-3 && values[23][0] == 0.2, "q6 and the least of the first blur");
        let [a, b, ..] = values[ROTATIONS..] else { panic!() };
        let dot = |a: [f32; 4], b: [f32; 4]| (0..3).map(|i| a[i] * b[i]).sum::<f32>();
        assert!((dot(a, a) - 1.0).abs() < 1e-5 && dot(a, b).abs() < 1e-5, "a rotation");
        // The next one has none: both are drawn while one turns into the other.
        show.change(&preset(""));
        let frame = step(&mut show, &[]);
        assert_eq!(frame.passes.iter().map(|pass| pass.program.is_some()).collect::<Vec<_>>(), [true, false]);
        while show.fading() {
            step(&mut show, &[]);
        }
        assert!(step(&mut show, &[]).passes.is_empty());
    }

    #[test]
    fn a_still_picture_stays_where_it_is_and_empty() {
        let frame = step(&mut show(""), &[]);
        for (column, row) in (0..=ROWS).flat_map(|row| (0..=COLUMNS).map(move |column| (column, row))) {
            assert!(near(from(&frame, column, row), [column as f32 / COLUMNS as f32, row as f32 / ROWS as f32]), "{column} {row}");
        }
        assert!(frame.under.vertices.is_empty() && frame.over.vertices.is_empty());
        assert_eq!(frame.look[0][0], 1.0);
    }

    #[test]
    fn the_picture_moves_the_way_presets_mean_it() {
        // To the right and up, as `y` runs down here. Both count in the longer side.
        assert!(near(from(&step(&mut show("dx=0.1\ndy=-0.2"), &[]), 24, 18), [0.4, 0.5 + 0.2 * 1.6]));
        // Twice as big, so its edge comes from half as far: around the middle, or stretched around `cx`.
        assert!(near(from(&step(&mut show("zoom=2\ncx=0.25"), &[]), 48, 18), [0.75, 0.5]));
        assert!(near(from(&step(&mut show("sx=2\ncx=0.25"), &[]), 48, 18), [0.625, 0.5]));
        // A quarter turn is one on the screen, however wide that is.
        let turned = from(&step(&mut show("rot=1.5707963"), &[]), 30, 18);
        assert!((turned[0] - 0.5).abs() < 1e-3 && ((turned[1] - 0.5).abs() - 6.0 / 48.0 * 1.6).abs() < 1e-3, "{turned:?}");
    }

    #[test]
    fn code_starts_from_the_presets_values_every_frame_and_keeps_its_own() {
        let mut show = show("dx=0.1\nper_frame_init_1=mine=1; q1=5; t1=4;\nper_frame_1=dx=dx+0.1; mine=mine+1; q2=mine; q1=q1+1; q3=q1;");
        for count in 1..4 {
            let frame = step(&mut show, &[]);
            assert!(near(from(&frame, 24, 18), [0.3, 0.5]));
            let part = &show.now.picture.part;
            assert_eq!(["q2", "q1", "q3", "t1", "frame"].map(|name| part.get(name)), [1.0 + count as f64, 6.0, 6.0, 4.0, count as f64]);
        }
    }

    #[test]
    fn each_corner_has_code_of_its_own_that_sees_where_it_is() {
        let frame = step(&mut show("per_frame_1=q1=0.1;\nper_pixel_1=dx=if(above(x,.5), q1, 0); dy=if(above(y,.5), .2, 0);"), &[]);
        assert!(near(from(&frame, 0, 0), [0.0, 0.0]));
        assert!(near(from(&frame, 48, 0), [0.9, 0.0]));
        assert!(near(from(&frame, 0, 36), [0.0, 1.0 - 0.2 * 1.6]));
    }

    #[test]
    fn shapes_come_in_copies_and_upright() {
        let frame = step(&mut show("per_frame_1=q1=.9;\nshapecode_0_enabled=1\nshapecode_0_sides=4\nshapecode_0_border_a=0\nshapecode_0_num_inst=3\nshape_0_per_frame1=x=.25*(instance+1); y=q1; r=1.5;"), &[]);
        let copies: Vec<_> = frame.over.vertices.chunks(9).collect();
        assert_eq!(copies.len(), 3);
        for (copy, x) in copies.iter().zip([-0.5, 0.0, 0.5]) {
            assert!(near(middle(copy), [x, 0.8]));
            // Colours run over, as they always did.
            assert!((copy[0][4] - 0.5).abs() < 0.01);
        }
    }

    #[test]
    fn a_wave_draws_the_sound_point_by_point() {
        let text = "wavecode_0_enabled=1\nwavecode_0_smoothing=0\nwave_0_init1=t1=.1;\nwave_0_per_frame1=t2=t1*2;\nwave_0_per_point1=x=sample; y=.5+t2+value1; r=sample;";
        let mut show = show(text);
        let tall = 1.6; // `y` counts in the width of the picture.
        let flat = step(&mut show, &[0.0; 576]);
        assert!(flat.over.vertices.iter().all(|v| (v[1] - 0.4 * tall).abs() < 0.01));
        assert!(flat.over.vertices[0][0] < -0.99 && flat.over.vertices.last().unwrap()[0] > 0.99);
        assert!(flat.over.vertices[0][4] < 0.01 && flat.over.vertices.last().unwrap()[4] > 0.99);
        let loud = step(&mut show, &[0.2; 576]);
        assert!(loud.over.vertices.iter().all(|v| (v[1] - (0.4 + 2.0 * 0.2 * 0.512) * tall).abs() < 0.01));
    }

    #[test]
    fn numbers_beside_a_shader_of_its_own_are_leftovers() {
        let look = |shader: &str| step(&mut show(&format!("fGammaAdj=8\nbDarken=1\n{shader}")), &[]).look;
        assert_eq!([look("")[0][0], look("")[1][0], look("")[2][1]], [1.0, 8.0, 1.0]);
        assert!(look("warp_1=`ret = 0;")[0][0] < 0.98 && look("warp_1=`ret = 0;")[1][0] == 8.0);
        assert!(look("comp_1=`ret = 0;")[0][0] == 1.0 && look("comp_1=`ret = 0;")[1][0] == 2.0 && look("comp_1=`ret = 0;")[2][1] == 0.0);
    }

    #[test]
    fn what_doesnt_play_is_only_quiet_while_something_does() {
        let hears = |energy| {
            let mut show = show("");
            show.step(1.0 / RATE, SIZE, Some(&Sound { energy, energy_att: energy, wave: &[] }));
            show.ears.inputs[4..10].iter().map(|v| *v as f32).collect::<Vec<_>>()
        };
        assert_eq!(hears([2.0, 1.0, 0.01]), [2.0, 1.0, 0.4].repeat(2));
        assert_eq!(hears([0.0, 0.5, 0.0]), [0.2, 0.5, 0.2].repeat(2));
        assert_eq!(hears([0.0; 3]), [0.0; 6]);
    }

    #[test]
    fn a_steady_tone_stands_still() {
        let mut show = show("");
        let tone = |from: usize| (0..576).map(|i| ((from + i) as f32 * std::f32::consts::TAU / 60.0).sin()).collect::<Vec<_>>();
        step(&mut show, &tone(0));
        let before = show.ears.waves[0].clone();
        for from in [17, 735, 1501] {
            step(&mut show, &tone(from));
            assert!(before.iter().zip(&show.ears.waves[0]).all(|(a, b)| (a - b).abs() < 1e-3), "{from}");
        }
    }

    #[test]
    fn pitches_are_only_measured_for_waves_that_draw_them() {
        assert!(show("wavecode_0_enabled=1").ears.spectrum.is_none());
        let mut show = show("wavecode_0_enabled=1\nwavecode_0_bspectrum=1");
        let tone: Vec<f32> = (0..576).map(|i| (i as f32 * std::f32::consts::TAU * 100.0 / 1024.0).sin()).collect();
        step(&mut show, &tone);
        let levels = &show.ears.spectrum.as_ref().unwrap().levels;
        let loudest = (0..levels.len()).max_by(|a, b| levels[*a].total_cmp(&levels[*b])).unwrap();
        assert!((98..=102).contains(&loudest), "{loudest}");
    }

    #[test]
    fn a_new_preset_fades_in_over_the_old_one() {
        let preset = |x: f32| Preset::read(format!("{STILL}shapecode_0_enabled=1\nshapecode_0_border_a=0\nfGammaAdj={x}\nnVideoEchoOrientation={x}\nfVideoEchoAlpha=1").as_bytes()).unwrap();
        let mut show = Show::new(&preset(1.0), 1);
        step(&mut show, &[]);
        show.change(&preset(2.0));
        let (mut last, mut frames) = (0.0, 0);
        while show.before.is_some() {
            let frame = step(&mut show, &[]);
            // The new shape is drawn last and starts with its middle.
            let strength = frame.over.vertices[frame.over.vertices.len() - 9][7];
            let [gamma, _, echo, turned] = frame.look[1];
            assert!(strength >= last && (1.0..=2.0).contains(&gamma));
            // An echo that has to turn over is gone while it does.
            assert!((strength - 0.5).abs() > 0.05 || echo < 0.11);
            assert_eq!(turned, if strength < 0.5 { 1.0 } else { 2.0 });
            (last, frames) = (strength, frames + 1);
        }
        assert!((70..80).contains(&frames), "{frames}");
        assert_eq!(step(&mut show, &[]).over.vertices.len(), 9);
    }

    #[test]
    fn the_code_runs_thirty_times_a_second_on_every_screen() {
        for (rate, frames) in [(30.0, 300.0), (60.0, 300.0), (72.0, 300.0), (120.0, 300.0), (144.0, 288.0), (20.0, 200.0)] {
            let mut show = show("");
            for n in 0..rate as usize * 10 {
                // The clock is never quite on time.
                picture(&mut show, (1.0 + 0.04 * (n as f64 * 2.1).sin()) / rate, &[]);
            }
            let [time, fps, count, ..] = show.ears.inputs;
            assert!((count - frames).abs() < 2.0 && (time - 10.0).abs() < 0.2 && (fps - frames / 10.0).abs() < 0.5, "{rate}: {count} frames in {time} s at {fps}");
        }
    }

    #[test]
    fn small_steps_get_to_the_same_place_as_one() {
        for motion in ["zoom=1.08", "rot=0.2", "dx=0.03\ndy=-0.02", "zoom=0.95\nrot=-0.1\nsx=1.03", "warp=2"] {
            let frame = step(&mut show(motion), &[]);
            assert!(!frame.whole);
            for (x, y) in [(0.3, 0.4), (0.6, 0.55), (0.45, 0.7)] {
                let all = source(&frame.mesh, x, y);
                for parts in [2, 4] {
                    // As the shader does it.
                    let share = 1.0 / parts as f32;
                    let part = |at: [f32; 2]| {
                        let of = |k: usize| frame.mesh.iter().map(|from| [from[k], from[k + 1], 0.0, 0.0]).collect::<Vec<_>>();
                        let ([u, v], bend) = (source(&of(0), at[0], 1.0 - at[1]), source(&of(2), at[0], 1.0 - at[1]));
                        [at[0] + (u - at[0]) * share - bend[0] * share * (1.0 - share) / 2.0, at[1] + (v - at[1]) * share - bend[1] * share * (1.0 - share) / 2.0]
                    };
                    let end = (0..parts).fold([x, 1.0 - y], |at, _| part(at));
                    assert!((end[0] - all[0]).hypot(end[1] - all[1]) < 0.002, "{motion} in {parts}: {end:?} instead of {all:?}");
                }
            }
        }
    }

    #[test]
    fn the_pictures_of_a_frame_fade_as_much_as_one() {
        for decay in [0.0f32, 0.5, 0.94, 1.0] {
            for parts in [1, 2, 4] {
                let mut show = show(&format!("per_frame_1=decay={decay};"));
                let left: Vec<_> = (0..parts * 3).filter_map(|_| picture(&mut show, 1.0 / RATE / f64::from(parts), &[])).map(|picture| (picture.look[0][0], picture.decay)).collect();
                let all: f32 = left.iter().map(|(now, _)| now).product();
                assert!((all - left[0].1.powi(3)).abs() < 1e-3 && (left[0].1 - decay).abs() < 0.005, "{decay} in {parts}: {left:?}");
            }
        }
    }

    #[test]
    fn what_is_drawn_glides_from_frame_to_frame() {
        let text = "shapecode_0_enabled=1\nshapecode_0_border_a=0\nper_frame_1=q1=.3+.1*frame; q2=frame;\nshape_0_per_frame1=x=q1; border_a=above(q2,2.5);";
        let mut show = show(text);
        let first = picture(&mut show, 1.0 / 60.0, &[]).unwrap();
        assert_eq!(first.along, 0.5);
        assert!(first.frame.over.vertices.iter().all(|v| v[..4] == v[10..]), "there was nothing before it");
        let second = picture(&mut show, 1.0 / 60.0, &[]).unwrap();
        assert!(Arc::ptr_eq(&first.frame, &second.frame) && second.along == 1.0);
        let next = step(&mut show, &[]);
        assert!(next.over.vertices.iter().all(|v| (v[0] - v[10] - 0.2).abs() < 1e-5 && v[1] == v[11]));
        // Other things are drawn now, so there's no telling what came from where.
        let other = step(&mut show, &[]);
        assert!(other.over.vertices.len() > next.over.vertices.len() && other.over.vertices.iter().all(|v| v[..4] == v[10..]));
    }

    #[test]
    fn a_picture_that_leaps_waits_for_the_whole_frame() {
        let copies = "shapecode_0_enabled=1\nshapecode_0_textured=1\nshapecode_0_rad=0.7";
        for text in ["rot=1.57", "zoom=-1", copies] {
            let mut show = show(text);
            let pictures: Vec<_> = (0..8).map(|_| picture(&mut show, 1.0 / 60.0, &[]).map(|picture| picture.share)).collect();
            assert_eq!(pictures, [Some(1.0), None].repeat(4), "{text}");
        }
    }

    #[test]
    fn a_preset_that_draws_nothing_is_noticed() {
        let seen = |show: &mut Show| {
            (0..10).for_each(|_| drop(step(show, &[])));
            show.seen
        };
        // It only shows the last picture again, and there is none.
        let mut show = show("shapecode_0_enabled=1\nshapecode_0_textured=1\nshapecode_0_border_a=0");
        assert!(!seen(&mut show));
        show.change(&Preset::read(format!("{STILL}ob_a=1\nob_r=1").as_bytes()).unwrap());
        assert!(seen(&mut show));
        show.change(&Preset::read(STILL.as_bytes()).unwrap());
        assert!(!seen(&mut show), "what the last one still draws doesn't count");
    }

    #[test]
    fn no_preset_brings_numbers_that_cannot_be_drawn() {
        let odd = ["0", "-1", "1e30", "-1e30", "0.00001", "7", "1/0", "1e300", "sin(1e308*1e308)"];
        let names: Vec<&str> = PICTURE.iter().chain(&SHAPE).chain(&WAVE).map(|(_, name, _)| *name).filter(|name| !name.starts_with('@')).collect();
        let mut dice = Machine::new(5);
        for _ in 0..300 {
            let mut code = || (0..6).map(|_| format!("{}={};", names[(dice.chance() * names.len() as f64) as usize], odd[(dice.chance() * odd.len() as f64) as usize])).collect::<String>();
            let text = format!("mv_a=1\nfWaveAlpha=1\nper_frame_1={}\nper_pixel_1={}\nshapecode_0_enabled=1\nshape_0_per_frame1={}\nwavecode_0_enabled=1\nwave_0_per_frame1={}\nwave_0_per_point1={}", code(), code(), code(), code(), code());
            let mut show = show(&text);
            for _ in 0..3 {
                let frame = step(&mut show, &[0.3; 576]);
                assert!(frame.mesh.iter().flatten().chain(frame.look.iter().flatten()).chain([&frame.under, &frame.over].iter().flat_map(|drawing| drawing.vertices.iter().flatten())).all(|v| v.is_finite()), "{text}");
            }
        }
    }

    #[test]
    fn numbers_beyond_all_bounds_never_reach_the_drawing() {
        // Sets everything a preset can to one value.
        let wild = |value: &str| {
            let all = |names: &[&str]| names.iter().filter(|name| !name.starts_with('@') && **name != "samples").map(|name| format!("{name}={value};")).collect::<String>();
            let table = |table: &[Setting]| all(&table.iter().map(|(_, name, _)| *name).collect::<Vec<_>>());
            let (picture, wave, shape) = (table(&PICTURE), table(&WAVE), table(&SHAPE));
            format!("per_frame_1={picture}\nper_pixel_1={}\nwavecode_0_enabled=1\nwave_0_per_frame1={wave}\nwave_0_per_point1={}\nshapecode_0_enabled=1\nshape_0_per_frame1={shape}", all(&CORNER), all(&POINT))
        };
        let mut show = show("");
        for value in ["sin(1e308*1e308)", "1e300", "3e38", "-3e38"] {
            show.change(&Preset::read(wild(value).as_bytes()).unwrap());
            for _ in 0..3 {
                let Picture { frame, look, .. } = picture(&mut show, 1.0 / RATE, &[0.5; 576]).unwrap();
                assert!(look.iter().flatten().all(|v| v.is_finite()), "{value}: {look:?}");
                assert!(frame.mesh.iter().flatten().all(|v| v.is_finite()), "{value}");
                assert!(frame.under.vertices.iter().chain(&frame.over.vertices).flatten().all(|v| v.is_finite()), "{value}");
                assert!(!frame.over.vertices.is_empty());
            }
        }
    }
}
