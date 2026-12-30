//! Things that lie still fall asleep.
//!
//! What stays at one place for half a second is asleep from then on. It is like a wall: it holds what
//! lies on it, but nothing moves it, and it costs nearly nothing. This also makes piles calm, because
//! things that only tremble a little stay at their place too.
//!
//! It wakes up in the same frame in which something that moves comes near, something next to it goes
//! away, or a script changes it. Those behind it wake up too, but only a few rows, so in a big pile
//! only the part sleeps badly where something happens. If one of the others then really moves, that
//! wakes the next ones.

use super::strips::Strip;
use super::*;

/// So many seconds something must stay at its place.
const CALM: f32 = 0.5;
/// What left its place not longer ago than this wakes others.
const MOVED: f32 = 0.1;
/// What is at its place for so long becomes a little slower in every frame.
const TIRED: f32 = 0.2;
const SLOWER: f32 = 0.8;
/// Who wakes up, but stays at its place, sleeps again a little sooner.
const WOKEN: f32 = 0.3;
/// So many rows wake up around something that moves.
const ROWS: usize = 3;
/// See [`Rest::fast`].
const LONG: u8 = 20;
const NOBODY: u32 = u32::MAX;
/// So many rows are looked at in one go.
pub(super) const PART: usize = 1500;

/// What is known about one thing from the last frame.
#[derive(Clone, Copy)]
pub(super) struct Rest {
    /// See [`crate::berries::Table::name_of`].
    name: (u32, u32),
    /// How its size was changed, as one number.
    stretch: u32,
    /// Its place. It only counts as another one if it is a little away from it.
    at: Vec2,
    angle: f32,
    /// How fast it was at the end of the last frame.
    speed: Vec2,
    /// How far its corners are from its middle, and how much space it needs. 0 if it is new.
    reach: f32,
    half: Vec2,
    /// Since so many seconds it is at its place.
    calm: f32,
    /// How often one after the other it left its place fast. What only creeps, or makes one small
    /// jump because it is squeezed, does not wake as many.
    fast: u8,
    asleep: bool,
}

const NO_NAME: (u32, u32) = (NOBODY, NOBODY);

/// A place where something happened, and how many rows wake up around it.
type Event = (Area, usize);

impl Rest {
    const NONE: Self = Self { name: NO_NAME, stretch: 0, at: Vec2::ZERO, angle: 0.0, speed: Vec2::ZERO, reach: 0.0, half: Vec2::ZERO, calm: 0.0, fast: 0, asleep: false };

    /// So far something can tremble or creep and still is at its place.
    fn little(&self) -> f32 {
        (self.reach * 0.25).clamp(0.3, 1.5)
    }

    fn rows(&self) -> usize {
        if self.fast >= 4 { ROWS } else { 1 }
    }

    fn area(&self) -> Area {
        let more = self.half + self.little() + 1.0;
        Area::new(self.at - more, self.at + more)
    }

    fn is_away(&self, at: Vec2, angle: f32) -> bool {
        at.distance(self.at) + (angle - self.angle).abs().to_radians() * self.reach > self.little()
    }

    /// Before a frame: `now` is how the game has it, with a `spin`. Says where it was, if the game
    /// itself changed it.
    fn compare(&mut self, now: Rest, spin: f32) -> Option<Event> {
        let known = self.reach > 0.0;
        let same = known
            && self.stretch == now.stretch
            && if self.asleep {
                now.at == self.at && now.angle == self.angle && now.speed == Vec2::ZERO && spin == 0.0
            } else {
                (now.speed - self.speed).length_squared() <= 4.0 && !self.is_away(now.at, now.angle)
            };
        if same {
            return None;
        }
        let old = std::mem::replace(self, now);
        known.then(|| (old.area(), ROWS))
    }

