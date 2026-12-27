//! Turns checked scripts into machine code with Cranelift.
//!
//! Every block becomes one function that walks over the rows of a table itself. When the
//! checker says berries only look after themselves, the function is made twice: once for 4
//! berries at a time and once for the last few. In the first one an `if` can not jump, since
//! the 4 berries may disagree, so both sides are worked out and each berry keeps its own.

use crate::effects::{Asked, EffectInfo};
use crate::check::{Checked, Code, Do, Find, Num, One, Yes, check};
use crate::lists::{ListInfo, Seen};
use crate::words::{number_of, words_of};
use crate::read::{Op, Piece, Sound, read};
use crate::outside::Outside;
use crate::tiles::Map;
use crate::{Action, Animation, PictureFile, At, Block, Error, GameInfo, Happens, KEYS, KindInfo, Tie, Words};
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::immediates::Ieee32;
use cranelift_codegen::ir::{AbiParam, FuncRef, InstBuilder, MemFlagsData, Type, Value, types::*};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{FuncId, Linkage, Module, default_libcall_names};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::fmt::Write;
use std::mem::offset_of;
use std::ops::Range;
use std::sync::Arc;

/// The most berries one block may make, so a mistake does not eat all memory.
const MOST_MADE: usize = 2_000_000;

/// What compiled scripts read. They get a pointer to this.
#[derive(Clone)]
#[repr(C)]
pub struct Ctx {
    shared: *mut f32,
    peeks: *const f32,
    counts: *const f32,
    keys: *const u8,
    lists: *const Seen,
    /// What is written to a place that a list does not have ends here.
    nowhere: f32,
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
    /// Length, strength, x and y. NaN if the script does not say it.
    pub numbers: [f32; 4],
}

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
        Box::new(Self { shared: none, peeks: none, counts: none, keys: none as _, lists: std::ptr::null(), nowhere: 0.0, dt: 0.0, time: 0.0, host })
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

unsafe extern "C" fn host_remove(ctx: *mut Ctx, other: u32, row: u64) {
    let host = unsafe { &mut (*ctx).host };
    host.removed.push((other != 0, row as u32));
    if host.tells {
        host.removed_by.push(host.line);
    }
}

unsafe extern "C" fn host_here(ctx: *mut Ctx, file: u32, line: u32) {
    unsafe { (*ctx).host.line = At { file: file as usize, line: line as usize } }
}

unsafe extern "C" fn host_told(ctx: *mut Ctx, other: u32, column: u32, row: u64, old: f32, new: f32) {
    let host = unsafe { &mut (*ctx).host };
    if host.asks[other as usize] == Some(row as usize) && old.to_bits() != new.to_bits() {
        host.told.push(Told { at: host.line, other: other != 0, column: column as usize, old, new });
    }
}

/// Removes some of 4 rows: bit 0 stands for `row`, bit 1 for the next one.
unsafe extern "C" fn host_remove_four(ctx: *mut Ctx, row: u64, bits: u32) {
    let removed = unsafe { &mut (*ctx).host.removed };
    removed.extend((0..4).filter(|i| bits >> i & 1 != 0).map(|i| (false, row as u32 + i)));
}

unsafe extern "C" fn host_remove_all(ctx: *mut Ctx, kind: u32) {
    let host = unsafe { &mut (*ctx).host };
    host.emptied.push(kind as usize);
    if host.tells {
        host.emptied_by.push(host.line);
    }
}

