//! Puts berries together out of pieces that many of them share.
//!
//! This happens before anything is checked or compiled. What comes out are normal berries, so
//! pieces cost nothing while the game runs.

use crate::check::check;
use crate::read::{At, Part, Setting, When, read};
use crate::{Error, KindInfo, PictureFile};
use std::borrow::Cow;

type Result<T> = std::result::Result<T, Error>;

fn fail<T>(at: At, message: impl Into<String>) -> Result<T> {
    Err(Error { at, message: message.into() })
}

/// What the rest of the compiler wants to know about a piece.
#[derive(Clone, Debug, Default)]
pub struct PieceInfo {
    pub name: String,
    /// The berries that use it, also through another piece.
    pub berries: Vec<String>,
    /// Where its `start`, `every` and `touch` are.
    blocks: Vec<At>,
}

/// Says about which berry a mistake is, if it is written in a piece.
pub fn explain(pieces: &[PieceInfo], block: At, berry: Option<&String>, mut e: Error) -> Error {
    if let (Some(piece), Some(berry)) = (pieces.iter().find(|p| p.blocks.contains(&block)), berry) {
        e.message += &format!(" (this is about {berry}, which uses {})", piece.name);
    }
    e
}

/// Settings of the same group can not stand together: the later one takes the place of the other.
fn group(name: &str) -> &str {
    match name {
        "solid" | "platform" | "physics" => "body",
        "reach" | "box" | "capsule" | "shape" => "shape",
        "picture" | "text" | "bones" | "video" => "looks",
        _ => name,
    }
}

/// Do these two stand for the same thing? A berry can have many clips, each with its own name.
fn same((_, a, one): &(At, String, Setting), (_, b, two): &(At, String, Setting)) -> bool {
    match (one, two) {
        (Setting::Clip(one), Setting::Clip(two)) => one.name == two.name,
        (Setting::Track(one), Setting::Track(two)) => one.name == two.name && one.value == two.value,
        _ => group(a) == group(b),
    }
}

/// Everything that a berry gets from its pieces.
#[derive(Default)]
struct Given {
    /// The piece each one is from comes first.
    settings: Vec<(String, (At, String, Setting))>,
    values: Vec<(String, (At, String, crate::read::Expr))>,
    blocks: Vec<(At, When, Vec<crate::read::Line>)>,
    states: Vec<crate::states::State>,
    names: Vec<String>,
    /// True if a piece says a picture, even if the berry has another one.
    picture: bool,
}

/// The names after `use` in this part.
fn used(part: &Part) -> Result<Vec<(At, &String)>> {
    let one = |(at, _, setting): &'_ (At, String, Setting)| match setting {
        Setting::Words(w) if w.len() == 1 => Ok(*at),
        _ => fail(*at, "Write the name of one piece, like: use Enemy"),
    };
    let all = part.settings.iter().filter(|s| s.1 == "use");
    all.map(|s| {
        let at = one(s)?;
        let Setting::Words(w) = &s.2 else { unreachable!() };
        Ok((at, &w[0]))
    })
    .collect()
}

