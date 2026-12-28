//! Leaves out berries that are outside of the picture, before they are sent to the graphics card.
//!
//! That is only worth it for big tables that move: one that stands still was sent long ago, and drawing what nobody
//! sees costs the graphics card next to nothing. Sending does cost.

use crate::berries::{ANGLE, OWN, Table, X, Y, Z};
use crate::cores;
use crate::sprites::Look;
use glam::Vec2;

/// Smaller tables are sent as they are.
const WORTH_IT: usize = 30_000;
/// Rows that one core looks at in one go.
const PART: usize = 16384;

/// The visible berries of one table, side by side.
#[derive(Default)]
pub(crate) struct Near {
    pub places: [Vec<f32>; OWN],
    pub looks: Vec<Look>,
    parts: Vec<(usize, Vec<u32>)>,
}

/// How far the biggest berry reaches out from its middle, however it is turned.
fn reach(looks: &[Look]) -> f32 {
    looks.iter().map(|l| (l.size.x.abs() + l.size.y.abs() * (1.0 + l.shear.abs())) * 0.5).fold(0.0, f32::max)
}

/// Writes down which of these rows can be seen.
fn look(table: &Table, begin: usize, [low, high]: [Vec2; 2], rows: &mut Vec<u32>) {
    let end = table.len().min(begin + PART);
    let (x, y) = (&table.column(X)[begin..end], &table.column(Y)[begin..end]);
    rows.resize(PART, 0);
    let mut count = 0;
    for (i, (x, y)) in x.iter().zip(y).enumerate() {
        // Without `if`, so nothing has to be guessed. The place is always written, and used if it counts.
        rows[count] = (begin + i) as u32;
        count += ((*x >= low.x) & (*x <= high.x) & (*y >= low.y) & (*y <= high.y)) as usize;
    }
    rows.truncate(count);
}

impl Near {
    /// True if only a part of this table must be sent. Then it is in here. `far` is kept for each table.
    pub fn gather(&mut self, table: &Table, [low, high]: [Vec2; 2], far: &mut f32) -> bool {
        let count = table.len();
        if table.looks_changed {
            *far = f32::NAN;
        }
        if count < WORTH_IT || ![X, Y, ANGLE].iter().any(|c| table.moved[*c]) {
            return false;
        }
        if far.is_nan() {
            *far = reach(table.looks());
        }
        let shows = [low - *far, high + *far];
        // When most of them can be seen, sending all is faster than picking them out. A few of them tell enough.
        let (x, y) = (table.column(X), table.column(Y));
        let seen = |i: &usize| Vec2::new(x[*i], y[*i]).cmpge(shows[0]).all() && Vec2::new(x[*i], y[*i]).cmple(shows[1]).all();
        let step = count / 256;
        if (0..count).step_by(step).filter(seen).count() > count.div_ceil(step) / 2 {
            return false;
        }
        self.parts.resize_with(count.div_ceil(PART), Default::default);
        self.parts.iter_mut().enumerate().for_each(|(i, part)| part.0 = i * PART);
        cores::each(&mut self.parts, |_, (begin, rows)| look(table, *begin, shows, rows));
        let rows = || self.parts.iter().flat_map(|p| &p.1).map(|r| *r as usize);
        for (to, column) in self.places.iter_mut().zip([X, Y, Z, ANGLE]) {
            let from = table.column(column);
            to.clear();
            to.extend(rows().map(|r| from[r]));
        }
        self.looks.clear();
        self.looks.extend(rows().map(|r| table.looks()[r]));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Berries, Blend, Kind, TextureId};

    #[test]
    fn only_visible_ones_are_picked() {
        let mut berries = Berries::default();
        let look = Look::new(Vec2::splat(10.0));
        let kind = Kind { texture: TextureId(0), blend: Blend::Soft, layer: 0.0, look, reach: 0.0, fields: vec![], half: None, visible: true, fixed: false };
        let id = berries.add_kind(kind);
        let table = berries.table_mut(id);
        let count = 40_000;
        for i in 0..count {
            table.add(i as f32, 0.0);
        }
        let (mut near, mut far) = (Near::default(), 0.0);
        let shows = |low: f32, high: f32| [Vec2::new(low, -50.0), Vec2::new(high, 50.0)];
        assert!(near.gather(table, shows(20_000.0, 20_100.0), &mut far));
        // Nothing that reaches into the picture is missing, on both sides.
        let first = near.places[X][0];
        assert!((19_980.0..=19_995.0).contains(&first) && *near.places[X].last().unwrap() >= 20_105.0);
        assert!(near.places[X].windows(2).all(|w| w[1] == w[0] + 1.0), "in the same order as before");
        assert!(near.places.iter().all(|p| p.len() == near.looks.len()));
        assert!(near.gather(table, shows(-900.0, -800.0), &mut far) && near.looks.is_empty());
        assert!(!near.gather(table, shows(0.0, count as f32), &mut far), "all of them can be seen");

        // One gets big while nothing moves. Later it is known.
        table.looks_mut()[0].size = Vec2::splat(3000.0);
        table.moved = [false; OWN];
        assert!(!near.gather(table, shows(20_000.0, 20_100.0), &mut far), "sent once and then never again");
        table.looks_changed = false;
        table.mark_moved(X);
        assert!(near.gather(table, shows(-1400.0, -1300.0), &mut far) && near.places[X][0] == 0.0);
    }
}
