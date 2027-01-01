//! Wiring layer: connects the hand-written structures into one catalogue.
//!
//! The indexes and the book map are private; callers go through the facade so
//! validation, ISBN normalisation and id resolution happen in one place.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};

use crate::errors::{LibrarianError, Result};
use crate::fold_key;
use crate::normalise_isbn;
use crate::structs::avl::AvlTree;
use crate::structs::graph::{CoBorrowGraph, DEFAULT_HALF_LIFE_DAYS, Edge};
use crate::structs::hash_index::HashIndex;
use crate::structs::inverted_index::{FIELD_AUTHOR, FIELD_SUBJECT, FIELD_TITLE, InvertedIndex};
use crate::structs::sort::merge_sort_by;
use crate::structs::trie::Trie;

pub type BookId = i32;

/// Optional enriched metadata loaded from `books` + `book_subjects`/`book_genres`.
#[derive(Debug, Clone, Default)]
pub struct BookMeta {
    pub publish_year: Option<i32>,
    pub language: Option<String>,
    pub publisher: Option<String>,
    pub cover_id: Option<i64>,
    pub subjects: Vec<String>,
    pub genres: Vec<String>,
    pub popularity: u32,
}

/// Book record held in the in-memory catalogue.
#[derive(Debug, Clone)]
pub struct Book {
    pub id: i32,
    pub isbn: String,
    pub author: String,
    pub title: String,
    pub publish_year: Option<i32>,
    pub language: Option<String>,
    pub publisher: Option<String>,
    pub cover_id: Option<i64>,
    pub subjects: Vec<String>,
    pub genres: Vec<String>,
    pub popularity: u32,
}

impl Book {
    pub fn new(id: i32, isbn: String, title: String, author: String, meta: BookMeta) -> Self {
        Self {
            id,
            isbn,
            title,
            author,
            publish_year: meta.publish_year,
            language: meta.language,
            publisher: meta.publisher,
            cover_id: meta.cover_id,
            subjects: meta.subjects,
            genres: meta.genres,
            popularity: meta.popularity,
        }
    }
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
    pub inverted_terms: usize,
}

/// Detailed recommendation carrying decayed score and recency timestamp.
#[derive(Debug, Clone)]
pub struct RecommendationInfo<'a> {
    pub book: &'a Book,
    pub distance: f64,
    pub score: f64,
    pub last_coborrow_at: Option<DateTime<Utc>>,
}

/// All indexes over the same set of books.
pub struct Catalog {
    by_title: AvlTree,
    by_isbn: HashIndex,
    titles: Trie,
    authors: Trie,
    inverted: InvertedIndex,
    graph: CoBorrowGraph,
    books: HashMap<BookId, Book>,
    /// Per-author `(book_count, popularity_sum)` keyed by folded author name so
    /// index/unindex stay O(1) instead of scanning every book.
    author_stats: HashMap<String, (usize, u32)>,
    snapshot_at: DateTime<Utc>,
}

