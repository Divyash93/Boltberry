//! From the pose to the place of every bone in the world. The formulas follow Osteon 2D's own engine.

use crate::anim::{self, Mix, Playhead};
use crate::data::*;
use crate::order::{BoneOrder, Step};
use crate::pose::*;
use glam::Vec4;
use std::f32::consts::{FRAC_PI_2, PI};

/// Where a bone is in the world: a point (u, v) on the bone is at (a*u + b*v + x, c*u + d*v + y).
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub(crate) struct Mat {
    pub a: f32,
    pub c: f32,
    pub b: f32,
    pub d: f32,
    pub x: f32,
    pub y: f32,
}

impl Mat {
    pub const ONE: Mat = Mat { a: 1.0, b: 0.0, c: 0.0, d: 1.0, x: 0.0, y: 0.0 };

    #[inline(always)]
    pub fn point(&self, p: [f32; 2]) -> [f32; 2] {
        [p[0] * self.a + p[1] * self.b + self.x, p[0] * self.c + p[1] * self.d + self.y]
    }
    #[inline(always)]
    fn times(&self, l: &Mat) -> Mat {
        let turned = Vec4::new(self.a, self.c, self.a, self.c) * Vec4::new(l.a, l.a, l.b, l.b);
        let [a, c, b, d] = (turned + Vec4::new(self.b, self.d, self.b, self.d) * Vec4::new(l.c, l.c, l.d, l.d)).to_array();
        let [x, y] = self.point([l.x, l.y]);
        Mat { a, c, b, d, x, y }
    }
    fn det(&self) -> f32 {
        self.a * self.d - self.b * self.c
    }
    fn rotate(&mut self, angle: f32) {
        let (sn, cs) = angle.sin_cos();
        let Mat { a, b, c, d, .. } = *self;
        self.a = cs * a - sn * c;
        self.b = cs * b - sn * d;
        self.c = sn * a + cs * c;
        self.d = sn * b + cs * d;
    }
}

/// The character's own place in the world.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place {
    pub x: f32,
    pub y: f32,
    pub scale_x: f32,
    pub scale_y: f32,
}

/// The swing of one physics constraint: a spring with a damper, worked out in fixed steps.
#[derive(Clone, Debug, Default)]
pub(crate) struct Swing {
    pub reset: bool,
    pub last_time: f64,
    bone_x: f32,
    bone_y: f32,
    tip_x: f32,
    tip_y: f32,
    x: [f32; 2],
    y: [f32; 2],
    turn: [f32; 2],
    stretch: [f32; 2],
    left: f32,
}

impl Swing {
    pub fn new(time: f64) -> Swing {
        Swing { reset: true, last_time: time, ..Swing::default() }
    }
    /// The character was moved on purpose: do not swing because of it.
    pub fn shift(&mut self, dx: f32, dy: f32) {
        self.bone_x += dx;
        self.bone_y += dy;
        self.tip_x += dx;
        self.tip_y += dy;
    }
}

/// Memory for the path constraint, used again every frame.
#[derive(Clone, Debug, Default)]
pub(crate) struct PathRoom {
    points: Vec<[f32; 2]>,
    curves: Vec<f32>,
    segments: Vec<f32>,
    spaces: Vec<f32>,
    lengths: Vec<f32>,
    places: Vec<[f32; 3]>,
}

pub(crate) struct World<'a> {
    pub sk: &'a Skeleton,
    pub order: &'a BoneOrder,
    pub skin: usize,
    pub place: Place,
    pub pose: &'a mut Pose,
    pub mats: &'a mut [Mat],
    /// The matrices seen from the parent. Only memory.
    pub own: &'a mut [Mat],
    /// The local values that a bone really has after the constraints.
    pub applied: &'a mut [Local],
    pub swings: &'a mut [Swing],
    pub room: &'a mut PathRoom,
    pub time: f64,
}

pub(crate) fn wrap_degrees(d: f32) -> f32 {
    let d = d % 360.0;
    if d > 180.0 {
        d - 360.0
    } else if d <= -180.0 {
        d + 360.0
    } else {
        d
    }
}

fn wrap_radians(r: f32) -> f32 {
    if r > PI {
        r - 2.0 * PI
    } else if r < -PI {
        r + 2.0 * PI
    } else {
        r
    }
}

fn angle(y: f32, x: f32) -> f32 {
    y.atan2(x).to_degrees()
}

/// Sine and cosine of an angle in degrees. Exact at the quarter turns, about 1e-7 off elsewhere, and written so that the
/// compiler can do four at once.
#[inline(always)]
pub(crate) fn sin_cos(degrees: f32) -> (f32, f32) {
    const ROUND: f32 = 12_582_912.0;
    let shifted = degrees * (1.0 / 90.0) + ROUND;
    let quarter = shifted.to_bits();
    let r = (degrees - (shifted - ROUND) * 90.0) * (PI / 180.0);
    let r2 = r * r;
    let s = r + r * r2 * (-1.666_665_5e-1 + r2 * (8.332_161e-3 - r2 * 1.951_529_6e-4));
    let c = 1.0 - 0.5 * r2 + r2 * r2 * (4.166_664_6e-2 + r2 * (-1.388_731_6e-3 + r2 * 2.443_315_7e-5));
    // Odd quarters swap sine and cosine, quarters 2 and 3 change the sign.
    let swap = 0u32.wrapping_sub(quarter & 1);
    let (sb, cb) = (s.to_bits(), c.to_bits());
    let sin = ((cb & swap) | (sb & !swap)) ^ ((quarter & 2) << 30);
    let cos = ((sb & swap) | (cb & !swap)) ^ ((quarter.wrapping_add(1) & 2) << 30);
    (f32::from_bits(sin), f32::from_bits(cos))
}

/// Far beyond a normal angle the fast way loses its precision.
fn safe_sin_cos(degrees: f32) -> (f32, f32) {
    sin_cos(if degrees.abs() < 100_000.0 { degrees } else { degrees % 360.0 })
}

