//! Lists: many values under one name, like `list scores 5 3 1` under `game`.

use crate::check::{Find, constant};
use crate::compile::Ctx;
use crate::read::{At, Expr, Line, Op, Part, Reader, Setting, Token, What};
use crate::words::{number_of, words_of};
use crate::Error;

/// No list gets longer than this, so a mistake does not eat all memory.
pub const MOST: usize = 1_000_000;

/// A list as the game has it when it begins.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListInfo {
    pub name: String,
    pub first: Vec<f32>,
    /// It has words in it, and not numbers.
    pub texts: bool,
}

/// `list scores 5, 3, 1` as it is written.
#[derive(Clone, Debug)]
pub struct Written {
    pub name: String,
    pub values: Vec<Expr>,
    /// `of words` or `of numbers`
    pub of: Option<bool>,
}

/// What a line does with a list.
#[derive(Clone, Debug)]
pub enum Change {
    /// What, and in front of which place. Without a place it comes to the end.
    Add(Expr, Option<Expr>),
    /// The first one that is the same as this.
    Remove(Expr),
    RemoveAt(Expr),
    Clear,
    /// With true from the highest to the lowest.
    Sort(bool),
    Shuffle,
}

fn fail<T>(at: At, message: impl Into<String>) -> Result<T, Error> {
    Err(Error { at, message: message.into() })
}

/// Reads what stands behind `list` in the game part.
pub(crate) fn read(at: At, tokens: &[Token]) -> Result<Setting, Error> {
    let mut r = Reader { at, tokens };
    let name = r.new_name("a name for the list, like: list scores")?;
    let mut new = Written { name, values: Vec::new(), of: None };
    if r.word("of") {
        new.of = Some(match r.any_name("words or numbers")?.as_str() {
            "words" => true,
            "numbers" => false,
            _ => return fail(at, format!("Write: list {0} of words, or: list {0} of numbers", new.name)),
        });
    }
    r.sign("=");
    while !r.tokens.is_empty() {
        if !new.values.is_empty() {
            r.sign(",");
        }
        // A minus belongs to the number after it.
        new.values.push(r.single()?);
    }
    Ok(Setting::List(new))
}

/// A line that begins with a word for lists. None if it is something else.
pub(crate) fn read_line(r: &mut Reader) -> Result<Option<What>, Error> {
    let at = r.at;
    let [Token::Name(word), next, ..] = r.tokens else { return Ok(None) };
    // Values can be called like that too.
    if matches!(next, Token::Sign(s) if !["(", "-"].contains(s)) {
        return Ok(None);
    }
    let from = |tokens: &[Token]| tokens.iter().any(|t| *t == Token::Name("from".into()));
    let word = word.as_str();
    let taken = match word {
        "add" | "clear" | "sort" | "shuffle" => true,
        "remove" => from(r.tokens),
        _ => false,
    };
    if !taken {
        return Ok(None);
    }
    r.tokens = &r.tokens[1..];
    let change = match word {
        "add" => {
            let value = r.expr()?;
            if !r.word("to") {
                return fail(at, "Write what to add and to which list, like: add 5 to scores");
            }
            let list = r.any_name("the name of a list")?;
            let place = if r.word("at") { Some(r.expr()?) } else { None };
            return Ok(Some(What::List(list, Change::Add(value, place))));
        }
        "remove" => {
            // `item` can also be a name, like in `for each item in scores`.
            let place = matches!(r.tokens, [Token::Name(a), Token::Number(_) | Token::Name(_) | Token::Sign("("), ..] if a == "item")
                && !matches!(r.tokens, [_, Token::Name(b), ..] if b == "from");
            if place {
                r.tokens = &r.tokens[1..];
            }
            let what = r.expr()?;
            if !r.word("from") {
                return fail(at, "Write what to remove and from which list, like: remove 5 from scores, or: remove item 1 from scores");
            }
            if place { Change::RemoveAt(what) } else { Change::Remove(what) }
        }
        "clear" => Change::Clear,
        "shuffle" => Change::Shuffle,
        _ => {
            let list = r.any_name("the name of a list, like: sort scores")?;
            let down = r.word("down");
            r.word("up");
            return Ok(Some(What::List(list, Change::Sort(down))));
        }
    };
    let list = r.any_name("the name of a list")?;
    Ok(Some(What::List(list, change)))
}

/// `for each item in scores`, or `for each item, place in scores`: the names and the list.
pub(crate) fn read_each(r: &mut Reader) -> Result<Option<(String, Option<String>, String)>, Error> {
    let at = r.at;
    if !matches!(r.tokens, [Token::Name(a), Token::Name(b), ..] if a == "for" && b == "each") {
        return Ok(None);
    }
    r.tokens = &r.tokens[2..];
    let name = r.new_name("a name for each of them, like: for each item in scores")?;
    let place = if r.sign(",") { Some(r.new_name("a name for its place, like: for each item, place in scores")?) } else { None };
    if !r.word("in") {
        return fail(at, format!("Which list? Like: for each {name} in scores"));
    }
    Ok(Some((name, place, r.any_name("the name of a list")?)))
}

/// Is something in these lines put into the list that can only be words?
fn gets_words(lines: &[Line], list: &str, texts: &[&str]) -> bool {
    let is_text = |e: &Expr| {
        let mut e = e;
        while let Expr::Op(Op::Add, a, _) = e {
            e = a;
        }
        matches!(e, Expr::Text(_)) || matches!(e, Expr::Name(n) if texts.contains(&n.as_str()))
    };
    lines.iter().any(|line| match &line.what {
        What::List(name, Change::Add(value, _)) => name == list && is_text(value),
        What::If(_, a, b) => gets_words(a, list, texts) || gets_words(b, list, texts),
        What::Repeat(_, a) | What::Each(_, _, _, a) => gets_words(a, list, texts),
        _ => false,
    })
}

