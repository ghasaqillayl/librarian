//! Deterministic demo circulation seeding: patrons, copies, real loans spread
//! over the past year (with a recency bias), holds and fines, followed by a
//! time-decayed co-borrow rebuild from those loans.

use chrono::{Duration as ChronoDuration, Utc};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use sqlx::SqlitePool;

use crate::auth;
use crate::circulation;
use crate::db;
use crate::errors::{LibrarianError, Result};
use crate::structs::graph::DEFAULT_HALF_LIFE_DAYS;

pub struct DemoReport {
    pub patrons: usize,
    pub copies: usize,
    pub books_with_copies: usize,
    pub loans: usize,
    pub returned: usize,
    pub active: usize,
    pub overdue: usize,
    pub holds: usize,
    pub fines: usize,
    pub edges: usize,
}

const SHELVES: &[&str] = &["A1", "A2", "B1", "B2", "C1", "C2", "D1", "D2", "E1", "E2"];
const CONDITIONS: &[&str] = &["new", "good", "good", "good", "fair", "fair", "poor"];
const FIRST_NAMES: &[&str] = &[
    "Alice", "Ben", "Chloe", "David", "Elena", "Farid", "Grace", "Hassan", "Ivy", "Jonas",
    "Kira", "Liam", "Maya", "Noah", "Olivia", "Priya", "Quinn", "Rosa", "Sam", "Tara", "Uma",
    "Victor", "Wendy", "Xander", "Yara", "Zane",
];
const LAST_NAMES: &[&str] = &[
    "Achebe", "Bello", "Chen", "Diaz", "Evans", "Farouk", "Garcia", "Hughes", "Ibrahim",
    "Jensen", "Khan", "Lopez", "Mensah", "Nakamura", "Okafor", "Patel", "Quintero", "Rahman",
    "Silva", "Turner", "Ueda", "Vargas", "Walker", "Xu", "Young", "Zhou",
];

fn db_err(e: sqlx::Error) -> LibrarianError {
    LibrarianError::Database(e.to_string())
}

