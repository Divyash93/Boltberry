//! Counts how often memory is asked for. Alone in its file, so no other test disturbs it.

use boltberry_paths::{FlowField, Finder, Grid};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

struct Counting;
static ASKED: AtomicUsize = AtomicUsize::new(0);

// Safe: only counts, and gives everything on.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ASKED.fetch_add(1, Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        unsafe { System.dealloc(at, layout) }
    }
    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ASKED.fetch_add(1, Relaxed);
        unsafe { System.realloc(at, layout, size) }
    }
}

#[global_allocator]
static MEMORY: Counting = Counting;

#[test]
fn asks_for_no_memory_after_the_first_time() {
    let mut grid = Grid::new(100, 100);
    grid.prepare(2);
    for i in 0..3000 {
        grid.set_blocked(i * 37 % 100, i * 91 % 97, i % 2 == 0);
    }
    let (mut finder, mut flow) = (Finder::new(), FlowField::new());
    let mut play = |rounds: i32| {
        for i in 0..rounds {
            grid.set_blocked(50, i % 100, i % 3 == 0);
            finder.find(&grid, (i % 100, 3), (99 - i % 100, 95), 1 + i as u32 % 2);
            flow.update(&grid, (i % 100, i % 90), 1, 3000);
        }
    };
    play(300);
    let before = ASKED.load(Relaxed);
    play(300);
    assert_eq!(ASKED.load(Relaxed) - before, 0);
}
