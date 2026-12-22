// Three sheets of one liquid, each a moment behind the one in front and a
// little taller, drifting sideways against each other with the slow clock.
// Light lies along the front one's surface and sinks a little way in.
fn vz_style(at: VzAt) -> vec4<f32> {
    let flow = u.viz.music.w;
    let c = vz_tone(vz_pitch(at.x / at.width));
    var out = vec4<f32>(0.0);
    // The far ones first, each a step further along the ramp.
    let far = vz_height(at, 2, 0.9 * sin(flow * TAU / 40.0));
    let far_in = clamp((far.x * 1.22 + 3.0 - at.up) * u.viz.shape.w / sqrt(1.0 + far.y * far.y) + 0.5, 0.0, 1.0);
    let far_tone = vz_tone(vz_pitch(at.x / at.width) + 0.3);
    out = vz_over(out, vec4<f32>(far_tone, 1.0) * far_in * 0.26 * at.ink);
    let mid = vz_height(at, 1, -0.6 * sin(flow * TAU / 30.0 + 1.3));
    let mid_in = clamp((mid.x * 1.1 + 1.5 - at.up) * u.viz.shape.w / sqrt(1.0 + mid.y * mid.y) + 0.5, 0.0, 1.0);
    let mid_tone = vz_tone(vz_pitch(at.x / at.width) + 0.15);
    out = vz_over(out, vec4<f32>(mid_tone, 1.0) * mid_in * 0.34 * at.ink);

    let near = vz_height(at, 0, 0.0);
    // Across the surface, so the line keeps its width where it climbs.
    let d = (at.up - near.x) / sqrt(1.0 + near.y * near.y);
    let inside = clamp(0.5 - d * u.viz.shape.w, 0.0, 1.0);
    // A crest, which stands above the calm surface, is thin and lets all the light through.
    let calm = at.up - vz_height(at, CALM, 0.0).x;
    let depth = clamp(-calm / max(at.reach * 0.8, 1.0), 0.0, 1.0);
    let sunk = exp(min(calm, 0.0) / max(at.reach * 0.13, 3.0));
    // Bright under the surface, deep at the floor.
    var body = mix(c, c * 0.4, sqrt(depth));
    body += vz_hot(c, 0.35) * sunk * (0.2 + 0.18 * at.beat);
    out = vz_over(out, vec4<f32>(body, 1.0) * inside * mix(0.74, 0.5, depth) * at.ink);
    let line = clamp((0.85 - abs(d)) * u.viz.shape.w + 0.5, 0.0, 1.0) * smoothstep(0.0, 3.0, near.x);
    let lined = vec4<f32>(vz_hot(c, 0.45 + 0.3 * at.beat), 1.0) * line * 0.8 * min(at.ink * 1.5, 1.0);
    out = vz_over(out, lined);
    // The line, and the light that sinks in under it.
    vz_spark = lined + vec4<f32>(c, 1.0) * inside * (1.0 - lined.a) * sunk * 0.5;
    // Its light on what is above it: wide over the calm surface, close along the line.
    let halo = exp(-max(calm, 0.0) / (at.reach * (0.1 + 0.08 * at.beat) + 3.0)) * (0.15 + 0.12 * at.beat);
    let close = exp(-max(d, (at.up - near.x) * 0.3) / (3.0 + 2.0 * at.beat)) * 0.16;
    out += vec4<f32>(c * (halo + close) * (1.0 - inside) * at.glow, 0.0);
    return out;
}
