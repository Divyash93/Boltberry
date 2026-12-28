//! Berries that stick to another one, their parent, and move, turn and grow with it.

use crate::berries::{ANGLE, Berries, Berry, KindId, Table, X, Y};
use crate::stretch::Stretch;
use glam::{Mat2, Vec2};
use std::collections::HashMap;

/// Where something is, how it is turned and how it is stretched: the values scale, scalex, scaley and shear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: Vec2,
    pub angle: f32,
    pub stretch: [f32; 4],
}

impl Default for Spot {
    fn default() -> Self {
        Self { at: Vec2::ZERO, angle: 0.0, stretch: [1.0, 1.0, 1.0, 0.0] }
    }
}

impl Spot {
    /// How much bigger it is, if nothing leans, is wider than high or stands in a mirror.
    fn plain(&self) -> Option<f32> {
        let [all, wide, high, shear] = self.stretch;
        (wide == high && shear == 0.0 && all * wide > 0.0).then_some(all * wide)
    }

    fn matrix(&self) -> Mat2 {
        let Stretch { scale, shear } = Stretch::new(self.stretch);
        Mat2::from_angle(self.angle.to_radians()) * Mat2::from_cols(Vec2::new(scale.x, 0.0), Vec2::new(shear * scale.y, scale.y))
    }

    /// The values that give this matrix. `like` says which way round its sides should be, and which
    /// angle is near.
    fn of(at: Vec2, m: Mat2, mirror: bool, near: f32, all: f32) -> Self {
        let sign = if mirror { -1.0 } else { 1.0 };
        let (way, wide) = (m.x_axis * sign, m.x_axis.length());
        let way = if wide > 1e-9 { way / wide } else { Vec2::from_angle(near.to_radians()) };
        let up = way.perp().dot(m.y_axis);
        let shear = if up.abs() > 1e-9 { (way.dot(m.y_axis) / up).atan().to_degrees() } else { 0.0 };
        // Nobody leans because of a rounding mistake.
        let shear = if shear.abs() < 1e-3 { 0.0 } else { shear };
        let angle = way.to_angle().to_degrees();
        let angle = near + (angle - near + 180.0).rem_euclid(360.0) - 180.0;
        let all = if all.is_finite() && all != 0.0 { all } else { 1.0 };
        Self { at, angle, stretch: [all, wide * sign / all, up / all, shear] }
    }

    fn mirrored(&self) -> bool {
        self.stretch[0] * self.stretch[1] < 0.0
    }

    /// Where it is in the world, if this is seen from a parent that is here.
    pub fn on(&self, parent: &Self) -> Self {
        let [all, wide, high, shear] = self.stretch;
        if let Some(by) = parent.plain() {
            let turn = Vec2::from_angle(parent.angle.to_radians());
            let at = parent.at + if parent.angle == 0.0 { self.at * by } else { turn.rotate(self.at * by) };
            return Self { at, angle: parent.angle + self.angle, stretch: [all * by, wide, high, shear] };
        }
        let m = parent.matrix();
        let mirror = parent.mirrored() != self.mirrored();
        let near = parent.angle + if m.determinant() < 0.0 { -self.angle } else { self.angle };
        Self::of(parent.at + m * self.at, m * self.matrix(), mirror, near, all)
    }

    /// The other way around: how the parent sees it. None if the parent is as flat as nothing.
    pub fn seen_from(&self, parent: &Self) -> Option<Self> {
        let away = self.at - parent.at;
        let [all, wide, high, shear] = self.stretch;
        if let Some(by) = parent.plain() {
            let turn = Vec2::from_angle(-parent.angle.to_radians());
            let at = if parent.angle == 0.0 { away } else { turn.rotate(away) } / by;
            return Some(Self { at, angle: self.angle - parent.angle, stretch: [all / by, wide, high, shear] });
        }
        let m = parent.matrix();
        let flat = m.determinant();
        if !flat.is_finite() || flat.abs() < 1e-9 {
            return None;
        }
        let back = m.inverse();
        let mirror = parent.mirrored() != self.mirrored();
        let near = if flat < 0.0 { parent.angle - self.angle } else { self.angle - parent.angle };
        Some(Self::of(back * away, back * self.matrix(), mirror, near, all))
    }

    fn is_finite(&self) -> bool {
        self.at.is_finite() && self.angle.is_finite() && self.stretch.iter().all(|s| s.is_finite())
    }
}

/// One berry that sticks to another one.
#[derive(Clone, Copy)]
pub(crate) struct Stick {
    child: Berry,
    parent: Berry,
    /// Where the parent sees it.
    local: Spot,
    /// What was written into its row last. If something else is there, it moved by itself.
    was: Spot,
    /// Where the parent was then.
    seat: Spot,
    /// Where it was before the last physics.
    before: Option<Vec2>,
}

