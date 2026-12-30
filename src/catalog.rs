//! Wiring layer: connects the four hand-written structures into one catalogue.
//!
//! The indexes and the book map are private; callers go through the facade so
//! validation, ISBN normalisation and id resolution happen in one place.

use std::collections::HashMap;

use crate::errors::{LibrarianError, Result};
use crate::normalise_isbn;
use crate::structs::avl::AvlTree;
use crate::structs::graph::CoBorrowGraph;
use crate::structs::hash_index::HashIndex;
use crate::structs::trie::Trie;

pub type BookId = i32;

/// Minimal book record.
#[derive(Debug, Clone)]
pub struct Book {
    pub id: i32,
    pub isbn: String,
    pub author: String,
    pub title: String,
}

/// Snapshot of in-memory structure sizes for `/api/stats` and the CLI.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogStats {
    pub books: usize,
    pub isbns: usize,
    pub titles: usize,
    pub avl_len: usize,
    pub avl_height: i32,
    pub graph_nodes: usize,
    pub graph_edges: usize,
    pub hash_load_factor: f64,
}

/// All four indexes over the same set of books.
pub struct Catalog {
    by_title: AvlTree,
    by_isbn: HashIndex,
    titles: Trie,
    graph: CoBorrowGraph,
    books: HashMap<BookId, Book>,
}

impl Catalog {
    /// `max_books` sizes the hash table up front; the graph grows as ids arrive.
    pub fn new(max_books: usize) -> Self {
        Self {
            by_title: AvlTree::new(),
            by_isbn: HashIndex::with_capacity(max_books.max(16)),
            titles: Trie::new(),
            graph: CoBorrowGraph::new(),
            books: HashMap::new(),
        }
    }

    /// Build a catalogue from flat rows, preserving explicit ids and weights.
    pub fn from_snapshot<I, J>(books: I, edges: J) -> Result<Self>
    where
        I: IntoIterator<Item = (BookId, String, String, String)>,
        J: IntoIterator<Item = (BookId, BookId, u32)>,
    {
        let books: Vec<_> = books.into_iter().collect();
        let mut catalog = Catalog::new(books.len().max(16));
        for (id, isbn, title, author) in books {
            catalog.add_book(id, &isbn, &title, &author)?;
        }
        for (a, b, weight) in edges {
            catalog.record_checkout_weighted(a, b, weight)?;
        }
        Ok(catalog)
    }

    /// Add a book under the DB-generated `id` to all four structures.
    pub fn add_book(&mut self, id: BookId, isbn: &str, title: &str, author: &str) -> Result<()> {
        usize::try_from(id).map_err(|_| LibrarianError::InvalidId(id))?;
        if self.books.contains_key(&id) {
            return Err(LibrarianError::DuplicateId(id));
        }

        let isbn = normalise_isbn(isbn);
        if self.by_isbn.get(&isbn).is_some() {
            return Err(LibrarianError::DuplicateIsbn(isbn));
        }

        // All fallible checks are done before any structure is mutated.
        self.graph.ensure_node(id)?;

        self.books.insert(
            id,
            Book {
                id,
                isbn: isbn.clone(),
                author: author.to_string(),
                title: title.to_string(),
            },
        );
        self.by_isbn.insert(&isbn, id);
        self.by_title.insert(title.to_string(), id);
        self.titles.insert(id, title);
        Ok(())
    }

    /// Remove a book from every index and delete its graph node/edges.
    pub fn remove_book(&mut self, id: BookId) -> Result<()> {
        let book = self
            .books
            .remove(&id)
            .ok_or(LibrarianError::BookNotFound(id))?;
        self.by_isbn.remove(&book.isbn);
        self.by_title.remove_id(&book.title, id);
        self.titles.remove(id, &book.title);
        self.graph.remove_node(id);
        Ok(())
    }

    /// O(1) average lookup through the hand-written hash index.
    pub fn find_by_isbn(&self, isbn: &str) -> Option<&Book> {
        let isbn = normalise_isbn(isbn);
        self.by_isbn.get(&isbn).and_then(|id| self.book(id))
    }

    /// O(log n) case-insensitive exact lookup through the AVL tree. Returns all
    /// books sharing a title.
    pub fn find_by_title(&self, title: &str) -> Vec<&Book> {
        self.by_title
            .get_all(title)
            .into_iter()
            .filter_map(|id| self.book(id))
            .collect()
    }

    /// Prefix autocomplete through the trie; each result carries its book id.
    pub fn autocomplete(&self, prefix: &str, limit: usize) -> Vec<&Book> {
        self.titles
            .prefixes(prefix, limit)
            .into_iter()
            .filter_map(|(id, _)| self.book(id))
            .collect()
    }

