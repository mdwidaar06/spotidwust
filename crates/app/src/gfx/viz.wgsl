// Spotidwid's visualisers: every style of the spectrum, the oscilloscope and
// the player bar's, as one function of the pixel.
//
// Music is drawn as light in glass. Each shape is a signed distance worked
// out for the pixel at hand from the bar it lies in and that bar's
// neighbours, never from all of them: its edge is the distance's sign, soft
// at any size, and its glow the distance's falloff. The colour runs along a
// ramp with the pitch, bodies are dim at the foot and bright at the tip, and
// a beat makes tips lighter and the glow wider for a moment.
//
// This file has no entry points. `viz_stage.wgsl` draws a visualiser by
// itself, and `glass.wgsl` draws the one under the player bar's glass; each
// puts this text before its own and keeps a `Viz` in its uniforms as `u.viz`.
// `viz.rs` fills it in: the heights are laid out there, so that nothing here
// depends on where the bass sits or on how lively the picture should be.

struct Viz {
    // The box the shapes are laid out in, in logical px: x, y, width, height.
    stage: vec4<f32>,
    // Outside of this nothing shows, in logical px: left, top, right, bottom.
    lit: vec4<f32>,
    // The style, how many heights there are, the strength (0..1), and how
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
    // Five layers of 64 heights, 0..1: now, a moment ago or the peaks, a
    // moment before that, one that is free, and now without the small waves.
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

// Height `i` of `layer`.
fn vz(layer: i32, i: i32) -> f32 {
    let count = i32(u.viz.shape.y);
    let j = clamp(i, 0, select(count, min(count, 64), layer > 0) - 1) + layer * 64;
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
    let per = (at.count - 1.0) / at.width;
    let c = vz_curve(layer, at.x * per + shift);
    let taper = vz_taper(at);
    return vec2<f32>((at.lift + c.x * at.reach) * taper, c.y * at.reach * per * taper);
}

// --- Liquid ---------------------------------------------------------------------------

// Three sheets of one liquid, each a moment behind the one in front and a
// little taller, drifting sideways against each other with the slow clock.
// Light lies along the front one's surface and sinks a little way in.
fn vz_liquid(at: VzAt) -> vec4<f32> {
    let flow = u.viz.music.w;
    let c = vz_tone(vz_pitch(at.x / at.width));
    var out = vec4<f32>(0.0);
    // The far ones first, each a step further along the ramp.
    let far = vz_height(at, 2, 0.9 * sin(flow * TAU / 40.0));
    let far_in = clamp((far.x * 1.22 + 3.0 - at.up) * u.viz.shape.w / sqrt(1.0 + far.y * far.y) + 0.5, 0.0, 1.0);
    let far_tone = vz_tone(vz_pitch(at.x / at.width) + 0.3);
    out = vz_over(out, vec4<f32>(far_tone, 1.0) * far_in * 0.26 * at.ink);
    let mid = vz_height(at, 1, -0.6 * sin(flow * TAU / 30.0 + 1.3));
    let mid_in = clamp((mid.x * 1.1 + 1.5 - at.up) * u.viz.shape.w / sqrt(1.0 + mid.y * mid.y) + 0.5, 0.0, 1.0);
    let mid_tone = vz_tone(vz_pitch(at.x / at.width) + 0.15);
    out = vz_over(out, vec4<f32>(mid_tone, 1.0) * mid_in * 0.34 * at.ink);

    let near = vz_height(at, 0, 0.0);
    // Across the surface, so the line keeps its width where it climbs.
    let d = (at.up - near.x) / sqrt(1.0 + near.y * near.y);
    let inside = clamp(0.5 - d * u.viz.shape.w, 0.0, 1.0);
    // A crest, which stands above the calm surface, is thin and lets all the light through.
    let calm = at.up - vz_height(at, CALM, 0.0).x;
    let depth = clamp(-calm / max(at.reach * 0.8, 1.0), 0.0, 1.0);
    let sunk = exp(min(calm, 0.0) / max(at.reach * 0.13, 3.0));
    // Bright under the surface, deep at the floor.
    var body = mix(c, c * 0.4, sqrt(depth));
    body += vz_hot(c, 0.35) * sunk * (0.2 + 0.18 * at.beat);
    out = vz_over(out, vec4<f32>(body, 1.0) * inside * mix(0.74, 0.5, depth) * at.ink);
    let line = clamp((0.85 - abs(d)) * u.viz.shape.w + 0.5, 0.0, 1.0) * smoothstep(0.0, 3.0, near.x);
    let lined = vec4<f32>(vz_hot(c, 0.45 + 0.3 * at.beat), 1.0) * line * 0.8 * min(at.ink * 1.5, 1.0);
    out = vz_over(out, lined);
    // The line, and the light that sinks in under it.
    vz_spark = lined + vec4<f32>(c, 1.0) * inside * (1.0 - lined.a) * sunk * 0.5;
    // Its light on what is above it: wide over the calm surface, close along the line.
    let halo = exp(-max(calm, 0.0) / (at.reach * (0.1 + 0.08 * at.beat) + 3.0)) * (0.15 + 0.12 * at.beat);
    let close = exp(-max(d, (at.up - near.x) * 0.3) / (3.0 + 2.0 * at.beat)) * 0.16;
    out += vec4<f32>(c * (halo + close) * (1.0 - inside) * at.glow, 0.0);
    return out;
}

// --- A line, and a ribbon ---------------------------------------------------------------

// A bright thin line with a soft glow and a faint fill under it.
fn vz_line(at: VzAt) -> vec4<f32> {
    let c = vz_tone(vz_pitch(at.x / at.width));
    let h = vz_height(at, 0, 0.0);
    let d = (at.up - h.x) / sqrt(1.0 + h.y * h.y);
    let under = clamp(0.5 - d * u.viz.shape.w, 0.0, 1.0);
    let depth = clamp((h.x - at.up) / max(h.x, 1.0), 0.0, 1.0);
    var out = vec4<f32>(c, 1.0) * under * (0.3 - 0.26 * depth) * at.ink;
    let calm = abs(at.up - vz_height(at, CALM, 0.0).x);
    let close = max(abs(d), abs(at.up - h.x) * 0.3);
    let glow = exp(-close / (4.0 + 3.0 * at.beat)) * 0.34 + exp(-calm / (at.reach * 0.22 + 6.0)) * (0.12 + 0.1 * at.beat);
    out += vec4<f32>(c * glow * at.glow, 0.0);
    let line = clamp((0.9 - abs(d)) * u.viz.shape.w + 0.5, 0.0, 1.0);
    let lined = vec4<f32>(vz_hot(c, 0.4 + 0.3 * at.beat), 1.0) * line * 0.95;
    vz_spark = lined + vec4<f32>(c, 1.0) * under * (1.0 - lined.a) * (0.3 - 0.26 * depth);
    return vz_over(out, lined);
}

// A tube of light round a middle line that swells both ways: bright along
// its core and its two edges, the ramp running through it from end to end.
fn vz_ribbon(at: VzAt) -> vec4<f32> {
    let across = at.x / at.width;
    let c = vz_tone(across);
    let h = vz_height(at, 0, 0.0);
    let half_h = 1.2 * vz_taper(at) + (h.x - at.lift * vz_taper(at)) * 0.5;
    let middle = at.lift + at.reach * 0.5;
    let slope = h.y * 0.5;
    let d = (abs(at.up - middle) - half_h) / sqrt(1.0 + slope * slope);
    let inside = clamp(0.5 - d * u.viz.shape.w, 0.0, 1.0);
    // Round like a tube: lightest along the middle.
    let round = 1.0 - clamp(abs(at.up - middle) / max(half_h, 1.0), 0.0, 1.0);
    var out = vec4<f32>(mix(c * 0.7, vz_hot(c, 0.25), round * round), 1.0) * inside * (0.34 + 0.3 * round) * at.ink;
    let line = clamp((0.8 - abs(d)) * u.viz.shape.w + 0.5, 0.0, 1.0);
    let lined = vec4<f32>(vz_hot(c, 0.45 + 0.3 * at.beat), 1.0) * line * 0.8;
    out = vz_over(out, lined);
    vz_spark = lined + vec4<f32>(c, 1.0) * inside * (1.0 - lined.a) * (0.12 + 0.3 * round * round);
    let halo = exp(-max(d, 0.0) / (at.reach * (0.1 + 0.08 * at.beat) + 2.0)) * (1.0 - inside);
    out += vec4<f32>(c * halo * at.glow * (0.2 + 0.12 * at.beat), 0.0);
    return out;
}

// --- Bars -------------------------------------------------------------------------------

// Rounded bars: dim at the foot, bright at the tip, with a glow that rises
// from the tip. `mirrored` stands them on a floor that shows them again.
fn vz_bars(at_in: VzAt, mirrored: bool) -> vec4<f32> {
    var at = at_in;
    var faint = 1.0;
    if mirrored {
        // The floor lies a quarter up; under it everything is seen again, half
        // as high and fading with the depth.
        let floor_up = at.height * 0.26;
        if at.up < floor_up {
            let depth = floor_up - at.up;
            faint = 0.4 * exp(-depth / (at.height * 0.1));
            at.up = depth * 2.0;
        } else {
            at.up = at.up - floor_up;
        }
    }
    let slot = at.width / at.count;
    let half_w = max(slot - clamp(slot * 0.36, 2.0, 9.0), 1.0) * 0.5;
    let i = clamp(floor(at.x / slot), 0.0, at.count - 1.0);
    let wide = max(slot * 0.55, 4.0) * (1.0 + 0.6 * at.beat);
    var cover = 0.0;
    var rel = 0.0;
    var tip = 0.0;
    var glow = 0.0;
    for (var k = -1; k <= 1; k = k + 1) {
        let j = i + f32(k);
        if j < 0.0 || j > at.count - 1.0 {
            continue;
        }
        let h = at.lift + vz(0, i32(j)) * at.reach;
        // A pill that runs on under the floor.
        let half_h = (h + half_w * 2.0) * 0.5;
        let sd = vz_box(vec2<f32>(at.x - (j + 0.5) * slot, half_h - half_w * 2.0 - at.up), vec2<f32>(half_w, half_h), half_w);
        if k == 0 {
            cover = vz_cover(sd);
            rel = clamp(at.up / max(h, 1.0), 0.0, 1.0);
            tip = smoothstep(h - half_w * 3.0, h, at.up);
        }
        // The glow belongs to the tips: there is little of it down between the bars.
        glow = max(glow, exp(-(max(sd, 0.0) + max(h - at.up, 0.0) * 0.35) / wide) * vz_beside(at.x / slot - j - 0.5));
    }
    let c = vz_tone(vz_pitch((i + 0.5) / at.count));
    let body = vz_hot(c * mix(0.5, 1.0, rel), tip * (0.22 + 0.45 * at.beat));
    var out = vec4<f32>(body, 1.0) * cover * mix(0.72, 0.96, rel) * at.ink;
    vz_spark = vec4<f32>(vz_hot(c, 0.25 + 0.4 * at.beat), 1.0) * cover * (0.08 + 0.6 * tip * tip * tip) * faint;
    out += vec4<f32>(c * glow * (1.0 - cover) * at.glow * (0.22 + 0.2 * at.beat), 0.0);
    if mirrored {
        // The floor itself catches a little light.
        let line = clamp((0.6 - abs(at_in.up - at.height * 0.26)) * u.viz.shape.w + 0.5, 0.0, 1.0);
        out = out * faint + vec4<f32>(c * line * 0.16 * select(0.0, 1.0, faint > 0.99), 0.0);
    }
    return out;
}

// Square bars, side by side and even, each under the thin line of its peak. No glow.
fn vz_flat(at: VzAt) -> vec4<f32> {
    let slot = at.width / at.count;
    let half_w = max(slot - clamp(slot * 0.16, 1.0, 4.0), 1.0) * 0.5;
    let i = clamp(floor(at.x / slot), 0.0, at.count - 1.0);
    let h = at.lift + vz(0, i32(i)) * at.reach;
    let across = clamp((half_w - abs(at.x - (i + 0.5) * slot)) * u.viz.shape.w + 0.5, 0.0, 1.0);
    let c = vz_tone(vz_pitch((i + 0.5) / at.count));
    let rel = clamp(at.up / max(h, 1.0), 0.0, 1.0);
    let edge = smoothstep(h - 2.5, h - 1.0, at.up);
    let body = vz_hot(c * mix(0.55, 1.0, rel), edge * (0.2 + 0.4 * at.beat));
    var out = vec4<f32>(body, 1.0) * across * clamp((h - at.up) * u.viz.shape.w + 0.5, 0.0, 1.0) * 0.9 * at.ink;
    let peak = at.lift + vz(1, i32(i)) * at.reach;
    let cap = clamp((1.0 - abs(at.up - peak - 3.0)) * u.viz.shape.w + 0.5, 0.0, 1.0) * step(h + 1.5, peak);
    out = vz_over(out, vec4<f32>(vz_hot(c, 0.45), 1.0) * across * cap * 0.7 * at.ink);
    vz_spark = vec4<f32>(vz_hot(c, 0.3), 1.0) * across * max(cap, (0.1 + 0.3 * rel * rel + 0.4 * edge) * clamp((h - at.up) * u.viz.shape.w + 0.5, 0.0, 1.0)) * 0.7;
    return out;
}

// The lights of a meter: columns of small blocks that light up whole, the
// highest of late staying lit a while, the unlit ones just visible.
fn vz_blocks(at: VzAt) -> vec4<f32> {
    let slot = at.width / at.count;
    let half_w = max(slot - clamp(slot * 0.2, 1.5, 4.0), 1.0) * 0.5;
    let i = clamp(floor(at.x / slot), 0.0, at.count - 1.0);
    let block = max(u.viz.more.x, 2.0);
    let rows = floor((at.reach + at.lift) / block);
    let row = floor(at.up / block);
    if row >= rows {
        return vec4<f32>(0.0);
    }
    let h = at.lift + vz(0, i32(i)) * at.reach;
    let lit_rows = max(round(h / block), 1.0);
    let peak_row = round((at.lift + vz(1, i32(i)) * at.reach) / block) - 1.0;
    let sd = vz_box(vec2<f32>(at.x - (i + 0.5) * slot, at.up - (row + 0.5) * block), vec2<f32>(half_w, block * 0.5 - min(block * 0.14, 1.5)), min(block * 0.2, 1.5));
    let cover = vz_cover(sd);
    let c = vz_tone(vz_pitch((i + 0.5) / at.count));
    let high = row / max(rows - 1.0, 1.0);
    let lit = step(row + 0.5, lit_rows);
    let top = step(lit_rows - 1.5, row) * lit;
    let peak = (1.0 - lit) * step(abs(row - peak_row), 0.5);
    let tone = vz_hot(mix(c * 0.72, vz_hot(c, 0.3), high), top * (0.15 + 0.45 * at.beat) + peak * 0.4);
    // The unlit ones fade out towards the top, so the meter has no edge there.
    var out = vec4<f32>(tone, 1.0) * cover * (0.08 * (1.0 - high * high) + 0.83 * lit + 0.6 * peak) * at.ink;
    vz_spark = vec4<f32>(tone, 1.0) * cover * max(max(top, peak) * 0.6, lit * (0.15 + 0.3 * high));
    // Lit blocks shine into the gaps round them.
    out += vec4<f32>(c * exp(-max(sd, 0.0) / 2.5) * (1.0 - cover) * lit * at.glow * (0.14 + 0.1 * at.beat), 0.0);
    return out;
}

// The bars' outline as one stepped line of light, filled faintly underneath.
fn vz_steps(at: VzAt) -> vec4<f32> {
    let slot = at.width / at.count;
    let i = clamp(floor(at.x / slot), 0.0, at.count - 1.0);
    let p = vec2<f32>(at.x, at.up);
    let here = at.lift + vz(0, i32(i)) * at.reach;
    let left = at.lift + vz(0, i32(i) - 1) * at.reach;
    let right = at.lift + vz(0, i32(i) + 1) * at.reach;
    let x0 = i * slot;
    let x1 = x0 + slot;
    // This step's top, the risers at its two sides, and the tops beside it.
    var d = vz_segment(p, vec2<f32>(x0, here), vec2<f32>(x1, here));
    d = min(d, vz_segment(p, vec2<f32>(x0, left), vec2<f32>(x0, here)));
    d = min(d, vz_segment(p, vec2<f32>(x1, here), vec2<f32>(x1, right)));
    d = min(d, vz_segment(p, vec2<f32>(x0 - slot, left), vec2<f32>(x0, left)));
    d = min(d, vz_segment(p, vec2<f32>(x1, right), vec2<f32>(x1 + slot, right)));
    let c = vz_tone(vz_pitch(at.x / at.width));
    let inside = clamp((here - at.up) * u.viz.shape.w + 0.5, 0.0, 1.0);
    let calm = at.up - at.lift - vz_curve(CALM, at.x / slot - 0.5).x * at.reach;
    var out = vec4<f32>(c, 1.0) * inside * mix(0.05, 0.34, exp(min(calm, 0.0) / (at.reach * 0.24 + 4.0))) * at.ink;
    let glow = exp(-d / (3.0 + 3.0 * at.beat)) * 0.3 + exp(-max(calm, 0.0) / (at.reach * 0.1 + 5.0)) * (0.1 + 0.1 * at.beat) * (1.0 - inside);
    out += vec4<f32>(c * glow * at.glow, 0.0);
    let line = clamp((0.9 - d) * u.viz.shape.w + 0.5, 0.0, 1.0);
    vz_spark = vec4<f32>(vz_hot(c, 0.4 + 0.35 * at.beat), 1.0) * line * 0.95;
    return vz_over(out, vz_spark);
}

// Thin lines that grow both ways from the middle, a bright bead at each end.
fn vz_needles(at: VzAt) -> vec4<f32> {
    let slot = at.width / at.count;
    let half_w = clamp(slot * 0.17, 0.6, 1.6);
    let i = clamp(floor(at.x / slot), 0.0, at.count - 1.0);
    let y = at.up - at.height * 0.5;
    let wide = max(slot * 0.7, 3.5) * (1.0 + 0.6 * at.beat);
    var cover = 0.0;
    var rel = 0.0;
    var bead = 0.0;
    var glow = 0.0;
    for (var k = -1; k <= 1; k = k + 1) {
        let j = i + f32(k);
        if j < 0.0 || j > at.count - 1.0 {
            continue;
        }
        let half_h = at.lift + vz(0, i32(j)) * at.reach;
        let dx = at.x - (j + 0.5) * slot;
        let sd = vz_box(vec2<f32>(dx, y), vec2<f32>(half_w, half_h), half_w);
        let tip = length(vec2<f32>(dx, abs(y) - half_h + half_w)) - half_w * 1.9;
        if k == 0 {
            cover = vz_cover(sd);
            rel = clamp(abs(y) / max(half_h, 1.0), 0.0, 1.0);
            bead = vz_cover(tip) * smoothstep(2.0, 8.0, half_h);
        }
        glow = max(glow, exp(-(max(min(sd, tip), 0.0) + max(half_h - abs(y), 0.0) * 0.3) / wide) * vz_beside(dx / slot));
    }
    let c = vz_tone(vz_pitch((i + 0.5) / at.count));
    var out = vec4<f32>(c * mix(0.5, 1.0, rel * rel), 1.0) * cover * mix(0.55, 0.95, rel) * at.ink;
    vz_spark = vec4<f32>(vz_hot(c, 0.4 + 0.4 * at.beat), 1.0) * bead * at.ink;
    out = vz_over(out, vz_spark);
    out += vec4<f32>(c * glow * (1.0 - max(cover, bead)) * at.glow * (0.26 + 0.2 * at.beat), 0.0);
    // The middle line they grow from.
    let middle = clamp((0.5 - abs(y)) * u.viz.shape.w + 0.5, 0.0, 1.0);
    out += vec4<f32>(c * middle * 0.1 * (1.0 - cover), 0.0);
    return out;
}

// Light without edges: every pitch a soft beam that rises from the floor,
// running into the ones beside it, whiter at its heart where it's loud.
fn vz_beams(at: VzAt) -> vec4<f32> {
    let slot = at.width / at.count;
    let i = clamp(floor(at.x / slot), 0.0, at.count - 1.0);
    var light = 0.0;
    var heart = 0.0;
    for (var k = -1; k <= 1; k = k + 1) {
        let j = i + f32(k);
        if j < 0.0 || j > at.count - 1.0 {
            continue;
        }
        let v = vz(0, i32(j));
        let h = at.lift + v * at.reach;
        let dx = (at.x - (j + 0.5) * slot) / slot;
        let wide = exp(-dx * dx * 1.7);
        let thin = exp(-dx * dx * 9.0);
        // Full to a third of its height, then it thins out past the top.
        light += wide * (0.2 + 0.8 * v) * (1.0 - smoothstep(h * 0.3, h * 1.12 + 6.0, at.up));
        heart += thin * v * (1.0 - smoothstep(h * 0.15, h * 0.92 + 2.0, at.up));
    }
    let c = vz_tone(vz_pitch(at.x / at.width));
    let low = 1.0 - clamp(at.up / max(at.reach, 1.0), 0.0, 1.0);
    let glow = light * mix(0.62, 1.0, low) * (0.85 + 0.15 * at.beat);
    let core = heart * (0.22 + 0.3 * at.beat);
    return vec4<f32>(c * glow * 0.8 + vz_hot(c, 0.55) * core, min(glow * 0.45, 1.0)) * max(at.ink, 0.5);
}

// Bars round a ring, the bass at the top and the pitch rising down both
// sides, round a disc of light that swells with the bass.
fn vz_radial(at: VzAt) -> vec4<f32> {
    let span = u.viz.more.x;
    let inner = u.viz.more.y;
    let rel = vec2<f32>(at.x - u.viz.more.z, at.height - at.up - u.viz.more.w);
    let r = length(rel);
    // From the top, clockwise: -span..span.
    let angle = atan2(rel.x, -rel.y);
    let s = clamp(angle / span, -0.9999, 0.9999) * at.count;
    let i = floor(s);
    let half_w = clamp(inner * span / at.count * 0.3, 0.8, 5.0);
    let wide = max(half_w * 2.2, 4.0) * (1.0 + 0.6 * at.beat);
    var cover = 0.0;
    var along = 0.0;
    var tip = 0.0;
    var glow = 0.0;
    var c = vec3<f32>(0.0);
    for (var k = -1; k <= 1; k = k + 1) {
        let j = i + f32(k);
        if j < -at.count || j > at.count - 1.0 {
            continue;
        }
        // The two halves mirror each other.
        let band = select(j, -j - 1.0, j < 0.0);
        let h = at.lift + vz(0, i32(band)) * at.reach;
        let a = (j + 0.5) / at.count * span;
        let dir = vec2<f32>(sin(a), -cos(a));
        let out_by = dot(rel, dir);
        let side = dot(rel, vec2<f32>(-dir.y, dir.x));
        let sd = vz_box(vec2<f32>(side, out_by - inner - h * 0.5), vec2<f32>(half_w, h * 0.5), half_w);
        if k == 0 {
            cover = vz_cover(sd);
            along = clamp((out_by - inner) / max(h, 1.0), 0.0, 1.0);
            tip = smoothstep(h - half_w * 3.0, h, out_by - inner);
            c = vz_tone(band / max(at.count - 1.0, 1.0));
        }
        glow = max(glow, exp(-(max(sd, 0.0) + max(inner + h - out_by, 0.0) * 0.3) / wide) * vz_beside(s - j - 0.5));
    }
    var out = vec4<f32>(vz_hot(c * mix(0.45, 1.0, along), tip * (0.2 + 0.45 * at.beat)), 1.0) * cover * mix(0.6, 0.95, along) * at.ink;
    out += vec4<f32>(c * glow * (1.0 - cover) * at.glow * (0.22 + 0.2 * at.beat), 0.0);
    // The disc in the middle, and the fine ring the bars stand on.
    let bass = u.viz.music.y;
    let disc = exp(-r * r / (inner * inner * (0.28 + 0.3 * bass))) * (0.1 + 0.3 * bass);
    let ring = clamp((0.6 - abs(r - inner + 3.0)) * u.viz.shape.w + 0.5, 0.0, 1.0) * 0.22;
    out += vec4<f32>(vz_tone(0.0) * (disc + ring) * step(r, inner), 0.0);
    return out;
}

// --- The oscilloscope -------------------------------------------------------------------

// The wave as it is heard: one string of light through the middle.
fn vz_scope(at: VzAt) -> vec4<f32> {
    let step = at.width / (at.count - 1.0);
    let i = i32(floor(at.x / step));
    let p = vec2<f32>(at.x, at.up - at.height * 0.5);
    var d = 1e4;
    var last = vec2<f32>(f32(i - 2) * step, vz(0, i - 2) * at.reach);
    for (var k = -1; k <= 3; k = k + 1) {
        let next = vec2<f32>(f32(i + k) * step, vz(0, i + k) * at.reach);
        d = min(d, vz_segment(p, last, next));
        last = next;
    }
    let c = vz_tone(at.x / at.width);
    let calm = abs(p.y - vz_curve(CALM, at.x / at.width * (min(at.count, 64.0) - 1.0)).x * at.reach);
    let glow = exp(-d / (3.5 + 3.0 * at.beat)) * 0.4 + exp(-calm / (at.reach * 0.14 + 8.0)) * (0.12 + 0.1 * at.beat);
    var out = vec4<f32>(c * glow * at.glow, 0.0);
    // The line it rests on in silence.
    out += vec4<f32>(c * clamp((0.5 - abs(p.y)) * u.viz.shape.w + 0.5, 0.0, 1.0) * 0.1, 0.0);
    let line = clamp((1.1 - d) * u.viz.shape.w + 0.5, 0.0, 1.0);
    return vz_over(out, vec4<f32>(vz_hot(c, 0.45 + 0.3 * at.beat), 1.0) * line);
}

// --- All of them ------------------------------------------------------------------------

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
    var out: vec4<f32>;
    switch i32(u.viz.shape.x + 0.5) {
        case 0 { out = vz_liquid(at); }
        case 1 { out = vz_bars(at, false); }
        case 2 { out = vz_line(at); }
        case 3 { out = vz_flat(at); }
        case 4 { out = vz_blocks(at); }
        case 5 { out = vz_ribbon(at); }
        case 6 { out = vz_bars(at, true); }
        case 7 { out = vz_beams(at); }
        case 8 { out = vz_steps(at); }
        case 9 { out = vz_needles(at); }
        case 10 { out = vz_radial(at); }
        default { out = vz_scope(at); }
    }
    let fade = u.viz.opts.x;
    // A glow that reaches the top of the stage thins out there rather than ending in a line.
    let edge = min(12.0, at.height * 0.15);
    var sides = smoothstep(0.0, edge, at.height - at.up);
    if u.viz.shape.x > 8.5 && u.viz.shape.x < 9.5 || u.viz.shape.x > 10.5 {
        // What grows both ways from the middle comes as near the floor.
        sides *= smoothstep(0.0, edge, at.up);
    }
    if fade > 0.0 {
        sides *= smoothstep(0.0, fade, at.x) * smoothstep(0.0, fade, at.width - at.x);
    }
    vz_spark *= strength * sides;
    return out * strength * sides;
}