/// Gives back a place where the script can write the new berry's values.
unsafe extern "C" fn host_make(ctx: *mut Ctx, kind: u32) -> *mut f32 {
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

unsafe extern "C" fn host_map(ctx: *mut Ctx, map: u32, x: f32, y: f32) {
    let maps = unsafe { &mut (*ctx).host.maps };
    if maps.len() < MOST_MADE {
        maps.push((map as usize, x, y));
    }
}

unsafe extern "C" fn host_tie(ctx: *mut Ctx, tie: u32, row: u64, other: u64, long: f32, strength: f32, x: f32, y: f32) {
    let host = unsafe { &mut (*ctx).host };
    if host.ties.len() < MOST_MADE {
        let (row, other_row, made) = (row as usize, other as usize, host.made.len());
        host.ties.push(Wish { tie: tie as usize, row, other_row, made, numbers: [long, strength, x, y] });
    }
}

unsafe extern "C" fn host_ray(ctx: *mut Ctx, ray: u32, row: u64, x: f32, y: f32, x2: f32, y2: f32) -> f32 {
    match unsafe { (*ctx).host.ray } {
        Some(r) => unsafe { (r.ask)(r.world, ray as usize, row as usize, [x, y, x2, y2]) },
        None => ((x2 - x) * (x2 - x) + (y2 - y) * (y2 - y)).sqrt(),
    }
}

unsafe extern "C" fn host_value(ctx: *mut Ctx, value: f32) {
    unsafe { (*ctx).host.values.push(value) }
}

unsafe extern "C" fn host_show(ctx: *mut Ctx, text: u32) {
    let host = unsafe { &mut (*ctx).host };
    let mut line = host.shown.take().unwrap_or_default();
    line.clear();
    host.put_together(&mut line, text);
    host.shown = Some(line);
}

unsafe extern "C" fn host_write(ctx: *mut Ctx, text: u32, row: u64) {
    let host = unsafe { &mut (*ctx).host };
    let start = host.words.len();
    let mut words = std::mem::take(&mut host.words);
    host.put_together(&mut words, text);
    host.words = words;
    host.written.push((row as u32, start..host.words.len()));
}

unsafe extern "C" fn host_say(ctx: *mut Ctx, text: u32) -> f32 {
    let mut line = String::new();
    unsafe { (*ctx).host.put_together(&mut line, text) };
    number_of(&line)
}

unsafe extern "C" fn host_find(ctx: *mut Ctx, what: u32) -> f32 {
    if what != LENGTH {
        return unsafe { crate::lists::find(ctx, what) };
    }
    let host = unsafe { &mut (*ctx).host };
    let found = match what {
        LENGTH => words_of(host.values[0]).chars().count() as f32,
        _ => 0.0,
    };
    host.values.clear();
    found
}

const LENGTH: u32 = Find::Length as u32;

unsafe extern "C" fn host_play(ctx: *mut Ctx, sound: u32, volume: f32, pitch: f32, x: f32, y: f32) {
    unsafe { (*ctx).host.played.push((sound, volume, pitch, [x, y])) }
}

unsafe extern "C" fn host_music(ctx: *mut Ctx, song: u32, volume: f32) {
    unsafe { (*ctx).host.music = Some((song != NO_SONG).then_some((song, volume))) }
}

const NO_SONG: u32 = u32::MAX;

unsafe extern "C" fn host_go(ctx: *mut Ctx, to: i32) {
    let go = match to {
        -1 => Go::Next,
        -2 => Go::Again,
        -3 => Go::Game,
        level => Go::Level(level as usize),
    };
    unsafe { (*ctx).host.go = Some(go) }
}

unsafe extern "C" fn host_ask(ctx: *mut Ctx, what: u32) {
    let host = unsafe { &mut (*ctx).host };
    host.asked.push(Asked::new(what, &host.values));
    host.values.clear();
}

/// A new random number from 0 up to, but not including, 1.
unsafe extern "C" fn host_random(ctx: *mut Ctx) -> f32 {
    next_random(unsafe { &mut (*ctx).host.random })
}

pub(crate) fn next_random(r: &mut u32) -> f32 {
    *r ^= *r << 13;
    *r ^= *r >> 17;
    *r ^= *r << 5;
    (*r >> 8) as f32 / (1u32 << 24) as f32
}

type Compiled = unsafe extern "C" fn(*mut Ctx, *const *mut f32, *const *mut f32, u64, u64);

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
    /// The same, but it says what it does. Only made when somebody asks.
    telling: OnceCell<Option<Machine>>,
    /// What all of this was made of.
    files: Vec<String>,
    outside: Arc<Outside>,
    /// The maps from other programs, for the editor.
    pub shown: Vec<crate::Shown>,
}

/// The machine code of all blocks.
struct Machine {
    functions: Vec<Compiled>,
    /// Owns the machine code. Only None while it is being dropped.
    module: Option<JITModule>,
}

impl Drop for Machine {
    fn drop(&mut self) {
        // Safe: the functions are private to the program and never leave it.
        unsafe { self.module.take().unwrap().free_memory() }
    }
}

impl Program {
    /// Compiles all files of a game together.
    pub fn new(files: &[impl AsRef<str>]) -> Result<Self, Error> {
        Self::with(files, Arc::default())
    }

