//! Undirected weighted co-borrow graph used for recommendations.
//!
//! Vertices are book ids. An edge means "these two books were checked out by
//! the same member"; its weight is the number of times that happened. The
//! adjacency list is keyed by book id in a `HashMap`, so sparse ids (gaps from
//! deleted rows) do not allocate empty slots for every missing id. Deleting a
//! node removes its key and every incident reverse edge, then shrinks the map.
//!
//! Complexity targets:
//! - `add_edge`: O(1) average
//! - `remove_node` / `remove_edge`: O(deg)
//! - `shortest_path`: O(V + E) BFS
//! - `recommend`: O((V + E) log V + k log k) Dijkstra, k = candidates returned

use std::cmp::Ordering as CmpOrdering;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};

use crate::errors::{LibrarianError, Result};

/// One unit of weighted shortest-path distance = one hop on an edge of weight 1.
const DIST_SCALE: u64 = 1000;
const MIN_EDGE_COST: u64 = 1;

/// Adjacency-list representation of the co-borrow graph.
pub struct CoBorrowGraph {
    adj: HashMap<i32, Vec<(i32, u32)>>,
}

#[derive(Copy, Clone)]
struct QueueItem {
    cost: u64,
    hops: usize,
    node: i32,
}

impl PartialEq for QueueItem {
    fn eq(&self, other: &Self) -> bool {
        self.cost == other.cost && self.hops == other.hops && self.node == other.node
    }
}

impl Eq for QueueItem {}

impl PartialOrd for QueueItem {
    fn partial_cmp(&self, other: &Self) -> Option<CmpOrdering> {
        Some(self.cmp(other))
    }
}

impl Ord for QueueItem {
    fn cmp(&self, other: &Self) -> CmpOrdering {
        // Reverse so `BinaryHeap` behaves as a min-heap by cost, then hops.
        other
            .cost
            .cmp(&self.cost)
            .then_with(|| other.hops.cmp(&self.hops))
            .then_with(|| other.node.cmp(&self.node))
    }
}

impl Default for CoBorrowGraph {
    fn default() -> Self {
        Self::new()
    }
}

impl CoBorrowGraph {
    /// Creates a new CoBorrow graph.
    pub fn new() -> Self {
        Self {
            adj: HashMap::new(),
        }
    }

    pub fn with_nodes(node_count: usize) -> Self {
        let mut adj = HashMap::new();
        for i in 0..node_count {
            if let Ok(id) = i32::try_from(i) {
                adj.insert(id, Vec::new());
            }
        }
        Self { adj }
    }

    pub fn node_count(&self) -> usize {
        self.adj.len()
    }

    /// Number of undirected edges currently stored.
    pub fn edge_count(&self) -> usize {
        self.adj.values().map(Vec::len).sum::<usize>() / 2
    }

    /// Make sure `node` exists as a vertex (even if it has no edges yet).
    pub fn ensure_node(&mut self, node: i32) -> Result<()> {
        usize::try_from(node).map_err(|_| LibrarianError::InvalidId(node))?;
        self.adj.entry(node).or_default();
        Ok(())
    }

    /// Add an undirected edge with weight 1, incrementing if it already exists.
    pub fn add_edge(&mut self, a: i32, b: i32) -> Result<()> {
        self.add_edge_weight(a, b, 1)
    }

    /// Add `weight` to an undirected edge, creating it if needed.
    pub fn add_edge_weight(&mut self, a: i32, b: i32, weight: u32) -> Result<()> {
        if weight == 0 {
            return Err(LibrarianError::InvalidWeight);
        }
        if a == b {
            return Err(LibrarianError::SelfLoop { id: a });
        }
        // Validate both ids before touching the map.
        usize::try_from(a).map_err(|_| LibrarianError::InvalidId(a))?;
        usize::try_from(b).map_err(|_| LibrarianError::InvalidId(b))?;

        Self::add_weight(&mut self.adj, a, b, weight);
        Self::add_weight(&mut self.adj, b, a, weight);
        Ok(())
    }

    fn add_weight(adj: &mut HashMap<i32, Vec<(i32, u32)>>, from: i32, to: i32, weight: u32) {
        let edges = adj.entry(from).or_default();
        if let Some(edge) = edges.iter_mut().find(|(id, _)| *id == to) {
            edge.1 = edge.1.saturating_add(weight);
        } else {
            edges.push((to, weight));
        }
    }

    /// Remove an edge between two vertices, returning its weight if it existed.
    pub fn remove_edge(&mut self, a: i32, b: i32) -> Option<u32> {
        let weight = self
            .adj
            .get(&a)?
            .iter()
            .find(|(id, _)| *id == b)
            .map(|(_, weight)| *weight)?;
        if let Some(edges) = self.adj.get_mut(&a) {
            edges.retain(|(id, _)| *id != b);
        }
        if let Some(edges) = self.adj.get_mut(&b) {
            edges.retain(|(id, _)| *id != a);
        }
        Some(weight)
    }

