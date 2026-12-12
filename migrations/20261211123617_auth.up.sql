-- Auth module: refresh-token rotation, password resets and login telemetry.
-- JWT access tokens stay stateless and are never stored; only long-lived
-- refresh tokens are persisted, and only as a hash of the raw token.
-- Depends on the `users` table from the previous migration.

CREATE TABLE refresh_tokens (
    id          BIGSERIAL PRIMARY KEY,
    user_id     INTEGER     NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash  TEXT        NOT NULL UNIQUE,
    issued_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at  TIMESTAMPTZ NOT NULL,
    revoked_at  TIMESTAMPTZ,
    replaced_by BIGINT      REFERENCES refresh_tokens(id) ON DELETE SET NULL,
    user_agent  TEXT,
    ip          INET,
    CONSTRAINT refresh_tokens_expiry_after_issue CHECK (expires_at > issued_at)
);

COMMENT ON COLUMN refresh_tokens.token_hash IS
    'SHA-256 hex digest of the opaque token; the raw token is never stored';

CREATE INDEX refresh_tokens_user_idx ON refresh_tokens (user_id);
CREATE INDEX refresh_tokens_live_idx ON refresh_tokens (expires_at) WHERE revoked_at IS NULL;

CREATE TABLE password_reset_tokens (
    id         BIGSERIAL PRIMARY KEY,
    user_id    INTEGER     NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash TEXT        NOT NULL UNIQUE,
    expires_at TIMESTAMPTZ NOT NULL,
    used_at    TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT password_reset_tokens_expiry_after_creation CHECK (expires_at > created_at)
);

CREATE INDEX password_reset_tokens_user_idx ON password_reset_tokens (user_id);

CREATE TABLE login_attempts (
    id           BIGSERIAL PRIMARY KEY,
    identifier   TEXT        NOT NULL,
    user_id      INTEGER     REFERENCES users(id) ON DELETE SET NULL,
    succeeded    BOOLEAN     NOT NULL,
    ip           INET,
    user_agent   TEXT,
    attempted_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

COMMENT ON COLUMN login_attempts.identifier IS
    'Username or email exactly as submitted; kept even when no user matched';

CREATE INDEX login_attempts_identifier_idx ON login_attempts (identifier, attempted_at DESC);
CREATE INDEX login_attempts_user_idx ON login_attempts (user_id, attempted_at DESC);
