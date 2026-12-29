//! The part of the right side for berries that show what a camera of their own sees.

use super::*;
use boltberry_script::FILLS;

/// Beside each other in the script, but easier to read like this.
const PLACES: [&str; 9] = ["left half", "right half", "top half", "bottom half", "top left", "top right", "bottom left", "bottom right", "whole window"];

impl Editor {
    /// Berries to choose from, as many as one likes. The answer is all of them when that changed.
    #[allow(clippy::too_many_arguments)]
    fn pick_many(&mut self, f: &mut Flow, label: &str, list: &'static str, now: &[String], without: &str, all: &[String], help: &str) -> Option<Vec<String>> {
        let (r, away) = f.with_cross(&mut self.ui, label, !now.is_empty());
        if self.ui.over(r) {
            self.hint = help.into();
        }
        let open = self.open.list == Some(list);
        let words = if now.is_empty() { without.to_string() } else { now.join(", ") };
        let words = self.ui.fit(&words, SMALL, r.size.x - 30.0);
        if self.ui.sign_button(r, Some(if open { Sign::Opened } else { Sign::Folded }), &words, Style::Plain) {
            self.open.list = (!open).then_some(list);
        }
        if away {
            self.open.list = None;
            return Some(Vec::new());
        }
        if !open {
            return None;
        }
        let mut chosen = None;
        for two in all.chunks(2) {
            let r = f.row(ROW);
            for (i, name) in two.iter().enumerate() {
                let on = now.contains(name);
                if self.ui.button(r.column(i, 2), name, if on { Style::On } else { Style::Plain }) {
                    let mut new = now.to_vec();
                    if on { new.retain(|n| n != name) } else { new.push(name.clone()) }
                    chosen = Some(new);
                }
            }
        }
        chosen
    }

    /// The names after a setting, like `camera.hides Cloud Tree`.
    fn names_in(part: &Part, setting: &str) -> Vec<String> {
        part.setting(setting).map_or(Vec::new(), |s| s.split_whitespace().map(Into::into).collect())
    }

    pub(super) fn lens_part(&mut self, f: &mut Flow, part: &Part, kind: &KindInfo) {
        let Some(lens) = &kind.lens else { return };
        let name = kind.name.clone();
        let kinds = &self.program().kinds;
        let follows: Vec<String> = lens.follows.iter().map(|k| kinds[*k].name.clone()).collect();
        let seen: Vec<String> = kinds.iter().filter(|k| !k.fixed && !k.built_in && k.lens.is_none()).map(|k| k.name.clone()).collect();
        let about = if lens.whole { "whole world".into() } else if follows.is_empty() { "one place".into() } else { follows.join(", ") };
        if !self.section(f, Sign::Camera, "Camera", true, &about) {
            return;
        }
        let now = if lens.whole { 1 } else if follows.is_empty() { 2 } else { 0 };
        let r = f.row(ROW);
        if let Some(to) = self.ui.choices(r, &["Follows", "Whole world", "One place"], Some(now), |_| {})
            && to != now
        {
            let (berry, first, size) = (name.clone(), seen.first().cloned(), self.program().game.size);
            let no_world = self.program().game.world.is_none();
            self.change("", format!("{name} shows something else"), move |d| match to {
                0 => match first {
                    Some(first) => d.put(Some(&berry), "camera", Some(&first)),
                    None => Err("There is no berry yet that it could follow".into()),
                },
                1 => {
                    if no_world {
                        d.put(None, "world", Some(&format!("{} {}", number_text(size[0] * 3.0), number_text(size[1]))))?;
                    }
                    d.put(Some(&berry), "camera", Some("world"))
                }
                _ => d.put(Some(&berry), "camera", Some("0 0")),
            });
        }
        if now == 0 && let Some(all) = self.pick_many(f, "Goes after", "lens follows", &follows, "Nobody", &seen, "With more than one it looks between them") {
            self.set(Some(&name), "camera", Some(if all.is_empty() { "0 0".into() } else { all.join(" ") }));
        }
        let first = |column: &str| kind.columns.iter().find(|c| c.0 == column).map_or(0.0, |c| c.1);
        if now == 2 {
            self.explained(f, "The middle of its picture, in the world. A script can move it: camera.x = 100", |e, f| {
                e.two_numbers(f, Some(part), "Looks at", "camera", [first("camera x"), first("camera y")], 10.0, [-1e6, 1e6]);
            });
        }
        self.explained(f, "1 is like the game. 0.2 shows five times as much", |e, f| {
            e.one_number(f, Some(part), "Zoom", "camera.zoom", first("camera zoom"), 0.05, [0.01, 100.0]);
        });
        let place = lens.fills.and_then(|f| FILLS.iter().position(|p| p.1 == f)).map(|i| PLACES[i]);
        let all = PLACES.map(String::from);
        if let Some(to) = self.pick_or(f, "Fills", "lens fills", place, "Its own size", &all, "It fills this part of the window, however big that is. For two players on one screen") {
            let to = to.and_then(|to| PLACES.iter().position(|p| *p == to)).map(|i| FILLS[i].0.to_string());
            self.set(Some(&name), "fills", to);
        }
        let hides = Self::names_in(part, "camera.hides");
        if let Some(all) = self.pick_many(f, "Hides", "lens hides", &hides, "Shows all", &seen, "This camera does not show these berries, like clouds on a small map") {
            self.set(Some(&name), "camera.hides", (!all.is_empty()).then(|| all.join(" ")));
        }
        let shows = Self::names_in(part, "camera.shows");
        if (!shows.is_empty() || self.wants("lens"))
            && let Some(all) = self.pick_many(f, "Shows only", "lens shows", &shows, "All", &seen, "This camera shows only these berries")
        {
            self.set(Some(&name), "camera.shows", (!all.is_empty()).then(|| all.join(" ")));
        }
        if self.wants("lens") || part.setting("camera.angle").is_some() {
            self.explained(f, "How many degrees the camera is turned", |e, f| {
                e.one_number(f, Some(part), "Angle", "camera.angle", first("camera angle"), 5.0, [-360.0, 360.0]);
            });
        }
        if now == 0 {
            let follow = lens.follow.clone();
            self.follow_part(f, Some(part), &follow, kind.size, "lens");
        }
        if !self.wants("lens") && self.ui.sign_button(f.row(ROW), Some(Sign::More), "More for the camera", Style::Ghost) {
            self.wanted.push("lens");
        }
    }

