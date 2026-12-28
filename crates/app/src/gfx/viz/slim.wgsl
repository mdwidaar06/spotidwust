// Thin rounded strokes round the middle, as a voice message shows its sound:
// one plain colour each, no glow and no caps.
fn vz_style(at: VzAt) -> vec4<f32> {
    let slot = at.width / at.count;
    let i = clamp(floor(at.x / slot), 0.0, at.count - 1.0);
    let v = vz(0, i32(i));
    let half_w = clamp(slot * 0.2, 0.9, 3.0);
    let half_h = half_w + v * max(at.reach * 0.5 - half_w, 0.0);
    let off = vec2<f32>(at.x - (i + 0.5) * slot, at.up - at.lift - at.reach * 0.5);
    let c = vz_tone(vz_pitch((i + 0.5) / at.count));
    let out = vec4<f32>(c, 1.0) * vz_cover(vz_box(off, vec2<f32>(half_w, half_h), half_w)) * mix(0.5, 0.9, v) * mix(at.ink, 1.0, 0.3);
    vz_spark = out * 0.55;
    return out;
}
