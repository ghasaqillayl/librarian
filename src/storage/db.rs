//! SQLite persistence layer backed by a sqlx connection pool.
//!
//! SQLite is the durable source of truth; the hand-written in-memory structures
//! are rebuilt from it on startup and on explicit cache refresh. SQL here does
//! storage, retrieval and aggregates — searching and ranking live in memory.

use std::collections::HashMap;
use std::str::FromStr;
use std::time::Duration;

use chrono::{DateTime, Duration as ChronoDuration, Utc};
use sqlx::Row;
use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteSynchronous,
};

use crate::auth;
use crate::catalog::{BookMeta, Catalog};
use crate::errors::{LibrarianError, Result as LibrarianResult};
use crate::structs::graph::DEFAULT_HALF_LIFE_DAYS;
use crate::structs::trie::Trie;

pub const DB_FILE: &str = "librarian.sqlite3";

fn db_err(e: sqlx::Error) -> LibrarianError {
    LibrarianError::Database(e.to_string())
}

pub async fn connect() -> LibrarianResult<SqlitePool> {
    connect_url(&format!("sqlite://{DB_FILE}")).await
}

pub async fn connect_url(url: &str) -> LibrarianResult<SqlitePool> {
    let options = SqliteConnectOptions::from_str(url)
        .map_err(db_err)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .busy_timeout(Duration::from_secs(5))
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await
        .map_err(db_err)?;

    run_migrations(&pool).await?;
    Ok(pool)
}

pub async fn run_migrations(pool: &SqlitePool) -> LibrarianResult<()> {
    sqlx::migrate!("./migrations")
        .run(pool)
        .await
        .map_err(|e| LibrarianError::Database(e.to_string()))?;
    Ok(())
}

