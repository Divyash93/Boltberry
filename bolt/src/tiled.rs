//! Reads maps from Tiled (.tmx) with their tilesets (.tsx).
//!
//! All tiles that a layer uses are put into one picture of its own. So it does not matter from how
//! many tilesets they come, how big they are, or if they are turned: for the game, a layer is one
//! berry with frames.

use boltberry::{Frames, Picture};
use boltberry_script::{Given, Land, LandLayer, LandSheet, Spot, Thing};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

/// The most squares of all layers together.
const MOST: usize = 4_000_000;

/// Tiled keeps in the highest bits of a tile how it is turned.
const FLIP_X: u32 = 1 << 31;
const FLIP_Y: u32 = 1 << 30;
const TURN: u32 = 1 << 29;
const TILE: u32 = (1 << 28) - 1;

/// A map that is ready to be used.
pub struct Tiled {
    pub land: Arc<Land>,
    /// The pictures with tiles. The number of each stands behind the sign | in its name.
    pub sheets: Vec<Arc<Frames>>,
    /// All files that it was read from, seen from the folder of the game.
    pub files: Vec<PathBuf>,
}

/// The file and the number in the name of a picture that was put together here.
pub fn sheet_of(name: &str) -> Option<(&str, usize)> {
    let (file, number) = name.rsplit_once('|')?;
    Some((file, number.parse().ok()?))
}

/// One tag of an XML file.
#[derive(Debug, Default)]
struct Tag {
    name: String,
    values: Vec<(String, String)>,
    inside: Vec<Tag>,
    text: String,
}

fn plain_text(text: &str) -> String {
    if !text.contains('&') {
        return text.into();
    }
    let mut all = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        all.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find(';').unwrap_or(0);
        let sign = match rest.get(1..end).unwrap_or("") {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            word => {
                let number = word.strip_prefix('#').unwrap_or("");
                let number = number.strip_prefix('x').map_or_else(|| number.parse().ok(), |n| u32::from_str_radix(n, 16).ok());
                number.and_then(char::from_u32)
            }
        };
        match sign {
            Some(sign) => {
                all.push(sign);
                rest = &rest[end + 1..];
            }
            None => {
                all.push('&');
                rest = &rest[1..];
            }
        }
    }
    all + rest
}

impl Tag {
    fn read(text: &str) -> Result<Self, String> {
        const BROKEN: &str = "the file is broken";
        let mut open = vec![Self::default()];
        let mut rest = text;
        while let Some(start) = rest.find('<') {
            open.last_mut().unwrap().text += &plain_text(&rest[..start]);
            rest = &rest[start..];
            for (begin, end) in [("<!--", "-->"), ("<?", "?>"), ("<!", ">")] {
                if rest.starts_with(begin) {
                    let end = rest.find(end).ok_or(BROKEN)? + end.len();
                    rest = &rest[end..];
                    break;
                }
            }
            let Some(after) = rest.strip_prefix('<').filter(|r| !r.starts_with(['!', '?'])) else { continue };
            if let Some(after) = after.strip_prefix('/') {
                let end = after.find('>').ok_or(BROKEN)?;
                let done = open.pop().unwrap();
                let outer = open.last_mut().ok_or(BROKEN)?;
                if done.name != after[..end].trim() {
                    return Err(BROKEN.into());
                }
                outer.inside.push(done);
                rest = &after[end + 1..];
                continue;
            }
            let end = after.find(|c: char| c.is_whitespace() || c == '>' || c == '/').ok_or(BROKEN)?;
            let mut tag = Self { name: after[..end].into(), ..Self::default() };
            rest = after[end..].trim_start();
            while !rest.starts_with(['>', '/']) {
                let (name, more) = rest.split_once('=').ok_or(BROKEN)?;
                let more = more.trim_start();
                let sign = more.chars().next().filter(|c| ['"', '\''].contains(c)).ok_or(BROKEN)?;
                let (value, more) = more[1..].split_once(sign).ok_or(BROKEN)?;
                tag.values.push((name.trim().into(), plain_text(value)));
                rest = more.trim_start();
            }
            if let Some(more) = rest.strip_prefix('/') {
                rest = more.trim_start().strip_prefix('>').ok_or(BROKEN)?;
                open.last_mut().unwrap().inside.push(tag);
            } else {
                rest = &rest[1..];
                open.push(tag);
            }
            if open.len() > 200 {
                return Err(BROKEN.into());
            }
        }
        if open.len() != 1 {
            return Err(BROKEN.into());
        }
        open.remove(0).inside.into_iter().next().ok_or_else(|| "it is not a file from Tiled".into())
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.values.iter().find(|v| v.0 == name).map(|v| v.1.as_str())
    }

