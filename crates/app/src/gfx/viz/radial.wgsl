// Bars round a ring, the bass at the top and the pitch rising down both
// sides, round a faint disc of light that swells with the bass.
fn vz_style(at: VzAt) -> vec4<f32> {
    let span = u.viz.more.x;
    let inner = u.viz.more.y;
    let rel = vec2<f32>(at.x - u.viz.more.z, at.height - at.up - u.viz.more.w);
    let r = length(rel);
    // From the top, clockwise: -span..span.
    let angle = atan2(rel.x, -rel.y);
    let s = clamp(angle / span, -0.9999, 0.9999) * at.count;
    let i = floor(s);
    let half_w = clamp(inner * span / at.count * 0.34, 0.8, 5.0);
    let wide = max(half_w * 2.2, 4.0) * (1.0 + 0.6 * at.beat);
    var cover = 0.0;
    var along = 0.0;
    var tip = 0.0;
    var glow = 0.0;
    var c = vec3<f32>(0.0);
    for (var k = -1; k <= 1; k = k + 1) {
        let j = i + f32(k);
        if j < -at.count || j > at.count - 1.0 {
            continue;
        }
        // The two halves mirror each other.
        let band = select(j, -j - 1.0, j < 0.0);
        let h = at.lift + vz(0, i32(band)) * at.reach;
        let a = (j + 0.5) / at.count * span;
        let dir = vec2<f32>(sin(a), -cos(a));
        let out_by = dot(rel, dir);
        let side = dot(rel, vec2<f32>(-dir.y, dir.x));
        let sd = vz_box(vec2<f32>(side, out_by - inner - h * 0.5), vec2<f32>(half_w, h * 0.5), half_w);
        if k == 0 {
            cover = vz_cover(sd);
            along = clamp((out_by - inner) / max(h, 1.0), 0.0, 1.0);
            tip = smoothstep(h - half_w * 3.0, h, out_by - inner);
            c = vz_tone(band / max(at.count - 1.0, 1.0));
        }
        glow = max(glow, exp(-(max(sd, 0.0) + max(inner + h - out_by, 0.0) * 0.3) / wide) * vz_beside(s - j - 0.5));
    }
    var out = vec4<f32>(vz_hot(c * mix(0.74, 1.0, along), tip * (0.16 + 0.4 * at.beat)), 1.0) * cover * mix(0.88, 0.97, along) * at.ink;
    out += vec4<f32>(c * glow * (1.0 - cover) * at.glow * (0.13 + 0.17 * at.beat), 0.0);
    // The disc in the middle, and the fine ring the bars stand on.
    let bass = u.viz.music.y;
    let disc = exp(-r * r / (inner * inner * (0.28 + 0.3 * bass))) * (0.05 + 0.13 * bass);
    let ring = clamp((0.6 - abs(r - inner + 3.0)) * u.viz.shape.w + 0.5, 0.0, 1.0) * 0.22;
    out += vec4<f32>(vz_tone(0.0) * (disc + ring) * step(r, inner), 0.0);
    return out;
}
