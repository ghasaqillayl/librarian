//! Structured catalogue queries: in-memory inverted-index search combined with
//! parameterized SQL filters, sorting and pagination.

use sqlx::{Row, SqlitePool};

use crate::catalog::Catalog;
use crate::db::BookRow;
use crate::errors::{LibrarianError, Result};

#[derive(Debug, Clone, Default)]
pub struct CatalogueFilter {
    pub q: Option<String>,
    pub author: Option<String>,
    pub genre: Option<String>,
    pub subject: Option<String>,
    pub language: Option<String>,
    pub year_from: Option<i32>,
    pub year_to: Option<i32>,
    pub available: Option<bool>,
    pub sort: Option<String>,
    pub dir: Option<String>,
    pub offset: i64,
    pub limit: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Facets {
    pub genres: Vec<(String, usize)>,
    pub languages: Vec<(String, usize)>,
    pub authors: Vec<(String, usize)>,
    pub subjects: Vec<(String, usize)>,
    pub year_min: Option<i32>,
    pub year_max: Option<i32>,
}

use serde::Serialize;

fn db_err(e: sqlx::Error) -> LibrarianError {
    LibrarianError::Database(e.to_string())
}

fn make_row(row: sqlx::sqlite::SqliteRow) -> Result<BookRow> {
    let id: i32 = row.try_get(0).map_err(db_err)?;
    let genres_json: String = row.try_get(8).map_err(db_err)?;
    let subjects_json: String = row.try_get(9).map_err(db_err)?;
    let genres: Vec<String> = serde_json::from_str(&genres_json).unwrap_or_default();
    let subjects: Vec<String> = serde_json::from_str(&subjects_json).unwrap_or_default();
    Ok(BookRow {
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
        available_copies: row.try_get(10).map_err(db_err)?,
        total_copies: row.try_get(11).map_err(db_err)?,
    })
}

const SELECT_COLS: &str =
    "b.id, b.isbn, b.title, b.author, b.publish_year, b.language, b.publisher, b.cover_id, \
     COALESCE((SELECT json_group_array(g.genre) FROM book_genres g WHERE g.book_id = b.id), '[]') AS genres, \
     COALESCE((SELECT json_group_array(s.subject) FROM book_subjects s WHERE s.book_id = b.id), '[]') AS subjects, \
     (SELECT count(*) FROM copies c WHERE c.book_id = b.id AND c.status = 'available' \
      AND NOT EXISTS (SELECT 1 FROM loans l WHERE l.copy_id = c.id AND l.returned_at IS NULL)) AS avail, \
     (SELECT count(*) FROM copies c WHERE c.book_id = b.id) AS total";

/// Filtered, sorted, paginated catalogue query. `q` uses the in-memory inverted
/// index (no SQL `LIKE` full scan); all other filters use parameterized SQL.
pub async fn query_books(
    pool: &SqlitePool,
    catalog: &Catalog,
    f: &CatalogueFilter,
) -> Result<(Vec<BookRow>, i64)> {
    let mut clauses: Vec<String> = Vec::new();
    let mut binds: Vec<String> = Vec::new();
    let mut int_binds: Vec<i32> = Vec::new();

    let mut q_ids_json: Option<String> = None;
    if let Some(q) = f.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let hits = catalog.full_text_search(q, 200_000);
        if hits.is_empty() {
            return Ok((Vec::new(), 0));
        }
        let ids: Vec<i32> = hits.into_iter().map(|(book, _)| book.id).collect();
        q_ids_json = Some(serde_json::to_string(&ids).map_err(|e| LibrarianError::Database(e.to_string()))?);
    }
    if let Some(author) = f.author.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push("b.author LIKE ?".into());
        binds.push(format!("%{author}%"));
    }
    if let Some(genre) = f.genre.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push("EXISTS (SELECT 1 FROM book_genres g WHERE g.book_id = b.id AND g.genre = ?)".into());
        binds.push(genre.to_string());
    }
    if let Some(subject) = f.subject.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push("EXISTS (SELECT 1 FROM book_subjects s WHERE s.book_id = b.id AND s.subject = ?)".into());
        binds.push(subject.to_string());
    }
    if let Some(lang) = f.language.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push("b.language = ?".into());
        binds.push(lang.to_string());
    }
    if let Some(year) = f.year_from {
        clauses.push("b.publish_year >= ?".into());
        int_binds.push(year);
    }
    if let Some(year) = f.year_to {
        clauses.push("b.publish_year <= ?".into());
        int_binds.push(year);
    }
    if f.available == Some(true) {
        clauses.push(
            "EXISTS (SELECT 1 FROM copies c WHERE c.book_id = b.id AND c.status = 'available' \
             AND NOT EXISTS (SELECT 1 FROM loans l WHERE l.copy_id = c.id AND l.returned_at IS NULL))"
                .into(),
        );
    }
    let where_sql = if clauses.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", clauses.join(" AND "))
    };

    // Whitelist sort columns; default to inverted-index ranking when q is set.
    let order_sql = match f.sort.as_deref() {
        Some("id") => format!("b.id {}", dir_sql(&f.dir)),
        Some("author") => format!("b.author {}, b.id", dir_sql(&f.dir)),
        Some("year") => format!("b.publish_year {}, b.id", dir_sql(&f.dir)),
        Some("copies") => format!("avail {}, b.id", dir_sql(&f.dir)),
        Some("title") | None if q_ids_json.is_none() => format!("b.title {}, b.id", dir_sql(&f.dir)),
        _ => "CAST(je.key AS INTEGER)".to_string(),
    };

    let base_from = if q_ids_json.is_some() {
        "FROM books b JOIN json_each(?) je ON je.value = b.id"
    } else {
        "FROM books b"
    };
    let mut count_q = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) {base_from}{where_sql}"
    )));
    if let Some(json) = &q_ids_json {
        count_q = count_q.bind(json);
    }
    for v in &binds {
        count_q = count_q.bind(v);
    }
    for v in &int_binds {
        count_q = count_q.bind(v);
    }
    let total: i64 = count_q.fetch_one(pool).await.map_err(db_err)?;

    let mut query = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SELECT_COLS} {base_from}{where_sql} ORDER BY {order_sql} LIMIT ? OFFSET ?"
    )));
    if let Some(json) = &q_ids_json {
        query = query.bind(json);
    }
    for v in &binds {
        query = query.bind(v);
    }
    for v in &int_binds {
        query = query.bind(v);
    }
    let rows = query.bind(f.limit).bind(f.offset).fetch_all(pool).await.map_err(db_err)?;
    Ok((rows.into_iter().map(make_row).collect::<Result<Vec<_>>>()?, total))
}

fn dir_sql(dir: &Option<String>) -> &'static str {
    if dir.as_deref().is_some_and(|d| d.eq_ignore_ascii_case("desc")) {
        "DESC"
    } else {
        "ASC"
    }
}

/// Facets derived from the in-memory catalogue plus year min/max from SQLite.
pub async fn facets(pool: &SqlitePool, catalog: &Catalog) -> Result<Facets> {
    let (genres, languages, authors) = catalog.facets();
    let subjects = catalog.subject_facets(100);
    let (year_min, year_max): (Option<i32>, Option<i32>) = sqlx::query(
        "SELECT min(publish_year), max(publish_year) FROM books WHERE publish_year IS NOT NULL",
    )
    .fetch_one(pool)
    .await
    .map_err(db_err)
    .map(|row| (row.try_get(0).ok().flatten(), row.try_get(1).ok().flatten()))?;
    Ok(Facets {
        genres,
        languages,
        authors: authors.into_iter().take(200).collect(),
        subjects,
        year_min,
        year_max,
    })
}
