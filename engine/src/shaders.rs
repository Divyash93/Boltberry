//! Own shaders: a small program that works out the colour of every pixel of a berry, or of the
//! whole screen.
//!
//! A shader is a text in WGSL with one function in it:
//!
//! ```wgsl
//! // Lines like this at the top are kept. The engine never changes the file.
//! fn pixel(in: Pixel) -> vec4<f32> {
//!     let wave = sin(in.time * 4.0 + in.uv.y * 12.0) * 0.05;
//!     return picture(in.uv + vec2(wave, 0.0)) * in.color;
//! }
//! ```
//!
//! What it gives back is red, green, blue and how much can be seen. The colours are not
//! multiplied with that: `vec4(rgb(255, 0, 0), 0.5)` is half see-through red.
//!
//! What it knows (`in`):
//!
//! | name     | what it is                                                                      |
//! |----------|---------------------------------------------------------------------------------|
//! | `uv`     | `vec2`: where in the picture. 0, 0 is the left top corner, 1, 1 the right bottom |
//! | `color`  | `vec4`: the colour of the berry. White for the screen                            |
//! | `time`   | `f32`: seconds since the game began                                              |
//! | `own`    | `vec4`: up to 4 own values, `shader "wave.wgsl" speed power` gives `own.x`, `own.y` |
//! | `size`   | `vec2`: how big the berry or the screen is, in units of the game                 |
//! | `place`  | `vec2`: where in the world. For the screen: from its middle                      |
//! | `screen` | `vec2`: where on the screen. 0, 0 is the left top corner, 1, 1 the right bottom  |
//!
//! What it can use, besides everything in WGSL:
//!
//! | function             | what it gives                                                         |
//! |----------------------|-----------------------------------------------------------------------|
//! | `picture(uv)`        | `vec4`: the picture there. For the screen: the finished game. Nothing outside of 0 to 1 |
//! | `rgb(r, g, b)`       | `vec3`: a colour from the same numbers as in scripts, 0 to 255        |
//! | `rainbow(t)`         | `vec3`: all colours, one round from 0 to 1                            |
//! | `grey(c)`            | `f32`: how bright a colour is                                         |
//! | `random(p)`          | `f32`: from 0 to 1, always the same for the same place                |
//! | `noise(p)`           | `f32`: the same, but soft like clouds                                 |
//! | `turn(p, degrees)`   | `vec2`: a place turned around 0, 0                                    |
//!
//! Names that begin with `bolt_` belong to the engine.

use crate::eye::Kit;
use wgpu::naga;

const BEFORE: &str = include_str!("shaders.wgsl");
const AFTER: &str = include_str!("shaders_end.wgsl");

/// Names a shader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ShaderId(pub(crate) u32);

fn whole(source: &str) -> String {
    [BEFORE, source, AFTER].concat()
}

/// Says in plain words what is wrong, and in which line of the shader.
fn say(what: &str, line: Option<u32>, source: &str) -> String {
    let before = BEFORE.lines().count() as u32;
    // Mistakes at the very end of the file are found in what comes after it.
    let line = line.map(|l| l.saturating_sub(before).clamp(1, source.lines().count().max(1) as u32));
    let what = what.trim();
    match line {
        Some(line) => {
            let text = source.lines().nth(line as usize - 1).unwrap_or("").trim();
            format!("line {line}: {what}\n\n    {text}")
        }
        None => what.into(),
    }
}

