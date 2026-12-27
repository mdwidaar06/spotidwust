//! Sliders for volume, seeking, the equalizer and settings. Every one of
//! them answers the mouse wheel. The seek bar can draw the song's waveform.
//!
//! While dragging, `on_change` reports the value under the pointer and
//! `on_release` fires once when the button comes up (seek on release, save on
//! release). A wheel notch changes the value by `step` and fires both.
use crate::live::{self, Playhead};
use crate::prefs::SeekStyle;
use crate::ui::spring::Spring;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::{Background, Border, Color, Element, Event, Length, Point, Rectangle, Size};
use std::time::{Duration, Instant};

pub struct Slider<'a, Message> {
    value: f32,
    /// The value is where this is in the song, and moves on with it.
    playhead: Option<Playhead>,
    on_change: Box<dyn Fn(f32) -> Message + 'a>,
    on_release: Option<Box<dyn Fn(f32) -> Message + 'a>>,
    step: f32,
    width: Length,
    height: f32,
    vertical: bool,
    color: Color,
    /// What the part played runs through, from the bar's start to its end.
    ramp: Option<[Color; 3]>,
    wave: Option<&'a [f32]>,
    /// How many 100 ms slots the song has, so a partly measured wave lines
    /// up with the playhead instead of being stretched across the bar.
    wave_len: usize,
    wave_style: SeekStyle,
    /// The song plays: the Wavy style's line swells and runs along.
    running: bool,
    /// Animation allowed.
    motion: bool,
    /// Values run from the middle.
    centered: bool,
}

struct State {
    dragging: bool,
    hovered: bool,
    /// The Wavy style's line: how far it has run (radians), and how high it
    /// swings (0 flat while paused, 1 while the song plays).
    run: f32,
    swing: Spring,
    last: Option<Instant>,
}

/// One wave of the Wavy style, in px, how far it swings to each side, and how
/// fast it runs (radians a second).
const WAVE_LENGTH: f32 = 26.0;
const WAVE_SWING: f32 = 3.0;
const WAVE_SPEED: f32 = 3.2;
/// Between its pictures: it needs no more. While a visualiser runs it moves
/// along with that and asks for none of its own.
const WAVE_FRAME: Duration = Duration::from_millis(33);

/// The part not played.
fn unplayed() -> Color {
    super::theme::wash(0.18)
}

pub fn slider<'a, Message>(value: f32, on_change: impl Fn(f32) -> Message + 'a) -> Slider<'a, Message> {
    Slider {
        value: value.clamp(0.0, 1.0),
        playhead: None,
        on_change: Box::new(on_change),
        on_release: None,
        step: 0.05,
        width: Length::Fill,
        height: 18.0,
        vertical: false,
        color: super::theme::text(),
        ramp: None,
        wave: None,
        wave_len: 0,
        wave_style: SeekStyle::Wave,
        running: false,
        motion: false,
        centered: false,
    }
}

/// A block of the Blocks style and the gap above it, in px.
const BLOCK: f32 = 4.5;