    fn number(&self, name: &str, usual: f32) -> f32 {
        self.get(name).and_then(|v| v.parse().ok()).filter(|n: &f32| n.is_finite()).unwrap_or(usual)
    }

    fn whole<T: std::str::FromStr>(&self, name: &str) -> Option<T> {
        self.get(name)?.parse().ok()
    }

    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Tag> {
        self.inside.iter().filter(move |t| t.name == name)
    }

    fn one(&self, name: &str) -> Option<&Tag> {
        self.inside.iter().find(|t| t.name == name)
    }

    /// It was called type before, and again after.
    fn class(&self) -> &str {
        self.get("class").or(self.get("type")).unwrap_or("")
    }

    fn hidden(&self) -> bool {
        self.get("visible") == Some("0")
    }

    /// What a person has written down about it.
    fn properties(&self) -> Vec<(String, Given)> {
        let all = self.one("properties").into_iter().flat_map(|p| p.all("property"));
        let one = |p: &Tag| {
            let words = p.get("value").unwrap_or(&p.text);
            let number = || words.parse().ok().map(Given::Number);
            let value = match p.get("type").unwrap_or("string") {
                "int" | "float" => number()?,
                "bool" => Given::Number((words == "true") as u8 as f32),
                "class" | "object" | "list" => return None,
                _ => Given::Words(words.into()),
            };
            Some((p.get("name")?.to_string(), value))
        };
        all.filter_map(one).collect()
    }
}

/// `source` as it stands in this file, seen from the folder of the game.
fn beside(file: &Path, source: &str) -> PathBuf {
    let mut path = file.parent().unwrap_or(Path::new("")).to_path_buf();
    for part in Path::new(source).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if matches!(path.components().next_back(), Some(Component::Normal(_))) => {
                path.pop();
            }
            other => path.push(other),
        }
    }
    path
}

/// `#AARRGGBB` or `#RRGGBB`
fn color(text: &str) -> Option<[u8; 4]> {
    let text = text.trim_start_matches('#');
    let n = u32::from_str_radix(text, 16).ok()?;
    let [a, r, g, b] = n.to_be_bytes();
    match text.len() {
        8 => Some([r, g, b, a]),
        6 => Some([r, g, b, 255]),
        _ => None,
    }
}

struct Set {
    first: u32,
    size: [u32; 2],
    offset: [f32; 2],
    space: u32,
    edge: u32,
    columns: u32,
    /// One picture for all tiles, or none if each has its own.
    picture: Option<PathBuf>,
    clear: Option<[u8; 4]>,
    /// The class and the own picture of single tiles.
    tiles: HashMap<u32, (String, Option<PathBuf>)>,
}

/// Everything that a group gives to the layers in it.
#[derive(Clone, Copy)]
struct Around {
    offset: [f32; 2],
    color: [f32; 4],
    parallax: [f32; 2],
}

impl Around {
    fn with(self, tag: &Tag) -> Self {
        let mut new = self;
        for (i, side) in ["x", "y"].iter().enumerate() {
            new.offset[i] += tag.number(&format!("offset{side}"), 0.0);
            new.parallax[i] *= tag.number(&format!("parallax{side}"), 1.0);
        }
        let tint = tag.get("tintcolor").and_then(color).unwrap_or([255; 4]);
        for (i, part) in tint.into_iter().enumerate() {
            new.color[i] *= part as f32 / 255.0;
        }
        new.color[3] *= tag.number("opacity", 1.0);
        new
    }
}

/// The pictures of all tiles that one layer uses.
#[derive(Default)]
struct Used {
    order: Vec<u32>,
    places: HashMap<u32, usize>,
    /// The biggest one.
    size: [u32; 2],
}

struct Reading<'a> {
    file: PathBuf,
    get: &'a dyn Fn(&Path) -> Result<Vec<u8>, String>,
    files: Vec<PathBuf>,
    mark: DefaultHasher,
    sets: Vec<Set>,
    pictures: HashMap<PathBuf, Picture>,
    square: [f32; 2],
    layers: Vec<LandLayer>,
    sheets: Vec<Arc<Frames>>,
    squares: usize,
    /// How many layers came before the first one with objects.
    objects: Option<usize>,
}

