//! What a preset draws, as triangles in the picture's own space: -1 to 1 each
//! way, with 1 at the right and at the top.
use std::f32::consts::{FRAC_PI_4, PI, TAU};

/// The grid the last picture is bent over.
pub const COLUMNS: usize = 48;
pub const ROWS: usize = 36;

pub type Color = [f32; 4];
pub type Point = ([f32; 2], Color);

/// The picture's size in pixels, and what follows from it.
#[derive(Debug, Default)]
pub struct Stage {
    pub size: [f32; 2],
    /// Each side's share of the longer one.
    pub aspect: [f32; 2],
    /// The corners of the grid: x, y, how far from the middle and at what angle.
    pub corners: Vec<[f32; 4]>,
}

impl Stage {
    pub fn resize(&mut self, size: [u32; 2]) {
        let size = size.map(|side| side.max(1) as f32);
        if self.size == size {
            return;
        }
        self.size = size;
        self.aspect = size.map(|side| side / size[0].max(size[1]));
        self.corners = (0..(COLUMNS + 1) * (ROWS + 1))
            .map(|i| {
                let (x, y) = ((i % (COLUMNS + 1)) as f32 / COLUMNS as f32 * 2.0 - 1.0, (i / (COLUMNS + 1)) as f32 / ROWS as f32 * 2.0 - 1.0);
                let (wide, tall) = (x * self.aspect[0], y * self.aspect[1]);
                [x, y, wide.hypot(tall), if x == 0.0 && y == 0.0 { 0.0 } else { tall.atan2(wide) }]
            })
            .collect();
    }
}

/// A corner of a triangle, ready for the graphics card: x, y; u, v; red, green,
/// blue, alpha; `edge` and `glow`; and what x, y, u, v were a frame ago.
///
/// `edge` is half the width of a line or dot in pixels, and then `u, v` say how
/// far the corner is from its middle, so its edge can be drawn soft. 0 is a
/// plain surface, and `PRINTED` one filled with the last picture from `u, v`.
/// With `glow` 1 it adds light, with 0 it covers.
pub type Vertex = [f32; 14];
pub const PRINTED: f32 = -1.0;

/// Triangles, in the order they are drawn.
#[derive(Debug, Clone, Default)]
pub struct Drawing {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// How much of the picture is covered with copies of the last one, roughly.
    pub copied: f32,
}

/// More than any real preset draws; the rest of a frame is left out.
const MOST: usize = 200_000;

impl Drawing {
    fn corner(&mut self, at: [f32; 2], uv: [f32; 2], [r, g, b, a]: Color, edge: f32, glow: f32) -> u32 {
        // Numbers no screen could show would trip up some drivers.
        let [x, y, u, v] = [at[0], at[1], uv[0], uv[1]].map(|v| if v.is_finite() { v.clamp(-1000.0, 1000.0) } else { 0.0 });
        self.vertices.push([x, y, u, v, r, g, b, a, edge, glow, x, y, u, v]);
        self.vertices.len() as u32 - 1
    }

    fn full(&self) -> bool {
        self.vertices.len() > MOST
    }

    /// Notes where everything was a frame ago, if the same things were drawn then.
    pub fn follow(&mut self, last: &Drawing) {
        if self.vertices.len() == last.vertices.len() {
            for (now, before) in self.vertices.iter_mut().zip(&last.vertices) {
                now[10..].copy_from_slice(&before[..4]);
            }
        }
    }

