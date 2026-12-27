use crate::{DIAGONAL, STRAIGHT};

/// The widest walker, in squares.
pub const WIDEST: u32 = 8;

/// The eight directions. Even ones are straight, odd ones diagonal, and the opposite is 4 away.
pub(crate) const STEPS: [(i32, i32); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];
const ONLY_STRAIGHT: u8 = 0b0101_0101;

/// For each direction one arrives from, and all moves that are possible: the moves worth trying
/// when all squares cost the same. The others are reached at least as fast without coming here.
/// (This is the idea of "jump point search", for diagonal moves that do not cut corners.)
pub(crate) const WORTH: [[u8; 256]; 8] = {
    let mut table = [[0; 256]; 8];
    let mut from = 0;
    while from < 8 {
        let mut moves = 0;
        while moves < 256 {
            let can = moves as u8;
            let mut keep = 1u8 << from;
            if from % 2 == 1 {
                keep |= 1 << ((from + 1) % 8) | 1 << ((from + 7) % 8);
            } else {
                // A side only matters when a wall behind it blocked the shorter way.
                if can & 1 << ((from + 3) % 8) == 0 {
                    keep |= 1 << ((from + 2) % 8) | 1 << ((from + 1) % 8);
                }
                if can & 1 << ((from + 5) % 8) == 0 {
                    keep |= 1 << ((from + 6) % 8) | 1 << ((from + 7) % 8);
                }
            }
            table[from][moves] = keep & can;
            moves += 1;
        }
        from += 1;
    }
    table
};

/// The map for walkers of one width. The squares have a blocked frame of one square around them,
/// so nobody has to check for the edge.
#[derive(Clone)]
pub(crate) struct Layer {
    /// 0 is blocked, 1 is normal, more is slower.
    pub cost: Vec<u8>,
    /// One bit for each direction one can go from here.
    pub moves: Vec<u8>,
    /// How many squares are slower than normal.
    slow: usize,
}

impl Layer {
    /// Does every open square cost the same?
    pub fn even(&self) -> bool {
        self.slow == 0
    }
}

/// Where one can walk, and where it is slow.
#[derive(Clone)]
pub struct Grid {
    columns: i32,
    rows: i32,
    /// A row takes 2 to the power of this many places, so squares are found without dividing.
    shift: u32,
    diagonals: bool,
    /// For walkers of width 1, 2, 3 and so on.
    layers: Vec<Layer>,
    changes: u64,
}

impl Grid {
    /// All squares are open. A grid has 1 to 4 million squares; more are cut off.
    pub fn new(columns: u32, rows: u32) -> Self {
        let columns = columns.clamp(1, 1 << 22);
        let rows = rows.clamp(1, (1 << 22) / columns);
        let mut grid = Self {
            columns: columns as i32,
            rows: rows as i32,
            shift: (columns + 2).next_power_of_two().trailing_zeros(),
            diagonals: true,
            layers: Vec::new(),
            changes: 0,
        };
        let size = grid.size();
        let mut cost = vec![0; size];
        for y in 0..grid.rows {
            let start = grid.place(0, y);
            cost[start..start + columns as usize].fill(1);
        }
        grid.layers.push(Layer { cost, moves: vec![0; size], slow: 0 });
        grid.find_moves(0, (0, 0), (grid.columns - 1, grid.rows - 1));
        grid
    }

    pub fn columns(&self) -> u32 {
        self.columns as u32
    }

    pub fn rows(&self) -> u32 {
        self.rows as u32
    }

