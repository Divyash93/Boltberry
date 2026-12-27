//! The page for characters with bones: build one, put pictures on it, and make it move.

use super::panel::{FAR, Flow, OSTEON, ROW, share};
use super::rig::{self, Done, FPS, Keys, Rig, on_frame, rows};
use super::*;
use boltberry_bones::{Blend as Paint, Ease, Local, Project, Row, Triangles, Vertex};

const LINE_HIGH: f32 = 20.0;
/// Names in front of the lines of keys.
const NAMES: f32 = 52.0;
const TIMES: f32 = 122.0;

#[derive(Clone, PartialEq)]
enum Chosen {
    Bone(String),
    /// A picture on a bone, by the name of its slot.
    Picture(String),
}

/// What the mouse does with the character.
#[derive(Clone)]
enum Hand {
    Nothing,
    Turn { bone: String, was: Local, from: Vec2 },
    Move { bone: String, was: Local, from: Vec2 },
    /// Pulls the end of a bone.
    Pull { bone: String },
    /// The end of a bone while it is built: it gets longer too.
    Reach { bone: String },
    New { from: Vec2 },
    Picture { slot: String, was: Local, from: Vec2, turn: bool },
    Time,
    Key { row: Option<usize>, time: f32 },
}

pub struct RigPage {
    rig: Rig,
    chosen: Option<Chosen>,
    /// Making animations, and not building.
    moves: bool,
    animation: Option<String>,
    time: f32,
    playing: bool,
    /// The next drag makes a new bone.
    adds: bool,
    /// The chosen key: its row, None for all of them, and its time.
    key: Option<(Option<usize>, f32)>,
    hand: Hand,
    look: Vec2,
    closer: f32,
    /// For every page of the character: its file and when that was saved.
    pages: Vec<(PathBuf, Option<SystemTime>, TextureId)>,
    triangles: Triangles,
    save_in: f32,
    high: f32,
}

/// What the page needs from the engine. It stays for all characters.
#[derive(Default)]
pub struct RigKit {
    table: Option<KindId>,
    white: Option<TextureId>,
    textures: HashMap<PathBuf, (Option<SystemTime>, TextureId)>,
}

impl RigKit {
    /// All tables are gone.
    pub fn forget(&mut self) {
        self.table = None;
    }

    fn table(&mut self, engine: &mut Engine) -> (KindId, TextureId) {
        let white = *self.white.get_or_insert_with(|| engine.add_texture(1, 1, &[255; 4], Filter::Sharp));
        let kind = Kind {
            texture: white,
            blend: Blend::Soft,
            // Behind everything that belongs to the editor.
            layer: 979.0,
            look: Look::new(Vec2::ONE),
            reach: 0.0,
            fields: Vec::new(),
            half: None,
            visible: true,
            fixed: false,
        };
        (*self.table.get_or_insert_with(|| engine.berries.add_kind(kind)), white)
    }

    pub fn clear(&self, engine: &mut Engine) {
        if let Some(table) = self.table {
            let table = engine.berries.table_mut(table);
            table.clear();
            table.mesh = None;
        }
    }
}

/// Simple shapes for bones, as triangles.
struct Shapes<'a>(&'a mut Mesh);

impl Shapes<'_> {
    fn full(&mut self, corners: &[Vec2], color: Color) {
        let first = self.0.vertices.len() as u32;
        self.0.vertices.extend(corners.iter().map(|p| MeshVertex { place: (*p).into(), uv: [0.5; 2], color }));
        self.0.indices.extend((1..corners.len() as u32 - 1).flat_map(|i| [first, first + i, first + i + 1]));
    }

    fn disc(&mut self, middle: Vec2, radius: f32, color: Color) {
        let corners: Vec<Vec2> = (0..20).map(|i| middle + Vec2::from_angle(i as f32 / 20.0 * std::f32::consts::TAU) * radius).collect();
        self.full(&corners, color);
    }

    fn line(&mut self, a: Vec2, b: Vec2, thick: f32, color: Color) {
        let side = (b - a).normalize_or_zero().perp() * thick * 0.5;
        self.full(&[a + side, b + side, b - side, a - side], color);
    }

    /// Thick at the start and thin at the end.
    fn bone(&mut self, a: Vec2, b: Vec2, thick: f32, color: Color) {
        let way = b - a;
        let wide = thick.min(way.length() * 0.3);
        let side = way.normalize_or_zero().perp() * wide;
        self.full(&[a, a + way * 0.16 + side, b, a + way * 0.16 - side], color);
    }
}

fn cross(ui: &mut Ui, r: Rect, name: &str) -> bool {
    ui.sign_button(r, Some(Sign::Trash), name, Style::Plain)
}

impl RigPage {
    pub fn choose_animation(&mut self, name: String) {
        (self.moves, self.animation, self.time, self.key) = (true, Some(name), 0.0, None);
        self.show();
    }

    fn at(&self) -> Option<(&str, f32)> {
        self.animation.as_deref().filter(|_| self.moves).map(|a| (a, on_frame(self.time)))
    }

    fn bone(&self) -> Option<String> {
        match &self.chosen {
            Some(Chosen::Bone(name)) => Some(name.clone()),
            Some(Chosen::Picture(slot)) => self.rig.project.slot_bone(slot).map(Into::into),
            None => None,
        }
    }

    /// Takes away what does not exist any more.
    fn tidy(&mut self) {
        let p = &self.rig.project;
        let gone = match &self.chosen {
            Some(Chosen::Bone(b)) => p.bone(b).is_none(),
            Some(Chosen::Picture(s)) => p.slot_bone(s).is_none(),
            None => false,
        };
        if gone {
            self.chosen = None;
        }
        let names = p.animation_names();
        if self.animation.as_ref().is_none_or(|a| !names.contains(a)) {
            (self.animation, self.time, self.key) = (names.into_iter().next(), 0.0, None);
        }
    }

    fn show(&mut self) {
        let at = self.at().map(|(a, t)| (a.to_string(), if self.playing { self.time } else { t }));
        self.rig.character.show(at.as_ref().map(|a| a.0.as_str()), at.as_ref().map_or(0.0, |a| a.1));
    }

    fn length(&self) -> f32 {
        self.animation.as_ref().and_then(|a| self.rig.project.duration(a)).unwrap_or(0.0)
    }

