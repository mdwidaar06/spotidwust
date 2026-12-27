//! Hears one program on a Mac: a "process tap", from macOS 14.2 on.
//!
//! macOS asks once whether Spotidwid may ("System Audio Recording Only" in
//! System Settings). Without a yes nothing fails: only silence comes. So
//! Soloist counts as heard once there was something to hear.
use super::{gain, Shared};
use crate::listen::SAMPLE_RATE;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::AnyThread;
use objc2_core_audio::*;
use objc2_core_audio_types::{kAudioFormatFlagIsFloat, kAudioFormatFlagIsNonInterleaved, AudioBufferList, AudioStreamBasicDescription, AudioTimeStamp};
use objc2_core_foundation::CFDictionary;
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString};
use std::ffi::{c_void, CStr};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Frames handed on at a time: about 45 times a second.
const AT_ONCE: u32 = 1024;
/// How often it's looked at whether anything comes.
const LOOK: Duration = Duration::from_secs(3);
/// After this long without a sound from a song that plays, it listens anew:
/// a tap can go deaf, and other speakers may have another rate. Longer each time.
const DEAF: (Duration, Duration) = (Duration::from_secs(6), Duration::from_secs(120));

type Create = unsafe extern "C-unwind" fn(*const CATapDescription, *mut AudioObjectID) -> i32;
type Destroy = unsafe extern "C-unwind" fn(AudioObjectID) -> i32;

/// What older Macs don't have is looked up, as an app that names it wouldn't start there.
fn function(name: &CStr) -> Option<NonNull<c_void>> {
    // SAFETY: it looks through what is loaded already.
    NonNull::new(unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) })
}

fn fine(status: i32, what: &str) -> Result<(), String> {
    if status == 0 { Ok(()) } else { Err(format!("{what}: {status}")) }
}

fn address(selector: AudioObjectPropertySelector) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress { mSelector: selector, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain }
}

/// The name Core Audio has for a program, if it has made any sound.
fn object_of(program: u32) -> Result<AudioObjectID, String> {
    let (address, pid) = (address(kAudioHardwarePropertyTranslatePIDToProcessObject), program as i32);
    let (mut object, mut size) = (0 as AudioObjectID, size_of::<AudioObjectID>() as u32);
    // SAFETY: all of these live through the call and have the sizes given.
    let status = unsafe {
        AudioObjectGetPropertyData(kAudioObjectSystemObject as AudioObjectID, NonNull::from(&address), size_of::<i32>() as u32, (&raw const pid).cast(), NonNull::from(&mut size), NonNull::from(&mut object).cast())
    };
    fine(status, "macOS doesn't know the program")?;
    if object == 0 { Err("it has made no sound yet".into()) } else { Ok(object) }
}

/// Makes 44.1 kHz of another rate. For the eye only, so a curve through four frames does.
struct Rate {
    /// Frames of the sound for each new one, and where the next one lies after `last[1]`.
    step: f64,
    at: f64,
    last: [[f32; 2]; 4],
}

impl Rate {
    fn new(rate: f64) -> Self {
        Self { step: rate / SAMPLE_RATE as f64, at: 0.0, last: [[0.0; 2]; 4] }
    }

    fn take(&mut self, frame: [f32; 2], out: &mut Vec<[f32; 2]>) {
        if self.step == 1.0 {
            return out.push(frame);
        }
        self.last.rotate_left(1);
        self.last[3] = frame;
        while self.at < 1.0 {
            let t = self.at as f32;
            let [a, b, c, d] = self.last;
            out.push(std::array::from_fn(|i| b[i] + 0.5 * t * (c[i] - a[i] + t * (2.0 * a[i] - 5.0 * b[i] + 4.0 * c[i] - d[i] + t * (3.0 * (b[i] - c[i]) + d[i] - a[i])))));
            self.at += self.step;
        }
        self.at -= 1.0;
    }
}

/// What the part that Core Audio calls works with. Only that touches it while it runs.
struct Hearing {
    shared: Arc<Shared>,
    rate: Rate,
    /// Each channel comes by itself.
    apart: bool,
    channels: usize,
    frames: Vec<[f32; 2]>,
    /// Something other than silence came since this was last looked at.
    sound: Arc<AtomicBool>,
}

