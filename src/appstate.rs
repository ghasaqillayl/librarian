use std::sync::atomic::AtomicU64;

use chrono::{DateTime, Utc};
use lru::LruCache;
use sqlx::SqlitePool;
use tokio::sync::{Mutex, RwLock};

use crate::catalog::Catalog;
use crate::structs::graph::DEFAULT_HALF_LIFE_DAYS;
use crate::structs::trie::Trie;

/// Key for the LRU recommendation cache:
/// `(book_id, depth, limit, half_life_tenths, refresh_version)`.
pub type RecommendationKey = (i32, usize, usize, i32, u64);
pub const RECOMMENDATION_CACHE_CAPACITY: usize = 512;

pub struct AppState {
    pub catalog: RwLock<Catalog>,
    pub pool: SqlitePool,
    pub write_lock: Mutex<()>,
    pub last_refresh: RwLock<Option<DateTime<Utc>>>,
    pub refresh_version: AtomicU64,
    pub recommendation_cache: Mutex<LruCache<RecommendationKey, Vec<crate::server::dto::RecommendationDto>>>,
    /// Prefix trie over approved patrons `(user_id, "display_name <email>", loan_count)`.
    pub patron_trie: RwLock<Trie>,
    pub half_life_days: f64,
}

impl AppState {
    pub fn new(pool: SqlitePool, catalog: Catalog, patron_trie: Trie) -> Self {
        let half_life_days = std::env::var("COBORROW_HALF_LIFE_DAYS")
            .ok()
            .and_then(|value| value.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v >= 1.0 && *v <= 3650.0)
            .unwrap_or(DEFAULT_HALF_LIFE_DAYS);
        Self {
            catalog: RwLock::new(catalog),
            pool,
            write_lock: Mutex::new(()),
            last_refresh: RwLock::new(Some(Utc::now())),
            refresh_version: AtomicU64::new(1),
            recommendation_cache: Mutex::new(LruCache::new(
                std::num::NonZeroUsize::new(RECOMMENDATION_CACHE_CAPACITY).unwrap(),
            )),
            patron_trie: RwLock::new(patron_trie),
            half_life_days,
        }
    }

    pub async fn clear_recommendation_cache(&self) {
        self.recommendation_cache.lock().await.clear();
    }
}
