//! Circulation policy and SQLite transactions for copies, loans, holds and fines.

use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde::Serialize;
use sqlx::{Row, SqlitePool, Transaction};
use thiserror::Error;

use crate::auth;
use crate::errors::LibrarianError;

pub type CResult<T> = std::result::Result<T, CirculationError>;

pub const LOAN_DAYS: i64 = 14;
pub const MAX_ACTIVE_LOANS: i64 = 5;
pub const MAX_RENEWALS: i32 = 2;
pub const HOLD_PICKUP_DAYS: i64 = 3;
pub const FINE_PER_DAY: f64 = 0.25;
pub const COBORROW_WINDOW_DAYS: i64 = 30;

#[derive(Debug, Error)]
pub enum CirculationError {
    #[error("{0} {1} not found")]
    NotFound(&'static str, i32),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Invalid(String),
}

impl From<LibrarianError> for CirculationError {
    fn from(err: LibrarianError) -> Self {
        CirculationError::Invalid(err.to_string())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CopyRow {
    pub id: i32,
    pub book_id: i32,
    pub barcode: String,
    pub shelf: String,
    pub condition: String,
    pub status: String,
    pub acquired_at: String,
    pub notes: Option<String>,
    pub book_title: String,
    pub book_author: String,
    pub active_loan_id: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LoanRow {
    pub id: i32,
    pub copy_id: i32,
    pub book_id: i32,
    pub patron_id: i32,
    pub checked_out_at: String,
    pub due_at: String,
    pub returned_at: Option<String>,
    pub renewal_count: i32,
    pub book_title: String,
    pub book_author: String,
    pub patron_name: String,
    pub barcode: String,
    pub overdue: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct HoldRow {
    pub id: i32,
    pub book_id: i32,
    pub patron_id: i32,
    pub placed_at: String,
    pub expires_at: Option<String>,
    pub status: String,
    pub position: i32,
    pub book_title: String,
    pub patron_name: String,
    pub copy_id: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FineRow {
    pub id: i32,
    pub patron_id: i32,
    pub loan_id: Option<i32>,
    pub amount: f64,
    pub reason: String,
    pub assessed_at: String,
    pub paid_at: Option<String>,
    pub status: String,
    pub patron_name: String,
}

/// Result of a checkout, including edge updates the caller mirrors into memory.
#[derive(Debug, Clone)]
pub struct CheckoutResult {
    pub loan: LoanRow,
    pub edges: Vec<(i32, i32, u32, f64)>,
}

#[derive(Debug, Clone)]
pub struct ReturnResult {
    pub loan: LoanRow,
    pub fine_amount: f64,
    pub promoted_hold: Option<i32>,
}

fn db_err(e: sqlx::Error) -> LibrarianError {
    LibrarianError::Database(e.to_string())
}

/// A SQL bind value kept in the exact order its placeholder appears in the
/// dynamically built WHERE clause.
#[derive(Clone)]
enum BindParam {
    Text(String),
    Int(i32),
}

const COPY_COLS: &str =
    "c.id, c.book_id, c.barcode, c.shelf, c.condition, c.status, c.acquired_at, c.notes, \
     b.title, b.author, (SELECT l.id FROM loans l WHERE l.copy_id = c.id AND l.returned_at IS NULL LIMIT 1)";
const LOAN_COLS: &str =
    "l.id, l.copy_id, l.book_id, l.patron_id, l.checked_out_at, l.due_at, l.returned_at, \
     l.renewal_count, b.title, b.author, u.display_name, c.barcode";
const HOLD_COLS: &str =
    "h.id, h.book_id, h.patron_id, h.placed_at, h.expires_at, h.status, b.title, u.display_name, h.copy_id";
const FINE_COLS: &str =
    "f.id, f.patron_id, f.loan_id, f.amount, f.reason, f.assessed_at, f.paid_at, f.status, u.display_name";

fn map_copy(row: sqlx::sqlite::SqliteRow) -> CResult<CopyRow> {
    Ok(CopyRow {
        id: row.try_get(0).map_err(db_err)?,
        book_id: row.try_get(1).map_err(db_err)?,
        barcode: row.try_get(2).map_err(db_err)?,
        shelf: row.try_get(3).map_err(db_err)?,
        condition: row.try_get(4).map_err(db_err)?,
        status: row.try_get(5).map_err(db_err)?,
        acquired_at: row.try_get(6).map_err(db_err)?,
        notes: row.try_get(7).map_err(db_err)?,
        book_title: row.try_get(8).map_err(db_err)?,
        book_author: row.try_get(9).map_err(db_err)?,
        active_loan_id: row.try_get(10).map_err(db_err)?,
    })
}

fn map_loan(row: sqlx::sqlite::SqliteRow) -> CResult<LoanRow> {
    let due_at: String = row.try_get(5).map_err(db_err)?;
    let returned_at: Option<String> = row.try_get(6).map_err(db_err)?;
    let overdue = returned_at.is_none()
        && auth::parse_rfc3339(&due_at).is_some_and(|due| due < Utc::now());
    Ok(LoanRow {
        id: row.try_get(0).map_err(db_err)?,
        copy_id: row.try_get(1).map_err(db_err)?,
        book_id: row.try_get(2).map_err(db_err)?,
        patron_id: row.try_get(3).map_err(db_err)?,
        checked_out_at: row.try_get(4).map_err(db_err)?,
        due_at,
        returned_at,
        renewal_count: row.try_get(7).map_err(db_err)?,
        book_title: row.try_get(8).map_err(db_err)?,
        book_author: row.try_get(9).map_err(db_err)?,
        patron_name: row.try_get(10).map_err(db_err)?,
        barcode: row.try_get(11).map_err(db_err)?,
        overdue,
    })
}

fn map_hold(row: sqlx::sqlite::SqliteRow, position: i32) -> CResult<HoldRow> {
    Ok(HoldRow {
        id: row.try_get(0).map_err(db_err)?,
        book_id: row.try_get(1).map_err(db_err)?,
        patron_id: row.try_get(2).map_err(db_err)?,
        placed_at: row.try_get(3).map_err(db_err)?,
        expires_at: row.try_get(4).map_err(db_err)?,
        status: row.try_get(5).map_err(db_err)?,
        position,
        book_title: row.try_get(6).map_err(db_err)?,
        patron_name: row.try_get(7).map_err(db_err)?,
        copy_id: row.try_get(8).map_err(db_err)?,
    })
}

fn map_fine(row: sqlx::sqlite::SqliteRow) -> CResult<FineRow> {
    Ok(FineRow {
        id: row.try_get(0).map_err(db_err)?,
        patron_id: row.try_get(1).map_err(db_err)?,
        loan_id: row.try_get(2).map_err(db_err)?,
        amount: row.try_get(3).map_err(db_err)?,
        reason: row.try_get(4).map_err(db_err)?,
        assessed_at: row.try_get(5).map_err(db_err)?,
        paid_at: row.try_get(6).map_err(db_err)?,
        status: row.try_get(7).map_err(db_err)?,
        patron_name: row.try_get(8).map_err(db_err)?,
    })
}

/// Add a physical copy.
pub async fn add_copy(
    pool: &SqlitePool,
    book_id: i32,
    barcode: &str,
    shelf: &str,
    condition: &str,
    status: &str,
) -> CResult<CopyRow> {
    if sqlx::query_scalar::<_, i64>("SELECT count(*) FROM books WHERE id = ?")
        .bind(book_id)
        .fetch_one(pool)
        .await
        .map_err(db_err)?
        == 0
    {
        return Err(CirculationError::NotFound("book", book_id));
    }
    let barcode = barcode.trim();
    let shelf = shelf.trim();
    if barcode.is_empty() || shelf.is_empty() {
        return Err(CirculationError::Invalid("barcode and shelf are required".into()));
    }
    let result = sqlx::query(
        "INSERT INTO copies (book_id, barcode, shelf, condition, status, acquired_at) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(book_id)
    .bind(barcode)
    .bind(shelf)
    .bind(condition)
    .bind(status)
    .bind(auth::now_rfc3339())
    .execute(pool)
    .await
    .map_err(|e| {
        if e.to_string().contains("UNIQUE constraint failed: copies.barcode") {
            CirculationError::Conflict(format!("duplicate barcode {barcode}"))
        } else {
            CirculationError::Invalid(e.to_string())
        }
    })?;
    get_copy(pool, result.last_insert_rowid() as i32)
        .await?
        .ok_or_else(|| CirculationError::NotFound("copy", result.last_insert_rowid() as i32))
}

pub async fn get_copy(pool: &SqlitePool, id: i32) -> CResult<Option<CopyRow>> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {COPY_COLS} FROM copies c JOIN books b ON b.id = c.book_id WHERE c.id = ?"
    )))
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    row.map(map_copy).transpose().map_err(Into::into)
}

pub async fn update_copy(
    pool: &SqlitePool,
    id: i32,
    shelf: Option<&str>,
    condition: Option<&str>,
    status: Option<&str>,
) -> CResult<CopyRow> {
    if sqlx::query_scalar::<_, i64>("SELECT count(*) FROM copies WHERE id = ?")
        .bind(id)
        .fetch_one(pool)
        .await
        .map_err(db_err)?
        == 0
    {
        return Err(CirculationError::NotFound("copy", id));
    }
    sqlx::query(
        "UPDATE copies SET shelf = COALESCE(?, shelf), condition = COALESCE(?, condition), \
         status = COALESCE(?, status) WHERE id = ?",
    )
    .bind(shelf)
    .bind(condition)
    .bind(status)
    .bind(id)
    .execute(pool)
    .await
    .map_err(db_err)?;
    get_copy(pool, id)
        .await?
        .ok_or(CirculationError::NotFound("copy", id))
}

#[derive(Debug, Clone, Default)]
pub struct CopyFilter {
    pub book_id: Option<i32>,
    pub status: Option<String>,
    pub condition: Option<String>,
    pub shelf: Option<String>,
    pub available: Option<bool>,
    pub q: Option<String>,
    pub offset: i64,
    pub limit: i64,
}

pub async fn list_copies(pool: &SqlitePool, f: &CopyFilter) -> CResult<(Vec<CopyRow>, i64)> {
    let mut clauses: Vec<String> = Vec::new();
    let mut binds: Vec<String> = Vec::new();
    let mut int_binds: Vec<i32> = Vec::new();
    if let Some(id) = f.book_id {
        clauses.push("c.book_id = ?".into());
        int_binds.push(id);
    }
    if let Some(s) = &f.status {
        clauses.push("c.status = ?".into());
        binds.push(s.clone());
    }
    if let Some(c) = &f.condition {
        clauses.push("c.condition = ?".into());
        binds.push(c.clone());
    }
    if let Some(s) = &f.shelf {
        clauses.push("c.shelf LIKE ?".into());
        binds.push(format!("%{s}%"));
    }
    if f.available == Some(true) {
        clauses.push("c.status = 'available' AND NOT EXISTS (SELECT 1 FROM loans l WHERE l.copy_id = c.id AND l.returned_at IS NULL)".into());
    }
    if let Some(q) = f.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push("(c.barcode LIKE ? OR b.title LIKE ? OR b.author LIKE ? OR c.shelf LIKE ?)".into());
        let p = format!("%{q}%");
        binds.extend([p.clone(), p.clone(), p.clone(), p]);
    }
    let where_sql = if clauses.is_empty() { String::new() } else { format!(" WHERE {}", clauses.join(" AND ")) };
    let mut count_q = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM copies c JOIN books b ON b.id = c.book_id{where_sql}"
    )));
    for v in &int_binds { count_q = count_q.bind(v); }
    for v in &binds { count_q = count_q.bind(v); }
    let total = count_q.fetch_one(pool).await.map_err(db_err)?;

    let mut query = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {COPY_COLS} FROM copies c JOIN books b ON b.id = c.book_id{where_sql} \
         ORDER BY c.id LIMIT ? OFFSET ?"
    )));
    for v in &int_binds { query = query.bind(v); }
    for v in &binds { query = query.bind(v); }
    let rows = query.bind(f.limit).bind(f.offset).fetch_all(pool).await.map_err(db_err)?;
    Ok((rows.into_iter().map(map_copy).collect::<CResult<Vec<_>>>()?, total))
}

