struct Camera { matrix: mat4x4<f32> }
@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var picture_sampler: sampler;
// One line for each lamp: how far its light comes in every direction.
@group(2) @binding(0) var ways: texture_2d<f32>;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) color: vec3<f32>,
    @location(2) @interpolate(flat) line: i32,
    @location(3) @interpolate(flat) beam: vec2<f32>,
}

@vertex
fn lamp(@builtin(vertex_index) i: u32, @location(0) at: vec3<f32>, @location(1) color: vec3<f32>, @location(2) beam: vec2<f32>, @location(3) line: f32) -> Out {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
    return Out(camera.matrix * vec4<f32>(at.xy + corner * at.z, 0.0, 1.0), corner, color, i32(line), beam);
}

// How much of the light goes in this direction. The edges of a beam are soft.
fn aimed(uv: vec2<f32>, beam: vec2<f32>) -> f32 {
    if beam.y >= 3.14 { return 1.0; }
    let far = length(uv);
    if far < 0.0001 { return 1.0; }
    let off = acos(clamp(dot(uv / far, vec2<f32>(cos(beam.x), sin(beam.x))), -1.0, 1.0));
    return 1.0 - smoothstep(beam.y * 0.7, beam.y + 0.01, off);
}

// How much of the light gets here. Shadows are softer far away from the lamp.
fn free(uv: vec2<f32>, line: i32) -> f32 {
    if line < 0 { return 1.0; }
    let far = length(uv);
    let at = (atan2(uv.y, uv.x) / 6.2831853 + 1.0) * 1024.0;
    let step = 0.5 + 1.25 * far;
    var light = 0.0;
    for (var i = -4; i <= 4; i++) {
        let way = textureLoad(ways, vec2<i32>(i32(floor(at + f32(i) * step)) & 1023, line), 0);
        let full = smoothstep(way.x, way.x + 0.02, far);
        let weak = smoothstep(way.y, way.y + 0.02, far) * way.z;
        light += 1.0 - max(full, weak);
    }
    return light / 9.0;
}

@fragment
fn shine(in: Out) -> @location(0) vec4<f32> {
    let edge = max(1.0 - dot(in.uv, in.uv), 0.0);
    if edge <= 0.0 { discard; }
    return vec4<f32>(in.color * (edge * edge * edge * free(in.uv, in.line) * aimed(in.uv, in.beam)), 1.0);
}

// Where the light comes from, for pictures with a relief. The third number is how much light it is.
@fragment
fn aim(in: Out) -> @location(0) vec4<f32> {
    let edge = max(1.0 - dot(in.uv, in.uv), 0.0);
    if edge <= 0.0 { discard; }
    let much = dot(in.color, vec3<f32>(0.2126, 0.7152, 0.0722)) * edge * edge * edge * free(in.uv, in.line) * aimed(in.uv, in.beam);
    let way = normalize(vec3<f32>(-in.uv, 0.35));
    return vec4<f32>(way.xy * much, much, 1.0);
}

// A triangle that is bigger than the window.
@vertex
fn whole(@builtin(vertex_index) i: u32) -> Out {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return Out(vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0), uv, vec3<f32>(1.0), -1, vec2<f32>(0.0, 4.0));
}

struct Shade {
    @builtin(position) position: vec4<f32>,
    // How far it is along the shadow, from 0 to 1, and how dark the shadow is.
    @location(0) far: f32,
    @location(1) @interpolate(flat) strong: f32,
}

// The shadow of one edge of a shape in the sun.
@vertex
fn side(@builtin(vertex_index) i: u32, @location(0) ends: vec4<f32>, @location(1) way: vec3<f32>) -> Shade {
    let far = f32(i >> 1u);
    let place = select(ends.xy, ends.zw, (i & 1u) == 1u) + way.xy * far;
    return Shade(camera.matrix * vec4<f32>(place, 0.0, 1.0), far, way.z);
}

@fragment
fn shaded(in: Shade) -> @location(0) vec4<f32> {
    return vec4<f32>(in.strong * (1.0 - smoothstep(0.5, 1.0, in.far)), 0.0, 0.0, 1.0);
}

// Takes the shadows of the sun away from the daylight, with soft edges.
@fragment
fn dim(in: Out) -> @location(0) vec4<f32> {
    let step = 1.5 / vec2<f32>(textureDimensions(picture));
    var dark = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            dark += textureSampleLevel(picture, picture_sampler, in.uv + vec2<f32>(f32(x), f32(y)) * step, 0.0).r;
        }
    }
    return vec4<f32>(vec3<f32>(1.0 - dark / 9.0), 1.0);
}

@fragment
fn multiply(in: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSampleLevel(picture, picture_sampler, in.uv, 0.0).rgb * 0.5, 1.0);
}
