-- Member profiles.
-- One row per member, keyed by users.id. Extra borrowing/identity data a
-- student needs beyond the shared users row lives here.
-- The membership-expiry defaulting trigger and effective_max_books() live in
-- the config migration (20261211134558) because they read library_config,
-- which is created there.

CREATE TABLE student_profiles (
    user_id                INTEGER     PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    admission_no           TEXT        NOT NULL,
    department             TEXT        NOT NULL,
    course                 TEXT,
    -- NULL means "inherit student_max_books from library_config".
    max_books              SMALLINT    CHECK (max_books IS NULL OR max_books > 0),
    membership_started_at  DATE        NOT NULL DEFAULT CURRENT_DATE,
    -- Intentionally no DEFAULT: the config migration adds a BEFORE INSERT
    -- trigger that fills it from library_config.membership_duration_months.
    membership_expires_at  DATE        NOT NULL,
    created_at             TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at             TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT student_profiles_membership_window
        CHECK (membership_expires_at > membership_started_at)
);

-- Admission numbers are case-insensitive.
CREATE UNIQUE INDEX student_profiles_admission_lower_idx
    ON student_profiles (lower(admission_no));
CREATE INDEX student_profiles_department_idx
    ON student_profiles (department);

CREATE TRIGGER student_profiles_set_updated_at
    BEFORE UPDATE ON student_profiles
    FOR EACH ROW
    EXECUTE FUNCTION set_updated_at();
