//! Many things at once, on all cores.
//!
//! The world is cut into strips with about the same number of things in each. What touches inside
//! of a strip is worked out by whoever is free, and what touches over the edge of two strips comes
//! one after the other. How the strips are cut only depends on where the things are, never on the
//! computer, so everything happens the same way again on every computer.

use super::*;
use crate::cores::each;

/// From so many things that move freely on, strips are worth it.
pub(super) const MANY: usize = 1500;
const STRIPS: usize = 16;
/// So many squares around the middle of all things are looked at to cut the strips.
const ACROSS: usize = 2048;

#[derive(Default)]
struct Strip {
    /// The square and the number of each of its things.
    keys: Vec<(u64, u32)>,
    things: Vec<Thing>,
    areas: Vec<Area>,
    /// Around all of its things.
    around: Area,
    cells: Cells,
    contacts: Vec<Contact>,
}

#[derive(Default)]
pub(super) struct Strips {
    strips: Vec<Strip>,
    /// Which things of strip n touch something in the strips after it.
    edges: Vec<Vec<Contact>>,
    /// The same, all behind each other.
    between: Vec<Contact>,
}

/// What one core works on in a small step.
struct Part<'a> {
    first: usize,
    quick: &'a mut [Quick],
    ground: &'a mut [bool],
    contacts: &'a mut [Contact],
}

impl Part<'_> {
    /// Calls `f` for each contact. Walls are never changed, so all can use them.
    fn contacts(&mut self, free: usize, walls: &[Quick], f: impl Fn(&mut Contact, &mut Quick, &mut Quick, &mut [bool], usize)) {
        for c in &mut *self.contacts {
            let (a, b) = (c.a as usize, c.b as usize);
            if b >= free {
                f(c, &mut self.quick[a - self.first], &mut walls[b - free].clone(), self.ground, self.first);
            } else {
                let (a, b) = two(self.quick, (a - self.first) as u32, (b - self.first) as u32);
                f(c, a, b, self.ground, self.first);
            }
        }
    }
}

impl Strips {
    /// Which strip each thing belongs to. They are cut across the direction in which there is more.
    fn cut(&mut self, things: &[Thing], per_unit: f32) {
        self.strips.resize_with(STRIPS, Strip::default);
        self.edges.resize_with(STRIPS, Vec::new);
        self.strips.iter_mut().for_each(|s| s.keys.clear());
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
            let [x, y] = [square.x, square.y].map(|n| (n as i32 as u32 ^ 1 << 31) as u64);
            self.strips[strip_of[place(t.at)] as usize].keys.push((y << 32 | x, i as u32));
        }
    }
}

impl Physics {
    /// Can this frame be played in strips? Things that turn, slopes, ropes and kinds that ignore
    /// each other need to know more than one strip.
    pub(super) fn fits_in_strips(&self) -> bool {
        self.rows.len() >= MANY && !self.turning.needs_more() && self.ties.knots.is_empty()
    }

    /// Finds everything that can touch in this frame, like [`Physics::find_contacts`].
    pub(super) fn find_in_strips(&mut self, bodies: &[Body], dt: f32) {
        let free = self.rows.len();
        let square = self.usual_square();
        self.prepare_walls(square, dt);
        self.strips.cut(&self.things, 1.0 / square);
        let common = self.things.iter().map(|t| t.speed).sum::<Vec2>() / free as f32;
        let mut first = 0;
        let mut begins = [0; STRIPS];
        for (begin, strip) in begins.iter_mut().zip(&self.strips.strips) {
            *begin = first;
            first += strip.keys.len();
        }
        let (all, walls, joined, moving) = (&self.things, &self.wall_cells, &self.joined, &self.moving);
        each(&mut self.strips.strips, |n, s| {
            let first = begins[n];
            s.keys.sort_unstable();
            s.things.clear();
            s.things.extend(s.keys.iter().map(|k| all[k.1 as usize]));
            s.areas.clear();
            s.areas.extend(s.things.iter().map(|t| area_of(&Thing { speed: t.speed - common, ..*t }, dt)));
            s.around = s.areas.iter().copied().reduce(|a, b| Area(a.0.min(b.0))).unwrap_or_default();
            s.cells.build(&s.areas, square);
            s.contacts.clear();
            let (things, contacts) = (&s.things, &mut s.contacts);
            let mut add = |a: usize, two: &Thing, b: usize| contacts.extend(meet(&things[a], two, first + a, b, bodies, dt));
            s.cells.pairs(&s.areas, |i, j| add(i as usize, &things[j as usize], first + j as usize));
            // Walls come last, so nothing ever ends up inside one.
            for (i, t) in things.iter().enumerate() {
                walls.near(&area_of(t, dt), |j| add(i, &joined[j as usize], free + j as usize));
                moving.iter().zip(free + joined.len()..).for_each(|(wall, j)| add(i, wall, j));
            }
        });
        let strips = &self.strips.strips;
        each(&mut self.strips.edges, |n, edge| {
            edge.clear();
            let s = &strips[n];
            for (m, other) in strips.iter().enumerate().skip(n + 1) {
                if s.keys.is_empty() || other.keys.is_empty() || !s.around.meets(&other.around) {
                    continue;
                }
                for (i, area) in s.areas.iter().enumerate().filter(|a| other.around.meets(a.1)) {
                    other.cells.near(area, |j| {
                        let (a, b) = (begins[n] + i, begins[m] + j as usize);
                        edge.extend(meet(&s.things[i], &other.things[j as usize], a, b, bodies, dt));
                    });
                }
            }
        });
        self.strips.between.clear();
        self.things.clear();
        for ((s, edge), first) in self.strips.strips.iter().zip(&mut self.strips.edges).zip(begins) {
            self.strips.between.append(edge);
            self.things.extend_from_slice(&s.things);
            for (key, place) in s.keys.iter().zip(first..) {
                self.rows[key.1 as usize].1 = place as u32;
            }
        }
        self.things.extend_from_slice(&self.joined);
        self.things.extend_from_slice(&self.moving);
    }

