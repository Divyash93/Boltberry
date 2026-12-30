//! Copies of all berries, so that a game can go back to a moment it was in before.
//!
//! A list that is the same as in the copy before is not kept twice. Most of a game stands still, so
//! many copies need little memory.

use crate::berries::{Berries, Kind, OWN, Slot, Table};
use crate::physics::Kept;
use crate::sprites::Look;
use std::sync::Arc;

struct Page {
    kind: Kind,
    columns: Vec<Arc<[f32]>>,
    looks: Arc<[Look]>,
    slot_of_row: Arc<[u32]>,
    slots: Arc<[Slot]>,
    free: Arc<[u32]>,
    leaving: Vec<u32>,
    changes: u64,
    turned: u64,
    tilted: (u64, bool),
}

/// All berries as they were. Made by [`Berries::copy`].
pub struct Moment {
    pages: Vec<Page>,
    physics: Kept,
    sticks: crate::stick::Sticks,
}

fn bytes<T: bytemuck::NoUninit>(list: &[T]) -> &[u8] {
    bytemuck::cast_slice(list)
}

/// The list of the copy before if it is the same to the last bit, or a new one.
fn share<T: bytemuck::NoUninit>(old: Option<&Arc<[T]>>, now: &[T]) -> Arc<[T]> {
    match old {
        Some(old) if old.len() == now.len() && bytes(old) == bytes(now) => old.clone(),
        _ => now.into(),
    }
}

/// How many bytes a list needs that is not in the copy before.
fn weight<T>(now: &Arc<[T]>, old: Option<&Arc<[T]>>) -> usize {
    if old.is_some_and(|old| Arc::ptr_eq(old, now)) { 0 } else { size_of_val::<[T]>(now) }
}

impl Page {
    fn new(table: &Table, old: Option<&Page>) -> Self {
        let column = |(i, c): (usize, &Vec<f32>)| share(old.and_then(|o| o.columns.get(i)), c);
        Self {
            kind: table.kind.clone(),
            columns: table.columns.iter().enumerate().map(column).collect(),
            looks: share(old.map(|o| &o.looks), &table.looks),
            slot_of_row: share(old.map(|o| &o.slot_of_row), &table.slot_of_row),
            slots: match old {
                Some(old) if *old.slots == *table.slots => old.slots.clone(),
                _ => table.slots.as_slice().into(),
            },
            free: share(old.map(|o| &o.free), &table.free),
            leaving: table.leaving.clone(),
            changes: table.changes,
            turned: table.turned,
            tilted: table.tilted,
        }
    }

    fn put_into(&self, table: &mut Table) {
        fn fill<T: Clone>(to: &mut Vec<T>, from: &[T]) {
            to.clear();
            to.extend_from_slice(from);
        }
        table.kind = self.kind.clone();
        table.columns.iter_mut().zip(&self.columns).for_each(|(to, from)| fill(to, from));
        fill(&mut table.looks, &self.looks);
        fill(&mut table.slot_of_row, &self.slot_of_row);
        table.order += 1;
        fill(&mut table.slots, &self.slots);
        fill(&mut table.free, &self.free);
        fill(&mut table.leaving, &self.leaving);
        (table.changes, table.turned, table.tilted) = (self.changes, self.turned, self.tilted);
        (table.moved, table.looks_changed) = ([true; OWN], true);
        table.touched.fill(true);
    }

    fn weight(&self, old: Option<&Page>) -> usize {
        let columns = self.columns.iter().enumerate();
        columns.map(|(i, c)| weight(c, old.and_then(|o| o.columns.get(i)))).sum::<usize>()
            + weight(&self.looks, old.map(|o| &o.looks))
            + weight(&self.slot_of_row, old.map(|o| &o.slot_of_row))
            + weight(&self.slots, old.map(|o| &o.slots))
            + weight(&self.free, old.map(|o| &o.free))
            + size_of::<Self>()
    }
}

impl Moment {
    /// About how many bytes this needs. What it shares with the copy `old` is not counted.
    pub fn weight(&self, old: Option<&Moment>) -> usize {
        let pages = self.pages.iter().enumerate();
        pages.map(|(i, p)| p.weight(old.and_then(|o| o.pages.get(i)))).sum::<usize>() + self.physics.weight() + self.sticks.weight()
    }
}

impl Berries {
    /// Copies the berries of the first `kinds` kinds, and what physics remembers. `old` is the copy
    /// that was made before, if there is one.
    pub fn copy(&self, kinds: usize, old: Option<&Moment>) -> Moment {
        let page = |(i, table)| Page::new(table, old.and_then(|o| o.pages.get(i)));
        Moment { pages: self.tables[..kinds].iter().enumerate().map(page).collect(), physics: self.physics.keep(), sticks: self.sticks.clone() }
    }

