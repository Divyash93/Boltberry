//! The character that the bone page works on: all changes, undo, and a ready-made person.
//! Knows nothing about windows, so all of it can be tested.

use boltberry::Picture;
use boltberry_bones::{Character, Ease, Local, Project, Row};
use boltberry::Vec2;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub type Done = Result<(), String>;
/// Keys are only at these places in time.
pub const FPS: f32 = 30.0;
/// More undo steps are not kept.
const STEPS: usize = 200;

/// The nearest place for a key.
pub fn on_frame(time: f32) -> f32 {
    ((time * FPS).round() / FPS).max(0.0)
}

fn local_angle(v: Vec2) -> f32 {
    v.y.atan2(v.x).to_degrees()
}

/// An angle from -180 to 180.
fn short_way(degrees: f32) -> f32 {
    degrees - (degrees / 360.0).round() * 360.0
}

/// The rows that a bone has on the timeline.
pub fn rows(bone: &str) -> [(&'static str, Row<'_>); 3] {
    [("Turn", Row::Rotate(bone)), ("Move", Row::Move(bone)), ("Size", Row::Scale(bone))]
}

pub struct Rig {
    pub path: PathBuf,
    pub project: Project,
    pub character: Character,
    undo: Vec<Project>,
    redo: Vec<Project>,
    /// Changes with the same name in a row are one step back.
    group: String,
    pub unsaved: bool,
}

impl Rig {
    pub fn open(path: &Path) -> Result<Self, String> {
        if path.with_extension("atlas").is_file() {
            return Err("This character was exported with an atlas. Change it in Osteon 2D, or use its project file (.ost) here".into());
        }
        Self::with(path, Project::load(path)?)
    }

    fn with(path: &Path, project: Project) -> Result<Self, String> {
        let character = Character::new(Arc::new(project.build(None)?));
        Ok(Self { path: path.to_path_buf(), project, character, undo: Vec::new(), redo: Vec::new(), group: String::new(), unsaved: false })
    }

    pub fn save(&mut self) -> Done {
        if std::mem::take(&mut self.unsaved) {
            self.project.save(&self.path)?;
        }
        Ok(())
    }

    /// Does something to the character. If it does not work, nothing is changed.
    pub fn change<T>(&mut self, group: &str, make: impl FnOnce(&mut Project) -> Result<T, String>) -> Result<T, String> {
        let mut new = self.project.clone();
        let answer = make(&mut new)?;
        if new == self.project {
            return Ok(answer);
        }
        self.show_project(&new)?;
        let old = std::mem::replace(&mut self.project, new);
        if group.is_empty() || group != self.group {
            self.undo.push(old);
            if self.undo.len() > STEPS {
                self.undo.remove(0);
            }
        }
        self.group = group.into();
        self.redo.clear();
        self.unsaved = true;
        Ok(answer)
    }

    fn show_project(&mut self, project: &Project) -> Done {
        self.character = Character::new(Arc::new(project.build(None)?));
        Ok(())
    }

    /// The next change is a step of its own.
    pub fn end_group(&mut self) {
        self.group.clear();
    }

    pub fn go(&mut self, back: bool) -> bool {
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        let Some(project) = from.pop() else { return false };
        to.push(std::mem::replace(&mut self.project, project));
        self.end_group();
        self.unsaved = true;
        let project = self.project.clone();
        self.show_project(&project).is_ok()
    }

    pub fn number(&self, bone: &str) -> usize {
        self.character.skeleton().bone(bone).unwrap_or(0)
    }

    /// Where a bone begins and ends.
    pub fn ends(&self, bone: &str) -> [Vec2; 2] {
        let way = self.character.bone_transform(self.number(bone));
        let length = self.project.bone_length(bone).unwrap_or(0.0);
        [way.translation, way.transform_point2(Vec2::new(length, 0.0))]
    }

    /// The bone near this place.
    pub fn bone_at(&self, point: Vec2, near: f32) -> Option<String> {
        let mut best = (near, None);
        for name in self.project.bone_names() {
            let [a, b] = self.ends(&name);
            let along = (b - a).length_squared();
            let part = if along > 0.0 { ((point - a).dot(b - a) / along).clamp(0.0, 1.0) } else { 0.0 };
            let far = point.distance(a.lerp(b, part));
            // Of bones that meet at one place, the later one is on top.
            if far <= best.0 {
                best = (far, Some(name));
            }
        }
        best.1
    }

