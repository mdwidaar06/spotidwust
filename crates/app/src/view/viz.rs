//! The spectrum and the oscilloscope of the Now Playing views, drawn with the
//! canvas the way the Tauri app drew them on an HTML canvas. They show what
//! [`live`] has heard at the moment they are drawn.
use crate::app::Message;
use crate::live;
use crate::prefs::{VisualiserStyle, VizStyle};
use iced::widget::canvas::{self, gradient, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::{border, mouse, Color, Element, Length, Point, Radians, Rectangle, Renderer, Size, Theme};
use std::cell::Cell;

/// What a visualiser shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Music {
    /// The song that is playing.
    Playing,
    /// A moment of some song, standing still: for pictures in Settings.
    Sample,
}

impl Music {
    /// Draws with how loud each pitch is, and where each was highest lately.
    fn bands<R>(self, draw: impl FnOnce(&[f32], &[f32]) -> R) -> R {
        match self {
            Music::Playing => live::meters(|m| draw(&m.levels, &m.peaks)),
            Music::Sample => {
                let sample = live::sample().spectrum;
                draw(&sample, &sample)
            }
        }
    }
}

/// The spectrum in `style`, all of it in shades of `color` (the accent):
/// bars with peak caps (over a faded reflection for Mirrored and Glow, with a
/// halo for Glow), square bars, a stepped line, needles, an LED meter, a
/// filled wave, or bars round a ring.
pub fn spectrum<'a>(music: Music, bars: usize, style: VizStyle, color: Color) -> Element<'a, Message> {
    canvas::Canvas::new(Spectrum { music, bars: bars.max(1), style, color }).width(Length::Fill).height(Length::Fill).into()
}

/// The visualiser drawn over the player bar, in the chosen style, see-through
/// and fading upwards so the bar stays readable. `strength` fades it in and
/// out with playback. It never takes the pointer, so everything under it
/// stays clickable.
pub fn front<'a>(color: Color, strength: f32, radius: f32, style: VisualiserStyle, bass_left: bool) -> Element<'a, Message> {
    canvas::Canvas::new(Over { music: Music::Playing, color, strength, radius, style, bass_left, reach: 0.5 }).width(Length::Fill).height(Length::Fill).into()
}

/// The same with a spectrum that stands still and the whole height to
/// itself: its picture in Settings.
pub fn picture<'a>(color: Color, style: VisualiserStyle, bass_left: bool) -> Element<'a, Message> {
    canvas::Canvas::new(Over { music: Music::Sample, color, strength: 1.0, radius: 0.0, style, bass_left, reach: 0.92 }).width(Length::Fill).height(Length::Fill).into()
}

/// The visualiser over the player bar.
#[derive(Clone, Copy)]
struct Over {
    music: Music,
    color: Color,
    strength: f32,
    radius: f32,
    style: VisualiserStyle,
    /// From the bass on the left; else mirrored with the bass in the middle.
    bass_left: bool,
    /// How much of the height full level takes (0..1).
    reach: f32,
}

/// The same with the spectrum it draws.
struct Front<'a> {
    spectrum: &'a [f32],
    over: Over,
}

impl std::ops::Deref for Front<'_> {
    type Target = Over;
    fn deref(&self) -> &Over {
        &self.over
    }
}

/// Catmull-Rom through the bands at fractional band `f`: a soft, rounded line.
fn smooth_band(spectrum: &[f32], f: f32) -> f32 {
    let n = spectrum.len();
    let band = |i: isize| spectrum[i.clamp(0, n as isize - 1) as usize];
    let (i, t) = (f.floor() as isize, f.fract());
    let (a, b, c, d) = (band(i - 1), band(i), band(i + 1), band(i + 2));
    let v = 0.5 * ((2.0 * b) + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (-a + 3.0 * b - 3.0 * c + d) * t * t * t);
    v.clamp(0.0, 1.0)
}

/// The spectrum at `x` (0..1), mirrored around the middle and smoothed, the
/// same shape as the visualiser behind the bar.
pub fn surface_at(spectrum: &[f32], x: f32) -> f32 {
    let n = spectrum.len();
    if n < 4 {
        return 0.0;
    }
    let m = (x * 2.0 - 1.0).abs();
    smooth_band(spectrum, m.powf(1.35) * (n as f32 * 0.81) + 2.0)
}

/// The spectrum at `x` (0..1) from the bass on the left to the treble on the
/// right, smoothed: the classic analyser of the Spectrum style. It reads the
/// same bands as `surface_at`.
pub fn analyser_at(spectrum: &[f32], x: f32) -> f32 {
    let n = spectrum.len();
    if n < 4 {
        return 0.0;
    }
    smooth_band(spectrum, x.clamp(0.0, 1.0) * (n as f32 * 0.81) + 2.0)
}

/// How high the visualiser over the bar reaches, in px: a sliver in silence,
/// at most half the bar's height at full level, all of it scaled by `strength`.
pub fn front_height(level: f32, height: f32, strength: f32) -> f32 {
    (0.06 + level.clamp(0.0, 1.0) * 0.94) * height * 0.5 * strength.clamp(0.0, 1.0)
}

/// The bars' layout across a span of px: one bar per ~20 px (24 to 64 of
/// them), each centred in an equal slot with a small gap (a sliver for the
/// square styles). The shader lays its bars out the same way across the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarLayout {
    pub count: usize,
    pub slot: f32,
    pub width: f32,
}

impl BarLayout {
    pub fn across(span: f32, square: bool) -> Self {
        let span = span.max(1.0);
        let count = ((span / 20.0).round() as usize).clamp(24, 64);
        let slot = span / count as f32;
        let gap = if square { (slot * 0.14).clamp(1.5, 4.0) } else { (slot * 0.35).clamp(2.0, 8.0) };
        Self { count, slot, width: (slot - gap).max(1.0) }
    }

    /// Bar `i`'s left edge, from the start of the span.
    pub fn left(&self, i: usize) -> f32 {
        i as f32 * self.slot + (self.slot - self.width) / 2.0
    }

