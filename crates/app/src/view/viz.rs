//! The visualisers where shaders don't draw (the software renderer): plain
//! bars for every style, and a plain line for the oscilloscope, made of
//! boxes. What they look like everywhere else is in `gfx/viz.rs`.
use crate::gfx::viz::{Kind, Place, Show};
use crate::ui::theme;
use iced::advanced::renderer::{self, Renderer as _};
use iced::{Color, Rectangle};

/// How wide a bar and the gap beside it are, and a step of the line.
const BAR: f32 = 10.0;
const STEP: f32 = 3.0;

/// How many bars or steps fit in `width`.
fn count(width: f32, each: f32) -> usize {
    ((width / each).round() as usize).clamp(8, 256)
}

/// Bar `i`'s box in a box `w` by `h`, for a height of 0..1.
fn bar(i: usize, n: usize, level: f32, w: f32, h: f32) -> Rectangle {
    let slot = w / n as f32;
    let tall = (level.clamp(0.0, 1.0) * h).max(2.0).min(h);
    Rectangle { x: i as f32 * slot + slot * 0.15, y: h - tall, width: (slot * 0.7).max(1.0), height: tall }
}

/// Step `i` of the wave's line, from this point's height to the next one's (-1..1).
fn step(i: usize, n: usize, from: f32, to: f32, w: f32, h: f32) -> Rectangle {
    let y = |v: f32| h / 2.0 - v.clamp(-1.0, 1.0) * (h / 2.0 - 2.0);
    let (top, bottom) = (y(from).min(y(to)), y(from).max(y(to)));
    Rectangle { x: i as f32 * w / n as f32, y: top - 1.0, width: w / n as f32 + 0.5, height: bottom - top + 2.0 }
}

/// Draws `show` in `bounds` with boxes only.
pub fn plain(renderer: &mut iced::Renderer, bounds: Rectangle, show: &Show) {
    // Over the bar it is see-through and low, as the real one is.
    let (strength, room) = match show.place {
        Place::Front { strength, .. } => (0.3 * strength.clamp(0.0, 1.0), 0.5),
        _ => (0.9, 1.0),
    };
    if strength < 0.01 || bounds.width < 4.0 || bounds.height < 4.0 {
        return;
    }
    let (w, h) = (bounds.width, bounds.height * room);
    let top = bounds.y + bounds.height - h;
    let mut fill = |r: Rectangle, at: f32| {
        let colour = Color { a: strength, ..theme::along(show.ramp, at) };
        renderer.fill_quad(renderer::Quad { bounds: Rectangle { x: bounds.x + r.x, y: top + r.y, ..r }, ..Default::default() }, colour);
    };
    if show.kind == Kind::Scope {
        let n = count(w, STEP);
        let mut last = None;
        show.plainly(n + 1, |i, v| {
            if let Some(last) = last {
                fill(step(i - 1, n, last, v, w, h), (i as f32 - 0.5) / n as f32);
            }
            last = Some(v);
        });
    } else {
        let n = count(w, BAR).min(64);
        show.plainly(n, |i, v| fill(bar(i, n, v, w, h), (i as f32 + 0.5) / n as f32));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_bars_stand_on_the_floor_inside_the_box() {
        let (w, h) = (300.0, 60.0);
        let n = count(w, BAR);
        assert_eq!(n, 30);
        for i in 0..n {
            for level in [0.0, 0.4, 1.0, 7.0] {
                let r = bar(i, n, level, w, h);
                assert!(r.x >= 0.0 && r.x + r.width <= w + 1e-3 && r.y >= 0.0 && (r.y + r.height - h).abs() < 1e-3 && r.height >= 2.0);
            }
        }
        assert!(bar(0, n, 0.5, w, h).height == 30.0);
    }

    #[test]
    fn the_plain_line_has_no_gaps() {
        let (w, h) = (300.0, 60.0);
        let n = count(w, STEP);
        let wave = |i: usize| (i as f32 * 0.4).sin();
        let mut right = 0.0;
        for i in 0..n {
            let r = step(i, n, wave(i), wave(i + 1), w, h);
            assert!(r.x <= right + 1e-3 && r.height >= 2.0 && r.y >= 0.0 && r.y + r.height <= h);
            right = r.x + r.width;
            // Each reaches the height where the next begins.
            let next = step(i + 1, n, wave(i + 1), wave(i + 2), w, h);
            assert!(r.y <= next.y + next.height && next.y <= r.y + r.height);
        }
        assert!(right >= w);
    }
}