/// Rebuild the catalogue and all its in-memory indexes from SQLite.
pub async fn load(pool: &SqlitePool, capacity: usize) -> LibrarianResult<Catalog> {
    let mut catalog = Catalog::new(capacity);

    let book_rows = sqlx::query(
        "SELECT id, isbn, title, author, publish_year, language, publisher, cover_id \
         FROM books ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)?;

    let mut metas: HashMap<i32, BookMeta> = HashMap::with_capacity(book_rows.len());
    for row in &book_rows {
        let id: i32 = row.try_get(0).map_err(db_err)?;
        metas.insert(
            id,
            BookMeta {
                publish_year: row.try_get(4).map_err(db_err)?,
                language: row.try_get(5).map_err(db_err)?,
                publisher: row.try_get(6).map_err(db_err)?,
                cover_id: row.try_get(7).map_err(db_err)?,
                ..BookMeta::default()
            },
        );
    }

    let subject_rows = sqlx::query("SELECT book_id, subject FROM book_subjects ORDER BY book_id, subject")
        .fetch_all(pool)
        .await
        .map_err(db_err)?;
    for row in subject_rows {
        let id: i32 = row.try_get(0).map_err(db_err)?;
        let subject: String = row.try_get(1).map_err(db_err)?;
        if let Some(meta) = metas.get_mut(&id) {
            meta.subjects.push(subject);
        }
    }

    let genre_rows = sqlx::query("SELECT book_id, genre FROM book_genres ORDER BY book_id, genre")
        .fetch_all(pool)
        .await
        .map_err(db_err)?;
    for row in genre_rows {
        let id: i32 = row.try_get(0).map_err(db_err)?;
        let genre: String = row.try_get(1).map_err(db_err)?;
        if let Some(meta) = metas.get_mut(&id) {
            meta.genres.push(genre);
        }
    }

    let pop_rows = sqlx::query("SELECT book_id, count(*) AS n FROM loans GROUP BY book_id")
        .fetch_all(pool)
        .await
        .map_err(db_err)?;
    for row in pop_rows {
        let id: i32 = row.try_get(0).map_err(db_err)?;
        let count: i64 = row.try_get(1).map_err(db_err)?;
        if let Some(meta) = metas.get_mut(&id) {
            meta.popularity = count.clamp(0, u32::MAX as i64) as u32;
        }
    }

    for row in book_rows {
        let id: i32 = row.try_get(0).map_err(db_err)?;
        let isbn: String = row.try_get(1).map_err(db_err)?;
        let title: String = row.try_get(2).map_err(db_err)?;
        let author: String = row.try_get(3).map_err(db_err)?;
        let meta = metas.remove(&id).unwrap_or_default();
        catalog.add_book_enriched(id, &isbn, &title, &author, meta)?;
    }

    let edge_rows = sqlx::query(
        "SELECT a, b, weight, decayed_weight, last_coborrow_at FROM checkouts ORDER BY a, b",
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    for row in edge_rows {
        let a: i32 = row.try_get(0).map_err(db_err)?;
        let b: i32 = row.try_get(1).map_err(db_err)?;
        let weight: u32 = row.try_get(2).map_err(db_err)?;
        let score: f64 = row.try_get(3).map_err(db_err)?;
        let last: String = row.try_get(4).map_err(db_err)?;
        catalog.record_checkout_timed(a, b, weight, score, auth::parse_rfc3339(&last))?;
    }

    catalog.set_snapshot_at(Utc::now());
    Ok(catalog)
}

/// Prefix trie over approved patrons for autocomplete in the circulation desk.
pub async fn load_patron_trie(pool: &SqlitePool) -> LibrarianResult<Trie> {
    let mut trie = Trie::new();
    let rows = sqlx::query(
        "SELECT u.id, u.display_name, u.email, count(l.id) AS loans \
         FROM users u LEFT JOIN loans l ON l.patron_id = u.id \
         WHERE u.role = 'patron' AND u.status = 'approved' \
         GROUP BY u.id ORDER BY u.id",
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    for row in rows {
        let id: i32 = row.try_get(0).map_err(db_err)?;
        let name: String = row.try_get(1).map_err(db_err)?;
        let email: String = row.try_get(2).map_err(db_err)?;
        let loans: i64 = row.try_get(3).map_err(db_err)?;
        trie.insert_with_popularity(
            id,
            &format!("{name} <{email}>"),
            loans.clamp(0, u32::MAX as i64) as u32,
        );
    }
    Ok(trie)
}

pub async fn save_book(pool: &SqlitePool, id: i32, isbn: &str, title: &str, author: &str) -> LibrarianResult<()> {
    sqlx::query("INSERT INTO books (id, isbn, title, author) VALUES (?, ?, ?, ?)")
        .bind(id)
        .bind(isbn)
        .bind(title)
        .bind(author)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub async fn insert_book(pool: &SqlitePool, isbn: &str, title: &str, author: &str) -> LibrarianResult<i32> {
    let result = sqlx::query("INSERT INTO books (isbn, title, author) VALUES (?, ?, ?)")
        .bind(isbn)
        .bind(title)
        .bind(author)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(result.last_insert_rowid() as i32)
}

/// Record a co-borrow event with exponential time decay (memoryless update):
/// `new_score = old_score * 0.5^((now - last_coborrow_at) / half_life) + 1`.
pub async fn record_coborrow(
    pool: &SqlitePool,
    a: i32,
    b: i32,
    now: DateTime<Utc>,
    half_life_days: f64,
) -> LibrarianResult<(u32, f64)> {
    let (lo, hi) = (a.min(b), a.max(b));
    let now_str = now.to_rfc3339();
    let existing = sqlx::query(
        "SELECT weight, decayed_weight, last_coborrow_at FROM checkouts WHERE a = ? AND b = ?",
    )
    .bind(lo)
    .bind(hi)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;

    if let Some(row) = existing {
        let weight: u32 = row.try_get(0).map_err(db_err)?;
        let old_score: f64 = row.try_get(1).map_err(db_err)?;
        let last: String = row.try_get(2).map_err(db_err)?;
        let elapsed_days = auth::parse_rfc3339(&last)
            .map(|dt| (now - dt).num_seconds().max(0) as f64 / 86_400.0)
            .unwrap_or(0.0);
        let score = old_score * 0.5_f64.powf(elapsed_days / half_life_days.max(1.0)) + 1.0;
        let new_weight = weight.saturating_add(1);
        sqlx::query(
            "UPDATE checkouts SET weight = ?, decayed_weight = ?, last_coborrow_at = ? WHERE a = ? AND b = ?",
        )
        .bind(new_weight)
        .bind(score)
        .bind(&now_str)
        .bind(lo)
        .bind(hi)
        .execute(pool)
        .await
        .map_err(db_err)?;
        Ok((new_weight, score))
    } else {
        sqlx::query(
            "INSERT INTO checkouts (a, b, weight, decayed_weight, last_coborrow_at) VALUES (?, ?, 1, 1.0, ?)",
        )
        .bind(lo)
        .bind(hi)
        .bind(&now_str)
        .execute(pool)
        .await
        .map_err(db_err)?;
        Ok((1, 1.0))
    }
}

/// Backwards-compatible helper used by CLI and legacy callers.
pub async fn save_checkout(pool: &SqlitePool, a: i32, b: i32) -> LibrarianResult<()> {
    record_coborrow(pool, a, b, Utc::now(), DEFAULT_HALF_LIFE_DAYS).await?;
    Ok(())
}

/// Recompute `checkouts` exactly from real `loans` using a two-pointer sliding
/// window over each patron's sorted checkout timestamps (±30-day window).
pub async fn rebuild_checkouts_from_loans(
    pool: &SqlitePool,
    half_life_days: f64,
    now: DateTime<Utc>,
) -> LibrarianResult<usize> {
    let rows = sqlx::query("SELECT patron_id, book_id, checked_out_at FROM loans ORDER BY patron_id, checked_out_at")
        .fetch_all(pool)
        .await
        .map_err(db_err)?;

    let mut by_patron: HashMap<i32, Vec<(i32, DateTime<Utc>)>> = HashMap::new();
    for row in rows {
        let patron: i32 = row.try_get(0).map_err(db_err)?;
        let book: i32 = row.try_get(1).map_err(db_err)?;
        let at: String = row.try_get(2).map_err(db_err)?;
        if let Some(dt) = auth::parse_rfc3339(&at) {
            by_patron.entry(patron).or_default().push((book, dt));
        }
    }

    // Aggregate decayed score by pair before writing to SQLite.
    let mut pairs: HashMap<(i32, i32), (u32, f64, DateTime<Utc>)> = HashMap::new();
    const WINDOW: ChronoDuration = ChronoDuration::days(30);
    for loans in by_patron.values() {
        let n = loans.len();
        let mut left = 0usize;
        let mut right = 0usize;
        while left < n {
            if right < left + 1 {
                right = left + 1;
            }
            while right < n && loans[right].1 - loans[left].1 <= WINDOW {
                right += 1;
            }
            for j in (left + 1)..right {
                let (book_a, t_a) = loans[left];
                let (book_b, t_b) = loans[j];
                if book_a == book_b {
                    continue;
                }
                let (lo, hi) = (book_a.min(book_b), book_a.max(book_b));
                let event_time = t_a.max(t_b);
                let age_days = (now - event_time).num_seconds().max(0) as f64 / 86_400.0;
                let decay = 0.5_f64.powf(age_days / half_life_days.max(1.0));
                let entry = pairs.entry((lo, hi)).or_insert((0, 0.0, event_time));
                entry.0 += 1;
                entry.1 += decay;
                entry.2 = entry.2.max(event_time);
            }
            left += 1;
        }
    }

    let mut tx = pool.begin().await.map_err(db_err)?;
    sqlx::query("DELETE FROM checkouts")
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    let count = pairs.len();
    for ((a, b), (weight, score, last)) in pairs {
        sqlx::query(
            "INSERT INTO checkouts (a, b, weight, decayed_weight, last_coborrow_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(a)
        .bind(b)
        .bind(weight as i64)
        .bind(score)
        .bind(last.to_rfc3339())
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    }
    tx.commit().await.map_err(db_err)?;
    Ok(count)
}

pub async fn get_book(pool: &SqlitePool, id: i32) -> LibrarianResult<Option<(i32, String, String, String)>> {
    let row = sqlx::query("SELECT id, isbn, title, author FROM books WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?;
    row.map(|row| {
        Ok((
            row.try_get(0).map_err(db_err)?,
            row.try_get(1).map_err(db_err)?,
            row.try_get(2).map_err(db_err)?,
            row.try_get(3).map_err(db_err)?,
        ))
    })
    .transpose()
}

/// Paginated list ordered by id, for SQL-backed browsing.
pub async fn list_books_page(pool: &SqlitePool, offset: u32, limit: u32) -> LibrarianResult<Vec<(i32, String, String, String)>> {
    let rows = sqlx::query("SELECT id, isbn, title, author FROM books ORDER BY id LIMIT ? OFFSET ?")
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await
        .map_err(db_err)?;
    rows.into_iter()
        .map(|row| {
            Ok((
                row.try_get(0).map_err(db_err)?,
                row.try_get(1).map_err(db_err)?,
                row.try_get(2).map_err(db_err)?,
                row.try_get(3).map_err(db_err)?,
            ))
        })
        .collect()
}

/// Batch availability counts for a page of books (one query instead of N+1).
/// Returns `book_id -> (available_copies, total_copies)`.
pub async fn copy_counts_for_books(
    pool: &SqlitePool,
    ids: &[i32],
) -> LibrarianResult<HashMap<i32, (i32, i32)>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let ids_json = serde_json::to_string(ids)
        .map_err(|e| LibrarianError::Database(e.to_string()))?;
    let rows = sqlx::query(
        "SELECT b.id, \
                (SELECT count(*) FROM copies c WHERE c.book_id = b.id AND c.status = 'available' \
                 AND NOT EXISTS (SELECT 1 FROM loans l WHERE l.copy_id = c.id AND l.returned_at IS NULL)) AS avail, \
                (SELECT count(*) FROM copies c WHERE c.book_id = b.id) AS total \
         FROM books b WHERE b.id IN (SELECT value FROM json_each(?))",
    )
    .bind(ids_json)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let mut counts = HashMap::with_capacity(rows.len());
    for row in rows {
        let id: i32 = row.try_get(0).map_err(db_err)?;
        let available: i64 = row.try_get(1).map_err(db_err)?;
        let total: i64 = row.try_get(2).map_err(db_err)?;
        counts.insert(id, (available as i32, total as i32));
    }
    Ok(counts)
}

pub async fn total_books(pool: &SqlitePool) -> LibrarianResult<i64> {
    sqlx::query_scalar("SELECT count(*) FROM books")
        .fetch_one(pool)
        .await
        .map_err(db_err)
}

pub async fn update_book(pool: &SqlitePool, id: i32, isbn: &str, title: &str, author: &str) -> LibrarianResult<bool> {
    let result = sqlx::query("UPDATE books SET isbn = ?, title = ?, author = ? WHERE id = ?")
        .bind(isbn)
        .bind(title)
        .bind(author)
        .bind(id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(result.rows_affected() > 0)
}

/// Delete a book and all dependent copies, loans, holds, fines and edges.
pub async fn delete_book(pool: &SqlitePool, id: i32) -> LibrarianResult<bool> {
    let mut tx = pool.begin().await.map_err(db_err)?;
    sqlx::query("DELETE FROM fines WHERE loan_id IN (SELECT id FROM loans WHERE book_id = ?)")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    sqlx::query("DELETE FROM loans WHERE book_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    sqlx::query("DELETE FROM holds WHERE book_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    sqlx::query("DELETE FROM checkouts WHERE a = ? OR b = ?")
        .bind(id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    let result = sqlx::query("DELETE FROM books WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(result.rows_affected() > 0)
}

pub struct SeedReport {
    pub inserted_books: usize,
    pub lent_books: usize,
    pub edge_events: usize,
    pub total_books: i64,
    pub total_edges: i64,
}

/// Bulk-insert generated or imported books and co-borrow events in one transaction.
pub async fn seed(
    pool: &SqlitePool,
    books: &[(String, String, String)],
    edge_events: usize,
    rng_seed: u64,
    lent_books: Option<usize>,
) -> LibrarianResult<SeedReport> {
    let mut tx = pool.begin().await.map_err(db_err)?;
    let mut inserted_ids = Vec::new();

    for (isbn, title, author) in books {
        let result =
            sqlx::query("INSERT OR IGNORE INTO books (isbn, title, author) VALUES (?, ?, ?)")
                .bind(isbn)
                .bind(title)
                .bind(author)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
        if result.rows_affected() == 1 {
            inserted_ids.push(result.last_insert_rowid() as i32);
        }
    }

    let sampled;
    let candidates: &[i32] = match lent_books {
        Some(0) => &inserted_ids[..0],
        Some(limit) if limit < inserted_ids.len() => {
            sampled = (0..limit)
                .map(|i| inserted_ids[i * inserted_ids.len() / limit])
                .collect::<Vec<_>>();
            &sampled
        }
        _ => &inserted_ids,
    };

    let now = Utc::now();
    let mut edge_events_done = 0;
    if candidates.len() >= 2 {
        let mut state = rng_seed ^ (candidates.len() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        for _ in 0..edge_events {
            let a_idx = (next_u64(&mut state) % candidates.len() as u64) as usize;
            let mut b_idx = (next_u64(&mut state) % candidates.len() as u64) as usize;
            if a_idx == b_idx {
                b_idx = (b_idx + 1) % candidates.len();
            }
            let (a, b) = if candidates[a_idx] < candidates[b_idx] {
                (candidates[a_idx], candidates[b_idx])
            } else {
                (candidates[b_idx], candidates[a_idx])
            };
            // Legacy synthetic seeding: stamp a decaying age so recency logic works.
            let age_days = (next_u64(&mut state) % 365) as f64;
            let event_time = (now - ChronoDuration::seconds((age_days * 86_400.0) as i64)).to_rfc3339();
            let score = 0.5_f64.powf(age_days / DEFAULT_HALF_LIFE_DAYS);
            sqlx::query(
                "INSERT INTO checkouts (a, b, weight, decayed_weight, last_coborrow_at) VALUES (?, ?, 1, ?, ?) \
                 ON CONFLICT(a, b) DO UPDATE SET weight = weight + 1, \
                 decayed_weight = decayed_weight + excluded.decayed_weight, \
                 last_coborrow_at = max(last_coborrow_at, excluded.last_coborrow_at)",
            )
            .bind(a)
            .bind(b)
            .bind(score)
            .bind(event_time)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
            edge_events_done += 1;
        }
    }

    tx.commit().await.map_err(db_err)?;
    let (total_books, total_edges) = counts(pool).await?;
    Ok(SeedReport {
        inserted_books: inserted_ids.len(),
        lent_books: candidates.len(),
        edge_events: edge_events_done,
        total_books,
        total_edges,
    })
}

fn next_u64(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

pub async fn counts(pool: &SqlitePool) -> LibrarianResult<(i64, i64)> {
    let books: i64 = sqlx::query_scalar("SELECT count(*) FROM books")
        .fetch_one(pool)
        .await
        .map_err(db_err)?;
    let edges: i64 = sqlx::query_scalar("SELECT count(*) FROM checkouts")
        .fetch_one(pool)
        .await
        .map_err(db_err)?;
    Ok((books, edges))
}

pub async fn list_books(pool: &SqlitePool) -> LibrarianResult<Vec<(i32, String, String, String)>> {
    let rows = sqlx::query("SELECT id, isbn, title, author FROM books ORDER BY id")
        .fetch_all(pool)
        .await
        .map_err(db_err)?;
    rows.into_iter()
        .map(|row| {
            Ok((
                row.try_get(0).map_err(db_err)?,
                row.try_get(1).map_err(db_err)?,
                row.try_get(2).map_err(db_err)?,
                row.try_get(3).map_err(db_err)?,
            ))
        })
        .collect()
}

pub async fn list_checkouts(pool: &SqlitePool) -> LibrarianResult<Vec<(i32, i32)>> {
    let rows = sqlx::query("SELECT a, b FROM checkouts ORDER BY a, b")
        .fetch_all(pool)
        .await
        .map_err(db_err)?;
    rows.into_iter()
        .map(|row| Ok((row.try_get(0).map_err(db_err)?, row.try_get(1).map_err(db_err)?)))
        .collect()
}

/// One row of enriched catalogue data, including live copy counts.
#[derive(Debug, Clone)]
pub struct BookRow {
    pub id: i32,
    pub isbn: String,
    pub title: String,
    pub author: String,
    pub publish_year: Option<i32>,
    pub language: Option<String>,
    pub publisher: Option<String>,
    pub cover_id: Option<i64>,
    pub genres: Vec<String>,
    pub subjects: Vec<String>,
    pub available_copies: i32,
    pub total_copies: i32,
}

/// Fetch a single enriched book with its genres, subjects and live copy counts.
pub async fn load_book_details(pool: &SqlitePool, id: i32) -> LibrarianResult<Option<BookRow>> {
    let row = sqlx::query(
        "SELECT b.id, b.isbn, b.title, b.author, b.publish_year, b.language, b.publisher, b.cover_id, \
                (SELECT count(*) FROM copies c WHERE c.book_id = b.id AND c.status = 'available' \
                 AND NOT EXISTS (SELECT 1 FROM loans l WHERE l.copy_id = c.id AND l.returned_at IS NULL)) AS avail, \
                (SELECT count(*) FROM copies c WHERE c.book_id = b.id) AS total \
         FROM books b WHERE b.id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    let Some(row) = row else { return Ok(None) };
    let id: i32 = row.try_get(0).map_err(db_err)?;
    let genres: Vec<String> = sqlx::query_scalar("SELECT genre FROM book_genres WHERE book_id = ? ORDER BY genre")
        .bind(id)
        .fetch_all(pool)
        .await
        .map_err(db_err)?;
    let subjects: Vec<String> = sqlx::query_scalar("SELECT subject FROM book_subjects WHERE book_id = ? ORDER BY subject")
        .bind(id)
        .fetch_all(pool)
        .await
        .map_err(db_err)?;
    Ok(Some(BookRow {
        id,
        isbn: row.try_get(1).map_err(db_err)?,
        title: row.try_get(2).map_err(db_err)?,
        author: row.try_get(3).map_err(db_err)?,
        publish_year: row.try_get(4).map_err(db_err)?,
        language: row.try_get(5).map_err(db_err)?,
        publisher: row.try_get(6).map_err(db_err)?,
        cover_id: row.try_get(7).map_err(db_err)?,
        genres,
        subjects,
        available_copies: row.try_get(8).map_err(db_err)?,
        total_copies: row.try_get(9).map_err(db_err)?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn memory_db() -> SqlitePool {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        run_migrations(&pool).await.unwrap();
        pool
    }

    #[tokio::test]
    async fn schema_and_writes_round_trip() {
        let pool = memory_db().await;
        save_book(&pool, 0, "9780000000001", "Dune", "Frank Herbert")
            .await
            .unwrap();
        save_book(&pool, 1, "9780000000002", "Dune Messiah", "Frank Herbert")
            .await
            .unwrap();
        assert_eq!(counts(&pool).await.unwrap(), (2, 0));

        save_checkout(&pool, 1, 0).await.unwrap();
        save_checkout(&pool, 0, 1).await.unwrap();
        assert_eq!(counts(&pool).await.unwrap(), (2, 1));
        assert_eq!(list_checkouts(&pool).await.unwrap(), vec![(0, 1)]);
        assert_eq!(list_books(&pool).await.unwrap()[0].2, "Dune");
    }

    #[tokio::test]
    async fn duplicate_isbn_is_rejected() {
        let pool = memory_db().await;
        save_book(&pool, 0, "same", "A", "Author A").await.unwrap();
        assert!(save_book(&pool, 1, "same", "B", "Author B").await.is_err());
    }

    #[tokio::test]
    async fn insert_book_generates_ids_and_checkout_weight_persists() {
        let pool = memory_db().await;
        let a = insert_book(&pool, "9780000000001", "Dune", "Frank Herbert")
            .await
            .unwrap();
        let b = insert_book(&pool, "9780000000002", "Dune Messiah", "Frank Herbert")
            .await
            .unwrap();
        save_checkout(&pool, a, b).await.unwrap();
        save_checkout(&pool, a, b).await.unwrap();

        let weight: u32 = sqlx::query_scalar("SELECT weight FROM checkouts WHERE a = ? AND b = ?")
            .bind(a)
            .bind(b)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(weight, 2);
    }

    #[tokio::test]
    async fn seed_inserts_books_and_edges_in_a_transaction() {
        let pool = memory_db().await;
        let books = vec![
            ("9780000000001".to_string(), "Dune".to_string(), "Frank Herbert".to_string()),
            ("9780000000002".to_string(), "1984".to_string(), "George Orwell".to_string()),
            ("9780000000003".to_string(), "The Hobbit".to_string(), "J. R. R. Tolkien".to_string()),
        ];

        let report = seed(&pool, &books, 5, 7, None).await.unwrap();
        assert_eq!(report.inserted_books, 3);
        assert_eq!(report.lent_books, 3);
        assert_eq!(report.edge_events, 5);
        assert_eq!(report.total_books, 3);
        assert!((1..=3).contains(&report.total_edges));
        let total_weight: i64 = sqlx::query_scalar("SELECT sum(weight) FROM checkouts")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(total_weight, 5);

        let rerun = seed(&pool, &books, 5, 7, None).await.unwrap();
        assert_eq!(rerun.inserted_books, 0);
        assert_eq!(rerun.edge_events, 0);
        assert_eq!(counts(&pool).await.unwrap(), (3, report.total_edges));
    }

    #[tokio::test]
    async fn seed_restricts_edges_to_lent_subset() {
        let pool = memory_db().await;
        let books: Vec<(String, String, String)> = (0..10)
            .map(|i| (format!("9780000000{i:03}"), format!("Book {i}"), "Author".into()))
            .collect();

        let report = seed(&pool, &books, 50, 7, Some(2)).await.unwrap();
        assert_eq!(report.inserted_books, 10);
        assert_eq!(report.lent_books, 2);
        let pairs: Vec<(i32, i32)> = sqlx::query_as("SELECT a, b FROM checkouts")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(pairs.len(), 1);
        let (a, b) = pairs[0];
        assert!((1..=10).contains(&a) && (1..=10).contains(&b));
        assert_eq!((a, b), (1, 6));
    }

    #[tokio::test]
    async fn load_preserves_sparse_ids_and_weights() {
        let pool = memory_db().await;
        save_book(&pool, 5, "9780000000005", "1984", "George Orwell")
            .await
            .unwrap();
        save_book(&pool, 9, "9780000000009", "Dune", "Frank Herbert")
            .await
            .unwrap();
        save_checkout(&pool, 5, 9).await.unwrap();
        save_checkout(&pool, 5, 9).await.unwrap();

        let catalog = load(&pool, 16).await.unwrap();
        assert_eq!(catalog.book_count(), 2);
        assert!(catalog.book(5).is_some());
        assert!(catalog.book(0).is_none());
        assert_eq!(catalog.neighbors(5)[0].1, 2);
        assert_eq!(catalog.neighbors(9)[0].0.id, 5);
    }
}