    /// Where bar `i` reads the spectrum: its centre, 0..1 across the span.
    pub fn centre(&self, i: usize) -> f32 {
        (i as f32 + 0.5) / self.count as f32
    }
}

impl Front<'_> {
    /// The spectrum at `u` across the bar, as Settings place the bass.
    fn at(&self, u: f32) -> f32 {
        if self.bass_left {
            analyser_at(self.spectrum, u)
        } else {
            surface_at(self.spectrum, u)
        }
    }

    /// How high `level` reaches in a box `height` px tall, at strength `s`.
    fn rise(&self, level: f32, height: f32, s: f32) -> f32 {
        front_height(level, height, s) * self.reach / 0.5
    }

    /// From where full level reaches down to the bottom edge, for shading.
    fn shade(&self, height: f32) -> gradient::Linear {
        gradient::Linear::new(Point::new(0.0, height * (1.0 - self.reach)), Point::new(0.0, height))
    }
}

impl canvas::Program<Message> for Over {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let s = self.strength.clamp(0.0, 1.0);
        if s < 0.01 {
            return vec![frame.into_geometry()];
        }
        self.music.bands(|spectrum, _| {
            let front = Front { spectrum, over: *self };
            match self.style {
                VisualiserStyle::Liquid => front.liquid(&mut frame, s),
                VisualiserStyle::Bars | VisualiserStyle::Flat => front.bars(&mut frame, s),
                VisualiserStyle::Blocks => front.blocks(&mut frame, s),
                VisualiserStyle::Spectrum => front.analyser(&mut frame, s),
                VisualiserStyle::Ribbon => front.ribbon(&mut frame, s),
            }
        });
        vec![frame.into_geometry()]
    }
}

impl Front<'_> {
    /// A point on a line that runs inside the bar's rounded bottom corners and
    /// tapers to nothing there over `ramp` px: `u` 0..1 along it, `level` 0..1 high.
    fn tapered(&self, size: Size, u: f32, level: f32, s: f32, ramp: f32) -> Point {
        let r = self.radius;
        let span = (size.width - 2.0 * r).max(1.0);
        let ramp = ramp.max(1.0);
        let taper = (u * span / ramp).min((1.0 - u) * span / ramp).clamp(0.0, 1.0);
        let taper = taper * taper * (3.0 - 2.0 * taper);
        Point::new(r + u * span, size.height - self.rise(level, size.height, s) * taper)
    }

    /// A line across the bar through `steps` points of `level` (0..1 along
    /// it), and the area under it down to the bottom edge.
    fn outline(&self, size: Size, s: f32, steps: usize, ramp: f32, level: impl Fn(f32) -> f32) -> (Path, Path) {
        let (w, h, r) = (size.width, size.height, self.radius);
        let points: Vec<Point> = (0..=steps)
            .map(|k| {
                let u = k as f32 / steps as f32;
                self.tapered(size, u, level(u), s, ramp)
            })
            .collect();
        let body = Path::new(|p| {
            p.move_to(Point::new(r, h));
            for point in &points {
                p.line_to(*point);
            }
            p.line_to(Point::new(w - r, h));
            p.close();
        });
        let line = Path::new(|p| {
            p.move_to(points[0]);
            for point in &points[1..] {
                p.line_to(*point);
            }
        });
        (body, line)
    }

    fn liquid(&self, frame: &mut Frame, s: f32) {
        let h = frame.height();
        let (body, line) = self.outline(frame.size(), s, 96, self.radius, |u| self.at(u));
        // Light where it crosses the time and the seek bar, so they stay legible.
        let fill = self.shade(h)
            .add_stop(0.0, alpha(self.color, 0.04 * s))
            .add_stop(1.0, alpha(self.color, 0.3 * s));
        frame.fill(&body, fill);
        frame.stroke(&line, Stroke::default().with_width(1.5).with_color(alpha(self.color, 0.55 * s)).with_line_cap(LineCap::Round).with_line_join(LineJoin::Round));
    }

    /// Bars along the bottom edge, between the rounded corners, each bright
    /// at its top and fading down to the edge: rounded, or square and wider.
    fn bars(&self, frame: &mut Frame, s: f32) {
        let (w, h) = (frame.width(), frame.height());
        let r = self.radius;
        let square = self.style == VisualiserStyle::Flat;
        let layout = BarLayout::across((w - 2.0 * r).max(1.0), square);
        let round = if square { 0.0 } else { layout.width / 2.0 };
        let top_color = lighten(self.color, 0.25);
        for i in 0..layout.count {
            let bh = self.rise(self.at(layout.centre(i)), h, s).max(2.0);
            let (x, top) = (r + layout.left(i), h - bh);
            let bar = Path::rounded_rectangle(Point::new(x, top), Size::new(layout.width, bh), border::Radius::from(round).bottom(0.0));
            let fill = gradient::Linear::new(Point::new(0.0, top), Point::new(0.0, h))
                .add_stop(0.0, alpha(top_color, 0.42 * s))
                .add_stop(0.4, alpha(self.color, 0.24 * s))
                .add_stop(1.0, alpha(self.color, 0.08 * s));
            frame.fill(&bar, fill);
        }
    }

    /// Stacked blocks along the bottom edge: a block lights up whole.
    fn blocks(&self, frame: &mut Frame, s: f32) {
        let (w, h) = (frame.width(), frame.height());
        let r = self.radius;
        let layout = BarLayout::across((w - 2.0 * r).max(1.0), true);
        const BLOCK: f32 = 5.0;
        let lit = Path::new(|p| {
            for i in 0..layout.count {
                let rows = (self.rise(self.at(layout.centre(i)), h, s) / BLOCK).round().max(1.0) as usize;
                for row in 0..rows {
                    p.rectangle(Point::new(r + layout.left(i), h - (row + 1) as f32 * BLOCK + 1.5), Size::new(layout.width, BLOCK - 1.5));
                }
            }
        });
        let fill = self.shade(h)
            .add_stop(0.0, alpha(lighten(self.color, 0.4), 0.5 * s))
            .add_stop(1.0, alpha(self.color, 0.2 * s));
        frame.fill(&lit, fill);
    }

    /// A ribbon low in the bar that swells up and down round its middle.
    fn ribbon(&self, frame: &mut Frame, s: f32) {
        let (h, middle) = (frame.height(), frame.height() * (1.0 - self.reach * 0.56));
        let size = frame.size();
        let points = |side: f32| {
            (0..=120).map(move |k| {
                let u = k as f32 / 120.0;
                // As far from the middle as the liquid's line is from the edge, and a bit.
                let p = self.tapered(size, u, self.at(u), s, self.radius);
                Point::new(p.x, middle + side * ((h - p.y) * 0.5 + 0.4))
            })
        };
        let line = |side: f32| {
            Path::new(|p| {
                for (k, point) in points(side).enumerate() {
                    if k == 0 { p.move_to(point) } else { p.line_to(point) }
                }
            })
        };
        let body = Path::new(|p| {
            for (k, point) in points(-1.0).chain(points(1.0).collect::<Vec<_>>().into_iter().rev()).enumerate() {
                if k == 0 { p.move_to(point) } else { p.line_to(point) }
            }
            p.close();
        });
        frame.fill(&body, alpha(self.color, 0.2 * s));
        let stroke = Stroke::default().with_width(1.2).with_color(alpha(lighten(self.color, 0.35), 0.6 * s)).with_line_join(LineJoin::Round);
        frame.stroke(&line(-1.0), stroke);
        frame.stroke(&line(1.0), stroke);
    }

    /// The spectrum as a bright thin line, with a soft glow and a faint fill
    /// under it.
    fn analyser(&self, frame: &mut Frame, s: f32) {
        let h = frame.height();
        // Loud bass at an end: a gentler rise from the corners there.
        let (body, line) = self.outline(frame.size(), s, 160, self.radius * 3.0, |u| self.at(u));
        let fill = self.shade(h)
            .add_stop(0.0, alpha(self.color, 0.2 * s))
            .add_stop(1.0, alpha(self.color, 0.04 * s));
        frame.fill(&body, fill);
        let stroke = |width: f32, color: Color| Stroke::default().with_width(width).with_color(color).with_line_cap(LineCap::Round).with_line_join(LineJoin::Round);
        // Canvas has no blur: wider, fainter copies make the glow.
        frame.stroke(&line, stroke(8.0, alpha(self.color, 0.08 * s)));
        frame.stroke(&line, stroke(4.0, alpha(self.color, 0.18 * s)));
        frame.stroke(&line, stroke(1.5, alpha(lighten(self.color, 0.45), 0.95 * s)));
    }
}

