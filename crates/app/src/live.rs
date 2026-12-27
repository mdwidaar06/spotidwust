//! What moves with the music, apart from the app's state.
//!
//! A message to the app builds all of its windows anew, which takes as long as
//! drawing them. So the visualisers, the light on the beat, the gradient and
//! the seek bar move without one. The [`Pacer`], a widget without a size at
//! the root of each window, listens to the music whenever its window is drawn,
//! keeps here what it heard, and says when the next picture is due. Whatever
//! shows some of it looks here while it draws itself. The app only hears of it
//! when the clock shows another second.
use crate::app::Message;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::{window, Element, Event, Length, Rectangle, Size};
use spotidwid_core::analysis::Moment;
use spotidwid_core::listen::BANDS;
use spotidwid_core::meters::Meters;
use spotidwid_core::Core;
use std::cell::RefCell;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

/// The seek bar moves this often when nothing else brings pictures.
const SEEK: Duration = Duration::from_millis(250);
/// Two pictures closer together than this show the same moment: the same
/// window drawn again at once, or two windows one after the other.
const SAME: f32 = 0.002;
/// Further apart than this they don't belong together: the window was hidden
/// in between, or nothing showed the music.
const STOP: f32 = 1.5;
/// The most pictures a second, on a screen whose own rate isn't known.
const MOST: f32 = 250.0;

/// Where the song is: `ms` at the instant `at`, moving on while `playing`, up
/// to `end`.
#[derive(Debug, Clone, Copy)]
pub struct Playhead {
    pub ms: u32,
    /// Just after a seek this lies ahead: until then what played before is heard.
    pub at: Instant,
    pub playing: bool,
    /// The song's length, `u32::MAX` if it isn't known.
    pub end: u32,
}

impl Playhead {
    pub fn ms(&self, now: Instant) -> f32 {
        let extra = if self.playing { now.saturating_duration_since(self.at).as_secs_f32() * 1000.0 } else { 0.0 };
        (self.ms as f32 + extra).min(self.end as f32)
    }

    /// How much of the song has been played, 0..1.
    pub fn share(&self, now: Instant) -> f32 {
        if self.end == u32::MAX { 0.0 } else { (self.ms(now) / self.end.max(1) as f32).clamp(0.0, 1.0) }
    }

    /// The second the clock shows.
    fn second(&self, now: Instant) -> u32 {
        self.ms(now) as u32 / 1000
    }

    /// When it shows the next one.
    fn next_second(&self, now: Instant) -> Option<Instant> {
        let ms = self.ms(now);
        let left = 1000.0 - ms % 1000.0;
        // A little into the second, so that it surely has begun.
        (self.playing && ms < self.end as f32).then(|| now.max(self.at) + Duration::from_secs_f32(left / 1000.0 + 0.002))
    }
}

/// What a window shows that moves by itself.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    /// How long one picture lasts, at the rate chosen in Settings.
    pub frame: Duration,
    /// The same when this computer doesn't manage that, if fewer will do.
    pub eased: Option<Duration>,
    /// Something in it shows the music.
    pub visuals: bool,
    /// The music comes from this computer, so it can be heard here.
    pub here: bool,
    /// How fast the gradient flows while the song plays; 0 when it stands still.
    pub flow: f32,
    /// How often it's drawn for that alone.
    pub drift: Duration,
    pub playhead: Playhead,
}

/// How long one picture lasts at `wanted` a second (`None`: as many as the
/// screen shows). Where the screen's own rate is known, that's a whole number
/// of the screen's pictures, so that each stays up as long as the next.
pub fn lasting(wanted: Option<f32>, screen: Option<f32>) -> Duration {
    let rate = match screen {
        Some(screen) => {
            let each = wanted.map_or(1.0, |wanted| (screen / wanted).round().max(1.0));
            // One for each of the screen's: asked for a little sooner than
            // that, they come when the screen takes the one before.
            if each > 1.0 { screen / each } else { screen * 1.1 }
        }
        None => wanted.unwrap_or(MOST),
    };
    Duration::from_secs_f32(1.0 / rate.clamp(1.0, MOST))
}

/// The time that passes for something that moves only now and then.
#[derive(Default)]
pub struct Steps(Option<Instant>);

