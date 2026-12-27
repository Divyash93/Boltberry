//! Particles: sparks, smoke, fire.
//!
//! A particle is written once, when it is born. Where it is later, how big and in which colour,
//! is worked out by the graphics card from that and the time. So 100,000 of them cost the
//! processor nothing but the new ones of each frame.

use crate::eye::{Kit, light};
use crate::gpu::TextureId;
use glam::Vec2;

/// The clock of particles. It starts again after 18 hours, and that does not matter, because
/// only differences are looked at.
const TICKS: f64 = 65536.0;

/// The most particles one effect can have at the same time. After that the oldest go.
const MOST: usize = 1 << 18;

/// How the particles of an effect look and move.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    /// Seconds. Every particle gets something between the two.
    pub life: [f32; 2],
    pub speed: [f32; 2],
    /// Where they fly to, in degrees: 0 is right, 90 is up.
    pub direction: f32,
    /// How wide they spread around the direction. 360 is everywhere.
    pub spread: f32,
    /// At the beginning and at the end.
    pub size: [f32; 2],
    pub color: [[u8; 4]; 2],
    /// How much faster they fall each second.
    pub gravity: f32,
    /// How quickly the air stops them.
    pub slow: f32,
    /// Degrees each second.
    pub spin: f32,
    /// None is a soft dot.
    pub texture: Option<TextureId>,
    /// Colours add up, and the dark does not reach them.
    pub glow: bool,
    pub layer: f32,
    /// Stays on the screen when the camera moves.
    pub fixed: bool,
}

/// New particles. Everything that is not given comes from the effect.
#[derive(Clone, Copy, Debug)]
pub struct Burst {
    pub at: Vec2,
    pub count: usize,
    pub direction: Option<f32>,
    pub color: Option<[u8; 3]>,
    /// They are born some time in the last so many seconds, not all at once.
    pub over: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct Particle {
    at: Vec2,
    speed: Vec2,
    birth: u32,
    life: f32,
    /// Its own colour, if the last number is not 0.
    color: [u8; 4],
    /// From 0 to 1, to make each one a little different.
    chance: f32,
}

#[derive(Clone)]
struct Cloud {
    effect: Effect,
    /// A ring. Its size is a power of two.
    all: Vec<Particle>,
    /// The living ones are in between. Both only grow.
    first: usize,
    end: usize,
    /// From here on the graphics card does not know them yet.
    new: usize,
}

/// All particles of a game.
#[derive(Clone, Default)]
pub struct Effects {
    clouds: Vec<Cloud>,
    clock: f64,
    chance: u32,
}

impl Effects {
    /// Says what effects there are. Particles that fly already go on.
    pub fn set(&mut self, effects: Vec<Effect>) {
        self.clouds.truncate(effects.len());
        for (i, effect) in effects.into_iter().enumerate() {
            match self.clouds.get_mut(i) {
                Some(cloud) => cloud.effect = effect,
                None => self.clouds.push(Cloud { effect, all: Vec::new(), first: 0, end: 0, new: 0 }),
            }
        }
    }

    /// Takes away all particles.
    pub fn clear(&mut self) {
        for cloud in &mut self.clouds {
            (cloud.first, cloud.new) = (cloud.end, cloud.end);
        }
    }

    /// Puts back a copy of all particles.
    pub fn go_back(&mut self, old: &Effects) {
        self.clone_from(old);
        // The graphics card has others now.
        self.clouds.iter_mut().for_each(|c| c.new = c.first);
    }

    /// About how many bytes all particles need.
    pub fn weight(&self) -> usize {
        self.clouds.iter().map(|c| c.all.len() * size_of::<Particle>()).sum()
    }

    /// How many are flying.
    pub fn count(&self) -> usize {
        self.clouds.iter().map(|c| c.end - c.first).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.clouds.is_empty()
    }

    /// Lets time pass.
    pub fn step(&mut self, dt: f32) {
        self.clock += dt as f64;
        let now = (self.clock * TICKS) as u64 as u32;
        for cloud in &mut self.clouds {
            while cloud.first < cloud.end {
                let p = cloud.all[cloud.first & (cloud.all.len() - 1)];
                if now.wrapping_sub(p.birth) as f64 / TICKS < p.life as f64 {
                    break;
                }
                cloud.first += 1;
            }
            cloud.new = cloud.new.max(cloud.first);
        }
    }

