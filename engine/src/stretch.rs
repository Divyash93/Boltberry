//! Berries that are bigger, wider or more slanted than the others of their kind.

use crate::berries::Table;
use crate::physics::{Shape, all_same};
use glam::Vec2;

/// How one berry is changed around its middle, before it is turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    pub scale: Vec2,
    /// How far something goes to the right for each unit up.
    pub shear: f32,
}

/// Where the kind keeps this: how big, how wide, how high and how slanted in degrees, in four
/// columns from here on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretches {
    pub first: usize,
    /// So much of the shape for touching is only there to feel things side by side. It stays the same.
    pub more: f32,
}

/// Nothing is thinner than this for others.
const THIN: f32 = 0.01;

impl Stretch {
    pub const NONE: Self = Self { scale: Vec2::ONE, shear: 0.0 };

    /// From the four values that a berry has. Broken numbers change nothing.
    pub fn new([all, wide, high, shear]: [f32; 4]) -> Self {
        let scale = Vec2::new(all * wide, all * high);
        Self {
            scale: if scale.is_finite() { scale } else { Vec2::ONE },
            shear: if shear == 0.0 || !shear.is_finite() { 0.0 } else { shear.clamp(-85.0, 85.0).to_radians().tan() },
        }
    }

    pub fn put(self, p: Vec2) -> Vec2 {
        let p = p * self.scale;
        Vec2::new(p.x + p.y * self.shear, p.y)
    }

    /// Nothing goes farther out than this many times what it did before.
    pub fn most(self) -> f32 {
        self.scale.abs().max_element() * (1.0 + self.shear.abs())
    }

    /// The shape without the shear. A ball that is only wider becomes a capsule.
    pub(crate) fn shape(self, shape: Shape, more: f32) -> Shape {
        let scale = self.scale.abs();
        let one = |half: Vec2| ((half - more) * scale).max(Vec2::splat(THIN)) + more;
        match shape {
            Shape::Round(r) => {
                let half = one(Vec2::splat(r));
                if half.x == half.y { Shape::Round(half.x) } else { Shape::Capsule(half) }
            }
            Shape::Box(half) => Shape::Box(one(half)),
            Shape::Capsule(half) => Shape::Capsule(one(half)),
        }
    }

    /// The corners of a shape that has some, or is slanted.
    pub(crate) fn corners(self, shape: Shape, parts: &[Vec<Vec2>]) -> Vec<Vec<Vec2>> {
        let mut parts = if parts.is_empty() { vec![around(shape)] } else { parts.to_vec() };
        for part in &mut parts {
            part.iter_mut().for_each(|p| *p = self.put(*p));
            if self.scale.x * self.scale.y < 0.0 {
                // In a mirror, they would go the other way around.
                part.reverse();
            }
        }
        parts
    }
}

/// Up to 8 corners around a shape, anticlockwise.
fn around(shape: Shape) -> Vec<Vec2> {
    let (half, round) = match shape {
        Shape::Box(h) => return vec![-h, Vec2::new(h.x, -h.y), h, Vec2::new(-h.x, h.y)],
        Shape::Round(r) => (Vec2::splat(r), r),
        Shape::Capsule(h) => (h, h.min_element()),
    };
    (0..8).map(|i| {
        let way = Vec2::from_angle((i as f32 + 0.5) * std::f32::consts::FRAC_PI_4);
        way * round + way.signum() * (half - round)
    }).collect()
}

impl Table {
    /// How the berry in this row is changed. None if it is like its kind.
    pub fn stretch(&self, row: usize) -> Option<Stretch> {
        let Some(Stretches { first, .. }) = self.stretches else {
            return self.tried.iter().find(|t| t.0 == row).map(|t| t.1);
        };
        let values = std::array::from_fn(|i| self.columns[first + i][row]);
        (values != [1.0, 1.0, 1.0, 0.0]).then(|| Stretch::new(values))
    }

    pub(crate) fn any_stretch(&self) -> bool {
        self.stretches.is_some_and(|s| (0..4).any(|i| self.columns[s.first + i].iter().any(|v| *v != if i < 3 { 1.0 } else { 0.0 })))
    }

    /// Is everything as it was when this was kept?
    pub(crate) fn same_stretch(&self, old: &[Vec<f32>; 4]) -> bool {
        self.stretches.is_none_or(|s| (0..4).all(|i| all_same(&old[i], &self.columns[s.first + i])))
    }

    pub(crate) fn keep_stretch(&self, to: &mut [Vec<f32>; 4]) {
        for (i, to) in to.iter_mut().enumerate().filter(|_| self.stretches.is_some()) {
            to.clone_from(&self.columns[self.stretches.unwrap().first + i]);
        }
    }

    /// Gives every look the right size. Only those that changed are sent again.
    pub fn show_stretches(&mut self) {
        if self.stretches.is_none() {
            return;
        }
        for row in 0..self.len() {
            let s = self.stretch(row).unwrap_or(Stretch::NONE);
            let (size, look) = (self.kind.look.size * s.scale, self.looks[row]);
            if look.size != size || look.shear != s.shear {
                (self.looks[row].size, self.looks[row].shear) = (size, s.shear);
                self.looks_changed = true;
            }
        }
    }

    /// Changes everything that was drawn in these rows, around a place that is turned.
    pub fn stretch_rows(&mut self, rows: std::ops::Range<usize>, place: Vec2, angle: f32, s: Stretch) {
        let turn = Vec2::from_angle(angle.to_radians());
        for row in rows {
            let away = Vec2::new(turn.x, -turn.y).rotate(Vec2::new(self.columns[0][row], self.columns[1][row]) - place);
            let at = place + turn.rotate(s.put(away));
            (self.columns[0][row], self.columns[1][row]) = (at.x, at.y);
            self.looks[row].size *= s.scale;
            self.looks[row].shear = s.shear;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stretch_makes_shapes_bigger_but_not_what_is_only_for_feeling() {
        let s = Stretch::new([2.0, 1.0, -1.5, 0.0]);
        assert_eq!(s.scale, Vec2::new(2.0, -3.0));
        assert_eq!(s.shape(Shape::Box(Vec2::new(10.5, 5.5)), 0.5), Shape::Box(Vec2::new(20.5, 15.5)));
        assert_eq!(s.shape(Shape::Round(4.0), 0.0), Shape::Capsule(Vec2::new(8.0, 12.0)));
        assert_eq!(Stretch::new([3.0, 1.0, 1.0, 0.0]).shape(Shape::Round(4.0), 0.0), Shape::Round(12.0));
        assert_eq!(Stretch::new([f32::NAN, 1.0, 1.0, f32::NAN]), Stretch::NONE);
        assert!(Stretch::new([0.0, 1.0, 1.0, 90.0]).put(Vec2::ONE).is_finite());
        // 45 degrees push the top as far to the side as it is high.
        let p = Stretch::new([1.0, 1.0, 1.0, 45.0]).put(Vec2::new(1.0, 10.0));
        assert!((p - Vec2::new(11.0, 10.0)).length() < 1e-4);
        // Corners always go around the same way.
        let ground = |c: &[Vec2]| (0..c.len()).map(|i| c[i].perp_dot(c[(i + 1) % c.len()])).sum::<f32>();
        for shape in [Shape::Box(Vec2::new(3.0, 2.0)), Shape::Round(2.0), Shape::Capsule(Vec2::new(5.0, 2.0))] {
            assert!(ground(&s.corners(shape, &[])[0]) > 0.0 && ground(&around(shape)) > 0.0);
        }
    }
}
