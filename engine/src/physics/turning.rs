//! Physics for everything that is not simply upright: things that tip over and roll, slopes, and
//! free shapes. Upright things that meet none of these never come here.
//!
//! It works in the same small steps. A contact here is one or two spots, each fixed to both
//! things, so it can be looked at again after they turned a little without searching anew.

use super::ties::Ties;
use super::boxes::{ABOUT, Pair};
use super::play::{One, Touching};
use super::round::Round;
use super::strips::Strips;
use super::{Body, DEEP, DEEP_RECOVER, Moves, Quick, RECOVER, Thing};
use crate::berries::Berries;
use crate::form::{Form, Pose, turn_of};
use crate::stretch::Stretch;
use crate::cores::each;
use crate::physics::Shape;
use glam::Vec2;
use std::collections::HashMap;

/// Which way a thing is turned. The order matters: `boxes.rs` reads four numbers at once.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct Turn {
    /// Cosine and sine, now and before this small step.
    pub now: Vec2,
    pub old: Vec2,
    /// How far it turned in this frame, now and before this small step.
    pub far: f32,
    pub old_far: f32,
    pub spin: f32,
    /// How easily it is turned. 0 for upright things and walls.
    pub light: f32,
    /// How far it rolled since `now` was worked out. See [`Turn::settle`].
    pub loose: f32,
}

impl Turn {
    pub const NONE: Self = Self { now: Vec2::X, old: Vec2::X, far: 0.0, old_far: 0.0, spin: 0.0, loose: 0.0, light: 0.0 };

    pub fn by(&mut self, angle: f32) {
        self.far += angle;
        self.now = if angle.abs() < 0.05 {
            // Its length is nearly 1, so this is as good as the slow way to make it 1 again.
            let now = self.now + self.now.perp() * angle;
            now * (1.5 - 0.5 * now.length_squared())
        } else {
            Vec2::from_angle(angle).rotate(self.now)
        };
    }

    /// For balls: like [`Turn::by`], but much faster, because for other balls it only matters how
    /// far it turned. For everything else, `settle` must come after it.
    pub fn roll(&mut self, angle: f32) {
        self.far += angle;
        self.loose += angle;
    }

    pub fn settle(&mut self) {
        if self.loose != 0.0 {
            self.far -= self.loose;
            let loose = std::mem::take(&mut self.loose);
            self.by(loose);
        }
    }

    /// One small step without anything in the way.
    pub fn move_on(&mut self, h: f32) {
        self.settle();
        (self.old, self.old_far) = (self.now, self.far);
        if self.spin != 0.0 {
            self.by(self.spin * h);
        }
    }

    /// How far it turned becomes how fast it spins.
    pub fn new_spin(&mut self, h: f32) {
        self.spin = ((self.far - self.old_far) / h).clamp(-0.5 / h, 0.5 / h);
    }
}

#[derive(Clone, Copy, Debug)]
struct Spot {
    /// The same place, seen from both things.
    a: Vec2,
    b: Vec2,
    gap: f32,
}

/// Two hulls that are near each other in this frame.
pub(super) struct Rough {
    pub a: u32,
    pub b: u32,
    forms: [u16; 2],
    hulls: [u16; 2],
    /// True if `b` is a wall.
    wall: bool,
    friction: f32,
    bounce: f32,
    /// Only from above, like a platform.
    one_way: bool,
    /// True once it is known where they touch. Before, `gap` is how far they were apart at least,
    /// when they were placed like `seen` says.
    ready: bool,
    over: bool,
    gap: f32,
    seen: (Vec2, f32, f32),
    normal: Vec2,
    /// How they were turned to each other when it was looked at.
    turned: f32,
    count: u32,
    spots: [Spot; 2],
    /// From the last small step.
    push: f32,
    came: f32,
    middle: Spot,
    /// How far it slid since it holds on. None while nothing presses them together.
    slid: Option<f32>,
    /// True if its spots were found in this small step, after both had moved.
    new: bool,
    name: u64,
}

impl Rough {
    /// Finds out where the two touch.
    fn look(&mut self, one: &One, two: &One, forms: &[Form], h: f32) {
        let c = self;
        let (form_a, form_b) = (&forms[c.forms[0] as usize], &forms[c.forms[1] as usize]);
        let walks = c.wall && one.walks.is_some();
        let (one, two, turn_a, turn_b) = (&*one.quick, &*two.quick, &*one.turn, &*two.turn);
        let seen = (one.at - two.at, turn_a.far, turn_b.far);
        // They were apart, and did not move enough since then to touch.
        let moved = seen.0.distance(c.seen.0) + (seen.1 - c.seen.1).abs() * form_a.reach + (seen.2 - c.seen.2).abs() * form_b.reach;
        // This far above the ground, something that walks is pulled down to it.
        let most = if walks { ((one.at.x - one.before.x) - (two.at.x - two.before.x)).abs() * 1.8 + 0.3 } else { 0.0 };
        if moved < c.gap - most {
            return;
        }
        let (hull_a, hull_b) = (&form_a.hulls[c.hulls[0] as usize], &form_b.hulls[c.hulls[1] as usize]);
        let far = 2.0 + most;
        let (mut pose_a, mut pose_b) = (Pose { at: one.at, turn: turn_a.now }, Pose { at: two.at, turn: turn_b.now });
        let mut meet = None;
        // So fast that it could be through already: go along its way in smaller parts.
        let way = (one.at - one.before) - (two.at - two.before);
        let parts = way.length() / ((hull_a.thin + hull_b.thin) * 0.4).max(0.5);
        if h > 0.0 && parts > 1.0 {
            let parts = parts.ceil().min(64.0);
            for n in 0..=parts as usize {
                let part = n as f32 / parts;
                (pose_a.at, pose_b.at) = (one.before.lerp(one.at, part), two.before.lerp(two.at, part));
                let m = hull_a.meet(pose_a, hull_b, pose_b, far);
                let through = m.count > 0 && m.gap <= 0.0;
                meet = Some(m);
                if through {
                    break;
                }
            }
        }
        let meet = meet.unwrap_or_else(|| hull_a.meet(pose_a, hull_b, pose_b, far));
        (c.gap, c.seen) = (meet.gap, seen);
        let near = if walks && meet.normal.y > 0.5 { most } else { 0.0 };
        if meet.count == 0 || meet.gap > near {
            return;
        }
        if c.one_way {
            // From below, or from the side, it is not there.
            let speed = one.speed.y - two.speed.y;
            if meet.normal.y < 0.3 || meet.gap < -1.0 - way.length() || speed > 1.0 + one.falls.abs() * h {
                c.over = true;
                return;
            }
        }
        (c.ready, c.new) = (true, h > 0.0);
        c.turned = seen.1 - seen.2;
        c.normal = meet.normal;
        c.count = meet.count as u32;
        for (spot, (p, gap)) in c.spots.iter_mut().zip(meet.spots) {
            *spot = Spot { a: pose_a.back(p), b: pose_b.back(p), gap };
        }
    }

    /// Whatever the game itself moved into something is put outside, without making it faster.
    pub fn put_outside(&mut self, one: One, two: One, forms: &[Form], h: f32) {
        self.look(&one, &two, forms, 0.0);
        let c = self;
        if !c.ready {
            return;
        }
        let (a, b) = (one.quick, two.quick);
        if c.gap < -0.05 && c.normal.y > 0.5 && b.light == 0.0 && one.walks.is_some() {
            a.at.y -= c.gap / c.normal.y;
        } else if c.gap < -0.05 && b.light == 0.0 {
            // Only out of walls. If all in a pile did it to each other, it would never lie still.
            a.at -= c.normal * c.gap;
        }
        // Fast ones may slide on to the next wall. Then it is better to look again.
        let along = (a.speed - b.speed).dot(c.normal.perp()).abs() * h;
        if along > 0.05 && b.light == 0.0 {
            (c.ready, c.gap, c.seen.0) = (false, 0.0, Vec2::INFINITY);
        }
    }

