# librarian

A Rust library management system (CLI + HTTP API + React SPA) backed by a single
SQLite file, with hand-written in-memory data structures for search, ranking and
recommendations.

Books live in SQLite and metadata is enriched from Open Library. Searching,
sorting, ranking and recommendations happen in memory with structures written
from scratch:

- a **trie** for popularity-ranked autocomplete (book titles, authors, patrons)
- a **flat open-addressed hash table** (linear probing, power-of-two growth) for ISBN lookup
- an **AVL tree** with subtree sizes for exact-title lookup, ranges and O(log n) paging
- an **inverted index** for full-text search (replaces SQL `LIKE`)
- an **adjacency-list co-borrow graph** for "people who borrowed this also borrowed"
  recommendations and shortest paths — **time-aware** via exponential decay
  (half-life 90 days by default) so recent co-borrows outrank older high-count edges
- an **LRU cache** for recommendation results

All keys are accent-insensitive (NFKD folding). SQLite is the source of truth;
the in-memory structures are rebuilt from it at startup and on demand via the
live catalogue refresh.

## Features

- **Auth & accounts**: signup → 6-digit 2FA code printed to the **server console**
  (5-minute expiry, 5 attempts) → pending → approved by admin/staff.
  Login uses Argon2id; sessions are HttpOnly cookies (7-day expiry, stored hashed).
  Passwords are validated with **zxcvbn** (score ≥ 3 for patrons, ≥ 4 for staff/admin).
  Admin accounts are created from the CLI. Roles: `admin`, `staff`, `patron`.
- **Admin & staff**: admin page to approve/reject students, list/search users,
  suspend/reinstate (admin), create staff (admin), and refresh the live catalogue cache.
- **Analytics**: overview KPIs, daily checkouts/returns time series, top books and
  authors, loans by genre/language, inventory by condition/status, top patrons and
  recent co-borrows.
- **Rich catalogue**: filters for full-text query, author, genre, language, year
  range and availability; sort by title/author/year/availability/id; facets.
  Books show **publication year**, **language**, genres, raw subjects and
  **cover thumbnails loaded lazily from Open Library** (only cover IDs are stored
  locally — no images are downloaded to disk).
- **Live catalogue refresh**: rebuilds the in-memory catalogue, inverted index,
  time-aware co-borrow graph and patron trie from SQLite (`POST /api/admin/cache/refresh`
  or the sidebar "Refresh" action).
- **Real inventory**: `copies` table with barcode, shelf, condition and status;
  real-time availability counts on every book; staff copies inventory page.
- **Real circulation**: loans with 14-day due dates, max 5 active loans, max 2
  renewals (blocked when holds exist), returns with overdue fines (0.25/day),
  holds/waitlists with FIFO queue and 3-day pickup window, staff fine settlement.
  Co-borrow edges are derived from real loans (same patron, ±30-day window) and
  weighted by exponential recency decay.
- **Rate limiting** on `/api/auth/*` with `tower_governor`, plus an hourly async
  background cleaner for expired sessions, 2FA codes and stale `ready` holds.

## Running it

```bash
cargo run                                                  # start the API server on 127.0.0.1:3000
cd frontend && npm install && npm run dev                  # SPA on http://localhost:5173
```

CLI commands:

```bash
cargo run -- admin create --email admin@library.local --name "Head Librarian" --password "..."
cargo run -- admin list
cargo run -- enrich --from-csv D:/Users/USER/book_data/books_enriched.csv
cargo run -- circulation seed --patrons 120 --books 10000 --seed 42
cargo run -- seed --from-csv books.csv
cargo run -- help
```

Other commands (`add`, `get`, `title`, `prefix`, `range`, `checkout`, `recommend`,
`path`, `stats`, `tables`, `reset`, `serve`, `bench`, `status`) are unchanged.
Data is kept in `librarian.sqlite3` in the project root.

`scripts/extract_openlibrary.py` extracts `isbn,title,author,publish_year,language,publisher,cover_id,subjects`
rows from Open Library's monthly TSV gzip dumps into the enriched CSV that `enrich` consumes.

### Demo data already seeded in `librarian.sqlite3`

- 100,000 books enriched with year/language/publisher/cover/subjects (126,506 subject links)
- 120 demo patrons, 17,953 copies across 10,000 books
- 2,206 real loans (returned/active/overdue), 223 fines, 25 holds
- 5,881 time-decayed co-borrow edges rebuilt from those loans
- Admin login: `admin@library.local` / `Granite-Owl-Orbit-Cascade-42!`
  (recreate with `admin create` if you want a different password)

If a server is already running, restart it (or use "Refresh catalogue") so the
in-memory catalog reloads from SQLite.

### Frontend routes

`/` catalogue (filters, covers, availability) · `/books/:id` detail with copies,
decayed recommendations and half-life selector · `/range` AVL range browse ·
`/login` · `/signup` · `/admin` (staff+) · `/copies` (staff+) ·
`/circulation` (staff+) · `/analytics` (staff+) · `/my-library` (patrons) ·
`/stats` (DSA structure stats) · `/add` (staff+).

### Testing & benchmarks

```bash
cargo test                                   # unit tests + integration tests
cargo run --release --bin bench              # writes benchmark_results.csv / benchmark_plot.svg
```

## Layout

```
src/
├── main.rs            entrypoint (CLI subcommands, else start web server)
├── cli.rs             CLI commands, admin/enrich/circulation subcommands
├── catalog.rs         facade over the in-memory structures
├── db.rs              SQLite load/save/seed, time-decayed co-borrow rebuild
├── auth.rs            zxcvbn, Argon2id, 2FA, sessions, cookie helpers
├── auth_db.rs         user/session/2FA SQLite queries
├── circulation.rs     copies, loans, renewals, holds, fines transactions
├── catalogue_db.rs    filtered catalogue query + facets
├── analytics.rs       analytics aggregates
├── enrich.rs          enriched metadata backfill
├── demo.rs            deterministic demo circulation seeding
├── appstate.rs        shared Axum state + LRU recommendation cache
├── server/            HTTP API (routes, auth/admin/circulation/analytics routers)
├── structs/           trie, hash_index, avl, inverted_index, graph
└── bin/bench.rs       benchmark

migrations/            001 init, 002 auth/users, 003 metadata, 004 copies/circulation
frontend/              React + TypeScript SPA (Vite)
```
