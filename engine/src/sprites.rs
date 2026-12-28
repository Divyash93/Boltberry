use bytemuck::{Pod, Zeroable};
use glam::Vec2;

/// What a sprite looks like. Sent only when it changes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Look {
    pub size: Vec2,
    /// Part of the picture to show: left, top, right, bottom. 0 to 65535 covers it all.
    pub uv: [u16; 4],
    /// Red, green, blue, see-through.
    pub color: [u8; 4],
    /// How far the top is pushed to the right, for each unit up. See [`crate::Stretch`].
    pub shear: f32,
}

impl Look {
    pub fn new(size: Vec2) -> Self {
        Self { size, uv: [0, 0, u16::MAX, u16::MAX], color: [255; 4], shear: 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_stays_small() {
        assert_eq!(size_of::<Look>(), 24);
    }
}
