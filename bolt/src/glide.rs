//! Values that glide softly from one number to another, like a door that opens.

use boltberry::{Berries, KindId};
use boltberry_script::{GLIDE, Glide, Program};

/// How far the way is done when this part of the time is over. Both from 0 to 1.
fn done(how: f32, t: f32) -> f32 {
    match how as u32 {
        h if h == Glide::Straight as u32 => t,
        h if h == Glide::Bounce as u32 => {
            // Falls, then three smaller and smaller jumps.
            let jump = |from: f32, middle: f32, high: f32| {
                let x = (t - middle) / (middle - from);
                1.0 - high * (1.0 - x * x)
            };
            match t {
                t if t < 0.3636 => (t / 0.3636).powi(2),
                t if t < 0.7273 => jump(0.3636, 0.5455, 0.25),
                t if t < 0.9091 => jump(0.7273, 0.8182, 0.0625),
                _ => jump(0.9091, 0.9545, 0.0156).min(1.0),
            }
        }
        h if h == Glide::Spring as u32 => {
            let back = t - 1.0;
            1.0 + back * back * (2.7 * back + 1.7)
        }
        _ => t * t * (3.0 - 2.0 * t),
    }
}

/// Moves all values that glide on. In a pause only those of berries that go on in it.
pub fn step(program: &Program, kinds: &[KindId], berries: &mut Berries, dt: f32, paused: bool) {
    for (info, kind) in program.kinds.iter().zip(kinds) {
        if paused && !info.always {
            continue;
        }
        for (column, first) in &info.glides {
            let table = berries.table(*kind);
            let quiet = table.column(*first).iter().all(|goal| goal.is_nan()) && table.column(first + GLIDE.len() - 1).iter().all(|all| *all == 0.0);
            if quiet {
                // Not even touched, so what stands still is not sent to the graphics card again.
                continue;
            }
            let places: [usize; GLIDE.len() + 1] = std::array::from_fn(|i| if i == 0 { *column } else { first + i - 1 });
            let [value, goal, seconds, how, from, to, over, all] = berries.table_mut(*kind).columns_mut(places);
            for i in 0..value.len() {
                if !goal[i].is_nan() {
                    // A script may say the same in every frame. That does not begin again.
                    if if all[i] == 0.0 { value[i] != goal[i] } else { to[i] != goal[i] } {
                        (from[i], to[i], over[i], all[i]) = (value[i], goal[i], 0.0, seconds[i].max(0.0001));
                    }
                    goal[i] = f32::NAN;
                }
                if all[i] == 0.0 {
                    continue;
                }
                over[i] += dt;
                let t = over[i] / all[i];
                if t < 1.0 {
                    value[i] = from[i] + (to[i] - from[i]) * done(how[i], t);
                } else {
                    (value[i], all[i]) = (to[i], 0.0);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_begins_at_0_and_ends_at_1_without_holes() {
        for how in [Glide::Soft, Glide::Straight, Glide::Bounce, Glide::Spring] {
            let at = |t: f32| done(how as u32 as f32, t);
            assert!(at(0.0).abs() < 0.001 && (at(1.0) - 1.0).abs() < 0.01, "{how:?}");
            for i in 0..1000 {
                let (a, b) = (at(i as f32 / 1000.0), at((i + 1) as f32 / 1000.0));
                assert!((a - b).abs() < 0.01 && (-0.01..1.2).contains(&a), "{how:?} at {i}: {a} {b}");
            }
        }
    }
}
