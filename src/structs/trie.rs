//! Accent-insensitive prefix trie for title, author and patron autocomplete.
//!
//! Keys are normalised (NFKD accent folding + lowercase alphanumeric); other
//! characters are skipped. Children are kept in a `BTreeMap` so a depth-first
//! walk yields matches in lexicographic order and Unicode keys work without a
//! fixed alphabet. Terminals store `(id, label, popularity)` triples.
//!
//! `prefixes` ranks all matches under the prefix by `(popularity desc, label
//! asc)` using a bounded `BinaryHeap` of size `limit`, so popular entries win
//! ties deterministically — entirely inside `trie.rs`.
//!
//! Complexity targets:
//! - `insert`:    O(L log A), L = key length, A = alphabet branching factor
//! - `contains`:  O(L log A)
//! - `prefixes`:  O(P log A + M log limit), M = matched entries under prefix

use std::cmp::Ordering as CmpOrdering;
use std::collections::{BTreeMap, BinaryHeap};

use crate::normalise;

/// A trie node. `children` maps the next normalised character to its subtree;
/// `values` holds every `(id, label, popularity)` ending at this node.
pub struct TrieNode {
    children: BTreeMap<char, Box<TrieNode>>,
    values: Vec<(i32, String, u32)>,
}

impl Default for TrieNode {
    fn default() -> Self {
        Self {
            children: BTreeMap::new(),
            values: Vec::new(),
        }
    }
}

/// A set of labels supporting fast, popularity-ranked prefix queries.
pub struct Trie {
    root: TrieNode,
    len: usize,
}

#[derive(Clone)]
struct Ranked {
    id: i32,
    label: String,
    /// Normalised label used for deterministic, case/accent-insensitive ties.
    sort_key: String,
    popularity: u32,
}

impl PartialEq for Ranked {
    fn eq(&self, other: &Self) -> bool {
        self.popularity == other.popularity
            && self.sort_key == other.sort_key
            && self.id == other.id
    }
}
impl Eq for Ranked {}

impl Ord for Ranked {
    fn cmp(&self, other: &Self) -> CmpOrdering {
        // Reverse ordering so the BinaryHeap keeps the *worst* of the top-K at
        // the top and `pop()` evicts it when a better entry arrives.
        other
            .popularity
            .cmp(&self.popularity)
            .then_with(|| self.sort_key.cmp(&other.sort_key))
            .then_with(|| self.id.cmp(&other.id))
    }
}
impl PartialOrd for Ranked {
    fn partial_cmp(&self, other: &Self) -> Option<CmpOrdering> {
        Some(self.cmp(other))
    }
}

impl Default for Trie {
    fn default() -> Self {
        Self::new()
    }
}

impl Trie {
    /// Create an empty trie.
    pub fn new() -> Self {
        Self {
            root: TrieNode::default(),
            len: 0,
        }
    }

    /// Number of distinct `(id, label)` entries inserted.
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn traverse(&self, prefix: &str) -> Option<&TrieNode> {
        let n = normalise(prefix);
        let mut node = &self.root;
        for c in n.chars() {
            node = node.children.get(&c)?;
        }
        Some(node)
    }

    /// Insert an `(id, label)` pair with popularity 0.
    pub fn insert(&mut self, id: i32, label: &str) {
        self.insert_with_popularity(id, label, 0);
    }

    /// Insert or update an `(id, label)` pair with a popularity score.
    /// Re-inserting the same id does not grow `len`.
    pub fn insert_with_popularity(&mut self, id: i32, label: &str, popularity: u32) {
        let n = normalise(label);
        let mut node = &mut self.root;

        for c in n.chars() {
            node = node
                .children
                .entry(c)
                .or_insert_with(|| Box::new(TrieNode::default()));
        }

        if let Some(entry) = node.values.iter_mut().find(|(existing, _, _)| *existing == id) {
            entry.1 = label.to_string();
            entry.2 = popularity;
        } else {
            node.values.push((id, label.to_string(), popularity));
            self.len += 1;
        }
    }

