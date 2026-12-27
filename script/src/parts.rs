//! Changes settings and values of `game` and of berries in the script's text, for the editor.

use crate::Error;
use crate::check::constant;
use crate::patch::{Patch, comment_of, space_of, tidy};
use crate::read::{RESERVED, Reader, Token, rows};
use crate::tiles::Tile;

/// `game` or one berry, as it is written.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// None for `game`.
    pub name: Option<String>,
    /// True for a `level`.
    pub level: bool,
    /// True for a `piece`.
    pub piece: bool,
    /// True for an `effect`.
    pub effect: bool,
    /// Settings like `color 255 0 0`: the name, and what is written after it.
    pub settings: Vec<(String, String)>,
    /// Values like `speed = 5`, if they are plain numbers.
    pub values: Vec<(String, f32)>,
    /// Values like `name = "Anna"`, if they are plain words.
    pub words: Vec<(String, String)>,
    /// First and last line, counted from 0.
    pub lines: [usize; 2],
    /// The line of each setting and value.
    set: Vec<(String, usize)>,
    /// The line of each of `settings`.
    said: Vec<usize>,
    after_settings: usize,
    after_values: usize,
    space: String,
}

/// All parts of a file.
pub fn parts(text: &str) -> Result<Vec<Part>, Error> {
    let rows = rows(0, text)?;
    let lines: Vec<&str> = text.lines().collect();
    let top = rows.first().map_or(0, |r| r.indent);
    let mut found: Vec<Part> = Vec::new();
    let mut deep = None;
    let mut language = false;
    for row in &rows {
        let line = row.at.line - 1;
        if row.indent <= top {
            // The words of a language or a dialog are not a part of the scene.
            language = matches!(&row.tokens[..], [Token::Name(word), Token::Name(_)] if word == "language" || word == "dialog");
        }
        if language {
            continue;
        }
        if row.indent <= top {
            let level = row.tokens[0] == Token::Name("level".into());
            let piece = row.tokens[0] == Token::Name("piece".into());
            let effect = row.tokens[0] == Token::Name("effect".into());
            let name = match &row.tokens[..] {
                [Token::Name(word)] if word == "game" => None,
                [Token::Name(word), Token::Name(name)] if word == "berry" || level || piece || effect => Some(name.clone()),
                [_, Token::Number(n)] if level => Some(n.to_string()),
                _ => return Err(Error { at: row.at, message: "This is not a berry".into() }),
            };
            deep = None;
            found.push(Part {
                name,
                level,
                piece,
                effect,
                settings: Vec::new(),
                values: Vec::new(),
                words: Vec::new(),
                lines: [line, line],
                set: Vec::new(),
                said: Vec::new(),
                after_settings: line + 1,
                after_values: line + 1,
                space: space_of(lines[line]) + "  ",
            });
            continue;
        }
        let Some(part) = found.last_mut() else { continue };
        part.lines[1] = line;
        if deep.is_none() {
            deep = Some(row.indent);
            part.space = space_of(lines[line]);
        }
        let (name, rest) = match &row.tokens[..] {
            // Like `vignette.size 0.5`.
            [Token::Name(of), Token::Sign("."), Token::Name(name), rest @ ..] => (&format!("{of}.{name}"), rest),
            [Token::Name(name), rest @ ..] => (name, rest),
            _ => continue,
        };
        if part.level {
            continue;
        }
        if deep != Some(row.indent) || ["start", "every", "touch", "state", "any"].contains(&name.as_str()) {
            continue;
        }
        part.set.push((name.clone(), line));
        part.after_values = line + 1;
        if let [Token::Sign("="), Token::Text(words)] = rest {
            part.words.push((name.clone(), words.clone()));
        } else if let [Token::Sign("="), value @ ..] = rest {
            let value = Reader { at: row.at, tokens: value }.expr().and_then(|e| constant(row.at, &e));
            if let Ok(value) = value {
                part.values.push((name.clone(), value));
            }
        } else {
            let code = &lines[line][..lines[line].len() - comment_of(lines[line]).trim_start().len()];
            let rest = code.trim_start_matches('\u{feff}').trim_start()[name.len()..].trim();
            part.settings.push((name.clone(), rest.into()));
            part.said.push(line);
            part.after_settings = line + 1;
        }
    }
    Ok(found)
}

