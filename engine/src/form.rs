//! Shapes that can turn, and shapes with free corners.
//!
//! Everything here is a hull: up to 8 corners, with an edge of a certain thickness around them. A
//! ball is one corner with a thick edge, a capsule has two, a box has four and no edge.
//! Shapes that stay upright do not need any of this. For them there is a shorter way in
//! `physics.rs`.

use crate::physics::Shape;
use crate::stretch::Stretch;
use glam::Vec2;

/// The most corners of one hull.
pub const CORNERS: usize = 8;

/// Where something is, and its cosine and sine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pose {
    pub at: Vec2,
    pub turn: Vec2,
}

/// Cosine and sine of an angle in degrees. Broken numbers count as 0.
pub(crate) fn turn_of(degrees: f32) -> Vec2 {
    if degrees == 0.0 || !degrees.is_finite() { Vec2::X } else { Vec2::from_angle((degrees % 360.0).to_radians()) }
}

pub(crate) fn turn_back(turn: Vec2, v: Vec2) -> Vec2 {
    Vec2::new(turn.x, -turn.y).rotate(v)
}

impl Pose {
    pub fn put(self, p: Vec2) -> Vec2 {
        self.at + self.turn.rotate(p)
    }

    pub fn back(self, p: Vec2) -> Vec2 {
        turn_back(self.turn, p - self.at)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hull {
    /// Anticlockwise.
    points: [Vec2; CORNERS],
    /// The way out of the side that begins at each corner.
    normals: [Vec2; CORNERS],
    count: usize,
    edge: f32,
    /// A circle around all of it.
    pub middle: Vec2,
    pub round: f32,
    /// How far it goes out from the point it turns around.
    pub reach: f32,
    /// How thick it is where it is thinnest.
    pub thin: f32,
    /// Half its size, if it is a box with its middle in the point it turns around. 0 if not.
    boxy: Vec2,
}

/// How two hulls are to each other. The normal goes from the second to the first one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Meet {
    pub normal: Vec2,
    /// They are at least this far apart. Below 0 they overlap.
    pub gap: f32,
    pub count: usize,
    /// Where they touch, and the gap there.
    pub spots: [(Vec2, f32); 2],
}

/// The way from the nearest point of a line to `p`.
fn from_line(a: Vec2, b: Vec2, p: Vec2) -> Vec2 {
    let way = b - a;
    let part = ((p - a).dot(way) / way.length_squared().max(1e-12)).clamp(0.0, 1.0);
    p - (a + way * part)
}

/// Where two lines are nearest to each other, as parts of their length.
fn nearest(a: [Vec2; 2], b: [Vec2; 2]) -> (f32, f32) {
    let (d1, d2, r) = (a[1] - a[0], b[1] - b[0], a[0] - b[0]);
    let (dd1, dd2) = (d1.length_squared().max(1e-12), d2.length_squared().max(1e-12));
    let (rd1, rd2, d12) = (r.dot(d1), r.dot(d2), d1.dot(d2));
    let under = dd1 * dd2 - d12 * d12;
    let f1 = if under > 1e-6 * dd1 * dd2 { ((d12 * rd2 - rd1 * dd2) / under).clamp(0.0, 1.0) } else { 0.0 };
    let f2 = (d12 * f1 + rd2) / dd2;
    if f2 < 0.0 {
        ((-rd1 / dd1).clamp(0.0, 1.0), 0.0)
    } else if f2 > 1.0 {
        (((d12 - rd1) / dd1).clamp(0.0, 1.0), 1.0)
    } else {
        (f1, f2)
    }
}

fn box_corners(h: Vec2) -> [Vec2; 4] {
    [Vec2::new(-h.x, -h.y), Vec2::new(h.x, -h.y), h, Vec2::new(-h.x, h.y)]
}

/// How two boxes are to each other, before it is known where they touch.
struct Boxes {
    /// Where the other one is, seen from each.
    there: [Vec2; 2],
    /// How far the other one is out of its sides.
    out: [Vec2; 2],
}

impl Boxes {
    fn new(a: Vec2, me: Pose, b: Vec2, other: Pose) -> Self {
        let far = other.at - me.at;
        let there = [turn_back(me.turn, far), turn_back(other.turn, -far)];
        let (c, s) = (me.turn.dot(other.turn).abs(), me.turn.perp_dot(other.turn).abs());
        let wide = |h: Vec2| h * c + Vec2::new(h.y, h.x) * s;
        Self { there, out: [there[0].abs() - a - wide(b), there[1].abs() - b - wide(a)] }
    }

