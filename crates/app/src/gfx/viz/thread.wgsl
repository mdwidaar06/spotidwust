// One fine line over the calm surface, and a breath of colour under it. Nothing
// glows and nothing flashes: it's made to be left on.
fn vz_style(at: VzAt) -> vec4<f32> {
    let c = vz_tone(vz_pitch(at.x / at.width));
    let h = vz_height(at, CALM, 0.0);
    let d = (at.up - h.x) / sqrt(1.0 + h.y * h.y);
    let under = clamp(0.5 - d * u.viz.shape.w, 0.0, 1.0);
    let depth = clamp((h.x - at.up) / max(at.reach * 0.6, 1.0), 0.0, 1.0);
    let out = vec4<f32>(c, 1.0) * under * 0.2 * (1.0 - depth) * (1.0 - depth) * at.ink;
    let line = clamp((0.8 - abs(d)) * u.viz.shape.w + 0.5, 0.0, 1.0);
    vz_spark = vec4<f32>(vz_hot(c, 0.25), 1.0) * line * 0.9;
    return vz_over(out, vz_spark);
}
