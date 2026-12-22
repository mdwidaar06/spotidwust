// Spotidwid's backdrop and its floating surfaces.
//
// `ground(p)` paints what the window stands on: the dark base and a slowly
// flowing field of the cover's colours (which can swell with the bass). The
// visualiser along the bottom comes from `viz.wgsl`. The window background
// draws both (`fs_main`).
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
    // Corner radius, mode (0 backdrop, 1 surface, 2 picture), nothing, tint strength.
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
    // Third gradient colour (rgb).
    palette_b: vec4<f32>,
    // Nothing, background style, surface style (0 lens, 1 acrylic), and the
    // light of the last beat (0..1).
    style: vec4<f32>,
    // The copied part of the frame, in pixels: x, y, width, height.
    region: vec4<f32>,
    // The copy's texture size in pixels, and the blur's reach per pass.
    capture: vec4<f32>,
    // The gradient's four colour fields' centres this frame (xy, zw), worked
    // out once on the CPU rather than for every pixel.
    centres: array<vec4<f32>, 2>,
    // The visualiser along the player bar, or along the window's bottom
    // (`viz.wgsl`, whose text comes before this one).
    viz: Viz,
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

// Its light laid over what is `below`.
fn visualiser(below: vec3<f32>, p: vec2<f32>) -> vec3<f32> {
    let light = viz_light(p);
    return below * (1.0 - light.a) + light.rgb;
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
        var col = visualiser(ground(p), p) + dither(p);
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
        return vec4<f32>((visualiser(ground(at), at) + dither(p)) * cover, cover);
    }
    let dark = shadow(local, half_size, u.params.x) * (1.0 - cover);
    if cover <= 0.0 {
        return vec4<f32>(0.0, 0.0, 0.0, dark);
    }
    var col = visualiser(ground(p), p) + dither(p);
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
        col = visualiser(col, p);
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
        // Bright things under it are held back, so text on it stays readable:
        // nothing comes through lighter than a mid grey, whatever the cover.
        let light = luminance(col);
        col *= min(1.0, (0.08 + 0.14 * light) / max(light, 1e-3));
        col = mix(col, u.tint.rgb, u.params.w) + vec3<f32>(0.012);
        // The visualiser, in the glass rather than under it, with a limit of
        // its own: its bodies stay dark enough for the text over them, in
        // their full colour, and only the line along a surface and the tips
        // of bars, a few pixels wide, are let through as light.
        let music = viz_light(p + shift / scale * 0.5);
        let allowed = 0.1 * music.a + 0.5 * vz_spark.a;
        let held = min(1.0, allowed / max(luminance(music.rgb), 1e-3));
        col = col * (1.0 - music.a * 0.8) + music.rgb * held;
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
