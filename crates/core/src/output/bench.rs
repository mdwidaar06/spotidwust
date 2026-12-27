//! What the tests play on, and what they play.
use super::ring::Outlet;
use super::{Device, Equalizer, Frame, Open, Output, Say, Told};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How late something may be on a busy computer, in seconds.
const BUSY: f64 = 0.1;

/// Speakers that play 10 ms every 10 ms, 30 ms after they got them.
#[derive(Clone, Default)]
pub struct Speakers {
    pub played: Arc<Mutex<Vec<Frame>>>,
    /// How often they were opened, and how often they can't be.
    pub opened: Arc<AtomicUsize>,
    pub missing: Arc<AtomicUsize>,
    pub say: Arc<Mutex<Option<Say>>>,
    /// For how long they were held up in all, in seconds: what they play is as
    /// much later then, whoever plays it.
    held: Arc<Mutex<f64>>,
    /// The device that isn't there now.
    pub unplugged: Arc<Mutex<Option<String>>>,
}

/// A Mac calls for sound on a thread that nothing but another such holds up.
/// The pretended speakers do the same there.
#[cfg_attr(target_os = "macos", allow(deprecated))] // libc has them all the same
fn on_time() {
    #[cfg(target_os = "macos")]
    // SAFETY: both only read or fill in what is given to them, and change how
    // the thread that calls them is scheduled.
    unsafe {
        let mut base = libc::mach_timebase_info { numer: 0, denom: 0 };
        libc::mach_timebase_info(&mut base);
        let ticks = |us: u64| (us * 1000 * u64::from(base.denom) / u64::from(base.numer)) as u32;
        let mut policy = libc::thread_time_constraint_policy { period: ticks(10_000), computation: ticks(1000), constraint: ticks(5000), preemptible: 1 };
        let done = libc::thread_policy_set(
            libc::pthread_mach_thread_np(libc::pthread_self()),
            libc::THREAD_TIME_CONSTRAINT_POLICY as _,
            (&raw mut policy).cast(),
            libc::THREAD_TIME_CONSTRAINT_POLICY_COUNT,
        );
        assert_eq!(done, 0, "the speakers' thread is an ordinary one");
    }
}

struct On(Arc<AtomicBool>, Option<std::thread::JoinHandle<()>>);

impl Drop for On {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
        self.1.take().unwrap().join().unwrap();
    }
}

fn named(id: &str) -> Device {
    Device { id: id.into(), name: id.into() }
}

impl Speakers {
    /// An output that plays on these.
    pub fn output(&self, tell: impl Fn(Told) + Send + 'static) -> Output {
        // The tests go by the clock too.
        super::urgent();
        let unplugged = self.unplugged.clone();
        let there = Box::new(move |id: &str| unplugged.lock().as_deref() != Some(id));
        Output::on(self.clone().open(), || Some(named("usual")), there, Arc::<Equalizer>::default(), tell)
    }

    fn open(self) -> Open {
        Box::new(move |ring, say, wanted| {
            if self.missing.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1)).is_ok() {
                anyhow::bail!("nothing plugged in");
            }
            self.opened.fetch_add(1, Ordering::Relaxed);
            *self.say.lock() = Some(say);
            let on = Arc::new(AtomicBool::new(true));
            let (alive, played, mut outlet) = (on.clone(), self.played.clone(), Outlet::new(ring.clone()));
            let held = self.held.clone();
            let thread = std::thread::spawn(move || {
                on_time();
                let mut next = Instant::now();
                while alive.load(Ordering::Relaxed) {
                    // Real ones don't hurry after they were held up.
                    let late = next.elapsed();
                    if late > Duration::from_millis(20) {
                        println!("the speakers were held up for {late:?}");
                        *held.lock() += late.as_secs_f64();
                        next = Instant::now();
                    }
                    let mut out = [[9.0; 2]; 441];
                    outlet.fill(&mut out, next + Duration::from_millis(30));
                    played.lock().extend(out);
                    next += Duration::from_millis(10);
                    std::thread::sleep(next.saturating_duration_since(Instant::now()));
                }
            });
            Ok((Box::new(On(on, Some(thread))), wanted.filter(|w| self.unplugged.lock().as_deref() != Some(*w)).map(named)))
        })
    }

    /// How late something may be by now, in seconds.
    pub fn busy(&self) -> f64 {
        BUSY + *self.held.lock()
    }

    /// Waits until they have played for this long, by their own clock.
    pub fn pass(&self, ms: usize) {
        let until = self.played.lock().len() + super::ms(ms);
        while self.played.lock().len() < until {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// What was played, without the silence around it.
    pub fn heard(&self) -> Vec<Frame> {
        let played = self.played.lock();
        let sound = |f: &Frame| f[0] != 0.0;
        let (from, to) = (played.iter().position(sound).unwrap_or(0), played.iter().rposition(sound).map_or(0, |i| i + 1));
        played[from..to].to_vec()
    }
}

/// Frame `i` of song `n`: a slow wave whose right side tells which song it is.
pub fn frame(n: u64, i: usize) -> Frame {
    [0.4 + 0.2 * (i as f32 * 0.005).sin(), n as f32 / 10.0]
}

/// A song's file, as librespot finds it: a FLAC with every sample as it is.
/// It has `blocks` times 4096 frames.
pub fn flac(title: &str, album: &str, blocks: u8, frame: impl Fn(usize) -> Frame) -> Vec<u8> {
    const BLOCK: usize = 4096;
    /// The checksum of `bytes` with this polynomial, `bits` wide.
    fn check(bytes: &[u8], bits: u32, polynomial: u32) -> u32 {
        let top = 1 << (bits - 1);
        bytes.iter().fold(0, |sum, byte| {
            (0..8).fold(sum ^ u32::from(*byte) << (bits - 8), |sum, _| if sum & top == 0 { sum << 1 } else { sum << 1 ^ polynomial }) & ((1 << bits) - 1)
        })
    }
    let mut out = b"fLaC".to_vec();
    // About the stream: 44.1 kHz, two channels, 16 bits.
    out.extend([0, 0, 0, 34]);
    out.extend([(BLOCK as u16).to_be_bytes(); 2].concat());
    out.extend([0; 6]);
    out.extend((44_100 << 44 | 1 << 41 | 15 << 36 | (u64::from(blocks) * BLOCK as u64)).to_be_bytes());
    out.extend([0; 16]);
    // Its tags.
    let mut tags = Vec::new();
    let mut text = |text: &str| {
        tags.extend((text.len() as u32).to_le_bytes());
        tags.extend(text.bytes());
    };
    text("test");
    text(&format!("TITLE={title}"));
    text("ARTIST=nobody");
    text(&format!("ALBUM={album}"));
    // The number of tags comes after the first text.
    tags.splice(8..8, 3u32.to_le_bytes());
    out.push(0x84);
    out.extend(&(tags.len() as u32).to_be_bytes()[1..]);
    out.extend(tags);
    for block in 0..blocks {
        let mut bytes = vec![0xff, 0xf8, 0xc9, 0x18, block];
        bytes.push(check(&bytes, 8, 0x07) as u8);
        for side in 0..2 {
            bytes.push(0x02);
            for i in 0..BLOCK {
                let sample = frame(block as usize * BLOCK + i)[side];
                bytes.extend(((sample * 32768.0).round() as i16).to_be_bytes());
            }
        }
        let sum = check(&bytes, 16, 0x8005) as u16;
        bytes.extend(sum.to_be_bytes());
        out.extend(bytes);
    }
    out
}
