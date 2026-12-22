//! What the visualisers show: it follows what is heard, smoothly.
//!
//! Every value moves by the time that has passed, not by the frame, so it
//! looks the same at 30, 60 or 144 pictures a second, only smoother.
use crate::listen::{Heard, BANDS, SCOPE};

/// How fast a bar follows, per second: up at once with the sound, down more gently.
const UP: f32 = 75.0;
const DOWN: f32 = 10.0;
/// Once the music has stopped they sink sooner, so that the window can rest.
const SETTLE: f32 = 14.0;
/// The peaks stay for this long, then fall faster and faster.
const PEAK_HOLD: f32 = 0.3;
const PEAK_FALL: f32 = 5.8;
/// Bands that make up the bass.
const BASS: usize = 10;
/// Below this nothing can be seen any more.
const REST: f32 = 0.002;
/// How quickly light that fills the window may swell, and ebb, in seconds: any
/// quicker and it flashes with every beat.
const SWELL: (f32, f32) = (0.3, 0.6);
/// How far behind the two trails are, in seconds.
const TRAIL: [f32; 2] = [0.09, 0.24];
/// The slow clock starts anew after an hour of loud music, where everything
/// that turns with it has come round.
pub const FLOW_ROUND: f32 = 3600.0;

pub struct Meters {
    /// How sensitive they are, as chosen: 1 is as heard, more lifts what's
    /// quiet and the middle, less holds them down. Full stays full.
    pub gain: f32,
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
    /// The levels, the bass and how loud all of it is, for light that fills the
    /// window: they swell and ebb, and no beat makes them jump.
    pub calm: [f32; BANDS],
    pub swell: f32,
    pub tide: f32,
    /// Bass, middle and treble against what's usual in the song (1).
    pub energy: [f32; 3],
    /// The levels as they were a moment ago, and a moment before that: what
    /// trails behind a liquid's surface.
    pub trail: [[f32; BANDS]; 2],
    /// Whether the song leans to the treble (up to 1) or the bass (down to -1)
    /// against what's usual in it, over a second or two.
    pub tilt: f32,
    /// A clock that only runs with the music, faster when it's loud: seconds
    /// of full level, up to [`FLOW_ROUND`]. Slow drifts follow it, so they
    /// stand still in silence.
    pub flow: f32,
    /// Something still moves. After the music has stopped, until all has settled.
    pub active: bool,
    speed: [f32; BANDS],
    held: [f32; BANDS],
    fall: [f32; BANDS],
}

