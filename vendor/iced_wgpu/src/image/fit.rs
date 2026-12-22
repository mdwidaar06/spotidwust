//! Fits small one-colour icons to the screen's pixels, as fonts do with
//! letters: straight lines start and end on whole pixels instead of being
//! smeared over two of them, and round shapes touch whole pixels at their
//! outermost points. Everything in between moves along.
use resvg::tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, PathSegment, Pixmap,
    Point, Stroke, Transform,
};
use resvg::usvg;

/// In pixels. Larger drawings look the same with and without fitting.
const LARGEST: u32 = 64;

/// The icon as `width` by `height` pixels (its colour doesn't matter, only how
/// much of each pixel it covers). `None` for anything but plain shapes.
pub fn draw(tree: &usvg::Tree, width: u32, height: u32) -> Option<Pixmap> {
    if width == 0 || height == 0 || width.max(height) > LARGEST {
        return None;
    }

    let size = tree.size();
    let scale =
        (width as f32 / size.width()).min(height as f32 / size.height());

    let mut shapes = Vec::new();
    collect(tree.root(), 1.0, scale, &mut shapes)?;

    let mut across = Grid::new(width);
    let mut down = Grid::new(height);
    for shape in &shapes {
        shape.anchor(&mut across, &mut down);
    }
    across.settle();
    down.settle();

    let mut image = Pixmap::new(width, height)?;
    for shape in &shapes {
        shape.draw(&across, &down, &mut image)?;
    }

    Some(image)
}

struct Shape {
    /// In pixels.
    path: Path,
    fill: Option<(FillRule, f32)>,
    stroke: Option<(Stroke, f32)>,
}

fn collect(
    group: &usvg::Group,
    opacity: f32,
    scale: f32,
    shapes: &mut Vec<Shape>,
) -> Option<()> {
    if group.clip_path().is_some()
        || group.mask().is_some()
        || !group.filters().is_empty()
        || (group.should_isolate() && group.children().len() > 1)
    {
        return None;
    }
    let opacity = opacity * group.opacity().get();

    for node in group.children() {
        match node {
            usvg::Node::Group(group) => {
                collect(group, opacity, scale, shapes)?;
            }
            usvg::Node::Path(path) if !path.is_visible() => {}
            usvg::Node::Path(path) => {
                let placed = path.abs_transform();
                if placed.kx != 0.0 || placed.ky != 0.0 || placed.sx != placed.sy {
                    return None;
                }
                let placed = placed.post_scale(scale, scale);
                let solid = |paint: &usvg::Paint| {
                    matches!(paint, usvg::Paint::Color(_)).then_some(())
                };

                // A plain line has no inside.
                let bounds = path.data().bounds();
                let flat = bounds.width() == 0.0 || bounds.height() == 0.0;
                let fill = match path.fill() {
                    Some(_) if flat => None,
                    Some(fill) => {
                        solid(fill.paint())?;
                        let rule = match fill.rule() {
                            usvg::FillRule::NonZero => FillRule::Winding,
                            usvg::FillRule::EvenOdd => FillRule::EvenOdd,
                        };
                        Some((rule, fill.opacity().get() * opacity))
                    }
                    None => None,
                };
                let stroke = match path.stroke() {
                    Some(stroke) => {
                        solid(stroke.paint())?;
                        if stroke.dasharray().is_some() {
                            return None;
                        }
                        let line = Stroke {
                            width: thickness(stroke.width().get() * placed.sx),
                            miter_limit: stroke.miterlimit().get(),
                            line_cap: match stroke.linecap() {
                                usvg::LineCap::Butt => LineCap::Butt,
                                usvg::LineCap::Round => LineCap::Round,
                                usvg::LineCap::Square => LineCap::Square,
                            },
                            line_join: match stroke.linejoin() {
                                usvg::LineJoin::Miter => LineJoin::Miter,
                                usvg::LineJoin::MiterClip => LineJoin::MiterClip,
                                usvg::LineJoin::Round => LineJoin::Round,
                                usvg::LineJoin::Bevel => LineJoin::Bevel,
                            },
                            dash: None,
                        };
                        Some((line, stroke.opacity().get() * opacity))
                    }
                    None => None,
                };

                shapes.push(Shape {
                    path: path.data().clone().transform(placed)?,
                    fill,
                    stroke,
                });
            }
            usvg::Node::Image(_) | usvg::Node::Text(_) => return None,
        }
    }

    Some(())
}

/// Never thinner than a pixel, and exactly whole when that's next to nothing.
fn thickness(width: f32) -> f32 {
    let width = width.max(1.0);
    let whole = width.round();
    if (width - whole).abs() <= 0.12 { whole } else { width }
}

