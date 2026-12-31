//! Inventory and real circulation routes: copies, loans, returns, renewals,
//! holds/waitlists and fines.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Router, extract::Query as AxumQuery};
use chrono::Utc;
use serde_json::json;

use super::dto::{
    CheckoutRequest, CopyListQuery, CreateCopyRequest, FineListQuery, HoldListQuery,
    LoanListQuery, PlaceHoldRequest, UpdateCopyRequest,
};
use super::error::AppError;
use super::extractors::{AuthUser, RequireStaff, SharedState};
use crate::appstate::AppState;
use crate::circulation::{self, CopyFilter, LoanFilter};
use crate::db;

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/copies", get(list_copies).post(create_copy))
        .route("/api/copies/{id}", get(get_copy).patch(update_copy))
        .route("/api/circulation/checkout", post(checkout))
        .route("/api/circulation/returns/{loan_id}", post(return_loan))
        .route("/api/circulation/loans/{id}/renew", post(renew_loan))
        .route("/api/circulation/loans", get(list_loans))
        .route("/api/me/loans", get(my_loans))
        .route("/api/holds", get(list_holds).post(place_hold))
        .route("/api/holds/{id}", axum::routing::delete(cancel_hold))
        .route("/api/fines", get(list_fines))
        .route("/api/fines/{id}/pay", post(pay_fine))
        .route("/api/fines/{id}/waive", post(waive_fine))
}

fn clamp_list(offset: Option<i64>, limit: Option<i64>) -> (i64, i64) {
    (offset.unwrap_or(0).max(0), limit.unwrap_or(50).clamp(1, 100))
}

async fn list_copies(
    RequireStaff(_): RequireStaff,
    State(state): State<SharedState>,
    Query(q): Query<CopyListQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    let (offset, limit) = clamp_list(q.offset, q.limit);
    let (items, total) = circulation::list_copies(
        &state.pool,
        &CopyFilter {
            book_id: q.book_id,
            status: q.status,
            condition: q.condition,
            shelf: q.shelf,
            available: q.available,
            q: q.q,
            offset,
            limit,
        },
    )
    .await?;
    Ok(Json(json!({ "items": items, "total": total, "offset": offset, "limit": limit })))
}

async fn get_copy(
    RequireStaff(_): RequireStaff,
    State(state): State<SharedState>,
    Path(id): Path<i32>,
) -> Result<Json<circulation::CopyRow>, AppError> {
    Ok(Json(
        circulation::get_copy(&state.pool, id)
            .await?
            .ok_or(circulation::CirculationError::NotFound("copy", id))?,
    ))
}

async fn create_copy(
    RequireStaff(_): RequireStaff,
    State(state): State<SharedState>,
    Json(req): Json<CreateCopyRequest>,
) -> Result<(StatusCode, Json<circulation::CopyRow>), AppError> {
    let copy = circulation::add_copy(
        &state.pool,
        req.book_id,
        &req.barcode,
        &req.shelf,
        &req.condition,
        &req.status,
    )
    .await?;
    state.clear_recommendation_cache().await;
    Ok((StatusCode::CREATED, Json(copy)))
}

async fn update_copy(
    RequireStaff(_): RequireStaff,
    State(state): State<SharedState>,
    Path(id): Path<i32>,
    Json(req): Json<UpdateCopyRequest>,
) -> Result<Json<circulation::CopyRow>, AppError> {
    let copy = circulation::update_copy(
        &state.pool,
        id,
        req.shelf.as_deref(),
        req.condition.as_deref(),
        req.status.as_deref(),
    )
    .await?;
    Ok(Json(copy))
}

async fn checkout(
    RequireStaff(staff): RequireStaff,
    State(state): State<SharedState>,
    Json(req): Json<CheckoutRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let _guard = state.write_lock.lock().await;
    let now = Utc::now();
    let result = circulation::checkout(
        &state.pool,
        req.patron_id,
        req.copy_id,
        req.book_id,
        staff.user.id,
        state.half_life_days,
        now,
    )
    .await?;

    // Mirror co-borrow edges and popularity into the in-memory structures.
    {
        let mut catalog = state.catalog.write().await;
        for (a, b, weight, score) in &result.edges {
            let _ = catalog.record_checkout_timed(*a, *b, *weight, *score, Some(now));
        }
        catalog.bump_popularity(result.loan.book_id);
    }
    state.clear_recommendation_cache().await;
    let patrons = db::load_patron_trie(&state.pool).await?;
    *state.patron_trie.write().await = patrons;

    Ok(Json(json!({
        "loan": result.loan,
        "edges_recorded": result.edges.len(),
    })))
}

