//! Axum handlers for the catalogue API plus mounted v2 sub-routers.

use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use serde_json::json;

use super::admin_routes;
use super::analytics_routes;
use super::circulation_routes;
use super::dto::{
    BookDto, BookListResponse, CatalogStatsDto, CoBorrowRequest, CreateBookRequest, EdgeDto,
    ListQuery, NeighborDto, PathQuery, PathResponse, RangeQuery, RecommendationDto,
    RecommendationQuery, SearchQuery, StatsResponse, UpdateBookRequest,
};
use super::error::AppError;
use super::extractors::{RequireAdmin, RequireStaff, SharedState};
use crate::appstate::{AppState, RecommendationKey};
use crate::catalog::Catalog;
use crate::catalogue_db::{self, CatalogueFilter};
use crate::db;

pub fn router(state: SharedState) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/books", get(list_books).post(create_book))
        .route("/api/books/isbn/{isbn}", get(get_book_by_isbn))
        .route("/api/books/range", get(books_in_range))
        .route("/api/books/{id}", get(get_book).patch(update_book).delete(delete_book))
        .route("/api/facets", get(facets))
        .route("/api/search", get(search))
        .route("/api/books/{id}/neighbors", get(neighbors))
        .route("/api/books/{id}/recommendations", get(recommendations))
        .route("/api/path", get(shortest_path))
        .route("/api/co-borrows", post(record_co_borrow))
        .route("/api/stats", get(stats))
        .merge(admin_routes::router())
        .merge(circulation_routes::router())
        .merge(analytics_routes::router())
        .with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok" }))
}

async fn book_dto(state: &AppState, book: &crate::catalog::Book) -> BookDto {
    let mut dto = BookDto::from(book);
    if let Ok(Some(details)) = db::load_book_details(&state.pool, book.id).await {
        dto.available_copies = details.available_copies;
        dto.total_copies = details.total_copies;
    }
    dto
}

/// Fill copy counts for a whole page in one query instead of one query per book.
async fn apply_copy_counts(state: &AppState, items: &mut [BookDto]) -> Result<(), AppError> {
    let ids: Vec<i32> = items.iter().map(|book| book.id).collect();
    let counts = db::copy_counts_for_books(&state.pool, &ids).await?;
    for item in items {
        if let Some(&(available, total)) = counts.get(&item.id) {
            item.available_copies = available;
            item.total_copies = total;
        }
    }
    Ok(())
}

async fn list_books(
    State(state): State<SharedState>,
    Query(query): Query<ListQuery>,
) -> Result<Json<BookListResponse>, AppError> {
    let offset = query.offset()?;
    let limit = query.limit()?;
    let sort = query.sort.as_deref();

    // Filtered or ranked search goes through the inverted index + SQL filters.
    if query.has_filters() || !matches!(sort, None | Some("id") | Some("title")) {
        let filter = CatalogueFilter {
            q: query.q,
            author: query.author,
            genre: query.genre,
            subject: query.subject,
            language: query.language,
            year_from: query.year_from,
            year_to: query.year_to,
            available: query.available,
            sort: query.sort,
            dir: query.dir,
            offset: offset as i64,
            limit: limit as i64,
        };
        let (rows, total) = catalogue_db::query_books(&state.pool, &*state.catalog.read().await, &filter).await?;
        return Ok(Json(BookListResponse {
            items: rows.into_iter().map(BookDto::from).collect(),
            total: total as usize,
            offset,
            limit,
        }));
    }

    match sort {
        Some("title") => {
            let (mut items, total) = {
                let catalog = state.catalog.read().await;
                let items: Vec<BookDto> = catalog
                    .list_by_title(offset as usize, limit)
                    .into_iter()
                    .map(BookDto::from)
                    .collect();
                (items, catalog.book_count())
            };
            apply_copy_counts(&state, &mut items).await?;
            Ok(Json(BookListResponse {
                items,
                total,
                offset,
                limit,
            }))
        }
        _ => {
            let rows = db::list_books_page(&state.pool, offset, limit as u32).await?;
            let mut items: Vec<BookDto> = {
                let catalog = state.catalog.read().await;
                rows.into_iter()
                    .map(|(id, isbn, title, author)| {
                        catalog
                            .book(id)
                            .map(BookDto::from)
                            .unwrap_or_else(|| BookDto::from((id, isbn, title, author)))
                    })
                    .collect()
            };
            apply_copy_counts(&state, &mut items).await?;
            let total = db::total_books(&state.pool).await?;
            Ok(Json(BookListResponse {
                items,
                total: usize::try_from(total).unwrap_or(0),
                offset,
                limit,
            }))
        }
    }
}

async fn get_book(
    State(state): State<SharedState>,
    AxumPath(id): AxumPath<i32>,
) -> Result<Json<BookDto>, AppError> {
    let catalog = state.catalog.read().await;
    let book = catalog.book(id).ok_or(AppError::BookNotFound(id))?;
    Ok(Json(book_dto(&state, book).await))
}

