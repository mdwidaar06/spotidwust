//! Taps the decoded audio for the visualizers and the waveform.
//!
//! Spotify's Web API audio-analysis endpoint is closed to new apps, so the
//! waveform is built from the samples librespot decodes: one peak per 100 ms,
//! filled in as the song plays and saved, so a song you've heard before shows
//! its full waveform from the start.
use parking_lot::Mutex;
use rustfft::{num_complex::Complex, Fft, FftPlanner};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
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

struct State {
    ring: Vec<f32>,
    ring_pos: usize,
    frames: usize,
    track: String,
    wave: Vec<f32>,
    bucket_peak: f32,
    emitted_upto: usize,
    level: f32,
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
                bucket_peak: 0.0,
                emitted_upto: 0,
                level: 0.0,
            }),
            fft: FftPlanner::new().plan_fft_forward(FFT_SIZE),
            window,
            cache_dir,
            loaded: Mutex::new(HashMap::new()),
        })
    }

    fn cache_file(&self, track: &str) -> PathBuf {
        let safe: String = track.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        self.cache_dir.join(format!("{safe}.json"))
    }

    /// The saved waveform of a track, peaks 0..1 per 100 ms.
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
        std::fs::read_to_string(self.cache_file(track))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn save(&self, track: &str, wave: &[f32]) {
        if track.is_empty() || wave.iter().all(|v| *v == 0.0) {
            return;
        }
        let mut merged = self.waveform_on_disk(track);
        if merged.len() < wave.len() {
            merged.resize(wave.len(), 0.0);
        }
        for (i, v) in wave.iter().enumerate() {
            merged[i] = merged[i].max(*v);
        }
        let _ = std::fs::write(self.cache_file(track), serde_json::to_vec(&merged).unwrap_or_default());
        self.loaded.lock().insert(track.to_string(), merged);
    }

    fn waveform_on_disk(&self, track: &str) -> Vec<f32> {
        std::fs::read_to_string(self.cache_file(track))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    /// Called when a new track starts or a seek lands.
    pub fn set_position(&self, track: &str, position_ms: u32) {
        let mut previous = None;
        {
            let mut state = self.state.lock();
            if state.track != track {
                previous = Some((state.track.clone(), std::mem::take(&mut state.wave)));
                state.track = track.to_string();
                state.wave = self.waveform_on_disk(track);
                state.emitted_upto = 0;
            }
            state.frames = position_ms as usize * SAMPLE_RATE / 1000;
            state.bucket_peak = 0.0;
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

    /// Interleaved stereo samples from the decoder.
    pub fn push(&self, samples: &[f64]) {
        let mut state = self.state.lock();
        let mut sum = 0.0f32;
        for &[left, right] in samples.as_chunks::<2>().0 {
            let mono = ((left + right) * 0.5) as f32;
            sum += mono * mono;
            let pos = state.ring_pos;
            state.ring[pos] = mono;
            state.ring_pos = (pos + 1) % FFT_SIZE;
            state.bucket_peak = state.bucket_peak.max(mono.abs());
            state.frames += 1;
            if state.frames.is_multiple_of(BUCKET_FRAMES) {
                let index = state.frames / BUCKET_FRAMES - 1;
                if state.wave.len() <= index {
                    state.wave.resize(index + 1, 0.0);
                }
                let peak = state.bucket_peak.min(1.0);
                state.wave[index] = state.wave[index].max(peak);
                state.bucket_peak = 0.0;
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

    /// A snapshot for the UI: spectrum bands, oscilloscope and new waveform peaks.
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
