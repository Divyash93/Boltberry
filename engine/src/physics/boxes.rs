//! Boxes that can tip over and lie on each other. This is what `turning.rs` does for all shapes,
//! but always for four pairs at once, without asking anything in between. No thing is twice among
//! the four, so it does not matter which pair would come first.
//!
//! Pairs that are so fast that they could be through each other do not come here.
//!
//! Everything that calculates is `inline(always)`, because the compiler may use newer processors
//! only for what ends up inside of `work_new`.

use super::turning::Turn;
use super::{Quick, RECOVER};
use glam::{BVec4A, Mat4, Vec2, Vec4};

/// So many pairs at once.
const LANES: usize = 4;
/// So many groups wait for more pairs at the same time.
const OPEN: usize = 6;
const NOBODY: u32 = u32::MAX;

/// Four places or ways.
#[derive(Clone, Copy, Debug)]
struct Ways {
    x: Vec4,
    y: Vec4,
}

const ZERO: Vec4 = Vec4::ZERO;
const ZERO_WAY: Ways = Ways { x: ZERO, y: ZERO };

impl Ways {
    #[inline(always)]
    fn new(x: Vec4, y: Vec4) -> Self {
        Self { x, y }
    }

    #[inline(always)]
    fn set(&mut self, lane: usize, v: Vec2) {
        (self.x[lane], self.y[lane]) = (v.x, v.y);
    }

    #[inline(always)]
    fn get(self, lane: usize) -> Vec2 {
        Vec2::new(self.x[lane], self.y[lane])
    }

    #[inline(always)]
    fn dot(self, o: Self) -> Vec4 {
        self.x * o.x + self.y * o.y
    }

    #[inline(always)]
    fn perp(self) -> Self {
        Self::new(-self.y, self.x)
    }

    #[inline(always)]
    fn perp_dot(self, o: Self) -> Vec4 {
        self.x * o.y - self.y * o.x
    }

    /// `v`, turned the other way.
    #[inline(always)]
    fn back(self, v: Self) -> Self {
        Self::new(self.x * v.x + self.y * v.y, self.x * v.y - self.y * v.x)
    }

    /// `v`, turned by this cosine and sine.
    #[inline(always)]
    fn rotate(self, v: Self) -> Self {
        Self::new(self.x * v.x - self.y * v.y, self.y * v.x + self.x * v.y)
    }

    #[inline(always)]
    fn lerp(self, o: Self, part: Vec4) -> Self {
        self + (o - self) * part
    }
}

impl std::ops::Add for Ways {
    type Output = Self;
    #[inline(always)]
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y)
    }
}

impl std::ops::Sub for Ways {
    type Output = Self;
    #[inline(always)]
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y)
    }
}

impl std::ops::Mul<Vec4> for Ways {
    type Output = Self;
    #[inline(always)]
    fn mul(self, by: Vec4) -> Self {
        Self::new(self.x * by, self.y * by)
    }
}

/// Where the things are that belong to the pairs.
pub(super) trait Things {
    fn thing(&mut self, place: u32) -> (&mut Quick, &mut Turn);
}

/// Four things at once.
struct Them {
    at: Ways,
    before: Ways,
    speed: Ways,
    light: Vec4,
    falls: Vec4,
    now: Ways,
    old: Ways,
    far: Vec4,
    old_far: Vec4,
    spin: Vec4,
    /// How easily they are turned.
    round: Vec4,
}

