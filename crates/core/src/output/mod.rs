//! Plays the music: from what the player decodes to the speakers.
//!
//! The player hands its sound to the [`Feed`], well before it is heard. Every
//! song goes on a deck of its own, and the [mixer] plays the decks one after
//! the other without a gap, or lets one run into the next. A thread takes what
//! it mixes through the equalizer into the [ring], a fifth of a second ahead,
//! where the [device] fetches it.
//!
//! So a pause, a seek or another volume can be heard at once, and it's known
//! to a few milliseconds what is heard at any moment: the visualisers, the
//! lyrics and the position go by that.
mod device;
mod feed;
mod mixer;
mod resample;
mod ring;

#[cfg(not(windows))]
pub(crate) use device::list;
pub use feed::{Feed, Follow};
pub use ring::{Frame, Overheard, Ring, Taken};

use crate::eq::{EqState, Equalizer};
use crate::listen::SAMPLE_RATE;
use crate::speakers::Speakers as Device;
use anyhow::Result;
use mixer::{Mixer, News};
use parking_lot::{Condvar, Mutex, MutexGuard};
use std::any::Any;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something asked of the player: the `load`th song, sought `seek` times.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub load: u64,
    pub seek: u64,
}

/// What the rest of the app is told.
#[derive(Clone, Debug, PartialEq)]
pub enum Told {
    /// From now on this song is heard.
    Starts(Place),
    /// It's silent for now: there's no more of the song yet.
    Stalls,
    /// The song was heard to its end, and nothing follows.
    Ends(Place),
    /// The music is heard. Said when it comes back, and then every second.
    Plays,
    /// It plays on this device from now on.
    On(Device),
    /// There's nothing to play it on, and why.
    Mute(String),
}

/// Frames in some milliseconds.
const fn ms(ms: usize) -> usize {
    ms * SAMPLE_RATE / 1000
}

/// The ring is filled up to here,
const FULL: usize = ms(210);
/// again when it's down to this. The visualisers look 0.11 s ahead.
const REFILL: usize = ms(110);
/// With less than this it's time to make do with what there is.
const PRESSING: usize = ms(50);
/// The player decodes more when there's less than this of a song,
const LEAST: usize = ms(1000);
/// and this much at a time. So it can sleep in between.
const BURST: usize = ms(1000);
/// When songs run into each other, the end of one has to be known this long
/// before the next one begins.
const SPARE: usize = ms(3000);
/// How long after the music stopped the device is let go, so the computer can sleep.
const LINGER: Duration = Duration::from_secs(5);
/// How long until a device that can't be used is tried again,
const RETRY: Duration = Duration::from_secs(2);
/// and one that didn't last this long.
const SHORT: Duration = Duration::from_millis(250);
/// PulseAudio moves the music to another device without a word.
const SILENT_MOVES: bool = cfg!(target_os = "linux");
/// How often it's looked where the music plays, or whether the device chosen is back.
const LOOK: Duration = Duration::from_secs(4);
/// A device that takes nothing for this long doesn't work any more.
const STUCK: Duration = Duration::from_secs(3);
/// How long it may be silent after something was asked for, before that's said.
pub const SOON: Duration = Duration::from_millis(300);
/// The device's word on when something is heard isn't more exact than this.
const WAVER: Duration = Duration::from_millis(20);

/// What is heard at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Now {
    pub place: Place,
    /// The song's frame.
    pub at: u64,
    /// How long until that is heard. `None` if it was heard already, and it's
    /// silent now.
    pub lead: Option<Duration>,
}

/// From frame `frame` of the ring on, `place` is heard from its frame `at` on.
struct Part {
    frame: u64,
    place: Place,
    at: u64,
}

struct Desk {
    mixer: Mixer,
    /// Sound for anything asked of the player before this doesn't count.
    gate: Place,
    /// For how many frames songs run into each other, and whether the next one does.
    blend: usize,
    blends: bool,
    playing: bool,
    closed: bool,
    /// The device can't be used any more, or another one was chosen.
    broken: bool,
    /// The device chosen, by its id. The computer's default if there's none.
    wanted: Option<String>,
    /// The device may be another one than before, though it goes on by itself.
    moved: bool,
    /// Another device plays instead of the one chosen.
    instead: bool,
    /// Whether the device chosen was there when it was looked for last.
    there: bool,
    /// How often it was asked which one it is, and the last answer.
    asked: u64,
    on: Option<Device>,
    /// The sound thread waits for more from the player.
    hungry: bool,
    /// Since when something that was asked for is to be heard.
    awaited: Option<Instant>,
    parts: VecDeque<Part>,
    /// What to tell, and which frame has to be heard first.
    news: VecDeque<(u64, News)>,
}

