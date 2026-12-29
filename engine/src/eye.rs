//! Everything for the eye that is not a berry: particles, lights, screen effects and own shaders.
//!
//! None of it exists on the graphics card before a game uses it for the first time. A game
//! without any of it pays for a few comparisons in each frame.

use crate::berries::{KindId, Table};
use crate::effects::{Effects, Painter};
use crate::gpu::{DEPTH, TextureId};
use crate::lights::{Lamps, Lights};
use crate::screen::{Finisher, Screen};
use crate::shaders::{Info, Shader, ShaderId, relief_layout};
use crate::trails::{TrailPainter, Trails};
use crate::water::{Ripple, WaterPainter};

/// A picture is not flat: lamps make one side of everything in it brighter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Relief {
    /// Where every pixel of the picture looks to, as a picture of the same size. See [`crate::Picture::relief`].
    pub texture: TextureId,
    /// 1 is as it is in that picture.
    pub strong: f32,
}

/// A kind of berries that is not drawn in the normal way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shade {
    pub kind: KindId,
    /// None shows the picture as it is, for `corners`.
    pub shader: Option<ShaderId>,
    /// Which columns the shader gets as its own values.
    pub own: [Option<usize>; 4],
    /// The corners of the picture that keep their size when it is stretched: how wide and high
    /// they are in the picture, and in the game. 0 is none.
    pub corners: [f32; 4],
    pub relief: Option<Relief>,
    /// It is water, and true if one looks at it from above. Its own values are how high the waves are,
    /// how much it mirrors, and how fast it flows.
    pub water: Option<bool>,
}

/// What a game shows besides its berries.
#[derive(Default)]
pub struct Sight {
    pub effects: Effects,
    pub lights: Lights,
    pub screen: Screen,
    pub shaded: Vec<Shade>,
    pub trails: Trails,
    /// Rings on the water. Only the newest ones are drawn.
    pub ripples: Vec<Ripple>,
    /// Seconds, for shaders.
    pub time: f32,
    /// How big the screen is in units of the game, for shaders.
    pub size: [f32; 2],
    /// Makes everything ready for lights and for screen effects before they are used, so the
    /// first explosion does not make the game stop for a moment.
    pub expect: [bool; 2],
    /// These kinds are drawn over everything else, and nothing on the screen changes them: no
    /// dark, no fading and no shader.
    pub over: Vec<KindId>,
}

/// Screen colours to amounts of light, the same as in the shaders.
pub(crate) fn light(color: [u8; 3]) -> [f32; 3] {
    color.map(|c| match c as f32 / 255.0 {
        c if c <= 0.04045 => c / 12.92,
        c => ((c + 0.055) / 1.055).powf(2.4),
    })
}

/// What is needed to make things on the graphics card.
pub(crate) struct Kit<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    /// Of the window.
    pub format: wgpu::TextureFormat,
    pub size: [u32; 2],
    /// How a camera and a picture are given to a shader.
    pub camera: &'a wgpu::BindGroupLayout,
    pub picture: &'a wgpu::BindGroupLayout,
}

