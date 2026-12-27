//! Finds ways on a grid of squares.
//!
//! * [`Grid`]: where one can walk, and where it is slow.
//! * [`Finder`]: the best way for one walker from here to there.
//! * [`FlowField`]: one target and any number of followers. Each just asks for its direction.
//! * [`Space`]: from world positions to squares and back.
//!
//! All costs are whole numbers, so the answer is the same every time and on every computer.
//! A straight step costs 12 and a diagonal one 17 (17 / 12 is almost the square root of 2).

mod finder;
mod flow;
mod grid;
mod queue;

pub use finder::{Answer, Finder};
pub use flow::FlowField;
pub use grid::{Grid, WIDEST};

/// What a step costs in a normal square.
pub const STRAIGHT: u32 = 12;
pub const DIAGONAL: u32 = 17;

/// Where the grid lies in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Space {
    /// The size of a square.
    pub size: f32,
    /// The corner of square 0, 0 with the smallest x and y.
    pub origin: (f32, f32),
}

impl Space {
    /// The square at a place. It can be outside of the grid.
    pub fn square(&self, (x, y): (f32, f32)) -> (i32, i32) {
        let one = |at: f32, origin: f32| ((at - origin) / self.size).floor() as i32;
        (one(x, self.origin.0), one(y, self.origin.1))
    }

    /// The middle of a square.
    pub fn middle(&self, square: (i32, i32)) -> (f32, f32) {
        self.middle_wide(square, 1)
    }

    /// The square to ask with, for something that is `width` squares wide and has its middle at
    /// this place. See [`Grid::prepare`].
    pub fn square_wide(&self, (x, y): (f32, f32), width: u32) -> (i32, i32) {
        let back = (width.max(1) - 1) as f32 * 0.5 * self.size;
        self.square((x - back, y - back))
    }

    /// Where the middle of something wide is, when it stands on this square.
    pub fn middle_wide(&self, (x, y): (i32, i32), width: u32) -> (f32, f32) {
        let half = width.max(1) as f32 * 0.5;
        (self.origin.0 + (x as f32 + half) * self.size, self.origin.1 + (y as f32 + half) * self.size)
    }
}