/// All lists of the game.
pub(crate) fn lists_of(parts: &[Part]) -> Result<Vec<ListInfo>, Error> {
    let mut all: Vec<ListInfo> = Vec::new();
    let Some(game) = parts.iter().find(|p| p.name.is_none()) else { return Ok(all) };
    let texts: Vec<&str> = game.values.iter().filter(|v| matches!(v.2, Expr::Text(_))).map(|v| v.1.as_str()).collect();
    for (at, _, setting) in &game.settings {
        let Setting::List(list) = setting else { continue };
        let name = &list.name;
        if all.iter().any(|l| l.name == *name) || game.values.iter().any(|v| v.1 == *name) {
            return fail(*at, format!("\"{name}\" is already there"));
        }
        let mut first = Vec::new();
        let mut kinds = Vec::new();
        for value in &list.values {
            match value {
                Expr::Text(words) if words.contains('{') => return fail(*at, "The first words can not have values in { }. Add them under \"start\""),
                Expr::Text(words) => first.push(number_of(words)),
                value => first.push(constant(*at, value)?),
            }
            kinds.push(matches!(value, Expr::Text(_)));
        }
        kinds.extend(list.of);
        if kinds.windows(2).any(|k| k[0] != k[1]) {
            return fail(*at, format!("\"{name}\" has words and numbers in it. A list can only have one of them"));
        }
        let steps = |p: &Part| p.blocks.iter().any(|(_, _, lines)| gets_words(lines, name, &texts));
        let said = |p: &Part| p.dialog.iter().any(|d| crate::dialogs::any_lines(d, &mut |lines| gets_words(lines, name, &texts)));
        let texts = kinds.first().copied().unwrap_or_else(|| parts.iter().any(|p| steps(p) || said(p)));
        all.push(ListInfo { name: name.clone(), first, texts });
    }
    Ok(all)
}

/// Where the machine code finds a list.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Seen {
    pub start: *mut f32,
    pub count: usize,
}

/// Something to read for a list that is empty. Nobody writes here.
static NOTHING: f32 = 0.0;

impl Seen {
    pub fn of(list: &mut Vec<f32>) -> Self {
        let start = if list.is_empty() { (&raw const NOTHING).cast_mut() } else { list.as_mut_ptr() };
        Self { start, count: list.len() }
    }
}

/// Tidy numbers, like in every text.
fn shown(value: f32, texts: bool) -> String {
    if texts { words_of(value).to_string() } else { ((value as f64 * 100.0).round() / 100.0 + 0.0).to_string() }
}

/// The place in the list for a number from 1 on.
fn place(number: f32, count: usize) -> Option<usize> {
    (number >= 1.0).then(|| number as usize - 1).filter(|p| *p < count)
}

/// Does what [`Find`] says. The first value is the list.
///
/// # Safety
/// `ctx` belongs to the program that runs.
pub(crate) unsafe fn find(ctx: *mut Ctx, what: u32) -> f32 {
    let host = unsafe { &mut (*ctx).host };
    let values = std::mem::take(&mut host.values);
    let number = values[0] as usize;
    let list = &mut host.lists[number];
    let more = |i: usize| values.get(i).copied().unwrap_or(0.0);
    let one = more(1);
    let is = |w: Find| what == w as u32;
    let mut found = 0.0;
    match () {
        _ if is(Find::Place) => found = list.iter().position(|v| *v == one).map_or(0.0, |p| p as f32 + 1.0),
        _ if is(Find::Sum) => found = list.iter().sum(),
        _ if is(Find::Highest) => found = list.iter().copied().reduce(f32::max).unwrap_or(0.0),
        _ if is(Find::Lowest) => found = list.iter().copied().reduce(f32::min).unwrap_or(0.0),
        _ if is(Find::Join) => {
            let all: Vec<String> = list.iter().map(|v| shown(*v, one != 0.0)).collect();
            found = number_of(&all.join(", "));
        }
        _ if is(Find::Pick) => {
            if !list.is_empty() {
                let place = (one * list.len() as f32) as usize;
                found = list[place.min(list.len() - 1)];
            }
        }
        _ if is(Find::Add) && list.len() < MOST => {
            let at = if values.len() > 2 { (more(2).max(1.0) as usize - 1).min(list.len()) } else { list.len() };
            list.insert(at, one);
        }
        _ if is(Find::Remove) => {
            if let Some(place) = list.iter().position(|v| *v == one) {
                list.remove(place);
            }
        }
        _ if is(Find::RemoveAt) => {
            if let Some(place) = place(one, list.len()) {
                list.remove(place);
            }
        }
        _ if is(Find::Clear) => list.clear(),
        _ if is(Find::Sort) => {
            if more(2) != 0.0 {
                list.sort_by_cached_key(|v| words_of(*v).to_lowercase());
            } else {
                list.sort_by(f32::total_cmp);
            }
            if one != 0.0 {
                list.reverse();
            }
        }
        _ if is(Find::Shuffle) => {
            for i in (1..list.len()).rev() {
                let part = crate::compile::next_random(&mut host.random);
                list.swap(i, ((part * (i + 1) as f32) as usize).min(i));
            }
        }
        _ => {}
    }
    // It can be somewhere else in the memory now.
    host.seen[number] = Seen::of(list);
    host.values = values;
    host.values.clear();
    found
}
