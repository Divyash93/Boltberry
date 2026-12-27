//! The constant part of a character. It is read once and shared by all characters that use it.
//! All names are turned into numbers here, so playing never compares text.

use crate::order::BoneOrder;
use crate::pose::Pose;
use std::collections::HashMap;
use std::sync::Arc;

/// "There is none" for the u32 numbers used inside.
pub(crate) const NONE: u32 = u32::MAX;

/// What a bone takes over from its parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Inherit {
    #[default]
    Normal,
    OnlyTranslation,
    NoRotationOrReflection,
    NoScale,
    NoScaleOrReflection,
}

/// How a picture is put on top of what is behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Blend {
    #[default]
    Normal,
    Additive,
    Multiply,
    Screen,
}

/// Where a bone sits, seen from its parent. Angles are in degrees, y points up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Local {
    pub x: f32,
    pub y: f32,
    pub rotation: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub shear_x: f32,
    pub shear_y: f32,
}

impl Default for Local {
    fn default() -> Self {
        Local { x: 0.0, y: 0.0, rotation: 0.0, scale_x: 1.0, scale_y: 1.0, shear_x: 0.0, shear_y: 0.0 }
    }
}

#[derive(Clone, Debug)]
pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    pub length: f32,
    pub setup: Local,
    pub inherit: Inherit,
    pub(crate) only_with_skin: bool,
}

#[derive(Clone, Debug)]
pub struct Slot {
    pub name: String,
    pub bone: usize,
    pub color: [f32; 4],
    /// The second colour (it tints the dark parts), if the slot uses one.
    pub dark: Option<[f32; 3]>,
    pub blend: Blend,
    /// The picture shown at the start.
    pub attachment: Option<String>,
}

/// One entry per attachment name of a slot. A slot shows a key; the skin says which attachment that is.
#[derive(Clone, Debug)]
pub(crate) struct AttachKey {
    pub slot: u32,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Region,
    Mesh,
    Box,
    Path,
    Point,
    Clip,
}

/// The points of a mesh, box, path or clipping shape.
#[derive(Clone, Debug, Default)]
pub(crate) struct Geometry {
    pub uvs: Vec<[f32; 2]>,
    pub triangles: Vec<u32>,
    pub points: usize,
    /// Points on one bone (when `counts` is empty).
    pub flat: Vec<[f32; 2]>,
    /// Weighted points: how many bones hold each point, and all these holds in a row.
    pub counts: Vec<u32>,
    pub weights: Vec<Weight>,
}

/// One bone holds one point: how strongly, and the point seen from the bone, already multiplied with the weight.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(crate) struct Weight {
    pub x: f32,
    pub y: f32,
    pub weight: f32,
    pub bone: u32,
}

impl Geometry {
    pub fn weighted(&self) -> bool {
        !self.counts.is_empty()
    }
    /// How many x, y pairs a deform key has.
    pub fn deform_points(&self) -> usize {
        if self.weighted() { self.weights.len() } else { self.flat.len() }
    }
}

/// Frame by frame pictures: name1, name2, ...
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sequence {
    pub count: i32,
    pub start: i32,
    pub digits: usize,
    pub setup: i32,
}

#[derive(Clone, Debug)]
pub(crate) struct Attachment {
    pub key: u32,
    pub kind: Kind,
    /// Name of the picture, without ".png".
    pub picture: String,
    pub color: [f32; 4],
    /// Placement of regions and points on the bone.
    pub local: Local,
    pub size: [f32; 2],
    pub corners: [[f32; 2]; 4],
    /// NONE for regions, points and linked meshes without their parent.
    pub geometry: u32,
    /// Linked meshes: the key of the mesh they copy, when they also follow its deform keys.
    pub follows: u32,
    pub sequence: Option<Sequence>,
    /// First entry in Art::looks (one per frame).
    pub look: u32,
    /// Clipping: the last slot that is clipped.
    pub end_slot: u32,
    /// Paths.
    pub closed: bool,
    pub constant_speed: bool,
    pub lengths: Vec<f32>,
}

#[derive(Clone, Debug)]
pub(crate) struct Skin {
    pub name: String,
    /// Attachment for each key, already with the default skin filled in.
    pub table: Vec<u32>,
    pub order: Arc<BoneOrder>,
}

/// A picture file that the triangles use.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    /// File name as written in the atlas, or images folder + picture name + ".png" when there is no atlas.
    pub file: String,
    /// Size in pixels, 0 when it is not known.
    pub size: [u32; 2],
    /// False when the atlas asks for hard pixels ("Nearest").
    pub smooth: bool,
}

/// Which page an attachment uses and where on it. NONE = the atlas does not have the picture.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Look {
    pub page: u32,
    pub uvs: u32,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Art {
    pub pages: Vec<Page>,
    pub looks: Vec<Look>,
    pub uvs: Vec<[f32; 2]>,
}

/// An event that a character can fire, with the values it has when a key does not say otherwise.
#[derive(Clone, Debug)]
pub struct EventInfo {
    pub name: String,
    pub int: i32,
    pub float: f32,
    pub text: String,
    pub sound: String,
    pub volume: f32,
    pub balance: f32,
}