    /// The row of the chosen key, for the chosen bone.
    fn row<'a>(&self, row: Option<usize>, bone: &'a Option<String>) -> Option<Option<Row<'a>>> {
        match (row, bone) {
            (None, _) => Some(None),
            (Some(i), Some(bone)) => Some(Some(rows(bone)[i].1)),
            _ => None,
        }
    }

    fn to_key(&mut self, group: &str, mut make: impl FnMut(&mut Project, &str, Row, f32) -> Done) -> Done {
        let (Some((row, time)), Some(animation)) = (self.key, self.animation.clone()) else { return Ok(()) };
        let bone = self.bone();
        let Some(row) = self.row(row, &bone) else { return Ok(()) };
        self.rig.change(group, |p| p.each(&animation, row, time, |p, row| make(p, &animation, row, time)))
    }

    /// The folder of its pictures.
    fn pictures(&self) -> PathBuf {
        let folder = self.rig.path.parent().unwrap_or(Path::new(""));
        folder.join(self.rig.character.skeleton().images_folder())
    }
}

/// Without "." and with the same slashes everywhere.
fn plain(path: &Path) -> PathBuf {
    path.components().filter(|c| *c != std::path::Component::CurDir).collect()
}

impl Editor {
    fn rig_change<T>(&mut self, group: &str, make: impl FnOnce(&mut Project) -> Result<T, String>) -> Option<T> {
        let page = self.rig.as_mut()?;
        let done = page.rig.change(group, make);
        page.tidy();
        page.show();
        page.save_in = 0.4;
        match done {
            Ok(answer) => {
                self.message.clear();
                Some(answer)
            }
            Err(e) => {
                self.message = e;
                None
            }
        }
    }

    pub(super) fn open_rig(&mut self, file: &str) {
        match Rig::open(&self.folder().join(file)) {
            Ok(rig) => {
                let (low, high) = rig.character.bounds().unwrap_or((Vec2::splat(-80.0), Vec2::splat(80.0)));
                let mut page = RigPage {
                    rig,
                    chosen: None,
                    moves: false,
                    animation: None,
                    time: 0.0,
                    playing: false,
                    adds: false,
                    key: None,
                    hand: Hand::Nothing,
                    look: (low + high) * 0.5,
                    closer: 1.0,
                    pages: Vec::new(),
                    triangles: Triangles::default(),
                    save_in: 0.0,
                    high: 0.0,
                };
                page.moves = !page.rig.project.animation_names().is_empty();
                page.tidy();
                page.show();
                let size = self.rig_area(page.moves).size;
                page.closer = (size / ((high - low).max(Vec2::splat(20.0)) * 1.5)).min_element().clamp(0.05, 20.0);
                self.rig = Some(page);
                (self.page, self.brush) = (Page::Bones, None);
                self.message.clear();
            }
            Err(e) => self.message = e,
        }
    }

    /// A new character for a berry. With `person` it can walk already.
    pub(super) fn new_rig(&mut self, engine: &mut Engine, berry: &str, person: bool) {
        let folder = self.folder();
        let base: String = berry.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
        let base = if base.is_empty() { "hero".into() } else { base };
        let free = |n: &String| !folder.join(n).exists() && !folder.join(format!("{n}.ost")).exists();
        let short = (1..).map(|i| if i == 1 { base.clone() } else { format!("{base}{i}") }).find(free).unwrap();
        let file = format!("{short}.ost");
        let made = if person { rig::person(&folder, &short) } else { Ok(rig::empty()) };
        if let Err(e) = made.and_then(|p| p.save(folder.join(&file))) {
            self.message = e;
            return;
        }
        self.find_media();
        let name = berry.to_string();
        let message = format!("{berry} has bones now");
        let make = |d: &mut Draft| {
            d.moving(&name, "bones", &file)?;
            if person { d.add_ready(&name, &ready::PERSON, "") } else { Ok(()) }
        };
        if self.apply(engine, "", &message, true, make) {
            self.open_rig(&file);
        }
    }

    /// Writes the character down. The game takes the new one by itself.
    pub(super) fn save_rig(&mut self) {
        if let Some(Err(e)) = self.rig.as_mut().map(|r| r.rig.save()) {
            self.message = e;
        }
    }

    pub(super) fn close_rig(&mut self) {
        self.save_rig();
        self.rig = None;
        if self.page == Page::Bones {
            self.page = Page::Scene;
        }
        self.look_again = 0.0;
    }

    pub(super) fn undo_rig(&mut self, back: bool) {
        self.ui.leave_field();
        let Some(page) = &mut self.rig else { return };
        let went = page.rig.go(back);
        page.tidy();
        page.show();
        page.save_in = 0.4;
        self.message = if !went { "There is nothing more" } else if back { "Undone" } else { "Done again" }.into();
    }

    fn rig_area(&self, moves: bool) -> Rect {
        let low = if moves { TIMES } else { 0.0 };
        let size = self.ui.size - Vec2::new(self.side() + self.wide(), TOP + BAR + low);
        Rect { at: Vec2::new(self.side(), TOP), size: size.max(Vec2::splat(40.0)) }
    }

    pub(super) fn rig_eye(&self) -> Option<Eye> {
        let page = self.rig.as_ref().filter(|_| self.page == Page::Bones)?;
        let s = self.ui.scale;
        let window = self.ui.size * s;
        let zoom = page.closer * s;
        let off = (self.rig_area(page.moves).middle() * s - window * 0.5) * Vec2::new(1.0, -1.0);
        Some(Eye { zoom, center: page.look - off / zoom, window, angle: 0.0 })
    }

    pub(super) fn rig_page(&mut self) {
        let Some(page) = &self.rig else { return };
        let moves = page.moves;
        self.rig_panel();
        self.rig_list();
        if moves {
            self.rig_times();
        }
        let area = self.rig_area(moves);
        let r = Rect::new(area.middle().x - 82.0, area.at.y + 8.0, 164.0, 23.0);
        self.ui.round(r, PANEL, ROUND + 1.0);
        for (i, (name, sign)) in [("Build", Sign::Bones), ("Move", Sign::Play)].into_iter().enumerate() {
            let on = moves == (i == 1);
            if self.ui.sign_button(r.shrink(2.0).column(i, 2), Some(sign), name, if on { Style::On } else { Style::Ghost }) && !on {
                self.later(move |e, _| {
                    if let Some(p) = &mut e.rig {
                        (p.moves, p.playing, p.adds, p.key) = (i == 1, false, false, None);
                        p.show();
                    }
                });
            }
        }
    }

    // ---- left side

