//! The memory of a game that is being tried in the editor. The time can go back in it.
//!
//! Every frame only writes down what came from outside: the keys, the mouse and how much time
//! passed. Two times each second there is a copy of the whole game. To get to any moment, the copy
//! before it is put back and the frames after it are played again with the same keys. Nothing in
//! the engine is left to chance, so the same things happen again, to the last bit.

use crate::play::Version;
use crate::show::Show;
use crate::touch::Touched;
use crate::world::{Typed, World};
use boltberry::{Berries, Effects, Moment, Vec2};
use boltberry_script::KEYS;
use std::collections::VecDeque;
use std::rc::Rc;
use web_time::Instant;

/// How many seconds are kept.
const LONGEST: f32 = 60.0;
/// How many bytes all copies together may have.
const MOST: usize = 200 << 20;
/// Frames from one copy to the next.
const EVERY: u64 = 30;

/// Everything that comes into a game from outside in one frame.
#[derive(Clone)]
pub struct Input {
    pub dt: f32,
    pub keys: [u8; KEYS.len() * 2],
    /// The sticks and triggers of a gamepad.
    pub pad: [f32; 6],
    pub window: Vec2,
    pub mouse: Vec2,
    /// What fingers do on the buttons of the screen. Their keys are also in `keys`.
    pub touched: Touched,
    pub wheel: f32,
    /// Kinds whose video was over. Videos do not run along when the time goes back.
    pub ended: Vec<usize>,
    /// What was written into a field.
    pub typed: Vec<Typed>,
}

/// The whole game before one frame.
pub struct Copy {
    pub at: u64,
    pub version: Rc<Version>,
    /// The script was changed here, so nobody can come to this moment from the frame before.
    pub changed: bool,
    pub berries: Moment,
    pub world: World,
    pub show: Show,
    pub effects: Effects,
    pub videos: Vec<f64>,
    bytes: usize,
}

impl Copy {
    fn full(&self, old: Option<&Copy>) -> usize {
        self.berries.weight(old.map(|o| &o.berries)) + self.world.weight() + self.effects.weight()
    }
}

/// What was recorded. Frames are counted from the start of the game.
#[derive(Default)]
pub struct Tape {
    frames: VecDeque<(Input, Vec2)>,
    copies: VecDeque<Copy>,
    first: u64,
    /// The next frame to play.
    pub at: u64,
    /// The berry that is followed in [`Tape::path`]: how its kind is called.
    pub hero: Option<String>,
    /// Where it went before the last change, and in which frame that began.
    pub before: (u64, Vec<Vec2>),
    bytes: usize,
    seconds: f32,
    /// How many frames until the next copy. More if copies take long.
    gap: u64,
}

impl Tape {
    pub fn new(hero: Option<String>) -> Self {
        Self { hero, ..Self::default() }
    }

    pub fn first(&self) -> u64 {
        self.first
    }

    /// The frame after the last one that was played.
    pub fn end(&self) -> u64 {
        self.first + self.frames.len() as u64
    }

    pub fn input(&self, at: u64) -> Option<&Input> {
        Some(&self.frames.get(at.checked_sub(self.first)? as usize)?.0)
    }

    /// Seconds between two frames.
    pub fn seconds(&self, from: u64, to: u64) -> f32 {
        let place = |at: u64| at.clamp(self.first, self.end()) - self.first;
        self.frames.range(place(from) as usize..place(to).max(place(from)) as usize).map(|f| f.0.dt).sum()
    }

    /// Where the followed berry was after each frame. Not a number where that is not known.
    pub fn path(&self) -> impl Iterator<Item = Vec2> {
        self.frames.iter().map(|f| f.1)
    }

    pub fn set_place(&mut self, at: u64, place: Vec2) {
        if let Some(frame) = at.checked_sub(self.first).and_then(|i| self.frames.get_mut(i as usize)) {
            frame.1 = place;
        }
    }

