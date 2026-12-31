-- Users, 2FA signup challenges and opaque session tokens.
CREATE TABLE IF NOT EXISTS users (
    id                    INTEGER PRIMARY KEY,
    email                 TEXT NOT NULL UNIQUE COLLATE NOCASE,
    display_name          TEXT NOT NULL,
    password_hash         TEXT NOT NULL,
    role                  TEXT NOT NULL CHECK (role IN ('admin','staff','patron')),
    status                TEXT NOT NULL DEFAULT 'pending'
                          CHECK (status IN ('pending','approved','rejected','suspended')),
    card_number           TEXT UNIQUE,
    two_factor_code_hash  TEXT,
    two_factor_expires_at TEXT,
    two_factor_attempts   INTEGER NOT NULL DEFAULT 0,
    created_at            TEXT NOT NULL,
    approved_at           TEXT,
    approved_by           INTEGER REFERENCES users(id)
);
CREATE INDEX IF NOT EXISTS idx_users_status_role ON users(status, role);
CREATE INDEX IF NOT EXISTS idx_users_card ON users(card_number);

CREATE TABLE IF NOT EXISTS sessions (
    token_hash TEXT PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sessions_user ON sessions(user_id);
CREATE INDEX IF NOT EXISTS idx_sessions_expiry ON sessions(expires_at);