impl Part {
    pub fn setting(&self, name: &str) -> Option<&str> {
        self.settings.iter().find(|s| s.0 == name).map(|s| s.1.as_str())
    }

    /// The letters that this `game` part explains.
    pub fn tiles(&self) -> Vec<Tile> {
        self.settings.iter().filter(|s| s.0 == "tile").filter_map(|s| Tile::from_text(&s.1)).collect()
    }

    /// The pieces that this berry or piece uses itself.
    pub fn uses(&self) -> Vec<&str> {
        self.settings.iter().filter(|s| s.0 == "use").map(|s| s.1.as_str()).collect()
    }

    /// The text with one more setting of a kind that can stand there many times, like `tile`.
    pub fn add_setting(&self, text: &str, name: &str, to: &str) -> String {
        let last = self.settings.iter().zip(&self.said).filter(|s| s.0.0 == name).map(|s| s.1 + 1).max();
        // What a berry uses comes first, because everything else counts more.
        let first = if name == "use" { self.lines[0] + 1 } else { self.after_settings };
        let mut p = Patch::default();
        p.before.insert(last.unwrap_or(first), vec![format!("{}{name} {to}", self.space)]);
        p.apply(text)
    }

    /// The text with something else in the place of one of these settings. Its comment stays.
    pub fn change_setting(&self, text: &str, name: &str, old: &str, to: &str) -> String {
        let mut p = Patch::default();
        if let Some((_, line)) = self.settings.iter().zip(&self.said).find(|(s, _)| s.0 == name && s.1 == old) {
            let before = text.lines().nth(*line).unwrap_or("");
            p.new.insert(*line, format!("{}{name} {to}{}", space_of(before), comment_of(before)));
        }
        p.apply(text)
    }

    /// The text without some of these settings.
    pub fn drop_settings(&self, text: &str, name: &str, gone: impl Fn(&str) -> bool) -> String {
        let mut p = Patch::default();
        let all = self.settings.iter().zip(&self.said);
        p.gone.extend(all.filter(|(s, _)| s.0 == name && gone(&s.1)).map(|(_, line)| *line));
        p.apply(text)
    }

    fn put(&self, text: &str, name: &str, new: String, after: usize) -> String {
        let mut p = Patch::default();
        match self.set.iter().find(|s| s.0 == name) {
            Some((_, line)) => {
                let old = text.lines().nth(*line).unwrap_or("");
                p.new.insert(*line, space_of(old) + &new + &comment_of(old));
            }
            None => {
                p.before.insert(after, vec![self.space.clone() + &new]);
            }
        }
        p.apply(text)
    }

    /// The text with this setting, like `color` and `255 0 0`.
    pub fn set_setting(&self, text: &str, name: &str, to: &str) -> String {
        self.put(text, name, format!("{name} {to}").trim_end().into(), self.after_settings)
    }

    /// The text with this value, like `speed` and 5.
    pub fn set_value(&self, text: &str, name: &str, to: f32) -> String {
        self.put(text, name, format!("{name} = {}", tidy(to)), self.after_values)
    }

    /// The same for words.
    pub fn set_words(&self, text: &str, name: &str, to: &str) -> String {
        self.put(text, name, format!("{name} = \"{to}\""), self.after_values)
    }

    /// The text without the lines for these settings or values.
    pub fn unset(&self, text: &str, names: &[&str]) -> String {
        let mut p = Patch::default();
        p.gone.extend(self.set.iter().filter(|s| names.contains(&s.0.as_str())).map(|s| s.1));
        p.apply(text)
    }

    /// The text with something new for this part to do, like `every frame` and the lines inside it.
    pub fn add_lines(&self, text: &str, new: &str) -> String {
        let new = new.lines().map(|l| if l.is_empty() { String::new() } else { self.space.clone() + l });
        let mut p = Patch::default();
        p.before.insert(self.lines[1] + 1, [String::new()].into_iter().chain(new).collect());
        p.apply(text)
    }

