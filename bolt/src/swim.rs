//! Things that swim: water lifts them, slows them down and takes them along.

use crate::world::shape_of;
use boltberry::{ANGLE, Berries, KindId, Shape, Vec2, X, Y};
use boltberry_script::{KindInfo, Program};

/// How quickly water stops something that is all in it, for each second.
const SLOW: f32 = 2.0;
/// Fast things are stopped more strongly, for each unit per second.
const SPLASH: f32 = 0.004;
/// Up and down it is calmer, so a boat does not jump for a long time.
const CALM: f32 = 2.0;
/// How quickly it stops turning.
const STEADY: f32 = 3.0;

/// Water in this frame.
struct Water {
    middle: Vec2,
    half: Vec2,
    waves: f32,
    flow: f32,
    above: bool,
}

impl Water {
    /// How high the surface is here, the same as in `water.wgsl`.
    fn surface(&self, x: f32, t: f32) -> f32 {
        let x = x - self.flow * t;
        let wave = 0.5 * (x * 0.031 + t * 1.3).sin() + 0.3 * (x * 0.057 - t * 1.9).sin() + 0.2 * (x * 0.013 + t * 0.7).sin();
        self.middle.y + self.half.y + self.waves * wave
    }

    /// How much of something is in the water, from 0 to 1. `high` is half of its height.
    fn covers(&self, at: Vec2, high: f32, t: f32) -> f32 {
        let far = at - self.middle;
        if far.x.abs() > self.half.x || (self.above && far.y.abs() > self.half.y) || far.y + high < -self.half.y {
            return 0.0;
        }
        if self.above { 1.0 } else { ((self.surface(at.x, t) - at.y + high) / (2.0 * high)).clamp(0.0, 1.0) }
    }
}

fn place(kind: &KindInfo, name: &str) -> usize {
    kind.columns.iter().position(|c| c.0 == name).expect("always there")
}

