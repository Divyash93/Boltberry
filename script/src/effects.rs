//! Everything for the eye: particles, lights, screen effects and shaders.

use crate::check::{Checked, Do, Num};
use crate::read::{At, Expr, Part, Reader, Setting, Token};
use crate::{Error, KindInfo, Picture, PictureFile, Relief, X, Y};

/// Ready made effects. The first ones are what most games need.
pub const EFFECTS: [&str; 6] = ["sparks", "explosion", "smoke", "fire", "dust", "magic"];

/// A number of a screen effect. Scripts can change it while the game runs.
#[derive(Clone, Copy, Debug)]
pub struct Control {
    pub name: &'static str,
    /// If only the word is written.
    pub usual: f32,
    /// If the word is not written at all.
    pub first: f32,
    pub range: [f32; 2],
}

const fn control(name: &'static str, usual: f32, first: f32, range: [f32; 2]) -> Control {
    Control { name, usual, first, range }
}

/// Every number of all screen effects.
pub const SCREEN: [Control; 57] = [
    control("dark", 0.8, 0.0, [0.0, 1.0]),
    control("bloom", 0.6, 0.0, [0.0, 4.0]),
    control("vignette", 0.5, 0.0, [0.0, 1.0]),
    control("grey", 1.0, 0.0, [0.0, 1.0]),
    control("scanlines", 0.3, 0.0, [0.0, 1.0]),
    control("blocky", 4.0, 0.0, [0.0, 64.0]),
    control("exposure", 0.5, 0.0, [-4.0, 4.0]),
    control("brightness", 0.2, 0.0, [-1.0, 1.0]),
    control("contrast", 0.2, 0.0, [-1.0, 1.0]),
    control("shadows", 0.3, 0.0, [-1.0, 1.0]),
    control("highlights", 0.3, 0.0, [-1.0, 1.0]),
    control("bloom.threshold", 0.5, 0.5, [0.0, 1.0]),
    control("bloom.softness", 0.5, 0.5, [0.0, 1.0]),
    control("bloom.size", 0.25, 0.25, [0.0, 1.0]),
    control("bloom.red", 255.0, 255.0, [0.0, 255.0]),
    control("bloom.green", 255.0, 255.0, [0.0, 255.0]),
    control("bloom.blue", 255.0, 255.0, [0.0, 255.0]),
    control("temperature", 0.3, 0.0, [-1.0, 1.0]),
    control("tint", 0.2, 0.0, [-1.0, 1.0]),
    control("vibrance", 0.4, 0.0, [-1.0, 1.0]),
    control("saturation", 0.3, 0.0, [-1.0, 1.0]),
    control("shadows.strength", 0.3, 0.0, [0.0, 1.0]),
    control("shadows.red", 60.0, 60.0, [0.0, 255.0]),
    control("shadows.green", 110.0, 110.0, [0.0, 255.0]),
    control("shadows.blue", 200.0, 200.0, [0.0, 255.0]),
    control("midtones.strength", 0.3, 0.0, [0.0, 1.0]),
    control("midtones.red", 200.0, 200.0, [0.0, 255.0]),
    control("midtones.green", 90.0, 90.0, [0.0, 255.0]),
    control("midtones.blue", 140.0, 140.0, [0.0, 255.0]),
    control("highlights.strength", 0.3, 0.0, [0.0, 1.0]),
    control("highlights.red", 255.0, 255.0, [0.0, 255.0]),
    control("highlights.green", 180.0, 180.0, [0.0, 255.0]),
    control("highlights.blue", 90.0, 90.0, [0.0, 255.0]),
    control("sharpen", 0.6, 0.0, [0.0, 4.0]),
    control("sharpen.size", 1.0, 1.0, [0.5, 16.0]),
    control("noise", 0.15, 0.0, [0.0, 1.0]),
    control("noise.size", 1.0, 1.0, [0.5, 32.0]),
    control("noise.still", 1.0, 0.0, [0.0, 1.0]),
    control("vignette.size", 0.6, 0.6, [0.0, 1.5]),
    control("vignette.softness", 0.8, 0.8, [0.0, 1.5]),
    control("vignette.roundness", 1.0, 0.0, [-1.0, 1.0]),
    control("vignette.x", 0.0, 0.0, [-8192.0, 8192.0]),
    control("vignette.y", 0.0, 0.0, [-8192.0, 8192.0]),
    control("vignette.red", 0.0, 0.0, [0.0, 255.0]),
    control("vignette.green", 0.0, 0.0, [0.0, 255.0]),
    control("vignette.blue", 0.0, 0.0, [0.0, 255.0]),
    control("blur", 6.0, 0.0, [0.0, 64.0]),
    control("blur.size", 0.4, 0.4, [0.0, 1.5]),
    control("blur.softness", 0.6, 0.6, [0.0, 1.5]),
    control("blur.roundness", 1.0, 0.0, [-1.0, 1.0]),
    control("blur.x", 0.0, 0.0, [-8192.0, 8192.0]),
    control("blur.y", 0.0, 0.0, [-8192.0, 8192.0]),
    control("sun", 0.5, 0.0, [0.0, 1.0]),
    control("sun.angle", 120.0, 120.0, [-360.0, 360.0]),
    control("sun.length", 80.0, 80.0, [0.0, 100_000.0]),
    // These two are for the ear.
    control("echo", 0.4, 0.0, [0.0, 1.0]),
    control("muffle", 0.8, 0.0, [0.0, 1.0]),
];

