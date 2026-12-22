//! Changes the rate of the sound, for a device that runs at another one.
//!
//! Windows and Linux do that themselves, and well. On a Mac the only way to
//! have it done would switch the device over, for all other programs too.
use super::ring::Frame;
use crate::listen::SAMPLE_RATE;
use std::f64::consts::PI;

/// Frames before and after a moment that make up the sound at that moment.
const REACH: usize = 32;
const TAPS: usize = 2 * REACH;
/// Frames made at a time.
const CHUNK: usize = 256;

pub struct Resampler {
    /// A frame of the sound has this many places where a new one can lie,
    phases: usize,
    /// and from one new frame to the next it's this many places.
    step: usize,
    /// How much of each frame around it is heard at each of the places.
    taps: Vec<[f32; TAPS]>,
    /// The place of the next new frame.
    phase: usize,
    /// The frames around it, and some more to come.
    frames: Vec<Frame>,
    held: usize,
}

fn common(a: usize, b: usize) -> usize {
    if b == 0 { a } else { common(b, a % b) }
}

/// The Bessel function that Kaiser's window is made of.
fn bessel(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..40 {
        term *= (x / 2.0 / f64::from(k)).powi(2);
        sum += term;
    }
    sum
}

impl Resampler {
    pub fn new(rate: usize) -> Self {
        let common = common(SAMPLE_RATE, rate);
        let (phases, step) = (rate / common, SAMPLE_RATE / common);
        // What the slower of the two can hold, up to where nobody hears any more.
        let cut = 0.955 * rate.min(SAMPLE_RATE) as f64 / SAMPLE_RATE as f64;
        const SHARP: f64 = 7.5;
        let taps = (0..phases)
            .map(|phase| {
                let weights: [f64; TAPS] = std::array::from_fn(|i| {
                    let x = i as f64 - (REACH - 1) as f64 - phase as f64 / phases as f64;
                    let sinc = if x == 0.0 { 1.0 } else { (PI * x * cut).sin() / (PI * x * cut) };
                    let edge = (x / REACH as f64).clamp(-1.0, 1.0);
                    sinc * bessel(SHARP * (1.0 - edge * edge).sqrt())
                });
                let all: f64 = weights.iter().sum();
                weights.map(|w| (w / all) as f32)
            })
            .collect();
        let most = CHUNK * step / phases + TAPS + 2;
        Self { phases, step, taps, phase: 0, frames: vec![[0.0; 2]; most], held: REACH - 1 }
    }

    /// Fills `out`. `more` is asked for the frames that follow, and told how
    /// long after the first frame of `out` they are heard, in seconds.
    pub fn fill(&mut self, out: &mut [Frame], mut more: impl FnMut(&mut [Frame], f64)) {
        let rate = SAMPLE_RATE as f64 * self.phases as f64 / self.step as f64;
        for (c, out) in out.chunks_mut(CHUNK).enumerate() {
            let last = self.phase + (out.len() - 1) * self.step;
            let need = last / self.phases + TAPS;
            if need > self.held {
                let centre = (REACH - 1) as f64 + self.phase as f64 / self.phases as f64;
                let after = (c * CHUNK) as f64 / rate + (self.held as f64 - centre) / SAMPLE_RATE as f64;
                more(&mut self.frames[self.held..need], after);
                self.held = need;
            }
            let mut place = self.phase;
            for out in out.iter_mut() {
                let from = place / self.phases;
                *out = blend(&self.frames[from..from + TAPS], &self.taps[place % self.phases]);
                place += self.step;
            }
            let gone = place / self.phases;
            self.phase = place % self.phases;
            let gone = gone.min(self.held);
            self.frames.copy_within(gone..self.held, 0);
            self.held -= gone;
        }
    }
}

/// The frames, each as loud as its weight. Four at a time, for the processor's wide lanes.
fn blend(frames: &[Frame], weights: &[f32; TAPS]) -> Frame {
    let mut sums = [[0.0f32; 2]; 4];
    for (frames, weights) in frames.as_chunks::<4>().0.iter().zip(weights.as_chunks::<4>().0) {
        for i in 0..4 {
            sums[i][0] += frames[i][0] * weights[i];
            sums[i][1] += frames[i][1] * weights[i];
        }
    }
    sums.iter().fold([0.0; 2], |a, s| [a[0] + s[0], a[1] + s[1]])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tone through the converter: how loud it comes out, and how much is
    /// there that isn't the tone, both against what went in, in dB.
    fn tone(rate: usize, hz: f64, asked: usize) -> (f64, f64) {
        let mut resampler = Resampler::new(rate);
        let mut n = 0u64;
        let turn = std::f64::consts::TAU * hz / SAMPLE_RATE as f64;
        let mut out = vec![[0.0f32; 2]; rate];
        for part in out.chunks_mut(asked) {
            let start = n;
            resampler.fill(part, |frames, _| {
                for frame in frames {
                    *frame = [(turn * n as f64).sin() as f32, 0.25];
                    n += 1;
                }
            });
            assert!(n >= start);
        }
        // Compare with a perfect sine and cosine of that pitch.
        let from = rate / 4;
        let turn = std::f64::consts::TAU * hz / rate as f64;
        let (mut s, mut c, mut all) = (0.0, 0.0, 0.0);
        let count = (rate / 2) as f64;
        for (i, [left, right]) in out.iter().enumerate().skip(from).take(rate / 2) {
            let left = f64::from(*left);
            s += left * (turn * i as f64).sin() * 2.0 / count;
            c += left * (turn * i as f64).cos() * 2.0 / count;
            all += left * left / count;
            assert!((right - 0.25).abs() < 1e-5, "{right}");
        }
        let there = (s * s + c * c) / 2.0;
        (10.0 * (there * 2.0).log10(), 10.0 * ((all - there).abs().max(1e-14) * 2.0).log10())
    }

    #[test]
    fn tones_stay_as_they_are() {
        for rate in [48_000, 96_000, 88_200, 192_000] {
            for hz in [50.0, 1000.0, 10_000.0, 18_000.0] {
                let (loud, other) = tone(rate, hz, 512);
                assert!(loud.abs() < 0.1 && other < -75.0, "{hz} Hz at {rate}: {loud:.2} dB, {other:.0} dB of something else");
            }
        }
    }

    #[test]
    fn what_a_slow_device_cannot_play_is_left_out() {
        let (loud, other) = tone(16_000, 5000.0, 160);
        assert!(loud.abs() < 0.5 && other < -70.0, "{loud:.2} {other:.0}");
        // 12 kHz would come back as 4 kHz.
        let (_, other) = tone(16_000, 12_000.0, 160);
        assert!(other < -60.0, "{other:.0}");
    }

    #[test]
    fn it_asks_for_as_much_as_it_plays_and_knows_when_that_is_heard() {
        let mut resampler = Resampler::new(48_000);
        let (mut asked, mut played) = (0usize, 0usize);
        for size in [480, 1, 7, 1024, 333].iter().cycle().take(1000) {
            let mut out = vec![[0.0; 2]; *size];
            let before = played as f64 / 48_000.0;
            resampler.fill(&mut out, |frames, after| {
                // Frame `asked` of the sound is heard at its own time.
                let heard = before + after;
                assert!((heard - asked as f64 / 44_100.0).abs() < 1e-6, "{heard} {asked}");
                asked += frames.len();
            });
            played += size;
        }
        let ahead = asked as f64 / 44_100.0 - played as f64 / 48_000.0;
        assert!((0.0..0.001).contains(&ahead), "{ahead}");
    }
}
