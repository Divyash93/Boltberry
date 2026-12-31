//! Turns checked scripts into programs that run, and has what they can ask for.
//!
//! On a computer the code is made in `native.rs`, and in a browser in `web.rs`. Both do the same.
//!
//! Every block becomes one function that walks over the rows of a table itself. When the
//! checker says berries only look after themselves, the function is made twice: once for 4
//! berries at a time and once for the last few. In the first one an `if` can not jump, since
//! the 4 berries may disagree, so both sides are worked out and each berry keeps its own.

use crate::effects::{Asked, EffectInfo};
use crate::check::{Checked, Code, Do, Find, Num, Yes, check};
use crate::lists::{ListInfo, Seen};
use crate::words::{number_of, words_of};
use crate::read::{Piece, Sound, read};
use crate::outside::Outside;
use crate::tiles::Map;
use crate::code::{Machine, compile};
use crate::crowd::Crowd;
use crate::{Action, Animation, PictureFile, At, Block, Error, GameInfo, KEYS, KindInfo, Tie, Words};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::fmt::Write;
use std::ops::Range;
use std::sync::Arc;

/// The most berries one block may make, so a mistake does not eat all memory.
const MOST_MADE: usize = 2_000_000;

/// What compiled scripts read. They get a pointer to this.
#[derive(Clone)]
#[repr(C)]
pub struct Ctx {
    pub(crate) shared: *mut f32,
    pub(crate) peeks: *const f32,
    pub(crate) counts: *const f32,
    pub(crate) keys: *const u8,
    pub(crate) lists: *const Seen,
    pub(crate) crowds: *const Crowd,
    /// What is written to a place that a list does not have ends here.
    pub(crate) nowhere: f32,
    pub dt: f32,
    pub time: f32,
    pub host: Host,
}

/// What a script asked for. The one who runs it carries this out afterwards.
#[derive(Clone)]
pub struct Host {
    /// Values from the `game` part.
    pub shared: Vec<f32>,
    /// Everything in the lists of the game.
    pub lists: Vec<Vec<f32>>,
    /// Where the machine code finds them.
    pub(crate) seen: Vec<Seen>,
    /// First berry's value for every entry of [`Program::peeks`].
    pub peeks: Vec<f32>,
    /// How many berries of each kind there are.
    pub counts: Vec<f32>,
    /// First all keys that are down, then all that were pressed just now.
    pub keys: [u8; KEYS.len() * 2],
    /// Rows to remove, with true for a row of the other kind.
    pub removed: Vec<(bool, u32)>,
    /// Kinds that must be emptied.
    pub emptied: Vec<usize>,
    pub made: Vec<Made>,
    /// The columns of all made berries behind each other.
    pub made_values: Vec<f32>,
    /// Maps to put into the world: place in [`Program::maps`], and the top left corner.
    pub maps: Vec<(usize, f32, f32)>,
    /// What should be tied together.
    pub ties: Vec<Wish>,
    /// Answers `ray( )`. The one who runs the script sets this before.
    pub ray: Option<Ray>,
    pub too_many: bool,
    pub shown: Option<String>,
    /// Row and words of every text berry, after a [`Happens::Text`] block.
    pub written: Vec<(u32, Range<usize>)>,
    /// All words that `written` points into.
    pub words: String,
    /// Place in [`Program::sounds`], volume and pitch.
    /// Sound, volume, pitch, and the place, or not a number.
    pub played: Vec<(u32, f32, f32, [f32; 2])>,
    /// The last thing said about music: place in [`Program::songs`] and volume, or stop.
    pub music: Option<Option<(u32, f32)>>,
    /// The last thing said about levels.
    pub go: Option<Go>,
    /// Particles, shake, flash and fade, in the order they were asked for.
    pub asked: Vec<Asked>,
    pub random: u32,
    pub(crate) values: Vec<f32>,
    first_values: Vec<Vec<f32>>,
    texts: Vec<Vec<Words>>,
    /// How the key for each of [`Program::actions`] is called, for texts.
    pub key_names: Vec<String>,
    /// The shared value with the language.
    language: Option<usize>,
    /// For each language: what words of the script are called there.
    translated: Arc<Vec<HashMap<u32, String>>>,
    /// Slower machine code runs, which says in which line it is and what it changes. The values
    /// become exactly the same.
    pub tells: bool,
    /// The line that runs now, if it tells.
    pub line: At,
    /// Where every entry of `removed` and then of `emptied` was written, if it tells.
    pub removed_by: Vec<At>,
    pub emptied_by: Vec<At>,
    /// Which rows are asked about: of this berry's kind, and of the one it touches.
    pub asks: [Option<usize>; 2],
    /// Every change of those rows.
    pub told: Vec<Told>,
}