impl Steps {
    /// Seconds since the last step. After a stop it goes on from where it
    /// stood, so none have passed. `None`: that step was this same moment.
    pub fn to(&mut self, now: Instant) -> Option<f32> {
        let passed = self.0.map(|last| now.saturating_duration_since(last).as_secs_f32());
        if passed.is_some_and(|dt| dt < SAME) {
            return None;
        }
        self.0 = Some(now);
        Some(passed.filter(|dt| *dt < STOP).unwrap_or(0.0))
    }

    fn stopped(&self, now: Instant) -> bool {
        self.0.is_none_or(|last| now.saturating_duration_since(last).as_secs_f32() >= STOP)
    }
}

/// How well this computer keeps up with the pictures asked for.
#[derive(Default)]
struct Strain {
    /// How long they take, as a share of how long they should, lately.
    load: f32,
    /// They took too long, so there are fewer until then.
    eased: Option<Instant>,
    /// How long that lasts: longer each time.
    rest: Duration,
}

impl Strain {
    /// Seconds over which `load` is an average.
    const LATELY: f32 = 3.0;
    /// From here on it's too much.
    const TOO_MUCH: f32 = 1.5;
    const REST: (Duration, Duration) = (Duration::from_secs(60), Duration::from_secs(960));

    fn eases(&self, now: Instant) -> bool {
        self.eased.is_some_and(|until| now < until)
    }

    /// A picture came `took` after the one before, and was wanted after `frame`.
    fn note(&mut self, took: Duration, frame: Duration, now: Instant) {
        if self.eases(now) {
            self.load = 1.0;
            return;
        }
        let (took, frame) = (took.as_secs_f32(), frame.as_secs_f32());
        // One that took very long was held up by something else.
        if took < 0.25 {
            self.load += ((took / frame).min(3.0) - self.load) * (took / Self::LATELY);
        }
        if self.load > Self::TOO_MUCH {
            self.rest = (self.rest * 2).clamp(Self::REST.0, Self::REST.1);
            self.eased = Some(now + self.rest);
            log::info!("slow: this computer doesn't keep up, so fewer pictures for {} s", self.rest.as_secs());
        }
    }
}

/// Counts pictures, to tell how many there are in a second.
#[derive(Default)]
struct Count {
    since: Option<Instant>,
    pictures: u32,
    rate: f32,
}

impl Count {
    fn one_more(&mut self, now: Instant) {
        let since = *self.since.get_or_insert(now);
        let passed = now.saturating_duration_since(since).as_secs_f32();
        if passed >= 1.0 {
            // Without pictures for a while: they start anew.
            self.rate = if passed < 2.0 { self.pictures as f32 / passed } else { 0.0 };
            (self.since, self.pictures) = (Some(now), 0);
        }
        self.pictures += 1;
    }
}

/// What is heard and seen now, in all of the app's windows.
struct Live {
    meters: Meters,
    /// How sensitive the meters are, as chosen in Settings.
    gain: f32,
    eager: f32,
    moment: Moment,
    listened: Steps,
    /// The gradient's own time, in seconds.
    time: f32,
    flowed: Steps,
    /// When the next picture of the window being drawn is due, and how long
    /// each lasts.
    due: Instant,
    frame: Duration,
    strain: Strain,
    count: Count,
}

thread_local! {
    static LIVE: RefCell<Live> = RefCell::new(Live::new());
}

impl Live {
    fn new() -> Self {
        Self {
            meters: Meters::default(),
            gain: 1.0,
            eager: 1.0,
            moment: Moment::default(),
            listened: Steps::default(),
            time: 0.0,
            flowed: Steps::default(),
            due: Instant::now(),
            frame: Duration::from_millis(16),
            strain: Strain::default(),
            count: Count::default(),
        }
    }

    /// Moves on to `now` what a window at this pace shows. Whether its
    /// visualisers still have something to show.
    fn step(&mut self, now: Instant, pace: &Pace, hear: impl FnOnce() -> Moment) -> bool {
        let playing = pace.playhead.playing;
        if self.listened.stopped(now) {
            self.meters = Meters::default();
        }
        if pace.visuals && (playing || self.meters.active) {
            if let Some(dt) = self.listened.to(now) {
                self.moment = if pace.here { hear() } else { Moment::default() };
                self.meters.gain = self.gain;
                self.meters.eager = self.eager;
                self.meters.step(Some(&self.moment.heard), dt);
            }
        }
        if playing && pace.flow > 0.0 {
            if let Some(dt) = self.flowed.to(now) {
                // A little faster when the music is loud.
                self.time += dt * pace.flow * (0.6 + 0.6 * self.meters.level);
            }
        } else {
            self.flowed = Steps::default();
        }
        pace.visuals && self.meters.active
    }
}

