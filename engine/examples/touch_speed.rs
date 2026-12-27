//! How long does it take to find every pair of touching berries? About 5 seconds, no window.
//!
//!   cargo run --release -p boltberry --example touch_speed
use boltberry::*;
use std::time::{Duration, Instant};

fn main() {
    println!("{:>10} {:>10} {:>12} {:>12}", "berries", "pairs", "middle ms", "slowest ms");
    for count in [1_000, 10_000, 50_000, 100_000, 250_000] {
        // More berries get a bigger world, so each one always has about as many neighbours.
        let side = (count as f32 * 400.0).sqrt();
        let mut berries = Berries::default();
        let kind = berries.add_kind(Kind {
            texture: TextureId::default(),
            blend: Blend::Soft,
            layer: 0.0,
            look: Look::new(Vec2::splat(16.0)),
            reach: 8.0,
            fields: vec![],
            half: None,
            visible: true,
            fixed: false,
        });
        let mut random = 0x9E37_79B9u32;
        let mut next = || {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            random as f32 / u32::MAX as f32 * side
        };
        for _ in 0..count {
            berries.add(kind, next(), next());
        }
        let (mut found, mut times) = (Vec::new(), Vec::new());
        let begin = Instant::now();
        while times.len() < 10 || begin.elapsed() < Duration::from_secs(1) {
            let start = Instant::now();
            berries.touching(kind, kind, &mut found);
            times.push(start.elapsed().as_secs_f64() * 1e3);
        }
        times.sort_by(f64::total_cmp);
        let (middle, slowest) = (times[times.len() / 2], times[times.len() - 1]);
        println!("{count:>10} {:>10} {middle:>12.3} {slowest:>12.3}", found.len());
    }
}
