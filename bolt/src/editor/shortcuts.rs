//! The keys of the editor that everyone can choose for themselves. They are kept in `editor.txt`.

use super::cursor::Held;
use boltberry::{Engine, Key, Press};

/// What a key can do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    Find,
    Play,
    Undo,
    Redo,
    Save,
    Build,
    Settings,
    Sides,
    Full,
    Choose,
    Move,
    Turn,
    Size,
    Slant,
    Paint,
    Grid,
    Snap,
    Look,
    Copy,
    All,
    Group,
}

use Does::*;

/// Which one, its word in the file, the usual key, what it does, and if it works on every page.
pub const ALL_KEYS: [(Does, &str, &str, &str, bool); 21] = [
    (Find, "find", "Ctrl+K", "Search everything", true),
    (Play, "play", "F5", "Play, and stop", true),
    (Undo, "undo", "Ctrl+Z", "Undo", true),
    (Redo, "redo", "Ctrl+Y", "Do it again", true),
    (Save, "save", "Ctrl+S", "Save now. It also saves by itself", true),
    (Build, "build", "Ctrl+B", "Build the finished game", true),
    (Settings, "settings", "Ctrl+,", "These settings", true),
    (Sides, "sides", "Tab", "Hide or show the sides", true),
    (Full, "full", "F11", "The whole screen", true),
    (Choose, "choose", "Q", "Choose", false),
    (Move, "move", "W", "Move", false),
    (Turn, "turn", "E", "Turn", false),
    (Size, "size", "R", "Scale", false),
    (Slant, "shear", "Y", "Shear", false),
    (Paint, "paint", "T", "Paint tiles", false),
    (Grid, "grid", "G", "Show or hide the grid", false),
    (Snap, "snap", "Shift+G", "Line up: off, 10, 20 or 50", false),
    (Look, "look", "F", "Look at the chosen one", false),
    (Copy, "copy", "Ctrl+D", "Copy", false),
    (All, "all", "Ctrl+A", "Choose all", false),
    (Group, "group", "Ctrl+G", "Put the chosen berries into a group", false),
];

/// Keys without a letter that can be chosen.
const NAMED: [(&str, Key); 16] = [
    ("F1", Key::F1), ("F2", Key::F2), ("F3", Key::F3), ("F4", Key::F4), ("F5", Key::F5), ("F6", Key::F6), ("F7", Key::F7), ("F8", Key::F8),
    ("F9", Key::F9), ("F10", Key::F10), ("F11", Key::F11), ("F12", Key::F12),
    ("Tab", Key::Tab), ("Insert", Key::Insert), ("PageUp", Key::PageUp), ("PageDown", Key::PageDown),
];

/// A key with what is held at the same time, written like `Ctrl+Shift+G`.
fn word(press: &Press, held: Held) -> Option<String> {
    let name = match NAMED.iter().find(|n| Some(n.1) == press.key) {
        Some(name) => name.0.to_string(),
        None => press.letter.filter(|c| !c.is_whitespace() && !c.is_control() && *c != '+')?.to_uppercase().collect(),
    };
    // AltGr counts as Ctrl and Alt together, and writes letters like @.
    let ctrl = held.ctrl && !held.alt;
    (!held.alt).then(|| format!("{}{}{name}", if ctrl { "Ctrl+" } else { "" }, if held.shift { "Shift+" } else { "" }))
}

/// Only the keys that are not the usual ones.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shortcuts(Vec<(Does, String)>);

fn usual(what: Does) -> &'static str {
    ALL_KEYS.iter().find(|k| k.0 == what).expect("all are in there").2
}

impl Shortcuts {
    pub fn word(&self, what: Does) -> &str {
        self.0.iter().find(|k| k.0 == what).map_or(usual(what), |k| &k.1)
    }

    pub fn is_own(&self, what: Does) -> bool {
        self.0.iter().any(|k| k.0 == what)
    }

    /// None is the usual one again.
    pub fn set(&mut self, what: Does, key: Option<String>) {
        self.0.retain(|k| k.0 != what);
        if let Some(key) = key.filter(|k| k != usual(what)) {
            self.0.push((what, key));
        }
    }

    pub fn all_usual(&mut self) {
        self.0.clear();
    }

    pub fn any_own(&self) -> bool {
        !self.0.is_empty()
    }

