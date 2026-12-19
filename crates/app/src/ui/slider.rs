//! Sliders for volume, seeking, the equalizer and settings. Every one of
//! them answers the mouse wheel. The seek bar can draw the song's waveform.
//!
//! While dragging, `on_change` reports the value under the pointer and
//! `on_release` fires once when the button comes up (seek on release, save on
//! release). A wheel notch changes the value by `step` and fires both.
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::{Background, Border, Color, Element, Event, Length, Point, Rectangle, Size};

pub struct Slider<'a, Message> {
    value: f32,
    on_change: Box<dyn Fn(f32) -> Message + 'a>,
    on_release: Option<Box<dyn Fn(f32) -> Message + 'a>>,
    step: f32,
    width: Length,
    height: f32,
    vertical: bool,
    color: Color,
    track: Color,
    wave: Option<&'a [f32]>,
    /// How many 100 ms slots the song has, so a partly measured wave lines
    /// up with the playhead instead of being stretched across the bar.
    wave_len: usize,
    wave_style: crate::prefs::SeekStyle,
    /// Where the song is buffered/played up to on a waveform (for dimming).
    centered: bool,
}

#[derive(Default)]
struct State {
    dragging: bool,
    hovered: bool,
}

pub fn slider<'a, Message>(value: f32, on_change: impl Fn(f32) -> Message + 'a) -> Slider<'a, Message> {
    Slider {
        value: value.clamp(0.0, 1.0),
        on_change: Box::new(on_change),
        on_release: None,
        step: 0.05,
        width: Length::Fill,
        height: 18.0,
        vertical: false,
        color: Color::WHITE,
        track: Color::from_rgba(1.0, 1.0, 1.0, 0.18),
        wave: None,
        wave_len: 0,
        wave_style: crate::prefs::SeekStyle::Wave,
        centered: false,
    }
}

impl<'a, Message> Slider<'a, Message> {
    pub fn on_release(mut self, f: impl Fn(f32) -> Message + 'a) -> Self {
        self.on_release = Some(Box::new(f));
        self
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
    pub fn wave_style(mut self, style: crate::prefs::SeekStyle) -> Self {
        self.wave_style = style;
        if style == crate::prefs::SeekStyle::Line {
            self.wave = None;
        }
        self
    }
    /// Values run from the middle (EQ gain): the fill starts at 0.5.
    pub fn centered(mut self) -> Self {
        self.centered = true;
        self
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
        tree::State::new(State::default())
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
                let v = cursor.position().map(|p| self.value_at(bounds, p)).unwrap_or(self.value);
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
                    let v = (self.value + notches * self.step).clamp(0.0, 1.0);
                    shell.publish((self.on_change)(v));
                    if let Some(f) = &self.on_release {
                        shell.publish(f(v));
                    }
                    shell.capture_event();
                }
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
        let v = self.value;

        if let Some(values) = self.wave {
            // Waveform: one rounded bar (or dot) per slice of time, played part
            // in colour, scaled to the song's loudest moment.
            use crate::prefs::SeekStyle;
            let style = self.wave_style;
            let (bar_w, gap) = if style == SeekStyle::Dots { (3.0, 2.5) } else { (2.0, 1.5) };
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
                let color = if played { self.color } else { Color::from_rgba(1.0, 1.0, 1.0, if active { 0.34 } else { 0.24 }) };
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
                    Background::Color(Color::WHITE),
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
        let round = Border { radius: (thickness / 2.0).into(), ..Border::default() };
        renderer.fill_quad(Quad { bounds: track, border: round, ..Quad::default() }, Background::Color(self.track));
        renderer.fill_quad(Quad { bounds: fill, border: round, ..Quad::default() }, Background::Color(self.color));
        if active {
            let r = 7.0;
            renderer.fill_quad(
                Quad {
                    bounds: Rectangle::new(Point::new(thumb.x - r, thumb.y - r), Size::new(r * 2.0, r * 2.0)),
                    border: Border { radius: r.into(), ..Border::default() },
                    shadow: iced::Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.35), offset: iced::Vector::new(0.0, 1.0), blur_radius: 6.0 },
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
