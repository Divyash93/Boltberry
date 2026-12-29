//! Pieces: settings, values and blocks that several berries share.

use super::panel::{Flow, ROW};
use super::*;
use boltberry_script::KindInfo;

type Done = Result<(), String>;

impl Draft {
    pub fn use_piece(&mut self, berry: &str, piece: &str) -> Done {
        let (path, part) = self.part(Some(berry))?;
        self.with(&path, |text| part.add_setting(text, "use", piece))
    }

    pub fn drop_piece(&mut self, berry: &str, piece: &str) -> Done {
        let (path, part) = self.part(Some(berry))?;
        self.with(&path, |text| part.drop_settings(text, "use", |p| p == piece))
    }

    /// Takes a piece out, and out of everything that uses it.
    pub fn delete_piece(&mut self, piece: &str) -> Done {
        let users = |(_, text): (&PathBuf, &String)| parts(text).unwrap_or_default();
        let users: Vec<String> = self.texts.iter().flat_map(users).filter(|p| p.uses().contains(&piece)).filter_map(|p| p.name).collect();
        for user in users {
            self.drop_piece(&user, piece)?;
        }
        self.remove_berry(piece)
    }

    pub fn new_piece(&mut self, name: &str) -> Done {
        self.new_part("piece", name, "")
    }

    /// Everything that this berry has and does goes into a new piece, and the berry uses it.
    pub fn make_piece(&mut self, berry: &str, name: &str) -> Done {
        let (path, part) = self.part(Some(berry))?;
        let text = self.texts[&path].replace("\r\n", "\n");
        // Without its first line. Names in it still mean the berry.
        let own = part.block(&text);
        let head = own.lines().position(|l| !l.trim_start().trim_start_matches('\u{feff}').starts_with('#')).unwrap_or(0);
        let lines: String = own.lines().skip(head + 1).map(|l| format!("{l}\n")).collect();
        self.new_part("piece", name, &lines)?;
        let above: String = own.lines().take(head + 1).map(|l| format!("{l}\n")).collect();
        self.with(&path, |all| part.replace(all, &format!("{above}  use {name}")))
    }

    /// The piece that gives a berry one of these settings.
    pub fn piece_with(&self, part: &Part, names: &[&str]) -> Option<String> {
        self.given(part).into_iter().find(|p| names.iter().any(|n| p.setting(n).is_some())).and_then(|p| p.name)
    }

    /// Why a setting can not just be taken out of a berry: one of its pieces says it too.
    pub fn not_from_piece(&self, berry: &str, names: &[&str]) -> Done {
        let found = self.find(Some(berry)).and_then(|(_, p)| self.piece_with(&p, names));
        found.map_or(Ok(()), |piece| Err(format!("{berry} gets this from the piece {piece}. Change it there")))
    }

    /// All pieces that this one uses, also through others.
    fn given(&self, part: &Part) -> Vec<Part> {
        let mut all: Vec<Part> = Vec::new();
        let mut open: Vec<String> = part.uses().into_iter().map(Into::into).collect();
        while let Some(name) = open.pop() {
            if all.iter().any(|p| p.name.as_ref() == Some(&name)) {
                continue;
            }
            if let Some((_, piece)) = self.find(Some(&name)) {
                open.extend(piece.uses().into_iter().map(String::from));
                all.push(piece);
            }
        }
        all
    }
}

impl Editor {
    /// Takes over what the scripts say about pieces.
    pub fn refresh_pieces(&mut self) {
        let names: Vec<&String> = self.outline.iter().filter(|p| p.1.piece).filter_map(|p| p.1.name.as_ref()).collect();
        self.pieces = if names.is_empty() {
            Vec::new()
        } else {
            let texts: Vec<&String> = self.book.texts.values().collect();
            names.into_iter().filter_map(|n| Some(boltberry_script::alone(&texts, n)?.0)).collect()
        };
    }

    pub fn piece(&self, name: &str) -> Option<&KindInfo> {
        self.pieces.iter().find(|p| p.name == name)
    }

    /// Values that a berry has from its pieces and not from itself.
    pub fn given_values(&self, part: &Part) -> Vec<(String, f32)> {
        let mut all: Vec<(String, f32)> = Vec::new();
        for piece in part.uses().into_iter().filter_map(|n| self.piece(n)) {
            // Those with a space count the time of an `every 1 seconds`. The first four are x, y, z and angle.
            for (name, value) in piece.columns.iter().skip(FIRST_OWN) {
                let known = part.values.iter().any(|v| v.0 == *name) || all.iter().any(|v| v.0 == *name);
                if !known && !name.contains(' ') && !["vx", "vy", "ground", "animate", "frame", "row", "flip", "scale", "scalex", "scaley", "shear", "opacity", "red", "green", "blue"].contains(&name.as_str()) {
                    all.push((name.clone(), *value));
                }
            }
        }
        all
    }