    fn rig_list(&mut self) {
        if self.alone {
            return;
        }
        let Some(page) = &self.rig else { return };
        let r = Rect::new(0.0, TOP, self.side(), self.ui.size.y - TOP - BAR);
        self.ui.rect(r, PANEL);
        self.ui.rect(Rect::new(self.side() - 1.0, TOP, 1.0, r.size.y), LINE);
        let p = &page.rig.project;
        // Every bone under its parent, and how deep.
        let names = p.bone_names();
        let mut bones: Vec<(String, usize)> = Vec::new();
        for name in names {
            let parent = p.parent(&name).and_then(|parent| bones.iter().position(|b| b.0 == parent));
            let deep = parent.map_or(0, |i| bones[i].1 + 1);
            let after = parent.map_or(bones.len(), |i| i + 1 + bones[i + 1..].iter().take_while(|b| b.1 >= deep).count());
            bones.insert(after, (name, deep));
        }
        let mut slots = p.slot_names();
        slots.reverse();
        let chosen = page.chosen.clone();
        let adds = page.adds;
        let list = Rect::new(0.0, TOP + 4.0, self.side() - 1.0, r.size.y - 38.0);
        let down = self.ui.scroll("rig list", list, (bones.len() + slots.len()) as f32 * LINE_HIGH + 60.0);
        self.ui.only_in(list);
        let mut y = list.at.y + 9.0 - down;
        self.ui.strong("Bones", 15.0, y, SMALL, DIM, Align::Left);
        y += 11.0;
        let mut lines = Vec::new();
        lines.extend(bones.into_iter().map(|(name, deep)| (Some(Chosen::Bone(name.clone())), name, deep)));
        if !slots.is_empty() {
            lines.push((None, String::new(), 0));
        }
        lines.extend(slots.into_iter().map(|name| (Some(Chosen::Picture(name.clone())), name, 0)));
        for (one, name, deep) in lines {
            let Some(one) = one else {
                self.ui.strong("Pictures, front to back", 15.0, y + 13.0, SMALL, DIM, Align::Left);
                y += 25.0;
                continue;
            };
            let row = Rect::new(7.0, y, self.side() - 15.0, LINE_HIGH - 1.0);
            y += LINE_HIGH;
            let on = chosen.as_ref() == Some(&one);
            if on || self.ui.over(row) {
                self.ui.round(row, if on { LEMON_DEEP } else { BUTTON }, ROUND);
            }
            let x = 15.0 + deep.min(6) as f32 * 8.0;
            let text = self.ui.fit(&name, SMALL, self.side() - 14.0 - x);
            self.ui.text(&text, x, row.middle().y, SMALL, if on { LEMON } else { TEXT }, Align::Left);
            if self.ui.pressed(row) {
                self.ui.leave_field();
                self.later(move |e, _| {
                    if let Some(p) = &mut e.rig {
                        p.chosen = Some(one);
                        p.key = p.key.filter(|k| k.0.is_none());
                    }
                });
            }
        }
        self.ui.free();
        let button = Rect::new(7.0, r.end().y - 27.0, self.side() - 15.0, ROW);
        if self.ui.over(button) {
            self.hint = "Then drag in the picture, from where the bone begins to where it ends".into();
        }
        if self.ui.sign_button(button, Some(Sign::Plus), "Bone", if adds { Style::On } else { Style::Plain }) {
            self.later(move |e, _| {
                if let Some(p) = &mut e.rig {
                    (p.adds, p.moves, p.playing) = (!adds, false, false);
                    p.show();
                }
            });
        }
    }

    // ---- right side

    fn rig_panel(&mut self) {
        if self.alone {
            return;
        }
        let size = self.ui.size;
        let r = Rect::new(size.x - self.wide(), TOP, self.wide(), size.y - TOP - BAR);
        self.ui.rect(r, PANEL);
        self.ui.rect(Rect::new(r.at.x, r.at.y, 1.0, r.size.y), LINE);
        let Some(page) = &self.rig else { return };
        let (chosen, moves) = (page.chosen.clone(), page.moves);
        let down = self.ui.scroll("rig panel", r, page.high);
        self.ui.only_in(r);
        let mut f = Flow { x: r.at.x + 12.0, y: r.at.y + 9.0 - down, wide: self.wide() - 24.0 };
        let top = f.y;
        if moves {
            self.animation_part(&mut f);
        }
        match &chosen {
            Some(Chosen::Bone(bone)) => self.bone_part(&mut f, bone),
            Some(Chosen::Picture(slot)) if !moves => self.worn_part(&mut f, slot),
            _ if moves => f.note(&mut self.ui, "Drag a bone to turn it. Pull at its end, and the bone before it helps, like in an arm. Every change is a key at this time."),
            _ => f.note(&mut self.ui, "Click a bone or a picture. With + Bone you drag new ones, and then you put pictures on them."),
        }
        f.line(&mut self.ui);
        f.note(&mut self.ui, "This page is for simple characters. Soft skin, faces, clothes that swing and much more are in Osteon 2D. It is free and opens the same files.");
        let b = f.row(ROW);
        if self.ui.sign_button(b, Some(Sign::Bones), "Get Osteon 2D", Style::Plain) {
            home::show_page(OSTEON);
        }
        let high = f.y - top + 24.0;
        if let Some(page) = &mut self.rig {
            page.high = high;
        }
        self.ui.free();
    }

