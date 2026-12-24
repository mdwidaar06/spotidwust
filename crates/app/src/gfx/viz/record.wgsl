// A record that turns slowly, fine grooves and a coloured label, with bars
// round its edge: the bass at the top and the pitch rising down both sides.
// Over a wide strip it is the top of a large one rising out of the floor.
fn vz_style(at: VzAt) -> vec4<f32> {
    let span = u.viz.more.x;
    let inner = u.viz.more.y;
    let rel = vec2<f32>(at.x - u.viz.more.z, at.height - at.up - u.viz.more.w);
    let r = length(rel);
    // From the top, clockwise: -span..span.
    let angle = atan2(rel.x, -rel.y);
    let s = clamp(angle / span, -0.9999, 0.9999) * at.count;
    let i = floor(s);
    let half_w = clamp(inner * span / at.count * 0.3, 0.7, 5.0);
    let wide = max(half_w * 2.2, 3.0) * (1.0 + 0.6 * at.beat);
    // The bars stand a little off the disc.
    let foot = inner + 2.5;
    var out = vec4<f32>(0.0);
    if r > inner - 1.0 {
        var cover = 0.0;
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
            let sd = vz_box(vec2<f32>(side, out_by - foot - h * 0.5), vec2<f32>(half_w, h * 0.5), half_w);
            if k == 0 {
                cover = vz_cover(sd);
                tip = smoothstep(h - half_w * 3.0, h, out_by - foot);
                c = vz_tone(band / max(at.count - 1.0, 1.0));
            }
            glow = max(glow, exp(-(max(sd, 0.0) + max(foot + h - out_by, 0.0) * 0.3) / wide) * vz_beside(s - j - 0.5));
        }
        out = vec4<f32>(vz_hot(c, tip * (0.16 + 0.4 * at.beat)), 1.0) * cover * 0.94 * at.ink;
        out += vec4<f32>(c * glow * (1.0 - cover) * at.glow * (0.12 + 0.16 * at.beat), 0.0);
        vz_spark = vec4<f32>(vz_hot(c, 0.3), 1.0) * cover * tip * 0.6;
    }
    let disc = vz_cover(r - inner);
    if disc <= 0.0 {
        return out;
    }
    // How far the middle lies under the floor, and so where the label ends:
    // it shows in either case.
    let under = max(u.viz.more.w - at.height, 0.0);
    let label = under + (inner - under) * 0.4;
    let turn = u.viz.music.w * TAU / 9.0;
    let a = angle - turn;
    // Black, with grooves, and the light lying across them as it turns.
    let pitch = max((inner - label) / 14.0, 3.2);
    let groove = 0.5 + 0.5 * cos(r * TAU / pitch);
    let across = cos(a);
    let sheen = across * across * across * across;
    let rim = clamp((1.2 - abs(r - inner + 1.5)) * u.viz.shape.w + 0.5, 0.0, 1.0);
    let tone = vz_tone(0.5);
    var body = vec3<f32>(0.035) + tone * (0.03 + 0.07 * groove + sheen * (0.12 + 0.14 * groove) + rim * 0.35);
    // A track's gap now and then catches more of it.
    body += tone * 0.14 * sheen * smoothstep(0.9, 1.0, cos((r - label) * TAU / (pitch * 4.6)));
    var face = vec4<f32>(body, 1.0) * 0.82;
    // The label: two shades that turn, a ring printed on it and a mark.
    let on_label = vz_cover(r - label);
    if on_label > 0.0 {
        var paint = mix(vz_tone(0.0), vz_tone(1.0), 0.5 + 0.5 * sin(a)) * 0.82;
        let printed = clamp((0.8 - abs(r - label * 0.82)) * u.viz.shape.w + 0.5, 0.0, 1.0);
        paint = mix(paint, vec3<f32>(1.0), printed * 0.3);
        // A bar of print, off to one side of the middle.
        let spot = vec2<f32>(sin(a), cos(a)) * r - vec2<f32>(0.0, under + (label - under) * 0.55);
        let mark = vz_cover(vz_box(spot, vec2<f32>((label - under) * 0.32, (label - under) * 0.09), 1.0));
        paint = mix(paint, vec3<f32>(1.0), mark * 0.6);
        let hole = vz_cover(r - max(inner * 0.035, 1.5));
        face = mix(face, vec4<f32>(paint * (1.0 - hole), 1.0) * (0.96 - 0.5 * hole), on_label);
    }
    return vz_over(out, face * disc * max(at.ink, 0.5));
}
