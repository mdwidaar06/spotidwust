// Rounded bars, solid from foot to tip, each under the thin line of its peak,
// with a little glow round the tip. Mirrored, they stand on a floor that shows
// them again.
fn vz_style(at_in: VzAt) -> vec4<f32> {
    let mirrored = u.viz.shape.x > 1.5;
    var at = at_in;
    var faint = 1.0;
    if mirrored {
        // The floor lies a quarter up; under it everything is seen again, half
        // as high and fading with the depth.
        let floor_up = at.height * 0.26;
        if at.up < floor_up {
            let depth = floor_up - at.up;
            let left = 1.0 - depth / floor_up;
            faint = 0.42 * left * left;
            at.up = depth * 2.0;
        } else {
            at.up = at.up - floor_up;
        }
    }
    let slot = at.width / at.count;
    let half_w = max(slot - clamp(slot * 0.26, 1.5, 7.0), 1.0) * 0.5;
    let i = clamp(floor(at.x / slot), 0.0, at.count - 1.0);
    let wide = max(slot * 0.55, 4.0) * (1.0 + 0.6 * at.beat);
    var cover = 0.0;
    var rel = 0.0;
    var tip = 0.0;
    var glow = 0.0;
    var cap = 0.0;
    for (var k = -1; k <= 1; k = k + 1) {
        let j = i + f32(k);
        if j < 0.0 || j > at.count - 1.0 {
            continue;
        }
        let h = at.lift + vz(0, i32(j)) * at.reach;
        // A pill that runs on under the floor.
        let half_h = (h + half_w * 2.0) * 0.5;
        let sd = vz_box(vec2<f32>(at.x - (j + 0.5) * slot, half_h - half_w * 2.0 - at.up), vec2<f32>(half_w, half_h), half_w);
        if k == 0 {
            cover = vz_cover(sd);
            rel = clamp(at.up / max(h, 1.0), 0.0, 1.0);
            tip = smoothstep(h - half_w * 3.0, h, at.up);
            // The peak's line floats a little above, once the bar has sunk away from it.
            let peak = at.lift + vz(1, i32(j)) * at.reach;
            let across = clamp((half_w - abs(at.x - (j + 0.5) * slot)) * u.viz.shape.w + 0.5, 0.0, 1.0);
            cap = clamp((1.0 - abs(at.up - peak - 3.5)) * u.viz.shape.w + 0.5, 0.0, 1.0) * across * step(h + 2.5, peak);
        }
        // The glow belongs to the tips: there is little of it down between the bars.
        glow = max(glow, exp(-(max(sd, 0.0) + max(h - at.up, 0.0) * 0.35) / wide) * vz_beside(at.x / slot - j - 0.5));
    }
    let c = vz_tone(vz_pitch((i + 0.5) / at.count));
    let body = vz_hot(c * mix(0.74, 1.0, rel), tip * (0.16 + 0.4 * at.beat));
    var out = vec4<f32>(body, 1.0) * cover * mix(0.9, 0.98, rel) * at.ink;
    out = vz_over(out, vec4<f32>(vz_hot(c, 0.25), 1.0) * cap * 0.55 * at.ink);
    vz_spark = vec4<f32>(vz_hot(c, 0.25 + 0.4 * at.beat), 1.0) * max(cover * (0.08 + 0.6 * tip * tip * tip), cap * 0.6) * faint;
    out += vec4<f32>(c * glow * (1.0 - cover) * at.glow * (0.13 + 0.17 * at.beat), 0.0);
    if mirrored {
        // The floor itself catches a little light.
        let line = clamp((0.6 - abs(at_in.up - at.height * 0.26)) * u.viz.shape.w + 0.5, 0.0, 1.0);
        out = out * faint + vec4<f32>(c * line * 0.16 * select(0.0, 1.0, faint > 0.99), 0.0);
    }
    return out;
}