impl Them {
    #[inline(always)]
    fn load(places: &[u32; LANES], all: &mut (impl Things + ?Sized)) -> Self {
        let mut one = |lane: usize| {
            if places[lane] == NOBODY {
                return (ZERO, ZERO, ZERO, ZERO);
            }
            let (q, t) = all.thing(places[lane]);
            (
                Vec4::new(q.at.x, q.at.y, q.before.x, q.before.y),
                Vec4::new(q.speed.x, q.speed.y, q.light, q.falls),
                Vec4::new(t.now.x, t.now.y, t.old.x, t.old.y),
                Vec4::new(t.far, t.old_far, t.spin, t.light),
            )
        };
        let (k, l, m, n) = (one(0), one(1), one(2), one(3));
        let a = Mat4::from_cols(k.0, l.0, m.0, n.0).transpose();
        let b = Mat4::from_cols(k.1, l.1, m.1, n.1).transpose();
        let c = Mat4::from_cols(k.2, l.2, m.2, n.2).transpose();
        let d = Mat4::from_cols(k.3, l.3, m.3, n.3).transpose();
        Self {
            at: Ways::new(a.x_axis, a.y_axis),
            before: Ways::new(a.z_axis, a.w_axis),
            speed: Ways::new(b.x_axis, b.y_axis),
            light: b.z_axis,
            falls: b.w_axis,
            now: Ways::new(c.x_axis, c.y_axis),
            old: Ways::new(c.z_axis, c.w_axis),
            far: d.x_axis,
            old_far: d.y_axis,
            spin: d.z_axis,
            round: d.w_axis,
        }
    }

    /// Writes down where they are now and how they are turned. Always four numbers at once, also
    /// those that did not change: the next group often reads them right away, four at once, and
    /// would have to wait if they came in two pieces.
    #[inline(always)]
    fn keep_places(&self, places: &[u32; LANES], all: &mut (impl Things + ?Sized)) {
        let m = Mat4::from_cols(self.at.x, self.at.y, self.before.x, self.before.y).transpose();
        let n = Mat4::from_cols(self.now.x, self.now.y, self.old.x, self.old.y).transpose();
        let o = Mat4::from_cols(self.far, self.old_far, self.spin, self.round).transpose();
        let mut one = |lane: usize, v: Vec4, w: Vec4, r: Vec4| {
            if places[lane] != NOBODY {
                let (q, t) = all.thing(places[lane]);
                (q.at.x, q.at.y, q.before.x, q.before.y) = v.into();
                (t.now.x, t.now.y, t.old.x, t.old.y) = w.into();
                (t.far, t.old_far, t.spin, t.light) = r.into();
            }
        };
        one(0, m.x_axis, n.x_axis, o.x_axis);
        one(1, m.y_axis, n.y_axis, o.y_axis);
        one(2, m.z_axis, n.z_axis, o.z_axis);
        one(3, m.w_axis, n.w_axis, o.w_axis);
    }

    #[inline(always)]
    fn keep_speeds(&self, places: &[u32; LANES], all: &mut (impl Things + ?Sized)) {
        let m = Mat4::from_cols(self.speed.x, self.speed.y, self.light, self.falls).transpose();
        let o = Mat4::from_cols(self.far, self.old_far, self.spin, self.round).transpose();
        let mut one = |lane: usize, v: Vec4, r: Vec4| {
            if places[lane] != NOBODY {
                let (q, t) = all.thing(places[lane]);
                (q.speed.x, q.speed.y, q.light, q.falls) = v.into();
                (t.far, t.old_far, t.spin, t.light) = r.into();
            }
        };
        one(0, m.x_axis, o.x_axis);
        one(1, m.y_axis, o.y_axis);
        one(2, m.z_axis, o.z_axis);
        one(3, m.w_axis, o.w_axis);
    }

    #[inline(always)]
    fn turn(&mut self, angle: Vec4) {
        self.far += angle;
        let now = self.now + self.now.perp() * angle;
        // Its length is nearly 1. This brings it back to 1 without a square root.
        let now = now * (1.5 - now.dot(now) * 0.5);
        self.now = now * (1.5 - now.dot(now) * 0.5);
    }
}

