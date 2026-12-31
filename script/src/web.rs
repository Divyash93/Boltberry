//! Makes WebAssembly for a browser. It does exactly what `native.rs` does.
//!
//! The new code lives in the same memory as the game itself, and its functions are put into the
//! game's own table of functions. So they are called like every other function, without going
//! through JavaScript.

use crate::check::{Checked, Code, Do, Num, One, Yes};
use crate::compile::*;
use crate::crowd::host_crowd;
use crate::lists::Seen;
use crate::read::Op;
use crate::{Block, Happens};
use js_sys::{Object, Reflect, Uint8Array, WebAssembly};
use std::mem::offset_of;
use wasm_bindgen::JsCast;
use wasm_encoder::ValType::{self, F32, I32, I64, V128};
use wasm_encoder::{BlockType, CodeSection, EntityType, ExportKind, ExportSection, Function, FunctionSection, ImportSection, InstructionSink, MemArg, MemoryType, Module, TypeSection};

/// What the code can ask for: name, place in the game's table of functions, and the types.
type HostFunction = (&'static str, usize, &'static [ValType], Option<ValType>);

/// In the same order as [`host`]. Functions are called by their number.
#[derive(Clone, Copy)]
enum Ask {
    Here,
    Told,
    Remove,
    RemoveFour,
    RemoveAll,
    Make,
    Map,
    Tie,
    Ray,
    Value,
    Show,
    Write,
    Play,
    Music,
    Go,
    Ask,
    Say,
    Find,
    Random,
    Crowd,
}

/// All of them get the `Ctx` first.
fn host() -> [HostFunction; 20] {
    [
        ("here", host_here as *const () as usize, &[I32, I32], None),
        ("told", host_told as *const () as usize, &[I32, I32, I64, F32, F32], None),
        ("remove", host_remove as *const () as usize, &[I32, I64], None),
        ("remove_four", host_remove_four as *const () as usize, &[I64, I32], None),
        ("remove_all", host_remove_all as *const () as usize, &[I32], None),
        ("make", host_make as *const () as usize, &[I32], Some(I32)),
        ("map", host_map as *const () as usize, &[I32, F32, F32], None),
        ("tie", host_tie as *const () as usize, &[I32, I64, I64, F32, F32, F32, F32, F32, F32, F32, F32, F32, F32, F32], None),
        ("ray", host_ray as *const () as usize, &[I32, I64, F32, F32, F32, F32], Some(F32)),
        ("value", host_value as *const () as usize, &[F32], None),
        ("show", host_show as *const () as usize, &[I32], None),
        ("write", host_write as *const () as usize, &[I32, I64], None),
        ("play", host_play as *const () as usize, &[I32, F32, F32, F32, F32], None),
        ("music", host_music as *const () as usize, &[I32, F32], None),
        ("go", host_go as *const () as usize, &[I32], None),
        ("ask", host_ask as *const () as usize, &[I32], None),
        ("say", host_say as *const () as usize, &[I32], Some(F32)),
        ("find", host_find as *const () as usize, &[I32], Some(F32)),
        ("random", host_random as *const () as usize, &[], Some(F32)),
        ("crowd", host_crowd as *const () as usize, &[I32, I64, I64], None),
    ]
}

/// The code of all blocks.
pub struct Machine {
    pub functions: Vec<Compiled>,
}

impl Drop for Machine {
    fn drop(&mut self) {
        // The browser forgets the code when it is not in the table any more.
        let table: WebAssembly::Table = wasm_bindgen::function_table().unchecked_into();
        for f in &self.functions {
            let _ = table.set_raw(*f as usize as u32, &wasm_bindgen::JsValue::NULL);
        }
    }
}

