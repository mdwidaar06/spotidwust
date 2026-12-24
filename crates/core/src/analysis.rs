//! Taps the decoded audio for the visualisers, the waveform and the clock.
//!
//! Spotify's Web API audio-analysis endpoint is closed to new apps, so the
//! waveform is built from the samples librespot decodes: its loudness (RMS)
//! per 100 ms, filled in as the song plays and saved, so a song you've heard
//! before shows its waveform from the start. Once librespot has the whole file
//! cached, [`crate::fullwave`] measures all of it and [`Analyzer::set_full`]
//! replaces the progressive values for good.
//!
//! The samples come here well before they are heard. [`Playout`] knows how
//! far the output has got, so the visualisers show, and the position tells,
//! what can be heard now rather than what was decoded last.
use crate::listen::{Heard, Listener, Sound, AFTER, BEFORE, SAMPLE_RATE};
use crate::playout::Playout;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const BUCKET_FRAMES: usize = SAMPLE_RATE / 10;
/// How many of the latest samples are kept: a second and a half, more than
/// the output ever has waiting.
const RING: usize = 1 << 16;
/// Samples of the wave around the moment, for visualisers that draw it themselves.
pub const WAVE: usize = 576;
/// The picture shows what is heard this many samples (20 ms) later: that's
/// about how long it takes to reach the screen.
const AHEAD: u64 = SAMPLE_RATE as u64 / 50;
/// Sound that is heard already is shown this many samples (45 ms) late: the
/// spectrum needs some of what follows. The speakers are about as late.
const BEHIND: u64 = 2048;
/// The player's word for where it is counts only if ours is further off, in ms.
const NEAR: u64 = 300;

/// What the visualisers know of a moment in the music.
#[derive(Clone)]
pub struct Moment {
    pub heard: Heard,
    /// The wave around it, -1..1; quiet songs are turned up.
    pub wave: [f32; WAVE],
}

impl Default for Moment {
    fn default() -> Self {
        Self { heard: Heard::default(), wave: [0.0; WAVE] }
    }
}

/// Values of the waveform that are new since the last time: from `start` on.
pub struct News {
    pub track: String,
    pub start: usize,
    pub values: Vec<f32>,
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
    /// The latest mono samples, before the volume: number `n` of the stream
    /// is at `n % RING`. Empty until there are any.
    ring: Vec<f32>,
    playout: Playout,
    /// It comes as it is heard, rather than ahead of that.
    live: bool,
    /// Where the song is in the stream: its sample `song` is number `at`.
    song: u64,
    at: u64,
    track: String,
    wave: Vec<f32>,
    /// Sum of squares in the 100 ms being measured.
    bucket_sq: f32,
    emitted_upto: usize,
    /// The wave came from the whole file, so playback doesn't touch it.
    full: bool,
}

impl State {
    /// How many samples of the song were given to the output so far.
    fn song_given(&self) -> u64 {
        self.song + (self.playout.given() - self.at)
    }

    /// The next sample given is number `song` of the song.
    fn goes_on_from(&mut self, song: u64) {
        self.song = song;
        self.at = self.playout.given();
    }

    /// The samples from `from` up to `to`, as far as they're still here.
    fn copy(&self, from: u64, to: u64, out: &mut Vec<f32>) -> u64 {
        out.clear();
        let from = from.max(self.playout.given().saturating_sub(self.ring.len() as u64));
        if from < to {
            let (a, n) = (from as usize % RING, (to - from) as usize);
            let first = n.min(RING - a);
            out.extend_from_slice(&self.ring[a..a + first]);
            out.extend_from_slice(&self.ring[..n - first]);
        }
        from
    }
}

/// Made when something first wants to see the music.
#[derive(Default)]
struct Ear {
    listener: Listener,
    samples: Vec<f32>,
}

pub struct Analyzer {
    state: Mutex<State>,
    ear: Mutex<Option<Box<Ear>>>,
    cache_dir: PathBuf,
    loaded: Mutex<HashMap<String, Vec<f32>>>,
}

