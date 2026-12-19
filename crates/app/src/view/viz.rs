//! The spectrum and the oscilloscope of the Now Playing views, drawn with the
//! canvas the way the Tauri app drew them on an HTML canvas. They redraw only
//! when a visualiser frame arrives, and frames run only while one is on screen.
use crate::app::Message;
use crate::prefs::{VisualiserStyle, VizStyle};
use iced::widget::canvas::{self, gradient, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::{border, mouse, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

/// Bars rising from the bottom, with peak caps; mirrored styles add a faded
/// reflection under them, and Glow a soft halo.
pub fn spectrum<'a>(levels: &'a [f32], peaks: &'a [f32], bars: usize, style: VizStyle, color: Color) -> Element<'a, Message> {
    canvas::Canvas::new(Spectrum { levels, peaks, bars: bars.max(1), style, color }).width(Length::Fill).height(Length::Fill).into()
}

/// The visualiser drawn over the player bar, in the chosen style: a liquid
/// surface (the spectrum mirrored so the bass sits in the middle, see-through,
/// fading upwards, with a bright line along its top), rounded bars, or a
/// glowing spectrum line. `strength` fades it in and out with playback. It
/// never takes the pointer, so everything under it stays clickable.
pub fn front<'a>(spectrum: &'a [f32], color: Color, strength: f32, radius: f32, style: VisualiserStyle) -> Element<'a, Message> {
    canvas::Canvas::new(Front { spectrum, color, strength, radius, style }).width(Length::Fill).height(Length::Fill).into()
}

struct Front<'a> {
    spectrum: &'a [f32],
    color: Color,
    strength: f32,
    radius: f32,
    style: VisualiserStyle,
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

/// The Bars style's layout across a span of px: one bar per ~20 px (24 to
/// 64 of them), each centred in an equal slot with a small gap. The shader
/// behind the bar lays its bars out the same way across the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarLayout {
    pub count: usize,
    pub slot: f32,
    pub width: f32,
}

impl BarLayout {
    pub fn across(span: f32) -> Self {
        let span = span.max(1.0);
        let count = ((span / 20.0).round() as usize).clamp(24, 64);
        let slot = span / count as f32;
        let gap = (slot * 0.35).clamp(2.0, 8.0);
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

impl canvas::Program<Message> for Front<'_> {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let s = self.strength.clamp(0.0, 1.0);
        if s < 0.01 {
            return vec![frame.into_geometry()];
        }
        match self.style {
            VisualiserStyle::Liquid => self.liquid(&mut frame, s),
            VisualiserStyle::Bars => self.bars(&mut frame, s),
            VisualiserStyle::Spectrum => self.analyser(&mut frame, s),
        }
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
        Point::new(r + u * span, size.height - front_height(level, size.height, s) * taper)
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
        let (body, line) = self.outline(frame.size(), s, 96, self.radius, |u| surface_at(self.spectrum, u));
        // Light where it crosses the time and the seek bar, so they stay legible.
        let fill = gradient::Linear::new(Point::new(0.0, h * 0.5), Point::new(0.0, h))
            .add_stop(0.0, alpha(self.color, 0.04 * s))
            .add_stop(1.0, alpha(self.color, 0.3 * s));
        frame.fill(&body, fill);
        frame.stroke(&line, Stroke::default().with_width(1.5).with_color(alpha(self.color, 0.55 * s)).with_line_cap(LineCap::Round).with_line_join(LineJoin::Round));
    }

    /// Rounded bars along the bottom edge, between the rounded corners, each
    /// bright at its top and fading down to the edge.
    fn bars(&self, frame: &mut Frame, s: f32) {
        let (w, h) = (frame.width(), frame.height());
        let r = self.radius;
        let layout = BarLayout::across((w - 2.0 * r).max(1.0));
        let top_color = lighten(self.color, 0.25);
        for i in 0..layout.count {
            let bh = front_height(surface_at(self.spectrum, layout.centre(i)), h, s).max(2.0);
            let (x, top) = (r + layout.left(i), h - bh);
            let bar = Path::rounded_rectangle(Point::new(x, top), Size::new(layout.width, bh), border::Radius::from(layout.width / 2.0).bottom(0.0));
            let fill = gradient::Linear::new(Point::new(0.0, top), Point::new(0.0, h))
                .add_stop(0.0, alpha(top_color, 0.42 * s))
                .add_stop(0.4, alpha(self.color, 0.24 * s))
                .add_stop(1.0, alpha(self.color, 0.08 * s));
            frame.fill(&bar, fill);
        }
    }

    /// The spectrum as a bright thin line, bass on the left, with a soft glow
    /// and a faint fill under it.
    fn analyser(&self, frame: &mut Frame, s: f32) {
        let h = frame.height();
        // The bass is loud at the left end: a gentler rise from the corner there.
        let (body, line) = self.outline(frame.size(), s, 160, self.radius * 3.0, |u| analyser_at(self.spectrum, u));
        let fill = gradient::Linear::new(Point::new(0.0, h * 0.5), Point::new(0.0, h))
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

/// The latest scope samples as a smooth line through the middle.
pub fn scope<'a>(points: &'a [f32], color: Color, glow: bool) -> Element<'a, Message> {
    canvas::Canvas::new(Scope { points, color, glow }).width(Length::Fill).height(Length::Fill).into()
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

struct Spectrum<'a> {
    levels: &'a [f32],
    peaks: &'a [f32],
    bars: usize,
    style: VizStyle,
    color: Color,
}

fn alpha(c: Color, a: f32) -> Color {
    Color { a: c.a * a, ..c }
}

/// `c` moved towards white by `t` (0..1).
fn lighten(c: Color, t: f32) -> Color {
    Color { r: c.r + (1.0 - c.r) * t, g: c.g + (1.0 - c.g) * t, b: c.b + (1.0 - c.b) * t, a: c.a }
}

impl canvas::Program<Message> for Spectrum<'_> {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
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
        vec![frame.into_geometry()]
    }
}

struct Scope<'a> {
    points: &'a [f32],
    color: Color,
    glow: bool,
}

impl canvas::Program<Message> for Scope<'_> {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let n = self.points.len();
        if n < 3 {
            return vec![frame.into_geometry()];
        }
        let line = 3.0;
        let mid = bounds.height / 2.0;
        let amp = mid - line - if self.glow { 4.0 } else { 0.0 };
        let step = bounds.width / (n - 1) as f32;
        let y = |i: usize| mid - self.points[i].clamp(-1.0, 1.0) * amp;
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
        for span in [200.0, 600.0, 1228.0, 1400.0, 3000.0] {
            let bars = BarLayout::across(span);
            assert!((24..=64).contains(&bars.count), "{span}: {} bars", bars.count);
            assert!((bars.slot * bars.count as f32 - span).abs() < 1e-2, "slots cover the span");
            assert!(bars.width > 0.0 && bars.width < bars.slot, "a gap between bars");
            // Centred in their slots: the same margin at both ends.
            let last = bars.count - 1;
            assert!((bars.left(0) - (span - bars.left(last) - bars.width)).abs() < 1e-2);
            assert!(bars.left(0) >= 0.0 && bars.left(last) + bars.width <= span + 1e-3);
            // Mirrored pairs read mirrored places of the spectrum.
            assert!((bars.centre(0) + bars.centre(last) - 1.0).abs() < 1e-6);
        }
        // A desktop-wide bar gets around 48 to 64 bars.
        assert!((48..=64).contains(&BarLayout::across(1228.0).count));
        assert_eq!(BarLayout::across(0.0).count, 24, "a zero-width span still lays out");
    }
}
