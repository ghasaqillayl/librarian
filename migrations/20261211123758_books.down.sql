-- Revert the book/circulation module (children before parents).
-- Dropping a table also drops the triggers attached to it; the plpgsql helper
-- functions survive that, so they are dropped explicitly afterwards.
-- set_updated_at() is owned by the users migration and must NOT be dropped here.

DROP TABLE IF EXISTS holds;
DROP TABLE IF EXISTS fines;
DROP TABLE IF EXISTS loans;
DROP TABLE IF EXISTS book_copies;
DROP TABLE IF EXISTS book_authors;
DROP TABLE IF EXISTS books;
DROP TABLE IF EXISTS authors;

DROP FUNCTION IF EXISTS holds_expire();
DROP FUNCTION IF EXISTS holds_try_promote_on_enqueue();
DROP FUNCTION IF EXISTS holds_release_copy();
DROP FUNCTION IF EXISTS holds_promote_next(INTEGER, INTEGER);
DROP FUNCTION IF EXISTS loans_before_insert();
DROP FUNCTION IF EXISTS loans_after_insert();
DROP FUNCTION IF EXISTS loans_after_update();
DROP FUNCTION IF EXISTS book_copies_guard_status();
DROP FUNCTION IF EXISTS authors_search_sync();
DROP FUNCTION IF EXISTS book_authors_search_sync();
DROP FUNCTION IF EXISTS books_search_sync();
DROP FUNCTION IF EXISTS books_refresh_search_vector(INTEGER);

DROP TYPE IF EXISTS hold_status;
DROP TYPE IF EXISTS fine_status;
DROP TYPE IF EXISTS loan_status;
DROP TYPE IF EXISTS copy_status;

-- pg_trgm is deliberately left enabled: extensions are database-wide and may
-- be used by other tables.
