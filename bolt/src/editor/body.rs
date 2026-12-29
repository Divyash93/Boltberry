//! Changes that need more than one line of a script: what a berry is for others, its shape,
//! and what a game saves. Each one leaves no line behind that would be a mistake.

use super::draft::Draft;
use super::ready::Ready;
use boltberry_script::Body;

type Done = Result<(), String>;

/// With what a berry touches, as the script says it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    /// Chosen by the engine.
    Auto,
    Circle(f32),
    /// Width and height.
    Box([f32; 2]),
    Capsule([f32; 2]),
    /// Free corners. They are written in the script.
    Free,
}

const BODIES: [(&str, Body); 3] = [("solid", Body::Solid), ("platform", Body::Platform), ("physics", Body::Physics)];

fn text_of(n: f32) -> String {
    super::ui::number_text(n)
}

impl Draft {
    /// Like `setting`, but never touches a value with the same name, like `gravity = 5`.
    pub fn put(&mut self, part: Option<&str>, name: &str, to: Option<&str>) -> Done {
        let own = self.find(part).is_some_and(|(_, p)| p.values.iter().any(|v| v.0 == name));
        match to {
            Some(_) if own => Err(format!("There is already a value called \"{name}\". Give it another name first")),
            None if own => Ok(()),
            _ => self.setting(part, name, to),
        }
    }

    fn says(&self, berry: &str, name: &str) -> Option<String> {
        self.find(Some(berry))?.1.setting(name).map(String::from)
    }

    fn body_of(&self, berry: &str) -> Body {
        BODIES.iter().find(|b| self.says(berry, b.0).is_some()).map_or(Body::None, |b| b.1)
    }

    /// Makes it solid, falling and so on. `size` is how big it looks, for texts, which need a box.
    pub fn body(&mut self, berry: &str, to: Body, size: [f32; 2]) -> Done {
        if to == Body::None {
            self.not_from_piece(berry, &BODIES.map(|b| b.0))?;
        }
        let gone: &[&str] = match to {
            Body::None => &["bounce", "friction", "weight", "gravity", "turns", "swims", "motor", "power", "ignore"],
            Body::Solid | Body::Platform => &["weight", "gravity", "turns", "swims", "motor", "power"],
            Body::Physics => &[],
        };
        for name in BODIES.iter().filter(|b| b.1 != to).map(|b| b.0).chain(gone.iter().copied()) {
            self.put(Some(berry), name, None)?;
        }
        if let Some((name, _)) = BODIES.iter().find(|b| b.1 == to)
            && self.says(berry, name).is_none()
        {
            self.put(Some(berry), name, Some(""))?;
        }
        if to == Body::Platform {
            // Always a box. A capsule becomes one of the same size.
            self.put(Some(berry), "reach", None)?;
            if let Some(size) = self.says(berry, "capsule") {
                self.put(Some(berry), "capsule", None)?;
                self.put(Some(berry), "box", Some(&size))?;
            }
        }
        self.fit_text(berry, size)
    }

    /// A text with a body needs a box, because its words can change.
    pub fn fit_text(&mut self, berry: &str, size: [f32; 2]) -> Done {
        let shaped = ["reach", "box", "capsule", "shape"].iter().any(|s| self.says(berry, s).is_some());
        if self.says(berry, "text").is_some() && self.body_of(berry) != Body::None && !shaped {
            self.form(berry, Form::Box(size), size)?;
        }
        Ok(())
    }

    pub fn form(&mut self, berry: &str, to: Form, size: [f32; 2]) -> Done {
        let two = |[w, h]: [f32; 2]| format!("{} {}", text_of(w), text_of(h));
        if to == Form::Auto {
            self.not_from_piece(berry, &["reach", "box", "capsule", "shape"])?;
        }
        let new = match to {
            Form::Free => return Ok(()),
            Form::Auto => None,
            Form::Circle(r) => Some(("reach", text_of(r))),
            Form::Box(size) => Some(("box", two(size))),
            Form::Capsule(size) => Some(("capsule", two(size))),
        };
        for name in ["reach", "box", "capsule", "shape"] {
            if new.as_ref().is_none_or(|n| n.0 != name) {
                self.put(Some(berry), name, None)?;
            }
        }
        match new {
            Some((name, to)) => self.put(Some(berry), name, Some(&to)),
            None => self.fit_text(berry, size),
        }
    }

    /// The values that the game saves.
    pub fn saved(&self) -> Vec<String> {
        let Some((_, game)) = self.find(None) else { return Vec::new() };
        let lines = game.settings.iter().filter(|s| s.0 == "save");
        lines.flat_map(|s| s.1.split_whitespace().map(String::from)).collect()
    }

