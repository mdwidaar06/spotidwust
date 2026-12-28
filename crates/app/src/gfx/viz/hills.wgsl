// Three soft hills one behind the other, flat and without a line or a glow.
// They drift against each other with the slow clock and thin out to the floor.
fn vz_hill(at: VzAt, shift: f32, tall: f32, tone: f32, solid: f32) -> vec4<f32> {
    let h = vz_height(at, CALM, shift);
    let top = h.x * tall;
    let inside = clamp((top - at.up) * u.viz.shape.w / sqrt(1.0 + h.y * h.y * tall * tall) + 0.5, 0.0, 1.0);
    let foot = smoothstep(-0.25, 1.0, at.up / max(top, 1.0));
    return vec4<f32>(vz_tone(vz_pitch(at.x / at.width) * 0.6 + tone), 1.0) * inside * solid * foot * at.ink;
}

fn vz_style(at: VzAt) -> vec4<f32> {
    let flow = u.viz.music.w;
    var out = vz_hill(at, 2.6 + 0.8 * sin(flow * TAU / 60.0), 1.12, 0.4, 0.3);
    out = vz_over(out, vz_hill(at, -2.2 + 0.8 * sin(flow * TAU / 45.0 + 2.0), 0.9, 0.2, 0.42));
    out = vz_over(out, vz_hill(at, 0.0, 0.66, 0.0, 0.62));
    vz_spark = out * 0.45;
    return out;
}
