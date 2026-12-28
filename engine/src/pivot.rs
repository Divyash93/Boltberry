//! Berries that turn and grow around another point than their middle, like a door around its hinge.
//!
//! Drawing, touching and physics only know the middle: the columns X and Y. A kind with a pivot has
//! four more columns: where the pivot is, seen from the middle of a berry that is not turned and not
//! bigger, and then where the pivot is in the world. Scripts call that last one the place.

use crate::berries::{ANGLE, Table, X, Y};
use glam::Vec2;
use std::ops::Range;

impl Table {
    /// The columns of the place that scripts know.
    pub fn place_columns(&self) -> [usize; 2] {
        self.pivot.map_or([X, Y], |first| [first + 2, first + 3])
    }

    /// The place that scripts know: the pivot if there is one, or else the middle.
    pub fn place(&self, row: usize) -> Vec2 {
        Vec2::from(self.place_columns().map(|c| self.columns[c][row]))
    }

    /// From the middle to the pivot, turned and stretched like the berry.
    fn to_pivot(&self, first: usize, row: usize) -> Vec2 {
        let pivot = Vec2::new(self.columns[first][row], self.columns[first + 1][row]);
        if pivot == Vec2::ZERO || !pivot.is_finite() {
            return Vec2::ZERO;
        }
        let pivot = self.stretch(row).map_or(pivot, |s| s.put(pivot));
        let angle = self.columns[ANGLE][row];
        if angle == 0.0 { pivot } else { Vec2::from_angle(angle.to_radians()).rotate(pivot) }
    }

    /// Puts the middles where the pivots say. Call it after a script moved, turned or stretched them.
    pub fn put_middles(&mut self, rows: Range<usize>) {
        let Some(first) = self.pivot else { return };
        let mut moved = false;
        for row in rows {
            let middle = self.place(row) - self.to_pivot(first, row);
            if middle != Vec2::new(self.columns[X][row], self.columns[Y][row]) {
                (self.columns[X][row], self.columns[Y][row]) = (middle.x, middle.y);
                moved = true;
            }
        }
        if moved {
            // Not even said if nothing moved, so what stands still is not sent to the graphics card again.
            [X, Y].into_iter().for_each(|c| self.mark_moved(c));
        }
    }

    /// The other way around, after something like physics moved the middles.
    pub fn put_pivots(&mut self) {
        let Some(first) = self.pivot else { return };
        for row in 0..self.len() {
            let (away, middle) = (self.to_pivot(first, row), Vec2::new(self.columns[X][row], self.columns[Y][row]));
            if self.place(row) - away != middle {
                let place = middle + away;
                (self.columns[first + 2][row], self.columns[first + 3][row]) = (place.x, place.y);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{ANGLE, Berries, Blend, Kind, KindId, Look, OWN, Stretches, TextureId, Vec2, X, Y};

    /// A door of 40 x 10 with its hinge on the left.
    fn door() -> (Berries, KindId) {
        let mut b = Berries::default();
        let id = b.add_kind(Kind {
            texture: TextureId(0),
            blend: Blend::Soft,
            layer: 0.0,
            look: Look::new(Vec2::new(40.0, 10.0)),
            reach: 0.0,
            half: None,
            fields: vec![1.0, 1.0, 1.0, 0.0, -20.0, 0.0, 100.0, 50.0],
            visible: true,
            fixed: false,
        });
        b.table_mut(id).stretches = Some(Stretches { first: OWN, more: 0.0 });
        b.table_mut(id).pivot = Some(OWN + 4);
        b.table_mut(id).add(0.0, 0.0);
        (b, id)
    }

    #[test]
    fn a_door_turns_and_grows_around_its_hinge() {
        let (mut b, id) = door();
        let t = b.table_mut(id);
        let middle = |t: &crate::Table| Vec2::new(t.column(X)[0], t.column(Y)[0]);
        t.put_middles(0..1);
        assert_eq!((middle(t), t.place(0)), (Vec2::new(120.0, 50.0), Vec2::new(100.0, 50.0)));
        t.column_mut(ANGLE)[0] = 90.0;
        t.put_middles(0..1);
        assert!(middle(t).distance(Vec2::new(100.0, 70.0)) < 1e-4);
        t.column_mut(OWN)[0] = 2.0;
        t.put_middles(0..1);
        assert!(middle(t).distance(Vec2::new(100.0, 90.0)) < 1e-4);
        // Something pushes it, and turns it around its middle.
        t.column_mut(Y)[0] = 0.0;
        t.column_mut(ANGLE)[0] = 180.0;
        t.put_pivots();
        assert!(t.place(0).distance(Vec2::new(140.0, 0.0)) < 1e-4, "{}", t.place(0));
    }

    #[test]
    fn nothing_drifts_away() {
        let (mut b, id) = door();
        let t = b.table_mut(id);
        for i in 0..10_000 {
            t.column_mut(ANGLE)[0] = i as f32 * 7.3;
            t.put_middles(0..1);
            t.put_pivots();
        }
        assert_eq!(t.place(0), Vec2::new(100.0, 50.0));
        // Who stands still is not sent to the graphics card again.
        t.moved = Default::default();
        t.put_middles(0..1);
        t.put_pivots();
        assert_eq!(t.moved, [false; OWN]);
    }
}
