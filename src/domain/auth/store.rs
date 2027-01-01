//! SQLite queries for users, sessions and signup email-verification challenges.
//! (Internal columns keep the historical `two_factor_*` names.)

use chrono::{Duration as ChronoDuration, Utc};
use sqlx::{Row, SqlitePool};

use crate::auth;
use crate::errors::{LibrarianError, Result};

#[derive(Debug, Clone)]
pub struct UserRecord {
    pub id: i32,
    pub email: String,
    pub display_name: String,
    pub password_hash: String,
    pub role: String,
    pub status: String,
    pub card_number: Option<String>,
    pub created_at: String,
}

#[derive(Debug)]
pub enum TwoFaOutcome {
    Ok,
    Invalid,
    Expired,
    TooManyAttempts,
}

fn db_err(e: sqlx::Error) -> LibrarianError {
    LibrarianError::Database(e.to_string())
}

fn map_user(row: sqlx::sqlite::SqliteRow) -> Result<UserRecord> {
    Ok(UserRecord {
        id: row.try_get(0).map_err(db_err)?,
        email: row.try_get(1).map_err(db_err)?,
        display_name: row.try_get(2).map_err(db_err)?,
        password_hash: row.try_get(3).map_err(db_err)?,
        role: row.try_get(4).map_err(db_err)?,
        status: row.try_get(5).map_err(db_err)?,
        card_number: row.try_get(6).map_err(db_err)?,
        created_at: row.try_get(7).map_err(db_err)?,
    })
}

const USER_COLS: &str =
    "id, email, display_name, password_hash, role, status, card_number, created_at";

/// Create a user with an Argon2id password hash.
pub async fn create_user(
    pool: &SqlitePool,
    email: &str,
    display_name: &str,
    password_hash: &str,
    role: &str,
    status: &str,
) -> Result<UserRecord> {
    let email = email.trim().to_lowercase();
    let name = display_name.trim();
    let now = auth::now_rfc3339();
    let result = sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO users (email, display_name, password_hash, role, status, created_at) \
         VALUES (?, ?, ?, ?, ?, ?)"
    )))
    .bind(&email)
    .bind(name)
    .bind(password_hash)
    .bind(role)
    .bind(status)
    .bind(&now)
    .execute(pool)
    .await
    .map_err(|e| {
        if e.to_string().contains("UNIQUE constraint failed: users.email") {
            LibrarianError::Database("email_taken".into())
        } else {
            db_err(e)
        }
    })?;
    get_user_by_id(pool, result.last_insert_rowid() as i32)
        .await?
        .ok_or_else(|| LibrarianError::Database("user creation failed".into()))
}

pub async fn get_user_by_email(pool: &SqlitePool, email: &str) -> Result<Option<UserRecord>> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {USER_COLS} FROM users WHERE email = ? COLLATE NOCASE"
    )))
    .bind(email.trim())
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    row.map(map_user).transpose()
}

pub async fn get_user_by_id(pool: &SqlitePool, id: i32) -> Result<Option<UserRecord>> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!("SELECT {USER_COLS} FROM users WHERE id = ?")))
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?;
    row.map(map_user).transpose()
}

#[derive(Debug, Clone, Default)]
pub struct UserFilter {
    pub status: Option<String>,
    pub role: Option<String>,
    pub q: Option<String>,
    pub offset: i64,
    pub limit: i64,
}

