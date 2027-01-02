# Internship Project Report

**Project:** Library Management System with Hand-Written Data Structures in Rust

**Prepared by:** Muhammad Sadique

**Date:** 31 December 2026

---

## 1. Project Title

Library Management System with Hand-Written Data Structures in Rust

---

## 2. Abstract

A library management system written in Rust: a command-line tool, an Axum HTTP API and a React/TypeScript frontend, backed by SQLite. The catalogue is indexed in memory with hand-written data structures: an open-addressed hash table for ISBN lookup, an AVL tree with subtree sizes for title lookup, ranges and paging, a prefix trie for autocomplete, an inverted index for full-text search, and a co-borrow graph with early-exit Dijkstra for recommendations. A two-stack FIFO queue drives BFS path search and a stable merge sort ranks results.

The application also covers physical copies, loans, renewals, holds with a reserved copy for pickup, overdue fines and a time-decayed co-borrow projection. Accounts use Argon2id passwords, zxcvbn strength checks, a signup verification code (printed to the server console), staff approval and role-based access.

On 100,000 books, the median of five benchmark runs is 104 ns for hash lookup, 1.70 µs for AVL lookup and 50.23 µs for single-token search, with AVL height 20. Baselines show a 3,295× advantage over a linear ISBN scan, 422× over SQL `LIKE` and 29× over ranked SQLite FTS5 on the sampled queries. 78 automated tests and the frontend production build pass.

**Keywords:** data structures, algorithms, AVL tree, hash table, trie, inverted index, graph, Rust, SQLite, React

---

## 3. Introduction

A library desk handles three kinds of work: describing what the library holds, controlling who may borrow which physical copy, and reporting how the collection is used. A database can store these records, but lookups, ordering, search and recommendations depend on the structures behind them.

This project keeps SQLite (`librarian.sqlite3`) as the source of truth for books, users, copies, loans, holds and fines, and serves operations through in-memory indices rebuilt from SQLite at startup and on catalogue refresh. The backend is Rust 2024; the frontend is TypeScript with React. Each structure is tied to a feature rather than a demonstration.

---

## 4. Problem Statement

Small library desks often keep holdings in spreadsheets or paper registers. Book lookups are linear scans, availability has to be checked against a separate issue register, and borrowing limits, hold queues and fines are tracked informally or not at all. This costs time at the desk and produces inconsistent circulation records.

---

## 5. Objectives

1. Average O(1) ISBN lookup with a hand-written open-addressed hash table, measured at 100,000 records against a linear scan baseline.
2. O(log n) exact-title lookup, inclusive ranges and rank paging with a hand-written AVL tree with subtree sizes.
3. Popularity-ranked prefix autocomplete over titles, authors and patrons with a hand-written trie and bounded top-k heap.
4. Full-text search with a hand-written inverted index, benchmarked against SQL `LIKE` and SQLite FTS5.
5. Catalogue workflow: add, edit, delete, filter, sort and browse books with metadata, copies and live availability.
6. Transactional circulation: 14-day loans, 5 active loans per patron, 2 renewals, FIFO holds with reserved-copy pickup and a 3-day window, overdue fines of 0.25 per day.
7. Recommendations from real loans using a time-aware co-borrow graph with early-exit Dijkstra and an LRU cache.
8. Accounts with Argon2id passwords, zxcvbn strength checks, a signup verification code, staff approval, hashed HttpOnly session cookies, role guards and auth-route rate limiting.
9. Staff analytics and a responsive React interface for every role.
10. Verification with unit, integration and HTTP API tests, repeatable benchmarks and UI screenshots.

---

## 6. Scope of the Project

**Included**

- Rust CLI and HTTP API, SQLite persistence with migrations, React/TypeScript SPA.
- Hand-written trie, flat hash index, AVL tree, inverted index, two-stack FIFO queue, stable merge sort and co-borrow graph; LRU recommendation cache.
- Catalogue CRUD, metadata (year, language, publisher, subjects, derived genres, Open Library cover IDs), filters, facets, full-text search, autocomplete, title-range browse and live availability.
- Physical copies (barcode, shelf, condition, status).
- Circulation: checkout, return, renewal, overdue fines, holds with a reserved copy, fine settlement, patron "My Library".
- Auth and roles: signup with a verification code printed to the server console, staff approval, staff/admin management, session expiry, rate limiting.
- Analytics dashboard and catalogue cache refresh.
- Benchmarks with baselines and run spread, generated graphs and an HTML benchmark report.
- UI screenshots from the running SPA.

**Excluded**

- Real email/SMS delivery of the signup code; the code is printed to the server console and requested only at signup. Login is email + password, not two-factor.
- Online payment for fines; staff mark fines paid or waived.
- Storing cover images (only Open Library cover IDs are stored; thumbnails load from a remote URL).
- Multi-instance deployment, distributed caches, Postgres or cloud infrastructure.
- Native mobile apps and dark mode.
- Offline support for the SPA.

---

## 7. Existing System

The desk keeps a spreadsheet or paper register of books and a separate issue register. Lookups are linear scans, availability is inferred by checking the issue register by hand, and double-issue errors are possible. Fines and hold queues are tracked informally. Reports are assembled by copying data into another sheet, and lending history is not used for discovery.

---

## 8. Proposed System

| Existing limitation | Improvement |
| --- | --- |
| Manual book search is slow and error-prone | Hash-table ISBN lookup, AVL exact-title lookup and trie autocomplete |
| Full-text search is absent or a slow SQL scan | Inverted index with weighted, deterministic ranking; benchmarked against `LIKE` and FTS5 |
| Availability is guessed from a separate register | `copies` table with per-copy status and live counts in one batched query per page |
| Double-issue and unlimited borrowing are possible | Transactional checkout with copy state, partial unique index and a 5-loan cap |
| Overdue fines and renewals are tracked informally | Automatic fine on return, 2-renewal cap, renewal blocked when holds exist |
| Waitlists are kept in a notebook | FIFO holds table with ready promotion, reserved `copy_id`, 3-day pickup expiry and background cleanup |
| No discovery from lending history | Time-aware co-borrow graph with decayed weights and Dijkstra recommendations |
| Reports require manual work | Analytics dashboard from SQL aggregates and in-memory structure stats |
| Spreadsheet has no access control | Role-based auth with signup verification, approval workflow, Argon2id and session cookies |

---

## 9. Data Structures Used

The hand-written structures live in `src/structs/`. The LRU cache uses the `lru` crate. Standard Rust `Vec`, `HashMap`, `HashSet` and `BinaryHeap` back the internals of the custom structures.

