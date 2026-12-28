// Spotidwid's visualisers: what every style of the spectrum, the oscilloscope
// and the player bar's is made of. The light of a visualiser is one function
// of the pixel, `viz_light` at the end.
//
// Music is drawn as light in glass. Each shape is a signed distance worked
// out for the pixel at hand from the bar it lies in and that bar's
// neighbours, never from all of them: its edge is the distance's sign, soft
// at any size, and its glow the distance's falloff. The colour runs along a
// ramp with the pitch, bodies are dim at the foot and bright at the tip, and
// a beat makes tips lighter and the glow wider for a moment.
//
// How a style looks is said by `vz_style` in a file of its own beside this one,
// and a program is put together from this text, one style, and what draws it:
// `stage.wgsl` a visualiser by itself, `glass.wgsl` the one under the player
// bar's glass. Both keep a `Viz` in their uniforms as `u.viz`. `viz.rs` fills it
// in: the heights are laid out there, so that nothing here depends on where the
// bass sits or on how lively the picture should be.

struct Viz {
    // The box the shapes are laid out in, in logical px: x, y, width, height.
    stage: vec4<f32>,
    // Outside of this nothing shows, in logical px: left, top, right, bottom.
    lit: vec4<f32>,
    // The style, how many heights there are, the strength (0..2), and how
    // many pixels a px takes.
    shape: vec4<f32>,
    // The light of the last beat, the bass, the level (all 0..1), and the
    // slow clock that only runs with the music.
    music: vec4<f32>,
    // The ramp from the bass (`low`) to the treble (`high`). In `low.a` how
    // solid the bodies are (0..1), in `mid.a` how strong the glow, and in
    // `high.a` 1 when the bass sits in the middle of the stage.
    low: vec4<f32>,
    mid: vec4<f32>,
    high: vec4<f32>,
    // How far the sides fade out, over how many px heights sink to nothing
    // at the ends, how high full level reaches and how high silence, in px.
    opts: vec4<f32>,
    // Blocks: a block's height in px. Radial: the angle on each side of the
    // top, the ring's radius, and its centre in the stage.
    more: vec4<f32>,
    // How much what stands high lights up, how much all of it does with the
    // bass right now, and how the heights lie: bars 0, a curve 1, a ring 2,
    // a wave 3. Last, how much more solid that makes it: the one along the
    // player bar is see-through until then.
    shine: vec4<f32>,
    // Five layers of 64 heights, 0..1: now, a moment ago or the peaks, a
    // moment before that, one that is free, and now without the small waves.
    // More than 64 bars have two layers of 128 instead of the first four.
    // The oscilloscope's wave (-1..1) takes the first four together.
    data: array<vec4<f32>, 80>,
};

const TAU: f32 = 6.2831853;
// The layer without the small waves: what light and depth are measured from,
// so that they lie evenly and don't stand on every peak as a column.
const CALM: i32 = 4;

// The brightest part of what `viz_light` last drew: the line along a surface,
// the tips of bars. Under dark glass the bodies are held back so that text
// stays readable; these few pixels are laid over it again at full light.
var<private> vz_spark: vec4<f32>;

// How many heights `layer` has: the calm one never more than 64, each of them
// for a few of the bars when there are more.
fn vz_points(layer: i32) -> f32 {
    return select(u.viz.shape.y, min(u.viz.shape.y, 64.0), layer == CALM);
}

// Height `i` of `layer`.
fn vz(layer: i32, i: i32) -> f32 {
    let count = i32(u.viz.shape.y);
    // More bars than 64 take two layers for each of theirs; the calm one stays.
    let long = select(64, 128, count > 64 && layer < CALM);
    let j = clamp(i, 0, select(count, min(count, long), layer > 0) - 1) + layer * long;
    return u.viz.data[j / 4][j % 4];
}

// The ramp's colour at `t`: 0 the bass, 1 the treble.
fn vz_tone(t: f32) -> vec3<f32> {
    let s = clamp(t, 0.0, 1.0) * 2.0;
    return mix(mix(u.viz.low.rgb, u.viz.mid.rgb, min(s, 1.0)), u.viz.high.rgb, max(s - 1.0, 0.0));
}

// The pitch at `x` (0..1 across the stage), 0..1.
fn vz_pitch(x: f32) -> f32 {
    if u.viz.high.a > 0.5 {
        return abs(x * 2.0 - 1.0);
    }
    return x;
}

