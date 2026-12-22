//! Puts the songs one after the other without a gap, or lets one run into the
//! next.
//!
//! Every song has a deck of its own, filled well before it is heard. So the
//! end of a song is known in time, and the next one is there to go on with. It
//! knows nothing about files, threads or devices.
use super::ring::Frame;
use super::Place;
use crate::eq::soft;
use crate::listen::SAMPLE_RATE;
use std::collections::VecDeque;

/// A song starts once this much of it is there: a tenth of a second.
const START: usize = SAMPLE_RATE / 10;
/// After it ran dry, half a second has to be there, or it would stutter.
const CUSHION: usize = SAMPLE_RATE / 2;
/// Frames held back until more are there, to go softly if none come.
const EDGE: usize = 256;
/// Frames in which sound from the middle of a song comes up from silence.
const RISE: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News {
    /// This song is heard from here on, starting with its frame `at`.
    Starts { place: Place, at: u64 },
    /// There's no more sound for now: it hasn't been downloaded yet.
    Stalls,
    /// This song was heard to its end, and there's none to go on with.
    Ends { place: Place },
}

struct Deck {
    place: Place,
    blocks: VecDeque<Vec<Frame>>,
    /// Frames of the first block that are gone.
    used: usize,
    /// Frames that are left in all of them.
    left: usize,
    /// The song's frame that comes next.
    at: u64,
    /// The song has no more than what is here.
    ended: bool,
    /// For how many frames it plays together with the song before it.
    blend: usize,
    playing: bool,
    dry: bool,
    /// Frames since it came up from silence, up to `RISE`.
    risen: usize,
}

impl Deck {
    fn ready(&self) -> bool {
        self.ended || self.left >= if self.dry { CUSHION } else { START }
    }

    fn start(&mut self, offset: usize, news: &mut Vec<(usize, News)>) {
        self.playing = true;
        self.dry = false;
        // From its beginning it is played as it is.
        self.risen = if self.at == 0 { RISE } else { 0 };
        news.push((offset, News::Starts { place: self.place, at: self.at }));
    }

    /// Fills `out` with what comes next, and with silence when that's not enough.
    fn take(&mut self, out: &mut [Frame]) {
        let mut done = 0;
        while let Some(block) = self.blocks.front().filter(|_| done < out.len()) {
            let n = (block.len() - self.used).min(out.len() - done);
            out[done..done + n].copy_from_slice(&block[self.used..self.used + n]);
            done += n;
            self.used += n;
            if self.used == block.len() {
                self.blocks.pop_front();
                self.used = 0;
            }
        }
        out[done..].fill([0.0; 2]);
        for frame in out[..done].iter_mut().take(RISE - self.risen) {
            self.risen += 1;
            *frame = frame.map(|s| s * self.risen as f32 / RISE as f32);
        }
        self.left -= done;
        self.at += done as u64;
    }
}

#[derive(Default)]
pub struct Mixer {
    /// The first one is heard. The others come after it.
    decks: VecDeque<Deck>,
    /// While the first one runs into the second: how far, and how far in all.
    blending: Option<(usize, usize)>,
    /// Stop at the end of the song, even if there's another.
    hold: bool,
    /// It was said that the first song has ended.
    ended: bool,
}

impl Mixer {
    /// More of a song. If it's a new one it comes after what's here, and plays
    /// together with the end of that for `blend` frames.
    pub fn feed(&mut self, place: Place, at: u64, blend: usize, block: Vec<Frame>) {
        if self.decks.back().is_none_or(|d| d.place != place) {
            // If the player went on by itself, there's no more of the last one.
            if let Some(last) = self.decks.back_mut() {
                last.ended = true;
            }
            self.decks.push_back(Deck { place, blocks: VecDeque::new(), used: 0, left: 0, at, ended: false, blend, playing: false, dry: false, risen: 0 });
        }
        if let Some(deck) = self.decks.back_mut() {
            deck.left += block.len();
            deck.blocks.push_back(block);
        }
    }

