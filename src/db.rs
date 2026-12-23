//! SQLite persistence layer.
//!
//! SQLite is the durable source of truth; the four in-memory structures are
//! rebuilt from it on every startup. That separation is the point: SQL here
//! does only storage and retrieval, never searching or ranking — those are the
//! hand-written algorithms the project exists to show.

use crate::catalog::Catalog;
use rusqlite::{Connection, Result, params};

/// The database lives next to `Cargo.toml`, so deleting this file resets the
/// catalogue. (Or run `cargo run -- reset`.)
pub const DB_FILE: &str = "librarian.sqlite3";

/// Open the database and apply the embedded schema.
pub fn open() -> Result<Connection> {
    let conn = Connection::open(DB_FILE)?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    conn.execute_batch(include_str!("../migrations/001_init.sql"))?;
    Ok(conn)
}

/// Rebuild all four indexes from the stored rows. This is O(n) on startup and
/// calls the algorithm bodies, so it panics with a TODO hint until they exist.
pub fn load(conn: &Connection, capacity: usize) -> Result<Catalog> {
    let mut catalog = Catalog::new(capacity);

    let mut books = conn.prepare("SELECT isbn, title, author FROM books ORDER BY id")?;
    let rows = books.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?))
    })?;
    for row in rows {
        let (isbn, title, author) = row?;
        catalog.add_book(&isbn, &title, &author);
    }
    drop(books);

    let mut edges = conn.prepare("SELECT a, b FROM checkouts ORDER BY a, b")?;
    let rows = edges.query_map([], |row| Ok((row.get::<_, i32>(0)?, row.get::<_, i32>(1)?)))?;
    for row in rows {
        let (a, b) = row?;
        catalog.record_checkout(a, b);
    }

    Ok(catalog)
}

pub fn save_book(conn: &Connection, id: i32, isbn: &str, title: &str, author: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO books (id, isbn, title, author) VALUES (?1, ?2, ?3, ?4)",
        params![id, isbn, title, author],
    )?;
    Ok(())
}

pub fn save_checkout(conn: &Connection, a: i32, b: i32) -> Result<()> {
    let (lo, hi) = (a.min(b), a.max(b));
    conn.execute(
        "INSERT OR IGNORE INTO checkouts (a, b) VALUES (?1, ?2)",
        params![lo, hi],
    )?;
    Ok(())
}

pub fn counts(conn: &Connection) -> Result<(i64, i64)> {
    let books = conn.query_row("SELECT count(*) FROM books", [], |r| r.get(0))?;
    let edges = conn.query_row("SELECT count(*) FROM checkouts", [], |r| r.get(0))?;
    Ok((books, edges))
}

/// Direct reads for the `tables` command — these work before any algorithm is
/// implemented, which makes it easy to verify the persistence half on its own.
pub fn list_books(conn: &Connection) -> Result<Vec<(i32, String, String, String)>> {
    let mut stmt = conn.prepare("SELECT id, isbn, title, author FROM books ORDER BY id")?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
    })?;
    rows.collect()
}

pub fn list_checkouts(conn: &Connection) -> Result<Vec<(i32, i32)>> {
    let mut stmt = conn.prepare("SELECT a, b FROM checkouts ORDER BY a, b")?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(include_str!("../migrations/001_init.sql"))
            .unwrap();
        conn
    }

    #[test]
    fn schema_and_writes_round_trip() {
        let conn = memory_db();
        save_book(&conn, 0, "9780000000001", "Dune", "Frank Herbert").unwrap();
        save_book(&conn, 1, "9780000000002", "Dune Messiah", "Frank Herbert").unwrap();
        assert_eq!(counts(&conn).unwrap(), (2, 0));

        save_checkout(&conn, 1, 0).unwrap(); // normalised to (0, 1)
        save_checkout(&conn, 0, 1).unwrap(); // duplicate ignored
        assert_eq!(counts(&conn).unwrap(), (2, 1));
        assert_eq!(list_checkouts(&conn).unwrap(), vec![(0, 1)]);
        assert_eq!(list_books(&conn).unwrap()[0].2, "Dune");
    }

    #[test]
    fn duplicate_isbn_is_rejected() {
        let conn = memory_db();
        save_book(&conn, 0, "same", "A", "Author A").unwrap();
        assert!(save_book(&conn, 1, "same", "B", "Author B").is_err());
    }
}