    /// Inclusive title range from the AVL tree, optionally capped.
    pub fn title_range(&self, lo: &str, hi: &str, limit: Option<usize>) -> Vec<&Book> {
        self.by_title
            .range(lo, hi, limit)
            .into_iter()
            .filter_map(|(_, id)| self.book(id))
            .collect()
    }

    /// Paginated alphabetical browse backed by an in-order AVL walk.
    pub fn list_by_title(&self, offset: usize, limit: usize) -> Vec<&Book> {
        self.by_title
            .in_order_page(offset, limit)
            .into_iter()
            .filter_map(|(_, id)| self.book(id))
            .collect()
    }

    /// Record that two books were checked out together, incrementing the edge
    /// weight. Validates both ids and rejects self-loops.
    pub fn record_checkout(&mut self, a: BookId, b: BookId) -> Result<()> {
        self.record_checkout_weighted(a, b, 1)
    }

    /// Record a pre-aggregated co-borrow weight (used when loading SQLite).
    pub fn record_checkout_weighted(&mut self, a: BookId, b: BookId, weight: u32) -> Result<()> {
        if self.book(a).is_none() {
            return Err(LibrarianError::BookNotFound(a));
        }
        if self.book(b).is_none() {
            return Err(LibrarianError::BookNotFound(b));
        }
        self.graph.add_edge_weight(a, b, weight)
    }

    /// Recommendations through weighted Dijkstra over the co-borrow graph.
    pub fn recommend(&self, seed: BookId, depth: usize, limit: usize) -> Vec<(&Book, f64)> {
        self.graph
            .recommend(seed, depth, limit)
            .into_iter()
            .filter_map(|(id, distance)| self.book(id).map(|book| (book, distance)))
            .collect()
    }

    /// Direct co-borrow neighbours of a book with their edge weights.
    pub fn neighbors(&self, id: BookId) -> Vec<(&Book, u32)> {
        self.graph
            .neighbors(id)
            .iter()
            .filter_map(|&(neighbor, weight)| self.book(neighbor).map(|book| (book, weight)))
            .collect()
    }

    /// Shortest hop path between two books, resolved to book records.
    pub fn shortest_path(&self, from: BookId, to: BookId) -> Option<Vec<&Book>> {
        let ids = self.graph.shortest_path(from, to)?;
        ids.into_iter().map(|id| self.book(id)).collect()
    }

    pub fn book(&self, id: BookId) -> Option<&Book> {
        self.books.get(&id)
    }

    pub fn book_count(&self) -> usize {
        self.books.len()
    }

