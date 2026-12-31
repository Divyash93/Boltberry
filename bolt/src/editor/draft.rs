//! Every change the editor can make to a game, done on the texts of its scripts.
//! Knows nothing about windows, so all of it can be tested.

use super::starters::Starter;
use super::book::Texts;
use super::ready::Ready;
use crate::files::Files;
use boltberry_script::{Part, Scene, check_name, parts, rename};
use std::path::{Path, PathBuf};

type Done = Result<(), String>;

pub struct Draft {
    pub place: PathBuf,
    pub texts: Texts,
    /// The level whose berries are placed and moved. None is the game's `start`.
    pub level: Option<String>,
}

/// Lower case, for file names.
fn file_name(name: &str) -> String {
    name.to_lowercase()
}

impl Draft {
    /// All parts of the game, and the file each is in. None is the `game` part.
    pub fn find(&self, name: Option<&str>) -> Option<(PathBuf, Part)> {
        self.texts.iter().find_map(|(path, text)| {
            let found = parts(text).ok()?.into_iter().find(|p| !p.level && !p.effect && p.name.as_deref() == name)?;
            Some((path.clone(), found))
        })
    }

    /// All levels in the order they are played, and the file each is in.
    fn all_levels(&self) -> Vec<(PathBuf, Part)> {
        let of = |(path, text): (&PathBuf, &String)| {
            let found = parts(text).unwrap_or_default().into_iter().filter(|p| p.level);
            found.map(|p| (path.clone(), p)).collect::<Vec<_>>()
        };
        self.texts.iter().flat_map(of).collect()
    }

    pub fn levels(&self) -> Vec<String> {
        self.all_levels().into_iter().filter_map(|l| l.1.name).collect()
    }

    fn level(&self, name: &str) -> Result<(PathBuf, Part), String> {
        let found = self.all_levels().into_iter().find(|l| l.1.name.as_deref() == Some(name));
        found.ok_or_else(|| format!("There is no level called {name}"))
    }

    /// Says why this can not be the name of a new level. Whole numbers are fine too.
    fn check_level(&self, name: &str) -> Done {
        if !name.parse::<u16>().is_ok_and(|n| n.to_string() == name) {
            check_name(name)?;
        }
        self.check_free(name)
    }

    fn check_free(&self, name: &str) -> Done {
        if self.has_berry(name) {
            return Err(format!("There is already a berry called {name}"));
        }
        if self.levels().iter().any(|l| l == name) {
            return Err(format!("There is already a level called {name}"));
        }
        Ok(())
    }

    pub fn free_level(&self) -> String {
        (self.levels().len() + 1..).map(|n| format!("Level{n}")).find(|n| self.check_level(n).is_ok()).unwrap()
    }

    /// Adds a level after all others. They stay together in one file, because their order in the
    /// scripts is the order in which they are played.
    pub fn new_level(&mut self, name: &str) -> Done {
        self.check_level(name)?;
        let text = format!("level {name}\n");
        match self.all_levels().pop() {
            Some((path, last)) => self.with(&path, |all| last.add_after(all, &text)),
            None => self.add_part("levels", text),
        }
    }

    /// The copy comes right after it.
    pub fn copy_level(&mut self, name: &str, new: &str) -> Done {
        self.check_level(new)?;
        let (path, part) = self.level(name)?;
        self.with(&path, |all| part.add_after(all, &part.copy(all, new)))
    }

    pub fn rename_level(&mut self, old: &str, new: &str) -> Done {
        if old == new {
            return Ok(());
        }
        self.check_level(new)?;
        for text in self.texts.values_mut() {
            *text = Part::rename_level(text, old, new);
        }
        Ok(())
    }

    /// Lets it change places with the level before or after it.
    pub fn move_level(&mut self, name: &str, back: bool) -> Done {
        let all = self.all_levels();
        let i = all.iter().position(|l| l.1.name.as_deref() == Some(name)).ok_or("This level is gone")?;
        let first = if back { i.checked_sub(1) } else { Some(i) };
        let Some([(path_a, a), (path_b, b)]) = first.and_then(|n| all.get(n..n + 2)) else {
            return Err(format!("{name} is already the {} level", if back { "first" } else { "last" }));
        };
        let (text_a, text_b) = (a.block(&self.texts[path_a]), b.block(&self.texts[path_b]));
        // The later one first, so the lines of the other one still fit.
        self.with(path_b, |text| b.replace(text, &text_a))?;
        self.with(path_a, |text| a.replace(text, &text_b))
    }

    pub fn remove_level(&mut self, name: &str) -> Done {
        let (path, part) = self.level(name)?;
        self.with(&path, |text| part.remove(text))?;
        self.drop_empty(&path);
        Ok(())
    }

    fn drop_empty(&mut self, path: &Path) {
        if self.texts.len() > 1 && self.texts[path].trim().is_empty() {
            self.texts.remove(path);
        }
    }

