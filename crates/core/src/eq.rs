//! A 10-band graphic equalizer applied to the decoded audio of the built-in
//! player, before the visualizers and the speakers. Bands are RBJ biquads: a
//! low shelf, eight peaking filters and a high shelf, ±12 dB each, plus a
//! preamp. Changes apply within one packet, with no clicks from resetting the
//! filter state.
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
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

/// A named starting point for the equalizer: band gains and a preamp that
/// keeps the boosts from clipping.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preset {
    /// Stored in `EqSettings::preset`; letters, digits and dashes only.
    pub id: &'static str,
    pub name: &'static str,
    pub bands: [f64; 10],
    pub preamp: f64,
}

impl Preset {
    pub fn find(id: &str) -> Option<&'static Preset> {
        PRESETS.iter().find(|p| p.id == id)
    }
}

/// The presets, flat first.
pub static PRESETS: [Preset; 15] = [
    Preset { id: "flat", name: "Flat", bands: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], preamp: 0.0 },
    Preset { id: "bass-boost", name: "Bass boost", bands: [6.0, 5.0, 4.0, 2.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0], preamp: -4.0 },
    Preset { id: "bass-reducer", name: "Bass reducer", bands: [-6.0, -5.0, -4.0, -2.0, -0.5, 0.0, 0.0, 0.0, 0.0, 0.0], preamp: 0.0 },
    Preset { id: "treble-boost", name: "Treble boost", bands: [0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 2.0, 4.0, 5.0, 6.0], preamp: -4.0 },
    Preset { id: "vocal", name: "Vocal", bands: [-2.0, -2.0, -1.0, 1.0, 3.0, 3.5, 3.0, 1.5, 0.0, -1.0], preamp: -2.0 },
    Preset { id: "rock", name: "Rock", bands: [4.5, 3.5, 2.0, 0.0, -1.0, -0.5, 1.0, 2.5, 3.5, 4.0], preamp: -3.0 },
    Preset { id: "pop", name: "Pop", bands: [-1.0, 0.0, 1.5, 3.0, 3.5, 2.5, 1.0, 0.0, -0.5, -1.0], preamp: -2.0 },
    Preset { id: "electronic", name: "Electronic", bands: [5.0, 4.0, 1.5, 0.0, -1.5, 1.0, 0.5, 1.5, 4.0, 5.0], preamp: -4.0 },
    Preset { id: "hip-hop", name: "Hip-hop", bands: [5.0, 4.5, 2.0, 3.0, -1.0, -1.0, 1.0, -0.5, 2.0, 3.0], preamp: -4.0 },
    Preset { id: "jazz", name: "Jazz", bands: [3.0, 2.0, 1.0, 2.0, -1.5, -1.5, 0.0, 1.0, 2.0, 3.0], preamp: -2.0 },
    Preset { id: "classical", name: "Classical", bands: [4.0, 3.0, 2.5, 1.5, -1.0, -1.0, 0.0, 2.0, 3.0, 3.5], preamp: -3.0 },
    Preset { id: "acoustic", name: "Acoustic", bands: [4.0, 3.5, 2.5, 1.0, 1.5, 1.5, 2.5, 3.0, 2.5, 1.5], preamp: -3.0 },
    Preset { id: "loudness", name: "Loudness", bands: [5.0, 3.5, 0.0, 0.0, -2.0, 0.0, -1.0, -4.0, 4.0, 1.5], preamp: -3.0 },
    Preset { id: "late-night", name: "Late night", bands: [-3.0, -2.0, 0.0, 1.5, 2.0, 2.0, 1.5, 0.0, -2.0, -3.0], preamp: 0.0 },
    Preset { id: "small-speakers", name: "Small speakers", bands: [5.5, 4.5, 3.5, 2.0, 1.0, 0.0, -1.0, -2.0, -2.5, -3.0], preamp: -4.0 },
];

/// The frequency response of a set of band gains: what `EqState` does to the
/// sound, for drawing the curve. The filters are built once; `db_at` is cheap.
#[derive(Clone)]
pub struct Response {
    preamp: f64,
    filters: Vec<Coeffs>,
}

impl Response {
    pub fn new(bands: &[f64], preamp: f64) -> Self {
        let filters = FREQUENCIES
            .iter()
            .zip(bands)
            .enumerate()
            .filter(|(_, (_, gain))| **gain != 0.0)
            .map(|(i, (&freq, &gain))| coeffs(shape(i), freq, gain))
            .collect();
        Self { preamp, filters }
    }

