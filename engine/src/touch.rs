//! Finds which berries touch, without checking every berry against every other.
//!
//! The world is cut into squares as wide as the touching distance, so a berry can only
//! touch berries in its own square and the 8 around it. The squares repeat like wallpaper:
//! far apart places can share a square, which only costs an extra distance check. That way
//! the world has no edges and one berry flying far away does not slow anything down.

/// Where berries are: all x, then all y. Both lists are equally long.
type Places<'a> = [&'a [f32]; 2];

fn each<'a>([x, y]: Places<'a>) -> impl DoubleEndedIterator<Item = (f32, f32)> + ExactSizeIterator + Clone + 'a {
    x.iter().copied().zip(y.iter().copied())
}

#[derive(Clone, Copy, Default)]
struct Spot {
    x: f32,
    y: f32,
    row: u32,
}

/// Working space, kept between frames so nothing is allocated while playing.
#[derive(Default)]
pub(crate) struct Grid {
    /// `spots[starts[s]..starts[s + 1]]` are the berries in square `s`.
    starts: Vec<u32>,
    spots: Vec<Spot>,
    square_of: Vec<u32>,
    squares: Squares,
}

/// Turns a place into a square number.
#[derive(Clone, Copy, Default)]
struct Squares {
    per_unit: f32,
    mask_x: u32,
    mask_y: u32,
    bits_x: u32,
}

impl Squares {
    fn new(count: usize, reach: f32) -> Self {
        // At least 4 squares each way, so the 9 squares around a berry are all different.
        let bits = (count * 2).next_power_of_two().max(16).ilog2();
        let bits_x = bits.div_ceil(2);
        Self {
            // Slightly wide, so rounding can not put touching berries two squares apart.
            per_unit: 1.0 / (reach * 1.01),
            mask_x: (1 << bits_x) - 1,
            mask_y: (1 << (bits - bits_x)) - 1,
            bits_x,
        }
    }

    fn column_and_line(&self, x: f32, y: f32) -> (u32, u32) {
        let whole = |v: f32| (v * self.per_unit).floor() as i32 as u32;
        (whole(x) & self.mask_x, whole(y) & self.mask_y)
    }

    fn number(&self, column: u32, line: u32) -> usize {
        ((column & self.mask_x) | ((line & self.mask_y) << self.bits_x)) as usize
    }

    fn total(&self) -> usize {
        (self.mask_x as usize + 1) * (self.mask_y as usize + 1)
    }
}

fn close(ax: f32, ay: f32, bx: f32, by: f32, reach_squared: f32) -> bool {
    let (dx, dy) = (ax - bx, ay - by);
    dx * dx + dy * dy <= reach_squared
}

impl Grid {
    fn build(&mut self, places: Places, reach: f32) {
        self.squares = Squares::new(places[0].len(), reach);
        let squares = self.squares;
        self.starts.clear();
        self.starts.resize(squares.total() + 1, 0);
        self.square_of.clear();
        self.square_of.extend(each(places).map(|(x, y)| {
            let (column, line) = squares.column_and_line(x, y);
            squares.number(column, line) as u32
        }));
        for &s in &self.square_of {
            self.starts[s as usize] += 1;
        }
        let mut sum = 0;
        for start in &mut self.starts {
            sum += *start;
            *start = sum;
        }
        // Each start now holds the end of its square. Filling backwards turns it into the start.
        self.spots.resize(places[0].len(), Spot::default());
        for (row, (x, y)) in each(places).enumerate().rev() {
            let start = &mut self.starts[self.square_of[row] as usize];
            *start -= 1;
            self.spots[*start as usize] = Spot { x, y, row: row as u32 };
        }
    }

    /// Everything in `count` squares next to each other on one line. They sit together in
    /// memory, except where the wallpaper repeats: then the rest is in the second list.
    fn strip(&self, first: u32, count: u32, line: u32) -> [&[Spot]; 2] {
        let squares = self.squares;
        let part = |from: u32, to: u32| {
            let from = self.starts[squares.number(from, line)] as usize;
            &self.spots[from..self.starts[squares.number(to, line) + 1] as usize]
        };
        let first = first & squares.mask_x;
        let last = first + count - 1;
        if last <= squares.mask_x {
            [part(first, last), &[]]
        } else {
            [part(first, squares.mask_x), part(0, last & squares.mask_x)]
        }
    }

