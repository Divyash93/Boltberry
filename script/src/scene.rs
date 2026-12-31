//! Finds the berries that a game places in its `start`, and changes them in the script's text.
//!
//! The editor uses this. The script stays the only place where a game is kept: everything else
//! in it, like comments and empty lines, stays exactly as the person wrote it.

use crate::Error;
use crate::check::constant;
use crate::grid::Grid;
use crate::patch::{Patch, comment_of, space_of, tidy};
use crate::read::{Reader, Row, Token, rows};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

/// One `make` in the game's `start` that always happens, at a place written in plain numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub kind: String,
    /// The one that it sticks to, because its `make` is inside of that one. It always comes before this one,
    /// and all values of this one are seen from there.
    pub parent: Option<usize>,
    /// All values it gets that are plain numbers. Without x or y, the berry's own are used.
    pub values: Vec<(String, f32)>,
    /// All values it gets that are plain words.
    pub words: Vec<(String, String)>,
    /// First and last line. Lines count from 0 here.
    lines: [usize; 2],
    /// The lines that set a value.
    set: Vec<(String, usize)>,
    /// The first line inside of it, and the first one of a child.
    inner: Option<usize>,
    child: Option<usize>,
    /// The line of its `start`.
    start: usize,
}

/// One `map "cave.tmx" 32 at 0, 0`.
#[derive(Clone, Debug, PartialEq)]
pub struct Landed {
    pub file: String,
    /// How big one square is, if it is not as in the file.
    pub size: Option<f32>,
    /// The top left corner.
    pub at: [f32; 2],
    line: usize,
    start: usize,
}

impl Landed {
    fn text(&self) -> String {
        let size = self.size.map_or(String::new(), |s| format!(" {}", tidy(s)));
        format!("map \"{}\"{size} at {}, {}", self.file, tidy(self.at[0]), tidy(self.at[1]))
    }
}

/// What a game has at the start.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub placed: Vec<Placed>,
    /// Maps that are drawn with letters, at a place in plain numbers.
    pub maps: Vec<Grid>,
    /// Maps from Tiled at a place in plain numbers.
    pub lands: Vec<Landed>,
    /// How many more `make` and `map` there are whose place is worked out by code.
    pub by_code: usize,
    /// The file of the music that plays at the start.
    pub music: Option<String>,
    music_line: usize,
    /// The line of each `start`, and how many things are directly inside.
    starts: Vec<(usize, usize)>,
    /// New lines go before this line.
    end: usize,
    /// What must be written before the first berry, and the space in front of each berry.
    lead: String,
    space: String,
}

fn starts_with(row: &Row, word: &str) -> bool {
    matches!(row.tokens.first(), Some(Token::Name(n)) if n == word)
}

/// How many of these rows are further to the right than `indent`.
fn inside(rows: &[Row], indent: usize) -> usize {
    rows.iter().take_while(|r| r.indent > indent).count()
}

impl Scene {
    /// What the game's `start` places. None if this text has no `game` part.
    pub fn read(text: &str) -> Result<Option<Self>, Error> {
        Self::read_level(text, None)
    }

    /// What a level places, or without a name the game's `start`. None if it is not in this text.
    pub fn read_level(text: &str, level: Option<&str>) -> Result<Option<Self>, Error> {
        let rows = rows(0, text)?;
        let lines: Vec<&str> = text.lines().collect();
        let space = |row: &Row| space_of(lines[row.at.line - 1]);
        let top = rows.first().map_or(0, |r| r.indent);
        let wanted = |r: &Row| match (level, &r.tokens[..]) {
            (None, _) => starts_with(r, "game"),
            (Some(level), [Token::Name(word), Token::Name(name)]) => word == "level" && name == level,
            (Some(level), [Token::Name(word), Token::Number(n)]) => word == "level" && n.to_string() == level,
            _ => false,
        };
        let Some(game) = rows.iter().position(|r| r.indent == top && wanted(r)) else {
            return Ok(None);
        };
        let body = &rows[game + 1..];
        let body = &body[..inside(body, top)];
        let deep = body.first().map_or_else(|| space(&rows[game]) + "  ", space);
        let mut scene = Self {
            end: body.last().unwrap_or(&rows[game]).at.line,
            lead: format!("{deep}start"),
            space: format!("{deep}  "),
            ..Default::default()
        };
        if level.is_some() {
            // Everything in a level is what happens at its start.
            (scene.lead, scene.space) = (String::new(), deep);
            if let Some(first) = body.first() {
                scene.look(body, first.indent, usize::MAX);
            }
            return Ok(Some(scene));
        }
        for (i, start) in body.iter().enumerate() {
            if start.indent != body[0].indent || start.tokens != [Token::Name("start".into())] {
                continue;
            }
            let all = &body[i + 1..];
            let all = &all[..inside(all, start.indent)];
            let (Some(first), Some(last)) = (all.first(), all.last()) else { continue };
            if !scene.lead.is_empty() {
                (scene.end, scene.lead, scene.space) = (last.at.line, String::new(), space(first));
            }
            let start_line = start.at.line - 1;
            scene.starts.push((start_line, all.iter().filter(|r| r.indent == first.indent).count()));
            scene.look(all, first.indent, start_line);
        }
        Ok(Some(scene))
    }