    pub fn burst(&mut self, effect: usize, burst: Burst) {
        let Some(cloud) = self.clouds.get_mut(effect) else { return };
        if !burst.at.is_finite() {
            return;
        }
        let count = burst.count.min(MOST);
        cloud.make_room(count);
        let e = &cloud.effect;
        let mut chance = self.chance | 1;
        let mut next = || {
            chance ^= chance << 13;
            chance ^= chance >> 17;
            chance ^= chance << 5;
            (chance >> 8) as f32 / (1 << 24) as f32
        };
        let color = burst.color.map_or([0; 4], |[r, g, b]| [r, g, b, 255]);
        let direction = burst.direction.unwrap_or(e.direction);
        let last = cloud.all.len() - 1;
        for _ in 0..count {
            let angle = (direction + (next() - 0.5) * e.spread).to_radians();
            let speed = e.speed[0] + (e.speed[1] - e.speed[0]) * next();
            let birth = (self.clock - (burst.over * next()) as f64).max(0.0);
            cloud.all[cloud.end & last] = Particle {
                at: burst.at,
                speed: Vec2::new(angle.cos(), angle.sin()) * speed,
                birth: (birth * TICKS) as u64 as u32,
                life: e.life[0] + (e.life[1] - e.life[0]) * next(),
                color,
                chance: next(),
            };
            cloud.end += 1;
        }
        self.chance = chance;
    }
}

impl Cloud {
    fn make_room(&mut self, count: usize) {
        let living = self.end - self.first;
        let wanted = (living + count).clamp(256, MOST).next_power_of_two();
        if wanted > self.all.len() {
            let mut all: Vec<Particle> = (self.first..self.end).map(|i| self.all[i & (self.all.len() - 1)]).collect();
            all.resize(wanted, Particle::default());
            (self.all, self.first, self.end, self.new) = (all, 0, living, 0);
        }
        // Without room, the oldest make place.
        self.first = self.first.max((self.end + count).saturating_sub(self.all.len()));
        self.new = self.new.max(self.first);
    }

    /// The living ones as places in the ring. The second part is for when they go around its end.
    fn parts(&self, from: usize) -> [std::ops::Range<usize>; 2] {
        if from >= self.end {
            return [0..0, 0..0];
        }
        let size = self.all.len();
        let (a, count) = (from & (size - 1), self.end - from);
        [a..(a + count).min(size), 0..(a + count).saturating_sub(size)]
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Sent {
    color: [[f32; 4]; 2],
    size: [f32; 2],
    gravity: f32,
    slow: f32,
    now: u32,
    spin: f32,
    layer: f32,
    glow: f32,
}

struct OnCard {
    particles: Option<wgpu::Buffer>,
    settings: wgpu::Buffer,
    group: wgpu::BindGroup,
}

/// What the graphics card needs for particles. Only made for games that have some.
pub(crate) struct Painter {
    dot: wgpu::RenderPipeline,
    picture: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    clouds: Vec<OnCard>,
}

impl Painter {
    pub fn new(kit: &Kit) -> Self {
        let layout = kit.uniform_layout("effect", wgpu::ShaderStages::VERTEX);
        let shader = kit.device.create_shader_module(wgpu::include_wgsl!("effects.wgsl"));
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Particle>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Uint32, 2 => Float32, 3 => Unorm8x4, 4 => Float32],
        })];
        let soft = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let pipeline = |fragment, layouts: &[_]| {
            kit.pipeline("particles", &shader, ["vertex", fragment], layouts, &buffers, kit.format, soft, true)
        };
        Self {
            dot: pipeline("soft_dot", &[Some(kit.camera), None, Some(&layout)]),
            picture: pipeline("pictured", &[Some(kit.camera), Some(kit.picture), Some(&layout)]),
            layout,
            clouds: Vec::new(),
        }
    }

    /// Sends the new ones to the graphics card.
    pub fn send(&mut self, kit: &Kit, effects: &mut Effects) {
        let now = (effects.clock * TICKS) as u64 as u32;
        while self.clouds.len() < effects.clouds.len() {
            let (settings, group) = kit.uniform("effect", size_of::<Sent>(), &self.layout);
            self.clouds.push(OnCard { particles: None, settings, group });
        }
        for (cloud, card) in effects.clouds.iter_mut().zip(&mut self.clouds) {
            if cloud.first == cloud.end {
                continue;
            }
            let bytes = std::mem::size_of_val(&cloud.all[..]) as u64;
            if card.particles.as_ref().is_none_or(|b| b.size() < bytes) {
                card.particles = Some(kit.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("particles"),
                    size: bytes,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
                cloud.new = cloud.first;
            }
            for part in cloud.parts(cloud.new) {
                if !part.is_empty() {
                    let at = (part.start * size_of::<Particle>()) as u64;
                    kit.queue.write_buffer(card.particles.as_ref().unwrap(), at, bytemuck::cast_slice(&cloud.all[part]));
                }
            }
            cloud.new = cloud.end;
            let e = &cloud.effect;
            let color = e.color.map(|c| {
                let [r, g, b] = light([c[0], c[1], c[2]]);
                [r, g, b, c[3] as f32 / 255.0]
            });
            let sent = Sent {
                color,
                size: e.size,
                gravity: e.gravity,
                slow: e.slow.max(0.0),
                now,
                spin: e.spin.to_radians(),
                layer: e.layer,
                glow: e.glow as u8 as f32,
            };
            kit.queue.write_buffer(&card.settings, 0, bytemuck::bytes_of(&sent));
        }
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass, effects: &Effects, i: usize, picture: impl Fn(TextureId) -> wgpu::BindGroup) {
        let (cloud, card) = (&effects.clouds[i], &self.clouds[i]);
        match cloud.effect.texture {
            None => pass.set_pipeline(&self.dot),
            Some(id) => {
                pass.set_pipeline(&self.picture);
                pass.set_bind_group(1, &picture(id), &[]);
            }
        }
        pass.set_bind_group(2, &card.group, &[]);
        pass.set_vertex_buffer(0, card.particles.as_ref().expect("was sent").slice(..));
        for part in cloud.parts(cloud.first) {
            if !part.is_empty() {
                pass.draw(0..4, part.start as u32..part.end as u32);
            }
        }
    }
}

