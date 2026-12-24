// A tunnel: rings in segments that run out of the middle towards you. How
// bright and thick they are is the music's: the bass near, the treble far.
// Over a wide box the rings are flattened to fit it.

// Rings to each e-fold of the radius, and segments round each.
const RINGS: f32 = 3.4;
const PARTS: f32 = 10.0;

fn vz_style(at: VzAt) -> vec4<f32> {
    let half = vec2<f32>(at.width, at.height) * 0.5;
    let rel = vec2<f32>(at.x, at.up) - half;
    let unit = rel / half;
    let r = length(unit);
    // Nothing in the far middle, where the rings would be too fine, nor at the edges.
    let seen = smoothstep(0.07, 0.3, r) * (1.0 - smoothstep(0.82, 1.08, r));
    let deep = 1.0 - clamp((r - 0.1) / 0.8, 0.0, 1.0);
    let v = clamp(vz_curve(0, deep * (at.count - 1.0)).x, 0.0, 1.0);
    let c = vz_tone(deep);
    // The light at the end.
    var out = vec4<f32>(vz_tone(0.0) * exp(-r * r * 14.0) * (0.06 + 0.2 * u.viz.music.y), 0.0);
    if seen <= 0.0 {
        return out;
    }
    let q = log(r) * RINGS - u.viz.music.w * 1.3;
    let ring = floor(q);
    // Px for each step of `q` here.
    let px = r * r / (RINGS * max(length(rel / (half * half)), 1e-5));
    let d = abs(q - ring - 0.5) * px;
    let half_w = max(px * (0.06 + 0.24 * v), 0.6);
    // Every ring is turned a little further than the one before.
    let round_at = atan2(unit.y, unit.x) / TAU * PARTS + ring * 0.37;
    let gap = (0.5 - abs(fract(round_at) - 0.5)) * TAU / PARTS * length(rel);
    let part = clamp((gap - 1.5) * u.viz.shape.w * 0.6 + 0.5, 0.0, 1.0);
    let cover = vz_cover(d - half_w) * part;
    let glow = exp(-max(d - half_w, 0.0) / max(px * 0.14, 2.0)) * (1.0 - cover) * mix(0.45, 1.0, part);
    let lit = seen * (0.2 + 0.8 * v);
    out += vec4<f32>(vz_hot(c, v * v * (0.2 + 0.35 * at.beat)), 1.0) * cover * lit * 0.92 * at.ink;
    out += vec4<f32>(c * glow * lit * at.glow * (0.24 + 0.14 * at.beat), 0.0);
    vz_spark = vec4<f32>(c, 1.0) * cover * lit * v * 0.5;
    return out;
}