    /// After a frame, if it was awake: did it stay at its place? Then `speed` and `spin` become less,
    /// and in the end it sleeps. `pull` is how strongly it falls. Says if something that lay on it
    /// may fall now.
    pub fn after(&mut self, [at, speed]: [&mut Vec2; 2], angle: f32, spin: &mut f32, (half, reach): (Vec2, f32), pull: f32, dt: f32) -> Option<Event> {
        if self.asleep {
            // It woke up. If it does not move, it wakes nobody, and soon sleeps again.
            (self.asleep, self.fast, self.calm) = (false, 0, WOKEN);
        }
        self.speed = *speed;
        if self.reach == 0.0 {
            *self = Self { at: *at, angle, half, reach, fast: LONG, ..*self };
            return None;
        }
        self.reach = reach;
        if self.is_away(*at, angle) || !at.is_finite() {
            let fast = if self.calm < 0.05 { (self.fast + 1).min(LONG) } else { 0 };
            // One that moves all the time wakes the others by itself. What was under it does not care.
            let event = (self.fast == 0 || self.calm >= MOVED).then(|| {
                let (area, middle) = (self.area(), self.at.y);
                let (low, high) = (area.low(), area.high());
                (if pull <= 0.0 { Area::new(Vec2::new(low.x, middle), high) } else { Area::new(low, Vec2::new(high.x, middle)) }, 1)
            });
            (self.at, self.angle, self.calm, self.fast) = (*at, angle, 0.0, fast);
            return event;
        }
        self.calm += dt;
        self.half = half;
        if self.calm >= MOVED {
            self.fast = 0;
        }
        // Something that flies up is at one place for a moment too, before it falls. And what does not
        // fall at all may just be slow.
        if self.calm >= TIRED && pull.abs() * TIRED * TIRED >= 4.0 * self.little() {
            self.asleep = self.calm >= CALM;
            let part = if self.asleep { 0.0 } else { SLOWER };
            (*speed, *spin) = (*speed * part, *spin * part);
            self.speed = *speed;
            if self.asleep {
                (self.at, self.angle) = (*at, angle);
            }
        }
        None
    }

    pub fn sleeps(&self) -> bool {
        self.asleep
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Asleep,
    Still,
    /// And how many rows it wakes up.
    Moves(u8),
}

#[derive(Default)]
pub(super) struct Resting {
    /// For every body, by the rows of its berries.
    pub known: Vec<Vec<Rest>>,
    /// The order of the rows that `known` has.
    orders: Vec<u64>,
    /// How strongly everything was pulled down.
    pull: f32,
    /// How many are asleep.
    pub many: usize,
    /// In the order of `rows`.
    states: Vec<State>,
    /// What went away or came, and what left its place in the last frame.
    pub events: Vec<Event>,
    /// By place.
    asleep: Vec<bool>,
}

/// See [`super::Kept`].
pub(super) struct Kept {
    known: Vec<Vec<Rest>>,
    pull: f32,
    many: usize,
    events: Vec<Event>,
}

impl Kept {
    pub fn weight(&self) -> usize {
        self.known.iter().map(|k| k.len() * size_of::<Rest>()).sum::<usize>() + self.events.len() * size_of::<Event>()
    }
}

/// Puts what is known about the berries of one kind into the order of their rows. Says what is gone.
fn sort(known: &mut Vec<Rest>, table: &crate::berries::Table) -> Vec<Rest> {
    let name = |row: usize| (table.name_of(row).0 as u32, table.name_of(row).1);
    let many = table.len();
    let wrong: Vec<usize> = (0..many.max(known.len())).filter(|row| *row >= many || known.get(*row).is_none_or(|k| k.name != name(*row))).collect();
    if wrong.is_empty() {
        return Vec::new();
    }
    // When a berry goes away, the last one gets its row. So only a few are at a wrong place.
    let mut others: Vec<Rest> = wrong.iter().filter_map(|row| known.get(*row)).filter(|k| k.name != NO_NAME).copied().collect();
    others.sort_unstable_by_key(|k| k.name);
    known.resize(many, Rest::NONE);
    for row in wrong.into_iter().filter(|row| *row < many) {
        let found = others.binary_search_by_key(&name(row), |k| k.name).ok();
        known[row] = found.map_or(Rest { name: name(row), ..Rest::NONE }, |i| others[i]);
        if let Some(i) = found {
            // It is not gone. The name stays, or the search would not work any more.
            others[i].calm = -1.0;
        }
    }
    others.retain(|k| k.calm >= 0.0);
    others
}

impl Resting {
    pub fn keep(&self) -> Kept {
        Kept { known: self.known.clone(), pull: self.pull, many: self.many, events: self.events.clone() }
    }

    pub fn go_back(&mut self, kept: &Kept) {
        self.known.clone_from(&kept.known);
        self.orders.clear();
        self.events.clone_from(&kept.events);
        (self.pull, self.many) = (kept.pull, kept.many);
    }

