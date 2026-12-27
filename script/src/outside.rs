//! Pictures and maps from other programs, like Aseprite and Tiled.
//!
//! This crate reads no files. Whoever calls it gives it what is in them, and then the lines with
//! `picture "hero.aseprite"` and `map "cave.tmx"` are turned into what a person could have written.

use crate::check::guess;
use crate::read::{At, Expr, Line, Op, Part, Setting, Token, What, read, rows};
use crate::read::RESERVED;
use crate::{Clip, Error};
use std::collections::HashMap;
use std::sync::Arc;

type Result<T> = std::result::Result<T, Error>;

fn fail<T>(at: At, message: impl Into<String>) -> Result<T> {
    Err(Error { at, message: message.into() })
}

/// Everything from files that the scripts need, by the names that stand in the scripts.
#[derive(Clone, Debug, Default)]
pub struct Outside {
    pub drawings: HashMap<String, Arc<Drawing>>,
    pub lands: HashMap<String, Arc<Land>>,
}

/// What is known about a file from Aseprite.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    /// How its frames are put into one picture: side by side, and lines of them.
    pub frames: [u32; 2],
    pub clips: Vec<Clip>,
    /// The clips are tags that a person has named. Otherwise it is one clip with everything.
    pub named: bool,
}

/// A map from Tiled. All places are seen from its top left corner, and up is more.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Land {
    /// How wide one square is.
    pub tile: f32,
    pub layers: Vec<LandLayer>,
    /// Another number whenever anything in the map is different.
    pub mark: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LandLayer {
    pub name: String,
    /// What is in front of what. Berries without a `layer` are at 0.
    pub order: f32,
    pub color: [u8; 4],
    pub parallax: [f32; 2],
    /// It says itself that it is `solid` or a `platform`.
    pub body: Option<&'static str>,
    pub sheet: Option<LandSheet>,
    pub spots: Vec<Spot>,
    pub things: Vec<Thing>,
}

impl Default for LandLayer {
    fn default() -> Self {
        let (name, body, sheet, spots, things) = Default::default();
        Self { name, order: 0.0, color: [255; 4], parallax: [1.0; 2], body, sheet, spots, things }
    }
}

/// The picture with all tiles of one layer.
#[derive(Clone, Debug, PartialEq)]
pub struct LandSheet {
    pub picture: String,
    pub frames: [u32; 2],
    /// One of them in pixels.
    pub size: [f32; 2],
}

/// One tile.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    /// Its middle, and the middle of its square. They are different for tiles that are bigger than a square.
    pub at: [f32; 2],
    pub square: [f32; 2],
    pub frame: [f32; 2],
    /// Its class in Tiled. If there is such a berry, it stands here.
    pub class: String,
}

/// One object.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    pub name: String,
    pub class: String,
    pub at: [f32; 2],
    pub angle: f32,
    pub values: Vec<(String, Given)>,
    /// The picture it shows, if the object is a tile: which one of the picture of its layer.
    pub frame: Option<[f32; 2]>,
}

/// A value of an object.
#[derive(Clone, Debug, PartialEq)]
pub enum Given {
    Number(f32),
    Words(String),
}

/// Where the berries of a map are, for the editor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub file: String,
    pub size: Option<f32>,
    /// Place in [`crate::Program::maps`].
    pub map: usize,
    /// The kind, its place and angle, and which frame it shows.
    pub things: Vec<(usize, [f32; 3], Option<[f32; 2]>)>,
}

/// A map in the tree of a script, after [`expand`].
#[derive(Clone, Debug)]
pub struct Spread {
    pub place: [Expr; 2],
    pub file: String,
    pub size: Option<f32>,
    /// Name, whether a frame of its picture is chosen, and x, y, frame and row of each.
    pub groups: Vec<(String, bool, Vec<[f32; 4]>)>,
    pub things: Vec<(String, [f32; 3], Option<[f32; 2]>)>,
}

fn ends(name: &str, all: &[&str]) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| all.iter().any(|a| e.eq_ignore_ascii_case(a)))
}

/// Is this a file from Aseprite?
pub fn is_drawing(name: &str) -> bool {
    ends(name, &["aseprite", "ase"])
}

/// Is this a map from Tiled?
pub fn is_land(name: &str) -> bool {
    ends(name, &["tmx"])
}

