# librarian — a DSA showcase

A small Rust project that applies four hand-written data structures to one
concrete problem: a library catalogue, persisted in a single SQLite file.

The storage layer uses `sqlx` with SQLite, and the CLI uses `clap`. The data
structures, algorithms, tests and benchmark are all yours to explain line by
line.

```
migrations/
└── 001_init.sql    SQLite schema (done)
src/
├── db.rs           SQLite open / load / save (done — boilerplate)
├── lib.rs          module declarations (done)
├── catalog.rs      wiring layer — calls the structures, contains no algorithms (done)
├── main.rs         hand-rolled CLI (done)
├── bin/bench.rs    deterministic benchmark → CSV + SVG (done)
├── trie.rs         ← YOUR CODE: prefix autocomplete
├── hash_index.rs   ← YOUR CODE: ISBN lookup
├── avl.rs          ← YOUR CODE: ordered title index
└── graph.rs        ← YOUR CODE: co-borrow recommendations
```

The previous PostgreSQL data layer is preserved in `archive/` — nothing was
deleted. It is outside this crate and is not compiled.

---

## Quick start

```bash
cargo run -- status                       # always works; no algorithms needed
cargo run -- tables                       # inspect SQLite directly (works now)
cargo run -- reset                        # delete librarian.sqlite3
cargo test                                # RED for the DSA, GREEN for src/db.rs
cargo test -- --nocapture                 # see each failure message
cargo run -- help                         # CLI command list
cargo run --release --bin bench           # after implementing: CSV + SVG output
```

Every unfinished body is a `todo!("...")` containing a specific hint. Work in
this order — later structures are used by `catalog.rs` and the benchmark:

1. `trie.rs`
2. `hash_index.rs`
3. `avl.rs`
4. `graph.rs`

Run one `cargo test` after each file turns green. The two tests in `src/db.rs`
already pass — they prove the persistence layer on its own.

---

## Persistence design

SQLite is the **durable source of truth**. On every startup, `db::load()` reads
all books and co-borrow edges and rebuilds the four in-memory structures from
them. Every command therefore sees a fully populated catalogue, and the data
survives process restarts.

- `librarian.sqlite3` is created next to `Cargo.toml` on first run (ignored by git).
- `migrations/001_init.sql` is embedded with `include_str!`, so no migration
  runner is needed.
- `checkouts` stores edges normalised as `a < b`; a primary key plus a CHECK
  constraint makes duplicates and self-loops impossible in storage.
- SQLite is deliberately **not** used for searching, ordering or ranking. Those
  are the algorithms under showcase, so they stay in Rust.

Try `cargo run -- tables` before implementing anything: persistence works
already. After implementing, use `add` / `checkout` to write data and `get` /
`prefix` / `recommend` to read it back through the structures.

---

## What to implement, and the complexity you should be able to state

| Structure | Method | Target | Why it matters |
|---|---|---|---|
| **Trie** | `insert` | O(L) | L = title length; one node per character |
| | `contains` | O(L) | same path, check terminal marker |
| | `prefixes` | O(P + k) | P = prefix length, k = titles returned; DFS prunes the rest of the tree |
| **Hash index** | `hash` | O(k) | FNV-1a over key bytes, k = key length |
| | `insert` / `get` / `remove` | O(1) average, O(n) worst | separate chaining; worst case is every key in one bucket |
| **AVL tree** | `insert` / `get` / `remove` | O(log n) | height is kept within ±1 balance at every node |
| | `range` | O(log n + k) | prune branches outside `[lo, hi]`, then in-order walk |
| | `in_order` | O(n) | left → self → right |
| **Graph** | `add_edge` | O(1) amortised | adjacency list; duplicate pairs increment the edge weight |
| | `shortest_path` | O(V + E) | BFS is optimal on an unweighted graph |
| | `recommend` | O((V + E) log V + k log k) | weighted Dijkstra (cost = 1 / weight), then sort by (distance, degree, id) |

After the benchmark runs, `benchmark_results.csv` contains raw timings and
`benchmark_plot.svg` plots lookup time against input size. Timings are measured
in memory — SQLite I/O is deliberately excluded so the chart reflects the data
structures, not disk speed. Open the SVG in a browser and commit it with the
project — it is evidence, not decoration.

---

## Design decisions to be ready to defend

**Why an AVL tree instead of a plain BST?**
A plain BST becomes a linked list when titles arrive in sorted order — O(n)
lookups. AVL rotations guarantee O(log n) worst case. The benchmark inserts
pseudo-random titles; the test `height_stays_logarithmic_under_sorted_inserts`
inserts 1,000 *sorted* keys and asserts height ≤ 20, which a plain BST fails.

**Why a trie for autocomplete rather than hashing?**
A hash table answers "is this exact title present?" in O(1) but cannot answer
"what starts with `dun`?" without scanning every key. A trie walks the prefix
once and only visits the matching subtree.

**Why write a hash table when `std::HashMap` exists?**
Because the point is to show the mechanism: the hash function, collision
resolution by separate chaining, and the load-factor trade-off. It doubles its
bucket array and rehashes every entry whenever the load factor would exceed
0.75, so chains stay short as `n` grows. `std::HashMap` is what you would ship.

**Why an adjacency list, and why Dijkstra for recommendations?**
Co-borrow graphs are sparse, so a V×V matrix wastes almost all its cells.
Each edge carries the number of times the pair was borrowed together. Dijkstra
uses a cost of `1 / weight` per edge, so a strong co-borrow relationship counts
as closer than a weak one. Degree is used only as a tie-break between books at
the same weighted distance; `max_depth` still caps the number of hops.

**Why an in-memory index over SQLite's own indexes?**
SQLite gives durable storage and can index an ISBN column, but rebuilding a
trie, an AVL tree and a BFS graph in Rust is the point of the project. If all
lookups were `SELECT ... WHERE`, there would be no DSA to discuss. The split
also makes a clean claim: SQLite owns durability, Rust owns algorithms.

**Why zero dependencies for the structures, but one for SQLite?**
So nothing in the algorithms can be attributed to a library. `sqlx` is
storage plumbing, not part of the showcase.

---

## Things an interviewer may ask next

- What happens when you delete an AVL node with two children? *(in-order
  successor, then rebalance on unwind)*
- Why separate chaining instead of open addressing? *(deletion is simple; no
  tombstones; but pointer chasing and worse cache locality)*
- What is the worst case for the hash index and how would you fix it? *(all keys
  collide → O(n); grow and rehash when load factor exceeds ~0.75)*
- Why does the recommender use Dijkstra rather than BFS? *(edges are weighted by co-borrow count; cost `1 / weight` turns stronger relationships into shorter paths, while BFS would ignore weights)*
- What does the AVL height bound actually say? *(h ≤ 1.44·log₂(n+2) − 0.328)*
- Why store titles verbatim in trie terminals? *(autocomplete must return the
  original spelling, not the normalised key)*
- Why rebuild all indexes on startup instead of caching them between runs?
  *(a single-user CLI can afford O(n) startup; it keeps SQLite as the only
  source of truth and makes the rebuild itself a test of the structures)*

---

## Structure of the exercise

This repository is a **scaffold**: types, signatures, SQLite persistence, CLI,
benchmark, tests and documentation are complete; the four algorithm bodies are
not. That is
intentional — you should be able to explain and modify every algorithm you
submit, and filling in the TODOs yourself is what makes that true.
