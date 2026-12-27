//! Effects for the whole screen.
//!
//! Vignette, scanlines, flash and fade only paint something over the finished picture. The
//! others have to look at it, so then the game is drawn into a picture first, and that costs
//! more. A game that uses none of them is drawn straight into the window as always.

use crate::eye::{Kit, light};
use crate::shaders::ShaderId;

/// Where an effect that leaves the middle alone begins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Middle {
    /// How big the clear middle is. 1 goes to the edges of the screen.
    pub size: f32,
    /// How far it is from nothing to everything. 0 is a hard edge.
    pub softness: f32,
    /// 0 is like the screen, 1 is a circle, -1 is almost a box.
    pub roundness: f32,
    /// Units of the game, from the middle of the screen.
    pub middle: [f32; 2],
}

/// What is done to the whole screen. The default is nothing. Change the numbers whenever you like.
#[derive(Clone, Copy, Debug)]
pub struct Screen {
    /// 1 is twice as much light, -1 is half.
    pub exposure: f32,
    /// These go from -1 to 1.
    pub brightness: f32,
    pub contrast: f32,
    /// Only the dark parts, and only the bright ones.
    pub shadows: f32,
    pub highlights: f32,
    /// -1 is cold and blue, 1 is warm and orange.
    pub temperature: f32,
    /// -1 is green, 1 is pink.
    pub tint: f32,
    /// More colour, but only where there is little.
    pub vibrance: f32,
    pub saturation: f32,
    /// A colour for the dark, the middle and the bright parts, and how strong it is.
    pub tones: [([u8; 3], f32); 3],

    /// Bright things shine.
    pub glow: f32,
    /// How bright something must be for that, from 0 to 1, and how softly it begins.
    pub glow_from: f32,
    pub glow_soft: f32,
    /// How far it shines, from 0 to 1.
    pub glow_size: f32,
    pub glow_color: [u8; 3],

    pub sharpen: f32,
    /// How thick the edges are, in units of the game.
    pub sharpen_size: f32,
    pub noise: f32,
    /// How big one dot is, in units of the game.
    pub noise_size: f32,
    /// Another number makes other dots. Change it to let them move.
    pub noise_seed: f32,

    /// How dark the corners are, from 0 to 1.
    pub vignette: f32,
    pub vignette_shape: Middle,
    pub vignette_color: [u8; 3],
    /// How far the blur goes, in units of the game.
    pub blur: f32,
    pub blur_shape: Middle,

    /// How grey everything is, from 0 to 1.
    pub grey: f32,
    /// Dark lines like on an old television, from 0 to 1.
    pub scanlines: f32,
    /// Squares of this size, in units of the game.
    pub blocky: f32,
    /// A colour over everything, and how strong it is.
    pub fade: ([u8; 3], f32),
    /// The same once more, over the first one.
    pub flash: ([u8; 3], f32),
    /// Pixels of the window for one unit of the game.
    pub unit: f32,
    /// Only this part of the window: left, top, width and height in pixels. None is all of it.
    pub area: Option<[f32; 4]>,
    /// Own shader, with the 4 values it gets.
    pub shader: Option<(ShaderId, [f32; 4])>,
}

impl Default for Screen {
    fn default() -> Self {
        Self {
            exposure: 0.0,
            brightness: 0.0,
            contrast: 0.0,
            shadows: 0.0,
            highlights: 0.0,
            temperature: 0.0,
            tint: 0.0,
            vibrance: 0.0,
            saturation: 0.0,
            tones: [([128; 3], 0.0); 3],
            glow: 0.0,
            glow_from: 0.5,
            glow_soft: 0.5,
            glow_size: 0.25,
            glow_color: [255; 3],
            sharpen: 0.0,
            sharpen_size: 1.0,
            noise: 0.0,
            noise_size: 1.0,
            noise_seed: 0.0,
            vignette: 0.0,
            vignette_shape: Middle { size: 0.6, softness: 0.8, roundness: 0.0, middle: [0.0; 2] },
            vignette_color: [0; 3],
            blur: 0.0,
            blur_shape: Middle { size: 0.4, softness: 0.6, roundness: 0.0, middle: [0.0; 2] },
            grey: 0.0,
            scanlines: 0.0,
            blocky: 0.0,
            fade: ([0; 3], 0.0),
            flash: ([0; 3], 0.0),
            unit: 1.0,
            area: None,
            shader: None,
        }
    }
}