/// The values the shaders draw with.
#[derive(Debug, Clone, Copy)]
pub struct Values {
    /// The gradient's own time, in seconds.
    pub time: f32,
    /// How loud the music is, and how its bass swells: 0..1.
    pub level: f32,
    pub bass: f32,
    /// The bass once more, quicker, for a harder pulse.
    pub thump: f32,
}

/// How sensitive the visualisers are to the music. The app sets it as its settings change.
pub fn set_sensitivity(gain: f32) {
    LIVE.with_borrow_mut(|l| l.gain = gain);
}

/// How easily loud parts carry the visualisers away, 0..2.
pub fn set_eager(eager: f32) {
    LIVE.with_borrow_mut(|l| l.eager = eager);
}

/// The values of this moment.
pub fn values() -> Values {
    LIVE.with_borrow(|l| Values { time: l.time, level: l.meters.level, bass: l.meters.swell, thump: l.meters.thump })
}

/// A moment of some song that stands still, for pictures in Settings.
pub fn sample() -> Values {
    Values { time: LIVE.with_borrow(|l| l.time), level: 0.35, bass: 0.0, thump: 0.0 }
}

/// The spectrum of that moment.
pub fn sample_spectrum() -> [f32; BANDS] {
    static SPECTRUM: LazyLock<[f32; BANDS]> = LazyLock::new(|| {
        std::array::from_fn(|i| {
            let x = i as f32;
            // Loudest at the bass, with a few bumps on the way down.
            let bumps = 0.5 + 0.5 * (x * 0.83 + (x * 0.31).sin() * 1.7).sin();
            ((-x / 34.0).exp() * (0.5 + 0.5 * bumps)).clamp(0.06, 1.0)
        })
    });
    *SPECTRUM
}

/// Looks at the meters of this moment.
pub fn meters<R>(look: impl FnOnce(&Meters) -> R) -> R {
    LIVE.with_borrow(|l| look(&l.meters))
}

/// Listens to the sound of this moment.
pub fn moment<R>(listen: impl FnOnce(&Moment) -> R) -> R {
    LIVE.with_borrow(|l| listen(&l.moment))
}

/// How many pictures a second there have been lately, while something moves
/// with the music.
pub fn rate() -> Option<f32> {
    LIVE.with_borrow(|l| (!l.listened.stopped(Instant::now()) && l.count.rate > 0.0).then_some(l.count.rate))
}

/// When something small that moves by itself should be drawn again: with the
/// first picture due after about `every`, so that all of them keep one beat.
pub fn due_after(now: Instant, every: Duration) -> Instant {
    let (due, frame) = LIVE.with_borrow(|l| (l.due, l.frame));
    let mut due = if due > now { due } else { now + frame };
    while due + frame / 2 < now + every {
        due += frame;
    }
    due
}

/// When the next picture is due, at `frame` apart: on the beat of the ones before.
fn beat(due: Option<Instant>, now: Instant, frame: Duration) -> Instant {
    match due {
        // Drawn for something else in between. The beat stays.
        Some(due) if now < due => due.min(now + frame),
        // In time, or somewhat late.
        Some(due) if now < due + frame => due + frame,
        // So late that it's time for the next one already. That's also how it
        // is when the screen sets the pace: then drawing waits for it.
        Some(due) if now < due + 4 * frame => now,
        _ => now + frame,
    }
}

/// Keeps a window's pictures coming while something in it moves with the music.
pub struct Pacer {
    core: Arc<Core>,
    pace: Pace,
    /// The second the clock shows in this window as it was built.
    second: u32,
}

/// Make it before the rest of the window, and put it before that, too: then
/// the clock can't show a second that this one has missed, and what moves
/// along with it knows when the next picture is due.
pub fn pacer(core: Arc<Core>, pace: Pace) -> Pacer {
    Pacer { core, second: pace.playhead.second(Instant::now()), pace }
}

