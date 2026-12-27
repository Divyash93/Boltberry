//! Reads the Osteon / Spine 4.2 (and 4.3) JSON form into a `Skeleton`.

use crate::anim::*;
use crate::atlas::Atlas;
use crate::data::*;
use crate::order::{RuleInfo, SkinParts, Step, make_order};
use crate::pose::*;
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

type Object = Map<String, Value>;

/// Broken files can ask for a lot of memory with few letters. More than this many numbers is refused.
const MOST_NUMBERS: usize = 60_000_000;

// ---- small readers. Something missing gives the normal value, a wrong kind of thing too.

pub(crate) fn number(j: &Value, key: &str, normal: f32) -> f32 {
    j.get(key).and_then(Value::as_f64).map_or(normal, tame)
}
/// Numbers so big that calculating with them makes no sense are cut.
fn tame(v: f64) -> f32 {
    v.clamp(-1e12, 1e12) as f32
}
pub(crate) fn whole(j: &Value, key: &str, normal: i32) -> i32 {
    j.get(key).and_then(Value::as_f64).map_or(normal, |v| v as i32)
}
fn flag(j: &Value, key: &str, normal: bool) -> bool {
    j.get(key).and_then(Value::as_bool).unwrap_or(normal)
}
pub(crate) fn text<'a>(j: &'a Value, key: &str) -> &'a str {
    j.get(key).and_then(Value::as_str).unwrap_or("")
}
fn list<'a>(j: &'a Value, key: &str) -> Result<&'a [Value], String> {
    match j.get(key) {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(a)) => Ok(a),
        Some(_) => Err(format!("\"{key}\" should be a list, but it is something else")),
    }
}
fn entries<'a>(j: &'a Value, key: &str) -> Result<Vec<(&'a str, &'a Value)>, String> {
    match j.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(v) => object(v, key).map(|m| m.iter().map(|(k, v)| (k.as_str(), v)).collect()),
    }
}
fn object<'a>(j: &'a Value, what: &str) -> Result<&'a Object, String> {
    j.as_object().ok_or_else(|| format!("\"{what}\" should be a group with names, but it is something else"))
}
fn numbers(j: &Value, key: &str) -> Result<Vec<f32>, String> {
    list(j, key)?.iter().map(|v| v.as_f64().map(tame).ok_or_else(|| format!("\"{key}\" has something in it that is not a number"))).collect()
}
/// "ff8800ff" or "ff8800".
pub(crate) fn color(text: &str, normal: [f32; 4]) -> [f32; 4] {
    let part = |i: usize| text.get(i * 2..i * 2 + 2).and_then(|t| u8::from_str_radix(t, 16).ok()).map(|v| f32::from(v) / 255.0);
    match (part(0), part(1), part(2)) {
        (Some(r), Some(g), Some(b)) => [r, g, b, part(3).unwrap_or(1.0)],
        _ => normal,
    }
}
pub(crate) const WHITE: [f32; 4] = [1.0; 4];
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

pub(crate) const INHERIT_NAMES: [&str; 5] = ["normal", "onlyTranslation", "noRotationOrReflection", "noScale", "noScaleOrReflection"];

fn inherit(name: &str) -> Inherit {
    INHERIT_NAMES.iter().position(|n| *n == name).map_or(Inherit::Normal, |i| inherit_from(i as u32))
}

pub(crate) fn local(j: &Value) -> Local {
    Local {
        x: number(j, "x", 0.0),
        y: number(j, "y", 0.0),
        rotation: number(j, "rotation", 0.0),
        scale_x: number(j, "scaleX", 1.0),
        scale_y: number(j, "scaleY", 1.0),
        shear_x: number(j, "shearX", 0.0),
        shear_y: number(j, "shearY", 0.0),
    }
}

pub(crate) fn parse(text: &str) -> Result<Value, String> {
    let text = text.trim_start_matches('\u{feff}');
    if text.trim().is_empty() {
        return Err("The file is empty".into());
    }
    if !text.trim_start().starts_with('{') {
        return Err("This is not a skeleton in JSON form. In Osteon 2D use File > Export > JSON".into());
    }
    serde_json::from_str(text).map_err(|e| format!("The file is damaged or cut off (line {}, letter {}): {e}", e.line(), e.column()))
}

impl Skeleton {
    /// Reads a skeleton file: an exported ".json" or an Osteon project (".ost", ".osteon"). When there is an atlas with
    /// the same name next to it, the pictures come from the atlas, otherwise they are single files in the images folder.
    /// The file names in `pages()` are complete paths then.
    pub fn load(path: impl AsRef<Path>) -> Result<Skeleton, String> {
        let path = path.as_ref();
        Skeleton::load_with(path, |p| if p == path || p.is_file() { std::fs::read(p).map(Some).map_err(|e| e.to_string()) } else { Ok(None) })
    }

    /// Like `load`, for files that are not on the disk but, for example, inside of a finished game. `read` gives None
    /// for a file that does not exist.
    pub fn load_with(path: impl AsRef<Path>, read: impl Fn(&Path) -> Result<Option<Vec<u8>>, String>) -> Result<Skeleton, String> {
        let path = path.as_ref();
        let get = |path: &Path| match read(path) {
            Ok(Some(bytes)) => Ok(Some(text_of(path, bytes)?)),
            Ok(None) => Ok(None),
            Err(e) => Err(format!("Cannot read {}: {e}", path.display())),
        };
        let text = get(path)?.ok_or_else(|| format!("Cannot read {}: there is no such file", path.display()))?;
        let atlas_path = path.with_extension("atlas");
        let atlas = if let Some(text) = get(&atlas_path)? {
            Some(Ok(text).and_then(|t| Atlas::parse(&t)).map_err(|e| format!("{}: {e}", atlas_path.display()))?)
        } else {
            None
        };
        let mut sk = Skeleton::from_json(&text, atlas.as_ref()).map_err(|e| format!("{}: {e}", path.display()))?;
        if let Some(folder) = path.parent() {
            for page in &mut sk.art.pages {
                page.file = folder.join(&page.file).to_string_lossy().into_owned();
            }
        }
        Ok(sk)
    }

    /// Reads a skeleton from text. Without an atlas every picture is a page of its own.
    pub fn from_json(text: &str, atlas: Option<&Atlas>) -> Result<Skeleton, String> {
        Skeleton::from_value(&parse(text)?, atlas)
    }

    pub(crate) fn from_value(root: &Value, atlas: Option<&Atlas>) -> Result<Skeleton, String> {
        object(root, "file")?;
        let mut r = Reader { sk: empty(), rules: Vec::new(), global: Vec::new(), slider_names: Vec::new(), keys: HashMap::new(), spent: 0 };
        r.head(root)?;
        r.bones(root)?;
        r.slots(root)?;
        r.rules(root)?;
        let skins = r.skins(root)?;
        r.events(root)?;
        for (name, j) in entries(root, "animations")? {
            r.animation(name, j).map_err(|e| format!("Animation \"{name}\": {e}"))?;
        }
        r.finish(skins, atlas)
    }
}

