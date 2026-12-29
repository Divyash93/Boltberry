//! Things that fall, bump into each other and stand on each other.
//!
//! Every shape is a box with an edge of a certain thickness around it: a ball is only edge, a box
//! has none, and a capsule is a thin line with an edge. Most of them stay upright and do not spin, so
//! one short sum finds every contact, and a contact is only a direction and a distance.
//! Things that turn, slopes and free shapes are in `turning.rs`, and what is tied together in `ties.rs`.
//! Each frame is played in a few small steps. In every step all things move freely first, then
//! overlapping ones are pushed apart, and how far that moved them becomes their new speed. That
//! is simple, never blows up, and stacks stand still.
//!
//! Walls that touch in a row are joined to one long wall, so nothing trips over the gaps between
//! tiles. Walls that did not move since the last frame are not looked at again.

mod strips;
mod ties;
mod turning;

use crate::berries::{ANGLE, Berries, KindId, X, Y};
use glam::{Vec2, Vec4, Vec4Swizzles};
pub use ties::Tie;
pub(crate) use ties::{Knot, Ties, YOUNG};
use strips::Strips;
use turning::{Turn, Turning, is_tilted};

/// What a thing is for others that bump into it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Round(f32),
    /// Half of its width and height.
    Box(Vec2),
    /// The same, but the two ends are round: top and bottom, or left and right if it is wide.
    Capsule(Vec2),
}

impl Shape {
    fn half(self) -> Vec2 {
        match self {
            Shape::Round(r) => Vec2::splat(r),
            Shape::Box(half) | Shape::Capsule(half) => half,
        }
    }

    /// How thick the round edge is.
    fn edge(self) -> f32 {
        match self {
            Shape::Round(r) => r,
            Shape::Box(_) => 0.0,
            Shape::Capsule(half) => half.min_element(),
        }
    }

    /// Do these two touch, when the second one is this far away from the first?
    pub fn touches(self, other: Shape, far: Vec2) -> bool {
        let edge = self.edge() + other.edge();
        let inner = self.half() + other.half() - edge;
        (far.abs() - inner).max(Vec2::ZERO).length_squared() <= edge * edge
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Moves {
    /// Never pushed. Only the game itself moves it.
    Solid,
    /// Like solid, but only from above: others can jump through it from below.
    Platform,
    Free {
        /// The columns with its speed, and the one that is 1 while it stands on something.
        speed: [usize; 2],
        ground: usize,
        /// Heavier things push lighter ones away.
        weight: f32,
        /// How strongly it falls. 1 is normal, 0 floats.
        falls: f32,
    },
}

/// How all berries of one kind behave.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub kind: KindId,
    pub shape: Shape,
    /// The corners of a free shape, anticlockwise, in parts that are not hollow. If there are any,
    /// they count and not `shape`.
    pub parts: Vec<Vec<Vec2>>,
    pub moves: Moves,
    /// For things that move freely and can tip over: the column with their spin, in degrees per
    /// second. Walls always stand like their angle says.
    pub turns: Option<usize>,
    /// For things that turn: the columns with the speed and the power of its motor. It works on its hinges.
    pub motor: Option<[usize; 2]>,
    /// True if the game itself sets how fast it goes to the side. It then follows slopes.
    pub walks: bool,
    /// It goes through these kinds.
    pub ignores: Vec<KindId>,
    /// A column that switches single ones off where it is 0. Nothing hits these, and they do not fall.
    pub on: Option<usize>,
    /// 0 stops, 1 jumps back as fast as it came.
    pub bounce: f32,
    /// 0 is like ice.
    pub friction: f32,
}

impl Body {
    fn is_off(&self, berries: &Berries, row: usize) -> bool {
        self.on.is_some_and(|c| berries.table(self.kind).column(c)[row] == 0.0)
    }

    pub fn new(kind: KindId, shape: Shape, moves: Moves) -> Self {
        let (parts, ignores) = (Vec::new(), Vec::new());
        Self { kind, shape, parts, moves, turns: None, motor: None, walks: false, ignores, on: None, bounce: 0.0, friction: 0.5 }
    }

    /// True if it moves freely but is not simply upright.
    fn is_rough(&self) -> bool {
        matches!(self.moves, Moves::Free { .. }) && (self.turns.is_some() || !self.parts.is_empty())
    }
}

/// Seconds in one small step.
const STEP: f32 = 1.0 / 240.0;
const MOST_STEPS: f32 = 12.0;
/// Things that overlap anyway are pushed apart at most this fast, in units per second.
const RECOVER: f32 = 120.0;

/// One thing. Walls have no weight number: nothing can push them.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Thing {
    at: Vec2,
    before: Vec2,
    speed: Vec2,
    half: Vec2,
    /// How thick its round edge is. 0 for boxes.
    edge: f32,
    /// 1 / weight. 0 for walls.
    light: f32,
    falls: f32,
    body: u16,
    /// Which of the shapes in [`Turning`] it has. The first ones are those of the bodies.
    form: u16,
}

/// The part of a thing that changes while it is played. Small, so many fit into the fast memory.
#[derive(Clone, Copy, Debug)]
struct Quick {
    at: Vec2,
    before: Vec2,
    speed: Vec2,
    light: f32,
    falls: f32,
}

/// Two things that are near each other in this frame.
struct Contact {
    a: u32,
    b: u32,
    /// The side of `b` that `a` is on, when a box is part of it: 0 is x, 1 is y.
    axis: u32,
    sign: f32,
    /// Both boxes and both round edges together.
    inner: Vec2,
    edge: f32,
    friction: f32,
    bounce: f32,
    /// 1 divided by what `light` is of both together.
    heavy: f32,
    /// From the last small step: which way `a` was pushed, how strongly, and the speed before.
    normal: Vec2,
    push: f32,
    came: f32,
}

impl Quick {
    fn new(t: &Thing) -> Self {
        Self { at: t.at, before: t.before, speed: t.speed, light: t.light, falls: t.falls }
    }

    /// One small step without anything in the way. Walls do not fall.
    fn move_on(&mut self, h: f32) {
        self.speed.y += self.falls * h;
        self.before = self.at;
        self.at += self.speed * h;
    }
}

/// How often `dt` is cut into small steps, and how long one is.
fn small_steps(dt: f32) -> (u32, f32) {
    let steps = (dt / STEP - 0.1).ceil().clamp(1.0, MOST_STEPS);
    (steps as u32, dt / steps)
}

impl Contact {
    /// Whatever the game itself moved into something is put outside, without making it faster.
    fn put_outside(&self, a: &mut Quick, b: &mut Quick) {
        if let Some((normal, deep)) = overlap(self, a, b)
            && deep > 0.05
        {
            let part = normal * deep * self.heavy * if b.light == 0.0 { 1.0 } else { 0.5 };
            a.at += part * a.light;
            b.at -= part * b.light;
        }
    }

    /// Pushes them apart.
    fn press(&mut self, a: &mut Quick, b: &mut Quick, h: f32) {
        self.push = 0.0;
        let Some((normal, deep)) = overlap(self, a, b) else { return };
        self.came = (a.speed - b.speed).dot(normal);
        // Things that already move apart need less, or they would become faster and faster.
        let most = ((RECOVER - self.came) * h).max(0.0);
        self.normal = normal;
        self.push = deep.min(most) * self.heavy;
        a.at += normal * self.push * a.light;
        b.at -= normal * self.push * b.light;
    }

