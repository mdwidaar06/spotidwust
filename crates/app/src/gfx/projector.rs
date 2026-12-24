//! Runs MilkDrop's show while its picture is on the screen.
//!
//! As all that moves with the music (see `live`), it does so without the app:
//! the widget that shows the picture makes the next one whenever the window is
//! drawn. The app says which preset to play, and only hears from here when
//! it's time for another.
use super::milk::{Seen, Shot, Spot};
use super::milk_shaders::{Made, Order};
use crate::live::{self, Steps};
use iced::widget::shader::{self, Action};
use iced::{mouse, window, Event, Rectangle};
use spotidwid_core::color::Rgb;
use spotidwid_core::milk::{Picture, Preset, Show, Sound};
use std::cell::RefCell;
use std::hash::{BuildHasher, RandomState};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long the picture takes to come in when MilkDrop is picked, in seconds.
const ENTER: f32 = 0.4;
/// How long a new preset runs though nothing plays, so there is something to see.
const SETTLE: f32 = 3.0;
/// How long one that draws nothing gets before the next.
const NOTHING: f32 = 3.0;
/// How long a preset waits for its shaders at most, before it starts without.
const PATIENCE: Duration = Duration::from_secs(8);

pub struct Projector {
    show: Show,
    steps: Steps,
    picture: Option<Arc<Picture>>,
    /// How far the pictures have come in, from 0 to 1.
    entered: f32,
    /// Seconds of music with this preset.
    played: f32,
    /// Seconds it goes on for though nothing plays.
    settle: f32,
    /// When the next picture is due, where they come slower than the window's.
    due: Option<Instant>,
    /// A preset whose shaders are being made, and since when. Until they are
    /// ready the one before goes on, if there is one.
    next: Option<(Arc<Order>, Option<Instant>)>,
    /// The shaders of the preset that plays, and of the one before while it fades out.
    made: Option<Arc<Made>>,
    before: Option<Arc<Made>>,
    /// The colours of a recent picture, once the graphics card has them.
    seen: Seen,
}

impl Projector {
    pub fn new(preset: &Preset) -> Self {
        let show = Show::new(preset, RandomState::new().hash_one(0));
        let next = Order::new(preset).map(|order| (order, None));
        Self { show, steps: Steps::default(), picture: None, entered: 0.0, played: 0.0, settle: SETTLE, next, made: None, before: None, due: None, seen: Seen::default() }
    }

    /// Fades over to another preset, as soon as its shaders are ready if it has any.
    pub fn change(&mut self, preset: &Preset) {
        self.next = Order::new(preset).map(|order| (order, None));
        if self.next.is_none() {
            self.start(preset, None);
        }
        self.count_anew();
    }

    fn start(&mut self, preset: &Preset, made: Option<Arc<Made>>) {
        if self.picture.is_some() {
            self.show.change(preset);
        } else {
            self.show = Show::new(preset, RandomState::new().hash_one(0));
        }
        if let Some(made) = &made {
            self.show.dress(made.program.clone());
        }
        self.before = std::mem::replace(&mut self.made, made);
        self.settle = SETTLE;
        self.count_anew();
    }

    /// Starts the next preset if its shaders are ready, or can't be made.
    fn look_for_next(&mut self, now: Instant) {
        let Some((order, since)) = &mut self.next else { return };
        let late = now.saturating_duration_since(*since.get_or_insert(now)) > PATIENCE;
        let Some(made) = order.done().cloned().or(late.then_some(None)) else { return };
        let order = order.clone();
        self.next = None;
        self.start(order.preset(), made);
    }

    /// The preset's time starts again.
    pub fn count_anew(&mut self) {
        self.played = 0.0;
    }

    /// Moves on to `now`, unless it's there already, as a window may be drawn
    /// several times in a moment. Whether there will be another picture.
    fn step(&mut self, now: Instant, playing: bool, swing: f32, size: [u32; 2]) -> bool {
        self.look_for_next(now);
        let nothing_yet = self.next.is_some() && self.picture.is_none();
        if nothing_yet || (!playing && self.settle <= 0.0) {
            // At rest. It goes on from here, not from where the music is by then.
            self.steps = Steps::default();
            return self.next.is_some();
        }
        if let Some(seconds) = self.steps.to(now) {
            let seconds = seconds.min(0.1);
            self.played += if playing { seconds } else { 0.0 };
            self.settle -= seconds;
            self.entered = (self.entered + seconds / ENTER).min(1.0);
            let next = live::moment(|m| {
                let [energy, energy_att] = [m.heard.energy, m.heard.energy_att].map(|energy| energy.map(|e| (1.0 + (e - 1.0) * swing).max(0.0)));
                let sound = Sound { energy, energy_att, wave: &m.wave };
                self.show.step(seconds.into(), size, playing.then_some(&sound))
            });
            if let Some(next) = next {
                self.picture = Some(Arc::new(next));
                if !self.show.fading() {
                    self.before = None;
                }
            }
        }
        true
    }

