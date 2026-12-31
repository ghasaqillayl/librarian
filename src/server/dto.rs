//! Request/response shapes and boundary validation for the HTTP API.

use serde::{Deserialize, Serialize};

use super::error::AppError;
use crate::auth::PasswordStrength;
use crate::catalog::{Book, CatalogStats};
use crate::db::BookRow;
use crate::normalise_isbn;
use crate::structs::graph::DEFAULT_HALF_LIFE_DAYS;

pub const DEFAULT_LIMIT: usize = 20;
pub const MAX_LIMIT: usize = 100;

#[derive(Debug, Clone, Serialize)]
pub struct BookDto {
    pub id: i32,
    pub isbn: String,
    pub title: String,
    pub author: String,
    #[serde(default)]
    pub publish_year: Option<i32>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub cover_id: Option<i64>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub subjects: Vec<String>,
    #[serde(default)]
    pub available_copies: i32,
    #[serde(default)]
    pub total_copies: i32,
    #[serde(default)]
    pub popularity: u32,
}

impl From<&Book> for BookDto {
    fn from(book: &Book) -> Self {
        Self {
            id: book.id,
            isbn: book.isbn.clone(),
            title: book.title.clone(),
            author: book.author.clone(),
            publish_year: book.publish_year,
            language: book.language.clone(),
            publisher: book.publisher.clone(),
            cover_id: book.cover_id,
            genres: book.genres.clone(),
            subjects: book.subjects.clone(),
            available_copies: 0,
            total_copies: 0,
            popularity: book.popularity,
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
            publish_year: None,
            language: None,
            publisher: None,
            cover_id: None,
            genres: Vec::new(),
            subjects: Vec::new(),
            available_copies: 0,
            total_copies: 0,
            popularity: 0,
        }
    }
}

impl From<BookRow> for BookDto {
    fn from(row: BookRow) -> Self {
        Self {
            id: row.id,
            isbn: row.isbn,
            title: row.title,
            author: row.author,
            publish_year: row.publish_year,
            language: row.language,
            publisher: row.publisher,
            cover_id: row.cover_id,
            genres: row.genres,
            subjects: row.subjects,
            available_copies: row.available_copies,
            total_copies: row.total_copies,
            popularity: 0,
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
    pub dir: Option<String>,
    pub q: Option<String>,
    pub author: Option<String>,
    pub genre: Option<String>,
    pub subject: Option<String>,
    pub language: Option<String>,
    pub year_from: Option<i32>,
    pub year_to: Option<i32>,
    pub available: Option<bool>,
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

    pub fn has_filters(&self) -> bool {
        self.q.is_some()
            || self.author.is_some()
            || self.genre.is_some()
            || self.subject.is_some()
            || self.language.is_some()
            || self.year_from.is_some()
            || self.year_to.is_some()
            || self.available.is_some()
    }
}

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: String,
    pub limit: Option<i64>,
    pub field: Option<String>,
    pub mode: Option<String>,
    pub genre: Option<String>,
    pub language: Option<String>,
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

pub fn parse_half_life(value: Option<f64>) -> Result<f64, AppError> {
    match value {
        None => Ok(DEFAULT_HALF_LIFE_DAYS),
        Some(v) if v.is_finite() && (1.0..=3650.0).contains(&v) => Ok(v),
        Some(_) => Err(AppError::invalid("half_life_days must be between 1 and 3650")),
    }
}

#[derive(Debug, Deserialize)]
pub struct RecommendationQuery {
    pub depth: Option<i64>,
    pub limit: Option<i64>,
    pub half_life_days: Option<f64>,
}

impl RecommendationQuery {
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

    pub fn half_life_days(&self) -> Result<f64, AppError> {
        parse_half_life(self.half_life_days)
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
    pub score: f64,
    pub last_coborrow_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecommendationDto {
    pub book: BookDto,
    pub distance: f64,
    pub score: f64,
    pub last_coborrow_at: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct EdgeDto {
    pub a: i32,
    pub b: i32,
    pub weight: u32,
    pub score: f64,
    pub last_coborrow_at: Option<String>,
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
    pub inverted_terms: usize,
    pub recommendation_cache_len: usize,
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
            inverted_terms: stats.inverted_terms,
            recommendation_cache_len: 0,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct StatsResponse {
    pub db_books: i64,
    pub db_edges: i64,
    pub catalog: CatalogStatsDto,
}

// ---- Auth & admin DTOs -----------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct UserDto {
    pub id: i32,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub status: String,
    pub card_number: Option<String>,
    pub created_at: String,
}

impl From<crate::auth_db::UserRecord> for UserDto {
    fn from(u: crate::auth_db::UserRecord) -> Self {
        Self {
            id: u.id,
            email: u.email,
            display_name: u.display_name,
            role: u.role,
            status: u.status,
            card_number: u.card_number,
            created_at: u.created_at,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct SignupRequest {
    pub email: String,
    pub display_name: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct Verify2faRequest {
    pub email: String,
    pub code: String,
}

#[derive(Debug, Deserialize)]
pub struct PasswordStrengthRequest {
    pub password: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub display_name: String,
}

#[derive(Debug, Serialize)]
pub struct PasswordStrengthResponse {
    pub strength: PasswordStrength,
    pub acceptable_patron: bool,
    pub acceptable_staff: bool,
}

#[derive(Debug, Deserialize)]
pub struct CreateStaffRequest {
    pub email: String,
    pub display_name: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct UserListQuery {
    pub status: Option<String>,
    pub role: Option<String>,
    pub q: Option<String>,
    pub offset: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct CacheStatusDto {
    pub last_refresh: Option<String>,
    pub version: u64,
    pub db_books: i64,
    pub catalog_books: usize,
    pub db_edges: i64,
    pub catalog_edges: usize,
    pub stale: bool,
}

// ---- Circulation DTOs -----------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct CheckoutRequest {
    pub patron_id: i32,
    pub copy_id: Option<i32>,
    pub book_id: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct PlaceHoldRequest {
    pub book_id: i32,
}

#[derive(Debug, Deserialize)]
pub struct CreateCopyRequest {
    pub book_id: i32,
    pub barcode: String,
    pub shelf: String,
    #[serde(default = "default_condition")]
    pub condition: String,
    #[serde(default = "default_copy_status")]
    pub status: String,
}

fn default_condition() -> String {
    "good".into()
}
fn default_copy_status() -> String {
    "available".into()
}

#[derive(Debug, Deserialize)]
pub struct UpdateCopyRequest {
    pub shelf: Option<String>,
    pub condition: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CopyListQuery {
    pub book_id: Option<i32>,
    pub status: Option<String>,
    pub condition: Option<String>,
    pub shelf: Option<String>,
    pub available: Option<bool>,
    pub q: Option<String>,
    pub offset: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct LoanListQuery {
    pub status: Option<String>,
    pub patron_id: Option<i32>,
    pub book_id: Option<i32>,
    pub q: Option<String>,
    pub offset: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct HoldListQuery {
    pub book_id: Option<i32>,
    pub status: Option<String>,
    pub patron_id: Option<i32>,
    pub offset: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct FineListQuery {
    pub patron_id: Option<i32>,
    pub status: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct AnalyticsQuery {
    pub days: Option<i64>,
}