/// Check out a copy to an approved patron, updating co-borrow edges for loans
/// within the ±30-day window. All mutations happen in one transaction.
pub async fn checkout(
    pool: &SqlitePool,
    patron_id: i32,
    copy_id: Option<i32>,
    book_id: Option<i32>,
    processed_by: i32,
    half_life_days: f64,
    now: DateTime<Utc>,
) -> CResult<CheckoutResult> {
    if copy_id.is_none() && book_id.is_none() {
        return Err(CirculationError::Invalid("copy_id or book_id is required".into()));
    }
    let mut tx = pool.begin().await.map_err(db_err)?;

    let patron = sqlx::query("SELECT role, status FROM users WHERE id = ?")
        .bind(patron_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_err)?
        .ok_or(CirculationError::NotFound("patron", patron_id))?;
    let role: String = patron.try_get(0).map_err(db_err)?;
    let status: String = patron.try_get(1).map_err(db_err)?;
    if role != "patron" || status != "approved" {
        return Err(CirculationError::Conflict(
            "patron must be an approved member account".into(),
        ));
    }
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM loans WHERE patron_id = ? AND returned_at IS NULL",
    )
    .bind(patron_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    if active >= MAX_ACTIVE_LOANS {
        return Err(CirculationError::Conflict(format!(
            "patron already has {MAX_ACTIVE_LOANS} active loans"
        )));
    }

    // Resolve the book first: either from the requested copy, the requested
    // book id, or the book of the reserved copy on the patron's ready hold.
    let requested_copy: Option<(i32, i32, String)> = if let Some(cid) = copy_id {
        let row = sqlx::query("SELECT id, book_id, status FROM copies WHERE id = ?")
            .bind(cid)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db_err)?
            .ok_or(CirculationError::NotFound("copy", cid))?;
        Some((
            row.try_get(0).map_err(db_err)?,
            row.try_get(1).map_err(db_err)?,
            row.try_get(2).map_err(db_err)?,
        ))
    } else {
        None
    };
    let bid = match (&requested_copy, book_id) {
        (Some((_, copy_book, _)), Some(requested_book)) if *copy_book != requested_book => {
            return Err(CirculationError::Conflict(
                "copy does not belong to the requested book".into(),
            ));
        }
        (Some((_, copy_book, _)), _) => *copy_book,
        (None, Some(requested_book)) => requested_book,
        (None, None) => unreachable!("validated above"),
    };

    // A ready hold for this patron reserves a specific copy for pickup.
    let ready_hold = sqlx::query(
        "SELECT id, copy_id FROM holds WHERE book_id = ? AND patron_id = ? AND status = 'ready' LIMIT 1",
    )
    .bind(bid)
    .bind(patron_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db_err)?;
    let ready_hold_id: Option<i32> = ready_hold
        .as_ref()
        .map(|row| row.try_get(0).map_err(db_err))
        .transpose()?;
    let ready_hold_copy: Option<i32> = ready_hold
        .as_ref()
        .map(|row| row.try_get(1).map_err(db_err))
        .transpose()?
        .flatten();

    let (cid, bid, copy_status): (i32, i32, String) = if let Some(row) = requested_copy {
        row
    } else {
        let row = if let Some(hold_copy) = ready_hold_copy {
            sqlx::query("SELECT id, book_id, status FROM copies WHERE id = ? AND book_id = ?")
                .bind(hold_copy)
                .bind(bid)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db_err)?
                .ok_or_else(|| {
                    CirculationError::Conflict("ready hold has no reserved copy; ask staff".into())
                })?
        } else if ready_hold_id.is_some() {
            // Legacy ready holds created before copy_id was stored.
            sqlx::query(
                "SELECT id, book_id, status FROM copies WHERE book_id = ? AND status = 'on_hold' \
                 ORDER BY id LIMIT 1",
            )
            .bind(bid)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db_err)?
            .ok_or_else(|| {
                CirculationError::Conflict("ready hold has no reserved copy; ask staff".into())
            })?
        } else {
            sqlx::query(
                "SELECT id, book_id, status FROM copies WHERE book_id = ? AND status = 'available' \
                 AND NOT EXISTS (SELECT 1 FROM loans l WHERE l.copy_id = copies.id AND l.returned_at IS NULL) \
                 ORDER BY id LIMIT 1",
            )
            .bind(bid)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db_err)?
            .ok_or_else(|| {
                CirculationError::Conflict("no available copy for this book; place a hold".into())
            })?
        };
        (
            row.try_get(0).map_err(db_err)?,
            row.try_get(1).map_err(db_err)?,
            row.try_get(2).map_err(db_err)?,
        )
    };

    match copy_status.as_str() {
        "on_hold" => {
            let reserved_for_patron = ready_hold_id.is_some()
                && (ready_hold_copy.is_none() || ready_hold_copy == Some(cid));
            if !reserved_for_patron {
                return Err(CirculationError::Conflict(
                    "copy is reserved for a hold pickup".into(),
                ));
            }
        }
        "available" => {
            if let Some(hold_copy) = ready_hold_copy {
                if hold_copy != cid {
                    return Err(CirculationError::Conflict(
                        "your ready hold reserves a different copy".into(),
                    ));
                }
            }
            let reserved_by_other: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM holds WHERE copy_id = ? AND status = 'ready' AND patron_id != ?",
            )
            .bind(cid)
            .bind(patron_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db_err)?;
            if reserved_by_other > 0 {
                return Err(CirculationError::Conflict(
                    "copy is reserved for a hold pickup".into(),
                ));
            }
        }
        _ => return Err(CirculationError::Conflict("copy is not available".into())),
    }

    if let Some(hold_id) = ready_hold_id {
        sqlx::query("UPDATE holds SET status = 'fulfilled' WHERE id = ?")
            .bind(hold_id)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
    }

    let checked_out = now.to_rfc3339();
    let due_at = (now + ChronoDuration::days(LOAN_DAYS)).to_rfc3339();
    let result = sqlx::query(
        "INSERT INTO loans (copy_id, book_id, patron_id, checked_out_at, due_at, processed_by) \
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(cid)
    .bind(bid)
    .bind(patron_id)
    .bind(&checked_out)
    .bind(&due_at)
    .bind(processed_by)
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;
    let loan_id = result.last_insert_rowid() as i32;
    sqlx::query("UPDATE copies SET status = 'loaned' WHERE id = ?")
        .bind(cid)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;

    // Co-borrow edges with this patron's other loans inside the ±30-day window.
    let related = sqlx::query(
        "SELECT DISTINCT book_id FROM loans WHERE patron_id = ? AND book_id != ? \
         AND abs(julianday(checked_out_at) - julianday(?)) <= ?",
    )
    .bind(patron_id)
    .bind(bid)
    .bind(&checked_out)
    .bind(COBORROW_WINDOW_DAYS as f64)
    .fetch_all(&mut *tx)
    .await
    .map_err(db_err)?;
    let mut edges = Vec::new();
    for row in related {
        let other: i32 = row.try_get(0).map_err(db_err)?;
        let (a, b) = (bid.min(other), bid.max(other));
        let (weight, score) =
            record_coborrow_tx(&mut tx, a, b, &checked_out, half_life_days).await?;
        edges.push((a, b, weight, score));
    }

    tx.commit().await.map_err(db_err)?;
    let loan = get_loan(pool, loan_id)
        .await?
        .ok_or(CirculationError::NotFound("loan", loan_id))?;
    Ok(CheckoutResult { loan, edges })
}

