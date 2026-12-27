use crate::grid::{Layer, WORTH, step};
use crate::queue::Queue;
use crate::{DIAGONAL, Grid, STRAIGHT};

/// How a search ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The path leads to the target.
    Found,
    /// The target is blocked, walled off or beyond the limit. The path leads as near as possible.
    Nearest,
    /// There is no path at all: the start is outside, or the grid is not prepared for this width.
    None,
}

/// What a search knows about a square.
#[derive(Clone, Copy, Default)]
struct Seen {
    /// Steps so far, added up.
    cost: u32,
    /// The number of the search (28 bits), whether it is done (1 bit), and the direction one
    /// came in (3 bits). Old numbers mean "not seen", so nothing has to be cleaned up.
    note: u32,
}

const DONE: u32 = 8;

struct Search {
    from: usize,
    to: usize,
    goal: (i32, i32),
    width: u32,
    /// The target is the one that was asked for.
    exact: bool,
    looked: u32,
    /// The best square so far, with the guess from there to the goal.
    best: (u32, usize),
    changes: u64,
}

/// Finds one path after the other. Keep it: it uses its memory again.
pub struct Finder {
    /// A search that looked at this many squares gives up with [`Answer::Nearest`].
    pub limit: u32,
    seen: Vec<Seen>,
    number: u32,
    queue: Queue,
    search: Option<Search>,
    path: Vec<(i32, i32)>,
    corners: Vec<(i32, i32)>,
    cost: u32,
}

impl Default for Finder {
    fn default() -> Self {
        Self::new()
    }
}

impl Finder {
    pub fn new() -> Self {
        Self {
            limit: u32::MAX,
            seen: Vec::new(),
            number: 0,
            queue: Queue::default(),
            search: None,
            path: Vec::new(),
            corners: Vec::new(),
            cost: 0,
        }
    }

    /// Finds the cheapest path now, for a walker that is `width` squares wide.
    /// Then see [`corners`](Self::corners) and [`path`](Self::path).
    pub fn find(&mut self, grid: &Grid, from: (i32, i32), to: (i32, i32), width: u32) -> Answer {
        self.start(grid, from, to, width);
        self.work(grid, u32::MAX).unwrap_or(Answer::None)
    }

    /// Begins a search that is done bit by bit with [`work`](Self::work). One that was going on
    /// is forgotten. The old path stays until the new one is ready.
    pub fn start(&mut self, grid: &Grid, from: (i32, i32), to: (i32, i32), width: u32) {
        let width = width.max(1);
        self.queue.clear();
        self.search = None;
        if grid.layer(width).is_none() || !grid.contains(from.0, from.1) {
            return;
        }
        let goal = grid.nearest_open(to, width).unwrap_or_else(|| {
            (to.0.clamp(0, grid.columns() as i32 - 1), to.1.clamp(0, grid.rows() as i32 - 1))
        });
        let size = grid.size();
        self.number += 1;
        if self.seen.len() != size || self.number == 1 << 28 {
            self.seen.clear();
            self.seen.resize(size, Seen::default());
            self.number = 1;
        }
        let place = grid.place(from.0, from.1);
        let far = guess(grid.diagonals(), from, goal);
        self.seen[place] = Seen { cost: 0, note: self.number << 4 };
        self.queue.start(far, place as u32);
        self.search = Some(Search {
            from: place,
            to: grid.place(goal.0, goal.1),
            goal,
            width,
            exact: grid.is_open(to.0, to.1, width),
            looked: 0,
            best: (far, place),
            changes: grid.changes(),
        });
    }

    /// Is a search going on?
    pub fn is_busy(&self) -> bool {
        self.search.is_some()
    }

    /// Looks at up to this many squares (1000 take about 0.1 milliseconds on a small laptop).
    /// `None` means it is not done yet. Walls may change in between.
    pub fn work(&mut self, grid: &Grid, squares: u32) -> Option<Answer> {
        let Some(mut search) = self.search.take() else {
            self.path.clear();
            self.corners.clear();
            return Some(Answer::None);
        };
        let size = grid.size();
        let Some(layer) = grid.layer(search.width).filter(|_| size == self.seen.len()) else {
            // This is another grid than the one at the start.
            self.path.clear();
            self.corners.clear();
            return Some(Answer::None);
        };
        let until = search.looked.saturating_add(squares).min(self.limit);
        let found = self.look(grid, layer, &mut search, until);
        if found == Some(false) && search.looked >= until && until < self.limit {
            self.search = Some(search);
            return None;
        }
        let there = found == Some(true);
        let end = if there { search.to } else { search.best.1 };
        self.trace(grid, end, &search);
        // Walls that came while searching can stand in the way. Then it has to look again.
        if search.changes != grid.changes() && !self.path[1..].iter().all(|s| grid.is_open(s.0, s.1, search.width)) {
            let (from, to) = (grid.square(search.from), search.goal);
            let exact = search.exact;
            self.start(grid, from, to, search.width);
            if let Some(search) = &mut self.search {
                search.exact &= exact;
            }
            return if squares == u32::MAX { self.work(grid, squares) } else { None };
        }
        self.pull(grid, search.width);
        Some(if there && search.exact { Answer::Found } else { Answer::Nearest })
    }

