//! Finds out why a berry is as it is: which line of the script, or which part of the engine,
//! changed each of its values last, and who removed the berries that are gone.
//!
//! Nothing is written down while a game runs. When somebody asks, the last seconds are played
//! again from a copy, with machine code that says what it does. The same things happen again to
//! the last bit, so the answer is about what really happened.

use boltberry::{Berries, Berry, KindId, Vec2, X, Y};
use boltberry_script::{At, Ctx, KindInfo};

/// More removed berries than this are not remembered.
const MOST_GONE: usize = 1000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cause {
    Line(At),
    /// It glides, and the line that said so.
    Glide(Option<At>),
    Physics,
    Chase,
    Menu,
    /// It keeps its distance to the edge of a screen that has another size now.
    Corner,
    /// The next picture, and what belongs to it.
    Looks,
    /// The berry that it sticks to took it along, or is gone.
    Parent,
    /// Another level began.
    Level,
    /// It was too far away in an endless world.
    Far,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    /// The frame in which it happened.
    pub frame: u64,
    pub column: usize,
    pub old: f32,
    pub new: f32,
    pub cause: Cause,
}

/// A berry that was removed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gone {
    pub frame: u64,
    pub kind: usize,
    pub place: Vec2,
    pub cause: Cause,
}

/// What a world writes down while it is played again.
#[derive(Clone, Default)]
pub struct Watch {
    pub berry: Option<Berry>,
    pub frame: u64,
    /// For every column: all changes in the last frame that changed it.
    pub last: Vec<Vec<Change>>,
    /// For every column: the last change by a line, when the engine changed it again after that.
    pub lines: Vec<Option<Change>>,
    /// In which frame it was made, and by which line.
    pub made: Option<(u64, At)>,
    pub gone: Vec<Gone>,
    values: Vec<f32>,
}

impl Watch {
    pub fn new(berry: Option<Berry>) -> Self {
        Self { berry, ..Self::default() }
    }

    /// The row of the berry, if it is there.
    fn row(&self, berries: &Berries) -> Option<usize> {
        let berry = self.berry?;
        // A name that is not given yet can look like one that is used.
        berries.row(berry).filter(|row| berries.name(berry.kind(), *row) == Some(berry))
    }

    fn values(&self, berries: &Berries) -> Option<Vec<f32>> {
        let (row, table) = (self.row(berries)?, berries.table(self.berry?.kind()));
        Some((0..table.width()).map(|c| table.column(c)[row]).collect())
    }

    /// Call this before the first frame.
    pub fn begin(&mut self, berries: &Berries) {
        self.values = self.values(berries).unwrap_or_default();
    }

    /// Tells the script which rows it should talk about.
    pub fn ask(&self, berries: &Berries, ctx: &mut Ctx, me: Option<KindId>, other: Option<KindId>) {
        let row = self.row(berries);
        let kind = self.berry.map(|b| b.kind());
        ctx.host.asks = [me, other].map(|k| row.filter(|_| k.is_some() && k == kind));
    }

    /// Takes over what the script told.
    pub fn hear(&mut self, ctx: &mut Ctx) {
        for told in ctx.host.told.drain(..) {
            self.note(told.column, told.old, told.new, Cause::Line(told.at));
        }
    }

    /// Everything that is different now was done by this.
    pub fn look(&mut self, berries: &Berries, cause: Cause) {
        let Some(now) = self.values(berries) else { return };
        if self.values.len() != now.len() {
            self.values = now;
            return;
        }
        for (column, new) in now.into_iter().enumerate() {
            let old = self.values[column];
            if old.to_bits() != new.to_bits() {
                self.note(column, old, new, cause);
            }
        }
    }

