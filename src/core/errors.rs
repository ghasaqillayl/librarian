use thiserror::Error;

/// Shared error type for the librarian crate.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum LibrarianError {
    #[error("index {index} out of bounds for length {len}")]
    OutOfBounds { index: i32, len: usize },
    #[error("invalid book id {0}")]
    InvalidId(i32),
    #[error("book {0} not found")]
    BookNotFound(i32),
    #[error("duplicate isbn {0}")]
    DuplicateIsbn(String),
    #[error("duplicate book id {0}")]
    DuplicateId(i32),
    #[error("self-loop on book {id} is not allowed")]
    SelfLoop { id: i32 },
    #[error("edge weight must be at least 1")]
    InvalidWeight,
    #[error("database error: {0}")]
    Database(String),
    #[error("csv error: {0}")]
    Csv(String),
}

pub type Result<T> = std::result::Result<T, LibrarianError>;
