//! Case-insensitive prefix trie for title autocomplete.
//!
//! Keys are normalised to lowercase alphanumeric characters; other characters
//! are skipped. Children are kept in a `BTreeMap` so a depth-first walk yields
//! matches in lexicographic order and Unicode keys work without a fixed alphabet.
//! Terminals store `(book_id, original_title)` pairs so autocomplete can link
//! directly to `/books/:id` while returning the original spelling.
//!
//! Complexity targets:
//! - `insert`:    O(L log A), L = title length, A = alphabet branching factor
//! - `contains`:  O(L log A)
//! - `prefixes`:  O(P log A + k), P = prefix length, k = matched entries returned

use std::collections::BTreeMap;

use crate::normalise;

/// A trie node. `children` maps the next normalised character to its subtree;
/// `values` holds every `(book_id, title)` ending at this node.
pub struct TrieNode {
    children: BTreeMap<char, Box<TrieNode>>,
    values: Vec<(i32, String)>,
}

impl Default for TrieNode {
    fn default() -> Self {
        Self {
            children: BTreeMap::new(),
            values: Vec::new(),
        }
    }
}

/// A set of titles supporting fast prefix queries.
pub struct Trie {
    root: TrieNode,
    len: usize,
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

    /// Number of distinct `(id, title)` entries inserted.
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

    /// Insert a `(book_id, title)` pair. Re-inserting the same id does not grow
    /// `len`; different ids sharing a normalised key are all retained.
    pub fn insert(&mut self, id: i32, title: &str) {
        let n = normalise(title);
        let mut node = &mut self.root;

        for c in n.chars() {
            node = node
                .children
                .entry(c)
                .or_insert_with(|| Box::new(TrieNode::default()));
        }

        if let Some(entry) = node.values.iter_mut().find(|(existing, _)| *existing == id) {
            entry.1 = title.to_string();
        } else {
            node.values.push((id, title.to_string()));
            self.len += 1;
        }
    }

    /// Exact membership test (case-insensitive, same normalisation as insert).
    pub fn contains(&self, title: &str) -> bool {
        self.traverse(title)
            .is_some_and(|node| !node.values.is_empty())
    }

    /// Remove a `(id, title)` entry, pruning now-empty branches. Returns `true`
    /// if the entry existed.
    pub fn remove(&mut self, id: i32, title: &str) -> bool {
        let chars: Vec<char> = normalise(title).chars().collect();
        let removed = Self::remove_from(&mut self.root, &chars, id);
        if removed {
            self.len -= 1;
        }
        removed
    }

    fn remove_from(node: &mut TrieNode, chars: &[char], id: i32) -> bool {
        let Some((&c, rest)) = chars.split_first() else {
            let Some(pos) = node.values.iter().position(|(existing, _)| *existing == id) else {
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

    /// Return up to `limit` `(id, title)` entries beginning with `prefix`, in
    /// deterministic (lexicographic) order, using a depth-first walk.
    pub fn prefixes(&self, prefix: &str, limit: usize) -> Vec<(i32, String)> {
        let mut res = Vec::new();
        if limit == 0 {
            return res;
        }
        if let Some(node) = self.traverse(prefix) {
            Self::collect(node, &mut res, limit);
        }
        res
    }

    /// Depth-first collection helper used by `prefixes`.
    fn collect(node: &TrieNode, out: &mut Vec<(i32, String)>, limit: usize) {
        if out.len() >= limit {
            return;
        }
        for (id, title) in &node.values {
            out.push((*id, title.clone()));
            if out.len() >= limit {
                return;
            }
        }
        for child in node.children.values() {
            Self::collect(child, out, limit);
            if out.len() >= limit {
                return;
            }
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
        assert_eq!(
            titles(t.prefixes("snow", 10)),
            vec!["Snow Crash (2020)"]
        );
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
}
