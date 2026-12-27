//! Compares everything with a simple and slow search that is easy to believe.

use boltberry_paths::{Answer, FlowField, Finder, Grid, Space, WIDEST};

struct Random(u64);

impl Random {
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 32) as u32 % n
    }

    fn square(&mut self, grid: &Grid) -> (i32, i32) {
        (self.below(grid.columns()) as i32, self.below(grid.rows()) as i32)
    }

    fn grid(&mut self, width: u32, extras: bool, diagonals: bool) -> Grid {
        let mut grid = Grid::new(1 + self.below(28), 1 + self.below(28));
        grid.set_diagonals(diagonals);
        let walls = self.below(if width > 1 { 15 } else { 45 });
        for y in 0..grid.rows() as i32 {
            for x in 0..grid.columns() as i32 {
                if extras && self.below(4) == 0 {
                    grid.set_extra_cost(x, y, self.below(6) as u8);
                }
                if self.below(100) < walls {
                    grid.set_blocked(x, y, true);
                }
            }
        }
        grid.prepare(width);
        grid
    }
}

/// The cost to stand here, or `None` in a wall. Looks at every covered square.
fn stand(grid: &Grid, (x, y): (i32, i32), width: i32) -> Option<u32> {
    let mut most = 0;
    for y in y..y + width {
        for x in x..x + width {
            if grid.is_blocked(x, y) {
                return None;
            }
            most = most.max(1 + grid.extra_cost(x, y) as u32);
        }
    }
    Some(most)
}

/// The cost of one step, or `None` when it is not allowed.
fn step(grid: &Grid, a: (i32, i32), b: (i32, i32), width: i32) -> Option<u32> {
    let pay = stand(grid, b, width)?;
    match (a.0.abs_diff(b.0), a.1.abs_diff(b.1)) {
        (1, 0) | (0, 1) => Some(12 * pay),
        (1, 1) if grid.diagonals() => {
            stand(grid, (a.0, b.1), width)?;
            stand(grid, (b.0, a.1), width)?;
            Some(17 * pay)
        }
        _ => None,
    }
}

/// The cost from `start` to every square, or from every square to `start`.
fn slow(grid: &Grid, start: (i32, i32), width: i32, back: bool) -> Vec<Option<u32>> {
    let (columns, rows) = (grid.columns() as i32, grid.rows() as i32);
    let mut cost = vec![None; (columns * rows) as usize];
    cost[(start.1 * columns + start.0) as usize] = Some(0);
    let mut changed = true;
    while changed {
        changed = false;
        for y in 0..rows {
            for x in 0..columns {
                for (dx, dy) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (dx, dy))) {
                    let other = (x + dx, y + dy);
                    if !grid.contains(other.0, other.1) {
                        continue;
                    }
                    let step = if back { step(grid, (x, y), other, width) } else { step(grid, other, (x, y), width) };
                    let Some(new) = cost[(other.1 * columns + other.0) as usize].zip(step).map(|(a, b)| a + b) else {
                        continue;
                    };
                    let old = &mut cost[(y * columns + x) as usize];
                    if old.is_none_or(|old| new < old) {
                        *old = Some(new);
                        changed = true;
                    }
                }
            }
        }
    }
    cost
}

/// Moves something along a straight line in tiny steps and looks what it touches.
fn line_touches_wall(grid: &Grid, a: (i32, i32), b: (i32, i32), width: i32) -> bool {
    let steps = 400;
    (0..=steps).any(|i| {
        let at = |a: i32, b: i32| a as f64 + (b - a) as f64 * i as f64 / steps as f64;
        let (x, y) = (at(a.0, b.0), at(a.1, b.1));
        let (tiny, w) = (1e-6, width as f64);
        let mut squares = ((x + tiny).floor() as i32..=(x + w - tiny).floor() as i32)
            .flat_map(|sx| ((y + tiny).floor() as i32..=(y + w - tiny).floor() as i32).map(move |sy| (sx, sy)));
        squares.any(|(x, y)| grid.is_blocked(x, y))
    })
}