/// The place of a word in [`SCREEN`], for code that knows that it is there.
pub const fn control_place(name: &str) -> usize {
    let name = name.as_bytes();
    let mut i = 0;
    while i < SCREEN.len() {
        let other = SCREEN[i].name.as_bytes();
        let mut same = name.len() == other.len();
        let mut at = 0;
        while same && at < name.len() {
            same = name[at] == other[at];
            at += 1;
        }
        if same {
            return i;
        }
        i += 1;
    }
    panic!("no such screen effect")
}

/// The number that a word like `blur` or `vignette.size` means. `glow` is an older word for `bloom`.
pub fn screen_word(name: &str) -> Option<&'static Control> {
    let new = match name.strip_prefix("glow") {
        Some(rest) if rest.is_empty() || rest.starts_with('.') => format!("bloom{rest}"),
        _ => name.into(),
    };
    SCREEN.iter().find(|s| s.name == new)
}

/// What can stand behind the dot of a screen effect.
pub(crate) fn parts_of(owner: &str) -> Vec<&'static str> {
    let owner = if owner == "glow" { "bloom" } else { owner };
    SCREEN.iter().filter_map(|s| s.name.strip_prefix(owner)?.strip_prefix('.')).collect()
}

/// How the particles of an effect look and move.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectInfo {
    pub name: String,
    /// How many at once. For a berry with a `stream`: how many each second.
    pub amount: f32,
    /// Seconds. Every particle gets something between the two.
    pub life: [f32; 2],
    pub speed: [f32; 2],
    /// Where they fly to, in degrees: 0 is right, 90 is up.
    pub direction: f32,
    /// How wide they spread around the direction. 360 is everywhere.
    pub spread: f32,
    /// At the beginning and at the end.
    pub size: [f32; 2],
    pub color: [[u8; 4]; 2],
    /// How strongly they fall. 1 is like berries, less than 0 goes up.
    pub gravity: f32,
    /// How quickly the air stops them.
    pub slow: f32,
    /// Degrees each second.
    pub spin: f32,
    /// None is a soft dot.
    pub picture: Option<Picture>,
    /// Bright, like fire: colours add up.
    pub glow: bool,
    pub layer: f32,
    /// Stays on the screen when the camera moves.
    pub fixed: bool,
}

impl Default for EffectInfo {
    fn default() -> Self {
        Self {
            name: String::new(),
            amount: 30.0,
            life: [0.4, 0.8],
            speed: [60.0, 200.0],
            direction: 90.0,
            spread: 360.0,
            size: [10.0; 2],
            color: [[255; 4], [255, 255, 255, 0]],
            gravity: 0.0,
            slow: 0.0,
            spin: 0.0,
            picture: None,
            glow: false,
            layer: 0.0,
            fixed: false,
        }
    }
}

impl EffectInfo {
    /// One of [`EFFECTS`].
    pub fn ready_made(name: &str) -> Option<Self> {
        let [r, g, b] = [[255, 225, 130, 255], [255, 90, 20, 0], [255, 60, 10, 0]];
        let base = Self { name: name.into(), ..Self::default() };
        Some(match name {
            "sparks" => Self { life: [0.3, 0.7], speed: [80.0, 320.0], size: [8.0, 2.0], color: [r, g], gravity: 0.5, slow: 1.0, glow: true, ..base },
            "explosion" => Self { amount: 80.0, life: [0.3, 0.9], speed: [20.0, 420.0], size: [34.0, 8.0], color: [r, b], slow: 3.0, glow: true, ..base },
            "smoke" => Self {
                amount: 20.0,
                life: [1.0, 2.0],
                speed: [20.0, 60.0],
                spread: 50.0,
                size: [16.0, 56.0],
                color: [[165, 165, 172, 150], [110, 110, 120, 0]],
                gravity: -0.02,
                slow: 0.6,
                ..base
            },
            "fire" => Self { amount: 60.0, life: [0.35, 0.9], speed: [40.0, 120.0], spread: 36.0, size: [30.0, 6.0], color: [[255, 190, 70, 220], b], gravity: -0.1, glow: true, ..base },
            "dust" => Self { amount: 12.0, life: [0.3, 0.6], speed: [20.0, 90.0], spread: 160.0, size: [8.0, 22.0], color: [[200, 185, 160, 140], [200, 185, 160, 0]], slow: 3.0, ..base },
            "magic" => Self { amount: 25.0, life: [0.6, 1.4], speed: [10.0, 90.0], size: [12.0, 2.0], color: [[150, 220, 255, 255], [190, 80, 255, 0]], gravity: -0.05, slow: 1.0, glow: true, ..base },
            _ => return None,
        })
    }
}