/// All drawings and maps that these scripts name, and where. Mistakes are told later by the compiler.
pub fn asks(files: &[impl AsRef<str>]) -> Vec<(At, String)> {
    let mut all: Vec<(At, String)> = Vec::new();
    for (i, text) in files.iter().enumerate() {
        let text = text.as_ref();
        if ![".ase", ".ASE", ".Ase", "map"].iter().any(|word| text.contains(word)) {
            continue;
        }
        for row in rows(i, text).unwrap_or_default() {
            let [Token::Name(word), Token::Text(name), ..] = &row.tokens[..] else { continue };
            let wanted = match word.as_str() {
                "picture" => is_drawing(name),
                "map" => true,
                _ => false,
            };
            if wanted && all.iter().all(|a| a.1 != *name) {
                all.push((row.at, name.clone()));
            }
        }
    }
    all
}

/// The same name, whatever signs and big letters it is written with.
fn alike(a: &str, b: &str) -> bool {
    let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    !plain(a).is_empty() && plain(a) == plain(b)
}

/// Makes the name of a layer into one for a berry: `far trees` is FarTrees.
fn berry_name(layer: &str) -> String {
    let words = layer.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    let mut name = String::new();
    for word in words {
        let mut letters = word.chars();
        name.extend(letters.next().into_iter().flat_map(char::to_uppercase));
        name.push_str(letters.as_str());
    }
    if !name.starts_with(char::is_alphabetic) || RESERVED.contains(&name.as_str()) {
        name.insert_str(0, "Layer");
    }
    name
}

/// Puts everything from outside into the parts of a game.
pub(crate) fn expand(parts: &mut Vec<Part>, outside: &Outside) -> Result<()> {
    for part in parts.iter_mut().filter(|p| p.name.is_some() && !p.level && !p.effect) {
        put_drawing(part, outside);
    }
    let mut work = Work { outside, berries: Vec::new(), pieces: Vec::new(), made: Vec::new() };
    let named = |p: &&mut Part| p.name.is_some() && !p.level && !p.effect && !p.piece && p.dialog.is_none() && p.language.is_none();
    // The berries are away while the lines that need them are changed.
    let is: Vec<bool> = parts.iter_mut().map(|p| named(&p)).collect();
    if !parts.iter().any(|p| p.blocks.iter().any(|b| has_map(&b.2))) {
        return Ok(());
    }
    work.pieces = parts.iter().filter(|p| p.piece).cloned().collect();
    work.berries = parts.iter().zip(&is).filter(|p| *p.1).map(|p| p.0.clone()).collect();
    let taken: Vec<String> = parts.iter().filter_map(|p| p.name.clone()).collect();
    for part in parts.iter_mut() {
        let mut marks = String::new();
        for (_, _, lines) in &mut part.blocks {
            work.lines(lines, &taken, &mut marks)?;
        }
        part.start += &marks;
    }
    let mut berries = work.berries.into_iter();
    for (part, is) in parts.iter_mut().zip(is) {
        if is {
            // Only the settings can be new.
            part.settings = berries.next().expect("there are as many").settings;
        }
    }
    parts.extend(work.made.into_iter().map(|m| m.1));
    Ok(())
}

fn has_map(lines: &[Line]) -> bool {
    lines.iter().any(|l| match &l.what {
        What::Land(..) => true,
        What::If(_, a, b) => has_map(a) || has_map(b),
        What::Repeat(_, a) | What::Each(_, _, _, a) => has_map(a),
        _ => false,
    })
}

/// Gives a berry the frames and animations of its drawing.
fn put_drawing(part: &mut Part, outside: &Outside) {
    let file = part.settings.iter().find_map(|(at, name, s)| match s {
        Setting::Text(file) if name == "picture" => Some((*at, outside.drawings.get(file)?.clone())),
        _ => None,
    });
    let Some((at, drawing)) = file else { return };
    // The file knows it better.
    part.settings.retain(|s| s.1 != "frames");
    if drawing.frames == [1, 1] {
        return;
    }
    part.settings.push((at, "frames".into(), Setting::Numbers(drawing.frames.map(|n| n as f32).to_vec())));
    let own: Vec<String> = part.settings.iter().filter_map(|s| if let Setting::Clip(c) = &s.2 { Some(c.name.clone()) } else { None }).collect();
    if !drawing.named && !own.is_empty() {
        return;
    }
    for clip in drawing.clips.iter().filter(|c| !own.contains(&c.name)) {
        part.settings.push((at, "clip".into(), Setting::Clip(clip.clone())));
    }
}