/// A line of a script changed a value of a berry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Told {
    pub at: At,
    /// Of the berry that is touched.
    pub other: bool,
    pub column: usize,
    pub old: f32,
    pub new: f32,
}

impl Host {
    /// The words behind this number in the language that is chosen now.
    pub fn words(&self, number: f32) -> Arc<str> {
        let language = self.language.map_or(0, |i| self.shared[i].max(0.0) as usize);
        let new = language.checked_sub(1).and_then(|l| self.translated.get(l)?.get(&(number as u32)));
        new.map_or_else(|| words_of(number), |new| new.as_str().into())
    }

    /// The words of a text, with the waiting values in it.
    fn put_together(&mut self, line: &mut String, text: u32) {
        let mut values = std::mem::take(&mut self.values);
        let words = &self.texts[text as usize][self.text(text)];
        for (i, part) in words.parts.iter().enumerate() {
            line.push_str(part);
            if let Some(place) = words.values.get(i) {
                let value = values[*place];
                if words.names.contains(place) {
                    line.push_str(self.key_names.get(value as usize).map_or("", |k| k));
                } else if words.texts.contains(place) {
                    line.push_str(&self.words(value));
                } else {
                    // At most 2 digits after the point, and never "-0".
                    let tidy = (value as f64 * 100.0).round() / 100.0 + 0.0;
                    let _ = write!(line, "{tidy}");
                }
            }
        }
        values.clear();
        self.values = values;
    }

    /// The words of this text in the language that is chosen now.
    fn text(&self, text: u32) -> usize {
        let language = self.language.map_or(0, |i| self.shared[i].max(0.0) as usize);
        if language < self.texts[text as usize].len() { language } else { 0 }
    }
}

/// Where a script wants to go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    Level(usize),
    Next,
    /// The same level from its beginning.
    Again,
    /// The whole game from its beginning.
    Game,
}

/// Something to tie, or to cut.
#[derive(Clone, Copy, Debug)]
pub struct Wish {
    /// Place in [`Program::ties`].
    pub tie: usize,
    pub row: usize,
    pub other_row: usize,
    /// How many berries are in [`Host::made`] so far.
    pub made: usize,
    /// Length or for a slide its direction, strength, x and y, when it breaks, how thick it is, its colour, and from
    /// where to where it can turn or slide. NaN if the script does not say it.
    pub numbers: [f32; TIE_NUMBERS],
}

/// So many numbers belong to every `tie`.
pub(crate) const TIE_NUMBERS: usize = 11;

/// A function that finds out how far a line goes: it gets `world`, the place in [`Program::rays`],
/// the row of this berry, and both ends.
#[derive(Clone, Copy)]
pub struct Ray {
    pub ask: unsafe fn(*const (), usize, usize, [f32; 4]) -> f32,
    pub world: *const (),
}

/// A berry that a script made. Its columns start at `at` in [`Host::made_values`].
#[derive(Clone, Copy, Debug)]
pub struct Made {
    pub kind: usize,
    pub at: usize,
    /// The line that made it, if the code tells.
    pub by: At,
}

impl Host {
    fn empty() -> Self {
        Self {
            shared: Vec::new(),
            lists: Vec::new(),
            seen: Vec::new(),
            peeks: Vec::new(),
            counts: Vec::new(),
            keys: [0; KEYS.len() * 2],
            removed: Vec::new(),
            emptied: Vec::new(),
            made: Vec::new(),
            made_values: Vec::new(),
            maps: Vec::new(),
            ties: Vec::new(),
            ray: None,
            too_many: false,
            shown: None,
            written: Vec::new(),
            words: String::new(),
            played: Vec::new(),
            music: None,
            go: None,
            asked: Vec::new(),
            random: 1,
            values: Vec::new(),
            first_values: Vec::new(),
            texts: Vec::new(),
            key_names: Vec::new(),
            language: None,
            translated: Default::default(),
            tells: false,
            line: At::default(),
            removed_by: Vec::new(),
            emptied_by: Vec::new(),
            asks: [None; 2],
            told: Vec::new(),
        }
    }
}

