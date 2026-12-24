// A calm field of glowing dots, one to a cell of a loose grid. Each has a
// pitch, by where it lies from left to right, and rises and swells with it
// while it drifts about. None reaches further than the cells beside its own.

fn vz_style(at: VzAt) -> vec4<f32> {
    let cols = clamp(round(sqrt(at.count * at.width / max(at.height, 1.0))), 2.0, at.count);
    let rows = max(round(at.count / cols), 1.0);
    let cell = vec2<f32>(at.width / cols, at.height / rows);
    let p = vec2<f32>(at.x, at.up) / cell;
    let own = floor(p);
    // What a dot's size is measured by: no larger in a cell that is long.
    let unit = min(min(cell.x, cell.y), 90.0);
    let time = u.viz.music.w;
    var light = vec3<f32>(0.0);
    var spark = vec3<f32>(0.0);
    var solid = 0.0;
    for (var ky = -1; ky <= 1; ky = ky + 1) {
        for (var kx = -1; kx <= 1; kx = kx + 1) {
            let g = own + vec2<f32>(f32(kx), f32(ky));
            if g.x < 0.0 || g.y < 0.0 || g.x >= cols || g.y >= rows {
                continue;
            }
            let n = g.y * 71.0 + g.x + 1.0;
            let a = vz_hash(n);
            let b = vz_hash(n + 40.0);
            // Where it rests, and how it drifts: each at a pace of its own.
            var c = g + vec2<f32>(0.15 + 0.7 * a, 0.1 + 0.6 * b);
            c += 0.17 * vec2<f32>(sin(time * (0.35 + 0.4 * b) + a * TAU), cos(time * (0.3 + 0.35 * a) + b * TAU));
            // Further than it can ever shine from here: not worth its height.
            let rest = (p - c) * cell;
            if abs(rest.x) > unit * 0.62 {
                continue;
            }
            let pitch = vz_pitch((g.x + (g.y + 0.5) / rows) / cols);
            let v = vz(0, i32(pitch * (at.count - 1.0)));
            let off = (p - c - vec2<f32>(0.0, v * 0.45)) * cell;
            let far = unit * (0.22 + 0.4 * v);
            let d2 = dot(off, off);
            if d2 >= far * far {
                continue;
            }
            let d = sqrt(d2);
            let core = max(unit * (0.035 + 0.11 * v) * (0.7 + 0.6 * a), 1.1);
            let disc = vz_cover(d - core);
            let soft = 1.0 - d2 / (far * far);
            let tone = vz_tone(pitch * 0.85 + 0.15 * b);
            let lit = 0.28 + 0.72 * smoothstep(0.0, 0.7, v);
            light += tone * soft * soft * soft * lit * (0.3 + 0.12 * at.beat) * at.glow * (1.0 - disc);
            light += vz_hot(tone, v * (0.2 + 0.4 * at.beat)) * disc * lit;
            solid = max(solid, disc * lit);
            spark = max(spark, tone * disc * v);
        }
    }
    light /= max(max(light.r, max(light.g, light.b)), 1.0);
    vz_spark = vec4<f32>(spark, max(spark.r, max(spark.g, spark.b))) * 0.5;
    return vec4<f32>(light, solid * 0.9) * max(at.ink, 0.5);
}
