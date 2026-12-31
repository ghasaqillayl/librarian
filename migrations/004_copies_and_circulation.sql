-- Physical inventory, real circulation, holds, fines and a time-aware co-borrow projection.
CREATE TABLE IF NOT EXISTS copies (
    id          INTEGER PRIMARY KEY,
    book_id     INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    barcode     TEXT NOT NULL UNIQUE,
    shelf       TEXT NOT NULL,
    condition   TEXT NOT NULL DEFAULT 'good'
                CHECK (condition IN ('new','good','fair','poor','damaged')),
    status      TEXT NOT NULL DEFAULT 'available'
                CHECK (status IN ('available','loaned','on_hold','lost','repair')),
    acquired_at TEXT NOT NULL,
    notes       TEXT
);
CREATE INDEX IF NOT EXISTS idx_copies_book   ON copies(book_id);
CREATE INDEX IF NOT EXISTS idx_copies_status ON copies(status);
CREATE INDEX IF NOT EXISTS idx_copies_shelf  ON copies(shelf);

CREATE TABLE IF NOT EXISTS loans (
    id              INTEGER PRIMARY KEY,
    copy_id         INTEGER NOT NULL REFERENCES copies(id) ON DELETE RESTRICT,
    book_id         INTEGER NOT NULL REFERENCES books(id) ON DELETE RESTRICT,
    patron_id       INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    checked_out_at  TEXT NOT NULL,
    due_at          TEXT NOT NULL,
    returned_at     TEXT,
    renewal_count   INTEGER NOT NULL DEFAULT 0 CHECK (renewal_count >= 0),
    processed_by    INTEGER REFERENCES users(id),
    CHECK (returned_at IS NULL OR returned_at >= checked_out_at)
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_loans_one_active_per_copy
    ON loans(copy_id) WHERE returned_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_loans_patron ON loans(patron_id, returned_at);
CREATE INDEX IF NOT EXISTS idx_loans_book   ON loans(book_id);
CREATE INDEX IF NOT EXISTS idx_loans_due    ON loans(due_at) WHERE returned_at IS NULL;

CREATE TABLE IF NOT EXISTS holds (
    id          INTEGER PRIMARY KEY,
    book_id     INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    patron_id   INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    placed_at   TEXT NOT NULL,
    expires_at  TEXT,
    status      TEXT NOT NULL CHECK (status IN ('waiting','ready','fulfilled','cancelled','expired'))
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_holds_one_active_per_patron_book
    ON holds(book_id, patron_id) WHERE status IN ('waiting','ready');
CREATE INDEX IF NOT EXISTS idx_holds_queue ON holds(book_id, status, placed_at);

CREATE TABLE IF NOT EXISTS fines (
    id          INTEGER PRIMARY KEY,
    patron_id   INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    loan_id     INTEGER REFERENCES loans(id) ON DELETE SET NULL,
    amount      REAL NOT NULL CHECK (amount >= 0),
    reason      TEXT NOT NULL CHECK (reason IN ('overdue','damaged','lost')),
    assessed_at TEXT NOT NULL,
    paid_at     TEXT,
    paid_by     INTEGER REFERENCES users(id),
    status      TEXT NOT NULL DEFAULT 'unpaid' CHECK (status IN ('unpaid','paid','waived'))
);
CREATE INDEX IF NOT EXISTS idx_fines_patron ON fines(patron_id, status);

-- Wipe synthetic co-borrow edges; `checkouts` is now a derived, time-aware
-- projection rebuilt from real `loans`.
DROP TABLE IF EXISTS checkouts;
CREATE TABLE checkouts (
    a                INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    b                INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    weight           INTEGER NOT NULL DEFAULT 1 CHECK (weight >= 1),
    decayed_weight   REAL NOT NULL CHECK (decayed_weight > 0),
    last_coborrow_at TEXT NOT NULL,
    PRIMARY KEY (a, b),
    CHECK (a < b)
);
CREATE INDEX IF NOT EXISTS idx_checkouts_b ON checkouts(b, a);
CREATE INDEX IF NOT EXISTS idx_checkouts_recent ON checkouts(last_coborrow_at DESC);
