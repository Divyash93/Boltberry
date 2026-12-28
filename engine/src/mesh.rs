//! Pictures that are bent and cut: any number of triangles, for characters with bones.

use crate::gpu::{DEPTH, Stream, TextureId};
use bytemuck::{Pod, Zeroable, cast_slice};

#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct MeshVertex {
    /// A place in the world.
    pub place: [f32; 2],
    /// A place in the picture, 0 to 1 from its upper left corner.
    pub uv: [f32; 2],
    /// Red, green, blue, alpha, as normal screen colours.
    pub color: [u8; 4],
}

/// How a part mixes with what is behind it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mix {
    #[default]
    Normal,
    /// Makes things brighter, like fire.
    Add,
    /// Makes things darker, like a shadow.
    Multiply,
    /// Brighter, but never too bright.
    Screen,
}

/// Triangles in a row that have the same picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshPart {
    pub texture: TextureId,
    pub mix: Mix,
    /// What the dark places of the picture look like. Black changes nothing.
    pub dark: [u8; 3],
    /// Place in [`Mesh::indices`], and how many.
    pub first: u32,
    pub count: u32,
}

/// Is drawn in the place of the berries of a kind, in one go, from the first part to the last.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub vertices: Vec<MeshVertex>,
    /// Three for every triangle.
    pub indices: Vec<u32>,
    pub parts: Vec<MeshPart>,
    /// Only needed if the kind stands: for each character how high its feet are, and its first part.
    pub feet: Vec<(f32, usize)>,
}

impl Mesh {
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
        self.parts.clear();
        self.feet.clear();
    }
}

/// What is the same for all triangles of a part.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Own {
    z: f32,
    /// The last one is 1 for light that is added.
    dark: [u8; 4],
}

/// The buffers of one mesh.
pub(crate) struct MeshBuffers {
    vertices: Stream,
    indices: Stream,
    own: Stream,
}

impl MeshBuffers {
    pub fn new() -> Self {
        Self { vertices: Stream::new(), indices: Stream::for_indices(), own: Stream::new() }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn write(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, mesh: &Mesh, z: f32, direct: bool) {
        if mesh.parts.is_empty() {
            return;
        }
        let own = |p: &MeshPart| Own { z, dark: [p.dark[0], p.dark[1], p.dark[2], (p.mix == Mix::Add) as u8 * 255] };
        let own: Vec<Own> = mesh.parts.iter().map(own).collect();
        self.vertices.write(device, queue, encoder, cast_slice(&mesh.vertices), direct);
        self.indices.write(device, queue, encoder, cast_slice(&mesh.indices), direct);
        self.own.write(device, queue, encoder, cast_slice(&own), direct);
    }
}

/// Made when the first mesh is drawn, so games without one start as quickly as before.
pub(crate) struct MeshPipelines {
    normal: wgpu::RenderPipeline,
    multiply: wgpu::RenderPipeline,
    screen: wgpu::RenderPipeline,
}

impl MeshPipelines {
    pub fn new(device: &wgpu::Device, layout: &wgpu::PipelineLayout, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("mesh.wgsl"));
        let make = |src_factor, dst_factor| {
            let color = wgpu::BlendComponent { src_factor, dst_factor, operation: wgpu::BlendOperation::Add };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("mesh"),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vertex"),
                    compilation_options: Default::default(),
                    buffers: &[
                        Some(wgpu::VertexBufferLayout {
                            array_stride: size_of::<MeshVertex>() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Unorm8x4],
                        }),
                        Some(wgpu::VertexBufferLayout {
                            array_stride: size_of::<Own>() as u64,
                            step_mode: wgpu::VertexStepMode::Instance,
                            attributes: &wgpu::vertex_attr_array![3 => Float32, 4 => Unorm8x4],
                        }),
                    ],
                },
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fragment"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState { color, alpha: wgpu::BlendComponent::OVER }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::BlendFactor::*;
        Self { normal: make(One, OneMinusSrcAlpha), multiply: make(Dst, OneMinusSrcAlpha), screen: make(One, OneMinusSrc) }
    }

    /// Draws a mesh. The camera is set already.
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass,
        mesh: &Mesh,
        buffers: &MeshBuffers,
        textures: &[(wgpu::Texture, wgpu::BindGroup)],
        parts: std::ops::Range<usize>,
    ) {
        if mesh.parts.is_empty() {
            return;
        }
        pass.set_vertex_buffer(0, buffers.vertices.buffer().slice(..));
        pass.set_vertex_buffer(1, buffers.own.buffer().slice(..));
        pass.set_index_buffer(buffers.indices.buffer().slice(..), wgpu::IndexFormat::Uint32);
        for (i, part) in mesh.parts.iter().enumerate().take(parts.end).skip(parts.start) {
            pass.set_pipeline(match part.mix {
                Mix::Normal | Mix::Add => &self.normal,
                Mix::Multiply => &self.multiply,
                Mix::Screen => &self.screen,
            });
            pass.set_bind_group(1, &textures[part.texture.0 as usize].1, &[]);
            pass.draw_indexed(part.first..part.first + part.count, 0, i as u32..i as u32 + 1);
        }
    }
}
