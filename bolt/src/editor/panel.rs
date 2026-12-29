//! The right side: everything that can be changed about a berry or the game.

use super::body::Form;
use super::ready;
use super::*;
use boltberry_script::{Align as Side, Body, KindInfo, PIVOT, Press, STRETCH, TINT};

#[path = "effects_part.rs"]
pub(super) mod effects_part;
#[path = "menu_part.rs"]
mod menu_part;
#[path = "lens_part.rs"]
mod lens_part;
#[path = "transform.rs"]
pub(super) mod transform;

pub(super) const ROW: f32 = 19.0;
const LABEL: f32 = 60.0;
pub(super) const FAR: f32 = 4.0;
/// The free program of the same makers for characters with bones.
pub(super) const OSTEON: &str = "https://github.com/Divyash93/Osteon2D/releases/latest";

/// Goes down line by line.
pub(super) struct Flow {
    pub x: f32,
    pub y: f32,
    pub wide: f32,
}

impl Flow {
    pub fn row(&mut self, high: f32) -> Rect {
        let r = Rect::new(self.x, self.y, self.wide, high);
        self.y += high + FAR;
        r
    }

    /// A name on the left, and the place next to it.
    pub fn named(&mut self, ui: &mut Ui, name: &str) -> Rect {
        self.with_cross(ui, name, false).0
    }

    /// The same. If `cross` is true, a × shows up next to the name under the mouse. The second
    /// answer says if it was pressed.
    pub(super) fn with_cross(&mut self, ui: &mut Ui, name: &str, cross: bool) -> (Rect, bool) {
        const CROSS: f32 = 13.0;
        let r = self.row(ROW);
        if ui.flashes(name, r) {
            ui.round(Rect::new(r.at.x - 6.0, r.at.y, r.size.x + 12.0, r.size.y), LEMON_DEEP, ROUND);
        }
        let shows = cross && ui.over(r);
        let text = ui.fit(name, SMALL, LABEL - if shows { CROSS + 6.0 } else { 6.0 });
        ui.text(&text, r.at.x, r.middle().y, SMALL, DIM, Align::Left);
        let button = Rect::new(r.at.x + LABEL - CROSS - 4.0, r.at.y + 3.0, CROSS, r.size.y - 6.0);
        let pressed = shows && ui.sign_button(button, Some(Sign::Cross), "", Style::Ghost);
        (Rect::new(r.at.x + LABEL, r.at.y, r.size.x - LABEL, r.size.y), pressed)
    }

    /// The first line of a part.
    pub fn head(&mut self, ui: &mut Ui, name: &str, color: Color) {
        let r = self.row(16.0);
        let text = ui.fit(name, 12.0, self.wide);
        ui.strong(&text, r.at.x, r.middle().y, 12.0, color, Align::Left);
    }

    /// Between two parts.
    pub fn line(&mut self, ui: &mut Ui) {
        self.y += 7.0;
        ui.rect(Rect::new(self.x - 12.0, self.y, self.wide + 24.0, 1.0), LINE);
        self.y += 7.0;
    }

    pub fn title(&mut self, ui: &mut Ui, sign: Sign, name: &str) {
        self.line(ui);
        let r = self.row(15.0);
        ui.sign(sign, r.at.x + 6.0, r.middle().y, false, DIM);
        ui.strong(name, r.at.x + 18.0, r.middle().y, SMALL, TEXT, Align::Left);
    }

    pub fn note(&mut self, ui: &mut Ui, text: &str) {
        self.y += ui.lines(text, self.x, self.y, TINY, self.wide, FAINT) + FAR;
    }
}

/// Splits off a button on the right.
pub(super) fn with_button(r: Rect, wide: f32) -> (Rect, Rect) {
    (
        Rect::new(r.at.x, r.at.y, r.size.x - wide - 5.0, r.size.y),
        Rect::new(r.end().x - wide, r.at.y, wide, r.size.y),
    )
}

/// Places for buttons side by side. Longer words get more space.
pub(super) fn share(ui: &Ui, r: Rect, words: &[&str]) -> Vec<Rect> {
    const GAP: f32 = 4.0;
    let wide: Vec<f32> = words.iter().map(|w| ui.width(w, SMALL)).collect();
    let more = (r.size.x - GAP * (words.len() - 1) as f32 - wide.iter().sum::<f32>()) / words.len() as f32;
    let mut x = r.at.x;
    let one = |w: &f32| {
        let place = Rect::new(x, r.at.y, w + more, r.size.y);
        x += w + more + GAP;
        place
    };
    wide.iter().map(one).collect()
}

/// Colours that go well together.
pub(super) const COLORS: [[u8; 3]; 16] = [
    [255, 255, 255], [170, 170, 185], [90, 92, 110], [30, 30, 40], [255, 90, 90], [255, 150, 70], [255, 205, 60], [190, 225, 80],
    [90, 210, 120], [70, 210, 200], [90, 180, 255], [100, 120, 255], [170, 110, 255], [240, 110, 220], [255, 160, 190], [160, 110, 75],
];

fn numbers(setting: Option<&str>) -> Vec<f32> {
    setting.unwrap_or("").split([' ', ',']).filter_map(|n| n.trim().parse().ok()).collect()
}

fn inside_quotes(setting: Option<&str>) -> &str {
    setting.unwrap_or("").trim().trim_matches('"')
}

/// Values that every berry with physics has. They are shown in one line, or not at all.
const PHYSICS: [&str; 3] = ["vx", "vy", "ground"];

/// With what a berry touches, as its script says it.
fn form_of(kind: &KindInfo) -> Form {
    let two = kind.half.unwrap_or_default().map(|h| h * 2.0);
    match (kind.box_given, kind.capsule, kind.reach_given) {
        _ if !kind.corners.is_empty() => Form::Free,
        (true, true, _) => Form::Capsule(two),
        (true, false, _) => Form::Box(two),
        (_, _, true) => Form::Circle(kind.reach),
        _ => Form::Auto,
    }
}

/// How much one click on + changes a value.
fn step_of(value: f32) -> f32 {
    if value.abs() >= 100.0 { 10.0 } else { 1.0 }
}

impl Editor {
    pub(super) fn panel(&mut self) {
        let size = self.ui.size;
        let out = self.is_out(docks::Part::Side);
        let r = match self.window_of(docks::Part::Side).filter(|_| out) {
            Some(window) => Rect::new(window.at.x, window.at.y, window.size.x, window.size.y - BAR),
            None if self.alone || out => return,
            None => Rect::new(size.x - self.wide(), TOP, self.wide(), size.y - TOP - BAR),
        };
        self.ui.rect(r, PANEL);
        self.ui.rect(Rect::new(r.at.x, r.at.y, 1.0, r.size.y), LINE);
        let r = self.side_head(docks::Part::Side, r);
        let down = self.ui.scroll("panel", r, self.panel_high);
        self.ui.only_in(r);
        let mut f = Flow { x: r.at.x + 12.0, y: r.at.y + 9.0 - down, wide: r.size.x - 24.0 };
        let top = f.y;
        if self.panel_of != self.about {
            // What was open belongs to another berry.
            self.panel_of = self.about.clone();
            (self.adding, self.picker.open, self.open.list) = (false, None, None);
            self.wanted.clear();
        }
        let part = self.outline.iter().find(|p| p.1.name == self.about && !p.1.effect).cloned();
        let kind = self.about.as_ref().and_then(|n| self.program().kinds.iter().find(|k| k.name == *n).or(self.piece(n))).cloned();
        match (part, kind) {
            _ if self.broken.is_some() => f.note(&mut self.ui, "The script has a mistake. Correct it first, then you can go on here."),
            _ if self.painter.on => self.painter_panel(&mut f),
            _ if !self.many().is_empty() => self.many_part(&mut f),
            (Some((path, part)), Some(kind)) => {
                self.berry_part(&mut f, path, &part, &kind);
            }
            (part, None) if self.about.is_none() => self.game_part(&mut f, part),
            _ => {}
        }
        self.panel_high = f.y - top + 24.0;
        self.ui.free();
        if let Some(lit) = self.ui.flash_at.take()
            && !(r.at.y + 20.0..r.end().y - 40.0).contains(&lit.at.y)
        {
            // Something was searched for that is further down.
            *self.ui.scrolls.entry("panel".into()).or_default() += lit.at.y - r.at.y - r.size.y * 0.3;
        }
    }

    /// The berries that are chosen in the scene.
    fn selected_part(&mut self, f: &mut Flow, kind: &KindInfo) {
        let count = self.selected.len();
        if count == 0 {
            return;
        }
        let title = if count == 1 { "Only this one".into() } else { format!("{count} berries chosen") };
        self.small_title(f, &title);
        if count > 1 {
            self.order_part(f);
        }
        self.transform_part(f, kind);
        if let [i] = self.selected[..] {
            let values = self.shown[i].values.clone();
            let set = self.scene.placed[i].values.clone();
            // Hidden values, like the time of an `every 1 seconds`, have a space in the name.
            let own = kind.columns.iter().enumerate().filter(|(c, (name, _))| {
                let physics = kind.body == Body::Physics && PHYSICS.contains(&name.as_str());
                *c > ANGLE && !name.contains(' ') && name != "busy" && !physics && !STRETCH.iter().chain(&PIVOT).chain(&TINT).any(|s| s.0 == *name)
            });
            for (column, (name, _)) in own {
                let mut own_words = self.scene.placed[i].words.iter();
                let given = set.iter().any(|v| v.0 == *name) || own_words.any(|w| w.0 == *name);
                let (r, back) = f.with_cross(&mut self.ui, name, given);
                if back {
                    let name = name.clone();
                    self.later(move |e, g| {
                        let message = format!("{name} is like in all others again");
                        e.apply(g, "", &message, false, |d| d.own_value(i, &name, None));
                    });
                }
                if kind.is_text(column) {
                    let now = boltberry_script::words_of(values[column]);
                    if let Some(typed) = self.ui.field(&format!("this {name}"), r, &now, false)
                        && typed.done
                        && *typed.text != *now
                    {
                        let (name, new) = (name.clone(), typed.text.replace('"', ""));
                        self.later(move |e, g| {
                            let message = format!("Only this one: {name} = \"{new}\"");
                            e.apply(g, "", &message, false, |d| d.own_words(i, &name, &new));
                        });
                    }
                    continue;
                }
                if let Some(new) = self.ui.number(&format!("this {name}"), r, values[column], step_of(values[column]), !given) {
                    let name = name.clone();
                    self.later(move |e, g| {
                        let message = format!("Only this one: {name} = {}", number_text(new));
                        e.apply(g, &format!("this {name}"), &message, false, |d| d.own_value(i, &name, Some(new)));
                    });
                }
            }
        }
        if let ([i], Body::Physics) = (&self.selected[..], kind.body) {
            self.first_speed(f, *i, kind);
        }
        self.chosen_buttons(f);
        self.small_title(f, &format!("For every {}", kind.name));
    }

