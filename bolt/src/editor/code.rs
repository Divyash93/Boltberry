//! The page where scripts are written.

use super::cursor::{Clipboard, Edit, Held};
use super::hints::{Hints, Names, hints};
use super::ui::*;
use boltberry::{Align, Key, Press, Vec2};
use std::path::PathBuf;

/// Space for the line numbers.
const SIDE: f32 = 42.0;
const TAB: usize = 4;
/// How high one hint is.
const HINT: f32 = 19.0;
const HINT_KEYS: &str = "Tab writes it   Up and down choose   Esc closes";

#[derive(Default)]
pub struct Code {
    pub path: Option<PathBuf>,
    pub edit: Edit,
    /// The first line and column that can be seen.
    top: f32,
    left: f32,
    holds: bool,
    /// Bring the cursor into view.
    follow: bool,
    /// What could be written here, which one is chosen, and if it was chosen with the arrow keys.
    pub hints: Hints,
    hint: usize,
    hint_chosen: bool,
    hint_box: Rect,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Word {
    Plain,
    Known,
    Number,
    Text,
    Note,
    Berry,
}

impl Word {
    fn color(self) -> Color {
        match self {
            Word::Plain => TEXT,
            Word::Known => LEMON,
            Word::Number => [240, 214, 140, 255],
            Word::Text => [214, 178, 130, 255],
            Word::Note => FAINT,
            Word::Berry => [122, 208, 150, 255],
        }
    }
}

pub const KNOWN: &[&str] = &[
    "game", "berry", "let", "if", "else", "repeat", "make", "remove", "all", "show", "play", "sound", "stop", "music", "me", "other",
    "and", "or", "not", "key", "pressed", "every", "frame", "seconds", "start", "touch", "true", "false", "dt", "time",
    "width", "height", "at", "volume", "pitch", "title", "window", "pointer", "pace", "icon", "version", "author", "size", "background", "pixels", "picture", "bones", "skin", "blend", "video", "animate", "once", "chase", "frames", "text",
    "align", "color", "layer", "reach", "random", "min", "max", "clamp", "distance", "count", "abs", "sign", "sqrt",
    "floor", "ceil", "round", "sin", "cos", "solid", "platform", "physics", "fixed", "box", "capsule", "bounce",
    "friction", "weight", "gravity", "camera", "hides", "shows", "seen", "fills", "topleft", "topright", "bottomleft", "bottomright", "parallax", "endless", "clear", "ahead", "offset", "fit", "screens", "room", "world", "save", "level", "go", "to", "next", "restart", "mouse",
    "rightmouse", "wheel", "zoom", "over", "clicked", "vx", "vy", "ground", "chase",
    "tile", "map", "edges", "piece", "use", "glide", "in", "soft", "straight", "spring", "here", "paused", "always",
    "left", "right", "top", "bottom", "label", "choice", "chosen", "clip", "speed", "states", "state", "lasted", "busy",
    "area", "language", "stick", "stick2", "trigger",
    "effect", "burst", "shake", "flash", "fade", "light", "bright", "stream", "shader", "tint", "dark", "glow", "vignette",
    "grey", "scanlines", "blocky", "amount", "spread", "exposure", "brightness", "contrast", "shadows", "midtones", "highlights",
    "bloom", "threshold", "softness", "temperature", "vibrance", "saturation", "sharpen", "noise", "still", "roundness", "blur",
    "red", "green", "blue",
    "turns", "spin", "shape", "ignore", "ray", "tie", "untie", "breaks", "swims", "wet", "motor", "power", "cone", "aim", "sun", "stick", "unstick", "parent", "rope", "rod", "hinge", "strength", "last",
    "shadow", "relief", "water", "above", "waves", "reflect", "flow", "trail", "thick", "stands", "font", "corners", "keys", "phone", "arrows", "press", "held", "ask", "reset", "rumble",
    "slider", "switch", "bar", "field", "step", "most", "round", "wide", "letters", "shown", "ready", "typing", "entered", "length",
    "track", "autoplay", "animation", "once", "stay", "faster", "slower", "opacity",
    "scale", "scalex", "scaley", "shear", "pivot", "pivotx", "pivoty", "center", "group",
    "any", "after", "end", "list", "add", "from", "sort", "shuffle", "for", "each", "item", "has", "find", "sum", "highest", "lowest", "pick", "toward", "slide", "weld", "tied", "wind", "magnet", "inside", "options", "echo", "muffle", "line", "dialog", "say", "by", "choose", "talk", "talking",
];

/// The parts of a line with their colours. Places are bytes.
fn words(line: &str, berries: &[String]) -> Vec<(usize, usize, Word)> {
    let mut all = Vec::new();
    let mut at = 0;
    while let Some(c) = line[at..].chars().next() {
        let rest = &line[at..];
        let until = |stop: fn(char) -> bool| rest.find(stop).unwrap_or(rest.len());
        let (long, word) = match c {
            '#' => (rest.len(), Word::Note),
            '"' => (rest[1..].find('"').map_or(rest.len(), |i| i + 2), Word::Text),
            '0'..='9' => (until(|c| !c.is_alphanumeric() && c != '.'), Word::Number),
            _ if c.is_alphabetic() || c == '_' => {
                let long = until(|c| !c.is_alphanumeric() && c != '_');
                let word = match &rest[..long] {
                    w if berries.iter().any(|b| b == w) => Word::Berry,
                    // A value with the name of a setting is a value: `size = 5`.
                    w if KNOWN.contains(&w) && !line[at + long..].trim_start().starts_with("= ") => Word::Known,
                    _ => Word::Plain,
                };
                (long, word)
            }
            _ => (c.len_utf8(), Word::Plain),
        };
        all.push((at, at + long, word));
        at += long;
    }
    all
}

/// In which column of the screen this place of a line is. Tabs are wide.
fn cell(line: &str, at: usize) -> usize {
    line[..at].chars().fold(0, |x, c| if c == '\t' { (x / TAB + 1) * TAB } else { x + 1 })
}

/// The place of a line that is closest to this column.
fn place(line: &str, column: f32) -> usize {
    let near = |i: &usize| (cell(line, *i) as f32 - column).abs();
    line.char_indices().map(|c| c.0).chain([line.len()]).min_by(|a, b| near(a).total_cmp(&near(b))).unwrap()
}

impl Code {
    pub fn open(&mut self, path: PathBuf, text: &str, line: usize) {
        self.path = Some(path);
        self.edit = Edit::default();
        self.edit.set(text.replace("\r\n", "\n"));
        self.edit.go(self.edit.place(line, 0), false);
        (self.top, self.left, self.follow) = ((line as f32 - 8.0).max(0.0), 0.0, true);
    }