impl Screen {
    /// Something is painted over the picture.
    fn over(&self) -> bool {
        self.vignette > 0.0 || self.scanlines > 0.0 || self.fade.1 > 0.0 || self.flash.1 > 0.0
    }

    /// Light and colours are changed.
    fn grades(&self) -> bool {
        let numbers = [
            self.exposure, self.brightness, self.contrast, self.shadows, self.highlights, self.temperature, self.tint, self.vibrance, self.saturation, self.noise,
        ];
        numbers.iter().any(|n| *n != 0.0) || self.tones.iter().any(|t| t.1 != 0.0)
    }

    /// The picture itself is changed.
    fn changes(&self) -> bool {
        self.grades() || self.glow > 0.0 || self.grey > 0.0 || self.sharpen > 0.0 || self.blur > 0.0 || self.block() > 1.0
    }

    /// It does something, apart from the own shader.
    pub fn needed(&self) -> bool {
        self.over() || self.changes()
    }

    /// The game must be drawn into a picture first.
    pub(crate) fn needs_picture(&self, shader: bool) -> bool {
        shader || self.changes()
    }

    fn block(&self) -> f32 {
        if self.blocky > 0.0 { self.blocky * self.pixels() } else { 0.0 }
    }

    fn pixels(&self) -> f32 {
        if self.unit > 0.0 { self.unit } else { 1.0 }
    }

    fn sent(&self, size: [f32; 2]) -> Sent {
        let strong = |(color, strong): ([u8; 3], f32)| (light(color), strong.clamp(0.0, 1.0));
        let ((a, one), (b, two)) = (strong(self.fade), strong(self.flash));
        let unit = self.pixels();
        let area = self.area.map_or([0.0, 0.0, size[0], size[1]], |[x, y, w, h]| [x, y, w.max(1.0), h.max(1.0)]);
        let shape = |s: &Middle, strong: f32| [s.size.max(0.0), s.softness.max(0.0), s.roundness.clamp(-1.0, 1.0), strong];
        let middle = |s: &Middle| [s.middle[0] * unit / area[2] * 2.0, -s.middle[1] * unit / area[3] * 2.0];
        let ([vx, vy], [bx, by]) = (middle(&self.vignette_shape), middle(&self.blur_shape));
        let with = |[r, g, b]: [f32; 3], a: f32| [r, g, b, a];

        const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];
        let bright = |c: [f32; 3]| c.iter().zip(LUMA).map(|(c, l)| c * l).sum::<f32>();
        let (warm, pink) = (self.temperature * 0.6, self.tint * 0.4);
        let mut gain = [warm + pink * 0.5, -pink, -warm + pink * 0.5].map(f32::exp2);
        // White changes its colour, but not how bright it is.
        let total = self.exposure.exp2() / bright(gain);
        gain = gain.map(|g| g * total);
        let tone = |(color, strong): ([u8; 3], f32)| {
            let color = color.map(|c| c as f32 / 255.0);
            with(color.map(|c| (c - bright(color)) * strong), 0.0)
        };
        let (from, soft) = (self.glow_from.clamp(0.0, 1.0), self.glow_soft.clamp(0.0, 1.0));
        let grades = self.grades();
        Sent {
            over: std::array::from_fn(|i| match i {
                3 => (1.0 - one) * (1.0 - two),
                _ => a[i] * one * (1.0 - two) + b[i] * two,
            }),
            area,
            vignette: shape(&self.vignette_shape, self.vignette.clamp(0.0, 1.0)),
            blur: shape(&self.blur_shape, (self.blur * unit).clamp(0.0, 200.0)),
            middles: [vx, vy, bx, by],
            vignette_color: with(light(self.vignette_color), 0.0),
            bloom: with(light(self.glow_color), self.glow.max(0.0)),
            bright: [from * (1.0 - soft), from + (1.0 - from) * soft + 0.001, (self.glow_size / USUAL_SIZE).clamp(0.3, 1.0), 0.0],
            gain: with(gain, 0.0),
            light: [
                self.brightness,
                if self.contrast > 0.0 { 1.0 + self.contrast * 1.5 } else { 1.0 + self.contrast.max(-1.0) * 0.8 },
                self.shadows,
                self.highlights,
            ],
            color: [self.vibrance, self.saturation.max(-1.0), self.grey.clamp(0.0, 1.0), grades as u8 as f32],
            tones: self.tones.map(tone),
            sharpen: [self.sharpen.max(0.0), (self.sharpen_size * unit).max(0.5)],
            noise: [self.noise.max(0.0), (self.noise_size * unit).max(1.0)],
            size,
            seed: self.noise_seed,
            scanlines: self.scanlines.clamp(0.0, 1.0),
            // Whole pixels, or the lines would shimmer.
            line: (unit * 3.0).round().max(3.0),
            block: self.block(),
            empty: [0.0; 2],
        }
    }

    /// How much of the next wider shine is mixed into each one. 0 is not needed at all.
    fn wider(&self) -> [f32; WIDER] {
        let more = ((self.glow_size - USUAL_SIZE) / (1.0 - USUAL_SIZE)).clamp(0.0, 1.0) * WIDER as f32;
        std::array::from_fn(|i| (more - i as f32).clamp(0.0, 1.0) * 0.65)
    }
}