    /// How fast this one moves at the start.
    fn first_speed(&mut self, f: &mut Flow, i: usize, kind: &KindInfo) {
        let given = |name: &str| self.scene.placed[i].values.iter().any(|v| v.0 == name);
        let any = given("vx") || given("vy");
        let (r, back) = f.with_cross(&mut self.ui, "vx, vy", any);
        if back {
            self.later(move |e, g| {
                let make = |d: &mut Draft| d.own_value(i, "vx", None).and_then(|_| d.own_value(i, "vy", None));
                e.apply(g, "", "It starts like all others again", false, make);
            });
        }
        for (half, name) in ["vx", "vy"].into_iter().enumerate() {
            let Some(column) = kind.columns.iter().position(|c| c.0 == name) else { continue };
            let value = self.shown[i].values[column];
            if let Some(new) = self.ui.number(&format!("this {name}"), r.column(half, 2), value, 10.0, !any) {
                self.later(move |e, g| {
                    let message = format!("Only this one starts with {name} = {}", number_text(new));
                    e.apply(g, &format!("this {name}"), &message, false, |d| d.own_value(i, name, Some(new)));
                });
            }
        }
        if self.ui.over(r) {
            self.hint = "Its speed at the start: to the right, and up".into();
        }
    }

    /// Changes one setting of a berry, or of the game.
    pub(super) fn set(&mut self, part: Option<&str>, name: &str, to: Option<String>) {
        let (part, name) = (part.map(String::from), name.to_string());
        let message = match &to {
            Some(to) => format!("{name} {to}"),
            None => format!("{name} is automatic again"),
        };
        let group = format!("{} {name}", part.as_deref().unwrap_or("game"));
        self.change(&group, message, move |d| d.put(part.as_deref(), &name, to.as_deref()));
    }

    fn berry_part(&mut self, f: &mut Flow, path: PathBuf, part: &Part, kind: &KindInfo) {
        let name = kind.name.clone();
        let of = |what: &str| format!("{name} {what}");
        // Its name, and what can be done with all of it.
        let r = f.row(ROW + 1.0);
        let buttons = Rect::new(r.end().x - 66.0, r.at.y, 66.0, r.size.y);
        let button = |i: usize| Rect::new(buttons.at.x + 3.0 + i as f32 * 21.0, r.at.y, 21.0, r.size.y);
        let field = Rect::new(r.at.x, r.at.y, r.size.x - buttons.size.x, r.size.y);
        if self.ui.over(field) {
            self.hint = if part.piece { "The name of this piece" } else { "Its name. It changes in all scripts" }.into();
        }
        if let Some(typed) = self.ui.field(&of("name"), field, &name, false)
            && typed.done
            && typed.text.trim() != name
        {
            let (old, new) = (name.clone(), typed.text.trim().to_string());
            self.later(move |e, g| {
                let message = format!("{old} is called {new} now, in all scripts");
                let about = e.about.take();
                if e.apply(g, "", &message, true, |d| d.rename_berry(&old, &new)) {
                    e.about = Some(new);
                } else {
                    e.about = about;
                }
            });
        }
        for (i, (sign, help)) in [(Sign::Code, "Open its script"), (Sign::Copy, "A new berry like this one"), (Sign::Trash, "Delete it, and everywhere it stands")].into_iter().enumerate() {
            if self.ui.over(button(i)) {
                self.hint = help.into();
            }
            if self.ui.sign_button(button(i), Some(sign), "", Style::Ghost) {
                let (berry, piece, path, line) = (name.clone(), part.piece, path.clone(), part.lines[0]);
                match i {
                    0 => self.later(move |e, _| e.open_script(path, line)),
                    1 => self.later(move |e, g| e.copy_kind(g, &berry)),
                    _ => self.later(move |e, g| e.delete_kind(g, &berry, piece)),
                }
            }
        }

        if self.adding {
            return self.add_part(f, part, kind);
        }
        if part.piece {
            let users = self.outline.iter().filter(|p| p.1.uses().contains(&name.as_str())).filter_map(|p| p.1.name.as_deref());
            let users: Vec<&str> = users.collect();
            let words = if users.is_empty() { "No berry uses this piece yet.".into() } else { format!("Used by {}.", users.join(", ")) };
            f.note(&mut self.ui, &words);
        } else {
            self.selected_part(f, kind);
        }
        if !part.uses().is_empty() || self.wants("pieces") {
            self.pieces_part(f, part);
        }
        self.looks_part(f, part, kind);
        self.lens_part(f, part, kind);
        self.menu_part(f, part, kind);
        self.body_part(f, part, kind);
        self.water_part(f, part, kind);
        self.berry_eye_part(f, part, kind);
        self.screen_place_part(f, part, kind);
        if kind.machine && self.section(f, Sign::Machine, "States", true, &kind.states.len().to_string()) {
            let r = f.row(ROW);
            if self.ui.over(r) {
                self.hint = kind.states.join(", ");
            }
            if self.ui.sign_button(r, Some(Sign::Machine), "Show its states", Style::Plain) {
                self.open_states();
            }
        }
        let values = part.values.len() + part.words.len() + self.given_values(part).len();
        if (values > 0 || self.wants("values")) && self.section(f, Sign::Values, "Values", true, &values.to_string()) {
            self.values_part(f, Some(&name), part);
        }

        f.y += 4.0;
        self.ui.rect(Rect::new(f.x - 12.0, f.y, f.wide + 24.0, 1.0), LINE);
        f.y += 8.0;
        let r = f.row(ROW + 2.0);
        if self.ui.over(r) {
            self.hint = "Light, a label, animations, more settings, and things it can do".into();
        }
        if self.ui.sign_button(r, Some(Sign::Plus), "Add something", Style::Plain) {
            self.adding = true;
        }
    }

    /// Was this line added, though the script does not say it yet?
    pub(super) fn wants(&self, line: &str) -> bool {
        self.wanted.contains(&line)
    }

    pub(super) fn copy_kind(&mut self, engine: &mut Engine, berry: &str) {
        let mut new = String::new();
        let done = self.apply(engine, "", "", true, |d| {
            new = d.free_name(berry);
            d.copy_berry(berry, &new)
        });
        if done {
            self.message = format!("{new} is a copy of {berry}");
            (self.about, self.brush, self.selected) = (Some(new), None, Vec::new());
        }
    }

    pub(super) fn delete_kind(&mut self, engine: &mut Engine, berry: &str, piece: bool) {
        let message = format!("{berry} is gone. Ctrl+Z brings it back");
        let before = (self.about.take(), std::mem::take(&mut self.selected), self.brush.take());
        if !self.apply(engine, "", &message, true, |d| if piece { d.delete_piece(berry) } else { d.delete_berry(berry) }) {
            (self.about, self.selected, self.brush) = before;
        }
    }

