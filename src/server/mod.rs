//! HTTP server: startup wiring, shared state, CORS, rate limiting and cleaner.

pub mod admin_routes;
pub mod analytics_routes;
pub mod auth_routes;
pub mod circulation_routes;
pub mod dto;
pub mod error;
pub mod extractors;
pub mod routes;
pub mod state;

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

/// Auth rate limit: 10 attempts in a burst, then one token every 90 seconds,
/// i.e. a sustained budget of 10 attempts per 15 minutes per IP.
pub const AUTH_RATE_BURST: u32 = 10;
pub const AUTH_RATE_PERIOD: Duration = Duration::from_secs(15 * 60 / AUTH_RATE_BURST as u64);

/// Build the complete router (API + auth + rate limiting + CORS/trace).
/// Exposed so integration tests exercise the same stack as `serve`.
pub fn build_router(state: Arc<AppState>) -> axum::Router {
    let mut builder = GovernorConfigBuilder::default();
    builder
        .period(AUTH_RATE_PERIOD)
        .burst_size(AUTH_RATE_BURST);
    let governor_conf = builder.finish().expect("valid governor config");
    // Only credential/code-consuming auth routes are limited; /me and
    // /password-strength are called frequently by normal browsing and signup.
    let auth_limited = auth_routes::rate_limited_router().layer(GovernorLayer::new(governor_conf).error_handler(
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

    routes::router(state.clone())
        .merge(auth_limited.with_state(state.clone()))
        .merge(auth_routes::session_router().with_state(state))
        .layer(cors_layer())
        .layer(TraceLayer::new_for_http())
}

/// Start the HTTP server on `bind` (for example `127.0.0.1:3000`).
pub async fn serve(bind: &str) -> Result<(), BoxError> {
    init_tracing();
    let state = build_state().await?;
    let app = build_router(state.clone());

    // Hourly background cleaner: expired sessions, signup verification codes and stale holds.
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
