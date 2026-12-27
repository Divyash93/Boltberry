//! Making and changing skeletons. Everything works directly on the JSON of Osteon 2D, so what this library does not know
//! stays in the file.

use crate::character::Character;
use crate::keys::{self, Ease, Form};
use crate::read::{INHERIT_NAMES, color, local, number, order_from, parse, read_text, text, whole};
use crate::{Atlas, Inherit, Local, Skeleton};
use glam::{Affine2, Vec2};
use serde_json::{Map, Value, json};
use std::path::Path;
use std::sync::Arc;

/// Which row of keys. Bones and slots by name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Row<'a> {
    /// One value: degrees added to the setup pose.
    Rotate(&'a str),
    /// x and y, added to the setup pose.
    Move(&'a str),
    /// x and y, multiplied with the setup pose.
    Scale(&'a str),
    /// x and y in degrees, added to the setup pose.
    Shear(&'a str),
    /// Red, green, blue, alpha of a slot, 0 to 1.
    Color(&'a str),
    /// Which picture a slot shows. Set with `set_picture_key`.
    Picture(&'a str),
    /// The keys of one event. Set with `set_event_key`.
    Event(&'a str),
    /// The draw order. Set with `set_order_key`.
    Order,
}

/// A skeleton that can be changed and saved. Clone it for undo.
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    root: Value,
}

const RULES: [&str; 5] = ["ik", "transform", "path", "physics", "slider"];
const XY: &[&str] = &["x", "y"];
const VALUE: &[&str] = &["value"];

type Done = Result<(), String>;

// ---- small helpers for JSON

fn items<'a>(j: &'a Value, key: &str) -> &'a [Value] {
    j.get(key).and_then(Value::as_array).map_or(&[], |a| a)
}
/// The list with this name, made when it is not there.
fn items_mut<'a>(j: &'a mut Value, key: &str) -> &'a mut Vec<Value> {
    if !j[key].is_array() {
        j[key] = json!([]);
    }
    j[key].as_array_mut().unwrap()
}
fn group_mut<'a>(j: &'a mut Value, key: &str) -> &'a mut Map<String, Value> {
    if !j[key].is_object() {
        j[key] = json!({});
    }
    j[key].as_object_mut().unwrap()
}
fn is(j: &Value, key: &str, name: &str) -> bool {
    j.get(key).and_then(Value::as_str) == Some(name)
}
fn swap_text(j: &mut Value, key: &str, old: &str, new: &str) {
    if is(j, key, old) {
        j[key] = new.into();
    }
}
/// A new name for a member, at the same place.
fn swap_key(j: Option<&mut Value>, old: &str, new: &str) {
    if let Some(m) = j.and_then(Value::as_object_mut).filter(|m| m.contains_key(old)) {
        *m = std::mem::take(m).into_iter().map(|(k, v)| (if k == old { new.into() } else { k }, v)).collect();
    }
}
fn forget(j: Option<&mut Value>, key: &str) {
    if let Some(m) = j.and_then(Value::as_object_mut) {
        m.shift_remove(key);
    }
}
fn members(j: Option<&mut Value>) -> impl Iterator<Item = (&String, &mut Value)> {
    j.and_then(Value::as_object_mut).into_iter().flat_map(|m| m.iter_mut())
}
/// Looks at every group anywhere inside.
fn everywhere(j: &mut Value, f: &mut impl FnMut(&mut Value)) {
    match j {
        Value::Array(a) => a.iter_mut().for_each(|v| everywhere(v, f)),
        Value::Object(_) => {
            f(j);
            j.as_object_mut().unwrap().values_mut().for_each(|v| everywhere(v, f));
        }
        _ => {}
    }
}
fn at_path<'a>(mut j: &'a Value, path: &[&str]) -> Option<&'a Value> {
    for p in path {
        j = j.get(p)?;
    }
    Some(j)
}
/// Removes the last member of the path, and what is empty then.
fn prune(j: &mut Value, path: &[&str]) {
    let Some((first, rest)) = path.split_first() else { return };
    let Some(inner) = j.get_mut(first) else { return };
    prune(inner, rest);
    let empty = inner.as_object().is_some_and(Map::is_empty) || inner.as_array().is_some_and(Vec::is_empty);
    if empty {
        forget(Some(j), first);
    }
}
fn write_local(j: &mut Value, l: &Local) {
    let all = [
        ("x", l.x, 0.0),
        ("y", l.y, 0.0),
        ("rotation", l.rotation, 0.0),
        ("scaleX", l.scale_x, 1.0),
        ("scaleY", l.scale_y, 1.0),
        ("shearX", l.shear_x, 0.0),
        ("shearY", l.shear_y, 0.0),
    ];
    all.iter().for_each(|(name, v, normal)| keys::put(j, name, *v, *normal));
}
fn check(numbers: &[f32]) -> Done {
    if numbers.iter().all(|n| n.is_finite()) { Ok(()) } else { Err("One of the numbers is not a real number".into()) }
}
fn check_time(time: f32) -> Done {
    if time.is_finite() && time >= 0.0 { Ok(()) } else { Err("The time of a key cannot be below 0".into()) }
}

