//! The part of the right side for menus: sliders, switches, bars, fields to write in, round corners
//! and long texts.

use super::*;
use boltberry_script::Tool;

/// A line like `slider volume 0 to 1 step 0.1`, in its pieces.
#[derive(Clone, Debug, Default, PartialEq)]
struct Control {
    value: String,
    ends: [String; 2],
    step: f32,
    hint: String,
    /// What `options` offers.
    choices: Vec<String>,
    most: f32,
}

impl Control {
    fn read(line: &str) -> Self {
        let (before, hint, after) = match line.split('"').collect::<Vec<_>>()[..] {
            [a, hint, b] => (a, hint, b),
            _ => (line, "", ""),
        };
        let words: Vec<&str> = before.split_whitespace().chain(after.split_whitespace()).collect();
        let behind = |word: &str| words.iter().position(|w| *w == word).and_then(|i| words.get(i + 1)).copied();
        let end = |i: Option<usize>| i.and_then(|i| words.get(i)).map_or(String::new(), |w| w.to_string());
        let to = words.iter().position(|w| *w == "to");
        Self {
            value: words.first().unwrap_or(&"").to_string(),
            ends: [end(to.map(|i| i - 1)), end(to.map(|i| i + 1))],
            step: behind("step").and_then(|n| n.parse().ok()).unwrap_or(0.0),
            hint: hint.into(),
            choices: line.split('"').skip(1).step_by(2).map(String::from).collect(),
            most: behind("most").and_then(|n| n.parse().ok()).unwrap_or(40.0),
        }
    }

    fn line(&self, tool: Tool) -> String {
        let mut line = self.value.clone();
        if matches!(tool, Tool::Slider | Tool::Bar) {
            line += &format!(" {} to {}", self.ends[0], self.ends[1]);
        }
        if tool == Tool::Slider && self.step > 0.0 {
            line += &format!(" step {}", number_text(self.step));
        }
        if tool == Tool::Options {
            self.choices.iter().for_each(|c| line += &format!(" \"{c}\""));
        }
        if tool == Tool::Field {
            if !self.hint.is_empty() {
                line += &format!(" \"{}\"", self.hint);
            }
            if self.most != 40.0 {
                line += &format!(" most {}", number_text(self.most));
            }
        }
        line
    }
}

/// The setting, its name here, and what it does.
fn about(tool: Tool) -> (&'static str, &'static str, &'static str) {
    match tool {
        Tool::Slider => ("slider", "Slider", "The player changes a value with it, by mouse, arrow keys or gamepad"),
        Tool::Switch => ("switch", "Switch", "Turns a value on and off: 1 and 0"),
        Tool::Bar => ("bar", "Bar", "Shows how big a value is, like health"),
        Tool::Field => ("field", "Text field", "The player writes words into it, like a name"),
        Tool::Options => ("options", "Options", "The player chooses one of a few, like easy, normal or hard. The first one is 1"),
    }
}

impl Editor {
    /// A name of a value, or words. The answer is what it is now, when somebody is ready with it.
    pub(super) fn one_word(&mut self, f: &mut Flow, id: &str, label: &str, now: &str, hint: &str) -> Option<String> {
        let r = f.named(&mut self.ui, label);
        if self.ui.over(r) {
            self.hint = hint.into();
        }
        let typed = self.ui.field(&format!("{id} {label}"), r, now, false)?;
        let new = typed.text.trim().replace('"', "");
        (typed.done && new != now).then_some(new)
    }