    /// Pushes things apart that overlap, and holds them where they rub on each other.
    pub fn push(&mut self, one: One, two: One, forms: &[Form], step: u32, h: f32) {
        self.push = 0.0;
        if self.over {
            return;
        }
        if self.ready && (one.turn.far - two.turn.far - self.turned).abs() > 0.2 {
            // It lies on another side by now.
            (self.ready, self.gap, self.seen.0) = (false, 0.0, Vec2::INFINITY);
        }
        if !self.ready {
            self.look(&one, &two, forms, h);
            if !self.ready {
                return;
            }
        }
        let c = self;
        let (a, b, ta, tb) = (one.quick, two.quick, one.turn, two.turn);
        let n = c.normal;
        let arms = c.spots.map(|s| [ta.now.rotate(s.a), tb.now.rotate(s.b)]);
        let deep = |k: usize| -((a.at + arms[k][0] - b.at - arms[k][1]).dot(n) + c.spots[k].gap);
        let deeps = [deep(0), if c.count == 2 { deep(1) } else { f32::MIN }];

        if n.y > 0.5
            && b.light == 0.0
            && let Some(held) = *one.walks
        {
            // It walks. The ground only moves it up and down, never to the side.
            let up = deeps[0].max(deeps[1]) / n.y;
            let way = (a.at.x - a.before.x) - (b.at.x - b.before.x);
            if up > 0.0 || (held != step && -up <= way.abs() * 1.8 + 0.3) {
                a.at.y += up;
                let most = c.friction * a.falls.abs() * h * h;
                a.at.x -= way.clamp(-most, most);
                *one.ground = true;
            }
            return;
        }
        if deeps[0].max(deeps[1]) <= 0.0 {
            c.slid = None;
            return;
        }

        let light = a.light + b.light;
        let turn = arms.map(|[ra, rb]| [ra.perp_dot(n), rb.perp_dot(n)]);
        let speed = |k: usize| (a.speed - b.speed).dot(n) + ta.spin * turn[k][0] - tb.spin * turn[k][1];
        let came = [speed(0), speed(1)];
        // Things that already move apart need less, or they would become faster and faster.
        let thin = |k: usize| forms[c.forms[k] as usize].hulls[c.hulls[k] as usize].thin;
        let fine = thin(0).min(thin(1)) * 0.5 * DEEP;
        let fast = |k: usize| RECOVER + (deeps[k] - fine).max(0.0) * DEEP_RECOVER;
        let deep = [0, 1].map(|k| deeps[k].min(((fast(k) - came[k]) * h).max(0.0)));
        let both = |k: usize, l: usize| light + ta.light * turn[k][0] * turn[l][0] + tb.light * turn[k][1] * turn[l][1];
        let [k0, k1, mix] = [both(0, 0), both(1, 1), both(0, 1)];
        let mut push = [0.0; 2];
        let under = k0 * k1 - mix * mix;
        if c.count == 2 && under > 1e-3 * k0 * k1 {
            // Both at once, so it does not tip to the side that comes first.
            push = [(k1 * deep[0] - mix * deep[1]) / under, (k0 * deep[1] - mix * deep[0]) / under];
        }
        if push[0] <= 0.0 || push[1] <= 0.0 {
            let first = deep[0].max(0.0) / k0;
            let second = deep[1].max(0.0) / k1;
            push = if mix * first >= deep[1] || (second == 0.0 && first > 0.0) { [first, 0.0] } else { [0.0, second] };
        }
        let all = push[0] + push[1];
        if all <= 0.0 {
            c.slid = None;
            return;
        }
        a.at += n * (all * a.light);
        b.at -= n * (all * b.light);
        ta.by(ta.light * (turn[0][0] * push[0] + turn[1][0] * push[1]));
        tb.by(-tb.light * (turn[0][1] * push[0] + turn[1][1] * push[1]));
        if n.y < -0.5 {
            *one.walks = None;
        }
        c.push = all;
        let part = push[1] / all;
        c.came = came[0] + (came[1] - came[0]) * part;
        c.middle = Spot { a: c.spots[0].a.lerp(c.spots[1].a, part), b: c.spots[0].b.lerp(c.spots[1].b, part), gap: 0.0 };

        // Walls at the side are not sticky for upright things.
        if n.y.abs() > 0.5 || ta.light > 0.0 || tb.light > 0.0 {
            let (ra, rb) = (ta.now.rotate(c.middle.a), tb.now.rotate(c.middle.b));
            let (was_a, was_b) = (ta.old.rotate(c.middle.a), tb.old.rotate(c.middle.b));
            let t = n.perp();
            let now = (a.at + ra - b.at - rb).dot(t);
            let before = (a.before + was_a - b.before - was_b).dot(t);
            let slip = match c.slid {
                Some(slid) if !c.new => now + slid,
                slid => now - before + slid.unwrap_or(0.0),
            };
            c.new = false;
            let (turn_a, turn_b) = (ra.perp_dot(t), rb.perp_dot(t));
            let heavy = light + ta.light * turn_a * turn_a + tb.light * turn_b * turn_b;
            let hold = (-slip / heavy).clamp(-c.friction * all, c.friction * all);
            // If it could not be held, it begins anew from where it is now.
            let held = (slip / heavy).abs() <= c.friction * all;
            c.slid = Some(if held { slip - now } else { -(now + hold * heavy) });
            a.at += t * (hold * a.light);
            b.at -= t * (hold * b.light);
            ta.by(ta.light * turn_a * hold);
            tb.by(-tb.light * turn_b * hold);
        }
        if n.y.abs() > 0.5 {
            *if n.y > 0.0 { one.ground } else { two.ground } = true;
        }
    }

    /// Bouncy ones jump back, once it is known how fast they are.
    pub fn jump_back(&self, one: One, two: One, h: f32) {
        let c = self;
        if c.push <= 0.0 {
            return;
        }
        let (a, b, ta, tb) = (one.quick, two.quick, one.turn, two.turn);
        let bounces = c.bounce > 0.0 && c.came < -(20.0 + 2.0 * a.falls.abs().max(b.falls.abs()) * h);
        let turn_a = ta.now.rotate(c.middle.a).perp_dot(c.normal);
        let turn_b = tb.now.rotate(c.middle.b).perp_dot(c.normal);
        let speed = (a.speed - b.speed).dot(c.normal) + ta.spin * turn_a - tb.spin * turn_b;
        let heavy = a.light + b.light + ta.light * turn_a * turn_a + tb.light * turn_b * turn_b;
        // Being put outside must not make it fly away, or a pile would never lie still.
        let push = if bounces { (-c.came * c.bounce - speed).max(0.0) } else { c.came.max(0.0).min(speed) - speed } / heavy;
        a.speed += c.normal * (push * a.light);
        b.speed -= c.normal * (push * b.light);
        ta.spin += ta.light * turn_a * push;
        tb.spin -= tb.light * turn_b * push;
    }
}

/// Remembers for two things how far they slid, from one frame to the next. Without it, things that
/// lie on each other would creep a little in every frame.
#[derive(Clone, Default)]
struct Memory {
    /// A name and what belongs to it. The place of a name comes from the name itself. There is
    /// more than one list, so that many cores can fill them.
    lists: Vec<Vec<(u64, f32)>>,
}

/// What belongs into each list of the [`Memory`].
pub(super) type Slides = Vec<Vec<(u64, f32)>>;