| Structure | Used for | Why chosen |
| --- | --- | --- |
| Prefix trie (`src/structs/trie.rs`) | Title, author and patron autocomplete; popularity-ranked prefix matches | Walks `P` characters, collects the `M` matches under the prefix and keeps the best `limit` in a bounded heap |
| Flat open-addressed hash table (`src/structs/hash_index.rs`) | ISBN → book ID lookup, duplicate detection | Average O(1); linear probing with tombstones, power-of-two growth at 70% load, no per-bucket allocations |
| AVL tree with subtree sizes (`src/structs/avl.rs`) | Exact-title lookup, accent-insensitive title search, inclusive ranges, rank paging | Guaranteed O(log n) height; subtree sizes let `in_order_page(offset, limit)` skip whole subtrees |
| Inverted index (`src/structs/inverted_index.rs`) | Full-text search: title (weight 3), author (2), ISBN and subjects (1) | No SQL `LIKE` scans; intersection starts from the shortest posting list and ranks by field weight, popularity and title |
| Adjacency-list co-borrow graph (`src/structs/graph.rs`) | "People who borrowed this also borrowed…" and shortest path | Sparse `HashMap` adjacency lists; edges hold a decayed score, lifetime count and last timestamp; lazy decay, BFS and early-exit Dijkstra |
| Two-stack FIFO queue (`src/structs/queue.rs`) | BFS shortest-path search | Amortised O(1) enqueue/dequeue; each element moves between stacks once |
| Stable merge sort (`src/structs/sort.rs`) | Orders full-text hits and recommendation candidates | Stable O(n log n) |
| LRU cache (`lru` crate, `src/server/state.rs`) | Bounded recommendation cache (512 entries) | Repeated book views hit cache; the key includes the refresh version so a catalogue refresh invalidates it |

Notes:

- Accent-insensitive keys use NFKD normalization and combining-mark removal (`src/core/text.rs`), so "Élusione" and "Elusione" share a key while the display label is kept.
- Hash table slots are `Empty`, `Tombstone` or `Occupied` in one `Vec<Slot>`.
- Graph edges are undirected, stored as `a < b`; self-loops are rejected.
- Trie terminal nodes store `(id, label, popularity)`.
- No standalone linked-list module; FIFO hold order in SQLite uses `ORDER BY placed_at`.

---

## 10. Algorithms Used

| Algorithm | Purpose | Average | Worst |
| --- | --- | --- | --- |
| Open addressing with linear probing, tombstones, rehash | Hash insert / get / delete | O(1) | O(n) |
| AVL insertion with rotations and height/size updates | Balanced title index | O(log n) | O(log n) |
| Subtree-size rank paging | `in_order_page` / paginated browse | O(log n + limit) | O(log n + limit) |
| AVL range traversal | Inclusive title range `[lo, hi]` | O(log n + k) | O(log n + k) |
| Trie prefix + bounded top-k heap | Ranked autocomplete | O(P + M log limit) | O(P + M log limit) |
| Posting-list intersection and weighted scoring | Multi-token full-text search | O(t log t + Σ Sᵢ + C log C) | same |
| Dijkstra with min-heap, lazy decay and early exit | Recommendations from a seed book | O((V + E) log V) | O((V + E) log V) |
| BFS with two-stack FIFO queue | Shortest hop path between two books | O(V + E) | O(V + E) |
| Stable merge sort | Order search and recommendation results | O(n log n) | O(n log n) |
| Two-pointer sliding window | Co-borrow pairs within ±30 days | O(L + P) | O(L + P) |
| Exponential decay, memoryless update | Time-aware edge score | O(1) per event/query | O(1) |
| NFKD normalization + mark removal | Accent-insensitive matching | O(len) | O(len) |

Conventions: `n` = indexed books; `L` = key length; `P` = prefix length; `M` = matches under prefix; `k` = returned range/limit; `t` = query tokens; `S` = posting-list length; `C` = candidate matches; `V`, `E` = graph nodes/edges.

AVL height at 100,000 keys is 20, within the AVL bound `height ≤ 1.44 · log₂(n + 2) − 0.33 ≈ 24`. Per-operation AVL lookup time is dominated by a fixed Unicode-folding cost (~0.8–1.7 µs, flat across sizes) rather than the tree walk, which grows from 101 ns at n=100 to 671 ns at 100,000 — the logarithmic traversal is real but hidden under the folding cost (see the `avl_fold` / `avl_tree` split in `benchmark_results.csv`). Trie prefix time grows with the number of matches under the prefix, since a prefix matches more entries as the catalogue grows (33 µs at 100 books to 494 µs at 100,000).

---

## 11. Programming Language

- **Backend:** Rust 1.98.0 (Cargo 1.98.0), edition 2024. Memory safety, explicit error handling and safe concurrency with Tokio/Axum, with the data structures free of third-party crates.
- **Frontend:** TypeScript with React 18 and Vite 6.4.6, built with `tsc --noEmit && vite build`.
- **Persistence:** SQLite 3 accessed through `sqlx` 0.9.
- **Data preparation:** Python 3 script (`scripts/extract_openlibrary.py`) for Open Library enrichment.

---

## 12. Software Requirements

- **Toolchain:** Rust 1.98.0 and Cargo 1.98.0 (any recent stable Rust supporting edition 2024).
- **Frontend:** Node.js 24.12.0, npm 11.6.2 (Vite 6.4.6; dependencies in `frontend/package.json`).
- **Database:** SQLite 3 (bundled through `sqlx`; FTS5 is available for the benchmark baseline; no separate server).
- **OS:** Developed and tested on Windows; portable to Linux/macOS.
- **Optional:** Python 3 for `scripts/extract_openlibrary.py`.
- **Commands:**

```bash
cargo run                                       # API server on 127.0.0.1:3000
cd frontend && npm install && npm run dev       # SPA on http://localhost:5173
cargo test --all-targets                        # 78 unit + integration + HTTP tests
cargo run --release --bin bench                 # benchmarks incl. baselines and spread
cd frontend && npm run build                    # TypeScript check + production build
```

---

## 13. Hardware Requirements

- **Processor:** Dual-core x86-64; four cores recommended. Benchmark host: Intel Core i7-9850H @ 2.60 GHz (12 logical CPUs).
- **RAM:** 4 GB minimum; 8 GB recommended. Benchmark host: 31.8 GB.
- **Storage:** About 2 GB free for Rust build artifacts, plus the dataset. The seeded database is about 46 MB for 100,000 books.
- **Display:** 1280×800 or larger; the layout is responsive down to 360 px.

---

## 14. Functional Requirements

