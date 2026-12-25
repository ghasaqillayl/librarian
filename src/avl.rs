//! Self-balancing AVL tree keyed by title, storing a book id as the value.
//!
//! Every node keeps an explicit `height`, and after each mutation the tree is
//! rebalanced with single/double rotations. This is the structure that makes
//! the "why not a plain BST?" interview question answerable: a plain BST
//! degenerates to O(n) when titles arrive in sorted order; this one stays
//! O(log n) because no node's balance factor ever leaves `[-1, 1]`.
//!
//! Complexity targets:
//! - `insert` / `get` / `remove`: O(log n)
//! - `range`: O(log n + k), k = results returned
//! - `in_order`: O(n)

use std::cmp::{Ordering};

/// A node in the AVL tree.
struct Node {
    key: String,
    value: i32,
    height: i32,
    left: Option<Box<Node>>,
    right: Option<Box<Node>>,
}

/// A map from title to book id, kept height-balanced.
pub struct AvlTree {
    root: Option<Box<Node>>,
    len: usize,
}

impl Default for AvlTree {
    fn default() -> Self {
        Self::new()
    }
}

impl AvlTree {
    pub fn new() -> Self {
        Self { root: None, len: 0 }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Height of the whole tree, or 0 when empty
    pub fn height(&self) -> i32 {
        Self::height_of(self.root.as_deref())
    }

    /// Insert a key, replacing its value if present. Returns the old value.
    pub fn insert(&mut self, key: String, value: i32) -> Option<i32> {
        todo!("AvlTree::insert — recursive insert, update heights on unwind, rebalance with rotations, and only increment self.len for a genuinely new key");
    }

    /// Exact lookup by title.
    pub fn get(&self, key: &str) -> Option<i32> {
        let mut node = &self.root;
        loop {
            match node {
                Some(n) => {},
                None => {
                    return None
                }
            }
            let n = node.as_ref().unwrap();
            match key.cmp(n.key.as_str()) {
                Ordering::Equal => {
                    return Some(n.value)
                },
                Ordering::Greater => {
                    node = &n.right;
                }
                Ordering::Less => {
                    node = &n.left;
                }
            }
        }
    }

    /// Remove a key. Returns its old value.
    pub fn remove(&mut self, key: &str) -> Option<i32> {
        todo!("AvlTree::remove — recurse; for a node with two children replace with its in-order successor (min of right subtree); update heights and rebalance on unwind; decrement self.len only when a key was actually removed");
    }

    /// All keys in `[lo, hi]`, in ascending order, with their values.
    pub fn range(&self, lo: &str, hi: &str) -> Vec<(String, i32)> {
        let mut res = Vec::new();
        let mut stack: Vec<&Node> = Vec::new();
        let mut cur = self.root.as_deref();

        loop {
            while let Some(n) = cur {
                if lo <= n.key.as_str() {
                    cur = n.left.as_deref();
                    stack.push(n);
                }
                else {
                    cur = n.right.as_deref();
                }
            }
            if stack.is_empty() {break;}
            let n = stack.pop().unwrap();
            if hi >= n.key.as_str() {
                res.push((n.key.clone(), n.value));
                cur = n.right.as_deref();
            }
            else {
                break;
            }
        }
        return res
    }

    /// Every pair in ascending key order. (Useful for verifying the BST invariant.)
    pub fn in_order(&self) -> Vec<(String, i32)> {
        let mut res = Vec::new();
        let mut stack: Vec<&Node> = Vec::new();
        let mut cur = self.root.as_deref();

        loop {
            while let Some(n) = cur {
                stack.push(n);
                cur = n.left.as_deref();
            }
            if stack.is_empty() {
                break;
            }
            let n = stack.pop().unwrap();
            res.push((n.key.clone(), n.value));
            cur = n.right.as_deref();
        }
        return res
    }

    // ---- helpers -----------------------------------------------------------

    fn height_of(node: Option<&Node>) -> i32 {
        node.map_or(0, |n| n.height)
    }

    fn update_height(node: &mut Node) {
        let l = Self::height_of(node.left.as_deref());
        let r = Self::height_of(node.right.as_deref());

        node.height = 1 + std::cmp::max(l, r);
    }

    /// `height(left) - height(right)`. Positive means left-heavy.
    fn balance(node: &Node) -> i32 {
        return Self::height_of(node.left.as_deref()) - Self::height_of(node.right.as_deref())
    }

    fn rotate_left(mut node: Box<Node>) -> Box<Node> {
        // make the right child new parent
        let mut pivot = node.right.take().unwrap();

        // inherit old left child to old parent
        node.right = pivot.left.take();
        Self::update_height(&mut node);

        // the new left child is the old parent
        pivot.left = Some(node);
        Self::update_height(&mut pivot);

        pivot
    }

    fn rotate_right(mut node: Box<Node>) -> Box<Node> {
        let mut pivot = node.left.take().unwrap();

        node.left = pivot.right.take();
        Self::update_height(&mut node);

        pivot.right = Some(node);
        Self::update_height(&mut pivot);

        pivot
    }

    /// Restore the AVL invariant for a node whose children are already balanced.
    fn rebalance(mut node: Box<Node>) -> Box<Node> {
        Self::update_height(&mut node);
        let bf = Self::balance(&node);
        if bf >= -1 && bf <= 1 {
            return node
        }
        // R
        else if bf < -1 {
            if Self::balance(node.right.as_deref().unwrap()) <= 0 {
                // RR
                Self::rotate_left(node)
            }
            else {
                // RL
                node.right = Some(Self::rotate_right(node.right.take().unwrap()));
                Self::rotate_left(node)
            }
        }
        // L
        else {
            if Self::balance(node.left.as_deref().unwrap()) < 0 {
                // LR
                node.left = Some(Self::rotate_left(node.left.take().unwrap()));
                Self::rotate_right(node)
            }
            else {
                // LL
                Self::rotate_right(node)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_and_get() {
        let mut t = AvlTree::new();
        t.insert("Dune".into(), 1);
        t.insert("Neuromancer".into(), 2);
        assert_eq!(t.get("Dune"), Some(1));
        assert_eq!(t.get("neuromancer"), None, "keys are case-sensitive");
        assert_eq!(t.get("Missing"), None);
        assert_eq!(t.len(), 2);
    }

    #[test]
    fn duplicate_key_updates_value() {
        let mut t = AvlTree::new();
        assert_eq!(t.insert("Dune".into(), 1), None);
        assert_eq!(t.insert("Dune".into(), 9), Some(1));
        assert_eq!(t.get("Dune"), Some(9));
        assert_eq!(t.len(), 1);
    }

    #[test]
    fn in_order_is_sorted() {
        let mut t = AvlTree::new();
        for title in ["Dune", "Alpha", "Zebra", " Neuromancer"] {
            t.insert(title.into(), 1);
        }
        let keys: Vec<String> = t.in_order().into_iter().map(|(k, _)| k).collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted);
    }

    #[test]
    fn height_stays_logarithmic_under_sorted_inserts() {
        let mut t = AvlTree::new();
        for i in 0..1000 {
            t.insert(format!("Title {i:06}"), i);
        }
        // An AVL tree with 1000 nodes has height <= ~15; 20 is a safe bound
        // that a degenerate BST would fail.
        assert!(t.height() <= 20, "height was {}", t.height());
    }

    #[test]
    fn range_query_is_inclusive() {
        let mut t = AvlTree::new();
        for (i, title) in ["Alpha", "Beta", "Gamma", "Delta"].iter().enumerate() {
            t.insert((*title).into(), i as i32);
        }
        let got: Vec<String> = t.range("Beta", "Gamma")
            .into_iter().map(|(k, _)| k).collect();
        assert_eq!(got, vec!["Beta", "Delta", "Gamma"]);
    }

    #[test]
    fn remove_handles_all_child_cases() {
        let mut t = AvlTree::new();
        for (i, title) in ["Alpha", "Beta", "Gamma", "Delta", "Epsilon"].iter().enumerate() {
            t.insert((*title).into(), i as i32);
        }
        assert_eq!(t.remove("Gamma"), Some(2)); // two children
        assert_eq!(t.remove("Alpha"), Some(0)); // leaf-ish / one child
        assert_eq!(t.remove("Missing"), None);
        assert_eq!(t.len(), 3);
        assert!(t.get("Gamma").is_none());
        let keys: Vec<String> = t.in_order().into_iter().map(|(k, _)| k).collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted, "deletion must preserve the BST invariant");
    }
}