fn vz_hot(c: vec3<f32>, k: f32) -> vec3<f32> {
    return mix(c, vec3<f32>(1.0), clamp(k, 0.0, 1.0));
}

// A number 0..1 that looks random, the same each time for the same `n`.
fn vz_hash(n: f32) -> f32 {
    var p = fract(n * 0.1031);
    p *= p + 33.33;
    return fract(p * (p + p));
}

fn vz_box(p: vec2<f32>, half_size: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half_size + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// How far `p` is from the line between `a` and `b`.
fn vz_segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let ab = b - a;
    let t = clamp(dot(p - a, ab) / max(dot(ab, ab), 1e-6), 0.0, 1.0);
    return length(p - a - ab * t);
}

// How much of a pixel lies inside a shape `sd` px from its edge.
fn vz_cover(sd: f32) -> f32 {
    return clamp(0.5 - sd * u.viz.shape.w, 0.0, 1.0);
}

// How much of a bar's glow is left `by` slots to the side of it: none where
// the pixel's neighbours end, or it would stop there in a line.
fn vz_beside(by: f32) -> f32 {
    return smoothstep(1.5, 0.6, abs(by));
}

// `top` laid over `under`, both with their light already weighed by how solid they are.
fn vz_over(under: vec4<f32>, top: vec4<f32>) -> vec4<f32> {
    return top + under * (1.0 - top.a);
}

// A curve along the heights of `layer` at `f`, counted in heights: its value
// and its slope. It bends evenly everywhere (a cubic B-spline), like the
// surface of a liquid, and never swings past the heights it follows.
fn vz_curve(layer: i32, f: f32) -> vec2<f32> {
    let i = i32(floor(f));
    let t = f - floor(f);
    let h = vec4<f32>(vz(layer, i - 1), vz(layer, i), vz(layer, i + 1), vz(layer, i + 2));
    let s = 1.0 - t;
    let t2 = t * t;
    let by = vec4<f32>(s * s * s, (3.0 * t - 6.0) * t2 + 4.0, ((3.0 - 3.0 * t) * t + 3.0) * t + 1.0, t2 * t) / 6.0;
    let turn = vec4<f32>(-s * s, (3.0 * t - 4.0) * t, (2.0 - 3.0 * t) * t + 1.0, t2) * 0.5;
    return vec2<f32>(dot(h, by), dot(h, turn));
}

// What every style is laid out with.
struct VzAt {
    // The pixel from the stage's left edge, and above its floor.
    x: f32,
    up: f32,
    width: f32,
    height: f32,
    // How high full level reaches, and silence.
    reach: f32,
    lift: f32,
    count: f32,
    // The light of the beat, and how strong the glow is.
    beat: f32,
    glow: f32,
    // How solid bodies are.
    ink: f32,
};

// Heights sink to nothing at the stage's ends, inside the rounded corners of a bar.
fn vz_taper(at: VzAt) -> f32 {
    let over = u.viz.opts.y;
    if over <= 0.0 {
        return 1.0;
    }
    return smoothstep(0.0, over, at.x) * smoothstep(0.0, over, at.width - at.x);
}

// How high the curve of `layer` stands at the pixel, and its slope in px per px.
fn vz_height(at: VzAt, layer: i32, shift: f32) -> vec2<f32> {
    let per = (max(vz_points(layer), 2.0) - 1.0) / at.width;
    let c = vz_curve(layer, at.x * per + shift);
    let taper = vz_taper(at);
    return vec2<f32>((at.lift + c.x * at.reach) * taper, c.y * at.reach * per * taper);
}

// How much of the bass's light there is at `pitch`: all of it where the bass
// is, none in the upper half, so that it never lights the far ends.
fn vz_near_bass(pitch: f32) -> f32 {
    return 1.0 - smoothstep(0.08, 0.5, pitch);
}