async fn record_coborrow_tx(
    tx: &mut Transaction<'_, sqlx::Sqlite>,
    a: i32,
    b: i32,
    now: &str,
    half_life_days: f64,
) -> CResult<(u32, f64)> {
    let existing = sqlx::query(
        "SELECT weight, decayed_weight, last_coborrow_at FROM checkouts WHERE a = ? AND b = ?",
    )
    .bind(a)
    .bind(b)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db_err)?;
    if let Some(row) = existing {
        let weight: u32 = row.try_get(0).map_err(db_err)?;
        let old_score: f64 = row.try_get(1).map_err(db_err)?;
        let last: String = row.try_get(2).map_err(db_err)?;
        let elapsed_days = auth::parse_rfc3339(&last)
            .map(|dt| (auth::parse_rfc3339(now).unwrap_or(dt) - dt).num_seconds().max(0) as f64 / 86_400.0)
            .unwrap_or(0.0);
        let score = old_score * 0.5_f64.powf(elapsed_days / half_life_days.max(1.0)) + 1.0;
        let new_weight = weight.saturating_add(1);
        sqlx::query(
            "UPDATE checkouts SET weight = ?, decayed_weight = ?, last_coborrow_at = ? WHERE a = ? AND b = ?",
        )
        .bind(new_weight)
        .bind(score)
        .bind(now)
        .bind(a)
        .bind(b)
        .execute(&mut **tx)
        .await
        .map_err(db_err)?;
        Ok((new_weight, score))
    } else {
        sqlx::query(
            "INSERT INTO checkouts (a, b, weight, decayed_weight, last_coborrow_at) VALUES (?, ?, 1, 1.0, ?)",
        )
        .bind(a)
        .bind(b)
        .bind(now)
        .execute(&mut **tx)
        .await
        .map_err(db_err)?;
        Ok((1, 1.0))
    }
}