    /// Which of them stands on the other one.
    fn stands(&self) -> Option<u32> {
        (self.normal.y.abs() > 0.5).then_some(if self.normal.y > 0.0 { self.a } else { self.b })
    }

    /// Jumping back and friction, after they were pushed. `ground` begins with the thing `first`.
    fn rub(&self, a: &mut Quick, b: &mut Quick, ground: &mut [bool], first: usize, h: f32) {
        if self.push <= 0.0 {
            return;
        }
        let mut change = Vec2::ZERO;
        // Slow things do not jump, or nothing would ever lie still.
        if self.bounce > 0.0 && self.came < -(20.0 + 2.0 * a.falls.abs().max(b.falls.abs()) * h) {
            let speed = (a.speed - b.speed).dot(self.normal);
            change += self.normal * (-self.came * self.bounce - speed).max(0.0);
        }
        // Only what stands on something is slowed down. Walls at the side are not sticky.
        if let Some(upper) = self.stands() {
            let along = self.normal.perp();
            let speed = (a.speed - b.speed).dot(along);
            let most = self.friction * self.push / (self.heavy * h);
            change -= along * speed.clamp(-most, most);
            if let Some(ground) = ground.get_mut((upper as usize).wrapping_sub(first)) {
                *ground = true;
            }
        }
        a.speed += change * a.light * self.heavy;
        b.speed -= change * b.light * self.heavy;
    }
}

/// The space something needs. Kept as low x, low y, minus high x, minus high y, because then the
/// question if two of them meet is one single sum.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Area(Vec4);

impl Area {
    pub fn new(low: Vec2, high: Vec2) -> Self {
        Self(Vec4::new(low.x, low.y, -high.x, -high.y))
    }

    fn low(&self) -> Vec2 {
        self.0.xy()
    }

    fn high(&self) -> Vec2 {
        -self.0.zw()
    }

    fn meets(&self, o: &Area) -> bool {
        (self.0 + o.0.zwxy()).cmple(Vec4::ZERO).all()
    }
}

/// Finds things that are near each other. The world is cut into squares, and everything is
/// listed in all squares it covers. The world has no end but the list of squares has, so squares
/// that are far away from each other share a place in it.
#[derive(Default)]
pub(crate) struct Cells {
    per_unit: f32,
    /// How many places there are, minus 1, and how far one square up is in the list.
    mask: u32,
    up: u32,
    starts: Vec<u32>,
    /// For every square, one after the other: which things are in it. The two lowest bits say if
    /// it is the thing's first square across and up.
    names: Vec<u32>,
    /// And where these things are.
    spots: Vec<Area>,
    /// Things that would cover too many squares.
    big: Vec<(Area, u32)>,
    /// The first and last square of each thing, across and up.
    covers: Vec<[i32; 4]>,
}

/// More squares than this in one direction, or altogether, is too many. With at least
/// 1 << LEAST places in the list, squares that share a place are always farther apart than two
/// things this big that touch.
const MOST_ACROSS: i32 = 32;
const MOST_CELLS: i32 = 64;
const LEAST: u32 = 14;
const NONE: [i32; 4] = [0, 0, -1, -1];
/// Up to this many things that move freely are just all compared with each other.
const FEW: usize = 200;

impl Cells {
    fn square(&self, p: Vec2) -> [i32; 2] {
        let p = (p * self.per_unit).floor();
        [p.x as i32, p.y as i32]
    }

    fn number(&self, x: i32, y: i32) -> usize {
        ((x as u32).wrapping_add((y as u32).wrapping_mul(self.up)) & self.mask) as usize
    }

    /// The squares that an area covers. None if there are too many.
    fn covers(&self, area: &Area) -> Option<[i32; 4]> {
        let ([x0, y0], [x1, y1]) = (self.square(area.low()), self.square(area.high()));
        let (wide, high) = (x1.checked_sub(x0)?.checked_add(1)?, y1.checked_sub(y0)?.checked_add(1)?);
        let fine = wide > 0 && high > 0 && wide <= MOST_ACROSS && high <= MOST_ACROSS && wide * high <= MOST_CELLS;
        fine.then_some([x0, y0, x1, y1])
    }

    /// Chooses how many squares there are for this many things.
    fn cut(&mut self, many: usize, square: f32) {
        self.per_unit = 1.0 / square;
        let places = (many * 2).next_power_of_two().max(1 << LEAST);
        self.mask = places as u32 - 1;
        // The golden ratio spreads the squares above each other best.
        self.up = (places as f64 * 0.618_033_988_749_894_9) as u32 | 1;
    }

    /// For only a few things squares are not worth it: everything looks at everything.
    fn few(&mut self, areas: &[Area]) {
        self.mask = 0;
        self.starts.clear();
        self.starts.resize(2, 0);
        self.names.clear();
        self.spots.clear();
        self.covers.clear();
        self.covers.resize(areas.len(), NONE);
        self.big.clear();
        self.big.extend(areas.iter().copied().zip(0..));
    }

