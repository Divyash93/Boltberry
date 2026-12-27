//! Measures searches and flow fields. `cargo run --release --example paths_speed`

use boltberry_paths::{Answer, FlowField, Finder, Grid};
use std::hint::black_box;
use std::time::Instant;

struct Random(u64);

impl Random {
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 32) as u32 % n
    }
}

/// Single walls in `walls` of 100 squares.
fn scattered(size: u32, walls: u32) -> Grid {
    let (mut grid, mut random) = (Grid::new(size, size), Random(99));
    for i in 0..(size * size) as i32 {
        grid.set_blocked(i % size as i32, i / size as i32, random.below(100) < walls);
    }
    grid
}

/// Rooms of 20 x 20 with a door in each wall.
fn rooms(size: u32) -> Grid {
    let mut grid = Grid::new(size, size);
    for y in 0..size as i32 {
        for x in 0..size as i32 {
            let door = |a: i32| (8..11).contains(&(a % 20));
            grid.set_blocked(x, y, x % 20 == 19 && !door(y) || y % 20 == 19 && !door(x));
        }
    }
    grid
}

/// The middle and the slowest of many times, in milliseconds.
fn show(what: &str, mut times: Vec<f64>) {
    times.sort_by(f64::total_cmp);
    let all: f64 = times.iter().sum();
    println!(
        "  {what:<34} middle {:>7.3}  average {:>7.3}  slowest {:>7.3} ms",
        times[times.len() / 2],
        all / times.len() as f64,
        times[times.len() - 1]
    );
}

fn timed(rounds: usize, mut job: impl FnMut()) -> Vec<f64> {
    job(); // the first round fetches the memory
    let time = |_| {
        let start = Instant::now();
        job();
        start.elapsed().as_secs_f64() * 1000.0
    };
    (0..rounds).map(time).collect()
}

fn main() {
    for size in [100, 500] {
        let mut mud = scattered(size, 20);
        let mut random = Random(5);
        for i in 0..(size * size) as i32 {
            mud.set_extra_cost(i % size as i32, i / size as i32, random.below(4) as u8);
        }
        let maps = [("open", Grid::new(size, size)), ("scattered walls", scattered(size, 25)), ("rooms", rooms(size)), ("walls and slow ground", mud)];
        for (name, mut grid) in maps {
            println!("{size} x {size}, {name}");
            let mut finder = Finder::new();
            let mut random = Random(1);
            let mut place = || (random.below(size) as i32, random.below(size) as i32);
            let mut found = 0;
            let times = timed(300, || {
                let (from, to) = (place(), place());
                found += (finder.find(&grid, from, to, 1) == Answer::Found) as u32;
            });
            show(&format!("one path ({found} of 301 found)"), times);

            let mut flow = FlowField::new();
            let middle = size as i32 / 2;
            let mut i = 0;
            show("whole flow field", timed(50, || {
                i += 1;
                flow.update(&grid, (middle + i % 7, middle), 1, u32::MAX);
            }));
            show("flow field, 20000 squares a frame", timed(200, || {
                i += 1;
                flow.update(&grid, (middle + i % 7, middle), 1, 20_000);
            }));

            let mut followers: Vec<(f32, f32)> = (0..10_000)
                .map(|_| (random.below(size) as f32 + 0.5, random.below(size) as f32 + 0.5))
                .collect();
            show("10000 followers ask and walk", timed(200, || {
                for (x, y) in &mut followers {
                    let (dx, dy) = flow.direction(*x as i32, *y as i32);
                    *x += dx * 0.1;
                    *y += dy * 0.1;
                }
                black_box(&followers);
            }));
            show("1000 walls change", timed(100, || {
                for _ in 0..500 {
                    let (x, y) = (random.below(size) as i32, random.below(size) as i32);
                    let blocked = grid.is_blocked(x, y);
                    grid.set_blocked(x, y, !blocked);
                    grid.set_blocked(x, y, blocked);
                }
            }));
        }
    }
}
