//! Smooth ribbons behind things that move, like the light of a sword or the track of a ship.
//!
//! The places where a berry was are kept for a short time, and a ribbon that gets thinner and
//! fades is drawn through them. This is only for the eye: nothing in the game depends on it.

use crate::berries::{Berry, KindId};
use crate::eye::Kit;
use glam::Vec2;
use std::collections::{BTreeMap, VecDeque};
use std::ops::Range;

/// Who jumps farther than this in one frame was put somewhere else, and leaves no line there.
const JUMP: f32 = 250.0;
/// A new point comes after so many units of the game.
const STEP: f32 = 3.0;
/// The longest time that a trail can last.
const LONGEST: f32 = 30.0;

/// How the trail of a berry looks now.
#[derive(Clone, Copy, Debug)]
pub struct Trail {
    /// So many seconds until it is gone.
    pub seconds: f32,
    /// How wide it is next to the berry.
    pub width: f32,
    pub color: [u8; 4],
    pub layer: f32,
}

struct Line {
    kind: KindId,
    look: Trail,
    head: Vec2,
    /// From the oldest to the newest, with their age in seconds.
    points: VecDeque<(Vec2, f32)>,
    /// It was there in this frame.
    there: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Corner {
    at: [f32; 3],
    /// From one edge to the other: -1 to 1.
    side: f32,
    color: [u8; 4],
}

/// A line that is there only in this frame, like a rope.
struct Rope {
    kind: KindId,
    points: Vec<Vec2>,
    width: f32,
    color: [u8; 4],
    layer: f32,
}

/// All trails of a game. In every frame: `step`, then `follow` for every berry that has one, then `finish`.
#[derive(Default)]
pub struct Trails {
    lines: BTreeMap<(u32, u32, u32), Line>,
    ropes: Vec<Rope>,
    corners: Vec<Corner>,
    pub(crate) parts: Vec<(KindId, Range<u32>)>,
}

impl Trails {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn step(&mut self, dt: f32) {
        for line in self.lines.values_mut() {
            line.points.iter_mut().for_each(|p| p.1 += dt);
            line.there = false;
        }
    }

    pub fn follow(&mut self, berry: Berry, at: Vec2, look: Trail) {
        let seconds = look.seconds.min(LONGEST);
        if !at.is_finite() || !(seconds > 0.0) || !look.width.is_finite() {
            return;
        }
        let look = Trail { seconds, ..look };
        let line = self.lines.entry(berry.numbers()).or_insert_with(|| Line { kind: berry.kind(), look, head: at, points: VecDeque::new(), there: true });
        if line.head.distance(at) > JUMP {
            line.points.clear();
        }
        (line.head, line.look, line.there) = (at, look, true);
        if line.points.back().is_none_or(|p| p.0.distance(at) >= STEP) {
            line.points.push_back((at, 0.0));
        }
    }

    /// Draws a line through these points behind the berries of this kind. Say it again in every frame.
    pub fn rope(&mut self, kind: KindId, points: Vec<Vec2>, width: f32, color: [u8; 4], layer: f32) {
        if width > 0.0 && width.is_finite() && points.iter().all(|p| p.is_finite()) {
            self.ropes.push(Rope { kind, points, width, color, layer });
        }
    }