/// Four pairs of boxes that are near each other in this frame.
pub(super) struct Group {
    a: [u32; LANES],
    b: [u32; LANES],
    /// Half their sizes, and how far their corners are from the middle.
    half: [Ways; 2],
    reach: [Vec4; 2],
    /// Not 0 once it is known where they touch. Before, `gap` is how far they were apart at least,
    /// when they were placed like `seen` says.
    ready: Vec4,
    gap: Vec4,
    seen: (Ways, Vec4, Vec4),
    /// How they were turned to each other when it was looked at.
    turned: Vec4,
    /// Not 0 if that was in this small step, after both had moved.
    new: Vec4,
    /// From `b` to `a`.
    normal: Ways,
    /// Two spots, each seen from both boxes, and the gap there. If there is only one, the other gap
    /// is so big that it never counts.
    spots: [(Ways, Ways, Vec4); 2],
    friction: Vec4,
    bounce: Vec4,
    /// How far they slid since they hold on, and not 0 if they do.
    slid: Vec4,
    holds: Vec4,
    /// From the last small step. `part` tells where between the spots they were pushed.
    push: Vec4,
    came: Vec4,
    part: Vec4,
    /// Not 0 if they touched at any time in this frame.
    touched: Vec4,
    names: [u64; LANES],
}

/// The gap where there is nothing.
const NEVER: f32 = 1e9;
/// Spots that are farther apart are left out.
const FAR: f32 = 2.0;
/// So near to each other is as good as touching.
pub(super) const ABOUT: f32 = 0.1;

#[inline(always)]
fn pick(yes: BVec4A, a: Ways, b: Ways) -> Ways {
    Ways::new(Vec4::select(yes, a.x, b.x), Vec4::select(yes, a.y, b.y))
}

#[inline(always)]
fn sign(of: Vec4) -> Vec4 {
    Vec4::ONE.copysign(of)
}

impl Group {
    #[inline(always)]
    fn new() -> Self {
        Self {
            a: [NOBODY; LANES],
            b: [NOBODY; LANES],
            half: [ZERO_WAY; 2],
            reach: [ZERO; 2],
            ready: ZERO,
            gap: Vec4::splat(NEVER),
            // Where nobody is, nothing ever moves, so nobody looks there.
            seen: (ZERO_WAY, ZERO, ZERO),
            turned: ZERO,
            new: ZERO,
            normal: ZERO_WAY,
            spots: [(ZERO_WAY, ZERO_WAY, Vec4::splat(NEVER)); 2],
            friction: ZERO,
            bounce: ZERO,
            slid: ZERO,
            holds: ZERO,
            push: ZERO,
            came: ZERO,
            part: ZERO,
            touched: ZERO,
            names: [0; LANES],
        }
    }