/// Return an active loan, assess overdue fines and promote the next hold.
pub async fn return_loan(
    pool: &SqlitePool,
    loan_id: i32,
    now: DateTime<Utc>,
) -> CResult<ReturnResult> {
    let mut tx = pool.begin().await.map_err(db_err)?;
    let row = sqlx::query("SELECT copy_id, book_id, due_at, returned_at FROM loans WHERE id = ?")
        .bind(loan_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_err)?
        .ok_or(CirculationError::NotFound("loan", loan_id))?;
    let copy_id: i32 = row.try_get(0).map_err(db_err)?;
    let book_id: i32 = row.try_get(1).map_err(db_err)?;
    let due_at: String = row.try_get(2).map_err(db_err)?;
    let returned: Option<String> = row.try_get(3).map_err(db_err)?;
    if returned.is_some() {
        return Err(CirculationError::Conflict("loan was already returned".into()));
    }
    let now_str = now.to_rfc3339();
    sqlx::query("UPDATE loans SET returned_at = ? WHERE id = ?")
        .bind(&now_str)
        .bind(loan_id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;

    let mut fine_amount = 0.0;
    if let Some(due) = auth::parse_rfc3339(&due_at) {
        let late_secs = (now - due).num_seconds();
        if late_secs > 0 {
            let days = ((late_secs as f64) / 86_400.0).ceil() as i64;
            fine_amount = (days as f64 * FINE_PER_DAY * 100.0).round() / 100.0;
            let patron: i32 = sqlx::query_scalar("SELECT patron_id FROM loans WHERE id = ?")
                .bind(loan_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db_err)?;
            sqlx::query(
                "INSERT INTO fines (patron_id, loan_id, amount, reason, assessed_at) VALUES (?, ?, ?, 'overdue', ?)",
            )
            .bind(patron)
            .bind(loan_id)
            .bind(fine_amount)
            .bind(&now_str)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }
    }

    // Promote the oldest waiting hold and reserve a copy for pickup.
    let ready: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM holds WHERE book_id = ? AND status = 'ready'",
    )
    .bind(book_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    let mut promoted_hold = None;
    if ready == 0 {
        let next = sqlx::query(
            "SELECT id FROM holds WHERE book_id = ? AND status = 'waiting' ORDER BY placed_at, id LIMIT 1",
        )
        .bind(book_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_err)?;
        if let Some(next) = next {
            let hold_id: i32 = next.try_get(0).map_err(db_err)?;
            let pickup = (now + ChronoDuration::days(HOLD_PICKUP_DAYS)).to_rfc3339();
            sqlx::query(
                "UPDATE holds SET status = 'ready', expires_at = ?, copy_id = ? WHERE id = ?",
            )
            .bind(&pickup)
            .bind(copy_id)
            .bind(hold_id)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
            sqlx::query("UPDATE copies SET status = 'on_hold' WHERE id = ?")
                .bind(copy_id)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
            promoted_hold = Some(hold_id);
        }
    }
    if promoted_hold.is_none() {
        sqlx::query("UPDATE copies SET status = 'available' WHERE id = ?")
            .bind(copy_id)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
    }

    tx.commit().await.map_err(db_err)?;
    let loan = get_loan(pool, loan_id)
        .await?
        .ok_or(CirculationError::NotFound("loan", loan_id))?;
    Ok(ReturnResult {
        loan,
        fine_amount,
        promoted_hold,
    })
}

/// Renew an active loan (max 2 renewals, blocked if anyone holds the book).
pub async fn renew_loan(
    pool: &SqlitePool,
    loan_id: i32,
    patron_id: Option<i32>,
    now: DateTime<Utc>,
) -> CResult<LoanRow> {
    let mut tx = pool.begin().await.map_err(db_err)?;
    let row = sqlx::query("SELECT book_id, patron_id, due_at, returned_at, renewal_count FROM loans WHERE id = ?")
        .bind(loan_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_err)?
        .ok_or(CirculationError::NotFound("loan", loan_id))?;
    let book_id: i32 = row.try_get(0).map_err(db_err)?;
    let owner: i32 = row.try_get(1).map_err(db_err)?;
    let due_at: String = row.try_get(2).map_err(db_err)?;
    let returned: Option<String> = row.try_get(3).map_err(db_err)?;
    let renewals: i32 = row.try_get(4).map_err(db_err)?;
    if returned.is_some() {
        return Err(CirculationError::Conflict("cannot renew a returned loan".into()));
    }
    if patron_id.is_some_and(|id| id != owner) {
        return Err(CirculationError::Conflict("not your loan".into()));
    }
    if renewals >= MAX_RENEWALS {
        return Err(CirculationError::Conflict("renewal limit reached".into()));
    }
    let holds: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM holds WHERE book_id = ? AND status IN ('waiting','ready')",
    )
    .bind(book_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    if holds > 0 {
        return Err(CirculationError::Conflict("cannot renew while holds exist".into()));
    }
    let base = auth::parse_rfc3339(&due_at).unwrap_or(now).max(now);
    sqlx::query("UPDATE loans SET due_at = ?, renewal_count = renewal_count + 1 WHERE id = ?")
        .bind((base + ChronoDuration::days(LOAN_DAYS)).to_rfc3339())
        .bind(loan_id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    get_loan(pool, loan_id)
        .await?
        .ok_or(CirculationError::NotFound("loan", loan_id))
}

pub async fn place_hold(
    pool: &SqlitePool,
    book_id: i32,
    patron_id: i32,
    now: DateTime<Utc>,
) -> CResult<HoldRow> {
    let mut tx = pool.begin().await.map_err(db_err)?;
    if sqlx::query_scalar::<_, i64>("SELECT count(*) FROM books WHERE id = ?")
        .bind(book_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db_err)?
        == 0
    {
        return Err(CirculationError::NotFound("book", book_id));
    }
    let patron = sqlx::query("SELECT status FROM users WHERE id = ?")
        .bind(patron_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_err)?
        .ok_or(CirculationError::NotFound("patron", patron_id))?;
    let status: String = patron.try_get(0).map_err(db_err)?;
    if status != "approved" {
        return Err(CirculationError::Conflict("account is not approved".into()));
    }
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM holds WHERE book_id = ? AND patron_id = ? AND status IN ('waiting','ready')",
    )
    .bind(book_id)
    .bind(patron_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    if active > 0 {
        return Err(CirculationError::Conflict("you already have an active hold on this book".into()));
    }
    let on_loan: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM loans WHERE book_id = ? AND patron_id = ? AND returned_at IS NULL",
    )
    .bind(book_id)
    .bind(patron_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    if on_loan > 0 {
        return Err(CirculationError::Conflict("you already have this book checked out".into()));
    }

    let queue: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM holds WHERE book_id = ? AND status IN ('waiting','ready')",
    )
    .bind(book_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    let now_str = now.to_rfc3339();
    let mut reserved_copy: Option<i32> = None;
    let status = if queue == 0 {
        let copy = sqlx::query(
            "SELECT id FROM copies WHERE book_id = ? AND status = 'available' \
             AND NOT EXISTS (SELECT 1 FROM loans l WHERE l.copy_id = copies.id AND l.returned_at IS NULL) \
             ORDER BY id LIMIT 1",
        )
        .bind(book_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_err)?;
        if let Some(copy) = copy {
            let copy_id: i32 = copy.try_get(0).map_err(db_err)?;
            sqlx::query("UPDATE copies SET status = 'on_hold' WHERE id = ?")
                .bind(copy_id)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
            reserved_copy = Some(copy_id);
            "ready"
        } else {
            "waiting"
        }
    } else {
        "waiting"
    };
    let expires = (status == "ready")
        .then(|| (now + ChronoDuration::days(HOLD_PICKUP_DAYS)).to_rfc3339());
    let result = sqlx::query(
        "INSERT INTO holds (book_id, patron_id, placed_at, expires_at, status, copy_id) \
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(book_id)
    .bind(patron_id)
    .bind(&now_str)
    .bind(expires)
    .bind(status)
    .bind(reserved_copy)
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;
    let hold_id = result.last_insert_rowid() as i32;
    tx.commit().await.map_err(db_err)?;
    list_holds(pool, Some(book_id), None, Some(patron_id), 0, 50)
        .await?
        .into_iter()
        .find(|h| h.id == hold_id)
        .ok_or(CirculationError::NotFound("hold", hold_id))
}

pub async fn cancel_hold(
    pool: &SqlitePool,
    hold_id: i32,
    patron_id: Option<i32>,
) -> CResult<bool> {
    let mut tx = pool.begin().await.map_err(db_err)?;
    let row = sqlx::query("SELECT book_id, patron_id, status, copy_id FROM holds WHERE id = ?")
        .bind(hold_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_err)?
        .ok_or(CirculationError::NotFound("hold", hold_id))?;
    let book_id: i32 = row.try_get(0).map_err(db_err)?;
    let owner: i32 = row.try_get(1).map_err(db_err)?;
    let status: String = row.try_get(2).map_err(db_err)?;
    let hold_copy: Option<i32> = row.try_get(3).map_err(db_err)?;
    if patron_id.is_some_and(|id| id != owner) {
        return Err(CirculationError::Conflict("not your hold".into()));
    }
    if status != "waiting" && status != "ready" {
        return Err(CirculationError::Conflict("hold is already closed".into()));
    }
    sqlx::query("UPDATE holds SET status = 'cancelled' WHERE id = ?")
        .bind(hold_id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    if status == "ready" {
        if let Some(copy_id) = hold_copy {
            sqlx::query("UPDATE copies SET status = 'available' WHERE id = ? AND status = 'on_hold'")
                .bind(copy_id)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
        } else {
            let copy = sqlx::query(
                "SELECT id FROM copies WHERE book_id = ? AND status = 'on_hold' ORDER BY id LIMIT 1",
            )
            .bind(book_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db_err)?;
            if let Some(copy) = copy {
                let copy_id: i32 = copy.try_get(0).map_err(db_err)?;
                sqlx::query("UPDATE copies SET status = 'available' WHERE id = ?")
                    .bind(copy_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db_err)?;
            }
        }
    }
    tx.commit().await.map_err(db_err)?;
    Ok(true)
}

/// Expire `ready` holds past their pickup deadline and release reserved copies.
pub async fn expire_stale_holds(pool: &SqlitePool, now: DateTime<Utc>) -> CResult<u64> {
    let rows = sqlx::query(
        "SELECT id, book_id, copy_id FROM holds WHERE status = 'ready' AND expires_at IS NOT NULL AND expires_at <= ?",
    )
    .bind(now.to_rfc3339())
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let mut count = 0;
    for row in rows {
        let id: i32 = row.try_get(0).map_err(db_err)?;
        let book_id: i32 = row.try_get(1).map_err(db_err)?;
        let hold_copy: Option<i32> = row.try_get(2).map_err(db_err)?;
        let mut tx = pool.begin().await.map_err(db_err)?;
        sqlx::query("UPDATE holds SET status = 'expired' WHERE id = ? AND status = 'ready'")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        if let Some(copy_id) = hold_copy {
            sqlx::query("UPDATE copies SET status = 'available' WHERE id = ? AND status = 'on_hold'")
                .bind(copy_id)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
        } else {
            let other_ready: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM holds WHERE book_id = ? AND status = 'ready'",
            )
            .bind(book_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db_err)?;
            if other_ready == 0 {
                sqlx::query(
                    "UPDATE copies SET status = 'available' WHERE id = \
                     (SELECT id FROM copies WHERE book_id = ? AND status = 'on_hold' ORDER BY id LIMIT 1)",
                )
                .bind(book_id)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
            }
        }
        tx.commit().await.map_err(db_err)?;
        count += 1;
    }
    Ok(count)
}

pub async fn settle_fine(
    pool: &SqlitePool,
    fine_id: i32,
    status: &str,
    staff_id: i32,
) -> CResult<bool> {
    let result = sqlx::query("UPDATE fines SET status = ?, paid_at = ?, paid_by = ? WHERE id = ? AND status = 'unpaid'")
        .bind(status)
        .bind((status == "paid").then(auth::now_rfc3339))
        .bind(staff_id)
        .bind(fine_id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(result.rows_affected() > 0)
}

pub async fn get_loan(pool: &SqlitePool, id: i32) -> CResult<Option<LoanRow>> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {LOAN_COLS} FROM loans l JOIN books b ON b.id = l.book_id \
         JOIN users u ON u.id = l.patron_id JOIN copies c ON c.id = l.copy_id WHERE l.id = ?"
    )))
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    row.map(map_loan).transpose().map_err(Into::into)
}