    /// Finds everything that is placed by the lines of one start.
    fn look(&mut self, all: &[Row], indent: usize, start_line: usize) {
        let scene = self;
        let songs = all.iter().filter(|r| r.indent == indent).filter_map(|r| match &r.tokens[..] {
            [Token::Name(a), Token::Name(b), Token::Text(file), ..] if a == "play" && b == "music" => {
                Some((file.clone(), r.at.line - 1))
            }
            _ => None,
        });
        if let Some((file, line)) = songs.last() {
            (scene.music, scene.music_line) = (Some(file), line);
        }
        // The lines that this one is inside of: how far to the right they are, and what they place.
        let mut above: Vec<(usize, Option<usize>)> = Vec::new();
        for (j, row) in all.iter().enumerate() {
            while above.last().is_some_and(|a| a.0 >= row.indent) {
                above.pop();
            }
            let parent = above.last().filter(|_| row.indent > indent).and_then(|a| a.1);
            above.push((row.indent, None));
            if !starts_with(row, "make") {
                continue;
            }
            let deeper = &all[j + 1..];
            let deeper = &deeper[..inside(deeper, row.indent)];
            let found = if row.indent == indent || parent.is_some() { placed(row, deeper) } else { None };
            match found {
                Some(mut found) => {
                    (found.start, found.parent) = (start_line, parent);
                    above.last_mut().unwrap().1 = Some(scene.placed.len());
                    scene.placed.push(found);
                }
                None => scene.by_code += 1,
            }
        }
        for (j, row) in all.iter().enumerate().filter(|(_, r)| matches!(r.tokens[..], [Token::Name(ref n), Token::Number(_), ..] if n == "map")) {
            let deeper = &all[j + 1..];
            let deeper = &deeper[..inside(deeper, row.indent)];
            match if row.indent == indent { grid(row, deeper) } else { None } {
                Some(found) => scene.maps.push(Grid { start: start_line, ..found }),
                None => scene.by_code += 1,
            }
        }
        scene.look_at_lands(all, indent, start_line);
    }

    fn look_at_lands(&mut self, all: &[Row], indent: usize, start: usize) {
        for row in all {
            let [Token::Name(word), Token::Text(file), rest @ ..] = &row.tokens[..] else { continue };
            if word != "map" {
                continue;
            }
            let (size, rest) = match rest {
                [Token::Number(n), rest @ ..] => (Some(*n), rest),
                _ => (None, rest),
            };
            let place = crate::read::land_place(&mut Reader { at: row.at, tokens: rest });
            let place = place.and_then(|p| Ok([constant(row.at, &p[0])?, constant(row.at, &p[1])?]));
            match place {
                Ok(at) if row.indent == indent => self.lands.push(Landed { file: file.clone(), size, at, line: row.at.line - 1, start }),
                _ => self.by_code += 1,
            }
        }
    }

    fn insert(&self, text: &str, lines: Vec<String>) -> String {
        let mut p = Patch::default();
        p.before.insert(self.end, self.lead.lines().map(Into::into).chain(lines).collect());
        p.apply(text)
    }

    /// The text with one more map.
    pub fn add_map(&self, text: &str, new: &Grid) -> String {
        if new.is_empty() { text.into() } else { self.insert(text, new.text(&self.space)) }
    }

    /// The text with a map as it is now. Without any tile left, the map goes away.
    pub fn write_map(&self, text: &str, i: usize, new: &Grid) -> String {
        let old = &self.maps[i];
        let mut p = Patch::default();
        if new.is_empty() {
            p.gone.extend(old.all_lines());
            self.drop_empty(&mut p, |start| (start == old.start) as usize);
        } else {
            new.write(old, text, &mut p);
        }
        p.apply(text)
    }

    /// Takes the line of a `start` out too when nothing would be left inside it.
    fn drop_empty(&self, p: &mut Patch, gone: impl Fn(usize) -> usize) {
        p.gone.extend(self.starts.iter().filter(|(line, count)| gone(*line) == *count).map(|(line, _)| *line));
    }

    /// The text with one more map from Tiled.
    pub fn add_land(&self, text: &str, file: &str, at: [f32; 2]) -> String {
        let new = Landed { file: file.into(), size: None, at, line: 0, start: 0 };
        self.insert(text, vec![format!("{}{}", self.space, new.text())])
    }

    /// The text with a map from Tiled at another place or with other squares. None takes it away.
    pub fn change_land(&self, text: &str, i: usize, to: Option<(Option<f32>, [f32; 2])>) -> String {
        let old = &self.lands[i];
        let mut p = Patch::default();
        match to {
            Some((size, at)) => {
                let line = text.lines().nth(old.line).unwrap_or("");
                let new = Landed { size, at, ..old.clone() };
                p.new.insert(old.line, space_of(line) + &new.text() + &comment_of(line));
            }
            None => {
                p.gone.extend([old.line]);
                self.drop_empty(&mut p, |start| (start == old.start) as usize);
            }
        }
        p.apply(text)
    }

    /// The text with one more berry.
    pub fn add(&self, text: &str, kind: &str, x: f32, y: f32) -> String {
        self.insert(text, vec![format!("{}make {kind} at {}, {}", self.space, tidy(x), tidy(y))])
    }

