//! The states of a berry as boxes, and the ways between them as arrows. In a held game it shows in
//! which state a berry is at this moment, and which way it took there.

use super::panel::ROW;
use super::*;
use crate::why::Cause;
use boltberry_script::{At, KindInfo};

const HIGH: f32 = 22.0;
/// The words of a way are cut off when they are wider.
const WORDS: f32 = 130.0;

#[derive(Clone, Debug, PartialEq)]
enum Chosen {
    State(String),
    /// The line of a way.
    Way(At),
}

#[derive(Default)]
pub(super) struct Machine {
    /// The berry it was about in the last frame.
    of: String,
    chosen: Option<Chosen>,
    /// The state from which a new way is being pulled, or with None from any state.
    pull: Option<Option<usize>>,
}

/// Where every state stands: in a circle, the first one on the left. The last place is for "any state".
fn places(r: Rect, count: usize) -> Vec<Vec2> {
    let half = (r.size * 0.5 - Vec2::new(60.0, HIGH * 0.5 + 6.0)).clamp(Vec2::ONE, Vec2::new(330.0, 200.0));
    let one = |i: usize| {
        let turn = i as f32 / count.max(1) as f32 * std::f32::consts::TAU;
        r.middle() + if count < 2 { Vec2::ZERO } else { Vec2::new(-turn.cos(), -turn.sin()) * half }
    };
    // In a corner, where it hides no way.
    let any = r.middle() - half * Vec2::new(0.86, 1.0);
    (0..count).map(one).chain([any]).collect()
}

/// Where a line from the middle of a box leaves it.
fn edge(middle: Vec2, half: Vec2, way: Vec2) -> Vec2 {
    let far = (half / way.abs().max(Vec2::splat(1e-4))).min_element();
    middle + way * far
}

/// The lines that belong to the line `head`: how many, with those inside it that are empty.
fn block(lines: &[&str], head: usize) -> usize {
    let indent = |line: &str| line.len() - line.trim_start().len();
    let inside = lines[head + 1..].iter().take_while(|l| l.trim().is_empty() || indent(l) > indent(lines[head])).count();
    let empty = lines[head + 1..head + 1 + inside].iter().rev().take_while(|l| l.trim().is_empty()).count();
    1 + inside - empty
}

/// The text with other lines in place of `count` lines.
pub(super) fn with_lines(text: &str, at: usize, count: usize, new: &[String]) -> String {
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<&str> = text.lines().collect();
    let at = at.min(lines.len());
    lines.splice(at..(at + count).min(lines.len()), new.iter().map(String::as_str));
    lines.join(end) + end
}

impl Draft {
    /// The text of a file, the berry's first line and how many lines it has.
    fn berry_lines(&mut self, berry: &str) -> Result<(PathBuf, usize, usize), String> {
        let (path, part) = self.part(Some(berry))?;
        Ok((path, part.lines[0], part.lines[1] + 1 - part.lines[0]))
    }

    /// A new state at the end of a berry, with this line under it.
    fn new_state(&mut self, berry: &str, name: &str, inside: &[&str]) -> Result<(), String> {
        let (path, first, count) = self.berry_lines(berry)?;
        let new: Vec<String> = [String::new(), format!("  {name}")].into_iter().chain(inside.iter().map(|l| format!("    {l}"))).collect();
        self.with(&path, |text| with_lines(text, first + count, 0, &new))
    }

    /// What a berry gets when it has no states yet.
    pub(super) fn first_states(&mut self, berry: &str) -> Result<(), String> {
        self.new_state(berry, "state idle", &["go to move if key left or key right"])?;
        self.new_state(berry, "state move", &["every frame", "  x += (key right - key left) * 200 * dt", "go to idle if not key left and not key right"])
    }

