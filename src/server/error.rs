//! Maps domain errors to the JSON error envelope returned by the HTTP API.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

use crate::errors::LibrarianError;

#[derive(Debug)]
pub enum AppError {
    BookNotFound(i32),
    IsbnNotFound(String),
    InvalidInput(String),
    DuplicateIsbn(String),
    DuplicateId(i32),
    SelfLoop(i32),
    NoPath,
    Internal(String),
}

impl AppError {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::InvalidInput(message.into())
    }

    fn code(&self) -> &'static str {
        match self {
            Self::BookNotFound(_) | Self::IsbnNotFound(_) => "book_not_found",
            Self::InvalidInput(_) => "invalid_input",
            Self::DuplicateIsbn(_) => "duplicate_isbn",
            Self::DuplicateId(_) => "duplicate_id",
            Self::SelfLoop(_) => "self_loop",
            Self::NoPath => "no_path",
            Self::Internal(_) => "internal_error",
        }
    }

    fn status(&self) -> StatusCode {
        match self {
            Self::BookNotFound(_) | Self::IsbnNotFound(_) | Self::NoPath => StatusCode::NOT_FOUND,
            Self::InvalidInput(_) | Self::SelfLoop(_) => StatusCode::BAD_REQUEST,
            Self::DuplicateIsbn(_) | Self::DuplicateId(_) => StatusCode::CONFLICT,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl From<LibrarianError> for AppError {
    fn from(err: LibrarianError) -> Self {
        match err {
            LibrarianError::BookNotFound(id) => Self::BookNotFound(id),
            LibrarianError::DuplicateIsbn(isbn) => Self::DuplicateIsbn(isbn),
            LibrarianError::DuplicateId(id) => Self::DuplicateId(id),
            LibrarianError::SelfLoop { id } => Self::SelfLoop(id),
            LibrarianError::InvalidId(_)
            | LibrarianError::OutOfBounds { .. }
            | LibrarianError::InvalidWeight
            | LibrarianError::Csv(_) => Self::InvalidInput(err.to_string()),
            LibrarianError::Database(message) => {
                if message.contains("UNIQUE constraint failed: books.isbn") {
                    Self::DuplicateIsbn(message)
                } else {
                    Self::Internal(message)
                }
            }
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.status();
        let code = self.code();
        let message = match &self {
            Self::BookNotFound(id) => format!("book {id} not found"),
            Self::IsbnNotFound(isbn) => format!("book with isbn {isbn} not found"),
            Self::InvalidInput(message) | Self::Internal(message) => message.clone(),
            Self::DuplicateIsbn(isbn) => format!("duplicate isbn {isbn}"),
            Self::DuplicateId(id) => format!("duplicate book id {id}"),
            Self::SelfLoop(id) => format!("self-loop on book {id} is not allowed"),
            Self::NoPath => "no path between the two books".to_string(),
        };
        let body = Json(json!({ "error": { "code": code, "message": message } }));
        (status, body).into_response()
    }
}
