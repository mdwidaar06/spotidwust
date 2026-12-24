//! Listens to the music for the visualisers: how loud each pitch is, how the
//! bass, the middle and the treble compare with what's usual in the song, the
//! wave itself, and when a beat falls.
//!
//! It knows nothing about files, clocks or speakers. [`Listener::hear`] gets
//! the sound around a moment and says what can be heard at that moment. As the
//! output is given its sound some time before it plays it, the samples after
//! the moment are usually known too: the windows sit centred on it, so nothing
//! lags behind the music.
use rustfft::{num_complex::Complex, Fft, FftPlanner};
use std::collections::VecDeque;
use std::sync::Arc;

pub const SAMPLE_RATE: usize = 44_100;
/// How many pitches the spectrum has, evenly spaced from `LOW` to `HIGH`:
/// about seven to an octave.
pub const BANDS: usize = 64;
const LOW: f32 = 40.0;
const HIGH: f32 = 16_000.0;
/// Points on the oscilloscope's line, each the mean of `SCOPE_STEP` samples.
pub const SCOPE: usize = 256;
const SCOPE_STEP: usize = 5;
/// How many points the scope may slide to find the same place in the wave again.
const SCOPE_SLACK: usize = 160;
/// The most `energy` can be: when all instruments come in after a quiet bar.
const MOST: f32 = 4.0;
/// Samples before the moment that `hear` looks at.
pub const BEFORE: usize = 4096 + HOP;
/// Samples after it. More of them are welcome: beats are found ahead of time.
pub const AFTER: usize = 4096;

/// A band this many dB below the song's loudest is at the bottom.
const RANGE: f32 = 52.0;
/// Bends the scale, so what's loud stands out from what's just there.
const BEND: f32 = 1.25;
/// The quietest a song's loudest band is taken for, in dB: silence stays silent.
const QUIETEST: f32 = -46.0;
/// Music gets softer towards the treble, by about this many dB per octave
/// above `LEVEL_FROM` Hz. Evened out, the whole width moves.
const TILT: f32 = 1.4;
const LEVEL_FROM: f32 = 160.0;

/// The player bar's spectrum, as Winamp's and Spotifast's (`vis.rs` there,
/// MIT): a bar for each semitone's worth of a short window's bins, as high as
/// the sound is strong, not as many dB. So a hit fills the bar and what's a
/// little softer stands clearly lower: that is what makes it leap about.
pub const COLUMNS: usize = 75;
/// The strength that fills a column. Winamp's is 15; the bar is low, so it stands a little higher.
const FULL: f32 = 12.0;
/// Lifts what's soft a little, so that there's life between the hits too.
const COLUMN_BEND: f32 = 0.75;
/// How loud a song's loudest pitch is taken to be there, in dB, at least: a quiet song leaps as high.
const COLUMNS_AT: f32 = -14.0;

/// What can be heard at a moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    /// How loud each pitch is, 0..1.
    pub spectrum: [f32; BANDS],
    /// How strong each of the player bar's columns is, 0..1.
    pub columns: [f32; COLUMNS],
    /// The wave around the moment, -1..1. It stays in step with itself, so a
    /// steady tone stands still.
    pub scope: [f32; SCOPE],
    /// How loud all of it is, 0..1.
    pub level: f32,
    /// Bass, middle and treble against what's usual in this song: 1 is as
    /// usual, 0 is silence, and a hit on a drum may reach 2 or 3.
    pub energy: [f32; 3],
    /// The same, evened out a little.
    pub energy_att: [f32; 3],
    /// The light of the last beat: up to 1 when it falls, then fading.
    pub beat: f32,
}

impl Default for Heard {
    fn default() -> Self {
        Self { spectrum: [0.0; BANDS], columns: [0.0; COLUMNS], scope: [0.0; SCOPE], level: 0.0, energy: [0.0; 3], energy_att: [0.0; 3], beat: 0.0 }
    }
}

/// A stretch of mono sound that starts `at` samples into the stream. Around it
/// there's silence.
#[derive(Clone, Copy)]
pub struct Sound<'a> {
    pub at: u64,
    pub samples: &'a [f32],
}