    /// The same as [`Hull::sides`], but much faster.
    fn meet(&self, a: Vec2, me: Pose, b: Vec2, other: Pose, far: f32) -> Meet {
        let [far_a, far_b] = self.out.map(|o| o.max_element());
        let mine = far_b <= far_a + 0.01;
        let (which, half, pose, h, two, apart) = if mine { (0, a, me, b, other, far_a) } else { (1, b, other, a, me, far_b) };
        if apart > far {
            return Meet { normal: Vec2::Y, gap: apart, count: 0, spots: [(Vec2::ZERO, 0.0); 2] };
        }
        // All of this is seen from the one whose side it is. `n` is the way out of that side.
        let (out, there) = (self.out[which], self.there[which]);
        let (n, deep, wide) = if out.y >= out.x {
            (Vec2::new(0.0, 1f32.copysign(there.y)), half.y, half.x)
        } else {
            (Vec2::new(1f32.copysign(there.x), 0.0), half.x, half.y)
        };
        // The side of the other one that looks at it.
        let x = turn_back(pose.turn, two.turn);
        let y = x.perp();
        let (up_x, up_y) = (x.dot(n), y.dot(n));
        let (middle, along) = if up_x.abs() > up_y.abs() {
            (there - x * h.x.copysign(up_x), y * h.y)
        } else {
            (there - y * h.y.copysign(up_y), x * h.x)
        };
        let t = n.perp();
        let (place, long) = (middle.dot(t), along.dot(t));
        let along = if long < 0.0 { -along } else { along };
        let long = long.abs().max(5e-7);
        let turned = pose.turn.rotate(n);
        let mut m = Meet { normal: if mine { -turned } else { turned }, gap: apart, count: 0, spots: [(Vec2::ZERO, 0.0); 2] };
        let ends = [(-wide).max(place - long), wide.min(place + long)];
        if apart > 0.0 && ends[0] > ends[1] {
            // They are apart, and pass by each other.
            return m;
        }
        for end in ends {
            let p = middle + along * ((end - place) / long).clamp(-1.0, 1.0);
            let gap = p.dot(n) - deep;
            if gap <= far {
                m.spots[m.count] = (pose.put(p - n * (gap * 0.5)), gap);
                m.count += 1;
            }
        }
        if m.count == 2 && m.spots[0].0.distance_squared(m.spots[1].0) < 1e-4 {
            m.count = 1;
        }
        m
    }
}

impl Hull {
    /// True for a box with its middle in the point it turns around.
    pub fn is_box(&self) -> bool {
        self.boxy.x > 0.0
    }

    /// Half the sizes of two boxes, and how far they are apart at least. Nothing for other shapes.
    pub fn boxes(&self, me: Pose, other: &Hull, there: Pose) -> Option<([Vec2; 2], f32)> {
        (self.is_box() && other.is_box()).then(|| {
            let [a, b] = Boxes::new(self.boxy, me, other.boxy, there).out;
            ([self.boxy, other.boxy], a.max(b).max_element())
        })
    }

