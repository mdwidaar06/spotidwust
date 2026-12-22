// Bars of light: every pitch a bright column with a soft beam round it that
// runs into the ones beside it.
fn vz_style(at: VzAt) -> vec4<f32> {
    let slot = at.width / at.count;
    let i = clamp(floor(at.x / slot), 0.0, at.count - 1.0);
    let half_w = max(slot * 0.29, 1.0);
    var light = 0.0;
    var cover = 0.0;
    var rel = 0.0;
    for (var k = -1; k <= 1; k = k + 1) {
        let j = i + f32(k);
        if j < 0.0 || j > at.count - 1.0 {
            continue;
        }
        let v = vz(0, i32(j));
        let h = at.lift + v * at.reach;
        let dx = at.x - (j + 0.5) * slot;
        // Full to two fifths of its height, then it thins out past the top.
        light += exp(-dx * dx / (slot * slot) * 2.4) * (0.25 + 0.75 * v) * (1.0 - smoothstep(h * 0.4, h * 1.1 + 8.0, at.up));
        if k == 0 {
            let half_h = (h + half_w * 2.0) * 0.5;
            cover = vz_cover(vz_box(vec2<f32>(dx, half_h - half_w * 2.0 - at.up), vec2<f32>(half_w, half_h), half_w));
            rel = clamp(at.up / max(h, 1.0), 0.0, 1.0);
        }
    }
    let c = vz_tone(vz_pitch(at.x / at.width));
    let glow = light * (0.46 + 0.1 * at.beat) * max(at.glow, 0.5);
    let out = vec4<f32>(c * glow * 0.8, min(glow * 0.3, 1.0)) * max(at.ink, 0.5);
    let core = vec4<f32>(vz_hot(c * mix(0.85, 1.0, rel), 0.04 + rel * rel * (0.1 + 0.3 * at.beat)), 1.0) * cover * 0.96 * at.ink;
    vz_spark = core * 0.5;
    return vz_over(out, core);
}