    /// Plays the small steps of one frame, like [`Physics::play`].
    pub(super) fn play_in_strips(&mut self, dt: f32) {
        let free = self.rows.len();
        let (steps, h) = small_steps(dt);
        let moving = self.things.len() - self.moving.len();
        let mut parts = Vec::with_capacity(STRIPS);
        let (mut quick, walls) = self.quick.split_at_mut(free);
        let mut ground = &mut self.ground[..];
        let mut first = 0;
        for s in &mut self.strips.strips {
            let many = s.keys.len();
            let (mine, rest) = quick.split_at_mut(many);
            let (stands, others) = ground.split_at_mut(many);
            parts.push(Part { first, quick: mine, ground: stands, contacts: &mut s.contacts });
            (quick, ground, first) = (rest, others, first + many);
        }
        let between = &mut self.strips.between;
        // The two things of a contact between strips.
        fn over(parts: &mut [Part], c: &mut Contact, f: impl Fn(&mut Contact, &mut Quick, &mut Quick)) {
            let find = |n: u32| parts.partition_point(|p| p.first <= n as usize) - 1;
            let (i, j) = (find(c.a), find(c.b));
            let [one, other] = parts.get_disjoint_mut([i, j]).expect("different strips");
            let (a, b) = (c.a as usize - one.first, c.b as usize - other.first);
            f(c, &mut one.quick[a], &mut other.quick[b]);
        }
        fn stand(parts: &mut [Part], c: &Contact) {
            if let Some(upper) = c.stands().map(|n| n as usize).filter(|_| c.push > 0.0) {
                let i = parts.partition_point(|p| p.first <= upper) - 1;
                let part = &mut parts[i];
                part.ground[upper - part.first] = true;
            }
        }

        between.iter_mut().for_each(|c| over(&mut parts, c, |c, a, b| c.put_outside(a, b)));
        for step in 0..steps {
            {
                let walls = &*walls;
                each(&mut parts, |_, part| {
                    if step == 0 {
                        part.contacts(free, walls, |c, a, b, _, _| c.put_outside(a, b));
                    } else {
                        // What the small step before left over.
                        part.contacts(free, walls, |c, a, b, ground, first| c.rub(a, b, ground, first, h));
                    }
                    part.quick.iter_mut().for_each(|t| t.move_on(h));
                });
            }
            walls[moving - free..].iter_mut().for_each(|t| t.move_on(h));
            between.iter_mut().for_each(|c| over(&mut parts, c, |c, a, b| c.press(a, b, h)));
            let walls = &*walls;
            each(&mut parts, |_, part| {
                part.contacts(free, walls, |c, a, b, _, _| c.press(a, b, h));
                part.quick.iter_mut().for_each(|t| t.speed = (t.at - t.before) / h);
            });
            for c in &mut *between {
                over(&mut parts, c, |c, a, b| c.rub(a, b, &mut [], 0, h));
                stand(&mut parts, c);
            }
        }
        let walls = &*walls;
        each(&mut parts, |_, part| part.contacts(free, walls, |c, a, b, ground, first| c.rub(a, b, ground, first, h)));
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