    fn new(corners: &[Vec2], edge: f32) -> Self {
        let count = corners.len().min(CORNERS);
        let mut points = [Vec2::ZERO; CORNERS];
        points[..count].copy_from_slice(&corners[..count]);
        let mut hull =
            Self { points, normals: [Vec2::Y; CORNERS], count, edge, middle: Vec2::ZERO, round: 0.0, reach: 0.0, thin: 0.0, boxy: Vec2::ZERO };
        for i in 0..count {
            let side = points[(i + 1) % count] - points[i];
            hull.normals[i] = -side.perp().normalize_or(Vec2::NEG_Y);
        }
        let used = &points[..count];
        let low = used.iter().copied().fold(Vec2::MAX, Vec2::min);
        let high = used.iter().copied().fold(Vec2::MIN, Vec2::max);
        hull.middle = (low + high) * 0.5;
        hull.round = used.iter().map(|p| p.distance(hull.middle)).fold(0.0, f32::max) + edge;
        hull.reach = used.iter().map(|p| p.length()).fold(0.0, f32::max) + edge;
        let deep = |i: usize| used.iter().map(|p| (points[i] - *p).dot(hull.normals[i])).fold(0.0, f32::max);
        hull.thin = if count < 3 { 0.0 } else { (0..count).map(deep).fold(f32::MAX, f32::min) } + edge * 2.0;
        if edge == 0.0 && count == 4 && high.min_element() > 0.0 && points[..4] == box_corners(high) {
            hull.boxy = high;
        }
        hull
    }

    fn corners(&self) -> &[Vec2] {
        &self.points[..self.count]
    }

    fn side(&self, i: usize) -> [Vec2; 2] {
        [self.points[i], self.points[if i + 1 == self.count { 0 } else { i + 1 }]]
    }

    /// The same hull, seen from another place.
    fn seen(&self, me: Pose, from: Pose) -> Self {
        let turn = turn_back(from.turn, me.turn);
        let at = from.back(me.at);
        let mut new = *self;
        for i in 0..self.count {
            new.points[i] = at + turn.rotate(self.points[i]);
            new.normals[i] = turn.rotate(self.normals[i]);
        }
        new
    }

    /// The side that all of `other` is farthest out of, and how far.
    fn best_side(&self, other: &Hull) -> (f32, usize) {
        let mut best = (f32::MIN, 0);
        for i in 0..self.count {
            let (n, p) = (self.normals[i], self.points[i]);
            let far = other.corners().iter().map(|q| (*q - p).dot(n)).fold(f32::MAX, f32::min);
            if far > best.0 {
                best = (far, i);
            }
        }
        best
    }

    /// The way from its corners and sides to a point, and how far that is. Below 0 is inside.
    fn to_point(&self, p: Vec2) -> (Vec2, f32) {
        let long = |v: Vec2, or: Vec2| {
            let far = v.length();
            if far > 1e-5 { (v / far, far) } else { (or, 0.0) }
        };
        match self.count {
            1 => long(p - self.points[0], Vec2::Y),
            2 => long(from_line(self.points[0], self.points[1], p), self.normals[0]),
            _ => {
                let out = |i: usize| (p - self.points[i]).dot(self.normals[i]);
                let i = (0..self.count).max_by(|a, b| out(*a).total_cmp(&out(*b))).unwrap_or(0);
                let [a, b] = self.side(i);
                let past = (p - a).dot(b - a) < 0.0 || (p - b).dot(a - b) < 0.0;
                if out(i) > 1e-4 && past { long(from_line(a, b, p), self.normals[i]) } else { (self.normals[i], out(i)) }
            }
        }
    }

    /// Do these two touch?
    fn touches(&self, me: Pose, other: &Hull, there: Pose) -> bool {
        let edge = self.edge + other.edge;
        if me.put(self.middle).distance_squared(there.put(other.middle)) > (self.round + other.round).powi(2) {
            return false;
        }
        let other = other.seen(there, me);
        if other.count == 1 {
            return self.to_point(other.points[0]).1 <= edge;
        }
        if self.count == 1 {
            return other.to_point(self.points[0]).1 <= edge;
        }
        let apart = self.best_side(&other).0.max(other.best_side(self).0);
        // Two lines that are parallel have no side between them.
        let flat = self.count == 2 && other.count == 2 && self.normals[0].perp_dot(other.normals[0]).abs() < 1e-3;
        if (apart <= 0.0 && !flat) || apart > edge {
            return apart <= 0.0;
        }
        let near = |one: &Hull, two: &Hull| {
            (0..one.count).any(|i| {
                let [a, b] = one.side(i);
                two.corners().iter().any(|p| from_line(a, b, *p).length_squared() <= edge * edge)
            })
        };
        near(self, &other) || near(&other, self)
    }