pub(crate) fn read_text(path: &Path) -> Result<String, String> {
    text_of(path, std::fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?)
}

fn text_of(path: &Path, bytes: Vec<u8>) -> Result<String, String> {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("skel")) {
        return Err(format!("{} is a binary skeleton. Only the JSON form can be read. In Osteon 2D use File > Export > JSON", path.display()));
    }
    String::from_utf8(bytes).map_err(|_| format!("{} is not a text file, so it cannot be a skeleton in JSON form", path.display()))
}

fn empty() -> Skeleton {
    Skeleton {
        version: String::new(),
        fps: 30.0,
        reference_scale: 100.0,
        images: String::new(),
        bones: vec![],
        parents: vec![],
        slots: vec![],
        keys: vec![],
        attachments: vec![],
        geometry: vec![],
        skins: vec![],
        events: vec![],
        animations: vec![],
        ik: vec![],
        transforms: vec![],
        paths: vec![],
        physics: vec![],
        sliders: vec![],
        deform_at: vec![],
        setup: Pose::default(),
        art: Art::default(),
        has_shear: false,
        warnings: vec![],
        bone_names: HashMap::new(),
        slot_names: HashMap::new(),
    }
}

/// A skin while it is read.
struct RawSkin {
    name: String,
    bones: Vec<u32>,
    rules: Vec<String>,
    /// Key and attachment.
    attachments: Vec<(u32, u32)>,
}

/// A linked mesh that still looks for the mesh it copies.
struct Linked {
    attachment: u32,
    slot: u32,
    skin: String,
    parent: String,
}

struct Reader {
    sk: Skeleton,
    rules: Vec<RuleInfo>,
    /// For each physics constraint: which of its seven values follow the common row.
    global: Vec<[bool; 7]>,
    slider_names: Vec<String>,
    keys: HashMap<(u32, String), u32>,
    spent: usize,
}

impl Reader {
    fn warn(&mut self, text: String) {
        if self.sk.warnings.len() < 100 {
            self.sk.warnings.push(text);
        }
    }

    fn spend(&mut self, numbers: usize) -> Result<(), String> {
        self.spent = self.spent.saturating_add(numbers);
        if self.spent > MOST_NUMBERS { Err("The file asks for far too much memory, it must be damaged".into()) } else { Ok(()) }
    }

    fn bone(&self, name: &str) -> Option<u32> {
        self.sk.bone_names.get(name).copied()
    }

    fn key(&mut self, slot: u32, name: &str) -> u32 {
        if let Some(&k) = self.keys.get(&(slot, name.to_string())) {
            return k;
        }
        let k = self.sk.keys.len() as u32;
        self.sk.keys.push(AttachKey { slot, name: name.to_string() });
        self.keys.insert((slot, name.to_string()), k);
        k
    }

    fn head(&mut self, root: &Value) -> Result<(), String> {
        let head = root.get("skeleton").unwrap_or(&Value::Null);
        let version = text(head, "spine");
        let mut parts = version.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
        let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
        if (1..4).contains(&major) {
            return Err(format!("This file is from the old version {version}. Open it in Osteon 2D and export it again"));
        }
        if (major, minor) > (4, 3) {
            self.warn(format!("This file is from version {version}, newer than the known ones (up to 4.3)"));
        }
        self.sk.version = version.to_string();
        let fps = number(head, "fps", 30.0);
        self.sk.fps = if fps > 0.0 { fps } else { 30.0 };
        self.sk.reference_scale = number(head, "referenceScale", 100.0);
        self.sk.images = text(head, "images").to_string();
        if self.sk.images.is_empty() {
            self.sk.images = root.get("osteon").map_or("", |o| text(o, "imagesDir")).to_string();
        }
        Ok(())
    }

    fn bones(&mut self, root: &Value) -> Result<(), String> {
        for j in list(root, "bones")? {
            let name = text(j, "name").to_string();
            let parent = text(j, "parent");
            let at = self.sk.bones.len();
            let parent = match (parent, at) {
                ("", 0) => None,
                ("", _) => return Err(format!("Bone \"{name}\" has no parent. Only the first bone may have none")),
                (p, _) => Some(self.bone(p).ok_or_else(|| format!("Bone \"{name}\" hangs on \"{p}\", which is not in the file before it"))? as usize),
            };
            let kind = if j.get("inherit").is_some() { "inherit" } else { "transform" };
            self.sk.bones.push(Bone {
                parent,
                length: number(j, "length", 0.0),
                setup: local(j),
                inherit: inherit(text(j, kind)),
                only_with_skin: flag(j, "skin", false),
                name: name.clone(),
            });
            self.sk.bone_names.entry(name).or_insert(at as u32);
        }
        if self.sk.bones.is_empty() {
            self.sk.bones.push(Bone { name: "root".into(), parent: None, length: 0.0, setup: Local::default(), inherit: Inherit::Normal, only_with_skin: false });
            self.sk.bone_names.insert("root".into(), 0);
        }
        let n = self.sk.bones.len();
        self.sk.parents = self.sk.bones.iter().map(|b| b.parent.map_or(NONE, |p| p as u32)).collect();
        self.sk.setup.values.resize(n * BONE_VALUES, 0.0);
        for (i, b) in self.sk.bones.iter().enumerate() {
            self.sk.setup.put(n, i, &b.setup);
            self.sk.has_shear |= b.setup.shear_x != 0.0 || b.setup.shear_y != 0.0;
        }
        self.sk.setup.inherit = self.sk.bones.iter().map(|b| b.inherit).collect();
        Ok(())
    }

    fn slots(&mut self, root: &Value) -> Result<(), String> {
        for j in list(root, "slots")? {
            let name = text(j, "name").to_string();
            let on = text(j, "bone");
            let bone = self.bone(on).ok_or_else(|| format!("Slot \"{name}\" is on the bone \"{on}\", which is not in the file"))? as usize;
            let slot = self.sk.slots.len() as u32;
            let light = color(text(j, "color"), WHITE);
            let dark = j.get("dark").map(|_| color(text(j, "dark"), BLACK));
            let blend = match text(j, "blend") {
                "additive" => Blend::Additive,
                "multiply" => Blend::Multiply,
                "screen" => Blend::Screen,
                _ => Blend::Normal,
            };
            let attachment = Some(text(j, "attachment")).filter(|a| !a.is_empty());
            let shown = attachment.map_or(NONE, |a| self.key(slot, a));
            let setup = &mut self.sk.setup;
            setup.shown.push(shown);
            setup.values.extend(light);
            setup.values.extend(&dark.unwrap_or(BLACK)[..3]);
            setup.order.push(slot);
            self.sk.slot_names.entry(name.clone()).or_insert(slot);
            self.sk.slots.push(Slot { name, bone, color: light, dark: dark.map(|d| [d[0], d[1], d[2]]), blend, attachment: attachment.map(String::from) });
        }
        let n = self.sk.slots.len();
        self.sk.setup.frame = vec![-1; n];
        self.sk.setup.deform_for = vec![NONE; n];
        self.sk.setup.deform_len = vec![0; n];
        Ok(())
    }