/// The wave as it is heard, a smooth line through the middle.
pub fn scope<'a>(color: Color, glow: bool) -> Element<'a, Message> {
    canvas::Canvas::new(Scope { color, glow }).width(Length::Fill).height(Length::Fill).into()
}

/// Resamples bands to `n` bars: averages when shrinking, interpolates when growing.
pub fn resample(src: &[f32], n: usize) -> Vec<f32> {
    let m = src.len();
    let mut out = vec![0.0; n];
    if m == 0 {
        return out;
    }
    for (i, slot) in out.iter_mut().enumerate() {
        let a = i as f32 * m as f32 / n as f32;
        let b = (i + 1) as f32 * m as f32 / n as f32;
        *slot = if b - a <= 1.0 {
            let x = ((a + b) / 2.0 - 0.5).clamp(0.0, (m - 1) as f32);
            let lo = x.floor() as usize;
            let hi = (lo + 1).min(m - 1);
            let t = x - lo as f32;
            src[lo] * (1.0 - t) + src[hi] * t
        } else {
            let (mut sum, mut weight) = (0.0, 0.0);
            for (k, v) in src.iter().enumerate().take(b.ceil() as usize).skip(a.floor() as usize) {
                let cover = b.min(k as f32 + 1.0) - a.max(k as f32);
                sum += v * cover;
                weight += cover;
            }
            if weight > 0.0 {
                sum / weight
            } else {
                0.0
            }
        };
    }
    out
}

#[derive(Clone, Copy)]
struct Spectrum {
    music: Music,
    bars: usize,
    style: VizStyle,
    color: Color,
}

/// The same with the bands it draws.
struct Bands<'a> {
    levels: &'a [f32],
    peaks: &'a [f32],
    of: Spectrum,
}

impl std::ops::Deref for Bands<'_> {
    type Target = Spectrum;
    fn deref(&self) -> &Spectrum {
        &self.of
    }
}

fn alpha(c: Color, a: f32) -> Color {
    Color { a: c.a * a, ..c }
}

/// `c` moved towards white by `t` (0..1).
fn lighten(c: Color, t: f32) -> Color {
    Color { r: c.r + (1.0 - c.r) * t, g: c.g + (1.0 - c.g) * t, b: c.b + (1.0 - c.b) * t, a: c.a }
}

/// `c` moved towards black by `t` (0..1).
fn deepen(c: Color, t: f32) -> Color {
    Color { r: c.r * (1.0 - t), g: c.g * (1.0 - t), b: c.b * (1.0 - t), a: c.a }
}

/// What a spectrum keeps between frames: the parts that don't move with the
/// music (the Dots style's unlit cells, the Radial style's ring), drawn once
/// and again only when the size, the style or the colour changes.
#[derive(Default)]
struct SpectrumState {
    still: canvas::Cache,
    drawn_for: Cell<Option<(VizStyle, usize, [u32; 4])>>,
}

impl canvas::Program<Message> for Spectrum {
    type State = SpectrumState;

