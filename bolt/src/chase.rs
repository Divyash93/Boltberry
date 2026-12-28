//! Berries that find their way to another berry, around everything that is solid.

use boltberry::{Berries, KindId, Stretch, Vec2, X, Y};
use boltberry_paths::{FlowField, Grid, Space};
use boltberry_script::{Body, Program};

/// Grids never get more squares than this. Big worlds get bigger squares.
const MOST_SQUARES: f32 = 250_000.0;
/// How many squares a new way may look at in one frame.
const WORK: u32 = 20_000;
/// The world of a game without a `world` line grows in steps of this size.
const STEP: f32 = 512.0;

#[derive(Clone)]
struct Wall {
    kind: KindId,
    half: Vec2,
}

/// One kind of berry that chases another kind.
#[derive(Clone)]
pub struct Chase {
    who: KindId,
    target: KindId,
    speed: usize,
    /// The columns vx and vy, if it has physics, and if it falls.
    pushes: Option<([usize; 2], bool)>,
    /// Half its size. Walls are made bigger by this much, so all of it fits through.
    half: Vec2,
    walls: Vec<Wall>,
    world: Option<Vec2>,
    area: Option<(Vec2, Vec2)>,
    space: Space,
    grid: Grid,
    blocked: Vec<bool>,
    flow: FlowField,
    /// Changes when a wall comes, goes or moves.
    seen: u64,
}

/// Everything in the script that chases something.
pub fn find(program: &Program, kinds: &[KindId]) -> Vec<Chase> {
    let half = |i: usize| {
        let k = &program.kinds[i];
        k.half.map_or(Vec2::splat(k.reach), Vec2::from)
    };
    let walls = |me: usize| {
        let ignored = |i: usize| program.kinds[me].ignores.contains(&i) || program.kinds[i].ignores.contains(&me);
        let solid = (0..kinds.len()).filter(|i| program.kinds[*i].body == Body::Solid && !ignored(*i));
        solid.map(|i| Wall { kind: kinds[i], half: half(i) }).collect()
    };
    let one = |(i, k): (usize, &boltberry_script::KindInfo)| {
        let column = |name: &str| k.columns.iter().position(|c| c.0 == name).expect("always there");
        Some(Chase {
            who: kinds[i],
            target: kinds[k.chase?],
            speed: column("speed"),
            pushes: (k.body == Body::Physics).then(|| ([column("vx"), column("vy")], k.gravity != 0.0)),
            half: half(i),
            walls: walls(i),
            world: program.game.world.map(Vec2::from),
            area: None,
            space: Space { size: 1.0, origin: (0.0, 0.0) },
            grid: Grid::new(1, 1),
            blocked: Vec::new(),
            flow: FlowField::new(),
            seen: 0,
        })
    };
    program.kinds.iter().enumerate().filter_map(one).collect()
}

impl Chase {
    /// About how many bytes this needs.
    pub fn weight(&self) -> usize {
        self.blocked.len() * 40
    }

    pub fn step(&mut self, berries: &mut Berries, dt: f32) {
        if berries.table(self.who).is_empty() {
            return;
        }
        let table = berries.table(self.target);
        let row = (0..table.len()).find(|row| !table.is_leaving(*row));
        let target = row.map(|row| Vec2::new(table.column(X)[row], table.column(Y)[row])).filter(|t| t.is_finite());
        let Some(target) = target else {
            // Nobody to chase: stand still.
            if let Some(([vx, vy], falls)) = self.pushes {
                let table = berries.table_mut(self.who);
                table.column_mut(vx).fill(0.0);
                if !falls {
                    table.column_mut(vy).fill(0.0);
                }
            }
            return;
        };
        self.look_at_walls(berries, target);
        self.flow.update(&self.grid, self.space.square(target.into()), 1, WORK);

        let table = berries.table_mut(self.who);
        let near = self.space.size * 1.5;
        for row in 0..table.len() {
            let at = Vec2::new(table.column(X)[row], table.column(Y)[row]);
            let speed = table.column(self.speed)[row];
            if !at.is_finite() || !speed.is_finite() {
                continue;
            }
            let far = target - at;
            let way = if far.length() < near { far.normalize_or_zero() } else { self.way(at) };
            // Never run past the target.
            let speed = if dt > 0.0 { speed.min(far.length() / dt) } else { 0.0 };
            match self.pushes {
                Some(([vx, vy], falls)) => {
                    table.column_mut(vx)[row] = if falls { way.x.signum() * speed * (way.x.abs() > 0.1) as u8 as f32 } else { way.x * speed };
                    if !falls {
                        table.column_mut(vy)[row] = way.y * speed;
                    }
                }
                None => {
                    let to = self.slide(at, way * speed * dt);
                    table.column_mut(X)[row] = to.x;
                    table.column_mut(Y)[row] = to.y;
                }
            }
        }
    }

    fn is_blocked(&self, at: Vec2) -> bool {
        let (x, y) = self.space.square(at.into());
        self.grid.is_blocked(x, y)
    }