    fn make_line(&self, line: &str, i: usize, x: f32, y: f32) -> String {
        format!("{}make {} at {}, {}{}", space_of(line), self.placed[i].kind, tidy(x), tidy(y), comment_of(line))
    }

    /// The text with these berries at other places.
    pub fn shift(&self, text: &str, all: &[(usize, f32, f32)]) -> String {
        let lines: Vec<&str> = text.lines().collect();
        let mut p = Patch::default();
        for &(i, x, y) in all {
            let line = self.placed[i].lines[0];
            p.new.insert(line, self.make_line(lines[line], i, x, y));
            p.gone.extend(self.placed[i].set.iter().filter(|s| s.0 == "x" || s.0 == "y").map(|s| s.1));
        }
        p.apply(text)
    }

    /// The same as `shift`, and then this is what stands in the new text, without reading all of it again.
    /// None, and nothing is changed, if lines would come or go.
    pub fn shift_here(&mut self, text: &str, all: &[(usize, f32, f32)]) -> Option<String> {
        let mut all = all.to_vec();
        all.sort_unstable_by_key(|a| self.placed[a.0].lines[0]);
        let own_line = |a: &(usize, f32, f32)| self.placed[a.0].set.iter().any(|s| s.0 == "x" || s.0 == "y");
        if all.windows(2).any(|a| a[0].0 == a[1].0) || all.iter().any(|a| own_line(a) || !a.1.is_finite() || !a.2.is_finite()) {
            return None;
        }
        let mut new = String::with_capacity(text.len() + 16 * all.len() + 64);
        let mut left = all.iter().peekable();
        for (n, line) in text.split_inclusive('\n').enumerate() {
            let Some(&(i, x, y)) = left.next_if(|a| self.placed[a.0].lines[0] == n) else {
                new.push_str(line);
                continue;
            };
            let (code, end) = line.split_at(line.trim_end_matches(['\r', '\n']).len());
            let placed = &mut self.placed[i];
            new.push_str(&code[..code.len() - code.trim_start().len()]);
            new.extend(["make ", &placed.kind, " at "]);
            let mut number = |n: f32| {
                let from = new.len();
                // Writing to a text always works.
                let _ = write!(new, "{}", tidy(n));
                let read = new[from..].parse().unwrap_or(n);
                new.push_str(", ");
                read
            };
            let at = [number(x), number(y)];
            new.truncate(new.len() - 2);
            new.push_str(&comment_of(code));
            new.push_str(end);
            if placed.values.first().is_none_or(|v| v.0 != "x") {
                placed.values.splice(0..0, ["x", "y"].map(|n| (n.to_string(), 0.0)));
            }
            (placed.values[0].1, placed.values[1].1) = (at[0], at[1]);
        }
        Some(new)
    }

    /// Without those whose parent, or the parent of that one, is also among them.
    pub fn tops(&self, all: &[usize]) -> Vec<usize> {
        let marks = self.with_children(all);
        all.iter().copied().filter(|i| self.placed[*i].parent.is_none_or(|p| !marks[p])).collect()
    }

    /// For each berry: is it one of these, or a child of one, or a child of that?
    pub fn with_children(&self, all: &[usize]) -> Vec<bool> {
        let mut marks = vec![false; self.placed.len()];
        all.iter().for_each(|i| marks[*i] = true);
        // Parents always come first.
        for (i, p) in self.placed.iter().enumerate() {
            marks[i] |= p.parent.is_some_and(|p| marks[p]);
        }
        marks
    }

    /// All lines of one berry and its children, at another place.
    fn block(&self, lines: &[&str], (i, x, y): (usize, f32, f32)) -> Vec<String> {
        let Placed { lines: [first, last], set, .. } = &self.placed[i];
        let place = |n: usize| set.iter().any(|s| s.1 == n && (s.0 == "x" || s.0 == "y"));
        let mut new = vec![self.make_line(lines[*first], i, x, y)];
        new.extend((first + 1..=*last).filter(|n| !place(*n)).map(|n| lines[n].to_string()));
        new
    }

    /// The lines of these berries and their children, to be put somewhere else with [`Self::put`].
    pub fn take(&self, text: &str, all: &[(usize, f32, f32)]) -> String {
        let lines: Vec<&str> = text.lines().collect();
        let tops = self.tops(&all.iter().map(|a| a.0).collect::<Vec<_>>());
        let tops: HashSet<usize> = tops.into_iter().collect();
        let mut new = String::new();
        for one in all.iter().filter(|a| tops.contains(&a.0)) {
            let block = self.block(&lines, *one);
            let space = space_of(&block[0]);
            for line in &block {
                new += line.strip_prefix(space.as_str()).unwrap_or(line.trim_start());
                new.push('\n');
            }
        }
        new
    }

