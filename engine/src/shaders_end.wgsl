
struct bolt_Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) place: vec2<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) own: vec4<f32>,
    @location(4) @interpolate(flat) size: vec2<f32>,
    @location(5) @interpolate(flat) part: vec4<f32>,
    @location(6) @interpolate(flat) angle: f32,
}
@vertex
fn bolt_berry(
    @builtin(vertex_index) i: u32,
    @location(0) x: f32, @location(1) y: f32, @location(2) z: f32, @location(3) angle: f32,
    @location(4) size: vec2<f32>, @location(5) part: vec4<f32>, @location(6) color: vec4<f32>, @location(7) own: vec4<f32>,
    @location(8) shear: f32,
) -> bolt_Out {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    let flat = (corner - 0.5) * size;
    let place = vec2<f32>(x, y) + turn(vec2<f32>(flat.x + flat.y * shear, flat.y), angle);
    let c = vec4<f32>(rgb(color.r * 255.0, color.g * 255.0, color.b * 255.0), color.a);
    return bolt_Out(bolt_camera.matrix * vec4<f32>(place, z, 1.0), vec2<f32>(corner.x, 1.0 - corner.y), place, c, own, size, part, angle);
}
@vertex
fn bolt_screen(@builtin(vertex_index) i: u32) -> bolt_Out {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    let place = (uv - 0.5) * bolt_info.size * vec2<f32>(1.0, -1.0);
    let at = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    return bolt_Out(at, uv, place, vec4<f32>(1.0), bolt_info.own, bolt_info.size, vec4<f32>(0.0, 0.0, 1.0, 1.0), 0.0);
}
fn bolt_color(in: bolt_Out) -> vec4<f32> {
    bolt_part = in.part;
    var pixels = abs(in.part.zw - in.part.xy) * vec2<f32>(textureDimensions(bolt_picture));
    let corners = bolt_info.corners;
    if any(corners > vec4<f32>(0.0)) {
        let size = max(abs(in.size), vec2<f32>(0.001));
        bolt_cut = min(corners.xy / max(pixels, vec2<f32>(1.0)), vec2<f32>(0.5));
        bolt_shown = min(corners.zw / size, vec2<f32>(0.5));
        pixels = size * corners.xy / max(corners.zw, vec2<f32>(0.001));
    }
    let texels = in.uv * pixels;
    let a = dpdx(texels);
    let b = dpdy(texels);
    bolt_level = max(0.5 * log2(max(max(dot(a, a), dot(b, b)), 0.0001)), 0.0);
    let c = pixel(Pixel(in.uv, in.color, bolt_info.time, in.own, in.size, in.place, in.position.xy / bolt_info.window));
    let see = clamp(c.a, 0.0, 1.0);
    return vec4<f32>(max(c.rgb, vec3<f32>(0.0)) * see, see);
}
@fragment
fn bolt_pixel(in: bolt_Out) -> @location(0) vec4<f32> { return bolt_color(in); }

// Berries with a relief. All light is put on the finished picture later, as if everything was flat.
// So here only the difference to that is worked out: brighter where a pixel looks at the lamps.
@group(3) @binding(0) var bolt_bumps: texture_2d<f32>;
@group(3) @binding(1) var bolt_light: texture_2d<f32>;
@group(3) @binding(2) var bolt_aim: texture_2d<f32>;
@group(3) @binding(3) var bolt_soft: sampler;

fn bolt_relief(in: bolt_Out) -> f32 {
    let at = in.position.xy / bolt_info.window;
    let aim = textureSampleLevel(bolt_aim, bolt_soft, at, 0.0);
    if aim.z <= 0.0001 { return 1.0; }
    let all = dot(textureSampleLevel(bolt_light, bolt_soft, at, 0.0).rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let bump = textureSampleLevel(bolt_bumps, bolt_sampler, bolt_there(in.uv), bolt_level);
    if bump.a < 0.01 { return 1.0; }
    // The card read the picture as colours, but these numbers are directions.
    let c = clamp(bump.rgb / bump.a, vec3<f32>(0.0), vec3<f32>(1.0));
    var n = select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308)) * 2.0 - 1.0;
    let mirrored = sign(in.part.zw - in.part.xy) * sign(in.size);
    n = normalize(vec3<f32>(turn(n.xy * mirrored * bolt_info.relief, in.angle), max(n.z, 0.05)));
    let way = aim.xy / aim.z;
    let up = sqrt(max(1.0 - dot(way, way), 0.1));
    let lit = clamp(dot(n, vec3<f32>(way, up)) / up, 0.0, 2.0);
    return mix(1.0, lit, clamp(aim.z / max(all, 0.0001), 0.0, 1.0));
}
@fragment
fn bolt_lit(in: bolt_Out) -> @location(0) vec4<f32> {
    let c = bolt_color(in);
    return vec4<f32>(c.rgb * bolt_relief(in), c.a);
}