impl Default for Meters {
    fn default() -> Self {
        Self {
            gain: 1.0,
            levels: [0.0; BANDS],
            peaks: [0.0; BANDS],
            scope: [0.0; SCOPE],
            level: 0.0,
            bass: 0.0,
            beat: 0.0,
            calm: [0.0; BANDS],
            swell: 0.0,
            tide: 0.0,
            energy: [0.0; 3],
            trail: [[0.0; BANDS]; 2],
            tilt: 0.0,
            flow: 0.0,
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

/// Moves `x` towards `to` as softly as light that fills the window has to.
fn swell(x: &mut f32, to: f32, dt: f32, ebb: f32) {
    near(x, to, dt, if to > *x { SWELL.0 } else { ebb });
}

/// The height `v` (0..1) shows at this `gain`: it never runs into the top.
fn lifted(v: f32, gain: f32) -> f32 {
    if gain == 1.0 { v } else { 1.0 - (1.0 - v.clamp(0.0, 1.0)).powf(gain) }
}

impl Meters {
    /// Moves on by `dt` seconds towards what is `heard`; towards silence without.
    pub fn step(&mut self, heard: Option<&Heard>, dt: f32) {
        let dt = dt.clamp(0.0, 0.25);
        let low = |levels: &[f32; BANDS]| levels[..BASS].iter().sum::<f32>() / BASS as f32;
        let bass = low(&self.levels);
        for i in 0..BANDS {
            let to = heard.map_or(0.0, |h| lifted(h.spectrum[i], self.gain));
            let (x, v) = (self.levels[i], &mut self.speed[i]);
            // A spring that never swings past where it's going. It turns round at once.
            let pull = if to > x { UP } else if heard.is_some() { DOWN } else { SETTLE };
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
            // Towards where the level was on the way, so that it's the same at any frame rate.
            for (trail, time) in self.trail.iter_mut().zip(TRAIL) {
                near(&mut trail[i], (x + self.levels[i]) / 2.0, dt, time);
            }
        }
        // When the music stops it settles sooner, so that the window can rest.
        let ebb = if heard.is_none_or(|h| h.level <= 0.0) { SWELL.0 } else { SWELL.1 };
        for (calm, level) in self.calm.iter_mut().zip(self.levels) {
            swell(calm, level, dt, ebb);
        }
        swell(&mut self.swell, low(&self.levels), dt, ebb);
        swell(&mut self.tide, self.level, dt, ebb);
        for (i, p) in self.scope.iter_mut().enumerate() {
            match heard {
                Some(h) => near(p, lifted(h.scope[i].abs(), self.gain).copysign(h.scope[i]), dt, 0.012),
                None => near(p, 0.0, dt, 0.08),
            }
        }
        near(&mut self.level, heard.map_or(0.0, |h| lifted(h.level, self.gain)), dt, 0.08);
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
        let lean = heard.map_or(0.0, |h| ((h.energy_att[2] - h.energy_att[0]) * 0.8).clamp(-1.0, 1.0));
        near(&mut self.tilt, lean, dt, 1.4);
        self.flow = (self.flow + dt * self.level) % FLOW_ROUND;
        let moving = |v: &f32| v.abs() > REST;
        let trails = self.trail.iter().flatten();
        self.active = self.levels.iter().chain(&self.peaks).chain(trails).chain(&self.scope).chain(&self.calm).chain([&self.level, &self.bass, &self.beat, &self.swell, &self.tide]).any(moving);
        if !self.active {
            // The slow clock stays, so nothing jumps when the music comes back.
            *self = Self { gain: self.gain, flow: self.flow, ..Self::default() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loud() -> Heard {
        Heard { spectrum: [0.8; BANDS], scope: [0.5; SCOPE], level: 0.9, energy: [1.5; 3], energy_att: [1.5; 3], beat: 0.7 }
    }

    #[test]
    fn more_sensitive_stands_higher_and_never_runs_into_the_top() {
        let quiet = Heard { spectrum: [0.3; BANDS], level: 0.3, ..loud() };
        let at = |gain: f32, heard: &Heard| {
            let mut m = Meters { gain, ..Meters::default() };
            (0..60).for_each(|_| m.step(Some(heard), 1.0 / 30.0));
            assert!((m.calm[3] - m.levels[3]).abs() < 0.1 && m.scope[0] <= 1.0);
            m.levels[3]
        };
        assert!((at(1.0, &quiet) - 0.3).abs() < 0.01);
        assert!(at(4.0, &quiet) > 0.7 && at(4.0, &loud()) < 1.0 && at(4.0, &loud()) > at(4.0, &quiet));
        assert!(at(0.25, &quiet) < 0.1);
        // The choice outlasts the silence.
        let mut m = Meters { gain: 4.0, ..Meters::default() };
        m.step(None, 0.1);
        assert_eq!((m.gain, m.active), (4.0, false));
    }

    /// 126 loud beats a minute with silence between them.
    #[test]
    fn what_fills_the_window_never_flashes() {
        let mut m = Meters::default();
        let (mut most, mut loud_most) = (0.0f32, 0.0f32);
        for frame in 0..360 {
            let beat = Heard { ..loud() };
            let (before, loud_before) = ([m.swell, m.tide, m.calm[3]], m.bass);
            m.step((frame % 14 < 5).then_some(&beat), 1.0 / 30.0);
            for (was, is) in before.into_iter().zip([m.swell, m.tide, m.calm[3]]) {
                most = most.max((is - was).abs());
            }
            loud_most = loud_most.max((m.bass - loud_before).abs());
        }
        assert!(most < 0.12 && loud_most > 2.0 * most, "{most} {loud_most}");
        assert!(m.swell > 0.1, "it still moves: {}", m.swell);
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
            assert!(!far(slow.trail[0][3], fast.trail[0][3]) && !far(slow.trail[1][3], fast.trail[1][3]) && !far(slow.flow, fast.flow), "{after} s: trails");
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
        // What trails comes after, the second later than the first.
        let m = run(60, 0.3);
        assert!(m.levels[0] < m.trail[0][0] && m.trail[0][0] < m.trail[1][0], "{} {} {}", m.levels[0], m.trail[0][0], m.trail[1][0]);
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
        assert!(!m.active && m.levels == [0.0; BANDS] && m.peaks == [0.0; BANDS] && m.beat == 0.0 && m.trail == [[0.0; BANDS]; 2]);
        // The slow clock stands where the music left it.
        assert!(m.flow > 0.3 && m.flow == run(60, 3.0).flow, "{}", m.flow);
        // However long the last frame took.
        let mut m = run(60, 0.0);
        m.step(None, 100.0);
        assert!(m.levels.iter().all(|v| (0.0..=1.0).contains(v)) && m.peaks[0] <= 0.8);
    }
}