    /// How they touch. Spots that are more than `far` apart are left out.
    pub fn meet(&self, me: Pose, other: &Hull, there: Pose, far: f32) -> Meet {
        if self.is_box() && other.is_box() {
            return Boxes::new(self.boxy, me, other.boxy, there).meet(self.boxy, me, other.boxy, there, far);
        }
        self.meet_any(me, other, there, far)
    }

    fn meet_any(&self, me: Pose, other: &Hull, there: Pose, far: f32) -> Meet {
        let other = other.seen(there, me);
        let edge = self.edge + other.edge;
        // All of this is seen from `self`. At the end it is put into the world.
        let one = |normal: Vec2, core: f32, p: Vec2| {
            let gap = core - edge;
            Meet { normal, gap, count: (gap <= far) as usize, spots: [(p, gap); 2] }
        };
        let mut m = if other.count == 1 {
            let (n, core) = self.to_point(other.points[0]);
            one(-n, core, other.points[0] - n * (other.edge + (core - edge) * 0.5))
        } else if self.count == 1 {
            let (n, core) = other.to_point(self.points[0]);
            one(n, core, self.points[0] - n * (self.edge + (core - edge) * 0.5))
        } else {
            self.sides(&other, far)
        };
        m.normal = me.turn.rotate(m.normal);
        m.spots = m.spots.map(|(p, gap)| (me.put(p), gap));
        m
    }

    fn sides(&self, other: &Hull, far: f32) -> Meet {
        let edge = self.edge + other.edge;
        let ((far_a, i), (far_b, j)) = (self.best_side(other), other.best_side(self));
        // A little better is not enough to change sides, or it would go to and fro.
        let mine = far_b <= far_a + 0.01;
        let (one, two, i, apart) = if mine { (self, other, i, far_a) } else { (other, self, j, far_b) };
        let none = |gap| Meet { normal: Vec2::Y, gap, count: 0, spots: [(Vec2::ZERO, 0.0); 2] };
        if apart - edge > far {
            return none(apart - edge);
        }
        let n = one.normals[i];
        let way = if mine { -1.0 } else { 1.0 };
        let [v1, v2] = one.side(i);
        let across = |k: usize| two.normals[k].dot(n);
        let k = (0..two.count).min_by(|a, b| across(*a).total_cmp(&across(*b))).unwrap_or(0);
        let [w1, w2] = two.side(k);

        // Two round ends, or a round end and a corner.
        let lines = one.count == 2 && two.count == 2;
        if edge > 0.0 && (apart > 1e-3 || lines) {
            let (f, g) = nearest([v1, v2], [w1, w2]);
            let (p, q) = (v1.lerp(v2, f), w1.lerp(w2, g));
            let out = q - p;
            let core = out.length();
            let along = lines && across(k) > -0.99;
            if core > 1e-3 {
                // Seen from `one`. If the sides lie on each other, there are two spots further down.
                let out = out / core;
                if out.dot(n) < 0.999 || along {
                    let gap = core - edge;
                    let spot = (q - out * (two.edge + gap * 0.5), gap);
                    return Meet { normal: out * way, gap, count: (gap <= far) as usize, spots: [spot; 2] };
                }
            }
        }

        // The part of the other side that is above this one.
        let t = n.perp();
        let (upper, high, low) = ((v2 - v1).dot(t), (w1 - v1).dot(t), (w2 - v1).dot(t));
        let wide = (high - low).max(1e-6);
        let at = |along: f32| w2.lerp(w1, ((along - low) / wide).clamp(0.0, 1.0));
        let mut m = Meet { normal: n * way, gap: apart - edge, count: 0, spots: [(Vec2::ZERO, 0.0); 2] };
        for p in [at(0.0f32.max(low)), at(upper.min(high))] {
            let core = (p - v1).dot(n);
            if core - edge <= far {
                m.spots[m.count] = (p + n * ((one.edge - two.edge - core) * 0.5), core - edge);
                m.count += 1;
            }
        }
        if m.count == 2 && m.spots[0].0.distance_squared(m.spots[1].0) < 1e-4 {
            m.count = 1;
        }
        m
    }