#[derive(Debug, Clone, Default)]
pub struct LoanFilter {
    pub status: Option<String>,
    pub patron_id: Option<i32>,
    pub book_id: Option<i32>,
    pub q: Option<String>,
    pub offset: i64,
    pub limit: i64,
}

pub async fn list_loans(pool: &SqlitePool, f: &LoanFilter) -> CResult<(Vec<LoanRow>, i64)> {
    let mut clauses: Vec<String> = Vec::new();
    let mut params: Vec<BindParam> = Vec::new();
    match f.status.as_deref() {
        Some("active") => clauses.push("l.returned_at IS NULL".into()),
        Some("returned") => clauses.push("l.returned_at IS NOT NULL".into()),
        Some("overdue") => {
            clauses.push("l.returned_at IS NULL AND l.due_at < ?".into());
            params.push(BindParam::Text(auth::now_rfc3339()));
        }
        _ => {}
    }
    if let Some(id) = f.patron_id {
        clauses.push("l.patron_id = ?".into());
        params.push(BindParam::Int(id));
    }
    if let Some(id) = f.book_id {
        clauses.push("l.book_id = ?".into());
        params.push(BindParam::Int(id));
    }
    if let Some(q) = f.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        clauses.push("(b.title LIKE ? OR u.display_name LIKE ? OR c.barcode LIKE ?)".into());
        let p = format!("%{q}%");
        params.push(BindParam::Text(p.clone()));
        params.push(BindParam::Text(p.clone()));
        params.push(BindParam::Text(p));
    }
    let where_sql = if clauses.is_empty() { String::new() } else { format!(" WHERE {}", clauses.join(" AND ")) };
    let mut count_q = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM loans l JOIN books b ON b.id = l.book_id \
         JOIN users u ON u.id = l.patron_id JOIN copies c ON c.id = l.copy_id{where_sql}"
    )));
    for param in &params {
        count_q = match param {
            BindParam::Text(v) => count_q.bind(v),
            BindParam::Int(v) => count_q.bind(*v),
        };
    }
    let total = count_q.fetch_one(pool).await.map_err(db_err)?;
    let mut query = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {LOAN_COLS} FROM loans l JOIN books b ON b.id = l.book_id \
         JOIN users u ON u.id = l.patron_id JOIN copies c ON c.id = l.copy_id{where_sql} \
         ORDER BY l.id DESC LIMIT ? OFFSET ?"
    )));
    for param in &params {
        query = match param {
            BindParam::Text(v) => query.bind(v),
            BindParam::Int(v) => query.bind(*v),
        };
    }
    let rows = query.bind(f.limit).bind(f.offset).fetch_all(pool).await.map_err(db_err)?;
    Ok((rows.into_iter().map(map_loan).collect::<CResult<Vec<_>>>()?, total))
}

