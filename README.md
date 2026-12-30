# librarian

A small Rust CLI for a library catalogue, backed by a single SQLite file.

Books live in SQLite; the searching, sorting and recommendations happen in
memory with four hand-written data structures:

- a **trie** for autocomplete by title prefix
- a **hash table** for ISBN lookup
- an **AVL tree** for exact-title lookup and title ranges
- an **adjacency-list graph** for "people who borrowed this also borrowed"
  recommendations and shortest paths

On startup the catalogue is loaded from SQLite and the four structures are
rebuilt from it. SQLite is only storage; none of the querying happens in SQL.

## Running it

```bash
cargo run -- help          # list commands
cargo run -- add 9780134685991 "Effective Java" "Joshua Bloch"
cargo run -- get 9780134685991
cargo run -- prefix eff
cargo run -- range a m
cargo run -- stats
cargo run -- seed --count 2000
```

Other commands (`title`, `checkout`, `recommend`, `path`, `tables`, `reset`)
are listed in `help`. Data is kept in `librarian.sqlite3` in the project root.

`seed` generates deterministic synthetic books or imports a CSV, then inserts
books and co-borrow events in one transaction. Options: `--count`, `--edges`,
`--lent-books` (distinct books eligible for co-borrows), `--seed`, and
`--from-csv PATH` (CSV columns: `isbn,title,author`).

```bash
cargo run -- seed --count 2000                       # synthetic, 2000 books
cargo run -- seed --from-csv books.csv               # up to 100000 books, 10000 lent, 20000 events
cargo run -- seed --from-csv books.csv --count 50000 --lent-books 5000 --edges 10000
```

Rerunning with the same data is idempotent (duplicate ISBNs are skipped). If a
server is already running, restart it so the in-memory catalog reloads from
SQLite.

`scripts/extract_openlibrary.py` extracts `isbn,title,author` rows from Open
Library's monthly TSV gzip dumps (editions + authors) into that CSV format.

For the TypeScript SPA, run `cargo run` for the API and `npm run dev` inside
`frontend/` (build with `npm run build`).

To time the structures, run `cargo run --release --bin bench`. It writes
`benchmark_results.csv` and `benchmark_plot.svg`; the timings are in-memory,
so disk I/O doesn't distort them.

## Layout

```
src/
├── main.rs        entrypoint (CLI subcommands, else start web server)
├── cli.rs         CLI commands and seed generator
├── catalog.rs     connects the storage layer to the data structures
├── db.rs          SQLite load/save/seed
├── appstate.rs    shared Axum state
├── server/        HTTP API (routes, DTOs, error mapping)
├── structs/       trie, hash_index, avl, graph
└── bin/bench.rs   benchmark

frontend/          React + TypeScript SPA (Vite)
```

Tests cover the structures and the persistence layer: `cargo test`.