    pub fn build(&mut self, areas: &[Area], square: f32) {
        self.cut(areas.len(), square);
        self.starts.clear();
        self.starts.resize(self.mask as usize + 2, 0);
        self.big.clear();
        self.covers.clear();
        let mut total = 0;
        for (i, area) in areas.iter().enumerate() {
            let covers = self.covers(area).unwrap_or_else(|| {
                self.big.push((*area, i as u32));
                NONE
            });
            self.covers.push(covers);
            let [x0, y0, x1, y1] = covers;
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let n = self.number(x, y);
                    self.starts[n] += 1;
                }
            }
            total += ((x1 - x0 + 1) * (y1 - y0 + 1)) as usize;
        }
        let mut sum = 0;
        for start in &mut self.starts {
            sum += *start;
            *start = sum;
        }
        // Each start holds the end of its square now. Filling backwards makes it the start.
        self.spots.resize(total, Area::default());
        self.names.resize(total, 0);
        for (i, (area, [x0, y0, x1, y1])) in areas.iter().zip(&self.covers).enumerate().rev() {
            for y in *y0..=*y1 {
                for x in *x0..=*x1 {
                    let n = self.number(x, y);
                    self.starts[n] -= 1;
                    let place = self.starts[n] as usize;
                    self.spots[place] = *area;
                    self.names[place] = (i as u32) << 2 | ((y == *y0) as u32) << 1 | (x == *x0) as u32;
                }
            }
        }
    }

    /// Calls `found` once for each thing whose area meets this one.
    fn near(&self, area: &Area, mut found: impl FnMut(u32)) {
        self.big.iter().filter(|s| s.0.meets(area)).for_each(|s| found(s.1));
        let Some([x0, y0, x1, y1]) = self.covers(area) else {
            // A giant: look at everything. The first square of each thing says it once.
            let all = self.names.iter().zip(&self.spots);
            all.filter(|(name, spot)| **name & 3 == 3 && spot.meets(area)).for_each(|(name, _)| found(name >> 2));
            return;
        };
        for y in y0..=y1 {
            for x in x0..=x1 {
                let n = self.number(x, y);
                let square = self.starts[n] as usize..self.starts[n + 1] as usize;
                for (name, spot) in self.names[square.clone()].iter().zip(&self.spots[square]) {
                    // Two things can share many squares. Only the first one they share counts:
                    // there, one of them begins across, and one of them begins up.
                    let first = name | (x == x0) as u32 | ((y == y0) as u32) << 1;
                    if first & 3 == 3 && spot.meets(area) {
                        found(name >> 2);
                    }
                }
            }
        }
    }

    /// Calls `found` for everything near a line, beginning at `from`. `best` is the part of the way
    /// that still matters: `found` makes it smaller, and nothing after it is looked at.
    /// Something can be found more than once.
    pub fn along(&self, from: Vec2, way: Vec2, mut found: impl FnMut(u32, &mut f32), best: &mut f32) {
        self.big.iter().for_each(|s| found(s.1, best));
        let (start, step) = (from * self.per_unit, way * self.per_unit);
        if start.abs().max((start + step).abs()).max_element() > 1e6 || step.abs().element_sum() > 20_000.0 {
            // So long that it is quicker to look at everything.
            return self.names.iter().filter(|n| **n & 3 == 3).for_each(|n| found(n >> 2, best));
        }
        let mut square = start.floor();
        let sign = step.signum();
        // Which part of the way leads to the next square, across and up.
        let mut next = Vec2::INFINITY;
        let mut each = Vec2::INFINITY;
        for i in 0..2 {
            if step[i] != 0.0 {
                each[i] = 1.0 / step[i].abs();
                next[i] = (square[i] + sign[i].max(0.0) - start[i]) / step[i];
            }
        }
        for _ in 0..40_010 {
            let n = self.number(square.x as i32, square.y as i32);
            for name in &self.names[self.starts[n] as usize..self.starts[n + 1] as usize] {
                found(name >> 2, best);
            }
            let i = (next.y < next.x) as usize;
            if next[i] > *best {
                return;
            }
            next[i] += each[i];
            square[i] += sign[i];
        }
    }

    /// Calls `found` once for every two things whose areas meet, the one with the lower number
    /// first. Two that are near each other in the world come soon after each other.
    fn pairs(&self, areas: &[Area], mut found: impl FnMut(u32, u32)) {
        let mut start = self.starts[0] as usize;
        for end in &self.starts[1..] {
            let square = start..*end as usize;
            start = *end as usize;
            if square.len() < 2 {
                continue;
            }
            let (names, spots) = (&self.names[square.clone()], &self.spots[square]);
            for n in 0..names.len() {
                let (i, one) = (names[n], spots[n]);
                for (j, two) in names[n + 1..].iter().zip(&spots[n + 1..]) {
                    // Only the first square that they share counts, like in `near`.
                    if ((i | j) & 3 == 3) & one.meets(two) {
                        found(i >> 2, j >> 2);
                    }
                }
            }
        }
        for (n, (one, i)) in self.big.iter().enumerate() {
            for (j, (two, covers)) in (0..).zip(areas.iter().zip(&self.covers)) {
                if *covers != NONE && one.meets(two) {
                    found(j.min(*i), j.max(*i));
                }
            }
            self.big[n + 1..].iter().filter(|s| s.0.meets(one)).for_each(|s| found(*i, s.1));
        }
    }
}

/// Everything physics needs, kept between frames so nothing is allocated while playing.
#[derive(Default)]
pub(crate) struct Physics {
    /// First everything that moves freely, then all walls.
    things: Vec<Thing>,
    /// The row of each free thing, kind by kind, and its place in `things`.
    rows: Vec<(u32, u32)>,
    /// For putting things that are near each other in the world near each other in memory.
    squares: Vec<u32>,
    counts: Vec<u32>,
    sorted: Vec<Thing>,
    quick: Vec<Quick>,
    ground: Vec<bool>,
    areas: Vec<Area>,
    cells: Cells,
    contacts: Vec<Contact>,
    /// The walls as the game placed them, and joined to longer ones.
    walls: Vec<Thing>,
    joined: Vec<Thing>,
    wall_cells: Cells,
    wall_square: f32,
    /// Where each wall was in the last frame, for walls that the game moves.
    places: Vec<Vec<(u32, Vec2, f32)>>,
    moving: Vec<Thing>,
    /// Every wall kind and where its berries were, to see quickly that nothing moved. The number
    /// says how often their angles could have changed.
    still: Vec<(Body, [Vec<f32>; 3], u64, [Vec<f32>; 4])>,
    /// Where the rows of each body begin.
    starts: Vec<u32>,
    turning: Turning,
    strips: Strips,
    pub ties: Ties,
}

/// What physics must remember to go on from a moment in the past exactly like it did then.
/// Everything else is worked out again in every frame.
pub(crate) struct Kept {
    places: Vec<Vec<(u32, Vec2, f32)>>,
    knots: Vec<Knot>,
    turning: turning::Kept,
}

impl Kept {
    /// About how many bytes this needs.
    pub fn weight(&self) -> usize {
        self.places.iter().map(|p| p.len() * size_of::<(u32, Vec2, f32)>()).sum::<usize>()
            + self.knots.len() * size_of::<Knot>()
            + self.turning.weight()
    }
}

/// If two lists are equal. Looks at many numbers at once, so it is as fast as reading them.
pub(crate) fn all_same(a: &[f32], b: &[f32]) -> bool {
    let part = |(a, b): (&[f32], &[f32])| a.iter().zip(b).fold(true, |same, (a, b)| same & (a == b));
    a.len() == b.len() && a.chunks(256).zip(b.chunks(256)).all(part)
}

/// Joins boxes of the same kind that stand side by side, or on top of each other.
fn join(walls: &mut Vec<Thing>) {
    const NEAR: f32 = 0.05;
    for axis in [0, 1] {
        let other = 1 - axis;
        walls.sort_unstable_by(|a, b| {
            let first = a.body.cmp(&b.body).then_with(|| a.half[other].total_cmp(&b.half[other]));
            first.then_with(|| a.at[other].total_cmp(&b.at[other])).then_with(|| a.at[axis].total_cmp(&b.at[axis]))
        });
        walls.dedup_by(|new, old| {
            let same = |a: f32, b: f32| (a - b).abs() < NEAR;
            let (end, start) = (old.at[axis] + old.half[axis], new.at[axis] - new.half[axis]);
            let fits = new.edge == 0.0
                && old.edge == 0.0
                && new.body == old.body
                && same(new.half[other], old.half[other])
                && same(new.at[other], old.at[other])
                && same(end, start);
            if fits {
                let low = old.at[axis] - old.half[axis];
                let high = new.at[axis] + new.half[axis];
                old.at[axis] = (low + high) * 0.5;
                old.half[axis] = (high - low) * 0.5;
                old.before = old.at;
            }
            fits
        });
    }
}

/// Which side of box `b` the box `a` is on.
fn side(a: &Thing, b: &Thing, seconds: f32) -> (usize, f32) {
    let far = a.at - b.at;
    let gap = far.abs() - (a.half + b.half);
    let little = (a.half.min_element().min(b.half.min_element()) * 0.04).clamp(0.05, 1.0);
    let touching = [gap.x.abs() <= little, gap.y.abs() <= little];
    let axis = match touching {
        // It stands on it, or slides along it. Then the next tile must not stop it.
        [_, true] => 1,
        [true, _] => 0,
        _ if gap.x > 0.0 && gap.y > 0.0 => {
            // Not there yet. The side that it reaches last is the one it will hit.
            let speed = (a.speed - b.speed) * -far.signum();
            let when = gap / speed.max(Vec2::splat(1e-6)) / seconds.max(1e-6);
            if when.x > when.y { 0 } else { 1 }
        }
        _ => (gap.y >= gap.x) as usize,
    };
    (axis, if far[axis] < 0.0 { -1.0 } else { 1.0 })
}

