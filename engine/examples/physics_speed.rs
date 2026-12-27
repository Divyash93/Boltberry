//! How long does one frame of physics take? Run it with:
//! cargo run --release -p boltberry --example physics_speed

use boltberry::*;
use std::time::Instant;

/// The columns of a berry with physics: speed, if it stands on something, and how fast it turns.
const SPEED: [usize; 2] = [OWN, OWN + 1];
const GROUND: usize = OWN + 2;
const SPIN: usize = OWN + 3;

/// How the things are at the beginning.
#[derive(Clone, Copy, PartialEq)]
enum Begin {
    Towers,
    Pile,
    Falling,
}

fn measure(many: usize, name: &str, shape: Shape, begin: Begin, turns: bool) {
    let mut berries = Berries::default();
    let mut kind = |fields: Vec<f32>| {
        berries.add_kind(Kind {
            texture: TextureId::default(),
            blend: Blend::Soft,
            layer: 0.0,
            look: Look::new(Vec2::ONE),
            reach: 0.0,
            half: None,
            fields,
            visible: true,
            fixed: false,
        })
    };
    let (things, walls) = (kind(vec![0.0; 3 + turns as usize]), kind(Vec::new()));
    let moves = Moves::Free { speed: SPEED, ground: GROUND, weight: 1.0, falls: 1.0 };
    let tile = Shape::Box(Vec2::splat(16.0));
    let bodies = [
        Body { bounce: 0.2, friction: 0.3, turns: turns.then_some(SPIN), ..Body::new(things, shape, moves) },
        Body::new(walls, tile, Moves::Solid),
    ];
    // A floor of tiles with a wall at both ends.
    let across = if begin == Begin::Pile { many / 25 } else { many / 10 };
    let wide = across as f32 * 12.0;
    for i in 0..=(wide / 32.0) as usize + 1 {
        berries.table_mut(walls).add(i as f32 * 32.0 - 16.0, -16.0);
    }
    for i in 0..40 {
        berries.table_mut(walls).add(-32.0, i as f32 * 32.0);
        berries.table_mut(walls).add(wide + 32.0, i as f32 * 32.0);
    }
    // In a game, neighbours are not next to each other in the computer's memory. In a pile here too.
    let mut random = 7u32;
    for i in 0..many {
        let (x, y) = if begin == Begin::Pile {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((random >> 8) as f32 / (1 << 24) as f32 * wide, (i * 7919 % many) as f32 / many as f32 * 500.0 + 5.0)
        } else {
            ((i % across) as f32 * 12.0 + (i * 7 % 5) as f32 * 0.3, (i / across) as f32 * 11.0 + 5.0)
        };
        berries.table_mut(things).add(x, if begin == Begin::Falling { y + 5000.0 } else { y });
    }
    let mut times: Vec<f64> = Vec::new();
    for frame in 0..240 {
        let start = Instant::now();
        berries.physics(&bodies, 900.0, 1.0 / 60.0);
        if frame >= 120 {
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
    }
    times.sort_by(f64::total_cmp);
    let what = match begin {
        Begin::Towers => "in towers of 10",
        Begin::Pile => "in one wild pile",
        Begin::Falling => "falling freely",
    };
    let turns = if turns { "that turn" } else { "" };
    println!("{many:>7} {name:<8} {turns:<9} {what:<17} {:>7.2} ms, the fastest frame {:>7.2} ms", times[60], times[0]);
}

fn main() {
    println!("One frame at 60 frames per second has 16.67 ms for everything.");
    let shapes = [
        ("balls", Shape::Round(5.0)),
        ("boxes", Shape::Box(Vec2::splat(5.0))),
        ("capsules", Shape::Capsule(Vec2::new(4.0, 6.0))),
    ];
    // With a number, only that many: physics_speed 10000
    let only: Option<usize> = std::env::args().nth(1).and_then(|n| n.parse().ok());
    for many in only.map_or(vec![1_000, 10_000, 30_000], |n| vec![n]) {
        for (name, shape) in shapes {
            for begin in [Begin::Towers, Begin::Pile, Begin::Falling] {
                measure(many, name, shape, begin, false);
            }
        }
        for (name, shape) in &shapes[..2] {
            for begin in [Begin::Towers, Begin::Pile] {
                measure(many, name, *shape, begin, true);
            }
        }
    }
}