    /// The direction to go in from here.
    fn way(&self, at: Vec2) -> Vec2 {
        let (x, y) = self.space.square(at.into());
        if !self.grid.is_blocked(x, y) {
            return Vec2::from(self.flow.direction(x, y));
        }
        // Too close to a wall: first to the nearest free square.
        let mut best = (f32::MAX, Vec2::ZERO);
        for dy in -3..=3 {
            for dx in -3..=3 {
                if !self.grid.is_blocked(x + dx, y + dy) {
                    let to = Vec2::from(self.space.middle((x + dx, y + dy))) - at;
                    if to.length() < best.0 {
                        best = (to.length(), to.normalize_or_zero());
                    }
                }
            }
        }
        best.1
    }

    /// Goes there, or along the wall that is in the way.
    fn slide(&self, at: Vec2, by: Vec2) -> Vec2 {
        if self.is_blocked(at) {
            return at + by;
        }
        let ways = [by, Vec2::new(by.x, 0.0), Vec2::new(0.0, by.y)];
        ways.into_iter().map(|by| at + by).find(|to| !self.is_blocked(*to)).unwrap_or(at)
    }

    /// Makes the grid again if a wall is new, gone or somewhere else.
    fn look_at_walls(&mut self, berries: &Berries, target: Vec2) {
        let mut seen = 1u64;
        let mut note = |n: u32| seen = (seen ^ n as u64).wrapping_mul(0x100_0000_01b3).rotate_left(23);
        for wall in &self.walls {
            let table = berries.table(wall.kind);
            note(table.len() as u32);
            for (x, y) in table.column(X).iter().zip(table.column(Y)) {
                note(x.to_bits());
                note(y.to_bits());
            }
            for s in (0..table.len()).filter(|_| table.stretches.is_some()).map(|row| table.stretch(row).unwrap_or(Stretch::NONE)) {
                note(s.scale.x.to_bits());
                note(s.scale.y.to_bits());
            }
        }
        // Without a world size the grid has to be big enough for everyone.
        let grew = self.world.is_none() && {
            let (mut low, mut high) = self.area.unwrap_or((target, target));
            let kinds = self.walls.iter().map(|w| w.kind).chain([self.who]);
            for kind in kinds {
                let table = berries.table(kind);
                for (x, y) in table.column(X).iter().zip(table.column(Y)) {
                    let at = Vec2::new(*x, *y);
                    // Things that fell far out of the game do not count.
                    if at.abs().max_element() < 100_000.0 {
                        (low, high) = (low.min(at), high.max(at));
                    }
                }
            }
            (low, high) = (low.min(target), high.max(target));
            let grew = self.area != Some((low, high));
            if grew {
                (low, high) = (((low - 64.0) / STEP).floor() * STEP, ((high + 64.0) / STEP).ceil() * STEP);
                // Only a side that is really too small moves.
                if let Some((l, h)) = self.area {
                    (low, high) = (low.min(l), high.max(h));
                }
            }
            let changed = self.area != Some((low, high));
            self.area = Some((low, high));
            changed
        };
        if let (Some(world), None) = (self.world, self.area) {
            self.area = Some((world * -0.5, world * 0.5));
        } else if !grew && seen == self.seen {
            return;
        }
        self.seen = seen;
        let (low, high) = self.area.expect("set above");
        let room = (high - low).max(Vec2::ONE);
        let size = self.half.min_element().clamp(8.0, 48.0).max((room.x * room.y / MOST_SQUARES).sqrt());
        let (columns, rows) = ((room.x / size).ceil().max(1.0) as u32, (room.y / size).ceil().max(1.0) as u32);
        let space = Space { size, origin: low.into() };
        if (columns, rows) != (self.grid.columns(), self.grid.rows()) || space.origin != self.space.origin {
            self.grid = Grid::new(columns, rows);
            self.space = space;
        }
        let (columns, rows) = (self.grid.columns() as i32, self.grid.rows() as i32);
        self.blocked.clear();
        self.blocked.resize((columns * rows) as usize, false);
        for wall in &self.walls {
            let table = berries.table(wall.kind);
            // A little smaller, so that a gap that fits exactly is a way.
            for (row, (x, y)) in table.column(X).iter().zip(table.column(Y)).enumerate() {
                if table.is_leaving(row) || !x.is_finite() || !y.is_finite() {
                    continue;
                }
                let half = table.stretch(row).map_or(wall.half, |s| wall.half * s.scale.abs()) + self.half * 0.95;
                // Squares with their middle inside of the wall.
                let a = ((Vec2::new(*x, *y) - half - low) / size - 0.5).ceil().max(Vec2::ZERO);
                let b = ((Vec2::new(*x, *y) + half - low) / size - 0.5).floor();
                for y in a.y as i32..=(b.y as i32).min(rows - 1) {
                    for x in a.x as i32..=(b.x as i32).min(columns - 1) {
                        self.blocked[(y * columns + x) as usize] = true;
                    }
                }
            }
        }
        for y in 0..rows {
            for x in 0..columns {
                let blocked = self.blocked[(y * columns + x) as usize];
                if self.grid.is_blocked(x, y) != blocked {
                    self.grid.set_blocked(x, y, blocked);
                }
            }
        }
    }
}