    /// Puts the cursor at this place of the file's real text.
    pub fn go_to(&mut self, text: &str, at: usize) {
        self.edit.set(text.replace("\r\n", "\n"));
        self.edit.go(at - text[..at].matches("\r\n").count(), false);
        self.follow = true;
    }

    /// Writes these lines below the cursor's line, as far to the right as it. Whole blocks like
    /// `every frame` go to the end of the berry the cursor is in.
    pub fn add_lines(&mut self, lines: &str) {
        self.follow = true;
        if lines.starts_with("level ") {
            // A part of its own, at the end of the file.
            let end = self.edit.text.trim_end().len();
            self.edit.go(end, false);
            self.edit.put(&format!("{}{lines}", if end == 0 { "" } else { "\n\n" }));
            return;
        }
        if ["every", "start", "touch"].iter().any(|w| lines.starts_with(w))
            && let Some((end, space)) = self.end_of_part()
        {
            let new = lines.split('\n').map(|l| space.clone() + l).collect::<Vec<_>>().join("\n");
            self.edit.go(end, false);
            self.edit.put(&format!("\n\n{new}"));
            return;
        }
        let start = self.edit.line_start(self.edit.at);
        let end = self.edit.line_end(self.edit.at);
        let line = &self.edit.text[start..end];
        let mut space = line[..line.len() - line.trim_start().len()].to_string();
        let first = line.trim().split(' ').next().unwrap_or("");
        if ["game", "berry", "piece", "level", "map", "start", "every", "touch", "if", "else", "repeat"].contains(&first) {
            space += "  ";
        }
        let new = lines.split('\n').map(|l| space.clone() + l).collect::<Vec<_>>().join("\n");
        // An empty line is used up.
        let empty = line.trim().is_empty();
        self.edit.go(if empty { start } else { end }, false);
        if empty {
            self.edit.go(end, true);
        }
        self.edit.put(&if empty { new } else { format!("\n{new}") });
    }

    /// Where the last line of the berry (or game) at the cursor ends, and how far to the right
    /// its lines are.
    fn end_of_part(&self) -> Option<(usize, String)> {
        let (mut at, mut found) = (0, None);
        for line in self.edit.text.split('\n') {
            let inside = line.starts_with([' ', '\t']) && !line.trim().is_empty();
            if ["berry ", "piece ", "level "].iter().any(|w| line.starts_with(w)) || line.trim_end() == "game" {
                if at > self.edit.at {
                    break;
                }
                found = Some((at + line.len(), None));
            } else if let (true, Some((end, space))) = (inside, &mut found) {
                *end = at + line.len();
                space.get_or_insert(line[..line.len() - line.trim_start().len()].to_string());
            }
            at += line.len() + 1;
        }
        found.map(|(end, space)| (end, space.unwrap_or("  ".into())))
    }

