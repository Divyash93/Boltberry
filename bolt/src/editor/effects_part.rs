//! The parts of the right side that are for the eye: light, particles, screen effects and shaders.

use super::*;
use boltberry_script::{EFFECTS, EffectInfo, Shading};

#[path = "screen_part.rs"]
mod screen_part;
pub use screen_part::{Dialing, screen_words};

/// What a new shader file has in it: the picture as it is, with a wave.
const NEW_SHADER: &str = "// Works out the colour of every pixel. Change a number, save, and look.
fn pixel(in: Pixel) -> vec4<f32> {
    let wave = sin(in.time * 4.0 + in.uv.y * 12.0) * 0.03;
    return picture(in.uv + vec2(wave, 0.0)) * in.color;
}
";

/// What is open on the right side.
#[derive(Default)]
pub struct Open {
    /// The list to choose from: "picture", "stream", "relief", "font" or "shader".
    pub list: Option<&'static str>,
    /// The own effect that is being changed.
    effect: Option<String>,
    /// Shader files in the game's folder.
    pub shaders: Vec<String>,
    /// Groups of screen effects that are open.
    pub groups: Vec<&'static str>,
    /// The scene shows the game without screen effects.
    pub plain: bool,
}

fn range_text([a, b]: [f32; 2]) -> String {
    if a == b { number_text(a) } else { format!("{} to {}", number_text(a), number_text(b)) }
}

impl Editor {
    /// A button that opens a list, with a × while something is chosen. The answer is what was
    /// chosen now: Some(None) is nothing.
    fn pick(&mut self, f: &mut Flow, label: &str, list: &'static str, now: Option<&str>, all: &[String], help: &str) -> Option<Option<String>> {
        self.pick_or(f, label, list, now, "None", all, help)
    }

