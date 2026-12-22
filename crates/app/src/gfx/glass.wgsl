// Spotidwid's backdrop and its floating surfaces.
//
// `backdrop(p)` paints what the window stands on: the dark base, a slowly
// flowing field of the cover's colours (which can swell with the bass), and
// the visualiser along the bottom. The window background draws it (`fs_main`).
//
// Floating surfaces (the player bar, menus, dialogs) are drawn over a copy of
// the frame as it is so far, so they show what really lies under them: lists,
// covers, text. `fs_down` and `fs_up` blur the copy, a few passes on ever
// smaller textures, and `fs_slab` draws the surface: a lens that bends what is
// under its rim (Glass), or an even blur with a tint and a fine grain, like
// Windows' own (Acrylic). Where the frame can't be copied, or with blur off,
// `fs_main` draws them as a plain tinted piece of the backdrop.

struct Uniforms {
    // Window size in logical px, scale factor, time in seconds.
    viewport: vec4<f32>,
    // The surface in logical px: x, y, width, height.
    rect: vec4<f32>,
    // Corner radius, mode (0 backdrop, 1 surface, 2 picture), visualiser strength, tint strength.
    params: vec4<f32>,
    // Album colour (rgb) and how strongly it colours the backdrop (a).
    album: vec4<f32>,
    // Tint colour (rgb) and how far the lens bends in px (a).
    tint: vec4<f32>,
    // Base background colour; alpha < 1 lets Mica/Acrylic show through.
    base: vec4<f32>,
    // Shadow reach in px, shadow strength, how many pixels one px of what is
    // drawn takes (fewer in a picture than the scale factor), level (0..1).
    extra: vec4<f32>,
    // Second gradient colour (rgb) and the smoothed bass for the pulse (a).
    palette_a: vec4<f32>,
    // Third gradient colour (rgb), and 1 when the bass sits on the left.
    palette_b: vec4<f32>,
    // Visualiser style, background style, surface style (0 lens, 1 acrylic),
    // and the light of the last beat (0..1).
    style: vec4<f32>,
    // The copied part of the frame, in pixels: x, y, width, height.
    region: vec4<f32>,
    // The copy's texture size in pixels, and the blur's reach per pass.
    capture: vec4<f32>,
    // 64 spectrum bands, 0..1.
    spectrum: array<vec4<f32>, 16>,
    // The gradient's four colour fields' centres this frame (xy, zw), worked
    // out once on the CPU rather than for every pixel.
    centres: array<vec4<f32>, 2>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

// The copy of the frame (or the texture a blur pass reads), and its blur.
@group(1) @binding(0) var source: texture_2d<f32>;
@group(1) @binding(1) var smooth_sampler: sampler;
@group(1) @binding(2) var blurred: texture_2d<f32>;

struct VsOut {
    @builtin(position) position: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VsOut {
    // One triangle that covers the whole viewport (the widget's bounds).
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: VsOut;
    out.position = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

fn band(i: i32) -> f32 {
    let j = clamp(i, 0, 63);
    let v = u.spectrum[j / 4];
    let k = j % 4;
    if k == 0 { return v.x; }
    if k == 1 { return v.y; }
    if k == 2 { return v.z; }
    return v.w;
}

// The bands at fractional band f, through a Catmull-Rom curve for a soft,
// rounded line.
fn smooth_band(f: f32) -> f32 {
    let i = i32(floor(f));
    let t = fract(f);
    let a = band(i - 1);
    let b = band(i);
    let c = band(i + 1);
    let d = band(i + 2);
    let v = 0.5 * ((2.0 * b) + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (-a + 3.0 * b - 3.0 * c + d) * t * t * t);
    return clamp(v, 0.0, 1.0);
}

// Smoothly interpolated spectrum at x in 0..1, mirrored so bass sits in the
// middle of the window and the shape is symmetric, like a liquid surface.
fn spectrum_at(x: f32) -> f32 {
    let m = abs(x * 2.0 - 1.0);
    return smooth_band(pow(m, 1.35) * 52.0 + 2.0);
}

// The same bands from the bass on the left to the treble on the right, like a
// classic analyser (the Spectrum style).
fn analyser_at(x: f32) -> f32 {
    return smooth_band(clamp(x, 0.0, 1.0) * 52.0 + 2.0);
}

// The spectrum at x as Settings place the bass: on the left, or in the middle.
fn bands_at(x: f32) -> f32 {
    if u.palette_b.w > 0.5 {
        return analyser_at(x);
    }
    return spectrum_at(x);
}

fn blob(p: vec2<f32>, c: vec2<f32>, r: f32) -> f32 {
    let d = length(p - c) / r;
    return exp(-d * d);
}

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

// --- The background ------------------------------------------------------------

// Flow: four soft colour fields that circle each other, with a gentle warp,
// blended by weight so the colours run into one another. Returns the colour
// and its coverage, as the other styles do.
fn flow(p: vec2<f32>, size: vec2<f32>, t: f32) -> vec4<f32> {
    let q = p / max(size.x, size.y);
    let r = q + vec2<f32>(sin(q.y * 3.1 + t * 0.21), cos(q.x * 2.7 - t * 0.17)) * 0.07;
    // On a kick the fields swell a little.
    let swell = 1.0 + u.palette_a.w * 0.24;
    // The centres circle the middle on slow, different orbits (see `centres()`).
    let w1 = blob(r, u.centres[0].xy, 0.44 * swell);
    let w2 = blob(r, u.centres[0].zw, 0.40 * swell);
    let w3 = blob(r, u.centres[1].xy, 0.38 * swell);
    let w4 = blob(r, u.centres[1].zw, 0.30 * swell) * 0.7;
    let a = u.album.rgb;
    let b = u.palette_a.rgb;
    let c = u.palette_b.rgb;
    let colour = (a * w1 + b * w2 + c * w3 + mix(a, c, 0.5) * w4) / max(w1 + w2 + w3 + w4, 1e-4);
    return vec4<f32>(colour, clamp(w1 + w2 + w3 + w4, 0.0, 1.0));
}

// Aurora: curtains of light that hang from the top and wave sideways.
fn aurora(q: vec2<f32>, t: f32) -> vec4<f32> {
    let bass = u.palette_a.w;
    var colour = vec3<f32>(0.0);
    var total = 0.0;
    for (var i = 0; i < 3; i = i + 1) {
        let k = f32(i);
        let sway = sin(q.x * (3.0 + k) + t * (0.13 + k * 0.05) + k * 2.1) * 0.11 + sin(q.x * 7.3 - t * 0.19 + k) * 0.035;
        let y = 0.16 + k * 0.2 + sway;
        // Sharp along its top edge, fading a long way down.
        let d = q.y - y;
        let reach = 0.34 + bass * 0.12;
        let fold = 0.72 + 0.28 * sin(q.x * 21.0 + sway * 40.0 + t * 0.3 + k * 1.7);
        let w = smoothstep(-0.1, 0.03, d) * exp(-max(d, 0.0) / reach * 2.4) * fold;
        var tone = u.album.rgb;
        if i == 1 { tone = u.palette_a.rgb; }
        if i == 2 { tone = u.palette_b.rgb; }
        colour += tone * w;
        total += w;
    }
    return vec4<f32>(colour / max(total, 1e-4), clamp(total * 0.95, 0.0, 1.0));
}

// Spotlight: one wide glow that rises from under the player and beats.
fn spotlight(q: vec2<f32>, size: vec2<f32>, t: f32) -> vec4<f32> {
    let bass = u.palette_a.w;
    let aspect = size.x / max(size.y, 1.0);
    let at = vec2<f32>((q.x - 0.5 - sin(t * 0.11) * 0.08) * aspect * 0.62, q.y - 1.08);
    let r = length(at);
    let within = r / (0.62 + bass * 0.12);
    let off = (r - 0.62 - bass * 0.1) / 0.3;
    let core = exp(-within * within);
    let ring = exp(-off * off) * 0.6;
    let colour = (u.album.rgb * core + mix(u.palette_a.rgb, u.palette_b.rgb, q.x) * ring) / max(core + ring, 1e-4);
    return vec4<f32>(colour, clamp(core + ring, 0.0, 1.0));
}

// The window's background at p, without the visualiser or the dithering.
fn ground(p: vec2<f32>) -> vec3<f32> {
    let size = u.viewport.xy;
    let t = u.viewport.w;
    let q = p / max(size, vec2<f32>(1.0));
    var col = u.base.rgb;
    if u.album.a > 0.001 {
        var g: vec4<f32>;
        if u.style.y > 2.5 {
            g = vec4<f32>(u.album.rgb, 0.34);
        } else if u.style.y > 1.5 {
            g = spotlight(q, size, t);
        } else if u.style.y > 0.5 {
            g = aurora(q, t);
        } else {
            g = flow(p, size, t);
        }
        let bass = u.palette_a.w;
        // Kept deep so text on the panels stays readable; brighter on a kick.
        col = mix(col, g.rgb * (0.52 + 0.24 * bass), g.a * u.album.a);
        // A soft glow that breathes with the bass.
        col += g.rgb * g.a * bass * 0.07 * u.album.a;
    }
    // A soft vignette keeps the edges calm.
    let v = q - 0.5;
    return col * (1.0 - dot(v, v) * 0.35);
}

// A touch of noise so the soft gradient never bands.
fn dither(p: vec2<f32>) -> vec3<f32> {
    return vec3<f32>((hash(p) - 0.5) / 255.0);
}

// --- The visualiser --------------------------------------------------------------

// Where the visualiser stands: its left edge, width, bottom, and how high it
// reaches at full level. In the window it runs along the bottom edge; in a
// floating player bar it stays inside the bar.
struct Stage {
    left: f32,
    width: f32,
    bottom: f32,
    reach: f32,
};

fn visualiser(below: vec3<f32>, p: vec2<f32>, s: Stage) -> vec3<f32> {
    let strength = u.params.z;
    let lift = s.reach * (0.08 + u.extra.w * 0.22);
    // Nothing reaches this high: skip the rest of the window.
    if strength < 0.001 || p.y < s.bottom - (lift + s.reach) * strength - 64.0 {
        return below;
    }
    let style = i32(u.style.x + 0.5);
    if style == 0 { return viz_liquid(below, p, s, lift, strength); }
    if style == 2 { return viz_line(below, p, s, lift, strength); }
    if style == 5 { return viz_ribbon(below, p, s, strength); }
    return viz_bars(below, p, s, lift, strength, style);
}

fn viz_liquid(below: vec3<f32>, p: vec2<f32>, s: Stage, lift: f32, strength: f32) -> vec3<f32> {
    let h = (lift + bands_at((p.x - s.left) / s.width) * s.reach) * strength;
    let surface = s.bottom - h;
    let soft = s.reach * 0.08;
    let edge = smoothstep(surface - soft, surface + soft, p.y);
    let depth = clamp((p.y - surface) / max(h, 1.0), 0.0, 1.0);
    let liquid = mix(u.album.rgb * 1.15, u.album.rgb * 0.35, depth);
    var col = mix(below, liquid, edge * 0.62 * strength);
    // A glow above the surface.
    let glow = exp(-max(surface - p.y, 0.0) / (s.reach * 0.3)) * (1.0 - edge);
    col += u.album.rgb * glow * 0.22 * strength;
    return col;
}

// Bars across the stage, laid out like `viz::BarLayout`: 1 rounded, with a
// soft glow above each; 3 flat, square and even; 4 blocks, stacked like the
// lights of a meter.
fn viz_bars(below: vec3<f32>, p: vec2<f32>, s: Stage, lift: f32, strength: f32, style: i32) -> vec3<f32> {
    let n = clamp(round(s.width / 20.0), 24.0, 64.0);
    let slot = s.width / n;
    let gap = select(clamp(slot * 0.35, 2.0, 8.0), clamp(slot * 0.14, 1.5, 4.0), style > 2);
    let half_w = max(slot - gap, 1.0) * 0.5;
    let x = p.x - s.left;
    let i = clamp(floor(x / slot), 0.0, n - 1.0);
    let px = u.extra.z;

    if style > 2 {
        let h = (lift + bands_at((i + 0.5) / n) * s.reach) * strength;
        let across = clamp((half_w - abs(x - (i + 0.5) * slot)) * px + 0.5, 0.0, 1.0);
        let up = s.bottom - p.y;
        if style == 3 {
            let cover = across * clamp((h - up) * px + 0.5, 0.0, 1.0);
            let tone = u.album.rgb * mix(0.55, 1.15, clamp(up / s.reach, 0.0, 1.0));
            return mix(below, tone, cover * 0.72 * strength);
        }
        // Blocks light up whole, lighter towards the top. The unlit ones go
        // as high as a bar can.
        let block = max(s.reach / 14.0, 4.0);
        let row = floor(up / block);
        let within = clamp((block * 0.5 - 0.9 - abs(up - (row + 0.5) * block)) * px + 0.5, 0.0, 1.0);
        let lit = step(row * block + block * 0.5, h);
        let unlit = 0.09 * step((row + 1.0) * block, s.reach * 1.3 * strength);
        let tone = mix(u.album.rgb * 0.6, mix(u.album.rgb, vec3<f32>(1.0), 0.35), clamp(up / s.reach, 0.0, 1.0));
        return mix(below, tone, across * within * (unlit + 0.68 * lit) * strength);
    }

    var cover = 0.0;
    var depth = 0.0;
    var glow = 0.0;
    // This bar, and the glow of its neighbours.
    for (var k = -1; k <= 1; k = k + 1) {
        let j = i + f32(k);
        if j < 0.0 || j > n - 1.0 {
            continue;
        }
        let h = (lift + bands_at((j + 0.5) / n) * s.reach) * strength;
        let top = s.bottom - h;
        // A pill that runs on past the bottom.
        let half_h = (h + half_w * 2.0) * 0.5;
        let sd = sd_round_rect(vec2<f32>(x - (j + 0.5) * slot, p.y - top - half_h), vec2<f32>(half_w, half_h), half_w);
        if k == 0 {
            cover = clamp(0.5 - sd * px, 0.0, 1.0);
            depth = clamp((p.y - top) / max(h, 1.0), 0.0, 1.0);
        }
        // The glow rises from the top, not into the gaps beside the bars.
        let above = 1.0 - smoothstep(top - 2.0, top + half_w, p.y);
        glow = max(glow, exp(-max(sd, 0.0) / 14.0) * above);
    }
    let bar = mix(u.album.rgb * 1.25, u.album.rgb * 0.35, sqrt(depth));
    var col = mix(below, bar, cover * 0.66 * strength);
    col += u.album.rgb * glow * (1.0 - cover) * 0.22 * strength;
    return col;
}

// How far p is from the line `y = at(x)`, measured across the line so it
// keeps its width where it climbs. `rise` is the line's height per level.
fn line_distance(p: vec2<f32>, y: f32, x: f32, s: Stage, rise: f32) -> f32 {
    let dx = 1.5;
    let slope = (bands_at(x - dx / s.width) - bands_at(x + dx / s.width)) * rise / (2.0 * dx);
    return (p.y - y) / sqrt(1.0 + slope * slope);
}

// A bright thin line with a soft glow and a faint fill under it.
fn viz_line(below: vec3<f32>, p: vec2<f32>, s: Stage, lift: f32, strength: f32) -> vec3<f32> {
    let x = (p.x - s.left) / s.width;
    let y = s.bottom - (lift + bands_at(x) * s.reach) * strength;
    let d = line_distance(p, y, x, s, s.reach * strength);
    let px = u.extra.z;
    let line = clamp((0.8 - abs(d)) * px + 0.5, 0.0, 1.0);
    let glow = exp(-abs(d) / 5.0) * 0.32 + exp(-abs(d) / 26.0) * 0.14;
    // The fill: under the line, fading towards the bottom.
    let under = clamp(d * px + 0.5, 0.0, 1.0);
    let depth = clamp((p.y - y) / max(s.bottom - y, 1.0), 0.0, 1.0);
    var col = mix(below, u.album.rgb * 0.9, under * (0.3 - 0.24 * depth) * strength);
    col += u.album.rgb * glow * strength;
    return mix(col, mix(u.album.rgb, vec3<f32>(1.0), 0.45), line * 0.9 * strength);
}

// A ribbon round the middle of the stage that swells to both sides, two of
// the cover's colours running through it.
fn viz_ribbon(below: vec3<f32>, p: vec2<f32>, s: Stage, strength: f32) -> vec3<f32> {
    let x = (p.x - s.left) / s.width;
    let middle = s.bottom - s.reach * 0.5;
    let half_h = (s.reach * 0.015 + bands_at(x) * s.reach * 0.5) * strength;
    // Thins out towards the ends.
    let ends = smoothstep(0.0, 0.06, x) * smoothstep(0.0, 0.06, 1.0 - x);
    let d = abs(p.y - middle) - half_h * ends;
    let px = u.extra.z;
    let inside = clamp(0.5 - d * px, 0.0, 1.0);
    let tone = mix(u.album.rgb, u.palette_a.rgb, x);
    var col = mix(below, tone * 1.05, inside * 0.55 * strength);
    let line = clamp((0.7 - abs(d)) * px + 0.5, 0.0, 1.0);
    col = mix(col, mix(tone, vec3<f32>(1.0), 0.4), line * 0.75 * strength * ends);
    col += tone * exp(-max(d, 0.0) / (s.reach * 0.14)) * (1.0 - inside) * 0.2 * strength * ends;
    return col;
}

// The visualiser's place in the window, and in the surface at `u.rect`.
fn window_stage() -> Stage {
    return Stage(0.0, max(u.viewport.x, 1.0), u.viewport.y, 150.0);
}

fn surface_stage() -> Stage {
    return Stage(u.rect.x, max(u.rect.z, 1.0), u.rect.y + u.rect.w, u.rect.w * 0.8);
}

// --- Shapes ------------------------------------------------------------------------

// Signed distance to a rounded rectangle centred at the origin.
fn sd_round_rect(p: vec2<f32>, half_size: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half_size + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// The way out of the rounded rectangle at p (a unit vector).
fn outward(p: vec2<f32>, half_size: vec2<f32>, r: f32) -> vec2<f32> {
    let e = 0.5;
    let g = vec2<f32>(
        sd_round_rect(p + vec2<f32>(e, 0.0), half_size, r) - sd_round_rect(p - vec2<f32>(e, 0.0), half_size, r),
        sd_round_rect(p + vec2<f32>(0.0, e), half_size, r) - sd_round_rect(p - vec2<f32>(0.0, e), half_size, r),
    );
    return g / max(length(g), 1e-4);
}

// How dark the surface's shadow is at `local`, outside it.
fn shadow(local: vec2<f32>, half_size: vec2<f32>, r: f32) -> f32 {
    let reach = max(u.extra.x, 1.0);
    let sd = sd_round_rect(local - vec2<f32>(0.0, reach * 0.22), half_size, r);
    return ((1.0 - smoothstep(-reach * 0.15, reach * 0.85, sd)) * 0.32 + (1.0 - smoothstep(-2.0, reach * 0.4, sd)) * 0.08) * u.extra.y;
}

// Light along the rim: from the top left, with a weaker echo from the
// opposite side, as a thick piece of glass catches it.
fn rim_light(n: vec2<f32>, d: f32) -> f32 {
    let facing = dot(n, normalize(vec2<f32>(-0.5, -0.87)));
    // A crisp line a pixel wide, and a soft sheen behind it.
    let rim = 1.0 - smoothstep(0.3, 1.5, d);
    let sheen = exp(-d / 6.0);
    let front = pow(max(facing, 0.0), 1.5);
    let back = pow(max(-facing, 0.0), 2.2);
    return rim * (0.12 + 0.62 * front + 0.34 * back) + sheen * (0.09 * front + 0.05 * back);
}

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// --- What is drawn --------------------------------------------------------------------

// The window's background, or a surface that doesn't show what is under it.
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let p = in.position.xy / u.viewport.z;
    if u.params.y < 0.5 {
        var col = visualiser(ground(p), p, window_stage()) + dither(p);
        if u.style.z > 0.5 {
            col += vec3<f32>((hash(floor(in.position.xy)) - 0.5) * 0.018);
        }
        return vec4<f32>(col * u.base.a, u.base.a);
    }
    let half_size = u.rect.zw * 0.5;
    let local = p - u.rect.xy - half_size;
    let sd = sd_round_rect(local, half_size, u.params.x);
    let cover = clamp(0.5 - sd * u.viewport.z, 0.0, 1.0);
    if u.params.y > 1.5 {
        // A picture of a whole window: `viewport` is that window's size.
        let at = (p - u.rect.xy) * u.viewport.x / max(u.rect.z, 1.0);
        return vec4<f32>((visualiser(ground(at), at, window_stage()) + dither(p)) * cover, cover);
    }
    let dark = shadow(local, half_size, u.params.x) * (1.0 - cover);
    if cover <= 0.0 {
        return vec4<f32>(0.0, 0.0, 0.0, dark);
    }
    var col = visualiser(ground(p), p, surface_stage()) + dither(p);
    col = mix(col, u.tint.rgb, u.params.w) * 1.04 + vec3<f32>(0.015);
    if u.style.z > 0.5 {
        col += vec3<f32>((hash(floor(in.position.xy)) - 0.5) * 0.028 + (1.0 - smoothstep(0.5, 1.5, -sd)) * 0.085);
    } else {
        col += vec3<f32>(rim_light(outward(local, half_size, u.params.x), -sd) * 0.6);
    }
    return vec4<f32>(col * cover, cover + dark);
}

// Where the window pixel `at` is in the copy, kept inside the part in use.
fn copied(at: vec2<f32>) -> vec2<f32> {
    let used = u.region.zw;
    return clamp(at - u.region.xy, vec2<f32>(0.5), max(used - vec2<f32>(0.5), vec2<f32>(0.5))) / u.capture.xy;
}

// A floating surface over the copy of what is under it. It replaces the
// pixels it covers, so it mixes its own edge and shadow with the copy.
@fragment
fn fs_slab(in: VsOut) -> @location(0) vec4<f32> {
    let at = in.position.xy;
    let scale = u.viewport.z;
    let p = at / scale;
    let under = textureSampleLevel(source, smooth_sampler, copied(at), 0.0);
    let half_size = u.rect.zw * 0.5;
    let radius = u.params.x;
    let local = p - u.rect.xy - half_size;
    let sd = sd_round_rect(local, half_size, radius);
    let cover = clamp(0.5 - sd * scale, 0.0, 1.0);
    let dark = shadow(local, half_size, radius);
    let outside = vec4<f32>(under.rgb * (1.0 - dark), under.a + dark * (1.0 - under.a));
    if cover <= 0.0 {
        return outside;
    }
    let d = max(-sd, 0.0);
    let n = outward(local, half_size, radius);

    var col: vec3<f32>;
    if u.style.z > 0.5 {
        // Acrylic: an even blur, livelier colours, a tint, a fine grain and a
        // hairline round it.
        col = textureSampleLevel(blurred, smooth_sampler, copied(at), 0.0).rgb;
        col = max(mix(vec3<f32>(luminance(col)), col, 1.35), vec3<f32>(0.0));
        col = visualiser(col, p, surface_stage());
        col = mix(col, u.tint.rgb, u.params.w);
        col += vec3<f32>((hash(floor(at)) - 0.5) * 0.028);
        col += vec3<f32>((1.0 - smoothstep(0.5, 1.5, d)) * 0.085);
    } else {
        // The lens: flat in the middle, with a rounded bezel. Under the bezel
        // the picture is pulled in from further inside and stretched, more
        // and more towards the rim, as under the edge of a thick glass. The
        // pull never grows faster than the bezel is wide, so nothing is
        // turned over into a jumble.
        let bezel = min(clamp(radius * 1.3, 14.0, 34.0), min(half_size.x, half_size.y));
        let t = clamp(1.0 - d / bezel, 0.0, 1.0);
        let bend = t * t * (1.6 - 0.6 * t);
        let reach = min(u.tint.a, bezel * 0.72);
        let shift = -n * bend * reach * scale;
        // Red bends least and blue most, as in real glass.
        let mid = copied(at + shift);
        let soft = textureSampleLevel(blurred, smooth_sampler, mid, 0.0).rgb;
        let sharp = vec3<f32>(
            textureSampleLevel(source, smooth_sampler, copied(at + shift * 0.95), 0.0).r,
            textureSampleLevel(source, smooth_sampler, mid, 0.0).g,
            textureSampleLevel(source, smooth_sampler, copied(at + shift * 1.05), 0.0).b,
        );
        // Frosted in the middle, clearest half way up the bezel, and soft
        // again at the very rim, where the stretch would show every pixel.
        let clear = smoothstep(0.05, 0.55, t) * (1.0 - 0.85 * smoothstep(0.55, 1.0, t));
        col = mix(soft, sharp, clear * 0.75);
        col = max(mix(vec3<f32>(luminance(col)), col, 1.25), vec3<f32>(0.0));
        col = visualiser(col, p + shift / scale * 0.5, surface_stage());
        // Bright things under it are held back, so text on it stays readable:
        // nothing comes through lighter than a mid grey, whatever the cover.
        let light = luminance(col);
        col *= min(1.0, (0.08 + 0.14 * light) / max(light, 1e-3));
        col = mix(col, u.tint.rgb, u.params.w) + vec3<f32>(0.012);
        // The bezel is a little brighter where it gathers light, then dark
        // just inside the rim, which gives the glass its thickness.
        col *= 1.0 + 0.22 * bend * (1.0 - bend);
        col *= 1.0 - 0.2 * (smoothstep(0.6, 2.2, d) - smoothstep(2.2, 6.0, d));
        col += vec3<f32>(rim_light(n, d));
    }
    // Over a see-through window the surface itself is mostly solid.
    let solid = vec4<f32>(col, max(under.a, 0.86));
    return mix(outside, solid, cover);
}

// The blur (dual Kawase): each pass down halves the size, each pass up
// doubles it again. `u.capture.z` is how far the taps reach, in texels.
fn tap(uv: vec2<f32>, texel: vec2<f32>) -> vec4<f32> {
    let used = u.region.zw / u.capture.xy;
    return textureSampleLevel(source, smooth_sampler, clamp(uv, texel * 0.5, max(used - texel * 0.5, texel * 0.5)), 0.0);
}

@fragment
fn fs_down(in: VsOut) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(source));
    let uv = in.position.xy * 2.0 * texel;
    let o = texel * u.capture.z;
    var sum = tap(uv, texel) * 4.0;
    sum += tap(uv + o, texel) + tap(uv - o, texel);
    sum += tap(uv + vec2<f32>(o.x, -o.y), texel) + tap(uv + vec2<f32>(-o.x, o.y), texel);
    return sum / 8.0;
}

@fragment
fn fs_up(in: VsOut) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(source));
    let uv = in.position.xy * 0.5 * texel;
    let o = texel * u.capture.z * 0.5;
    var sum = tap(uv + vec2<f32>(o.x * 2.0, 0.0), texel) + tap(uv - vec2<f32>(o.x * 2.0, 0.0), texel);
    sum += tap(uv + vec2<f32>(0.0, o.y * 2.0), texel) + tap(uv - vec2<f32>(0.0, o.y * 2.0), texel);
    sum += (tap(uv + o, texel) + tap(uv - o, texel)) * 2.0;
    sum += (tap(uv + vec2<f32>(o.x, -o.y), texel) + tap(uv + vec2<f32>(-o.x, o.y), texel)) * 2.0;
    return sum / 12.0;
}
