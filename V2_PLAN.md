# Librarian v2 — Phase-by-Phase Implementation Plan

Goal: add authentication/2FA/approval, roles (admin, staff, patron), analytics, enriched
metadata filtering, remote cover thumbnails, live cache refresh, real copy inventory, and a
real loan/return/holds/fines circulation system whose history drives a **time-aware** co-borrow
graph and recommendations — plus targeted upgrades to the hand-written data structures.

Order of work: **Phase 1 prerequisites → Phase 2 DB migrations → Phase 3 Backend (5 subphases)
→ Phase 4 Frontend (3 subphases) → Phase 5 verification**.

Design invariants:
- SQLite (`librarian.sqlite3`) remains the durable source of truth.
- The hand-written in-memory structures (Trie, HashIndex, AVL, CoBorrowGraph, plus the new
  InvertedIndex and LRU cache) are rebuilt from SQLite at startup and on cache refresh.
- `checkouts(a, b, weight)` stops being synthetic seed data and becomes a derived,
  **time-aware** projection rebuilt from real `loans` history (exponential recency decay).
- No cover images are downloaded or stored locally; only Open Library cover IDs are stored.
- Ranking is deterministic and predictable; no opaque IDF/ML scoring.

Decisions confirmed with the user:
| Topic | Decision |
|---|---|
| Synthetic checkouts | Wipe 19,991 synthetic edges; seed realistic demo patrons/copies/loans/holds/fines from which the co-borrow graph is rebuilt |
| Physical copies | 1–3 copies for ~10,000 active books (~20k–30k copy rows) with barcodes, shelves, conditions |
| Pending student accounts | Blocked from authenticated access until admin/staff approval (`403 account_pending`) |
| Genres | Coarse derived genre buckets + raw Open Library subjects |
| Circulation policy | 14-day loan, max 5 active loans, max 2 renewals (blocked if holds exist), 3-day hold pickup, 0.25/day overdue fine, staff marks fines paid |
| Cover images | Lazy-loaded `covers.openlibrary.org` URLs with graceful fallback |
| Graph recency | Exponential decay with a 90-day half-life (tunable per request); recent co-borrows rank above old high-count edges |
| Password strength | `zxcvbn` score ≥ 3 for patrons, ≥ 4 for admin/staff (including CLI), with feedback |
| Search split | Inverted index (`HashMap<token, postings>`) replaces SQL `LIKE` for full-text `q`; Tries handle title/author/patron prefix autocomplete |
| Ranking | Predictable: `(field weight, popularity, title asc)` for search; `(popularity desc, label asc)` for Trie ties; `(decayed distance, title asc)` for recommendations. No IDF |
| Trie ordering | `Trie::prefixes` ranks matches by stored popularity inside `trie.rs` using a bounded heap |
| LRU cache | Cache last 512 recommendation results in memory; clear on checkout and cache refresh |
| Accent folding | `unicode-normalization` NFKD + strip combining marks in `src/lib.rs::normalise` for both Trie and AVL keys |
| AVL paging | Add per-node `size` for O(log n) rank-based `in_order_page` (pagination and range) |
| HashIndex layout | Flat `Vec<Slot>` with linear probing + tombstones, always power-of-two capacity, proper dynamic grow |
| Graph maintenance | Targeted in-memory edge/node updates on book edits; early-exit Dijkstra; two-pointer sliding window for co-borrow rebuild |
| Security/ops | `tower_governor` rate limiting on auth routes; async hourly background cleaner for expired sessions, 2FA codes and holds |

---

## Phase 1 — Prerequisites: data enrichment & dependencies

**1.1 Cargo dependencies** (`Cargo.toml`) — all already present in the local cargo cache:
- `argon2 = "0.6"` (Argon2id password hashing)
- `rand = "0.8"` (session tokens, 2FA codes, demo data)
- `sha2 = "0.10"` and `hex = "0.4"` (session token hashing)
- `chrono = { version = "0.4", features = ["serde"] }` (RFC3339 timestamps, due dates, fine math)
- `zxcvbn = { version = "3.1.1", default-features = false }` (password strength estimation)
- `unicode-normalization = "0.1"` (NFKD accent folding for Trie/AVL keys)
- `tower_governor = { version = "0.8", default-features = false, features = ["axum"] }` (auth rate limiting)
- `lru = "0.16"` (bounded LRU cache for recommendations)
- `axum-extra = "0.10"` is cached but its `cookie` feature needs the uncached `cookie` crate;
  implement session cookies directly with `axum::http::HeaderValue` (`Set-Cookie`) and
  `Cookie` header parsing to keep offline builds working.

**1.2 Enrich extraction script** (`scripts/extract_openlibrary.py`):
- Extend CSV output from `isbn,title,author` to:
  `isbn,title,author,publish_year,language,publisher,cover_id,subjects`
