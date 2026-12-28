//! Berries that stand on the ground hide each other: whoever is lower on the screen is in front.
//!
//! For that, all of them on one layer are put into one list from the back to the front, no matter
//! which table they come from. Neighbours in it with the same picture are drawn in one go.

use crate::berries::{ANGLE, OWN, Stand, Table, X, Y};
use crate::camera::Camera;
use crate::eye::Shade;
use crate::gpu::Stream;
use crate::sprites::Look;
use bytemuck::cast_slice;
use glam::Vec2;
use std::ops::Range;

/// Neighbours in the crowd that belong to one table.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Run {
    pub table: usize,
    /// Places in the lists of the crowd. For a mesh: which of its parts.
    pub part: Range<usize>,
}

#[derive(Default)]
pub(crate) struct Crowd {
    /// Where every layer begins in the order of the tables, and which runs it has.
    groups: Vec<(usize, Range<usize>)>,
    runs: Vec<Run>,
    /// x, y, z and angle.
    places: [Vec<f32>; OWN],
    looks: Vec<Look>,
    /// The own values of shaders.
    values: Vec<[f32; 4]>,
    streams: Option<Box<[Stream; OWN + 2]>>,
    sorted: Vec<u64>,
    all: Vec<(u32, u32)>,
}

/// A whole number that is smaller for something that is higher up.
fn rank(foot: f32) -> u32 {
    let bits = (-foot).to_bits();
    if bits >> 31 == 1 { !bits } else { bits | 1 << 31 }
}

impl Crowd {
    /// Finds everybody who stands and can be seen. `order` is how the tables are drawn.
    pub fn gather(&mut self, tables: &[Table], order: &[usize], stands: &[bool], cameras: [&Camera; 2], shaded: &[Shade]) {
        self.groups.clear();
        self.runs.clear();
        self.places.iter_mut().for_each(Vec::clear);
        self.looks.clear();
        self.values.clear();
        if !stands.contains(&true) {
            return;
        }
        let shows = cameras.map(Camera::shows);
        let mut place = 0;
        while place < order.len() {
            if !stands[order[place]] {
                place += 1;
                continue;
            }
            let layer = tables[order[place]].kind.layer;
            let count = order[place..].iter().take_while(|i| stands[**i] && tables[**i].kind.layer == layer).count();
            self.sorted.clear();
            self.all.clear();
            let mut first = None;
            for (step, &i) in order[place..place + count].iter().enumerate() {
                let table = &tables[i];
                if table.is_empty() || !table.kind.visible {
                    continue;
                }
                // Only for the first one that can be seen, the drawer asks for the runs.
                first.get_or_insert(place + step);
                self.add(table, i as u32, shows[table.kind.fixed as usize]);
            }
            let begin = self.runs.len();
            self.sorted.sort_unstable();
            for at in 0..self.sorted.len() {
                let (table, row) = self.all[self.sorted[at] as u32 as usize];
                self.push(tables, table as usize, row as usize, shaded);
            }
            if let Some(first) = first {
                self.groups.push((first, begin..self.runs.len()));
            }
            place += count;
        }
    }

    fn add(&mut self, table: &Table, i: u32, [low, high]: [Vec2; 2]) {
        let mut one = |foot: f32, row: usize| {
            self.sorted.push((rank(foot) as u64) << 32 | self.all.len() as u64);
            self.all.push((i, row as u32));
        };
        if let Some(mesh) = &table.mesh {
            mesh.feet.iter().enumerate().for_each(|(row, f)| one(f.0, row));
            return;
        }
        let (x, y) = (table.column(X), table.column(Y));
        for (row, look) in table.looks().iter().enumerate() {
            let at = Vec2::new(x[row], y[row]);
            // However it is turned, it does not reach farther than this.
            let far = (look.size.x.abs() + look.size.y.abs() * (1.0 + look.shear.abs())) * 0.5;
            if (at + far).cmpge(low).all() && (at - far).cmple(high).all() {
                one(match table.stands {
                    Some(Stand::Column(c)) => table.column(c)[row],
                    Some(Stand::Below(foot)) => at.y - foot * table.stretch(row).map_or(1.0, |s| s.scale.y.abs()),
                    None => at.y,
                }, row);
            }
        }
    }

    fn push(&mut self, tables: &[Table], i: usize, row: usize, shaded: &[Shade]) {
        let table = &tables[i];
        let begin = self.groups.last().map_or(0, |g| g.1.end);
        let last = if self.runs.len() > begin { self.runs.last_mut().filter(|r| r.table == i) } else { None };
        if let Some(mesh) = &table.mesh {
            let end = mesh.feet.get(row + 1).map_or(mesh.parts.len(), |f| f.1);
            let part = mesh.feet[row].1..end;
            match last {
                Some(run) if run.part.end == part.start => run.part.end = part.end,
                _ => self.runs.push(Run { table: i, part }),
            }
            return;
        }
        let at = self.looks.len();
        for (to, column) in self.places.iter_mut().zip([X, Y, crate::berries::Z, ANGLE]) {
            to.push(table.column(column)[row]);
        }
        self.looks.push(table.looks()[row]);
        let shade = shaded.iter().find(|s| s.kind.0 as usize == i);
        self.values.push(shade.map_or([0.0; 4], |s| s.own.map(|c| c.map_or(0.0, |c| table.column(c)[row]))));
        match last {
            Some(run) => run.part.end = at + 1,
            None => self.runs.push(Run { table: i, part: at..at + 1 }),
        }
    }