impl Shape {
    /// Half the line's width: how far it reaches past the path.
    fn reach(&self) -> f32 {
        self.stroke.as_ref().map_or(0.0, |(line, _)| line.width / 2.0)
    }

    fn anchor(&self, across: &mut Grid, down: &mut Grid) {
        let reach = self.reach();
        let bounds = self.path.bounds();
        let (mut start, mut from) = (Point::zero(), Point::zero());

        let mut straight = |a: Point, b: Point| {
            let (dx, dy) = ((b.x - a.x).abs(), (b.y - a.y).abs());
            if dx < 0.01 && dy > 0.5 {
                across.line(a.x, reach, dy);
            } else if dy < 0.01 && dx > 0.5 {
                down.line(a.y, reach, dx);
            }
        };

        let mut rounds = Vec::new();
        for segment in self.path.segments() {
            match segment {
                PathSegment::MoveTo(p) => {
                    start = p;
                    from = p;
                }
                PathSegment::LineTo(p) => {
                    straight(from, p);
                    from = p;
                }
                PathSegment::QuadTo(a, p) => {
                    rounds.push([from, a, a, p]);
                    from = p;
                }
                PathSegment::CubicTo(a, b, p) => {
                    rounds.push([from, a, b, p]);
                    from = p;
                }
                PathSegment::Close => {
                    straight(from, start);
                    from = start;
                }
            }
        }

        // The outermost points of round shapes.
        for [a, b, c, d] in rounds {
            for (grid, p, low, high) in [
                (&mut *across, [a.x, b.x, c.x, d.x], bounds.left(), bounds.right()),
                (&mut *down, [a.y, b.y, c.y, d.y], bounds.top(), bounds.bottom()),
            ] {
                for edge in [low, high] {
                    let touches = |end: f32, next: f32| {
                        (end - edge).abs() < 0.05 && (next - edge).abs() < 0.05
                    };
                    if touches(p[0], p[1]) || touches(p[3], p[2]) {
                        grid.line(edge, reach, 0.0);
                    }
                }
            }
        }
    }

    fn draw(&self, across: &Grid, down: &Grid, image: &mut Pixmap) -> Option<()> {
        let fit = |p: Point| Point::from_xy(across.fit(p.x), down.fit(p.y));
        let mut path = PathBuilder::new();
        for segment in self.path.segments() {
            match segment {
                PathSegment::MoveTo(p) => {
                    let p = fit(p);
                    path.move_to(p.x, p.y);
                }
                PathSegment::LineTo(p) => {
                    let p = fit(p);
                    path.line_to(p.x, p.y);
                }
                PathSegment::QuadTo(a, p) => {
                    let (a, p) = (fit(a), fit(p));
                    path.quad_to(a.x, a.y, p.x, p.y);
                }
                PathSegment::CubicTo(a, b, p) => {
                    let (a, b, p) = (fit(a), fit(b), fit(p));
                    path.cubic_to(a.x, a.y, b.x, b.y, p.x, p.y);
                }
                PathSegment::Close => path.close(),
            }
        }
        let path = path.finish()?;

        let paint = |opacity: f32| {
            let mut paint = Paint::default();
            paint.set_color(resvg::tiny_skia::Color::from_rgba(
                1.0,
                1.0,
                1.0,
                opacity.clamp(0.0, 1.0),
            )?);
            Some(paint)
        };
        if let Some((rule, opacity)) = self.fill {
            image.fill_path(&path, &paint(opacity)?, rule, Transform::identity(), None);
        }
        if let Some((line, opacity)) = &self.stroke {
            image.stroke_path(&path, &paint(*opacity)?, line, Transform::identity(), None);
        }

        Some(())
    }
}

/// Where things move to in one direction.
struct Grid {
    size: f32,
    /// Middle of a line, half its width, its length.
    lines: Vec<(f32, f32, f32)>,
    /// From where to where, in order.
    anchors: Vec<(f32, f32)>,
}

impl Grid {
    fn new(size: u32) -> Self {
        Self { size: size as f32, lines: Vec::new(), anchors: Vec::new() }
    }

    fn line(&mut self, middle: f32, reach: f32, length: f32) {
        self.lines.push((middle, reach, length));
    }

    /// Moves a line's outer edge onto the nearest pixel edge. The two halves of
    /// an icon mirror each other, so what is symmetric stays so.
    fn snap(&self, middle: f32, reach: f32) -> f32 {
        let outer = |middle: f32| (middle - reach).round() + reach;
        if middle > self.size / 2.0 + 0.01 {
            self.size - outer(self.size - middle)
        } else {
            outer(middle)
        }
    }

