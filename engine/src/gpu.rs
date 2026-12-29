use crate::berries::{OWN, Table};
use crate::crowd::{Crowd, Run};
use crate::near::Near;
use crate::camera::Camera;
use crate::eye::{Drawer, Kit, Sight, Sized};
use crate::mesh::{MeshBuffers, MeshPipelines};
use crate::picture::{FRAME_LEVELS, Picture, dimmed, smaller_and_smaller};
use crate::shaders::ShaderId;
use crate::sprites::Look;
use bytemuck::cast_slice;
use glam::{Mat4, Vec2};
use crate::video::{VideoPainter, VideoPicture};
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;
use winit::window::Window;

pub(crate) const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Names a loaded picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextureId(pub(crate) u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    /// Smooth, see-through edges. Sprites are painted in list order, one over another.
    Soft,
    /// Every pixel is fully there or not there. Order does not matter, z decides.
    Cutout,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// Sharp pixels, for pixel art.
    Sharp,
    Smooth,
}

/// What the engine is running on, for speed reports.
#[derive(Clone, Debug)]
pub struct GpuInfo {
    pub name: String,
    pub backend: String,
    pub present_mode: String,
    /// True when sprites are written straight into memory the graphics card reads.
    pub direct_upload: bool,
}

/// A buffer that is refilled every frame without waiting for the graphics card.
///
/// Filled buffers go to the card and come back through a channel once it is done with
/// them, so after a few frames no new memory is allocated.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct Stream {
    size: u64,
    free: Vec<wgpu::Buffer>,
    sender: mpsc::Sender<wgpu::Buffer>,
    receiver: mpsc::Receiver<wgpu::Buffer>,
    in_use: Option<wgpu::Buffer>,
    /// Only on cards with their own memory: the fast copy the card draws from.
    on_card: Option<wgpu::Buffer>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Stream {
    pub fn new() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self { size: 0, free: Vec::new(), sender, receiver, in_use: None, on_card: None }
    }

    /// For the numbers of corners. Only a browser cares about the difference.
    pub fn for_indices() -> Self {
        Self::new()
    }

    pub fn write(
        &mut self,
        device: &wgpu::Device,
        _: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        bytes: &[u8],
        direct: bool,
    ) {
        self.recycle();
        let needed = bytes.len() as u64;
        if needed > self.size {
            self.size = needed.next_power_of_two().max(4096);
            self.free.clear();
            self.on_card = (!direct).then(|| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("sprites on card"),
                    size: self.size,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            });
        }
        let size = self.size;
        self.free.extend(self.receiver.try_iter().filter(|b| b.size() == size));

        let extra = if direct { wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::INDEX } else { wgpu::BufferUsages::COPY_SRC };
        let buffer = self.free.pop().unwrap_or_else(|| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("sprite upload"),
                size,
                usage: wgpu::BufferUsages::MAP_WRITE | extra,
                mapped_at_creation: true,
            })
        });
        buffer
            .slice(..needed)
            .get_mapped_range_mut()
            .expect("upload buffer is mapped")
            .copy_from_slice(bytes);
        buffer.unmap();
        if let Some(on_card) = &self.on_card {
            encoder.copy_buffer_to_buffer(&buffer, 0, on_card, 0, needed);
        }
        self.in_use = Some(buffer);
    }

    pub fn buffer(&self) -> &wgpu::Buffer {
        self.on_card.as_ref().or(self.in_use.as_ref()).expect("stream was written")
    }

    /// Gives up the last buffer. It returns when the card is finished with it.
    fn recycle(&mut self) {
        if let Some(buffer) = self.in_use.take() {
            let sender = self.sender.clone();
            let back = buffer.clone();
            buffer.slice(..).map_async(wgpu::MapMode::Write, move |result| {
                if result.is_ok() {
                    let _ = sender.send(back);
                }
            });
        }
    }
}

/// The same for a browser. It has its own way to do this, and nobody else may wait for memory.
#[cfg(target_arch = "wasm32")]
pub(crate) struct Stream {
    kind: wgpu::BufferUsages,
    buffer: Option<wgpu::Buffer>,
}

#[cfg(target_arch = "wasm32")]
impl Stream {
    pub fn new() -> Self {
        Self { kind: wgpu::BufferUsages::VERTEX, buffer: None }
    }

    /// WebGL wants to know which buffers have the numbers of corners. They can not be used for more.
    pub fn for_indices() -> Self {
        Self { kind: wgpu::BufferUsages::INDEX, buffer: None }
    }