    /// Update the popularity of an already-inserted `(id, label)` entry.
    pub fn set_popularity(&mut self, id: i32, label: &str, popularity: u32) -> bool {
        if let Some(node) = self.traverse_mut(label) {
            if let Some(entry) = node.values.iter_mut().find(|(existing, _, _)| *existing == id) {
                entry.2 = popularity;
                return true;
            }
        }
        false
    }

    fn traverse_mut(&mut self, key: &str) -> Option<&mut TrieNode> {
        let n = normalise(key);
        let mut node = &mut self.root;
        for c in n.chars() {
            node = node.children.get_mut(&c)?;
        }
        Some(node)
    }

    /// Exact membership test (accent-insensitive, same normalisation as insert).
    pub fn contains(&self, label: &str) -> bool {
        self.traverse(label)
            .is_some_and(|node| !node.values.is_empty())
    }

    /// Remove an `(id, label)` entry, pruning now-empty branches.
    pub fn remove(&mut self, id: i32, label: &str) -> bool {
        let chars: Vec<char> = normalise(label).chars().collect();
        let removed = Self::remove_from(&mut self.root, &chars, id);
        if removed {
            self.len -= 1;
        }
        removed
    }

    fn remove_from(node: &mut TrieNode, chars: &[char], id: i32) -> bool {
        let Some((&c, rest)) = chars.split_first() else {
            let Some(pos) = node.values.iter().position(|(existing, _, _)| *existing == id) else {
                return false;
            };
            node.values.remove(pos);
            return true;
        };

        let removed = match node.children.get_mut(&c) {
            Some(child) => Self::remove_from(child, rest, id),
            None => false,
        };
        if removed {
            let prune = node
                .children
                .get(&c)
                .is_some_and(|child| child.children.is_empty() && child.values.is_empty());
            if prune {
                node.children.remove(&c);
            }
        }
        removed
    }

    /// Return up to `limit` `(id, label)` entries beginning with `prefix`,
    /// ranked by `(popularity desc, label asc, id asc)`.
    pub fn prefixes(&self, prefix: &str, limit: usize) -> Vec<(i32, String)> {
        let res = Vec::new();
        if limit == 0 {
            return res;
        }
        let Some(node) = self.traverse(prefix) else {
            return res;
        };
        let mut heap = BinaryHeap::with_capacity(limit + 1);
        Self::collect(node, &mut heap, limit);
        let mut ranked: Vec<Ranked> = heap.into_vec();
        ranked.sort();
        ranked
            .into_iter()
            .map(|entry| (entry.id, entry.label))
            .collect()
    }

