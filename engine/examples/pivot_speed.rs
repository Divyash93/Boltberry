//! How long it takes to turn 100,000 berries around their pivot, and what it costs when they stand still.
//! Run it with: cargo run --release -p boltberry --example pivot_speed

use boltberry::{ANGLE, Berries, Blend, Kind, Look, OWN, TextureId, Vec2};
use std::time::Instant;

const MANY: usize = 100_000;

fn main() {
    let mut b = Berries::default();
    let id = b.add_kind(Kind {
        texture: TextureId::default(),
        blend: Blend::Soft,
        layer: 0.0,
        look: Look::new(Vec2::splat(20.0)),
        reach: 0.0,
        half: None,
        fields: vec![-10.0, 0.0, 100.0, 50.0],
        visible: true,
        fixed: false,
    });
    let t = b.table_mut(id);
    t.pivot = Some(OWN);
    for i in 0..MANY {
        t.add(i as f32, 0.0);
    }
    for (what, turn) in [("turning", 1.0), ("standing still", 0.0)] {
        let mut best = f64::MAX;
        for _ in 0..200 {
            t.column_mut(ANGLE).iter_mut().for_each(|a| *a += turn);
            let start = Instant::now();
            t.put_middles(0..MANY);
            best = best.min(start.elapsed().as_secs_f64());
        }
        println!("{MANY} berries with a pivot, {what}: {:.2} ms", best * 1000.0);
    }
}
