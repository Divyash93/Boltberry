//! Makes triangles from a posed character.

use crate::data::*;
use crate::pose::Pose;
use crate::world::Mat;
use glam::Vec4;

#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct Vertex {
    pub position: [f32; 2],
    /// 0 to 1, v points down as in the picture file. A mesh can be a little larger than its picture, so clamp at the edge.
    pub uv: [f32; 2],
    /// Red, green, blue, alpha. Not multiplied with alpha.
    pub color: [u8; 4],
}

/// Triangles in a row that can be drawn in one go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Batch {
    pub page: u32,
    pub blend: Blend,
    /// Second colour for the dark parts of the picture, black = none.
    pub dark: [u8; 3],
    /// Place in `Triangles::indices`.
    pub first_index: u32,
    pub index_count: u32,
}

/// The finished triangles, from back to front. Keep one and call `clear` each frame: then its memory is used again.
#[derive(Clone, Debug, Default)]
pub struct Triangles {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub batches: Vec<Batch>,
    points: Vec<[f32; 2]>,
    clip: Vec<[[f32; 2]; 3]>,
    corners: Vec<u32>,
    apart: bool,
}

impl Triangles {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
        self.batches.clear();
        self.apart = false;
    }

    /// What comes next begins a new batch, even if it has the same picture.
    pub fn part(&mut self) {
        self.apart = true;
    }

    fn batch(&mut self, page: u32, blend: Blend, dark: [u8; 3], added: usize) {
        if let Some(b) = self.batches.last_mut()
            && !self.apart
            && (b.page, b.blend, b.dark) == (page, blend, dark)
        {
            b.index_count += added as u32;
        } else if added > 0 {
            let first_index = (self.indices.len() - added) as u32;
            self.apart = false;
            self.batches.push(Batch { page, blend, dark, first_index, index_count: added as u32 });
        }
    }
}

const REGION_TRIANGLES: [u32; 6] = [0, 1, 2, 2, 3, 0];

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Adds up what the bones say about one point. The four turning parts are done in one step.
#[inline(always)]
fn held(mats: &[Mat], weights: impl Iterator<Item = Weight>) -> [f32; 2] {
    let mut turned = Vec4::ZERO;
    let (mut x, mut y) = (0.0, 0.0);
    for w in weights {
        let m = &mats[w.bone as usize];
        turned += Vec4::new(w.x, w.x, w.y, w.y) * Vec4::new(m.a, m.c, m.b, m.d);
        x += m.x * w.weight;
        y += m.y * w.weight;
    }
    let [ax, ay, bx, by] = turned.to_array();
    [ax + bx + x, ay + by + y]
}

/// The points of a mesh, box, path or clipping shape in the world.
pub(crate) fn world_points(sk: &Skeleton, pose: &Pose, mats: &[Mat], slot: usize, key: u32, g: &Geometry, mut put: impl FnMut([f32; 2])) {
    let bone = &mats[sk.slots[slot].bone];
    let moved = pose.deform_for[slot] == key && pose.deform_len[slot] as usize == g.deform_points();
    let at = sk.deform_at[slot][0] as usize;
    let deform = if moved { &pose.deform[at..at + g.deform_points()] } else { &[] };
    if !g.weighted() {
        if moved {
            for (p, d) in g.flat.iter().zip(deform) {
                put(bone.point([p[0] + d[0], p[1] + d[1]]));
            }
        } else {
            for p in &g.flat {
                put(bone.point(*p));
            }
        }
        return;
    }
    let mut first = 0;
    for &count in &g.counts {
        let range = first..first + count as usize;
        first = range.end;
        if moved {
            let weights = g.weights[range.clone()].iter().zip(&deform[range]);
            put(held(mats, weights.map(|(w, d)| Weight { x: w.x + d[0] * w.weight, y: w.y + d[1] * w.weight, ..*w })));
        } else {
            put(held(mats, g.weights[range].iter().copied()));
        }
    }
}

/// What is needed to draw one character.
pub(crate) struct Drawing<'a> {
    pub sk: &'a Skeleton,
    pub table: &'a [u32],
    pub active: &'a [bool],
    pub pose: &'a Pose,
    pub mats: &'a [Mat],
    pub color: [f32; 4],
    pub first_page: u32,
}

