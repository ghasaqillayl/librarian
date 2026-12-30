//! SQLite persistence layer backed by a sqlx connection pool.
//!
//! SQLite is the durable source of truth; the four in-memory structures are
//! rebuilt from it on every startup. That separation is the point: SQL here
//! does only storage and retrieval, never searching or ranking — those are the
//! hand-written algorithms the project exists to show.

use std::str::FromStr;
use std::time::Duration;

use sqlx::Row;
use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteSynchronous,
};

use crate::catalog::Catalog;
use crate::errors::{LibrarianError, Result as LibrarianResult};

/// The database lives next to `Cargo.toml`, so deleting this file resets the
/// catalogue. (Or run `cargo run -- reset`.)
pub const DB_FILE: &str = "librarian.sqlite3";

fn db_err(e: sqlx::Error) -> LibrarianError {
    LibrarianError::Database(e.to_string())
}

/// Connect to the local SQLite file named by `DB_FILE`.
pub async fn connect() -> LibrarianResult<SqlitePool> {
    connect_url(&format!("sqlite://{DB_FILE}")).await
}

/// Connect to an explicit SQLite URL and bring the schema up to date.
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

/// Run the embedded SQL migrations.
pub async fn run_migrations(pool: &SqlitePool) -> LibrarianResult<()> {
    sqlx::migrate!("./migrations")
        .run(pool)
        .await
        .map_err(|e| LibrarianError::Database(e.to_string()))?;
    Ok(())
}

/// Rebuild all four indexes from the stored rows, preserving DB ids and edge
/// weights.
pub async fn load(pool: &SqlitePool, capacity: usize) -> LibrarianResult<Catalog> {
    let mut catalog = Catalog::new(capacity);

    let book_rows = sqlx::query("SELECT id, isbn, title, author FROM books ORDER BY id")
        .fetch_all(pool)
        .await
        .map_err(db_err)?;
    for row in book_rows {
        let id: i32 = row.try_get(0).map_err(db_err)?;
        let isbn: String = row.try_get(1).map_err(db_err)?;
        let title: String = row.try_get(2).map_err(db_err)?;
        let author: String = row.try_get(3).map_err(db_err)?;
        catalog.add_book(id, &isbn, &title, &author)?;
    }

    let edge_rows = sqlx::query("SELECT a, b, weight FROM checkouts ORDER BY a, b")
        .fetch_all(pool)
        .await
        .map_err(db_err)?;
    for row in edge_rows {
        let a: i32 = row.try_get(0).map_err(db_err)?;
        let b: i32 = row.try_get(1).map_err(db_err)?;
        let weight: u32 = row.try_get(2).map_err(db_err)?;
        catalog.record_checkout_weighted(a, b, weight)?;
    }

    Ok(catalog)
}

pub async fn save_book(
    pool: &SqlitePool,
    id: i32,
    isbn: &str,
    title: &str,
    author: &str,
) -> LibrarianResult<()> {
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

/// Insert a book with a DB-generated id and return that id.
pub async fn insert_book(
    pool: &SqlitePool,
    isbn: &str,
    title: &str,
    author: &str,
) -> LibrarianResult<i32> {
    let result = sqlx::query("INSERT INTO books (isbn, title, author) VALUES (?, ?, ?)")
        .bind(isbn)
        .bind(title)
        .bind(author)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(result.last_insert_rowid() as i32)
}

/// Record a co-borrow event; a repeated pair increments its weight.
pub async fn save_checkout(pool: &SqlitePool, a: i32, b: i32) -> LibrarianResult<()> {
    let (lo, hi) = (a.min(b), a.max(b));
    sqlx::query(
        "INSERT INTO checkouts (a, b, weight) VALUES (?, ?, 1) \
         ON CONFLICT(a, b) DO UPDATE SET weight = weight + 1",
    )
    .bind(lo)
    .bind(hi)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

/// Fetch a single book row by id.
pub async fn get_book(
    pool: &SqlitePool,
    id: i32,
) -> LibrarianResult<Option<(i32, String, String, String)>> {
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
pub async fn list_books_page(
    pool: &SqlitePool,
    offset: u32,
    limit: u32,
) -> LibrarianResult<Vec<(i32, String, String, String)>> {
    let rows = sqlx::query(
        "SELECT id, isbn, title, author FROM books ORDER BY id LIMIT ? OFFSET ?",
    )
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

pub async fn total_books(pool: &SqlitePool) -> LibrarianResult<i64> {
    sqlx::query_scalar("SELECT count(*) FROM books")
        .fetch_one(pool)
        .await
        .map_err(db_err)
}

/// Update title, author and isbn; returns false if the id does not exist.
pub async fn update_book(
    pool: &SqlitePool,
    id: i32,
    isbn: &str,
    title: &str,
    author: &str,
) -> LibrarianResult<bool> {
    let result = sqlx::query(
        "UPDATE books SET isbn = ?, title = ?, author = ? WHERE id = ?",
    )
    .bind(isbn)
    .bind(title)
    .bind(author)
    .bind(id)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(result.rows_affected() > 0)
}

/// Delete a book and its co-borrow edges in one transaction.
pub async fn delete_book(pool: &SqlitePool, id: i32) -> LibrarianResult<bool> {
    let mut tx = pool.begin().await.map_err(db_err)?;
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

/// Bulk-insert generated or imported books and co-borrow events in a single transaction.
///
/// Re-running with the same books is idempotent: duplicate ISBNs are skipped
/// and edges are only recorded for newly inserted books. When `lent_books` is
/// `Some(k)`, co-borrow edges are generated only among an evenly spaced sample
/// of up to `k` newly inserted books (the active/lent subset of the catalog).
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
            sqlx::query(
                "INSERT INTO checkouts (a, b, weight) VALUES (?, ?, 1) \
                 ON CONFLICT(a, b) DO UPDATE SET weight = weight + 1",
            )
            .bind(a)
            .bind(b)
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

/// Direct reads for the `tables` command.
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
        .map(|row| {
            Ok((
                row.try_get(0).map_err(db_err)?,
                row.try_get(1).map_err(db_err)?,
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn memory_db() -> SqlitePool {
        // One connection: each sqlite::memory: connection is a separate database.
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

        save_checkout(&pool, 1, 0).await.unwrap(); // normalised to (0, 1)
        save_checkout(&pool, 0, 1).await.unwrap(); // duplicate increments weight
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
        // Evenly spaced sample of 2 from 10 inserted ids picks ids 1 and 6.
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
