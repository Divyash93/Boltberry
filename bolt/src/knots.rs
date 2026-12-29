//! What scripts want to know or do about more than their own berry: what a line hits, and which
//! berries are tied to each other.

use crate::world::{parts_of, shape_of};
use boltberry::{Berries, Berry, KindId, Rays, Tie, Vec2, X, Y};
use boltberry_script::{Block, Program, Ray, To, Tying, Wish};

/// Answers every `ray( )` of a script.
pub struct Eyes {
    /// For each `ray( )` the kinds it looks for.
    lists: Vec<Vec<usize>>,
    /// For each kind. None if no script looks for it.
    kinds: Vec<Option<Rays>>,
    /// The kind of the berry that looks right now. It does not see itself.
    me: Option<usize>,
}

impl Clone for Eyes {
    /// A copy looks at everything again.
    fn clone(&self) -> Self {
        let kinds = self.kinds.iter().map(|k| k.as_ref().map(Rays::fresh)).collect();
        Self { lists: self.lists.clone(), kinds, me: self.me }
    }
}

impl Eyes {
    /// None if no script uses `ray( )`.
    pub fn new(program: &Program, kinds: &[KindId]) -> Option<Box<Self>> {
        let wanted = |i: usize| program.rays.iter().any(|l| l.contains(&i));
        let one = |(i, k): (usize, &boltberry_script::KindInfo)| {
            wanted(i).then(|| Rays::new(kinds[i], shape_of(k), &parts_of(k), k.stands_turned()))
        };
        let all = program.kinds.iter().enumerate().map(one).collect();
        (!program.rays.is_empty()).then(|| Box::new(Self { lists: program.rays.clone(), kinds: all, me: None }))
    }

    /// Gets ready for one block: looks where everything is that it may ask about.
    pub fn look(&mut self, berries: &Berries, block: &Block) -> Option<Ray> {
        if block.rays.is_empty() {
            return None;
        }
        self.me = block.kind;
        for kind in &block.rays {
            if let Some(rays) = &mut self.kinds[*kind] {
                rays.look(berries);
            }
        }
        Some(Ray { ask: Self::ask, world: (self as *const Self).cast() })
    }

    /// Safe as long as `world` is the one from the last [`Eyes::look`], and that is still there.
    unsafe fn ask(world: *const (), list: usize, row: usize, [x, y, x2, y2]: [f32; 4]) -> f32 {
        let eyes = unsafe { &*world.cast::<Self>() };
        let one = |kind: &usize| {
            let not = (eyes.me == Some(*kind)).then_some(row);
            let rays = eyes.kinds[*kind].as_ref().expect("made for every kind that is asked for");
            rays.cast(Vec2::new(x, y), Vec2::new(x2, y2), not)
        };
        eyes.lists[list].iter().map(one).reduce(f32::min).unwrap_or_else(|| Vec2::new(x2 - x, y2 - y).length())
    }
}

/// Ties berries together like the scripts want it.
#[derive(Default)]
#[derive(Clone)]
pub struct Knots {
    /// The berries that were just made, in their order. The first one is from the time before.
    made: Vec<Option<Berry>>,
}

impl Knots {
    pub fn made(&mut self, berries: &Berries, kind: KindId, row: usize) {
        if self.made.is_empty() {
            self.made.push(None);
        }
        self.made.push(berries.name(kind, row));
    }

