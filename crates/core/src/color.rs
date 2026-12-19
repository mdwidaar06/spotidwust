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
    for &[r, g, b, a] in rgba.as_chunks::<4>().0 {
        let (r, g, b) = (r as f32, g as f32, b as f32);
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

/// How many colours the gradient behind the window uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Blend {
    /// What the cover has, filled in with near neighbours of its main colour.
    #[default]
    Auto,
    /// Shades of one colour.
    One,
    /// Two colours.
    Two,
    /// Three distinct colours.
    Three,
}

/// Up to three distinct colours from cover art, strongest first: only the
/// ones the cover really has (hues at least 40° apart). A cover with no
/// colour gives its grey; an empty or transparent one, nothing.
pub fn pick_colors(rgba: &[u8]) -> Vec<Rgb> {
    let mut buckets = [Acc::default(); 18];
    let mut grey = Acc::default();
    for &[r, g, b, a] in rgba.as_chunks::<4>().0 {
        let (r, g, b) = (r as f32, g as f32, b as f32);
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
        hsl_to_rgb(h, s.clamp(0.4, 0.9), l.clamp(0.38, 0.62))
    };
    let out: Vec<Rgb> = chosen.iter().map(|&i| shape(buckets[i])).collect();
    if !out.is_empty() || grey.w == 0.0 {
        return out;
    }
    let (h, _, l) = rgb_to_hsl(grey.r / grey.w, grey.g / grey.w, grey.b / grey.w);
    vec![hsl_to_rgb(h, 0.12, l.clamp(0.3, 0.6))]
}

/// Up to three distinct colours from cover art, strongest first, for the
/// moving gradient behind the window. Missing colours are derived from the
/// first by turning its hue a little, so the gradient always has depth.
pub fn pick_palette(rgba: &[u8]) -> Option<[Rgb; 3]> {
    let found = pick_colors(rgba);
    (!found.is_empty()).then(|| blend(&found, Blend::Auto))
}

/// The gradient's three colours from `found` (distinct colours, strongest
/// first; the first leads) as `how` asks:
/// - Auto: the colours found, the rest near neighbours of the first.
/// - One: the first in three shades.
/// - Two: the first two (a turned hue if there is only one), the first again
///   in a deeper shade.
/// - Three: three distinct hues, turned further apart when the cover has fewer.
pub fn blend(found: &[Rgb], how: Blend) -> [Rgb; 3] {
    let hsl = |c: Rgb| rgb_to_hsl(c.0 as f32, c.1 as f32, c.2 as f32);
    let first = found.first().copied().unwrap_or(Rgb::ROSE);
    let (h, s, l) = hsl(first);
    let c = |(h, s, l): (f32, f32, f32)| hsl_to_rgb(h.rem_euclid(1.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0));
    let turned = |turn: f32, dl: f32| c((h + turn, s, (l + dl).clamp(0.3, 0.65)));
    let deeper = c((h, s, (l - 0.14).max(0.2)));
    match how {
        Blend::Auto => [
            first,
            found.get(1).copied().unwrap_or_else(|| turned(0.07, -0.1)),
            found.get(2).copied().unwrap_or_else(|| turned(-0.09, 0.06)),
        ],
        Blend::One => [first, deeper, c((h, s * 0.85, (l + 0.1).min(0.72)))],
        Blend::Two => [first, found.get(1).copied().unwrap_or_else(|| turned(0.15, -0.04)), deeper],
        Blend::Three => {
            let second = found.get(1).copied().unwrap_or_else(|| turned(0.12, -0.06));
            // A third hue on the far side of the first from the second.
            let third = found.get(2).copied().unwrap_or_else(|| {
                let (h2, _, _) = hsl(second);
                let side = if (h2 - h).rem_euclid(1.0) < 0.5 { -1.0 } else { 1.0 };
                turned(side * 0.13, 0.05)
            });
            [first, second, third]
        }
    }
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

    fn hue(c: Rgb) -> f32 {
        rgb_to_hsl(c.0 as f32, c.1 as f32, c.2 as f32).0
    }

    fn hue_gap(a: Rgb, b: Rgb) -> f32 {
        let d = (hue(a) - hue(b)).rem_euclid(1.0);
        d.min(1.0 - d)
    }

    #[test]
    fn pick_colors_finds_only_what_the_cover_has() {
        assert_eq!(pick_colors(&image(200, 20, 30)).len(), 1);
        let mut px: Vec<u8> = (0..32 * 16).flat_map(|_| [200u8, 20, 30, 255]).collect();
        px.extend((0..32 * 16).flat_map(|_| [20u8, 40, 210, 255]));
        assert_eq!(pick_colors(&px).len(), 2);
        assert!(pick_colors(&[0, 0, 0, 0]).is_empty());
    }

    #[test]
    fn one_colour_is_shades_of_one_hue() {
        let p = blend(&[Rgb(200, 30, 60)], Blend::One);
        assert!(hue_gap(p[0], p[1]) < 0.01 && hue_gap(p[0], p[2]) < 0.01, "{p:?}");
        assert_ne!(p[0], p[1]);
        assert_ne!(p[1], p[2]);
    }

    #[test]
    fn two_colours_use_the_covers_second_and_no_third_hue() {
        let found = [Rgb(200, 30, 60), Rgb(30, 60, 200)];
        let p = blend(&found, Blend::Two);
        assert_eq!(p[0], found[0]);
        assert_eq!(p[1], found[1]);
        assert!(hue_gap(p[2], p[0]) < 0.01, "the third is the first, deeper: {p:?}");
        // From a one-colour cover, the second is a turned hue.
        let p = blend(&found[..1], Blend::Two);
        assert!(hue_gap(p[0], p[1]) > 0.1, "{p:?}");
    }

    #[test]
    fn three_colours_are_three_distinct_hues_even_from_one() {
        let p = blend(&[Rgb(200, 30, 60)], Blend::Three);
        assert!(hue_gap(p[0], p[1]) > 0.1 && hue_gap(p[0], p[2]) > 0.1 && hue_gap(p[1], p[2]) > 0.1, "{p:?}");
        let found = [Rgb(200, 30, 60), Rgb(30, 60, 200), Rgb(40, 190, 70)];
        assert_eq!(blend(&found, Blend::Three), found);
    }

    #[test]
    fn auto_keeps_the_old_palette() {
        let found = [Rgb(200, 30, 60)];
        let p = blend(&found, Blend::Auto);
        assert_eq!(p[0], found[0]);
        assert!(hue_gap(p[0], p[1]) < 0.1, "near neighbours: {p:?}");
        assert_eq!(blend(&[], Blend::Auto)[0], Rgb::ROSE);
    }

    #[test]
    fn hex_round_trip() {
        assert_eq!(Rgb::parse("#fa2d48"), Some(Rgb::ROSE));
        assert_eq!(Rgb::ROSE.hex(), "#fa2d48");
    }
}
