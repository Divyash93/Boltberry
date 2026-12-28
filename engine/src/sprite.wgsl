struct Camera { matrix: mat4x4<f32> }
@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var picture_sampler: sampler;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
}

// Screen colours to amounts of light, by the official sRGB formula. Pictures and the
// background use the same one, so the same numbers always give the same colour.
fn light(c: vec3<f32>) -> vec3<f32> {
    let bright = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(bright, c / 12.92, c <= vec3<f32>(0.04045));
}

@vertex
fn vertex(
    @builtin(vertex_index) i: u32,
    @location(0) x: f32,
    @location(1) y: f32,
    @location(2) z: f32,
    @location(3) angle: f32,
    @location(4) size: vec2<f32>,
    @location(5) uv: vec4<f32>,
    @location(6) color: vec4<f32>,
    @location(8) shear: f32,
) -> Out {
    // Corner numbers 0..3 become (0,0) (1,0) (0,1) (1,1).
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    let flat = (corner - 0.5) * size;
    let p = vec2<f32>(flat.x + flat.y * shear, flat.y);
    let turn = radians(angle);
    let s = sin(turn);
    let c = cos(turn);
    let world = vec3<f32>(x + p.x * c - p.y * s, y + p.x * s + p.y * c, z);

    var out: Out;
    out.position = camera.matrix * vec4<f32>(world, 1.0);
    // World y points up, picture y points down.
    out.uv = mix(uv.xy, uv.zw, vec2<f32>(corner.x, 1.0 - corner.y));
    // Colours are picked as normal screen colours; the card mixes light linearly.
    // The light is dimmed by the alpha, like in the pictures.
    out.color = vec4<f32>(light(color.rgb) * color.a, color.a);
    return out;
}

@fragment
fn soft(in: Out) -> @location(0) vec4<f32> {
    return textureSample(picture, picture_sampler, in.uv) * in.color;
}

@fragment
fn cutout(in: Out) -> @location(0) vec4<f32> {
    let c = textureSample(picture, picture_sampler, in.uv) * in.color;
    if c.a < 0.5 { discard; }
    return vec4<f32>(c.rgb / c.a, 1.0);
}