    /// Finds out where they touch, like `Boxes::meet` in `form.rs`. False if none of them can.
    #[inline(always)]
    fn look(&mut self, a: &Them, b: &Them, new: bool) -> bool {
        let far = a.at - b.at;
        // It lies on another side by now.
        let other_side = self.ready.cmpgt(ZERO) & (a.far - b.far - self.turned).abs().cmpgt(Vec4::splat(0.2));
        // They were apart, and did not move enough since then to touch.
        let way = far - self.seen.0;
        let moved = way.x.abs() + way.y.abs() + (a.far - self.seen.1).abs() * self.reach[0] + (b.far - self.seen.2).abs() * self.reach[1];
        let need = other_side | (self.ready.cmpeq(ZERO) & moved.cmpge(self.gap));
        if !need.any() {
            return self.ready != ZERO;
        }
        let [half_a, half_b] = self.half;
        // Where the other one is, seen from each, and how far it is out of the sides.
        let (from_a, from_b) = (a.now.back(ZERO_WAY - far), b.now.back(far));
        let (c, s) = (a.now.dot(b.now).abs(), a.now.perp_dot(b.now).abs());
        let out = |from: Ways, mine: Ways, h: Ways| Ways::new(from.x.abs() - mine.x - (h.x * c + h.y * s), from.y.abs() - mine.y - (h.y * c + h.x * s));
        let (out_a, out_b) = (out(from_a, half_a, half_b), out(from_b, half_b, half_a));
        let (far_a, far_b) = (out_a.x.max(out_a.y), out_b.x.max(out_b.y));
        // A little better is not enough to change sides, or it would go to and fro.
        let mine = far_b.cmple(far_a + 0.01);
        let apart = Vec4::select(mine, far_a, far_b);

        // All of this is seen from the one whose side it is. `n` is the way out of that side.
        let (out, there) = (pick(mine, out_a, out_b), pick(mine, from_a, from_b));
        let (half, h) = (pick(mine, half_a, half_b), pick(mine, half_b, half_a));
        let (at, turn, two) = (pick(mine, a.at, b.at), pick(mine, a.now, b.now), pick(mine, b.now, a.now));
        let up = out.y.cmpge(out.x);
        let n = Ways::new(Vec4::select(up, ZERO, sign(there.x)), Vec4::select(up, sign(there.y), ZERO));
        let (deep, wide) = (Vec4::select(up, half.y, half.x), Vec4::select(up, half.x, half.y));
        // The side of the other one that looks at it.
        let x = turn.back(two);
        let y = x.perp();
        let (up_x, up_y) = (x.dot(n), y.dot(n));
        let which = up_x.abs().cmpgt(up_y.abs());
        let middle = there - pick(which, x * (h.x * sign(up_x)), y * (h.y * sign(up_y)));
        let along = pick(which, y * h.y, x * h.x);
        let t = n.perp();
        let (place, long) = (middle.dot(t), along.dot(t));
        let along = along * sign(long);
        let long = long.abs().max(Vec4::splat(5e-7));
        let ends = [(-wide).max(place - long), wide.min(place + long)];
        let spot = |end: Vec4| {
            let p = middle + along * ((end - place) / long).clamp(Vec4::NEG_ONE, Vec4::ONE);
            let gap = p.dot(n) - deep;
            (at + turn.rotate(p - n * (gap * 0.5)), Vec4::select(gap.cmple(Vec4::splat(FAR)), gap, Vec4::splat(NEVER)))
        };
        let spots = [spot(ends[0]), spot(ends[1])];
        let touch = need & apart.cmple(ZERO);
        let normal = turn.rotate(n);
        let normal = pick(mine, ZERO_WAY - normal, normal);
        self.gap = Vec4::select(need, apart, self.gap);
        self.seen = (pick(need, far, self.seen.0), Vec4::select(need, a.far, self.seen.1), Vec4::select(need, b.far, self.seen.2));
        self.turned = Vec4::select(need, a.far - b.far, self.turned);
        self.ready = Vec4::select(need, Vec4::select(touch, Vec4::ONE, ZERO), self.ready);
        self.new = Vec4::select(touch, if new { Vec4::ONE } else { ZERO }, self.new);
        self.normal = pick(touch, normal, self.normal);
        for (old, (p, gap)) in self.spots.iter_mut().zip(spots) {
            let new = (a.now.back(p - a.at), b.now.back(p - b.at));
            *old = (pick(touch, new.0, old.0), pick(touch, new.1, old.1), Vec4::select(touch, gap, old.2));
        }
        self.ready != ZERO
    }

    /// Where the spots are now, seen from the middle of each box, and how deep they are inside.
    #[inline(always)]
    fn deep(&self, a: &Them, b: &Them) -> ([(Ways, Ways); 2], [Vec4; 2]) {
        let arm = |k: usize| (a.now.rotate(self.spots[k].0), b.now.rotate(self.spots[k].1));
        let arms = [arm(0), arm(1)];
        let ready = self.ready.cmpgt(ZERO);
        let deep = |k: usize| {
            let deep = -((a.at + arms[k].0 - b.at - arms[k].1).dot(self.normal) + self.spots[k].2);
            Vec4::select(ready, deep, Vec4::splat(-NEVER))
        };
        (arms, [deep(0), deep(1)])
    }