fn samples(ms: u32) -> u64 {
    ms as u64 * SAMPLE_RATE as u64 / 1000
}

fn milliseconds(samples: u64) -> u32 {
    let rate = SAMPLE_RATE as u64;
    ((samples * 1000 + rate / 2) / rate) as u32
}

impl Analyzer {
    pub fn new(cache_dir: PathBuf) -> Arc<Self> {
        let _ = std::fs::create_dir_all(&cache_dir);
        Arc::new(Self {
            state: Mutex::new(State {
                ring: Vec::new(),
                playout: Playout::default(),
                live: false,
                song: 0,
                at: 0,
                track: String::new(),
                wave: Vec::new(),
                bucket_sq: 0.0,
                emitted_upto: 0,
                full: false,
            }),
            ear: Mutex::new(None),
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

    /// A song starts, or a seek lands: what comes next is `track` from `position_ms` on.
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
            state.goes_on_from(samples(position_ms));
            state.bucket_sq = 0.0;
        }
        if let Some((track, wave)) = previous {
            self.save(&track, &wave);
        }
    }

    /// The player says that it is at `position_ms` of `track`. The count kept
    /// here is finer, so it stays unless the two disagree.
    pub fn check_position(&self, track: &str, position_ms: u32) {
        let agree = {
            let state = self.state.lock();
            state.track == track && state.song_given().abs_diff(samples(position_ms)) <= samples(NEAR as u32)
        };
        if !agree {
            self.set_position(track, position_ms);
        }
    }

    /// Where the song is as it is heard, and how long that is still to come:
    /// after a seek or a change of songs the output first plays what it has.
    pub fn position(&self) -> (u32, Duration) {
        self.position_at(Instant::now())
    }

    fn position_at(&self, now: Instant) -> (u32, Duration) {
        let state = self.state.lock();
        let heard = state.playout.heard(now).min(state.playout.given());
        let ahead = state.at.saturating_sub(heard);
        (milliseconds(state.song + heard.saturating_sub(state.at)), Duration::from_secs_f64(ahead as f64 / SAMPLE_RATE as f64))
    }

    pub fn flush(&self) {
        let (track, wave) = {
            let state = self.state.lock();
            (state.track.clone(), state.wave.clone())
        };
        self.save(&track, &wave);
    }

    /// Interleaved stereo samples on their way to the speakers, after a
    /// volume of `gain` (0..1), which is undone here. At (almost) no volume
    /// there's nothing to measure or to see.
    pub fn push(&self, samples: &[f64], gain: f64) {
        self.push_at(samples, gain, Instant::now());
    }

    /// Samples another program just played, before its volume.
    pub fn push_live(&self, samples: &[f64]) {
        self.take(samples, 1.0, Instant::now(), true);
    }

    fn push_at(&self, samples: &[f64], gain: f64, now: Instant) {
        self.take(samples, gain, now, false);
    }

    fn take(&self, samples: &[f64], gain: f64, now: Instant, live: bool) {
        let mut state = self.state.lock();
        let state = &mut *state;
        state.live = live;
        let (frames, _) = samples.as_chunks::<2>();
        if state.ring.is_empty() {
            state.ring = vec![0.0; RING];
        }
        let end = state.playout.given();
        let mut song = state.song_given();
        let silence = if live { state.playout.live(frames.len(), now) } else { state.playout.give(frames.len(), now) };
        if silence > 0 {
            for n in 0..silence.min(RING as u64) {
                state.ring[(end + n) as usize % RING] = 0.0;
            }
            // The song waited meanwhile.
            state.song = song;
            state.at = end + silence;
        }
        let audible = gain >= 0.01;
        let undo = if audible { (1.0 / gain) as f32 } else { 0.0 };
        let measure = audible && !state.full;
        for (n, [left, right]) in (end + silence..).zip(frames) {
            let mono = ((left + right) * 0.5) as f32 * undo;
            state.ring[n as usize % RING] = mono;
            state.bucket_sq += mono * mono;
            song += 1;
            if song.is_multiple_of(BUCKET_FRAMES as u64) {
                if measure {
                    let index = song as usize / BUCKET_FRAMES - 1;
                    if state.wave.len() <= index {
                        state.wave.resize(index + 1, 0.0);
                    }
                    let rms = (state.bucket_sq / BUCKET_FRAMES as f32).sqrt().min(1.0);
                    state.wave[index] = state.wave[index].max(rms);
                }
                state.bucket_sq = 0.0;
            }
        }
    }

    /// The output took the last samples only after a wait: its queue is full.
    pub fn waited(&self) {
        self.state.lock().playout.waited(Instant::now());
    }

    /// The output has played all it was given, and stopped.
    pub fn ended(&self) {
        let mut state = self.state.lock();
        state.live = false;
        state.playout.ended(Instant::now());
    }

    /// What can be heard now. After the music has stopped, the last of it
    /// fades within a tenth of a second; from then on this costs nothing.
    pub fn hear(&self) -> Moment {
        self.hear_at(Instant::now())
    }

    fn hear_at(&self, now: Instant) -> Moment {
        let mut ear = self.ear.lock();
        let ear = ear.get_or_insert_default();
        let (now, from) = {
            let state = self.state.lock();
            let mut now = state.playout.heard(now) + AHEAD;
            if state.live {
                now = now.min(state.playout.given().saturating_sub(BEHIND));
            }
            let to = (now + AFTER as u64).min(state.playout.given());
            (now, state.copy(now.saturating_sub(BEFORE as u64), to, &mut ear.samples))
        };
        if ear.samples.is_empty() {
            return Moment::default();
        }
        let sound = Sound { at: from, samples: &ear.samples };
        let heard = ear.listener.hear(sound, now);
        let gain = ear.listener.gain();
        let mut wave = [0.0; WAVE];
        sound.copy(now as i64 - WAVE as i64 / 2, &mut wave);
        for s in &mut wave {
            *s = (*s * gain).clamp(-1.0, 1.0);
        }
        Moment { heard, wave }
    }

    /// What's new in the waveform; all of it after a change of songs.
    pub fn news(&self) -> News {
        let mut state = self.state.lock();
        let start = state.emitted_upto.min(state.wave.len());
        let values = state.wave[start..].to_vec();
        state.emitted_upto = state.wave.len().saturating_sub(1);
        News { track: state.track.clone(), start, values }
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
        // The measured wave is news from the start.
        let news = a.news();
        assert_eq!((news.track.as_str(), news.start, news.values), ("song", 0, vec![0.7, 0.3, 0.6]));
        // Another song and back: it comes from disk, still measured.
        a.set_position("other", 0);
        a.set_position("song", 0);
        assert_eq!(a.waveform("song"), vec![0.7, 0.3, 0.6]);
    }

    /// `seconds` of a tone, in packets of 1024 samples, all given at `now`.
    fn play(a: &Analyzer, hz: f64, seconds: f64, gain: f64, now: Instant) {
        let tone: Vec<f64> = (0..(seconds * SAMPLE_RATE as f64) as usize)
            .flat_map(|i| {
                let v = 0.4 * gain * (std::f64::consts::TAU * hz * i as f64 / SAMPLE_RATE as f64).sin();
                [v, v]
            })
            .collect();
        for packet in tone.chunks(2048) {
            a.push_at(packet, gain, now);
        }
    }

    fn loudest(moment: &Moment) -> usize {
        moment.heard.spectrum.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0
    }

    #[test]
    fn what_is_shown_is_what_is_heard_now() {
        let a = analyzer("now");
        let t = Instant::now();
        let after = |ms: u64| t + Duration::from_millis(ms);
        // Half a second of a low tone, then a high one. Both are given at once.
        play(&a, 110.0, 0.5, 1.0, t);
        play(&a, 3520.0, 0.5, 1.0, t);
        let low = loudest(&a.hear_at(after(200)));
        let high = loudest(&a.hear_at(after(800)));
        // Five octaves of seven bands lie between them.
        assert!((34..=40).contains(&(high - low)), "{low} {high}");
        // The end of it fades, then there's nothing.
        let end = a.hear_at(after(1030)).heard.level;
        assert!(end < a.hear_at(after(900)).heard.level, "{end}");
        let silent = a.hear_at(after(1200));
        assert!(silent.heard == Heard::default() && silent.wave.iter().all(|v| *v == 0.0));
    }

    #[test]
    fn the_volume_changes_nothing_to_see() {
        let t = Instant::now();
        let [loud, soft, muted] = [1.0, 0.04, 0.0].map(|gain| {
            let a = analyzer(&format!("gain-{gain}"));
            play(&a, 440.0, 1.0, gain, t);
            a.hear_at(t + Duration::from_millis(500))
        });
        assert_eq!(loudest(&loud), loudest(&soft));
        assert!(loud.heard.level > 0.9 && (loud.heard.level - soft.heard.level).abs() < 0.01);
        assert!(loud.wave.iter().zip(&soft.wave).all(|(a, b)| (a - b).abs() < 0.01));
        assert!(muted.heard.level == 0.0 && muted.wave.iter().all(|v| *v == 0.0));
    }

    #[test]
    fn the_position_is_the_one_being_heard() {
        let a = analyzer("position");
        let t = Instant::now();
        let after = |ms: u64| t + Duration::from_millis(ms);
        let at = |ms: u64| {
            let (position, ahead) = a.position_at(after(ms));
            (position, (ahead.as_secs_f64() * 1000.0).round() as u64)
        };
        let half = |hz, ms| play(&a, hz, 0.5, 1.0, after(ms));
        a.set_position("song", 60_000);
        assert_eq!(at(0), (60_000, 0));
        half(200.0, 0);
        assert_eq!(at(300), (60_300, 0));
        // The next song is given at once, but heard when this one is over.
        a.set_position("next", 0);
        half(300.0, 310);
        assert_eq!(at(400), (0, 100));
        assert_eq!(at(700), (200, 0));
        // All played: the position waits, through a pause, and goes on from there.
        assert_eq!(at(5000), (500, 0));
        half(300.0, 6000);
        assert_eq!(at(6000), (500, 0));
        assert_eq!(at(6250), (750, 0));
        // The player's rough word for it changes nothing, unless it's another place.
        a.check_position("next", 1050);
        assert_eq!(at(6250), (750, 0));
        a.check_position("next", 30_000);
        assert_eq!(at(6250), (30_000, 250));
        // The waveform has its values where the song was.
        assert_eq!(a.waveform("next").len(), 10);
    }

    /// Another program's sound comes as it is heard, in small pieces, some a little late.
    #[test]
    fn sound_that_is_heard_already_is_shown_too() {
        let a = analyzer("live");
        a.set_position("song", 0);
        let t = Instant::now();
        let tone: Vec<f64> = (0..SAMPLE_RATE).flat_map(|i| [0.4 * (std::f64::consts::TAU * 880.0 * i as f64 / SAMPLE_RATE as f64).sin(); 2]).collect();
        for (n, packet) in tone.chunks(882).enumerate() {
            a.take(packet, 1.0, t + Duration::from_millis(10 * n as u64 + n as u64 % 3), true);
        }
        let moment = a.hear_at(t + Duration::from_millis(995));
        assert!(moment.heard.level > 0.1, "{}", moment.heard.level);
        // Nothing was put between the pieces.
        let wave = a.waveform("song");
        assert_eq!(wave.len(), 10);
        assert!(wave.iter().all(|v| (v - 0.283).abs() < 0.01), "{wave:?}");
        // Paused: it fades, and then rests.
        a.ended();
        assert!(a.hear_at(Instant::now() + Duration::from_secs(1)).heard.level < 0.01);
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