    fn animation_part(&mut self, f: &mut Flow) {
        let Some(page) = &self.rig else { return };
        let names = page.rig.project.animation_names();
        let now = page.animation.clone();
        let length = page.length();
        let key = page.key;
        f.head(&mut self.ui, "Animations", TEXT);
        for pair in names.chunks(2) {
            let r = f.row(ROW);
            for (i, name) in pair.iter().enumerate() {
                let on = now.as_ref() == Some(name);
                let text = self.ui.fit(name, SMALL, r.size.x * 0.5 - 14.0);
                if self.ui.button(r.column(i, 2), &text, if on { Style::On } else { Style::Plain }) && !on {
                    let name = name.clone();
                    self.later(move |e, _| {
                        if let Some(p) = &mut e.rig {
                            (p.animation, p.time, p.key) = (Some(name), 0.0, None);
                            p.show();
                        }
                    });
                }
            }
        }
        let r = f.row(ROW);
        if self.ui.sign_button(r.column(0, 2), Some(Sign::Plus), "New", Style::Plain) {
            self.later(|e, _| {
                if let Some(name) = e.rig_change("", |p| p.add_animation("move"))
                    && let Some(p) = &mut e.rig
                {
                    (p.animation, p.time, p.key) = (Some(name), 0.0, None);
                    p.show();
                }
            });
        }
        let Some(now) = now else { return };
        let of = |what: &str| format!("rig {now} {what}");
        if self.ui.sign_button(r.column(1, 2), Some(Sign::Copy), "Copy", Style::Plain) {
            let now = now.clone();
            self.later(move |e, _| {
                if let Some(name) = e.rig_change("", |p| p.copy_animation(&now))
                    && let Some(p) = &mut e.rig
                {
                    p.animation = Some(name);
                }
            });
        }
        let r = f.named(&mut self.ui, "Name");
        if let Some(typed) = self.ui.field(&of("name"), r, &now, false)
            && typed.done
            && typed.text.trim() != now
        {
            let (old, new) = (now.clone(), typed.text.trim().to_string());
            self.later(move |e, _| {
                if e.rig_change("", |p| p.rename_animation(&old, &new)).is_some() {
                    if let Some(p) = &mut e.rig {
                        p.animation = Some(new);
                    }
                    e.message = "In the script too: animate must have the new name".into();
                }
            });
        }
        let r = f.named(&mut self.ui, "Seconds");
        if let Some(new) = self.ui.number(&of("length"), r, length, 0.1, length <= 0.0) {
            let (now, group) = (now.clone(), of("length"));
            self.later(move |e, _| {
                e.rig_change(&group, |p| p.stretch(&now, new.max(1.0 / FPS)));
            });
        }
        let r = f.row(ROW);
        let places = share(&self.ui, r, &["End like start", "Delete it"]);
        if self.ui.over(places[0]) {
            self.hint = "The last keys become like the first ones, so it can play again and again".into();
        }
        if self.ui.button(places[0], "End like start", Style::Plain) {
            let now = now.clone();
            self.later(move |e, _| {
                e.rig_change("", |p| p.close(&now));
            });
        }
        if self.ui.button(places[1], "Delete it", Style::Plain) {
            self.later(move |e, _| {
                e.rig_change("", |p| p.remove_animation(&now));
            });
        }
        if let Some((_, time)) = key {
            f.line(&mut self.ui);
            f.head(&mut self.ui, &format!("Key at {} seconds", number_text(time)), LEMON);
            f.note(&mut self.ui, "The way to the next key");
            let r = f.row(ROW);
            let ways = [("Soft", Ease::SMOOTH), ("Straight", Ease::Linear), ("Jump", Ease::Hold)];
            let places = share(&self.ui, r, &ways.map(|w| w.0));
            for ((name, ease), r) in ways.into_iter().zip(places) {
                if self.ui.button(r, name, Style::Plain) {
                    self.later(move |e, _| e.rig_key("", move |p, a, row, t| p.set_ease(a, row, t, ease)));
                }
            }
            let r = f.row(ROW);
            if cross(&mut self.ui, r, "Delete the key") {
                self.later(|e, _| e.remove_rig_key());
            }
        }
        f.line(&mut self.ui);
    }

    fn rig_key(&mut self, group: &str, make: impl FnMut(&mut Project, &str, Row, f32) -> Done) {
        let Some(page) = &mut self.rig else { return };
        let done = page.to_key(group, make);
        page.show();
        page.save_in = 0.4;
        if let Err(e) = done {
            self.message = e;
        }
    }

    fn remove_rig_key(&mut self) {
        self.rig_key("", |p, a, row, t| p.remove_key(a, row, t));
        if let Some(p) = &mut self.rig {
            p.key = None;
        }
    }

    /// Fields for place, angle and size. Gives back what is new.
    fn place_fields(&mut self, f: &mut Flow, of: &str, now: Local) -> Option<(Local, String)> {
        let mut new = None;
        let r = f.named(&mut self.ui, "Place");
        for (i, value) in [now.x, now.y].into_iter().enumerate() {
            let id = format!("rig {of} place {i}");
            if let Some(v) = self.ui.number(&id, r.column(i, 2), value, 1.0, false) {
                new = Some((if i == 0 { Local { x: v, ..now } } else { Local { y: v, ..now } }, id));
            }
        }
        let r = f.named(&mut self.ui, "Angle");
        let id = format!("rig {of} angle");
        if let Some(rotation) = self.ui.number(&id, r, now.rotation, 1.0, false) {
            new = Some((Local { rotation, ..now }, id));
        }
        let r = f.named(&mut self.ui, "Size");
        for (i, value) in [now.scale_x, now.scale_y].into_iter().enumerate() {
            let id = format!("rig {of} size {i}");
            if let Some(v) = self.ui.number(&id, r.column(i, 2), value, 0.05, false) {
                new = Some((if i == 0 { Local { scale_x: v, ..now } } else { Local { scale_y: v, ..now } }, id));
            }
        }
        new
    }

    fn bone_part(&mut self, f: &mut Flow, bone: &str) {
        let Some(page) = &self.rig else { return };
        let moves = page.moves;
        let p = &page.rig.project;
        let first = p.parent(bone).is_none();
        let length = p.bone_length(bone).unwrap_or(0.0);
        let now = if moves { page.rig.stands(bone) } else { p.bone(bone).unwrap_or_default() };
        let here = plain(&page.pictures());
        f.head(&mut self.ui, &format!("Bone {bone}"), TEXT);
        if !moves {
            let r = f.named(&mut self.ui, "Name");
            if let Some(typed) = self.ui.field(&format!("rig {bone} name"), r, bone, false)
                && typed.done
                && typed.text.trim() != bone
            {
                let (old, new) = (bone.to_string(), typed.text.trim().to_string());
                self.later(move |e, _| {
                    if e.rig_change("", |p| p.rename_bone(&old, &new)).is_some()
                        && let Some(p) = &mut e.rig
                    {
                        p.chosen = Some(Chosen::Bone(new));
                    }
                });
            }
        }
        if let Some((new, group)) = self.place_fields(f, bone, now) {
            let bone = bone.to_string();
            self.later(move |e, _| e.pose_rig(&group, &[(bone, new)]));
        }
        if moves {
            return;
        }
        let r = f.named(&mut self.ui, "Length");
        if let Some(new) = self.ui.number(&format!("rig {bone} length"), r, length, 1.0, false) {
            let bone = bone.to_string();
            self.later(move |e, _| {
                e.rig_change(&format!("length {bone}"), |p| p.set_bone_length(&bone, new.max(0.0)));
            });
        }
        if !first {
            let r = f.row(ROW);
            if cross(&mut self.ui, r, "Delete the bone") {
                let bone = bone.to_string();
                self.later(move |e, _| {
                    e.rig_change("", |p| p.remove_bone(&bone));
                });
            }
        }
        f.line(&mut self.ui);
        f.head(&mut self.ui, "Put a picture on it", TEXT);
        // Only pictures that the character can find: in its folder or deeper.
        let folder = self.folder();
        let fits: Vec<(String, String, Icon)> = self
            .media
            .iter()
            .filter_map(|m| {
                let icon = self.thumbs.get(m)?.icon?;
                let inside = plain(&folder.join(m)).strip_prefix(&here).ok()?.with_extension("");
                Some((m.clone(), inside.to_string_lossy().replace('\\', "/"), icon))
            })
            .collect();
        if fits.is_empty() {
            f.note(&mut self.ui, "Drop .png files into this window. One for each part, like a head or an arm.");
        }
        const CELL: f32 = 32.0;
        let across = ((f.wide + FAR) / (CELL + FAR)) as usize;
        let start = f.y;
        for (i, (file, picture, icon)) in fits.iter().enumerate() {
            let r = Rect::new(f.x + (i % across) as f32 * (CELL + FAR), start + (i / across) as f32 * (CELL + FAR), CELL, CELL);
            let over = self.ui.over(r);
            self.ui.framed(r, DEEP, if over { LEMON } else { LINE });
            self.ui.icon(r.shrink(4.0), *icon, [255; 4]);
            if over {
                self.hint = file.clone();
            }
            if self.ui.pressed(r) {
                let (bone, picture, size) = (bone.to_string(), picture.clone(), icon.size);
                self.later(move |e, _| e.put_picture(&bone, &picture, size));
            }
        }
        f.y = start + fits.len().div_ceil(across) as f32 * (CELL + FAR);
    }