/// The part with everything from its pieces in it, and the names of all these pieces.
/// `path` are the pieces that are being put together right now.
fn whole(part: &Part, parts: &[Part], path: &mut Vec<String>) -> Result<(Part, Vec<String>)> {
    let me = part.name.clone().unwrap_or_default();
    let own = |new: &(At, String, Setting)| part.settings.iter().any(|s| same(s, new));
    let mut given = Given::default();
    for (at, name) in used(part)? {
        let Some(piece) = parts.iter().find(|p| p.piece && p.name.as_ref() == Some(name)) else {
            if parts.iter().any(|p| !p.level && !p.piece && p.name.as_ref() == Some(name)) {
                return fail(at, format!("{name} is a berry. Only a piece can be used, like: piece {name}"));
            }
            let hint = crate::check::guess(name, parts.iter().filter(|p| p.piece).filter_map(|p| p.name.as_deref()));
            return fail(at, format!("There is no piece called \"{name}\"{hint}"));
        };
        if path.contains(name) {
            return fail(at, format!("{name} would be a part of itself: {} > {name}", path.join(" > ")));
        }
        path.push(name.clone());
        let (piece, more) = whole(piece, parts, path)?;
        path.pop();
        for new in [name.clone()].into_iter().chain(more) {
            if !given.names.contains(&new) {
                given.names.push(new);
            }
        }
        for new in piece.settings {
            given.picture |= new.1 == "picture";
            if new.1 == "ignore" {
                // These add up.
                given.settings.push((name.clone(), new));
                continue;
            }
            if own(&new) {
                continue;
            }
            match given.settings.iter().find(|(_, s)| same(s, &new)) {
                None => given.settings.push((name.clone(), new)),
                Some((_, old)) if old.0 == new.0 || (old.1 == new.1 && format!("{:?}", old.2) == format!("{:?}", new.2)) => {}
                Some((from, old)) if old.1 == new.1 => return disagree(at, from, name, &format!("\"{}\"", old.1), &me),
                Some((from, old)) => return disagree(at, from, name, &format!("{} or {}", old.1, new.1), &me),
            }
        }
        for new in piece.values {
            if part.values.iter().any(|v| v.1 == new.1) {
                continue;
            }
            match given.values.iter().find(|(_, v)| v.1 == new.1) {
                None => given.values.push((name.clone(), new)),
                Some((_, old)) if old.0 == new.0 || format!("{:?}", old.2) == format!("{:?}", new.2) => {}
                Some((from, old)) => return disagree(at, from, name, &format!("\"{}\"", old.1), &me),
            }
        }
        for new in piece.blocks {
            // Two pieces can use the same third one. It still counts only once.
            if !given.blocks.iter().any(|b| b.0 == new.0) {
                given.blocks.push(new);
            }
        }
        for new in piece.states {
            if !given.states.iter().any(|s| s.at == new.at) {
                given.states.push(new);
            }
        }
    }
    leave_out(part, &mut given);
    let mut new = Part { settings: Vec::new(), values: Vec::new(), blocks: given.blocks, states: given.states, ..part.clone() };
    new.settings.extend(given.settings.into_iter().map(|s| s.1));
    new.settings.extend(part.settings.iter().filter(|s| s.1 != "use").cloned());
    new.values.extend(given.values.into_iter().map(|v| v.1));
    new.values.extend(part.values.iter().cloned());
    new.blocks.extend(part.blocks.iter().cloned());
    new.states.extend(part.states.iter().cloned());
    Ok((new, given.names))
}

fn disagree<T>(at: At, a: &str, b: &str, about: &str, me: &str) -> Result<T> {
    fail(at, format!("{a} and {b} do not agree about {about}. Write it in {me} too: that counts more"))
}

/// When a berry says itself what it is, some settings of its pieces make no sense any more.
fn leave_out(part: &Part, given: &mut Given) {
    let says = |name: &str| part.settings.iter().find(|s| s.1 == name).map(|s| &s.2);
    let mut gone: Vec<&str> = Vec::new();
    if says("solid").or(says("platform")).is_some() {
        gone.extend(["weight", "gravity", "swims", "motor", "power"]);
    }
    if says("platform").is_some() {
        gone.extend(["reach", "capsule"]);
    }
    match says("picture") {
        // Frames belong to the picture they were written for. Without one they are for all.
        Some(Setting::Text(_)) if !given.picture => gone.push("align"),
        Some(_) => gone.extend(["align", "frames"]),
        None => {}
    }
    if says("text").is_some() {
        gone.push("frames");
        given.settings.retain(|(_, s)| !(s.1 == "size" && matches!(&s.2, Setting::Numbers(n) if n.len() > 1)));
    }
    if says("bones").or(says("video")).is_some() {
        gone.extend(["align", "frames"]);
    }
    if says("picture").or(says("text")).or(says("video")).is_some() {
        gone.extend(["skin", "blend"]);
    }
    given.settings.retain(|(_, s)| !gone.contains(&s.1.as_str()));
}