/// From `b` to `a`, and how deep they overlap. Nothing if they do not.
fn overlap(c: &Contact, a: &Quick, b: &Quick) -> Option<(Vec2, f32)> {
    let far = a.at - b.at;
    // Two shapes touch just like a point and one bigger shape.
    let (axis, other) = (c.axis as usize, 1 - c.axis as usize);
    if far[other].abs() < c.inner[other] && c.sign * far[axis] < c.inner[axis] {
        // One is inside the other, or it was so fast that it is through already.
        let mut normal = Vec2::ZERO;
        normal[axis] = c.sign;
        let deep = c.inner[axis] + c.edge - c.sign * far[axis];
        return (deep > 0.0).then_some((normal, deep));
    }
    let away = far - far.clamp(-c.inner, c.inner);
    let long = away.length_squared();
    if long >= c.edge * c.edge {
        return None;
    }
    if long < 1e-12 {
        // Their middles are at the same place, so any way out is right.
        let mut normal = Vec2::ZERO;
        normal[axis] = c.sign;
        return Some((normal, c.edge));
    }
    let long = long.sqrt();
    Some((away / long, c.edge - long))
}

/// The space that something needs in this frame.
fn area_of(t: &Thing, dt: f32) -> Area {
    let way = t.speed * dt;
    let more = t.half + 1.0 + t.falls.abs() * dt * dt;
    Area::new(t.at + way.min(Vec2::ZERO) - more, t.at + way.max(Vec2::ZERO) + more)
}

/// Can they really meet in this frame, seen from one of them?
fn can_meet(a: &Thing, b: &Thing, dt: f32) -> bool {
    let (from, way) = (a.at - b.at, (a.speed - b.speed) * dt);
    let more = a.half + b.half + 1.0 + (a.falls - b.falls).abs() * dt * dt;
    from.min(from + way).cmple(more).all() && from.max(from + way).cmpge(-more).all()
}

/// Two upright things and their places, if they can touch in this frame.
fn meet(one: &Thing, two: &Thing, a: usize, b: usize, bodies: &[Body], dt: f32) -> Option<Contact> {
    if !can_meet(one, two, dt) {
        return None;
    }
    let (x, y) = (&bodies[one.body as usize], &bodies[two.body as usize]);
    let (axis, sign) = side(one, two, dt);
    if y.moves == Moves::Platform {
        let gap = one.at.y - two.at.y - one.half.y - two.half.y;
        if axis != 1 || sign < 0.0 || gap < -1.0 || one.speed.y > two.speed.y + 1.0 {
            return None;
        }
    }
    Some(Contact {
        a: a as u32,
        b: b as u32,
        axis: axis as u32,
        sign,
        inner: one.half + two.half - one.edge - two.edge,
        edge: one.edge + two.edge,
        friction: x.friction.min(y.friction),
        bounce: x.bounce.max(y.bounce),
        heavy: 1.0 / (one.light + two.light),
        normal: Vec2::ZERO,
        push: 0.0,
        came: 0.0,
    })
}

/// Two different things at once.
fn two(things: &mut [Quick], a: u32, b: u32) -> (&mut Quick, &mut Quick) {
    let [a, b] = things.get_disjoint_mut([a as usize, b as usize]).expect("different things");
    (a, b)
}

impl Physics {
    pub fn keep(&self) -> Kept {
        Kept { places: self.places.clone(), knots: self.ties.knots.clone(), turning: self.turning.keep() }
    }

    pub fn go_back(&mut self, kept: &Kept) {
        self.places.clone_from(&kept.places);
        self.ties.knots.clone_from(&kept.knots);
        self.turning.go_back(&kept.turning);
        // The walls are looked at again.
        self.still.clear();
    }

    /// True if every wall is exactly where it was. Big maps have very many walls, and comparing
    /// is much faster than looking at each of them again.
    fn walls_stand_still(&mut self, berries: &Berries, bodies: &[Body]) -> bool {
        let is_wall = |b: &&Body| !matches!(b.moves, Moves::Free { .. });
        let spots = |b: &Body| [X, Y, ANGLE].map(|c| berries.table(b.kind).column(c));
        let turned = |b: &Body| berries.table(b.kind).turned();
        // One that is being removed is no wall any more, but still has its row.
        let whole = bodies.iter().filter(is_wall).all(|b| b.on.is_none() && berries.table(b.kind).staying() == berries.table(b.kind).len());
        let same = whole
            && self.moving.is_empty()
            && self.still.len() == bodies.iter().filter(is_wall).count()
            && self.still.iter_mut().zip(bodies.iter().filter(is_wall)).all(|((old, [x, y, angle], count, stretch), b)| {
                let [now_x, now_y, now_angle] = spots(b);
                let same = *count == turned(b) || all_same(angle, now_angle);
                *count = turned(b);
                same && old == b && berries.table(b.kind).same_stretch(stretch) && all_same(x, now_x) && all_same(y, now_y)
            });
        if !same {
            self.still.clear();
            if whole {
                self.still.extend(bodies.iter().filter(is_wall).map(|b| {
                    let mut stretch = <[Vec<f32>; 4]>::default();
                    berries.table(b.kind).keep_stretch(&mut stretch);
                    (b.clone(), spots(b).map(<[f32]>::to_vec), turned(b), stretch)
                }));
            }
        }
        same
    }

