//! SQL-backed analytics aggregates for the staff dashboard.

use serde::Serialize;
use sqlx::{Row, SqlitePool};

use crate::auth;
use crate::errors::{LibrarianError, Result};

#[derive(Debug, Serialize)]
pub struct AnalyticsOverview {
    pub books: i64,
    pub copies: i64,
    pub available_copies: i64,
    pub active_loans: i64,
    pub overdue_loans: i64,
    pub approved_patrons: i64,
    pub pending_patrons: i64,
    pub active_holds: i64,
    pub unpaid_fines: f64,
    pub coborrow_edges: i64,
    pub cache_last_refresh: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct TimePoint {
    pub day: String,
    pub checkouts: i64,
    pub returns: i64,
    pub renewals: i64,
}

#[derive(Debug, Serialize)]
pub struct TopBook {
    pub id: i32,
    pub title: String,
    pub author: String,
    pub publish_year: Option<i32>,
    pub language: Option<String>,
    pub cover_id: Option<i64>,
    pub loans: i64,
}

#[derive(Debug, Serialize)]
pub struct CountItem {
    pub label: String,
    pub count: i64,
}

#[derive(Debug, Serialize)]
pub struct InventoryBreakdown {
    pub by_condition: Vec<CountItem>,
    pub by_status: Vec<CountItem>,
    pub shelves: i64,
    pub availability_rate: f64,
}

#[derive(Debug, Serialize)]
pub struct PatronActivity {
    pub top_patrons: Vec<CountItem>,
    pub approval_queue: i64,
    pub unpaid_fine_total: f64,
}

#[derive(Debug, Serialize)]
pub struct AnalyticsResponse {
    pub days: i64,
    pub overview: AnalyticsOverview,
    pub timeseries: Vec<TimePoint>,
    pub top_books: Vec<TopBook>,
    pub top_authors: Vec<CountItem>,
    pub by_genre: Vec<CountItem>,
    pub by_language: Vec<CountItem>,
    pub inventory: InventoryBreakdown,
    pub patron_activity: PatronActivity,
}

#[derive(Debug, Serialize)]
pub struct RecentCoborrow {
    pub a: i32,
    pub b: i32,
    pub title_a: String,
    pub title_b: String,
    pub weight: i64,
    pub score: f64,
    pub last_coborrow_at: String,
}

fn db_err(e: sqlx::Error) -> LibrarianError {
    LibrarianError::Database(e.to_string())
}

async fn scalar(pool: &SqlitePool, sql: &'static str) -> Result<i64> {
    sqlx::query_scalar(sql).fetch_one(pool).await.map_err(db_err)
}

pub async fn overview(pool: &SqlitePool, last_refresh: Option<String>) -> Result<AnalyticsOverview> {
    Ok(AnalyticsOverview {
        books: scalar(pool, "SELECT count(*) FROM books").await?,
        copies: scalar(pool, "SELECT count(*) FROM copies").await?,
        available_copies: scalar(
            pool,
            "SELECT count(*) FROM copies c WHERE c.status = 'available' \
             AND NOT EXISTS (SELECT 1 FROM loans l WHERE l.copy_id = c.id AND l.returned_at IS NULL)",
        )
        .await?,
        active_loans: scalar(pool, "SELECT count(*) FROM loans WHERE returned_at IS NULL").await?,
        overdue_loans: sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM loans WHERE returned_at IS NULL AND due_at < ?",
        )
        .bind(auth::now_rfc3339())
        .fetch_one(pool)
        .await
        .map_err(db_err)?,
        approved_patrons: scalar(
            pool,
            "SELECT count(*) FROM users WHERE role = 'patron' AND status = 'approved'",
        )
        .await?,
        pending_patrons: scalar(pool, "SELECT count(*) FROM users WHERE status = 'pending'").await?,
        active_holds: scalar(
            pool,
            "SELECT count(*) FROM holds WHERE status IN ('waiting','ready')",
        )
        .await?,
        unpaid_fines: sqlx::query_scalar::<_, f64>(
            "SELECT CAST(COALESCE(sum(amount), 0.0) AS REAL) FROM fines WHERE status = 'unpaid'",
        )
        .fetch_one(pool)
        .await
        .map_err(db_err)?,
        coborrow_edges: scalar(pool, "SELECT count(*) FROM checkouts").await?,
        cache_last_refresh: last_refresh,
    })
}

async fn count_items(pool: &SqlitePool, sql: &'static str) -> Result<Vec<CountItem>> {
    let rows = sqlx::query(sql).fetch_all(pool).await.map_err(db_err)?;
    rows.into_iter()
        .map(|row| {
            Ok(CountItem {
                label: row.try_get(0).map_err(db_err)?,
                count: row.try_get(1).map_err(db_err)?,
            })
        })
        .collect()
}

pub async fn timeseries(pool: &SqlitePool, days: i64) -> Result<Vec<TimePoint>> {
    let since = (chrono::Utc::now() - chrono::Duration::days(days)).to_rfc3339();
    let rows = sqlx::query(
        "WITH RECURSIVE d(day) AS (VALUES (date(?)) UNION ALL SELECT date(day, '+1 day') FROM d WHERE day < date(?)) \
         SELECT d.day, \
           (SELECT count(*) FROM loans l WHERE date(l.checked_out_at) = d.day) AS checkouts, \
           (SELECT count(*) FROM loans l WHERE l.returned_at IS NOT NULL AND date(l.returned_at) = d.day) AS returns, \
           (SELECT count(*) FROM loans l WHERE l.renewal_count > 0 AND date(l.due_at) = d.day) AS renewals \
         FROM d ORDER BY d.day",
    )
    .bind(&since)
    .bind(auth::now_rfc3339())
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    rows.into_iter()
        .map(|row| {
            Ok(TimePoint {
                day: row.try_get(0).map_err(db_err)?,
                checkouts: row.try_get(1).map_err(db_err)?,
                returns: row.try_get(2).map_err(db_err)?,
                renewals: row.try_get(3).map_err(db_err)?,
            })
        })
        .collect()
}