impl Catalog {
    /// `max_books` sizes the hash table up front; the graph grows as ids arrive.
    pub fn new(max_books: usize) -> Self {
        Self {
            by_title: AvlTree::new(),
            by_isbn: HashIndex::with_capacity(max_books.max(16)),
            titles: Trie::new(),
            authors: Trie::new(),
            inverted: InvertedIndex::new(),
            graph: CoBorrowGraph::new(),
            books: HashMap::new(),
            author_stats: HashMap::new(),
            snapshot_at: Utc::now(),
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

    /// Add a book under the DB-generated `id` to all structures.
    pub fn add_book(&mut self, id: BookId, isbn: &str, title: &str, author: &str) -> Result<()> {
        self.add_book_enriched(id, isbn, title, author, BookMeta::default())
    }

    /// Add a book with full metadata.
    pub fn add_book_enriched(
        &mut self,
        id: BookId,
        isbn: &str,
        title: &str,
        author: &str,
        meta: BookMeta,
    ) -> Result<()> {
        usize::try_from(id).map_err(|_| LibrarianError::InvalidId(id))?;
        if self.books.contains_key(&id) {
            return Err(LibrarianError::DuplicateId(id));
        }
        let isbn = normalise_isbn(isbn);
        if self.by_isbn.get(&isbn).is_some() {
            return Err(LibrarianError::DuplicateIsbn(isbn));
        }
        self.graph.ensure_node(id)?;

        let book = Book::new(id, isbn.clone(), title.to_string(), author.to_string(), meta);
        self.index_book(&book);
        self.books.insert(id, book);
        Ok(())
    }

    fn index_book(&mut self, book: &Book) {
        self.by_isbn.insert(&book.isbn, book.id);
        self.by_title.insert(book.title.clone(), book.id);
        self.titles
            .insert_with_popularity(book.id, &book.title, book.popularity);

        let key = fold_key(&book.author);
        let entry = self.author_stats.entry(key).or_insert((0, 0));
        entry.0 += 1;
        entry.1 = entry.1.saturating_add(book.popularity);
        let author_popularity = entry.1;
        self.authors
            .insert_with_popularity(0, &book.author, author_popularity);

        let mut terms = Vec::with_capacity(book.subjects.len() + 2);
        terms.push((book.title.clone(), FIELD_TITLE));
        terms.push((book.author.clone(), FIELD_AUTHOR));
        terms.push((book.isbn.clone(), FIELD_TITLE));
        for subject in &book.subjects {
            terms.push((subject.clone(), FIELD_SUBJECT));
        }
        self.inverted.insert(book.id, &terms);
    }

    fn unindex_book(&mut self, book: &Book) {
        self.by_isbn.remove(&book.isbn);
        self.by_title.remove_id(&book.title, book.id);
        self.titles.remove(book.id, &book.title);
        self.inverted.remove(book.id);
        let key = fold_key(&book.author);
        let remove_author = if let Some(entry) = self.author_stats.get_mut(&key) {
            entry.0 = entry.0.saturating_sub(1);
            entry.1 = entry.1.saturating_sub(book.popularity);
            if entry.0 == 0 {
                true
            } else {
                self.authors.set_popularity(0, &book.author, entry.1);
                false
            }
        } else {
            false
        };
        if remove_author {
            self.author_stats.remove(&key);
            self.authors.remove(0, &book.author);
        }
    }

    /// Remove a book from every index and delete its graph node/edges.
    pub fn remove_book(&mut self, id: BookId) -> Result<()> {
        let book = self
            .books
            .remove(&id)
            .ok_or(LibrarianError::BookNotFound(id))?;
        self.unindex_book(&book);
        self.graph.remove_node(id);
        Ok(())
    }

    /// Targeted in-memory update after `PATCH /api/books/{id}`, preserving the
    /// graph, popularity and metadata without a full reload from SQLite.
    pub fn update_book(
        &mut self,
        id: BookId,
        isbn: &str,
        title: &str,
        author: &str,
    ) -> Result<()> {
        let isbn = normalise_isbn(isbn);
        let mut book = self
            .books
            .remove(&id)
            .ok_or(LibrarianError::BookNotFound(id))?;
        if self.by_isbn.get(&isbn).is_some_and(|other| other != id) {
            self.books.insert(id, book);
            return Err(LibrarianError::DuplicateIsbn(isbn));
        }
        self.unindex_book(&book);
        book.isbn = isbn;
        book.title = title.to_string();
        book.author = author.to_string();
        self.index_book(&book);
        self.books.insert(id, book);
        Ok(())
    }

    /// Increment a book's popularity (used on real checkouts).
    pub fn bump_popularity(&mut self, id: BookId) -> bool {
        let Some(book) = self.books.get_mut(&id) else {
            return false;
        };
        book.popularity = book.popularity.saturating_add(1);
        let popularity = book.popularity;
        let title = book.title.clone();
        let author = book.author.clone();
        self.titles
            .set_popularity(id, &title, popularity);
        let key = fold_key(&author);
        let author_popularity = if let Some(entry) = self.author_stats.get_mut(&key) {
            entry.1 = entry.1.saturating_add(1);
            entry.1
        } else {
            0
        };
        self.authors
            .set_popularity(0, &author, author_popularity);
        true
    }

    pub fn snapshot_at(&self) -> DateTime<Utc> {
        self.snapshot_at
    }

    pub fn set_snapshot_at(&mut self, at: DateTime<Utc>) {
        self.snapshot_at = at;
    }

    /// O(1) average lookup through the hand-written hash index.
    pub fn find_by_isbn(&self, isbn: &str) -> Option<&Book> {
        let isbn = normalise_isbn(isbn);
        self.by_isbn.get(&isbn).and_then(|id| self.book(id))
    }

    /// O(log n) accent-insensitive exact lookup through the AVL tree.
    pub fn find_by_title(&self, title: &str) -> Vec<&Book> {
        self.by_title
            .get_all(title)
            .into_iter()
            .filter_map(|id| self.book(id))
            .collect()
    }

    /// Popularity-ranked prefix autocomplete through the title trie.
    pub fn autocomplete(&self, prefix: &str, limit: usize) -> Vec<&Book> {
        self.titles
            .prefixes(prefix, limit)
            .into_iter()
            .filter_map(|(id, _)| self.book(id))
            .collect()
    }

    /// Popularity-ranked author prefix autocomplete.
    pub fn author_autocomplete(&self, prefix: &str, limit: usize) -> Vec<String> {
        self.authors
            .prefixes(prefix, limit)
            .into_iter()
            .map(|(_, label)| label)
            .collect()
    }

    /// Full-text search through the inverted index; ranked by field-weight sum,
    /// then popularity, then title (deterministic, no IDF).
    pub fn full_text_search(&self, query: &str, limit: usize) -> Vec<(&Book, u32)> {
        let mut hits: Vec<(&Book, u32)> = self
            .inverted
            .search(query, limit.max(1))
            .into_iter()
            .filter_map(|(id, score)| self.book(id).map(|book| (book, score)))
            .collect();
        merge_sort_by(
            &mut hits,
            &mut |&(book_a, score_a), &(book_b, score_b)| {
                score_b
                    .cmp(&score_a)
                    .then_with(|| book_b.popularity.cmp(&book_a.popularity))
                    .then_with(|| book_a.title.cmp(&book_b.title))
            },
        );
        hits.truncate(limit);
        hits
    }

    pub fn inverted_terms(&self) -> usize {
        self.inverted.len()
    }

    /// Inclusive title range from the AVL tree, optionally capped.
    pub fn title_range(&self, lo: &str, hi: &str, limit: Option<usize>) -> Vec<&Book> {
        self.by_title
            .range(lo, hi, limit)
            .into_iter()
            .filter_map(|(_, id)| self.book(id))
            .collect()
    }

    /// Rank-based paginated alphabetical browse backed by the AVL tree.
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

    /// Record a pre-aggregated co-borrow weight (used by CLI/tests).
    pub fn record_checkout_weighted(&mut self, a: BookId, b: BookId, weight: u32) -> Result<()> {
        self.record_checkout_timed(a, b, weight, weight as f64, None)
    }

    /// Record a time-aware edge with decayed score and newest event timestamp.
    pub fn record_checkout_timed(
        &mut self,
        a: BookId,
        b: BookId,
        weight: u32,
        score: f64,
        last_coborrow_at: Option<DateTime<Utc>>,
    ) -> Result<()> {
        if self.book(a).is_none() {
            return Err(LibrarianError::BookNotFound(a));
        }
        if self.book(b).is_none() {
            return Err(LibrarianError::BookNotFound(b));
        }
        self.graph
            .add_timed_edge(a, b, weight, score, last_coborrow_at)
    }

    /// Time-aware recommendations through weighted Dijkstra over the graph.
    pub fn recommend_at(
        &self,
        seed: BookId,
        depth: usize,
        limit: usize,
        half_life_days: f64,
        now: DateTime<Utc>,
    ) -> Vec<RecommendationInfo<'_>> {
        self.graph
            .recommend_at(seed, depth, limit, half_life_days, now, self.snapshot_at)
            .into_iter()
            .filter_map(|(id, distance, score, last)| {
                self.book(id).map(|book| RecommendationInfo {
                    book,
                    distance,
                    score,
                    last_coborrow_at: last,
                })
            })
            .collect()
    }

    /// Recommendations using default half-life and no extra elapsed decay.
    pub fn recommend(&self, seed: BookId, depth: usize, limit: usize) -> Vec<(&Book, f64)> {
        self.recommend_at(seed, depth, limit, DEFAULT_HALF_LIFE_DAYS, Utc::now())
            .into_iter()
            .map(|info| (info.book, info.distance))
            .collect()
    }

    /// Direct co-borrow neighbours with edge metadata.
    pub fn neighbors_detailed(&self, id: BookId) -> Vec<(&Book, Edge)> {
        self.graph
            .neighbors(id)
            .iter()
            .filter_map(|&(neighbor, edge)| self.book(neighbor).map(|book| (book, edge)))
            .collect()
    }

    /// Direct co-borrow neighbours with their raw edge weights.
    pub fn neighbors(&self, id: BookId) -> Vec<(&Book, u32)> {
        self.neighbors_detailed(id)
            .into_iter()
            .map(|(book, edge)| (book, edge.weight))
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

    /// All book ids in ascending order (used by demo seeding).
    pub fn books_ids_sorted(&self) -> Vec<i32> {
        let mut ids: Vec<i32> = self.books.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// Distinct genre/author/language facets with counts.
    pub fn facets(&self) -> (Vec<(String, usize)>, Vec<(String, usize)>, Vec<(String, usize)>) {
        let mut genres: HashMap<&str, usize> = HashMap::new();
        let mut langs: HashMap<&str, usize> = HashMap::new();
        let mut authors: HashMap<&str, usize> = HashMap::new();
        for book in self.books.values() {
            for genre in &book.genres {
                *genres.entry(genre.as_str()).or_insert(0) += 1;
            }
            if let Some(lang) = &book.language {
                *langs.entry(lang.as_str()).or_insert(0) += 1;
            }
            *authors.entry(book.author.as_str()).or_insert(0) += 1;
        }
        let sorted = |map: HashMap<&str, usize>| {
            let mut items: Vec<(String, usize)> = map
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect();
            items.sort_by_key(|(k, v)| (std::cmp::Reverse(*v), k.clone()));
            items
        };
        (sorted(genres), sorted(langs), sorted(authors))
    }

    /// Distinct subjects with counts (top `limit`).
    pub fn subject_facets(&self, limit: usize) -> Vec<(String, usize)> {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        let mut seen: HashSet<(i32, &str)> = HashSet::new();
        for book in self.books.values() {
            for subject in &book.subjects {
                if seen.insert((book.id, subject.as_str())) {
                    *counts.entry(subject.as_str()).or_insert(0) += 1;
                }
            }
        }
        let mut items: Vec<(String, usize)> = counts
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        items.sort_by_key(|(k, v)| (std::cmp::Reverse(*v), k.clone()));
        items.truncate(limit);
        items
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
            inverted_terms: self.inverted.len(),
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
    fn catalogue_wires_all_structures() {
        let mut c = sample();
        assert_eq!(c.find_by_isbn("978-0000000001").unwrap().title, "Dune");
        assert_eq!(c.find_by_title("dune")[0].id, 0);
        let prefix: Vec<i32> = c.autocomplete("dune", 10).iter().map(|b| b.id).collect();
        assert_eq!(prefix, vec![0, 1]);
        assert_eq!(c.author_autocomplete("frank", 10), vec!["Frank Herbert"]);
        assert_eq!(c.full_text_search("dune messiah", 10)[0].0.id, 1);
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
        assert!(c.full_text_search("messiah", 10).is_empty());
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

    #[test]
    fn targeted_update_changes_indexes_without_rebuilding() {
        let mut c = sample();
        c.record_checkout(0, 1).unwrap();
        c.update_book(0, "9780000000099", "Élusione", "Another Author")
            .unwrap();
        assert_eq!(c.find_by_isbn("9780000000099").unwrap().id, 0);
        assert_eq!(c.find_by_title("elusione")[0].id, 0);
        assert_eq!(c.autocomplete("elus", 5)[0].id, 0);
        assert_eq!(c.author_autocomplete("another", 5), vec!["Another Author"]);
        assert_eq!(c.neighbors(0)[0].0.id, 1, "graph edges survive targeted update");
        assert_eq!(c.stats().graph_edges, 1);
    }
}