- Parse `publish_date` with a 4-digit year regex (clamp/ignore implausible years `< 1000` or `> 2100`),
  take first `languages[].key` suffix (e.g. `/languages/eng` → `eng`), first `publishers[0]`,
  first `covers[0]` integer, and up to 10 `subjects` joined by `|`.
- Write `D:\Users\USER\book_data\books_enriched.csv` (100,000 rows; ~97% year, ~84% language,
  ~57% subjects, ~33% cover IDs).

**1.3 New CLI commands** (`src/cli.rs`):
- `cargo run -- enrich --from-csv <PATH>`: in one transaction, `UPDATE books SET publish_year=?,
  language=?, publisher=?, cover_id=? WHERE isbn=?` for every CSV row; delete and repopulate
  `book_subjects` / `book_genres` derived from `subjects`. Never changes `books.id`, ISBN,
  title, author, or `checkouts`. Prints matched/unmatched counts.
- `cargo run -- admin create --email <EMAIL> --name <NAME> --password <PASSWORD>`: creates
  the first approved `admin` user (zxcvbn score ≥ 4 + Argon2id hash). Also `admin list`.
- `cargo run -- circulation seed [--patrons N] [--books N]`: generates demo patrons,
  1–3 copies for ~10,000 active books, ~2,000–4,000 real loans spread across the past 12 months
  (active + returned + overdue, with a recency bias so recent co-borrows are distinguishable),
  holds, and fines, then rebuilds time-decayed `checkouts` from those loans. Deterministic with
  `--seed`.

**Phase 1 exit criteria:** `cargo build --offline` succeeds; `books_enriched.csv` produced;
`admin create` creates a usable admin in SQLite.

---

## Phase 2 — Database level: required migrations

All migrations live in `migrations/` and run via `sqlx::migrate!("./migrations")`.
Every timestamp is RFC3339 UTC `TEXT`; monetary amounts are `REAL` with `CHECK >= 0`.

### `migrations/002_auth_and_users.sql`
```sql
CREATE TABLE IF NOT EXISTS users (
    id                    INTEGER PRIMARY KEY,
    email                 TEXT NOT NULL UNIQUE COLLATE NOCASE,
    display_name          TEXT NOT NULL,
    password_hash         TEXT NOT NULL,          -- Argon2id PHC string
    role                  TEXT NOT NULL CHECK (role IN ('admin','staff','patron')),
    status                TEXT NOT NULL DEFAULT 'pending'
                          CHECK (status IN ('pending','approved','rejected','suspended')),
    card_number           TEXT UNIQUE,            -- assigned on approval for patrons
    two_factor_code_hash  TEXT,                   -- SHA-256 of 6-digit signup code
    two_factor_expires_at TEXT,
    two_factor_attempts   INTEGER NOT NULL DEFAULT 0,
    created_at            TEXT NOT NULL,
    approved_at           TEXT,
    approved_by           INTEGER REFERENCES users(id)
);
CREATE INDEX IF NOT EXISTS idx_users_status_role ON users(status, role);
CREATE INDEX IF NOT EXISTS idx_users_card ON users(card_number);

CREATE TABLE IF NOT EXISTS sessions (
    token_hash TEXT PRIMARY KEY,                  -- SHA-256 hex of random 32-byte token
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sessions_user ON sessions(user_id);
CREATE INDEX IF NOT EXISTS idx_sessions_expiry ON sessions(expires_at);
```

### `migrations/003_catalogue_metadata.sql`
```sql
ALTER TABLE books ADD COLUMN publish_year INTEGER;
ALTER TABLE books ADD COLUMN language     TEXT;    -- ISO 639-2 code, e.g. 'eng'
ALTER TABLE books ADD COLUMN publisher    TEXT;
ALTER TABLE books ADD COLUMN cover_id     INTEGER; -- Open Library cover ID, never downloaded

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
```
- Coarse genre mapping (`src/metadata.rs`): lowercase each subject, map keyword sets to
  buckets such as `Fiction`, `History`, `Biography`, `Science`, `Technology`, `Art`,
  `Religion`, `Philosophy`, `Law`, `Politics`, `Education`, `Language`, `Literature`,
  `Medicine`, `Music`, `Sports`, `Travel`, `Children`, `Reference`; books with no match get
  `Unclassified`. A book can have multiple genres.
- `db::load` selects the new columns so `Catalog::Book` carries them into the in-memory
  structures.

