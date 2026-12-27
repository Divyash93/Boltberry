use crate::grid::{Layer, STEPS, WORTH, step};
use crate::queue::Queue;
use crate::{Grid, STRAIGHT};

const FAR: u32 = u32::MAX;
/// Notes about a square: the direction to go in (3 bits), that the wave is done with it, and that
/// it sees the target.
const DONE: u8 = 8;
const SEES: u8 = 16;
const TARGET: u8 = 32;

/// The way to one target from every square.
#[derive(Clone, Default)]
struct Field {
    cost: Vec<u32>,
    note: Vec<u8>,
    target: (i32, i32),
    columns: i32,
    rows: i32,
    stride: usize,
}

/// One target and any number of followers. A wave runs from the target over the grid and leaves
/// a direction in every square, so a follower only looks into a list.
///
/// While a new field is made, followers go on with the old one.
#[derive(Clone)]
pub struct FlowField {
    /// The wave stops at squares that cost more than this many straight steps. Smaller is faster.
    pub reach: u32,
    ready: Field,
    making: Field,
    queue: Queue,
    /// Target, width and changes of the grid, of the field that is ready or made.
    wanted: Option<((i32, i32), u32, u64)>,
    busy: bool,
}

impl Default for FlowField {
    fn default() -> Self {
        Self::new()
    }
}

impl FlowField {
    pub fn new() -> Self {
        Self {
            reach: u32::MAX,
            ready: Field::default(),
            making: Field::default(),
            queue: Queue::default(),
            wanted: None,
            busy: false,
        }
    }

    /// Call this in every frame with the place of the target. When it or the grid changed, a new
    /// field is made, with up to this many squares in each call (1000 take about 0.1
    /// milliseconds on a small laptop). True when followers have the newest directions.
    ///
    /// A field that was begun is always finished first, so also a target that moves in every
    /// frame gets its fields. When walls change meanwhile, that one field can be partly old.
    pub fn update(&mut self, grid: &Grid, target: (i32, i32), width: u32, squares: u32) -> bool {
        let wanted = Some((target, width, grid.changes()));
        let other_grid = (self.making.columns, self.making.rows) != (grid.columns() as i32, grid.rows() as i32);
        let mut left = squares;
        // At most twice: the rest of an old field, and then a new one.
        for _ in 0..2 {
            if !self.busy || other_grid {
                if self.wanted == wanted {
                    return true;
                }
                self.wanted = wanted;
                self.begin(grid, target, width);
            }
            let Some(layer) = grid.layer(width) else { return self.finish() };
            left = self.spread(grid, layer, left);
            if self.busy {
                return false;
            }
        }
        self.wanted == wanted
    }

    fn finish(&mut self) -> bool {
        self.busy = false;
        std::mem::swap(&mut self.ready, &mut self.making);
        true
    }

    fn begin(&mut self, grid: &Grid, target: (i32, i32), width: u32) {
        let field = &mut self.making;
        let size = grid.size();
        field.cost.clear();
        field.cost.resize(size, FAR);
        field.note.clear();
        field.note.resize(size, 0);
        (field.columns, field.rows, field.stride) = (grid.columns() as i32, grid.rows() as i32, grid.stride());
        field.target = target;
        self.queue.clear();
        self.busy = true;
        if let Some(open) = grid.nearest_open(target, width) {
            let place = grid.place(open.0, open.1);
            field.target = open;
            field.cost[place] = 0;
            field.note[place] = TARGET | SEES;
            self.queue.start(0, place as u32);
        }
    }

    /// Lets the wave run over some squares. Gives back how many are left.
    fn spread(&mut self, grid: &Grid, layer: &Layer, squares: u32) -> u32 {
        let hops = grid.hops();
        let Field { cost, note, target, .. } = &mut self.making;
        let pick = layer.even() && grid.diagonals();
        let limit = self.reach.saturating_mul(STRAIGHT);
        let plain = layer.cost[grid.place(target.0, target.1)];
        let mut left = squares;
        while left > 0 {
            let Some((key, place)) = self.queue.pop() else {
                self.finish();
                return left;
            };
            if key > limit {
                self.queue.clear();
                continue;
            }
            let place = place as usize;
            let here = note[place];
            if here & DONE != 0 {
                continue;
            }
            left -= 1;
            // The direction in which the wave came.
            let came = (here & 7) as usize;
            let first = here & TARGET != 0;
            let mut now = here | DONE;
            if !first && layer.cost[place] == plain && sees(grid, layer, note, *target, place) {
                now |= SEES;
            }
            note[place] = now;
            let mut moves = layer.moves[place];
            if pick && !first {
                moves = WORTH[came][moves as usize];
            }
            // Followers walk against the wave, so they pay for the square the wave leaves.
            let pay = layer.cost[place] as u32;
            while moves != 0 {
                let direction = moves.trailing_zeros() as usize;
                moves &= moves - 1;
                let next = place.wrapping_add_signed(hops[direction]);
                let new = key.saturating_add(step(direction) * pay);
                if new < cost[next] {
                    cost[next] = new;
                    note[next] = direction as u8;
                    self.queue.push(new, next as u32);
                }
            }
        }
        left
    }

