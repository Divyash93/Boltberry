//! What menus are made of: sliders, switches, bars and fields to write in, and longer texts.

use crate::KindInfo;
use crate::read::{At, Expr, Reader, Setting, Token};
use crate::{Error, Picture};

type Result<T> = std::result::Result<T, Error>;

fn fail<T>(at: At, message: impl Into<String>) -> Result<T> {
    Err(Error { at, message: message.into() })
}

/// Something that shows a value, and with which the player can change it.
#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub what: Tool,
    pub value: Source,
    /// The value at its left end and at its right end.
    pub ends: [Source; 2],
    /// A slider jumps in these steps. 0 is not at all.
    pub step: f32,
    /// What a field shows while nothing is in it: the number of these words.
    pub hint: f32,
    /// The words of `options`, as numbers. The value is 1 for the first one.
    pub choices: Vec<f32>,
    /// How many letters fit into a field.
    pub most: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Slider,
    Switch,
    Bar,
    Field,
    Options,
}

/// Where a number comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    /// A column of the berry itself.
    Own(usize),
    /// A value of the game.
    Shared(usize),
    Fixed(f32),
}

/// How it is written, like `slider volume 0 to 1 step 0.1`.
#[derive(Clone, Debug)]
pub struct Written {
    pub what: Tool,
    pub value: Expr,
    pub ends: [Expr; 2],
    pub step: f32,
    pub hint: String,
    pub choices: Vec<String>,
    pub most: usize,
}

pub(crate) const NAMES: [(&str, Tool); 5] = [("slider", Tool::Slider), ("switch", Tool::Switch), ("bar", Tool::Bar), ("field", Tool::Field), ("options", Tool::Options)];

fn example(what: Tool) -> &'static str {
    match what {
        Tool::Slider => "Write which value it changes, and from where to where, like: slider volume 0 to 1. In steps: slider volume 0 to 10 step 1",
        Tool::Switch => "Write which value it turns on and off, like: switch sound",
        Tool::Bar => "Write which value it shows, and from where to where, like: bar health 0 to 100",
        Tool::Field => "Write which value gets the words, like: field name. With a hint and at most 12 letters: field name \"Your name\" most 12",
        Tool::Options => "Write which value it changes, and all choices in quotes, like: options difficulty \"Easy\" \"Normal\" \"Hard\". The first one is 1",
    }
}

/// Reads what stands behind `slider`, `switch`, `bar`, `field` or `options`.
pub(crate) fn read(at: At, what: Tool, tokens: &[Token]) -> Result<Setting> {
    let wrong = || Error { at, message: example(what).into() };
    let mut r = Reader { at, tokens };
    let mut new = Written { what, value: Expr::Number(0.0), ends: [Expr::Number(0.0), Expr::Number(1.0)], step: 0.0, hint: String::new(), choices: Vec::new(), most: 40 };
    let name = |r: &mut Reader| -> Result<Expr> {
        let Some(Token::Name(name)) = r.tokens.first() else { return Err(wrong()) };
        let name = name.clone();
        r.tokens = &r.tokens[1..];
        Ok(if r.sign(".") { Expr::Of(name, r.any_name("a name after the dot")?) } else { Expr::Name(name) })
    };
    let number = |r: &mut Reader| match r.tokens.first() {
        Some(Token::Number(n)) => {
            r.tokens = &r.tokens[1..];
            Ok(*n)
        }
        _ => Err(wrong()),
    };
    new.value = name(&mut r)?;
    if matches!(what, Tool::Slider | Tool::Bar) {
        let end = |r: &mut Reader| {
            let minus = r.sign("-");
            match r.tokens.first() {
                Some(Token::Number(n)) => {
                    r.tokens = &r.tokens[1..];
                    Ok(Expr::Number(if minus { -n } else { *n }))
                }
                _ if minus => Err(wrong()),
                _ => name(r),
            }
        };
        let first = end(&mut r)?;
        if !r.word("to") {
            return Err(wrong());
        }
        new.ends = [first, end(&mut r)?];
    }
    if what == Tool::Slider && r.word("step") {
        new.step = number(&mut r)?;
    }
    if what == Tool::Field {
        if let Some(Token::Text(hint)) = r.tokens.first() {
            new.hint = hint.clone();
            r.tokens = &r.tokens[1..];
        }
        if r.word("most") {
            new.most = (number(&mut r)?.max(1.0) as usize).min(1000);
        }
    }
    if what == Tool::Options {
        while let Some(Token::Text(choice)) = r.tokens.first() {
            new.choices.push(choice.clone());
            r.tokens = &r.tokens[1..];
        }
        if new.choices.len() < 2 {
            return Err(wrong());
        }
    }
    if r.tokens.is_empty() { Ok(Setting::Widget(new)) } else { Err(wrong()) }
}