/// A shader file, and which own values it gets.
#[derive(Clone, Debug, PartialEq)]
pub struct Shading {
    /// Place in [`crate::Program::shaders`].
    pub file: usize,
    /// Columns of the berry, or for the screen: places of shared values. At most 4.
    pub own: Vec<usize>,
}

/// An instruction for the eye, as it is written.
#[derive(Clone, Debug)]
pub enum Ask {
    Burst { effect: String, count: Option<Expr>, at: Option<[Expr; 2]>, direction: Option<Expr>, color: Option<[Expr; 3]> },
    /// A line that is there for one frame. Without a start it begins at the berry.
    Line { from: Option<[Expr; 2]>, to: [Expr; 2], color: Option<[Expr; 3]>, thick: Option<Expr> },
    Shake(Expr),
    /// `shake on` and `shake off`
    Shaking(bool),
    Flash { color: Option<[Expr; 3]>, seconds: Expr },
    /// True goes to the colour, false comes back from it.
    Fade { out: bool, color: Option<[Expr; 3]>, seconds: Expr },
    /// How strongly the gamepad shakes, and how long.
    Rumble(Expr, Expr),
    /// The next key that is pressed is the new one for this.
    Key(String),
    /// All keys are again as the script says.
    ResetKeys,
}

/// What a running script asked for. Values that were not given are NaN.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Asked {
    /// The place in [`crate::Program::effects`].
    Burst { effect: usize, at: [f32; 2], count: f32, direction: f32, color: [f32; 3] },
    /// The place of its berry in [`crate::Program::kinds`], if it has one.
    Line { kind: Option<usize>, from: [f32; 2], to: [f32; 2], color: [f32; 3], thick: f32 },
    Shake(f32),
    Shaking(bool),
    Flash { seconds: f32, color: [f32; 3] },
    Fade { out: bool, seconds: f32, color: [f32; 3] },
    Rumble { strength: f32, seconds: f32 },
    /// Place in [`crate::Program::actions`].
    Key(usize),
    ResetKeys,
}

const SHAKE: u32 = 0;
const SHAKING: u32 = 1;
const FLASH: u32 = 2;
const FADE: u32 = 3;
const RUMBLE: u32 = 4;
const KEY: u32 = 5;
const RESET_KEYS: u32 = 6;
const LINE: u32 = 7;
/// This number and all above it are bursts.
const BURST: u32 = 8;

impl Asked {
    pub(crate) fn new(what: u32, values: &[f32]) -> Self {
        let n = |i: usize| values.get(i).copied().unwrap_or(f32::NAN);
        match what {
            SHAKE => Self::Shake(n(0)),
            SHAKING => Self::Shaking(n(0) != 0.0),
            FLASH => Self::Flash { seconds: n(0), color: [n(1), n(2), n(3)] },
            FADE => Self::Fade { seconds: n(0), color: [n(1), n(2), n(3)], out: n(4) != 0.0 },
            RUMBLE => Self::Rumble { strength: n(0), seconds: n(1) },
            KEY => Self::Key(n(0) as usize),
            RESET_KEYS => Self::ResetKeys,
            LINE => Self::Line { from: [n(0), n(1)], to: [n(2), n(3)], color: [n(4), n(5), n(6)], thick: n(7), kind: (n(8) >= 0.0).then(|| n(8) as usize) },
            _ => Self::Burst { effect: (what - BURST) as usize, at: [n(0), n(1)], count: n(2), direction: n(3), color: [n(4), n(5), n(6)] },
        }
    }
}

type Result<T> = std::result::Result<T, Error>;

fn fail<T>(at: At, message: impl Into<String>) -> Result<T> {
    Err(Error { at, message: message.into() })
}

