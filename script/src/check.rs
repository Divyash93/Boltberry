//! Works out what every name means and catches mistakes before the game runs.
//! What comes out has only numbers in it, no names, and can be compiled directly.

use crate::effects::{self, Ask, EffectInfo};
use crate::dialogs::{self, Said};
use crate::pieces::{PieceInfo, explain, together};
use crate::tiles::{Group, Map, Tile, cells};
use crate::widgets::{self, Source, Tool, Widget};
use crate::words::number_of;
use crate::corners::cut;
use crate::lists::{Change, ListInfo};
use crate::read::{At, Expr, Line, Op, Part, Piece, Setting, Sound, What, When, pieces};
use crate::{
    ANGLE, Action, Align, Animation, GLIDE, Block, Body, Error, GameInfo, Go, Happens, KEYS, KindInfo, OWN, PIVOT, Picture, PictureFile, SOUNDS, STRETCH, TINT, Tie, To, Wanted, Words, X, Y, Z,
};
use std::cell::RefCell;
use std::rc::Rc;

/// Something that gives a number.
#[derive(Clone, Debug, PartialEq)]
pub enum Num {
    Const(f32),
    Me(usize),
    Other(usize),
    Shared(usize),
    Local(usize),
    Peek(usize),
    Count(usize),
    Dt,
    Time,
    Random(Box<Num>, Box<Num>),
    Op(Op, Box<Num>, Box<Num>),
    Min(Box<Num>, Box<Num>),
    Max(Box<Num>, Box<Num>),
    One(One, Box<Num>),
    /// Place in [`Checked::rays`], and both ends of the line.
    Ray(usize, Box<[Num; 4]>),
    /// 1 when true, 0 when false.
    Flag(Box<Yes>),
    /// Words that never change, by their number.
    Word(f32),
    /// Words that are put together: place in [`Checked::texts`], and the values in them.
    Say(usize, Vec<Num>),
    /// Something that the machine code can not find out itself.
    Host(Find, Vec<Num>),
    /// One value of a list, and its place from 1 on.
    Item(usize, Box<Num>),
    /// How many values a list has.
    Long(usize),
}

/// What [`Num::Host`] finds out, or [`Do::List`] does. For lists, the first value is which one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Find {
    /// How many letters these words have.
    Length,
    /// Into which direction one looks from one place to another, in degrees.
    Toward,
    /// Where in a list this value is, or 0.
    Place,
    Sum,
    Highest,
    Lowest,
    /// All of a list behind each other, as words.
    Join,
    /// Any one of them. It gets a random number from 0 to 1.
    Pick,
    Add,
    Remove,
    RemoveAt,
    Clear,
    /// Down, and if it has words.
    Sort,
    Shuffle,
}

/// Things done to one number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum One {
    Minus,
    Abs,
    Sqrt,
    Floor,
    Ceil,
    Round,
    Sign,
    Sin,
    Cos,
}

/// Something that is true or false.
#[derive(Clone, Debug, PartialEq)]
pub enum Yes {
    Compare(Op, Num, Num),
    And(Box<Yes>, Box<Yes>),
    Or(Box<Yes>, Box<Yes>),
    Not(Box<Yes>),
    Key(usize),
}

#[derive(Clone, Debug)]
pub enum Do {
    /// What comes next is written here.
    Here(At),
    Local(usize, Num),
    Me(usize, Num),
    Other(usize, Num),
    Shared(usize, Num),
    /// List, place, and the new value.
    Item(usize, Num, Num),
    List(Find, Vec<Num>),
    If(Yes, Vec<Do>, Vec<Do>),
    Repeat(Num, Vec<Do>),
    Make(usize, Vec<(usize, Num)>),
    /// Many of them, see `crowd.rs`.
    Crowd(usize),
    /// Place in [`Checked::maps`], and the top left corner.
    Map(usize, Num, Num),
    RemoveMe,
    RemoveOther,
    RemoveAll(usize),
    /// Place in [`Checked::ties`], length, strength and place. What is not given is no number.
    Tie(usize, [Num; crate::TIE_NUMBERS]),
    Show(usize, Vec<Num>),
    /// The text of a text berry.
    Write(usize, Vec<Num>),
    /// Sound, volume, pitch, and the place it comes from. A place that is not a number is everywhere.
    Play(usize, Num, Num, [Num; 2]),
    Music(usize, Num),
    StopMusic,
    Go(Go),
    /// Something for the eye: what, and its values.
    Ask(u32, Vec<Num>),
}

/// Everything about the game except its machine code.
#[derive(Default)]
pub struct Checked {
    pub game: GameInfo,
    pub shared: Vec<(String, f32)>,
    /// Shared values that are words.
    pub shared_texts: Vec<usize>,
    pub lists: Vec<ListInfo>,
    pub saved_lists: Vec<usize>,
    pub kinds: Vec<KindInfo>,
    pub peeks: Vec<(usize, usize)>,
    /// The text around the values of every `show`.
    /// Every text as it is written, and then in each language.
    pub texts: Vec<Vec<Words>>,
    pub languages: Vec<(String, Vec<(At, Vec<Piece>, String)>)>,
    /// Every sound that is played, and where that is written.
    pub sounds: Vec<(At, Sound)>,
    /// Every song, and where it is played first.
    pub songs: Vec<(At, String)>,
    pub pictures: Vec<PictureFile>,
    pub bones: Vec<PictureFile>,
    pub videos: Vec<PictureFile>,
    pub animations: Vec<Animation>,
    pub effects: Vec<EffectInfo>,
    /// Every shader file, and where it is used first.
    pub shaders: Vec<(At, String)>,
    /// Every font file, and where it is used first.
    pub fonts: Vec<(At, String)>,
    /// What the player does with keys that have a name.
    pub actions: Vec<Action>,
    pub start: String,
    pub levels: Vec<String>,
    /// Shared values that are kept when the game is closed.
    pub saved: Vec<usize>,
    pub blocks: Vec<Block>,
    pub code: Vec<Code>,
    pub maps: Vec<Map>,
    /// The maps from other programs among them.
    pub shown: Vec<crate::Shown>,
    pub ties: Vec<Tie>,
    /// Which kind can stick to which one.
    sticks: Vec<(usize, usize)>,
    /// The kinds that each `ray( )` looks for.
    pub rays: Vec<Vec<usize>>,
    /// Name of every dialog. Its place, counted from 1, is also its first step.
    pub dialogs: Vec<String>,
    tiles: Vec<Tile>,
    pieces: Vec<PieceInfo>,
    /// What a kind should have, but does not have yet.
    missing: Rc<RefCell<Option<Missing>>>,
    /// Every `parent.health` in a script: where, whose child, and the name of the value.
    asked: Vec<(At, usize, String)>,
}

/// A value that few games need. A kind only gets it when it is used.
#[derive(Clone, Debug, PartialEq)]
enum Missing {
    /// The values of [`STRETCH`].
    Stretch(String),
    /// The values of [`PIVOT`].
    Pivot(String),
    /// The values of [`TINT`].
    Tint(String),
    /// What this kind wants to know about its parent, and true if that is words. Without a name: if it has one.
    Heir(String, Option<String>, bool),
}

/// The column for a value of the parent. Nobody can write such a name in a script.
fn heir_column(name: Option<&str>) -> String {
    name.map_or("has parent".into(), |name| format!("parent {name}"))
}

pub struct Code {
    pub lines: Vec<Do>,
    pub locals: usize,
}

type Result<T> = std::result::Result<T, Error>;

fn fail<T>(at: At, message: impl Into<String>) -> Result<T> {
    Err(Error { at, message: message.into() })
}

