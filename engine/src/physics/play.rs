//! Plays the small steps of one frame, on all cores if there are many things.
//!
//! The things are cut into parts. What touches inside of a part is worked out by whoever is free.
//! What touches over the edge of two parts next to each other comes before that: first over every
//! second edge at the same time, then over the others. So no two cores ever change the same thing,
//! and everything happens the same way again on every computer.

use super::boxes::{Boxes, Group, Things, Work, do_all};
use super::round::Round;
use super::turning::{Rough, Slides, Turn};
use super::*;
use crate::cores::each;

/// Things that are near each other in this frame.
#[derive(Default)]
pub(super) struct Touching {
    pub contacts: Vec<Contact>,
    /// Those that need more than the short way for upright things.
    pub rough: Vec<Rough>,
    /// From here on, one of the two in `rough` is a wall.
    pub walls_from: usize,
    /// Free balls that can roll.
    pub round: Vec<Round>,
    /// Free boxes that can tip over, and move little against each other.
    pub boxes: Boxes,
    /// How far they all slid, for the next frame.
    pub slides: Slides,
}

impl Touching {
    pub fn clear(&mut self) {
        self.contacts.clear();
        self.rough.clear();
        self.round.clear();
        self.boxes.clear();
        self.walls_from = 0;
    }

    fn is_empty(&self) -> bool {
        self.contacts.is_empty() && self.rough.is_empty() && self.round.is_empty() && self.boxes.is_empty()
    }
}

/// What touches over the edge of a part: things of the next part, and of those after that.
#[derive(Default)]
pub(super) struct Edge {
    pub near: Touching,
    pub far: Touching,
}

/// Everything about a thing that changes while it is played.
pub(super) struct One<'a> {
    pub quick: &'a mut Quick,
    pub turn: &'a mut Turn,
    pub ground: &'a mut bool,
    /// See [`Turning::walks`].
    pub walks: &'a mut Option<u32>,
}

/// All walls. They push others, but nothing changes them.
#[derive(Clone, Copy)]
struct Walls<'a> {
    /// The place of the first one.
    first: usize,
    quick: &'a [Quick],
    turns: &'a [Turn],
}

/// Some of the things that move freely, and what touches them.
struct Part<'a> {
    first: usize,
    quick: &'a mut [Quick],
    ground: &'a mut [bool],
    /// These two are empty if all things are upright.
    turns: &'a mut [Turn],
    walks: &'a mut [Option<u32>],
    contacts: &'a mut [Contact],
    rough: &'a mut [Rough],
    round: &'a mut [Round],
    groups: &'a mut [Group],
    walls_from: usize,
}

/// Two different things at once.
fn pair<'a>(quick: &'a mut [Quick], turns: &'a mut [Turn], ground: &'a mut [bool], walks: &'a mut [Option<u32>], both: [usize; 2]) -> (One<'a>, One<'a>) {
    let expect = "different things";
    let [qa, qb] = quick.get_disjoint_mut(both).expect(expect);
    let [ta, tb] = turns.get_disjoint_mut(both).expect(expect);
    let [ga, gb] = ground.get_disjoint_mut(both).expect(expect);
    let [wa, wb] = walks.get_disjoint_mut(both).expect(expect);
    (One { quick: qa, turn: ta, ground: ga, walks: wa }, One { quick: qb, turn: tb, ground: gb, walks: wb })
}

/// Takes the first ones off a list, or all if there are not so many.
fn take<'a, T>(all: &mut &'a mut [T], many: usize) -> &'a mut [T] {
    let many = many.min(all.len());
    let (mine, rest) = std::mem::take(all).split_at_mut(many);
    *all = rest;
    mine
}

