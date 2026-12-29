//! The sound between the mixer and the device, and for a while after it was
//! heard.
//!
//! The mixer puts stereo frames in, a little ahead of time. The device's own
//! thread takes them out, and that one must never wait for anybody: whatever
//! holds it up is heard as a crackle. So all that is shared here are plain
//! numbers that anyone may read at any time.
//!
//! Frames are counted from the start and never go back. What was put in but
//! won't be heard, because another song was chosen, is simply passed over.
use crate::listen::SAMPLE_RATE;
use std::sync::atomic::Ordering::{Acquire, Relaxed, Release};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

pub type Frame = [f32; 2];

/// Frames kept, three quarters of a second: what's to come and what was.
const FRAMES: usize = 1 << 15;
const RATE: f64 = SAMPLE_RATE as f64;

pub struct Ring {
    /// Frame `n` is at `n % FRAMES`. Nothing until there is sound.
    frames: OnceLock<Box<[[AtomicU32; 2]]>>,
    /// Frames the mixer has put in.
    written: AtomicU64,
    /// Frames the device has taken, or passed over.
    read: AtomicU64,
    /// The device passes over everything before this one.
    skip: AtomicU64,
    paused: AtomicBool,
    /// How loud, 0..1, as the bits of an `f32`.
    volume: AtomicU32,
    /// The frame that sound started with, after silence or something passed over.
    from: AtomicU64,
    /// When frame 0 would have been heard had there never been a break, in
    /// nanoseconds since `start`.
    zero: AtomicI64,
    start: Instant,
    /// How the device takes the sound, once it does.
    pub(super) taken: parking_lot::Mutex<Option<Taken>>,
}

/// How a device takes the sound.
#[derive(Clone, Debug, PartialEq)]
pub struct Taken {
    /// Samples a second. Not the music's own: it's changed to this on the way.
    pub rate: u32,
    pub channels: u16,
    /// "f32", "i16" or "i32".
    pub sample: String,
}

/// What can be heard at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard {
    pub frame: u64,
    /// How long until that frame is heard, when the sound has yet to start.
    pub lead: Duration,
    /// How long nothing has been heard after it.
    pub quiet: Duration,
}

impl Default for Ring {
    fn default() -> Self {
        Self {
            frames: OnceLock::new(),
            written: AtomicU64::new(0),
            read: AtomicU64::new(0),
            skip: AtomicU64::new(0),
            paused: AtomicBool::new(true),
            volume: AtomicU32::new(1f32.to_bits()),
            from: AtomicU64::new(0),
            zero: AtomicI64::new(0),
            start: Instant::now(),
            taken: parking_lot::Mutex::new(None),
        }
    }
}

impl Ring {
    fn nanos(&self, t: Instant) -> i64 {
        match t.checked_duration_since(self.start) {
            Some(after) => after.as_nanos() as i64,
            None => -((self.start - t).as_nanos() as i64),
        }
    }

    /// What frame 0's time is, if `frame` is heard at `at`.
    fn zero_for(&self, frame: u64, at: Instant) -> i64 {
        self.nanos(at) - (frame as f64 / RATE * 1e9) as i64
    }

    pub fn written(&self) -> u64 {
        self.written.load(Acquire)
    }

    /// Frames put in that are still to be taken.
    pub fn ahead(&self) -> usize {
        let taken = self.read.load(Acquire).max(self.skip.load(Relaxed));
        self.written().saturating_sub(taken) as usize
    }

    /// Puts frames in. Only one may do so at a time, and never more than fit.
    pub fn write(&self, new: &[Frame]) {
        let frames = self.frames.get_or_init(|| (0..FRAMES).map(|_| Default::default()).collect());
        let written = self.written.load(Relaxed);
        for (n, frame) in (written..).zip(new) {
            let place = &frames[n as usize % FRAMES];
            place[0].store(frame[0].to_bits(), Relaxed);
            place[1].store(frame[1].to_bits(), Relaxed);
        }
        self.written.store(written + new.len() as u64, Release);
    }

