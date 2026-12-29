//! Berries that are tied to each other: ropes, rods, springs and hinges.

use super::turning::Turn;
use super::{Body, Moves, Quick, Thing, two};
use crate::berries::{ANGLE, Berries, Berry, X, Y};
use crate::form::{turn_back, turn_of};
use glam::Vec2;

/// How two berries are tied to each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tie {
    /// Never farther apart than this.
    Rope,
    /// Always this far apart.
    Rod,
    /// Pulls them softly to this distance. A bigger number is stronger, 1 is normal.
    Spring(f32),
    /// Both turn around one point. They do not push each other.
    Hinge,
    /// `a` can only move along a line on `b`, which goes into this direction, in degrees. It does not turn there.
    Slide(f32),
}

/// Ties that are too long become right at most this fast, in units per second.
const PULL: f32 = 600.0;
/// A tie to something that the game moved farther than this in one frame does not pull it along.
const JUMP: f32 = 200.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Knot {
    pub ends: [Berry; 2],
    pub how: Tie,
    pub long: f32,
    /// For a hinge: where it is in the world. Only until the next frame of physics.
    pub at: Option<Vec2>,
    /// Where it is fixed, seen from both berries.
    pub arms: [Vec2; 2],
    /// With more force than this it breaks. 900 holds one berry with a weight of 1 on earth.
    pub breaks: f32,
    /// The force on it, smoothed over a few frames.
    pub strain: f32,
    /// So many frames until it can break. A new knot first pulls everything to its place.
    pub young: u8,
    /// Colour and thickness, if it can be seen.
    pub look: Option<([u8; 4], f32)>,
    /// How far a hinge turns, in degrees, or how far something slides. Counted from where it was at first.
    pub limit: Option<[f32; 2]>,
    /// How `a` was turned at first, seen from `b`, in radians.
    pub rest: Option<f32>,
    /// Where ends that the game itself moves were in the last frame, and how they were turned.
    pub was: [Option<(Vec2, Vec2)>; 2],
}

/// A knot in this frame: the places of both things, and where it is fixed on them.
struct Now {
    /// Its place in [`Ties::knots`].
    knot: usize,
    a: u32,
    b: u32,
    how: Tie,
    long: f32,
    arms: [Vec2; 2],
    /// How fast `a` should turn, seen from `b`, in radians each second, and with how much force.
    motor: Option<[f32; 2]>,
    limit: Option<[f32; 2]>,
    rest: f32,
    /// All pushes of this frame together.
    pushed: Vec2,
}

/// How strong a motor with a power of 1 is, as if so much gravity pulled at its rim.
const MOTOR: f32 = 1500.0;
/// See [`Knot::young`].
pub(crate) const YOUNG: u8 = 15;

/// The speed and the power of the motor of this berry.
fn motor_of(berries: &Berries, bodies: &[Body], berry: Berry) -> Option<[f32; 2]> {
    let columns = bodies.iter().find(|b| b.kind == berry.kind)?.motor?;
    let (table, row) = (berries.table(berry.kind), berries.row(berry)?);
    let [speed, power] = columns.map(|c| table.column(c)[row]);
    (speed.is_finite() && power.is_finite() && power > 0.0).then_some([speed.to_radians(), power])
}

#[derive(Default)]
pub(crate) struct Ties {
    pub knots: Vec<Knot>,
    now: Vec<Now>,
    /// Things that share a hinge, with the lower place first.
    pairs: Vec<(u32, u32)>,
    /// Free things that share a hinge with a wall: its body, and where it is.
    posts: Vec<(u32, u16, Vec2)>,
}

/// Where a free berry is in the list of things.
fn place_of(bodies: &[Body], starts: &[u32], rows: &[(u32, u32)], berry: Berry, row: usize) -> Option<(usize, u32)> {
    let i = bodies.iter().position(|b| b.kind == berry.kind && matches!(b.moves, Moves::Free { .. }))?;
    let mine = &rows[starts[i] as usize..starts[i + 1] as usize];
    let n = mine.binary_search_by_key(&(row as u32), |r| r.0).ok()?;
    Some((i, mine[n].1))
}

