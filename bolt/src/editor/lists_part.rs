//! Lists of the game, like `list scores 5, 3, 1`, below its values.

use super::panel::{Flow, with_button};
use super::*;

/// What was typed as the script needs it: `Key, Rope` becomes `"Key", "Rope"`. `texts` says if the list has words now.
fn as_written(typed: &str, texts: bool) -> String {
    let all: Vec<&str> = typed.split(',').map(|v| v.trim().trim_matches(['"', '\''])).filter(|v| !v.is_empty()).collect();
    match () {
        // An empty list does not show any more what belongs into it.
        _ if all.is_empty() => if texts { "of words".into() } else { String::new() },
        _ if !texts && !typed.contains('"') && all.iter().all(|v| v.parse::<f32>().is_ok()) => all.join(", "),
        _ => all.iter().map(|v| format!("\"{v}\"")).collect::<Vec<_>>().join(", "),
    }
}

impl Draft {
    /// The file, and the line where this list is written.
    fn list_line(&mut self, name: &str) -> Result<(PathBuf, Option<usize>), String> {
        let (path, part) = self.part(None)?;
        let found = |l: &str| l.split(|c: char| c.is_whitespace() || c == '=').filter(|w| !w.is_empty()).take(2).eq(["list", name]);
        let line = self.texts[&path].lines().enumerate().skip(part.lines[0]).take(part.lines[1] + 1 - part.lines[0]).find(|l| found(l.1));
        Ok((path, line.map(|l| l.0)))
    }

    /// Writes what is in a list at first, like `5, 3, 1`. With None the list is gone.
    pub fn list(&mut self, name: &str, values: Option<&str>) -> Result<(), String> {
        boltberry_script::check_name(name)?;
        let (path, line) = self.list_line(name)?;
        let new = values.map(|v| format!("  list {name} {}", v.trim()).trim_end().to_string());
        let (at, count) = match line {
            Some(line) => (line, 1),
            None => (self.part(None)?.1.lines[0] + 1, 0),
        };
        if new.is_none() {
            self.save_value(name, false)?;
            // The line for saving can be gone now, so look again.
            let Some(at) = self.list_line(name)?.1 else { return Ok(()) };
            return self.with(&path, |text| machine::with_lines(text, at, 1, &[]));
        }
        self.with(&path, |text| {
            let old = text.lines().nth(at).unwrap_or("");
            let space = &old[..old.len() - old.trim_start().len()];
            let new = new.map(|n| if count == 1 { format!("{space}{}", n.trim_start()) } else { n });
            machine::with_lines(text, at, count, new.as_slice())
        })
    }
}

impl Editor {
    pub(super) fn lists_part(&mut self, f: &mut Flow) {
        let saved = self.program().saved_lists.clone();
        for (i, list) in self.program().lists.clone().into_iter().enumerate() {
            let name = list.name;
            let (r, away) = f.with_cross(&mut self.ui, &name, true);
            let (r, button) = with_button(r, 22.0);
            let on = saved.contains(&i);
            if self.ui.over(button) {
                self.hint = if on { "Saved when the game is closed. Click to stop that" } else { "Click to keep it when the game is closed" }.into();
            }
            if self.ui.sign_button(button, Some(Sign::Keep), "", if on { Style::On } else { Style::Ghost }) {
                let message = if on { format!("{name} starts from the beginning each time") } else { format!("{name} is saved") };
                let name = name.clone();
                self.change("", message, move |d| d.save_value(&name, !on));
            }
            let show = |v: &f32| if list.texts { format!("\"{}\"", boltberry_script::words_of(*v)) } else { number_text(*v) };
            let now = list.first.iter().map(show).collect::<Vec<_>>().join(", ");
            if self.ui.over(r) {
                self.hint = "What is in this list at first, like: 5, 3, 1 or: Sword, Shield".into();
            }
            if let Some(typed) = self.ui.field(&format!("list {name}"), r, &now, false)
                && typed.done
                && typed.text.trim() != now
            {
                let (name, new) = (name.clone(), as_written(&typed.text, list.texts));
                self.change("", format!("list {name} {new}"), move |d| d.list(&name, Some(&new)));
            } else if now.is_empty() && self.ui.focus.as_ref() != Some(&format!("list {name}")) {
                self.ui.text("Empty list", r.at.x + 8.0, r.middle().y, SMALL, FAINT, Align::Left);
            }
            if away {
                self.change("", format!("The list {name} is gone"), move |d| d.list(&name, None));
            }
        }
    }

    /// Makes a list with this name, or with a name that is free.
    pub(super) fn new_list(&mut self, typed: &str) {
        let program = self.program();
        let taken = |n: &str| program.lists.iter().any(|l| l.name == n) || program.find(n).is_some();
        let (name, values) = typed.trim().split_once([' ', '=']).unwrap_or((typed.trim(), ""));
        let name = if name.is_empty() { (1..).map(|i| format!("list{i}")).find(|n| !taken(n)).unwrap() } else { name.to_string() };
        if taken(&name) {
            self.message = format!("\"{name}\" is already there");
            return;
        }
        let values = as_written(values.trim().trim_start_matches('='), false);
        self.later(move |e, g| {
            if e.apply(g, "", &format!("list {name}"), true, |d| d.list(&name, Some(&values))) {
                e.new_value.clear();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_words_get_their_quotes() {
        for (typed, texts, written) in [
            ("5, 3,-1", false, "5, 3, -1"),
            ("Key, long Rope", false, "\"Key\", \"long Rope\""),
            ("'Key',\"7\"", true, "\"Key\", \"7\""),
            ("7", true, "\"7\""),
            ("\"7\"", false, "\"7\""),
            (" ", true, "of words"),
            ("", false, ""),
        ] {
            assert_eq!(as_written(typed, texts), written);
        }
    }

    #[test]
    fn lists_are_written_into_the_game_part() {
        let text = "game\n  size 100 100\n  list a 5\n  save a b\n  b = 1\nberry list_of\n  x = 1\n";
        let mut d = Draft { place: PathBuf::from("g.berry"), texts: [(PathBuf::from("g.berry"), text.to_string())].into(), level: None };
        let now = |d: &Draft| {
            let text = d.texts.values().next().unwrap().clone();
            let p = Program::new(&[&text]).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
            (text, p)
        };
        d.list("a", Some("1, 2")).unwrap();
        d.list("items", Some("\"Sword\"")).unwrap();
        d.save_value("items", true).unwrap();
        let (_, p) = now(&d);
        assert_eq!(p.lists.iter().map(|l| (l.name.as_str(), l.first.len(), l.texts)).collect::<Vec<_>>(), [("items", 1, true), ("a", 2, false)]);
        assert_eq!(p.saved_lists.len(), 2);
        d.list("a", None).unwrap();
        d.save_value("b", false).unwrap();
        d.list("items", None).unwrap();
        assert_eq!(now(&d).0, "game\n  size 100 100\n  b = 1\nberry list_of\n  x = 1\n");
        assert!(d.list("two words", Some("")).is_err());
    }
}