pub fn compile(all: &Checked, tells: bool) -> Result<Machine, String> {
    if all.blocks.is_empty() {
        return Ok(Machine { functions: Vec::new() });
    }
    let bytes = module(all, tells);
    let wrong = |e: wasm_bindgen::JsValue| format!("{e:?}");
    let table: WebAssembly::Table = wasm_bindgen::function_table().unchecked_into();
    let given = Object::new();
    for (name, place, ..) in host() {
        Reflect::set(&given, &name.into(), &table.get_raw(place as u32).map_err(wrong)?).map_err(wrong)?;
    }
    Reflect::set(&given, &"memory".into(), &wasm_bindgen::memory()).map_err(wrong)?;
    let imports = Object::new();
    Reflect::set(&imports, &"game".into(), &given).map_err(wrong)?;
    let made = WebAssembly::Module::new(&Uint8Array::from(&bytes[..])).map_err(wrong)?;
    let made = WebAssembly::Instance::new(&made, &imports).map_err(wrong)?;
    let first = table.grow(all.blocks.len() as u32).map_err(wrong)?;
    let mut functions = Vec::new();
    for i in 0..all.blocks.len() as u32 {
        let code = Reflect::get(&made.exports(), &format!("block{i}").into()).map_err(wrong)?;
        table.set_raw(first + i, &code).map_err(wrong)?;
        // Safe: in WebAssembly the address of a function is its place in this table, and every
        // block has exactly this signature.
        functions.push(unsafe { std::mem::transmute::<usize, Compiled>((first + i) as usize) });
    }
    Ok(Machine { functions })
}

/// Ctx, me, other, start and end.
const TAKES: [ValType; 5] = [I32, I32, I32, I64, I64];

fn module(all: &Checked, tells: bool) -> Vec<u8> {
    let (mut types, mut imports) = (TypeSection::new(), ImportSection::new());
    let memory = MemoryType { minimum: 0, maximum: None, memory64: false, shared: false, page_size_log2: None };
    imports.import("game", "memory", EntityType::Memory(memory));
    let host = host();
    for (i, (name, _, takes, gives)) in host.iter().enumerate() {
        let takes: Vec<_> = [I32].iter().chain(*takes).copied().collect();
        types.ty().function(takes, *gives);
        imports.import("game", name, EntityType::Function(i as u32));
    }
    let count = host.len() as u32;
    types.ty().function(TAKES, []);
    let (mut functions, mut exports, mut codes) = (FunctionSection::new(), ExportSection::new(), CodeSection::new());
    for (i, (block, code)) in all.blocks.iter().zip(&all.code).enumerate() {
        functions.function(count);
        exports.export(&format!("block{i}"), ExportKind::Func, count + i as u32);
        // Only one berry after the other can tell something.
        let block = &Block { wide: block.wide && !tells, ..block.clone() };
        codes.function(&write_block(block, code, tells));
    }
    let mut module = Module::new();
    module.section(&types).section(&imports).section(&functions).section(&exports).section(&codes);
    module.finish()
}

/// The number of a local.
type Local = u32;

const CTX: Local = 0;

/// Values that stay the same during a block, read once before the loop.
#[derive(Default)]
struct Fixed {
    dt: Local,
    time: Local,
    peeks: Vec<(usize, Local)>,
    counts: Vec<(usize, Local)>,
    keys: Vec<(usize, Local)>,
    shared: Vec<(usize, Local)>,
}

/// Writes one function. Values stand on the stack, like the language wants it.
#[derive(Default)]
struct Writer {
    code: Vec<u8>,
    locals: Vec<ValType>,
    /// Column number and where that column starts.
    me: Vec<(usize, Local)>,
    other: Vec<(usize, Local)>,
    fixed: Fixed,
    /// Says where it is and what it changes.
    tells: bool,
    wide: bool,
    /// Wide only: which of the 4 berries are inside the current `if`. None means all.
    mask: Option<Local>,
    row: Local,
    other_row: Local,
    mine: Vec<(usize, Local)>,
    own: Vec<Local>,
}

fn at(offset: usize) -> MemArg {
    MemArg { offset: offset as u64, align: 2, target: Default::default(), ordering: None }
}

fn find(list: &[(usize, Local)], wanted: usize) -> Local {
    list.iter().find(|(i, _)| *i == wanted).expect("prepared before the loop").1
}