    /// Depth-first collection keeping only the best `limit` entries in a heap.
    fn collect(node: &TrieNode, heap: &mut BinaryHeap<Ranked>, limit: usize) {
        for &(id, ref label, popularity) in &node.values {
            let entry = Ranked {
                id,
                label: label.clone(),
                sort_key: normalise(label),
                popularity,
            };
            if heap.len() < limit {
                heap.push(entry);
            } else if let Some(worst) = heap.peek() {
                if entry < *worst {
                    heap.pop();
                    heap.push(entry);
                }
            }
        }
        for child in node.children.values() {
            Self::collect(child, heap, limit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(entries: Vec<(i32, String)>) -> Vec<String> {
        entries.into_iter().map(|(_, title)| title).collect()
    }

    #[test]
    fn new_trie_is_empty() {
        let t = Trie::new();
        assert_eq!(t.len(), 0);
        assert!(t.is_empty());
        assert!(t.prefixes("dune", 10).is_empty());
        assert!(t.prefixes("", 10).is_empty());
    }

    #[test]
    fn insert_then_contains() {
        let mut t = Trie::new();
        t.insert(0, "The Left Hand of Darkness");
        assert!(t.contains("the left hand of darkness"));
        assert!(!t.contains("The Right Hand"));
        assert_eq!(t.len(), 1);

        t.insert(0, "The Left Hand of Darkness");
        assert_eq!(t.len(), 1, "duplicate insert must not grow the trie");
    }

    #[test]
    fn prefix_returns_matches_in_sorted_order() {
        let mut t = Trie::new();
        for (id, title) in ["Dune", "Dune Messiah", "Children of Dune", "Neuromancer"]
            .iter()
            .enumerate()
        {
            t.insert(id as i32, title);
        }
        assert_eq!(
            t.prefixes("dune", 10),
            vec![(0, "Dune".to_string()), (1, "Dune Messiah".to_string())]
        );
        assert!(t.prefixes("zzz", 10).is_empty());
    }

    #[test]
    fn prefix_respects_limit() {
        let mut t = Trie::new();
        for (id, title) in ["Alpha", "Alphabet", "Alpine", "Alto"].iter().enumerate() {
            t.insert(id as i32, title);
        }
        assert_eq!(t.prefixes("al", 2).len(), 2);
        assert!(t.prefixes("al", 0).is_empty());
    }

    #[test]
    fn normalisation_keeps_digits_and_skips_punctuation() {
        let mut t = Trie::new();
        t.insert(0, "Snow Crash (2020)");
        assert!(t.contains("snowcrash2020"));
        assert_eq!(titles(t.prefixes("snow", 10)), vec!["Snow Crash (2020)"]);
    }

    #[test]
    fn numeric_titles_no_longer_collide_at_the_root() {
        let mut t = Trie::new();
        t.insert(0, "1984");
        t.insert(1, "2001");
        t.insert(2, "451");
        assert_eq!(t.len(), 3);
        assert_eq!(titles(t.prefixes("1", 10)), vec!["1984"]);
        assert_eq!(titles(t.prefixes("2", 10)), vec!["2001"]);
        assert_eq!(titles(t.prefixes("4", 10)), vec!["451"]);
        assert_eq!(titles(t.prefixes("", 10)), vec!["1984", "2001", "451"]);
    }

    #[test]
    fn empty_prefix_returns_all_titles_in_normalized_lexicographic_order() {
        let mut t = Trie::new();
        for (id, title) in ["Zulu", "Dune", "Alpha", "Dune Messiah"].iter().enumerate() {
            t.insert(id as i32, title);
        }
        assert_eq!(
            titles(t.prefixes("", 10)),
            vec!["Alpha", "Dune", "Dune Messiah", "Zulu"]
        );
    }

    #[test]
    fn normalized_duplicate_does_not_grow_len_for_same_id() {
        let mut t = Trie::new();
        t.insert(0, "Snow Crash");
        t.insert(0, "snow-crash");

        assert_eq!(t.len(), 1);
        assert!(t.contains("SNOWCRASH"));
        assert_eq!(t.prefixes("snow", 10), vec![(0, "snow-crash".to_string())]);
    }

    #[test]
    fn colliding_normalized_titles_keep_both_ids() {
        let mut t = Trie::new();
        t.insert(0, "Snow Crash");
        t.insert(1, "snow-crash");

        assert_eq!(t.len(), 2);
        assert_eq!(titles(t.prefixes("snow", 10)), vec!["Snow Crash", "snow-crash"]);
    }

    #[test]
    fn popularity_ranks_matches_and_updates() {
        let mut t = Trie::new();
        t.insert_with_popularity(0, "Dune", 2);
        t.insert_with_popularity(1, "Dune Messiah", 10);
        t.insert_with_popularity(2, "Dune: Children", 10);
        assert_eq!(
            t.prefixes("dune", 3),
            vec![
                (2, "Dune: Children".to_string()),
                (1, "Dune Messiah".to_string()),
                (0, "Dune".to_string()),
            ]
        );
        assert!(t.set_popularity(0, "Dune", 50));
        assert_eq!(t.prefixes("dune", 1)[0].0, 0);
    }

    #[test]
    fn accent_insensitive_queries() {
        let mut t = Trie::new();
        t.insert(0, "Élusione fiscale");
        assert!(t.contains("elusione fiscale"));
        assert_eq!(t.prefixes("elus", 5)[0].0, 0);
    }
}
