//! What the visualisers show: it follows what is heard, smoothly.
//!
//! Every value moves by the time that has passed, not by the frame, so it
//! looks the same at 30, 60 or 144 pictures a second, only smoother.
use crate::listen::{Heard, BANDS, SCOPE};

/// How fast a bar follows, per second: up at once with the sound, down more gently.
const UP: f32 = 75.0;
const DOWN: f32 = 14.0;
/// The peaks stay for this long, then fall faster and faster.
const PEAK_HOLD: f32 = 0.3;
const PEAK_FALL: f32 = 5.8;
/// Bands that make up the bass.
const BASS: usize = 10;
/// Below this nothing can be seen any more.
const REST: f32 = 0.002;

pub struct Meters {
    /// How loud each pitch is, 0..1.
    pub levels: [f32; BANDS],
    /// Where each was highest lately.
    pub peaks: [f32; BANDS],
    /// The wave, -1..1.
    pub scope: [f32; SCOPE],
    /// How loud all of it is, 0..1.
    pub level: f32,
    /// How loud the bass is, 0..1: it swells quickly and ebbs slowly.
    pub bass: f32,
    /// The light of the last beat, 0..1.
    pub beat: f32,
    /// Bass, middle and treble against what's usual in the song (1).
    pub energy: [f32; 3],
    /// Something still moves. After the music has stopped, until all has settled.
    pub active: bool,
    speed: [f32; BANDS],
    held: [f32; BANDS],
    fall: [f32; BANDS],
}

impl Default for Meters {
    fn default() -> Self {
        Self {
            levels: [0.0; BANDS],
            peaks: [0.0; BANDS],
            scope: [0.0; SCOPE],
            level: 0.0,
            bass: 0.0,
            beat: 0.0,
            energy: [0.0; 3],
            active: false,
            speed: [0.0; BANDS],
            held: [0.0; BANDS],
            fall: [0.0; BANDS],
        }
    }
}

/// Moves `x` towards `to`: two thirds of the way in `time` seconds.
fn near(x: &mut f32, to: f32, dt: f32, time: f32) {
    *x = to + (*x - to) * (-dt / time).exp();
}

impl Meters {
    /// Moves on by `dt` seconds towards what is `heard`; towards silence without.
    pub fn step(&mut self, heard: Option<&Heard>, dt: f32) {
        let dt = dt.clamp(0.0, 0.25);
        let low = |levels: &[f32; BANDS]| levels[..BASS].iter().sum::<f32>() / BASS as f32;
        let bass = low(&self.levels);
        for i in 0..BANDS {
            let to = heard.map_or(0.0, |h| h.spectrum[i]);
            let (x, v) = (self.levels[i], &mut self.speed[i]);
            // A spring that never swings past where it's going. It turns round at once.
            let pull = if to > x { UP } else { DOWN };
            if (to - x) * *v < 0.0 {
                *v = 0.0;
            }
            let (off, left) = (x - to, (-pull * dt).exp());
            let way = (*v + pull * off) * dt;
            *v = (*v - pull * way) * left;
            self.levels[i] = (to + (off + way) * left).clamp(0.0, 1.0);

            if self.levels[i] >= self.peaks[i] {
                (self.peaks[i], self.held[i], self.fall[i]) = (self.levels[i], 0.0, 0.0);
            } else {
                let falling = (self.held[i] + dt - PEAK_HOLD).clamp(0.0, dt);
                self.held[i] += dt;
                self.peaks[i] = (self.peaks[i] - (self.fall[i] + 0.5 * PEAK_FALL * falling) * falling).max(self.levels[i]);
                self.fall[i] += PEAK_FALL * falling;
            }
        }
        for (i, p) in self.scope.iter_mut().enumerate() {
            match heard {
                Some(h) => near(p, h.scope[i], dt, 0.012),
                None => near(p, 0.0, dt, 0.08),
            }
        }
        near(&mut self.level, heard.map_or(0.0, |h| h.level), dt, 0.08);
        let bass = (bass + low(&self.levels)) / 2.0;
        let time = if bass > self.bass { 0.03 } else { 0.18 };
        near(&mut self.bass, bass, dt, time);
        for i in 0..3 {
            near(&mut self.energy[i], heard.map_or(0.0, |h| h.energy_att[i]), dt, 0.03);
        }
        match heard {
            // It has its own rise and fall.
            Some(h) => self.beat = h.beat,
            None => near(&mut self.beat, 0.0, dt, 0.19),
        }
        let moving = |v: &f32| v.abs() > REST;
        self.active = self.levels.iter().chain(&self.peaks).chain(&self.scope).chain([&self.level, &self.bass, &self.beat]).any(moving);
        if !self.active {
            *self = Self::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loud() -> Heard {
        Heard { spectrum: [0.8; BANDS], scope: [0.5; SCOPE], level: 0.9, energy: [1.5; 3], energy_att: [1.5; 3], beat: 0.7 }
    }

    /// Half a second of music, then `after` seconds of silence.
    fn run(fps: u32, after: f32) -> Meters {
        let mut m = Meters::default();
        for _ in 0..fps / 2 {
            m.step(Some(&loud()), 1.0 / fps as f32);
        }
        for _ in 0..(after * fps as f32).round() as u32 {
            m.step(None, 1.0 / fps as f32);
        }
        m
    }

    #[test]
    fn they_look_the_same_at_any_frame_rate() {
        for after in [0.0, 0.1, 0.3, 0.5] {
            let (slow, fast) = (run(30, after), run(240, after));
            let far = |a: f32, b: f32| (a - b).abs() > 0.02;
            assert!(!far(slow.levels[3], fast.levels[3]), "{after} s: level {} {}", slow.levels[3], fast.levels[3]);
            assert!(!far(slow.peaks[3], fast.peaks[3]), "{after} s: peak {} {}", slow.peaks[3], fast.peaks[3]);
            assert!(!far(slow.bass, fast.bass), "{after} s: bass {} {}", slow.bass, fast.bass);
            assert!(!far(slow.level, fast.level) && !far(slow.scope[9], fast.scope[9]), "{after} s");
        }
    }

    #[test]
    fn bars_jump_up_and_sink_and_peaks_wait() {
        let mut m = Meters::default();
        m.step(Some(&loud()), 0.05);
        assert!(m.levels[0] > 0.6 && m.levels[0] <= 0.8, "{}", m.levels[0]);
        assert_eq!((m.beat, m.active), (0.7, true));
        let m = run(60, 0.2);
        assert!(m.levels[0] < 0.4 && m.peaks[0] > 0.79, "{} {}", m.levels[0], m.peaks[0]);
        assert!(run(60, 0.6).peaks[0] < 0.6);
        // A hit while they still sink: up again at once.
        let mut m = run(60, 0.1);
        let low = m.levels[0];
        m.step(Some(&loud()), 1.0 / 60.0);
        assert!(m.levels[0] > low + 0.05, "{low} {}", m.levels[0]);
    }

    #[test]
    fn after_the_music_everything_comes_to_rest() {
        assert!(run(60, 0.5).active);
        let m = run(60, 2.0);
        assert!(!m.active && m.levels == [0.0; BANDS] && m.peaks == [0.0; BANDS] && m.beat == 0.0);
        // However long the last frame took.
        let mut m = run(60, 0.0);
        m.step(None, 100.0);
        assert!(m.levels.iter().all(|v| (0.0..=1.0).contains(v)) && m.peaks[0] <= 0.8);
    }
}
