//! The computer's speakers or headphones.
use super::resample::Resampler;
use super::ring::{Outlet, Ring};
use super::Broken;
use crate::listen::SAMPLE_RATE;
use anyhow::{anyhow, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, ErrorKind, FromSample, OutputCallbackInfo, SampleFormat, SizedSample, Stream, StreamConfig};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Trouble that lasts longer than this, without a sound in between, won't pass.
const PATIENCE: Duration = Duration::from_millis(400);

/// Plays what's in the ring on the device the computer uses by default, for as
/// long as the stream is kept. `broken` is called once that's over: the device
/// is gone, or another one is the default now.
pub fn open(ring: &Arc<Ring>, broken: Broken) -> Result<Stream> {
    let device = cpal::default_host().default_output_device().context("this computer has no speakers or headphones")?;
    let mut ways = Vec::new();
    // Windows and Linux change the rate themselves if they have to. A Mac
    // would switch the device over, for every other program too.
    if cfg!(not(target_os = "macos")) {
        ways.push((SampleFormat::F32, StreamConfig { channels: 2, sample_rate: SAMPLE_RATE as u32, buffer_size: BufferSize::Default }));
    }
    if let Ok(usual) = device.default_output_config() {
        ways.push((usual.sample_format(), usual.config()));
    }
    let mut failed = anyhow!("the speakers don't say what they can play");
    for (format, config) in ways {
        let started = match format {
            SampleFormat::F32 => start::<f32>(&device, config, ring, &broken),
            SampleFormat::I16 => start::<i16>(&device, config, ring, &broken),
            SampleFormat::I32 => start::<i32>(&device, config, ring, &broken),
            other => Err(anyhow!("the speakers play {other}, which Spotidwid can't")),
        };
        match started {
            Ok(stream) => return Ok(stream),
            Err(e) => failed = e,
        }
    }
    Err(failed.context("your speakers or headphones can't be used right now"))
}

fn start<T: SizedSample + FromSample<f32>>(device: &cpal::Device, config: StreamConfig, ring: &Arc<Ring>, broken: &Broken) -> Result<Stream> {
    let channels = usize::from(config.channels);
    let rate = config.sample_rate as usize;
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
    let broken = broken.clone();
    let complain = move |e: cpal::Error| match trouble.judge(e.kind(), Instant::now()) {
        Verdict::Passes => log::debug!("speakers: {e}"),
        // The device's thread tries again right away, and has nothing else to do.
        Verdict::Lasts => std::thread::sleep(Duration::from_millis(2)),
        Verdict::Over => {
            log::info!("speakers: {e}");
            broken();
        }
    };
    let stream = device.build_output_stream::<T, _, _>(config, play, complain, Some(Duration::from_secs(5)))?;
    stream.play()?;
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
