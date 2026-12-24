// The blurs MilkDrop presets read: each half the size of what it's made from,
// first across, then down. Weights fall off from the middle; every read is
// between two pixels, so it takes both.

@group(0) @binding(0) var<uniform> values: array<vec4<f32>, 123>; // see `Values` in `milk::shader`
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(12) var stopping: sampler;

struct Blurred {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) level: u32,
}

@vertex
fn vs_blur(@builtin(vertex_index) i: u32) -> Blurred {
    let corner = i % 3u;
    let uv = vec2(f32((corner << 1u) & 2u), f32(corner & 2u));
    return Blurred(vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv, i / 3u);
}

// One pixel on either side.
fn both(uv: vec2<f32>, way: vec2<f32>) -> vec3<f32> {
    let one = min(textureSampleLevel(picture, stopping, uv + way, 0.0).rgb, vec3(1.0));
    return one + min(textureSampleLevel(picture, stopping, uv - way, 0.0).rgb, vec3(1.0));
}

@fragment
fn fs_across(in: Blurred) -> @location(0) vec4<f32> {
    let pixel = vec2(1.0 / f32(textureDimensions(picture).x), 0.0);
    let color = both(in.uv, pixel * 0.97) * 7.8 + both(in.uv, pixel * 2.91) * 6.4 + both(in.uv, pixel * 4.77) * 3.1 + both(in.uv, pixel * 6.6);
    return vec4(color / 36.6, 1.0);
}

@fragment
fn fs_down(in: Blurred) -> @location(0) vec4<f32> {
    let pixel = vec2(0.0, 1.0 / f32(textureDimensions(picture).y));
    var color = (both(in.uv, pixel * 0.9) * 14.2 + both(in.uv, pixel * 2.49) * 4.1) / 36.6;
    let range = values[23u + in.level];
    if in.level == 0u {
        // Darker towards the edges, or what is there would run in from outside.
        let away = min(min(in.uv.x, in.uv.y), 1.0 - max(in.uv.x, in.uv.y));
        color *= 1.0 - range.z + range.z * clamp(sqrt(max(away, 0.0)) * 5.0, 0.0, 1.0);
    }
    return vec4(clamp(color, range.xxx, range.yyy), 1.0);
}
