//! Writes clips the way they stand in a script, for the editor.

use crate::Clip;
use crate::patch::tidy;
use crate::read::{At, Token, clip_from, tokens};

impl Clip {
    /// Reads what stands behind the word `clip`, like `"run" 4 to 9 speed 12`.
    pub fn from_text(text: &str) -> Option<Self> {
        let at = At::default();
        match &tokens(at, text).ok()?[..] {
            [Token::Text(name), rest @ ..] => clip_from(at, name, rest).ok(),
            _ => None,
        }
    }

    /// The same way back. Three or more frames in a row become `4 to 9`.
    pub fn text(&self) -> String {
        let mut words = Vec::new();
        let mut rest = &self.frames[..];
        while let [first, more @ ..] = rest {
            let up = |step: i64| more.iter().zip(1..).take_while(|(f, i)| **f as i64 == *first as i64 + i * step).count();
            let far = up(1).max(up(-1));
            if far >= 2 {
                words.push(format!("{first} to {}", more[far - 1]));
                rest = &more[far..];
            } else {
                words.push(first.to_string());
                rest = more;
            }
        }
        format!("\"{}\" {} speed {}", self.name, words.join(" "), tidy(self.speed))
    }

    /// Says why this can not be the name of a clip.
    pub fn check_name(name: &str) -> Result<(), String> {
        if name.trim().is_empty() {
            return Err("A clip needs a name".into());
        }
        if name.contains(['"', '\n', '\r', '{', '}']) {
            return Err("The name of a clip can not have \" or { } inside".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Program, parts};

    #[test]
    fn clips_are_written_and_read_the_same() {
        let all: [(&[u32], &str); 8] = [
            (&[4, 5, 6, 7, 8, 9], "4 to 9"),
            (&[3, 4, 4, 5], "3 4 4 5"),
            (&[0], "0"),
            (&[5, 4, 3, 2], "5 to 2"),
            (&[0, 1, 2, 3, 2, 1, 0], "0 to 3 2 to 0"),
            (&[2, 2, 2, 3, 4], "2 2 2 to 4"),
            (&[7, 8, 1, 0], "7 8 1 0"),
            (&[0, 1, 2, 5, 6, 7], "0 to 2 5 to 7"),
        ];
        for (frames, text) in all {
            for speed in [12.0, 0.5] {
                let clip = Clip { name: "a # b".into(), frames: frames.into(), speed };
                assert_eq!(clip.text(), format!("\"a # b\" {text} speed {speed}"));
                assert_eq!(Clip::from_text(&clip.text()), Some(clip));
            }
        }
        for wrong in ["", "\"a\"", "a 1", "\"a\" x", "\"a"] {
            assert_eq!(Clip::from_text(wrong), None, "{wrong}");
        }
    }

    /// Many settings with the same name: only the right line changes.
    #[test]
    fn one_clip_of_many_is_changed() {
        let text = "berry A\n  picture \"a.png\"\n  frames 4 2\n  clip \"run\" 0 to 3 speed 9 # fast\n  clip \"stand\" 5\n  speed = 1\n";
        let part = |text: &str| parts(text).unwrap().remove(0);
        let new = part(text).change_setting(text, "clip", "\"run\" 0 to 3 speed 9", "\"run\" 1 speed 9");
        assert_eq!(new, text.replace("0 to 3", "1").replace(" # fast", "  # fast"));
        let more = part(&new).add_setting(&new, "clip", "\"jump\" 6 7 speed 10");
        assert_eq!(more, new.replace("\"stand\" 5\n", "\"stand\" 5\n  clip \"jump\" 6 7 speed 10\n"));
        let less = part(&more).drop_settings(&more, "clip", |s| s.starts_with("\"stand\""));
        let clips = &Program::new(&[&less]).unwrap_or_else(|e| panic!("{}", e.message)).kinds[0].clips;
        assert_eq!(clips.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["run", "jump"]);
    }
}