    /// `head` is like `state idle`.
    fn new_way(&mut self, berry: &str, head: &str, to: &str) -> Result<(), String> {
        let (path, first, count) = self.berry_lines(berry)?;
        let way = format!("go to {to} after 1");
        let text = self.texts[&path].clone();
        let lines: Vec<&str> = text.lines().collect();
        let found = (first..first + count).find(|i| lines[*i].split('#').next().unwrap_or("").split_whitespace().eq(head.split_whitespace()));
        // It can also stand in a piece. Then the berry adds to it.
        let Some(at) = found else { return self.new_state(berry, head, &[&way]) };
        let deep = lines[at].len() - lines[at].trim_start().len();
        let last = at + block(&lines, at);
        let space = lines[at + 1..last].iter().find(|l| !l.trim().is_empty()).map_or(deep + 2, |l| l.len() - l.trim_start().len());
        let new = format!("{}{way}", " ".repeat(space));
        self.with(&path, |text| with_lines(text, last, 0, &[new]))
    }

    /// Other words for a way, or none to take it out.
    fn way(&mut self, path: &Path, line: usize, to: Option<String>) -> Result<(), String> {
        self.with(path, |text| {
            let old = text.lines().nth(line).unwrap_or("");
            let space = &old[..old.len() - old.trim_start().len()];
            let new: Vec<String> = to.iter().map(|t| format!("{space}{}", t.trim())).collect();
            with_lines(text, line, 1, &new)
        })
    }

    fn rename_state(&mut self, berry: &str, old: &str, new: &str) -> Result<(), String> {
        let good = new.starts_with(char::is_alphabetic) && new.chars().all(|c| c.is_alphanumeric() || c == '_');
        if !good {
            return Err("A state needs one word as its name, like: run".into());
        }
        let (path, first, count) = self.berry_lines(berry)?;
        self.with(&path, |text| {
            let lines: Vec<String> = text.lines().skip(first).take(count).map(|l| renamed(l, old, new)).collect();
            with_lines(text, first, count, &lines)
        })
    }

    /// Takes out a state and all ways to it.
    fn remove_state(&mut self, berry: &str, name: &str) -> Result<(), String> {
        let (path, first, count) = self.berry_lines(berry)?;
        let text = self.texts[&path].clone();
        let lines: Vec<&str> = text.lines().collect();
        let mut kept = Vec::new();
        let mut i = first;
        while i < first + count {
            let words: Vec<&str> = lines[i].split_whitespace().collect();
            match words[..] {
                ["state", n, ..] if n == name => i += block(&lines, i),
                ["go", "to", n, ..] if n == name => i += 1,
                _ => {
                    kept.push(lines[i].to_string());
                    i += 1;
                }
            }
        }
        self.with(&path, |text| with_lines(text, first, count, &kept))
    }
}

/// The line with another name for a state. Only where a state is meant, and not in words in quotes.
fn renamed(line: &str, old: &str, new: &str) -> String {
    let mut out = String::new();
    let mut before = [String::new(), String::new()];
    let mut rest = line;
    let mut quoted = false;
    while let Some(c) = rest.chars().next() {
        let is_name = |c: char| c.is_alphanumeric() || c == '_';
        let long = if is_name(c) { rest.find(|c: char| !is_name(c)).unwrap_or(rest.len()) } else { c.len_utf8() };
        let (word, more) = rest.split_at(long);
        quoted ^= c == '"';
        let [first, last] = &before;
        let state = last == "state" || last == "to" && first == "go" || ["=", "=="].contains(&last.as_str()) && first == "state" || last == "!=" && first == "state";
        out += if !quoted && state && word == old { new } else { word };
        if ["=", "!"].contains(&word) && matches!(last.as_str(), "=" | "!") {
            before[1] += word;
        } else if !c.is_whitespace() {
            before = [std::mem::take(&mut before[1]), word.into()];
        }
        rest = more;
    }
    out
}