    /// `carried` are the rows that hang on another berry, sorted. They do not fall and push nobody.
    fn gather(&mut self, berries: &Berries, bodies: &[Body], carried: &[(KindId, usize)], pull: f32, dt: f32) {
        (self.things.clear(), self.rows.clear(), self.starts.clear());
        let fresh = self.turning.begin(bodies);
        if fresh {
            // The numbers of all shapes are new.
            self.still.clear();
        }
        self.turning.on = bodies.iter().any(Body::is_rough) || !self.ties.knots.is_empty();
        self.places.resize_with(bodies.len(), Vec::new);
        for (i, body) in bodies.iter().enumerate() {
            self.starts.push(self.rows.len() as u32);
            let Moves::Free { speed: [vx, vy], weight, falls, .. } = body.moves else { continue };
            let all_rough = body.is_rough();
            let table = berries.table(body.kind);
            let [x, y, vx, vy] = [X, Y, vx, vy].map(|c| table.column(c));
            let held = |row: usize| !carried.is_empty() && carried.binary_search(&(body.kind, row)).is_ok();
            for row in 0..table.len() {
                let (at, speed) = (Vec2::new(x[row], y[row]), Vec2::new(vx[row], vy[row]));
                if table.is_leaving(row) || !at.is_finite() || !speed.is_finite() || held(row) || body.is_off(berries, row) {
                    continue;
                }
                self.rows.push((row as u32, 0));
                let (shape, form, slanted) = match table.stretch(row) {
                    Some(s) => (s.shape(body.shape, 0.0), self.turning.stretched(i, s), s.shear != 0.0),
                    None => (body.shape, i as u16, false),
                };
                let rough = all_rough || slanted;
                self.turning.on |= slanted;
                self.things.push(Thing {
                    at,
                    before: at,
                    speed,
                    half: shape.half(),
                    edge: shape.edge(),
                    light: 1.0 / weight.max(1e-3),
                    falls: -pull * falls,
                    body: i as u16,
                    form,
                });
                if rough {
                    let spin = body.turns.map_or(0.0, |c| table.column(c)[row]);
                    self.turning.free(i, table.column(ANGLE)[row], spin, dt, self.things.last_mut().unwrap());
                }
            }
        }
        self.starts.push(self.rows.len() as u32);
        if self.walls_stand_still(berries, bodies) {
            return;
        }
        (self.moving.clear(), self.turning.moving.clear());
        let old = std::mem::take(&mut self.walls);
        let old_slopes = std::mem::take(&mut self.turning.slopes);
        for (i, body) in bodies.iter().enumerate() {
            if matches!(body.moves, Moves::Free { .. }) {
                continue;
            }
            let table = berries.table(body.kind);
            let places = &mut self.places[i];
            for row in 0..table.len() {
                let at = Vec2::new(table.column(X)[row], table.column(Y)[row]);
                if table.is_leaving(row) || !at.is_finite() || body.is_off(berries, row) {
                    continue;
                }
                // It makes no difference how a ball is turned, if it stands still.
                let angle = table.column(ANGLE)[row];
                let angle = if angle.is_finite() { angle } else { 0.0 };
                let (shape, form, slanted) = match table.stretch(row) {
                    Some(s) => (s.shape(body.shape, 0.0), self.turning.stretched(i, s), s.shear != 0.0),
                    None => (body.shape, i as u16, false),
                };
                let ball = matches!(shape, Shape::Round(_));
                let slope = slanted || !body.parts.is_empty() || (!ball && is_tilted(angle));
                // Walls that the game moves take along what stands on them.
                let (slot, life) = table.name_of(row);
                if places.len() <= slot {
                    places.resize(slot + 1, (u32::MAX, Vec2::ZERO, 0.0));
                }
                let (known, was, old_angle) = std::mem::replace(&mut places[slot], (life, at, angle));
                let speed = if known == life && was != at && dt > 0.0 { (at - was) / dt } else { Vec2::ZERO };
                let spins = known == life && dt > 0.0 && (angle - old_angle) % 360.0 != 0.0;
                let wall = Thing {
                    at,
                    before: at,
                    speed: Vec2::ZERO,
                    half: shape.half(),
                    edge: shape.edge(),
                    light: 0.0,
                    falls: 0.0,
                    body: i as u16,
                    form,
                };
                // Farther than this in one frame is a jump to another place.
                if (speed != Vec2::ZERO || spins) && speed.length() < 10_000.0 {
                    if slope || spins {
                        self.moving.push(self.turning.moving_wall((was, old_angle), (at, angle), dt, wall));
                    } else {
                        self.moving.push(Thing { at: was, before: was, speed, ..wall });
                        self.turning.moving.push(Turn::NONE);
                    }
                } else if slope {
                    let slope = self.turning.wall(angle, wall);
                    self.turning.slopes.push(slope);
                } else {
                    self.walls.push(wall);
                }
            }
        }
        if fresh || self.walls != old || self.turning.slopes != old_slopes {
            self.joined.clone_from(&self.walls);
            join(&mut self.joined);
            for wall in &mut self.joined {
                wall.form = self.turning.joined(wall);
            }
            self.joined.extend(self.turning.slopes.iter().map(|s| s.0));
            self.wall_square = 0.0;
        }
    }

    /// Puts free things that are in the same square of the world one after the other. The computer
    /// is much faster with things that are near each other in memory.
    fn sort(&mut self, square: f32) {
        self.cells.cut(self.things.len(), square);
        self.squares.clear();
        self.counts.clear();
        self.counts.resize(self.cells.mask as usize + 1, 0);
        for t in &self.things {
            let [x, y] = self.cells.square(t.at);
            let n = self.cells.number(x, y) as u32;
            self.squares.push(n);
            self.counts[n as usize] += 1;
        }
        let mut sum = 0;
        for count in &mut self.counts {
            sum += std::mem::replace(count, sum);
        }
        self.sorted.clear();
        self.sorted.resize(self.things.len(), self.things[0]);
        for ((t, n), row) in self.things.iter().zip(&self.squares).zip(&mut self.rows) {
            let place = &mut self.counts[*n as usize];
            self.sorted[*place as usize] = *t;
            row.1 = *place;
            *place += 1;
        }
        std::mem::swap(&mut self.things, &mut self.sorted);
    }

    /// Squares as wide as a usual thing. Rounded, so they rarely change.
    fn usual_square(&self) -> f32 {
        let sum: f32 = self.things.iter().map(|t| t.half.max_element()).sum();
        let usual = (sum / self.rows.len() as f32 * 2.5).clamp(1.0, 1e6);
        ((usual.log2() * 2.0).round() * 0.5).exp2()
    }

    fn prepare_walls(&mut self, square: f32, dt: f32) {
        if self.wall_square != square {
            self.wall_square = square;
            self.areas.clear();
            self.areas.extend(self.joined.iter().map(|t| area_of(t, dt)));
            self.wall_cells.build(&self.areas, square);
        }
    }

    fn find_contacts(&mut self, berries: &Berries, bodies: &[Body], dt: f32) {
        let free = self.rows.len();
        let square = self.usual_square();
        if free > FEW {
            self.sort(square);
        } else {
            self.rows.iter_mut().zip(0..).for_each(|(row, place)| row.1 = place);
        }
        self.prepare_walls(square, dt);
        self.things.extend_from_slice(&self.joined);
        let moving = self.things.len();
        self.things.extend_from_slice(&self.moving);
        self.turning.place(berries, &self.things, &self.rows, moving - self.turning.slopes.len());
        if !self.ties.knots.is_empty() {
            self.ties.find_hinges(berries, bodies, &self.starts, &self.rows);
        }
        // Things that all fall together do not come nearer to each other. So for finding each
        // other only the speed counts that is different from what they have in common.
        let common = self.things[..free].iter().map(|t| t.speed).sum::<Vec2>() / free as f32;
        self.areas.clear();
        self.areas.extend(self.things[..free].iter().map(|t| area_of(&Thing { speed: t.speed - common, ..*t }, dt)));
        if free > FEW { self.cells.build(&self.areas, square) } else { self.cells.few(&self.areas) }

        self.contacts.clear();
        let (things, contacts) = (&self.things, &mut self.contacts);
        let (turning, ties) = (&mut self.turning, &self.ties);
        let special = turning.is_needed();
        let mut add = |turning: &mut Turning, a: usize, b: usize| {
            let (one, two) = (&things[a], &things[b]);
            if special && can_meet(one, two, dt) && turning.takes(things, a, b, dt, ties) {
                return;
            }
            contacts.extend(meet(one, two, a, b, bodies, dt));
        };
        self.cells.pairs(&self.areas, |i, j| add(turning, i as usize, j as usize));
        turning.walls_begin();
        // Walls come last, so nothing ever ends up inside one.
        for i in 0..free {
            self.wall_cells.near(&area_of(&things[i], dt), |j| add(turning, i, free + j as usize));
            (moving..things.len()).for_each(|j| add(turning, i, j));
        }
    }