    /// Where a line from `from` along `way` comes in, as a part of `way`.
    fn ray(&self, from: Vec2, way: Vec2) -> Option<f32> {
        if self.to_point(from).1 <= self.edge {
            return (self.edge > 0.0 || self.count > 2).then_some(0.0);
        }
        if self.edge == 0.0 {
            let (mut start, mut end) = (0.0f32, 1.0f32);
            for i in 0..self.count {
                let (far, speed) = ((self.points[i] - from).dot(self.normals[i]), way.dot(self.normals[i]));
                if speed < 0.0 {
                    start = start.max(far / speed);
                } else if speed > 0.0 {
                    end = end.min(far / speed);
                } else if far < 0.0 {
                    return None;
                }
            }
            return (start <= end && self.count > 2).then_some(start);
        }
        // Round corners, and the sides between them moved out.
        let square = way.length_squared();
        let ball = |p: &Vec2| {
            let out = from - *p;
            let (b, c) = (out.dot(way), out.length_squared() - self.edge * self.edge);
            let under = b * b - square * c;
            let when = (-b - under.max(0.0).sqrt()) / square;
            (under >= 0.0 && (0.0..=1.0).contains(&when)).then_some(when)
        };
        let side = |i: usize| {
            let ([a, b], n) = (self.side(i), self.normals[i]);
            let speed = way.dot(n);
            let when = ((a - from).dot(n) + self.edge) / speed;
            let along = (from + way * when - a).dot(b - a);
            (speed < 0.0 && (0.0..=1.0).contains(&when) && along >= 0.0 && along <= (b - a).length_squared()).then_some(when)
        };
        let sides = (0..if self.count > 1 { self.count } else { 0 }).filter_map(side);
        self.corners().iter().filter_map(ball).chain(sides).min_by(f32::total_cmp)
    }
}

/// The whole shape of a kind, out of one or more hulls.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Form {
    pub hulls: Vec<Hull>,
    /// The point it turns around, seen from its x and y.
    pub middle: Vec2,
    /// How easily it is turned: 1 / (inertia of something that weighs 1).
    pub light: f32,
    pub reach: f32,
}

impl Form {
    /// How thick it is, if it is a ball that turns around its middle. 0 if not.
    pub fn ball(&self) -> f32 {
        match &self.hulls[..] {
            [hull] if hull.count == 1 && hull.points[0] == Vec2::ZERO => hull.edge,
            _ => 0.0,
        }
    }

    /// The same for a berry that is bigger or slanted. `more` is already in `shape`.
    pub fn stretched(shape: Shape, parts: &[Vec<Vec2>], more: f32, s: Stretch) -> Self {
        if parts.is_empty() && s.shear == 0.0 {
            return Self::new(s.shape(shape, more), &[], 0.0);
        }
        let plain = Stretch { scale: Vec2::ONE, ..s };
        // Without parts, the shape is made bigger first, so its edge stays as thick as it is.
        let (shape, s) = if parts.is_empty() { (s.shape(shape, more), plain) } else { (shape, s) };
        Self::new(shape, &s.corners(shape, parts), if parts.is_empty() { 0.0 } else { more })
    }