impl Sound<'_> {
    fn end(&self) -> u64 {
        self.at + self.samples.len() as u64
    }

    /// The samples from `from` on, as many as `out` holds.
    pub fn copy(&self, from: i64, out: &mut [f32]) {
        out.fill(0.0);
        let shift = from - self.at as i64;
        let (skip, first) = (shift.min(0).unsigned_abs() as usize, shift.max(0) as usize);
        if skip < out.len() && first < self.samples.len() {
            let n = (out.len() - skip).min(self.samples.len() - first);
            out[skip..skip + n].copy_from_slice(&self.samples[first..first + n]);
        }
    }
}

/// The pitch of band `i` of `n`, in Hz.
fn pitch(i: usize, n: usize) -> f32 {
    LOW * (HIGH / LOW).powf(i as f32 / (n - 1) as f32)
}

/// The bin where column `i` begins, of a window with 256 of them.
fn column(i: usize) -> f32 {
    let step = 255.0 / 2f32.powf(COLUMNS as f32 / 12.0);
    1.0 + (2f32.powf(i as f32 / 12.0) - 1.0) * step
}

/// The strength in `bins` from `from` to `to`, which may lie within one of them.
fn strength(bins: &[f32], from: f32, to: f32) -> f32 {
    let bin = |i: usize| bins.get(i).map_or(0.0, |p| p.sqrt());
    // Between two bins, a curve through them and the ones beside them.
    let at = |x: f32| {
        let (i, t) = (x as usize, x.fract());
        let (a, b, c, d) = (bin(i.saturating_sub(1)), bin(i), bin(i + 1), bin(i + 2));
        let (slope, bend) = (0.5 * (c - a), 1.5 * (b - c) + 0.5 * (d - a));
        ((bend * t + a - b + slope - bend) * t + slope) * t + b
    };
    let (first, last) = (from as usize, to as usize);
    if first == last {
        return at(from) * (to - from);
    }
    at(from) * (first as f32 + 1.0 - from) + (first + 1..last).map(bin).sum::<f32>() + at(last as f32) * (to - last as f32)
}

/// How alike two waves are. Eight sums side by side, for the processor's wide lanes.
fn alike(a: &[f32], b: &[f32]) -> f32 {
    let mut sums = [0.0f32; 8];
    for (a, b) in a.as_chunks::<8>().0.iter().zip(b.as_chunks::<8>().0) {
        for i in 0..8 {
            sums[i] += a[i] * b[i];
        }
    }
    sums.iter().sum()
}