    // ---- constraints

    fn rules(&mut self, root: &Value) -> Result<(), String> {
        for kind in ["ik", "transform", "path", "physics", "slider"] {
            for j in list(root, kind)? {
                self.rule(kind, j, whole(j, "order", 0), "target")?;
            }
        }
        // Spine 4.3: one list for all, in the order in which they work.
        for (i, j) in list(root, "constraints")?.iter().enumerate() {
            self.rule(text(j, "type"), j, i as i32, "source")?;
        }
        let kind = |s: Step| match s {
            Step::Bone(_) | Step::Ik(_) => 0,
            Step::Transform(_) => 1,
            Step::Path(_) => 2,
            Step::Physics(_) => 3,
            Step::Slider(_) => 4,
        };
        self.rules.sort_by_key(|r| (r.order, kind(r.step)));
        Ok(())
    }

    fn values(&mut self, v: &[f32]) -> usize {
        let at = self.sk.setup.values.len();
        self.sk.setup.values.extend_from_slice(v);
        at
    }

    fn rule(&mut self, kind: &str, j: &Value, order: i32, target_key: &str) -> Result<(), String> {
        let name = text(j, "name").to_string();
        let mut bones = Vec::new();
        for b in list(j, "bones")? {
            let b = b.as_str().ok_or_else(|| format!("The bones of the constraint \"{name}\" should be names"))?;
            bones.extend(self.bone(b));
        }
        let target_name = if j.get(target_key).is_some() { text(j, target_key) } else { text(j, "target") };
        let target = self.bone(target_name);
        let n = |key: &str, normal: f32| number(j, key, normal);
        let on = |key: &str| flag(j, key, false);
        let ignored = format!("The {kind} constraint \"{name}\" was left out: its bones or its target are missing");
        let step = match kind {
            "ik" => {
                let Some(target) = target.filter(|_| !bones.is_empty()) else {
                    self.warn(ignored);
                    return Ok(());
                };
                if bones.len() > 2 {
                    return Err(format!("The IK constraint \"{name}\" has {} bones, but only one or two are possible", bones.len()));
                }
                if bones.contains(&target) {
                    return Err(format!("The IK constraint \"{name}\" has its own target as a bone"));
                }
                let at = self.values(&[n("mix", 1.0), n("softness", 0.0)]);
                self.sk.setup.ik.push(IkFlags { bend: flag(j, "bendPositive", true), compress: on("compress"), stretch: on("stretch") });
                self.sk.ik.push(Ik { bones, target, uniform: on("uniform"), at });
                Step::Ik(self.sk.ik.len() as u32 - 1)
            }
            "transform" => {
                let Some(target) = target.filter(|_| !bones.is_empty()) else {
                    self.warn(ignored);
                    return Ok(());
                };
                let (x, sx) = (n("mixX", 1.0), n("mixScaleX", 1.0));
                let at = self.values(&[n("mixRotate", 1.0), x, n("mixY", x), sx, n("mixScaleY", sx), n("mixShearY", 1.0)]);
                let links = j.get("properties").and_then(Value::as_object).map(links);
                let both = links.is_some() && on("local") && j.get("localSource").is_none() && j.get("localTarget").is_none();
                self.sk.transforms.push(Transform {
                    bones,
                    target,
                    offset: [n("rotation", 0.0), n("x", 0.0), n("y", 0.0), n("scaleX", 0.0), n("scaleY", 0.0), n("shearY", 0.0)],
                    relative: on("relative") || on("additive"),
                    local: on("local"),
                    links,
                    local_source: both || on("localSource"),
                    local_target: both || on("localTarget"),
                    clamp: on("clamp"),
                    at,
                });
                Step::Transform(self.sk.transforms.len() as u32 - 1)
            }
            "path" => {
                let slot = self.sk.slot_names.get(target_name).copied();
                let Some(slot) = slot.filter(|_| !bones.is_empty()) else {
                    self.warn(ignored);
                    return Ok(());
                };
                let x = n("mixX", 1.0);
                let at = self.values(&[n("position", 0.0), n("spacing", 0.0), n("mixRotate", 1.0), x, n("mixY", x)]);
                self.sk.paths.push(PathRule {
                    bones,
                    slot,
                    percent: text(j, "positionMode") != "fixed",
                    spacing: match text(j, "spacingMode") {
                        "fixed" => Spacing::Fixed,
                        "percent" => Spacing::Percent,
                        "proportional" => Spacing::Proportional,
                        _ => Spacing::Length,
                    },
                    turn: match text(j, "rotateMode") {
                        "chain" => PathTurn::Chain,
                        "chainScale" => PathTurn::ChainScale,
                        _ => PathTurn::Tangent,
                    },
                    offset_rotation: n("rotation", 0.0),
                    at,
                });
                Step::Path(self.sk.paths.len() as u32 - 1)
            }
            "physics" => {
                let Some(bone) = self.bone(text(j, "bone")) else {
                    self.warn(ignored);
                    return Ok(());
                };
                let mass = 1.0 / n("mass", 1.0).max(1e-3);
                let at = self.values(&[n("inertia", 1.0), n("strength", 100.0), n("damping", 1.0), mass, n("wind", 0.0), n("gravity", 0.0), n("mix", 1.0)]);
                self.sk.physics.push(Physics {
                    bone,
                    x: n("x", 0.0),
                    y: n("y", 0.0),
                    rotate: n("rotate", 0.0),
                    scale_x: n("scaleX", 0.0),
                    shear_x: n("shearX", 0.0),
                    limit: n("limit", 5000.0),
                    step: 1.0 / n("fps", 60.0).clamp(1.0, 1000.0),
                    at,
                });
                self.global.push(PHYSICS_ROWS.map(|(row, _)| on(&format!("{row}Global"))));
                Step::Physics(self.sk.physics.len() as u32 - 1)
            }
            "slider" => {
                let at = self.values(&[n("time", 0.0), n("mix", 1.0)]);
                let names = ["rotate", "x", "y", "scaleX", "scaleY", "shearX", "shearY"];
                self.sk.sliders.push(Slider {
                    animation: NONE,
                    looped: on("loop"),
                    additive: on("additive"),
                    bone: self.bone(text(j, "bone")).unwrap_or(NONE),
                    local: on("local"),
                    property: names.iter().position(|p| *p == text(j, "property")).unwrap_or(1),
                    range: [n("rangeFrom", 0.0), n("rangeTo", 100.0)],
                    frames: [n("frameFrom", 0.0), n("frameTo", 30.0)],
                    driven: Vec::new(),
                    at,
                });
                self.slider_names.push(text(j, "animation").to_string());
                Step::Slider(self.sk.sliders.len() as u32 - 1)
            }
            other => {
                self.warn(format!("Constraints of the kind \"{other}\" are not known, \"{name}\" was left out"));
                return Ok(());
            }
        };
        self.rules.push(RuleInfo { name, order, only_with_skin: on("skin"), step });
        Ok(())
    }

