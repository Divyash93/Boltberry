//! Many things at once, on all cores.
//!
//! The world is cut into strips with about the same number of things in each. `play.rs` tells how they
//! are played. If there are only a few things, all are in one strip. How the strips are cut only depends on where the things are, never on the
//! computer, so everything happens the same way again on every computer.

use super::play::{Edge, Touching};
use super::*;
use crate::cores::each;

/// From so many things that move freely on, more than one strip is worth it.
pub(super) const MANY: usize = 1500;
/// The same if some of them turn, or lie on slopes. That is more work for each.
const MANY_ROUGH: usize = 400;
const STRIPS: usize = 16;
/// So many squares around the middle of all things are looked at to cut the strips.
const ACROSS: usize = 2048;

#[derive(Default)]
pub(super) struct Strip {
    /// The square and the number of each of its things.
    keys: Vec<(u64, u32)>,
    things: Vec<Thing>,
    areas: Vec<Area>,
    /// Around all of its things.
    pub around: Area,
    pub cells: Cells,
    pub many: usize,
    pub touching: Touching,
}

#[derive(Default)]
pub(super) struct Strips {
    pub strips: Vec<Strip>,
    /// What things of strip n touch in the strips after it.
    pub edges: Vec<Edge>,
    /// So many of them are used in this frame.
    pub used: usize,
}

/// Squares next to each other in a row have numbers next to each other.
fn key_of(square: Vec2) -> u64 {
    let [x, y] = [square.x, square.y].map(|n| (n as i32 as u32 ^ 1 << 31) as u64);
    y << 32 | x
}

impl Strips {
    /// Which strip each thing belongs to. They are cut across the direction in which there is more.
    fn cut(&mut self, things: &[Thing], per_unit: f32, many: usize) {
        self.strips.resize_with(STRIPS, Strip::default);
        self.edges.resize_with(STRIPS, Edge::default);
        self.used = many;
        self.strips.iter_mut().for_each(|s| s.keys.clear());
        if many == 1 {
            let square = |t: &Thing| (t.at * per_unit).floor();
            self.strips[0].keys.extend(things.iter().zip(0..).map(|(t, i)| (key_of(square(t)), i)));
            return;
        }
        let middle = things.iter().map(|t| t.at).sum::<Vec2>() / things.len() as f32;
        let wide = things.iter().map(|t| (t.at - middle).abs()).sum::<Vec2>();
        let axis = (wide.y > wide.x * 1.5) as usize;
        let place = |at: Vec2| (((at[axis] - middle[axis]) * per_unit) as i32).saturating_add(ACROSS as i32 / 2).clamp(0, ACROSS as i32 - 1) as usize;
        let mut counts = [0u32; ACROSS];
        things.iter().for_each(|t| counts[place(t.at)] += 1);
        let mut before = 0;
        let strip_of = counts.map(|count| {
            let strip = (before as usize * STRIPS / things.len()).min(STRIPS - 1);
            before += count;
            strip as u8
        });
        for (i, t) in things.iter().enumerate() {
            // Things that are near each other in the world should be near each other in memory.
            let square = (t.at * per_unit).floor();
            self.strips[strip_of[place(t.at)] as usize].keys.push((key_of(square), i as u32));
        }
    }
}