    /// Writes down a frame that was just played for the first time.
    pub fn push(&mut self, input: Input, place: Vec2) {
        self.seconds += input.dt;
        self.frames.push_back((input, place));
        self.at = self.end();
        while self.copies.len() > 1 && (self.bytes > MOST || self.seconds - self.seconds(self.first, self.copies[1].at) > LONGEST) {
            self.forget_first();
        }
    }

    fn forget_first(&mut self) {
        let old = self.copies.pop_front().expect("more than one");
        self.bytes -= old.bytes;
        // What the two shared belongs to the second one now.
        let next = &mut self.copies[0];
        self.bytes -= next.bytes;
        next.bytes = next.full(None);
        self.bytes += next.bytes;
        for (input, _) in self.frames.drain(..(next.at - self.first) as usize) {
            self.seconds -= input.dt;
        }
        self.first = next.at;
    }

    /// The place of the last copy that is not after this frame.
    pub fn copy_before(&self, at: u64) -> Option<usize> {
        self.copies.partition_point(|c| c.at <= at).checked_sub(1)
    }

    pub fn copy(&self, place: usize) -> &Copy {
        &self.copies[place]
    }

    /// Is it time for a copy?
    pub fn wants_copy(&self) -> bool {
        self.copy_before(self.at).is_none_or(|i| self.at - self.copies[i].at >= self.gap.max(EVERY))
    }

    /// Copies the game as it is before the frame `self.at`.
    #[allow(clippy::too_many_arguments)]
    pub fn add_copy(&mut self, version: &Rc<Version>, changed: bool, berries: &Berries, world: &World, show: &Show, effects: &Effects, videos: Vec<f64>) {
        let begun = Instant::now();
        let place = self.copies.partition_point(|c| c.at < self.at);
        let old = place.checked_sub(1).map(|i| &self.copies[i]);
        let mut copy = Copy {
            at: self.at,
            version: version.clone(),
            changed,
            berries: berries.copy(world.tables(), old.map(|o| &o.berries)),
            world: world.clone(),
            show: show.clone(),
            effects: effects.clone(),
            videos,
            bytes: 0,
        };
        copy.bytes = copy.full(old);
        self.bytes += copy.bytes;
        self.copies.insert(place, copy);
        // A copy may take a hundredth of all time, not more.
        let ms = begun.elapsed().as_secs_f32() * 1000.0;
        self.gap = ((ms * 6.0) as u64).clamp(EVERY, EVERY * 8);
    }

    /// Forgets all copies from this frame on.
    pub fn forget_copies(&mut self, from: u64) {
        while self.copies.back().is_some_and(|c| c.at >= from) {
            self.bytes -= self.copies.pop_back().map_or(0, |c| c.bytes);
        }
    }

    /// Forgets everything that comes after the frame `self.at`, because the player goes on from here.
    pub fn cut(&mut self) {
        for (input, _) in self.frames.drain((self.at - self.first) as usize..) {
            self.seconds -= input.dt;
        }
        self.forget_copies(self.at + 1);
        self.before = Default::default();
    }