struct Shared {
    desk: Mutex<Desk>,
    /// Tells the sound thread that there's something to do,
    work: Condvar,
    /// and the player that there's room.
    room: Condvar,
    ring: Arc<Ring>,
    eq: Arc<Equalizer>,
}

/// Asks for this thread to be woken on time. A Mac lets all others sleep
/// longer to save power, even by a tenth of a second, and a late one leaves a
/// hole in the sound. So this one is of the kind that makes sound there.
#[cfg_attr(target_os = "macos", allow(deprecated))] // libc has them all the same
fn urgent() {
    #[cfg(target_os = "macos")]
    // SAFETY: both only read or fill in what is given to them, and change how
    // the thread that calls them is scheduled.
    unsafe {
        let mut base = libc::mach_timebase_info { numer: 0, denom: 0 };
        libc::mach_timebase_info(&mut base);
        let ticks = |us: u64| (us * 1000 * u64::from(base.denom) / u64::from(base.numer)) as u32;
        // For at most 2 ms of work, done within 10.
        let mut policy = libc::thread_time_constraint_policy { period: 0, computation: ticks(2_000), constraint: ticks(10_000), preemptible: 1 };
        let done = libc::thread_policy_set(
            libc::pthread_mach_thread_np(libc::pthread_self()),
            libc::THREAD_TIME_CONSTRAINT_POLICY as _,
            (&raw mut policy).cast(),
            libc::THREAD_TIME_CONSTRAINT_POLICY_COUNT,
        );
        if done != 0 {
            log::warn!("the sound may have holes: its thread is an ordinary one ({done})");
        }
    }
}

/// What a device says of itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Word {
    /// It can't be used any more.
    Broken,
    /// Another one took its place.
    Moved,
}

/// Called with it from any thread.
pub(crate) type Say = Arc<dyn Fn(Word) + Send + Sync>;
/// Opens the device wanted and says which that is, or opens the default one.
type Open = Box<dyn FnMut(&Arc<Ring>, Say, Option<&str>) -> Result<(Box<dyn Any>, Option<Device>)> + Send>;
/// Which the default one is.
type Usual = fn() -> Option<Device>;
/// Whether there is a device by this id.
type There = Box<dyn Fn(&str) -> bool + Send + Sync>;

/// Plays until it is dropped.
pub struct Output(Arc<Shared>);

impl Drop for Output {
    fn drop(&mut self) {
        self.close();
    }
}

impl Output {
    pub fn new(eq: Arc<Equalizer>, tell: impl Fn(Told) + Send + 'static) -> Self {
        let open: Open = Box::new(|ring, say, wanted| {
            let (stream, device) = device::open(ring, say, wanted)?;
            Ok((Box::new(stream), device))
        });
        Self::on(open, device::usual, Box::new(device::there), eq, tell)
    }

    pub(crate) fn on(open: Open, usual: Usual, there: There, eq: Arc<Equalizer>, tell: impl Fn(Told) + Send + 'static) -> Self {
        let desk = Desk {
            mixer: Mixer::default(),
            gate: Place::default(),
            blend: 0,
            blends: false,
            playing: false,
            closed: false,
            broken: false,
            wanted: None,
            moved: false,
            instead: false,
            there: false,
            asked: 0,
            on: None,
            hungry: false,
            awaited: None,
            parts: VecDeque::new(),
            news: VecDeque::new(),
        };
        let shared = Arc::new(Shared { desk: Mutex::new(desk), work: Condvar::new(), room: Condvar::new(), ring: Arc::default(), eq });
        let worker = shared.clone();
        let spawned = std::thread::Builder::new().name("sound".into()).spawn(move || {
            urgent();
            worker.run(open, usual, there.into(), tell)
        });
        spawned.expect("a thread");
        Self(shared)
    }

    /// Where the sound that's heard now can be found, for the visualisers.
    pub fn ring(&self) -> &Arc<Ring> {
        &self.0.ring
    }

    /// Which device plays, and how it takes the sound.
    pub fn plays_on(&self) -> (Option<Device>, Option<Taken>) {
        (self.0.desk.lock().on.clone(), self.0.ring.taken.lock().clone())
    }