    fn draw(&self, state: &SpectrumState, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        self.music.bands(|levels, peaks| {
            let bands = Bands { levels, peaks, of: *self };
            match self.style {
                VizStyle::Bars | VizStyle::Mirror | VizStyle::Glow => vec![bands.bars(renderer, bounds)],
                VizStyle::Flat => vec![bands.flat(renderer, bounds.size())],
                VizStyle::Steps => vec![bands.steps(renderer, bounds.size())],
                VizStyle::Needles => vec![bands.needles(renderer, bounds.size())],
                VizStyle::Dots => bands.dots(state, renderer, bounds.size()),
                VizStyle::Wave => vec![bands.wave(renderer, bounds.size())],
                VizStyle::Radial => bands.radial(state, renderer, bounds.size()),
            }
        })
    }
}

impl Bands<'_> {
    /// The still layer, drawn by `draw` only if it was last drawn for
    /// another style, bar count or colour (the cache notices a new size).
    fn still(&self, state: &SpectrumState, renderer: &Renderer, size: Size, draw: impl FnOnce(&mut Frame)) -> Geometry {
        let c = self.color;
        let key = Some((self.style, self.bars, [c.r.to_bits(), c.g.to_bits(), c.b.to_bits(), c.a.to_bits()]));
        if state.drawn_for.get() != key {
            state.still.clear();
            state.drawn_for.set(key);
        }
        state.still.draw(renderer, size, draw)
    }

    /// Bars, Mirrored and Glow: rounded bars with peak caps, over a faded
    /// reflection for the mirrored two, and a halo for Glow.
    fn bars(&self, renderer: &Renderer, bounds: Rectangle) -> Geometry {
        let mut frame = Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let n = self.bars;
        let levels = resample(self.levels, n);
        let peaks = resample(self.peaks, n);
        let mirror = self.style != VizStyle::Bars;
        let main = if mirror { h * 0.74 } else { h };
        let slot = w / n as f32;
        let gap = (slot * 0.22).max(1.0);
        let bw = (slot - gap).max(1.0);
        let radius = (bw / 2.0).min(3.0);
        let cap = 2.0;
        let room = (main - cap - 2.0).max(1.0);
        let bar = |i: usize| {
            let x = i as f32 * slot + gap / 2.0;
            let bh = (levels[i].clamp(0.0, 1.0) * room).max(2.0);
            (x, bh)
        };

        if self.style == VizStyle::Glow {
            // Canvas has no shadow blur: two wider, fainter copies make the halo.
            for (grow, a) in [(4.0, 0.08), (2.0, 0.14)] {
                let halo = Path::new(|p| {
                    for i in 0..n {
                        let (x, bh) = bar(i);
                        p.rounded_rectangle(Point::new(x - grow, main - bh - grow), Size::new(bw + grow * 2.0, bh + grow), border::Radius::from(radius + grow).bottom(0.0));
                    }
                });
                frame.fill(&halo, alpha(self.color, a));
            }
        }
        let body = Path::new(|p| {
            for i in 0..n {
                let (x, bh) = bar(i);
                p.rounded_rectangle(Point::new(x, main - bh), Size::new(bw, bh), border::Radius::from(radius).bottom(0.0));
            }
        });
        frame.fill(&body, self.color);
        let caps = Path::new(|p| {
            for (i, peak) in peaks.iter().enumerate() {
                if *peak >= 0.01 {
                    let x = i as f32 * slot + gap / 2.0;
                    p.rectangle(Point::new(x, main - peak.min(1.0) * room - cap - 1.0), Size::new(bw, cap));
                }
            }
        });
        frame.fill(&caps, alpha(self.color, 0.9));

        if mirror {
            // The reflection: the same bars flipped under the baseline, fading out.
            let top = main + 2.0;
            let fade = gradient::Linear::new(Point::new(0.0, top), Point::new(0.0, h)).add_stop(0.0, alpha(self.color, 0.3)).add_stop(1.0, alpha(self.color, 0.0));
            let reflection = Path::new(|p| {
                for i in 0..n {
                    let (x, bh) = bar(i);
                    let rh = bh.min(h - top);
                    if rh > 0.0 {
                        p.rounded_rectangle(Point::new(x, top), Size::new(bw, rh), border::Radius::from(radius).top(0.0));
                    }
                }
            });
            frame.fill(&reflection, fade);
        }
        frame.into_geometry()
    }

    /// Square bars side by side, darker at the foot: no caps, no reflection.
    fn flat(&self, renderer: &Renderer, size: Size) -> Geometry {
        let mut frame = Frame::new(renderer, size);
        // Fewer and wider than the round bars.
        let n = (self.bars * 2 / 3).max(8);
        let slot = size.width / n as f32;
        let gap = (slot * 0.12).max(1.0);
        let bars = Path::new(|p| {
            for (i, level) in resample(self.levels, n).iter().enumerate() {
                let h = (level.clamp(0.0, 1.0) * size.height).max(2.0);
                p.rectangle(Point::new(i as f32 * slot + gap / 2.0, size.height - h), Size::new(slot - gap, h));
            }
        });
        let shade = gradient::Linear::new(Point::new(0.0, size.height), Point::ORIGIN)
            .add_stop(0.0, deepen(self.color, 0.35))
            .add_stop(0.7, self.color)
            .add_stop(1.0, lighten(self.color, 0.2));
        frame.fill(&bars, shade);
        frame.into_geometry()
    }

    /// The bars' tops as one stepped line, with a faint fill under it and
    /// short marks where the peaks hold.
    fn steps(&self, renderer: &Renderer, size: Size) -> Geometry {
        let mut frame = Frame::new(renderer, size);
        let (w, h) = (size.width, size.height);
        let n = (self.bars * 2 / 3).max(8);
        let slot = w / n as f32;
        let room = (h - 3.0).max(1.0);
        let y = |level: f32| h - 1.0 - level.clamp(0.0, 1.0) * room;
        let levels = resample(self.levels, n);
        let along = |p: &mut canvas::path::Builder| {
            for (i, level) in levels.iter().enumerate() {
                p.line_to(Point::new(i as f32 * slot, y(*level)));
                p.line_to(Point::new((i + 1) as f32 * slot, y(*level)));
            }
        };
        let body = Path::new(|p| {
            p.move_to(Point::new(0.0, h));
            along(p);
            p.line_to(Point::new(w, h));
            p.close();
        });
        let fill = gradient::Linear::new(Point::ORIGIN, Point::new(0.0, h)).add_stop(0.0, alpha(self.color, 0.42)).add_stop(1.0, alpha(self.color, 0.06));
        frame.fill(&body, fill);
        let line = Path::new(|p| {
            p.move_to(Point::new(0.0, y(levels[0])));
            along(p);
        });
        frame.stroke(&line, Stroke::default().with_width(2.0).with_color(lighten(self.color, 0.25)));
        let marks = Path::new(|p| {
            for (i, peak) in resample(self.peaks, n).iter().enumerate() {
                if *peak >= 0.01 {
                    p.rectangle(Point::new((i as f32 + 0.2) * slot, y(*peak) - 1.0), Size::new(slot * 0.6, 1.5));
                }
            }
        });
        frame.fill(&marks, alpha(lighten(self.color, 0.5), 0.6));
        frame.into_geometry()
    }

    /// Thin lines that grow both ways from the middle, fading at their ends.
    fn needles(&self, renderer: &Renderer, size: Size) -> Geometry {
        let mut frame = Frame::new(renderer, size);
        let n = ((size.width / 7.0) as usize).clamp(8, self.bars * 2);
        let (slot, middle) = (size.width / n as f32, size.height / 2.0);
        let width = (slot * 0.34).clamp(1.5, 3.0);
        let needles = Path::new(|p| {
            for (i, level) in resample(self.levels, n).iter().enumerate() {
                let half = (level.clamp(0.0, 1.0) * middle).max(1.0);
                p.rounded_rectangle(Point::new((i as f32 + 0.5) * slot - width / 2.0, middle - half), Size::new(width, half * 2.0), (width / 2.0).into());
            }
        });
        let faint = alpha(self.color, 0.35);
        let shade = gradient::Linear::new(Point::ORIGIN, Point::new(0.0, size.height))
            .add_stop(0.0, faint)
            .add_stop(0.5, lighten(self.color, 0.25))
            .add_stop(1.0, faint);
        frame.fill(&needles, shade);
        frame.into_geometry()
    }

    /// An LED meter: each column lights its cells up to its level, deeper at
    /// the bottom and lighter towards the top, under a bright cap that holds
    /// at the peak and then falls. The unlit cells stay faintly visible.
    fn dots(&self, state: &SpectrumState, renderer: &Renderer, size: Size) -> Vec<Geometry> {
        let grid = DotGrid::fit(size.width, size.height, self.bars);
        let cell = grid.cell();
        let round = border::Radius::from((cell.height * 0.3).min(3.0));
        let unlit = self.still(state, renderer, size, |frame| {
            let cells = Path::new(|p| {
                for col in 0..grid.cols {
                    for row in 0..grid.rows {
                        p.rounded_rectangle(grid.cell_at(col, row, size.height), cell, round);
                    }
                }
            });
            frame.fill(&cells, alpha(self.color, 0.08));
        });
        let levels = resample(self.levels, grid.cols);
        let peaks = resample(self.peaks, grid.cols);
        let mut frame = Frame::new(renderer, size);
        let lit = Path::new(|p| {
            for (col, level) in levels.iter().enumerate() {
                for row in 0..grid.lit(*level) {
                    p.rounded_rectangle(grid.cell_at(col, row, size.height), cell, round);
                }
            }
        });
        let zones = gradient::Linear::new(Point::new(0.0, size.height), Point::ORIGIN)
            .add_stop(0.0, deepen(self.color, 0.18))
            .add_stop(0.55, self.color)
            .add_stop(1.0, lighten(self.color, 0.45));
        frame.fill(&lit, zones);
        let caps = Path::new(|p| {
            for (col, peak) in peaks.iter().enumerate() {
                if let Some(row) = grid.peak_row(*peak) {
                    p.rounded_rectangle(grid.cell_at(col, row, size.height), cell, round);
                }
            }
        });
        frame.fill(&caps, alpha(lighten(self.color, 0.55), 0.95));
        vec![unlit, frame.into_geometry()]
    }

    /// A smooth filled curve through the bands, bass on the left, with a
    /// glowing line along its top and a faint line where the peaks hold.
    fn wave(&self, renderer: &Renderer, size: Size) -> Geometry {
        let mut frame = Frame::new(renderer, size);
        let (w, h) = (size.width, size.height);
        // Half as many points as bars: a wave, not a trace of every band.
        let n = (self.bars / 2).max(8);
        // Room above for the line's glow.
        let room = (h - 6.0).max(1.0);
        let points = |values: Vec<f32>| -> Vec<Point> {
            values.iter().enumerate().map(|(i, v)| Point::new(i as f32 * w / (n - 1) as f32, h - 1.0 - v.clamp(0.0, 1.0) * room)).collect()
        };
        let levels = points(resample(self.levels, n));
        let peaks = points(resample(self.peaks, n));
        let body = Path::new(|p| {
            p.move_to(Point::new(0.0, h));
            p.line_to(levels[0]);
            smooth_through(p, &levels);
            p.line_to(Point::new(w, h));
            p.close();
        });
        let fill = gradient::Linear::new(Point::new(0.0, h - room), Point::new(0.0, h))
            .add_stop(0.0, alpha(self.color, 0.55))
            .add_stop(1.0, alpha(deepen(self.color, 0.3), 0.06));
        frame.fill(&body, fill);
        let line = |values: &[Point]| {
            Path::new(|p| {
                p.move_to(values[0]);
                smooth_through(p, values);
            })
        };
        let stroke = |width: f32, color: Color| Stroke::default().with_width(width).with_color(color).with_line_cap(LineCap::Round).with_line_join(LineJoin::Round);
        frame.stroke(&line(&peaks), stroke(1.0, alpha(lighten(self.color, 0.5), 0.4)));
        let top = line(&levels);
        // Canvas has no blur: wider, fainter copies make the glow.
        frame.stroke(&top, stroke(8.0, alpha(self.color, 0.08)));
        frame.stroke(&top, stroke(4.0, alpha(self.color, 0.18)));
        frame.stroke(&top, stroke(2.0, lighten(self.color, 0.3)));
        frame.into_geometry()
    }

    /// Bars round a ring, mirrored so both sides match with the bass at the
    /// top, lighter above and deeper below, each with a soft halo and a dot
    /// where its peak holds. A wide, short box (the panel) gets a half ring
    /// rising from its bottom edge.
    fn radial(&self, state: &SpectrumState, renderer: &Renderer, size: Size) -> Vec<Geometry> {
        use std::f32::consts::PI;
        let ring = Ring::fit(size.width, size.height, self.bars);
        let guide = self.still(state, renderer, size, |frame| {
            let circle = Path::new(|p| {
                if ring.half {
                    p.arc(canvas::path::Arc { center: ring.centre, radius: ring.inner, start_angle: Radians(PI), end_angle: Radians(2.0 * PI) });
                } else {
                    p.circle(ring.centre, ring.inner);
                }
            });
            if !ring.half {
                frame.fill(&circle, alpha(self.color, 0.05));
            }
            frame.stroke(&circle, Stroke::default().with_width(1.0).with_color(alpha(self.color, 0.3)));
        });
        let half = ring.count / 2;
        let levels = resample(self.levels, half);
        let peaks = resample(self.peaks, half);
        let width = ring.bar_width();
        // Clear of the guide, round cap included.
        let start = ring.inner + width;
        let at = |i: usize, r: f32| {
            let (x, y) = ring.direction(i);
            Point::new(ring.centre.x + x * r, ring.centre.y + y * r)
        };
        let spokes = Path::new(|p| {
            for i in 0..ring.count {
                p.move_to(at(i, start));
                p.line_to(at(i, start + (levels[ring.band(i)].clamp(0.0, 1.0) * ring.reach).max(0.5)));
            }
        });
        let top = ring.centre.y - ring.inner - ring.reach;
        let bottom = if ring.half { ring.centre.y } else { ring.centre.y + ring.inner + ring.reach };
        let shade = gradient::Linear::new(Point::new(0.0, top), Point::new(0.0, bottom))
            .add_stop(0.0, lighten(self.color, 0.3))
            .add_stop(0.5, self.color)
            .add_stop(1.0, deepen(self.color, 0.2));
        let mut frame = Frame::new(renderer, size);
        let spoke = |width: f32| Stroke::default().with_width(width).with_line_cap(LineCap::Round);
        frame.stroke(&spokes, spoke(width * 2.6).with_color(alpha(self.color, 0.12)));
        frame.stroke(&spokes, Stroke { style: canvas::Style::Gradient(shade.into()), ..spoke(width) });
        let dots = Path::new(|p| {
            for i in 0..ring.count {
                let peak = peaks[ring.band(i)];
                if peak >= 0.01 {
                    p.circle(at(i, start + peak.min(1.0) * ring.reach + width * 1.3), width * 0.45);
                }
            }
        });
        frame.fill(&dots, alpha(lighten(self.color, 0.5), 0.9));
        vec![guide, frame.into_geometry()]
    }
}