    /// The same, with what is in the drawings and maps that [`crate::asks`] wants to know about.
    pub fn with(files: &[impl AsRef<str>], outside: Arc<Outside>) -> Result<Self, Error> {
        let checked = check_all(files, &outside)?;
        let functions = compile(&checked, false)
            .map_err(|message| Error { at: At::default(), message: format!("Compiler problem: {message}") })?;
        let files = files.iter().map(|f| f.as_ref().to_string()).collect();
        let whole = |(_, from, to): &(At, Vec<Piece>, String)| match &from[..] {
            [Piece::Text(from)] => Some((number_of(from) as u32, to.clone())),
            _ => None,
        };
        let translated = Arc::new(checked.languages.iter().map(|l| l.1.iter().filter_map(whole).collect()).collect());
        let Checked { game, lists, saved_lists, shared, shared_texts, kinds, peeks, texts, blocks, sounds, songs, pictures, bones, videos, animations, effects, shaders, fonts, actions, dialogs, start, levels, saved, maps, shown, ties, rays, .. } = checked;
        Ok(Self { game, lists, saved_lists, shared, kinds, blocks, peeks, sounds, songs, pictures, bones, videos, animations, effects, shaders, fonts, actions, dialogs, start, levels, saved, maps, ties, rays, texts, shared_texts, translated, functions, telling: OnceCell::new(), files, outside, shown })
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
                let own = Ctx { shared: none, peeks: none, counts: none, keys: none as _, lists: std::ptr::null(), nowhere: 0.0, dt: 0.0, time: 0.0, host: Host::empty() };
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

#[derive(Clone, Copy)]
struct HostIds<T> {
    here: T,
    told: T,
    remove: T,
    remove_four: T,
    remove_all: T,
    make: T,
    map: T,
    tie: T,
    ray: T,
    value: T,
    show: T,
    write: T,
    play: T,
    music: T,
    go: T,
    ask: T,
    say: T,
    find: T,
    random: T,
}

fn compile(all: &Checked, tells: bool) -> Result<Machine, String> {
    let mut flags = settings::builder();
    for (name, value) in [
        ("opt_level", "speed"),
        ("is_pic", "false"),
        ("use_colocated_libcalls", "false"),
        ("enable_verifier", if cfg!(debug_assertions) { "true" } else { "false" }),
    ] {
        flags.set(name, value).map_err(|e| e.to_string())?;
    }
    let isa = cranelift_native::builder()?
        .finish(settings::Flags::new(flags))
        .map_err(|e| e.to_string())?;
    let mut builder = JITBuilder::with_isa(isa, default_libcall_names());
    builder.symbol("here", host_here as *const u8);
    builder.symbol("told", host_told as *const u8);
    builder.symbol("remove", host_remove as *const u8);
    builder.symbol("remove_four", host_remove_four as *const u8);
    builder.symbol("remove_all", host_remove_all as *const u8);
    builder.symbol("make", host_make as *const u8);
    builder.symbol("map", host_map as *const u8);
    builder.symbol("tie", host_tie as *const u8);
    builder.symbol("ray", host_ray as *const u8);
    builder.symbol("value", host_value as *const u8);
    builder.symbol("show", host_show as *const u8);
    builder.symbol("write", host_write as *const u8);
    builder.symbol("play", host_play as *const u8);
    builder.symbol("music", host_music as *const u8);
    builder.symbol("go", host_go as *const u8);
    builder.symbol("ask", host_ask as *const u8);
    builder.symbol("say", host_say as *const u8);
    builder.symbol("find", host_find as *const u8);
    builder.symbol("random", host_random as *const u8);
    let mut module = JITModule::new(builder);

    let mut import = |name: &str, takes: &[Type], gives: Option<Type>| {
        let mut signature = module.make_signature();
        signature.params.push(AbiParam::new(I64));
        signature.params.extend(takes.iter().map(|t| AbiParam::new(*t)));
        signature.returns.extend(gives.map(AbiParam::new));
        module.declare_function(name, Linkage::Import, &signature).map_err(|e| e.to_string())
    };
    let host = HostIds {
        here: import("here", &[I32, I32], None)?,
        told: import("told", &[I32, I32, I64, F32, F32], None)?,
        remove: import("remove", &[I32, I64], None)?,
        remove_four: import("remove_four", &[I64, I32], None)?,
        remove_all: import("remove_all", &[I32], None)?,
        make: import("make", &[I32], Some(I64))?,
        map: import("map", &[I32, F32, F32], None)?,
        tie: import("tie", &[I32, I64, I64, F32, F32, F32, F32], None)?,
        ray: import("ray", &[I32, I64, F32, F32, F32, F32], Some(F32))?,
        value: import("value", &[F32], None)?,
        show: import("show", &[I32], None)?,
        write: import("write", &[I32, I64], None)?,
        play: import("play", &[I32, F32, F32, F32, F32], None)?,
        music: import("music", &[I32, F32], None)?,
        go: import("go", &[I32], None)?,
        ask: import("ask", &[I32], None)?,
        say: import("say", &[I32], Some(F32))?,
        find: import("find", &[I32], Some(F32))?,
        random: import("random", &[], Some(F32))?,
    };

    let mut context = module.make_context();
    let mut builder_context = FunctionBuilderContext::new();
    let mut ids = Vec::new();
    for (i, (block, code)) in all.blocks.iter().zip(&all.code).enumerate() {
        context.func.signature.params.extend([AbiParam::new(I64); 5]);
        let id = module
            .declare_function(&format!("block{i}"), Linkage::Local, &context.func.signature)
            .map_err(|e| e.to_string())?;
        let b = FunctionBuilder::new(&mut context.func, &mut builder_context);
        // Only one berry after the other can tell something.
        let block = &Block { wide: block.wide && !tells, ..block.clone() };
        write_block(b, &mut module, host, block, code, tells);
        module.define_function(id, &mut context).map_err(|e| format!("{e:?}"))?;
        module.clear_context(&mut context);
        ids.push(id);
    }
    module.finalize_definitions().map_err(|e| e.to_string())?;
    let functions = ids
        .into_iter()
        .map(|id| {
            let code = module.get_finalized_function(id);
            // Safe: every block was given exactly this signature above.
            unsafe { std::mem::transmute::<*const u8, Compiled>(code) }
        })
        .collect();
    Ok(Machine { functions, module: Some(module) })
}

/// Values that stay the same during a block, read once before the loop.
#[derive(Default)]
struct Fixed {
    dt: Option<Value>,
    time: Option<Value>,
    peeks: Vec<(usize, Value)>,
    counts: Vec<(usize, Value)>,
    keys: Vec<(usize, Value)>,
    shared: Vec<(usize, Value)>,
}

struct Writer<'a> {
    b: FunctionBuilder<'a>,
    host: HostIds<FuncRef>,
    ctx: Value,
    /// Column number and where that column starts.
    me: Vec<(usize, Value)>,
    other: Vec<(usize, Value)>,
    fixed: Fixed,
    /// Says where it is and what it changes.
    tells: bool,
    wide: bool,
    /// Wide only: which of the 4 berries are inside the current `if`. None means all.
    mask: Option<Value>,
    row: Value,
    other_row: Value,
    mine: Vec<(usize, Variable)>,
    locals: Vec<Variable>,
}

fn find<T: Copy>(list: &[(usize, T)], wanted: usize) -> T {
    list.iter().find(|(i, _)| *i == wanted).expect("prepared before the loop").1
}

/// Goes through every number that the lines use.
fn each_num(lines: &[Do], visit: &mut impl FnMut(&Num), keys: &mut impl FnMut(usize)) {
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
            Do::Here(_) | Do::RemoveMe | Do::RemoveOther | Do::RemoveAll(_) | Do::StopMusic | Do::Go(_) => {}
        }
    }
}

