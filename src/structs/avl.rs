//! Self-balancing AVL tree keyed by accent-insensitive title, storing book ids.
//!
//! Every node keeps an explicit `height` and `size` (number of `(title, id)`
//! entries in its subtree), refreshed by `update` after each mutation and
//! rotation. Keys are folded with `normalise` (NFKD accent folding) while the
//! original title spelling is preserved for display. Multiple books with the
//! same title share one node and keep all of their ids.
//!
//! Complexity targets:
//! - `insert` / `get` / `remove`: O(log n)
//! - `range`: O(log n + k), k = results returned
//! - `in_order`: O(n)
//! - `in_order_page`: O(log n + limit + matches), using subtree `size` to skip
//!   whole branches instead of walking `offset` entries

use std::cmp::Ordering;

use crate::fold_key;

/// A node in the AVL tree.
struct Node {
    /// Normalised comparison key.
    key: String,
    /// Original title spelling for display.
    title: String,
    /// All book ids with this title, kept sorted ascending.
    ids: Vec<i32>,
    height: i32,
    /// Number of `(title, id)` entries in this subtree (including duplicates at this node).
    size: usize,
    left: Option<Box<Node>>,
    right: Option<Box<Node>>,
}

/// A map from case-insensitive title to one or more book ids, height-balanced.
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

    /// Total number of `(title, id)` entries stored.
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Height of the whole tree, or 0 when empty.
    pub fn height(&self) -> i32 {
        Self::height_of(self.root.as_deref())
    }

    /// Total number of `(title, id)` entries in the tree (equals `len()`).
    pub fn size(&self) -> usize {
        Self::size_of(self.root.as_deref())
    }

    /// Insert a book id under `title`. Returns `true` when a new id was added;
    /// re-inserting the same id is a no-op. Titles with the same normalised key
    /// share a node instead of overwriting each other.
    pub fn insert(&mut self, title: impl Into<String>, id: i32) -> bool {
        let (new_root, inserted) = Self::insert_node(self.root.take(), title.into(), id);
        self.root = Some(new_root);
        if inserted {
            self.len += 1;
        }
        inserted
    }

    fn insert_node(node: Option<Box<Node>>, title: String, id: i32) -> (Box<Node>, bool) {
        let key = fold_key(&title);
        let Some(mut node) = node else {
            return (
                Box::new(Node {
                    key,
                    title,
                    ids: vec![id],
                    height: 1,
                    size: 1,
                    left: None,
                    right: None,
                }),
                true,
            );
        };

        match key.cmp(&node.key) {
            Ordering::Equal => {
                if node.ids.contains(&id) {
                    (node, false)
                } else {
                    node.ids.push(id);
                    node.ids.sort_unstable();
                    Self::update(&mut node);
                    (node, true)
                }
            }
            Ordering::Less => {
                let (child, inserted) = Self::insert_node(node.left.take(), title, id);
                node.left = Some(child);
                if inserted {
                    (Self::rebalance(node), true)
                } else {
                    (node, false)
                }
            }
            Ordering::Greater => {
                let (child, inserted) = Self::insert_node(node.right.take(), title, id);
                node.right = Some(child);
                if inserted {
                    (Self::rebalance(node), true)
                } else {
                    (node, false)
                }
            }
        }
    }

    /// Exact accent-insensitive lookup; returns the smallest id for that title.
    pub fn get(&self, key: &str) -> Option<i32> {
        let folded = fold_key(key);
        let mut node = self.root.as_deref();
        while let Some(n) = node {
            match folded.cmp(&n.key) {
                Ordering::Equal => return n.ids.first().copied(),
                Ordering::Greater => node = n.right.as_deref(),
                Ordering::Less => node = n.left.as_deref(),
            }
        }
        None
    }

    /// Traversal-only exact lookup on an already-folded key. Exists so the
    /// benchmark can time key folding and tree traversal separately: the
    /// per-operation cost of `get` is dominated by the fixed `fold_key` cost,
    /// not by the O(log n) walk.
    pub fn get_folded(&self, folded: &str) -> Option<i32> {
        let mut node = self.root.as_deref();
        while let Some(n) = node {
            match folded.cmp(&n.key) {
                Ordering::Equal => return n.ids.first().copied(),
                Ordering::Greater => node = n.right.as_deref(),
                Ordering::Less => node = n.left.as_deref(),
            }
        }
        None
    }

    /// All ids stored under an accent-insensitive title (empty if absent).
    pub fn get_all(&self, key: &str) -> Vec<i32> {
        let folded = fold_key(key);
        let mut node = self.root.as_deref();
        while let Some(n) = node {
            match folded.cmp(&n.key) {
                Ordering::Equal => return n.ids.clone(),
                Ordering::Greater => node = n.right.as_deref(),
                Ordering::Less => node = n.left.as_deref(),
            }
        }
        Vec::new()
    }

    /// Remove a title node. Returns every id that was stored under it.
    pub fn remove(&mut self, key: &str) -> Vec<i32> {
        let folded = fold_key(key);
        let (new_root, removed) = Self::remove_node(self.root.take(), &folded);
        self.root = new_root;
        self.len -= removed.len();
        removed
    }

    fn remove_node(node: Option<Box<Node>>, key: &str) -> (Option<Box<Node>>, Vec<i32>) {
        let Some(mut node) = node else {
            return (None, Vec::new());
        };

        match key.cmp(&node.key) {
            Ordering::Less => {
                let (child, removed) = Self::remove_node(node.left.take(), key);
                node.left = child;
                (Some(Self::rebalance(node)), removed)
            }
            Ordering::Greater => {
                let (child, removed) = Self::remove_node(node.right.take(), key);
                node.right = child;
                (Some(Self::rebalance(node)), removed)
            }
            Ordering::Equal => {
                let removed = std::mem::take(&mut node.ids);
                (Self::remove_current_node(node), removed)
            }
        }
    }

    /// Remove one book id from a title node, pruning the node if it becomes
    /// empty. Returns `true` if the id was present.
    pub fn remove_id(&mut self, title: &str, id: i32) -> bool {
        let folded = fold_key(title);
        let (new_root, removed) = Self::remove_id_node(self.root.take(), &folded, id);
        self.root = new_root;
        if removed {
            self.len -= 1;
        }
        removed
    }

    fn remove_id_node(node: Option<Box<Node>>, key: &str, id: i32) -> (Option<Box<Node>>, bool) {
        let Some(mut node) = node else {
            return (None, false);
        };

        match key.cmp(&node.key) {
            Ordering::Less => {
                let (child, removed) = Self::remove_id_node(node.left.take(), key, id);
                node.left = child;
                if removed {
                    (Some(Self::rebalance(node)), true)
                } else {
                    (Some(node), false)
                }
            }
            Ordering::Greater => {
                let (child, removed) = Self::remove_id_node(node.right.take(), key, id);
                node.right = child;
                if removed {
                    (Some(Self::rebalance(node)), true)
                } else {
                    (Some(node), false)
                }
            }
            Ordering::Equal => {
                let Some(pos) = node.ids.iter().position(|existing| *existing == id) else {
                    return (Some(node), false);
                };
                if node.ids.len() == 1 {
                    (Self::remove_current_node(node), true)
                } else {
                    node.ids.remove(pos);
                    Self::update(&mut node);
                    (Some(node), true)
                }
            }
        }
    }

    fn remove_current_node(mut node: Box<Node>) -> Option<Box<Node>> {
        match (node.left.take(), node.right.take()) {
            (None, right) => right,
            (left, None) => left,
            (Some(left), Some(right)) => {
                let (successor, new_right) = Self::take_min(right);
                let successor = *successor;
                node.key = successor.key;
                node.title = successor.title;
                node.ids = successor.ids;
                node.left = Some(left);
                node.right = new_right;
                Some(Self::rebalance(node))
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

    /// All `(original_title, id)` entries in `[lo, hi]`, in ascending
    /// accent-insensitive order. `limit` caps the number of entries returned.
    pub fn range(&self, lo: &str, hi: &str, limit: Option<usize>) -> Vec<(String, i32)> {
        let lo = fold_key(lo);
        let hi = fold_key(hi);
        let max = limit.unwrap_or(usize::MAX);
        let mut res = Vec::new();
        if lo > hi || max == 0 {
            return res;
        }

        let mut stack: Vec<&Node> = Vec::new();
        let mut cur = self.root.as_deref();

        loop {
            while let Some(n) = cur {
                if n.key >= lo {
                    stack.push(n);
                    cur = n.left.as_deref();
                } else {
                    cur = n.right.as_deref();
                }
            }
            let Some(n) = stack.pop() else {
                break;
            };
            if n.key > hi {
                break;
            }
            for &id in &n.ids {
                res.push((n.title.clone(), id));
                if res.len() >= max {
                    return res;
                }
            }
            cur = n.right.as_deref();
        }
        res
    }

    /// Every `(original_title, id)` entry in ascending key order.
    pub fn in_order(&self) -> Vec<(String, i32)> {
        self.in_order_page(0, usize::MAX)
    }

    /// Rank-based paginated in-order walk: skip `offset` entries using subtree
    /// `size`, then return up to `limit` without visiting skipped nodes.
    pub fn in_order_page(&self, offset: usize, limit: usize) -> Vec<(String, i32)> {
        let mut res = Vec::new();
        if limit == 0 || offset >= self.len {
            return res;
        }
        let mut remaining = offset;
        Self::collect_page(self.root.as_deref(), &mut remaining, limit, &mut res);
        res
    }

    /// Rank-based collection: subtree `size` lets us skip whole branches whose
    /// entries all precede `offset` without ever visiting them.
    fn collect_page(
        node: Option<&Node>,
        offset: &mut usize,
        limit: usize,
        out: &mut Vec<(String, i32)>,
    ) {
        let Some(n) = node else { return };
        if out.len() >= limit {
            return;
        }
        let left_size = Self::size_of(n.left.as_deref());
        if *offset < left_size {
            Self::collect_page(n.left.as_deref(), offset, limit, out);
        } else {
            *offset -= left_size;
        }
        if out.len() >= limit {
            return;
        }
        if *offset < n.ids.len() {
            for &id in &n.ids[*offset..] {
                out.push((n.title.clone(), id));
                if out.len() >= limit {
                    return;
                }
            }
            *offset = 0;
        } else {
            *offset -= n.ids.len();
        }
        Self::collect_page(n.right.as_deref(), offset, limit, out);
    }

    // ---- helpers -----------------------------------------------------------

    fn height_of(node: Option<&Node>) -> i32 {
        node.map_or(0, |n| n.height)
    }

    fn size_of(node: Option<&Node>) -> usize {
        node.map_or(0, |n| n.size)
    }

    /// Refresh both `height` and `size` after a child or `ids` change.
    fn update(node: &mut Node) {
        let l = Self::height_of(node.left.as_deref());
        let r = Self::height_of(node.right.as_deref());
        node.height = 1 + std::cmp::max(l, r);
        node.size = node.ids.len()
            + Self::size_of(node.left.as_deref())
            + Self::size_of(node.right.as_deref());
    }

    /// `height(left) - height(right)`. Positive means left-heavy.
    fn balance(node: &Node) -> i32 {
        Self::height_of(node.left.as_deref()) - Self::height_of(node.right.as_deref())
    }

    fn rotate_left(mut node: Box<Node>) -> Box<Node> {
        let mut pivot = node.right.take().unwrap();
        node.right = pivot.left.take();
        Self::update(&mut node);
        pivot.left = Some(node);
        Self::update(&mut pivot);
        pivot
    }

    fn rotate_right(mut node: Box<Node>) -> Box<Node> {
        let mut pivot = node.left.take().unwrap();
        node.left = pivot.right.take();
        Self::update(&mut node);
        pivot.right = Some(node);
        Self::update(&mut pivot);
        pivot
    }

    /// Restore the AVL invariant for a node whose children are already balanced.
    fn rebalance(mut node: Box<Node>) -> Box<Node> {
        Self::update(&mut node);
        let bf = Self::balance(&node);
        if (-1..=1).contains(&bf) {
            return node;
        }
        if bf < -1 {
            if Self::balance(node.right.as_deref().unwrap()) <= 0 {
                Self::rotate_left(node)
            } else {
                node.right = Some(Self::rotate_right(node.right.take().unwrap()));
                Self::rotate_left(node)
            }
        } else if Self::balance(node.left.as_deref().unwrap()) < 0 {
            node.left = Some(Self::rotate_left(node.left.take().unwrap()));
            Self::rotate_right(node)
        } else {
            Self::rotate_right(node)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_and_get() {
        let mut t = AvlTree::new();
        assert!(t.insert("Dune", 1));
        assert!(t.insert("Neuromancer", 2));
        assert_eq!(t.get("Dune"), Some(1));
        assert_eq!(t.get("neuromancer"), Some(2), "lookups are case-insensitive");
        assert_eq!(t.get("Missing"), None);
        assert_eq!(t.len(), 2);
    }

    #[test]
    fn duplicate_title_keeps_all_ids() {
        let mut t = AvlTree::new();
        assert!(t.insert("Dune", 1));
        assert!(t.insert("Dune", 9));
        assert!(!t.insert("Dune", 1), "same id must not grow the tree");
        assert_eq!(t.len(), 2);
        assert_eq!(t.get("Dune"), Some(1));
        assert_eq!(t.get_all("dune"), vec![1, 9]);
        assert_eq!(t.get_all("Missing"), Vec::<i32>::new());
    }

    #[test]
    fn in_order_is_sorted_case_insensitively() {
        let mut t = AvlTree::new();
        for title in ["Dune", "Alpha", "Zebra", " Neuromancer"] {
            t.insert(title, 1);
        }
        let keys: Vec<String> = t.in_order().into_iter().map(|(k, _)| k).collect();
        let mut sorted = ["Dune", "Alpha", "Zebra", " Neuromancer"].to_vec();
        sorted.sort_by_key(|s| fold_key(s));
        assert_eq!(keys, sorted);
    }

    #[test]
    fn get_folded_matches_get_on_prefolded_keys() {
        let mut t = AvlTree::new();
        for (i, title) in ["Dune", "Neuromancer", "Éclair"].iter().enumerate() {
            t.insert(*title, i as i32);
        }
        for title in ["Dune", "neuromancer", "eclair", "Missing"] {
            let folded = fold_key(title);
            assert_eq!(t.get_folded(&folded), t.get(title), "for {title:?}");
        }
    }

    #[test]
    fn height_stays_logarithmic_under_sorted_inserts() {
        let mut t = AvlTree::new();
        for i in 0..1000 {
            t.insert(format!("Title {i:06}"), i);
        }
        assert!(t.height() <= 20, "height was {}", t.height());
    }

    #[test]
    fn range_query_is_inclusive_and_case_insensitive() {
        let mut t = AvlTree::new();
        for (i, title) in ["Alpha", "Beta", "Gamma", "Delta"].iter().enumerate() {
            t.insert(*title, i as i32);
        }
        let got: Vec<String> = t
            .range("beta", "GAMMA", None)
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        assert_eq!(got, vec!["Beta", "Delta", "Gamma"]);
        assert_eq!(t.range("beta", "gamma", Some(2)).len(), 2);
        assert!(t.range("beta", "gamma", Some(0)).is_empty());
    }

    #[test]
    fn pagination_matches_in_order() {
        let mut t = AvlTree::new();
        for i in 0..10 {
            t.insert(key(i), i as i32);
        }
        let all = t.in_order();
        assert_eq!(t.in_order_page(0, 10), all);
        assert_eq!(t.in_order_page(3, 4), all[3..7].to_vec());
        assert!(t.in_order_page(20, 4).is_empty());
        assert!(t.in_order_page(0, 0).is_empty());
    }

    #[test]
    fn remove_handles_all_child_cases() {
        let mut t = AvlTree::new();
        for (i, title) in ["Alpha", "Beta", "Gamma", "Delta", "Epsilon"].iter().enumerate() {
            t.insert(*title, i as i32);
        }
        assert_eq!(t.remove("Gamma"), vec![2]); // two children
        assert_eq!(t.remove("Alpha"), vec![0]); // leaf-ish / one child
        assert!(t.remove("Missing").is_empty());
        assert_eq!(t.len(), 3);
        assert!(t.get("Gamma").is_none());
        let keys: Vec<String> = t.in_order().into_iter().map(|(k, _)| k).collect();
        let mut sorted = ["Beta", "Delta", "Epsilon"].to_vec();
        sorted.sort_by_key(|s| fold_key(s));
        assert_eq!(keys, sorted, "deletion must preserve the BST invariant");
    }

    // ---- invariant checker -------------------------------------------------

    /// Verify BST ordering, stored heights and balance factors at every node.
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
        assert!(!node.ids.is_empty(), "node {:?} has no ids", node.key);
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
        assert!(t.remove("anything").is_empty());
        assert!(t.range("A", "Z", None).is_empty());
        assert!(t.in_order().is_empty());
        assert_eq!(assert_avl_invariants(t.root.as_deref()), 0);
    }

    #[test]
    fn all_four_rotation_shapes() {
        let cases: [([&str; 3], &str); 4] = [
            (["C", "B", "A"], "B"), // LL
            (["A", "B", "C"], "B"), // RR
            (["C", "A", "B"], "B"), // LR
            (["A", "C", "B"], "B"), // RL
        ];
        for (inserts, expected_root) in cases {
            let mut t = AvlTree::new();
            for (i, k) in inserts.iter().enumerate() {
                assert!(t.insert(*k, i as i32));
            }
            assert_eq!(t.root.as_ref().unwrap().title, expected_root);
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

        for lo in 0..=n {
            for hi in 0..=n {
                let expected: Vec<(String, i32)> = (lo..=hi)
                    .filter(|&i| i < n)
                    .map(|i| (key(i), i as i32))
                    .collect();
                assert_eq!(
                    t.range(&key(lo), &key(hi), None),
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

        let mut order: Vec<usize> = (0..n).collect();
        let mut seed = 0x9E3779B97F4A7C15u64;
        for i in (1..n).rev() {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            order.swap(i, (seed as usize) % (i + 1));
        }

        for (step, &i) in order.iter().enumerate() {
            assert_eq!(t.remove(&key(i)), vec![i as i32]);
            assert_eq!(t.len(), n - step - 1);
            assert_eq!(t.get(&key(i)), None);
            assert!(t.remove(&key(n + 100)).is_empty(), "missing key must not mutate");
            let h = assert_avl_invariants(t.root.as_deref());
            assert_eq!(h, t.height());
            assert!(h <= 12, "height grew to {h} with {} nodes", t.len());

            let mut expected: Vec<usize> = order[step + 1..].to_vec();
            expected.sort_unstable();
            let actual: Vec<String> = t.in_order().into_iter().map(|(k, _)| k).collect();
            assert_eq!(actual, expected.iter().copied().map(key).collect::<Vec<_>>());
        }

        assert!(t.is_empty());
        assert!(t.insert(key(7), 70));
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
            let root_key = t.root.as_ref().unwrap().title.clone();
            assert!(!t.remove(&root_key).is_empty());
            assert_eq!(t.len(), 11 - step);
            assert_eq!(assert_avl_invariants(t.root.as_deref()), t.height());
        }
        assert!(t.is_empty());
        for i in 0..12 {
            assert!(t.insert(key(i), (i * 2) as i32));
        }
        assert_eq!(t.len(), 12);
        assert_eq!(t.get(&key(11)), Some(22));
        assert_eq!(assert_avl_invariants(t.root.as_deref()), t.height());
    }

    #[test]
    fn unusual_keys_remain_sorted_and_searchable() {
        let titles = ["", " ", "Dune", "Dune Messiah", "ä", "Éclair"];
        let mut t = AvlTree::new();
        for (i, title) in titles.iter().enumerate() {
            assert!(t.insert(*title, i as i32));
        }
        let mut expected: Vec<&str> = titles.to_vec();
        expected.sort_by_key(|s| fold_key(s));
        let got: Vec<String> = t.in_order().into_iter().map(|(k, _)| k).collect();
        assert_eq!(got, expected);
        assert_eq!(assert_avl_invariants(t.root.as_deref()), t.height());
        for (i, title) in titles.iter().enumerate() {
            assert_eq!(t.get(title), Some(i as i32));
            assert_eq!(
                t.range(title, title, None),
                vec![((*title).to_string(), i as i32)]
            );
            assert_eq!(t.remove(title), vec![i as i32]);
            assert_eq!(assert_avl_invariants(t.root.as_deref()), t.height());
        }
        assert!(t.is_empty());
    }

    #[test]
    fn case_variants_share_one_node() {
        let mut t = AvlTree::new();
        assert!(t.insert("A", 0));
        assert!(t.insert("a", 1));
        assert_eq!(t.len(), 2);
        assert_eq!(t.get("a"), Some(0));
        assert_eq!(t.get_all("A"), vec![0, 1]);
        assert_eq!(
            t.in_order(),
            vec![("A".to_string(), 0), ("A".to_string(), 1)]
        );
        assert_eq!(assert_avl_invariants(t.root.as_deref()), t.height());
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
        let mut oracle: BTreeMap<String, (String, i32)> = BTreeMap::new();
        let mut rng = Rng(0x9E3779B97F4A7C15);
        let pool = 60;

        for _ in 0..2000 {
            let i = (rng.next() as usize) % pool;
            let k = key(i);
            let folded = k.to_lowercase();
            let op = rng.next() % 10;
            if op < 6 {
                let expected_new = !oracle.contains_key(&folded);
                assert_eq!(t.insert(k.clone(), i as i32), expected_new);
                oracle.insert(folded, (k, i as i32));
            } else if op < 8 {
                let expected: Vec<i32> = oracle
                    .remove(&folded)
                    .map(|(_, id)| vec![id])
                    .unwrap_or_default();
                assert_eq!(t.remove(&k), expected);
            } else if op == 8 {
                assert_eq!(
                    t.get(&k),
                    oracle.get(&folded).map(|(_, id)| *id)
                );
            } else {
                let lo = key((rng.next() as usize) % (pool + 1));
                let hi = key((rng.next() as usize) % (pool + 1));
                if lo.to_lowercase() > hi.to_lowercase() {
                    assert!(t.range(&lo, &hi, None).is_empty());
                } else {
                    let expected: Vec<(String, i32)> = oracle
                        .range(lo.to_lowercase()..=hi.to_lowercase())
                        .map(|(_, (title, id))| (title.clone(), *id))
                        .collect();
                    assert_eq!(t.range(&lo, &hi, None), expected);
                }
            }
            assert_eq!(t.len(), oracle.len());
            let expected_pairs: Vec<(String, i32)> = oracle
                .values()
                .map(|(title, id)| (title.clone(), *id))
                .collect();
            assert_eq!(t.in_order(), expected_pairs);
            let h = assert_avl_invariants(t.root.as_deref());
            assert_eq!(h, t.height());
            assert!(h <= 16, "height {h} with {} nodes", t.len());
        }
    }
}