    /// `parts` are the corners of a free shape. Without any, it is `shape`. `more` makes it bigger
    /// on all sides.
    pub fn new(shape: Shape, parts: &[Vec<Vec2>], more: f32) -> Self {
        // Everything is weighed as if it was made of the same thing.
        let (hulls, mass, around) = match shape {
            _ if !parts.is_empty() => {
                let (mut mass, mut middle, mut around) = (0.0, Vec2::ZERO, 0.0);
                for part in parts {
                    for i in 1..part.len().max(2) - 1 {
                        let (a, b, c) = (part[0], part[i], part[i + 1]);
                        let size = ((b - a).perp_dot(c - a) * 0.5).abs();
                        mass += size;
                        middle += (a + b + c) * (size / 3.0);
                        let squares = a.length_squared() + b.length_squared() + c.length_squared();
                        around += size / 6.0 * (squares + a.dot(b) + b.dot(c) + c.dot(a));
                    }
                }
                let hulls = parts.iter().map(|p| Hull::new(p, more)).collect();
                let mass = f32::max(mass, 1e-6);
                let mut form = Self { hulls, middle: middle / mass, light: 0.0, reach: 0.0 };
                form.light = 1.0 / (around / mass - form.middle.length_squared()).max(1e-3);
                form.reach = form.hulls.iter().map(|h| h.reach).fold(0.0, f32::max);
                return form;
            }
            Shape::Round(r) => (Hull::new(&[Vec2::ZERO], r + more), 1.0, r * r * 0.5),
            Shape::Box(h) => (Hull::new(&box_corners(h), more), 1.0, h.length_squared() / 3.0),
            Shape::Capsule(h) => {
                let r = h.min_element();
                let line = h - r;
                let hull = if line == Vec2::ZERO { Hull::new(&[line], r + more) } else { Hull::new(&[-line, line], r + more) };
                let (a, ends, bar) = (line.max_element(), std::f32::consts::PI * r * r, 4.0 * line.max_element() * r);
                let ball = r * r * 0.5 + a * a + 8.0 * a * r / (3.0 * std::f32::consts::PI);
                (hull, ends + bar, ends * ball + bar * (a * a + r * r) / 3.0)
            }
        };
        Self { reach: hulls.reach, hulls: vec![hulls], middle: Vec2::ZERO, light: mass.max(1e-6) / around.max(1e-3) }
    }

    /// The same, but all corners are seen from the point it turns around.
    pub fn centered(mut self) -> Self {
        if self.middle != Vec2::ZERO {
            for hull in &mut self.hulls {
                let corners: Vec<Vec2> = hull.corners().iter().map(|p| *p - self.middle).collect();
                *hull = Hull::new(&corners, hull.edge);
            }
            self.reach = self.hulls.iter().map(|h| h.reach).fold(0.0, f32::max);
        }
        self
    }

    /// How far it goes out from its middle to the sides and up, when it is turned like this.
    pub fn half(&self, turn: Vec2) -> Vec2 {
        let one = |h: &Hull| h.corners().iter().map(|p| turn.rotate(*p).abs()).fold(Vec2::ZERO, Vec2::max) + h.edge;
        self.hulls.iter().map(one).fold(Vec2::ZERO, Vec2::max)
    }

    pub fn touches(&self, me: Pose, other: &Form, there: Pose) -> bool {
        self.hulls.iter().any(|a| other.hulls.iter().any(|b| a.touches(me, b, there)))
    }