impl Hearing {
    /// # Safety
    /// `heard` holds 32-bit samples in the way the tap said.
    unsafe fn take(&mut self, heard: &AudioBufferList) {
        // SAFETY: that many buffers follow each other there.
        let buffers = unsafe { std::slice::from_raw_parts(heard.mBuffers.as_ptr(), heard.mNumberBuffers as usize) };
        let samples = |i: usize| {
            let buffer = buffers.get(i).filter(|b| !b.mData.is_null())?;
            // SAFETY: the buffer is this long.
            Some(unsafe { std::slice::from_raw_parts(buffer.mData.cast::<f32>(), buffer.mDataByteSize as usize / size_of::<f32>()) })
        };
        let Some(left) = samples(0) else { return };
        let right = if self.apart { samples(1).unwrap_or(left) } else { left.get(1..).filter(|_| self.channels > 1).unwrap_or(left) };
        let each = if self.apart { 1 } else { self.channels.max(1) };
        let gain = gain(self.shared.percent.load(Relaxed)) as f32;
        let clean = |s: f32| if gain > 0.0 && s.is_finite() { s / gain } else { 0.0 };
        self.frames.clear();
        let mut sound = false;
        for (l, r) in left.iter().step_by(each).zip(right.iter().step_by(each)) {
            sound |= *l != 0.0 || *r != 0.0;
            self.rate.take([clean(*l), clean(*r)], &mut self.frames);
        }
        if sound {
            self.sound.store(true, Relaxed);
        }
        self.shared.analyzer.push_live(&self.frames);
    }
}

unsafe extern "C-unwind" fn hand_on(_: AudioObjectID, _: NonNull<AudioTimeStamp>, heard: NonNull<AudioBufferList>, _: NonNull<AudioTimeStamp>, _: NonNull<AudioBufferList>, _: NonNull<AudioTimeStamp>, hearing: *mut c_void) -> i32 {
    // SAFETY: `Capture` keeps it until the device has stopped, and Core Audio calls this once at a time.
    unsafe { (*hearing.cast::<Hearing>()).take(heard.as_ref()) };
    0
}

/// Taken apart in this order when it's dropped: what hands the sound on, the device, the tap.
struct Capture {
    tap: AudioObjectID,
    destroy: Destroy,
    device: AudioObjectID,
    hands: AudioDeviceIOProcID,
    hearing: *mut Hearing,
    sound: Arc<AtomicBool>,
}

impl Drop for Capture {
    fn drop(&mut self) {
        // SAFETY: each is ours, and nothing uses it after that.
        unsafe {
            if self.device != 0 {
                if self.hands.is_some() {
                    AudioDeviceStop(self.device, self.hands);
                    AudioDeviceDestroyIOProcID(self.device, self.hands);
                }
                AudioHardwareDestroyAggregateDevice(self.device);
            }
            (self.destroy)(self.tap);
            if !self.hearing.is_null() {
                drop(Box::from_raw(self.hearing));
            }
        }
    }
}