impl<Message> Slider<'_, Message> {
    /// The part played as a wave that runs along, the rest a plain line, and
    /// an upright handle between them. The wave is a row of round dots, close
    /// enough to be a smooth line: for a drawn path, iced fills and copies a
    /// multisampled picture of the whole window every frame.
    fn draw_wavy(&self, state: &State, renderer: &mut iced::Renderer, b: Rectangle, value: f32, active: bool) {
        use iced::advanced::Renderer as _;
        const LINE: f32 = 4.0;
        const STEP: f32 = 1.25;
        // The handle stands clear of the lines on both sides.
        const CLEAR: f32 = 5.0;
        let at = value * b.width;
        let middle = b.height / 2.0;
        let rest = Rectangle::new(Point::new(b.x + at + CLEAR, b.y + middle - LINE / 2.0), Size::new((b.width - at - CLEAR).max(0.0), LINE));
        let round = Border { radius: (LINE / 2.0).into(), ..Border::default() };
        if rest.width > 0.0 {
            renderer.fill_quad(Quad { bounds: rest, border: round, ..Quad::default() }, Background::Color(unplayed()));
        }
        let end = at - CLEAR - LINE / 2.0;
        if end > LINE / 2.0 {
            let swing = state.swing.value.clamp(0.0, 1.2) * WAVE_SWING.min(middle - LINE / 2.0);
            let y = |x: f32| {
                // Flat at both ends, so it starts and ends on the middle line.
                let calm = (x / 10.0).min((end - x) / 10.0).clamp(0.0, 1.0);
                middle + (x / WAVE_LENGTH * std::f32::consts::TAU - state.run).sin() * swing * calm
            };
            let steps = ((end - LINE / 2.0) / STEP).ceil();
            for k in 0..=steps as usize {
                let x = LINE / 2.0 + (end - LINE / 2.0) * k as f32 / steps;
                let bounds = Rectangle::new(Point::new(b.x + x - LINE / 2.0, b.y + y(x) - LINE / 2.0), Size::new(LINE, LINE));
                renderer.fill_quad(Quad { bounds, border: round, snap: false, ..Quad::default() }, Background::Color(self.at(x / b.width)));
            }
        }
        let (w, h) = if active { (3.0, b.height) } else { (4.0, (b.height - 2.0).min(16.0)) };
        renderer.fill_quad(
            Quad {
                bounds: Rectangle::new(Point::new(b.x + at - w / 2.0, b.y + middle - h / 2.0), Size::new(w, h)),
                border: Border { radius: (w / 2.0).into(), ..Border::default() },
                ..Quad::default()
            },
            Background::Color(self.at(value)),
        );
    }
}

impl<'a, Message> Slider<'a, Message> {
    pub fn on_release(mut self, f: impl Fn(f32) -> Message + 'a) -> Self {
        self.on_release = Some(Box::new(f));
        self
    }
    /// The value moves on with the song, unless there's no playhead (while the
    /// bar is dragged).
    pub fn playhead(mut self, playhead: Option<Playhead>) -> Self {
        self.playhead = playhead;
        self
    }

    /// The value at this moment.
    fn now(&self) -> f32 {
        self.playhead.map_or(self.value, |p| p.share(Instant::now()))
    }