// How much the pixel lights up: what it belongs to stands high, or the bass
// hits, which is brightest where the bass is.
fn vz_shine(at: VzAt) -> f32 {
    var pitch = vz_pitch(at.x / at.width);
    var high = 0.0;
    let form = u.viz.shine.z;
    if form > 2.5 {
        high = abs(vz_curve(0, at.x / at.width * (at.count - 1.0)).x) * 1.3;
    } else if form > 1.5 {
        let rel = vec2<f32>(at.x - u.viz.more.z, at.height - at.up - u.viz.more.w);
        pitch = min(abs(atan2(rel.x, -rel.y)) / u.viz.more.x, 1.0);
        high = vz(0, i32(pitch * (at.count - 0.01)));
    } else if form > 0.5 {
        // A curve lights up by the calm layer: by its own height the light
        // would end in an upright line wherever it is steep.
        let curve = u.viz.shape.x < 12.5 || u.viz.shape.x > 16.5;
        let layer = select(0, CALM, curve);
        high = vz_curve(layer, at.x / at.width * (vz_points(layer) - 1.0)).x;
        if curve {
            return u.viz.shine.x * smoothstep(0.3, 0.95, high) + u.viz.shine.y * vz_near_bass(pitch);
        }
    } else {
        high = vz(0, i32(clamp(at.x / at.width * at.count, 0.0, at.count - 1.0)));
    }
    return u.viz.shine.x * smoothstep(0.5, 0.9, high) + u.viz.shine.y * vz_near_bass(pitch);
}

// `c` lit up by `k` (0..4): stronger, and nearer to white the more there is of it.
fn vz_bright(c: vec3<f32>, k: f32) -> vec3<f32> {
    let most = max(c.r, max(c.g, c.b));
    // No channel is cut off, or the colour would wash out.
    return mix(c, vec3<f32>(most), 0.38 * (1.0 - exp(-0.7 * k))) * min(1.0 + 0.55 * k, max(1.0 / max(most, 1e-3), 1.0));
}

// The visualiser's light at `p` (logical px in the window), weighed by how
// solid it is there: lay it over what is under it as `under * (1 - a) + rgb`.
fn viz_light(p: vec2<f32>) -> vec4<f32> {
    let strength = u.viz.shape.z;
    let lit = u.viz.lit;
    vz_spark = vec4<f32>(0.0);
    if strength < 0.004 || p.x < lit.x || p.y < lit.y || p.x > lit.z || p.y > lit.w {
        return vec4<f32>(0.0);
    }
    let stage = u.viz.stage;
    var at: VzAt;
    at.x = p.x - stage.x;
    at.up = stage.y + stage.w - p.y;
    at.width = max(stage.z, 1.0);
    at.height = stage.w;
    at.reach = u.viz.opts.z;
    at.lift = u.viz.opts.w;
    at.count = max(u.viz.shape.y, 2.0);
    at.beat = u.viz.music.x;
    at.glow = u.viz.mid.a;
    at.ink = u.viz.low.a;
    if at.x < 0.0 || at.x > at.width || at.up < 0.0 {
        return vec4<f32>(0.0);
    }
    var out = vz_style(at);
    if u.viz.shine.x + u.viz.shine.y > 0.004 {
        let lit_up = vz_shine(at);
        // Its body too is let through the player bar's glass a little then.
        vz_spark += (vec4<f32>(out.rgb, out.a) * 0.22) * min(lit_up, 1.5) * (1.0 - vz_spark.a);
        out = vec4<f32>(vz_bright(out.rgb, lit_up), out.a);
        out *= min(1.0 + u.viz.shine.w * min(lit_up, 1.0), 1.0 / max(out.a, 0.4));
        vz_spark = vec4<f32>(vz_bright(vz_spark.rgb, lit_up), min(vz_spark.a * (1.0 + 0.2 * lit_up), 1.0));
    }
    let fade = u.viz.opts.x;
    // A glow that reaches the top of the stage thins out there rather than ending in a line.
    let edge = min(12.0, at.height * 0.15);
    let kind = u.viz.shape.x;
    var over = edge;
    if kind < 0.5 || kind > 1.5 && kind < 2.5 || kind > 4.5 && kind < 5.5 || kind > 16.5 && kind < 18.5 {
        // A curve's, all the way up from where it can reach.
        over = max(edge, stage.y + stage.w - lit.y - at.lift - at.reach);
    } else if kind > 11.5 && kind < 12.5 {
        // The blurred one has a long way to thin out in, above its highest point.
        over = max(edge, at.reach * 0.85);
    }
    var sides = smoothstep(0.0, over, p.y - lit.y);
    if kind > 8.5 && kind < 9.5 || kind > 10.5 && kind < 11.5 || kind > 12.5 && kind < 15.5 {
        // What grows both ways from the middle comes as near the floor.
        sides *= smoothstep(0.0, edge, at.up);
    }
    if fade > 0.0 {
        sides *= smoothstep(0.0, fade, at.x) * smoothstep(0.0, fade, at.width - at.x);
    }
    // Asked for more than full strength, it's never more than solid.
    let shown = min(strength, 1.0 / max(out.a, 0.5)) * sides;
    vz_spark *= strength * sides;
    return out * shown;
}