impl Capture {
    fn open(program: u32, shared: &Arc<Shared>) -> Result<Self, String> {
        let old = "this needs macOS 14.2 or later";
        let create = function(c"AudioHardwareCreateProcessTap").ok_or(old)?;
        let destroy = function(c"AudioHardwareDestroyProcessTap").ok_or(old)?;
        AnyClass::get(c"CATapDescription").ok_or(old)?;
        // SAFETY: these are what Apple's headers say they are.
        let (create, destroy) = unsafe { (std::mem::transmute::<NonNull<c_void>, Create>(create), std::mem::transmute::<NonNull<c_void>, Destroy>(destroy)) };

        let of = NSArray::from_retained_slice(&[NSNumber::new_u32(object_of(program)?)]);
        // SAFETY: the list holds names Core Audio gave.
        let wish = unsafe { CATapDescription::initStereoMixdownOfProcesses(CATapDescription::alloc(), &of) };
        // SAFETY: plain properties. It stays audible, and other programs don't see the tap.
        let name = unsafe {
            wish.setMuteBehavior(CATapMuteBehavior::Unmuted);
            wish.setPrivate(true);
            wish.setName(&NSString::from_str("Spotidwid's visualisers"));
            wish.UUID().UUIDString()
        };
        let mut tap = 0;
        // SAFETY: both live through the call.
        fine(unsafe { create(&*wish, &mut tap) }, "macOS gave no tap")?;
        let mut capture = Self { tap, destroy, device: 0, hands: None, hearing: std::ptr::null_mut(), sound: Arc::default() };

        // SAFETY: only numbers, for which nothing is set.
        let mut format: AudioStreamBasicDescription = unsafe { std::mem::zeroed() };
        let (asked, mut size) = (address(kAudioTapPropertyFormat), size_of::<AudioStreamBasicDescription>() as u32);
        // SAFETY: `format` has the size given.
        fine(unsafe { AudioObjectGetPropertyData(tap, NonNull::from(&asked), 0, std::ptr::null(), NonNull::from(&mut size), NonNull::from(&mut format).cast()) }, "the tap has no format")?;
        if format.mFormatFlags & kAudioFormatFlagIsFloat == 0 || format.mBitsPerChannel != 32 || !(8_000.0..=400_000.0).contains(&format.mSampleRate) {
            return Err("the tap has another kind of sound".into());
        }

        // A device that only this program sees, with nothing but the tap in it.
        let about = device(&name);
        // SAFETY: a dictionary is the same thing to both of Apple's libraries.
        let about: &CFDictionary = unsafe { &*Retained::as_ptr(&about).cast() };
        // SAFETY: both live through the call.
        fine(unsafe { AudioHardwareCreateAggregateDevice(about, NonNull::from(&mut capture.device)) }, "macOS made no device for the tap")?;
        let (at_once, frames) = (address(kAudioDevicePropertyBufferFrameSize), AT_ONCE);
        // SAFETY: as above. If it won't, the sound comes in other pieces.
        unsafe { AudioObjectSetPropertyData(capture.device, NonNull::from(&at_once), 0, std::ptr::null(), size_of::<u32>() as u32, NonNull::from(&frames).cast()) };

        capture.hearing = Box::into_raw(Box::new(Hearing {
            shared: shared.clone(),
            rate: Rate::new(format.mSampleRate),
            apart: format.mFormatFlags & kAudioFormatFlagIsNonInterleaved != 0,
            channels: format.mChannelsPerFrame as usize,
            frames: Vec::with_capacity(2 * AT_ONCE as usize),
            sound: capture.sound.clone(),
        }));
        // SAFETY: `hearing` stays until the device has stopped.
        fine(unsafe { AudioDeviceCreateIOProcID(capture.device, Some(hand_on), capture.hearing.cast(), NonNull::from(&mut capture.hands)) }, "the tap can't be read")?;
        Ok(capture)
    }

    fn start(&self) -> Result<(), String> {
        // SAFETY: the device is ours.
        fine(unsafe { AudioDeviceStart(self.device, self.hands) }, "the tap doesn't start")
    }

    fn stop(&self) {
        // SAFETY: the device is ours.
        unsafe { AudioDeviceStop(self.device, self.hands) };
    }
}

/// What the device for the tap of that name is made of.
fn device(tap: &NSString) -> Retained<NSDictionary<NSString, AnyObject>> {
    static MADE: AtomicU32 = AtomicU32::new(0);
    let key = |key: &CStr| NSString::from_str(&key.to_string_lossy());
    let any = |of: Retained<NSNumber>| -> Retained<AnyObject> { of.into_super().into_super().into() };
    let text = |of: &str| -> Retained<AnyObject> { NSString::from_str(of).into_super().into() };
    let yes = || any(NSNumber::new_bool(true));
    let part = NSDictionary::<NSString, AnyObject>::from_retained_objects(&[&*key(kAudioSubTapUIDKey), &*key(kAudioSubTapDriftCompensationKey)], &[text(&tap.to_string()), yes()]);
    let parts: Retained<AnyObject> = NSArray::from_retained_slice(&[part]).into_super().into();
    let unlike = format!("com.dwidar.spotidwid.ears.{}.{}", std::process::id(), MADE.fetch_add(1, Relaxed));
    NSDictionary::from_retained_objects(
        &[&*key(kAudioAggregateDeviceNameKey), &*key(kAudioAggregateDeviceUIDKey), &*key(kAudioAggregateDeviceIsPrivateKey), &*key(kAudioAggregateDeviceTapAutoStartKey), &*key(kAudioAggregateDeviceTapListKey)],
        &[text("Spotidwid's visualisers"), text(&unlike), yes(), yes(), parts],
    )
}