    /// The whole of the last picture, as it was.
    pub fn print() -> Self {
        let mut drawing = Self::default();
        for [u, v] in [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]] {
            drawing.corner([u * 2.0 - 1.0, 1.0 - v * 2.0], [u, v], [1.0; 4], PRINTED, 0.0);
        }
        drawing.indices.extend([0, 1, 2, 0, 2, 3]);
        drawing
    }

    /// Two triangles between four corners, given round.
    pub fn quad(&mut self, corners: [[f32; 2]; 4], color: Color) {
        let [a, b, c, d] = corners.map(|at| self.corner(at, [0.0; 2], color, 0.0, 0.0));
        self.indices.extend([a, b, c, a, c, d]);
    }

    /// A line through points, `half` pixels to either side, with soft edges.
    /// Neighbouring pieces share their corners, so see-through lines have no
    /// darker joints.
    pub fn line(&mut self, stage: &Stage, points: &[Point], half: f32, glow: f32, closed: bool) {
        let n = points.len();
        if n < 2 || self.full() {
            return;
        }
        let [wide, tall] = stage.size.map(|side| side / 2.0);
        let reach = half + 0.5;
        // The direction from one point to another, in pixels.
        let way = |from: usize, to: usize| {
            let ([ax, ay], [bx, by]) = (points[from].0, points[to].0);
            let (x, y) = ((bx - ax) * wide, (by - ay) * tall);
            let length = x.hypot(y);
            (length > 0.001).then_some([x / length, y / length])
        };
        let first = self.vertices.len() as u32;
        for (i, (at, color)) in points.iter().enumerate() {
            let before = if i > 0 || closed { way((i + n - 1) % n, i) } else { None };
            let after = if i + 1 < n || closed { way(i, (i + 1) % n) } else { None };
            let [ax, ay] = after.or(before).unwrap_or([1.0, 0.0]);
            let [bx, by] = before.unwrap_or([ax, ay]);
            let (x, y) = (ax + bx, ay + by);
            let turn = x.hypot(y);
            // Outwards at the joint, longer where the line bends, but not endlessly.
            let [out_x, out_y] = if turn > 0.3 { [-y, x].map(|v| v / turn * (2.0 / turn).min(2.0) * reach) } else { [-ay * reach, ax * reach] };
            for side in [1.0, -1.0] {
                self.corner([at[0] + side * out_x / wide, at[1] + side * out_y / tall], [side * reach, 0.0], *color, half, glow);
            }
        }
        for i in 0..if closed { n } else { n - 1 } {
            let (a, b) = (first + 2 * i as u32, first + 2 * ((i + 1) % n) as u32);
            self.indices.extend([a, a + 1, b, b, a + 1, b + 1]);
        }
    }

    pub fn dots(&mut self, stage: &Stage, points: &[Point], half: f32, glow: f32) {
        let reach = half + 0.5;
        for (at, color) in points {
            let [a, b, c, d] = [[-reach, -reach], [reach, -reach], [reach, reach], [-reach, reach]].map(|away| {
                self.corner([at[0] + away[0] * 2.0 / stage.size[0], at[1] + away[1] * 2.0 / stage.size[1]], away, *color, half, glow)
            });
            self.indices.extend([a, b, c, a, c, d]);
        }
    }

    /// A shape with equal sides that shades from its middle to its rim, or
    /// shows the last picture. Its outermost pixel fades out, for a soft edge.
    pub fn shape(&mut self, stage: &Stage, shape: &Shape) {
        if self.full() {
            return;
        }
        let edge = if shape.printed.is_some() { PRINTED } else { 0.0 };
        if shape.printed.is_some() && shape.middle[3].max(shape.rim[3]) > 0.3 {
            self.copied += PI / 4.0 * shape.radius.powi(2) * stage.aspect[1];
        }
        let middle = self.corner(shape.at, [0.5; 2], shape.middle, edge, shape.glow);
        let pixel = 1.0 / stage.size[1];
        let mut rim = Vec::with_capacity(shape.sides);
        for i in 0..shape.sides {
            let turn = i as f32 / shape.sides as f32 * TAU + FRAC_PI_4;
            let (sin, cos) = (turn + shape.angle).sin_cos();
            let place = |radius: f32| [shape.at[0] + radius * cos * stage.aspect[1], shape.at[1] - radius * sin];
            let uv = shape.printed.map_or([0.0; 2], |(angle, zoom)| {
                let (sin, cos) = (turn + angle).sin_cos();
                [0.5 + 0.5 * cos / zoom * stage.aspect[1], 0.5 + 0.5 * sin / zoom]
            });
            let [r, g, b, _] = shape.rim;
            self.corner(place(shape.radius - pixel), uv, shape.rim, edge, shape.glow);
            self.corner(place(shape.radius + pixel), uv, [r, g, b, 0.0], edge, shape.glow);
            rim.push((place(shape.radius), shape.border));
            let (a, b) = (middle + 1 + 2 * i as u32, middle + 1 + 2 * ((i + 1) % shape.sides) as u32);
            self.indices.extend([middle, a, b, a, a + 1, b, b, a + 1, b + 1]);
        }
        if shape.border[3] > 0.0 {
            self.line(stage, &rim, if shape.thick { 1.0 } else { 0.5 }, shape.glow, true);
        }
    }
}

