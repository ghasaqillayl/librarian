//! HTTP-level integration tests: router, auth guards, catalogue CRUD,
//! circulation routes, analytics RBAC and auth rate limiting.

use std::net::SocketAddr;
use std::str::FromStr;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use librarian::appstate::AppState;
use librarian::auth;
use librarian::auth_db;
use librarian::db;
use librarian::server;
use serde_json::{Value, json};
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use tower::ServiceExt;

async fn memory_db() -> SqlitePool {
    let options = SqliteConnectOptions::from_str("sqlite::memory:")
        .unwrap()
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    db::run_migrations(&pool).await.unwrap();
    pool
}

async fn test_app() -> (Router, Arc<AppState>) {
    let pool = memory_db().await;
    let catalog = db::load(&pool, 100).await.unwrap();
    let patron_trie = db::load_patron_trie(&pool).await.unwrap();
    let state = Arc::new(AppState::new(pool, catalog, patron_trie));
    (server::build_router(state.clone()), state)
}

async fn make_user(state: &AppState, email: &str, role: &str) -> (i32, String) {
    let hash = auth::hash_password("correct horse battery staple 42!").unwrap();
    auth_db::create_user(&state.pool, email, "Test User", &hash, role, "approved")
        .await
        .unwrap();
    let user = auth_db::get_user_by_email(&state.pool, email)
        .await
        .unwrap()
        .unwrap();
    let token = auth_db::create_session(&state.pool, user.id).await.unwrap();
    (user.id, token)
}