    /// Delete a vertex and all edges incident to it, then reclaim map capacity.
    /// Returns `true` if the vertex existed.
    pub fn remove_node(&mut self, node: i32) -> bool {
        let Some(edges) = self.adj.remove(&node) else {
            return false;
        };
        for (neighbor, _) in edges {
            if let Some(back) = self.adj.get_mut(&neighbor) {
                back.retain(|(id, _)| *id != node);
            }
        }
        self.adj.shrink_to_fit();
        true
    }

    /// The neighbours of a vertex (order is not significant).
    pub fn neighbors(&self, node: i32) -> &[(i32, u32)] {
        self.adj.get(&node).map_or(&[], |vec| &vec[..])
    }

    /// Weight of the edge between two vertices, if present.
    pub fn edge_weight(&self, a: i32, b: i32) -> Option<u32> {
        self.neighbors(a)
            .iter()
            .find(|(id, _)| *id == b)
            .map(|(_, weight)| *weight)
    }

    pub fn degree(&self, node: i32) -> usize {
        self.adj.get(&node).map_or(0, Vec::len)
    }

    /// Sum of weights of all edges incident to `node`.
    pub fn weighted_degree(&self, node: i32) -> u32 {
        self.adj
            .get(&node)
            .map_or(0, |vec| vec.iter().map(|(_, weight)| *weight).sum())
    }

    /// Books within `max_depth` hops of `seed`, excluding the seed itself.
    ///
    /// Uses Dijkstra where an edge of weight `w` costs `1 / w`, so books more
    /// frequently borrowed together are treated as closer. Return
    /// `(book_id, weighted_distance)` pairs ordered by: smaller distance first,
    /// then higher degree, then smaller id as a stable tie-break. Return at most
    /// `limit` pairs.
    pub fn recommend(&self, seed: i32, max_depth: usize, limit: usize) -> Vec<(i32, f64)> {
        if limit == 0 || max_depth == 0 || !self.adj.contains_key(&seed) {
            return Vec::new();
        }

        let mut dist: HashMap<i32, u64> = HashMap::new();
        let mut hops: HashMap<i32, usize> = HashMap::new();
        let mut finalized: HashSet<i32> = HashSet::new();
        let mut heap = BinaryHeap::new();
        let mut candidates: Vec<(i32, u64)> = Vec::new();

        dist.insert(seed, 0);
        hops.insert(seed, 0);
        heap.push(QueueItem {
            cost: 0,
            hops: 0,
            node: seed,
        });

        while let Some(item) = heap.pop() {
            let node = item.node;
            if finalized.contains(&node) {
                continue;
            }
            if item.cost > dist.get(&node).copied().unwrap_or(u64::MAX) {
                continue;
            }
            finalized.insert(node);

            if node != seed {
                candidates.push((node, item.cost));
            }
            if item.hops >= max_depth {
                continue;
            }

            for &(neighbor, weight) in self.neighbors(node) {
                if finalized.contains(&neighbor) {
                    continue;
                }
                let edge_cost = (DIST_SCALE / u64::from(weight.max(1))).max(MIN_EDGE_COST);
                let new_cost = item.cost.saturating_add(edge_cost);
                let new_hops = item.hops + 1;

                let old_cost = dist.get(&neighbor).copied().unwrap_or(u64::MAX);
                let old_hops = hops.get(&neighbor).copied().unwrap_or(usize::MAX);
                if new_cost < old_cost || (new_cost == old_cost && new_hops < old_hops) {
                    dist.insert(neighbor, new_cost);
                    hops.insert(neighbor, new_hops);
                    heap.push(QueueItem {
                        cost: new_cost,
                        hops: new_hops,
                        node: neighbor,
                    });
                }
            }
        }

        candidates.sort_by_key(|&(id, cost)| (cost, std::cmp::Reverse(self.degree(id)), id));
        candidates.truncate(limit);
        candidates
            .into_iter()
            .map(|(id, cost)| (id, cost as f64 / DIST_SCALE as f64))
            .collect()
    }

