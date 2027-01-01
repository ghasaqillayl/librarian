//! Undirected, time-aware weighted co-borrow graph used for recommendations.
//!
//! Vertices are book ids. An edge means "these two books were checked out by
//! the same member"; `Edge.weight` is the lifetime event count while `Edge.score`
//! is an exponentially decayed weight (half-life 90 days by default) so recent
//! co-borrows outrank older high-count edges. `last_coborrow_at` is kept for
//! display. The adjacency list is keyed by book id so sparse ids allocate no
//! empty slots; deleting a node removes its key and reverse edges.
//!
//! Complexity targets:
//! - `add_edge` / `add_timed_edge`: O(deg)
//! - `remove_node` / `remove_edge`: O(deg)
//! - `shortest_path`: O(V + E) BFS
//! - `recommend_at`: O((V + E) log V) worst case, stops early after `limit`
//!   finalized nodes (Dijkstra finalizes in increasing cost order)

use std::cmp::Ordering as CmpOrdering;
use std::collections::{BinaryHeap, HashMap, HashSet};

use chrono::{DateTime, Utc};

use crate::errors::{LibrarianError, Result};
use crate::structs::queue::Queue;
use crate::structs::sort::merge_sort_by;

/// One unit of weighted shortest-path distance = one hop on an edge of score 1.
const DIST_SCALE: u64 = 1000;
const MIN_EDGE_COST: u64 = 10;
pub const DEFAULT_HALF_LIFE_DAYS: f64 = 90.0;
const SECONDS_PER_DAY: f64 = 86_400.0;

/// Metadata stored on each undirected edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edge {
    /// Lifetime number of co-borrow events.
    pub weight: u32,
    /// Time-decayed co-borrow score at the catalog snapshot.
    pub score: f64,
    /// Timestamp of the newest co-borrow event (for display).
    pub last_coborrow_at: Option<DateTime<Utc>>,
}

/// Adjacency-list representation of the co-borrow graph.
pub struct CoBorrowGraph {
    adj: HashMap<i32, Vec<(i32, Edge)>>,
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

    pub fn ensure_node(&mut self, node: i32) -> Result<()> {
        usize::try_from(node).map_err(|_| LibrarianError::InvalidId(node))?;
        self.adj.entry(node).or_default();
        Ok(())
    }

    /// Add an undirected edge with raw weight 1 and score 1 (used by CLI/tests).
    pub fn add_edge(&mut self, a: i32, b: i32) -> Result<()> {
        self.add_edge_weight(a, b, 1)
    }

    /// Add `weight` raw units and `weight` score units (used by CLI/tests).
    pub fn add_edge_weight(&mut self, a: i32, b: i32, weight: u32) -> Result<()> {
        self.add_timed_edge(a, b, weight, weight as f64, None)
    }

    /// Add a co-borrow event with explicit decayed score and timestamp.
    pub fn add_timed_edge(
        &mut self,
        a: i32,
        b: i32,
        weight: u32,
        score: f64,
        last_coborrow_at: Option<DateTime<Utc>>,
    ) -> Result<()> {
        if weight == 0 {
            return Err(LibrarianError::InvalidWeight);
        }
        if !score.is_finite() || score <= 0.0 {
            return Err(LibrarianError::InvalidWeight);
        }
        if a == b {
            return Err(LibrarianError::SelfLoop { id: a });
        }
        usize::try_from(a).map_err(|_| LibrarianError::InvalidId(a))?;
        usize::try_from(b).map_err(|_| LibrarianError::InvalidId(b))?;

        let edge = Edge {
            weight,
            score,
            last_coborrow_at,
        };
        Self::add_edge_entry(&mut self.adj, a, b, edge);
        Self::add_edge_entry(&mut self.adj, b, a, edge);
        Ok(())
    }