### `migrations/004_copies_and_circulation.sql`
```sql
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
    expires_at  TEXT,                             -- pickup deadline when status='ready'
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

-- Clear synthetic co-borrow edges. From now on `checkouts` is a derived, time-aware
-- projection maintained from real `loans` by db::rebuild_checkouts_from_loans().
DROP TABLE IF EXISTS checkouts;
CREATE TABLE checkouts (
    a                INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    b                INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    weight           INTEGER NOT NULL DEFAULT 1 CHECK (weight >= 1),
    decayed_weight   REAL NOT NULL CHECK (decayed_weight > 0),  -- Σ 0.5^(age_days / HALF_LIFE)
    last_coborrow_at TEXT NOT NULL,                            -- RFC3339 UTC of newest event
    PRIMARY KEY (a, b),
    CHECK (a < b)
);
CREATE INDEX IF NOT EXISTS idx_checkouts_b ON checkouts(b, a);
CREATE INDEX IF NOT EXISTS idx_checkouts_recent ON checkouts(last_coborrow_at DESC);
```
- **Co-borrow definition (time-aware):** two distinct books borrowed by the same patron whose
  `checked_out_at` timestamps fall within 30 days of each other. Each occurrence contributes
  `1` event at `t = max(checked_out_at of the two loans)`. For an edge, we store:
  - `weight` = raw lifetime event count (for display/analytics),
  - `decayed_weight` = `Σ 0.5^((now - t_i) / H)` with half-life `H = 90` days (default,
    configurable via `COBORROW_HALF_LIFE_DAYS`),
  - `last_coborrow_at` = timestamp of the most recent event.
- Because exponential decay is memoryless, incremental updates are exact without storing every
  event: at `t1`, `decayed_weight(t1) = decayed_weight(t0) * 0.5^((t1-t0)/H) + 1`.
  `db::rebuild_checkouts_from_loans(pool, half_life_days, now)` recomputes exact values from
  `loans` during cache refresh or demo seeding.
- `CoBorrowGraph` changes from `HashMap<i32, Vec<(i32, u32)>>` to weighted edges carrying
  `(decayed_score, raw_weight, last_coborrow_at)`. `recommend` cost uses the decayed score:
  `cost = max(DIST_SCALE / decayed_score, MIN_COST)` (`DIST_SCALE = 1000`, `MIN_COST = 10`),
  so a fresh single co-borrow (~score 1 → distance 1.0) outranks an edge with 10 events from
  a year ago (~score 0.04 at 90-day half-life). `Catalog` also stores the snapshot timestamp
  so queries apply lazy decay `score * 0.5^((now - snapshot_at)/H)` between refreshes.
- `db::delete_book` must also clean up `copies`, active `loans`, `holds`, and `fines`
  referencing the book (in a transaction); `AppState` catalog refresh follows every delete.

**Phase 2 exit criteria:** fresh DB and existing 100k-row DB both migrate cleanly;
`books` retains all 100,000 rows and IDs; 2FA/auth/copies/circulation tables exist.

---

## Phase 3 — Backend

### 3.1 Auth, sessions, roles, admin CLI & server hardening

New modules: `src/auth.rs` (hashing, zxcvbn, 2FA, sessions), `src/server/extractors.rs`
(`AuthUser`, `RequireStaff`, `RequireAdmin`), extend `src/appstate.rs`, `src/errors.rs`,
`src/server/error.rs`, `src/server/dto.rs`, `src/server/mod.rs`.

**Password validation (`src/auth.rs::validate_password`)**
- Minimum 10 characters, then `zxcvbn::zxcvbn(password, &[email, display_name])` so the user's
  email/name don't appear in the password.
- Require `entropy.score() >= 3` (of 0–4) for patrons and `>= 4` for `admin`/`staff` accounts
  created via CLI or `POST /api/admin/staff`.
- On rejection return `400 weak_password` with `{ score, warning, suggestions, guesses_log10 }`
  from `entropy.feedback()`; do not log the password.
- `POST /api/auth/password-strength` `{ password, email?, display_name? }` returns the same
  score/feedback so the signup form can show a live strength meter using the same Rust crate.
- CLI `admin create` runs the same validator (score >= 4).

**Session mechanics**
- `POST /api/auth/signup` validates email/password with `validate_password` (patron level),
  inserts `patron` with `status='pending'`, generates a 6-digit code (SHA-256 hash stored,
  5-min expiry, 5 attempts), prints `2FA code for <email>: <CODE>` to the server console via
  `tracing::info!`, returns `202 { user_id, email, status: "pending_2fa", message }`. No
  session cookie issued.
- `POST /api/auth/verify-2fa` `{ email, code }` verifies hash/expiry/attempts (constant-time
  comparison), clears code fields, keeps `status='pending'`, returns
  `202 { status: "pending_approval" }`.
- `POST /api/auth/login` `{ email, password }` verifies Argon2id; rejects non-approved users
  with `403 account_pending` / `account_rejected` / `account_suspended`; creates 32-byte random
  token, stores SHA-256 hash in `sessions` (7-day expiry), returns `UserDto` + `Set-Cookie:
  librarian_session=<token>; HttpOnly; SameSite=Lax; Path=/; Max-Age=604800`.