    /// Stops at once, and lets the player's thread go.
    pub fn close(&self) {
        self.0.ring.pause(true);
        self.0.desk.lock().closed = true;
        self.0.work.notify_all();
        self.0.room.notify_all();
    }

    pub fn play(&self, on: bool) {
        self.0.ring.pause(!on);
        let mut desk = self.0.desk.lock();
        desk.playing = on;
        desk.awaited = on.then(Instant::now);
        self.0.work.notify_all();
    }

    /// How loud, 0..1.
    pub fn set_volume(&self, volume: f32) {
        self.0.ring.set_volume(volume);
    }

    /// Plays on this device from now on, or on the computer's default one. The
    /// song goes on there where it was.
    pub fn set_device(&self, id: Option<String>) {
        let mut desk = self.0.desk.lock();
        if desk.wanted != id {
            desk.wanted = id;
            desk.broken = true;
            self.0.work.notify_all();
        }
    }

    /// Songs run into each other for this long.
    pub fn set_blend(&self, seconds: f32) {
        self.0.desk.lock().blend = (seconds * SAMPLE_RATE as f32) as usize;
    }

    /// Stops when the song playing has ended, or doesn't.
    pub fn hold(&self, on: bool) {
        self.0.desk.lock().mixer.hold(on);
    }

    /// Whatever is here won't be heard. Next comes `place`.
    pub fn cut(&self, place: Place) {
        let mut desk = self.0.desk.lock();
        desk.gate = place;
        desk.blends = false;
        desk.mixer.clear();
        desk.parts.clear();
        desk.news.clear();
        desk.hungry = true;
        desk.awaited = Some(Instant::now());
        self.0.ring.pass_over();
        self.0.room.notify_all();
    }

    /// `place` comes after the song that's playing, instead of any other. False
    /// if another one can already be heard. `blends`: they may run into each other.
    pub fn follow(&self, place: Place, blends: bool) -> bool {
        let mut desk = self.0.desk.lock();
        if !desk.mixer.drop_next() {
            return false;
        }
        desk.gate = place;
        desk.blends = blends;
        self.0.room.notify_all();
        true
    }

    /// The player has decoded this song to its end.
    pub fn end(&self, place: Place) {
        self.0.desk.lock().mixer.end(place);
        self.0.work.notify_all();
    }

    /// `None` until something can be heard.
    pub fn heard(&self) -> Option<Now> {
        let desk = self.0.desk.lock();
        let heard = self.0.ring.heard(Instant::now());
        let part = desk.parts.iter().rev().find(|p| p.frame <= heard.frame)?;
        Some(Now { place: part.place, at: part.at + heard.frame - part.frame, lead: (heard.quiet < WAVER).then_some(heard.lead) })
    }
}

impl Desk {
    /// The player decodes more when there's less than this of a song.
    fn least(&self) -> usize {
        if self.blend > 0 { self.blend + SPARE } else { LEAST }
    }
}

impl Shared {
    /// Mixes until the ring is full or there's nothing more to mix.
    fn fill(&self, desk: &mut Desk, filter: &mut EqState, block: &mut [Frame], fresh: &mut Vec<(usize, News)>) {
        let from = self.ring.written();
        desk.hungry = false;
        while !desk.hungry && self.ring.ahead() < FULL {
            let ahead = self.ring.ahead();
            let start = self.ring.written();
            let n = block.len().min(FULL - ahead);
            let got = desk.mixer.mix(&mut block[..n], desk.playing && ahead < PRESSING, fresh);
            filter.process(&self.eq, &mut block[..got]);
            self.ring.write(&block[..got]);
            for (offset, news) in fresh.drain(..) {
                let frame = start + offset as u64;
                if let News::Starts { place, at } = news {
                    desk.parts.push_back(Part { frame, place, at });
                }
                desk.news.push_back((frame, news));
            }
            desk.hungry = got < n;
        }
        // Parts that are over by now.
        while desk.parts.get(1).is_some_and(|p| p.frame + (SAMPLE_RATE as u64) < from) {
            desk.parts.pop_front();
        }
    }