/// Call it before the physics of a frame. `time` is what the waves move by.
pub fn step(program: &Program, kinds: &[KindId], berries: &mut Berries, time: f32, dt: f32) {
    if !program.kinds.iter().any(|k| k.swims.is_some()) || !(dt > 0.0) {
        return;
    }
    let mut waters = Vec::new();
    for (kind, id) in program.kinds.iter().zip(kinds) {
        let Some(above) = kind.water else { continue };
        let table = berries.table(*id);
        let (waves, flow) = (table.column(place(kind, "waves")), table.column(place(kind, "flow")));
        for row in (0..table.len()).filter(|r| !table.is_leaving(*r)) {
            let (middle, half) = (Vec2::new(table.column(X)[row], table.column(Y)[row]), table.looks()[row].size.abs() * 0.5);
            waters.push(Water { middle, half, waves: waves[row], flow: flow[row], above });
        }
    }
    for (kind, id) in program.kinds.iter().zip(kinds).filter(|(k, _)| k.swims.is_some()) {
        let [swims, wet, vx, vy] = ["swims", "wet", "vx", "vy"].map(|n| place(kind, n));
        let spin = kind.turns.then(|| place(kind, "spin"));
        let half = match shape_of(kind) {
            Shape::Round(r) => Vec2::splat(r),
            Shape::Box(half) | Shape::Capsule(half) => half,
        };
        let falls = program.game.gravity * kind.gravity;
        let size = Vec2::from(kind.size).abs().max(Vec2::splat(0.001));
        let table = berries.table_mut(*id);
        for row in 0..table.len() {
            let bigger = table.stretch(row).map_or(Vec2::ONE, |_| table.looks()[row].size.abs() / size);
            let half = (half * bigger).max(Vec2::splat(0.5));
            let n = |c: usize| table.column(c)[row];
            let (at, lift) = (Vec2::new(n(X), n(Y)), falls * n(swims).max(0.0));
            let (mut speed, mut turn) = (Vec2::new(n(vx), n(vy)), spin.map_or(0.0, n));
            let mut most = 0.0f32;
            // Something that turns is looked at in four parts, so the side that is deeper is lifted more.
            let way = Vec2::from_angle(n(ANGLE).to_radians());
            let parts: &[Vec2] = if spin.is_some() { &[Vec2::new(-0.5, -0.5), Vec2::new(0.5, -0.5), Vec2::new(-0.5, 0.5), Vec2::new(0.5, 0.5)] } else { &[Vec2::ZERO] };
            for water in &waters {
                let far = (at - water.middle).abs() - water.half;
                if far.x > half.length() || far.y > half.length() + water.waves.abs() {
                    continue;
                }
                let part = if spin.is_some() { half * 0.5 } else { half };
                let high = if spin.is_some() { way.y.abs() * part.x + way.x.abs() * part.y } else { part.y };
                let (mut all, mut twist) = (0.0, 0.0);
                for p in parts {
                    let arm = if spin.is_some() { way.rotate(*p * half) } else { Vec2::ZERO };
                    let covered = water.covers(at + arm, high, time) / parts.len() as f32;
                    (all, twist) = (all + covered, twist + covered * arm.x);
                }
                if all <= 0.0 {
                    continue;
                }
                most = most.max(all);
                let stream = Vec2::new(water.flow, 0.0);
                let slow = |more: f32| (-(SLOW + more + (speed - stream).length() * SPLASH) * all * dt).exp();
                let (side, up) = (slow(0.0), if water.above { slow(0.0) } else { slow(CALM) });
                speed = stream + (speed - stream) * Vec2::new(side, up);
                if !water.above {
                    speed.y += lift * all * dt;
                    // How hard it is to turn, for each bit of weight.
                    let heavy = if kind.half.is_none() { half.x * half.x * 0.5 } else { half.length_squared() / 3.0 };
                    turn += (lift * twist * dt / heavy).to_degrees();
                }
                turn *= (-STEADY * all * dt).exp();
            }
            table.column_mut(wet)[row] = most;
            if most > 0.0 && speed.is_finite() && turn.is_finite() {
                (table.column_mut(vx)[row], table.column_mut(vy)[row]) = (speed.x, speed.y);
                if let Some(spin) = spin {
                    table.column_mut(spin)[row] = turn;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::world::{Pictures, World};
    use boltberry::{ANGLE, Berries, X, Y};
    use boltberry_script::Program;

    struct Test(Berries, World);

    impl Test {
        fn new(script: &str) -> Self {
            let mut berries = Berries::default();
            let program = Program::new(&[script]).unwrap_or_else(|e| panic!("line {}: {}", e.at.line, e.message));
            let world = World::new(program, &mut berries, &Pictures::default(), 1);
            Self(berries, world)
        }

        fn run(&mut self, seconds: f32) {
            for _ in 0..(seconds * 60.0) as usize {
                self.1.step(&mut self.0, 1.0 / 60.0);
            }
        }

        fn get(&self, kind: usize, column: usize) -> f32 {
            self.0.table(self.1.kinds()[kind]).column(column)[0]
        }

        fn named(&self, kind: usize, name: &str) -> f32 {
            self.get(kind, super::place(&self.1.program().kinds[kind], name))
        }
    }

    const LAKE: &str = "berry Lake\n  size 2000 400\n  water\n  waves 0\n  flow 0\n";

    #[test]
    fn light_things_swim_and_heavy_ones_sink() {
        for (swims, low, high, wet) in [("swims", -4.0, 4.0, 0.5), ("swims 4", 6.0, 14.0, 0.25), ("swims 0.5", -900.0, -150.0, 1.0)] {
            let mut t = Test::new(&format!("game\n  start\n    make Lake at 0, -200\n    make Crate at 0, 100\nberry Crate\n  size 40\n  box 40 40\n  physics\n  {swims}\n{LAKE}"));
            t.run(0.2);
            assert_eq!(t.named(0, "wet"), 0.0);
            t.run(if wet == 1.0 { 1.4 } else { 12.0 });
            let y = t.get(0, Y);
            assert!((low..high).contains(&y), "{swims}: {y}");
            assert!((t.named(0, "wet") - wet).abs() < 0.1, "{swims}: {}", t.named(0, "wet"));
        }
    }

    #[test]
    fn a_plank_lies_flat_and_goes_with_the_water() {
        let lake = LAKE.replace("flow 0", "flow 60");
        let mut t = Test::new(&format!("game\n  start\n    make Lake at 0, -200\n    make Plank at 0, 30\n      angle = 50\nberry Plank\n  size 120 16\n  box 120 16\n  physics\n  turns\n  swims\n{lake}"));
        t.run(8.0);
        let angle = t.get(0, ANGLE).rem_euclid(180.0);
        assert!(angle.min(180.0 - angle) < 4.0, "it lies at {angle}");
        assert!(t.get(0, Y).abs() < 5.0 && (150.0..480.0).contains(&t.get(0, X)), "{} {}", t.get(0, X), t.get(0, Y));
    }

    #[test]
    fn a_river_from_above_takes_things_along() {
        let mut t = Test::new("game\n  gravity 0\n  start\n    make River\n    make Leaf\nberry Leaf\n  size 10\n  physics\n  swims\nberry River\n  size 1000 200\n  water from above\n  flow 50\n");
        t.run(4.0);
        assert!((120.0..200.0).contains(&t.get(0, X)) && t.get(0, Y) == 0.0, "{}", t.get(0, X));
        assert_eq!(t.named(0, "wet"), 1.0);
        t.run(20.0);
        assert_eq!(t.named(0, "wet"), 0.0, "it left the river");
    }
}