/// Continues a path already at `points[0]` smoothly through the rest:
/// quadratic curves through the midpoints, so it never overshoots.
fn smooth_through(p: &mut canvas::path::Builder, points: &[Point]) {
    let n = points.len();
    if n < 3 {
        if let Some(last) = points.last() {
            p.line_to(*last);
        }
        return;
    }
    for i in 1..n - 1 {
        let (a, b) = (points[i], points[i + 1]);
        p.quadratic_curve_to(a, Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0));
    }
    p.line_to(points[n - 1]);
}

/// The Dots style's grid of cells for a box: rows sized by its height (5 to
/// 16 px each), cells about 1.6 times as wide as tall, and never more
/// columns than `bars`. Row 0 is at the bottom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DotGrid {
    pub cols: usize,
    pub rows: usize,
    /// Each cell's slot, in px: across and up.
    pub pitch: (f32, f32),
}

impl DotGrid {
    pub fn fit(width: f32, height: f32, bars: usize) -> Self {
        let (w, h) = (width.max(1.0), height.max(1.0));
        let rows = ((h / (h / 10.0).clamp(5.0, 16.0)).floor() as usize).max(1);
        let up = h / rows as f32;
        let cols = ((w / (up * 1.6)).round() as usize).clamp(1, bars.max(1));
        Self { cols, rows, pitch: (w / cols as f32, up) }
    }

