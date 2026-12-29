//! What opens at the bottom of the scene: the files of the game, mistakes, and animations.

use std::sync::mpsc::channel;

use super::home::{Media, kind_of};
use super::list::fits;
use super::panel::ROW;
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tab {
    Files,
    Mistakes,
    Moves,
    States,
}

pub const TABS: [(Tab, Sign, &str, &str); 4] = [
    (Tab::Files, Sign::Folder, "Files", "Pictures, sounds and characters of this game. Drag them into the scene"),
    (Tab::Mistakes, Sign::Bolt, "Mistakes", "What is wrong in the script, and why the game stopped"),
    (Tab::Moves, Sign::Video, "Animation", "The animations of the chosen berry"),
    (Tab::States, Sign::Machine, "States", "What the chosen berry can do, like stand, walk and jump, and when it changes"),
];

/// A file on its way into the scene.
pub struct Carry {
    file: String,
    from: Vec2,
    moved: bool,
}

const TILE: Vec2 = Vec2::new(78.0, 66.0);
/// The most runtime problems that are kept.
const MOST: usize = 20;

/// Which picture of a clip is shown at this time.
fn frame_at(frames: &[u32], speed: f32, time: f32) -> Option<u32> {
    let i = (time * speed.max(0.0)) as usize % frames.len().max(1);
    frames.get(i).copied()
}

impl Editor {
    /// What is open at the bottom. A new mistake shows itself.
    fn low_tab(&self) -> Option<Tab> {
        if self.broken.is_some() && !self.mistake_seen { Some(Tab::Mistakes) } else { self.desk.tab }
    }

    /// How high it is. 0 while nothing is open.
    pub(super) fn low(&self) -> f32 {
        if self.alone && self.broken.is_none() || self.low_tab().is_none() {
            return 0.0;
        }
        self.desk.low.min((self.ui.size.y - TOP - BAR) * 0.6)
    }

    /// The words in the line at the bottom that open it. Gives back where they end.
    pub(super) fn low_tabs(&mut self) -> f32 {
        if self.broken.is_none() {
            self.mistake_seen = false;
        }
        let now = self.low_tab().filter(|_| self.low() > 0.0);
        let count = self.broken.is_some() as usize + self.problems.len();
        let mut x = 5.0;
        for (tab, sign, name, help) in TABS {
            let name = if tab == Tab::Mistakes && count > 0 { format!("{name} {count}") } else { name.to_string() };
            let r = Rect::new(x, self.ui.size.y - BAR + 2.0, self.ui.width(&name, SMALL) + signs::BIG + 15.0, BAR - 4.0);
            x = r.end().x + 2.0;
            if self.ui.over(r) {
                self.hint = help.into();
            }
            if tab == Tab::Mistakes && count > 0 {
                self.ui.round(r, RED, ROUND);
            }
            if self.ui.sign_button(r, Some(sign), &name, if now == Some(tab) { Style::On } else { Style::Ghost }) {
                self.mistake_seen = true;
                self.desk.tab = (now != Some(tab)).then_some(tab);
                if self.desk.tab == Some(Tab::States) {
                    self.open_states();
                }
                self.alone = false;
                self.desk.save();
            }
        }
        x
    }

    /// Remembers why the game stopped.
    pub(super) fn add_problem(&mut self, problem: &str) {
        self.problems.retain(|p| p != problem);
        self.problems.insert(0, problem.trim().into());
        self.problems.truncate(MOST);
        self.desk.tab = Some(Tab::Mistakes);
    }