fn check_path(grid: &Grid, finder: &Finder, from: (i32, i32), width: i32) {
    let path = finder.path();
    assert_eq!(path[0], from);
    let cost: u32 = path.windows(2).map(|s| step(grid, s[0], s[1], width).expect("a step into a wall")).sum();
    assert_eq!(cost, finder.exact_cost());
    let corners = finder.corners();
    assert_eq!((corners[0], corners.last()), (from, path.last()));
    let length = |squares: &[(i32, i32)]| -> f64 {
        squares.windows(2).map(|s| ((s[0].0 - s[1].0) as f64).hypot((s[0].1 - s[1].1) as f64)).sum()
    };
    assert!(length(corners) <= length(path) + 1e-9);
    for line in corners.windows(2) {
        assert!(grid.diagonals() || line[0].0 == line[1].0 || line[0].1 == line[1].1);
        // The start may be inside of a wall.
        if line[0] != from || stand(grid, from, width).is_some() {
            assert!(!line_touches_wall(grid, line[0], line[1], width), "{line:?} touches a wall");
        }
    }
}

fn guess(grid: &Grid, a: (i32, i32), b: (i32, i32)) -> u32 {
    let (x, y) = (a.0.abs_diff(b.0), a.1.abs_diff(b.1));
    if grid.diagonals() { 12 * x.max(y) + 5 * x.min(y) } else { 12 * (x + y) }
}

#[test]
fn paths_cost_the_same_as_in_the_slow_search() {
    let mut random = Random(42);
    let mut finder = Finder::new();
    let (mut found, mut nearest) = (0, 0);
    for round in 0..2400 {
        let width = 1 + (round / 4 % 3) as u32;
        let grid = random.grid(width, round % 2 == 0, round % 4 < 2 || round % 3 == 0);
        let (from, to) = (random.square(&grid), random.square(&grid));
        let all = slow(&grid, from, width as i32, false);
        let cost = |s: (i32, i32)| all[(s.1 * grid.columns() as i32 + s.0) as usize];
        let answer = finder.find(&grid, from, to, width);
        check_path(&grid, &finder, from, width as i32);
        let end = *finder.path().last().unwrap();
        assert_eq!(cost(end), Some(finder.exact_cost()), "round {round}");
        if let Some(best) = cost(to).filter(|_| stand(&grid, to, width as i32).is_some()) {
            assert_eq!((answer, finder.exact_cost()), (Answer::Found, best), "round {round}");
            found += 1;
        } else {
            assert_eq!(answer, Answer::Nearest, "round {round}");
            if stand(&grid, to, width as i32).is_some() {
                // No square that can be reached is nearer.
                let reached = |i: usize| (i as i32 % grid.columns() as i32, i as i32 / grid.columns() as i32);
                let best = (0..all.len()).filter(|i| all[*i].is_some()).map(|i| guess(&grid, reached(i), to)).min();
                assert_eq!(Some(guess(&grid, end, to)), best);
            }
            nearest += 1;
        }
        // Bit by bit it is the same path.
        let whole = finder.path().to_vec();
        finder.start(&grid, from, to, width);
        let again = std::iter::repeat_with(|| finder.work(&grid, 7)).flatten().next();
        assert_eq!((again, finder.path()), (Some(answer), &whole[..]));
    }
    assert!(found > 800 && nearest > 400, "{found} {nearest}");
}