    fn note(&mut self, column: usize, old: f32, new: f32, cause: Cause) {
        let frame = self.frame;
        if self.last.len() <= column {
            self.last.resize(column + 1, Vec::new());
            self.lines.resize(column + 1, None);
        }
        if let Cause::Line(_) = cause {
            self.lines[column] = Some(Change { frame, column, old, new, cause });
        }
        let list = &mut self.last[column];
        if list.last().is_some_and(|c| c.frame != frame) {
            list.clear();
        }
        match list.last_mut() {
            // A line that is repeated.
            Some(last) if last.cause == cause => last.new = new,
            _ => list.push(Change { frame, column, old, new, cause }),
        }
        if let Some(value) = self.values.get_mut(column) {
            *value = new;
        }
    }

    /// A new berry is in this row.
    pub fn made(&mut self, berries: &Berries, kind: KindId, row: usize, by: At) {
        if self.berry.is_some_and(|b| b.kind() == kind && berries.name(kind, row) == Some(b)) {
            self.made = Some((self.frame, by));
            self.begin(berries);
        }
    }

    /// The berry in this row was just removed.
    pub fn removed(&mut self, berries: &Berries, kinds: &[KindId], kind: usize, row: usize, cause: Cause) {
        let table = berries.table(kinds[kind]);
        if self.gone.len() < MOST_GONE {
            let place = Vec2::new(table.column(X)[row], table.column(Y)[row]);
            self.gone.push(Gone { frame: self.frame, kind, place, cause });
        }
    }

    /// Adds what an earlier part of the game says.
    pub fn add_older(&mut self, old: Watch) {
        if self.last.len() < old.last.len() {
            self.last.resize(old.last.len(), Vec::new());
            self.lines.resize(old.last.len(), None);
        }
        for (new, old) in self.lines.iter_mut().zip(old.lines) {
            *new = new.or(old);
        }
        for (new, old) in self.last.iter_mut().zip(old.last) {
            if new.is_empty() {
                *new = old;
            }
        }
        self.made = self.made.or(old.made);
        self.gone.splice(0..0, old.gone);
    }

    /// Says for every glide which line began it.
    pub fn find_glides(&mut self, info: &KindInfo) {
        for (column, goal) in &info.glides {
            let begun = self.last.get(*goal).into_iter().flatten().rev().find_map(|c| match c.cause {
                Cause::Line(at) => Some(at),
                _ => None,
            });
            for change in self.last.get_mut(*column).into_iter().flatten() {
                if change.cause == Cause::Glide(None) {
                    change.cause = Cause::Glide(begun);
                }
            }
        }
    }