- `POST /api/auth/logout` deletes session, clears cookie.
- `GET /api/auth/me` returns current `UserDto` or `401 unauthorized`.
- `POST /api/auth/resend-2fa` regenerates code for a pending user (60s cooldown).
- `CorsLayer` in `src/server/mod.rs` must change from `permissive()` to explicit allowed
  origins (`http://localhost:5173`, `http://127.0.0.1:5173`, configurable via
  `FRONTEND_ORIGIN`) with `allow_credentials(true)` so cookies work cross-origin in dev.
- **Rate limiting** (`tower_governor`, applied to `/api/auth/signup`, `/api/auth/login`,
  `/api/auth/verify-2fa`, `/api/auth/resend-2fa`, `/api/auth/password-strength`): keyed by
  client IP with a `GovernorConfigBuilder` (10 login/signup attempts per 15 min, 10 2FA
  attempts per 15 min); returns `429 rate_limited` instead of enabling credential/code brute
  force.
- **Async background cleaner** (`server::serve`): `tokio::spawn` an hourly loop (cancelled on
  Ctrl-C via `tokio::select!`) that deletes expired `sessions`, clears expired
  `two_factor_code_hash` on pending users, and expires `ready` holds past `expires_at` while
  returning their reserved copies to `available`.

**Admin & staff management routes** (`src/server/admin_routes.rs`, mounted under `/api/admin`)
| Method & Path | Role | Behaviour |
|---|---|---|
| `GET /api/admin/users` | staff+ | `?status=&role=&q=&offset=&limit=` user list + counts |
| `POST /api/admin/users/{id}/approve` | staff+ | sets `approved`, `approved_at`, `approved_by`, assigns `card_number` (`LIB-P-000001`) |
| `POST /api/admin/users/{id}/reject` | staff+ | sets `rejected` |
| `POST /api/admin/users/{id}/suspend` / `reinstate` | admin | toggles `suspended` / `approved`; deletes sessions on suspend |
| `POST /api/admin/staff` | admin | creates approved `staff` user (zxcvbn ≥ 4 + Argon2id, no 2FA) |
| `GET /api/admin/staff` | admin | lists staff accounts |

**Error codes to add** (`src/server/error.rs`): `invalid_credentials` 401, `unauthorized` 401,
`forbidden` 403, `account_pending` 403, `account_rejected` 403, `account_suspended` 403,
`invalid_2fa` 400, `2fa_expired` 400, `2fa_cooldown` 429, `email_taken` 409, `user_not_found` 404,
`weak_password` 400, `rate_limited` 429.

**Auth guarding of existing writes:** `POST /api/books`, `PATCH/DELETE /api/books/{id}` require
staff+; `POST /api/co-borrows` becomes admin-only (legacy/manual override that stamps `now` and
returns `EdgeDto { a, b, weight, score, last_coborrow_at }`); all reads stay public.

**Subphase 3.1 exit criteria:** CLI admin can log in; signup → console 2FA → pending → approval →
login works; staff created by admin can approve students but cannot create staff; suspended
users' sessions are invalidated; weak passwords and brute-force bursts are rejected.

### 3.2 Enriched catalogue API, filtering/search & live cache refresh

**3.2.1 Extend `Book` / `BookDto`** (`src/catalog.rs`, `src/server/dto.rs`):
`id, isbn, title, author, publish_year: Option<i32>, language: Option<String>,
publisher: Option<String>, cover_id: Option<i64>, genres: Vec<String>, subjects: Vec<String>,
available_copies: i32, total_copies: i32` (availability fields joined from `copies` at query time).
`cover_url` computed in frontend from `cover_id` (or ISBN fallback), never stored as an image.

**3.2.2 Catalogue query API** — extend `GET /api/books` (parameterized SQL in
`db::query_books`, no string-concatenated SQL):
- `q` — full-text search over `title`, `author`, `isbn`, `subjects` via the in-memory
  inverted index (Subphase 3.3); no SQL `LIKE` scan
- `author` — exact or prefix author match; `genre`, `subject`, `language` — exact facet match
- `year_from`, `year_to`, `available=true`
- `sort=id|title|author|year|copies` with `dir=asc|desc`; `offset`, `limit` (cap raised to 100)
- Returns `BookListResponse { items, total, offset, limit }`.
- Keep the `sort=title` AVL path (now using subtree `size` for O(log n) offset) when no
  filters are present so the AVL structure stays exercised.

**3.2.3 Additional routes**
| Method & Path | Description |
|---|---|
| `GET /api/facets` | Distinct genres, languages, top 200 authors, top 100 subjects (with counts), min/max publish year |
| `GET /api/search` | Trie prefix autocomplete (`field=title\|author\|patron`, popularity-ranked); `mode=full` uses the inverted index with `genre`/`language` filters |
| `GET /api/books/{id}` | Enriched book + genres/subjects + copy summary (calls `db::load_book_details`) |
| `GET /api/cache/status` | `{ last_refresh, version, db_books, catalog_books, db_edges, catalog_edges, stale }` |
| `POST /api/admin/cache/refresh` | staff+; rebuilds `Catalog` via `db::load` under `write_lock`, recomputes time-decayed co-borrow weights at `now`, bumps `refresh_version`, clears LRU cache; returns fresh status |
| `GET /api/books/{id}/neighbors` | `?half_life_days=` (1–3650, default 90); returns `NeighborDto { book, weight, score, last_coborrow_at }` sorted by decayed `score` desc |
| `GET /api/books/{id}/recommendations` | `?depth=&limit=&half_life_days=`; LRU-cached; returns `RecommendationDto { book, distance, score, last_coborrow_at }` using decayed edge costs |