/// How the camera follows, like `camera.speed 4`. False if it is something else.
pub(crate) fn follow(to: &mut crate::Follow, at: At, name: &str, setting: &Setting) -> Result<bool> {
    let not_less = |least: f32, values: &[f32], example: &str| match values.iter().all(|v| *v >= least) {
        true => Ok(()),
        false => fail(at, format!("That number is too small, write something like: {example}")),
    };
    match name {
        "camera.speed" => {
            [to.speed] = numbers(at, name, setting, "camera.speed 8")?;
            not_less(0.01, &[to.speed], "camera.speed 8")?;
        }
        "camera.room" => {
            to.room = numbers(at, name, setting, "camera.room 200 120")?;
            not_less(0.0, &to.room, "camera.room 200 120")?;
        }
        "camera.ahead" => [to.ahead] = numbers(at, name, setting, "camera.ahead 0.5")?,
        "camera.offset" => to.offset = numbers(at, name, setting, "camera.offset 0 60")?,
        "camera.fit" => {
            let [fit] = numbers(at, name, setting, "camera.fit 100")?;
            not_less(0.0, &[fit], "camera.fit 100")?;
            to.fit = Some(fit);
        }
        "camera.screens" => {
            let size = numbers(at, name, setting, "camera.screens 960 640")?;
            not_less(64.0, &size, "camera.screens 960 640")?;
            to.screens = Some(size);
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// " Did you mean ...?" when a known name looks like the wrong one.
pub(crate) fn guess<'a>(wrong: &str, known: impl Iterator<Item = &'a str>) -> String {
    let steps = |a: &str, b: &str| {
        let b: Vec<char> = b.to_lowercase().chars().collect();
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for (i, x) in a.to_lowercase().chars().enumerate() {
            let mut corner = std::mem::replace(&mut row[0], i + 1);
            for (j, y) in b.iter().enumerate() {
                let next = (corner + (x != *y) as usize).min(row[j] + 1).min(row[j + 1] + 1);
                corner = std::mem::replace(&mut row[j + 1], next);
            }
        }
        row[b.len()]
    };
    known
        .filter(|k| !k.contains(' '))
        .map(|k| (steps(wrong, k), k))
        .filter(|(d, _)| *d <= 1 + wrong.chars().count() / 4)
        .min()
        .map_or(String::new(), |(_, k)| format!(". Did you mean \"{k}\"?"))
}

/// Values that every berry with physics has.
const PHYSICS: [(&str, f32); 3] = [("vx", 0.0), ("vy", 0.0), ("ground", 0.0)];

/// And one more for those that turn.
const SPIN: &str = "spin";

/// Values that every animated berry has, and what they are at first.
const MOVING: [(&str, f32); 4] = [("frame", 0.0), ("row", 0.0), ("flip", 0.0), ("animate", 10.0)];

/// Values of a berry with bones. `animate` is how fast it moves, and `busy` is 1 while something plays once.
const BONES: [(&str, f32); 8] = [
    ("flip", 0.0), ("animate", 1.0), ("busy", 0.0), ("bones loop", -1.0), ("bones once", -1.0), ("bones id", 0.0),
    ("blend loop", BLEND), ("blend once", BLEND),
];

/// Seconds from one animation with bones to the next one.
const BLEND: f32 = 0.2;

/// Values of a berry with keys: which animation it is in, and for how many seconds.
const TRACKS: [(&str, f32); 2] = [("track now", -1.0), ("track at", 0.0)];

/// Values of a berry with clips. It begins with the first one.
const CLIPS: [(&str, f32); 5] =
    [("busy", 0.0), ("clip loop", 0.0), ("clip once", -1.0), ("clip now", -1.0), ("clip at", 0.0)];

/// Values of a berry that shows a video. `ended` becomes 1 after the last picture.
const VIDEO: [(&str, f32); 4] = [("playing", 1.0), ("loop", 0.0), ("volume", 1.0), ("ended", 0.0)];

/// Works out a value that must be known before the game starts.
pub(crate) fn constant(at: At, e: &Expr) -> Result<f32> {
    Ok(match e {
        Expr::Number(n) => *n,
        Expr::Minus(e) => -constant(at, e)?,
        Expr::Op(op, a, b) if (*op as usize) <= Op::Rem as usize => {
            apply(*op, constant(at, a)?, constant(at, b)?)
        }
        _ => return fail(at, "A first value must be a plain number. For more, set it under \"start\""),
    })
}

/// The same, and true if it is words.
fn first_value(at: At, e: &Expr) -> Result<(f32, bool)> {
    match e {
        Expr::Text(words) if words.contains('{') => {
            fail(at, "The first words can not have values in { }. Set them under \"start\"")
        }
        Expr::Text(words) => Ok((number_of(words), true)),
        _ => Ok((constant(at, e)?, false)),
    }
}

pub fn apply(op: Op, a: f32, b: f32) -> f32 {
    match op {
        Op::Add => a + b,
        Op::Sub => a - b,
        Op::Mul => a * b,
        Op::Div => a / b,
        _ => a - b * (a / b).floor(),
    }
}

/// The names that can be used inside one block.
struct Scope<'a> {
    all: &'a mut Checked,
    kind: Option<usize>,
    other: Option<usize>,
    /// Names made with `let`, newest last.
    locals: Vec<(String, usize)>,
    /// Those of them that are words.
    word_locals: Vec<usize>,
    local_count: usize,
    /// Kinds that a `ray( )` looks for.
    rays: Vec<usize>,
}

fn column_of(kind: &KindInfo, name: &str) -> Option<usize> {
    kind.columns.iter().position(|(n, _)| n == name)
}

/// A shared value that the game itself fills in. Its name has a space, so nobody can type it.
pub(crate) fn hidden(all: &mut Checked, name: String, first: f32) -> usize {
    all.shared.iter().position(|(n, _)| *n == name).unwrap_or_else(|| {
        all.shared.push((name, first));
        all.shared.len() - 1
    })
}

/// Where the volume of all music, all sounds, or of one own group stands.
fn volume_of(all: &mut Checked, group: &str) -> Option<usize> {
    let name = format!("volume {group}");
    if ["music", "sound"].contains(&group) {
        return Some(hidden(all, name, 1.0));
    }
    all.shared.iter().position(|s| s.0 == name)
}

fn no_group(all: &Checked, name: &str) -> String {
    let hint = guess(name, all.shared.iter().filter_map(|s| s.0.strip_prefix("volume ")).chain(["music", "sound"]));
    format!("There is no group of sounds called \"{name}\"{hint}. Under \"game\", write: {name}.volume 1")
}

/// The same for words.
fn hidden_words(all: &mut Checked, name: String) -> usize {
    let place = hidden(all, name, 0.0);
    if !all.shared_texts.contains(&place) {
        all.shared_texts.push(place);
    }
    place
}

/// Everything that a talk needs to know. All of it is written by the steps of the dialog.
fn talk_values(all: &mut Checked) {
    for name in ["talk at", "talk waits", "talk next", "talk picked", "talk count", "talking now"] {
        hidden(all, name.into(), 0.0);
    }
    for i in 1..=dialogs::MOST {
        hidden(all, format!("talk to {i}"), 0.0);
        hidden_words(all, format!("talk option {i}"));
    }
    for name in ["talk words", "talk name"] {
        hidden_words(all, name.into());
    }
}

/// The lines of one step, and how many names it needs for `let`.
type Step = (At, Vec<Do>, usize, Vec<usize>);

/// Cuts a dialog into steps. `step` is where these lines begin, and `after` what comes when they are over.
fn cut_dialog(all: &mut Checked, said: &[Said], begin: At, step: usize, after: usize, steps: &mut Vec<Option<Step>>) -> Result<()> {
    let mut scope = Scope { all, kind: None, other: None, locals: Vec::new(), word_locals: Vec::new(), local_count: 0, rays: Vec::new() };
    let mut code = Vec::new();
    let mut more: Vec<(&[Said], At, usize, usize)> = Vec::new();
    let new = |steps: &mut Vec<Option<Step>>| {
        steps.push(None);
        steps.len()
    };
    let place = |scope: &mut Scope, name: &str| hidden(scope.all, format!("talk {name}"), 0.0);
    let to = |scope: &mut Scope, step: usize| Do::Shared(place(scope, "at"), Num::Const(step as f32));
    let mut over = false;
    for (i, line) in said.iter().enumerate() {
        let rest = &said[i + 1..];
        // Where it goes on after this line.
        let next = |steps: &mut Vec<Option<Step>>, at: At, more: &mut Vec<_>| {
            if rest.is_empty() {
                return after;
            }
            let next = new(steps);
            more.push((rest, at, next, after));
            next
        };
        let words = |scope: &mut Scope, at: At, e: Option<&crate::read::Expr>| match e {
            None => Ok(Num::Word(0.0)),
            Some(e) => match scope.any(at, e)? {
                n if scope.is_text(&n) => Ok(n),
                _ => fail(at, "This must be words, like: say \"Hello!\" by \"Anna\""),
            },
        };
        over = true;
        match line {
            Said::Line(Line { what: What::Talk(name), at }) => {
                let first = scope.dialog(*at, name)?;
                code.push(to(&mut scope, first));
            }
            Said::Line(Line { what: What::StopTalking, .. }) => code.push(to(&mut scope, 0)),
            Said::Line(line) => {
                code.extend([Do::Here(line.at), scope.line(line)?]);
                over = false;
                continue;
            }
            Said::Say(at, what, who) => {
                let (what, who) = (words(&mut scope, *at, Some(what))?, words(&mut scope, *at, who.as_ref())?);
                code.push(Do::Here(*at));
                code.push(Do::Shared(place(&mut scope, "words"), what));
                code.push(Do::Shared(place(&mut scope, "name"), who));
                code.push(Do::Shared(place(&mut scope, "waits"), Num::Const(1.0)));
                let next = next(steps, *at, &mut more);
                code.push(to(&mut scope, next));
            }
            Said::Choose(at, what, who, answers) => {
                let (question, who) = (words(&mut scope, *at, what.as_ref())?, words(&mut scope, *at, who.as_ref())?);
                code.push(Do::Here(*at));
                if what.is_some() {
                    code.push(Do::Shared(place(&mut scope, "words"), question));
                    code.push(Do::Shared(place(&mut scope, "name"), who));
                }
                let next = next(steps, *at, &mut more);
                for (i, answer) in answers.iter().enumerate() {
                    let step = if answer.then.is_empty() { next } else { steps.push(None); steps.len() };
                    if !answer.then.is_empty() {
                        more.push((&answer.then, answer.at, step, next));
                    }
                    let words = words(&mut scope, answer.at, Some(&answer.words))?;
                    code.push(Do::Shared(place(&mut scope, &format!("option {}", i + 1)), words));
                    let step = Num::Const(step as f32);
                    let to = place(&mut scope, &format!("to {}", i + 1));
                    code.push(match &answer.only_if {
                        None => Do::Shared(to, step),
                        Some(check) => Do::If(scope.yes(answer.at, check)?, vec![Do::Shared(to, step)], vec![Do::Shared(to, Num::Const(-1.0))]),
                    });
                }
                code.push(Do::Shared(place(&mut scope, "count"), Num::Const(answers.len() as f32)));
                code.push(Do::Shared(place(&mut scope, "waits"), Num::Const(2.0)));
                // If there is no answer that is possible now, it goes on here.
                code.push(to(&mut scope, next));
            }
            Said::If(at, check, yes, no) => {
                let check = scope.yes(*at, check)?;
                let next = next(steps, *at, &mut more);
                let mut branch = |said: &'_ Vec<Said>| if said.is_empty() { next } else { steps.push(None); steps.len() };
                let (a, b) = (branch(yes), branch(no));
                for (lines, step) in [(yes, a), (no, b)].into_iter().filter(|b| !b.0.is_empty()) {
                    more.push((lines, *at, step, next));
                }
                code.push(Do::Here(*at));
                code.push(Do::If(check, vec![to(&mut scope, a)], vec![to(&mut scope, b)]));
            }
        }
        break;
    }
    if !over {
        code.push(to(&mut scope, after));
    }
    steps[step - 1] = Some((begin, code, scope.local_count, scope.rays));
    for (lines, at, step, after) in more {
        cut_dialog(all, lines, at, step, after, steps)?;
    }
    Ok(())
}

impl Scope<'_> {
    /// The first step of this dialog.
    fn dialog(&self, at: At, name: &str) -> Result<usize> {
        match self.all.dialogs.iter().position(|d| d == name) {
            Some(i) => Ok(i + 1),
            None => {
                let hint = guess(name, self.all.dialogs.iter().map(String::as_str));
                fail(at, format!("There is no dialog called \"{name}\"{hint}"))
            }
        }
    }

    fn hidden(&mut self, name: impl Into<String>, first: f32) -> Num {
        Num::Shared(hidden(self.all, name.into(), first))
    }

    fn mouse(&mut self, name: &str) -> Num {
        let fixed = self.kind.is_some_and(|k| self.all.kinds[k].fixed);
        let mouse = self.hidden(if fixed { format!("screen {name}") } else { format!("mouse {name}") }, 0.0);
        let parallax = self.kind.map_or(1.0, |k| self.all.kinds[k].parallax[(name == "y") as usize]);
        if parallax == 1.0 {
            return mouse;
        }
        // A far layer is seen at another place.
        let drift = Num::Op(Op::Mul, Num::Const(1.0 - parallax).into(), self.hidden(format!("camera {name}"), 0.0).into());
        Num::Op(Op::Sub, mouse.into(), drift.into())
    }

    /// The place of something that the player does with a key.
    fn action(&self, at: At, name: &str) -> Result<usize> {
        self.all.actions.iter().position(|a| a.name == *name).map_or_else(
            || {
                let hint = guess(name, self.all.actions.iter().map(|a| a.name.as_str()));
                let known = KEYS[..8].join(", ");
                fail(at, format!("I do not know the key \"{name}\"{hint}. Use a letter, a number, or: {known}. Or give a key this name under \"game\", like: keys {name} space"))
            },
            Ok,
        )
    }

    /// Is the mouse over this berry?
    /// The column for `tied` or `solid`. Only there if a script uses that word.
    fn special(&mut self, kind: usize, name: &str, first: f32) -> usize {
        let columns = &mut self.all.kinds[kind].columns;
        columns.iter().position(|c| c.0 == name).unwrap_or_else(|| {
            columns.push((name.into(), first));
            columns.len() - 1
        })
    }

    fn over(&mut self, kind: usize) -> Yes {
        let all = self.over_all(kind);
        if !self.all.kinds[kind].cut {
            return all;
        }
        // What nobody sees can not be clicked.
        let inside = self.hidden(format!("mouse in {}", self.all.kinds[kind].name), 0.0);
        Yes::And(all.into(), Yes::Compare(Op::NotEqual, inside, Num::Const(0.0)).into())
    }

    fn over_all(&mut self, kind: usize) -> Yes {
        let info = &self.all.kinds[kind];
        let (name, text, size) = (info.name.clone(), info.text, info.size[1]);
        let near = |mouse: Num, middle: Num, half: Num| {
            let far = Num::One(One::Abs, Num::Op(Op::Sub, mouse.into(), middle.into()).into());
            Box::new(Yes::Compare(Op::LessEqual, far, half))
        };
        let (mut middle, mut half) = (Num::Me(X), self.hidden(format!("wide {name}"), 0.0));
        let mut high = self.hidden(format!("high {name}"), 0.0);
        if let Some(align) = text {
            // How wide a text is depends on its words.
            let columns = &mut self.all.kinds[kind].columns;
            let place = columns.iter().position(|c| c.0 == "text wide").unwrap_or_else(|| {
                columns.push(("text wide".into(), 0.0));
                columns.len() - 1
            });
            half = Num::Me(place);
            high = Num::Const(size * 0.6);
            middle = match align {
                Align::Left => Num::Op(Op::Add, middle.into(), half.clone().into()),
                Align::Center => middle,
                Align::Right => Num::Op(Op::Sub, middle.into(), half.clone().into()),
            };
        }
        if let Some(first) = self.all.kinds[kind].stretch() {
            // Each berry can have its own size.
            let of = |half: Num, way: usize| {
                let scale = Num::Op(Op::Mul, Num::Me(first).into(), Num::Me(first + way).into());
                Num::Op(Op::Mul, half.into(), Num::One(One::Abs, scale.into()).into())
            };
            high = of(high, 2);
            if text.is_none() {
                half = of(half, 1);
            }
        }
        let (x, y) = (self.mouse("x"), self.mouse("y"));
        Yes::And(near(x, middle, half), near(y, Num::Me(Y), high))
    }

    fn level(&self, at: At) -> Result<()> {
        if self.all.levels.is_empty() {
            return fail(at, "This game has no levels yet. Add one, like: level Cave");
        }
        Ok(())
    }

    fn kind_named(&self, at: At, name: &str) -> Result<usize> {
        match self.all.kinds.iter().position(|k| k.name == name) {
            Some(i) => Ok(i),
            None if self.all.pieces.iter().any(|p| p.name == name) => {
                fail(at, format!("{name} is a piece. Only a berry that uses it can be here"))
            }
            None => {
                let hint = guess(name, self.all.kinds.iter().map(|k| k.name.as_str()));
                fail(at, format!("There is no berry called \"{name}\"{hint}"))
            }
        }
    }

    /// All kinds that use this piece. None if it is not a piece.
    fn users(&self, name: &str) -> Option<Vec<usize>> {
        let piece = self.all.pieces.iter().find(|p| p.name == name)?;
        Some(piece.berries.iter().filter_map(|b| self.all.kinds.iter().position(|k| k.name == *b)).collect())
    }

    /// Works out what stands where in a map. Its place comes later, when it is made.
    fn map(&mut self, size: f32, rows: &[(At, String)]) -> Result<usize> {
        let letters: Vec<Vec<char>> = rows.iter().map(|r| r.1.chars().collect()).collect();
        let found = cells(size, &letters, &self.all.tiles).or_else(|(row, letter)| {
            fail(rows[row].0, format!("I do not know the tile \"{letter}\". Say what it is under \"game\", like: tile \"{letter}\" Ground"))
        })?;
        let mut groups: Vec<Group> = Vec::new();
        for tile in &self.all.tiles {
            let kind = self.all.kinds.iter().position(|k| k.name == tile.berry).expect("looked for before");
            let look = ["frame", "row", "animate"].map(|name| column_of(&self.all.kinds[kind], name));
            let look = if tile.edges || tile.frame.is_some() { Some(look.map(|c| c.expect("it has frames"))) } else { None };
            groups.push(Group { kind, look, places: Vec::new() });
        }
        for cell in found {
            let [frame, row] = cell.frame.unwrap_or_default();
            groups[cell.tile].places.push([cell.x, cell.y, frame, row]);
        }
        groups.retain(|g| !g.places.is_empty());
        self.all.maps.push(Map { groups });
        Ok(self.all.maps.len() - 1)
    }

    /// The tiles of a map from another program.
    fn spread(&mut self, at: At, spread: &crate::outside::Spread) -> Result<usize> {
        let mut groups = Vec::new();
        for (name, shows, places) in &spread.groups {
            let kind = self.kind_named(at, name)?;
            let column = |name: &str| column_of(&self.all.kinds[kind], name);
            let look = if *shows { column("frame").zip(column("row")).zip(column("animate")) } else { None };
            groups.push(Group { kind, look: look.map(|((a, b), c)| [a, b, c]), places: places.clone() });
        }
        self.all.maps.push(Map { groups });
        let map = self.all.maps.len() - 1;
        let things = spread.things.iter().map(|(name, place, frame)| Ok((self.kind_named(at, name)?, *place, *frame))).collect::<Result<_>>()?;
        self.all.shown.push(crate::Shown { file: spread.file.clone(), size: spread.size, map, things });
        Ok(map)
    }

    fn column(&self, at: At, kind: usize, name: &str) -> Result<usize> {
        let kind = &self.all.kinds[kind];
        match column_of(kind, name) {
            Some(c) => Ok(c),
            None => {
                self.ask_for(kind, name);
                let hint = guess(name, kind.columns.iter().map(|(n, _)| n.as_str()));
                fail(at, format!("{} has no value called \"{name}\"{hint}", kind.name))
            }
        }
    }

    /// Some values are only there for kinds that use them. This one does.
    fn ask_for(&self, kind: &KindInfo, name: &str) {
        let has = |all: &[(&str, f32)]| all.iter().any(|v| v.0 == name);
        if has(&STRETCH) {
            self.all.missing.replace(Some(Missing::Stretch(kind.name.clone())));
        } else if has(&PIVOT) {
            self.all.missing.replace(Some(Missing::Pivot(kind.name.clone())));
        } else if has(&TINT) {
            self.all.missing.replace(Some(Missing::Tint(kind.name.clone())));
        }
    }

    fn unknown<T>(&self, at: At, name: &str) -> Result<T> {
        if let Some(kind) = self.kind {
            self.ask_for(&self.all.kinds[kind], name);
        }
        if self.list_named(name).is_some() {
            return fail(at, format!("\"{name}\" is a list. Take one of it, like {name}[1], or count({name}) for how many there are"));
        }
        let mine = self.kind.iter().flat_map(|k| &self.all.kinds[*k].columns).map(|(n, _)| n.as_str());
        let known = mine
            .chain(self.all.shared.iter().map(|(n, _)| n.as_str()))
            .chain(self.locals.iter().map(|(n, _)| n.as_str()))
            .chain(["dt", "time", "width", "height", "level", "over", "clicked", "paused", "phone"]);
        fail(at, format!("I do not know \"{name}\"{}", guess(name, known)))
    }

    fn other(&self, at: At) -> Result<usize> {
        match self.other {
            Some(kind) => Ok(kind),
            None => fail(at, "\"other\" only works under \"touch\""),
        }
    }

    fn yes(&mut self, at: At, e: &Expr) -> Result<Yes> {
        // Words are true if there are any.
        Ok(match self.any(at, e)? {
            Num::Flag(yes) => *yes,
            number => Yes::Compare(Op::NotEqual, number, Num::Const(0.0)),
        })
    }

    /// Is this words and not a number?
    fn is_text(&self, n: &Num) -> bool {
        let of = |kind: Option<usize>, column: &usize| kind.is_some_and(|k| self.all.kinds[k].texts.contains(column));
        match n {
            Num::Word(_) | Num::Say(..) => true,
            Num::Me(c) => of(self.kind, c),
            Num::Other(c) => of(self.other, c),
            Num::Peek(i) => of(Some(self.all.peeks[*i].0), &self.all.peeks[*i].1),
            Num::Shared(i) => self.all.shared_texts.contains(i),
            Num::Local(i) => self.word_locals.contains(i),
            Num::Item(i, _) => self.all.lists[*i].texts,
            Num::Host(Find::Join, _) => true,
            Num::Host(Find::Pick, values) => matches!(values[0], Num::Const(i) if self.all.lists[i as usize].texts),
            _ => false,
        }
    }

    fn list_named(&self, name: &str) -> Option<usize> {
        self.all.lists.iter().position(|l| l.name == name)
    }

    fn list(&self, at: At, name: &str) -> Result<usize> {
        self.list_named(name).map_or_else(|| {
            let hint = guess(name, self.all.lists.iter().map(|l| l.name.as_str()));
            let hint = if hint.is_empty() { format!(". Under \"game\", write: list {name}") } else { hint };
            fail(at, format!("There is no list called \"{name}\"{hint}"))
        }, Ok)
    }

    /// A value that can be in this list.
    fn item(&mut self, at: At, list: usize, value: &Expr) -> Result<Num> {
        let value = self.any(at, value)?;
        let ListInfo { name, texts, .. } = &self.all.lists[list];
        match (*texts, self.is_text(&value)) {
            (true, false) => fail(at, format!("\"{name}\" is a list of words, but this is a number. Put it in quotes, like: \"{{score}}\"")),
            (false, true) => fail(at, format!("\"{name}\" is a list of numbers, but these are words. Under \"game\", write: list {name} of words")),
            _ => Ok(value),
        }
    }

    /// `add 5 to scores` and everything else that changes a whole list.
    fn change_list(&mut self, at: At, name: &str, change: &Change) -> Result<Do> {
        let list = self.list(at, name)?;
        let mut values = vec![Num::Const(list as f32)];
        let what = match change {
            Change::Add(value, place) => {
                values.push(self.item(at, list, value)?);
                if let Some(place) = place {
                    values.push(self.num(at, place)?);
                }
                Find::Add
            }
            Change::Remove(value) => {
                values.push(self.item(at, list, value)?);
                Find::Remove
            }
            Change::RemoveAt(place) => {
                values.push(self.num(at, place)?);
                Find::RemoveAt
            }
            Change::Clear => Find::Clear,
            Change::Sort(down) => {
                values.extend([*down, self.all.lists[list].texts].map(|b| Num::Const(b as u8 as f32)));
                Find::Sort
            }
            Change::Shuffle => Find::Shuffle,
        };
        Ok(Do::List(what, values))
    }

    /// `for each item in scores`
    fn each(&mut self, at: At, name: &str, place: Option<&str>, list: &str, lines: &[Line]) -> Result<Do> {
        let list = self.list(at, list)?;
        let outside = self.locals.len();
        let i = self.new_local(place.unwrap_or("place of it"));
        let item = self.new_local(name);
        if self.all.lists[list].texts {
            self.word_locals.push(item);
        }
        let mut inside = vec![Do::Local(item, Num::Item(list, Num::Local(i).into()))];
        inside.extend(self.lines(lines)?);
        self.locals.truncate(outside);
        // It ends sooner when some are removed, and what is added now waits for the next time.
        let there = Yes::Compare(Op::LessEqual, Num::Local(i), Num::Long(list));
        let next = Do::Local(i, Num::Op(Op::Add, Num::Local(i).into(), Num::Const(1.0).into()));
        let always = Yes::Compare(Op::Equal, Num::Const(0.0), Num::Const(0.0));
        Ok(Do::If(always, vec![
            Do::Local(i, Num::Const(0.0)),
            Do::Repeat(Num::Long(list), vec![next, Do::If(there, inside, Vec::new())]),
        ], Vec::new()))
    }

    /// A value that must be a number.
    fn num(&mut self, at: At, e: &Expr) -> Result<Num> {
        let n = self.any(at, e)?;
        if self.is_text(&n) {
            return fail(at, "These are words, but here must be a number");
        }
        Ok(n)
    }

    /// `"Score " + score`
    fn joined(&mut self, a: Num, b: Num) -> Num {
        let texts = [&a, &b].iter().enumerate().filter(|n| self.is_text(n.1)).map(|n| n.0).collect();
        self.all.texts.push(vec![Words { parts: vec![String::new(); 3], values: vec![0, 1], names: Vec::new(), texts }]);
        Num::Say(self.all.texts.len() - 1, vec![a, b])
    }

    /// A number or words.
    fn any(&mut self, at: At, e: &Expr) -> Result<Num> {
        Ok(match e {
            Expr::Number(n) => Num::Const(*n),
            Expr::Text(words) if !words.contains('{') => Num::Word(number_of(words)),
            Expr::Text(words) => {
                let (text, values) = self.text(at, &pieces(at, words)?)?;
                Num::Say(text, values)
            }
            Expr::Name(name) => {
                if let Some((_, i)) = self.locals.iter().rev().find(|(n, _)| n == name) {
                    return Ok(Num::Local(*i));
                }
                if let Some(c) = self.kind.and_then(|k| column_of(&self.all.kinds[k], name)) {
                    return Ok(Num::Me(c));
                }
                if let Some(i) = self.all.shared.iter().position(|(n, _)| n == name) {
                    return Ok(Num::Shared(i));
                }
                if let Some(state) = name.strip_prefix(crate::states::NAMED) {
                    let place = self.kind.and_then(|k| self.all.kinds[k].state(state));
                    return Ok(Num::Const(place.expect("the states are known").start as f32));
                }
                match name.as_str() {
                    "dt" => Num::Dt,
                    "time" => Num::Time,
                    "width" => Num::Const(self.all.game.size[0]),
                    "height" => Num::Const(self.all.game.size[1]),
                    "tied" if self.kind.is_some() => Num::Me(self.special(self.kind.unwrap(), crate::TIED, 0.0)),
                    "solid" if self.kind.is_some_and(|k| self.all.kinds[k].body != Body::None) => Num::Me(self.special(self.kind.unwrap(), crate::SOLID, 1.0)),
                    "paused" => self.hidden("paused now", 0.0),
                    "phone" => self.hidden("phone now", 0.0),
                    "parent" if self.kind.is_some() => self.heir(at, self.kind.unwrap(), None)?,
                    "language" => self.hidden("language now", 0.0),
                    "talking" => self.hidden("talking now", 0.0),
                    _ if self.all.languages.iter().any(|l| l.0 == *name) => {
                        Num::Const(self.all.languages.iter().position(|l| l.0 == *name).unwrap() as f32 + 1.0)
                    }
                    _ if self.kind.is_some_and(|k| self.all.kinds[k].states.contains(name)) => {
                        Num::Const(self.all.kinds[self.kind.unwrap()].state(name).unwrap().start as f32)
                    }
                    "level" if !self.all.levels.is_empty() => self.hidden("level number", 1.0),
                    "over" if self.kind.is_some() => Num::Flag(self.over(self.kind.unwrap()).into()),
                    "clicked" if self.kind.is_some() => {
                        let button = KEYS.iter().position(|k| *k == "mouse").unwrap() + KEYS.len();
                        let kind = self.kind.unwrap();
                        let over = self.over(kind);
                        let mut yes = Yes::And(over.into(), Yes::Key(button).into());
                        if self.all.kinds[kind].choice {
                            // Space is also the A button of a gamepad, and enter its start button.
                            let key = |name| Yes::Key(KEYS.iter().position(|k| *k == name).unwrap() + KEYS.len());
                            let chosen = Num::Me(column_of(&self.all.kinds[kind], "chosen").expect("every choice has it"));
                            let chosen = Yes::Compare(Op::NotEqual, chosen, Num::Const(0.0));
                            let press = Yes::Or(key("space").into(), key("enter").into());
                            yes = Yes::Or(yes.into(), Yes::And(chosen.into(), press.into()).into());
                        }
                        Num::Flag(yes.into())
                    }
                    // Like `dark`: also there if the game part does not say anything about it.
                    _ => match effects::screen_word(name) {
                        Some(c) => self.hidden(format!("effect {}", c.name), c.first),
                        None => return self.unknown(at, name),
                    },
                }
            }
            Expr::Of(owner, name) => match owner.as_str() {
                "other" if name == "tied" && column_of(&self.all.kinds[self.other(at)?], "tied").is_none() => {
                    let kind = self.other(at)?;
                    Num::Other(self.special(kind, crate::TIED, 0.0))
                }
                "other" if name == "solid" && self.all.kinds[self.other(at)?].body != Body::None && column_of(&self.all.kinds[self.other(at)?], "solid").is_none() => {
                    let kind = self.other(at)?;
                    Num::Other(self.special(kind, crate::SOLID, 1.0))
                }
                "time" if !self.all.kinds.iter().any(|k| k.name == *owner) => {
                    if name != "speed" {
                        return fail(at, "\"time\" has only: speed");
                    }
                    self.hidden("time speed", 1.0)
                }
                "other" => Num::Other(self.column(at, self.other(at)?, name)?),
                "me" => match self.kind {
                    Some(k) => Num::Me(self.column(at, k, name)?),
                    None => return fail(at, "\"me\" only works inside a berry"),
                },
                "stick" | "stick2" | "trigger" if !self.all.kinds.iter().any(|k| k.name == *owner) => {
                    let known = if owner == "trigger" { ["left", "right"] } else { ["x", "y"] };
                    if !known.contains(&name.as_str()) {
                        return fail(at, format!("\"{owner}\" has only: {}", known.join(", ")));
                    }
                    self.hidden(format!("{owner} {name}"), 0.0)
                }
                "parent" if !self.all.kinds.iter().any(|k| k.name == *owner) => {
                    let Some(kind) = self.kind else {
                        return fail(at, "\"parent\" only works inside a berry. It is the one that the berry sticks to");
                    };
                    self.all.asked.push((at, kind, name.clone()));
                    self.heir(at, kind, Some(name))?
                }
                "talk" if !self.all.kinds.iter().any(|k| k.name == *owner) => {
                    const KNOWN: [&str; 5] = ["words", "name", "count", "next", "picked"];
                    if self.all.dialogs.is_empty() {
                        return fail(at, "This game has no dialog yet. Add one, like: dialog Meeting");
                    }
                    if !KNOWN.contains(&name.as_str()) {
                        return fail(at, format!("\"talk\" has only: {}", KNOWN.join(", ")));
                    }
                    self.hidden(format!("talk {name}"), 0.0)
                }
                "area" if !self.all.kinds.iter().any(|k| k.name == *owner) => {
                    if !["x", "y"].contains(&name.as_str()) {
                        return fail(at, "\"area\" has only: x, y");
                    }
                    self.hidden(format!("area {name}"), 0.0)
                }
                "mouse" | "camera" if !self.all.kinds.iter().any(|k| k.name == *owner) => {
                    let known: &[&str] = if owner == "mouse" { &["x", "y", "wheel"] } else { &["x", "y", "zoom", "angle"] };
                    if !known.contains(&name.as_str()) {
                        return fail(at, format!("The {owner} has only: {}", known.join(", ")));
                    }
                    if name == "wheel" {
                        self.hidden("mouse wheel", 0.0)
                    } else if owner == "mouse" {
                        self.mouse(name)
                    } else if let Some(kind) = self.kind.filter(|k| self.all.kinds[*k].lens.is_some()) {
                        // Its own camera, and not the one of the game.
                        Num::Me(column_of(&self.all.kinds[kind], &format!("camera {name}")).expect("every camera has it"))
                    } else {
                        self.hidden(format!("camera {name}"), (name == "zoom") as u8 as f32)
                    }
                }
                _ if name == "volume" && !self.all.kinds.iter().any(|k| k.name == *owner) => match volume_of(self.all, owner) {
                    Some(place) => Num::Shared(place),
                    None => return fail(at, no_group(self.all, owner)),
                },
                _ if !self.all.kinds.iter().any(|k| k.name == *owner) && !effects::parts_of(owner).is_empty() => {
                    match effects::screen_word(&format!("{owner}.{name}")) {
                        Some(c) => self.hidden(format!("effect {}", c.name), c.first),
                        None => return fail(at, format!("\"{owner}\" has only: {}", effects::parts_of(owner).join(", "))),
                    }
                }
                _ => {
                    let kind = self.kind_named(at, owner)?;
                    let peek = (kind, self.column(at, kind, name)?);
                    let known = self.all.peeks.iter().position(|p| *p == peek);
                    Num::Peek(known.unwrap_or_else(|| {
                        self.all.peeks.push(peek);
                        self.all.peeks.len() - 1
                    }))
                }
            },
            Expr::Call(name, parts) => return self.call(at, name, parts),
            Expr::Item(name, place) => {
                let list = self.list(at, name)?;
                Num::Item(list, self.num(at, place)?.into())
            }
            Expr::Key(key, fresh) => {
                Num::Flag(Yes::Key(key + if *fresh { crate::KEYS.len() } else { 0 }).into())
            }
            Expr::Action(name, fresh) => {
                self.action(at, name)?;
                self.hidden(format!("{} {name}", if *fresh { "pressed" } else { "key" }), 0.0)
            }
            Expr::Minus(e) => Num::One(One::Minus, self.num(at, e)?.into()),
            Expr::Not(e) => Num::Flag(Yes::Not(self.yes(at, e)?.into()).into()),
            Expr::Op(op, a, b) => match op {
                Op::And => Num::Flag(Yes::And(self.yes(at, a)?.into(), self.yes(at, b)?.into()).into()),
                Op::Or => Num::Flag(Yes::Or(self.yes(at, a)?.into(), self.yes(at, b)?.into()).into()),
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem => {
                    match (self.any(at, a)?, self.any(at, b)?) {
                        (Num::Const(a), Num::Const(b)) => Num::Const(apply(*op, a, b)),
                        (a, b) if self.is_text(&a) || self.is_text(&b) => {
                            if *op != Op::Add {
                                return fail(at, "Nobody can calculate with words. They can only be put together, like: \"Hello {name}\"");
                            }
                            self.joined(a, b)
                        }
                        (a, b) => Num::Op(*op, a.into(), b.into()),
                    }
                }
                _ => {
                    let names = [a, b].map(|e| if let Expr::Name(name) = &**e { Some(name.strip_prefix(crate::states::NAMED).unwrap_or(name)) } else { None });
                    let (a, b) = (self.any(at, a)?, self.any(at, b)?);
                    if let (Op::Equal | Op::NotEqual, Some(kind)) = (op, self.kind) {
                        // A state with others in it: it is in it while it is in one of those.
                        let whole = |name: Option<&str>, n: &Num| {
                            self.all.kinds[kind].state(name?).filter(|r| r.len() > 1 && matches!(n, Num::Const(c) if *c == r.start as f32))
                        };
                        let found = whole(names[1], &b).map(|r| (r, &a)).or_else(|| whole(names[0], &a).map(|r| (r, &b)));
                        if let Some((all, n)) = found {
                            let end = |op, place: usize| Yes::Compare(op, n.clone(), Num::Const(place as f32)).into();
                            let yes = Yes::And(end(Op::MoreEqual, all.start), end(Op::Less, all.end));
                            return Ok(Num::Flag(if *op == Op::Equal { yes } else { Yes::Not(yes.into()) }.into()));
                        }
                    }
                    match (self.is_text(&a), self.is_text(&b)) {
                        (true, true) if !matches!(op, Op::Equal | Op::NotEqual) => {
                            return fail(at, "Words can only be the same or not, like: if name == \"Anna\"");
                        }
                        (true, false) | (false, true) => return fail(at, "One of these is words and the other one is a number. They are never the same"),
                        _ => Num::Flag(Yes::Compare(*op, a, b).into()),
                    }
                }
            },
        })
    }

    /// The kinds that a name means: one berry, or all that use a piece.
    fn kinds_named(&self, at: At, name: &str) -> Result<Vec<usize>> {
        self.users(name).map_or_else(|| Ok(vec![self.kind_named(at, name)?]), Ok)
    }

    /// `ray(x, y, x2, y2, Wall)`
    fn ray(&mut self, at: At, parts: &[Expr]) -> Result<Num> {
        let example = "Ray needs two places and what to look for, like: ray(x, y, x + 100, y, Wall)";
        let Some((ends, names)) = parts.split_at_checked(4).filter(|p| !p.1.is_empty()) else {
            return fail(at, example);
        };
        let mut kinds = Vec::new();
        for name in names {
            let Expr::Name(name) = name else { return fail(at, example) };
            kinds.extend(self.kinds_named(at, name)?);
        }
        kinds.sort();
        kinds.dedup();
        self.rays.extend(&kinds);
        let mut n = Vec::new();
        for end in ends {
            n.push(self.num(at, end)?);
        }
        self.all.rays.push(kinds);
        Ok(Num::Ray(self.all.rays.len() - 1, Box::new(n.try_into().expect("four of them"))))
    }

    /// A value that a berry knows about its parent.
    fn heir(&self, at: At, kind: usize, name: Option<&str>) -> Result<Num> {
        let info = &self.all.kinds[kind];
        if let Some(column) = column_of(info, &heir_column(name)) {
            return Ok(Num::Me(column));
        }
        let text = name.is_some_and(|name| self.all.kinds.iter().any(|k| column_of(k, name).is_some_and(|c| k.texts.contains(&c))));
        self.all.missing.replace(Some(Missing::Heir(info.name.clone(), name.map(Into::into), text)));
        fail(at, "I do not know its parent")
    }

    /// `stick to Player`, or a `make` inside of a `make`.
    fn stick(&mut self, at: At, knot: &crate::read::Knot) -> Result<Do> {
        let new = knot.new.as_ref().map(|name| self.kind_named(at, name)).transpose()?;
        let (to, parents) = match (knot.how, knot.to.as_str()) {
            (crate::Tying::Child(back), name) => (To::Back(back), vec![self.kind_named(at, name)?]),
            (_, "me") if new.is_none() => return fail(at, "A berry can not stick to itself. Under touch, write: stick to other"),
            (_, "me") => match self.kind {
                Some(me) => (To::Me, vec![me]),
                None => return fail(at, "\"me\" only works inside a berry. Use the name of a berry, like: stick to Player"),
            },
            (_, "other") => (To::Other, vec![self.other(at)?]),
            (_, "last") => return fail(at, "Put one \"make\" inside of the other one. Then it sticks to it"),
            (_, name) => {
                let all = self.kinds_named(at, name)?;
                (To::Nearest(all.clone()), all)
            }
        };
        let Some(who) = new.or(self.kind) else {
            return fail(at, "In the game part, write this under a \"make\", so it is clear what sticks");
        };
        if self.all.kinds[who].stretch().is_none() && parents.iter().any(|p| self.all.kinds[*p].stretch().is_some()) {
            // It becomes bigger together with its parent.
            self.all.missing.replace(Some(Missing::Stretch(self.all.kinds[who].name.clone())));
            return fail(at, "It has no scale");
        }
        self.all.sticks.extend(parents.into_iter().map(|p| (who, p)));
        self.all.ties.push(Tie { me: self.kind, other: self.other, new, to: Some(to), how: knot.how });
        Ok(Do::Tie(self.all.ties.len() - 1, [const { Num::Const(0.0) }; crate::TIE_NUMBERS]))
    }

    /// `tie to other rope 80`
    fn tie(&mut self, at: At, knot: &crate::read::Knot) -> Result<Do> {
        let new = knot.new.as_ref().map(|name| self.kind_named(at, name)).transpose()?;
        let to = match knot.to.as_str() {
            "me" if new.is_none() => return fail(at, "A berry can not be tied to itself. Under touch, write: tie to other rope 80"),
            "me" if self.kind.is_none() => return fail(at, "\"me\" only works inside a berry. Use the name of a berry, like: tie to Hook rope 80"),
            "me" => To::Me,
            "other" => {
                self.other(at)?;
                To::Other
            }
            "last" if new.is_none() => return fail(at, "\"last\" only works under \"make\". There it is the berry that was made before"),
            "last" => To::Last,
            name => To::Nearest(self.kinds_named(at, name)?),
        };
        let Some(who) = new.or(self.kind) else {
            return fail(at, "In the game part, write this under a \"make\", so it is clear what is tied");
        };
        let moves = |k: usize| self.all.kinds[k].body == Body::Physics;
        let fine = moves(who)
            || match &to {
                To::Me => self.kind.is_some_and(moves),
                To::Other => self.other.is_some_and(moves),
                To::Last | To::Back(_) => true,
                To::Nearest(kinds) => kinds.iter().any(|k| moves(*k)),
            };
        if !fine {
            return fail(at, format!("One of the two must be able to move. Give {} one more line: physics", self.all.kinds[who].name));
        }
        self.all.ties.push(Tie { me: self.kind, other: self.other, new, to: Some(to), how: knot.how });
        let place = self.all.ties.len() - 1;
        let [x, y] = knot.at.as_ref().map_or([None, None], |[x, y]| [Some(x), Some(y)]);
        let mut numbers = [const { Num::Const(f32::NAN) }; crate::TIE_NUMBERS];
        let [r, g, b] = knot.color.as_ref().map_or([None; 3], |[r, g, b]| [Some(r), Some(g), Some(b)]);
        let [from, to] = knot.limit.as_ref().map_or([None, None], |[from, to]| [Some(from), Some(to)]);
        let all = [knot.long.as_ref(), knot.strength.as_ref(), x, y, knot.breaks.as_ref(), knot.thick.as_ref(), r, g, b, from, to];
        for (number, given) in numbers.iter_mut().zip(all) {
            if let Some(given) = given {
                *number = self.num(at, given)?;
            }
        }
        Ok(Do::Tie(place, numbers))
    }

    fn call(&mut self, at: At, name: &str, parts: &[Expr]) -> Result<Num> {
        if name == "ray" {
            return self.ray(at, parts);
        }
        if name == "count" {
            if let [Expr::Name(name)] = parts && let Some(list) = self.list_named(name) {
                return Ok(Num::Long(list));
            }
            let [Expr::Name(kind)] = parts else {
                return fail(at, "Count needs the name of a berry, like: count(Coin)");
            };
            if let Some(users) = self.users(kind) {
                let add = |sum: Num, kind| Num::Op(Op::Add, sum.into(), Num::Count(kind).into());
                return Ok(users.into_iter().fold(Num::Const(0.0), add));
            }
            return Ok(Num::Count(self.kind_named(at, kind)?));
        }
        const LISTS: [(&str, Find); 6] =
            [("has", Find::Place), ("find", Find::Place), ("sum", Find::Sum), ("highest", Find::Highest), ("lowest", Find::Lowest), ("pick", Find::Pick)];
        if let Some((_, what)) = LISTS.iter().find(|l| l.0 == name) {
            let looks = *what == Find::Place;
            let (Some(Expr::Name(list)), true) = (parts.first(), parts.len() == 1 + looks as usize) else {
                return fail(at, format!("Write it like this: {name}(scores{})", if looks { ", 5" } else { "" }));
            };
            let list = self.list(at, list)?;
            let mut values = vec![Num::Const(list as f32)];
            if looks {
                values.push(self.item(at, list, &parts[1])?);
            } else if *what == Find::Pick {
                values.push(Num::Random(Num::Const(0.0).into(), Num::Const(1.0).into()));
            } else if self.all.lists[list].texts {
                return fail(at, format!("\"{}\" is a list of words. {name}( ) needs numbers", self.all.lists[list].name));
            }
            let found = Num::Host(*what, values);
            if name == "has" {
                return Ok(Num::Flag(Yes::Compare(Op::NotEqual, found, Num::Const(0.0)).into()));
            }
            return Ok(found);
        }
        if name == "length" {
            if let [Expr::Name(name)] = parts && let Some(list) = self.list_named(name) {
                return Ok(Num::Long(list));
            }
            let [words] = parts else { return fail(at, "Length needs words, like: length(name)") };
            let words = self.any(at, words)?;
            if !self.is_text(&words) {
                return fail(at, "Only words have a length, like: length(name)");
            }
            return Ok(Num::Host(Find::Length, vec![words]));
        }
        let mut n = Vec::new();
        for part in parts {
            n.push(self.num(at, part)?);
        }
        let one = [
            ("abs", One::Abs),
            ("sqrt", One::Sqrt),
            ("floor", One::Floor),
            ("ceil", One::Ceil),
            ("round", One::Round),
            ("sign", One::Sign),
            ("sin", One::Sin),
            ("cos", One::Cos),
        ];
        let many = [("random", 2), ("min", 2), ("max", 2), ("clamp", 3), ("distance", 4), ("toward", 4)];
        let wanted = one.iter().map(|(n, _)| (*n, 1)).chain(many);
        let Some((_, wanted)) = wanted.clone().find(|(n, _)| *n == name) else {
            let hint = guess(name, wanted.map(|(n, _)| n).chain(["count", "ray", "length", "has", "find", "sum", "highest", "lowest", "pick"]));
            return fail(at, format!("I do not know \"{name}( )\"{hint}"));
        };
        if n.len() != wanted {
            return fail(at, format!("{name}( ) needs {wanted} values, but got {}", n.len()));
        }
        if let Some((_, one)) = one.iter().find(|(n, _)| *n == name) {
            return Ok(Num::One(*one, n.remove(0).into()));
        }
        let mut n = n.into_iter().map(Box::new);
        let mut next = || n.next().unwrap();
        Ok(match name {
            "toward" => Num::Host(Find::Toward, vec![*next(), *next(), *next(), *next()]),
            "random" => Num::Random(next(), next()),
            "min" => Num::Min(next(), next()),
            "max" => Num::Max(next(), next()),
            "clamp" => {
                let (value, low, high) = (next(), next(), next());
                Num::Min(Num::Max(value, low).into(), high)
            }
            _ => {
                let (x1, y1, x2, y2) = (next(), next(), next(), next());
                let square = |a, b| {
                    let d = Box::new(Num::Op(Op::Sub, a, b));
                    Num::Op(Op::Mul, d.clone(), d).into()
                };
                Num::One(One::Sqrt, Num::Op(Op::Add, square(x1, x2), square(y1, y2)).into())
            }
        })
    }

    fn new_local(&mut self, name: &str) -> usize {
        self.locals.push((name.into(), self.local_count));
        self.local_count += 1;
        self.local_count - 1
    }

    fn lines(&mut self, lines: &[Line]) -> Result<Vec<Do>> {
        let outside = self.locals.len();
        let done = lines.iter().map(|line| Ok([Do::Here(line.at), self.line(line)?])).collect::<Result<Vec<_>>>();
        // Names made with `let` end with their block.
        self.locals.truncate(outside);
        Ok(done?.into_iter().flatten().collect())
    }

    fn line(&mut self, line: &Line) -> Result<Do> {
        let at = line.at;
        Ok(match &line.what {
            What::Let(name, value) => {
                let value = self.any(at, value)?;
                let (text, place) = (self.is_text(&value), self.new_local(name));
                if text {
                    self.word_locals.push(place);
                }
                Do::Local(place, value)
            }
            What::Set(owner, name, op, value) => {
                let old = match owner {
                    Some(owner) => Expr::Of(owner.clone(), name.clone()),
                    None => Expr::Name(name.clone()),
                };
                let mut new = self.any(at, value)?;
                if owner.as_deref() == Some("mouse") {
                    return fail(at, "The mouse can not be moved by the game");
                }
                if matches!(owner.as_deref(), Some("stick" | "stick2" | "trigger")) {
                    return fail(at, "The gamepad can not be moved by the game");
                }
                if owner.as_deref() == Some("parent") && !self.all.kinds.iter().any(|k| k.name == "parent") {
                    return fail(at, "A child can read the values of its parent, but not change them");
                }
                let old = self.any(at, &old)?;
                match (self.is_text(&old), op) {
                    (true, Some(Op::Add)) => new = self.joined(old.clone(), new),
                    (true, Some(_)) => return fail(at, format!("\"{name}\" is words. Nobody can calculate with them")),
                    (is, _) if is != self.is_text(&new) => {
                        let [is, new] = if is { ["words", "a number. Put it in quotes, like: \"{score}\""] } else { ["a number", "words"] };
                        return fail(at, format!("\"{name}\" is {is}, but this is {new}"));
                    }
                    (_, Some(op)) => new = Num::Op(*op, old.clone().into(), new.into()),
                    _ => {}
                }
                match old {
                    Num::Me(c) => Do::Me(c, new),
                    Num::Other(c) => Do::Other(c, new),
                    Num::Shared(i) => Do::Shared(i, new),
                    Num::Local(i) => Do::Local(i, new),
                    Num::Peek(_) => {
                        return fail(
                            at,
                            "A berry can only change itself, or \"other\" when they touch. You can read this value, but not set it",
                        );
                    }
                    _ => return fail(at, format!("\"{name}\" can not be changed")),
                }
            }
            What::If(check, yes, no) => {
                Do::If(self.yes(at, check)?, self.lines(yes)?, self.lines(no)?)
            }
            What::Each(name, place, list, lines) => self.each(at, name, place.as_deref(), list, lines)?,
            What::List(name, change) => self.change_list(at, name, change)?,
            What::SetItem(name, place, op, value) => {
                let list = self.list(at, name)?;
                let (place, mut value) = (self.num(at, place)?, self.any(at, value)?);
                let old = Num::Item(list, place.clone().into());
                match (self.all.lists[list].texts, op) {
                    (true, Some(Op::Add)) => value = self.joined(old, value),
                    (true, Some(_)) => return fail(at, format!("\"{name}\" has words in it. Nobody can calculate with them")),
                    (is, _) if is != self.is_text(&value) => {
                        let [is, new] = if is { ["words", "a number"] } else { ["numbers", "words"] };
                        return fail(at, format!("\"{name}\" is a list of {is}, but this is {new}"));
                    }
                    (_, Some(op)) => value = Num::Op(*op, old.into(), value.into()),
                    _ => {}
                }
                Do::Item(list, place, value)
            }
            What::Repeat(times, lines) => Do::Repeat(self.num(at, times)?, self.lines(lines)?),
            What::Make(name, values) => {
                let kind = self.kind_named(at, name)?;
                let mut set = Vec::new();
                for (at, name, value) in values {
                    let (column, value) = (self.column(*at, kind, name)?, self.any(*at, value)?);
                    if self.all.kinds[kind].texts.contains(&column) != self.is_text(&value) {
                        let is = if self.is_text(&value) { "a number and not words" } else { "words, like: \"Anna\"" };
                        return fail(*at, format!("\"{name}\" must be {is}"));
                    }
                    set.push((column, value));
                }
                Do::Make(kind, set)
            }
            What::Map(size, [x, y], rows) => {
                let (x, y) = (self.num(at, x)?, self.num(at, y)?);
                Do::Map(self.map(*size, rows)?, x, y)
            }
            What::Land(file, ..) => return fail(at, format!("The map {file} can not be in a state or a dialog. Put it into a level, or under \"start\"")),
            What::Spread(spread) => {
                let (x, y) = (self.num(at, &spread.place[0])?, self.num(at, &spread.place[1])?);
                Do::Map(self.spread(at, spread)?, x, y)
            }
            What::Tie(knot) if matches!(knot.how, crate::Tying::Stick | crate::Tying::Child(_)) => self.stick(at, knot)?,
            What::Tie(knot) => self.tie(at, knot)?,
            What::Untie(other) | What::Unstick(other) => {
                let (word, how) = if matches!(line.what, What::Untie(_)) { ("untie", crate::Tying::Rope) } else { ("unstick", crate::Tying::Stick) };
                if *other {
                    self.other(at)?;
                } else if self.kind.is_none() {
                    return fail(at, format!("\"{word}\" only works inside a berry"));
                }
                let (me, new) = (if *other { None } else { self.kind }, None);
                self.all.ties.push(Tie { me, other: self.other, new, to: None, how });
                Do::Tie(self.all.ties.len() - 1, [const { Num::Const(0.0) }; crate::TIE_NUMBERS])
            }
            What::Remove(who) => match who.as_str() {
                "me" if self.kind.is_some() => Do::RemoveMe,
                "me" => return fail(at, "\"me\" only works inside a berry"),
                "other" => {
                    self.other(at)?;
                    Do::RemoveOther
                }
                _ => return fail(at, format!("Write: remove me, remove other, or: remove all {who}")),
            },
            What::RemoveAll(name) if let Some(users) = self.users(name) => {
                // Several things in the place of one.
                Do::Repeat(Num::Const(1.0), users.into_iter().map(Do::RemoveAll).collect())
            }
            What::RemoveAll(name) => Do::RemoveAll(self.kind_named(at, name)?),
            What::Show(pieces) => {
                let (text, values) = self.text(at, pieces)?;
                Do::Show(text, values)
            }
            What::Music(file, volume) => {
                let known = self.all.songs.iter().position(|(_, s)| s == file);
                let place = known.unwrap_or_else(|| {
                    self.all.songs.push((at, file.clone()));
                    self.all.songs.len() - 1
                });
                Do::Music(place, self.num(at, volume)?)
            }
            What::StopMusic => Do::StopMusic,
            What::StopAnimation => {
                let Some(kind) = self.kind.filter(|k| !self.all.kinds[*k].animations().is_empty()) else {
                    return fail(at, "Only a berry with clips or tracks can stop its animation");
                };
                let column = |name: &str| column_of(&self.all.kinds[kind], name).expect("every berry with clips has it");
                let always = Yes::Compare(Op::Equal, Num::Const(0.0), Num::Const(0.0));
                Do::If(always, vec![Do::Me(column("clip loop"), Num::Const(-1.0)), Do::Me(column("clip once"), Num::Const(-1.0))], Vec::new())
            }
            What::Animate(_, true, true, _) => return fail(at, "Write once, or stay. After \"once\" it goes back to the one before, with \"stay\" it stays at its end"),
            What::Animate(name, once, stay, blend) => {
                let bones = |k: usize| matches!(self.all.kinds[k].picture, Picture::Bones(_));
                if let Some(kind) = self.kind.filter(|k| {
                    let names = self.all.kinds[*k].animations();
                    // A character with bones can have tracks too. Every other name is one of its bones.
                    !names.is_empty() && (!bones(*k) || names.contains(&name.as_str()))
                }) {
                    if blend.is_some() {
                        return fail(at, format!("\"in\" is for characters with bones. \"{name}\" is made of pictures or keys, so take out the \"in\""));
                    }
                    let info = &self.all.kinds[kind];
                    let Some(place) = info.animations().iter().position(|n| n == name) else {
                        let hint = guess(name, info.animations().into_iter());
                        return fail(at, format!("{} has no animation called \"{name}\"{hint}", info.name));
                    };
                    let column = column_of(info, if *once { "clip once" } else { "clip loop" });
                    return Ok(Do::Me(column.expect("every berry with clips has it"), Num::Const(place as f32 + if *stay { 0.5 } else { 0.0 })));
                }
                if *stay {
                    return fail(at, "Only clips and tracks can stay at their end");
                }
                let kind = self.kind.filter(|k| matches!(self.all.kinds[*k].picture, Picture::Bones(_)));
                let Some(kind) = kind else {
                    return fail(at, "Only a berry with bones or clips can do this. Give it a character, like: bones \"hero.ost\". Or say which pictures it means, like: clip \"run\" 4 to 9 speed 12. Or move it with keys, like: track \"run\" y 0 at 0, 20 at 0.5, 0 at 1");
                };
                let known = self.all.animations.iter().position(|a| a.kind == kind && a.name == *name);
                let place = known.unwrap_or_else(|| {
                    self.all.animations.push(Animation { at, kind, name: name.clone() });
                    self.all.animations.len() - 1
                });
                let seconds = match blend {
                    Some(e) => self.num(at, e)?,
                    None => Num::Const(self.all.kinds[kind].blend.unwrap_or(BLEND)),
                };
                let columns = if *once { ["bones once", "blend once"] } else { ["bones loop", "blend loop"] };
                let [which, long] = columns.map(|c| column_of(&self.all.kinds[kind], c).expect("every berry with bones has it"));
                let always = Yes::Compare(Op::Equal, Num::Const(0.0), Num::Const(0.0));
                Do::If(always, vec![Do::Me(which, Num::Const(place as f32)), Do::Me(long, seconds)], Vec::new())
            }
            What::Ask(ask) => {
                let effect = match ask {
                    Ask::Burst { effect, .. } => effects::effect_named(self.all, at, effect)?,
                    Ask::Line { from: None, .. } if self.kind.is_none() => {
                        return fail(at, "In the game part, say where the line begins too, like: line from 0, 0 to 100, 50");
                    }
                    Ask::Key(name) => self.action(at, name)?,
                    Ask::Rumble(..) => {
                        // So that the game can get ready for it.
                        self.hidden("rumble used", 0.0);
                        0
                    }
                    _ => 0,
                };
                effects::check_ask(ask, effect, self.kind, |e| self.num(at, e))?
            }
            What::Talk(name) => {
                let first = self.dialog(at, name)?;
                let place = |scope: &mut Self, name: &str| hidden(scope.all, name.into(), 0.0);
                let (step, waits, now) = (place(self, "talk at"), place(self, "talk waits"), place(self, "talking now"));
                // Whoever talks already is not interrupted.
                let quiet = Yes::Compare(Op::Equal, Num::Shared(now), Num::Const(0.0));
                Do::If(quiet, vec![
                    Do::Shared(step, Num::Const(first as f32)),
                    Do::Shared(waits, Num::Const(0.0)),
                    Do::Shared(now, Num::Const(1.0)),
                ], Vec::new())
            }
            What::StopTalking => {
                if self.all.dialogs.is_empty() {
                    return fail(at, "This game has no dialog yet. Add one, like: dialog Meeting");
                }
                let always = Yes::Compare(Op::Equal, Num::Const(0.0), Num::Const(0.0));
                let zero = |name: &str| Do::Shared(hidden(self.all, name.into(), 0.0), Num::Const(0.0));
                Do::If(always, ["talk at", "talk waits", "talking now"].map(zero).into(), Vec::new())
            }
            What::Restart(true) => Do::Go(Go::Game),
            What::Restart(false) => {
                self.level(at)?;
                Do::Go(Go::Again)
            }
            What::NextLevel => {
                self.level(at)?;
                Do::Go(Go::Next)
            }
            What::GoTo(name) if self.kind.is_some_and(|k| self.all.kinds[k].states.contains(name)) => {
                let to = Expr::Name(format!("{}{name}", crate::states::NAMED));
                return self.line(&Line { at, what: What::Set(None, "state".into(), None, to) });
            }
            What::GoTo(name) => {
                if let Some(kind) = self.kind.map(|k| &self.all.kinds[k]).filter(|k| !k.states.is_empty()) {
                    let known = kind.states.iter().chain(&self.all.levels);
                    if !self.all.levels.contains(name) {
                        let hint = guess(name, known.map(String::as_str));
                        return fail(at, format!("{} has no state called \"{name}\", and there is no level with this name{hint}", kind.name));
                    }
                }
                self.level(at)?;
                let Some(i) = self.all.levels.iter().position(|l| l == name) else {
                    let hint = guess(name, self.all.levels.iter().map(String::as_str));
                    return fail(at, format!("There is no level called \"{name}\"{hint}"));
                };
                Do::Go(Go::Level(i))
            }
            What::Play(sound, volume, pitch, here, group) => {
                if let Sound::Ready(name) = sound
                    && !SOUNDS.contains(&name.as_str())
                {
                    let hint = guess(name, SOUNDS.into_iter());
                    let known = SOUNDS.join(", ");
                    return fail(at, format!("There is no ready made sound \"{name}\"{hint}. There are: {known}. For a file, write: play \"{name}.wav\""));
                }
                let known = self.all.sounds.iter().position(|(_, s)| s == sound);
                let place = known.unwrap_or_else(|| {
                    self.all.sounds.push((at, sound.clone()));
                    self.all.sounds.len() - 1
                });
                let from = match (here, self.kind) {
                    (false, _) => [Num::Const(f32::NAN), Num::Const(f32::NAN)],
                    (true, Some(_)) => [Num::Me(0), Num::Me(1)],
                    (true, None) => return fail(at, "The game itself has no place. Only a berry can play a sound here"),
                };
                let mut volume = self.num(at, volume)?;
                // The volume of `sound` counts for all of them, and the player adds that later.
                if let Some(group) = group.as_ref().filter(|g| *g != "sound") {
                    let Some(place) = volume_of(self.all, group).filter(|_| group != "music") else {
                        return fail(at, no_group(self.all, group));
                    };
                    volume = Num::Op(Op::Mul, volume.into(), Num::Shared(place).into());
                }
                Do::Play(place, volume, self.num(at, pitch)?, from)
            }
            What::Glide(owner, name, to, seconds, how) => {
                if matches!(owner.as_deref(), Some("mouse" | "stick" | "stick2" | "trigger" | "area")) {
                    return fail(at, format!("\"{}\" can not be moved by the game", owner.as_deref().unwrap()));
                }
                let value = match owner {
                    Some(owner) => self.num(at, &Expr::Of(owner.clone(), name.clone()))?,
                    None => match self.kind.filter(|k| column_of(&self.all.kinds[*k], name).is_some() || !self.all.shared.iter().any(|s| s.0 == *name)) {
                        Some(kind) => Num::Me(self.column(at, kind, name)?),
                        None => self.num(at, &Expr::Name(name.clone()))?,
                    },
                };
                let (to, seconds) = (self.num(at, to)?, self.num(at, seconds)?);
                let shared = matches!(value, Num::Shared(_));
                let first = match value {
                    Num::Me(column) => {
                        let info = &mut self.all.kinds[self.kind.expect("it has columns")];
                        info.glides.iter().find(|g| g.0 == column).map(|g| g.1).unwrap_or_else(|| {
                            let first = info.columns.len();
                            info.columns.extend(GLIDE.iter().map(|(n, v)| (format!("{name} {n}"), *v)));
                            info.glides.push((column, first));
                            first
                        })
                    }
                    Num::Shared(place) => {
                        let known = self.all.game.glides.iter().find(|g| g.0 == place).map(|g| g.1);
                        known.unwrap_or_else(|| {
                            let (first, name) = (self.all.shared.len(), self.all.shared[place].0.clone());
                            self.all.shared.extend(GLIDE.iter().map(|(n, v)| (format!("{name} {n}"), *v)));
                            self.all.game.glides.push((place, first));
                            first
                        })
                    }
                    _ => return fail(at, format!("\"{name}\" can not glide. A value of this berry can, or one of the game, like: glide camera.zoom to 2 in 0.5")),
                };
                let set = if shared { Do::Shared } else { Do::Me };
                // Always true: three lines in the place of one.
                let always = Yes::Compare(Op::Equal, Num::Const(0.0), Num::Const(0.0));
                Do::If(always, vec![
                    set(first, to),
                    set(first + 1, seconds),
                    set(first + 2, Num::Const(*how as u32 as f32)),
                ], Vec::new())
            }
        })
    }

    /// A value in a text. A list is shown with everything in it.
    fn shown(&mut self, at: At, e: &Expr) -> Result<Num> {
        if let Expr::Name(name) = e
            && let Some(list) = self.list_named(name)
            && !self.locals.iter().any(|l| l.0 == *name)
            && !self.kind.is_some_and(|k| column_of(&self.all.kinds[k], name).is_some())
        {
            let texts = self.all.lists[list].texts as u8 as f32;
            return Ok(Num::Host(Find::Join, vec![Num::Const(list as f32), Num::Const(texts)]));
        }
        self.any(at, e)
    }

    /// Remembers the words of a text. Gives back their place and the values between them.
    fn text(&mut self, at: At, pieces: &[Piece]) -> Result<(usize, Vec<Num>)> {
        let mut text = vec![String::new()];
        let (mut values, mut names, mut texts) = (Vec::new(), Vec::new(), Vec::new());
        for piece in pieces {
            match piece {
                Piece::Text(t) => text.last_mut().unwrap().push_str(t),
                Piece::Value(e) => {
                    let action = if let Expr::Action(name, false) = e { Some(self.action(at, name)?) } else { None };
                    if action.is_some() {
                        names.push(values.len());
                    }
                    let value = match action {
                        Some(i) => Num::Const(i as f32),
                        None => self.shown(at, e)?,
                    };
                    if self.is_text(&value) {
                        texts.push(values.len());
                    }
                    values.push(value);
                    text.push(String::new());
                }
            }
        }
        let order: Vec<usize> = (0..values.len()).collect();
        let mut all = vec![Words { parts: text, values: order, names: names.clone(), texts: texts.clone() }];
        // The same text in every language that has it. Values can come in another order there.
        let show = |pieces: &[Piece]| pieces.iter().map(|p| format!("{p:?}")).collect::<Vec<_>>();
        let mine = show(pieces);
        let known: Vec<&String> = pieces.iter().zip(&mine).filter(|(p, _)| matches!(p, Piece::Value(_))).map(|p| p.1).collect();
        for (language, words) in &self.all.languages {
            let Some((at, _, new)) = words.iter().find(|w| show(&w.1) == mine) else {
                all.push(all[0].clone());
                continue;
            };
            let mut one = Words { parts: vec![String::new()], values: Vec::new(), names: names.clone(), texts: texts.clone() };
            for piece in crate::read::pieces(*at, new)? {
                match &piece {
                    Piece::Text(t) => one.parts.last_mut().unwrap().push_str(t),
                    Piece::Value(_) => {
                        let Some(i) = known.iter().position(|k| **k == format!("{piece:?}")) else {
                            return fail(*at, format!("In {language}, write the same values in {{ }} as in the words on the left"));
                        };
                        one.values.push(i);
                        one.parts.push(String::new());
                    }
                }
            }
            all.push(one);
        }
        self.all.texts.push(all);
        Ok((self.all.texts.len() - 1, values))
    }
}

