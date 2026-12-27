//! Talking characters: `dialog Meeting`, with what is said, and what the player can answer.
//!
//! A dialog is cut into steps. Each step runs until somebody says something or has to choose,
//! and writes down which step comes after that. So the whole state of a talk is a few numbers,
//! and going back in time or saving works like for all other values.

use crate::Error;
use crate::read::{At, Expr, Line, Part, Reader, Row, Rows, Token, What, read};

type Result<T> = std::result::Result<T, Error>;

fn fail<T>(at: At, message: impl Into<String>) -> Result<T> {
    Err(Error { at, message: message.into() })
}

/// The most answers that can be chosen from.
pub(crate) const MOST: usize = 8;

/// The berries of the box. A game can have its own ones with these names.
pub const BERRIES: [&str; 5] = ["TalkBox", "TalkName", "TalkText", "TalkMore", "TalkChoice"];

/// One line of a dialog.
#[derive(Clone, Debug)]
pub enum Said {
    /// The words, and who says them.
    Say(At, Expr, Option<Expr>),
    /// A question, who asks, and the answers: their words, when they are there, and what happens then.
    Choose(At, Option<Expr>, Option<Expr>, Vec<Answer>),
    If(At, Expr, Vec<Said>, Vec<Said>),
    Line(Line),
}

#[derive(Clone, Debug)]
pub struct Answer {
    pub at: At,
    pub words: Expr,
    pub only_if: Option<Expr>,
    pub then: Vec<Said>,
}

fn by(r: &mut Reader) -> Result<Option<Expr>> {
    if r.word("by") { r.expr().map(Some) } else { Ok(None) }
}

pub(crate) fn said(mut rows: Rows) -> Result<Vec<Said>> {
    let mut all: Vec<Said> = Vec::new();
    loop {
        let whole = rows.rows;
        let Some((row, inside)) = rows.next()? else { return Ok(all) };
        let at = row.at;
        let mut r = Reader { at, tokens: &row.tokens };
        let value = matches!(row.tokens.get(1), Some(Token::Sign("=" | "+=" | "-=" | "*=" | "/=" | ".")));
        if value {
            all.push(Said::Line(one(&whole[..1 + inside.rows.len()])?));
        } else if r.word("say") {
            let words = r.expr()?;
            all.push(Said::Say(at, words, by(&mut r)?));
            r.end()?;
            if let Some(row) = inside.rows.first() {
                return fail(row.at, "This line starts too far to the right");
            }
        } else if r.word("choose") {
            let question = if r.tokens.is_empty() { None } else { Some(r.expr()?) };
            let who = by(&mut r)?;
            r.end()?;
            all.push(Said::Choose(at, question, who, answers(at, inside)?));
        } else if r.word("if") {
            let check = r.expr()?;
            r.end()?;
            all.push(Said::If(at, check, some(at, inside)?, Vec::new()));
        } else if r.word("else") {
            // It belongs to the last branch of the `if` right above it.
            let mut place = &mut all;
            let place = loop {
                match place.last_mut() {
                    Some(Said::If(_, _, _, no)) if no.is_empty() => break Some(no),
                    Some(Said::If(_, _, _, no)) if matches!(no[..], [Said::If(..)]) => place = no,
                    _ => break None,
                }
            };
            let Some(place) = place else { return fail(at, "This else has no if above it") };
            if r.word("if") {
                let check = r.expr()?;
                r.end()?;
                place.push(Said::If(at, check, some(at, inside)?, Vec::new()));
            } else {
                r.end()?;
                *place = some(at, inside)?;
            }
        } else {
            let line = one(&whole[..1 + inside.rows.len()])?;
            if matches!(line.what, What::Let(..)) {
                return fail(at, "\"let\" is forgotten when somebody says the next thing. Use a value under \"game\"");
            }
            all.push(Said::Line(line));
        }
    }
}

/// Is this true for some of the lines in a dialog?
pub(crate) fn any_lines(said: &[Said], check: &mut impl FnMut(&[Line]) -> bool) -> bool {
    said.iter().any(|s| match s {
        Said::Line(line) => check(std::slice::from_ref(line)),
        Said::If(_, _, a, b) => any_lines(a, check) || any_lines(b, check),
        Said::Choose(_, _, _, answers) => answers.iter().any(|a| any_lines(&a.then, check)),
        Said::Say(..) => false,
    })
}