`AppState` gains `last_refresh: RwLock<Option<DateTime<Utc>>>`, `refresh_version: AtomicU64`,
and `recommendation_cache` (Subphase 3.3). Normal API writes still update memory
incrementally; refresh handles external/CLI/enrich changes and re-baselines the decay snapshot.

**Subphase 3.2 exit criteria:** `enrich` backfills 100k books; filtering by author/genre/
subject/language/year/availability returns correct totals; cache status reports stale after CLI
edits and becomes fresh after `POST /api/admin/cache/refresh`.

### 3.3 In-memory data structures & algorithm upgrades (DSA subphase)

**3.3.1 Inverted index replaces SQL `LIKE`** (`src/structs/inverted_index.rs`, `src/catalog.rs`):
- Build `HashMap<String, Vec<(i32, u8)>>` from normalized words of `title` (weight 3),
  `author` (weight 2), `isbn` (exact token), and `subjects` (weight 1).
- For `q` (multi-word), intersect posting lists starting from the shortest; rank by
  `(sum of field weights, popularity, title)` — deterministic and predictable, no IDF.
- Use this for `GET /api/books?q=` and `GET /api/search?mode=full`. SQL still handles
  structured filters (genre, language, year, availability) and pagination; faceted queries can
  intersect the matched id set with SQL or post-filter candidate IDs.
- `Catalog` holds `InvertedIndex` alongside the existing structures and rebuilds it in
  `db::load`; `add_book` / `remove_book` update it incrementally.

**3.3.2 Tries for autocomplete + popularity ranking inside `trie.rs`**:
- Keep the existing title `Trie`; add an author `Trie` and a patron `Trie` (email + display
  name) for filter/circulation autocomplete. All three reuse the same `Trie` type with
  `(id, original_label, popularity)` values.
- Extend `TrieNode.values` to carry `popularity: u32` (loan count for books/patrons), supplied
  by `Catalog::add_book` and updated on checkout / cache refresh.
- Change `Trie::prefixes(prefix, limit)` to collect all matches under the prefix and return
  the top `limit` by `(popularity desc, label asc)` using a bounded `BinaryHeap` (O(k log
  limit)). Popular books therefore surface first when prefix precedence ties — handled
  entirely in `src/structs/trie.rs`.

**3.3.3 LRU cache for recommendations** (`src/appstate.rs`, `src/server/routes.rs`):
- `AppState.recommendation_cache: tokio::sync::Mutex<lru::LruCache<RecommendationKey,
  Vec<RecommendationDto>>>` with capacity 512, keyed by
  `(book_id, depth, limit, half_life_days, refresh_version)`.
- On `GET /api/books/{id}/recommendations`: return cached value on hit; on miss compute
  early-exit Dijkstra with lazy decay, insert, and return. Repeat book views are instant.
- Invalidate explicitly (`.clear()`) on checkout, book edit/delete, and cache refresh;
  `refresh_version` in the key also auto-invalidates after any refresh.
- Expose `recommendation_cache_len` in `/api/stats` for observability.

**3.3.4 AVL subtree `size` for O(log n) pagination and range** (`src/structs/avl.rs`):
- Add `size: usize = 1 + left.size + right.size` to `Node`, recomputed in the same `update()`
  helper that currently refreshes `height` after insert/remove/rotations.
- `in_order_page(offset, limit)` uses `size` to skip whole subtrees: if `left.size > offset`,
  descend left; else `offset -= left.size`, yield the node's ids if `offset == 0`, then
  descend right. Cost drops from `O(offset + limit + log n)` to `O(log n + limit + matches)`
  (e.g. ~17 steps instead of 90,000 for offset 90,000). `range(lo, hi, limit)` can use `size`
  for counting matches.

**3.3.5 Accent-insensitive normalization** (`src/lib.rs::normalise`):
- Apply `unicode_normalization::Normalization::nfkd` and drop combining marks via
  `unicode_normalization::char::is_combining_mark` before lowercasing/alphanumeric filtering.
- Both `Trie` and `AvlTree` keys become accent-insensitive: `Élusione` and `Elusione` match
  the same key while original spelling is still kept for display.

**3.3.6 HashIndex flat table with linear probing** (`src/structs/hash_index.rs`):
- Replace `Vec<Vec<(String, i32)>>` with a flat `Vec<Slot>` where
  `enum Slot { Empty, Tombstone, Occupied(String, i32) }`.
