-- Reporting module: audit trail plus read-only views consumed by src/report.
-- Depends on users, books, book_copies, loans and fines.
-- Views are intentionally unindexed/aggregating; for large data sets promote
-- the expensive ones to materialized views and refresh them on a schedule.

CREATE TABLE audit_log (
    id         BIGSERIAL PRIMARY KEY,
    actor_id   INTEGER     REFERENCES users(id) ON DELETE SET NULL,
    action     TEXT        NOT NULL,
    entity     TEXT        NOT NULL,
    entity_id  TEXT,
    payload    JSONB,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX audit_log_created_idx ON audit_log (created_at DESC);
CREATE INDEX audit_log_actor_idx ON audit_log (actor_id, created_at DESC);
CREATE INDEX audit_log_entity_idx ON audit_log (entity, entity_id);
CREATE INDEX audit_log_payload_gin_idx ON audit_log USING GIN (payload);

CREATE VIEW v_book_availability AS
SELECT b.id AS book_id,
       b.isbn,
       b.title,
       count(c.id)                                                 AS total_copies,
       count(c.id) FILTER (WHERE c.status = 'available')           AS available_copies,
       count(c.id) FILTER (WHERE c.status = 'on_loan')             AS on_loan_copies,
       count(c.id) FILTER (WHERE c.status IN ('lost', 'damaged', 'written_off')) AS unavailable_copies
FROM books b
LEFT JOIN book_copies c ON c.book_id = b.id
GROUP BY b.id, b.isbn, b.title;

CREATE VIEW v_active_loans AS
SELECT l.id AS loan_id,
       l.copy_id,
       c.barcode,
       b.id AS book_id,
       b.title,
       u.id AS borrower_id,
       u.username AS borrower_username,
       u.email AS borrower_email,
       l.issued_at,
       l.due_at,
       (l.due_at < now()) AS is_overdue,
       GREATEST(0, floor(EXTRACT(EPOCH FROM (now() - l.due_at)) / 86400))::int AS days_overdue
FROM loans l
JOIN book_copies c ON c.id = l.copy_id
JOIN books b ON b.id = c.book_id
JOIN users u ON u.id = l.borrower_id
WHERE l.status = 'active';

CREATE VIEW v_overdue_loans AS
SELECT loan_id,
       copy_id,
       barcode,
       book_id,
       title,
       borrower_id,
       borrower_username,
       borrower_email,
       issued_at,
       due_at,
       days_overdue
FROM v_active_loans
WHERE is_overdue;

-- Sub-selects avoid the row fan-out you get when joining loans and fines
-- directly onto users (a borrower with 3 loans and 2 fines would otherwise
-- report inflated counts).
CREATE VIEW v_borrower_activity AS
SELECT u.id AS user_id,
       u.username,
       u.email,
       coalesce(l.active_loans, 0)   AS active_loans,
       coalesce(l.returned_loans, 0) AS returned_loans,
       coalesce(l.overdue_loans, 0)  AS overdue_loans,
       coalesce(f.unpaid_total, 0)::numeric(10,2) AS unpaid_fines
FROM users u
LEFT JOIN (
    SELECT borrower_id,
           count(*) FILTER (WHERE status = 'active')   AS active_loans,
           count(*) FILTER (WHERE status = 'returned') AS returned_loans,
           count(*) FILTER (WHERE status = 'active' AND due_at < now()) AS overdue_loans
    FROM loans
    GROUP BY borrower_id
) l ON l.borrower_id = u.id
LEFT JOIN (
    SELECT borrower_id, sum(amount) AS unpaid_total
    FROM fines
    WHERE status = 'unpaid'
    GROUP BY borrower_id
) f ON f.borrower_id = u.id;

CREATE VIEW v_popular_books AS
SELECT b.id AS book_id,
       b.isbn,
       b.title,
       count(l.id) AS times_issued,
       count(l.id) FILTER (WHERE l.issued_at >= now() - interval '30 days') AS issued_last_30_days
FROM books b
LEFT JOIN book_copies c ON c.book_id = b.id
LEFT JOIN loans l ON l.copy_id = c.id
GROUP BY b.id, b.isbn, b.title;

-- Long format so the report layer can plot issues, returns and fines on one
-- time axis: filter on day and sum the column you need.
CREATE VIEW v_daily_circulation AS
SELECT issued_at::date AS day,
       count(*)::bigint AS loans_issued,
       0::bigint        AS loans_returned,
       0::numeric(12,2) AS fines_assessed
FROM loans
GROUP BY issued_at::date
UNION ALL
SELECT returned_at::date,
       0::bigint,
       count(*)::bigint,
       0::numeric(12,2)
FROM loans
WHERE returned_at IS NOT NULL
GROUP BY returned_at::date
UNION ALL
SELECT assessed_at::date,
       0::bigint,
       0::bigint,
       coalesce(sum(amount), 0)::numeric(12,2)
FROM fines
GROUP BY assessed_at::date;