impl Effects {
    /// Number, layer, glow and fixed of every effect that has particles now.
    pub(crate) fn seen(&self) -> impl Iterator<Item = (usize, &Effect)> {
        self.clouds.iter().enumerate().filter(|(_, c)| c.first < c.end).map(|(i, c)| (i, &c.effect))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn effect(life: f32) -> Effect {
        Effect {
            life: [life; 2],
            speed: [10.0; 2],
            direction: 90.0,
            spread: 0.0,
            size: [4.0; 2],
            color: [[255; 4]; 2],
            gravity: 0.0,
            slow: 0.0,
            spin: 0.0,
            texture: None,
            glow: false,
            layer: 0.0,
            fixed: false,
        }
    }

    fn burst(count: usize) -> Burst {
        Burst { at: Vec2::ONE, count, direction: None, color: None, over: 0.0 }
    }

    #[test]
    fn particles_live_and_go() {
        let mut all = Effects::default();
        all.set(vec![effect(1.0), effect(3.0)]);
        all.burst(0, burst(10));
        all.burst(1, burst(5));
        all.burst(7, burst(5));
        let up = all.clouds[0].all[0];
        assert!((up.speed - Vec2::new(0.0, 10.0)).length() < 1e-3);
        all.step(0.9);
        assert_eq!(all.count(), 15);
        all.step(0.2);
        assert_eq!(all.count(), 5);
        all.clear();
        assert_eq!(all.count(), 0);
        all.burst(0, Burst { at: Vec2::NAN, ..burst(3) });
        assert_eq!(all.count(), 0);
    }

    #[test]
    fn the_ring_grows_and_goes_around() {
        let mut all = Effects::default();
        all.set(vec![effect(1.0)]);
        let mut most = 0;
        for _ in 0..200 {
            all.burst(0, burst(50));
            all.step(0.05);
            most = most.max(all.count());
            let c = &all.clouds[0];
            let parts = c.parts(c.first);
            assert_eq!(parts[0].len() + parts[1].len(), all.count());
        }
        assert!((950..=1050).contains(&most), "{most}");
        assert!(all.clouds[0].all.len() <= 2048);
        // Too many: the oldest go, nothing breaks.
        for _ in 0..5 {
            all.burst(0, burst(MOST - 5));
        }
        assert_eq!(all.count(), MOST);
    }
}