#[test]
fn flow_fields_cost_the_same_and_lead_to_the_target() {
    let mut random = Random(7);
    let mut flow = FlowField::new();
    let mut straight = 0;
    for round in 0..1200 {
        let width = 1 + (round / 4 % 3) as u32;
        let grid = random.grid(width, round % 2 == 0, round % 4 < 2 || round % 3 == 0);
        let target = random.square(&grid);
        while !flow.update(&grid, target, width, 50) {}
        if stand(&grid, target, width as i32).is_none() {
            let other = flow.target();
            assert!(other == target || stand(&grid, other, width as i32).is_some());
            continue;
        }
        let all = slow(&grid, target, width as i32, true);
        for y in 0..grid.rows() as i32 {
            for x in 0..grid.columns() as i32 {
                let best = all[(y * grid.columns() as i32 + x) as usize];
                let (dx, dy) = flow.direction(x, y);
                let length = dx.hypot(dy);
                if stand(&grid, (x, y), width as i32).is_none() {
                    // In a wall. Only a direction towards an open square is of use.
                    assert!(length == 0.0 || (length - 1.0).abs() < 1e-5);
                    continue;
                }
                assert_eq!(flow.exact_distance(x, y), best, "round {round} at {x} {y}");
                let (tx, ty) = ((target.0 - x) as f32, (target.1 - y) as f32);
                if best.is_none() || (x, y) == target {
                    assert_eq!((dx, dy), (0.0, 0.0));
                    continue;
                }
                assert!((length - 1.0).abs() < 1e-5);
                let sees = (dx * ty - dy * tx).abs() < 1e-3 && dx * tx + dy * ty > 0.0;
                if sees && !line_touches_wall(&grid, (x, y), target, width as i32) {
                    assert!(grid.diagonals() || dx == 0.0 || dy == 0.0);
                    straight += (dx.abs() != dy.abs() && dx != 0.0 && dy != 0.0) as u32;
                    continue;
                }
                // Otherwise it is the step to the best neighbour.
                let next = (x + dx.round() as i32, y + dy.round() as i32);
                let cost = step(&grid, (x, y), next, width as i32).expect("a step into a wall");
                let rest = all[(next.1 * grid.columns() as i32 + next.0) as usize].unwrap();
                assert_eq!(Some(rest + cost), best, "round {round} at {x} {y}");
            }
        }
    }
    assert!(straight > 400, "{straight}");
}

#[test]
fn changed_grids_are_like_new_ones() {
    let mut random = Random(3);
    for _ in 0..60 {
        let mut grid = Grid::new(20, 14);
        grid.prepare(4);
        for _ in 0..150 {
            let (x, y) = random.square(&grid);
            match random.below(3) {
                0 => grid.set_blocked(x, y, true),
                1 => grid.set_blocked(x, y, false),
                _ => grid.set_extra_cost(x, y, random.below(4) as u8),
            }
        }
        let mut new = Grid::new(20, 14);
        for y in 0..14 {
            for x in 0..20 {
                new.set_extra_cost(x, y, grid.extra_cost(x, y));
                new.set_blocked(x, y, grid.is_blocked(x, y));
            }
        }
        new.prepare(4);
        let (mut a, mut b) = (FlowField::new(), FlowField::new());
        for width in 1..=4 {
            let target = random.square(&grid);
            a.update(&grid, target, width, u32::MAX);
            b.update(&new, target, width, u32::MAX);
            for y in 0..14 {
                for x in 0..20 {
                    assert_eq!(grid.is_open(x, y, width), stand(&grid, (x, y), width as i32).is_some());
                    assert_eq!(a.exact_distance(x, y), b.exact_distance(x, y));
                    assert_eq!(a.direction(x, y), b.direction(x, y));
                }
            }
        }
    }
}

#[test]
fn starts_and_targets_in_walls_or_outside() {
    let mut grid = Grid::new(10, 10);
    let mut finder = Finder::new();
    assert_eq!(finder.find(&grid, (-1, 0), (5, 5), 1), Answer::None);
    assert!(finder.path().is_empty() && finder.corners().is_empty());
    assert_eq!(finder.find(&grid, (0, 0), (50, 5), 1), Answer::Nearest);
    assert_eq!(finder.path().last(), Some(&(9, 5)));
    assert_eq!(finder.find(&grid, (3, 3), (3, 3), 1), Answer::Found);
    assert_eq!((finder.path(), finder.cost()), (&[(3, 3)][..], 0.0));

    grid.set_blocked(2, 2, true);
    grid.set_blocked(7, 7, true);
    assert_eq!(finder.find(&grid, (2, 2), (7, 7), 1), Answer::Nearest, "out of a wall, next to a wall");
    let end = *finder.path().last().unwrap();
    assert_eq!(end.0.abs_diff(7) + end.1.abs_diff(7), 1);

    // Everything is a wall.
    for i in 0..100 {
        grid.set_blocked(i % 10, i / 10, true);
    }
    assert_eq!(finder.find(&grid, (1, 1), (8, 8), 1), Answer::Nearest);
    assert_eq!(finder.path(), [(1, 1)]);
    let mut flow = FlowField::new();
    assert!(flow.update(&grid, (5, 5), 1, 1));
    assert_eq!((flow.direction(1, 1), flow.distance(1, 1)), ((0.0, 0.0), None));
    assert_eq!(flow.direction(-5, 900), (0.0, 0.0));
}