/// Reads `burst`, `shake`, `flash` or `fade`. None if the line is something else, also when
/// it changes a value that has such a name.
pub(crate) fn read(r: &mut Reader) -> Result<Option<Ask>> {
    let at = r.at;
    if let Some(Token::Sign("=" | "+=" | "-=" | "*=" | "/=" | ".")) = r.tokens.get(1) {
        return Ok(None);
    }
    fn color(r: &mut Reader) -> Result<Option<[Expr; 3]>> {
        Ok(if r.word("color") { Some([r.expr()?, r.expr()?, r.expr()?]) } else { None })
    }
    fn seconds(r: &mut Reader, most: f32) -> Result<Expr> {
        if r.tokens.is_empty() || matches!(r.tokens, [Token::Name(n), ..] if n == "color") {
            return Ok(Expr::Number(most));
        }
        let seconds = r.expr()?;
        if !r.word("seconds") && !r.word("second") {
            return fail(r.at, "Say how long it takes, like: 0.5 seconds");
        }
        Ok(seconds)
    }
    /// The colour can stand before or after the time.
    fn both(r: &mut Reader, most: f32) -> Result<(Option<[Expr; 3]>, Expr)> {
        let first = color(r)?;
        let time = seconds(r, most)?;
        Ok((if first.is_some() { first } else { color(r)? }, time))
    }
    Ok(Some(if r.word("burst") {
        let effect = r.any_name("an effect, like: burst sparks")?;
        let (mut count, mut place, mut direction, mut tint) = (None, None, None, None);
        while !r.tokens.is_empty() {
            if r.word("at") {
                let x = r.expr()?;
                if !r.sign(",") {
                    return fail(at, format!("Write the place like this: burst {effect} at 100, -50"));
                }
                place = Some([x, r.expr()?]);
            } else if r.word("direction") {
                direction = Some(r.expr()?);
            } else if matches!(r.tokens, [Token::Name(n), ..] if n == "color") {
                tint = color(r)?;
            } else if count.is_none() {
                count = Some(r.expr()?);
            } else {
                return fail(at, format!("Write it like this: burst {effect} 30 at x, y color 255 200 60"));
            }
        }
        Ask::Burst { effect, count, at: place, direction, color: tint }
    } else if matches!(r.tokens, [Token::Name(a), Token::Name(b), ..] if a == "line" && (b == "to" || b == "from")) {
        r.tokens = &r.tokens[1..];
        fn point(r: &mut Reader) -> Result<[Expr; 2]> {
            let x = r.expr()?;
            if !r.sign(",") {
                return fail(r.at, "Write the end of the line like this: line to 100, -50");
            }
            Ok([x, r.expr()?])
        }
        let (mut from, mut to, mut tint, mut thick) = (None, None, None, None);
        while !r.tokens.is_empty() {
            if r.word("from") {
                from = Some(point(r)?);
            } else if r.word("to") {
                to = Some(point(r)?);
            } else if r.word("thick") {
                thick = Some(r.expr()?);
            } else if matches!(r.tokens, [Token::Name(n), ..] if n == "color") {
                tint = color(r)?;
            } else {
                return fail(at, "Write it like this: line to x, y color 255 0 0 thick 3. It can begin somewhere else: line from 0, 0 to x, y");
            }
        }
        let Some(to) = to else { return fail(at, "Where does the line go to? Like: line to Player.x, Player.y") };
        Ask::Line { from, to, color: tint, thick }
    } else if r.word("shake") {
        if r.word("on") {
            Ask::Shaking(true)
        } else if r.word("off") {
            Ask::Shaking(false)
        } else if r.tokens.is_empty() {
            Ask::Shake(Expr::Number(10.0))
        } else {
            Ask::Shake(r.expr()?)
        }
    } else if r.word("rumble") {
        let alone = r.tokens.is_empty();
        let strength = if alone { Expr::Number(0.6) } else { r.expr()? };
        let time = if r.tokens.is_empty() { Expr::Number(0.25) } else {
            r.word("for");
            seconds(r, 0.25)?
        };
        Ask::Rumble(strength, time)
    } else if matches!(r.tokens, [Token::Name(a), Token::Name(b), ..] if a == "ask" && b == "key") {
        r.tokens = &r.tokens[2..];
        Ask::Key(r.any_name("for what, like: ask key jump")?)
    } else if matches!(r.tokens, [Token::Name(a), Token::Name(b)] if a == "reset" && b == "keys") {
        r.tokens = &[];
        Ask::ResetKeys
    } else if r.word("flash") {
        let (color, seconds) = both(r, 0.25)?;
        Ask::Flash { color, seconds }
    } else if r.word("fade") {
        let out = !r.word("in");
        if out {
            r.word("out");
        }
        let (color, seconds) = both(r, 1.0)?;
        Ask::Fade { out, color, seconds }
    } else {
        return Ok(None);
    }))
}

