//! Reads script text into a tree. Knows how things are written, not what the names mean.

use crate::effects::{self, Ask};
use crate::Clip;
use crate::tiles::Tile;
use crate::{Error, KEYS};

/// Which file and line something was written on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct At {
    pub file: usize,
    pub line: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Less,
    LessEqual,
    More,
    MoreEqual,
    Equal,
    NotEqual,
    And,
    Or,
}

#[derive(Clone, Debug)]
pub enum Expr {
    Number(f32),
    /// Words in quotes. They can have values in { }.
    Text(String),
    Name(String),
    /// `other.speed` or `Player.x`
    Of(String, String),
    Call(String, Vec<Expr>),
    /// `scores[1]`
    Item(String, Box<Expr>),
    /// Is this key down? With `true`: was it pressed just now?
    Key(usize, bool),
    /// The same for something that the game gave a name, like `key jump`.
    Action(String, bool),
    Minus(Box<Expr>),
    Not(Box<Expr>),
    Op(Op, Box<Expr>, Box<Expr>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Sound {
    /// One of the ready made sounds, like `coin`.
    Ready(String),
    /// A .wav file, seen from the folder of the game.
    File(String),
}

#[derive(Clone, Debug)]
pub enum Piece {
    Text(String),
    Value(Expr),
}

#[derive(Clone, Debug)]
pub enum What {
    Let(String, Expr),
    /// Owner (`other` in `other.speed`), name, `+` in `+=`, new value.
    Set(Option<String>, String, Option<Op>, Expr),
    If(Expr, Vec<Line>, Vec<Line>),
    Repeat(Expr, Vec<Line>),
    /// A name for each value, maybe one for its place, and the list.
    Each(String, Option<String>, String, Vec<Line>),
    List(String, crate::lists::Change),
    /// `scores[1] += 5`
    SetItem(String, Expr, Option<Op>, Expr),
    Make(String, Vec<(At, String, Expr)>),
    /// How big one square is, the top left corner, and the rows of letters.
    Map(f32, [Expr; 2], Vec<(At, String)>),
    /// `map "cave.tmx" 48 at 0, 0`: the file, how big one square is, and the top left corner.
    Land(String, Option<f32>, [Expr; 2]),
    /// The same, when it is known what is in the file.
    Spread(Box<crate::outside::Spread>),
    Remove(String),
    RemoveAll(String),
    Show(Vec<Piece>),
    /// Sound, volume, pitch, and true if it comes from the place of the berry.
    /// The last one is the group whose volume counts too, like `voices`.
    Play(Sound, Expr, Expr, bool, Option<String>),
    /// Moves an own value softly: its name, where to, in how many seconds, and how.
    /// `None` in front, or what stands before the dot, like the camera.
    Glide(Option<String>, String, Expr, Expr, Glide),
    /// File and volume.
    Music(String, Expr),
    StopMusic,
    Tie(Knot),
    /// Cuts everything that this berry is tied with, or with true the other one.
    Untie(bool),
    /// This berry goes its own way again, or with true the other one.
    Unstick(bool),
    /// An animation with bones. With true only once.
    /// How: once, and staying at its end.
    /// With once, with stay, and how many seconds it takes to get there.
    Animate(String, bool, bool, Option<Expr>),
    StopAnimation,
    GoTo(String),
    NextLevel,
    /// The level, or with true the whole game.
    Restart(bool),
    /// Begins this dialog.
    Talk(String),
    StopTalking,
    /// Something for the eye: particles, shake, flash and fade.
    Ask(Ask),
}

/// How a value gets from one number to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glide {
    /// Starts and stops slowly.
    Soft,
    Straight,
    /// Falls to its end and jumps there a few times.
    Bounce,
    /// Shoots a bit over its end and comes back.
    Spring,
    /// Starts slowly.
    Faster,
    /// Stops slowly.
    Slower,
    /// Waits, and is there at once.
    Jump,
}

/// `tie to other rope 80`
#[derive(Clone, Debug)]
pub struct Knot {
    /// The berry that was just made, if this stands under its `make`. Otherwise this berry is tied.
    pub new: Option<String>,
    pub to: String,
    pub how: Tying,
    pub long: Option<Expr>,
    pub strength: Option<Expr>,
    pub at: Option<[Expr; 2]>,
    /// How many times the weight of a berry it can hold.
    pub breaks: Option<Expr>,
    /// With a colour it can be seen.
    pub color: Option<[Expr; 3]>,
    pub thick: Option<Expr>,
    /// How far a hinge turns, or how far something slides.
    pub limit: Option<[Expr; 2]>,
}

/// How two berries are tied to each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tying {
    Rope,
    Rod,
    Spring,
    Hinge,
    /// It moves only along one line.
    Slide,
    /// Both are like one thing, until it breaks.
    Weld,
    /// Not a knot: it moves with the other one, its parent.
    Stick,
    /// The same for a `make` inside of a `make`. Its values say where the parent sees it. The parent was
    /// made so many before it.
    Child(usize),
}

/// One instruction.
#[derive(Clone, Debug)]
pub struct Line {
    pub at: At,
    pub what: What,
}

#[derive(Clone, Debug)]
pub enum When {
    Start,
    Frame,
    Seconds(Expr),
    /// For each part of an endless world: its width and height.
    Area([f32; 2]),
    Touch(String),
}

#[derive(Clone, Debug)]
pub enum Setting {
    Words(Vec<String>),
    Text(String),
    Numbers(Vec<f32>),
    Tile(Tile),
    Clip(Clip),
    Track(crate::tracks::Track),
    /// `10 to 0`
    Range(Vec<f32>, Vec<f32>),
    /// `slider volume 0 to 1`
    Widget(crate::widgets::Written),
    /// `list scores 5, 3, 1`
    List(crate::lists::Written),
    /// `"wave.wgsl" speed power`
    File(String, Vec<String>),
}

/// Settings that are only one word.
pub(crate) const FLAGS: [&str; 15] = ["swims", "motor", "shadow", "relief", "water", "stands", "solid", "platform", "physics", "turns", "fixed", "always", "choice", "endless", "clear"];