    /// Everything is like it was in this copy. The kinds must be the same as then. Kinds that were
    /// not copied stay as they are.
    pub fn go_back(&mut self, moment: &Moment) {
        for (page, table) in moment.pages.iter().zip(&mut self.tables) {
            page.put_into(table);
        }
        self.physics.go_back(&moment.physics);
        self.sticks.clone_from(&moment.sticks);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Blend, Body, Moves, Shape, TextureId, Tie, Vec2, X, Y};

    fn kind(half: f32) -> Kind {
        Kind {
            texture: TextureId::default(),
            blend: Blend::Soft,
            layer: 0.0,
            look: Look::new(Vec2::splat(half * 2.0)),
            reach: 0.0,
            half: Some(Vec2::splat(half)),
            fields: vec![0.0; 4],
            visible: true,
            fixed: false,
        }
    }

    /// Everything that can be seen from outside, to the last bit.
    fn state(b: &Berries) -> Vec<u32> {
        b.tables.iter().flat_map(|t| t.columns.iter().flatten().map(|v| v.to_bits())).collect()
    }

    /// Boxes that fall on moving walls, tip over, are tied, come and go.
    #[test]
    fn a_game_that_goes_back_does_exactly_the_same_again() {
        let mut b = Berries::default();
        let (boxes, walls) = (b.add_kind(kind(8.0)), b.add_kind(kind(40.0)));
        let moves = Moves::Free { speed: [OWN, OWN + 1], ground: OWN + 2, weight: 1.0, falls: 1.0 };
        let mut falling = Body::new(boxes, Shape::Box(Vec2::splat(8.0)), moves);
        falling.turns = Some(OWN + 3);
        let bodies = [falling, Body::new(walls, Shape::Box(Vec2::splat(40.0)), Moves::Solid)];
        for i in 0..30 {
            b.add(boxes, (i * 37 % 200) as f32 - 100.0, 60.0 + i as f32 * 20.0);
        }
        for i in 0..5 {
            b.add(walls, i as f32 * 80.0 - 160.0, -40.0);
        }
        let ends = [0, 1].map(|row| b.name(boxes, row).unwrap());
        b.tie(ends[0], ends[1], Tie::Rope, Some(60.0), None);
        let frame = |b: &mut Berries, n: usize| {
            b.table_mut(walls).column_mut(Y)[2] = (n as f32 * 0.05).sin() * 30.0 - 40.0;
            if n % 40 == 7 {
                b.table_mut(boxes).remove(n / 40 + 3);
                b.add(boxes, 0.0, 200.0);
            }
            b.physics(&bodies, 900.0, 1.0 / 60.0);
            b.tidy();
        };
        let mut copies: Vec<Moment> = Vec::new();
        let mut states = Vec::new();
        for n in 0..240 {
            if n % 30 == 0 {
                copies.push(b.copy(2, copies.last()));
            }
            frame(&mut b, n);
            states.push(state(&b));
        }
        for start in [6, 0, 3, 7, 1] {
            b.go_back(&copies[start]);
            for (n, wanted) in states.iter().enumerate().skip(start * 30) {
                frame(&mut b, n);
                assert_eq!(&state(&b), wanted, "from {start}, frame {n}");
            }
        }
    }

    #[test]
    fn what_stands_still_is_kept_once() {
        let mut b = Berries::default();
        let (map, ball) = (b.add_kind(kind(8.0)), b.add_kind(kind(8.0)));
        for i in 0..10_000 {
            b.add(map, i as f32, 0.0);
        }
        let one = b.add(ball, 0.0, 0.0);
        let first = b.copy(2, None);
        b.table_mut(ball).column_mut(X)[0] = 5.0;
        let second = b.copy(2, Some(&first));
        assert!(first.weight(None) > 400_000);
        assert!(second.weight(Some(&first)) < 2_000);
        b.remove(one);
        b.tidy();
        assert_eq!(b.row(one), None);
        b.go_back(&second);
        assert_eq!(b.row(one), Some(0));
        assert_eq!(b.table(ball).column(X), [5.0]);
        // A kind that came later stays.
        let late = b.add_kind(kind(1.0));
        b.add(late, 1.0, 1.0);
        b.go_back(&first);
        assert_eq!((b.table(late).len(), b.table(ball).column(X)[0]), (1, 0.0));
    }
}
