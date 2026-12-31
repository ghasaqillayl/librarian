//! Admin & staff routes: approvals, staff management and live cache refresh.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Router, extract::Query};
use chrono::Utc;
use serde_json::json;

use super::dto::{
    CacheStatusDto, CreateStaffRequest, UserDto, UserListQuery,
};
use super::error::AppError;
use super::extractors::{RequireAdmin, RequireStaff, SharedState};
use crate::appstate::AppState;
use crate::auth;
use crate::auth_db::{self, UserFilter};
use crate::db;

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/admin/users", get(list_users))
        .route("/api/admin/users/{id}/approve", post(approve_user))
        .route("/api/admin/users/{id}/reject", post(reject_user))
        .route("/api/admin/users/{id}/suspend", post(suspend_user))
        .route("/api/admin/users/{id}/reinstate", post(reinstate_user))
        .route("/api/admin/staff", get(list_staff).post(create_staff))
        .route("/api/cache/status", get(cache_status))
        .route("/api/admin/cache/refresh", post(refresh_cache_route))
}

async fn list_users(
    RequireStaff(_): RequireStaff,
    State(state): State<SharedState>,
    Query(q): Query<UserListQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    let filter = UserFilter {
        status: q.status,
        role: q.role,
        q: q.q,
        offset: q.offset.unwrap_or(0).max(0),
        limit: q.limit.unwrap_or(50).clamp(1, 100),
    };
    let (users, total) = auth_db::list_users(&state.pool, &filter).await?;
    Ok(Json(json!({
        "items": users.into_iter().map(UserDto::from).collect::<Vec<_>>(),
        "total": total,
        "offset": filter.offset,
        "limit": filter.limit,
    })))
}

async fn approve_user(
    RequireStaff(staff): RequireStaff,
    State(state): State<SharedState>,
    Path(id): Path<i32>,
) -> Result<Json<UserDto>, AppError> {
    let user = auth_db::get_user_by_id(&state.pool, id)
        .await?
        .ok_or(AppError::UserNotFound(id))?;
    if user.role != "patron" {
        return Err(AppError::Forbidden("only patron accounts are approved here"));
    }
    if user.status == "approved" {
        return Ok(Json(UserDto::from(user)));
    }
    let card = auth_db::next_card_number(&state.pool).await?;
    auth_db::assign_card_number(&state.pool, id, &card).await?;
    auth_db::set_status(&state.pool, id, "approved", Some(staff.user.id)).await?;
    let updated = auth_db::get_user_by_id(&state.pool, id)
        .await?
        .ok_or(AppError::UserNotFound(id))?;
    state.patron_trie.write().await.insert_with_popularity(
        updated.id,
        &format!("{} <{}>", updated.display_name, updated.email),
        0,
    );
    Ok(Json(UserDto::from(updated)))
}

async fn reject_user(
    RequireStaff(staff): RequireStaff,
    State(state): State<SharedState>,
    Path(id): Path<i32>,
) -> Result<Json<UserDto>, AppError> {
    if !auth_db::set_status(&state.pool, id, "rejected", Some(staff.user.id)).await? {
        return Err(AppError::UserNotFound(id));
    }
    Ok(Json(UserDto::from(
        auth_db::get_user_by_id(&state.pool, id)
            .await?
            .ok_or(AppError::UserNotFound(id))?,
    )))
}

async fn suspend_user(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<SharedState>,
    Path(id): Path<i32>,
) -> Result<Json<UserDto>, AppError> {
    if id == admin.user.id {
        return Err(AppError::Forbidden("cannot suspend yourself"));
    }
    if !auth_db::set_status(&state.pool, id, "suspended", Some(admin.user.id)).await? {
        return Err(AppError::UserNotFound(id));
    }
    let fresh = db::load_patron_trie(&state.pool).await?;
    *state.patron_trie.write().await = fresh;
    Ok(Json(UserDto::from(
        auth_db::get_user_by_id(&state.pool, id)
            .await?
            .ok_or(AppError::UserNotFound(id))?,
    )))
}

