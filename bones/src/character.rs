//! One living character: its own pose and animations on top of a shared `Skeleton`.

use crate::anim::{self, Applied, Fired, Mix, Playhead};
use crate::data::*;
use crate::draw::{Drawing, Triangles, world_points};
use crate::order::BoneOrder;
use crate::player::{Player, SparePoses};
use crate::pose::Pose;
use crate::world::{Mat, PathRoom, Place, Swing, World};
use glam::{Affine2, Mat2, Vec2};
use std::cell::RefCell;
use std::sync::Arc;

/// Memory that is only needed while a character is worked out. One per thread is enough.
#[derive(Default)]
struct Spare {
    poses: SparePoses,
    applied: Vec<Local>,
    own: Vec<Mat>,
    room: PathRoom,
}

thread_local! {
    static SPARE: RefCell<Spare> = RefCell::new(Spare::default());
}

/// An event that happened in the last update.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Event<'a> {
    pub name: &'a str,
    pub track: usize,
    /// Second of the animation at which it sits.
    pub time: f32,
    pub int: i32,
    pub float: f32,
    pub text: &'a str,
    /// Sound file that belongs to it ("" = none).
    pub sound: &'a str,
    pub volume: f32,
    pub balance: f32,
}

/// What a bounding box is for. Osteon tells it by the start of its name (or of the slot's name).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxKind {
    /// "hit_...": hurts others.
    Hit,
    /// "hurt_...": can be hurt.
    Hurt,
    /// "push_...": pushes others away.
    Push,
    Other,
}

impl BoxKind {
    fn of(name: &str) -> BoxKind {
        let starts = |with: &str| name.get(..with.len()).is_some_and(|s| s.eq_ignore_ascii_case(with));
        if starts("hit_") {
            BoxKind::Hit
        } else if starts("hurt_") {
            BoxKind::Hurt
        } else if starts("push_") {
            BoxKind::Push
        } else {
            BoxKind::Other
        }
    }
}

#[derive(Clone, Debug)]
pub struct Character {
    skeleton: Arc<Skeleton>,
    pub(crate) skin: usize,
    order: Arc<BoneOrder>,
    pub(crate) pose: Pose,
    pub(crate) mats: Vec<Mat>,
    swings: Vec<Swing>,
    pub(crate) player: Player,
    fired: Vec<Fired>,
    time: f64,
    place: Place,
    /// Is multiplied with all colours.
    pub color: [f32; 4],
    /// Is added to all page numbers, so that different skeletons can share one list of triangles.
    pub first_page: u32,
}

impl Character {
    pub fn new(skeleton: Arc<Skeleton>) -> Self {
        let mut c = Character {
            skin: 0,
            order: skeleton.skins[0].order.clone(),
            pose: skeleton.setup.clone(),
            mats: vec![Mat::ONE; skeleton.bones.len()],
            swings: vec![Swing::new(0.0); skeleton.physics.len()],
            player: Player::new(),
            fired: Vec::new(),
            time: 0.0,
            place: Place { x: 0.0, y: 0.0, scale_x: 1.0, scale_y: 1.0 },
            color: [1.0; 4],
            first_page: 0,
            skeleton,
        };
        // Without physics: hair starts to hang from the first real pose, not from the setup pose.
        c.work_out(false);
        c
    }

    pub fn skeleton(&self) -> &Arc<Skeleton> {
        &self.skeleton
    }

    // ---- place in the world

