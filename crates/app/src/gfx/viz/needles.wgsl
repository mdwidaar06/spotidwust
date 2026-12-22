// Thin lines that grow both ways from the middle, the tall ones with a small
// bright bead at each end.
fn vz_style(at: VzAt) -> vec4<f32> {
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
        let tip = length(vec2<f32>(dx, abs(y) - half_h + half_w)) - half_w * 1.45;
        if k == 0 {
            cover = vz_cover(sd);
            rel = clamp(abs(y) / max(half_h, 1.0), 0.0, 1.0);
            bead = vz_cover(tip) * smoothstep(10.0, 26.0, half_h);
        }
        glow = max(glow, exp(-(max(min(sd, tip), 0.0) + max(half_h - abs(y), 0.0) * 0.3) / wide) * vz_beside(dx / slot));
    }
    let c = vz_tone(vz_pitch((i + 0.5) / at.count));
    var out = vec4<f32>(c * mix(0.8, 1.0, rel * rel), 1.0) * cover * mix(0.88, 0.96, rel) * at.ink;
    vz_spark = vec4<f32>(vz_hot(c, 0.4 + 0.4 * at.beat), 1.0) * bead * at.ink;
    out = vz_over(out, vz_spark);
    out += vec4<f32>(c * glow * (1.0 - max(cover, bead)) * at.glow * (0.14 + 0.16 * at.beat), 0.0);
    // The middle line they grow from.
    let middle = clamp((0.5 - abs(y)) * u.viz.shape.w + 0.5, 0.0, 1.0);
    out += vec4<f32>(c * middle * 0.1 * (1.0 - cover), 0.0);
    return out;
}
