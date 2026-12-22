//! The music of demo mode, which is never played, only shown: a made-up tune
//! that goes through the same ears as real music, so the visualisers move as
//! they would. Any part of it can be worked out by itself, so a seek costs
//! nothing.
use crate::live::Playhead;
use spotidwid_core::analysis::Moment;
use spotidwid_core::listen::SAMPLE_RATE;
use spotidwid_core::output::{Frame, Overheard, Ring};
use spotidwid_core::Core;
use std::cell::RefCell;
use std::f32::consts::TAU;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// 126 beats a minute, in samples.
const BEAT: usize = SAMPLE_RATE * 60 / 126;
const STEP: usize = BEAT / 4;
const BAR: usize = BEAT * 4;
/// How far ahead of what is heard the tune is worked out: a third of a
/// second, about what a real player has waiting.
const AHEAD: u64 = SAMPLE_RATE as u64 / 3;
/// The bass note and the chord of each bar, in Hz: A minor, F, C, G.
const CHORDS: [(f32, [f32; 3]); 4] = [(55.0, [220.0, 261.63, 329.63]), (43.65, [174.61, 220.0, 261.63]), (65.41, [196.0, 261.63, 329.63]), (49.0, [196.0, 246.94, 293.66])];
/// The melody's sixteenths: which note of the chord, and how many octaves up.
const MELODY: [Option<(usize, u32)>; 16] = [
    Some((0, 2)),
    None,
    Some((2, 1)),
    Some((1, 2)),
    None,
    Some((2, 2)),
    Some((0, 2)),
    None,
    Some((1, 2)),
    None,
    Some((0, 3)),
    None,
    Some((2, 2)),
    Some((1, 2)),
    None,
    Some((2, 1)),
];

thread_local! {
    static TUNE: RefCell<Option<Tune>> = const { RefCell::new(None) };
}

/// What the ears make of the tune where the playhead is.
pub fn hear(core: &Core, playhead: &Playhead) -> Moment {
    if playhead.playing {
        TUNE.with_borrow_mut(|tune| tune.get_or_insert_with(|| Tune::heard_by(core)).play(playhead));
    }
    core.hear()
}

struct Tune {
    /// One turn of a sine.
    sine: Vec<f32>,
    /// A stroke of each drum, and how a plucked note dies away.
    kick: Vec<f32>,
    clap: Vec<f32>,
    hat: Vec<f32>,
    pluck: Vec<f32>,
    /// How loud the song playing is, for each tenth of a second, and how long it is.
    loud: Vec<f32>,
    end: u32,
    /// The next sample of the song to be played.
    next: u64,
    sound: Overheard,
}

/// `seconds` of something that depends on the time since its start.
fn stroke(seconds: f32, value: impl FnMut(f32) -> f32) -> Vec<f32> {
    (0..(seconds * SAMPLE_RATE as f32) as usize).map(|i| i as f32 / SAMPLE_RATE as f32).map(value).collect()
}

impl Tune {
    /// The visualisers of `core` show what it plays.
    fn heard_by(core: &Core) -> Self {
        let ring = Arc::<Ring>::default();
        core.analyzer.listen_to(ring.clone());
        Self::new(Overheard::new(ring))
    }

