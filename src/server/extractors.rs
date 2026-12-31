//! Axum extractors for cookie-backed authentication and role guards.

use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use super::error::AppError;
use crate::appstate::AppState;
use crate::auth;
use crate::auth_db::{self, UserRecord};

pub type SharedState = std::sync::Arc<AppState>;

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user: UserRecord,
    pub token: String,
}

impl AuthUser {
    pub fn is_staff(&self) -> bool {
        matches!(self.user.role.as_str(), "admin" | "staff")
    }
    pub fn is_admin(&self) -> bool {
        self.user.role == "admin"
    }
}

impl FromRequestParts<SharedState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &SharedState) -> Result<Self, Self::Rejection> {
        let token = auth::session_token_from_headers(&parts.headers)
            .ok_or(AppError::Unauthorized)?;
        let user = auth_db::session_user(&state.pool, &token)
            .await?
            .ok_or(AppError::Unauthorized)?;
        Ok(Self { user, token })
    }
}

/// Requires role `admin` or `staff`.
#[derive(Debug, Clone)]
pub struct RequireStaff(pub AuthUser);

impl FromRequestParts<SharedState> for RequireStaff {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &SharedState) -> Result<Self, Self::Rejection> {
        let auth_user = AuthUser::from_request_parts(parts, state).await?;
        if !auth_user.is_staff() {
            return Err(AppError::Forbidden("staff or admin role required"));
        }
        Ok(Self(auth_user))
    }
}

/// Requires role `admin`.
#[derive(Debug, Clone)]
pub struct RequireAdmin(pub AuthUser);

impl FromRequestParts<SharedState> for RequireAdmin {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &SharedState) -> Result<Self, Self::Rejection> {
        let auth_user = AuthUser::from_request_parts(parts, state).await?;
        if !auth_user.is_admin() {
            return Err(AppError::Forbidden("admin role required"));
        }
        Ok(Self(auth_user))
    }
}