/// All parts of a game without the pieces: each berry has its pieces inside.
pub fn together(parts: &[Part]) -> Result<(Cow<'_, [Part]>, Vec<PieceInfo>)> {
    let uses = |p: &Part| !p.level && p.name.is_some() && p.settings.iter().any(|s| s.1 == "use");
    if !parts.iter().any(|p| p.piece || uses(p)) {
        return Ok((Cow::Borrowed(parts), Vec::new()));
    }
    let mut pieces: Vec<PieceInfo> = Vec::new();
    for part in parts.iter().filter(|p| p.piece) {
        let name = part.name.clone().unwrap_or_default();
        if pieces.iter().any(|p| p.name == name) {
            return fail(part.at, format!("There are two pieces called \"{name}\""));
        }
        if let Some(other) = parts.iter().find(|p| !p.piece && p.name.as_ref() == Some(&name)) {
            let what = if other.level { "level" } else { "berry" };
            return fail(part.at, format!("There is already a {what} called \"{name}\". Choose another name"));
        }
        // A piece that nobody uses can still go in a circle.
        whole(part, parts, &mut vec![name.clone()])?;
        pieces.push(PieceInfo { name, berries: Vec::new(), blocks: part.blocks.iter().map(|b| b.0).chain(part.states.iter().map(|s| s.at)).collect() });
    }
    let mut all = Vec::with_capacity(parts.len());
    for part in parts.iter().filter(|p| !p.piece) {
        if !uses(part) {
            all.push(part.clone());
            continue;
        }
        let (part, names) = whole(part, parts, &mut Vec::new())?;
        for piece in pieces.iter_mut().filter(|p| names.contains(&p.name)) {
            piece.berries.extend(part.name.clone());
        }
        all.push(part);
    }
    // Touching a piece means touching any berry that uses it.
    for part in &mut all {
        let is_piece = |when: &When| match when {
            When::Touch(name) => pieces.iter().find(|p| p.name == *name),
            _ => None,
        };
        if !part.blocks.iter().any(|b| is_piece(&b.1).is_some()) {
            continue;
        }
        for (at, when, lines) in std::mem::take(&mut part.blocks) {
            match is_piece(&when) {
                None => part.blocks.push((at, when, lines)),
                Some(piece) => {
                    let one = |berry: &String| (at, When::Touch(berry.clone()), lines.clone());
                    part.blocks.extend(piece.berries.iter().map(one));
                }
            }
        }
    }
    Ok((Cow::Owned(all), pieces))
}

