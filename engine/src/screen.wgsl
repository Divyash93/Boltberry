struct Screen {
    over: vec4<f32>,
    size: vec2<f32>,
    vignette: f32,
    scanlines: f32,
    line: f32,
    block: f32,
    grey: f32,
    glow: f32,
}
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var picture_sampler: sampler;
@group(2) @binding(0) var<uniform> screen: Screen;
@group(3) @binding(0) var glowing: texture_2d<f32>;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

// A triangle that is bigger than the window.
@vertex
fn whole(@builtin(vertex_index) i: u32) -> Out {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return Out(vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0), uv);
}

// How much of the light gets through the corners and the lines.
fn through(in: Out) -> f32 {
    let far = in.uv * 2.0 - 1.0;
    let corner = 1.0 - screen.vignette * smoothstep(0.35, 1.9, dot(far, far));
    let wave = 0.5 - 0.5 * cos(in.position.y / screen.line * 6.283185);
    return corner * corner * (1.0 - screen.scanlines * wave);
}

@fragment
fn over(in: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(screen.over.rgb, screen.over.a * through(in));
}

@fragment
fn all(in: Out) -> @location(0) vec4<f32> {
    var at = in.position.xy;
    if screen.block > 1.0 {
        // Counted from the middle, so the blocks stay when the window grows.
        let middle = screen.size * 0.5;
        at = clamp((floor((at - middle) / screen.block) + 0.5) * screen.block + middle, vec2<f32>(0.0), screen.size - 1.0);
    }
    var c = textureLoad(picture, vec2<i32>(at), 0).rgb;
    if screen.glow > 0.0 {
        c += textureSampleLevel(glowing, picture_sampler, at / screen.size, 0.0).rgb * screen.glow;
    }
    c = mix(c, vec3<f32>(dot(c, vec3<f32>(0.2126, 0.7152, 0.0722))), screen.grey);
    return vec4<f32>(screen.over.rgb + c * screen.over.a * through(in), 1.0);
}

fn four(uv: vec2<f32>) -> vec3<f32> {
    let step = 1.0 / vec2<f32>(textureDimensions(picture));
    var sum = vec3<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        let side = vec2<f32>(f32(i & 1), f32(i >> 1u)) * 2.0 - 1.0;
        sum += textureSampleLevel(picture, picture_sampler, uv + side * step, 0.0).rgb;
    }
    return sum * 0.25;
}

@fragment
fn bright(in: Out) -> @location(0) vec4<f32> {
    let c = four(in.uv);
    return vec4<f32>(c * smoothstep(0.25, 0.8, max(c.r, max(c.g, c.b))), 1.0);
}

@fragment
fn smaller(in: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(four(in.uv), 1.0);
}

fn wash(uv: vec2<f32>, way: vec2<f32>) -> vec4<f32> {
    let step = way / vec2<f32>(textureDimensions(picture));
    // Each look is between two pixels and gets both, so 5 looks see 9 pixels.
    var sum = textureSampleLevel(picture, picture_sampler, uv, 0.0).rgb * 0.227027;
    for (var i = 0; i < 2; i++) {
        let far = select(3.2307692, 1.3846154, i == 0) * step;
        let part = select(0.0702703, 0.3162162, i == 0);
        sum += (textureSampleLevel(picture, picture_sampler, uv + far, 0.0).rgb + textureSampleLevel(picture, picture_sampler, uv - far, 0.0).rgb) * part;
    }
    return vec4<f32>(sum, 1.0);
}

@fragment
fn across(in: Out) -> @location(0) vec4<f32> {
    return wash(in.uv, vec2<f32>(1.0, 0.0));
}

@fragment
fn down(in: Out) -> @location(0) vec4<f32> {
    return wash(in.uv, vec2<f32>(0.0, 1.0));
}