- `with_capacity(n)` rounds up to the next power of two (minimum 16); hash index is always
  `h & (self.slots - 1)` (bitwise AND, no integer division).
- `insert`: first probe to check for an existing key (update in place); if
  `(len + tombstones + 1) * 10 >= slots * 7`, call `grow()` first; then probe linearly from
  the masked hash, remembering the first `Tombstone`, and write there or at `Empty`.
- `grow()`: allocate `slots * 2` (still a power of two), reinsert only `Occupied` entries,
  reset `tombstones = 0` (tombstones are never rehashed). Growth always terminates because
  load factor stays below 1.
- `get`: probe until `Empty` (stop) or key match, skipping `Tombstone` (never infinite-loop).
- `remove`: probe to the key, set `Tombstone`, `len -= 1`, `tombstones += 1`.
- `load_factor()` = `len / slots` stays ≤ 0.7; `capacity()` unchanged so `/api/stats` stays
  compatible. Tests must cover wrap-around probing, delete-then-insert chains, grow with
  tombstones, and a 100k ISBN insert/get/remove round trip.

**3.3.7 Targeted graph updates & early-exit recommendations** (`src/catalog.rs`,
`src/structs/graph.rs`):
- Replace the full `db::load` rebuild on `PATCH/DELETE /api/books/{id}` with targeted
  `Catalog::remove_book(id)` / `Catalog::update_book(...)` that remove or adjust only the
  affected edges and index entries under `write_lock`. Full `db::load` remains for
  `POST /api/admin/cache/refresh` and startup.
- Add early exit to `CoBorrowGraph::recommend`: Dijkstra finalizes nodes in increasing cost
  order, so stop as soon as `limit` non-seed nodes are finalized (or `max_depth` is reached)
  instead of expanding the entire reachable component and sorting all candidates.

**3.3.8 Two-pointer co-borrow pair generation** (`src/db.rs`, used in Subphase 3.4):
- In `rebuild_checkouts_from_loans`, group loans by patron and sort by `checked_out_at`. For
  each patron, keep two indices `left`/`right`: advance `right` while
  `t[right] - t[left] <= 30 days`, emit pairs `(t[left], t[j])` for `left < j <= right`
  with event time `max(t[left], t[j])`, then increment `left`. `right` never moves backwards,
  so total work is roughly `O(loans + emitted pairs)` instead of comparing every loan pair
  (`O(L²)`). Example with `[1, 5, 9, 100, 103]`: `(1,5),(1,9)`, then `(5,9)`, then
  `(9,100),(9,103)`, …

**Subphase 3.3 exit criteria:** `q` search returns ranked results without SQL `LIKE`; popular
books rank first among equal-prefix Trie matches; LRU returns identical results to uncached
computation and clears on mutations; accent-insensitive title/author queries work; title
paging at large offsets is O(log n); HashIndex load factor stays ≤ 0.7 under insertions and
deletions; book edit/delete updates the graph without a 100k-row reload; early-exit Dijkstra
matches full-expansion results.

### 3.4 Copies, real circulation, holds, fines & time-aware co-borrow graph

New module `src/server/circulation_routes.rs` + `src/circulation.rs` (policy/business rules).
All mutations run in SQLite transactions (`BEGIN IMMEDIATE` semantics via `sqlx::Transaction`)
and keep the in-memory `Catalog` graph in sync under `state.write_lock`.

**Policy constants** (`src/circulation.rs`): `LOAN_DAYS = 14`, `MAX_ACTIVE_LOANS = 5`,
`MAX_RENEWALS = 2`, `HOLD_PICKUP_DAYS = 3`, `FINE_PER_DAY = 0.25`, `COBORROW_WINDOW_DAYS = 30`.

**Inventory & circulation routes**
| Method & Path | Role | Behaviour |
|---|---|---|
| `GET /api/copies` | staff+ (public read of aggregates via `/api/books/{id}`) | `?book_id=&status=&condition=&shelf=&available=&q=&offset=&limit=` real-time inventory |
| `GET /api/copies/{id}` | staff+ | copy detail + current active loan if any |
| `POST /api/copies` | staff+ | add copy (`book_id, barcode, shelf, condition, status`) |
| `PATCH /api/copies/{id}` | staff+ | update shelf / condition / status (lost, repair, available) |
| `POST /api/circulation/checkout` | staff+ | `{ patron_id, copy_id?, book_id? }`: validate approved patron, < 5 active loans, copy available (or auto-pick); consume `ready` hold if present; create 14-day loan, set copy `loaned`, update time-decayed co-borrow edges for the patron's loans within ±30 days, clear LRU cache |
| `POST /api/circulation/returns/{loan_id}` | staff+ | set `returned_at`, copy back to `available`, assess overdue fine (`ceil(days_late) * 0.25`), promote next `waiting` hold to `ready` (3-day expiry) and set copy `on_hold` |
| `POST /api/circulation/loans/{id}/renew` | staff+ or owning patron | active loan, `renewal_count < 2`, no waiting/ready holds for book → `due_at += 14 days`, increment count |
| `GET /api/circulation/loans` | staff+ | `?status=active\|returned\|overdue&patron_id=&book_id=&q=&offset=&limit=` |
| `GET /api/me/loans` | authenticated | own loan history, overdue flags, renewal eligibility |
| `POST /api/holds` | authenticated | `{ book_id }` → FIFO `waiting` hold (or `ready` if a copy is immediately free and patron has no active loan on that book) |
| `GET /api/holds` | authenticated | own holds (staff+ can pass `patron_id` / `status`); computes queue position; expires stale `ready` holds on read |
| `DELETE /api/holds/{id}` | owner or staff+ | cancel waiting/ready hold; release reserved copy |
| `GET /api/fines` | authenticated | own fines (staff+ can filter by patron/status); includes total unpaid |
| `POST /api/fines/{id}/pay` | staff+ | mark `paid`, set `paid_at`, `paid_by` |
| `POST /api/fines/{id}/waive` | staff+ | mark `waived` |