/// Can 4 berries do this at the same time? Only if each one just looks after itself.
fn side_by_side(lines: &[Do]) -> bool {
    fn num(n: &Num) -> bool {
        match n {
            Num::Random(..) | Num::Other(_) | Num::Ray(..) | Num::Say(..) | Num::Host(..) => false,
            Num::Op(_, a, b) | Num::Min(a, b) | Num::Max(a, b) => num(a) && num(b),
            Num::One(_, a) | Num::Item(_, a) => num(a),
            Num::Flag(y) => yes(y),
            _ => true,
        }
    }
    fn yes(y: &Yes) -> bool {
        match y {
            Yes::Compare(_, a, b) => num(a) && num(b),
            Yes::And(a, b) | Yes::Or(a, b) => yes(a) && yes(b),
            Yes::Not(a) => yes(a),
            Yes::Key(_) => true,
        }
    }
    lines.iter().all(|line| match line {
        Do::Local(_, n) | Do::Me(_, n) => num(n),
        Do::If(check, a, b) => yes(check) && side_by_side(a) && side_by_side(b),
        Do::RemoveMe | Do::Here(_) => true,
        _ => false,
    })
}

/// About how much these lines have to work out.
fn work(lines: &[Do]) -> usize {
    fn num(n: &Num) -> usize {
        match n {
            Num::Op(_, a, b) | Num::Min(a, b) | Num::Max(a, b) => 1 + num(a) + num(b),
            Num::One(One::Sin | One::Cos, a) => 12 + num(a),
            Num::One(_, a) => 1 + num(a),
            Num::Item(_, a) => 6 + num(a),
            Num::Flag(y) => yes(y),
            _ => 0,
        }
    }
    fn yes(y: &Yes) -> usize {
        match y {
            Yes::Compare(_, a, b) => 1 + num(a) + num(b),
            Yes::And(a, b) | Yes::Or(a, b) => 1 + yes(a) + yes(b),
            Yes::Not(a) => yes(a),
            Yes::Key(_) => 0,
        }
    }
    let one = |line: &Do| match line {
        Do::Local(_, n) | Do::Me(_, n) => 1 + num(n),
        Do::If(check, a, b) => yes(check) + work(a) + work(b),
        _ => 1,
    };
    lines.iter().map(one).sum()
}

