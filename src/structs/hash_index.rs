//! Separate-chaining hash table mapping ISBN -> book id.
//!
//! Built by hand (rather than using `std::HashMap`) so the hashing function,
//! collision handling and load factor are all visible and explainable.
//!
//! Complexity targets:
//! - `insert` / `get` / `remove`: O(1) average, O(n) worst case
//! - `hash`: O(k), k = key length

/// A hash table with one `Vec` bucket per slot.

const XORCONST: u64 = 0xcbf29ce484222325;
const MULCONST: u64 = 0x100000001b3;

pub struct HashIndex {
    buckets: Vec<Vec<(String, i32)>>,
    len: usize,
}

impl Default for HashIndex {
    fn default() -> Self {
        Self::with_capacity(16)
    }
}

impl HashIndex {
    /// Allocate at least one bucket. (Already implemented — scaffolding.)
    pub fn with_capacity(capacity: usize) -> Self {
        let slots = capacity.max(1);
        Self {
            buckets: (0..slots).map(|_| Vec::new()).collect(),
            len: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// FNV-1a over the raw bytes, then modulo the given bucket count.
    fn hash_for(key: &str, slots: usize) -> usize {
        let mut h: u64 = XORCONST;
        for b in key.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(MULCONST);
        }

        (h as usize) % slots
    }

    /// FNV-1a over the raw bytes, then modulo the bucket count.
    fn hash(&self, key: &str) -> usize {
        Self::hash_for(key, self.buckets.len())
    }

    /// Double the bucket array and rehash every existing entry into it.
    fn grow(&mut self) {
        let new_slots = self.buckets.len() * 2;
        let mut new_buckets: Vec<Vec<(String, i32)>> =
            (0..new_slots).map(|_| Vec::new()).collect();
        for bucket in self.buckets.drain(..) {
            for (k, v) in bucket {
                let idx = Self::hash_for(&k, new_slots);
                new_buckets[idx].push((k, v));
            }
        }
        self.buckets = new_buckets;
    }

    /// Insert or replace a key. Returns the previous id, if any.
    pub fn insert(&mut self, isbn: &str, id: i32) -> Option<i32> {
        let h = self.hash(isbn);
        if let Some(t) = self.buckets[h].iter_mut().find(|x| x.0 == isbn) {
            let o = t.1;
            t.1 = id;
            return Some(o);
        }

        // Grow when load factor would exceed 0.75, then re-hash into the new table.
        let idx = if (self.len + 1) * 4 > self.buckets.len() * 3 {
            self.grow();
            self.hash(isbn)
        } else {
            h
        };
        self.buckets[idx].push((isbn.to_string(), id));
        self.len += 1;
        None
    }

    /// Look up a key by ISBN.
    pub fn get(&self, isbn: &str) -> Option<i32> {
        let h = self.hash(isbn);
        self.buckets
            .get(h)
            .and_then(|bucket| bucket.iter().find(|x| x.0 == isbn))
            .map(|x| x.1)
    }

    /// Remove a key, returning its id.
    pub fn remove(&mut self, isbn: &str) -> Option<i32> {
        let h = self.hash(isbn);
        let bucket = self.buckets.get_mut(h)?;
        let pos = bucket.iter().position(|x| x.0 == isbn)?;
        let (_, id) = bucket.swap_remove(pos);
        self.len -= 1;
        Some(id)
    }

    /// Current load factor (`len / slots`).
    pub fn load_factor(&self) -> f64 {
        self.len as f64 / self.buckets.len() as f64
    }

    /// Number of buckets currently allocated.
    pub fn capacity(&self) -> usize {
        self.buckets.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(h.len(), 1);
        assert_eq!(h.get("b"), Some(2));
    }

    #[test]
    fn collisions_are_handled() {
        // One bucket forces every key into the same chain.
        let mut h = HashIndex::with_capacity(1);
        for i in 0..50 {
            h.insert(&format!("isbn-{i}"), i);
        }
        for i in 0..50 {
            assert_eq!(h.get(&format!("isbn-{i}")), Some(i));
        }
        assert_eq!(h.len(), 50);
    }

    #[test]
    fn missing_keys_return_none() {
        let h = HashIndex::default();
        assert_eq!(h.get("missing"), None);
    }

    #[test]
    fn is_empty_tracks_inserts_and_removals() {
        let mut h = HashIndex::default();
        assert!(h.is_empty());
        assert_eq!(h.insert("a", 1), None);
        assert!(!h.is_empty());
        assert_eq!(h.remove("a"), Some(1));
        assert!(h.is_empty());
        assert_eq!(h.len(), 0);
    }

    #[test]
    fn update_only_affects_the_matching_key_in_a_collision_chain() {
        let mut h = HashIndex::with_capacity(1);
        h.insert("a", 1);
        h.insert("b", 2);
        h.insert("c", 3);
        assert_eq!(h.insert("b", 20), Some(2));
        assert_eq!(h.len(), 3);
        assert_eq!(h.get("a"), Some(1));
        assert_eq!(h.get("b"), Some(20));
        assert_eq!(h.get("c"), Some(3));
    }

    #[test]
    fn remove_from_collision_chain_keeps_other_keys() {
        let mut h = HashIndex::with_capacity(1);
        for (i, key) in ["a", "b", "c", "d"].iter().enumerate() {
            h.insert(key, i as i32);
        }
        assert_eq!(h.remove("b"), Some(1));
        assert_eq!(h.remove("d"), Some(3));
        assert_eq!(h.len(), 2);
        assert_eq!(h.get("a"), Some(0));
        assert_eq!(h.get("c"), Some(2));
        assert_eq!(h.get("b"), None);
        assert_eq!(h.get("d"), None);
    }

    #[test]
    fn reinsert_after_remove() {
        let mut h = HashIndex::default();
        h.insert("9780000000001", 7);
        assert_eq!(h.remove("9780000000001"), Some(7));
        assert_eq!(h.get("9780000000001"), None);
        assert_eq!(h.insert("9780000000001", 42), None);
        assert_eq!(h.get("9780000000001"), Some(42));
        assert_eq!(h.len(), 1);
    }

    #[test]
    fn distinct_keys_with_same_bytes_and_empty_key() {
        let mut h = HashIndex::default();
        h.insert("ab", 1);
        h.insert("ba", 2);
        h.insert("", 3);
        assert_eq!(h.len(), 3);
        assert_eq!(h.get("ab"), Some(1));
        assert_eq!(h.get("ba"), Some(2));
        assert_eq!(h.get(""), Some(3));
    }

    #[test]
    fn many_keys_across_many_buckets() {
        let mut h = HashIndex::with_capacity(16);
        for i in 0..200 {
            assert_eq!(h.insert(&format!("978{i:010}"), i), None);
        }
        assert_eq!(h.len(), 200);
        for i in 0..200 {
            assert_eq!(h.get(&format!("978{i:010}")), Some(i));
        }
        for i in 0..200 {
            assert_eq!(h.remove(&format!("978{i:010}")), Some(i));
        }
        assert_eq!(h.len(), 0);
        assert!(h.is_empty());
    }

    #[test]
    fn grows_and_rehashes_when_load_factor_exceeded() {
        let mut h = HashIndex::with_capacity(4);
        // 3 inserts fit within 0.75 load factor (3/4 = 0.75).
        for i in 0..3 {
            assert_eq!(h.insert(&format!("k-{i}"), i), None);
        }
        assert_eq!(h.buckets.len(), 4);

        // Updating an existing key should not trigger a resize.
        assert_eq!(h.insert("k-1", 10), Some(1));
        assert_eq!(h.buckets.len(), 4);

        // 4th distinct key pushes load factor past 0.75, doubling buckets to 8.
        assert_eq!(h.insert("k-3", 3), None);
        assert_eq!(h.buckets.len(), 8);

        // All keys remain reachable after rehashing.
        assert_eq!(h.get("k-0"), Some(0));
        assert_eq!(h.get("k-1"), Some(10));
        assert_eq!(h.get("k-2"), Some(2));
        assert_eq!(h.get("k-3"), Some(3));
        assert_eq!(h.len(), 4);
    }
}
