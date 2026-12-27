struct Screen {
    over: vec4<f32>,
    // The part of the window that is changed: left, top, width and height in pixels.
    area: vec4<f32>,
    // Size, softness, roundness, strength. Then where the middle is, from -1 to 1.
    vignette: vec4<f32>,
    blur: vec4<f32>,
    middles: vec4<f32>,
    vignette_color: vec4<f32>,
    // The colour, and how much.
    bloom: vec4<f32>,
    // From and to which brightness, how wide it is washed out, and nothing.
    bright: vec4<f32>,
    // Exposure is already in the first one, together with temperature and tint.
    gain: vec4<f32>,
    // Brightness, contrast, shadows, highlights.
    light: vec4<f32>,
    // Vibrance, saturation, grey, and 1 if any of all these is needed.
    color: vec4<f32>,
    // What is added to dark, middle and bright parts.
    tones: array<vec4<f32>, 3>,
    // Strength and size.
    sharpen: vec2<f32>,
    noise: vec2<f32>,
    size: vec2<f32>,
    seed: f32,
    scanlines: f32,
    line: f32,
    block: f32,
}
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var picture_sampler: sampler;
@group(2) @binding(0) var<uniform> screen: Screen;
@group(3) @binding(0) var glowing: texture_2d<f32>;
@group(3) @binding(1) var blurred: texture_2d<f32>;

const LUMA = vec3<f32>(0.2126, 0.7152, 0.0722);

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

fn outside(at: vec2<f32>) -> bool {
    return any(at < screen.area.xy) || any(at >= screen.area.xy + screen.area.zw);
}

// 0 in the clear middle, 1 far away from it.
fn around(at: vec2<f32>, shape: vec4<f32>, middle: vec2<f32>) -> f32 {
    var far = (at - screen.area.xy) / screen.area.zw * 2.0 - 1.0 - middle;
    var d = 0.0;
    if shape.z >= 0.0 {
        // From the shape of the screen to a real circle.
        far *= mix(vec2<f32>(1.0), screen.area.zw / sqrt(screen.area.z * screen.area.w), shape.z);
        d = dot(far, far);
    } else {
        // Towards a box with round corners.
        let p = 2.0 - shape.z * 8.0;
        let one = pow(abs(far) + 0.0001, vec2<f32>(p));
        d = pow(one.x + one.y, 2.0 / p);
    }
    let end = shape.x + shape.y + 0.001;
    return smoothstep(shape.x * shape.x, end * end, d);
}

fn lines(y: f32) -> f32 {
    return 1.0 - screen.scanlines * (0.5 - 0.5 * cos(y / screen.line * 6.283185));
}

// How much of the light gets through the corners.
fn corner(at: vec2<f32>) -> f32 {
    if screen.vignette.w <= 0.0 {
        return 1.0;
    }
    let c = 1.0 - screen.vignette.w * around(at, screen.vignette, screen.middles.xy);
    return c * c;
}

@fragment
fn over(in: Out) -> @location(0) vec4<f32> {
    let at = in.position.xy;
    if outside(at) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let through = corner(at);
    let l = lines(at.y);
    return vec4<f32>(screen.over.rgb + screen.vignette_color.rgb * (1.0 - through) * l * screen.over.a, screen.over.a * through * l);
}