    /// Before a frame: finds out what the game itself changed. If the rules are other ones now
    /// (`new`), everybody wakes up. `things` are still in the order of `rows`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn compare(&mut self, berries: &Berries, bodies: &[Body], rows: &[(u32, u32)], starts: &[u32], things: &[Thing], turning: &Turning, ties: &Ties, new: bool, pull: f32) {
        if new || pull != self.pull {
            self.known.clear();
            self.orders.clear();
            self.events.clear();
            (self.pull, self.many) = (pull, 0);
        }
        self.known.resize_with(bodies.len(), Vec::new);
        self.orders.resize(bodies.len(), 0);
        for ((body, known), order) in bodies.iter().zip(&mut self.known).zip(&mut self.orders) {
            let now = berries.table(body.kind).order;
            if matches!(body.moves, Moves::Free { .. }) && std::mem::replace(order, now) != now {
                self.events.extend(sort(known, berries.table(body.kind)).iter().map(|k| (k.area(), ROWS)));
            }
        }
        // Things on a rope or a hinge never sleep: what pulls at them can be far away.
        for end in ties.knots.iter().flat_map(|k| k.ends) {
            if let (Some(body), Some(row)) = (bodies.iter().position(|b| b.kind == end.kind), berries.row(end))
                && let Some(rest) = self.known[body].get_mut(row)
            {
                (rest.asleep, rest.calm, rest.fast) = (false, 0.0, LONG);
            }
        }
        self.states.clear();
        self.states.resize(rows.len(), State::Still);
        if self.many == 0 {
            // Nobody sleeps, so nobody can wake up.
            self.events.clear();
            return;
        }
        let mut states = self.states.as_mut_slice();
        self.many = 0;
        for (i, (body, known)) in bodies.iter().zip(&mut self.known).enumerate() {
            let Moves::Free { speed: [vx, vy], .. } = body.moves else { continue };
            let table = berries.table(body.kind);
            let [x, y, vx, vy] = [X, Y, vx, vy].map(|c| table.column(c));
            let turned = body.turns.map(|c| (table.column(ANGLE), table.column(c)));
            let (first, end) = (starts[i] as usize, starts[i + 1] as usize);
            let (mine, rest) = std::mem::take(&mut states).split_at_mut(end - first);
            states = rest;
            let mut listed = 0;
            let mut parts = Vec::new();
            let mut mine = mine;
            for (n, known) in known.chunks_mut(PART).enumerate() {
                // Those that are switched off or held are not listed.
                let begin = n * PART;
                let many = rows[first + listed..end].partition_point(|r| (r.0 as usize) < begin + known.len());
                let (states, rest) = std::mem::take(&mut mine).split_at_mut(many);
                mine = rest;
                parts.push((begin, first + listed, known, states, Vec::new(), 0));
                listed += many;
            }
            each(&mut parts, |_, (begin, first, known, states, events, many)| {
                let mut next = 0;
                for (row, rest) in (*begin..).zip(known.iter_mut()) {
                    if next == states.len() || rows[*first + next].0 as usize != row {
                        if rest.name != NO_NAME {
                            events.push((rest.area(), ROWS));
                            *rest = Rest::NONE;
                        }
                        continue;
                    }
                    let thing = &things[*first + next];
                    let (angle, spin) = turned.map_or((0.0, 0.0), |(angle, spin)| (angle[row], spin[row]));
                    let stretch = table.stretch(row).map_or(0, |s| [s.scale.x, s.scale.y, s.shear].iter().fold(1, |n: u32, s| n.wrapping_mul(0x9E37_79B1) ^ s.to_bits()));
                    let (slot, life) = table.name_of(row);
                    let now = Rest {
                        name: (slot as u32, life),
                        stretch,
                        at: Vec2::new(x[row], y[row]),
                        angle,
                        speed: Vec2::new(vx[row], vy[row]),
                        reach: turning.form(thing.form as usize).reach,
                        half: thing.half,
                        calm: 0.0,
                        fast: LONG,
                        asleep: false,
                    };
                    events.extend(rest.compare(now, spin));
                    *many += rest.asleep as usize;
                    states[next] = match rest {
                        r if r.asleep => State::Asleep,
                        r if r.fast > 0 && r.calm < MOVED => State::Moves(r.rows() as u8),
                        _ => State::Still,
                    };
                    next += 1;
                }
            });
            for part in parts {
                self.events.extend(part.4);
                self.many += part.5;
            }
        }
        if self.many == 0 {
            self.events.clear();
        }
    }