fn write_block(
    mut b: FunctionBuilder,
    module: &mut JITModule,
    host: HostIds<FuncId>,
    block: &Block,
    code: &Code,
    tells: bool,
) {
    let entry = b.create_block();
    b.append_block_params_for_function_params(entry);
    b.switch_to_block(entry);
    let &[ctx, me, other, start, end] = b.block_params(entry) else { unreachable!() };
    let mut link = |id| module.declare_func_in_func(id, b.func);
    let host = HostIds {
        here: link(host.here),
        told: link(host.told),
        remove: link(host.remove),
        remove_four: link(host.remove_four),
        remove_all: link(host.remove_all),
        make: link(host.make),
        map: link(host.map),
        tie: link(host.tie),
        ray: link(host.ray),
        value: link(host.value),
        show: link(host.show),
        write: link(host.write),
        play: link(host.play),
        music: link(host.music),
        go: link(host.go),
        ask: link(host.ask),
        say: link(host.say),
        find: link(host.find),
        random: link(host.random),
    };

    // Find out what the block needs.
    let (mut mine, mut others) = (block.changes_me.clone(), block.changes_other.clone());
    let (mut peeks, mut counts, mut shared, mut keys) = (vec![], vec![], vec![], vec![]);
    let (mut dt, mut time) = (false, false);
    each_num(
        &code.lines,
        &mut |n| match n {
            Num::Me(c) => mine.push(*c),
            Num::Other(c) => others.push(*c),
            Num::Peek(i) => peeks.push(*i),
            Num::Count(i) => counts.push(*i),
            Num::Shared(i) => shared.push(*i),
            Num::Dt => dt = true,
            Num::Time => time = true,
            _ => {}
        },
        &mut |k| keys.push(k),
    );
    for list in [&mut mine, &mut others, &mut peeks, &mut counts, &mut shared, &mut keys] {
        list.sort();
        list.dedup();
    }

    let trusted = MemFlagsData::trusted();
    let mut from_ctx = |at: usize, t: Type| b.ins().load(t, trusted, ctx, at as i32);
    let mut fixed = Fixed {
        dt: dt.then(|| from_ctx(offset_of!(Ctx, dt), F32)),
        time: time.then(|| from_ctx(offset_of!(Ctx, time), F32)),
        ..Default::default()
    };
    let mut list = |wanted: &[usize], at: usize, t: Type| -> Vec<(usize, Value)> {
        if wanted.is_empty() {
            return Vec::new();
        }
        let base = b.ins().load(I64, trusted, ctx, at as i32);
        let load = |i: &usize| (*i, b.ins().load(t, trusted, base, *i as i32 * t.bytes() as i32));
        wanted.iter().map(load).collect()
    };
    fixed.peeks = list(&peeks, offset_of!(Ctx, peeks), F32);
    fixed.counts = list(&counts, offset_of!(Ctx, counts), F32);
    fixed.keys = list(&keys, offset_of!(Ctx, keys), I8);
    if block.wide {
        // Wide blocks never change shared values, so reading them once is enough.
        fixed.shared = list(&shared, offset_of!(Ctx, shared), F32);
    }
    let mut starts = |wanted: &[usize], table: Value| -> Vec<(usize, Value)> {
        wanted.iter().map(|c| (*c, b.ins().load(I64, trusted, table, *c as i32 * 8))).collect()
    };
    let me = starts(&mine, me);
    let other = starts(&others, other);

    let mut w = Writer {
        b,
        host,
        ctx,
        me,
        other,
        fixed,
        tells,
        wide: false,
        mask: None,
        row: start,
        other_row: end,
        mine: Vec::new(),
        locals: Vec::new(),
    };
    if block.kind.is_none() || matches!(block.happens, Happens::Touch(_)) {
        w.one_row(block, code);
    } else {
        let row = if block.wide { w.rows(block, code, start, end, true) } else { start };
        w.rows(block, code, row, end, false);
    }
    w.b.ins().return_(&[]);
    w.b.seal_all_blocks();
    w.b.finalize(module.target_config());
}