impl Editor {
    /// The tab at the bottom of the scene.
    pub(super) fn states_part(&mut self, r: Rect) {
        let kind = self.program().kinds.iter().find(|k| Some(&k.name) == self.about.as_ref()).cloned();
        let middle = r.middle() - Vec2::new(0.0, 4.0);
        let Some(kind) = kind else {
            return self.ui.text("Choose a berry to see its states", middle.x, middle.y, SMALL, DIM, Align::Center);
        };
        if self.machine.of != kind.name {
            self.machine = Machine { of: kind.name.clone(), ..Machine::default() };
        }
        if !kind.machine {
            self.ui.text(&format!("{} has no states yet. With them it can stand, walk, jump and more, one at a time", kind.name), middle.x, middle.y - 14.0, SMALL, DIM, Align::Center);
            if self.ui.sign_button(Rect::new(middle.x - 55.0, middle.y + 2.0, 110.0, ROW), Some(Sign::Plus), "Give it states", Style::Plain) {
                self.add_states(&kind.name);
            }
            return;
        }
        let side = Rect::new(r.at.x, r.at.y, 200.0, r.size.y);
        self.states_side(side, &kind);
        self.ui.rect(Rect::new(side.end().x + 7.0, r.at.y - 5.0, 1.0, r.size.y + 6.0), LINE);
        let r = Rect::new(side.end().x + 14.0, r.at.y, r.size.x - 214.0, r.size.y);
        self.state_graph(r, &kind, None, true);
    }

    pub(super) fn add_states(&mut self, berry: &str) {
        let name = berry.to_string();
        self.change("", format!("{name} has two states. Pull from one to another to make a new way"), move |d| d.first_states(&name));
        self.open_states();
    }

    /// Opens the tab, high enough to see something.
    pub(super) fn open_states(&mut self) {
        if !self.is_out(docks::Part::Low(drawer::Tab::States)) {
            self.desk.tab = Some(drawer::Tab::States);
            self.desk.low = self.desk.low.max(250.0);
        }
        self.alone = false;
        self.desk.save();
    }

    /// On the left: the chosen state or way, and what can be done with it.
    fn states_side(&mut self, r: Rect, kind: &KindInfo) {
        let berry = kind.name.clone();
        let line = |i: f32| Rect::new(r.at.x, r.at.y + i * (ROW + 4.0), r.size.x, ROW);
        self.ui.strong(&berry, r.at.x + 2.0, line(0.0).middle().y, SMALL, TEXT, Align::Left);
        let add = Rect::new(r.end().x - 70.0, r.at.y, 70.0, ROW);
        if self.ui.sign_button(add, Some(Sign::Plus), "State", Style::Plain) {
            let name = (1..).map(|n| format!("state{n}")).find(|n| !kind.states.contains(n)).unwrap();
            self.machine.chosen = Some(Chosen::State(name.clone()));
            let berry = berry.clone();
            self.change("", format!("{name} is new. Pull from another state to it, so it can begin"), move |d| d.new_state(&berry, &format!("state {name}"), &[]));
        }
        let Some(program) = self.play.version().map(|v| v.program.clone()) else { return };
        let (field, away) = (Rect { size: Vec2::new(r.size.x - 22.0, ROW), ..line(1.0) }, Rect::new(r.end().x - 19.0, line(1.0).at.y, 19.0, ROW));
        match self.machine.chosen.clone() {
            Some(Chosen::State(name)) if kind.states.contains(&name) => {
                if self.ui.over(field) {
                    self.hint = "The name of this state".into();
                }
                if let Some(typed) = self.ui.field(&format!("state {name}"), field, &name, false)
                    && typed.done
                    && typed.text.trim() != name
                {
                    let (berry, old, new) = (berry.clone(), name.clone(), typed.text.trim().to_string());
                    self.machine.chosen = Some(Chosen::State(new.clone()));
                    self.change("", format!("{old} is called {new} now"), move |d| d.rename_state(&berry, &old, &new));
                }
                if self.ui.over(away) {
                    self.hint = "Takes this state away, and all ways to it. Ctrl+Z brings it back".into();
                }
                if self.ui.sign_button(away, Some(Sign::Trash), "", Style::Ghost) {
                    let (berry, name) = (berry.clone(), name.clone());
                    self.machine.chosen = None;
                    self.change("", format!("{name} is gone. Ctrl+Z brings it back"), move |d| d.remove_state(&berry, &name));
                }
                if self.ui.sign_button(line(2.0), Some(Sign::Code), "What happens in it", Style::Plain) {
                    self.later(move |e, _| e.show_state(&berry, &name));
                }
            }
            Some(Chosen::Way(at)) if kind.rules.iter().any(|w| w.at == at) => {
                let way = kind.rules.iter().find(|w| w.at == at).unwrap();
                let (from, to) = (way.from.map_or("any state", |i| &kind.states[i]), &kind.states[way.to]);
                self.ui.text(&format!("{from} → {to}"), r.at.x + 2.0, field.middle().y, SMALL, LEMON, Align::Left);
                let path = self.play.version().and_then(|v| v.paths.get(at.file).cloned());
                let Some(path) = path else { return };
                if self.ui.over(away) {
                    self.hint = "Takes this way out".into();
                }
                if self.ui.sign_button(away, Some(Sign::Trash), "", Style::Ghost) {
                    let path = path.clone();
                    self.machine.chosen = None;
                    self.change("", "This way is gone. Ctrl+Z brings it back".into(), move |d| d.way(&path, at.line - 1, None));
                }
                let start = format!("go to {to} ");
                let now = program.line(at).trim().strip_prefix(&start).unwrap_or("").to_string();
                let r = line(2.0);
                if self.ui.over(r) {
                    self.hint = "When it goes there, like: if key right, after 0.5, or: after 0.5 if ground".into();
                }
                if let Some(typed) = self.ui.field(&format!("way {} {}", at.file, at.line), r, &now, false)
                    && typed.done
                    && typed.text.trim() != now
                {
                    let mut when = typed.text.trim().to_string();
                    if !["if ", "after "].iter().any(|w| when.starts_with(w)) {
                        when = format!("if {when}");
                    }
                    let message = format!("{from} goes to {to} {when}");
                    self.change("", message, move |d| d.way(&path, at.line - 1, Some(start + &when)));
                }
            }
            _ => {
                self.ui.lines("Click a state or an arrow to change it. Pull from one state to another to make a way.", r.at.x + 2.0, line(1.0).at.y + 8.0, SMALL, r.size.x - 4.0, FAINT);
            }
        }
    }