impl Ctx {
    pub fn new(program: &Program, random: u32) -> Box<Self> {
        let host = Host {
            shared: program.shared.iter().map(|(_, v)| *v).collect(),
            lists: program.lists.iter().map(|l| l.first.clone()).collect(),
            peeks: vec![0.0; program.peeks.len()],
            counts: vec![0.0; program.kinds.len()],
            random: random | 1,
            first_values: program.kinds.iter().map(|k| k.columns.iter().map(|c| c.1).collect()).collect(),
            texts: program.texts.clone(),
            language: program.find("language now"),
            translated: program.translated.clone(),
            ..Host::empty()
        };
        let none = std::ptr::null_mut();
        Box::new(Self { shared: none, peeks: none, counts: none, keys: none as _, lists: std::ptr::null(), crowds: std::ptr::null(), nowhere: 0.0, dt: 0.0, time: 0.0, host })
    }
}

impl Ctx {
    /// Tells the machine code where the lists are now.
    fn find_lists(&mut self) {
        let host = &mut self.host;
        host.seen.clear();
        host.seen.extend(host.lists.iter_mut().map(Seen::of));
        self.lists = host.seen.as_ptr();
    }
}

pub(crate) unsafe extern "C" fn host_remove(ctx: *mut Ctx, other: u32, row: u64) {
    let host = unsafe { &mut (*ctx).host };
    host.removed.push((other != 0, row as u32));
    if host.tells {
        host.removed_by.push(host.line);
    }
}

pub(crate) unsafe extern "C" fn host_here(ctx: *mut Ctx, file: u32, line: u32) {
    unsafe { (*ctx).host.line = At { file: file as usize, line: line as usize } }
}

pub(crate) unsafe extern "C" fn host_told(ctx: *mut Ctx, other: u32, column: u32, row: u64, old: f32, new: f32) {
    let host = unsafe { &mut (*ctx).host };
    if host.asks[other as usize] == Some(row as usize) && old.to_bits() != new.to_bits() {
        host.told.push(Told { at: host.line, other: other != 0, column: column as usize, old, new });
    }
}

/// Removes some of 4 rows: bit 0 stands for `row`, bit 1 for the next one.
pub(crate) unsafe extern "C" fn host_remove_four(ctx: *mut Ctx, row: u64, bits: u32) {
    let removed = unsafe { &mut (*ctx).host.removed };
    removed.extend((0..4).filter(|i| bits >> i & 1 != 0).map(|i| (false, row as u32 + i)));
}

pub(crate) unsafe extern "C" fn host_remove_all(ctx: *mut Ctx, kind: u32) {
    let host = unsafe { &mut (*ctx).host };
    host.emptied.push(kind as usize);
    if host.tells {
        host.emptied_by.push(host.line);
    }
}

/// Gives back a place where the script can write the new berry's values.
pub(crate) unsafe extern "C" fn host_make(ctx: *mut Ctx, kind: u32) -> *mut f32 {
    let host = unsafe { &mut (*ctx).host };
    if host.made.len() >= MOST_MADE {
        // Forget the last one, so there is still a place to write to.
        host.too_many = true;
        let last = host.made.pop().unwrap();
        host.made_values.truncate(last.at);
    }
    let at = host.made_values.len();
    host.made.push(Made { kind: kind as usize, at, by: host.line });
    host.made_values.extend_from_slice(&host.first_values[kind as usize]);
    unsafe { host.made_values.as_mut_ptr().add(at) }
}