/// Up to this size the shine is made in one step. For more, smaller pictures are added.
const USUAL_SIZE: f32 = 0.25;
const WIDER: usize = 3;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Sent {
    /// What is added, and how much of the picture stays.
    over: [f32; 4],
    area: [f32; 4],
    vignette: [f32; 4],
    blur: [f32; 4],
    middles: [f32; 4],
    vignette_color: [f32; 4],
    bloom: [f32; 4],
    bright: [f32; 4],
    gain: [f32; 4],
    light: [f32; 4],
    color: [f32; 4],
    tones: [[f32; 4]; 3],
    sharpen: [f32; 2],
    noise: [f32; 2],
    size: [f32; 2],
    seed: f32,
    scanlines: f32,
    line: f32,
    block: f32,
    empty: [f32; 2],
}

struct Canvas {
    view: wgpu::TextureView,
    group: wgpu::BindGroup,
}

pub(crate) struct Finisher {
    /// Paints over what is there.
    over: wgpu::RenderPipeline,
    /// Reads the whole picture and does everything at once.
    all: wgpu::RenderPipeline,
    /// Bright parts, made smaller. Then smaller again, and washed out in both directions.
    bright: wgpu::RenderPipeline,
    washes: [wgpu::RenderPipeline; 3],
    /// Mixes a smaller picture into a bigger one.
    bigger: wgpu::RenderPipeline,
    blurs: [wgpu::RenderPipeline; 2],
    settings: wgpu::Buffer,
    group: wgpu::BindGroup,
    more_layout: wgpu::BindGroupLayout,
    size: [u32; 2],
    pictures: [Option<Canvas>; 2],
    /// A quarter as wide and high as the window.
    quarter: Option<Canvas>,
    /// Two that are an eighth, two that are half of that, and so on.
    glow: Vec<[Canvas; 2]>,
    /// Two that are half as wide and high as the window.
    blurred: Option<[Canvas; 2]>,
    nothing: Option<wgpu::TextureView>,
}

fn whole(pass: &mut wgpu::RenderPass, pipeline: &wgpu::RenderPipeline, from: &Canvas, settings: &wgpu::BindGroup) {
    pass.set_pipeline(pipeline);
    pass.set_bind_group(1, &from.group, &[]);
    pass.set_bind_group(2, settings, &[]);
    pass.draw(0..3, 0..1);
}

