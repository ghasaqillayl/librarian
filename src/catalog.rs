//! Wiring layer: connects the four hand-written structures into one catalogue.
//!
//! This file is deliberately complete — it contains no algorithms, only calls
//! into them. If a command panics with "not yet implemented", the structure it
//! reaches into still needs its TODO filled in.

use crate::avl::AvlTree;
use crate::graph::CoBorrowGraph;
use crate::hash_index::HashIndex;
use crate::trie::Trie;

/// Minimal book record. (Type definitions are scaffolding, not the exercise.)
#[derive(Debug, Clone)]
pub struct Book {
    pub id: i32,
    pub isbn: String,
    pub author: String,
    pub title: String,
}

/// All four indexes over the same set of books.
pub struct Catalog {
    pub by_title: AvlTree,
    pub by_isbn: HashIndex,
    pub titles: Trie,
    pub graph: CoBorrowGraph,
    books: Vec<Book>,
}

impl Catalog {
    /// `max_books` sizes the graph and the hash table up front.
    pub fn new(max_books: usize) -> Self {
        Self {
            by_title: AvlTree::new(),
            by_isbn: HashIndex::with_capacity(max_books.max(16)),
            titles: Trie::new(),
            graph: CoBorrowGraph::with_nodes(max_books),
            books: Vec::new(),
        }
    }

    /// Add a book to all four structures and return its id.
    pub fn add_book(&mut self, isbn: &str, title: &str, author: &str) -> i32 {
        let id = self.books.len() as i32;
        self.books.push(Book {
            id,
            isbn: isbn.to_string(),
            author: author.to_string(),
            title: title.to_string(),
        });
        self.by_isbn.insert(isbn, id);
        self.by_title.insert(title.to_string(), id);
        self.titles.insert(title);
        id
    }

    /// O(1) average lookup through the hand-written hash index.
    pub fn find_by_isbn(&self, isbn: &str) -> Option<&Book> {
        self.by_isbn.get(isbn).and_then(|id| self.book(id))
    }

    /// O(log n) exact lookup through the AVL tree.
    pub fn find_by_title(&self, title: &str) -> Option<&Book> {
        self.by_title.get(title).and_then(|id| self.book(id))
    }

    /// Prefix autocomplete through the trie.
    pub fn autocomplete(&self, prefix: &str, limit: usize) -> Vec<String> {
        self.titles.prefixes(prefix, limit)
    }

    /// Record that two books were checked out together.
    pub fn record_checkout(&mut self, a: i32, b: i32) {
        self.graph.add_edge(a, b);
    }

    /// Recommendations through BFS over the co-borrow graph.
    pub fn recommend(&self, seed: i32, depth: usize, limit: usize) -> Vec<(&Book, usize)> {
        self.graph
            .recommend(seed, depth, limit)
            .into_iter()
            .filter_map(|(id, d)| self.book(id).map(|book| (book, d)))
            .collect()
    }

    pub fn book(&self, id: i32) -> Option<&Book> {
        usize::try_from(id).ok().and_then(|i| self.books.get(i))
    }

    pub fn book_count(&self) -> usize {
        self.books.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_wires_all_four_structures() {
        let mut c = Catalog::new(10);
        let a = c.add_book("9780000000001", "Dune", "Frank Herbert");
        let b = c.add_book("9780000000002", "Dune Messiah", "Frank Herbert");
        assert_eq!(c.find_by_isbn("9780000000001").unwrap().title, "Dune");
        assert_eq!(c.find_by_title("Dune").unwrap().id, a);
        assert_eq!(c.autocomplete("dune", 10), vec!["Dune", "Dune Messiah"]);
        c.record_checkout(a, b);
        assert_eq!(c.recommend(a, 1, 10)[0].0.id, b);
    }
}
