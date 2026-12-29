//! The states of a berry as boxes, and the ways between them as arrows. In a held game it shows in
//! which state a berry is at this moment, and which way it took there. A state with others in it is a
//! box around them.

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
    /// This state goes into the one that is clicked next.
    moves: Option<String>,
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

/// How much room each state needs with everything in it, and where it stands in the one around it.
struct Boxes {
    size: Vec<Vec2>,
    from: Vec<Vec2>,
    all: Vec2,
}

/// Puts boxes into rows. `gap` is the room between them.
fn rows(items: &[usize], size: &[Vec2], from: &mut [Vec2], gap: Vec2, long: usize) -> Vec2 {
    let mut all = Vec2::ZERO;
    for row in items.chunks(long) {
        let high = row.iter().map(|i| size[*i].y).fold(0.0, f32::max);
        if all.y > 0.0 {
            all.y += gap.y;
        }
        let mut x = 0.0;
        for i in row {
            from[*i] = Vec2::new(x, all.y + (high - size[*i].y) * 0.5);
            x += size[*i].x + gap.x;
        }
        all = Vec2::new(all.x.max(x - gap.x), all.y + high);
    }
    all
}

/// Boxes in boxes. `names` is how big the words of each one are, and the last one is for "any state".
fn boxes(kind: &KindInfo, names: &[Vec2], gap: Vec2) -> Boxes {
    let (mut size, mut from) = (names.to_vec(), vec![Vec2::ZERO; names.len()]);
    // Everything inside of a state comes before it.
    for i in 0..kind.states.len() {
        let inside: Vec<usize> = (0..i).filter(|n| kind.outer[*n] == Some(i)).collect();
        if !inside.is_empty() {
            let room = rows(&inside, &size, &mut from, gap, if inside.len() < 5 { 2 } else { 3 });
            inside.iter().for_each(|n| from[*n] += Vec2::new(12.0, HIGH + 8.0));
            size[i] = Vec2::new(names[i].x.max(room.x + 24.0), HIGH + room.y + 20.0);
        }
    }
    let last = names.len() - 1;
    let outside: Vec<usize> = [last].into_iter().chain((0..last).filter(|i| kind.outer[*i].is_none())).collect();
    let all = rows(&outside, &size, &mut from, gap, 4);
    Boxes { size, from, all }
}

/// The outer states in a circle, or nothing if they would touch each other.
fn around(r: Rect, kind: &KindInfo, made: &Boxes) -> Option<Vec<Rect>> {
    let last = made.size.len() - 1;
    let outside: Vec<usize> = (0..last).filter(|i| kind.outer[*i].is_none()).collect();
    let mut all: Vec<Rect> = made.size.iter().map(|size| Rect { at: r.at + Vec2::new(4.0, 4.0), size: *size }).collect();
    let mut seen = vec![all[last]];
    for (n, i) in outside.iter().enumerate() {
        let size = made.size[*i];
        let half = ((r.size - size) * 0.5 - Vec2::new(18.0, 5.0)).min(Vec2::new(420.0, 220.0));
        if half.min_element() < 0.0 {
            return None;
        }
        let turn = n as f32 / outside.len() as f32 * std::f32::consts::TAU;
        let middle = r.middle() + if outside.len() < 2 { Vec2::ZERO } else { Vec2::new(-turn.cos(), -turn.sin()) * half };
        let place = Rect { at: (middle - size * 0.5).round(), size };
        if seen.iter().any(|s| s.cut(place.shrink(-12.0)).size.min_element() > 0.0) {
            return None;
        }
        seen.push(place);
        all[*i] = place;
    }
    // From the outside to the inside.
    for i in (0..last).rev() {
        if let Some(outer) = kind.outer[i] {
            all[i].at = all[outer].at + made.from[i];
        }
    }
    Some(all)
}