    pub fn tie(&mut self, berries: &mut Berries, program: &Program, kinds: &[KindId], wishes: &mut Vec<Wish>) {
        let children: Vec<usize> = wishes.iter().filter(|w| matches!(program.ties[w.tie].how, Tying::Child(_))).map(|w| w.made).collect();
        for wish in wishes.drain(..) {
            let tie = &program.ties[wish.tie];
            let sticks = matches!(tie.how, Tying::Stick | Tying::Child(_));
            let me = tie.me.and_then(|k| berries.name(kinds[k], wish.row));
            let other = tie.other.and_then(|k| berries.name(kinds[k], wish.other_row));
            let Some(to) = &tie.to else {
                if let Some(berry) = if tie.me.is_some() { me } else { other } {
                    if sticks { berries.unstick(berry) } else { berries.untie(berry) }
                }
                continue;
            };
            let made = |i: usize| self.made.get(i).copied().flatten();
            let Some(who) = (if tie.new.is_some() { made(wish.made) } else { me }) else { continue };
            let to = match to {
                To::Me => me,
                To::Other => other,
                To::Last => (0..wish.made).rev().find(|i| !children.contains(i)).and_then(made),
                To::Back(n) => wish.made.checked_sub(*n).and_then(made),
                To::Nearest(all) => nearest(berries, who, all.iter().map(|k| kinds[*k])),
            };
            let Some(to) = to else { continue };
            if sticks {
                berries.stick(who, to, tie.how != Tying::Stick);
                continue;
            }
            let given = |n: f32| n.is_finite().then_some(n);
            let [long, strength, x, y, breaks, thick, r, g, b, low, high] = wish.numbers.map(given);
            let how = match tie.how {
                Tying::Rope => Tie::Rope,
                Tying::Rod => Tie::Rod,
                Tying::Spring => Tie::Spring(strength.unwrap_or(1.0)),
                Tying::Slide => Tie::Slide(long.unwrap_or(0.0)),
                Tying::Hinge | Tying::Weld | Tying::Stick | Tying::Child(_) => Tie::Hinge,
            };
            let mut at = x.zip(y).map(|(x, y)| Vec2::new(x, y));
            if how == Tie::Hinge && at.is_none() {
                at = wheel(berries, program, kinds, who);
            }
            let limit = if tie.how == Tying::Weld { Some([0.0; 2]) } else { low.zip(high).map(|(low, high)| [low, high]) };
            berries.tie(who, to, how, long, at);
            // What holds a berry with a weight of 1 here. Without gravity it is the usual one.
            let one = if program.game.gravity == 0.0 { 900.0 } else { program.game.gravity.abs() };
            let color = r.zip(g).zip(b).map(|((r, g), b)| [r as u8, g as u8, b as u8, 255]);
            let look = color.map(|c| (c, thick.unwrap_or(4.0).clamp(0.0, 1000.0)));
            berries.dress_tie(who, to, how, breaks.map_or(f32::INFINITY, |n| n.max(0.0) * one), look, limit);
        }
        if let Some(last) = (0..self.made.len()).rev().find(|i| !children.contains(i)).map(|i| self.made[i]) {
            self.made.clear();
            self.made.push(last);
        }
    }
}

fn place(berries: &Berries, berry: Berry) -> Option<Vec2> {
    let (table, row) = (berries.table(berry.kind()), berries.row(berry)?);
    Some(Vec2::new(table.column(X)[row], table.column(Y)[row]))
}

/// A wheel turns around its own middle.
fn wheel(berries: &Berries, program: &Program, kinds: &[KindId], berry: Berry) -> Option<Vec2> {
    let kind = &program.kinds[kinds.iter().position(|k| *k == berry.kind())?];
    if kind.half.is_none() && kind.turns { place(berries, berry) } else { None }
}

fn nearest(berries: &Berries, who: Berry, kinds: impl Iterator<Item = KindId>) -> Option<Berry> {
    let from = place(berries, who)?;
    let mut best: Option<(f32, Berry)> = None;
    for kind in kinds {
        let table = berries.table(kind);
        for (row, (x, y)) in table.column(X).iter().zip(table.column(Y)).enumerate() {
            let far = from.distance_squared(Vec2::new(*x, *y));
            if best.is_none_or(|b| far < b.0)
                && let Some(berry) = berries.name(kind, row).filter(|b| *b != who)
            {
                best = Some((far, berry));
            }
        }
    }
    best.map(|b| b.1)
}