impl Kit<'_> {
    pub fn uniform_layout(&self, label: &str, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayout {
        self.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(label),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        })
    }

    pub fn uniform(&self, label: &str, size: usize, layout: &wgpu::BindGroupLayout) -> (wgpu::Buffer, wgpu::BindGroup) {
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: size as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
        });
        (buffer, group)
    }

    /// Without `depth` it is for a pass that has no depth buffer.
    #[allow(clippy::too_many_arguments)]
    pub fn pipeline(
        &self,
        label: &str,
        module: &wgpu::ShaderModule,
        [vertex, fragment]: [&str; 2],
        layouts: &[Option<&wgpu::BindGroupLayout>],
        buffers: &[Option<wgpu::VertexBufferLayout>],
        format: wgpu::TextureFormat,
        blend: Option<wgpu::BlendState>,
        depth: bool,
    ) -> wgpu::RenderPipeline {
        let layout = self.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: layouts,
            immediate_size: 0,
        });
        // Whatever covers the whole screen has no lists, and does not care what is in front.
        let compare = if buffers.is_empty() { wgpu::CompareFunction::Always } else { wgpu::CompareFunction::LessEqual };
        let topology = if buffers.is_empty() { wgpu::PrimitiveTopology::TriangleList } else { wgpu::PrimitiveTopology::TriangleStrip };
        self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&layout),
            vertex: wgpu::VertexState { module, entry_point: Some(vertex), compilation_options: Default::default(), buffers },
            primitive: wgpu::PrimitiveState { topology, ..Default::default() },
            depth_stencil: depth.then_some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(false),
                depth_compare: Some(compare),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some(fragment),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    /// An empty picture that can be drawn on.
    pub fn canvas(&self, [width, height]: [u32; 2], format: wgpu::TextureFormat) -> wgpu::TextureView {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("canvas"),
            size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        texture.create_view(&Default::default())
    }

    pub fn soft_sampler(&self) -> wgpu::Sampler {
        self.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        })
    }

    pub fn picture_group(&self, view: &wgpu::TextureView) -> wgpu::BindGroup {
        let sampler = self.soft_sampler();
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("canvas"),
            layout: self.picture,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        })
    }

    /// Drawing onto one picture. Without `clear`, everything must be drawn over.
    pub fn pass<'e>(&self, encoder: &'e mut wgpu::CommandEncoder, view: &wgpu::TextureView, clear: Option<wgpu::Color>) -> wgpu::RenderPass<'e> {
        Self::begin(encoder, view, wgpu::LoadOp::Clear(clear.unwrap_or(wgpu::Color::BLACK)))
    }

    /// The same, but what is there stays.
    pub fn pass_on<'e>(&self, encoder: &'e mut wgpu::CommandEncoder, view: &wgpu::TextureView) -> wgpu::RenderPass<'e> {
        Self::begin(encoder, view, wgpu::LoadOp::Load)
    }

    fn begin<'e>(encoder: &'e mut wgpu::CommandEncoder, view: &wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>) -> wgpu::RenderPass<'e> {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("eye"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        })
    }
}

/// What is drawn between the tables of berries.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Extra {
    Effect(usize),
    /// Place in [`Trails::parts`].
    Trail(usize),
    /// Everything before this gets dark.
    Dark,
}

/// Values for the own shader of one kind.
struct Shaded {
    table: usize,
    /// None is the plain one.
    shader: Option<usize>,
    own: usize,
    info: usize,
    relief: Option<wgpu::BindGroup>,
    water: bool,
}

struct Shading {
    layout: wgpu::BindGroupLayout,
    /// For the whole screen.
    screen: (wgpu::Buffer, wgpu::BindGroup),
    /// For berries. The first one has no corners.
    infos: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    plain: Option<Shader>,
    /// None is a shader that never worked.
    shaders: Vec<Option<Shader>>,
    own: Vec<wgpu::Buffer>,
    values: Vec<[f32; 4]>,
    /// For reliefs: how their pictures are given to a shader.
    relief: Option<(wgpu::BindGroupLayout, wgpu::Sampler)>,
}

#[derive(Default)]
pub(crate) struct Drawer {
    trails: Option<TrailPainter>,
    water: Option<WaterPainter>,
    painter: Option<Painter>,
    lamps: Option<Lamps>,
    finisher: Option<Finisher>,
    shading: Option<Shading>,
    /// Sorted by the place in the order of tables that each comes before.
    extras: Vec<(usize, Extra)>,
    shaded: Vec<Shaded>,
    /// The game is drawn into a picture first.
    apart: bool,
    /// Which tables stay on the screen, for trails.
    fixed: Vec<bool>,
}

/// What is as big as the picture, so that every camera needs its own.
#[derive(Default)]
pub(crate) struct Sized {
    water: Option<WaterPainter>,
    lamps: Option<Lamps>,
    finisher: Option<Finisher>,
}