    fn run(self: Arc<Self>, mut open: Open, usual: Usual, there: Arc<dyn Fn(&str) -> bool + Send + Sync>, tell: impl Fn(Told)) {
        let mut device: Option<Box<dyn Any>> = None;
        let mut filter = EqState::default();
        let mut block = vec![[0.0; 2]; 1024];
        let mut fresh = Vec::new();
        // Since when nothing plays, when a device is tried again, and whether
        // it was said that there's none.
        let mut idle = Instant::now();
        let (mut retry, mut mute) = (idle, false);
        // When the device was opened.
        let mut since = idle;
        // When to look what became of the devices, if there's a reason to.
        let mut look: Option<Instant> = None;
        // Up to where it took the sound, and since when.
        let mut taken = (0, idle);
        // When it was last said that the music is heard.
        let mut said: Option<Instant> = None;
        // Which device it was last said to be.
        let mut on: Option<Device> = None;
        let say: Say = {
            let shared = Arc::downgrade(&self);
            Arc::new(move |word| {
                if let Some(shared) = shared.upgrade() {
                    let mut desk = shared.desk.lock();
                    match word {
                        Word::Broken => desk.broken = true,
                        Word::Moved => desk.moved = true,
                    }
                    shared.work.notify_all();
                }
            })
        };

        let mut desk = self.desk.lock();
        while !desk.closed {
            let now = Instant::now();
            self.fill(&mut desk, &mut filter, &mut block, &mut fresh);
            if desk.mixer.depth() < desk.least() {
                self.room.notify_all();
            }

            if desk.playing {
                idle = now;
            }
            let ahead = self.ring.ahead();
            let place = self.ring.written() - ahead as u64;
            if place != taken.0 || ahead == 0 || !desk.playing || device.is_none() {
                taken = (place, now);
            }
            let stuck = now - taken.1 > STUCK;
            if device.is_some() && (std::mem::take(&mut desk.broken) || stuck || now - idle >= LINGER) {
                let old = device.take();
                // It waits for the device's thread, and that may want to say that it's broken.
                MutexGuard::unlocked(&mut desk, || drop(old));
                desk.broken = false;
                desk.awaited.get_or_insert(now);
                retry = if now - since < SHORT { now + SHORT } else { now };
                continue;
            }
            if device.is_none() && desk.playing && now >= retry {
                desk.broken = false;
                let wanted = desk.wanted.clone();
                let opened = MutexGuard::unlocked(&mut desk, || open(&self.ring, say.clone(), wanted.as_deref()));
                match opened {
                    Ok((opened, which)) => {
                        (device, mute, since) = (Some(opened), false, Instant::now());
                        desk.asked += 1;
                        desk.instead = wanted.is_some() && which.is_none();
                        look = if desk.instead { Some(since) } else { SILENT_MOVES.then_some(since + LOOK) };
                        (desk.moved, desk.there, desk.on) = (which.is_none(), true, which);
                    }
                    Err(e) => {
                        log::warn!("can't play: {e:#}");
                        retry = Instant::now() + RETRY;
                        if !std::mem::replace(&mut mute, true) {
                            MutexGuard::unlocked(&mut desk, || tell(Told::Mute(e.to_string())));
                        }
                    }
                }
                continue;
            }

            let due = desk.playing && device.is_some() && look.is_some_and(|t| now >= t);
            if due {
                look = Some(now + LOOK);
                desk.moved |= desk.wanted.is_none();
            }
            if std::mem::take(&mut desk.moved) {
                // That may take a while, and the music doesn't wait for it.
                desk.asked += 1;
                let (shared, asked) = (Arc::downgrade(&self), desk.asked);
                std::thread::spawn(move || {
                    let which = usual();
                    let Some(shared) = shared.upgrade() else { return };
                    let mut desk = shared.desk.lock();
                    if desk.asked == asked {
                        desk.on = which;
                        shared.work.notify_all();
                    }
                });
            }
            if let Some(wanted) = desk.wanted.clone().filter(|_| due) {
                let (shared, there, asked) = (Arc::downgrade(&self), there.clone(), desk.asked);
                std::thread::spawn(move || {
                    let found = there(&wanted);
                    let Some(shared) = shared.upgrade() else { return };
                    let mut desk = shared.desk.lock();
                    if desk.asked != asked || desk.wanted != Some(wanted) {
                        return;
                    }
                    // It's back, or the music was moved away from it. One that was
                    // there all along can't be used, and isn't tried again and again.
                    let was = std::mem::replace(&mut desk.there, found);
                    let again = if desk.instead { found && !was } else { !found && SILENT_MOVES };
                    if again {
                        desk.broken = true;
                        shared.work.notify_all();
                    }
                });
            }
            if let Some(which) = desk.on.take() {
                self.eq.plays_on(&which.id);
                if on.as_ref() != Some(&which) {
                    on = Some(which.clone());
                    MutexGuard::unlocked(&mut desk, || tell(Told::On(which)));
                    continue;
                }
            }

            let heard = self.ring.heard(now);
            let sounds = desk.playing && device.is_some() && !self.ring.fresh() && heard.quiet < WAVER && heard.lead.is_zero();
            if sounds {
                desk.awaited = None;
            }
            let mut told = None;
            if let Some((frame, news)) = desk.news.front().copied() {
                // The first frame of a song has to be heard, but the last one of
                // another has only to be over.
                let there = heard.frame > frame || heard.frame == frame && (sounds || !matches!(news, News::Starts { .. }));
                if there {
                    desk.news.pop_front();
                    told = Some(match news {
                        News::Starts { place, .. } => {
                            said = Some(now);
                            Told::Starts(place)
                        }
                        News::Stalls => Told::Stalls,
                        News::Ends { place } => Told::Ends(place),
                    });
                }
            }
            if told.is_none() && desk.playing && desk.awaited.is_some_and(|since| now - since >= SOON) {
                desk.awaited = None;
                told = Some(Told::Stalls);
            }
            if !sounds {
                said = None;
            } else if told.is_none() && said.is_none_or(|t| now - t >= Duration::from_secs(1)) {
                said = Some(now);
                told = Some(Told::Plays);
            }
            if let Some(told) = told {
                MutexGuard::unlocked(&mut desk, || tell(told));
                continue;
            }

            // Until when there's nothing to do, unless something is asked for.
            let mut until = now + Duration::from_secs(3600);
            if !desk.playing {
                if device.is_some() {
                    until = idle + LINGER;
                }
            } else if device.is_none() {
                until = retry;
            } else {
                let least = if desk.hungry { PRESSING } else { REFILL };
                if ahead > least {
                    until = now + Duration::from_secs_f64((ahead - least) as f64 / SAMPLE_RATE as f64);
                }
                if ahead > 0 && !sounds {
                    until = until.min(now + Duration::from_millis(4)); // it's about to be heard
                } else if let Some((frame, _)) = desk.news.front() {
                    until = until.min(self.ring.when(*frame));
                }
                until = look.map_or(until, |t| until.min(t)).max(now + Duration::from_millis(1));
            }
            if let Some(since) = desk.awaited.filter(|_| desk.playing) {
                until = until.min(since + SOON);
            }
            self.work.wait_until(&mut desk, until);
        }
        // The device's thread may still want to say something.
        drop(desk);
    }
}