    fn rule_step(&self, name: &str, kind: fn(u32) -> Step) -> Option<u32> {
        self.rules.iter().find_map(|r| match r.step {
            Step::Ik(i) | Step::Transform(i) | Step::Path(i) | Step::Physics(i) | Step::Slider(i) if r.name == name && kind(i) == r.step => Some(i),
            _ => None,
        })
    }

    // ---- skins and attachments

    fn skins(&mut self, root: &Value) -> Result<Vec<RawSkin>, String> {
        let mut skins = Vec::new();
        let mut linked = Vec::new();
        match root.get("skins") {
            None | Some(Value::Null) => {}
            Some(Value::Array(all)) => {
                for j in all {
                    let mut skin = RawSkin { name: text(j, "name").to_string(), bones: vec![], rules: vec![], attachments: vec![] };
                    for b in list(j, "bones")? {
                        skin.bones.extend(b.as_str().and_then(|b| self.bone(b)));
                    }
                    for kind in ["ik", "transform", "path", "physics", "slider", "constraints"] {
                        skin.rules.extend(list(j, kind)?.iter().filter_map(|n| n.as_str().map(String::from)));
                    }
                    self.attachments(entries(j, "attachments")?, &mut skin, &mut linked)?;
                    skins.push(skin);
                }
            }
            Some(old) => {
                for (name, j) in object(old, "skins")? {
                    let mut skin = RawSkin { name: name.clone(), bones: vec![], rules: vec![], attachments: vec![] };
                    let all = object(j, name)?.iter().map(|(k, v)| (k.as_str(), v)).collect();
                    self.attachments(all, &mut skin, &mut linked)?;
                    skins.push(skin);
                }
            }
        }
        // The default skin is always there and always the first.
        match skins.iter().position(|s| s.name == "default") {
            Some(at) => skins[..=at].rotate_right(1),
            None => skins.insert(0, RawSkin { name: "default".into(), bones: vec![], rules: vec![], attachments: vec![] }),
        }
        let find = |skin: usize, key: u32| skins[skin].attachments.iter().rev().find(|a| a.0 == key).map(|a| a.1);
        for l in linked {
            let skin = skins.iter().position(|s| s.name == l.skin && !l.skin.is_empty()).unwrap_or(0);
            let key = self.key(l.slot, &l.parent);
            let parent = find(skin, key).or_else(|| find(0, key)).map(|p| self.sk.attachments[p as usize].clone());
            let a = &mut self.sk.attachments[l.attachment as usize];
            match parent {
                Some(p) if p.geometry != NONE && p.kind == Kind::Mesh => a.geometry = p.geometry,
                _ => {
                    a.follows = NONE;
                    self.warn(format!("A linked mesh in the slot \"{}\" does not find its mesh \"{}\"", self.sk.slots[l.slot as usize].name, l.parent));
                }
            }
        }
        // Each slot gets a place for the largest deform that it can have.
        let mut most = vec![0usize; self.sk.slots.len()];
        for a in &self.sk.attachments {
            if let Some(g) = self.sk.geometry.get(a.geometry as usize) {
                let slot = self.sk.keys[a.key as usize].slot as usize;
                most[slot] = most[slot].max(g.deform_points());
            }
        }
        let mut at = 0u32;
        for m in most {
            self.sk.deform_at.push([at, m as u32]);
            at += m as u32;
        }
        self.sk.setup.deform = vec![[0.0; 2]; at as usize];
        Ok(skins)
    }

    fn attachments(&mut self, slots: Vec<(&str, &Value)>, skin: &mut RawSkin, linked: &mut Vec<Linked>) -> Result<(), String> {
        for (slot_name, all) in slots {
            let Some(&slot) = self.sk.slot_names.get(slot_name) else {
                self.warn(format!("The skin \"{}\" has pictures for the slot \"{slot_name}\", which does not exist", skin.name));
                continue;
            };
            for (name, j) in object(all, slot_name)? {
                let key = self.key(slot, name);
                let at = self.sk.attachments.len() as u32;
                if self.attachment(j, name, slot, key, linked).map_err(|e| format!("Attachment \"{name}\": {e}"))? {
                    skin.attachments.push((key, at));
                }
            }
        }
        Ok(())
    }

    fn attachment(&mut self, j: &Value, name: &str, slot: u32, key: u32, linked: &mut Vec<Linked>) -> Result<bool, String> {
        let kind = match text(j, "type") {
            "" | "region" => Kind::Region,
            "mesh" | "linkedmesh" => Kind::Mesh,
            "boundingbox" => Kind::Box,
            "path" => Kind::Path,
            "point" => Kind::Point,
            "clipping" => Kind::Clip,
            other => {
                self.warn(format!("Attachments of the kind \"{other}\" are not known, \"{name}\" was left out"));
                return Ok(false);
            }
        };
        let path = text(j, "path");
        let mut a = Attachment {
            key,
            kind,
            picture: if path.is_empty() { name } else { path }.to_string(),
            color: color(text(j, "color"), WHITE),
            local: local(j),
            size: [number(j, "width", 32.0), number(j, "height", 32.0)],
            corners: [[0.0; 2]; 4],
            geometry: NONE,
            follows: NONE,
            sequence: None,
            look: NONE,
            end_slot: NONE,
            closed: flag(j, "closed", false),
            constant_speed: flag(j, "constantSpeed", true),
            lengths: Vec::new(),
        };
        if let Some(s) = j.get("sequence").filter(|s| whole(s, "count", 0) > 0) {
            let count = whole(s, "count", 0);
            if count > 10_000 {
                return Err(format!("{count} pictures in a sequence are too many"));
            }
            let digits = whole(s, "digits", 0).clamp(0, 16) as usize;
            a.sequence = Some(Sequence { count, start: whole(s, "start", 1).clamp(-1_000_000, 1_000_000), digits, setup: whole(s, "setup", 0) });
        }
        let vertex_count = whole(j, "vertexCount", 0);
        match text(j, "type") {
            "linkedmesh" => {
                let parent = text(j, "parent").to_string();
                if flag(j, "timelines", flag(j, "deform", true)) {
                    a.follows = self.key(slot, &parent);
                }
                linked.push(Linked { attachment: self.sk.attachments.len() as u32, slot, skin: text(j, "skin").to_string(), parent });
            }
            "mesh" => {
                let uvs = numbers(j, "uvs")?;
                let mut g = self.points(j, name, (uvs.len() / 2) as i32)?;
                if uvs.len() % 2 != 0 || g.points != uvs.len() / 2 {
                    return Err("the number of texture coordinates does not fit to the number of points".into());
                }
                g.uvs = uvs.as_chunks::<2>().0.iter().map(|c| [c[0], c[1]]).collect();
                let triangles = numbers(j, "triangles")?;
                if triangles.len() % 3 == 0 && triangles.iter().all(|&t| t >= 0.0 && (t as usize) < g.points) {
                    g.triangles = triangles.iter().map(|&t| t as u32).collect();
                } else {
                    self.warn(format!("The mesh \"{name}\" has triangles with points that do not exist, it stays invisible"));
                }
                a.geometry = self.add_geometry(g);
            }
            "boundingbox" | "path" | "clipping" => {
                let g = self.points(j, name, vertex_count)?;
                if kind == Kind::Clip {
                    a.end_slot = self.sk.slot_names.get(text(j, "end")).copied().unwrap_or(NONE);
                    if g.points > 1000 {
                        return Err("a clipping shape with more than 1000 points is too slow".into());
                    }
                }
                a.lengths = numbers(j, "lengths")?;
                a.geometry = self.add_geometry(g);
            }
            _ => {}
        }
        if kind == Kind::Region {
            let l = &a.local;
            let (w, h) = (a.size[0] / 2.0 * l.scale_x, a.size[1] / 2.0 * l.scale_y);
            let (sn, cs) = (f64::from(l.rotation).to_radians().sin() as f32, f64::from(l.rotation).to_radians().cos() as f32);
            a.corners = [[-w, -h], [-w, h], [w, h], [w, -h]].map(|[x, y]| [x * cs - y * sn + l.x, x * sn + y * cs + l.y]);
        }
        self.sk.attachments.push(a);
        Ok(true)
    }

