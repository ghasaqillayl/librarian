//! Maps domain errors to the JSON error envelope returned by the HTTP API.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

use crate::auth::{PasswordStrength, WeakPassword};
use crate::circulation::CirculationError;
use crate::errors::LibrarianError;

#[derive(Debug)]
pub enum AppError {
    BookNotFound(i32),
    IsbnNotFound(String),
    InvalidInput(String),
    DuplicateIsbn(String),
    DuplicateId(i32),
    SelfLoop(i32),
    NoPath,
    Unauthorized,
    InvalidCredentials,
    Forbidden(&'static str),
    AccountPending,
    AccountRejected,
    AccountSuspended,
    InvalidVerificationCode,
    VerificationExpired,
    VerificationCooldown,
    EmailTaken,
    UserNotFound(i32),
    WeakPassword {
        reason: String,
        strength: PasswordStrength,
    },
    RateLimited,
    Circulation(CirculationError),
    Internal(String),
}

impl AppError {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::InvalidInput(message.into())
    }

    fn code(&self) -> &'static str {
        match self {
            Self::BookNotFound(_) | Self::IsbnNotFound(_) => "book_not_found",
            Self::InvalidInput(_) => "invalid_input",
            Self::DuplicateIsbn(_) => "duplicate_isbn",
            Self::DuplicateId(_) => "duplicate_id",
            Self::SelfLoop(_) => "self_loop",
            Self::NoPath => "no_path",
            Self::Unauthorized => "unauthorized",
            Self::InvalidCredentials => "invalid_credentials",
            Self::Forbidden(_) => "forbidden",
            Self::AccountPending => "account_pending",
            Self::AccountRejected => "account_rejected",
            Self::AccountSuspended => "account_suspended",
        Self::InvalidVerificationCode => "invalid_verification_code",
        Self::VerificationExpired => "verification_code_expired",
        Self::VerificationCooldown => "verification_cooldown",
            Self::EmailTaken => "email_taken",
            Self::UserNotFound(_) => "user_not_found",
            Self::WeakPassword { .. } => "weak_password",
            Self::RateLimited => "rate_limited",
            Self::Circulation(CirculationError::NotFound(..)) => "not_found",
            Self::Circulation(CirculationError::Conflict(_)) => "conflict",
            Self::Circulation(CirculationError::Invalid(_)) => "invalid_input",
            Self::Internal(_) => "internal_error",
        }
    }

    fn status(&self) -> StatusCode {
        match self {
            Self::BookNotFound(_) | Self::IsbnNotFound(_) | Self::NoPath
            | Self::UserNotFound(_) | Self::Circulation(CirculationError::NotFound(..)) => {
                StatusCode::NOT_FOUND
            }
            Self::InvalidInput(_)
        | Self::SelfLoop(_)
        | Self::InvalidVerificationCode
        | Self::VerificationExpired
            | Self::WeakPassword { .. } | Self::Circulation(CirculationError::Invalid(_)) => {
                StatusCode::BAD_REQUEST
            }
            Self::DuplicateIsbn(_) | Self::DuplicateId(_) | Self::EmailTaken
            | Self::Circulation(CirculationError::Conflict(_)) => StatusCode::CONFLICT,
            Self::Unauthorized | Self::InvalidCredentials => StatusCode::UNAUTHORIZED,
            Self::Forbidden(_) | Self::AccountPending | Self::AccountRejected
            | Self::AccountSuspended => StatusCode::FORBIDDEN,
            Self::VerificationCooldown | Self::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl From<LibrarianError> for AppError {
    fn from(err: LibrarianError) -> Self {
        match err {
            LibrarianError::BookNotFound(id) => Self::BookNotFound(id),
            LibrarianError::DuplicateIsbn(isbn) => Self::DuplicateIsbn(isbn),
            LibrarianError::DuplicateId(id) => Self::DuplicateId(id),
            LibrarianError::SelfLoop { id } => Self::SelfLoop(id),
            LibrarianError::InvalidId(_)
            | LibrarianError::OutOfBounds { .. }
            | LibrarianError::InvalidWeight
            | LibrarianError::Csv(_) => Self::InvalidInput(err.to_string()),
            LibrarianError::Database(message) => {
                if message.contains("UNIQUE constraint failed: books.isbn") {
                    Self::DuplicateIsbn(message)
                } else if message == "email_taken" {
                    Self::EmailTaken
                } else {
                    Self::Internal(message)
                }
            }
        }
    }
}

impl From<WeakPassword> for AppError {
    fn from(err: WeakPassword) -> Self {
        Self::WeakPassword {
            reason: err.reason,
            strength: err.strength,
        }
    }
}

impl From<CirculationError> for AppError {
    fn from(err: CirculationError) -> Self {
        Self::Circulation(err)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.status();
        let code = self.code();
        let message = match &self {
            Self::BookNotFound(id) => format!("book {id} not found"),
            Self::IsbnNotFound(isbn) => format!("book with isbn {isbn} not found"),
            Self::InvalidInput(message) | Self::Internal(message) => message.clone(),
            Self::DuplicateIsbn(isbn) => format!("duplicate isbn {isbn}"),
            Self::DuplicateId(id) => format!("duplicate book id {id}"),
            Self::SelfLoop(id) => format!("self-loop on book {id} is not allowed"),
            Self::NoPath => "no path between the two books".to_string(),
            Self::Unauthorized => "authentication required".to_string(),
            Self::InvalidCredentials => "invalid email or password".to_string(),
            Self::Forbidden(msg) => format!("forbidden: {msg}"),
            Self::AccountPending => "account is awaiting admin/staff approval".to_string(),
            Self::AccountRejected => "account was rejected".to_string(),
            Self::AccountSuspended => "account is suspended".to_string(),
        Self::InvalidVerificationCode => "invalid signup verification code".to_string(),
        Self::VerificationExpired => "signup verification code expired; request a new one".to_string(),
        Self::VerificationCooldown => "please wait before requesting another code".to_string(),
            Self::EmailTaken => "email is already registered".to_string(),
            Self::UserNotFound(id) => format!("user {id} not found"),
            Self::WeakPassword { reason, .. } => reason.clone(),
            Self::RateLimited => "too many requests; try again later".to_string(),
            Self::Circulation(err) => err.to_string(),
        };
        let mut body = json!({ "error": { "code": code, "message": message } });
        if let Self::WeakPassword { strength, .. } = &self {
            body["error"]["details"] = serde_json::to_value(strength).unwrap_or_default();
        }
        (status, Json(body)).into_response()
    }
}