    pub fn part(&mut self, name: Option<&str>) -> Result<(PathBuf, Part), String> {
        if name.is_none() {
            self.need_game()?;
        }
        self.find(name).ok_or_else(|| format!("There is no berry called {}", name.unwrap_or("game")))
    }

    /// Changes the text of a file.
    pub fn with(&mut self, path: &Path, make: impl FnOnce(&str) -> String) -> Done {
        let text = self.texts.get_mut(path).ok_or("This file is gone")?;
        *text = make(text);
        Ok(())
    }

    /// Without a `game` part, the first file gets one.
    fn need_game(&mut self) -> Done {
        if self.find(None).is_none() {
            let (_, text) = self.texts.iter_mut().next().ok_or("This game has no scripts")?;
            let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
            *text = format!("game{end}{end}{}", text.trim_start_matches('\u{feff}'));
        }
        Ok(())
    }

    /// Changes a setting like `color`. None takes the line out.
    pub fn setting(&mut self, part: Option<&str>, name: &str, to: Option<&str>) -> Done {
        let (path, part) = self.part(part)?;
        self.with(&path, |text| match to {
            Some(to) => part.set_setting(text, name, to),
            None => part.unset(text, &[name]),
        })
    }

    /// Puts these berries into a group of the list, or out of all groups.
    pub fn group(&mut self, berries: &[String], to: Option<&str>) -> Done {
        let to = to.map(|t| format!("\"{t}\""));
        berries.iter().try_for_each(|b| self.setting(Some(b), "group", to.as_deref()))
    }

    /// The keys for something that the player does, like `jump` and `space w`. None takes the line out.
    pub fn keys(&mut self, name: &str, to: Option<&str>) -> Done {
        let (path, part) = self.part(None)?;
        let old = part.settings.iter().any(|(n, s)| n == "keys" && s.split_whitespace().next() == Some(name));
        if old {
            self.with(&path, |text| part.drop_settings(text, "keys", |s| s.split_whitespace().next() == Some(name)))?;
        } else if to.is_some() {
            check_name(name)?;
        }
        let Some(to) = to else { return Ok(()) };
        let (path, part) = self.part(None)?;
        self.with(&path, |text| part.add_setting(text, "keys", &format!("{name} {to}")))
    }

    fn effect(&self, name: &str) -> Result<(PathBuf, Part), String> {
        let found = self.texts.iter().find_map(|(path, text)| {
            let found = parts(text).ok()?.into_iter().find(|p| p.effect && p.name.as_deref() == Some(name))?;
            Some((path.clone(), found))
        });
        found.ok_or_else(|| format!("There is no effect called {name}"))
    }

    pub fn new_effect(&mut self, name: &str, settings: &str) -> Done {
        check_name(name)?;
        if self.effect(name).is_ok() {
            return Err(format!("There is already an effect called {name}"));
        }
        self.add_part("effects", format!("effect {name}\n{settings}"))
    }

    /// Changes a setting of an own effect. None takes the line out.
    pub fn effect_setting(&mut self, effect: &str, name: &str, to: Option<&str>) -> Done {
        let (path, part) = self.effect(effect)?;
        self.with(&path, |text| match to {
            Some(to) => part.set_setting(text, name, to),
            None => part.unset(text, &[name]),
        })
    }

    pub fn remove_effect(&mut self, name: &str) -> Done {
        let (path, part) = self.effect(name)?;
        self.with(&path, |text| part.remove(text))?;
        self.drop_empty(&path);
        Ok(())
    }

    /// Changes a value like `speed = 5`. None takes the line out.
    pub fn value(&mut self, part: Option<&str>, name: &str, to: Option<f32>) -> Done {
        let (path, part) = self.part(part)?;
        self.with(&path, |text| match to {
            Some(to) => part.set_value(text, name, to),
            None => part.unset(text, &[name]),
        })
    }

    /// The same for words.
    pub fn words(&mut self, part: Option<&str>, name: &str, to: &str) -> Done {
        let (path, part) = self.part(part)?;
        self.with(&path, |text| part.set_words(text, name, to))
    }

    /// `name`, `name = 5` or `name = "Anna"`.
    pub fn typed_value(&mut self, part: Option<&str>, typed: &str) -> Done {
        let (name, to) = typed.split_once('=').map_or((typed, None), |(n, to)| (n, Some(to.trim())));
        let name = name.trim();
        self.new_value(part, name)?;
        match to {
            None | Some("") => Ok(()),
            Some(to) => match to.parse() {
                Ok(n) => self.value(part, name, Some(n)),
                Err(_) => self.words(part, name, &to.replace('"', "")),
            },
        }
    }

