//! State machines: `state idle`, with what happens in it, and when it goes on to another one.
//!
//! Before anything is checked, all states of a berry become one `every frame` of normal lines.
//! So they are compiled to the same machine code, and everything that works for scripts, like
//! going back in time or asking why, works for them.

use crate::Error;
use crate::read::{At, Expr, Line, Op, Part, Reader, Row, Rows, Setting, Token, What, When};

type Result<T> = std::result::Result<T, Error>;

fn fail<T>(at: At, message: impl Into<String>) -> Result<T> {
    Err(Error { at, message: message.into() })
}

/// A way from one state to another.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    /// Where it is written.
    pub at: At,
    /// Place in [`crate::KindInfo::states`]. None is from every other one.
    pub from: Option<usize>,
    pub to: usize,
}

/// One state as it is written.
#[derive(Clone, Debug)]
pub struct State {
    pub at: At,
    /// None for `any state`.
    pub name: Option<String>,
    /// What happens when it begins, in every frame, and when it ends.
    pub begin: Vec<Line>,
    pub frame: Vec<Line>,
    pub end: Vec<Line>,
    /// Where to, and when.
    pub ways: Vec<(At, String, Expr)>,
}

/// The value that says in which state it was when its lines ran last.
pub(crate) const INSIDE: &str = "state in";
/// In front of the name of a state, where no other value can be meant.
pub(crate) const NAMED: &str = "the state ";

fn name(text: &str) -> Expr {
    Expr::Name(text.into())
}

fn compare(op: Op, a: Expr, b: Expr) -> Expr {
    Expr::Op(op, a.into(), b.into())
}

fn is(value: &str, state: &str) -> Expr {
    compare(Op::Equal, name(value), Expr::Name(format!("{NAMED}{state}")))
}

/// Reads the lines under `state idle`. What touches it only in this state becomes a normal `touch`.
pub(crate) fn read_state(at: At, state: Option<String>, mut rows: Rows, blocks: &mut Vec<(At, When, Vec<Line>)>) -> Result<State> {
    let mut new = State { at, name: state, begin: Vec::new(), frame: Vec::new(), end: Vec::new(), ways: Vec::new() };
    loop {
        let whole = rows.rows;
        let Some((row, inside)) = rows.next()? else { return Ok(new) };
        let at = row.at;
        let mut r = Reader { at, tokens: &row.tokens };
        let lines = |inside: Rows| -> Result<Vec<Line>> {
            let lines = inside.lines()?;
            if lines.is_empty() { fail(at, "Nothing is inside this. Put the next lines further to the right") } else { Ok(lines) }
        };
        if let Some((to, when)) = way(row)? {
            if let Some(row) = inside.rows.first() {
                return fail(row.at, "This line starts too far to the right");
            }
            new.ways.push((at, to, when));
        } else if new.name.is_none() {
            return fail(at, "Under \"any state\" stand only ways to other states, like: go to hurt if health < 1");
        } else if r.word("start") {
            r.end()?;
            new.begin.extend(lines(inside)?);
        } else if r.word("end") {
            r.end()?;
            new.end.extend(lines(inside)?);
        } else if matches!(r.tokens, [Token::Name(a), Token::Name(b)] if a == "every" && b == "frame") {
            new.frame.extend(lines(inside)?);
        } else if r.word("every") {
            return fail(at, "In a state there is only \"every frame\". To wait a while, write: go to idle after 2");
        } else if r.word("touch") {
            let other = r.any_name("which berry, like: touch Coin")?;
            r.end()?;
            let only = is("state", new.name.as_ref().unwrap());
            blocks.push((at, When::Touch(other), vec![Line { at, what: What::If(only, lines(inside)?, Vec::new()) }]));
        } else if matches!(r.tokens, [Token::Name(_), Token::Sign("="), Token::Number(_) | Token::Text(_)]) || !r.word("else") {
            // Everything else happens once, when the state begins.
            let mut count = 1 + inside.rows.len();
            // An `else` belongs to its `if`.
            while matches!(whole.get(count), Some(r) if r.indent == row.indent && r.tokens[0] == Token::Name("else".into())) {
                count += 1 + whole[count + 1..].iter().take_while(|r| r.indent > row.indent).count();
            }
            new.begin.extend(Rows { rows: &whole[..count] }.lines()?);
            rows = Rows { rows: &whole[count..] };
        } else {
            return fail(at, "This else has no if above it");
        }
    }
}

