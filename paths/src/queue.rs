/// More than one step can add to a key: both the cost and the guess can change by a slow diagonal.
const SLOTS: usize = 1 << 14;
const NONE: u32 = u32::MAX;

/// Gives back the smallest key first, and of equal ones the newest. All keys that wait lie close
/// together, so each has a slot of its own and nothing is ever sorted.
#[derive(Clone)]
pub struct Queue {
    /// The newest entry of each slot.
    slots: Vec<u32>,
    /// A place, and the entry before it in the same slot.
    entries: Vec<(u32, u32)>,
    /// The first of the entries that can be used again.
    free: u32,
    count: usize,
    key: u32,
}

impl Default for Queue {
    fn default() -> Self {
        Self { slots: vec![NONE; SLOTS], entries: Vec::new(), free: NONE, count: 0, key: 0 }
    }
}

impl Queue {
    pub fn clear(&mut self) {
        if self.count > 0 {
            self.slots.fill(NONE);
        }
        self.entries.clear();
        (self.free, self.count, self.key) = (NONE, 0, 0);
    }

    /// Forgets everything and begins with this one.
    pub fn start(&mut self, key: u32, place: u32) {
        self.clear();
        self.key = key;
        self.push(key, place);
    }

    /// The key must not be smaller than the last one that came out.
    #[inline]
    pub fn push(&mut self, key: u32, place: u32) {
        debug_assert!(key >= self.key && key - self.key < SLOTS as u32);
        let slot = &mut self.slots[key as usize % SLOTS];
        let entry = (place, *slot);
        if self.free == NONE {
            *slot = self.entries.len() as u32;
            self.entries.push(entry);
        } else {
            *slot = self.free;
            let old = &mut self.entries[self.free as usize];
            self.free = old.1;
            *old = entry;
        }
        self.count += 1;
    }

    #[inline]
    pub fn pop(&mut self) -> Option<(u32, u32)> {
        if self.count == 0 {
            return None;
        }
        loop {
            let slot = &mut self.slots[self.key as usize % SLOTS];
            if *slot != NONE {
                let index = *slot;
                let entry = &mut self.entries[index as usize];
                let place = entry.0;
                *slot = entry.1;
                entry.1 = self.free;
                self.free = index;
                self.count -= 1;
                return Some((self.key, place));
            }
            self.key += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smallest_first_then_newest() {
        let mut queue = Queue::default();
        queue.start(70_000, 1);
        for (key, place) in [(70_005, 2), (70_000, 3), (86_000, 4)] {
            queue.push(key, place);
        }
        assert_eq!(queue.pop(), Some((70_000, 3)));
        queue.push(70_001, 5);
        let rest: Vec<_> = std::iter::from_fn(|| queue.pop()).collect();
        assert_eq!(rest, [(70_000, 1), (70_001, 5), (70_005, 2), (86_000, 4)]);
        queue.start(3, 1);
        queue.clear();
        assert_eq!(queue.pop(), None);
        queue.start(5, 9);
        // The only one is out, and the next ones come in any order.
        assert_eq!(queue.pop(), Some((5, 9)));
        queue.push(9, 1);
        queue.push(7, 2);
        assert_eq!((queue.pop(), queue.pop()), (Some((7, 2)), Some((9, 1))));
    }
}