    /// Moves the character. Physics constraints (hair, capes) swing with it.
    pub fn set_position(&mut self, position: Vec2) {
        (self.place.x, self.place.y) = (position.x, position.y);
    }
    pub fn position(&self) -> Vec2 {
        Vec2::new(self.place.x, self.place.y)
    }
    /// Size of the character. A negative x looks the other way. Zero is not possible and becomes very small.
    pub fn set_scale(&mut self, scale: Vec2) {
        let safe = |v: f32| if v.abs() < 1e-5 { 1e-5 } else { v };
        (self.place.scale_x, self.place.scale_y) = (safe(scale.x), safe(scale.y));
    }
    pub fn scale(&self) -> Vec2 {
        Vec2::new(self.place.scale_x, self.place.scale_y)
    }
    /// Like `set_position`, but nothing swings because of it (a door, a new level).
    pub fn teleport(&mut self, position: Vec2) {
        let by = position - self.position();
        self.set_position(position);
        self.swings.iter_mut().for_each(|s| s.shift(by.x, by.y));
    }
    /// Lets hair, capes and other physics hang still again.
    pub fn reset_physics(&mut self) {
        let time = self.time;
        self.swings.iter_mut().for_each(|s| *s = Swing::new(time));
    }

    // ---- animations

    /// Plays an animation on track 0 and fades over from the one before. False when there is no such animation.
    /// Every call starts it from the beginning, so call it only when something changes.
    pub fn play(&mut self, name: &str, looped: bool) -> bool {
        self.play_on(0, name, looped)
    }

    /// Higher tracks play on top of lower ones, for example an attack while running. At most 64 tracks.
    pub fn play_on(&mut self, track: usize, name: &str, looped: bool) -> bool {
        let Some(animation) = self.skeleton.animation(name).filter(|_| track < MOST_TRACKS) else { return false };
        self.player.play(track, animation as u32, looped);
        true
    }

    /// Plays an animation after the one that is playing now. `delay` is the time from the start of that one;
    /// 0 = at its end, just early enough to fade over.
    pub fn queue(&mut self, track: usize, name: &str, looped: bool, delay: f32) -> bool {
        let Some(animation) = self.skeleton.animation(name).filter(|_| track < MOST_TRACKS) else { return false };
        self.player.queue(&self.skeleton, track, animation as u32, looped, delay);
        true
    }

    /// Blends between animations by a value, for example `&[(0.0, "idle"), (1.0, "walk"), (3.0, "run")]` by speed.
    pub fn play_blend(&mut self, track: usize, clips: &[(f32, &str)], value: f32, looped: bool) -> bool {
        let found: Vec<_> = clips.iter().filter_map(|(at, name)| Some((*at, self.skeleton.animation(name)? as u32))).collect();
        if found.is_empty() || track >= MOST_TRACKS {
            return false;
        }
        self.player.play_blend(track, &found, value, looped);
        true
    }
    pub fn set_blend(&mut self, track: usize, value: f32) {
        self.player.set_blend(&self.skeleton, track, value);
    }

    /// Fades a track out to what is below it.
    pub fn fade_out(&mut self, track: usize, seconds: f32) {
        if track < self.player.tracks.len() {
            self.player.fade_out(track, seconds);
        }
    }
    /// Stops a track at once.
    pub fn stop(&mut self, track: usize) {
        self.player.stop(track);
    }

    /// Speed of all animations of this character, 1 = normal.
    pub fn set_speed(&mut self, speed: f32) {
        self.player.speed = speed;
    }
    /// Speed of the animation that plays on this track now.
    pub fn set_track_speed(&mut self, track: usize, speed: f32) {
        if let Some(e) = self.player.current_mut(track) {
            e.speed = speed;
        }
    }
    /// How strongly the animation on this track is used, 0 to 1.
    pub fn set_strength(&mut self, track: usize, strength: f32) {
        if let Some(e) = self.player.current_mut(track) {
            e.alpha = strength;
        }
    }
    /// An additive track adds its movement to the tracks below instead of replacing it.
    pub fn set_additive(&mut self, track: usize, additive: bool) {
        if track < MOST_TRACKS {
            self.player.setup(track).additive = additive;
        }
    }
    /// The track only moves these bones and everything that hangs on them. An empty list means all bones.
    pub fn set_mask(&mut self, track: usize, bones: &[&str]) {
        if track >= MOST_TRACKS {
            return;
        }
        let mut mask = Vec::new();
        if !bones.is_empty() {
            for (i, b) in self.skeleton.bones.iter().enumerate() {
                let with_parent = b.parent.is_some_and(|p| mask[p]);
                mask.push(with_parent || bones.contains(&self.skeleton.bones[i].name.as_str()));
            }
        }
        self.player.setup(track).mask = mask;
    }
    /// Seconds to fade from one animation to the next, when `set_fade` does not say otherwise. At first 0.2.
    pub fn set_default_fade(&mut self, seconds: f32) {
        self.player.default_mix = seconds;
    }
    pub fn set_fade(&mut self, from: &str, to: &str, seconds: f32) -> bool {
        let (Some(from), Some(to)) = (self.skeleton.animation(from), self.skeleton.animation(to)) else { return false };
        self.player.set_mix(from as u32, to as u32, seconds);
        true
    }

