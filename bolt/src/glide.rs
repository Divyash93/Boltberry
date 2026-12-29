//! Values that glide softly from one number to another, like a door that opens.

use boltberry::{Berries, KindId};
use boltberry_script::{GLIDE, Glide, Program};

/// How far the way is done when this part of the time is over. Both from 0 to 1.
pub fn done(how: f32, t: f32) -> f32 {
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
        h if h == Glide::Faster as u32 => t * t,
        h if h == Glide::Slower as u32 => t * (2.0 - t),
        h if h == Glide::Jump as u32 => (t >= 1.0) as u8 as f32,
        _ => t * t * (3.0 - 2.0 * t),
    }
}

/// Moves one value on. A script may say the same in every frame. That does not begin again.
#[inline]
#[allow(clippy::too_many_arguments)]
fn one(value: &mut f32, goal: &mut f32, seconds: f32, how: f32, from: &mut f32, to: &mut f32, over: &mut f32, all: &mut f32, dt: f32) {
    if !goal.is_nan() {
        if if *all == 0.0 { *value != *goal } else { *to != *goal } {
            (*from, *to, *over, *all) = (*value, *goal, 0.0, seconds.max(0.0001));
        }
        *goal = f32::NAN;
    }
    if *all == 0.0 {
        return;
    }
    *over += dt;
    let t = *over / *all;
    if t < 1.0 {
        *value = *from + (*to - *from) * done(how, t);
    } else {
        (*value, *all) = (*to, 0.0);
    }
}

/// Values of the whole game, like how close the camera is.
pub fn step_shared(program: &Program, shared: &mut [f32], dt: f32) {
    for (value, first) in &program.game.glides {
        let places: [usize; GLIDE.len() + 1] = std::array::from_fn(|i| if i == 0 { *value } else { first + i - 1 });
        let [value, goal, seconds, how, from, to, over, all] = shared.get_disjoint_mut(places).expect("different places");
        one(value, goal, *seconds, *how, from, to, over, all, dt);
    }
}

/// The whole game begins again, so nothing glides.
pub fn stop_shared(program: &Program, shared: &mut [f32]) {
    for (_, first) in &program.game.glides {
        for (i, (_, value)) in GLIDE.iter().enumerate() {
            shared[first + i] = *value;
        }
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
                one(&mut value[i], &mut goal[i], seconds[i], how[i], &mut from[i], &mut to[i], &mut over[i], &mut all[i], dt);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_begins_at_0_and_ends_at_1_without_holes() {
        for how in [Glide::Soft, Glide::Straight, Glide::Bounce, Glide::Spring, Glide::Faster, Glide::Slower] {
            let at = |t: f32| done(how as u32 as f32, t);
            assert!(at(0.0).abs() < 0.001 && (at(1.0) - 1.0).abs() < 0.01, "{how:?}");
            for i in 0..1000 {
                let (a, b) = (at(i as f32 / 1000.0), at((i + 1) as f32 / 1000.0));
                assert!((a - b).abs() < 0.01 && (-0.01..1.2).contains(&a), "{how:?} at {i}: {a} {b}");
            }
        }
    }
}