impl Tiled {
    /// `file` is seen from the folder of the game, and `get` reads files from there.
    pub fn read(file: &Path, get: &dyn Fn(&Path) -> Result<Vec<u8>, String>) -> Result<Self, String> {
        let (files, mark, sets, pictures, layers, sheets) = Default::default();
        let mut r = Reading { file: file.into(), get, files, mark, sets, pictures, square: [0.0; 2], layers, sheets, squares: 0, objects: None };
        let map = r.tag(file)?;
        if map.name != "map" {
            return Err("it is not a map from Tiled".into());
        }
        if map.get("orientation").is_some_and(|o| o != "orthogonal") {
            return Err("only maps with straight squares work so far, and not isometric or hexagon ones".into());
        }
        r.square = [map.number("tilewidth", 0.0), map.number("tileheight", 0.0)];
        if r.square.iter().any(|s| !(1.0..=8192.0).contains(s)) {
            return Err("its squares have no size".into());
        }
        for set in map.all("tileset") {
            let first = set.whole("firstgid").unwrap_or(1);
            let set = match set.get("source") {
                None => r.set(set, first, file)?,
                Some(source) => {
                    let path = beside(file, source);
                    let tag = r.tag(&path)?;
                    r.set(&tag, first, &path)?
                }
            };
            r.sets.push(set);
        }
        r.sets.sort_by_key(|s| s.first);
        r.layers(&map, Around { offset: [0.0; 2], color: [1.0; 4], parallax: [1.0; 2] })?;
        // Berries from the script are at 0. What is above the objects in Tiled is in front of them.
        let middle = r.objects.unwrap_or(r.layers.len()) as f32;
        for (i, layer) in r.layers.iter_mut().enumerate() {
            if layer.order.is_nan() {
                let i = i as f32;
                layer.order = if i < middle { i - middle } else { i - middle + r.objects.map_or(1.0, |_| 0.0) };
            }
        }
        let land = Land { tile: r.square[0], layers: r.layers, mark: r.mark.finish() };
        Ok(Self { land: Arc::new(land), sheets: r.sheets, files: r.files })
    }
}