    /// A slider and so on also gets a value of its own, which can be changed to another one.
    pub fn control(&mut self, berry: &str, setting: &str) -> Done {
        for other in ["text", "picture", "bones", "video", "frames", "corners", "skin", "blend", "slider", "switch", "bar", "field", "options", "font"] {
            self.setting(Some(berry), other, None)?;
        }
        if setting != "bar" {
            self.setting(Some(berry), "label", None)?;
        }
        let name = if setting == "field" { "words" } else { "value" };
        let part = self.part(Some(berry))?.1;
        if !part.values.iter().map(|v| &v.0).chain(part.words.iter().map(|w| &w.0)).any(|n| n == name) {
            if setting == "field" { self.words(Some(berry), name, "")? } else { self.value(Some(berry), name, Some(1.0))? }
        }
        let line = match setting {
            "slider" | "bar" => "value 0 to 1",
            "field" => "words \"Write here\"",
            "options" => "value \"Easy\" \"Normal\" \"Hard\"",
            _ => "value",
        };
        self.setting(Some(berry), setting, Some(line))
    }

    pub fn new_dialog(&mut self, name: &str) -> Done {
        check_name(name)?;
        self.check_free(name)?;
        self.add_part(name, format!("dialog {name}\n  say \"Hello! Do you like berries?\" by \"Anna\"\n  choose\n    \"Yes\"\n      say \"Me too!\" by \"Anna\"\n    \"No\"\n      say \"Oh.\" by \"Anna\"\n"))
    }

    pub fn new_value(&mut self, part: Option<&str>, name: &str) -> Done {
        check_name(name)?;
        if self.part(part).is_ok_and(|p| p.1.values.iter().map(|v| &v.0).chain(p.1.words.iter().map(|w| &w.0)).any(|n| n == name)) {
            return Err(format!("\"{name}\" is already there"));
        }
        self.value(part, name, Some(0.0))
    }

    /// The font of a text goes with its words. A label keeps it.
    fn no_text(&mut self, berry: &str) -> Done {
        let text = self.part(Some(berry))?.1.setting("text").is_some();
        if text { self.setting(Some(berry), "font", None) } else { Ok(()) }
    }

    /// Nothing about a camera of its own is left.
    fn no_camera(&mut self, berry: &str) -> Done {
        for other in ["camera", "camera.zoom", "camera.angle", "camera.speed", "camera.room", "camera.ahead", "camera.offset", "camera.fit", "camera.screens", "camera.hides", "camera.shows", "fills"] {
            self.setting(Some(berry), other, None)?;
        }
        Ok(())
    }

    /// Shows what one more camera sees. What it looked like before is gone.
    pub fn camera(&mut self, berry: &str, to: &str) -> Done {
        self.no_text(berry)?;
        for other in [
            "text", "align", "label", "picture", "frames", "corners", "bones", "skin", "blend", "video", "water", "waves", "reflect", "flow", "shader", "relief", "endless",
            "parallax", "stands", "slider", "switch", "bar", "field", "options", "color",
        ] {
            self.setting(Some(berry), other, None)?;
        }
        if self.part(Some(berry))?.1.setting("size").is_none_or(|s| s.split_whitespace().count() < 2) {
            self.setting(Some(berry), "size", Some("240 160"))?;
        }
        self.setting(Some(berry), "camera", Some(to))
    }

    /// Makes it a picture: `ball`, `square`, or a file in quotes.
    pub fn picture(&mut self, berry: &str, to: &str) -> Done {
        self.no_text(berry)?;
        self.no_camera(berry)?;
        self.no_relief_file(berry)?;
        for other in ["text", "align", "bones", "skin", "blend", "video", "water", "waves", "reflect", "flow"] {
            self.setting(Some(berry), other, None)?;
        }
        if !to.starts_with('"') {
            self.setting(Some(berry), "frames", None)?;
        }
        self.setting(Some(berry), "picture", Some(to))
    }

    /// Shows a character with bones or a video. `which` is the name of the setting.
    pub fn moving(&mut self, berry: &str, which: &str, file: &str) -> Done {
        self.no_text(berry)?;
        self.no_camera(berry)?;
        for other in ["text", "align", "picture", "frames", "corners", "bones", "skin", "blend", "video", "relief", "water", "waves", "reflect", "flow"] {
            self.setting(Some(berry), other, None)?;
        }
        self.setting(Some(berry), which, Some(&format!("\"{file}\"")))
    }

    /// Makes it a text.
    pub fn text(&mut self, berry: &str, words: &str) -> Done {
        if words.contains(['"', '\n']) {
            return Err("A text can not have a \" inside".into());
        }
        self.no_camera(berry)?;
        for picture_only in ["picture", "frames", "corners", "bones", "skin", "blend", "video", "relief", "water", "waves", "reflect", "flow"] {
            self.setting(Some(berry), picture_only, None)?;
        }
        let (_, part) = self.part(Some(berry))?;
        if part.setting("size").is_some_and(|s| s.split_whitespace().count() > 1) {
            self.setting(Some(berry), "size", Some("32"))?;
        }
        self.setting(Some(berry), "text", Some(&format!("\"{words}\"")))
    }

