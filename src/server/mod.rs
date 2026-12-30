//! HTTP server: startup wiring, shared state and the Axum router.

pub mod dto;
pub mod error;
pub mod routes;

use std::error::Error;
use std::sync::Arc;

use tokio::net::TcpListener;
use tokio::sync::{Mutex, RwLock};
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use crate::appstate::AppState;
use crate::db;

pub const DEFAULT_BIND: &str = "127.0.0.1:3000";
const CAPACITY: usize = 10_000;

pub type BoxError = Box<dyn Error + Send + Sync>;

/// Connect to SQLite, run migrations and load the in-memory catalogue once.
pub async fn build_state() -> Result<Arc<AppState>, BoxError> {
    let pool = db::connect().await?;
    let catalog = db::load(&pool, CAPACITY).await?;
    Ok(Arc::new(AppState {
        pool,
        catalog: RwLock::new(catalog),
        write_lock: Mutex::new(()),
    }))
}

/// Start the HTTP server on `bind` (for example `127.0.0.1:3000`).
pub async fn serve(bind: &str) -> Result<(), BoxError> {
    init_tracing();
    let state = build_state().await?;
    let app = routes::router(state)
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http());

    let listener = TcpListener::bind(bind).await?;
    tracing::info!("listening on http://{}", listener.local_addr()?);
    axum::serve(listener, app)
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