/// How much of the way `x` is from `a` to `b`, eased at both ends.
pub(crate) fn ease(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn decibels(power: f32) -> f32 {
    10.0 * (power + 1e-12).log10()
}

/// How much of a step towards a target is left after `dt` seconds.
fn left_after(dt: f32, time: f32) -> f32 {
    (-dt / time).exp()
}

/// How loud a song gets, in dB: quick to notice that it got louder, slow to
/// forget it, so a quiet song fills the picture and its quiet parts stay quiet.
struct Loudest(f32);

impl Loudest {
    /// Where `db` is on a scale of `range` dB that ends at the loudest.
    fn place(&self, db: f32, range: f32) -> f32 {
        (1.0 + (db - self.0) / range).clamp(0.0, 1.0)
    }

    /// `since` is how long the music has been playing, in seconds.
    fn follow(&mut self, top: f32, dt: f32, since: f32) {
        let top = top.max(QUIETEST);
        self.0 = if since == 0.0 {
            self.0.max(top)
        } else if top > self.0 {
            top + (self.0 - top) * left_after(dt, if since < 1.0 { 0.03 } else { 0.4 })
        } else {
            (self.0 - 0.7 * dt).max(top)
        };
    }
}

/// One way of looking at the sound: a window of `size` points, each the mean
/// of `every` samples. A long window tells pitches apart, a short one tells
/// when something happened.
struct Lens {
    every: usize,
    window: Vec<f32>,
    fft: Arc<dyn Fft<f32>>,
    /// Hz from one bin to the next.
    step: f32,
    /// Scales a bin so that a tone of full volume adds up to 1.
    scale: f32,
    /// For each band, the first bin it hears and how much of that one and the next ones.
    bands: Vec<(usize, Vec<f32>)>,
    samples: Vec<f32>,
    buffer: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    /// The power in each bin.
    bins: Vec<f32>,
}

impl Lens {
    fn new(planner: &mut FftPlanner<f32>, size: usize, every: usize, bands: usize) -> Self {
        let window: Vec<f32> = (0..size).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * (i as f32 + 0.5) / size as f32).cos()).collect();
        let fft = planner.plan_fft_forward(size);
        let step = SAMPLE_RATE as f32 / (every * size) as f32;
        let half = size / 2;
        let bands = (0..bands)
            .map(|b| {
                let centre = pitch(b, bands);
                // To the neighbour's pitch, or as near as this window can tell.
                let reach = (pitch(b + 1, bands) - centre).max(2.0 * step);
                let first = (((centre - reach) / step).ceil().max(1.0) as usize).min(half - 1);
                let last = (((centre + reach) / step).floor() as usize).clamp(first, half - 1);
                (first, (first..=last).map(|k| (1.0 - (k as f32 * step - centre).abs() / reach).max(0.0)).collect())
            })
            .collect();
        Self {
            every,
            fft: fft.clone(),
            step,
            scale: 4.0 / (size as f32 * window.iter().map(|w| w * w).sum::<f32>()),
            window,
            bands,
            samples: vec![0.0; size * every],
            buffer: vec![Complex::default(); size],
            scratch: vec![Complex::default(); fft.get_inplace_scratch_len()],
            bins: vec![0.0; half],
        }
    }

    /// Looks at the sound around `centre`.
    fn look(&mut self, sound: Sound, centre: i64) {
        sound.copy(centre - self.samples.len() as i64 / 2, &mut self.samples);
        let mean = 1.0 / self.every as f32;
        for ((out, w), s) in self.buffer.iter_mut().zip(&self.window).zip(self.samples.chunks_exact(self.every)) {
            *out = Complex::new(s.iter().sum::<f32>() * mean * w, 0.0);
        }
        self.fft.process_with_scratch(&mut self.buffer, &mut self.scratch);
        for (p, c) in self.bins.iter_mut().zip(&self.buffer) {
            *p = c.norm_sqr() * self.scale;
        }
    }

    /// The power around band `b`'s pitch: 1 for a tone there at full volume.
    fn band(&self, b: usize) -> f32 {
        let (first, weights) = &self.bands[b];
        self.bins[*first..].iter().zip(weights).map(|(p, w)| p * w).sum()
    }

    /// All the power from `from` to `to` Hz.
    fn between(&self, from: f32, to: f32) -> f32 {
        let bin = |f: f32| ((f / self.step).round() as usize).clamp(1, self.bins.len());
        self.bins[bin(from)..bin(to)].iter().sum()
    }
}

/// Samples from one look for beats to the next: 10 ms.
const HOP: usize = SAMPLE_RATE / 100;
const HOPS_PER_SECOND: f32 = 100.0;
/// Pitches the beat finder listens to.
const BEAT_BANDS: usize = 24;
/// Hops on each side in which a beat has to be the strongest.
const NEIGHBOURS: usize = 5;
/// Beats closer than this, in hops, are one beat.
const APART: u64 = 20;
/// How long a beat takes to light up, and to fade to a third, in seconds.
const BEAT_RISE: f32 = 0.03;
const BEAT_FADE: f32 = 0.19;

/// Finds beats: moments when many pitches get louder at once, the low ones
/// counting most.
struct Beats {
    lens: Lens,
    weights: [f32; BEAT_BANDS],
    /// The bands' loudness one and two hops ago.
    before: [[f32; BEAT_BANDS]; 2],
    /// The hop to look at next: hop `n` is centred on sample `n * HOP`.
    next: u64,
    /// How much louder it got at each of the last hops, up to `next`.
    rises: VecDeque<f32>,
    /// The latest beats: at which hop, and how hard (0..1).
    found: VecDeque<(u64, f32)>,
    /// How big a rise a strong beat of this song makes.
    usual: f32,
}

impl Beats {
    fn new(planner: &mut FftPlanner<f32>) -> Self {
        let weights = std::array::from_fn(|b| {
            let f = pitch(b, BEAT_BANDS);
            if f < 170.0 {
                2.0
            } else if f < 5000.0 {
                1.0
            } else {
                0.4
            }
        });
        Self { lens: Lens::new(planner, 1024, 1, BEAT_BANDS), weights, before: [[0.0; BEAT_BANDS]; 2], next: 0, rises: VecDeque::new(), found: VecDeque::new(), usual: 0.0 }
    }