    /// Touching pairs between two lists.
    pub fn between(
        &mut self,
        a: Places,
        b: Places,
        reach: f32,
        found: &mut Vec<(usize, usize)>,
    ) {
        if a[0].is_empty() || b[0].is_empty() || reach <= 0.0 {
            return;
        }
        let near = reach * reach;
        // One player against many coins: just check them all.
        if a[0].len().min(b[0].len()) <= 4 {
            for (i, (px, py)) in each(a).enumerate() {
                for (j, (qx, qy)) in each(b).enumerate() {
                    if close(px, py, qx, qy, near) {
                        found.push((i, j));
                    }
                }
            }
            return;
        }
        let swapped = a[0].len() < b[0].len();
        let (few, many) = if swapped { (a, b) } else { (b, a) };
        self.build(few, reach);
        for (i, (x, y)) in each(many).enumerate() {
            let (column, line) = self.squares.column_and_line(x, y);
            for line in [line.wrapping_sub(1), line, line + 1] {
                for others in self.strip(column.wrapping_sub(1), 3, line) {
                    for q in others {
                        if close(x, y, q.x, q.y, near) {
                            let j = q.row as usize;
                            found.push(if swapped { (j, i) } else { (i, j) });
                        }
                    }
                }
            }
        }
    }

    /// Touching pairs inside one list. Each pair comes once, with the lower row first.
    pub fn within(&mut self, places: Places, reach: f32, found: &mut Vec<(usize, usize)>) {
        if places[0].len() < 2 || reach <= 0.0 {
            return;
        }
        let near = reach * reach;
        self.build(places, reach);
        let squares = self.squares;
        for line in 0..=squares.mask_y {
            for column in 0..=squares.mask_x {
                let own = squares.number(column, line);
                let own = (self.starts[own + 1] - self.starts[own]) as usize;
                if own == 0 {
                    continue;
                }
                // Only half of the neighbours: the other half look at us.
                let [here, wrapped] = self.strip(column, 2, line);
                let [above, above_wrapped] = self.strip(column.wrapping_sub(1), 3, line + 1);
                for (i, p) in here[..own].iter().enumerate() {
                    for others in [&here[i + 1..], above, wrapped, above_wrapped] {
                        for q in others {
                            if close(p.x, p.y, q.x, q.y, near) {
                                let (i, j) = (p.row.min(q.row), p.row.max(q.row));
                                found.push((i as usize, j as usize));
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Random(u32);

    impl Random {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            self.0 as f32 / u32::MAX as f32
        }

        fn places(&mut self, count: usize, spread: f32) -> [Vec<f32>; 2] {
            [(); 2].map(|_| (0..count).map(|_| (self.next() - 0.5) * spread).collect())
        }
    }

    fn view(places: &[Vec<f32>; 2]) -> Places<'_> {
        [&places[0], &places[1]]
    }

    /// The slow, obviously right way.
    fn check_all(a: Places, b: Places, reach: f32, same: bool) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        for (i, (px, py)) in each(a).enumerate() {
            for (j, (qx, qy)) in each(b).enumerate().skip(if same { i + 1 } else { 0 }) {
                if close(px, py, qx, qy, reach * reach) {
                    found.push((i, j));
                }
            }
        }
        found
    }

    #[test]
    fn finds_exactly_the_same_pairs_as_checking_everything() {
        let mut random = Random(99);
        let mut grid = Grid::default();
        let mut found = Vec::new();
        let mut total = 0;
        for (count_a, count_b) in [(1, 300), (5, 5), (40, 300), (300, 40), (500, 500)] {
            for spread in [1.0, 30.0, 300.0, 5000.0] {
                for reach in [0.5, 3.0, 20.0] {
                    let mut a = random.places(count_a, spread);
                    let b = random.places(count_b, spread);
                    a[0][0] = 1.0e9; // one flew far away
                    found.clear();
                    grid.between(view(&a), view(&b), reach, &mut found);
                    found.sort();
                    assert_eq!(found, check_all(view(&a), view(&b), reach, false));
                    total += found.len();

                    found.clear();
                    grid.within(view(&b), reach, &mut found);
                    found.sort();
                    assert_eq!(found, check_all(view(&b), view(&b), reach, true));
                    total += found.len();
                }
            }
        }
        assert!(total > 1000, "the test must really find pairs");
    }

    #[test]
    fn broken_numbers_do_not_crash_it() {
        let mut places = Random(5).places(20, 10.0);
        places[0][3] = f32::NAN;
        places[1][4] = f32::INFINITY;
        places[0][5] = f32::NEG_INFINITY;
        let (mut grid, mut found) = (Grid::default(), Vec::new());
        grid.within(view(&places), 1.0, &mut found);
        grid.between(view(&places), view(&places), 1.0, &mut found);
        assert!(found.iter().all(|&(i, j)| ![3, 4, 5].contains(&i) && ![3, 4, 5].contains(&j)));
    }
}