    pub fn write(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, _: &mut wgpu::CommandEncoder, bytes: &[u8], _: bool) {
        let needed = bytes.len() as u64;
        if self.buffer.as_ref().is_none_or(|b| b.size() < needed) {
            self.buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("sprites"),
                size: needed.next_power_of_two().max(4096),
                usage: self.kind | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        queue.write_buffer(self.buffer(), 0, bytes);
    }

    pub fn buffer(&self) -> &wgpu::Buffer {
        self.buffer.as_ref().expect("stream was written")
    }
}

/// Where one more camera draws.
struct InsetPicture {
    picture: TextureId,
    size: [u32; 2],
    view: wgpu::TextureView,
    depth: wgpu::TextureView,
    own: Sized,
}

struct BatchBuffers {
    /// x, y, z and angle.
    places: [Stream; OWN],
    looks: Option<wgpu::Buffer>,
    /// How many berries are in there, when those outside of the picture were left out.
    near: Option<u32>,
    /// How far the biggest berry reaches.
    far: f32,
    /// Only for kinds that are drawn as a mesh.
    mesh: Option<MeshBuffers>,
}

/// What a second window is drawn on.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct Glass {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    depth: wgpu::TextureView,
    camera: (wgpu::Buffer, wgpu::BindGroup),
}

pub(crate) struct Gpu {
    /// For second windows.
    #[cfg(not(target_arch = "wasm32"))]
    maker: (wgpu::Instance, wgpu::Adapter),
    /// These kinds are needed whole, also what the camera does not see: a second window shows them.
    pub whole: Vec<crate::KindId>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    /// How big the picture is that is drawn now: the window, or what another camera sees.
    size: [u32; 2],
    insets: Vec<InsetPicture>,
    /// How everything is drawn: light is mixed like real light, and stored as screen colours.
    format: wgpu::TextureFormat,
    depth: wgpu::TextureView,
    /// One that moves, and one for berries that stay in their place on the screen.
    cameras: [(wgpu::Buffer, wgpu::BindGroup); 2],
    /// One for each copy of a far layer, and which of them belong to which table.
    far: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    far_of: Vec<Option<std::ops::Range<usize>>>,
    camera_layout: wgpu::BindGroupLayout,
    texture_layout: wgpu::BindGroupLayout,
    /// Particles, lights, screen effects and own shaders.
    drawer: Drawer,
    textures: Vec<(wgpu::Texture, wgpu::BindGroup)>,
    soft: wgpu::RenderPipeline,
    cutout: wgpu::RenderPipeline,
    batches: Vec<BatchBuffers>,
    crowd: Crowd,
    near: Near,
    layout: wgpu::PipelineLayout,
    meshes: Option<MeshPipelines>,
    videos: Option<VideoPainter>,
    pub info: GpuInfo,
}