/// The place of every state and of "any state".
fn nested(r: Rect, kind: &KindInfo, names: &[Vec2]) -> Vec<Rect> {
    let room = r.size - Vec2::new(40.0, 12.0);
    // Around a circle, like states without others in them, if there is enough room for that.
    for gap in [1.0, 0.8, 0.6, 0.45] {
        if let Some(found) = around(r, kind, &boxes(kind, names, Vec2::new(150.0, 60.0) * gap)) {
            return found;
        }
    }
    let made = [1.0, 0.8, 0.6, 0.45, 0.3, 0.2, 0.1].map(|g| boxes(kind, names, Vec2::new(150.0, 60.0) * g));
    let made = made.iter().find(|b| b.all.cmple(room).all()).unwrap_or(&made[6]);
    let start = (r.at + (r.size - made.all) * 0.5).max(r.at + Vec2::new(18.0, 4.0)).round();
    let place = |mut i: usize| {
        let mut at = start + made.from[i];
        while let Some(Some(outer)) = kind.outer.get(i) {
            i = *outer;
            at += made.from[i];
        }
        at
    };
    (0..names.len()).map(|i| Rect { at: place(i), size: made.size[i] }).collect()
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
        // In front of the states inside, so one sees that it belongs to the outer one.
        let last = lines[at + 1..last].iter().position(|l| l.len() - l.trim_start().len() == space && l.trim_start().starts_with("state "))
            .map_or(last, |i| at + 1 + i);
        let last = last - lines[at + 1..last].iter().rev().take_while(|l| l.trim().is_empty()).count();
        let new = format!("{}{way}", " ".repeat(space));
        self.with(&path, |text| with_lines(text, last, 0, &[new]))
    }

    /// Where a state is written in this berry: the line, and how many belong to it.
    fn state_lines(&mut self, berry: &str, name: &str) -> Result<(PathBuf, usize, usize), String> {
        let (path, first, count) = self.berry_lines(berry)?;
        let lines: Vec<&str> = self.texts[&path].lines().collect();
        let head = |l: &str| l.split('#').next().unwrap_or("").split_whitespace().eq(["state", name]);
        let at = (first..first + count).find(|i| head(lines[*i])).ok_or(format!("{name} is not written in {berry}, maybe in one of its pieces"))?;
        Ok((path, at, block(&lines, at)))
    }

    /// Moves a state with everything in it into another one, or out of all.
    fn put_inside(&mut self, berry: &str, name: &str, into: Option<&str>) -> Result<(), String> {
        let (path, at, count) = self.state_lines(berry, name)?;
        let indent = |l: &str| l.len() - l.trim_start().len();
        let text = self.texts[&path].clone();
        let lines: Vec<String> = text.lines().skip(at).take(count).map(str::to_string).collect();
        self.with(&path, |text| {
            // Without two empty lines where it was.
            let empty = |i: usize| text.lines().nth(i).is_none_or(|l| l.trim().is_empty());
            let more = (at > 0 && empty(at - 1) && empty(at + count) && at + count < text.lines().count()) as usize;
            with_lines(text, at, count + more, &[])
        })?;
        let (to, deep) = match into {
            Some(into) => {
                let (_, at, count) = self.state_lines(berry, into)?;
                let lines: Vec<&str> = self.texts[&path].lines().collect();
                let inside = lines[at + 1..at + count].iter().find(|l| !l.trim().is_empty());
                (at + count, inside.map_or(indent(lines[at]) + 2, |l| indent(l)))
            }
            None => {
                let (_, first, count) = self.berry_lines(berry)?;
                let deep = self.texts[&path].lines().skip(first + 1).take(count - 1).find(|l| !l.trim().is_empty()).map_or(2, indent);
                (first + count, deep)
            }
        };
        let old = indent(&lines[0]);
        let moved = lines.iter().map(|l| if l.trim().is_empty() { String::new() } else { " ".repeat(indent(l) - old + deep) + l.trim_start() });
        let new: Vec<String> = [String::new()].into_iter().chain(moved).collect();
        self.with(&path, |text| with_lines(text, to, 0, &new))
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
        // The states inside go away with it.
        let mut gone = vec![name];
        for i in (first..first + count).filter(|i| lines[*i].split_whitespace().take(2).eq(["state", name])) {
            gone.extend(lines[i + 1..i + block(&lines, i)].iter().filter_map(|l| l.trim().strip_prefix("state ")?.split_whitespace().next()));
        }
        let mut kept = Vec::new();
        let mut i = first;
        while i < first + count {
            let words: Vec<&str> = lines[i].split_whitespace().collect();
            match words[..] {
                ["state", n, ..] if gone.contains(&n) => i += block(&lines, i),
                ["go", "to", n, ..] if gone.contains(&n) => i += 1,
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
                    let (berry, name) = (berry.clone(), name.clone());
                    self.later(move |e, _| e.show_state(&berry, &name));
                }
                // Which one it is inside of.
                let place = kind.states.iter().position(|s| *s == name);
                let outer = place.and_then(|i| *kind.outer.get(i)?).map(|o| kind.states[o].clone());
                let words = Rect { size: Vec2::new(46.0, ROW), ..line(3.0) };
                self.ui.text("Inside", words.at.x + 2.0, words.middle().y, SMALL, DIM, Align::Left);
                let free = if outer.is_some() { 22.0 } else { 0.0 };
                let r3 = Rect::new(words.end().x, words.at.y, r.size.x - words.size.x - free, ROW);
                let moves = self.machine.moves.is_some();
                if self.ui.over(r3) {
                    self.hint = "Click here and then on another state. Ways and lines of the outer one count for every state inside it".into();
                }
                let word = if moves { "Click a state" } else { outer.as_deref().unwrap_or("Nothing") };
                let word = self.ui.fit(word, SMALL, r3.size.x - 24.0);
                if self.ui.sign_button(r3, Some(Sign::Machine), &word, if moves { Style::On } else { Style::Plain }) {
                    self.machine.moves = (!moves).then(|| name.clone());
                }
                if outer.is_some() {
                    let out = Rect::new(r.end().x - 19.0, r3.at.y, 19.0, ROW);
                    if self.ui.over(out) {
                        self.hint = "Takes it out".into();
                    }
                    if self.ui.sign_button(out, Some(Sign::Cross), "", Style::Ghost) {
                        let (berry, name) = (berry.clone(), name.clone());
                        self.change("", format!("{name} is on its own now"), move |d| d.put_inside(&berry, &name, None));
                    }
                }
                if self.ui.over(line(4.0)) {
                    self.hint = format!("A new state inside of {name}, for what is a little different in it");
                }
                if self.ui.sign_button(line(4.0), Some(Sign::Plus), "State in it", Style::Plain) {
                    let new = (1..).map(|n| format!("state{n}")).find(|n| !kind.states.contains(n)).unwrap();
                    self.machine.chosen = Some(Chosen::State(new.clone()));
                    self.change("", format!("{new} is inside of {name}"), move |d| {
                        d.new_state(&berry, &format!("state {new}"), &[])?;
                        d.put_inside(&berry, &new, Some(&name))
                    });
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
        let any = edit || kind.rules.iter().any(|w| w.from.is_none());
        let names: Vec<Vec2> = kind.states.iter().map(String::as_str).chain(["any state"]).map(|n| Vec2::new(self.ui.width(n, SMALL) + 22.0, HIGH)).collect();
        let place: Vec<Rect> = if kind.outer.is_empty() {
            places(r, count).into_iter().zip(&names).map(|(at, size)| Rect { at: at - *size * 0.5, size: *size }).collect()
        } else {
            nested(r, kind, &names)
        };
        let node = |i: usize| place[i];
        let whole = |i: usize| i < count && kind.first_in(i) != i;
        // The words of a state with others in it.
        let title = |i: usize| Rect { at: node(i).at, size: Vec2::new(names[i].x, HIGH) };
        // A way to a state inside of it begins at the words.
        let end = |i: usize, other: usize| if whole(i) && other < count && kind.is_inside(other, i) { title(i) } else { node(i) };
        let mouse = self.ui.mouse;
        self.ui.only_in(r);
        let under = (0..count).find(|i| node(*i).has(mouse));
        let is_on = |chosen: &Option<Chosen>, i: usize| match now {
            Some((state, _)) => i < count && kind.is_inside(state, i),
            None => i < count && *chosen == Some(Chosen::State(kind.states[i].clone())),
        };
        for i in (0..count).rev().filter(|i| whole(*i)) {
            let on = is_on(&self.machine.chosen, i);
            self.ui.round(node(i).shrink(-1.0), if on { LEMON } else { LIT }, ROUND + 1.0);
            self.ui.round(node(i), PANEL, ROUND);
        }
        let mut labels = Vec::new();
        for (n, way) in kind.rules.iter().enumerate() {
            let from = way.from.unwrap_or(count);
            if from == way.to {
                continue;
            }
            let (start, goal) = (end(from, way.to), end(way.to, from));
            let straight = (goal.middle() - start.middle()).normalize_or(Vec2::X);
            // Two ways between the same states are beside each other.
            let same = kind.rules[..n].iter().filter(|w| (w.from, w.to) == (way.from, way.to)).count() as f32;
            let aside = straight.perp() * (5.0 + same * 14.0);
            let (a, b) = (edge(start.middle(), start.size * 0.5, straight) + aside, edge(goal.middle(), goal.size * 0.5 + 3.0, -straight) + aside);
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
            let from = from.unwrap_or(count);
            let from = if whole(from) { title(from) } else { node(from) };
            self.ui.line(from.middle(), mouse, 1.6, LEMON);
        }
        for i in 0..count + any as usize {
            let (name, r) = (kind.states.get(i).map_or("any state", |s| s), node(i));
            let over = self.ui.over(r) && edit && under.is_none_or(|u| u == i);
            let on = is_on(&self.machine.chosen, i);
            if whole(i) {
                self.ui.strong(name, r.at.x + 11.0, r.at.y + HIGH * 0.5, SMALL, if on { LEMON } else if over { TEXT } else { DIM }, Align::Left);
            } else {
                self.ui.cover_texts(r);
                self.ui.round(r.shrink(-1.0), if on { LEMON } else { LIT }, if i == count { HIGH } else { ROUND + 1.0 });
                self.ui.round(r, if on { LEMON_DEEP } else if over { LIT } else { BUTTON }, if i == count { HIGH } else { ROUND });
                self.ui.strong(name, r.middle().x, r.middle().y, SMALL, if on { LEMON } else { TEXT }, Align::Center);
            }
            if i == 0 {
                // The state in which it begins.
                self.ui.line(r.at + Vec2::new(-14.0, HIGH * 0.5), r.at + Vec2::new(-4.0, HIGH * 0.5), 1.6, LEMON);
            }
            if over && self.machine.pull.is_none() {
                self.hint = if i == count { "Ways from here work in every state" } else if i == 0 { "It begins in this state. Pull to another one to make a way" } else if whole(i) { "Ways from here work in every state inside it" } else { "Pull to another state to make a way" }.into();
            }
            if over && self.ui.take_pressed(r) {
                if let Some(moved) = self.machine.moves.take() {
                    if i < count && !kind.states.iter().position(|s| *s == moved).is_none_or(|m| kind.is_inside(i, m)) {
                        let (berry, into) = (kind.name.clone(), name.to_string());
                        self.change("", format!("{moved} is inside of {into}"), move |d| d.put_inside(&berry, &moved, Some(&into)));
                    }
                    continue;
                }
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
    fn states_go_into_others_and_out_again() {
        let mut d = draft("berry A\n  size 5\n\n  state idle\n    go to run if key right\n\n  state run\n    x = 1\n    go to idle after 1\n\n  state fall\n    go to idle after 1\nberry B\n  size 6\n");
        d.new_state("A", "state move", &[]).unwrap();
        d.put_inside("A", "idle", Some("move")).unwrap();
        d.put_inside("A", "run", Some("move")).unwrap();
        assert!(text(&d).ends_with("  state move\n\n    state idle\n      go to run if key right\n\n    state run\n      x = 1\n      go to idle after 1\nberry B\n  size 6\n"), "{}", text(&d));
        d.new_way("A", "state move", "fall").unwrap();
        assert!(text(&d).contains("  state move\n    go to fall after 1\n"), "{}", text(&d));
        let kind = |d: &Draft| Program::new(&[text(d)]).unwrap_or_else(|_| panic!()).kinds[0].clone();
        let inside = kind(&d);
        assert_eq!((inside.states.join(" "), inside.outer.clone()), ("fall idle run move".into(), vec![None, Some(3), Some(3), None]));
        // Nothing lies on something else.
        let r = Rect::new(0.0, 0.0, 700.0, 260.0);
        let place = nested(r, &inside, &[Vec2::new(60.0, HIGH); 5]);
        for (a, b) in [(0, 1), (0, 3), (1, 2), (0, 4), (3, 4)] {
            assert_eq!(place[a].cut(place[b]).size.min_element(), 0.0, "{a} {b} {place:?}");
        }
        assert!(place.iter().all(|p| p.cut(r) == *p) && place[1].cut(place[3]) == place[1], "{place:?}");
        d.put_inside("A", "run", None).unwrap();
        assert_eq!(kind(&d).outer, [None, Some(2), None, None]);
        assert!(d.put_inside("A", "move", Some("idle")).is_err(), "not into itself");
        let mut d = draft("berry A\n  state a\n    go to c after 1\n  state b\n    state c\n      state e\n    state d\n  state f\n    go to e after 2\n");
        d.remove_state("A", "b").unwrap();
        assert_eq!(text(&d), "berry A\n  state a\n  state f\n");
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
