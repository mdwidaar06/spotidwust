//! The spectrum and the oscilloscope of the Now Playing views, drawn with the
//! canvas the way the Tauri app drew them on an HTML canvas. They redraw only
//! when a visualiser frame arrives, and frames run only while one is on screen.
use crate::app::Message;
use crate::prefs::VizStyle;
use iced::widget::canvas::{self, gradient, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::{border, mouse, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

/// Bars rising from the bottom, with peak caps; mirrored styles add a faded
/// reflection under them, and Glow a soft halo.
pub fn spectrum<'a>(levels: &'a [f32], peaks: &'a [f32], bars: usize, style: VizStyle, color: Color) -> Element<'a, Message> {
    canvas::Canvas::new(Spectrum { levels, peaks, bars: bars.max(1), style, color }).width(Length::Fill).height(Length::Fill).into()
}

/// The liquid surface drawn over the player bar: the spectrum mirrored so the
/// bass sits in the middle, see-through, fading upwards, with a bright line
/// along its top. `strength` fades it in and out with playback. It never
/// takes the pointer, so everything under it stays clickable.
pub fn front<'a>(spectrum: &'a [f32], color: Color, strength: f32, radius: f32) -> Element<'a, Message> {
    canvas::Canvas::new(Front { spectrum, color, strength, radius }).width(Length::Fill).height(Length::Fill).into()
}

struct Front<'a> {
    spectrum: &'a [f32],
    color: Color,
    strength: f32,
    radius: f32,
}

/// The spectrum at `x` (0..1), mirrored around the middle and smoothed, the
/// same shape as the visualiser behind the bar.
pub fn surface_at(spectrum: &[f32], x: f32) -> f32 {
    let n = spectrum.len();
    if n < 4 {
        return 0.0;
    }
    let band = |i: isize| spectrum[i.clamp(0, n as isize - 1) as usize];
    let m = (x * 2.0 - 1.0).abs();
    let f = m.powf(1.35) * (n as f32 * 0.81) + 2.0;
    let (i, t) = (f.floor() as isize, f.fract());
    let (a, b, c, d) = (band(i - 1), band(i), band(i + 1), band(i + 2));
    // Catmull-Rom, for a soft rounded surface.
    let v = 0.5 * ((2.0 * b) + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (-a + 3.0 * b - 3.0 * c + d) * t * t * t);
    v.clamp(0.0, 1.0)
}

impl canvas::Program<Message> for Front<'_> {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let s = self.strength.clamp(0.0, 1.0);
        if s < 0.01 {
            return vec![frame.into_geometry()];
        }
        let (w, h) = (bounds.width, bounds.height);
        // Inside the bar's rounded bottom corners: it tapers to nothing there.
        let r = self.radius;
        let span = (w - 2.0 * r).max(1.0);
        let steps = 96;
        let top = |k: usize| -> Point {
            let u = k as f32 / steps as f32;
            let taper = (u * span / r).min((1.0 - u) * span / r).clamp(0.0, 1.0);
            let taper = taper * taper * (3.0 - 2.0 * taper);
            let level = 0.06 + surface_at(self.spectrum, u) * 0.94;
            Point::new(r + u * span, h - level * h * 0.5 * s * taper)
        };
        let body = Path::new(|p| {
            p.move_to(Point::new(r, h));
            for k in 0..=steps {
                p.line_to(top(k));
            }
            p.line_to(Point::new(w - r, h));
            p.close();
        });
        // Light where it crosses the time and the seek bar, so they stay legible.
        let fill = gradient::Linear::new(Point::new(0.0, h * 0.5), Point::new(0.0, h))
            .add_stop(0.0, alpha(self.color, 0.04 * s))
            .add_stop(1.0, alpha(self.color, 0.3 * s));
        frame.fill(&body, fill);
        let line = Path::new(|p| {
            p.move_to(top(0));
            for k in 1..=steps {
                p.line_to(top(k));
            }
        });
        frame.stroke(&line, Stroke::default().with_width(1.5).with_color(alpha(self.color, 0.55 * s)).with_line_cap(LineCap::Round).with_line_join(LineJoin::Round));
        vec![frame.into_geometry()]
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
    use super::surface_at;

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
}
