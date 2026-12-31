//! HTTP server: startup wiring, shared state, CORS, rate limiting and cleaner.

pub mod admin_routes;
pub mod analytics_routes;
pub mod auth_routes;
pub mod circulation_routes;
pub mod dto;
pub mod error;
pub mod extractors;
pub mod routes;

use std::error::Error;
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::http::{HeaderName, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use serde_json::json;
use tokio::net::TcpListener;
use tower_governor::{GovernorLayer, governor::GovernorConfigBuilder};
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use crate::appstate::AppState;
use crate::auth_db;
use crate::circulation;
use crate::db;

pub const DEFAULT_BIND: &str = "127.0.0.1:3000";
const CAPACITY: usize = 10_000;

pub type BoxError = Box<dyn Error + Send + Sync>;

/// Connect to SQLite, run migrations and load the in-memory catalogue once.
pub async fn build_state() -> Result<Arc<AppState>, BoxError> {
    let pool = db::connect().await?;
    let catalog = db::load(&pool, CAPACITY).await?;
    let patron_trie = db::load_patron_trie(&pool).await?;
    Ok(Arc::new(AppState::new(pool, catalog, patron_trie)))
}

fn cors_layer() -> CorsLayer {
    let origins: Vec<HeaderValue> = std::env::var("FRONTEND_ORIGIN")
        .unwrap_or_else(|_| "http://localhost:5173,http://127.0.0.1:5173".into())
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter_map(|s| HeaderValue::from_str(s).ok())
        .collect();
    CorsLayer::new()
        .allow_origin(origins)
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([HeaderName::from_static("content-type")])
        .max_age(Duration::from_secs(600))
}

/// Start the HTTP server on `bind` (for example `127.0.0.1:3000`).
pub async fn serve(bind: &str) -> Result<(), BoxError> {
    init_tracing();
    let state = build_state().await?;

    // IP-keyed token bucket on auth routes: 10 attempts / ~15 min.
    let mut builder = GovernorConfigBuilder::default();
    builder.per_second(90).burst_size(10);
    let governor_conf = builder.finish().expect("valid governor config");
    let auth_router = auth_routes::router().layer(GovernorLayer::new(governor_conf).error_handler(
        |err| -> Response {
            let (status, code, message) = match err {
                tower_governor::GovernorError::TooManyRequests { .. } => (
                    StatusCode::TOO_MANY_REQUESTS,
                    "rate_limited",
                    "too many requests; try again later",
                ),
                _ => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal_error",
                    "rate limiter unavailable",
                ),
            };
            (
                status,
                Json(json!({ "error": { "code": code, "message": message } })),
            )
                .into_response()
        },
    ));

    let app = routes::router(state.clone())
        .merge(auth_router.with_state(state.clone()))
        .layer(cors_layer())
        .layer(TraceLayer::new_for_http());

    // Hourly background cleaner: expired sessions, 2FA codes and stale holds.
    let cleaner_state = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(3600));
        interval.tick().await;
        loop {
            tokio::select! {
                _ = interval.tick() => {
                    match auth_db::clean_expired(&cleaner_state.pool).await {
                        Ok(n) if n > 0 => tracing::info!("cleaner removed {n} expired auth records"),
                        Err(e) => tracing::warn!("auth cleaner failed: {e}"),
                        _ => {}
                    }
                    match circulation::expire_stale_holds(&cleaner_state.pool, Utc::now()).await {
                        Ok(n) if n > 0 => tracing::info!("cleaner expired {n} holds"),
                        Err(e) => tracing::warn!("hold cleaner failed: {e}"),
                        _ => {}
                    }
                }
                _ = shutdown_signal() => break,
            }
        }
    });

    let listener = TcpListener::bind(bind).await?;
    tracing::info!("listening on http://{}", listener.local_addr()?);
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    Ok(())
}

fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_target(false)
        .try_init();
}

async fn shutdown_signal() {
    if let Err(err) = tokio::signal::ctrl_c().await {
        tracing::error!("failed to listen for shutdown signal: {err}");
    }
    tracing::info!("shutting down");
}
