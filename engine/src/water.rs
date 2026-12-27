//! Water: it shows what is behind it, moving, and mirrors what is above it.
//!
//! For that it needs a copy of everything that was drawn before it. The copy is only made in
//! games that have water, once for each kind of water that can be seen.

use crate::eye::Kit;

/// So many rings can run over the water at the same time.
pub const RIPPLES: usize = 16;

/// Where something fell into the water.
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct Ripple {
    pub x: f32,
    /// The height of the surface there. Seen from above: the place itself.
    pub y: f32,
    /// Seconds.
    pub age: f32,
    /// How high it is at first. 0 is none.
    pub high: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Info {
    window: [f32; 2],
    time: f32,
    count: f32,
    ripples: [Ripple; RIPPLES],
}

pub(crate) struct WaterPainter {
    pipeline: wgpu::RenderPipeline,
    info: (wgpu::Buffer, wgpu::BindGroup),
    scene: Option<([u32; 2], wgpu::TextureView, wgpu::BindGroup)>,
}

impl WaterPainter {
    /// `sprites` is how the lists of a berry table are read.
    pub fn new(kit: &Kit, sprites: &[Option<wgpu::VertexBufferLayout>]) -> Self {
        let layout = kit.uniform_layout("water", wgpu::ShaderStages::FRAGMENT);
        let shader = kit.device.create_shader_module(wgpu::include_wgsl!("water.wgsl"));
        let mut buffers = sprites.to_vec();
        buffers.push(Some(crate::shaders::own_values()));
        let layouts = [Some(kit.camera), Some(kit.picture), Some(&layout)];
        let soft = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        Self {
            pipeline: kit.pipeline("water", &shader, ["vertex", "water"], &layouts, &buffers, kit.format, soft, true),
            info: kit.uniform("water", size_of::<Info>(), &layout),
            scene: None,
        }
    }

    pub fn prepare(&mut self, kit: &Kit, time: f32, ripples: &[Ripple]) {
        if self.scene.as_ref().is_none_or(|s| s.0 != kit.size) {
            let view = kit.canvas(kit.size, kit.format);
            let group = kit.picture_group(&view);
            self.scene = Some((kit.size, view, group));
        }
        let mut all = [Ripple::default(); RIPPLES];
        for (to, from) in all.iter_mut().zip(ripples.iter().rev()) {
            *to = *from;
        }
        let info = Info { window: kit.size.map(|s| s as f32), time, count: ripples.len().min(RIPPLES) as f32, ripples: all };
        kit.queue.write_buffer(&self.info.0, 0, bytemuck::bytes_of(&info));
    }

    /// Remembers what was drawn until now.
    pub fn copy(&self, encoder: &mut wgpu::CommandEncoder, from: &wgpu::TextureView) {
        let (size, scene, _) = self.scene.as_ref().expect("was prepared");
        let size = wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 };
        encoder.copy_texture_to_texture(from.texture().as_image_copy(), scene.texture().as_image_copy(), size);
    }

    pub fn set(&self, pass: &mut wgpu::RenderPass) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(2, &self.info.1, &[]);
    }

    pub fn scene(&self) -> &wgpu::BindGroup {
        &self.scene.as_ref().expect("was prepared").2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_numbers_fit_the_shader() {
        assert_eq!(size_of::<Info>(), 16 + 16 * RIPPLES);
        for source in [include_str!("water.wgsl"), include_str!("trails.wgsl"), include_str!("lights.wgsl")] {
            let module = wgpu::naga::front::wgsl::parse_str(source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
            let mut looks = wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::empty());
            looks.validate(&module).unwrap();
        }
    }
}