    /// Saves a value of the game, or stops doing that.
    pub fn save_value(&mut self, name: &str, on: bool) -> Done {
        let mut all = self.saved();
        if all.iter().any(|n| n == name) == on {
            return Ok(());
        }
        all.retain(|n| n != name);
        if on {
            all.push(name.into());
        }
        // There can be more than one such line. All become one.
        let lines = self.find(None).map_or(0, |p| p.1.settings.iter().filter(|s| s.0 == "save").count());
        if lines > 1 || all.is_empty() {
            self.put(None, "save", None)?;
        }
        if all.is_empty() { Ok(()) } else { self.put(None, "save", Some(&all.join(" "))) }
    }

    /// Takes a value out, also out of the saved ones.
    pub fn remove_value(&mut self, part: Option<&str>, name: &str) -> Done {
        if part.is_none() {
            self.save_value(name, false)?;
        }
        self.value(part, name, None)
    }

    /// Takes a berry out, and the camera away from it.
    pub fn delete_berry(&mut self, name: &str) -> Done {
        if self.find(None).is_some_and(|p| p.1.setting("camera") == Some(name)) {
            self.put(None, "camera", None)?;
        }
        self.remove_berry(name)
    }

    /// Adds something ready made, and the body it needs.
    pub fn give(&mut self, berry: &str, ready: &Ready, other: &str, size: [f32; 2]) -> Done {
        if let Some(body) = ready.body {
            self.body(berry, body, size)?;
        }
        // Something solid stays where it is and can not look for a way.
        if ready.setting == Some("chase") && matches!(self.body_of(berry), Body::Solid | Body::Platform) {
            self.body(berry, Body::None, size)?;
        }
        self.add_ready(berry, ready, other)
    }
}

#[cfg(test)]
mod tests {
    use super::super::ready;
    use super::*;
    use boltberry_script::{KindInfo, Program};
    use std::path::PathBuf;

    const SIZE: [f32; 2] = [90.0, 20.0];

    fn draft(text: &str) -> Draft {
        Draft { place: "a.berry".into(), texts: [(PathBuf::from("a.berry"), text.to_string())].into(), level: None }
    }

    fn text(d: &Draft) -> &str {
        d.texts.values().next().unwrap()
    }

    fn kind(d: &Draft) -> KindInfo {
        let program = Program::new(&[text(d)]).unwrap_or_else(|e| panic!("{}\n{}", e.message, text(d)));
        program.kinds.iter().find(|k| k.name == "A").unwrap().clone()
    }

    #[test]
    fn every_body_and_shape_can_become_every_other() {
        let bodies = [Body::None, Body::Solid, Body::Platform, Body::Physics];
        let forms = [Form::Auto, Form::Circle(9.0), Form::Box([8.0, 6.0]), Form::Capsule([4.0, 10.0])];
        for looks in ["picture ball", "picture square", "text \"Hi\""] {
            for (from, form) in bodies.into_iter().flat_map(|b| forms.map(|f| (b, f))) {
                for to in bodies {
                    let mut d = draft(&format!("game\n\nberry A\n  {looks}\n  size 30\n"));
                    d.form("A", form, SIZE).unwrap();
                    d.body("A", from, SIZE).unwrap();
                    assert_eq!(kind(&d).body, from);
                    if from == Body::Physics {
                        d.put(Some("A"), "weight", Some("2")).unwrap();
                        d.put(Some("A"), "gravity", Some("0.5")).unwrap();
                    }
                    if from != Body::None {
                        d.put(Some("A"), "bounce", Some("0.5")).unwrap();
                    }
                    kind(&d);
                    d.body("A", to, SIZE).unwrap();
                    assert_eq!(kind(&d).body, to);
                    for form in forms {
                        if to == Body::Platform && matches!(form, Form::Circle(_) | Form::Capsule(_)) {
                            continue; // The panel does not offer these.
                        }
                        d.form("A", form, SIZE).unwrap();
                        let kind = kind(&d);
                        assert_eq!(kind.capsule, matches!(form, Form::Capsule(_)));
                        assert_eq!(kind.reach_given, matches!(form, Form::Circle(_)));
                    }
                }
            }
        }
    }