impl Reading<'_> {
    fn bytes(&mut self, path: &Path) -> Result<Vec<u8>, String> {
        let bytes = (self.get)(path)?;
        if !self.files.iter().any(|f| f == path) {
            self.files.push(path.into());
        }
        Ok(bytes)
    }

    fn tag(&mut self, path: &Path) -> Result<Tag, String> {
        let bytes = self.bytes(path)?;
        bytes.hash(&mut self.mark);
        let text = String::from_utf8(bytes).map_err(|_| format!("{} is not a text", path.display()))?;
        Tag::read(text.trim_start_matches('\u{feff}')).map_err(|e| format!("{}: {e}", path.display()))
    }

    fn set(&mut self, tag: &Tag, first: u32, file: &Path) -> Result<Set, String> {
        if tag.name != "tileset" {
            return Err(format!("{} is not a tileset. Save it in Tiled as .tsx", file.display()));
        }
        let number = |name: &str| tag.whole::<u32>(name).unwrap_or(0);
        let picture = |t: &Tag| t.one("image").and_then(|i| i.get("source")).map(|s| beside(file, s));
        let offset = tag.one("tileoffset").map_or([0.0; 2], |t| [t.number("x", 0.0), t.number("y", 0.0)]);
        let tiles = tag.all("tile").filter_map(|t| Some((t.whole("id")?, (t.class().to_string(), picture(t))))).collect();
        let clear = tag.one("image").and_then(|i| i.get("trans")).and_then(color);
        let size = [number("tilewidth"), number("tileheight")];
        if size.contains(&0) {
            return Err(format!("a tileset in {} has no size for its tiles", file.display()));
        }
        Ok(Set { first, size, offset, space: number("spacing"), edge: number("margin"), columns: number("columns"), picture: picture(tag), clear, tiles })
    }

    fn set_of(&self, tile: u32) -> Result<(usize, u32), String> {
        let tile = tile & TILE;
        let i = self.sets.partition_point(|s| s.first <= tile);
        let i = i.checked_sub(1).ok_or("one of its tiles has no tileset")?;
        Ok((i, tile - self.sets[i].first))
    }

    fn picture(&mut self, path: &Path) -> Result<&Picture, String> {
        if !self.pictures.contains_key(path) {
            let bytes = self.bytes(path)?;
            let picture = Picture::from_file(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            self.pictures.insert(path.into(), picture);
        }
        Ok(&self.pictures[path])
    }

    /// Where a tile is: its picture, the left upper corner there, and its size.
    fn find(&mut self, tile: u32) -> Result<(PathBuf, [u32; 2], [u32; 2]), String> {
        let (i, id) = self.set_of(tile)?;
        let set = &self.sets[i];
        if let Some(own) = set.tiles.get(&id).and_then(|t| t.1.clone()) {
            let picture = self.picture(&own)?;
            let size = [picture.width, picture.height];
            return Ok((own, [0, 0], size));
        }
        let missing = || format!("the tile {id} is missing in a tileset");
        let path = set.picture.clone().ok_or_else(missing)?;
        let (size, space, edge, mut columns) = (set.size, set.space, set.edge, set.columns);
        let picture = self.picture(&path)?;
        let step = size.map(|s| s.saturating_add(space));
        if columns == 0 {
            columns = (picture.width.saturating_sub(edge).saturating_add(space) / step[0]).max(1);
        }
        let place = |n: u32, step: u32| n.checked_mul(step).and_then(|n| n.checked_add(edge));
        let corner = place(id % columns, step[0]).zip(place(id / columns, step[1]));
        let (x, y) = corner.filter(|c| c.0.saturating_add(size[0]) <= picture.width && c.1.saturating_add(size[1]) <= picture.height).ok_or_else(missing)?;
        Ok((path, [x, y], size))
    }

    /// The number of a tile in the picture of its layer, and its size.
    fn use_tile(&mut self, used: &mut Used, sizes: &mut HashMap<u32, [u32; 2]>, tile: u32) -> Result<(usize, [u32; 2]), String> {
        if let Some(i) = used.places.get(&tile) {
            return Ok((*i, sizes[&tile]));
        }
        let mut size = self.find(tile)?.2;
        if tile & TURN != 0 {
            size.reverse();
        }
        used.size = [used.size[0].max(size[0]), used.size[1].max(size[1])];
        sizes.insert(tile, size);
        used.order.push(tile);
        used.places.insert(tile, used.order.len() - 1);
        Ok((used.order.len() - 1, size))
    }

    /// Draws all tiles that a layer uses into one picture. Each stands at the left lower corner of its field.
    fn draw(&mut self, used: &Used, name: &str) -> Result<LandSheet, String> {
        let [w, h] = used.size;
        let columns = (used.order.len() as f32).sqrt().ceil() as u32;
        let rows = (used.order.len() as u32).div_ceil(columns);
        if (w as usize * columns as usize).max(h as usize * rows as usize) > 1 << 14 {
            return Err(format!("the tiles of the layer {name} are too big together"));
        }
        let wide = (w * columns) as usize;
        let mut rgba = vec![0; wide * (h * rows) as usize * 4];
        for (i, tile) in used.order.iter().enumerate() {
            let (path, corner, [from_w, from_h]) = self.find(*tile)?;
            let clear = self.sets[self.set_of(*tile)?.0].clear;
            let picture = &self.pictures[&path];
            let turn = tile & TURN != 0;
            let [tile_w, tile_h] = if turn { [from_h, from_w] } else { [from_w, from_h] };
            let to = [i as u32 % columns * w, i as u32 / columns * h + h - tile_h];
            for y in 0..tile_h {
                for x in 0..tile_w {
                    // First it is turned over the corner, and then left and right or up and down change.
                    let (x_, y_) = (if tile & FLIP_X != 0 { tile_w - 1 - x } else { x }, if tile & FLIP_Y != 0 { tile_h - 1 - y } else { y });
                    let (from_x, from_y) = if turn { (y_, x_) } else { (x_, y_) };
                    let from = (((corner[1] + from_y) * picture.width + corner[0] + from_x) * 4) as usize;
                    let pixel = &picture.rgba[from..from + 4];
                    if clear.is_some_and(|c| c[..3] == pixel[..3]) {
                        continue;
                    }
                    let to = ((to[1] + y) as usize * wide + (to[0] + x) as usize) * 4;
                    rgba[to..to + 4].copy_from_slice(pixel);
                }
            }
        }
        let picture = Picture { width: w * columns, height: h * rows, rgba };
        let picture_name = format!("{}|{}", self.file.to_string_lossy().replace('\\', "/"), self.sheets.len());
        self.sheets.push(Arc::new(picture.frames(columns, rows)?));
        Ok(LandSheet { picture: picture_name, frames: [columns, rows], size: [w as f32, h as f32] })
    }

    fn layers(&mut self, tag: &Tag, around: Around) -> Result<(), String> {
        for layer in tag.inside.iter().filter(|t| !t.hidden()) {
            let around = around.with(layer);
            let name = layer.get("name").unwrap_or("").to_string();
            let wrong = |e: String| format!("in the layer {name}: {e}");
            let mut new = LandLayer { order: f32::NAN, parallax: around.parallax, ..LandLayer::default() };
            new.color = around.color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
            for (key, value) in layer.properties() {
                match (key.as_str(), value) {
                    ("layer", Given::Number(n)) => new.order = n,
                    ("solid", Given::Number(1.0)) => new.body = Some("solid"),
                    ("platform", Given::Number(1.0)) => new.body = Some("platform"),
                    _ => {}
                }
            }
            match layer.name.as_str() {
                "group" => {
                    self.layers(layer, around)?;
                    continue;
                }
                "layer" => self.tiles(layer, &mut new, around.offset).map_err(wrong)?,
                "objectgroup" => {
                    self.objects.get_or_insert(self.layers.len());
                    self.things(layer, &mut new, around.offset).map_err(wrong)?;
                }
                "imagelayer" => self.image(layer, &mut new, around.offset).map_err(wrong)?,
                _ => continue,
            }
            new.name = name;
            self.layers.push(new);
        }
        Ok(())
    }

    fn image(&mut self, tag: &Tag, layer: &mut LandLayer, offset: [f32; 2]) -> Result<(), String> {
        let Some(source) = tag.one("image").and_then(|i| i.get("source")) else { return Ok(()) };
        let path = beside(&self.file, source);
        let picture = self.picture(&path)?;
        let size = [picture.width as f32, picture.height as f32];
        let at = [offset[0] + size[0] * 0.5, -offset[1] - size[1] * 0.5];
        layer.sheet = Some(LandSheet { picture: path.to_string_lossy().replace('\\', "/"), frames: [1, 1], size });
        layer.spots.push(Spot { at, square: at, frame: [0.0; 2], class: String::new() });
        Ok(())
    }

    fn tiles(&mut self, tag: &Tag, layer: &mut LandLayer, offset: [f32; 2]) -> Result<(), String> {
        let Some(data) = tag.one("data") else { return Ok(()) };
        let whole = [tag];
        let chunks: Vec<(&Tag, &Tag)> = match data.one("chunk") {
            None => whole.iter().map(|t| (*t, data)).collect(),
            Some(_) => data.all("chunk").map(|c| (c, c)).collect(),
        };
        let (mut used, mut sizes) = (Used::default(), HashMap::new());
        // Column, row, and which tile.
        let mut found = Vec::new();
        for (place, inside) in chunks {
            let size = [place.whole::<u32>("width").unwrap_or(0), place.whole::<u32>("height").unwrap_or(0)].map(|n| n as usize);
            let corner = [place.whole::<i32>("x").unwrap_or(0), place.whole::<i32>("y").unwrap_or(0)];
            let count = size[0].saturating_mul(size[1]);
            self.squares = self.squares.saturating_add(count);
            if self.squares > MOST {
                return Err(format!("this map has more than {MOST} squares"));
            }
            let numbers = numbers(inside, data, count)?;
            if numbers.len() != count {
                return Err(format!("it has {} tiles and not {} x {}", numbers.len(), size[0], size[1]));
            }
            for (i, tile) in numbers.into_iter().enumerate().filter(|t| t.1 & TILE != 0) {
                self.use_tile(&mut used, &mut sizes, tile)?;
                found.push((corner[0] as f32 + (i % size[0]) as f32, corner[1] as f32 + (i / size[0]) as f32, tile));
            }
        }
        if found.is_empty() {
            return Ok(());
        }
        // Tiles with a class belong to other berries. The first one is what the layer looks like in lists.
        let classy = |t: &u32| self.set_of(*t).is_ok_and(|(set, id)| self.sets[set].tiles.get(&id).is_some_and(|t| !t.0.is_empty()));
        used.order.sort_by_cached_key(classy);
        used.places = used.order.iter().enumerate().map(|(i, t)| (*t, i)).collect();
        let sheet = self.draw(&used, tag.get("name").unwrap_or(""))?;
        let (columns, [w, h]) = (sheet.frames[0] as usize, sheet.size);
        let square = self.square;
        for (x, y, tile) in found {
            let (set, id) = self.set_of(tile)?;
            let set = &self.sets[set];
            let i = used.places[&tile];
            let left = offset[0] + x * square[0];
            let low = -(offset[1] + (y + 1.0) * square[1]);
            layer.spots.push(Spot {
                at: [left + set.offset[0] + w * 0.5, low - set.offset[1] + h * 0.5],
                square: [left + square[0] * 0.5, low + square[1] * 0.5],
                frame: [(i % columns) as f32, (i / columns) as f32],
                class: set.tiles.get(&id).map_or(String::new(), |t| t.0.clone()),
            });
        }
        layer.sheet = Some(sheet);
        Ok(())
    }

    fn things(&mut self, tag: &Tag, layer: &mut LandLayer, offset: [f32; 2]) -> Result<(), String> {
        let (mut used, mut sizes) = (Used::default(), HashMap::new());
        let mut frames = Vec::new();
        for object in tag.all("object").filter(|o| !o.hidden()) {
            if object.get("template").is_some() {
                return Err("an object is made from a template. In Tiled, choose it and press \"Detach\"".into());
            }
            let tile: Option<u32> = object.whole("gid").filter(|t| t & TILE != 0);
            let mut size = [object.number("width", 0.0), object.number("height", 0.0)];
            let mut class = object.class().to_string();
            let mut frame = None;
            if let Some(tile) = tile {
                let (i, natural) = self.use_tile(&mut used, &mut sizes, tile)?;
                frame = Some(i);
                size = natural.map(|n| n as f32);
                if class.is_empty() {
                    let (set, id) = self.set_of(tile)?;
                    class = self.sets[set].tiles.get(&id).map_or(String::new(), |t| t.0.clone());
                }
            }
            frames.push(frame);
            // Its middle, seen from the corner that it is turned around. A tile stands on that corner.
            let up = if tile.is_some() { size[1] * 0.5 } else { size[1] * -0.5 };
            let angle = -object.number("rotation", 0.0);
            let (sin, cos) = angle.to_radians().sin_cos();
            let [x, y] = [size[0] * 0.5 * cos - up * sin, size[0] * 0.5 * sin + up * cos];
            layer.things.push(Thing {
                name: object.get("name").unwrap_or("").into(),
                class,
                at: [offset[0] + object.number("x", 0.0) + x, -offset[1] - object.number("y", 0.0) + y],
                angle: if angle == 0.0 { 0.0 } else { angle },
                values: object.properties(),
                frame: None,
            });
        }
        if used.order.is_empty() {
            return Ok(());
        }
        let sheet = self.draw(&used, tag.get("name").unwrap_or(""))?;
        let columns = sheet.frames[0] as usize;
        for (thing, frame) in layer.things.iter_mut().zip(frames) {
            thing.frame = frame.map(|i| [(i % columns) as f32, (i / columns) as f32]);
            if let Some(i) = frame {
                // Smaller ones stand at the left lower corner of their field.
                let own = sizes[&used.order[i]].map(|n| n as f32);
                let more = [(sheet.size[0] - own[0]) * 0.5, (sheet.size[1] - own[1]) * 0.5];
                let (sin, cos) = thing.angle.to_radians().sin_cos();
                thing.at = [thing.at[0] + more[0] * cos - more[1] * sin, thing.at[1] + more[0] * sin + more[1] * cos];
            }
        }
        layer.sheet = Some(sheet);
        Ok(())
    }
}

