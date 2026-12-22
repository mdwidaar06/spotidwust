// A visualiser by itself: one quad over the part of its box where something
// shows, every pixel worked out by `viz.wgsl`, whose text comes before this.

struct Uniforms {
    // The box handed to the renderer, in logical px: x, y, width, height.
    rect: vec4<f32>,
    // The window's scale factor.
    frame: vec4<f32>,
    viz: Viz,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

struct VsOut {
    @builtin(position) position: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VsOut {
    // The renderer's viewport is the box. The quad is the lit part of it only,
    // so the rest of a large box costs the graphics card nothing.
    let corner = vec2<f32>(f32(index & 1u), f32((index >> 1u) & 1u));
    let at = mix(u.viz.lit.xy, u.viz.lit.zw, corner);
    let inside = (at - u.rect.xy) / max(u.rect.zw, vec2<f32>(1.0));
    var out: VsOut;
    out.position = vec4<f32>(inside.x * 2.0 - 1.0, 1.0 - inside.y * 2.0, 0.0, 1.0);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return viz_light(in.position.xy / u.frame.x);
}