    /// Shows the page and does what the keys and the mouse say. Gives back the new text if
    /// something was written.
    pub fn show(&mut self, ui: &mut Ui, r: Rect, text: &str, berries: &[String], mistake: Option<usize>, names: impl FnOnce() -> Names) -> Option<String> {
        let windows = text.contains("\r\n");
        let real = text.replace("\r\n", "\n");
        if real != self.edit.text {
            self.edit.set(real);
        }
        // The lines are a bit higher than the letters.
        let (size, line_high) = (ui.code_size, (ui.code_size * 1.42).round());
        let step = ui.step(size);
        let (rows, columns) = (r.size.y / line_high, (r.size.x - SIDE - 16.0) / step);
        let (mut changed, mut asked, mut took) = (false, false, false);
        let was = self.edit.at;
        if ui.focus.is_none() {
            ui.show_cursor();
            for press in std::mem::take(&mut ui.presses) {
                if self.hint_key(&press, ui.held) {
                    if press.key == Some(Key::Tab) || press.key == Some(Key::Enter) {
                        (changed, took, self.follow) = (true, true, true);
                    }
                    continue;
                }
                if ui.held.ctrl && press.key == Some(Key::Space) {
                    asked = true;
                    continue;
                }
                let before = (self.edit.at, self.edit.from);
                changed |= self.edit.key(&press, ui.held, Some(rows as usize - 1), &mut Clipboard);
                self.follow |= changed || before != (self.edit.at, self.edit.from);
            }
        }
        let one_letter = self.edit.text[..self.edit.at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || "_.\"".contains(c));
        // Behind `make` or `key`, the names come right away.
        asked |= took && self.edit.text[..self.edit.at].ends_with([' ', '"', '(']);
        if asked || changed && one_letter && !took {
            self.hints = hints(&self.edit.text, self.edit.at, &names(), asked);
            (self.hint, self.hint_chosen) = (0, false);
        } else if changed || was != self.edit.at || ui.press.is_some() && !ui.over(self.hint_box) {
            self.hints = Hints::default();
        }
        let count = self.edit.text.matches('\n').count() + 1;
        if ui.over(r) && ui.wheel != 0.0 {
            if ui.held.shift {
                self.left -= ui.wheel * 6.0;
            } else {
                self.top -= ui.wheel * 3.0;
            }
        }

        // The mouse.
        let line_at = ((ui.mouse.y - r.at.y) / line_high + self.top).floor().clamp(0.0, count as f32 - 1.0) as usize;
        let start = self.edit.place(line_at, 0);
        let line = &self.edit.text[start..self.edit.line_end(start)];
        let under = start + place(line, (ui.mouse.x - r.at.x - SIDE) / step + self.left);
        let on_hint = !self.hints.all.is_empty() && self.hint_box.has(ui.mouse);
        if on_hint && ui.pressed(self.hint_box) {
            self.hint = ((ui.mouse.y - self.hint_box.at.y - 3.0) / HINT).clamp(0.0, self.hints.all.len() as f32 - 1.0) as usize;
            self.take_hint();
            (changed, self.follow) = (true, true);
        } else if ui.pressed(r) {
            ui.leave_field();
            if ui.double {
                self.edit.select_word(under);
            } else {
                self.edit.go(under, ui.held.shift);
                self.holds = true;
            }
            self.follow = true;
        } else if self.holds && ui.down && under != self.edit.at {
            self.edit.go(under, true);
            self.follow = true;
        }
        self.holds &= ui.down;

        let (line_now, _) = self.edit.line_and_column(self.edit.at);
        let start = self.edit.line_start(self.edit.at);
        let column = cell(&self.edit.text[start..], self.edit.at - start) as f32;
        if std::mem::take(&mut self.follow) {
            let line = line_now as f32;
            self.top = self.top.min(line).max(line + 1.0 - (rows - 0.5));
            self.left = self.left.min((column - 4.0).max(0.0)).max(column + 2.0 - columns);
        }
        // The last lines can be scrolled up a bit, so the end is not at the edge of the window.
        self.top = self.top.clamp(0.0, (count as f32 - rows + 3.0).max(0.0));
        self.left = self.left.max(0.0);

        // Drawing.
        ui.rect(r, DEEP);
        ui.only_in(r);
        let range = self.edit.range();
        let mut at = 0;
        for (i, line) in self.edit.text.split('\n').enumerate() {
            let y = r.at.y + (i as f32 - self.top) * line_high;
            let from = at;
            at += line.len() + 1;
            if y + line_high < r.at.y || y > r.end().y {
                continue;
            }
            let whole = Rect::new(r.at.x, y, r.size.x, line_high);
            if mistake == Some(i) {
                ui.rect(whole, RED);
            } else if i == line_now {
                ui.rect(whole, PANEL);
            }
            let x = |byte: usize| r.at.x + SIDE + (cell(line, byte) as f32 - self.left) * step;
            let text = Rect::new(r.at.x + SIDE - 4.0, r.at.y, r.size.x - SIDE + 4.0, r.size.y);
            ui.only_in(text);
            let (a, b) = (range.start.max(from), range.end.min(from + line.len() + 1));
            if a < b {
                // A selected line end is shown as a bit of space.
                let end = if b > from + line.len() { x(line.len()) + step * 0.6 } else { x(b - from) };
                let start = x(a - from);
                ui.rect(Rect::new(start, y, end - start, line_high), LEMON_DARK);
            }
            let middle = y + line_high * 0.5;
            for (a, b, word) in words(line, berries) {
                // Letters that can not be seen are not even asked for.
                if x(b) > r.at.x && x(a) < r.end().x {
                    ui.code(line[a..b].trim_end(), x(a), middle, size, word.color());
                }
            }
            if i == line_now && ui.focus.is_none() && ui.blink() {
                ui.rect(Rect::new(x(self.edit.at - from) - 0.5, y + 2.0, 1.5, line_high - 4.0), LEMON);
            }
            ui.only_in(r);
            let number = (i + 1).to_string();
            let x = r.at.x + SIDE - 16.0 - number.len() as f32 * ui.step(TINY);
            ui.code(&number, x, middle, TINY, if i == line_now { DIM } else { [78, 82, 76, 255] });
        }
        let high = (count as f32 + 3.0) * line_high;
        if high > r.size.y {
            let part = r.size.y / high;
            let bar = Rect::new(r.end().x - 6.0, r.at.y + self.top * line_high * part + 2.0, 4.0, r.size.y * part - 4.0);
            ui.round(bar, LIT, 2.0);
        }
        ui.free();
        self.show_hints(ui, r, line_high, step);
        changed.then(|| self.text(windows))
    }

