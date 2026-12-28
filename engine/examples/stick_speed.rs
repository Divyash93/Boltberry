//! How long it takes to move many children with their parents.
//! `cargo run --release -p boltberry --example stick_speed`

use boltberry::{ANGLE, Berries, Blend, Kind, KindId, Look, TextureId, Vec2, X};
use std::time::Instant;

fn kind(berries: &mut Berries) -> KindId {
    berries.add_kind(Kind {
        texture: TextureId::default(),
        blend: Blend::Soft,
        layer: 0.0,
        look: Look::new(Vec2::ONE),
        reach: 1.0,
        half: None,
        fields: Vec::new(),
        visible: true,
        fixed: false,
    })
}

fn main() {
    for moves in [true, false] {
        let mut berries = Berries::default();
        let (parents, children) = (kind(&mut berries), kind(&mut berries));
        for i in 0..10_000 {
            let parent = berries.add(parents, i as f32, 0.0);
            for n in 0..10 {
                let child = berries.add(children, n as f32 * 5.0, 3.0);
                berries.stick(child, parent, true);
            }
        }
        berries.follow();
        let mut times = Vec::new();
        for _ in 0..200 {
            if moves {
                let table = berries.table_mut(parents);
                table.column_mut(X).iter_mut().for_each(|x| *x += 1.0);
                table.column_mut(ANGLE).iter_mut().for_each(|a| *a += 1.0);
            }
            let start = Instant::now();
            berries.follow();
            times.push(start.elapsed().as_secs_f32() * 1000.0);
        }
        times.sort_by(f32::total_cmp);
        println!("100000 children, parents that {}: {:.2} ms", if moves { "move and turn" } else { "stand still" }, times[100]);
    }
}
