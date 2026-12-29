//! The computer's speakers or headphones.
use super::resample::Resampler;
use super::ring::{Outlet, Ring, Taken};
use super::{Device, Say, Word};
use crate::listen::SAMPLE_RATE;
use anyhow::{anyhow, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, ErrorKind, FromSample, OutputCallbackInfo, SampleFormat, SizedSample, Stream, StreamConfig};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Trouble that lasts longer than this, without a sound in between, won't pass.
const PATIENCE: Duration = Duration::from_millis(400);

/// What PulseAudio takes at a time. It has two of these waiting.
const PULSE_FRAMES: u32 = 1024;

/// What the devices are asked for. On Linux that's PulseAudio, or PipeWire in
/// its place: ALSA only knows the sound cards, not what's plugged in.
fn host() -> cpal::Host {
    #[cfg(target_os = "linux")]
    if let Ok(host) = cpal::host_from_id(cpal::HostId::PulseAudio) {
        return host;
    }
    plain()
}

/// What plays on the computer's default device.
fn plain() -> cpal::Host {
    #[cfg(target_os = "linux")]
    if let Ok(host) = cpal::host_from_id(cpal::HostId::Alsa) {
        return host;
    }
    cpal::default_host()
}

/// Windows has one name for a device, which Soloist goes by as well.
fn short(id: String) -> String {
    id.strip_prefix("wasapi:").map_or(id.clone(), str::to_string)
}

fn about(device: &cpal::Device) -> Option<Device> {
    let id = short(device.id().ok()?.to_string());
    let name = device.description().map_or_else(|_| id.clone(), |d| d.name().lines().next().unwrap_or_default().trim().to_string());
    Some(Device { id, name })
}

/// ALSA has a dozen names for every sound card. These play on it as others do.
fn sensible(id: &str) -> bool {
    id.strip_prefix("alsa:").is_none_or(|pcm| pcm.starts_with("sysdefault:") || pcm.starts_with("hdmi:"))
}

/// The speakers and headphones there are. This may take a moment.
pub fn list() -> Vec<Device> {
    let devices = host().output_devices().map(|all| all.filter_map(|d| about(&d)).filter(|d| sensible(&d.id)).collect());
    devices.unwrap_or_else(|e| {
        log::warn!("can't list the speakers: {e}");
        Vec::new()
    })
}

/// The one the computer uses by default. This may take a moment.
pub fn usual() -> Option<Device> {
    let device = about(&host().default_output_device()?)?;
    // ALSA's default is whatever it leads to.
    (device.id != "alsa:default").then_some(device)
}

/// Whether it's plugged in. This may take a moment.
pub fn there(id: &str) -> bool {
    list().iter().any(|d| d.id == id)
}

fn find(id: &str) -> Option<cpal::Device> {
    let id = if cfg!(windows) { format!("wasapi:{id}") } else { id.to_string() }.parse().ok()?;
    cpal::host_from_id(cpal::DeviceId::host(&id)).ok()?.device_by_id(&id)
}

/// Plays what's in the ring on the device `wanted`, for as long as the stream
/// is kept, or on the one the computer uses by default if there's no such
/// device. `say` is called once that's over, or when it moves to another one.
/// Returns the device too if it's the one that was wanted.
pub fn open(ring: &Arc<Ring>, say: Say, wanted: Option<&str>) -> Result<(Stream, Option<Device>)> {
    if let Some(device) = wanted.and_then(find) {
        match play(&device, ring, &say) {
            Ok(stream) => return Ok((stream, about(&device))),
            Err(e) => log::warn!("can't play on the device chosen: {e:#}"),
        }
    }
    let device = plain().default_output_device().context("this computer has no speakers or headphones")?;
    Ok((play(&device, ring, &say)?, None))
}

fn play(device: &cpal::Device, ring: &Arc<Ring>, say: &Say) -> Result<Stream> {
    let mut ways = Vec::new();
    // Windows and Linux change the rate themselves if they have to. A Mac
    // would switch the device over, for every other program too.
    // PulseAudio takes two seconds at once unless it's told not to: a pause
    // would be heard that much later.
    let pulse = device.id().is_ok_and(|id| id.to_string().starts_with("pulseaudio:"));
    let buffer_size = if pulse { BufferSize::Fixed(PULSE_FRAMES) } else { BufferSize::Default };
    if cfg!(not(target_os = "macos")) {
        ways.push((SampleFormat::F32, StreamConfig { channels: 2, sample_rate: SAMPLE_RATE as u32, buffer_size }));
    }
    if let Ok(usual) = device.default_output_config() {
        ways.push((usual.sample_format(), StreamConfig { buffer_size, ..usual.config() }));
    }
    let mut failed = anyhow!("the speakers don't say what they can play");
    for (format, config) in ways {
        let started = match format {
            SampleFormat::F32 => start::<f32>(device, config, ring, say),
            SampleFormat::I16 => start::<i16>(device, config, ring, say),
            SampleFormat::I32 => start::<i32>(device, config, ring, say),
            other => Err(anyhow!("the speakers play {other}, which Spotidwid can't")),
        };
        match started {
            Ok(stream) => return Ok(stream),
            Err(e) => failed = e,
        }
    }
    Err(failed.context("your speakers or headphones can't be used right now"))
}

