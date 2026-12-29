//! Shadows: what stands between a lamp and the rest of the world.
//!
//! For every lamp there is one line of numbers: how far its light comes in each of 1024
//! directions. The CPU works it out from the shapes near the lamp, and the graphics card only
//! has to look up one direction for a pixel. The light ends behind a shape and not in front of
//! it, so a wall is bright on the side of the lamp and everything behind it is dark.

use crate::lights::Sun;
use glam::Vec2;
use std::f32::consts::TAU;
use std::sync::LazyLock;

/// In so many directions a lamp looks around.
pub(crate) const AROUND: usize = 1024;

/// For one direction, in parts of the reach: where the light ends, where it gets weaker, and how
/// much weaker. The last number is not used.
pub(crate) type Way = [f32; 4];
/// The middle of every direction.
static WAYS: LazyLock<Vec<Vec2>> = LazyLock::new(|| (0..AROUND).map(|i| Vec2::from_angle((i as f32 + 0.5) * TAU / AROUND as f32)).collect());
const FREE: Way = [2.0, 2.0, 0.0, 0.0];

/// One edge of a shape on the side away from the sun. Its shadow begins there.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Side {
    pub ends: [Vec2; 2],
    pub way: Vec2,
    pub strong: f32,
}

struct Block {
    first: usize,
    end: usize,
    middle: Vec2,
    radius: f32,
    strong: f32,
}

/// Everything that stops light. Fill it again in every frame.
#[derive(Default)]
pub struct Blocks {
    corners: Vec<Vec2>,
    all: Vec<Block>,
}

impl Blocks {
    pub fn clear(&mut self) {
        self.corners.clear();
        self.all.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    pub fn len(&self) -> usize {
        self.all.len()
    }

    /// A shape that is not hollow. `strong` is how much light it stops, from 0 to 1.
    pub fn add(&mut self, corners: impl IntoIterator<Item = Vec2>, strong: f32) {
        let first = self.corners.len();
        self.corners.extend(corners);
        let new = &mut self.corners[first..];
        let area: f32 = (0..new.len()).map(|i| new[i].perp_dot(new[(i + 1) % new.len()])).sum();
        if new.len() < 3 || !area.is_finite() || area == 0.0 || !(strong > 0.0) {
            self.corners.truncate(first);
            return;
        }
        if area < 0.0 {
            new.reverse();
        }
        let middle = new.iter().sum::<Vec2>() / new.len() as f32;
        let radius = new.iter().map(|c| c.distance(middle)).fold(0.0, f32::max);
        self.all.push(Block { first, end: self.corners.len(), middle, radius, strong: strong.min(1.0) });
    }

    /// The edges that throw the shadows of the sun, of all shapes whose shadow can be seen.
    pub(crate) fn sides(&self, sun: &Sun, sides: &mut Vec<Side>) {
        sides.clear();
        let (long, (eye, far)) = (sun.way.length(), sun.seen);
        if !(long > 0.0 && long.is_finite() && sun.strong > 0.0) {
            return;
        }
        for b in &self.all {
            // The part of the shadow that is nearest to the middle of the screen.
            let along = ((eye - b.middle).dot(sun.way) / (long * long)).clamp(0.0, 1.0);
            if (b.middle + sun.way * along).distance(eye) > far + b.radius {
                continue;
            }
            let corners = &self.corners[b.first..b.end];
            for (a, c) in corners.iter().zip(corners.iter().cycle().skip(1)) {
                if (*c - *a).perp_dot(sun.way) < 0.0 {
                    sides.push(Side { ends: [*a, *c], way: sun.way, strong: b.strong * sun.strong.min(1.0) });
                }
            }
        }
    }

    /// Fills one line for a lamp. False if nothing is in its way.
    pub(crate) fn look_around(&self, at: Vec2, reach: f32, ways: &mut [Way]) -> bool {
        let mut any = false;
        let all_ways = &WAYS[..];
        for b in &self.all {
            if b.middle.distance_squared(at) >= (reach + b.radius) * (reach + b.radius) {
                continue;
            }
            let corners = &self.corners[b.first..b.end];
            let edges = || corners.iter().zip(corners.iter().cycle().skip(1)).map(|(a, b)| (*a - at, *b - at));
            // The lamp is inside, like a torch in a hand. It does not shine on itself only.
            if edges().all(|(a, b)| a.perp_dot(b) > 0.0) {
                continue;
            }
            if !any {
                ways.fill(FREE);
                any = true;
            }
            for (a, b_) in edges() {
                let (cross, edge) = (a.perp_dot(b_), b_ - a);
                // Only the far side of the shape.
                if cross <= 0.0 {
                    continue;
                }
                let step = TAU / AROUND as f32;
                let from = a.y.atan2(a.x);
                let to = from + cross.atan2(a.dot(b_));
                let (first, last) = ((from / step - 0.5).ceil() as i32, (to / step - 0.5).floor() as i32);
                let top = a.perp_dot(edge) / reach;
                for i in first..=last {
                    // Also right for numbers below 0.
                    let i = i as usize & (AROUND - 1);
                    let far = top / all_ways[i].perp_dot(edge);
                    let line = &mut ways[i];
                    if !(far > 0.0) {
                        continue;
                    }
                    if b.strong >= 1.0 {
                        line[0] = line[0].min(far);
                    } else if far < 1.0 {
                        line[1] = line[1].min(far);
                        line[2] = line[2].max(b.strong);
                    }
                }
            }
        }
        any
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f32, y: f32, half: f32) -> [Vec2; 4] {
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(a, b)| Vec2::new(x + a * half, y + b * half))
    }

