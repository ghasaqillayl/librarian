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

- **Auth & accounts**: signup → 6-digit email-verification code printed to the **server console** (stand-in for email delivery; login itself is email + password)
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
  background cleaner for expired sessions, signup verification codes and stale `ready` holds.

## Running it

Requirements: Rust 1.98+ via [rustup](https://rustup.rs), Node.js 24+ and npm 11+ from
[nodejs.org](https://nodejs.org), and optionally Python 3 (only to rebuild the CSV from
Open Library dumps). The 100,000-row dataset `books_enriched.csv` is included in the
repo root, so no download is needed to run, seed or benchmark. `librarian.sqlite3` is
not tracked: it is created on first connect, and can be rebuilt with the CLI commands
below.

```bash
cargo run                                                  # start the API server on 127.0.0.1:3000
cd frontend && npm install && npm run dev                  # SPA on http://localhost:5173

# fresh database from the bundled CSV (migrations run automatically)
cargo run -- seed --from-csv books_enriched.csv
cargo run -- enrich --from-csv books_enriched.csv
cargo run -- circulation seed --patrons 120 --books 10000 --seed 42
```

CLI commands:

```bash
cargo run -- admin create --email admin@library.local --name "Head Librarian" --password "..."
cargo run -- admin list
cargo run -- enrich --from-csv <path-to-books_enriched.csv>
cargo run -- circulation seed --patrons 120 --books 10000 --seed 42
cargo run -- seed --from-csv books.csv
cargo run -- help
```

Other commands (`add`, `get`, `title`, `prefix`, `range`, `checkout`, `recommend`,
`path`, `stats`, `tables`, `reset`, `serve`, `status`) are unchanged.
`cargo run -- bench` only prints a hint; run the benchmark with
`cargo run --release --bin bench`. Data is kept in `librarian.sqlite3` in the project root.

`scripts/extract_openlibrary.py` extracts `isbn,title,author,publish_year,language,publisher,cover_id,subjects`
rows from Open Library's monthly TSV gzip dumps into the enriched CSV that `enrich` consumes.

### Demo data already seeded in `librarian.sqlite3`

- 100,000 books enriched with year/language/publisher/cover/subjects (126,506 subject links)
- 120 demo patrons, 17,953 copies across 10,000 books
- 2,206 real loans (returned/active/overdue), 223 fines, 25 holds
- 5,881 time-decayed co-borrow edges rebuilt from those loans
- Admin account: `admin@library.local`; set or reset its password with
  `cargo run -- admin create ...` (see CLI commands above)

If a server is already running, restart it (or use "Refresh catalogue") so the
in-memory catalog reloads from SQLite.

### Frontend routes

`/` public landing page (project report summary, benchmark charts, log in / create account) ·
`/catalogue` catalogue (filters, covers, availability) · `/books/:id` detail with copies,
decayed recommendations and half-life selector · `/range` AVL range browse ·
`/login` · `/signup` · `/admin` (staff+) · `/copies` (staff+) ·
`/circulation` (staff+) · `/analytics` (staff+) · `/my-library` (patrons) ·
`/stats` (DSA structure stats) · `/add` (staff+).

### Testing & benchmarks

```bash
cargo test                                   # unit tests + integration tests
cargo run --release --bin bench              # writes CSV + graphs + HTML report to benchmarks/
```

`bench` automatically uses `$LIBRARIAN_BENCH_CSV`, then `./books_enriched.csv`,
then `./books.csv` before falling back to synthetic data, and sweeps
`100, 200, 500, 1k, 2k, 5k, 10k, 20k, 50k, 100k` rows (capped to the dataset
size). Each size runs 5 times by default; medians and per-run spread are
written, along with linear-scan, SQL `LIKE` and SQLite FTS5 baselines. Override
paths/sizes/queries/runs when needed:

```bash
cargo run --release --bin bench -- --data <path-to-books_enriched.csv> \
    --sizes 100,1000,10000,50000,100000 --queries 2000 --runs 5
cargo run --release --bin bench -- --synthetic --sizes 100,1000 --queries 500
```

The CSV covers trie insert/prefix/contains, hash insert/get/miss, AVL
insert/get/miss/range/height, and inverted-index insert/single-token search/
multi-token search/miss timings, plus sampled linear/`LIKE`/FTS5 baselines. Outputs include:

- `benchmarks/benchmark_report.html` — complexity table, all graphs and the raw results in one page
- `benchmarks/benchmark_plot.svg` — per-operation lookup latency (log scale)
- `benchmarks/benchmark_insert_plot.svg` — insert cost per structure
- `benchmarks/benchmark_search_plot.svg` — range/full-text query workload breakdown
- `benchmarks/benchmark_miss_plot.svg` — miss lookup latency
- `benchmarks/benchmark_avl_height.svg` — AVL height growth

- `benchmarks/benchmark_baseline_hash.svg` - hash table vs linear ISBN scan
- `benchmarks/benchmark_baseline_search.svg` - inverted index vs SQL LIKE vs SQLite FTS5
- `benchmarks/benchmark_results.csv` (medians), `benchmark_spread.csv` (run spread) and `benchmark_hardware.txt`

Remember to run it with `--release`; debug builds are much slower on the full
100k-row dataset.

## Layout

```
src/
├── main.rs              entrypoint (CLI subcommands, else start web server)
├── cli.rs               CLI commands, admin/enrich/circulation subcommands
├── lib.rs               crate root + public module re-exports
├── core/
│   ├── errors.rs        shared error type/result alias
│   └── text.rs          accent folding, ISBN normalisation, tokenisation
├── domain/
│   ├── auth/
│   │   ├── service.rs   zxcvbn, Argon2id, signup verification, sessions, cookies
│   │   └── store.rs     user/session/verification-code SQLite queries
│   ├── catalog/
│   │   ├── memory.rs    in-memory catalogue facade over the structures
│   │   ├── queries.rs   filtered catalogue query + facets
│   │   ├── metadata.rs  metadata model
│   │   └── enrich.rs    enriched metadata backfill
│   ├── circulation/
│   │   ├── service.rs   copies, loans, renewals, holds, fines transactions
│   │   └── demo.rs      deterministic demo circulation seeding
│   └── analytics/       analytics aggregates
├── storage/
│   └── db.rs            SQLite load/save/seed, time-decayed co-borrow rebuild
├── server/              HTTP API, shared state, routes, DTOs and extractors
│   ├── state.rs         shared Axum state + LRU recommendation cache
│   └── ...
├── structs/             trie, hash_index, avl, inverted_index, graph, queue, sort
└── bin/bench.rs         benchmark

migrations/            001 init, 002 auth/users, 003 metadata, 004 copies/circulation,
                       005 hold reserved copy, 006 copies(book_id, status) index
frontend/              React + TypeScript SPA (Vite)
scripts/               extract_openlibrary.py (Open Library dumps -> books_enriched.csv)
books_enriched.csv     bundled 100,000-row dataset
tests/                 circulation.rs, api.rs
screenshots/           12 captured UI screenshots
benchmarks/            benchmark CSVs, hardware.txt, SVG plots, benchmark_report.html
```