    /// Nothing that was put in so far will be heard any more.
    pub fn pass_over(&self) {
        self.skip.store(self.written.load(Relaxed), Release);
    }

    /// The device has taken nothing since something was passed over, or ever.
    pub fn fresh(&self) -> bool {
        self.read.load(Acquire) <= self.skip.load(Relaxed)
    }

    pub fn pause(&self, paused: bool) {
        self.paused.store(paused, Relaxed);
    }

    pub fn paused(&self) -> bool {
        self.paused.load(Relaxed)
    }

    pub fn set_volume(&self, volume: f32) {
        self.volume.store(volume.to_bits(), Relaxed);
    }

    pub fn heard(&self, now: Instant) -> Heard {
        let skip = self.skip.load(Acquire);
        let from = self.from.load(Relaxed).max(skip);
        let zero = self.zero.load(Relaxed);
        let read = self.read.load(Acquire).max(from);
        let raw = (self.nanos(now) - zero) as f64 / 1e9 * RATE;
        let time = |frames: f64| Duration::from_secs_f64(frames.max(0.0) / RATE);
        Heard { frame: (raw.max(0.0) as u64).clamp(from, read), lead: time(from as f64 - raw).min(Duration::from_secs(1)), quiet: time(raw - read as f64) }
    }

    /// When `frame` will be heard, if nothing gets in between.
    pub fn when(&self, frame: u64) -> Instant {
        let nanos = self.zero.load(Relaxed) + (frame as f64 / RATE * 1e9) as i64;
        if nanos >= 0 { self.start + Duration::from_nanos(nanos as u64) } else { self.start }
    }

    fn frame(frames: &[[AtomicU32; 2]], n: u64) -> Frame {
        let place = &frames[n as usize % FRAMES];
        [f32::from_bits(place[0].load(Relaxed)), f32::from_bits(place[1].load(Relaxed))]
    }

    /// Both sides together, from `from` up to `to` as far as it's still or
    /// already here. Returns the first frame there is.
    pub fn mono(&self, from: u64, to: u64, out: &mut Vec<f32>) -> u64 {
        out.clear();
        let written = self.written();
        let from = from.max(written.saturating_sub(FRAMES as u64));
        if let Some(frames) = self.frames.get() {
            out.extend((from..to.min(written)).map(|n| {
                let [left, right] = Self::frame(frames, n);
                (left + right) * 0.5
            }));
        }
        from
    }
}

/// How fast the sound goes and comes back, for each frame. A pause takes 150 ms,
const SOFT: f32 = 1.0 / (0.150 * SAMPLE_RATE as f32);
/// what's passed over goes in 60 ms, for another song or another place in it,
const LEAVE: f32 = 1.0 / (0.060 * SAMPLE_RATE as f32);
/// and what is heard from its first frame is there in 12 ms, without a click.
const GLIDE: f32 = 1.0 / 530.0;
/// How much of the way to a new volume it goes with each frame.
const EASE: f32 = 1.0 / 400.0;
/// The device's word on when something is heard wavers a little. Within this
/// much, in nanoseconds, it's followed slowly.
const WAVER: i64 = 15_000_000;

/// The device's end: takes frames out as loud as they should be, and never
/// starts or stops with a click.
pub struct Outlet {
    ring: Arc<Ring>,
    /// 0 is silence, 1 the sound as it is.
    gain: f32,
    volume: f32,
    /// How fast the sound comes back: slower in the middle of a song.
    rise: f32,
    /// The last frame was sound.
    sounding: bool,
}

impl Outlet {
    pub fn new(ring: Arc<Ring>) -> Self {
        // Another device goes on where the last one stopped.
        let rise = if ring.fresh() { GLIDE } else { SOFT };
        Self { ring, gain: 0.0, volume: 0.0, rise, sounding: false }
    }