    fn add_geometry(&mut self, g: Geometry) -> u32 {
        self.sk.geometry.push(g);
        self.sk.geometry.len() as u32 - 1
    }

    /// The points of a shape: x, y pairs, or for each point the bones that hold it.
    fn points(&mut self, j: &Value, name: &str, count: i32) -> Result<Geometry, String> {
        let v = numbers(j, "vertices")?;
        let count = count.max(0) as usize;
        let mut g = Geometry { points: count, ..Geometry::default() };
        if v.len() == count * 2 {
            g.flat = v.as_chunks::<2>().0.iter().map(|c| [c[0], c[1]]).collect();
            return Ok(g);
        }
        let mut rest = v.as_slice();
        let broken = |what: &str| Err(format!("the points of \"{name}\" are damaged ({what})"));
        while let Some((&holds, after)) = rest.split_first() {
            let holds = holds.max(0.0) as usize;
            let Some((mine, after)) = holds.checked_mul(4).and_then(|n| after.split_at_checked(n)) else { return broken("they end too early") };
            rest = after;
            g.counts.push(holds as u32);
            for w in mine.as_chunks::<4>().0 {
                if w[0] < 0.0 || w[0] as usize >= self.sk.bones.len() {
                    return broken("a point hangs on a bone that does not exist");
                }
                g.weights.push(Weight { bone: w[0] as u32, x: w[1] * w[3], y: w[2] * w[3], weight: w[3] });
            }
        }
        if g.counts.len() != count {
            return broken("their number is wrong");
        }
        Ok(g)
    }

    fn events(&mut self, root: &Value) -> Result<(), String> {
        for (name, j) in entries(root, "events")? {
            self.sk.events.push(EventInfo {
                name: name.to_string(),
                int: whole(j, "int", 0),
                float: number(j, "float", 0.0),
                text: text(j, "string").to_string(),
                sound: text(j, "audio").to_string(),
                volume: number(j, "volume", 1.0),
                balance: number(j, "balance", 0.0),
            });
        }
        Ok(())
    }

    // ---- animations

    fn animation(&mut self, name: &str, j: &Value) -> Result<(), String> {
        object(j, name)?;
        let mut a = Builder { a: Animation { name: name.to_string(), ..Animation::default() }, times: HashMap::new() };
        let bones = self.sk.bones.len();
        for (bone_name, rows) in entries(j, "bones")? {
            let Some(bone) = self.bone(bone_name) else {
                self.warn(format!("Animation \"{name}\": there is no bone \"{bone_name}\""));
                continue;
            };
            for (row, keys) in object(rows, bone_name)? {
                let keys = sorted(keys, row)?;
                if row == "inherit" {
                    let numbers = keys.iter().map(|k| inherit(text(k, "inherit")) as u32).collect::<Vec<_>>();
                    a.numbers(What::Inherit, bone, &keys, &numbers);
                    continue;
                }
                let Some((_, first, fields, normal)) = BONE_ROWS.iter().find(|r| r.0 == row) else {
                    self.warn(format!("Animation \"{name}\": bone keys of the kind \"{row}\" are not known"));
                    continue;
                };
                let op = if *normal == 1.0 { Op::Scale } else { Op::Offset };
                self.sk.has_shear |= *first >= SHEAR_X;
                let fields: Vec<_> = fields.iter().map(|f| (*f, *normal)).collect();
                let values = read_values(&keys, &fields);
                let to = (first * bones) as u32 + bone;
                a.values(What::Values { to, step: bones as u32, count: fields.len() as u32, op }, bone, &keys, values, fields.len())?;
            }
        }
        for (slot_name, rows) in entries(j, "slots")? {
            let Some(&slot) = self.sk.slot_names.get(slot_name) else {
                self.warn(format!("Animation \"{name}\": there is no slot \"{slot_name}\""));
                continue;
            };
            for (row, keys) in object(rows, slot_name)? {
                let keys = sorted(keys, row)?;
                self.slot_row(&mut a, slot, row, &keys)?;
            }
        }
        self.rule_rows(&mut a, j)?;
        for (part, nested) in [("deform", false), ("attachments", true)] {
            for (skin, slots) in entries(j, part)? {
                for (slot_name, all) in object(slots, skin)? {
                    let Some(&slot) = self.sk.slot_names.get(slot_name) else { continue };
                    for (attachment, rows) in object(all, slot_name)? {
                        let rows = if nested { rows.get("deform") } else { Some(rows) };
                        if let Some(rows) = rows {
                            let keys = sorted(rows, attachment)?;
                            self.deform_row(&mut a, slot, attachment, &keys)?;
                        }
                    }
                }
            }
        }
        if let Some(rows) = j.get("drawOrder").or_else(|| j.get("draworder")) {
            self.draw_order(&mut a, &sorted(rows, "drawOrder")?)?;
        }
        if let Some(rows) = j.get("events") {
            for k in sorted(rows, "events")? {
                let event_name = text(k, "name");
                let event = self.sk.events.iter().position(|e| e.name == event_name).unwrap_or_else(|| {
                    self.sk.events.push(EventInfo { name: event_name.to_string(), int: 0, float: 0.0, text: String::new(), sound: String::new(), volume: 1.0, balance: 0.0 });
                    self.sk.events.len() - 1
                });
                let info = &self.sk.events[event];
                let time = number(k, "time", 0.0);
                a.a.duration = a.a.duration.max(time);
                a.a.events.push(EventKey {
                    time,
                    event: event as u32,
                    int: whole(k, "int", info.int),
                    float: number(k, "float", info.float),
                    text: k.get("string").and_then(Value::as_str).unwrap_or(&info.text).to_string(),
                    volume: number(k, "volume", 1.0),
                    balance: number(k, "balance", 0.0),
                });
            }
        }
        self.spend(a.a.values.len() + a.a.deforms.len())?;
        self.sk.animations.push(a.a);
        Ok(())
    }

