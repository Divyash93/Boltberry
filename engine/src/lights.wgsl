struct Camera { matrix: mat4x4<f32> }
@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var picture_sampler: sampler;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) color: vec3<f32>,
}

@vertex
fn lamp(@builtin(vertex_index) i: u32, @location(0) at: vec3<f32>, @location(1) color: vec3<f32>) -> Out {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
    return Out(camera.matrix * vec4<f32>(at.xy + corner * at.z, 0.0, 1.0), corner, color);
}

@fragment
fn shine(in: Out) -> @location(0) vec4<f32> {
    let edge = max(1.0 - dot(in.uv, in.uv), 0.0);
    return vec4<f32>(in.color * (edge * edge * edge), 1.0);
}

// A triangle that is bigger than the window.
@vertex
fn whole(@builtin(vertex_index) i: u32) -> Out {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return Out(vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0), uv, vec3<f32>(1.0));
}

@fragment
fn multiply(in: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSampleLevel(picture, picture_sampler, in.uv, 0.0).rgb * 0.5, 1.0);
}