#[cfg(test)]
pub(crate) mod bench;

#[cfg(test)]
mod tests {
    use super::bench::{frame, Speakers};
    use super::*;
    use librespot_core::SpotifyUri;
    use librespot_playback::audio_backend::Sink;
    use librespot_playback::convert::Converter;
    use librespot_playback::decoder::AudioPacket;
    use librespot_playback::player::PlayerEvent;
    use std::sync::atomic::Ordering;
    use tokio::sync::mpsc;

    /// librespot's player as far as its sound goes: songs of so many frames.
    struct Player {
        feed: Feed,
        says: mpsc::UnboundedSender<PlayerEvent>,
        request: u64,
    }

    fn uri(n: u64) -> SpotifyUri {
        SpotifyUri::from_uri(&format!("spotify:track:{n:022}")).unwrap()
    }

    impl Player {
        fn new(output: &Output) -> Self {
            let (says, events) = mpsc::unbounded_channel();
            Self { feed: Feed::new(output, Arc::new(Mutex::new(Some(events))), 0, Box::new(|_, _, _| {})), says, request: 0 }
        }

        fn load(&mut self, n: u64, at_ms: u32) {
            self.request += 1;
            self.says.send(PlayerEvent::PlayRequestIdChanged { play_request_id: self.request }).unwrap();
            self.says.send(PlayerEvent::Playing { play_request_id: self.request, track_id: uri(n), position_ms: at_ms }).unwrap();
        }

        fn seek(&mut self, n: u64, at_ms: u32) {
            self.says.send(PlayerEvent::Seeked { play_request_id: self.request, track_id: uri(n), position_ms: at_ms }).unwrap();
        }

        /// Decodes the frames `from..to` of a song.
        fn decode(&mut self, n: u64, from: usize, to: usize) {
            let mut converter = Converter::new(None);
            for start in (from..to).step_by(1024) {
                let packet = (start..to.min(start + 1024)).flat_map(|i| frame(n, i).map(f64::from)).collect();
                self.feed.write(AudioPacket::Samples(packet), &mut converter).unwrap();
            }
        }
    }

