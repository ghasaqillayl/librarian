-- Enriched Open Library metadata, raw subjects and derived coarse genres.
ALTER TABLE books ADD COLUMN publish_year INTEGER;
ALTER TABLE books ADD COLUMN language     TEXT;
ALTER TABLE books ADD COLUMN publisher    TEXT;
ALTER TABLE books ADD COLUMN cover_id     INTEGER;

CREATE TABLE IF NOT EXISTS book_subjects (
    book_id INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    subject TEXT NOT NULL,
    PRIMARY KEY (book_id, subject)
);
CREATE INDEX IF NOT EXISTS idx_book_subjects_subject ON book_subjects(subject);

CREATE TABLE IF NOT EXISTS book_genres (
    book_id INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    genre   TEXT NOT NULL,
    PRIMARY KEY (book_id, genre)
);
CREATE INDEX IF NOT EXISTS idx_book_genres_genre ON book_genres(genre);

CREATE INDEX IF NOT EXISTS idx_books_author ON books(author);
CREATE INDEX IF NOT EXISTS idx_books_year   ON books(publish_year);
CREATE INDEX IF NOT EXISTS idx_books_lang   ON books(language);
