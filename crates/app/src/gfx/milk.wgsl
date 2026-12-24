// MilkDrop pictures: `bend` moves the last picture, `paint` draws on it, and
// `show` puts the result on the screen. Beside a preset with shaders of its own
// that happens in two steps, `look` and `put`.

struct Uniforms {
    fade: vec4<f32>,            // what is left of the last picture, and whether it goes round at its edges
    echo: vec4<f32>,            // gamma; the echo's zoom, strength and which way it's turned
    tone: vec4<f32>,            // how much to brighten, darken, solarize, invert
    shade: array<vec4<f32>, 4>, // the tint of each corner of the screen: top left, top right, bottom left, bottom right
    step: vec4<f32>,            // `share`, `along` and `decay`, see `milk::show::Picture`
    places: array<vec4<f32>, 3>, // for each spot it's shown in: its size there and the radius of its corners, in pixels, and how much of it to show
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var going_round: sampler;
@group(0) @binding(3) var stopping: sampler;

// Light adds up to white and no further, which presets count on.
fn picture_at(uv: vec2<f32>) -> vec3<f32> {
    if u.fade.y > 0.5 {
        return min(textureSampleLevel(picture, going_round, uv, 0.0).rgb, vec3(1.0));
    }
    return min(textureSampleLevel(picture, stopping, uv, 0.0).rgb, vec3(1.0));
}

struct Bent {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

// One corner of the grid of 48 by 36, and where the frame moves it from.
@vertex
fn vs_bend(@builtin(vertex_index) i: u32, @location(0) source: vec4<f32>) -> Bent {
    let at = vec2(f32(i % 49u) / 24.0 - 1.0, f32(i / 49u) / 18.0 - 1.0);
    let still = vec2(at.x * 0.5 + 0.5, 0.5 - at.y * 0.5);
    // Part of a turn is less than that part of the way straight there.
    let share = u.step.x;
    return Bent(vec4(at, 0.0, 1.0), still + (source.xy - still) * share - source.zw * (share * (1.0 - share) * 0.5));
}

@fragment
fn fs_bend(in: Bent) -> @location(0) vec4<f32> {
    // A little darker still, or faint trails would never go.
    let less = select(0.0, 0.0005 * u.step.x, u.fade.x < 0.9999);
    return vec4(max(picture_at(in.uv) * u.fade.x - less, vec3(0.0)), 1.0);
}

struct Paint {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) kind: vec2<f32>, // `edge` and `glow`, see `milk::draw::Vertex`
}

@vertex
fn vs_paint(@location(0) now: vec4<f32>, @location(1) color: vec4<f32>, @location(2) kind: vec2<f32>, @location(3) before: vec4<f32>) -> Paint {
    // On its way from where it was a frame ago, unless it jumped.
    let back = (before - now) * (1.0 - u.step.y) * (1.0 - smoothstep(0.15, 0.35, distance(before.xy, now.xy)));
    return Paint(vec4(now.xy + back.xy, 0.0, 1.0), now.zw + back.zw, color, kind);
}

@fragment
fn fs_paint(in: Paint) -> @location(0) vec4<f32> {
    var color = clamp(in.color, vec4(0.0), vec4(1.0));
    let glow = in.kind.y;
    if in.kind.x < -0.5 {
        color = vec4(color.rgb * picture_at(in.uv), color.a);
    } else if in.kind.x > 0.0 {
        color.a *= clamp(in.kind.x + 0.5 - length(in.uv), 0.0, 1.0);
    }
    // A share of it, such that the pictures of one frame add up to all of it:
    // less of what is there shows through, and so much less light has to be new.
    let through = 1.0 - color.a * (1.0 - glow);
    let now = pow(through, u.step.x);
    let left = 1.0 - through * u.step.z;
    let light = select(u.step.x, (1.0 - now * u.fade.x) / left, left > 0.001);
    return vec4(color.rgb * color.a * light, 1.0 - now);
}

struct Shown {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) spot: u32,
}

// One triangle over everything.
@vertex
fn vs_show(@builtin(vertex_index) i: u32, @builtin(instance_index) spot: u32) -> Shown {
    let uv = vec2(f32((i << 1u) & 2u), f32(i & 2u));
    return Shown(vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv, spot);
}

// The picture's last changes before it's shown.
fn finished(uv: vec2<f32>) -> vec3<f32> {
    var color = picture_at(uv);
    if u.echo.z > 0.001 {
        let turn = vec2(select(1.0, -1.0, u.echo.w % 2.0 > 0.5), select(1.0, -1.0, u.echo.w > 1.5));
        let echo = textureSampleLevel(picture, going_round, (uv - 0.5) * turn / u.echo.y + 0.5, 0.0).rgb;
        color = mix(color, min(echo, vec3(1.0)), u.echo.z);
    }
    let shade = mix(mix(u.shade[0], u.shade[1], uv.x), mix(u.shade[2], u.shade[3], uv.x), uv.y).rgb;
    color = clamp(color * u.echo.x * shade, vec3(0.0), vec3(1.0));
    color = mix(color, sqrt(color), u.tone.x);
    color = mix(color, color * color, u.tone.y);
    color = mix(color, color * (1.0 - color) * 4.0, u.tone.z);
    return mix(color, 1.0 - color, u.tone.w);
}

// Cuts the corners off.
fn framed(plain: vec3<f32>, in: Shown) -> vec4<f32> {
    let place = u.places[in.spot];
    var color = plain;
    // A grain too fine to see keeps dark slopes from showing steps.
    color += (fract(52.9829189 * fract(dot(in.position.xy, vec2(0.06711056, 0.00583715)))) - 0.5) / 255.0;
    if in.spot < 2u {
        // Behind the app: the brighter, the more it's held back, so that white text can be read on white.
        color /= 1.0 + 0.7 * dot(color, vec3(0.2126, 0.7152, 0.0722));
    }
    let away = abs(in.uv - 0.5) * place.xy - place.xy * 0.5 + place.z;
    let cover = clamp(place.z + 0.5 - length(max(away, vec2(0.0))) - min(max(away.x, away.y), 0.0), 0.0, 1.0);
    return vec4(color, 1.0) * cover * place.w;
}

@fragment
fn fs_show(in: Shown) -> @location(0) vec4<f32> {
    return framed(finished(in.uv), in);
}

@fragment
fn fs_look(in: Shown) -> @location(0) vec4<f32> {
    return vec4(finished(in.uv), 1.0);
}

// A finished picture as it is.
@fragment
fn fs_plain(in: Shown) -> @location(0) vec4<f32> {
    return vec4(textureSampleLevel(picture, stopping, in.uv, 0.0).rgb, 1.0);
}

@fragment
fn fs_put(in: Shown) -> @location(0) vec4<f32> {
    return framed(textureSampleLevel(picture, stopping, in.uv, 0.0).rgb, in);
}
