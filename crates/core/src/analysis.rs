//! Taps the decoded audio for the visualizers and the waveform.
//!
//! Spotify's Web API audio-analysis endpoint is closed to new apps, so the
//! waveform is built from the samples librespot decodes: its loudness (RMS)
//! per 100 ms, filled in as the song plays and saved, so a song you've heard
//! before shows its waveform from the start. Once librespot has the whole file
//! cached, [`crate::fullwave`] measures all of it and [`Analyzer::set_full`]
//! replaces the progressive values for good.
use parking_lot::Mutex;
use rustfft::{num_complex::Complex, Fft, FftPlanner};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const SAMPLE_RATE: usize = 44_100;
pub const BUCKET_FRAMES: usize = SAMPLE_RATE / 10;
const FFT_SIZE: usize = 2048;
pub const BANDS: usize = 64;
const SCOPE: usize = 256;

#[derive(Clone, Serialize, Default)]
pub struct Frame {
    pub spectrum: Vec<f32>,
    pub scope: Vec<f32>,
    pub level: f32,
    pub track: String,
    pub bucket_start: usize,
    pub buckets: Vec<f32>,
}

/// Waveforms kept in memory besides the current song's.
const KEPT: usize = 50;

/// Saves a waveform in one go: a crash leaves the old file or the new one,
/// never half of one.
fn write_wave(path: &Path, wave: &[f32]) {
    // Three decimals are plenty for bars a few pixels high, and a third of the size.
    let short: Vec<f32> = wave.iter().map(|v| (v * 1000.0).round() / 1000.0).collect();
    let part = path.with_extension("part");
    let _ = serde_json::to_vec(&short).map_err(std::io::Error::from).and_then(|bytes| std::fs::write(&part, bytes)).and_then(|()| std::fs::rename(&part, path));
}

struct State {
    ring: Vec<f32>,
    ring_pos: usize,
    frames: usize,
    track: String,
    wave: Vec<f32>,
    /// Sum of squares in the 100 ms being measured.
    bucket_sq: f32,
    emitted_upto: usize,
    level: f32,
    /// The wave came from the whole file, so playback doesn't touch it.
    full: bool,
}

pub struct Analyzer {
    state: Mutex<State>,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    cache_dir: PathBuf,
    loaded: Mutex<HashMap<String, Vec<f32>>>,
}