    /// Wakes up whoever is next to a wall that came, went away or is another one now.
    pub fn walls_changed<'a>(&mut self, old: impl Iterator<Item = &'a (Thing, Vec2)>, new: impl Iterator<Item = &'a (Thing, Vec2)>) {
        if self.many == 0 {
            return;
        }
        let name = |(t, turn): &(Thing, Vec2)| ([t.at, t.half, *turn].map(|v| v.to_array().map(f32::to_bits)), t.edge.to_bits(), t.body);
        // Most are at the same place in both lists.
        let (mut old, mut new) = (old.fuse(), new.fuse());
        let mut others = [Vec::new(), Vec::new()];
        loop {
            let both = (old.next(), new.next());
            if both == (None, None) {
                break;
            }
            if both.0.map(name) != both.1.map(name) {
                others[0].extend(both.0);
                others[1].extend(both.1);
            }
        }
        let names = others.each_ref().map(|o| o.iter().map(|w| name(w)).collect::<std::collections::HashSet<_>>());
        for (walls, known) in others.iter().zip([&names[1], &names[0]]) {
            let changed = walls.iter().filter(|w| !known.contains(&name(w)));
            self.events.extend(changed.map(|(t, _)| (Area::new(t.at - t.half - 2.0, t.at + t.half + 2.0), ROWS)));
        }
    }

    /// True if everybody sleeps, and nothing happened that could wake them.
    pub fn all_asleep(&self) -> bool {
        self.many == self.states.len() && self.events.is_empty()
    }

    pub fn is_asleep(&self, place: usize) -> bool {
        self.asleep[place]
    }

    /// Finds out who is asleep in this frame. Those are as heavy as walls then. `moving` is the place
    /// of the first wall that moves, and `common` the speed that the areas of the strips leave out.
    pub(super) fn wake(&mut self, things: &mut [Thing], rows: &[(u32, u32)], moving: usize, strips: &[Strip], begins: &[usize], common: Vec2, dt: f32) {
        self.asleep.clear();
        self.asleep.resize(things.len(), false);
        let events = std::mem::take(&mut self.events);
        if self.many == 0 {
            return;
        }
        let area = |t: &Thing| area_of(&Thing { speed: t.speed - common, ..*t }, dt);
        // Calls `f` for all that are near.
        let near = |area: &Area, f: &mut dyn FnMut(usize)| {
            for (s, begin) in strips.iter().zip(begins).filter(|(s, _)| s.many > 0 && s.around.meets(area)) {
                s.cells.near(area, |i| f(begin + i as usize));
            }
        };
        // Who wakes others: a place, and the thing that is there.
        let shift = common * dt;
        let mut wakers: Vec<(Area, u32, u8)> = Vec::new();
        wakers.extend(events.iter().map(|(e, rows)| (Area::new(e.low() - shift.max(Vec2::ZERO), e.high() - shift.min(Vec2::ZERO)), NOBODY, *rows as u8)));
        wakers.extend((moving..things.len()).map(|i| (area(&things[i]), i as u32, ROWS as u8)));
        let (mut sleepers, mut moves) = (Vec::new(), Vec::new());
        for (state, (_, place)) in self.states.iter().zip(rows) {
            match state {
                State::Asleep => sleepers.push(*place),
                State::Moves(rows) => moves.push((*place, *rows)),
                State::Still => {}
            }
        }
        sleepers.iter().for_each(|p| self.asleep[*p as usize] = true);
        // Whoever wakes up, and how many rows after it. If fewer sleep than move, they look for those
        // that move, and not the other way round.
        let mut found: Vec<(u32, u8)> = Vec::new();
        if sleepers.len() < moves.len() {
            let mut rows_of = vec![0u8; things.len()];
            moves.iter().for_each(|(place, rows)| rows_of[*place as usize] = *rows);
            let mut parts: Vec<_> = sleepers.chunks(100).map(|p| (p, Vec::new())).collect();
            each(&mut parts, |_, (places, found)| {
                for place in *places {
                    let (me, mut most) = (&things[*place as usize], 0);
                    near(&area(me), &mut |i| {
                        if rows_of[i] > most && can_meet(&things[i], me, dt) {
                            most = rows_of[i];
                        }
                    });
                    found.extend((most > 0).then(|| (*place, most - 1)));
                }
            });
            found.extend(parts.into_iter().flat_map(|p| p.1));
        } else {
            wakers.extend(moves.iter().map(|(place, rows)| (area(&things[*place as usize]), *place, *rows)));
        }
        loop {
            let asleep = &self.asleep;
            let mut parts: Vec<_> = wakers.chunks(100).map(|w| (w, Vec::new())).collect();
            each(&mut parts, |_, (wakers, found)| {
                for (area, who, rows) in *wakers {
                    near(area, &mut |place| {
                        if asleep[place] && (*who == NOBODY || can_meet(&things[*who as usize], &things[place], dt)) {
                            found.push((place as u32, rows - 1));
                        }
                    });
                }
            });
            found.extend(parts.into_iter().flat_map(|p| p.1));
            // Whoever wakes up the most rows comes first.
            found.sort_unstable_by_key(|f| (std::cmp::Reverse(f.1), f.0));
            wakers.clear();
            for (place, rows) in found.drain(..) {
                if std::mem::take(&mut self.asleep[place as usize]) && rows > 0 {
                    wakers.push((area(&things[place as usize]), place, rows));
                }
            }
            if wakers.is_empty() {
                break;
            }
        }
        for place in sleepers.into_iter().map(|p| p as usize).filter(|p| self.asleep[*p]) {
            (things[place].light, things[place].falls) = (0.0, 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Test;
    use super::*;
    use crate::OWN;
    use crate::cores::alone;

    const SPIN: usize = OWN + 3;

    fn boxes(t: &mut Test, half: f32, turns: bool) -> usize {
        let i = t.free(Shape::Box(Vec2::splat(half)));
        t.bodies[i].turns = turns.then_some(SPIN);
        i
    }

    fn asleep(t: &Test) -> usize {
        t.berries.physics.resting.many
    }

    /// 200 boxes of two kinds in a narrow box.
    fn pile(seed: usize) -> Test {
        let mut t = Test::new();
        let kinds = [boxes(&mut t, 6.0, true), t.free(Shape::Box(Vec2::new(10.0, 5.0)))];
        t.bodies[kinds[1]].turns = Some(SPIN);
        t.wall(0.0, -110.0, 400.0, 20.0);
        t.wall(-110.0, 0.0, 20.0, 2000.0);
        t.wall(110.0, 0.0, 20.0, 2000.0);
        for i in 0..200 {
            t.add(kinds[i % 2], (i % 11) as f32 * 16.0 - 80.0 + (i * seed % 7) as f32 * 0.3, i as f32 * 5.0 - 80.0);
        }
        t
    }

    /// Five boxes on each other, on a floor, all asleep.
    fn tower(turns: bool) -> (Test, usize, usize) {
        let mut t = Test::new();
        let thing = boxes(&mut t, 8.0, turns);
        let floor = t.wall(0.0, -20.0, 400.0, 40.0);
        for i in 0..5 {
            t.add(thing, 0.0, 8.0 + i as f32 * 16.0);
        }
        t.run(3.0);
        assert_eq!(asleep(&t), 5);
        (t, thing, floor)
    }

    #[test]
    fn piles_of_boxes_become_calm() {
        let (mut sleep, mut fast) = (0, 0);
        for seed in 0..10 {
            let mut t = pile(seed);
            t.run(15.0);
            sleep += asleep(&t);
            let speed = |b: usize, r: usize| Vec2::new(t.get(b, OWN, r), t.get(b, OWN + 1, r)).length();
            fast += (0..200).filter(|i| speed(i % 2, i / 2) > 15.0).count();
        }
        // Before things could sleep, 300 of these 2000 still trembled.
        assert!(sleep > 1700 && fast < 40, "{sleep} of 2000 sleep, and {fast} still move");
    }

    #[test]
    fn a_tower_falls_when_its_lowest_box_or_its_floor_goes_away() {
        for turns in [false, true] {
            for what in 0..4 {
                let (mut t, thing, floor) = tower(turns);
                let table = t.berries.table_mut(t.bodies[if what == 0 { thing } else { floor }].kind);
                match what {
                    0 | 1 => assert!(table.remove(0)),
                    // Moved away at once, and slowly down.
                    2 => table.column_mut(X)[0] = 5000.0,
                    _ => {}
                }
                t.berries.tidy();
                for _ in 0..60 {
                    if what == 3 {
                        let y = t.get(floor, Y, 0);
                        t.set(floor, Y, 0, y - 0.3);
                    }
                    t.run(1.0 / 60.0);
                }
                let left = t.berries.table(t.bodies[thing].kind).len();
                // Every box is lower by one box, by the way of the floor, or far down.
                let sum: f32 = (0..left).map(|r| t.get(thing, Y, r)).sum();
                let wanted = [128.0, -1000.0, -1000.0, 200.0 - 5.0 * 18.0][what];
                assert!(if wanted < 0.0 { sum < wanted } else { (sum - wanted).abs() < 6.0 }, "{turns} {what}: {sum}");
            }
        }
    }

    #[test]
    fn what_a_script_does_with_a_sleeper_works_at_once() {
        for turns in [false, true] {
            let (mut t, thing, _) = tower(turns);
            t.set(thing, OWN + 1, 4, 300.0);
            t.run(1.0 / 60.0);
            assert!(t.get(thing, Y, 4) > 75.0, "it jumps");
            let (mut t, thing, _) = tower(turns);
            t.set(thing, X, 0, 100.0);
            t.run(1.0);
            assert!((t.get(thing, X, 0) - 100.0).abs() < 1.0 && t.get(thing, Y, 4) < 64.0, "the others fall down");
            // Pushed again and again by something slow.
            let pushed = |wait: f32| {
                let mut t = Test::new();
                let thing = boxes(&mut t, 8.0, turns);
                t.wall(0.0, -20.0, 400.0, 40.0);
                (0..2).for_each(|i| t.add(thing, i as f32 * 40.0, 8.0));
                t.run(wait);
                for _ in 0..120 {
                    t.set(thing, OWN, 0, 60.0);
                    t.run(1.0 / 60.0);
                }
                t.get(thing, X, 1)
            };
            let (awake, sleeps) = (pushed(0.1), pushed(2.0));
            assert!(awake > 60.0 && (awake - sleeps).abs() < 2.0, "{turns}: to {awake}, and out of sleep to {sleeps}");
        }
    }

    #[test]
    fn a_sleeper_is_hit_like_one_that_is_awake() {
        for turns in [false, true] {
            let end = |wait: f32| {
                let mut t = Test::new();
                let ball = t.free(Shape::Round(8.0));
                t.bodies[ball].turns = turns.then_some(SPIN);
                (t.bodies[ball].bounce, t.bodies[ball].friction) = (1.0, 0.0);
                t.wall(0.0, -20.0, 2000.0, 40.0);
                t.add(ball, 0.0, 8.0);
                t.run(wait);
                let was = asleep(&t);
                t.add(ball, -50.0, 8.0);
                t.set(ball, OWN, 1, 400.0);
                t.run(0.5);
                (was, t.get(ball, X, 0), t.get(ball, X, 1))
            };
            let (awake, sleeps) = (end(0.2), end(2.0));
            assert_eq!((awake.0, sleeps.0), (0, 1));
            assert!((awake.1 - sleeps.1).abs() < 0.5 && (awake.2 - sleeps.2).abs() < 0.5, "{awake:?} {sleeps:?}");
        }
    }

    #[test]
    fn what_floats_hangs_or_lies_on_a_lift_never_sleeps() {
        let mut t = Test::new();
        let (slow, thing) = (t.kind(Shape::Round(8.0), Moves::Free { speed: [OWN, OWN + 1], ground: OWN + 2, weight: 1.0, falls: 0.0 }), boxes(&mut t, 8.0, true));
        // Slower than what counts as moving.
        t.add(slow, 0.0, 500.0);
        t.set(slow, OWN, 0, 0.3);
        let hook = t.wall(300.0, 200.0, 10.0, 10.0);
        t.add(thing, 300.0, 100.0);
        let name = |t: &Test, body: usize| t.berries.name(t.bodies[body].kind, 0).unwrap();
        let (a, b) = (name(&t, thing), name(&t, hook));
        t.berries.tie(a, b, Tie::Rope, None, None);
        let lift = t.wall(-300.0, 0.0, 60.0, 20.0);
        t.add(thing, -300.0, 18.0);
        for _ in 0..600 {
            let y = t.get(lift, Y, 0);
            t.set(lift, Y, 0, y + 0.01);
            t.run(1.0 / 60.0);
        }
        assert_eq!(asleep(&t), 0);
        assert!((t.get(slow, X, 0) - 3.0).abs() < 0.1);
        assert!((t.get(thing, Y, 1) - 24.0).abs() < 0.3, "{}", t.get(thing, Y, 1));
    }

    #[test]
    fn a_plank_tips_over_when_something_comes_on_its_end() {
        let mut t = Test::new();
        let plank = t.free(Shape::Box(Vec2::new(60.0, 4.0)));
        t.bodies[plank].turns = Some(SPIN);
        let load = boxes(&mut t, 8.0, true);
        t.wall(0.0, -20.0, 40.0, 40.0);
        t.add(plank, 0.0, 4.0);
        t.run(2.0);
        assert_eq!(asleep(&t), 1);
        t.add(load, 50.0, 16.5);
        t.run(1.0);
        assert!(t.get(plank, Y, 0) < -20.0, "it is still at {}", t.get(plank, Y, 0));
    }

    #[test]
    fn everybody_wakes_up_when_gravity_changes() {
        let (mut t, thing, _) = tower(true);
        t.berries.physics(&t.bodies, -900.0, 1.0 / 60.0);
        assert!(asleep(&t) == 0 && t.get(thing, OWN + 1, 4) > 10.0);
    }

    fn state(t: &Test) -> Vec<u32> {
        let tables = [0, 1].map(|b| t.berries.table(t.bodies[b].kind));
        tables.iter().flat_map(|t| [X, Y, ANGLE, OWN, OWN + 1, OWN + 2, SPIN].into_iter().flat_map(|c| t.column(c).iter().map(|v| v.to_bits()))).collect()
    }

    /// A big pile where most sleep, and something always happens.
    #[test]
    fn sleeping_is_the_same_on_one_core_and_after_going_back() {
        let make = || {
            let mut t = Test::new();
            let kinds = [boxes(&mut t, 8.0, true), t.free(Shape::Round(8.0))];
            t.bodies[kinds[1]].turns = Some(SPIN);
            t.wall(0.0, -100.0, 1200.0, 200.0);
            t.wall(-600.0, 500.0, 200.0, 1400.0);
            t.wall(600.0, 500.0, 200.0, 1400.0);
            let tiles = t.kind(Shape::Box(Vec2::splat(16.0)), Moves::Solid);
            (0..10).for_each(|i| t.add(tiles, i as f32 * 32.0, 200.0));
            for i in 0..600 {
                t.add(kinds[i % 2], (i % 58) as f32 * 17.0 - 484.0, 10.0 + (i / 58) as f32 * 18.0);
            }
            t
        };
        let frame = |t: &mut Test, n: usize| {
            let tiles = t.bodies.len() - 1;
            if n % 40 == 20 {
                t.berries.table_mut(t.bodies[tiles].kind).remove(0);
                t.berries.table_mut(t.bodies[0].kind).remove(n / 10);
            }
            if n % 50 == 30 {
                t.add(1, n as f32 - 200.0, 400.0);
                t.set(0, OWN + 1, n / 5, 200.0);
            }
            t.run(1.0 / 60.0);
            t.berries.tidy();
            (asleep(t), state(t))
        };
        let (mut a, mut b) = (make(), make());
        let one: Vec<_> = alone(|| (0..400).map(|n| frame(&mut a, n)).collect());
        let kinds = b.bodies.len();
        let mut copy = None;
        for (n, one) in one.iter().enumerate() {
            if n == 250 {
                copy = Some(b.berries.copy(kinds, None));
            }
            assert!(*one == frame(&mut b, n), "different in frame {n}");
        }
        b.berries.go_back(&copy.unwrap());
        for (n, one) in one.iter().enumerate().skip(250) {
            assert!(*one == frame(&mut b, n), "different after going back, in frame {n}");
        }
        let most = one[250..].iter().map(|o| o.0).max().unwrap();
        assert!(most > 400, "only {most} slept");
    }
}