async fn return_loan(
    RequireStaff(_): RequireStaff,
    State(state): State<SharedState>,
    Path(loan_id): Path<i32>,
) -> Result<Json<serde_json::Value>, AppError> {
    let result = circulation::return_loan(&state.pool, loan_id, Utc::now()).await?;
    Ok(Json(json!({
        "loan": result.loan,
        "fine_amount": result.fine_amount,
        "promoted_hold": result.promoted_hold,
    })))
}

async fn renew_loan(
    auth_user: AuthUser,
    State(state): State<SharedState>,
    Path(id): Path<i32>,
) -> Result<Json<circulation::LoanRow>, AppError> {
    // Staff can renew any loan; patrons can only renew their own.
    let patron_id = if auth_user.is_staff() {
        None
    } else {
        Some(auth_user.user.id)
    };
    Ok(Json(
        circulation::renew_loan(&state.pool, id, patron_id, Utc::now()).await?,
    ))
}

async fn list_loans(
    RequireStaff(_): RequireStaff,
    State(state): State<SharedState>,
    Query(q): Query<LoanListQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    let (offset, limit) = clamp_list(q.offset, q.limit);
    let (items, total) = circulation::list_loans(
        &state.pool,
        &LoanFilter {
            status: q.status,
            patron_id: q.patron_id,
            book_id: q.book_id,
            q: q.q,
            offset,
            limit,
        },
    )
    .await?;
    Ok(Json(json!({ "items": items, "total": total, "offset": offset, "limit": limit })))
}

async fn my_loans(
    auth_user: AuthUser,
    State(state): State<SharedState>,
) -> Result<Json<Vec<circulation::LoanRow>>, AppError> {
    let (items, _) = circulation::list_loans(
        &state.pool,
        &LoanFilter {
            patron_id: Some(auth_user.user.id),
            limit: 100,
            ..Default::default()
        },
    )
    .await?;
    Ok(Json(items))
}

async fn place_hold(
    auth_user: AuthUser,
    State(state): State<SharedState>,
    Json(req): Json<PlaceHoldRequest>,
) -> Result<(StatusCode, Json<circulation::HoldRow>), AppError> {
    circulation::expire_stale_holds(&state.pool, Utc::now()).await?;
    let hold = circulation::place_hold(&state.pool, req.book_id, auth_user.user.id, Utc::now())
        .await?;
    Ok((StatusCode::CREATED, Json(hold)))
}

async fn list_holds(
    auth_user: AuthUser,
    State(state): State<SharedState>,
    AxumQuery(q): AxumQuery<HoldListQuery>,
) -> Result<Json<Vec<circulation::HoldRow>>, AppError> {
    circulation::expire_stale_holds(&state.pool, Utc::now()).await?;
    let patron_id = if auth_user.is_staff() {
        q.patron_id
    } else {
        Some(auth_user.user.id)
    };
    let (offset, limit) = clamp_list(q.offset, q.limit);
    Ok(Json(
        circulation::list_holds(
            &state.pool,
            q.book_id,
            q.status.as_deref(),
            patron_id,
            offset,
            limit,
        )
        .await?,
    ))
}

async fn cancel_hold(
    auth_user: AuthUser,
    State(state): State<SharedState>,
    Path(id): Path<i32>,
) -> Result<StatusCode, AppError> {
    let patron_id = if auth_user.is_staff() {
        None
    } else {
        Some(auth_user.user.id)
    };
    circulation::cancel_hold(&state.pool, id, patron_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_fines(
    auth_user: AuthUser,
    State(state): State<SharedState>,
    AxumQuery(q): AxumQuery<FineListQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    let patron_id = if auth_user.is_staff() {
        q.patron_id
    } else {
        Some(auth_user.user.id)
    };
    let (items, total_unpaid) =
        circulation::list_fines(&state.pool, patron_id, q.status.as_deref(), q.limit.unwrap_or(50).clamp(1, 100))
            .await?;
    Ok(Json(json!({ "items": items, "total_unpaid": total_unpaid })))
}

async fn pay_fine(
    RequireStaff(staff): RequireStaff,
    State(state): State<SharedState>,
    Path(id): Path<i32>,
) -> Result<Json<serde_json::Value>, AppError> {
    let ok = circulation::settle_fine(&state.pool, id, "paid", staff.user.id).await?;
    if !ok {
        return Err(AppError::Circulation(circulation::CirculationError::NotFound("fine", id)));
    }
    Ok(Json(json!({ "id": id, "status": "paid" })))
}

async fn waive_fine(
    RequireStaff(staff): RequireStaff,
    State(state): State<SharedState>,
    Path(id): Path<i32>,
) -> Result<Json<serde_json::Value>, AppError> {
    let ok = circulation::settle_fine(&state.pool, id, "waived", staff.user.id).await?;
    if !ok {
        return Err(AppError::Circulation(circulation::CirculationError::NotFound("fine", id)));
    }
    Ok(Json(json!({ "id": id, "status": "waived" })))
}