    /// A cell's size: its slot less the gaps.
    pub fn cell(&self) -> Size {
        let (across, up) = self.pitch;
        Size::new((across - (across * 0.22).max(1.5)).max(1.0), (up - (up * 0.3).max(1.5)).max(1.0))
    }

    /// The top left of the cell in `col`, `row` of a box `height` px tall.
    pub fn cell_at(&self, col: usize, row: usize, height: f32) -> Point {
        let cell = self.cell();
        let (across, up) = self.pitch;
        Point::new(col as f32 * across + (across - cell.width) / 2.0, height - (row + 1) as f32 * up + (up - cell.height) / 2.0)
    }

    /// How many cells of a column a level (0..1) lights.
    pub fn lit(&self, level: f32) -> usize {
        (level.clamp(0.0, 1.0) * self.rows as f32).round() as usize
    }

    /// The row a peak's cap sits in: the top cell the peak would light, so
    /// it caps the column while the level rises and holds above it as the
    /// level falls. None at rest.
    pub fn peak_row(&self, peak: f32) -> Option<usize> {
        (peak >= 0.01).then(|| self.lit(peak).clamp(1, self.rows) - 1)
    }
}

/// The Radial style's ring for a box: its centre, the inner radius, how far
/// a bar reaches past it, and how many bars go round (always even, so the
/// two sides mirror). A box more than 2.2 times as wide as tall gets a half
/// ring standing on its bottom edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ring {
    pub centre: Point,
    pub inner: f32,
    pub reach: f32,
    pub count: usize,
    pub half: bool,
}