struct Work<'a> {
    outside: &'a Outside,
    /// Those that a person has written.
    berries: Vec<Part>,
    pieces: Vec<Part>,
    /// Those that show a layer for which there is no berry, with the text they are made of.
    made: Vec<(String, Part)>,
}

impl Work<'_> {
    fn lines(&mut self, lines: &mut Vec<Line>, taken: &[String], marks: &mut String) -> Result<()> {
        if !has_map(lines) {
            return Ok(());
        }
        let mut new = Vec::with_capacity(lines.len());
        for mut line in lines.drain(..) {
            match &mut line.what {
                What::If(_, a, b) => {
                    self.lines(a, taken, marks)?;
                    self.lines(b, taken, marks)?;
                }
                What::Repeat(_, a) | What::Each(_, _, _, a) => self.lines(a, taken, marks)?,
                What::Land(file, size, place) => {
                    let Some(land) = self.outside.lands.get(file).cloned() else {
                        return fail(line.at, format!("I can not find the map {file}"));
                    };
                    *marks += &format!(" {:x}", land.mark);
                    self.land(line.at, file, *size, place, &land, taken, &mut new)?;
                    continue;
                }
                _ => {}
            }
            new.push(line);
        }
        *lines = new;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn land(&mut self, at: At, file: &str, size: Option<f32>, place: &[Expr; 2], land: &Land, taken: &[String], new: &mut Vec<Line>) -> Result<()> {
        let big = size.map_or(1.0, |s| s / land.tile);
        let mut spread = Spread { place: place.clone(), file: file.into(), size, groups: Vec::new(), things: Vec::new() };
        let mut makes = Vec::new();
        for layer in &land.layers {
            // Tiles with a class are that berry, all others are the berry of the layer.
            let mut mine: Vec<&Spot> = Vec::new();
            for spot in &layer.spots {
                match self.berries.iter().position(|b| !spot.class.is_empty() && b.name.as_ref() == Some(&spot.class)) {
                    None => mine.push(spot),
                    Some(i) => {
                        let shows = self.dress(i, layer, big, at);
                        spread.add(&spot.class, shows, spot, big);
                    }
                }
            }
            if !mine.is_empty() {
                let own = self.berries.iter().position(|b| b.name.as_deref().is_some_and(|n| alike(n, &layer.name)));
                let (name, shows) = match own {
                    Some(i) => {
                        let shows = self.dress(i, layer, big, at);
                        (self.berries[i].name.clone().unwrap(), shows)
                    }
                    None => (self.scenery(at, layer, big, taken)?, true),
                };
                for spot in mine {
                    spread.add(&name, shows, spot, big);
                }
            }
            for thing in &layer.things {
                let word = if thing.class.is_empty() { &thing.name } else { &thing.class };
                let berry = self.berries.iter().position(|b| b.name.as_ref() == Some(word));
                let (name, shows) = match berry {
                    Some(i) => {
                        let shows = thing.frame.is_some() && self.dress(i, layer, big, at);
                        (word.clone(), shows)
                    }
                    None if thing.frame.is_some() => (self.scenery(at, layer, big, taken)?, true),
                    // Just a note in the map.
                    None if thing.class.is_empty() => continue,
                    None => {
                        let hint = guess(word, self.berries.iter().filter_map(|b| b.name.as_deref()));
                        return fail(at, format!("The map {file} has an object with the class \"{word}\", but there is no berry called \"{word}\"{hint}"));
                    }
                };
                let [x, y] = thing.at.map(|n| n * big);
                let plus = |i: usize, n: f32| Expr::Op(Op::Add, place[i].clone().into(), Expr::Number(n).into());
                let mut values = vec![(at, "x".to_string(), plus(0, x)), (at, "y".into(), plus(1, y))];
                if thing.angle != 0.0 {
                    values.push((at, "angle".into(), Expr::Number(thing.angle)));
                }
                let many = layer.sheet.as_ref().is_some_and(|s| s.frames != [1, 1]);
                let frame = thing.frame.filter(|_| shows && many);
                spread.things.push((name.clone(), [x, y, thing.angle], frame));
                if let Some([frame, row]) = frame {
                    for (name, n) in [("frame", frame), ("row", row), ("animate", 0.0)] {
                        values.push((at, name.into(), Expr::Number(n)));
                    }
                }
                // What stands on a decoration means nothing to it.
                for (value, given) in thing.values.iter().filter(|_| berry.is_some()) {
                    if values.iter().any(|v| v.1 == *value) {
                        continue;
                    }
                    let given = match given {
                        Given::Number(n) => Expr::Number(*n),
                        Given::Words(words) => Expr::Text(words.clone()),
                    };
                    values.push((at, value.clone(), given));
                }
                makes.push(Line { at, what: What::Make(name, values) });
            }
        }
        new.push(Line { at, what: What::Spread(spread.into()) });
        new.append(&mut makes);
        Ok(())
    }

    /// Gives a berry the picture of a layer, if it does not say itself how it looks. True if it
    /// shows the tiles of this layer.
    fn dress(&mut self, i: usize, layer: &LandLayer, big: f32, at: At) -> bool {
        let Some(sheet) = &layer.sheet else { return false };
        let pieces = &self.pieces;
        let has = |settings: &[(At, String, Setting)], names: &[&str]| has(settings, pieces, names, 0);
        let settings = &mut self.berries[i].settings;
        if let Some((_, _, Setting::Text(file))) = settings.iter().find(|s| s.1 == "picture") {
            return *file == sheet.picture;
        }
        if has(settings, &["picture", "text", "bones", "video", "light", "water", "slider", "switch", "bar", "field", "round"]) {
            return false;
        }
        for (name, setting) in looks(layer, sheet, big) {
            if !has(settings, &[name]) && !(["solid", "platform"].contains(&name) && has(settings, &["solid", "platform", "physics"])) {
                settings.push((at, name.into(), setting));
            }
        }
        true
    }

    /// The berry that shows a layer for which nobody has written one.
    fn scenery(&mut self, at: At, layer: &LandLayer, big: f32, taken: &[String]) -> Result<String> {
        let base = berry_name(&layer.name);
        let Some(sheet) = &layer.sheet else { return fail(at, "A layer of this map has no picture") };
        let settings = looks(layer, sheet, big);
        let same = format!("{base} {settings:?}");
        if let Some((_, part)) = self.made.iter().find(|m| m.0 == same) {
            return Ok(part.name.clone().unwrap());
        }
        let free = |name: &String| !taken.contains(name) && self.made.iter().all(|m| m.1.name.as_ref() != Some(name));
        let name = [base.clone()].into_iter().chain((2..).map(|i| format!("{base}{i}"))).find(free).expect("some number is free");
        let mut part = read(usize::MAX, &format!("berry {name}\n"))?.remove(0);
        part.settings = settings.into_iter().map(|(name, setting)| (at, name.into(), setting)).collect();
        self.made.push((same, part));
        Ok(name)
    }
}