pub async fn list_users(pool: &SqlitePool, filter: &UserFilter) -> Result<(Vec<UserRecord>, i64)> {
    let mut where_clauses: Vec<String> = Vec::new();
    let mut binds: Vec<String> = Vec::new();
    if let Some(status) = &filter.status {
        where_clauses.push("status = ?".into());
        binds.push(status.clone());
    }
    if let Some(role) = &filter.role {
        where_clauses.push("role = ?".into());
        binds.push(role.clone());
    }
    if let Some(q) = filter.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        where_clauses.push("(email LIKE ? OR display_name LIKE ? OR card_number LIKE ?)".into());
        let pattern = format!("%{q}%");
        binds.push(pattern.clone());
        binds.push(pattern.clone());
        binds.push(pattern);
    }
    let where_sql = if where_clauses.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", where_clauses.join(" AND "))
    };

    let count_sql = format!("SELECT count(*) FROM users{where_sql}");
    let mut count_q = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(count_sql));
    for b in &binds {
        count_q = count_q.bind(b);
    }
    let total: i64 = count_q.fetch_one(pool).await.map_err(db_err)?;

    let list_sql = format!(
        "SELECT {USER_COLS} FROM users{where_sql} ORDER BY id LIMIT ? OFFSET ?"
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(list_sql));
    for b in &binds {
        query = query.bind(b);
    }
    let rows = query
        .bind(filter.limit)
        .bind(filter.offset)
        .fetch_all(pool)
        .await
        .map_err(db_err)?;
    Ok((rows.into_iter().map(map_user).collect::<Result<Vec<_>>>()?, total))
}

/// Issue a 6-digit code for a pending signup; printed to the server console.
pub async fn set_2fa_challenge(pool: &SqlitePool, email: &str) -> Result<String> {
    let code = auth::generate_2fa_code();
    let hash = auth::sha256_hex(&code);
    let expires = (Utc::now() + ChronoDuration::minutes(auth::TWOFA_TTL_MINUTES)).to_rfc3339();
    sqlx::query(
        "UPDATE users SET two_factor_code_hash = ?, two_factor_expires_at = ?, two_factor_attempts = 0 \
         WHERE email = ? COLLATE NOCASE AND status = 'pending'",
    )
    .bind(hash)
    .bind(expires)
    .bind(email.trim())
    .execute(pool)
    .await
    .map_err(db_err)?;
    tracing::info!("Signup verification code for {}: {}", email.trim(), code);
    Ok(code)
}

/// Verify a signup email-verification code in a transaction so attempts cannot race.
pub async fn verify_2fa_challenge(pool: &SqlitePool, email: &str, code: &str) -> Result<TwoFaOutcome> {
    let mut tx = pool.begin().await.map_err(db_err)?;
    let row = sqlx::query(
        "SELECT id, two_factor_code_hash, two_factor_expires_at, two_factor_attempts \
         FROM users WHERE email = ? COLLATE NOCASE AND status = 'pending'",
    )
    .bind(email.trim())
    .fetch_optional(&mut *tx)
    .await
    .map_err(db_err)?;
    let Some(row) = row else {
        return Ok(TwoFaOutcome::Invalid);
    };
    let id: i32 = row.try_get(0).map_err(db_err)?;
    let expected: Option<String> = row.try_get(1).map_err(db_err)?;
    let expires: Option<String> = row.try_get(2).map_err(db_err)?;
    let attempts: i32 = row.try_get(3).map_err(db_err)?;

    let outcome = if attempts >= auth::TWOFA_MAX_ATTEMPTS {
        TwoFaOutcome::TooManyAttempts
    } else if expected.is_none() || expires.is_none() {
        TwoFaOutcome::Expired
    } else if auth::parse_rfc3339(expires.as_deref().unwrap())
        .is_none_or(|exp| exp < Utc::now())
    {
        TwoFaOutcome::Expired
    } else {
        let supplied = auth::sha256_hex(code);
        let exp_hash = expected.unwrap();
        // Constant-time comparison of equal-length hex digests.
        let mut diff = 0u8;
        for (a, b) in supplied.as_bytes().iter().zip(exp_hash.as_bytes()) {
            diff |= a ^ b;
        }
        if supplied.len() == exp_hash.len() && diff == 0 {
            TwoFaOutcome::Ok
        } else {
            TwoFaOutcome::Invalid
        }
    };

    match outcome {
        TwoFaOutcome::Ok => {
            sqlx::query(
                "UPDATE users SET two_factor_code_hash = NULL, two_factor_expires_at = NULL, \
                 two_factor_attempts = 0 WHERE id = ?",
            )
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }
        TwoFaOutcome::Invalid => {
            sqlx::query("UPDATE users SET two_factor_attempts = two_factor_attempts + 1 WHERE id = ?")
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
        }
        _ => {}
    }
    tx.commit().await.map_err(db_err)?;
    Ok(outcome)
}