    /// Keys for the list of hints. Enter only takes one that was chosen with the arrow keys, or a new line would
    /// sometimes write something that nobody wanted.
    fn hint_key(&mut self, press: &Press, held: Held) -> bool {
        let count = self.hints.all.len();
        if count == 0 || held.ctrl || held.shift {
            return false;
        }
        match press.key {
            Some(Key::ArrowDown) => (self.hint, self.hint_chosen) = ((self.hint + 1) % count, true),
            Some(Key::ArrowUp) => (self.hint, self.hint_chosen) = ((self.hint + count - 1) % count, true),
            Some(Key::Escape) => self.hints = Hints::default(),
            Some(Key::Tab) => self.take_hint(),
            Some(Key::Enter) if self.hint_chosen => self.take_hint(),
            _ => return false,
        }
        true
    }

    /// True while Escape only closes the list.
    pub fn has_hints(&self) -> bool {
        !self.hints.all.is_empty()
    }

    fn take_hint(&mut self) {
        let Hints { all, typed } = std::mem::take(&mut self.hints);
        let Some(hint) = all.into_iter().nth(self.hint) else { return };
        let start = self.edit.at - typed;
        self.edit.go(start, false);
        self.edit.go(start + typed, true);
        self.edit.put(&hint.text);
        self.edit.go(start + hint.cursor, false);
    }