    /// Whatever the game itself moved into something is put outside, without making it faster.
    #[inline(always)]
    fn put_outside(&mut self, all: &mut (impl Things + ?Sized)) {
        let (mut a, mut b) = (Them::load(&self.a, all), Them::load(&self.b, all));
        if !self.look(&a, &b, false) {
            return;
        }
        let [d0, d1] = self.deep(&a, &b).1;
        let deep = d0.max(d1);
        let yes = deep.cmpgt(Vec4::splat(0.05));
        if !yes.any() {
            return;
        }
        let part = Vec4::select(yes, deep * 0.5 / (a.light + b.light), Vec4::ZERO);
        a.at = a.at + self.normal * (part * a.light);
        b.at = b.at - self.normal * (part * b.light);
        a.keep_places(&self.a, all);
        b.keep_places(&self.b, all);
    }

    /// Pushes them apart if they overlap, and holds them where they rub on each other.
    #[inline(always)]
    fn push(&mut self, all: &mut (impl Things + ?Sized), h: f32) {
        self.push = ZERO;
        let (mut a, mut b) = (Them::load(&self.a, all), Them::load(&self.b, all));
        if !self.look(&a, &b, true) {
            return;
        }
        let (arms, deeps) = self.deep(&a, &b);
        // Those that are not ready keep what they know from the last frame.
        let ready = self.ready.cmpgt(ZERO);
        if !deeps[0].max(deeps[1]).cmpgt(ZERO).any() {
            self.holds = Vec4::select(ready, ZERO, self.holds);
            self.slid = Vec4::select(ready, ZERO, self.slid);
            return;
        }
        let n = self.normal;
        let light = a.light + b.light;
        let turn = |k: usize| (arms[k].0.perp_dot(n), arms[k].1.perp_dot(n));
        let turn = [turn(0), turn(1)];
        let along = (a.speed - b.speed).dot(n);
        let came = |k: usize| along + a.spin * turn[k].0 - b.spin * turn[k].1;
        let came = [came(0), came(1)];
        // Things that already move apart need less, or they would become faster and faster.
        let deep = |k: usize| deeps[k].min(((Vec4::splat(RECOVER) - came[k]) * h).max(ZERO));
        let deep = [deep(0), deep(1)];
        let both = |k: usize, l: usize| light + a.round * turn[k].0 * turn[l].0 + b.round * turn[k].1 * turn[l].1;
        let [k0, k1, mix] = [both(0, 0), both(1, 1), both(0, 1)];
        // Both spots at once, so it does not tip to the side that comes first.
        let under = k0 * k1 - mix * mix;
        let two = [(k1 * deep[0] - mix * deep[1]) / under, (k0 * deep[1] - mix * deep[0]) / under];
        let fine = under.cmpgt(k0 * k1 * 1e-3) & two[0].cmpgt(ZERO) & two[1].cmpgt(ZERO);
        // Or only the one that is enough for both.
        let (first, second) = (deep[0].max(ZERO) / k0, deep[1].max(ZERO) / k1);
        let only = (mix * first).cmpge(deep[1]) | (second.cmpeq(ZERO) & first.cmpgt(ZERO));
        let p0 = Vec4::select(fine, two[0], Vec4::select(only, first, ZERO));
        let p1 = Vec4::select(fine, two[1], Vec4::select(only, ZERO, second));
        let sum = p0 + p1;
        let yes = sum.cmpgt(ZERO);
        let (p0, p1, sum) = (Vec4::select(yes, p0, ZERO), Vec4::select(yes, p1, ZERO), Vec4::select(yes, sum, ZERO));
        a.at = a.at + n * (sum * a.light);
        b.at = b.at - n * (sum * b.light);
        a.turn(a.round * (turn[0].0 * p0 + turn[1].0 * p1));
        b.turn(-b.round * (turn[0].1 * p0 + turn[1].1 * p1));
        let part = Vec4::select(yes, p1 / sum, ZERO);
        (self.push, self.part) = (sum, part);
        self.came = came[0] + (came[1] - came[0]) * part;
        self.touched = Vec4::select(yes, Vec4::ONE, self.touched);

        // What rubs.
        let (sa, sb) = self.middle();
        let (ra, rb) = (a.now.rotate(sa), b.now.rotate(sb));
        let (was_a, was_b) = (a.old.rotate(sa), b.old.rotate(sb));
        let t = n.perp();
        let now = (a.at + ra - b.at - rb).dot(t);
        let before = (a.before + was_a - b.before - was_b).dot(t);
        let slip = now + self.slid - Vec4::select(self.holds.cmpgt(self.new), ZERO, before);
        let (turn_a, turn_b) = (ra.perp_dot(t), rb.perp_dot(t));
        let heavy = light + a.round * turn_a * turn_a + b.round * turn_b * turn_b;
        let most = self.friction * sum;
        let wanted = -slip / heavy;
        let hold = Vec4::select(yes, wanted.min(most).max(-most), ZERO);
        // If it could not be held, it begins anew from where it is now.
        let held = wanted.abs().cmple(most);
        let slid = Vec4::select(yes, Vec4::select(held, slip - now, -(now + hold * heavy)), ZERO);
        self.slid = Vec4::select(ready, slid, self.slid);
        self.holds = Vec4::select(ready, Vec4::select(yes, Vec4::ONE, ZERO), self.holds);
        self.new = Vec4::select(yes, ZERO, self.new);
        a.at = a.at + t * (hold * a.light);
        b.at = b.at - t * (hold * b.light);
        a.turn(a.round * turn_a * hold);
        b.turn(-b.round * turn_b * hold);
        a.keep_places(&self.a, all);
        b.keep_places(&self.b, all);
    }