    /// Starts afresh at `now`, after a pause.
    fn restart(&mut self, now: u64) {
        self.next = now / HOP as u64;
        self.before = [[f32::MAX; BEAT_BANDS]; 2];
        self.rises.clear();
        self.found.clear();
    }

    /// Looks at everything new in `sound`. `loudest` is the power of the
    /// song's loudest band.
    fn listen(&mut self, sound: Sound, loudest: f32) {
        while (self.next + 2) * HOP as u64 <= sound.end() {
            self.lens.look(sound, (self.next * HOP as u64) as i64);
            let mut now = [0.0; BEAT_BANDS];
            for (b, v) in now.iter_mut().enumerate() {
                *v = (1.0 + 3.0 * (self.lens.band(b) / loudest).sqrt()).ln();
            }
            // Against the loudest of the neighbouring pitches: a gliding note isn't a beat.
            let old = &self.before[0];
            let rise = (0..BEAT_BANDS)
                .map(|b| {
                    let around = old[b.saturating_sub(1)..(b + 2).min(BEAT_BANDS)].iter().fold(0.0f32, |a, v| a.max(*v));
                    (now[b] - around).max(0.0) * self.weights[b]
                })
                .sum::<f32>();
            self.before = [self.before[1], now];
            self.rises.push_back(rise);
            if self.rises.len() > 2 * HOPS_PER_SECOND as usize {
                self.rises.pop_front();
            }
            self.next += 1;
            self.judge();
        }
    }

    /// Whether there was a beat `NEIGHBOURS` hops ago.
    fn judge(&mut self) {
        let Some(at) = self.rises.len().checked_sub(NEIGHBOURS + 1) else { return };
        let rise = self.rises[at];
        self.usual *= 1.0 - 1.0 / (12.0 * HOPS_PER_SECOND);
        let strongest = self.rises.iter().skip(at.saturating_sub(NEIGHBOURS)).all(|r| *r <= rise);
        if !strongest {
            return;
        }
        let from = at.saturating_sub(HOPS_PER_SECOND as usize);
        let mean = self.rises.iter().skip(from).take(at + 1 - from).sum::<f32>() / (at + 1 - from) as f32;
        if rise < 0.6 || rise < mean * 1.7 || rise < self.usual * 0.3 {
            return;
        }
        // What a strong beat is: a hard one counts at once, soft ones only slowly.
        self.usual += (rise - self.usual) * if rise > self.usual { 0.5 } else { 0.06 };
        let hop = self.next - 1 - NEIGHBOURS as u64;
        let hard = (0.85 * rise / self.usual).min(1.0);
        match self.found.back_mut() {
            // The harder of two that are too close.
            Some((last, was)) if hop < *last + APART => {
                if hard > *was * 1.3 {
                    (*last, *was) = (hop, hard);
                }
            }
            _ => self.found.push_back((hop, hard)),
        }
        if self.found.len() > 16 {
            self.found.pop_front();
        }
    }

    /// The light of the beats at sample `now`.
    fn light(&self, now: u64) -> f32 {
        self.found
            .iter()
            .map(|(hop, hard)| {
                let t = (now as f32 - (*hop * HOP as u64) as f32) / SAMPLE_RATE as f32;
                hard * if t < 0.0 { ease(-BEAT_RISE, 0.0, t) } else { left_after(t, BEAT_FADE) }
            })
            .fold(0.0, f32::max)
    }
}

pub struct Listener {
    /// From the longest window to the shortest.
    lenses: [Lens; 3],
    /// How much each band trusts each of them.
    trust: [[f32; 3]; BANDS],
    /// The bins between which each column lies.
    edges: [f32; COLUMNS + 1],
    /// What evens out each band, in dB.
    tilt: [f32; BANDS],
    beats: Beats,
    /// The moment heard last.
    last: Option<u64>,
    /// The song's loudest band lately, and all of it together.
    loudest: Loudest,
    loudest_all: Loudest,
    /// Bass, middle and treble: lately, and over some seconds.
    recent: [f32; 3],
    usual: [f32; 3],
    /// Seconds listened to since a pause.
    since: f32,
    /// What the scope showed, to find the same place in the wave again.
    shown: [f32; SCOPE],
}

