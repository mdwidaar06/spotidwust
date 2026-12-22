// The wave as it is heard: one string of light through the middle.
fn vz_style(at: VzAt) -> vec4<f32> {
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
