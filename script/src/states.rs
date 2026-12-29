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
    /// The state that it is written in.
    pub outer: Option<String>,
    /// What happens when it begins, in every frame, and when it ends.
    pub begin: Vec<Line>,
    pub frame: Vec<Line>,
    pub end: Vec<Line>,
    pub ways: Vec<Way>,
}

/// `go to idle after 0.5 if ground`
#[derive(Clone, Debug)]
pub struct Way {
    at: At,
    to: String,
    after: Option<Expr>,
    when: Option<Expr>,
}

/// What a berry gets for its states.
pub(crate) struct Machine {
    pub rules: Vec<Rule>,
    pub outer: Vec<Option<usize>>,
    /// Hidden values, and what they are at first.
    pub values: Vec<(String, f32)>,
}

/// The value that says in which state it was when its lines ran last.
pub(crate) const INSIDE: &str = "state in";
/// The state before that, while it changes. Only if there are states inside states.
const LEFT: &str = "state left";
/// In front of the name of a state with others in it: for how many seconds it is in one of them.
const CLOCK: &str = "lasted in ";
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

/// Reads the lines under `state idle`, also other states in it. What touches it only in this state becomes
/// a normal `touch`.
pub(crate) fn read_state(
    at: At, state: Option<String>, outer: Option<String>, mut rows: Rows, blocks: &mut Vec<(At, When, Vec<Line>)>, all: &mut Vec<State>,
) -> Result<()> {
    let place = all.len();
    all.push(State { at, name: state.clone(), outer, begin: Vec::new(), frame: Vec::new(), end: Vec::new(), ways: Vec::new() });
    let mut new = all[place].clone();
    loop {
        let whole = rows.rows;
        let Some((row, inside)) = rows.next()? else {
            all[place] = new;
            return Ok(());
        };
        let at = row.at;
        let mut r = Reader { at, tokens: &row.tokens };
        let lines = |inside: Rows| -> Result<Vec<Line>> {
            let lines = inside.lines()?;
            if lines.is_empty() { fail(at, "Nothing is inside this. Put the next lines further to the right") } else { Ok(lines) }
        };
        if let Some(way) = way(row)? {
            if let Some(row) = inside.rows.first() {
                return fail(row.at, "This line starts too far to the right");
            }
            new.ways.push(way);
        } else if new.name.is_none() {
            return fail(at, "Under \"any state\" stand only ways to other states, like: go to hurt if health < 1");
        } else if matches!(r.tokens, [Token::Name(a), Token::Name(_)] if a == "state") {
            r.tokens = &r.tokens[1..];
            let name = r.new_name("a name for the state, like: state run")?;
            read_state(at, Some(name), new.name.clone(), inside, blocks, all)?;
        } else if matches!(r.tokens, [Token::Name(a), Token::Name(b)] if a == "any" && b == "state") {
            return fail(at, "This is not needed here: a \"go to\" right under the outer state works from every state inside it");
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
fn way(row: &Row) -> Result<Option<Way>> {
    let [Token::Name(go), Token::Name(to), rest @ ..] = &row.tokens[..] else { return Ok(None) };
    if go != "go" || to != "to" {
        return Ok(None);
    }
    let mut r = Reader { at: row.at, tokens: rest };
    let to = r.any_name("the next state, like: go to run if key right")?;
    let after = if r.word("after") { Some(r.expr()?) } else { None };
    let when = if r.word("if") { Some(r.expr()?) } else { None };
    r.end()?;
    if after.is_none() && when.is_none() {
        return fail(row.at, format!("Say when it goes to {to}, like: go to {to} if ground, or: go to {to} after 0.5"));
    }
    Ok(Some(Way { at: row.at, to, after, when }))
}

/// Puts all states of a berry together: gives it the setting `states` and one block that runs them.
pub(crate) fn connect(part: &mut Part) -> Result<Machine> {
    let first = part.states.first().expect("only for berries with states").at;
    let mut names: Vec<String> = Vec::new();
    for (_, _, setting) in part.settings.iter().filter(|s| s.1 == "states") {
        if let Setting::Words(words) = setting {
            names.extend(words.iter().cloned());
        }
    }
    part.settings.retain(|s| s.1 != "states");
    // A state can be there twice: in a piece, and once more in the berry with what is different.
    let mut states: Vec<State> = Vec::new();
    let mut any: Vec<Way> = Vec::new();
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
                if let (Some(a), Some(b)) = (&old.outer, &state.outer)
                    && a != b
                {
                    return fail(state.at, format!("\"{name}\" is inside \"{a}\" and also inside \"{b}\". Give one of them another name"));
                }
                old.outer = old.outer.take().or(state.outer);
                old.begin.extend(state.begin);
                old.frame.extend(state.frame);
                old.end.extend(state.end);
                // What the berry says itself counts first.
                old.ways.splice(0..0, state.ways);
            }
        }
    }

    // Everything inside a state comes before it, without a gap. So being in it is a question about two numbers,
    // and the first number of all is the state where the berry begins.
    let outer_of = |name: &str| states.iter().find(|s| s.name.as_deref() == Some(name)).and_then(|s| s.outer.clone());
    let mut order: Vec<String> = Vec::new();
    fn put(name: &str, all: &[(String, Option<String>)], order: &mut Vec<String>) {
        for (inside, _) in all.iter().filter(|s| s.1.as_deref() == Some(name)) {
            put(inside, all, order);
        }
        order.push(name.into());
    }
    let pairs: Vec<(String, Option<String>)> = names.iter().map(|n| (n.clone(), outer_of(n))).collect();
    for (name, _) in pairs.iter().filter(|p| p.1.is_none()) {
        put(name, &pairs, &mut order);
    }
    if let Some(lost) = states.iter().find(|s| !order.contains(s.name.as_ref().unwrap())) {
        return fail(lost.at, format!("\"{}\" is inside itself", lost.name.as_ref().unwrap()));
    }
    let names = order;
    let place = |at: At, wanted: &String| match names.iter().position(|n| n == wanted) {
        Some(i) => Ok(i),
        None => fail(at, format!("There is no state called \"{wanted}\"{}", crate::check::guess(wanted, names.iter().map(String::as_str)))),
    };
    let mut rules = Vec::new();
    for way in &any {
        rules.push(Rule { at: way.at, from: None, to: place(way.at, &way.to)? });
    }
    for state in &states {
        let from = Some(place(state.at, state.name.as_ref().unwrap())?);
        for way in &state.ways {
            rules.push(Rule { at: way.at, from, to: place(way.at, &way.to)? });
        }
    }
    let nested = states.iter().any(|s| s.outer.is_some());
    let outer = if nested { names.iter().map(|n| outer_of(n).and_then(|o| names.iter().position(|n| *n == o))).collect() } else { Vec::new() };
    states.sort_by_key(|s| names.iter().position(|n| Some(n) == s.name.as_ref()));

    let has_inside = |name: &str| pairs.iter().any(|p| p.1.as_deref() == Some(name));
    let (whole, single): (Vec<State>, Vec<State>) = states.into_iter().partition(|s| has_inside(s.name.as_ref().unwrap()));
    let timed: Vec<String> = whole.iter().filter(|s| s.ways.iter().any(|w| w.after.is_some())).filter_map(|s| s.name.clone()).collect();
    let line = |at: At, what: What| Line { at, what };
    let set = |value: &str, to: Expr| What::Set(None, value.into(), None, to);
    let when = |at: At, yes: Expr, lines: Vec<Line>| line(at, What::If(yes, lines, Vec::new()));

    // The first way that is open is taken. `lasted` counts for `after`.
    let chain = |ways: Vec<Way>, lasted: &str, stays: bool, last: Vec<Line>| {
        ways.into_iter().rev().fold(last, |no, way| {
            let there = Expr::Name(format!("{NAMED}{}", way.to));
            // From more than one state: not into the one where it is already.
            let other = stays.then(|| compare(Op::NotEqual, name("state"), there.clone()));
            let after = way.after.map(|e| compare(Op::MoreEqual, name(lasted), e));
            let yes = [other, after, way.when].into_iter().flatten().reduce(|a, b| compare(Op::And, a, b)).expect("it says when");
            vec![line(way.at, What::If(yes, vec![line(way.at, set("state", there))], no))]
        })
    };
    // For each state its lines, but only for the state in this value.
    let choose = |value: &str, all: Vec<(At, String, Vec<Line>)>| {
        all.into_iter().filter(|s| !s.2.is_empty()).rev().fold(Vec::new(), |no, (at, state, lines)| {
            vec![line(at, What::If(is(value, &state), lines, no))]
        })
    };
    let (mut ways, mut begins, mut frames, mut ends) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for state in single {
        let name = state.name.unwrap();
        ways.push((state.at, name.clone(), state.outer, chain(state.ways, "lasted", false, Vec::new())));
        begins.push((state.at, name.clone(), state.begin));
        frames.push((state.at, name.clone(), state.frame));
        ends.push((state.at, name, state.end));
    }
    let mut change = choose(INSIDE, ends);
    let (mut clocks, mut outer_begins, mut outer_frames) = (Vec::new(), Vec::new(), Vec::new());
    let not = |value: &str, state: &str| compare(Op::NotEqual, name(value), Expr::Name(format!("{NAMED}{state}")));
    // From the inside to the outside.
    for state in whole {
        let (at, me) = (state.at, state.name.unwrap());
        let clock = format!("{CLOCK}{me}");
        let inside = ways.extract_if(.., |w| w.2.as_ref() == Some(&me)).map(|w| (w.0, w.1, w.3)).collect();
        ways.push((at, me.clone(), state.outer, chain(state.ways, &clock, true, choose("state", inside))));
        if !state.end.is_empty() {
            change.push(when(at, compare(Op::And, is(INSIDE, &me), not("state", &me)), state.end));
        }
        let mut begin = state.begin;
        if timed.contains(&me) {
            begin.insert(0, line(at, set(&clock, Expr::Number(0.0))));
            clocks.push(when(at, is("state", &me), vec![line(at, set(&clock, compare(Op::Add, name(&clock), name("dt"))))]));
        }
        if !begin.is_empty() {
            outer_begins.insert(0, when(at, compare(Op::And, is(INSIDE, &me), not(LEFT, &me)), begin));
        }
        if !state.frame.is_empty() {
            outer_frames.insert(0, when(at, is(INSIDE, &me), state.frame));
        }
    }
    let go = chain(any, "lasted", true, choose("state", ways.into_iter().map(|w| (w.0, w.1, w.3)).collect()));
    if !outer_begins.is_empty() {
        change.push(line(first, set(LEFT, name(INSIDE))));
    }
    change.push(line(first, set(INSIDE, name("state"))));
    change.push(line(first, set("lasted", Expr::Number(0.0))));
    let mut values: Vec<(String, f32)> = timed.iter().map(|n| (format!("{CLOCK}{n}"), 0.0)).collect();
    if !outer_begins.is_empty() {
        values.push((LEFT.into(), -1.0));
    }
    // What it is in now, also if one of these lines goes on to another state at once.
    change.extend(outer_begins);
    change.extend(choose(INSIDE, begins));
    let mut lines = clocks;
    if !go.is_empty() {
        // One that was changed by something else begins first.
        lines.push(when(first, compare(Op::Equal, name(INSIDE), name("state")), go));
    }
    lines.push(when(first, compare(Op::NotEqual, name(INSIDE), name("state")), change));
    lines.extend(outer_frames);
    lines.extend(choose(INSIDE, frames));
    part.settings.push((first, "states".into(), Setting::Words(names)));
    part.blocks.push((first, When::Frame, lines));
    Ok(Machine { rules, outer, values })
}
