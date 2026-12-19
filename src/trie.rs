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

/// A trie node. Each slot holds the next character `a`..=`z`; `value` marks a
/// complete title ending at this node.
struct TrieNode {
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

    /// Insert a title. Repeated inserts of the same title must not grow `len`.
    pub fn insert(&mut self, title: &str) {
        todo!("Trie::insert — normalise to lowercase a-z, skip other chars; walk/create child nodes; store the original title at the terminal node; increment self.len only if that terminal was empty");
    }

    /// Exact membership test (case-insensitive, same normalisation as insert).
    pub fn contains(&self, title: &str) -> bool {
        todo!("Trie::contains — walk the same normalised characters; true only when the final node has a value");
    }

    /// Return up to `limit` titles beginning with `prefix`, in deterministic
    /// (lexicographic) order, using a depth-first walk of the subtree.
    pub fn prefixes(&self, prefix: &str, limit: usize) -> Vec<String> {
        todo!("Trie::prefixes — walk to the prefix node (return empty if it does not exist), then DFS collecting terminal values in sorted child order; stop exactly at limit");
    }

    /// Depth-first collection helper used by `prefixes`.
    fn collect(node: &TrieNode, out: &mut Vec<String>, limit: usize) {
        todo!("Trie::collect — push node.value if present, then recurse into children 0..26 while out.len() < limit");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