/// rotation, scale x, scale y, shear y
fn take_apart(m: [f32; 4]) -> [f32; 4] {
    let [a, b, c, d] = m;
    let sx = (a * a + c * c).sqrt();
    let det = a * d - b * c;
    let ly = (b * b + d * d).sqrt();
    if sx > 0.0001 {
        let rotation = angle(c, a);
        let y_angle = if det < 0.0 { angle(-d, -b) } else { angle(d, b) };
        let shear = if ly > 0.0001 { wrap_degrees(y_angle - rotation - 90.0) } else { 0.0 };
        [rotation, sx, if det < 0.0 { -ly } else { ly }, shear]
    } else {
        [90.0 - angle(d, b), 0.0, ly, 0.0]
    }
}

/// inverse(a b c d) * bone
fn into_space(bone: &Mat, a: f32, b: f32, c: f32, d: f32) -> [f32; 4] {
    let det = a * d - b * c;
    let id = if det.abs() < 1e-12 { 0.0 } else { 1.0 / det };
    let (ia, ib, ic, idd) = (d * id, -b * id, -c * id, a * id);
    [ia * bone.a + ib * bone.c, ia * bone.b + ib * bone.d, ic * bone.a + idd * bone.c, ic * bone.b + idd * bone.d]
}

fn limit(x: &mut f32, y: &mut f32, most: f32) {
    let l2 = *x * *x + *y * *y;
    if l2 > most * most && l2 > 0.0 {
        let s = most / l2.sqrt();
        *x *= s;
        *y *= s;
    }
}

