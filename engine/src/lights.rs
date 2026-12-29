//! Lights in the dark.
//!
//! All lights are added up in a small picture, a quarter as wide and high as the window.
//! Then everything behind it is multiplied with that. A light has soft edges, so nobody can
//! see that the picture is small, and 16 times fewer pixels have to be worked out.

use crate::eye::Kit;
use crate::shadows::{AROUND, Blocks, Side, Way};
use glam::Vec2;

/// How many times smaller than the window the picture with the lights is.
const SMALLER: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Light {
    pub at: Vec2,
    /// How far it shines.
    pub reach: f32,
    /// Amounts of light. More than 1 makes things brighter than they are.
    pub color: [f32; 3],
    /// Where its beam goes, and half of how wide it is, both in radians. [`Light::AROUND`] is a
    /// lamp that shines in all directions.
    pub beam: [f32; 2],
}

impl Light {
    pub const AROUND: [f32; 2] = [0.0, 4.0];
}

/// The sun: everything that stops light throws a shadow in the same direction.
#[derive(Clone, Copy, Debug)]
pub struct Sun {
    /// From the beginning of a shadow to its end.
    pub way: Vec2,
    /// How much of the daylight is missing there, from 0 to 1.
    pub strong: f32,
    /// What can be seen: the middle, and how far it is to the farthest corner.
    pub seen: (Vec2, f32),
}

/// All lights of this frame. Fill them again in every frame.
pub struct Lights {
    /// Those in the world, and those that stay on the screen when the camera moves.
    pub shining: [Vec<Light>; 2],
    /// The light where no lamp is. All 1 is normal daylight.
    pub everywhere: [f32; 3],
    /// None throws no shadows.
    pub sun: Option<Sun>,
    /// What makes shadows for the lamps in the world, and for the sun.
    pub blocks: Blocks,
}

/// More lamps than this have no shadows. The graphics card can not take more lines.
const MOST_LINES: usize = 1024;

/// A lamp for the graphics card.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Lamp {
    light: Light,
    /// Its line of [`Way`]s. Less than 0 is none.
    line: f32,
}

impl Default for Lights {
    fn default() -> Self {
        Self { shining: Default::default(), everywhere: [1.0; 3], sun: None, blocks: Blocks::default() }
    }
}

impl Lights {
    pub(crate) fn needed(&self) -> bool {
        self.everywhere != [1.0; 3] || self.sun.is_some() || self.shining.iter().any(|l| !l.is_empty())
    }
}

pub(crate) struct Lamps {
    shine: wgpu::RenderPipeline,
    multiply: wgpu::RenderPipeline,
    lights: Option<wgpu::Buffer>,
    picture: Option<([u32; 2], wgpu::TextureView, wgpu::BindGroup)>,
    /// Paints where the light comes from, and the picture of that. Only for a relief.
    aim: wgpu::RenderPipeline,
    aims: Option<([u32; 2], wgpu::TextureView)>,
    /// How far the lamps shine in every direction, line by line.
    ways: (wgpu::Texture, wgpu::BindGroup),
    ways_layout: wgpu::BindGroupLayout,
    list: Vec<Lamp>,
    lines: Vec<Way>,
    sun: Option<Shades>,
}

/// The shadows of the sun. They are painted into a picture of their own first, so where two lie
/// on each other it does not get darker, and their edges can be made soft.
struct Shades {
    throw: wgpu::RenderPipeline,
    dim: wgpu::RenderPipeline,
    sides: Vec<Side>,
    buffer: Option<wgpu::Buffer>,
    picture: Option<([u32; 2], wgpu::TextureView, wgpu::BindGroup)>,
}

/// How many times smaller than the window the picture with the shadows of the sun is.
const SUN_SMALLER: u32 = 2;

