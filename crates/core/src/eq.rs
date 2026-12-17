//! A 10-band graphic equalizer applied to the decoded audio of the built-in
//! player, before the visualizers and the speakers. Bands are RBJ biquads: a
//! low shelf, eight peaking filters and a high shelf, ±12 dB each, plus a
//! preamp. Changes apply within one packet, with no clicks from resetting the
//! filter state.
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::sync::atomic::{AtomicU64, Ordering};

pub const FREQUENCIES: [f64; 10] = [32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
const SAMPLE_RATE: f64 = 44_100.0;
const CHANNELS: usize = 2;
const Q: f64 = 1.1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct EqSettings {
    pub enabled: bool,
    /// dB per band, -12..12, low to high.
    pub bands: Vec<f64>,
    /// dB, -12..12. Lower it when boosting to avoid clipping.
    pub preamp: f64,
    pub preset: String,
}

impl Default for EqSettings {
    fn default() -> Self {
        Self { enabled: false, bands: vec![0.0; 10], preamp: 0.0, preset: "flat".into() }
    }
}

impl EqSettings {
    pub fn sanitized(mut self) -> Self {
        self.bands.resize(10, 0.0);
        for b in &mut self.bands {
            *b = if b.is_finite() { b.clamp(-12.0, 12.0) } else { 0.0 };
        }
        self.preamp = if self.preamp.is_finite() { self.preamp.clamp(-12.0, 12.0) } else { 0.0 };
        self.preset = self.preset.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(32).collect();
        self
    }
    fn is_flat(&self) -> bool {
        !self.enabled || (self.preamp.abs() < 0.01 && self.bands.iter().all(|b| b.abs() < 0.01))
    }
}

#[derive(Clone, Copy, Default)]
struct Coeffs {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

#[derive(Clone, Copy, Default)]
struct History {
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

#[derive(Clone, Copy)]
enum Shape {
    LowShelf,
    Peak,
    HighShelf,
}

fn coeffs(shape: Shape, freq: f64, gain_db: f64) -> Coeffs {
    let a = 10f64.powf(gain_db / 40.0);
    let w0 = 2.0 * PI * freq.min(SAMPLE_RATE * 0.45) / SAMPLE_RATE;
    let (sin, cos) = w0.sin_cos();
    let alpha = sin / (2.0 * Q);
    let (b0, b1, b2, a0, a1, a2) = match shape {
        Shape::Peak => (1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a),
        Shape::LowShelf => {
            let s = 2.0 * a.sqrt() * alpha;
            (
                a * ((a + 1.0) - (a - 1.0) * cos + s),
                2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
                a * ((a + 1.0) - (a - 1.0) * cos - s),
                (a + 1.0) + (a - 1.0) * cos + s,
                -2.0 * ((a - 1.0) + (a + 1.0) * cos),
                (a + 1.0) + (a - 1.0) * cos - s,
            )
        }
        Shape::HighShelf => {
            let s = 2.0 * a.sqrt() * alpha;
            (
                a * ((a + 1.0) + (a - 1.0) * cos + s),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
                a * ((a + 1.0) + (a - 1.0) * cos - s),
                (a + 1.0) - (a - 1.0) * cos + s,
                2.0 * ((a - 1.0) - (a + 1.0) * cos),
                (a + 1.0) - (a - 1.0) * cos - s,
            )
        }
    };
    Coeffs { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0 }
}

/// Shared between the settings command and the audio thread.
#[derive(Default)]
pub struct Equalizer {
    settings: Mutex<EqSettings>,
    version: AtomicU64,
}

impl Equalizer {
    pub fn new(settings: EqSettings) -> Self {
        Self { settings: Mutex::new(settings.sanitized()), version: AtomicU64::new(1) }
    }
    pub fn set(&self, settings: EqSettings) {
        *self.settings.lock() = settings.sanitized();
        self.version.fetch_add(1, Ordering::Release);
    }
    pub fn get(&self) -> EqSettings {
        self.settings.lock().clone()
    }
}

/// The filter state one audio stream keeps between packets.
pub struct EqState {
    version: u64,
    flat: bool,
    preamp: f64,
    coeffs: [Coeffs; 10],
    history: [[History; 10]; CHANNELS],
}

impl Default for EqState {
    fn default() -> Self {
        Self { version: 0, flat: true, preamp: 1.0, coeffs: [Coeffs::default(); 10], history: [[History::default(); 10]; CHANNELS] }
    }
}

impl EqState {
    fn refresh(&mut self, eq: &Equalizer) {
        let version = eq.version.load(Ordering::Acquire);
        if version == self.version {
            return;
        }
        self.version = version;
        let s = eq.get();
        self.flat = s.is_flat();
        self.preamp = 10f64.powf(s.preamp / 20.0);
        for (i, (&freq, &gain)) in FREQUENCIES.iter().zip(s.bands.iter()).enumerate() {
            let shape = match i {
                0 => Shape::LowShelf,
                9 => Shape::HighShelf,
                _ => Shape::Peak,
            };
            self.coeffs[i] = coeffs(shape, freq, gain);
        }
    }

    /// Filters interleaved stereo samples in place.
    pub fn process(&mut self, eq: &Equalizer, samples: &mut [f64]) {
        self.refresh(eq);
        if self.flat {
            return;
        }
        for (n, sample) in samples.iter_mut().enumerate() {
            let history = &mut self.history[n % CHANNELS];
            let mut x = *sample * self.preamp;
            for (c, h) in self.coeffs.iter().zip(history.iter_mut()) {
                let y = c.b0 * x + c.b1 * h.x1 + c.b2 * h.x2 - c.a1 * h.y1 - c.a2 * h.y2;
                h.x2 = h.x1;
                h.x1 = x;
                h.y2 = h.y1;
                h.y1 = y;
                x = y;
            }
            // Soft-clip anything that would go past full scale.
            *sample = if x.abs() <= 0.9 { x } else { x.signum() * (0.9 + 0.1 * ((x.abs() - 0.9) / 0.1).tanh()) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(freq: f64, frames: usize) -> Vec<f64> {
        (0..frames * 2).map(|i| 0.25 * (2.0 * PI * freq * (i / 2) as f64 / SAMPLE_RATE).sin()).collect()
    }
    fn rms(s: &[f64]) -> f64 {
        (s.iter().map(|x| x * x).sum::<f64>() / s.len() as f64).sqrt()
    }

    #[test]
    fn flat_or_disabled_leaves_audio_alone() {
        let eq = Equalizer::new(EqSettings { enabled: false, bands: vec![12.0; 10], ..Default::default() });
        let mut state = EqState::default();
        let original = tone(1000.0, 4410);
        let mut s = original.clone();
        state.process(&eq, &mut s);
        assert_eq!(s, original);
    }

    #[test]
    fn boosting_a_band_raises_that_frequency() {
        let mut bands = vec![0.0; 10];
        bands[5] = 9.0; // 1 kHz
        let eq = Equalizer::new(EqSettings { enabled: true, bands, preamp: 0.0, preset: "custom".into() });
        let mut state = EqState::default();
        let mut boosted = tone(1000.0, 44100);
        let mut other = tone(60.0, 44100);
        state.process(&eq, &mut boosted);
        let mut state2 = EqState::default();
        state2.process(&eq, &mut other);
        let before = rms(&tone(1000.0, 44100)[44100..]);
        assert!(rms(&boosted[44100..]) > before * 1.8, "1 kHz should be about +9 dB");
        assert!((rms(&other[44100..]) / rms(&tone(60.0, 44100)[44100..]) - 1.0).abs() < 0.15, "60 Hz mostly untouched");
    }

    #[test]
    fn output_never_clips() {
        let eq = Equalizer::new(EqSettings { enabled: true, bands: vec![12.0; 10], preamp: 12.0, preset: "x".into() });
        let mut state = EqState::default();
        let mut s = tone(100.0, 44100);
        state.process(&eq, &mut s);
        assert!(s.iter().all(|x| x.abs() <= 1.0));
    }

    #[test]
    fn sanitizes_bad_input() {
        let s = EqSettings { enabled: true, bands: vec![f64::NAN, 40.0], preamp: -99.0, preset: "a b/c".into() }.sanitized();
        assert_eq!(s.bands.len(), 10);
        assert_eq!(s.bands[0], 0.0);
        assert_eq!(s.bands[1], 12.0);
        assert_eq!(s.preamp, -12.0);
        assert_eq!(s.preset, "abc");
    }
}