    /// `without` is what the button says while nothing is chosen.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pick_or(&mut self, f: &mut Flow, label: &str, list: &'static str, now: Option<&str>, without: &str, all: &[String], help: &str) -> Option<Option<String>> {
        let (r, away) = f.with_cross(&mut self.ui, label, now.is_some());
        if self.ui.over(r) {
            self.hint = help.into();
        }
        let open = self.open.list == Some(list);
        if self.ui.sign_button(r, Some(if open { Sign::Opened } else { Sign::Folded }), now.unwrap_or(without), Style::Plain) {
            self.open.list = (!open).then_some(list);
        }
        let mut chosen = away.then_some(None);
        if open {
            for three in all.chunks(3) {
                let r = f.row(ROW);
                for (i, name) in three.iter().enumerate() {
                    let on = now == Some(name.as_str());
                    if self.ui.button(r.column(i, 3), name, if on { Style::On } else { Style::Plain }) {
                        chosen = Some(Some(name.clone()));
                    }
                }
            }
        }
        if chosen.is_some() {
            self.open.list = None;
        }
        chosen
    }

    /// The font of a text, or without a berry of all texts.
    pub(super) fn font_choice(&mut self, f: &mut Flow, part: Option<&Part>, berry: Option<&str>) {
        let now = part.and_then(|p| p.setting("font")).map(|s| s.trim_matches('"').to_string());
        let all: Vec<String> = self.media.iter().filter(|m| home::kind_of(m) == Media::Font).cloned().collect();
        let game = self.program().game.font.map(|i| self.program().fonts[i].1.clone()).filter(|_| berry.is_some());
        let help = if berry.is_some() { "The letters of this text. A font for all texts is in \"Project settings\"" } else { "The letters of all texts" };
        let picked = self.pick_or(f, "Font", "font", now.as_deref(), game.as_deref().unwrap_or("Built in"), &all, help);
        if all.is_empty() && self.open.list == Some("font") {
            f.note(&mut self.ui, "Drop a .ttf or .otf file into this window.");
        }
        if let Some(to) = picked {
            self.set(berry, "font", to.map(|n| format!("\"{n}\"")));
        }
    }

    fn shader_choice(&mut self, f: &mut Flow, berry: Option<&str>, now: Option<&Shading>) {
        const NEW: &str = "New file";
        let file = now.map(|s| self.program().shaders[s.file].1.clone());
        let all: Vec<String> = self.open.shaders.iter().cloned().chain([NEW.into()]).collect();
        let help = "Your own shader: a .wgsl file that works out the colour of every pixel";
        let picked = self.pick(f, "Shader", "shader", file.as_deref(), &all, help);
        self.creator_button(f, berry, file.as_deref());
        let Some(to) = picked else { return };
        let to = match to {
            Some(name) if name == NEW => match self.new_shader("wave", NEW_SHADER) {
                Ok(name) => Some(name),
                Err(e) => return self.message = e,
            },
            other => other,
        };
        let message = to.as_ref().map_or("No shader any more".into(), |n| format!("{n} works out the colours. It can be changed while you play"));
        let berry = berry.map(String::from);
        self.change("", message, move |d| d.put(berry.as_deref(), "shader", to.map(|n| format!("\"{n}\"")).as_deref()));
    }

    pub(in crate::editor) fn new_shader(&mut self, first: &str, text: &str) -> Result<String, String> {
        let folder = self.folder();
        let names = (1..).map(|n| if n == 1 { format!("{first}.wgsl") } else { format!("{first}{n}.wgsl") });
        let name: String = names.into_iter().find(|n: &String| !folder.join(n).exists()).unwrap();
        std::fs::write(folder.join(&name), text).map_err(|e| format!("I can not write {name}: {e}"))?;
        self.open.shaders.push(name.clone());
        Ok(name)
    }

    /// For a berry: if it shines, what it leaves behind, and its shader.
    pub(super) fn berry_eye_part(&mut self, f: &mut Flow, part: &Part, kind: &KindInfo) {
        let name = kind.name.clone();
        let shines = kind.light.is_some() || self.wants("light");
        let leaves = kind.stream.is_some() || self.wants("stream");
        let shader = kind.shader.is_some() || self.wants("shader");
        let words: Vec<&str> = [(shines, "light"), (kind.shadow, "shadow"), (kind.relief.is_some(), "relief"), (kind.trail.is_some(), "trail"), (leaves, "particles"), (shader, "shader")].iter().filter(|w| w.0).map(|w| w.1).collect();
        if words.is_empty() || !self.section(f, Sign::Light, "Light and effects", true, &words.join(", ")) {
            return;
        }
        if shines {
            self.light_lines(f, part, kind);
        }
        let first = |name: &str| kind.columns.iter().find(|c| c.0 == name).map_or(0.0, |c| c.1);
        if kind.shadow {
            self.explained(f, "Lamps can not shine through it. 1 stops all light, 0.5 a half, like colored glass", |e, f| {
                e.one_number(f, Some(part), "Shadow", "shadow", first("shadow"), 0.05, [0.0, 1.0]);
            });
        }
        if let Some(relief) = &kind.relief {
            self.relief_lines(f, part, &name, relief);
        }
        if kind.trail.is_some() {
            self.trail_lines(f, part, kind);
        }
        if leaves {
            self.stream_line(f, kind);
        }
        if shader {
            self.shader_choice(f, Some(&name), kind.shader.as_ref());
        }
    }

    fn relief_lines(&mut self, f: &mut Flow, part: &Part, name: &str, relief: &boltberry_script::Relief) {
        let file = relief.file.map(|i| self.program().pictures[i].name.clone());
        if file.is_none() {
            self.explained(f, "Lamps shine on it from one side, so it does not look flat. Less than 0 turns it inside out", |e, f| {
                e.one_number(f, Some(part), "Relief", "relief", relief.strong, 0.1, [-10.0, 10.0]);
            });
        }
        let all: Vec<String> = self.media.iter().filter(|m| home::kind_of(m) == Media::Picture).cloned().collect();
        let help = "A normal map is a picture that says where every pixel looks to. Without one, the relief is made out of the picture itself";
        if let Some(to) = self.pick_or(f, "Its map", "relief", file.as_deref(), "Made by itself", &all, help) {
            self.set(Some(name), "relief", Some(to.map_or(String::new(), |n| format!("\"{n}\""))));
        }
    }

    fn trail_lines(&mut self, f: &mut Flow, part: &Part, kind: &KindInfo) {
        let name = kind.name.clone();
        let first = |name: &str| kind.columns.iter().find(|c| c.0 == name).map_or(0.0, |c| c.1);
        let (r, gone) = f.with_cross(&mut self.ui, "Trail", part.setting("trail").is_some());
        if self.ui.over(r) {
            self.hint = "How many seconds it can be seen".into();
        }
        if gone {
            let berry = name.clone();
            return self.change("", format!("{name} has no trail any more"), move |d| {
                d.put(Some(&berry), "trail", None)?;
                d.put(Some(&berry), "thick", None)
            });
        }
        let color = kind.trail.flatten();
        let line = |seconds: f32, color: Option<[u8; 4]>| match color {
            None => number_text(seconds),
            Some([r, g, b, 255]) => format!("{} {r} {g} {b}", number_text(seconds)),
            Some([r, g, b, a]) => format!("{} {r} {g} {b} {a}", number_text(seconds)),
        };
        if let Some(new) = self.ui.number(&format!("{name} trail"), r, first("trail"), 0.05, false) {
            self.set(Some(&name), "trail", Some(line(new.clamp(0.0, 30.0), color)));
        }
        if let Some((new, _)) = self.color_box(f, "Its color", &format!("{name} trail color"), color.unwrap_or(kind.color), true, false) {
            self.set(Some(&name), "trail", Some(line(first("trail"), Some(new))));
        }
        self.explained(f, "How wide it is at the berry. 0 is as wide as the berry", |e, f| {
            e.one_number(f, Some(part), "Thick", "thick", first("thick"), 1.0, [0.0, 1e4]);
        });
    }

    /// For water: how it is seen, and how it moves.
    pub(super) fn water_part(&mut self, f: &mut Flow, part: &Part, kind: &KindInfo) {
        let Some(above) = kind.water else { return };
        let name = kind.name.clone();
        if !self.section(f, Sign::Drop, "Water", true, if above { "from above" } else { "from the side" }) {
            return;
        }
        let r = f.named(&mut self.ui, "Seen from");
        if let Some(i) = self.ui.choices(r, &["the side", "above"], Some(above as usize), |_| {}) {
            self.set(Some(&name), "water", Some(if i == 1 { "from above".into() } else { String::new() }));
        }
        let first = |name: &str| kind.columns.iter().find(|c| c.0 == name).map_or(0.0, |c| c.1);
        for (label, setting, step, range, hint) in [
            ("Waves", "waves", 0.5, [0.0, 200.0], "How high the waves are. 0 is like glass"),
            ("Mirror", "reflect", 0.05, [0.0, 1.0], if above { "How brightly the sky shines on it" } else { "How much it mirrors what is above it, on the layers behind it" }),
            ("Flow", "flow", 5.0, [-5000.0, 5000.0], "How fast it flows to the right. Less than 0 is to the left"),
        ] {
            self.explained(f, hint, |e, f| e.one_number(f, Some(part), label, setting, first(setting), step, range));
        }
        f.note(&mut self.ui, "The fourth number of its color says how clear the water is.");
    }

    fn light_lines(&mut self, f: &mut Flow, part: &Part, kind: &KindInfo) {
        let name = kind.name.clone();
        let (r, dark) = f.with_cross(&mut self.ui, "Light", kind.light.is_some());
        if self.ui.over(r) {
            self.hint = "How far it shines. Make the game dark in \"Project settings\" to see it".into();
        }
        match kind.light {
            None => {
                if self.ui.button(r, "None", Style::Plain) {
                    self.set(Some(&name), "light", Some("200".into()));
                }
            }
            Some(_) if dark => {
                let berry = name.clone();
                self.change("", format!("{name} does not shine any more"), move |d| {
                    d.put(Some(&berry), "cone", None)?;
                    d.put(Some(&berry), "aim", None)?;
                    d.put(Some(&berry), "light", None)?;
                    d.put(Some(&berry), "bright", None)
                });
            }
            Some(color) => {
                let first = |name: &str| kind.columns.iter().find(|c| c.0 == name).map_or(0.0, |c| c.1);
                let line = |reach: f32, [r, g, b]: [u8; 3]| {
                    if [r, g, b] == [255, 240, 210] { number_text(reach) } else { format!("{} {r} {g} {b}", number_text(reach)) }
                };
                if let Some(new) = self.ui.number(&format!("{name} light"), r, first("light"), 10.0, false) {
                    self.set(Some(&name), "light", Some(line(new.max(0.0), color)));
                }
                let [r, g, b] = color;
                if let Some(([r, g, b, _], _)) = self.color_box(f, "Its color", &format!("{name} light color"), [r, g, b, 255], false, false) {
                    self.set(Some(&name), "light", Some(line(first("light"), [r, g, b])));
                }
                self.one_number(f, Some(part), "Bright", "bright", first("bright"), 0.1, [0.0, 100.0]);
                let r = f.row(ROW);
                if self.ui.over(r) {
                    self.hint = "A beam, like from a torch or a street lamp, and not light all around".into();
                }
                if self.ui.switch(r, Some(Sign::Light), "Only in one direction", kind.cone) {
                    let (berry, on) = (name.clone(), kind.cone);
                    let message = if on { "It shines all around" } else { "It shines in one direction. Aim says where to" };
                    self.change("", message.into(), move |d| {
                        d.put(Some(&berry), "aim", None)?;
                        d.put(Some(&berry), "cone", (!on).then_some("60"))
                    });
                }
                if kind.cone {
                    self.explained(f, "How many degrees wide the beam is", |e, f| {
                        e.one_number(f, Some(part), "Width", "cone", first("cone"), 5.0, [1.0, 360.0]);
                    });
                    self.explained(f, "Where it shines to: 0 is right, 90 is up, -90 is down. It also turns with the berry", |e, f| {
                        e.one_number(f, Some(part), "Aim", "aim", first("aim"), 15.0, [-360.0, 360.0]);
                    });
                }
            }
        }
    }

    fn stream_line(&mut self, f: &mut Flow, kind: &KindInfo) {
        let name = kind.name.clone();
        let now = kind.stream.map(|i| self.program().effects[i].name.clone());
        let mut all: Vec<String> = self.own_effects();
        all.extend(EFFECTS.iter().filter(|e| !all.iter().any(|a| a == *e)).map(|e| e.to_string()).collect::<Vec<_>>());
        let help = "What it leaves behind while it moves, like smoke. More of it: stream = 2";
        if let Some(to) = self.pick(f, "Particles", "stream", now.as_deref(), &all, help) {
            let message = to.as_ref().map_or(format!("{name} leaves nothing behind"), |n| format!("{name} leaves {n} behind"));
            let berry = name.clone();
            self.change("", message, move |d| d.put(Some(&berry), "stream", to.as_deref()));
        }
    }

    fn own_effects(&self) -> Vec<String> {
        self.outline.iter().filter(|p| p.1.effect).filter_map(|p| p.1.name.clone()).collect()
    }

    /// For the game: what is done to the whole screen, and its own particles.
    pub(super) fn game_eye_part(&mut self, f: &mut Flow, part: Option<&Part>) {
        self.screen_part(f, part);
        let count = self.own_effects().len();
        if !self.section(f, Sign::Sparks, "Own particles", count > 0, &count.to_string()) {
            return;
        }
        f.note(&mut self.ui, "Start them in a script, like: burst Boom");
        for name in self.own_effects() {
            let open = self.open.effect.as_ref() == Some(&name);
            let (r, away) = with_button(f.row(ROW), 22.0);
            if self.ui.row(r, Some(if open { Sign::Opened } else { Sign::Folded }), &name, open) {
                self.open.effect = (!open).then(|| name.clone());
            }
            if self.ui.sign_button(away, Some(Sign::Trash), "", Style::Ghost) {
                let gone = name.clone();
                self.change("", format!("{name} is gone"), move |d| d.remove_effect(&gone));
            }
            let info = self.program().effects.iter().find(|e| e.name == name).cloned();
            if let (true, Some(info)) = (open, info) {
                self.effect_numbers(f, &name, &info);
            }
        }
        if self.ui.sign_button(f.row(ROW), Some(Sign::Plus), "New particles", Style::Plain) {
            let name = (1..).map(|n| if n == 1 { "Boom".into() } else { format!("Boom{n}") });
            let name: String = name.into_iter().find(|n| !self.own_effects().contains(n)).unwrap();
            self.open.effect = Some(name.clone());
            let message = format!("Write this into a script: burst {name}");
            self.change("", message, move |d| {
                d.new_effect(&name, "  amount 60\n  life 0.4 to 0.9\n  speed 60 to 300\n  size 14 to 2\n  color 255 210 90 to 255 80 20\n  slow 2\n  glow\n")
            });
        }
    }

    /// The numbers of one own effect.
    fn effect_numbers(&mut self, f: &mut Flow, name: &str, e: &EffectInfo) {
        let set = |me: &mut Self, what: &'static str, to: Option<String>| {
            let message = format!("{what} {}", to.as_deref().unwrap_or("is gone"));
            let effect = name.to_string();
            me.change(&format!("effect {name} {what}"), message, move |d| d.effect_setting(&effect, what, to.as_deref()));
        };
        let pairs = [
            ("Life", "life", e.life, 0.1, [0.01, 600.0], "Seconds. Every particle gets something between the two"),
            ("Speed", "speed", e.speed, 10.0, [-1e5, 1e5], "Every particle gets something between the two"),
            ("Size", "size", e.size, 1.0, [0.0, 1e4], "At the beginning, and at the end"),
        ];
        for (label, what, now, step, [low, high], help) in pairs {
            let r = f.named(&mut self.ui, label);
            if self.ui.over(r) {
                self.hint = help.into();
            }
            for i in 0..2 {
                if let Some(new) = self.ui.number(&format!("effect {name} {what} {i}"), r.column(i, 2), now[i], step, false) {
                    let mut to = now;
                    to[i] = new.clamp(low, high);
                    set(self, what, Some(range_text(to)));
                }
            }
        }
        let numbers = [
            ("Amount", "amount", e.amount, 5.0, "How many at once. When a berry leaves them behind: how many each second"),
            ("Direction", "direction", e.direction, 15.0, "0 is right, 90 is up"),
            ("Spread", "spread", e.spread, 15.0, "How wide they fly apart. 360 is everywhere"),
            ("Gravity", "gravity", e.gravity, 0.1, "1 falls like a berry, less than 0 goes up"),
            ("Slow", "slow", e.slow, 0.5, "How quickly the air stops them"),
            ("Spin", "spin", e.spin, 45.0, "Degrees each second"),
            ("Layer", "layer", e.layer, 1.0, "What is in front. The same number as a berry is in front of it"),
        ];
        for (label, what, now, step, help) in numbers {
            let r = f.named(&mut self.ui, label);
            if self.ui.over(r) {
                self.hint = help.into();
            }
            if let Some(new) = self.ui.number(&format!("effect {name} {what}"), r, now, step, false) {
                set(self, what, Some(number_text(if what == "amount" { new.clamp(0.0, 100_000.0) } else { new })));
            }
        }
        let r = f.row(ROW);
        if self.ui.over(r) {
            self.hint = "Colours add up, like fire. They shine in the dark too".into();
        }
        if self.ui.switch(r, Some(Sign::Light), "Glow", e.glow) {
            set(self, "glow", (!e.glow).then(String::new));
        }
        f.note(&mut self.ui, "Colours and pictures are in the script: color 255 210 90 to 255 80 20");
    }
}