/// The `game` part, one `berry`, one `piece` or one `level`.
#[derive(Clone, Debug)]
pub struct Part {
    pub at: At,
    /// None for `game`.
    pub name: Option<String>,
    pub level: bool,
    /// Something that berries can use.
    pub piece: bool,
    /// Only for a `language`: the place, the words as the game has them, and in this language.
    pub language: Option<Vec<(At, String, String)>>,
    /// True for an `effect`.
    pub effect: bool,
    /// Only for a `dialog`: what is said in it.
    pub dialog: Option<Vec<crate::dialogs::Said>>,
    pub settings: Vec<(At, String, Setting)>,
    pub values: Vec<(At, String, Expr)>,
    pub blocks: Vec<(At, When, Vec<Line>)>,
    /// Every `state`, with what happens in it.
    pub states: Vec<crate::states::State>,
    /// How the `start` parts are written, to notice when they change.
    pub start: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Token {
    Number(f32),
    Name(String),
    Text(String),
    Sign(&'static str),
}

pub(crate) struct Row {
    pub at: At,
    pub indent: usize,
    pub tokens: Vec<Token>,
}

const SIGNS: [&str; 24] = [
    "+=", "-=", "*=", "/=", "==", "!=", "<=", ">=", "<", ">", "=", "+", "-", "*", "/", "%", "(", ")",
    ",", ".", "{", "}", "[", "]",
];

/// Words that mean something in the language and can not be used as names.
pub(crate) const RESERVED: [&str; 24] = [
    "play", "game", "berry", "let", "if", "else", "repeat", "make", "remove", "all", "show", "me", "other",
    "and", "or", "not", "key", "pressed", "every", "start", "touch", "true", "false", "dt",
];

type Result<T> = std::result::Result<T, Error>;

fn fail<T>(at: At, message: impl Into<String>) -> Result<T> {
    Err(Error { at, message: message.into() })
}

pub(crate) fn tokens(at: At, text: &str) -> Result<Vec<Token>> {
    let mut found = Vec::new();
    let mut rest = text;
    loop {
        rest = rest.trim_start();
        let Some(first) = rest.chars().next() else { return Ok(found) };
        if first == '#' {
            return Ok(found);
        }
        let digit_next = rest.chars().nth(1).is_some_and(|c| c.is_ascii_digit());
        if first.is_ascii_digit() || (first == '.' && digit_next) {
            let mut end = rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len());
            // Leaves the dot in "3." alone; "3.5" is one number.
            if rest[..end].ends_with('.') {
                end -= 1;
            }
            match rest[..end].parse() {
                Ok(n) => found.push(Token::Number(n)),
                Err(_) => return fail(at, format!("\"{}\" is not a number", &rest[..end])),
            }
            rest = &rest[end..];
        } else if first.is_alphabetic() || first == '_' {
            let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(rest.len());
            found.push(Token::Name(rest[..end].into()));
            rest = &rest[end..];
        } else if first == '"' {
            let Some(end) = rest[1..].find('"') else {
                return fail(at, "This text has no closing \"");
            };
            found.push(Token::Text(rest[1..=end].into()));
            rest = &rest[end + 2..];
        } else if let Some(sign) = SIGNS.iter().find(|s| rest.starts_with(**s)) {
            found.push(Token::Sign(sign));
            rest = &rest[sign.len()..];
        } else {
            return fail(at, format!("I do not know the sign \"{first}\""));
        }
    }
}

pub(crate) fn rows(file: usize, text: &str) -> Result<Vec<Row>> {
    let mut rows = Vec::new();
    for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let at = At { file, line: i + 1 };
        let tokens = tokens(at, line)?;
        if tokens.is_empty() {
            continue;
        }
        let space = &line[..line.len() - line.trim_start().len()];
        // A tab counts as 4 spaces.
        let indent = space.chars().map(|c| if c == '\t' { 4 } else { 1 }).sum();
        rows.push(Row { at, indent, tokens });
    }
    Ok(rows)
}

/// Reads the tokens of one line from left to right.
pub(crate) struct Reader<'a> {
    pub at: At,
    pub tokens: &'a [Token],
}

impl<'a> Reader<'a> {
    fn peek_sign(&self, sign: &str) -> bool {
        matches!(self.tokens.first(), Some(Token::Sign(s)) if *s == sign)
    }

    pub fn sign(&mut self, sign: &str) -> bool {
        let yes = self.peek_sign(sign);
        if yes {
            self.tokens = &self.tokens[1..];
        }
        yes
    }

    pub fn word(&mut self, word: &str) -> bool {
        let yes = matches!(self.tokens.first(), Some(Token::Name(n)) if n == word);
        if yes {
            self.tokens = &self.tokens[1..];
        }
        yes
    }

    pub fn any_name(&mut self, wanted: &str) -> Result<String> {
        match self.tokens.first() {
            Some(Token::Name(n)) => {
                self.tokens = &self.tokens[1..];
                Ok(n.clone())
            }
            _ => fail(self.at, format!("I expected {wanted} here{}", self.seen())),
        }
    }

    /// A name the user may choose.
    pub fn new_name(&mut self, wanted: &str) -> Result<String> {
        let name = self.any_name(wanted)?;
        if RESERVED.contains(&name.as_str()) {
            return fail(self.at, format!("\"{name}\" is a word of the language. Choose another name"));
        }
        Ok(name)
    }

    /// Levels can also have a number as their name.
    fn level_name(&mut self) -> Result<String> {
        if let Some(Token::Number(n)) = self.tokens.first() {
            self.tokens = &self.tokens[1..];
            return Ok(n.to_string());
        }
        self.new_name("the name of a level, like: Cave")
    }

    fn seen(&self) -> String {
        match self.tokens.first() {
            None => ", but the line ended".into(),
            Some(Token::Number(n)) => format!(", but found {n}"),
            Some(Token::Name(n)) => format!(", but found \"{n}\""),
            Some(Token::Text(t)) => format!(", but found the text \"{t}\""),
            Some(Token::Sign(s)) => format!(", but found \"{s}\""),
        }
    }

