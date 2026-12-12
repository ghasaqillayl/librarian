-- Library policy. One row (id = 1) holds the circulation settings so the app
-- reads them instead of hardcoding loan periods, fines, and limits.
-- This migration runs last, so it can reference student_profiles (created by
-- 20261211134537) when wiring the defaulting trigger and helper function.

CREATE TABLE library_config (
    id                         SMALLINT      PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    loan_period_days           SMALLINT      NOT NULL DEFAULT 14    CHECK (loan_period_days > 0),
    max_renewals               SMALLINT      NOT NULL DEFAULT 1     CHECK (max_renewals >= 0),
    fine_per_day               NUMERIC(10,2) NOT NULL DEFAULT 5.00  CHECK (fine_per_day >= 0),
    max_fine_per_loan          NUMERIC(10,2)                       CHECK (max_fine_per_loan IS NULL OR max_fine_per_loan >= 0),
    hold_expiry_hours          SMALLINT      NOT NULL DEFAULT 72    CHECK (hold_expiry_hours > 0),
    student_max_books          SMALLINT      NOT NULL DEFAULT 3     CHECK (student_max_books > 0),
    membership_duration_months SMALLINT      NOT NULL DEFAULT 12    CHECK (membership_duration_months > 0),
    updated_at                 TIMESTAMPTZ   NOT NULL DEFAULT now()
);

INSERT INTO library_config (id) VALUES (1);

CREATE TRIGGER library_config_set_updated_at
    BEFORE UPDATE ON library_config
    FOR EACH ROW
    EXECUTE FUNCTION set_updated_at();

COMMENT ON TABLE library_config IS
    'Single-row circulation policy. Read it instead of hardcoding loan/fine values in the app.';

-- Fill membership_expires_at from the configured duration when the caller
-- omits it. BEFORE triggers run before the NOT NULL check, so this is safe.
CREATE FUNCTION student_profiles_apply_defaults()
RETURNS trigger
LANGUAGE plpgsql
AS $$
DECLARE
    v_months SMALLINT;
BEGIN
    IF NEW.membership_started_at IS NULL THEN
        NEW.membership_started_at := CURRENT_DATE;
    END IF;

    IF NEW.membership_expires_at IS NULL THEN
        SELECT membership_duration_months INTO v_months
          FROM library_config WHERE id = 1;
        NEW.membership_expires_at :=
            (NEW.membership_started_at + make_interval(months => v_months))::date;
    END IF;

    RETURN NEW;
END;
$$;

CREATE TRIGGER student_profiles_apply_defaults
    BEFORE INSERT ON student_profiles
    FOR EACH ROW
    EXECUTE FUNCTION student_profiles_apply_defaults();

-- Effective borrowing limit: profile override, else the global default.
-- Returns NULL only if the user does not exist.
-- SQL-language function, so both tables must already exist (this is why it
-- lives in the last migration).
CREATE FUNCTION effective_max_books(p_user_id INTEGER)
RETURNS SMALLINT
LANGUAGE sql
STABLE
AS $$
    SELECT coalesce(
               sp.max_books,
               (SELECT student_max_books FROM library_config WHERE id = 1)
           )
      FROM users u
      LEFT JOIN student_profiles sp ON sp.user_id = u.id
     WHERE u.id = p_user_id;
$$;
