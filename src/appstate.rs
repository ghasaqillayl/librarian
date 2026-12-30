use sqlx::SqlitePool;

use crate::catalog::Catalog;

pub struct AppState {
    pub catalog: tokio::sync::RwLock<Catalog>,
    pub pool: SqlitePool,
    pub write_lock: tokio::sync::Mutex<()>,
}