    pub fn end(&self) -> Result<()> {
        if self.tokens.is_empty() {
            return Ok(());
        }
        fail(self.at, format!("I expected the line to end here{}", self.seen()))
    }

    pub fn expr(&mut self) -> Result<Expr> {
        let mut left = self.and()?;
        while self.word("or") {
            left = Expr::Op(Op::Or, left.into(), self.and()?.into());
        }
        Ok(left)
    }

    fn and(&mut self) -> Result<Expr> {
        let mut left = self.not()?;
        while self.word("and") {
            left = Expr::Op(Op::And, left.into(), self.not()?.into());
        }
        Ok(left)
    }

    fn not(&mut self) -> Result<Expr> {
        if self.word("not") {
            return Ok(Expr::Not(self.not()?.into()));
        }
        let left = self.sum()?;
        let Some(op) = self.compare() else {
            if self.peek_sign("=") {
                return fail(self.at, "To compare, write == with two signs");
            }
            return Ok(left);
        };
        let right = self.sum()?;
        if self.compare().is_some() {
            return fail(self.at, "Compare two things at a time, like: x > 0 and x < 10");
        }
        Ok(Expr::Op(op, left.into(), right.into()))
    }

    /// The sign that sets a value: `=`, or one like `+=` with what it does.
    fn change(&mut self) -> Option<Option<Op>> {
        let signs = [("=", None), ("+=", Some(Op::Add)), ("-=", Some(Op::Sub)), ("*=", Some(Op::Mul)), ("/=", Some(Op::Div))];
        signs.into_iter().find(|(sign, _)| self.sign(sign)).map(|s| s.1)
    }

    fn compare(&mut self) -> Option<Op> {
        let ops = [
            ("<", Op::Less),
            ("<=", Op::LessEqual),
            (">", Op::More),
            (">=", Op::MoreEqual),
            ("==", Op::Equal),
            ("!=", Op::NotEqual),
        ];
        ops.into_iter().find(|(sign, _)| self.sign(sign)).map(|(_, op)| op)
    }

    fn sum(&mut self) -> Result<Expr> {
        let mut left = self.product()?;
        loop {
            let op = match () {
                _ if self.sign("+") => Op::Add,
                _ if self.sign("-") => Op::Sub,
                _ => return Ok(left),
            };
            left = Expr::Op(op, left.into(), self.product()?.into());
        }
    }

    fn product(&mut self) -> Result<Expr> {
        let mut left = self.single()?;
        loop {
            let op = match () {
                _ if self.sign("*") => Op::Mul,
                _ if self.sign("/") => Op::Div,
                _ if self.sign("%") => Op::Rem,
                _ => return Ok(left),
            };
            left = Expr::Op(op, left.into(), self.single()?.into());
        }
    }

    /// The place in `scores[1]`, after the first sign.
    fn place(&mut self) -> Result<Expr> {
        let place = self.expr()?;
        if !self.sign("]") {
            return fail(self.at, format!("I expected a closing ] here{}", self.seen()));
        }
        Ok(place)
    }

    pub fn single(&mut self) -> Result<Expr> {
        if self.sign("-") {
            return Ok(match self.single()? {
                Expr::Number(n) => Expr::Number(-n),
                other => Expr::Minus(other.into()),
            });
        }
        if self.sign("(") {
            let inside = self.expr()?;
            if !self.sign(")") {
                return fail(self.at, format!("I expected a closing ) here{}", self.seen()));
            }
            return Ok(inside);
        }
        if let Some(Token::Number(n)) = self.tokens.first() {
            self.tokens = &self.tokens[1..];
            return Ok(Expr::Number(*n));
        }
        if let Some(Token::Text(words)) = self.tokens.first() {
            self.tokens = &self.tokens[1..];
            return Ok(Expr::Text(words.clone()));
        }
        let name = self.any_name("a number or a name")?;
        match name.as_str() {
            "true" => return Ok(Expr::Number(1.0)),
            "false" => return Ok(Expr::Number(0.0)),
            "key" | "pressed" => {
                let said = match self.tokens.first() {
                    Some(Token::Name(n)) => n.clone(),
                    Some(Token::Number(n)) => n.to_string(),
                    _ => return fail(self.at, format!("Which key? Write it like: {name} left")),
                };
                let key = said.to_lowercase();
                self.tokens = &self.tokens[1..];
                return match KEYS.iter().position(|k| *k == key) {
                    Some(i) => Ok(Expr::Key(i, name == "pressed")),
                    None => Ok(Expr::Action(said, name == "pressed")),
                };
            }
            _ => {}
        }
        if self.sign("(") {
            let mut parts = Vec::new();
            while !self.sign(")") {
                if !parts.is_empty() && !self.sign(",") {
                    return fail(self.at, format!("I expected , or ) here{}", self.seen()));
                }
                parts.push(self.expr()?);
            }
            return Ok(Expr::Call(name, parts));
        }
        if self.sign("[") {
            return Ok(Expr::Item(name, self.place()?.into()));
        }
        if self.sign(".") {
            return Ok(Expr::Of(name, self.any_name("a name after the dot")?));
        }
        Ok(Expr::Name(name))
    }
}

/// Reads whole lines from top to bottom.
pub(crate) struct Rows<'a> {
    pub rows: &'a [Row],
}