impl World<'_> {
    pub fn update(&mut self, physics: bool) {
        self.own_matrices();
        let n = self.mats.len();
        if self.order.plain {
            for bone in 0..n {
                self.mats[bone] = self.place_bone(bone);
            }
            return;
        }
        let order = self.order;
        for &step in &order.steps {
            match step {
                Step::Bone(b) => {
                    let b = b as usize;
                    self.mats[b] = self.place_bone(b);
                    self.applied[b] = self.pose.local(n, b);
                }
                Step::Ik(i) => self.ik(i as usize),
                Step::Transform(i) => self.transform(i as usize),
                Step::Path(i) => self.path(i as usize),
                Step::Physics(i) => {
                    if physics {
                        self.physics(i as usize);
                    }
                }
                Step::Slider(i) => self.slider(i as usize),
            }
        }
    }

    /// The matrix of each bone seen from its parent. No bone needs another one here, so the compiler can do several at
    /// once. That is why the values of a pose lie side by side.
    fn own_matrices(&mut self) {
        let n = self.mats.len();
        let values = &self.pose.values[..BONE_VALUES * n];
        let part = |p: usize| &values[p * n..(p + 1) * n];
        let (rotation, x, y) = (part(ROTATION), part(X), part(Y));
        let (scale_x, scale_y, shear_x, shear_y) = (part(SCALE_X), part(SCALE_Y), part(SHEAR_X), part(SHEAR_Y));
        let own = &mut self.own[..n];
        let tame = rotation.iter().fold(true, |ok, r| ok & (r.abs() < 100_000.0));
        let sheared = self.sk.has_shear || shear_x.iter().chain(shear_y).fold(false, |found, s| found | (*s != 0.0));
        if sheared || !tame {
            for i in 0..n {
                let (sn, cs) = safe_sin_cos(rotation[i] + shear_x[i]);
                let (sn2, cs2) = safe_sin_cos(rotation[i] + 90.0 + shear_y[i]);
                own[i] = Mat { a: cs * scale_x[i], b: cs2 * scale_y[i], c: sn * scale_x[i], d: sn2 * scale_y[i], x: x[i], y: y[i] };
            }
        } else {
            for i in 0..n {
                let (sn, cs) = sin_cos(rotation[i]);
                own[i] = Mat { a: cs * scale_x[i], b: -sn * scale_y[i], c: sn * scale_x[i], d: cs * scale_y[i], x: x[i], y: y[i] };
            }
        }
    }

    /// Parent times own matrix. The rare ways to inherit need more work.
    fn place_bone(&self, bone: usize) -> Mat {
        if self.pose.inherit[bone] == Inherit::Normal || self.sk.parents[bone] == NONE {
            self.parent(bone).times(&self.own[bone])
        } else {
            self.matrix(bone, &self.pose.local(self.mats.len(), bone))
        }
    }

    fn parent(&self, bone: usize) -> Mat {
        match self.sk.parents[bone] {
            NONE => {
                let p = self.place;
                Mat { a: p.scale_x, b: 0.0, c: 0.0, d: p.scale_y, x: p.x, y: p.y }
            }
            p => self.mats[p as usize],
        }
    }

    fn set_bone(&mut self, bone: usize, local: Local) {
        self.mats[bone] = self.matrix(bone, &local);
        self.applied[bone] = local;
    }

    /// The world matrix of a bone with these local values.
    fn matrix(&self, bone: usize, l: &Local) -> Mat {
        let (sx, sy) = (self.place.scale_x, self.place.scale_y);
        let p = self.parent(bone);
        let [x, y] = p.point([l.x, l.y]);
        let inherit = if self.sk.parents[bone] == NONE { Inherit::Normal } else { self.pose.inherit[bone] };
        let own = |rotation: f32| {
            let (sn, cs) = safe_sin_cos(rotation + l.shear_x);
            let (sn2, cs2) = safe_sin_cos(rotation + 90.0 + l.shear_y);
            (cs * l.scale_x, cs2 * l.scale_y, sn * l.scale_x, sn2 * l.scale_y)
        };
        let (a, b, c, d) = match inherit {
            Inherit::Normal => {
                let (la, lb, lc, ld) = own(l.rotation);
                return Mat { a: p.a * la + p.b * lc, b: p.a * lb + p.b * ld, c: p.c * la + p.d * lc, d: p.c * lb + p.d * ld, x, y };
            }
            Inherit::OnlyTranslation => own(l.rotation),
            Inherit::NoRotationOrReflection => {
                let (pa, pb, pc, pd, turn) = without_rotation(&p, sx, sy);
                let (la, lb, lc, ld) = own(l.rotation - turn);
                (pa * la - pb * lc, pa * lb - pb * ld, pc * la + pd * lc, pc * lb + pd * ld)
            }
            Inherit::NoScale | Inherit::NoScaleOrReflection => {
                let (sn, cs) = safe_sin_cos(l.rotation);
                let (za, zb, zc, zd) = without_scale(&p, sn, cs, sx, sy, inherit);
                let (la, lb, lc, ld) = own(0.0);
                (za * la + zb * lc, za * lb + zb * ld, zc * la + zd * lc, zc * lb + zd * ld)
            }
        };
        Mat { a: a * sx, b: b * sx, c: c * sy, d: d * sy, x, y }
    }

    /// A constraint changed the world matrix: find the local values that belong to it.
    fn update_applied(&mut self, bone: usize) {
        let (sx, sy) = (self.place.scale_x, self.place.scale_y);
        let p = self.parent(bone);
        let m = self.mats[bone];
        let det = p.det();
        let id = if det.abs() < 1e-12 { 0.0 } else { 1.0 / det };
        let (dx, dy) = (m.x - p.x, m.y - p.y);
        let inherit = if self.sk.parents[bone] == NONE { Inherit::Normal } else { self.pose.inherit[bone] };
        let l = &mut self.applied[bone];
        l.x = (dx * p.d - dy * p.b) * id;
        l.y = (dy * p.a - dx * p.c) * id;
        l.shear_x = 0.0;
        let (parts, turn) = match inherit {
            Inherit::Normal => (into_space(&m, p.a, p.b, p.c, p.d), 0.0),
            Inherit::OnlyTranslation => (into_space(&m, sx, 0.0, 0.0, sy), 0.0),
            Inherit::NoRotationOrReflection => {
                let (pa, pb, pc, pd, turn) = without_rotation(&p, sx, sy);
                (into_space(&m, sx * pa, -sx * pb, sy * pc, sy * pd), turn)
            }
            Inherit::NoScale | Inherit::NoScaleOrReflection => {
                let theta = (m.c / sy).atan2(m.a / sx);
                let (dir_x, dir_y) = (theta.cos() * sx, theta.sin() * sy);
                let (mut lx, mut ly) = (p.d * dir_x - p.b * dir_y, p.a * dir_y - p.c * dir_x);
                if det < 0.0 {
                    (lx, ly) = (-lx, -ly);
                }
                let r = ly.atan2(lx);
                let (za, zb, zc, zd) = without_scale(&p, r.sin(), r.cos(), sx, sy, inherit);
                let [shear_x, scale_x, scale_y, shear_y] = take_apart(into_space(&m, sx * za, sx * zb, sy * zc, sy * zd));
                *l = Local { rotation: r.to_degrees(), shear_x, scale_x, scale_y, shear_y, ..*l };
                return;
            }
        };
        let [rotation, scale_x, scale_y, shear_y] = take_apart(parts);
        *l = Local { rotation: rotation + turn, scale_x, scale_y, shear_y, ..*l };
    }

    // ---- inverse kinematics

    fn ik(&mut self, index: usize) {
        let c = &self.sk.ik[index];
        let (mix, softness) = (self.pose.values[c.at], self.pose.values[c.at + 1]);
        if mix == 0.0 {
            return;
        }
        let flags = self.pose.ik[index];
        let target = self.mats[c.target as usize];
        let first = c.bones[0] as usize;
        match c.bones.get(1) {
            None => self.ik_one(first, target.x, target.y, flags.compress, flags.stretch, c.uniform, mix),
            Some(&second) => self.ik_two(first, second as usize, target.x, target.y, flags, c.uniform, softness, mix),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ik_one(&mut self, bone: usize, target_x: f32, target_y: f32, compress: bool, stretch: bool, uniform: bool, mix: f32) {
        let p = self.parent(bone);
        let l = self.applied[bone];
        let m = self.mats[bone];
        let inherit = self.pose.inherit[bone];
        let (skx, sky) = (self.place.scale_x, self.place.scale_y);
        let mut turn = -l.shear_x - l.rotation;
        let (mut tx, mut ty);
        if inherit == Inherit::OnlyTranslation {
            tx = (target_x - m.x) * if skx < 0.0 { -1.0 } else { 1.0 };
            ty = (target_y - m.y) * if sky < 0.0 { -1.0 } else { 1.0 };
        } else {
            let (mut pb, mut pd) = (p.b, p.d);
            if inherit == Inherit::NoRotationOrReflection {
                let s = p.det().abs() / (p.a * p.a + p.c * p.c).max(0.0001);
                let (sa, sc) = (p.a / skx, p.c / sky);
                pb = -sc * s * skx;
                pd = sa * s * sky;
                turn += angle(sc, sa);
            }
            let (x, y) = (target_x - p.x, target_y - p.y);
            let det = p.a * pd - pb * p.c;
            if det.abs() <= 0.0001 {
                (tx, ty) = (0.0, 0.0);
            } else {
                tx = (x * pd - y * pb) / det - l.x;
                ty = (y * p.a - x * p.c) / det - l.y;
            }
        }
        turn += angle(ty, tx);
        if l.scale_x < 0.0 {
            turn += 180.0;
        }
        if turn > 180.0 {
            turn -= 360.0;
        } else if turn < -180.0 {
            turn += 360.0;
        }
        let (mut sx, mut sy) = (l.scale_x, l.scale_y);
        if compress || stretch {
            if matches!(inherit, Inherit::NoScale | Inherit::NoScaleOrReflection) {
                tx = target_x - m.x;
                ty = target_y - m.y;
            }
            let length = self.sk.bones[bone].length * sx;
            if length > 0.0001 {
                let dd = tx * tx + ty * ty;
                if (compress && dd < length * length) || (stretch && dd > length * length) {
                    let s = (dd.sqrt() / length - 1.0) * mix + 1.0;
                    sx *= s;
                    if uniform {
                        sy *= s;
                    }
                }
            }
        }
        self.set_bone(bone, Local { rotation: l.rotation + turn * mix, scale_x: sx, scale_y: sy, ..l });
    }

    #[allow(clippy::too_many_arguments)]
    fn ik_two(&mut self, parent: usize, child: usize, target_x: f32, target_y: f32, flags: IkFlags, uniform: bool, mut softness: f32, mix: f32) {
        let stretch = flags.stretch;
        let bend = if flags.bend { 1.0 } else { -1.0 };
        if self.pose.inherit[parent] != Inherit::Normal || self.pose.inherit[child] != Inherit::Normal {
            return;
        }
        let l = self.applied[parent];
        let k = self.applied[child];
        let (px, py) = (l.x, l.y);
        let (mut psx, mut psy) = (l.scale_x, l.scale_y);
        let (mut sx, mut sy) = (psx, psy);
        let mut csx = k.scale_x;
        let (mut os1, mut os2, mut s2) = (0.0, 0.0, 1.0);
        if psx < 0.0 {
            psx = -psx;
            os1 = 180.0;
            s2 = -1.0;
        }
        if psy < 0.0 {
            psy = -psy;
            s2 = -s2;
        }
        if csx < 0.0 {
            csx = -csx;
            os2 = 180.0;
        }
        let cx = k.x;
        let even = (psx - psy).abs() <= 0.0001;
        let cy = if !even || stretch { 0.0 } else { k.y };
        let [cwx, cwy] = self.mats[parent].point([cx, cy]);
        let p = self.parent(parent);
        let det = p.det();
        let id = if det.abs() <= 0.0001 { 0.0 } else { 1.0 / det };
        let into = |wx: f32, wy: f32| {
            let (x, y) = (wx - p.x, wy - p.y);
            ((x * p.d - y * p.b) * id - px, (y * p.a - x * p.c) * id - py)
        };
        let (dx, dy) = into(cwx, cwy);
        let l1 = (dx * dx + dy * dy).sqrt();
        let mut l2 = self.sk.bones[child].length * csx;
        if l1 < 0.0001 {
            self.ik_one(parent, target_x, target_y, false, stretch, false, mix);
            self.set_bone(child, Local { x: cx, y: cy, rotation: 0.0, ..k });
            return;
        }
        let (mut tx, mut ty) = into(target_x, target_y);
        let mut dd = tx * tx + ty * ty;
        if softness != 0.0 {
            softness *= psx * (csx + 1.0) * 0.5;
            let td = dd.sqrt();
            let over = td - l1 - l2 * psy + softness;
            if over > 0.0 {
                let p = (over / (softness * 2.0)).min(1.0) - 1.0;
                let p = (over - softness * (1.0 - p * p)) / td;
                tx -= p * tx;
                ty -= p * ty;
                dd = tx * tx + ty * ty;
            }
        }
        let (a1, a2);
        if even {
            l2 *= psx;
            // More digits here: for an almost straight limb the last one decides about half a thousandth of a radian.
            let (l1d, l2d) = (f64::from(l1), f64::from(l2));
            let exact = (f64::from(tx).powi(2) + f64::from(ty).powi(2) - l1d * l1d - l2d * l2d) / (2.0 * l1d * l2d);
            let mut cos = exact as f32;
            if exact < -1.0 {
                cos = -1.0;
                a2 = PI * bend;
            } else if exact > 1.0 {
                cos = 1.0;
                a2 = 0.0;
                if stretch {
                    let s = (dd.sqrt() / (l1 + l2) - 1.0) * mix + 1.0;
                    sx *= s;
                    if uniform {
                        sy *= s;
                    }
                }
            } else {
                a2 = exact.acos() as f32 * bend;
            }
            let a = l1 + l2 * cos;
            let b = l2 * a2.sin();
            a1 = (ty * a - tx * b).atan2(tx * a + ty * b);
        } else {
            (a1, a2) = uneven(psx, psy, l1, l2, tx, ty, dd, bend);
        }
        let os = cy.atan2(cx) * s2;
        let wrap = |a: f32| if a > 180.0 { a - 360.0 } else if a < -180.0 { a + 360.0 } else { a };
        let turn = wrap((a1 - os).to_degrees() + os1 - l.rotation);
        self.set_bone(parent, Local { x: px, y: py, rotation: l.rotation + turn * mix, scale_x: sx, scale_y: sy, shear_x: 0.0, shear_y: 0.0 });
        let turn = wrap(((a2 + os).to_degrees() - k.shear_x) * s2 + os2 - k.rotation);
        self.set_bone(child, Local { x: cx, y: cy, rotation: k.rotation + turn * mix, ..k });
    }

    // ---- transform constraint: bones follow another bone

    fn transform(&mut self, index: usize) {
        let c = &self.sk.transforms[index];
        let mix: [f32; 6] = self.pose.values[c.at..c.at + 6].try_into().unwrap_or([0.0; 6]);
        if mix == [0.0; 6] {
            return;
        }
        if let Some(links) = &c.links {
            self.transform_links(c, links, mix);
        } else if c.local {
            self.transform_local(c, mix);
        } else {
            self.transform_world(c, mix);
        }
    }

    fn transform_world(&mut self, c: &Transform, mix: [f32; 6]) {
        let t = self.mats[c.target as usize];
        let sign = if t.det() > 0.0 { PI / 180.0 } else { -PI / 180.0 };
        let (offset_rotation, offset_shear) = (c.offset[0] * sign, c.offset[5] * sign);
        let length = |x: f32, y: f32| (x * x + y * y).sqrt();
        for &bone in &c.bones {
            // Read again each time: the target itself may be one of the bones.
            let from = self.mats[c.target as usize];
            let b = &mut self.mats[bone as usize];
            if mix[0] != 0.0 {
                let own = if c.relative { 0.0 } else { b.c.atan2(b.a) };
                b.rotate(wrap_radians(t.c.atan2(t.a) - own + offset_rotation) * mix[0]);
            }
            if mix[1] != 0.0 || mix[2] != 0.0 {
                let [wx, wy] = from.point([c.offset[1], c.offset[2]]);
                let (ox, oy) = if c.relative { (0.0, 0.0) } else { (b.x, b.y) };
                b.x += (wx - ox) * mix[1];
                b.y += (wy - oy) * mix[2];
            }
            if mix[3] != 0.0 {
                let target = length(t.a, t.c);
                let s = if c.relative {
                    (target - 1.0 + c.offset[3]) * mix[3] + 1.0
                } else {
                    let s = length(b.a, b.c);
                    if s != 0.0 { (s + (target - s + c.offset[3]) * mix[3]) / s } else { s }
                };
                b.a *= s;
                b.c *= s;
            }
            if mix[4] != 0.0 {
                let target = length(t.b, t.d);
                let s = if c.relative {
                    (target - 1.0 + c.offset[4]) * mix[4] + 1.0
                } else {
                    let s = length(b.b, b.d);
                    if s != 0.0 { (s + (target - s + c.offset[4]) * mix[4]) / s } else { s }
                };
                b.b *= s;
                b.d *= s;
            }
            if mix[5] > 0.0 {
                let by = b.d.atan2(b.b);
                let between = t.d.atan2(t.b) - t.c.atan2(t.a);
                let r = if c.relative { wrap_radians(between) - FRAC_PI_2 } else { wrap_radians(between - (by - b.c.atan2(b.a))) };
                let r = by + (r + offset_shear) * mix[5];
                let s = length(b.b, b.d);
                b.b = r.cos() * s;
                b.d = r.sin() * s;
            }
            self.update_applied(bone as usize);
        }
    }

    fn transform_local(&mut self, c: &Transform, mix: [f32; 6]) {
        for &bone in &c.bones {
            let t = self.applied[c.target as usize];
            let mut l = self.applied[bone as usize];
            let o = &c.offset;
            if c.relative {
                l.rotation += (t.rotation + o[0]) * mix[0];
                l.x += (t.x + o[1]) * mix[1];
                l.y += (t.y + o[2]) * mix[2];
                l.scale_x *= (t.scale_x - 1.0 + o[3]) * mix[3] + 1.0;
                l.scale_y *= (t.scale_y - 1.0 + o[4]) * mix[4] + 1.0;
                l.shear_y += (t.shear_y + o[5]) * mix[5];
            } else {
                if mix[0] != 0.0 {
                    l.rotation += wrap_degrees(t.rotation - l.rotation + o[0]) * mix[0];
                }
                l.x += (t.x - l.x + o[1]) * mix[1];
                l.y += (t.y - l.y + o[2]) * mix[2];
                if mix[3] != 0.0 && l.scale_x != 0.0 {
                    l.scale_x += (t.scale_x - l.scale_x + o[3]) * mix[3];
                }
                if mix[4] != 0.0 && l.scale_y != 0.0 {
                    l.scale_y += (t.scale_y - l.scale_y + o[4]) * mix[4];
                }
                if mix[5] != 0.0 {
                    l.shear_y += wrap_degrees(t.shear_y - l.shear_y + o[5]) * mix[5];
                }
            }
            self.set_bone(bone as usize, l);
        }
    }

    /// rotation, x, y, scale x, scale y, shear y
    fn property(&self, bone: usize, property: usize, local: bool) -> f32 {
        if local {
            let l = &self.applied[bone];
            return [l.rotation, l.x, l.y, l.scale_x, l.scale_y, l.shear_y][property];
        }
        let m = &self.mats[bone];
        match property {
            0 => wrap_degrees(angle(m.c, m.a)),
            1 => m.x,
            2 => m.y,
            3 => (m.a * m.a + m.c * m.c).sqrt(),
            4 => (m.b * m.b + m.d * m.d).sqrt(),
            _ => wrap_degrees(angle(m.d, m.b) - angle(m.c, m.a) - 90.0),
        }
    }

    fn transform_links(&mut self, c: &Transform, links: &[Link], mix: [f32; 6]) {
        let mut wanted = [None; 6];
        for l in links {
            let source = self.property(c.target as usize, l.from, c.local_source) + c.offset[l.from];
            let span = l.from_max - l.from_min;
            let mut t = if span != 0.0 { (source - l.from_min) / span } else { 0.0 };
            if c.clamp {
                t = t.clamp(0.0, 1.0);
            }
            wanted[l.to] = Some(l.to_min + t * (l.to_max - l.to_min));
        }
        for &bone in &c.bones {
            let bone = bone as usize;
            let mut out = [0.0; 6];
            for p in 0..6 {
                let now = self.property(bone, p, c.local_target);
                out[p] = now;
                let Some(value) = wanted[p] else { continue };
                if mix[p] == 0.0 {
                    continue;
                }
                let is_scale = p == 3 || p == 4;
                let is_angle = p == 0 || p == 5;
                out[p] = match (c.relative, is_scale, is_angle) {
                    (true, true, _) => now * ((value - 1.0) * mix[p] + 1.0),
                    (true, false, _) => now + value * mix[p],
                    (false, _, true) => now + wrap_degrees(value - now) * mix[p],
                    (false, _, false) => now + (value - now) * mix[p],
                };
            }
            let [rotation, x, y, scale_x, scale_y, shear_y] = out;
            if c.local_target {
                let shear_x = self.applied[bone].shear_x;
                self.set_bone(bone, Local { x, y, rotation, scale_x, scale_y, shear_x, shear_y });
                continue;
            }
            // Build the matrix again from scale and shear, turn it and put it in place.
            let turn = self.mats[bone].c.atan2(self.mats[bone].a);
            let up = turn + (90.0 + shear_y).to_radians();
            let mut m = Mat { a: turn.cos() * scale_x, b: up.cos() * scale_y, c: turn.sin() * scale_x, d: up.sin() * scale_y, x, y };
            m.rotate(rotation.to_radians() - turn);
            self.mats[bone] = m;
            self.update_applied(bone);
        }
    }

    // ---- physics

    fn physics(&mut self, index: usize) {
        let c = &self.sk.physics[index];
        let bone = c.bone as usize;
        let v = &self.pose.values[c.at..c.at + 7];
        let (inertia, strength, damping, mass_inverse, wind, gravity, mix) = (v[0], v[1], v[2], v[3], v[4], v[5], v[6]);
        let s = &mut self.swings[index];
        let m = &mut self.mats[bone];
        let (move_x, move_y) = (c.x > 0.0, c.y > 0.0);
        let (turns, scales) = (c.rotate > 0.0 || c.shear_x > 0.0, c.scale_x > 0.0);
        let length = self.sk.bones[bone].length;
        let (bx, by) = (m.x, m.y);
        let (arm_x, arm_y) = (m.a * length, m.c * length);
        let arm = (arm_x * arm_x + arm_y * arm_y).sqrt();
        let delta = (self.time - s.last_time) as f32;
        let has_arm = (turns || scales) && arm > 0.0001;
        s.last_time = self.time;
        if s.reset || delta < 0.0 {
            s.reset = false;
        } else if delta > 0.0 {
            let dt = delta.min(1.0);
            let most = c.limit * dt;
            let step = c.step;
            let push = mass_inverse * step;
            let damp = damping.clamp(0.0, 1.0).powf(60.0 * step);
            let fx = wind * self.sk.reference_scale * self.place.scale_x;
            let fy = -gravity * self.sk.reference_scale * self.place.scale_y;
            let (ux, uy) = if arm > 0.0 { (arm_x / arm, arm_y / arm) } else { (1.0, 0.0) };
            let (torque, pull) = if has_arm { ((ux * fy - uy * fx) / arm, (ux * fx + uy * fy) / arm) } else { (0.0, 0.0) };
            if move_x || move_y {
                let (mut dx, mut dy) = (s.bone_x - bx, s.bone_y - by);
                limit(&mut dx, &mut dy, most);
                if move_x {
                    s.x[0] += dx * inertia;
                }
                if move_y {
                    s.y[0] += dy * inertia;
                }
            }
            if has_arm {
                let (mut px, mut py) = (s.tip_x - bx - arm_x, s.tip_y - by - arm_y);
                limit(&mut px, &mut py, most);
                px += arm_x;
                py += arm_y;
                if turns {
                    s.turn[0] += (arm_x * py - arm_y * px).atan2(arm_x * px + arm_y * py) * inertia;
                }
                if scales {
                    s.stretch[0] += ((px * arm_x + py * arm_y) / (arm * arm) - 1.0) * inertia;
                }
            }
            s.left += dt;
            while s.left >= step - 1e-4 {
                s.left -= step;
                // Offset and speed of each spring.
                let spring = |state: &mut [f32; 2], force: f32| {
                    state[1] += (force - state[0] * strength) * push;
                    state[0] += state[1] * step;
                    state[1] *= damp;
                };
                if move_x {
                    spring(&mut s.x, fx);
                }
                if move_y {
                    spring(&mut s.y, fy);
                }
                if turns {
                    spring(&mut s.turn, torque);
                }
                if scales {
                    spring(&mut s.stretch, pull);
                }
            }
        }
        // The pose without physics, to see the movement in the next frame.
        (s.bone_x, s.bone_y, s.tip_x, s.tip_y) = (bx, by, bx + arm_x, by + arm_y);
        if mix == 0.0 {
            return;
        }
        if move_x {
            m.x += s.x[0] * mix * c.x;
        }
        if move_y {
            m.y += s.y[0] * mix * c.y;
        }
        if has_arm {
            let r = s.turn[0] * mix * c.rotate;
            if r != 0.0 {
                m.rotate(r);
            }
            let r = s.turn[0] * mix * c.shear_x;
            if r != 0.0 {
                let (sn, cs) = r.sin_cos();
                (m.a, m.c) = (cs * m.a - sn * m.c, sn * m.a + cs * m.c);
            }
            let k = 1.0 + s.stretch[0] * mix * c.scale_x;
            if scales && k > 0.0 {
                m.a *= k;
                m.c *= k;
            }
        }
        self.update_applied(bone);
    }

    // ---- slider: a bone (or a key) chooses the time of an animation

    fn slider(&mut self, index: usize) {
        let c = &self.sk.sliders[index];
        let (mut frame, mix) = (self.pose.values[c.at], self.pose.values[c.at + 1]);
        if mix <= 0.0 || mix.is_nan() {
            return;
        }
        if c.bone != NONE {
            let (m, l) = (&self.mats[c.bone as usize], &self.applied[c.bone as usize]);
            let v = if c.local {
                [l.rotation, l.x, l.y, l.scale_x, l.scale_y, l.shear_x, l.shear_y][c.property]
            } else {
                match c.property {
                    0 => angle(m.c, m.a),
                    1 => m.x,
                    2 => m.y,
                    3 => (m.a * m.a + m.c * m.c).sqrt(),
                    4 => (m.b * m.b + m.d * m.d).sqrt(),
                    5 => 0.0,
                    _ => wrap_degrees(angle(m.d, m.b) - angle(m.c, m.a) - 90.0),
                }
            };
            let span = c.range[1] - c.range[0];
            let t = if span.abs() > 1e-6 { (v - c.range[0]) / span } else { 0.0 };
            frame = c.frames[0] + t * (c.frames[1] - c.frames[0]);
        }
        let animation = &self.sk.animations[c.animation as usize];
        let duration = animation.duration;
        let mut time = frame / self.sk.fps;
        if duration <= 0.0 {
            time = 0.0;
        } else if c.looped {
            time = time.rem_euclid(duration);
        } else {
            time = time.clamp(0.0, duration);
        }
        let head = Playhead { last: time, time, looped: false, alpha: mix.min(1.0), mix: if c.additive { Mix::Add } else { Mix::Replace } };
        let mut to = anim::Applied { sk: self.sk, table: &self.sk.skins[self.skin].table, active: &self.order.active, pose: self.pose, swings: self.swings };
        anim::apply(animation, &mut to, &head, None);
        let n = self.mats.len();
        for &b in &c.driven {
            if self.order.active[b as usize] {
                let local = self.pose.local(n, b as usize);
                self.set_bone(b as usize, local);
            }
        }
    }

    // ---- path: bones lie along a curve

    fn path(&mut self, index: usize) {
        let c = &self.sk.paths[index];
        let v = &self.pose.values[c.at..c.at + 5];
        let (position, spacing, mix_rotate, mix_x, mix_y) = (v[0], v[1], v[2], v[3], v[4]);
        if mix_rotate == 0.0 && mix_x == 0.0 && mix_y == 0.0 {
            return;
        }
        let key = self.pose.shown[c.slot as usize];
        let Some((_, shape)) = self.sk.attachment(self.skin, key) else { return };
        if shape.kind != Kind::Path {
            return;
        }
        let g = &self.sk.geometry[shape.geometry as usize];
        let room = &mut *self.room;
        room.points.clear();
        crate::draw::world_points(self.sk, self.pose, self.mats, c.slot as usize, key, g, |p| room.points.push(p));
        let points = &room.points;
        let count = if shape.closed { points.len() / 3 } else { (points.len() / 3).saturating_sub(1) };
        if count < 1 {
            return;
        }
        let even_speed = shape.constant_speed || shape.lengths.len() < count;
        room.curves.clear();
        room.segments.clear();
        if even_speed {
            let mut total = 0.0;
            for i in 0..count {
                let curve = curve_at(points, i);
                let mut length = 0.0;
                let mut last = curve[0];
                room.segments.push(0.0);
                for s in 1..=PATH_PARTS {
                    let p = curve_point(&curve, s as f32 / PATH_PARTS as f32);
                    length += (p[0] - last[0]).hypot(p[1] - last[1]);
                    last = p;
                    room.segments.push(length);
                }
                total += length;
                room.curves.push(total);
            }
        } else {
            room.curves.extend_from_slice(&shape.lengths[..count]);
        }
        let path_length = room.curves[count - 1];

        // Distance from each place on the path to the next.
        let tangents = c.turn == PathTurn::Tangent;
        let place_count = c.bones.len() + usize::from(!tangents);
        room.spaces.clear();
        room.spaces.push(0.0);
        room.lengths.clear();
        let mut sum = 0.0;
        for (i, &b) in c.bones.iter().enumerate() {
            let m = &self.mats[b as usize];
            let setup = self.sk.bones[b as usize].length;
            let len = (setup * m.a).hypot(setup * m.c);
            room.lengths.push(len);
            if i + 1 >= place_count {
                continue;
            }
            room.spaces.push(match c.spacing {
                Spacing::Length if setup < PATH_TINY => spacing,
                Spacing::Length => (setup + spacing) * len / setup,
                Spacing::Fixed => spacing,
                Spacing::Percent => spacing * path_length,
                Spacing::Proportional => {
                    sum += len;
                    len
                }
            });
        }
        if c.spacing == Spacing::Proportional && sum > 0.0 {
            for s in &mut room.spaces[1..] {
                *s *= spacing * path_length / sum;
            }
        }

        // x, y and direction of each place.
        room.places.clear();
        let mut p = if c.percent { position * path_length } else { position };
        for i in 0..place_count {
            p += room.spaces[i];
            let mut q = p;
            if shape.closed {
                q = if path_length > 0.0 { q.rem_euclid(path_length) } else { 0.0 };
            } else if q < 0.0 {
                let curve = curve_at(points, 0);
                let r = curve_angle(&curve, 0.0);
                room.places.push([curve[0][0] + q * r.cos(), curve[0][1] + q * r.sin(), r]);
                continue;
            } else if q > path_length {
                let curve = curve_at(points, count - 1);
                let r = curve_angle(&curve, 1.0);
                let over = q - path_length;
                room.places.push([curve[3][0] + over * r.cos(), curve[3][1] + over * r.sin(), r]);
                continue;
            }
            let at = room.curves[..count - 1].partition_point(|&end| q > end);
            let start = if at == 0 { 0.0 } else { room.curves[at - 1] };
            let length = room.curves[at] - start;
            let inside = q - start;
            let t = if length < PATH_TINY {
                0.0
            } else if even_speed {
                let seg = &room.segments[at * (PATH_PARTS + 1)..(at + 1) * (PATH_PARTS + 1)];
                let mut s = 1;
                while s < PATH_PARTS && inside > seg[s] {
                    s += 1;
                }
                let part = seg[s] - seg[s - 1];
                let f = if part < PATH_TINY { 0.0 } else { (inside - seg[s - 1]) / part };
                ((s - 1) as f32 + f.clamp(0.0, 1.0)) / PATH_PARTS as f32
            } else {
                (inside / length).clamp(0.0, 1.0)
            };
            let curve = curve_at(points, at);
            let [x, y] = curve_point(&curve, t);
            room.places.push([x, y, curve_angle(&curve, t)]);
        }

        let mut offset = c.offset_rotation.to_radians();
        if self.mats[self.sk.slots[c.slot as usize].bone].det() <= 0.0 {
            offset = -offset;
        }
        for (i, &b) in c.bones.iter().enumerate() {
            let here = self.room.places[i];
            let next = self.room.places.get(i + 1).copied().unwrap_or(here);
            let m = &mut self.mats[b as usize];
            m.x += (here[0] - m.x) * mix_x;
            m.y += (here[1] - m.y) * mix_y;
            let (dx, dy) = (next[0] - here[0], next[1] - here[1]);
            let length = self.room.lengths[i];
            if c.turn == PathTurn::ChainScale && length >= PATH_TINY {
                let s = (dx.hypot(dy) / length - 1.0) * mix_rotate + 1.0;
                m.a *= s;
                m.c *= s;
            }
            if mix_rotate > 0.0 {
                let r = if tangents {
                    here[2]
                } else if self.room.spaces[i + 1] < PATH_TINY {
                    next[2]
                } else {
                    dy.atan2(dx)
                };
                m.rotate(wrap_degrees((r - m.c.atan2(m.a) + offset).to_degrees()).to_radians() * mix_rotate);
            }
            self.update_applied(b as usize);
        }
    }
}

const PATH_TINY: f32 = 0.00001;
/// Each curve is measured in this many pieces.
const PATH_PARTS: usize = 10;

fn curve_at(points: &[[f32; 2]], i: usize) -> [[f32; 2]; 4] {
    std::array::from_fn(|j| points[(3 * i + 1 + j) % points.len()])
}

fn curve_point(c: &[[f32; 2]; 4], t: f32) -> [f32; 2] {
    let m = 1.0 - t;
    let w = [m * m * m, 3.0 * m * m * t, 3.0 * m * t * t, t * t * t];
    [0, 1].map(|k| w[0] * c[0][k] + w[1] * c[1][k] + w[2] * c[2][k] + w[3] * c[3][k])
}

fn curve_angle(c: &[[f32; 2]; 4], t: f32) -> f32 {
    let m = 1.0 - t;
    let between = |i: usize, j: usize| [c[j][0] - c[i][0], c[j][1] - c[i][1]];
    let tiny = |d: [f32; 2]| d[0] * d[0] + d[1] * d[1] < PATH_TINY;
    let mut d = [0, 1].map(|k| 3.0 * (m * m * (c[1][k] - c[0][k]) + 2.0 * m * t * (c[2][k] - c[1][k]) + t * t * (c[3][k] - c[2][k])));
    if tiny(d) {
        // A handle lies on its point: look at the next one.
        d = if t < 0.5 { between(0, 2) } else { between(1, 3) };
        if tiny(d) {
            d = between(0, 3);
        }
    }
    d[1].atan2(d[0])
}

/// The parent matrix without its rotation: a, b, c, d and the rotation that was taken out.
fn without_rotation(p: &Mat, sx: f32, sy: f32) -> (f32, f32, f32, f32, f32) {
    let (pa, pc) = (p.a / sx, p.c / sy);
    let s = pa * pa + pc * pc;
    if s > 0.0001 {
        let s = (pa * p.d / sy - p.b / sx * pc).abs() / s;
        (pa, pc * s, pc, pa * s, angle(pc, pa))
    } else {
        (0.0, p.b, 0.0, p.d, 90.0 - angle(p.d, p.b))
    }
}

/// The parent's directions at this rotation, with length 1.
fn without_scale(p: &Mat, sn: f32, cs: f32, sx: f32, sy: f32, inherit: Inherit) -> (f32, f32, f32, f32) {
    let (mut za, mut zc) = ((p.a * cs + p.b * sn) / sx, (p.c * cs + p.d * sn) / sy);
    let length = (za * za + zc * zc).sqrt();
    if length > 0.00001 {
        za /= length;
        zc /= length;
    }
    let mut s = (za * za + zc * zc).sqrt();
    if inherit == Inherit::NoScale && (p.det() < 0.0) != ((sx < 0.0) != (sy < 0.0)) {
        s = -s;
    }
    let r = FRAC_PI_2 + zc.atan2(za);
    (za, r.cos() * s, zc, r.sin() * s)
}

/// Two bone IK when the first bone is not scaled the same in x and y.
#[allow(clippy::too_many_arguments)]
fn uneven(psx: f32, psy: f32, l1: f32, l2: f32, tx: f32, ty: f32, dd: f32, bend: f32) -> (f32, f32) {
    let (a, b) = (psx * l2, psy * l2);
    let (aa, bb) = (a * a, b * b);
    let ta = ty.atan2(tx);
    let c = bb * l1 * l1 + aa * dd - aa * bb;
    let c1 = -2.0 * bb * l1;
    let c2 = bb - aa;
    let d = c1 * c1 - 4.0 * c2 * c;
    if d >= 0.0 {
        let q = if c1 < 0.0 { -d.sqrt() } else { d.sqrt() };
        let q = -(c1 + q) * 0.5;
        let (r0, r1) = (q / c2, c / q);
        let r = if r0.abs() < r1.abs() { r0 } else { r1 };
        let left = dd - r * r;
        if left >= 0.0 {
            let y = left.sqrt() * bend;
            return (ta - y.atan2(r), (y / psy).atan2((r - l1) / psx));
        }
    }
    // Out of reach: the nearest or the farthest point.
    let mut near = (PI, (l1 - a) * (l1 - a), l1 - a, 0.0);
    let mut far = (0.0, (l1 + a) * (l1 + a), l1 + a, 0.0);
    let c = -a * l1 / (aa - bb);
    if (-1.0..=1.0).contains(&c) {
        let angle = c.acos();
        let (x, y) = (a * angle.cos() + l1, b * angle.sin());
        let d = x * x + y * y;
        if d < near.1 {
            near = (angle, d, x, y);
        }
        if d > far.1 {
            far = (angle, d, x, y);
        }
    }
    let (angle, _, x, y) = if dd <= (near.1 + far.1) * 0.5 { near } else { far };
    (ta - (y * bend).atan2(x), angle * bend)
}
