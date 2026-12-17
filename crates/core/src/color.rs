//! Picks a vivid, readable colour from cover art, for the album tint of the
//! player bar and the visualisers. Same rules as the Tauri app's `color.ts`:
//! bucket hues, weight each pixel by how colourful it is, keep the result
//! vivid but not neon and light enough to read on dark panels.

/// An sRGB colour, 0..=255 per channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const ROSE: Rgb = Rgb(0xfa, 0x2d, 0x48);

    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    pub fn parse(hex: &str) -> Option<Rgb> {
        let h = hex.trim().trim_start_matches('#');
        if h.len() != 6 {
            return None;
        }
        let v = u32::from_str_radix(h, 16).ok()?;
        Some(Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }
}

fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let (r, g, b) = (r / 255.0, g / 255.0, b / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if (max - min).abs() < f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> Rgb {
    let f = |n: f32| {
        let k = (n + h * 12.0) % 12.0;
        let a = s * l.min(1.0 - l);
        let v = 255.0 * (l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0));
        v.round().clamp(0.0, 255.0) as u8
    };
    Rgb(f(0.0), f(8.0), f(4.0))
}

#[derive(Default, Clone, Copy)]
struct Acc {
    w: f32,
    r: f32,
    g: f32,
    b: f32,
}

/// RGBA pixels in, a colour out (None for an empty or fully transparent image).
pub fn pick_color(rgba: &[u8]) -> Option<Rgb> {
    let mut buckets = [Acc::default(); 18];
    let mut grey = Acc::default();
    for px in rgba.chunks_exact(4) {
        let (r, g, b, a) = (px[0] as f32, px[1] as f32, px[2] as f32, px[3]);
        if a < 128 {
            continue;
        }
        let (h, s, l) = rgb_to_hsl(r, g, b);
        if !(0.08..=0.94).contains(&l) {
            continue;
        }
        if s < 0.18 {
            grey = Acc { w: grey.w + 1.0, r: grey.r + r, g: grey.g + g, b: grey.b + b };
            continue;
        }
        let key = ((h * 18.0).round() as usize) % 18;
        let w = s * (1.0 - (l - 0.5).abs());
        let c = &mut buckets[key];
        *c = Acc { w: c.w + w, r: c.r + r * w, g: c.g + g * w, b: c.b + b * w };
    }
    let best = buckets.iter().copied().fold(Acc::default(), |best, v| if v.w > best.w { v } else { best });
    if best.w < 0.6 {
        if grey.w == 0.0 {
            return None;
        }
        return Some(Rgb(
            (grey.r / grey.w).round() as u8,
            (grey.g / grey.w).round() as u8,
            (grey.b / grey.w).round() as u8,
        ));
    }
    let (h, s, l) = rgb_to_hsl(best.r / best.w, best.g / best.w, best.b / best.w);
    Some(hsl_to_rgb(h, s.clamp(0.45, 0.85), l.clamp(0.45, 0.62)))
}

/// Up to three distinct colours from cover art, strongest first, for the
/// moving gradient behind the window. Missing colours are derived from the
/// first by turning its hue a little, so the gradient always has depth.
pub fn pick_palette(rgba: &[u8]) -> Option<[Rgb; 3]> {
    let mut buckets = [Acc::default(); 18];
    let mut grey = Acc::default();
    for px in rgba.chunks_exact(4) {
        let (r, g, b, a) = (px[0] as f32, px[1] as f32, px[2] as f32, px[3]);
        if a < 128 {
            continue;
        }
        let (h, s, l) = rgb_to_hsl(r, g, b);
        if !(0.06..=0.96).contains(&l) {
            continue;
        }
        if s < 0.15 {
            grey = Acc { w: grey.w + 1.0, r: grey.r + r, g: grey.g + g, b: grey.b + b };
            continue;
        }
        let key = ((h * 18.0).round() as usize) % 18;
        let w = s * (1.0 - (l - 0.5).abs());
        let c = &mut buckets[key];
        *c = Acc { w: c.w + w, r: c.r + r * w, g: c.g + g * w, b: c.b + b * w };
    }
    let mut order: Vec<usize> = (0..18).filter(|&i| buckets[i].w >= 0.4).collect();
    order.sort_by(|a, b| buckets[*b].w.total_cmp(&buckets[*a].w));
    // Keep hues at least two buckets (40°) apart so the colours differ.
    let mut chosen: Vec<usize> = Vec::new();
    for i in order {
        let far = chosen.iter().all(|&j| {
            let d = (i as i32 - j as i32).rem_euclid(18);
            d.min(18 - d) >= 2
        });
        if far {
            chosen.push(i);
        }
        if chosen.len() == 3 {
            break;
        }
    }
    let shape = |a: Acc| {
        let (h, s, l) = rgb_to_hsl(a.r / a.w, a.g / a.w, a.b / a.w);
        (h, s.clamp(0.4, 0.9), l.clamp(0.38, 0.62))
    };
    let mut out: Vec<(f32, f32, f32)> = chosen.iter().map(|&i| shape(buckets[i])).collect();
    if out.is_empty() {
        if grey.w == 0.0 {
            return None;
        }
        let (h, _, l) = rgb_to_hsl(grey.r / grey.w, grey.g / grey.w, grey.b / grey.w);
        out.push((h, 0.12, l.clamp(0.3, 0.6)));
    }
    let (h0, s0, l0) = out[0];
    while out.len() < 3 {
        let turn = if out.len() == 1 { 0.07 } else { -0.09 };
        out.push(((h0 + turn).rem_euclid(1.0), s0, (l0 + if out.len() == 1 { -0.1 } else { 0.06 }).clamp(0.3, 0.65)));
    }
    let c = |(h, s, l): (f32, f32, f32)| hsl_to_rgb(h, s, l);
    Some([c(out[0]), c(out[1]), c(out[2])])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(r: u8, g: u8, b: u8) -> Vec<u8> {
        (0..32 * 32).flat_map(|_| [r, g, b, 255]).collect()
    }

    #[test]
    fn picks_a_red_from_a_red_cover() {
        let c = pick_color(&image(200, 20, 30)).unwrap();
        assert!(c.0 > 150 && c.1 < 80 && c.2 < 90, "{c:?}");
    }

    #[test]
    fn grey_cover_gives_grey() {
        let c = pick_color(&image(120, 120, 120)).unwrap();
        assert_eq!(c, Rgb(120, 120, 120));
    }

    #[test]
    fn transparent_gives_none() {
        assert_eq!(pick_color(&[0, 0, 0, 0]), None);
    }

    #[test]
    fn palette_finds_two_colours() {
        let mut px: Vec<u8> = (0..32 * 16).flat_map(|_| [200u8, 20, 30, 255]).collect();
        px.extend((0..32 * 16).flat_map(|_| [20u8, 40, 210, 255]));
        let p = pick_palette(&px).unwrap();
        let reds = p.iter().filter(|c| c.0 > 150 && c.2 < 100).count();
        let blues = p.iter().filter(|c| c.2 > 150 && c.0 < 100).count();
        assert!(reds >= 1 && blues >= 1, "{p:?}");
    }

    #[test]
    fn palette_from_one_colour_still_has_three() {
        let p = pick_palette(&image(200, 20, 30)).unwrap();
        assert_ne!(p[0], p[1]);
        assert_ne!(p[1], p[2]);
    }

    #[test]
    fn hex_round_trip() {
        assert_eq!(Rgb::parse("#fa2d48"), Some(Rgb::ROSE));
        assert_eq!(Rgb::ROSE.hex(), "#fa2d48");
    }
}