impl<'a> Rows<'a> {
    /// The lines that belong to the line at `indent`: all that are further to the right.
    fn inside(&mut self, indent: usize) -> Result<Rows<'a>> {
        let count = self.rows.iter().take_while(|r| r.indent > indent).count();
        let (inside, rest) = self.rows.split_at(count);
        self.rows = rest;
        if let Some(first) = inside.first()
            && let Some(bad) = inside.iter().find(|r| r.indent < first.indent)
        {
            return fail(bad.at, "This line does not start in the same column as the lines above it");
        }
        Ok(Rows { rows: inside })
    }

    pub fn next(&mut self) -> Result<Option<(&'a Row, Rows<'a>)>> {
        let Some((row, rest)) = self.rows.split_first() else { return Ok(None) };
        self.rows = rest;
        let inside = self.inside(row.indent)?;
        if let Some(next) = self.rows.first()
            && next.indent != row.indent
        {
            return fail(next.at, "This line does not start in the same column as the lines above it");
        }
        Ok(Some((row, inside)))
    }

    pub fn lines(mut self) -> Result<Vec<Line>> {
        let mut lines: Vec<Line> = Vec::new();
        while let Some((row, inside)) = self.next()? {
            let at = row.at;
            let mut r = Reader { at, tokens: &row.tokens };
            if r.word("else") {
                // An `else` belongs to the last branch of the `if` right above it.
                let mut place = &mut lines;
                let place = loop {
                    match place.last_mut() {
                        Some(Line { what: What::If(_, _, no), .. }) if no.is_empty() => break Some(no),
                        Some(Line { what: What::If(_, _, no), .. })
                            if matches!(no[..], [Line { what: What::If(..), .. }]) =>
                        {
                            place = no;
                        }
                        _ => break None,
                    }
                };
                let Some(place) = place else {
                    return fail(at, "This else has no if above it");
                };
                if r.word("if") {
                    let check = r.expr()?;
                    r.end()?;
                    place.push(Line { at, what: What::If(check, some_lines(at, inside)?, Vec::new()) });
                } else {
                    r.end()?;
                    *place = some_lines(at, inside)?;
                }
                continue;
            }
            let mut inside = Some(inside);
            let what = if let Some(what) = crate::lists::read_line(&mut r)? {
                what
            } else if let Some((name, place, list)) = crate::lists::read_each(&mut r)? {
                What::Each(name, place, list, some_lines(at, inside.take().unwrap())?)
            } else if let [Token::Name(name), Token::Sign("["), ..] = r.tokens {
                r.tokens = &r.tokens[2..];
                let place = r.place()?;
                let Some(op) = r.change() else {
                    return fail(at, format!("To change it, write: {name}[1] = 5"));
                };
                What::SetItem(name.clone(), place, op, r.expr()?)
            } else if let Some(ask) = effects::read(&mut r)? {
                What::Ask(ask)
            } else if r.word("if") {
                What::If(r.expr()?, some_lines(at, inside.take().unwrap())?, Vec::new())
            } else if r.word("repeat") {
                What::Repeat(r.expr()?, some_lines(at, inside.take().unwrap())?)
            } else if r.word("let") {
                let name = r.new_name("a name after let")?;
                if !r.sign("=") {
                    return fail(at, format!("Give it a value, like: let {name} = 5"));
                }
                What::Let(name, r.expr()?)
            } else if r.word("make") {
                read_make(&mut r, at, inside.take().unwrap(), &mut lines)?;
                continue;
            } else if matches!(r.tokens, [Token::Name(a), Token::Number(_), ..] if a == "map") {
                r.tokens = &r.tokens[1..];
                read_map(&mut r, inside.take().unwrap())?
            } else if let [Token::Name(a), Token::Text(file), rest @ ..] = r.tokens && a == "map" {
                r.tokens = rest;
                read_land(&mut r, file)?
            } else if starts_tie(&r) {
                read_tie(&mut r, None)?
            } else if starts_stick(&r) {
                read_stick(&mut r, None)?
            } else if matches!(r.tokens, [Token::Name(a)] | [Token::Name(a), Token::Name(_)] if a == "unstick") {
                r.tokens = &r.tokens[1..];
                let other = r.word("other");
                if !other && !r.word("me") && !r.tokens.is_empty() {
                    return fail(at, "Write: unstick me, or under touch: unstick other");
                }
                What::Unstick(other)
            } else if matches!(r.tokens, [Token::Name(a)] | [Token::Name(a), Token::Name(_)] if a == "untie") {
                r.tokens = &r.tokens[1..];
                let other = r.word("other");
                if !other && !r.word("me") && !r.tokens.is_empty() {
                    return fail(at, "Write: untie me, or under touch: untie other");
                }
                What::Untie(other)
            } else if r.word("remove") {
                if r.word("all") {
                    What::RemoveAll(r.any_name("which berries, like: remove all Coin")?)
                } else {
                    What::Remove(r.any_name("me or other")?)
                }
            } else if r.word("show") {
                let Some(Token::Text(text)) = r.tokens.first() else {
                    return fail(at, "Show needs text, like: show \"Score {score}\"");
                };
                r.tokens = &r.tokens[1..];
                What::Show(pieces(at, text)?)
            } else if matches!(r.tokens, [Token::Name(a), Token::Name(b), ..] if a == "go" && b == "to") {
                r.tokens = &r.tokens[2..];
                What::GoTo(r.level_name()?)
            } else if matches!(r.tokens, [Token::Name(a), Token::Name(b), ..] if a == "next" && b == "level") {
                r.tokens = &r.tokens[2..];
                What::NextLevel
            } else if matches!(r.tokens, [Token::Name(a), Token::Name(b), ..] if a == "restart" && (b == "level" || b == "game")) {
                let game = r.tokens[1] == Token::Name("game".into());
                r.tokens = &r.tokens[2..];
                What::Restart(game)
            } else if matches!(r.tokens, [Token::Name(a), Token::Name(_)] if a == "talk") {
                r.tokens = &r.tokens[1..];
                What::Talk(r.any_name("a dialog")?)
            } else if matches!(r.tokens, [Token::Name(a), Token::Name(b)] if a == "stop" && b == "talking") {
                r.tokens = &[];
                What::StopTalking
            } else if matches!(r.tokens, [Token::Name(a), Token::Text(_), ..] if a == "say" || a == "choose") {
                return fail(at, "Only somebody in a dialog can say something. Write a part like: dialog Meeting, and start it with: talk Meeting");
            } else if let [Token::Name(a), Token::Text(name), rest @ ..] = r.tokens
                && a == "animate"
            {
                r.tokens = rest;
                What::Animate(name.clone(), r.word("once"), r.word("stay"), if r.word("in") { Some(r.expr()?) } else { None })
            } else if matches!(r.tokens, [Token::Name(a), Token::Name(b), ..] if a == "stop" && b == "animation") {
                r.tokens = &r.tokens[2..];
                What::StopAnimation
            } else if matches!(r.tokens, [Token::Name(a), Token::Name(b), ..] if a == "stop" && b == "music") {
                r.tokens = &r.tokens[2..];
                What::StopMusic
            } else if matches!(r.tokens, [Token::Name(a), Token::Name(b), ..] if a == "play" && b == "music") {
                let Some(Token::Text(file)) = r.tokens.get(2) else {
                    return fail(at, "Which song? Like: play music \"song.mp3\"");
                };
                r.tokens = &r.tokens[3..];
                What::Music(file.clone(), if r.word("volume") { r.expr()? } else { Expr::Number(1.0) })
            } else if r.word("play") {
                let sound = match r.tokens.first() {
                    Some(Token::Text(file)) => Sound::File(file.clone()),
                    Some(Token::Name(name)) => Sound::Ready(name.clone()),
                    _ => return fail(at, "Which sound? Like: play coin, or: play \"my.wav\""),
                };
                r.tokens = &r.tokens[1..];
                let (mut here, mut group) = (false, None);
                let (mut volume, mut pitch) = (Expr::Number(1.0), Expr::Number(1.0));
                loop {
                    if r.word("volume") {
                        volume = r.expr()?;
                    } else if r.word("pitch") {
                        pitch = r.expr()?;
                    } else if r.word("here") {
                        here = true;
                    } else if r.word("in") {
                        group = Some(r.any_name("a group of sounds, like: play \"hello.wav\" in voices")?);
                    } else {
                        break;
                    }
                }
                What::Play(sound, volume, pitch, here, group)
            } else if matches!(r.tokens, [Token::Name(a), Token::Name(_), ..] if a == "glide") {
                r.tokens = &r.tokens[1..];
                let mut name = r.any_name("the value that moves")?;
                let mut owner = None;
                if r.sign(".") {
                    owner = Some(name);
                    name = r.any_name("a name after the dot")?;
                }
                let example = || Error { at, message: format!("Write where to and how long, like: glide {name} to 100 in 0.5") };
                if !r.word("to") {
                    return Err(example());
                }
                let to = r.expr()?;
                if !r.word("in") {
                    return Err(example());
                }
                let seconds = r.expr()?;
                r.word("seconds");
                let how = crate::tracks::WAYS;
                let how = how.into_iter().find(|(_, word)| r.word(word)).map_or(Glide::Soft, |h| h.0);
                What::Glide(owner, name, to, seconds, how)
            } else {
                let mut name = r.any_name("an instruction")?;
                let mut owner = None;
                if r.sign(".") {
                    owner = Some(name);
                    name = r.any_name("a name after the dot")?;
                }
                let Some(op) = r.change() else {
                    return fail(at, format!("I do not know what to do with \"{name}\". To change it, write: {name} = 5"));
                };
                What::Set(owner, name, op, r.expr()?)
            };
            r.end()?;
            if let Some(inside) = inside {
                nothing_inside(&inside)?;
            }
            lines.push(Line { at, what });
        }
        Ok(lines)
    }
}