    pub fn send(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, direct: bool) {
        if self.looks.is_empty() {
            return;
        }
        let streams = self.streams.get_or_insert_with(|| Box::new(std::array::from_fn(|_| Stream::new())));
        let lists = self.places.iter().map(|p| cast_slice(p)).chain([cast_slice(&self.looks), cast_slice(&self.values)]);
        for (stream, bytes) in streams.iter_mut().zip(lists) {
            stream.write(device, queue, encoder, bytes, direct);
        }
    }

    /// What is drawn when the table at this place in the order has its turn.
    pub fn runs_from(&self, place: usize) -> &[Run] {
        self.groups.iter().find(|g| g.0 == place).map_or(&[], |g| &self.runs[g.1.clone()])
    }

    /// The lists for the normal way of drawing.
    pub fn lists(&self) -> impl Iterator<Item = &wgpu::Buffer> {
        self.streams.as_ref().expect("was sent").iter().take(OWN + 1).map(Stream::buffer)
    }

    pub fn own(&self) -> &wgpu::Buffer {
        self.streams.as_ref().expect("was sent")[OWN + 1].buffer()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Berries, Blend, Kind, KindId};

    fn kind(berries: &mut Berries, layer: f32, stands: bool) -> KindId {
        let id = berries.add_kind(Kind {
            texture: Default::default(),
            blend: Blend::Soft,
            layer,
            look: Look::new(Vec2::splat(10.0)),
            reach: 0.0,
            fields: vec![],
            half: None,
            visible: true,
            fixed: false,
        });
        berries.table_mut(id).stands = stands.then_some(Stand::Below(5.0));
        id
    }

    #[test]
    fn whoever_is_lower_is_in_front() {
        assert!(rank(5.0) < rank(4.0) && rank(4.0) < rank(0.0) && rank(0.0) < rank(-0.5) && rank(-0.5) < rank(-900.0));
        let mut berries = Berries::default();
        let [tree, grass, man, roof] = [(0.0, true), (0.0, false), (0.0, true), (1.0, true)].map(|(l, s)| kind(&mut berries, l, s));
        for (id, y) in [(tree, 50.0), (tree, -50.0), (tree, -60.0), (tree, 9000.0), (grass, 0.0), (man, 0.0), (roof, 70.0)] {
            berries.table_mut(id).add(y * 0.1, y);
        }
        let camera = Camera::flat(Vec2::ZERO, Vec2::new(400.0, 400.0));
        let tables = &mut berries.tables;
        let mut crowd = Crowd::default();
        let order = [grass, tree, man, roof].map(|k| k.0 as usize);
        crowd.gather(tables, &order, &[true, false, true, true], [&camera; 2], &[]);
        let run = |id: KindId, part| Run { table: id.0 as usize, part };
        // The one far outside of the window is left out.
        assert_eq!(crowd.runs_from(1), [run(tree, 0..1), run(man, 1..2), run(tree, 2..4)]);
        assert_eq!(crowd.runs_from(2), []);
        assert_eq!(crowd.runs_from(3), [run(roof, 4..5)]);
        assert_eq!(crowd.places[Y], [50.0, 0.0, -50.0, -60.0, 70.0]);
    }

    /// Run it with: cargo test --release -p boltberry speed_of_a_crowd -- --ignored --nocapture
    #[test]
    #[ignore]
    fn speed_of_a_crowd() {
        for count in [1000, 10_000, 100_000] {
            let mut berries = Berries::default();
            let ids = [0; 4].map(|_| kind(&mut berries, 0.0, true));
            for i in 0..count {
                berries.table_mut(ids[i % 4]).add((i * 7919 % 1900) as f32 - 950.0, (i * 104_729 % 1000) as f32 - 500.0);
            }
            let camera = Camera::flat(Vec2::ZERO, Vec2::new(1920.0, 1080.0));
            let mut crowd = Crowd::default();
            let mut best = f64::MAX;
            for _ in 0..50 {
                let start = std::time::Instant::now();
                crowd.gather(&mut berries.tables, &[0, 1, 2, 3], &[true; 4], [&camera; 2], &[]);
                best = best.min(start.elapsed().as_secs_f64() * 1000.0);
            }
            println!("{count} standing: {best:.3} ms, {} runs", crowd.runs.len());
        }
    }
}