    /// The first line that belongs to this part: comments right above it do too.
    fn first(&self, lines: &[&str]) -> usize {
        let above = lines[..self.lines[0]].iter().rev();
        self.lines[0] - above.take_while(|l| l.trim_start().starts_with('#')).count()
    }

    /// The text without this part.
    pub fn remove(&self, text: &str) -> String {
        let lines: Vec<&str> = text.lines().collect();
        let mut p = Patch::default();
        let empty = lines[self.lines[1] + 1..].iter().take_while(|l| l.trim().is_empty()).count();
        p.gone.extend(self.first(&lines)..=self.lines[1] + empty);
        p.apply(text)
    }

    /// Only the lines of this part, with the comments right above it.
    pub fn block(&self, text: &str) -> String {
        let lines: Vec<&str> = text.lines().collect();
        lines[self.first(&lines)..=self.lines[1]].join("\n")
    }

    /// The text with something else in the place of this part.
    pub fn replace(&self, text: &str, new: &str) -> String {
        let lines: Vec<&str> = text.lines().collect();
        let first = self.first(&lines);
        let mut p = Patch::default();
        p.gone.extend(first..=self.lines[1]);
        p.before.insert(first, new.lines().map(Into::into).collect());
        p.apply(text)
    }

    /// The text with another part right after this one.
    pub fn add_after(&self, text: &str, new: &str) -> String {
        let mut p = Patch::default();
        p.before.insert(self.lines[1] + 1, [""].into_iter().chain(new.lines()).map(Into::into).collect());
        p.apply(text)
    }

    /// Gives a level another name where it is made, and in every `go to`. It has its own way,
    /// because levels may be called 1 or 2, and these stand everywhere.
    pub fn rename_level(text: &str, old: &str, new: &str) -> String {
        let line = |line: &str| {
            let code = &line[..line.len() - comment_of(line).trim_start().len()];
            let words: Vec<&str> = code.trim_start_matches('\u{feff}').split_whitespace().collect();
            let number = |w: &str| w.parse::<f32>().ok();
            let same = |w: &str| w == old || (number(old).is_some() && number(w) == number(old));
            match words[..] {
                ["level", name] | ["go", "to", name] if same(name) => {
                    let at = code.rfind(name).unwrap();
                    format!("{}{new}{}", &line[..at], &line[at + name.len()..])
                }
                _ => line.into(),
            }
        };
        text.split_inclusive('\n').map(line).collect()
    }

    /// Only the lines of this part, as a new berry with another name.
    pub fn copy(&self, text: &str, name: &str) -> String {
        let lines: Vec<&str> = text.lines().collect();
        let own = lines[self.lines[0]..=self.lines[1]].join("\n") + "\n";
        match &self.name {
            Some(old) if self.level => Self::rename_level(&own, old, name),
            Some(old) => rename(&own, old, name),
            None => own,
        }
    }
}

/// Changes a name everywhere it is used: in code, and between { } in texts.
pub fn rename(text: &str, old: &str, new: &str) -> String {
    let mut all = String::with_capacity(text.len());
    // Code, then "text", then {code in text}.
    let (mut in_text, mut in_braces, mut in_comment) = (false, false, false);
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let word = rest.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(rest.len());
        if word > 0 {
            let code = !in_comment && (!in_text || in_braces);
            all.push_str(if code && &rest[..word] == old { new } else { &rest[..word] });
            rest = &rest[word..];
            continue;
        }
        match c {
            '\n' => (in_text, in_braces, in_comment) = (false, false, false),
            '"' if !in_comment => (in_text, in_braces) = (!in_text, false),
            '#' if !in_text => in_comment = true,
            '{' if in_text => in_braces = true,
            '}' => in_braces = false,
            _ => {}
        }
        all.push(c);
        rest = &rest[c.len_utf8()..];
    }
    all
}