    /// How far one wheel notch moves the value (0..1).
    pub fn step(mut self, step: f32) -> Self {
        self.step = step;
        self
    }
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }
    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }
    /// The part played runs through these colours along the bar, starting
    /// with its own; a ramp of one colour changes nothing.
    pub fn ramp(mut self, ramp: [Color; 3]) -> Self {
        self.ramp = (ramp[0] != ramp[1] || ramp[1] != ramp[2]).then_some(ramp);
        self
    }

    /// The colour of the part played, `x` of the way along the bar.
    fn at(&self, x: f32) -> Color {
        self.ramp.map_or(self.color, |ramp| super::theme::along(ramp, x))
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }
    /// Draws the song's loudness (0..1 per 100 ms) instead of a plain track.
    /// `len` is the song's length in 100 ms slots; unmeasured parts stay flat.
    pub fn wave(mut self, values: &'a [f32], len: usize) -> Self {
        if values.iter().any(|v| *v > 0.0) {
            self.wave = Some(values);
            self.wave_len = len;
        }
        self
    }
    /// `running`: the song plays. The Wavy style's line moves only then, and
    /// only with `motion` allowed.
    pub fn wave_style(mut self, style: SeekStyle, running: bool, motion: bool) -> Self {
        self.wave_style = style;
        self.running = running;
        self.motion = motion;
        if matches!(style, SeekStyle::Line | SeekStyle::Wavy) {
            self.wave = None;
        }
        self
    }
    /// Values run from the middle (EQ gain): the fill starts at 0.5.
    pub fn centered(mut self) -> Self {
        self.centered = true;
        self
    }

    /// Whether the Wavy style's line is drawn.
    fn wavy(&self) -> bool {
        self.wave_style == SeekStyle::Wavy && !self.vertical && !self.centered
    }

    fn value_at(&self, bounds: Rectangle, p: Point) -> f32 {
        if self.vertical {
            1.0 - ((p.y - bounds.y) / bounds.height.max(1.0)).clamp(0.0, 1.0)
        } else {
            ((p.x - bounds.x) / bounds.width.max(1.0)).clamp(0.0, 1.0)
        }
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Slider<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        // Starts as it should be: only a change of heart is animated.
        let swing = Spring::with(if self.running { 1.0 } else { 0.0 }, 120.0, 20.0);
        tree::State::new(State { dragging: false, hovered: false, run: 0.0, swing, last: None })
    }

    fn size(&self) -> Size<Length> {
        if self.vertical {
            Size::new(Length::Fixed(self.height), self.width)
        } else {
            Size::new(self.width, Length::Fixed(self.height))
        }
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let size = self.size();
        layout::Node::new(limits.resolve(size.width, size.height, Size::ZERO))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        // Touches here are this widget's: see `touch`.
        crate::ui::touch::claim(crate::ui::touch::Zone::Direct, cursor, layout.bounds());
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let over = cursor.is_over(bounds);
        match event {
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if state.hovered != over {
                    state.hovered = over;
                    shell.request_redraw();
                }
                if state.dragging {
                    shell.publish((self.on_change)(self.value_at(bounds, *position)));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if over => {
                if let Some(p) = cursor.position() {
                    state.dragging = true;
                    shell.publish((self.on_change)(self.value_at(bounds, p)));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.dragging => {
                state.dragging = false;
                let v = cursor.position().map(|p| self.value_at(bounds, p)).unwrap_or(self.now());
                if let Some(f) = &self.on_release {
                    shell.publish(f(v));
                }
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                if state.hovered {
                    state.hovered = false;
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if over => {
                let notches = match delta {
                    mouse::ScrollDelta::Lines { x, y } => if y.abs() >= x.abs() { *y } else { *x },
                    mouse::ScrollDelta::Pixels { x, y } => (if y.abs() >= x.abs() { *y } else { *x }) / 60.0,
                };
                if notches != 0.0 {
                    let v = (self.now() + notches * self.step).clamp(0.0, 1.0);
                    shell.publish((self.on_change)(v));
                    if let Some(f) = &self.on_release {
                        shell.publish(f(v));
                    }
                    shell.capture_event();
                }
            }
            Event::Window(iced::window::Event::RedrawRequested(now)) if self.wavy() => {
                let target = if self.running { 1.0 } else { 0.0 };
                if !self.motion {
                    state.swing.snap(target);
                    return;
                }
                state.swing.set(target);
                if state.swing.settled() && !self.running {
                    state.last = None;
                    return;
                }
                let dt = state.last.map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f32()).min(0.1);
                state.last = Some(*now);
                state.swing.step(dt);
                state.run = (state.run + dt * WAVE_SPEED) % std::f32::consts::TAU;
                shell.request_redraw_at(live::due_after(*now, WAVE_FRAME));
            }
            _ => {}
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let state = tree.state.downcast_ref::<State>();
        let active = state.hovered || state.dragging;
        let b = layout.bounds();
        let v = self.now();

        if self.wavy() {
            self.draw_wavy(state, renderer, b, v, active);
            return;
        }

        if let Some(values) = self.wave {
            // Waveform: one bar, dot or stack of blocks per slice of time,
            // played part in colour, scaled to the song's loudest moment.
            let style = self.wave_style;
            let (bar_w, gap) = match style {
                SeekStyle::Dots => (3.0, 2.5),
                SeekStyle::Blocks => (4.0, 1.5),
                _ => (2.0, 1.5),
            };
            let n = ((b.width + gap) / (bar_w + gap)).floor().max(1.0) as usize;
            let max_h = b.height;
            let len = self.wave_len.max(values.len());
            let loudest = values.iter().copied().fold(0.0f32, f32::max).max(1e-3);
            for i in 0..n {
                let from = (i * len / n).min(values.len());
                let to = ((i + 1) * len / n).max(from + 1).min(values.len());
                let peak = values[from..to].iter().copied().fold(0.0f32, f32::max) / loudest;
                let h = (peak * max_h).max(2.0);
                let x = b.x + i as f32 * (bar_w + gap);
                let played = (i as f32 + 0.5) / n as f32 <= v;
                let color = if played { self.at((i as f32 + 0.5) / n as f32) } else { super::theme::wash(if active { 0.34 } else { 0.24 }) };
                if style == SeekStyle::Blocks {
                    // Whole blocks, stacked from the bottom.
                    let rows = ((b.height + 1.5) / BLOCK).floor().max(1.0);
                    for row in 0..(peak * rows).round().max(1.0) as usize {
                        let top = b.y + b.height - (row + 1) as f32 * BLOCK + 1.5;
                        renderer.fill_quad(Quad { bounds: Rectangle::new(Point::new(x, top), Size::new(bar_w, BLOCK - 1.5)), ..Quad::default() }, Background::Color(color));
                    }
                    continue;
                }
                let (rect, radius) = match style {
                    SeekStyle::Peaks => (Rectangle::new(Point::new(x, b.y + b.height - h), Size::new(bar_w, h)), 1.0),
                    SeekStyle::Dots => {
                        let d = (1.5 + peak * (b.height * 0.45)).min(b.height * 0.45);
                        (Rectangle::new(Point::new(x + bar_w / 2.0 - d / 2.0, b.center_y() - d / 2.0), Size::new(d, d)), d / 2.0)
                    }
                    _ => (Rectangle::new(Point::new(x, b.center_y() - h / 2.0), Size::new(bar_w, h)), 1.0),
                };
                renderer.fill_quad(
                    Quad { bounds: rect, border: Border { radius: radius.into(), ..Border::default() }, ..Quad::default() },
                    Background::Color(color),
                );
            }
            if active {
                let x = b.x + v * b.width;
                renderer.fill_quad(
                    Quad {
                        bounds: Rectangle::new(Point::new(x - 1.0, b.y), Size::new(2.0, b.height)),
                        border: Border { radius: 1.0.into(), ..Border::default() },
                        ..Quad::default()
                    },
                    Background::Color(super::theme::text()),
                );
            }
            return;
        }

        let thickness = if active { 6.0 } else { 4.0 };
        let (track, fill, thumb) = if self.vertical {
            let x = b.center_x() - thickness / 2.0;
            let track = Rectangle::new(Point::new(x, b.y), Size::new(thickness, b.height));
            let (from, to) = if self.centered { (0.5f32.max(v), 0.5f32.min(v)) } else { (1.0, v) };
            let y0 = b.y + (1.0 - from) * b.height;
            let y1 = b.y + (1.0 - to) * b.height;
            let fill = Rectangle::new(Point::new(x, y0), Size::new(thickness, (y1 - y0).max(0.0)));
            (track, fill, Point::new(b.center_x(), b.y + (1.0 - v) * b.height))
        } else {
            let y = b.center_y() - thickness / 2.0;
            let track = Rectangle::new(Point::new(b.x, y), Size::new(b.width, thickness));
            let (from, to) = if self.centered { (0.5f32.min(v), 0.5f32.max(v)) } else { (0.0, v) };
            let fill = Rectangle::new(Point::new(b.x + from * b.width, y), Size::new((to - from) * b.width, thickness));
            (track, fill, Point::new(b.x + v * b.width, b.center_y()))
        };
        let round = Border { radius: super::theme::round(thickness / 2.0).into(), ..Border::default() };
        renderer.fill_quad(Quad { bounds: track, border: round, ..Quad::default() }, Background::Color(unplayed()));
        let paint = match self.ramp {
            // The colours of the whole bar, as far as the part played goes.
            Some(_) if !self.vertical && fill.width > 0.0 => {
                let (from, to) = ((fill.x - b.x) / b.width, (fill.x + fill.width - b.x) / b.width);
                let mut line = iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_2)).add_stop(0.0, self.at(from)).add_stop(1.0, self.at(to));
                if from < 0.5 && to > 0.5 {
                    line = line.add_stop((0.5 - from) / (to - from), self.at(0.5));
                }
                Background::Gradient(line.into())
            }
            _ => Background::Color(self.color),
        };
        renderer.fill_quad(Quad { bounds: fill, border: round, ..Quad::default() }, paint);
        if active {
            let r = 7.0;
            renderer.fill_quad(
                Quad {
                    bounds: Rectangle::new(Point::new(thumb.x - r, thumb.y - r), Size::new(r * 2.0, r * 2.0)),
                    border: Border { radius: super::theme::round(r).into(), ..Border::default() },
                    shadow: super::theme::shadow(Color::from_rgba(0.0, 0.0, 0.0, 0.35), 1.0, 6.0),
                    ..Quad::default()
                },
                Background::Color(Color::WHITE),
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if state.dragging {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

impl<'a, Message: 'a> From<Slider<'a, Message>> for Element<'a, Message> {
    fn from(s: Slider<'a, Message>) -> Self {
        Element::new(s)
    }
}