    /// Where a follower on this square goes: a direction of length 1. 0, 0 at the target, and
    /// where no way leads to it. Squares that see the target give the straight direction.
    /// (Without diagonal moves, only along rows and columns.) A follower inside of a wall is led out.
    pub fn direction(&self, x: i32, y: i32) -> (f32, f32) {
        let field = &self.ready;
        let Some(place) = field.place(x, y) else { return (0.0, 0.0) };
        let note = field.note[place];
        if note & (DONE | TARGET) == DONE {
            if note & SEES != 0 {
                let (dx, dy) = ((field.target.0 - x) as f32, (field.target.1 - y) as f32);
                let length = (dx * dx + dy * dy).sqrt();
                return (dx / length, dy / length);
            }
            return unit((note as usize + 4) % 8);
        }
        if note & TARGET != 0 {
            return (0.0, 0.0);
        }
        // In a wall. A cut off square has no open one beside it that is not cut off too.
        let beside = |direction: usize| {
            let (dx, dy) = STEPS[direction];
            field.place(x + dx, y + dy).map_or(FAR, |place| field.cost[place]).saturating_add(step(direction))
        };
        match (0..8).step_by(2).min_by_key(|d| beside(*d)) {
            Some(best) if beside(best) < FAR => unit(best),
            _ => (0.0, 0.0),
        }
    }

    /// What the way to the target costs from here, in straight steps on normal squares.
    /// `None` when no way leads there.
    pub fn distance(&self, x: i32, y: i32) -> Option<f32> {
        self.exact_distance(x, y).map(|cost| cost as f32 / STRAIGHT as f32)
    }

    /// The same as a whole number, 12 for a straight step and 17 for a diagonal one.
    pub fn exact_distance(&self, x: i32, y: i32) -> Option<u32> {
        let place = self.ready.place(x, y)?;
        (self.ready.note[place] & DONE != 0).then(|| self.ready.cost[place])
    }

    /// The square where followers arrive. It differs from the target when that is in a wall.
    pub fn target(&self) -> (i32, i32) {
        self.ready.target
    }
}

impl Field {
    fn place(&self, x: i32, y: i32) -> Option<usize> {
        let inside = (0..self.columns).contains(&x) && (0..self.rows).contains(&y);
        inside.then(|| (y + 1) as usize * self.stride + (x + 1) as usize)
    }
}

/// Is the straight line to the target clear? It runs between two squares that are one nearer. It is
/// clear when it is clear from both of them, and the walker can get between them. The wave has been
/// at both before.
fn sees(grid: &Grid, layer: &Layer, note: &[u8], target: (i32, i32), place: usize) -> bool {
    let (x, y) = grid.square(place);
    let (dx, dy) = (target.0 - x, target.1 - y);
    let to = |hop: isize| place.wrapping_add_signed(hop);
    let clear = |hop: isize| note[to(hop)] & SEES != 0;
    let (column, row) = (dx.signum() as isize, dy.signum() as isize * grid.stride() as isize);
    if dx == 0 || dy == 0 {
        return clear(row + column);
    }
    let (along, aside) = if dx.abs() >= dy.abs() { (column, row) } else { (row, column) };
    let same_cost = layer.cost[to(aside)] == layer.cost[place];
    grid.diagonals() && clear(row + column) && clear(along) && same_cost
}

fn unit(direction: usize) -> (f32, f32) {
    let (x, y) = STEPS[direction % 8];
    let length = if direction & 1 == 0 { 1.0 } else { std::f32::consts::FRAC_1_SQRT_2 };
    (x as f32 * length, y as f32 * length)
}