impl Shades {
    fn new(kit: &Kit) -> Self {
        let shader = kit.device.create_shader_module(wgpu::include_wgsl!("lights.wgsl"));
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Side>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x3],
        })];
        let blend = |src_factor, dst_factor, operation| {
            let part = wgpu::BlendComponent { src_factor, dst_factor, operation };
            Some(wgpu::BlendState { color: part, alpha: part })
        };
        let most = blend(wgpu::BlendFactor::One, wgpu::BlendFactor::One, wgpu::BlendOperation::Max);
        let times = blend(wgpu::BlendFactor::Zero, wgpu::BlendFactor::Src, wgpu::BlendOperation::Add);
        Self {
            throw: kit.pipeline("sun", &shader, ["side", "shaded"], &[Some(kit.camera)], &buffers, wgpu::TextureFormat::R8Unorm, most, false),
            dim: kit.pipeline("sun", &shader, ["whole", "dim"], &[None, Some(kit.picture)], &[], wgpu::TextureFormat::Rgba16Float, times, false),
            sides: Vec::new(),
            buffer: None,
            picture: None,
        }
    }

    fn paint(&mut self, kit: &Kit, encoder: &mut wgpu::CommandEncoder, lights: &Lights, sun: &Sun, camera: &wgpu::BindGroup) {
        lights.blocks.sides(sun, &mut self.sides);
        let bytes: &[u8] = bytemuck::cast_slice(&self.sides);
        if self.buffer.as_ref().is_none_or(|b| b.size() < bytes.len() as u64) {
            self.buffer = Some(kit.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("sun"),
                size: (bytes.len() as u64).next_power_of_two().max(4096),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        let size = kit.size.map(|s| s.div_ceil(SUN_SMALLER));
        if self.picture.as_ref().is_none_or(|p| p.0 != size) {
            let view = kit.canvas(size, wgpu::TextureFormat::R8Unorm);
            let group = kit.picture_group(&view);
            self.picture = Some((size, view, group));
        }
        let mut pass = kit.pass(encoder, &self.picture.as_ref().unwrap().1, Some(wgpu::Color::TRANSPARENT));
        if !self.sides.is_empty() {
            kit.queue.write_buffer(self.buffer.as_ref().unwrap(), 0, bytes);
            pass.set_pipeline(&self.throw);
            pass.set_bind_group(0, camera, &[]);
            pass.set_vertex_buffer(0, self.buffer.as_ref().unwrap().slice(..));
            pass.draw(0..4, 0..self.sides.len() as u32);
        }
    }
}

fn ways(kit: &Kit, layout: &wgpu::BindGroupLayout, lines: u32) -> (wgpu::Texture, wgpu::BindGroup) {
    let texture = kit.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shadows"),
        size: wgpu::Extent3d { width: AROUND as u32, height: lines, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let group = kit.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shadows"),
        layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&texture.create_view(&Default::default())) }],
    });
    (texture, group)
}