    /// Makes it water. What it looked like before is gone.
    pub fn water(&mut self, berry: &str) -> Done {
        for other in [
            "text", "align", "font", "label", "picture", "frames", "corners", "bones", "skin", "blend", "video", "shader", "relief", "stands", "fixed", "clear", "parallax",
            "endless", "color",
        ] {
            self.setting(Some(berry), other, None)?;
        }
        let part = self.part(Some(berry))?.1;
        // A new one is as big as a lake, and in front of who swims in it.
        if part.setting("size").is_none_or(|s| s.split_whitespace().count() < 2) {
            self.setting(Some(berry), "size", Some("480 160"))?;
        }
        if part.setting("layer").is_none() {
            self.setting(Some(berry), "layer", Some("5"))?;
        }
        self.setting(Some(berry), "water", Some(""))
    }

    /// A normal map only fits its own picture. Another one gets a relief out of itself.
    fn no_relief_file(&mut self, berry: &str) -> Done {
        let file = self.part(Some(berry))?.1.setting("relief").is_some_and(|r| r.starts_with('"'));
        if file { self.setting(Some(berry), "relief", Some("")) } else { Ok(()) }
    }

    fn has_berry(&self, name: &str) -> bool {
        self.find(Some(name)).is_some()
    }

    /// Adds a file for a new berry, or adds to the only file.
    fn add_part(&mut self, name: &str, text: String) -> Done {
        if self.place.is_dir() {
            let mut path = self.place.join(file_name(name) + ".berry");
            for n in 2.. {
                if !self.texts.contains_key(&path) && !path.exists() {
                    break;
                }
                path = self.place.join(format!("{}{n}.berry", file_name(name)));
            }
            self.texts.insert(path, text);
            return Ok(());
        }
        let (_, all) = self.texts.iter_mut().next().ok_or("This game has no scripts")?;
        let end = if all.contains("\r\n") { "\r\n" } else { "\n" };
        let gap = if all.ends_with('\n') || all.is_empty() { end.to_string() } else { end.repeat(2) };
        *all += &(gap + &text.replace('\n', end));
        Ok(())
    }

    pub fn new_berry(&mut self, name: &str, settings: &str) -> Done {
        self.new_part("berry", name, settings)
    }

    /// The same for a `piece`.
    pub fn new_part(&mut self, word: &str, name: &str, settings: &str) -> Done {
        check_name(name)?;
        self.check_free(name)?;
        self.add_part(name, format!("{word} {name}\n{settings}"))
    }

    /// A name that is still free, made from this one.
    pub fn free_name(&self, wanted: &str) -> String {
        let mut name: String = wanted.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
        if !name.starts_with(char::is_alphabetic) {
            name = format!("Berry{name}");
        }
        let first = name.chars().next().unwrap();
        name = first.to_uppercase().chain(name.chars().skip(1)).collect();
        let free = |name: &str| check_name(name).is_ok() && self.check_free(name).is_ok();
        if free(&name) {
            return name;
        }
        let base = name.trim_end_matches(char::is_numeric);
        (2..).map(|n| format!("{base}{n}")).find(|n| free(n)).unwrap()
    }

    pub fn copy_berry(&mut self, name: &str, new: &str) -> Done {
        let (path, part) = self.part(Some(name))?;
        let text = part.copy(&self.texts[&path].replace("\r\n", "\n"), new);
        self.add_part(new, text)
    }

    /// Gives a berry another name everywhere. Its file gets the new name too if it had the old one.
    pub fn rename_berry(&mut self, old: &str, new: &str) -> Done {
        if old == new {
            return Ok(());
        }
        check_name(new)?;
        self.check_free(new)?;
        let (path, _) = self.part(Some(old))?;
        for text in self.texts.values_mut() {
            *text = rename(text, old, new);
        }
        let named = path.file_stem().is_some_and(|s| s.to_string_lossy() == file_name(old));
        let to = path.with_file_name(file_name(new) + if path.extension().is_some_and(|e| e == "bolt") { ".bolt" } else { ".berry" });
        if named && self.place.is_dir() && !self.texts.contains_key(&to) && !to.exists() {
            let text = self.texts.remove(&path).unwrap();
            self.texts.insert(to, text);
        }
        Ok(())
    }

    /// Takes a berry out, with all that are placed in the levels and at the start. An empty file
    /// goes too.
    pub fn remove_berry(&mut self, name: &str) -> Done {
        for tile in self.tiles().into_iter().filter(|t| t.berry == name) {
            self.remove_tile(tile.letter)?;
        }
        for level in self.levels().into_iter().map(Some).chain([None]) {
            let Some((path, scene)) = self.scene_of(level.as_deref()) else { continue };
            let all: Vec<usize> = (0..scene.placed.len()).filter(|i| scene.placed[*i].kind == name).collect();
            self.with(&path, |text| scene.remove(text, &all))?;
        }
        let (path, part) = self.part(Some(name))?;
        self.with(&path, |text| part.remove(text))?;
        self.drop_empty(&path);
        Ok(())
    }