impl<'a> Row<'a> {
    fn name(self) -> &'a str {
        match self {
            Row::Rotate(n) | Row::Move(n) | Row::Scale(n) | Row::Shear(n) | Row::Color(n) | Row::Picture(n) | Row::Event(n) => n,
            Row::Order => "",
        }
    }

    /// The rows in the file, and how many values each of them has. Osteon can also keep x and y in rows of their own.
    fn parts(self, animation: &Value) -> Vec<(&'static str, Form)> {
        let has = |row: &str| at_path(animation, &self.path(row)).is_some();
        let pick = |whole: &'static str, x: &'static str, y: &'static str, normal: f32| {
            if has(x) || has(y) { vec![(x, Form::Numbers(VALUE, normal)), (y, Form::Numbers(VALUE, normal))] } else { vec![(whole, Form::Numbers(XY, normal))] }
        };
        match self {
            Row::Rotate(_) => vec![("rotate", Form::Numbers(VALUE, 0.0))],
            Row::Move(_) => pick("translate", "translatex", "translatey", 0.0),
            Row::Scale(_) => pick("scale", "scalex", "scaley", 1.0),
            Row::Shear(_) => pick("shear", "shearx", "sheary", 0.0),
            Row::Color(_) if has("rgb") || has("alpha") => vec![("rgb", Form::Color(3)), ("alpha", Form::Numbers(VALUE, 1.0))],
            Row::Color(_) => vec![("rgba", Form::Color(4))],
            Row::Picture(_) => vec![("attachment", Form::Plain)],
            Row::Event(_) => vec![("events", Form::Plain)],
            Row::Order => vec![("drawOrder", Form::Plain)],
        }
    }

    fn path(self, row: &'a str) -> Vec<&'a str> {
        match self {
            Row::Event(_) | Row::Order => vec![row],
            Row::Color(slot) | Row::Picture(slot) => vec!["slots", slot, row],
            Row::Rotate(bone) | Row::Move(bone) | Row::Scale(bone) | Row::Shear(bone) => vec!["bones", bone, row],
        }
    }

    /// Several events share one row. Is this key one of ours?
    fn owns(self, key: &Value) -> bool {
        !matches!(self, Row::Event(name) if !is(key, "name", name))
    }
}

impl Default for Project {
    fn default() -> Self {
        Project::new()
    }
}

impl Project {
    /// Only one bone, "root". Pictures are looked for in the folder "images" next to the file.
    pub fn new() -> Project {
        Project { root: json!({"skeleton": {"spine": "4.2.00", "images": "./images/"}, "bones": [{"name": "root"}], "slots": [], "skins": [{"name": "default"}], "animations": {}}) }
    }