/// The place of an effect. Ready made ones are only added when they are used.
pub(crate) fn effect_named(all: &mut Checked, at: At, name: &str) -> Result<usize> {
    if let Some(i) = all.effects.iter().position(|e| e.name == name) {
        return Ok(i);
    }
    let Some(ready) = EffectInfo::ready_made(name) else {
        let known: Vec<&str> = all.effects.iter().map(|e| e.name.as_str()).chain(EFFECTS).collect();
        let hint = crate::check::guess(name, known.into_iter());
        return fail(at, format!("There is no effect called \"{name}\"{hint}. Ready made are: {}. Or make your own: effect {name}", EFFECTS.join(", ")));
    };
    all.effects.push(ready);
    Ok(all.effects.len() - 1)
}

/// Turns an instruction into numbers. `effect` is the place of its effect or key, `me` is the
/// place of the berry, and `num` works out one number.
pub(crate) fn check_ask(ask: &Ask, effect: usize, me: Option<usize>, mut num: impl FnMut(&Expr) -> Result<Num>) -> Result<Do> {
    const NONE: Num = Num::Const(f32::NAN);
    let mut list = |from: &[Option<&Expr>]| -> Result<Vec<Num>> { from.iter().map(|e| e.map_or(Ok(NONE), &mut num)).collect() };
    fn three(color: &Option<[Expr; 3]>) -> [Option<&Expr>; 3] {
        std::array::from_fn(|i| color.as_ref().map(|c| &c[i]))
    }
    Ok(match ask {
        Ask::Burst { count, at: place, direction, color, .. } => {
            let mut values = match place {
                Some([x, y]) => list(&[Some(x), Some(y)])?,
                None if me.is_some() => vec![Num::Me(X), Num::Me(Y)],
                None => vec![Num::Const(0.0); 2],
            };
            values.extend(list(&[count.as_ref(), direction.as_ref()])?);
            values.extend(list(&three(color))?);
            Do::Ask(BURST + effect as u32, values)
        }
        Ask::Line { from, to: [x, y], color, thick } => {
            let mut values = match from {
                Some([x, y]) => list(&[Some(x), Some(y)])?,
                None => vec![Num::Me(X), Num::Me(Y)],
            };
            values.extend(list(&[Some(x), Some(y)])?);
            values.extend(list(&three(color))?);
            values.extend(list(&[thick.as_ref()])?);
            values.push(Num::Const(me.map_or(-1.0, |k| k as f32)));
            Do::Ask(LINE, values)
        }
        Ask::Shake(n) => Do::Ask(SHAKE, list(&[Some(n)])?),
        Ask::Rumble(strength, seconds) => Do::Ask(RUMBLE, list(&[Some(strength), Some(seconds)])?),
        Ask::Key(_) => Do::Ask(KEY, vec![Num::Const(effect as f32)]),
        Ask::ResetKeys => Do::Ask(RESET_KEYS, Vec::new()),
        Ask::Shaking(on) => Do::Ask(SHAKING, vec![Num::Const(*on as u8 as f32)]),
        Ask::Flash { color, seconds } => {
            let [r, g, b] = three(color);
            Do::Ask(FLASH, list(&[Some(seconds), r, g, b])?)
        }
        Ask::Fade { out, color, seconds } => {
            let [r, g, b] = three(color);
            let mut values = list(&[Some(seconds), r, g, b])?;
            values.push(Num::Const(*out as u8 as f32));
            Do::Ask(FADE, values)
        }
    })
}

/// One number, or two with `to` between them.
fn range(at: At, name: &str, setting: &Setting, example: &str) -> Result<[f32; 2]> {
    match setting {
        Setting::Numbers(n) if n.len() == 1 => Ok([n[0]; 2]),
        Setting::Range(a, b) if a.len() == 1 && b.len() == 1 => Ok([a[0], b[0]]),
        _ => fail(at, format!("Write {name} like this: {example}")),
    }
}

fn one(at: At, name: &str, setting: &Setting, example: &str) -> Result<f32> {
    match setting {
        Setting::Numbers(n) if n.len() == 1 => Ok(n[0]),
        _ => fail(at, format!("Write {name} like this: {example}")),
    }
}

fn picture_file(all: &mut Checked, at: At, name: &str) -> Picture {
    let known = all.pictures.iter().position(|p| p.name == name && p.frames == [1, 1]);
    Picture::File(known.unwrap_or_else(|| {
        all.pictures.push(PictureFile { at, name: name.into(), frames: [1, 1] });
        all.pictures.len() - 1
    }))
}