/// Where particles and the dark go. `tables` has the layer and `fixed` of every table that can
/// be seen, in the order in which they are drawn, and None for the others. `trails` are the places
/// in that order that each trail comes before, and if it is fixed.
fn plan(tables: &[Option<(f32, bool)>], effects: &Effects, trails: &[(usize, bool)], dark: bool, extras: &mut Vec<(usize, Extra)>) {
    extras.clear();
    // On the same layer, particles are in front of berries.
    let place = |layer: f32| tables.iter().rposition(|t| t.is_some_and(|t| t.0 <= layer)).map_or(0, |i| i + 1);
    // The dark lies on everything up to the last thing in the world. What is fixed on the
    // screen in front of that, like the score, stays bright.
    let mut end = tables.iter().rposition(|t| t.is_some_and(|t| !t.1)).map_or(0, |i| i + 1);
    for (_, e) in effects.seen().filter(|e| !e.1.fixed && !e.1.glow) {
        end = end.max(place(e.layer));
    }
    for (at, _) in trails.iter().filter(|t| !t.1) {
        end = end.max(*at);
    }
    let mut sorted: Vec<(usize, u8, f32, Extra)> = Vec::new();
    // They are behind the berries that make them, but in front of the particles of the layer below.
    sorted.extend(trails.iter().enumerate().map(|(i, t)| (t.0, if t.1 { 4 } else { 0 }, f32::MAX, Extra::Trail(i))));
    for (i, e) in effects.seen() {
        let (at, turn) = match (e.fixed, e.glow && dark) {
            (false, false) => (place(e.layer), 0),
            // Glowing things shine in the dark.
            (false, true) => (end, 2),
            (true, _) => (place(e.layer), 3),
        };
        sorted.push((at, turn, e.layer, Extra::Effect(i)));
    }
    if dark {
        sorted.push((end, 1, 0.0, Extra::Dark));
    }
    sorted.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2)));
    extras.extend(sorted.into_iter().map(|s| (s.0, s.3)));
}

impl Shading {
    fn new(kit: &Kit) -> Self {
        let layout = kit.uniform_layout("own shader", wgpu::ShaderStages::VERTEX_FRAGMENT);
        let info = || kit.uniform("own shader", size_of::<Info>(), &layout);
        let (screen, infos) = (info(), vec![info()]);
        Self { layout, screen, infos, plain: None, shaders: Vec::new(), own: Vec::new(), values: Vec::new(), relief: None }
    }
}

impl Drawer {
    /// Takes these for the next picture, and gives the ones of the last picture back.
    pub fn swap(&mut self, own: &mut Sized) {
        std::mem::swap(&mut self.water, &mut own.water);
        std::mem::swap(&mut self.lamps, &mut own.lamps);
        std::mem::swap(&mut self.finisher, &mut own.finisher);
    }

    /// Takes over a shader with this number, or a new one. If it has a mistake, the old one stays.
    pub fn set_shader(&mut self, kit: &Kit, sprites: &[Option<wgpu::VertexBufferLayout>], id: Option<ShaderId>, source: &str) -> Result<ShaderId, String> {
        let shading = self.shading.get_or_insert_with(|| Shading::new(kit));
        let new = Shader::new(kit, &shading.layout, sprites, source)?;
        match id {
            Some(id) => {
                shading.shaders[id.0 as usize] = Some(new);
                Ok(id)
            }
            None => {
                shading.shaders.push(Some(new));
                Ok(ShaderId(shading.shaders.len() as u32 - 1))
            }
        }
    }

    fn own_screen(&self, eye: &Sight) -> Option<&Shader> {
        let (id, _) = eye.screen.shader?;
        self.shading.as_ref()?.shaders.get(id.0 as usize)?.as_ref()
    }