    /// Goes up with every real change.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        (0..self.columns).contains(&x) && (0..self.rows).contains(&y)
    }

    /// Everything outside of the grid is blocked.
    pub fn is_blocked(&self, x: i32, y: i32) -> bool {
        !self.contains(x, y) || self.layers[0].cost[self.place(x, y)] == 0
    }

    /// Opening a square also takes its extra cost away. Outside of the grid nothing happens.
    pub fn set_blocked(&mut self, x: i32, y: i32, blocked: bool) {
        if blocked != self.is_blocked(x, y) {
            self.set(x, y, !blocked as u8);
        }
    }

    /// Makes a square slower: 1 costs twice as much as normal, 2 three times, up to 254.
    /// Blocked squares stay blocked.
    pub fn set_extra_cost(&mut self, x: i32, y: i32, extra: u8) {
        if !self.is_blocked(x, y) {
            self.set(x, y, extra.min(254) + 1);
        }
    }

    pub fn extra_cost(&self, x: i32, y: i32) -> u8 {
        if self.is_blocked(x, y) { 0 } else { self.layers[0].cost[self.place(x, y)] - 1 }
    }

    /// Diagonal moves are allowed at first. They never cut the corner of a wall.
    pub fn set_diagonals(&mut self, allowed: bool) {
        if self.diagonals != allowed {
            self.diagonals = allowed;
            self.changes += 1;
            for layer in 0..self.layers.len() {
                self.find_moves(layer, (0, 0), (self.columns - 1, self.rows - 1));
            }
        }
    }

    pub fn diagonals(&self) -> bool {
        self.diagonals
    }

    /// Makes the grid ready for walkers up to this many squares wide (at most [`WIDEST`]).
    /// Without this only walkers of width 1 find a way. Call it when the walls are set, because
    /// each later change then takes a little longer.
    ///
    /// A wide walker "stands on" the square with the smallest x and y that it covers.
    /// It is slowed down by the slowest square under it.
    pub fn prepare(&mut self, width: u32) {
        while self.layers.len() < width.min(WIDEST) as usize {
            let layer = self.layers.len();
            let size = self.size();
            self.layers.push(Layer { cost: vec![0; size], moves: vec![0; size], slow: 0 });
            self.find_costs(layer, (0, 0), (self.columns - 1, self.rows - 1));
        }
    }

    pub(crate) fn layer(&self, width: u32) -> Option<&Layer> {
        self.layers.get(width.max(1) as usize - 1)
    }

    /// Can something this wide stand here?
    pub fn is_open(&self, x: i32, y: i32, width: u32) -> bool {
        self.contains(x, y) && self.layer(width).is_some_and(|layer| layer.cost[self.place(x, y)] > 0)
    }

    pub(crate) fn stride(&self) -> usize {
        1 << self.shift
    }

    /// How long the lists are.
    pub(crate) fn size(&self) -> usize {
        (self.rows as usize + 2) << self.shift
    }

    pub(crate) fn place(&self, x: i32, y: i32) -> usize {
        ((y + 1) as usize) << self.shift | (x + 1) as usize
    }

    pub(crate) fn square(&self, place: usize) -> (i32, i32) {
        ((place & (self.stride() - 1)) as i32 - 1, (place >> self.shift) as i32 - 1)
    }

    /// How far each direction is in the lists.
    pub(crate) fn hops(&self) -> [isize; 8] {
        STEPS.map(|(x, y)| y as isize * self.stride() as isize + x as isize)
    }

    /// The open square nearest to this one, not too far away. The first one found, always in the
    /// same order.
    pub(crate) fn nearest_open(&self, (x, y): (i32, i32), width: u32) -> Option<(i32, i32)> {
        let (x, y) = (x.clamp(0, self.columns - 1), y.clamp(0, self.rows - 1));
        if self.is_open(x, y, width) {
            return Some((x, y));
        }
        (1..=16).find_map(|far: i32| {
            let ring = (-far..=far).flat_map(|a| [(a, -far), (a, far), (-far, a), (far, a)]);
            ring.filter(|(dx, dy)| self.is_open(x + dx, y + dy, width))
                .min_by_key(|(dx, dy)| dx * dx + dy * dy)
                .map(|(dx, dy)| (x + dx, y + dy))
        })
    }

    /// Can something go in a straight line from one square to another, without touching a wall
    /// with any part of it, and at the same cost all the way?
    pub fn clear_line(&self, a: (i32, i32), b: (i32, i32), width: u32) -> bool {
        let Some(layer) = self.layer(width) else { return false };
        if !self.contains(a.0, a.1) || !self.contains(b.0, b.1) {
            return false;
        }
        let cost = layer.cost[self.place(a.0, a.1)];
        let (dx, dy) = ((b.0 - a.0) as i64, (b.1 - a.1) as i64);
        let (long, short) = (dx.abs().max(dy.abs()), dx.abs().min(dy.abs()));
        let hop = |step: i64, by: usize| step.signum() as isize * by as isize;
        let (along, aside) = if dx.abs() >= dy.abs() {
            (hop(dx, 1), hop(dy, self.stride()))
        } else {
            (hop(dy, self.stride()), hop(dx, 1))
        };
        let start = self.place(a.0, a.1) as isize;
        // In each column: all squares touched while the walker is less than one square away.
        cost > 0
            && (0..=long).all(|i| {
                let low = (i - 1).max(0) * short / long.max(1);
                let high = ((i + 1).min(long) * short + long - 1) / long.max(1);
                (low..=high).all(|j| layer.cost[(start + i as isize * along + j as isize * aside) as usize] == cost)
            })
    }

    fn set(&mut self, x: i32, y: i32, cost: u8) {
        let place = self.place(x, y);
        let old = std::mem::replace(&mut self.layers[0].cost[place], cost);
        if old == cost {
            return;
        }
        self.changes += 1;
        self.layers[0].slow = self.layers[0].slow + (cost > 1) as usize - (old > 1) as usize;
        if (old == 0) != (cost == 0) {
            self.find_moves(0, (x - 1, y - 1), (x + 1, y + 1));
        }
        for layer in 1..self.layers.len() {
            self.find_costs(layer, (x - layer as i32, y - layer as i32), (x, y));
        }
    }

    /// Works out a wide layer again, in a rectangle.
    fn find_costs(&mut self, layer: usize, from: (i32, i32), to: (i32, i32)) {
        let stride = self.stride();
        for y in from.1.max(0)..=to.1.min(self.rows - 1) {
            for x in from.0.max(0)..=to.0.min(self.columns - 1) {
                let place = self.place(x, y);
                // Four things that are one square smaller cover it.
                let smaller = &self.layers[layer - 1].cost;
                let four = [smaller[place], smaller[place + 1], smaller[place + stride], smaller[place + stride + 1]];
                let cost = if four.contains(&0) { 0 } else { four.into_iter().fold(0, u8::max) };
                let layer = &mut self.layers[layer];
                let old = std::mem::replace(&mut layer.cost[place], cost);
                layer.slow = layer.slow + (cost > 1) as usize - (old > 1) as usize;
            }
        }
        self.find_moves(layer, (from.0 - 1, from.1 - 1), (to.0 + 1, to.1 + 1));
    }

    fn find_moves(&mut self, layer: usize, from: (i32, i32), to: (i32, i32)) {
        let hops = self.hops();
        for y in from.1.max(0)..=to.1.min(self.rows - 1) {
            for x in from.0.max(0)..=to.0.min(self.columns - 1) {
                let place = self.place(x, y);
                let layer = &mut self.layers[layer];
                let mut open = 0u8;
                for (direction, hop) in hops.iter().enumerate() {
                    open |= ((layer.cost[place.wrapping_add_signed(*hop)] > 0) as u8) << direction;
                }
                // A diagonal needs both squares beside it.
                let beside = open & open.rotate_left(1) & open.rotate_right(1);
                let diagonals = if self.diagonals { beside & !ONLY_STRAIGHT } else { 0 };
                layer.moves[place] = open & ONLY_STRAIGHT | diagonals;
            }
        }
    }
}

/// What a step in this direction costs on a normal square.
pub(crate) const fn step(direction: usize) -> u32 {
    if direction & 1 == 0 { STRAIGHT } else { DIAGONAL }
}