| ID | Feature | Input | Output |
| --- | --- | --- | --- |
| FR1 | Sign up with password strength check | Email, display name, password | Pending account + six-digit verification code on the server console, or `weak_password` details |
| FR2 | Verify signup code | Email, 6-digit code | Account moves to pending approval; invalid or expired codes rejected |
| FR3 | Approve / reject / suspend / reinstate accounts | Staff/admin action, user ID | Updated status and assigned card number |
| FR4 | Log in / log out / session check | Email, password | `HttpOnly` session cookie and user DTO |
| FR5 | Create staff account (admin) | Email, name, strong password | Approved staff account |
| FR6 | Add, edit, delete a book (staff+) | ISBN, title, author | Created/updated book or delete; duplicate ISBN returns 409 |
| FR7 | Browse catalogue with filters and facets | Query, author, genre, subject, language, year range, availability, sort, page | Paginated books with metadata, cover ID and live availability |
| FR8 | Full-text search / autocomplete | Query, field (title/author/patron), limit | Ranked books or prefix suggestions |
| FR9 | Title range browse | `lo`, `hi`, limit | Books in the AVL title range |
| FR10 | Manage copies (staff+) | Book ID, barcode, shelf, condition, status | Copy record and updated availability |
| FR11 | Check out a copy (staff+) | Patron ID, copy ID or book ID | 14-day loan, updated copy status, reserved-hold pickup, co-borrow update, popularity bump |
| FR12 | Return a loan (staff+) | Loan ID | Closed loan, returned copy, fine if late, next hold promoted to `ready` with its reserved copy |
| FR13 | Renew a loan | Loan ID | Due date +14 days, renewal count +1 (max 2, blocked by holds) |
| FR14 | Place / list / cancel holds | Book ID or hold ID | FIFO hold, queue position, ready state with pickup deadline and reserved `copy_id` |
| FR15 | List and settle fines | Filters; fine ID | Fines with unpaid total; staff marks paid or waived |
| FR16 | Patron "My Library" | Patron session | Own loans, holds, fines and eligibility |
| FR17 | Analytics dashboard | `days` period | KPIs, time series, top books/authors, genre/language breakdown, inventory |
| FR18 | Refresh catalogue cache (staff+) | API call | Indices, decayed graph and patron trie rebuilt from SQLite |
| FR19 | Inspect DSA statistics | Public request | Index sizes, AVL height, graph size, hash load factor, inverted terms, cache length |
| FR20 | Book detail and recommendations | Book ID, optional depth/limit/half-life | Book, copies, neighbours, recommendations, shortest path |

---

## 15. Non-Functional Requirements

- **Performance:** On 100,000 books (median of five release runs): ISBN get 104 ns, AVL get 1.70 µs, AVL range 18.74 µs, trie prefix 494.19 µs, single-token search 50.23 µs, inverted miss 1.60 µs. AVL height 20. Baselines at the same size: linear ISBN scan 342.65 µs (3,295× slower), SQL `LIKE` 20.83 ms (422× slower), ranked SQLite FTS5 1.43 ms (29× slower). Results in `benchmarks/benchmark_results.csv`, `benchmark_spread.csv` and `benchmark_report.html`.
- **Reliability:** 78 tests pass (72 unit, 3 circulation integration, 3 HTTP API). Errors return JSON envelopes; circulation writes run in SQLite transactions; constraints enforce unique ISBNs, valid statuses, one active loan per copy and `a < b` edges.
- **Security:** Argon2id passwords; zxcvbn score ≥ 3 (patrons) and ≥ 4 (staff/admin); signup code stored hashed with 5-minute expiry and 5 attempts; session tokens stored as SHA-256 hashes in `HttpOnly; SameSite=Lax` cookies (7 days); role extractors on staff/admin routes; `signup`, `login`, `verify-email` and `resend-verification` are rate-limited (burst 10, one token per 90 s); SQL uses bound parameters.
- **Maintainability:** One module per concern (`core`, `domain/*`, `storage`, `server`, `structs`, `bin`), numbered migrations, unit tests beside each structure.
- **Scalability:** Demo data has 100,000 books, 126,506 subject links, 17,953 copies, 2,206 loans, 223 fines, 25 holds and 5,881 co-borrow edges. Indices are rebuilt from SQLite at startup or refresh; catalogue pages fetch copy counts in one extra query.
- **Usability:** Role-aware sidebar and routes; loading, empty and error states; accessible tabs and focus rings; responsive at 360/768/1280 px.

---

## 16. Modules

- **`src/core`** — `LibrarianError` and text helpers (NFKD accent folding, ISBN normalization, tokenization).
- **`src/domain/auth`** — zxcvbn validation, Argon2id hashing, signup verification challenge, session tokens, cookies, user/session queries.
- **`src/domain/catalog`** — `Catalog` facade over the in-memory structures; filters, facets, metadata and genre derivation, CSV enrichment.
- **`src/domain/circulation`** — copies, transactional checkout/return/renew with reserved-hold pickup, holds, fines, demo seeding.
- **`src/domain/analytics`** — SQL aggregate queries for the dashboard.
- **`src/storage`** — SQLite pool, migrations, load/save/seed, incremental co-borrow recording, co-borrow rebuild, batched copy counts.
- **`src/server`** — Axum state, routers, DTOs, JSON errors, extractors, CORS, rate limiting, background cleaner.
- **`src/structs`** — hand-written `trie`, `hash_index`, `avl`, `inverted_index`, `graph`, two-stack `queue`, stable merge `sort`.
- **`src/cli.rs`, `src/main.rs`** — clap commands (serve, seed, enrich, admin, circulation, stats) with the server as default.
- **`src/bin/bench.rs`** — multi-run benchmark and report generator with baselines.
- **`frontend/src`** — React SPA: auth, role-aware sidebar, catalogue, book detail, range, copies, circulation, admin, analytics, my library, stats, add book.
- **`migrations/001`–`006`** — books, auth/users, metadata, copies/circulation, hold reserved copy, copies index.

---

## 17. System Architecture

