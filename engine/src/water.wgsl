// Browsers are strict about where the size of a pixel may be asked for. Here it is fine everywhere.
diagnostic(off, derivative_uniformity);
struct Camera { matrix: mat4x4<f32> }
struct Info { window: vec2<f32>, time: f32, count: f32, ripples: array<vec4<f32>, 16> }
@group(0) @binding(0) var<uniform> camera: Camera;
// Everything that was drawn before the water.
@group(1) @binding(0) var scene: texture_2d<f32>;
@group(1) @binding(1) var scene_sampler: sampler;
@group(2) @binding(0) var<uniform> info: Info;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) place: vec2<f32>,
    // The same place above the surface, on the screen.
    @location(1) mirror: vec2<f32>,
    // How far one unit to the right and one up is on the screen.
    @location(2) @interpolate(flat) units: vec4<f32>,
    // Left, bottom, right, top.
    @location(3) @interpolate(flat) edges: vec4<f32>,
    // How high the waves are, how much is reflected, how fast it flows, and if it is seen from above.
    @location(4) @interpolate(flat) own: vec4<f32>,
    @location(5) @interpolate(flat) color: vec4<f32>,
}

const ROOM: f32 = 32.0;

fn light(c: vec3<f32>) -> vec3<f32> {
    let bright = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(bright, c / 12.92, c <= vec3<f32>(0.04045));
}

fn on_screen(place: vec2<f32>, z: f32) -> vec2<f32> {
    let at = camera.matrix * vec4<f32>(place, z, 1.0);
    return at.xy * vec2<f32>(0.5, -0.5) + 0.5;
}

@vertex
fn vertex(
    @builtin(vertex_index) i: u32,
    @location(0) x: f32, @location(1) y: f32, @location(2) z: f32, @location(3) angle: f32,
    @location(4) size: vec2<f32>, @location(5) part: vec4<f32>, @location(6) color: vec4<f32>, @location(7) own: vec4<f32>,
) -> Out {
    let half = abs(size) * 0.5;
    let edges = vec4<f32>(x - half.x, y - half.y, x + half.x, y + half.y);
    // Waves are higher than the box.
    let above = select(abs(own.x) + ROOM, 0.0, own.w > 0.5);
    let place = vec2<f32>(select(edges.x, edges.z, (i & 1u) == 1u), select(edges.y, edges.w + above, i >= 2u));
    var out: Out;
    out.position = camera.matrix * vec4<f32>(place, z, 1.0);
    out.place = place;
    out.mirror = on_screen(vec2<f32>(place.x, 2.0 * edges.w - place.y), z);
    let zero = on_screen(vec2<f32>(0.0), z);
    out.units = vec4<f32>(on_screen(vec2<f32>(1.0, 0.0), z) - zero, on_screen(vec2<f32>(0.0, 1.0), z) - zero);
    out.edges = edges;
    out.own = own;
    out.color = vec4<f32>(light(color.rgb), color.a);
    return out;
}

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

// A ring that runs away from where something fell in.
fn ring(far: f32, age: f32) -> f32 {
    let front = (far - age * 150.0) / 34.0;
    return exp(-age * 1.5) * exp(-front * front) * cos(front * 2.6);
}

// Next to the edge of the water, what is seen through it must not come from outside.
fn inside(moved: vec2<f32>, in: Out) -> vec2<f32> {
    return clamp(moved, min(in.edges.xy + 1.0 - in.place, vec2<f32>(0.0)), max(in.edges.zw - 1.0 - in.place, vec2<f32>(0.0)));
}

