//! Makes machine code for this computer with Cranelift.

use crate::check::{Checked, Code, Do, Num, One, Yes};
use crate::compile::*;
use crate::crowd::host_crowd;
use crate::lists::Seen;
use crate::read::Op;
use crate::{Block, Happens};
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::immediates::Ieee32;
use cranelift_codegen::ir::{AbiParam, FuncRef, InstBuilder, MemFlagsData, Type, Value, types::*};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{FuncId, Linkage, Module, default_libcall_names};
use std::mem::offset_of;

/// The machine code of all blocks.
pub struct Machine {
    pub functions: Vec<Compiled>,
    /// Owns the machine code. Only None while it is being dropped.
    module: Option<JITModule>,
}

impl Drop for Machine {
    fn drop(&mut self) {
        // Safe: the functions are private to the program and never leave it.
        unsafe { self.module.take().unwrap().free_memory() }
    }
}

#[derive(Clone, Copy)]
struct HostIds<T> {
    here: T,
    told: T,
    remove: T,
    remove_four: T,
    remove_all: T,
    make: T,
    crowd: T,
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

pub fn compile(all: &Checked, tells: bool) -> Result<Machine, String> {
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
    builder.symbol("crowd", host_crowd as *const u8);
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
        crowd: import("crowd", &[I32, I64, I64], None)?,
        map: import("map", &[I32, F32, F32], None)?,
        tie: import("tie", &[I32, I64, I64, F32, F32, F32, F32, F32, F32, F32, F32, F32, F32, F32], None)?,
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
        crowd: link(host.crowd),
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

    let Needs { mine, others, peeks, counts, shared, keys, dt, time } = Needs::of(block, code);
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
            Do::Crowd(i) => {
                let which = self.b.ins().iconst(I32, *i as i64);
                self.b.ins().call(self.host.crowd, &[self.ctx, which, self.row, self.other_row]);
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
