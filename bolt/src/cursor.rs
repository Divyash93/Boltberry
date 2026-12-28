//! Writing text: a cursor, a selection, and what every key does.

use boltberry::{Key, Press};

/// Where copied text goes.
pub trait Board {
    fn get(&mut self) -> Option<String>;
    fn set(&mut self, text: String);
}

/// The clipboard of the computer.
pub struct Clipboard;

#[cfg(target_arch = "wasm32")]
thread_local! {
    /// A page may not simply read what was copied somewhere else, so it stays inside the game.
    static COPIED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

#[cfg(target_arch = "wasm32")]
impl Board for Clipboard {
    fn get(&mut self) -> Option<String> {
        COPIED.with_borrow(Clone::clone)
    }

    fn set(&mut self, text: String) {
        COPIED.set(Some(text));
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Board for Clipboard {
    fn get(&mut self) -> Option<String> {
        arboard::Clipboard::new().ok()?.get_text().ok()
    }

    fn set(&mut self, text: String) {
        if let Ok(mut board) = arboard::Clipboard::new() {
            let _ = board.set_text(text);
        }
    }
}

/// Held keys that change what another key does.
#[derive(Clone, Copy, Debug, Default)]
pub struct Held {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// A text that is being written. Places are bytes from the start.
#[derive(Clone, Debug, Default)]
pub struct Edit {
    pub text: String,
    pub at: usize,
    /// The other end of the selection. The same as `at` when nothing is selected.
    pub from: usize,
    /// The column to go back to when moving up and down past short lines.
    goal: Option<usize>,
}

/// Lines that have more lines inside them.
const OPENS: [&str; 9] = ["game", "berry", "start", "every", "touch", "if", "else", "repeat", "make"];

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Edit {
    /// Everything is selected, so typing replaces it.
    pub fn all(text: &str) -> Self {
        Self { text: text.into(), at: text.len(), from: 0, goal: None }
    }

    pub fn range(&self) -> std::ops::Range<usize> {
        self.at.min(self.from)..self.at.max(self.from)
    }

    /// Puts the cursor somewhere. `keep` selects everything from where it was.
    pub fn go(&mut self, at: usize, keep: bool) {
        self.at = at.min(self.text.len());
        while !self.text.is_char_boundary(self.at) {
            self.at -= 1;
        }
        if !keep {
            self.from = self.at;
        }
        self.goal = None;
    }

    /// Takes another text. The cursor stays where it is if it can.
    pub fn set(&mut self, text: String) {
        self.text = text;
        self.go(self.at, false);
    }

    /// Writes in place of the selection.
    pub fn put(&mut self, new: &str) {
        let range = self.range();
        self.text.replace_range(range.clone(), new);
        self.go(range.start + new.len(), false);
    }

    fn before(&self) -> usize {
        self.text[..self.at].chars().next_back().map_or(0, |c| self.at - c.len_utf8())
    }

    fn after(&self) -> usize {
        self.text[self.at..].chars().next().map_or(self.at, |c| self.at + c.len_utf8())
    }

    fn word(&self, right: bool) -> usize {
        if right {
            let rest = &self.text[self.at..];
            let skip = rest.find(|c| !is_word(c)).unwrap_or(rest.len());
            let gap = rest[skip..].find(is_word).unwrap_or(rest.len() - skip);
            return self.at + (skip + gap).max((!rest.is_empty()) as usize);
        }
        let start = self.text[..self.at].trim_end_matches(|c| !is_word(c)).trim_end_matches(is_word);
        start.len()
    }

    /// Start of the line with this place in it.
    pub fn line_start(&self, at: usize) -> usize {
        self.text[..at].rfind('\n').map_or(0, |i| i + 1)
    }

    pub fn line_end(&self, at: usize) -> usize {
        self.text[at..].find('\n').map_or(self.text.len(), |i| at + i)
    }

    /// The place in this line and column. Both count from 0.
    pub fn place(&self, line: usize, column: usize) -> usize {
        let mut start = 0;
        for _ in 0..line {
            match self.text[start..].find('\n') {
                Some(i) => start += i + 1,
                None => return self.text.len(),
            }
        }
        let line = &self.text[start..self.line_end(start)];
        start + line.char_indices().nth(column).map_or(line.len(), |c| c.0)
    }

    /// Line and column of a place.
    pub fn line_and_column(&self, at: usize) -> (usize, usize) {
        let start = self.line_start(at);
        (self.text[..start].matches('\n').count(), self.text[start..at].chars().count())
    }

    /// Selects the word at this place.
    pub fn select_word(&mut self, at: usize) {
        self.go(at, false);
        let start = self.text[..self.at].trim_end_matches(is_word).len();
        let rest = &self.text[self.at..];
        let end = self.at + rest.find(|c| !is_word(c)).unwrap_or(rest.len());
        (self.from, self.at) = (start, end);
    }

    fn up_or_down(&mut self, lines: isize, keep: bool) {
        let (line, column) = self.line_and_column(self.at);
        let column = self.goal.unwrap_or(column);
        let last = self.text.matches('\n').count() as isize;
        let to = line as isize + lines;
        let place = match to {
            _ if to < 0 => 0,
            _ if to > last => self.text.len(),
            _ => self.place(to as usize, column),
        };
        self.go(place, keep);
        self.goal = Some(column);
    }

    /// Moves all selected lines to the right or back.
    fn indent(&mut self, more: bool) {
        let range = self.range();
        let start = self.line_start(range.start);
        // A selection that ends at the start of a line does not mean that line.
        let last = if range.end > range.start && self.text[..range.end].ends_with('\n') { range.end - 1 } else { range.end };
        let end = self.line_end(last);
        let lines = self.text[start..end].split('\n').map(|line| match more {
            true if line.is_empty() => String::new(),
            true => format!("  {line}"),
            false => line.strip_prefix("  ").or(line.strip_prefix([' ', '\t'])).unwrap_or(line).to_string(),
        });
        let new = lines.collect::<Vec<_>>().join("\n");
        self.text.replace_range(start..end, &new);
        (self.from, self.at) = (start, start + new.len());
        self.goal = None;
    }

    /// Does what this key does. `page` is how many lines fit on the page, or None for a small
    /// field with one line. True when the text is another one now.
    pub fn key(&mut self, press: &Press, held: Held, page: Option<usize>, board: &mut dyn Board) -> bool {
        let Held { ctrl, shift, alt } = held;
        let old = (self.text.len(), self.at, self.from);
        let range = self.range();
        let selected = !range.is_empty();
        // AltGr counts as Ctrl and Alt together, and writes letters like @.
        let command = ctrl && !alt;
        if command {
            match press.letter {
                Some('a') => {
                    (self.from, self.at) = (0, self.text.len());
                    return false;
                }
                Some(c @ ('c' | 'x')) => {
                    // With nothing selected, the whole line is meant.
                    let mut range = range;
                    if !selected && page.is_some() {
                        range = self.line_start(self.at)..(self.line_end(self.at) + 1).min(self.text.len());
                    }
                    if range.is_empty() {
                        return false;
                    }
                    board.set(self.text[range.clone()].into());
                    if c == 'x' {
                        (self.from, self.at) = (range.start, range.end);
                        self.put("");
                    }
                    return c == 'x';
                }
                Some('v') => {
                    let Some(text) = board.get() else { return false };
                    let mut text = text.replace("\r\n", "\n").replace('\r', "\n");
                    if page.is_none() {
                        text = text.lines().next().unwrap_or("").into();
                    }
                    self.put(&text);
                    return true;
                }
                _ => {}
            }
        }
        match press.key {
            Some(Key::ArrowLeft) if selected && !shift && !command => self.go(range.start, false),
            Some(Key::ArrowRight) if selected && !shift && !command => self.go(range.end, false),
            Some(Key::ArrowLeft) => self.go(if command { self.word(false) } else { self.before() }, shift),
            Some(Key::ArrowRight) => self.go(if command { self.word(true) } else { self.after() }, shift),
            Some(Key::Home) if command => self.go(0, shift),
            Some(Key::End) if command => self.go(self.text.len(), shift),
            Some(Key::Home) => {
                // First to where the words start, then to the start of the line.
                let start = self.line_start(self.at);
                let line = &self.text[start..self.line_end(self.at)];
                let words = start + line.len() - line.trim_start().len();
                self.go(if self.at == words { start } else { words }, shift);
            }
            Some(Key::End) => self.go(self.line_end(self.at), shift),
            Some(Key::ArrowUp) if page.is_some() => self.up_or_down(-1, shift),
            Some(Key::ArrowDown) if page.is_some() => self.up_or_down(1, shift),
            Some(Key::PageUp) if page.is_some() => self.up_or_down(-(page.unwrap() as isize), shift),
            Some(Key::PageDown) if page.is_some() => self.up_or_down(page.unwrap() as isize, shift),
            Some(key @ (Key::Backspace | Key::Delete)) => {
                if !selected {
                    let to = match (key == Key::Delete, command) {
                        (true, true) => self.word(true),
                        (true, false) => self.after(),
                        (false, true) => self.word(false),
                        (false, false) => {
                            // In the empty space in front of a line, one step goes back 2.
                            let space = &self.text[self.line_start(self.at)..self.at];
                            let two = page.is_some() && space.len() >= 2 && space.len() % 2 == 0;
                            let empty = space.bytes().all(|b| b == b' ');
                            if two && empty { self.at - 2 } else { self.before() }
                        }
                    };
                    self.go(to, true);
                }
                let changed = !self.range().is_empty();
                self.put("");
                return changed;
            }
            Some(Key::Enter | Key::NumpadEnter) if page.is_some() => {
                let line = &self.text[self.line_start(range.start)..range.start];
                let words = line.trim_start();
                let mut space = line[..line.len() - words.len()].to_string();
                let first = words.split(|c| !is_word(c)).next().unwrap_or("");
                // `make Coin at 1, 2` mostly has nothing inside.
                if OPENS.contains(&first) && !(first == "make" && words.contains(" at ")) {
                    space += "  ";
                }
                self.put(&format!("\n{space}"));
                return true;
            }
            Some(Key::Tab) if page.is_some() => {
                let many = self.text[range].contains('\n');
                if shift || many {
                    let before = self.text.len();
                    self.indent(!shift);
                    return self.text.len() != before;
                }
                self.put("  ");
                return true;
            }
            _ if !press.text.is_empty() && !command => {
                self.put(&press.text);
                return true;
            }
            _ => {}
        }
        debug_assert!(old.0 == self.text.len());
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Test {
        edit: Edit,
        board: Option<String>,
        held: Held,
    }

    impl Board for Option<String> {
        fn get(&mut self) -> Option<String> {
            self.clone()
        }
        fn set(&mut self, text: String) {
            *self = Some(text);
        }
    }

    impl Test {
        /// `|` is the cursor.
        fn new(text: &str) -> Self {
            let mut t = Self::default();
            t.edit.text = text.replace('|', "");
            t.edit.go(text.find('|').unwrap(), false);
            t
        }

        fn press(&mut self, key: Key) -> &mut Self {
            let press = Press { key: Some(key), letter: None, text: String::new() };
            self.edit.key(&press, self.held, Some(3), &mut self.board);
            self
        }

        fn letter(&mut self, letter: char) -> &mut Self {
            let press = Press { key: None, letter: Some(letter), text: letter.into() };
            self.edit.key(&press, self.held, Some(3), &mut self.board);
            self
        }

        fn hold(&mut self, ctrl: bool, shift: bool, alt: bool) -> &mut Self {
            self.held = Held { ctrl, shift, alt };
            self
        }

        fn sees(&mut self, text: &str) -> &mut Self {
            let mut now = self.edit.text.clone();
            now.insert(self.edit.at, '|');
            assert_eq!(now, text);
            self
        }
    }

    #[test]
    fn writes_moves_and_deletes_whole_letters() {
        Test::new("a|c").letter('ü').sees("aü|c").press(Key::ArrowLeft).sees("a|üc").press(Key::Delete).sees("a|c");
        Test::new("aü|").press(Key::Backspace).sees("a|").press(Key::Backspace).press(Key::Backspace).sees("|");
        Test::new("ab| cd_e (f").hold(true, false, false).press(Key::ArrowRight).sees("ab |cd_e (f")
            .press(Key::ArrowRight).sees("ab cd_e (|f").press(Key::ArrowLeft).sees("ab |cd_e (f")
            .press(Key::Backspace).sees("|cd_e (f");
        Test::new("a |").hold(true, false, false).press(Key::ArrowRight).press(Key::Delete).sees("a |");
    }

    #[test]
    fn ctrl_does_not_write_but_alt_gr_does() {
        Test::new("|").hold(true, false, false).letter('q').sees("|").hold(true, false, true).letter('@').sees("@|");
    }

    #[test]
    fn copies_cuts_and_pastes() {
        let mut t = Test::new("one |two");
        t.hold(false, true, false).press(Key::End).hold(true, false, false).letter('x').sees("one |").letter('v').letter('v');
        t.sees("one twotwo|").letter('a').hold(false, false, false).letter('z').sees("z|");
        // Without a selection, it is the whole line.
        Test::new("a\nb|\nc").hold(true, false, false).letter('c').letter('v').sees("a\nbb\n|\nc");
        let mut t = Test::new("|");
        t.board = Some("x\r\ny".into());
        t.hold(true, false, false).letter('v').sees("x\ny|");
    }

    #[test]
    fn up_and_down_remember_the_column() {
        Test::new("long line\nab\nlong| line").press(Key::ArrowUp).sees("long line\nab|\nlong line")
            .press(Key::ArrowUp).sees("long| line\nab\nlong line").press(Key::ArrowUp).sees("|long line\nab\nlong line")
            .press(Key::PageDown).sees("long line\nab\nlong line|");
    }

    #[test]
    fn enter_and_tab_know_about_blocks() {
        Test::new("berry A|").press(Key::Enter).sees("berry A\n  |").press(Key::Backspace).sees("berry A\n|");
        Test::new("  if x > 1|").press(Key::Enter).sees("  if x > 1\n    |");
        Test::new("  x = 1|").press(Key::Enter).sees("  x = 1\n  |").press(Key::Tab).sees("  x = 1\n    |");
        Test::new("  make A at 1, 2|").press(Key::Enter).sees("  make A at 1, 2\n  |");
        let mut t = Test::new("|a\n\n b\nc");
        t.hold(false, true, false).press(Key::ArrowDown).press(Key::ArrowDown).press(Key::ArrowDown);
        t.hold(false, false, false).press(Key::Tab).sees("  a\n\n   b|\nc");
        t.hold(false, true, false).press(Key::Tab).press(Key::Tab).sees("a\n\nb|\nc");
    }

    #[test]
    fn home_goes_to_the_words_first() {
        Test::new("a\n  bc|").press(Key::Home).sees("a\n  |bc").press(Key::Home).sees("a\n|  bc").press(Key::End).sees("a\n  bc|");
    }

    #[test]
    fn places_are_found() {
        let mut t = Test::new("ab\nüxy z|");
        assert_eq!(t.edit.place(1, 2), 6);
        assert_eq!(t.edit.line_and_column(6), (1, 2));
        assert_eq!((t.edit.place(1, 99), t.edit.place(9, 0)), (9, 9));
        t.edit.select_word(6);
        assert_eq!(t.edit.range(), 3..7);
    }
}