impl Part<'_> {
    fn one(&mut self, place: usize) -> One<'_> {
        let i = place - self.first;
        One { quick: &mut self.quick[i], turn: &mut self.turns[i], ground: &mut self.ground[i], walks: &mut self.walks[i] }
    }

    /// Calls `f` for each contact of upright things.
    fn upright(&mut self, walls: Walls, f: impl Fn(&mut Contact, &mut Quick, &mut Quick, &mut [bool], usize)) {
        for c in &mut *self.contacts {
            let (a, b) = (c.a as usize, c.b as usize);
            if b >= walls.first {
                f(c, &mut self.quick[a - self.first], &mut walls.quick[b - walls.first].clone(), self.ground, self.first);
            } else {
                let (a, b) = two(self.quick, (a - self.first) as u32, (b - self.first) as u32);
                f(c, a, b, self.ground, self.first);
            }
        }
    }

    /// Calls `f` for the contacts of all others: those between free things, or those with walls.
    fn rough(&mut self, with_walls: bool, walls: Walls, f: impl Fn(&mut Rough, One, One)) {
        let (free, others) = self.rough.split_at_mut(self.walls_from);
        for c in if with_walls { others } else { free } {
            let (a, b) = (c.a as usize - self.first, c.b as usize);
            if with_walls {
                let (mut quick, mut turn) = (walls.quick[b - walls.first], walls.turns[b - walls.first]);
                let wall = One { quick: &mut quick, turn: &mut turn, ground: &mut false, walks: &mut None };
                let one = One { quick: &mut self.quick[a], turn: &mut self.turns[a], ground: &mut self.ground[a], walks: &mut self.walks[a] };
                one.turn.settle();
                f(c, one, wall);
            } else {
                let (one, two) = pair(self.quick, self.turns, self.ground, self.walks, [a, b - self.first]);
                one.turn.settle();
                two.turn.settle();
                f(c, one, two);
            }
        }
    }

    /// The same for boxes that can tip over.
    fn boxes(&mut self, what: Work, h: f32) {
        let groups = std::mem::take(&mut self.groups);
        do_all(groups, self, what, h);
        self.groups = groups;
    }

    /// Calls `f` for all balls that touch each other.
    fn round(&mut self, f: impl Fn(&mut Round, One, One)) {
        for c in &mut *self.round {
            let both = [c.a as usize - self.first, c.b as usize - self.first];
            let (one, two) = pair(self.quick, self.turns, self.ground, self.walks, both);
            f(c, one, two);
        }
    }

    /// Notices which things that walk are held by something upright.
    fn held(&mut self, step: u32) {
        for c in self.contacts.iter().filter(|c| c.push > 0.0 && c.normal.y.abs() > 0.5) {
            let (upper, lower) = if c.normal.y > 0.0 { (c.a, c.b) } else { (c.b, c.a) };
            if let Some(Some(when)) = self.walks.get_mut((upper as usize).wrapping_sub(self.first)) {
                *when = step;
            }
            // Something is above it. Between that and a slope there may be no room.
            if let Some(walks) = self.walks.get_mut((lower as usize).wrapping_sub(self.first)) {
                *walks = None;
            }
        }
    }
}

impl Things for Part<'_> {
    fn thing(&mut self, place: u32) -> (&mut Quick, &mut Turn) {
        let i = place as usize - self.first;
        (&mut self.quick[i], &mut self.turns[i])
    }
}

impl Things for [Part<'_>] {
    fn thing(&mut self, place: u32) -> (&mut Quick, &mut Turn) {
        let n = find(self, place);
        self[n].thing(place)
    }
}

/// Which part this thing belongs to.
fn find(parts: &[Part], place: u32) -> usize {
    parts.partition_point(|p| p.first <= place as usize) - 1
}

/// Calls `f`, `g` or `r` for all that touches over the edges of these parts.
fn over(
    parts: &mut [Part],
    all: &mut Touching,
    r: impl Fn(&mut Round, One, One),
    g: impl Fn(&mut Rough, One, One),
    f: impl Fn(&mut Contact, &mut Quick, &mut Quick),
) {
    let expect = "different parts";
    for c in &mut all.contacts {
        let (i, j) = (find(parts, c.a), find(parts, c.b));
        let [one, other] = parts.get_disjoint_mut([i, j]).expect(expect);
        f(c, &mut one.quick[c.a as usize - one.first], &mut other.quick[c.b as usize - other.first]);
    }
    for c in &mut all.rough {
        let (i, j) = (find(parts, c.a), find(parts, c.b));
        let [one, other] = parts.get_disjoint_mut([i, j]).expect(expect);
        let (one, two) = (one.one(c.a as usize), other.one(c.b as usize));
        one.turn.settle();
        two.turn.settle();
        g(c, one, two);
    }
    for c in &mut all.round {
        let (i, j) = (find(parts, c.a), find(parts, c.b));
        let [one, other] = parts.get_disjoint_mut([i, j]).expect(expect);
        r(c, one.one(c.a as usize), other.one(c.b as usize));
    }
}