pub(crate) unsafe extern "C" fn host_map(ctx: *mut Ctx, map: u32, x: f32, y: f32) {
    let maps = unsafe { &mut (*ctx).host.maps };
    if maps.len() < MOST_MADE {
        maps.push((map as usize, x, y));
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) unsafe extern "C" fn host_tie(
    ctx: *mut Ctx, tie: u32, row: u64, other: u64, long: f32, strength: f32, x: f32, y: f32, breaks: f32, thick: f32, r: f32, g: f32, b: f32, from: f32, to: f32,
) {
    let host = unsafe { &mut (*ctx).host };
    if host.ties.len() < MOST_MADE {
        let (row, other_row, made) = (row as usize, other as usize, host.made.len());
        host.ties.push(Wish { tie: tie as usize, row, other_row, made, numbers: [long, strength, x, y, breaks, thick, r, g, b, from, to] });
    }
}

pub(crate) unsafe extern "C" fn host_ray(ctx: *mut Ctx, ray: u32, row: u64, x: f32, y: f32, x2: f32, y2: f32) -> f32 {
    match unsafe { (*ctx).host.ray } {
        Some(r) => unsafe { (r.ask)(r.world, ray as usize, row as usize, [x, y, x2, y2]) },
        None => ((x2 - x) * (x2 - x) + (y2 - y) * (y2 - y)).sqrt(),
    }
}

pub(crate) unsafe extern "C" fn host_value(ctx: *mut Ctx, value: f32) {
    unsafe { (*ctx).host.values.push(value) }
}

pub(crate) unsafe extern "C" fn host_show(ctx: *mut Ctx, text: u32) {
    let host = unsafe { &mut (*ctx).host };
    let mut line = host.shown.take().unwrap_or_default();
    line.clear();
    host.put_together(&mut line, text);
    host.shown = Some(line);
}

pub(crate) unsafe extern "C" fn host_write(ctx: *mut Ctx, text: u32, row: u64) {
    let host = unsafe { &mut (*ctx).host };
    let start = host.words.len();
    let mut words = std::mem::take(&mut host.words);
    host.put_together(&mut words, text);
    host.words = words;
    host.written.push((row as u32, start..host.words.len()));
}

pub(crate) unsafe extern "C" fn host_say(ctx: *mut Ctx, text: u32) -> f32 {
    let mut line = String::new();
    unsafe { (*ctx).host.put_together(&mut line, text) };
    number_of(&line)
}

pub(crate) unsafe extern "C" fn host_find(ctx: *mut Ctx, what: u32) -> f32 {
    if what != LENGTH && what != TOWARD {
        return unsafe { crate::lists::find(ctx, what) };
    }
    let host = unsafe { &mut (*ctx).host };
    let found = match what {
        TOWARD => {
            let [x, y, x2, y2] = std::array::from_fn(|i| host.values.get(i).copied().unwrap_or(0.0));
            (y2 - y).atan2(x2 - x).to_degrees()
        }
        LENGTH => words_of(host.values[0]).chars().count() as f32,
        _ => 0.0,
    };
    host.values.clear();
    found
}

const LENGTH: u32 = Find::Length as u32;
const TOWARD: u32 = Find::Toward as u32;

pub(crate) unsafe extern "C" fn host_play(ctx: *mut Ctx, sound: u32, volume: f32, pitch: f32, x: f32, y: f32) {
    unsafe { (*ctx).host.played.push((sound, volume, pitch, [x, y])) }
}

pub(crate) unsafe extern "C" fn host_music(ctx: *mut Ctx, song: u32, volume: f32) {
    unsafe { (*ctx).host.music = Some((song != NO_SONG).then_some((song, volume))) }
}

pub(crate) const NO_SONG: u32 = u32::MAX;

pub(crate) unsafe extern "C" fn host_go(ctx: *mut Ctx, to: i32) {
    let go = match to {
        -1 => Go::Next,
        -2 => Go::Again,
        -3 => Go::Game,
        level => Go::Level(level as usize),
    };
    unsafe { (*ctx).host.go = Some(go) }
}

pub(crate) unsafe extern "C" fn host_ask(ctx: *mut Ctx, what: u32) {
    let host = unsafe { &mut (*ctx).host };
    host.asked.push(Asked::new(what, &host.values));
    host.values.clear();
}

/// A new random number from 0 up to, but not including, 1.
pub(crate) unsafe extern "C" fn host_random(ctx: *mut Ctx) -> f32 {
    next_random(unsafe { &mut (*ctx).host.random })
}

pub(crate) fn next_random(r: &mut u32) -> f32 {
    *r ^= *r << 13;
    *r ^= *r >> 17;
    *r ^= *r << 5;
    (*r >> 8) as f32 / (1u32 << 24) as f32
}

pub(crate) type Compiled = unsafe extern "C" fn(*mut Ctx, *const *mut f32, *const *mut f32, u64, u64);

/// Some of the rows of a wide block, for one core of the computer.
pub struct Part {
    code: Compiled,
    ctx: Ctx,
    me: *const *mut f32,
    rows: Range<usize>,
}

// Safe: every part has its own `ctx`, and what its pointers lead to is only read, or belongs to its rows.
unsafe impl Send for Part {}

/// A block that is cut into parts. What it needs is kept for the next one.
#[derive(Default)]
pub struct Parts(Vec<Part>);

impl Clone for Parts {
    /// There is nothing in it that matters later.
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl Parts {
    /// Puts together what the parts asked for, in the order of the rows.
    pub fn finish(&mut self, ctx: &mut Ctx) {
        self.0.iter_mut().for_each(|p| ctx.host.removed.append(&mut p.ctx.host.removed));
    }
}

impl Part {
    /// # Safety
    /// Like [`Program::run`], and everything given to [`Program::cut`] is still as it was.
    pub unsafe fn run(&mut self) {
        unsafe { (self.code)(&mut self.ctx, self.me, std::ptr::null(), self.rows.start as u64, self.rows.end as u64) };
    }
}

/// A compiled game.
pub struct Program {
    pub game: GameInfo,
    pub shared: Vec<(String, f32)>,
    pub lists: Vec<ListInfo>,
    /// Lists that are kept when the game is closed.
    pub saved_lists: Vec<usize>,
    pub kinds: Vec<KindInfo>,
    pub blocks: Vec<Block>,
    /// Kind and column of every value that is read from the first berry of a kind.
    pub peeks: Vec<(usize, usize)>,
    /// Every sound the game plays, and where the script says so.
    pub sounds: Vec<(At, Sound)>,
    /// Every song the game plays, and where the script says so.
    pub songs: Vec<(At, String)>,
    /// Every picture file a berry uses.
    pub pictures: Vec<PictureFile>,
    /// Every character with bones, and every video.
    pub bones: Vec<PictureFile>,
    pub videos: Vec<PictureFile>,
    /// The animations that `bones loop` and `bones once` count.
    pub animations: Vec<Animation>,
    /// How the particles look, for every effect the game uses.
    pub effects: Vec<EffectInfo>,
    /// Every shader file, and where the script says so.
    pub shaders: Vec<(At, String)>,
    /// Every font file, and where it is used first.
    pub fonts: Vec<(At, String)>,
    pub actions: Vec<Action>,
    /// The names of all dialogs.
    pub dialogs: Vec<String>,
    /// How the game's `start` is written. When this changes, the game must start again.
    pub start: String,
    pub levels: Vec<String>,
    /// Shared values that are kept when the game is closed.
    pub saved: Vec<usize>,
    /// Every map that is drawn with letters.
    pub maps: Vec<Map>,
    /// Every `tie` and `untie`.
    pub ties: Vec<Tie>,
    /// The kinds that each `ray( )` looks for.
    pub rays: Vec<Vec<usize>>,
    texts: Vec<Vec<Words>>,
    /// Shared values that are words, see [`crate::words_of`].
    pub shared_texts: Vec<usize>,
    translated: Arc<Vec<HashMap<u32, String>>>,
    functions: Machine,
    pub(crate) crowds: Vec<Crowd>,
    /// The same, but it says what it does. Only made when somebody asks.
    telling: OnceCell<Option<Machine>>,
    /// What all of this was made of.
    files: Vec<String>,
    outside: Arc<Outside>,
    /// The maps from other programs, for the editor.
    pub shown: Vec<crate::Shown>,
}

impl Program {
    /// Compiles all files of a game together.
    pub fn new(files: &[impl AsRef<str>]) -> Result<Self, Error> {
        Self::with(files, Arc::default())
    }

    /// The same, with what is in the drawings and maps that [`crate::asks`] wants to know about.
    pub fn with(files: &[impl AsRef<str>], outside: Arc<Outside>) -> Result<Self, Error> {
        let mut checked = check_all(files, &outside)?;
        let crowds = crate::crowd::gather(&mut checked.code);
        let functions = compile(&checked, false)
            .map_err(|message| Error { at: At::default(), message: format!("Compiler problem: {message}") })?;
        let files = files.iter().map(|f| f.as_ref().to_string()).collect();
        let whole = |(_, from, to): &(At, Vec<Piece>, String)| match &from[..] {
            [Piece::Text(from)] => Some((number_of(from) as u32, to.clone())),
            _ => None,
        };
        let translated = Arc::new(checked.languages.iter().map(|l| l.1.iter().filter_map(whole).collect()).collect());
        let Checked { game, lists, saved_lists, shared, shared_texts, kinds, peeks, texts, blocks, sounds, songs, pictures, bones, videos, animations, effects, shaders, fonts, actions, dialogs, start, levels, saved, maps, shown, ties, rays, .. } = checked;
        Ok(Self { game, lists, saved_lists, shared, kinds, blocks, peeks, sounds, songs, pictures, bones, videos, animations, effects, shaders, fonts, actions, dialogs, start, levels, saved, maps, ties, rays, texts, shared_texts, translated, functions, crowds, telling: OnceCell::new(), files, outside, shown })
    }

    /// Makes the code for [`Host::tells`] ready. False if that is not possible.
    pub fn can_tell(&self) -> bool {
        let make = || compile(&check_all(&self.files, &self.outside).ok()?, true).ok();
        self.telling.get_or_init(make).is_some()
    }

    /// The words of a line, without the space around them.
    pub fn line(&self, at: At) -> &str {
        self.files.get(at.file).and_then(|f| f.lines().nth(at.line.checked_sub(1)?)).unwrap_or("").trim()
    }

    /// The place of a shared value, if the game uses it.
    pub fn find(&self, name: &str) -> Option<usize> {
        self.shared.iter().position(|s| s.0 == name)
    }

    /// Runs a block for all rows from `start` up to `end`. For a touch block, `start` is
    /// the row of this berry and `end` the row of the other one.
    ///
    /// # Safety
    /// `me` and `other` must point to the columns of the right kinds, all long enough for the
    /// rows, and nothing else may use those columns meanwhile. `ctx` must be from this program.
    pub unsafe fn run(
        &self,
        block: usize,
        ctx: &mut Ctx,
        me: &[*mut f32],
        other: &[*mut f32],
        start: usize,
        end: usize,
    ) {
        ctx.shared = ctx.host.shared.as_mut_ptr();
        ctx.peeks = ctx.host.peeks.as_ptr();
        ctx.counts = ctx.host.counts.as_ptr();
        ctx.keys = ctx.host.keys.as_ptr();
        ctx.find_lists();
        ctx.crowds = self.crowds.as_ptr();
        let telling = self.telling.get().and_then(Option::as_ref).filter(|_| ctx.host.tells);
        unsafe {
            telling.unwrap_or(&self.functions).functions[block](ctx, me.as_ptr(), other.as_ptr(), start as u64, end as u64);
        }
    }

    /// Cuts the rows of a wide block into parts of `size`, that can all run at the same time. What
    /// comes out is the same as from [`Program::run`].
    pub fn cut<'a>(&self, block: usize, ctx: &mut Ctx, me: &[*mut f32], rows: Range<usize>, size: usize, parts: &'a mut Parts) -> &'a mut [Part] {
        assert!(self.blocks[block].wide && !ctx.host.tells);
        ctx.find_lists();
        // Always 4 berries together, so the same ones are together as without parts.
        let size = size.next_multiple_of(4);
        let count = rows.len().div_ceil(size);
        parts.0.truncate(count);
        for i in 0..count {
            let start = rows.start + i * size;
            if parts.0.len() == i {
                let none = std::ptr::null_mut();
                let own = Ctx { shared: none, peeks: none, counts: none, keys: none as _, lists: std::ptr::null(), crowds: std::ptr::null(), nowhere: 0.0, dt: 0.0, time: 0.0, host: Host::empty() };
                parts.0.push(Part { code: self.functions.functions[block], ctx: own, me: me.as_ptr(), rows: 0..0 });
            }
            let part = &mut parts.0[i];
            (part.code, part.me, part.rows) = (self.functions.functions[block], me.as_ptr(), start..rows.end.min(start + size));
            part.ctx.shared = ctx.host.shared.as_mut_ptr();
            part.ctx.peeks = ctx.host.peeks.as_ptr();
            part.ctx.counts = ctx.host.counts.as_ptr();
            part.ctx.keys = ctx.host.keys.as_ptr();
            part.ctx.lists = ctx.lists;
            (part.ctx.dt, part.ctx.time) = (ctx.dt, ctx.time);
        }
        &mut parts.0
    }
}

