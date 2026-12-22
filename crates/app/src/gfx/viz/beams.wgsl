// Light without edges: every pitch a soft beam that rises from the floor,
// running into the ones beside it, whiter at its heart where it's loud.
fn vz_style(at: VzAt) -> vec4<f32> {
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
