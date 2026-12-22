// Square bars, side by side and even, each under the thin line of its peak. No glow.
fn vz_style(at: VzAt) -> vec4<f32> {
    let slot = at.width / at.count;
    let half_w = max(slot - clamp(slot * 0.16, 1.0, 4.0), 1.0) * 0.5;
    let i = clamp(floor(at.x / slot), 0.0, at.count - 1.0);
    let h = at.lift + vz(0, i32(i)) * at.reach;
    let across = clamp((half_w - abs(at.x - (i + 0.5) * slot)) * u.viz.shape.w + 0.5, 0.0, 1.0);
    let c = vz_tone(vz_pitch((i + 0.5) / at.count));
    let rel = clamp(at.up / max(h, 1.0), 0.0, 1.0);
    let edge = smoothstep(h - 2.5, h - 1.0, at.up);
    let body = vz_hot(c * mix(0.55, 1.0, rel), edge * (0.2 + 0.4 * at.beat));
    var out = vec4<f32>(body, 1.0) * across * clamp((h - at.up) * u.viz.shape.w + 0.5, 0.0, 1.0) * 0.9 * at.ink;
    let peak = at.lift + vz(1, i32(i)) * at.reach;
    let cap = clamp((1.0 - abs(at.up - peak - 3.0)) * u.viz.shape.w + 0.5, 0.0, 1.0) * step(h + 1.5, peak);
    out = vz_over(out, vec4<f32>(vz_hot(c, 0.45), 1.0) * across * cap * 0.7 * at.ink);
    vz_spark = vec4<f32>(vz_hot(c, 0.3), 1.0) * across * max(cap, (0.1 + 0.3 * rel * rel + 0.4 * edge) * clamp((h - at.up) * u.viz.shape.w + 0.5, 0.0, 1.0)) * 0.7;
    return out;
}
