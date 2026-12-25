// The bars' outline as one stepped line of light, filled faintly underneath.
fn vz_style(at: VzAt) -> vec4<f32> {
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
    let calm = at.up - at.lift - vz_curve(CALM, at.x / at.width * vz_points(CALM) - 0.5).x * at.reach;
    var out = vec4<f32>(c, 1.0) * inside * mix(0.08, 0.42, exp(min(calm, 0.0) / (at.reach * 0.24 + 4.0))) * at.ink;
    let glow = exp(-d / (3.0 + 3.0 * at.beat)) * 0.3 + exp(-max(calm, 0.0) / (at.reach * 0.1 + 5.0)) * (0.1 + 0.1 * at.beat) * (1.0 - inside);
    out += vec4<f32>(c * glow * at.glow, 0.0);
    let line = clamp((0.9 - d) * u.viz.shape.w + 0.5, 0.0, 1.0);
    vz_spark = vec4<f32>(vz_hot(c, 0.4 + 0.35 * at.beat), 1.0) * line * 0.95;
    return vz_over(out, vz_spark);
}