#[test]
fn wide_things_need_a_prepared_grid_and_wide_gaps() {
    let mut grid = Grid::new(30, 11);
    for y in 0..11 {
        grid.set_blocked(15, y, !(4..6).contains(&y));
    }
    let mut finder = Finder::new();
    assert_eq!(finder.find(&grid, (0, 0), (25, 0), 2), Answer::None);
    grid.prepare(99);
    assert_eq!(finder.find(&grid, (0, 0), (25, 0), WIDEST + 1), Answer::None);
    assert_eq!(finder.find(&grid, (0, 0), (25, 0), 1), Answer::Found);
    assert_eq!(finder.find(&grid, (0, 0), (25, 0), 2), Answer::Found);
    assert!(finder.path().contains(&(15, 4)));
    assert_eq!(finder.find(&grid, (0, 0), (25, 0), 3), Answer::Nearest);
}

#[test]
fn limits_and_changes_while_searching() {
    let mut grid = Grid::new(60, 60);
    let mut finder = Finder::new();
    finder.limit = 20;
    assert_eq!(finder.find(&grid, (0, 0), (59, 30), 1), Answer::Nearest);
    assert!(finder.path().len() > 5);
    finder.limit = u32::MAX;
    finder.start(&grid, (0, 30), (59, 30), 1);
    assert_eq!(finder.work(&grid, 40), None);
    assert!(finder.is_busy());
    // A wall falls onto the squares that were already seen.
    for y in 1..60 {
        grid.set_blocked(20, y, true);
    }
    let mut rounds = 0;
    let answer = loop {
        rounds += 1;
        if let Some(answer) = finder.work(&grid, 40) {
            break answer;
        }
    };
    assert_eq!(answer, Answer::Found);
    assert!(rounds > 5 && finder.path().contains(&(20, 0)));
    check_path(&grid, &finder, (0, 30), 1);

    // Another grid in the middle of a search does no harm.
    finder.start(&grid, (0, 30), (59, 30), 1);
    assert_eq!(finder.work(&Grid::new(5, 5), 40), Some(Answer::None));

    // A flow field for a target that never stands still, with little time in each frame.
    let mut flow = FlowField::new();
    let mut fields = 0;
    for frame in 0..200 {
        let before = flow.target();
        flow.update(&grid, (frame % 60, 10), 1, 700);
        fields += (flow.target() != before) as u32;
    }
    assert!(fields > 25, "{fields}");
    // The wave can stop early.
    flow.reach = 10;
    flow.update(&grid, (40, 40), 1, u32::MAX);
    assert_eq!((flow.distance(45, 40), flow.distance(55, 40)), (Some(5.0), None));
}

#[test]
fn slow_ground_is_walked_around() {
    let mut grid = Grid::new(20, 20);
    for y in 0..19 {
        grid.set_extra_cost(10, y, 254);
    }
    let mut finder = Finder::new();
    finder.find(&grid, (0, 0), (19, 0), 1);
    assert!(finder.path().contains(&(10, 19)));
    // The pulled path does not take a short cut through the mud either.
    for line in finder.corners().windows(2) {
        let one_step = line[0].0.abs_diff(line[1].0).max(line[0].1.abs_diff(line[1].1)) == 1;
        assert!(one_step || grid.clear_line(line[0], line[1], 1));
    }
}

#[test]
fn world_places_and_squares() {
    let space = Space { size: 32.0, origin: (-100.0, 50.0) };
    assert_eq!(space.square((-100.0, 50.0)), (0, 0));
    assert_eq!(space.square((-101.0, 113.9)), (-1, 1));
    assert_eq!(space.middle((0, 0)), (-84.0, 66.0));
    for width in 1..5 {
        for square in [(0, 0), (-3, 7), (100, 2)] {
            assert_eq!(space.square_wide(space.middle_wide(square, width), width), square);
        }
    }
    assert_eq!(space.middle_wide((0, 0), 2), (-68.0, 82.0));
}