    /// How a bone stands now, with the animation.
    pub fn stands(&self, bone: &str) -> Local {
        self.character.local(self.number(bone)).unwrap_or_default()
    }

    /// `from` and `to` are places in the world, and `was` how the bone stood at first.
    pub fn moved(&self, bone: &str, was: Local, from: Vec2, to: Vec2) -> Local {
        let i = self.number(bone);
        let by = self.character.seen_from_parent(i, to) - self.character.seen_from_parent(i, from);
        Local { x: was.x + by.x, y: was.y + by.y, ..was }
    }

    pub fn turned(&self, bone: &str, was: Local, from: Vec2, to: Vec2) -> Local {
        let i = self.number(bone);
        let middle = Vec2::new(was.x, was.y);
        let angle = |p| local_angle(self.character.seen_from_parent(i, p) - middle);
        Local { rotation: was.rotation + short_way(angle(to) - angle(from)), ..was }
    }

    /// Pulls the end of a bone to a place. The bone before it helps, like an arm or a leg.
    /// Gives how both stand then.
    pub fn pulled(&self, bone: &str, to: Vec2) -> Option<[(String, Local); 2]> {
        let parent = self.project.parent(bone)?.to_string();
        let ([a, _], [b, c]) = (self.ends(&parent), self.ends(bone));
        let (upper, lower) = (a.distance(b), b.distance(c));
        if upper < 0.01 || lower < 0.01 {
            return None;
        }
        let way = to - a;
        let far = way.length().clamp((upper - lower).abs() + 0.001, (upper + lower) * 0.9999).max(0.001);
        // It keeps bending to the side it is bent to now.
        let side = if (b - a).perp_dot(c - a) > 0.0 { -1.0 } else { 1.0 };
        let bend = ((upper * upper + far * far - lower * lower) / (2.0 * upper * far)).clamp(-1.0, 1.0).acos();
        let first = way.to_angle() + bend * side;
        let elbow = a + Vec2::from_angle(first) * upper;
        let hand = a + way.normalize_or(Vec2::X) * far;
        let turn = |new: Vec2, old: Vec2| short_way(local_angle(new) - local_angle(old));
        let (one, two) = (turn(elbow - a, b - a), turn(hand - elbow, c - b));
        let (p, q) = (self.stands(&parent), self.stands(bone));
        Some([
            (parent, Local { rotation: p.rotation + one, ..p }),
            (bone.into(), Local { rotation: q.rotation + short_way(two - one), ..q }),
        ])
    }

    /// Everything that has keys.
    fn all_rows<'a>(bones: &'a [String], slots: &'a [String]) -> Vec<Row<'a>> {
        let bones = bones.iter().flat_map(|b| [Row::Rotate(b), Row::Move(b), Row::Scale(b), Row::Shear(b)]);
        bones.chain(slots.iter().flat_map(|s| [Row::Color(s), Row::Picture(s)])).chain([Row::Order]).collect()
    }

    /// All times with a key.
    pub fn times(&self, animation: &str) -> Vec<f32> {
        let (bones, slots) = (self.project.bone_names(), self.project.slot_names());
        let mut times: Vec<f32> = Self::all_rows(&bones, &slots).into_iter().flat_map(|r| self.project.key_times(animation, r)).collect();
        times.sort_by(f32::total_cmp);
        times.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
        times
    }
}

/// What can be done to a whole animation. Several keys at once.
pub trait Keys {
    /// A bone stands like this at one moment. Without an animation it always does.
    fn pose(&mut self, at: Option<(&str, f32)>, bone: &str, pose: &Local) -> Done;
    /// Does it to one row, or to all that have a key at this time.
    fn each(&mut self, animation: &str, row: Option<Row>, time: f32, make: impl FnMut(&mut Project, Row) -> Done) -> Done;
    fn close(&mut self, animation: &str) -> Done;
}

