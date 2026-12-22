// Spotidwid's big cover: a few textured cards in a small 3-D scene.
//
// One triangle covers the element; every pixel casts a ray from the eye
// through the screen plane and intersects each card's plane, so turned,
// tilted and cube-mounted covers come out in true perspective, with
// rounded corners antialiased in the card's own units. Underneath go a soft
// shadow (the cards' outlines, softened) and, for the Tilted style, a
// reflection in the floor that fades out below the cards.
//
// All geometry is in cover widths: the resting cover is 1 x 1 at the
// origin of the screen plane (z = 0), x right, y down, z away from the eye,
// which sits `focal` in front of it.

struct Card {
    // Centre (xyz) and opacity (w).
    center: vec4<f32>,
    // The left-to-right edge as a vector (xyz), extra blur in mip levels (w).
    u: vec4<f32>,
    // The top-to-bottom edge (xyz), texture slot (w; below 0: no picture).
    v: vec4<f32>,
    // Picture crop: uv scale (xy) and offset (zw), so pictures fill the card.
    uv: vec4<f32>,
    // Brightness, reflection strength, gloss, facing the eye (1) or not (0).
    look: vec4<f32>,
    // The outline on the screen plane (for the shadow, and to skip pixels
    // it can't touch): corners 0 and 1, 2 and 3. Then its reflection's.
    outline_a: vec4<f32>,
    outline_b: vec4<f32>,
    mirror_a: vec4<f32>,
    mirror_b: vec4<f32>,
};