/// The tiles of one layer or of a part of it. `data` says how they are written.
fn numbers(tag: &Tag, data: &Tag, count: usize) -> Result<Vec<u32>, String> {
    use std::io::Read;
    match data.get("encoding") {
        None => Ok(tag.all("tile").map(|t| t.whole("gid").unwrap_or(0)).collect()),
        Some("csv") => {
            let words = tag.text.split(',').map(str::trim).filter(|w| !w.is_empty());
            words.map(|w| w.parse().map_err(|_| format!("\"{w}\" is not a tile"))).collect()
        }
        Some("base64") => {
            let packed = from_base64(&tag.text).ok_or("its tiles are broken")?;
            let mut bytes = Vec::new();
            let most = count as u64 * 4;
            let read = match data.get("compression").unwrap_or("") {
                "" => {
                    bytes = packed;
                    Ok(0)
                }
                "zlib" => flate2::read::ZlibDecoder::new(&packed[..]).take(most).read_to_end(&mut bytes),
                "gzip" => flate2::read::GzDecoder::new(&packed[..]).take(most).read_to_end(&mut bytes),
                other => return Err(format!("I can not read tiles that are packed with {other}. In Tiled, choose CSV or zlib as the tile layer format of the map")),
            };
            read.map_err(|e| format!("its tiles are broken ({e})"))?;
            Ok(bytes.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect())
        }
        Some(other) => Err(format!("I do not know how its tiles are written: {other}")),
    }
}

fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut all = Vec::with_capacity(text.len() * 3 / 4);
    let (mut bits, mut count) = (0u32, 0);
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let n = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | n as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            all.push((bits >> count) as u8);
        }
    }
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const WHITE: [u8; 4] = [255; 4];

    /// Four tiles of 2 x 2 with an edge of 1 and 1 between them. The first one has four colours.
    fn picture() -> Vec<u8> {
        let mut rgba = vec![9; 7 * 7 * 4];
        let mut put = |x: usize, y: usize, c: [u8; 4]| rgba[(y * 7 + x) * 4..][..4].copy_from_slice(&c);
        for (i, c) in [RED, BLUE, GREEN, WHITE].into_iter().enumerate() {
            put(1 + i % 2, 1 + i / 2, c);
            for (n, corner) in [[4, 1], [1, 4], [4, 4]].into_iter().enumerate() {
                put(corner[0] + i % 2, corner[1] + i / 2, [RED, BLUE, GREEN][n]);
            }
        }
        Picture { width: 7, height: 7, rgba }.to_png().unwrap()
    }

    fn read(map: &str) -> Result<Tiled, String> {
        let set = "<?xml version=\"1.0\"?>\n<!-- a > b --><tileset name=\"a\" tilewidth=\"2\" tileheight=\"2\" spacing=\"1\" margin=\"1\" tilecount=\"4\" columns=\"2\">
            <image source=\"../img/t.png\" width=\"7\" height=\"7\"/><tile id=\"2\" type=\"Coin\"/></tileset>";
        let get = |path: &Path| match path.to_string_lossy().replace('\\', "/").as_str() {
            "maps/a.tmx" => Ok(map.as_bytes().to_vec()),
            "sets/a.tsx" => Ok(set.as_bytes().to_vec()),
            "img/t.png" => Ok(picture()),
            other => Err(format!("there is no file {other}")),
        };
        Tiled::read(Path::new("maps/a.tmx"), &get)
    }

    fn map(inside: &str) -> String {
        format!("<map orientation=\"orthogonal\" tilewidth=\"2\" tileheight=\"2\"><tileset firstgid=\"1\" source=\"../sets/a.tsx\"/>{inside}</map>")
    }

    fn layer(data: &str) -> String {
        map(&format!("<layer id=\"1\" name=\"Ground\" width=\"3\" height=\"2\">{data}</layer>"))
    }

    const CSV: &str = "<data encoding=\"csv\">\n1,0,2147483649,\n0,3,1\n</data>";

    fn pixels(sheet: &Frames, i: usize) -> Vec<[u8; 4]> {
        let [left, top] = [0, 1].map(|s| {
            let all = [sheet.picture.width, sheet.picture.height][s] as f32;
            (sheet.parts[i][s] as f32 / u16::MAX as f32 * all).round() as usize
        });
        let at = |x: usize, y: usize| ((top + y) * sheet.picture.width as usize + left + x) * 4;
        [at(0, 0), at(1, 0), at(0, 1), at(1, 1)].map(|i| sheet.picture.rgba[i..i + 4].try_into().unwrap()).to_vec()
    }

    #[test]
    fn a_layer_becomes_places_and_one_picture() {
        let made = read(&layer(CSV)).unwrap();
        let land = &made.land.layers[0];
        assert_eq!((land.name.as_str(), land.order, land.spots.len()), ("Ground", -1.0, 4));
        assert_eq!(land.spots[0], Spot { at: [1.0, -1.0], square: [1.0, -1.0], frame: [0.0, 0.0], class: String::new() });
        assert_eq!((land.spots[2].at, land.spots[2].class.as_str()), ([3.0, -3.0], "Coin"));
        // The first tile, the same looking left, and the blue one, which is a coin.
        let sheet = &made.sheets[0];
        assert_eq!(land.sheet.as_ref().unwrap().frames, [2, 2]);
        assert_eq!(pixels(sheet, 0), [RED, BLUE, GREEN, WHITE]);
        assert_eq!(pixels(sheet, 1), [BLUE, RED, WHITE, GREEN]);
        assert_eq!(pixels(sheet, 2), [BLUE; 4]);
        let files: Vec<_> = made.files.iter().map(|f| f.to_string_lossy().replace('\\', "/")).collect();
        assert_eq!(files, ["maps/a.tmx", "sets/a.tsx", "img/t.png"]);
    }

    #[test]
    fn tiles_can_be_turned() {
        // Tiled writes a turn of 90 degrees to the right like this: over the corner, then left and right.
        let right = 1 | TURN | FLIP_X;
        let made = read(&layer(&format!("<data encoding=\"csv\">{right},0,0,0,0,0</data>"))).unwrap();
        assert_eq!(pixels(&made.sheets[0], 0), [GREEN, RED, WHITE, BLUE]);
    }

    #[test]
    fn all_ways_to_write_tiles_are_the_same() {
        use std::io::Write;
        let numbers = [1u32, 0, 0x8000_0001, 0, 3, 1];
        let bytes: Vec<u8> = numbers.iter().flat_map(|n| n.to_le_bytes()).collect();
        let in_64 = |bytes: &[u8]| {
            const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let sign = |three: &[u8]| {
                let n = (0..3).fold(0u32, |n, i| n << 8 | *three.get(i).unwrap_or(&0) as u32);
                (0..4).map(|i| if i > three.len() { '=' } else { SIGNS[(n >> (18 - i * 6) & 63) as usize] as char }).collect::<String>()
            };
            bytes.chunks(3).map(sign).collect::<String>()
        };
        let mut zlib = flate2::write::ZlibEncoder::new(Vec::new(), Default::default());
        zlib.write_all(&bytes).unwrap();
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), Default::default());
        gzip.write_all(&bytes).unwrap();
        let tags: String = numbers.iter().map(|n| format!("<tile gid=\"{n}\"/>")).collect();
        let first = read(&layer(CSV)).unwrap().land.layers.clone();
        for data in [
            format!("<data>{tags}</data>"),
            format!("<data encoding=\"base64\">\n  {}\n</data>", in_64(&bytes)),
            format!("<data encoding=\"base64\" compression=\"zlib\">{}</data>", in_64(&zlib.finish().unwrap())),
            format!("<data encoding=\"base64\" compression=\"gzip\">{}</data>", in_64(&gzip.finish().unwrap())),
            "<data encoding=\"csv\"><chunk x=\"0\" y=\"0\" width=\"3\" height=\"1\">1,0,2147483649</chunk><chunk x=\"0\" y=\"1\" width=\"3\" height=\"1\">0,3,1</chunk></data>".into(),
        ] {
            assert_eq!(read(&layer(&data)).unwrap().land.layers, first, "{data}");
        }
        assert!(read(&layer("<data encoding=\"base64\" compression=\"zstd\"></data>")).err().unwrap().contains("zlib"));
        assert!(read(&layer("<data encoding=\"csv\">1,2</data>")).err().unwrap().contains("2 tiles"));
        assert!(read(&layer("<data encoding=\"csv\">9,0,0,0,0,0</data>")).err().unwrap().contains("missing"));
    }

    #[test]
    fn objects_groups_and_order() {
        let small = "<data encoding=\"csv\">1</data>";
        let made = read(&map(&format!(
            "<layer name=\"back\" width=\"1\" height=\"1\" opacity=\"0.5\" parallaxx=\"0.5\"><properties><property name=\"solid\" type=\"bool\" value=\"true\"/></properties>{small}</layer>
             <objectgroup name=\"things\" offsetx=\"10\">
               <object name=\"Player\" x=\"4\" y=\"6\"><properties><property name=\"hp\" type=\"int\" value=\"3\"/><property name=\"says\" value=\"a &lt; b &amp; &#99;\"/></properties><point/></object>
               <object type=\"Door\" x=\"0\" y=\"0\" width=\"4\" height=\"2\" rotation=\"90\"/>
               <object gid=\"3\" x=\"2\" y=\"8\" width=\"2\" height=\"2\"/>
               <object name=\"Hidden\" visible=\"0\" x=\"0\" y=\"0\"/>
             </objectgroup>
             <group offsety=\"4\"><layer name=\"front\" width=\"1\" height=\"1\">{small}</layer><layer name=\"off\" visible=\"0\" width=\"1\" height=\"1\">{small}</layer></group>
             <imagelayer name=\"sky\"><image source=\"../img/t.png\"/></imagelayer>"
        )))
        .unwrap();
        let layers = &made.land.layers;
        let names: Vec<_> = layers.iter().map(|l| (l.name.as_str(), l.order)).collect();
        assert_eq!(names, [("back", -1.0), ("things", 0.0), ("front", 1.0), ("sky", 2.0)]);
        assert_eq!((layers[0].color, layers[0].parallax, layers[0].body), ([255, 255, 255, 128], [0.5, 1.0], Some("solid")));
        assert_eq!(layers[2].spots[0].at, [1.0, -5.0]);
        assert_eq!(layers[3].sheet.as_ref().unwrap().picture, "img/t.png");
        let things = &layers[1].things;
        assert_eq!((things.len(), things[0].at), (3, [14.0, -6.0]));
        assert_eq!(things[0].values, [("hp".into(), Given::Number(3.0)), ("says".into(), Given::Words("a < b & c".into()))]);
        // Turned to the right around its corner: it hangs down to the left of it.
        assert_eq!((things[1].at.map(f32::round), things[1].angle), ([9.0, -2.0], -90.0));
        assert_eq!((things[2].class.as_str(), things[2].at, things[2].frame), ("Coin", [13.0, -7.0], Some([0.0, 0.0])));
    }

    #[test]
    fn broken_files_are_told() {
        assert!(read("hello").is_err() && read("<map").is_err() && read("<map></mop>").is_err() && read("").is_err());
        assert!(read("<map orientation=\"isometric\" tilewidth=\"2\" tileheight=\"2\"></map>").err().unwrap().contains("isometric"));
        assert!(read(&map("").replace("a.tsx", "b.tsx")).err().unwrap().contains("sets/b.tsx"));
        let good = layer(CSV);
        for end in 0..good.len() - 1 {
            assert!(read(&good[..end]).is_err(), "{end}");
        }
    }
}