    /// Plays the small steps of one frame, one thing after the other.
    fn play(&mut self, berries: &Berries, bodies: &[Body], dt: f32) {
        let free = self.rows.len();
        // Walls that stand still need nothing.
        let moving = self.things.len() - self.moving.len();
        let (turning, ties) = (&mut self.turning, &mut self.ties);
        if !ties.knots.is_empty() {
            let middle: Vec<Vec2> = self.things[..free].iter().map(|t| turning.form(t.form as usize).middle).collect();
            ties.place(berries, bodies, &self.starts, &self.rows, |i| middle[i], &mut self.things, &mut turning.turns, dt);
        }
        self.quick.clear();
        self.quick.extend(self.things.iter().map(Quick::new));
        let things = &mut self.quick;
        for c in &self.contacts {
            let (a, b) = two(things, c.a, c.b);
            c.put_outside(a, b);
        }

        let (steps, h) = small_steps(dt);
        // Everything that asks for `rough` or `tied` is left out if there are only upright things.
        let (rough, tied) = (!turning.is_empty(), !ties.knots.is_empty());
        if rough {
            turning.put_outside(&self.things, things, h);
        }
        for step in 0..steps {
            things[..free].iter_mut().for_each(|t| t.move_on(h));
            things[moving..].iter_mut().for_each(|t| t.move_on(h));
            if turning.on {
                turning.move_on(moving, h);
            }
            if tied {
                ties.pull(things, &mut turning.turns, h);
            }
            if rough {
                turning.push(turning.free_ones(), &self.things, things, &mut self.ground, step, h);
            }
            for c in &mut self.contacts {
                let (a, b) = two(things, c.a, c.b);
                c.press(a, b, h);
            }
            if rough {
                turning.held(&self.contacts, step);
                turning.push(turning.wall_ones(), &self.things, things, &mut self.ground, step, h);
            }
            for t in &mut things[..free] {
                t.speed = (t.at - t.before) / h;
            }
            for c in &self.contacts {
                let (a, b) = two(things, c.a, c.b);
                c.rub(a, b, &mut self.ground, 0, h);
            }
            if turning.on {
                turning.new_speeds(things, h);
            }
        }
        if tied {
            ties.tear(steps, h);
        }
    }