    /// Opens the script where this state is written.
    fn show_state(&mut self, berry: &str, name: &str) {
        let part = self.outline.iter().find(|p| p.1.name.as_deref() == Some(berry));
        let Some((path, part)) = part.map(|p| (p.0.clone(), p.1.clone())) else { return };
        let Some(text) = self.book.texts.get(&path) else { return };
        let wanted = |l: &str| l.split_whitespace().take(2).eq(["state", name]);
        let inside = text.lines().skip(part.lines[0]).take(part.lines[1] + 1 - part.lines[0]).position(wanted);
        let line = part.lines[0] + inside.unwrap_or(0);
        self.open_script(path, line);
    }

    /// `now` is the state of a berry in a held game, and the line that brought it there.
    fn state_graph(&mut self, r: Rect, kind: &KindInfo, now: Option<(usize, Option<At>)>, edit: bool) {
        let Some(program) = self.play.version().map(|v| v.program.clone()) else { return };
        let count = kind.states.len();
        let at = places(r, count);
        let any = edit || kind.rules.iter().any(|w| w.from.is_none());
        let half: Vec<Vec2> = kind.states.iter().map(String::as_str).chain(["any state"]).map(|n| Vec2::new(self.ui.width(n, SMALL) * 0.5 + 11.0, HIGH * 0.5)).collect();
        let node = |i: usize| Rect { at: at[i] - half[i], size: half[i] * 2.0 };
        let mouse = self.ui.mouse;
        self.ui.only_in(r);
        let mut labels = Vec::new();
        for (n, way) in kind.rules.iter().enumerate() {
            let from = way.from.unwrap_or(count);
            if from == way.to {
                continue;
            }
            let straight = (at[way.to] - at[from]).normalize_or(Vec2::X);
            // Two ways between the same states are beside each other.
            let same = kind.rules[..n].iter().filter(|w| (w.from, w.to) == (way.from, way.to)).count() as f32;
            let aside = straight.perp() * (5.0 + same * 14.0);
            let (a, b) = (edge(at[from], half[from], straight) + aside, edge(at[way.to], half[way.to] + 3.0, -straight) + aside);
            let taken = now.is_some_and(|n| n.1 == Some(way.at));
            let on = taken || edit && self.machine.chosen == Some(Chosen::Way(way.at));
            let color = if on { LEMON } else { FAINT };
            let thick = if on { 2.0 } else { 1.2 };
            self.ui.line(a, b, thick, color);
            for side in [0.5, -0.5] {
                self.ui.line(b, b - Vec2::from_angle(side).rotate(straight) * 7.0, thick, color);
            }
            let line = program.line(way.at).trim().to_string();
            let words = line.split_once(&format!("go to {}", kind.states[way.to])).map_or(line.clone(), |w| w.1.trim().to_string());
            let short = self.ui.fit(words.strip_prefix("if ").unwrap_or(&words), TINY, WORDS);
            // Not in the middle, so words of crossing ways do not hide each other.
            let place = a.lerp(b, 0.42);
            let size = Vec2::new(self.ui.width(&short, TINY) + 8.0, 13.0);
            labels.push((Rect { at: place - size * 0.5, size }, short, words, way, on));
        }
        for (r, short, words, way, on) in labels {
            let over = self.ui.over(r);
            self.ui.round(r, if over && edit { LIT } else { DEEP }, 3.0);
            self.ui.text(&short, r.middle().x, r.middle().y, TINY, if on { LEMON } else if over { TEXT } else { DIM }, Align::Center);
            if over && edit {
                let from = way.from.map_or("any state", |i| &kind.states[i]);
                self.hint = format!("{from} goes to {} {words}", kind.states[way.to]);
                if self.ui.take_pressed(r) {
                    self.machine.chosen = Some(Chosen::Way(way.at));
                }
            }
        }
        if let Some(from) = self.machine.pull.filter(|_| edit) {
            self.ui.line(at[from.unwrap_or(count)], mouse, 1.6, LEMON);
        }
        for i in 0..count + any as usize {
            let (name, r) = (kind.states.get(i).map_or("any state", |s| s), node(i));
            let over = self.ui.over(r) && edit;
            let on = match now {
                Some((state, _)) => state == i,
                None => i < count && self.machine.chosen == Some(Chosen::State(name.into())),
            };
            self.ui.cover_texts(r);
            self.ui.round(r.shrink(-1.0), if on { LEMON } else { LIT }, if i == count { HIGH } else { ROUND + 1.0 });
            self.ui.round(r, if on { LEMON_DEEP } else if over { LIT } else { BUTTON }, if i == count { HIGH } else { ROUND });
            self.ui.strong(name, r.middle().x, r.middle().y, SMALL, if on { LEMON } else { TEXT }, Align::Center);
            if i == 0 {
                // The state in which it begins.
                self.ui.line(r.at + Vec2::new(-14.0, HIGH * 0.5), r.at + Vec2::new(-4.0, HIGH * 0.5), 1.6, LEMON);
            }
            if over && self.machine.pull.is_none() {
                self.hint = if i == count { "Ways from here work in every state" } else if i == 0 { "It begins in this state. Pull to another one to make a way" } else { "Pull to another state to make a way" }.into();
            }
            if edit && self.ui.take_pressed(r) {
                self.machine.pull = Some((i < count).then_some(i));
            }
        }
        self.ui.free();
        if edit && self.ui.released
            && let Some(from) = self.machine.pull.take()
            && let Some(to) = (0..count).find(|i| node(*i).has(mouse))
        {
            if from == Some(to) {
                self.machine.chosen = Some(Chosen::State(kind.states[to].clone()));
                return;
            }
            let head = from.map_or("any state".to_string(), |i| format!("state {}", kind.states[i]));
            let (berry, to) = (kind.name.clone(), kind.states[to].clone());
            let message = "A new way. Click its words to say when it goes there".to_string();
            self.change("", message, move |d| d.new_way(&berry, &head, &to));
        }
    }