**Real, time-aware graph rebuild**
- `db::rebuild_checkouts_from_loans(pool, half_life_days, now)` uses the two-pointer window
  (Subphase 3.3.8), writes `(a, b, weight, decayed_weight, last_coborrow_at)`, then swaps
  `Catalog` via the cache refresh path (`snapshot_at = now`). Called by `circulation seed` and
  `POST /api/admin/cache/refresh`.
- Incremental checkout calls `db::record_coborrow(pool, a, b, now, half_life_days)` which
  decays the existing `decayed_weight` by `0.5^((now - last_coborrow_at)/H)`, adds `1`,
  increments `weight`, updates `last_coborrow_at`, and mirrors the new score into
  `Catalog::record_checkout_timed`. Return/delete never decays or removes history; only time
  does.
- `/api/books/{id}/neighbors`, `/api/books/{id}/recommendations`, `/api/path` now work purely
  on real, recency-weighted circulation history with early-exit Dijkstra; no synthetic edges
  remain (except if admin manually uses the legacy admin-only `/api/co-borrows` override,
  which also stamps `now`).

**Subphase 3.4 exit criteria:** `circulation seed` creates demo patrons, ~20k–30k copies over
~10k books, active/returned/overdue loans, holds, and fines; checkout → return → fine →
hold promotion → renewal work transactionally; `/api/books/{id}/recommendations` ranks
recently co-borrowed books above older ones even when the older pair has a higher lifetime
count.

### 3.5 Analytics API

New module `src/analytics.rs` + `src/server/analytics_routes.rs`, role `staff+`.
SQL aggregate queries (index-backed), no in-memory recomputation of 100k rows.

| Method & Path | Response content |
|---|---|
| `GET /api/analytics?days=30` | Full dashboard payload: `overview` (books, copies, available copies, active loans, overdue loans, approved/pending patrons, active holds, unpaid fines total, co-borrow edges, cache last_refresh), `timeseries` (daily checkouts/returns/renewals for `days`), `top_books` (most borrowed, with year/language/cover_id), `top_authors`, `by_genre`, `by_language`, `inventory` (by condition, by status, availability rate, shelf count), `patron_activity` (top patrons, approval queue, fine totals) |
| `GET /api/analytics/timeseries?days=` | Standalone time series for charts |
| `GET /api/analytics/top-books?limit=&days=` | Standalone ranking |
| `GET /api/analytics/recent-coborrows?days=30&limit=20` | Recent co-borrow edges ranked by decayed score, with `weight`, `score`, `last_coborrow_at` |

Keep `/api/stats` unchanged for the DSA showcase in-memory metrics (Trie/AVL/Hash/Graph sizes,
plus `recommendation_cache_len`).

**Subphase 3.5 exit criteria:** analytics returns non-empty, consistent numbers matching
`copies`/`loans`/`holds`/`fines` rows; `days` parameter correctly bounds the time series.

---

## Phase 4 — Frontend

### 4.1 Auth flows, shell & admin page

- `frontend/src/api.ts`: add `credentials: 'include'` to `request<T>`; append all v2 DTOs and
  typed helpers (`signup`, `verify2fa`, `login`, `logout`, `getMe`, `passwordStrength`,
  `listUsers`, `approveUser`, `rejectUser`, `suspendUser`, `reinstateUser`, `createStaff`,
  `listStaff`, `getFacets`, `getCacheStatus`, `refreshCache`, `listCopies`, `checkout`,
  `returnLoan`, `renewLoan`, `placeHold`, `listHolds`, `cancelHold`, `listFines`, `payFine`,
  `waiveFine`, `getAnalytics`, plus extended `listBooks`/`getBook`/`searchBooks` signatures).