/// Looks for mistakes in a shader without using it. The message says which line is meant.
pub fn check(source: &str) -> Result<(), String> {
    let parse = |text: &str| {
        naga::front::wgsl::parse_str(text).map_err(|e| {
            let place = e.location(text);
            let line = place.map(|l| l.line_number);
            // A missing ; is only noticed at the next word, but it belongs to the line before.
            if let Some(l) = place.filter(|_| e.message().contains("expected `;`")) {
                let lines: Vec<&str> = text.lines().take(l.line_number as usize).collect();
                let blank = |line: &str| line.trim().is_empty() || line.trim().starts_with("//");
                let first = lines.last().is_some_and(|t| t.len() - t.trim_start().len() + 1 >= l.line_position as usize);
                if first && let Some(before) = lines[..lines.len() - 1].iter().rposition(|t| !blank(t)) {
                    return say("There is a ; missing at the end", Some(before as u32 + 1), source);
                }
            }
            say(e.message(), line, source)
        })
    };
    const FORM: &str = "Write it like this: fn pixel(in: Pixel) -> vec4<f32> { return picture(in.uv) * in.color; }";
    // First without what the engine adds, so its own words are never part of a message.
    let text = [BEFORE, source].concat();
    let own = parse(&text)?;
    let line = |span: naga::Span| Some(span.location(&text).line_number);
    let begin = BEFORE.len();
    for (handle, global) in own.global_variables.iter() {
        let span = own.global_variables.get_span(handle);
        if global.binding.is_some() && span.to_range().is_some_and(|r| r.start >= begin) {
            return Err(say("A shader can not have its own @group. Own values come in with in.own", line(span), source));
        }
    }
    if let Some(entry) = own.entry_points.first() {
        return Err(say(&format!("The function {} can not have @vertex, @fragment or @compute. {FORM}", entry.name), None, source));
    }
    let Some((handle, pixel)) = own.functions.iter().find(|f| f.1.name.as_deref() == Some("pixel")) else {
        return Err(format!("The function \"pixel\" is missing. {FORM}"));
    };
    let name = |ty| own.types[ty].name.as_deref();
    let four = |ty| matches!(own.types[ty].inner, naga::TypeInner::Vector { size: naga::VectorSize::Quad, scalar } if scalar == naga::Scalar::F32);
    let right = pixel.arguments.len() == 1 && name(pixel.arguments[0].ty) == Some("Pixel") && pixel.result.as_ref().is_some_and(|r| four(r.ty));
    if !right {
        return Err(say(&format!("The function \"pixel\" must get a Pixel and give back a vec4<f32>. {FORM}"), line(own.functions.get_span(handle)), source));
    }
    let text = whole(source);
    let module = parse(&text)?;
    let mut looks = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty());
    looks.validate(&module).map(|_| ()).map_err(|e| {
        // The most exact reason is the last one.
        let mut reason: &dyn std::error::Error = e.as_inner();
        while let Some(next) = reason.source() {
            reason = next;
        }
        say(&reason.to_string(), e.location(&text).map(|l| l.line_number), source)
    })
}

/// Shows the picture as it is.
pub(crate) const PLAIN: &str = "fn pixel(in: Pixel) -> vec4<f32> { return picture(in.uv) * in.color; }";

pub(crate) struct Shader {
    pub berry: wgpu::RenderPipeline,
    pub screen: wgpu::RenderPipeline,
    /// For berries with a relief. Only made when there is one.
    pub lit: Option<wgpu::RenderPipeline>,
    module: wgpu::ShaderModule,
}

/// How the own values of berries are given to a shader.
pub(crate) fn own_values() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: size_of::<[f32; 4]>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![7 => Float32x4],
    }
}

/// How the pictures for a relief are given to a shader.
pub(crate) fn relief_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
    let picture = wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    };
    let sampler = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("relief"),
        entries: &[entry(0, picture), entry(1, picture), entry(2, picture), entry(3, sampler)],
    })
}

/// The values of one shader for the whole frame.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Info {
    pub own: [f32; 4],
    pub size: [f32; 2],
    pub window: [f32; 2],
    pub time: f32,
    /// How strong the relief is.
    pub relief: f32,
    pub empty: [f32; 2],
    /// Corners that keep their size: in the picture, and in the game.
    pub corners: [f32; 4],
}