impl Ring {
    pub fn fit(width: f32, height: f32, bars: usize) -> Self {
        use std::f32::consts::TAU;
        let (w, h) = (width.max(1.0), height.max(1.0));
        let half = w > h * 2.2;
        let (centre, r) = if half { (Point::new(w / 2.0, h), h.min(w / 2.0)) } else { (Point::new(w / 2.0, h / 2.0), w.min(h) / 2.0) };
        let inner = r * if half { 0.36 } else { 0.42 };
        let reach = r * if half { 0.56 } else { 0.48 };
        let around = TAU * inner * if half { 0.5 } else { 1.0 };
        let count = ((around / 9.0).round() as usize).clamp(12, bars.max(12)) / 2 * 2;
        Self { centre, inner, reach, count, half }
    }

    /// The unit direction of bar `i`: clockwise from the top for a full
    /// ring, from the left through the top to the right for a half one.
    pub fn direction(&self, i: usize) -> (f32, f32) {
        use std::f32::consts::PI;
        let t = (i as f32 + 0.5) / self.count as f32;
        let angle = if self.half { PI + t * PI } else { -PI / 2.0 + t * 2.0 * PI };
        (angle.cos(), angle.sin())
    }

    /// Which of the `count / 2` mirrored bands bar `i` shows: 0, the bass,
    /// at the top, rising towards the treble down both sides.
    pub fn band(&self, i: usize) -> usize {
        let half = self.count / 2;
        if self.half {
            if i < half {
                half - 1 - i
            } else {
                i - half
            }
        } else if i < half {
            i
        } else {
            self.count - 1 - i
        }
    }

    /// A bar's stroke width: a little over half the space between bars at
    /// the inner radius.
    pub fn bar_width(&self) -> f32 {
        use std::f32::consts::TAU;
        let around = TAU * self.inner * if self.half { 0.5 } else { 1.0 };
        (around / self.count as f32 * 0.55).clamp(1.5, 8.0)
    }
}

struct Scope {
    color: Color,
    glow: bool,
}

impl canvas::Program<Message> for Scope {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let points = live::meters(|m| m.scope);
        let n = points.len();
        let line = 3.0;
        let mid = bounds.height / 2.0;
        let amp = mid - line - if self.glow { 4.0 } else { 0.0 };
        let step = bounds.width / (n - 1) as f32;
        let y = |i: usize| mid - points[i].clamp(-1.0, 1.0) * amp;
        // Quadratic curves through the midpoints: smooth without overshoot.
        let path = Path::new(|p| {
            p.move_to(Point::new(0.0, y(0)));
            for i in 1..n - 1 {
                p.quadratic_curve_to(Point::new(i as f32 * step, y(i)), Point::new((i as f32 + 0.5) * step, (y(i) + y(i + 1)) / 2.0));
            }
            p.line_to(Point::new(bounds.width, y(n - 1)));
        });
        let stroke = |width: f32, a: f32| Stroke::default().with_color(alpha(self.color, a)).with_width(width).with_line_cap(LineCap::Round).with_line_join(LineJoin::Round);
        if self.glow {
            frame.stroke(&path, stroke(line * 4.0, 0.08));
            frame.stroke(&path, stroke(line * 2.2, 0.18));
        }
        frame.stroke(&path, stroke(line, 1.0));
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::resample;

    #[test]
    fn resampling_keeps_the_shape() {
        let src: Vec<f32> = (0..64).map(|i| i as f32 / 63.0).collect();
        let small = resample(&src, 32);
        assert_eq!(small.len(), 32);
        assert!(small.windows(2).all(|w| w[1] >= w[0]), "still rising");
        assert!((small[0] - 0.008).abs() < 0.01 && (small[31] - 0.992).abs() < 0.01);
        let big = resample(&src, 72);
        assert_eq!(big.len(), 72);
        assert!(big.windows(2).all(|w| w[1] >= w[0]));
        assert!(big.iter().all(|v| (0.0..=1.0).contains(v)));
        assert!(resample(&[], 8).iter().all(|v| *v == 0.0));
    }
}

#[cfg(test)]
mod front_tests {
    use super::{analyser_at, front_height, surface_at, BarLayout};

    #[test]
    fn the_surface_is_mirrored_with_the_bass_in_the_middle() {
        let mut spectrum = [0.0f32; 64];
        spectrum[..8].fill(1.0);
        assert!(surface_at(&spectrum, 0.5) > 0.9);
        assert!(surface_at(&spectrum, 0.02) < 0.05);
        for x in [0.1, 0.3, 0.45] {
            assert!((surface_at(&spectrum, x) - surface_at(&spectrum, 1.0 - x)).abs() < 1e-5);
        }
        assert_eq!(surface_at(&[], 0.5), 0.0);
    }

    #[test]
    fn the_analyser_runs_from_the_bass_on_the_left() {
        let mut spectrum = [0.0f32; 64];
        spectrum[..8].fill(1.0);
        assert!(analyser_at(&spectrum, 0.0) > 0.9);
        assert!(analyser_at(&spectrum, 0.5) < 0.05 && analyser_at(&spectrum, 1.0) < 0.05);
        // The same bands as the liquid surface: its middle is the analyser's left end.
        let ramp: Vec<f32> = (0..64).map(|i| i as f32 / 63.0).collect();
        assert!((analyser_at(&ramp, 0.0) - surface_at(&ramp, 0.5)).abs() < 1e-5);
        assert!((analyser_at(&ramp, 1.0) - surface_at(&ramp, 0.0)).abs() < 1e-5);
        assert!((0..=20).map(|k| analyser_at(&ramp, k as f32 / 20.0)).collect::<Vec<_>>().windows(2).all(|w| w[1] >= w[0] - 1e-6));
        assert!(analyser_at(&ramp, -1.0) == analyser_at(&ramp, 0.0) && analyser_at(&ramp, 2.0) == analyser_at(&ramp, 1.0));
        assert_eq!(analyser_at(&[], 0.5), 0.0);
    }