pub async fn create_session(pool: &SqlitePool, user_id: i32) -> Result<String> {
    let token = auth::new_session_token();
    let hash = auth::sha256_hex(&token);
    let now = Utc::now();
    sqlx::query("INSERT INTO sessions (token_hash, user_id, created_at, expires_at) VALUES (?, ?, ?, ?)")
        .bind(hash)
        .bind(user_id)
        .bind(now.to_rfc3339())
        .bind((now + ChronoDuration::days(auth::SESSION_DAYS)).to_rfc3339())
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(token)
}

pub async fn session_user(pool: &SqlitePool, token: &str) -> Result<Option<UserRecord>> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT u.id, u.email, u.display_name, u.password_hash, u.role, u.status, u.card_number, u.created_at \
         FROM sessions s JOIN users u ON u.id = s.user_id \
         WHERE s.token_hash = ? AND s.expires_at > ?"
    )))
    .bind(auth::sha256_hex(token))
    .bind(auth::now_rfc3339())
    .fetch_optional(pool)
    .await
    .map_err(db_err)?;
    row.map(map_user).transpose()
}

pub async fn delete_session(pool: &SqlitePool, token: &str) -> Result<()> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
        .bind(auth::sha256_hex(token))
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub async fn delete_sessions_for_user(pool: &SqlitePool, user_id: i32) -> Result<()> {
    sqlx::query("DELETE FROM sessions WHERE user_id = ?")
        .bind(user_id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub async fn set_status(
    pool: &SqlitePool,
    user_id: i32,
    status: &str,
    approved_by: Option<i32>,
) -> Result<bool> {
    let approved_at = (status == "approved").then(auth::now_rfc3339);
    let result = sqlx::query(
        "UPDATE users SET status = ?, approved_at = COALESCE(?, approved_at), approved_by = COALESCE(?, approved_by) \
         WHERE id = ?",
    )
    .bind(status)
    .bind(approved_at)
    .bind(approved_by)
    .bind(user_id)
    .execute(pool)
    .await
    .map_err(db_err)?;
    if status == "suspended" || status == "rejected" {
        delete_sessions_for_user(pool, user_id).await?;
    }
    Ok(result.rows_affected() > 0)
}

pub async fn assign_card_number(pool: &SqlitePool, user_id: i32, card: &str) -> Result<()> {
    sqlx::query("UPDATE users SET card_number = ? WHERE id = ? AND card_number IS NULL")
        .bind(card)
        .bind(user_id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub async fn next_card_number(pool: &SqlitePool) -> Result<String> {
    let max_id: i64 = sqlx::query_scalar("SELECT COALESCE(max(id), 0) FROM users")
        .fetch_one(pool)
        .await
        .map_err(db_err)?;
    Ok(format!("LIB-P-{:06}", max_id + 1))
}

/// Background cleaner helper: remove expired sessions and stale signup verification challenges.
pub async fn clean_expired(pool: &SqlitePool) -> Result<u64> {
    let now = auth::now_rfc3339();
    let sessions = sqlx::query("DELETE FROM sessions WHERE expires_at <= ?")
        .bind(&now)
        .execute(pool)
        .await
        .map_err(db_err)?
        .rows_affected();
    let codes = sqlx::query(
        "UPDATE users SET two_factor_code_hash = NULL, two_factor_expires_at = NULL \
         WHERE two_factor_expires_at IS NOT NULL AND two_factor_expires_at <= ?",
    )
    .bind(&now)
    .execute(pool)
    .await
    .map_err(db_err)?
    .rows_affected();
    Ok(sessions + codes)
}