    pub(super) fn drawer(&mut self, engine: &mut Engine) {
        self.take_chosen_files(engine);
        let (low, size) = (self.low(), self.ui.size);
        if low > 0.0 {
            let r = Rect::new(self.side(), size.y - BAR - low, (size.x - self.side() - self.wide()).max(40.0), low);
            self.ui.rect(r, PANEL);
            self.ui.rect(Rect::new(r.at.x, r.at.y, r.size.x, 1.0), LINE);
            let inside = Rect::new(r.at.x + 8.0, r.at.y + 6.0, r.size.x - 14.0, r.size.y - 7.0);
            match self.low_tab() {
                Some(Tab::Files) => self.files_part(inside),
                Some(Tab::Mistakes) => self.mistakes_part(inside),
                Some(Tab::Moves) => self.moves_part(inside),
                Some(Tab::States) => self.states_part(inside),
                None => {}
            }
        }
        self.carry_file();
    }

    // ---- files

    fn files_part(&mut self, r: Rect) {
        let add = Rect::new(r.at.x, r.at.y, 78.0, ROW);
        if self.ui.over(add) {
            self.hint = "Copies pictures, sounds, videos or characters into this game. You can also drop them into this window".into();
        }
        if self.ui.sign_button(add, Some(Sign::Plus), "Add files", Style::Plain) && self.picks.is_none() {
            let (give, take) = channel();
            self.picks = Some(take);
            std::thread::spawn(move || {
                let files = rfd::FileDialog::new().set_title("Files for your game").add_filter(
                    "Pictures, maps, sounds, videos, characters",
                    &["png", "aseprite", "ase", "tmx", "wav", "mp3", "ogg", "mp4", "m4v", "mov", "wmv", "avi", "ost", "osteon", "json", "wgsl", "ttf", "otf"],
                );
                let _ = give.send(files.pick_files().unwrap_or_default());
            });
        }
        let find = self.find_file.clone();
        let field = Rect::new(add.end().x + 5.0, r.at.y, 130.0, ROW);
        if let Some(typed) = self.ui.field("find file", field, &find, false) {
            self.find_file = typed.text;
        } else if find.is_empty() && self.ui.focus.as_deref() != Some("find file") {
            self.ui.sign(Sign::Search, field.at.x + 10.0, field.middle().y, true, FAINT);
            self.ui.text("Find", field.at.x + 18.0, field.middle().y, SMALL, FAINT, Align::Left);
        }
        let folder = Rect::new(r.end().x - 92.0, r.at.y, 88.0, ROW);
        if self.ui.sign_button(folder, Some(Sign::Folder), "Open folder", Style::Ghost) {
            self.later(|e, _| e.open_folder());
        }

        let list = Rect::new(r.at.x, r.at.y + ROW + 5.0, r.size.x, r.size.y - ROW - 5.0);
        let files: Vec<String> = self.media.iter().filter(|m| fits(m, &find)).cloned().collect();
        if files.is_empty() {
            let words = if self.media.is_empty() { "No files yet. Drop pictures and sounds into this window" } else { "Nothing has this name" };
            self.ui.text(words, list.middle().x, list.middle().y, SMALL, DIM, Align::Center);
            return;
        }
        let across = ((list.size.x / TILE.x) as usize).max(1);
        let down = self.ui.scroll("low files", list, files.len().div_ceil(across) as f32 * TILE.y);
        self.ui.only_in(list);
        for (i, file) in files.iter().enumerate() {
            let at = list.at + TILE * Vec2::new((i % across) as f32, (i / across) as f32) - Vec2::new(0.0, down);
            self.file_tile(Rect { at, size: TILE - 5.0 }, file);
        }
        self.ui.free();
    }