pub async fn list_holds(
    pool: &SqlitePool,
    book_id: Option<i32>,
    status: Option<&str>,
    patron_id: Option<i32>,
    _offset: i64,
    limit: i64,
) -> CResult<Vec<HoldRow>> {
    let mut clauses: Vec<String> = Vec::new();
    let mut params: Vec<BindParam> = Vec::new();
    if let Some(id) = book_id {
        clauses.push("h.book_id = ?".into());
        params.push(BindParam::Int(id));
    }
    if let Some(id) = patron_id {
        clauses.push("h.patron_id = ?".into());
        params.push(BindParam::Int(id));
    }
    if let Some(s) = status {
        clauses.push("h.status = ?".into());
        params.push(BindParam::Text(s.into()));
    }
    let where_sql = if clauses.is_empty() { String::new() } else { format!(" WHERE {}", clauses.join(" AND ")) };
    let mut query = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {HOLD_COLS} FROM holds h JOIN books b ON b.id = h.book_id \
         JOIN users u ON u.id = h.patron_id{where_sql} \
         ORDER BY h.placed_at, h.id LIMIT ?"
    )));
    for param in &params {
        query = match param {
            BindParam::Text(v) => query.bind(v),
            BindParam::Int(v) => query.bind(*v),
        };
    }
    let rows = query.bind(limit).fetch_all(pool).await.map_err(db_err)?;
    Ok(rows
        .into_iter()
        .enumerate()
        .map(|(idx, row)| map_hold(row, idx as i32 + 1))
        .collect::<CResult<Vec<_>>>()?)
}

