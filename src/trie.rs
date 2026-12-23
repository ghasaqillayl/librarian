//! Case-insensitive prefix trie for title autocomplete.
//!
//! Keys are normalised to ASCII `a`-`z`; any other character is skipped. That
//! keeps the child array fixed at 26 entries and makes the structure easy to
//! reason about. Titles are stored verbatim at terminal nodes so autocomplete
//! can return the original spelling.
//!
//! Complexity targets:
//! - `insert`:  O(L), L = title length
//! - `contains`: O(L)
//! - `prefixes`: O(P + k), P = prefix length, k = matched titles returned

use std::iter;
use crate::normalise;

/// A trie node. Each slot holds the next character `a`..=`z`; `value` marks a
/// complete title ending at this node.
pub struct TrieNode {
    children: [Option<Box<TrieNode>>; 26],
    value: Option<String>,
}

impl Default for TrieNode {
    fn default() -> Self {
        Self {
            children: std::array::from_fn(|_| None),
            value: None,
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
    /// Create an empty trie. (Already implemented — this is scaffolding.)
    pub fn new() -> Self {
        Self {
            root: TrieNode::default(),
            len: 0,
        }
    }

    /// Number of distinct titles inserted.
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
            let i = (c as u8 - b'a') as usize;
            let Some(child) = node.children[i].as_ref() else {
                return None;
            };
            node = child;
        }
        Some(node)
    }

    /// Insert a title. Repeated inserts of the same title must not grow `len`.
    pub fn insert(&mut self, title: &str) {

        let n :String = normalise(title);

        let mut node = &mut self.root;

        for c in n.chars() {
            let index = (c as u8 - b'a') as usize;

            node = node.children[index]
                .get_or_insert_with(|| Box::new(TrieNode::default()));
        }

        if node.value.is_none() {
            node.value = Some(title.to_string());
            self.len += 1;
        }
    }

    /// Exact membership test (case-insensitive, same normalisation as insert).
    pub fn contains(&self, title: &str) -> bool {
        self.traverse(title)
            .is_some_and(|node| node.value.is_some())
    }

    /// Return up to `limit` titles beginning with `prefix`, in deterministic
    /// (lexicographic) order, using a depth-first walk of the subtree.
    pub fn prefixes(&self, prefix: &str, limit: usize) -> Vec<String> {
        let mut res: Vec<String> = Vec::new();

        if limit == 0 {
            return res
        }

        let node = Self::traverse(&self, prefix);
        if node.is_none() {
            return res
        }
        else {
            Self::collect(node.unwrap(), &mut res, limit);
            res
        }
    }
    
    /// Depth-first collection helper used by `prefixes`.
    fn collect(node: &TrieNode, out: &mut Vec<String>, limit: usize) {
        if limit == 0 {
            return
        }
        if out.len() >= limit {
            return
        }
        if node.value.is_some() { 
            out.push(node.value.as_ref().unwrap().to_string());
        }
        for i in 0..26{
            if out.len() >= limit {
                return
            }
            if let Some(n) = node.children[i].as_deref(){
                Self::collect(n, out, limit)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        t.insert("The Left Hand of Darkness");
        assert!(t.contains("the left hand of darkness"));
        assert!(!t.contains("The Right Hand"));
        assert_eq!(t.len(), 1);

        t.insert("The Left Hand of Darkness");
        assert_eq!(t.len(), 1, "duplicate insert must not grow the trie");
    }

    #[test]
    fn prefix_returns_matches_in_sorted_order() {
        let mut t = Trie::new();
        for title in ["Dune", "Dune Messiah", "Children of Dune", "Neuromancer"] {
            t.insert(title);
        }
        assert_eq!(t.prefixes("dune", 10), vec!["Dune", "Dune Messiah"]);
        assert!(t.prefixes("zzz", 10).is_empty());
    }

    #[test]
    fn prefix_respects_limit() {
        let mut t = Trie::new();
        for title in ["Alpha", "Alphabet", "Alpine", "Alto"] {
            t.insert(title);
        }
        assert_eq!(t.prefixes("al", 2).len(), 2);
        assert!(t.prefixes("al", 0).is_empty());
    }

    #[test]
    fn normalisation_skips_non_letters() {
        let mut t = Trie::new();
        t.insert("Snow Crash (2020)");
        assert!(t.contains("snowcrash"));
        assert_eq!(t.prefixes("snow", 10), vec!["Snow Crash (2020)"]);
    }

    #[test]
    fn empty_prefix_returns_all_titles_in_normalized_lexicographic_order() {
        let mut t = Trie::new();
        for title in ["Zulu", "Dune", "Alpha", "Dune Messiah"] {
            t.insert(title);
        }
        assert_eq!(
            t.prefixes("", 10),
            vec!["Alpha", "Dune", "Dune Messiah", "Zulu"]
        );
    }

    #[test]
    fn normalized_duplicate_does_not_grow_len() {
        let mut t = Trie::new();
        t.insert("Snow Crash");
        t.insert("snow-crash");

        assert_eq!(t.len(), 1);
        assert!(t.contains("SNOWCRASH"));
        assert_eq!(t.prefixes("snow", 10), vec!["Snow Crash"]);
    }
}