    fn add_edge_entry(adj: &mut HashMap<i32, Vec<(i32, Edge)>>, from: i32, to: i32, edge: Edge) {
        let edges = adj.entry(from).or_default();
        if let Some(entry) = edges.iter_mut().find(|(id, _)| *id == to) {
            entry.1.weight = entry.1.weight.saturating_add(edge.weight);
            entry.1.score += edge.score;
            entry.1.last_coborrow_at = match (entry.1.last_coborrow_at, edge.last_coborrow_at) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (Some(a), None) => Some(a),
                (None, b) => b,
            };
        } else {
            edges.push((to, edge));
        }
    }

    /// Remove an edge between two vertices, returning its raw weight if present.
    pub fn remove_edge(&mut self, a: i32, b: i32) -> Option<u32> {
        let weight = self
            .adj
            .get(&a)?
            .iter()
            .find(|(id, _)| *id == b)
            .map(|(_, edge)| edge.weight)?;
        if let Some(edges) = self.adj.get_mut(&a) {
            edges.retain(|(id, _)| *id != b);
        }
        if let Some(edges) = self.adj.get_mut(&b) {
            edges.retain(|(id, _)| *id != a);
        }
        Some(weight)
    }

    /// Delete a vertex and all incident edges, reclaiming map capacity.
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

    /// The neighbours of a vertex with their edge metadata.
    pub fn neighbors(&self, node: i32) -> &[(i32, Edge)] {
        self.adj.get(&node).map_or(&[], |vec| &vec[..])
    }

    /// Lifetime weight of the edge between two vertices, if present.
    pub fn edge_weight(&self, a: i32, b: i32) -> Option<u32> {
        self.neighbors(a)
            .iter()
            .find(|(id, _)| *id == b)
            .map(|(_, edge)| edge.weight)
    }

    pub fn degree(&self, node: i32) -> usize {
        self.adj.get(&node).map_or(0, Vec::len)
    }

    /// Sum of raw weights of all edges incident to `node`.
    pub fn weighted_degree(&self, node: i32) -> u32 {
        self.adj
            .get(&node)
            .map_or(0, |vec| vec.iter().map(|(_, edge)| edge.weight).sum())
    }

    /// Recommendations using default half-life and no extra elapsed decay.
    pub fn recommend(&self, seed: i32, max_depth: usize, limit: usize) -> Vec<(i32, f64)> {
        self.recommend_at(seed, max_depth, limit, DEFAULT_HALF_LIFE_DAYS, Utc::now(), Utc::now())
            .into_iter()
            .map(|(id, distance, _, _)| (id, distance))
            .collect()
    }

    /// Time-aware recommendations. Edge cost uses the decayed score, further
    /// decayed by `(now - snapshot_at) / half_life_days` so recommendations stay
    /// recency-aware between catalog refreshes. Stops as soon as `limit` nodes
    /// are finalized (Dijkstra order guarantees no later node can be closer).
    /// Returns `(book_id, distance, effective_score, last_coborrow_at)`.
    pub fn recommend_at(
        &self,
        seed: i32,
        max_depth: usize,
        limit: usize,
        half_life_days: f64,
        now: DateTime<Utc>,
        snapshot_at: DateTime<Utc>,
    ) -> Vec<(i32, f64, f64, Option<DateTime<Utc>>)> {
        if limit == 0 || max_depth == 0 || !self.adj.contains_key(&seed) {
            return Vec::new();
        }
        let half_life = half_life_days.max(1.0);
        let elapsed_days = (now - snapshot_at)
            .num_seconds()
            .max(0) as f64
            / SECONDS_PER_DAY;
        let global_decay = 0.5_f64.powf(elapsed_days / half_life);

        let mut dist: HashMap<i32, u64> = HashMap::new();
        let mut hops: HashMap<i32, usize> = HashMap::new();
        let mut finalized: HashSet<i32> = HashSet::new();
        let mut heap = BinaryHeap::new();
        let mut found: Vec<(i32, u64, Option<DateTime<Utc>>)> = Vec::new();

        dist.insert(seed, 0);
        hops.insert(seed, 0);
        heap.push(QueueItem {
            cost: 0,
            hops: 0,
            node: seed,
        });

        while let Some(item) = heap.pop() {
            let node = item.node;
            if finalized.contains(&node) || item.cost > dist.get(&node).copied().unwrap_or(u64::MAX)
            {
                continue;
            }
            finalized.insert(node);

            if node != seed {
                let edge = self
                    .adj
                    .get(&seed)
                    .and_then(|edges| edges.iter().find(|(id, _)| *id == node))
                    .map(|(_, edge)| *edge);
                found.push((node, item.cost, edge.and_then(|e| e.last_coborrow_at)));
                if found.len() >= limit {
                    break;
                }
            }
            if item.hops >= max_depth {
                continue;
            }

            for &(neighbor, edge) in self.neighbors(node) {
                if finalized.contains(&neighbor) {
                    continue;
                }
                let effective_score = (edge.score * global_decay).max(f64::MIN_POSITIVE);
                let edge_cost =
                    (DIST_SCALE as f64 / effective_score).max(MIN_EDGE_COST as f64) as u64;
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

        merge_sort_by(&mut found, &mut |&(id_a, cost_a, _), &(id_b, cost_b, _)| {
            cost_a
                .cmp(&cost_b)
                .then_with(|| self.degree(id_b).cmp(&self.degree(id_a)))
                .then_with(|| id_a.cmp(&id_b))
        });
        found.truncate(limit);
        found
            .into_iter()
            .map(|(id, cost, last)| {
                // Recover the direct edge score for display when available.
                let score = self
                    .adj
                    .get(&seed)
                    .and_then(|edges| edges.iter().find(|(n, _)| *n == id))
                    .map(|(_, edge)| edge.score * global_decay)
                    .unwrap_or(0.0);
                (id, cost as f64 / DIST_SCALE as f64, score, last)
            })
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
        let mut queue = Queue::new();
        queue.push(from);
        visited.insert(from);

        let mut found = false;
        while let Some(node) = queue.pop() {
            for &(neighbor, _) in self.neighbors(node) {
                if !self.adj.contains_key(&neighbor) || !visited.insert(neighbor) {
                    continue;
                }
                parent.insert(neighbor, node);
                if neighbor == to {
                    found = true;
                    break;
                }
                queue.push(neighbor);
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
    use chrono::Duration as ChronoDuration;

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
        assert_eq!(g.shortest_path(0, 4), None);
    }

    #[test]
    fn recommend_respects_depth_and_excludes_seed() {
        let g = chain();
        let got = g.recommend(0, 2, 10);
        let ids: Vec<i32> = got.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, vec![1, 2]);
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
    fn recency_beats_older_high_count_edges() {
        let now = Utc::now();
        let mut g = CoBorrowGraph::new();
        for id in [0, 1, 2] {
            g.ensure_node(id).unwrap();
        }
        // Ten events a year ago: score ≈ 10 * 0.5^(365/90) ≈ 0.59
        g.add_timed_edge(0, 1, 10, 0.59, Some(now - ChronoDuration::days(365)))
            .unwrap();
        // One event today: score = 1.0
        g.add_timed_edge(0, 2, 1, 1.0, Some(now)).unwrap();

        let got = g.recommend_at(0, 1, 10, 90.0, now, now);
        assert_eq!(got[0].0, 2, "recent edge must outrank old high-count edge");
        assert!(got[0].1 < got[1].1);
    }

    #[test]
    fn lazy_decay_reduces_old_scores_between_refreshes() {
        let now = Utc::now();
        let mut g = CoBorrowGraph::new();
        g.add_timed_edge(0, 1, 1, 1.0, Some(now)).unwrap();
        let fresh = g.recommend_at(0, 1, 10, 90.0, now, now);
        let later = g.recommend_at(0, 1, 10, 90.0, now + ChronoDuration::days(90), now);
        assert!((later[0].1 - 2.0).abs() < 0.01, "one half-life doubles distance");
        assert_eq!(fresh[0].1, 1.0);
    }

    #[test]
    fn early_exit_matches_full_expansion() {
        let mut g = CoBorrowGraph::with_nodes(8);
        for i in 1..8 {
            g.add_edge(0, i).unwrap();
        }
        let full = g.recommend(0, 2, 100);
        let limited = g.recommend(0, 2, 3);
        assert_eq!(limited, full[..3]);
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
        assert_eq!(g.node_count(), 2);
        assert_eq!(g.neighbors(5)[0].0, 9);
        assert_eq!(g.neighbors(5)[0].1.weight, 1);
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