async fn get_book_by_isbn(
    State(state): State<SharedState>,
    AxumPath(isbn): AxumPath<String>,
) -> Result<Json<BookDto>, AppError> {
    let catalog = state.catalog.read().await;
    let book = catalog
        .find_by_isbn(&isbn)
        .ok_or_else(|| AppError::IsbnNotFound(isbn.clone()))?;
    Ok(Json(book_dto(&state, book).await))
}

async fn facets(State(state): State<SharedState>) -> Result<Json<catalogue_db::Facets>, AppError> {
    Ok(Json(catalogue_db::facets(&state.pool, &*state.catalog.read().await).await?))
}

async fn books_in_range(
    State(state): State<SharedState>,
    Query(query): Query<RangeQuery>,
) -> Result<Json<Vec<BookDto>>, AppError> {
    let limit = query.limit()?;
    let catalog = state.catalog.read().await;
    let items = catalog
        .title_range(&query.lo, &query.hi, limit)
        .into_iter()
        .map(BookDto::from)
        .collect();
    Ok(Json(items))
}

async fn search(
    State(state): State<SharedState>,
    Query(query): Query<SearchQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    let limit = query.limit()?;
    let q = query.q.trim();
    if q.is_empty() {
        return Err(AppError::invalid("query must not be empty"));
    }
    let catalog = state.catalog.read().await;
    if query.field.as_deref() == Some("author") {
        return Ok(Json(json!(catalog.author_autocomplete(q, limit))));
    }
    if query.field.as_deref() == Some("patron") {
        let trie = state.patron_trie.read().await;
        let labels: Vec<String> = trie
            .prefixes(q, limit)
            .into_iter()
            .map(|(_, label)| label)
            .collect();
        return Ok(Json(json!(labels)));
    }
    if query.mode.as_deref() == Some("full") {
        let mut items: Vec<BookDto> = catalog
            .full_text_search(q, limit)
            .into_iter()
            .map(|(book, _)| BookDto::from(book))
            .collect();
        if let Some(genre) = query.genre.as_deref() {
            items.retain(|b| b.genres.iter().any(|g| g.eq_ignore_ascii_case(genre)));
        }
        if let Some(lang) = query.language.as_deref() {
            items.retain(|b| b.language.as_deref() == Some(lang));
        }
        return Ok(Json(json!(items)));
    }
    let items: Vec<BookDto> = catalog
        .autocomplete(q, limit)
        .into_iter()
        .map(BookDto::from)
        .collect();
    Ok(Json(json!(items)))
}

async fn neighbors(
    State(state): State<SharedState>,
    AxumPath(id): AxumPath<i32>,
) -> Result<Json<Vec<NeighborDto>>, AppError> {
    let catalog = state.catalog.read().await;
    if catalog.book(id).is_none() {
        return Err(AppError::BookNotFound(id));
    }
    let now = Utc::now();
    let half_life = state.half_life_days;
    let items = catalog
        .neighbors_detailed(id)
        .into_iter()
        .map(|(book, edge)| {
            let elapsed = (now - catalog.snapshot_at()).num_seconds().max(0) as f64 / 86_400.0;
            let score = edge.score * 0.5_f64.powf(elapsed / half_life.max(1.0));
            NeighborDto {
                book: BookDto::from(book),
                weight: edge.weight,
                score,
                last_coborrow_at: edge.last_coborrow_at.map(|dt| dt.to_rfc3339()),
            }
        })
        .collect();
    Ok(Json(items))
}

async fn recommendations(
    State(state): State<SharedState>,
    AxumPath(id): AxumPath<i32>,
    Query(query): Query<RecommendationQuery>,
) -> Result<Json<Vec<RecommendationDto>>, AppError> {
    let depth = query.depth()?;
    let limit = query.limit()?;
    let half_life = query.half_life_days()?;
    let key: RecommendationKey = (
        id,
        depth,
        limit,
        (half_life * 10.0).round() as i32,
        state.refresh_version.load(std::sync::atomic::Ordering::SeqCst),
    );
    if let Some(cached) = state.recommendation_cache.lock().await.get(&key).cloned() {
        return Ok(Json(cached));
    }
    let catalog = state.catalog.read().await;
    if catalog.book(id).is_none() {
        return Err(AppError::BookNotFound(id));
    }
    let items: Vec<RecommendationDto> = catalog
        .recommend_at(id, depth, limit, half_life, Utc::now())
        .into_iter()
        .map(|info| RecommendationDto {
            book: BookDto::from(info.book),
            distance: info.distance,
            score: info.score,
            last_coborrow_at: info.last_coborrow_at.map(|dt| dt.to_rfc3339()),
        })
        .collect();
    drop(catalog);
    state.recommendation_cache.lock().await.put(key, items.clone());
    Ok(Json(items))
}

async fn shortest_path(
    State(state): State<SharedState>,
    Query(query): Query<PathQuery>,
) -> Result<Json<PathResponse>, AppError> {
    let catalog = state.catalog.read().await;
    let path = catalog
        .shortest_path(query.from, query.to)
        .ok_or(AppError::NoPath)?;
    Ok(Json(PathResponse {
        path: path.into_iter().map(BookDto::from).collect(),
    }))
}

