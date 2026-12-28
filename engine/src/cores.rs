//! Work on all cores of the computer. A few helpers wait for work and never end.
//!
//! What comes out must never depend on how many cores there are or who was faster, or a game
//! could not go back in time. So whoever uses this cuts the work into parts by looking at the work
//! only, and no part looks at what another one does.
//!
//! In a browser there is one core, and nothing may wait there. So all parts are done one by one.

use std::any::Any;
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicPtr, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// So long a helper looks for new work before it goes to sleep. Waking up takes longer than most
/// parts of the physics.
const AWAKE: Duration = Duration::from_micros(60);

const BROWSER: bool = cfg!(target_arch = "wasm32");

struct Team {
    helpers: usize,
    /// Only one at a time gives out work. Another one, or a part itself, does its work alone.
    giver: Mutex<()>,
    /// The number of the work in the upper half, and how many parts nobody took yet in the lower.
    left: AtomicU64,
    count: AtomicUsize,
    finished: AtomicUsize,
    /// A function that does one part, and what it is given.
    call: AtomicPtr<()>,
    data: AtomicPtr<()>,
    panic: Mutex<Option<Box<dyn Any + Send>>>,
    sleepers: AtomicUsize,
    bed: Mutex<()>,
    bell: Condvar,
}

type Call = unsafe fn(*const (), usize);

thread_local! {
    static ALONE: Cell<bool> = const { Cell::new(false) };
}

fn team() -> &'static Team {
    static TEAM: OnceLock<&'static Team> = OnceLock::new();
    TEAM.get_or_init(|| {
        // One stays free for everything else, like the sound and other programs.
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        let cores = std::env::var("BOLTBERRY_CORES").ok().and_then(|n| n.parse().ok()).unwrap_or(cores.saturating_sub(1).min(16)).clamp(1, 64);
        let team: &'static Team = Box::leak(Box::new(Team {
            helpers: cores - 1,
            giver: Mutex::new(()),
            left: AtomicU64::new(0),
            count: AtomicUsize::new(0),
            finished: AtomicUsize::new(0),
            call: AtomicPtr::new(std::ptr::null_mut()),
            data: AtomicPtr::new(std::ptr::null_mut()),
            panic: Mutex::new(None),
            sleepers: AtomicUsize::new(0),
            bed: Mutex::new(()),
            bell: Condvar::new(),
        }));
        for i in 1..cores {
            let made = std::thread::Builder::new().name(format!("core {i}")).spawn(|| team.help());
            // Then there is one helper less. The others do its parts.
            made.map(drop).unwrap_or_default();
        }
        team
    })
}

impl Team {
    /// Does parts until there are none left.
    fn work(&self) {
        loop {
            let left = self.left.load(Acquire);
            if left as u32 == 0 {
                return;
            }
            let (count, call, data) = (self.count.load(Relaxed), self.call.load(Relaxed), self.data.load(Relaxed));
            // If this works, it is still the same work, so what was read belongs to it: new work is
            // only given out when all parts of the old one are finished.
            if self.left.compare_exchange(left, left - 1, AcqRel, Relaxed).is_err() {
                continue;
            }
            let part = count - left as u32 as usize;
            // Safe: `each` put both there, and waits until this part is finished.
            let done = catch_unwind(AssertUnwindSafe(|| unsafe { std::mem::transmute::<*mut (), Call>(call)(data, part) }));
            if let Err(e) = done {
                *self.panic.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
            }
            self.finished.fetch_add(1, Release);
        }
    }

    fn help(&self) {
        loop {
            self.work();
            let begun = Instant::now();
            let nothing = || self.left.load(SeqCst) as u32 == 0;
            while nothing() {
                if begun.elapsed() < AWAKE {
                    (0..40).for_each(|_| std::hint::spin_loop());
                    continue;
                }
                let mut bed = self.bed.lock().unwrap();
                self.sleepers.fetch_add(1, SeqCst);
                while nothing() {
                    bed = self.bell.wait(bed).unwrap();
                }
                self.sleepers.fetch_sub(1, SeqCst);
            }
        }
    }
}