impl Keys for Project {
    fn pose(&mut self, at: Option<(&str, f32)>, bone: &str, pose: &Local) -> Done {
        let Some((animation, time)) = at else { return self.set_bone(bone, pose) };
        let rest = self.bone(bone).ok_or("This bone is gone")?;
        if time > 0.0 {
            // A row starts with how it stands at rest, or it would jump there from the first key.
            let differs = [pose.rotation != rest.rotation, (pose.x, pose.y) != (rest.x, rest.y), (pose.scale_x, pose.scale_y) != (rest.scale_x, rest.scale_y)];
            let start: [&[f32]; 3] = [&[0.0], &[0.0, 0.0], &[1.0, 1.0]];
            for (i, (_, row)) in rows(bone).into_iter().enumerate() {
                if differs[i] && self.key_times(animation, row).is_empty() {
                    self.set_key(animation, row, 0.0, start[i], Ease::SMOOTH)?;
                }
            }
        }
        self.set_pose_key(animation, bone, time, pose, Ease::SMOOTH)
    }

    fn each(&mut self, animation: &str, row: Option<Row>, time: f32, mut make: impl FnMut(&mut Project, Row) -> Done) -> Done {
        if let Some(row) = row {
            return make(self, row);
        }
        let (bones, slots) = (self.bone_names(), self.slot_names());
        for row in Rig::all_rows(&bones, &slots) {
            if self.key_times(animation, row).iter().any(|t| (t - time).abs() < 1e-3) {
                make(self, row)?;
            }
        }
        Ok(())
    }

    /// The end becomes like the start, so that it can play again and again without a jump.
    fn close(&mut self, animation: &str) -> Done {
        let end = self.duration(animation).filter(|d| *d > 0.0).ok_or("Set a key at a later time first")?;
        for bone in self.bone_names() {
            for (_, row) in rows(&bone) {
                let Some(first) = self.key_times(animation, row).first().copied() else { continue };
                let values = self.key(animation, row, first).ok_or("Osteon 2D made this animation in a way that I can not close")?;
                self.set_key(animation, row, end, &values, Ease::SMOOTH)?;
            }
        }
        Ok(())
    }
}

/// A new character with only its first bone.
pub fn empty() -> Project {
    let mut new = Project::new();
    new.set_images_folder("./");
    new
}

/// Pixels of the ready pictures for one point of the character.
const FINE: u32 = 3;

/// A picture that is a thick line from top to bottom with round ends.
fn limb(size: [u32; 2], color: [u8; 3], round: f32) -> Picture {
    let ([w, h], round) = (size.map(|s| s * FINE), round * FINE as f32);
    let (wide, high) = (w as f32, h as f32);
    let r = round.min(wide * 0.5).min(high * 0.5);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for i in 0..w * h {
        let p = Vec2::new((i % w) as f32 + 0.5, (i / w) as f32 + 0.5) - Vec2::new(wide, high) * 0.5;
        let away = (p.abs() - (Vec2::new(wide, high) * 0.5 - r)).max(Vec2::ZERO).length() - r;
        // A bit darker on the right side.
        let light = 1.0 - (p.x / wide + 0.5) * 0.22;
        rgba.extend(color.map(|c| (c as f32 * light) as u8));
        rgba.push(((0.5 - away).clamp(0.0, 1.0) * 255.0) as u8);
    }
    Picture { width: w, height: h, rgba }
}

/// Its name, the bone, where on it from its start to its end, size, colour, how round.
type Piece = (&'static str, &'static str, f32, [u32; 2], [u8; 3], f32);

const SKIN: [u8; 3] = [240, 190, 150];
const SHIRT: [u8; 3] = [176, 216, 60];
const TROUSERS: [u8; 3] = [70, 84, 108];

fn darker(c: [u8; 3]) -> [u8; 3] {
    c.map(|c| (c as f32 * 0.72) as u8)
}