/// How a berry would be that has only this piece, and the picture files it knows. The editor
/// shows this. Settings that need something from the berry are left out.
pub fn alone(files: &[impl AsRef<str>], name: &str) -> Option<(KindInfo, Vec<PictureFile>)> {
    let mut parts = Vec::new();
    for (i, text) in files.iter().enumerate() {
        parts.extend(read(i, text.as_ref()).ok()?);
    }
    let piece = parts.iter().find(|p| p.piece && p.name.as_deref() == Some(name))?;
    let (mut part, _) = whole(piece, &parts, &mut vec![name.into()]).ok()?;
    (part.piece, part.blocks, part.states) = (false, Vec::new(), Vec::new());
    for (_, name, setting) in &mut part.settings {
        if let ("text", Setting::Text(words)) = (name.as_str(), setting) {
            words.clear();
        }
    }
    loop {
        match check(std::slice::from_ref(&part)) {
            Ok(mut all) => return Some((all.kinds.remove(0), all.pictures)),
            Err(e) => {
                let count = part.settings.len() + part.values.len();
                part.settings.retain(|s| s.0 != e.at);
                part.values.retain(|v| v.0 != e.at);
                if part.settings.len() + part.values.len() == count {
                    // The mistake is about all of it together.
                    part.settings.pop()?;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Body, Happens, Program};

    fn program(text: &str) -> Program {
        Program::new(&[text]).unwrap_or_else(|e| panic!("{}: {}\n{text}", e.at.line, e.message))
    }

    fn mistake(text: &str) -> (usize, String) {
        let e = Program::new(&[text]).err().unwrap_or_else(|| panic!("this should be a mistake:\n{text}"));
        (e.at.line, e.message)
    }

    fn value(p: &Program, berry: &str, name: &str) -> f32 {
        let kind = p.kinds.iter().find(|k| k.name == berry).unwrap();
        kind.columns.iter().find(|c| c.0 == name).unwrap().1
    }

    #[test]
    fn a_berry_has_its_own_clips_and_those_of_its_pieces() {
        let text = "piece Walker\n  clip \"idle\" 0 speed 1\n  clip \"run\" 1 to 3 speed 9\n\nberry A\n  use Walker\n  picture \"a.png\"\n  frames 6\n  clip \"run\" 5 speed 2\n  clip \"jump\" 4 speed 5\n";
        let program = crate::Program::new(&[text]).unwrap_or_else(|e| panic!("{}", e.message));
        let clips: Vec<_> = program.kinds[0].clips.iter().map(|c| (c.name.as_str(), c.frames.len())).collect();
        assert_eq!(clips, [("idle", 1), ("run", 1), ("jump", 1)]);
    }

    #[test]
    fn a_berry_gets_everything_from_its_pieces() {
        let p = program(
            "piece Enemy\n  color 1 2 3\n  size 40\n  physics\n  weight 2\n  speed = 100\n  life = 3\n  every frame\n    x += speed * dt\n\
             berry Bee\n  use Enemy\n  speed = 200\n  size 10\n  every frame\n    y += 1\n\
             berry Bug\n  use Enemy\n",
        );
        assert_eq!(p.kinds.len(), 2, "a piece is not a berry");
        assert_eq!((p.kinds[0].size, p.kinds[1].size), ([10.0; 2], [40.0; 2]));
        assert_eq!((p.kinds[0].color, p.kinds[0].body, p.kinds[0].weight), ([1, 2, 3, 255], Body::Physics, 2.0));
        assert_eq!((value(&p, "Bee", "speed"), value(&p, "Bug", "speed"), value(&p, "Bee", "life")), (200.0, 100.0, 3.0));
        // The piece goes first.
        let blocks: Vec<_> = p.blocks.iter().map(|b| (b.kind.unwrap(), b.at.line)).collect();
        assert_eq!(blocks, [(0, 8), (0, 14), (1, 8)]);
        assert!(p.blocks.iter().all(|b| b.wide), "as fast as if it was written in the berry");
    }

    #[test]
    fn own_settings_take_the_place_of_the_others() {
        let piece = "piece Thing\n  physics\n  weight 2\n  capsule 10 20\n  picture ball\n  size 20 30\n  bounce 0.5\n";
        let kind = |own: &str| program(&format!("{piece}berry A\n  use Thing\n{own}")).kinds.remove(0);
        assert_eq!(kind("").body, Body::Physics);
        assert_eq!((kind("  solid\n").body, kind("  solid\n").capsule), (Body::Solid, true));
        assert_eq!((kind("  platform\n").body, kind("  platform\n").capsule), (Body::Platform, false));
        assert_eq!(kind("  reach 7\n").reach, 7.0);
        assert!(kind("  text \"Hi\"\n").text.is_some());
        // Frames for all berries, whatever their picture is.
        let p = program("piece Walker\n  frames 4\nberry A\n  use Walker\n  picture \"a.png\"\nberry B\n  use Walker\n  picture \"b.png\"\n  frames 2\n");
        assert_eq!((p.kinds[0].frames, p.kinds[1].frames), (Some([4, 1]), Some([2, 1])));
        let p = program("piece Walker\n  picture \"a.png\"\n  frames 4\nberry A\n  use Walker\n  picture \"b.png\"\n");
        assert_eq!(p.kinds[0].frames, None);
    }

    #[test]
    fn pieces_can_use_pieces() {
        let p = program(
            "piece Alive\n  life = 1\n  every frame\n    life += dt\n\
             piece Enemy\n  use Alive\n  speed = 5\n\
             piece Flying\n  use Alive\n  wing = 1\n\
             berry Bee\n  use Enemy\n  use Flying\n",
        );
        assert_eq!(value(&p, "Bee", "life"), 1.0);
        assert_eq!(p.blocks.len(), 1, "the same piece counts once");
    }

    #[test]
    fn touch_and_count_know_pieces() {
        let p = program(
            "game\n  left = 0\n  start\n    left = count(Enemy)\n    remove all Enemy\n\
             piece Enemy\n  hurt = 1\nberry Bee\n  use Enemy\nberry Bug\n  use Enemy\n  hurt = 2\nberry Cat\n\
             berry Player\n  life = 9\n  touch Enemy\n    life -= other.hurt\n",
        );
        let touches: Vec<_> = p.blocks.iter().filter_map(|b| match b.happens { Happens::Touch(k) => Some(k), _ => None }).collect();
        assert_eq!(touches, [0, 1]);
        // Nobody uses it yet. That is no mistake.
        let p = program("game\n  a = 0\n  start\n    a = count(Enemy)\npiece Enemy\nberry P\n  touch Enemy\n    remove me\n");
        assert!(p.blocks.iter().all(|b| !matches!(b.happens, Happens::Touch(_))));
    }

    #[test]
    fn mistakes_are_shown_where_they_are() {
        let has = |text: &str, line: usize, words: &str| {
            let (at, message) = mistake(text);
            assert!(at == line && message.contains(words), "{at}: {message}");
        };
        has("piece Enemy\nberry A\n  use Enemi\n", 3, "no piece called \"Enemi\". Did you mean \"Enemy\"");
        has("berry B\nberry A\n  use B\n", 3, "B is a berry");
        has("piece A\n  use B\npiece B\n  use A\n", 4, "A > B > A");
        has("piece A\n  use A\n", 2, "A > A");
        has("piece A\n  v = 1\npiece B\n  v = 2\nberry C\n  use A\n  use B\n", 7, "A and B do not agree about \"v\"");
        has("piece A\n  solid\npiece B\n  physics\nberry C\n  use A\n  use B\n", 7, "about solid or physics");
        program("piece A\n  v = 1\n  solid\npiece B\n  v = 2\n  physics\nberry C\n  use A\n  use B\n  v = 3\n  solid\n");
        program("piece A\n  v = 1\n  solid\npiece B\n  v = 1\n  solid\nberry C\n  use A\n  use B\n");
        has("piece A\n  every frame\n    x += sped\nberry C\n  use A\n  speed = 1\n", 3, "\"speed\"? (this is about C, which uses A)");
        has("piece A\n  size red\nberry C\n  use A\n", 2, "size");
        has("piece A\npiece A\n", 2, "two pieces");
        has("piece A\nberry A\n", 1, "already a berry");
        has("piece A\nlevel A\n", 1, "already a level");
        has("game\n  start\n    make A\npiece A\n", 3, "A is a piece");
        has("piece A\nberry B\n  use A A\n", 3, "one piece");
        // In another file.
        let e = Program::new(&["berry C\n  use A\n", "piece A\n  colour 1 2 3\n"]).err().unwrap();
        assert_eq!((e.at.file, e.at.line), (1, 2));
    }

    #[test]
    fn old_names_still_work() {
        program("game\n  tile = 1\n  map = 2\n  start\n    map = 3\n    tile += map\nberry piece\n  use = 5\n  every frame\n    use += 1\n    let edges = use\n");
    }

    #[test]
    fn a_piece_can_be_shown_alone() {
        let text = "game\n  score = 0\npiece A\n  bounce 0.5\n  size 12\n  text \"{speed}\"\npiece B\n  use A\n  color 9 9 9\n  picture \"a.png\"\n  every frame\n    x += speed\n";
        let (a, _) = alone(&[text], "A").unwrap();
        assert!(a.size == [12.0; 2] && a.text.is_some());
        let (b, pictures) = alone(&[text], "B").unwrap();
        assert_eq!((b.size, b.color, pictures[0].name.as_str()), ([12.0; 2], [9, 9, 9, 255], "a.png"));
        assert!(alone(&[text], "C").is_none());
        assert!(alone(&["piece A\n  align left\n"], "A").is_some());
    }
}
