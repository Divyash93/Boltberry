//! Wind that blows in a box, and magnets that pull.

use crate::world::half_of;
use boltberry::{ANGLE, Berries, Berry, KindId, Vec2, X, Y};
use boltberry_script::{Body, KindInfo, Program};

struct Zone {
    kind: usize,
    berry: Option<Berry>,
    at: Vec2,
    how: How,
}

enum How {
    /// Half of its box, how it is turned, and how quickly it makes things faster.
    Wind(Vec2, Vec2, Vec2),
    /// How strong and how far.
    Magnet(f32, f32),
}

impl Zone {
    /// How much faster something with a weight of 1 gets here in each second.
    fn push(&self, at: Vec2) -> Vec2 {
        let far = self.at - at;
        match self.how {
            How::Wind(half, turn, wind) => {
                let seen = turn.rotate(-far * Vec2::new(1.0, -1.0)) * Vec2::new(1.0, -1.0);
                if seen.abs().cmple(half).all() { wind } else { Vec2::ZERO }
            }
            How::Magnet(strong, reach) => {
                let long = far.length();
                // Weaker far away. Very near it lets go, or things would shake there.
                if long >= reach || long < 0.001 { Vec2::ZERO } else { far / long * strong * (1.0 - long / reach) * (long / (reach * 0.1)).min(1.0) }
            }
        }
    }
}

fn place(kind: &KindInfo, name: &str) -> usize {
    kind.columns.iter().position(|c| c.0 == name).expect("always there")
}