async fn reinstate_user(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<SharedState>,
    Path(id): Path<i32>,
) -> Result<Json<UserDto>, AppError> {
    if !auth_db::set_status(&state.pool, id, "approved", Some(admin.user.id)).await? {
        return Err(AppError::UserNotFound(id));
    }
    let fresh = db::load_patron_trie(&state.pool).await?;
    *state.patron_trie.write().await = fresh;
    Ok(Json(UserDto::from(
        auth_db::get_user_by_id(&state.pool, id)
            .await?
            .ok_or(AppError::UserNotFound(id))?,
    )))
}

async fn list_staff(
    RequireAdmin(_): RequireAdmin,
    State(state): State<SharedState>,
) -> Result<Json<Vec<UserDto>>, AppError> {
    let (users, _) = auth_db::list_users(
        &state.pool,
        &UserFilter {
            role: Some("staff".into()),
            limit: 100,
            ..Default::default()
        },
    )
    .await?;
    Ok(Json(users.into_iter().map(UserDto::from).collect()))
}

async fn create_staff(
    RequireAdmin(_): RequireAdmin,
    State(state): State<SharedState>,
    Json(req): Json<CreateStaffRequest>,
) -> Result<(StatusCode, Json<UserDto>), AppError> {
    let email = req.email.trim().to_lowercase();
    if email.len() < 3 || !email.contains('@') || !email.contains('.') {
        return Err(AppError::invalid("valid email address is required"));
    }
    let name = req.display_name.trim();
    if name.len() < 2 {
        return Err(AppError::invalid("display name must be at least 2 characters"));
    }
    auth::validate_password(&req.password, &email, name, 4)?;
    let hash = auth::hash_password(&req.password)
        .map_err(|e| AppError::Internal(format!("password hashing failed: {e}")))?;
    let user = auth_db::create_user(&state.pool, &email, name, &hash, "staff", "approved").await?;
    Ok((StatusCode::CREATED, Json(UserDto::from(user))))
}

async fn cache_status(State(state): State<SharedState>) -> Result<Json<CacheStatusDto>, AppError> {
    let (db_books, db_edges) = db::counts(&state.pool).await?;
    let catalog_stats = state.catalog.read().await.stats();
    let last_refresh = *state.last_refresh.read().await;
    Ok(Json(CacheStatusDto {
        last_refresh: last_refresh.map(|dt| dt.to_rfc3339()),
        version: state.refresh_version.load(std::sync::atomic::Ordering::SeqCst),
        db_books,
        catalog_books: catalog_stats.books,
        db_edges,
        catalog_edges: catalog_stats.graph_edges,
        stale: db_books as usize != catalog_stats.books
            || db_edges as usize != catalog_stats.graph_edges,
    }))
}

/// Rebuild co-borrow projections and all in-memory structures from SQLite.
pub async fn refresh_cache(state: &SharedState) -> Result<CacheStatusDto, AppError> {
    let _guard = state.write_lock.lock().await;
    let now = Utc::now();
    db::rebuild_checkouts_from_loans(&state.pool, state.half_life_days, now).await?;
    let fresh = db::load(&state.pool, 10_000).await?;
    let patrons = db::load_patron_trie(&state.pool).await?;
    *state.catalog.write().await = fresh;
    *state.patron_trie.write().await = patrons;
    *state.last_refresh.write().await = Some(now);
    state.refresh_version.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    state.clear_recommendation_cache().await;
    drop(_guard);
    cache_status(State(state.clone())).await.map(|Json(dto)| dto)
}

async fn refresh_cache_route(
    RequireStaff(_): RequireStaff,
    State(state): State<SharedState>,
) -> Result<Json<CacheStatusDto>, AppError> {
    Ok(Json(refresh_cache(&state).await?))
}