/// Does a berry say one of these, itself or with a piece?
fn has(settings: &[(At, String, Setting)], pieces: &[Part], names: &[&str], deep: usize) -> bool {
    let piece = |s: &Setting| match s {
        Setting::Words(w) if deep < 20 => pieces.iter().any(|p| p.name.as_ref() == w.first() && has(&p.settings, pieces, names, deep + 1)),
        _ => false,
    };
    settings.iter().any(|s| names.contains(&s.1.as_str()) || s.1 == "use" && piece(&s.2))
}

fn looks(layer: &LandLayer, sheet: &LandSheet, big: f32) -> Vec<(&'static str, Setting)> {
    let mut all = vec![
        ("picture", Setting::Text(sheet.picture.clone())),
        ("size", Setting::Numbers(sheet.size.map(|s| s * big).to_vec())),
        ("layer", Setting::Numbers(vec![layer.order])),
    ];
    if sheet.frames != [1, 1] {
        all.push(("frames", Setting::Numbers(sheet.frames.map(|n| n as f32).to_vec())));
    }
    if layer.color != [255; 4] {
        all.push(("color", Setting::Numbers(layer.color.map(f32::from).to_vec())));
    }
    if layer.parallax != [1.0; 2] {
        all.push(("parallax", Setting::Numbers(layer.parallax.to_vec())));
    }
    if let Some(body) = layer.body {
        all.push((body, Setting::Words(Vec::new())));
    }
    all
}

impl Spread {
    fn add(&mut self, name: &str, shows: bool, spot: &Spot, big: f32) {
        let at = if shows { spot.at } else { spot.square };
        let new = [at[0] * big, at[1] * big, spot.frame[0], spot.frame[1]];
        match self.groups.iter_mut().find(|g| g.0 == name && g.1 == shows) {
            Some(group) => group.2.push(new),
            None => self.groups.push((name.into(), shows, vec![new])),
        }
    }
}