/// Call it before the physics of a frame.
pub fn step(program: &Program, kinds: &[KindId], berries: &mut Berries, dt: f32) {
    if !program.kinds.iter().any(|k| k.wind.is_some() || k.magnet.is_some()) || !(dt > 0.0) {
        return;
    }
    let mut zones = Vec::new();
    for (i, (info, id)) in program.kinds.iter().zip(kinds).enumerate() {
        let table = berries.table(*id);
        let values = [info.wind.map(|_| place(info, "wind")), info.magnet.map(|_| place(info, "magnet"))];
        for row in (0..table.len()).filter(|r| !table.is_leaving(*r)) {
            let n = |c: usize| table.column(c)[row];
            let at = Vec2::new(n(X), n(Y));
            let berry = berries.name(*id, row);
            if let (Some(way), Some(wind)) = (info.wind, values[0]) && n(wind) != 0.0 {
                let turn = Vec2::from_angle(n(ANGLE).to_radians());
                let blows = Vec2::from_angle((n(ANGLE) + way).to_radians()) * n(wind);
                zones.push(Zone { kind: i, berry, at, how: How::Wind(half_of(info, table, row), turn, blows) });
            }
            if let (Some(reach), Some(strong)) = (info.magnet, values[1]) && n(strong) != 0.0 {
                zones.push(Zone { kind: i, berry, at, how: How::Magnet(n(strong), reach) });
            }
        }
    }
    zones.retain(|z| z.at.is_finite());
    for (i, (info, id)) in program.kinds.iter().zip(kinds).enumerate().filter(|(_, k)| k.0.body == Body::Physics) {
        let near: Vec<&Zone> = zones.iter().filter(|z| !info.ignores.contains(&z.kind) && !program.kinds[z.kind].ignores.contains(&i)).collect();
        if near.is_empty() {
            continue;
        }
        let [vx, vy] = ["vx", "vy"].map(|n| place(info, n));
        for row in 0..berries.table(*id).len() {
            let me = berries.name(*id, row);
            let table = berries.table_mut(*id);
            let at = Vec2::new(table.column(X)[row], table.column(Y)[row]);
            let push: Vec2 = near.iter().filter(|z| z.berry != me).map(|z| z.push(at)).sum();
            let faster = push * dt / info.weight;
            if faster != Vec2::ZERO && faster.is_finite() {
                table.column_mut(vx)[row] += faster.x;
                table.column_mut(vy)[row] += faster.y;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::world::{Pictures, World};
    use boltberry::{ANGLE, Berries, Vec2, X, Y};
    use boltberry_script::Program;

    struct Test(Berries, World);

    impl Test {
        fn new(script: &str) -> Self {
            let mut berries = Berries::default();
            let program = Program::new(&[script]).unwrap_or_else(|e| panic!("line {}: {}", e.at.line, e.message));
            let mut world = World::new(program, &mut berries, &Pictures::default(), 1);
            world.point(Vec2::new(800.0, 600.0), Vec2::new(400.0, 300.0), 0.0);
            Self(berries, world)
        }

        fn run(&mut self, seconds: f32) {
            for _ in 0..(seconds * 60.0).round() as usize {
                let dt = self.1.speed() / 60.0;
                self.1.step(&mut self.0, dt);
            }
        }

        fn get(&self, kind: usize, column: usize) -> f32 {
            self.0.table(self.1.kinds()[kind]).column(column)[0]
        }

        fn shared(&self, name: &str) -> f32 {
            self.1.ctx.host.shared[self.1.program().find(name).unwrap()]
        }
    }

    const LEAF: &str = "berry Leaf\n  size 10\n  physics\n";

    #[test]
    fn wind_blows_only_in_its_box_and_turns_with_it() {
        let fan = "game\n  gravity 0\n  start\n    make Leaf\n    make Leaf at 0, 300\n    make Fan\n      angle = 90\n";
        let mut t = Test::new(&format!("{fan}{LEAF}berry Fan\n  size 200 100\n  wind 100\n"));
        t.run(1.0);
        // The fan is turned, so its box is 100 wide and 200 high, and it blows up.
        let table = t.0.table(t.1.kinds()[0]);
        assert!(table.column(X)[0].abs() < 0.1 && (45.0..55.0).contains(&table.column(Y)[0]), "{}", table.column(Y)[0]);
        assert_eq!(table.column(Y)[1], 300.0);
    }

    #[test]
    fn magnets_pull_and_push_what_is_near() {
        for (strong, low, high) in [(800, -60.0, 60.0), (-800, 130.0, 400.0)] {
            let mut t = Test::new(&format!("game\n  gravity 0\n  start\n    make Leaf at 100, 0\n    make Pole\n    make Leaf at 0, 500\n{LEAF}berry Pole\n  size 10\n  magnet {strong} 300\n"));
            t.run(0.6);
            let table = t.0.table(t.1.kinds()[0]);
            assert!((low..high).contains(&table.column(X)[0]), "{strong}: {}", table.column(X)[0]);
            assert_eq!(table.column(Y)[1], 500.0);
        }
    }

    #[test]
    fn what_ignores_the_wind_stays() {
        let mut t = Test::new("game\n  gravity 0\n  start\n    make Fan\n    make Stone\nberry Stone\n  size 10\n  physics\n  ignore Fan\nberry Fan\n  size 200\n  wind 500 90\n");
        t.run(0.5);
        assert_eq!(t.get(0, Y), 0.0);
    }

    #[test]
    fn time_can_be_slow() {
        let script = "game\n  way = 0\n  start\n    time.speed = 0.25\n  every frame\n    way += dt\n";
        let mut t = Test::new(script);
        t.run(1.0);
        assert!((0.24..0.3).contains(&t.shared("way")), "{}", t.shared("way"));
    }

    #[test]
    fn a_script_knows_if_something_is_tied() {
        let script = "game\n  start\n    make Hook at 0, 100\n    make Ball at 0, 50\n      tie to Hook rope 60 breaks 3\nberry Hook\n  size 10\nberry Ball\n  size 10\n  physics\n  held = 9\n  every frame\n    held = tied\n    if time > 1\n      untie\n";
        let mut t = Test::new(script);
        t.run(0.5);
        let held = super::place(&t.1.program().kinds[1], "held");
        assert_eq!(t.get(1, held), 1.0);
        t.run(1.0);
        assert_eq!(t.get(1, held), 0.0);
    }

    #[test]
    fn a_door_can_be_switched_off_and_on() {
        let script = "game\n  start\n    make Door\n    make Ball at 0, 30\nberry Door\n  size 100 10\n  box 100 10\n  solid\n  every frame\n    solid = time < 1 or time > 3\nberry Ball\n  size 10\n  physics\n";
        let mut t = Test::new(script);
        t.run(0.9);
        assert!((t.get(1, Y) - 10.0).abs() < 1.0);
        t.run(1.0);
        assert!(t.get(1, Y) < -100.0, "it fell through");
        // The same for something with physics: it stays where it is.
        let mut t = Test::new("game\n  start\n    make Ball\nberry Ball\n  size 10\n  physics\n  every frame\n    solid = 0\n");
        t.run(1.0);
        assert_eq!(t.get(0, Y), 0.0);
    }

    #[test]
    fn two_loose_beams_stay_welded() {
        let script = "game\n  start\n    make Floor at 0, -100\n    make Beam at -30, 0\n      angle = 20\n    make Beam at 30, 0\n      angle = 20\n      tie to last weld\nberry Floor\n  size 900 40\n  box 900 40\n  solid\nberry Beam\n  size 60 14\n  box 60 14\n  physics\n  turns\n";
        let mut t = Test::new(script);
        for frame in 0..240 {
            t.run(1.0 / 60.0);
            let table = t.0.table(t.1.kinds()[1]);
            let [x, y, angle] = [X, Y, ANGLE].map(|c| table.column(c));
            let far = Vec2::new(x[1] - x[0], y[1] - y[0]).length();
            assert!((far - 60.0).abs() < 3.0 && (angle[0] - angle[1]).abs() < 4.0, "{frame}: {x:?} {y:?} {angle:?}");
            assert!(y[0] > -90.0 && x[0].abs() < 100.0, "{frame}: {x:?} {y:?}");
        }
    }

    #[test]
    fn slides_hinges_and_welds() {
        let script = "game\n  start\n    make Rail\n    make Lift at 0, 0\n      tie to Rail slide 90 from -80 to 0\n    make Flap at 230, 0\n      tie to Rail hinge at 200, 0 from -30 to 30\n    make Arm at -230, 0\n      tie to Rail weld\n\
            berry Rail\n  size 400 4\n  box 400 4\n  solid\nberry Lift\n  size 10\n  physics\nberry Flap\n  size 60 6\n  box 60 6\n  physics\n  turns\nberry Arm\n  size 60 6\n  box 60 6\n  physics\n  turns\n";
        let mut t = Test::new(script);
        t.run(3.0);
        assert!((t.get(1, Y) + 80.0).abs() < 1.0 && t.get(1, X).abs() < 0.5, "{}", t.get(1, Y));
        assert!((t.get(2, ANGLE) + 30.0).abs() < 2.0, "{}", t.get(2, ANGLE));
        assert!(t.get(3, ANGLE).abs() < 2.0 && t.get(3, Y).abs() < 2.0, "{} {}", t.get(3, ANGLE), t.get(3, Y));
    }

    #[test]
    fn what_is_outside_of_its_frame_can_not_be_clicked() {
        let script = |x: i32| format!("game\n  clicks = 0\n  start\n    make Window at {x}, 0\n    make Row\nberry Window\n  size 100\nberry Row\n  size 40\n  inside Window\n  every frame\n    if clicked\n      clicks += 1\n");
        for (x, clicks) in [(0, 1.0), (300, 0.0)] {
            let mut t = Test::new(&script(x));
            t.run(0.1);
            let mouse = boltberry_script::KEYS.iter().position(|k| *k == "mouse").unwrap();
            t.1.ctx.host.keys[mouse + boltberry_script::KEYS.len()] = 1;
            t.run(1.0 / 60.0);
            assert_eq!(t.shared("clicks"), clicks);
        }
    }

    #[test]
    fn options_go_round() {
        let mut t = Test::new("game\n  hard = 1\n  start\n    make Choice\nberry Choice\n  options hard \"Easy\" \"Normal\" \"Hard\"\n");
        t.run(0.1);
        let mouse = boltberry_script::KEYS.iter().position(|k| *k == "mouse").unwrap() + boltberry_script::KEYS.len();
        let mut click = |x: f32| {
            t.1.point(Vec2::new(800.0, 600.0), Vec2::new(x, 300.0), 0.0);
            t.1.ctx.host.keys[mouse] = 1;
            t.run(1.0 / 60.0);
            t.1.ctx.host.keys[mouse] = 0;
            t.shared("hard")
        };
        assert_eq!([400.0, 500.0, 400.0, 290.0].map(&mut click), [2.0, 3.0, 1.0, 3.0]);
    }
}
