//! Pictures of a video. They come as brightness and colour apart, which is less than half of the
//! bytes, and the graphics card paints them into a normal picture. So everything that can show a
//! picture can show a video.

use crate::gpu::TextureId;

/// One picture of a video.
#[derive(Clone, Copy, Debug)]
pub struct VideoPicture<'a> {
    pub width: u32,
    pub height: u32,
    /// The brightness of every pixel.
    pub bright: &'a [u8],
    /// Two bytes of colour for every 2 x 2 pixels. Half as wide and high, rounded up.
    pub tint: &'a [u8],
    /// Rows of a matrix that turns them into red, green and blue.
    pub colors: [[f32; 4]; 3],
}

const SHADER: &str = "
@group(0) @binding(0) var bright: texture_2d<f32>;
@group(0) @binding(1) var tint: texture_2d<f32>;
@group(0) @binding(2) var<uniform> colors: array<vec4<f32>, 3>;

@vertex
fn vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // One triangle that is bigger than the picture.
    return vec4<f32>(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

fn light(c: vec3<f32>) -> vec3<f32> {
    let bright = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(bright, c / 12.92, c <= vec3<f32>(0.04045));
}

@fragment
fn fragment(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<u32>(at.xy);
    let c = vec4<f32>(textureLoad(bright, pixel, 0).r, textureLoad(tint, pixel / 2u, 0).rg, 1.0);
    let rgb = vec3<f32>(dot(colors[0], c), dot(colors[1], c), dot(colors[2], c));
    return vec4<f32>(light(saturate(rgb)), 1.0);
}
";

/// What the card keeps for one video.
struct Reel {
    id: TextureId,
    size: [u32; 2],
    planes: [wgpu::Texture; 2],
    colors: wgpu::Buffer,
    group: wgpu::BindGroup,
    target: wgpu::TextureView,
}

pub(crate) struct VideoPainter {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    reels: Vec<Reel>,
}

impl VideoPainter {
    pub fn new(device: &wgpu::Device) -> Self {
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let colors = wgpu::BindGroupLayoutEntry {
            binding: 2,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("video"),
            entries: &[texture(0), texture(1), colors],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("video"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("video"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("video"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::TextureFormat::Rgba8UnormSrgb.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self { layout, pipeline, reels: Vec::new() }
    }

    /// Paints a picture. Gives back a new texture if the one for this id does not fit.
    pub fn paint(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, id: TextureId, p: &VideoPicture) -> Option<wgpu::Texture> {
        let half = [p.width.div_ceil(2), p.height.div_ceil(2)];
        let fits = p.bright.len() == (p.width * p.height) as usize && p.tint.len() == (half[0] * half[1] * 2) as usize;
        let most = device.limits().max_texture_dimension_2d;
        if !fits || p.width == 0 || p.height == 0 || p.width.max(p.height) > most {
            return None;
        }
        let mut new = None;
        if !self.reels.iter().any(|r| r.id == id && r.size == [p.width, p.height]) {
            self.reels.retain(|r| r.id != id);
            let texture = |[width, height]: [u32; 2], format, more| {
                device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("video"),
                    size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | more,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
            };
            let copy = wgpu::TextureUsages::COPY_DST;
            let planes = [
                texture([p.width, p.height], wgpu::TextureFormat::R8Unorm, copy),
                texture(half, wgpu::TextureFormat::Rg8Unorm, copy),
            ];
            let to = texture([p.width, p.height], wgpu::TextureFormat::Rgba8UnormSrgb, copy | wgpu::TextureUsages::RENDER_ATTACHMENT);
            let colors = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("video"),
                size: 48,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let views = [0, 1].map(|i: usize| planes[i].create_view(&Default::default()));
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("video"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&views[0]) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&views[1]) },
                    wgpu::BindGroupEntry { binding: 2, resource: colors.as_entire_binding() },
                ],
            });
            let target = to.create_view(&Default::default());
            self.reels.push(Reel { id, size: [p.width, p.height], planes, colors, group, target });
            new = Some(to);
        }
        let reel = self.reels.iter().find(|r| r.id == id).expect("just made");
        for (plane, bytes, [width, height], each) in
            [(&reel.planes[0], p.bright, [p.width, p.height], 1), (&reel.planes[1], p.tint, half, 2)]
        {
            let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * each), rows_per_image: None };
            let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
            queue.write_texture(plane.as_image_copy(), bytes, layout, size);
        }
        queue.write_buffer(&reel.colors, 0, bytemuck::cast_slice(&p.colors));
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("video"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &reel.target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &reel.group, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit([encoder.finish()]);
        new
    }
}