impl Default for Listener {
    fn default() -> Self {
        let mut planner = FftPlanner::new();
        let trust = std::array::from_fn(|b| {
            let f = pitch(b, BANDS);
            // Two windows at a time: one knows the pitch, the other the moment.
            let long = 0.5 * (1.0 - ease(150.0, 900.0, f));
            let short = 0.5 * ease(1200.0, 4000.0, f);
            [long, 1.0 - long - short, short]
        });
        Self {
            lenses: [Lens::new(&mut planner, 2048, 4, BANDS), Lens::new(&mut planner, 2048, 1, BANDS), Lens::new(&mut planner, 512, 1, BANDS)],
            trust,
            edges: std::array::from_fn(column),
            tilt: std::array::from_fn(|b| TILT * (pitch(b, BANDS) / LEVEL_FROM).log2().max(0.0)),
            beats: Beats::new(&mut planner),
            last: None,
            loudest: Loudest(QUIETEST),
            loudest_all: Loudest(QUIETEST),
            recent: [0.0; 3],
            usual: [0.0; 3],
            since: 0.0,
            shown: [0.0; SCOPE],
        }
    }
}

impl Listener {
    /// What can be heard at sample `now` of the stream. `sound` reaches from
    /// `BEFORE` samples before it to at least `AFTER` after it, if the stream does.
    pub fn hear(&mut self, sound: Sound, now: u64) -> Heard {
        let dt = match self.last {
            Some(last) if now >= last && now - last < SAMPLE_RATE as u64 => (now - last) as f32 / SAMPLE_RATE as f32,
            _ => {
                self.beats.restart(now);
                self.since = 0.0;
                0.0
            }
        };
        self.last = Some(now);
        self.since += dt;
        for lens in &mut self.lenses {
            lens.look(sound, now as i64);
        }

        let mut spectrum: [f32; BANDS] = std::array::from_fn(|b| {
            let db: f32 = self.lenses.iter().zip(self.trust[b]).filter(|(_, t)| *t > 0.0).map(|(l, t)| t * decibels(l.band(b))).sum();
            db + self.tilt[b]
        });
        self.loudest.follow(spectrum.iter().copied().fold(QUIETEST, f32::max), dt, self.since);
        for v in &mut spectrum {
            *v = self.loudest.place(*v, RANGE).powf(BEND);
        }

        self.beats.listen(sound, 10f32.powf(self.loudest.0 / 10.0));

        // A tone of full volume is 128 strong in Winamp's window, and has a power of 0.67 in one bin of ours.
        let up = 128.0 / 0.667f32.sqrt() * 10f32.powf((COLUMNS_AT - self.loudest.0) / 20.0).clamp(1.0, 6.0) / FULL;
        let quick = &self.lenses[2].bins;
        let columns = std::array::from_fn(|i| (strength(quick, self.edges[i], self.edges[i + 1]) * up).clamp(0.0, 1.0).powf(COLUMN_BEND));

        let middle = &self.lenses[1];
        let whole = decibels(middle.between(30.0, 15_000.0));
        self.loudest_all.follow(whole, dt, self.since);
        let imm = [middle.between(30.0, 170.0), middle.between(170.0, 2200.0), middle.between(2200.0, 14_000.0)].map(f32::sqrt);
        let (mut energy, mut energy_att) = ([0.0; 3], [0.0; 3]);
        for i in 0..3 {
            let time = if imm[i] > self.recent[i] { 0.02 } else { 0.05 };
            self.recent[i] = imm[i] + (self.recent[i] - imm[i]) * left_after(dt, time);
            let time = if self.since < 2.0 { 0.4 } else { 4.0 };
            self.usual[i] = if self.usual[i] == 0.0 { imm[i] } else { imm[i] + (self.usual[i] - imm[i]) * left_after(dt, time) };
            // In (almost) silence nothing is much louder than usual.
            let usual = self.usual[i].max(1e-3);
            (energy[i], energy_att[i]) = ((imm[i] / usual).min(MOST), (self.recent[i] / usual).min(MOST));
        }

        Heard {
            spectrum,
            columns,
            scope: self.scope(sound, now),
            level: self.loudest_all.place(whole, 30.0),
            energy,
            energy_att,
            beat: self.beats.light(now),
        }
    }

    /// How much louder a quiet song's wave is drawn.
    pub fn gain(&self) -> f32 {
        10f32.powf((-10.0 - self.loudest.0) / 20.0).clamp(1.0, 8.0)
    }

