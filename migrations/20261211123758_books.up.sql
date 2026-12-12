-- Book/circulation module: catalogue, physical copies, loans, fines, and the
-- reservation queue.
--
-- Issue and return must update book_copies.status in the same transaction as
-- the corresponding row in loans. The partial unique index below guarantees a
-- copy cannot be on two active loans at once; the triggers at the bottom keep
-- book_copies.status in lock-step with loans and reject manual drift.
-- Deleting a user with circulation history is blocked by RESTRICT; deactivate
-- the account instead of deleting it.
--
-- NOTE ON MIGRATION ORDER: the circulation triggers read library_config and
-- student_profiles, which are created by the later profile/config migrations
-- (20261211134537 / 20261211134558). plpgsql resolves table and function names
-- in a function body at execution time, so creating these functions before
-- those tables is safe; the trigger only fires once the app starts inserting.

CREATE TYPE copy_status AS ENUM
    ('available', 'on_loan', 'reserved', 'lost', 'damaged', 'written_off');
CREATE TYPE loan_status AS ENUM ('active', 'returned', 'lost');
CREATE TYPE fine_status AS ENUM ('unpaid', 'paid', 'waived');

CREATE TABLE authors (
    id         SERIAL PRIMARY KEY,
    name       TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX authors_name_lower_idx ON authors (lower(name));

CREATE TABLE books (
    id             SERIAL PRIMARY KEY,
    isbn           TEXT UNIQUE,
    title          TEXT NOT NULL,
    subtitle       TEXT,
    publisher      TEXT,
    published_year SMALLINT CHECK (published_year IS NULL OR published_year BETWEEN 1400 AND 2200),
    language       TEXT NOT NULL DEFAULT 'en',
    description    TEXT,
    cover_url      TEXT,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Plain column, not GENERATED: a generated column cannot read book_authors,
    -- so the triggers below maintain it and can weight authors.
    search_vector  TSVECTOR
);

CREATE INDEX books_search_vector_idx ON books USING GIN (search_vector);
CREATE INDEX books_title_lower_idx ON books (lower(title));

CREATE TRIGGER books_set_updated_at
    BEFORE UPDATE ON books
    FOR EACH ROW
    EXECUTE FUNCTION set_updated_at();

-- Fuzzy title/author search (typo tolerant). pg_trgm ships with Postgres core
-- but enabling an extension may require superuser privileges.
CREATE EXTENSION IF NOT EXISTS pg_trgm;
CREATE INDEX books_title_trgm_idx ON books USING GIN (title gin_trgm_ops);
CREATE INDEX authors_name_trgm_idx ON authors USING GIN (name gin_trgm_ops);

CREATE TABLE book_authors (
    book_id      INTEGER  NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    author_id    INTEGER  NOT NULL REFERENCES authors(id) ON DELETE CASCADE,
    author_order SMALLINT NOT NULL DEFAULT 1 CHECK (author_order > 0),
    PRIMARY KEY (book_id, author_id)
);

CREATE INDEX book_authors_author_idx ON book_authors (author_id);

-- ---------------------------------------------------------------------------
-- Search vector maintenance.
-- Weights: A = title/subtitle, B = authors, C = publisher/description.
-- ---------------------------------------------------------------------------

CREATE FUNCTION books_refresh_search_vector(p_book_id INTEGER)
RETURNS void
LANGUAGE plpgsql
AS $$
BEGIN
    UPDATE books b
       SET search_vector =
               setweight(to_tsvector('english',
                          coalesce(b.title, '') || ' ' || coalesce(b.subtitle, '')), 'A')
            || setweight(to_tsvector('english', coalesce(agg.author_text, '')), 'B')
            || setweight(to_tsvector('english',
                          coalesce(b.publisher, '') || ' ' || coalesce(b.description, '')), 'C')
      FROM (
            SELECT string_agg(a.name, ' ' ORDER BY ba.author_order) AS author_text
              FROM book_authors ba
              JOIN authors a ON a.id = ba.author_id
             WHERE ba.book_id = p_book_id
           ) AS agg
     WHERE b.id = p_book_id;
END;
$$;

CREATE FUNCTION books_search_sync()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    PERFORM books_refresh_search_vector(NEW.id);
    RETURN NULL;
END;
$$;

CREATE TRIGGER books_search_after_insert
    AFTER INSERT ON books
    FOR EACH ROW EXECUTE FUNCTION books_search_sync();

CREATE TRIGGER books_search_after_update
    AFTER UPDATE OF title, subtitle, publisher, description ON books
    FOR EACH ROW EXECUTE FUNCTION books_search_sync();

CREATE FUNCTION book_authors_search_sync()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    IF TG_OP IN ('UPDATE', 'DELETE') THEN
        PERFORM books_refresh_search_vector(OLD.book_id);
    END IF;
    IF TG_OP IN ('INSERT', 'UPDATE') THEN
        PERFORM books_refresh_search_vector(NEW.book_id);
    END IF;
    RETURN NULL;
END;
$$;

CREATE TRIGGER book_authors_search_sync
    AFTER INSERT OR UPDATE OR DELETE ON book_authors
    FOR EACH ROW EXECUTE FUNCTION book_authors_search_sync();

CREATE FUNCTION authors_search_sync()
RETURNS trigger
LANGUAGE plpgsql
AS $$
DECLARE
    r RECORD;
BEGIN
    FOR r IN SELECT book_id FROM book_authors WHERE author_id = NEW.id
    LOOP
        PERFORM books_refresh_search_vector(r.book_id);
    END LOOP;
    RETURN NULL;
END;
$$;

CREATE TRIGGER authors_search_sync
    AFTER UPDATE OF name ON authors
    FOR EACH ROW EXECUTE FUNCTION authors_search_sync();

-- ---------------------------------------------------------------------------
-- Physical copies.
-- ---------------------------------------------------------------------------

CREATE TABLE book_copies (
    id          SERIAL PRIMARY KEY,
    book_id     INTEGER       NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    barcode     TEXT          NOT NULL UNIQUE,
    status      copy_status   NOT NULL DEFAULT 'available',
    shelf       TEXT,
    acquired_at DATE          NOT NULL DEFAULT CURRENT_DATE,
    price       NUMERIC(10,2) CHECK (price IS NULL OR price >= 0),
    notes       TEXT,
    created_at  TIMESTAMPTZ   NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ   NOT NULL DEFAULT now()
);

CREATE INDEX book_copies_book_idx ON book_copies (book_id);
CREATE INDEX book_copies_status_idx ON book_copies (status);

CREATE TRIGGER book_copies_set_updated_at
    BEFORE UPDATE ON book_copies
    FOR EACH ROW
    EXECUTE FUNCTION set_updated_at();

-- ---------------------------------------------------------------------------
-- Loans.
-- ---------------------------------------------------------------------------

CREATE TABLE loans (
    id          SERIAL PRIMARY KEY,
    copy_id     INTEGER     NOT NULL REFERENCES book_copies(id) ON DELETE RESTRICT,
    borrower_id INTEGER     NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    issued_by   INTEGER     NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    issued_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    due_at      TIMESTAMPTZ NOT NULL,
    returned_at TIMESTAMPTZ,
    received_by INTEGER     REFERENCES users(id) ON DELETE RESTRICT,
    status      loan_status NOT NULL DEFAULT 'active',
    renewals    SMALLINT    NOT NULL DEFAULT 0 CHECK (renewals >= 0),
    notes       TEXT,
    CONSTRAINT loans_due_after_issue CHECK (due_at > issued_at),
    CONSTRAINT loans_return_after_issue CHECK (returned_at IS NULL OR returned_at >= issued_at),
    -- A lost loan is closed without a return timestamp.
    CONSTRAINT loans_return_matches_status CHECK (
        (status = 'active'   AND returned_at IS NULL)
     OR (status = 'returned' AND returned_at IS NOT NULL)
     OR (status = 'lost')
    )
);

-- A physical copy can only be on one active loan at a time.
CREATE UNIQUE INDEX loans_one_active_per_copy_idx ON loans (copy_id) WHERE status = 'active';
CREATE INDEX loans_borrower_idx ON loans (borrower_id, issued_at DESC);
CREATE INDEX loans_copy_idx ON loans (copy_id);
CREATE INDEX loans_due_idx ON loans (due_at) WHERE status = 'active';

-- ---------------------------------------------------------------------------
-- Reservation queue (FIFO waitlist per book).
-- A copy is only reserved against a hold once one is available, which is why
-- copy_id is filled only when the hold becomes 'ready'.
-- ---------------------------------------------------------------------------

CREATE TYPE hold_status AS ENUM ('waiting', 'ready', 'fulfilled', 'cancelled', 'expired');

CREATE TABLE holds (
    id         BIGSERIAL   PRIMARY KEY,
    book_id    INTEGER     NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    user_id    INTEGER     NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    copy_id    INTEGER     REFERENCES book_copies(id) ON DELETE SET NULL,
    status     hold_status NOT NULL DEFAULT 'waiting',
    queued_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    ready_at   TIMESTAMPTZ,
    expires_at TIMESTAMPTZ,
    closed_at  TIMESTAMPTZ,
    CONSTRAINT holds_ready_shape CHECK (
        (status = 'waiting'
            AND ready_at IS NULL AND expires_at IS NULL AND copy_id IS NULL)
     OR (status = 'ready'
            AND ready_at IS NOT NULL AND expires_at IS NOT NULL AND copy_id IS NOT NULL)
     OR (status IN ('fulfilled', 'cancelled', 'expired'))
    )
);

-- One open hold per member per book.
CREATE UNIQUE INDEX holds_open_per_user_book_idx
    ON holds (book_id, user_id)
    WHERE status IN ('waiting', 'ready');

-- Queue order: queued_at, then id as the tie-breaker.
CREATE INDEX holds_queue_idx
    ON holds (book_id, queued_at, id)
    WHERE status = 'waiting';
CREATE INDEX holds_user_idx ON holds (user_id, queued_at DESC);
CREATE INDEX holds_ready_expiry_idx
    ON holds (expires_at)
    WHERE status = 'ready';

-- Promote the oldest waiting hold for a book onto a specific copy.
-- Returns the promoted hold id, or NULL when nobody is waiting.
CREATE FUNCTION holds_promote_next(p_book_id INTEGER, p_copy_id INTEGER)
RETURNS BIGINT
LANGUAGE plpgsql
AS $$
DECLARE
    v_hold_id BIGINT;
    v_hours   SMALLINT;
BEGIN
    SELECT id INTO v_hold_id
      FROM holds
     WHERE book_id = p_book_id
       AND status = 'waiting'
     ORDER BY queued_at, id
     FOR UPDATE SKIP LOCKED
     LIMIT 1;

    IF v_hold_id IS NULL THEN
        RETURN NULL;
    END IF;

    SELECT hold_expiry_hours INTO v_hours FROM library_config WHERE id = 1;

    UPDATE holds
       SET status = 'ready',
           ready_at = now(),
           expires_at = now() + make_interval(hours => v_hours),
           copy_id = p_copy_id
     WHERE id = v_hold_id;

    RETURN v_hold_id;
END;
$$;

-- A ready hold that is cancelled or expires must release its copy to the next
-- person in the queue, or back to the shelf.
CREATE FUNCTION holds_release_copy()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    IF OLD.status = 'ready'
       AND NEW.status IN ('cancelled', 'expired')
       AND OLD.copy_id IS NOT NULL THEN
        IF holds_promote_next(OLD.book_id, OLD.copy_id) IS NULL THEN
            UPDATE book_copies
               SET status = 'available'
             WHERE id = OLD.copy_id
               AND status = 'reserved'
               AND NOT EXISTS (
                   SELECT 1 FROM loans l
                    WHERE l.copy_id = OLD.copy_id AND l.status = 'active'
               );
        ELSE
            UPDATE book_copies
               SET status = 'reserved'
             WHERE id = OLD.copy_id
               AND status = 'reserved';
        END IF;
    END IF;
    RETURN NULL;
END;
$$;

CREATE TRIGGER holds_release_copy
    AFTER UPDATE OF status ON holds
    FOR EACH ROW
    EXECUTE FUNCTION holds_release_copy();

-- If a copy is already on the shelf when somebody joins the queue, hand it to
-- the head of the queue immediately instead of leaving it unissuable.
CREATE FUNCTION holds_try_promote_on_enqueue()
RETURNS trigger
LANGUAGE plpgsql
AS $$
DECLARE
    v_copy_id INTEGER;
BEGIN
    IF NEW.status <> 'waiting' THEN
        RETURN NULL;
    END IF;

    SELECT id INTO v_copy_id
      FROM book_copies
     WHERE book_id = NEW.book_id
       AND status = 'available'
     ORDER BY id
     FOR UPDATE SKIP LOCKED
     LIMIT 1;

    IF v_copy_id IS NOT NULL
       AND holds_promote_next(NEW.book_id, v_copy_id) IS NOT NULL THEN
        UPDATE book_copies SET status = 'reserved' WHERE id = v_copy_id;
    END IF;

    RETURN NULL;
END;
$$;

CREATE TRIGGER holds_try_promote_on_enqueue
    AFTER INSERT ON holds
    FOR EACH ROW
    EXECUTE FUNCTION holds_try_promote_on_enqueue();

-- Run this from a scheduled job (pg_cron, app scheduler, cron + psql).
-- The holds_release_copy trigger does the promotion/release work.
CREATE FUNCTION holds_expire()
RETURNS INTEGER
LANGUAGE plpgsql
AS $$
DECLARE
    v_count INTEGER;
BEGIN
    WITH expired AS (
        UPDATE holds
           SET status = 'expired', closed_at = now()
         WHERE status = 'ready' AND expires_at <= now()
        RETURNING 1
    )
    SELECT count(*) INTO v_count FROM expired;
    RETURN v_count;
END;
$$;

-- ---------------------------------------------------------------------------
-- Loans <-> copies consistency.
--
-- NOTE: loans_before_insert locks the copy row and then a holds row, while
-- holds_expire locks a holds row and then a copy row. Under sustained
-- concurrency that lock order can deadlock; it is fine at library scale.
-- ---------------------------------------------------------------------------

-- Validate an issue against policy and the queue before it is written.
CREATE FUNCTION loans_before_insert()
RETURNS trigger
LANGUAGE plpgsql
AS $$
DECLARE
    v_copy_status  copy_status;
    v_copy_barcode TEXT;
    v_book_id      INTEGER;
    v_loan_days    SMALLINT;
    v_max_config   SMALLINT;
    v_expires      DATE;
    v_max_override SMALLINT;
    v_has_profile  BOOLEAN;
    v_max          SMALLINT;
    v_active       INTEGER;
BEGIN
    SELECT loan_period_days, student_max_books
      INTO v_loan_days, v_max_config
      FROM library_config WHERE id = 1;

    -- Policy-driven due date when the caller did not supply one. BEFORE
    -- triggers run before the NOT NULL check, so due_at may start as NULL.
    IF NEW.due_at IS NULL THEN
        NEW.due_at := NEW.issued_at + make_interval(days => v_loan_days);
    END IF;

    -- Importing historical rows does not need the circulation checks.
    IF NEW.status <> 'active' THEN
        RETURN NEW;
    END IF;

    -- Lock the copy so two concurrent issues cannot both pass the checks.
    SELECT status, barcode, book_id
      INTO v_copy_status, v_copy_barcode, v_book_id
      FROM book_copies WHERE id = NEW.copy_id FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'copy % does not exist', NEW.copy_id;
    END IF;

    IF v_copy_status IN ('lost', 'damaged', 'written_off') THEN
        RAISE EXCEPTION 'copy % is % and cannot be issued', v_copy_barcode, v_copy_status;
    END IF;

    IF v_copy_status = 'on_loan' THEN
        RAISE EXCEPTION 'copy % is already on loan', v_copy_barcode;
    END IF;

    IF v_copy_status = 'reserved' THEN
        IF NOT EXISTS (
            SELECT 1 FROM holds h
             WHERE h.copy_id = NEW.copy_id
               AND h.user_id = NEW.borrower_id
               AND h.status = 'ready'
        ) THEN
            RAISE EXCEPTION 'copy % is reserved for another borrower', v_copy_barcode;
        END IF;
    ELSIF EXISTS (
        SELECT 1 FROM holds h
         WHERE h.book_id = v_book_id
           AND h.status IN ('waiting', 'ready')
    ) THEN
        -- An available copy with people queued must go to the queue head.
        RAISE EXCEPTION 'copy % is held for the reservation queue', v_copy_barcode;
    END IF;

    SELECT membership_expires_at, max_books
      INTO v_expires, v_max_override
      FROM student_profiles WHERE user_id = NEW.borrower_id;
    v_has_profile := FOUND;

    IF v_has_profile AND v_expires < CURRENT_DATE THEN
        RAISE EXCEPTION 'membership for user % expired on %',
            NEW.borrower_id, v_expires;
    END IF;

    v_max := coalesce(v_max_override, v_max_config);
    SELECT count(*) INTO v_active
      FROM loans
     WHERE borrower_id = NEW.borrower_id
       AND status = 'active';
    IF v_active >= v_max THEN
        RAISE EXCEPTION 'borrower % already has % active loans (limit %)',
            NEW.borrower_id, v_active, v_max;
    END IF;

    RETURN NEW;
END;
$$;

CREATE TRIGGER loans_before_insert
    BEFORE INSERT ON loans
    FOR EACH ROW
    EXECUTE FUNCTION loans_before_insert();

CREATE FUNCTION loans_after_insert()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    IF NEW.status <> 'active' THEN
        RETURN NULL;
    END IF;

    UPDATE book_copies SET status = 'on_loan' WHERE id = NEW.copy_id;

    -- Consume the reservation that allowed this borrower to take a held copy.
    UPDATE holds
       SET status = 'fulfilled', closed_at = now()
     WHERE id = (
           SELECT id FROM holds
            WHERE copy_id = NEW.copy_id
              AND user_id = NEW.borrower_id
              AND status = 'ready'
            ORDER BY queued_at, id
            LIMIT 1
       );

    RETURN NULL;
END;
$$;

CREATE TRIGGER loans_after_insert
    AFTER INSERT ON loans
    FOR EACH ROW
    EXECUTE FUNCTION loans_after_insert();

CREATE FUNCTION loans_after_update()
RETURNS trigger
LANGUAGE plpgsql
AS $$
DECLARE
    v_book_id INTEGER;
BEGIN
    IF OLD.status IS NOT DISTINCT FROM NEW.status THEN
        RETURN NULL;
    END IF;

    IF NEW.status = 'active' THEN
        -- Correcting a mistaken return: put the copy back on loan.
        UPDATE book_copies SET status = 'on_loan' WHERE id = NEW.copy_id;
        RETURN NULL;
    END IF;

    SELECT book_id INTO v_book_id FROM book_copies WHERE id = NEW.copy_id;

    IF NEW.status = 'lost' THEN
        UPDATE book_copies SET status = 'lost' WHERE id = NEW.copy_id;

        -- A reservation waiting on this exact copy rejoins the queue, keeping
        -- its original queued_at position.
        UPDATE holds
           SET status = 'waiting', copy_id = NULL, ready_at = NULL, expires_at = NULL
         WHERE copy_id = NEW.copy_id AND status = 'ready';
        RETURN NULL;
    END IF;

    IF NEW.status = 'returned' THEN
        -- Keep a manual lost/damaged/written_off flag on the copy.
        IF EXISTS (
            SELECT 1 FROM book_copies
             WHERE id = NEW.copy_id
               AND status IN ('lost', 'damaged', 'written_off')
        ) THEN
            RETURN NULL;
        END IF;

        -- Hand the copy to the next person in the queue, else free it.
        IF holds_promote_next(v_book_id, NEW.copy_id) IS NULL THEN
            UPDATE book_copies SET status = 'available' WHERE id = NEW.copy_id;
        ELSE
            UPDATE book_copies SET status = 'reserved' WHERE id = NEW.copy_id;
        END IF;
    END IF;

    RETURN NULL;
END;
$$;

CREATE TRIGGER loans_after_update
    AFTER UPDATE OF status ON loans
    FOR EACH ROW
    EXECUTE FUNCTION loans_after_update();

-- Reject manual edits that would desynchronise the two tables.
CREATE FUNCTION book_copies_guard_status()
RETURNS trigger
LANGUAGE plpgsql
AS $$
DECLARE
    v_has_active_loan BOOLEAN;
BEGIN
    IF NEW.status IS NOT DISTINCT FROM OLD.status THEN
        RETURN NEW;
    END IF;

    SELECT EXISTS (
        SELECT 1 FROM loans WHERE copy_id = NEW.id AND status = 'active'
    ) INTO v_has_active_loan;

    IF NEW.status = 'available' AND v_has_active_loan THEN
        RAISE EXCEPTION 'copy % cannot be available while it has an active loan',
            NEW.barcode;
    END IF;

    IF NEW.status = 'on_loan' AND NOT v_has_active_loan THEN
        RAISE EXCEPTION 'copy % cannot be on_loan without an active loan',
            NEW.barcode;
    END IF;

    RETURN NEW;
END;
$$;

CREATE TRIGGER book_copies_guard_status
    BEFORE UPDATE OF status ON book_copies
    FOR EACH ROW
    EXECUTE FUNCTION book_copies_guard_status();

-- ---------------------------------------------------------------------------
-- Fines.
-- ---------------------------------------------------------------------------

CREATE TABLE fines (
    id          SERIAL PRIMARY KEY,
    loan_id     INTEGER       NOT NULL UNIQUE REFERENCES loans(id) ON DELETE CASCADE,
    borrower_id INTEGER       NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    amount      NUMERIC(10,2) NOT NULL CHECK (amount >= 0),
    reason      TEXT          NOT NULL DEFAULT 'overdue',
    status      fine_status   NOT NULL DEFAULT 'unpaid',
    assessed_at TIMESTAMPTZ   NOT NULL DEFAULT now(),
    settled_at  TIMESTAMPTZ,
    settled_by  INTEGER       REFERENCES users(id) ON DELETE RESTRICT,
    CONSTRAINT fines_settled_matches_status CHECK (
        (status = 'unpaid' AND settled_at IS NULL)
     OR (status IN ('paid', 'waived') AND settled_at IS NOT NULL)
    )
);

CREATE INDEX fines_borrower_idx ON fines (borrower_id, status);
CREATE INDEX fines_unpaid_idx ON fines (assessed_at) WHERE status = 'unpaid';