impl Finisher {
    pub fn new(kit: &Kit) -> Self {
        let shader = kit.device.create_shader_module(wgpu::include_wgsl!("screen.wgsl"));
        let layout = kit.uniform_layout("screen", wgpu::ShaderStages::FRAGMENT);
        let (settings, group) = kit.uniform("screen", size_of::<Sent>(), &layout);
        let keep = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::SrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let alpha = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, ..keep };
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let more_layout = kit.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("glow and blur"), entries: &[texture(0), texture(1)] });
        let mixing = |fragment, blend| {
            let layouts = [None, Some(kit.picture), Some(&layout)];
            kit.pipeline("screen", &shader, ["whole", fragment], &layouts, &[], kit.format, blend, false)
        };
        let one = |fragment| mixing(fragment, None);
        let part = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Constant, dst_factor: wgpu::BlendFactor::OneMinusConstant, ..keep };
        let all = [None, Some(kit.picture), Some(&layout), Some(&more_layout)];
        Self {
            // It does not look at the picture, so none has to be there.
            over: kit.pipeline("screen", &shader, ["whole", "over"], &[None, None, Some(&layout)], &[], kit.format, Some(wgpu::BlendState { color: keep, alpha }), true),
            all: kit.pipeline("screen", &shader, ["whole", "all"], &all, &[], kit.format, None, false),
            bright: one("bright"),
            washes: ["smaller", "across", "down"].map(one),
            bigger: mixing("bigger", Some(wgpu::BlendState { color: part, alpha })),
            blurs: ["blur_across", "blur_down"].map(one),
            settings,
            group,
            more_layout,
            size: [0; 2],
            pictures: [None, None],
            quarter: None,
            glow: Vec::new(),
            blurred: None,
            nothing: None,
        }
    }

    pub fn prepare(&mut self, kit: &Kit, screen: &Screen, shader: bool) {
        if self.size != kit.size {
            (self.size, self.pictures, self.quarter, self.blurred) = (kit.size, [None, None], None, None);
            self.glow.clear();
        }
        let canvas = |size: [u32; 2]| {
            let view = kit.canvas(size, kit.format);
            Canvas { group: kit.picture_group(&view), view }
        };
        let small = |by: u32| canvas(kit.size.map(|s| s.div_ceil(by)));
        if screen.needs_picture(shader) {
            self.pictures[0].get_or_insert_with(|| canvas(kit.size));
        }
        if shader && screen.needed() {
            self.pictures[1].get_or_insert_with(|| canvas(kit.size));
        }
        if screen.glow > 0.0 {
            self.quarter.get_or_insert_with(|| small(4));
            let steps = 1 + screen.wider().iter().filter(|w| **w > 0.0).count();
            while self.glow.len() < steps {
                let by = 8 << self.glow.len();
                self.glow.push([small(by), small(by)]);
            }
        }
        if screen.blur > 0.0 {
            self.blurred.get_or_insert_with(|| [small(2), small(2)]);
        }
        kit.queue.write_buffer(&self.settings, 0, bytemuck::bytes_of(&screen.sent(kit.size.map(|s| s as f32))));
    }

    /// Where the game is drawn, if not into the window.
    pub fn target(&self) -> &wgpu::TextureView {
        &self.pictures[0].as_ref().expect("was prepared").view
    }

    /// Paints over everything that was drawn so far.
    pub fn draw_over(&self, pass: &mut wgpu::RenderPass, screen: &Screen) {
        if screen.over() {
            pass.set_pipeline(&self.over);
            pass.set_bind_group(2, &self.group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    /// Brings the picture into the window. `own` draws with the shader of the game.
    pub fn finish(
        &mut self,
        kit: &Kit,
        encoder: &mut wgpu::CommandEncoder,
        window: &wgpu::TextureView,
        screen: &Screen,
        own: Option<impl FnOnce(&mut wgpu::RenderPass)>,
    ) {
        let mut from = self.pictures[0].as_ref().expect("was prepared");
        if let Some(own) = own {
            let next = self.pictures[1].as_ref().filter(|_| screen.needed());
            let mut pass = kit.pass(encoder, next.map_or(window, |n| &n.view), None);
            pass.set_bind_group(1, &from.group, &[]);
            own(&mut pass);
            match next {
                Some(next) => from = next,
                None => return,
            }
        }
        let mut step = |pipeline: &wgpu::RenderPipeline, from: &Canvas, to: &Canvas| {
            whole(&mut kit.pass(encoder, &to.view, None), pipeline, from, &self.group);
        };
        let glowing = screen.glow > 0.0;
        if let Some(quarter) = self.quarter.as_ref().filter(|_| glowing) {
            step(&self.bright, from, quarter);
            let wider = screen.wider();
            let steps = 1 + wider.iter().filter(|w| **w > 0.0).count();
            for i in 0..steps {
                let [a, b] = &self.glow[i];
                step(&self.washes[0], if i == 0 { quarter } else { &self.glow[i - 1][0] }, a);
                step(&self.washes[1], a, b);
                step(&self.washes[2], b, a);
            }
            for i in (1..steps).rev() {
                let mut pass = kit.pass_on(encoder, &self.glow[i - 1][0].view);
                pass.set_blend_constant(wgpu::Color { r: wider[i - 1] as f64, g: wider[i - 1] as f64, b: wider[i - 1] as f64, a: 1.0 });
                whole(&mut pass, &self.bigger, &self.glow[i][0], &self.group);
            }
        }
        if let Some([a, b]) = self.blurred.as_ref().filter(|_| screen.blur > 0.0) {
            for (pipeline, from, to) in [(&self.blurs[0], from, b), (&self.blurs[1], b, a)] {
                whole(&mut kit.pass(encoder, &to.view, None), pipeline, from, &self.group);
            }
        }
        let nothing = self.nothing.get_or_insert_with(|| kit.canvas([1; 2], kit.format));
        let views = [
            self.glow.first().filter(|_| glowing).map_or(&*nothing, |g| &g[0].view),
            self.blurred.as_ref().filter(|_| screen.blur > 0.0).map_or(&*nothing, |b| &b[0].view),
        ];
        let more = kit.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glow and blur"),
            layout: &self.more_layout,
            entries: &[0, 1].map(|i| wgpu::BindGroupEntry { binding: i as u32, resource: wgpu::BindingResource::TextureView(views[i]) }),
        });
        let mut pass = kit.pass(encoder, window, None);
        pass.set_bind_group(3, &more, &[]);
        whole(&mut pass, &self.all, from, &self.group);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_done_until_a_number_is_there() {
        let base = Screen::default();
        assert!(!base.needed() && !base.needs_picture(false));
        let vignette = Screen { vignette: 0.5, scanlines: 0.2, ..base };
        assert!(vignette.needed() && !vignette.needs_picture(false));
        for one in [
            Screen { exposure: -1.0, ..base },
            Screen { highlights: -0.2, ..base },
            Screen { noise: 0.1, ..base },
            Screen { blur: 3.0, ..base },
            Screen { sharpen: 1.0, ..base },
            Screen { tones: [([0; 3], 0.0), ([0; 3], 0.4), ([0; 3], 0.0)], ..base },
        ] {
            assert!(one.needs_picture(false), "{one:?}");
        }
    }

    #[test]
    fn colours_keep_how_bright_white_is() {
        let sent = Screen { temperature: 1.0, tint: -0.6, tones: [([200, 40, 90], 1.0); 3], ..Default::default() }.sent([100.0; 2]);
        let bright = |c: [f32; 4]| c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722;
        assert!((bright(sent.gain) - 1.0).abs() < 1e-4 && sent.gain[0] > sent.gain[2] * 1.5);
        assert!(bright(sent.tones[0]).abs() < 1e-4 && sent.tones[0][0] > 0.0);
        // Pictures on the card are counted in steps of 16 bytes.
        assert_eq!(size_of::<Sent>() % 16, 0);
    }

    #[test]
    fn the_shader_has_no_mistakes() {
        let module = wgpu::naga::front::wgsl::parse_str(include_str!("screen.wgsl")).unwrap_or_else(|e| panic!("{}", e.emit_to_string(include_str!("screen.wgsl"))));
        let mut check = wgpu::naga::valid::Validator::new(Default::default(), Default::default());
        check.validate(&module).unwrap();
        // What is sent is as long as what the shader reads.
        let sent = module.types.iter().find(|t| t.1.name.as_deref() == Some("Screen")).unwrap();
        assert!(matches!(sent.1.inner, wgpu::naga::TypeInner::Struct { span, .. } if span as usize == size_of::<Sent>()));
    }

    #[test]
    fn a_wide_glow_uses_more_steps() {
        let wider = |glow_size| Screen { glow_size, ..Default::default() }.wider();
        assert_eq!(wider(0.25), [0.0; 3]);
        assert!(wider(0.5)[0] > 0.6 && wider(0.5)[2] == 0.0 && wider(1.0)[2] > 0.6);
    }
}