    fn slot_row(&mut self, a: &mut Builder, slot: u32, row: &str, keys: &[&Value]) -> Result<(), String> {
        let bone = self.sk.slots[slot as usize].bone as u32;
        let base = self.sk.color_at(slot as usize);
        let op = Op::Color(base);
        let values = |to: usize, count: u32| What::Values { to: (base + to) as u32, step: 1, count, op };
        // Two colours in one row become two tracks: the bright and the dark one.
        let colors = |key: &str, count: usize, normal: [f32; 4]| -> Vec<f32> {
            keys.iter().flat_map(|k| color(text(k, key), normal).into_iter().take(count)).collect()
        };
        match row {
            "attachment" => {
                let numbers: Vec<u32> = keys.iter().map(|k| Some(text(k, "name")).filter(|n| !n.is_empty()).map_or(NONE, |n| self.key(slot, n))).collect();
                a.numbers(What::Picture { slot }, bone, keys, &numbers);
            }
            "rgba" | "color" => a.values(values(0, 4), bone, keys, colors("color", 4, WHITE), 4)?,
            "rgb" => a.values(values(0, 3), bone, keys, colors("color", 3, WHITE), 3)?,
            "alpha" => a.values(values(3, 1), bone, keys, read_values(keys, &[("value", 1.0)]), 1)?,
            "rgba2" | "rgb2" => {
                let light = if row == "rgba2" { 4 } else { 3 };
                a.values_from(values(0, light as u32), bone, keys, colors("light", light, WHITE), light, 0)?;
                a.values_from(values(4, 3), bone, keys, colors("dark", 3, BLACK), 3, light)?;
            }
            "sequence" => {
                let frames = keys.iter().map(|k| Frames {
                    index: whole(k, "index", 0),
                    delay: number(k, "delay", 0.0),
                    play: match text(k, "mode") {
                        "once" => Play::Once,
                        "loop" => Play::Loop,
                        "pingpong" => Play::PingPong,
                        "onceReverse" => Play::OnceReverse,
                        "loopReverse" => Play::LoopReverse,
                        "pingpongReverse" => Play::PingPongReverse,
                        _ => Play::Hold,
                    },
                });
                let data = a.a.frames.len();
                a.a.frames.extend(frames);
                a.track(What::Sequence { slot }, bone, keys, data, 1, 0);
            }
            other => self.warn(format!("Animation \"{}\": slot keys of the kind \"{other}\" are not known", a.a.name)),
        }
        Ok(())
    }

    fn rule_rows(&mut self, a: &mut Builder, j: &Value) -> Result<(), String> {
        let rows = |to: usize, count: u32| What::Values { to: to as u32, step: 1, count, op: Op::Value };
        for (name, keys) in entries(j, "ik")? {
            let Some(rule) = self.rule_step(name, Step::Ik) else { continue };
            let keys = sorted(keys, name)?;
            let at = self.sk.ik[rule as usize].at;
            a.values(rows(at, 2), NONE, &keys, read_values(&keys, &[("mix", 1.0), ("softness", 0.0)]), 2)?;
            let bits = |k: &Value| u32::from(flag(k, "bendPositive", true)) | u32::from(flag(k, "compress", false)) << 1 | u32::from(flag(k, "stretch", false)) << 2;
            a.numbers(What::IkFlags { rule }, NONE, &keys, &keys.iter().map(|k| bits(k)).collect::<Vec<_>>());
        }
        for (name, keys) in entries(j, "transform")? {
            let Some(rule) = self.rule_step(name, Step::Transform) else { continue };
            let keys = sorted(keys, name)?;
            let values = keys.iter().flat_map(|k| {
                let (x, sx) = (number(k, "mixX", 1.0), number(k, "mixScaleX", 1.0));
                [number(k, "mixRotate", 1.0), x, number(k, "mixY", x), sx, number(k, "mixScaleY", sx), number(k, "mixShearY", 1.0)]
            });
            a.values(rows(self.sk.transforms[rule as usize].at, 6), NONE, &keys, values.collect(), 6)?;
        }
        for (part, kind) in [("path", Step::Path as fn(u32) -> Step), ("slider", Step::Slider)] {
            for (name, all) in entries(j, part)? {
                let Some(rule) = self.rule_step(name, kind) else { continue };
                for (row, keys) in object(all, name)? {
                    let keys = sorted(keys, row)?;
                    let (at, fields): (_, &[_]) = match (part, row.as_str()) {
                        ("path", "position") => (self.sk.paths[rule as usize].at, &[("value", 0.0)]),
                        ("path", "spacing") => (self.sk.paths[rule as usize].at + 1, &[("value", 0.0)]),
                        ("path", "mix") => (self.sk.paths[rule as usize].at + 2, &[("mixRotate", 1.0), ("mixX", 1.0), ("mixY", 1.0)]),
                        ("slider", "time") => (self.sk.sliders[rule as usize].at, &[("value", 0.0)]),
                        ("slider", "mix") => (self.sk.sliders[rule as usize].at + 1, &[("value", 1.0)]),
                        _ => {
                            self.warn(format!("Animation \"{}\": {part} keys of the kind \"{row}\" are not known", a.a.name));
                            continue;
                        }
                    };
                    a.values(rows(at, fields.len() as u32), NONE, &keys, read_values(&keys, fields), fields.len())?;
                }
            }
        }
        for (name, all) in entries(j, "physics")? {
            // No name: the row for all constraints that follow the common values.
            let common = name.is_empty();
            let one = self.rule_step(name, Step::Physics);
            let rules: Vec<usize> = if common { (0..self.sk.physics.len()).collect() } else { one.iter().map(|&i| i as usize).collect() };
            for (row, keys) in object(all, name)? {
                let keys = sorted(keys, row)?;
                if row == "reset" {
                    for &rule in &rules {
                        a.track(What::PhysicsReset { rule: rule as u32 }, NONE, &keys, 0, 0, 0);
                    }
                    continue;
                }
                let Some(at) = PHYSICS_ROWS.iter().position(|r| r.0 == row) else {
                    self.warn(format!("Animation \"{}\": physics keys of the kind \"{row}\" are not known", a.a.name));
                    continue;
                };
                let op = if row == "mass" { Op::Inverse } else { Op::Value };
                for &rule in &rules {
                    if self.global[rule][at] == common {
                        let to = (self.sk.physics[rule].at + at) as u32;
                        a.values(What::Values { to, step: 1, count: 1, op }, NONE, &keys, read_values(&keys, &[("value", PHYSICS_ROWS[at].1)]), 1)?;
                        self.spend(a.a.values.len())?;
                    }
                }
            }
        }
        Ok(())
    }