pub async fn seed_demo_circulation(
    pool: &SqlitePool,
    patron_count: usize,
    book_count: usize,
    rng_seed: u64,
) -> Result<DemoReport> {
    let mut rng = StdRng::seed_from_u64(rng_seed);
    let now = Utc::now();
    let cat = db::load(pool, 10_000).await?;
    let all_ids: Vec<i32> = cat.books_ids_sorted();

    // 1. Demo patrons (approved, card numbers, unusable hashed password).
    let password_hash = auth::hash_password("demo-account-not-for-login")
        .map_err(|e| LibrarianError::Database(e))?;
    let mut patron_ids: Vec<i32> = Vec::new();
    let existing_patrons: Vec<i32> = sqlx::query_scalar(
        "SELECT id FROM users WHERE role = 'patron' AND status = 'approved' ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    patron_ids.extend(existing_patrons);

    let mut created_patrons = 0;
    if patron_ids.is_empty() {
        for i in 0..patron_count {
            let first = FIRST_NAMES[i % FIRST_NAMES.len()];
            let last = LAST_NAMES[(i / FIRST_NAMES.len() + i) % LAST_NAMES.len()];
            let name = format!("{first} {last}");
            let email = format!("patron{i:03}@library.local");
            let card = format!("LIB-P-{:06}", i + 1);
            let created = auth::now_rfc3339();
            let result = sqlx::query(
                "INSERT INTO users (email, display_name, password_hash, role, status, card_number, created_at, approved_at) \
                 VALUES (?, ?, ?, 'patron', 'approved', ?, ?, ?)",
            )
            .bind(&email)
            .bind(&name)
            .bind(&password_hash)
            .bind(&card)
            .bind(&created)
            .bind(&created)
            .execute(pool)
            .await
            .map_err(db_err)?;
            patron_ids.push(result.last_insert_rowid() as i32);
            created_patrons += 1;
        }
    }

    // 2. Select up to `book_count` books spread evenly across the catalogue.
    let selected: Vec<i32> = if all_ids.len() <= book_count {
        all_ids.clone()
    } else {
        (0..book_count)
            .map(|i| all_ids[i * all_ids.len() / book_count])
            .collect()
    };

    // 3. Copies: 1–3 per selected book (only if no copies exist yet).
    let existing_copies: i64 = sqlx::query_scalar("SELECT count(*) FROM copies")
        .fetch_one(pool)
        .await
        .map_err(db_err)?;
    let mut copies_created = 0;
    if existing_copies == 0 {
        let mut barcode = 1u64;
        let mut tx = pool.begin().await.map_err(db_err)?;
        for &book_id in &selected {
            let n = match rng.gen_range(0..10) {
                0..=3 => 1,
                4..=7 => 2,
                _ => 3,
            };
            for copy_n in 0..n {
                let barcode_str = format!("LIB-{:08}", barcode);
                barcode += 1;
                let shelf = SHELVES[rng.gen_range(0..SHELVES.len())];
                let condition = CONDITIONS[(rng.gen_range(0..CONDITIONS.len()) + copy_n) % CONDITIONS.len()];
                let acquired = (now - ChronoDuration::days(rng.gen_range(30..1500))).to_rfc3339();
                sqlx::query(
                    "INSERT INTO copies (book_id, barcode, shelf, condition, status, acquired_at) VALUES (?, ?, ?, ?, 'available', ?)",
                )
                .bind(book_id)
                .bind(&barcode_str)
                .bind(shelf)
                .bind(condition)
                .bind(&acquired)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
                copies_created += 1;
            }
        }
        tx.commit().await.map_err(db_err)?;
    }

    // 4. Real loans across the past 12 months with a recency bias.
    let mut loans_created = 0usize;
    let mut returned = 0usize;
    let mut active = 0usize;
    let mut overdue = 0usize;
    let mut fines_created = 0usize;
    if patron_ids.is_empty() || selected.is_empty() {
        return Ok(DemoReport {
            patrons: created_patrons,
            copies: copies_created,
            books_with_copies: selected.len(),
            loans: 0,
            returned: 0,
            active: 0,
            overdue: 0,
            holds: 0,
            fines: 0,
            edges: 0,
        });
    }

    // Per-patron loan batches to guarantee co-borrow pairs inside the window.
    let total_batches = 900usize;
    let mut tx = pool.begin().await.map_err(db_err)?;
    for _batch in 0..total_batches {
        // Recency bias: squared uniform favours recent dates (0..364 days ago).
        let u: f64 = rng.r#gen();
        let days_ago = (u * u * 364.0) as i64;
        let checkout_at = now - ChronoDuration::days(days_ago) - ChronoDuration::hours(rng.gen_range(0..12));
        let patron = patron_ids[rng.gen_range(0..patron_ids.len())];
        let batch_size = match rng.gen_range(0..10) {
            0..=5 => 2,
            6..=8 => 3,
            _ => 4,
        };
        for _ in 0..batch_size {
            // Pick an available copy (avoid duplicate active loan on one copy).
            let copy = sqlx::query_as::<_, (i32, i32)>(
                "SELECT id, book_id FROM copies \
                 WHERE status = 'available' \
                   AND book_id != ? \
                   AND id NOT IN (SELECT copy_id FROM loans WHERE returned_at IS NULL) \
                   AND id NOT IN (SELECT copy_id FROM loans WHERE patron_id = ? AND checked_out_at > ?) \
                 ORDER BY random() LIMIT 1",
            )
            .bind(0)
            .bind(patron)
            .bind((checkout_at - ChronoDuration::days(30)).to_rfc3339())
            .fetch_optional(&mut *tx)
            .await
            .map_err(db_err)?;
            let Some((copy_id, book_id)) = copy else { continue };

            // Avoid the same patron borrowing the same book twice in a batch.
            let already: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM loans WHERE patron_id = ? AND book_id = ? AND checked_out_at > ?",
            )
            .bind(patron)
            .bind(book_id)
            .bind((checkout_at - ChronoDuration::days(30)).to_rfc3339())
            .fetch_one(&mut *tx)
            .await
            .map_err(db_err)?;
            if already > 0 {
                continue;
            }

            let due_at = checkout_at + ChronoDuration::days(circulation::LOAN_DAYS);
            let is_recent = days_ago < 5;
            let return_kind = rng.gen_range(0..10);
            let (ret_at, was_returned): (Option<String>, bool) = if is_recent && return_kind < 5 {
                (None, false)
            } else if return_kind < 8 {
                // Returned on time.
                (
                    Some((checkout_at + ChronoDuration::days(rng.gen_range(1..=14))).to_rfc3339()),
                    true,
                )
            } else if return_kind == 8 {
                // Returned late.
                (
                    Some((due_at + ChronoDuration::days(rng.gen_range(1..=12))).to_rfc3339()),
                    true,
                )
            } else {
                // Still out (some of these are overdue if older).
                (None, false)
            };
            sqlx::query(
                "INSERT INTO loans (copy_id, book_id, patron_id, checked_out_at, due_at, returned_at, renewal_count) \
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(copy_id)
            .bind(book_id)
            .bind(patron)
            .bind(checkout_at.to_rfc3339())
            .bind(due_at.to_rfc3339())
            .bind(&ret_at)
            .bind(if rng.gen_range(0..10) == 0 { 1 } else { 0 })
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
            let loan_id = sqlx::query_scalar::<_, i32>("SELECT last_insert_rowid()")
                .fetch_one(&mut *tx)
                .await
                .map_err(db_err)?;
            loans_created += 1;
            if was_returned {
                returned += 1;
                let returned_dt = ret_at.as_deref().and_then(auth::parse_rfc3339).unwrap_or(now);
                if returned_dt > due_at {
                    let late_days = (returned_dt - due_at).num_days().max(1);
                    let amount = (late_days as f64 * circulation::FINE_PER_DAY * 100.0).round() / 100.0;
                    sqlx::query(
                        "INSERT INTO fines (patron_id, loan_id, amount, reason, assessed_at, status) \
                         VALUES (?, ?, ?, 'overdue', ?, ?)",
                    )
                    .bind(patron)
                    .bind(loan_id)
                    .bind(amount)
                    .bind(returned_dt.to_rfc3339())
                    .bind(if rng.gen_range(0..2) == 0 { "paid" } else { "unpaid" })
                    .execute(&mut *tx)
                    .await
                    .map_err(db_err)?;
                    fines_created += 1;
                }
            } else {
                active += 1;
                if due_at < now {
                    overdue += 1;
                }
                sqlx::query("UPDATE copies SET status = 'loaned' WHERE id = ?")
                    .bind(copy_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db_err)?;
            }
        }
    }
    tx.commit().await.map_err(db_err)?;

    // 5. A handful of active holds (some waiting, some ready).
    let mut holds_created = 0usize;
    for _ in 0..25 {
        let book_id = selected[rng.gen_range(0..selected.len())];
        let patron_id = patron_ids[rng.gen_range(0..patron_ids.len())];
        let placed = (now - ChronoDuration::days(rng.gen_range(1..10))).to_rfc3339();
        let exists: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM holds WHERE book_id = ? AND patron_id = ? AND status IN ('waiting','ready')",
        )
        .bind(book_id)
        .bind(patron_id)
        .fetch_one(pool)
        .await
        .map_err(db_err)?;
        if exists > 0 {
            continue;
        }
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM holds WHERE book_id = ? AND status IN ('waiting','ready')",
        )
        .bind(book_id)
        .fetch_one(pool)
        .await
        .map_err(db_err)?;
        let mut reserved_copy: Option<i32> = None;
        let (status, expires): (&str, Option<String>) = if waiting == 0 && rng.gen_range(0..2) == 0 {
            let reserved = sqlx::query_as::<_, (i32,)>(
                "SELECT id FROM copies WHERE book_id = ? AND status = 'available' \
                 AND NOT EXISTS (SELECT 1 FROM loans l WHERE l.copy_id = copies.id AND l.returned_at IS NULL) \
                 ORDER BY id LIMIT 1",
            )
            .bind(book_id)
            .fetch_optional(pool)
            .await
            .map_err(db_err)?;
            if let Some((copy_id,)) = reserved {
                sqlx::query("UPDATE copies SET status = 'on_hold' WHERE id = ?")
                    .bind(copy_id)
                    .execute(pool)
                    .await
                    .map_err(db_err)?;
                reserved_copy = Some(copy_id);
                ("ready", Some((now + ChronoDuration::days(circulation::HOLD_PICKUP_DAYS)).to_rfc3339()))
            } else {
                ("waiting", None)
            }
        } else {
            ("waiting", None)
        };
        sqlx::query(
            "INSERT INTO holds (book_id, patron_id, placed_at, expires_at, status, copy_id) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(book_id)
        .bind(patron_id)
        .bind(&placed)
        .bind(expires)
        .bind(status)
        .bind(reserved_copy)
        .execute(pool)
        .await
        .map_err(db_err)?;
        holds_created += 1;
    }

    // 6. Rebuild the time-aware co-borrow projection from real loans.
    let edges = db::rebuild_checkouts_from_loans(pool, DEFAULT_HALF_LIFE_DAYS, now).await?;

    Ok(DemoReport {
        patrons: created_patrons.max(patron_ids.len()),
        copies: copies_created,
        books_with_copies: selected.len(),
        loans: loans_created,
        returned,
        active,
        overdue,
        holds: holds_created,
        fines: fines_created,
        edges,
    })
}