```mermaid
flowchart TD
    subgraph Client["Browser / CLI"]
        SPA["React + TypeScript SPA"]
        CLI["Rust CLI (clap)"]
    end

    subgraph HTTP["Axum HTTP Server"]
        Router["Routers + CORS + Trace"]
        AuthMW["Auth extractors + scoped rate limiter"]
        Routes["Catalogue / Auth / Admin / Circulation / Analytics routes"]
        Cleaner["Hourly background cleaner"]
    end

    subgraph Domain["Domain Services"]
        AuthSvc["Auth service (Argon2id, zxcvbn, signup verification code, sessions)"]
        CatalogSvc["Catalog facade"]
        CircSvc["Circulation service (policy + transactions)"]
        AnalyticsSvc["Analytics aggregates"]
    end

    subgraph Structures["In-memory Data Structures"]
        Trie["Trie (titles/authors/patrons)"]
        Hash["Flat HashIndex (ISBN)"]
        AVL["AVL tree + subtree sizes"]
        Inv["InvertedIndex"]
        Graph["CoBorrowGraph (decayed weights)"]
        Queue["Two-stack FIFO Queue (BFS)"]
        LRU["LRU recommendation cache"]
    end

    DB[("SQLite\nlibrarian.sqlite3\n(books, users, copies, loans, holds, fines, checkouts)")]
    OL["Open Library covers (lazy image URLs)"]

    SPA --> Router
    CLI --> DB
    Router --> AuthMW --> Routes
    Routes --> AuthSvc --> DB
    Routes --> CatalogSvc
    Routes --> CircSvc --> DB
    Routes --> AnalyticsSvc --> DB
    CatalogSvc --> Trie
    CatalogSvc --> Hash
    CatalogSvc --> AVL
    CatalogSvc --> Inv
    CatalogSvc --> Graph
    Graph --> Queue
    Routes --> LRU
    DB -- "load / rebuild at startup & refresh" --> CatalogSvc
    Cleaner --> DB
    SPA -. "cover thumbnails" .-> OL
```

The browser or CLI sends requests to the Axum router, where extractors resolve the session cookie and enforce roles. Catalogue reads use the in-memory structures plus SQL filters for extra attributes, and copy counts for a page are fetched in one query. Writes take a lock, commit to SQLite in a transaction, then update memory (indices, decayed co-borrow graph, recommendation cache, patron trie). A background task removes expired sessions, stale verification codes and expired ready holds. SQLite remains the source of truth.

---

## 18. Flowchart

```mermaid
flowchart TD
    A([Start]) --> B[Open Librarian SPA]
    B --> C{Session active?}
    C -- No --> D[Log in, or sign up + console email code + approval]
    D --> E[Resolve role]
    C -- Yes --> E
    E --> F{Choose action}
    F -- Browse --> G[Catalogue, search, title range, recommendations]
    F -- Patron --> H[My Library: loans, renews, holds, fines]
    F -- "Staff/Admin" --> I[Circulation, copies, admin, analytics, cache refresh]
    G --> J[Read in-memory indices; writes update SQLite + indices]
    H --> J
    I --> J
    J --> K{Continue?}
    K -- Yes --> F
    K -- No --> L([Exit / logout])
```

---

## 19. Algorithm / Pseudocode

### 19.1 Add book

```
ADD_BOOK(isbn, title, author, meta):
    clean <- normalise_isbn(isbn)
    if clean is empty or title/author empty: return invalid_input
    acquire write_lock
    if hash_index.get(clean) exists: return duplicate_isbn (409)
    id <- INSERT books row in SQLite
    catalog.add_book_enriched(id, clean, title, author, meta)
        hash_index.insert(clean, id)
        avl.insert(title, id)
        trie.insert_with_popularity(id, title, 0)
        inverted.insert(id, tokens(title:3, author:2, clean, subjects:1))
        graph.ensure_node(id)
    clear_recommendation_cache()
    release write_lock
    return created book
```

### 19.2 AVL insertion with duplicate handling and balance

```
FOLD(text) = casefold(remove_combining_marks(NFKD(text)))

AVL_INSERT(node, title, id) -> (node, inserted):
    key <- FOLD(title)
    if node is null: return new Node(key, title, id), true
    if key == node.key:
        if id in node.ids: return node, false
        append id to node.ids; sort; update_size(node); return node, true
    if key < node.key:
        node.left <- AVL_INSERT(node.left, title, id)
    else:
        node.right <- AVL_INSERT(node.right, title, id)
    if not inserted: return node, false
    update height and size
    rebalance with LL/RR/LR/RL rotations based on balance factor
    return node, true
```

### 19.3 Trie prefix top-k

```
PREFIXES(prefix, limit):
    node <- walk(root, FOLD(prefix))            # O(P)
    if node is null: return []
    heap <- bounded min-heap of size limit
    COLLECT(node):                              # every terminal under prefix
        for (id, label, popularity) in node.values:
            ranked <- (popularity, label, id)
            if heap.len < limit: heap.push(ranked)
            else if ranked > heap.peek: heap.pop(); heap.push(ranked)
        for child in node.children: COLLECT(child)
    return heap sorted by (popularity desc, label asc)
```

### 19.4 Full-text search

```
SEARCH(query, limit):
    tokens <- normalise_and_split(query)      # NFKD, lowercase, punctuation split
    if tokens empty: return []
    lists <- [postings[t] for t in tokens where t exists]
    if any token missing: return []
    sort lists by length ascending
    candidates <- set of ids in shortest list
    for other list in remaining lists:
        candidates <- intersection(candidates, ids(other list))
    for id in candidates:
        score <- sum over tokens of field_weight(token, id)
    stable_merge_sort(candidates) by (score desc, popularity desc, title asc)
    return first limit
```

### 19.5 Checkout (issue) with reserved hold pickup

```
CHECKOUT(patron_id, copy_id?, book_id?):
    begin SQLite transaction
    patron <- approved patron; else error
    if COUNT(active loans for patron) >= 5: rollback; conflict
    bid <- copy.book_id if copy_id given, else book_id
    ready_hold <- holds WHERE book_id=bid AND patron_id=patron_id AND status='ready'
    copy <- requested copy
         or ready_hold.copy_id copy
         or first available copy of bid
    if copy missing: rollback; conflict
    if copy.status == 'on_hold':
        require ready_hold exists and
                (ready_hold.copy_id is null or ready_hold.copy_id == copy.id)
        else conflict "copy is reserved for a hold pickup"
    else if copy.status != 'available': conflict
    if ready_hold exists: UPDATE holds SET status='fulfilled'
    INSERT loan(copy, book, patron, now, due=now+14 days, renewal_count=0)
    UPDATE copies SET status='loaned'
    for each other book borrowed by patron within ±30 days:
        record_coborrow(other, book) with lazy decay
    commit
    mirror co-borrow edges, bump popularity, clear LRU cache, reload patron trie
```

### 19.6 Return with fine and hold promotion

```
RETURN_LOAN(loan_id):
    begin transaction
    loan <- active loan by id; else not_found
    now <- UTC now
    UPDATE loans SET returned_at=now WHERE id=loan_id
    if now > loan.due_at:
        late_days <- ceil((now - due_at) / 1 day)
        INSERT fine(patron, loan, amount=late_days * 0.25, reason='overdue', status='unpaid')
    if no ready hold and a waiting hold exists (oldest first):
        UPDATE holds SET status='ready', expires_at=now+3 days, copy_id=loan.copy_id
        UPDATE copies SET status='on_hold' WHERE id=loan.copy_id
    else:
        UPDATE copies SET status='available' WHERE id=loan.copy_id
    commit
```