    fn file_tile(&mut self, r: Rect, file: &str) {
        let kind = kind_of(file);
        let over = self.ui.over(r);
        let heard = self.listens && self.heard == file;
        self.ui.framed(r, if over { BUTTON } else { DEEP }, if heard { LEMON_SOFT } else { LINE });
        let inner = Rect::new(r.at.x + 5.0, r.at.y + 5.0, r.size.x - 10.0, r.size.y - 22.0);
        match (kind, self.thumbs.get(file).and_then(|t| t.icon)) {
            (Media::Picture, Some(icon)) => self.ui.icon(inner, icon, [255; 4]),
            _ => {
                let sign = match kind {
                    Media::Sound if heard => Sign::Stop,
                    Media::Sound if over => Sign::Play,
                    Media::Sound => Sign::Music,
                    Media::Bones => Sign::Bones,
                    Media::Video => Sign::Video,
                    Media::Font => Sign::File,
                    Media::Map => Sign::Tiles,
                    Media::Picture => Sign::Scene,
                };
                self.ui.sign(sign, inner.middle().x, inner.middle().y, false, if heard { LEMON } else { DIM });
            }
        }
        let name = file.rsplit('/').next().unwrap_or(file);
        let name = self.ui.fit(name, TINY, r.size.x - 6.0);
        self.ui.text(&name, r.middle().x, r.end().y - 9.0, TINY, if over { TEXT } else { DIM }, Align::Center);
        if over {
            self.hint = match kind {
                Media::Sound => format!("{file}: click to listen. Drag it into the scene to play it from the start"),
                Media::Font => format!("{file}: letters. Choose it for a text, or for all texts in \"Project settings\""),
                Media::Map => format!("{file}: a map from Tiled. Drag it into the scene: its top left corner comes there"),
                _ => format!("{file}: drag it into the scene to make a berry"),
            };
        }
        if self.ui.take_pressed(r) {
            self.ui.leave_field();
            self.carry = Some(Carry { file: file.into(), from: self.ui.mouse, moved: false });
        }
    }

    /// Moves a file that is held with the mouse, and lets it go in the scene.
    fn carry_file(&mut self) {
        let Some(mut carry) = self.carry.take() else { return };
        let mouse = self.ui.mouse;
        carry.moved |= mouse.distance(carry.from) > 5.0;
        let sound = kind_of(&carry.file) == Media::Sound;
        let inside = self.work_area().has(mouse) && self.broken.is_none();
        if self.ui.down {
            if carry.moved {
                self.ui.pointer = if inside { Pointer::Copy } else { Pointer::Grabbing };
                self.hint = match (inside, sound) {
                    (true, true) => "Let go: this plays when the game starts".into(),
                    (true, false) if kind_of(&carry.file) == Media::Map => "Let go: the top left corner of the map comes here".into(),
                    (true, false) => "Let go: a berry with this comes here".into(),
                    _ => "Drag it into the scene".into(),
                };
                let ghost = Rect { at: mouse + Vec2::new(4.0, 6.0), size: Vec2::splat(34.0) };
                match self.thumbs.get(&carry.file).and_then(|t| t.icon) {
                    Some(icon) => self.ui.icon(ghost, icon, [255, 255, 255, 200]),
                    None => self.ui.sign(if sound { Sign::Music } else { Sign::File }, ghost.middle().x, ghost.middle().y, false, LEMON),
                }
            }
            self.carry = Some(carry);
            return;
        }
        let file = carry.file;
        if kind_of(&file) == Media::Font {
            self.message = "Choose this font for a text on the right side, or for all texts in \"Project settings\"".into();
            return;
        }
        match (carry.moved, sound) {
            (false, true) => self.later(move |e, g| e.listen(g, &file)),
            (false, false) => self.message = "Drag it into the scene to make a berry with it".into(),
            (true, _) if !inside => {}
            (true, true) => {
                let when = if self.level.is_some() { "this level" } else { "the game" };
                self.change("", format!("{file} plays when {when} starts"), move |d| d.music(Some(&file)));
            }
            (true, false) => {
                let point = self.eye().world(mouse * self.ui.scale);
                let step = if self.snap() > 0.0 { self.snap() } else { 1.0 };
                let point = (point / step).round() * step + 0.0;
                self.later(move |e, g| e.drop_file(g, &file, point));
            }
        }
    }

    /// Puts a map from Tiled into the level. Its top left corner comes to this place.
    pub(super) fn drop_land(&mut self, engine: &mut Engine, file: &str, at: Vec2) {
        let message = format!("{file} is in your game. Change it in Tiled and save: it changes here too");
        let file = file.to_string();
        self.apply(engine, "", &message, true, move |d| d.change_scene(|scene, text| scene.add_land(text, &file, at.into())));
    }