    #[test]
    fn a_body_leaves_nothing_behind() {
        let first = "berry A\n  size 30\n\n  every frame\n    x += 1\n";
        let mut d = draft(first);
        d.body("A", Body::Physics, SIZE).unwrap();
        assert_eq!(text(&d), first.replace("30\n", "30\n  physics\n"));
        d.put(Some("A"), "weight", Some("3")).unwrap();
        d.form("A", Form::Capsule([20.0, 30.5]), SIZE).unwrap();
        assert_eq!(text(&d), first.replace("30\n", "30\n  physics\n  weight 3\n  capsule 20 30.5\n"));
        d.body("A", Body::Platform, SIZE).unwrap();
        assert_eq!(text(&d), first.replace("30\n", "30\n  platform\n  box 20 30.5\n"));
        d.form("A", Form::Auto, SIZE).unwrap();
        d.body("A", Body::None, SIZE).unwrap();
        assert_eq!(text(&d), first);
    }

    #[test]
    fn things_that_turn_and_free_shapes_can_change_too() {
        let first = "berry A\n  size 30\n";
        let mut d = draft(first);
        d.body("A", Body::Physics, SIZE).unwrap();
        for (name, to) in [("turns", ""), ("shape", "-20 -20, 20 -20, 0 30"), ("ignore", "A")] {
            d.put(Some("A"), name, Some(to)).unwrap();
        }
        assert!(kind(&d).turns && kind(&d).corners.len() == 1);
        d.form("A", Form::Box([20.0, 30.0]), SIZE).unwrap();
        assert!(kind(&d).corners.is_empty());
        d.body("A", Body::Solid, SIZE).unwrap();
        assert!(!text(&d).contains("turns"));
        d.form("A", Form::Auto, SIZE).unwrap();
        d.body("A", Body::None, SIZE).unwrap();
        assert_eq!(text(&d), first);
    }

    #[test]
    fn own_values_with_the_name_of_a_setting_stay() {
        let first = "berry A\n  weight = 5\n";
        let mut d = draft(first);
        assert!(d.put(Some("A"), "weight", Some("2")).unwrap_err().contains("already a value"));
        d.body("A", Body::Solid, SIZE).unwrap();
        d.body("A", Body::None, SIZE).unwrap();
        assert_eq!(text(&d), first);
    }

    #[test]
    fn values_are_saved_and_forgotten() {
        let first = "game\n  best = 0\n  coins = 0\n\nberry A\n";
        let mut d = draft(first);
        d.save_value("best", true).unwrap();
        d.save_value("coins", true).unwrap();
        d.save_value("coins", true).unwrap();
        kind(&d);
        assert_eq!(d.saved(), ["best", "coins"]);
        assert!(text(&d).contains("  save best coins\n"));
        d.remove_value(None, "best").unwrap();
        kind(&d);
        assert!(text(&d).contains("  save coins\n") && !text(&d).contains("best"));
        d.save_value("coins", false).unwrap();
        assert_eq!(text(&d), first.replace("  best = 0\n", ""));
        // Written by hand in two lines.
        let mut d = draft("game\n  a = 0\n  b = 0\n  save a\n  save b\n");
        d.save_value("a", false).unwrap();
        assert_eq!(text(&d), "game\n  save b\n  a = 0\n  b = 0\n");
        assert!(Program::new(&[text(&d)]).is_ok());
    }

    #[test]
    fn a_deleted_berry_is_not_followed_any_more() {
        let mut d = draft("game\n  camera A\n\nberry A\n\nberry B\n");
        d.delete_berry("B").unwrap();
        assert!(text(&d).contains("camera A"));
        d.delete_berry("A").unwrap();
        assert!(!text(&d).contains("camera"));
        assert!(Program::new(&[text(&d)]).is_ok());
    }

    #[test]
    fn everything_ready_made_works_on_every_berry() {
        for looks in ["picture ball", "picture square", "text \"Hi\"", "picture square\n  solid\n  bounce 1", "platform", "capsule 5 9\n  physics"] {
            for (_, ready) in ready::all(true) {
                let mut d = draft(&format!("game\n\nlevel One\n\nberry A\n  {looks}\n\nberry Coin\n  size 20\n"));
                // Twice must work as well.
                for _ in 0..2 {
                    d.give("A", ready, "Coin", SIZE).unwrap();
                    kind(&d);
                }
            }
        }
        assert!(ready::all(false).iter().all(|r| !r.1.levels), "only for games with levels");
        // A game without a game part, and with values that are there already.
        let mut d = draft("berry A\n  speed = 7\n");
        let walk = ready::all(false).into_iter().find(|r| r.1.name == "Walk and jump").unwrap().1;
        d.give("A", walk, "", SIZE).unwrap();
        assert_eq!(kind(&d).body, Body::Physics);
        assert!(text(&d).contains("speed = 7") && text(&d).contains("jump = "));
    }
}