    /// The text with berries from [`Self::take`], their middle at this place, and the numbers of the new ones.
    pub fn put(&self, text: &str, block: &str, at: [f32; 2]) -> (String, Vec<usize>) {
        let place = |line: &str| {
            let (kind, rest) = line.strip_prefix("make ")?.split_once(" at ")?;
            let (x, y) = rest.split('#').next()?.split_once(',')?;
            Some((kind.to_string(), x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?))
        };
        let places: Vec<_> = block.lines().filter_map(place).collect();
        let edge = |of: fn(&(String, f32, f32)) -> f32| {
            let all = places.iter().map(of);
            (all.clone().fold(f32::MAX, f32::min) + all.fold(f32::MIN, f32::max)) * 0.5
        };
        let by = [at[0] - edge(|p| p.1), at[1] - edge(|p| p.2)];
        let before = self.placed.len();
        let (mut lines, mut numbers, mut count) = (Vec::new(), Vec::new(), 0);
        for line in block.lines() {
            let line = match place(line) {
                Some((kind, x, y)) => {
                    numbers.push(before + count);
                    format!("make {kind} at {}, {}{}", tidy((x + by[0]).round()), tidy((y + by[1]).round()), comment_of(line))
                }
                None => line.to_string(),
            };
            count += line.trim_start().starts_with("make ") as usize;
            lines.push(if line.trim().is_empty() { line } else { format!("{}{line}", self.space) });
        }
        if numbers.is_empty() { (text.into(), numbers) } else { (self.insert(text, lines), numbers) }
    }

    /// The text with a second berry like each of these, at other places. They come right after
    /// the last one of these with the same parent. Their children are copied too. The answer has also the
    /// numbers of the new ones.
    pub fn copy(&self, text: &str, all: &[(usize, f32, f32)]) -> (String, Vec<usize>) {
        let lines: Vec<&str> = text.lines().collect();
        let tops = self.tops(&all.iter().map(|a| a.0).collect::<Vec<_>>());
        let tops: HashSet<usize> = tops.into_iter().collect();
        let all: Vec<_> = all.iter().filter(|a| tops.contains(&a.0)).collect();
        // The last line of these with the same parent.
        let mut lasts: HashMap<Option<usize>, usize> = HashMap::new();
        for p in all.iter().map(|a| &self.placed[a.0]) {
            let last = lasts.entry(p.parent).or_default();
            *last = p.lines[1].max(*last);
        }
        let mut p = Patch::default();
        // The line that they go to, and how many each of them brings.
        let mut new: Vec<(usize, usize)> = Vec::new();
        for &&one in &all {
            let last = lasts[&self.placed[one.0].parent];
            p.before.entry(last + 1).or_default().extend(self.block(&lines, one));
            new.push((last, self.family(one.0)));
        }
        new.sort_by_key(|n| n.0);
        let mut numbers = Vec::new();
        let mut added = 0;
        for (last, count) in new {
            numbers.push(self.count_to(last) + added);
            added += count;
        }
        (p.apply(text), numbers)
    }

    /// How many this one is, together with its children and theirs.
    fn family(&self, i: usize) -> usize {
        let [first, last] = self.placed[i].lines;
        self.count_to(last) - self.placed.partition_point(|p| p.lines[0] < first)
    }

    /// How many begin up to this line. They stand here in the order of their lines.
    fn count_to(&self, line: usize) -> usize {
        self.placed.partition_point(|p| p.lines[0] <= line)
    }

    /// Is this one the same, or a child of the other one, or a child of that?
    pub fn belongs_to(&self, i: usize, other: usize) -> bool {
        let [first, last] = self.placed[other].lines;
        (first..=last).contains(&self.placed[i].lines[0])
    }

    /// The text with this berry inside of another one, its new parent, or without one on its own. The place
    /// is what the parent sees. The answer has also the new number of every berry. None if that would be a circle.
    pub fn hang(&self, text: &str, one: (usize, f32, f32), parent: Option<usize>) -> Option<(String, Vec<usize>)> {
        let i = one.0;
        if parent.is_some_and(|p| self.belongs_to(p, i)) {
            return None;
        }
        let lines: Vec<&str> = text.lines().collect();
        let (last, space) = match parent {
            Some(p) => {
                let p = &self.placed[p];
                let space = p.inner.map_or_else(|| space_of(lines[p.lines[0]]) + "  ", |line| space_of(lines[line]));
                (p.lines[1], space)
            }
            None => {
                // Right after the one that it was a part of.
                let mut top = i;
                while let Some(p) = self.placed[top].parent {
                    top = p;
                }
                (self.placed[top].lines[1], space_of(lines[self.placed[top].lines[0]]))
            }
        };
        let [first, end] = self.placed[i].lines;
        let old = space_of(lines[first]);
        let block = self.block(&lines, one).into_iter().map(|line| match line.strip_prefix(&old) {
            Some(rest) => format!("{space}{rest}"),
            None => line,
        });
        let mut p = Patch::default();
        p.before.insert(last + 1, block.collect());
        p.gone.extend(first..=end);
        let place = self.placed.iter().enumerate().filter(|(n, p)| p.lines[0] <= last && !self.belongs_to(*n, i)).count();
        let mut others = 0;
        let number = |n: usize| {
            if self.belongs_to(n, i) {
                return place + n - i;
            }
            others += 1;
            others - 1 + if others > place { self.family(i) } else { 0 }
        };
        Some((p.apply(text), (0..self.placed.len()).map(number).collect()))
    }

    /// The text without these berries.
    pub fn remove(&self, text: &str, all: &[usize]) -> String {
        let mut p = Patch::default();
        for i in all {
            let [first, last] = self.placed[*i].lines;
            p.gone.extend(first..=last);
        }
        let alone = |i: &&usize| self.placed[**i].parent.is_none();
        let mut gone: HashMap<usize, usize> = HashMap::new();
        all.iter().filter(alone).for_each(|i| *gone.entry(self.placed[*i].start).or_default() += 1);
        self.drop_empty(&mut p, |start| gone.get(&start).copied().unwrap_or(0));
        p.apply(text)
    }