    /// Places a berry that shows this file. The first time it makes one.
    fn drop_file(&mut self, engine: &mut Engine, file: &str, at: Vec2) {
        if kind_of(file) == Media::Map {
            return self.drop_land(engine, file, at);
        }
        let setting = match kind_of(file) {
            Media::Picture => "picture",
            Media::Bones => "bones",
            _ => "video",
        };
        let quoted = format!("\"{file}\"");
        let known = self.outline.iter().map(|p| &p.1).filter(|p| !p.effect && !p.level && p.setting(setting) == Some(&quoted));
        let known = known.filter_map(|p| p.name.clone()).find(|n| self.program().kinds.iter().any(|k| k.name == *n));
        let name = known.or_else(|| {
            let short = file.rsplit('/').next().unwrap_or(file);
            let short = short.rsplit_once('.').map_or(short, |s| s.0);
            self.add_berry(engine, short, &format!("  {setting} {quoted}\n"));
            self.brush.take()
        });
        if let Some(name) = name {
            self.place_new(engine, &name, at);
        }
    }

    fn take_chosen_files(&mut self, engine: &mut Engine) {
        let Some(files) = self.picks.as_ref().and_then(|p| p.try_recv().ok()) else { return };
        self.picks = None;
        let mut added = 0;
        for file in &files {
            match home::copy_file(file, &self.folder()) {
                Ok(_) => added += 1,
                Err(e) => self.message = e,
            }
        }
        if added == files.len() && added > 0 {
            self.message = if added == 1 { "1 file is in your game now".into() } else { format!("{added} files are in your game now") };
        }
        self.find_media();
        self.load_thumb(engine);
    }

    // ---- mistakes

    fn mistakes_part(&mut self, r: Rect) {
        let high = |text: &str| text.lines().filter(|l| !l.trim().is_empty()).count() as f32 * 15.0 + 12.0;
        let mut all: Vec<(String, Option<(PathBuf, usize)>)> = self.broken.iter().map(|b| (b.message.clone(), b.place.clone())).collect();
        let real = all.len();
        all.extend(self.problems.iter().map(|p| (p.clone(), None)));
        if all.is_empty() {
            self.ui.text("No mistakes", r.middle().x, r.middle().y - 4.0, SMALL, DIM, Align::Center);
            return;
        }
        let down = self.ui.scroll("low mistakes", r, all.iter().map(|m| high(&m.0) + 4.0).sum());
        self.ui.only_in(r);
        let mut y = r.at.y - down;
        for (i, (text, place)) in all.into_iter().enumerate() {
            let place_of = Rect::new(r.at.x, y, r.size.x - 8.0, high(&text));
            y = place_of.end().y + 4.0;
            self.ui.round(place_of, if i < real { RED } else { DEEP }, ROUND);
            for (n, line) in text.lines().filter(|l| !l.trim().is_empty()).enumerate() {
                let line = self.ui.fit(line, SMALL, place_of.size.x - 100.0);
                self.ui.text(&line, place_of.at.x + 10.0, place_of.at.y + 13.5 + n as f32 * 15.0, SMALL, TEXT, Align::Left);
            }
            let button = Rect::new(place_of.end().x - 74.0, place_of.at.y + 4.0, 70.0, 18.0);
            if let Some((path, line)) = place {
                if self.ui.button(button, "Show me", Style::Plain) {
                    self.later(move |e, _| e.open_script(path, line));
                }
            } else if i >= real && self.ui.button(button, "Seen", Style::Ghost) {
                self.problems.remove(i - real);
                break;
            }
        }
        self.ui.free();
    }

    // ---- animations

