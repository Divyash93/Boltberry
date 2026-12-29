//! Animations made of keys: a value is this much at this time, like `track "open" angle 0 at 0, 90 at 0.5 bounce`.

use crate::patch::tidy;
use crate::read::{At, Reader, Token, tokens};
use crate::{Clip, Error, Glide};

/// One value at one time, and how it gets there from the key before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub value: f32,
    /// In seconds.
    pub at: f32,
    pub how: Glide,
}

/// How one value of a berry moves in one animation. All tracks and the clip with the same name play together.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub name: String,
    pub value: String,
    /// Sorted by time, and never empty.
    pub keys: Vec<Key>,
}

/// A value that tracks move. They add to it, so scripts can change it at the same time.
#[derive(Clone, Debug, PartialEq)]
pub struct Tracked {
    pub column: usize,
    /// The column that remembers how much of it is from the track.
    pub moved: usize,
    /// How much that is while no track moves it.
    pub usual: f32,
    /// For every animation of the kind the place in its tracks.
    pub tracks: Vec<Option<usize>>,
}

/// The ways from key to key, and their words.
pub const WAYS: [(Glide, &str); 7] = [
    (Glide::Soft, "soft"),
    (Glide::Straight, "straight"),
    (Glide::Faster, "faster"),
    (Glide::Slower, "slower"),
    (Glide::Bounce, "bounce"),
    (Glide::Spring, "spring"),
    (Glide::Jump, "jump"),
];

impl Glide {
    pub fn word(self) -> &'static str {
        WAYS.iter().find(|w| w.0 == self).expect("all are there").1
    }
}

/// Values that stand for where a berry is and how it is turned. Their tracks begin at 0, wherever it is.
pub fn begins_at_0(value: &str) -> bool {
    ["x", "y", "angle"].contains(&value)
}

impl Track {
    /// Reads what stands behind the word `track`, like `"open" angle 0 at 0, 90 at 0.5`.
    pub fn from_text(text: &str) -> Option<Self> {
        let at = At::default();
        match &tokens(at, text).ok()?[..] {
            [Token::Text(name), rest @ ..] => track_from(at, name, rest).ok(),
            _ => None,
        }
    }

    pub fn text(&self) -> String {
        let key = |k: &Key| {
            let how = if k.how == Glide::Soft { String::new() } else { format!(" {}", k.how.word()) };
            format!("{} at {}{how}", tidy(k.value), tidy(k.at))
        };
        format!("\"{}\" {} {}", self.name, self.value, self.keys.iter().map(key).collect::<Vec<_>>().join(", "))
    }

    /// The time of its last key.
    pub fn length(&self) -> f32 {
        self.keys.last().map_or(0.0, |k| k.at)
    }

    /// Puts a key there. One at the same time goes away.
    pub fn put(&mut self, key: Key) {
        self.keys.retain(|k| (k.at - key.at).abs() > 0.0005);
        let to = self.keys.iter().position(|k| k.at > key.at).unwrap_or(self.keys.len());
        self.keys.insert(to, key);
    }
}

pub(crate) fn track_from(at: At, name: &str, tokens: &[Token]) -> Result<Track, Error> {
    Clip::check_name(name).map_err(|message| Error { at, message })?;
    let mut r = Reader { at, tokens };
    let value = r.any_name("which value moves, like: track \"open\" angle 0 at 0, 90 at 0.5")?;
    let wrong = || Error { at, message: format!("Write how much it is at which second, like: track \"{name}\" {value} 0 at 0, 90 at 0.5") };
    let mut track = Track { name: name.into(), value: value.clone(), keys: Vec::new() };
    loop {
        let minus = r.sign("-");
        let Some(Token::Number(n)) = r.tokens.first() else { return Err(wrong()) };
        let n = if minus { -n } else { *n };
        r.tokens = &r.tokens[1..];
        if !r.word("at") {
            return Err(wrong());
        }
        let Some(Token::Number(time)) = r.tokens.first() else { return Err(wrong()) };
        r.tokens = &r.tokens[1..];
        let how = WAYS.iter().find(|w| r.word(w.1)).map_or(Glide::Soft, |w| w.0);
        if track.keys.last().is_some_and(|k| k.at >= *time) {
            return Err(Error { at, message: format!("The times must go up. {} comes after {}", tidy(*time), tidy(track.length())) });
        }
        track.keys.push(Key { value: n, at: *time, how });
        if r.tokens.is_empty() {
            return Ok(track);
        }
        if !r.sign(",") {
            return Err(wrong());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Program;

    fn error(lines: &str) -> String {
        Program::new(&[format!("berry A\n  size 10\n{lines}")]).err().expect("a mistake").message
    }

    #[test]
    fn tracks_are_written_and_read_the_same() {
        for text in ["\"open\" angle 0 at 0, 90 at 0.5 bounce, 0 at 1.25", "\"a b\" opacity 1 at 0.2 jump", "\"x\" y -3.5 at 0, 4 at 2 faster, 1 at 3 slower"] {
            assert_eq!(Track::from_text(text).unwrap().text(), text);
        }
        for wrong in ["\"a\" x", "\"a\" x 1", "\"a\" x 1 at", "\"a\" x 1 at 0 2 at 1", "\"a\" x 1 at 1, 2 at 1", "\"a\" x 1 at 0,", "x 1 at 0"] {
            assert_eq!(Track::from_text(wrong), None, "{wrong}");
        }
        let mut t = Track::from_text("\"a\" x 1 at 0, 2 at 1").unwrap();
        t.put(Key { value: 5.0, at: 0.5, how: Glide::Soft });
        t.put(Key { value: 7.0, at: 1.0, how: Glide::Jump });
        assert_eq!(t.text(), "\"a\" x 1 at 0, 5 at 0.5, 7 at 1 jump");
    }

    #[test]
    fn a_berry_gets_the_values_that_its_tracks_move() {
        let text = "berry A\n  color 10 20 30\n  track \"idle\" y 0 at 0, 9 at 1\n  track \"idle\" shear 0 at 0, 20 at 1\n  track \"gone\" opacity 1 at 0, 0 at 1\n  track \"gone\" red 255 at 1\n  track \"gone\" power 3 at 1\n  power = 2\n  start\n    animate \"gone\" once\n    animate \"idle\" stay\n    stop animation\n";
        let program = Program::new(&[text]).unwrap_or_else(|e| panic!("{}", e.message));
        let kind = &program.kinds[0];
        assert_eq!(kind.animations(), ["idle", "gone"]);
        assert!(kind.stretch().is_some());
        let tint = kind.tint().unwrap();
        assert_eq!(kind.columns[tint + 1].1, 10.0);
        let usual: Vec<f32> = kind.tracked.iter().map(|t| t.usual).collect();
        assert_eq!(usual, [0.0, 0.0, 1.0, 10.0, 2.0]);
        assert_eq!(kind.tracked[2].tracks, [None, Some(2)]);
    }

    #[test]
    fn mistakes_in_tracks_are_explained() {
        assert!(error("  track \"a\" opacty 1 at 0\n").contains("opacity"));
        assert!(error("  track \"a\" x 1 at 0\n  track \"a\" x 2 at 0\n").contains("two tracks"));
        assert!(error("  track \"run\" x 1 at 0\n  start\n    animate \"rum\"\n").contains("Did you mean \"run\""));
        assert!(error("  track \"a\" x 1 at 0\n  autoplay \"b\"\n").contains("\"b\""));
        assert!(error("  autoplay off\n").contains("no animation"));
    }
}
