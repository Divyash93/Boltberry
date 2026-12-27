//! A pose: everything that an animation can change.

use crate::data::*;

/// Bone values lie side by side: all rotations, then all x, all y, and so on.
pub(crate) const ROTATION: usize = 0;
pub(crate) const X: usize = 1;
pub(crate) const Y: usize = 2;
pub(crate) const SCALE_X: usize = 3;
pub(crate) const SCALE_Y: usize = 4;
pub(crate) const SHEAR_X: usize = 5;
pub(crate) const SHEAR_Y: usize = 6;
pub(crate) const BONE_VALUES: usize = 7;
/// Each slot: red, green, blue, alpha, dark red, dark green, dark blue.
pub(crate) const SLOT_VALUES: usize = 7;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct IkFlags {
    pub bend: bool,
    pub compress: bool,
    pub stretch: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Pose {
    /// Bones, then slot colours, then the values of the constraints.
    pub values: Vec<f32>,
    pub inherit: Vec<Inherit>,
    /// Attachment key that each slot shows.
    pub shown: Vec<u32>,
    /// Picture of a frame by frame attachment, -1 = its own first one.
    pub frame: Vec<i32>,
    pub order: Vec<u32>,
    /// Moved mesh points. Each slot has its own place in here (Skeleton::deform_at).
    pub deform: Vec<[f32; 2]>,
    /// The key that the deform belongs to (NONE = no deform) and its number of points.
    pub deform_for: Vec<u32>,
    pub deform_len: Vec<u32>,
    pub ik: Vec<IkFlags>,
}

impl Pose {
    pub fn local(&self, bones: usize, i: usize) -> Local {
        let v = |p: usize| self.values[p * bones + i];
        Local {
            x: v(X),
            y: v(Y),
            rotation: v(ROTATION),
            scale_x: v(SCALE_X),
            scale_y: v(SCALE_Y),
            shear_x: v(SHEAR_X),
            shear_y: v(SHEAR_Y),
        }
    }

    pub fn put(&mut self, bones: usize, i: usize, l: &Local) {
        for (p, v) in [(X, l.x), (Y, l.y), (ROTATION, l.rotation), (SCALE_X, l.scale_x), (SCALE_Y, l.scale_y), (SHEAR_X, l.shear_x), (SHEAR_Y, l.shear_y)] {
            self.values[p * bones + i] = v;
        }
    }

    /// Copies without asking for new memory. Only deforms that are in use are copied.
    pub fn copy_from(&mut self, from: &Pose, deform_at: &[[u32; 2]]) {
        self.values.copy_from_slice(&from.values);
        self.inherit.copy_from_slice(&from.inherit);
        self.shown.copy_from_slice(&from.shown);
        self.frame.copy_from_slice(&from.frame);
        self.order.copy_from_slice(&from.order);
        self.ik.copy_from_slice(&from.ik);
        self.deform_for.copy_from_slice(&from.deform_for);
        for (slot, &key) in from.deform_for.iter().enumerate() {
            if key != NONE {
                let at = deform_at[slot][0] as usize;
                let len = from.deform_len[slot];
                self.deform_len[slot] = len;
                let range = at..at + len as usize;
                self.deform[range.clone()].copy_from_slice(&from.deform[range]);
            }
        }
    }

    /// self = from + (self - from) * w. Rotations take the short way. `turns` remembers the way that was chosen at
    /// the start, so that a bone does not flip half way. Pictures and draw order cannot be mixed, they stay.
    pub fn mix_from(&mut self, from: &Pose, w: f32, turns: &mut Vec<f32>, bones: usize, deform_at: &[[u32; 2]]) {
        if turns.len() != bones {
            turns.clear();
            turns.resize(bones, 0.0);
        }
        let (rotations, rest) = self.values.split_at_mut(bones);
        let (from_rotations, from_rest) = from.values.split_at(bones);
        for ((r, f), t) in rotations.iter_mut().zip(from_rotations).zip(turns) {
            let mut turn = *r - f;
            turn -= ((turn - *t) / 360.0).round() * 360.0;
            *t = turn;
            *r = f + turn * w;
        }
        for (v, f) in rest.iter_mut().zip(from_rest) {
            *v = f + (*v - f) * w;
        }
        for slot in 0..self.shown.len() {
            if self.shown[slot] != from.shown[slot] {
                continue;
            }
            let (mine, theirs) = (self.deform_for[slot], from.deform_for[slot]);
            let at = deform_at[slot][0] as usize;
            if mine != NONE && theirs != NONE {
                let len = self.deform_len[slot];
                if mine != theirs || len != from.deform_len[slot] {
                    continue;
                }
                let range = at..at + len as usize;
                for (v, f) in self.deform[range.clone()].iter_mut().zip(&from.deform[range]) {
                    v[0] = f[0] + (v[0] - f[0]) * w;
                    v[1] = f[1] + (v[1] - f[1]) * w;
                }
            } else if mine != NONE {
                // No deform is a deform of zeros.
                for v in &mut self.deform[at..at + self.deform_len[slot] as usize] {
                    *v = [v[0] * w, v[1] * w];
                }
            } else if theirs != NONE {
                self.deform_for[slot] = theirs;
                self.deform_len[slot] = from.deform_len[slot];
                let range = at..at + from.deform_len[slot] as usize;
                for (v, f) in self.deform[range.clone()].iter_mut().zip(&from.deform[range]) {
                    *v = [f[0] * (1.0 - w), f[1] * (1.0 - w)];
                }
            }
        }
    }
}