    /// Name of the animation on a track.
    pub fn playing(&self, track: usize) -> Option<&str> {
        let e = self.player.current(track)?;
        self.skeleton.animations.get(e.animation as usize).map(|a| a.name.as_str())
    }
    /// Seconds since the animation on this track started.
    pub fn track_time(&self, track: usize) -> f32 {
        self.player.current(track).map_or(0.0, |e| e.time)
    }
    /// Jumps to a second of the animation. Events in between do not fire.
    pub fn set_track_time(&mut self, track: usize, time: f32) {
        if let Some(e) = self.player.current_mut(track) {
            (e.time, e.last) = (time, time);
        }
    }
    /// True when an animation without loop has reached its end (or when the track is empty).
    pub fn finished(&self, track: usize) -> bool {
        self.player.current(track).is_none_or(|e| !e.looped && e.time >= self.player.length(&self.skeleton, e))
    }

    // ---- every frame

    /// Moves everything on by `delta` seconds. This is all that a game must call, once per frame.
    pub fn update(&mut self, delta: f32) {
        self.animate(delta);
        self.place_bones();
    }

    /// The first half of `update`: animations only. Change bones with `set_local` after it, then call `place_bones`.
    pub fn animate(&mut self, delta: f32) {
        self.advance(delta);
        self.apply();
    }

    pub(crate) fn advance(&mut self, delta: f32) {
        let delta = if delta.is_finite() { delta } else { 0.0 };
        self.player.advance(&self.skeleton, delta);
        self.time += f64::from(delta);
    }

    pub(crate) fn apply(&mut self) {
        let sk = &*self.skeleton;
        self.fired.clear();
        self.pose.copy_from(&sk.setup, &sk.deform_at);
        let mut to = Applied { sk, table: &sk.skins[self.skin].table, active: &self.order.active, pose: &mut self.pose, swings: &mut self.swings };
        SPARE.with_borrow_mut(|spare| self.player.apply(&mut to, &mut spare.poses, &mut self.fired));
    }

    /// The second half of `update`: constraints and the place of every bone.
    pub fn place_bones(&mut self) {
        self.work_out(true);
    }

    fn work_out(&mut self, physics: bool) {
        SPARE.with_borrow_mut(|spare| {
            spare.applied.resize(self.mats.len(), Local::default());
            spare.own.resize(self.mats.len(), Mat::ONE);
            let mut world = World {
                sk: &self.skeleton,
                order: &self.order,
                skin: self.skin,
                place: self.place,
                pose: &mut self.pose,
                mats: &mut self.mats,
                own: &mut spare.own,
                applied: &mut spare.applied,
                swings: &mut self.swings,
                room: &mut spare.room,
                time: self.time,
            };
            world.update(physics);
        });
    }

    /// Adds this character's triangles, from back to front.
    pub fn draw(&self, out: &mut Triangles) {
        self.drawing().add(out);
    }

