//! Request/response shapes and boundary validation for the HTTP API.

use serde::{Deserialize, Serialize};

use super::error::AppError;
use crate::catalog::{Book, CatalogStats};
use crate::normalise_isbn;

pub const DEFAULT_LIMIT: usize = 20;
pub const MAX_LIMIT: usize = 50;

#[derive(Debug, Clone, Serialize)]
pub struct BookDto {
    pub id: i32,
    pub isbn: String,
    pub title: String,
    pub author: String,
}

impl From<&Book> for BookDto {
    fn from(book: &Book) -> Self {
        Self {
            id: book.id,
            isbn: book.isbn.clone(),
            title: book.title.clone(),
            author: book.author.clone(),
        }
    }
}

impl From<(i32, String, String, String)> for BookDto {
    fn from((id, isbn, title, author): (i32, String, String, String)) -> Self {
        Self {
            id,
            isbn,
            title,
            author,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateBookRequest {
    pub isbn: String,
    pub title: String,
    pub author: String,
}

impl CreateBookRequest {
    /// Normalise and validate, returning `(isbn, title, author)`.
    pub fn validate(self) -> Result<(String, String, String), AppError> {
        let isbn = normalise_isbn(&self.isbn);
        if isbn.is_empty() {
            return Err(AppError::invalid("isbn must not be empty"));
        }
        let title = self.title.trim().to_string();
        if title.is_empty() {
            return Err(AppError::invalid("title must not be empty"));
        }
        let author = self.author.trim().to_string();
        if author.is_empty() {
            return Err(AppError::invalid("author must not be empty"));
        }
        Ok((isbn, title, author))
    }
}

#[derive(Debug, Deserialize)]
pub struct UpdateBookRequest {
    pub isbn: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
}

impl UpdateBookRequest {
    /// Merge supplied fields over the existing book and return the new values.
    pub fn apply(self, existing: &Book) -> Result<(String, String, String), AppError> {
        let isbn = match self.isbn {
            Some(raw) => {
                let isbn = normalise_isbn(&raw);
                if isbn.is_empty() {
                    return Err(AppError::invalid("isbn must not be empty"));
                }
                isbn
            }
            None => existing.isbn.clone(),
        };
        let title = match self.title {
            Some(raw) => {
                let title = raw.trim().to_string();
                if title.is_empty() {
                    return Err(AppError::invalid("title must not be empty"));
                }
                title
            }
            None => existing.title.clone(),
        };
        let author = match self.author {
            Some(raw) => {
                let author = raw.trim().to_string();
                if author.is_empty() {
                    return Err(AppError::invalid("author must not be empty"));
                }
                author
            }
            None => existing.author.clone(),
        };
        Ok((isbn, title, author))
    }
}

#[derive(Debug, Deserialize)]
pub struct CoBorrowRequest {
    pub a: i32,
    pub b: i32,
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub offset: Option<i64>,
    pub limit: Option<i64>,
    pub sort: Option<String>,
}

impl ListQuery {
    pub fn offset(&self) -> Result<u32, AppError> {
        match self.offset.unwrap_or(0) {
            offset if offset < 0 => Err(AppError::invalid("offset must not be negative")),
            offset => u32::try_from(offset).map_err(|_| AppError::invalid("offset is too large")),
        }
    }

    pub fn limit(&self) -> Result<usize, AppError> {
        parse_limit(self.limit)
    }
}

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: String,
    pub limit: Option<i64>,
}

impl SearchQuery {
    pub fn limit(&self) -> Result<usize, AppError> {
        parse_limit(Some(self.limit.unwrap_or(10)))
    }
}

#[derive(Debug, Deserialize)]
pub struct RangeQuery {
    pub lo: String,
    pub hi: String,
    pub limit: Option<i64>,
}

impl RangeQuery {
    pub fn limit(&self) -> Result<Option<usize>, AppError> {
        match self.limit {
            Some(limit) => Ok(Some(parse_limit(Some(limit))?)),
            None => Ok(None),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct RecommendationQuery {
    pub depth: Option<i64>,
    pub limit: Option<i64>,
}

impl RecommendationQuery {
    /// Depth is capped to 1..=5; limit defaults to 20 and caps at 50.
    pub fn depth(&self) -> Result<usize, AppError> {
        let depth = self.depth.unwrap_or(2);
        if depth < 1 {
            return Err(AppError::invalid("depth must be at least 1"));
        }
        Ok(usize::try_from(depth).unwrap_or(5).min(5))
    }

    pub fn limit(&self) -> Result<usize, AppError> {
        parse_limit(self.limit)
    }
}

#[derive(Debug, Deserialize)]
pub struct PathQuery {
    pub from: i32,
    pub to: i32,
}

fn parse_limit(limit: Option<i64>) -> Result<usize, AppError> {
    let value = limit.unwrap_or(DEFAULT_LIMIT as i64);
    if value < 1 {
        return Err(AppError::invalid("limit must be at least 1"));
    }
    Ok((value as usize).min(MAX_LIMIT))
}

#[derive(Debug, Serialize)]
pub struct BookListResponse {
    pub items: Vec<BookDto>,
    pub total: usize,
    pub offset: u32,
    pub limit: usize,
}

#[derive(Debug, Serialize)]
pub struct NeighborDto {
    pub book: BookDto,
    pub weight: u32,
}

#[derive(Debug, Serialize)]
pub struct RecommendationDto {
    pub book: BookDto,
    pub distance: f64,
}

#[derive(Debug, Serialize)]
pub struct EdgeDto {
    pub a: i32,
    pub b: i32,
    pub weight: u32,
}

#[derive(Debug, Serialize)]
pub struct PathResponse {
    pub path: Vec<BookDto>,
}

#[derive(Debug, Serialize)]
pub struct CatalogStatsDto {
    pub books: usize,
    pub isbns: usize,
    pub titles: usize,
    pub avl_len: usize,
    pub avl_height: i32,
    pub graph_nodes: usize,
    pub graph_edges: usize,
    pub hash_load_factor: f64,
}

impl From<CatalogStats> for CatalogStatsDto {
    fn from(stats: CatalogStats) -> Self {
        Self {
            books: stats.books,
            isbns: stats.isbns,
            titles: stats.titles,
            avl_len: stats.avl_len,
            avl_height: stats.avl_height,
            graph_nodes: stats.graph_nodes,
            graph_edges: stats.graph_edges,
            hash_load_factor: stats.hash_load_factor,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct StatsResponse {
    pub db_books: i64,
    pub db_edges: i64,
    pub catalog: CatalogStatsDto,
}