/// Listens until it's closed. What fails is tried again, less and less often.
pub fn listen(program: u32, shared: &Arc<Shared>) -> Result<(), String> {
    let on = || shared.listen.load(Relaxed) && !shared.closed.load(Relaxed);
    let mut capture: Option<Capture> = None;
    let (mut patience, mut heard) = (DEAF.0, Instant::now());
    while !shared.closed.load(Relaxed) {
        if !on() {
            if let Some(capture) = &capture {
                capture.stop();
            }
            while !on() && !shared.closed.load(Relaxed) {
                std::thread::park();
            }
            // One that won't go on is made anew.
            capture = capture.filter(|capture| on() && capture.start().is_ok());
            heard = Instant::now();
            continue;
        }
        let Some(ear) = &capture else {
            match Capture::open(program, shared).and_then(|new| new.start().map(|()| new)) {
                Ok(new) => capture = Some(new),
                Err(e) if function(c"AudioHardwareCreateProcessTap").is_none() => return Err(e),
                Err(e) => {
                    log::debug!("can't hear Soloist yet: {e}");
                    std::thread::park_timeout(if heard.elapsed() < DEAF.0 { Duration::from_secs(1) } else { DEAF.1 / 4 });
                }
            }
            continue;
        };
        std::thread::park_timeout(LOOK);
        if ear.sound.swap(false, Relaxed) {
            if !shared.audible.swap(true, Relaxed) {
                log::info!("the visualisers hear Soloist");
            }
            (patience, heard) = (DEAF.0, Instant::now());
        } else if on() && heard.elapsed() >= patience && shared.percent.load(Relaxed) > 0 {
            // Once may be a quiet moment in the song.
            if patience > DEAF.0 && (shared.audible.swap(false, Relaxed) || patience == DEAF.0 * 2) {
                log::warn!("only silence comes from Soloist: Spotidwid may not be allowed to hear it (System Settings, Privacy & Security, System Audio Recording)");
            }
            capture = None;
            (patience, heard) = ((patience * 2).min(DEAF.1), Instant::now());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_rate_keeps_the_tone_and_its_length() {
        let mut rate = Rate::new(48_000.0);
        let mut out = Vec::new();
        for i in 0..48_000 {
            let s = (i as f32 / 48_000.0 * 1000.0 * std::f32::consts::TAU).sin();
            rate.take([s, -s], &mut out);
        }
        assert!((44_099..=44_101).contains(&out.len()), "{}", out.len());
        // Two frames late, as the curve needs one that follows.
        for (i, frame) in out.iter().enumerate().skip(10) {
            let s = ((i as f32 / 44_100.0 - 2.0 / 48_000.0) * 1000.0 * std::f32::consts::TAU).sin();
            assert!((frame[0] - s).abs() < 0.01 && frame[0] == -frame[1], "{i}: {frame:?} {s}");
        }
    }

    /// GitHub's Macs may not let it hear anything; that it opens, runs and ends is what counts there.
    #[test]
    #[ignore = "plays a sound"]
    fn a_program_is_heard() {
        let analyzer = crate::analysis::Analyzer::new(std::env::temp_dir().join("spotidwid-ears"));
        let audible = Arc::<AtomicBool>::default();
        let mut player = std::process::Command::new("/bin/sh").args(["-c", "exec afplay -t 9 /System/Library/Sounds/Submarine.aiff"]).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(500));
        println!("the program: {:?}", object_of(player.id()));
        let shared = Arc::new(Shared { analyzer, audible: audible.clone(), listen: AtomicBool::new(true), closed: AtomicBool::new(false), percent: AtomicU32::new(100) });
        match Capture::open(player.id(), &shared) {
            Ok(capture) => {
                capture.start().unwrap();
                std::thread::sleep(Duration::from_millis(1000));
                println!("it hears: {}", capture.sound.load(Relaxed));
            }
            Err(e) => println!("no tap: {e}"),
        }
        let _ = player.kill();
        let _ = player.wait();
    }
}
