//! A small, self-contained showcase of hand-written data structures applied to
//! a library catalogue.
//!
//! The AVL tree, hash index, prefix trie, co-borrow graph and inverted index are
//! all written from scratch. `sqlx` is used only as persistence plumbing.

pub mod analytics;
pub mod appstate;
pub mod auth;
pub mod auth_db;
pub mod catalog;
pub mod catalogue_db;
pub mod circulation;
pub mod db;
pub mod demo;
pub mod enrich;
pub mod errors;
pub mod metadata;
pub mod server;
pub mod structs;

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Accent-insensitive lowercase alphanumeric key used by the trie and inverted
/// index: `Élusione` and `Elusione` fold to the same key.
pub fn normalise(s: &str) -> String {
    s.nfkd()
        .filter(|c| !is_combining_mark(*c) && c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Accent-insensitive lowercase key that preserves spaces and punctuation
/// (used by the AVL tree so `Dune` and `Dune Messiah` stay distinct).
pub fn fold_key(s: &str) -> String {
    s.nfkd()
        .filter(|c| !is_combining_mark(*c))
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

/// Normalised word tokens for the inverted index (split first, then normalise
/// each word so word boundaries survive accent folding).
pub fn tokenise(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .map(normalise)
        .filter(|word| word.len() >= 2)
        .collect()
}
