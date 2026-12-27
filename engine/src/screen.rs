//! Effects for the whole screen.
//!
//! Vignette, scanlines, flash and fade only paint something over the finished picture. The
//! others have to look at it, so then the game is drawn into a picture first, and that costs
//! more. A game that uses none of them is drawn straight into the window as always.

use crate::eye::{Kit, light};
use crate::shaders::ShaderId;

/// What is done to the whole screen. All 0 is nothing. Change the numbers whenever you like.
#[derive(Clone, Copy, Debug, Default)]
pub struct Screen {
    /// Bright things shine.
    pub glow: f32,
    /// How dark the corners are, from 0 to 1.
    pub vignette: f32,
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
    /// Own shader, with the 4 values it gets.
    pub shader: Option<(ShaderId, [f32; 4])>,
}

impl Screen {
    /// Something is painted over the picture.
    fn over(&self) -> bool {
        self.vignette > 0.0 || self.scanlines > 0.0 || self.fade.1 > 0.0 || self.flash.1 > 0.0
    }

    /// The picture itself is changed.
    fn changes(&self) -> bool {
        self.glow > 0.0 || self.grey > 0.0 || self.block() > 1.0
    }

    pub(crate) fn needed(&self) -> bool {
        self.over() || self.changes()
    }

    /// The game must be drawn into a picture first.
    pub(crate) fn needs_picture(&self, shader: bool) -> bool {
        shader || self.changes()
    }

    fn block(&self) -> f32 {
        if self.blocky > 0.0 { self.blocky * self.unit } else { 0.0 }
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Sent {
    /// What is added, and how much of the picture stays.
    over: [f32; 4],
    size: [f32; 2],
    vignette: f32,
    scanlines: f32,
    line: f32,
    block: f32,
    grey: f32,
    glow: f32,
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
    settings: wgpu::Buffer,
    group: wgpu::BindGroup,
    glow_layout: wgpu::BindGroupLayout,
    size: [u32; 2],
    pictures: [Option<Canvas>; 2],
    /// A quarter as wide and high as the window, and two that are an eighth.
    glow: Option<[Canvas; 3]>,
    nothing: Option<wgpu::BindGroup>,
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
        let glow_layout = kit.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glow"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let one = |fragment| {
            let layouts = [None, Some(kit.picture), Some(&layout)];
            kit.pipeline("screen", &shader, ["whole", fragment], &layouts, &[], kit.format, None, false)
        };
        let all = [None, Some(kit.picture), Some(&layout), Some(&glow_layout)];
        Self {
            // It does not look at the picture, so none has to be there.
            over: kit.pipeline("screen", &shader, ["whole", "over"], &[None, None, Some(&layout)], &[], kit.format, Some(wgpu::BlendState { color: keep, alpha }), true),
            all: kit.pipeline("screen", &shader, ["whole", "all"], &all, &[], kit.format, None, false),
            bright: one("bright"),
            washes: ["smaller", "across", "down"].map(one),
            settings,
            group,
            glow_layout,
            size: [0; 2],
            pictures: [None, None],
            glow: None,
            nothing: None,
        }
    }

    pub fn prepare(&mut self, kit: &Kit, screen: &Screen, shader: bool) {
        if self.size != kit.size {
            (self.size, self.pictures, self.glow) = (kit.size, [None, None], None);
        }
        let canvas = |size: [u32; 2]| {
            let view = kit.canvas(size, kit.format);
            Canvas { group: kit.picture_group(&view), view }
        };
        if screen.needs_picture(shader) {
            self.pictures[0].get_or_insert_with(|| canvas(kit.size));
        }
        if shader && screen.needed() {
            self.pictures[1].get_or_insert_with(|| canvas(kit.size));
        }
        if screen.glow > 0.0 {
            let small = |by: u32| kit.size.map(|s| s.div_ceil(by));
            self.glow.get_or_insert_with(|| [canvas(small(4)), canvas(small(8)), canvas(small(8))]);
        }
        let strong = |(color, strong): ([u8; 3], f32)| (light(color), strong.clamp(0.0, 1.0));
        let ((a, one), (b, two)) = (strong(screen.fade), strong(screen.flash));
        let unit = if screen.unit > 0.0 { screen.unit } else { 1.0 };
        let sent = Sent {
            over: std::array::from_fn(|i| match i {
                3 => (1.0 - one) * (1.0 - two),
                _ => a[i] * one * (1.0 - two) + b[i] * two,
            }),
            size: kit.size.map(|s| s as f32),
            vignette: screen.vignette.clamp(0.0, 1.0),
            scanlines: screen.scanlines.clamp(0.0, 1.0),
            // Whole pixels, or the lines would shimmer.
            line: (unit * 3.0).round().max(3.0),
            block: screen.block(),
            grey: screen.grey.clamp(0.0, 1.0),
            glow: screen.glow.max(0.0),
        };
        kit.queue.write_buffer(&self.settings, 0, bytemuck::bytes_of(&sent));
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
        if let Some([quarter, a, b]) = self.glow.as_ref().filter(|_| screen.glow > 0.0) {
            let steps = [(&self.bright, from, quarter), (&self.washes[0], quarter, a), (&self.washes[1], a, b), (&self.washes[2], b, a)];
            for (pipeline, from, to) in steps {
                let mut pass = kit.pass(encoder, &to.view, None);
                pass.set_pipeline(pipeline);
                pass.set_bind_group(1, &from.group, &[]);
                pass.set_bind_group(2, &self.group, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        let glow = |view: &wgpu::TextureView| {
            kit.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("glow"),
                layout: &self.glow_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }],
            })
        };
        let glowing = match self.glow.as_ref().filter(|_| screen.glow > 0.0) {
            Some([_, a, _]) => glow(&a.view),
            None => self.nothing.get_or_insert_with(|| glow(&kit.canvas([1; 2], kit.format))).clone(),
        };
        let mut pass = kit.pass(encoder, window, None);
        pass.set_pipeline(&self.all);
        pass.set_bind_group(1, &from.group, &[]);
        pass.set_bind_group(2, &self.group, &[]);
        pass.set_bind_group(3, &glowing, &[]);
        pass.draw(0..3, 0..1);
    }
}