### 19.7 Recommendations (early-exit Dijkstra)

```
RECOMMEND(seed, depth, limit, half_life_days, now):
    snapshot <- catalog snapshot time
    global_decay <- 0.5 ^ ((now - snapshot) / half_life_days)
    dist[seed] <- 0; heap <- min-heap of (cost, hops, node)
    finalised <- {}; results <- []
    while heap not empty and len(results) < limit:
        (cost, hops, node) <- heap.pop()
        if node in finalised: continue
        finalised.add(node)
        if node != seed:
            results.append(node, cost)
            if len(results) == limit: break
        if hops >= depth: continue
        for (neighbour, edge) in graph[node]:
            if neighbour in finalised: continue
            edge_score <- edge.score * global_decay
            step_cost <- max(1000.0 / max(edge_score, 0.0001), 10.0)
            new_cost <- cost + step_cost
            if new_cost < dist.get(neighbour, infinity):
                dist[neighbour] <- new_cost
                heap.push((new_cost, hops + 1, neighbour))
    return results
```

### 19.8 Time-aware co-borrow rebuild (two-pointer window)

```
REBUILD_COBORROW(half_life_days, now):
    edges <- map from (a, b) to (weight, decayed_score, last_time)
    for each patron:
        loans <- patron's loans sorted by checked_out_at
        left <- 0; right <- 0
        while left < len(loans):
            while right + 1 < len(loans) and
                  loans[right+1].time - loans[left].time <= 30 days:
                right <- right + 1
            for j in left+1 .. right:
                a <- min(book(left), book(j)); b <- max(...)
                if a == b: continue
                age_days <- (now - max(times)) / 86400
                edges[(a,b)].weight += 1
                edges[(a,b)].score += 0.5 ^ (age_days / half_life_days)
                edges[(a,b)].last_time <- max(previous, event_time)
            left <- left + 1
    replace checkouts table in one transaction
```

Incremental checkout update uses the memoryless property: `score(t1) = score(t0) * 0.5^((t1-t0)/half_life) + 1`.

---

## 20. Database Design

SQLite file: `librarian.sqlite3` in the project root (WAL mode, foreign keys on, 5 connections, 5 s busy timeout). Schema is created by six numbered migrations:

1. `001_init.sql` — `books(id, isbn UNIQUE, title, author)`, initial `checkouts`.
2. `002_auth_and_users.sql` — `users`, `sessions` (token hash, expiry).
3. `003_catalogue_metadata.sql` — `publish_year`, `language`, `publisher`, `cover_id`; `book_subjects`, `book_genres`; indexes.
4. `004_copies_and_circulation.sql` — `copies`, `loans`, `holds`, `fines`, and the derived `checkouts(a, b, weight, decayed_weight, last_coborrow_at)` table.
5. `005_hold_copy.sql` — `holds.copy_id` foreign key to `copies(id)` (indexed) so a ready hold identifies the reserved copy. Ready holds with `NULL` fall back to the book's `on_hold` copy.
6. `006_copies_book_status_index.sql` — index on `copies(book_id, status)`.

```mermaid
erDiagram
    BOOKS ||--o{ BOOK_SUBJECTS : has
    BOOKS ||--o{ BOOK_GENRES : has
    BOOKS ||--o{ COPIES : owns
    BOOKS ||--o{ LOANS : borrowed_as
    BOOKS ||--o{ HOLDS : requested_as
    USERS ||--o{ SESSIONS : owns
    USERS ||--o{ LOANS : borrows
    USERS ||--o{ HOLDS : places
    USERS ||--o{ FINES : owes
    COPIES ||--o{ LOANS : lends
    COPIES ||--o{ HOLDS : reserved_for
    LOANS ||--o{ FINES : may_assess
    BOOKS ||--o{ CHECKOUTS : edge_a
    BOOKS ||--o{ CHECKOUTS : edge_b

    BOOKS { INTEGER id PK
            TEXT isbn UK
            TEXT title
            TEXT author
            INTEGER publish_year
            TEXT language
            TEXT publisher
            INTEGER cover_id }
    USERS { INTEGER id PK
            TEXT email UK
            TEXT display_name
            TEXT password_hash
            TEXT role
            TEXT status
            TEXT card_number
            TEXT two_factor_code_hash }
    COPIES { INTEGER id PK
             INTEGER book_id FK
             TEXT barcode UK
             TEXT shelf
             TEXT condition
             TEXT status }
    LOANS { INTEGER id PK
            INTEGER copy_id FK
            INTEGER book_id FK
            INTEGER patron_id FK
            TEXT checked_out_at
            TEXT due_at
            TEXT returned_at
            INTEGER renewal_count }
    HOLDS { INTEGER id PK
            INTEGER book_id FK
            INTEGER patron_id FK
            INTEGER copy_id FK
            TEXT placed_at
            TEXT expires_at
            TEXT status }
    FINES { INTEGER id PK
            INTEGER patron_id FK
            INTEGER loan_id FK
            REAL amount
            TEXT reason
            TEXT assessed_at
            TEXT status }
    CHECKOUTS { INTEGER a FK
                INTEGER b FK
                INTEGER weight
                REAL decayed_weight
                TEXT last_coborrow_at }
```

Key integrity rules: unique ISBN; unique active loan per copy (partial unique index); unique active hold per patron/book; status/condition/role CHECK constraints; `a < b` on co-borrow edges; non-negative money amounts; timestamps as RFC3339 UTC text. Internal user columns keep the historical `two_factor_*` names; they store the signup email-verification challenge only.

---

## 21. Implementation

Key code locations:

| Area | Location |
| --- | --- |
| Hash table insert/probe/grow | `src/structs/hash_index.rs:114` |
| AVL rebalance/rotation | `src/structs/avl.rs:408` |
| AVL rank paging | `src/structs/avl.rs:319` |
| Trie prefix top-k | `src/structs/trie.rs:202` |
| Inverted index search | `src/structs/inverted_index.rs:80` |
| Co-borrow recommendation (early-exit Dijkstra) | `src/structs/graph.rs:239` |
| Catalogue full-text ranking | `src/domain/catalog/memory.rs:321` |
| Circulation checkout | `src/domain/circulation/service.rs:348` |
| Circulation return, fine and hold promotion | `src/domain/circulation/service.rs:626` |
| Hold placement, cancellation, expiry | `src/domain/circulation/service.rs:784`, `:891`, `:948` |
| Co-borrow rebuild | `src/storage/db.rs:263` |
| Batch copy counts | `src/storage/db.rs:378` |
| Password validation | `src/domain/auth/service.rs:57` |
| Router + scoped rate limiting | `src/server/mod.rs:75`, `src/server/auth_routes.rs:24` |
| Catalogue list handlers | `src/server/routes.rs:59`, `:71` |