    pub(super) fn menu_part(&mut self, f: &mut Flow, part: &Part, kind: &KindInfo) {
        let name = kind.name.clone();
        let mut words = Vec::new();
        words.extend(kind.tool.map(|t| about(t).1.to_lowercase()));
        words.extend(kind.round.map(|_| "round".into()));
        words.extend(kind.wide.map(|_| "lines".into()));
        words.extend(kind.letters.map(|_| "letters".into()));
        if words.is_empty() || !self.section(f, Sign::Click, "Menu", true, &words.join(", ")) {
            return;
        }
        if let Some(tool) = kind.tool {
            let (setting, label, help) = about(tool);
            let line = part.setting(setting);
            let (r, gone) = f.with_cross(&mut self.ui, label, line.is_some());
            if self.ui.over(r) {
                self.hint = help.into();
            }
            if gone {
                let berry = name.clone();
                return self.change("", format!("{name} has no {} any more", label.to_lowercase()), move |d| d.put(Some(&berry), setting, None));
            }
            // A piece can have it too. Then it is changed there.
            let Some(line) = line else { return self.ui.text("From a piece", r.at.x + 8.0, r.middle().y, SMALL, FAINT, Align::Left) };
            let now = Control::read(line);
            let mut new = now.clone();
            if let Some(typed) = self.ui.field(&format!("{name} {setting}"), r, &now.value, false)
                && typed.done
            {
                new.value = typed.text.trim().into();
            }
            if matches!(tool, Tool::Slider | Tool::Bar) {
                for (i, label) in ["From", "To"].into_iter().enumerate() {
                    let help = "A number, or the name of a value";
                    if let Some(to) = self.one_word(f, &format!("{name} {setting}"), label, &now.ends[i], help) {
                        new.ends[i] = to;
                    }
                }
            }
            if tool == Tool::Slider {
                let r = f.named(&mut self.ui, "Step");
                if self.ui.over(r) {
                    self.hint = "It jumps by so much. 0 is as fine as possible".into();
                }
                if let Some(to) = self.ui.number(&format!("{name} step"), r, now.step, step_of(now.step), now.step == 0.0) {
                    new.step = to.max(0.0);
                }
            }
            if tool == Tool::Options
                && let Some(to) = self.one_word(f, &name, "Choices", &now.choices.join(", "), "At least two, with a comma between them. Then press Enter")
            {
                let all: Vec<String> = to.split(',').map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect();
                if all.len() >= 2 {
                    new.choices = all;
                }
            }
            if tool == Tool::Field {
                if let Some(to) = self.one_word(f, &name, "Hint", &now.hint, "It shows these words while nothing is in it") {
                    new.hint = to;
                }
                let r = f.named(&mut self.ui, "Letters");
                if self.ui.over(r) {
                    self.hint = "So many letters fit in at most".into();
                }
                if let Some(to) = self.ui.number(&format!("{name} most"), r, now.most, 1.0, now.most == 40.0) {
                    new.most = to.round().clamp(1.0, 1000.0);
                }
            }
            if new != now {
                self.set(Some(&name), setting, Some(new.line(tool)));
            }
        }
        if let Some(round) = kind.round {
            self.explained(f, "How round the corners are", |e, f| {
                e.one_number(f, Some(part), "Round", "round", round, 1.0, [0.0, 1e4]);
            });
        }
        if let Some(wide) = kind.wide {
            self.explained(f, "Longer words go on in the next line", |e, f| {
                e.one_number(f, Some(part), "Line length", "wide", wide, 10.0, [1.0, 1e5]);
            });
        }
        if let Some(letters) = kind.letters {
            self.explained(f, "So many letters come each second, one after the other", |e, f| {
                e.one_number(f, Some(part), "Letters", "letters", letters, 5.0, [1.0, 1e4]);
            });
        }
    }

    /// A new dialog, opened in its script.
    pub(in crate::editor) fn new_dialog(&mut self) {
        self.later(|e, g| {
            let all = e.program().dialogs.clone();
            let name = (1..).map(|n| format!("Talk{n}")).find(|n| !all.contains(n)).unwrap();
            let made = name.clone();
            if e.apply(g, "", "", true, move |d| d.new_dialog(&made)) {
                e.show_dialog(&name);
                e.message = format!("{name} is new. Start it in a script with: talk {name}");
            }
        });
    }

    /// Opens the script where this dialog is written.
    pub(in crate::editor) fn show_dialog(&mut self, name: &str) {
        let wanted = |line: &str| line.split_whitespace().take(2).eq(["dialog", name]);
        let found = self.book.texts.iter().find_map(|(path, text)| Some((path.clone(), text.lines().position(wanted)?)));
        if let Some((path, line)) = found {
            self.open_script(path, line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_are_read_and_written() {
        for (tool, line) in [
            (Tool::Slider, "volume 0 to 1"),
            (Tool::Slider, "camera.zoom -1 to top step 0.5"),
            (Tool::Bar, "health 0 to most"),
            (Tool::Switch, "sound"),
            (Tool::Field, "name \"Your to name\" most 12"),
            (Tool::Field, "name"),
            (Tool::Options, "hard \"Easy\" \"Very to hard\""),
        ] {
            assert_eq!(Control::read(line).line(tool), line);
        }
    }
}
