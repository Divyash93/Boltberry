//! Makes a relief out of a normal picture, so that lamps can shine on it from one side.

use crate::picture::{Frames, Picture};

/// How deep the difference between black and white is, in pixels.
const DEEP: f32 = 2.5;

impl Picture {
    /// A picture of where every pixel looks to: red is right, green is up, blue is to the eye, and
    /// 128 is the middle. This is what other programs call a normal map.
    ///
    /// Bright parts are high and dark parts are deep. If something is see-through around it, its
    /// edge is round. Every one of the `columns` x `rows` frames is a picture for itself.
    pub fn relief(&self, columns: u32, rows: u32) -> Picture {
        let mut rgba = [128, 128, 255, 255].repeat((self.width * self.height) as usize);
        let [w, h] = [self.width / columns.max(1), self.height / rows.max(1)].map(|s| s as usize);
        if w > 0 && h > 0 {
            for y in 0..rows as usize {
                for x in 0..columns as usize {
                    self.relief_of([x * w, y * h], [w, h], &mut rgba);
                }
            }
        }
        Picture { width: self.width, height: self.height, rgba }
    }

    fn relief_of(&self, [left, top]: [usize; 2], [w, h]: [usize; 2], to: &mut [u8]) {
        let wide = self.width as usize;
        let pixel = |x: usize, y: usize| &self.rgba[((top + y) * wide + left + x) * 4..][..4];
        // How far it is to the next see-through pixel. First from the top left, then back.
        let round = (w.min(h) as f32 * 0.22).max(1.5);
        let mut far: Vec<f32> = (0..w * h).map(|i| if pixel(i % w, i / w)[3] < 128 { 0.0 } else { round }).collect();
        let mut look = |x: usize, y: usize, ways: [(isize, isize); 4]| {
            let mut best = far[y * w + x];
            for (dx, dy) in ways {
                if let (Some(a), Some(b)) = (x.checked_add_signed(dx), y.checked_add_signed(dy))
                    && a < w
                    && b < h
                {
                    best = best.min(far[b * w + a] + if dx != 0 && dy != 0 { std::f32::consts::SQRT_2 } else { 1.0 });
                }
            }
            far[y * w + x] = best;
        };
        for y in 0..h {
            (0..w).for_each(|x| look(x, y, [(-1, 0), (-1, -1), (0, -1), (1, -1)]));
        }
        for y in (0..h).rev() {
            (0..w).rev().for_each(|x| look(x, y, [(1, 0), (1, 1), (0, 1), (-1, 1)]));
        }
        let high: Vec<f32> = (0..w * h)
            .map(|i| {
                let p = pixel(i % w, i / w);
                let bright = (p[0] as f32 * 0.3 + p[1] as f32 * 0.59 + p[2] as f32 * 0.11) / 255.0;
                let from_edge = 1.0 - far[i] / round;
                bright * DEEP * (p[3] as f32 / 255.0) + round * (1.0 - from_edge * from_edge).max(0.0).sqrt()
            })
            .collect();
        // Steps from pixel to pixel would be seen as lines. Two soft rounds take them away.
        let high = (0..2).fold(high, |high, _| {
            let at = |x: usize, y: usize| high[y.min(h - 1) * w + x.min(w - 1)];
            let line = |x: usize, y: usize| at(x.saturating_sub(1), y) + 2.0 * at(x, y) + at(x + 1, y);
            (0..w * h).map(|i| (i % w, i / w)).map(|(x, y)| (line(x, y.saturating_sub(1)) + 2.0 * line(x, y) + line(x, y + 1)) / 16.0).collect::<Vec<f32>>()
        });
        let at = |x: usize, y: usize| high[y.min(h - 1) * w + x.min(w - 1)];
        for y in 0..h {
            for x in 0..w {
                if pixel(x, y)[3] == 0 {
                    continue;
                }
                let (l, u) = (x.saturating_sub(1), y.saturating_sub(1));
                // Three neighbours on each side, so a single pixel does not count too much.
                let side = |a: usize, b: usize| (at(a, u) - at(b, u) + 2.0 * (at(a, y) - at(b, y)) + at(a, y + 1) - at(b, y + 1)) / 8.0;
                let line = |a: usize, b: usize| (at(l, a) - at(l, b) + 2.0 * (at(x, a) - at(x, b)) + at(x + 1, a) - at(x + 1, b)) / 8.0;
                let way = glam::Vec3::new(side(l, x + 1), line(y + 1, u), 1.0).normalize();
                let place = ((top + y) * wide + left + x) * 4;
                for (to, n) in to[place..].iter_mut().zip(way.to_array()) {
                    *to = (n * 127.0 + 128.0).round() as u8;
                }
            }
        }
    }
}

impl Frames {
    /// The relief of all frames, in the same places as in their picture.
    pub fn relief(&self) -> Picture {
        let Picture { width, height, .. } = self.picture;
        if self.parts.len() < 2 {
            return self.picture.relief(1, 1);
        }
        // Every frame has its own field, with some more pixels around it.
        let [across, down] = self.fields();
        debug_assert!(width % across == 0 && height % down == 0);
        self.picture.relief(across, down)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disc_is_round_and_a_plain_wall_is_flat() {
        let disc = |x: i32, y: i32| (x - 16) * (x - 16) + (y - 16) * (y - 16) < 15 * 15;
        // Two frames: a disc and a wall.
        let mut rgba = Vec::new();
        for y in 0..32 {
            for x in 0..64 {
                rgba.extend([200, 200, 200, if x >= 32 || disc(x, y) { 255 } else { 0 }]);
            }
        }
        let relief = Picture { width: 64, height: 32, rgba }.relief(2, 1);
        let at = |x: usize, y: usize| relief.rgba[(y * 64 + x) * 4..][..3].to_vec();
        assert!(at(29, 16)[0] > 170 && at(3, 16)[0] < 86, "{:?} {:?}", at(29, 16), at(3, 16));
        assert!(at(16, 3)[1] > 170 && at(16, 29)[1] < 86);
        for (x, y) in [(16, 16), (0, 0), (32, 5), (50, 20), (63, 31)] {
            assert_eq!(at(x, y), [128, 128, 255], "{x} {y}");
        }
    }

    #[test]
    fn bright_is_high() {
        let rgba = (0..8 * 8).flat_map(|i| if i % 8 < 4 { [0, 0, 0, 255] } else { [255; 4] }).collect();
        let relief = Picture { width: 8, height: 8, rgba }.relief(1, 1);
        // The step up from left to right looks to the left.
        assert!(relief.rgba[(8 * 4 + 4) * 4] < 90);
        assert_eq!(Picture { width: 1, height: 1, rgba: vec![9; 4] }.relief(4, 4).rgba.len(), 4);
    }
}
