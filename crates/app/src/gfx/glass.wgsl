// Spotidwid's backdrop and liquid glass.
//
// One function, `backdrop(p)`, describes what is behind every floating
// element: the dark base, a slowly flowing gradient of the cover's colours
// (which can swell with the bass), and
// the liquid visualiser along the bottom of the window. The window background
// draws it directly (mode 0). Glass elements (mode 1: player bar, menus,
// search) evaluate the same function at refracted positions and blur it, so
// the glass bends and frosts what really lies behind it without reading the
// framebuffer back. Only floating elements use mode 1, so the multi-tap blur
// runs over a small part of the window.

struct Uniforms {
    // Window size in logical px, scale factor, time in seconds.
    viewport: vec4<f32>,
    // The glass shape in logical px: x, y, width, height.
    rect: vec4<f32>,
    // Corner radius, mode (0 backdrop, 1 glass, 2 bead), visualiser strength, tint strength.
    params: vec4<f32>,
    // Album colour (rgb) and how strongly it tints the hue (a).
    album: vec4<f32>,
    // Glass tint colour (rgb) and refraction strength in px (a).
    tint: vec4<f32>,
    // Base background colour; alpha < 1 lets Mica/Acrylic show through.
    base: vec4<f32>,
    // Blur radius in px, number of blur taps, light (0) / dark (1), level (0..1).
    blur: vec4<f32>,
    // Shadow reach in px, shadow strength, opacity (fade-in), unused.
    extra: vec4<f32>,
    // Second gradient colour (rgb) and the smoothed bass for the pulse (a).
    palette_a: vec4<f32>,
    // Third gradient colour (rgb), unused.
    palette_b: vec4<f32>,
    // 64 spectrum bands, 0..1.
    spectrum: array<vec4<f32>, 16>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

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

// Smoothly interpolated spectrum at x in 0..1, mirrored so bass sits in the
// middle of the window and the shape is symmetric, like a liquid surface.
fn spectrum_at(x: f32) -> f32 {
    let m = abs(x * 2.0 - 1.0);
    let f = pow(m, 1.35) * 52.0 + 2.0;
    let i = i32(floor(f));
    let t = fract(f);
    let a = band(i - 1);
    let b = band(i);
    let c = band(i + 1);
    let d = band(i + 2);
    // Catmull-Rom for a soft, rounded surface.
    let v = 0.5 * ((2.0 * b) + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (-a + 3.0 * b - 3.0 * c + d) * t * t * t);
    return clamp(v, 0.0, 1.0);
}

fn blob(p: vec2<f32>, c: vec2<f32>, r: f32) -> f32 {
    let d = length(p - c) / r;
    return exp(-d * d);
}

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

// The album gradient: four soft colour fields that circle each other, with a
// gentle warp, blended by weight so the colours flow into one another like
// Apple Music's animated backgrounds. Returns the colour and its coverage.
fn gradient(p: vec2<f32>, size: vec2<f32>, t: f32) -> vec4<f32> {
    let s = max(size.x, size.y);
    let aspect = size / s;
    let q = p / s;
    let bass = u.palette_a.w;
    let warp = vec2<f32>(sin(q.y * 3.1 + t * 0.21), cos(q.x * 2.7 - t * 0.17)) * 0.07;
    let r = q + warp;
    let mid = aspect * 0.5;
    let c1 = mid + vec2<f32>(cos(t * 0.11), sin(t * 0.13)) * aspect * 0.34;
    let c2 = mid + vec2<f32>(cos(t * 0.09 + 2.1), sin(t * 0.12 + 2.1)) * aspect * 0.38;
    let c3 = mid + vec2<f32>(cos(t * 0.07 + 4.2), sin(t * 0.10 + 4.2)) * aspect * 0.32;
    let c4 = mid + vec2<f32>(sin(t * 0.05), cos(t * 0.06)) * aspect * 0.14;
    // On a kick the fields swell a little.
    let swell = 1.0 + bass * 0.24;
    let w1 = blob(r, c1, 0.44 * swell);
    let w2 = blob(r, c2, 0.40 * swell);
    let w3 = blob(r, c3, 0.38 * swell);
    let w4 = blob(r, c4, 0.30 * swell) * 0.7;
    let a = u.album.rgb;
    let b = u.palette_a.rgb;
    let c = u.palette_b.rgb;
    let colour = (a * w1 + b * w2 + c * w3 + mix(a, c, 0.5) * w4) / max(w1 + w2 + w3 + w4, 1e-4);
    return vec4<f32>(colour, clamp(w1 + w2 + w3 + w4, 0.0, 1.0));
}

fn backdrop(p: vec2<f32>) -> vec3<f32> {
    let size = u.viewport.xy;
    let t = u.viewport.w;
    let q = p / max(size, vec2<f32>(1.0));
    var col = u.base.rgb;

    if u.album.a > 0.001 {
        let g = gradient(p, size, t);
        let bass = u.palette_a.w;
        // Kept deep so text on the panels stays readable; brighter on a kick.
        let deep = g.rgb * (0.52 + 0.24 * bass);
        col = mix(col, deep, g.a * u.album.a);
        // A soft glow that breathes with the bass.
        col += g.rgb * g.a * bass * 0.07 * u.album.a;
    }

    // A soft vignette keeps the edges calm.
    let v = q - 0.5;
    col *= 1.0 - dot(v, v) * 0.35 * u.blur.z;

    // The liquid visualiser along the bottom, behind the player bar.
    let strength = u.params.z;
    if strength > 0.001 {
        let h = (18.0 + spectrum_at(q.x) * 150.0 + u.blur.w * 40.0) * strength;
        let surface = size.y - h;
        let edge = smoothstep(surface - 10.0, surface + 14.0, p.y);
        let depth = clamp((p.y - surface) / max(h, 1.0), 0.0, 1.0);
        let liquid = mix(u.album.rgb * 1.15, u.album.rgb * 0.35, depth);
        col = mix(col, liquid, edge * 0.62 * strength);
        // A glow above the surface.
        let glow = exp(-max(surface - p.y, 0.0) / 46.0) * (1.0 - edge);
        col += u.album.rgb * glow * 0.22 * strength;
    }
    // A touch of noise so the soft gradient never bands.
    return col + (hash(p) - 0.5) / 255.0;
}

// Signed distance to a rounded rectangle centred at the origin.
fn sd_round_rect(p: vec2<f32>, half_size: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half_size + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn sd_gradient(p: vec2<f32>, half_size: vec2<f32>, r: f32) -> vec2<f32> {
    let e = 0.5;
    let dx = sd_round_rect(p + vec2<f32>(e, 0.0), half_size, r) - sd_round_rect(p - vec2<f32>(e, 0.0), half_size, r);
    let dy = sd_round_rect(p + vec2<f32>(0.0, e), half_size, r) - sd_round_rect(p - vec2<f32>(0.0, e), half_size, r);
    let g = vec2<f32>(dx, dy);
    let l = length(g);
    if l < 1e-5 { return vec2<f32>(0.0, 0.0); }
    return g / l;
}

// Frosted sample: a Vogel-spiral disc of taps around p.
fn frosted(p: vec2<f32>, radius: f32, taps: i32) -> vec3<f32> {
    var acc = vec3<f32>(0.0);
    let golden = 2.39996323;
    for (var i = 0; i < taps; i = i + 1) {
        let fi = f32(i) + 0.5;
        let r = sqrt(fi / f32(taps)) * radius;
        let a = fi * golden;
        acc += backdrop(p + vec2<f32>(cos(a), sin(a)) * r);
    }
    return acc / f32(taps);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let scale = u.viewport.z;
    let p = in.position.xy / scale;

    if u.params.y < 0.5 {
        return vec4<f32>(backdrop(p) * u.base.a, u.base.a);
    }

    // --- Glass ---------------------------------------------------------------
    let radius = u.params.x;
    let centre = u.rect.xy + u.rect.zw * 0.5;
    let half_size = u.rect.zw * 0.5;
    let local = p - centre;
    let sd = sd_round_rect(local, half_size, radius);

    let opacity = u.extra.z;
    let d = -sd;
    let edge = clamp(0.5 - sd, 0.0, 1.0);

    // --- Bead: a small, quiet frosted disc behind an icon button ----------------
    // No refraction and no shadow: a low-alpha frosted fill and a 1 px rim.
    if u.params.y > 1.5 {
        if sd > 0.5 {
            return vec4<f32>(0.0);
        }
        var bead = frosted(p, u.blur.x, max(i32(u.blur.y) / 2, 1));
        bead = mix(bead * 1.1 + vec3<f32>(0.05), u.tint.rgb, u.params.w);
        let ring = 1.0 - smoothstep(0.0, 1.0, d);
        let fill_a = 0.34;
        let a = mix(fill_a, 0.5, ring) * edge * opacity;
        let c = mix(bead, vec3<f32>(1.0), ring * 0.28);
        return vec4<f32>(c * a, a);
    }

    // Soft drop shadow outside the shape.
    if sd > 0.0 {
        let reach = max(u.extra.x, 1.0);
        let shadow_sd = sd_round_rect(local - vec2<f32>(0.0, reach * 0.22), half_size, radius);
        let a = ((1.0 - smoothstep(-reach * 0.15, reach * 0.85, shadow_sd)) * 0.32 * u.blur.z
            + (1.0 - smoothstep(-2.0, reach * 0.4, shadow_sd)) * 0.08) * u.extra.y;
        return vec4<f32>(0.0, 0.0, 0.0, a * opacity);
    }

    // Lens: flat in the middle, curving at the rim, so whatever passes behind
    // the edge is bent inward and magnified (with a touch of colour fringing).
    let n = sd_gradient(local, half_size, radius);
    let bezel = min(max(radius, 10.0) * 1.1, min(half_size.x, half_size.y));
    let tt = clamp(1.0 - d / bezel, 0.0, 1.0);
    let m = tt * tt * (3.0 - 2.0 * tt) * tt;
    let strength = u.tint.a;
    let offset = -n * m * strength;

    let blur_r = u.blur.x;
    let taps = i32(u.blur.y);
    var col: vec3<f32>;
    if m > 0.05 {
        // Soft colour fringing: red bends a little further than green and blue.
        let r = frosted(p + offset * 1.04, blur_r, taps).r;
        let gb = frosted(p + offset, blur_r, taps).gb;
        col = vec3<f32>(r, gb);
    } else {
        col = frosted(p + offset, blur_r, taps);
    }

    // Tint and a gentle lift so the glass reads as a surface.
    let tint_amount = u.params.w;
    col = mix(col, u.tint.rgb, tint_amount);
    col = col * 1.04 + vec3<f32>(0.015);

    // Specular rim: light from the top left, strongest right at the edge.
    let light = normalize(vec2<f32>(-0.55, -0.85));
    let facing = max(dot(n, light), 0.0);
    // A thin, quiet rim: about a pixel wide.
    let rim = 1.0 - smoothstep(0.0, 1.0, d);
    let inner = 1.0 - smoothstep(0.0, 6.0, d);
    col += vec3<f32>(1.0) * (rim * (0.06 + 0.24 * pow(facing, 2.0)) + inner * 0.025 * facing);
    // The opposite rim catches a little reflected light.
    let back = max(dot(n, -light), 0.0);
    col += vec3<f32>(1.0) * rim * 0.06 * pow(back, 3.0);

    let alpha = edge * opacity;
    return vec4<f32>(col * alpha, alpha);
}