    fn new(sound: Overheard) -> Self {
        let mut seed = 1u32;
        let mut noise = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32 * 2.0 - 1.0
        };
        // It drops from 160 to 48 Hz.
        let kick = stroke(0.3, |t| (TAU * (48.0 * t + 112.0 * 0.03 * (1.0 - (-t / 0.03).exp()))).sin() * (-t / 0.11).exp());
        let mut before = 0.0;
        let clap = stroke(0.2, |t| {
            before += (noise() - before) * 0.35;
            (before * 1.4 + 0.4 * (TAU * 190.0 * t).sin()) * (-t / 0.055).exp()
        });
        let mut last = 0.0;
        let hat = stroke(0.08, |t| {
            let now = noise();
            let sharp = now - std::mem::replace(&mut last, now);
            sharp * (-t / 0.018).exp()
        });
        Self {
            sine: (0..1024).map(|i| (TAU * i as f32 / 1024.0).sin()).collect(),
            kick,
            clap,
            hat,
            pluck: stroke(2.0 * STEP as f32 / SAMPLE_RATE as f32, |t| (t / 0.003).min(1.0) * (-t / 0.09).exp()),
            loud: Vec::new(),
            end: 0,
            next: 0,
            sound,
        }
    }

    /// Works out what comes next, as the player would.
    fn play(&mut self, playhead: &Playhead) {
        let time = Instant::now();
        let now = playhead.ms(time) as u64 * SAMPLE_RATE as u64 / 1000;
        if self.end != playhead.end {
            self.end = playhead.end;
            self.loud = super::waveform(playhead.end.min(3_600_000));
        }
        // Another song, a seek, or a pause.
        if !(now..=now + 2 * AHEAD).contains(&self.next) {
            self.next = now;
        }
        while self.next < now + AHEAD {
            let frames: Vec<Frame> = (self.next..self.next + 1024).map(|n| [self.sample(n as usize); 2]).collect();
            self.sound.give(&frames, time + Duration::from_secs_f64((self.next - now) as f64 / SAMPLE_RATE as f64));
            self.next += 1024;
        }
    }

    /// How loud the song is at a sample, 0..1.
    fn loudness(&self, n: usize) -> f32 {
        let tenth = SAMPLE_RATE / 10;
        let at = |i: usize| self.loud.get(i).copied().unwrap_or(0.0);
        let (a, b) = (at(n / tenth), at(n / tenth + 1));
        a + (b - a) * (n % tenth) as f32 / tenth as f32
    }

    /// A tone, by the turns it has made since the song began.
    fn tone(&self, n: usize, hz: f32) -> f32 {
        let turn = (hz / SAMPLE_RATE as f32 * u32::MAX as f32) as u32;
        self.sine[((n as u32).wrapping_mul(turn) >> 22) as usize]
    }

    fn sample(&self, n: usize) -> f32 {
        let loud = self.loudness(n);
        let of = |stroke: &[f32], since: usize| stroke.get(since).copied().unwrap_or(0.0);
        let (root, chord) = CHORDS[n / BAR % 4];
        let since_beat = n % BEAT;
        let mut out = 0.0;
        // The drums come in once the song is under way.
        if loud > 0.4 {
            out += 0.95 * of(&self.kick, since_beat);
            if n / BEAT % 2 == 1 {
                out += 0.5 * of(&self.clap, since_beat);
            }
            out += 0.16 * of(&self.hat, (n + BEAT / 2) % BEAT) + 0.07 * of(&self.hat, n % STEP);
        }
        // The rest makes way for the kick.
        let room = 0.35 + 0.65 * (since_beat as f32 / (BEAT / 2) as f32).min(1.0);
        out += room * 0.3 * (self.tone(n, root) + 0.6 * self.tone(n, root * 2.0) + 0.3 * self.tone(n, root * 3.0));
        for hz in chord {
            out += room * 0.05 * (self.tone(n, hz) + 0.5 * self.tone(n, hz * 2.0) + 0.25 * self.tone(n, hz * 4.0));
        }
        // Each plucked note rings into the next.
        let step = n % BAR / STEP;
        for back in 0..2 {
            if let Some((note, octaves)) = MELODY[(step + 16 - back) % 16] {
                let hz = chord[note] * f32::from(1u8 << octaves);
                let ring = of(&self.pluck, n % STEP + back * STEP);
                out += 0.13 * ring * (self.tone(n, hz) + 0.4 * self.tone(n, hz * 2.0) + 0.2 * self.tone(n, hz * 3.0));
            }
        }
        out * loud * 0.55
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tune_stays_within_bounds_and_has_a_beat() {
        let mut tune = Tune::new(Overheard::new(Arc::default()));
        tune.loud = vec![0.95; 200];
        let loudness = |from: usize| (from..from + STEP).map(|n| tune.sample(n).powi(2)).sum::<f32>() / STEP as f32;
        let mut most = 0.0f32;
        for n in 0..4 * BAR {
            most = most.max(tune.sample(n).abs());
        }
        assert!((0.4..1.0).contains(&most), "{most}");
        for beat in 0..16 {
            assert!(loudness(beat * BEAT) > 1.5 * loudness(beat * BEAT + 2 * STEP), "beat {beat}");
        }
        // After the song's end there's nothing.
        assert_eq!(tune.sample(21 * SAMPLE_RATE), 0.0);
    }
}
