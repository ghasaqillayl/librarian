//! Authentication primitives: zxcvbn password strength, Argon2id hashing,
//! Signup verification codes, session tokens and HttpOnly cookie helpers.

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use rand::Rng;
use serde::Serialize;
use sha2::{Digest, Sha256};

pub const SESSION_COOKIE: &str = "librarian_session";
pub const SESSION_DAYS: i64 = 7;
pub const TWOFA_TTL_MINUTES: i64 = 5;
pub const TWOFA_MAX_ATTEMPTS: i32 = 5;

#[derive(Debug, Clone, Serialize)]
pub struct PasswordStrength {
    pub score: u8,
    pub guesses_log10: f64,
    pub warning: Option<String>,
    pub suggestions: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct WeakPassword {
    pub strength: PasswordStrength,
    pub reason: String,
}

pub fn assess_password(password: &str, email: &str, display_name: &str) -> PasswordStrength {
    let user_inputs: Vec<&str> = [email, display_name]
        .into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let entropy = zxcvbn::zxcvbn(password, &user_inputs);
    let (warning, suggestions) = match entropy.feedback() {
        Some(fb) => (
            fb.warning().map(|w| w.to_string()),
            fb.suggestions().iter().map(|s| s.to_string()).collect(),
        ),
        None => (None, Vec::new()),
    };
    PasswordStrength {
        score: entropy.score().into(),
        guesses_log10: entropy.guesses_log10(),
        warning,
        suggestions,
    }
}

/// Minimum 10 characters plus zxcvbn score >= `min_score` (3 for patrons, 4 for
/// admin/staff).
pub fn validate_password(
    password: &str,
    email: &str,
    display_name: &str,
    min_score: u8,
) -> Result<PasswordStrength, WeakPassword> {
    let strength = assess_password(password, email, display_name);
    let reason = if password.len() < 10 {
        "password must be at least 10 characters".to_string()
    } else if strength.score < min_score {
        "password is too weak (zxcvbn score must be at least 3; 4 for staff/admin)".to_string()
    } else {
        return Ok(strength);
    };
    Err(WeakPassword { strength, reason })
}

pub fn hash_password(password: &str) -> Result<String, String> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|e| e.to_string())
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    match PasswordHash::new(hash) {
        Ok(parsed) => Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

/// Six-digit numeric signup email-verification code.
pub fn generate_2fa_code() -> String {
    let mut rng = rand::thread_rng();
    format!("{:06}", rng.gen_range(0..1_000_000))
}

pub fn sha256_hex(value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(value.as_bytes());
    hex::encode(hasher.finalize())
}

/// 32 bytes of cryptographic randomness, hex-encoded, for session tokens.
pub fn new_session_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill(&mut bytes);
    hex::encode(bytes)
}

pub fn now_rfc3339() -> String {
    Utc::now().to_rfc3339()
}

pub fn parse_rfc3339(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

pub fn session_cookie_header(token: &str) -> String {
    format!(
        "{SESSION_COOKIE}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={}",
        SESSION_DAYS * 86_400
    )
}

pub fn clear_cookie_header() -> String {
    format!("{SESSION_COOKIE}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0")
}

pub fn session_token_from_headers(headers: &HeaderMap) -> Option<String> {
    for value in headers.get_all(axum::http::header::COOKIE) {
        let Ok(raw) = value.to_str() else { continue };
        for part in raw.split(';') {
            let part = part.trim();
            if let Some((name, token)) = part.split_once('=') {
                if name.trim() == SESSION_COOKIE && !token.is_empty() {
                    return Some(token.to_string());
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zxcvbn_rejects_weak_and_accepts_strong() {
        assert!(validate_password("password123", "a@b.com", "Alice", 3).is_err());
        let strong = "correct horse battery staple 42!";
        assert!(validate_password(strong, "a@b.com", "Alice", 3).is_ok());
        assert!(assess_password("a@b.com", "a@b.com", "Alice").score <= 1);
    }

    #[test]
    fn argon2_round_trip() {
        let hash = hash_password("correct horse battery staple 42!").unwrap();
        assert!(verify_password("correct horse battery staple 42!", &hash));
        assert!(!verify_password("wrong password", &hash));
    }

    #[test]
    fn twofa_code_is_six_digits() {
        let code = generate_2fa_code();
        assert_eq!(code.len(), 6);
        assert!(code.chars().all(|c| c.is_ascii_digit()));
    }
}
