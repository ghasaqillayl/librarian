//! A small, self-contained showcase of four classic data structures applied to
//! a library catalogue.
//!
//! This crate is intentionally dependency-free for the data structures: the AVL
//! tree, hash index, prefix trie and co-borrow graph are all written from
//! scratch. `sqlx` is used only as persistence plumbing.

pub mod avl;
pub mod catalog;
pub mod db;
pub mod errors;
pub mod graph;
pub mod hash_index;
pub mod trie;

/// Lowercase alphanumeric key used by the trie and AVL ordering.
pub fn normalise(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Canonical ISBN form: strip separators and uppercase any trailing `X`.
pub fn normalise_isbn(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}