struct Uniforms {
    // The element in logical px: x, y, width, height.
    area: vec4<f32>,
    // Where the screen plane's origin is (xy) and how long one cover width
    // is (zw), as fractions of the element's size.
    stage: vec4<f32>,
    // Focal length, scale factor, number of cards, corner radius (cover widths).
    camera: vec4<f32>,
    // Floor y, reflection fade length, shadow strength, shadow softness.
    floor: vec4<f32>,
    // Shadow offset down (x); the left and right end of the scene's room (yz),
    // and how far before them the shadow starts to go (w).
    extra: vec4<f32>,
    // A card without a picture yet: the placeholder well (premultiplied).
    well: vec4<f32>,
    cards: array<Card, 6>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var pictures: sampler;
@group(0) @binding(2) var t0: texture_2d<f32>;
@group(0) @binding(3) var t1: texture_2d<f32>;
@group(0) @binding(4) var t2: texture_2d<f32>;
@group(0) @binding(5) var t3: texture_2d<f32>;

struct VsOut {
    @builtin(position) position: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VsOut {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: VsOut;
    out.position = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

// A framebuffer pixel to a point on the screen plane.
fn stage_point(px: vec2<f32>) -> vec2<f32> {
    let n = (px / u.camera.y - u.area.xy) / u.area.zw;
    return (n - u.stage.xy) / u.stage.zw;
}

struct Hit {
    // Position on the card, -0.5..0.5 inside it.
    ab: vec2<f32>,
    // The point in the scene.
    p: vec3<f32>,
    ok: bool,
};

// Where the ray through `s` meets a card (or its mirror image in the floor).
fn hit(c: Card, s: vec2<f32>, mirror: bool) -> Hit {
    let focal = u.camera.x;
    let eye = vec3<f32>(0.0, 0.0, -focal);
    let dir = vec3<f32>(s, focal);
    var center = c.center.xyz;
    var a = c.u.xyz;
    var b = c.v.xyz;
    if mirror {
        center.y = 2.0 * u.floor.x - center.y;
        a.y = -a.y;
        b.y = -b.y;
    }
    let n = cross(a, b);
    let denom = dot(dir, n);
    var out: Hit;
    out.ok = false;
    if abs(denom) < 1e-7 {
        return out;
    }
    let t = dot(center - eye, n) / denom;
    let p = eye + dir * t;
    let l = p - center;
    out.ab = vec2<f32>(dot(l, a) / dot(a, a), dot(l, b) / dot(b, b));
    out.p = p;
    out.ok = t > 0.0;
    return out;
}

// Signed distance to the rounded card outline, in card units.
fn rounded(ab: vec2<f32>, r: f32) -> f32 {
    let q = abs(ab) - vec2<f32>(0.5 - r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn picture(slot: i32, uv: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>) -> vec4<f32> {
    switch slot {
        case 0: { return textureSampleGrad(t0, pictures, uv, gx, gy); }
        case 1: { return textureSampleGrad(t1, pictures, uv, gx, gy); }
        case 2: { return textureSampleGrad(t2, pictures, uv, gx, gy); }
        case 3: { return textureSampleGrad(t3, pictures, uv, gx, gy); }
        default: { return vec4<f32>(-1.0); }
    }
}

// Whether `s` is near the box around an outline's corners.
fn near(s: vec2<f32>, a: vec4<f32>, b: vec4<f32>, pad: f32) -> bool {
    let lo = min(min(a.xy, a.zw), min(b.xy, b.zw)) - vec2<f32>(pad);
    let hi = max(max(a.xy, a.zw), max(b.xy, b.zw)) + vec2<f32>(pad);
    return all(s >= lo) && all(s <= hi);
}

// One card (or its reflection) at this pixel, premultiplied.
fn card(i: u32, s: vec2<f32>, sx: vec2<f32>, sy: vec2<f32>, mirror: bool) -> vec4<f32> {
    let c = u.cards[i];
    // Most of the element is nowhere near this card: skip the ray casts.
    let pad = 2.0 * max(length(sx), length(sy));
    if (mirror && !near(s, c.mirror_a, c.mirror_b, pad)) || (!mirror && !near(s, c.outline_a, c.outline_b, pad)) {
        return vec4<f32>(0.0);
    }
    let h = hit(c, s, mirror);
    if !h.ok {
        return vec4<f32>(0.0);
    }
    // The card's coordinates one pixel across and down, for antialiasing
    // and the texture's level of detail.
    let gx = hit(c, s + sx, mirror).ab - h.ab;
    let gy = hit(c, s + sy, mirror).ab - h.ab;
    let fw = max(abs(gx.x) + abs(gy.x), abs(gx.y) + abs(gy.y));
    let coverage = clamp(0.5 - rounded(h.ab, u.camera.w) / max(fw, 1e-6), 0.0, 1.0);
    if coverage <= 0.0 {
        return vec4<f32>(0.0);
    }
    let blur = exp2(c.u.w);
    let uv = (h.ab + 0.5) * c.uv.xy + c.uv.zw;
    var col = picture(i32(c.v.w), uv, gx * c.uv.xy * blur, gy * c.uv.xy * blur);
    if col.a < -0.5 {
        col = u.well;
    } else {
        col = vec4<f32>(col.rgb * col.a, col.a);
    }
    // Lit by angle, and a little darker the farther back.
    let fog = 1.0 - 0.22 * clamp(h.p.z / 1.4, 0.0, 1.0);
    var rgb = col.rgb * c.look.x * fog;
    var alpha = coverage * c.center.w;
    if mirror {
        let below = h.p.y - u.floor.x;
        let fade = clamp(1.0 - below / u.floor.y, 0.0, 1.0);
        alpha *= fade * fade * c.look.y * select(0.0, 1.0, below > 0.0);
    } else {
        // A soft sheen across the top-left, like glossy print under glass.
        let g = c.look.z * pow(clamp(0.95 - (h.ab.y + 0.5) * 1.25 - h.ab.x * 0.55, 0.0, 1.0), 2.0);
        rgb = rgb + (vec3<f32>(col.a) - rgb) * g;
    }
    return vec4<f32>(rgb, col.a) * alpha;
}

fn edge(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-8), 0.0, 1.0);
    return length(pa - ba * h);
}

fn side(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let e = b - a;
    let q = p - a;
    return e.x * q.y - e.y * q.x;
}

// Signed distance to a convex quadrilateral (either winding).
fn outline(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>, c: vec2<f32>, d: vec2<f32>) -> f32 {
    let dist = min(min(edge(p, a, b), edge(p, b, c)), min(edge(p, c, d), edge(p, d, a)));
    let s0 = side(p, a, b);
    let s1 = side(p, b, c);
    let s2 = side(p, c, d);
    let s3 = side(p, d, a);
    let inside = (s0 >= 0.0 && s1 >= 0.0 && s2 >= 0.0 && s3 >= 0.0) || (s0 <= 0.0 && s1 <= 0.0 && s2 <= 0.0 && s3 <= 0.0);
    return select(dist, -dist, inside);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let s = stage_point(in.position.xy);
    let sx = stage_point(in.position.xy + vec2<f32>(1.0, 0.0)) - s;
    let sy = stage_point(in.position.xy + vec2<f32>(0.0, 1.0)) - s;
    let count = min(u32(u.camera.z), 6u);

    // The shadow: each card's outline, moved down and softened.
    var shadow = 0.0;
    if u.floor.z > 0.0 {
        let q = s - vec2<f32>(0.0, u.extra.x);
        let soft = u.floor.w;
        for (var i = 0u; i < count; i++) {
            let c = u.cards[i];
            let d = outline(q, c.outline_a.xy, c.outline_a.zw, c.outline_b.xy, c.outline_b.zw);
            let k = (1.0 - smoothstep(-soft, soft * 2.4, d)) * u.floor.z * c.center.w * c.center.w;
            shadow = 1.0 - (1.0 - shadow) * (1.0 - k);
        }
        // Gone by the end of the room, where it would be cut off.
        shadow *= smoothstep(0.0, u.extra.w, min(s.x - u.extra.y, u.extra.z - s.x));
    }
    var acc = vec4<f32>(0.0, 0.0, 0.0, shadow);

    // Reflections in the floor, then the cards, back to front.
    for (var i = 0u; i < count; i++) {
        let c = u.cards[i];
        if c.look.y > 0.0 && c.look.w > 0.5 {
            let col = card(i, s, sx, sy, true);
            acc = col + acc * (1.0 - col.a);
        }
    }
    for (var i = 0u; i < count; i++) {
        if u.cards[i].look.w > 0.5 {
            let col = card(i, s, sx, sy, false);
            acc = col + acc * (1.0 - col.a);
        }
    }
    return acc;
}