/// One of a preset's shapes, ready to draw.
#[derive(Debug, Clone)]
pub struct Shape {
    pub at: [f32; 2],
    pub radius: f32,
    pub angle: f32,
    pub sides: usize,
    /// Filled with the last picture, turned and zoomed like this.
    pub printed: Option<(f32, f32)>,
    pub middle: Color,
    pub rim: Color,
    pub border: Color,
    pub thick: bool,
    pub glow: f32,
}

/// A point more between every two, on a curve through all of them, as MilkDrop does.
pub fn smooth(points: &[Point]) -> Vec<Point> {
    let Some(last) = points.len().checked_sub(1) else { return Vec::new() };
    let mut smooth = Vec::with_capacity(points.len() * 2);
    for i in 0..last {
        let [a, b, c, d] = [i.saturating_sub(1), i, i + 1, (i + 2).min(last)].map(|i| points[i].0);
        smooth.push(points[i]);
        smooth.push(([0, 1].map(|k| (1.15 * (b[k] + c[k]) - 0.15 * (a[k] + d[k])) / 2.0), points[i].1));
    }
    smooth.push(points[last]);
    smooth
}

/// The wave every preset has, in one of eight ways to draw it.
pub struct Wave<'a> {
    pub mode: usize,
    /// `wave_mystery`: a number that means something else in each mode.
    pub mystery: f32,
    pub at: [f32; 2],
    pub time: f32,
    pub ears: [&'a [f32]; 2],
}