    fn deform_row(&mut self, a: &mut Builder, slot: u32, attachment: &str, keys: &[&Value]) -> Result<(), String> {
        let key = self.key(slot, attachment);
        let points = self.sk.deform_at[slot as usize][1] as usize;
        // As many points as the largest mesh with this name has.
        let own = self.sk.attachments.iter().filter(|m| m.key == key).filter_map(|m| self.sk.geometry.get(m.geometry as usize)).map(Geometry::deform_points).max();
        let Some(points) = own.map(|o| o.min(points)) else { return Ok(()) };
        self.spend(points * keys.len())?;
        let data = a.a.deforms.len();
        for k in keys {
            let start = a.a.deforms.len();
            a.a.deforms.resize(start + points, [0.0; 2]);
            let offset = whole(k, "offset", 0).max(0) as usize;
            for (i, v) in numbers(k, "vertices")?.into_iter().enumerate() {
                let at = offset + i;
                if at < points * 2 {
                    a.a.deforms[start + at / 2][at % 2] = v;
                }
            }
        }
        let curves = a.curves(keys, &vec![0.0; keys.len()], 1, 0, true)?;
        a.track(What::Deform { slot, key, points: points as u32 }, self.sk.slots[slot as usize].bone as u32, keys, data, points, curves);
        Ok(())
    }

    fn draw_order(&mut self, a: &mut Builder, keys: &[&Value]) -> Result<(), String> {
        let n = self.sk.slots.len();
        self.spend(keys.len() * n)?;
        let mut numbers = Vec::new();
        for k in keys {
            let Some(offsets) = k.get("offsets").and_then(Value::as_array) else {
                numbers.push(NONE);
                continue;
            };
            let order = order_from(offsets, n, |name| self.sk.slot_names.get(name).copied());
            if order.contains(&NONE) {
                self.warn(format!("Animation \"{}\": a damaged draw order key was left out", a.a.name));
                numbers.push(NONE);
            } else {
                numbers.push(a.a.orders.len() as u32);
                a.a.orders.extend(order);
            }
        }
        a.numbers(What::DrawOrder, NONE, keys, &numbers);
        Ok(())
    }

    // ---- the end: everything that needs the whole file

    fn finish(mut self, skins: Vec<RawSkin>, atlas: Option<&Atlas>) -> Result<Skeleton, String> {
        for i in 0..self.sk.sliders.len() {
            let name = &self.slider_names[i];
            if let Some(at) = self.sk.animations.iter().position(|a| a.name == *name) {
                let driven: BTreeSet<u32> = self.sk.animations[at].tracks.iter().filter(|t| is_bone_track(t, self.sk.bones.len())).map(|t| t.bone).collect();
                self.sk.sliders[i].animation = at as u32;
                self.sk.sliders[i].driven = driven.into_iter().collect();
            } else {
                self.warn(format!("A slider wants the animation \"{name}\", which does not exist"));
                self.rules.retain(|r| r.step != Step::Slider(i as u32));
            }
        }

        let mut children = vec![Vec::new(); self.sk.bones.len()];
        for (i, &p) in self.sk.parents.iter().enumerate() {
            if p != NONE {
                children[p as usize].push(i as u32);
            }
        }
        let depends = self.sk.bones.iter().any(|b| b.only_with_skin) || self.rules.iter().any(|r| r.only_with_skin);
        for skin in skins {
            self.spend(self.sk.keys.len() + self.sk.bones.len())?;
            let mut table = self.sk.skins.first().map_or_else(|| vec![NONE; self.sk.keys.len()], |s| s.table.clone());
            for (key, attachment) in skin.attachments {
                table[key as usize] = attachment;
            }
            let order = match self.sk.skins.first() {
                Some(first) if !depends => first.order.clone(),
                _ => {
                    let order = make_order(&self.sk, &self.rules, &children, &SkinParts { bones: &skin.bones, rules: &skin.rules })?;
                    self.spend(order.steps.len())?;
                    Arc::new(order)
                }
            };
            self.sk.skins.push(Skin { name: skin.name, table, order });
        }
        self.art(atlas)?;
        Ok(self.sk)
    }

