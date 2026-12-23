// Scaffold-only: TODO bodies leave parameters and helper functions unused.
// Remove this line once all four modules are implemented, then fix any real
// warnings that remain.
#![allow(unused_variables, dead_code)]

//! A small, self-contained showcase of four classic data structures applied to
//! a library catalogue.
//!
//! This crate is intentionally dependency-free: the AVL tree, hash index,
//! prefix trie and co-borrow graph are all written from scratch. Every public
//! algorithm body is a `todo!()` with a hint — see `README.md` for the
//! implementation order and the complexity targets.

pub mod avl;
pub mod catalog;
pub mod db;
pub mod graph;
pub mod hash_index;
pub mod trie;

pub fn normalise(s: &str) -> String {
    s.chars()
            .filter(|c| c.is_ascii_alphabetic())
            .flat_map(|c| c.to_lowercase())
            .collect()
}