/// A person that can already stand, walk and jump. Its pictures are put into `folder/short`, and
/// can be painted over or changed for others.
pub fn person(folder: &Path, short: &str) -> Result<Project, String> {
    let mut p = empty();
    // Parent, name, x, y, angle, length.
    let bones: [(&str, &str, f32, f32, f32, f32); 11] = [
        ("root", "hip", 0.0, 72.0, 0.0, 0.0),
        ("hip", "arm back", 0.0, 50.0, -90.0, 26.0),
        ("arm back", "hand back", 26.0, 0.0, 12.0, 26.0),
        ("hip", "leg back", 0.0, 0.0, -90.0, 34.0),
        ("leg back", "foot back", 34.0, 0.0, -4.0, 34.0),
        ("hip", "body", 0.0, 0.0, 90.0, 56.0),
        ("body", "head", 58.0, 0.0, 0.0, 40.0),
        ("hip", "leg front", 0.0, 0.0, -90.0, 34.0),
        ("leg front", "foot front", 34.0, 0.0, -4.0, 34.0),
        ("body", "arm front", 50.0, 0.0, 180.0, 26.0),
        ("arm front", "hand front", 26.0, 0.0, 12.0, 26.0),
    ];
    for (parent, name, x, y, rotation, length) in bones {
        p.add_bone(name, parent, &Local { x, y, rotation, ..Default::default() }, length)?;
    }
    // The arms belong to the body, so that they lean with it.
    p.set_parent("arm back", "body", true)?;
    let pieces: [Piece; 10] = [
        ("arm back", "arm back", 13.0, [13, 38], darker(SHIRT), 9.0),
        ("hand back", "hand back", 13.0, [11, 36], darker(SKIN), 9.0),
        ("foot back", "foot back", 17.0, [14, 46], darker(TROUSERS), 9.0),
        ("leg back", "leg back", 17.0, [17, 48], darker(TROUSERS), 9.0),
        ("body", "body", 27.0, [36, 68], SHIRT, 16.0),
        ("head", "head", 21.0, [46, 48], SKIN, 23.0),
        ("foot front", "foot front", 17.0, [14, 46], TROUSERS, 9.0),
        ("leg front", "leg front", 17.0, [17, 48], TROUSERS, 9.0),
        ("hand front", "hand front", 13.0, [11, 36], SKIN, 9.0),
        ("arm front", "arm front", 13.0, [13, 38], SHIRT, 9.0),
    ];
    let to = folder.join(short);
    std::fs::create_dir_all(&to).map_err(|e| format!("I can not make the folder {short}: {e}"))?;
    for (file, bone, along, size, color, round) in pieces {
        let mut picture = limb(size, color, round);
        if file == "head" {
            // Two eyes that look to the right.
            let half = Vec2::new(2.2, 3.6) * FINE as f32;
            for (i, pixel) in picture.rgba.chunks_exact_mut(4).enumerate() {
                let p = Vec2::new((i as u32 % picture.width) as f32, (i as u32 / picture.width) as f32) + 0.5;
                for eye in [Vec2::new(29.0, 23.0), Vec2::new(38.5, 23.0)] {
                    let near = ((1.0 - ((p - eye * FINE as f32) / half).length()) * half.x + 0.5).clamp(0.0, 1.0);
                    for (c, dark) in pixel.iter_mut().zip([40.0, 34.0, 34.0]) {
                        *c = (*c as f32 * (1.0 - near) + dark * near) as u8;
                    }
                }
            }
        }
        std::fs::write(to.join(format!("{file}.png")), picture.to_png()?).map_err(|e| format!("I can not save {file}.png: {e}"))?;
        // The files stand upright. The bones of the body point up, the others down.
        let rotation = if matches!(bone, "body" | "head") { -90.0 } else { 90.0 };
        let at = Local { x: along, rotation, ..Default::default() };
        p.add_picture(bone, &format!("{short}/{file}"), Vec2::new(size[0] as f32, size[1] as f32), &at)?;
    }
    moves(&mut p)?;
    Ok(p)
}

/// Turns a bone at times of the same distance.
fn swing(p: &mut Project, animation: &str, bone: &str, step: f32, degrees: &[f32]) -> Done {
    for (i, d) in degrees.iter().enumerate() {
        p.set_key(animation, Row::Rotate(bone), on_frame(i as f32 * step), &[*d], Ease::SMOOTH)?;
    }
    Ok(())
}