    fn art(&mut self, atlas: Option<&Atlas>) -> Result<(), String> {
        let mut art = Art { pages: atlas.map_or(Vec::new(), |a| a.pages.clone()), ..Art::default() };
        let mut single: HashMap<String, u32> = HashMap::new();
        let folder = self.sk.images.replace('\\', "/");
        let folder = if folder.is_empty() || folder.ends_with('/') { folder } else { folder + "/" };
        for i in 0..self.sk.attachments.len() {
            let a = &self.sk.attachments[i];
            let corners = [[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
            let own: &[[f32; 2]] = match a.kind {
                Kind::Region => &corners,
                Kind::Mesh if a.geometry != NONE => &self.sk.geometry[a.geometry as usize].uvs,
                _ => continue,
            };
            let names: Vec<String> = match a.sequence {
                None => vec![a.picture.clone()],
                Some(s) => (0..s.count).map(|f| format!("{}{:0width$}", a.picture, s.start + f, width = s.digits)).collect(),
            };
            let look = art.looks.len() as u32;
            let size = own.len() * names.len();
            let mut missing = Vec::new();
            if art.uvs.len() + size > MOST_NUMBERS {
                return Err("The file asks for far too much memory, it must be damaged".into());
            }
            for name in names {
                let uvs = art.uvs.len() as u32;
                if let Some(atlas) = atlas {
                    let Some(spot) = atlas.spots.get(&name) else {
                        missing.push(name);
                        art.looks.push(Look { page: NONE, uvs });
                        continue;
                    };
                    art.uvs.extend(own.iter().map(|&uv| atlas.uv(spot, uv)));
                    art.looks.push(Look { page: spot.page, uvs });
                } else {
                    let page = *single.entry(name).or_insert_with_key(|name| {
                        art.pages.push(Page { file: format!("{folder}{name}.png"), size: [0, 0], smooth: true });
                        art.pages.len() as u32 - 1
                    });
                    art.uvs.extend_from_slice(own);
                    art.looks.push(Look { page, uvs });
                }
            }
            self.sk.attachments[i].look = look;
            for name in missing {
                self.warn(format!("The picture \"{name}\" is not in the atlas"));
            }
        }
        self.sk.art = art;
        Ok(())
    }
}

/// The draw order that a key describes: some slots with how far they move, all others keep their row.
/// NONE is left somewhere when the key is damaged.
pub(crate) fn order_from(offsets: &[Value], n: usize, slot: impl Fn(&str) -> Option<u32>) -> Vec<u32> {
    let mut order = vec![NONE; n];
    let mut same = Vec::new();
    let mut at = 0;
    for o in offsets {
        let Some(slot) = slot(text(o, "slot")) else { continue };
        while at != slot as usize && at < n {
            same.push(at as u32);
            at += 1;
        }
        let to = at as i64 + i64::from(whole(o, "offset", 0));
        if (0..n as i64).contains(&to) && at < n {
            order[to as usize] = at as u32;
        }
        at += 1;
    }
    same.extend(at as u32..n as u32);
    for o in order.iter_mut().rev().filter(|o| **o == NONE) {
        *o = same.pop().unwrap_or(NONE);
    }
    order
}

fn is_bone_track(t: &Track, bones: usize) -> bool {
    match t.what {
        What::Inherit => true,
        What::Values { to, .. } => (to as usize) < bones * BONE_VALUES,
        _ => false,
    }
}

/// Name, first value, names of the fields, value when a field is missing.
type BoneRow = (&'static str, usize, &'static [&'static str], f32);
const BONE_ROWS: [BoneRow; 10] = [
    ("rotate", ROTATION, &["value"], 0.0),
    ("translate", X, &["x", "y"], 0.0),
    ("translatex", X, &["value"], 0.0),
    ("translatey", Y, &["value"], 0.0),
    ("scale", SCALE_X, &["x", "y"], 1.0),
    ("scalex", SCALE_X, &["value"], 1.0),
    ("scaley", SCALE_Y, &["value"], 1.0),
    ("shear", SHEAR_X, &["x", "y"], 0.0),
    ("shearx", SHEAR_X, &["value"], 0.0),
    ("sheary", SHEAR_Y, &["value"], 0.0),
];

/// In the order of Physics::at, with the value when it is missing.
const PHYSICS_ROWS: [(&str, f32); 7] = [("inertia", 1.0), ("strength", 0.0), ("damping", 1.0), ("mass", 1.0), ("wind", 0.0), ("gravity", 0.0), ("mix", 1.0)];

fn sorted<'a>(keys: &'a Value, row: &str) -> Result<Vec<&'a Value>, String> {
    let keys = keys.as_array().ok_or_else(|| format!("the keys of \"{row}\" should be a list"))?;
    let mut keys: Vec<_> = keys.iter().collect();
    keys.sort_by(|a, b| number(a, "time", 0.0).total_cmp(&number(b, "time", 0.0)));
    Ok(keys)
}

fn read_values(keys: &[&Value], fields: &[(&str, f32)]) -> Vec<f32> {
    keys.iter().flat_map(|k| fields.iter().map(|(f, normal)| number(k, f, *normal))).collect()
}

/// Spine 4.3: which property of the source drives which property of the bones.
fn links(all: &Object) -> Vec<Link> {
    const NAMES: [&str; 6] = ["rotate", "x", "y", "scaleX", "scaleY", "shearY"];
    // Normal range: 0 to 100, for scales 1 to 2.
    let span = |p: usize| if p == 3 || p == 4 { 1.0 } else { 100.0 };
    let find = |name: &str| NAMES.iter().position(|n| *n == name);
    let mut out = Vec::new();
    for (from_name, j) in all {
        let (Some(from), Some(targets)) = (find(from_name), j.get("to").and_then(Value::as_object)) else { continue };
        let from_min = number(j, "offset", 0.0);
        let from_max = number(j, "max", from_min + span(from));
        for (to_name, t) in targets {
            let Some(to) = find(to_name).filter(|_| t.is_object()) else { continue };
            let to_min = number(t, "offset", 0.0);
            let to_max = if t.get("max").is_some() {
                number(t, "max", 0.0)
            } else if t.get("scale").is_some() {
                to_min + number(t, "scale", 1.0) * (from_max - from_min)
            } else {
                to_min + span(to)
            };
            out.push(Link { from, to, from_min, from_max, to_min, to_max });
        }
    }
    out
}

/// An animation while it is read.
struct Builder {
    a: Animation,
    /// Tracks with the same key times share them.
    times: HashMap<Vec<u32>, u32>,
}

impl Builder {
    fn track(&mut self, what: What, bone: u32, keys: &[&Value], data: usize, width: usize, curves: usize) {
        if keys.is_empty() {
            return;
        }
        let own: Vec<f32> = keys.iter().map(|k| number(k, "time", 0.0)).collect();
        let bits = own.iter().map(|t| t.to_bits()).collect();
        self.a.duration = own.iter().fold(self.a.duration, |a, &b| a.max(b));
        let list = &mut self.a.times;
        let times = *self.times.entry(bits).or_insert_with(|| {
            list.extend(own);
            (list.len() - keys.len()) as u32
        });
        self.a.tracks.push(Track { what, bone, times, keys: keys.len() as u32, data: data as u32, width: width as u32, curves: curves as u32 });
    }

    fn numbers(&mut self, what: What, bone: u32, keys: &[&Value], numbers: &[u32]) {
        let data = self.a.numbers.len();
        self.a.numbers.extend_from_slice(numbers);
        self.track(what, bone, keys, data, 1, 0);
    }

    fn values(&mut self, what: What, bone: u32, keys: &[&Value], values: Vec<f32>, width: usize) -> Result<(), String> {
        self.values_from(what, bone, keys, values, width, 0)
    }

    /// `skip`: the curves of this many values before these belong to another track.
    fn values_from(&mut self, what: What, bone: u32, keys: &[&Value], values: Vec<f32>, width: usize, skip: usize) -> Result<(), String> {
        let curves = self.curves(keys, &values, width, skip, false)?;
        let data = self.a.values.len();
        self.a.values.extend(values);
        self.track(what, bone, keys, data, width, curves);
        Ok(())
    }

    /// Reads the way from each key to the next. A deform has one curve from 0 to 1 for all its points.
    fn curves(&mut self, keys: &[&Value], values: &[f32], width: usize, skip: usize, deform: bool) -> Result<usize, String> {
        let first = self.a.curves.len();
        for (i, k) in keys.iter().enumerate() {
            let next = keys.get(i + 1);
            let curve = match (k.get("curve"), next) {
                (Some(Value::String(s)), _) if s == "stepped" => STEPPED,
                (Some(Value::Array(_)), Some(next)) => {
                    let c = numbers(k, "curve")?;
                    let (t0, t1) = (number(k, "time", 0.0), number(next, "time", 0.0));
                    let along = |t: f32| (f64::from(t - t0) / f64::from(t1 - t0)) as f32;
                    let mut straight = true;
                    let mut own = Vec::new();
                    for v in 0..width {
                        let (v0, v1) = if deform { (0.0, 1.0) } else { (values[i * width + v], values[(i + 1) * width + v]) };
                        let line = Bezier { x1: 1.0 / 3.0, y1: v0 + (v1 - v0) / 3.0, x2: 2.0 / 3.0, y2: v0 + (v1 - v0) * 2.0 / 3.0 };
                        let at = (skip + v) * 4;
                        own.push(match c.get(at..at + 4) {
                            Some(h) if t1 > t0 => Bezier { x1: along(h[0]), y1: h[1], x2: along(h[2]), y2: h[3] },
                            _ => line,
                        });
                        let b = own[v];
                        straight &= c.len() < at + 4 || (v0 == v1 && b.y1 == v0 && b.y2 == v0);
                    }
                    if straight || t1 <= t0 {
                        LINEAR
                    } else {
                        self.a.beziers.extend(own);
                        (self.a.beziers.len() - width) as u32
                    }
                }
                _ => LINEAR,
            };
            self.a.curves.push(curve);
        }
        Ok(first)
    }
}