fn some(at: At, inside: Rows) -> Result<Vec<Said>> {
    let all = said(inside)?;
    if all.is_empty() { fail(at, "Nothing is inside this. Put the next lines further to the right") } else { Ok(all) }
}

/// A line that is not about talking.
fn one(rows: &[Row]) -> Result<Line> {
    Ok(Rows { rows }.lines()?.remove(0))
}

fn answers(at: At, mut inside: Rows) -> Result<Vec<Answer>> {
    let mut all = Vec::new();
    while let Some((row, then)) = inside.next()? {
        let mut r = Reader { at: row.at, tokens: &row.tokens };
        if !matches!(row.tokens[0], Token::Text(_)) {
            return fail(row.at, "Under choose, write each answer in quotes, and under it what happens then");
        }
        let words = r.expr()?;
        let only_if = if r.word("if") { Some(r.expr()?) } else { None };
        r.end()?;
        all.push(Answer { at: row.at, words, only_if, then: said(then)? });
    }
    match all.len() {
        0 => fail(at, "Under choose, write each answer in quotes, like: \"Yes\""),
        n if n > MOST => fail(all[MOST].at, format!("There can be at most {MOST} answers")),
        _ => Ok(all),
    }
}

/// How the box looks if the game does not say it.
pub(crate) fn ready_made(parts: &[Part]) -> Result<Vec<Part>> {
    let game = parts.iter().find(|p| p.name.is_none());
    let size = game.and_then(|g| g.settings.iter().find(|s| s.1 == "size"));
    let [w, h] = match size {
        Some((_, _, crate::read::Setting::Numbers(n))) if n.len() == 2 => [n[0], n[1]],
        _ => crate::GameInfo::default().size,
    };
    let wide = (w - 32.0).min(840.0).round();
    let high = (h * 0.26).clamp(96.0, 200.0).round();
    let letters = (h / 30.0).clamp(12.0, 28.0).round();
    let (middle, edge) = ((h * -0.5 + high * 0.5 + 16.0).round(), (letters * 1.2).round());
    let top = middle + high * 0.5;
    let left = wide * -0.5 + edge;
    let answer = (letters * 1.9).round();
    let text = format!(
        "berry TalkBox\n  round 14\n  color 24 25 31 240\n  size {wide} {high}\n  fixed bottom\n  clear\n  always\n  layer 900\n  y = {middle}\n\
berry TalkName\n  text \"{{talk.name}}\"\n  align left\n  color 190 232 80\n  size {}\n  fixed bottom\n  clear\n  always\n  layer 901\n  x = {left}\n  y = {}\n\
berry TalkText\n  text \"{{talk.words}}\"\n  align left\n  color 240 240 244\n  size {letters}\n  wide {}\n  letters 45\n  fixed bottom\n  clear\n  always\n  layer 901\n  x = {left}\n  y = {}\n  every frame\n    if pressed space or pressed enter or pressed mouse\n      if ready\n        talk.next = 1\n      else\n        shown = 9999\n\
berry TalkMore\n  round 9\n  color 190 232 80\n  size {} {}\n  fixed bottom\n  clear\n  always\n  layer 901\n  x = {}\n  y = {}\n\
berry TalkChoice\n  words = \"\"\n  number = 0\n  label \"{{words}}\"\n  choice\n  round 10\n  color 52 54 64 250\n  size {} {answer}\n  fixed bottom\n  clear\n  always\n  layer 902\n  y = {}\n  every frame\n    if clicked\n      talk.picked = number\n",
        (letters * 0.85).round(),
        top - letters * 1.1,
        wide - edge * 2.0,
        top - letters * 2.5,
        letters * 0.5,
        letters * 0.5,
        wide * 0.5 - edge,
        middle - high * 0.5 + letters * 0.9,
        (wide * 0.62).round(),
        top + answer * 0.5 + 10.0,
    );
    let mut new = read(usize::MAX, &text)?;
    new.retain(|p| !parts.iter().any(|own| !own.level && own.name == p.name));
    Ok(new)
}
