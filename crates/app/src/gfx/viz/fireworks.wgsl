// Fireworks: every beat sets off a burst of sparks that fly out, sink and
// fade. Between the beats small quiet ones go off where the music stands high.
// A pixel only looks at the sparks in its own direction, never at all of them.

// How long a burst lasts, in seconds.
const LIFE: f32 = 1.4;
const SPARKS: f32 = 18.0;

fn vz_style(at: VzAt) -> vec4<f32> {
    let p = vec2<f32>(at.x, at.up);
    var light = vec3<f32>(0.0);
    var spark = vec3<f32>(0.0);
    let size = min(at.height * 0.7, at.width * 0.3);
    let thick = clamp(size * 0.012, 0.6, 2.4);
    for (var b = 0; b < 3; b = b + 1) {
        let shot = u.viz.more[b];
        let n = floor(shot / 8.0);
        let age = shot - n * 8.0;
        if age >= LIFE {
            continue;
        }
        let radius = size * (0.72 + 0.28 * vz_hash(n + 0.7));
        let middle = vec2<f32>(at.width * (0.14 + 0.72 * vz_hash(n * 1.7 + 0.3)), at.height * (0.48 + 0.24 * vz_hash(n * 2.3 + 5.0)));
        // Fast at first, then the air holds them.
        let out_by = radius * (1.0 - exp(-4.2 * age));
        let fall = radius * 0.2 * age * age;
        var rel = p - middle;
        if abs(rel.x) > radius + 8.0 || rel.y > radius + 8.0 || rel.y < -radius - fall * 1.5 - 8.0 {
            continue;
        }
        // Their paths bend down the further they have come.
        let far = min(length(rel) / max(out_by, 1.0), 1.2);
        rel.y += fall * far * far;
        let r = length(rel);
        if r > out_by + 8.0 {
            continue;
        }
        let fade = smoothstep(0.0, 0.05, age) * (1.0 - age / LIFE) * (1.0 - age / LIFE);
        let turn = atan2(rel.y, rel.x) / TAU * SPARKS;
        let own = floor(turn);
        // Its own sector and the one beside it on this side.
        let beside = select(-1.0, 1.0, turn - own > 0.5);
        var near_line = 0.0;
        var head = 0.0;
        for (var k = 0; k < 2; k = k + 1) {
            let i = own + f32(k) * beside;
            let which = n * 31.0 + (i + SPARKS) % SPARKS;
            let a = (i + 0.25 + 0.5 * vz_hash(which)) / SPARKS * TAU;
            let reach = out_by * (0.55 + 0.45 * vz_hash(which + 9.0));
            let dir = vec2<f32>(cos(a), sin(a));
            let along = clamp(dot(rel, dir), reach * min(0.3 + age * 0.5, 0.85), reach);
            let d = length(rel - dir * along);
            // The trail thins towards where it came from.
            near_line = max(near_line, exp(-d / thick) * (0.25 + 0.75 * along / max(reach, 1.0)));
            let to_head = length(rel - dir * reach);
            head = max(head, exp(-to_head * to_head / (thick * thick * 3.0)));
        }
        let c = vz_tone(vz_hash(n * 3.1 + 2.0));
        light += (c * (near_line * 0.95 + head * 0.5) + vec3<f32>(head * (0.35 + 0.4 * at.beat))) * fade;
        spark += vz_hot(c, 0.4) * head * fade;
        // A soft bloom as it opens.
        light += c * exp(-r * r / (radius * radius * 0.12)) * fade * fade * 0.16;
    }
    // The small ones: one to a cell, well inside it.
    let cell = max(at.width / max(round(at.width / max(at.height * 0.8, 36.0)), 1.0), 1.0);
    let i = floor(at.x / cell);
    let when = u.viz.music.w * 0.9 + vz_hash(i + 3.0);
    let cycle = floor(when);
    let t = when - cycle;
    let which = i * 57.0 + cycle % 512.0;
    let radius = min(cell, at.height) * 0.22;
    let middle = vec2<f32>((i + 0.3 + 0.4 * vz_hash(which)) * cell, at.height * (0.25 + 0.55 * vz_hash(which + 4.0)));
    var rel = p - middle;
    rel.y += radius * 0.5 * t * t;
    let r = length(rel);
    let h = vz(0, i32((i + 0.5) * cell / at.width * (at.count - 1.0)));
    let strong = smoothstep(0.08, 0.6, h) * smoothstep(0.0, 0.1, t) * (1.0 - t) * (1.0 - t);
    if strong > 0.004 && r < radius + 6.0 {
        let step_by = TAU / 9.0;
        let a = atan2(rel.y, rel.x) + vz_hash(which + 2.0);
        let off = vec2<f32>((a - (floor(a / step_by) + 0.5) * step_by) * r, r - radius * (1.0 - exp(-4.0 * t)));
        let dot_light = exp(-dot(off, off) / (thick * thick * 2.2));
        light += vz_tone(vz_pitch(middle.x / at.width)) * dot_light * strong * 1.1;
    }
    light *= max(at.ink, 0.5);
    let most = max(light.r, max(light.g, light.b));
    // Where bursts cross they don't wash out.
    light /= max(most, 1.0);
    vz_spark = vec4<f32>(spark, 1.0) * min(max(spark.r, max(spark.g, spark.b)), 1.0) * 0.5;
    return vec4<f32>(light, min(most, 1.0) * 0.55);
}