fn check_all(files: &[impl AsRef<str>], outside: &Outside) -> Result<Checked, Error> {
    let mut parts = Vec::new();
    for (i, text) in files.iter().enumerate() {
        parts.extend(read(i, text.as_ref())?);
    }
    crate::outside::expand(&mut parts, outside)?;
    check(&parts)
}

/// Goes through every number that the lines use.
pub(crate) fn each_num(lines: &[Do], visit: &mut impl FnMut(&Num), keys: &mut impl FnMut(usize)) {
    fn num(n: &Num, visit: &mut impl FnMut(&Num), keys: &mut impl FnMut(usize)) {
        visit(n);
        match n {
            Num::Random(a, b) | Num::Op(_, a, b) | Num::Min(a, b) | Num::Max(a, b) => {
                num(a, visit, keys);
                num(b, visit, keys);
            }
            Num::One(_, a) | Num::Item(_, a) => num(a, visit, keys),
            Num::Ray(_, ends) => ends.iter().for_each(|n| num(n, visit, keys)),
            Num::Say(_, values) | Num::Host(_, values) => values.iter().for_each(|n| num(n, visit, keys)),
            Num::Flag(y) => yes(y, visit, keys),
            _ => {}
        }
    }
    fn yes(y: &Yes, visit: &mut impl FnMut(&Num), keys: &mut impl FnMut(usize)) {
        match y {
            Yes::Compare(_, a, b) => {
                num(a, visit, keys);
                num(b, visit, keys);
            }
            Yes::And(a, b) | Yes::Or(a, b) => {
                yes(a, visit, keys);
                yes(b, visit, keys);
            }
            Yes::Not(a) => yes(a, visit, keys),
            Yes::Key(k) => keys(*k),
        }
    }
    for line in lines {
        match line {
            Do::Local(_, n) | Do::Me(_, n) | Do::Other(_, n) | Do::Shared(_, n) => num(n, visit, keys),
            Do::Item(_, place, n) => {
                num(place, visit, keys);
                num(n, visit, keys);
            }
            Do::List(_, set) => set.iter().for_each(|n| num(n, visit, keys)),
            Do::If(y, a, b) => {
                yes(y, visit, keys);
                each_num(a, visit, keys);
                each_num(b, visit, keys);
            }
            Do::Repeat(n, a) => {
                num(n, visit, keys);
                each_num(a, visit, keys);
            }
            Do::Make(_, set) => set.iter().for_each(|(_, n)| num(n, visit, keys)),
            Do::Map(_, x, y) => {
                num(x, visit, keys);
                num(y, visit, keys);
            }
            Do::Tie(_, set) => set.iter().for_each(|n| num(n, visit, keys)),
            Do::Show(_, set) | Do::Write(_, set) | Do::Ask(_, set) => set.iter().for_each(|n| num(n, visit, keys)),
            Do::Play(_, volume, pitch, from) => {
                from.iter().for_each(|n| num(n, visit, keys));
                num(volume, visit, keys);
                num(pitch, visit, keys);
            }
            Do::Music(_, volume) => num(volume, visit, keys),
            Do::Here(_) | Do::Crowd(_) | Do::RemoveMe | Do::RemoveOther | Do::RemoveAll(_) | Do::StopMusic | Do::Go(_) => {}
        }
    }
}

