//! Small games to begin with. Each one can be played at once and is easy to change.

use super::signs::Sign;

pub struct Starter {
    pub name: &'static str,
    pub help: &'static str,
    /// What to do when it was made.
    pub ready: &'static str,
    pub sign: Sign,
    /// Names and texts of its files. TITLE becomes the name of the game.
    pub files: &'static [(&'static str, &'static str)],
}

pub const STARTERS: &[Starter] = &[
    Starter {
        name: "Empty",
        help: "Nothing in it yet.",
        ready: "Your new game is ready. Press \"New berry\" to begin",
        sign: Sign::File,
        files: &[("game.berry", "game\n  title \"TITLE\"\n  size 960 640\n  background 28 26 38\n")],
    },
    Starter {
        name: "Player",
        help: "One player that moves with the arrow keys.",
        ready: "Your new game is ready. Press Play and use the arrow keys",
        sign: Sign::Keys,
        files: &[
            ("game.berry", "game
  title \"TITLE\"
  size 960 640
  background 28 26 38

  start
    make Player at 0, 0
"),
            ("player.berry", "berry Player
  picture ball
  color 255 205 60
  size 48
  speed = 300

  every frame
    if key left or key a
      x -= speed * dt
    if key right or key d
      x += speed * dt
    if key up or key w
      y += speed * dt
    if key down or key s
      y -= speed * dt
"),
        ],
    },
    Starter {
        name: "Jump and run",
        help: "Three levels with coins, planks and slimes. Arrow keys and space.",
        ready: "Your new game is ready. Press Play, run with the arrow keys and jump with space",
        sign: Sign::Follow,
        files: &[
            ("game.berry", include_str!("starters/run/game.berry")),
            ("levels.berry", include_str!("starters/run/levels.berry")),
            ("player.berry", include_str!("starters/run/player.berry")),
            ("things.berry", include_str!("starters/run/things.berry")),
            ("texts.berry", include_str!("starters/run/texts.berry")),
        ],
    },
    Starter {
        name: "Space shooter",
        help: "Shoot the rocks. They get faster, and your best score is kept.",
        ready: "Your new game is ready. Press Play, fly with the arrow keys and hold space to shoot",
        sign: Sign::Shoot,
        files: &[
            ("game.berry", include_str!("starters/space/game.berry")),
            ("ship.berry", include_str!("starters/space/ship.berry")),
            ("things.berry", include_str!("starters/space/things.berry")),
            ("texts.berry", include_str!("starters/space/texts.berry")),
        ],
    },
    Starter {
        name: "Pop the balls",
        help: "Click the falling balls before the box is full. With a menu.",
        ready: "Your new game is ready. Press Play and click the balls, but no bombs",
        sign: Sign::Destroyed,
        files: &[
            ("game.berry", include_str!("starters/pop/game.berry")),
            ("balls.berry", include_str!("starters/pop/balls.berry")),
            ("things.berry", include_str!("starters/pop/things.berry")),
        ],
    },
    Starter {
        name: "Toy box",
        help: "Drop crates and balls with the mouse. A place to try physics.",
        ready: "Your new game is ready. Press Play and click to drop things",
        sign: Sign::Bounce,
        files: &[
            ("game.berry", include_str!("starters/toys/game.berry")),
            ("things.berry", include_str!("starters/toys/things.berry")),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::World;
    use boltberry::{Berries, Vec2};
    use boltberry_script::{KEYS, Program};

    const WINDOW: Vec2 = Vec2::new(960.0, 640.0);

    /// Somebody who plays a starter.
    struct Player {
        berries: Berries,
        world: World,
        /// Where the mouse is in the world.
        mouse: Vec2,
        held: Vec<&'static str>,
    }

    impl Player {
        fn new(name: &str) -> Self {
            let starter = STARTERS.iter().find(|s| s.name == name).unwrap();
            let mut texts: Vec<&str> = starter.files.iter().map(|f| f.1).collect();
            // The game only counts its levels when a script asks for the number.
            if texts.iter().any(|t| t.contains("\nlevel ")) {
                texts.push("berry Asks\n  n = 0\n  every frame\n    n = level\n");
            }
            let program = Program::new(&texts).unwrap_or_else(|e| panic!("{}: {}", e.at.line, e.message));
            let mut berries = Berries::default();
            let world = World::new(program, &mut berries, &Default::default(), 5);
            Self { berries, world, mouse: Vec2::new(0.0, -5000.0), held: Vec::new() }
        }

        /// One frame with these keys held. `mouse` and `rightmouse` are keys too.
        fn frame(&mut self, keys: &[&'static str]) {
            let host = &mut self.world.ctx.host;
            for (i, key) in KEYS.iter().enumerate() {
                let down = keys.contains(key);
                host.keys[i] = down as u8;
                host.keys[i + KEYS.len()] = (down && !self.held.contains(key)) as u8;
            }
            self.held = keys.to_vec();
            let eye = self.world.views(WINDOW)[0].center;
            self.world.point(WINDOW, (self.mouse - eye) * Vec2::new(1.0, -1.0) + WINDOW * 0.5, 0.0);
            self.world.step(&mut self.berries, 1.0 / 60.0);
            self.berries.tidy();
            assert_eq!(self.world.problem, None);
            self.world.ctx.host.played.clear();
        }

        fn click(&mut self, at: Vec2) {
            self.mouse = at;
            self.frame(&["mouse"]);
            self.frame(&[]);
        }

        fn shared(&self, name: &str) -> f32 {
            self.world.ctx.host.shared[self.world.program().find(name).unwrap()]
        }

        fn values(&self, kind: &str, name: &str) -> Vec<f32> {
            let i = self.world.program().kinds.iter().position(|k| k.name == kind).unwrap();
            let c = self.world.program().kinds[i].columns.iter().position(|c| c.0 == name).unwrap();
            self.berries.table(self.world.kinds()[i]).column(c).to_vec()
        }

        fn places(&self, kind: &str) -> Vec<Vec2> {
            self.values(kind, "x").into_iter().zip(self.values(kind, "y")).map(Vec2::from).collect()
        }

        fn level(&self) -> f32 {
            self.shared("level number")
        }
    }

    /// Runs to the right and jumps when something is in the way.
    fn run_to_the_flag(p: &mut Player) {
        let level = p.level();
        let (mut lost, mut waited) = (0, 0);
        for _ in 0..60 * 60 {
            let Some(me) = p.places("Player").first().copied() else { panic!("no player in level {level}") };
            let stands = p.values("Player", "ground")[0] > 0.0;
            // Is there something to stand on, `far` in front of its feet and not much deeper?
            let floor = |far: f32, deep: f32| {
                let on = |kind: &str, half: Vec2| {
                    p.places(kind).iter().any(|at| {
                        let top = at.y + half.y - (me.y - 23.0);
                        (me.x + far - at.x).abs() < half.x && top < 6.0 && top > -deep
                    })
                };
                on("Ground", Vec2::new(240.0, 40.0)) || on("Plank", Vec2::new(65.0, 7.0)) || on("Lift", Vec2::new(65.0, 7.0))
                    || on("Block", Vec2::splat(20.0))
            };
            let near = |kind: &str, far: f32| {
                p.places(kind).iter().any(|at| at.x > me.x - 10.0 && at.x < me.x + far && (at.y - me.y).abs() < 30.0)
            };
            let edge = stands && !floor(20.0, 130.0);
            // Do not jump off before a lift is low enough.
            let lift = p.places("Lift").into_iter().filter(|at| at.x > me.x + 70.0).min_by(|a, b| a.x.total_cmp(&b.x));
            let wait = edge && lift.is_some_and(|at| at.x < me.x + 260.0 && at.y > me.y + 60.0);
            let jump = stands && !wait && (edge || near("Slime", 85.0) || near("Block", 60.0));
            waited += wait as usize;
            // In the air it comes down on what is under it, if a gap follows.
            let land = !stands && p.values("Player", "vy")[0] < 0.0 && floor(0.0, 300.0) && !floor(60.0, 300.0);
            let coins = p.shared("coins");
            p.frame(match (wait || land, jump) {
                (true, _) => &[],
                (_, true) => &["right", "space"],
                _ => &["right"],
            });
            if p.level() != level {
                println!("level {level}: {coins} coins, lost {lost} times, waited {waited} frames");
                return;
            }
            if p.places("Player")[0].x < -1000.0 && me.x > -900.0 {
                lost += 1;
                assert!(lost < 10, "level {level} is too hard, the last time at {me}");
            }
            assert!(p.shared("coins") >= coins || lost > 0);
        }
        panic!("level {level} has no end, still at {:?}", p.places("Player"));
    }

    #[test]
    fn jump_and_run_can_be_won() {
        let mut p = Player::new("Jump and run");
        p.frame(&[]);
        for level in 1..=3 {
            assert_eq!((p.level(), p.shared("coins")), (level as f32, 0.0));
            run_to_the_flag(&mut p);
        }
        assert_eq!((p.level(), p.places("Winner").len(), p.places("Info").len()), (4.0, 1, 1));
        p.frame(&[]);
        let best = p.shared("best");
        assert!(best > 10.0 && p.world.saved() == format!("best {best}\n"));
        p.frame(&["enter"]);
        p.frame(&[]);
        assert_eq!((p.level(), p.shared("best"), p.places("Winner").len()), (1.0, best, 0));
        assert!(p.shared("seconds") < 1.0);
        // Falling down begins the level again.
        p.frame(&["right", "space"]);
        for _ in 0..600 {
            p.frame(&["right"]);
            assert!(p.places("Player")[0].y > -430.0);
        }
        assert_eq!(p.level(), 1.0);
        // And the world has an end on the left.
        for _ in 0..600 {
            p.frame(&["left"]);
        }
        assert!((p.places("Player")[0].x + 1180.0).abs() < 5.0);
    }

    #[test]
    fn coins_and_slimes_work_in_jump_and_run() {
        let mut p = Player::new("Jump and run");
        p.frame(&[]);
        let coins = p.places("Coin").len();
        while p.places("Player")[0].x < -760.0 {
            p.frame(&["right"]);
        }
        assert_eq!((p.shared("coins"), p.places("Coin").len()), (1.0, coins - 1));
        // Every coin can be reached with a jump from something that is under it.
        for level in 1..=3 {
            let stands: Vec<(Vec2, Vec2)> = [("Ground", 240.0, 40.0), ("Plank", 65.0, 7.0), ("Lift", 65.0, 7.0), ("Block", 20.0, 20.0)]
                .iter()
                .flat_map(|(kind, w, h)| p.places(kind).into_iter().map(|at| (at, Vec2::new(*w, *h))))
                .collect();
            for coin in p.places("Coin") {
                // Over a gap it can be reached while jumping across.
                let near = |(at, half): &(Vec2, Vec2)| (coin.x - at.x).abs() < half.x + 100.0 && (20.0..220.0).contains(&(coin.y - at.y - half.y));
                assert!(stands.iter().any(near), "level {level}: the coin at {coin} is too high");
            }
            run_to_the_flag(&mut p);
        }
    }

    #[test]
    fn space_shooter_keeps_the_best_score() {
        let mut p = Player::new("Space shooter");
        let mut scores = Vec::new();
        for round in 0..3 {
            for _ in 0..60 * 90 {
                let Some(me) = p.places("Ship").first().copied() else {
                    p.frame(&[]);
                    if p.places("Again").is_empty() { continue } else { break }
                };
                // Under the lowest rock that is still in front of it.
                let target = p.places("Rock").into_iter().filter(|r| r.y > me.y).min_by(|a, b| a.y.total_cmp(&b.y));
                let way = target.map_or(0.0, |r| r.x - me.x);
                // The second time it does not move, so it loses.
                p.frame(match way {
                    _ if round == 1 => &["space"],
                    ..-8.0 => &["left", "space"],
                    8.0.. => &["right", "space"],
                    _ => &["space"],
                });
                assert!(me.x.abs() <= 450.0 && p.places("Spark").len() < 400);
            }
            assert_eq!(p.places("Again").len(), 1, "round {round} never ends, score {}", p.shared("score"));
            scores.push(p.shared("score"));
            let best = scores.iter().copied().fold(0.0, f32::max);
            assert_eq!((p.shared("best"), p.world.saved()), (best, format!("best {best}\n")));
            p.frame(&["enter"]);
            assert_eq!((p.shared("score"), p.places("Ship").len(), p.places("Again").len()), (0.0, 1, 0));
        }
        println!("scores {scores:?}");
        assert!(scores[0] > 10.0);
    }

    #[test]
    fn balls_can_be_popped() {
        let mut p = Player::new("Pop the balls");
        // Menus have texts, and texts need to be written once to be as wide as they are.
        let mut letters = boltberry::Letters::new(Default::default());
        let mut write = |p: &mut Player| {
            p.frame(&[]);
            let views = p.world.views(WINDOW);
            p.world.write(&mut p.berries, &mut letters, views);
        };
        write(&mut p);
        p.click(Vec2::new(0.0, 200.0));
        assert_eq!(p.level(), 1.0);
        p.click(Vec2::new(0.0, -20.0));
        assert_eq!(p.level(), 2.0);
        // Pops the lowest ball a bit more than once each second.
        for frame in 0..60 * 30 {
            let balls = p.places("Ball");
            let lowest = balls.iter().copied().filter(|b| b.y < 300.0).min_by(|a, b| a.y.total_cmp(&b.y));
            let bombs = p.places("Bomb");
            let safe = |b: &Vec2| bombs.iter().all(|o| (*o - *b).abs().max_element() > 32.0);
            match lowest.filter(safe) {
                Some(ball) if frame % 25 == 0 => p.click(ball),
                _ => p.frame(&[]),
            }
            assert!(p.places("Ball").iter().all(|b| b.x.abs() < 262.0 && b.y > -282.0), "a ball left the box");
            assert_eq!(p.level(), 2.0);
        }
        let score = p.shared("score");
        assert!(score > 20.0, "{score}");
        // Without any clicks the box gets full.
        for _ in 0..60 * 90 {
            p.frame(&[]);
            assert!(p.places("Ball").iter().all(|b| b.x.abs() < 262.0 && b.y > -282.0), "a ball left the box");
            if p.level() == 3.0 {
                break;
            }
        }
        assert_eq!((p.level(), p.shared("best"), p.places("Ball").len()), (3.0, score, 0));
        write(&mut p);
        p.click(Vec2::new(0.0, -20.0));
        assert_eq!((p.level(), p.shared("score"), p.shared("best"), p.places("Wall").len()), (2.0, 0.0, score, 2));
        // A bomb ends it.
        while p.places("Bomb").iter().all(|b| b.y > 200.0) {
            p.frame(&[]);
        }
        let bomb = p.places("Bomb").into_iter().find(|b| b.y <= 200.0).unwrap();
        p.click(bomb);
        assert_eq!(p.level(), 3.0);
    }

    #[test]
    fn toys_drop_where_the_mouse_is() {
        let mut p = Player::new("Toy box");
        p.frame(&[]);
        assert_eq!(p.places("Crate").len(), 3);
        p.click(Vec2::new(300.0, 200.0));
        assert!(p.places("Crate").iter().any(|c| (*c - Vec2::new(300.0, 200.0)).length() < 5.0));
        p.mouse = Vec2::new(-100.0, 250.0);
        p.frame(&["rightmouse"]);
        assert_eq!((p.places("Crate").len(), p.places("Ball").len()), (4, 1));
        p.frame(&["space"]);
        for _ in 0..60 * 10 {
            p.frame(&[]);
        }
        // The crate lies still on the shelf, and nothing is inside the floor.
        assert!(p.places("Crate").iter().any(|c| (*c - Vec2::new(300.0, 70.0)).length() < 40.0), "{:?}", p.places("Crate"));
        assert!(p.places("Ball").iter().all(|b| b.x.abs() > 400.0 || b.y > -260.0), "{:?}", p.places("Ball"));
        p.frame(&["r"]);
        assert_eq!((p.places("Crate").len(), p.places("Ball").len()), (3, 0));
    }

    #[test]
    fn every_starter_works() {
        for starter in STARTERS {
            let texts: Vec<&str> = starter.files.iter().map(|f| f.1).collect();
            if let Err(e) = Program::new(&texts) {
                panic!("{}, {}, line {}: {}", starter.name, starter.files[e.at.file].0, e.at.line, e.message);
            }
        }
    }
}