/// A window's own beat.
#[derive(Default)]
struct State {
    /// When it was last drawn, and when the next picture is due.
    drawn: Option<Instant>,
    due: Option<Instant>,
    /// When the last picture came in which the music had moved on.
    kept: Option<Instant>,
}

impl Widget<Message, iced::Theme, iced::Renderer> for Pacer {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, _: &mut Tree, _: &iced::Renderer, _: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::ZERO)
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, _: Layout<'_>, _: mouse::Cursor, _: &iced::Renderer, _: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, _: &Rectangle) {
        let Event::Window(window::Event::RedrawRequested(now)) = event else { return };
        let (now, pace) = (*now, &self.pace);
        let state = tree.state.downcast_mut::<State>();
        let playhead = &pace.playhead;
        let (next, moving) = LIVE.with_borrow_mut(|live| {
            let frame = pace.eased.filter(|_| live.strain.eases(now)).unwrap_or(pace.frame);
            let again = state.drawn.replace(now) == Some(now);
            let next = match state.due {
                // The same picture once more, after a message.
                Some(due) if again => due,
                due => beat(due, now, frame),
            };
            (live.due, live.frame) = (next, frame);
            // Drawn sooner for something else, the music stays as it was: it
            // moves as often as chosen, whatever else does.
            let early = live.listened.0.is_some_and(|last| now.saturating_duration_since(last) < frame.mul_f32(0.6));
            let moving = if early { pace.visuals && live.meters.active } else { live.step(now, pace, || if crate::demo::enabled() { crate::demo::hear(&self.core, playhead) } else { self.core.hear() }) };
            if !again && !early && pace.visuals {
                live.count.one_more(now);
                // Each that moved counts, due or drawn for something else: leaving
                // some out would make a computer that keeps up look slow.
                if let Some(before) = state.kept.replace(now).filter(|_| moving) {
                    let took = now.saturating_duration_since(before);
                    crate::slow::frame(took);
                    if pace.eased.is_some() {
                        live.strain.note(took, frame, now);
                    }
                }
            }
            (next, moving)
        });
        state.due = Some(next);
        if pace.visuals && (moving || playhead.playing && pace.here) {
            shell.request_redraw_at(next);
        }
        if playhead.playing {
            if pace.flow > 0.0 {
                shell.request_redraw_at(now + pace.drift);
            }
            shell.request_redraw_at(now + SEEK);
            if playhead.second(now) > self.second {
                shell.publish(Message::Clock);
            }
            if let Some(next) = playhead.next_second(now) {
                shell.request_redraw_at(next);
            }
        }
    }

    fn draw(&self, _: &Tree, _: &mut iced::Renderer, _: &iced::Theme, _: &renderer::Style, _: Layout<'_>, _: mouse::Cursor, _: &Rectangle) {
        static FIRST: std::sync::Once = std::sync::Once::new();
        FIRST.call_once(|| crate::slow::started("the first picture"));
    }
}