    /// Where a line comes in, as a part of `way`.
    pub fn ray(&self, me: Pose, from: Vec2, way: Vec2) -> Option<f32> {
        let (from, way) = (me.back(from), turn_back(me.turn, way));
        self.hulls.iter().filter_map(|h| h.ray(from, way)).min_by(f32::total_cmp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: Pose = Pose { at: Vec2::ZERO, turn: Vec2::X };

    fn at(x: f32, y: f32, degrees: f32) -> Pose {
        Pose { at: Vec2::new(x, y), turn: turn_of(degrees) }
    }

    fn form(shape: Shape) -> Form {
        Form::new(shape, &[], 0.0)
    }

    struct Random(u32);

    impl Random {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            self.0 as f32 / u32::MAX as f32
        }
    }

    fn some_shapes() -> Vec<Form> {
        let corners = |n: usize| (0..n).map(|i| Vec2::from_angle(i as f32 / n as f32 * std::f32::consts::TAU) * 14.0).collect::<Vec<_>>();
        vec![
            form(Shape::Round(9.0)),
            form(Shape::Box(Vec2::new(20.0, 6.0))),
            form(Shape::Capsule(Vec2::new(5.0, 15.0))),
            form(Shape::Capsule(Vec2::new(18.0, 4.0))),
            Form::new(Shape::Round(0.0), &[corners(3)], 0.0),
            Form::new(Shape::Round(0.0), &[corners(8)], 0.0),
            Form::new(Shape::Round(0.0), &[corners(5)], 2.0),
        ]
    }

    #[test]
    fn upright_shapes_touch_like_before() {
        let mut random = Random(5);
        let shapes = [Shape::Round(9.0), Shape::Box(Vec2::new(20.0, 6.0)), Shape::Capsule(Vec2::new(5.0, 15.0)), Shape::Capsule(Vec2::new(18.0, 4.0))];
        let mut both = [0; 2];
        for a in shapes {
            for b in shapes {
                for _ in 0..400 {
                    let far = Vec2::new(random.next() - 0.5, random.next() - 0.5) * 90.0;
                    let yes = a.touches(b, far);
                    assert_eq!(form(a).touches(HERE, &form(b), Pose { at: far, turn: Vec2::X }), yes, "{a:?} {b:?} {far}");
                    both[yes as usize] += 1;
                }
            }
        }
        assert!(both[0] > 500 && both[1] > 500);
    }

    #[test]
    fn turned_shapes_touch_only_where_they_are() {
        let plank = form(Shape::Box(Vec2::new(50.0, 2.0)));
        let ball = form(Shape::Round(5.0));
        assert!(plank.touches(at(0.0, 0.0, 45.0), &ball, at(30.0, 30.0, 0.0)));
        assert!(!plank.touches(at(0.0, 0.0, 45.0), &ball, at(30.0, 18.0, 0.0)));
        assert!(!plank.touches(at(0.0, 0.0, 0.0), &ball, at(30.0, 30.0, 0.0)));
        assert!(plank.touches(at(0.0, 0.0, 90.0), &plank, at(0.0, 99.0, 90.0)));
        assert!(!plank.touches(at(0.0, 0.0, 90.0), &plank, at(0.0, 101.0, 90.0)));
    }

    /// Whatever `meet` says must be the same as `touches`, from both sides, and moving out along
    /// the normal must really take them apart.
    #[test]
    fn meeting_is_right_for_all_shapes() {
        let mut random = Random(11);
        let shapes = some_shapes();
        let (mut touching, mut two) = (0, 0);
        for a in &shapes {
            for b in &shapes {
                for _ in 0..300 {
                    let one = at(0.0, 0.0, random.next() * 360.0);
                    let far = Vec2::new(random.next() - 0.5, random.next() - 0.5) * 70.0;
                    let other = Pose { at: far, turn: turn_of(random.next() * 360.0) };
                    let m = a.hulls[0].meet(one, &b.hulls[0], other, 5.0);
                    let yes = a.touches(one, b, other);
                    if m.gap.abs() > 0.02 {
                        assert_eq!(m.count > 0 && m.gap < 0.0, yes, "{a:?} {b:?} {far} {m:?}");
                    }
                    if !yes {
                        continue;
                    }
                    touching += 1;
                    two += (m.count == 2) as u32;
                    assert!((m.normal.length() - 1.0).abs() < 1e-3);
                    let deep = m.spots[..m.count].iter().map(|s| s.1).fold(f32::MAX, f32::min);
                    assert!((deep - m.gap) > -0.02 && deep < 0.02, "{a:?} {b:?} {m:?}");
                    let out = Pose { at: m.normal * (0.03 - m.gap), ..one };
                    assert!(!a.touches(out, b, other), "{a:?} {b:?} {far} {m:?}");
                    let still = Pose { at: m.normal * (-0.03 - m.gap), ..one };
                    assert!(m.gap > -0.03 || a.touches(still, b, other), "{a:?} {b:?} {far} {m:?}");
                }
            }
        }
        assert!(touching > 2000 && two > 500, "{touching} {two}");
    }

    #[test]
    fn the_short_way_for_boxes_finds_the_same() {
        let mut random = Random(17);
        let (mut touching, mut two) = (0, 0);
        for i in 0..20_000 {
            let mut half = || Vec2::new(random.next() * 15.0 + 1.0, random.next() * 15.0 + 1.0);
            let (a, b) = (form(Shape::Box(half())), form(Shape::Box(half())));
            let (a, b) = (&a.hulls[0], &b.hulls[0]);
            // Every third time they are not turned at all.
            let mut turn = || if i % 3 == 0 { 0.0 } else { random.next() * 360.0 };
            let turns = [turn(), turn()];
            let (one, other) = (at(3.0, 5.0, turns[0]), at(random.next() * 60.0 - 30.0, random.next() * 60.0 - 30.0, turns[1]));
            let (new, old) = (a.meet(one, b, other, 3.0), a.meet_any(one, b, other, 3.0));
            assert!((new.gap - old.gap).abs() < 1e-3, "{new:?} {old:?}");
            // Where two sides are equally good, it may take another one.
            if new.normal.distance(old.normal) > 1e-3 {
                continue;
            }
            if new.count == 0 && new.gap > 0.0 {
                continue;
            }
            assert_eq!(new.count, old.count, "{new:?} {old:?}");
            touching += (new.count > 0) as u32;
            two += (new.count == 2) as u32;
            let near = |p: (Vec2, f32), q: (Vec2, f32)| p.0.distance(q.0) < 0.01 && (p.1 - q.1).abs() < 0.01;
            let (p, q) = (&new.spots, &old.spots);
            if new.count == 1 {
                assert!(near(p[0], q[0]), "{new:?} {old:?}");
                continue;
            }
            assert!((near(p[0], q[0]) && near(p[1], q[1])) || (near(p[0], q[1]) && near(p[1], q[0])), "{new:?} {old:?}");
        }
        assert!(touching > 5000 && two > 2000, "{touching} {two}");
    }

    #[test]
    fn lines_hit_shapes_where_walking_along_them_would() {
        let mut random = Random(3);
        let mut hits = 0;
        for shape in some_shapes() {
            for _ in 0..300 {
                let me = at(0.0, 0.0, random.next() * 360.0);
                let from = Vec2::new(random.next() - 0.5, random.next() - 0.5) * 80.0;
                let way = Vec2::new(random.next() - 0.5, random.next() - 0.5) * 120.0;
                // The slow, obviously right way: a tiny ball goes along the line.
                let dot = form(Shape::Round(0.01));
                let slow = (0..=2000).map(|i| i as f32 / 2000.0).find(|t| shape.touches(me, &dot, Pose { at: from + way * *t, turn: Vec2::X }));
                match (shape.ray(me, from, way), slow) {
                    (Some(a), Some(b)) => {
                        hits += 1;
                        assert!((a - b).abs() * way.length() < 1.5, "{shape:?} {from} {way}: {a} and {b}");
                    }
                    (None, None) => {}
                    // It only passes by.
                    (a, b) => {
                        let t = a.or(b).unwrap();
                        let near = form(Shape::Round(0.2));
                        assert!(shape.touches(me, &near, Pose { at: from + way * t, turn: Vec2::X }), "{shape:?} {from} {way}");
                    }
                }
            }
        }
        assert!(hits > 300, "{hits}");
    }

    #[test]
    fn free_shapes_know_their_middle() {
        let corners = |c: &[(f32, f32)]| c.iter().map(|c| Vec2::new(c.0, c.1)).collect::<Vec<_>>();
        let square = corners(&[(10.0, 10.0), (30.0, 10.0), (30.0, 30.0), (10.0, 30.0)]);
        let free = Form::new(Shape::Round(0.0), &[square], 0.0).centered();
        let same = form(Shape::Box(Vec2::splat(10.0)));
        assert!((free.middle - Vec2::splat(20.0)).length() < 1e-3);
        assert!((free.light - same.light).abs() < 1e-3 * same.light, "{} {}", free.light, same.light);
        assert!((free.half(Vec2::X) - Vec2::splat(10.0)).length() < 1e-3);
    }
}
