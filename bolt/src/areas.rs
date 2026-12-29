//! Endless worlds: only the parts around the camera exist.

use std::collections::{HashMap, HashSet};

use boltberry::Vec2;

/// Which parts of the world are there now, and under which number.
#[derive(Clone, Default)]
pub struct Areas {
    known: HashMap<[i32; 2], u32>,
    count: u32,
    random: u32,
    /// The parts that were near the last time. While they stay the same there is nothing to do.
    near: Option<Vec<[[i32; 2]; 2]>>,
}

/// A part that must be made.
pub struct Area {
    pub middle: Vec2,
    pub number: u32,
    pub random: u32,
}

/// What goes away.
pub struct Far {
    /// True if a part went away.
    pub any: bool,
    /// The numbers of all parts that are there now.
    there: HashSet<u32>,
    keep: Vec<[Vec2; 2]>,
}

impl Far {
    /// Does a berry here stay, that was made for this part?
    pub fn keeps(&self, number: u32, place: Vec2) -> bool {
        number == 0 || self.there.contains(&number) || self.keep.iter().any(|k| place.cmpge(k[0]).all() && place.cmple(k[1]).all())
    }
}

impl Areas {
    pub fn new(random: u32) -> Self {
        Self { random, ..Self::default() }
    }

    /// Everything was taken away, for example by a new level.
    pub fn forget(&mut self) {
        (self.known, self.near) = (HashMap::new(), None);
    }

    /// What to make and what to take away, when the cameras are here and show this much to each side.
    pub fn step(&mut self, eyes: &[(Vec2, Vec2)], size: Vec2) -> Option<(Vec<Area>, Far)> {
        if eyes.is_empty() || !eyes.iter().all(|(eye, half)| eye.is_finite() && half.is_finite()) {
            return None;
        }
        let index = |place: Vec2| (place / size + 0.5).floor().as_ivec2().to_array();
        // One more on each side, so nobody sees how it is made.
        let near: Vec<_> = eyes.iter().map(|(eye, half)| [index(eye - half - size), index(eye + half + size)]).collect();
        if self.near.as_ref() == Some(&near) {
            return None;
        }
        // One more until it goes away. Walking up and down at an edge costs nothing then.
        let far = |[x, y]: &[i32; 2]| near.iter().all(|[low, high]| *x < low[0] - 1 || *x > high[0] + 1 || *y < low[1] - 1 || *y > high[1] + 1);
        let before = self.known.len();
        self.known.retain(|at, _| !far(at));
        let any = self.known.len() < before;
        let there = if any { self.known.values().copied().collect() } else { HashSet::new() };
        let edge = |at: [i32; 2], side: f32| (Vec2::new(at[0] as f32, at[1] as f32) + side * 1.5) * size;
        let keep = near.iter().map(|[low, high]| [edge(*low, -1.0), edge(*high, 1.0)]).collect();
        let mut new = Vec::new();
        for [low, high] in &near {
            for y in low[1]..=high[1] {
                for x in low[0]..=high[0] {
                    if self.known.contains_key(&[x, y]) {
                        continue;
                    }
                    // Numbers must fit into the values of a berry. 0 is for everything else.
                    self.count = self.count % 16_000_000 + 1;
                    self.known.insert([x, y], self.count);
                    let mix = |h: u32, v: u32| (h ^ v).wrapping_mul(0x9e37_79b1).rotate_left(15);
                    let mut random = mix(mix(self.random, x as u32), y as u32);
                    random = (random ^ random >> 15).wrapping_mul(0x85eb_ca77) | 1;
                    new.push(Area { middle: Vec2::new(x as f32, y as f32) * size, number: self.count, random });
                }
            }
        }
        self.near = Some(near);
        Some((new, Far { any, there, keep }))
    }
}