    /// Puts a picture upright onto the middle of a bone.
    fn put_picture(&mut self, bone: &str, picture: &str, size: Vec2) {
        let Some(page) = &self.rig else { return };
        let way = page.rig.character.bone_transform(page.rig.number(bone));
        let turned = way.transform_vector2(Vec2::X).to_angle().to_degrees();
        let along = page.rig.project.bone_length(bone).unwrap_or(0.0) * 0.5;
        let at = Local { x: along, rotation: -turned, ..Default::default() };
        if let Some(slot) = self.rig_change("", |p| p.add_picture(bone, picture, size, &at))
            && let Some(p) = &mut self.rig
        {
            p.chosen = Some(Chosen::Picture(slot));
            self.message = "Drag it to its place. With Shift it turns".into();
        }
    }

    fn worn_part(&mut self, f: &mut Flow, slot: &str) {
        let Some(page) = &self.rig else { return };
        let p = &page.rig.project;
        let bone = p.slot_bone(slot).unwrap_or("").to_string();
        let count = p.slot_names().len();
        let place = p.slot_names().iter().position(|s| s == slot).unwrap_or(0);
        let number = page.rig.character.skeleton().slot(slot);
        let shown = number.and_then(|i| page.rig.character.shown(i)).map(String::from);
        let at = shown.as_ref().and_then(|s| p.picture(slot, s));
        f.head(&mut self.ui, slot, TEXT);
        f.note(&mut self.ui, &format!("A picture on the bone {bone}"));
        match (at, shown) {
            (Some((now, _)), Some(picture)) => {
                if let Some((new, group)) = self.place_fields(f, slot, now) {
                    let slot = slot.to_string();
                    self.later(move |e, _| {
                        e.rig_change(&group, |p| p.set_picture(&slot, &picture, &new));
                    });
                }
            }
            _ => f.note(&mut self.ui, "This one can bend. Change it in Osteon 2D."),
        }
        let r = f.row(ROW);
        for (i, (name, to)) in [("To the back", place.saturating_sub(1)), ("To the front", (place + 1).min(count - 1))].into_iter().enumerate() {
            if self.ui.button(r.column(i, 2), name, Style::Plain) && to != place {
                let slot = slot.to_string();
                self.later(move |e, _| {
                    e.rig_change("", |p| p.move_slot(&slot, to));
                });
            }
        }
        let r = f.row(ROW);
        if cross(&mut self.ui, r, "Take it off") {
            let slot = slot.to_string();
            self.later(move |e, _| {
                e.rig_change("", |p| p.remove_slot(&slot));
            });
        }
    }

    // ---- below