impl<'a> Drawing<'a> {
    pub fn attachment(&self, slot: usize) -> Option<&'a Attachment> {
        if !self.active[self.sk.slots[slot].bone] {
            return None;
        }
        let index = *self.table.get(self.pose.shown[slot] as usize)?;
        self.sk.attachments.get(index as usize)
    }

    /// Calls `put` for each corner of the pictures that are shown in this slot.
    pub fn picture_points(&self, slot: usize, a: &Attachment, mut put: impl FnMut([f32; 2])) {
        match a.kind {
            Kind::Region => {
                let m = &self.mats[self.sk.slots[slot].bone];
                a.corners.iter().for_each(|&p| put(m.point(p)));
            }
            Kind::Mesh if a.geometry != NONE => {
                let g = &self.sk.geometry[a.geometry as usize];
                world_points(self.sk, self.pose, self.mats, slot, self.pose.shown[slot], g, put);
            }
            _ => {}
        }
    }

    pub fn add(&self, out: &mut Triangles) {
        let mut clip_until = NONE;
        let mut clipping = false;
        for &slot in &self.pose.order {
            let at = slot as usize;
            if let Some(a) = self.attachment(at) {
                match a.kind {
                    Kind::Region | Kind::Mesh => self.add_picture(at, a, clipping, out),
                    Kind::Clip => {
                        self.start_clip(at, a, out);
                        clipping = !out.clip.is_empty();
                        clip_until = a.end_slot;
                        continue;
                    }
                    _ => {}
                }
            }
            if clipping && slot == clip_until {
                clipping = false;
            }
        }
    }

    fn add_picture(&self, slot: usize, a: &Attachment, clipping: bool, out: &mut Triangles) {
        let sk = self.sk;
        let mut look = a.look;
        if let Some(s) = a.sequence {
            let frame = self.pose.frame[slot];
            look += (if frame >= 0 { frame } else { s.setup }).clamp(0, s.count - 1) as u32;
        }
        let Some(&Look { page, uvs }) = sk.art.looks.get(look as usize) else { return };
        if page == NONE {
            return;
        }
        let page = page + self.first_page;
        let c = &self.pose.values[sk.color_at(slot)..][..7];
        let color = std::array::from_fn(|i| byte(self.color[i] * c[i] * a.color[i]));
        let data = &sk.slots[slot];
        let dark = if data.dark.is_some() { [byte(c[4]), byte(c[5]), byte(c[6])] } else { [0; 3] };
        let uvs = &sk.art.uvs[uvs as usize..];
        let base = out.vertices.len();

        if a.kind == Kind::Region {
            let m = &self.mats[data.bone];
            if !clipping {
                let corner = |i: usize| Vertex { position: m.point(a.corners[i]), uv: uvs[i], color };
                out.vertices.extend_from_slice(&[corner(0), corner(1), corner(2), corner(3)]);
                out.indices.extend_from_slice(&REGION_TRIANGLES.map(|i| base as u32 + i));
                out.batch(page, data.blend, dark, 6);
                return;
            }
            out.points.clear();
            out.points.extend(a.corners.iter().map(|&p| m.point(p)));
            let added = clip_all(out, &REGION_TRIANGLES, uvs, color);
            out.batch(page, data.blend, dark, added);
            return;
        }
        if a.geometry == NONE {
            return;
        }
        let g = &sk.geometry[a.geometry as usize];
        if clipping {
            out.points.clear();
            let points = &mut out.points;
            self.picture_points(slot, a, |p| points.push(p));
            let added = clip_all(out, &g.triangles, uvs, color);
            out.batch(page, data.blend, dark, added);
            return;
        }
        let key = self.pose.shown[slot];
        let uvs = &uvs[..g.points];
        if self.pose.deform_for[slot] == key {
            out.vertices.reserve(g.points);
            let mut uv = uvs.iter();
            let vertices = &mut out.vertices;
            world_points(sk, self.pose, self.mats, slot, key, g, |position| {
                if let Some(&uv) = uv.next() {
                    vertices.push(Vertex { position, uv, color });
                }
            });
        } else if g.weighted() {
            let mut first = 0;
            out.vertices.extend(g.counts.iter().zip(uvs).map(|(&count, &uv)| {
                let end = first + count as usize;
                let position = held(self.mats, g.weights[first..end].iter().copied());
                first = end;
                Vertex { position, uv, color }
            }));
        } else {
            let m = &self.mats[data.bone];
            out.vertices.extend(g.flat.iter().zip(uvs).map(|(&p, &uv)| Vertex { position: m.point(p), uv, color }));
        }
        out.indices.extend(g.triangles.iter().map(|&i| base as u32 + i));
        out.batch(page, data.blend, dark, g.triangles.len());
    }

    fn start_clip(&self, slot: usize, a: &Attachment, out: &mut Triangles) {
        out.clip.clear();
        out.points.clear();
        if a.geometry == NONE {
            return;
        }
        let g = &self.sk.geometry[a.geometry as usize];
        let points = &mut out.points;
        // As in Osteon, deform keys do not change a clipping shape. No deform belongs to this number.
        world_points(self.sk, self.pose, self.mats, slot, NONE - 1, g, |p| points.push(p));
        cut_into_triangles(&out.points, &mut out.corners, &mut out.clip);
    }
}