    pub(crate) fn drawing(&self) -> Drawing<'_> {
        Drawing {
            sk: &self.skeleton,
            table: &self.skeleton.skins[self.skin].table,
            active: &self.order.active,
            pose: &self.pose,
            mats: &self.mats,
            color: self.color,
            first_page: self.first_page,
        }
    }

    /// For an editor: shows the character at one moment of one animation (None = without animation). What plays on the
    /// tracks is not used and physics stands still.
    pub fn show(&mut self, animation: Option<&str>, time: f32) -> bool {
        let sk = &*self.skeleton;
        let found = animation.map(|name| sk.animation(name));
        self.pose.copy_from(&sk.setup, &sk.deform_at);
        if let Some(Some(a)) = found {
            let mut to = Applied { sk, table: &sk.skins[self.skin].table, active: &self.order.active, pose: &mut self.pose, swings: &mut self.swings };
            anim::apply(&sk.animations[a], &mut to, &Playhead { last: -1.0, time, looped: false, alpha: 1.0, mix: Mix::Setup }, None);
        }
        self.work_out(false);
        found != Some(None)
    }

    // ---- questions

    /// The slots in the order in which they are drawn now, the first one behind all others.
    pub fn draw_order(&self) -> impl Iterator<Item = usize> {
        self.pose.order.iter().map(|&s| s as usize)
    }

    /// Events of the last update, in the order in which they were found.
    pub fn events(&self) -> impl Iterator<Item = Event<'_>> {
        self.fired.iter().map(|f| {
            let key = &self.skeleton.animations[f.animation as usize].events[f.key as usize];
            let info = &self.skeleton.events[key.event as usize];
            Event {
                name: &info.name,
                track: f.track as usize,
                time: key.time,
                int: key.int,
                float: key.float,
                text: &key.text,
                sound: &info.sound,
                volume: key.volume,
                balance: key.balance,
            }
        })
    }

    /// Where a bone starts, in the world. Ask by name now and then, or find the number once with `Skeleton::bone`.
    pub fn bone_position(&self, name: &str) -> Option<Vec2> {
        self.skeleton.bone(name).map(|i| self.bone_transform(i).translation)
    }
    /// Place, turn and size of a bone, to put a sword into a hand. A bone number that does not exist gives the first bone.
    pub fn bone_transform(&self, bone: usize) -> Affine2 {
        let m = self.mats.get(bone).unwrap_or(&self.mats[0]);
        Affine2 { matrix2: Mat2::from_cols(Vec2::new(m.a, m.c), Vec2::new(m.b, m.d)), translation: Vec2::new(m.x, m.y) }
    }
    /// The local values that the animations gave to a bone.
    pub fn local(&self, bone: usize) -> Option<Local> {
        (bone < self.mats.len()).then(|| self.pose.local(self.mats.len(), bone))
    }
    /// Changes a bone until the next `animate`, for example to look at the mouse.
    pub fn set_local(&mut self, bone: usize, local: Local) {
        if bone < self.mats.len() {
            self.pose.put(self.mats.len(), bone, &local);
        }
    }

    /// For an editor that drags a bone: a point in the world as seen from the parent of the bone, as `Local::x` and `y`.
    pub fn seen_from_parent(&self, bone: usize, point: Vec2) -> Vec2 {
        let parent = self.skeleton.bones.get(bone).and_then(|b| b.parent);
        let around = match parent {
            Some(p) => self.bone_transform(p),
            None => Affine2::from_scale_angle_translation(self.scale(), 0.0, self.position()),
        };
        if around.matrix2.determinant().abs() < 1e-12 { Vec2::ZERO } else { around.inverse().transform_point2(point) }
    }

    /// For an editor: the slot of the topmost picture at this place.
    pub fn slot_at(&self, point: Vec2) -> Option<usize> {
        let d = self.drawing();
        let mut corners: Vec<Vec2> = Vec::new();
        self.pose.order.iter().rev().map(|&s| s as usize).find(|&slot| {
            let Some(a) = d.attachment(slot) else { return false };
            corners.clear();
            d.picture_points(slot, a, |p| corners.push(p.into()));
            let triangles = match self.skeleton.geometry.get(a.geometry as usize) {
                _ if corners.is_empty() => return false,
                Some(g) => &g.triangles[..],
                None => &[0, 1, 2, 2, 3, 0],
            };
            triangles.as_chunks::<3>().0.iter().any(|t| {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| corners[i as usize]);
                let sides = [(b - a).perp_dot(point - a), (c - b).perp_dot(point - b), (a - c).perp_dot(point - c)];
                sides.iter().all(|s| *s >= 0.0) || sides.iter().all(|s| *s <= 0.0)
            })
        })
    }

    /// Smallest box around all pictures: lower left and upper right corner. None when nothing is shown.
    pub fn bounds(&self) -> Option<(Vec2, Vec2)> {
        let (mut low, mut high) = (Vec2::INFINITY, Vec2::NEG_INFINITY);
        let d = self.drawing();
        for slot in 0..self.skeleton.slots.len() {
            if let Some(a) = d.attachment(slot) {
                d.picture_points(slot, a, |p| {
                    low = low.min(p.into());
                    high = high.max(p.into());
                });
            }
        }
        (low.x <= high.x).then_some((low, high))
    }

    /// Calls `each` with every bounding box that is shown now: kind, name and corners. `points` is only memory.
    pub fn boxes(&self, points: &mut Vec<Vec2>, mut each: impl FnMut(BoxKind, &str, &[Vec2])) {
        let sk = &*self.skeleton;
        let d = self.drawing();
        for (i, slot) in sk.slots.iter().enumerate() {
            let Some(a) = d.attachment(i).filter(|a| a.kind == Kind::Box && a.geometry != NONE) else { continue };
            points.clear();
            let shown = self.pose.shown[i];
            world_points(sk, &self.pose, &self.mats, i, shown, &sk.geometry[a.geometry as usize], |p| points.push(p.into()));
            let name = &sk.keys[shown as usize].name;
            let kind = match BoxKind::of(name) {
                BoxKind::Other => BoxKind::of(&slot.name),
                kind => kind,
            };
            each(kind, name, points);
        }
    }

    /// Place and direction (degrees) of a point attachment, for example where a bullet leaves the gun.
    pub fn point(&self, slot: usize) -> Option<(Vec2, f32)> {
        if slot >= self.skeleton.slots.len() {
            return None;
        }
        let a = self.drawing().attachment(slot).filter(|a| a.kind == Kind::Point)?;
        let m = &self.mats[self.skeleton.slots[slot].bone];
        let (sn, cs) = a.local.rotation.to_radians().sin_cos();
        let direction = (cs * m.c + sn * m.d).atan2(cs * m.a + sn * m.b).to_degrees();
        Some((m.point([a.local.x, a.local.y]).into(), direction))
    }

    // ---- looks

    /// Puts on another skin. What is not in it comes from the default skin.
    pub fn set_skin(&mut self, name: &str) -> bool {
        let Some(skin) = self.skeleton.skin(name) else { return false };
        self.skin = skin;
        self.order = self.skeleton.skins[skin].order.clone();
        let (now, setup) = (&mut self.pose, &self.skeleton.setup);
        now.shown.copy_from_slice(&setup.shown);
        now.deform_for.fill(NONE);
        true
    }
    pub fn skin(&self) -> &str {
        &self.skeleton.skins[self.skin].name
    }
    /// Name of the picture (attachment) that a slot shows.
    pub fn shown(&self, slot: usize) -> Option<&str> {
        self.skeleton.keys.get(*self.pose.shown.get(slot)? as usize).map(|k| k.name.as_str())
    }
}

/// Higher track numbers are refused.
const MOST_TRACKS: usize = 64;
