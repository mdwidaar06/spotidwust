// A bright thin line with a soft glow and a faint fill under it.
fn vz_style(at: VzAt) -> vec4<f32> {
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