impl From<Pacer> for Element<'_, Message> {
    fn from(pacer: Pacer) -> Self {
        Element::new(pacer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spotidwid_core::listen::Heard;

    fn head(ms: u32, at: Instant, playing: bool) -> Playhead {
        Playhead { ms, at, playing, end: 200_000 }
    }

    #[test]
    fn the_playhead_waits_for_what_is_heard() {
        let now = Instant::now();
        let half = Duration::from_millis(500);
        assert_eq!(head(20_000, now - half, true).ms(now), 20_500.0);
        assert_eq!(head(20_000, now - half, false).ms(now), 20_000.0);
        // Just sought: it holds until the sound gets there, then moves.
        let sought = head(20_000, now + half, true);
        assert_eq!((sought.ms(now), sought.second(now)), (20_000.0, 20));
        assert_eq!(sought.ms(now + 2 * half), 20_500.0);
        let next = sought.next_second(now).unwrap() - now;
        assert!((1.5..1.51).contains(&next.as_secs_f32()), "{next:?}");
        // At the end of the song it stays.
        let end = head(199_900, now - half, true);
        assert_eq!((end.ms(now), end.share(now), end.next_second(now)), (200_000.0, 1.0, None));
        assert_eq!(Playhead { end: u32::MAX, ..end }.share(now), 0.0);
        assert_eq!(head(20_000, now, false).next_second(now), None);
    }

    #[test]
    fn the_clock_never_misses_a_second() {
        let start = Instant::now();
        let head = head(1_250, start, true);
        let mut now = start;
        for second in 2..60 {
            now = head.next_second(now).unwrap();
            assert_eq!(head.second(now), second);
        }
    }

    #[test]
    fn pictures_keep_the_beat() {
        let start = Instant::now();
        let frame = Duration::from_micros(16_667);
        let ms = |v: u64| Duration::from_micros(v * 100);
        let mut due = beat(None, start, frame);
        assert_eq!(due, start + frame);
        // Each is woken a little late, the next one still comes on the beat.
        for n in 2..200u32 {
            due = beat(Some(due), due + ms(7), frame);
            assert_eq!(due, start + frame * n);
        }
        // Drawn in between, for a button that lights up: no change.
        assert_eq!(beat(Some(due), due - ms(80), frame), due);
        // After a long stop it starts anew.
        let later = due + Duration::from_secs(3);
        assert_eq!(beat(Some(due), later, frame), later + frame);
        // A faster rate counts at once.
        assert_eq!(beat(Some(due), due - ms(160), frame / 4), due - ms(160) + frame / 4);
    }

    #[test]
    fn a_screen_that_sets_the_pace_gets_every_picture() {
        // Drawing takes 3 ms and then waits for the screen, which takes one
        // picture every 16.7 ms.
        let screen = 60.0f32;
        let frame = lasting(None, Some(screen));
        let start = Instant::now();
        let tick = |n: u32| start + Duration::from_secs_f64(n as f64 / 60.0);
        let (mut due, mut now, mut shown) = (None, start, Vec::new());
        for _ in 0..240 {
            let next = beat(due, now, frame);
            due = Some(next);
            // It's on the screen with the tick after it is drawn, one at a time.
            let done = now + Duration::from_millis(3);
            let n = (0..).find(|n| tick(*n) >= done && shown.last().is_none_or(|last| n > last)).unwrap();
            shown.push(n);
            // The next picture is taken once this one is up.
            now = next.max(tick(n.saturating_sub(1))).max(done);
        }
        let missed = shown.windows(2).skip(20).filter(|w| w[1] - w[0] != 1).count();
        assert_eq!(missed, 0, "{shown:?}");
    }

    #[test]
    fn a_picture_lasts_a_whole_number_of_the_screens() {
        let rate = |wanted, screen| (1.0 / lasting(wanted, screen).as_secs_f32()).round();
        // On most screens each is asked for a little early, and waits for the screen.
        assert_eq!(rate(Some(60.0), Some(60.0)), 66.0);
        assert_eq!(rate(None, Some(144.0)), 158.0);
        assert_eq!((rate(Some(30.0), Some(60.0)), rate(Some(60.0), Some(120.0)), rate(Some(60.0), Some(240.0))), (30.0, 60.0, 60.0));
        assert_eq!((rate(Some(60.0), Some(144.0)), rate(Some(60.0), Some(165.0)), rate(Some(30.0), Some(144.0))), (72.0, 55.0, 29.0));
        // Unknown: as asked, and not without end.
        assert_eq!((rate(Some(60.0), None), rate(None, None)), (60.0, 250.0));
    }

    #[test]
    fn it_eases_off_when_the_computer_does_not_keep_up() {
        let frame = Duration::from_micros(16_667);
        let run = |strain: &mut Strain, mut now: Instant, took: Duration, pictures: u32| {
            for _ in 0..pictures {
                now += took;
                strain.note(took, frame, now);
                if strain.eases(now) {
                    break;
                }
            }
            now
        };
        let start = Instant::now();
        let mut strain = Strain::default();
        // In time, or waiting for a 60 Hz screen: fine. So is a single hiccup.
        let now = run(&mut strain, start, frame, 600);
        let now = run(&mut strain, now, frame.mul_f32(1.1), 600);
        let now = run(&mut strain, now, Duration::from_millis(200), 1);
        assert!(!strain.eases(now), "{}", strain.load);
        // Twice as long each time: after a few seconds it settles for fewer.
        let slow = run(&mut strain, now, frame * 2, 6000);
        assert!(strain.eases(slow) && (1.0..8.0).contains(&(slow - now).as_secs_f32()), "{:?}", slow - now);
        // A minute later it tries again, and rests for longer if that's no better.
        let again = slow + Duration::from_secs(61);
        assert!(!strain.eases(again));
        let slow = run(&mut strain, again, frame * 2, 6000);
        assert!(strain.eases(slow + Duration::from_secs(110)) && !strain.eases(slow + Duration::from_secs(121)));
    }

    #[test]
    fn it_counts_the_pictures() {
        let mut count = Count::default();
        let start = Instant::now();
        for n in 0..200 {
            count.one_more(start + Duration::from_millis(20) * n);
        }
        assert!((49.0..=51.0).contains(&count.rate), "{}", count.rate);
        count.one_more(start + Duration::from_secs(60));
        assert_eq!(count.rate, 0.0, "nothing was drawn for a minute");
    }

    #[test]
    fn what_moves_by_itself_goes_with_the_pictures() {
        let now = Instant::now();
        LIVE.with_borrow_mut(|l| (l.due, l.frame) = (now + Duration::from_millis(10), Duration::from_millis(16)));
        let after = |ms| (due_after(now, Duration::from_millis(ms)) - now).as_millis();
        assert_eq!((after(16), after(20), after(40), after(5)), (10, 26, 42, 10));
        // Without a picture due, from now on.
        LIVE.with_borrow_mut(|l| l.due = now - Duration::from_secs(9));
        assert_eq!(after(20), 16);
    }

    #[test]
    fn it_moves_only_while_there_is_music() {
        let mut live = Live { time: 5.0, ..Live::new() };
        let start = Instant::now();
        let frame = Duration::from_millis(16);
        let mut pace = Pace { frame, eased: None, visuals: true, here: true, flow: 1.0, drift: Duration::from_millis(100), playhead: head(0, start, true) };
        let loud = || Moment { heard: Heard { spectrum: [0.8; BANDS], level: 0.9, ..Heard::default() }, ..Moment::default() };
        // The first picture after a stop doesn't jump.
        live.step(start, &pace, loud);
        assert_eq!(live.time, 5.0);
        let mut now = start;
        for _ in 0..60 {
            now += frame;
            assert!(live.step(now, &pace, loud));
        }
        assert!(live.meters.levels[0] > 0.7 && live.time > 5.9, "{} {}", live.meters.levels[0], live.time);
        // Another window in the same moment moves nothing on.
        let time = live.time;
        live.step(now + Duration::from_micros(300), &pace, || panic!("it has just listened"));
        assert_eq!(live.time, time);
        // Paused: the gradient stops, the bars come to rest, and then nothing is left to draw.
        pace.playhead.playing = false;
        let mut pictures = 0;
        while live.step(now + frame, &pace, Moment::default) {
            now += frame;
            pictures += 1;
        }
        assert_eq!(live.time, time);
        assert!((20..160).contains(&pictures), "{pictures}");
        // On another device's music there's nothing to hear.
        (pace.playhead.playing, pace.here) = (true, false);
        assert!(!live.step(now + Duration::from_secs(61), &pace, || panic!("it plays elsewhere")));
    }

    #[test]
    fn windows_share_what_is_heard() {
        let start = Instant::now();
        let frame = Duration::from_millis(16);
        let big = Pace { frame, eased: None, visuals: true, here: true, flow: 0.0, drift: Duration::from_secs(1), playhead: head(0, start, true) };
        let small = Pace { visuals: false, ..big };
        let loud = || Moment { heard: Heard { spectrum: [0.8; BANDS], ..Heard::default() }, ..Moment::default() };
        let mut live = Live::new();
        for n in 0..30 {
            live.step(start + frame * n, &big, loud);
            // One without a visualiser neither listens nor disturbs.
            assert!(!live.step(start + frame * n + frame / 2, &small, || panic!("nothing shows it")));
        }
        // It moves with the gradient at rest, too.
        assert!(live.meters.levels[0] > 0.7);
        // The big one was hidden for a while: no picture of what was then.
        let later = start + Duration::from_secs(60);
        live.step(later, &big, Moment::default);
        assert_eq!(live.meters.levels[0], 0.0);
    }
}