    /// The text with another value for one berry. None takes the line out, so it is like all others.
    pub fn set(&self, text: &str, i: usize, name: &str, value: Option<f32>) -> String {
        self.set_to(text, i, name, value.map(|v| tidy(v).to_string()))
    }

    /// The same for words.
    pub fn set_words(&self, text: &str, i: usize, name: &str, words: &str) -> String {
        self.set_to(text, i, name, Some(format!("\"{words}\"")))
    }

    fn set_to(&self, text: &str, i: usize, name: &str, value: Option<String>) -> String {
        let placed = &self.placed[i];
        let lines: Vec<&str> = text.lines().collect();
        let mut p = Patch::default();
        let known = placed.set.iter().find(|s| s.0 == name).map(|s| s.1);
        match (known, value) {
            (Some(line), Some(value)) => {
                let old = lines[line];
                p.new.insert(line, format!("{}{name} = {value}{}", space_of(old), comment_of(old)));
            }
            (Some(line), None) => {
                p.gone.insert(line);
            }
            (None, Some(value)) => {
                let space = match placed.inner {
                    Some(line) => space_of(lines[line]),
                    None => space_of(lines[placed.lines[0]]) + "  ",
                };
                p.before.insert(placed.child.unwrap_or(placed.lines[1] + 1), vec![format!("{space}{name} = {value}")]);
            }
            (None, None) => {}
        }
        p.apply(text)
    }

    /// The text with other music at the start of the game, or with none.
    pub fn set_music(&self, text: &str, file: Option<&str>) -> String {
        let new = file.map(|f| format!("play music \"{f}\""));
        let mut p = Patch::default();
        match (&self.music, new) {
            (None, Some(new)) => return self.insert(text, vec![self.space.clone() + &new]),
            (Some(old), Some(_)) => {
                let line = text.lines().nth(self.music_line).unwrap_or("");
                p.new.insert(self.music_line, line.replace(&format!("\"{old}\""), &format!("\"{}\"", file.unwrap())));
            }
            (Some(_), None) => {
                p.gone.insert(self.music_line);
                let start = self.starts.iter().map(|s| s.0).filter(|s| *s < self.music_line).max();
                self.drop_empty(&mut p, |line| (Some(line) == start) as usize);
            }
            (None, None) => {}
        }
        p.apply(text)
    }
}

/// Reads one `make` with the lines inside it. None if its place is not in plain numbers.
fn placed(row: &Row, deeper: &[Row]) -> Option<Placed> {
    let mut r = Reader { at: row.at, tokens: &row.tokens[1..] };
    let kind = r.any_name("").ok()?;
    let mut values = Vec::new();
    let mut words = Vec::new();
    let mut set = Vec::new();
    if r.word("at") {
        for name in ["x", "y"] {
            values.push((name.to_string(), constant(row.at, &r.expr().ok()?).ok()?));
            r.sign(",");
        }
    }
    let mut child = None;
    for row in deeper {
        if row.indent > deeper[0].indent {
            // It belongs to a child.
            continue;
        }
        if starts_with(row, "make") && matches!(row.tokens.get(1), Some(Token::Name(_))) {
            child = child.or(Some(row.at.line - 1));
            continue;
        }
        let mut r = Reader { at: row.at, tokens: &row.tokens };
        let name = r.any_name("").ok()?;
        r.sign("=");
        if let [Token::Text(text)] = r.tokens {
            words.push((name.clone(), text.clone()));
        }
        let value = constant(row.at, &r.expr().ok()?);
        set.push((name.clone(), row.at.line - 1));
        if name == "x" || name == "y" {
            values.push((name, value.ok()?));
        } else if let Ok(value) = value {
            values.push((name, value));
        }
    }
    let last = deeper.last().unwrap_or(row).at.line - 1;
    let inner = deeper.first().map(|r| r.at.line - 1);
    Some(Placed { kind, parent: None, values, words, lines: [row.at.line - 1, last], set, inner, child, start: 0 })
}