impl Writer<'_> {
    /// A loop over rows, 4 at a time when `wide`. Gives back the first row that is left over.
    fn rows(&mut self, block: &Block, code: &Code, start: Value, end: Value, wide: bool) -> Value {
        let step = if wide { 4 } else { 1 };
        let (check, body, after) = (self.b.create_block(), self.b.create_block(), self.b.create_block());
        let row = self.b.append_block_param(check, I64);
        // Rows before `last` can be the first of a full step.
        let last = self.b.ins().iadd_imm_s(end, 1 - step);
        self.b.ins().jump(check, &[start.into()]);
        self.b.switch_to_block(check);
        let more = self.b.ins().icmp(IntCC::SignedLessThan, row, last);
        self.b.ins().brif(more, body, &[], after, &[]);
        self.b.switch_to_block(body);
        self.wide = wide;
        self.row = row;
        self.one_row(block, code);
        let next = self.b.ins().iadd_imm_s(row, step);
        self.b.ins().jump(check, &[next.into()]);
        self.b.switch_to_block(after);
        row
    }

    fn number_type(&self) -> Type {
        if self.wide { F32X4 } else { F32 }
    }

    /// Columns are only sure to be aligned for single numbers.
    fn flags(&self) -> MemFlagsData {
        if self.wide { MemFlagsData::new().with_notrap() } else { MemFlagsData::trusted() }
    }

    fn spread(&mut self, v: Value) -> Value {
        if self.wide { self.b.ins().splat(F32X4, v) } else { v }
    }

    fn constant(&mut self, n: f32) -> Value {
        let v = self.b.ins().f32const(Ieee32::with_float(n));
        self.spread(v)
    }

    fn address(&mut self, start: Value, row: Value) -> Value {
        let bytes = self.b.ins().ishl_imm_u(row, 2);
        self.b.ins().iadd(start, bytes)
    }

    fn one_row(&mut self, block: &Block, code: &Code) {
        let t = self.number_type();
        self.mask = None;
        self.mine.clear();
        for (column, start) in self.me.clone() {
            let from = self.address(start, self.row);
            let flags = self.flags();
            let value = self.b.ins().load(t, flags, from, 0);
            let variable = self.b.declare_var(t);
            self.b.def_var(variable, value);
            self.mine.push((column, variable));
        }
        self.locals = (0..code.locals).map(|_| self.b.declare_var(t)).collect();
        let zero = self.constant(0.0);
        for i in 0..self.locals.len() {
            self.b.def_var(self.locals[i], zero);
        }
        self.lines(&code.lines);
        for column in &block.changes_me {
            let value = self.b.use_var(find(&self.mine, *column));
            let to = self.address(find(&self.me, *column), self.row);
            let flags = self.flags();
            self.b.ins().store(flags, value, to, 0);
        }
    }

    fn choose(&mut self, check: Value, yes: Value, no: Value) -> Value {
        if self.wide {
            let check = self.b.ins().bitcast(F32X4, MemFlagsData::new().with_endianness(cranelift_codegen::ir::Endianness::Little), check);
            self.b.ins().bitselect(check, yes, no)
        } else {
            self.b.ins().select(check, yes, no)
        }
    }

    /// Changes a variable, but only for the berries that are inside the current `if`.
    fn set(&mut self, variable: Variable, mut value: Value) {
        if let Some(mask) = self.mask {
            let old = self.b.use_var(variable);
            value = self.choose(mask, value, old);
        }
        self.b.def_var(variable, value);
    }

    fn shared_place(&mut self) -> Value {
        self.b.ins().load(I64, MemFlagsData::trusted(), self.ctx, offset_of!(Ctx, shared) as i32)
    }

    /// Where a list starts, and how many values it has.
    fn list(&mut self, list: usize) -> (Value, Value) {
        let trusted = MemFlagsData::trusted();
        let all = self.b.ins().load(I64, trusted, self.ctx, offset_of!(Ctx, lists) as i32);
        let [start, count] = [offset_of!(Seen, start), offset_of!(Seen, count)].map(|part| {
            self.b.ins().load(I64, trusted, all, (list * size_of::<Seen>() + part) as i32)
        });
        (start, count)
    }

    /// If the list has this place, and where it is, counted from 0.
    fn place(&mut self, count: Value, number: Value) -> (Value, Value) {
        let number = self.b.ins().fcvt_to_sint_sat(I64, number);
        let place = self.b.ins().iadd_imm_s(number, -1);
        (self.b.ins().icmp(IntCC::UnsignedLessThan, place, count), place)
    }

    fn item(&mut self, start: Value, count: Value, number: Value) -> Value {
        let (there, place) = self.place(count, number);
        // The first place can always be read, even if the list is empty.
        let first = self.b.ins().iconst(I64, 0);
        let place = self.b.ins().select(there, place, first);
        let from = self.address(start, place);
        let value = self.b.ins().load(F32, MemFlagsData::trusted(), from, 0);
        let zero = self.b.ins().f32const(0.0);
        self.b.ins().select(there, value, zero)
    }

    fn lines(&mut self, lines: &[Do]) {
        for line in lines {
            self.line(line);
        }
    }

    fn tell(&mut self, other: bool, column: usize, old: Value, new: Value) {
        let row = if other { self.other_row } else { self.row };
        let [other, column] = [other as usize, column].map(|n| self.b.ins().iconst(I32, n as i64));
        self.b.ins().call(self.host.told, &[self.ctx, other, column, row, old, new]);
    }

    fn line(&mut self, line: &Do) {
        let trusted = MemFlagsData::trusted();
        match line {
            Do::Here(at) if self.tells => {
                let [file, line] = [at.file, at.line].map(|n| self.b.ins().iconst(I32, n as i64));
                self.b.ins().call(self.host.here, &[self.ctx, file, line]);
            }
            Do::Here(_) => {}
            Do::Local(i, n) => {
                let value = self.num(n);
                self.set(self.locals[*i], value);
            }
            Do::Me(c, n) => {
                let value = self.num(n);
                let variable = find(&self.mine, *c);
                if self.tells {
                    let old = self.b.use_var(variable);
                    self.tell(false, *c, old, value);
                }
                self.set(variable, value);
            }
            Do::Other(c, n) => {
                let value = self.num(n);
                let to = self.address(find(&self.other, *c), self.other_row);
                if self.tells {
                    let old = self.b.ins().load(F32, trusted, to, 0);
                    self.tell(true, *c, old, value);
                }
                self.b.ins().store(trusted, value, to, 0);
            }
            Do::Shared(i, n) => {
                let value = self.num(n);
                let place = self.shared_place();
                self.b.ins().store(trusted, value, place, *i as i32 * 4);
            }
            Do::Item(list, place, n) => {
                let (place, value) = (self.num(place), self.num(n));
                let (start, count) = self.list(*list);
                let (there, place) = self.place(count, place);
                let to = self.address(start, place);
                let nowhere = self.b.ins().iadd_imm_s(self.ctx, offset_of!(Ctx, nowhere) as i64);
                let to = self.b.ins().select(there, to, nowhere);
                self.b.ins().store(trusted, value, to, 0);
            }
            Do::List(what, values) => {
                self.found(self.host.find, *what as usize, values);
            }
            Do::If(check, yes, no) if self.wide => {
                let check = self.yes(check);
                let outside = self.mask;
                self.mask = Some(match outside {
                    Some(outside) => self.b.ins().band(outside, check),
                    None => check,
                });
                self.lines(yes);
                if !no.is_empty() {
                    let not = self.b.ins().bnot(check);
                    self.mask = Some(match outside {
                        Some(outside) => self.b.ins().band(outside, not),
                        None => not,
                    });
                    self.lines(no);
                }
                self.mask = outside;
            }
            Do::If(check, yes, no) => {
                let check = self.yes(check);
                let blocks = [(); 3].map(|_| self.b.create_block());
                self.b.ins().brif(check, blocks[0], &[], blocks[1], &[]);
                for (lines, block) in [yes, no].into_iter().zip(blocks) {
                    self.b.switch_to_block(block);
                    self.lines(lines);
                    self.b.ins().jump(blocks[2], &[]);
                }
                self.b.switch_to_block(blocks[2]);
            }
            Do::Repeat(times, lines) => {
                let times = self.num(times);
                let counter = self.b.declare_var(F32);
                let zero = self.constant(0.0);
                self.b.def_var(counter, zero);
                let [check, body, after] = [(); 3].map(|_| self.b.create_block());
                self.b.ins().jump(check, &[]);
                self.b.switch_to_block(check);
                let done = self.b.use_var(counter);
                let more = self.b.ins().fcmp(FloatCC::LessThan, done, times);
                self.b.ins().brif(more, body, &[], after, &[]);
                self.b.switch_to_block(body);
                self.lines(lines);
                let (done, one) = (self.b.use_var(counter), self.constant(1.0));
                let next = self.b.ins().fadd(done, one);
                self.b.def_var(counter, next);
                self.b.ins().jump(check, &[]);
                self.b.switch_to_block(after);
            }
            Do::Make(kind, set) => {
                // Work out all values first: they may still use the old berry.
                let values: Vec<_> = set.iter().map(|(c, n)| (*c, self.num(n))).collect();
                let kind = self.b.ins().iconst(I32, *kind as i64);
                let call = self.b.ins().call(self.host.make, &[self.ctx, kind]);
                let place = self.b.inst_results(call)[0];
                for (column, value) in values {
                    self.b.ins().store(trusted, value, place, column as i32 * 4);
                }
            }
            Do::Map(map, x, y) => {
                let (x, y) = (self.num(x), self.num(y));
                let map = self.b.ins().iconst(I32, *map as i64);
                self.b.ins().call(self.host.map, &[self.ctx, map, x, y]);
            }
            Do::Tie(tie, numbers) => {
                let tie = self.b.ins().iconst(I32, *tie as i64);
                let mut all = vec![self.ctx, tie, self.row, self.other_row];
                all.extend(numbers.iter().map(|n| self.num(n)));
                self.b.ins().call(self.host.tie, &all);
            }
            Do::RemoveMe if self.wide => {
                let bits = match self.mask {
                    Some(mask) => self.b.ins().vhigh_bits(I32, mask),
                    None => self.b.ins().iconst(I32, 15),
                };
                // Nearly always nobody is removed, so skip the call then.
                let [some, after] = [(); 2].map(|_| self.b.create_block());
                self.b.ins().brif(bits, some, &[], after, &[]);
                self.b.set_cold_block(some);
                self.b.switch_to_block(some);
                self.b.ins().call(self.host.remove_four, &[self.ctx, self.row, bits]);
                self.b.ins().jump(after, &[]);
                self.b.switch_to_block(after);
            }
            Do::RemoveMe | Do::RemoveOther => {
                let other = matches!(line, Do::RemoveOther);
                let row = if other { self.other_row } else { self.row };
                let other = self.b.ins().iconst(I32, other as i64);
                self.b.ins().call(self.host.remove, &[self.ctx, other, row]);
            }
            Do::RemoveAll(kind) => {
                let kind = self.b.ins().iconst(I32, *kind as i64);
                self.b.ins().call(self.host.remove_all, &[self.ctx, kind]);
            }
            Do::Go(go) => {
                let to = match go {
                    Go::Level(i) => *i as i64,
                    Go::Next => -1,
                    Go::Again => -2,
                    Go::Game => -3,
                };
                let to = self.b.ins().iconst(I32, to);
                self.b.ins().call(self.host.go, &[self.ctx, to]);
            }
            Do::Music(..) | Do::StopMusic => {
                let (song, volume) = match line {
                    Do::Music(song, volume) => (*song as u32, self.num(volume)),
                    _ => (NO_SONG, self.b.ins().f32const(0.0)),
                };
                let song = self.b.ins().iconst(I32, song as i64);
                self.b.ins().call(self.host.music, &[self.ctx, song, volume]);
            }
            Do::Play(sound, volume, pitch, from) => {
                let (volume, pitch) = (self.num(volume), self.num(pitch));
                let [x, y] = [self.num(&from[0]), self.num(&from[1])];
                let sound = self.b.ins().iconst(I32, *sound as i64);
                self.b.ins().call(self.host.play, &[self.ctx, sound, volume, pitch, x, y]);
            }
            Do::Ask(what, values) => {
                self.give(values);
                let what = self.b.ins().iconst(I32, *what as i64);
                self.b.ins().call(self.host.ask, &[self.ctx, what]);
            }
            Do::Show(text, values) | Do::Write(text, values) => {
                self.give(values);
                let text = self.b.ins().iconst(I32, *text as i64);
                if matches!(line, Do::Show(..)) {
                    self.b.ins().call(self.host.show, &[self.ctx, text]);
                } else {
                    self.b.ins().call(self.host.write, &[self.ctx, text, self.row]);
                }
            }
        }
    }

    /// Gives some values to the host. All are worked out first, because that can need the host too.
    fn give(&mut self, values: &[Num]) {
        let values: Vec<_> = values.iter().map(|n| self.num(n)).collect();
        for value in values {
            self.b.ins().call(self.host.value, &[self.ctx, value]);
        }
    }

    fn found(&mut self, from: FuncRef, what: usize, values: &[Num]) -> Value {
        self.give(values);
        let what = self.b.ins().iconst(I32, what as i64);
        let call = self.b.ins().call(from, &[self.ctx, what]);
        self.b.inst_results(call)[0]
    }

    fn yes(&mut self, y: &Yes) -> Value {
        match y {
            Yes::Compare(op, a, b) => {
                let (a, b) = (self.num(a), self.num(b));
                let how = match op {
                    Op::Less => FloatCC::LessThan,
                    Op::LessEqual => FloatCC::LessThanOrEqual,
                    Op::More => FloatCC::GreaterThan,
                    Op::MoreEqual => FloatCC::GreaterThanOrEqual,
                    Op::Equal => FloatCC::Equal,
                    _ => FloatCC::NotEqual,
                };
                self.b.ins().fcmp(how, a, b)
            }
            Yes::And(a, b) => {
                let (a, b) = (self.yes(a), self.yes(b));
                self.b.ins().band(a, b)
            }
            Yes::Or(a, b) => {
                let (a, b) = (self.yes(a), self.yes(b));
                self.b.ins().bor(a, b)
            }
            Yes::Not(a) => {
                let a = self.yes(a);
                if self.wide { self.b.ins().bnot(a) } else { self.b.ins().bxor_imm_u(a, 1) }
            }
            Yes::Key(k) => {
                let key = find(&self.fixed.keys, *k);
                if self.wide {
                    let key = self.b.ins().uextend(I32, key);
                    let all = self.b.ins().ineg(key);
                    self.b.ins().splat(I32X4, all)
                } else {
                    key
                }
            }
        }
    }

    fn num(&mut self, n: &Num) -> Value {
        match n {
            Num::Const(n) | Num::Word(n) => self.constant(*n),
            Num::Say(what, values) => self.found(self.host.say, *what, values),
            Num::Host(what, values) => self.found(self.host.find, *what as usize, values),
            Num::Long(list) => {
                let count = self.list(*list).1;
                let count = self.b.ins().fcvt_from_uint(F32, count);
                self.spread(count)
            }
            Num::Item(list, place) => {
                let number = self.num(place);
                let (start, count) = self.list(*list);
                if !self.wide {
                    return self.item(start, count, number);
                }
                // Each of the 4 berries can want another one.
                let mut all = self.constant(0.0);
                for i in 0..4 {
                    let one = self.b.ins().extractlane(number, i);
                    let value = self.item(start, count, one);
                    all = self.b.ins().insertlane(all, value, i);
                }
                all
            }
            Num::Me(c) => self.b.use_var(find(&self.mine, *c)),
            Num::Local(i) => self.b.use_var(self.locals[*i]),
            Num::Other(c) => {
                let from = self.address(find(&self.other, *c), self.other_row);
                self.b.ins().load(F32, MemFlagsData::trusted(), from, 0)
            }
            Num::Shared(i) if self.fixed.shared.is_empty() => {
                let place = self.shared_place();
                self.b.ins().load(F32, MemFlagsData::trusted(), place, *i as i32 * 4)
            }
            Num::Shared(i) => self.spread(find(&self.fixed.shared, *i)),
            Num::Peek(i) => self.spread(find(&self.fixed.peeks, *i)),
            Num::Count(i) => self.spread(find(&self.fixed.counts, *i)),
            Num::Dt => self.spread(self.fixed.dt.unwrap()),
            Num::Time => self.spread(self.fixed.time.unwrap()),
            Num::Random(low, high) => {
                let (low, high) = (self.num(low), self.num(high));
                let call = self.b.ins().call(self.host.random, &[self.ctx]);
                let part = self.b.inst_results(call)[0];
                let range = self.b.ins().fsub(high, low);
                let more = self.b.ins().fmul(part, range);
                self.b.ins().fadd(low, more)
            }
            Num::Op(op, a, b) => {
                let (a, b) = (self.num(a), self.num(b));
                match op {
                    Op::Add => self.b.ins().fadd(a, b),
                    Op::Sub => self.b.ins().fsub(a, b),
                    Op::Mul => self.b.ins().fmul(a, b),
                    Op::Div => self.b.ins().fdiv(a, b),
                    _ => {
                        let times = self.b.ins().fdiv(a, b);
                        let times = self.b.ins().floor(times);
                        let part = self.b.ins().fmul(b, times);
                        self.b.ins().fsub(a, part)
                    }
                }
            }
            Num::Min(a, b) | Num::Max(a, b) => {
                let (a, b) = (self.num(a), self.num(b));
                let how = if matches!(n, Num::Min(..)) { FloatCC::LessThan } else { FloatCC::GreaterThan };
                let first = self.b.ins().fcmp(how, a, b);
                self.choose(first, a, b)
            }
            Num::One(one, a) => {
                let a = self.num(a);
                self.one(*one, a)
            }
            Num::Ray(ray, ends) => {
                let ray = self.b.ins().iconst(I32, *ray as i64);
                let mut all = vec![self.ctx, ray, self.row];
                all.extend(ends.iter().map(|n| self.num(n)));
                let call = self.b.ins().call(self.host.ray, &all);
                self.b.inst_results(call)[0]
            }
            Num::Flag(y) => {
                let check = self.yes(y);
                let (one, zero) = (self.constant(1.0), self.constant(0.0));
                self.choose(check, one, zero)
            }
        }
    }

    fn one(&mut self, one: One, a: Value) -> Value {
        match one {
            One::Minus => self.b.ins().fneg(a),
            One::Abs => self.b.ins().fabs(a),
            One::Sqrt => self.b.ins().sqrt(a),
            One::Floor => self.b.ins().floor(a),
            One::Ceil => self.b.ins().ceil(a),
            One::Round => {
                let half = self.constant(0.5);
                let more = self.b.ins().fadd(a, half);
                self.b.ins().floor(more)
            }
            One::Sign => {
                let (zero, one, minus) = (self.constant(0.0), self.constant(1.0), self.constant(-1.0));
                let above = self.b.ins().fcmp(FloatCC::GreaterThan, a, zero);
                let below = self.b.ins().fcmp(FloatCC::LessThan, a, zero);
                let rest = self.choose(below, minus, zero);
                self.choose(above, one, rest)
            }
            One::Sin | One::Cos => self.wave(a, matches!(one, One::Cos)),
        }
    }

    /// Sine or cosine of an angle in degrees, exact at every quarter turn.
    fn wave(&mut self, degrees: Value, cos: bool) -> Value {
        // The last number of the sum below is a hair off, so that sin(90) is exactly 1.
        // Take away half turns until -90 to 90 degrees are left. Each half turn flips the sign.
        let half_turn = self.constant(180.0);
        let turns = self.b.ins().fdiv(degrees, half_turn);
        let half = self.constant(0.5);
        let turns = if cos { self.b.ins().fsub(turns, half) } else { turns };
        let turns = self.b.ins().nearest(turns);
        let middle = if cos { self.b.ins().fadd(turns, half) } else { turns };
        let away = self.b.ins().fmul(middle, half_turn);
        let rest = self.b.ins().fsub(degrees, away);
        let to_radians = self.constant(std::f32::consts::PI / 180.0);
        let r = self.b.ins().fmul(rest, to_radians);

        let square = self.b.ins().fmul(r, r);
        let mut sum = self.constant(-2.388_985_9e-8);
        for part in [2.752_556_2e-6, -1.984_087_4e-4, 8.333_331e-3, -1.666_666_6e-1] {
            let part = self.constant(part);
            let more = self.b.ins().fmul(sum, square);
            sum = self.b.ins().fadd(more, part);
        }
        // Adding the small part last keeps the rounding error smallest.
        let small = self.b.ins().fmul(sum, square);
        let small = self.b.ins().fmul(small, r);
        let wave = self.b.ins().fadd(r, small);

        let pairs = self.b.ins().fmul(turns, half);
        let whole = self.b.ins().floor(pairs);
        let how = if cos { FloatCC::Equal } else { FloatCC::NotEqual };
        let flip = self.b.ins().fcmp(how, pairs, whole);
        let flipped = self.b.ins().fneg(wave);
        self.choose(flip, flipped, wave)
    }
}
