//! Analytics routes (staff/admin only).

use std::sync::Arc;

use axum::Json;
use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Router, extract::Query as AxumQuery};

use super::dto::AnalyticsQuery;
use super::error::AppError;
use super::extractors::{RequireStaff, SharedState};
use crate::analytics;
use crate::appstate::AppState;

fn days(days: Option<i64>) -> i64 {
    days.unwrap_or(30).clamp(1, 365)
}

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/analytics", get(full))
        .route("/api/analytics/timeseries", get(timeseries))
        .route("/api/analytics/top-books", get(top_books))
        .route("/api/analytics/recent-coborrows", get(recent_coborrows))
}

async fn full(
    RequireStaff(_): RequireStaff,
    State(state): State<SharedState>,
    Query(q): Query<AnalyticsQuery>,
) -> Result<Json<analytics::AnalyticsResponse>, AppError> {
    let last_refresh = state.last_refresh.read().await.map(|dt| dt.to_rfc3339());
    Ok(Json(analytics::full(&state.pool, days(q.days), last_refresh).await?))
}

async fn timeseries(
    RequireStaff(_): RequireStaff,
    State(state): State<SharedState>,
    Query(q): Query<AnalyticsQuery>,
) -> Result<Json<Vec<analytics::TimePoint>>, AppError> {
    Ok(Json(analytics::timeseries(&state.pool, days(q.days)).await?))
}

async fn top_books(
    RequireStaff(_): RequireStaff,
    State(state): State<SharedState>,
    AxumQuery(q): AxumQuery<AnalyticsQuery>,
) -> Result<Json<Vec<analytics::TopBook>>, AppError> {
    Ok(Json(analytics::top_books(&state.pool, 20, Some(days(q.days))).await?))
}

async fn recent_coborrows(
    RequireStaff(_): RequireStaff,
    State(state): State<SharedState>,
    AxumQuery(q): AxumQuery<AnalyticsQuery>,
) -> Result<Json<Vec<analytics::RecentCoborrow>>, AppError> {
    Ok(Json(
        analytics::recent_coborrows(&state.pool, days(q.days), 20).await?,
    ))
}