/// Reads an `effect` part.
pub(crate) fn check_effect(all: &mut Checked, part: &Part) -> Result<()> {
    let name = part.name.clone().unwrap_or_default();
    if all.effects.iter().any(|e| e.name == name) {
        return fail(part.at, format!("There are two effects called \"{name}\""));
    }
    if let Some((at, value, _)) = part.values.first() {
        return fail(*at, format!("An effect has only settings. Write it without the sign: {value} 5"));
    }
    if let Some((at, ..)) = part.blocks.first() {
        return fail(*at, "An effect does nothing by itself. Start it in a berry, like: burst sparks");
    }
    // Something called `fire` begins as the ready made fire, so only the difference is written.
    let mut e = EffectInfo::ready_made(&name).unwrap_or(EffectInfo { name, ..Default::default() });
    for (at, name, setting) in &part.settings {
        let at = *at;
        match (name.as_str(), setting) {
            ("amount", _) => e.amount = one(at, name, setting, "amount 30")?.clamp(0.0, 100_000.0),
            ("life", _) => {
                e.life = range(at, name, setting, "life 0.5, or: life 0.4 to 0.8")?;
                if e.life.iter().any(|l| !(0.01..=600.0).contains(l)) {
                    return fail(at, "The life is in seconds, from 0.01 to 600");
                }
            }
            ("speed", _) => e.speed = range(at, name, setting, "speed 200, or: speed 100 to 300")?,
            ("size", _) => e.size = range(at, name, setting, "size 10, or from first to last: size 10 to 0")?,
            ("direction", _) => e.direction = one(at, name, setting, "direction 90")?,
            ("spread", _) => e.spread = one(at, name, setting, "spread 45")?,
            ("gravity", _) => e.gravity = one(at, name, setting, "gravity 0.5")?,
            ("slow", _) => e.slow = one(at, name, setting, "slow 2")?.clamp(0.0, 100.0),
            ("spin", _) => e.spin = one(at, name, setting, "spin 180")?,
            ("layer", _) => e.layer = one(at, name, setting, "layer 2")?,
            ("color", Setting::Range(a, b)) => {
                // The end is see-through if nothing else is said.
                let last = crate::check::color(at, name, &Setting::Numbers(b.clone()))?;
                let first = crate::check::color(at, name, &Setting::Numbers(a.clone()))?;
                e.color = [first, if b.len() == 4 { last } else { [last[0], last[1], last[2], 0] }];
            }
            ("color", _) => {
                let c = crate::check::color(at, name, setting)?;
                e.color = [c, [c[0], c[1], c[2], 0]];
            }
            ("glow", Setting::Words(w)) if w.is_empty() => e.glow = true,
            ("fixed", Setting::Words(w)) if w.is_empty() => e.fixed = true,
            ("picture", Setting::Text(file)) => e.picture = Some(picture_file(all, at, file)),
            ("picture", Setting::Words(w)) if matches!(w[..], [ref w] if ["ball", "square", "soft"].contains(&w.as_str())) => {
                e.picture = match w[0].as_str() {
                    "ball" => Some(Picture::Ball),
                    "square" => Some(Picture::Square),
                    _ => None,
                };
            }
            ("picture", _) => return fail(at, "Write picture like this: picture \"star.png\", picture soft, picture ball or picture square"),
            ("glow" | "fixed", _) => return fail(at, format!("Write only: {name}")),
            _ => {
                let known = [
                    "amount", "life", "speed", "size", "direction", "spread", "gravity", "slow", "spin", "layer", "color", "glow",
                    "picture", "fixed",
                ];
                let hint = crate::check::guess(name, known.into_iter());
                return fail(at, format!("An effect has no setting \"{name}\"{hint}. It has: {}", known.join(", ")));
            }
        }
    }
    all.effects.push(e);
    Ok(())
}

/// One word of a screen effect in the `game` part. False if it is another setting.
pub(crate) fn check_screen(all: &mut Checked, at: At, name: &str, setting: &Setting) -> Result<bool> {
    let mut give = |c: &Control, value: f32| {
        let place = crate::check::hidden(all, format!("effect {}", c.name), value);
        all.shared[place].1 = value;
    };
    if name == "tint" && !matches!(setting, Setting::Numbers(n) if n.len() == 1) {
        all.game.tint = crate::check::color(at, name, setting)?;
        return Ok(true);
    }
    if let Some(owner) = name.strip_suffix(".color") {
        let Some(red) = screen_word(&format!("{owner}.red")) else { return Ok(false) };
        let color = crate::check::color(at, name, setting)?;
        let place = SCREEN.iter().position(|s| s.name == red.name).unwrap();
        for (c, value) in SCREEN[place..].iter().zip(&color[..3]) {
            give(c, *value as f32);
        }
        return Ok(true);
    }
    let Some(c) = screen_word(name) else { return Ok(false) };
    let plain = matches!(setting, Setting::Words(w) if w.is_empty());
    let value = if plain { c.usual } else { one(at, name, setting, &format!("{name}, or with a number: {name} {}", c.usual))? };
    let [low, high] = c.range;
    if !(low..=high).contains(&value) {
        return fail(at, format!("The number for {name} goes from {low} to {high}"));
    }
    give(c, value);
    Ok(true)
}

