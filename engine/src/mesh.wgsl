struct Camera { matrix: mat4x4<f32> }
@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var picture_sampler: sampler;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // All corners of a part have the same colours, so nothing needs to be mixed between them.
    @location(1) @interpolate(flat) color: vec4<f32>,
    // Red, green and blue for the dark places. The last one is 1 for light that is added.
    @location(2) @interpolate(flat) dark: vec4<f32>,
}

// Screen colours to amounts of light, by the official sRGB formula.
fn light(c: vec3<f32>) -> vec3<f32> {
    let bright = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(bright, c / 12.92, c <= vec3<f32>(0.04045));
}

@vertex
fn vertex(
    @location(0) place: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) z: f32,
    @location(4) dark: vec4<f32>,
) -> Out {
    var out: Out;
    out.position = camera.matrix * vec4<f32>(place, z, 1.0);
    out.uv = uv;
    out.color = vec4<f32>(light(color.rgb), color.a);
    out.dark = vec4<f32>(light(dark.rgb), dark.a);
    return out;
}

@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    // Pictures are dimmed by their alpha already.
    let c = textureSample(picture, picture_sampler, in.uv);
    let rgb = (c.rgb * in.color.rgb + (c.a - c.rgb) * in.dark.rgb) * in.color.a;
    return vec4<f32>(rgb, c.a * in.color.a * (1.0 - in.dark.a));
}
