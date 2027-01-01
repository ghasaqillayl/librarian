//! A small, self-contained showcase of hand-written data structures applied to
//! a library catalogue.
//!
//! Source layout:
//! - `core`: shared errors and text normalisation
//! - `domain`: auth, catalogue, circulation and analytics modules
//! - `storage`: SQLite persistence plumbing
//! - `server`: Axum HTTP API and shared state
//! - `structs`: AVL tree, hash index, prefix trie, inverted index and graph
//!
//! The legacy flat module paths (`librarian::auth`, `librarian::catalog`,
//! `librarian::db`, ...) stay available as re-exports for callers and tests.

mod core;
mod domain;
mod storage;

pub mod server;
pub mod structs;

pub use core::errors;
pub use core::text::{fold_key, normalise, normalise_isbn, tokenise};

pub use domain::analytics;
pub use domain::auth::service as auth;
pub use domain::auth::store as auth_db;
pub use domain::catalog::enrich;
pub use domain::catalog::memory as catalog;
pub use domain::catalog::metadata;
pub use domain::catalog::queries as catalogue_db;
pub use domain::circulation::demo;
pub use domain::circulation::service as circulation;

pub use server::state as appstate;
pub use storage::db;