    /// The timeline.
    fn rig_times(&mut self) {
        let Some(page) = &self.rig else { return };
        let r = Rect::new(self.side(), self.ui.size.y - BAR - TIMES, self.ui.size.x - self.side() - self.wide(), TIMES);
        self.ui.rect(r, PANEL);
        self.ui.rect(Rect::new(r.at.x, r.at.y, r.size.x, 1.0), LINE);
        let Some(animation) = page.animation.clone() else {
            self.ui.text("Make a new animation on the right", r.middle().x, r.middle().y, SMALL, DIM, Align::Center);
            return;
        };
        let (time, playing, key) = (page.time, page.playing, page.key);
        let length = page.length();
        let bone = page.bone();
        let mut lines = vec![("All", None, page.rig.times(&animation))];
        if let Some(bone) = &bone {
            lines.extend(rows(bone).into_iter().enumerate().map(|(i, (name, row))| (name, Some(i), page.rig.project.key_times(&animation, row))));
        }
        let play = Rect::new(r.at.x + 8.0, r.at.y + 6.0, 24.0, ROW);
        if self.ui.sign_button(play, Some(if playing { Sign::Stop } else { Sign::Play }), "", Style::Plain) {
            self.later(|e, _| e.play_rig());
        }
        let ruler = Rect::new(r.at.x + NAMES, r.at.y + 6.0, r.size.x - NAMES - 14.0, ROW);
        // A bit more than there is, so that keys can be put behind the end.
        let far = (length * 1.25).max(1.0);
        let step = ruler.size.x / far;
        let x = |t: f32| ruler.at.x + t * step;
        let unit = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0].into_iter().find(|u| u * step > 34.0).unwrap_or(30.0);
        for i in 0..=(far / unit) as usize {
            let t = i as f32 * unit;
            self.ui.rect(Rect::new(x(t), ruler.end().y - 5.0, 1.0, 5.0), LIT);
            self.ui.text(&number_text(t), x(t), ruler.at.y + 6.0, TINY, FAINT, Align::Center);
        }
        let all = Rect::new(ruler.at.x - 6.0, ruler.at.y, ruler.size.x + 12.0, r.end().y - ruler.at.y);
        for (i, (name, row, times)) in lines.iter().enumerate() {
            let y = ruler.end().y + 12.0 + i as f32 * LINE_HIGH;
            self.ui.text(name, r.at.x + 12.0, y, SMALL, DIM, Align::Left);
            self.ui.round(Rect::new(ruler.at.x - 5.0, y - 7.0, ruler.size.x + 10.0, 14.0), DEEP, ROUND);
            for t in times {
                let on = key.is_some_and(|k| k.0 == *row && (k.1 - t).abs() < 1e-3);
                let dot = Rect::new(x(*t) - 4.0, y - 4.0, 8.0, 8.0);
                let color = if on { LEMON } else if self.ui.over(dot) { TEXT } else { DIM };
                self.ui.round(dot, color, 4.0);
                if self.ui.pressed(dot.shrink(-2.0)) {
                    let (row, t) = (*row, *t);
                    self.later(move |e, _| {
                        if let Some(p) = &mut e.rig {
                            (p.key, p.time, p.playing, p.hand) = (Some((row, t)), t, false, Hand::Key { row, time: t });
                            p.show();
                        }
                    });
                }
            }
        }
        let at = x(time);
        self.ui.rect(Rect::new(at - 0.5, ruler.at.y + 12.0, 1.0, r.end().y - ruler.at.y - 18.0), LEMON);
        self.ui.round(Rect::new(at - 3.5, ruler.at.y + 10.0, 7.0, 7.0), LEMON, 3.5);
        if self.ui.pressed(all) {
            self.ui.leave_field();
            self.later(|e, _| {
                if let Some(p) = &mut e.rig
                    && matches!(p.hand, Hand::Nothing)
                {
                    (p.hand, p.key, p.playing) = (Hand::Time, None, false);
                }
            });
        }
        let under = ((self.ui.mouse.x - ruler.at.x) / step).clamp(0.0, 600.0);
        self.later(move |e, _| e.drag_time(on_frame(under)));
    }

    fn drag_time(&mut self, time: f32) {
        let down = self.ui.down;
        let Some(page) = &mut self.rig else { return };
        match page.hand.clone() {
            Hand::Time => {
                page.time = time;
                page.show();
            }
            Hand::Key { row, time: from } if (from - time).abs() > 1e-3 => {
                self.rig_key("drag key", |p, a, row, t| p.move_key(a, row, t, time));
                if let Some(p) = &mut self.rig {
                    (p.key, p.time, p.hand) = (Some((row, time)), time, Hand::Key { row, time });
                    p.show();
                }
            }
            _ => {}
        }
        if let Some(p) = &mut self.rig
            && !down
            && matches!(p.hand, Hand::Time | Hand::Key { .. })
        {
            p.hand = Hand::Nothing;
            p.rig.end_group();
        }
    }

    fn play_rig(&mut self) {
        if let Some(p) = &mut self.rig {
            p.playing = !p.playing && p.length() > 0.0;
            p.time = if p.playing && p.time >= p.length() { 0.0 } else { on_frame(p.time) };
            p.show();
        }
    }

    // ---- the picture

    /// Bones stand like this now. In an animation that is a key.
    fn pose_rig(&mut self, group: &str, all: &[(String, Local)]) {
        let Some(page) = &self.rig else { return };
        if page.moves && page.animation.is_none() {
            self.message = "Make a new animation first, on the right".into();
            return;
        }
        let at = page.at().map(|(a, t)| (a.to_string(), t));
        self.rig_change(group, |p| all.iter().try_for_each(|(bone, l)| p.pose(at.as_ref().map(|a| (a.0.as_str(), a.1)), bone, l)));
    }

    /// The mouse and the keys on the character. Comes after all buttons.
    pub(super) fn use_rig(&mut self, engine: &mut Engine) {
        let (Some(eye), Some(page)) = (self.rig_eye(), &self.rig) else { return };
        let (s, mouse) = (self.ui.scale, self.ui.mouse);
        let area = self.rig_area(page.moves);
        let inside = area.has(mouse);
        let moved = mouse - std::mem::replace(&mut self.mouse_before, mouse);
        let point = eye.world(mouse * s);
        let look = inside && (engine.mouse_down(Mouse::Middle) || engine.mouse_down(Mouse::Right));
        let wheel = if inside { self.ui.wheel } else { 0.0 };
        let page = self.rig.as_mut().unwrap();
        if look {
            page.look -= moved * s * Vec2::new(1.0, -1.0) / eye.zoom;
        }
        if wheel != 0.0 {
            let new = (page.closer * 1.15f32.powf(wheel)).clamp(0.05, 40.0);
            page.look = point + (page.look - point) * page.closer / new;
            page.closer = new;
        }

        if self.ui.focus.is_none() {
            let keys: Vec<Option<Key>> = self.ui.presses.iter().map(|p| p.key).collect();
            let has = |key| keys.contains(&Some(key));
            if has(Key::Delete) {
                self.delete_in_rig();
            }
            if has(Key::Space) && self.rig.as_ref().is_some_and(|p| p.moves) {
                self.play_rig();
            }
        }

        let near = 9.0 * s / eye.zoom;
        let toolbar = Rect::new(area.middle().x - 82.0, area.at.y + 8.0, 164.0, 23.0);
        if let Some(press) = self.ui.press.filter(|p| area.has(*p) && !toolbar.has(*p)) {
            self.ui.leave_field();
            self.grab(eye.world(press * s), near);
        }
        let (down, shift) = (self.ui.down, self.ui.held.shift);
        if let Some(page) = &self.rig {
            match page.hand.clone() {
                Hand::Turn { bone, was, from } if down => {
                    let new = page.rig.turned(&bone, was, from, point);
                    // With Shift in steps of 15 degrees.
                    let rotation = if shift { (new.rotation / 15.0).round() * 15.0 } else { new.rotation };
                    self.pose_rig("drag", &[(bone, Local { rotation, ..new })]);
                }
                Hand::Move { bone, was, from } if down && from != point => {
                    let new = page.rig.moved(&bone, was, from, point);
                    self.pose_rig("drag", &[(bone, new)]);
                }
                Hand::Pull { bone } if down && moved != Vec2::ZERO => {
                    if let Some(both) = page.rig.pulled(&bone, point) {
                        self.pose_rig("drag", &both);
                    }
                }
                Hand::Reach { bone } if down && moved != Vec2::ZERO => {
                    let [a, b] = page.rig.ends(&bone);
                    let was = page.rig.stands(&bone);
                    let new = if a.distance(b) > 0.01 { page.rig.turned(&bone, was, b, point) } else { was };
                    let long = a.distance(point);
                    self.rig_change("drag", |p| p.set_bone(&bone, &new).and_then(|_| p.set_bone_length(&bone, long)));
                }
                Hand::Picture { slot, was, from, turn } if down => self.drag_picture(&slot, was, from, point, turn),
                Hand::New { from } if !down => self.add_bone(from, point, near),
                _ => {}
            }
        }
        let playing = self.rig.as_ref().is_some_and(|p| p.playing);
        let dt = self.passed;
        let Some(page) = &mut self.rig else { return };
        if !down && !matches!(page.hand, Hand::Nothing) {
            page.hand = Hand::Nothing;
            page.rig.end_group();
        }
        if playing {
            let length = page.length();
            page.time = if length > 0.0 { (page.time + dt) % length } else { 0.0 };
            page.show();
        }
        page.save_in -= dt;
        if page.save_in <= 0.0 && matches!(page.hand, Hand::Nothing) {
            self.save_rig();
        }
    }

    fn delete_in_rig(&mut self) {
        let Some(page) = &self.rig else { return };
        match (page.key, page.chosen.clone(), page.moves) {
            (Some(_), _, true) => self.remove_rig_key(),
            (_, Some(Chosen::Bone(bone)), false) => {
                self.rig_change("", |p| p.remove_bone(&bone));
            }
            (_, Some(Chosen::Picture(slot)), false) => {
                self.rig_change("", |p| p.remove_slot(&slot));
            }
            _ => {}
        }
    }

    /// The mouse was pressed on the character.
    fn grab(&mut self, at: Vec2, near: f32) {
        let Some(page) = &mut self.rig else { return };
        page.playing = false;
        page.show();
        if page.adds {
            page.hand = Hand::New { from: at };
            return;
        }
        let rig = &page.rig;
        // The ends of the chosen bone come first.
        let chosen = page.bone().filter(|_| matches!(page.chosen, Some(Chosen::Bone(_))));
        if let Some(bone) = &chosen {
            let [a, b] = rig.ends(bone);
            let long = a.distance(b) > near;
            if b.distance(at) < near && long {
                let helps = rig.pulled(bone, b).is_some();
                page.hand = match (page.moves, helps) {
                    (false, _) => Hand::Reach { bone: bone.clone() },
                    (true, true) => Hand::Pull { bone: bone.clone() },
                    (true, false) => Hand::Turn { bone: bone.clone(), was: rig.stands(bone), from: at },
                };
                return;
            }
            if a.distance(at) < near {
                page.hand = Hand::Move { bone: bone.clone(), was: rig.stands(bone), from: at };
                return;
            }
        }
        if let Some(bone) = rig.bone_at(at, near) {
            let [a, b] = rig.ends(&bone);
            let was = rig.stands(&bone);
            page.hand = if a.distance(b) < near { Hand::Move { bone: bone.clone(), was, from: at } } else { Hand::Turn { bone: bone.clone(), was, from: at } };
            page.chosen = Some(Chosen::Bone(bone));
            page.key = page.key.filter(|k| k.0.is_none());
            return;
        }
        let slot = rig.character.slot_at(at).map(|i| rig.character.skeleton().slots()[i].name.clone());
        page.chosen = match slot {
            // While it moves, a picture is only a big handle for its bone.
            Some(slot) if page.moves => {
                let bone = rig.project.slot_bone(&slot).unwrap_or("root").to_string();
                page.hand = Hand::Turn { bone: bone.clone(), was: rig.stands(&bone), from: at };
                Some(Chosen::Bone(bone))
            }
            Some(slot) => {
                let i = rig.character.skeleton().slot(&slot).unwrap_or(0);
                let picture = rig.character.shown(i).and_then(|s| rig.project.picture(&slot, s));
                if let Some((was, _)) = picture {
                    page.hand = Hand::Picture { slot: slot.clone(), was, from: at, turn: self.ui.held.shift };
                }
                Some(Chosen::Picture(slot))
            }
            None => None,
        };
    }

    fn drag_picture(&mut self, slot: &str, was: Local, from: Vec2, to: Vec2, turn: bool) {
        let Some(page) = &self.rig else { return };
        let c = &page.rig.character;
        let Some(bone) = page.rig.project.slot_bone(slot) else { return };
        let way = c.bone_transform(page.rig.number(bone));
        if way.matrix2.determinant().abs() < 1e-9 || from == to {
            return;
        }
        let back = way.inverse();
        let (a, b) = (back.transform_point2(from), back.transform_point2(to));
        let middle = Vec2::new(was.x, was.y);
        let new = if turn {
            let angle = (a - middle).angle_to(b - middle).to_degrees();
            Local { rotation: was.rotation + angle, ..was }
        } else {
            Local { x: was.x + b.x - a.x, y: was.y + b.y - a.y, ..was }
        };
        let Some(picture) = c.skeleton().slot(slot).and_then(|i| c.shown(i)).map(String::from) else { return };
        self.rig_change("drag", |p| p.set_picture(slot, &picture, &new));
    }

    fn add_bone(&mut self, from: Vec2, to: Vec2, near: f32) {
        let Some(page) = &mut self.rig else { return };
        page.hand = Hand::Nothing;
        if from.distance(to) < near {
            self.message = "Drag from where the bone begins to where it ends".into();
            return;
        }
        let parent = page.bone().unwrap_or_else(|| page.rig.project.bone_names()[0].clone());
        // Close to the end of its parent it begins exactly there.
        let from = page.rig.ends(&parent).into_iter().rev().find(|e| e.distance(from) < near).unwrap_or(from);
        let way = page.rig.character.bone_transform(page.rig.number(&parent));
        if way.matrix2.determinant().abs() < 1e-9 {
            return;
        }
        let back = way.inverse();
        let (a, along) = (back.transform_point2(from), back.transform_vector2(to - from));
        let at = Local { x: a.x, y: a.y, rotation: along.to_angle().to_degrees(), ..Default::default() };
        if let Some(name) = self.rig_change("", |p| p.add_bone("bone", &parent, &at, along.length()))
            && let Some(p) = &mut self.rig
        {
            // The next one goes on from here.
            p.chosen = Some(Chosen::Bone(name));
            self.message = "The next bone goes on from here. Click + Bone again to stop".into();
        }
    }

    pub(super) fn rig_escape(&mut self) {
        match &mut self.rig {
            Some(p) if p.adds => p.adds = false,
            Some(p) if p.chosen.is_some() || p.key.is_some() => (p.chosen, p.key) = (None, None),
            _ => self.close_rig(),
        }
    }

    /// Loads pictures that are new or were painted over.
    fn rig_textures(&mut self, engine: &mut Engine) {
        let Some(page) = &mut self.rig else { return };
        let folder = page.rig.path.parent().unwrap_or(Path::new(""));
        let files: Vec<(PathBuf, bool)> = page.rig.character.skeleton().pages().iter().map(|p| (folder.join(&p.file), p.smooth)).collect();
        let same = page.pages.len() == files.len() && page.pages.iter().zip(&files).all(|(a, b)| a.0 == b.0);
        if same && self.clock % 1.0 >= self.passed {
            return;
        }
        page.pages.clear();
        for (file, smooth) in files {
            let time = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
            let known = self.rig_kit.textures.get(&file).copied();
            let texture = match known {
                Some((then, texture)) if then == time => texture,
                _ => {
                    let id = known.map_or_else(|| engine.add_texture(1, 1, &[0; 4], Filter::Smooth), |k| k.1);
                    match std::fs::read(&file).map_err(|e| e.to_string()).and_then(|b| Picture::from_png(&b)) {
                        Ok(p) => engine.replace_texture(id, p.width, p.height, &p.rgba, if smooth { Filter::Smooth } else { Filter::Sharp }),
                        Err(e) => self.message = format!("I can not show {}: {e}", file.display()),
                    }
                    self.rig_kit.textures.insert(file.clone(), (time, id));
                    id
                }
            };
            page.pages.push((file, time, texture));
        }
    }

    pub(super) fn draw_rig(&mut self, engine: &mut Engine) {
        self.rig_textures(engine);
        let (table, white) = self.rig_kit.table(engine);
        let Some(eye) = self.rig_eye() else { return };
        engine.camera = Camera::flat(eye.center, eye.window / eye.zoom);
        engine.screen = engine.camera;
        let s = self.ui.scale;
        let mouse = eye.world(self.ui.mouse * s);
        let pixel = s / eye.zoom;
        let area = self.rig_area(self.rig.as_ref().is_some_and(|p| p.moves));
        let over = area.has(self.ui.mouse);
        let Some(page) = &mut self.rig else { return };
        let mut mesh = Mesh::default();
        let ground = |mesh: &mut Mesh| {
            let half = eye.window / eye.zoom;
            let mut shapes = Shapes(mesh);
            shapes.line(Vec2::new(eye.center.x - half.x, 0.0), Vec2::new(eye.center.x + half.x, 0.0), pixel, LIT);
            shapes.line(Vec2::new(0.0, eye.center.y - half.y), Vec2::new(0.0, eye.center.y + half.y), pixel, LINE);
        };
        ground(&mut mesh);
        let part = |mesh: &mut Mesh, first: usize| {
            let count = (mesh.indices.len() - first) as u32;
            mesh.parts.push(MeshPart { texture: white, mix: Mix::Normal, dark: [0; 3], first: first as u32, count });
        };
        part(&mut mesh, 0);

        page.triangles.clear();
        page.rig.character.draw(&mut page.triangles);
        let (points, first) = (mesh.vertices.len() as u32, mesh.indices.len() as u32);
        mesh.vertices.extend(page.triangles.vertices.iter().map(|v: &Vertex| MeshVertex { place: v.position, uv: v.uv, color: v.color }));
        mesh.indices.extend(page.triangles.indices.iter().map(|i| i + points));
        mesh.parts.extend(page.triangles.batches.iter().map(|b| MeshPart {
            texture: page.pages.get(b.page as usize).map_or(white, |p| p.2),
            mix: match b.blend {
                Paint::Normal => Mix::Normal,
                Paint::Additive => Mix::Add,
                Paint::Multiply => Mix::Multiply,
                Paint::Screen => Mix::Screen,
            },
            dark: b.dark,
            first: b.first_index + first,
            count: b.index_count,
        }));

        let first = mesh.indices.len();
        let mut shapes = Shapes(&mut mesh);
        let chosen = match &page.chosen {
            Some(Chosen::Bone(b)) => Some(b.clone()),
            _ => None,
        };
        let under = if over && matches!(page.hand, Hand::Nothing) { page.rig.bone_at(mouse, 9.0 * pixel) } else { None };
        // While it plays, only the character itself is shown.
        let mut names = if page.playing { Vec::new() } else { page.rig.project.bone_names() };
        // The chosen one on top of all others.
        names.sort_by_key(|n| chosen.as_ref() == Some(n));
        for bone in &names {
            let [a, b] = page.rig.ends(bone);
            let on = chosen.as_ref() == Some(bone);
            let color = match () {
                _ if on => LEMON,
                _ if under.as_ref() == Some(bone) => TEXT,
                _ => [190, 194, 186, 150],
            };
            let dark = [16, 18, 14, color[3]];
            if a.distance(b) > pixel {
                let out = (b - a).normalize_or_zero() * pixel * 1.5;
                shapes.bone(a - out, b + out, 6.2 * pixel, dark);
                shapes.bone(a, b, 4.6 * pixel, color);
            }
            shapes.disc(a, 4.6 * pixel, dark);
            shapes.disc(a, 3.4 * pixel, color);
            if on && a.distance(b) > pixel {
                shapes.disc(b, 5.2 * pixel, dark);
                shapes.disc(b, 4.0 * pixel, TEXT);
            }
        }
        if let (Some(Chosen::Picture(slot)), false) = (&page.chosen, page.playing) {
            let corners = frame_of(&page.rig, slot);
            for (a, b) in corners.iter().flat_map(|c| (0..4).map(|i| (c[i], c[(i + 1) % 4]))) {
                shapes.line(a, b, 1.5 * pixel, LEMON);
            }
        }
        if let Hand::New { from } = page.hand {
            shapes.bone(from, mouse, 4.6 * pixel, LEMON);
        }
        if mesh.indices.len() > first {
            part(&mut mesh, first);
        }
        let table = engine.berries.table_mut(table);
        table.clear();
        table.add(0.0, 0.0);
        table.mesh = Some(mesh);
    }
}

/// The corners of the picture that a slot shows.
fn frame_of(rig: &Rig, slot: &str) -> Option<[Vec2; 4]> {
    let c = &rig.character;
    let shown = c.shown(c.skeleton().slot(slot)?)?;
    let (at, size) = rig.project.picture(slot, shown)?;
    let way = c.bone_transform(rig.number(rig.project.slot_bone(slot)?));
    let half = size * Vec2::new(at.scale_x, at.scale_y) * 0.5;
    let turn = Vec2::from_angle(at.rotation.to_radians());
    let corners = [Vec2::new(-1.0, -1.0), Vec2::new(1.0, -1.0), Vec2::new(1.0, 1.0), Vec2::new(-1.0, 1.0)];
    Some(corners.map(|k| way.transform_point2(Vec2::new(at.x, at.y) + turn.rotate(k * half))))
}
