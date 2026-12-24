// A tube of light round a middle line that swells both ways: bright along
// its core and its two edges, the ramp running through it from end to end.
fn vz_style(at: VzAt) -> vec4<f32> {
    let across = at.x / at.width;
    let c = vz_tone(across);
    let h = vz_height(at, 0, 0.0);
    let half_h = 1.2 * vz_taper(at) + (h.x - at.lift * vz_taper(at)) * 0.5;
    let middle = at.lift + at.reach * 0.5;
    let slope = h.y * 0.5;
    let d = (abs(at.up - middle) - half_h) / sqrt(1.0 + slope * slope);
    let inside = clamp(0.5 - d * u.viz.shape.w, 0.0, 1.0);
    // Round like a tube: lightest along the middle.
    let round = 1.0 - clamp(abs(at.up - middle) / max(half_h, 1.0), 0.0, 1.0);
    var out = vec4<f32>(mix(c * 0.7, vz_hot(c, 0.25), round * round), 1.0) * inside * (0.34 + 0.3 * round) * at.ink;
    let line = clamp((0.8 - abs(d)) * u.viz.shape.w + 0.5, 0.0, 1.0);
    let lined = vec4<f32>(vz_hot(c, 0.45 + 0.3 * at.beat), 1.0) * line * 0.8;
    out = vz_over(out, lined);
    vz_spark = lined + vec4<f32>(c, 1.0) * inside * (1.0 - lined.a) * (0.12 + 0.3 * round * round);
    // Half of it by the calm layer, so that it runs on past a steep edge.
    let calm = abs(at.up - middle) - (vz_height(at, CALM, 0.0).x - at.lift * vz_taper(at)) * 0.5;
    let halo = exp(-(0.5 * max(d, 0.0) + 0.5 * max(calm, 0.0)) / (at.reach * (0.1 + 0.08 * at.beat) + 2.0)) * (1.0 - inside);
    out += vec4<f32>(c * halo * at.glow * (0.2 + 0.12 * at.beat), 0.0);
    return out;
}