- `frontend/src/context/AuthContext.tsx`: `AuthProvider` with `user`, `loading`, `login`,
  `signup`, `verify2fa`, `logout`, `refresh`; treats 401 as logged out.
- `frontend/src/components/RequireAuth.tsx`: role guards (`roles?: Role[]`) with redirect to
  `/login` and a friendly 403 screen.
- `/login`, `/signup` with 3-step signup UI: details (with live zxcvbn strength meter from
  `POST /api/auth/password-strength`) → "Enter 6-digit code (check server console)"
  → "Awaiting admin approval" screen.
- `/admin` (staff+): tabs for **Pending approvals** (approve/reject, filter/search), **Staff
  management** (admin-only add staff form + list), **All users** (suspend/reinstate for admin),
  and **Catalogue cache** (status, stale badge, "Refresh now" button).
- `Sidebar.tsx`: role-aware navigation (Catalogue, Range browse, Copies, Circulation [staff+],
  Analytics [staff+], Admin [staff+], My Library [authenticated], Add book / Stats / DSA Stats),
  cache status pill + refresh button, current user badge + logout.

**Subphase 4.1 exit criteria:** full signup/2FA/approval/login/logout cycle works in the browser;
staff sees admin/analytics/circulation links, pending patrons see none.

### 4.2 Enriched catalogue, book detail & inventory

- `CataloguePage.tsx`: filter bar (`q` search, genre, author autocomplete via patron/author
  Trie, language, year from/to, availability checkbox), sort dropdown (`id`, `title`,
  `author`, `year`, `copies`), URL-synced filters/pagination, "Refresh catalogue" action,
  cover thumbnails (`loading="lazy"`, `onError` fallback placeholder), publication year,
  language, and `X/Y available` badge.
- `BookTable.tsx`: optional columns for cover, year, language, availability.
- `BookDetailPage.tsx`: cover (lazy), year, language, publisher, genre/subject chips,
  real-time copies table (barcode, shelf, condition, status), staff "Check out copy" action,
  patron "Place hold" action, circulation-backed neighbors/recommendations/shortest path with
  decayed-score ("recency") and "last co-borrowed" badges plus a half-life selector
  (30 / 90 / 180 / 365 days) that re-fetches recommendations, and admin-only legacy co-borrow
  control (or remove entirely).
- `CopiesPage.tsx` (staff+): real-time inventory table with search by barcode/book/title,
  filters by status/condition/shelf/availability, pagination, inline status/condition edit.

**Subphase 4.2 exit criteria:** users can find books by genre/author/year/language and see
covers, year, language, and live copy availability; staff can inspect/edit inventory.

### 4.3 Circulation desk, patron library & analytics

- `CirculationPage.tsx` (staff+): tabs **Checkout** (patron search + barcode/book lookup,
  instant validation errors), **Active loans & returns** (due dates, overdue badges, Return and
  Renew buttons), **Holds** (queue, ready pickups, cancel), **Fines** (unpaid balances,
  Pay/Waive).
- `MyLibraryPage.tsx` (patron): my loans with due dates and renewal eligibility, my holds with
  queue position and cancel button, my fines with total unpaid.
- `AnalyticsPage.tsx` (staff+): KPI cards (overview), 30/90-day circulation time-series line
  chart, top borrowed books/authors bars, genre & language breakdowns, inventory condition/status
  breakdown, patron activity summary. Use lightweight inline SVG/CSS charts (no new npm deps).
- `StatsPage.tsx`: keep DSA structure stats, add link to Analytics, show cache status.

**Subphase 4.3 exit criteria:** end-to-end loan/return/renew/hold/fine workflow is usable from
the frontend; analytics dashboard renders live data from backend.

---

## Phase 5 — Verification, tests & documentation

- Rust unit/integration tests: auth/2FA/approval/session expiry, zxcvbn thresholds, RBAC guard
  denials, rate limiting, SQL filter combinations, copy availability & one-active-loan-per-copy
  constraint, checkout/return/fine/hold promotion/renewal rules, co-borrow graph rebuild from
  real loans, exponential decay math (memoryless incremental update == full rebuild), time-aware
  ranking (a recent 1-event edge outranks an old 10-event edge), lazy decay between refreshes,
  inverted-index search & deterministic ranking, Trie popularity ordering, accent folding,
  AVL rank paging, HashIndex open addressing with tombstones/growth, targeted graph updates,
  early-exit Dijkstra equivalence with full expansion, two-pointer window equivalence, LRU
  hit/invalidation, background cleaner, analytics aggregates, cache refresh.
- Frontend `npm run build` (`tsc --noEmit && vite build`) clean.
- Manual smoke test: `admin create` → `enrich` → `circulation seed` → `cargo run` (server
  console shows 2FA codes) → signup/2FA/approve → staff login → checkout/return → analytics →
  cache refresh → recommendations.
- Update `README.md` with new CLI commands, routes, roles, policies, 2FA console behavior,
  cover-image note, and dev startup instructions.
