struct Camera { matrix: mat4x4<f32> }
struct Effect {
    first: vec4<f32>,
    last: vec4<f32>,
    size: vec2<f32>,
    gravity: f32,
    slow: f32,
    now: u32,
    spin: f32,
    layer: f32,
    glow: f32,
}
@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var picture_sampler: sampler;
@group(2) @binding(0) var<uniform> effect: Effect;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
}

fn light(c: vec3<f32>) -> vec3<f32> {
    let bright = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(bright, c / 12.92, c <= vec3<f32>(0.04045));
}

@vertex
fn vertex(
    @builtin(vertex_index) i: u32,
    @location(0) born: vec4<f32>,
    @location(1) birth: u32,
    @location(2) life: f32,
    @location(3) color: vec4<f32>,
    @location(4) chance: f32,
) -> Out {
    var out: Out;
    let age = f32(effect.now - birth) / 65536.0;
    let part = age / life;
    if part >= 1.0 {
        // Behind the camera, so nothing is drawn.
        out.position = vec4<f32>(0.0, 0.0, 2.0, 1.0);
        return out;
    }
    // How far something gets that starts with a speed of 1, and how far something falls,
    // while the air slows both down. The first formula is for almost no air.
    let k = effect.slow;
    let thick = k * age;
    var way = age - k * age * age * (0.5 - thick / 6.0);
    var fall = age * age * (0.5 - thick / 6.0 + thick * thick / 24.0);
    if thick > 0.1 {
        way = (1.0 - exp(-thick)) / k;
        fall = (age - way) / k;
    }
    let middle = born.xy + born.zw * way - vec2<f32>(0.0, effect.gravity * fall);

    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u)) - 0.5;
    var p = corner * mix(effect.size.x, effect.size.y, part);
    if effect.spin != 0.0 {
        let angle = chance * 6.2832 + effect.spin * age * (0.5 + chance);
        p = vec2<f32>(p.x * cos(angle) - p.y * sin(angle), p.x * sin(angle) + p.y * cos(angle));
    }
    out.position = camera.matrix * vec4<f32>(middle + p, effect.layer, 1.0);
    out.uv = vec2<f32>(corner.x, -corner.y);
    var c = mix(effect.first, effect.last, part);
    if color.a > 0.0 {
        c = vec4<f32>(light(color.rgb), c.a);
    }
    // Colours that add up take nothing away from what is behind them.
    out.color = vec4<f32>(c.rgb * c.a, c.a * (1.0 - effect.glow));
    return out;
}

@fragment
fn soft_dot(in: Out) -> @location(0) vec4<f32> {
    let edge = max(1.0 - 4.0 * (in.uv.x * in.uv.x + in.uv.y * in.uv.y), 0.0);
    return in.color * (edge * edge);
}

@fragment
fn pictured(in: Out) -> @location(0) vec4<f32> {
    return textureSample(picture, picture_sampler, in.uv + 0.5) * in.color;
}
