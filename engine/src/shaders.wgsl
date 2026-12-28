// Browsers are strict about where the size of a pixel may be asked for. Here it is fine everywhere.
diagnostic(off, derivative_uniformity);
struct Pixel {
    uv: vec2<f32>,
    color: vec4<f32>,
    time: f32,
    own: vec4<f32>,
    size: vec2<f32>,
    place: vec2<f32>,
    screen: vec2<f32>,
}
struct bolt_Camera { matrix: mat4x4<f32> }
struct bolt_Info { own: vec4<f32>, size: vec2<f32>, window: vec2<f32>, time: f32, relief: f32, corners: vec4<f32> }
@group(0) @binding(0) var<uniform> bolt_camera: bolt_Camera;
@group(1) @binding(0) var bolt_picture: texture_2d<f32>;
@group(1) @binding(1) var bolt_sampler: sampler;
@group(2) @binding(0) var<uniform> bolt_info: bolt_Info;
var<private> bolt_part: vec4<f32>;
var<private> bolt_level: f32;
// How much of the picture its corners are, and how much of the berry.
var<private> bolt_cut: vec2<f32>;
var<private> bolt_shown: vec2<f32>;

// Corners that keep their size: only what is between them is stretched.
fn bolt_side(t: f32, shown: f32, cut: f32) -> f32 {
    if shown <= 0.0 { return t; }
    if t < shown { return t / shown * cut; }
    if t > 1.0 - shown { return 1.0 - (1.0 - t) / shown * cut; }
    return cut + (t - shown) / max(1.0 - 2.0 * shown, 0.00001) * (1.0 - 2.0 * cut);
}

// Where a part of the berry is in its picture.
fn bolt_there(uv: vec2<f32>) -> vec2<f32> {
    let inside = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0));
    let there = vec2<f32>(bolt_side(inside.x, bolt_shown.x, bolt_cut.x), bolt_side(inside.y, bolt_shown.y, bolt_cut.y));
    return mix(bolt_part.xy, bolt_part.zw, there);
}

fn picture(uv: vec2<f32>) -> vec4<f32> {
    let c = textureSampleLevel(bolt_picture, bolt_sampler, bolt_there(uv), bolt_level);
    if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || c.a <= 0.0 { return vec4<f32>(0.0); }
    return vec4<f32>(c.rgb / c.a, c.a);
}
fn rgb(r: f32, g: f32, b: f32) -> vec3<f32> {
    let c = clamp(vec3<f32>(r, g, b) / 255.0, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}
fn rainbow(t: f32) -> vec3<f32> {
    let c = 0.5 + 0.5 * cos(6.283185 * (t + vec3<f32>(0.0, 0.3333, 0.6667)));
    return c * c;
}
fn grey(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)); }
fn random(p: vec2<f32>) -> f32 {
    var q = fract(vec3<f32>(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}
fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(random(i), random(i + vec2<f32>(1.0, 0.0)), s.x),
        mix(random(i + vec2<f32>(0.0, 1.0)), random(i + vec2<f32>(1.0, 1.0)), s.x), s.y);
}
fn turn(p: vec2<f32>, degrees: f32) -> vec2<f32> {
    let a = radians(degrees);
    return vec2<f32>(p.x * cos(a) - p.y * sin(a), p.x * sin(a) + p.y * cos(a));
}