/// Reads the rest of `make Coin at 1, 2` with everything inside of it.
fn read_make(r: &mut Reader, at: At, mut inside: Rows, lines: &mut Vec<Line>) -> Result<()> {
    let name = r.any_name("the berry to make")?;
    let mut values = Vec::new();
    let has_place = r.word("at");
    if has_place {
        let x = r.expr()?;
        if !r.sign(",") {
            return fail(at, format!("Write the place like this: make {name} at 100, -50"));
        }
        values.push((at, "x".into(), x));
        values.push((at, "y".into(), r.expr()?));
    }
    r.end()?;
    let mut ties = Vec::new();
    let mut children = Vec::new();
    while let Some((row, deeper)) = inside.next()? {
        let mut r = Reader { at: row.at, tokens: &row.tokens };
        if starts_tie(&r) || starts_stick(&r) {
            let new = Some(name.clone());
            let what = if starts_tie(&r) { read_tie(&mut r, new)? } else { read_stick(&mut r, new)? };
            ties.push(Line { at: row.at, what });
            r.end()?;
            nothing_inside(&deeper)?;
            continue;
        }
        if matches!(r.tokens, [Token::Name(a), Token::Name(_), ..] if a == "make") {
            r.word("make");
            children.push((row.at, r, deeper));
            continue;
        }
        let value = r.any_name("a value to set, like: x = 5")?;
        if !r.sign("=") {
            return fail(row.at, format!("Under make, only set values, like: {value} = 5. Or make something that sticks to it, like: make Hat at 0, 20"));
        }
        if has_place && (value == "x" || value == "y") {
            return fail(row.at, "The place is already given after \"at\"");
        }
        values.push((row.at, value, r.expr()?));
        r.end()?;
        nothing_inside(&deeper)?;
    }
    lines.push(Line { at, what: What::Make(name.clone(), values) });
    lines.extend(ties);
    let mine = lines.len();
    for (at, mut r, deeper) in children {
        let child = r.tokens.first().and_then(|t| if let Token::Name(n) = t { Some(n.clone()) } else { None });
        let first = lines.len();
        read_make(&mut r, at, deeper, lines)?;
        // How many were made since the parent, with this one.
        let back = lines[mine..=first].iter().filter(|l| matches!(l.what, What::Make(..))).count();
        let knot = Knot { new: child, to: name.clone(), how: Tying::Child(back), long: None, strength: None, at: None, breaks: None, color: None, thick: None, limit: None };
        lines.insert(first + 1, Line { at, what: What::Tie(knot) });
    }
    Ok(())
}

fn starts_stick(r: &Reader) -> bool {
    matches!(r.tokens, [Token::Name(a), Token::Name(b), ..] if a == "stick" && b == "to")
}