    /// The pieces that a berry uses, and buttons for more.
    pub(super) fn pieces_part(&mut self, f: &mut Flow, part: &Part) {
        let Some(name) = part.name.clone() else { return };
        if part.piece && self.pieces.len() < 2 {
            return; // There is no other one that it could use.
        }
        f.title(&mut self.ui, Sign::Piece, "Pieces");
        let used: Vec<String> = part.uses().into_iter().map(Into::into).collect();
        for piece in &used {
            let r = f.row(ROW);
            let cross = Rect::new(r.end().x - 20.0, r.at.y, 20.0, r.size.y);
            if self.ui.over(cross) {
                self.hint = format!("{name} does not use {piece} any more");
            } else if self.ui.over(r) {
                self.hint = format!("Show {piece}");
            }
            if self.ui.sign_button(cross, Some(Sign::Cross), "", Style::Ghost) {
                let (berry, piece) = (name.clone(), piece.clone());
                self.change("", format!("{berry} does not use {piece} any more"), move |d| d.drop_piece(&berry, &piece));
            }
            if self.ui.button(Rect::new(r.at.x, r.at.y, r.size.x - 24.0, r.size.y), piece, Style::On) {
                let piece = piece.clone();
                self.later(move |e, _| e.show_piece(piece));
            }
        }
        let others: Vec<String> = self.pieces.iter().map(|p| p.name.clone()).filter(|p| *p != name && !used.contains(p)).collect();
        for pair in others.chunks(2) {
            let r = f.row(ROW);
            for (i, piece) in pair.iter().enumerate() {
                let r = r.column(i, 2);
                if self.ui.over(r) {
                    self.hint = format!("{name} gets everything that {piece} has. What {name} says itself counts more");
                }
                if self.ui.sign_button(r, Some(Sign::Plus), piece, Style::Plain) {
                    let (berry, piece) = (name.clone(), piece.clone());
                    self.change("", format!("{berry} uses {piece} now"), move |d| d.use_piece(&berry, &piece));
                }
            }
        }
        if part.piece {
            return;
        }
        let r = f.row(ROW);
        if self.ui.over(r) {
            self.hint = format!("Everything {name} has goes into a piece. Then other berries can use it too");
        }
        if self.ui.sign_button(r, Some(Sign::Piece), &format!("Make a piece of {name}"), Style::Plain) {
            self.later(move |e, g| {
                let mut new = String::new();
                let done = e.apply(g, "", "", true, |d| {
                    new = d.free_name(&format!("{name}Piece"));
                    d.make_piece(&name, &new)
                });
                if done {
                    e.show_piece(new.clone());
                    e.message = format!("{new} has everything now, and {name} uses it. Other berries can use it too");
                }
            });
        }
    }

    pub fn show_piece(&mut self, name: String) {
        self.ui.leave_field();
        (self.about, self.brush, self.selected, self.asking) = (Some(name), None, Vec::new(), None);
        self.painter.on = false;
    }

    pub fn new_piece(&mut self, engine: &mut Engine) {
        let mut name = String::new();
        let done = self.apply(engine, "", "", true, |d| {
            name = d.free_name("Piece");
            d.new_piece(&name)
        });
        if done {
            self.show_piece(name.clone());
            self.message = format!("{name} is new. Give it settings and values, then berries can use it");
        }
    }
}

/// How many values every berry has before its own ones.
const FIRST_OWN: usize = boltberry_script::OWN;

#[cfg(test)]
mod tests {
    use super::*;

    fn text(d: &Draft) -> String {
        let text = d.texts.values().next().unwrap().clone();
        if let Err(e) = Program::new(&[&text]) {
            panic!("{}: {}\n{text}", e.at.line, e.message);
        }
        text
    }

    #[test]
    fn a_berry_becomes_a_piece_that_others_use() {
        for end in ["\n", "\r\n"] {
            let before = "game\n  start\n    make Bee\n\n# Flies.\nberry Bee # small\n  physics\n  speed = 5\n\n  every frame\n    x += speed + Bee.y\n\nberry Bug\n  speed = 1\n";
            let texts = [(PathBuf::from("a.berry"), before.replace('\n', end))].into();
            let mut d = Draft { place: "a.berry".into(), texts, level: None };
            d.make_piece("Bee", "Flying").unwrap();
            d.use_piece("Bug", "Flying").unwrap();
            let new = text(&d);
            assert!(new.contains(&"# Flies.\nberry Bee # small\n  use Flying\n".replace('\n', end)), "{new}");
            assert!(new.contains(&"piece Flying\n  physics\n  speed = 5\n\n  every frame\n    x += speed + Bee.y\n".replace('\n', end)), "{new}");
            assert_eq!(new.matches('\n').count() * (end.len() - 1), new.matches('\r').count());
            assert!(d.make_piece("Bee", "Bug").is_err() && d.new_piece("Flying").is_err());

            // What comes from a piece can not be taken out of the berry.
            assert!(d.not_from_piece("Bug", &["physics"]).unwrap_err().contains("Flying"));
            assert!(d.body("Bug", boltberry_script::Body::None, [9.0; 2]).is_err());
            d.body("Bug", boltberry_script::Body::Solid, [9.0; 2]).unwrap();
            text(&d);

            d.rename_berry("Flying", "Fast").unwrap();
            d.copy_berry("Fast", "Slow").unwrap();
            assert_eq!(text(&d).matches("use Fast").count(), 2);
            assert!(text(&d).contains("piece Slow"));
            d.drop_piece("Bug", "Fast").unwrap();
            assert_eq!(text(&d).matches("use Fast").count(), 1);
            d.delete_piece("Fast").unwrap();
            assert!(!text(&d).contains("Fast"));
        }
    }
}
