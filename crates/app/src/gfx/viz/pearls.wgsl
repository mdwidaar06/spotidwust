// A row of small round dots through the middle. Each grows a little with its
// pitch and is fainter while it's small. No glow.
fn vz_style(at: VzAt) -> vec4<f32> {
    let slot = at.width / at.count;
    let i = clamp(floor(at.x / slot), 0.0, at.count - 1.0);
    let v = vz(0, i32(i));
    let r = mix(min(slot * 0.13, 2.0), min(slot * 0.44, at.reach * 0.5), v);
    let off = vec2<f32>(at.x - (i + 0.5) * slot, at.up - at.lift - at.reach * 0.5);
    let c = vz_tone(vz_pitch((i + 0.5) / at.count));
    let out = vec4<f32>(vz_hot(c, 0.12 * v), 1.0) * vz_cover(length(off) - r) * mix(0.45, 0.95, v) * mix(at.ink, 1.0, 0.3);
    vz_spark = out * 0.6;
    return out;
}
