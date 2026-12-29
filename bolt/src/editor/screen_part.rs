//! Everything that is done to the whole picture, in groups that open and close.

use super::*;
use boltberry_script::{Control, SCREEN};

/// A value that the mouse holds. It is written into the script when it is let go.
pub struct Dialing {
    pub name: String,
    pub text: String,
    /// Places in [`SCREEN`] with their numbers now.
    now: Vec<(usize, f32)>,
}

enum Item {
    /// The word, its name here, and what it does.
    Number(&'static str, &'static str, &'static str),
    /// The word before `.color`.
    Color(&'static str, &'static str),
    Switch(&'static str, [&'static str; 2], &'static str),
    Head(&'static str),
}
use Item::{Color as Tone, Head, Number, Switch};

/// The group, and its first word: without it the rest does nothing.
struct Group {
    name: &'static str,
    sign: Sign,
    main: Option<&'static str>,
    items: &'static [Item],
}

const GROUPS: &[Group] = &[
    Group {
        name: "Light",
        sign: Sign::Light,
        main: None,
        items: &[
            Number("exposure", "Exposure", "How much light comes in. 1 is twice as much, -1 is half"),
            Number("brightness", "Brightness", "Everything brighter or darker, also black"),
            Number("contrast", "Contrast", "More or less between dark and bright"),
            Number("shadows", "Shadows", "Only the dark parts, brighter or darker"),
            Number("highlights", "Highlights", "Only the bright parts, brighter or darker"),
            Number("dark", "Night", "0 is day, 1 is black night. Berries with a light shine in it. You see it when you play"),
        ],
    },
    Group {
        name: "Sun",
        sign: Sign::Light,
        main: Some("sun"),
        items: &[
            Number("sun", "Shadows", "Berries with \"Shadow\" throw one, all in the same direction. 1 is black. You see it when you play"),
            Number("sun.angle", "Sun stands at", "In degrees: 0 is right, 90 is above, 180 is left. A script can let it wander"),
            Number("sun.length", "Length", "How long the shadows are. Short at noon, long in the evening"),
        ],
    },
    Group {
        name: "Sound",
        sign: Sign::Music,
        main: None,
        items: &[
            Number("echo", "Echo", "All sounds echo like in a cave. Music does not. You hear it when you play"),
            Number("muffle", "Muffled", "Sounds and music as if under water or behind a door"),
        ],
    },
    Group {
        name: "Bloom",
        sign: Sign::Sparks,
        main: Some("bloom"),
        items: &[
            Number("bloom", "Amount", "Bright things shine. For space, magic and neon"),
            Number("bloom.threshold", "Threshold", "How bright something must be to shine"),
            Number("bloom.softness", "Softness", "0: it shines or not. 1: also darker things shine a little"),
            Number("bloom.size", "Size", "How far the shine goes"),
            Tone("bloom", "Color"),
        ],
    },
    Group {
        name: "Color",
        sign: Sign::Brush,
        main: None,
        items: &[
            Number("temperature", "Temperature", "Cold and blue, or warm and orange"),
            Number("tint", "Tint", "Green or pink"),
            Number("vibrance", "Vibrance", "More colour, but only where there is little of it"),
            Number("saturation", "Saturation", "More or less of all colours"),
            Number("grey", "Grey", "0 has all colours, 1 is black and white"),
            Head("Tone of the shadows"),
            Tone("shadows", "Color"),
            Number("shadows.strength", "Strength", "How much of this colour the dark parts get"),
            Head("Tone of the midtones"),
            Tone("midtones", "Color"),
            Number("midtones.strength", "Strength", "How much of this colour the middle gets"),
            Head("Tone of the highlights"),
            Tone("highlights", "Color"),
            Number("highlights.strength", "Strength", "How much of this colour the bright parts get"),
        ],
    },
    Group {
        name: "Details",
        sign: Sign::Search,
        main: None,
        items: &[
            Number("sharpen", "Sharpen", "Clearer edges"),
            Number("sharpen.size", "Size", "How thick these edges are"),
            Number("noise", "Noise", "Small dots like in an old film"),
            Number("noise.size", "Size", "How big one dot is"),
            Switch("noise.still", ["Moving", "Still"], "If the dots move or stay where they are"),
        ],
    },
    Group {
        name: "Vignette",
        sign: Sign::Pick,
        main: Some("vignette"),
        items: &[
            Number("vignette", "Amount", "Dark corners"),
            Number("vignette.size", "Size", "How big the clear middle is"),
            Number("vignette.softness", "Softness", "0 is a hard edge"),
            Number("vignette.roundness", "Roundness", "-1 is a box, 0 is like the screen, 1 is a circle"),
            Tone("vignette", "Color"),
            Number("vignette.x", "Middle x", "Where the clear middle is. A script can let it follow the player"),
            Number("vignette.y", "Middle y", "Where the clear middle is. A script can let it follow the player"),
        ],
    },
    Group {
        name: "Round blur",
        sign: Sign::Click,
        main: Some("blur"),
        items: &[
            Number("blur", "Amount", "How far the blur goes. The middle stays sharp"),
            Number("blur.size", "Size", "How big the sharp middle is. With 0, and softness 0, all is blurred"),
            Number("blur.softness", "Softness", "How slowly the blur begins"),
            Number("blur.roundness", "Roundness", "-1 is a box, 0 is like the screen, 1 is a circle"),
            Number("blur.x", "Middle x", "Where the sharp middle is. A script can let it follow the player"),
            Number("blur.y", "Middle y", "Where the sharp middle is. A script can let it follow the player"),
        ],
    },
    Group {
        name: "Old screen",
        sign: Sign::Screen,
        main: None,
        items: &[
            Number("scanlines", "Lines", "Dark lines like on an old television"),
            Number("blocky", "Blocks", "Big square pixels of this size"),
        ],
    },
];

const PARTS: [&str; 3] = ["red", "green", "blue"];

fn place_of(word: &str) -> usize {
    SCREEN.iter().position(|s| s.name == word).expect("a word of the script")
}

/// How this word is written in the script now. Old scripts may say `glow` for `bloom`.
fn written(part: Option<&Part>, word: &str) -> Option<String> {
    let part = part?;
    let old = word.strip_prefix("bloom").map(|rest| format!("glow{rest}"));
    [Some(word.to_string()), old].into_iter().flatten().find(|w| part.setting(w).is_some())
}

/// All settings that belong to a group.
fn words(group: &Group) -> Vec<String> {
    let word = |i: &Item| match i {
        Number(w, ..) | Switch(w, ..) => Some(w.to_string()),
        Tone(w, _) => Some(format!("{w}.color")),
        Head(_) => None,
    };
    group.items.iter().filter_map(word).collect()
}

/// Short numbers, as fine as a hand can choose.
fn round(value: f32, [low, high]: [f32; 2]) -> f32 {
    let steps = match high - low {
        d if d > 80.0 => 1.0,
        d if d > 12.0 => 10.0,
        _ => 100.0,
    };
    (value * steps).round() / steps
}

/// Group, name and help of all screen effects, for the search.
pub fn screen_words() -> Vec<(&'static str, &'static str, &'static str)> {
    let mut all = Vec::new();
    for group in GROUPS {
        for item in group.items {
            match item {
                Number(_, name, help) => all.push((group.name, *name, *help)),
                _ => {}
            }
        }
    }
    all
}

impl Editor {
    pub fn open_screen_group(&mut self, name: &'static str) {
        if !self.open.groups.contains(&name) {
            self.open.groups.push(name);
        }
    }

    /// A number of a screen effect as it is now.
    fn screen_value(&self, place: usize) -> f32 {
        let held = self.dialing.iter().flat_map(|d| &d.now).find(|n| n.0 == place);
        let c = &SCREEN[place];
        held.map(|n| n.1).or_else(|| Some(self.program().shared[self.program().find(&format!("effect {}", c.name))?].1)).unwrap_or(c.first)
    }

    /// Shows the screen effects in the scene, on what players see first.
    pub(in crate::editor) fn scene_effects(&mut self, engine: &mut Engine, visible: bool) {
        engine.eye.screen = Default::default();
        engine.eye.over.clear();
        if !visible || self.open.plain {
            return;
        }
        let mut screen = crate::show::screen(|i| Some(self.screen_value(i)), self.clock);
        if !screen.needed() {
            return;
        }
        let eye = self.eye();
        let size = Vec2::from(self.program().game.size) * eye.zoom;
        let at = eye.window * 0.5 - eye.center * Vec2::new(1.0, -1.0) * eye.zoom - size * 0.5;
        screen.area = Some([at.x, at.y, size.x, size.y]);
        screen.unit = eye.zoom;
        engine.eye.screen = screen;
        engine.eye.over = self.tables.as_ref().unwrap().all().chain([self.stage.as_ref().unwrap().marks()]).chain(self.play.world.iter().flat_map(|w| w.clear())).collect();
    }

    pub(super) fn screen_part(&mut self, f: &mut Flow, part: Option<&Part>) {
        let own = self.program().game.shader.clone();
        let count = GROUPS.iter().filter(|g| words(g).iter().any(|w| written(part, w).is_some())).count() + own.is_some() as usize;
        let state = if count == 0 { "none".into() } else { format!("{count} on") };
        if !self.section(f, Sign::Eye, "Screen effects", false, &state) {
            return;
        }
        let r = f.row(ROW);
        if self.ui.over(r) {
            self.hint = "If the scene shows the screen effects while you build. Players always see them".into();
        }
        if self.ui.switch(r, None, "Show them in the scene", !self.open.plain) {
            self.open.plain = !self.open.plain;
        }
        for group in GROUPS {
            let open = self.open.groups.contains(&group.name);
            let given: Vec<String> = words(group).iter().filter_map(|w| written(part, w)).collect();
            let r = f.row(ROW);
            let (head, back) = with_button(r, 40.0);
            let head = if given.is_empty() { r } else { head };
            if self.ui.row(head, Some(group.sign), group.name, false) {
                if open { self.open.groups.retain(|g| *g != group.name) } else { self.open.groups.push(group.name) }
            }
            self.ui.sign(if open { Sign::Opened } else { Sign::Folded }, head.end().x - 9.0, head.middle().y, true, FAINT);
            if !given.is_empty() {
                // Something here is not as it was at first.
                self.ui.round(Rect::new(head.end().x - 24.0, head.middle().y - 2.0, 4.0, 4.0), LEMON, 2.0);
                if self.ui.button(back, "Reset", Style::Ghost) {
                    self.change("", format!("{} is as at first", group.name), move |d| {
                        given.iter().try_for_each(|name| d.put(None, name, None))
                    });
                }
            }
            if open {
                // Without the first one, the others change nothing that can be seen.
                let asleep = group.main.is_some_and(|m| self.screen_value(place_of(m)) == 0.0);
                for item in group.items {
                    self.screen_item(f, part, group, item, asleep);
                }
                f.y += FAR;
            }
        }
        self.shader_choice(f, None, own.as_ref());
    }

    fn screen_item(&mut self, f: &mut Flow, part: Option<&Part>, group: &Group, item: &Item, asleep: bool) {
        const NAME: f32 = 74.0;
        const FIELD: f32 = 38.0;
        const CROSS: f32 = 13.0;
        if let Head(text) = item {
            f.y += FAR;
            let r = f.row(12.0);
            return self.ui.text(text, r.at.x, r.middle().y, TINY, FAINT, Align::Left);
        }
        let (word, label) = match item {
            Number(word, label, _) => (word.to_string(), *label),
            Switch(word, ..) => (word.to_string(), ""),
            Tone(word, label) => (format!("{word}.color"), *label),
            Head(_) => unreachable!(),
        };
        let given = written(part, &word);
        let name = given.clone().unwrap_or(word);
        let r = f.row(ROW);
        let cross = given.is_some() && self.ui.over(r);
        if self.ui.flashes(label, r) {
            self.ui.round(r, LEMON_DEEP, ROUND);
        }
        let text = self.ui.fit(label, SMALL, NAME - if cross { CROSS + 4.0 } else { 4.0 });
        self.ui.text(&text, r.at.x, r.middle().y, SMALL, DIM, Align::Left);
        let button = Rect::new(r.at.x + NAME - CROSS - 2.0, r.at.y + 3.0, CROSS, r.size.y - 6.0);
        if cross && self.ui.sign_button(button, Some(Sign::Cross), "", Style::Ghost) {
            self.set(None, &name, None);
        }
        let room = Rect::new(r.at.x + NAME, r.at.y, r.size.x - NAME, r.size.y);
        match item {
            Number(word, _, help) => {
                let place = place_of(word);
                let c: &Control = &SCREEN[place];
                let value = self.screen_value(place);
                let half = self.program().game.size.map(|s| (s * 0.5).round());
                let range = match word.rsplit_once('.') {
                    Some((_, "x")) => [-half[0], half[0]],
                    Some((_, "y")) => [-half[1], half[1]],
                    _ => c.range,
                };
                if self.ui.over(r) {
                    let first = if asleep && group.main != Some(word) { "Give it an amount first. " } else { "" };
                    self.hint = format!("{first}{help}. In a script: {word} = {}", number_text(if value == c.first { c.usual } else { value }));
                }
                let bar = Rect::new(room.at.x, r.at.y, room.size.x - FIELD - 7.0, r.size.y);
                if let Some(new) = self.ui.dial(&format!("dial {word}"), bar, value, range, c.first, asleep && group.main != Some(word)) {
                    let new = round(new, range);
                    self.dialing = Some(Dialing { name: name.clone(), text: number_text(new), now: vec![(place, new)] });
                }
                let field = Rect::new(r.end().x - FIELD, r.at.y, FIELD, r.size.y);
                if let Some(new) = self.ui.number(&format!("screen {word}"), field, value, 0.1, given.is_none()) {
                    self.set(None, &name, Some(number_text(new.clamp(c.range[0], c.range[1]))));
                }
            }
            Switch(word, names, help) => {
                let still = self.screen_value(place_of(word)) > 0.0;
                if self.ui.over(r) {
                    self.hint = help.to_string();
                }
                if let Some(i) = self.ui.choices(room, &names[..], Some(still as usize), |_| {}) {
                    self.set(None, &name, (i == 1).then(String::new));
                }
            }
            Tone(word, _) => {
                let places = PARTS.map(|p| place_of(&format!("{word}.{p}")));
                let now = places.map(|p| self.screen_value(p));
                let [red, green, blue] = now.map(|n| n as u8);
                if self.ui.over(r) {
                    self.hint = format!("Click the colour to change it. In a script: {word}.red = 255, and also green and blue");
                }
                // The name is there already. This line is drawn again, with the box for the colour.
                f.y = r.at.y;
                f.x += NAME - 60.0;
                f.wide -= NAME - 60.0;
                let chosen = self.color_box(f, "", &format!("screen {word}"), [red, green, blue, 255], false, true);
                f.x -= NAME - 60.0;
                f.wide += NAME - 60.0;
                if let Some(([r, g, b, _], done)) = chosen {
                    let new = [r, g, b].map(f32::from);
                    let text = new.map(number_text).join(" ");
                    if done {
                        self.set(None, &name, Some(text));
                    } else {
                        self.dialing = Some(Dialing { name: name.clone(), text, now: places.into_iter().zip(new).collect() });
                    }
                }
            }
            Head(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use boltberry_script::screen_word;

    #[test]
    fn every_number_of_the_language_can_be_changed_here() {
        let mut here = Vec::new();
        for item in GROUPS.iter().flat_map(|g| g.items) {
            match item {
                Number(word, ..) | Switch(word, ..) => here.push(word.to_string()),
                Tone(word, _) => here.extend(PARTS.map(|p| format!("{word}.{p}"))),
                Head(_) => {}
            }
        }
        for word in &here {
            assert_eq!(screen_word(word).unwrap().name, word);
        }
        for c in SCREEN {
            assert!(here.iter().any(|w| w == c.name), "{} is missing", c.name);
        }
    }
}