/// All of them.
#[derive(Clone, Default)]
pub(crate) struct Sticks {
    /// Parents come before their children, once this is in order.
    all: Vec<Stick>,
    /// Some at the end are new.
    mixed: bool,
}

/// A value that a child knows about its parent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heir {
    pub child: KindId,
    /// The column of the child that it goes to.
    pub to: usize,
    pub parent: KindId,
    pub from: usize,
}

impl Table {
    fn spot(&self, row: usize) -> Spot {
        let stretch = self.stretches.map_or([1.0, 1.0, 1.0, 0.0], |s| std::array::from_fn(|i| self.column(s.first + i)[row]));
        Spot { at: self.place(row), angle: self.column(ANGLE)[row], stretch }
    }

    /// Writes only what is different, so that nobody looks at things again that stand still.
    fn put_spot(&mut self, row: usize, old: &Spot, new: &Spot) {
        let [x, y] = self.place_columns();
        for (column, old, new) in [(x, old.at.x, new.at.x), (y, old.at.y, new.at.y), (ANGLE, old.angle, new.angle)] {
            if old != new {
                self.column_mut(column)[row] = new;
            }
        }
        if let Some(s) = self.stretches.filter(|_| old.stretch != new.stretch) {
            (0..4).for_each(|i| self.column_mut(s.first + i)[row] = new.stretch[i]);
        }
        self.put_middles(row..row + 1);
    }
}

impl Berries {
    /// From now on the child moves with its parent. A berry has only one parent, so an older one
    /// does not count any more. With `local`, its values say where the parent sees it, and not where
    /// it is in the world.
    pub fn stick(&mut self, child: Berry, parent: Berry, local: bool) {
        let (Some(row), Some(on)) = (self.row(child), self.row(parent)) else { return };
        if child == parent {
            return;
        }
        let seat = self.table(parent.kind).spot(on);
        let table = self.table_mut(child.kind);
        let now = table.spot(row);
        let (local, mut was) = match local {
            true => (now, now.on(&seat)),
            false => (now.seen_from(&seat).unwrap_or(Spot { at: now.at - seat.at, ..now }), now),
        };
        if table.stretches.is_none() {
            was.stretch = now.stretch;
        }
        table.put_spot(row, &now, &was);
        self.sticks.all.push(Stick { child, parent, local, was, seat, before: None });
        self.sticks.mixed = true;
    }

    /// The berry goes its own way again.
    pub fn unstick(&mut self, child: Berry) {
        self.sticks.all.retain(|s| s.child != child);
    }

    /// Every child with its parent. Parents come first after [`Berries::follow`].
    pub fn sticks(&self) -> impl Iterator<Item = [Berry; 2]> {
        self.sticks.all.iter().map(|s| [s.child, s.parent])
    }

    /// Puts all children where their parents take them. What a child did by itself stays: it walks
    /// around on its parent. The answer are those whose parent is gone.
    pub fn follow(&mut self) -> Vec<Berry> {
        let mut gone = Vec::new();
        if self.sticks.all.is_empty() {
            return gone;
        }
        let mut sticks = std::mem::take(&mut self.sticks);
        if std::mem::take(&mut sticks.mixed) {
            sticks.sort();
        }
        // Children of the same parent mostly stand next to each other.
        let mut last: Option<(Berry, Option<Spot>)> = None;
        sticks.all.retain_mut(|s| {
            let Some(row) = self.row(s.child) else { return false };
            let seat = match last {
                Some((berry, seat)) if berry == s.parent => seat,
                _ => {
                    let seat = self.row(s.parent).map(|on| self.table(s.parent.kind).spot(on));
                    last = Some((s.parent, seat));
                    seat
                }
            };
            let Some(seat) = seat else {
                gone.push(s.child);
                return false;
            };
            let table = self.table_mut(s.child.kind);
            let now = table.spot(row);
            if now != s.was
                && now.is_finite()
                && let Some(local) = now.seen_from(&s.seat)
            {
                s.local = local;
            } else if seat == s.seat && now == s.was {
                return true;
            }
            if !seat.is_finite() {
                return true;
            }
            let mut new = s.local.on(&seat);
            if seat == s.seat && now.is_finite() {
                // Only the child moved, and it is already there.
                new = now;
            }
            if table.stretches.is_none() {
                new.stretch = now.stretch;
            }
            table.put_spot(row, &now, &new);
            (s.was, s.seat) = (new, seat);
            true
        });
        self.sticks = sticks;
        gone
    }