The custom structure modules contain 52 unit tests (AVL 15, graph 13, trie 11, hash index 6, inverted index 3, queue 2, sort 2); the full suite is 78 tests.

---

## 22. Testing

| Command | Scope | Result |
| --- | --- | --- |
| `cargo test --all-targets` | Unit + integration + HTTP API tests | **78 passed, 0 failed** (72 unit, 3 circulation, 3 API) |
| `cd frontend && npm run build` | TypeScript check + Vite production build | **Passed**, 69 modules transformed |
| `cargo run --release --bin bench` | 10 sizes × 5 runs + 200 baseline queries/size | **Completed**; outputs in `benchmarks/` |

Selected test cases:

| TC | Scenario | Result |
| --- | --- | --- |
| TC1 | Hash insert/get/update, collisions, wrap-around, tombstones, growth | Pass |
| TC2 | AVL rotations, invariants, sorted insertion (height 20 at 100k) | Pass |
| TC3 | Accent-insensitive matching ("Élusione" vs "Elusione") | Pass |
| TC4 | Trie popularity ordering, tie-break, limit | Pass |
| TC5 | Inverted index single/multi-token ranking and miss | Pass |
| TC6 | Graph self-loop rejection; recent edge outranks older heavier edge | Pass |
| TC7 | Early-exit Dijkstra equals full expansion; depth and limit enforced | Pass |
| TC8 | Two-pointer window matches pairwise reference | Pass |
| TC9 | Signup verification code single-use; staff approval changes status | Pass |
| TC10 | Checkout/return/renew rules: limits, fine, hold promotion, sixth loan rejected | Pass |
| TC11 | Ready hold pickup: reserved copy, other patron rejected, holder checks out by book ID | Pass |
| TC12 | Catalogue HTTP CRUD, auth guards, duplicate ISBN 409, delete 204/404 | Pass |
| TC13 | Circulation HTTP + RBAC + analytics; batched copy counts | Pass |
| TC14 | Auth rate limit: 11th login 429; `/api/auth/me` not throttled | Pass |
| TC15 | Empty-database analytics returns 200 | Pass |
| TC16 | Two-stack FIFO queue; stable merge sort | Pass |
| TC17 | Frontend build (`tsc --noEmit && vite build`): no type errors; production bundle generated | Pass |

Manual checks: logged in as admin on the seeded database and captured the pages in section 23; confirmed staff/admin sidebar items appear only for the admin session; confirmed the 1440×900 layout renders cleanly.

Defects found and fixed:

- **Hold pickup:** a promoted ready hold set the copy to `on_hold`, but checkout only accepted `available` copies. Added `holds.copy_id` (migration 005) and accepted the reserved copy for the hold owner only.
- **Filter bind order:** `list_holds` and `list_loans` bound placeholders out of order; now bound in order.
- **Empty analytics 500:** `COALESCE(sum(amount), 0)` returned INTEGER while decoded as `f64`; fixed with `CAST(... AS REAL)`.
- **Rate limiter scope:** covered all auth routes including `/api/auth/me`; limited to `signup`, `login`, `verify-email`, `resend-verification`.
- **Catalogue N+1 queries:** copy counts now fetched in one batched query per page.

---

## 23. Output Screenshots

Captured from the running SPA (Vite dev server + Rust API, 1440×900) as the seeded admin account:

### Figure 1 — Login

![Login screen](screenshots/01-login.png)

### Figure 2 — Signup (details step with password strength)

![Signup screen](screenshots/02-signup.png)

### Figure 3 — Public catalogue

![Public catalogue](screenshots/03-catalogue-public.png)

### Figure 4 — Catalogue with staff/admin navigation

![Catalogue as admin](screenshots/04-catalogue-admin.png)

### Figure 5 — Book detail with copies, neighbours and recommendations

![Book detail](screenshots/05-book-detail.png)

### Figure 6 — AVL title-range browse

![Title range](screenshots/06-title-range.png)

### Figure 7 — System / DSA statistics

![System stats](screenshots/07-stats.png)

### Figure 8 — Circulation desk

![Circulation desk](screenshots/08-circulation.png)

### Figure 9 — Copies inventory

![Copies inventory](screenshots/09-copies.png)

### Figure 10 — Admin approvals, users, staff and catalogue cache

![Admin page](screenshots/10-admin.png)

### Figure 11 — Analytics dashboard

![Analytics dashboard](screenshots/11-analytics.png)

### Figure 12 — My Library

![My library](screenshots/12-my-library.png)

Generated benchmark figures:

![Lookup latency per operation](benchmarks/benchmark_plot.svg)

![Insert cost per structure](benchmarks/benchmark_insert_plot.svg)

![Search workload breakdown](benchmarks/benchmark_search_plot.svg)

![Miss lookup latency](benchmarks/benchmark_miss_plot.svg)

![AVL height growth](benchmarks/benchmark_avl_height.svg)

![Baseline hash vs linear scan](benchmarks/benchmark_baseline_hash.svg)

![Baseline inverted index vs SQL LIKE vs SQLite FTS5](benchmarks/benchmark_baseline_search.svg)

The interactive benchmark report is at `benchmarks/benchmark_report.html`; medians are in `benchmarks/benchmark_results.csv` and run spread in `benchmarks/benchmark_spread.csv`.

---

## 24. Results and Limitations

### 24.1 Benchmark methodology

- **Hardware:** Windows x86_64, Intel Core i7-9850H @ 2.60 GHz, 12 logical CPUs, 31.8 GB RAM, Rust 1.98.0 release build (`benchmarks/benchmark_hardware.txt`).
- **Dataset:** enriched Open Library CSV, sizes 100 → 100,000; 2,000 query samples per size.
- **Runs:** 5 runs per size. `benchmark_results.csv` stores medians; `benchmark_spread.csv` stores runs, median, mean, standard deviation, min and max. Per-operation columns are shown in ns/µs; insert columns are total time to build the structure.
- **Baselines:** 200 sampled queries per size (100 at n=100) over the same query set: linear ISBN scan; SQLite `LIKE` (`%term%` over title/author/isbn/subjects, `LIMIT 20`) on an in-memory table; SQLite FTS5 (`MATCH`, `ORDER BY rank`, `LIMIT 20`) on an in-memory FTS5 table, returning BM25-ranked results so the comparison with the ranked inverted index is like for like; hand-written inverted index search on the same tokens. Database setup is excluded from query latency; timings include execution and fetching up to 20 rows through `sqlx`.

