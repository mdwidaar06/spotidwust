//! Listens to the music for the visualisers and draws the waveform.
//!
//! Spotify's Web API audio-analysis endpoint is closed to new apps, so the
//! waveform is built from the sound librespot decodes: its loudness (RMS) per
//! 100 ms, filled in as the song plays and saved, so a song you've heard
//! before shows its waveform from the start. Once librespot has the whole file
//! cached, [`crate::fullwave`] measures all of it and [`Analyzer::set_full`]
//! replaces the progressive values for good.
//!
//! What the visualisers show is what can be heard now: the [`Ring`] of
//! whatever plays keeps the sound and knows when it's heard.
use crate::listen::{Heard, Listener, Sound, AFTER, BEFORE, SAMPLE_RATE};
use crate::output::{Frame, Overheard, Ring};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const BUCKET_FRAMES: usize = SAMPLE_RATE / 10;
/// Samples of the wave around the moment, for visualisers that draw it themselves.
pub const WAVE: usize = 576;
/// The picture shows what is heard this many samples (20 ms) later: that's
/// about how long it takes to reach the screen.
const AHEAD: u64 = SAMPLE_RATE as u64 / 50;
/// Sound that is heard already is shown this many samples (45 ms) late: the
/// spectrum needs some of what follows. The speakers are about as late.
const BEHIND: u64 = 2048;
/// The word of another program for where its song is counts only if ours is
/// further off, in samples (0.3 s).
const NEAR: u64 = SAMPLE_RATE as u64 * 3 / 10;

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

/// Waveforms kept in memory besides those of the songs being measured.
const KEPT: usize = 50;
/// Songs measured at a time: the one heard and the ones after it.
const MEASURED: usize = 3;

/// Saves a waveform in one go: a crash leaves the old file or the new one,
/// never half of one.
fn write_wave(path: &Path, wave: &[f32]) {
    // Three decimals are plenty for bars a few pixels high, and a third of the size.
    let short: Vec<f32> = wave.iter().map(|v| (v * 1000.0).round() / 1000.0).collect();
    let part = path.with_extension("part");
    let _ = serde_json::to_vec(&short).map_err(std::io::Error::from).and_then(|bytes| std::fs::write(&part, bytes)).and_then(|()| std::fs::rename(&part, path));
}

/// A song's waveform, as far as it's known.
struct Wave {
    track: String,
    values: Vec<f32>,
    /// It came from the whole file, so playback doesn't touch it.
    full: bool,
    /// The song's frame that comes next, and the sum of squares of the last
    /// `measured` frames before it: those of the 100 ms being measured.
    at: u64,
    squares: f32,
    measured: usize,
}

struct State {
    /// The song that's shown.
    shown: String,
    emitted_upto: usize,
    /// The songs that are measured: the one heard, and the one after it.
    waves: Vec<Wave>,
}

impl State {
    fn wave(&mut self, track: &str) -> Option<&mut Wave> {
        self.waves.iter_mut().find(|w| w.track == track)
    }
}

/// Made when something first wants to see the music.
#[derive(Default)]
struct Ear {
    listener: Listener,
    samples: Vec<f32>,
    /// The listener's time counts the silences too: it's this far ahead of the ring's.
    shift: u64,
    last: u64,
}

/// What another program plays, which comes as it is heard.
struct Live {
    ring: Arc<Ring>,
    sound: Overheard,
    track: String,
    /// The song's frame that comes next.
    at: u64,
}

impl Default for Live {
    fn default() -> Self {
        let ring = Arc::<Ring>::default();
        Self { sound: Overheard::new(ring.clone()), ring, track: String::new(), at: 0 }
    }
}

pub struct Analyzer {
    state: Mutex<State>,
    ear: Mutex<Option<Box<Ear>>>,
    /// The sound of whatever plays.
    ring: Mutex<Arc<Ring>>,
    live: Mutex<Live>,
    cache_dir: PathBuf,
    loaded: Mutex<HashMap<String, Vec<f32>>>,
}

impl Analyzer {
    pub fn new(cache_dir: PathBuf) -> Arc<Self> {
        let _ = std::fs::create_dir_all(&cache_dir);
        Arc::new(Self {
            state: Mutex::new(State { shown: String::new(), emitted_upto: 0, waves: Vec::new() }),
            ear: Mutex::new(None),
            ring: Mutex::default(),
            live: Mutex::default(),
            cache_dir,
            loaded: Mutex::new(HashMap::new()),
        })
    }