    fn place(load: u64, seek: u64) -> Place {
        Place { load, seek }
    }

    struct Bench {
        output: Output,
        speakers: Speakers,
        /// All but that the music is heard, which has a place of its own.
        told: Arc<Mutex<Vec<(Told, Instant)>>>,
        plays: Arc<Mutex<Option<Instant>>>,
    }

    impl Bench {
        fn new() -> Self {
            Self::with(Speakers::default())
        }

        fn with(speakers: Speakers) -> Self {
            let (told, plays) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(None)));
            let (list, last) = (told.clone(), plays.clone());
            let output = speakers.output(move |t| match t {
                Told::Plays => *last.lock() = Some(Instant::now()),
                t => list.lock().push((t, Instant::now())),
            });
            Self { output, speakers, told, plays }
        }

        fn told(&self) -> Vec<Told> {
            self.told.lock().iter().map(|(t, _)| t.clone()).collect()
        }

        /// The song's frame that's heard.
        fn at(&self) -> u64 {
            self.output.heard().unwrap().at
        }

        /// Waits until this is told, and returns when it was. The next wait
        /// is for something that's told after it.
        fn wait_for(&self, what: Told) -> Instant {
            // Well past LOOK, for a computer that's busy with other tests as well.
            let end = Instant::now() + LOOK * 3;
            loop {
                {
                    let mut told = self.told.lock();
                    if let Some(i) = told.iter().position(|(t, _)| *t == what) {
                        return told.drain(..=i).next_back().unwrap().1;
                    }
                }
                assert!(Instant::now() < end, "never told {what:?}, only {:?}", self.told());
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }

    #[test]
    fn songs_play_to_their_ends_without_a_gap() {
        let bench = Bench::new();
        let mut player = Player::new(&bench.output);
        bench.output.set_volume(1.0);
        bench.output.cut(place(1, 0));
        bench.output.play(true);
        player.load(1, 0);
        player.decode(1, 0, 20_000);
        bench.output.end(place(1, 0));
        let started = bench.wait_for(Told::Starts(place(1, 0)));
        // The next one is asked for while this one is heard.
        assert!(bench.output.follow(place(2, 0), false));
        player.load(2, 0);
        player.decode(2, 0, 15_000);
        bench.output.end(place(2, 0));
        let next = bench.wait_for(Told::Starts(place(2, 0)));
        let now = bench.output.heard().unwrap();
        assert!(now.place == place(2, 0) && now.at < 3000 && now.lead == Some(Duration::ZERO), "{now:?}");
        let ended = bench.wait_for(Told::Ends(place(2, 0)));
        let busy = bench.speakers.busy();
        let off = |a: Instant, b: Instant, frames: f64| ((b - a).as_secs_f64() - frames / 44_100.0).abs();
        assert!(off(started, next, 20_000.0) < busy && off(next, ended, 15_000.0) < busy, "{:?} {:?}", next - started, ended - next);
        std::thread::sleep(Duration::from_millis(30));
        let heard = bench.speakers.heard();
        assert_eq!(heard.len(), 35_000);
        for (i, f) in heard.iter().enumerate().skip(1000) {
            let should = if i < 20_000 { frame(1, i) } else { frame(2, i - 20_000) };
            assert!((f[0] - should[0]).abs() < 1e-3 && (f[1] - should[1]).abs() < 1e-3, "{i}: {f:?} {should:?}");
        }
    }

    #[test]
    fn a_seek_is_heard_at_once_and_a_pause_too() {
        let bench = Bench::new();
        let mut player = Player::new(&bench.output);
        bench.output.set_volume(1.0);
        bench.output.cut(place(1, 0));
        bench.output.play(true);
        player.load(1, 0);
        let decoding = std::thread::spawn(move || {
            // A little more than fits: it waits for room.
            player.decode(1, 0, 108_000);
            player
        });
        bench.wait_for(Told::Starts(place(1, 0)));
        std::thread::sleep(Duration::from_millis(150));
        assert!(!decoding.is_finished());
        let sought = Instant::now();
        bench.output.cut(place(1, 1));
        let mut player = decoding.join().unwrap(); // let go at once: all the rest is of no use
        assert_eq!(bench.output.heard(), None);
        player.seek(1, 60_000);
        player.decode(1, 2_646_000, 2_700_000);
        let there = bench.wait_for(Told::Starts(place(1, 1)));
        assert!((there - sought).as_secs_f64() < 0.05 + bench.speakers.busy(), "{:?}", there - sought);
        let at = bench.at();
        assert!((2_646_000..2_649_000).contains(&at), "{at}");

        bench.output.play(false);
        bench.speakers.pass(220);
        let (n, before) = (bench.speakers.played.lock().len(), bench.at());
        bench.speakers.pass(100);
        assert!(bench.speakers.played.lock()[n..].iter().all(|f| *f == [0.0; 2]));
        assert_eq!(bench.output.heard(), Some(Now { place: place(1, 1), at: before, lead: None }));
        bench.output.play(true);
        bench.speakers.pass(150);
        let after = bench.at();
        assert!((before + 2_000..before + 7_000).contains(&after), "{before} {after}");
        // Never a click: the wave itself moves by a thousandth from frame to frame.
        let played = bench.speakers.played.lock();
        let roughest = played.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max);
        assert!(roughest < 0.01, "{roughest}");
    }

    #[test]
    fn it_waits_for_a_slow_connection_and_for_a_device() {
        let speakers = Speakers::default();
        speakers.missing.store(1, Ordering::Relaxed);
        let bench = Bench::with(speakers);
        let mut player = Player::new(&bench.output);
        bench.output.set_volume(1.0);
        bench.output.cut(place(1, 0));
        bench.output.play(true);
        player.load(1, 0);
        player.decode(1, 0, 12_000);
        bench.wait_for(Told::Mute("nothing plugged in".into()));
        // It's said that it takes a while. Two seconds later there is one.
        bench.wait_for(Told::Stalls);
        bench.wait_for(Told::Starts(place(1, 0)));
        bench.wait_for(Told::Stalls);
        assert_eq!(bench.at(), 12_000);
        player.decode(1, 12_000, 60_000);
        bench.wait_for(Told::Starts(place(1, 0)));
        // Another device is the default now. That's quick, and not worth a word.
        let unplug = || {
            let say = bench.speakers.say.lock().clone().unwrap();
            say(Word::Broken);
        };
        unplug();
        bench.speakers.pass(400);
        assert_eq!(bench.speakers.opened.load(Ordering::Relaxed), 2);
        assert_eq!(bench.told(), []);
        let at = bench.at();
        assert!((26_000..34_000).contains(&at), "{at}");
        // This time there's no other one for a while. The song goes on from there.
        bench.speakers.missing.store(1, Ordering::Relaxed);
        unplug();
        bench.wait_for(Told::Mute("nothing plugged in".into()));
        let since = bench.wait_for(Told::Stalls);
        let at = bench.at();
        while bench.plays.lock().is_none_or(|t| t < since) {
            assert!(since.elapsed() < Duration::from_secs(4));
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!((at..at + 4_000).contains(&bench.at()), "{at} {}", bench.at());
        assert_eq!(bench.told(), []);
    }

    #[test]
    fn a_seek_the_player_refuses_goes_on_where_it_was() {
        let bench = Bench::new();
        let mut player = Player::new(&bench.output);
        bench.output.cut(place(1, 0));
        bench.output.play(true);
        player.load(1, 0);
        player.decode(1, 0, 10_000);
        bench.output.cut(place(1, 1));
        player.decode(1, 10_000, 60_000);
        bench.wait_for(Told::Starts(place(1, 1)));
        let at = bench.at();
        assert!((20_000..24_000).contains(&at), "{at}");
    }

    #[test]
    fn it_goes_back_to_the_device_chosen_once_thats_there_again() {
        let bench = Bench::new();
        let mut player = Player::new(&bench.output);
        bench.output.cut(place(1, 0));
        bench.output.set_device(Some("headphones".into()));
        bench.output.play(true);
        player.load(1, 0);
        let device = |id: &str| Told::On(Device { id: id.into(), name: id.into() });
        bench.wait_for(device("headphones"));
        *bench.speakers.unplugged.lock() = Some("headphones".into());
        bench.speakers.say.lock().clone().unwrap()(Word::Broken);
        bench.wait_for(device("usual"));
        std::thread::sleep(Duration::from_millis(100));
        *bench.speakers.unplugged.lock() = None;
        bench.wait_for(device("headphones"));
        assert_eq!(bench.speakers.opened.load(Ordering::Relaxed), 3);
    }

    /// Music on a real sound server, moved from one device to the other. Run it with
    /// `pactl load-module module-null-sink sink_name=one` and `sink_name=two`, the first the default.
    #[test]
    #[ignore = "needs PulseAudio with the sinks one and two"]
    fn real_devices() {
        let pactl = |args: &str| {
            let out = std::process::Command::new("pactl").args(args.split(' ')).output().unwrap();
            assert!(out.status.success(), "{args}: {out:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        let there = device::list();
        println!("{there:?}, usually {:?}", device::usual());
        let id = |name: &str| there.iter().find(|d| d.id.ends_with(name)).unwrap().id.clone();
        let (say, told) = std::sync::mpsc::channel();
        let output = Output::new(Arc::default(), move |t| say.send((Instant::now(), t)).unwrap());
        let mut player = Player::new(&output);
        // Waits for the device that is named so, and asks the server whether it's true.
        let on = |name: &str| {
            let start = Instant::now();
            loop {
                let (at, t) = told.recv_timeout(Duration::from_secs(8)).unwrap_or_else(|_| panic!("never on {name}"));
                assert!(start.elapsed() < Duration::from_secs(8), "never on {name}");
                match t {
                    Told::On(d) if d.id.ends_with(name) => {
                        println!("on {name} after {:?}", at - start);
                        break;
                    }
                    Told::Plays | Told::Starts(_) => {}
                    other => println!("  {other:?}"),
                }
            }
            while output.heard().unwrap().lead != Some(Duration::ZERO) {
                assert!(start.elapsed() < Duration::from_secs(8), "silent on {name}: {:?}", output.heard());
                std::thread::sleep(Duration::from_millis(2));
            }
            println!("  heard after {:?}", start.elapsed());
            let sink = pactl("list short sinks").lines().find(|l| l.contains(name)).unwrap().split('\t').next().unwrap().to_string();
            let inputs = pactl("list short sink-inputs");
            assert!(inputs.lines().any(|l| l.split('\t').nth(1) == Some(sink.as_str())), "{name} is {sink}: {inputs}");
            std::thread::sleep(Duration::from_millis(500));
            println!("{}", pactl("list sink-inputs").lines().filter(|l| l.contains("atency")).collect::<Vec<_>>().join(""));
        };
        output.set_volume(0.5);
        output.cut(place(1, 0));
        output.play(true);
        player.load(1, 0);
        std::thread::spawn(move || player.decode(1, 0, SAMPLE_RATE * 60));
        on("one");
        output.set_device(Some(id("two")));
        on("two");
        output.set_device(None);
        on("one");
        output.set_device(Some(id("two")));
        on("two");
        let module = pactl("list short modules").lines().find(|l| l.contains("sink_name=two")).unwrap().split('\t').next().unwrap().to_string();
        pactl(&format!("unload-module {module}"));
        on("one");
        pactl("load-module module-null-sink sink_name=two");
        on("two");
        // The computer's default is another one from now on.
        output.set_device(None);
        on("one");
        pactl("set-default-sink two");
        on("two");
        pactl("set-default-sink one");
        println!("at {:?} s", output.heard().unwrap().at as f64 / SAMPLE_RATE as f64);
    }

    #[test]
    fn another_device_goes_on_where_the_song_was() {
        let bench = Bench::new();
        let mut player = Player::new(&bench.output);
        bench.output.set_volume(1.0);
        bench.output.cut(place(1, 0));
        bench.output.play(true);
        player.load(1, 0);
        player.decode(1, 0, 60_000);
        let device = |id: &str| Told::On(Device { id: id.into(), name: id.into() });
        bench.wait_for(device("usual"));
        bench.wait_for(Told::Starts(place(1, 0)));
        std::thread::sleep(Duration::from_millis(200));
        bench.output.set_device(Some("headphones".into()));
        let at = bench.at();
        bench.wait_for(device("headphones"));
        std::thread::sleep(Duration::from_millis(100));
        let after = bench.at();
        assert!((at..at + 15_000).contains(&after), "{at} {after}");
        // The same one again is no change.
        bench.output.set_device(Some("headphones".into()));
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(bench.speakers.opened.load(Ordering::Relaxed), 2);
        // The computer's default, which then moves by itself: that's the same one here.
        bench.output.set_device(None);
        bench.wait_for(device("usual"));
        let say = bench.speakers.say.lock().clone().unwrap();
        say(Word::Moved);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(bench.told(), []);
    }
}