    /// Which cameras show a berry, if not all of them do.
    pub(super) fn seen_part(&mut self, f: &mut Flow, part: &Part, kind: &KindInfo) {
        let all: Vec<String> = self.program().kinds.iter().filter(|k| k.lens.is_some()).map(|k| k.name.clone()).collect();
        let now = Self::names_in(part, "seen");
        if all.is_empty() || kind.fixed || kind.lens.is_some() || now.is_empty() && !self.wants("seen") {
            return;
        }
        if let Some(new) = self.pick_many(f, "Seen in", "seen", &now, "Everywhere", &all, "Only these cameras show it, like a mark on a small map") {
            self.set(Some(&kind.name.clone()), "seen", (!new.is_empty()).then(|| new.join(" ")));
        }
    }

    /// Two cameras side by side, or a small map in a corner, ready to play.
    pub(in crate::editor) fn new_cameras(&mut self, map: bool) {
        self.later(move |e, g| {
            let program = e.program();
            let (game, world) = (program.game.size, program.game.world);
            // Whoever the game is about: the camera's berries first, and then those that move.
            let can = |k: &KindInfo| !k.fixed && !k.built_in && k.lens.is_none() && k.text.is_none();
            let mut heroes: Vec<String> = program.game.camera.iter().map(|k| program.kinds[*k].name.clone()).collect();
            let moves = |k: &&KindInfo| can(k) && k.body == Body::Physics;
            heroes.extend(program.kinds.iter().filter(moves).chain(program.kinds.iter().filter(|k| can(k))).map(|k| k.name.clone()));
            let mut found: Vec<String> = Vec::new();
            for name in heroes {
                if !found.contains(&name) {
                    found.push(name);
                }
            }
            if found.is_empty() && !map {
                e.message = "Make a berry for each player first".into();
                return;
            }
            let second = found.get(1).or(found.first()).cloned();
            let message = match &second {
                _ if map => "A small map of the whole world. Drag it where you like".to_string(),
                Some(second) => format!("The left half follows {}, the right half {second}. Press Play to see it", found[0]),
                None => String::new(),
            };
            let mut first = String::new();
            let done = e.apply(g, "", &message, true, |d| {
                if map {
                    first = d.free_name("Map");
                    let size = world.unwrap_or([game[0] * 3.0, game[1]]);
                    if world.is_none() {
                        d.put(None, "world", Some(&format!("{} {}", number_text(size[0]), number_text(size[1]))))?;
                    }
                    // As wide as a quarter of the screen, or as high.
                    let small = (game[0] * 0.3 / size[0]).min(game[1] * 0.3 / size[1]);
                    let [wide, high] = size.map(|s| (s * small).round().max(20.0));
                    d.new_berry(&first, &format!("  camera world\n  fixed top right\n  size {} {}\n  round 8\n  color 205 215 230\n", number_text(wide), number_text(high)))?;
                    return d.place(&first, ((game[0] - wide) * 0.5 - 16.0).round(), ((game[1] - high) * 0.5 - 16.0).round());
                }
                for (side, hero, x) in [("Left", &found[0], -0.25), ("Right", second.as_ref().expect("there is one"), 0.25)] {
                    let name = d.free_name(side);
                    d.new_berry(&name, &format!("  camera {hero}\n  fills {}\n", side.to_lowercase()))?;
                    d.place(&name, game[0] * x, 0.0)?;
                    if first.is_empty() {
                        first = name;
                    }
                }
                Ok(())
            });
            if done {
                (e.about, e.page, e.selected) = (Some(first), Page::Scene, Vec::new());
            }
        });
    }
}