    /// Sends everything to the graphics card that is needed for this frame.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(
        &mut self,
        kit: &Kit,
        encoder: &mut wgpu::CommandEncoder,
        eye: &mut Sight,
        tables: &[Table],
        order: &[usize],
        cameras: [&wgpu::BindGroup; 2],
        textures: &[(wgpu::Texture, wgpu::BindGroup)],
    ) {
        let seen = |kind: KindId| tables.get(kind.0 as usize).is_some_and(|t| t.kind.visible && !t.is_empty());
        self.shaded.clear();
        self.extras.clear();
        if !eye.effects.is_empty() {
            self.painter.get_or_insert_with(|| Painter::new(kit)).send(kit, &mut eye.effects);
        }
        let dark = eye.lights.needed();
        // Without a lamp or the sun, a relief can not be seen.
        let lit = eye.lights.sun.is_some() || eye.lights.shining.iter().any(|l| !l.is_empty());
        let relief = lit && eye.shaded.iter().any(|s| s.relief.is_some() && seen(s.kind));
        let water = eye.shaded.iter().any(|s| s.water.is_some() && seen(s.kind));
        if !eye.trails.parts.is_empty() {
            self.trails.get_or_insert_with(|| TrailPainter::new(kit)).send(kit, &eye.trails);
        }
        if water {
            self.water.get_or_insert_with(|| WaterPainter::new(kit, &crate::gpu::sprite_lists())).prepare(kit, eye.time, &eye.ripples);
        }
        if dark || eye.expect[0] {
            let lamps = self.lamps.get_or_insert_with(|| Lamps::new(kit));
            if dark {
                lamps.paint(kit, encoder, &eye.lights, cameras, relief);
            }
        }
        if dark || eye.effects.seen().next().is_some() || !eye.trails.parts.is_empty() {
            let one = |i: &usize| Some(&tables[*i]).filter(|t| t.kind.visible && !t.is_empty()).map(|t| (t.kind.layer, t.kind.fixed));
            let seen: Vec<_> = order.iter().map(one).collect();
            self.fixed = tables.iter().map(|t| t.kind.fixed).collect();
            let trails: Vec<_> = eye.trails.parts.iter().map(|(kind, _)| {
                let table = &tables[kind.0 as usize];
                // All that stand on one layer are drawn together.
                let first = order.iter().position(|i| match table.stands {
                    Some(_) => tables[*i].stands.is_some() && tables[*i].kind.layer == table.kind.layer,
                    None => *i == kind.0 as usize,
                });
                (first.unwrap_or(0), table.kind.fixed)
            }).collect();
            plan(&seen, &eye.effects, &trails, dark, &mut self.extras);
        }

        let own = self.own_screen(eye).is_some();
        self.apart = eye.screen.needs_picture(own) || water;
        if self.apart || eye.screen.needed() || eye.expect[1] {
            self.finisher.get_or_insert_with(|| Finisher::new(kit)).prepare(kit, &eye.screen, own, self.apart);
        }
        if self.shading.is_none() && (relief || water || eye.shaded.iter().any(|s| s.corners != [0.0; 4])) {
            self.shading = Some(Shading::new(kit));
        }
        let Some(shading) = &mut self.shading else { return };
        let info = Info { own: [0.0; 4], size: eye.size, window: kit.size.map(|s| s as f32), time: eye.time, relief: 0.0, empty: [0.0; 2], corners: [0.0; 4] };
        kit.queue.write_buffer(&shading.infos[0].0, 0, bytemuck::bytes_of(&info));
        let own = eye.screen.shader.map_or([0.0; 4], |s| s.1);
        kit.queue.write_buffer(&shading.screen.0, 0, bytemuck::bytes_of(&Info { own, ..info }));
        let mut infos = 1;
        for Shade { kind, shader, own, corners, relief, water } in &eye.shaded {
            let table = kind.0 as usize;
            let Some(t) = tables.get(table).filter(|t| t.kind.visible && !t.is_empty()) else { continue };
            let shader = shader.map(|s| s.0 as usize).filter(|s| shading.shaders.get(*s).is_some_and(Option::is_some));
            // What is not in the world gets no light, so its relief can not be seen.
            let views = self.lamps.as_ref().filter(|_| lit && !t.kind.fixed && !eye.over.contains(kind)).and_then(Lamps::views);
            let relief = relief.as_ref().zip(views);
            let mut place_of_info = 0;
            if *corners != [0.0; 4] || relief.is_some() {
                if infos == shading.infos.len() {
                    shading.infos.push(kit.uniform("own shader", size_of::<Info>(), &shading.layout));
                }
                kit.queue.write_buffer(&shading.infos[infos].0, 0, bytemuck::bytes_of(&Info { corners: *corners, relief: relief.map_or(0.0, |r| r.0.strong), ..info }));
                (place_of_info, infos) = (infos, infos + 1);
            }
            if shader.is_none() && water.is_none() {
                if place_of_info == 0 {
                    continue;
                }
                if shading.plain.is_none() {
                    let new = Shader::new(kit, &shading.layout, &crate::gpu::sprite_lists(), crate::shaders::PLAIN);
                    shading.plain = Some(new.expect("the plain shader is fine"));
                }
            }
            let relief = relief.map(|(relief, [light, aim])| {
                let (layout, sampler) = shading.relief.get_or_insert_with(|| (relief_layout(kit.device), kit.soft_sampler()));
                let used = match shader {
                    Some(i) => &mut shading.shaders[i],
                    None => &mut shading.plain,
                };
                used.as_mut().expect("was checked").light_up(kit, &shading.layout, layout, &crate::gpu::sprite_lists());
                let bumps = textures[relief.texture.0 as usize].0.create_view(&Default::default());
                let picture = |binding, view| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(view) };
                kit.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("relief"),
                    layout,
                    entries: &[
                        picture(0, &bumps),
                        picture(1, light),
                        picture(2, aim),
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(sampler) },
                    ],
                })
            });
            shading.values.clear();
            shading.values.resize(t.len(), [0.0, 0.0, 0.0, (*water == Some(true)) as u8 as f32]);
            for (i, column) in own.iter().enumerate().filter_map(|(i, c)| c.map(|c| (i, c))) {
                for (to, from) in shading.values.iter_mut().zip(t.column(column)) {
                    to[i] = *from;
                }
            }
            let bytes: &[u8] = bytemuck::cast_slice(&shading.values);
            let place = self.shaded.len();
            if shading.own.get(place).is_none_or(|b| b.size() < bytes.len() as u64) {
                let buffer = kit.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("own values"),
                    size: (bytes.len() as u64).next_power_of_two(),
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                if place < shading.own.len() { shading.own[place] = buffer } else { shading.own.push(buffer) }
            }
            kit.queue.write_buffer(&shading.own[place], 0, bytes);
            self.shaded.push(Shaded { table, shader, own: place, info: place_of_info, relief, water: water.is_some() });
        }
    }

    /// Where the game is drawn. None is the window.
    pub fn target(&self) -> Option<&wgpu::TextureView> {
        self.apart.then(|| self.finisher.as_ref().expect("was prepared").target())
    }

    /// Draws what comes before the table at this place in the order. `next` counts what is done.
    /// True if the pipeline must be set again.
    pub fn between(
        &self,
        pass: &mut wgpu::RenderPass,
        next: &mut usize,
        place: usize,
        eye: &Sight,
        cameras: &[(wgpu::Buffer, wgpu::BindGroup); 2],
        textures: &[(wgpu::Texture, wgpu::BindGroup)],
    ) -> bool {
        let before = *next;
        while let Some((_, extra)) = self.extras.get(*next).filter(|e| e.0 <= place) {
            *next += 1;
            match extra {
                Extra::Dark => self.lamps.as_ref().expect("was prepared").draw(pass),
                Extra::Trail(i) => {
                    let (kind, part) = &eye.trails.parts[*i];
                    let fixed = self.fixed.get(kind.0 as usize).copied().unwrap_or(false);
                    pass.set_bind_group(0, &cameras[fixed as usize].1, &[]);
                    self.trails.as_ref().expect("was prepared").draw(pass, part.clone());
                }
                Extra::Effect(i) => {
                    let fixed = eye.effects.seen().find(|e| e.0 == *i).is_some_and(|e| e.1.fixed);
                    pass.set_bind_group(0, &cameras[fixed as usize].1, &[]);
                    let picture = |id: TextureId| textures[id.0 as usize].1.clone();
                    self.painter.as_ref().expect("was prepared").draw(pass, &eye.effects, *i, picture);
                }
            }
        }
        *next != before
    }

    /// Everything that comes after the last table.
    pub fn after(
        &self,
        pass: &mut wgpu::RenderPass,
        next: &mut usize,
        eye: &Sight,
        cameras: &[(wgpu::Buffer, wgpu::BindGroup); 2],
        textures: &[(wgpu::Texture, wgpu::BindGroup)],
    ) {
        self.between(pass, next, usize::MAX, eye, cameras, textures);
        if let Some(finisher) = self.finisher.as_ref().filter(|_| !self.apart) {
            finisher.draw_over(pass, &eye.screen);
        }
    }

    /// True if something needs a copy of what was drawn before it.
    pub fn has_water(&self) -> bool {
        self.shaded.iter().any(|s| s.water)
    }

    /// The water that needs this table, if it is some.
    pub fn water_of(&self, table: usize) -> Option<&WaterPainter> {
        self.water.as_ref().filter(|_| self.shaded.iter().any(|s| s.water && s.table == table))
    }

    /// Sets the own shader of a table, if it has one.
    pub fn shade(&self, pass: &mut wgpu::RenderPass, table: usize, slot: u32) -> bool {
        let Some(shaded) = self.shaded.iter().find(|s| s.table == table) else { return false };
        let shading = self.shading.as_ref().expect("was prepared");
        if shaded.water {
            self.water.as_ref().expect("was prepared").set(pass);
        } else {
            let shader = match shaded.shader {
                Some(i) => &shading.shaders[i],
                None => &shading.plain,
            };
            let shader = shader.as_ref().expect("was checked");
            match &shaded.relief {
                Some(relief) => {
                    pass.set_pipeline(shader.lit.as_ref().expect("was made"));
                    pass.set_bind_group(3, relief, &[]);
                }
                None => pass.set_pipeline(&shader.berry),
            }
            pass.set_bind_group(2, &shading.infos[shaded.info].1, &[]);
        }
        pass.set_vertex_buffer(slot, shading.own[shaded.own].slice(..));
        true
    }

    /// Brings the game into the window, if it was drawn into a picture.
    pub fn finish(&mut self, kit: &Kit, encoder: &mut wgpu::CommandEncoder, window: &wgpu::TextureView, eye: &Sight, camera: &wgpu::BindGroup) {
        if !self.apart {
            return;
        }
        let shading = self.shading.as_ref();
        let own = eye.screen.shader.and_then(|(id, _)| shading?.shaders.get(id.0 as usize)?.as_ref());
        let own = own.map(|shader| {
            move |pass: &mut wgpu::RenderPass| {
                pass.set_pipeline(&shader.screen);
                pass.set_bind_group(0, camera, &[]);
                pass.set_bind_group(2, &shading.unwrap().screen.1, &[]);
                pass.draw(0..3, 0..1);
            }
        });
        self.finisher.as_mut().expect("was prepared").finish(kit, encoder, window, &eye.screen, own);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::{Burst, Effect};
    use glam::Vec2;

    #[test]
    fn the_dark_leaves_the_score_and_glowing_things_alone() {
        let one = |layer, glow, fixed| Effect {
            life: [1.0; 2],
            speed: [0.0; 2],
            direction: 0.0,
            spread: 0.0,
            size: [1.0; 2],
            color: [[255; 4]; 2],
            gravity: 0.0,
            slow: 0.0,
            spin: 0.0,
            texture: None,
            glow,
            layer,
            fixed,
        };
        let mut all = Effects::default();
        all.set(vec![one(0.0, false, false), one(-5.0, true, false), one(9.0, false, true), one(5.0, true, true)]);
        for i in 0..3 {
            all.burst(i, Burst { at: Vec2::ZERO, count: 1, direction: None, color: None, over: 0.0 });
        }
        // Background, player, something hidden, wall, score.
        let tables = [Some((-1.0, false)), Some((0.0, false)), None, Some((2.0, false)), Some((9.0, true))];
        let mut extras = Vec::new();
        plan(&tables, &all, &[], false, &mut extras);
        assert_eq!(extras, [(0, Extra::Effect(1)), (2, Extra::Effect(0)), (5, Extra::Effect(2))]);
        plan(&tables, &all, &[], true, &mut extras);
        assert_eq!(extras, [(2, Extra::Effect(0)), (4, Extra::Dark), (4, Extra::Effect(1)), (5, Extra::Effect(2))]);
        // A trail is behind its berry, and gets dark even if all berries of the kind are gone.
        plan(&tables, &Effects::default(), &[(1, false), (5, false), (4, true)], true, &mut extras);
        assert_eq!(extras, [(1, Extra::Trail(0)), (4, Extra::Trail(2)), (5, Extra::Trail(1)), (5, Extra::Dark)]);
    }
}