impl Ties {
    /// Finds the things that belong to each knot. Ends that are no free things are put at the end
    /// of `things` and `turns`, and move there like walls.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn find_hinges(&mut self, berries: &Berries, bodies: &[Body], starts: &[u32], rows: &[(u32, u32)]) {
        self.knots.retain(|k| k.ends.iter().all(|e| berries.row(*e).is_some()));
        (self.pairs.clear(), self.posts.clear());
        for knot in self.knots.iter().filter(|k| matches!(k.how, Tie::Hinge | Tie::Slide(_))) {
            let place = |e: Berry| place_of(bodies, starts, rows, e, berries.row(e)?).map(|p| p.1);
            match knot.ends.map(place) {
                [Some(a), Some(b)] => self.pairs.push((a.min(b), a.max(b))),
                [Some(a), None] | [None, Some(a)] => {
                    let post = if place(knot.ends[0]).is_some() { knot.ends[1] } else { knot.ends[0] };
                    if let (Some(i), Some(row)) = (bodies.iter().position(|b| b.kind == post.kind), berries.row(post)) {
                        let table = berries.table(post.kind);
                        self.posts.push((a, i as u16, Vec2::new(table.column(X)[row], table.column(Y)[row])));
                    }
                }
                _ => {}
            }
        }
        self.pairs.sort_unstable();
    }

    /// Two things with one hinge do not push each other.
    pub(super) fn keep_apart(&self, things: &[Thing], a: usize, b: usize) -> bool {
        if self.pairs.is_empty() && self.posts.is_empty() {
            return false;
        }
        let (low, high) = (a.min(b) as u32, a.max(b) as u32);
        let wall = &things[b];
        self.pairs.binary_search(&(low, high)).is_ok()
            || self.posts.iter().any(|(free, body, at)| {
                *free == a as u32 && *body == wall.body && (*at - wall.at).abs().cmple(wall.half + 0.1).all()
            })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn place(
        &mut self,
        berries: &Berries,
        bodies: &[Body],
        starts: &[u32],
        rows: &[(u32, u32)],
        middle: impl Fn(usize) -> Vec2,
        things: &mut Vec<Thing>,
        turns: &mut Vec<Turn>,
        dt: f32,
    ) {
        self.now.clear();
        for (place_of_knot, knot) in self.knots.iter_mut().enumerate() {
            let mut places = [0u32; 2];
            let mut from = [Vec2::ZERO; 2];
            let mut free = false;
            for (n, end) in knot.ends.into_iter().enumerate() {
                let row = berries.row(end).expect("the others were taken out");
                if let Some((_, place)) = place_of(bodies, starts, rows, end, row) {
                    (places[n], from[n], free) = (place, middle(place as usize), true);
                    continue;
                }
                let table = berries.table(end.kind);
                let at = Vec2::new(table.column(X)[row], table.column(Y)[row]);
                let turn = turn_of(table.column(ANGLE)[row]);
                let (was, old) = knot.was[n].filter(|w| w.0.distance(at) < JUMP).unwrap_or((at, turn));
                knot.was[n] = Some((at, turn));
                places[n] = things.len() as u32;
                let speed = (at - was) / dt;
                things.push(Thing { at: was, before: was, speed, half: Vec2::ZERO, edge: 0.0, light: 0.0, falls: 0.0, body: u16::MAX, form: u16::MAX });
                turns.push(Turn { now: old, old, spin: old.angle_to(turn) / dt, ..Turn::NONE });
            }
            let [a, b] = places;
            let ends = places.map(|p| (things[p as usize].at, turns[p as usize].now));
            if !free || !ends.iter().all(|e| e.0.is_finite()) || a == b {
                continue;
            }
            if let Some(at) = knot.at.take() {
                knot.arms = [0, 1].map(|n| turn_back(ends[n].1, at - ends[n].0) + from[n]);
            }
            let rest = *knot.rest.get_or_insert_with(|| ends[1].1.angle_to(ends[0].1));
            let arms = [knot.arms[0] - from[0], knot.arms[1] - from[1]];
            let mut motor = None;
            if knot.how == Tie::Hinge {
                for (n, way) in [(0, 1.0), (1, -1.0)] {
                    if motor.is_none() && let Some([speed, power]) = motor_of(berries, bodies, knot.ends[n]) {
                        let light = turns[places[n] as usize].light;
                        // How far the weight is from the middle, on average.
                        let rim = (things[places[n] as usize].light / light).sqrt();
                        let weight: f32 = places.iter().map(|p| things[*p as usize].light).filter(|l| *l > 0.0).map(f32::recip).sum();
                        motor = Some([speed * way, power * weight * MOTOR * rim]).filter(|m| m[1].is_finite());
                    }
                }
            }
            self.now.push(Now { knot: place_of_knot, a, b, how: knot.how, long: knot.long, arms, motor, limit: knot.limit, rest, pushed: Vec2::ZERO });
        }
    }

    /// Pulls everything that is tied to where it belongs, once in each small step.
    pub(super) fn pull(&mut self, quick: &mut [Quick], turns: &mut [Turn], h: f32) {
        for knot in &self.now {
            knot.drive(turns, h);
            knot.stop(turns, h);
        }
        // There and back again, so a long chain does not hang on its last part.
        for knot in self.now.iter_mut().filter(|k| !matches!(k.how, Tie::Spring(_))) {
            knot.pull(quick, turns, h);
        }
        for knot in self.now.iter_mut().rev() {
            knot.pull(quick, turns, h);
        }
    }

    /// Takes out what was pulled too strongly. After so many small steps.
    pub(super) fn tear(&mut self, steps: u32, h: f32) {
        let mut torn = Vec::new();
        for now in &self.now {
            let knot = &mut self.knots[now.knot];
            let force = now.pushed.length() / (h * h * steps as f32);
            knot.strain += (force - knot.strain) * 0.4;
            knot.young = knot.young.saturating_sub(1);
            if knot.young == 0 && knot.strain > knot.breaks {
                torn.push(now.knot);
            }
        }
        for place in torn.into_iter().rev() {
            self.knots.remove(place);
        }
    }
}