impl Lamps {
    pub fn new(kit: &Kit) -> Self {
        const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
        let shader = kit.device.create_shader_module(wgpu::include_wgsl!("lights.wgsl"));
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Lamp>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32],
        })];
        let blend = |src_factor, dst_factor| {
            let part = wgpu::BlendComponent { src_factor, dst_factor, operation: wgpu::BlendOperation::Add };
            Some(wgpu::BlendState { color: part, alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, ..part } })
        };
        let add = blend(wgpu::BlendFactor::One, wgpu::BlendFactor::One);
        // Twice the light times the picture, so a lamp can also make things brighter.
        let twice = blend(wgpu::BlendFactor::Dst, wgpu::BlendFactor::Src);
        let ways_layout = kit.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadows"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let lamp = |fragment| kit.pipeline("lights", &shader, ["lamp", fragment], &[Some(kit.camera), None, Some(&ways_layout)], &buffers, FORMAT, add, false);
        Self {
            shine: lamp("shine"),
            aim: lamp("aim"),
            multiply: kit.pipeline("dark", &shader, ["whole", "multiply"], &[None, Some(kit.picture)], &[], kit.format, twice, true),
            lights: None,
            picture: None,
            aims: None,
            ways: ways(kit, &ways_layout, 1),
            ways_layout,
            list: Vec::new(),
            lines: Vec::new(),
            sun: None,
        }
    }

    /// Finds out how far the lamps shine, and sends that and the lamps to the graphics card.
    fn send(&mut self, kit: &Kit, lights: &Lights) {
        self.list.clear();
        let mut lines = 0;
        for (fixed, lights_) in lights.shining.iter().enumerate() {
            for light in lights_ {
                let mut line = -1.0;
                if fixed == 0 && lines < MOST_LINES && !lights.blocks.is_empty() {
                    if self.lines.len() < (lines + 1) * AROUND {
                        self.lines.resize((lines + 1) * AROUND, [0.0; 4]);
                    }
                    if lights.blocks.look_around(light.at, light.reach, &mut self.lines[lines * AROUND..][..AROUND]) {
                        line = lines as f32;
                        lines += 1;
                    }
                }
                self.list.push(Lamp { light: *light, line });
            }
        }
        if lines > 0 {
            if (self.ways.0.height() as usize) < lines {
                self.ways = ways(kit, &self.ways_layout, lines.next_power_of_two() as u32);
            }
            let bytes = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some((AROUND * size_of::<Way>()) as u32), rows_per_image: None };
            let size = wgpu::Extent3d { width: AROUND as u32, height: lines as u32, depth_or_array_layers: 1 };
            kit.queue.write_texture(self.ways.0.as_image_copy(), bytemuck::cast_slice(&self.lines[..lines * AROUND]), bytes, size);
        }
        let bytes: &[u8] = bytemuck::cast_slice(&self.list);
        if self.lights.as_ref().is_none_or(|b| b.size() < bytes.len() as u64) {
            self.lights = Some(kit.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("lights"),
                size: (bytes.len() as u64).next_power_of_two().max(1024),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if !bytes.is_empty() {
            kit.queue.write_buffer(self.lights.as_ref().unwrap(), 0, bytes);
        }
    }

    /// Paints the small picture. With `relief` also one of where the light comes from.
    pub fn paint(&mut self, kit: &Kit, encoder: &mut wgpu::CommandEncoder, lights: &Lights, cameras: [&wgpu::BindGroup; 2], relief: bool) {
        self.send(kit, lights);
        if let Some(sun) = &lights.sun {
            self.sun.get_or_insert_with(|| Shades::new(kit)).paint(kit, encoder, lights, sun, cameras[0]);
        }
        // Without lamps it is the same everywhere, so one pixel is enough.
        let size = if self.list.is_empty() && lights.sun.is_none() { [1; 2] } else { kit.size.map(|s| s.div_ceil(SMALLER)) };
        if self.picture.as_ref().is_none_or(|p| p.0 != size) {
            let view = kit.canvas(size, wgpu::TextureFormat::Rgba16Float);
            let group = kit.picture_group(&view);
            self.picture = Some((size, view, group));
        }
        let [r, g, b] = lights.everywhere.map(|c| c.max(0.0) as f64);
        let mut pass = kit.pass(encoder, &self.picture.as_ref().unwrap().1, Some(wgpu::Color { r, g, b, a: 1.0 }));
        // Before the lamps, because they shine into these shadows.
        if let Some(shades) = self.sun.as_ref().filter(|s| lights.sun.is_some() && !s.sides.is_empty()) {
            pass.set_pipeline(&shades.dim);
            pass.set_bind_group(1, &shades.picture.as_ref().unwrap().2, &[]);
            pass.draw(0..3, 0..1);
        }
        self.lamps(pass, &self.shine, lights, cameras);
        if relief {
            if self.aims.as_ref().is_none_or(|p| p.0 != size) {
                self.aims = Some((size, kit.canvas(size, wgpu::TextureFormat::Rgba16Float)));
            }
            // The sun shines from the same side everywhere, and from above.
            let from = lights.sun.map_or(wgpu::Color::TRANSPARENT, |sun| {
                let much = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                let way = (-sun.way.normalize_or_zero()).extend(0.8).normalize().as_dvec3() * much;
                wgpu::Color { r: way.x, g: way.y, b: much, a: 1.0 }
            });
            let pass = kit.pass(encoder, &self.aims.as_ref().unwrap().1, Some(from));
            self.lamps(pass, &self.aim, lights, cameras);
        }
    }

    fn lamps(&self, mut pass: wgpu::RenderPass, how: &wgpu::RenderPipeline, lights: &Lights, cameras: [&wgpu::BindGroup; 2]) {
        if self.list.is_empty() {
            return;
        }
        pass.set_pipeline(how);
        pass.set_bind_group(2, &self.ways.1, &[]);
        pass.set_vertex_buffer(0, self.lights.as_ref().unwrap().slice(..));
        let world = lights.shining[0].len() as u32;
        for (part, camera) in [0..world, world..self.list.len() as u32].into_iter().zip(cameras) {
            if !part.is_empty() {
                pass.set_bind_group(0, camera, &[]);
                pass.draw(0..4, part);
            }
        }
    }

    /// The pictures of how much light there is, and where it comes from.
    pub fn views(&self) -> Option<[&wgpu::TextureView; 2]> {
        Some([&self.picture.as_ref()?.1, &self.aims.as_ref()?.1])
    }

    /// Makes everything that was drawn so far as dark as it is.
    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        pass.set_pipeline(&self.multiply);
        pass.set_bind_group(1, &self.picture.as_ref().expect("was painted").2, &[]);
        pass.draw(0..3, 0..1);
    }
}