/// Columns of this berry and of the other one that the lines change.
fn changes(lines: &[Do], mine: &mut Vec<usize>, others: &mut Vec<usize>) {
    for line in lines {
        match line {
            Do::Me(c, _) => mine.push(*c),
            Do::Other(c, _) => others.push(*c),
            Do::If(_, a, b) => {
                changes(a, mine, others);
                changes(b, mine, others);
            }
            Do::Repeat(_, a) => changes(a, mine, others),
            _ => {}
        }
    }
    for list in [mine, others] {
        list.sort();
        list.dedup();
    }
}

pub(crate) fn numbers<const N: usize>(at: At, name: &str, setting: &Setting, example: &str) -> Result<[f32; N]> {
    if let Setting::Numbers(n) = setting
        && let Ok(n) = <[f32; N]>::try_from(n.as_slice())
    {
        return Ok(n);
    }
    fail(at, format!("Write {name} like this: {example}"))
}

const FONT: &str = "Write the file with the letters, like: font \"round.ttf\"";

fn font_file(all: &mut Checked, at: At, file: &str) -> usize {
    all.fonts.iter().position(|f| f.1 == file).unwrap_or_else(|| {
        all.fonts.push((at, file.into()));
        all.fonts.len() - 1
    })
}

/// `keys jump space w`
fn action(all: &Checked, at: At, words: &[String]) -> Result<Action> {
    let name = words[0].clone();
    if KEYS.contains(&name.to_lowercase().as_str()) || name.parse::<f32>().is_ok() {
        return fail(at, format!("\"{name}\" is already a key. Begin with what the player does, like: keys jump {name}"));
    }
    if all.actions.iter().any(|a| a.name == name) {
        return fail(at, format!("There are two lines with keys for \"{name}\". Write all of them in one line"));
    }
    let mut keys = Vec::new();
    for word in &words[1..] {
        let Some(key) = KEYS.iter().position(|k| *k == word.to_lowercase()) else {
            return fail(at, format!("I do not know the key \"{word}\"{}. Use a letter, a number, or: {}", guess(word, KEYS.into_iter()), KEYS[..8].join(", ")));
        };
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    Ok(Action { name, keys })
}

/// The most round buttons on a phone, besides the stick.
const MOST_BUTTONS: usize = 6;
const PHONE: &str = "Write what is on the screen of a phone, like: phone stick space. Or: phone arrows jump";

/// The key or the name for keys that a button on the screen stands for.
fn press(all: &Checked, at: At, name: &str) -> Result<crate::Press> {
    if let Some(i) = all.actions.iter().position(|a| a.name == name) {
        return Ok(crate::Press::Action(i));
    }
    let low = name.to_lowercase();
    match KEYS.iter().position(|k| *k == low) {
        Some(_) if low.ends_with("mouse") => fail(at, "A finger already is the mouse. Use a key, like: space"),
        Some(i) => Ok(crate::Press::Key(i)),
        None => {
            let hint = guess(name, all.actions.iter().map(|a| a.name.as_str()).chain(KEYS));
            fail(at, format!("I do not know the key \"{name}\"{hint}. {PHONE}. Give keys a name like this: keys jump space w"))
        }
    }
}

/// `corners 12`, `corners 12 8`, or `corners 4 to 12`.
fn corners(at: At, setting: &Setting) -> Result<[f32; 4]> {
    let two = |n: &[f32]| matches!(n.len(), 1 | 2).then(|| [n[0], *n.get(1).unwrap_or(&n[0])]);
    let both = match setting {
        Setting::Numbers(n) => two(n).map(|n| (n, n)),
        Setting::Range(a, b) => two(a).zip(two(b)),
        _ => None,
    };
    match both {
        Some(([a, b], [c, d])) if [a, b, c, d].iter().all(|n| *n >= 0.0) => Ok([a, b, c, d]),
        _ => fail(at, "Write how big the corners are that keep their size, like: corners 12. If 4 pixels in the picture should become 12: corners 4 to 12"),
    }
}

pub(crate) fn color(at: At, name: &str, setting: &Setting) -> Result<[u8; 4]> {
    let example = "255 200 60";
    let c = match setting {
        Setting::Numbers(n) if n.len() == 4 => numbers(at, name, setting, example)?,
        _ => {
            let [r, g, b] = numbers(at, name, setting, example)?;
            [r, g, b, 255.0]
        }
    };
    if c.iter().any(|c| !(0.0..=255.0).contains(c)) {
        return fail(at, "Colours go from 0 to 255");
    }
    Ok(c.map(|c| c as u8))
}

pub fn check(parts: &[Part]) -> Result<Checked> {
    // Few games need scale and shear, and then only for a few berries. Those get them.
    let mut added: Vec<Missing> = Vec::new();
    loop {
        let missing = Rc::default();
        let found = check_with(parts, &added, &missing);
        match (&found, missing.take()) {
            (Err(_), Some(one)) if !added.contains(&one) => added.push(one),
            _ => return found,
        }
    }
}

fn check_with(parts: &[Part], added: &[Missing], missing: &Rc<RefCell<Option<Missing>>>) -> Result<Checked> {
    let (parts, together) = together(parts)?;
    let mut all = Checked { pieces: together, missing: missing.clone(), ..Default::default() };
    let mut parts = parts.into_owned();
    for part in parts.extract_if(.., |p| p.language.is_some()) {
        let name = part.name.unwrap_or_default();
        let words = part.language.unwrap_or_default().into_iter();
        let words = words.map(|(at, from, to)| Ok((at, pieces(at, &from)?, to))).collect::<Result<_>>()?;
        all.languages.push((name, words));
    }
    let talks: Vec<Part> = parts.extract_if(.., |p| p.dialog.is_some()).collect();
    if !talks.is_empty() {
        for part in &talks {
            let name = part.name.clone().unwrap_or_default();
            if all.dialogs.contains(&name) {
                return fail(part.at, format!("There are two dialogs called \"{name}\""));
            }
            all.dialogs.push(name);
        }
        talk_values(&mut all);
        parts.extend(dialogs::ready_made(&parts)?);
    }
    let mut rules = Vec::new();
    for part in parts.iter_mut().filter(|p| !p.states.is_empty()) {
        rules.push((part.name.clone().unwrap_or_default(), crate::states::connect(part)?));
    }
    all.lists = crate::lists::lists_of(&parts)?;
    let endless = parts.iter().any(|p| p.blocks.iter().any(|b| matches!(b.1, When::Area(_))));
    let mut seen_game = false;

    // First the names, so parts can use each other in any order.
    for part in parts.iter().filter(|p| p.level) {
        let name = part.name.clone().unwrap_or_default();
        let berry = parts.iter().any(|p| !p.level && !p.effect && p.name == part.name);
        if berry || all.levels.contains(&name) {
            let what = if berry { "is already a berry" } else { "are two levels" };
            return fail(part.at, format!("There {what} called \"{name}\". Choose another name"));
        }
        all.levels.push(name);
    }
    let (mut camera, mut saved, mut chases, mut tiles) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut ignores, mut written, mut insides) = (Vec::new(), Vec::new(), Vec::new());
    let (mut lens_names, mut no_layer) = (Vec::new(), Vec::new());
    let (mut phone, mut presses) = (Vec::new(), Vec::new());
    for part in parts.iter().filter(|p| p.effect) {
        effects::check_effect(&mut all, part)?;
    }
    for part in parts.iter().filter(|p| !p.level && !p.effect) {
        let Some(name) = &part.name else {
            if std::mem::replace(&mut seen_game, true) {
                return fail(part.at, "There are two \"game\" parts. A game has only one");
            }
            for (at, name, setting) in &part.settings {
                match (name.as_str(), setting) {
                    ("title", Setting::Text(t)) => all.game.title = t.clone(),
                    ("title", _) => return fail(*at, "Write title like this: title \"My game\""),
                    ("size", _) => {
                        all.game.size = numbers(*at, name, setting, "size 960 640")?;
                        if all.game.size.iter().any(|s| !(64.0..=8192.0).contains(s)) {
                            return fail(*at, "The game size must be between 64 and 8192");
                        }
                    }
                    ("pixels", Setting::Words(w)) if matches!(w[..], [ref w] if w == "sharp" || w == "smooth") => {
                        all.game.sharp = w[0] == "sharp";
                    }
                    ("pixels", _) => return fail(*at, "Write: pixels sharp, or: pixels smooth"),
                    ("window", Setting::Words(w)) if w.len() == 1 && crate::WINDOWS.iter().any(|k| k.0 == w[0]) => {
                        all.game.window = crate::WINDOWS.iter().find(|k| k.0 == w[0]).unwrap().1;
                    }
                    ("window", _) => return fail(*at, "Write how the window begins: window normal, window fixed, window big or window full"),
                    ("pointer", Setting::Words(w)) if matches!(w[..], [ref w] if w == "on" || w == "off") => all.game.no_pointer = w[0] == "off",
                    ("pointer", _) => return fail(*at, "Write: pointer off, to hide the mouse over the game. Or: pointer on"),
                    ("pace", _) => {
                        let [pace] = numbers(*at, name, setting, "pace 60")?;
                        if !(10.0..=1000.0).contains(&pace) {
                            return fail(*at, "The pace is the most pictures in each second, from 10 to 1000");
                        }
                        all.game.pace = Some(pace);
                    }
                    ("icon", Setting::Text(file)) => all.game.icon = Some((*at, file.clone())),
                    ("icon", _) => return fail(*at, "Write which picture the finished game gets, like: icon \"icon.png\""),
                    ("version", Setting::Text(t)) => all.game.version = t.clone(),
                    ("version", _) => return fail(*at, "Write version like this: version \"1.0\""),
                    ("author", Setting::Text(t)) => all.game.author = t.clone(),
                    ("author", _) => return fail(*at, "Write author like this: author \"My name\""),
                    ("background", _) => all.game.background = color(*at, name, setting)?,
                    ("gravity", _) => [all.game.gravity] = numbers(*at, name, setting, "gravity 900")?,
                    ("camera", Setting::Words(w)) => camera = w.iter().map(|w| (*at, w.clone())).collect(),
                    ("camera", _) => return fail(*at, "Write which berry the camera follows, like: camera Player"),
                    _ if follow(&mut all.game.follow, *at, name, setting)? => {}
                    ("world", _) => all.game.world = Some(numbers(*at, name, setting, "world 3000 640")?),
                    ("save", Setting::Words(w)) => saved.extend(w.iter().map(|w| (*at, w.clone()))),
                    ("tile", Setting::Tile(tile)) => tiles.push((*at, tile.clone())),
                    ("tile", _) => return fail(*at, "Write a tile like this: tile \"#\" Ground"),
                    ("list", Setting::List(_)) => {}
                    ("list", _) => return fail(*at, "Write a list like this: list scores, or: list items \"Sword\", \"Shield\""),
                    ("save", _) => return fail(*at, "Write which values to keep, like: save best"),
                    ("shader", _) => {}
                    ("font", Setting::Text(file)) => all.game.font = Some(font_file(&mut all, *at, file)),
                    ("font", _) => return fail(*at, FONT),
                    ("keys", Setting::Words(w)) if w.len() > 1 => {
                        let action = action(&all, *at, w)?;
                        all.actions.push(action);
                    }
                    ("phone", Setting::Words(w)) => phone.extend(w.iter().map(|w| (*at, w.clone()))),
                    ("phone", _) => return fail(*at, PHONE),
                    ("keys", _) => return fail(*at, "Write a name, and the keys for it, like: keys jump space w padA"),
                    _ if name.strip_suffix(".volume").is_some_and(|group| group != "video") => {
                        let group = name.strip_suffix(".volume").unwrap();
                        let [volume] = numbers(*at, name, setting, &format!("{name} 0.5"))?;
                        if volume < 0.0 {
                            return fail(*at, format!("{name} goes from 0, which is silent, over 1, which is normal, up to 4"));
                        }
                        let place = hidden(&mut all, format!("volume {group}"), volume);
                        all.shared[place].1 = volume;
                    }
                    _ if effects::check_screen(&mut all, *at, name, setting)? => {}
                    _ => {
                        let hint = guess(name, ["title", "size", "background", "pixels", "gravity", "camera", "camera.speed", "camera.room", "camera.ahead", "camera.offset", "camera.fit", "camera.screens", "world", "save", "list", "tile", "shader", "tint", "font", "keys", "phone", "window", "pointer", "pace", "icon", "version", "author"].into_iter().chain(["glow"]).chain(effects::SCREEN.iter().map(|s| s.name)));
                        return fail(*at, format!("A game has no setting \"{name}\"{hint}"));
                    }
                }
            }
            effects::finish_screen(&mut all);
            for (at, name, value) in &part.values {
                if all.shared.iter().any(|(n, _)| n == name) {
                    return fail(*at, format!("\"{name}\" is already there"));
                }
                let (value, text) = first_value(*at, value)?;
                if text {
                    all.shared_texts.push(all.shared.len());
                }
                all.shared.push((name.clone(), value));
            }
            all.start += &part.start;
            continue;
        };
        if all.kinds.iter().any(|k| k.name == *name) {
            return fail(part.at, format!("There are two berries called \"{name}\""));
        }
        let mut kind = KindInfo { name: name.clone(), built_in: part.at.file == usize::MAX, ..Default::default() };
        let mut inner = Vec::new();
        if let Some(i) = rules.iter().position(|r| r.0 == *name) {
            let made = rules.swap_remove(i).1;
            (kind.machine, kind.rules, kind.outer, inner) = (true, made.rules, made.outer, made.values);
        }
        let (mut reach, mut picture, mut file, mut frames, mut moving) = (None, None, None, None, None);
        // A setting that needs a body, and whether it must be one that moves.
        let mut power: Option<(At, f32)> = None;
        let mut blend = None;
        let mut bodily: Option<(At, &String, bool)> = None;
        let mut zone: Vec<(&str, f32)> = Vec::new();
        let mut pivot = None;
        let mut autoplay = None;
        let mut lens = crate::lenses::Draft::default();
        // Values that come with light and other things for the eye.
        let mut eye = Vec::new();
        for (at, name, setting) in &part.settings {
            match (name.as_str(), setting) {
                ("picture", Setting::Words(w)) if matches!(w[..], [ref w] if w == "ball" || w == "square") => {
                    kind.picture = if w[0] == "ball" { Picture::Ball } else { Picture::Square };
                    picture = Some(*at);
                }
                ("text", Setting::Text(_)) => {
                    kind.text.get_or_insert_default();
                }
                ("text", _) => return fail(*at, "Write text like this: text \"Score {score}\""),
                ("align", Setting::Words(w)) if matches!(w[..], [ref w] if ["left", "center", "right"].contains(&w.as_str())) => {
                    kind.text = Some(match w[0].as_str() {
                        "left" => Align::Left,
                        "right" => Align::Right,
                        _ => Align::Center,
                    });
                }
                ("align", _) => return fail(*at, "Write align like this: align left, align center or align right"),
                ("picture", Setting::Text(name)) => {
                    (file, picture) = (Some((*at, name)), Some(*at));
                }
                (which @ ("bones" | "video"), Setting::Text(name)) => {
                    let list = if which == "bones" { &mut all.bones } else { &mut all.videos };
                    let place = list.iter().position(|p| p.name == *name).unwrap_or_else(|| {
                        list.push(PictureFile { at: *at, name: name.clone(), frames: [1, 1] });
                        list.len() - 1
                    });
                    kind.picture = if which == "bones" { Picture::Bones(place) } else { Picture::Video(place) };
                    if moving.replace(*at).is_some() {
                        return fail(*at, "A berry can only show one thing. Make two berries");
                    }
                }
                ("blend", _) => {
                    let [seconds] = numbers(*at, name, setting, "blend 0.3. That is how many seconds it takes from one animation to the next")?;
                    if seconds < 0.0 {
                        return fail(*at, "It can not take less than 0 seconds");
                    }
                    (kind.blend, blend) = (Some(seconds), Some(*at));
                }
                ("skin", Setting::Text(name)) => kind.skin = Some(name.clone()),
                ("skin", _) => return fail(*at, "Write which skin of the character, like: skin \"red\""),
                ("bones", _) => return fail(*at, "Write which character, like: bones \"hero.ost\". You can make one with Osteon 2D"),
                ("video", _) => return fail(*at, "Write which video, like: video \"intro.mp4\""),
                ("frames", Setting::Numbers(n)) if matches!(n.len(), 1 | 2) => {
                    let count = [n[0], *n.get(1).unwrap_or(&1.0)];
                    if count.iter().any(|c| c.fract() != 0.0 || !(1.0..=1000.0).contains(c)) {
                        return fail(*at, "The number of frames must be a whole number, like: frames 6");
                    }
                    frames = Some((*at, count.map(|c| c as u32)));
                }
                ("frames", _) => return fail(*at, "Write how many frames are side by side: frames 6. With 4 lines of them: frames 6 4"),
                ("picture", _) => {
                    return fail(*at, "Write picture like this: picture \"coin.png\", picture ball or picture square");
                }
                ("color", _) => kind.color = color(*at, name, setting)?,
                ("size", Setting::Numbers(n)) if n.len() == 1 => {
                    kind.size = [n[0]; 2];
                    kind.wanted = Wanted::Longest(n[0]);
                }
                ("size", _) => {
                    kind.size = numbers(*at, name, setting, "size 32, or: size 60 20")?;
                    kind.wanted = Wanted::Exact;
                }
                ("pivot", _) => pivot = Some(crate::pivots::read(*at, setting, kind.text.is_some())?),
                ("layer", _) => [kind.layer] = numbers(*at, name, setting, "layer 2")?,
                ("stands", Setting::Words(w)) if w.is_empty() => kind.stands = Some(f32::NAN),
                ("stands", _) => kind.stands = Some(numbers::<1>(*at, name, setting, "stands. Or how far the feet are below its middle: stands 20")?[0]),
                ("font", Setting::Text(file)) => kind.font = Some(font_file(&mut all, *at, file)),
                ("font", _) => return fail(*at, FONT),
                ("corners", _) => kind.corners_stay = Some(corners(*at, setting)?),
                // Only for the list in the editor.
                ("group", Setting::Text(_)) => {}
                ("group", _) => return fail(*at, "Write the name of the group in quotes, like: group \"Enemies\""),
                ("always", Setting::Words(w)) if w.is_empty() => kind.always = true,
                ("choice", Setting::Words(w)) if w.is_empty() => kind.choice = true,
                ("choice", _) => return fail(*at, "Write only: choice"),
                ("press", Setting::Words(w)) if w.len() == 1 => {
                    kind.press = Some(crate::Press::Key(0));
                    presses.push((all.kinds.len(), *at, w[0].clone()));
                }
                ("press", _) => return fail(*at, "Write which key this button on the screen is, like: press space"),
                ("label", Setting::Text(_)) => kind.label = true,
                ("label", _) => return fail(*at, "Write the words on it like this: label \"Start\""),
                (_, Setting::Widget(new)) => {
                    if kind.tool.replace(new.what).is_some() {
                        return fail(*at, "A berry can only be one of these: slider, switch, bar, field or options");
                    }
                    written.push((all.kinds.len(), *at, new.clone()));
                }
                ("round", _) => {
                    let [round] = numbers(*at, name, setting, "round 12")?;
                    kind.round = Some(round.max(0.0));
                }
                ("wide", _) => {
                    let [wide] = numbers(*at, name, setting, "wide 400")?;
                    kind.wide = Some(wide.max(1.0));
                }
                ("letters", _) => {
                    let [letters] = numbers(*at, name, setting, "letters 30")?;
                    kind.letters = Some(letters.max(0.0));
                }
                ("clip", Setting::Clip(clip)) => {
                    if kind.clips.iter().any(|c| c.name == clip.name) {
                        return fail(*at, format!("There are two clips called \"{}\"", clip.name));
                    }
                    kind.clips.push(clip.clone());
                }
                ("clip", _) => return fail(*at, "Write which pictures it means, like: clip \"run\" 4 to 9 speed 12"),
                ("track", Setting::Track(track)) => {
                    if kind.tracks.iter().any(|t| (&t.name, &t.value) == (&track.name, &track.value)) {
                        return fail(*at, format!("There are two tracks for {} in \"{}\"", track.value, track.name));
                    }
                    kind.tracks.push(track.clone());
                }
                ("track", _) => return fail(*at, "Write how much a value is at which second, like: track \"open\" angle 0 at 0, 90 at 0.5"),
                ("autoplay", Setting::Words(w)) if matches!(w[..], [ref w] if w == "off") => autoplay = Some((*at, None)),
                ("autoplay", Setting::Text(name)) => autoplay = Some((*at, Some(name))),
                ("autoplay", _) => return fail(*at, "Write which animation plays by itself, like: autoplay \"idle\". Or: autoplay off"),
                ("states", Setting::Words(w)) => kind.states = w.clone(),
                ("states", _) => return fail(*at, "Write the names of the states, like: states idle run jump"),
                ("fixed", Setting::Words(w)) if !w.is_empty() => {
                    let mut corner = [0.0; 2];
                    for word in w {
                        match word.as_str() {
                            "left" => corner[0] = -1.0,
                            "right" => corner[0] = 1.0,
                            "top" => corner[1] = 1.0,
                            "bottom" => corner[1] = -1.0,
                            _ => return fail(*at, "Write a corner or an edge of the screen, like: fixed top left"),
                        }
                    }
                    kind.fixed = true;
                    kind.corner = Some(corner);
                }
                (flag @ ("solid" | "platform" | "physics" | "fixed"), Setting::Words(w)) if w.is_empty() => {
                    let body = match flag {
                        "solid" => Body::Solid,
                        "platform" => Body::Platform,
                        "physics" => Body::Physics,
                        _ => {
                            kind.fixed = true;
                            continue;
                        }
                    };
                    if kind.body != Body::None {
                        return fail(*at, "A berry can only be one of these: solid, platform or physics");
                    }
                    kind.body = body;
                }
                ("solid" | "platform" | "physics" | "fixed" | "always", _) => return fail(*at, format!("Write only: {name}")),
                ("turns", Setting::Words(w)) if w.is_empty() => kind.turns = true,
                ("turns", _) => return fail(*at, "Write only: turns"),
                ("shape", Setting::Numbers(n)) => {
                    if kind.box_given {
                        return fail(*at, "It can only have one shape. Keep one line: box, capsule or shape");
                    }
                    kind.corners = cut(n).or_else(|message| fail(*at, message))?;
                    let far = |i: usize| kind.corners.iter().flatten().map(|c| c[i].abs()).fold(0.0, f32::max);
                    (kind.half, kind.box_given) = (Some([far(0), far(1)]), true);
                }
                ("shape", _) => return fail(*at, "Write the corners of the shape, like: shape -20 -20, 20 -20, 0 30"),
                ("ignore", Setting::Words(w)) if !w.is_empty() => {
                    ignores.push((all.kinds.len(), *at, w.clone()));
                    bodily = bodily.or(Some((*at, name, false)));
                }
                ("ignore", _) => return fail(*at, "Write which berries it goes through, like: ignore Coin"),
                (shape @ ("box" | "capsule"), _) => {
                    let example = if shape == "box" { "box 40 60" } else { "capsule 30 60" };
                    let size: [f32; 2] = numbers(*at, name, setting, example)?;
                    if kind.box_given {
                        return fail(*at, "It can only have one shape. Keep one line: box, capsule or shape");
                    }
                    (kind.half, kind.box_given) = (Some(size.map(|s| s.abs() * 0.5)), true);
                    kind.capsule = shape == "capsule";
                }
                ("bounce", _) => {
                    [kind.bounce] = numbers(*at, name, setting, "bounce 0.5")?;
                    if !(0.0..=1.0).contains(&kind.bounce) {
                        return fail(*at, "Bounce goes from 0 (not at all) to 1 (it never stops)");
                    }
                    bodily = Some((*at, name, false));
                }
                ("friction", _) => {
                    kind.friction = Some(numbers::<1>(*at, name, setting, "friction 0.5")?[0].max(0.0));
                    bodily = Some((*at, name, false));
                }
                ("weight", _) => {
                    [kind.weight] = numbers(*at, name, setting, "weight 2")?;
                    if kind.weight <= 0.0 {
                        return fail(*at, "The weight must be more than 0");
                    }
                    bodily = Some((*at, name, true));
                }
                ("gravity", _) => {
                    [kind.gravity] = numbers(*at, name, setting, "gravity 0.5")?;
                    bodily = Some((*at, name, true));
                }
                ("parallax", Setting::Numbers(n)) if matches!(n.len(), 1 | 2) => {
                    kind.parallax = [n[0], *n.get(1).unwrap_or(&n[0])];
                    if kind.parallax.iter().any(|p| !(-10.0..=10.0).contains(p)) {
                        return fail(*at, "Parallax goes from 0, which is very far away, to 1, which moves like the world. More than 1 is in front");
                    }
                }
                ("parallax", _) => return fail(*at, "Write how much it moves with the camera, like: parallax 0.3. Or sideways and up: parallax 0.3 1"),
                ("endless", Setting::Words(w)) if w.is_empty() => kind.endless = [-1.0, 0.0],
                ("endless", Setting::Numbers(n)) if matches!(n.len(), 1 | 2) => {
                    kind.endless = [n[0], *n.get(1).unwrap_or(&0.0)];
                    if kind.endless.iter().any(|s| *s != 0.0 && *s < 8.0) || kind.endless == [0.0; 2] {
                        return fail(*at, "It comes again after at least 8, like: endless 1200");
                    }
                }
                ("endless", _) => return fail(*at, "Write: endless. Or how far it is to the next one, like: endless 1200. Up and down too: endless 1200 800"),
                ("clear", Setting::Words(w)) if w.is_empty() => kind.clear = true,
                ("clear", _) => return fail(*at, "Write only: clear"),
                ("chase", Setting::Words(w)) if w.len() == 1 => chases.push((all.kinds.len(), *at, w[0].clone())),
                ("chase", _) => return fail(*at, "Write which berry it runs after, like: chase Player. How fast: speed = 90"),
                ("inside", Setting::Words(w)) if w.len() == 1 => {
                    insides.push((all.kinds.len(), *at, w[0].clone()));
                    kind.cut = true;
                }
                ("inside", _) => return fail(*at, "Write the berry in whose box it is seen, like: inside Window"),
                ("wind", Setting::Numbers(n)) if matches!(n.len(), 1 | 2) => {
                    kind.wind = Some(*n.get(1).unwrap_or(&0.0));
                    zone.push(("wind", n[0]));
                }
                ("wind", _) => return fail(*at, "Write how strong the wind is and where it blows to, like: wind 600 90. 0 is to the right, 90 is up"),
                ("magnet", Setting::Numbers(n)) if n.len() == 2 && n[1] > 0.0 => {
                    kind.magnet = Some(n[1]);
                    zone.push(("magnet", n[0]));
                }
                ("magnet", _) => return fail(*at, "Write how strongly it pulls and how far, like: magnet 1500 200. Less than 0 pushes away"),
                ("swims", Setting::Words(w)) if w.is_empty() => {
                    kind.swims = Some(2.0);
                    bodily = Some((*at, name, true));
                }
                ("swims", _) => {
                    let [swims] = numbers(*at, name, setting, "swims. Or how strongly the water lifts it: swims 2")?;
                    kind.swims = Some(swims.max(0.0));
                    bodily = Some((*at, name, true));
                }
                ("motor", Setting::Words(w)) if w.is_empty() => {
                    kind.motor = Some(360.0);
                    bodily = Some((*at, name, true));
                }
                ("motor", _) => {
                    let [motor] = numbers(*at, name, setting, "motor 360. That is how many degrees it turns each second")?;
                    kind.motor = Some(motor);
                    bodily = Some((*at, name, true));
                }
                ("power", _) => {
                    let [value] = numbers(*at, name, setting, "power 2")?;
                    power = Some((*at, value.max(0.0)));
                }
                _ if crate::lenses::read(&mut lens, *at, name, setting)? => {}
                _ if effects::check_berry(&mut kind, &mut eye, *at, name, setting)? => {}
                ("reach", _) => reach = Some(numbers::<1>(*at, name, setting, "reach 16")?[0]),
                _ => {
                    let known = [
                        "picture", "bones", "skin", "blend", "video", "frames", "text", "align", "color", "size", "layer", "reach", "box", "capsule", "solid", "platform",
                        "physics", "bounce", "friction", "weight", "gravity", "fixed", "always", "choice", "press", "label", "clip", "states", "chase", "use", "turns", "shape", "ignore", "parallax", "endless", "clear", "stands", "font", "corners", "slider", "switch", "bar", "field", "round", "wide", "letters", "group",
                        "camera", "camera.zoom", "camera.angle", "camera.speed", "camera.room", "camera.ahead", "camera.offset", "camera.fit", "camera.screens", "camera.hides", "camera.shows", "seen", "fills",
                        "swims", "motor", "power", "wind", "magnet", "inside", "options", "light", "bright", "cone", "aim", "shadow", "relief", "water", "waves", "reflect", "flow", "trail", "thick", "stream", "shader", "pivot", "track", "autoplay",
                    ];
                    let hint = guess(name, known.into_iter());
                    return fail(*at, format!("A berry has no setting \"{name}\"{hint}. For a value, write: {name} = 5"));
                }
            }
        }
        if let Some((at, name)) = file {
            let count = frames.map_or([1, 1], |f| f.1);
            let known = all.pictures.iter().position(|p| p.name == *name && p.frames == count);
            kind.picture = Picture::File(known.unwrap_or_else(|| {
                all.pictures.push(PictureFile { at, name: name.clone(), frames: count });
                all.pictures.len() - 1
            }));
            kind.frames = frames.map(|f| f.1);
        } else if let Some((at, _)) = frames {
            return fail(at, "\"frames\" needs a picture file, like: picture \"walk.png\"");
        }
        if kind.endless[0] < 0.0 && kind.text.is_some() {
            return fail(part.at, "How far is it to the next text? Like: endless 1200");
        }
        let layer = kind.parallax != [1.0; 2] || kind.endless != [0.0; 2];
        if layer && kind.body != Body::None {
            return fail(part.at, "A layer with \"parallax\" or \"endless\" is only there to look at, so it can not be solid or have physics. Make another berry for that");
        }
        if kind.parallax != [1.0; 2] && kind.fixed {
            return fail(part.at, "\"fixed\" stays on the screen already. Write only \"fixed\", or only \"parallax\"");
        }
        if kind.endless != [0.0; 2] && matches!(kind.picture, Picture::Bones(_)) {
            return fail(part.at, "A character with bones can not be endless");
        }
        if kind.stands.is_some() && (layer || kind.fixed || kind.clear) {
            return fail(part.at, "\"stands\" is for berries that stand in the world. It does not go together with fixed, clear, parallax or endless");
        }
        let words = kind.text.is_some() || kind.label;
        if kind.font.is_some() && !words {
            return fail(part.at, "Only a berry with words has a font, like: text \"Hello\"");
        }
        if kind.corners_stay.is_some() && (kind.text.is_some() || matches!(kind.picture, Picture::Bones(_) | Picture::Video(_))) {
            return fail(part.at, "\"corners\" is only for a berry with a picture");
        }
        let given: Vec<&str> = part.settings.iter().map(|s| s.1.as_str()).collect();
        crate::lenses::finish(&mut lens, &mut kind, &given, all.kinds.iter().filter(|k| k.lens.is_some()).count())?;
        lens_names.extend(lens.names.drain(..).map(|(at, what, name)| (all.kinds.len(), at, what, name)));
        if !given.contains(&"layer") {
            no_layer.push(all.kinds.len());
        }
        effects::fits(&kind, &given, part.at)?;
        widgets::finish(&mut kind, &given, part.at)?;
        eye.extend(widgets::columns(&kind));
        if kind.water.is_some() {
            kind.picture = Picture::Square;
            if !given.contains(&"color") {
                kind.color = effects::WATER_COLOR;
            }
        }
        if let (Some(relief), Some((at, _, Setting::Text(file)))) = (&mut kind.relief, part.settings.iter().rfind(|s| s.1 == "relief")) {
            let count = kind.frames.unwrap_or([1, 1]);
            let known = all.pictures.iter().position(|p| p.name == *file && p.frames == count);
            relief.file = Some(known.unwrap_or_else(|| {
                all.pictures.push(PictureFile { at: *at, name: file.clone(), frames: count });
                all.pictures.len() - 1
            }));
        }
        if !kind.clips.is_empty() && kind.frames.is_none() {
            return fail(part.at, "A clip needs a picture with frames, like: picture \"hero.png\", and: frames 8 4");
        }
        if kind.label && kind.text.is_some() {
            return fail(part.at, "This berry is a text already. Only other berries can have a label on them");
        }
        if kind.skin.is_some() && !matches!(kind.picture, Picture::Bones(_)) {
            return fail(part.at, "Only a berry with bones has a skin, like: bones \"hero.ost\"");
        }
        if let Some(at) = moving
            && (picture.is_some() || kind.text.is_some())
        {
            return fail(at, "A berry can only show one thing: a picture, a text, bones or a video. Make two berries");
        }
        if kind.text.is_some() {
            if !part.settings.iter().any(|(_, name, _)| name == "text") {
                return fail(part.at, "\"align\" is only for berries with text, like: text \"Hello\"");
            }
            if let Some(at) = picture {
                return fail(at, "A berry has a picture or a text, not both. Make two berries");
            }
            if kind.size[0] != kind.size[1] {
                return fail(part.at, "The size of a text is one number, like: size 32");
            }
        }
        if kind.motor.is_some() && !kind.turns {
            return fail(part.at, "A motor needs something that can turn. Write two more lines: physics, and: turns");
        }
        if let Some((at, _)) = power && kind.motor.is_none() {
            return fail(at, "\"power\" needs one more line: motor 360");
        }
        if let Some((at, name, moves)) = bodily {
            if kind.body == Body::None {
                return fail(at, format!("\"{name}\" needs one more line: physics{}", if moves { "" } else { ", or: solid" }));
            }
            if moves && kind.body != Body::Physics {
                return fail(at, format!("\"{name}\" is only for berries with physics"));
            }
        }
        if reach.is_some() && (kind.box_given || kind.body == Body::Platform) {
            return fail(part.at, "It touches with a box or a capsule already. Take out the line with reach");
        }
        if kind.capsule && kind.body == Body::Platform {
            return fail(part.at, "A platform is always a box, like: box 100 20");
        }
        if kind.text.is_some() && kind.body != Body::None && reach.is_none() && !kind.box_given {
            return fail(part.at, "A text needs a box to be solid or to have physics, like: box 100 30");
        }
        kind.reach_given = reach.is_some();
        kind.reach = reach.unwrap_or(0.0);
        kind.shape_up();
        for (name, value) in [("x", 0.0), ("y", 0.0), ("z", kind.layer), ("angle", 0.0)] {
            kind.columns.push((name.into(), value));
        }
        if kind.frames.is_some() {
            for (name, value) in MOVING {
                kind.columns.push((name.into(), value));
            }
        }
        let bones = matches!(kind.picture, Picture::Bones(_));
        let own: [(bool, &[(&str, f32)]); 10] = [
            (kind.press.is_some(), &[("held", 0.0)]),
            // A finger must find all of a text.
            (kind.press.is_some() && kind.text.is_some(), &[("text wide", 0.0)]),
            (kind.corner.is_some(), &[("corner x", 0.0), ("corner y", 0.0)]),
            (!kind.clips.is_empty() || !kind.tracks.is_empty(), if bones { &CLIPS[1..] } else { &CLIPS }),
            (!kind.tracks.is_empty(), &TRACKS),
            (!kind.states.is_empty(), &[("state", 0.0), ("lasted", 0.0), ("state before", 0.0)]),
            (kind.machine, &[(crate::states::INSIDE, -1.0)]),
            (kind.choice, &[("chosen", 0.0)]),
            (kind.swims.is_some(), &[("swims", kind.swims.unwrap_or_default()), ("wet", 0.0)]),
            (kind.motor.is_some(), &[("motor", kind.motor.unwrap_or_default()), ("power", power.map_or(1.0, |p| p.1))]),
        ];
        for (_, columns) in own.into_iter().filter(|o| o.0) {
            kind.columns.extend(columns.iter().map(|(name, value)| (name.to_string(), *value)));
        }
        kind.columns.extend(inner);
        for (name, value) in zone {
            // The last line counts.
            kind.columns.retain(|c| c.0 != name);
            kind.columns.push((name.into(), value));
        }
        if kind.cut && (kind.clear || kind.stands.is_some() || kind.water.is_some()) {
            return fail(part.at, "\"inside\" does not go together with clear, stands or water");
        }
        if let Some((at, name)) = autoplay {
            let names = kind.animations();
            if names.is_empty() {
                return fail(at, "It has no animation. Make one first, like: track \"open\" angle 0 at 0, 90 at 0.5");
            }
            let place = match name {
                None => -1.0,
                Some(name) => match names.iter().position(|n| n == name) {
                    Some(place) => place as f32,
                    None => return fail(at, format!("It has no animation called \"{name}\"{}", guess(name, names.into_iter()))),
                },
            };
            let first = column_of(&kind, "clip loop").expect("just made");
            kind.columns[first].1 = place;
        }
        if let Some(animate) = kind.columns.iter_mut().find(|c| c.0 == "animate" && !kind.clips.is_empty()) {
            // The clips know their own speed.
            animate.1 = 0.0;
        }
        let more: &[(&str, f32)] = match kind.picture {
            Picture::Bones(_) => &BONES,
            Picture::Video(_) => &VIDEO,
            _ => &[],
        };
        kind.columns.extend(more.iter().map(|(name, value)| (name.to_string(), *value)));
        if let (Some(at), false) = (blend, bones) {
            return fail(at, "Only a character with bones can blend its animations, like: bones \"hero.ost\"");
        }
        if let Some(seconds) = kind.blend {
            kind.columns.iter_mut().filter(|c| c.0.starts_with("blend ")).for_each(|c| c.1 = seconds);
        }
        if kind.body == Body::Physics {
            for (name, value) in PHYSICS {
                kind.columns.push((name.into(), value));
            }
            if kind.turns {
                kind.columns.push((SPIN.into(), 0.0));
            }
        }
        let chasing = chases.last().is_some_and(|c: &(usize, At, String)| c.0 == all.kinds.len());
        if chasing {
            if matches!(kind.body, Body::Solid | Body::Platform) {
                return fail(part.at, "Something solid can not chase. Take out that line, or write: physics");
            }
            kind.columns.push(("speed".into(), 100.0));
        }
        if kind.light.is_some() && !eye.iter().any(|e| e.0 == "bright") {
            eye.push(("bright", 1.0));
        }
        if kind.cone && !eye.iter().any(|e| e.0 == "aim") {
            eye.push(("aim", 0.0));
        }
        let more_eye: [(bool, &[(&'static str, f32)]); 2] = [(kind.water.is_some(), &effects::WATER), (kind.trail.is_some(), &[("thick", 0.0)])];
        for value in more_eye.into_iter().filter(|m| m.0).flat_map(|m| m.1) {
            if !eye.iter().any(|e| e.0 == value.0) {
                eye.push(*value);
            }
        }
        kind.columns.extend(eye.iter().map(|(name, value)| (name.to_string(), *value)));
        kind.columns.extend(crate::lenses::columns(&lens, &kind));
        let given = |name: &str| STRETCH.iter().any(|s| s.0 == name);
        let stretches = added.contains(&Missing::Stretch(name.clone())) || part.values.iter().any(|v| given(&v.1)) || kind.tracks.iter().any(|t| given(&t.value));
        if stretches {
            kind.columns.extend(STRETCH.iter().map(|(name, value)| (name.to_string(), *value)));
        }
        let turns_around = |name: &str| PIVOT[..2].iter().any(|p| p.0 == name);
        let pivots = pivot.is_some() || added.contains(&Missing::Pivot(name.clone())) || part.values.iter().any(|v| turns_around(&v.1)) || kind.tracks.iter().any(|t| turns_around(&t.value));
        let colored = |name: &str| TINT.iter().any(|t| t.0 == name);
        let tints = added.contains(&Missing::Tint(name.clone())) || part.values.iter().any(|v| colored(&v.1)) || kind.tracks.iter().any(|t| colored(&t.value));
        if tints {
            let color = kind.color.map(|c| c as f32);
            kind.columns.extend(TINT.iter().zip([1.0, color[0], color[1], color[2]]).map(|((name, _), value)| (name.to_string(), value)));
        }
        if pivots {
            // Its place is another column from now on, so that is the one that every script finds.
            kind.columns.iter_mut().zip(crate::MIDDLE).for_each(|(c, middle)| c.0 = middle.into());
            kind.columns.extend(PIVOT.iter().map(|(name, value)| (name.to_string(), *value)));
            let first = kind.pivot().expect("just made");
            match pivot {
                Some(crate::pivots::Pivot::At(at)) => (0..2).for_each(|i| kind.columns[first + i].1 = at[i]),
                Some(crate::pivots::Pivot::Side(side)) => kind.pivot_side = Some(side),
                None => {}
            }
            kind.pivot_up();
        }
        for (at, name, value) in &part.values {
            let (value, text) = first_value(*at, value)?;
            if text {
                if column_of(&kind, name).is_some() {
                    return fail(*at, format!("\"{name}\" is a number, so it can not be words"));
                }
                kind.texts.push(kind.columns.len());
            }
            match column_of(&kind, name) {
                Some(c @ (X | Y | ANGLE)) => kind.columns[c].1 = value,
                Some(c) if kind.frames.is_some() && MOVING.iter().any(|m| m.0 == name) => kind.columns[c].1 = value,
                Some(c) if kind.body == Body::Physics && PHYSICS.iter().any(|m| m.0 == name) => kind.columns[c].1 = value,
                Some(c) if kind.body == Body::Physics && kind.turns && name == SPIN => kind.columns[c].1 = value,
                Some(c) if more.iter().any(|m| m.0 == name) => kind.columns[c].1 = value,
                Some(c) if (stretches && given(name)) || (tints && colored(name)) => kind.columns[c].1 = value,
                Some(c) if pivots && PIVOT.iter().any(|p| p.0 == name) => {
                    if turns_around(name) && pivot.is_some() {
                        return fail(*at, "Its pivot is already given. Take out this line or the one with: pivot");
                    }
                    kind.columns[c].1 = value;
                }
                Some(c) if chasing && name == "speed" => kind.columns[c].1 = value,
                Some(c) if eye.iter().any(|e| e.0 == name) => kind.columns[c].1 = value,
                Some(Z) => return fail(*at, "To choose what is in front, write: layer 2"),
                Some(_) => return fail(*at, format!("\"{name}\" is already there")),
                None => kind.columns.push((name.clone(), value)),
            }
        }
        let names = kind.animations().len();
        for (i, track) in kind.tracks.clone().iter().enumerate() {
            let at = part.settings.iter().find(|s| matches!(&s.2, Setting::Track(t) if t == track)).map_or(part.at, |s| s.0);
            let pictures = !kind.clips.is_empty() && ["frame", "row", "animate"].contains(&track.value.as_str());
            let column = match column_of(&kind, &track.value) {
                Some(_) if pictures => return fail(at, "Its pictures are chosen by the clips. Give the clip and the track the same name, then they play together"),
                Some(Z) => return fail(at, "What is in front can not move. Other values can, like: y, angle, scale or opacity"),
                Some(c) if kind.is_text(c) => return fail(at, format!("\"{}\" is words. Only numbers can move", track.value)),
                Some(c) => c,
                None => {
                    let known = kind.columns.iter().map(|c| c.0.as_str()).chain(STRETCH.iter().chain(&TINT).chain(&PIVOT).map(|s| s.0));
                    return fail(at, format!("{name} has no value called \"{}\"{}", track.value, guess(&track.value, known)));
                }
            };
            let place = kind.animations().iter().position(|n| *n == track.name).expect("it is one of them");
            let tracked = kind.tracked.iter().position(|t| t.column == column).unwrap_or_else(|| {
                let usual = if crate::tracks::begins_at_0(&track.value) { 0.0 } else { kind.columns[column].1 };
                kind.tracked.push(crate::tracks::Tracked { column, moved: kind.columns.len(), usual, tracks: vec![None; names] });
                kind.columns.push((format!("{} moved", track.value), usual));
                kind.tracked.len() - 1
            });
            kind.tracked[tracked].tracks[place] = Some(i);
        }
        debug_assert!(kind.columns.len() >= OWN);
        for one in added {
            if let Missing::Heir(kind_name, value, text) = one
                && kind_name == name
            {
                if *text {
                    kind.texts.push(kind.columns.len());
                }
                kind.heirs.push((kind.columns.len(), value.clone()));
                kind.columns.push((heir_column(value.as_deref()), 0.0));
            }
        }
        if !all.levels.is_empty() {
            // 1 for berries that stay when a level ends.
            kind.columns.push(("stays always".into(), 0.0));
        }
        all.kinds.push(kind);
    }
    for kind in all.kinds.iter_mut().filter(|k| k.text.is_some() || k.label) {
        kind.font = kind.font.or(all.game.font);
    }
    for (kind, at, name) in presses {
        all.kinds[kind].press = Some(press(&all, at, &name)?);
    }
    for (at, name) in phone {
        let new = match name.as_str() {
            "stick" => crate::Press::Stick,
            "arrows" => crate::Press::Arrows,
            _ => press(&all, at, &name)?,
        };
        if all.game.phone.contains(&new) {
            return fail(at, format!("\"{name}\" is there two times"));
        }
        all.game.phone.push(new);
    }
    if all.game.phone.contains(&crate::Press::Stick) && all.game.phone.contains(&crate::Press::Arrows) {
        return fail(parts.iter().find(|p| p.name.is_none()).unwrap().at, "On a phone there is only room for one of these: stick or arrows");
    }
    if all.game.phone.iter().filter(|p| matches!(p, crate::Press::Key(_) | crate::Press::Action(_))).count() > MOST_BUTTONS {
        return fail(parts.iter().find(|p| p.name.is_none()).unwrap().at, format!("There is only room for {MOST_BUTTONS} buttons on a phone"));
    }
    for (kind, at, names) in ignores {
        let scope = Scope { all: &mut all, kind: Some(kind), other: None, locals: Vec::new(), word_locals: Vec::new(), local_count: 0, rays: Vec::new() };
        let mut found = Vec::new();
        for name in &names {
            found.extend(if name == "me" { vec![kind] } else { scope.kinds_named(at, name)? });
        }
        all.kinds[kind].ignores.extend(found);
    }
    let size = all.game.size;
    crate::lenses::sort(&mut all.kinds, &no_layer, size);
    if let Some(kind) = all.kinds.iter().position(|k| k.lens.as_ref().is_some_and(|l| l.whole)).filter(|_| all.game.world.is_none()) {
        let at = parts.iter().find(|p| p.name.as_ref() == Some(&all.kinds[kind].name)).map_or(At::default(), |p| p.at);
        return fail(at, "\"camera world\" needs to know how big the world is. Write it under \"game\", like: world 3000 640");
    }
    for (kind, at, what, name) in lens_names {
        use crate::lenses::Wants;
        let scope = Scope { all: &mut all, kind: Some(kind), other: None, locals: Vec::new(), word_locals: Vec::new(), local_count: 0, rays: Vec::new() };
        let found = scope.kinds_named(at, &name)?;
        if what == Wants::SeenBy {
            if found.iter().any(|k| all.kinds[*k].lens.is_none()) {
                return fail(at, format!("{name} has no camera, so nobody can see something in it. It needs a line like: camera Player"));
            }
            all.kinds[kind].seen_by.extend(found);
            continue;
        }
        let lens = all.kinds[kind].lens.as_mut().expect("only cameras have such names");
        let list = match what {
            Wants::Follows => &mut lens.follows,
            Wants::Hides => &mut lens.hides,
            _ => &mut lens.shows,
        };
        list.extend(found);
    }
    for (kind, at, name) in insides {
        let scope = Scope { all: &mut all, kind: Some(kind), other: None, locals: Vec::new(), word_locals: Vec::new(), local_count: 0, rays: Vec::new() };
        let found = scope.kinds_named(at, &name)?;
        if found.contains(&kind) {
            return fail(at, "A berry can not be inside of itself. Use another berry as the frame");
        }
        all.kinds[kind].inside = found;
    }
    for (kind, at, new) in written {
        let mut scope = Scope { all: &mut all, kind: Some(kind), other: None, locals: Vec::new(), word_locals: Vec::new(), local_count: 0, rays: Vec::new() };
        let mut source = |e: &crate::read::Expr, text: bool| {
            let n = scope.any(at, e)?;
            if scope.is_text(&n) != text {
                return fail(at, if text { "A field needs a value with words, like: name = \"\"" } else { "Here must be a number, but these are words" });
            }
            match n {
                Num::Me(column) => Ok(Source::Own(column)),
                Num::Shared(place) => Ok(Source::Shared(place)),
                Num::Const(n) => Ok(Source::Fixed(n)),
                _ => fail(at, "This must be a value of this berry or of the game"),
            }
        };
        let (value, ends) = (source(&new.value, new.what == Tool::Field)?, [source(&new.ends[0], false)?, source(&new.ends[1], false)?]);
        if matches!(value, Source::Fixed(_)) {
            return fail(at, "This can not be changed. Use a value of this berry or of the game");
        }
        all.kinds[kind].widget = Some(Widget { what: new.what, value, ends, step: new.step, hint: number_of(&new.hint), choices: new.choices.iter().map(|c| number_of(c)).collect(), most: new.most });
    }
    for (kind, at, name) in chases {
        let Some(i) = all.kinds.iter().position(|k| k.name == name) else {
            let hint = guess(&name, all.kinds.iter().map(|k| k.name.as_str()));
            return fail(at, format!("There is no berry called \"{name}\"{hint}"));
        };
        if i == kind {
            return fail(at, "A berry can not chase its own kind");
        }
        all.kinds[kind].chase = Some(i);
    }
    for (at, name) in camera {
        let Some(i) = all.kinds.iter().position(|k| k.name == name) else {
            let hint = guess(&name, all.kinds.iter().map(|k| k.name.as_str()));
            return fail(at, format!("There is no berry called \"{name}\"{hint}"));
        };
        if !all.game.camera.contains(&i) {
            all.game.camera.push(i);
        }
        for name in ["camera x", "camera y"] {
            hidden(&mut all, name.into(), 0.0);
        }
    }
    for (at, name) in saved {
        let name = match name.strip_suffix(".volume") {
            Some(group) if volume_of(&mut all, group).is_some() => format!("volume {group}"),
            Some(group) => return fail(at, no_group(&all, group)),
            None if name == "language" => "language now".into(),
            None => name,
        };
        if name == "language now" {
            hidden(&mut all, name.clone(), 0.0);
        }
        if let Some(i) = all.lists.iter().position(|l| l.name == name) {
            if !all.saved_lists.contains(&i) {
                all.saved_lists.push(i);
            }
            continue;
        }
        let Some(i) = all.shared.iter().position(|(n, _)| *n == name) else {
            let hint = guess(&name, all.shared.iter().map(|s| s.0.as_str()));
            return fail(at, format!("The game has no value called \"{name}\"{hint}. Only values under \"game\" can be saved"));
        };
        if !all.saved.contains(&i) {
            all.saved.push(i);
        }
    }

    for (at, tile) in tiles {
        if all.tiles.iter().any(|t| t.letter == tile.letter) {
            return fail(at, format!("There are two tiles with the letter \"{}\"", tile.letter));
        }
        let Some(kind) = all.kinds.iter().find(|k| k.name == tile.berry) else {
            let hint = guess(&tile.berry, all.kinds.iter().map(|k| k.name.as_str()));
            return fail(at, format!("There is no berry called \"{}\"{hint}", tile.berry));
        };
        match (kind.frames, tile.edges) {
            (Some([4, 4]), true) => {}
            (_, true) => return fail(at, format!("For edges, {} needs a picture with 4 lines of 4 frames: frames 4 4", kind.name)),
            (None, _) if tile.frame.is_some() => {
                return fail(at, format!("{} has only one picture. For more, it needs a line like: frames 4", kind.name));
            }
            _ => {}
        }
        // The maps look different then.
        all.start += &format!("{tile:?}\n");
        all.tiles.push(tile);
    }

    effects::connect(&mut all, &parts)?;

    // Then what they do. The game goes first, then the levels and the berries from top to bottom.
    if endless {
        // Everything knows which part of the world it was made for.
        all.kinds.iter_mut().for_each(|k| k.columns.push(("area of".into(), 0.0)));
    }
    let mut ordered: Vec<&Part> = parts.iter().filter(|p| p.name.is_none()).collect();
    ordered.extend(parts.iter().filter(|p| p.level));
    ordered.extend(parts.iter().filter(|p| p.name.is_some() && !p.level && !p.effect));
    for part in ordered {
        if part.level {
            all.start += &format!("{:?}\n{}", part.name, part.start);
        }
        let kind = part.name.as_ref().filter(|_| !part.level).map(|n| all.kinds.iter().position(|k| k.name == *n).unwrap());
        for (at, name, setting) in &part.settings {
            if let (Some(_), "text" | "label", Setting::Text(text)) = (kind, name.as_str(), setting) {
                let mut scope =
                    Scope { all: &mut all, kind, other: None, locals: Vec::new(), word_locals: Vec::new(), local_count: 0, rays: Vec::new() };
                let (text, values) = scope.text(*at, &pieces(*at, text)?)?;
                let rays = scope.rays;
                all.blocks.push(Block {
                    at: *at,
                    kind,
                    happens: Happens::Text,
                    wide: false,
                    changes_me: Vec::new(),
                    changes_other: Vec::new(),
                    rays,
                    work: 1,
                });
                all.code.push(Code { lines: vec![Do::Write(text, values)], locals: 0 });
            }
        }
        for (at, when, lines) in &part.blocks {
            let mut scope =
                Scope { all: &mut all, kind, other: None, locals: Vec::new(), word_locals: Vec::new(), local_count: 0, rays: Vec::new() };
            let level = part.name.as_ref().filter(|_| part.level);
            let level = level.and_then(|n| scope.all.levels.iter().position(|l| l == n));
            let happens = match when {
                When::Start => level.map_or(Happens::Start, Happens::Level),
                When::Frame | When::Seconds(_) => Happens::Frame,
                When::Area(size) => {
                    if kind.is_some() || part.level {
                        return fail(*at, "\"every area\" belongs to the game, not to a berry");
                    }
                    if scope.all.game.area.replace(*size).is_some() {
                        return fail(*at, "There can only be one \"every area\"");
                    }
                    Happens::Area
                }
                When::Touch(name) => {
                    if kind.is_none() {
                        return fail(*at, "\"touch\" belongs inside a berry");
                    }
                    let other = scope.kind_named(*at, name)?;
                    scope.other = Some(other);
                    Happens::Touch(other)
                }
            };
            let code = scope.lines(lines);
            let mut code = code.map_err(|e| explain(&scope.all.pieces, *at, part.name.as_ref(), e))?;
            if let When::Seconds(seconds) = when {
                // A hidden value counts the time. A name with a space can not be typed by a user.
                let seconds = scope.num(*at, seconds)?;
                let (get, set): (Num, fn(usize, Num) -> Do) = match kind {
                    Some(k) => {
                        let columns = &mut scope.all.kinds[k].columns;
                        columns.push((format!("timer {} {}", at.file, at.line), 0.0));
                        (Num::Me(columns.len() - 1), Do::Me)
                    }
                    None => {
                        scope.all.shared.push((format!("timer {} {}", at.file, at.line), 0.0));
                        (Num::Shared(scope.all.shared.len() - 1), Do::Shared)
                    }
                };
                let slot = match get {
                    Num::Me(i) | Num::Shared(i) => i,
                    _ => unreachable!(),
                };
                let with = |op, n: Num| Num::Op(op, get.clone().into(), n.into());
                code.insert(0, set(slot, with(Op::Sub, seconds.clone())));
                let due = Yes::Compare(Op::MoreEqual, get.clone(), seconds);
                code = vec![set(slot, with(Op::Add, Num::Dt)), Do::If(due, code, Vec::new())];
            }
            let (locals, rays) = (scope.local_count, scope.rays);
            let (mut mine, mut others) = (Vec::new(), Vec::new());
            changes(&code, &mut mine, &mut others);
            let wide = kind.is_some() && !matches!(happens, Happens::Touch(_)) && side_by_side(&code);
            all.blocks.push(Block { at: *at, kind, happens, wide, changes_me: mine, changes_other: others, rays, work: work(&code) });
            all.code.push(Code { lines: code, locals });
        }
    }
    let mut steps: Vec<Option<Step>> = talks.iter().map(|_| None).collect();
    for (i, part) in talks.iter().enumerate() {
        cut_dialog(&mut all, part.dialog.as_ref().unwrap(), part.at, i + 1, 0, &mut steps)?;
    }
    for (i, step) in steps.into_iter().enumerate() {
        let (at, lines, locals, rays) = step.expect("every step is cut");
        let (changes_me, changes_other) = (Vec::new(), Vec::new());
        all.blocks.push(Block { at, kind: None, happens: Happens::Talk(i + 1), wide: false, changes_me, changes_other, rays, work: work(&lines) });
        all.code.push(Code { lines, locals });
    }
    for (at, kind, name) in &all.asked {
        let me = &all.kinds[*kind];
        let parents: Vec<&KindInfo> = all.sticks.iter().filter(|s| s.0 == *kind).map(|s| &all.kinds[s.1]).collect();
        if parents.is_empty() {
            return fail(*at, format!("{} has no parent. Put its \"make\" inside of another one, or write: stick to Player", me.name));
        }
        let words = me.texts.contains(&column_of(me, &heir_column(Some(name))).expect("it was added"));
        let has = |k: &&&KindInfo| column_of(k, name).is_some();
        if !parents.iter().any(|k| has(&k)) {
            let hint = guess(name, parents.iter().flat_map(|k| &k.columns).map(|(n, _)| n.as_str()));
            return fail(*at, format!("{} has no value called \"{name}\"{hint}", parents[0].name));
        }
        if let Some(bad) = parents.iter().find(|k| column_of(k, name).is_some_and(|c| k.texts.contains(&c) != words)) {
            return fail(*at, format!("\"{name}\" is words in one berry and a number in another one, like in {}", bad.name));
        }
    }
    Ok(all)
}
