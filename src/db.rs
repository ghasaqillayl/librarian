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
pub const DATABASE_URL_ENV: &str = "DATABASE_URL";
pub const DEFAULT_DATABASE_URL: &str = "sqlite://librarian.sqlite3";

fn db_err(e: sqlx::Error) -> LibrarianError {
    LibrarianError::Database(e.to_string())
}

/// Connect using `DATABASE_URL`, or the local SQLite file by default.
pub async fn connect() -> LibrarianResult<SqlitePool> {
    let url = std::env::var(DATABASE_URL_ENV).unwrap_or_else(|_| DEFAULT_DATABASE_URL.to_string());
    connect_url(&url).await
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

/// Run embedded migrations and upgrade legacy databases that predate the
/// checkout `weight` column.
pub async fn run_migrations(pool: &SqlitePool) -> LibrarianResult<()> {
    sqlx::migrate!("./migrations")
        .run(pool)
        .await
        .map_err(|e| LibrarianError::Database(e.to_string()))?;
    ensure_weight_column(pool).await?;
    Ok(())
}

async fn ensure_weight_column(pool: &SqlitePool) -> LibrarianResult<()> {
    let columns = sqlx::query("PRAGMA table_info(checkouts)")
        .fetch_all(pool)
        .await
        .map_err(db_err)?;
    let has_weight = columns.iter().any(|row| {
        row.try_get::<String, _>("name")
            .is_ok_and(|name| name == "weight")
    });
    if !has_weight {
        sqlx::query("ALTER TABLE checkouts ADD COLUMN weight INTEGER NOT NULL DEFAULT 1")
            .execute(pool)
            .await
            .map_err(db_err)?;
    }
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