    #[test]
    fn the_front_reaches_half_the_bar_at_most() {
        let h = 76.0;
        assert!((front_height(1.0, h, 1.0) - h * 0.5).abs() < 1e-4);
        assert!(front_height(5.0, h, 3.0) <= h * 0.5 + 1e-4, "clamped");
        assert!(front_height(0.0, h, 1.0) > 0.0 && front_height(0.0, h, 1.0) < h * 0.05, "a sliver in silence");
        assert_eq!(front_height(1.0, h, 0.0), 0.0);
        assert!((front_height(1.0, h, 0.5) - h * 0.25).abs() < 1e-4, "fades with the strength");
    }

    #[test]
    fn bars_fill_the_span_evenly() {
        for (span, square) in [200.0, 600.0, 1228.0, 1400.0, 3000.0].into_iter().flat_map(|w| [(w, false), (w, true)]) {
            let bars = BarLayout::across(span, square);
            assert!((24..=64).contains(&bars.count), "{span}: {} bars", bars.count);
            assert!((bars.slot * bars.count as f32 - span).abs() < 1e-2, "slots cover the span");
            assert!(bars.width > 0.0 && bars.width < bars.slot, "a gap between bars");
            // Centred in their slots: the same margin at both ends.
            let last = bars.count - 1;
            assert!((bars.left(0) - (span - bars.left(last) - bars.width)).abs() < 1e-2);
            assert!(bars.left(0) >= 0.0 && bars.left(last) + bars.width <= span + 1e-3);
            // Mirrored pairs read mirrored places of the spectrum.
            assert!((bars.centre(0) + bars.centre(last) - 1.0).abs() < 1e-6);
            // Square bars sit closer together.
            assert!(BarLayout::across(span, true).width > BarLayout::across(span, false).width);
        }
        // A desktop-wide bar gets around 48 to 64 bars.
        assert!((48..=64).contains(&BarLayout::across(1228.0, false).count));
        assert_eq!(BarLayout::across(0.0, false).count, 24, "a zero-width span still lays out");
    }
}

#[cfg(test)]
mod style_tests {
    use super::{DotGrid, Ring};

    #[test]
    fn the_dot_grid_fills_its_box() {
        // The Now Playing panel's strip and the full-screen view.
        for (w, h, bars) in [(300.0, 60.0, 32), (700.0, 560.0, 72), (40.0, 8.0, 32)] {
            let grid = DotGrid::fit(w, h, bars);
            assert!(grid.cols >= 1 && grid.cols <= bars && grid.rows >= 1);
            let cell = grid.cell();
            assert!(cell.width < grid.pitch.0 && cell.height < grid.pitch.1, "gaps between cells");
            // The outermost cells stay inside the box.
            let corner = grid.cell_at(grid.cols - 1, grid.rows - 1, h);
            assert!(grid.cell_at(0, 0, h).x >= 0.0 && grid.cell_at(0, 0, h).y + cell.height <= h + 1e-3);
            assert!(corner.x + cell.width <= w + 1e-3 && corner.y >= -1e-3);
        }
        let panel = DotGrid::fit(300.0, 60.0, 32);
        assert_eq!(panel.rows, 10);
        assert!(panel.cols > 20, "{} columns", panel.cols);
        let full = DotGrid::fit(700.0, 560.0, 72);
        assert!((20..=50).contains(&full.rows) && full.cols < 72, "{full:?}: bigger cells, not a dense wall");
    }

    #[test]
    fn dots_light_up_to_the_level_with_the_cap_above() {
        let grid = DotGrid::fit(300.0, 60.0, 32);
        assert_eq!(grid.lit(0.0), 0);
        assert_eq!(grid.lit(1.0), grid.rows);
        assert_eq!(grid.lit(2.0), grid.rows, "clamped");
        assert_eq!(grid.lit(0.5), grid.rows / 2);
        assert_eq!(grid.peak_row(0.0), None, "no cap at rest");
        assert_eq!(grid.peak_row(1.0), Some(grid.rows - 1));
        assert_eq!(grid.peak_row(0.011), Some(0), "a faint peak still shows");
        // A peak at the level caps the top lit cell; one held higher sits above them.
        assert_eq!(grid.peak_row(0.55), Some(grid.lit(0.55) - 1));
        assert!(grid.peak_row(0.8).unwrap() >= grid.lit(0.5));
    }

    #[test]
    fn the_ring_mirrors_with_the_bass_on_top() {
        for (w, h) in [(700.0, 560.0), (300.0, 60.0)] {
            let ring = Ring::fit(w, h, 72);
            assert_eq!(ring.count % 2, 0);
            assert!(ring.inner > 0.0 && ring.reach > 0.0 && ring.bar_width() > 0.0);
            let n = ring.count;
            for i in 0..n {
                // Mirror images show the same band, and every band is one of the half.
                assert_eq!(ring.band(i), ring.band(n - 1 - i));
                assert!(ring.band(i) < n / 2);
                let (x, y) = ring.direction(i);
                assert!(((x * x + y * y) - 1.0).abs() < 1e-4);
                assert!((ring.direction(n - 1 - i).0 + x).abs() < 1e-4, "mirrored left and right");
                // The longest bar still fits in the box.
                let tip = (ring.centre.x + x * (ring.inner + ring.reach), ring.centre.y + y * (ring.inner + ring.reach));
                assert!(tip.0 >= 0.0 && tip.0 <= w && tip.1 >= 0.0 && tip.1 <= h + 1e-3, "{w}x{h} bar {i} at {tip:?}");
            }
            // The bass sits at the top.
            let top = (0..n).min_by(|a, b| ring.direction(*a).1.total_cmp(&ring.direction(*b).1)).unwrap();
            assert_eq!(ring.band(top), 0);
        }
        assert!(!Ring::fit(700.0, 560.0, 72).half && Ring::fit(300.0, 60.0, 32).half, "a half ring in the wide panel strip");
        assert!(Ring::fit(700.0, 560.0, 72).count <= 72);
    }
}