fn lift(p: &mut Project, animation: &str, step: f32, heights: &[f32]) -> Done {
    for (i, y) in heights.iter().enumerate() {
        p.set_key(animation, Row::Move("hip"), on_frame(i as f32 * step), &[0.0, *y], Ease::SMOOTH)?;
    }
    Ok(())
}

fn moves(p: &mut Project) -> Done {
    for name in ["stand", "walk", "jump"] {
        p.add_animation(name)?;
    }
    swing(p, "stand", "body", 0.8, &[0.0, 1.5, 0.0])?;
    swing(p, "stand", "arm front", 0.8, &[0.0, 4.0, 0.0])?;
    swing(p, "stand", "arm back", 0.8, &[0.0, 3.0, 0.0])?;
    lift(p, "stand", 0.8, &[0.0, -1.5, 0.0])?;

    let (thigh, knee) = ([26.0, 2.0, -24.0, 8.0, 26.0], [-4.0, -8.0, -16.0, -58.0, -4.0]);
    // The other leg does the same half a step later.
    let later = |v: [f32; 5]| [v[2], v[3], v[4], v[1], v[2]];
    swing(p, "walk", "leg front", 0.2, &thigh)?;
    swing(p, "walk", "foot front", 0.2, &knee)?;
    swing(p, "walk", "leg back", 0.2, &later(thigh))?;
    swing(p, "walk", "foot back", 0.2, &later(knee))?;
    swing(p, "walk", "arm front", 0.2, &later(thigh))?;
    swing(p, "walk", "arm back", 0.2, &thigh)?;
    swing(p, "walk", "hand front", 0.4, &[14.0, 26.0, 14.0])?;
    swing(p, "walk", "hand back", 0.4, &[26.0, 14.0, 26.0])?;
    swing(p, "walk", "body", 0.4, &[-5.0, -5.0, -5.0])?;
    lift(p, "walk", 0.2, &[-4.0, 0.0, -4.0, 0.0, -4.0])?;

    for leg in ["front", "back"] {
        let more = if leg == "front" { 18.0 } else { -12.0 };
        swing(p, "jump", &format!("leg {leg}"), 0.2, &[0.0, 42.0, more, 0.0])?;
        swing(p, "jump", &format!("foot {leg}"), 0.2, &[0.0, -78.0, -24.0, 0.0])?;
        swing(p, "jump", &format!("arm {leg}"), 0.2, &[0.0, -36.0, 130.0, 0.0])?;
    }
    swing(p, "jump", "body", 0.2, &[0.0, -14.0, 3.0, 0.0])?;
    lift(p, "jump", 0.2, &[0.0, -17.0, 3.0, 0.0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("boltberry-rig-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn hero(name: &str) -> (PathBuf, Rig) {
        let folder = folder(name);
        let project = person(&folder, "hero").unwrap();
        let rig = Rig::with(&folder.join("hero.ost"), project).unwrap();
        (folder, rig)
    }

    #[test]
    fn the_ready_person_stands_on_the_ground_and_walks_without_a_jump() {
        let (folder, mut rig) = hero("person");
        let (low, high) = rig.character.bounds().unwrap();
        assert!((-8.0..4.0).contains(&low.y) && (150.0..200.0).contains(&high.y), "{low} {high}");
        assert_eq!(rig.project.animation_names(), ["stand", "walk", "jump"]);
        let walk = rig.project.duration("walk").unwrap();
        for bone in rig.project.bone_names() {
            rig.character.show(Some("walk"), 0.0);
            let start = rig.stands(&bone);
            rig.character.show(Some("walk"), walk);
            assert!((rig.stands(&bone).rotation - start.rotation).abs() < 0.01, "{bone}");
        }
        // Both feet are near the ground in every moment, never far below it.
        for i in 0..24 {
            rig.character.show(Some("walk"), i as f32 / 24.0 * walk);
            let lowest = ["foot front", "foot back"].map(|f| rig.ends(f)[1].y).into_iter().fold(f32::MAX, f32::min);
            assert!((-3.0..9.0).contains(&lowest), "{i}: {lowest}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn it_is_saved_so_that_a_game_can_use_it() {
        let (folder, mut rig) = hero("save");
        rig.unsaved = true;
        rig.save().unwrap();
        let again = Rig::open(&rig.path).unwrap();
        assert_eq!(again.project, rig.project);
        let sk = boltberry_bones::Skeleton::load(&rig.path).unwrap();
        assert_eq!(sk.pages().len(), 10);
        assert!(sk.pages().iter().all(|p| Path::new(&p.file).is_file()));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_pulled_hand_goes_where_the_mouse_is() {
        let (folder, mut rig) = hero("pull");
        for to in [Vec2::new(30.0, 100.0), Vec2::new(-20.0, 95.0), Vec2::new(15.0, 140.0)] {
            let both = rig.pulled("hand front", to).unwrap();
            rig.change("", |p| both.iter().try_for_each(|(b, l)| p.pose(None, b, l))).unwrap();
            assert!(rig.ends("hand front")[1].distance(to) < 0.1, "{to} {}", rig.ends("hand front")[1]);
        }
        // Too far away: it is stretched in this direction.
        let both = rig.pulled("hand front", Vec2::new(500.0, 122.0)).unwrap();
        rig.change("", |p| both.iter().try_for_each(|(b, l)| p.pose(None, b, l))).unwrap();
        let [shoulder, _] = rig.ends("arm front");
        assert!((rig.ends("hand front")[1].distance(shoulder) - 52.0).abs() < 0.1);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn turning_and_moving_follow_the_mouse() {
        let (folder, mut rig) = hero("turn");
        let [a, b] = rig.ends("head");
        let was = rig.stands("head");
        let to = a + (b - a).perp();
        let new = rig.turned("head", was, b, to);
        rig.change("", |p| p.pose(None, "head", &new)).unwrap();
        assert!(rig.ends("head")[1].distance(to) < 0.01);
        let (was, from) = (rig.stands("head"), rig.ends("head")[0]);
        let new = rig.moved("head", was, from, from + Vec2::new(7.0, 3.0));
        rig.change("", |p| p.pose(None, "head", &new)).unwrap();
        assert!(rig.ends("head")[0].distance(from + Vec2::new(7.0, 3.0)) < 0.01);
        assert_eq!(rig.bone_at(rig.ends("head")[1], 3.0).as_deref(), Some("head"));
        assert_eq!(rig.bone_at(Vec2::new(900.0, 0.0), 3.0), None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_pose_starts_from_rest_and_the_end_can_be_like_the_start() {
        let mut p = empty();
        p.add_bone("arm", "root", &Local { rotation: 10.0, ..Default::default() }, 20.0).unwrap();
        p.add_animation("wave").unwrap();
        p.pose(Some(("wave", 0.5)), "arm", &Local { rotation: 50.0, ..Default::default() }).unwrap();
        let row = Row::Rotate("arm");
        assert_eq!(p.key_times("wave", row), [0.0, 0.5]);
        assert_eq!((p.key("wave", row, 0.0), p.key("wave", row, 0.5)), (Some(vec![0.0]), Some(vec![40.0])));
        assert!(p.key_times("wave", Row::Move("arm")).is_empty());
        p.close("wave").unwrap();
        assert_eq!(p.key("wave", row, 0.5), Some(vec![0.0]));
        p.each("wave", None, 0.5, |p, row| p.move_key("wave", row, 0.5, 1.0)).unwrap();
        assert_eq!(p.key_times("wave", row), [0.0, 1.0]);
    }

    #[test]
    fn undo_goes_back_in_whole_steps() {
        let mut rig = Rig::with(Path::new("x.ost"), empty()).unwrap();
        let start = rig.project.clone();
        for x in 0..5 {
            rig.change("drag", |p| p.set_bone("root", &Local { x: x as f32, ..Default::default() })).unwrap();
        }
        rig.end_group();
        rig.change("drag", |p| p.set_bone("root", &Local { x: 9.0, ..Default::default() })).unwrap();
        assert!(rig.change("", |p| p.remove_bone("nobody")).is_err());
        assert!(rig.go(true));
        assert_eq!(rig.project.bone("root").unwrap().x, 4.0);
        assert!(rig.go(true) && rig.project == start && !rig.go(true));
        assert!(rig.go(false) && rig.go(false) && !rig.go(false));
        assert_eq!(rig.project.bone("root").unwrap().x, 9.0);
    }
}
