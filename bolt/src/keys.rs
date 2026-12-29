//! Plays animations made of keys, like a door that opens or a coin that goes up and down.

use boltberry::{Berries, KindId};
use boltberry_script::tracks::{Track, Tracked};
use boltberry_script::{KindInfo, Picture, Program};

use crate::glide::done;

/// How much the value is after so many seconds.
pub fn value_at(track: &Track, time: f32) -> f32 {
    let next = track.keys.partition_point(|k| k.at <= time);
    match (next.checked_sub(1).map(|i| track.keys[i]), track.keys.get(next)) {
        (Some(a), Some(b)) => a.value + (b.value - a.value) * done(b.how as u32 as f32, (time - a.at) / (b.at - a.at)),
        (Some(only), None) => only.value,
        (None, Some(first)) => first.value,
        (None, None) => 0.0,
    }
}

/// How many seconds an animation takes: until the last key, or the last picture of its clip.
pub fn length(info: &KindInfo, animation: usize) -> f32 {
    let of_tracks = info.tracked.iter().filter_map(|t| t.tracks[animation]).map(|i| info.tracks[i].length());
    let of_clip = info.clips.get(animation).filter(|c| c.speed > 0.0).map(|c| c.frames.len() as f32 / c.speed);
    of_tracks.chain(of_clip).fold(0.0, f32::max)
}

/// How much of a value comes from this animation. None is no animation.
pub fn moved(info: &KindInfo, tracked: &Tracked, animation: Option<usize>, time: f32) -> f32 {
    let track = animation.and_then(|a| tracked.tracks.get(a).copied().flatten());
    track.map_or(tracked.usual, |i| value_at(&info.tracks[i], time))
}

/// Which animation a number in `clip loop` or `clip once` means.
pub fn which(number: f32) -> Option<usize> {
    (number >= 0.0).then_some(number as usize)
}

/// Moves all values on. In a pause only those of berries that go on in it.
pub fn step(program: &Program, kinds: &[KindId], berries: &mut Berries, dt: f32, paused: bool) {
    let mut wanted = Vec::new();
    for (info, kind) in program.kinds.iter().zip(kinds) {
        if info.tracks.is_empty() || paused && !info.always {
            continue;
        }
        let table = berries.table_mut(*kind);
        let column = |name: &str| info.columns.iter().position(|c| c.0 == name).expect("always there");
        let columns = ["clip loop", "clip once", "track now", "track at"].map(column);
        let longs: Vec<f32> = (0..info.animations().len()).map(|a| length(info, a)).collect();
        let [again, once, now, at] = table.columns_mut(columns);
        for i in 0..now.len() {
            let to = if once[i] >= 0.0 { once[i] } else { again[i] };
            if now[i] != to {
                (now[i], at[i]) = (to, 0.0);
            } else {
                at[i] += dt;
            }
            let long = which(to).and_then(|a| longs.get(a)).copied().unwrap_or(0.0);
            if at[i] < long {
                continue;
            }
            if once[i] >= 0.0 {
                // Back to the one that goes on and on.
                (once[i], now[i], at[i]) = (-1.0, again[i], 0.0);
            } else if to.fract() != 0.0 {
                at[i] = long;
            } else {
                at[i] = if long > 0.0 { at[i] % long } else { 0.0 };
            }
        }
        if let Some(busy) = info.columns.iter().position(|c| c.0 == "busy").filter(|_| !matches!(info.picture, Picture::Bones(_))) {
            let [busy, once, now, at] = table.columns_mut([busy, columns[1], columns[2], columns[3]]);
            for i in 0..busy.len() {
                let stays = now[i] >= 0.0 && now[i].fract() != 0.0 && at[i] < longs.get(now[i] as usize).copied().unwrap_or(0.0);
                busy[i] = (once[i] >= 0.0 || stays) as u8 as f32;
            }
        }
        for tracked in &info.tracked {
            wanted.clear();
            let (now, at) = (table.column(columns[2]), table.column(columns[3]));
            wanted.extend(now.iter().zip(at).map(|(now, at)| moved(info, tracked, which(*now), *at)));
            if table.column(tracked.moved) == &wanted[..] {
                // Not even touched, so what stands still is not sent to the graphics card again.
                continue;
            }
            // Only the difference: whatever else moves this value goes on doing that.
            let [value, moved] = table.columns_mut([tracked.column, tracked.moved]);
            for ((value, moved), wanted) in value.iter_mut().zip(moved).zip(&wanted) {
                *value += wanted - *moved;
                *moved = *wanted;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_goes_from_key_to_key() {
        let track = Track::from_text("\"a\" x 10 at 1, 20 at 2 straight, 0 at 3 jump, 8 at 5 faster").unwrap();
        for (time, value) in [(0.0, 10.0), (1.0, 10.0), (1.5, 15.0), (2.0, 20.0), (2.9, 20.0), (3.0, 0.0), (4.0, 2.0), (5.0, 8.0), (9.0, 8.0)] {
            assert!((value_at(&track, time) - value).abs() < 0.001, "{time}: {}", value_at(&track, time));
        }
    }
}