/// What a block reads or changes, each thing once.
#[derive(Default)]
pub(crate) struct Needs {
    /// Columns of this berry and of the one it touches.
    pub mine: Vec<usize>,
    pub others: Vec<usize>,
    pub peeks: Vec<usize>,
    pub counts: Vec<usize>,
    pub shared: Vec<usize>,
    pub keys: Vec<usize>,
    pub dt: bool,
    pub time: bool,
}

impl Needs {
    pub fn of(block: &Block, code: &Code) -> Self {
        let mut n = Self { mine: block.changes_me.clone(), others: block.changes_other.clone(), ..Self::default() };
        let mut keys = Vec::new();
        each_num(
            &code.lines,
            &mut |num| match num {
                Num::Me(c) => n.mine.push(*c),
                Num::Other(c) => n.others.push(*c),
                Num::Peek(i) => n.peeks.push(*i),
                Num::Count(i) => n.counts.push(*i),
                Num::Shared(i) => n.shared.push(*i),
                Num::Dt => n.dt = true,
                Num::Time => n.time = true,
                _ => {}
            },
            &mut |k| keys.push(k),
        );
        n.keys = keys;
        for list in [&mut n.mine, &mut n.others, &mut n.peeks, &mut n.counts, &mut n.shared, &mut n.keys] {
            list.sort();
            list.dedup();
        }
        n
    }
}
