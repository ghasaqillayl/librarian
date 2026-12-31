//! Flat open-addressing hash table mapping ISBN -> book id.
//!
//! Written by hand (rather than using `std::HashMap`) so hashing, probing,
//! tombstones, load factor and power-of-two growth are all visible. Slots live
//! in one contiguous `Vec<Slot>`; deleted entries become `Tombstone` so probe
//! chains stay intact, and `grow()` drops tombstones by reinserting only live
//! entries into a doubled table.
//!
//! Complexity targets:
//! - `insert` / `get` / `remove`: O(1) average, O(n) worst case
//! - `hash`: O(k), k = key length

#[derive(Debug, Clone)]
enum Slot {
    Empty,
    Tombstone,
    Occupied(String, i32),
}

const MIN_SLOTS: usize = 16;
const XORCONST: u64 = 0xcbf29ce484222325;
const MULCONST: u64 = 0x100000001b3;

pub struct HashIndex {
    slots: Vec<Slot>,
    len: usize,
    tombstones: usize,
}

impl Default for HashIndex {
    fn default() -> Self {
        Self::with_capacity(16)
    }
}

impl HashIndex {
    /// Allocate at least `capacity` slots, rounded up to a power of two.
    pub fn with_capacity(capacity: usize) -> Self {
        let slots = capacity.max(MIN_SLOTS).next_power_of_two();
        Self {
            slots: (0..slots).map(|_| Slot::Empty).collect(),
            len: 0,
            tombstones: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// FNV-1a over raw bytes, masked into the power-of-two slot array.
    fn hash_for(key: &str, slots: usize) -> usize {
        let mut h = XORCONST;
        for b in key.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(MULCONST);
        }
        (h as usize) & (slots - 1)
    }

    fn idx(&self, key: &str) -> usize {
        Self::hash_for(key, self.slots.len())
    }

    /// Double the slot array (still a power of two) and reinsert only live
    /// entries, discarding tombstones. Load factor stays below 0.7 so at least
    /// one `Empty` slot always remains and every probe loop terminates.
    fn grow(&mut self) {
        let new_len = self.slots.len() * 2;
        let mut new_slots: Vec<Slot> = (0..new_len).map(|_| Slot::Empty).collect();
        for slot in self.slots.drain(..) {
            if let Slot::Occupied(key, id) = slot {
                let mut idx = Self::hash_for(&key, new_len);
                loop {
                    match &new_slots[idx] {
                        Slot::Empty => {
                            new_slots[idx] = Slot::Occupied(key, id);
                            break;
                        }
                        Slot::Tombstone | Slot::Occupied(..) => idx = (idx + 1) & (new_len - 1),
                    }
                }
            }
        }
        self.slots = new_slots;
        self.tombstones = 0;
    }

    /// Find an existing key in the current table, returning its slot index.
    fn find(&self, key: &str) -> Option<usize> {
        let mask = self.slots.len() - 1;
        let mut idx = self.idx(key);
        let mut first_tombstone = None;
        loop {
            match &self.slots[idx] {
                Slot::Empty => return None,
                Slot::Tombstone => {
                    if first_tombstone.is_none() {
                        first_tombstone = Some(idx);
                    }
                }
                Slot::Occupied(existing, _) if existing == key => return Some(idx),
                Slot::Occupied(..) => {}
            }
            idx = (idx + 1) & mask;
        }
    }

    /// Insert or replace a key. Returns the previous id, if any.
    pub fn insert(&mut self, isbn: &str, id: i32) -> Option<i32> {
        if let Some(pos) = self.find(isbn) {
            if let Slot::Occupied(_, old) = &mut self.slots[pos] {
                let previous = *old;
                *old = id;
                return Some(previous);
            }
        }

        // Grow based on occupied + tombstoned slots so probing stays short.
        if (self.len + self.tombstones + 1) * 10 >= self.slots.len() * 7 {
            self.grow();
        }

        let mask = self.slots.len() - 1;
        let mut idx = self.idx(isbn);
        let mut first_tombstone = None;
        loop {
            match &self.slots[idx] {
                Slot::Empty => {
                    if let Some(tomb) = first_tombstone {
                        idx = tomb;
                        self.tombstones -= 1;
                    }
                    self.slots[idx] = Slot::Occupied(isbn.to_string(), id);
                    self.len += 1;
                    return None;
                }
                Slot::Tombstone => {
                    if first_tombstone.is_none() {
                        first_tombstone = Some(idx);
                    }
                }
                Slot::Occupied(existing, _) if existing == isbn => {
                    let old = match std::mem::replace(&mut self.slots[idx], Slot::Empty) {
                        Slot::Occupied(_, old) => old,
                        _ => unreachable!(),
                    };
                    self.slots[idx] = Slot::Occupied(isbn.to_string(), id);
                    return Some(old);
                }
                Slot::Occupied(..) => {}
            }
            idx = (idx + 1) & mask;
        }
    }

    /// Look up a key by ISBN.
    pub fn get(&self, isbn: &str) -> Option<i32> {
        self.find(isbn).and_then(|pos| match &self.slots[pos] {
            Slot::Occupied(_, id) => Some(*id),
            _ => None,
        })
    }

    /// Remove a key, returning its id. Leaves a tombstone to preserve probe chains.
    pub fn remove(&mut self, isbn: &str) -> Option<i32> {
        let pos = self.find(isbn)?;
        match std::mem::replace(&mut self.slots[pos], Slot::Tombstone) {
            Slot::Occupied(_, id) => {
                self.len -= 1;
                self.tombstones += 1;
                Some(id)
            }
            other => {
                self.slots[pos] = other;
                None
            }
        }
    }

    /// Current load factor (`len / slots`); stays <= 0.7.
    pub fn load_factor(&self) -> f64 {
        self.len as f64 / self.slots.len() as f64
    }

    /// Number of allocated slots (always a power of two).
    pub fn capacity(&self) -> usize {
        self.slots.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacity_is_always_a_power_of_two() {
        assert_eq!(HashIndex::with_capacity(1).capacity(), 16);
        assert_eq!(HashIndex::with_capacity(10_000).capacity(), 16_384);
        assert!(HashIndex::with_capacity(100_000).capacity().is_power_of_two());
    }

    #[test]
    fn insert_get_and_update() {
        let mut h = HashIndex::default();
        assert_eq!(h.insert("9780000000001", 7), None);
        assert_eq!(h.get("9780000000001"), Some(7));
        assert_eq!(h.insert("9780000000001", 9), Some(7));
        assert_eq!(h.get("9780000000001"), Some(9));
        assert_eq!(h.len(), 1);
    }

    #[test]
    fn remove_returns_id_and_shrinks_len() {
        let mut h = HashIndex::default();
        h.insert("a", 1);
        h.insert("b", 2);
        assert_eq!(h.remove("a"), Some(1));
        assert_eq!(h.remove("a"), None);
        assert_eq!(h.get("b"), Some(2));
        assert_eq!(h.len(), 1);
    }

    #[test]
    fn collisions_are_handled_and_wrap_around() {
        let mut h = HashIndex::with_capacity(1); // 16 slots
        for i in 0..50 {
            h.insert(&format!("isbn-{i}"), i);
        }
        for i in 0..50 {
            assert_eq!(h.get(&format!("isbn-{i}")), Some(i));
        }
        assert!(h.load_factor() <= 0.7);
    }

    #[test]
    fn delete_then_insert_reuses_tombstones_and_grows() {
        let mut h = HashIndex::with_capacity(1);
        for i in 0..1000 {
            h.insert(&format!("key-{i}"), i);
        }
        for i in 0..900 {
            assert_eq!(h.remove(&format!("key-{i}")), Some(i));
        }
        for i in 1000..1600 {
            h.insert(&format!("key-{i}"), i);
        }
        for i in 900..1600 {
            assert_eq!(h.get(&format!("key-{i}")), Some(i));
        }
        for i in 0..900 {
            assert_eq!(h.get(&format!("key-{i}")), None);
        }
        assert_eq!(h.len(), 700);
        assert!(h.load_factor() <= 0.7);
    }

    #[test]
    fn many_isbns_round_trip() {
        let mut h = HashIndex::with_capacity(100_000);
        for i in 0..100_000 {
            h.insert(&format!("978{i:010}"), i);
        }
        for i in 0..100_000 {
            assert_eq!(h.get(&format!("978{i:010}")), Some(i));
        }
        assert!(h.load_factor() <= 0.7);
    }
}
