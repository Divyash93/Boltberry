
struct bolt_Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) place: vec2<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) own: vec4<f32>,
    @location(4) @interpolate(flat) size: vec2<f32>,
    @location(5) @interpolate(flat) part: vec4<f32>,
}
@vertex
fn bolt_berry(
    @builtin(vertex_index) i: u32,
    @location(0) x: f32, @location(1) y: f32, @location(2) z: f32, @location(3) angle: f32,
    @location(4) size: vec2<f32>, @location(5) part: vec4<f32>, @location(6) color: vec4<f32>, @location(7) own: vec4<f32>,
) -> bolt_Out {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    let place = vec2<f32>(x, y) + turn((corner - 0.5) * size, angle);
    let c = vec4<f32>(rgb(color.r * 255.0, color.g * 255.0, color.b * 255.0), color.a);
    return bolt_Out(bolt_camera.matrix * vec4<f32>(place, z, 1.0), vec2<f32>(corner.x, 1.0 - corner.y), place, c, own, size, part);
}
@vertex
fn bolt_screen(@builtin(vertex_index) i: u32) -> bolt_Out {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    let place = (uv - 0.5) * bolt_info.size * vec2<f32>(1.0, -1.0);
    let at = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    return bolt_Out(at, uv, place, vec4<f32>(1.0), bolt_info.own, bolt_info.size, vec4<f32>(0.0, 0.0, 1.0, 1.0));
}
@fragment
fn bolt_pixel(in: bolt_Out) -> @location(0) vec4<f32> {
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