    /// Opens an Osteon project (".ost", ".osteon") or an exported ".json".
    pub fn load(path: impl AsRef<Path>) -> Result<Project, String> {
        let path = path.as_ref();
        Project::from_json(&read_text(path)?).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn from_json(text: &str) -> Result<Project, String> {
        let mut root = parse(text)?;
        // Finds everything that is broken, so that the functions here can trust the form.
        Skeleton::from_value(&root, None)?;
        if let Some(Value::Object(old)) = root.get_mut("skins") {
            root["skins"] = std::mem::take(old).into_iter().map(|(name, all)| json!({"name": name, "attachments": all})).collect();
        }
        if items(&root, "bones").is_empty() {
            root["bones"] = json!([{"name": "root"}]);
        }
        Ok(Project { root })
    }

    /// The file for Osteon 2D and for `Skeleton::from_json`.
    pub fn to_json(&self) -> String {
        self.root.to_string()
    }

    /// Writes a new file first and then swaps it in, so that a crash never leaves half a file.
    pub fn save(&self, path: impl AsRef<Path>) -> Done {
        let path = path.as_ref();
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(".new");
        let new = path.with_file_name(name);
        std::fs::write(&new, self.to_json()).and_then(|()| std::fs::rename(&new, path)).map_err(|e| {
            let _ = std::fs::remove_file(&new);
            format!("Cannot save {}: {e}", path.display())
        })
    }

    /// Makes the skeleton that can be played. For small rigs this is fast enough for every change. While the mouse drags
    /// something, use `Character::set_local` and write the result here at the end.
    pub fn build(&self, atlas: Option<&Atlas>) -> Result<Skeleton, String> {
        Skeleton::from_value(&self.root, atlas)
    }

    /// Where the picture files are, seen from the skeleton file.
    pub fn set_images_folder(&mut self, folder: &str) {
        group_mut(&mut self.root, "skeleton").insert("images".into(), folder.into());
        if self.root["osteon"].get("imagesDir").is_some() {
            self.root["osteon"]["imagesDir"] = folder.into();
        }
    }

    // ---- finding things

    fn entry(&self, list: &str, name: &str) -> Option<&Value> {
        items(&self.root, list).iter().find(|j| is(j, "name", name))
    }
    fn entry_mut(&mut self, list: &str, name: &str) -> Result<&mut Value, String> {
        let what = list.trim_end_matches('s');
        let all = items_mut(&mut self.root, list);
        all.iter_mut().find(|j| is(j, "name", name)).ok_or_else(|| format!("There is no {what} \"{name}\""))
    }
    fn need(&self, list: &str, name: &str) -> Done {
        self.entry(list, name).map(|_| ()).ok_or_else(|| format!("There is no {} \"{name}\"", list.trim_end_matches('s')))
    }
    fn names(&self, list: &str) -> Vec<String> {
        items(&self.root, list).iter().map(|j| text(j, "name").to_string()).collect()
    }
    /// The name itself, or with a number behind it when it is taken.
    fn free_name(wanted: &str, taken: impl Fn(&str) -> bool) -> Result<String, String> {
        if wanted.trim().is_empty() {
            return Err("The name is empty".into());
        }
        let mut name = wanted.to_string();
        for i in 2.. {
            if !taken(&name) {
                break;
            }
            name = format!("{wanted}{i}");
        }
        Ok(name)
    }
    fn check_new_name(&self, list: &str, old: &str, new: &str) -> Done {
        self.need(list, old)?;
        if new.trim().is_empty() {
            return Err("The name is empty".into());
        }
        if new != old && self.entry(list, new).is_some() { Err(format!("The name \"{new}\" is already taken")) } else { Ok(()) }
    }

    /// Goes through all constraints with their kind, also in the form of Spine 4.3. False removes one, with its keys.
    fn each_rule(&mut self, mut keep: impl FnMut(&str, &mut Value) -> bool) {
        let mut gone: Vec<(String, String)> = Vec::new();
        for list in RULES.into_iter().chain(["constraints"]) {
            let Some(all) = self.root.get_mut(list).and_then(Value::as_array_mut) else { continue };
            all.retain_mut(|j| {
                let kind = if list == "constraints" { text(j, "type").to_string() } else { list.to_string() };
                let stays = keep(&kind, j);
                if !stays {
                    gone.push((kind, text(j, "name").to_string()));
                }
                stays
            });
        }
        for (kind, name) in gone {
            for (_, a) in members(self.root.get_mut("animations")) {
                forget(a.get_mut(&kind), &name);
                prune(a, &[&kind]);
            }
            for skin in items_mut(&mut self.root, "skins") {
                for list in [kind.as_str(), "constraints"] {
                    if let Some(all) = skin.get_mut(list).and_then(Value::as_array_mut) {
                        all.retain(|n| n != name.as_str());
                    }
                }
            }
        }
    }

    // ---- bones

    pub fn bone_names(&self) -> Vec<String> {
        self.names("bones")
    }
    pub fn parent(&self, bone: &str) -> Option<&str> {
        self.entry("bones", bone)?.get("parent")?.as_str()
    }
    /// Place, turn and size of a bone in the setup pose, seen from its parent.
    pub fn bone(&self, name: &str) -> Option<Local> {
        self.entry("bones", name).map(local)
    }
    pub fn bone_length(&self, name: &str) -> Option<f32> {
        self.entry("bones", name).map(|b| number(b, "length", 0.0))
    }

    /// Returns the name that the bone got: when the name is taken, a number comes behind it.
    pub fn add_bone(&mut self, name: &str, parent: &str, at: &Local, length: f32) -> Result<String, String> {
        self.need("bones", parent)?;
        check(&[length])?;
        let name = Self::free_name(name, |n| self.entry("bones", n).is_some())?;
        items_mut(&mut self.root, "bones").push(json!({"name": name, "parent": parent}));
        self.set_bone_length(&name, length)?;
        self.set_bone(&name, at)?;
        Ok(name)
    }

    pub fn set_bone(&mut self, name: &str, at: &Local) -> Done {
        check(&[at.x, at.y, at.rotation, at.scale_x, at.scale_y, at.shear_x, at.shear_y])?;
        write_local(self.entry_mut("bones", name)?, at);
        Ok(())
    }
    pub fn set_bone_length(&mut self, name: &str, length: f32) -> Done {
        check(&[length])?;
        keys::put(self.entry_mut("bones", name)?, "length", length, 0.0);
        Ok(())
    }
    /// What the bone takes over from its parent.
    pub fn set_inherit(&mut self, name: &str, inherit: Inherit) -> Done {
        let bone = self.entry_mut("bones", name)?;
        forget(Some(bone), "transform");
        forget(Some(bone), "inherit");
        if inherit != Inherit::Normal {
            bone["inherit"] = INHERIT_NAMES[inherit as usize].into();
        }
        Ok(())
    }

    pub fn rename_bone(&mut self, old: &str, new: &str) -> Done {
        self.check_new_name("bones", old, new)?;
        for b in items_mut(&mut self.root, "bones") {
            swap_text(b, "name", old, new);
            swap_text(b, "parent", old, new);
        }
        for s in items_mut(&mut self.root, "slots") {
            swap_text(s, "bone", old, new);
        }
        let in_list = |j: &mut Value| {
            for b in j.get_mut("bones").and_then(Value::as_array_mut).into_iter().flatten() {
                if b == old {
                    *b = new.into();
                }
            }
        };
        self.each_rule(|kind, j| {
            in_list(j);
            for key in ["bone", "target", "source"] {
                // The target of a path constraint is a slot.
                if kind != "path" {
                    swap_text(j, key, old, new);
                }
            }
            true
        });
        items_mut(&mut self.root, "skins").iter_mut().for_each(in_list);
        for (_, a) in members(self.root.get_mut("animations")) {
            swap_key(a.get_mut("bones"), old, new);
        }
        if let Some(editor) = self.root.get_mut("osteon") {
            everywhere(editor, &mut |j| swap_text(j, "bone", old, new));
        }
        Ok(())
    }

    /// Removes a bone with everything that hangs on it: bones, slots, pictures, keys and constraints that need it. Mesh
    /// points that it held go to the bone it hung on, and stay where they are in the setup pose.
    pub fn remove_bone(&mut self, name: &str) -> Done {
        self.need("bones", name)?;
        if self.parent(name).is_none() {
            return Err(format!("\"{name}\" is the first bone. It cannot be removed"));
        }
        let mut dead = vec![name.to_string()];
        for b in items(&self.root, "bones") {
            if dead.iter().any(|d| is(b, "parent", d)) {
                dead.push(text(b, "name").to_string());
            }
        }
        let is_dead = |n: &str| dead.iter().any(|d| d == n);

        let slots: Vec<String> = items(&self.root, "slots").iter().filter(|s| is_dead(text(s, "bone"))).map(|s| text(s, "name").to_string()).collect();
        for slot in slots {
            self.remove_slot(&slot)?;
        }
        let places = self.setup_places()?;
        let names = self.bone_names();
        let heir = names.iter().position(|n| Some(n.as_str()) == self.parent(name)).unwrap_or(0);
        let mut next = 0;
        let map: Vec<(usize, Affine2)> = (0..names.len())
            .map(|i| {
                if is_dead(&names[i]) {
                    // The heir comes before in the list, so nothing in front of it is removed.
                    return (heir, if places[heir].matrix2.determinant().abs() > 1e-9 { places[heir].inverse() * places[i] } else { Affine2::IDENTITY });
                }
                next += 1;
                (next - 1, Affine2::IDENTITY)
            })
            .collect();
        self.change_weights(&map);
        items_mut(&mut self.root, "bones").retain(|b| !is_dead(text(b, "name")));

        let in_list = |j: &mut Value| {
            if let Some(all) = j.get_mut("bones").and_then(Value::as_array_mut) {
                all.retain(|b| !is_dead(b.as_str().unwrap_or("")));
            }
        };
        self.each_rule(|kind, j| {
            in_list(j);
            if kind == "slider" {
                // Without its bone a slider plays on by its own time.
                if is_dead(text(j, "bone")) {
                    forget(Some(j), "bone");
                }
                return true;
            }
            let no_bones = j.get("bones").is_some_and(|b| b.as_array().is_none_or(Vec::is_empty));
            let no_target = kind != "path" && ["bone", "target", "source"].iter().any(|k| is_dead(text(j, k)));
            !no_bones && !no_target
        });
        items_mut(&mut self.root, "skins").iter_mut().for_each(in_list);
        for (_, a) in members(self.root.get_mut("animations")) {
            dead.iter().for_each(|d| forget(a.get_mut("bones"), d));
            prune(a, &["bones"]);
        }
        if let Some(bodies) = self.root.get_mut("osteon").and_then(|o| o.get_mut("ragdoll")?.get_mut("bodies")?.as_array_mut()) {
            bodies.retain(|b| !is_dead(text(b, "bone")));
        }
        Ok(())
    }

    /// Hangs a bone on another one. With `stay` it keeps its place in the world, without it its place seen from the parent.
    pub fn set_parent(&mut self, bone: &str, parent: &str, stay: bool) -> Done {
        self.need("bones", bone)?;
        self.need("bones", parent)?;
        if self.parent(bone).is_none() {
            return Err(format!("\"{bone}\" is the first bone. It cannot hang on another one"));
        }
        let mut up = Some(parent);
        while let Some(b) = up {
            if b == bone {
                return Err(format!("\"{parent}\" hangs on \"{bone}\" itself"));
            }
            up = self.parent(b);
        }
        let names = self.bone_names();
        if stay {
            let places = self.setup_places()?;
            let place = |n: &str| names.iter().position(|b| b == n).map_or(Affine2::IDENTITY, |i| places[i]);
            let around = place(parent);
            if around.matrix2.determinant().abs() < 1e-9 {
                return Err(format!("\"{parent}\" is squeezed to nothing, so \"{bone}\" cannot stay where it is"));
            }
            let l = around.inverse() * place(bone);
            let (x, y) = (l.matrix2.x_axis, l.matrix2.y_axis);
            let rotation = x.y.atan2(x.x).to_degrees();
            let size = x.length();
            let mirrored = if l.matrix2.determinant() < 0.0 { -1.0 } else { 1.0 };
            let mut shear = (y.y * mirrored).atan2(y.x * mirrored).to_degrees() - rotation - 90.0;
            shear -= (shear / 360.0).round() * 360.0;
            let shear_y = if shear.abs() < 1e-3 { 0.0 } else { shear };
            let at = Local { x: l.translation.x, y: l.translation.y, rotation, scale_x: size, scale_y: y.length() * mirrored, shear_x: 0.0, shear_y };
            self.set_bone(bone, &at)?;
        }
        self.entry_mut("bones", bone)?["parent"] = parent.into();
        // Parents always come before their children in the file.
        let mut rest = std::mem::take(items_mut(&mut self.root, "bones"));
        let mut done: Vec<Value> = Vec::with_capacity(rest.len());
        while !rest.is_empty() {
            let ready = rest.iter().position(|b| b.get("parent").is_none_or(|p| done.iter().any(|d| d.get("name") == Some(p)))).unwrap_or(0);
            done.push(rest.remove(ready));
        }
        self.root["bones"] = Value::Array(done);
        let now = self.bone_names();
        let map: Vec<_> = names.iter().map(|n| (now.iter().position(|b| b == n).unwrap_or(0), Affine2::IDENTITY)).collect();
        self.change_weights(&map);
        Ok(())
    }

    /// Where each bone is in the setup pose, without constraints.
    fn setup_places(&self) -> Result<Vec<Affine2>, String> {
        let mut bones = self.root["bones"].clone();
        bones.as_array_mut().into_iter().flatten().for_each(|b| forget(Some(b), "skin"));
        let c = Character::new(Arc::new(Skeleton::from_value(&json!({ "bones": bones }), None)?));
        Ok((0..c.skeleton().bones().len()).map(|i| c.bone_transform(i)).collect())
    }

    /// Meshes name their bones by number. For each old number: the new one, and how its points are seen from there.
    fn change_weights(&mut self, map: &[(usize, Affine2)]) {
        if map.iter().enumerate().all(|(i, m)| m.0 == i && m.1 == Affine2::IDENTITY) {
            return;
        }
        for skin in items_mut(&mut self.root, "skins") {
            for (_, slot) in members(skin.get_mut("attachments")) {
                for (_, a) in members(Some(slot)) {
                    let plain = a.get("uvs").and_then(Value::as_array).map_or(whole(a, "vertexCount", 0).max(0) as usize * 2, Vec::len);
                    let Some(v) = a.get_mut("vertices").and_then(Value::as_array_mut).filter(|v| v.len() != plain) else { continue };
                    let get = |v: &[Value], i: usize| v.get(i).and_then(Value::as_f64).unwrap_or(0.0) as f32;
                    let mut i = 0;
                    while i < v.len() {
                        let end = i + 1 + get(v, i).max(0.0) as usize * 4;
                        i += 1;
                        while i < end && i + 3 < v.len() {
                            if let Some((bone, seen)) = map.get(get(v, i) as usize) {
                                v[i] = (*bone).into();
                                if *seen != Affine2::IDENTITY {
                                    let p = seen.transform_point2(Vec2::new(get(v, i + 1), get(v, i + 2)));
                                    (v[i + 1], v[i + 2]) = (keys::short(p.x), keys::short(p.y));
                                }
                            }
                            i += 4;
                        }
                        i = end;
                    }
                }
            }
        }
    }

    // ---- slots and pictures

    pub fn slot_names(&self) -> Vec<String> {
        self.names("slots")
    }
    pub fn slot_bone(&self, slot: &str) -> Option<&str> {
        self.entry("slots", slot)?.get("bone")?.as_str()
    }

    /// Puts a picture on a bone, on top of all others. `picture` is the file name in the images folder without ".png".
    /// Returns the name of the new slot. Place and size are seen from the bone.
    pub fn add_picture(&mut self, bone: &str, picture: &str, size: Vec2, at: &Local) -> Result<String, String> {
        self.need("bones", bone)?;
        let short = picture.rsplit(['/', '\\']).next().unwrap_or(picture);
        let slot = Self::free_name(short, |n| self.entry("slots", n).is_some())?;
        items_mut(&mut self.root, "slots").push(json!({"name": slot, "bone": bone}));
        let done = self.add_picture_to(&slot, picture, size, at).and_then(|()| self.show_picture(&slot, Some(picture)));
        if done.is_err() {
            items_mut(&mut self.root, "slots").pop();
        }
        done.map(|()| slot)
    }

    /// One more picture for a slot, for example another hand. Show it with `show_picture` or with a key.
    pub fn add_picture_to(&mut self, slot: &str, picture: &str, size: Vec2, at: &Local) -> Done {
        self.need("slots", slot)?;
        check(&[size.x, size.y, at.x, at.y, at.rotation, at.scale_x, at.scale_y])?;
        if picture.trim().is_empty() {
            return Err("The name of the picture is empty".into());
        }
        let mut region = json!({"width": keys::short(size.x), "height": keys::short(size.y)});
        write_local(&mut region, &Local { shear_x: 0.0, shear_y: 0.0, ..*at });
        let skins = items_mut(&mut self.root, "skins");
        let default = skins.iter().position(|s| is(s, "name", "default")).unwrap_or_else(|| {
            skins.insert(0, json!({"name": "default"}));
            0
        });
        group_mut(&mut skins[default], "attachments");
        group_mut(&mut skins[default]["attachments"], slot).insert(picture.into(), region);
        Ok(())
    }

    /// The names of all pictures and meshes that a slot can show, in all skins.
    pub fn pictures(&self, slot: &str) -> Vec<String> {
        let mut all = Vec::new();
        for skin in items(&self.root, "skins") {
            for name in at_path(skin, &["attachments", slot]).and_then(Value::as_object).into_iter().flat_map(Map::keys) {
                if !all.contains(name) {
                    all.push(name.clone());
                }
            }
        }
        all
    }

    fn region(&self, slot: &str, picture: &str) -> Option<&Value> {
        let find = |s: &'_ &Value| at_path(s, &["attachments", slot, picture]).is_some();
        let skins = items(&self.root, "skins");
        let skin = skins.iter().filter(|s| is(s, "name", "default")).chain(skins).find(find)?;
        at_path(skin, &["attachments", slot, picture]).filter(|a| matches!(text(a, "type"), "" | "region"))
    }

    /// Place and size of a picture on its bone. None also for meshes, which have no single place.
    pub fn picture(&self, slot: &str, picture: &str) -> Option<(Local, Vec2)> {
        self.region(slot, picture).map(|a| (local(a), Vec2::new(number(a, "width", 0.0), number(a, "height", 0.0))))
    }

    /// Moves, turns or sizes a picture on its bone.
    pub fn set_picture(&mut self, slot: &str, picture: &str, at: &Local) -> Done {
        check(&[at.x, at.y, at.rotation, at.scale_x, at.scale_y])?;
        if self.region(slot, picture).is_none() {
            return Err(format!("The slot \"{slot}\" has no picture \"{picture}\" that can be moved"));
        }
        let skins = items_mut(&mut self.root, "skins");
        let has = |s: &Value| at_path(s, &["attachments", slot, picture]).is_some();
        let skin = skins.iter().position(|s| is(s, "name", "default") && has(s)).or_else(|| skins.iter().position(has));
        if let Some(skin) = skin {
            write_local(&mut skins[skin]["attachments"][slot][picture], &Local { shear_x: 0.0, shear_y: 0.0, ..*at });
        }
        Ok(())
    }

    /// Which picture a slot shows in the setup pose. None = nothing.
    pub fn show_picture(&mut self, slot: &str, picture: Option<&str>) -> Done {
        if let Some(p) = picture.filter(|p| !self.pictures(slot).iter().any(|n| n == p)) {
            return Err(format!("The slot \"{slot}\" has no picture \"{p}\""));
        }
        let s = self.entry_mut("slots", slot)?;
        match picture {
            Some(p) => s["attachment"] = p.into(),
            None => forget(Some(s), "attachment"),
        }
        Ok(())
    }

    pub fn slot_color(&self, slot: &str) -> Option<[f32; 4]> {
        self.entry("slots", slot).map(|s| color(text(s, "color"), [1.0; 4]))
    }
    pub fn set_slot_color(&mut self, slot: &str, color: [f32; 4]) -> Done {
        check(&color)?;
        self.entry_mut("slots", slot)?["color"] = keys::hex(&color).into();
        Ok(())
    }

    /// Hangs a slot with its pictures on another bone.
    pub fn set_slot_bone(&mut self, slot: &str, bone: &str) -> Done {
        self.need("bones", bone)?;
        self.entry_mut("slots", slot)?["bone"] = bone.into();
        Ok(())
    }

    pub fn rename_slot(&mut self, old: &str, new: &str) -> Done {
        self.check_new_name("slots", old, new)?;
        items_mut(&mut self.root, "slots").iter_mut().for_each(|s| swap_text(s, "name", old, new));
        self.each_rule(|kind, j| {
            if kind == "path" {
                swap_text(j, "target", old, new);
                swap_text(j, "slot", old, new);
            }
            true
        });
        for skin in items_mut(&mut self.root, "skins") {
            swap_key(skin.get_mut("attachments"), old, new);
            // The end of a clipping shape is a slot.
            for (_, slot) in members(skin.get_mut("attachments")) {
                members(Some(slot)).for_each(|(_, a)| swap_text(a, "end", old, new));
            }
        }
        for (_, a) in members(self.root.get_mut("animations")) {
            swap_key(a.get_mut("slots"), old, new);
            members(a.get_mut("attachments")).for_each(|(_, skin)| swap_key(Some(skin), old, new));
            for row in ["drawOrder", "draworder"] {
                if let Some(keys) = a.get_mut(row) {
                    everywhere(keys, &mut |o| swap_text(o, "slot", old, new));
                }
            }
        }
        Ok(())
    }

    /// Removes a slot with its pictures and keys.
    pub fn remove_slot(&mut self, name: &str) -> Done {
        self.need("slots", name)?;
        self.new_slots(|all| all.retain(|s| !is(s, "name", name)));
        self.each_rule(|kind, j| kind != "path" || !(is(j, "target", name) || is(j, "slot", name)));
        for skin in items_mut(&mut self.root, "skins") {
            forget(skin.get_mut("attachments"), name);
            for (_, slot) in members(skin.get_mut("attachments")) {
                members(Some(slot)).filter(|(_, a)| is(a, "end", name)).for_each(|(_, a)| forget(Some(a), "end"));
            }
        }
        for (_, a) in members(self.root.get_mut("animations")) {
            forget(a.get_mut("slots"), name);
            members(a.get_mut("attachments")).for_each(|(_, skin)| forget(Some(skin), name));
            prune(a, &["slots"]);
        }
        Ok(())
    }

    /// Moves a slot in the draw order of the setup pose. 0 is behind all others.
    pub fn move_slot(&mut self, name: &str, to: usize) -> Done {
        self.need("slots", name)?;
        self.new_slots(|all| {
            if let Some(from) = all.iter().position(|s| is(s, "name", name)) {
                let slot = all.remove(from);
                all.insert(to.min(all.len()), slot);
            }
        });
        Ok(())
    }

    /// Changes the list of slots and writes the draw order keys again, because they count from the setup order.
    fn new_slots(&mut self, change: impl FnOnce(&mut Vec<Value>)) {
        let old = self.slot_names();
        change(items_mut(&mut self.root, "slots"));
        let new = self.slot_names();
        for (_, a) in members(self.root.get_mut("animations")) {
            for row in ["drawOrder", "draworder"] {
                for key in a.get_mut(row).and_then(Value::as_array_mut).into_iter().flatten() {
                    let Some(offsets) = key.get("offsets").and_then(Value::as_array) else { continue };
                    let order = order_from(offsets, old.len(), |n| old.iter().position(|o| o == n).map(|i| i as u32));
                    let names = order.iter().filter_map(|&i| old.get(i as usize)).filter(|n| new.contains(n));
                    let offsets = offsets_of(&names.map(String::as_str).collect::<Vec<_>>(), &new);
                    key["offsets"] = offsets;
                }
            }
        }
    }

    // ---- inverse kinematics

    /// One or two bones reach for the bone `target`, as an arm for a cup. `bend` says to which side the elbow goes.
    /// Returns the name of the constraint.
    pub fn add_ik(&mut self, name: &str, bones: &[&str], target: &str, bend: bool) -> Result<String, String> {
        for b in bones.iter().chain([&target]) {
            self.need("bones", b)?;
        }
        match bones {
            [_] => {}
            [upper, lower] if self.parent(lower) == Some(upper) => {}
            [_, _] => return Err("The second bone must hang on the first one".into()),
            _ => return Err("This works with one or two bones".into()),
        }
        let mut up = Some(target);
        while let Some(b) = up {
            if bones.contains(&b) {
                return Err(format!("The target \"{target}\" must not hang on the bones that reach for it"));
            }
            up = self.parent(b);
        }
        let (mut names, mut order) = (Vec::new(), 0);
        self.each_rule(|_, j| {
            names.push(text(j, "name").to_string());
            order = order.max(whole(j, "order", 0).saturating_add(1));
            true
        });
        let name = Self::free_name(name, |n| names.iter().any(|t| t == n))?;
        let mut rule = json!({"name": name, "order": order, "bones": bones, "target": target});
        if !bend {
            rule["bendPositive"] = false.into();
        }
        if self.root.get("constraints").is_some() {
            // The form of Spine 4.3.
            rule["type"] = "ik".into();
            forget(Some(&mut rule), "order");
            items_mut(&mut self.root, "constraints").push(rule);
        } else {
            items_mut(&mut self.root, "ik").push(rule);
        }
        Ok(name)
    }

    pub fn ik_names(&mut self) -> Vec<String> {
        let mut names = Vec::new();
        self.each_rule(|kind, j| {
            if kind == "ik" {
                names.push(text(j, "name").to_string());
            }
            true
        });
        names
    }

    pub fn remove_ik(&mut self, name: &str) -> Done {
        let mut found = false;
        self.each_rule(|kind, j| {
            let this = kind == "ik" && is(j, "name", name);
            found |= this;
            !this
        });
        if found { Ok(()) } else { Err(format!("There is no IK \"{name}\"")) }
    }

    // ---- animations

    fn play(&self, name: &str) -> Result<&Value, String> {
        at_path(&self.root, &["animations", name]).ok_or_else(|| format!("There is no animation \"{name}\""))
    }
    fn play_mut(&mut self, name: &str) -> Result<&mut Value, String> {
        self.play(name)?;
        Ok(&mut self.root["animations"][name])
    }

    pub fn animation_names(&self) -> Vec<String> {
        self.root.get("animations").and_then(Value::as_object).map_or(Vec::new(), |m| m.keys().cloned().collect())
    }
    pub fn add_animation(&mut self, name: &str) -> Result<String, String> {
        let name = Self::free_name(name, |n| self.play(n).is_ok())?;
        group_mut(&mut self.root, "animations").insert(name.clone(), json!({}));
        Ok(name)
    }
    pub fn copy_animation(&mut self, name: &str) -> Result<String, String> {
        let copy = self.play(name)?.clone();
        let new = self.add_animation(name)?;
        *self.play_mut(&new)? = copy;
        Ok(new)
    }
    pub fn rename_animation(&mut self, old: &str, new: &str) -> Done {
        self.play(old)?;
        if new.trim().is_empty() {
            return Err("The name is empty".into());
        }
        if new != old && self.play(new).is_ok() {
            return Err(format!("The name \"{new}\" is already taken"));
        }
        swap_key(self.root.get_mut("animations"), old, new);
        self.each_rule(|kind, j| {
            if kind == "slider" {
                swap_text(j, "animation", old, new);
            }
            true
        });
        if let Some(editor) = self.root.get_mut("osteon") {
            everywhere(editor, &mut |j| swap_text(j, "animation", old, new));
            swap_key(editor.get_mut("rootMotion"), old, new);
            if let Some(mixes) = editor.get_mut("stateMachine").and_then(|m| m.get_mut("mixes")) {
                everywhere(mixes, &mut |j| {
                    swap_text(j, "from", old, new);
                    swap_text(j, "to", old, new);
                });
            }
        }
        Ok(())
    }
    /// Sliders that show this animation go away with it.
    pub fn remove_animation(&mut self, name: &str) -> Done {
        self.play(name)?;
        forget(self.root.get_mut("animations"), name);
        self.each_rule(|kind, j| kind != "slider" || !is(j, "animation", name));
        if let Some(editor) = self.root.get_mut("osteon") {
            if editor.get("animation").is_some_and(Value::is_number) {
                editor["animation"] = 0.into();
            }
            forget(editor.get_mut("rootMotion"), name);
        }
        Ok(())
    }

    /// Seconds until the last key. The file has no other length: to make an animation longer without changing its speed,
    /// set a key later.
    pub fn duration(&self, animation: &str) -> Option<f32> {
        self.play(animation).ok().map(keys::last_time)
    }
    /// Makes the whole animation faster or slower, so that it takes this long.
    pub fn stretch(&mut self, animation: &str, seconds: f32) -> Done {
        let now = self.duration(animation).unwrap_or(0.0);
        if !(seconds.is_finite() && seconds > 0.0) {
            return Err("The new length must be more than 0".into());
        }
        let a = self.play_mut(animation)?;
        if now <= 0.0 {
            return Err(format!("\"{animation}\" has no keys after the start, so it cannot be stretched"));
        }
        keys::stretch(a, seconds / now);
        Ok(())
    }

    // ---- keys

    /// All times at which a row has keys.
    pub fn key_times(&self, animation: &str, row: Row) -> Vec<f32> {
        let Ok(a) = self.play(animation) else { return Vec::new() };
        let rows = row.parts(a).into_iter().filter_map(|(name, _)| at_path(a, &row.path(name))?.as_array());
        let mut times: Vec<f32> = rows.flatten().filter(|k| row.owns(k)).map(keys::time).collect();
        times.sort_by(f32::total_cmp);
        times.dedup_by(|a, b| keys::same(*a, *b));
        times
    }

    /// The values of a key. None when there is no key at this time, or when only x or only y has one.
    pub fn key(&self, animation: &str, row: Row, time: f32) -> Option<Vec<f32>> {
        let a = self.play(animation).ok()?;
        let mut all = Vec::new();
        for (name, form) in row.parts(a) {
            let keys = at_path(a, &row.path(name))?.as_array()?;
            all.extend(form.read(&keys[keys::find(keys, time)?]));
        }
        Some(all)
    }

    /// Adds or changes a key of the rows Rotate, Move, Scale, Shear and Color. `values` as described at `Row`. The ease is
    /// for the way from a new key to the next one. When the new key is the last, it is for the way to it. A key that is
    /// already there keeps its ease.
    pub fn set_key(&mut self, animation: &str, row: Row, time: f32, values: &[f32], ease: Ease) -> Done {
        check_time(time)?;
        check(values)?;
        if let Ease::Curve(handles) = ease {
            check(&handles)?;
        }
        self.need(if matches!(row, Row::Color(_)) { "slots" } else { "bones" }, row.name()).map_err(|e| match row {
            Row::Picture(_) | Row::Event(_) | Row::Order => "Keys of this row have their own function".into(),
            _ => e,
        })?;
        let a = self.play_mut(animation)?;
        if let Row::Color(slot) = row
            && ["rgba2", "rgb2"].iter().any(|r| at_path(a, &["slots", slot, r]).is_some())
        {
            return Err(format!("\"{slot}\" has keys with two colours. Change them in Osteon 2D"));
        }
        let parts = row.parts(a);
        let count: usize = parts.iter().map(|p| p.1.count()).sum();
        if values.len() != count || count == 0 {
            return Err(format!("This row needs {count} values, but there are {}", values.len()));
        }
        let mut at = 0;
        for (name, form) in parts {
            let keys = row_keys(a, row, name);
            keys::set(keys, form, time, &values[at..at + form.count()], ease);
            at += form.count();
        }
        Ok(())
    }

    /// Writes keys so that the bone is as in `pose` at this time, for example after dragging it. Rows that have no keys yet
    /// and would only repeat the setup pose are left out.
    pub fn set_pose_key(&mut self, animation: &str, bone: &str, time: f32, pose: &Local, ease: Ease) -> Done {
        let setup = self.bone(bone).ok_or_else(|| format!("There is no bone \"{bone}\""))?;
        let part = |now: f32, setup: f32| if setup == 0.0 { 1.0 } else { now / setup };
        let mut turn = pose.rotation - setup.rotation;
        // Close to the key before, so that the bone does not turn around once.
        let before = self.key_times(animation, Row::Rotate(bone)).into_iter().rfind(|t| *t < time - 1e-4);
        let near = before.and_then(|t| self.key(animation, Row::Rotate(bone), t)).map_or(0.0, |v| v[0]);
        turn -= ((turn - near) / 360.0).round() * 360.0;
        let rows: [(Row, &[f32], f32); 4] = [
            (Row::Rotate(bone), &[turn], 0.0),
            (Row::Move(bone), &[pose.x - setup.x, pose.y - setup.y], 0.0),
            (Row::Scale(bone), &[part(pose.scale_x, setup.scale_x), part(pose.scale_y, setup.scale_y)], 1.0),
            (Row::Shear(bone), &[pose.shear_x - setup.shear_x, pose.shear_y - setup.shear_y], 0.0),
        ];
        self.play(animation)?;
        for (row, values, normal) in rows {
            if values.iter().any(|v| (v - normal).abs() > 1e-5) || !self.key_times(animation, row).is_empty() {
                self.set_key(animation, row, time, values, ease)?;
            }
        }
        Ok(())
    }

    /// How the value goes on from the key at this time.
    pub fn ease(&self, animation: &str, row: Row, time: f32) -> Option<Ease> {
        let a = self.play(animation).ok()?;
        row.parts(a).into_iter().find_map(|(name, form)| {
            let keys = at_path(a, &row.path(name))?.as_array()?;
            Some(keys::ease_of(keys, keys::find(keys, time)?, form))
        })
    }

    pub fn set_ease(&mut self, animation: &str, row: Row, time: f32, ease: Ease) -> Done {
        if let Ease::Curve(handles) = ease {
            check(&handles)?;
        }
        self.change_keys(animation, row, time, |keys, i, form| keys::set_ease(keys, i, form, ease))
    }

    pub fn remove_key(&mut self, animation: &str, row: Row, time: f32) -> Done {
        self.change_keys(animation, row, time, keys::remove)
    }

    /// Moves a key to another time. A key of the same row that is already there goes away.
    pub fn move_key(&mut self, animation: &str, row: Row, from: f32, to: f32) -> Done {
        check_time(to)?;
        if keys::same(from, to) {
            return Ok(());
        }
        let shared = matches!(row, Row::Event(_));
        self.change_keys(animation, row, from, |keys, i, form| {
            if shared {
                // Other events may be at the same time and must stay.
                let mut key = keys.remove(i);
                keys.retain(|k| !(row.owns(k) && keys::same(keys::time(k), to)));
                keys::put(&mut key, "time", to, 0.0);
                let at = keys.partition_point(|k| keys::time(k) <= to);
                keys.insert(at, key);
            } else {
                keys::shift(keys, i, form, to);
            }
        })
    }

    fn change_keys(&mut self, animation: &str, row: Row, time: f32, mut change: impl FnMut(&mut Vec<Value>, usize, Form)) -> Done {
        let a = self.play_mut(animation)?;
        let mut found = false;
        for (name, form) in row.parts(a) {
            let path = row.path(name);
            if at_path(a, &path).is_none() {
                continue;
            }
            let keys = row_keys(a, row, name);
            if let Some(i) = keys.iter().position(|k| row.owns(k) && keys::same(keys::time(k), time)) {
                found = true;
                change(keys, i, form);
            }
            prune(a, &path);
        }
        if found { Ok(()) } else { Err(format!("There is no key at {time} seconds")) }
    }

    /// From this time on the slot shows this picture. None = nothing.
    pub fn set_picture_key(&mut self, animation: &str, slot: &str, time: f32, picture: Option<&str>) -> Done {
        check_time(time)?;
        self.need("slots", slot)?;
        if let Some(p) = picture.filter(|p| !self.pictures(slot).iter().any(|n| n == p)) {
            return Err(format!("The slot \"{slot}\" has no picture \"{p}\""));
        }
        let keys = row_keys(self.play_mut(animation)?, Row::Picture(slot), "attachment");
        keys::set(keys, Form::Plain, time, &[], Ease::Linear);
        if let Some(i) = keys::find(keys, time) {
            keys[i]["name"] = picture.map_or(Value::Null, Value::from);
        }
        Ok(())
    }

    /// The picture of a key: None = no key, Some(None) = shows nothing.
    pub fn picture_key(&self, animation: &str, slot: &str, time: f32) -> Option<Option<&str>> {
        let keys = at_path(self.play(animation).ok()?, &["slots", slot, "attachment"])?.as_array()?;
        Some(keys[keys::find(keys, time)?].get("name").and_then(Value::as_str))
    }

    /// The event happens at this time. A new name makes a new event.
    pub fn set_event_key(&mut self, animation: &str, event: &str, time: f32) -> Done {
        check_time(time)?;
        if event.trim().is_empty() {
            return Err("The name is empty".into());
        }
        let keys = row_keys(self.play_mut(animation)?, Row::Event(event), "events");
        if !keys.iter().any(|k| is(k, "name", event) && keys::same(keys::time(k), time)) {
            let mut key = keys::new_key(time);
            key["name"] = event.into();
            let at = keys.partition_point(|k| keys::time(k) <= time);
            keys.insert(at, key);
        }
        group_mut(&mut self.root, "events").entry(event).or_insert_with(|| json!({}));
        Ok(())
    }

    /// From this time on the slots are drawn in this order, the first one behind all others. It must have all slots.
    pub fn set_order_key(&mut self, animation: &str, time: f32, order: &[&str]) -> Done {
        check_time(time)?;
        let setup = self.slot_names();
        if order.len() != setup.len() || !setup.iter().all(|s| order.contains(&s.as_str())) {
            return Err("The draw order must have every slot once".into());
        }
        let keys = row_keys(self.play_mut(animation)?, Row::Order, "drawOrder");
        keys::set(keys, Form::Plain, time, &[], Ease::Linear);
        if let Some(i) = keys::find(keys, time) {
            keys[i]["offsets"] = offsets_of(order, &setup);
        }
        Ok(())
    }
}

/// The keys of one row, sorted. Made when it is not there.
fn row_keys<'a>(animation: &'a mut Value, row: Row, name: &str) -> &'a mut Vec<Value> {
    if row == Row::Order {
        swap_key(Some(animation), "draworder", "drawOrder");
    }
    let path = row.path(name);
    let mut j = animation;
    for p in &path[..path.len() - 1] {
        group_mut(j, p);
        j = &mut j[*p];
    }
    let keys = items_mut(j, path[path.len() - 1]);
    keys.sort_by(|a, b| keys::time(a).total_cmp(&keys::time(b)));
    keys
}

/// How far each slot moves away from its place in the setup order.
fn offsets_of(order: &[&str], setup: &[String]) -> Value {
    let moved = setup.iter().enumerate().filter_map(|(i, name)| {
        let offset = order.iter().position(|o| o == name)? as i64 - i as i64;
        (offset != 0).then(|| json!({"slot": name, "offset": offset}))
    });
    moved.collect()
}