fn write_block(block: &Block, code: &Code, tells: bool) -> Function {
    let needs = Needs::of(block, code);
    let mut w = Writer { tells, ..Writer::default() };
    let [row, end] = [3, 4].map(|given| {
        let local = w.local(I32);
        w.put().local_get(given).i32_wrap_i64().local_set(local);
        local
    });
    (w.row, w.other_row) = (row, end);
    for (wanted, offset, dt) in [(needs.dt, offset_of!(Ctx, dt), true), (needs.time, offset_of!(Ctx, time), false)] {
        if wanted {
            let local = w.local(F32);
            w.put().local_get(CTX).f32_load(at(offset)).local_set(local);
            *(if dt { &mut w.fixed.dt } else { &mut w.fixed.time }) = local;
        }
    }
    w.fixed.peeks = w.read_all(&needs.peeks, offset_of!(Ctx, peeks), false);
    w.fixed.counts = w.read_all(&needs.counts, offset_of!(Ctx, counts), false);
    w.fixed.keys = w.read_all(&needs.keys, offset_of!(Ctx, keys), true);
    if block.wide {
        // Wide blocks never change shared values, so reading them once is enough.
        w.fixed.shared = w.read_all(&needs.shared, offset_of!(Ctx, shared), false);
    }
    w.me = w.starts(&needs.mine, 1);
    w.other = w.starts(&needs.others, 2);
    if block.kind.is_none() || matches!(block.happens, Happens::Touch(_)) {
        w.one_row(block, code);
    } else {
        if block.wide {
            w.rows(block, code, end, true);
        }
        w.rows(block, code, end, false);
    }
    w.put().end();
    let mut done = Function::new(w.locals.iter().map(|t| (1, *t)));
    done.raw(w.code);
    done
}