/// Reads `stick to Player`.
fn read_stick(r: &mut Reader, new: Option<String>) -> Result<What> {
    r.tokens = &r.tokens[2..];
    let to = r.any_name("the berry that takes it along, like: stick to Player")?;
    Ok(What::Tie(Knot { new, to, how: Tying::Stick, long: None, strength: None, at: None, breaks: None, color: None, thick: None, limit: None }))
}

fn starts_tie(r: &Reader) -> bool {
    matches!(r.tokens, [Token::Name(a), Token::Name(b), ..] if a == "tie" && b == "to")
}

/// Reads `tie to other rope 80`.
fn read_tie(r: &mut Reader, new: Option<String>) -> Result<What> {
    const EXAMPLE: &str = "like: tie to other rope 80";
    r.tokens = &r.tokens[2..];
    let to = r.any_name("the berry to tie it to, like: tie to Hook rope 80")?;
    let how = match r.tokens.first() {
        Some(Token::Name(n)) if n == "rope" => Tying::Rope,
        Some(Token::Name(n)) if n == "rod" => Tying::Rod,
        Some(Token::Name(n)) if n == "spring" => Tying::Spring,
        Some(Token::Name(n)) if n == "hinge" => Tying::Hinge,
        Some(Token::Name(n)) if n == "slide" => Tying::Slide,
        Some(Token::Name(n)) if n == "weld" => Tying::Weld,
        _ => return fail(r.at, format!("Tie it with what? There are rope, rod, spring, hinge, slide and weld, {EXAMPLE}")),
    };
    r.tokens = &r.tokens[1..];
    let mut knot = Knot { new, to, how, long: None, strength: None, at: None, breaks: None, color: None, thick: None, limit: None };
    let seen = matches!(how, Tying::Rope | Tying::Rod | Tying::Spring);
    if how == Tying::Weld {
        if !r.tokens.is_empty() && !matches!(r.tokens.first(), Some(Token::Name(n)) if n == "breaks") {
            return fail(r.at, "A weld only knows when it breaks, like: tie to other weld breaks 5");
        }
    } else if how == Tying::Hinge {
        if r.word("at") {
            let x = r.expr()?;
            if !r.sign(",") {
                return fail(r.at, "Write the point it turns around like this: tie to other hinge at x, y - 20");
            }
            knot.at = Some([x, r.expr()?]);
        } else if !r.tokens.is_empty() && !matches!(r.tokens.first(), Some(Token::Name(n)) if n == "breaks" || n == "from") {
            return fail(r.at, "A hinge has no length and no colour. To choose the point it turns around: tie to other hinge at x, y - 20");
        }
    } else if !r.tokens.is_empty() && !matches!(r.tokens.first(), Some(Token::Name(n)) if ["strength", "breaks", "color", "thick", "from"].contains(&n.as_str())) {
        knot.long = Some(r.expr()?);
    }
    while !r.tokens.is_empty() {
        if r.word("strength") {
            if how != Tying::Spring {
                return fail(r.at, "Only a spring has a strength, like: tie to other spring 80 strength 2");
            }
            knot.strength = Some(r.expr()?);
        } else if r.word("breaks") {
            knot.breaks = Some(r.expr()?);
        } else if seen && r.word("color") {
            knot.color = Some([r.expr()?, r.expr()?, r.expr()?]);
        } else if seen && r.word("thick") {
            knot.thick = Some(r.expr()?);
        } else if matches!(how, Tying::Hinge | Tying::Slide) && r.word("from") {
            let from = r.expr()?;
            if !r.word("to") {
                return fail(r.at, if how == Tying::Hinge { "Write how far it turns like this: tie to other hinge from -45 to 45" } else { "Write how far it slides like this: tie to other slide 90 from 0 to 200" });
            }
            knot.limit = Some([from, r.expr()?]);
        } else if how == Tying::Slide {
            return fail(r.at, "Behind slide there can be its direction, how far it goes, and when it breaks, like: tie to other slide 90 from 0 to 200 breaks 5");
        } else if how == Tying::Hinge {
            return fail(r.at, "Behind a hinge there can be: from -45 to 45, and breaks 5");
        } else {
            return fail(r.at, "After the length there can be: strength 2 for a spring, color 160 120 80 to see it, thick 4, and breaks 5");
        }
    }
    if knot.thick.is_some() && knot.color.is_none() {
        return fail(r.at, "Without a colour nobody sees how thick it is. Write: color 160 120 80 thick 4");
    }
    Ok(What::Tie(knot))
}

/// Reads the rest of `map "cave.tmx" 48 at 0, 0`.
fn read_land(r: &mut Reader, file: &str) -> Result<What> {
    let at = r.at;
    if !crate::outside::is_land(file) {
        return fail(at, "A map from a file must be a .tmx file from Tiled, like: map \"cave.tmx\" at -480, 320");
    }
    let mut size = None;
    if let Some(Token::Number(n)) = r.tokens.first() {
        r.tokens = &r.tokens[1..];
        if !(1.0..=4096.0).contains(n) {
            return fail(at, "The squares of a map are from 1 to 4096 big, like: map \"cave.tmx\" 48 at 0, 0");
        }
        size = Some(*n);
    }
    Ok(What::Land(file.into(), size, land_place(r)?))
}

/// The top left corner of a map, or 0, 0.
pub(crate) fn land_place(r: &mut Reader) -> Result<[Expr; 2]> {
    let mut place = [Expr::Number(0.0), Expr::Number(0.0)];
    if r.word("at") {
        place[0] = r.expr()?;
        if !r.sign(",") {
            return fail(r.at, "Write where its top left corner is, like: map 32 at -480, 320");
        }
        place[1] = r.expr()?;
    }
    Ok(place)
}

