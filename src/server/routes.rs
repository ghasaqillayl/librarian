//! Axum handlers for the catalogue API.

use std::sync::Arc;

use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::json;

use super::dto::{
    BookDto, BookListResponse, CatalogStatsDto, CoBorrowRequest, CreateBookRequest, EdgeDto,
    ListQuery, NeighborDto, PathQuery, PathResponse, RangeQuery, RecommendationDto,
    RecommendationQuery, SearchQuery, StatsResponse, UpdateBookRequest,
};
use super::error::AppError;
use crate::appstate::AppState;
use crate::catalog::Catalog;
use crate::db;

const CAPACITY: usize = 10_000;

pub type SharedState = Arc<AppState>;

pub fn router(state: SharedState) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/books", get(list_books).post(create_book))
        .route("/api/books/isbn/{isbn}", get(get_book_by_isbn))
        .route("/api/books/range", get(books_in_range))
        .route(
            "/api/books/{id}",
            get(get_book).patch(update_book).delete(delete_book),
        )
        .route("/api/search", get(search))
        .route("/api/books/{id}/neighbors", get(neighbors))
        .route("/api/books/{id}/recommendations", get(recommendations))
        .route("/api/path", get(shortest_path))
        .route("/api/co-borrows", post(record_co_borrow))
        .route("/api/stats", get(stats))
        .with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok" }))
}

async fn list_books(
    State(state): State<SharedState>,
    Query(query): Query<ListQuery>,
) -> Result<Json<BookListResponse>, AppError> {
    let offset = query.offset()?;
    let limit = query.limit()?;
    match query.sort.as_deref() {
        Some("title") => {
            let catalog = state.catalog.read().await;
            let items = catalog
                .list_by_title(offset as usize, limit)
                .into_iter()
                .map(BookDto::from)
                .collect();
            Ok(Json(BookListResponse {
                items,
                total: catalog.book_count(),
                offset,
                limit,
            }))
        }
        None | Some("id") => {
            let rows = db::list_books_page(&state.pool, offset, limit as u32).await?;
            let total = db::total_books(&state.pool).await?;
            Ok(Json(BookListResponse {
                items: rows.into_iter().map(BookDto::from).collect(),
                total: usize::try_from(total).unwrap_or(0),
                offset,
                limit,
            }))
        }
        Some(other) => Err(AppError::invalid(format!("unknown sort '{other}'"))),
    }
}

async fn get_book(
    State(state): State<SharedState>,
    AxumPath(id): AxumPath<i32>,
) -> Result<Json<BookDto>, AppError> {
    let catalog = state.catalog.read().await;
    let book = catalog.book(id).ok_or(AppError::BookNotFound(id))?;
    Ok(Json(BookDto::from(book)))
}

async fn get_book_by_isbn(
    State(state): State<SharedState>,
    AxumPath(isbn): AxumPath<String>,
) -> Result<Json<BookDto>, AppError> {
    let catalog = state.catalog.read().await;
    let book = catalog
        .find_by_isbn(&isbn)
        .ok_or_else(|| AppError::IsbnNotFound(isbn.clone()))?;
    Ok(Json(BookDto::from(book)))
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
) -> Result<Json<Vec<BookDto>>, AppError> {
    let limit = query.limit()?;
    let q = query.q.trim();
    if q.is_empty() {
        return Err(AppError::invalid("query must not be empty"));
    }
    let catalog = state.catalog.read().await;
    let items = catalog
        .autocomplete(q, limit)
        .into_iter()
        .map(BookDto::from)
        .collect();
    Ok(Json(items))
}

async fn neighbors(
    State(state): State<SharedState>,
    AxumPath(id): AxumPath<i32>,
) -> Result<Json<Vec<NeighborDto>>, AppError> {
    let catalog = state.catalog.read().await;
    if catalog.book(id).is_none() {
        return Err(AppError::BookNotFound(id));
    }
    let items = catalog
        .neighbors(id)
        .into_iter()
        .map(|(book, weight)| NeighborDto {
            book: BookDto::from(book),
            weight,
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
    let catalog = state.catalog.read().await;
    if catalog.book(id).is_none() {
        return Err(AppError::BookNotFound(id));
    }
    let items = catalog
        .recommend(id, depth, limit)
        .into_iter()
        .map(|(book, distance)| RecommendationDto {
            book: BookDto::from(book),
            distance,
        })
        .collect();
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
    State(state): State<SharedState>,
    Json(request): Json<CreateBookRequest>,
) -> Result<(StatusCode, Json<BookDto>), AppError> {
    let (isbn, title, author) = request.validate()?;
    let _write_guard = state.write_lock.lock().await;

    if state.catalog.read().await.find_by_isbn(&isbn).is_some() {
        return Err(AppError::DuplicateIsbn(isbn));
    }

    let id = db::insert_book(&state.pool, &isbn, &title, &author).await?;
    if let Err(err) = state.catalog.write().await.add_book(id, &isbn, &title, &author) {
        let _ = db::delete_book(&state.pool, id).await;
        return Err(err.into());
    }

    Ok((
        StatusCode::CREATED,
        Json(BookDto {
            id,
            isbn,
            title,
            author,
        }),
    ))
}

async fn update_book(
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
    let fresh = db::load(&state.pool, CAPACITY).await?;
    *state.catalog.write().await = fresh;

    Ok(Json(BookDto {
        id,
        isbn,
        title,
        author,
    }))
}

async fn delete_book(
    State(state): State<SharedState>,
    AxumPath(id): AxumPath<i32>,
) -> Result<StatusCode, AppError> {
    let _write_guard = state.write_lock.lock().await;
    if !db::delete_book(&state.pool, id).await? {
        return Err(AppError::BookNotFound(id));
    }
    let fresh = db::load(&state.pool, CAPACITY).await?;
    *state.catalog.write().await = fresh;
    Ok(StatusCode::NO_CONTENT)
}

async fn record_co_borrow(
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

    db::save_checkout(&state.pool, request.a, request.b).await?;
    state
        .catalog
        .write()
        .await
        .record_checkout(request.a, request.b)?;

    let (a, b) = (request.a.min(request.b), request.a.max(request.b));
    let weight = {
        let catalog = state.catalog.read().await;
        catalog
            .neighbors(a)
            .into_iter()
            .find(|(book, _)| book.id == b)
            .map(|(_, weight)| weight)
            .unwrap_or(1)
    };
    Ok(Json(EdgeDto { a, b, weight }))
}

async fn stats(State(state): State<SharedState>) -> Result<Json<StatsResponse>, AppError> {
    let (db_books, db_edges) = db::counts(&state.pool).await?;
    let catalog_stats = state.catalog.read().await.stats();
    Ok(Json(StatsResponse {
        db_books,
        db_edges,
        catalog: CatalogStatsDto::from(catalog_stats),
    }))
}

/// Load the catalogue snapshot used at startup and by tests.
pub async fn load_catalog(pool: &sqlx::SqlitePool) -> Result<Catalog, AppError> {
    Ok(db::load(pool, CAPACITY).await?)
}