    /// Fills `out`. Its first frame is heard at `at`.
    pub fn fill(&mut self, out: &mut [Frame], at: Instant) {
        let ring = &*self.ring;
        let paused = ring.paused();
        let volume = f32::from_bits(ring.volume.load(Relaxed));
        let skip = ring.skip.load(Acquire);
        let written = ring.written();
        let first = ring.read.load(Relaxed);
        let Some(frames) = ring.frames.get().filter(|_| written > first) else {
            out.fill([0.0; 2]);
            self.sounding = false;
            return;
        };
        let mut read = first;
        // Where in `out` sound started, and with which frame.
        let mut started = None;
        for (i, out) in out.iter_mut().enumerate() {
            if paused || read < skip {
                let fall = if read < skip { LEAVE } else { SOFT };
                self.gain = if self.sounding { (self.gain - fall).max(0.0) } else { 0.0 };
                if self.sounding {
                    self.rise = SOFT;
                }
                if read < skip && (self.gain == 0.0 || read == written) {
                    // The mixer has made a good beginning of what comes next.
                    (read, self.gain, self.sounding) = (skip, if paused { 0.0 } else { 1.0 }, false);
                    self.rise = GLIDE;
                }
            } else {
                self.gain = (self.gain + self.rise).min(1.0);
            }
            if self.gain == 0.0 || read >= written {
                *out = [0.0; 2];
                self.sounding = false;
                continue;
            }
            if !self.sounding {
                self.sounding = true;
                self.volume = volume;
                started = Some((i, read));
            }
            self.volume += (volume - self.volume) * EASE;
            let gain = self.gain * self.volume;
            *out = Ring::frame(frames, read).map(|s| s * gain);
            read += 1;
        }
        if let Some((i, frame)) = started {
            ring.from.store(frame, Relaxed);
            ring.zero.store(ring.zero_for(frame, at + Duration::from_secs_f64(i as f64 / RATE)), Relaxed);
        } else if read > first {
            let (was, is) = (ring.zero.load(Relaxed), ring.zero_for(first, at));
            ring.zero.store(if (is - was).abs() < WAVER { was + (is - was) / 20 } else { is }, Relaxed);
        }
        ring.read.store(read, Release);
    }
}

/// Lets the visualisers listen to something that another program plays, or
/// that only seems to play.
pub struct Overheard {
    ring: Arc<Ring>,
}

impl Overheard {
    pub fn new(ring: Arc<Ring>) -> Self {
        Self { ring }
    }

