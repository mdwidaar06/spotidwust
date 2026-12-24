// Any of the styles as light behind frosted glass: the same heights and the
// same colours, blurred, with no line or edge anywhere. It lies behind text, so
// it stays dim. The blur is worked out with the shape, not made afterwards, and
// costs less than the sharp styles do.

// How far inside a soft edge a pixel is, `d` px beyond its middle: 0..1.
fn vz_within(d: f32, soft: f32) -> f32 {
    return 1.0 - smoothstep(-soft, soft, d);
}

fn vz_style(at: VzAt) -> vec4<f32> {
    let form = u.viz.more.x;
    // How blurred: 1 all the way, near 0 almost sharp.
    let blur = u.viz.more.y;
    let least = 0.8 / u.viz.shape.w;
    let c = vz_tone(vz_pitch(at.x / at.width));
    // Low in the player bar the heights would run together with as soft an edge.
    let soft = max(at.reach * select(0.2, 0.13, at.reach < 100.0) * blur, least);
    let calm = max(vz_height(at, CALM, 0.0).x, 1.0);
    var inside = 0.0;
    var depth = 0.0;
    // How far the pixel is above the light, where its glow begins.
    var above = max(at.up - calm, 0.0);
    if form > 1.5 {
        // Round a middle line.
        let half_h = calm * 0.5;
        let off = abs(at.up - at.lift - at.reach * 0.5);
        inside = vz_within(off - half_h, soft);
        depth = clamp(off / max(half_h, 1.0), 0.0, 1.0) * 0.5;
        above = max(off - half_h, 0.0);
    } else if form > 0.5 {
        // Columns that run into one another. The nearest three reach the pixel.
        let slot = at.width / at.count;
        let i = floor(at.x / slot);
        for (var k = -1; k <= 1; k = k + 1) {
            let j = i + f32(k);
            if j < 0.0 || j > at.count - 1.0 {
                continue;
            }
            let away = abs(at.x - (j + 0.5) * slot);
            // The sharper, the rounder their tops.
            let half_w = slot * mix(0.36, 0.4, blur);
            let round = (half_w - sqrt(max(half_w * half_w - away * away, 0.0))) * (1.0 - blur);
            let h = at.lift + vz(0, i32(j)) * at.reach - round;
            inside += vz_within(away - half_w, max(slot * 0.45 * blur, least)) * vz_within(at.up - h, soft);
        }
        inside = min(inside, 1.0);
        depth = clamp(1.0 - at.up / calm, 0.0, 1.0);
    } else {
        inside = vz_within(at.up - calm, soft);
        depth = clamp(1.0 - at.up / calm, 0.0, 1.0);
    }
    var out = vec4<f32>(c * mix(1.1, mix(0.75, 0.4, blur), depth), 1.0) * inside * mix(1.0, 0.62, blur) * at.ink;
    // The glow over it. No beat lights it up: it fills the window, which would flash.
    let glow = exp(-above / (at.reach * 0.3)) * (1.0 - inside);
    out += vec4<f32>(c * glow * 0.22 * at.glow, 0.0);
    // Under the lens a part of it is let through as light.
    vz_spark = vec4<f32>(c, 1.0) * inside * 0.34;
    return out;
}