    /// The longest lines have the first say; whatever doesn't fit between them
    /// moves with its surroundings.
    fn settle(&mut self) {
        let mut lines = std::mem::take(&mut self.lines);
        lines.sort_by(|a, b| b.2.total_cmp(&a.2));

        for (middle, reach, _) in lines {
            let to = self.snap(middle, reach);
            let fits = self.anchors.iter().all(|&(a, b)| {
                let (before, after) = (middle - a, to - b);
                before.abs() > 0.05
                    && before * after > 0.0
                    && (after - before).abs() <= 1.0
            });
            if fits {
                self.anchors.push((middle, to));
            }
        }

        self.anchors.sort_by(|a, b| a.0.total_cmp(&b.0));
    }

    fn fit(&self, v: f32) -> f32 {
        let after = self.anchors.partition_point(|(from, _)| *from < v);
        match (after.checked_sub(1).map(|i| self.anchors[i]), self.anchors.get(after)) {
            (Some(a), Some(&b)) => a.1 + (v - a.0) * (b.1 - a.1) / (b.0 - a.0),
            (Some(a), None) => a.1 + (v - a.0),
            (None, Some(&b)) => b.1 + (v - b.0),
            (None, None) => v,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icon(body: &str, size: u32) -> Pixmap {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
        );
        let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).unwrap();
        draw(&tree, size, size).unwrap()
    }

    fn row(image: &Pixmap, y: u32) -> Vec<u8> {
        (0..image.width()).map(|x| image.pixel(x, y).unwrap().alpha()).collect()
    }

    #[test]
    fn straight_lines_start_on_whole_pixels() {
        // The sizes icons have at 100, 125, 150, 175 and 200 %.
        for size in [12, 14, 15, 16, 18, 20, 21, 23, 24, 27, 28, 32] {
            let image = icon(r#"<path d="M5 3v18"/><path d="M19 3v18"/>"#, size);
            let across = row(&image, size / 2);
            let solid = across.iter().filter(|a| **a == 255).count();
            assert!(solid >= 2, "{size}: {across:?}");
            // At most one soft pixel per line, on its inner side.
            let soft = across.iter().filter(|a| **a > 0 && **a < 255).count();
            assert!(soft <= 2, "{size}: {across:?}");
            let first = across.iter().position(|a| *a > 0).unwrap();
            assert_eq!(across[first], 255, "{size}: {across:?}");
            // And the two sides match.
            let mirrored: Vec<u8> = across.iter().rev().copied().collect();
            assert_eq!(across, mirrored, "{size}");
        }
    }

    #[test]
    fn a_round_shape_touches_whole_pixels() {
        for size in [16, 20, 24] {
            let image = icon(r#"<circle cx="12" cy="12" r="9"/>"#, size);
            let middle = row(&image, size / 2);
            let first = middle.iter().position(|a| *a > 0).unwrap();
            assert!(middle[first] > 200, "{size}: {middle:?}");
        }
    }

    #[test]
    fn everything_stays_in_order() {
        for size in 8..=40 {
            let mut grid = Grid::new(size);
            let k = size as f32 / 24.0;
            for x in [3.0, 5.0, 6.5, 9.0, 12.0, 15.0, 19.0, 21.0] {
                grid.line(x * k, 0.85 * k, x);
            }
            grid.settle();
            let mut last = f32::MIN;
            for i in 0..=(size * 10) {
                let at = grid.fit(i as f32 / 10.0);
                assert!(at >= last, "{size}: {i}");
                assert!((at - i as f32 / 10.0).abs() <= 1.0, "{size}: {i}");
                last = at;
            }
        }
    }

    #[test]
    fn drawings_with_more_to_them_are_left_alone() {
        let options = usvg::Options::default();
        for svg in [
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><linearGradient id="a"><stop stop-color="#fff"/><stop offset="1"/></linearGradient><path fill="url(#a)" d="M1 1h20v20z"/></svg>"##,
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path stroke="red" stroke-dasharray="2 2" d="M1 1h20v20z"/></svg>"#,
        ] {
            let tree = usvg::Tree::from_str(svg, &options).unwrap();
            assert!(draw(&tree, 16, 16).is_none());
        }
        let plain = usvg::Tree::from_str(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M1 1h20v20z"/></svg>"#, &options).unwrap();
        assert!(draw(&plain, 16, 16).is_some());
        assert!(draw(&plain, 200, 200).is_none());
    }
}