/// `go to run if key right`, `go to idle after 0.5`, or both together.
fn way(row: &Row) -> Result<Option<(String, Expr)>> {
    let [Token::Name(go), Token::Name(to), rest @ ..] = &row.tokens[..] else { return Ok(None) };
    if go != "go" || to != "to" {
        return Ok(None);
    }
    let mut r = Reader { at: row.at, tokens: rest };
    let to = r.any_name("the next state, like: go to run if key right")?;
    let mut when = None;
    if r.word("after") {
        when = Some(compare(Op::MoreEqual, name("lasted"), r.expr()?));
    }
    if r.word("if") {
        let more = r.expr()?;
        when = Some(match when {
            Some(first) => compare(Op::And, first, more),
            None => more,
        });
    }
    r.end()?;
    match when {
        Some(when) => Ok(Some((to, when))),
        None => fail(row.at, format!("Say when it goes to {to}, like: go to {to} if ground, or: go to {to} after 0.5")),
    }
}

/// Puts all states of a berry together: gives it the setting `states` and one block that runs them.
/// The answer is every way between them.
pub(crate) fn connect(part: &mut Part) -> Result<Vec<Rule>> {
    let Some(first) = part.states.first().map(|s| s.at) else { return Ok(Vec::new()) };
    let mut names: Vec<String> = Vec::new();
    for (_, _, setting) in part.settings.iter().filter(|s| s.1 == "states") {
        if let Setting::Words(words) = setting {
            names.extend(words.iter().cloned());
        }
    }
    part.settings.retain(|s| s.1 != "states");
    // A state can be there twice: in a piece, and once more in the berry with what is different.
    let mut states: Vec<State> = Vec::new();
    let mut any: Vec<(At, String, Expr)> = Vec::new();
    for state in part.states.drain(..) {
        let Some(name) = &state.name else {
            any.extend(state.ways);
            continue;
        };
        if !names.contains(name) {
            names.push(name.clone());
        }
        match states.iter_mut().find(|s| s.name == state.name) {
            None => states.push(state),
            Some(old) => {
                old.begin.extend(state.begin);
                old.frame.extend(state.frame);
                old.end.extend(state.end);
                // What the berry says itself counts first.
                old.ways.splice(0..0, state.ways);
            }
        }
    }
    let place = |at: At, wanted: &String| match names.iter().position(|n| n == wanted) {
        Some(i) => Ok(i),
        None => fail(at, format!("There is no state called \"{wanted}\"{}", crate::check::guess(wanted, names.iter().map(String::as_str)))),
    };
    let mut rules = Vec::new();
    for (at, to, _) in &any {
        rules.push(Rule { at: *at, from: None, to: place(*at, to)? });
    }
    for state in &states {
        let from = Some(place(state.at, state.name.as_ref().unwrap())?);
        for (at, to, _) in &state.ways {
            rules.push(Rule { at: *at, from, to: place(*at, to)? });
        }
    }

    // The first way that is open is taken.
    let chain = |ways: Vec<(At, String, Expr)>, last: Vec<Line>| {
        ways.into_iter().rev().fold(last, |no, (at, to, when)| {
            let go = What::Set(None, "state".into(), None, Expr::Name(format!("{NAMED}{to}")));
            vec![Line { at, what: What::If(when, vec![Line { at, what: go }], no) }]
        })
    };
    // For each state its lines, but only for the state in this value.
    let choose = |value: &str, all: Vec<(At, String, Vec<Line>)>| {
        all.into_iter().filter(|s| !s.2.is_empty()).rev().fold(Vec::new(), |no, (at, state, lines)| {
            vec![Line { at, what: What::If(is(value, &state), lines, no) }]
        })
    };
    let (mut ways, mut begins, mut frames, mut ends) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for state in states {
        let name = state.name.unwrap();
        ways.push((state.at, name.clone(), chain(state.ways, Vec::new())));
        begins.push((state.at, name.clone(), state.begin));
        frames.push((state.at, name.clone(), state.frame));
        ends.push((state.at, name, state.end));
    }
    // From any state: not into the one where it is already.
    let any = any.into_iter().map(|(at, to, when)| {
        let other = compare(Op::NotEqual, name("state"), Expr::Name(format!("{NAMED}{to}")));
        (at, to, compare(Op::And, other, when))
    });
    let go = chain(any.collect(), choose("state", ways));
    let mut change = choose(INSIDE, ends);
    change.push(Line { at: first, what: What::Set(None, INSIDE.into(), None, name("state")) });
    change.push(Line { at: first, what: What::Set(None, "lasted".into(), None, Expr::Number(0.0)) });
    change.extend(choose("state", begins));
    let mut lines = Vec::new();
    if !go.is_empty() {
        // One that was changed by something else begins first.
        lines.push(Line { at: first, what: What::If(compare(Op::Equal, name(INSIDE), name("state")), go, Vec::new()) });
    }
    lines.push(Line { at: first, what: What::If(compare(Op::NotEqual, name(INSIDE), name("state")), change, Vec::new()) });
    lines.extend(choose("state", frames));
    part.settings.push((first, "states".into(), Setting::Words(names)));
    part.blocks.push((first, When::Frame, lines));
    Ok(rules)
}
