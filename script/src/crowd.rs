//! Many `make` in a row with nothing but plain numbers, like the editor writes for each placed berry.
//!
//! Machine code for every one of them takes long to make and runs only once. So they become a list
//! that is read instead. Everything happens in the same order, and with the same functions.

use crate::check::{Code, Do, Num, One};
use crate::compile::{Ctx, host_make, host_tie};

/// With fewer than this, machine code is fine.
const MANY: usize = 8;

enum Step {
    /// The kind, and which of the values it gets.
    Make(u32, std::ops::Range<usize>),
    Tie(u32, [f32; crate::TIE_NUMBERS]),
}

#[derive(Default)]
pub(crate) struct Crowd {
    steps: Vec<Step>,
    /// Column and value.
    values: Vec<(usize, f32)>,
}

fn plain(n: &Num) -> Option<f32> {
    match n {
        Num::Const(n) | Num::Word(n) => Some(*n),
        Num::One(One::Minus, n) => plain(n).map(|n| -n),
        _ => None,
    }
}

impl Crowd {
    /// False if this line needs machine code.
    fn take(&mut self, line: &Do) -> bool {
        match line {
            Do::Here(_) => {}
            Do::Make(kind, set) => {
                let Some(new) = set.iter().map(|(column, n)| Some((*column, plain(n)?))).collect::<Option<Vec<_>>>() else { return false };
                let from = self.values.len();
                self.values.extend(new);
                self.steps.push(Step::Make(*kind as u32, from..self.values.len()));
            }
            Do::Tie(tie, numbers) => {
                let mut all = [0.0; crate::TIE_NUMBERS];
                for (to, n) in all.iter_mut().zip(numbers) {
                    let Some(n) = plain(n) else { return false };
                    *to = n;
                }
                self.steps.push(Step::Tie(*tie as u32, all));
            }
            _ => return false,
        }
        true
    }
}

/// Puts [`Do::Crowd`] in the place of long rows of them. Only for code that does not say in which line it is.
pub(crate) fn gather(all: &mut [Code]) -> Vec<Crowd> {
    let mut crowds = Vec::new();
    all.iter_mut().for_each(|code| gather_lines(&mut code.lines, &mut crowds));
    crowds
}

fn gather_lines(lines: &mut Vec<Do>, crowds: &mut Vec<Crowd>) {
    if lines.len() < MANY && !lines.iter().any(|l| matches!(l, Do::If(..) | Do::Repeat(..))) {
        return;
    }
    let (mut new, mut waiting, mut now) = (Vec::new(), Vec::new(), Crowd::default());
    let mut end = |new: &mut Vec<Do>, waiting: &mut Vec<Do>, now: &mut Crowd| {
        let now = std::mem::take(now);
        if now.steps.len() >= MANY {
            waiting.clear();
            new.push(Do::Crowd(crowds.len()));
            crowds.push(now);
        } else {
            new.append(waiting);
        }
    };
    for line in lines.drain(..) {
        if now.take(&line) {
            waiting.push(line);
        } else {
            end(&mut new, &mut waiting, &mut now);
            new.push(line);
        }
    }
    end(&mut new, &mut waiting, &mut now);
    *lines = new;
    for line in lines {
        match line {
            Do::If(_, yes, no) => {
                gather_lines(yes, crowds);
                gather_lines(no, crowds);
            }
            Do::Repeat(_, lines) => gather_lines(lines, crowds),
            _ => {}
        }
    }
}

pub(crate) unsafe extern "C" fn host_crowd(ctx: *mut Ctx, which: u32, row: u64, other: u64) {
    // Safe: the program that runs now has this one, and it never changes.
    let crowd = unsafe { &*(*ctx).crowds.add(which as usize) };
    for step in &crowd.steps {
        match step {
            Step::Make(kind, values) => {
                let place = unsafe { host_make(ctx, *kind) };
                for (column, value) in &crowd.values[values.clone()] {
                    unsafe { *place.add(*column) = *value };
                }
            }
            Step::Tie(tie, [long, strength, x, y, breaks, thick, r, g, b, from, to]) => unsafe {
                host_tie(ctx, *tie, row, other, *long, *strength, *x, *y, *breaks, *thick, *r, *g, *b, *from, *to);
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Ctx, Program};

    /// Runs all of `start` and tells what was asked for.
    fn made(text: &str, tells: bool) -> (Vec<(usize, usize)>, Vec<u32>, String, usize) {
        let program = Program::new(&[text]).unwrap_or_else(|e| panic!("{}: {}", e.at.line, e.message));
        let mut ctx = Ctx::new(&program, 7);
        assert!(!tells || program.can_tell());
        ctx.host.tells = tells;
        // Safe: the game itself has no columns.
        unsafe { program.run(0, &mut ctx, &[], &[], 0, 0) };
        let host = &ctx.host;
        (host.made.iter().map(|m| (m.kind, m.at)).collect(), host.made_values.iter().map(|v| v.to_bits()).collect(), format!("{:?}", host.ties), program.crowds.len())
    }

    #[test]
    fn many_in_a_row_are_made_like_one_after_the_other() {
        let mut text = "game\n  score = 3\n  start\n".to_string();
        for i in 0..40 {
            text += &format!("    make Coin at {i}, -{i}.5\n      worth = {}\n      name = \"n{i}\"\n      make Hat at -1, {i}\n        make Hat\n", i % 3);
            text += match i {
                9 => "    make Hat at score, random(0, 9)\n",
                20 => "    score += 1\n    repeat 3\n      make Hat at 1, 1\n",
                30 => "    if score > 2\n      make Coin at score, 2\n",
                _ => "",
            };
        }
        text += "berry Coin\n  worth = 1\n  name = \"x\"\nberry Hat\n  y = 4\n";
        // Code that tells its lines has no crowds, so it is the old way.
        let (new, old) = (made(&text, false), made(&text, true));
        assert_eq!((new.0.len(), new.3), (40 * 3 + 1 + 3 + 1, 4));
        assert!(new.0 == old.0 && new.1 == old.1 && new.2 == old.2);
    }
}