    /// The whole chain's gain at `freq` Hz, in dB: the preamp plus each band.
    pub fn db_at(&self, freq: f64) -> f64 {
        // |H(e^jw)| of each biquad: (b0 + b1 z^-1 + b2 z^-2) / (1 + a1 z^-1 + a2 z^-2).
        let w = 2.0 * PI * freq / SAMPLE_RATE;
        let (s1, c1) = w.sin_cos();
        let (s2, c2) = (2.0 * w).sin_cos();
        self.filters.iter().fold(self.preamp, |total, c| {
            let num = (c.b0 + c.b1 * c1 + c.b2 * c2).hypot(c.b1 * s1 + c.b2 * s2);
            let den = (1.0 + c.a1 * c1 + c.a2 * c2).hypot(c.a1 * s1 + c.a2 * s2);
            total + 20.0 * (num / den).log10()
        })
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

/// A low shelf at the bottom, a high shelf at the top, peaks between.
fn shape(band: usize) -> Shape {
    match band {
        0 => Shape::LowShelf,
        9 => Shape::HighShelf,
        _ => Shape::Peak,
    }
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

/// Shared between the settings command and the audio thread. Every output
/// device has settings of its own, by its id.
#[derive(Default)]
pub struct Equalizer {
    desk: Mutex<Desk>,
    version: AtomicU64,
}

#[derive(Default)]
struct Desk {
    settings: EqSettings,
    /// The device that plays, once that's known.
    device: Option<String>,
    devices: BTreeMap<String, EqSettings>,
}

impl Equalizer {
    pub fn new(settings: EqSettings, devices: BTreeMap<String, EqSettings>) -> Self {
        Self { desk: Mutex::new(Desk { settings: settings.sanitized(), device: None, devices }), version: AtomicU64::new(1) }
    }

    /// Changes the settings, for the device that plays from now on.
    pub fn set(&self, settings: EqSettings) {
        let mut desk = self.desk.lock();
        desk.settings = settings.sanitized();
        if let Some(device) = desk.device.clone() {
            let settings = desk.settings.clone();
            desk.devices.insert(device, settings);
        }
        self.version.fetch_add(1, Ordering::Release);
    }

    /// It plays on this device now, with the settings that has. A new one
    /// starts with those there are.
    pub fn plays_on(&self, device: &str) {
        let mut desk = self.desk.lock();
        if desk.device.as_deref() == Some(device) {
            return;
        }
        desk.device = Some(device.into());
        match desk.devices.get(device).cloned() {
            Some(own) => desk.settings = own.sanitized(),
            None => {
                let settings = desk.settings.clone();
                desk.devices.insert(device.into(), settings);
            }
        }
        self.version.fetch_add(1, Ordering::Release);
    }

    pub fn get(&self) -> EqSettings {
        self.desk.lock().settings.clone()
    }

    /// Every device's own settings, to be saved.
    pub fn devices(&self) -> BTreeMap<String, EqSettings> {
        self.desk.lock().devices.clone()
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
            self.coeffs[i] = coeffs(shape(i), freq, gain);
        }
    }

    /// Filters stereo sound in place.
    pub fn process(&mut self, eq: &Equalizer, frames: &mut [[f32; CHANNELS]]) {
        self.refresh(eq);
        if self.flat {
            return;
        }
        for frame in frames {
            for (sample, history) in frame.iter_mut().zip(&mut self.history) {
                let mut x = f64::from(*sample) * self.preamp;
                for (c, h) in self.coeffs.iter().zip(history.iter_mut()) {
                    let y = c.b0 * x + c.b1 * h.x1 + c.b2 * h.x2 - c.a1 * h.y1 - c.a2 * h.y2;
                    h.x2 = h.x1;
                    h.x1 = x;
                    h.y2 = h.y1;
                    h.y1 = y;
                    x = y;
                }
                *sample = soft(x as f32);
            }
        }
    }
}

/// Bends what would go past full scale, so it never breaks off.
pub fn soft(x: f32) -> f32 {
    if x.abs() <= 0.9 { x } else { x.signum() * (0.9 + 0.1 * ((x.abs() - 0.9) / 0.1).tanh()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_device_keeps_its_own() {
        let with = |preset: &str| EqSettings { enabled: true, preset: preset.into(), ..EqSettings::default() };
        let eq = Equalizer::new(with("rock"), BTreeMap::new());
        eq.plays_on("speakers");
        // New headphones start with what there is, and changing them leaves the speakers alone.
        eq.plays_on("headphones");
        assert_eq!(eq.get().preset, "rock");
        eq.set(with("jazz"));
        eq.plays_on("speakers");
        assert_eq!(eq.get().preset, "rock");
        // The next time the app starts as well.
        let eq = Equalizer::new(eq.get(), eq.devices());
        eq.plays_on("headphones");
        assert_eq!(eq.get().preset, "jazz");
        assert_eq!(eq.devices().len(), 2);
    }

    fn tone(freq: f64, frames: usize) -> Vec<[f32; 2]> {
        (0..frames).map(|i| [0.25 * (2.0 * PI * freq * i as f64 / SAMPLE_RATE).sin() as f32; 2]).collect()
    }
    fn rms(s: &[[f32; 2]]) -> f64 {
        (s.iter().flatten().map(|x| f64::from(x * x)).sum::<f64>() / (2 * s.len()) as f64).sqrt()
    }

    #[test]
    fn flat_or_disabled_leaves_audio_alone() {
        let eq = Equalizer::new(EqSettings { enabled: false, bands: vec![12.0; 10], ..Default::default() }, BTreeMap::new());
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
        let eq = Equalizer::new(EqSettings { enabled: true, bands, preamp: 0.0, preset: "custom".into() }, BTreeMap::new());
        let mut state = EqState::default();
        let mut boosted = tone(1000.0, 44100);
        let mut other = tone(60.0, 44100);
        state.process(&eq, &mut boosted);
        let mut state2 = EqState::default();
        state2.process(&eq, &mut other);
        let before = rms(&tone(1000.0, 44100)[22050..]);
        assert!(rms(&boosted[22050..]) > before * 1.8, "1 kHz should be about +9 dB");
        assert!((rms(&other[22050..]) / rms(&tone(60.0, 44100)[22050..]) - 1.0).abs() < 0.15, "60 Hz mostly untouched");
    }

    #[test]
    fn output_never_clips() {
        let eq = Equalizer::new(EqSettings { enabled: true, bands: vec![12.0; 10], preamp: 12.0, preset: "x".into() }, BTreeMap::new());
        let mut state = EqState::default();
        let mut s = tone(100.0, 44100);
        state.process(&eq, &mut s);
        assert!(s.iter().flatten().all(|x| x.abs() <= 1.0));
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

    #[test]
    fn presets_stay_within_twelve_db() {
        let mut ids = std::collections::HashSet::new();
        for p in &PRESETS {
            assert!(ids.insert(p.id), "{} is listed twice", p.id);
            assert!(p.bands.iter().chain([&p.preamp]).all(|g| (-12.0..=12.0).contains(g)), "{} goes past 12 dB", p.id);
            let s = EqSettings { enabled: true, bands: p.bands.to_vec(), preamp: p.preamp, preset: p.id.into() };
            assert_eq!(s.clone().sanitized(), s, "{} changes when sanitized", p.id);
            assert_eq!(Preset::find(p.id), Some(p));
        }
        assert_eq!(PRESETS[0].id, EqSettings::default().preset);
        assert!(PRESETS[0].bands.iter().all(|b| *b == 0.0) && PRESETS[0].preamp == 0.0);
        assert_eq!(Preset::find("custom"), None);
    }

    #[test]
    fn flat_response_is_zero_db() {
        let r = Response::new(&[0.0; 10], 0.0);
        for f in [20.0, 100.0, 1000.0, 10_000.0, 20_000.0] {
            assert!(r.db_at(f).abs() < 1e-9, "{f} Hz");
        }
    }

    #[test]
    fn response_peaks_at_the_boosted_band() {
        let mut bands = [0.0; 10];
        bands[5] = 6.0; // 1 kHz
        let r = Response::new(&bands, 0.0);
        assert!((r.db_at(1000.0) - 6.0).abs() < 0.01, "{}", r.db_at(1000.0));
        assert!(r.db_at(40.0).abs() < 0.1, "{}", r.db_at(40.0));
        assert!(r.db_at(15_000.0).abs() < 0.2, "{}", r.db_at(15_000.0));
        // The preamp moves the whole curve.
        let lower = Response::new(&bands, -4.0);
        for f in [50.0, 1000.0, 9000.0] {
            assert!((lower.db_at(f) - r.db_at(f) + 4.0).abs() < 1e-9);
        }
    }

    #[test]
    fn shelves_hold_their_gain_past_the_ends() {
        let mut bands = [0.0; 10];
        bands[0] = -9.0;
        bands[9] = 9.0;
        let r = Response::new(&bands, 0.0);
        assert!((r.db_at(20.0) + 9.0).abs() < 1.0, "{}", r.db_at(20.0));
        assert!((r.db_at(20_000.0) - 9.0).abs() < 1.0, "{}", r.db_at(20_000.0));
        assert!(r.db_at(1000.0).abs() < 0.1, "{}", r.db_at(1000.0));
    }

    #[test]
    fn response_matches_what_the_filters_do() {
        let p = Preset::find("rock").unwrap();
        let eq = Equalizer::new(EqSettings { enabled: true, bands: p.bands.to_vec(), preamp: p.preamp, preset: p.id.into() }, BTreeMap::new());
        let r = Response::new(&p.bands, p.preamp);
        for freq in [60.0, 440.0, 3000.0, 12_000.0] {
            let mut state = EqState::default();
            let mut s = tone(freq, 44100);
            state.process(&eq, &mut s);
            let measured = 20.0 * (rms(&s[22050..]) / rms(&tone(freq, 44100)[22050..])).log10();
            assert!((measured - r.db_at(freq)).abs() < 0.05, "{freq} Hz: filters {measured:.3} dB, curve {:.3} dB", r.db_at(freq));
        }
    }
}
