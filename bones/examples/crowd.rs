//! Measures how long many characters take per frame.
//! `cargo run --release --example crowd [skeleton file]`

use boltberry_bones::{Character, Skeleton, Triangles};
use std::sync::Arc;
use std::time::Instant;

const FRAMES: usize = 60;

/// Runs one step per frame and returns the middle time and the shortest time in milliseconds.
fn measure(mut step: impl FnMut()) -> (f32, f32) {
    let mut times: Vec<f32> = (0..FRAMES)
        .map(|_| {
            let start = Instant::now();
            step();
            start.elapsed().as_secs_f32() * 1000.0
        })
        .collect();
    times.sort_by(f32::total_cmp);
    (times[FRAMES / 2], times[0])
}

fn main() -> Result<(), String> {
    let own = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/rigs/showcase.json");
    let path = std::env::args().nth(1).unwrap_or(own.into());
    let skeleton = Arc::new(Skeleton::load(&path)?);
    let names: Vec<String> = skeleton.animation_names().map(String::from).collect();
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    println!("{} bones, {} slots, {} animations", skeleton.bones().len(), skeleton.slots().len(), names.len());
    println!("Milliseconds per frame, usual (best)");

    for count in [100usize, 1000, 5000] {
        let mut crowd: Vec<Character> = (0..count).map(|_| Character::new(skeleton.clone())).collect();
        for (i, c) in crowd.iter_mut().enumerate() {
            c.set_position([(i % 100) as f32 * 50.0, (i / 100) as f32 * 80.0].into());
            if let Some(name) = names.get(i % names.len().max(1)) {
                c.play(name, true);
            }
            // Not all in the same step.
            c.update(i as f32 * 0.013);
        }
        let mut out = Triangles::new();
        let bones = measure(|| crowd.iter_mut().for_each(|c| c.update(1.0 / 60.0)));
        let draw = measure(|| {
            out.clear();
            crowd.iter().for_each(|c| c.draw(&mut out));
        });
        // Every thread takes a part of the crowd and has triangles of its own.
        let mut parts: Vec<Triangles> = vec![Triangles::new(); cores];
        let shared = measure(|| {
            std::thread::scope(|s| {
                for (part, out) in crowd.chunks_mut(count.div_ceil(cores)).zip(&mut parts) {
                    s.spawn(move || {
                        out.clear();
                        for c in part {
                            c.update(1.0 / 60.0);
                            c.draw(out);
                        }
                    });
                }
            });
        });
        // Everybody is always in the middle of a change from one animation to the next.
        let mut frame = 0;
        let fading = measure(|| {
            for (i, c) in crowd.iter_mut().enumerate() {
                if (i + frame) % 10 == 0 && !names.is_empty() {
                    c.play(&names[(i + frame / 10) % names.len()], true);
                }
                c.update(1.0 / 60.0);
            }
            frame += 1;
        });
        println!(
            "{count:5} characters: bones {:.2} ({:.2}), bones while fading {:.2} ({:.2}), triangles {:.2} ({:.2}); all on {cores} threads {:.2} ({:.2}); {} triangles",
            bones.0,
            bones.1,
            fading.0,
            fading.1,
            draw.0,
            draw.1,
            shared.0,
            shared.1,
            out.indices.len() / 3
        );
    }
    Ok(())
}