    /// Adds something ready made for a berry to do.
    pub fn add_ready(&mut self, berry: &str, ready: &Ready, other: &str) -> Done {
        for (name, value) in ready.shared {
            if !self.part(None)?.1.values.iter().any(|v| v.0 == *name) {
                self.value(None, name, Some(*value))?;
            }
        }
        for (name, value) in ready.values {
            if !self.part(Some(berry))?.1.values.iter().any(|v| v.0 == *name) {
                self.value(Some(berry), name, Some(*value))?;
            }
        }
        if let Some(name) = ready.setting {
            self.put(Some(berry), name, Some(other))?;
        }
        for (name, to) in ready.settings {
            if self.part(Some(berry))?.1.setting(name).is_none() {
                self.put(Some(berry), name, Some(to))?;
            }
        }
        for (part, lines) in [(Some(berry), ready.lines), (None, ready.game)] {
            if !lines.is_empty() {
                let lines = lines.replace("ME", berry).replace("OTHER", other);
                let (path, part) = self.part(part)?;
                self.with(&path, |text| part.add_lines(text, &lines))?;
            }
        }
        Ok(())
    }

    /// The placed berries of the chosen level, and the file they are in.
    pub fn scene(&self) -> Option<(PathBuf, Scene)> {
        self.scene_of(self.level.as_deref())
    }

    /// The same for any level, or without one for the game's `start`.
    pub fn scene_of(&self, level: Option<&str>) -> Option<(PathBuf, Scene)> {
        self.texts.iter().find_map(|(path, text)| Some((path.clone(), Scene::read_level(text, level).ok()??)))
    }

    pub fn change_scene(&mut self, make: impl FnOnce(&Scene, &str) -> String) -> Done {
        let mut found = self.scene();
        if found.is_none() && self.level.is_none() {
            self.need_game()?;
            found = self.scene();
        }
        let (path, scene) = found.ok_or("I can not read what is placed here")?;
        self.with(&path, |text| make(&scene, text))
    }

    pub fn place(&mut self, kind: &str, x: f32, y: f32) -> Done {
        self.change_scene(|scene, text| scene.add(text, kind, x, y))
    }

    pub fn shift(&mut self, all: &[(usize, f32, f32)]) -> Done {
        self.change_scene(|scene, text| scene.shift(text, all))
    }

    /// The answer are the numbers of the new ones.
    pub fn copy(&mut self, all: &[(usize, f32, f32)]) -> Result<Vec<usize>, String> {
        let mut new = Vec::new();
        self.change_scene(|scene, text| {
            let (text, numbers) = scene.copy(text, all);
            new = numbers;
            text
        })?;
        Ok(new)
    }

    /// This berry sticks to another one now, or without one to none. `to` is where that one sees it.
    /// The answer are the new numbers of all.
    pub fn hang(&mut self, i: usize, to: &boltberry::Spot, parent: Option<usize>) -> Result<Vec<usize>, String> {
        let mut new = None;
        self.change_scene(|scene, text| match scene.hang(text, (i, to.at.x, to.at.y), parent) {
            Some((text, numbers)) => {
                new = Some(numbers);
                text
            }
            None => text.into(),
        })?;
        new.ok_or("It can not stick to something that sticks to itself".into())
    }

    pub fn remove(&mut self, all: &[usize]) -> Done {
        self.change_scene(|scene, text| scene.remove(text, all))
    }

    /// A value of only one placed berry. None makes it like all others.
    pub fn own_value(&mut self, i: usize, name: &str, to: Option<f32>) -> Done {
        self.change_scene(|scene, text| scene.set(text, i, name, to))
    }

    /// The same for words.
    pub fn own_words(&mut self, i: usize, name: &str, to: &str) -> Done {
        self.change_scene(|scene, text| scene.set_words(text, i, name, to))
    }

    pub fn music(&mut self, file: Option<&str>) -> Done {
        self.change_scene(|scene, text| scene.set_music(text, file))
    }
}

