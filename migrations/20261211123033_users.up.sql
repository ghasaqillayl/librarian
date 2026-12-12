-- User accounts and roles.

CREATE TYPE user_role AS ENUM ('librarian', 'student', 'admin');

-- Generic updated_at trigger, reused by every module that has the column.
CREATE FUNCTION set_updated_at()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    NEW.updated_at := now();
    RETURN NEW;
END;
$$;

CREATE TABLE users (
    id            SERIAL PRIMARY KEY,
    username      VARCHAR(50)  NOT NULL,
    role          user_role    NOT NULL DEFAULT 'student',
    -- Accounts are deactivated, never deleted: loans/fines RESTRICT deletion,
    -- and the circulation module expects this flag to exist.
    is_active     BOOLEAN      NOT NULL DEFAULT true,
    email         VARCHAR(100) NOT NULL,
    password_hash VARCHAR(255) NOT NULL,
    created_at    TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ  NOT NULL DEFAULT now()
);

-- Identity is case-insensitive: 'Alice@x.com' and 'alice@x.com' are one account.
CREATE UNIQUE INDEX users_username_lower_idx ON users (lower(username));
CREATE UNIQUE INDEX users_email_lower_idx ON users (lower(email));

CREATE TRIGGER users_set_updated_at
    BEFORE UPDATE ON users
    FOR EACH ROW
    EXECUTE FUNCTION set_updated_at();