impl Physics {
    /// Finds everything that can touch in this frame.
    pub(super) fn find_in_strips(&mut self, berries: &Berries, bodies: &[Body], square: f32, dt: f32) {
        let free = self.rows.len();
        let many = free >= if self.turning.needs_more() { MANY_ROUGH } else { MANY };
        let common = self.things.iter().map(|t| t.speed).sum::<Vec2>() / free as f32;
        self.strips.cut(&self.things, 1.0 / square, if many { STRIPS } else { 1 });
        let (used, few) = (self.strips.used, free <= FEW);
        let all = &self.things;
        each(&mut self.strips.strips[..used], |_, s| {
            if !few {
                s.keys.sort_unstable();
            }
            s.things.clear();
            s.things.extend(s.keys.iter().map(|k| all[k.1 as usize]));
            s.areas.clear();
            // Things that all fall together do not come nearer to each other. So for finding each
            // other only the speed counts that is different from what they have in common.
            s.areas.extend(s.things.iter().map(|t| area_of(&Thing { speed: t.speed - common, ..*t }, dt)));
            s.around = s.areas.iter().copied().reduce(|a, b| Area(a.0.min(b.0))).unwrap_or_default();
            if few { s.cells.few(&s.areas) } else { s.cells.build(&s.areas, square) }
        });
        self.things.clear();
        let mut begins = [0; STRIPS];
        for (begin, s) in begins.iter_mut().zip(&mut self.strips.strips[..used]) {
            *begin = self.things.len();
            s.many = s.things.len();
            self.things.extend_from_slice(&s.things);
            for (key, place) in s.keys.iter().zip(*begin..) {
                self.rows[key.1 as usize].1 = place as u32;
            }
        }
        self.things.extend_from_slice(&self.joined);
        let moving = self.things.len();
        self.things.extend_from_slice(&self.moving);
        self.resting.wake(&mut self.things, &self.rows, moving, &self.strips.strips[..used], &begins, common, dt);
        self.turning.place(berries, &self.things, &self.rows, moving - self.turning.slopes.len());
        if !self.ties.knots.is_empty() {
            self.ties.find_hinges(berries, bodies, &self.starts, &self.rows);
        }

        let (things, walls, turning, ties, resting) = (&self.things, &self.wall_cells, &self.turning, &self.ties, &self.resting);
        let special = turning.is_needed();
        let add = |found: &mut Touching, a: usize, b: usize| {
            if resting.is_asleep(a) && resting.is_asleep(b) {
                return;
            }
            let (one, two) = (&things[a], &things[b]);
            if special && can_meet(one, two, dt) && turning.takes(things, a, b, dt, ties, found) {
                return;
            }
            found.contacts.extend(meet(one, two, a, b, bodies, dt));
        };
        each(&mut self.strips.strips[..used], |n, s| {
            let (first, found) = (begins[n], &mut s.touching);
            found.clear();
            s.cells.pairs(&s.areas, |i, j| add(found, first + i as usize, first + j as usize));
            found.walls_from = found.rough.len();
            // Walls come last, so nothing ever ends up inside one.
            for i in (first..first + s.many).filter(|i| !resting.is_asleep(*i)) {
                walls.near(&area_of(&things[i], dt), |j| add(found, i, free + j as usize));
                (moving..things.len()).for_each(|j| add(found, i, j));
            }
        });
        let strips = &self.strips.strips[..used];
        each(&mut self.strips.edges[..used], |n, edge| {
            edge.near.clear();
            edge.far.clear();
            let s = &strips[n];
            for (m, other) in strips.iter().enumerate().skip(n + 1) {
                if s.keys.is_empty() || other.keys.is_empty() || !s.around.meets(&other.around) {
                    continue;
                }
                let found = if m == n + 1 { &mut edge.near } else { &mut edge.far };
                for (i, area) in s.areas.iter().enumerate().filter(|a| other.around.meets(a.1)) {
                    other.cells.near(area, |j| add(found, begins[n] + i, begins[m] + j as usize));
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Test;
    use super::*;
    use crate::OWN;
    use crate::cores::alone;

    const SMALL: Shape = Shape::Box(Vec2::splat(8.0));

    /// 2400 things of two kinds in a wide box with a platform, and a wall that goes up and down.
    fn wild() -> Test {
        let mut t = Test::new();
        let (balls, boxes) = (t.free(Shape::Round(8.0)), t.free(SMALL));
        t.bodies[balls].bounce = 0.5;
        t.wall(0.0, -100.0, 3000.0, 200.0);
        t.wall(-1400.0, 500.0, 200.0, 1400.0);
        t.wall(1400.0, 500.0, 200.0, 1400.0);
        let platform = t.kind(Shape::Box(Vec2::new(200.0, 10.0)), Moves::Platform);
        t.add(platform, 300.0, 250.0);
        let mut random = 5u32;
        for i in 0..2400 {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let x = (random >> 8) as f32 / (1 << 24) as f32 * 2500.0 - 1250.0;
            t.add([balls, boxes][i % 2], x, 20.0 + i as f32 * 0.4);
        }
        t.wall(-600.0, -5.0, 120.0, 40.0);
        t
    }

    fn state(t: &Test) -> Vec<u32> {
        let tables = [0, 1].map(|b| t.berries.table(t.bodies[b].kind));
        tables.iter().flat_map(|t| [X, Y, OWN, OWN + 1, OWN + 2].into_iter().flat_map(|c| t.column(c).iter().map(|v| v.to_bits()))).collect()
    }

    fn play(t: &mut Test, frames: std::ops::Range<u32>) -> Vec<Vec<u32>> {
        let lift = t.bodies.len() - 1;
        let one = |n: u32| {
            t.set(lift, Y, 0, -5.0 + (n as f32 * 0.05).sin() * 25.0);
            t.run(1.0 / 60.0);
            state(t)
        };
        frames.map(one).collect()
    }

    #[test]
    fn one_core_and_many_do_exactly_the_same() {
        let (mut a, mut b) = (wild(), wild());
        let (one, many) = (alone(|| play(&mut a, 0..150)), play(&mut b, 0..150));
        for (n, (one, many)) in one.iter().zip(&many).enumerate() {
            assert!(one == many, "different in frame {n}");
        }
    }

    /// 1000 balls that roll and boxes that tip over, on slopes, with a wall that moves, two chained
    /// to each other, and something upright that walks.
    fn rolling() -> Test {
        let mut t = Test::new();
        let (balls, boxes) = (t.free(Shape::Round(8.0)), t.free(SMALL));
        (t.bodies[balls].turns, t.bodies[boxes].turns) = (Some(OWN + 3), Some(OWN + 3));
        t.bodies[balls].bounce = 0.3;
        t.wall(0.0, -100.0, 1600.0, 200.0);
        t.wall(-800.0, 500.0, 200.0, 1400.0);
        t.wall(800.0, 500.0, 200.0, 1400.0);
        let slope = t.wall(-300.0, 60.0, 300.0, 20.0);
        t.set(slope, crate::berries::ANGLE, 0, -20.0);
        let mut random = 9u32;
        for i in 0..1000 {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let x = (random >> 8) as f32 / (1 << 24) as f32 * 1300.0 - 650.0;
            t.add([balls, boxes][i % 2], x, 120.0 + i as f32 * 0.6);
        }
        let name = |t: &Test, body: usize, row| t.berries.name(t.bodies[body].kind, row).unwrap();
        let (a, b) = (name(&t, balls, 0), name(&t, boxes, 0));
        t.berries.tie(a, b, Tie::Rope, None, None);
        let player = t.free(Shape::Capsule(Vec2::new(10.0, 16.0)));
        t.bodies[player].walks = true;
        t.add(player, -300.0, 100.0);
        t.wall(300.0, -5.0, 120.0, 40.0);
        t
    }

    #[test]
    fn rolling_is_the_same_on_one_core_and_on_many() {
        let (mut a, mut b) = (rolling(), rolling());
        let (one, many) = (alone(|| play(&mut a, 0..200)), play(&mut b, 0..200));
        for (n, (one, many)) in one.iter().zip(&many).enumerate() {
            assert!(one == many, "different in frame {n}");
        }
        for body in [0, 1] {
            for row in 0..500 {
                let at = Vec2::new(b.get(body, X, row), b.get(body, Y, row));
                assert!(at.x.abs() < 700.0 && at.y > 0.0 && at.y < 1000.0, "{at} is outside");
            }
        }
    }

    #[test]
    fn a_big_pile_of_rolling_balls_comes_to_rest() {
        let mut t = Test::new();
        let balls = t.free(Shape::Round(8.0));
        t.bodies[balls].turns = Some(OWN + 3);
        t.wall(0.0, -100.0, 1200.0, 200.0);
        t.wall(-600.0, 500.0, 200.0, 1400.0);
        t.wall(600.0, 500.0, 200.0, 1400.0);
        for i in 0..1000 {
            t.add(balls, (i % 60) as f32 * 16.4 - 484.0 + (i * 7 % 5) as f32 * 0.4, 10.0 + (i / 60) as f32 * 18.0);
        }
        t.run(12.0);
        let mut all: Vec<Vec2> = (0..1000).map(|r| Vec2::new(t.get(balls, X, r), t.get(balls, Y, r))).collect();
        let fast = (0..1000).filter(|r| Vec2::new(t.get(balls, OWN, *r), t.get(balls, OWN + 1, *r)).length() > 15.0).count();
        assert!(all.iter().all(|p| p.x.abs() < 494.0 && p.y > 6.0), "one is outside");
        assert!(fast < 50, "{fast} still move");
        all.sort_by(|a, b| a.x.total_cmp(&b.x));
        let near = |i: usize, a: Vec2| all[i + 1..].iter().take_while(|b| b.x - a.x < 13.0).filter(|b| b.distance(a) < 13.0).count();
        let deep: usize = all.iter().enumerate().map(|(i, a)| near(i, *a)).sum();
        assert!(deep < 10, "{deep} pairs are deep in each other");
    }

    #[test]
    fn a_wild_pile_stays_in_its_box_and_comes_to_rest() {
        let mut t = wild();
        play(&mut t, 0..600);
        let mut all = Vec::new();
        for body in [0, 1] {
            for row in 0..1200 {
                let at = Vec2::new(t.get(body, X, row), t.get(body, Y, row));
                assert!(at.x.abs() < 1294.0 && at.y > 5.0 && at.y < 700.0, "{at} is outside");
                all.push(at);
            }
        }
        // They lie on each other and not in each other. In a pile this wild a few are always squeezed
        // for a moment, also when everything is played one after the other.
        let mut deep = 0;
        for body in [all[..1200].to_vec(), all[1200..].to_vec()].iter_mut().enumerate() {
            let (balls, all) = (body.0 == 0, body.1);
            all.sort_by(|a, b| a.x.total_cmp(&b.x));
            for (i, a) in all.iter().enumerate() {
                for b in all[i + 1..].iter().take_while(|b| b.x - a.x < 12.0) {
                    let away = if balls { a.distance(*b) } else { (a.y - b.y).abs().max(b.x - a.x) };
                    deep += (away < 12.0) as u32;
                }
            }
        }
        assert!(deep < 25, "{deep} pairs are deep in each other");
        // Away from the wall that moves most of them lie still.
        let speeds = (0..1200).filter(|r| t.get(1, X, *r) > 0.0).map(|r| Vec2::new(t.get(1, OWN, r), t.get(1, OWN + 1, r)).length());
        let (count, fast) = speeds.fold((0, 0), |(n, fast), s| (n + 1, fast + (s > 15.0) as u32));
        assert!(fast * 10 < count, "{fast} of {count} still move");
    }

    #[test]
    fn towers_stand_whichever_strip_they_are_in() {
        let mut t = Test::new();
        let boxes = t.free(SMALL);
        t.wall(0.0, -20.0, 8000.0, 40.0);
        for i in 0..2000 {
            t.add(boxes, (i % 200) as f32 * 20.0 - 2000.0, 8.0 + (i / 200) as f32 * 16.5);
        }
        assert!(t.bodies.len() == 2 && 2000 > MANY);
        t.run(5.0);
        for i in 0..2000 {
            let (x, y) = (t.get(boxes, X, i), t.get(boxes, Y, i));
            let wanted = ((i % 200) as f32 * 20.0 - 2000.0, 8.0 + (i / 200) as f32 * 16.0);
            assert!((x - wanted.0).abs() < 1.0 && (y - wanted.1).abs() < 3.0, "box {i} is at {x}, {y}");
        }
    }

    #[test]
    fn strange_places_do_not_crash_it() {
        let mut t = Test::new();
        let balls = t.free(Shape::Round(8.0));
        t.wall(0.0, -20.0, 400.0, 40.0);
        for i in 0..2000 {
            // Many at the same place, some very far away, one nowhere.
            let x = match i % 50 {
                0 => 1e12,
                1 => -1e30,
                2 => f32::NAN,
                3 => i as f32 * 1e5,
                _ => 0.0,
            };
            t.add(balls, x, 50.0);
        }
        t.run(0.5);
        assert!((0..2000).filter(|r| t.get(balls, X, *r).is_finite()).count() >= 1900);
    }
}