### 24.2 Main benchmark results (median of 5 runs)

| n | Hash get | AVL get | Trie prefix | Inverted single | Inverted two-token | AVL height | Hash insert total | AVL insert total | Trie insert total | Inverted insert total |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 30 ns | 1.75 µs | 33.13 µs | 1.11 µs | 1.36 µs | 8 | 16.0 µs | 1.21 ms | 1.13 ms | 1.09 ms |
| 1,000 | 36 ns | 1.24 µs | 20.63 µs | 1.95 µs | 1.77 µs | 12 | 155.9 µs | 11.39 ms | 6.75 ms | 10.22 ms |
| 10,000 | 62 ns | 1.25 µs | 183.29 µs | 13.14 µs | 3.12 µs | 16 | 1.47 ms | 132.83 ms | 56.70 ms | 116.34 ms |
| 100,000 | 104 ns | 1.70 µs | 494.19 µs | 50.23 µs | 9.62 µs | 20 | 27.63 ms | 1.63 s | 620.48 ms | 1.15 s |

At 100,000 rows: hash miss 116 ns, AVL miss 1.60 µs, inverted miss 1.60 µs, AVL range 18.74 µs, trie contains 3.58 µs.

The AVL lookup split separates the two costs inside every lookup: folding the key takes a flat 0.84–1.7 µs at every size (NFKD normalisation dominates), while pure tree traversal on pre-folded keys grows 101 ns → 671 ns from n=100 to 100,000, consistent with O(log n) plus cache misses. AVL insert is ~16 µs per book, of which folding is only ~0.9 µs; the remainder is node allocation, cloning the key/title pair and rebalancing.

### 24.3 Baseline comparison (median of 5 runs, per query)

| n | Hash get | Linear scan | Speedup | Inverted sampled | SQL LIKE | FTS5 (ranked) | vs LIKE | vs FTS5 |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 30 ns | 171 ns | 6× | 962 ns | 152.57 µs | 175.00 µs | 159× | 182× |
| 1,000 | 36 ns | 1.84 µs | 51× | 1.85 µs | 477.99 µs | 177.59 µs | 258× | 96× |
| 10,000 | 62 ns | 19.56 µs | 315× | 16.24 µs | 3.23 ms | 650.71 µs | 199× | 40× |
| 100,000 | 104 ns | 342.65 µs | 3,295× | 49.39 µs | 20.83 ms | 1.43 ms | 422× | 29× |

Speedup columns compare the custom structure with its baseline on the same query sample. At small `n`, fixed async/query overhead dominates the SQL baselines. The FTS5 baseline returns BM25-ranked results (`MATCH ... ORDER BY rank LIMIT 20`), the same kind of ranked, limit-capped output the inverted index produces, so the comparison is like for like; SQLite FTS5 is ~29× slower than the custom inverted index at 100k on this single-token workload and offers broader query features, while the custom index wins on deterministic weighted ranking without an SQL round-trip. FTS5's search time grows more slowly with `n` than the custom index's (2.2× vs 3.0× from 10k to 100k), so the reported ratio is specific to this workload and these sizes.

### 24.4 Run-to-run spread at n = 100,000 (5 runs)

| Metric | Median | Mean | Std dev | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| hash get | 104 ns | 106 ns | 11 ns | 92 ns | 126 ns |
| linear scan | 342.65 µs | 345.93 µs | 5.99 µs | 339.15 µs | 353.83 µs |
| AVL get | 1.70 µs | 1.80 µs | 135 ns | 1.69 µs | 1.97 µs |
| AVL fold (key normalisation only) | 839 ns | 870 ns | 58 ns | 808 ns | 943 ns |
| AVL traversal (pre-folded keys only) | 671 ns | 716 ns | 112 ns | 631 ns | 939 ns |
| AVL range | 18.74 µs | 19.31 µs | 2.73 µs | 16.48 µs | 24.50 µs |
| trie prefix | 494.19 µs | 466.88 µs | 51.69 µs | 390.72 µs | 521.47 µs |
| inverted single | 50.23 µs | 51.30 µs | 2.22 µs | 49.02 µs | 54.86 µs |
| SQL LIKE | 20.83 ms | 20.55 ms | 456.86 µs | 19.74 ms | 21.00 ms |
| SQLite FTS5 (ranked) | 1.43 ms | 1.46 ms | 77.14 µs | 1.37 ms | 1.58 ms |
| AVL height (levels) | 20 | 20 | 0 | 20 | 20 |

The full spread table for every size and metric is in `benchmarks/benchmark_spread.csv`.

### 24.5 Interpretation

- Hash lookup stays within one order of magnitude (30 ns → 104 ns) across three orders of magnitude of `n`; the rise reflects cache misses once the table outgrows the CPU caches, so "average O(1)" remains fair. It is 3,295× faster than a linear ISBN scan at 100,000 books.
- The measured AVL height stays within the AVL bound (height 20 at 100,000 keys vs the bound of about 24). Per-lookup time is dominated by the fixed Unicode-folding cost (~0.8–1.7 µs) rather than the traversal, which grows 101 ns → 671 ns over the measured sizes.
- Trie prefix time grows with the number of matches under the prefix ("the" matches many more titles at 100k): 33 µs → 494 µs. The prefix workload samples 3–16 character prefixes of random titles with the same distribution at every size; the jumpiness at small `n` comes from varying match counts and cache effects, not a changing workload.
- Single-token search takes 50.23 µs at 100k: 422× faster than SQL `LIKE` and about 29× faster than ranked SQLite FTS5 on the sampled workload.
- Insert costs reflect building each structure from scratch: hash is cheapest (~0.28 µs/book at 100k); AVL pays for node allocation, key/title cloning and rebalancing (~16 µs/book, of which folding is only ~0.9 µs); the trie pays for prefix structure; and the inverted index for tokenizing and postings.

### 24.6 Demo dataset

The seeded `librarian.sqlite3` contains 100,000 enriched books (126,506 subject links), 120 demo patrons, 17,953 copies across 10,000 books, 2,206 real loans, 223 fines, 25 holds and 5,881 time-decayed co-borrow edges rebuilt from those loans. The SQLite file is about 46 MB.

### 24.7 Limitations

