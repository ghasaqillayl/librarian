-- Revert the reporting module.
-- v_overdue_loans depends on v_active_loans, so drop it first.
DROP VIEW IF EXISTS v_daily_circulation;
DROP VIEW IF EXISTS v_popular_books;
DROP VIEW IF EXISTS v_borrower_activity;
DROP VIEW IF EXISTS v_overdue_loans;
DROP VIEW IF EXISTS v_active_loans;
DROP VIEW IF EXISTS v_book_availability;

DROP TABLE IF EXISTS audit_log;