impl Gpu {
    pub async fn new(window: Arc<Window>, vsync: bool) -> Result<Self, String> {
        // WGPU_BACKEND=vulkan or dx12 picks a graphics system by hand, for comparing.
        let wanted = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        #[cfg(not(target_arch = "wasm32"))]
        let instance = wgpu::Instance::new(wanted);
        // WebGPU if this browser really can do it, or else WebGL.
        #[cfg(target_arch = "wasm32")]
        let instance = wgpu::util::new_instance_with_webgpu_detection(wanted).await;
        let size = window.inner_size();
        let surface = instance.create_surface(window).map_err(|e| e.to_string())?;
        let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            ..Default::default()
        })
        .await
        .map_err(|e| format!("no usable graphics card found: {e}"))?;
        let adapter_info = adapter.get_info();

        // Built-in graphics share memory with the CPU, so the extra copy can be skipped.
        // BOLTBERRY_UPLOAD=copy turns that off, for comparing.
        let direct = cfg!(not(target_arch = "wasm32"))
            && adapter_info.device_type == wgpu::DeviceType::IntegratedGpu
            && adapter.features().contains(wgpu::Features::MAPPABLE_PRIMARY_BUFFERS)
            && std::env::var("BOLTBERRY_UPLOAD").as_deref() != Ok("copy");
        let (device, queue) =
            adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("boltberry"),
                required_features: if direct {
                    wgpu::Features::MAPPABLE_PRIMARY_BUFFERS
                } else {
                    wgpu::Features::empty()
                },
                required_limits: adapter.limits(),
                ..Default::default()
            })
            .await
            .map_err(|e| e.to_string())?;
        // One mistake must not end the whole game.
        #[cfg(target_arch = "wasm32")]
        device.on_uncaptured_error(Arc::new(|e: wgpu::Error| crate::page::log(&e.to_string())));

        let caps = surface.get_capabilities(&adapter);
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("this graphics card cannot draw to the window")?;
        if let Some(f) = caps.formats.iter().find(|f| f.has_srgb_suffix()) {
            config.format = *f;
        }
        let mut format = config.format;
        // With WebGPU the picture on the page has no such format, but it can be drawn on as if it had.
        if cfg!(target_arch = "wasm32") && !format.has_srgb_suffix() {
            format = format.add_srgb_suffix();
            config.view_formats.push(format);
        }
        config.present_mode = if vsync {
            wgpu::PresentMode::Fifo
        } else {
            [wgpu::PresentMode::Immediate, wgpu::PresentMode::Mailbox]
                .into_iter()
                .find(|m| caps.present_modes.contains(m))
                .unwrap_or(wgpu::PresentMode::Fifo)
        };
        surface.configure(&device, &config);

        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("camera"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let cameras = [(); 2].map(|_| new_camera(&device, &camera_layout));
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("picture"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let shader = device.create_shader_module(wgpu::include_wgsl!("sprite.wgsl"));
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sprites"),
            bind_group_layouts: &[Some(&camera_layout), Some(&texture_layout)],
            immediate_size: 0,
        });
        let pipeline = |blend: Blend| {
            let soft = blend == Blend::Soft;
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("sprites"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vertex"),
                    compilation_options: Default::default(),
                    buffers: &sprite_lists(),
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(!soft),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(if soft { "soft" } else { "cutout" }),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: soft.then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let (soft, cutout) = (pipeline(Blend::Soft), pipeline(Blend::Cutout));

        Ok(Self {
            depth: depth_view(&device, [config.width, config.height]),
            info: GpuInfo {
                name: adapter_info.name,
                backend: format!("{:?}", adapter_info.backend),
                present_mode: format!("{:?}", config.present_mode),
                direct_upload: direct,
            },
            #[cfg(not(target_arch = "wasm32"))]
            maker: (instance, adapter),
            whole: Vec::new(),
            surface,
            device,
            queue,
            size: [config.width, config.height],
            insets: Vec::new(),
            config,
            format,
            cameras,
            far: Vec::new(),
            far_of: Vec::new(),
            camera_layout,
            texture_layout,
            drawer: Drawer::default(),
            textures: Vec::new(),
            soft,
            cutout,
            batches: Vec::new(),
            crowd: Crowd::default(),
            near: Near::default(),
            layout,
            meshes: None,
            videos: None,
        })
    }

    #[cfg(target_arch = "wasm32")]
    pub fn size(&self) -> [u32; 2] {
        [self.config.width, self.config.height]
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return; // Minimised.
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.size = [width, height];
        self.depth = depth_view(&self.device, self.size);
    }

    /// Adds a picture made of red, green, blue, alpha bytes.
    pub fn add_texture(&mut self, width: u32, height: u32, rgba: &[u8], filter: Filter) -> TextureId {
        let texture = self.make_texture(width, height, rgba, filter, usize::MAX);
        self.textures.push(texture);
        TextureId(self.textures.len() as u32 - 1)
    }

    /// Adds an empty picture that is painted later with `update_texture`.
    pub fn add_sheet(&mut self, size: u32) -> TextureId {
        let empty = vec![0; (size * size * 4) as usize];
        let texture = self.make_texture(size, size, &empty, Filter::Smooth, 1);
        self.textures.push(texture);
        TextureId(self.textures.len() as u32 - 1)
    }

    /// Puts another picture in the place of an old one.
    pub fn replace_texture(&mut self, id: TextureId, width: u32, height: u32, rgba: &[u8], filter: Filter) {
        self.textures[id.0 as usize] =
            self.make_texture(width, height, rgba, filter, usize::MAX);
    }

    /// Puts the frames of an animation in the place of an old picture.
    pub fn replace_frames(&mut self, id: TextureId, Picture { width, height, rgba }: &Picture, filter: Filter) {
        self.textures[id.0 as usize] = self.make_texture(*width, *height, rgba, filter, FRAME_LEVELS);
    }

    fn make_texture(
        &self,
        width: u32,
        height: u32,
        rgba: &[u8],
        filter: Filter,
        most_levels: usize,
    ) -> (wgpu::Texture, wgpu::BindGroup) {
        assert_eq!(rgba.len(), width as usize * height as usize * 4, "picture needs 4 bytes per pixel");
        let levels = if filter == Filter::Smooth && most_levels > 1 {
            let mut levels = smaller_and_smaller(width, height, rgba);
            levels.truncate(most_levels);
            levels
        } else {
            vec![(width, height, dimmed(rgba))]
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("picture"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        for (level, (width, height, bytes)) in levels.into_iter().enumerate() {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo { mip_level: level as u32, ..texture.as_image_copy() },
                &bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: None,
                },
                wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            );
        }
        let group = self.show(&texture, filter);
        (texture, group)
    }

    /// What a shader needs to read this picture.
    fn show(&self, texture: &wgpu::Texture, filter: Filter) -> wgpu::BindGroup {
        let mode = match filter {
            Filter::Sharp => wgpu::FilterMode::Nearest,
            Filter::Smooth => wgpu::FilterMode::Linear,
        };
        let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: mode,
            min_filter: mode,
            // Blending two sizes of a picture (Linear) made drawing 14% slower.
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("picture"),
            layout: &self.texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&texture.create_view(&Default::default())),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        })
    }

    /// Shows a picture of a video in the place of an old picture.
    pub fn update_video(&mut self, id: TextureId, picture: &VideoPicture) {
        let videos = self.videos.get_or_insert_with(|| VideoPainter::new(&self.device));
        if let Some(new) = videos.paint(&self.device, &self.queue, id, picture) {
            let group = self.show(&new, Filter::Smooth);
            self.textures[id.0 as usize] = (new, group);
        }
    }

    /// Paints over a part of a picture.
    pub fn update_texture(&mut self, id: TextureId, [x, y]: [u32; 2], [width, height]: [u32; 2], rgba: &[u8]) {
        let mut place = self.textures[id.0 as usize].0.as_image_copy();
        place.origin = wgpu::Origin3d { x, y, z: 0 };
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: None,
        };
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        self.queue.write_texture(place, &dimmed(rgba), layout, size);
    }

    /// Gets the next picture to draw on. This is where we wait if the card is behind.
    /// `None` means the window cannot be drawn to right now.
    pub fn begin(&mut self) -> Option<wgpu::SurfaceTexture> {
        use wgpu::CurrentSurfaceTexture as Next;
        match self.surface.get_current_texture() {
            Next::Success(frame) | Next::Suboptimal(frame) => Some(frame),
            Next::Outdated | Next::Lost => {
                self.surface.configure(&self.device, &self.config);
                None
            }
            Next::Timeout | Next::Occluded | Next::Validation => None,
        }
    }

    fn kit(&self) -> Kit<'_> {
        Kit {
            device: &self.device,
            queue: &self.queue,
            format: self.format,
            size: self.size,
            camera: &self.camera_layout,
            picture: &self.texture_layout,
        }
    }

    pub fn set_shader(&mut self, id: Option<ShaderId>, source: &str) -> Result<ShaderId, String> {
        let mut drawer = std::mem::take(&mut self.drawer);
        let done = drawer.set_shader(&self.kit(), &sprite_lists(), id, source);
        self.drawer = drawer;
        done
    }

    pub fn draw(
        &mut self,
        frame: wgpu::SurfaceTexture,
        clear: [f64; 3],
        cameras: [&Camera; 2],
        tables: &mut [Table],
        eye: &mut Sight,
    ) {
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor { format: Some(self.format), ..Default::default() });
        self.paint(&view, clear, cameras, tables, eye);
        self.queue.present(frame);
        // Hands back finished upload buffers. Does not wait.
        let _ = self.device.poll(wgpu::PollType::Poll);
    }

    /// Adds an empty picture for one more camera.
    pub fn add_inset(&mut self) -> TextureId {
        let picture = self.add_texture(1, 1, &[0; 4], Filter::Smooth);
        let view = self.textures[picture.0 as usize].0.create_view(&Default::default());
        self.insets.push(InsetPicture { picture, size: [0; 2], view, depth: depth_view(&self.device, [1; 2]), own: Sized::default() });
        picture
    }

    /// Draws what one more camera sees into its picture. Do it before [`Gpu::draw`], which shows that.
    pub fn draw_inset(&mut self, clear: [f64; 3], inset: &crate::Inset, tables: &mut [Table], eye: &mut Sight) {
        let Some(place) = self.insets.iter().position(|i| i.picture == inset.picture) else { return };
        let most = self.device.limits().max_texture_dimension_2d;
        let size = inset.size.map(|s| s.clamp(1, most));
        if self.insets[place].size != size {
            let kit = self.kit();
            let view = kit.canvas(size, self.format);
            let group = kit.picture_group(&view);
            let depth = depth_view(&self.device, size);
            self.textures[inset.picture.0 as usize] = (view.texture().clone(), group);
            let old = &mut self.insets[place];
            (old.size, old.view, old.depth) = (size, view, depth);
        }
        let shows_one = |t: &Table| self.insets.iter().any(|i| i.picture == t.kind.texture);
        let sun = eye.lights.sun;
        let hidden = crate::inset::hide(tables, |i, t| t.kind.fixed || shows_one(t) || inset.hidden.iter().any(|k| k.0 as usize == i));
        if let Some(sun) = &mut eye.lights.sun {
            let [low, high] = inset.camera.shows();
            sun.seen = ((low + high) * 0.5, low.distance(high) * 0.5 + 50.0);
        }
        // The screen effects come later, over the whole picture.
        let (screen, expect) = (std::mem::take(&mut eye.screen), std::mem::take(&mut eye.expect));
        let now = &mut self.insets[place];
        let window = std::mem::replace(&mut self.size, size);
        std::mem::swap(&mut self.depth, &mut now.depth);
        self.drawer.swap(&mut now.own);
        let view = now.view.clone();
        // Nothing that is fixed on the screen is there.
        let nowhere = Camera::flat(Vec2::splat(1e8), Vec2::ONE);
        self.paint(&view, clear, [&inset.camera, &nowhere], tables, eye);
        let now = &mut self.insets[place];
        self.size = window;
        std::mem::swap(&mut self.depth, &mut now.depth);
        self.drawer.swap(&mut now.own);
        (eye.screen, eye.expect, eye.lights.sun) = (screen, expect, sun);
        crate::inset::show(tables, hidden);
    }

    fn paint(&mut self, view: &wgpu::TextureView, clear: [f64; 3], cameras: [&Camera; 2], tables: &mut [Table], eye: &mut Sight) {
        let cameras_of_eye = cameras;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        for ((buffer, _), camera) in self.cameras.iter().zip(cameras) {
            self.queue.write_buffer(buffer, 0, bytemuck::bytes_of(&camera.matrix));
        }
        self.place_layers(cameras, tables);
        self.batches.resize_with(tables.len(), || BatchBuffers {
            places: std::array::from_fn(|_| Stream::new()),
            looks: None,
            near: None,
            far: 0.0,
            mesh: None,
        });

        let mut over = vec![false; tables.len()];
        for kind in &eye.over {
            if let Some(over) = over.get_mut(kind.0 as usize) {
                *over = true;
            }
        }
        // Those that stand are drawn one after the other, from the back to the front.
        let stands: Vec<bool> = tables.iter().zip(&over).map(|(t, over)| t.stands.is_some() && t.far.is_none() && !over).collect();

        let shows = cameras.map(Camera::shows);
        for (number, ((table, buffers), stands)) in tables.iter_mut().zip(&mut self.batches).zip(&stands).enumerate() {
            if table.is_empty() || !table.kind.visible {
                continue;
            }
            let direct = self.info.direct_upload;
            if let Some(mesh) = &table.mesh {
                let buffers = buffers.mesh.get_or_insert_with(MeshBuffers::new);
                buffers.write(&self.device, &self.queue, &mut encoder, mesh, table.kind.layer, direct);
                self.meshes.get_or_insert_with(|| MeshPipelines::new(&self.device, &self.layout, self.format));
                continue;
            }
            if *stands {
                continue;
            }
            // Shaders have more values for each berry, and what is far away is drawn more than once.
            let plain = table.far.is_none() && !self.whole.iter().any(|k| k.0 as usize == number) && !eye.shaded.iter().any(|s| s.kind.0 as usize == number);
            let near = plain && self.near.gather(table, shows[table.kind.fixed as usize], &mut buffers.far);
            let was = buffers.near.is_some();
            buffers.near = near.then_some(self.near.looks.len() as u32);
            if buffers.near == Some(0) {
                continue;
            }
            if near || was {
                // The rows are other ones than before.
                (table.moved, table.looks_changed) = ([true; OWN], true);
            }
            for (column, stream) in buffers.places.iter_mut().enumerate() {
                if std::mem::take(&mut table.moved[column]) {
                    let values = if near { &self.near.places[column] } else { table.column(column) };
                    stream.write(&self.device, &self.queue, &mut encoder, cast_slice(values), direct);
                }
            }
            if table.looks_changed {
                table.looks_changed = false;
                let looks: &[u8] = cast_slice(if near { &self.near.looks } else { table.looks() });
                let needed = looks.len() as u64;
                if buffers.looks.as_ref().is_none_or(|b| b.size() < needed) {
                    buffers.looks = Some(self.device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("sprite looks"),
                        size: needed.next_power_of_two(),
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    }));
                }
                self.queue.write_buffer(buffers.looks.as_ref().unwrap(), 0, looks);
            }
        }

        // Low layers first, so higher ones are painted over them. Equal layers keep their order.
        let mut order: Vec<usize> = (0..tables.len()).collect();
        // Those that stand come after the ground of the same layer.
        order.sort_by(|&a, &b| tables[a].kind.layer.total_cmp(&tables[b].kind.layer).then(stands[a].cmp(&stands[b])));
        self.crowd.gather(tables, &order, &stands, cameras, &eye.shaded);
        self.crowd.send(&self.device, &self.queue, &mut encoder, self.info.direct_upload);
        let mut drawer = std::mem::take(&mut self.drawer);
        drawer.prepare(&self.kit(), &mut encoder, eye, tables, &order, [&self.cameras[0].1, &self.cameras[1].1], &self.textures);
        let water = drawer.has_water();
        {
            let target = drawer.target().unwrap_or(view);
            let background = wgpu::Color { r: clear[0], g: clear[1], b: clear[2], a: 1.0 };
            // Water stops drawing for a moment, and then it goes on with what is there.
            let begin = |encoder: &mut wgpu::CommandEncoder, first: bool| {
                let load = if first { wgpu::LoadOp::Clear(background) } else { wgpu::LoadOp::Load };
                encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("sprites"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.depth,
                        depth_ops: Some(wgpu::Operations {
                            load: if first { wgpu::LoadOp::Clear(1.0) } else { wgpu::LoadOp::Load },
                            store: if water { wgpu::StoreOp::Store } else { wgpu::StoreOp::Discard },
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                }).forget_lifetime()
            };
            let mut pass = begin(&mut encoder, true);
            let whole = [0, 0, self.size[0], self.size[1]];
            // Solid things first, so soft edges blend with what is behind them.
            let mut done = 0;
            for wanted in [Blend::Cutout, Blend::Soft] {
                let sprites = if wanted == Blend::Soft { &self.soft } else { &self.cutout };
                pass.set_pipeline(sprites);
                for (place, &i) in order.iter().enumerate().filter(|(_, i)| !over[**i]) {
                    let (table, buffers) = (&tables[i], &self.batches[i]);
                    if table.kind.blend != wanted || table.is_empty() || !table.kind.visible || buffers.near == Some(0) {
                        continue;
                    }
                    if wanted == Blend::Soft && drawer.between(&mut pass, &mut done, place, eye, &self.cameras, &self.textures) {
                        pass.set_pipeline(sprites);
                    }
                    if stands[i] {
                        for run in self.crowd.runs_from(place) {
                            self.draw_run(&mut pass, &drawer, tables, run);
                        }
                        pass.set_pipeline(sprites);
                        continue;
                    }
                    let water = drawer.water_of(i);
                    if let Some(water) = water {
                        drop(pass);
                        water.copy(&mut encoder, target);
                        pass = begin(&mut encoder, false);
                    }
                    let own = drawer.shade(&mut pass, i, OWN as u32 + 1);
                    let cameras = self.cameras_of(i, table);
                    let cuts = match &table.inside {
                        None => vec![whole],
                        Some((fixed, boxes)) => boxes.iter().filter_map(|b| shown_part(cameras_of_eye[*fixed as usize], *b, [whole[2], whole[3]])).collect(),
                    };
                    for cut in cuts {
                    if cut != whole {
                        pass.set_scissor_rect(cut[0], cut[1], cut[2], cut[3]);
                    }
                    if let (Some(mesh), Some(buffers), Some(meshes)) = (&table.mesh, &buffers.mesh, &self.meshes) {
                        for camera in cameras {
                            pass.set_bind_group(0, &camera.1, &[]);
                            meshes.draw(&mut pass, mesh, buffers, &self.textures, 0..mesh.parts.len());
                        }
                    } else {
                    pass.set_bind_group(1, water.map_or(&self.textures[table.kind.texture.0 as usize].1, |w| w.scene()), &[]);
                    for (column, stream) in buffers.places.iter().enumerate() {
                        pass.set_vertex_buffer(column as u32, stream.buffer().slice(..));
                    }
                    pass.set_vertex_buffer(OWN as u32, buffers.looks.as_ref().unwrap().slice(..));
                    for camera in cameras {
                        pass.set_bind_group(0, &camera.1, &[]);
                        pass.draw(0..4, 0..buffers.near.unwrap_or(table.len() as u32));
                    }
                    }
                    }
                    if table.inside.is_some() {
                        pass.set_scissor_rect(0, 0, whole[2], whole[3]);
                    }
                    if own || table.mesh.is_some() {
                        pass.set_pipeline(sprites);
                    }
                }
            }
            drawer.after(&mut pass, &mut done, eye, &self.cameras, &self.textures);
        }
        drawer.finish(&self.kit(), &mut encoder, view, eye, &self.cameras[0].1);
        self.drawer = drawer;
        if order.iter().any(|i| over[*i] && !tables[*i].is_empty()) {
            self.draw_over(&mut encoder, view, tables, order.iter().copied().filter(|i| over[*i]));
        }
        self.queue.submit([encoder.finish()]);
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Gpu {
    /// Gets a second window ready to be drawn on.
    pub fn glass(&self, window: Arc<Window>) -> Result<Glass, String> {
        let size = window.inner_size();
        let surface = self.maker.0.create_surface(window).map_err(|e| e.to_string())?;
        let mut config = surface
            .get_default_config(&self.maker.1, size.width.max(1), size.height.max(1))
            .ok_or("this graphics card cannot draw to a second window")?;
        let caps = surface.get_capabilities(&self.maker.1);
        if !caps.formats.contains(&self.config.format) {
            return Err("a second window has other colors on this graphics card".into());
        }
        config.format = self.config.format;
        // The first window already waits for its screen. Waiting twice would make everything slower.
        config.present_mode = [wgpu::PresentMode::Mailbox, wgpu::PresentMode::Immediate]
            .into_iter()
            .find(|m| caps.present_modes.contains(m))
            .unwrap_or(wgpu::PresentMode::Fifo);
        surface.configure(&self.device, &config);
        let depth = depth_view(&self.device, [config.width, config.height]);
        Ok(Glass { surface, config, depth, camera: new_camera(&self.device, &self.camera_layout) })
    }

    pub fn resize_glass(&self, glass: &mut Glass, width: u32, height: u32) {
        if width > 0 && height > 0 {
            (glass.config.width, glass.config.height) = (width, height);
            glass.surface.configure(&self.device, &glass.config);
            glass.depth = depth_view(&self.device, [width, height]);
        }
    }

    /// Draws these kinds into the second window, right after [`Gpu::draw`] sent them to the card.
    pub fn draw_glass(&self, glass: &Glass, clear: [f64; 3], view: &crate::SideView, tables: &[Table]) {
        use wgpu::CurrentSurfaceTexture as Next;
        let frame = match glass.surface.get_current_texture() {
            Next::Success(frame) | Next::Suboptimal(frame) => frame,
            Next::Outdated | Next::Lost => return glass.surface.configure(&self.device, &glass.config),
            Next::Timeout | Next::Occluded | Next::Validation => return,
        };
        self.queue.write_buffer(&glass.camera.0, 0, bytemuck::bytes_of(&view.camera.matrix));
        let mut order: Vec<usize> = view.kinds.iter().map(|k| k.0 as usize).filter(|i| *i < tables.len()).collect();
        order.sort_by(|&a, &b| tables[a].kind.layer.total_cmp(&tables[b].kind.layer).then(a.cmp(&b)));
        let target = frame.texture.create_view(&wgpu::TextureViewDescriptor { format: Some(self.format), ..Default::default() });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let background = wgpu::Color { r: clear[0], g: clear[1], b: clear[2], a: 1.0 };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("second window"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(background), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &glass.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.soft);
            pass.set_bind_group(0, &glass.camera.1, &[]);
            for i in order {
                let (table, buffers) = (&tables[i], &self.batches[i]);
                let Some(looks) = buffers.looks.as_ref().filter(|_| !table.is_empty() && table.kind.visible) else { continue };
                pass.set_bind_group(1, &self.textures[table.kind.texture.0 as usize].1, &[]);
                for (column, stream) in buffers.places.iter().enumerate() {
                    pass.set_vertex_buffer(column as u32, stream.buffer().slice(..));
                }
                pass.set_vertex_buffer(OWN as u32, looks.slice(..));
                pass.draw(0..4, 0..table.len() as u32);
            }
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
    }
}

/// Which pixels of the window a box covers: x, y, how wide and how high. None if it is outside.
fn shown_part(camera: &Camera, [middle, half]: [Vec2; 2], size: [u32; 2]) -> Option<[u32; 4]> {
    let corner = |x: f32, y: f32| camera.matrix.project_point3((middle + half * Vec2::new(x, y)).extend(0.0)).truncate();
    let corners = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
    let size = Vec2::new(size[0] as f32, size[1] as f32);
    let pixel = |p: Vec2| (Vec2::new(p.x + 1.0, 1.0 - p.y) * 0.5 * size).round().clamp(Vec2::ZERO, size);
    let (low, high) = (corners.into_iter().reduce(Vec2::min)?, corners.into_iter().reduce(Vec2::max)?);
    let (from, to) = (pixel(Vec2::new(low.x, high.y)), pixel(Vec2::new(high.x, low.y)));
    let wide = to - from;
    (wide.min_element() >= 1.0).then(|| [from.x as u32, from.y as u32, wide.x as u32, wide.y as u32])
}

impl Gpu {
    /// Draws some berries of one table that stand next to each other in the crowd.
    fn draw_run(&self, pass: &mut wgpu::RenderPass, drawer: &Drawer, tables: &[Table], run: &Run) {
        let table = &tables[run.table];
        pass.set_bind_group(0, &self.cameras[table.kind.fixed as usize].1, &[]);
        if let (Some(mesh), Some(buffers), Some(meshes)) = (&table.mesh, &self.batches[run.table].mesh, &self.meshes) {
            meshes.draw(pass, mesh, buffers, &self.textures, run.part.clone());
            return;
        }
        if drawer.shade(pass, run.table, OWN as u32 + 1) {
            pass.set_vertex_buffer(OWN as u32 + 1, self.crowd.own().slice(..));
        } else {
            pass.set_pipeline(&self.soft);
        }
        pass.set_bind_group(1, &self.textures[table.kind.texture.0 as usize].1, &[]);
        for (slot, buffer) in self.crowd.lists().enumerate() {
            pass.set_vertex_buffer(slot as u32, buffer.slice(..));
        }
        pass.draw(0..4, run.part.start as u32..run.part.end as u32);
    }

    /// A camera for every copy of every far layer.
    fn place_layers(&mut self, cameras: [&Camera; 2], tables: &[Table]) {
        self.far_of.clear();
        let mut count = 0;
        for table in tables {
            let camera = cameras[table.kind.fixed as usize];
            let seen = !table.is_empty() && table.kind.visible;
            let range = table.copies(camera).filter(|_| seen).map(|places| {
                let first = count;
                for at in places {
                    if count == self.far.len() {
                        self.far.push(new_camera(&self.device, &self.camera_layout));
                    }
                    let matrix = camera.matrix * Mat4::from_translation(at.extend(0.0));
                    self.queue.write_buffer(&self.far[count].0, 0, bytemuck::bytes_of(&matrix));
                    count += 1;
                }
                first..count
            });
            self.far_of.push(range);
        }
    }

    /// The table is drawn once with each of these.
    fn cameras_of(&self, place: usize, table: &Table) -> &[(wgpu::Buffer, wgpu::BindGroup)] {
        match &self.far_of[place] {
            Some(range) => &self.far[range.clone()],
            None => std::slice::from_ref(&self.cameras[table.kind.fixed as usize]),
        }
    }

    /// Draws these tables onto the finished picture.
    fn draw_over(&self, encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, tables: &[Table], order: impl Iterator<Item = usize>) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("over everything"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.soft);
        for i in order {
            let (table, buffers) = (&tables[i], &self.batches[i]);
            let Some(looks) = buffers.looks.as_ref().filter(|_| !table.is_empty() && table.kind.visible && buffers.near != Some(0)) else { continue };
            pass.set_bind_group(1, &self.textures[table.kind.texture.0 as usize].1, &[]);
            for (column, stream) in buffers.places.iter().enumerate() {
                pass.set_vertex_buffer(column as u32, stream.buffer().slice(..));
            }
            pass.set_vertex_buffer(OWN as u32, looks.slice(..));
            for camera in self.cameras_of(i, table) {
                pass.set_bind_group(0, &camera.1, &[]);
                pass.draw(0..4, 0..buffers.near.unwrap_or(table.len() as u32));
            }
        }
    }
}