async fn create_book(
    RequireStaff(_): RequireStaff,
    State(state): State<SharedState>,
    Json(request): Json<CreateBookRequest>,
) -> Result<(StatusCode, Json<BookDto>), AppError> {
    let (isbn, title, author) = request.validate()?;
    let _write_guard = state.write_lock.lock().await;

    if state.catalog.read().await.find_by_isbn(&isbn).is_some() {
        return Err(AppError::DuplicateIsbn(isbn));
    }

    let id = db::insert_book(&state.pool, &isbn, &title, &author).await?;
    if let Err(err) = state
        .catalog
        .write()
        .await
        .add_book(id, &isbn, &title, &author)
    {
        let _ = db::delete_book(&state.pool, id).await;
        return Err(err.into());
    }
    state.clear_recommendation_cache().await;

    Ok((
        StatusCode::CREATED,
        Json(BookDto {
            id,
            isbn,
            title,
            author,
            publish_year: None,
            language: None,
            publisher: None,
            cover_id: None,
            genres: Vec::new(),
            subjects: Vec::new(),
            available_copies: 0,
            total_copies: 0,
            popularity: 0,
        }),
    ))
}

async fn update_book(
    RequireStaff(_): RequireStaff,
    State(state): State<SharedState>,
    AxumPath(id): AxumPath<i32>,
    Json(request): Json<UpdateBookRequest>,
) -> Result<Json<BookDto>, AppError> {
    let _write_guard = state.write_lock.lock().await;
    let existing = {
        let catalog = state.catalog.read().await;
        catalog.book(id).cloned().ok_or(AppError::BookNotFound(id))?
    };
    let (isbn, title, author) = request.apply(&existing)?;

    if !db::update_book(&state.pool, id, &isbn, &title, &author).await? {
        return Err(AppError::BookNotFound(id));
    }
    // Targeted in-memory update: no 100k-row reload.
    state
        .catalog
        .write()
        .await
        .update_book(id, &isbn, &title, &author)?;
    state.clear_recommendation_cache().await;

    Ok(Json(BookDto {
        id,
        isbn,
        title,
        author,
        publish_year: existing.publish_year,
        language: existing.language,
        publisher: existing.publisher,
        cover_id: existing.cover_id,
        genres: existing.genres,
        subjects: existing.subjects,
        available_copies: 0,
        total_copies: 0,
        popularity: existing.popularity,
    }))
}

async fn delete_book(
    RequireStaff(_): RequireStaff,
    State(state): State<SharedState>,
    AxumPath(id): AxumPath<i32>,
) -> Result<StatusCode, AppError> {
    let _write_guard = state.write_lock.lock().await;
    if !db::delete_book(&state.pool, id).await? {
        return Err(AppError::BookNotFound(id));
    }
    // Targeted removal of indexes and graph edges.
    let result = state.catalog.write().await.remove_book(id);
    if let Err(err) = result {
        tracing::warn!("catalog removal after DB delete failed: {err}");
        let fresh = db::load(&state.pool, 10_000).await?;
        *state.catalog.write().await = fresh;
    }
    state.clear_recommendation_cache().await;
    Ok(StatusCode::NO_CONTENT)
}

async fn record_co_borrow(
    RequireAdmin(_): RequireAdmin,
    State(state): State<SharedState>,
    Json(request): Json<CoBorrowRequest>,
) -> Result<Json<EdgeDto>, AppError> {
    if request.a == request.b {
        return Err(AppError::SelfLoop(request.a));
    }
    let _write_guard = state.write_lock.lock().await;
    {
        let catalog = state.catalog.read().await;
        if catalog.book(request.a).is_none() {
            return Err(AppError::BookNotFound(request.a));
        }
        if catalog.book(request.b).is_none() {
            return Err(AppError::BookNotFound(request.b));
        }
    }

    let now = Utc::now();
    let (a, b) = (request.a.min(request.b), request.a.max(request.b));
    let (weight, score) = db::record_coborrow(&state.pool, a, b, now, state.half_life_days).await?;
    state
        .catalog
        .write()
        .await
        .record_checkout_timed(a, b, weight, score, Some(now))?;
    state.clear_recommendation_cache().await;
    Ok(Json(EdgeDto {
        a,
        b,
        weight,
        score,
        last_coborrow_at: Some(now.to_rfc3339()),
    }))
}

async fn stats(State(state): State<SharedState>) -> Result<Json<StatsResponse>, AppError> {
    let (db_books, db_edges) = db::counts(&state.pool).await?;
    let catalog = state.catalog.read().await;
    let mut dto = CatalogStatsDto::from(catalog.stats());
    dto.recommendation_cache_len = state.recommendation_cache.lock().await.len();
    Ok(Json(StatsResponse {
        db_books,
        db_edges,
        catalog: dto,
    }))
}

/// Load the catalogue snapshot used at startup and by tests.
pub async fn load_catalog(pool: &sqlx::SqlitePool) -> Result<Catalog, AppError> {
    Ok(db::load(pool, 10_000).await?)
}