- **Signup verification delivery:** the six-digit code is printed to the server console, not sent by email/SMS; it is requested only at signup. Login is email + password.
- **Single-node architecture:** SQLite plus process-local indices. CLI or external edits require a catalogue refresh; no multi-instance consistency or distributed cache.
- **Hand-written DSA scope:** five catalogue structures plus the two-stack FIFO queue and stable merge sort are custom; the LRU cache uses the `lru` crate, the graph uses standard Rust collections, and there is no standalone linked list.
- **Search semantics:** deterministic weighted token matching without stemming, fuzzy matching or IDF. The FTS5 baseline measures BM25-ranked search (`MATCH ... ORDER BY rank LIMIT 20`) so both sides return ranked, limit-capped results; the SQL `LIKE` baseline is an unranked naive scan.
- **Cover images:** thumbnails depend on Open Library; failures fall back to a monogram.
- **Frontend verification:** the production build and TypeScript check pass and screenshots were captured with Playwright, but there is no automated E2E suite in CI.
- **Analytics** use SQL aggregates; the DSA showcase is exposed through `/api/stats`, search, range, recommendations and benchmarks.
- **Pagination** uses offset/limit rather than keyset cursors.
- **No payment processing:** staff mark fines paid or waived.
- **Benchmark scope:** one machine, 5 runs, 200 sampled baseline queries, SQLite baselines in memory; absolute timings vary by hardware and background load across sessions (e.g. hash lookup medians ranged 75–104 ns across reruns at n=100,000).

---

## 25. Conclusion and Future Scope

The project delivers a working library management system in which each data structure serves a concrete operation: ISBN lookup uses the hash table, ordered browsing and ranges use the AVL tree, autocomplete uses the trie, full-text search uses the inverted index, and recommendations use the decayed co-borrow graph. On 100,000 books the five-run medians confirm the expected asymptotics, with 3,295× over a linear ISBN scan, 422× over SQL `LIKE` and 29× over ranked SQLite FTS5. The 78 automated tests cover the structures, circulation policy (including reserved hold pickup), authentication, rate limiting and HTTP behaviour; the frontend production build passes.

Future work:

1. Deliver the signup verification code by email/SMS and add a login-time second factor if required.
2. Replace offset pagination with keyset pagination and virtualised tables for very large catalogues.
3. Add automated Playwright E2E assertions in CI.
4. Add stemming or fuzzy matching while keeping a deterministic mode.
5. Support multi-instance deployment with a shared cache and database (Postgres/Redis).
6. Add fine payment, receipts and CSV/PDF exports; expand benchmarks to p50/p95/p99 across machines.

---

## Appendix A — Repository Map

```
src/
├── main.rs / cli.rs          entrypoint + CLI commands (serve, seed, enrich, admin, circulation, stats)
├── lib.rs                    public module re-exports
├── core/                     errors.rs, text.rs (accent folding, ISBN normalization, tokenizing)
├── domain/
│   ├── auth/                 service.rs, store.rs
│   ├── catalog/              memory.rs, queries.rs, metadata.rs, enrich.rs
│   ├── circulation/          service.rs, demo.rs
│   └── analytics/            mod.rs
├── storage/db.rs             SQLite connect + migrations, load/save/seed, co-borrow rebuild, batch copy counts
├── server/                   mod.rs, state.rs, routes.rs, auth_routes.rs, admin_routes.rs, circulation_routes.rs, analytics_routes.rs, dto.rs, error.rs, extractors.rs
├── structs/                  avl.rs, graph.rs, hash_index.rs, inverted_index.rs, trie.rs, queue.rs, sort.rs
└── bin/bench.rs              multi-run benchmarks, baselines, SVG/HTML report generator
migrations/                   001_init, 002_auth_and_users, 003_catalogue_metadata,
                              004_copies_and_circulation, 005_hold_copy, 006_copies_book_status_index
frontend/src/                 React SPA: App.tsx, main.tsx, api.ts, pages/, layout/, components/, context/, styles/
scripts/extract_openlibrary.py  builds books_enriched.csv from Open Library dump files
books_enriched.csv            bundled dataset: 100,000 rows (isbn, title, author, publish_year, language, publisher, cover_id, subjects)
tests/                        circulation.rs, api.rs
screenshots/                  12 captured UI screenshots
benchmarks/                   benchmark_results.csv, benchmark_spread.csv, benchmark_hardware.txt, 7 SVG plots, benchmark_report.html
```

## Appendix B — Reproduce the Evidence

### What to install / download first

- **Rust toolchain** (rustup, includes Cargo): https://rustup.rs — Rust 1.98+ (edition 2024). Check with `cargo --version`.
- **Node.js and npm** (for the React frontend): https://nodejs.org — Node 24+ / npm 11+. Check with `node --version`.
- **Python 3** (optional): only needed to rebuild `books_enriched.csv` from Open Library dumps; not needed to run, seed or benchmark.
- **Dataset CSV:** `books_enriched.csv` is included in the repository root (100,000 rows, about 13 MB), so no download is needed. To regenerate it from source: download Open Library's dump files from https://openlibrary.org/developers/dumps/ (`ol_dump_authors_latest.txt.gz` and `ol_dump_editions_latest.txt.gz`) and run:

```bash
python scripts/extract_openlibrary.py --authors ol_dump_authors_latest.txt.gz --editions ol_dump_editions_latest.txt.gz --out books_enriched.csv --limit 100000
```

- **Database:** `librarian.sqlite3` is not tracked in git; it is created automatically on first connect (migrations run on connect) by the commands below. No database server is needed.
- **Network:** needed only for `npm install`, the optional Open Library dump download, and lazy cover thumbnails (which fall back to a monogram).

### Commands

```bash
# 1. Build and test everything (run from the repository root)
cargo test --all-targets

# 2. Frontend type check + production build
cd frontend && npm install && npm run build && cd ..

# 3. Create the database and demo data from the bundled CSV (migrations run automatically)
cargo run -- seed --from-csv books_enriched.csv
cargo run -- enrich --from-csv books_enriched.csv
cargo run -- circulation seed --patrons 120 --books 10000 --seed 42
cargo run -- admin create --email admin@library.local --name "Head Librarian" --password "<your-strong-passphrase>"

# 4. Run the app
cargo run                                  # API at http://127.0.0.1:3000
cd frontend && npm run dev                 # SPA at http://localhost:5173

# 5. Regenerate the benchmark artefacts (5 runs, 200 baseline queries; auto-picks ./books_enriched.csv)
cargo run --release --bin bench
# Equivalent explicit form, or a quick synthetic smoke run
cargo run --release --bin bench -- --data books_enriched.csv --runs 5 --queries 2000 --baseline-queries 200
cargo run --release --bin bench -- --synthetic --sizes 100,1000 --queries 500 --runs 3
```
