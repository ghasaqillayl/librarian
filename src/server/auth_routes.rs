//! Authentication routes: signup + console email-verification code, login, sessions, password strength.
//! Note: the code is only requested at signup; login itself is email + password (single factor).

use std::sync::Arc;

use axum::Json;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Router, extract::State};
use serde_json::json;

use super::dto::{
    LoginRequest, PasswordStrengthRequest, PasswordStrengthResponse, SignupRequest, UserDto,
    Verify2faRequest,
};
use super::error::AppError;
use super::extractors::AuthUser;
use crate::appstate::AppState;
use crate::auth::{self, TWOFA_TTL_MINUTES};
use crate::auth_db;

/// Routes that consume credentials or verification codes and must be rate limited.
pub fn rate_limited_router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/auth/signup", post(signup))
        .route("/api/auth/verify-email", post(verify_2fa))
        .route("/api/auth/resend-verification", post(resend_2fa))
        .route("/api/auth/login", post(login))
}

/// Session/read-only routes that browsers call routinely; not rate limited.
pub fn session_router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/auth/logout", post(logout))
        .route("/api/auth/me", get(me))
        .route("/api/auth/password-strength", post(password_strength))
}

pub fn router() -> Router<Arc<AppState>> {
    rate_limited_router().merge(session_router())
}

fn validate_email(email: &str) -> Result<String, AppError> {
    let email = email.trim().to_lowercase();
    if email.len() < 3 || !email.contains('@') || !email.contains('.') {
        return Err(AppError::invalid("valid email address is required"));
    }
    Ok(email)
}

async fn signup(
    State(state): State<Arc<AppState>>,
    Json(req): Json<SignupRequest>,
) -> Result<(StatusCode, Json<serde_json::Value>), AppError> {
    let email = validate_email(&req.email)?;
    let display_name = req.display_name.trim().to_string();
    if display_name.len() < 2 {
        return Err(AppError::invalid("display name must be at least 2 characters"));
    }
    auth::validate_password(&req.password, &email, &display_name, 3)?;
    let hash = auth::hash_password(&req.password)
        .map_err(|e| AppError::Internal(format!("password hashing failed: {e}")))?;
    let user = auth_db::create_user(&state.pool, &email, &display_name, &hash, "patron", "pending").await?;
    auth_db::set_2fa_challenge(&state.pool, &email).await?;
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "user_id": user.id,
            "email": user.email,
        "status": "pending_verification",
        "message": format!(
            "Signup verification code printed to the server console (email-verification stand-in); expires in {TWOFA_TTL_MINUTES} minutes"
        )
        })),
    ))
}

async fn verify_2fa(
    State(state): State<Arc<AppState>>,
    Json(req): Json<Verify2faRequest>,
) -> Result<(StatusCode, Json<serde_json::Value>), AppError> {
    if req.code.trim().len() != 6 || !req.code.trim().chars().all(|c| c.is_ascii_digit()) {
        return Err(AppError::InvalidVerificationCode);
    }
    match auth_db::verify_2fa_challenge(&state.pool, &req.email, req.code.trim()).await? {
        auth_db::TwoFaOutcome::Ok => Ok((
            StatusCode::ACCEPTED,
            Json(json!({
                "status": "pending_approval",
                "message": "Email verified; awaiting admin/staff approval"
            })),
        )),
        auth_db::TwoFaOutcome::Invalid => Err(AppError::InvalidVerificationCode),
        auth_db::TwoFaOutcome::Expired => Err(AppError::VerificationExpired),
        auth_db::TwoFaOutcome::TooManyAttempts => Err(AppError::RateLimited),
    }
}

async fn resend_2fa(
    State(state): State<Arc<AppState>>,
    Json(req): Json<Verify2faRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let _ = req.code;
    let email = validate_email(&req.email)?;
    let user = auth_db::get_user_by_email(&state.pool, &email)
        .await?
        .ok_or(AppError::InvalidCredentials)?;
    if user.status != "pending" {
        return Err(AppError::InvalidInput(
            "account is not awaiting signup verification".into(),
        ));
    }
    auth_db::set_2fa_challenge(&state.pool, &email).await?;
    Ok(Json(json!({
        "status": "pending_verification",
        "message": "new signup verification code printed to server console"
    })))
}

fn cookie_result(token: String, user: crate::auth_db::UserRecord) -> Response {
    let mut resp = (StatusCode::OK, Json(UserDto::from(user))).into_response();
    resp.headers_mut().insert(
        axum::http::header::SET_COOKIE,
        HeaderValue::from_str(&auth::session_cookie_header(&token)).unwrap(),
    );
    resp
}

async fn login(
    State(state): State<Arc<AppState>>,
    Json(req): Json<LoginRequest>,
) -> Result<Response, AppError> {
    let email = validate_email(&req.email)?;
    let user = auth_db::get_user_by_email(&state.pool, &email)
        .await?
        .ok_or(AppError::InvalidCredentials)?;
    if !auth::verify_password(&req.password, &user.password_hash) {
        return Err(AppError::InvalidCredentials);
    }
    match user.status.as_str() {
        "approved" => {}
        "pending" => return Err(AppError::AccountPending),
        "rejected" => return Err(AppError::AccountRejected),
        _ => return Err(AppError::AccountSuspended),
    }
    let token = auth_db::create_session(&state.pool, user.id).await?;
    Ok(cookie_result(token, user))
}

async fn logout(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    if let Some(token) = auth::session_token_from_headers(&headers) {
        auth_db::delete_session(&state.pool, &token).await?;
    }
    let mut resp = StatusCode::NO_CONTENT.into_response();
    resp.headers_mut().insert(
        axum::http::header::SET_COOKIE,
        HeaderValue::from_str(&auth::clear_cookie_header()).unwrap(),
    );
    Ok(resp)
}

async fn me(auth_user: AuthUser) -> Json<UserDto> {
    Json(UserDto::from(auth_user.user))
}

async fn password_strength(Json(req): Json<PasswordStrengthRequest>) -> Json<PasswordStrengthResponse> {
    let strength = auth::assess_password(&req.password, &req.email, &req.display_name);
    Json(PasswordStrengthResponse {
        acceptable_patron: req.password.len() >= 10 && strength.score >= 3,
        acceptable_staff: req.password.len() >= 10 && strength.score >= 4,
        strength,
    })
}