    /// The wave around `now`, moved a little so that it lies over what was shown before.
    fn scope(&mut self, sound: Sound, now: u64) -> [f32; SCOPE] {
        let mut samples = [0.0; (SCOPE + SCOPE_SLACK) * SCOPE_STEP];
        sound.copy(now as i64 - samples.len() as i64 / 2, &mut samples);
        let gain = self.gain() / SCOPE_STEP as f32;
        let wave: [f32; SCOPE + SCOPE_SLACK] = std::array::from_fn(|i| samples[i * SCOPE_STEP..(i + 1) * SCOPE_STEP].iter().sum::<f32>() * gain);
        let score = |from: usize| alike(&self.shown, &wave[from..from + SCOPE]);
        let mut best = (SCOPE_SLACK / 2, score(SCOPE_SLACK / 2));
        for from in 0..=SCOPE_SLACK {
            let score = score(from);
            // The middle unless somewhere else is really better.
            if score > best.1 * 1.02 {
                best = (from, score);
            }
        }
        let out: [f32; SCOPE] = std::array::from_fn(|i| wave[best.0 + i].clamp(-1.0, 1.0));
        for (s, v) in self.shown.iter_mut().zip(&out) {
            *s = *s * 0.6 + v * 0.4;
        }
        // Something to hold on to at first: a wave that rises through the middle.
        if self.shown.iter().all(|v| v.abs() < 1e-3) {
            self.shown = std::array::from_fn(|i| 0.002 * (std::f32::consts::TAU * (i as f32 / SCOPE as f32 - 0.5) * 2.0).sin());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    /// Listens to `samples` 60 times a second and hands over each moment, in seconds.
    fn listen(samples: &[f32], mut seen: impl FnMut(f32, &Heard)) -> Listener {
        let mut listener = Listener::default();
        let end = samples.len() as u64;
        for now in (0..end).step_by(SAMPLE_RATE / 60) {
            let (from, to) = (now.saturating_sub(BEFORE as u64), (now + AFTER as u64).min(end));
            let heard = listener.hear(Sound { at: from, samples: &samples[from as usize..to as usize] }, now);
            seen(now as f32 / SAMPLE_RATE as f32, &heard);
        }
        listener
    }

    fn render(seconds: f32, wave: impl Fn(f32) -> f32) -> Vec<f32> {
        (0..(seconds * SAMPLE_RATE as f32) as usize).map(|i| wave(i as f32 / SAMPLE_RATE as f32)).collect()
    }

    /// A drum every half second, from 0.25 s on, over a soft chord.
    fn drums(t: f32) -> f32 {
        let chord = [220.0, 277.2, 329.6].iter().map(|f| (TAU * f * t).sin()).sum::<f32>() * 0.05;
        let hit = (t - 0.25).rem_euclid(0.5);
        let drum = if t < 0.25 { 0.0 } else { 0.6 * (TAU * (55.0 * hit - 4.0 * (-hit * 30.0).exp())).sin() * (-hit * 18.0).exp() };
        chord + drum
    }

    #[test]
    fn a_tone_stands_at_its_pitch() {
        for hz in [60.0, 440.0, 2500.0, 9000.0] {
            let mut last = Heard::default();
            listen(&render(1.0, |t| 0.3 * (TAU * hz * t).sin()), |t, heard| {
                if t < 0.8 {
                    last = heard.clone();
                }
            });
            let top = last.spectrum.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
            let off = (pitch(top, BANDS) / hz).log2().abs();
            assert!(off < 0.15 && last.spectrum[top] > 0.9, "{hz} Hz shows at {} Hz, {}", pitch(top, BANDS), last.spectrum[top]);
            // Two octaves away there's nothing.
            for (b, v) in last.spectrum.iter().enumerate() {
                assert!((pitch(b, BANDS) / hz).log2().abs() < 2.0 || *v < 0.1, "{hz} Hz: {v} at {} Hz", pitch(b, BANDS));
            }
        }
    }

    #[test]
    fn the_columns_leap_and_stand_apart() {
        // A strong tone, a softer one 12 dB below, and a faint one.
        let wave = |t: f32| 0.2 * (TAU * 700.0 * t).sin() + 0.05 * (TAU * 2400.0 * t).sin() + 0.004 * (TAU * 7000.0 * t).sin();
        let see = |volume: f32| {
            let mut last = Heard::default();
            listen(&render(1.0, |t| volume * wave(t)), |t, heard| if t < 0.8 { last = heard.clone() });
            last.columns
        };
        let columns = see(1.0);
        let near = |hz: f32| {
            let bin = hz * 512.0 / SAMPLE_RATE as f32;
            let i = (0..COLUMNS).find(|i| column(i + 1) > bin).unwrap();
            columns[i.saturating_sub(2)..(i + 3).min(COLUMNS)].iter().copied().fold(0.0, f32::max)
        };
        assert!(near(700.0) > 0.7 && (0.2..0.9).contains(&near(2400.0)) && near(7000.0) < 0.2, "{} {} {}", near(700.0), near(2400.0), near(7000.0));
        // A song four times as quiet looks the same, and silence is empty.
        assert!(see(0.5).iter().zip(see(0.125)).all(|(a, b)| (a - b).abs() < 0.05));
        assert_eq!(see(0.0), [0.0; COLUMNS]);
        // They lie side by side, from the lowest bin to the highest.
        assert!(column(0) == 1.0 && (column(COLUMNS) - 252.6).abs() < 3.0, "{}", column(COLUMNS));
    }

    #[test]
    fn a_quiet_song_moves_as_much_as_a_loud_one() {
        let see = |volume: f32| {
            let mut all = Vec::new();
            let listener = listen(&render(4.0, |t| volume * drums(t)), |t, heard| {
                if t > 2.0 {
                    all.push((heard.level, heard.beat, heard.energy[0]));
                }
            });
            (all, listener.gain())
        };
        let ((loud, a), (quiet, b)) = (see(1.0), see(0.1));
        for (l, q) in loud.iter().zip(&quiet) {
            assert!((l.0 - q.0).abs() < 0.1 && (l.1 - q.1).abs() < 0.1 && (l.2 - q.2).abs() < 0.2, "{l:?} {q:?}");
        }
        assert!(b > a, "the quiet one's wave is turned up: {b} {a}");
        // Silence is silence.
        listen(&vec![0.0; SAMPLE_RATE], |t, heard| assert!(heard.level == 0.0 && heard.beat == 0.0 && heard.spectrum.iter().all(|v| *v == 0.0), "{t}: {heard:?}"));
    }

    #[test]
    fn every_beat_lights_up_when_it_falls() {
        let mut light: Vec<(f32, f32, f32)> = Vec::new();
        listen(&render(8.0, drums), |t, heard| light.push((t, heard.beat, heard.energy[0])));
        let tops: Vec<f32> = light.windows(3).filter(|w| w[1].1 > 0.5 && w[1].1 >= w[0].1 && w[1].1 > w[2].1).map(|w| w[1].0).collect();
        // The first few seconds are for getting to know the song.
        let expected: Vec<f32> = (4..15).map(|i| 0.25 + 0.5 * i as f32).collect();
        let tops: Vec<f32> = tops.into_iter().filter(|t| *t > 2.1 && *t < 7.5).collect();
        assert_eq!(tops.len(), expected.len(), "{tops:?}");
        for (t, e) in tops.iter().zip(&expected) {
            assert!((t - e).abs() < 0.035, "a beat at {t}, not {e}");
        }
        // The bass swells with it, and both are gone before the next one.
        let at = |t: f32| light[(t * 60.0).round() as usize];
        for e in expected {
            assert!(at(e + 0.035).2 > 1.3 && at(e + 0.4).2 < 0.5 && at(e + 0.4).1 < 0.2, "{e}: {:?} {:?}", at(e + 0.035), at(e + 0.4));
        }
    }

    #[test]
    fn the_scope_holds_a_steady_tone_still() {
        let mut before: Option<[f32; SCOPE]> = None;
        listen(&render(1.5, |t| 0.3 * (TAU * 220.0 * t).sin() + 0.1 * (TAU * 440.0 * t).sin()), |t, heard| {
            if t > 0.5 && t < 1.4 {
                if let Some(before) = &before {
                    let (same, all) = (alike(before, &heard.scope), alike(&heard.scope, &heard.scope));
                    assert!(same > all * 0.95, "{t}: it slid away, {same} of {all}");
                }
                before = Some(heard.scope);
            }
        });
    }
}