/// Makes a new game from the files of a starter.
pub fn new_game(folder: &Path, starter: &Starter) -> Result<(), String> {
    let problem = |e: std::io::Error| format!("I can not make {}: {e}", folder.display());
    if !Files::texts(folder)?.is_empty() {
        return Err("There is already a game with this name".into());
    }
    std::fs::create_dir_all(folder).map_err(problem)?;
    let title = folder.file_name().map_or("My game".into(), |n| n.to_string_lossy().replace('"', ""));
    for (name, text) in starter.files {
        std::fs::write(folder.join(name), text.replace("TITLE", &title)).map_err(problem)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::ready::READY;
    use super::super::starters::STARTERS;
    use super::*;
    use crate::files::Album;

    struct Test {
        folder: PathBuf,
        d: Draft,
    }

    impl Drop for Test {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    impl Test {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("boltberry-draft-{}-{name}", std::process::id()));
            new_game(&folder, &STARTERS[1]).unwrap();
            let d = Draft { place: folder.clone(), texts: Files::texts(&folder).unwrap(), level: None };
            Self { folder, d }
        }

        fn check(&self) {
            let mut files = Files::new(&self.d.place, &self.d.texts);
            if let Err(e) = files.load(&mut Album::default()) {
                panic!("{}\n{:#?}", files.explain(&e), self.d.texts);
            }
        }

        fn text(&self, name: &str) -> &str {
            &self.d.texts[&self.folder.join(name)]
        }
    }

    #[test]
    fn a_new_game_works_and_is_never_made_over_another() {
        let t = Test::new("new game");
        t.check();
        assert!(t.text("game.berry").contains("new game"));
        assert!(new_game(&t.folder, &STARTERS[0]).unwrap_err().contains("already"));
    }

    #[test]
    fn everything_ready_made_works() {
        for ready in READY {
            let mut t = Test::new(&format!("ready {}", ready.name.len() * 100 + ready.help.len()));
            t.d.new_berry("Coin", "  size 20\n").unwrap();
            // Twice must work as well.
            for _ in 0..2 {
                t.d.add_ready("Player", ready, "Coin").unwrap();
                t.check();
            }
        }
    }

    #[test]
    fn berries_can_be_made_copied_renamed_and_removed() {
        let mut t = Test::new("berries");
        t.d.new_berry("Coin", "  picture square\n").unwrap();
        assert_eq!(t.text("coin.berry"), "berry Coin\n  picture square\n");
        assert!(t.d.new_berry("Coin", "").is_err() && t.d.new_berry("if", "").is_err());
        assert_eq!((t.d.free_name("coin").as_str(), t.d.free_name("my pic").as_str(), t.d.free_name("7").as_str()), ("Coin2", "My_pic", "Berry7"));
        t.d.copy_berry("Player", "Enemy").unwrap();
        assert!(t.text("enemy.berry").starts_with("berry Enemy\n"));
        t.d.place("Coin", 5.0, 6.0).unwrap();
        t.d.rename_berry("Player", "Hero").unwrap();
        t.check();
        assert!(t.text("hero.berry").starts_with("berry Hero\n") && t.text("game.berry").contains("make Hero at 0, 0"));
        assert!(!t.d.texts.contains_key(&t.folder.join("player.berry")));
        assert!(t.d.rename_berry("Hero", "Coin").is_err());
        t.d.remove_berry("Hero").unwrap();
        t.check();
        assert!(t.text("game.berry").contains("start\n    make Coin at 5, 6\n"));
        assert!(!t.d.texts.contains_key(&t.folder.join("hero.berry")));
    }

    #[test]
    fn levels_are_made_moved_named_copied_and_removed() {
        for windows in [false, true] {
            let mut t = Test::new(if windows { "levels rn" } else { "levels n" });
            t.d.new_level("Cave").unwrap();
            if windows {
                // Lines that Windows programs write.
                t.d.texts.values_mut().for_each(|text| *text = text.replace('\n', "\r\n"));
            }
            t.d.new_level("2").unwrap();
            let name = t.d.free_level();
            assert_eq!(name, "Level3");
            t.d.new_level(&name).unwrap();
            assert_eq!(t.d.levels(), ["Cave", "2", "Level3"]);
            for bad in ["Cave", "2", "02", "2.5", "Player", "if", "a b", ""] {
                assert!(t.d.new_level(bad).is_err(), "{bad}");
            }
            assert_eq!(t.d.free_name("cave"), "Cave2");
            assert!(t.d.new_berry("Cave", "").is_err() && t.d.rename_berry("Player", "Cave").is_err());

            t.d.new_berry("Coin", "").unwrap();
            for (level, x) in [(Some("Cave"), 1.0), (Some("2"), 2.0), (None, 9.0)] {
                t.d.level = level.map(Into::into);
                t.d.place("Coin", x, 0.0).unwrap();
                t.d.place("Player", x, 5.0).unwrap();
                t.d.own_value(1 + level.is_none() as usize, "speed", Some(7.0)).unwrap();
            }
            t.d.music(Some("a.mp3")).unwrap();
            t.d.music(None).unwrap();
            t.check();
            let placed = |t: &Test, level: Option<&str>| -> Vec<(String, f32)> {
                let scene = t.d.scene_of(level).unwrap().1;
                scene.placed.iter().map(|p| (p.kind.clone(), p.values[0].1)).collect()
            };
            assert_eq!(placed(&t, Some("2")), [("Coin".to_string(), 2.0), ("Player".into(), 2.0)]);
            assert_eq!(placed(&t, None).len(), 3);

            t.d.move_level("2", true).unwrap();
            assert_eq!(t.d.levels(), ["2", "Cave", "Level3"]);
            assert!(t.d.move_level("2", true).is_err() && t.d.move_level("Level3", false).is_err());
            t.d.move_level("2", false).unwrap();
            t.d.move_level("2", false).unwrap();
            assert_eq!(t.d.levels(), ["Cave", "Level3", "2"]);
            t.d.copy_level("Cave", "Hole").unwrap();
            assert_eq!(t.d.levels(), ["Cave", "Hole", "Level3", "2"]);
            assert_eq!(placed(&t, Some("Hole")), placed(&t, Some("Cave")));
            t.d.add_ready("Player", &READY[0], "").unwrap();
            let game = t.folder.join("game.berry");
            let start = t.d.texts[&game].clone() + "  every frame\n    if key a\n      go to 2\n";
            t.d.texts.insert(game, start);
            t.d.rename_level("2", "End").unwrap();
            t.check();
            assert!(t.text("game.berry").contains("go to End") && t.text("levels.berry").contains("level End"));
            assert!(t.text("levels.berry").contains("at 1, 5") && placed(&t, Some("End"))[0].1 == 2.0);

            // A berry goes out of every level.
            t.d.rename_berry("Coin", "Gem").unwrap();
            t.d.remove_berry("Gem").unwrap();
            t.check();
            for level in [None, Some("Cave"), Some("Hole"), Some("End")] {
                assert!(placed(&t, level).iter().all(|p| p.0 == "Player"), "{level:?}");
            }
            t.d.rename_level("End", "Cave2").unwrap();
            t.d.remove_level("Cave").unwrap();
            assert_eq!(t.d.levels(), ["Hole", "Level3", "Cave2"]);
            t.check();
            let text = t.text("levels.berry");
            assert_eq!(text.matches("\r\n").count(), if windows { text.matches('\n').count() } else { 0 }, "{text:?}");
            t.d.remove_level("Hole").unwrap();
            t.d.remove_level("Level3").unwrap();
            t.d.remove_level("Cave2").unwrap();
            assert!(!t.d.texts.contains_key(&t.folder.join("levels.berry")));
        }
    }

    #[test]
    fn levels_in_several_files_change_places_too() {
        let mut t = Test::new("spread levels");
        let file = |name: &str| t.folder.join(name);
        let (a, b) = (file("a.berry"), file("b.berry"));
        t.d.texts.insert(a.clone(), "# first\nlevel One\n  make Player at 1, 1\n\nberry X\n".into());
        t.d.texts.insert(b.clone(), "level Two\r\n  make X at 2, 2\r\n".into());
        t.d.move_level("Two", true).unwrap();
        t.check();
        assert_eq!(t.d.levels(), ["Two", "One"]);
        assert_eq!(t.d.texts[&a], "level Two\n  make X at 2, 2\n\nberry X\n");
        assert_eq!(t.d.texts[&b], "# first\r\nlevel One\r\n  make Player at 1, 1\r\n");
        t.d.new_level("Three").unwrap();
        assert_eq!(t.d.texts[&b], "# first\r\nlevel One\r\n  make Player at 1, 1\r\n\r\nlevel Three\r\n");
        t.d.remove_berry("X").unwrap();
        t.check();
        assert_eq!(t.d.texts[&a], "level Two\n\n");
    }

    #[test]
    fn pictures_and_texts_change_into_each_other() {
        let mut t = Test::new("looks");
        t.d.setting(Some("Player"), "size", Some("20 40")).unwrap();
        t.d.text("Player", "Hi {x}").unwrap();
        t.d.setting(Some("Player"), "align", Some("left")).unwrap();
        t.check();
        assert!(t.text("player.berry").contains("size 32") && t.text("player.berry").contains("text \"Hi {x}\""));
        t.d.picture("Player", "square").unwrap();
        t.check();
        assert!(!t.text("player.berry").contains("align"));
        assert!(t.d.text("Player", "a\"b").is_err());
    }

    #[test]
    fn keys_and_small_settings_fit_together() {
        let t = Test::new("small settings");
        let path = t.folder.join("one.berry");
        std::fs::write(&path, "game\n  title \"T\"\n\nberry A\n  picture square\n  corners 4 to 12\n").unwrap();
        let mut d = Draft { place: path.clone(), texts: Files::texts(&path).unwrap(), level: None };
        d.keys("jump", Some("space w")).unwrap();
        d.keys("shoot", Some("x")).unwrap();
        d.keys("jump", Some("up")).unwrap();
        assert!(d.keys("two words", Some("x")).is_err());
        assert!(d.texts[&path].contains("  keys shoot x\n  keys jump up\n"), "{}", d.texts[&path]);
        d.keys("shoot", None).unwrap();
        d.text("A", "Hi").unwrap();
        d.setting(Some("A"), "font", Some("\"a.ttf\"")).unwrap();
        assert!(!d.texts[&path].contains("corners") && !d.texts[&path].contains("shoot"));
        d.picture("A", "ball").unwrap();
        assert!(Files::new(&path, &d.texts).load(&mut Album::default()).is_ok(), "{}", d.texts[&path]);
    }

    #[test]
    fn menus_words_and_dialogs_can_be_made() {
        let mut t = Test::new("menus");
        for (i, control) in ["slider", "switch", "bar", "field", "options"].into_iter().enumerate() {
            let name = format!("Tool{i}");
            t.d.new_berry(&name, "  size 20\n  picture square\n  label \"A\"\n").unwrap();
            t.d.control(&name, control).unwrap();
            t.check();
        }
        // One can become another one, and keeps its value.
        t.d.control("Tool0", "field").unwrap();
        t.d.control("Tool0", "slider").unwrap();
        t.check();
        t.d.typed_value(Some("Tool0"), "town = \"Rome\"").unwrap();
        t.d.typed_value(Some("Tool0"), "far = 2.5").unwrap();
        assert!(t.d.typed_value(Some("Tool0"), "town").is_err());
        t.d.words(Some("Tool0"), "town", "New York").unwrap();
        let part = t.d.part(Some("Tool0")).unwrap().1;
        assert!(part.words.contains(&("town".into(), "New York".into())) && part.values.contains(&("far".into(), 2.5)));
        t.d.place("Tool0", 5.0, 5.0).unwrap();
        let last = t.d.scene_of(None).unwrap().1.placed.len() - 1;
        t.d.own_words(last, "town", "Paris").unwrap();
        assert_eq!(t.d.scene_of(None).unwrap().1.placed[last].words, [("town".into(), "Paris".into())]);
        t.d.camera("Tool2", "Tool0").unwrap();
        t.d.put(Some("Tool2"), "fills", Some("left")).unwrap();
        t.check();
        t.d.picture("Tool2", "square").unwrap();
        t.check();
        t.d.new_dialog("Meeting").unwrap();
        t.check();
        // Everything else still finds its parts.
        t.d.put(Some("Tool1"), "layer", Some("3")).unwrap();
        t.d.remove_value(Some("Tool0"), "town").unwrap();
        assert!(t.d.part(Some("Tool0")).unwrap().1.words.iter().all(|w| w.0 != "town"));
    }

    #[test]
    fn looks_can_become_water_and_back() {
        let t = Test::new("water");
        let path = t.folder.join("one.berry");
        std::fs::write(&path, "game\n  title \"T\"\n\nberry A\n  picture \"a.png\"\n  relief \"a-n.png\"\n  corners 4\n").unwrap();
        let mut d = Draft { place: path.clone(), texts: Files::texts(&path).unwrap(), level: None };
        let good = |d: &Draft| assert!(Files::new(&path, &d.texts).load(&mut Album::default()).is_ok(), "{}", d.texts[&path]);
        d.picture("A", "square").unwrap();
        assert!(d.texts[&path].contains("  relief\n"), "{}", d.texts[&path]);
        good(&d);
        d.water("A").unwrap();
        d.setting(Some("A"), "waves", Some("9")).unwrap();
        assert!(d.texts[&path].contains("  size 480 160\n") && !d.texts[&path].contains("relief"), "{}", d.texts[&path]);
        good(&d);
        d.picture("A", "ball").unwrap();
        assert!(!d.texts[&path].contains("wa"), "{}", d.texts[&path]);
        good(&d);
        d.water("A").unwrap();
        d.text("A", "Hi").unwrap();
        good(&d);
    }

    #[test]
    fn berries_go_into_groups_and_out_again() {
        let mut t = Test::new("groups");
        let before = t.d.texts.clone();
        let name = t.d.texts.values().flat_map(|text| parts(text).unwrap()).find(|p| !p.level && !p.piece && !p.effect && p.name.is_some()).unwrap().name;
        let all = [name.unwrap()];
        t.d.group(&all, Some("Bad ones")).unwrap();
        t.check();
        assert_eq!(t.d.part(Some(&all[0])).unwrap().1.setting("group"), Some("\"Bad ones\""));
        t.d.group(&all, Some("Others")).unwrap();
        assert_eq!(t.d.part(Some(&all[0])).unwrap().1.setting("group"), Some("\"Others\""));
        t.d.group(&all, None).unwrap();
        assert_eq!(t.d.texts, before);
    }

    #[test]
    fn a_game_in_one_file_without_a_game_part_works_too() {
        let t = Test::new("one file");
        let path = t.folder.join("one.berry");
        std::fs::write(&path, "berry A").unwrap();
        let mut d = Draft { place: path.clone(), texts: Files::texts(&path).unwrap(), level: None };
        d.new_berry("B", "  size 5\n").unwrap();
        d.place("B", 1.0, 2.0).unwrap();
        d.setting(None, "title", Some("\"T\"")).unwrap();
        d.new_value(None, "score").unwrap();
        d.rename_berry("A", "C").unwrap();
        d.new_level("L").unwrap();
        d.level = Some("L".into());
        d.place("C", 3.0, 4.0).unwrap();
        let text = "game\n  title \"T\"\n  score = 0\n  start\n    make B at 1, 2\n\nberry C\n\nberry B\n  size 5\n\nlevel L\n  make C at 3, 4\n";
        assert_eq!(d.texts[&path], text);
        assert!(Files::new(&path, &d.texts).load(&mut Album::default()).is_ok());
    }
}