    /// The player has decoded this song to its end.
    pub fn end(&mut self, place: Place) {
        if self.decks.back().is_none_or(|d| d.place.load != place.load) {
            self.feed(place, 0, 0, Vec::new()); // there was nothing left of it
        }
        if let Some(deck) = self.decks.back_mut() {
            deck.ended = true;
        }
    }

    pub fn clear(&mut self) {
        self.decks.clear();
        self.blending = None;
        self.ended = false;
    }

    /// Drops the songs after the one that is heard. False if the next one can
    /// be heard already.
    pub fn drop_next(&mut self) -> bool {
        if self.decks.get(1).is_some_and(|d| d.playing) {
            return false;
        }
        self.decks.truncate(1);
        true
    }

    /// Stop when the song playing has ended, or don't.
    pub fn hold(&mut self, hold: bool) {
        self.hold = hold;
    }

    /// Frames of the last song that are still to be mixed.
    pub fn depth(&self) -> usize {
        self.decks.back().map_or(0, |d| d.left)
    }

    /// The same for the song at `place`: none if that one is new.
    pub fn depth_of(&self, place: Place) -> usize {
        self.decks.back().filter(|d| d.place == place).map_or(0, |d| d.left)
    }

    /// Mixes what comes next into `out`, and returns how many frames that is.
    /// `pressing`: the device will soon have nothing left to play.
    pub fn mix(&mut self, out: &mut [Frame], pressing: bool, news: &mut Vec<(usize, News)>) -> usize {
        let mut done = 0;
        while done < out.len() {
            if self.decks.front().is_some_and(|d| d.ended && d.left == 0) {
                // One that can be heard already isn't the next one any more.
                let next = self.decks.get(1).filter(|d| !self.hold || d.playing);
                if next.is_none() {
                    if !std::mem::replace(&mut self.ended, true) {
                        news.push((done, News::Ends { place: self.decks[0].place }));
                    }
                    break;
                }
                self.decks.pop_front();
                self.blending = None;
                self.ended = false;
            }
            let [first, others @ ..] = self.decks.make_contiguous() else { break };
            let out = &mut out[done..];
            if !first.playing {
                if !first.ready() {
                    break;
                }
                first.start(done, news);
            }
            if let Some(((gone, of), second)) = self.blending.as_mut().zip(others.first_mut()) {
                let there = |deck: &Deck| if deck.ended { usize::MAX } else { deck.left };
                let n = out.len().min(*of - *gone).min(there(second));
                if n == 0 {
                    break;
                }
                let mut other = [[0.0; 2]; 512];
                for out in out[..n].chunks_mut(other.len()) {
                    let other = &mut other[..out.len()];
                    first.take(out);
                    second.take(other);
                    for (a, b) in out.iter_mut().zip(other) {
                        // As loud together as each of them alone.
                        let (rise, fall) = (*gone as f32 / *of as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
                        *a = [soft(a[0] * fall + b[0] * rise), soft(a[1] * fall + b[1] * rise)];
                        *gone += 1;
                    }
                }
                done += n;
                continue;
            }
            if first.ended {
                let blend = others.first().filter(|d| !self.hold && d.ready()).map_or(0, |d| d.blend).min(first.left);
                let n = out.len().min(first.left - blend);
                if n > 0 {
                    first.take(&mut out[..n]);
                    done += n;
                } else {
                    self.blending = Some((0, blend));
                    others[0].start(done, news);
                }
                continue;
            }
            let n = out.len().min(first.left.saturating_sub(EDGE));
            if n > 0 {
                first.take(&mut out[..n]);
                done += n;
                continue;
            }
            if pressing {
                // The decoder didn't make it in time. What's left goes softly.
                let n = out.len().min(first.left);
                first.take(&mut out[..n]);
                for (i, frame) in out[..n].iter_mut().enumerate() {
                    *frame = frame.map(|s| s * (1.0 - (i + 1) as f32 / n as f32));
                }
                done += n;
                (first.playing, first.dry) = (false, true);
                news.push((done, News::Stalls));
            }
            break;
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(n: u64) -> Place {
        Place { load: n, seek: 0 }
    }

    /// The song `n`, from its frame `at` on.
    fn starts(n: u64, at: u64) -> News {
        News::Starts { place: place(n), at }
    }

    /// `n` frames that tell which song and which of its frames they are, all
    /// of them so soft that nothing needs to be held back.
    fn song(song: u64, from: usize, n: usize) -> Vec<Frame> {
        (from..from + n).map(|i| [song as f32 / 10.0, i as f32 / 1e6]).collect()
    }

    struct Bench {
        mixer: Mixer,
        out: Vec<Frame>,
        news: Vec<(usize, News)>,
    }

    impl Bench {
        fn new() -> Self {
            Self { mixer: Mixer::default(), out: Vec::new(), news: Vec::new() }
        }

        /// Feeds a whole song in packets, as the player does.
        fn load(&mut self, n: u64, frames: usize, blend: usize) {
            for from in (0..frames).step_by(1000) {
                self.mixer.feed(place(n), from as u64, blend, song(n, from, 1000.min(frames - from)));
            }
            self.mixer.end(place(n));
        }

        /// Mixes up to `n` frames, a few hundred at a time.
        fn mix(&mut self, n: usize, pressing: bool) -> usize {
            let before = self.out.len();
            let mut out = vec![[9.0; 2]; 441];
            while self.out.len() < before + n {
                let ask = 441.min(before + n - self.out.len());
                let mut news = Vec::new();
                let got = self.mixer.mix(&mut out[..ask], pressing, &mut news);
                self.news.extend(news.into_iter().map(|(offset, n)| (self.out.len() + offset, n)));
                self.out.extend(&out[..got]);
                if got < ask {
                    break;
                }
            }
            self.out.len() - before
        }
    }

    #[test]
    fn songs_follow_each_other_without_a_gap() {
        let mut b = Bench::new();
        b.load(1, 10_000, 0);
        b.load(2, 7_000, 0);
        assert_eq!(b.mix(50_000, false), 17_000);
        assert_eq!(b.out[..10_000], song(1, 0, 10_000));
        assert_eq!(b.out[10_000..], song(2, 0, 7_000));
        assert_eq!(b.news, [(0, starts(1, 0)), (10_000, starts(2, 0)), (17_000, News::Ends { place: place(2) })]);
        // It says so once.
        assert_eq!(b.mix(1000, true), 0);
        assert_eq!(b.news.len(), 3);
        // A song that comes late goes on from there.
        b.load(3, 5_000, 4_000);
        assert_eq!(b.mix(50_000, false), 5_000);
        assert_eq!(b.out[17_000..], song(3, 0, 5_000));
    }

    #[test]
    fn one_song_runs_into_the_next() {
        let mut b = Bench::new();
        b.load(1, 20_000, 0);
        b.load(2, 30_000, 8_000);
        assert_eq!(b.mix(100_000, false), 42_000);
        assert_eq!(b.out[..12_000], song(1, 0, 12_000));
        assert_eq!(b.news[1], (12_000, starts(2, 0)));
        assert_eq!(b.out[20_000..], song(2, 8_000, 22_000));
        // In between one gets softer while the other gets louder, together about as loud.
        for t in [0.0f32, 0.25, 0.5, 0.75] {
            let i = (t * 8_000.0) as usize;
            let (rise, fall) = (t * std::f32::consts::FRAC_PI_2).sin_cos();
            let [who, at] = b.out[12_000 + i].map(|s| s * 10.0);
            assert!((who - (fall + 2.0 * rise)).abs() < 1e-3, "{who} at {t}");
            assert!((at * 1e5 - ((12_000 + i) as f32 * fall + i as f32 * rise)).abs() < 3.0, "{at} at {t}");
            assert!((rise * rise + fall * fall - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn a_late_or_short_song_blends_as_far_as_it_can() {
        let mut b = Bench::new();
        b.load(1, 20_000, 0);
        assert_eq!(b.mix(17_000, false), 17_000);
        // Only now the next one is there, with 3000 frames to go instead of 8000.
        b.load(2, 5_000, 8_000);
        b.load(3, 6_000, 0);
        assert_eq!(b.mix(100_000, false), 5_000 + 6_000);
        assert_eq!(b.news[1], (17_000, starts(2, 0)));
        assert_eq!(b.out[20_000..22_000], song(2, 3_000, 2_000));
        assert_eq!(b.out[22_000..], song(3, 0, 6_000));
        // Shorter than the blend: silence for the rest of it.
        let mut b = Bench::new();
        b.load(1, 20_000, 0);
        b.load(2, 1_000, 8_000);
        b.load(3, 6_000, 0);
        assert_eq!(b.mix(100_000, false), 26_000);
        assert_eq!(b.out[20_000..], song(3, 0, 6_000));
    }

    #[test]
    fn it_stops_at_the_end_of_the_song_when_asked() {
        let mut b = Bench::new();
        b.load(1, 10_000, 0);
        b.load(2, 10_000, 4_000);
        b.mixer.hold(true);
        assert_eq!(b.mix(50_000, false), 10_000);
        assert_eq!(b.out, song(1, 0, 10_000));
        assert_eq!(b.news[1], (10_000, News::Ends { place: place(1) }));
        b.mixer.hold(false);
        assert_eq!(b.mix(50_000, false), 10_000);
        assert_eq!(b.out[10_000..], song(2, 0, 10_000));

        // Asked for while the next song has just begun: that one is meant.
        let mut b = Bench::new();
        b.load(1, 10_000, 0);
        b.load(2, 10_000, 4_000);
        b.load(3, 10_000, 0);
        b.mix(7_000, false);
        b.mixer.hold(true);
        assert_eq!(b.mix(50_000, false), 9_000);
        assert_eq!(b.news.last(), Some(&(16_000, News::Ends { place: place(2) })));
    }

    #[test]
    fn it_waits_for_enough_and_goes_softly_when_there_is_no_more() {
        let mut b = Bench::new();
        b.mixer.feed(place(1), 0, 0, vec![[1.0; 2]; 4_000]);
        assert_eq!(b.mix(1000, true), 0);
        b.mixer.feed(place(1), 0, 0, vec![[1.0; 2]; 1_000]);
        // The last bit waits for more.
        assert_eq!(b.mix(10_000, false), 5_000 - EDGE);
        assert!(b.out.iter().all(|f| *f == [1.0; 2]));
        // None came.
        assert_eq!(b.mix(10_000, true), EDGE);
        assert_eq!(b.news.last(), Some(&(5_000, News::Stalls)));
        assert_eq!(b.out.last(), Some(&[0.0; 2]));
        // It takes half a second of sound to go on, softly again.
        b.mixer.feed(place(1), 0, 0, vec![[1.0; 2]; 20_000]);
        assert_eq!(b.mix(10_000, true), 0);
        b.mixer.feed(place(1), 0, 0, vec![[1.0; 2]; 3_000]);
        assert_eq!(b.mix(10_000, true), 10_000);
        assert_eq!(b.news.last(), Some(&(5_000, starts(1, 5_000))));
        let steps = b.out.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max);
        assert!(steps < 0.005, "{steps}");
        assert_eq!(b.out.last(), Some(&[1.0; 2]));
    }

    #[test]
    fn a_seek_starts_softly_and_what_comes_next_can_change() {
        let mut b = Bench::new();
        b.mixer.feed(place(4), 90_000, 0, vec![[1.0; 2]; 20_000]);
        b.mixer.end(place(4));
        assert_eq!(b.mix(1_000, false), 1_000);
        assert_eq!(b.news, [(0, starts(4, 90_000))]);
        assert!(b.out[0][0] < 0.01 && b.out[RISE - 1][0] == 1.0);
        // Another song is chosen to come next.
        b.load(5, 9_000, 0);
        assert!(b.mixer.drop_next());
        b.load(6, 9_000, 2_000);
        b.mix(17_500, false);
        assert_eq!(b.news.last(), Some(&(18_000, starts(6, 0))));
        // It can be heard by now: too late to change it.
        assert!(!b.mixer.drop_next());
        b.mixer.clear();
        assert_eq!((b.mixer.depth(), b.mix(100, true)), (0, 0));
    }
}
