struct Camera { matrix: mat4x4<f32> }
@group(0) @binding(0) var<uniform> camera: Camera;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) side: f32,
    @location(1) color: vec4<f32>,
}

fn light(c: vec3<f32>) -> vec3<f32> {
    let bright = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(bright, c / 12.92, c <= vec3<f32>(0.04045));
}

@vertex
fn vertex(@location(0) at: vec4<f32>, @location(1) color: vec4<f32>) -> Out {
    return Out(camera.matrix * vec4<f32>(at.xyz, 1.0), at.w, vec4<f32>(light(color.rgb), color.a));
}

@fragment
fn ribbon(in: Out) -> @location(0) vec4<f32> {
    // Smooth edges, one pixel wide.
    let see = in.color.a * clamp((1.0 - abs(in.side)) / max(fwidth(in.side), 0.0001), 0.0, 1.0);
    return vec4<f32>(in.color.rgb * see, see);
}