    /// Is there nothing left to find for the values that people know?
    pub fn is_done(&self, info: &KindInfo) -> bool {
        let known = |i: usize| self.last.get(i).is_some_and(|l| !l.is_empty()) && self.lines[i].is_some();
        self.made.is_some() || info.columns.iter().enumerate().all(|(i, c)| c.0.contains(' ') || known(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::World;
    use boltberry_script::Program;

    const SCRIPT: &str = "\
game
  gravity 900
  start
    make Floor at 0, -100
    make Player at 0, 0
    make Coin at 30, -70
    make Door at 200, 0
berry Player
  picture square
  size 20 20
  physics
  speed = 50
  every frame
    vx = speed
    if time > 0.5
      speed = 80
berry Floor
  picture square
  size 900 40
  solid
berry Coin
  size 20
  every frame
    angle += 90 * dt
  touch Player
    other.speed = 10
    remove me
berry Door
  every 0.25 seconds
    glide y to y + 40 in 0.1 seconds
";

    /// The state after each frame, as bits.
    fn play(frames: u64, tells: bool) -> (Vec<Vec<u32>>, World, Berries) {
        let program = Program::new(&[SCRIPT]).unwrap_or_else(|e| panic!("{e:?}"));
        assert!(program.can_tell());
        let mut berries = Berries::default();
        let mut world = World::new(program, &mut berries, &Default::default(), 5);
        if tells {
            let player = berries.name(world.kinds()[0], 0);
            assert!(player.is_none());
            world.watch(Some(Watch::new(None)));
        }
        let mut all = Vec::new();
        for n in 0..frames {
            step(&mut world, &mut berries, n);
            let tables = world.kinds().iter().map(|k| berries.table(*k));
            all.push(tables.flat_map(|t| (0..t.width()).flat_map(|c| t.column(c).iter().map(|v| v.to_bits()))).collect());
        }
        (all, world, berries)
    }

    fn step(world: &mut World, berries: &mut Berries, n: u64) {
        berries.tidy();
        world.next_watched(n);
        world.step(berries, 1.0 / 60.0);
    }

    #[test]
    fn telling_changes_nothing() {
        assert!(play(120, false).0 == play(120, true).0);
    }

    #[test]
    fn every_change_has_its_line() {
        let (_, mut world, mut berries) = play(1, false);
        let program = world.program().clone();
        let words = |cause: Cause| match cause {
            Cause::Line(at) | Cause::Glide(Some(at)) => program.line(at).to_string(),
            other => format!("{other:?}"),
        };
        let mut watch = |berries: &mut Berries, name: &str, from: u64, to: u64| {
            let kind = program.kinds.iter().position(|k| k.name == name).unwrap();
            let mut watch = Watch::new(berries.name(world.kinds()[kind], 0));
            watch.begin(berries);
            world.watch(Some(watch));
            (from..to).for_each(|n| step(&mut world, berries, n));
            let mut watch = world.watch(None).unwrap();
            watch.find_glides(&program.kinds[kind]);
            let last = |column: &str| -> Vec<(u64, String)> {
                let i = program.kinds[kind].columns.iter().position(|c| c.0 == column).unwrap();
                watch.last.get(i).into_iter().flatten().map(|c| (c.frame, words(c.cause))).collect()
            };
            (["x", "y", "vx", "vy", "speed", "angle"].map(|c| if program.kinds[kind].columns.iter().any(|k| k.0 == c) { last(c) } else { vec![] }), watch)
        };
        // The player falls, and the line sets its speed.
        let ([x, y, vx, vy, speed, _], _) = watch(&mut berries, "Player", 1, 10);
        assert_eq!((x, y), (vec![(9, "Physics".into())], vec![(9, "Physics".into())]));
        assert_eq!((vy, speed), (vec![(9, "Physics".into())], vec![]));
        assert!(vx.iter().all(|c| c.1 == "vx = speed" || c.1 == "Physics"), "{vx:?}");
        // The coin turns, until the player takes it.
        let ([x, .., angle], gone) = watch(&mut berries, "Coin", 10, 60);
        assert_eq!(x, vec![]);
        assert_eq!(angle.last().unwrap().1, "angle += 90 * dt");
        assert_eq!(gone.gone.len(), 1);
        assert_eq!((words(gone.gone[0].cause).as_str(), gone.gone[0].place), ("remove me", Vec2::new(30.0, -70.0)));
        // After half a second another line sets the speed.
        let ([_, y, ..], _) = watch(&mut berries, "Door", 60, 80);
        assert_eq!(y.last().unwrap().1, "glide y to y + 40 in 0.1 seconds");
        let ([.., speed, _], _) = watch(&mut berries, "Player", 80, 90);
        assert_eq!(speed, vec![]);
    }

    #[test]
    fn a_berry_knows_who_made_it() {
        let (_, world, berries) = play(1, false);
        let kinds = world.kinds().to_vec();
        let coin = berries.name(kinds[2], 0);
        let program = Program::new(&[SCRIPT]).unwrap();
        assert!(program.can_tell());
        let mut berries = Berries::default();
        let mut world = World::new(program, &mut berries, &Default::default(), 5);
        let mut watch = Watch::new(coin);
        watch.begin(&berries);
        world.watch(Some(watch));
        step(&mut world, &mut berries, 0);
        let (frame, by) = world.watch(None).unwrap().made.unwrap();
        assert_eq!((frame, world.program().line(by)), (0, "make Coin at 30, -70"));
    }
}