fn start<T: SizedSample + FromSample<f32>>(device: &cpal::Device, config: StreamConfig, ring: &Arc<Ring>, say: &Say) -> Result<Stream> {
    let channels = usize::from(config.channels);
    let rate = config.sample_rate as usize;
    let taken = Taken { rate: config.sample_rate, channels: config.channels, sample: T::FORMAT.to_string() };
    let mut outlet = Outlet::new(ring.clone());
    let mut resampler = (rate != SAMPLE_RATE).then(|| Resampler::new(rate));
    let mut frames = vec![[0.0f32; 2]; 1024];
    let asked = Arc::<AtomicU32>::default();
    let mut trouble = Trouble { asked: asked.clone(), then: 0, since: None };
    let play = move |data: &mut [T], info: &OutputCallbackInfo| {
        asked.fetch_add(1, Relaxed);
        let time = info.timestamp();
        let mut at = Instant::now() + time.playback.saturating_duration_since(time.callback);
        for data in data.chunks_mut(frames.len() * channels) {
            let frames = &mut frames[..data.len() / channels];
            match &mut resampler {
                Some(resampler) => resampler.fill(frames, |more, after| outlet.fill(more, at + Duration::from_secs_f64(after.max(0.0)))),
                None => outlet.fill(frames, at),
            }
            at += Duration::from_secs_f64(frames.len() as f64 / rate as f64);
            for (to, [left, right]) in data.chunks_mut(channels).zip(frames) {
                match to {
                    [one] => *one = T::from_sample((*left + *right) * 0.5),
                    [l, r, others @ ..] => {
                        *l = T::from_sample(*left);
                        *r = T::from_sample(*right);
                        others.fill(T::EQUILIBRIUM);
                    }
                    [] => {}
                }
            }
        }
    };
    let say = say.clone();
    let complain = move |e: cpal::Error| match trouble.judge(e.kind(), Instant::now()) {
        Verdict::Passes => {
            log::debug!("speakers: {e}");
            if e.kind() == ErrorKind::DeviceChanged {
                say(Word::Moved);
            }
        }
        // The device's thread tries again right away, and has nothing else to do.
        Verdict::Lasts => std::thread::sleep(Duration::from_millis(2)),
        Verdict::Over => {
            log::info!("speakers: {e}");
            say(Word::Broken);
        }
    };
    let stream = device.build_output_stream::<T, _, _>(config, play, complain, Some(Duration::from_secs(5)))?;
    stream.play()?;
    *ring.taken.lock() = Some(taken);
    log::info!("playing at {rate} Hz on {channels} channels");
    Ok(stream)
}

/// Tells trouble that passes from a device that is gone. PulseAudio, for one,
/// can't say for a moment when a new sound will be heard, and that's an error.
struct Trouble {
    /// How often the device has asked for sound.
    asked: Arc<AtomicU32>,
    /// How often it had when the trouble began, and when that was.
    then: u32,
    since: Option<Instant>,
}

#[derive(Debug, PartialEq)]
enum Verdict {
    Passes,
    /// The same as just before.
    Lasts,
    /// The device can't be used any more.
    Over,
}

impl Trouble {
    fn judge(&mut self, kind: ErrorKind, now: Instant) -> Verdict {
        match kind {
            // It goes on by itself after these.
            ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged => Verdict::Passes,
            ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated => Verdict::Over,
            _ => {
                let asked = self.asked.load(Relaxed);
                match self.since.filter(|_| asked == self.then) {
                    Some(since) if now - since > PATIENCE => Verdict::Over,
                    Some(_) => Verdict::Lasts,
                    None => {
                        (self.since, self.then) = (Some(now), asked);
                        Verdict::Passes
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_card_is_listed_once() {
        let ids = ["alsa:default", "alsa:hw:CARD=0,DEV=0", "alsa:front:CARD=PCH,DEV=0", "alsa:sysdefault:CARD=PCH", "alsa:hdmi:CARD=PCH,DEV=0", "pulseaudio:headphones", "wasapi:{0.0.0}.{1}"];
        assert_eq!(ids.map(sensible), [false, false, false, true, true, true, true]);
    }

    #[test]
    fn only_lasting_trouble_ends_it() {
        let asked = Arc::<AtomicU32>::default();
        let mut trouble = Trouble { asked: asked.clone(), then: 0, since: None };
        let start = Instant::now();
        let mut judge = |kind, ms| trouble.judge(kind, start + Duration::from_millis(ms));
        assert_eq!(judge(ErrorKind::BackendError, 0), Verdict::Passes);
        assert_eq!(judge(ErrorKind::BackendError, 300), Verdict::Lasts);
        // It played since, so this is new trouble.
        asked.fetch_add(1, Relaxed);
        assert_eq!(judge(ErrorKind::BackendError, 600), Verdict::Passes);
        assert_eq!(judge(ErrorKind::Xrun, 1050), Verdict::Passes);
        assert_eq!(judge(ErrorKind::BackendError, 1100), Verdict::Over);
        // The device is gone, or another one is the default now.
        assert_eq!(judge(ErrorKind::StreamInvalidated, 1200), Verdict::Over);
    }
}