    /// Whether the preset has played for `seconds`; much sooner if there's
    /// nothing to see. It says so once, then the time starts again.
    fn is_over(&mut self, seconds: f32) -> bool {
        let over = self.played >= if self.show.seen { seconds } else { seconds.min(NOTHING) };
        if over {
            self.count_anew();
        }
        over
    }
}

/// The show in the interface.
pub struct Screen<Message> {
    pub projector: Rc<RefCell<Projector>>,
    /// There is music to hear.
    pub playing: bool,
    /// How far its bass, middle and treble swing from what's usual: 1 is what presets were made for.
    pub swing: f32,
    /// After so many seconds of it another preset is due, and this says so.
    pub change: Option<(f32, Message)>,
    /// Says now and then which colours there are to see.
    pub colours: Option<fn(Vec<Rgb>) -> Message>,
    /// The longer side of the pictures, in pixels.
    pub longest: f32,
    /// How long each lasts at least, however often the window is drawn.
    pub each: Duration,
    /// How round the corners are.
    pub radius: f32,
    /// How much of it there is over what is behind it, from 0 to 1.
    pub strength: f32,
    /// Where it is in the window: two at once show the same picture.
    pub spot: Spot,
}

impl<Message: Clone> shader::Program<Message> for Screen<Message> {
    type State = ();
    type Primitive = Shot;

    fn update(&self, _: &mut (), event: &Event, bounds: Rectangle, _: mouse::Cursor) -> Option<Action<Message>> {
        let Event::Window(window::Event::RedrawRequested(now)) = event else { return None };
        let mut projector = self.projector.borrow_mut();
        if let Some(due) = projector.due.filter(|due| !self.each.is_zero() && *now + Duration::from_millis(1) < *due) {
            // The window is drawn for something else.
            return Some(Action::request_redraw_at(due));
        }
        if !projector.step(*now, self.playing, self.swing, size(bounds, self.longest)) {
            return None;
        }
        // On the window's own beat, or it would be drawn twice as often.
        let due = live::due_after(*now, self.each);
        projector.due = Some(due);
        if let Some(said) = self.colours.and_then(|say| projector.seen.lock().ok()?.take().map(say)) {
            return Some(Action::publish(said));
        }
        match &self.change {
            Some((seconds, message)) if projector.is_over(*seconds) => Some(Action::publish(message.clone())),
            _ => Some(Action::request_redraw_at(due)),
        }
    }

    fn draw(&self, _: &(), _: mouse::Cursor, _: Rectangle) -> Shot {
        let projector = self.projector.borrow();
        Shot {
            picture: projector.picture.clone(),
            radius: self.radius,
            strength: projector.entered * self.strength,
            spot: self.spot,
            made: projector.before.iter().chain(&projector.made).cloned().collect(),
            seen: self.colours.is_some().then(|| projector.seen.clone()),
            order: projector.next.as_ref().map(|(order, _)| order.clone()),
        }
    }
}