/// A colour for the shadows without a strength is meant to be seen.
pub(crate) fn finish_screen(all: &mut Checked) {
    for part in ["shadows", "midtones", "highlights"] {
        let there = |all: &Checked, word: &str| all.shared.iter().any(|s| s.0 == format!("effect {part}.{word}"));
        if there(all, "red") && !there(all, "strength") {
            let usual = screen_word(&format!("{part}.strength")).unwrap().usual;
            crate::check::hidden(all, format!("effect {part}.strength"), usual);
        }
    }
}

fn shader_file(all: &mut Checked, at: At, file: &str) -> usize {
    all.shaders.iter().position(|s| s.1 == file).unwrap_or_else(|| {
        all.shaders.push((at, file.into()));
        all.shaders.len() - 1
    })
}

/// `shader "wave.wgsl"`, and the names of own values behind it. `find` gives the place of a value.
pub(crate) fn check_shader(all: &mut Checked, at: At, setting: &Setting, find: impl Fn(&Checked, &str) -> Option<usize>) -> Result<Shading> {
    let (file, names) = match setting {
        Setting::Text(file) => (file, &[][..]),
        Setting::File(file, names) => (file, &names[..]),
        _ => return fail(at, "Write the file of the shader like this: shader \"wave.wgsl\". With own values: shader \"wave.wgsl\" speed power"),
    };
    if names.len() > 4 {
        return fail(at, "A shader can get at most 4 values");
    }
    let mut own = Vec::new();
    for name in names {
        match find(all, name) {
            Some(place) => own.push(place),
            None => return fail(at, format!("There is no value \"{name}\" here. Add it, like: {name} = 1")),
        }
    }
    Ok(Shading { file: shader_file(all, at, file), own })
}

/// The values of water, and what they are if nothing is said.
pub(crate) const WATER: [(&str, f32); 3] = [("waves", 5.0), ("reflect", 0.5), ("flow", 15.0)];
/// Blue, and half see-through.
pub(crate) const WATER_COLOR: [u8; 4] = [40, 120, 190, 130];

/// What does not go together in one berry. `given` are the names of its settings.
pub(crate) fn fits(kind: &KindInfo, given: &[&str], at: At) -> Result<()> {
    let has = |name: &str| given.contains(&name);
    let picture = kind.text.is_none() && matches!(kind.picture, Picture::Ball | Picture::Square | Picture::File(_));
    if kind.relief.is_some() && !picture {
        return fail(at, "\"relief\" is only for a berry with a picture");
    }
    if kind.shadow && kind.text.is_some() && !kind.reach_given && !kind.box_given {
        return fail(at, "A text needs a box to have a shadow, like: box 100 30");
    }
    if (kind.shadow || kind.relief.is_some()) && (kind.fixed || kind.clear) {
        return fail(at, "Lamps do not shine on something with \"fixed\" or \"clear\", so it can not have a shadow or a relief");
    }
    if (kind.shadow || kind.trail.is_some()) && (kind.parallax != [1.0; 2] || kind.endless != [0.0; 2]) {
        return fail(at, "A layer with \"parallax\" or \"endless\" can not have a shadow or a trail");
    }
    if kind.water.is_some() {
        if ["picture", "text", "bones", "video", "frames", "corners", "shader", "relief", "stands", "fixed", "clear", "parallax", "endless"].iter().any(|n| has(n)) {
            return fail(at, "Water is a box of its own. It does not go together with a picture, text, bones, video, corners, shader, relief, stands, fixed, clear, parallax or endless");
        }
    } else if let Some(name) = WATER.iter().find(|w| has(w.0)) {
        return fail(at, format!("\"{}\" needs one more line: water", name.0));
    }
    if has("aim") && !kind.cone {
        return fail(at, "\"aim\" needs one more line: cone 60");
    }
    if kind.trail.is_none() && has("thick") {
        return fail(at, "\"thick\" needs one more line: trail 0.4");
    }
    Ok(())
}

