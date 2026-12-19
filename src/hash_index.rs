//! Separate-chaining hash table mapping ISBN -> book id.
//!
//! Built by hand (rather than using `std::HashMap`) so the hashing function,
//! collision handling and load factor are all visible and explainable.
//!
//! Complexity targets:
//! - `insert` / `get` / `remove`: O(1) average, O(n) worst case
//! - `hash`: O(k), k = key length

/// A hash table with one `Vec` bucket per slot.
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

    /// FNV-1a over the raw bytes, then modulo the bucket count.
    fn hash(&self, key: &str) -> usize {
        todo!("HashIndex::hash — FNV-1a: start from 0xcbf29ce484222325; for each byte XOR then multiply by 0x100000001b3 (wrapping); finally % self.buckets.len()");
    }

    /// Insert or replace a key. Returns the previous id, if any.
    pub fn insert(&mut self, isbn: &str, id: i32) -> Option<i32> {
        todo!("HashIndex::insert — hash to a bucket; scan it for an equal key and replace (returning the old id) or push a new pair and increment self.len");
    }

    /// Look up a key by ISBN.
    pub fn get(&self, isbn: &str) -> Option<i32> {
        todo!("HashIndex::get — hash to the bucket and scan the chain for an equal key");
    }

    /// Remove a key, returning its id.
    pub fn remove(&mut self, isbn: &str) -> Option<i32> {
        todo!("HashIndex::remove — find the pair in its bucket, swap_remove it and decrement self.len");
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
}