/// Says why this can not be the name of a berry or a value.
pub fn check_name(name: &str) -> Result<(), String> {
    let first = name.chars().next();
    if first.is_none() {
        return Err("It needs a name".into());
    }
    if !first.is_some_and(|c| c.is_alphabetic() || c == '_') || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return Err("Use only letters, numbers and _ in a name, and start with a letter".into());
    }
    if RESERVED.contains(&name) {
        return Err(format!("\"{name}\" is a word of the language. Choose another name"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Program;

    const TEXT: &str = "game
  title \"A # b\"  # shown on top
  lives = 3
  start
    make Coin

# All about coins.
# They fall.
berry Coin
  color 1 2 3
  fall = 200 # fast

  every frame
    y -= fall * dt
    if y < -9
      remove me

berry Label
  text \"Coin {Coin.y}\" # Coin
";

    fn part(text: &str, name: &str) -> Part {
        if let Err(e) = Program::new(&[text]) {
            panic!("{}: {}\n{text}", e.at.line, e.message);
        }
        let all = parts(text).unwrap();
        all.into_iter().find(|p| p.name.as_deref().unwrap_or("game") == name).unwrap()
    }

    #[test]
    fn pieces_and_tiles_are_changed_in_the_text() {
        for end in ["\n", "\r\n"] {
            let text = "game\n  size 640 480\n  a = 1\n\npiece Enemy\n  use Old # why\n  speed = 5\n\npiece Old\n\nberry Bee\n  size 5\n".replace('\n', end);
            let all = parts(&text).unwrap();
            assert!(all[1].piece && !all[3].piece && all[1].uses() == ["Old"]);
            let new = all[3].add_setting(&text, "use", "Enemy");
            assert_eq!(new, text.replace(&format!("berry Bee{end}"), &format!("berry Bee{end}  use Enemy{end}")));
            let bee = part(&new, "Bee");
            let two = bee.add_setting(&new, "use", "Old");
            assert_eq!(part(&two, "Bee").uses(), ["Enemy", "Old"]);
            assert_eq!(part(&two, "Bee").drop_settings(&two, "use", |u| u == "Old"), new);
            assert_eq!(all[1].drop_settings(&text, "use", |_| true), text.replace(&format!("  use Old # why{end}"), ""));
            let one = all[0].add_setting(&text, "tile", "\"#\" Bee");
            assert_eq!(one, text.replace(&format!("480{end}"), &format!("480{end}  tile \"#\" Bee{end}")));
            let more = part(&one, "game").add_setting(&one, "tile", "\"b\" Bee");
            let tiles: Vec<char> = part(&more, "game").tiles().iter().map(|t| t.letter).collect();
            assert_eq!(tiles, ['#', 'b']);
            let other = part(&more, "game").change_setting(&more, "tile", "\"b\" Bee", "\"c\" Bee");
            assert_eq!(other, more.replace("\"b\" Bee", "\"c\" Bee"));
            assert!(rename(&more, "Bee", "Wasp").contains("tile \"b\" Wasp"));
            assert!(rename(&new, "Enemy", "Foe").contains("use Foe"));
        }
    }

    #[test]
    fn reads_what_is_written() {
        let game = part(TEXT, "game");
        assert_eq!(game.setting("title"), Some("\"A # b\""));
        assert_eq!(game.values, [("lives".to_string(), 3.0)]);
        let coin = part(TEXT, "Coin");
        assert_eq!((coin.setting("color"), coin.setting("size")), (Some("1 2 3"), None));
        assert_eq!(coin.lines, [8, 15]);
        assert_eq!(part(TEXT, "Label").setting("text"), Some("\"Coin {Coin.y}\""));
    }

    #[test]
    fn changes_only_the_line_it_should() {
        let coin = part(TEXT, "Coin");
        assert_eq!(coin.set_setting(TEXT, "color", "9 9 9"), TEXT.replace("1 2 3", "9 9 9"));
        assert_eq!(coin.set_value(TEXT, "fall", 1.5), TEXT.replace("200 # fast", "1.5  # fast"));
        let sized = coin.set_setting(TEXT, "size", "40");
        assert_eq!(sized, TEXT.replace("1 2 3\n", "1 2 3\n  size 40\n"));
        assert_eq!(part(&sized, "Coin").unset(&sized, &["size", "nothing"]), TEXT);
        let more = coin.set_value(TEXT, "worth", 2.0);
        assert_eq!(more, TEXT.replace("# fast\n", "# fast\n  worth = 2\n"));
        let game = part(TEXT, "game");
        assert_eq!(game.set_setting(TEXT, "title", "\"C\""), TEXT.replace("A # b", "C"));
        // A berry with nothing in it yet.
        assert_eq!(part("berry A\nberry B\n", "A").set_value("berry A\nberry B\n", "v", 1.0), "berry A\n  v = 1\nberry B\n");
        assert_eq!(part("berry A", "A").set_setting("berry A", "size", "3"), "berry A\n  size 3\n");
    }

    #[test]
    fn whole_parts_can_be_added_to_copied_renamed_and_removed() {
        let coin = part(TEXT, "Coin");
        let more = coin.add_lines(TEXT, "touch Label\n  remove me");
        assert!(more.contains("      remove me\n\n  touch Label\n    remove me\n\nberry Label"));
        part(&more, "Coin");
        let copy = coin.copy(TEXT, "Gem");
        assert!(copy.starts_with("berry Gem\n  color 1 2 3\n") && copy.ends_with("      remove me\n"));
        let gone = part(TEXT, "Label").remove(TEXT);
        assert!(!gone.contains("Label") && gone.contains("berry Coin"));
        assert!(!coin.remove(TEXT).contains("All about coins"));
        let named = rename(TEXT, "Coin", "Gem");
        assert!(named.contains("make Gem\n") && named.contains("\"Coin {Gem.y}\" # Coin"));
        part(&named, "Gem");
    }

    const LEVELS: &str = "game
  start
    go to 2 # not 1

# The first one.
level 1
  make A at 1, 2
  make A at 2, 1

berry A
  v = 1
  every frame
    if x > 1
      go to 1

level 2
  go to 1
";

    #[test]
    fn levels_change_places_and_names() {
        for text in [LEVELS.to_string(), LEVELS.replace('\n', "\r\n")] {
            let end = if text.contains('\r') { "\r\n" } else { "\n" };
            let lines = |t: &str| t.replace('\n', end);
            let (one, two) = (part(&text, "1"), part(&text, "2"));
            assert!(one.level && !part(&text, "A").level);
            assert_eq!(one.block(&text), "# The first one.\nlevel 1\n  make A at 1, 2\n  make A at 2, 1");
            let swapped = one.replace(&two.replace(&text, &one.block(&text)), &two.block(&text));
            let wanted = LEVELS.replace("level 2\n  go to 1\n", "TWO").replace(&(one.block(&text) + "\n"), "level 2\n  go to 1\n");
            assert_eq!(swapped, lines(&wanted.replace("TWO", &(one.block(&text) + "\n"))));
            part(&swapped, "1");
            let named = Part::rename_level(&text, "1", "Cave");
            let wanted = LEVELS.replace("level 1", "level Cave").replace("go to 1", "go to Cave");
            assert_eq!(named, lines(&wanted));
            part(&named, "Cave");
            let copy = one.copy(&text, "3");
            assert_eq!(copy, "level 3\n  make A at 1, 2\n  make A at 2, 1\n");
            let more = one.add_after(&text, &copy);
            assert!(more.contains(&lines("at 2, 1\n\nlevel 3\n  make A at 1, 2\n  make A at 2, 1\n\nberry A")));
            part(&more, "3");
        }
        assert_eq!(part("level A", "A").add_after("level A", "level B"), "level A\n\nlevel B\n");
    }

    #[test]
    fn names_are_checked() {
        assert!(check_name("Coin2").is_ok() && check_name("Müller").is_ok());
        for bad in ["", "2x", "a b", "a-b", "berry"] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
    }
}