    pub fn stats(&self) -> CatalogStats {
        CatalogStats {
            books: self.books.len(),
            isbns: self.by_isbn.len(),
            titles: self.titles.len(),
            avl_len: self.by_title.len(),
            avl_height: self.by_title.height(),
            graph_nodes: self.graph.node_count(),
            graph_edges: self.graph.edge_count(),
            hash_load_factor: self.by_isbn.load_factor(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Catalog {
        let mut c = Catalog::new(10);
        c.add_book(0, "9780000000001", "Dune", "Frank Herbert")
            .unwrap();
        c.add_book(1, "9780000000002", "Dune Messiah", "Frank Herbert")
            .unwrap();
        c
    }

    #[test]
    fn catalogue_wires_all_four_structures() {
        let mut c = sample();
        assert_eq!(c.find_by_isbn("978-0000000001").unwrap().title, "Dune");
        assert_eq!(c.find_by_title("dune")[0].id, 0);
        let prefix: Vec<i32> = c.autocomplete("dune", 10).iter().map(|b| b.id).collect();
        assert_eq!(prefix, vec![0, 1]);
        c.record_checkout(0, 1).unwrap();
        let recs = c.recommend(0, 1, 10);
        assert_eq!(recs[0].0.id, 1);
        assert_eq!(recs[0].1, 1.0);
    }

    #[test]
    fn validation_and_normalisation_happen_at_the_boundary() {
        let mut c = sample();
        assert_eq!(
            c.add_book(2, "9780000000001", "Other", "Someone"),
            Err(LibrarianError::DuplicateIsbn("9780000000001".to_string()))
        );
        assert_eq!(
            c.add_book(0, "9780000000003", "Other", "Someone"),
            Err(LibrarianError::DuplicateId(0))
        );
        assert_eq!(
            c.add_book(-1, "9780000000004", "Other", "Someone"),
            Err(LibrarianError::InvalidId(-1))
        );
        assert_eq!(c.book_count(), 2);
    }

    #[test]
    fn checkout_validates_books_and_rejects_self_loops() {
        let mut c = sample();
        assert_eq!(
            c.record_checkout(0, 99),
            Err(LibrarianError::BookNotFound(99))
        );
        assert_eq!(
            c.record_checkout(0, 0),
            Err(LibrarianError::SelfLoop { id: 0 })
        );
        c.record_checkout(0, 1).unwrap();
        c.record_checkout(0, 1).unwrap();
        assert_eq!(c.neighbors(0)[0].1, 2);
    }

    #[test]
    fn facade_paging_range_path_and_stats() {
        let mut c = sample();
        c.add_book(5, "9780000000005", "1984", "George Orwell")
            .unwrap();
        assert_eq!(c.find_by_title("DUNE MESSIAH")[0].id, 1);
        assert_eq!(c.list_by_title(0, 2).len(), 2);
        assert_eq!(c.list_by_title(2, 2).len(), 1);
        assert_eq!(c.title_range("dune", "dune messiah", None).len(), 2);
        c.record_checkout(0, 1).unwrap();
        c.record_checkout(1, 5).unwrap();
        let path: Vec<i32> = c
            .shortest_path(0, 5)
            .unwrap()
            .into_iter()
            .map(|b| b.id)
            .collect();
        assert_eq!(path, vec![0, 1, 5]);
        let stats = c.stats();
        assert_eq!(stats.books, 3);
        assert_eq!(stats.titles, 3);
        assert_eq!(stats.graph_edges, 2);
        assert_eq!(stats.graph_nodes, 3);
    }

    #[test]
    fn from_snapshot_preserves_sparse_ids_and_weights() {
        let c = Catalog::from_snapshot(
            vec![
                (
                    5,
                    "9780000000005".to_string(),
                    "1984".to_string(),
                    "Orwell".to_string(),
                ),
                (
                    9,
                    "9780000000009".to_string(),
                    "Dune".to_string(),
                    "Herbert".to_string(),
                ),
            ],
            vec![(5, 9, 3)],
        )
        .unwrap();
        assert_eq!(c.book_count(), 2);
        assert!(c.book(5).is_some());
        assert!(c.book(0).is_none());
        assert_eq!(c.neighbors(5)[0].1, 3);
        assert_eq!(c.stats().graph_nodes, 2);
    }

    #[test]
    fn autocomplete_is_case_insensitive_for_stored_titles_and_queries() {
        let mut c = Catalog::new(10);
        c.add_book(0, "9780000000010", "Dune", "Frank Herbert")
            .unwrap();
        c.add_book(1, "9780000000011", "DUNE MESSIAH", "Frank Herbert")
            .unwrap();
        c.add_book(2, "9780000000012", "Children of Dune", "Frank Herbert")
            .unwrap();

        let lower: Vec<i32> = c.autocomplete("dune", 10).iter().map(|b| b.id).collect();
        let upper: Vec<i32> = c.autocomplete("DUNE", 10).iter().map(|b| b.id).collect();
        let mixed: Vec<i32> = c.autocomplete("DuNe", 10).iter().map(|b| b.id).collect();
        assert_eq!(lower, vec![0, 1]);
        assert_eq!(upper, vec![0, 1]);
        assert_eq!(mixed, vec![0, 1]);
    }

    #[test]
    fn remove_book_cleans_every_index_and_shrinks_the_graph() {
        let mut c = sample();
        c.add_book(5, "9780000000005", "1984", "George Orwell")
            .unwrap();
        c.record_checkout(0, 1).unwrap();
        c.record_checkout(1, 5).unwrap();
        assert_eq!(c.stats().graph_nodes, 3);

        c.remove_book(1).unwrap();

        assert!(c.book(1).is_none());
        assert!(c.find_by_isbn("9780000000002").is_none());
        assert!(c.find_by_title("Dune Messiah").is_empty());
        assert!(c.autocomplete("dune", 10).iter().all(|b| b.id != 1));
        assert!(c.neighbors(0).is_empty());
        assert!(c.neighbors(5).is_empty());

        let stats = c.stats();
        assert_eq!(stats.books, 2);
        assert_eq!(stats.isbns, 2);
        assert_eq!(stats.titles, 2);
        assert_eq!(stats.graph_nodes, 2);
        assert_eq!(stats.graph_edges, 0);
        assert_eq!(c.remove_book(1), Err(LibrarianError::BookNotFound(1)));
    }

    #[test]
    fn remove_book_keeps_other_book_with_same_title() {
        let mut c = Catalog::new(10);
        c.add_book(0, "9780000000020", "Dune", "Frank Herbert")
            .unwrap();
        c.add_book(1, "9780000000021", "Dune", "Frank Herbert")
            .unwrap();

        c.remove_book(0).unwrap();

        let remaining: Vec<i32> = c.find_by_title("Dune").iter().map(|b| b.id).collect();
        assert_eq!(remaining, vec![1]);
        let autocomplete: Vec<i32> = c.autocomplete("dune", 10).iter().map(|b| b.id).collect();
        assert_eq!(autocomplete, vec![1]);
    }
}