/// The size of the pictures: the shape of the view, with as many pixels as
/// asked for. In steps, so dragging the window's edge doesn't make new ones all
/// the time.
fn size(view: Rectangle, longest: f32) -> [u32; 2] {
    let scale = longest / view.width.max(view.height).max(1.0);
    [view.width, view.height].map(|side| ((side * scale / 32.0).round() as u32 * 32).max(64))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRAWS: &str = "[preset00]\nob_size=0.1\nob_a=1\nob_r=1";
    const NOTHING_TO_SEE: &str = "[preset00]\nfWaveAlpha=0";

    fn projector(text: &str) -> Projector {
        Projector::new(&Preset::read(text.as_bytes()).unwrap())
    }

    /// Draws the window 30 times a second and says for how many seconds there was a picture to come.
    fn watch(projector: &mut Projector, now: &mut Instant, seconds: usize, playing: bool) -> f32 {
        let pictures = (0..seconds * 30).filter(|_| {
            *now += Duration::from_millis(33);
            projector.step(*now, playing, 1.0, [64, 64])
        });
        pictures.count() as f32 / 30.0
    }

    #[test]
    fn a_window_drawn_again_in_the_same_moment_shows_the_same_picture() {
        let (mut projector, mut now) = (projector(DRAWS), Instant::now());
        watch(&mut projector, &mut now, 1, true);
        let (picture, played) = (projector.picture.clone().unwrap(), projector.played);
        for _ in 0..2 {
            assert!(projector.step(now, true, 1.0, [64, 64]), "it still asks for the next one");
            assert!(Arc::ptr_eq(&picture, projector.picture.as_ref().unwrap()) && projector.played == played);
        }
        watch(&mut projector, &mut now, 1, true);
        assert!(!Arc::ptr_eq(&picture, projector.picture.as_ref().unwrap()));
    }

    #[test]
    fn behind_the_app_only_every_other_picture_of_the_window_brings_a_new_one() {
        let made = |each: Duration| {
            let projector = Rc::new(RefCell::new(projector(DRAWS)));
            let screen = Screen { projector: projector.clone(), playing: true, swing: 1.0, change: Some((99.0, ())), colours: None, longest: 64.0, each, radius: 0.0, strength: 1.0, spot: Spot::Window };
            let (start, mut pictures) = (Instant::now(), Vec::new());
            for i in 1..=60 {
                let now = window::Event::RedrawRequested(start + Duration::from_millis(16) * i);
                assert!(shader::Program::update(&screen, &mut (), &Event::Window(now), Rectangle::with_size(iced::Size::new(64.0, 64.0)), mouse::Cursor::Unavailable).is_some());
                pictures.extend(projector.borrow().picture.clone());
            }
            pictures.dedup_by(|a, b| Arc::ptr_eq(a, b));
            pictures.len()
        };
        assert!((58..=60).contains(&made(Duration::ZERO)));
        assert!((28..=31).contains(&made(Duration::from_secs_f32(1.0 / 30.0))));
    }

    #[test]
    fn it_rests_while_nothing_plays() {
        let (mut projector, mut now) = (projector(DRAWS), Instant::now());
        // A new preset plays in first, or there would be nothing to see.
        assert!((2.9..3.2).contains(&watch(&mut projector, &mut now, 10, false)));
        assert_eq!((projector.played, projector.entered), (0.0, 1.0));
        let picture = projector.picture.clone().unwrap();
        assert_eq!(watch(&mut projector, &mut now, 10, false), 0.0);
        assert!(Arc::ptr_eq(&picture, projector.picture.as_ref().unwrap()));
        assert_eq!(watch(&mut projector, &mut now, 2, true), 2.0);
        assert!((1.8..2.0).contains(&projector.played), "the rest doesn't count");
        projector.change(&Preset::read(DRAWS.as_bytes()).unwrap());
        assert!((2.9..3.2).contains(&watch(&mut projector, &mut now, 10, false)));
    }

    #[test]
    fn one_with_shaders_waits_for_them_while_the_last_goes_on() {
        const SHADED: &str = "[preset00]\nzoom=1\ncomp_1=`shader_body { ret = 1; }";
        let (mut projector, mut now) = (projector(DRAWS), Instant::now());
        watch(&mut projector, &mut now, 1, true);
        let before = projector.picture.clone().unwrap();
        projector.change(&Preset::read(SHADED.as_bytes()).unwrap());
        watch(&mut projector, &mut now, 2, true);
        assert!(projector.next.is_some() && !projector.show.fading() && !Arc::ptr_eq(&before, projector.picture.as_ref().unwrap()));
        // Nobody makes them here, so in the end it goes without.
        watch(&mut projector, &mut now, 7, true);
        assert!(projector.next.is_none() && projector.show.fading());
        // Without one before there is nothing to see until then, but someone has to look.
        let mut projector = self::projector(SHADED);
        assert!((1.9..2.1).contains(&watch(&mut projector, &mut now, 2, false)) && projector.picture.is_none());
        projector.change(&Preset::read(DRAWS.as_bytes()).unwrap());
        watch(&mut projector, &mut now, 1, true);
        assert!(projector.next.is_none() && projector.picture.is_some());
    }

    #[test]
    fn a_calm_one_keeps_closer_to_what_is_usual() {
        // Nothing is heard here, so the bass is 0; the border shows it.
        let border = |swing: f32| {
            let (mut projector, now) = (projector("[preset00]\nfWaveAlpha=0\nob_size=0.1\nob_r=1\nper_frame_1=ob_a=.2+.2*bass;"), Instant::now());
            for ms in [0, 33] {
                projector.step(now + Duration::from_millis(ms), true, swing, [64, 64]);
            }
            let picture = projector.picture.clone().unwrap();
            (picture.frame.over.vertices[0][7] * 10.0).round()
        };
        assert_eq!([border(0.0), border(0.5), border(1.0)], [4.0, 3.0, 2.0]);
    }

    #[test]
    fn another_preset_is_due_once_and_sooner_if_there_is_nothing_to_see() {
        for (text, seconds) in [(DRAWS, 15), (NOTHING_TO_SEE, 3)] {
            let (mut projector, mut now) = (projector(text), Instant::now());
            watch(&mut projector, &mut now, seconds - 1, true);
            assert!(!projector.is_over(15.0));
            watch(&mut projector, &mut now, 2, true);
            assert!(projector.is_over(15.0) && !projector.is_over(15.0), "{text}");
        }
    }
}