    fn towards(ways: &[Way], degrees: f32) -> Way {
        ways[(degrees.rem_euclid(360.0) / 360.0 * AROUND as f32) as usize]
    }

    #[test]
    fn light_ends_behind_a_box() {
        let mut all = Blocks::default();
        all.add(square(50.0, 0.0, 10.0), 1.0);
        let mut ways = vec![FREE; AROUND];
        assert!(all.look_around(Vec2::ZERO, 100.0, &mut ways));
        // Its far side is 60 away.
        assert!((towards(&ways, 0.1)[0] - 0.6).abs() < 0.01, "{:?}", towards(&ways, 0.1));
        assert!((towards(&ways, 359.9)[0] - 0.6).abs() < 0.01);
        for free in [20.0, 90.0, 180.0, 340.0] {
            assert_eq!(towards(&ways, free), FREE);
        }
        // The other way round it is the same shape, and to the left it goes over the seam.
        let mut left = Blocks::default();
        left.add(square(-50.0, 0.0, 10.0).into_iter().rev(), 1.0);
        assert!(left.look_around(Vec2::ZERO, 100.0, &mut ways));
        assert!([179.9, 180.1, 170.0, 190.0].iter().all(|d| (0.55..0.66).contains(&towards(&ways, *d)[0])));
    }

    #[test]
    fn the_sun_throws_shadows_from_the_far_side() {
        let mut all = Blocks::default();
        all.add(square(0.0, 0.0, 10.0), 0.5);
        all.add(square(5000.0, 0.0, 10.0), 1.0);
        let (mut sides, seen) = (Vec::new(), (Vec2::ZERO, 500.0));
        all.sides(&Sun { way: Vec2::new(0.0, -80.0), strong: 0.8, seen }, &mut sides);
        assert_eq!(sides.len(), 1, "only its lower edge, and nothing far away");
        assert!(sides[0].ends.iter().all(|e| e.y == -10.0) && sides[0].strong == 0.4);
        all.sides(&Sun { way: Vec2::new(60.0, -80.0), strong: 0.8, seen }, &mut sides);
        assert_eq!(sides.len(), 2);
        // It is not seen, but its long shadow is.
        all.sides(&Sun { way: Vec2::new(-4800.0, 0.0), strong: 0.8, seen }, &mut sides);
        assert_eq!(sides.len(), 2);
        all.sides(&Sun { way: Vec2::ZERO, strong: 0.8, seen }, &mut sides);
        assert!(sides.is_empty());
    }

    #[test]
    fn lamps_inside_and_far_away_are_free() {
        let mut all = Blocks::default();
        all.add(square(0.0, 0.0, 10.0), 1.0);
        all.add(square(500.0, 0.0, 10.0), 1.0);
        all.add([Vec2::ZERO, Vec2::X], 1.0);
        all.add(square(0.0, 5.0, 3.0), 0.0);
        all.add([Vec2::NAN; 3], 1.0);
        assert_eq!(all.len(), 2);
        let mut ways = vec![FREE; AROUND];
        assert!(!all.look_around(Vec2::new(1.0, 2.0), 100.0, &mut ways));
    }

    #[test]
    fn weak_ones_do_not_hide_strong_ones() {
        let mut all = Blocks::default();
        all.add(square(30.0, 0.0, 5.0), 0.4);
        all.add(square(60.0, 0.0, 5.0), 1.0);
        let mut ways = vec![FREE; AROUND];
        all.look_around(Vec2::ZERO, 100.0, &mut ways);
        let [full, weak, much, _] = towards(&ways, 0.1);
        assert!((full - 0.65).abs() < 0.01 && (weak - 0.35).abs() < 0.01 && much == 0.4);
    }

    /// `cargo test --release -p boltberry -- --ignored --nocapture speed_of_shadows`
    #[test]
    #[ignore]
    fn speed_of_shadows() {
        for (lamps, blocks) in [(1, 100), (16, 1_000), (64, 1_000), (64, 10_000)] {
            let mut all = Blocks::default();
            let side = (blocks as f32).sqrt().ceil() as usize;
            let mut ways = vec![FREE; AROUND];
            let mut best = f64::INFINITY;
            for _ in 0..30 {
                let start = std::time::Instant::now();
                all.clear();
                for i in 0..blocks {
                    all.add(square((i % side) as f32 * 80.0, (i / side) as f32 * 80.0, 16.0), 1.0);
                }
                for i in 0..lamps {
                    all.look_around(Vec2::new(i as f32 * 37.0 + 40.0, i as f32 * 29.0 + 40.0), 300.0, &mut ways);
                }
                best = best.min(start.elapsed().as_secs_f64() * 1000.0);
            }
            println!("{lamps} lamps, {blocks} shapes: {best:.2} ms");
        }
    }
}