    /// Moves everything on by `dt` seconds. `pull` is how fast falling things become faster.
    pub fn step(&mut self, berries: &mut Berries, bodies: &[Body], pull: f32, dt: f32) {
        let speed = |kind| bodies.iter().find(|b| b.kind == kind).and_then(|b| if let Moves::Free { speed, .. } = b.moves { Some(speed) } else { None });
        let carried = berries.carry(speed, dt);
        self.gather(berries, bodies, &carried, pull, dt);
        let free = self.rows.len();
        if free == 0 || dt <= 0.0 {
            return;
        }
        let strips = self.fits_in_strips();
        if strips { self.find_in_strips(bodies, dt) } else { self.find_contacts(berries, bodies, dt) }
        self.ground.clear();
        self.ground.resize(free, false);
        if strips {
            self.quick.clear();
            self.quick.extend(self.things.iter().map(Quick::new));
            self.play_in_strips(dt);
        } else {
            self.play(berries, bodies, dt);
        }

        let mut rows = self.rows.as_slice();
        for (n, body) in bodies.iter().enumerate() {
            let Moves::Free { speed: [vx, vy], ground, .. } = body.moves else { continue };
            let table = berries.table_mut(body.kind);
            if table.is_empty() {
                continue;
            }
            let [x, y, vx, vy, stands] = table.columns_mut([X, Y, vx, vy, ground]);
            while let Some(((row, place), rest)) = rows.split_first()
                && self.things[*place as usize].body == n as u16
            {
                let (row, place) = (*row as usize, *place as usize);
                let t = &self.quick[place];
                (x[row], y[row], vx[row], vy[row]) = (t.at.x, t.at.y, t.speed.x, t.speed.y);
                stands[row] = self.ground[place] as u8 as f32;
                rows = rest;
            }
        }
        if self.turning.on {
            self.turning.remember(&self.quick);
            self.turning.write(berries, &self.things, &self.quick, &self.rows, &self.ground);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Blend, Kind, Look, OWN, Stretches, TextureId};

    pub(super) struct Test {
        pub berries: Berries,
        pub bodies: Vec<Body>,
    }

    impl Test {
        pub fn new() -> Self {
            Self { berries: Berries::default(), bodies: Vec::new() }
        }

        pub fn kind(&mut self, shape: Shape, moves: Moves) -> usize {
            let kind = self.berries.add_kind(Kind {
                texture: TextureId::default(),
                blend: Blend::Soft,
                layer: 0.0,
                look: Look::new(Vec2::ONE),
                reach: 0.0,
                half: None,
                fields: vec![0.0; 6],
                visible: true,
                fixed: false,
            });
            self.bodies.push(Body::new(kind, shape, moves));
            self.bodies.len() - 1
        }

        pub fn free(&mut self, shape: Shape) -> usize {
            self.kind(shape, Moves::Free { speed: [OWN, OWN + 1], ground: OWN + 2, weight: 1.0, falls: 1.0 })
        }

        pub fn wall(&mut self, x: f32, y: f32, w: f32, h: f32) -> usize {
            let i = self.kind(Shape::Box(Vec2::new(w, h) * 0.5), Moves::Solid);
            self.add(i, x, y);
            i
        }

        pub fn add(&mut self, body: usize, x: f32, y: f32) {
            self.berries.table_mut(self.bodies[body].kind).add(x, y);
        }

        pub fn get(&self, body: usize, column: usize, row: usize) -> f32 {
            self.berries.table(self.bodies[body].kind).column(column)[row]
        }

        pub fn set(&mut self, body: usize, column: usize, row: usize, value: f32) {
            self.berries.table_mut(self.bodies[body].kind).column_mut(column)[row] = value;
        }

        /// Lets the berries of this kind have scale and shear. Give back the first of the four columns.
        pub fn stretches(&mut self, body: usize) -> usize {
            let table = self.berries.table_mut(self.bodies[body].kind);
            let first = table.columns.len();
            table.columns.resize(first + 4, Vec::new());
            for _ in 0..3 {
                table.kind.fields.push(1.0);
            }
            table.kind.fields.push(0.0);
            table.stretches = Some(Stretches { first, more: 0.0 });
            first
        }

        pub fn run(&mut self, seconds: f32) {
            for _ in 0..(seconds * 60.0).round() as usize {
                self.berries.physics(&self.bodies, 900.0, 1.0 / 60.0);
            }
        }
    }

    const BOX: Shape = Shape::Box(Vec2::splat(16.0));
    const CAPSULE: Shape = Shape::Capsule(Vec2::new(10.0, 16.0));

    #[test]
    fn boxes_and_balls_fall_and_lie_still_on_the_floor() {
        for shape in [BOX, Shape::Round(16.0), CAPSULE] {
            let mut t = Test::new();
            let thing = t.free(shape);
            t.wall(0.0, -100.0, 400.0, 40.0);
            t.add(thing, 0.0, 200.0);
            t.run(0.1);
            assert!(t.get(thing, Y, 0) < 199.0 && t.get(thing, OWN + 2, 0) == 0.0);
            t.run(3.0);
            let y = t.get(thing, Y, 0);
            assert!((y + 64.0).abs() < 0.1, "{shape:?} lies at {y}");
            assert!(t.get(thing, OWN + 1, 0).abs() < 1.0 && t.get(thing, OWN + 2, 0) == 1.0);
            t.run(1.0);
            assert!((t.get(thing, Y, 0) - y).abs() < 0.01, "it must not creep");
        }
    }

    #[test]
    fn capsules_touch_exactly_at_their_round_ends() {
        let up = Shape::Capsule(Vec2::new(10.0, 30.0));
        let flat = Shape::Capsule(Vec2::new(30.0, 10.0));
        let tip = |side: f32| 20.0 + (400.0f32 - side * side).sqrt();
        for (other, x, y) in [
            (Shape::Round(10.0), 20.0, 0.0),
            (Shape::Round(10.0), 20.0, 20.0),
            (Shape::Round(10.0), 12.0, tip(12.0)),
            (Shape::Round(10.0), 0.0, 40.0),
            (up, 20.0, 40.0),
            (up, 0.0, 60.0),
            (up, 12.0, 20.0 + tip(12.0)),
            (flat, 0.0, 40.0),
            (flat, 40.0, 20.0),
            (flat, 20.0 + 12.0, tip(12.0)),
            (Shape::Box(Vec2::new(50.0, 5.0)), 60.0, 0.0),
            (Shape::Box(Vec2::new(50.0, 5.0)), 0.0, 35.0),
            // The corner of the box, and the middle of the round end 6 and 8 away from it.
            (Shape::Box(Vec2::new(50.0, 5.0)), 56.0, 33.0),
        ] {
            for turn in [Vec2::ONE, Vec2::new(-1.0, 1.0), Vec2::new(1.0, -1.0), Vec2::NEG_ONE] {
                let far = Vec2::new(x, y) * turn;
                assert!(up.touches(other, far * 0.999) && other.touches(up, -far * 0.999), "{other:?} {far}");
                assert!(!up.touches(other, far * 1.001) && !other.touches(up, -far * 1.001), "{other:?} {far}");
            }
        }
    }

    #[test]
    fn a_capsule_player_goes_over_edges_and_past_corners() {
        let mut t = Test::new();
        let (player, tile) = (t.free(Shape::Capsule(Vec2::new(15.0, 30.0))), t.kind(BOX, Moves::Solid));
        for i in 0..40 {
            t.add(tile, i as f32 * 32.0, 0.0);
        }
        // A step that is lower than its round end, and a roof with a corner.
        t.add(tile, 320.0, 8.0);
        t.add(tile, 640.0, 16.0 + 60.0 + 24.0);
        t.add(player, 0.0, 46.0);
        let mut highest = 0.0f32;
        for _ in 0..300 {
            t.set(player, OWN, 0, 200.0);
            t.run(1.0 / 60.0);
            highest = highest.max(t.get(player, Y, 0));
        }
        assert!((54.0..60.0).contains(&highest), "it must go up the step, with a little jump, and it was at {highest}");
        assert!((t.get(player, X, 0) - 1000.0).abs() < 40.0, "it is at {}", t.get(player, X, 0));
        assert!((t.get(player, Y, 0) - 46.0).abs() < 0.1);
        // It stands with only its middle on the edge, and slides off when it is past it.
        for (x, stays) in [(39.0 * 32.0 + 15.0, true), (39.0 * 32.0 + 30.0, false)] {
            t.set(player, X, 0, x);
            t.set(player, Y, 0, 46.0);
            t.set(player, OWN, 0, 0.0);
            t.run(2.0);
            assert_eq!(t.get(player, Y, 0) > 40.0, stays, "from {x} it went to {}", t.get(player, Y, 0));
        }
    }

    #[test]
    fn things_at_the_same_place_come_apart() {
        for shape in [BOX, Shape::Round(16.0), CAPSULE] {
            let mut t = Test::new();
            let thing = t.free(shape);
            t.wall(0.0, -20.0, 400.0, 40.0);
            t.add(thing, 0.0, 40.0);
            t.add(thing, 0.0, 40.0);
            t.run(2.0);
            let far = Vec2::new(t.get(thing, X, 0) - t.get(thing, X, 1), t.get(thing, Y, 0) - t.get(thing, Y, 1));
            assert!(far.length() > 19.0, "{shape:?} are only {far} apart");
        }
    }

    #[test]
    fn a_high_stack_stands() {
        a_stack_of(BOX);
        a_stack_of(CAPSULE);
    }

    fn a_stack_of(shape: Shape) {
        let mut t = Test::new();
        let thing = t.free(shape);
        t.wall(0.0, -20.0, 400.0, 40.0);
        for i in 0..12 {
            t.add(thing, 0.0, 16.0 + i as f32 * 33.0);
        }
        t.run(6.0);
        for i in 0..12 {
            let (x, y) = (t.get(thing, X, i), t.get(thing, Y, i));
            assert!(x.abs() < 0.5 && (y - 16.0 - i as f32 * 32.0).abs() < 4.0, "box {i} is at {x}, {y}");
        }
    }

    #[test]
    fn nothing_trips_over_the_gaps_between_tiles() {
        for shape in [BOX, Shape::Round(16.0), CAPSULE] {
            let mut t = Test::new();
            let (player, tile) = (t.free(shape), t.kind(BOX, Moves::Solid));
            t.bodies[player].friction = 0.0;
            for i in 0..60 {
                t.add(tile, i as f32 * 32.0, 0.0);
                // A wall at the end, also made of tiles.
                t.add(tile, 60.0 * 32.0, i as f32 * 32.0);
            }
            t.add(player, 0.0, 32.0);
            t.set(player, OWN, 0, 300.0);
            t.run(5.0);
            assert_eq!(t.get(player, OWN, 0).round(), 300.0, "{shape:?} was stopped");
            assert!((t.get(player, X, 0) - 1500.0).abs() < 5.0);
            // Into the wall, high up, while it is pushed against it.
            t.set(player, Y, 0, 900.0);
            t.set(player, X, 0, 59.0 * 32.0 - 2.0);
            for _ in 0..60 {
                t.set(player, OWN, 0, 300.0);
                t.run(1.0 / 60.0);
            }
            assert!(t.get(player, X, 0) <= 59.0 * 32.0 + 16.0 - shape.half().x + 0.1);
            assert!(t.get(player, Y, 0) < 480.0, "{shape:?} hangs on the wall at {}", t.get(player, Y, 0));
        }
    }

    #[test]
    fn fast_things_do_not_fly_through_thin_walls() {
        for shape in [BOX, Shape::Round(6.0), Shape::Capsule(Vec2::new(4.0, 9.0)), Shape::Capsule(Vec2::new(9.0, 4.0))] {
            for speed in [500.0, 5_000.0, 20_000.0] {
                let mut t = Test::new();
                let thing = t.free(shape);
                t.wall(300.0, 0.0, 4.0, 4000.0);
                t.add(thing, 0.0, 0.0);
                t.set(thing, OWN, 0, speed);
                t.run(1.0);
                let x = t.get(thing, X, 0);
                assert!(x < 300.0, "{shape:?} with speed {speed} is at {x}");
            }
        }
    }

    #[test]
    fn bouncy_things_come_back_as_high() {
        let mut t = Test::new();
        let ball = t.free(Shape::Round(10.0));
        t.bodies[ball].bounce = 1.0;
        t.wall(0.0, -10.0, 400.0, 20.0);
        t.add(ball, 0.0, 200.0);
        let mut highest = [0.0f32; 4];
        for i in 0..240 {
            t.run(1.0 / 60.0);
            let part = &mut highest[i / 60];
            *part = part.max(t.get(ball, Y, 0));
        }
        assert!(highest[3] > 150.0 && highest[3] < 215.0, "{highest:?}");
    }

    #[test]
    fn heavy_things_push_light_ones() {
        let mut t = Test::new();
        let (heavy, light) = (t.free(BOX), t.free(BOX));
        t.bodies[heavy].moves = Moves::Free { speed: [OWN, OWN + 1], ground: OWN + 2, weight: 9.0, falls: 0.0 };
        t.bodies[light].moves = Moves::Free { speed: [OWN, OWN + 1], ground: OWN + 2, weight: 1.0, falls: 0.0 };
        t.add(heavy, 0.0, 0.0);
        t.add(light, 60.0, 0.0);
        t.set(heavy, OWN, 0, 100.0);
        t.run(2.0);
        let (a, b) = (t.get(heavy, OWN, 0), t.get(light, OWN, 0));
        assert!((a - 90.0).abs() < 1.0 && (b - 90.0).abs() < 1.0, "speeds {a} and {b}");
    }

    #[test]
    fn walls_that_move_take_things_along() {
        let mut t = Test::new();
        let thing = t.free(BOX);
        let lift = t.wall(0.0, 0.0, 200.0, 20.0);
        t.add(thing, 0.0, 26.0);
        t.run(0.5);
        for i in 0..120 {
            t.set(lift, X, 0, i as f32);
            t.set(lift, Y, 0, i as f32 * 0.5);
            t.run(1.0 / 60.0);
        }
        let (x, y) = (t.get(thing, X, 0), t.get(thing, Y, 0));
        assert!((x - 119.0).abs() < 12.0 && (y - 85.5).abs() < 1.5, "it is at {x}, {y}");
    }

    #[test]
    fn platforms_can_be_jumped_through_from_below() {
        let mut t = Test::new();
        let thing = t.free(BOX);
        let platform = t.kind(Shape::Box(Vec2::new(100.0, 5.0)), Moves::Platform);
        t.add(platform, 0.0, 0.0);
        t.add(thing, 0.0, -80.0);
        t.set(thing, OWN + 1, 0, 700.0);
        t.run(2.0);
        let y = t.get(thing, Y, 0);
        assert!((y - 21.0).abs() < 0.2, "it stands at {y}");
    }

    #[test]
    fn things_put_into_walls_come_out_calmly() {
        let mut t = Test::new();
        let thing = t.free(BOX);
        t.wall(0.0, 0.0, 400.0, 40.0);
        t.add(thing, 0.0, 30.0);
        t.add(thing, 3.0, 40.0);
        t.run(1.0 / 60.0);
        assert!(t.get(thing, OWN + 1, 0).abs() < 200.0 && t.get(thing, OWN + 1, 1).abs() < 200.0);
        t.run(2.0);
        let mut heights = [t.get(thing, Y, 0), t.get(thing, Y, 1)];
        heights.sort_by(f32::total_cmp);
        assert!((heights[0] - 36.0).abs() < 0.2 && heights[1] < 69.0, "{heights:?}");
    }

    #[test]
    fn a_full_box_keeps_everything_inside() {
        let mut t = Test::new();
        let (balls, boxes) = (t.free(Shape::Round(6.0)), t.free(Shape::Box(Vec2::new(7.0, 5.0))));
        let capsules = t.free(Shape::Capsule(Vec2::new(4.0, 8.0)));
        t.wall(0.0, -110.0, 400.0, 20.0);
        t.wall(-110.0, 0.0, 20.0, 2000.0);
        t.wall(110.0, 0.0, 20.0, 2000.0);
        for i in 0..150 {
            t.add([balls, boxes, capsules][i % 3], (i % 11) as f32 * 16.0 - 80.0, i as f32 * 4.0);
        }
        t.run(8.0);
        for (body, half) in [(balls, Vec2::splat(6.0)), (boxes, Vec2::new(7.0, 5.0)), (capsules, Vec2::new(4.0, 8.0))] {
            for i in 0..50 {
                let p = Vec2::new(t.get(body, X, i), t.get(body, Y, i));
                assert!(p.x.abs() < 100.4 - half.x && p.y > -100.4 + half.y, "{p} is outside");
                let speed = Vec2::new(t.get(body, OWN, i), t.get(body, OWN + 1, i));
                assert!(speed.length() < 40.0, "{i} still moves with {speed}");
            }
        }
    }

    #[test]
    fn the_same_game_always_goes_the_same_way() {
        let run = |many: usize| {
            let mut t = Test::new();
            let (balls, boxes) = (t.free(Shape::Round(6.0)), t.free(CAPSULE));
            t.wall(0.0, -110.0, 20_000.0, 20.0);
            for i in 0..many {
                t.add([balls, boxes][i % 2], (i % 7) as f32 * 15.0 - 45.0, i as f32 * 5.0);
            }
            t.run(3.0);
            let all = |b| (0..many / 2).map(|i| (t.get(b, X, i), t.get(b, Y, i))).collect::<Vec<_>>();
            [all(balls), all(boxes)].concat()
        };
        // Few things and many things are handled in two different ways.
        for many in [FEW, FEW * 4] {
            let places = run(many);
            assert!(places == run(many));
            // They lie at -94. Under a big pile one may be pressed in a little for a moment.
            let bad: Vec<_> = places.iter().filter(|(_, y)| *y < -97.0).collect();
            assert!(bad.is_empty(), "{many}: in or under the ground: {bad:?}");
        }
    }

    #[test]
    fn near_things_are_found_exactly_once() {
        let mut random = 7u32;
        let mut next = || {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            random as f32 / u32::MAX as f32
        };
        for (spread, largest) in [(300.0, 20.0), (3000.0, 200.0), (100_000.0, 5000.0)] {
            let areas: Vec<Area> = (0..400)
                .map(|_| {
                    let low = Vec2::new(next() - 0.5, next() - 0.5) * spread;
                    Area::new(low, low + Vec2::new(next(), next()).powf(4.0) * largest)
                })
                .collect();
            let mut cells = Cells::default();
            for few in [false, true] {
                if few { cells.few(&areas) } else { cells.build(&areas, 12.0) }
                let mut found = Vec::new();
                cells.pairs(&areas, |i, j| found.push((i as usize, j as usize)));
                found.sort();
                let all = (0..areas.len()).flat_map(|i| (i + 1..areas.len()).map(move |j| (i, j)));
                assert_eq!(found, all.filter(|(i, j)| areas[*i].meets(&areas[*j])).collect::<Vec<_>>());
                for one in &areas {
                    let mut found = Vec::new();
                    cells.near(one, |i| found.push(i as usize));
                    found.sort();
                    let wanted: Vec<usize> = (0..areas.len()).filter(|i| areas[*i].meets(one)).collect();
                    assert_eq!(found, wanted);
                }
            }
        }
    }

    #[test]
    fn broken_numbers_do_not_crash_it() {
        let mut t = Test::new();
        let thing = t.free(BOX);
        t.wall(0.0, 0.0, 400.0, 40.0);
        for (x, y) in [(f32::NAN, 0.0), (f32::INFINITY, 1.0), (1.0e30, 1.0), (0.0, 50.0), (0.0, 50.0)] {
            t.add(thing, x, y);
        }
        t.run(0.5);
        assert!(t.get(thing, Y, 3).is_finite());
    }
}