/// Reads the rest of `map 32 at 0, 0` and the rows of letters under it.
fn read_map(r: &mut Reader, inside: Rows) -> Result<What> {
    let at = r.at;
    let Some(Token::Number(size)) = r.tokens.first() else { unreachable!("looked at before") };
    r.tokens = &r.tokens[1..];
    if !(1.0..=4096.0).contains(size) {
        return fail(at, "The squares of a map are from 1 to 4096 big, like: map 32 at 0, 0");
    }
    let place = land_place(r)?;
    let mut rows = Vec::new();
    for row in inside.rows {
        let [Token::Text(letters)] = &row.tokens[..] else {
            return fail(row.at, "Under map, write each row of tiles in quotes, like: \"..##..\"");
        };
        rows.push((row.at, letters.clone()));
    }
    if rows.is_empty() {
        return fail(at, "This map has no rows. Under it, write each row in quotes, like: \"..##..\"");
    }
    Ok(What::Map(*size, place, rows))
}

fn some_lines(at: At, inside: Rows) -> Result<Vec<Line>> {
    let lines = inside.lines()?;
    if lines.is_empty() {
        return fail(at, "Nothing is inside this. Put the next lines further to the right");
    }
    Ok(lines)
}

fn nothing_inside(inside: &Rows) -> Result<()> {
    match inside.rows.first() {
        Some(row) => fail(row.at, "This line starts too far to the right"),
        None => Ok(()),
    }
}

/// Splits "Score {score}" into text and values.
pub fn pieces(at: At, text: &str) -> Result<Vec<Piece>> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else {
            return fail(at, "This text has a { without a }");
        };
        found.push(Piece::Text(rest[..open].into()));
        let tokens = tokens(at, &rest[open + 1..open + close])?;
        let mut r = Reader { at, tokens: &tokens };
        found.push(Piece::Value(r.expr()?));
        r.end()?;
        rest = &rest[open + close + 1..];
    }
    found.push(Piece::Text(rest.into()));
    Ok(found)
}

/// Reads what stands behind `clip "run"`, like `4 to 9 speed 12` or `4 5 5 6 speed 12 once`.
pub(crate) fn clip_from(at: At, name: &str, tokens: &[Token]) -> Result<Clip> {
    let wrong = || Error { at, message: format!("Write its pictures and how many each second, like: clip \"{name}\" 4 to 9 speed 12") };
    let mut clip = Clip { name: name.into(), frames: Vec::new(), speed: 10.0 };
    let mut r = Reader { at, tokens };
    while !r.tokens.is_empty() {
        let number = |r: &mut Reader| match r.tokens.first() {
            Some(Token::Number(n)) if *n >= 0.0 => {
                r.tokens = &r.tokens[1..];
                Ok(*n)
            }
            _ => Err(wrong()),
        };
        if r.word("speed") {
            clip.speed = number(&mut r)?;
        } else if r.word("to") {
            let (Some(first), last) = (clip.frames.last().copied(), number(&mut r)? as u32) else { return Err(wrong()) };
            let way = first.abs_diff(last);
            clip.frames.extend((1..=way.min(4096)).map(|i| if last > first { first + i } else { first - i }));
        } else {
            clip.frames.push(number(&mut r)? as u32);
        }
    }
    if clip.frames.is_empty() { Err(wrong()) } else { Ok(clip) }
}