    /// Where they were pushed, seen from both.
    #[inline(always)]
    fn middle(&self) -> (Ways, Ways) {
        let [one, two] = &self.spots;
        (one.0.lerp(two.0, self.part), one.1.lerp(two.1, self.part))
    }

    /// Bouncy ones jump back, once it is known how fast they are.
    #[inline(always)]
    fn jump_back(&self, all: &mut (impl Things + ?Sized), h: f32) {
        let yes = self.push.cmpgt(ZERO);
        if !yes.any() {
            return;
        }
        let (mut a, mut b) = (Them::load(&self.a, all), Them::load(&self.b, all));
        let n = self.normal;
        let fast = -(a.falls.abs().max(b.falls.abs()) * (2.0 * h) + 20.0);
        let bounces = self.bounce.cmpgt(ZERO) & self.came.cmplt(fast);
        let (sa, sb) = self.middle();
        let (turn_a, turn_b) = (a.now.rotate(sa).perp_dot(n), b.now.rotate(sb).perp_dot(n));
        let speed = (a.speed - b.speed).dot(n) + a.spin * turn_a - b.spin * turn_b;
        let heavy = a.light + b.light + a.round * turn_a * turn_a + b.round * turn_b * turn_b;
        // Being put outside must not make it fly away, or a pile would never lie still.
        let push = Vec4::select(bounces, (-self.came * self.bounce - speed).max(ZERO), self.came.max(ZERO).min(speed) - speed);
        let push = Vec4::select(yes, push / heavy, ZERO);
        a.speed = a.speed + n * (push * a.light);
        b.speed = b.speed - n * (push * b.light);
        a.spin += a.round * turn_a * push;
        b.spin -= b.round * turn_b * push;
        a.keep_speeds(&self.a, all);
        b.keep_speeds(&self.b, all);
    }

    /// Calls `f` for everything that stood on something in this frame.
    #[inline(always)]
    pub fn stands(&self, mut f: impl FnMut(u32)) {
        for lane in (0..LANES).filter(|l| self.touched[*l] > 0.0) {
            let up = self.normal.y[lane];
            if up.abs() > 0.5 {
                f(if up > 0.0 { self.a[lane] } else { self.b[lane] });
            }
        }
    }