    /// Tells the children what they want to know about their parents.
    pub fn tell_heirs(&mut self, heirs: &[Heir]) {
        for i in 0..if heirs.is_empty() { 0 } else { self.sticks.all.len() } {
            let Stick { child, parent, .. } = self.sticks.all[i];
            for heir in heirs.iter().filter(|h| h.child == child.kind && h.parent == parent.kind) {
                if let (Some(row), Some(on)) = (self.row(child), self.row(parent)) {
                    let value = self.table(parent.kind).column(heir.from)[on];
                    self.table_mut(child.kind).column_mut(heir.to)[row] = value;
                }
            }
        }
    }

    /// Before physics: those that hang on a parent do not fall and push nobody. They only learn how
    /// fast they are taken along, so that they fly on when they are let go. `speed` says in which
    /// columns that is, for kinds that can fall.
    pub(crate) fn carry(&mut self, speed: impl Fn(KindId) -> Option<[usize; 2]>, dt: f32) -> Vec<(KindId, usize)> {
        let mut carried = Vec::new();
        for i in 0..self.sticks.all.len() {
            let child = self.sticks.all[i].child;
            let (Some([vx, vy]), Some(row)) = (speed(child.kind), self.row(child)) else { continue };
            carried.push((child.kind, row));
            let table = self.table_mut(child.kind);
            let at = Vec2::new(table.column(X)[row], table.column(Y)[row]);
            if let Some(before) = self.sticks.all[i].before.replace(at)
                && dt > 0.0
            {
                let table = self.table_mut(child.kind);
                let fast = (at - before) / dt;
                (table.column_mut(vx)[row], table.column_mut(vy)[row]) = (fast.x, fast.y);
            }
        }
        carried.sort_unstable();
        carried
    }

    /// Takes over the sticks of other berries that are in the same rows here.
    pub(crate) fn take_sticks(&mut self, old: &Berries, kind: impl Fn(KindId) -> Option<KindId>) {
        let new = |berry: Berry| self.name(kind(berry.kind)?, old.row(berry)?);
        let all: Vec<Stick> = old.sticks.all.iter().filter_map(|s| Some(Stick { child: new(s.child)?, parent: new(s.parent)?, ..*s })).collect();
        self.sticks = Sticks { all, mixed: true };
    }
}

impl Sticks {
    /// About how many bytes it needs.
    pub fn weight(&self) -> usize {
        size_of_val(&*self.all)
    }

    /// Parents first, and only the newest parent of each child. Nobody can hang on itself in a circle.
    fn sort(&mut self) {
        let mut parent_of: HashMap<Berry, (Berry, usize)> = HashMap::with_capacity(self.all.len());
        for (i, s) in self.all.iter().enumerate() {
            if parent_of.get(&s.child).is_some_and(|p| p.0 == s.parent) {
                // Two that touch say it again in every frame.
                continue;
            }
            let old = parent_of.insert(s.child, (s.parent, i));
            let mut up = s.parent;
            while let Some((next, _)) = parent_of.get(&up) {
                up = *next;
                if up == s.child {
                    break;
                }
            }
            if up == s.child {
                // This one would close a circle.
                match old {
                    Some(old) => parent_of.insert(s.child, old),
                    None => parent_of.remove(&s.child),
                };
            }
        }
        let deep = |s: &Stick| {
            let (mut n, mut up) = (0, s.parent);
            while let Some((next, _)) = parent_of.get(&up) {
                (n, up) = (n + 1, *next);
            }
            n
        };
        let mut sorted: Vec<(usize, Stick)> =
            self.all.iter().enumerate().filter(|(i, s)| parent_of.get(&s.child).is_some_and(|p| p.1 == *i)).map(|(_, s)| (deep(s), *s)).collect();
        sorted.sort_by_key(|s| s.0);
        self.all = sorted.into_iter().map(|s| s.1).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Blend, Kind, Look, Stretches, TextureId};

    fn near(a: Spot, b: Spot) {
        let [x, y] = [a, b].map(|s| (s.at, s.matrix()));
        assert!(x.0.distance(y.0) < 1e-3 && (x.1 - y.1).to_cols_array().iter().all(|n| n.abs() < 1e-4), "{a:?}\n{b:?}");
    }

    fn spot(x: f32, y: f32, angle: f32, stretch: [f32; 4]) -> Spot {
        Spot { at: Vec2::new(x, y), angle, stretch }
    }

