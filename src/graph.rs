//! Undirected co-borrow graph used for recommendations.
//!
//! Vertices are book ids (dense, `0..node_count`). An edge means "these two
//! books were checked out by the same member". An adjacency list is the right
//! representation when the graph is sparse, which a library almost always is.
//!
//! Complexity targets:
//! - `add_edge`: O(1) amortised
//! - `shortest_path`: O(V + E) BFS
//! - `recommend`: O(V + E + k log k), k = candidates considered

/// Adjacency-list representation of the co-borrow graph.
pub struct CoBorrowGraph {
    adj: Vec<Vec<i32>>,
}

impl CoBorrowGraph {
    /// Create a graph with `n` isolated vertices. (Already implemented.)
    pub fn with_nodes(n: usize) -> Self {
        Self { adj: vec![Vec::new(); n] }
    }

    pub fn node_count(&self) -> usize {
        self.adj.len()
    }

    /// Add an undirected edge, ignoring duplicates and self-loops.
    pub fn add_edge(&mut self, a: i32, b: i32) {
        todo!("CoBorrowGraph::add_edge — validate both ids; if a == b return; push b into adj[a] and a into adj[b] only when not already present");
    }

    /// The neighbours of a vertex (order is not significant).
    pub fn neighbors(&self, node: i32) -> &[i32] {
        todo!("CoBorrowGraph::neighbors — index the adjacency vector and return a slice");
    }

    pub fn degree(&self, node: i32) -> usize {
        todo!("CoBorrowGraph::degree — neighbours.len()");
    }

    /// Books within `max_depth` hops of `seed`, excluding the seed itself.
    ///
    /// Return `(book_id, distance)` pairs ordered by: smaller distance first,
    /// then higher degree (more-connected books are better suggestions), then
    /// smaller id as a stable tie-break. Return at most `limit` pairs.
    pub fn recommend(&self, seed: i32, max_depth: usize, limit: usize) -> Vec<(i32, usize)> {
        todo!("CoBorrowGraph::recommend — BFS from seed with a visited set and per-node distance; stop expanding past max_depth; collect visited != seed, sort by (distance asc, degree desc, id asc), truncate to limit");
    }

    /// Shortest hop count path, or `None` if disconnected. Includes both ends.
    pub fn shortest_path(&self, from: i32, to: i32) -> Option<Vec<i32>> {
        todo!("CoBorrowGraph::shortest_path — BFS with a parent map; reconstruct by walking parents back from `to`; return None if `to` was never reached");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chain() -> CoBorrowGraph {
        let mut g = CoBorrowGraph::with_nodes(5);
        g.add_edge(0, 1);
        g.add_edge(1, 2);
        g.add_edge(2, 3);
        g
    }

    #[test]
    fn add_edge_is_undirected_and_deduplicated() {
        let mut g = CoBorrowGraph::with_nodes(3);
        g.add_edge(0, 1);
        g.add_edge(0, 1);
        g.add_edge(2, 2); // self-loop ignored
        assert_eq!(g.degree(0), 1);
        assert_eq!(g.degree(1), 1);
        assert_eq!(g.degree(2), 0);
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
        assert_eq!(got[0].1, 1);
        assert_eq!(got[1].1, 2);
    }

    #[test]
    fn recommend_orders_by_degree_then_id_at_equal_distance() {
        let mut g = CoBorrowGraph::with_nodes(6);
        g.add_edge(0, 1);
        g.add_edge(0, 2);
        g.add_edge(1, 3);
        g.add_edge(1, 4);
        g.add_edge(2, 5);
        let got = g.recommend(0, 1, 10);
        assert_eq!(got[0].0, 1, "degree 3 should beat degree 2");
    }

    #[test]
    fn limit_is_enforced() {
        let g = chain();
        assert_eq!(g.recommend(0, 4, 2).len(), 2);
        assert!(g.recommend(0, 4, 0).is_empty());
    }
}
