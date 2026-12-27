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
        let (new_root, old) = Self::insert_node(self.root.take(), key, value);
        self.root = Some(new_root);
        if old.is_none() {
            self.len += 1;
        }
        old
    }

    /// Insert into one subtree, returning its (possibly rebalanced) root and
    /// the replaced value, if the key was already present.
    fn insert_node(node: Option<Box<Node>>, key: String, value: i32) -> (Box<Node>, Option<i32>) {
        let Some(mut node) = node else {
            return (
                Box::new(Node {
                    key,
                    value,
                    height: 1,
                    left: None,
                    right: None,
                }),
                None,
            );
        };

        match key.as_str().cmp(node.key.as_str()) {
            Ordering::Equal => {
                let old = node.value;
                node.value = value;
                (node, Some(old))
            }
            Ordering::Less => {
                let (child, old) = Self::insert_node(node.left.take(), key, value);
                node.left = Some(child);
                if old.is_some() {
                    (node, old)
                } else {
                    (Self::rebalance(node), None)
                }
            }
            Ordering::Greater => {
                let (child, old) = Self::insert_node(node.right.take(), key, value);
                node.right = Some(child);
                if old.is_some() {
                    (node, old)
                } else {
                    (Self::rebalance(node), None)
                }
            }
        }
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
        let (new_root, old) = Self::remove_node(self.root.take(), key);
        self.root = new_root;
        if old.is_some() {
            self.len -= 1;
        }
        old
    }

    /// Remove `key` from one subtree, returning the (possibly rebalanced)
    /// subtree root and the removed value, if the key was present.
    fn remove_node(node: Option<Box<Node>>, key: &str) -> (Option<Box<Node>>, Option<i32>) {
        let Some(mut node) = node else {
            return (None, None);
        };

        match key.cmp(node.key.as_str()) {
            Ordering::Less => {
                let (child, old) = Self::remove_node(node.left.take(), key);
                node.left = child;
                (Some(Self::rebalance(node)), old)
            }
            Ordering::Greater => {
                let (child, old) = Self::remove_node(node.right.take(), key);
                node.right = child;
                (Some(Self::rebalance(node)), old)
            }
            Ordering::Equal => {
                let old = node.value;
                match (node.left.take(), node.right.take()) {
                    (None, right) => (right, Some(old)),
                    (left, None) => (left, Some(old)),
                    (Some(left), Some(right)) => {
                        let (successor, new_right) = Self::take_min(right);
                        node.key = successor.key;
                        node.value = successor.value;
                        node.left = Some(left);
                        node.right = new_right;
                        (Some(Self::rebalance(node)), Some(old))
                    }
                }
            }
        }
    }

    /// Detach the leftmost (in-order successor) node from a non-empty subtree,
    /// returning that node and the rebalanced remainder of the subtree.
    fn take_min(mut node: Box<Node>) -> (Box<Node>, Option<Box<Node>>) {
        let Some(left) = node.left.take() else {
            let rest = node.right.take();
            return (node, rest);
        };
        let (successor, new_left) = Self::take_min(left);
        node.left = new_left;
        (successor, Some(Self::rebalance(node)))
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

    // ---- invariant checker -------------------------------------------------

    /// Verify the BST ordering, stored heights and balance factors at every
    /// node, returning the recomputed height of the subtree.
    fn assert_avl_invariants(node: Option<&Node>) -> i32 {
        let Some(node) = node else {
            return 0;
        };
        let lh = assert_avl_invariants(node.left.as_deref());
        let rh = assert_avl_invariants(node.right.as_deref());
        let expected = 1 + lh.max(rh);
        assert_eq!(node.height, expected, "stored height mismatch at {:?}", node.key);
        let bf = lh - rh;
        assert!((-1..=1).contains(&bf), "balance factor {bf} at {:?}", node.key);
        if let Some(left) = node.left.as_deref() {
            assert!(left.key < node.key, "BST invariant violated at {:?}", node.key);
        }
        if let Some(right) = node.right.as_deref() {
            assert!(right.key > node.key, "BST invariant violated at {:?}", node.key);
        }
        expected
    }

    fn key(i: usize) -> String {
        format!("Key {i:03}")
    }

    #[test]
    fn empty_tree_operations() {
        let mut t = AvlTree::new();
        assert_eq!(t.len(), 0);
        assert!(t.is_empty());
        assert_eq!(t.height(), 0);
        assert_eq!(t.get("anything"), None);
        assert_eq!(t.remove("anything"), None);
        assert!(t.range("A", "Z").is_empty());
        assert!(t.in_order().is_empty());
        assert_eq!(assert_avl_invariants(t.root.as_deref()), 0);
    }

    #[test]
    fn all_four_rotation_shapes() {
        // In every case the middle key must end up as the root of height 2.
        let cases: [([&str; 3], &str); 4] = [
            (["C", "B", "A"], "B"), // LL
            (["A", "B", "C"], "B"), // RR
            (["C", "A", "B"], "B"), // LR
            (["A", "C", "B"], "B"), // RL
        ];
        for (inserts, expected_root) in cases {
            let mut t = AvlTree::new();
            for (i, k) in inserts.iter().enumerate() {
                assert_eq!(t.insert((*k).into(), i as i32), None);
            }
            assert_eq!(t.root.as_ref().unwrap().key, expected_root);
            assert_eq!(t.height(), 2);
            assert_eq!(assert_avl_invariants(t.root.as_deref()), 2);
            let keys: Vec<String> = t.in_order().into_iter().map(|(k, _)| k).collect();
            assert_eq!(keys, vec!["A", "B", "C"]);
        }
    }

    #[test]
    fn range_covers_every_boundary_pair() {
        let n = 16;
        let mut t = AvlTree::new();
        for i in 0..n {
            t.insert(key(i), i as i32);
        }
        assert_eq!(assert_avl_invariants(t.root.as_deref()), t.height());

        // Exhaustive: every (lo, hi) pair, including lo > hi, lo == hi and
        // bounds outside the tree on either side.
        for lo in 0..=n {
            for hi in 0..=n {
                let expected: Vec<(String, i32)> = (lo..=hi)
                    .filter(|&i| i < n)
                    .map(|i| (key(i), i as i32))
                    .collect();
                assert_eq!(
                    t.range(&key(lo), &key(hi)),
                    expected,
                    "range({}, {})",
                    lo,
                    hi
                );
            }
        }
    }

    #[test]
    fn remove_preserves_invariants_while_draining() {
        let n = 50;
        let mut t = AvlTree::new();
        for i in 0..n {
            t.insert(key(i), i as i32);
        }

        // Deterministic permutation by stepping through a co-prime stride.
        let mut order: Vec<usize> = (0..n).collect();
        let mut seed = 0x9E3779B97F4A7C15u64;
        for i in (1..n).rev() {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            order.swap(i, (seed as usize) % (i + 1));
        }

        for (step, &i) in order.iter().enumerate() {
            assert_eq!(t.remove(&key(i)), Some(i as i32));
            assert_eq!(t.len(), n - step - 1);
            assert_eq!(t.get(&key(i)), None);
            assert_eq!(t.remove(&key(n + 100)), None, "missing key must not mutate");
            let h = assert_avl_invariants(t.root.as_deref());
            assert_eq!(h, t.height());
            assert!(h <= 12, "height grew to {h} with {} nodes", t.len());

            let mut expected: Vec<usize> = order[step + 1..].to_vec();
            expected.sort_unstable();
            let actual: Vec<String> = t.in_order().into_iter().map(|(k, _)| k).collect();
            assert_eq!(actual, expected.iter().copied().map(key).collect::<Vec<_>>());
        }

        assert!(t.is_empty());
        assert_eq!(t.insert(key(7), 70), None);
        assert_eq!(t.get(&key(7)), Some(70));
        assert_eq!(assert_avl_invariants(t.root.as_deref()), 1);
    }

    #[test]
    fn removing_the_root_repeatedly_and_reinserting() {
        let mut t = AvlTree::new();
        for i in 0..12 {
            t.insert(key(i), i as i32);
        }
        for step in 0..12 {
            let root_key = t.root.as_ref().unwrap().key.clone();
            assert!(t.remove(&root_key).is_some());
            assert_eq!(t.len(), 11 - step);
            assert_eq!(assert_avl_invariants(t.root.as_deref()), t.height());
        }
        assert!(t.is_empty());
        for i in 0..12 {
            assert_eq!(t.insert(key(i), (i * 2) as i32), None);
        }
        assert_eq!(t.len(), 12);
        assert_eq!(t.get(&key(11)), Some(22));
        assert_eq!(assert_avl_invariants(t.root.as_deref()), t.height());
    }

    #[test]
    fn unusual_keys_remain_sorted_and_searchable() {
        let titles = ["", " ", "A", "a", "Dune", "Dune Messiah", "ä", "Éclair"];
        let mut t = AvlTree::new();
        for (i, title) in titles.iter().enumerate() {
            assert_eq!(t.insert((*title).into(), i as i32), None);
        }
        let mut sorted: Vec<&str> = titles.to_vec();
        sorted.sort();
        let got: Vec<String> = t.in_order().into_iter().map(|(k, _)| k).collect();
        assert_eq!(got, sorted);
        assert_eq!(assert_avl_invariants(t.root.as_deref()), t.height());
        for (i, title) in titles.iter().enumerate() {
            assert_eq!(t.get(title), Some(i as i32));
            assert_eq!(t.range(title, title), vec![((*title).into(), i as i32)]);
            assert_eq!(t.remove(title), Some(i as i32));
            assert_eq!(assert_avl_invariants(t.root.as_deref()), t.height());
        }
        assert!(t.is_empty());
    }

    /// Fixed-seed xorshift so the oracle test is deterministic and never flaky.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }

    #[test]
    fn randomized_operations_match_btree_map() {
        use std::collections::BTreeMap;

        let mut t = AvlTree::new();
        let mut oracle: BTreeMap<String, i32> = BTreeMap::new();
        let mut rng = Rng(0x9E3779B97F4A7C15);
        let pool = 60;

        for _ in 0..2000 {
            let k = key((rng.next() as usize) % pool);
            let op = rng.next() % 10;
            if op < 6 {
                let v = (rng.next() % 1000) as i32;
                let old = oracle.insert(k.clone(), v);
                assert_eq!(t.insert(k.clone(), v), old);
            } else if op < 8 {
                let old = oracle.remove(&k);
                assert_eq!(t.remove(&k), old);
            } else if op == 8 {
                assert_eq!(t.get(&k), oracle.get(&k).copied());
            } else {
                let lo = key((rng.next() as usize) % (pool + 1));
                let hi = key((rng.next() as usize) % (pool + 1));
                if lo > hi {
                    assert!(t.range(&lo, &hi).is_empty());
                } else {
                    let expected: Vec<(String, i32)> = oracle
                        .range(lo.clone()..=hi.clone())
                        .map(|(k, &v)| (k.clone(), v))
                        .collect();
                    assert_eq!(t.range(&lo, &hi), expected);
                }
            }
            assert_eq!(t.len(), oracle.len());
            let expected_pairs: Vec<(String, i32)> = oracle
                .iter()
                .map(|(k, &v)| (k.clone(), v))
                .collect();
            assert_eq!(t.in_order(), expected_pairs);
            let h = assert_avl_invariants(t.root.as_deref());
            assert_eq!(h, t.height());
            assert!(h <= 16, "height {h} with {} nodes", t.len());
        }
    }
}