/// Reads one `map` with its rows. None if its place is not in plain numbers.
fn grid(row: &Row, deeper: &[Row]) -> Option<Grid> {
    let [_, Token::Number(size), rest @ ..] = &row.tokens[..] else { return None };
    let mut r = Reader { at: row.at, tokens: rest };
    let mut found = Grid { size: *size, line: row.at.line - 1, ..Default::default() };
    if r.word("at") {
        for i in 0..2 {
            found.at[i] = constant(row.at, &r.expr().ok()?).ok()?;
            r.sign(",");
        }
    }
    for row in deeper {
        let [Token::Text(letters)] = &row.tokens[..] else { return None };
        found.rows.push(letters.chars().collect());
        found.lines.push(Some(row.at.line - 1));
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Program;

    #[test]
    fn maps_from_tiled_are_moved_and_taken_away() {
        let text = "game\n  start\n    map \"a.tmx\" at 1, 2 # first\nlevel A\n  make B\nberry B\n";
        let scene = |text: &str, level| Scene::read_level(text, level).unwrap().unwrap();
        let game = scene(text, None);
        assert_eq!((game.lands[0].file.as_str(), game.lands[0].size, game.lands[0].at), ("a.tmx", None, [1.0, 2.0]));
        let moved = game.change_land(text, 0, Some((Some(48.0), [-5.0, 0.5])));
        assert!(moved.contains("    map \"a.tmx\" 48 at -5, 0.5  # first\n"), "{moved}");
        assert!(!game.change_land(text, 0, None).contains("start"));
        let new = scene(text, Some("A")).add_land(text, "b.tmx", [0.0, 0.0]);
        assert!(new.contains("  make B\n  map \"b.tmx\" at 0, 0\nberry B"), "{new}");
    }

    const GAME: &str = "# My game
game
  title \"Hi\"  # name

  start
    make Hero   # the player
    make Coin
      x = 10
      # how much it is worth
      worth = 5
      y = -20 + 5
    repeat 3
      make Coin
    make Coin
      x = random(0, 5)

    make Coin at 1, 2

  every frame
    let a = 1

berry Hero
  y = 7
berry Coin
  worth = 1
";

    fn scene(text: &str) -> Scene {
        // Whatever was changed, it must still be a working game.
        if let Err(e) = Program::new(&[text]) {
            panic!("{}: {}\n{text}", e.at.line, e.message);
        }
        Scene::read(text).unwrap().unwrap()
    }

    fn values(scene: &Scene, i: usize) -> Vec<(&str, f32)> {
        scene.placed[i].values.iter().map(|(n, v)| (n.as_str(), *v)).collect()
    }

    #[test]
    fn finds_berries_placed_in_plain_numbers() {
        let s = scene(GAME);
        let kinds: Vec<_> = s.placed.iter().map(|p| p.kind.as_str()).collect();
        assert_eq!(kinds, ["Hero", "Coin", "Coin"]);
        assert_eq!(values(&s, 0), []);
        assert_eq!(values(&s, 1), [("x", 10.0), ("worth", 5.0), ("y", -15.0)]);
        assert_eq!(values(&s, 2), [("x", 1.0), ("y", 2.0)]);
        assert_eq!(s.by_code, 2);
        assert_eq!(Scene::read("berry A\n").unwrap(), None);
    }

    #[test]
    fn those_inside_of_others_are_found() {
        let text = "game\n  start\n    make A at 0, 0\n      make B at 1, 0\n        make B at 2, 0\n      worth = 2\n      make B at 3, 0\n    if 1 > 0\n      make A at 4, 0\n    make A at 5, 0\n      make B at 6, 0\nberry A\n  worth = 1\nberry B\n";
        let s = scene(text);
        let parents: Vec<_> = s.placed.iter().map(|p| p.parent).collect();
        assert_eq!(parents, [None, Some(0), Some(1), Some(0), None, Some(4)]);
        assert_eq!(s.by_code, 1);
        assert_eq!(s.tops(&[2, 5, 1, 4]), [1, 4]);
        assert_eq!(s.with_children(&[1, 4]), [false, true, true, false, true, true]);
        assert_eq!((0..6).map(|i| s.family(i)).collect::<Vec<_>>(), [4, 2, 1, 1, 2, 1]);
        let (copied, new) = s.copy(text, &[(1, 7.0, 0.0), (3, 8.0, 0.0), (4, 9.0, 0.0)]);
        let c = scene(&copied);
        assert_eq!((new, c.placed.len()), (vec![4, 6, 9], 11));
        assert_eq!([4, 6, 9].map(|i| c.placed[i].values[0].1), [7.0, 8.0, 9.0]);
    }

    #[test]
    fn moving_without_reading_again_is_the_same() {
        let text = "# hi\ngame\n  start\n    make A at 0, 0  # first \"#\n      make B at 1, 0\n      worth = 2\n\n    make A\n      worth = 3\n\tmake B at 2 * 3, -1\n    make B\n      y = 7\n    make A at 5, 0\nberry A\n  worth = 1\nberry B\n";
        for text in [text.replace('\t', "    "), text.replace('\t', "    ").replace('\n', "\r\n")] {
            for all in [vec![(0, 1.234, -0.001)], vec![(5, -3.456, 1e7), (1, 0.1, 0.3), (2, 16777.217, -2.0), (3, 0.0, 9.99)], vec![]] {
                let mut now = scene(&text);
                let new = now.shift_here(&text, &all).unwrap();
                assert_eq!(new, scene(&text).shift(&text, &all));
                assert_eq!(now, scene(&new));
            }
            // A line of its own would go away, and these are not places.
            for all in [vec![(4, 1.0, 1.0)], vec![(0, f32::NAN, 0.0)], vec![(0, 1.0, 1.0), (0, 2.0, 2.0)]] {
                let mut now = scene(&text);
                assert!(now.shift_here(&text, &all).is_none() && now == scene(&text));
            }
        }
    }

    #[test]
    fn moving_changes_only_that_berry() {
        let s = scene(GAME);
        let moved = s.shift(GAME, &[(0, 5.0, -6.5)]);
        assert_eq!(moved, GAME.replace("make Hero   # the player", "make Hero at 5, -6.5  # the player"));
        let moved = s.shift(GAME, &[(1, -0.001, 30.0)]);
        let wanted = GAME
            .replace("    make Coin\n      x = 10\n", "    make Coin at 0, 30\n")
            .replace("      y = -20 + 5\n", "");
        assert_eq!(moved, wanted);
        assert_eq!(values(&scene(&moved), 1), [("x", 0.0), ("y", 30.0), ("worth", 5.0)]);
        // The same with Windows line ends.
        let windows = GAME.replace('\n', "\r\n");
        assert_eq!(scene(&windows).shift(&windows, &[(1, -0.001, 30.0)]), wanted.replace('\n', "\r\n"));
    }

    #[test]
    fn adding_copying_and_removing_fit_together() {
        let s = scene(GAME);
        let more = s.add(GAME, "Coin", 7.0, 8.0);
        assert_eq!(more, GAME.replace("at 1, 2\n", "at 1, 2\n    make Coin at 7, 8\n"));
        assert_eq!(scene(&more).remove(&more, &[3]), GAME);

        let (copied, new) = s.copy(GAME, &[(1, 3.0, 4.0)]);
        assert_eq!(new, [2]);
        let c = scene(&copied);
        assert_eq!(c.placed.len(), 4);
        assert_eq!(values(&c, 1), values(&s, 1), "the first one stays");
        assert_eq!(values(&c, 2), [("x", 3.0), ("y", 4.0), ("worth", 5.0)]);
        assert_eq!(c.remove(&copied, &[2]), GAME);

        let fewer = s.remove(GAME, &[1]);
        assert_eq!(scene(&fewer).placed.len(), 2);
    }

    #[test]
    fn children_are_found_moved_and_copied() {
        let text = "game\n  start\n    make A at 1, 1\n      make B at 5, 0 # hat\n        make C at 0, 2\n          v = 3\n      make B at 6, 0\n    make A at 2, 2\nberry A\n  v = 1\nberry B\n  v = 1\nberry C\n  v = 1\n";
        let all = |text: &str| scene(text).placed.iter().map(|p| (p.kind.clone(), p.values[0].1, p.parent)).collect::<Vec<_>>();
        let row = |kind: &str, x: f32, parent: Option<usize>| (kind.to_string(), x, parent);
        let s = scene(text);
        assert_eq!(all(text), [row("A", 1.0, None), row("B", 5.0, Some(0)), row("C", 0.0, Some(1)), row("B", 6.0, Some(0)), row("A", 2.0, None)]);
        assert_eq!((s.by_code, s.tops(&[1, 2, 4])), (0, vec![1, 4]));
        // A value goes to the berry itself and not into its child.
        let set = s.set(text, 0, "v", Some(9.0));
        assert_eq!(set, text.replace("make A at 1, 1\n", "make A at 1, 1\n      v = 9\n"));
        let set = s.set(text, 1, "v", Some(9.0));
        assert_eq!(set, text.replace("# hat\n", "# hat\n        v = 9\n"));
        assert_eq!(s.shift(text, &[(2, 7.0, 7.0)]), text.replace("0, 2", "7, 7"));
        // Copies bring their children.
        let (copied, new) = s.copy(text, &[(0, 50.0, 0.0), (4, 60.0, 0.0)]);
        assert_eq!(new, [5, 9]);
        assert_eq!(all(&copied)[5..].iter().map(|p| (p.1, p.2)).collect::<Vec<_>>(), [(50.0, None), (5.0, Some(5)), (0.0, Some(6)), (6.0, Some(5)), (60.0, None)]);
        let (copied, new) = s.copy(text, &[(1, 8.0, 0.0), (2, 9.0, 9.0)]);
        assert_eq!(new, [3]);
        assert_eq!(all(&copied)[3..5], [row("B", 8.0, Some(0)), row("C", 0.0, Some(3))]);
        // Another parent, or none.
        let (hung, new) = s.hang(text, (1, -1.0, 0.0), Some(4)).unwrap();
        assert_eq!(new, [0, 3, 4, 1, 2]);
        assert_eq!((new[1], all(&hung)), (3, vec![row("A", 1.0, None), row("B", 6.0, Some(0)), row("A", 2.0, None), row("B", -1.0, Some(2)), row("C", 0.0, Some(3))]));
        assert!(hung.contains("    make A at 2, 2\n      make B at -1, 0  # hat\n        make C at 0, 2\n          v = 3\nberry A"), "{hung}");
        let (free, new) = s.hang(text, (2, 4.0, 4.0), None).unwrap();
        assert_eq!((new[2], &all(&free)[3..]), (3, &[row("C", 4.0, None), row("A", 2.0, None)][..]));
        assert!(free.contains("    make C at 4, 4\n      v = 3\n    make A"), "{free}");
        assert!(s.hang(text, (0, 0.0, 0.0), Some(2)).is_none());
        let (up, new) = s.hang(text, (2, 4.0, 4.0), Some(0)).unwrap();
        assert_eq!((new[2], all(&up)[3].clone()), (3, row("C", 4.0, Some(0))));
        assert_eq!(all(&s.remove(text, &[0, 1])), [row("A", 2.0, None)]);
        assert!(!s.remove(text, &[0, 1, 4]).contains("start"));
    }

    #[test]
    fn many_berries_change_together() {
        let text = "game\n  start\n    make A at 1, 1\n      v = 2\n    make A at 2, 2\n    make A at 3, 3\nberry A\n  v = 1\n";
        let s = scene(text);
        let places = |text: &str| scene(text).placed.iter().map(|p| p.values[0].1).collect::<Vec<_>>();
        assert_eq!(places(&s.shift(text, &[(0, 8.0, 1.0), (2, 9.0, 1.0)])), [8.0, 2.0, 9.0]);
        assert_eq!(places(&s.copy(text, &[(0, 8.0, 1.0), (1, 9.0, 1.0)]).0), [1.0, 2.0, 8.0, 9.0, 3.0]);
        assert_eq!(places(&s.remove(text, &[0, 2])), [2.0]);
        assert_eq!(s.remove(text, &[2, 0, 1]), "game\nberry A\n  v = 1\n");
    }

    #[test]
    fn one_berry_can_have_its_own_values() {
        let s = scene(GAME);
        let set = s.set(GAME, 1, "worth", Some(9.5));
        assert_eq!(set, GAME.replace("worth = 5", "worth = 9.5"));
        assert_eq!(s.set(GAME, 1, "worth", None), GAME.replace("      worth = 5\n", ""));
        let set = s.set(GAME, 2, "worth", Some(3.0));
        assert_eq!(set, GAME.replace("at 1, 2\n", "at 1, 2\n      worth = 3\n"));
        assert_eq!(scene(&set).set(&set, 2, "worth", None), GAME);
    }

    #[test]
    fn music_is_added_changed_and_removed() {
        for text in [GAME, "game\nberry A\n"] {
            let one = scene(text).set_music(text, Some("a.mp3"));
            assert_eq!(scene(&one).music.as_deref(), Some("a.mp3"));
            let two = scene(&one).set_music(&one, Some("b.ogg"));
            assert_eq!(two, one.replace("a.mp3", "b.ogg"));
            assert_eq!(scene(&two).set_music(&two, None), text);
        }
    }

    #[test]
    fn berries_are_taken_to_another_level() {
        let text = "game\n  start\n    make A at 1, 1\n    make A at 11, 21  # high\n      v = 3\n      make A at 0, 5\n\nlevel Cave\n  make A at 5, 5\n\nberry A\n  v = 1\n";
        let block = scene(text).take(text, &[(0, 1.0, 1.0), (1, 11.0, 21.0), (2, 11.0, 26.0)]);
        assert_eq!(block, "make A at 1, 1\nmake A at 11, 21  # high\n  v = 3\n  make A at 0, 5\n");
        let cave = Scene::read_level(text, Some("Cave")).unwrap().unwrap();
        let (new, numbers) = cave.put(text, &block, [105.0, 10.0]);
        assert_eq!(numbers, [1, 2]);
        assert!(new.contains("  make A at 5, 5\n  make A at 100, 0\n  make A at 110, 20  # high\n    v = 3\n    make A at 0, 5\n"), "{new}");
        let after = Scene::read_level(&new, Some("Cave")).unwrap().unwrap();
        assert_eq!((after.placed.len(), after.placed[3].parent), (4, Some(2)));
        assert_eq!(cave.put(text, "what is this", [0.0, 0.0]), (text.to_string(), vec![]));
    }

    #[test]
    fn levels_are_changed_the_same_way() {
        let text = "game\n  start\n    make A at 1, 1\n\nlevel Cave\n  make A at 5, 5\n    v = 3\n\nlevel 2\n\nberry A\n  v = 1\n";
        let read = |text: &str, level: &str| {
            assert!(Program::new(&[text]).is_ok(), "{text}");
            Scene::read_level(text, Some(level)).unwrap().unwrap()
        };
        let cave = read(text, "Cave");
        assert_eq!(values(&cave, 0), [("x", 5.0), ("y", 5.0), ("v", 3.0)]);
        assert_eq!(cave.shift(text, &[(0, 6.0, 7.0)]), text.replace("5, 5", "6, 7"));
        assert_eq!(cave.add(text, "A", 8.0, 9.0), text.replace("v = 3\n", "v = 3\n  make A at 8, 9\n"));
        assert_eq!(cave.remove(text, &[0]), text.replace("  make A at 5, 5\n    v = 3\n", ""));
        let two = read(text, "2");
        assert!(two.placed.is_empty());
        let more = two.add(text, "A", 1.0, 2.0);
        assert_eq!(more, text.replace("level 2\n", "level 2\n  make A at 1, 2\n"));
        assert_eq!(read(&more, "2").set_music(&more, Some("a.mp3")).matches("  play music \"a.mp3\"").count(), 1);
        assert_eq!(Scene::read_level(text, Some("3")).unwrap(), None);
        // The game's own start is still found.
        assert_eq!(scene(text).placed.len(), 1);
    }

    #[test]
    fn works_without_a_start_and_leaves_none_empty() {
        for game in ["game\nberry A\n", "game", "game\n  score = 1\n\nberry A\n", "game\r\n\tscore = 1"] {
            let with = |t: &str| if t.contains("berry A") { t.to_string() } else { format!("{t}\nberry A\n") };
            let more = scene(&with(game)).add(game, "A", 1.0, 2.0);
            let s = scene(&with(&more));
            assert_eq!(values(&s, 0), [("x", 1.0), ("y", 2.0)]);
            let none = s.remove(&more, &[0]);
            assert_eq!(none.trim_end(), game.trim_end(), "start goes away with its last berry");
            assert_eq!(scene(&with(&none)).placed.len(), 0);
        }
    }
}