    /// The names, and how far they slid since they last held on, for the next frame.
    #[inline(always)]
    pub fn remember(&self, quick: &[Quick], turns: &[Turn], mut f: impl FnMut((u64, f32))) {
        let (sa, sb) = self.middle();
        for lane in (0..LANES).filter(|l| self.push[*l] > 0.0) {
            let (a, b) = (self.a[lane] as usize, self.b[lane] as usize);
            let arms = turns[a].now.rotate(sa.get(lane)) - turns[b].now.rotate(sb.get(lane));
            let now = (quick[a].at - quick[b].at + arms).dot(self.normal.get(lane).perp());
            f((self.names[lane], self.slid[lane] + now));
        }
    }
}

/// What is done with every group in a small step.
#[derive(Clone, Copy)]
pub(super) enum Work {
    PutOutside,
    Push,
    JumpBack,
}

#[inline(always)]
fn work(groups: &mut [Group], all: &mut (impl Things + ?Sized), what: Work, h: f32) {
    for group in groups {
        match what {
            Work::PutOutside => group.put_outside(all),
            Work::Push => group.push(all, h),
            Work::JumpBack => group.jump_back(all, h),
        }
    }
}

/// Exactly the same, but the compiler may use what newer processors can do. The numbers that come
/// out are the same, because it never joins two steps of a calculation into one.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn work_new(groups: &mut [Group], all: &mut (impl Things + ?Sized), what: Work, h: f32) {
    work(groups, all, what, h);
}

/// Does this with all groups, one after the other.
pub(super) fn do_all(groups: &mut [Group], all: &mut (impl Things + ?Sized), what: Work, h: f32) {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        // Safe: this processor can do it.
        return unsafe { work_new(groups, all, what, h) };
    }
    work(groups, all, what, h);
}

/// Two boxes near each other, before they come into a group.
pub(super) struct Pair {
    pub a: usize,
    pub b: usize,
    /// Half their sizes.
    pub half: [Vec2; 2],
    /// True if they touch already. Those come together in groups, because the groups of all others
    /// often have nothing to do.
    pub touch: bool,
    pub friction: f32,
    pub bounce: f32,
    pub name: u64,
    pub slid: Option<f32>,
}

/// A group that waits for more pairs.
#[derive(Clone, Copy)]
struct Open {
    /// All that are in it: first the ones, then the others.
    who: [u32; LANES * 2],
    many: usize,
    place: usize,
}

/// All groups of four.
#[derive(Default)]
pub(super) struct Boxes {
    pub groups: Vec<Group>,
    /// Groups of pairs that touch, and of all others. A new one takes the place of the oldest.
    open: [Vec<Open>; 2],
    next: [usize; 2],
}