impl Now {
    /// Lets a motor turn its berry.
    fn drive(&self, turns: &mut [Turn], h: f32) {
        let Some([speed, force]) = self.motor else { return };
        let [a, b] = turns.get_disjoint_mut([self.a as usize, self.b as usize]).expect("different things");
        let light = a.light + b.light;
        if light <= 0.0 {
            return;
        }
        let now = (a.far - a.old_far) - (b.far - b.old_far);
        let most = force * h * h;
        let push = ((speed * h - now) / light).clamp(-most, most);
        a.by(push * a.light);
        b.by(-push * b.light);
    }

    /// Keeps the angle between both where it may be.
    fn stop(&self, turns: &mut [Turn], h: f32) {
        let [low, high] = match (self.how, self.limit) {
            (Tie::Slide(_), _) => [0.0; 2],
            (Tie::Hinge, Some([a, b])) => [a.min(b), a.max(b)].map(f32::to_radians),
            _ => return,
        };
        let [a, b] = turns.get_disjoint_mut([self.a as usize, self.b as usize]).expect("different things");
        let light = a.light + b.light;
        if light <= 0.0 {
            return;
        }
        // From the middle of what is free, so it does not matter that a turn starts again after 360 degrees.
        let middle = (low + high) * 0.5;
        let angle = Vec2::from_angle(self.rest + middle).angle_to(Vec2::new(b.now.dot(a.now), b.now.perp_dot(a.now))) + middle;
        let wrong = angle - angle.clamp(low, high);
        if wrong == 0.0 || !wrong.is_finite() {
            return;
        }
        let step = ((a.far - a.old_far) - (b.far - b.old_far)).abs() + 10.0 * h;
        let push = -wrong.clamp(-step, step) / light;
        a.by(push * a.light);
        b.by(-push * b.light);
    }

    fn pull(&mut self, quick: &mut [Quick], turns: &mut [Turn], h: f32) {
        let (a, b) = two(quick, self.a, self.b);
        let [ta, tb] = turns.get_disjoint_mut([self.a as usize, self.b as usize]).expect("different things");
        let (ra, mut rb) = (ta.now.rotate(self.arms[0]), tb.now.rotate(self.arms[1]));
        let far = a.at + ra - b.at - rb;
        // How they moved in this small step.
        let way = far - (a.before + ta.old.rotate(self.arms[0]) - b.before - tb.old.rotate(self.arms[1]));
        let light = a.light + b.light;
        let push = if let Tie::Slide(degrees) = self.how {
            let line = tb.now.rotate(Vec2::from_angle(degrees.to_radians()));
            let along = far.dot(line);
            let over = self.limit.map_or(0.0, |[p, q]| along - along.clamp(p.min(q), p.max(q)));
            let wrong = line.perp() * far.dot(line.perp()) + line * over;
            let long = wrong.length();
            if long < 1e-5 {
                return;
            }
            let n = wrong / long;
            // It pushes on the other one where it is now.
            rb = far + rb;
            let (turn_a, turn_b) = (ra.perp_dot(n), rb.perp_dot(n));
            let heavy = light + ta.light * turn_a * turn_a + tb.light * turn_b * turn_b;
            n * (-long.min(way.dot(n).abs() + PULL * h) / heavy)
        } else if self.how == Tie::Hinge {
            let fix = -far.clamp_length_max(way.length() + PULL * h);
            // How much each direction gives way to a push in each direction.
            let xx = light + ta.light * ra.y * ra.y + tb.light * rb.y * rb.y;
            let yy = light + ta.light * ra.x * ra.x + tb.light * rb.x * rb.x;
            let xy = -ta.light * ra.x * ra.y - tb.light * rb.x * rb.y;
            let under = (xx * yy - xy * xy).max(1e-12);
            Vec2::new(yy * fix.x - xy * fix.y, xx * fix.y - xy * fix.x) / under
        } else {
            let long = far.length();
            let n = if long > 1e-4 { far / long } else { Vec2::Y };
            let more = long - self.long;
            let speed = way.dot(n);
            let (turn_a, turn_b) = (ra.perp_dot(n), rb.perp_dot(n));
            let heavy = light + ta.light * turn_a * turn_a + tb.light * turn_b * turn_b;
            let fix = match self.how {
                Tie::Rope if more <= 0.0 => return,
                Tie::Spring(strong) => {
                    // About one and a half swings each second, and it slowly comes to rest.
                    let quick = 9.4 * strong.max(0.0).sqrt() * h;
                    let slow = 0.3 * quick;
                    (quick * quick * more + slow * speed) / (1.0 + quick * quick + slow)
                }
                _ => more.clamp(-speed.abs() - PULL * h, speed.abs() + PULL * h),
            };
            n * (-fix / heavy)
        };
        self.pushed += push;
        a.at += push * a.light;
        b.at -= push * b.light;
        ta.by(ta.light * ra.perp_dot(push));
        tb.by(-tb.light * rb.perp_dot(push));
    }
}
