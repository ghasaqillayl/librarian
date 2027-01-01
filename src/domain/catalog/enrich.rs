//! Backfills enriched Open Library metadata into existing books by ISBN.

use sqlx::SqlitePool;

use crate::errors::{LibrarianError, Result};
use crate::metadata;
use crate::normalise_isbn;

#[derive(Debug, Clone)]
pub struct EnrichedRow {
    pub isbn: String,
    pub title: String,
    pub author: String,
    pub publish_year: Option<i32>,
    pub language: Option<String>,
    pub publisher: Option<String>,
    pub cover_id: Option<i64>,
    pub subjects: Vec<String>,
    pub genres: Vec<String>,
}

pub struct EnrichReport {
    pub matched: usize,
    pub unmatched: usize,
    pub subjects_written: usize,
}

fn db_err(e: sqlx::Error) -> LibrarianError {
    LibrarianError::Database(e.to_string())
}

/// Update `books` metadata in place (preserving ids, titles, authors and edges)
/// and replace `book_subjects` / `book_genres` in a single transaction.
pub async fn apply_enrichment(pool: &SqlitePool, rows: &[EnrichedRow]) -> Result<EnrichReport> {
    let mut tx = pool.begin().await.map_err(db_err)?;
    sqlx::query("DELETE FROM book_subjects")
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    sqlx::query("DELETE FROM book_genres")
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;

    let mut matched = 0;
    let mut unmatched = 0;
    let mut subjects_written = 0;

    for row in rows {
        let isbn = normalise_isbn(&row.isbn);
        let result = sqlx::query(
            "UPDATE books SET publish_year = ?, language = ?, publisher = ?, cover_id = ? WHERE isbn = ?",
        )
        .bind(row.publish_year)
        .bind(row.language.as_deref())
        .bind(row.publisher.as_deref())
        .bind(row.cover_id)
        .bind(&isbn)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
        if result.rows_affected() == 0 {
            unmatched += 1;
            continue;
        }
        matched += 1;
        let id: i32 = sqlx::query_scalar("SELECT id FROM books WHERE isbn = ?")
            .bind(&isbn)
            .fetch_one(&mut *tx)
            .await
            .map_err(db_err)?;
        for subject in &row.subjects {
            sqlx::query("INSERT OR IGNORE INTO book_subjects (book_id, subject) VALUES (?, ?)")
                .bind(id)
                .bind(subject)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
            subjects_written += 1;
        }
        for genre in &row.genres {
            sqlx::query("INSERT OR IGNORE INTO book_genres (book_id, genre) VALUES (?, ?)")
                .bind(id)
                .bind(genre)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
        }
    }
    tx.commit().await.map_err(db_err)?;
    Ok(EnrichReport {
        matched,
        unmatched,
        subjects_written,
    })
}

/// Load enriched rows from the CSV emitted by `scripts/extract_openlibrary.py`.
pub fn read_enriched_csv(path: &str) -> Result<Vec<EnrichedRow>> {
    let mut reader = csv::Reader::from_path(path).map_err(|e| LibrarianError::Csv(e.to_string()))?;
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|e| LibrarianError::Csv(e.to_string()))?;
        let get = |idx: usize| record.get(idx).unwrap_or("").trim();
        let isbn = normalise_isbn(get(0));
        if isbn.is_empty() {
            continue;
        }
        let publish_year = get(3).parse::<i32>().ok().filter(|y| (1000..=2100).contains(y));
        let language = non_empty(get(4));
        let publisher = non_empty(get(5));
        let cover_id = get(6).parse::<i64>().ok();
        let subjects = metadata::parse_subjects(get(7));
        let genres = metadata::derive_genres(&subjects);
        rows.push(EnrichedRow {
            isbn,
            title: get(1).to_string(),
            author: get(2).to_string(),
            publish_year,
            language,
            publisher,
            cover_id,
            subjects,
            genres,
        });
    }
    Ok(rows)
}

fn non_empty(s: &str) -> Option<String> {
    if s.is_empty() || s.eq_ignore_ascii_case("null") {
        None
    } else {
        Some(s.to_string())
    }
}