fn from_side(in: Out) -> vec4<f32> {
    let t = info.time;
    let x = in.place.x - in.own.z * t;
    var up = in.own.x * (0.5 * sin(x * 0.031 + t * 1.3) + 0.3 * sin(x * 0.057 - t * 1.9) + 0.2 * sin(x * 0.013 + t * 0.7));
    for (var i = 0; i < i32(info.count); i++) {
        let r = info.ripples[i];
        if r.w > 0.0 && abs(r.y - in.edges.w) < 1.0 && r.x > in.edges.x && r.x < in.edges.z {
            up += r.w * ring(abs(in.place.x - r.x), r.z);
        }
    }
    let deep = in.edges.w + min(up, ROOM + abs(in.own.x)) - in.place.y;
    let pixel = max(fwidth(in.place.y), 0.0001);
    let see = clamp(deep / pixel + 0.5, 0.0, 1.0);
    if see <= 0.0 { discard; }
    let high = max(in.edges.w - in.edges.y, 1.0);
    let part = clamp(deep / high, 0.0, 1.0);

    // What is in the water moves a little, and what is mirrored moves more the deeper it is.
    let calm = clamp(abs(in.own.x) * 0.25, 0.0, 2.0);
    let sway = vec2<f32>(sin(in.place.y * 0.11 + t * 2.1 + x * 0.02), sin(x * 0.07 + t * 1.6)) * calm;
    let own = in.position.xy / info.window;
    let moved = inside(sway * min(deep * 0.06, 2.0), in);
    let behind = textureSampleLevel(scene, scene_sampler, own + in.units.xy * moved.x + in.units.zw * moved.y, 0.0).rgb;
    let wide = sway.x * (1.0 + deep * 0.03) + sin(in.place.y * 0.33 + t * 3.0) * calm * 0.8;
    let mirror = in.mirror + in.units.xy * wide + in.units.zw * up;
    let above = textureSampleLevel(scene, scene_sampler, mirror, 0.0).rgb;
    // Beyond the edge of the screen there is nothing to mirror.
    let there = clamp(min(mirror, 1.0 - mirror) * 12.0, vec2<f32>(0.0), vec2<f32>(1.0));

    var c = mix(behind, in.color.rgb, clamp(in.color.a * (0.75 + 0.5 * part), 0.0, 1.0));
    c = mix(c, above, clamp(in.own.y, 0.0, 1.0) * there.x * there.y * (1.0 - part) * (1.0 - part));
    // A bright line on the surface.
    c += (vec3<f32>(1.0) - c) * 0.45 * (1.0 - smoothstep(1.0, 3.0 + pixel, deep));
    return vec4<f32>(c * see, see);
}

// The net of light that waves make: how far it is to the nearest of many points that swim around.
fn net(p: vec2<f32>, t: f32) -> f32 {
    let i = floor(p);
    var best = 9.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let cell = i + vec2<f32>(f32(x), f32(y));
            let a = random(cell) * 6.2831853 + t * (0.6 + random(cell + 7.0));
            let to = cell + 0.5 + 0.38 * vec2<f32>(cos(a), sin(a)) - p;
            best = min(best, dot(to, to));
        }
    }
    return sqrt(best);
}

fn from_above(in: Out) -> vec4<f32> {
    let t = info.time;
    let p = in.place - vec2<f32>(in.own.z * t, 0.0);
    // The height of the water around here says where it leans to.
    let q = p * 0.035;
    let e = 0.35;
    let w = vec2<f32>(t * 0.45, t * 0.31);
    let here = noise(q + w) + noise(q * 1.7 - w.yx);
    var lean = vec2<f32>(noise(q + vec2<f32>(e, 0.0) + w) + noise(q * 1.7 + vec2<f32>(e, 0.0) - w.yx), noise(q + vec2<f32>(0.0, e) + w) + noise(q * 1.7 + vec2<f32>(0.0, e) - w.yx)) - here;
    for (var i = 0; i < i32(info.count); i++) {
        let r = info.ripples[i];
        let to = in.place - r.xy;
        if r.w > 0.0 { lean += normalize(to + 0.001) * ring(length(to), r.z) * r.w * 0.08; }
    }
    let moved = inside(lean * in.own.x * 2.0, in);
    let own = in.position.xy / info.window;
    let behind = textureSampleLevel(scene, scene_sampler, own + in.units.xy * moved.x + in.units.zw * moved.y, 0.0).rgb;
    var c = mix(behind, in.color.rgb, clamp(in.color.a * (0.9 + 0.35 * (here - 1.0)), 0.0, 1.0));
    // Where waves meet, the sky shines.
    let far = net((p + lean * 14.0) * 0.022, t);
    let shine = smoothstep(0.45, 1.0, far);
    c += (vec3<f32>(1.0) - c) * clamp(shine * in.own.y, 0.0, 1.0);
    let edge = min(min(in.place.x - in.edges.x, in.edges.z - in.place.x), min(in.place.y - in.edges.y, in.edges.w - in.place.y));
    c += (vec3<f32>(1.0) - c) * 0.35 * (1.0 - smoothstep(1.0, 3.0 + here * 3.0, edge));
    return vec4<f32>(c, 1.0);
}

@fragment
fn water(in: Out) -> @location(0) vec4<f32> {
    if in.own.w > 0.5 { return from_above(in); }
    return from_side(in);
}