    /// Over a held game: the states of the berry that was clicked, as they were at this moment.
    pub(super) fn held_states(&mut self, engine: &Engine) {
        let Some(berry) = self.held.why.berry.filter(|_| self.held.script) else { return };
        let Some(world) = self.play.world.as_ref() else { return };
        let Some(kind) = world.kinds().iter().position(|k| *k == berry.kind()).map(|i| world.program().kinds[i].clone()) else { return };
        let (Some(column), Some(row)) = (kind.columns.iter().position(|c| c.0 == "state"), engine.berries.row(berry)) else { return };
        if !kind.machine {
            return;
        }
        let state = engine.berries.table(berry.kind()).column(column)[row] as usize;
        let last = self.held.why.answer.as_ref().and_then(|a| a.0.last.get(column)?.first().map(|c| c.cause));
        let line = if let Some(Cause::Line(at)) = last { Some(at) } else { None };
        let game = self.game_place();
        let size = Vec2::new((game.size.x * 0.62).clamp(260.0, 520.0), 210.0);
        let room = Rect::new(0.0, held::HIGH, self.script_side().at.x, self.ui.size.y - held::HIGH);
        let r = Rect { at: Vec2::new(room.at.x + 10.0, room.end().y - size.y - 10.0), size };
        self.ui.framed(r, PANEL, LINE);
        self.ui.strong(&format!("{}: {}", kind.name, kind.states.get(state).map_or("", |s| s)), r.at.x + 10.0, r.at.y + 12.0, SMALL, TEXT, Align::Left);
        self.state_graph(Rect::new(r.at.x + 6.0, r.at.y + 20.0, r.size.x - 12.0, r.size.y - 26.0), &kind, Some((state, line)), false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(text: &str) -> Draft {
        Draft { place: PathBuf::from("game.berry"), texts: [(PathBuf::from("game.berry"), text.to_string())].into(), level: None }
    }

    fn text(d: &Draft) -> &str {
        let text = d.texts.values().next().unwrap();
        Program::new(&[text]).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
        text
    }

    #[test]
    fn states_are_made_and_changed_in_the_script() {
        let mut d = draft("berry A\n  size 5\n\nberry B\n  size 6\n");
        d.first_states("A").unwrap();
        assert!(text(&d).contains("  size 5\n\n  state idle\n    go to move if key left or key right\n\n  state move\n"));
        d.new_state("A", "state jump", &[]).unwrap();
        d.new_way("A", "state idle", "jump").unwrap();
        d.new_way("A", "any state", "idle").unwrap();
        d.new_way("A", "any state", "move").unwrap();
        d.new_way("A", "state jump", "idle").unwrap();
        assert!(text(&d).contains("key right\n    go to jump after 1\n\n  state move"));
        assert!(text(&d).contains("  any state\n    go to idle after 1\n    go to move after 1\n"));
        let line = text(&d).lines().position(|l| l.contains("go to jump")).unwrap();
        d.way(Path::new("game.berry"), line, Some("go to jump if pressed space".into())).unwrap();
        d.rename_state("A", "move", "walk").unwrap();
        assert!(text(&d).contains("go to walk if key left") && text(&d).contains("state walk") && !text(&d).contains("move"));
        assert_eq!(Program::new(&[text(&d)]).unwrap_or_else(|_| panic!()).kinds[0].rules.len(), 6);
        d.remove_state("A", "jump").unwrap();
        assert!(!text(&d).contains("jump") && text(&d).contains("berry B\n  size 6"));
        d.way(Path::new("game.berry"), 5, None).unwrap();
        text(&d);
        assert!(d.rename_state("A", "idle", "two words").is_err());
    }

    #[test]
    fn only_states_get_the_new_name() {
        let to = |line| renamed(line, "run", "walk");
        assert_eq!(to("  go to run if run > 1 # run"), "  go to walk if run > 1 # run");
        assert_eq!(to("if state == run and state != run"), "if state == walk and state != walk");
        assert_eq!(to("state = run"), "state = walk");
        assert_eq!(to("animate \"run\""), "animate \"run\"");
        assert_eq!(to("show \"state run\""), "show \"state run\"");
        assert_eq!(to("speed = run"), "speed = run");
    }
}