fn mixed(name: u64) -> u64 {
    name.wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

fn list_of(name: u64, lists: usize) -> usize {
    ((mixed(name) >> 48) as usize * lists) >> 16
}

const NOBODY: u64 = u64::MAX;

/// With more forms than this, all are made again.
const MOST_FORMS: usize = 20_000;

impl Memory {
    fn find(list: &[(u64, f32)], name: u64) -> usize {
        let last = list.len() - 1;
        let mut i = (mixed(name) >> 20) as usize & last;
        while list[i].0 != name && list[i].0 != NOBODY {
            i = (i + 1) & last;
        }
        i
    }

    fn get(&self, name: u64) -> Option<f32> {
        let list = self.lists.get(list_of(name, self.lists.len()))?;
        let known = list[Self::find(list, name)];
        (known.0 == name).then_some(known.1)
    }

    /// Each of `all` has one part for every list.
    fn fill(&mut self, lists: usize, all: &[&Slides]) {
        self.lists.resize_with(lists, Vec::new);
        each(&mut self.lists, |n, list| {
            let mine = || all.iter().filter_map(|part| part.get(n)).flatten();
            list.clear();
            list.resize((mine().count() * 2).next_power_of_two().max(8), (NOBODY, 0.0));
            for one in mine() {
                let i = Self::find(list, one.0);
                list[i] = *one;
            }
        });
    }
}

/// Something that walks: the last speed it had, to notice when the script lets it jump.
#[derive(Clone, Copy, Default)]
struct Stood {
    life: u32,
    speed: f32,
}

/// A free thing that is not upright, before the things are sorted.
struct First {
    place: u32,
    angle: f32,
    spin: f32,
    turn: Vec2,
}

#[derive(Default)]
pub(super) struct Turning {
    /// True if anything in this frame needs this.
    pub on: bool,
    /// True if a script says that kinds ignore each other.
    any_ignored: bool,
    ignored: Vec<bool>,
    bodies: Vec<Body>,
    /// Those of the bodies, and then others that single things have.
    pub forms: Vec<Form>,
    /// For every form: how thick it is, if it is a ball. 0 if not.
    balls: Vec<f32>,
    /// For every form: true if it is slanted, so nothing upright fits it.
    slanted: Vec<bool>,
    /// The place of every form that a single thing has.
    own: HashMap<(u16, [u32; 3]), u16>,
    /// How each free thing is turned, in the order of `rows`.
    first: Vec<First>,
    pub slopes: Vec<(Thing, Vec2)>,
    /// For all walls that move in this frame.
    pub moving: Vec<Turn>,
    /// For every thing, by its place.
    pub turns: Vec<Turn>,
    /// True for things that need this, by their place.
    tilted: Vec<bool>,
    stood: Vec<Vec<Stood>>,
    /// Things that a script lets walk, and that stood on the ground. In which small step
    /// something else held them, or None if they do not walk now.
    pub walks: Vec<Option<u32>>,
    pub any_walk: bool,
    memory: Memory,
    /// The number of each thing that stays the same while nothing comes or goes, by its place.
    numbers: Vec<u32>,
}

pub(super) fn is_tilted(angle: f32) -> bool {
    angle % 360.0 != 0.0 && angle.is_finite()
}

/// See [`super::Kept`].
pub(super) struct Kept {
    bodies: Vec<Body>,
    stood: Vec<Vec<Stood>>,
    memory: Memory,
}

impl Kept {
    pub fn weight(&self) -> usize {
        self.stood.iter().map(|s| s.len() * size_of::<Stood>()).sum::<usize>() + self.memory.lists.iter().map(|l| l.len() * size_of::<(u64, f32)>()).sum::<usize>()
    }
}

impl Turning {
    pub fn keep(&self) -> Kept {
        Kept { bodies: self.bodies.clone(), stood: self.stood.clone(), memory: self.memory.clone() }
    }

    pub fn go_back(&mut self, kept: &Kept) {
        // The kinds first, or what stood would be forgotten.
        self.begin(&kept.bodies);
        self.stood.clone_from(&kept.stood);
        self.memory = kept.memory.clone();
    }

    /// Looks at what kinds there are. Only does something when they changed. The first answer is true
    /// if all numbers of forms are other ones now, the second one if the kinds changed.
    pub fn begin(&mut self, bodies: &[Body]) -> (bool, bool) {
        let changed = self.bodies != bodies;
        // Things that grow leave many forms behind.
        let full = self.forms.len() > MOST_FORMS;
        if changed || full {
            self.forms = bodies.iter().map(|b| Form::new(b.shape, &b.parts, 0.0).centered()).collect();
            self.balls = self.forms.iter().map(Form::ball).collect();
            self.slanted.clear();
            self.slanted.resize(bodies.len(), false);
            self.own.clear();
        }
        if changed {
            self.bodies = bodies.to_vec();
            let ignores = |a: &Body, b: &Body| a.ignores.contains(&b.kind) || b.ignores.contains(&a.kind);
            self.ignored = bodies.iter().flat_map(|a| bodies.iter().map(move |b| ignores(a, b))).collect();
            self.any_ignored = self.ignored.contains(&true);
            self.stood.clear();
        }
        self.first.clear();
        self.any_walk = false;
        (changed || full, changed)
    }

    fn own_form(&mut self, name: (u16, [u32; 3]), slanted: bool, make: impl FnOnce(&Self) -> Form) -> Option<u16> {
        if let Some(known) = self.own.get(&name) {
            return Some(*known);
        }
        let new = u16::try_from(self.forms.len()).ok().filter(|n| *n < u16::MAX)?;
        let form = make(self);
        self.balls.push(form.ball());
        self.forms.push(form);
        self.slanted.push(slanted);
        self.own.insert(name, new);
        Some(new)
    }

    /// The form of a thing that is not like the others of its body.
    pub fn stretched(&mut self, body: usize, s: Stretch) -> u16 {
        let name = (body as u16, [s.scale.x, s.scale.y, s.shear].map(f32::to_bits));
        let make = |t: &Self| Form::stretched(t.bodies[body].shape, &t.bodies[body].parts, 0.0, s).centered();
        self.own_form(name, s.shear != 0.0, make).unwrap_or(body as u16)
    }

    /// The form of an upright wall, which may be joined out of many.
    pub fn joined(&mut self, wall: &Thing) -> u16 {
        let form = &self.forms[wall.form as usize];
        if wall.edge != 0.0 || (form.half(Vec2::X) - wall.half).abs().max_element() < 0.001 {
            return wall.form;
        }
        // No thing is slanted that much, so this name is free.
        let name = (wall.body, [wall.half.x.to_bits(), wall.half.y.to_bits(), f32::INFINITY.to_bits()]);
        self.own_form(name, false, |_| Form::new(Shape::Box(wall.half), &[], 0.0)).unwrap_or(wall.form)
    }

    /// True if this never fits the short way for upright things.
    fn is_bent(&self, thing: &Thing) -> bool {
        !self.bodies[thing.body as usize].parts.is_empty() || self.slanted[thing.form as usize]
    }

    pub fn form(&self, body: usize) -> &Form {
        &self.forms[body]
    }

    /// Keeps for later that this free thing is not simply upright.
    pub fn free(&mut self, body: usize, angle: f32, spin: f32, place: usize) {
        let angle = if self.bodies[body].turns.is_some() { angle } else { 0.0 };
        self.first.push(First { place: place as u32, angle, spin, turn: Vec2::X });
    }

    /// Makes free things that are not upright out of upright ones.
    pub fn turn_all(&mut self, things: &mut [Thing], dt: f32) {
        const MANY: usize = 1000;
        let forms = &self.forms;
        let mut parts = Vec::new();
        let (mut rest, mut begin) = (things, 0);
        for first in self.first.chunks_mut(MANY) {
            let end = first.last().unwrap().place as usize + 1;
            let (mine, others) = std::mem::take(&mut rest).split_at_mut(end - begin);
            parts.push((first, mine, begin));
            (rest, begin) = (others, end);
        }
        each(&mut parts, |_, (first, things, begin)| {
            for one in first.iter_mut() {
                let t = &mut things[one.place as usize - *begin];
                one.turn = turn_of(one.angle);
                let form = &forms[t.form as usize];
                t.at += one.turn.rotate(form.middle);
                t.before = t.at;
                t.half = form.half(one.turn) + form.reach * (one.spin.to_radians().abs() * dt).min(1.0);
            }
        });
    }

    /// Makes a wall that is turned or has a free shape.
    pub fn wall(&self, angle: f32, wall: Thing) -> (Thing, Vec2) {
        let turn = turn_of(angle);
        let form = &self.forms[wall.form as usize];
        let at = wall.at + turn.rotate(form.middle);
        (Thing { at, before: at, half: form.half(turn), edge: 0.0, ..wall }, turn)
    }

    /// The same for one that moves or turns in this frame. It begins where it `was`.
    pub fn moving_wall(&mut self, was: (Vec2, f32), now: (Vec2, f32), dt: f32, wall: Thing) -> Thing {
        let form = &self.forms[wall.form as usize];
        let (from, to) = (turn_of(was.1), turn_of(now.1));
        let (start, end) = (was.0 + from.rotate(form.middle), now.0 + to.rotate(form.middle));
        let spin = from.angle_to(to) / dt;
        self.moving.push(Turn { now: from, old: from, spin, ..Turn::NONE });
        let half = if spin == 0.0 { form.half(from) } else { Vec2::splat(form.reach) };
        Thing { at: start, before: start, speed: (end - start) / dt, half, ..wall }
    }

    /// Everything that must be known about the things once they have their places.
    /// `first_slope` is the place of the first wall that is not upright.
    pub fn place(&mut self, berries: &Berries, things: &[Thing], rows: &[(u32, u32)], first_slope: usize) {
        self.on |= !self.slopes.is_empty() || self.moving.iter().zip(&things[things.len() - self.moving.len()..]).any(|(t, thing)| {
            t.now != Vec2::X || t.spin != 0.0 || self.is_bent(thing)
        });
        if !self.on {
            return;
        }
        self.turns.clear();
        self.turns.resize(things.len(), Turn::NONE);
        self.tilted.clear();
        self.tilted.resize(things.len(), false);
        self.walks.clear();
        self.walks.resize(rows.len(), None);
        self.numbers.clear();
        self.numbers.extend(0..things.len() as u32);
        let mut first = self.first.iter();
        for (n, (row, place)) in rows.iter().enumerate() {
            self.numbers[*place as usize] = n as u32;
            let (row, place) = (*row as usize, *place as usize);
            let i = things[place].body as usize;
            let body = &self.bodies[i];
            if !body.is_rough() && !self.slanted[things[place].form as usize] {
                continue;
            }
            self.tilted[place] = true;
            let now = first.next().expect("one for each").turn;
            let turn = &mut self.turns[place];
            (turn.now, turn.old) = (now, now);
            if let Some(spin) = body.turns {
                let spin = berries.table(body.kind).column(spin)[row].to_radians();
                turn.spin = if spin.is_finite() { spin } else { 0.0 };
                turn.light = things[place].light * self.forms[things[place].form as usize].light;
            }
        }
        for (i, (_, turn)) in self.slopes.iter().enumerate() {
            self.turns[first_slope + i] = Turn { now: *turn, old: *turn, ..Turn::NONE };
            self.tilted[first_slope + i] = true;
        }
        let moving = things.len() - self.moving.len();
        for (i, turn) in self.moving.iter().enumerate() {
            self.turns[moving + i] = *turn;
            self.tilted[moving + i] = self.is_bent(&things[moving + i]) || turn.now != Vec2::X || turn.spin != 0.0;
        }
        self.find_walkers(berries, things, rows);
    }

    fn any_slopes(&self) -> bool {
        !self.slopes.is_empty() || self.moving.iter().any(|t| t.now != Vec2::X || t.spin != 0.0)
    }

    /// Things that a script lets walk follow the ground up and down, and do not slide on slopes.
    /// If the script changed how fast they go up, they jump.
    fn find_walkers(&mut self, berries: &Berries, things: &[Thing], rows: &[(u32, u32)]) {
        self.stood.resize_with(self.bodies.len(), Vec::new);
        if !self.any_slopes() || !self.bodies.iter().any(|b| b.walks) {
            return;
        }
        for (row, place) in rows {
            let thing = &things[*place as usize];
            let i = thing.body as usize;
            let (body, row) = (&self.bodies[i], *row as usize);
            let Moves::Free { ground, .. } = body.moves else { continue };
            if !body.walks || body.turns.is_some() || thing.falls >= 0.0 {
                continue;
            }
            let table = berries.table(body.kind);
            let (slot, life) = table.name_of(row);
            let known = self.stood[i].get(slot).is_some_and(|s| s.life == life && s.speed == thing.speed.y);
            if known && table.column(ground)[row] == 1.0 {
                self.walks[*place as usize] = Some(u32::MAX);
                self.any_walk = true;
            }
        }
    }

    /// Takes care of two things that are near each other, if they need more than the short way.
    pub fn takes(&self, things: &[Thing], a: usize, b: usize, dt: f32, ties: &Ties, found: &mut Touching) -> bool {
        let (one, two) = (&things[a], &things[b]);
        let (i, j) = (one.body as usize, two.body as usize);
        if self.any_ignored && self.ignored[i * self.bodies.len() + j] {
            return true;
        }
        if !self.on {
            return false;
        }
        if ties.keep_apart(things, a, b) {
            return true;
        }
        if !self.tilted[a] && !self.tilted[b] {
            return false;
        }
        let (form_a, form_b) = (&self.forms[one.form as usize], &self.forms[two.form as usize]);
        let (x, y) = (&self.bodies[i], &self.bodies[j]);
        let way = (one.speed - two.speed) * dt;
        let spin = |place: usize, form: &Form| form.reach * (self.turns[place].spin.abs() * dt).min(2.0);
        let near = if b < self.walks.len() { ((form_a.reach + form_b.reach) * 0.05).clamp(0.5, 2.0) } else { 2.0 };
        let more = near + (one.falls - two.falls).abs() * dt * dt + spin(a, form_a) + spin(b, form_b);
        let (pose_a, pose_b) = (Pose { at: one.at, turn: self.turns[a].now }, Pose { at: two.at, turn: self.turns[b].now });
        // Whoever comes first can change, but then the way they slid is the same.
        let (low, high) = (self.numbers[a].min(self.numbers[b]) as u64, self.numbers[a].max(self.numbers[b]) as u64);
        let reach = [self.balls[one.form as usize], self.balls[two.form as usize]];
        if reach[0] > 0.0 && reach[1] > 0.0 && b < self.walks.len() && !self.any_walk {
            let from = one.at - two.at;
            let nearest = from + way * (-from.dot(way) / way.length_squared().max(1e-9)).clamp(0.0, 1.0);
            if nearest.length_squared() <= (reach[0] + reach[1] + 2.0 + (one.falls - two.falls).abs() * dt * dt).powi(2) {
                let name = high << 36 | low << 8;
                let slid = self.memory.get(name).unwrap_or(0.0);
                found.round.push(Round::new(a, b, reach, x.friction.min(y.friction), x.bounce.max(y.bounce), name, slid));
            }
            return true;
        }
        for (n, hull_a) in form_a.hulls.iter().enumerate() {
            for (m, hull_b) in form_b.hulls.iter().enumerate() {
                // Can these two parts meet in this frame?
                let from = pose_a.put(hull_a.middle) - pose_b.put(hull_b.middle);
                let nearest = from + way * (-from.dot(way) / way.length_squared().max(1e-9)).clamp(0.0, 1.0);
                if nearest.length_squared() > (hull_a.round + hull_b.round + more).powi(2) {
                    continue;
                }
                let part = if self.numbers[a] as u64 == low { n * 32 + m } else { m * 32 + n } as u64 & 255;
                let name = high << 36 | low << 8 | part;
                if let Some((half, apart)) = hull_a.boxes(pose_a, hull_b, pose_b) {
                    let long = way.length();
                    if apart > more + long {
                        continue;
                    }
                    let free = b < self.walks.len() && !self.any_walk && self.turns[a].light + self.turns[b].light > 0.0;
                    if free && long < 1.5 * hull_a.thin.min(hull_b.thin) {
                        let (friction, bounce) = (x.friction.min(y.friction), x.bounce.max(y.bounce));
                        // Those that are apart did not hold on to each other.
                        let touch = apart < ABOUT;
                        let slid = if touch { self.memory.get(name) } else { None };
                        found.boxes.add(&Pair { a, b, half, touch, friction, bounce, name, slid });
                        continue;
                    }
                }
                found.rough.push(Rough {
                    slid: self.memory.get(name),
                    new: false,
                    name,
                    a: a as u32,
                    b: b as u32,
                    forms: [one.form, two.form],
                    hulls: [n as u16, m as u16],
                    wall: b >= self.walks.len(),
                    friction: x.friction.min(y.friction),
                    bounce: x.bounce.max(y.bounce),
                    one_way: y.moves == Moves::Platform,
                    ready: false,
                    over: false,
                    gap: 0.0,
                    seen: (Vec2::INFINITY, 0.0, 0.0),
                    normal: Vec2::Y,
                    turned: 0.0,
                    count: 0,
                    spots: [Spot { a: Vec2::ZERO, b: Vec2::ZERO, gap: 0.0 }; 2],
                    push: 0.0,
                    came: 0.0,
                    middle: Spot { a: Vec2::ZERO, b: Vec2::ZERO, gap: 0.0 },
                });
            }
        }
        true
    }

    /// False if all things are upright and nobody ignores another.
    pub fn is_needed(&self) -> bool {
        self.on || self.any_ignored
    }

    /// The same, before everything has its place.
    pub fn needs_more(&self) -> bool {
        self.is_needed() || !self.slopes.is_empty() || self.moving.iter().any(|t| t.now != Vec2::X || t.spin != 0.0)
    }

    /// Keeps in mind how far things slid, for the next frame.
    pub fn remember(&mut self, quick: &[Quick], strips: &mut Strips) {
        let turns = &self.turns;
        let used = strips.used;
        let one = |all: &mut Touching| {
            let Touching { rough, round, slides, boxes, .. } = all;
            slides.resize_with(used, Vec::new);
            slides.iter_mut().for_each(Vec::clear);
            let rough = rough.iter().filter_map(|c| {
                let (a, b) = (&quick[c.a as usize], &quick[c.b as usize]);
                let arms = turns[c.a as usize].now.rotate(c.middle.a) - turns[c.b as usize].now.rotate(c.middle.b);
                Some((c.name, c.slid.filter(|_| c.push > 0.0)? + (a.at - b.at + arms).dot(c.normal.perp())))
            });
            let round = round.iter().filter_map(|c| {
                let (a, b) = (c.a as usize, c.b as usize);
                c.remember(quick[a].at - quick[b].at, [turns[a].far, turns[b].far])
            });
            for slide in round.chain(rough) {
                slides[list_of(slide.0, used)].push(slide);
            }
            for group in &boxes.groups {
                group.remember(quick, turns, |slide| slides[list_of(slide.0, used)].push(slide));
            }
        };
        each(&mut strips.strips[..used], |_, s| one(&mut s.touching));
        each(&mut strips.edges[..used], |_, e| [&mut e.near, &mut e.far].into_iter().for_each(one));
        let inside = strips.strips[..used].iter().map(|s| &s.touching.slides);
        let over = strips.edges[..used].iter().flat_map(|e| [&e.near.slides, &e.far.slides]);
        self.memory.fill(used, &inside.chain(over).collect::<Vec<_>>());
    }

    /// Where the x and y of a thing are, when the point it turns around is at `at`.
    pub fn origin(&self, thing: &Thing, place: usize, at: Vec2) -> Vec2 {
        if !self.on || !self.tilted[place] {
            return at;
        }
        let middle = self.forms[thing.form as usize].middle;
        if middle == Vec2::ZERO { at } else { at - self.turns[place].now.rotate(middle) }
    }

    /// Writes down which things that walk stood on the ground.
    pub fn keep_walkers(&mut self, berries: &Berries, things: &[Thing], quick: &[Quick], rows: &[(u32, u32)], ground: &[bool]) {
        if !self.any_slopes() || !self.bodies.iter().any(|b| b.walks) {
            return;
        }
        for (row, place) in rows {
            let (row, place) = (*row as usize, *place as usize);
            let i = things[place].body as usize;
            let body = &self.bodies[i];
            if body.walks && ground[place] {
                let (slot, life) = berries.table(body.kind).name_of(row);
                let stood = &mut self.stood[i];
                if stood.len() <= slot {
                    stood.resize(slot + 1, Stood { life: u32::MAX, speed: 0.0 });
                }
                stood[slot] = Stood { life, speed: quick[place].speed.y };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Test;
    use super::super::{Shape, Tie};
    use super::*;
    use crate::OWN;
    use crate::berries::{ANGLE, X, Y};

    const SPIN: usize = OWN + 3;

    /// A kind that can tip over and roll.
    fn turning(t: &mut Test, shape: Shape) -> usize {
        let i = t.free(shape);
        t.bodies[i].turns = Some(SPIN);
        i
    }

    fn slope(t: &mut Test, x: f32, y: f32, w: f32, h: f32, angle: f32) -> usize {
        let i = t.wall(x, y, w, h);
        t.set(i, ANGLE, 0, angle);
        i
    }

    fn square(half: f32) -> Shape {
        Shape::Box(Vec2::splat(half))
    }

    fn speed(t: &Test, body: usize, row: usize) -> f32 {
        Vec2::new(t.get(body, OWN, row), t.get(body, OWN + 1, row)).length()
    }

    #[test]
    fn a_box_on_its_corner_tips_over_and_lies_flat() {
        for angle in [20.0, 40.0, 70.0, -30.0] {
            let mut t = Test::new();
            let thing = turning(&mut t, square(20.0));
            t.wall(0.0, -20.0, 1000.0, 40.0);
            t.add(thing, 0.0, 40.0);
            t.set(thing, ANGLE, 0, angle);
            t.run(4.0);
            let (y, end) = (t.get(thing, Y, 0), t.get(thing, ANGLE, 0));
            let wrong = (end / 90.0 - (end / 90.0).round()).abs() * 90.0;
            assert!((y - 20.0).abs() < 0.2 && wrong < 0.3, "from {angle} it lies at {y}, turned {end}");
            assert!(speed(&t, thing, 0) < 1.0 && t.get(thing, SPIN, 0).abs() < 1.0);
            assert_eq!(t.get(thing, OWN + 2, 0), 1.0);
        }
    }

    #[test]
    fn boxes_deep_in_each_other_come_out_quickly_and_do_not_fly_away() {
        let mut t = Test::new();
        let thing = turning(&mut t, square(40.0));
        t.wall(0.0, -20.0, 2000.0, 40.0);
        t.add(thing, 0.0, 40.0);
        t.add(thing, 20.0, 40.0);
        t.run(0.25);
        let apart = |t: &Test| t.get(thing, X, 1) - t.get(thing, X, 0);
        assert!(apart(&t) > 70.0, "they are only {} apart", apart(&t));
        t.run(1.0);
        assert!((apart(&t) - 80.0).abs() < 1.0 && speed(&t, thing, 0) < 1.0, "{} apart, and {} fast", apart(&t), speed(&t, thing, 0));
    }

    #[test]
    fn things_can_be_bigger_and_slanted_one_by_one() {
        for turns in [false, true] {
            let mut t = Test::new();
            let thing = if turns { turning(&mut t, square(10.0)) } else { t.free(square(10.0)) };
            let floor = t.kind(square(50.0), Moves::Solid);
            let (scale, wide) = (t.stretches(thing), t.stretches(floor));
            // One wall of 1000 by 100, and one that is a ramp, slanted by 45 degrees.
            t.add(floor, 0.0, -50.0);
            t.set(floor, wide + 1, 0, 10.0);
            t.add(floor, 2000.0, -50.0);
            t.set(floor, wide + 3, 1, 45.0);
            t.add(thing, 480.0, 60.0);
            t.set(thing, scale, 0, 3.0);
            t.add(thing, -300.0, 60.0);
            // The left side of the slanted one leans over: at x = 1965 its top is not there yet.
            t.add(thing, 1965.0, 60.0);
            t.add(thing, 2060.0, 60.0);
            // This one is slanted itself, and lies on its flat side.
            t.add(thing, 100.0, 60.0);
            t.set(thing, scale + 3, 4, 20.0);
            t.run(2.0);
            let y = |i| t.get(thing, Y, i);
            assert!((y(0) - 30.0).abs() < 0.3 && (y(1) - 10.0).abs() < 0.3, "{turns} {} {}", y(0), y(1));
            assert!(y(2) < -100.0 && (y(3) - 10.0).abs() < 0.3, "{turns} {} {}", y(2), y(3));
            assert!((y(4) - 10.0).abs() < 0.3, "{turns} {}", y(4));
            // Growing while it stands lifts it up.
            for i in 0..60 {
                t.set(thing, scale, 1, 1.0 + i as f32 / 60.0);
                t.run(1.0 / 60.0);
            }
            assert!((t.get(thing, Y, 1) - 20.0).abs() < 1.0, "{turns} {}", t.get(thing, Y, 1));
            // The wall shrinks and lets go of it.
            t.set(floor, wide + 1, 0, 1.0);
            t.run(1.0);
            assert!(t.get(thing, Y, 1) < -100.0);
        }
    }

    #[test]
    fn turning_things_lie_on_every_tile_of_a_row() {
        let mut t = Test::new();
        let (thing, tile) = (turning(&mut t, square(20.0)), t.kind(square(20.0), Moves::Solid));
        (0..11).for_each(|i| t.add(tile, i as f32 * 40.0, 0.0));
        t.add(thing, 40.0, 60.0);
        t.add(thing, 330.0, 60.0);
        t.run(2.0);
        assert!([0, 1].iter().all(|i| (t.get(thing, Y, *i) - 40.0).abs() < 0.2), "{} {}", t.get(thing, Y, 0), t.get(thing, Y, 1));
    }

    #[test]
    fn a_box_that_hangs_over_an_edge_falls_off_turning() {
        let mut t = Test::new();
        let thing = turning(&mut t, Shape::Box(Vec2::new(40.0, 10.0)));
        t.wall(0.0, -20.0, 100.0, 40.0);
        t.add(thing, 40.0, 10.0);
        t.add(thing, -65.0, 10.0);
        t.run(1.0);
        assert!((t.get(thing, Y, 0) - 10.0).abs() < 0.2, "its middle is still over the wall");
        assert!(t.get(thing, Y, 1) < -100.0 && t.get(thing, ANGLE, 1) > 30.0);
    }

    #[test]
    fn balls_roll_down_slopes_and_do_not_slide() {
        let mut t = Test::new();
        let ball = turning(&mut t, Shape::Round(10.0));
        slope(&mut t, 0.0, 0.0, 2000.0, 20.0, -20.0);
        t.add(ball, 0.0, 22.0);
        t.run(1.0);
        // A ball that rolls gets two thirds of what one gets that slides.
        let wanted = 900.0 * 20.0f32.to_radians().sin() * 2.0 / 3.0;
        let v = speed(&t, ball, 0);
        assert!((v - wanted).abs() < wanted * 0.06, "{v}, not {wanted}");
        let round = -t.get(ball, SPIN, 0).to_radians() * 10.0;
        assert!((round - v).abs() < v * 0.05, "it goes {v} but rolls {round}");
    }

    #[test]
    fn a_ball_that_spins_takes_another_one_along() {
        let mut t = Test::new();
        let balls = turning(&mut t, Shape::Round(10.0));
        t.bodies[balls].moves = Moves::Free { speed: [OWN, OWN + 1], ground: OWN + 2, weight: 1.0, falls: 0.0 };
        // They fly into each other, and only the left one spins. Like two wheels, the other one then
        // turns the other way, and what goes up here goes down there.
        t.add(balls, -30.0, 0.0);
        t.add(balls, 30.0, 0.0);
        t.set(balls, OWN, 0, 100.0);
        t.set(balls, OWN, 1, -100.0);
        t.set(balls, SPIN, 0, 720.0);
        t.run(0.5);
        let get = |column, row| t.get(balls, column, row);
        assert!(get(SPIN, 1) < -10.0 && get(SPIN, 0) < 720.0, "spins {} and {}", get(SPIN, 0), get(SPIN, 1));
        let (up, down) = (get(OWN + 1, 1), get(OWN + 1, 0));
        assert!(up > 1.0 && (up + down).abs() < 0.1, "{up} and {down}");
        assert!(get(X, 1) - get(X, 0) > 19.0);
    }

    #[test]
    fn fast_balls_do_not_fly_through_each_other() {
        let mut t = Test::new();
        let balls = turning(&mut t, Shape::Round(4.0));
        t.bodies[balls].moves = Moves::Free { speed: [OWN, OWN + 1], ground: OWN + 2, weight: 1.0, falls: 0.0 };
        for i in 0..20 {
            let y = i as f32 * 500.0;
            t.add(balls, -300.0 - i as f32 * 3.0, y);
            t.add(balls, 0.0, y);
            t.set(balls, OWN, i * 2, 6000.0);
        }
        t.run(0.3);
        for i in 0..20 {
            assert!(t.get(balls, X, i * 2) < t.get(balls, X, i * 2 + 1), "ball {i} is through");
            assert!(t.get(balls, OWN, i * 2 + 1) > 1000.0);
        }
    }

    #[test]
    fn things_stand_on_slopes_or_slide_down() {
        // With a friction of 0.5 it holds up to 26 degrees.
        for (angle, holds) in [(10.0, true), (24.0, true), (-24.0, true), (32.0, false)] {
            for turns in [true, false] {
                for shape in [square(16.0), Shape::Capsule(Vec2::new(24.0, 10.0))] {
                    if !turns && shape != square(16.0) {
                        continue;
                    }
                    let mut t = Test::new();
                    let thing = if turns { turning(&mut t, shape) } else { t.free(shape) };
                    slope(&mut t, 0.0, 0.0, 3000.0, 20.0, angle);
                    t.add(thing, 0.0, 45.0);
                    t.set(thing, ANGLE, 0, if turns { angle } else { 0.0 });
                    t.run(1.5);
                    let at = Vec2::new(t.get(thing, X, 0), t.get(thing, Y, 0));
                    assert_eq!(t.get(thing, OWN + 2, 0), 1.0);
                    t.run(2.0);
                    let far = at.distance(Vec2::new(t.get(thing, X, 0), t.get(thing, Y, 0)));
                    assert_eq!(far < 0.2, holds, "{shape:?} on {angle}, turns: {turns}, went {far}");
                }
            }
        }
    }

    #[test]
    fn a_stack_of_turning_boxes_stands() {
        let mut t = Test::new();
        let thing = turning(&mut t, square(16.0));
        t.wall(0.0, -20.0, 400.0, 40.0);
        for i in 0..10 {
            t.add(thing, (i % 3) as f32, 16.0 + i as f32 * 33.0);
        }
        t.run(8.0);
        for i in 0..10 {
            let (x, y, angle) = (t.get(thing, X, i), t.get(thing, Y, i), t.get(thing, ANGLE, i));
            assert!(x.abs() < 5.0 && (y - 16.0 - i as f32 * 32.0).abs() < 4.0 && angle.abs() < 2.0, "box {i} is at {x}, {y}, turned {angle}");
        }
    }

    #[test]
    fn a_full_box_of_turning_things_comes_to_rest_inside() {
        let mut t = Test::new();
        let kinds = [
            turning(&mut t, Shape::Round(7.0)),
            turning(&mut t, Shape::Box(Vec2::new(10.0, 5.0))),
            turning(&mut t, Shape::Capsule(Vec2::new(4.0, 9.0))),
            turning(&mut t, square(6.0)),
            t.free(square(6.0)),
        ];
        let corners = [(-9.0, -6.0), (9.0, -6.0), (0.0, 10.0)].map(|c| Vec2::new(c.0, c.1));
        t.bodies[kinds[3]].parts = vec![corners.to_vec()];
        t.wall(0.0, -110.0, 400.0, 20.0);
        t.wall(-110.0, 0.0, 20.0, 2000.0);
        t.wall(110.0, 0.0, 20.0, 2000.0);
        for i in 0..200 {
            t.add(kinds[i % 5], (i % 11) as f32 * 16.0 - 80.0, i as f32 * 5.0 - 80.0);
        }
        t.run(10.0);
        let mut fast = 0;
        for body in kinds {
            for i in 0..40 {
                let p = Vec2::new(t.get(body, X, i), t.get(body, Y, i));
                assert!(p.x.abs() < 98.0 && p.y > -98.0 && p.y < 300.0, "{p} is outside");
                assert!(speed(&t, body, i) < 60.0, "{body} {i} still moves with {}", speed(&t, body, i));
                fast += (speed(&t, body, i) > 15.0) as u32;
            }
        }
        // Deep piles still tremble a little.
        assert!(fast < 20, "{fast} still move");
    }

    #[test]
    fn fast_turning_things_do_not_fly_through_thin_slopes() {
        for shape in [square(8.0), Shape::Round(6.0), Shape::Capsule(Vec2::new(4.0, 9.0))] {
            for speed in [500.0, 5_000.0, 20_000.0] {
                for turns in [true, false] {
                    let mut t = Test::new();
                    let thing = if turns { turning(&mut t, shape) } else { t.free(shape) };
                    slope(&mut t, 300.0, 0.0, 4.0, 40_000.0, 10.0);
                    t.add(thing, 0.0, 0.0);
                    t.set(thing, OWN, 0, speed);
                    t.run(0.5);
                    let (x, y) = (t.get(thing, X, 0), t.get(thing, Y, 0));
                    let wall = 300.0 - y * 10.0f32.to_radians().tan();
                    assert!(x < wall, "{shape:?} with speed {speed} is at {x}, {y}");
                }
            }
        }
        // But past the end of one, nothing is in the way.
        let mut t = Test::new();
        let ball = turning(&mut t, Shape::Round(6.0));
        slope(&mut t, 300.0, 0.0, 4.0, 200.0, 45.0);
        t.add(ball, 0.0, 95.0);
        t.set(ball, OWN, 0, 5_000.0);
        t.run(0.1);
        assert!(t.get(ball, X, 0) > 400.0);
    }

    /// Walks over a hill with a flat top, like a player that a script moves.
    #[test]
    fn something_that_walks_follows_slopes() {
        for shape in [Shape::Capsule(Vec2::new(15.0, 30.0)), Shape::Box(Vec2::new(12.0, 25.0))] {
            for friction in [0.0, 0.5] {
                let mut t = Test::new();
                let player = t.free(shape);
                (t.bodies[player].walks, t.bodies[player].friction) = (true, friction);
                let half = shape.half();
                t.wall(-300.0, -20.0, 600.0, 40.0);
                t.wall(300.0, 80.0, 200.0, 40.0);
                t.wall(900.0, -20.0, 600.0, 40.0);
                // From 0, 0 up to 200, 100 and down again to 600, 0 less steep.
                let hill = |from: Vec2, to: Vec2| {
                    let way = to - from;
                    let at = (from + to) * 0.5 + way.perp().normalize() * -10.0;
                    (at.x, at.y, way.length(), way.to_angle().to_degrees())
                };
                for (from, to) in [((0.0, 0.0), (200.0, 100.0)), ((400.0, 100.0), (600.0, 0.0))] {
                    let (x, y, w, a) = hill(from.into(), to.into());
                    slope(&mut t, x, y, w, 20.0, a);
                }
                t.add(player, -100.0, half.y + 1.0);
                t.run(0.5);
                let mut off = 0;
                let mut highest = 0.0f32;
                for frame in 0..240 {
                    // It stands still for a while on the way up.
                    let stop = (60..120).contains(&frame);
                    t.set(player, OWN, 0, if stop { 0.0 } else { 200.0 });
                    let before = t.get(player, X, 0);
                    t.run(1.0 / 60.0);
                    if stop && frame > 60 {
                        assert!((t.get(player, X, 0) - before).abs() < 0.01, "{shape:?} {friction} {frame}: it slides down by {}", t.get(player, X, 0) - before);
                        assert!(t.get(player, X, 0) > 60.0);
                    }
                    off += (t.get(player, OWN + 2, 0) == 0.0) as u32;
                    highest = highest.max(t.get(player, Y, 0));
                }
                let (x, y) = (t.get(player, X, 0), t.get(player, Y, 0));
                assert!(x > 460.0 && x < 520.0, "{shape:?} came to {x}");
                assert!(off <= 1, "{shape:?} was in the air for {off} frames");
                assert!(highest < 100.0 + half.y + 1.5, "it was at {highest}");
                let ground = 100.0 - (x - 400.0) * 0.5 + half.y;
                assert!(y > ground && y < ground + 9.0, "at {x} it is {y} high");
                // Jumping still works there.
                t.set(player, OWN + 1, 0, 400.0);
                t.run(0.1);
                assert!(t.get(player, OWN + 2, 0) == 0.0 && t.get(player, Y, 0) > y + 20.0);
            }
        }
    }

    #[test]
    fn walls_that_turn_push_things_away() {
        let mut t = Test::new();
        let ball = t.free(Shape::Round(8.0));
        let blade = slope(&mut t, 0.0, 0.0, 200.0, 10.0, 0.0);
        t.add(ball, 60.0, 13.5);
        t.run(0.2);
        for i in 0..20 {
            t.set(blade, ANGLE, 0, i as f32 * 3.0);
            t.run(1.0 / 60.0);
        }
        let at = Vec2::new(t.get(ball, X, 0), t.get(ball, Y, 0));
        assert!(at.y > 60.0, "it was thrown to {at}");
    }

    #[test]
    fn kinds_can_ignore_each_other() {
        for turns in [false, true] {
            let mut t = Test::new();
            let ghost = if turns { turning(&mut t, square(10.0)) } else { t.free(square(10.0)) };
            let crate_ = t.free(square(10.0));
            let floor = t.wall(0.0, -20.0, 400.0, 40.0);
            let shelf = t.wall(0.0, 50.0, 400.0, 10.0);
            t.bodies[ghost].ignores = vec![t.bodies[crate_].kind, t.bodies[shelf].kind];
            t.add(crate_, 0.0, 10.0);
            t.add(ghost, 0.0, 90.0);
            t.run(2.0);
            assert!((t.get(ghost, Y, 0) - 10.0).abs() < 0.2, "it is at {}", t.get(ghost, Y, 0));
            assert!((t.get(crate_, X, 0)).abs() < 0.01);
            let floor = t.bodies[floor].kind;
            t.bodies[ghost].ignores.push(floor);
            t.run(1.0);
            assert!(t.get(ghost, Y, 0) < -100.0, "now it goes through the floor");
        }
    }

    fn tie(t: &mut Test, a: (usize, usize), b: (usize, usize), how: Tie, long: Option<f32>, at: Option<Vec2>) {
        let name = |e: (usize, usize)| t.berries.name(t.bodies[e.0].kind, e.1).unwrap();
        let (a, b) = (name(a), name(b));
        t.berries.tie(a, b, how, long, at);
    }

    fn place(t: &Test, body: usize, row: usize) -> Vec2 {
        Vec2::new(t.get(body, X, row), t.get(body, Y, row))
    }

    #[test]
    fn ropes_rods_and_springs_keep_their_length() {
        for turns in [false, true] {
            for (how, low, high) in [(Tie::Rope, 99.0, 101.0), (Tie::Rod, 99.0, 101.0), (Tie::Spring(1.0), 105.0, 115.0)] {
                let mut t = Test::new();
                let lamp = if turns { turning(&mut t, square(8.0)) } else { t.free(square(8.0)) };
                let hook = t.wall(0.0, 0.0, 10.0, 10.0);
                t.add(lamp, 60.0, 0.0);
                tie(&mut t, (lamp, 0), (hook, 0), how, Some(100.0), None);
                t.run(0.05);
                let near = place(&t, lamp, 0).length();
                assert!(if how == Tie::Rope { near < 62.0 } else { near > 62.0 }, "{how:?}: {near}");
                let mut longest = 0.0f32;
                for _ in 0..600 {
                    t.run(1.0 / 60.0);
                    longest = longest.max(place(&t, lamp, 0).length());
                }
                assert!(how != Tie::Rope || longest < 101.0, "{longest}");
                for _ in 0..2400 {
                    t.run(1.0 / 60.0);
                    // Slow it down, so it hangs still.
                    for c in [OWN, OWN + 1] {
                        let v = t.get(lamp, c, 0) * 0.98;
                        t.set(lamp, c, 0, v);
                    }
                }
                let at = place(&t, lamp, 0);
                assert!((low..high).contains(&at.length()) && at.y < -90.0, "{how:?} hangs at {at}");
                // Without the hook it falls.
                let gone = t.berries.name(t.bodies[hook].kind, 0).unwrap();
                t.berries.remove(gone);
                t.berries.tidy();
                t.run(0.5);
                assert!(place(&t, lamp, 0).y < -180.0);
                assert_eq!(t.berries.ties().count(), 0);
            }
        }
    }

    #[test]
    fn a_bridge_of_planks_hangs_together() {
        let mut t = Test::new();
        let plank = turning(&mut t, Shape::Box(Vec2::new(20.0, 4.0)));
        let post = t.kind(square(5.0), Moves::Solid);
        t.add(post, -200.0, 0.0);
        t.add(post, 200.0, 0.0);
        for i in 0..10 {
            t.add(plank, -180.0 + i as f32 * 40.0, 0.0);
        }
        for i in 1..10 {
            tie(&mut t, (plank, i), (plank, i - 1), Tie::Hinge, None, None);
        }
        tie(&mut t, (plank, 0), (post, 0), Tie::Hinge, None, Some(Vec2::new(-200.0, 0.0)));
        tie(&mut t, (plank, 9), (post, 1), Tie::Hinge, None, Some(Vec2::new(200.0, 0.0)));
        let ball = t.free(Shape::Round(10.0));
        t.add(ball, 0.0, 60.0);
        t.run(6.0);
        for i in 1..10 {
            let far = place(&t, plank, i).distance(place(&t, plank, i - 1));
            assert!(far < 40.6 && far > 30.0, "{i} is {far} from the one before");
        }
        let y = place(&t, plank, 5).y;
        assert!(y < 0.0 && y > -45.0, "the bridge hangs at {y}");
        assert!(place(&t, ball, 0).y > y, "the ball lies on it");
    }

    #[test]
    fn a_motor_drives_a_car_and_holds_it_when_it_stops() {
        let mut t = Test::new();
        let car = turning(&mut t, Shape::Box(Vec2::new(40.0, 10.0)));
        let wheel = turning(&mut t, Shape::Round(12.0));
        // Two values that nothing else needs: the wheel has more columns than a car.
        let (speed_at, power_at) = (SPIN + 1, SPIN + 2);
        t.bodies[wheel].motor = Some([speed_at, power_at]);
        t.wall(0.0, -20.0, 4000.0, 40.0);
        t.add(car, 0.0, 30.0);
        for (row, x) in [-28.0, 28.0].into_iter().enumerate() {
            t.add(wheel, x, 18.0);
            tie(&mut t, (wheel, row), (car, 0), Tie::Hinge, None, Some(Vec2::new(x, 18.0)));
            t.set(wheel, speed_at, row, -600.0);
            t.set(wheel, power_at, row, 1.0);
        }
        t.run(3.0);
        let v = t.get(car, OWN, 0);
        assert!((v - 125.7).abs() < 8.0, "it drives with {v}");
        assert!(t.get(car, ANGLE, 0).abs() < 8.0, "and stays on its wheels: {}", t.get(car, ANGLE, 0));
        (0..2).for_each(|row| t.set(wheel, speed_at, row, 0.0));
        t.run(1.0);
        assert!(t.get(car, OWN, 0).abs() < 3.0, "it stops: {}", t.get(car, OWN, 0));
        // Without power it only rolls.
        (0..2).for_each(|row| (t.set(wheel, power_at, row, 0.0), t.set(wheel, speed_at, row, -600.0)).1);
        t.run(1.0);
        assert!(t.get(car, OWN, 0).abs() < 3.0);
    }

    #[test]
    fn a_hinge_turns_only_so_far() {
        let mut t = Test::new();
        let door = turning(&mut t, Shape::Box(Vec2::new(30.0, 4.0)));
        let post = t.wall(0.0, 0.0, 4.0, 4.0);
        t.add(door, 30.0, 0.0);
        tie(&mut t, (door, 0), (post, 0), Tie::Hinge, None, Some(Vec2::ZERO));
        let names = [door, post].map(|k| t.berries.name(t.bodies[k].kind, 0).unwrap());
        t.berries.dress_tie(names[0], names[1], Tie::Hinge, f32::INFINITY, None, Some([-40.0, 20.0]));
        t.run(3.0);
        assert!((t.get(door, ANGLE, 0) + 40.0).abs() < 2.0, "{}", t.get(door, ANGLE, 0));
        t.set(door, SPIN, 0, 900.0);
        for _ in 0..40 {
            t.run(1.0 / 60.0);
            assert!((-45.0..26.0).contains(&t.get(door, ANGLE, 0)), "{}", t.get(door, ANGLE, 0));
        }
    }

    #[test]
    fn something_slides_only_along_its_rail() {
        for turns in [false, true] {
            let mut t = Test::new();
            let cart = if turns { turning(&mut t, square(10.0)) } else { t.free(square(10.0)) };
            let rail = t.wall(0.0, 0.0, 400.0, 6.0);
            t.add(cart, 0.0, 30.0);
            tie(&mut t, (cart, 0), (rail, 0), Tie::Slide(-30.0), None, None);
            let at = place(&t, cart, 0);
            let names = [cart, rail].map(|k| t.berries.name(t.bodies[k].kind, 0).unwrap());
            t.berries.dress_tie(names[0], names[1], Tie::Slide(-30.0), f32::INFINITY, None, Some([-10.0, 100.0]));
            t.run(0.3);
            let way = place(&t, cart, 0) - at;
            assert!(way.x > 5.0 && (way.y / way.x + 0.577).abs() < 0.02, "down the line: {way}");
            t.run(3.0);
            let way = place(&t, cart, 0) - at;
            assert!((way.length() - 100.0).abs() < 1.0, "and not farther than its end: {way}");
            assert!(t.get(cart, ANGLE, 0).abs() < 2.0);
        }
    }

    #[test]
    fn a_rope_breaks_when_it_carries_too_much() {
        for (breaks, holds) in [(2.0, true), (0.5, false)] {
            let mut t = Test::new();
            let lamp = t.free(square(8.0));
            let hook = t.wall(0.0, 0.0, 10.0, 10.0);
            t.add(lamp, 0.0, -100.0);
            tie(&mut t, (lamp, 0), (hook, 0), Tie::Rope, None, None);
            let names = [lamp, hook].map(|k| t.berries.name(t.bodies[k].kind, 0).unwrap());
            t.berries.dress_tie(names[0], names[1], Tie::Rope, breaks * 900.0, Some(([1, 2, 3, 255], 4.0)), None);
            assert_eq!(t.berries.seen_ties().count(), 1);
            t.run(2.0);
            assert_eq!(t.berries.ties().count() == 1, holds, "{breaks}");
            assert_eq!(place(&t, lamp, 0).y > -110.0, holds);
        }
        // Something that falls into the rope pulls much harder than something that hangs.
        let mut t = Test::new();
        let lamp = t.free(square(8.0));
        let hook = t.wall(0.0, 0.0, 10.0, 10.0);
        t.add(lamp, 9.0, 150.0);
        tie(&mut t, (lamp, 0), (hook, 0), Tie::Rope, Some(160.0), None);
        let through = t.bodies[hook].kind;
        t.bodies[lamp].ignores.push(through);
        let names = [lamp, hook].map(|k| t.berries.name(t.bodies[k].kind, 0).unwrap());
        t.berries.dress_tie(names[0], names[1], Tie::Rope, 3.0 * 900.0, None, None);
        t.run(2.0);
        assert_eq!(t.berries.ties().count(), 0);
    }

    #[test]
    fn wheels_carry_a_car() {
        let mut t = Test::new();
        let car = turning(&mut t, Shape::Box(Vec2::new(40.0, 10.0)));
        let wheel = turning(&mut t, Shape::Round(12.0));
        t.wall(0.0, -20.0, 4000.0, 40.0);
        t.add(car, 0.0, 30.0);
        for x in [-28.0, 28.0] {
            t.add(wheel, x, 18.0);
            tie(&mut t, (wheel, (x > 0.0) as usize), (car, 0), Tie::Hinge, None, Some(Vec2::new(x, 18.0)));
        }
        t.run(1.0);
        assert!((t.get(car, Y, 0) - 24.0).abs() < 1.0 && t.get(car, ANGLE, 0).abs() < 1.0, "{} {}", t.get(car, Y, 0), t.get(car, ANGLE, 0));
        for _ in 0..120 {
            t.set(wheel, SPIN, 0, -600.0);
            t.set(wheel, SPIN, 1, -600.0);
            t.run(1.0 / 60.0);
        }
        // 600 degrees each second, with 12 from the middle to the ground.
        let v = t.get(car, OWN, 0);
        assert!((v - 125.7).abs() < 8.0, "it drives with {v}");
    }

    #[test]
    fn free_shapes_lie_on_their_sides() {
        let mut t = Test::new();
        let thing = turning(&mut t, square(1.0));
        t.bodies[thing].parts = vec![[(-20.0, -20.0), (20.0, -20.0), (0.0, 30.0)].map(|c| Vec2::new(c.0, c.1)).to_vec()];
        t.wall(0.0, -20.0, 1000.0, 40.0);
        t.add(thing, 0.0, 40.0);
        t.set(thing, ANGLE, 0, 8.0);
        t.run(3.0);
        assert!((t.get(thing, Y, 0) - 20.0).abs() < 0.2, "it lies at {}", t.get(thing, Y, 0));
        assert!(t.get(thing, ANGLE, 0).abs() < 0.3);
    }

    #[test]
    fn broken_numbers_and_strange_games_do_not_crash_it() {
        let mut t = Test::new();
        let thing = turning(&mut t, square(8.0));
        let floor = slope(&mut t, 0.0, -20.0, 400.0, 40.0, 5.0);
        for i in 0..6 {
            t.add(thing, i as f32 * 20.0, 30.0);
        }
        t.add(thing, 0.0, 30.0);
        t.add(thing, 0.0, 30.0);
        t.set(thing, ANGLE, 0, f32::NAN);
        t.set(thing, SPIN, 1, f32::INFINITY);
        t.set(thing, SPIN, 2, 1.0e9);
        t.set(thing, X, 3, f32::NAN);
        tie(&mut t, (thing, 3), (thing, 4), Tie::Rope, Some(10.0), None);
        tie(&mut t, (thing, 5), (floor, 0), Tie::Hinge, None, Some(Vec2::new(1.0e20, 0.0)));
        tie(&mut t, (thing, 6), (thing, 7), Tie::Rod, Some(0.0), None);
        t.run(1.0);
        t.set(floor, ANGLE, 0, f32::NAN);
        t.run(1.0);
        assert!(t.get(thing, Y, 4).is_finite());
    }
}