pub fn read(file: usize, text: &str) -> Result<Vec<Part>> {
    let rows = rows(file, text)?;
    let mut top = Rows { rows: &rows };
    let mut parts = Vec::new();
    while let Some((row, mut inside)) = top.next()? {
        let mut r = Reader { at: row.at, tokens: &row.tokens };
        if r.word("language") {
            let name = r.new_name("a name for the language")?;
            r.end()?;
            let mut words = Vec::new();
            for row in inside.rows {
                let [Token::Text(from), Token::Sign("="), Token::Text(to)] = &row.tokens[..] else {
                    return fail(row.at, "Write the words of the game, and then the new ones, like: \"Points: {points}\" = \"Punkte: {points}\"");
                };
                words.push((row.at, from.clone(), to.clone()));
            }
            let (settings, values, blocks) = (Vec::new(), Vec::new(), Vec::new());
            let (name, language) = (Some(name), Some(words));
            parts.push(Part { at: row.at, name, level: false, piece: false, effect: false, language, dialog: None, settings, values, blocks, states: Vec::new(), start: String::new() });
            continue;
        }
        if r.word("dialog") {
            let name = r.new_name("a name for the dialog, like: dialog Meeting")?;
            r.end()?;
            let dialog = crate::dialogs::said(inside)?;
            if dialog.is_empty() {
                return fail(row.at, format!("Nobody says anything in {name}. Under it, write: say \"Hello!\" by \"Anna\""));
            }
            let (settings, values, blocks) = (Vec::new(), Vec::new(), Vec::new());
            parts.push(Part { at: row.at, name: Some(name), level: false, piece: false, effect: false, language: None, dialog: Some(dialog), settings, values, blocks, states: Vec::new(), start: String::new() });
            continue;
        }
        let (mut level, mut piece, mut effect) = (false, false, false);
        let name = if r.word("game") {
            None
        } else if r.word("berry") {
            Some(r.new_name("a name for the berry")?)
        } else if r.word("level") {
            level = true;
            Some(r.level_name()?)
        } else if r.word("piece") {
            piece = true;
            Some(r.new_name("a name for the piece")?)
        } else if r.word("effect") {
            effect = true;
            Some(r.new_name("a name for the effect")?)
        } else {
            return fail(row.at, "Start with \"game\", or with \"berry\", \"level\", \"piece\", \"effect\" or \"dialog\" and a name, like: berry Coin");
        };
        r.end()?;
        let (settings, values, blocks) = (Vec::new(), Vec::new(), Vec::new());
        let mut part = Part { at: row.at, name, level, piece, effect, language: None, dialog: None, settings, values, blocks, states: Vec::new(), start: String::new() };
        if level {
            for row in inside.rows {
                part.start += &format!("{} {:?}\n", row.indent, row.tokens);
            }
            part.blocks.push((row.at, When::Start, inside.lines()?));
            parts.push(part);
            continue;
        }
        while let Some((row, inside)) = inside.next()? {
            let at = row.at;
            let mut r = Reader { at, tokens: &row.tokens };
            let state = match r.tokens {
                [Token::Name(a), Token::Name(_)] if a == "state" => {
                    r.tokens = &r.tokens[1..];
                    Some(Some(r.new_name("a name for the state, like: state run")?))
                }
                [Token::Name(a), Token::Name(b)] if a == "any" && b == "state" => Some(None),
                _ => None,
            };
            if let Some(state) = state {
                if part.name.is_none() {
                    return fail(at, "States belong to a berry, not to the game");
                }
                crate::states::read_state(at, state, None, inside, &mut part.blocks, &mut part.states)?;
                continue;
            }
            let when = if r.word("start") {
                Some(When::Start)
            } else if r.word("touch") {
                Some(When::Touch(r.any_name("which berry, like: touch Coin")?))
            } else if r.word("every") {
                if r.word("frame") {
                    Some(When::Frame)
                } else if r.word("second") {
                    Some(When::Seconds(Expr::Number(1.0)))
                } else if r.word("area") {
                    let size = match r.tokens {
                        [Token::Number(size)] => [*size; 2],
                        [Token::Number(w), Token::Number(h)] => [*w, *h],
                        _ => return fail(at, "How big is each area? Like: every area 800 600"),
                    };
                    if size.iter().any(|s| *s < 64.0) {
                        return fail(at, "An area must be at least 64 wide and high");
                    }
                    r.tokens = &[];
                    Some(When::Area(size))
                } else {
                    let seconds = r.expr()?;
                    if !r.word("seconds") && !r.word("second") {
                        return fail(at, "Write: every frame, or: every 2 seconds");
                    }
                    Some(When::Seconds(seconds))
                }
            } else {
                None
            };
            if let Some(when) = when {
                r.end()?;
                if matches!(when, When::Start) {
                    for row in inside.rows {
                        part.start += &format!("{} {:?}\n", row.indent, row.tokens);
                    }
                }
                part.blocks.push((at, when, some_lines(at, inside)?));
                continue;
            }
            nothing_inside(&inside)?;
            if matches!(r.tokens, [Token::Name(a), Token::Name(_), ..] if a == "list") {
                if part.name.is_some() {
                    return fail(at, "A list belongs to the game. Write it under \"game\", then every berry can use it");
                }
                part.settings.push((at, "list".into(), crate::lists::read(at, &r.tokens[1..])?));
                continue;
            }
            let mut name = r.new_name("a value, a setting, or: every frame")?;
            if r.sign(".") {
                // Like `vignette.size 0.5`.
                name = format!("{name}.{}", r.any_name("what of it, like: vignette.size 0.5")?);
                if r.sign("=") {
                    return fail(at, format!("Write it without \"=\" here, like: {name} 0.5"));
                }
            }
            if r.sign("=") {
                part.values.push((at, name, r.expr()?));
                r.end()?;
                continue;
            }
            let tool = crate::widgets::NAMES.iter().find(|n| n.0 == name && !r.tokens.is_empty());
            let setting = match r.tokens {
                tokens if tool.is_some() => crate::widgets::read(at, tool.unwrap().1, tokens)?,
                [Token::Text(_), ..] if name == "tile" => Setting::Tile(Tile::read(at, r.tokens)?),
                [Token::Text(clip), rest @ ..] if name == "clip" => Setting::Clip(clip_from(at, clip, rest)?),
                [Token::Text(track), rest @ ..] if name == "track" => Setting::Track(crate::tracks::track_from(at, track, rest)?),
                [Token::Text(text)] => Setting::Text(text.clone()),
                [Token::Text(text), names @ ..] if names.iter().all(|t| matches!(t, Token::Name(_))) => {
                    let word = |t: &Token| if let Token::Name(n) = t { n.clone() } else { String::new() };
                    Setting::File(text.clone(), names.iter().map(word).collect())
                }
                // `save music.volume`
                [Token::Name(_), .., Token::Name(_)] if name == "save" && r.tokens.contains(&Token::Sign(".")) => {
                    let mut words = vec![r.any_name("a value")?];
                    while !r.tokens.is_empty() {
                        if r.sign(".") {
                            let part = r.any_name("a name after the dot")?;
                            words.last_mut().unwrap().extend([".", &part]);
                        } else {
                            words.push(r.any_name("a value")?);
                        }
                    }
                    Setting::Words(words)
                }
                [Token::Name(_), ..] => Setting::Words(
                    r.tokens
                        .iter()
                        .filter(|t| name != "ignore" || **t != Token::Sign(","))
                        .map(|t| match t {
                            Token::Name(n) => Ok(n.clone()),
                            Token::Number(n) if name == "keys" => Ok(n.to_string()),
                            _ => fail(at, format!("I do not understand this setting of \"{name}\"")),
                        })
                        .collect::<Result<_>>()?,
                ),
                [] if name == "camera" => return fail(at, "Write which berry the camera follows, like: camera Player"),
                [] if FLAGS.contains(&name.as_str()) || crate::effects::screen_word(&name).is_some() => Setting::Words(Vec::new()),
                [] => return fail(at, format!("\"{name}\" needs a value, like: {name} = 5")),
                _ => {
                    let (mut numbers, mut first) = (Vec::new(), None);
                    while !r.tokens.is_empty() {
                        if first.is_none() && !numbers.is_empty() && r.word("to") {
                            first = Some(std::mem::take(&mut numbers));
                        }
                        if name == "shape" && !numbers.is_empty() {
                            // Between two corners.
                            r.sign(",");
                        }
                        let minus = r.sign("-");
                        let Some(Token::Number(n)) = r.tokens.first() else {
                            return fail(at, format!("\"{name}\" needs plain numbers here"));
                        };
                        numbers.push(if minus { -n } else { *n });
                        r.tokens = &r.tokens[1..];
                    }
                    match first {
                        Some(first) => Setting::Range(first, numbers),
                        None => Setting::Numbers(numbers),
                    }
                }
            };
            part.settings.push((at, name, setting));
        }
        parts.push(part);
    }
    Ok(parts)
}