fn random(p: vec3<f32>) -> f32 {
    var q = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn look(at: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(picture, picture_sampler, at / screen.size, 0.0).rgb;
}

fn graded(c: vec3<f32>, at: vec2<f32>) -> vec3<f32> {
    // The same steps for the eye, not the same amounts of light.
    var g = pow(max(c * screen.gain.rgb, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
    let was = dot(g, LUMA);
    g *= 1.0 + screen.light.z * (1.0 - smoothstep(0.0, 0.6, was));
    g *= 1.0 + screen.light.w * 0.35 * smoothstep(0.35, 1.0, was);
    g = (g + screen.light.x * 0.5 - 0.5) * screen.light.y + 0.5;

    let l = dot(g, LUMA);
    let low = 1.0 - smoothstep(0.0, 0.55, l);
    let high = smoothstep(0.45, 1.0, l);
    g += screen.tones[0].rgb * low + screen.tones[1].rgb * (1.0 - low - high) + screen.tones[2].rgb * high;

    let strong = max(g.r, max(g.g, g.b)) - min(g.r, min(g.g, g.b));
    // Vibrance leaves colours alone that are strong already.
    let more = (1.0 + screen.color.x * (1.0 - clamp(strong, 0.0, 1.0))) * (1.0 + screen.color.y);
    g = mix(vec3<f32>(dot(g, LUMA)), g, more);
    if screen.noise.x > 0.0 {
        let cell = floor((at - screen.area.xy) / screen.noise.y);
        g += (random(vec3<f32>(cell, screen.seed)) - 0.5) * screen.noise.x * 0.6;
    }
    return pow(max(g, vec3<f32>(0.0)), vec3<f32>(2.2));
}

@fragment
fn all(in: Out) -> @location(0) vec4<f32> {
    var at = in.position.xy;
    if outside(at) {
        return vec4<f32>(textureLoad(picture, vec2<i32>(at), 0).rgb, 1.0);
    }
    if screen.block > 1.0 {
        // Counted from the middle, so the blocks stay when the window grows.
        let middle = screen.area.xy + screen.area.zw * 0.5;
        at = clamp((floor((at - middle) / screen.block) + 0.5) * screen.block + middle, screen.area.xy, screen.area.xy + screen.area.zw - 1.0);
    }
    var c = textureLoad(picture, vec2<i32>(at), 0).rgb;
    if screen.sharpen.x > 0.0 {
        let s = screen.sharpen.y;
        let near = look(at + vec2<f32>(s, 0.0)) + look(at - vec2<f32>(s, 0.0)) + look(at + vec2<f32>(0.0, s)) + look(at - vec2<f32>(0.0, s));
        let far = look(at + s * 0.7) + look(at - s * 0.7) + look(at + vec2<f32>(s, -s) * 0.7) + look(at - vec2<f32>(s, -s) * 0.7);
        c = max(c + (c - (near + far) * 0.125) * screen.sharpen.x, vec3<f32>(0.0));
    }
    if screen.blur.w > 0.0 {
        // A little blur begins as a mix, so there is no edge.
        let wide = screen.blur.w * around(at, screen.blur, screen.middles.zw);
        c = mix(c, textureSampleLevel(blurred, picture_sampler, at / screen.size, 0.0).rgb, smoothstep(0.0, 2.0, wide));
    }
    if screen.bloom.a > 0.0 {
        c += textureSampleLevel(glowing, picture_sampler, at / screen.size, 0.0).rgb * screen.bloom.rgb * screen.bloom.a;
    }
    if screen.color.w > 0.0 {
        c = graded(c, in.position.xy);
    }
    c = mix(c, vec3<f32>(dot(c, LUMA)), screen.color.z);
    c = mix(screen.vignette_color.rgb, c, corner(in.position.xy)) * lines(in.position.y);
    return vec4<f32>(screen.over.rgb + c * screen.over.a, 1.0);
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
    return vec4<f32>(c * smoothstep(screen.bright.x, screen.bright.y, max(c.r, max(c.g, c.b))), 1.0);
}

@fragment
fn smaller(in: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(four(in.uv), 1.0);
}

// Brings a wide shine back to a bigger picture, mixed with what is there.
@fragment
fn bigger(in: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(four(in.uv), 1.0);
}

fn wash(uv: vec2<f32>, way: vec2<f32>) -> vec4<f32> {
    let step = way * screen.bright.z / vec2<f32>(textureDimensions(picture));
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

// The blur is as wide as this place needs it, so the clear middle costs almost nothing.
fn soften(uv: vec2<f32>, way: vec2<f32>) -> vec4<f32> {
    let at = uv * screen.size;
    let wide = screen.blur.w * around(at, screen.blur, screen.middles.zw);
    if wide < 0.1 {
        return vec4<f32>(textureSampleLevel(picture, picture_sampler, uv, 0.0).rgb, 1.0);
    }
    let step = way * wide / 7.0 / screen.size;
    var sum = vec3<f32>(0.0);
    var all = 0.0;
    for (var i = -7; i <= 7; i++) {
        let far = f32(i);
        let part = exp(far * far * -0.05);
        sum += textureSampleLevel(picture, picture_sampler, uv + step * far, 0.0).rgb * part;
        all += part;
    }
    return vec4<f32>(sum / all, 1.0);
}

@fragment
fn blur_across(in: Out) -> @location(0) vec4<f32> {
    return soften(in.uv, vec2<f32>(1.0, 0.0));
}

@fragment
fn blur_down(in: Out) -> @location(0) vec4<f32> {
    return soften(in.uv, vec2<f32>(0.0, 1.0));
}