    /// Something else with the same key. Of both, only the first one in the list works.
    pub fn same(&self, what: Does) -> Option<&'static str> {
        ALL_KEYS.iter().find(|k| k.0 != what && self.word(k.0) == self.word(what)).map(|k| k.3)
    }

    /// What this key does.
    pub fn of(&self, press: &Press, held: Held) -> Option<Does> {
        let word = word(press, held)?;
        ALL_KEYS.iter().map(|k| k.0).find(|k| self.word(*k) == word)
    }

    /// Was it asked for in this frame? Holding the key repeats it, but not for what goes on and off.
    pub fn asked(&self, engine: &Engine, held: Held, what: Does) -> bool {
        let repeats = matches!(what, Undo | Redo);
        engine.presses().iter().any(|p| self.of(p, held) == Some(what) && (repeats || p.key.is_none_or(|k| engine.key_pressed(k))))
    }

    /// Do the keys of this frame do nothing?
    pub fn of_none(&self, engine: &Engine, held: Held) -> bool {
        engine.presses().iter().all(|p| self.of(p, held).is_none())
    }

    /// The key that was pressed for this, or why it can not be that one. None if it was only Shift or so.
    pub fn choose(what: Does, press: &Press, held: Held) -> Option<Result<String, String>> {
        let word = word(press, held)?;
        let everywhere = ALL_KEYS.iter().any(|k| k.0 == what && k.4);
        let writes = !held.ctrl && !NAMED.iter().any(|n| Some(n.1) == press.key);
        Some(match word.as_str() {
            "F3" | "F6" | "F7" => Err(format!("{word} is for looking into a game while it runs")),
            "Ctrl+C" | "Ctrl+V" | "Ctrl+X" => Err(format!("{word} is for copying words")),
            "Tab" | "Shift+Tab" | "PageUp" | "PageDown" if everywhere && what != Sides => Err(format!("{word} is for writing scripts")),
            _ if everywhere && writes => Err("This works while you write too, so it needs Ctrl or a key like F8".into()),
            _ => Ok(word),
        })
    }

    /// The lines for the file.
    pub fn text(&self) -> String {
        self.0.iter().map(|(what, key)| format!("key {} {key}\n", ALL_KEYS.iter().find(|k| k.0 == *what).expect("all are in there").1)).collect()
    }

    /// Understands what stands behind `key` in a line.
    pub fn read(&mut self, rest: &str) {
        if let Some((name, key)) = rest.split_once(' ')
            && let Some(known) = ALL_KEYS.iter().find(|k| k.1 == name)
            && !key.trim().is_empty()
        {
            self.set(known.0, Some(key.trim().into()));
        }
    }

    /// Help texts name the usual keys. This puts the own ones in their place.
    /// `letters`: also single letters in brackets, like (G).
    pub fn tell(&self, text: &str, letters: bool) -> String {
        if self.0.is_empty() {
            return text.into();
        }
        let part = |c: char| c.is_alphanumeric() || c == '+';
        let (mut out, mut rest) = (String::new(), text);
        while let Some(first) = rest.chars().next() {
            let mut end = rest.find(|c| !part(c)).unwrap_or(rest.len());
            if end == 0 {
                out.push(first);
                rest = &rest[first.len_utf8()..];
                continue;
            }
            if rest[..end].ends_with('+') {
                end += rest[end..].chars().next().map_or(0, char::len_utf8);
            }
            let name = &rest[..end];
            // One letter alone can also be a word.
            let sure = name.len() > 1 || letters && (text == name || out.ends_with('(') && rest[end..].starts_with(')'));
            let own = self.0.iter().find(|k| sure && name != "Tab" && usual(k.0) == name);
            out += own.map_or(name, |k| &k.1);
            rest = &rest[end..];
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, letter: Option<char>) -> Press {
        Press { key: Some(key), letter, text: String::new() }
    }

    const NONE: Held = Held { ctrl: false, shift: false, alt: false };
    const CTRL: Held = Held { ctrl: true, ..NONE };

    #[test]
    fn keys_are_chosen_kept_and_found() {
        let mut keys = Shortcuts::default();
        let (u, w) = (press(Key::KeyU, Some('u')), press(Key::KeyW, Some('w')));
        assert_eq!((keys.of(&w, NONE), keys.of(&u, CTRL)), (Some(Move), None));
        keys.set(Undo, Some("Ctrl+U".into()));
        keys.set(Move, Some("U".into()));
        assert_eq!((keys.of(&w, NONE), keys.of(&u, CTRL), keys.of(&u, NONE)), (None, Some(Undo), Some(Move)));
        assert_eq!(keys.of(&press(Key::KeyZ, Some('z')), CTRL), None, "the usual one is free now");
        assert_eq!(keys.of(&press(Key::KeyG, Some('g')), Held { shift: true, ..NONE }), Some(Snap));

        let mut again = Shortcuts::default();
        keys.text().lines().for_each(|l| again.read(l.strip_prefix("key ").unwrap()));
        assert_eq!(again, keys);
        again.read("nonsense X");
        assert_eq!(again, keys);
        keys.set(Move, None);
        assert!(!keys.is_own(Move) && keys.is_own(Undo));
    }

    #[test]
    fn the_same_key_twice_is_noticed() {
        let mut keys = Shortcuts::default();
        assert!(ALL_KEYS.iter().all(|k| keys.same(k.0).is_none()), "not among the usual ones");
        keys.set(Turn, Some("W".into()));
        assert_eq!((keys.same(Turn), keys.same(Move)), (Some("Move"), Some("Turn")));
    }

    #[test]
    fn some_keys_can_not_be_taken() {
        let choose = |what, key, letter, held| Shortcuts::choose(what, &press(key, letter), held);
        assert!(choose(Undo, Key::KeyU, Some('u'), NONE).unwrap().is_err(), "it would be written into scripts");
        assert_eq!(choose(Move, Key::KeyU, Some('u'), NONE), Some(Ok("U".into())));
        assert_eq!(choose(Undo, Key::F8, None, NONE), Some(Ok("F8".into())));
        assert!(choose(Undo, Key::KeyC, Some('c'), CTRL).unwrap().is_err());
        assert_eq!(choose(Undo, Key::ShiftLeft, None, NONE), None);
    }

    #[test]
    fn help_texts_follow() {
        let mut keys = Shortcuts::default();
        keys.set(Undo, Some("Ctrl+U".into()));
        keys.set(Move, Some("X".into()));
        keys.set(Settings, Some("F8".into()));
        assert_eq!(keys.tell("It is gone. Ctrl+Z brings it back", false), "It is gone. Ctrl+U brings it back");
        assert_eq!(keys.tell("Move (W): drag. W is a letter (Ctrl+,)", true), "Move (X): drag. W is a letter (F8)");
        assert_eq!(keys.tell("W", true), "X");
    }
}