impl Writer {
    fn put(&mut self) -> InstructionSink<'_> {
        InstructionSink::new(&mut self.code)
    }

    fn local(&mut self, t: ValType) -> Local {
        self.locals.push(t);
        (TAKES.len() + self.locals.len() - 1) as Local
    }

    /// A number, or 4 of them.
    fn number_type(&self) -> ValType {
        if self.wide { V128 } else { F32 }
    }

    /// Takes the number from the stack.
    fn keep(&mut self) -> Local {
        let local = self.local(self.number_type());
        self.put().local_set(local);
        local
    }

    fn get(&mut self, local: Local) {
        self.put().local_get(local);
    }

    /// Single values that the `Ctx` points to.
    fn read_all(&mut self, wanted: &[usize], offset: usize, bytes: bool) -> Vec<(usize, Local)> {
        let one = |i: &usize| {
            let local = self.local(if bytes { I32 } else { F32 });
            let mut put = self.put();
            put.local_get(CTX).i32_load(at(offset));
            if bytes {
                put.i32_load8_u(MemArg { align: 0, ..at(*i) });
            } else {
                put.f32_load(at(i * 4));
            }
            put.local_set(local);
            (*i, local)
        };
        wanted.iter().map(one).collect()
    }

    /// Where columns start.
    fn starts(&mut self, wanted: &[usize], table: Local) -> Vec<(usize, Local)> {
        let one = |c: &usize| {
            let local = self.local(I32);
            self.put().local_get(table).i32_load(at(c * 4)).local_set(local);
            (*c, local)
        };
        wanted.iter().map(one).collect()
    }

    /// A loop over rows, 4 at a time when `wide`. Afterwards `self.row` is the first one left over.
    fn rows(&mut self, block: &Block, code: &Code, end: Local, wide: bool) {
        let (row, step) = (self.row, if wide { 4 } else { 1 });
        self.put().block(BlockType::Empty).loop_(BlockType::Empty);
        self.put().local_get(row).local_get(end).i32_const(step - 1).i32_sub().i32_ge_s().br_if(1);
        self.wide = wide;
        self.one_row(block, code);
        self.put().local_get(row).i32_const(step).i32_add().local_set(row).br(0).end().end();
    }

    fn spread(&mut self) {
        if self.wide {
            self.put().f32x4_splat();
        }
    }

    fn constant(&mut self, n: f32) {
        self.put().f32_const(n.into());
        self.spread();
    }

    fn address(&mut self, start: Local, row: Local) {
        self.put().local_get(start).local_get(row).i32_const(2).i32_shl().i32_add();
    }

    fn one_row(&mut self, block: &Block, code: &Code) {
        let t = self.number_type();
        self.mask = None;
        self.mine.clear();
        for (column, start) in self.me.clone() {
            self.address(start, self.row);
            let wide = self.wide;
            let mut put = self.put();
            if wide { put.v128_load(at(0)) } else { put.f32_load(at(0)) };
            let local = self.keep();
            self.mine.push((column, local));
        }
        self.own = (0..code.locals).map(|_| self.local(t)).collect();
        for i in 0..self.own.len() {
            self.constant(0.0);
            let local = self.own[i];
            self.put().local_set(local);
        }
        self.lines(&code.lines);
        for column in &block.changes_me {
            self.address(find(&self.me, *column), self.row);
            self.get(find(&self.mine, *column));
            let wide = self.wide;
            let mut put = self.put();
            if wide { put.v128_store(at(0)) } else { put.f32_store(at(0)) };
        }
    }

    /// Takes yes, no and the check from the stack, and leaves one of the first two.
    fn choose(&mut self) {
        let wide = self.wide;
        let mut put = self.put();
        if wide { put.v128_bitselect() } else { put.select() };
    }

    /// Changes a local to what is on the stack, but only for the berries that are inside the
    /// current `if`.
    fn set(&mut self, local: Local) {
        if let Some(mask) = self.mask {
            self.put().local_get(local).local_get(mask).v128_bitselect();
        }
        self.put().local_set(local);
    }

    /// Reads a part of what is known about a list.
    fn seen(&mut self, list: usize, part: usize) {
        self.put().local_get(CTX).i32_load(at(offset_of!(Ctx, lists))).i32_load(at(list * size_of::<Seen>() + part));
    }

    /// Takes a number from the stack. Gives back a place counted from 0, and if the list has it.
    /// When it does not, the place is 0.
    fn place(&mut self, list: usize) -> (Local, Local) {
        let (long, place, there) = (self.local(I64), self.local(I32), self.local(I32));
        self.put().i64_trunc_sat_f32_s().i64_const(1).i64_sub().local_tee(long);
        self.seen(list, offset_of!(Seen, count));
        self.put().i64_extend_i32_u().i64_lt_u().local_set(there);
        self.put().local_get(long).i32_wrap_i64().i32_const(0).local_get(there).select().local_set(place);
        (place, there)
    }

    /// Takes a number from the stack and leaves what stands there in the list, or 0.
    fn item(&mut self, list: usize) {
        let (place, there) = self.place(list);
        self.seen(list, offset_of!(Seen, start));
        // The first place can always be read, even if the list is empty.
        self.put().local_get(place).i32_const(2).i32_shl().i32_add().f32_load(at(0));
        self.put().f32_const(0.0.into()).local_get(there).select();
    }

    fn call(&mut self, what: Ask) {
        self.put().call(what as u32);
    }

    /// The `Ctx` and a number, which nearly every function wants first.
    fn begin(&mut self, number: i32) {
        self.put().local_get(CTX).i32_const(number);
    }

    fn row_of(&mut self, other: bool) {
        let row = if other { self.other_row } else { self.row };
        self.put().local_get(row).i64_extend_i32_u();
    }

    fn lines(&mut self, lines: &[Do]) {
        lines.iter().for_each(|line| self.line(line));
    }

    fn tell(&mut self, other: bool, column: usize, old: Local, new: Local) {
        self.begin(other as i32);
        self.put().i32_const(column as i32);
        self.row_of(other);
        self.put().local_get(old).local_get(new);
        self.call(Ask::Told);
    }

    fn line(&mut self, line: &Do) {
        match line {
            Do::Here(at) if self.tells => {
                self.begin(at.file as i32);
                self.put().i32_const(at.line as i32);
                self.call(Ask::Here);
            }
            Do::Here(_) => {}
            Do::Local(i, n) => {
                self.num(n);
                self.set(self.own[*i]);
            }
            Do::Me(c, n) => {
                self.num(n);
                let local = find(&self.mine, *c);
                if self.tells {
                    let new = self.keep();
                    self.tell(false, *c, local, new);
                    self.get(new);
                }
                self.set(local);
            }
            Do::Other(c, n) => {
                self.num(n);
                let new = self.keep();
                let start = find(&self.other, *c);
                if self.tells {
                    self.address(start, self.other_row);
                    self.put().f32_load(at(0));
                    let old = self.keep();
                    self.tell(true, *c, old, new);
                }
                self.address(start, self.other_row);
                self.put().local_get(new).f32_store(at(0));
            }
            Do::Shared(i, n) => {
                self.num(n);
                let new = self.keep();
                self.put().local_get(CTX).i32_load(at(offset_of!(Ctx, shared))).local_get(new).f32_store(at(i * 4));
            }
            Do::Item(list, place, n) => {
                self.num(place);
                let number = self.keep();
                self.num(n);
                let value = self.keep();
                self.get(number);
                let (place, there) = self.place(*list);
                self.seen(*list, offset_of!(Seen, start));
                self.put().local_get(place).i32_const(2).i32_shl().i32_add();
                self.put().local_get(CTX).i32_const(offset_of!(Ctx, nowhere) as i32).i32_add();
                self.put().local_get(there).select().local_get(value).f32_store(at(0));
            }
            Do::List(what, values) => {
                self.found(Ask::Find, *what as i32, values);
                self.put().drop();
            }
            Do::If(check, yes, no) if self.wide => {
                self.yes(check);
                let check = self.keep();
                let outside = self.mask;
                self.mask = Some(check);
                if let Some(outside) = outside {
                    self.put().local_get(outside).local_get(check).v128_and();
                    self.mask = Some(self.keep());
                }
                self.lines(yes);
                if !no.is_empty() {
                    match outside {
                        Some(outside) => self.put().local_get(outside).local_get(check).v128_andnot(),
                        None => self.put().local_get(check).v128_not(),
                    };
                    self.mask = Some(self.keep());
                    self.lines(no);
                }
                self.mask = outside;
            }
            Do::If(check, yes, no) => {
                self.yes(check);
                self.put().if_(BlockType::Empty);
                self.lines(yes);
                if !no.is_empty() {
                    self.put().else_();
                    self.lines(no);
                }
                self.put().end();
            }
            Do::Repeat(times, lines) => {
                self.num(times);
                let times = self.keep();
                let done = self.local(F32);
                self.put().f32_const(0.0.into()).local_set(done);
                self.put().block(BlockType::Empty).loop_(BlockType::Empty);
                self.put().local_get(done).local_get(times).f32_lt().i32_eqz().br_if(1);
                self.lines(lines);
                self.put().local_get(done).f32_const(1.0.into()).f32_add().local_set(done).br(0).end().end();
            }
            Do::Make(kind, set) => {
                // Work out all values first: they may still use the old berry.
                let values = set.iter().map(|(c, n)| {
                    self.num(n);
                    (*c, self.keep())
                });
                let values: Vec<_> = values.collect();
                self.begin(*kind as i32);
                self.call(Ask::Make);
                let place = self.local(I32);
                self.put().local_set(place);
                for (column, value) in values {
                    self.put().local_get(place).local_get(value).f32_store(at(column * 4));
                }
            }
            Do::Crowd(i) => {
                self.begin(*i as i32);
                self.row_of(false);
                self.row_of(true);
                self.call(Ask::Crowd);
            }
            Do::Map(map, x, y) => {
                self.begin(*map as i32);
                self.num(x);
                self.num(y);
                self.call(Ask::Map);
            }
            Do::Tie(tie, numbers) => {
                self.begin(*tie as i32);
                self.row_of(false);
                self.row_of(true);
                numbers.iter().for_each(|n| self.num(n));
                self.call(Ask::Tie);
            }
            Do::RemoveMe if self.wide => {
                let bits = self.local(I32);
                match self.mask {
                    Some(mask) => self.put().local_get(mask).i32x4_bitmask(),
                    None => self.put().i32_const(15),
                };
                // Nearly always nobody is removed, so skip the call then.
                self.put().local_tee(bits).if_(BlockType::Empty).local_get(CTX);
                self.row_of(false);
                self.get(bits);
                self.call(Ask::RemoveFour);
                self.put().end();
            }
            Do::RemoveMe | Do::RemoveOther => {
                let other = matches!(line, Do::RemoveOther);
                self.begin(other as i32);
                self.row_of(other);
                self.call(Ask::Remove);
            }
            Do::RemoveAll(kind) => {
                self.begin(*kind as i32);
                self.call(Ask::RemoveAll);
            }
            Do::Go(go) => {
                self.begin(match go {
                    Go::Level(i) => *i as i32,
                    Go::Next => -1,
                    Go::Again => -2,
                    Go::Game => -3,
                });
                self.call(Ask::Go);
            }
            Do::Music(song, volume) => {
                self.begin(*song as i32);
                self.num(volume);
                self.call(Ask::Music);
            }
            Do::StopMusic => {
                self.begin(NO_SONG as i32);
                self.constant(0.0);
                self.call(Ask::Music);
            }
            Do::Play(sound, volume, pitch, from) => {
                self.begin(*sound as i32);
                [volume, pitch, &from[0], &from[1]].into_iter().for_each(|n| self.num(n));
                self.call(Ask::Play);
            }
            Do::Ask(what, values) => {
                self.give(values);
                self.begin(*what as i32);
                self.call(Ask::Ask);
            }
            Do::Show(text, values) => {
                self.give(values);
                self.begin(*text as i32);
                self.call(Ask::Show);
            }
            Do::Write(text, values) => {
                self.give(values);
                self.begin(*text as i32);
                self.row_of(false);
                self.call(Ask::Write);
            }
        }
    }

    /// Gives some values to the host. All are worked out first, because that can need the host too.
    fn give(&mut self, values: &[Num]) {
        let one = |n| {
            self.num(n);
            self.keep()
        };
        let values: Vec<_> = values.iter().map(one).collect();
        for value in values {
            self.put().local_get(CTX).local_get(value);
            self.call(Ask::Value);
        }
    }

    fn found(&mut self, from: Ask, what: i32, values: &[Num]) {
        self.give(values);
        self.begin(what);
        self.call(from);
    }

    /// Leaves 0 or 1, or for each of 4 berries only zeros or only ones.
    fn yes(&mut self, y: &Yes) {
        match y {
            Yes::Compare(op, a, b) => {
                self.num(a);
                self.num(b);
                self.compare(*op);
            }
            Yes::And(a, b) | Yes::Or(a, b) => {
                self.yes(a);
                self.yes(b);
                match (self.wide, y) {
                    (true, Yes::And(..)) => self.put().v128_and(),
                    (true, _) => self.put().v128_or(),
                    (false, Yes::And(..)) => self.put().i32_and(),
                    (false, _) => self.put().i32_or(),
                };
            }
            Yes::Not(a) => {
                self.yes(a);
                let wide = self.wide;
                let mut put = self.put();
                if wide { put.v128_not() } else { put.i32_eqz() };
            }
            Yes::Key(k) => {
                let key = find(&self.fixed.keys, *k);
                if self.wide {
                    self.put().i32_const(0).local_get(key).i32_sub().i32x4_splat();
                } else {
                    self.get(key);
                }
            }
        }
    }

    fn compare(&mut self, op: Op) {
        let wide = self.wide;
        let mut put = self.put();
        match (op, wide) {
            (Op::Less, false) => put.f32_lt(),
            (Op::LessEqual, false) => put.f32_le(),
            (Op::More, false) => put.f32_gt(),
            (Op::MoreEqual, false) => put.f32_ge(),
            (Op::Equal, false) => put.f32_eq(),
            (_, false) => put.f32_ne(),
            (Op::Less, true) => put.f32x4_lt(),
            (Op::LessEqual, true) => put.f32x4_le(),
            (Op::More, true) => put.f32x4_gt(),
            (Op::MoreEqual, true) => put.f32x4_ge(),
            (Op::Equal, true) => put.f32x4_eq(),
            (_, true) => put.f32x4_ne(),
        };
    }

    fn num(&mut self, n: &Num) {
        match n {
            Num::Const(n) | Num::Word(n) => self.constant(*n),
            Num::Say(what, values) => self.found(Ask::Say, *what as i32, values),
            Num::Host(what, values) => self.found(Ask::Find, *what as i32, values),
            Num::Long(list) => {
                self.seen(*list, offset_of!(Seen, count));
                self.put().f32_convert_i32_u();
                self.spread();
            }
            Num::Item(list, place) => {
                self.num(place);
                if !self.wide {
                    return self.item(*list);
                }
                // Each of the 4 berries can want another one.
                let numbers = self.keep();
                self.constant(0.0);
                for lane in 0..4 {
                    self.put().local_get(numbers).f32x4_extract_lane(lane);
                    self.item(*list);
                    self.put().f32x4_replace_lane(lane);
                }
            }
            Num::Me(c) => self.get(find(&self.mine, *c)),
            Num::Local(i) => self.get(self.own[*i]),
            Num::Other(c) => {
                self.address(find(&self.other, *c), self.other_row);
                self.put().f32_load(at(0));
            }
            Num::Shared(i) if self.fixed.shared.is_empty() => {
                self.put().local_get(CTX).i32_load(at(offset_of!(Ctx, shared))).f32_load(at(i * 4));
            }
            Num::Shared(i) => self.known(find(&self.fixed.shared, *i)),
            Num::Peek(i) => self.known(find(&self.fixed.peeks, *i)),
            Num::Count(i) => self.known(find(&self.fixed.counts, *i)),
            Num::Dt => self.known(self.fixed.dt),
            Num::Time => self.known(self.fixed.time),
            Num::Random(low, high) => {
                self.num(low);
                let low = self.keep();
                self.num(high);
                let high = self.keep();
                self.get(CTX);
                self.call(Ask::Random);
                self.put().local_get(high).local_get(low).f32_sub().f32_mul().local_get(low).f32_add();
            }
            Num::Op(Op::Rem, a, b) => {
                self.num(a);
                let a = self.keep();
                self.num(b);
                let b = self.keep();
                for local in [a, b, a, b] {
                    self.get(local);
                }
                self.both(Op::Div);
                let wide = self.wide;
                let mut put = self.put();
                if wide { put.f32x4_floor() } else { put.f32_floor() };
                self.both(Op::Mul);
                self.both(Op::Sub);
            }
            Num::Op(op, a, b) => {
                self.num(a);
                self.num(b);
                self.both(*op);
            }
            Num::Min(a, b) | Num::Max(a, b) => {
                let min = matches!(n, Num::Min(..));
                self.num(a);
                let a = self.keep();
                self.num(b);
                if self.wide {
                    // Also the same for something that is not a number.
                    self.get(a);
                    let mut put = self.put();
                    if min { put.f32x4_pmin() } else { put.f32x4_pmax() };
                    return;
                }
                let b = self.keep();
                for local in [a, b, a, b] {
                    self.get(local);
                }
                self.compare(if min { Op::Less } else { Op::More });
                self.choose();
            }
            Num::One(one, a) => {
                self.num(a);
                self.one(*one);
            }
            Num::Ray(ray, ends) => {
                self.begin(*ray as i32);
                self.row_of(false);
                ends.iter().for_each(|n| self.num(n));
                self.call(Ask::Ray);
            }
            Num::Flag(y) => {
                self.constant(1.0);
                self.constant(0.0);
                self.yes(y);
                self.choose();
            }
        }
    }

    /// One of the values that were read before the loop.
    fn known(&mut self, local: Local) {
        self.get(local);
        self.spread();
    }

    fn both(&mut self, op: Op) {
        let wide = self.wide;
        let mut put = self.put();
        match (op, wide) {
            (Op::Add, false) => put.f32_add(),
            (Op::Sub, false) => put.f32_sub(),
            (Op::Mul, false) => put.f32_mul(),
            (_, false) => put.f32_div(),
            (Op::Add, true) => put.f32x4_add(),
            (Op::Sub, true) => put.f32x4_sub(),
            (Op::Mul, true) => put.f32x4_mul(),
            (_, true) => put.f32x4_div(),
        };
    }

    /// The same with a number that never changes on the right.
    fn with(&mut self, op: Op, n: f32) {
        self.constant(n);
        self.both(op);
    }

    fn one(&mut self, one: One) {
        let wide = self.wide;
        match one {
            One::Sin | One::Cos => return self.wave(matches!(one, One::Cos)),
            One::Round => self.with(Op::Add, 0.5),
            One::Sign => {
                let a = self.keep();
                self.constant(1.0);
                self.constant(-1.0);
                self.constant(0.0);
                for op in [Op::Less, Op::More] {
                    self.get(a);
                    self.constant(0.0);
                    self.compare(op);
                    self.choose();
                }
                return;
            }
            _ => {}
        }
        let mut put = self.put();
        match (one, wide) {
            (One::Minus, false) => put.f32_neg(),
            (One::Abs, false) => put.f32_abs(),
            (One::Sqrt, false) => put.f32_sqrt(),
            (One::Ceil, false) => put.f32_ceil(),
            (_, false) => put.f32_floor(),
            (One::Minus, true) => put.f32x4_neg(),
            (One::Abs, true) => put.f32x4_abs(),
            (One::Sqrt, true) => put.f32x4_sqrt(),
            (One::Ceil, true) => put.f32x4_ceil(),
            (_, true) => put.f32x4_floor(),
        };
    }

    /// Sine or cosine of an angle in degrees. The steps are explained in `native.rs`.
    fn wave(&mut self, cos: bool) {
        let degrees = self.keep();
        self.get(degrees);
        self.with(Op::Div, 180.0);
        if cos {
            self.with(Op::Sub, 0.5);
        }
        let wide = self.wide;
        let mut put = self.put();
        if wide { put.f32x4_nearest() } else { put.f32_nearest() };
        let turns = self.keep();
        self.get(degrees);
        self.get(turns);
        if cos {
            self.with(Op::Add, 0.5);
        }
        self.with(Op::Mul, 180.0);
        self.both(Op::Sub);
        self.with(Op::Mul, std::f32::consts::PI / 180.0);
        let r = self.keep();
        self.get(r);
        self.get(r);
        self.both(Op::Mul);
        let square = self.keep();
        self.constant(-2.388_985_9e-8);
        for part in [2.752_556_2e-6, -1.984_087_4e-4, 8.333_331e-3, -1.666_666_6e-1] {
            self.get(square);
            self.both(Op::Mul);
            self.with(Op::Add, part);
        }
        // Adding the small part last keeps the rounding error smallest.
        self.get(square);
        self.both(Op::Mul);
        self.get(r);
        self.both(Op::Mul);
        let small = self.keep();
        self.get(r);
        self.get(small);
        self.both(Op::Add);
        let wave = self.keep();
        self.get(wave);
        self.one(One::Minus);
        self.get(wave);
        self.get(turns);
        self.with(Op::Mul, 0.5);
        let pairs = self.keep();
        self.get(pairs);
        self.get(pairs);
        self.one(One::Floor);
        self.compare(if cos { Op::Equal } else { Op::NotEqual });
        self.choose();
    }
}