    /// The list below the cursor, or above it when there is no space.
    fn show_hints(&mut self, ui: &mut Ui, r: Rect, line_high: f32, step: f32) {
        if self.hints.all.is_empty() || ui.focus.is_some() {
            self.hint_box = Rect::default();
            return;
        }
        let (line, _) = self.edit.line_and_column(self.edit.at);
        let start = self.edit.line_start(self.edit.at);
        let column = cell(&self.edit.text[start..], self.edit.at - self.hints.typed - start) as f32;
        let word = self.hints.all.iter().map(|h| h.shown().chars().count()).max().unwrap_or(0) as f32 * ui.step(SMALL);
        let help = self.hints.all.iter().map(|h| ui.width(&h.help, TINY)).fold(0.0, f32::max);
        let size = Vec2::new((word + help + 34.0).max(ui.width(HINT_KEYS, TINY) + 18.0).min(r.size.x - 8.0), self.hints.all.len() as f32 * HINT + 22.0);
        let x = (r.at.x + SIDE + (column - self.left) * step - 9.0).min(r.end().x - size.x - 4.0).max(r.at.x + 4.0);
        let y = r.at.y + (line as f32 + 1.0 - self.top) * line_high + 2.0;
        let y = if y + size.y > r.end().y { y - line_high - size.y - 4.0 } else { y };
        self.hint_box = Rect { at: Vec2::new(x, y), size };
        ui.cover_texts(self.hint_box);
        ui.framed(self.hint_box, PANEL, LIT);
        for (i, hint) in self.hints.all.iter().enumerate() {
            let row = Rect::new(x + 3.0, y + 3.0 + i as f32 * HINT, size.x - 6.0, HINT);
            if i == self.hint {
                ui.round(row, LEMON_DARK, 3.0);
            } else if ui.over(row) {
                ui.round(row, LIT, 3.0);
            }
            ui.code(&hint.shown(), row.at.x + 6.0, row.middle().y, SMALL, if i == self.hint { LEMON } else { TEXT });
            let help = ui.fit(&hint.help, TINY, size.x - word - 26.0);
            ui.text(&help, row.at.x + word + 18.0, row.middle().y, TINY, DIM, Align::Left);
        }
        ui.text(HINT_KEYS, x + 9.0, y + size.y - 10.0, TINY, FAINT, Align::Left);
    }

    /// The line of the cursor.
    pub fn line(&self) -> usize {
        self.edit.text[..self.edit.at].matches('\n').count()
    }

    /// The text as it is saved.
    pub fn text(&self, windows: bool) -> String {
        if windows { self.edit.text.replace('\n', "\r\n") } else { self.edit.text.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_get_the_right_colour() {
        let berries = ["Coin".to_string()];
        let seen = |line: &str| {
            let words = words(line, &berries).into_iter();
            words.filter(|w| !line[w.0..w.1].trim().is_empty()).map(|w| (line[w.0..w.1].to_string(), w.2)).collect::<Vec<_>>()
        };
        let all = seen("make Coin at 1.5, y # \"no\"");
        let kinds: Vec<_> = all.iter().map(|w| w.1).collect();
        use Word::*;
        assert_eq!(kinds, [Known, Berry, Known, Number, Plain, Plain, Note]);
        assert_eq!(seen("text \"a # b\"")[1], ("\"a # b\"".into(), Text));
        assert_eq!(seen("text \"öpen")[1].1, Text);
        assert_eq!(seen("size = 5")[0].1, Plain);
        assert_eq!((seen("gravity 5")[0].1, seen("gravity = 5")[0].1), (Known, Plain));
        assert_eq!((seen("use Enemy")[0].1, seen("tile \"#\" Coin edges")[3].1), (Known, Known));
        assert_eq!(seen("go to Cave").iter().map(|w| w.1).collect::<Vec<_>>(), [Known, Known, Plain]);
    }

    #[test]
    fn tabs_and_wide_letters_have_places() {
        assert_eq!((cell("a\tb", 1), cell("a\tb", 2), cell("üx", 2)), (1, 4, 1));
        assert_eq!((place("a\tb", 3.6), place("a\tb", 0.4), place("ü", 9.0)), (2, 0, 2));
    }

    #[test]
    fn ready_lines_go_below_the_cursor() {
        let mut c = Code::default();
        c.open("a".into(), "berry A\r\n  v = 1\r\n\r\n# Bad\r\nberry B\r\n", 0);
        c.add_lines("every frame\n  ");
        assert_eq!(c.text(true), "berry A\r\n  v = 1\r\n\r\n  every frame\r\n    \r\n\r\n# Bad\r\nberry B\r\n");
        c.add_lines("x += 1");
        c.add_lines("y += 1");
        let new = "berry A\n  v = 1\n\n  every frame\n    x += 1\n    y += 1\n\n# Bad\nberry B\n";
        assert_eq!(c.text(false), new);
        c.add_lines("level Cave\n  make A at 0, 0");
        assert_eq!(c.text(false), format!("{}\n\nlevel Cave\n  make A at 0, 0\n", new.trim_end()));
        c.open("a".into(), new, 8);
        c.add_lines("start\n  ");
        assert_eq!(c.text(false), format!("{}\n\n  start\n    \n", new.trim_end()));
    }
}