#[derive(Clone, Debug)]
pub(crate) struct Ik {
    pub bones: Vec<u32>,
    pub target: u32,
    pub uniform: bool,
    /// Place in Pose::values: mix, softness.
    pub at: usize,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Link {
    pub from: usize,
    pub to: usize,
    pub from_min: f32,
    pub from_max: f32,
    pub to_min: f32,
    pub to_max: f32,
}

/// Properties are numbered: rotation, x, y, scale x, scale y, shear y.
#[derive(Clone, Debug)]
pub(crate) struct Transform {
    pub bones: Vec<u32>,
    pub target: u32,
    pub offset: [f32; 6],
    pub relative: bool,
    pub local: bool,
    /// Spine 4.3: one property drives another.
    pub links: Option<Vec<Link>>,
    pub local_source: bool,
    pub local_target: bool,
    pub clamp: bool,
    /// Place in Pose::values: six mixes.
    pub at: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spacing {
    Length,
    Fixed,
    Percent,
    Proportional,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PathTurn {
    Tangent,
    Chain,
    ChainScale,
}

#[derive(Clone, Debug)]
pub(crate) struct PathRule {
    pub bones: Vec<u32>,
    pub slot: u32,
    pub percent: bool,
    pub spacing: Spacing,
    pub turn: PathTurn,
    pub offset_rotation: f32,
    /// Place in Pose::values: position, spacing, mix rotate, mix x, mix y.
    pub at: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Physics {
    pub bone: u32,
    pub x: f32,
    pub y: f32,
    pub rotate: f32,
    pub scale_x: f32,
    pub shear_x: f32,
    pub limit: f32,
    pub step: f32,
    /// Place in Pose::values: inertia, strength, damping, 1 / mass, wind, gravity, mix.
    pub at: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Slider {
    pub animation: u32,
    pub looped: bool,
    pub additive: bool,
    pub bone: u32,
    pub local: bool,
    /// rotation, x, y, scale x, scale y, shear x, shear y
    pub property: usize,
    pub range: [f32; 2],
    pub frames: [f32; 2],
    /// Bones that the animation moves.
    pub driven: Vec<u32>,
    /// Place in Pose::values: time, mix.
    pub at: usize,
}

/// A character as it was made in Osteon 2D (or in the editor). Share it with `Arc` between many `Character`s.
#[derive(Clone, Debug)]
pub struct Skeleton {
    pub(crate) version: String,
    pub(crate) fps: f32,
    pub(crate) reference_scale: f32,
    pub(crate) images: String,
    pub(crate) bones: Vec<Bone>,
    pub(crate) parents: Vec<u32>,
    pub(crate) slots: Vec<Slot>,
    pub(crate) keys: Vec<AttachKey>,
    pub(crate) attachments: Vec<Attachment>,
    pub(crate) geometry: Vec<Geometry>,
    pub(crate) skins: Vec<Skin>,
    pub(crate) events: Vec<EventInfo>,
    pub(crate) animations: Vec<crate::anim::Animation>,
    pub(crate) ik: Vec<Ik>,
    pub(crate) transforms: Vec<Transform>,
    pub(crate) paths: Vec<PathRule>,
    pub(crate) physics: Vec<Physics>,
    pub(crate) sliders: Vec<Slider>,
    /// Where each slot keeps its deform in Pose::deform, and how many points fit.
    pub(crate) deform_at: Vec<[u32; 2]>,
    pub(crate) setup: Pose,
    pub(crate) art: Art,
    pub(crate) has_shear: bool,
    pub(crate) warnings: Vec<String>,
    pub(crate) bone_names: HashMap<String, u32>,
    pub(crate) slot_names: HashMap<String, u32>,
}

impl Skeleton {
    pub fn bones(&self) -> &[Bone] {
        &self.bones
    }
    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }
    pub fn events(&self) -> &[EventInfo] {
        &self.events
    }
    pub fn animation_names(&self) -> impl ExactSizeIterator<Item = &str> {
        self.animations.iter().map(|a| a.name.as_str())
    }
    pub fn skin_names(&self) -> impl ExactSizeIterator<Item = &str> {
        self.skins.iter().map(|s| s.name.as_str())
    }
    pub fn bone(&self, name: &str) -> Option<usize> {
        self.bone_names.get(name).map(|&i| i as usize)
    }
    pub fn slot(&self, name: &str) -> Option<usize> {
        self.slot_names.get(name).map(|&i| i as usize)
    }
    pub fn animation(&self, name: &str) -> Option<usize> {
        self.animations.iter().position(|a| a.name == name)
    }
    pub fn skin(&self, name: &str) -> Option<usize> {
        self.skins.iter().position(|s| s.name == name)
    }
    /// Length of an animation in seconds: the time of its last key.
    pub fn duration(&self, animation: usize) -> f32 {
        self.animations.get(animation).map_or(0.0, |a| a.duration)
    }
    /// Frames per second that the timeline of the editor shows.
    pub fn fps(&self) -> f32 {
        self.fps
    }
    /// The picture files, in the order of the page numbers in `Batch`.
    pub fn pages(&self) -> &[Page] {
        &self.art.pages
    }
    /// The folder with the single pictures as the file names it (often "./images/"), seen from the skeleton file.
    pub fn images_folder(&self) -> &str {
        &self.images
    }
    /// Things in the file that were left out, in plain words.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// Where the seven colour values of a slot are in Pose::values.
    pub(crate) fn color_at(&self, slot: usize) -> usize {
        self.bones.len() * crate::pose::BONE_VALUES + slot * crate::pose::SLOT_VALUES
    }

    pub(crate) fn attachment(&self, skin: usize, key: u32) -> Option<(u32, &Attachment)> {
        let index = *self.skins[skin].table.get(key as usize)?;
        Some((index, self.attachments.get(index as usize)?))
    }
}