fn new_camera(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> (wgpu::Buffer, wgpu::BindGroup) {
    let camera = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("camera"),
        size: size_of::<Mat4>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("camera"),
        layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: camera.as_entire_binding() }],
    });
    (camera, group)
}

/// How the lists of a table are given to a shader.
pub(crate) fn sprite_lists() -> [Option<wgpu::VertexBufferLayout<'static>>; OWN + 1] {
    const ONE: [[wgpu::VertexAttribute; 1]; OWN] = [
        wgpu::vertex_attr_array![0 => Float32],
        wgpu::vertex_attr_array![1 => Float32],
        wgpu::vertex_attr_array![2 => Float32],
        wgpu::vertex_attr_array![3 => Float32],
    ];
    const LOOK: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![4 => Float32x2, 5 => Unorm16x4, 6 => Unorm8x4, 8 => Float32];
    std::array::from_fn(|i| match i {
        OWN => Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Look>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &LOOK,
        }),
        _ => column(&ONE[i]),
    })
}

/// One list of numbers with one number for each sprite.
fn column(attributes: &[wgpu::VertexAttribute]) -> Option<wgpu::VertexBufferLayout<'_>> {
    Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<f32>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes,
    })
}

fn depth_view(device: &wgpu::Device, [width, height]: [u32; 2]) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&Default::default())
}
