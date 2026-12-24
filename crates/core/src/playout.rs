//! How far the sound given to the output has been played.
//!
//! The output takes sound well before it is heard: up to half a second waits in
//! its queue. Whatever goes with the music (the visualisers, the lyrics, the
//! position) has to know which of it is being heard now. librespot's output
//! doesn't say, but the way it takes the sound gives it away: it lets the
//! caller wait while more than `QUEUE` packets are in its queue. So when it
//! lets go after a wait, that many are left, and the first has just begun.
//!
//! The stream counts every sample since the start, and also the silence when
//! the output had nothing to play (a pause, a slow connection). So its time
//! never stands still or turns back.
use crate::listen::SAMPLE_RATE;
use std::collections::VecDeque;
use std::time::Instant;

const RATE: f64 = SAMPLE_RATE as f64;
/// Packets that wait in librespot's output (`RodioSink::write`).
const QUEUE: usize = 26;
/// How long the first of them has been playing by then: the output looks every
/// 10 ms, so half of that on average.
const BEGUN: f64 = 0.005 * RATE;
/// Further off than this, the reckoning is set right at once; otherwise little by little.
const FAR_OFF: f64 = 0.05 * RATE;

#[derive(Default)]
pub struct Playout {
    /// Samples given so far, and the silences between them.
    given: u64,
    /// The sample heard at that time. From there it runs on. `None` before the first sound.
    heard: Option<(f64, Instant)>,
    /// How long the latest packets are, as many as fit in the queue.
    packets: VecDeque<u64>,
}

impl Playout {
    pub fn given(&self) -> u64 {
        self.given
    }

    /// The sample heard at `now`. When all there was has been played it runs on: silence is heard.
    pub fn heard(&self, now: Instant) -> u64 {
        self.exactly(now) as u64
    }

    fn exactly(&self, now: Instant) -> f64 {
        self.heard.map_or(0.0, |(sample, at)| sample + now.saturating_duration_since(at).as_secs_f64() * RATE)
    }

    /// `samples` more are about to be given to the output. If it had run dry
    /// there was silence before them: that long, and `given` counts it too.
    pub fn give(&mut self, samples: usize, now: Instant) -> u64 {
        let silence = (self.exactly(now) - self.given as f64).max(0.0) as u64;
        if silence > 0 || self.heard.is_none() {
            self.given += silence;
            self.heard = Some((self.given as f64, now));
            self.packets.clear();
        }
        self.given += samples as u64;
        self.packets.push_back(samples as u64);
        if self.packets.len() > QUEUE {
            self.packets.pop_front();
        }
        silence
    }

    /// `samples` were just heard. A pause before them counts as silence, but
    /// not that some come a little early or late.
    pub fn live(&mut self, samples: usize, now: Instant) -> u64 {
        let gap = if self.heard.is_some() { self.exactly(now) - self.given as f64 } else { 0.0 };
        let silence = if gap > RATE / 4.0 { gap as u64 } else { 0 };
        self.given += silence + samples as u64;
        self.heard = Some(((self.given - samples as u64) as f64, now));
        self.packets.clear();
        silence
    }

    /// The output took the last packet only after a wait.
    pub fn waited(&mut self, now: Instant) {
        if self.packets.len() < QUEUE {
            return; // so few don't fill its queue: something else took long
        }
        let queued: u64 = self.packets.iter().sum();
        let should = (self.given - queued) as f64 + BEGUN;
        let heard = self.exactly(now);
        let off = should - heard;
        self.heard = Some((if off.abs() > FAR_OFF { should } else { heard + off * 0.1 }, now));
    }

    /// The output has just played the last of what it was given.
    pub fn ended(&mut self, now: Instant) {
        if self.heard.is_some() {
            self.heard = Some((self.given as f64, now));
        }
        self.packets.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// librespot's output, in made-up time: it plays its queue packet by packet.
    struct Output {
        now: Instant,
        queue: VecDeque<f64>,
        /// The true sample, with the silences.
        heard: f64,
    }

    impl Output {
        fn pass(&mut self, seconds: f64) {
            self.now += Duration::from_secs_f64(seconds);
            let mut samples = seconds * RATE;
            self.heard += samples;
            while let Some(first) = self.queue.front_mut() {
                if *first > samples {
                    *first -= samples;
                    break;
                }
                samples -= *first;
                self.queue.pop_front();
            }
        }

        /// Takes a packet as `RodioSink::write` does. Whether that took a wait.
        fn write(&mut self, samples: usize) -> bool {
            self.queue.push_back(samples as f64);
            let mut waited = false;
            while self.queue.len() > QUEUE {
                self.pass(0.0107);
                waited = true;
            }
            waited
        }

        fn off(&self, playout: &Playout) -> f64 {
            (playout.heard(self.now) as f64 - self.heard) / RATE * 1000.0
        }
    }

    /// The sizes of Ogg Vorbis packets: mostly long, a few short.
    fn size(i: usize) -> usize {
        if i % 11 < 3 { 128 } else { 1024 }
    }

    #[test]
    fn it_knows_what_is_heard_through_a_pause_and_a_gap() {
        let mut out = Output { now: Instant::now(), queue: VecDeque::new(), heard: 0.0 };
        let mut playout = Playout::default();
        let give = |out: &mut Output, playout: &mut Playout, i: usize| {
            out.pass(0.0008); // decoding
            let silence = playout.give(size(i), out.now);
            if out.write(size(i)) {
                playout.waited(out.now);
            }
            silence
        };
        for i in 0..600 {
            assert_eq!(give(&mut out, &mut playout, i), 0);
            assert!(out.off(&playout).abs() < 12.0, "packet {i}: {} ms off", out.off(&playout));
        }
        // It's more than a third of a second ahead of the ear.
        assert!(playout.given() - playout.heard(out.now) > 16_000);

        // A pause: the queue is played out, then nothing for three seconds.
        let left: f64 = out.queue.iter().sum();
        out.pass(left / RATE);
        playout.ended(out.now);
        assert_eq!(playout.heard(out.now), playout.given());
        out.heard = playout.given() as f64;
        out.pass(3.0);
        let silence = give(&mut out, &mut playout, 0);
        assert!((silence as f64 / RATE - 3.0).abs() < 0.01, "{silence}");
        for i in 0..200 {
            assert_eq!(give(&mut out, &mut playout, i), 0);
            assert!(out.off(&playout).abs() < 12.0, "after the pause, packet {i}: {} ms off", out.off(&playout));
        }

        // The connection stalls: the output runs dry by itself.
        out.pass(1.5);
        assert!(give(&mut out, &mut playout, 0) > 0);
        assert!(out.off(&playout).abs() < 12.0, "after the stall: {} ms off", out.off(&playout));
    }

    #[test]
    fn a_wrong_reckoning_is_set_right() {
        let t = Instant::now();
        let mut playout = Playout::default();
        for _ in 0..QUEUE {
            playout.give(1000, t);
        }
        // The output began a fifth of a second late.
        let later = t + Duration::from_millis(200);
        playout.give(1000, later);
        playout.waited(later);
        assert_eq!(playout.heard(later), 1000 + BEGUN as u64);
        // Nothing before the first sound, and no wait without a full queue.
        let mut fresh = Playout::default();
        fresh.ended(t);
        assert_eq!((fresh.heard(later), fresh.given()), (0, 0));
        fresh.give(1000, t);
        fresh.waited(later);
        assert_eq!(fresh.heard(later), 8820);
    }
}