/// Values that come with it.
pub(crate) fn columns(kind: &KindInfo) -> Vec<(&'static str, f32)> {
    let mut all = Vec::new();
    match kind.tool {
        // Is the mouse holding it, and how long is a key held down?
        Some(Tool::Slider) => all.extend([("slider held", 0.0), ("slider key", 0.0)]),
        Some(Tool::Switch) => all.push(("switch at", -1.0)),
        // Where the next letter goes, counted from the end.
        Some(Tool::Field) => all.extend([("typing", 0.0), ("entered", 0.0), ("field at", 0.0), ("field time", 0.0)]),
        _ => {}
    }
    if kind.letters.is_some() {
        all.extend([("shown", 0.0), ("ready", 0.0), ("shown words", -1.0)]);
    }
    all
}

/// Lemon green, and the dark grey of a field.
const ACCENT: [u8; 4] = [172, 224, 60, 255];
const FIELD: [u8; 4] = [44, 45, 52, 255];

/// What a berry like this looks like if nothing is said, and what does not go together with it.
/// `given` are the names of its settings.
pub(crate) fn finish(kind: &mut KindInfo, given: &[&str], at: At) -> Result<()> {
    let has = |name: &str| given.contains(&name);
    if let Some(name) = ["wide", "letters"].iter().find(|n| has(n))
        && kind.text.is_none()
        && !kind.label
    {
        return fail(at, format!("Only a berry with words can have \"{name}\", like: text \"Hello\""));
    }
    let tool = kind.tool;
    // The corners of a camera's picture are cut off, it is not drawn out of shapes.
    if tool.is_none() && (kind.round.is_none() || kind.lens.is_some()) {
        return Ok(());
    }
    let what = NAMES.iter().find(|n| Some(n.1) == tool).map_or("round", |n| n.0);
    if let Some(other) = ["text", "bones", "video", "water", "endless", "stands", "corners", "relief", "shader", "frames"].iter().find(|n| has(n)) {
        return fail(at, format!("\"{what}\" does not go together with \"{other}\". Make two berries"));
    }
    if kind.label && matches!(tool, Some(Tool::Slider | Tool::Switch | Tool::Field | Tool::Options)) {
        return fail(at, format!("A {what} has no label on it. Put a text berry next to it"));
    }
    if kind.round.is_some() && matches!(kind.picture, Picture::File(_)) {
        return fail(at, "\"round\" is only for a berry without a picture of its own");
    }
    kind.drawn = !has("picture") || kind.round.is_some();
    if kind.drawn {
        kind.picture = Picture::Square;
    }
    let Some(tool) = tool else { return Ok(()) };
    if !has("color") {
        kind.color = if matches!(tool, Tool::Field | Tool::Options) { FIELD } else { ACCENT };
    }
    let usual = match tool {
        Tool::Slider => [220.0, 24.0],
        Tool::Switch => [52.0, 28.0],
        Tool::Bar => [200.0, 14.0],
        Tool::Field | Tool::Options => [280.0, 44.0],
    };
    // One number is how wide it is.
    if !has("size") {
        kind.size = usual;
    } else if let crate::Wanted::Longest(wide) = kind.wanted {
        kind.size = [wide, usual[1]];
    }
    kind.wanted = crate::Wanted::Exact;
    kind.choice |= tool != Tool::Bar;
    Ok(())
}
