-- Let the catalogue availability subquery search copies by (book_id, status)
-- instead of scanning the low-selectivity copies(status) index for every book.
CREATE INDEX IF NOT EXISTS idx_copies_book_status ON copies(book_id, status);