impl Analyzer {
    pub fn new(cache_dir: PathBuf) -> Arc<Self> {
        let _ = std::fs::create_dir_all(&cache_dir);
        let window = (0..FFT_SIZE)
            .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / FFT_SIZE as f32).cos())
            .collect();
        Arc::new(Self {
            state: Mutex::new(State {
                ring: vec![0.0; FFT_SIZE],
                ring_pos: 0,
                frames: 0,
                track: String::new(),
                wave: Vec::new(),
                bucket_sq: 0.0,
                emitted_upto: 0,
                level: 0.0,
                full: false,
            }),
            fft: FftPlanner::new().plan_fft_forward(FFT_SIZE),
            window,
            cache_dir,
            loaded: Mutex::new(HashMap::new()),
        })
    }

    /// v2: loudness rather than peaks, so older peak files are left alone.
    fn file(&self, track: &str, kind: &str) -> PathBuf {
        let safe: String = track.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        self.cache_dir.join(format!("{safe}.{kind}.json"))
    }

    /// What playback has measured so far.
    fn cache_file(&self, track: &str) -> PathBuf {
        self.file(track, "v2")
    }

    fn full_file(&self, track: &str) -> PathBuf {
        self.file(track, "full.v2")
    }

    /// Whether the whole song has been measured.
    pub fn has_full(&self, track: &str) -> bool {
        !track.is_empty() && self.full_file(track).is_file()
    }

    /// The whole song's waveform, measured from the file: it replaces whatever
    /// playback had filled in, and playback stops adding to them.
    pub fn set_full(&self, track: &str, wave: Vec<f32>) {
        if track.is_empty() || wave.is_empty() {
            return;
        }
        write_wave(&self.full_file(track), &wave);
        {
            let mut state = self.state.lock();
            if state.track == track {
                state.wave = wave.clone();
                state.full = true;
                state.emitted_upto = 0;
            }
        }
        self.keep(track, wave);
    }

    /// Keeps a waveform at hand, for songs heard lately.
    fn keep(&self, track: &str, wave: Vec<f32>) {
        let mut loaded = self.loaded.lock();
        if loaded.len() >= KEPT {
            loaded.clear(); // they're on disk too
        }
        loaded.insert(track.to_string(), wave);
    }

    /// The saved waveform of a track: loudness 0..1 per 100 ms.
    pub fn waveform(&self, track: &str) -> Vec<f32> {
        {
            let state = self.state.lock();
            if state.track == track {
                return state.wave.clone();
            }
        }
        if let Some(wave) = self.loaded.lock().get(track) {
            return wave.clone();
        }
        self.waveform_on_disk(track)
    }

    fn save(&self, track: &str, wave: &[f32]) {
        if track.is_empty() || wave.iter().all(|v| *v == 0.0) || self.has_full(track) {
            return;
        }
        let mut merged = self.waveform_on_disk(track);
        if merged.len() < wave.len() {
            merged.resize(wave.len(), 0.0);
        }
        for (i, v) in wave.iter().enumerate() {
            merged[i] = merged[i].max(*v);
        }
        write_wave(&self.cache_file(track), &merged);
        self.keep(track, merged);
    }

    fn waveform_on_disk(&self, track: &str) -> Vec<f32> {
        let read = |path: PathBuf| -> Option<Vec<f32>> {
            let wave = serde_json::from_slice(&std::fs::read(&path).ok()?).ok();
            if wave.is_none() {
                // Half a file, from a crash: without it the song is measured again.
                let _ = std::fs::remove_file(path);
            }
            wave
        };
        read(self.full_file(track)).or_else(|| read(self.cache_file(track))).unwrap_or_default()
    }

    /// Called when a new track starts or a seek lands.
    pub fn set_position(&self, track: &str, position_ms: u32) {
        // Read before taking the lock: the audio waits for it, not for a disk.
        let new = self.state.lock().track != track;
        let mut saved = new.then(|| (self.waveform_on_disk(track), self.has_full(track)));
        let mut previous = None;
        {
            let mut state = self.state.lock();
            if let Some((wave, full)) = saved.take().filter(|_| state.track != track) {
                previous = Some((state.track.clone(), std::mem::replace(&mut state.wave, wave)));
                state.track = track.to_string();
                state.full = full;
                state.emitted_upto = 0;
            }
            state.frames = position_ms as usize * SAMPLE_RATE / 1000;
            state.bucket_sq = 0.0;
        }
        if let Some((track, wave)) = previous {
            self.save(&track, &wave);
        }
    }

    pub fn flush(&self) {
        let (track, wave) = {
            let state = self.state.lock();
            (state.track.clone(), state.wave.clone())
        };
        self.save(&track, &wave);
    }

    /// Interleaved stereo samples on their way to the speakers, after a
    /// volume of `gain` (0..1). The waveform undoes it; at (almost) no volume
    /// there's nothing to measure, so they're left alone.
    pub fn push(&self, samples: &[f64], gain: f64) {
        let mut state = self.state.lock();
        let measure = !state.full && gain >= 0.01;
        let undo = if measure { (1.0 / gain) as f32 } else { 0.0 };
        let mut sum = 0.0f32;
        for &[left, right] in samples.as_chunks::<2>().0 {
            let mono = ((left + right) * 0.5) as f32;
            sum += mono * mono;
            let pos = state.ring_pos;
            state.ring[pos] = mono;
            state.ring_pos = (pos + 1) % FFT_SIZE;
            state.bucket_sq += mono * mono;
            state.frames += 1;
            if state.frames.is_multiple_of(BUCKET_FRAMES) {
                if measure {
                    let index = state.frames / BUCKET_FRAMES - 1;
                    if state.wave.len() <= index {
                        state.wave.resize(index + 1, 0.0);
                    }
                    let rms = ((state.bucket_sq / BUCKET_FRAMES as f32).sqrt() * undo).min(1.0);
                    state.wave[index] = state.wave[index].max(rms);
                }
                state.bucket_sq = 0.0;
            }
        }
        let count = (samples.len() / 2).max(1) as f32;
        let rms = (sum / count).sqrt();
        state.level = state.level * 0.7 + rms * 0.3;
    }

    pub fn silence(&self) {
        let mut state = self.state.lock();
        state.ring.iter_mut().for_each(|s| *s = 0.0);
        state.level = 0.0;
    }

    /// A snapshot for the UI: spectrum bands, oscilloscope and new waveform values.
    pub fn frame(&self) -> Frame {
        let (ordered, level, track, bucket_start, buckets) = {
            let mut state = self.state.lock();
            let mut ordered = Vec::with_capacity(FFT_SIZE);
            ordered.extend_from_slice(&state.ring[state.ring_pos..]);
            ordered.extend_from_slice(&state.ring[..state.ring_pos]);
            let start = state.emitted_upto.min(state.wave.len());
            // Send everything since the last frame (and the whole wave on a new track).
            let buckets = state.wave[start..].to_vec();
            state.emitted_upto = state.wave.len().saturating_sub(1);
            (ordered, state.level, state.track.clone(), start, buckets)
        };
        let mut buffer: Vec<Complex<f32>> = ordered
            .iter()
            .zip(&self.window)
            .map(|(s, w)| Complex::new(s * w, 0.0))
            .collect();
        self.fft.process(&mut buffer);
        let half = FFT_SIZE / 2;
        let mut spectrum = vec![0.0f32; BANDS];
        // Log-spaced bands from ~40 Hz to ~16 kHz.
        let min_bin = 2.0f32;
        let max_bin = (16_000.0 / (SAMPLE_RATE as f32 / FFT_SIZE as f32)).min(half as f32);
        for (band, out) in spectrum.iter_mut().enumerate() {
            let lo = min_bin * (max_bin / min_bin).powf(band as f32 / BANDS as f32);
            let hi = min_bin * (max_bin / min_bin).powf((band + 1) as f32 / BANDS as f32);
            let (lo, hi) = (lo as usize, (hi as usize).max(lo as usize + 1));
            let peak = buffer[lo..hi.min(half)]
                .iter()
                .map(|c| c.norm())
                .fold(0.0f32, f32::max);
            let db = 20.0 * (peak / (FFT_SIZE as f32 / 4.0) + 1e-9).log10();
            *out = ((db + 70.0) / 70.0).clamp(0.0, 1.0);
        }
        let step = FFT_SIZE / SCOPE;
        let scope = ordered.iter().step_by(step).copied().collect();
        Frame { spectrum, scope, level, track, bucket_start, buckets }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn analyzer(name: &str) -> Arc<Analyzer> {
        let dir = std::env::temp_dir().join(format!("spotidwid-analysis-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Analyzer::new(dir)
    }

    /// 100 ms of a constant level, already turned down by `gain`.
    fn tenth(level: f64, gain: f64) -> Vec<f64> {
        vec![level * gain; BUCKET_FRAMES * 2]
    }

    #[test]
    fn the_waveform_ignores_the_volume_knob() {
        let a = analyzer("volume");
        a.set_position("song", 0);
        a.push(&tenth(0.5, 1.0), 1.0);
        a.push(&tenth(0.5, 0.25), 0.25);
        // Muted: nothing to measure, so the slot stays empty.
        a.push(&tenth(0.5, 0.0), 0.0);
        let wave = a.waveform("song");
        assert_eq!(wave.len(), 2);
        assert!((wave[0] - 0.5).abs() < 1e-4 && (wave[1] - 0.5).abs() < 1e-4, "{wave:?}");
    }

    #[test]
    fn a_measured_wave_replaces_the_progressive_one_for_good() {
        let a = analyzer("full");
        a.set_position("song", 0);
        a.push(&tenth(0.2, 1.0), 1.0);
        a.set_full("song", vec![0.7, 0.3, 0.6]);
        assert!(a.has_full("song"));
        a.push(&tenth(0.9, 1.0), 1.0);
        assert_eq!(a.waveform("song"), vec![0.7, 0.3, 0.6]);
        // The next frame sends the measured wave from the start.
        let frame = a.frame();
        assert_eq!((frame.bucket_start, frame.buckets), (0, vec![0.7, 0.3, 0.6]));
        // Another song and back: it comes from disk, still measured.
        a.set_position("other", 0);
        a.set_position("song", 0);
        assert_eq!(a.waveform("song"), vec![0.7, 0.3, 0.6]);
    }

    #[test]
    fn a_damaged_file_is_measured_again() {
        let a = analyzer("damaged");
        std::fs::write(a.full_file("song"), "[0.7,0.").unwrap();
        assert!(a.has_full("song"));
        a.set_position("song", 0);
        assert!(!a.has_full("song"));
        a.push(&tenth(0.2, 1.0), 1.0);
        assert_eq!(a.waveform("song").len(), 1);
    }
}