impl Boxes {
    pub fn clear(&mut self) {
        self.groups.clear();
        self.open.iter_mut().for_each(Vec::clear);
        self.next = [0; 2];
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    pub fn add(&mut self, pair: &Pair) {
        let (a, b) = (pair.a as u32, pair.b as u32);
        let (open, next) = (&mut self.open[pair.touch as usize], &mut self.next[pair.touch as usize]);
        let has = |o: &Open| o.who.iter().fold(false, |yes, w| yes | (*w == a) | (*w == b));
        let i = open.iter().position(|o| o.many < LANES && !has(o)).unwrap_or_else(|| {
            let new = Open { who: [NOBODY; LANES * 2], many: 0, place: self.groups.len() };
            self.groups.push(Group::new());
            if open.len() < OPEN {
                open.push(new);
                return open.len() - 1;
            }
            *next = (*next + 1) % OPEN;
            open[*next] = new;
            *next
        });
        let group = &mut open[i];
        let (n, lane) = (group.place, group.many);
        (group.who[lane], group.who[lane + LANES], group.many) = (a, b, lane + 1);
        let group = &mut self.groups[n];
        (group.a[lane], group.b[lane], group.names[lane]) = (a, b, pair.name);
        for (k, half) in pair.half.into_iter().enumerate() {
            group.half[k].set(lane, half);
            group.reach[k][lane] = half.length();
        }
        // They were never seen.
        group.gap[lane] = -NEVER;
        (group.friction[lane], group.bounce[lane]) = (pair.friction, pair.bounce);
        (group.slid[lane], group.holds[lane]) = (pair.slid.unwrap_or(0.0), pair.slid.is_some() as u8 as f32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct All(Vec<Quick>, Vec<Turn>);

    impl Things for All {
        fn thing(&mut self, place: u32) -> (&mut Quick, &mut Turn) {
            (&mut self.0[place as usize], &mut self.1[place as usize])
        }
    }

    /// A pile of boxes that lie in each other, moved on for a few small steps.
    fn pile(work: impl Fn(&mut [Group], &mut All, Work)) -> Vec<u32> {
        let mut random = 7u32;
        let mut next = || {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (random >> 8) as f32 / (1 << 24) as f32
        };
        let mut all = All(Vec::new(), Vec::new());
        for i in 0..100 {
            let at = Vec2::new((i % 10) as f32 * 9.0 + next() * 4.0, (i / 10) as f32 * 9.0 + next() * 4.0);
            let speed = Vec2::new(next() - 0.5, next() - 0.5) * 100.0;
            all.0.push(Quick { at, before: at, speed, light: 1.0, falls: -900.0 });
            let now = Vec2::from_angle(next() * 7.0);
            all.1.push(Turn { now, old: now, spin: next() * 4.0 - 2.0, light: 0.06, ..Turn::NONE });
        }
        let mut boxes = Boxes::default();
        for a in 0..100usize {
            for b in a + 1..100 {
                let far = all.0[a].at.distance(all.0[b].at);
                if far < 14.0 {
                    let half = [Vec2::new(5.0, 4.0), Vec2::new(4.0, 5.0)];
                    let slid = (b % 3 == 0).then_some(0.01);
                    boxes.add(&Pair { a, b, half, touch: far < 9.0, friction: 0.3, bounce: 0.2, name: 0, slid });
                }
            }
        }
        // No thing is twice in a group.
        for group in &boxes.groups {
            let mut who: Vec<u32> = group.a.iter().chain(&group.b).copied().filter(|w| *w != NOBODY).collect();
            let many = who.len();
            who.sort_unstable();
            who.dedup();
            assert_eq!(who.len(), many);
        }
        work(&mut boxes.groups, &mut all, Work::PutOutside);
        for _ in 0..8 {
            all.0.iter_mut().for_each(|q| q.move_on(1.0 / 240.0));
            all.1.iter_mut().for_each(|t| t.move_on(1.0 / 240.0));
            work(&mut boxes.groups, &mut all, Work::Push);
            all.0.iter_mut().for_each(|q| q.speed = (q.at - q.before) * 240.0);
            all.1.iter_mut().for_each(|t| t.new_spin(1.0 / 240.0));
            work(&mut boxes.groups, &mut all, Work::JumpBack);
        }
        let pushed = boxes.groups.iter().map(|g| (0..LANES).filter(|l| g.touched[*l] > 0.0).count()).sum::<usize>();
        assert!(pushed > 100, "only {pushed} touched");
        let quick = all.0.iter().flat_map(|q| [q.at.x, q.at.y, q.speed.x, q.speed.y]);
        quick.chain(all.1.iter().flat_map(|t| [t.now.x, t.now.y, t.far, t.spin])).map(f32::to_bits).collect()
    }

    /// Or a game could not go back in time on another computer, and tests would not mean much.
    #[test]
    fn old_and_new_processors_come_to_the_same() {
        let old = pile(|groups, all, what| work(groups, all, what, 1.0 / 240.0));
        let this = pile(|groups, all, what| do_all(groups, all, what, 1.0 / 240.0));
        assert!(old == this);
        assert!(old.iter().all(|n| f32::from_bits(*n).is_finite()));
    }
}
