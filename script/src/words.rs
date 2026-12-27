//! Values that are words, like `name = "Anna"`.
//!
//! The machine code only knows numbers. So every text that a game ever has gets its own number,
//! and that is what stands in the value. The same words always have the same number, so comparing
//! them is as fast as comparing numbers. Nothing is ever taken out, so a number stays good when
//! the time goes back or when the script changes.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

#[derive(Default)]
struct Pool {
    all: Vec<Arc<str>>,
    places: HashMap<Arc<str>, u32>,
}

static POOL: LazyLock<Mutex<Pool>> = LazyLock::new(|| {
    let empty: Arc<str> = "".into();
    Mutex::new(Pool { all: vec![empty.clone()], places: [(empty, 0)].into() })
});

/// Bigger numbers are not exact any more. Words after that are lost.
const MOST: usize = 1 << 24;

fn pool() -> std::sync::MutexGuard<'static, Pool> {
    POOL.lock().unwrap_or_else(|e| e.into_inner())
}

/// The number that stands for these words. No words at all are 0.
pub fn number_of(words: &str) -> f32 {
    let mut pool = pool();
    if let Some(place) = pool.places.get(words) {
        return *place as f32;
    }
    if pool.all.len() >= MOST {
        return 0.0;
    }
    let (new, place): (Arc<str>, _) = (words.into(), pool.all.len() as u32);
    pool.all.push(new.clone());
    pool.places.insert(new, place);
    place as f32
}

/// The words behind a number.
pub fn words_of(number: f32) -> Arc<str> {
    let pool = pool();
    pool.all.get(number.max(0.0) as usize).unwrap_or(&pool.all[0]).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_have_numbers() {
        assert_eq!(number_of(""), 0.0);
        let anna = number_of("Anna");
        assert!(anna > 0.0 && anna == number_of("Anna") && anna != number_of("anna"));
        assert_eq!((&*words_of(anna), &*words_of(0.0), &*words_of(-3.0), &*words_of(9e9), &*words_of(f32::NAN)), ("Anna", "", "", "", ""));
    }
}
