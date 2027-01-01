-- Track which physical copy is reserved for a ready hold pickup.
-- Existing ready holds keep NULL and fall back to the book's on_hold copy.
ALTER TABLE holds ADD COLUMN copy_id INTEGER REFERENCES copies(id) ON DELETE SET NULL;
CREATE INDEX IF NOT EXISTS idx_holds_copy ON holds(copy_id);