    /// From now on, this is what the visualisers show.
    pub fn listen_to(&self, ring: Arc<Ring>) {
        *self.ring.lock() = ring;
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
            if let Some(known) = state.wave(track) {
                (known.values, known.full) = (wave.clone(), true);
            }
            if state.shown == track {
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
        if let Some(wave) = self.state.lock().wave(track) {
            return wave.values.clone();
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

    /// Shows the waveform of `track`: [`Self::news`] is about that one.
    pub fn show(&self, track: &str) {
        self.know(track);
        let mut state = self.state.lock();
        if state.shown != track {
            state.shown = track.to_string();
            state.emitted_upto = 0;
        }
    }

    /// Reads what's known of a song's waveform, unless it's here already.
    fn know(&self, track: &str) {
        if self.state.lock().wave(track).is_some() {
            return;
        }
        // Without the lock: nobody should have to wait for a disk.
        let (values, full) = (self.waveform_on_disk(track), self.has_full(track));
        let mut old = None;
        {
            let mut state = self.state.lock();
            if state.wave(track).is_none() {
                if state.waves.len() >= MEASURED {
                    let shown = state.shown.clone();
                    old = state.waves.iter().position(|w| w.track != shown).map(|i| state.waves.remove(i));
                }
                state.waves.push(Wave { track: track.to_string(), values, full, at: 0, squares: 0.0, measured: 0 });
            }
        }
        if let Some(old) = old {
            self.save(&old.track, &old.values);
        }
    }

    /// Some of the sound of `track` as it was made, from its frame `at` on.
    pub fn measure(&self, track: &str, at: u64, frames: &[Frame]) {
        self.know(track);
        let mut state = self.state.lock();
        let Some(wave) = state.wave(track).filter(|w| !w.full) else { return };
        if wave.at != at {
            (wave.squares, wave.measured) = (0.0, 0);
        }
        wave.at = at;
        for [left, right] in frames {
            let mono = (left + right) * 0.5;
            wave.squares += mono * mono;
            wave.measured += 1;
            wave.at += 1;
            if wave.at.is_multiple_of(BUCKET_FRAMES as u64) {
                // After a seek the first of them may be too short to tell.
                if wave.measured * 2 >= BUCKET_FRAMES {
                    let index = wave.at as usize / BUCKET_FRAMES - 1;
                    if wave.values.len() <= index {
                        wave.values.resize(index + 1, 0.0);
                    }
                    wave.values[index] = (wave.squares / wave.measured as f32).sqrt().min(1.0);
                }
                (wave.squares, wave.measured) = (0.0, 0);
            }
        }
    }

    /// Saves what was measured so far.
    pub fn flush(&self) {
        let waves: Vec<(String, Vec<f32>)> = self.state.lock().waves.iter().filter(|w| !w.full).map(|w| (w.track.clone(), w.values.clone())).collect();
        for (track, values) in waves {
            self.save(&track, &values);
        }
    }

    /// Another program plays `track` and says that it's at `ms`. The count kept
    /// here is finer, so it stays unless the two disagree.
    pub fn check_position(&self, track: &str, ms: u32) {
        self.show(track);
        let at = u64::from(ms) * SAMPLE_RATE as u64 / 1000;
        let mut live = self.live.lock();
        if live.track != track || live.at.abs_diff(at) > NEAR {
            (live.track, live.at) = (track.to_string(), at);
        }
    }

    /// Some sound that program just played, before its volume.
    pub fn push_live(&self, frames: &[Frame]) {
        self.push_live_at(frames, Instant::now());
    }

    fn push_live_at(&self, frames: &[Frame], now: Instant) {
        let mut live = self.live.lock();
        let late = (BEHIND + AHEAD).saturating_sub(frames.len() as u64);
        live.sound.give(frames, now + Duration::from_secs_f64(late as f64 / SAMPLE_RATE as f64));
        let mut ring = self.ring.lock();
        if !Arc::ptr_eq(&ring, &live.ring) {
            *ring = live.ring.clone();
        }
        drop(ring);
        if !live.track.is_empty() {
            self.measure(&live.track, live.at, frames);
        }
        live.at += frames.len() as u64;
    }

    /// What can be heard now. After the music has stopped, the last of it
    /// fades within a tenth of a second; from then on this costs nothing.
    pub fn hear(&self) -> Moment {
        self.hear_at(Instant::now())
    }

    fn hear_at(&self, now: Instant) -> Moment {
        let ring = self.ring.lock().clone();
        let mut ear = self.ear.lock();
        let ear = ear.get_or_insert_default();
        let heard = ring.heard(now);
        // After a second of silence nothing changes any more.
        let quiet = (heard.quiet.as_secs_f64().min(1.0) * SAMPLE_RATE as f64) as u64;
        let centre = heard.frame + quiet + AHEAD;
        ear.shift += ear.last.saturating_sub(centre + ear.shift);
        ear.last = centre + ear.shift;
        // What comes after the last sound that was heard won't be, for now.
        let to = if quiet > 0 { heard.frame } else { centre + AFTER as u64 };
        let from = ring.mono(centre.saturating_sub(BEFORE as u64), to, &mut ear.samples);
        if ear.samples.is_empty() {
            return Moment::default();
        }
        let sound = Sound { at: from + ear.shift, samples: &ear.samples };
        let heard = ear.listener.hear(sound, ear.last);
        let gain = ear.listener.gain();
        let mut wave = [0.0; WAVE];
        sound.copy(ear.last as i64 - WAVE as i64 / 2, &mut wave);
        for s in &mut wave {
            *s = (*s * gain).clamp(-1.0, 1.0);
        }
        Moment { heard, wave }
    }

    /// What's new in the waveform; all of it after a change of songs.
    pub fn news(&self) -> News {
        let mut state = self.state.lock();
        let track = state.shown.clone();
        let from = state.emitted_upto;
        let values = state.wave(&track).map_or(&[][..], |w| &w.values);
        let start = from.min(values.len());
        let (values, upto) = (values[start..].to_vec(), values.len().saturating_sub(1));
        state.emitted_upto = upto;
        News { track, start, values }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::Overheard;

    fn analyzer(name: &str) -> Arc<Analyzer> {
        let dir = std::env::temp_dir().join(format!("spotidwid-analysis-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Analyzer::new(dir)
    }

    /// 100 ms of a constant level.
    fn tenth(level: f32) -> Vec<Frame> {
        vec![[level; 2]; BUCKET_FRAMES]
    }

    #[test]
    fn the_waveform_fills_in_as_the_song_is_decoded() {
        let a = analyzer("fills");
        a.show("song");
        a.measure("song", 0, &tenth(0.5));
        a.measure("song", BUCKET_FRAMES as u64, &tenth(0.25));
        // The next song is decoded while this one is still heard.
        a.measure("next", 0, &tenth(0.75));
        assert_eq!(a.waveform("song"), [0.5, 0.25]);
        let news = a.news();
        assert_eq!((news.track.as_str(), news.start, news.values), ("song", 0, vec![0.5, 0.25]));
        // The last value may still change; all else isn't news again.
        assert_eq!((a.news().start, a.news().values), (1, vec![0.25]));
        a.show("next");
        assert_eq!((a.news().start, a.waveform("next")), (0, vec![0.75]));
        // Sought: what's in between stays unknown, and a sliver isn't measured.
        a.measure("next", 4 * BUCKET_FRAMES as u64 - 100, &tenth(0.5)[..100]);
        a.measure("next", 4 * BUCKET_FRAMES as u64, &tenth(0.5));
        assert_eq!(a.waveform("next"), [0.75, 0.0, 0.0, 0.0, 0.5]);
        // Nothing is lost when others are measured.
        for other in ["a", "b", "c", "d"] {
            a.measure(other, 0, &tenth(0.1));
        }
        assert_eq!(a.waveform("song"), [0.5, 0.25]);
    }

    #[test]
    fn a_measured_wave_replaces_the_progressive_one_for_good() {
        let a = analyzer("full");
        a.show("song");
        a.measure("song", 0, &tenth(0.2));
        a.set_full("song", vec![0.7, 0.3, 0.6]);
        assert!(a.has_full("song"));
        a.measure("song", BUCKET_FRAMES as u64, &tenth(0.9));
        assert_eq!(a.waveform("song"), vec![0.7, 0.3, 0.6]);
        // The measured wave is news from the start.
        let news = a.news();
        assert_eq!((news.track.as_str(), news.start, news.values), ("song", 0, vec![0.7, 0.3, 0.6]));
        // Other songs and back: it comes from disk, still measured.
        for other in ["a", "b", "c", "d"] {
            a.show(other);
        }
        a.show("song");
        assert_eq!(a.waveform("song"), vec![0.7, 0.3, 0.6]);
    }

    /// `seconds` of a tone.
    fn tone(hz: f64, seconds: f64, loud: f64) -> Vec<Frame> {
        let turn = std::f64::consts::TAU * hz / SAMPLE_RATE as f64;
        (0..(seconds * SAMPLE_RATE as f64) as usize).map(|i| [(loud * (turn * i as f64).sin()) as f32; 2]).collect()
    }

    fn loudest(moment: &Moment) -> usize {
        moment.heard.spectrum.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0
    }

    #[test]
    fn what_is_shown_is_what_is_heard_now() {
        let a = analyzer("now");
        let ring = Arc::<Ring>::default();
        a.listen_to(ring.clone());
        let sound = Overheard::new(ring);
        let t = Instant::now();
        let after = |ms: u64| t + Duration::from_millis(ms);
        assert!(a.hear_at(t).heard == Heard::default());
        // A quarter of a second of a low tone, then a high one. Both are given at once.
        sound.give(&tone(110.0, 0.25, 0.4), t);
        sound.give(&tone(3520.0, 0.25, 0.4), after(250));
        let low = loudest(&a.hear_at(after(120)));
        let high = loudest(&a.hear_at(after(380)));
        // Five octaves of seven bands lie between them.
        assert!((34..=40).contains(&(high - low)), "{low} {high}");
        // The end of it fades, then there's nothing.
        let end = a.hear_at(after(530)).heard.level;
        assert!(end < a.hear_at(after(420)).heard.level, "{end}");
        let silent = a.hear_at(after(700));
        assert!(silent.heard == Heard::default() && silent.wave.iter().all(|v| *v == 0.0));
        // Hours later it goes on, and is heard from its first moment.
        let later = after(20_000_000);
        assert!(a.hear_at(later).heard.level == 0.0);
        sound.give(&tone(110.0, 0.4, 0.4), later);
        let again = a.hear_at(later + Duration::from_millis(150));
        assert_eq!(loudest(&again), low);
        assert!(again.heard.level > 0.9, "{}", again.heard.level);
    }

    #[test]
    fn a_soft_song_shows_as_well_as_a_loud_one() {
        let t = Instant::now();
        let [loud, soft, silent] = [0.4, 0.016, 0.0].map(|loud| {
            let a = analyzer(&format!("gain-{loud}"));
            let ring = Arc::<Ring>::default();
            a.listen_to(ring.clone());
            Overheard::new(ring).give(&tone(440.0, 0.7, loud), t);
            a.hear_at(t + Duration::from_millis(400))
        });
        assert_eq!(loudest(&loud), loudest(&soft));
        assert!(loud.heard.level > 0.9 && (loud.heard.level - soft.heard.level).abs() < 0.01);
        assert!(silent.heard.level == 0.0 && silent.wave.iter().all(|v| *v == 0.0));
    }

    /// Another program's sound comes as it is heard, in small pieces, some a little late.
    #[test]
    fn sound_that_is_heard_already_is_shown_too() {
        let a = analyzer("live");
        a.listen_to(Arc::default());
        a.check_position("song", 0);
        let t = Instant::now();
        for (n, piece) in tone(880.0, 1.0, 0.4).chunks(441).enumerate() {
            a.push_live_at(piece, t + Duration::from_millis(10 * n as u64 + n as u64 % 3));
        }
        let moment = a.hear_at(t + Duration::from_millis(995));
        assert!(moment.heard.level > 0.1, "{}", moment.heard.level);
        // Its waveform fills in, and its word on where it is changes nothing when it's near.
        a.check_position("song", 1200);
        assert_eq!(a.live.lock().at, 44_100);
        let wave = a.waveform("song");
        assert_eq!(wave.len(), 10);
        assert!(wave.iter().all(|v| (v - 0.283).abs() < 0.01), "{wave:?}");
        // Paused: it fades, and then rests.
        assert!(a.hear_at(t + Duration::from_secs(2)).heard.level == 0.0);
        // Sought.
        a.check_position("song", 5000);
        assert_eq!(a.live.lock().at, 5 * 44_100);
    }

    #[test]
    fn a_damaged_file_is_measured_again() {
        let a = analyzer("damaged");
        std::fs::write(a.full_file("song"), "[0.7,0.").unwrap();
        assert!(a.has_full("song"));
        a.show("song");
        assert!(!a.has_full("song"));
        a.measure("song", 0, &tenth(0.2));
        assert_eq!(a.waveform("song").len(), 1);
    }
}