impl Wave<'_> {
    /// The lines it's made of, and whether their ends meet.
    pub fn lines(&self, stage: &Stage) -> (Vec<Vec<[f32; 2]>>, bool) {
        let [x, y] = self.at.map(|v| v * 2.0 - 1.0);
        let [left, right] = self.ears.map(|ear| move |i: usize| ear.get(i).copied().unwrap_or(0.0));
        let count = self.ears[0].len();
        let half = count / 2;
        // Wide pictures squeeze what should be round.
        let round = |radius: f32, angle: f32| [radius * angle.cos() * stage.aspect[1] + x, radius * angle.sin() * stage.aspect[0] + y];
        let mystery = if self.mystery.abs() > 1.0 { (self.mystery * 0.5 + 0.5).rem_euclid(1.0) * 2.0 - 1.0 } else { self.mystery };
        let line = match self.mode {
            // A circle.
            0 => {
                let radius = |i: usize| 0.5 + 0.4 * right(i + half / 2) + mystery;
                let circle = (0..half).map(|i| {
                    // The start is taken over from the end, so they meet.
                    let mix = 0.5 - 0.5 * ((i as f32 / (half as f32 * 0.1)).min(1.0) * PI).cos();
                    round(radius(i + half) * (1.0 - mix) + radius(i) * mix, i as f32 / half as f32 * TAU + self.time * 0.2)
                });
                return (vec![circle.collect()], true);
            }
            // A spiral that goes round.
            1 => (0..half).map(|i| round(0.53 + 0.43 * right(i) + mystery, left(i + 32) * 1.57 + self.time * 2.3)).collect(),
            // One ear against the other: a cloud in the middle.
            2 | 3 => (0..count - 32).map(|i| [right(i) * stage.aspect[1] + x, left(i + 32) * stage.aspect[0] + y]).collect(),
            // Handwriting from left to right, with some momentum.
            4 => {
                let n = count.min(stage.size[0] as usize / 3).min(count - 50);
                let skip = (count - n) / 2;
                let keep = 0.45 + 0.5 * (mystery * 0.5 + 0.5);
                let mut line: Vec<[f32; 2]> = Vec::with_capacity(n);
                for i in 0..n {
                    let mut point = [-1.0 + 2.0 * i as f32 / n as f32 + x + right(i + 25 + skip) * 0.44, left(i + skip) * 0.47 + y];
                    if let [.., a, b] = line[..] {
                        point = [0, 1].map(|k| point[k] * (1.0 - keep) + keep * (b[k] * 2.0 - a[k]));
                    }
                    line.push(point);
                }
                line
            }
            // The two ears multiplied: an explosion that turns.
            5 => {
                let (sin, cos) = (self.time * 0.3).sin_cos();
                (0..count - 32)
                    .map(|i| {
                        let (a, b) = (right(i) * left(i + 32) + left(i) * right(i + 32), right(i).powi(2) - left(i + 32).powi(2));
                        [(a * cos - b * sin) * stage.aspect[1] + x, (a * sin + b * cos) * stage.aspect[0] + y]
                    })
                    .collect()
            }
            // A straight line across at any angle, or two side by side.
            _ => {
                let (sin, cos) = (1.57 * self.mystery).sin_cos();
                let along = [cos, sin];
                let start = [-sin * x, cos * x];
                let (mut from, mut to) = (-3.0f32, 3.0f32);
                for k in 0..2 {
                    if along[k].abs() > 0.001 {
                        let ends = [-1.1, 1.1].map(|end| (end - start[k]) / along[k]);
                        (from, to) = (from.max(ends[0].min(ends[1])), to.min(ends[0].max(ends[1])));
                    }
                }
                let across = |ear: &dyn Fn(usize) -> f32, apart: f32| -> Vec<[f32; 2]> {
                    let place = |i: usize| (from + (to - from) * i as f32 / half as f32, 0.25 * ear(i + half / 2) + apart);
                    (0..half).map(place).map(|(go, off)| [start[0] + cos * go - sin * off, start[1] + sin * go + cos * off]).collect()
                };
                if self.mode == 6 {
                    across(&left, 0.0)
                } else {
                    let apart = self.at[1] * self.at[1];
                    return (vec![across(&left, apart), across(&right, -apart)], false);
                }
            }
        };
        (vec![line], false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage(size: [u32; 2]) -> Stage {
        let mut stage = Stage::default();
        stage.resize(size);
        stage
    }

    const WHITE: Color = [1.0; 4];

    #[test]
    fn a_line_is_as_wide_as_asked_with_half_a_pixel_to_fade_out() {
        let mut drawing = Drawing::default();
        drawing.line(&stage([200, 100]), &[([-0.5, 0.0], WHITE), ([0.5, 0.0], WHITE)], 1.0, 0.0, false);
        let pixels: Vec<_> = drawing.vertices.iter().map(|v| [v[0] * 100.0, v[1] * 50.0]).collect();
        assert_eq!(pixels, [[-50.0, 1.5], [-50.0, -1.5], [50.0, 1.5], [50.0, -1.5]]);
        assert_eq!(drawing.indices.len(), 6);
    }

    #[test]
    fn a_closed_line_joins_its_ends_and_sharp_bends_stay_near() {
        let mut drawing = Drawing::default();
        let points = [[0.0, 0.0], [0.5, 0.0], [0.0, 0.001], [-0.5, 0.5]].map(|at| (at, WHITE));
        drawing.line(&stage([100, 100]), &points, 1.0, 0.0, true);
        assert_eq!(drawing.indices.len(), 4 * 6);
        for (i, corner) in drawing.vertices.iter().enumerate() {
            let [x, y] = points[i / 2].0;
            assert!((corner[0] - x).hypot(corner[1] - y) * 50.0 < 3.1, "{i}");
        }
    }

    #[test]
    fn shapes_are_round_on_wide_pictures_and_turn_the_way_they_should() {
        let mut drawing = Drawing::default();
        let shape = Shape { at: [0.0; 2], radius: 0.5, angle: -FRAC_PI_4, sides: 4, printed: None, middle: WHITE, rim: WHITE, border: [0.0; 4], thick: false, glow: 0.0 };
        drawing.shape(&stage([400, 200]), &shape);
        // The outer corners in pixels, with the half that fades out: right, down, left, up.
        let outer: Vec<_> = drawing.vertices.iter().skip(2).step_by(2).map(|v| [v[0] * 200.0, v[1] * 100.0]).collect();
        for (is, should) in outer.iter().zip([[50.5, 0.0], [0.0, -50.5], [-50.5, 0.0], [0.0, 50.5f32]]) {
            assert!((is[0] - should[0]).hypot(is[1] - should[1]) < 0.01, "{outer:?}");
        }
    }

    #[test]
    fn numbers_no_screen_can_show_are_cleaned() {
        let (stage, mut drawing) = (stage([100, 50]), Drawing::default());
        let odd = [f32::NAN, f32::INFINITY, -f32::INFINITY, 1e30, 0.0];
        let points: Vec<Point> = odd.iter().flat_map(|x| odd.map(|y| ([*x, y], WHITE))).collect();
        drawing.line(&stage, &points, 1.0, 0.0, true);
        drawing.dots(&stage, &points, 1.0, 1.0);
        for bad in odd {
            drawing.shape(&stage, &Shape { at: [bad, 0.0], radius: bad, angle: bad, sides: 5, printed: Some((bad, bad)), middle: WHITE, rim: WHITE, border: WHITE, thick: true, glow: 0.0 });
        }
        assert!(drawing.vertices.iter().flatten().all(|v| v.is_finite() && v.abs() <= 1000.0));
        assert!(drawing.indices.iter().all(|i| (*i as usize) < drawing.vertices.len()));
    }

    #[test]
    fn a_smoothed_line_still_goes_through_its_points() {
        let points: Vec<Point> = (0..5).map(|i| ([i as f32, (i * i) as f32], WHITE)).collect();
        let smoothed = smooth(&points);
        assert_eq!(smoothed.len(), 9);
        assert!(smoothed.iter().step_by(2).eq(&points));
        assert!((smoothed[3].0[0] - 1.5).abs() < 1e-5);
        assert!(smooth(&[]).is_empty());
    }

    #[test]
    fn every_kind_of_wave_draws_the_sound_where_it_should() {
        let stage = stage([1024, 640]);
        let sound: Vec<f32> = (0..480).map(|i| (i as f32 * 0.1).sin() * 0.2).collect();
        for mode in 0..8 {
            for mystery in [-0.4, 0.0, 0.3, 2.5] {
                let (lines, closed) = Wave { mode, mystery, at: [0.5; 2], time: 1.0, ears: [&sound, &sound] }.lines(&stage);
                assert_eq!((lines.len(), closed), (if mode == 7 { 2 } else { 1 }, mode == 0));
                assert!(lines.iter().flatten().flatten().all(|v| v.is_finite() && v.abs() < 3.0), "{mode}");
                assert!(lines.iter().all(|line| line.len() > 200 && line.iter().any(|[x, y]| x.abs() < 1.0 && y.abs() < 1.0)), "{mode}");
            }
        }
        // `wave_y` runs up.
        let (lines, _) = Wave { mode: 0, mystery: 0.0, at: [0.5, 0.9], time: 0.0, ears: [&[0.0; 480]; 2] }.lines(&stage);
        assert!((lines[0].iter().map(|at| at[1]).sum::<f32>() / lines[0].len() as f32 - 0.8).abs() < 0.01);
    }
}