fn request(method: Method, uri: &str, cookie: Option<&str>, body: Option<Value>) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(cookie) = cookie {
        builder = builder.header("cookie", format!("librarian_session={cookie}"));
    }
    match body {
        Some(value) => builder
            .header("content-type", "application/json")
            .body(Body::from(value.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    }
}

async fn send(app: &Router, req: Request<Body>) -> (StatusCode, Value) {
    let response = app.clone().oneshot(req).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

#[tokio::test]
async fn catalogue_http_crud_and_auth_guards() {
    let (app, state) = test_app().await;
    let (_, staff_token) = make_user(&state, "staff@library.local", "staff").await;
    let (_, patron_token) = make_user(&state, "patron@library.local", "patron").await;

    let (status, health) = send(&app, request(Method::GET, "/api/health", None, None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(health["status"], "ok");

    // Anonymous and patron writes are rejected.
    let book_body = json!({
        "isbn": "978-0-00-000000-1",
        "title": "The Rust Book",
        "author": "Steve Klabnik"
    });
    let (status, err) = send(
        &app,
        request(Method::POST, "/api/books", None, Some(book_body.clone())),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(err["error"]["code"], "unauthorized");

    let (status, err) = send(
        &app,
        request(Method::POST, "/api/books", Some(&patron_token), Some(book_body.clone())),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(err["error"]["code"], "forbidden");

    // Staff create succeeds; duplicate ISBN returns 409.
    let (status, created) = send(
        &app,
        request(Method::POST, "/api/books", Some(&staff_token), Some(book_body.clone())),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let id = created["id"].as_i64().unwrap();
    assert_eq!(created["title"], "The Rust Book");

    let (status, err) = send(
        &app,
        request(Method::POST, "/api/books", Some(&staff_token), Some(book_body)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(err["error"]["code"], "duplicate_isbn");

    // Reads are public and backed by the in-memory structures.
    let (status, list) = send(&app, request(Method::GET, "/api/books", None, None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["total"], 1);
    assert_eq!(list["items"][0]["id"], id);

    let (status, sorted) = send(
        &app,
        request(Method::GET, "/api/books?sort=title", None, None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(sorted["total"], 1);

    let (status, hits) = send(
        &app,
        request(Method::GET, "/api/search?q=the", None, None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(hits.as_array().unwrap().len(), 1);
    assert_eq!(hits[0]["id"], id);

    // Edit updates in place.
    let (status, updated) = send(
        &app,
        request(
            Method::PATCH,
            &format!("/api/books/{id}"),
            Some(&staff_token),
            Some(json!({ "title": "The Rust Programming Language" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["title"], "The Rust Programming Language");

    // Delete removes it from DB and all in-memory indexes.
    let (status, _) = send(
        &app,
        request(Method::DELETE, &format!("/api/books/{id}"), Some(&staff_token), None),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, err) = send(
        &app,
        request(Method::GET, &format!("/api/books/{id}"), None, None),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(err["error"]["code"], "book_not_found");
}

#[tokio::test]
async fn circulation_http_checkout_return_hold_and_rbac() {
    let (app, state) = test_app().await;
    let (_, staff_token) = make_user(&state, "staff@library.local", "staff").await;
    let (patron_id, patron_token) = make_user(&state, "patron@library.local", "patron").await;

    let (status, book) = send(
        &app,
        request(
            Method::POST,
            "/api/books",
            Some(&staff_token),
            Some(json!({ "isbn": "9780000000002", "title": "Book B", "author": "Author" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let book_id = book["id"].as_i64().unwrap();

    let (status, copy) = send(
        &app,
        request(
            Method::POST,
            "/api/copies",
            Some(&staff_token),
            Some(json!({
                "book_id": book_id,
                "barcode": "LIB-00000002",
                "shelf": "A1"
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let copy_id = copy["id"].as_i64().unwrap();

    // Staff checkout creates an active loan.
    let (status, checkout) = send(
        &app,
        request(
            Method::POST,
            "/api/circulation/checkout",
            Some(&staff_token),
            Some(json!({ "patron_id": patron_id, "copy_id": copy_id })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let loan_id = checkout["loan"]["id"].as_i64().unwrap();
    assert_eq!(checkout["loan"]["renewal_count"], 0);

    let (status, loans) = send(
        &app,
        request(Method::GET, "/api/circulation/loans?status=active", Some(&staff_token), None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(loans["total"], 1);

    // Combined status + patron + text filters bind in placeholder order.
    let (status, filtered) = send(
        &app,
        request(
            Method::GET,
            &format!("/api/circulation/loans?status=active&patron_id={patron_id}&q=Book"),
            Some(&staff_token),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "filtered loans failed: {filtered}");
    assert_eq!(filtered["total"], 1);

    // Patron can view own loans but not staff-only lists.
    let (status, mine) = send(
        &app,
        request(Method::GET, "/api/me/loans", Some(&patron_token), None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mine.as_array().unwrap().len(), 1);

    let (status, err) = send(
        &app,
        request(Method::GET, "/api/copies", Some(&patron_token), None),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(err["error"]["code"], "forbidden");

    let (status, err) = send(
        &app,
        request(Method::GET, "/api/analytics", Some(&patron_token), None),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(err["error"]["code"], "forbidden");

    let (status, analytics) = send(
        &app,
        request(Method::GET, "/api/analytics", Some(&staff_token), None),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "analytics failed: {analytics}");
    assert_eq!(analytics["overview"]["books"], 1);

    // Return closes the loan on time, so no fine is assessed.
    let (status, returned) = send(
        &app,
        request(
            Method::POST,
            &format!("/api/circulation/returns/{loan_id}"),
            Some(&staff_token),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(returned["fine_amount"], 0.0);
    assert!(returned["loan"]["returned_at"].is_string());

    // Batch copy counts are applied on both default (id) and AVL title pages.
    for uri in ["/api/books", "/api/books?sort=title"] {
        let (status, list) = send(&app, request(Method::GET, uri, None, None)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(list["items"][0]["available_copies"], 1, "uri {uri}: {list}");
        assert_eq!(list["items"][0]["total_copies"], 1, "uri {uri}: {list}");
    }

    // Patron places a hold; it is immediately ready because a copy is free.
    let (status, hold) = send(
        &app,
        request(
            Method::POST,
            "/api/holds",
            Some(&patron_token),
            Some(json!({ "book_id": book_id })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(hold["status"], "ready");

    let (status, holds) = send(
        &app,
        request(Method::GET, "/api/holds", Some(&patron_token), None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(holds.as_array().unwrap().len(), 1);
    assert_eq!(holds[0]["copy_id"], copy_id);

    // Staff can check out the reserved copy to the hold owner by book id.
    let (status, pickup) = send(
        &app,
        request(
            Method::POST,
            "/api/circulation/checkout",
            Some(&staff_token),
            Some(json!({ "patron_id": patron_id, "book_id": book_id })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "hold pickup failed: {pickup}");
    assert_eq!(pickup["loan"]["copy_id"], copy_id);
}

#[tokio::test]
async fn auth_rate_limiter_blocks_after_burst() {
    let (app, _state) = test_app().await;
    let body = json!({ "email": "nobody@example.com", "password": "wrong password 12345!" });

    let mut statuses = Vec::new();
    let mut last_body = Value::Null;
    for _ in 0..11 {
        let mut req = request(Method::POST, "/api/auth/login", None, Some(body.clone()));
        req.extensions_mut()
            .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 40000))));
        let (status, value) = send(&app, req).await;
        statuses.push(status);
        last_body = value;
    }

    assert!(
        statuses[..10].iter().all(|s| *s == StatusCode::UNAUTHORIZED),
        "first ten attempts should reach the handler: {statuses:?}"
    );
    assert_eq!(statuses[10], StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(last_body["error"]["code"], "rate_limited");

    // Session/read-only auth routes must not be throttled by the login burst.
    for _ in 0..5 {
        let mut req = request(Method::GET, "/api/auth/me", None, None);
        req.extensions_mut()
            .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 40000))));
        let (status, _) = send(&app, req).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
}