    /// Makes the ribbons. Trails of berries that are gone fade away.
    pub fn finish(&mut self) {
        self.corners.clear();
        self.parts.clear();
        self.lines.retain(|_, line| {
            while line.points.front().is_some_and(|p| p.1 >= line.look.seconds) {
                line.points.pop_front();
            }
            line.there || line.points.len() > 1
        });
        let (corners, parts) = (&mut self.corners, &mut self.parts);
        let mut part = |kind: KindId, draw: &dyn Fn(&mut Vec<Corner>)| {
            let begin = corners.len() as u32;
            draw(corners);
            let end = corners.len() as u32;
            match parts.last_mut() {
                Some(last) if last.0 == kind => last.1.end = end,
                _ if end > begin => parts.push((kind, begin..end)),
                _ => {}
            }
        };
        for line in self.lines.values() {
            part(line.kind, &|corners| add(corners, line));
        }
        for rope in self.ropes.drain(..) {
            let look = Trail { seconds: 1.0, width: rope.width, color: rope.color, layer: rope.layer };
            part(rope.kind, &|corners| ribbon(corners, look, rope.points.len(), |i| (rope.points[i], 0.0)));
        }
    }
}

fn add(corners: &mut Vec<Corner>, line: &Line) {
    let head = line.there.then_some((line.head, 0.0));
    // The newest point can be where the berry is. Two at one place have no direction.
    let count = line.points.len() - (head.is_some() && line.points.back().is_some_and(|p| p.0.distance(line.head) < 0.01)) as usize;
    let count = count + head.is_some() as usize;
    ribbon(corners, line.look, count, |i| if i + 1 == count && let Some(head) = head { head } else { line.points[i] });
}

/// A line through points that have an age. The older, the thinner.
fn ribbon(corners: &mut Vec<Corner>, look: Trail, count: usize, point: impl Fn(usize) -> (Vec2, f32)) {
    let Trail { seconds, width, color, layer } = look;
    if count < 2 {
        return;
    }
    for i in 0..count {
        let (at, age) = point(i);
        let way = (point((i + 1).min(count - 1)).0 - point(i.saturating_sub(1)).0).normalize_or_zero();
        let left = (1.0 - age / seconds).clamp(0.0, 1.0);
        let out = way.perp() * (width * 0.5 * left);
        let color = [color[0], color[1], color[2], (color[3] as f32 * left) as u8];
        let pair = [(1.0, at + out), (-1.0, at - out)].map(|(side, at)| Corner { at: [at.x, at.y, layer], side, color });
        // All ribbons are one strip. Between two of them are corners at the same place.
        if i == 0 && let Some(last) = corners.last().copied() {
            corners.extend([last, pair[0]]);
        }
        corners.extend(pair);
    }
}

pub(crate) struct TrailPainter {
    pipeline: wgpu::RenderPipeline,
    corners: Option<wgpu::Buffer>,
}

impl TrailPainter {
    pub fn new(kit: &Kit) -> Self {
        let shader = kit.device.create_shader_module(wgpu::include_wgsl!("trails.wgsl"));
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Corner>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Unorm8x4],
        })];
        let soft = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        Self { pipeline: kit.pipeline("trails", &shader, ["vertex", "ribbon"], &[Some(kit.camera)], &buffers, kit.format, soft, true), corners: None }
    }

    pub fn send(&mut self, kit: &Kit, trails: &Trails) {
        let bytes: &[u8] = bytemuck::cast_slice(&trails.corners);
        if self.corners.as_ref().is_none_or(|b| b.size() < bytes.len() as u64) {
            self.corners = Some(kit.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("trails"),
                size: (bytes.len() as u64).next_power_of_two().max(4096),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        kit.queue.write_buffer(self.corners.as_ref().unwrap(), 0, bytes);
    }

    /// The camera must be set already.
    pub fn draw(&self, pass: &mut wgpu::RenderPass, part: Range<u32>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, self.corners.as_ref().expect("was sent").slice(..));
        pass.draw(part, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::berries::Berries;

    const LOOK: Trail = Trail { seconds: 1.0, width: 10.0, color: [255; 4], layer: 0.0 };

    fn berry(all: &mut Berries) -> Berry {
        let kind = all.add_kind(crate::berries::Kind {
            texture: Default::default(),
            blend: crate::Blend::Soft,
            layer: 0.0,
            look: crate::Look::new(Vec2::ONE),
            reach: 0.0,
            half: None,
            fields: vec![],
            visible: true,
            fixed: false,
        });
        all.add(kind, 0.0, 0.0)
    }

    fn frame(t: &mut Trails, dt: f32, at: Option<(Berry, f32)>) {
        t.step(dt);
        if let Some((b, x)) = at {
            t.follow(b, Vec2::new(x, 0.0), LOOK);
        }
        t.finish();
    }

    #[test]
    fn a_trail_grows_and_fades() {
        let b = berry(&mut Berries::default());
        let mut t = Trails::default();
        frame(&mut t, 0.1, Some((b, 0.0)));
        assert!(t.parts.is_empty());
        for i in 1..=30 {
            frame(&mut t, 0.1, Some((b, i as f32 * 10.0)));
        }
        // One second is ten steps of 10.
        let x: Vec<f32> = t.corners.iter().map(|c| c.at[0]).collect();
        assert_eq!((x[0], *x.last().unwrap()), (210.0, 300.0));
        assert_eq!(t.corners.last().unwrap().at[1], -5.0);
        assert!(t.corners[0].at[1].abs() < 1.0 && t.corners[0].color[3] < 40);
        // The berry is gone, and then the trail.
        frame(&mut t, 0.1, None);
        assert_eq!(t.parts.len(), 1);
        for _ in 0..10 {
            frame(&mut t, 0.1, None);
        }
        assert!(t.parts.is_empty() && t.lines.is_empty());
    }

    #[test]
    fn a_jump_and_a_pause_leave_no_line() {
        let b = berry(&mut Berries::default());
        let mut t = Trails::default();
        for x in [0.0, 10.0, 20.0, 900.0] {
            frame(&mut t, 0.1, Some((b, x)));
        }
        assert!(t.parts.is_empty());
        frame(&mut t, 0.1, Some((b, 910.0)));
        let before = t.corners.len();
        for _ in 0..50 {
            frame(&mut t, 0.0, Some((b, 910.0)));
        }
        assert_eq!((t.corners.len(), t.lines.len()), (before, 1));
    }

    #[test]
    fn many_ribbons_are_one_strip() {
        let mut all = Berries::default();
        let (a, b) = (berry(&mut all), berry(&mut all));
        let mut t = Trails::default();
        for i in 0..3 {
            t.step(0.1);
            for b in [a, b] {
                t.follow(b, Vec2::new(i as f32 * 10.0, 0.0), LOOK);
            }
            t.finish();
        }
        assert_eq!(t.parts.len(), 2);
        assert_eq!(t.parts[0].1.end, t.parts[1].1.start);
    }
}