    /// Everything that this berry does not have yet.
    fn add_part(&mut self, f: &mut Flow, part: &Part, kind: &KindInfo) {
        let name = kind.name.clone();
        let is_text = kind.text.is_some();
        let bones = matches!(kind.picture, boltberry_script::Picture::Bones(_));
        let r = f.row(ROW);
        if self.ui.sign_button(Rect::new(r.at.x, r.at.y, 58.0, r.size.y), Some(Sign::Back), "Back", Style::Plain) {
            (self.adding, self.asking) = (false, None);
        }
        if let Some(i) = self.asking {
            let ready = ready_at(i);
            f.note(&mut self.ui, &format!("{} Which berry?", ready.name));
            let mut others: Vec<String> = self.program().kinds.iter().filter(|k| k.text.is_none() && !k.built_in).map(|k| k.name.clone()).collect();
            if ready.lines.starts_with("touch") {
                // Touching a piece means every berry that uses it.
                others.extend(self.pieces.iter().map(|p| p.name.clone()));
            }
            for other in others.into_iter().filter(|o| *o != name) {
                if self.ui.button(f.row(ROW), &other, Style::Plain) {
                    let berry = name.clone();
                    self.later(move |e, g| e.add_ready(g, &berry, i, &other));
                }
            }
            return;
        }
        self.ui.text(&format!("What should {name} get?"), r.at.x + 68.0, r.middle().y, SMALL, DIM, Align::Left);

        // What it is, when there is room for it, and what is written into the script.
        type More = (bool, Sign, &'static str, &'static str, &'static str, Option<(&'static str, &'static str)>);
        let still = kind.body == Body::None;
        let lens = kind.lens.is_some();
        let plain = !is_text && !bones && !lens && !matches!(kind.picture, boltberry_script::Picture::Video(_));
        let grounded = !kind.fixed && !kind.clear && kind.parallax == [1.0; 2] && kind.endless == [0.0; 2];
        let free = kind.stands.is_none();
        let is_water = kind.water.is_some();
        let lit = !kind.fixed && !kind.clear;
        let world = kind.parallax == [1.0; 2] && kind.endless == [0.0; 2];
        let looks: [More; 14] = [
            (!lens && !part.piece && kind.tool.is_none() && !kind.label, Sign::Camera, "Camera", "It shows what one more camera sees: half of the screen, a small map, or a television", "lens", None),
            (!is_text && !lens && !part.piece && part.setting("label").is_none(), Sign::File, "Label", "Words on it, like on a button", "label", Some(("label", "\"Label\""))),
            (matches!(kind.picture, boltberry_script::Picture::File(_)) && kind.frames.is_none(), Sign::Video, "Animation", "Its picture has frames side by side", "frames", None),
            (grounded && !is_water && kind.stands.is_none(), Sign::Front, "Stands", "Whoever is lower on the screen is in front. For games seen from above, like a player behind a tree", "stands", Some(("stands", ""))),
            (plain && !is_water && kind.corners_stay.is_none(), Sign::Screen, "Corners", "They keep their size when the picture is stretched. For buttons and boxes", "corners", Some(("corners", "8"))),
            (is_text && kind.wide.is_none(), Sign::File, "Line length", "Longer words go on in the next line", "wide", Some(("wide", "300"))),
            (is_text && kind.letters.is_none(), Sign::Clock, "Letter by letter", "The words come as if somebody writes them", "letters", Some(("letters", "30"))),
            (kind.light.is_none(), Sign::Light, "Light", "It shines. Make the game dark in \"Project settings\" to see it", "light", Some(("light", "200"))),
            (lit && world && !is_text && !is_water && !kind.shadow, Sign::Onion, "Shadow", "Lamps can not shine through it. For walls, trees and people", "shadow", Some(("shadow", ""))),
            (lit && plain && kind.picture != boltberry_script::Picture::Square && kind.relief.is_none(), Sign::Tiles, "Relief", "Lamps shine on it from one side, so it does not look flat", "relief", Some(("relief", ""))),
            (world && kind.trail.is_none(), Sign::Bolt, "Trail", "A smooth line behind it that fades, like behind a sword or a falling star", "trail", Some(("trail", "0.4"))),
            (kind.stream.is_none(), Sign::Sparks, "Particles", "It leaves smoke, fire or something else behind", "stream", None),
            (!is_water && !lens && !part.piece, Sign::Drop, "Water", "A lake with waves. It mirrors what is above it, and who falls into it makes rings", "water", Some(("water", ""))),
            (!is_water && !lens && kind.shader.is_none(), Sign::Code, "Shader", "Your own file that works out the colour of every pixel", "shader", None),
        ];
        let no_tool = kind.tool.is_none() && !is_text && !is_water && !bones && !lens && !part.piece;
        let menus: [More; 6] = [
            (no_tool, Sign::Click, "Slider", "The player changes a value with it, by mouse, arrow keys or gamepad", "slider", None),
            (no_tool, Sign::Click, "Switch", "Turns a value on and off: 1 and 0", "switch", None),
            (no_tool, Sign::Click, "Bar", "Shows how big a value is, like health", "bar", None),
            (no_tool, Sign::Click, "Text field", "The player writes words into it, like a name", "field", None),
            (no_tool, Sign::Click, "Options", "The player chooses one of a few, like easy, normal or hard", "options", None),
            (kind.round.is_none() && !is_text && !is_water && matches!(kind.picture, boltberry_script::Picture::Ball | boltberry_script::Picture::Square | boltberry_script::Picture::Camera(_)), Sign::Screen, "Round corners", "A box with round corners in one color, for buttons and panels", "round", Some(("round", "10"))),
        ];
        let more: [More; 13] = [
            (!lens && !kind.fixed && kind.seen_by.is_empty() && self.program().kinds.iter().any(|k| k.lens.is_some()), Sign::Camera, "Seen by one camera", "Only the cameras that you choose show it, like a mark on a small map", "seen", None),
            (kind.wind.is_none() && free && !is_text, Sign::Follow, "Wind", "It blows everything with physics that is in its box: fans, jump pads, streams of air", "wind", Some(("wind", "900 90"))),
            (kind.magnet.is_none() && free && !is_text, Sign::Magnet, "Magnet", "It pulls everything with physics that is near, or pushes it away", "magnet", Some(("magnet", "1500 200"))),
            (!kind.machine && !part.piece && !is_text, Sign::Machine, "States", "What it can do, like stand, walk and jump, one at a time, and when it changes", "states", None),
            (!kind.fixed && free && !is_water, Sign::Screen, "Fixed on screen", "It stays at its place on the screen when the camera moves. For scores and buttons", "place", Some(("fixed", ""))),
            (still && free && !lens && !is_water && !kind.fixed && kind.parallax == [1.0; 2], Sign::World, "Parallax", "For backgrounds: it moves slower than the world, as if it were far away", "place", Some(("parallax", "0.5"))),
            (still && free && !lens && !is_water && !is_text && !bones && kind.endless == [0.0; 2], Sign::Repeat, "Without an end", "It is drawn again and again to the left and right, like hills in the background", "place", Some(("endless", ""))),
            (!kind.clear && free && !is_water, Sign::Eye, "Always clear", "The screen effects do not change it, so a score stays sharp and bright", "place", Some(("clear", ""))),
            (!kind.choice, Sign::Click, "In a menu", "It can be chosen with the arrow keys, a gamepad or the mouse. Its script asks: if clicked", "place", Some(("choice", ""))),
            (kind.press.is_none() && !is_water, Sign::Keys, "Button for fingers", "While a finger or the mouse is on it, a key is down, like space. For phones", "place", Some(("press", "space"))),
            (!kind.always, Sign::Clock, "In a pause", "It goes on while the game stands still with: paused = 1", "place", Some(("always", ""))),
            (part.values.is_empty(), Sign::Values, "Value", "A number of its own, like speed or lives", "values", None),
            (part.uses().is_empty() && (!part.piece || self.pieces.len() > 1), Sign::Piece, "Piece", "Something that many berries share", "pieces", None),
        ];
        for (title, all) in [("Looks", &looks[..]), ("For menus", &menus[..]), ("Settings", &more[..])] {
            let all: Vec<&More> = all.iter().filter(|m| m.0).collect();
            if all.is_empty() {
                continue;
            }
            self.small_title(f, title);
            let shown: Vec<(Sign, &str, &str)> = all.iter().map(|m| (m.1, m.2, m.3)).collect();
            if let Some(i) = self.button_list(f, &shown) {
                let (.., label, help, line, setting) = *all[i];
                self.adding = false;
                self.wanted.push(line);
                let section = match line {
                    "label" | "frames" | "stands" | "corners" => "Looks",
                    "light" | "stream" | "shader" | "shadow" | "relief" | "trail" => "Light and effects",
                    "water" => "Water",
                    "lens" => "Camera",
                    "slider" | "switch" | "bar" | "field" | "options" | "round" | "wide" | "letters" => "Menu",
                    "wind" | "magnet" => "Physics",
                    "values" => "Values",
                    "pieces" => "Pieces",
                    _ => "On the screen",
                };
                self.desk.folds.insert(section.into(), true);
                self.ui.light_up(label);
                if matches!(line, "stream" | "shader") {
                    self.open.list = Some(line);
                }
                if line == "states" {
                    self.add_states(&name);
                } else if matches!(line, "slider" | "switch" | "bar" | "field" | "options") {
                    let berry = name.clone();
                    self.change("", format!("{name}: {help}"), move |d| d.control(&berry, line));
                } else if line == "lens" {
                    let berry = name.clone();
                    let first = self.program().kinds.iter().find(|k| k.name != name && !k.fixed && !k.built_in && k.text.is_none()).map(|k| k.name.clone());
                    self.wanted.pop();
                    self.change("", format!("{name}: {help}"), move |d| d.camera(&berry, first.as_deref().unwrap_or("0 0")));
                } else if line == "water" {
                    let berry = name.clone();
                    self.change("", format!("{name}: {help}"), move |d| d.water(&berry));
                } else if let Some((setting, to)) = setting {
                    let berry = name.clone();
                    self.change("", format!("{name}: {help}"), move |d| d.put(Some(&berry), setting, Some(to)));
                }
            }
        }
        if !part.piece && !bones && !is_text {
            self.small_title(f, "Character with bones");
            let all = [
                (Sign::Bones, "Walking person", "A ready person with bones: it can stand, walk and jump. Change everything as you like"),
                (Sign::Bones, "Own bones", "A new character. You draw its bones and put your pictures on them"),
            ];
            if let Some(i) = self.button_list(f, &all) {
                self.adding = false;
                let berry = name.clone();
                self.later(move |e, g| e.new_rig(g, &berry, i == 0));
            }
        }
        self.small_title(f, "Make it do something");
        let levels = !self.program().levels.is_empty();
        // A piece can not be made, only a berry.
        let all: Vec<_> = ready::all(levels).into_iter().filter(|r| !part.piece || r.1.game.is_empty()).collect();
        let shown: Vec<(Sign, &str, &str)> = all.iter().map(|(_, r)| (r.sign, r.name, r.help)).collect();
        if let Some(at) = self.button_list(f, &shown) {
            let (i, ready) = all[at];
            if ready.asks {
                self.asking = Some(i);
            } else {
                let berry = name;
                self.later(move |e, g| e.add_ready(g, &berry, i, ""));
            }
        }
    }

    pub(super) fn small_title(&mut self, f: &mut Flow, title: &str) {
        f.y += FAR;
        let r = f.row(13.0);
        self.ui.text(title, r.at.x, r.middle().y, TINY, FAINT, Align::Left);
    }

    /// If it stays on the screen, how far away it is, and more that only some berries need.
    fn screen_place_part(&mut self, f: &mut Flow, part: &Part, kind: &KindInfo) {
        let name = kind.name.clone();
        let far = kind.parallax != [1.0; 2] || part.setting("parallax").is_some();
        let endless = kind.endless != [0.0; 2];
        let flags = [
            (kind.fixed, "fixed", Sign::Screen, "Fixed on screen", "It stays at its place on the screen when the camera moves. For scores and buttons"),
            (endless, "endless", Sign::Repeat, "Without an end", "It is drawn again and again to the left and right, like hills in the background"),
            (kind.clear, "clear", Sign::Eye, "Always clear", "The screen effects do not change it, so a score stays sharp and bright"),
            (kind.choice, "choice", Sign::Click, "In a menu", "It can be chosen with the arrow keys, a gamepad or the mouse. Its script asks: if clicked"),
            (kind.press.is_some(), "press", Sign::Keys, "Button for fingers", "While a finger or the mouse is on it, this key is down. In the script: press space"),
            (kind.always, "always", Sign::Clock, "In a pause", "It goes on while the game stands still with: paused = 1"),
        ];
        let inside = part.setting("inside").map(str::to_string);
        let seen = !kind.seen_by.is_empty() || self.wants("seen");
        let count = flags.iter().filter(|f| f.0).count() + far as usize + inside.is_some() as usize + seen as usize;
        if count == 0 || !self.section(f, Sign::Screen, "On the screen", true, &count.to_string()) {
            return;
        }
        self.seen_part(f, part, kind);
        if far {
            self.explained(f, "For backgrounds: 1 moves like the world, 0.3 looks far away, 0 stands still. More than 1 is in front", |e, f| {
                e.two_numbers(f, Some(part), "Parallax", "parallax", kind.parallax, 0.05, [-10.0, 10.0]);
            });
        }
        if let Some(inside) = inside {
            let (r, gone) = f.with_cross(&mut self.ui, "Seen inside", true);
            if self.ui.over(r) {
                self.hint = "It is only seen in the box of this berry. For lists that scroll, and windows".into();
            }
            if gone {
                self.set(Some(&name), "inside", None);
            }
            if let Some(typed) = self.ui.field(&format!("{name} inside"), r, &inside, false)
                && typed.done
                && !typed.text.trim().is_empty()
                && typed.text.trim() != inside
            {
                self.set(Some(&name), "inside", Some(typed.text.trim().to_string()));
            }
        }
        for (_, flag, sign, label, help) in flags.into_iter().filter(|f| f.0) {
            self.one_flag(f, &name, flag, true, sign, label, help);
        }
        if let Some(press) = kind.press {
            let word = self.press_word(press);
            let r = f.named(&mut self.ui, "Its key");
            if self.ui.over(r) {
                self.hint = "A key like space, or a name from Keys like jump. Then press Enter".into();
            }
            if let Some(typed) = self.ui.field("press key", r, &word, false)
                && typed.done
                && !typed.text.trim().is_empty()
                && typed.text.trim() != word
            {
                self.set(Some(&name), "press", Some(typed.text.trim().to_string()));
            }
        }
    }

    fn add_ready(&mut self, engine: &mut Engine, berry: &str, i: usize, other: &str) {
        let ready = ready_at(i);
        self.asking = None;
        let size = self.looks_big(berry);
        let name = ready.name.replace("...", other);
        let message = format!("{berry}: {name}. See its script for how it works, or change it there");
        self.apply(engine, "", &message, true, |d| d.give(berry, ready, other, size));
    }

    /// What a character with bones can do, and what it wears.
    fn moving_part(&mut self, f: &mut Flow, part: &Part, kind: &KindInfo) {
        if let boltberry_script::Picture::Bones(i) = kind.picture
            && let Some(puppet) = self.play.pictures.puppets.get(i)
        {
            let names: Vec<_> = puppet.rig.skeleton.animation_names().collect();
            let skins: Vec<String> = puppet.rig.skeleton.skin_names().map(str::to_string).collect();
            if let Some(first) = names.first() {
                let text = format!("In the script: animate \"{first}\", or animate \"{first}\" once. It can: {}", names.join(", "));
                f.note(&mut self.ui, &text);
            }
            self.explained(f, "Seconds from one animation to the next one. 0 changes at once. In the script for one of them: animate \"run\" in 0.4", |e, f| {
                e.one_number(f, Some(part), "Blend", "blend", kind.blend.unwrap_or(0.2), 0.05, [0.0, 10.0]);
            });
            if skins.len() > 1 {
                f.note(&mut self.ui, "Skin");
                for skin in skins {
                    let mine = kind.skin.as_ref() == Some(&skin);
                    if self.ui.row(f.row(ROW), None, &skin, mine) {
                        let berry = kind.name.clone();
                        let to = (!mine).then(|| format!("\"{skin}\""));
                        self.change("", format!("{berry}: {skin}"), move |d| d.put(Some(&berry), "skin", to.as_deref()));
                    }
                }
            }
            let r = f.row(ROW);
            if self.ui.over(r) {
                self.hint = "A free program of the same makers, only for animations".into();
            }
            if self.ui.sign_button(r, Some(Sign::Bones), "Better animations: Osteon 2D", Style::Ghost) {
                home::show_page(OSTEON);
            }
        }
    }

    fn looks_part(&mut self, f: &mut Flow, part: &Part, kind: &KindInfo) {
        let name = kind.name.clone();
        let of = |what: &str| format!("{name} {what}");
        let is_text = kind.text.is_some();
        let now = part.setting("picture").unwrap_or("ball").to_string();
        let moves = part.setting("bones").or(part.setting("video")).map(|s| s.trim_matches('"').to_string());
        let word = match (&moves, is_text) {
            (Some(file), _) => file.clone(),
            (_, true) => "text".into(),
            _ => now.trim_matches('"').into(),
        };
        let word = if kind.water.is_some() { "water".to_string() } else if kind.lens.is_some() { "camera".into() } else { word };
        if !self.section(f, Sign::Drop, "Looks", true, &word) {
            return;
        }

        // What it looks like now. A click shows all that it can look like.
        const VIEW: f32 = 42.0;
        let r = f.row(VIEW);
        let view = Rect::new(r.at.x, r.at.y, VIEW, VIEW);
        let open = self.open.list == Some("picture");
        let over = self.ui.over(view);
        self.ui.framed(view, DEEP, if over || open { FAINT } else { LINE });
        let at = self.program().kinds.iter().position(|k| k.name == name);
        match at.and_then(|i| self.icon(i)) {
            Some(icon) => self.ui.icon(view.shrink(5.0), icon, kind.color),
            None if is_text => self.ui.text("Aa", view.middle().x, view.middle().y, 14.0, kind.color, Align::Center),
            None => self.ui.sign(if part.piece { Sign::Piece } else if kind.lens.is_some() { Sign::Camera } else { Sign::Bones }, view.middle().x, view.middle().y, false, DIM),
        }
        let side = Rect::new(view.end().x + 6.0, r.at.y, r.size.x - VIEW - 6.0, ROW);
        let choose = self.ui.sign_button(side, Some(if open { Sign::Opened } else { Sign::Folded }), &word, Style::Plain);
        if self.ui.over(view) || self.ui.over(side) {
            self.hint = "Choose another picture. Drop your own files into this window to use them".into();
        }
        if choose || self.ui.take_pressed(view) {
            self.open.list = (!open).then_some("picture");
        }
        let mut under = Flow { x: side.at.x, y: side.end().y + FAR, wide: side.size.x };
        let bones = matches!(kind.picture, boltberry_script::Picture::Bones(_));
        // Characters and videos would be lost.
        if bones {
            let file = inside_quotes(part.setting("bones")).to_string();
            if self.ui.sign_button(under.row(ROW), Some(Sign::Bones), "Bones and moves", Style::Plain) {
                self.later(move |e, _| e.open_rig(&file));
            }
        } else if !is_text && boltberry_script::is_drawing(now.trim_matches('"')) {
            let file = now.trim_matches('"').to_string();
            let r = under.row(ROW);
            if self.ui.over(r) {
                self.hint = "Its frames and animations come from Aseprite: every tag there is a clip here".into();
            }
            if self.ui.sign_button(r, Some(Sign::Brush), "Open in Aseprite", Style::Plain) {
                self.open_outside(&file);
            }
        } else if !is_text && kind.water.is_none() && !matches!(kind.picture, boltberry_script::Picture::Video(_) | boltberry_script::Picture::Camera(_)) {
            self.draw_button(&mut under, kind);
        }
        if open {
            self.picture_list(f, part, kind, &now, moves.is_some());
        }
        if bones {
            self.moving_part(f, part, kind);
        }

        if !is_text && now.starts_with('"') && !boltberry_script::is_drawing(now.trim_matches('"')) && moves.is_none() && (kind.frames.is_some() || self.wants("frames")) {
            let [across, down] = kind.frames.unwrap_or([1, 1]);
            let r = f.named(&mut self.ui, "Frames");
            if self.ui.over(r) {
                self.hint = "How many frames are side by side, and how many lines of them".into();
            }
            for (i, value) in [across, down].into_iter().enumerate() {
                let new = self.ui.number(&of(&format!("frames {i}")), r.column(i, 2), value as f32, 1.0, kind.frames.is_none());
                if let Some(new) = new {
                    let mut count = [across, down];
                    count[i] = new.round().clamp(1.0, 1000.0) as u32;
                    let to = match count {
                        [1, 1] => None,
                        [a, 1] => Some(a.to_string()),
                        [a, b] => Some(format!("{a} {b}")),
                    };
                    self.set(Some(&name), "frames", to);
                }
            }
            if kind.frames.is_some() {
                let speed = kind.columns.iter().find(|c| c.0 == "animate").map_or(10.0, |c| c.1);
                let r = f.named(&mut self.ui, "Speed");
                if let Some(new) = self.ui.number(&of("animate"), r, speed, 1.0, false) {
                    let berry = name.clone();
                    let message = format!("{} frames each second", number_text(new));
                    self.change(&of("animate"), message, move |d| d.value(Some(&berry), "animate", Some(new)));
                }
            }
        }
        if !is_text && !part.piece && (part.setting("label").is_some() || self.wants("label")) {
            let (r, back) = f.with_cross(&mut self.ui, "Label", part.setting("label").is_some());
            let words = inside_quotes(part.setting("label")).to_string();
            if self.ui.over(r) {
                self.hint = "Words on this berry, like on a button. { } shows a value, like {score}".into();
            }
            if back {
                let berry = name.clone();
                self.change("", format!("{name}: no label"), move |d| {
                    d.put(Some(&berry), "label", None)?;
                    d.put(Some(&berry), "font", None)
                });
            }
            if let Some(typed) = self.ui.field(&of("label"), r, &words, false)
                && typed.text != words
            {
                if typed.text.contains('"') {
                    self.message = "A label can not have a \" inside".into();
                } else {
                    self.set(Some(&name), "label", (!typed.text.is_empty()).then(|| format!("\"{}\"", typed.text)));
                }
            }
        }
        if let Some(align) = kind.text {
            let r = f.named(&mut self.ui, "Text");
            let words = inside_quotes(part.setting("text")).to_string();
            if let Some(typed) = self.ui.field(&of("text"), r, &words, false)
                && typed.text != words
            {
                let berry = name.clone();
                self.change(&of("text"), "{ } shows a value, like {score}".into(), move |d| d.text(&berry, &typed.text));
            }
            let r = f.named(&mut self.ui, "Align");
            let sides = [Side::Left, Side::Center, Side::Right];
            let words = ["left", "center", "right"];
            if let Some(i) = self.ui.choices(r, &words, sides.iter().position(|s| *s == align), |_| {}) {
                self.set(Some(&name), "align", (sides[i] != Side::Center).then(|| words[i].into()));
            }
        }
        if is_text || part.setting("label").is_some() {
            self.font_choice(f, Some(part), Some(&name));
        }

        // Size.
        let given = numbers(part.setting("size"));
        let shown = kind.size.map(|s| s.round());
        let (mut r, back) = f.with_cross(&mut self.ui, "Size", !given.is_empty());
        if !is_text {
            let (field, button) = with_button(r, 20.0);
            r = field;
            let two = given.len() == 2;
            if self.ui.over(button) {
                self.hint = if two { "One size for both ways" } else { "Its own width and height" }.into();
            }
            if self.ui.sign_button(button, Some(Sign::Size), "", if two { Style::On } else { Style::Ghost }) {
                let to = if two { number_text(shown[0].max(shown[1])) } else { format!("{} {}", shown[0], shown[1]) };
                self.set(Some(&name), "size", Some(to));
            }
        }
        if let [w, h] = given[..] {
            for (i, value) in [w, h].into_iter().enumerate() {
                if let Some(new) = self.ui.number(&of(&format!("size {i}")), r.column(i, 2), value, 1.0, false) {
                    let mut size = [w, h];
                    size[i] = new;
                    self.set(Some(&name), "size", Some(format!("{} {}", number_text(size[0]), number_text(size[1]))));
                }
            }
        } else {
            let value = given.first().copied().unwrap_or(shown[0].max(shown[1]));
            if let Some(new) = self.ui.number(&of("size"), r, value, 1.0, given.is_empty()) {
                self.set(Some(&name), "size", Some(number_text(new)));
            }
        }
        if back {
            self.set(Some(&name), "size", None);
        }
        self.colors(f, Some(&name), kind.color);
        self.explained(f, "What is in front. A berry with a higher number is drawn over the others", |e, f| {
            e.one_number(f, Some(part), "Layer", "layer", kind.layer, 1.0, [f32::MIN, f32::MAX]);
        });
        if let Some(foot) = kind.foot() {
            self.explained(f, "Whoever is lower on the screen is in front. The number says how far its feet are below its middle", |e, f| {
                e.one_number(f, Some(part), "Stands", "stands", foot, 1.0, [-1e5, 1e5]);
            });
        }
        if let Some(corners) = kind.corners_stay {
            self.corners_line(f, part, corners);
        }
    }

    /// The corners of a stretched picture: how big they are in the picture, and in the game.
    fn corners_line(&mut self, f: &mut Flow, part: &Part, [a, b, c, d]: [f32; 4]) {
        let berry = part.name.clone();
        let (r, away) = f.with_cross(&mut self.ui, "Corners", part.setting("corners").is_some());
        if self.ui.over(r) {
            self.hint = "They keep their size when the picture is stretched: how many pixels of the picture they are, and how big they are shown".into();
        }
        if away {
            return self.set(berry.as_deref(), "corners", None);
        }
        // Those that are not square can only be changed in the script.
        if a != b || c != d {
            let text = part.setting("corners").unwrap_or("").to_string();
            return self.ui.text(&text, r.at.x + 6.0, r.middle().y, SMALL, TEXT, Align::Left);
        }
        for (i, value) in [a, c].into_iter().enumerate() {
            let id = format!("{} corners {i}", berry.as_deref().unwrap_or(""));
            if let Some(new) = self.ui.number(&id, r.column(i, 2), value, 1.0, false) {
                let mut both = [a, c];
                // The same size in both, until the second one is changed.
                if i == 0 && a == c {
                    both[1] = new.max(0.0);
                }
                both[i] = new.max(0.0);
                let [from, to] = both.map(number_text);
                self.set(berry.as_deref(), "corners", Some(if from == to { from } else { format!("{from} to {to}") }));
            }
        }
    }

    /// Keys with a name, which the player can change while playing.
    fn keys_part(&mut self, f: &mut Flow) {
        let actions = self.program().actions.clone();
        if !self.section(f, Sign::Keys, "Keys", !actions.is_empty(), &actions.len().to_string()) {
            return;
        }
        if actions.is_empty() {
            f.note(&mut self.ui, "Give a key a name, like jump. The script asks: if pressed jump");
        }
        for action in actions {
            let name = action.name.clone();
            let (r, away) = f.with_cross(&mut self.ui, &name, true);
            if self.ui.over(r) {
                self.hint = format!("The keys for {name}, like: space w padA. A player changes them with: ask key {name}");
            }
            if away {
                let gone = name.clone();
                self.change("", format!("{name} has no keys any more"), move |d| d.keys(&gone, None));
            }
            let keys: Vec<&str> = action.keys.iter().map(|k| boltberry_script::KEYS[*k]).collect();
            let keys = keys.join(" ");
            // Only when it is done: a half written key is a mistake.
            if let Some(typed) = self.ui.field(&format!("keys {name}"), r, &keys, false)
                && typed.done
                && typed.text.trim() != keys
                && !typed.text.trim().is_empty()
            {
                self.change("", format!("{name}: {}", typed.text.trim()), move |d| d.keys(&name, Some(typed.text.trim())));
            }
        }
        let r = f.named(&mut self.ui, "New");
        if self.ui.over(r) {
            self.hint = "What the player does, like jump. Then press Enter".into();
        }
        if let Some(typed) = self.ui.field("new keys", r, "", false)
            && typed.done
            && !typed.text.trim().is_empty()
        {
            let name = typed.text.trim().to_string();
            self.change("", format!("Ask for it in a script: if pressed {name}"), move |d| d.keys(&name, Some("space")));
        }
    }

    /// How something for fingers is written in the script.
    fn press_word(&self, press: Press) -> String {
        match press {
            Press::Stick => "stick".into(),
            Press::Arrows => "arrows".into(),
            Press::Key(key) => boltberry_script::KEYS[key].into(),
            Press::Action(i) => self.program().actions[i].name.clone(),
        }
    }

    /// A stick and buttons on the screen, which only those with a touch screen see.
    fn phone_part(&mut self, f: &mut Flow) {
        let now = self.program().game.phone.clone();
        let words: Vec<String> = now.iter().map(|p| self.press_word(*p)).collect();
        if !self.section(f, Sign::Screen, "On a phone", !now.is_empty(), &if now.is_empty() { "none".into() } else { now.len().to_string() }) {
            return;
        }
        let write = |e: &mut Self, side: Option<&str>, buttons: &str| {
            let all = [side.unwrap_or(""), buttons.trim()].join(" ").trim().to_string();
            e.set(None, "phone", (!all.is_empty()).then_some(all));
        };
        let sides = [None, Some("stick"), Some("arrows")];
        let side = words.iter().map(String::as_str).find(|w| sides.contains(&Some(w)));
        let buttons = words.iter().map(String::as_str).filter(|w| !sides.contains(&Some(w))).collect::<Vec<_>>().join(" ");
        let help = [
            "Nothing at the lower left",
            "A stick at the lower left. It is the arrow keys, and stick.x and stick.y",
            "Two buttons at the lower left, for the keys left and right",
        ];
        let r = f.named(&mut self.ui, "Move");
        if let Some(i) = self.ui.choices(r, &["none", "stick", "arrows"], sides.iter().position(|s| *s == side), |i| self.hint = help[i].into()) {
            write(self, sides[i], &buttons);
        }
        let r = f.named(&mut self.ui, "Buttons");
        if self.ui.over(r) {
            self.hint = "Round buttons at the lower right: keys, or names from Keys, like: jump x. Then press Enter".into();
        }
        if let Some(typed) = self.ui.field("phone buttons", r, &buttons, false)
            && typed.done
            && typed.text.trim() != buttons
        {
            write(self, side, &typed.text);
        }
        let r = f.named(&mut self.ui, "Try it here");
        let on = self.play.touch.always;
        if let Some(i) = self.ui.choices(r, &["off", "on"], Some(on as usize), |_| self.hint = "Shows them when you press Play here, and the mouse is the finger".into()) {
            self.play.touch.always = i == 1;
        }
    }

    /// Ball, square, text, and all pictures, characters and videos in the folder.
    fn picture_list(&mut self, f: &mut Flow, part: &Part, kind: &KindInfo, now: &str, moves: bool) {
        const CELL: f32 = 33.2;
        let name = kind.name.clone();
        let is_text = kind.text.is_some();
        let full = [0, 0, u16::MAX, u16::MAX];
        let (ball, square) = (self.play.pictures.ball, self.play.pictures.square);
        let simple = |texture| Some(Icon { texture, uv: full, size: Vec2::ONE });
        let mut choices = vec![("ball".to_string(), simple(ball)), ("square".into(), simple(square)), ("text".into(), None)];
        for file in &self.media {
            if let Some(Thumb { icon: Some(icon), .. }) = self.thumbs.get(file) {
                choices.push((format!("\"{file}\""), Some(*icon)));
            }
        }
        let across = ((f.wide + 5.0) / CELL) as usize;
        let start = f.y;
        for (i, (to, icon)) in choices.iter().enumerate() {
            let r = Rect::new(f.x + (i % across) as f32 * CELL, start + (i / across) as f32 * CELL, CELL - 5.0, CELL - 5.0);
            let mine = if is_text { to == "text" } else { *to == now && !moves };
            let over = self.ui.over(r);
            self.ui.framed(r, DEEP, if mine { LEMON } else if over { FAINT } else { LINE });
            match icon {
                Some(icon) => self.ui.icon(r.shrink(5.0), *icon, [255; 4]),
                None => self.ui.text("Aa", r.middle().x, r.middle().y, 12.0, TEXT, Align::Center),
            }
            if over {
                self.hint = to.trim_matches('"').into();
            }
            if self.ui.take_pressed(r) && !mine {
                let (berry, to, size) = (name.clone(), to.clone(), self.looks_big(&name));
                self.change("", format!("{berry}: {to}"), move |d| match to.as_str() {
                    "text" => d.text(&berry, "Hello").and_then(|_| d.fit_text(&berry, size)),
                    _ => d.picture(&berry, &to),
                });
            }
        }
        f.y = start + choices.len().div_ceil(across) as f32 * CELL;
        let files: Vec<String> = self.media.iter().filter(|m| matches!(home::kind_of(m), Media::Bones | Media::Video)).cloned().collect();
        for file in files {
            let which = if home::kind_of(&file) == Media::Bones { "bones" } else { "video" };
            let mine = part.setting(which).is_some_and(|s| s.trim_matches('"') == file);
            let sign = if which == "bones" { Sign::Bones } else { Sign::Video };
            if self.ui.row(f.row(ROW), Some(sign), &file, mine) && !mine {
                let berry = name.clone();
                self.change("", format!("{berry}: {file}"), move |d| d.moving(&berry, which, &file));
            }
        }
    }

    /// A setting that is one number. It is dim while the script does not say it.
    pub(super) fn one_number(&mut self, f: &mut Flow, part: Option<&Part>, label: &str, setting: &str, value: f32, step: f32, [low, high]: [f32; 2]) {
        let berry = part.and_then(|p| p.name.clone());
        let given = part.is_some_and(|p| p.setting(setting).is_some());
        let (r, back) = f.with_cross(&mut self.ui, label, given);
        if back {
            self.set(berry.as_deref(), setting, None);
        }
        let id = format!("{} {setting}", berry.as_deref().unwrap_or("game"));
        if let Some(new) = self.ui.number(&id, r, value, step, !given) {
            let new = new.clamp(low, high);
            if new != value {
                self.set(berry.as_deref(), setting, Some(number_text(new)));
            }
        }
    }

    /// Something that a berry is or is not.
    #[allow(clippy::too_many_arguments)]
    fn one_flag(&mut self, f: &mut Flow, name: &str, flag: &'static str, on: bool, sign: Sign, label: &str, hint: &str) {
        self.flag_with(f, name, flag, on, sign, label, hint, &[]);
    }

    /// The same. `rest` are settings that make no sense any more when it is off.
    #[allow(clippy::too_many_arguments)]
    fn flag_with(&mut self, f: &mut Flow, name: &str, flag: &'static str, on: bool, sign: Sign, label: &str, hint: &str, rest: &'static [&'static str]) {
        let r = f.row(ROW);
        if self.ui.over(r) {
            self.hint = hint.into();
        }
        if self.ui.switch(r, Some(sign), label, on) {
            let berry = name.to_string();
            self.change("", format!("{name}: {flag} is {}", if on { "off" } else { "on" }), move |d| {
                if on {
                    d.not_from_piece(&berry, &[flag])?;
                    rest.iter().try_for_each(|r| d.put(Some(&berry), r, None))?;
                }
                d.put(Some(&berry), flag, (!on).then_some(""))
            });
        }
    }

    /// The same for two numbers, like a width and a height.
    fn two_numbers(&mut self, f: &mut Flow, part: Option<&Part>, label: &str, setting: &'static str, value: [f32; 2], step: f32, [low, high]: [f32; 2]) {
        let berry = part.and_then(|p| p.name.clone());
        let given = part.is_some_and(|p| p.setting(setting).is_some());
        let (r, back) = f.with_cross(&mut self.ui, label, given);
        if back {
            self.set(berry.as_deref(), setting, None);
        }
        for i in 0..2 {
            let id = format!("{} {setting} {i}", berry.as_deref().unwrap_or("game"));
            if let Some(new) = self.ui.number(&id, r.column(i, 2), value[i], step, !given) {
                let mut both = value;
                both[i] = new.clamp(low, high);
                if both != value {
                    self.set(berry.as_deref(), setting, Some(format!("{} {}", number_text(both[0]), number_text(both[1]))));
                }
            }
        }
    }

    /// A line that says what it is for when the mouse is over it.
    pub(super) fn explained(&mut self, f: &mut Flow, hint: &str, line: impl FnOnce(&mut Self, &mut Flow)) {
        let from = f.y;
        line(self, f);
        if self.ui.over(Rect::new(f.x, from, f.wide, f.y - from)) {
            self.hint = hint.into();
        }
    }

    /// How big a berry looks. For a text that is measured on one that is placed, or guessed.
    fn looks_big(&self, name: &str) -> [f32; 2] {
        let world = self.play.world.as_ref().unwrap();
        let Some(i) = world.program().kinds.iter().position(|k| k.name == name) else {
            return self.piece(name).map_or([32.0; 2], |p| p.size.map(f32::abs));
        };
        let kind = &world.program().kinds[i];
        if kind.text.is_none() {
            return kind.size.map(f32::abs);
        }
        let wide = world.text_widths.iter().find(|t| t.0 == i).map_or(kind.size[0] * 3.0, |t| t.2);
        [wide.round().max(1.0), (kind.size[1] * 1.2).round()]
    }

    /// If others can go through it, how it falls and bounces, and with what shape it touches.
    fn body_part(&mut self, f: &mut Flow, part: &Part, kind: &KindInfo) {
        let name = kind.name.clone();
        let size = self.looks_big(&name);
        let words = ["none", "solid", "platform", "falls"];
        let state = words[[Body::None, Body::Solid, Body::Platform, Body::Physics].iter().position(|b| *b == kind.body).unwrap_or(0)];
        if !self.section(f, Sign::Body, "Physics", kind.body != Body::None, state) {
            return;
        }
        let bodies = [
            (Body::None, "None", "Others go through it. It can still touch them"),
            (Body::Solid, "Solid", "Nothing with physics can go through it. For walls and floors"),
            (Body::Platform, "Platform", "Solid only from above. You can jump through it from below"),
            (Body::Physics, "Falls", "It falls, is pushed and bounces. In a script: physics"),
        ];
        let r = f.row(ROW);
        let on = bodies.iter().position(|b| b.0 == kind.body);
        if let Some(i) = self.ui.choices(r, &bodies.map(|b| b.1), on, |i| self.hint = bodies[i].2.into()) {
            let ((to, _, help), berry) = (bodies[i], name.clone());
            self.change("", format!("{name}: {help}"), move |d| d.body(&berry, to, size));
        }

        // A platform is always a box, and a text with a body always needs a shape.
        let now = form_of(kind);
        let half = kind.half.unwrap_or([kind.reach; 2]);
        let two = if kind.half.is_none() && kind.reach == 0.0 { size } else { half.map(|h| h * 2.0) };
        let new = if kind.box_given { two } else { two.map(f32::round) };
        // From a round or square thing a capsule would be a circle again. Players are higher than wide.
        let slim = if (new[0] - new[1]).abs() < 1.0 { [(new[0] * 0.6).round(), new[1]] } else { new };
        let mut choices = Vec::new();
        if kind.text.is_none() || kind.body == Body::None {
            choices.push((Form::Auto, "Auto", "The shape that fits its picture best"));
        }
        if kind.body != Body::Platform {
            choices.push((Form::Circle((new[0].min(new[1]) * 0.5).round().max(1.0)), "Circle", "It touches with a circle"));
        }
        choices.push((Form::Box(new), "Box", "It touches with a box"));
        if kind.body != Body::Platform {
            choices.push((Form::Capsule(slim), "Capsule", "A box with round ends. Good for players: it does not get stuck on edges"));
        }
        let words: Vec<&str> = choices.iter().map(|c| c.1).collect();
        let r = f.row(ROW);
        let on = choices.iter().position(|c| std::mem::discriminant(&c.0) == std::mem::discriminant(&now));
        if let Some(i) = self.ui.choices(r, &words, on, |i| self.hint = choices[i].2.into()) {
            let ((to, _, help), berry) = (choices.swap_remove(i), name.clone());
            self.change("", format!("{name}: {help}"), move |d| d.form(&berry, to, size));
        }
        match kind.half {
            None => self.one_number(f, Some(part), "Reach", "reach", (kind.reach * 100.0).round() / 100.0, 1.0, [0.0, f32::MAX]),
            Some(_) if now == Form::Free => {}
            Some(_) => {
                let given = kind.box_given;
                let (r, back) = f.with_cross(&mut self.ui, if kind.capsule { "Capsule" } else { "Box" }, given);
                if back {
                    let berry = name.clone();
                    self.change("", "The shape is automatic again".into(), move |d| d.form(&berry, Form::Auto, size));
                }
                for i in 0..2 {
                    let shown = (two[i] * 100.0).round() / 100.0;
                    if let Some(new) = self.ui.number(&format!("{name} box {i}"), r.column(i, 2), shown, 1.0, !given) {
                        let mut two = two;
                        two[i] = new.max(0.1);
                        let to = if kind.capsule { Form::Capsule(two) } else { Form::Box(two) };
                        let berry = name.clone();
                        let message = format!("{} {} {}", if kind.capsule { "capsule" } else { "box" }, number_text(two[0]), number_text(two[1]));
                        self.change(&format!("{name} box"), message, move |d| d.form(&berry, to, size));
                    }
                }
            }
        }
        if kind.body != Body::None {
            // The same as in world.rs: balls roll on, boxes stop.
            let friction = kind.friction.unwrap_or(if kind.half.is_some() || kind.turns { 0.5 } else { 0.05 });
            self.one_number(f, Some(part), "Bounce", "bounce", kind.bounce, 0.1, [0.0, 1.0]);
            self.one_number(f, Some(part), "Friction", "friction", friction, 0.1, [0.0, 100.0]);
        }
        if kind.body == Body::Physics {
            self.one_number(f, Some(part), "Weight", "weight", kind.weight, 0.5, [0.01, 1e6]);
            self.one_number(f, Some(part), "Gravity", "gravity", kind.gravity, 0.1, [-100.0, 100.0]);
            let turns = "It can tip over, roll and spin. Leave it off for players";
            self.flag_with(f, &name, "turns", kind.turns, Sign::Turn, "Tips over and rolls", turns, &["motor", "power"]);
            let first = |name: &str| kind.columns.iter().find(|c| c.0 == name).map_or(0.0, |c| c.1);
            let swims = "Water lifts it and takes it along. In the script, wet says how much of it is in the water, from 0 to 1";
            self.one_flag(f, &name, "swims", kind.swims.is_some(), Sign::Drop, "Swims in water", swims);
            if kind.swims.is_some() {
                self.explained(f, "How strongly water lifts it. 2: half of it is out of the water. Less than 1: it sinks slowly", |e, f| {
                    e.one_number(f, Some(part), "Lift", "swims", first("swims"), 0.1, [0.0, 100.0]);
                });
            }
            if kind.turns {
                let motor = "For wheels: it turns by itself. In the script tie it to something, like: tie to Car hinge at x, y";
                self.flag_with(f, &name, "motor", kind.motor.is_some(), Sign::Repeat, "Motor", motor, &["power"]);
            }
            if kind.motor.is_some() {
                self.explained(f, "Degrees each second. Less than 0 turns it to the right, like a wheel that drives to the right", |e, f| {
                    e.one_number(f, Some(part), "Speed", "motor", first("motor"), 30.0, [-1e5, 1e5]);
                });
                self.explained(f, "How strong the motor is. 0 lets it roll freely", |e, f| {
                    e.one_number(f, Some(part), "Power", "power", first("power"), 0.1, [0.0, 1000.0]);
                });
            }
        }
        let first = |name: &str| kind.columns.iter().find(|c| c.0 == name).map_or(0.0, |c| c.1);
        if let Some(way) = kind.wind {
            self.explained(f, "How strong it blows, and where to: 0 is right, 90 is up. It turns with the berry. More than 900 lifts things", |e, f| {
                e.two_numbers(f, Some(part), "Wind", "wind", [first("wind"), way], 10.0, [-1e5, 1e5]);
            });
        }
        if let Some(reach) = kind.magnet {
            self.explained(f, "How strongly it pulls, and how far. Less than 0 pushes away", |e, f| {
                e.two_numbers(f, Some(part), "Magnet", "magnet", [first("magnet"), reach], 10.0, [-1e5, 1e5]);
            });
        }
    }

    /// Writes a colour of a berry, or the background, into the script.
    pub(super) fn set_color(&mut self, berry: Option<&str>, [r, g, b, a]: [u8; 4]) {
        let to = if a == 255 { format!("{r} {g} {b}") } else { format!("{r} {g} {b} {a}") };
        self.set(berry, if berry.is_some() { "color" } else { "background" }, Some(to));
    }

    /// The colour of a berry, or without one the background of the game.
    fn colors(&mut self, f: &mut Flow, berry: Option<&str>, now: [u8; 4]) {
        let label = if berry.is_some() { "Color" } else { "Back color" };
        let id = format!("{} color", berry.unwrap_or("game"));
        let Some((color, done)) = self.color_box(f, label, &id, now, berry.is_some(), true) else { return };
        if done {
            return self.set_color(berry, color);
        }
        // Written into the script when the mouse is let go.
        let berry = berry.map(String::from);
        self.painting = Some((berry.clone(), color));
        self.later(move |e, g| {
            e.play.paint(&mut g.berries, berry.as_deref(), color);
        });
    }

    /// Values like `speed = 5`, and a field for a new one.
    fn values_part(&mut self, f: &mut Flow, berry: Option<&str>, part: &Part) {
        let of = berry.unwrap_or("game").to_string();
        let berry = berry.map(String::from);
        let saves = part.settings.iter().filter(|s| s.0 == "save");
        let saved: Vec<String> = saves.flat_map(|s| s.1.split_whitespace().map(String::from)).collect();
        for (name, value) in &part.values {
            if name == "animate" && berry.is_some() && part.setting("frames").is_some() {
                continue; // It has its own field.
            }
            let (mut r, away) = f.with_cross(&mut self.ui, name, true);
            if berry.is_none() {
                let (field, button) = with_button(r, 22.0);
                r = field;
                let on = saved.contains(name);
                if self.ui.over(button) {
                    self.hint = if on { "Saved when the game is closed. Click to stop that" } else { "Click to keep it when the game is closed" }.into();
                }
                if self.ui.sign_button(button, Some(Sign::Keep), "", if on { Style::On } else { Style::Ghost }) {
                    let message = if on { format!("{name} starts from the beginning each time") } else { format!("{name} is saved") };
                    let name = name.clone();
                    self.change("", message, move |d| d.save_value(&name, !on));
                }
            }
            if let Some(new) = self.ui.number(&format!("{of} value {name}"), r, *value, step_of(*value), false) {
                let (berry, name) = (berry.clone(), name.clone());
                let message = format!("{name} = {}", number_text(new));
                self.change(&format!("{of} value {name}"), message, move |d| d.value(berry.as_deref(), &name, Some(new)));
            }
            if away {
                let (berry, name) = (berry.clone(), name.clone());
                self.change("", format!("{name} is gone"), move |d| d.remove_value(berry.as_deref(), &name));
            }
        }
        for (name, words) in &part.words {
            let (r, away) = f.with_cross(&mut self.ui, name, true);
            if let Some(typed) = self.ui.field(&format!("{of} words {name}"), r, words, false)
                && typed.done
                && typed.text != *words
            {
                let (berry, name, new) = (berry.clone(), name.clone(), typed.text.replace('"', ""));
                self.change("", format!("{name} = \"{new}\""), move |d| d.words(berry.as_deref(), &name, &new));
            }
            if away {
                let (berry, name) = (berry.clone(), name.clone());
                self.change("", format!("{name} is gone"), move |d| d.remove_value(berry.as_deref(), &name));
            }
        }
        // What comes from a piece is dim. Changing it here changes only this berry.
        for (name, value) in self.given_values(part) {
            let r = f.named(&mut self.ui, &name);
            if self.ui.over(r) {
                self.hint = "From a piece. Change it here to make it different in this berry".into();
            }
            if let Some(new) = self.ui.number(&format!("{of} value {name}"), r, value, step_of(value), true) {
                let berry = berry.clone();
                let message = format!("{name} = {}", number_text(new));
                self.change(&format!("{of} value {name}"), message, move |d| d.value(berry.as_deref(), &name, Some(new)));
            }
        }
        if berry.is_none() {
            self.lists_part(f);
        }
        let r = f.row(ROW);
        let (field, button) = with_button(r, 24.0);
        if self.ui.over(field) {
            self.hint = "A name, or with what is in it: speed = 5, or town = \"Rome\"".into();
        }
        let value = self.new_value.clone();
        let mut add = false;
        if let Some(typed) = self.ui.field(&format!("{of} new value"), field, &value, false) {
            self.new_value = typed.text;
            add = typed.enter;
        } else if value.is_empty() && self.ui.focus.as_ref() != Some(&format!("{of} new value")) {
            self.ui.text("New value", field.at.x + 8.0, field.middle().y, SMALL, FAINT, Align::Left);
        }
        if self.ui.sign_button(button, Some(Sign::Plus), "", Style::Plain) || add {
            let name = self.new_value.trim().to_string();
            let message = if name.contains('=') { name.clone() } else { format!("{name} = 0") };
            self.later(move |e, g| {
                if e.apply(g, "", &message, true, |d| d.typed_value(berry.as_deref(), &name)) {
                    e.new_value.clear();
                }
            });
        }
        if of == "game" {
            let r = f.row(ROW);
            if self.ui.over(r) {
                self.hint = "Many values under one name, like high scores or what is in a bag. Write its name above first".into();
            }
            if self.ui.sign_button(r, Some(Sign::Plus), "List", Style::Plain) {
                let typed = self.new_value.clone();
                self.new_list(&typed);
            }
        }
    }

    fn game_part(&mut self, f: &mut Flow, part: Option<(PathBuf, Part)>) {
        let game = self.program().game.clone();
        f.head(&mut self.ui, "Project settings", TEXT);
        self.level_part(f);
        self.title_field(f, "game title");
        let r = f.named(&mut self.ui, "Screen");
        for i in 0..2 {
            // Only when it is done: a half written size is a wrong size.
            if let Some(typed) = self.ui.field(&format!("game size {i}"), r.column(i, 2), &number_text(game.size[i]), false)
                && typed.done
                && let Ok(new) = typed.text.trim().parse::<f32>()
                && new != game.size[i]
            {
                let mut size = game.size;
                size[i] = new;
                self.set(None, "size", Some(format!("{} {}", number_text(size[0]), number_text(size[1]))));
            }
        }
        let r = f.named(&mut self.ui, "Pictures");
        let words = ["smooth", "sharp"];
        let help = ["Pictures have soft edges when they are bigger", "Every pixel stays a square. For pixel art"];
        if let Some(i) = self.ui.choices(r, &words, Some(game.sharp as usize), |i| self.hint = help[i].into()) {
            self.set(None, "pixels", Some(words[i].into()));
        }
        self.colors(f, None, game.background);
        self.font_choice(f, part.as_ref().map(|p| &p.1), None);
        self.window_part(f);
        self.world_part(f, part.as_ref().map(|p| &p.1));
        self.keys_part(f);
        self.phone_part(f);
        self.game_eye_part(f, part.as_ref().map(|p| &p.1));

        let count = part.as_ref().map_or(0, |p| p.1.values.len() + p.1.words.len()) + self.program().lists.len();
        if self.section(f, Sign::Values, "Values for everyone", count > 0, &count.to_string()) {
            match &part {
                Some((_, part)) => self.values_part(f, None, part),
                None => self.values_part(f, None, &empty_part()),
            }
        }
        self.music_part(f);
        self.volume_part(f, part.as_ref().map(|p| &p.1));

        f.y += 4.0;
        self.ui.rect(Rect::new(f.x - 12.0, f.y, f.wide + 24.0, 1.0), LINE);
        f.y += 8.0;
        let r = f.row(ROW);
        if self.ui.sign_button(r.column(0, 2), Some(Sign::Code), "Open script", Style::Plain)
            && let Some((path, part)) = part
        {
            self.later(move |e, _| e.open_script(path, part.lines[0]));
        }
        if self.ui.sign_button(r.column(1, 2), Some(Sign::Folder), "Open folder", Style::Plain) {
            self.open_folder();
        }
        let r = f.row(ROW);
        if self.ui.sign_button(r, Some(Sign::Undo), "Older versions", Style::Plain) {
            self.open_versions();
        }
        if self.ui.over(r) {
            self.hint = "How this game was some minutes, hours or days ago. You can go back to it".into();
        }
    }

    pub(super) fn title_field(&mut self, f: &mut Flow, id: &str) {
        let now = self.program().game.title.clone();
        let r = f.named(&mut self.ui, "Title");
        if let Some(typed) = self.ui.field(id, r, &now, false)
            && typed.text != now
        {
            if typed.text.contains('"') {
                self.message = "A title can not have a \" inside".into();
            } else {
                self.set(None, "title", Some(format!("\"{}\"", typed.text)));
            }
        }
    }

    /// How the game begins, and what the finished .exe says about itself.
    fn window_part(&mut self, f: &mut Flow) {
        let game = self.program().game.clone();
        let state = if game.version.is_empty() { String::new() } else { format!("version {}", game.version) };
        if !self.section(f, Sign::Screen, "Window and game file", true, &state) {
            return;
        }
        let r = f.named(&mut self.ui, "Begins as");
        let words = boltberry_script::WINDOWS.map(|w| w.0);
        let help = [
            "A window as big as the game. The player can make it bigger",
            "A window as big as the game, and it stays like that",
            "A window as big as possible",
            "The whole screen. F11 switches it while playing",
        ];
        let now = boltberry_script::WINDOWS.iter().position(|w| w.1 == game.window);
        if let Some(i) = self.ui.choices(r, &words, now, |i| self.hint = help[i].into()) {
            // Without the line it is normal.
            self.set(None, "window", (i > 0).then(|| words[i].into()));
        }
        let r = f.named(&mut self.ui, "Mouse");
        if let Some(i) = self.ui.choices(r, &["shown", "hidden"], Some(game.no_pointer as usize), |_| self.hint = "If the mouse can be seen over the game".into()) {
            self.set(None, "pointer", (i == 1).then(|| "off".into()));
        }
        let r = f.named(&mut self.ui, "Pictures a second");
        let paces = [None, Some(30.0), Some(60.0), Some(120.0)];
        let help = "The most pictures in each second. Fewer save battery. The screen of the player can also show fewer than this";
        if let Some(i) = self.ui.choices(r, &["Screen", "30", "60", "120"], paces.iter().position(|p| *p == game.pace), |_| self.hint = help.into()) {
            self.set(None, "pace", paces[i].map(number_text));
        }
        self.words_part(f, "game");
    }

    /// Icon, version and author. They are here and in the Build window, so each place has its own `id`.
    pub(super) fn words_part(&mut self, f: &mut Flow, id: &'static str) {
        let game = self.program().game.clone();
        let list = if id == "game" { "icon" } else { "build icon" };
        let pictures: Vec<String> = self.media.iter().filter(|m| home::kind_of(m) == Media::Picture).cloned().collect();
        let own = pictures.iter().any(|p| p == crate::files::ICON);
        let usual = if own { crate::files::ICON } else { "None" };
        let help = "The picture of the finished game, best 256 x 256. A file called icon.png is taken by itself";
        if let Some(to) = self.pick_or(f, "Icon", list, game.icon.as_ref().map(|i| i.1.as_str()), usual, &pictures, help) {
            self.set(None, "icon", to.map(|n| format!("\"{n}\"")));
        }
        if pictures.is_empty() && self.open.list == Some(list) {
            f.note(&mut self.ui, "Drop a .png file into this window.");
        }
        for (label, word, now, help) in [
            ("Version", "version", &game.version, "Like 1.0. Phones and Windows show it, and a newer app needs a higher one"),
            ("Author", "author", &game.author, "Your name. Windows shows it in the properties of the finished game"),
        ] {
            let r = f.named(&mut self.ui, label);
            if self.ui.over(r) {
                self.hint = help.into();
            }
            if let Some(typed) = self.ui.field(&format!("{id} {word}"), r, now, false)
                && typed.done
                && typed.text.trim() != now
            {
                let new = typed.text.trim().to_string();
                if new.contains('"') {
                    self.message = format!("{label} can not have a \" inside");
                } else {
                    self.set(None, word, (!new.is_empty()).then(|| format!("\"{new}\"")));
                }
            }
        }
    }

    pub(super) fn open_folder(&mut self) {
        let folder = self.folder();
        let folder = folder.canonicalize().unwrap_or(folder);
        // The long form of a path, which Explorer does not know.
        let folder = folder.to_string_lossy().trim_start_matches(r"\\?\").to_string();
        if std::process::Command::new("explorer").arg(folder).spawn().is_err() {
            self.message = "I can not open the folder".into();
        }
    }

    /// Opens a file of the game in the program that belongs to it.
    pub(super) fn open_outside(&mut self, file: &str) {
        let path = self.folder().join(file);
        let path = path.canonicalize().unwrap_or(path);
        home::show_page(path.to_string_lossy().trim_start_matches(r"\\?\"));
        self.message = format!("Save {file} there, and it changes here too");
    }

    /// How loud all music, all sounds and the own groups are.
    fn volume_part(&mut self, f: &mut Flow, part: Option<&Part>) {
        let given = |name: &str| self.program().shared.iter().find(|s| s.0.strip_prefix("volume ") == Some(name)).map(|s| s.1);
        let own = self.program().shared.iter().filter_map(|s| Some((s.0.strip_prefix("volume ")?, s.1)));
        // What glides has more hidden values with this name in front.
        let own: Vec<(String, f32)> = own.filter(|g| !["music", "sound"].contains(&g.0) && !g.0.contains(' ')).map(|g| (g.0.into(), g.1)).collect();
        let [music, sound] = ["music", "sound"].map(|n| given(n).unwrap_or(1.0));
        let changed = !own.is_empty() || music != 1.0 || sound != 1.0;
        if !self.section(f, Sign::Music, "Volume", changed, if own.is_empty() { "" } else { "own groups" }) {
            return;
        }
        for (label, name, value) in [("Music", "music", music), ("Sounds", "sound", sound)] {
            if self.ui.over(Rect::new(f.x, f.y, f.wide, ROW)) {
                self.hint = format!("1 is normal and 0 is silent. A script changes it: {name}.volume = 0.5. For a menu: slider {name}.volume 0 to 1");
            }
            self.one_number(f, part, label, &format!("{name}.volume"), value, 0.05, [0.0, 4.0]);
        }
        for (name, value) in own {
            if self.ui.over(Rect::new(f.x, f.y, f.wide, ROW)) {
                self.hint = format!("For sounds of this group, like: play \"hello.wav\" in {name}");
            }
            self.one_number(f, part, &name, &format!("{name}.volume"), value, 0.05, [0.0, 4.0]);
        }
        let r = f.named(&mut self.ui, "Own group");
        if self.ui.over(r) {
            self.hint = "A name for some sounds that get their own volume, like voices. Then press Enter".into();
        }
        if let Some(typed) = self.ui.field("new sound group", r, "", false)
            && typed.done
            && !typed.text.trim().is_empty()
        {
            let name = typed.text.trim().to_string();
            self.change("", format!("In a script: play coin in {name}"), move |d| d.put(None, &format!("{name}.volume"), Some("1")));
        }
    }

    /// The song that plays when the game or this level starts.
    fn music_part(&mut self, f: &mut Flow) {
        let title = if self.level.is_some() { "Music of this level" } else { "Music at the start" };
        let now = self.scene.music.clone();
        if !self.section(f, Sign::Music, title, now.is_some(), now.as_deref().unwrap_or("none")) {
            return;
        }
        let songs: Vec<String> = self.media.iter().filter(|m| home::kind_of(m) == Media::Sound).cloned().collect();
        if songs.is_empty() {
            f.note(&mut self.ui, "Drop an .mp3, .ogg or .wav file into this window.");
        }
        for song in songs {
            let mine = now.as_ref() == Some(&song);
            let r = f.row(ROW);
            let (r, listen) = with_button(r, 62.0);
            if self.ui.row(r, None, &song, mine) {
                let song = song.clone();
                let when = if self.level.is_some() { "this level" } else { "the game" };
                let message = if mine { format!("No music when {when} starts") } else { format!("{song} plays when {when} starts") };
                self.change("", message, move |d| d.music((!mine).then_some(&song)));
            }
            let (sign, word) = if self.listens && self.heard == song { (Sign::Stop, "Stop") } else { (Sign::Play, "Listen") };
            if self.ui.sign_button(listen, Some(sign), word, Style::Plain) {
                self.later(move |e, g| e.listen(g, &song));
            }
        }
    }

    /// Gravity, the camera, and how big the world is.
    fn world_part(&mut self, f: &mut Flow, part: Option<&Part>) {
        let game = self.program().game.clone();
        let follows = game.camera.first().map_or("stands still".into(), |i| format!("follows {}", self.program().kinds[*i].name));
        if !self.section(f, Sign::World, "World and camera", true, &follows) {
            return;
        }
        self.one_number(f, part, "Gravity", "gravity", game.gravity, 50.0, [-1e5, 1e5]);

        let kinds = &self.program().kinds;
        let now: Vec<String> = game.camera.iter().map(|i| kinds[*i].name.clone()).collect();
        let others: Vec<String> = kinds.iter().filter(|k| !k.fixed && !k.built_in).map(|k| k.name.clone()).collect();
        let r = f.named(&mut self.ui, "Camera");
        let word = if now.is_empty() { "Stands still".to_string() } else { format!("Follows {}", now.join(", ")) };
        if self.ui.over(r) {
            self.hint = "Which berries the camera goes after. With more than one it looks between them".into();
        }
        if self.ui.sign_button(r, Some(Sign::Follow), &word, Style::Plain) {
            self.asking = if self.asking.is_some() { None } else { Some(0) };
        }
        if self.asking.is_some() {
            // The berries to choose from, two in a line.
            let choices: Vec<Option<String>> = [None].into_iter().chain(others.into_iter().map(Some)).collect();
            for pair in choices.chunks(2) {
                let r = f.row(ROW);
                for (i, to) in pair.iter().enumerate() {
                    let on = to.as_ref().map_or(now.is_empty(), |n| now.contains(n));
                    let style = if on { Style::On } else { Style::Plain };
                    if self.ui.button(r.column(i, 2), to.as_deref().unwrap_or("Stand still"), style) {
                        let mut all = now.clone();
                        match to {
                            None => {
                                all.clear();
                                self.asking = None;
                            }
                            Some(n) if on => all.retain(|other| other != n),
                            Some(n) => all.push(n.clone()),
                        }
                        let all = (!all.is_empty()).then(|| all.join(" "));
                        let message = all.as_ref().map_or("The camera stands still".into(), |n| format!("The camera follows {n}"));
                        self.change("", message, move |d| d.put(None, "camera", all.as_deref()));
                    }
                }
            }
        }

        if !now.is_empty() {
            self.follow_part(f, part, &game.follow, game.size, "camera");
            if !self.wants("camera") && self.ui.sign_button(f.row(ROW), Some(Sign::More), "More for the camera", Style::Ghost) {
                self.wanted.push("camera");
            }
        }
        if !self.program().kinds.iter().any(|k| k.lens.is_some()) {
            let r = f.named(&mut self.ui, "More");
            for (i, (name, help)) in [("Two players", "The window shows two cameras side by side, one for each player"), ("Small map", "The whole world, small, in a corner of the screen")].into_iter().enumerate() {
                let r = r.column(i, 2);
                if self.ui.over(r) {
                    self.hint = help.into();
                }
                if self.ui.button(r, name, Style::Plain) {
                    self.new_cameras(i == 1);
                }
            }
        }
        let (r, back) = f.with_cross(&mut self.ui, "Size", game.world.is_some());
        if self.ui.over(r) {
            self.hint = "The camera shows nothing outside of the world".into();
        }
        let Some(world) = game.world else {
            if self.ui.button(r, "Without an end", Style::Plain) {
                self.set(None, "world", Some(format!("{} {}", number_text(game.size[0] * 3.0), number_text(game.size[1]))));
            }
            return;
        };
        if back {
            self.change("", "The world has no end".into(), |d| d.put(None, "world", None));
            return;
        }
        for i in 0..2 {
            // Only when it is done: a half written size is a wrong size.
            if let Some(typed) = self.ui.field(&format!("world size {i}"), r.column(i, 2), &number_text(world[i]), false)
                && typed.done
                && let Ok(new) = typed.text.trim().parse::<f32>()
                && new != world[i]
                && new > 0.0
            {
                let mut size = world;
                size[i] = new;
                self.set(None, "world", Some(format!("{} {}", number_text(size[0]), number_text(size[1]))));
            }
        }
    }

    /// How a camera goes after its berries. `list` is what the button for more of it has opened.
    fn follow_part(&mut self, f: &mut Flow, part: Option<&Part>, how: &boltberry_script::Follow, size: [f32; 2], list: &'static str) {
        // Most games need only some of these.
        let all = self.wants(list);
        let given = |name: &str| all || part.is_some_and(|p| p.setting(name).is_some());
        self.explained(f, "How fast the camera follows. A small number is soft and slow", |e, f| {
            e.one_number(f, part, "Speed", "camera.speed", how.speed, 0.5, [0.05, 1000.0]);
        });
        if given("camera.ahead") {
            self.explained(f, "It looks to where the berry will be in so many seconds", |e, f| {
                e.one_number(f, part, "Ahead", "camera.ahead", how.ahead, 0.05, [-5.0, 5.0]);
            });
        }
        if given("camera.room") {
            self.explained(f, "The berry can walk in a place this big before the camera moves", |e, f| {
                e.two_numbers(f, part, "Free room", "camera.room", how.room, 10.0, [0.0, 1e5]);
            });
        }
        if given("camera.offset") {
            self.explained(f, "The camera looks so far next to the berry, and above it", |e, f| {
                e.two_numbers(f, part, "Offset", "camera.offset", how.offset, 10.0, [-1e5, 1e5]);
            });
        }
        if given("camera.fit") {
            self.explained(f, "It goes away until all that it follows is in the picture, with this much around it", |e, f| {
                e.one_number(f, part, "Fit all", "camera.fit", how.fit.unwrap_or(0.0), 10.0, [0.0, 1e5]);
            });
        }
        if given("camera.screens") {
            self.explained(f, "It shows one screen of this size, and moves on when the berry walks into the next one", |e, f| {
                e.two_numbers(f, part, "Screens", "camera.screens", how.screens.unwrap_or(size), 10.0, [64.0, 1e5]);
            });
        }
    }

    pub(super) fn listen(&mut self, engine: &mut Engine, song: &str) {
        if self.listens {
            self.quiet(engine);
            if self.heard == song {
                return;
            }
        }
        self.heard = song.into();
        match std::fs::read(self.folder().join(song)).map_err(|e| e.to_string()).and_then(Song::new) {
            Ok(song) => {
                engine.speaker.play_music(&song, 1.0);
                self.listens = true;
            }
            Err(e) => self.message = format!("I can not play {song}: {e}"),
        }
    }
}

/// The ready made thing with this number.
fn ready_at(i: usize) -> &'static ready::Ready {
    ready::all(true)[i].1
}

fn empty_part() -> Part {
    parts("game\n").unwrap().remove(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_understood() {
        assert_eq!(numbers(Some("10 20.5")), [10.0, 20.5]);
        assert_eq!(numbers(Some("10, 20")), [10.0, 20.0]);
        assert!(numbers(None).is_empty());
        assert_eq!(inside_quotes(Some("\"a b\" ")), "a b");
    }
}