/// Settings of a berry that belong to the eye. False if it is another setting.
///
/// `first` collects the values that such a berry has, and what they are at first.
pub(crate) fn check_berry(kind: &mut KindInfo, first: &mut Vec<(&'static str, f32)>, at: At, name: &str, setting: &Setting) -> Result<bool> {
    let mut give = |name: &'static str, value: f32| {
        first.retain(|f| f.0 != name);
        first.push((name, value));
    };
    match (name, setting) {
        ("light", Setting::Numbers(n)) if n.len() == 1 || n.len() == 4 => {
            let color = if n.len() == 4 { &n[1..] } else { &[255.0, 240.0, 210.0] };
            let [r, g, b, _] = crate::check::color(at, name, &Setting::Numbers(color.into()))?;
            kind.light = Some([r, g, b]);
            give("light", n[0].max(0.0));
        }
        ("light", _) => return fail(at, "Write how far it shines: light 200. With a colour: light 200 255 180 80"),
        ("bright", _) => {
            give("bright", one(at, name, setting, "bright 1.5")?);
        }
        ("cone", _) => {
            kind.cone = true;
            give("cone", one(at, name, setting, "cone 60. That is how many degrees wide its light is")?.clamp(0.0, 360.0));
        }
        ("aim", _) => give("aim", one(at, name, setting, "aim 90. 0 is to the right, 90 is up")?),
        ("shadow", Setting::Words(w)) if w.is_empty() => {
            kind.shadow = true;
            give("shadow", 1.0);
        }
        ("shadow", _) => {
            kind.shadow = true;
            give("shadow", one(at, name, setting, "shadow. Or how dark it is, from 0 to 1: shadow 0.5")?.clamp(0.0, 1.0));
        }
        // A file of its own is looked up later, when the frames are known.
        ("relief", Setting::Words(w)) if w.is_empty() => kind.relief = Some(Relief { file: None, strong: 1.0 }),
        ("relief", Setting::Text(_)) => kind.relief = Some(Relief { file: None, strong: 1.0 }),
        ("relief", _) => {
            let strong = one(at, name, setting, "relief. Or how strong it is: relief 0.5. With your own normal map: relief \"wall-normal.png\"")?;
            kind.relief = Some(Relief { file: None, strong: strong.clamp(-10.0, 10.0) });
        }
        ("water", Setting::Words(w)) if w.is_empty() || matches!(&w[..], [a, b] if a == "from" && b == "above") => kind.water = Some(!w.is_empty()),
        ("water", _) => return fail(at, "Write only: water. Or for a lake that is seen from above: water from above"),
        ("waves" | "reflect" | "flow", _) => {
            let known = ["waves", "reflect", "flow"].into_iter().find(|n| *n == name).unwrap();
            give(known, one(at, name, setting, &format!("{name} {}", WATER.iter().find(|w| w.0 == known).unwrap().1))?);
        }
        ("trail", Setting::Numbers(n)) if n.len() == 1 || n.len() == 4 || n.len() == 5 => {
            let color = (n.len() > 1).then(|| crate::check::color(at, name, &Setting::Numbers(n[1..].into()))).transpose()?;
            kind.trail = Some(color);
            give("trail", n[0].max(0.0));
        }
        ("trail", _) => return fail(at, "Write how many seconds it lasts: trail 0.4. With a colour: trail 0.4 255 180 80"),
        ("thick", _) => give("thick", one(at, name, setting, "thick 12")?.max(0.0)),
        // The names are looked up later, when all effects are known.
        ("stream", Setting::Words(w)) if w.len() == 1 => give("stream", 1.0),
        ("stream", _) => return fail(at, "Write which effect it leaves behind, like: stream smoke"),
        ("shader", _) => {}
        _ => return Ok(false),
    }
    Ok(true)
}

/// Looks up what berries and the screen need, once all parts are read.
pub(crate) fn connect(all: &mut Checked, parts: &[Part]) -> Result<()> {
    for part in parts.iter().filter(|p| !p.level && !p.effect) {
        let kind = part.name.as_ref().and_then(|n| all.kinds.iter().position(|k| k.name == *n));
        for (at, name, setting) in &part.settings {
            match (name.as_str(), setting, kind) {
                ("stream", Setting::Words(w), Some(kind)) => all.kinds[kind].stream = Some(effect_named(all, *at, &w[0])?),
                ("shader", _, Some(kind)) => {
                    let shading = check_shader(all, *at, setting, |all, n| all.kinds[kind].columns.iter().position(|c| c.0 == n))?;
                    all.kinds[kind].shader = Some(shading);
                }
                ("shader", _, None) => {
                    let shading = check_shader(all, *at, setting, |all, n| all.shared.iter().position(|c| c.0 == n))?;
                    all.game.shader = Some(shading);
                }
                ("bright", _, Some(kind)) if all.kinds[kind].light.is_none() => {
                    return fail(*at, "\"bright\" needs one more line: light 200");
                }
                ("cone", _, Some(kind)) if all.kinds[kind].light.is_none() => {
                    return fail(*at, "\"cone\" needs one more line: light 200");
                }
                _ => {}
            }
        }
    }
    Ok(())
}
