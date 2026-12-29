//! Shadows, water and trails: what the engine needs to know about the berries that have them.

use crate::world::World;
use boltberry::{ANGLE, Berries, Berry, Blocks, Engine, Relief, Ripple, TextureId, Tie, Trail, Vec2, View, X, Y};
use boltberry_script::{KindInfo, Picture, Program};
use std::f32::consts::TAU;

/// Whoever is slower than this makes no rings on the water.
const SPLASH: f32 = 60.0;
/// A ring is gone after so many seconds.
const RING: f32 = 3.0;

fn place(kind: &KindInfo, name: &str) -> usize {
    kind.columns.iter().position(|c| c.0 == name).expect("always there")
}

/// The shape that stops the light, around the middle of the berry: parts that are not hollow.
fn shape(kind: &KindInfo) -> Vec<Vec<Vec2>> {
    if !kind.corners.is_empty() {
        return kind.corners.iter().map(|part| part.iter().map(|c| Vec2::from(*c)).collect()).collect();
    }
    let round = |middle: Vec2, radius: f32, from: f32, part: f32, steps: usize| {
        (0..=steps).map(move |i| middle + Vec2::from_angle(from + part * i as f32 / steps as f32) * radius)
    };
    let size = Vec2::from(kind.size).abs();
    let half = match kind.half {
        Some(half) => Vec2::from(half).abs(),
        // How far it touches is a bit less than what one sees.
        None if kind.reach_given => return vec![round(Vec2::ZERO, kind.reach.abs(), 0.0, TAU * 15.0 / 16.0, 15).collect()],
        None if kind.picture == Picture::Ball => {
            return vec![round(Vec2::ZERO, 0.5, 0.0, TAU * 15.0 / 16.0, 15).map(|c| c * size).collect()];
        }
        None => size * 0.5,
    };
    if kind.capsule {
        let (small, tall) = (half.min_element(), half.y >= half.x);
        let end = if tall { Vec2::new(0.0, half.y - small) } else { Vec2::new(half.x - small, 0.0) };
        let from = if tall { 0.0 } else { -TAU * 0.25 };
        return vec![round(end, small, from, TAU * 0.5, 8).chain(round(-end, small, from + TAU * 0.5, TAU * 0.5, 8)).collect()];
    }
    vec![[(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| Vec2::new(x, y) * half).to_vec()]
}

/// What belongs to one program.
#[derive(Clone, Default)]
pub struct Shine {
    /// For every kind that has a shadow.
    shapes: Vec<Option<Vec<Vec<Vec2>>>>,
    reliefs: Vec<Option<Relief>>,
}

impl Shine {
    /// `reliefs` has the picture of every kind that has a relief.
    pub fn new(program: &Program, reliefs: &[Option<TextureId>]) -> Self {
        let relief = |(kind, texture): (&KindInfo, &Option<TextureId>)| Some(Relief { texture: (*texture)?, strong: kind.relief?.strong });
        Self {
            shapes: program.kinds.iter().map(|k| k.shadow.then(|| shape(k))).collect(),
            reliefs: program.kinds.iter().zip(reliefs).map(relief).collect(),
        }
    }

    pub fn relief(&self, kind: usize) -> Option<Relief> {
        self.reliefs.get(kind).copied().flatten()
    }

    /// Everything that has a shadow now.
    pub fn blocks(&self, berries: &Berries, world: &World, blocks: &mut Blocks) {
        blocks.clear();
        for ((kind, id), shape) in world.program().kinds.iter().zip(world.kinds()).zip(&self.shapes) {
            let Some(shape) = shape else { continue };
            let table = berries.table(*id);
            let strong = table.column(place(kind, "shadow"));
            let size = Vec2::from(kind.size).abs().max(Vec2::splat(0.001));
            for row in 0..table.len() {
                if table.is_leaving(row) {
                    continue;
                }
                let at = Vec2::new(table.column(X)[row], table.column(Y)[row]);
                let look = table.looks()[row];
                let (scale, turn) = (look.size.abs() / size, table.column(ANGLE)[row]);
                // Characters with bones have a picture of their own.
                let scale = if matches!(kind.picture, Picture::Bones(_)) { table.stretch(row).map_or(Vec2::ONE, |s| s.scale.abs()) } else { scale };
                let way = if turn == 0.0 { Vec2::X } else { Vec2::from_angle(turn.to_radians()) };
                for part in shape {
                    blocks.add(part.iter().map(|c| {
                        let c = *c * scale;
                        at + way.rotate(Vec2::new(c.x + c.y * look.shear, c.y))
                    }), strong[row]);
                }
            }
        }
    }
}

/// True if a lamp can be seen, or its light.
pub fn sees(view: &View, at: Vec2, reach: f32) -> bool {
    let half = Vec2::new(view.width, view.width * view.window.y / view.window.x.max(1.0)) * 0.5;
    // However the camera is turned. It can also shake a little.
    let far = half.length() + 50.0 + reach;
    !far.is_finite() || view.center.distance_squared(at) < far * far
}

/// A line of a script: the kind it belongs to, both ends, its colour, and how thick it is.
pub type Line = (Option<usize>, Vec2, Vec2, [u8; 4], f32);

/// The ribbons behind berries, ropes, and lines.
pub fn trails(engine: &mut Engine, world: &World, lines: &[Line], dt: f32) {
    let trails = &mut engine.eye.trails;
    trails.step(dt);
    for (kind, id) in world.program().kinds.iter().zip(world.kinds()) {
        let Some(color) = kind.trail else { continue };
        let table = engine.berries.table(*id);
        let (seconds, thick) = (table.column(place(kind, "trail")), table.column(place(kind, "thick")));
        for row in 0..table.len() {
            let Some(name) = engine.berries.name(*id, row) else { continue };
            let look = &table.looks()[row];
            let width = if thick[row] > 0.0 { thick[row] } else { look.size.abs().min_element() * 0.8 };
            let at = Vec2::new(table.column(X)[row], table.column(Y)[row]);
            trails.follow(name, at, Trail { seconds: seconds[row], width, color: color.unwrap_or(look.color), layer: kind.layer });
        }
    }
    let falls = world.program().game.gravity;
    for ([a, b], how, long, color, thick) in engine.berries.seen_ties() {
        let end = |berry: Berry| {
            let (table, row) = (engine.berries.table(berry.kind()), engine.berries.row(berry)?);
            Some(Vec2::new(table.column(X)[row], table.column(Y)[row]))
        };
        let (Some(from), Some(to)) = (end(a), end(b)) else { continue };
        let Some(kind) = world.kinds().iter().position(|k| *k == a.kind()) else { continue };
        trails.rope(a.kind(), rope(from, to, how, long, falls), thick, color, world.program().kinds[kind].layer);
    }
    for (kind, from, to, color, thick) in lines {
        // The game itself has no berry, so its lines are with those that are drawn first.
        let Some(id) = world.kinds().get(kind.unwrap_or(0)) else { continue };
        trails.rope(*id, vec![*from, *to], *thick, *color, world.program().kinds[kind.unwrap_or(0)].layer);
    }
    trails.finish();
}

/// The points of a rope, a rod or a spring that can be seen.
fn rope(from: Vec2, to: Vec2, how: Tie, long: f32, falls: f32) -> Vec<Vec2> {
    let far = from.distance(to);
    match how {
        // It is longer than it has to be, so it hangs down. A bit like the real curve, which is hard to work out.
        Tie::Rope if far < long * 0.999 && falls != 0.0 => {
            let deep = 0.435 * (long * long - far * far).sqrt() * falls.signum();
            (0..=16).map(|i| i as f32 / 16.0).map(|t| from.lerp(to, t) - Vec2::new(0.0, deep * 4.0 * t * (1.0 - t))).collect()
        }
        Tie::Spring(_) if far > 1.0 => {
            // Round turns, and a straight piece at both ends.
            let turns = (long / 12.0).clamp(3.0, 24.0) as usize;
            let steps = turns * 8;
            let out = (to - from).perp() / far * (long * 0.08).clamp(3.0, 9.0);
            let one = |i: usize| {
                let side = (i as f32 * std::f32::consts::FRAC_PI_4).sin();
                from.lerp(to, 0.1 + 0.8 * i as f32 / steps as f32) + out * side
            };
            std::iter::once(from).chain((0..=steps).map(one)).chain([to]).collect()
        }
        _ => vec![from, to],
    }
}

/// Rings where something with physics falls into the water or comes out of it.
pub fn ripples(berries: &Berries, world: &World, ripples: &mut Vec<Ripple>, dt: f32) {
    for ring in ripples.iter_mut() {
        ring.age += dt;
    }
    ripples.retain(|r| r.age < RING);
    let kinds = || world.program().kinds.iter().zip(world.kinds());
    for (_, water) in kinds().filter(|(k, _)| k.water == Some(false)) {
        let water = berries.table(*water);
        for w in 0..water.len() {
            let (middle, half) = (Vec2::new(water.column(X)[w], water.column(Y)[w]), water.looks()[w].size.abs() * 0.5);
            let surface = middle.y + half.y;
            for (kind, id) in kinds().filter(|(k, _)| k.water.is_none()) {
                let Some(vy) = kind.columns.iter().position(|c| c.0 == "vy") else { continue };
                let table = berries.table(*id);
                for row in 0..table.len() {
                    let (x, y, vy) = (table.column(X)[row], table.column(Y)[row], table.column(vy)[row]);
                    if vy.abs() < SPLASH || (x - middle.x).abs() > half.x || table.is_leaving(row) {
                        continue;
                    }
                    let size = table.looks()[row].size.abs();
                    // Falling, its lower edge gets wet first. Jumping out, its upper edge comes first.
                    let edge = y + size.y * 0.5 * vy.signum();
                    if (edge - surface) * (edge - vy * dt - surface) < 0.0 {
                        let high = (vy.abs() * 0.02 * (size.x / 32.0).sqrt()).clamp(2.0, 22.0);
                        ripples.push(Ripple { x, y: surface, age: 0.0, high });
                    }
                }
            }
        }
    }
    let many = ripples.len().saturating_sub(boltberry::RIPPLES);
    ripples.drain(..many);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Pictures;
    use boltberry_script::Program;

    fn world(script: &str) -> (Berries, World) {
        let mut berries = Berries::default();
        let program = Program::new(&[script]).unwrap_or_else(|e| panic!("line {}: {}", e.at.line, e.message));
        let world = World::new(program, &mut berries, &Pictures::default(), 1);
        (berries, world)
    }

    #[test]
    fn shapes_are_what_one_sees() {
        let p = Program::new(&["berry A\n  size 40\nberry B\n  picture square\n  size 20 60\nberry C\n  capsule 20 60\nberry D\n  physics\n  shape -9 -9, 9 -9, 0 9\nberry E\n  reach 7\n"]).unwrap_or_else(|e| panic!("{}", e.message));
        let box_of = |i: usize| {
            let all: Vec<Vec2> = shape(&p.kinds[i]).concat();
            let low = all.iter().fold(Vec2::INFINITY, |a, b| a.min(*b));
            let high = all.iter().fold(Vec2::NEG_INFINITY, |a, b| a.max(*b));
            ((low * 10.0).round(), (high * 10.0).round())
        };
        let half = |x: f32, y: f32| (Vec2::new(-x, -y) * 10.0, Vec2::new(x, y) * 10.0);
        assert_eq!([0, 1, 2, 4].map(box_of), [half(20.0, 20.0), half(10.0, 30.0), half(10.0, 30.0), half(7.0, 7.0)]);
        assert_eq!(box_of(3), half(9.0, 9.0));
    }

    #[test]
    fn a_door_can_let_the_light_through() {
        let (mut berries, world) = world("berry Door\n  shadow\n");
        for x in [0.0, 50.0] {
            berries.add(world.kinds()[0], x, 0.0);
        }
        let shine = Shine::new(world.program(), &[None]);
        let mut blocks = Blocks::default();
        shine.blocks(&berries, &world, &mut blocks);
        assert_eq!(blocks.len(), 2);
        let column = place(&world.program().kinds[0], "shadow");
        berries.table_mut(world.kinds()[0]).column_mut(column)[1] = 0.0;
        shine.blocks(&berries, &world, &mut blocks);
        assert_eq!(blocks.len(), 1);
    }

    #[test]
    fn who_falls_into_the_water_makes_one_ring() {
        let (mut berries, world) = world("berry Lake\n  size 400 100\n  water\nberry Stone\n  physics\n");
        berries.add(world.kinds()[0], 0.0, -100.0);
        for x in [20.0, 900.0] {
            berries.add(world.kinds()[1], x, 200.0);
        }
        let stone = world.kinds()[1];
        let (vy, dt) = (world.program().kinds[1].columns.iter().position(|c| c.0 == "vy").unwrap(), 1.0 / 60.0);
        let mut rings = Vec::new();
        let mut seen = 0;
        for _ in 0..60 {
            let table = berries.table_mut(stone);
            for row in 0..2 {
                table.column_mut(vy)[row] = -400.0;
                table.column_mut(Y)[row] -= 400.0 * dt;
            }
            ripples(&berries, &world, &mut rings, dt);
            seen = seen.max(rings.len());
        }
        assert_eq!((seen, rings[0].x, rings[0].y), (1, 20.0, -50.0));
        for _ in 0..200 {
            ripples(&berries, &world, &mut rings, dt);
        }
        assert!(rings.is_empty());
    }

    #[test]
    fn ropes_hang_and_springs_have_turns() {
        let (a, b) = (Vec2::ZERO, Vec2::new(80.0, 0.0));
        let length = |points: &[Vec2]| points.windows(2).map(|p| p[0].distance(p[1])).sum::<f32>();
        for long in [81.0, 100.0, 200.0] {
            let hangs = rope(a, b, Tie::Rope, long, 900.0);
            assert!((length(&hangs) / long - 1.0).abs() < 0.12, "{long}: {}", length(&hangs));
            assert!(hangs[8].y < -5.0 && hangs[0] == a && hangs[16] == b);
        }
        // Tight, or seen from above.
        assert_eq!([rope(a, b, Tie::Rope, 80.0, 900.0), rope(a, b, Tie::Rope, 200.0, 0.0), rope(a, b, Tie::Rod, 80.0, 900.0)], [const { () }; 3].map(|_| vec![a, b]));
        let spring = rope(a, b, Tie::Spring(1.0), 80.0, 900.0);
        assert!(spring.len() > 8 && spring[0] == a && *spring.last().unwrap() == b);
        assert_eq!(rope(a, a, Tie::Spring(1.0), 80.0, 900.0), [a, a]);
    }

    #[test]
    fn lamps_outside_are_not_seen() {
        let view = View { center: Vec2::ZERO, width: 800.0, window: Vec2::new(800.0, 600.0), angle: 0.0 };
        assert!(sees(&view, Vec2::new(600.0, 0.0), 200.0) && !sees(&view, Vec2::new(900.0, 0.0), 200.0));
    }
}