/// Calls `f` once for each of them, on all cores, and comes back when all are done. `f` also gets
/// its place in the list.
pub fn each<T: Send>(items: &mut [T], f: impl Fn(usize, &mut T) + Sync) {
    let alone = |items: &mut [T]| items.iter_mut().enumerate().for_each(|(i, item)| f(i, item));
    if BROWSER || items.len() < 2 || ALONE.get() {
        return alone(items);
    }
    let team = team();
    let Some(giver) = (team.helpers > 0).then(|| team.giver.try_lock().ok()).flatten() else {
        return alone(items);
    };

    struct Given<T, F> {
        items: *mut T,
        f: F,
    }
    unsafe fn one<T, F: Fn(usize, &mut T)>(given: *const (), i: usize) {
        // Safe: `each` waits, so both are still there. Every part is taken once, so nobody else has it.
        unsafe {
            let given = &*given.cast::<Given<T, F>>();
            (given.f)(i, &mut *given.items.add(i));
        }
    }
    fn call_of<T, F: Fn(usize, &mut T)>(_: &Given<T, F>) -> Call {
        one::<T, F>
    }
    let given = Given { items: items.as_mut_ptr(), f: &f };
    team.count.store(items.len(), Relaxed);
    team.call.store(call_of(&given) as *mut (), Relaxed);
    team.data.store((&raw const given).cast_mut().cast(), Relaxed);
    team.finished.store(0, Relaxed);
    let number = (team.left.load(Relaxed) >> 32) as u32;
    team.left.store((number.wrapping_add(1) as u64) << 32 | items.len() as u64, SeqCst);
    if team.sleepers.load(SeqCst) > 0 {
        drop(team.bed.lock().unwrap());
        team.bell.notify_all();
    }
    team.work();
    let mut turns = 0u32;
    while team.finished.load(Acquire) < items.len() {
        turns += 1;
        // When other programs need the cores, the one that is waited for must get a chance.
        if turns > 2000 { std::thread::yield_now() } else { std::hint::spin_loop() }
    }
    let panic = team.panic.lock().unwrap_or_else(|e| e.into_inner()).take();
    drop(giver);
    if let Some(panic) = panic {
        resume_unwind(panic);
    }
}

/// Everything in here is done by one core. To compare, and for tests.
pub fn alone<T>(f: impl FnOnce() -> T) -> T {
    let before = ALONE.replace(true);
    let done = catch_unwind(AssertUnwindSafe(f));
    ALONE.set(before);
    done.unwrap_or_else(|e| resume_unwind(e))
}

/// How many cores do the work.
pub fn count() -> usize {
    if BROWSER { 1 } else { team().helpers + 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_is_done_once() {
        for round in 0..20_000usize {
            let mut all: Vec<usize> = vec![0; round % 40];
            each(&mut all, |i, n| *n += i + round);
            assert!(all.iter().enumerate().all(|(i, n)| *n == i + round), "{round}: {all:?}");
            if round % 5000 == 0 {
                // Now they sleep.
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    #[test]
    fn parts_can_have_parts_and_others_can_ask_too() {
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    for _ in 0..500 {
                        let mut all = vec![vec![1u32; 50]; 20];
                        each(&mut all, |_, inner| each(inner, |i, n| *n += i as u32));
                        assert!(all.iter().all(|a| a.iter().sum::<u32>() == 50 + 49 * 25));
                    }
                });
            }
        });
    }

    #[test]
    fn a_mistake_in_a_part_reaches_the_one_who_asked() {
        let asked = || each(&mut [0; 30], |i, _| assert!(i != 17, "part 17"));
        let old = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let done = catch_unwind(asked);
        std::panic::set_hook(old);
        assert!(done.is_err());
        // And the next one is fine again.
        every_part_is_done_once();
    }
}