impl Shader {
    /// `sprites` is how the lists of a berry table are read.
    pub fn new(kit: &Kit, info: &wgpu::BindGroupLayout, sprites: &[Option<wgpu::VertexBufferLayout>], source: &str) -> Result<Self, String> {
        check(source)?;
        // The driver may still not like it. That must not end the game.
        let scopes = [wgpu::ErrorFilter::Internal, wgpu::ErrorFilter::Validation].map(|f| kit.device.push_error_scope(f));
        let module = kit.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("own shader"),
            source: wgpu::ShaderSource::Wgsl(whole(source).into()),
        });
        let mut buffers = sprites.to_vec();
        buffers.push(Some(own_values()));
        let layouts = [Some(kit.camera), Some(kit.picture), Some(info)];
        let soft = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let new = Self {
            berry: kit.pipeline("own shader", &module, ["bolt_berry", "bolt_pixel"], &layouts, &buffers, kit.format, soft, true),
            screen: kit.pipeline("own shader", &module, ["bolt_screen", "bolt_pixel"], &layouts, &[], kit.format, None, false),
            lit: None,
            module,
        };
        // The last one that was opened is closed first.
        let answers = scopes.into_iter().rev().map(|scope| scope.pop());
        // A browser answers later, and nobody can wait for it.
        #[cfg(target_arch = "wasm32")]
        for answer in answers {
            wasm_bindgen_futures::spawn_local(async {
                if let Some(e) = answer.await {
                    crate::page::log(&format!("The graphics card can not use this shader: {e}"));
                }
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(e) = answers.fold(None, |wrong, answer| pollster::block_on(answer).or(wrong)) {
            return Err(format!("The graphics card can not use this shader: {e}"));
        }
        Ok(new)
    }

    /// Makes it ready for berries with a relief.
    pub fn light_up(&mut self, kit: &Kit, info: &wgpu::BindGroupLayout, relief: &wgpu::BindGroupLayout, sprites: &[Option<wgpu::VertexBufferLayout>]) {
        if self.lit.is_none() {
            let mut buffers = sprites.to_vec();
            buffers.push(Some(own_values()));
            let layouts = [Some(kit.camera), Some(kit.picture), Some(info), Some(relief)];
            let soft = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
            self.lit = Some(kit.pipeline("relief", &self.module, ["bolt_berry", "bolt_lit"], &layouts, &buffers, kit.format, soft, true));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "// @bolt blocks: 1, 2\nfn pixel(in: Pixel) -> vec4<f32> {\n    let c = picture(in.uv + noise(in.place) * in.own.x);\n    return vec4(mix(c.rgb, rainbow(in.time), 0.5) * rgb(255, 0, 9), c.a * in.color.a * random(turn(in.screen, 90.0) / in.size));\n}\n";

    #[test]
    fn good_shaders_pass() {
        check(GOOD).unwrap();
        // Looking at the picture in an `if` or a loop is fine too, and own functions are.
        check("const n = 4;\nfn blur(uv: vec2<f32>) -> vec4<f32> {\n  var s = vec4(0.0);\n  for (var i = 0; i < n; i++) { if s.a < 9.0 { s += picture(uv + f32(i) * 0.01); } }\n  return s / f32(n);\n}\nfn pixel(in: Pixel) -> vec4<f32> { return blur(in.uv); }").unwrap();
    }

    #[test]
    fn mistakes_have_a_line_and_words() {
        for (source, words) in [
            ("", "\"pixel\" is missing"),
            ("fn pixel(in: Pixel) -> vec4<f32> {\n  return picture(in.uv) * colr;\n}", "line 2: "),
            ("\n\nfn pixel(in: Pixel) -> vec4<f32> {\n  return 1.0;\n}", "line 4: "),
            ("fn pixel(in: Pixel) -> vec4<f32> {\n  let a = 1.0\n  return vec4(a);\n}", "line 2: There is a ; missing"),
            ("fn pixel(in: Pixel) -> vec4<f32> {\n  return vec4(1.0);", "line 2: "),
            ("fn pixel(uv: vec2<f32>) -> vec4<f32> {\n  return vec4(1.0);\n}", "must get a Pixel"),
            ("@group(3) @binding(0) var<uniform> a: f32;\nfn pixel(in: Pixel) -> vec4<f32> { return vec4(a); }", "line 1: A shader can not have its own @group"),
            ("fn noise(p: f32) -> f32 { return p; }\nfn pixel(in: Pixel) -> vec4<f32> { return vec4(1.0); }", "line 1: "),
            ("@fragment\nfn main() -> @location(0) vec4<f32> { return vec4(1.0); }", "can not have @vertex"),
            ("/* never closed", "line 1: "),
        ] {
            let e = check(source).err().unwrap_or_else(|| panic!("no mistake found in {source}"));
            assert!(e.contains(words), "{source}\n-> {e}");
            assert!(!e.contains("bolt_"), "{e}");
        }
    }
}