pub async fn top_books(pool: &SqlitePool, limit: i64, days: Option<i64>) -> Result<Vec<TopBook>> {
    let sql: &'static str = if days.is_some() {
        "SELECT b.id, b.title, b.author, b.publish_year, b.language, b.cover_id, count(l.id) AS loans \
         FROM loans l JOIN books b ON b.id = l.book_id \
         WHERE l.checked_out_at >= ? GROUP BY b.id ORDER BY loans DESC, b.title LIMIT ?"
    } else {
        "SELECT b.id, b.title, b.author, b.publish_year, b.language, b.cover_id, count(l.id) AS loans \
         FROM loans l JOIN books b ON b.id = l.book_id \
         GROUP BY b.id ORDER BY loans DESC, b.title LIMIT ?"
    };
    let mut query = sqlx::query(sql);
    if let Some(days) = days {
        query = query.bind((chrono::Utc::now() - chrono::Duration::days(days)).to_rfc3339());
    }
    let rows = query.bind(limit).fetch_all(pool).await.map_err(db_err)?;
    rows.into_iter()
        .map(|row| {
            Ok(TopBook {
                id: row.try_get(0).map_err(db_err)?,
                title: row.try_get(1).map_err(db_err)?,
                author: row.try_get(2).map_err(db_err)?,
                publish_year: row.try_get(3).map_err(db_err)?,
                language: row.try_get(4).map_err(db_err)?,
                cover_id: row.try_get(5).map_err(db_err)?,
                loans: row.try_get(6).map_err(db_err)?,
            })
        })
        .collect()
}

pub async fn full(pool: &SqlitePool, days: i64, last_refresh: Option<String>) -> Result<AnalyticsResponse> {
    let ov = overview(pool, last_refresh).await?;
    let inventory = InventoryBreakdown {
        by_condition: count_items(
            pool,
            "SELECT condition, count(*) FROM copies GROUP BY condition ORDER BY count(*) DESC",
        )
        .await?,
        by_status: count_items(
            pool,
            "SELECT status, count(*) FROM copies GROUP BY status ORDER BY count(*) DESC",
        )
        .await?,
        shelves: scalar(pool, "SELECT count(DISTINCT shelf) FROM copies").await?,
        availability_rate: if ov.copies > 0 {
            (ov.available_copies as f64 / ov.copies as f64 * 1000.0).round() / 10.0
        } else {
            0.0
        },
    };
    let patron_activity = PatronActivity {
        top_patrons: count_items(
            pool,
            "SELECT u.display_name, count(l.id) AS loans FROM loans l JOIN users u ON u.id = l.patron_id \
             GROUP BY u.id ORDER BY loans DESC, u.display_name LIMIT 10",
        )
        .await?,
        approval_queue: ov.pending_patrons,
        unpaid_fine_total: ov.unpaid_fines,
    };

    Ok(AnalyticsResponse {
        days,
        overview: ov,
        timeseries: timeseries(pool, days).await?,
        top_books: top_books(pool, 10, Some(days)).await?,
        top_authors: count_items(
            pool,
            "SELECT b.author, count(l.id) AS loans FROM loans l JOIN books b ON b.id = l.book_id \
             GROUP BY b.author ORDER BY loans DESC, b.author LIMIT 10",
        )
        .await?,
        by_genre: count_items(
            pool,
            "SELECT g.genre, count(l.id) AS loans FROM loans l \
             JOIN book_genres g ON g.book_id = l.book_id \
             GROUP BY g.genre ORDER BY loans DESC, g.genre LIMIT 12",
        )
        .await?,
        by_language: count_items(
            pool,
            "SELECT COALESCE(b.language, 'unknown'), count(l.id) AS loans FROM loans l \
             JOIN books b ON b.id = l.book_id \
             GROUP BY b.language ORDER BY loans DESC LIMIT 12",
        )
        .await?,
        inventory,
        patron_activity,
    })
}

pub async fn recent_coborrows(pool: &SqlitePool, days: i64, limit: i64) -> Result<Vec<RecentCoborrow>> {
    let since = (chrono::Utc::now() - chrono::Duration::days(days)).to_rfc3339();
    let rows = sqlx::query(
        "SELECT c.a, c.b, ba.title, bb.title, c.weight, c.decayed_weight, c.last_coborrow_at \
         FROM checkouts c JOIN books ba ON ba.id = c.a JOIN books bb ON bb.id = c.b \
         WHERE c.last_coborrow_at >= ? ORDER BY c.decayed_weight DESC, c.last_coborrow_at DESC LIMIT ?",
    )
    .bind(since)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    rows.into_iter()
        .map(|row| {
            Ok(RecentCoborrow {
                a: row.try_get(0).map_err(db_err)?,
                b: row.try_get(1).map_err(db_err)?,
                title_a: row.try_get(2).map_err(db_err)?,
                title_b: row.try_get(3).map_err(db_err)?,
                weight: row.try_get(4).map_err(db_err)?,
                score: row.try_get(5).map_err(db_err)?,
                last_coborrow_at: row.try_get(6).map_err(db_err)?,
            })
        })
        .collect()
}