/// Calls `f` for every edge, with the parts that it needs.
fn edges(parts: &mut [Part], edges: &mut [Edge], f: impl Fn(&mut [Part], &mut Touching) + Sync) {
    if parts.len() < 2 {
        return;
    }
    for odd in [0, 1] {
        let pairs = parts[odd..].chunks_exact_mut(2).zip(edges[odd..].iter_mut().step_by(2));
        let mut pairs: Vec<_> = pairs.filter(|p| !p.1.near.is_empty()).collect();
        each(&mut pairs, |_, (parts, edge)| f(parts, &mut edge.near));
    }
    edges.iter_mut().filter(|e| !e.far.is_empty()).for_each(|e| f(parts, &mut e.far));
}

/// All lists of things, before they are cut into parts.
struct Lists<'a> {
    quick: &'a mut [Quick],
    ground: &'a mut [bool],
    turns: &'a mut [Turn],
    walks: &'a mut [Option<u32>],
}

impl Lists<'_> {
    fn cut<'a>(&'a mut self, strips: &'a mut [strips::Strip], free: usize) -> (Vec<Part<'a>>, Walls<'a>) {
        let (mut quick, quick_walls) = self.quick.split_at_mut(free);
        let (mut turns, turned_walls) = self.turns.split_at_mut(free.min(self.turns.len()));
        let (mut ground, mut walks) = (&mut *self.ground, &mut *self.walks);
        let mut first = 0;
        let parts = strips.iter_mut().map(|s| {
            let part = Part {
                first,
                quick: take(&mut quick, s.many),
                ground: take(&mut ground, s.many),
                turns: take(&mut turns, s.many),
                walks: take(&mut walks, s.many),
                contacts: &mut s.touching.contacts,
                rough: &mut s.touching.rough,
                round: &mut s.touching.round,
                groups: &mut s.touching.boxes.groups,
                walls_from: s.touching.walls_from,
            };
            first += s.many;
            part
        });
        (parts.collect(), Walls { first: free, quick: quick_walls, turns: turned_walls })
    }
}