pub async fn list_fines(
    pool: &SqlitePool,
    patron_id: Option<i32>,
    status: Option<&str>,
    limit: i64,
) -> CResult<(Vec<FineRow>, f64)> {
    let mut clauses: Vec<String> = Vec::new();
    let mut binds: Vec<String> = Vec::new();
    let mut int_binds: Vec<i32> = Vec::new();
    if let Some(id) = patron_id {
        clauses.push("f.patron_id = ?".into());
        int_binds.push(id);
    }
    if let Some(s) = status {
        clauses.push("f.status = ?".into());
        binds.push(s.into());
    }
    let where_sql = if clauses.is_empty() { String::new() } else { format!(" WHERE {}", clauses.join(" AND ")) };
    let mut query = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {FINE_COLS} FROM fines f JOIN users u ON u.id = f.patron_id{where_sql} \
         ORDER BY f.id DESC LIMIT ?"
    )));
    for v in &int_binds { query = query.bind(v); }
    for v in &binds { query = query.bind(v); }
    let rows = query.bind(limit).fetch_all(pool).await.map_err(db_err)?;
    let items = rows.into_iter().map(map_fine).collect::<CResult<Vec<_>>>()?;
    let total_q = sqlx::query_scalar::<_, f64>(
        "SELECT CAST(COALESCE(sum(amount), 0.0) AS REAL) FROM fines WHERE status = 'unpaid' \
         AND (? IS NULL OR patron_id = ?)",
    )
    .bind(patron_id)
    .bind(patron_id);
    let total = total_q.fetch_one(pool).await.map_err(db_err)?;
    Ok((items, total))
}