    /// These frames follow, and the first of them is heard at `at`.
    pub fn give(&self, frames: &[Frame], at: Instant) {
        let ring = &*self.ring;
        let first = ring.written();
        ring.write(frames);
        let (was, is) = (ring.zero.load(Relaxed), ring.zero_for(first, at));
        if (is - was).abs() < WAVER && ring.read.load(Relaxed) == first {
            ring.zero.store(was + (is - was) / 20, Relaxed);
        } else {
            ring.from.store(first, Relaxed);
            ring.zero.store(is, Relaxed);
        }
        ring.read.store(ring.written(), Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LATENCY: Duration = Duration::from_millis(25);
    /// What a device asks for at a time: 10 ms.
    const ASKED: usize = 441;

    fn close(a: Duration, ms: f64) -> bool {
        (a.as_secs_f64() * 1000.0 - ms).abs() < 0.2
    }

    /// A device in made-up time.
    struct Device {
        outlet: Outlet,
        now: Instant,
        played: Vec<Frame>,
    }

    impl Device {
        fn new(ring: &Arc<Ring>) -> Self {
            ring.pause(false);
            Self { outlet: Outlet::new(ring.clone()), now: ring.start + Duration::from_secs(1), played: Vec::new() }
        }

        /// Plays 10 ms and returns them.
        fn play(&mut self) -> &[Frame] {
            let from = self.played.len();
            self.played.resize(from + ASKED, [9.0; 2]);
            self.outlet.fill(&mut self.played[from..], self.now + LATENCY);
            self.now += Duration::from_millis(10);
            &self.played[from..]
        }

        /// The biggest step from one frame to the next.
        fn roughest(&self) -> f32 {
            self.played.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max)
        }
    }

    #[test]
    fn what_goes_in_comes_out_and_is_heard_on_time() {
        let ring = Arc::new(Ring::default());
        let mut device = Device::new(&ring);
        assert_eq!(ring.heard(device.now), Heard { frame: 0, lead: Duration::ZERO, quiet: Duration::from_secs(1) });
        ring.write(&(0..5000).map(|n| [n as f32 / 5000.0, -1.0]).collect::<Vec<_>>());
        assert_eq!(ring.ahead(), 5000);
        let start = device.now;
        // It comes up from silence, then is exactly what went in.
        assert!(device.play()[0][0].abs() < 1e-3);
        device.play();
        assert_eq!(device.play()[0], [882.0 / 5000.0, -1.0]);
        assert_eq!(ring.ahead(), 5000 - 3 * ASKED);
        // The first frame is on its way for 25 ms.
        let heard = ring.heard(start + Duration::from_millis(5));
        assert_eq!(heard.frame, 0);
        assert!(close(heard.lead, 20.0), "{heard:?}");
        let heard = ring.heard(start + Duration::from_millis(45));
        assert!(heard.frame.abs_diff(882) <= 1 && heard.lead.is_zero() && heard.quiet.is_zero(), "{heard:?}");
        assert!(ring.when(882).duration_since(start).abs_diff(Duration::from_millis(45)) < Duration::from_micros(50));
        // No more comes: the last frame stays, and the silence is counted.
        for _ in 0..20 {
            device.play();
        }
        let heard = ring.heard(start + Duration::from_secs_f64(5000.0 / RATE) + LATENCY + Duration::from_millis(100));
        assert_eq!(heard.frame, 5000);
        assert!(close(heard.quiet, 100.0), "{heard:?}");
    }

    #[test]
    fn a_pause_goes_and_comes_softly_and_loses_nothing() {
        let ring = Arc::new(Ring::default());
        let mut device = Device::new(&ring);
        ring.write(&[[0.8; 2]; 20_000]);
        for _ in 0..3 {
            device.play();
        }
        ring.pause(true);
        // Half as loud after half the time, and gone after 150 ms.
        for _ in 0..15 {
            device.play();
        }
        assert!((device.played[device.played.len() - 7 * ASKED - ASKED / 2][0] - 0.4).abs() < 0.01);
        assert_eq!(device.play(), [[0.0; 2]; ASKED]);
        let paused = ring.heard(device.now + LATENCY).frame;
        assert!((17 * ASKED as u64..19 * ASKED as u64).contains(&paused), "{paused}");
        device.now += Duration::from_secs(5);
        device.play();
        assert_eq!(ring.heard(device.now).frame, paused);
        ring.pause(false);
        let resumed = device.now;
        device.play();
        // It stands still until the sound is back.
        let heard = ring.heard(resumed);
        assert_eq!(heard.frame, paused);
        assert!(close(heard.lead, 25.0), "{heard:?}");
        for _ in 0..15 {
            device.play();
        }
        assert_eq!(device.played.last(), Some(&[0.8; 2]));
        assert!(device.roughest() < 0.002, "{}", device.roughest());
    }

    #[test]
    fn a_pause_after_the_end_keeps_what_comes_next() {
        let ring = Arc::new(Ring::default());
        let mut device = Device::new(&ring);
        ring.write(&[[0.8; 2]; 1000]);
        for _ in 0..4 {
            device.play();
        }
        ring.pause(true);
        ring.write(&[[0.8; 2]; 1000]);
        assert_eq!(device.play(), [[0.0; 2]; ASKED]);
        assert_eq!(ring.ahead(), 1000);
    }

    #[test]
    fn what_is_passed_over_is_not_heard() {
        let ring = Arc::new(Ring::default());
        let mut device = Device::new(&ring);
        ring.write(&[[0.5; 2]; 6000]);
        device.play();
        device.play();
        ring.pass_over();
        assert_eq!(ring.ahead(), 0);
        // At once, as far as the position goes.
        assert_eq!(ring.heard(device.now).frame, 6000);
        ring.write(&(0..3000).map(|n| [-(n as f32) / 3000.0; 2]).collect::<Vec<_>>());
        for _ in 0..7 {
            device.play();
        }
        let rest: Vec<f32> = device.played[2 * ASKED..].iter().map(|f| f[0]).collect();
        // The old song goes softly, then the new one is there from its first frame.
        let new = rest.iter().position(|s| *s < 0.0).unwrap();
        assert!((2630..2660).contains(&new), "{new}");
        assert!(rest[..new - 1].windows(2).all(|w| w[1] <= w[0]), "{:?}", &rest[..new]);
        assert_eq!(rest[new..new + 3], [-1.0 / 3000.0, -2.0 / 3000.0, -3.0 / 3000.0]);
        assert!(device.roughest() < 0.01, "{}", device.roughest());
        let heard = ring.heard(device.now);
        assert!(heard.frame >= 6000 && heard.frame < 6000 + ASKED as u64, "{heard:?}");
    }

    #[test]
    fn passing_over_while_paused_shows_the_new_place() {
        let ring = Arc::new(Ring::default());
        let mut device = Device::new(&ring);
        ring.write(&[[0.5; 2]; 6000]);
        device.play();
        ring.pause(true);
        for _ in 0..10 {
            device.play();
        }
        // Sought again and again, while the device sleeps.
        for _ in 0..20 {
            ring.pass_over();
            ring.write(&[[0.25; 2]; 6000]);
        }
        assert_eq!(ring.heard(device.now).frame, 20 * 6000);
        for _ in 0..7 {
            device.play();
        }
        assert_eq!(device.play(), [[0.0; 2]; ASKED]);
        ring.pause(false);
        device.play();
        device.play();
        assert_eq!(device.played.last(), Some(&[0.25; 2]));
        assert!(!device.played.iter().skip(11 * ASKED).any(|f| f[0] > 0.25));
    }

    #[test]
    fn the_volume_glides() {
        let ring = Arc::new(Ring::default());
        let mut device = Device::new(&ring);
        ring.set_volume(0.0);
        ring.write(&[[1.0; 2]; 20_000]);
        device.play();
        device.play();
        assert_eq!(device.played[2 * ASKED - 1], [0.0; 2]);
        ring.set_volume(1.0);
        for _ in 0..8 {
            device.play();
        }
        assert!(device.played.last().unwrap()[0] > 0.99);
        assert!(device.roughest() < 0.01, "{}", device.roughest());
    }

    #[test]
    fn the_visualisers_can_listen_to_something_else() {
        let ring = Arc::new(Ring::default());
        let other = Overheard::new(ring.clone());
        let t = ring.start + Duration::from_secs(3);
        for i in 0..10u32 {
            // Its word on the time wavers by 2 ms.
            let at = t + Duration::from_secs_f64((i * 441) as f64 / RATE) + Duration::from_millis(u64::from(i % 3));
            other.give(&[[i as f32, 0.0]; 441], at);
        }
        let heard = ring.heard(t + Duration::from_millis(50));
        assert!(heard.frame.abs_diff(2205) < 20, "{heard:?}");
        let mut mono = Vec::new();
        assert_eq!(ring.mono(2200, 2210, &mut mono), 2200);
        assert_eq!(mono, [2.0, 2.0, 2.0, 2.0, 2.0, 2.5, 2.5, 2.5, 2.5, 2.5]);
        // After a break it starts anew.
        other.give(&[[1.0; 2]; 441], t + Duration::from_secs(9));
        let heard = ring.heard(t + Duration::from_secs(9) - Duration::from_millis(10));
        assert_eq!(heard.frame, 4410);
        assert!(close(heard.lead, 10.0), "{heard:?}");
        // Long gone, or not there yet.
        assert_eq!(ring.mono(0, 0, &mut mono), 0);
        assert_eq!(ring.mono(9000, 9100, &mut mono), 9000);
        assert!(mono.is_empty());
    }
}