impl Physics {
    /// Plays the small steps of one frame.
    pub(super) fn play(&mut self, berries: &Berries, bodies: &[Body], dt: f32) {
        let free = self.rows.len();
        // Walls that stand still need nothing.
        let moving = self.things.len() - self.moving.len();
        let (turning, ties) = (&mut self.turning, &mut self.ties);
        let tied = !ties.knots.is_empty();
        if tied {
            let middle: Vec<Vec2> = self.things[..free].iter().map(|t| turning.form(t.form as usize).middle).collect();
            ties.place(berries, bodies, &self.starts, &self.rows, |i| middle[i], &mut self.things, &mut turning.turns, dt);
        }
        self.quick.clear();
        self.quick.extend(self.things.iter().map(Quick::new));
        self.ground.clear();
        self.ground.resize(free, false);

        let (steps, h) = small_steps(dt);
        let strips = &mut self.strips.strips[..self.strips.used];
        let between = &mut self.strips.edges[..self.strips.used];
        // What only things need that turn, walk or lie on slopes is empty if there are none.
        let walking = turning.on && turning.any_walk;
        let (turns, walks) = if turning.on { (&mut turning.turns[..], &mut turning.walks[..]) } else { Default::default() };
        let mut lists = Lists { quick: &mut self.quick, ground: &mut self.ground, turns, walks };
        let forms = &turning.forms[..];

        // Whatever the last small step left over: jumping back and friction.
        let finish = |part: &mut Part, walls: Walls| {
            part.upright(walls, |c, a, b, ground, first| c.rub(a, b, ground, first, h));
            if walking {
                for (t, walks) in part.quick.iter_mut().zip(&*part.walks) {
                    // The ground lifts it, and does not throw it up.
                    if walks.is_some() {
                        t.speed.y = t.speed.y.min(0.0);
                    }
                }
            }
            part.round(|c, a, b| c.jump_back(a, b, h));
            part.boxes(Work::JumpBack, h);
            [false, true].into_iter().for_each(|w| part.rough(w, walls, |c, a, b| c.jump_back(a, b, h)));
        };
        {
            let (mut parts, _) = lists.cut(strips, free);
            edges(&mut parts, between, |parts, all| {
                over(parts, all, |c, a, b| c.put_outside(a, b), |c, a, b| c.put_outside(a, b, forms, h), |c, a, b| c.put_outside(a, b));
                do_all(&mut all.boxes.groups, parts, Work::PutOutside, h);
            });
        }
        for step in 0..steps {
            {
                let (mut parts, walls) = lists.cut(strips, free);
                each(&mut parts, |_, part| {
                    if step == 0 {
                        part.upright(walls, |c, a, b, _, _| c.put_outside(a, b));
                        part.round(|c, a, b| c.put_outside(a, b));
                        part.boxes(Work::PutOutside, h);
                        [false, true].into_iter().for_each(|w| part.rough(w, walls, |c, a, b| c.put_outside(a, b, forms, h)));
                    } else {
                        finish(part, walls);
                    }
                    part.quick.iter_mut().for_each(|t| t.move_on(h));
                    part.turns.iter_mut().for_each(|t| t.move_on(h));
                });
            }
            lists.quick[moving..].iter_mut().for_each(|t| t.move_on(h));
            if !lists.turns.is_empty() {
                lists.turns[moving..].iter_mut().for_each(|t| t.move_on(h));
            }
            if tied {
                ties.pull(lists.quick, lists.turns, h);
            }
            let (mut parts, walls) = lists.cut(strips, free);
            edges(&mut parts, between, |parts, all| {
                over(parts, all, |c, a, b| c.push(a, b, h), |c, a, b| c.push(a, b, forms, step, h), |c, a, b| c.press(a, b, h));
                do_all(&mut all.boxes.groups, parts, Work::Push, h);
                for c in all.contacts.iter().filter(|c| walking && c.push > 0.0 && c.normal.y.abs() > 0.5) {
                    let (upper, lower) = if c.normal.y > 0.0 { (c.a, c.b) } else { (c.b, c.a) };
                    if let Some(when) = parts[find(parts, upper)].one(upper as usize).walks {
                        *when = step;
                    }
                    *parts[find(parts, lower)].one(lower as usize).walks = None;
                }
            });
            each(&mut parts, |_, part| {
                part.round(|c, a, b| c.push(a, b, h));
                part.boxes(Work::Push, h);
                part.rough(false, walls, |c, a, b| c.push(a, b, forms, step, h));
                part.upright(walls, |c, a, b, _, _| c.press(a, b, h));
                if walking {
                    part.held(step);
                }
                // Walls come last, so nothing ever ends up inside one.
                part.rough(true, walls, |c, a, b| c.push(a, b, forms, step, h));
                part.quick.iter_mut().for_each(|t| t.speed = (t.at - t.before) / h);
                part.turns.iter_mut().for_each(|t| t.new_spin(h));
            });
            edges(&mut parts, between, |parts, all| {
                over(parts, all, |c, a, b| c.jump_back(a, b, h), |c, a, b| c.jump_back(a, b, h), |c, a, b| c.rub(a, b, &mut [], 0, h));
                do_all(&mut all.boxes.groups, parts, Work::JumpBack, h);
                for c in all.contacts.iter().filter(|c| c.push > 0.0) {
                    if let Some(upper) = c.stands() {
                        let part = &mut parts[find(parts, upper)];
                        part.ground[upper as usize - part.first] = true;
                    }
                }
            });
        }
        {
            let (mut parts, walls) = lists.cut(strips, free);
            each(&mut parts, |_, part| {
                finish(part, walls);
                part.turns.iter_mut().for_each(Turn::settle);
                part.groups.iter().for_each(|f| f.stands(|place| part.ground[place as usize - part.first] = true));
            });
            for edge in between.iter() {
                let groups = [&edge.near, &edge.far].into_iter().flat_map(|t| &t.boxes.groups);
                groups.for_each(|f| f.stands(|place| {
                    let n = find(&parts, place);
                    *parts[n].one(place as usize).ground = true;
                }));
            }
        }
        if tied {
            ties.tear(steps, h);
        }
    }
}