    /// Nobody knows any more where the followed berry goes from here on. The old way is kept to compare.
    pub fn forget_path(&mut self, from: u64) {
        let from = from.max(self.first);
        let places = self.frames.range_mut((from - self.first) as usize..);
        self.before = (from, places.map(|f| std::mem::replace(&mut f.1, Vec2::NAN)).collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::play::version;
    use boltberry_script::Program;

    struct Test {
        berries: Berries,
        world: World,
        version: Rc<Version>,
        tape: Tape,
    }

    const SCRIPT: &str = "\
game
  gravity 900
  score = 0
  place = -140
  start
    make Player at 0, 100
    repeat 8
      make Wall at place, -100
      place += 40
  every 0.2 seconds
    make Coin at random(-150, 150), 200
berry Player
  picture square
  size 20 20
  physics
  every frame
    if key right
      vx = 50
    if key space and ground
      vy = 400
berry Wall
  picture square
  size 40 40
  solid
berry Coin
  size 20
  physics
  touch Player
    score += 1
    remove me
  touch Wall
    if random(0, 1) > 0.95
      remove me
";

    fn input(n: u64) -> Input {
        let mut keys = [0; KEYS.len() * 2];
        (keys[1], keys[4]) = ((n / 20 % 2) as u8, (n / 35 % 2) as u8);
        Input { dt: 1.0 / 60.0, keys, pad: [0.0; 6], window: Vec2::new(960.0, 640.0), mouse: Vec2::ZERO, touched: Touched::default(), wheel: 0.0, ended: Vec::new(), typed: Vec::new() }
    }

    impl Test {
        fn new() -> Self {
            Self::with(SCRIPT)
        }

        fn with(script: &str) -> Self {
            let program = Rc::new(Program::new(&[script]).unwrap_or_else(|e| panic!("{e:?}")));
            let mut berries = Berries::default();
            let world = World::new(program.clone(), &mut berries, &Default::default(), 77);
            Self { berries, world, version: version(program), tape: Tape::default() }
        }

        fn copy(&mut self) {
            let (show, effects) = (Show::default(), Effects::default());
            self.tape.add_copy(&self.version, false, &self.berries, &self.world, &show, &effects, Vec::new());
        }

        fn play(&mut self, input: &Input) {
            self.world.ctx.host.keys = input.keys;
            self.world.step(&mut self.berries, input.dt);
            self.berries.tidy();
        }

        fn state(&self) -> Vec<u32> {
            let tables = self.world.kinds().iter().map(|k| self.berries.table(*k));
            let columns = tables.flat_map(|t| (0..t.width()).flat_map(|c| t.column(c).iter()));
            columns.chain(&self.world.ctx.host.shared).chain(self.world.ctx.host.lists.iter().flatten()).map(|v| v.to_bits()).chain([self.world.ctx.host.random]).collect()
        }

        fn record(&mut self, frames: u64) -> Vec<Vec<u32>> {
            let one = |n: u64| {
                let n = self.tape.end().max(n);
                if self.tape.wants_copy() {
                    self.copy();
                }
                let input = input(n);
                self.play(&input);
                self.tape.push(input, Vec2::new(n as f32, 0.0));
                self.state()
            };
            (0..frames).map(one).collect()
        }

        /// Goes back to each of these frames and plays all the rest again.
        fn same_again(&mut self, states: &[Vec<u32>], starts: &[u64]) {
            for start in starts.iter().copied() {
                let place = self.tape.copy_before(start).unwrap();
                let copy = self.tape.copy(place);
                assert!(copy.at <= start && start - copy.at <= EVERY * 8);
                self.berries.go_back(&copy.berries);
                self.world = copy.world.clone();
                for n in copy.at..states.len() as u64 {
                    let input = self.tape.input(n).unwrap().clone();
                    self.play(&input);
                    assert!(self.state() == states[n as usize], "from {start}, frame {n}");
                }
            }
        }
    }

    #[test]
    fn scripts_do_the_same_again() {
        let mut t = Test::new();
        let states = t.record(400);
        // Coins came and went.
        assert!(states.iter().map(Vec::len).collect::<std::collections::HashSet<_>>().len() > 5);
        t.same_again(&states, &[390, 45, 200, 0, 31]);
    }

    #[test]
    fn lists_do_the_same_again() {
        let script = "game\n  list a 1\n  list names\n  sum = 0\n  every frame\n    add random(0, 9) to a\n    if count(a) > 30\n      remove item 1 from a\n      shuffle a\n    if key left\n      sort a\n      add \"n{count(names)}\" to names\n    a[3] = a[2] + 1\n    sum = pick(a) + sum(a)\n";
        let mut t = Test::with(script);
        let states = t.record(300);
        t.same_again(&states, &[250, 31, 100, 299, 0]);
    }

    #[test]
    fn the_camera_does_the_same_again() {
        let script = "game\n  camera A B\n  camera.ahead 0.4\n  camera.room 60 20\n  camera.fit 50\n  start\n    make A\n    make B\n    glide camera.zoom to 3 in 5\n    glide camera.angle to 40 in 4 spring\n\
                      berry A\n  every frame\n    x += random(-9, 14)\n    y = camera.x * 0.3 + camera.y * 0.1\nberry B\n  every frame\n    x -= random(0, 9)\n";
        let mut t = Test::with(script);
        let states = t.record(300);
        t.same_again(&states, &[250, 31, 100, 299]);
    }

    #[test]
    fn games_on_all_cores_do_the_same_again() {
        let script = "game\n  start\n    repeat 2500\n      make Ball at random(-900, 900), random(0, 900)\n    repeat 60000\n      make Leaf at random(-900, 900), random(-400, 900)\n    make Floor at 0, -300\n\
                      berry Ball\n  size 14\n  physics\n  bounce 0.4\n  every frame\n    if key left\n      vx -= 9\n\
                      berry Leaf\n  every frame\n    x += sin(y * 0.05) * 2 + cos(time) * 3\n    y -= 90 * dt\n    if y < -400\n      remove me\n\
                      berry Floor\n  size 1900 40\n  solid\n";
        let mut t = Test::with(script);
        let states = t.record(70);
        t.same_again(&states, &[60, 3, 35]);
        // And one core alone does it like many.
        boltberry::cores::alone(|| t.same_again(&states, &[0]));
    }

    #[test]
    fn only_the_last_minute_is_kept() {
        let mut t = Test::new();
        t.record(4000);
        let tape = &mut t.tape;
        assert_eq!(tape.end(), 4000);
        let kept = tape.seconds(tape.first(), tape.end());
        assert!((LONGEST..LONGEST + 5.0).contains(&kept), "{kept}");
        assert_eq!(tape.copy(0).at, tape.first());
        assert_eq!(tape.path().next().unwrap().x, tape.first() as f32);
        assert_eq!(tape.bytes, tape.copies.iter().map(|c| c.bytes).sum::<usize>());

        // Going on from the middle forgets what came after it.
        tape.forget_path(3500);
        assert_eq!((tape.before.0, tape.before.1.len()), (3500, 500));
        assert!(tape.path().last().unwrap().is_nan());
        tape.at = 3500;
        tape.cut();
        assert_eq!((tape.end(), tape.before.1.len()), (3500, 0));
        assert!(tape.copies.back().unwrap().at <= 3500);
        assert!((tape.seconds - tape.seconds(0, 9999)).abs() < 0.01);
        assert_eq!(tape.bytes, tape.copies.iter().map(|c| c.bytes).sum::<usize>());
    }

    /// What it costs to be able to go back. `cargo test --release -p bolt cost -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn cost_of_copies() {
        let script = SCRIPT.replace("repeat 8", "repeat 100000").replace("place += 40", "place += 40\n      make Dot at 0, place");
        let script = script + "berry Dot\n  picture square\n  size 4 4\n  speed = 3\n  every frame\n    x += speed * dt\n    y -= speed * dt\n";
        let mut t = Test::with(&script);
        t.record(1);
        let begun = Instant::now();
        t.record(301);
        let all = begun.elapsed().as_secs_f32() * 1000.0;
        for i in 0..4 {
            let begun = Instant::now();
            t.tape.at += 1;
            t.copy();
            println!("copy {i}: {:.2} ms, {} KB", begun.elapsed().as_secs_f32() * 1000.0, t.tape.copies.back().unwrap().bytes / 1024);
            t.play(&input(i));
        }
        println!("300 frames with 200000 berries: {all:.0} ms, gap {}", t.tape.gap);
    }
}