    fn moves_part(&mut self, r: Rect) {
        let kinds = &self.program().kinds;
        let kind = kinds.iter().find(|k| Some(&k.name) == self.about.as_ref()).cloned();
        let Some(kind) = kind else {
            self.ui.text("Choose a berry to see its animations", r.middle().x, r.middle().y - 4.0, SMALL, DIM, Align::Center);
            return;
        };
        let bones = if let boltberry_script::Picture::Bones(i) = kind.picture { self.play.pictures.puppets.get(i) } else { None };
        // Name, words under it, and the picture that is shown now.
        let mut all: Vec<(String, String, Option<Icon>)> = Vec::new();
        if let Some(puppet) = bones {
            let project = &puppet.rig.skeleton;
            all.extend(project.animation_names().map(|n| (n.to_string(), "bones".into(), None)));
        } else if let boltberry_script::Picture::File(i) = kind.picture
            && let Some(sheet) = self.play.pictures.files.get(i)
        {
            for clip in &kind.clips {
                let part = frame_at(&clip.frames, clip.speed, self.clock).and_then(|f| sheet.frames.parts.get(f as usize));
                let icon = part.map(|uv| Icon { texture: sheet.texture, uv: *uv, size: kind.size.into() });
                all.push((clip.name.clone(), super::timeline::how_many(clip.frames.len()), icon));
            }
        }
        let has_bones = bones.is_some();
        let can = has_bones || self.can_be_drawn(&kind.name);
        self.ui.strong(&kind.name, r.at.x, r.at.y + 9.0, SMALL, TEXT, Align::Left);
        if can {
            let edit = Rect::new(r.end().x - 122.0, r.at.y, 118.0, ROW);
            if self.ui.sign_button(edit, Some(if has_bones { Sign::Bones } else { Sign::Brush }), "Open to animate", Style::Plain) {
                self.later(move |e, g| e.go_to(g, if has_bones { Page::Bones } else { Page::Draw }));
            }
        }
        let list = Rect::new(r.at.x, r.at.y + ROW + 5.0, r.size.x, r.size.y - ROW - 5.0);
        if all.is_empty() {
            let words = if can { "It has no animations yet. Press \"Open to animate\"" } else { "This berry can not have animations" };
            self.ui.text(words, list.middle().x, list.middle().y, SMALL, DIM, Align::Center);
            return;
        }
        let across = ((list.size.x / TILE.x) as usize).max(1);
        let down = self.ui.scroll("low moves", list, all.len().div_ceil(across) as f32 * TILE.y);
        self.ui.only_in(list);
        for (i, (name, words, icon)) in all.into_iter().enumerate() {
            let at = list.at + TILE * Vec2::new((i % across) as f32, (i / across) as f32) - Vec2::new(0.0, down);
            let r = Rect { at, size: TILE - 5.0 };
            let over = self.ui.over(r);
            self.ui.framed(r, if over { BUTTON } else { DEEP }, LINE);
            let inner = Rect::new(r.at.x + 5.0, r.at.y + 5.0, r.size.x - 10.0, r.size.y - 22.0);
            match icon {
                Some(icon) => self.ui.icon(inner, icon, kind.color),
                None => self.ui.sign(Sign::Bones, inner.middle().x, inner.middle().y, false, DIM),
            }
            let short = self.ui.fit(&name, TINY, r.size.x - 6.0);
            self.ui.text(&short, r.middle().x, r.end().y - 9.0, TINY, if over { TEXT } else { DIM }, Align::Center);
            if over {
                self.hint = format!("{name}, {words}. Click to change it. In the script: animate \"{name}\"");
            }
            if self.ui.take_pressed(r) {
                self.later(move |e, g| {
                    e.go_to(g, if has_bones { Page::Bones } else { Page::Draw });
                    e.show_animation(name);
                });
            }
        }
        self.ui.free();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_goes_round() {
        assert_eq!([0.0, 0.1, 0.25, 0.3].map(|t| frame_at(&[4, 5, 6], 10.0, t)), [Some(4), Some(5), Some(6), Some(4)]);
        assert_eq!(frame_at(&[], 10.0, 1.0), None);
        assert_eq!(frame_at(&[7], -3.0, 1.0), Some(7));
    }
}