/// Twice the area of the triangle; positive when it turns to the left.
fn side(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

/// Cuts a polygon into triangles by taking away one ear after the other.
fn cut_into_triangles(points: &[[f32; 2]], corners: &mut Vec<u32>, out: &mut Vec<[[f32; 2]; 3]>) {
    let n = points.len();
    if n < 3 {
        return;
    }
    corners.clear();
    corners.extend(0..n as u32);
    let area: f32 = (0..n).map(|i| points[i][0] * points[(i + 1) % n][1] - points[(i + 1) % n][0] * points[i][1]).sum();
    if area < 0.0 {
        corners.reverse();
    }
    while corners.len() > 3 {
        let count = corners.len();
        let ear = (0..count).find(|&i| {
            let near = [corners[(i + count - 1) % count], corners[i], corners[(i + 1) % count]];
            let [a, b, c] = near.map(|k| points[k as usize]);
            side(a, b, c) > 0.0
                && !corners.iter().any(|q| {
                    let p = points[*q as usize];
                    let s = [side(a, b, p), side(b, c, p), side(c, a, p)];
                    !near.contains(q) && !(s.iter().any(|&v| v < 0.0) && s.iter().any(|&v| v > 0.0))
                })
        });
        let Some(i) = ear else { return };
        out.push([corners[(i + count - 1) % count], corners[i], corners[(i + 1) % count]].map(|k| points[k as usize]));
        corners.remove(i);
    }
    out.push([corners[0], corners[1], corners[2]].map(|k| points[k as usize]));
}

/// Adds the parts of the triangles (of `out.points`) that are inside the clipping shape. Returns the number of indices.
fn clip_all(out: &mut Triangles, triangles: &[u32], uvs: &[[f32; 2]], color: [u8; 4]) -> usize {
    let before = out.indices.len();
    for t in triangles.as_chunks::<3>().0 {
        let corner = |i: usize| {
            let k = t[i] as usize;
            [out.points[k][0], out.points[k][1], uvs[k][0], uvs[k][1]]
        };
        let whole = [corner(0), corner(1), corner(2)];
        for shape in &out.clip {
            // Three corners, and each of the three edges can add one more.
            let mut poly = [[0.0f32; 4]; 8];
            poly[..3].copy_from_slice(&whole);
            let mut n = 3;
            for e in 0..3 {
                let (from, to) = (shape[e], shape[(e + 1) % 3]);
                let mut next = [[0.0f32; 4]; 8];
                let mut m = 0;
                for i in 0..n {
                    let (p, last) = (poly[i], poly[(i + n - 1) % n]);
                    let here = side(from, to, [p[0], p[1]]);
                    let there = side(from, to, [last[0], last[1]]);
                    if (here >= 0.0) != (there >= 0.0) && m < 8 {
                        let t = there / (there - here);
                        next[m] = std::array::from_fn(|k| last[k] + (p[k] - last[k]) * t);
                        m += 1;
                    }
                    if here >= 0.0 && m < 8 {
                        next[m] = p;
                        m += 1;
                    }
                }
                (poly, n) = (next, m);
            }
            if n < 3 {
                continue;
            }
            let base = out.vertices.len() as u32;
            out.vertices.extend(poly[..n].iter().map(|p| Vertex { position: [p[0], p[1]], uv: [p[2], p[3]], color }));
            for k in 1..n as u32 - 1 {
                out.indices.extend_from_slice(&[base, base + k, base + k + 1]);
            }
        }
    }
    out.indices.len() - before
}
