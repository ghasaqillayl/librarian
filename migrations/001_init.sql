-- SQLite persistence for the catalogue.
--
-- This is storage only. Lookups, ordering, autocomplete and recommendations
-- are deliberately NOT done in SQL — they are the hand-written structures in
-- src/{trie,hash_index,avl,graph}.rs, rebuilt from these tables at startup.

CREATE TABLE IF NOT EXISTS books (
    id    INTEGER PRIMARY KEY,
    isbn  TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    author TEXT NOT NULL
);

-- Undirected edge, normalised so a < b. The CHECK plus the primary key make
-- duplicate and self-loop edges impossible at the storage layer.
CREATE TABLE IF NOT EXISTS checkouts (
    a INTEGER NOT NULL REFERENCES books(id),
    b INTEGER NOT NULL REFERENCES books(id),
    PRIMARY KEY (a, b),
    CHECK (a < b)
);
