//! Finds the first thing that a straight line hits.

use crate::berries::{ANGLE, Berries, KindId, X, Y};
use crate::form::{Form, Pose, turn_of};
use crate::physics::{Area, Cells, Shape, all_same};
use glam::Vec2;

/// All berries of one kind, sorted so that a line only looks at those near it.
pub struct Rays {
    kind: KindId,
    form: Form,
    /// True if the shape stands like the angle says.
    turns: bool,
    /// What the berries were like when they were sorted.
    seen: Option<(u64, usize, u64)>,
    places: [Vec<f32>; 2],
    poses: Vec<Pose>,
    areas: Vec<Area>,
    rows: Vec<u32>,
    cells: Cells,
}

impl Rays {
    /// `parts` are the corners of a free shape, like in [`crate::Body`].
    pub fn new(kind: KindId, shape: Shape, parts: &[Vec<Vec2>], turns: bool) -> Self {
        Self {
            kind,
            form: Form::new(shape, parts, 0.0),
            turns,
            seen: None,
            places: Default::default(),
            poses: Vec::new(),
            areas: Vec::new(),
            rows: Vec::new(),
            cells: Cells::default(),
        }
    }

    /// The same, but it has not looked at any berry yet.
    pub fn fresh(&self) -> Self {
        Self {
            kind: self.kind,
            form: self.form.clone(),
            turns: self.turns,
            seen: None,
            places: Default::default(),
            poses: Vec::new(),
            areas: Vec::new(),
            rows: Vec::new(),
            cells: Cells::default(),
        }
    }

    /// Looks where the berries are now. Does nothing if all are where they were.
    pub fn look(&mut self, berries: &Berries) {
        let table = berries.table(self.kind);
        let now = (table.changes(), table.staying(), if self.turns { table.turned() } else { 0 });
        let [x, y] = [X, Y].map(|c| table.column(c));
        if self.seen == Some(now) && all_same(&self.places[0], x) && all_same(&self.places[1], y) {
            return;
        }
        self.seen = Some(now);
        for (old, new) in self.places.iter_mut().zip([x, y]) {
            old.clear();
            old.extend_from_slice(new);
        }
        (self.poses.clear(), self.areas.clear(), self.rows.clear());
        let upright = self.form.half(Vec2::X);
        for row in 0..table.len() {
            let at = Vec2::new(x[row], y[row]);
            if table.is_leaving(row) || !at.is_finite() {
                continue;
            }
            let turn = if self.turns { turn_of(table.column(ANGLE)[row]) } else { Vec2::X };
            let half = if turn == Vec2::X { upright } else { self.form.half(turn) };
            self.rows.push(row as u32);
            self.poses.push(Pose { at, turn });
            self.areas.push(Area::new(at - half, at + half));
        }
        self.cells.build(&self.areas, (self.form.reach * 2.0).clamp(1.0, 1e6));
    }

    /// How far it is from `from` to the first berry on the way to `to`. The whole way if there is
    /// none. The berry in the row `not` does not count.
    pub fn cast(&self, from: Vec2, to: Vec2, not: Option<usize>) -> f32 {
        let way = to - from;
        // Exactly how scripts work out a distance, so the two can be compared.
        let long = (way.x * way.x + way.y * way.y).sqrt();
        if !long.is_finite() || !from.is_finite() || long == 0.0 && self.areas.is_empty() {
            return long;
        }
        let mut best = 1.0f32;
        self.cells.along(from, way, |i, best| {
            let i = i as usize;
            if not != Some(self.rows[i] as usize)
                && let Some(part) = self.form.ray(self.poses[i], from, way)
            {
                *best = best.min(part);
            }
        }, &mut best);
        if best < 1.0 { long * best } else { long }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Blend, Kind, Look, TextureId};

    fn world() -> (Berries, KindId) {
        let mut berries = Berries::default();
        let kind = berries.add_kind(Kind {
            texture: TextureId::default(),
            blend: Blend::Soft,
            layer: 0.0,
            look: Look::new(Vec2::ONE),
            reach: 0.0,
            half: None,
            fields: Vec::new(),
            visible: true,
            fixed: false,
        });
        (berries, kind)
    }

    #[test]
    fn a_line_finds_the_first_wall() {
        let (mut w, wall) = world();
        for x in [100.0, 50.0, 200.0] {
            w.add(wall, x, 0.0);
        }
        let mut rays = Rays::new(wall, Shape::Box(Vec2::splat(10.0)), &[], true);
        rays.look(&w);
        let cast = |rays: &Rays, x: f32, y: f32| rays.cast(Vec2::ZERO, Vec2::new(x, y), None);
        assert!((cast(&rays, 300.0, 0.0) - 40.0).abs() < 1e-3);
        assert_eq!(cast(&rays, 30.0, 0.0), 30.0);
        assert_eq!(cast(&rays, 0.0, 70.0), 70.0);
        assert_eq!(rays.cast(Vec2::new(50.0, 3.0), Vec2::new(0.0, 0.0), None), 0.0, "it begins inside");
        assert!((rays.cast(Vec2::ZERO, Vec2::new(300.0, 0.0), Some(1)) - 90.0).abs() < 1e-3);
        // Turned by 45 degrees the corner comes nearer.
        w.table_mut(wall).column_mut(ANGLE)[1] = 45.0;
        rays.look(&w);
        assert!((cast(&rays, 300.0, 0.0) - (50.0 - 200.0f32.sqrt())).abs() < 1e-2);
        w.table_mut(wall).remove(1);
        rays.look(&w);
        assert!((cast(&rays, 300.0, 0.0) - 90.0).abs() < 1e-3);
        for bad in [f32::NAN, f32::INFINITY, 1e30] {
            cast(&rays, bad, 1.0);
        }
    }

    #[test]
    fn the_grid_finds_the_same_as_looking_at_everything() {
        let (mut w, kind) = world();
        let mut random = 77u32;
        let mut next = |spread: f32| {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            (random as f32 / u32::MAX as f32 - 0.5) * spread
        };
        for _ in 0..500 {
            let row = w.table_mut(kind).add(next(2000.0), next(2000.0));
            w.table_mut(kind).column_mut(ANGLE)[row] = next(360.0);
        }
        let mut hits = 0;
        for shape in [Shape::Round(7.0), Shape::Box(Vec2::new(30.0, 4.0)), Shape::Capsule(Vec2::new(5.0, 90.0))] {
            let mut rays = Rays::new(kind, shape, &[], true);
            rays.look(&w);
            for i in 0..400 {
                let from = Vec2::new(next(2400.0), next(2400.0));
                // Also exactly along the squares.
                let way = [Vec2::new(next(900.0), next(900.0)), Vec2::new(next(900.0), 0.0), Vec2::new(0.0, next(5000.0))][i % 3];
                let parts = rays.poses.iter().filter_map(|p| rays.form.ray(*p, from, way));
                let wanted = way.length() * parts.fold(1.0, f32::min);
                let found = rays.cast(from, from + way, None);
                assert!((found - wanted).abs() < 0.05, "{shape:?} {from} {way}: {found}, not {wanted}");
                hits += (wanted < way.length()) as u32;
            }
        }
        assert!(hits > 200, "{hits}");
    }
}