    /// Shortest hop count path, or `None` if disconnected. Includes both ends.
    pub fn shortest_path(&self, from: i32, to: i32) -> Option<Vec<i32>> {
        if !self.adj.contains_key(&from) || !self.adj.contains_key(&to) {
            return None;
        }
        if from == to {
            return Some(vec![from]);
        }

        let mut visited = HashSet::new();
        let mut parent: HashMap<i32, i32> = HashMap::new();
        let mut queue: VecDeque<i32> = VecDeque::new();

        queue.push_back(from);
        visited.insert(from);

        let mut found = false;

        while let Some(node) = queue.pop_front() {
            for &(neighbor, _weight) in self.neighbors(node) {
                if !self.adj.contains_key(&neighbor) || !visited.insert(neighbor) {
                    continue;
                }
                parent.insert(neighbor, node);

                if neighbor == to {
                    found = true;
                    break;
                }
                queue.push_back(neighbor);
            }
            if found {
                break;
            }
        }

        if !found {
            return None;
        }

        let mut path = Vec::new();
        let mut cur = Some(to);
        while let Some(node) = cur {
            path.push(node);
            cur = parent.get(&node).copied();
        }
        path.reverse();
        Some(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chain() -> CoBorrowGraph {
        let mut g = CoBorrowGraph::with_nodes(5);
        g.add_edge(0, 1).unwrap();
        g.add_edge(1, 2).unwrap();
        g.add_edge(2, 3).unwrap();
        g
    }

    #[test]
    fn shortest_path_is_a_bfs_path() {
        let g = chain();
        assert_eq!(g.shortest_path(0, 3), Some(vec![0, 1, 2, 3]));
        assert_eq!(g.shortest_path(3, 0), Some(vec![3, 2, 1, 0]));
        assert_eq!(g.shortest_path(0, 4), None); // vertex 4 is isolated
    }

    #[test]
    fn recommend_respects_depth_and_excludes_seed() {
        let g = chain();
        let got = g.recommend(0, 2, 10);
        let ids: Vec<i32> = got.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, vec![1, 2]);
        assert!(ids.contains(&1) && !ids.contains(&0));
        assert_eq!(got[0].1, 1.0);
        assert_eq!(got[1].1, 2.0);
    }

    #[test]
    fn recommend_orders_by_degree_then_id_at_equal_distance() {
        let mut g = CoBorrowGraph::with_nodes(6);
        g.add_edge(0, 1).unwrap();
        g.add_edge(0, 2).unwrap();
        g.add_edge(1, 3).unwrap();
        g.add_edge(1, 4).unwrap();
        g.add_edge(2, 5).unwrap();
        let got = g.recommend(0, 1, 10);
        assert_eq!(got[0].0, 1, "degree 3 should beat degree 2");
    }

    #[test]
    fn recommend_prefers_stronger_co_borrow_edges() {
        let mut g = CoBorrowGraph::with_nodes(3);
        for _ in 0..5 {
            g.add_edge(0, 1).unwrap();
        }
        g.add_edge(0, 2).unwrap();
        assert_eq!(g.edge_weight(0, 1), Some(5));
        assert_eq!(g.edge_weight(0, 2), Some(1));

        let got = g.recommend(0, 1, 10);
        assert_eq!(got[0].0, 1);
        assert_eq!(got[0].1, 0.2);
        assert_eq!(got[1].0, 2);
        assert_eq!(got[1].1, 1.0);
    }

    #[test]
    fn limit_is_enforced() {
        let g = chain();
        assert_eq!(g.recommend(0, 4, 2).len(), 2);
        assert!(g.recommend(0, 4, 0).is_empty());
    }

    #[test]
    fn self_loops_are_rejected_without_mutating_graph() {
        let mut g = CoBorrowGraph::with_nodes(3);
        assert_eq!(g.add_edge(0, 0), Err(LibrarianError::SelfLoop { id: 0 }));
        assert!(g.neighbors(0).is_empty());
    }

    #[test]
    fn invalid_vertex_does_not_leave_a_half_edge() {
        let mut g = CoBorrowGraph::with_nodes(2);
        assert_eq!(g.add_edge(0, -1), Err(LibrarianError::InvalidId(-1)));
        assert!(g.neighbors(0).is_empty());
        assert_eq!(g.node_count(), 2);
    }

    #[test]
    fn sparse_ids_only_allocate_used_nodes() {
        let mut g = CoBorrowGraph::with_nodes(0);
        g.add_edge(5, 9).unwrap();
        assert_eq!(g.node_count(), 2, "gaps in ids must not allocate empty nodes");
        assert_eq!(g.neighbors(5), &[(9, 1)]);
        assert_eq!(g.degree(9), 1);
        assert_eq!(g.weighted_degree(9), 1);
        assert_eq!(g.degree(-1), 0);
        assert_eq!(g.weighted_degree(99), 0);
    }

    #[test]
    fn deleting_a_node_removes_reverse_edges_and_shrinks() {
        let mut g = CoBorrowGraph::with_nodes(0);
        g.add_edge(0, 1).unwrap();
        g.add_edge(1, 2).unwrap();
        g.add_edge(2, 3).unwrap();
        assert_eq!(g.node_count(), 4);
        assert_eq!(g.edge_count(), 3);

        assert!(g.remove_node(1));
        assert!(!g.remove_node(1));

        assert_eq!(g.node_count(), 3);
        assert_eq!(g.edge_count(), 1);
        assert!(g.neighbors(0).is_empty(), "reverse edge 0 -> 1 removed");
        assert!(g.neighbors(2).iter().all(|(id, _)| *id != 1));
        assert_eq!(g.edge_weight(2, 3), Some(1));
        assert_eq!(g.shortest_path(0, 2), None);
    }

    #[test]
    fn remove_edge_removes_both_directions() {
        let mut g = CoBorrowGraph::with_nodes(0);
        g.add_edge_weight(0, 1, 4).unwrap();
        assert_eq!(g.remove_edge(0, 1), Some(4));
        assert_eq!(g.remove_edge(0, 1), None);
        assert!(g.neighbors(0).is_empty());
        assert!(g.neighbors(1).is_empty());
    }
}