    #[test]
    fn seen_from_a_parent_and_back_is_the_same() {
        let all = [
            spot(3.0, -4.0, 0.0, [1.0, 1.0, 1.0, 0.0]),
            spot(10.0, 5.0, 30.0, [2.0, 1.0, 1.0, 0.0]),
            spot(-7.0, 2.0, 100.0, [1.0, 2.0, 0.5, 0.0]),
            spot(1.0, 1.0, -45.0, [1.0, -1.0, 1.0, 0.0]),
            spot(0.0, 9.0, 250.0, [1.5, 1.0, -2.0, 35.0]),
        ];
        for parent in all {
            for child in all {
                let world = child.on(&parent);
                let m = parent.matrix() * child.matrix();
                assert!((world.matrix() - m).to_cols_array().iter().all(|n| n.abs() < 1e-4), "{parent:?} {child:?}");
                near(world.seen_from(&parent).unwrap(), child);
            }
        }
        // Easy numbers stay easy.
        let child = spot(10.0, 0.0, 15.0, [1.0, 1.0, 3.0, 20.0]).on(&spot(1.0, 2.0, 90.0, [2.0, 1.0, 1.0, 0.0]));
        assert!(child.at.distance(Vec2::new(1.0, 22.0)) < 1e-4);
        assert_eq!((child.angle, child.stretch), (105.0, [2.0, 1.0, 3.0, 20.0]));
        // Who turns around takes everything along to the other side.
        let child = spot(10.0, 3.0, 20.0, [1.0, 1.0, 1.0, 0.0]).on(&spot(0.0, 0.0, 0.0, [1.0, -1.0, 1.0, 0.0]));
        assert!(child.at.distance(Vec2::new(-10.0, 3.0)) < 1e-4 && (child.angle + 20.0).abs() < 1e-3 && (child.stretch[1] + 1.0).abs() < 1e-5);
        assert_eq!(all[0].seen_from(&spot(0.0, 0.0, 0.0, [1.0, 0.0, 1.0, 0.0])), None);
    }

    fn kind(berries: &mut Berries, stretch: bool) -> KindId {
        let id = berries.add_kind(Kind {
            texture: TextureId(0),
            blend: Blend::Soft,
            layer: 0.0,
            look: Look::new(Vec2::ONE),
            reach: 1.0,
            half: None,
            fields: vec![1.0, 1.0, 1.0, 0.0],
            visible: true,
            fixed: false,
        });
        berries.table_mut(id).stretches = stretch.then_some(Stretches { first: 4, more: 0.0 });
        id
    }

    #[test]
    fn children_follow_and_walk_around_by_themselves() {
        let mut b = Berries::default();
        let (big, small) = (kind(&mut b, true), kind(&mut b, true));
        let (ship, gun, light) = (b.add(big, 100.0, 0.0), b.add(small, 110.0, 0.0), b.add(small, 5.0, 0.0));
        // The last one comes first, and is seen from the gun.
        b.stick(light, gun, true);
        b.stick(gun, ship, false);
        let place = |b: &Berries, berry: Berry| b.table(berry.kind()).spot(b.row(berry).unwrap());
        assert!(b.follow().is_empty());
        assert_eq!(place(&b, light).at, Vec2::new(115.0, 0.0));
        let row = b.row(ship).unwrap();
        b.table_mut(big).column_mut(ANGLE)[row] = 90.0;
        b.table_mut(big).column_mut(4)[row] = 2.0;
        b.follow();
        assert!(place(&b, gun).at.distance(Vec2::new(100.0, 20.0)) < 1e-3 && place(&b, light).at.distance(Vec2::new(100.0, 30.0)) < 1e-3);
        assert_eq!((place(&b, light).angle, place(&b, light).stretch), (90.0, [2.0, 1.0, 1.0, 0.0]));
        // The gun goes up by itself while the ship moves.
        let row = b.row(gun).unwrap();
        b.table_mut(small).column_mut(Y)[row] += 10.0;
        let row = b.row(ship).unwrap();
        b.table_mut(big).column_mut(X)[row] = 0.0;
        b.follow();
        assert!(place(&b, gun).at.distance(Vec2::new(0.0, 30.0)) < 1e-3 && place(&b, light).at.distance(Vec2::new(0.0, 40.0)) < 1e-3);
        // Nothing drifts away, however long it turns.
        for i in 0..5000 {
            let row = b.row(ship).unwrap();
            b.table_mut(big).column_mut(ANGLE)[row] = 90.0 + 7.2 * (i + 1) as f32;
            b.follow();
        }
        assert!(place(&b, light).at.distance(Vec2::new(0.0, 40.0)) < 0.05, "{:?}", place(&b, light));
        // A circle can not be made, and who has no parent any more is told.
        b.stick(ship, light, false);
        b.follow();
        assert_eq!(b.sticks().collect::<Vec<_>>(), [[gun, ship], [light, gun]]);
        b.remove(ship);
        assert_eq!(b.follow(), [gun]);
        b.unstick(light);
        assert_eq!(b.sticks().count(), 0);
    }
}