    /// A* with whole numbers. `Some(true)` at the goal, `None` when all squares were seen.
    fn look(&mut self, grid: &Grid, layer: &Layer, search: &mut Search, until: u32) -> Option<bool> {
        let hops = grid.hops();
        let (number, diagonals) = (self.number << 4, grid.diagonals());
        let pick = layer.even() && diagonals;
        while search.looked < until {
            let (key, place) = self.queue.pop()?;
            let place = place as usize;
            let here = &mut self.seen[place];
            if here.note & DONE != 0 {
                continue; // a better way here was found before
            }
            here.note |= DONE;
            let here = *here;
            search.looked += 1;
            search.best = search.best.min((key - here.cost, place));
            if place == search.to {
                return Some(true);
            }
            let mut moves = layer.moves[place];
            if pick && place != search.from {
                moves = WORTH[(here.note & 7) as usize][moves as usize];
            }
            while moves != 0 {
                let direction = moves.trailing_zeros() as usize;
                moves &= moves - 1;
                let next = place.wrapping_add_signed(hops[direction]);
                let cost = here.cost.saturating_add(step(direction) * layer.cost[next] as u32);
                let seen = &mut self.seen[next];
                let known = seen.note >> 4 == number >> 4;
                if known && (seen.note & DONE != 0 || seen.cost <= cost) {
                    continue;
                }
                *seen = Seen { cost, note: number | direction as u32 };
                let key = cost.saturating_add(guess(diagonals, grid.square(next), search.goal));
                self.queue.push(key, next as u32);
            }
        }
        Some(false)
    }

    /// Follows the directions back to the start.
    fn trace(&mut self, grid: &Grid, end: usize, search: &Search) {
        let hops = grid.hops();
        self.cost = self.seen[end].cost;
        self.path.clear();
        let mut place = end;
        self.path.push(grid.square(place));
        while place != search.from {
            place = place.wrapping_add_signed(-hops[(self.seen[place].note & 7) as usize]);
            self.path.push(grid.square(place));
        }
        self.path.reverse();
    }

    /// Pulls the path tight like a string: keeps only squares where it has to turn.
    fn pull(&mut self, grid: &Grid, width: u32) {
        let (path, last) = (&self.path, self.path.len() - 1);
        self.corners.clear();
        self.corners.push(path[0]);
        let mut at = 0;
        while at < last {
            let clear = |to: usize| {
                let (a, b) = (path[at], path[to]);
                (grid.diagonals() || a.0 == b.0 || a.1 == b.1) && grid.clear_line(a, b, width)
            };
            let mut good = last;
            if !clear(last) {
                // Steps that double, then halve: few checks, also for long lines.
                good = at + 1;
                let mut hop = 2;
                while at + hop < last && clear(at + hop) {
                    good = at + hop;
                    hop *= 2;
                }
                let mut bad = (at + hop).min(last);
                while bad - good > 1 {
                    let middle = (good + bad) / 2;
                    if clear(middle) { good = middle } else { bad = middle }
                }
            }
            at = good;
            self.corners.push(path[at]);
        }
    }

    /// Every square from the start to the end, both included.
    pub fn path(&self) -> &[(i32, i32)] {
        &self.path
    }

    /// The few squares to walk to, one after the other in straight lines. The first is the start.
    /// Without diagonal moves, the lines only go along rows and columns.
    pub fn corners(&self) -> &[(i32, i32)] {
        &self.corners
    }

    /// What the path costs, counted in straight steps on normal squares.
    pub fn cost(&self) -> f32 {
        self.cost as f32 / STRAIGHT as f32
    }

    /// The same as a whole number, 12 for a straight step and 17 for a diagonal one.
    pub fn exact_cost(&self) -> u32 {
        self.cost
    }
}

/// The cost when nothing is in the way.
#[inline]
fn guess(diagonals: bool, a: (i32, i32), b: (i32, i32)) -> u32 {
    let (x, y) = (a.0.abs_diff(b.0), a.1.abs_diff(b.1));
    if diagonals {
        STRAIGHT * x.max(y) + (DIAGONAL - STRAIGHT) * x.min(y)
    } else {
        STRAIGHT * (x + y)
    }
}
