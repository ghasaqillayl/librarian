//! Optional command-line interface, parsed with clap.
//!
//! Running `librarian` with no arguments starts the web server. Any
//! subcommand here is handled by the CLI instead.

use clap::{Parser, Subcommand};
use librarian::auth;
use librarian::auth_db;
use librarian::catalog::Catalog;
use librarian::db;
use librarian::demo;
use librarian::enrich;
use librarian::errors::{LibrarianError, Result as LibrarianResult};
use librarian::normalise_isbn;
use librarian::server;
use sqlx::SqlitePool;
use std::{fs, process};

const CAPACITY: usize = 10_000;

#[derive(Parser)]
#[command(
    name = "librarian",
    version,
    about = "A small DSA showcase: library catalogue CLI and web server"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub enum Command {
    /// Start the web server (also the default when no command is given)
    Serve {
        #[arg(long, default_value = "127.0.0.1:3000")]
        bind: String,
    },
    /// Show the implementation checklist
    Status,
    /// Inspect SQLite directly
    Tables,
    /// Delete the SQLite file
    Reset,
    /// Insert into SQLite + all four structures
    Add {
        isbn: String,
        title: String,
        author: String,
    },
    /// O(1) hash lookup by ISBN
    Get { isbn: String },
    /// O(log n) AVL lookup by exact title
    Title {
        #[arg(required = true)]
        title: Vec<String>,
    },
    /// Trie autocomplete
    Prefix {
        prefix: String,
        #[arg(short, long, default_value_t = 10)]
        limit: usize,
    },
    /// AVL range query
    Range {
        lo: String,
        hi: String,
        #[arg(short, long)]
        limit: Option<usize>,
    },
    /// Add a co-borrow edge
    Checkout { a: i32, b: i32 },
    /// Weighted Dijkstra recommendations
    Recommend {
        id: i32,
        #[arg(default_value_t = 2)]
        depth: usize,
        #[arg(default_value_t = 10)]
        limit: usize,
    },
    /// BFS shortest path
    Path { from: i32, to: i32 },
    /// Persisted vs in-memory structure sizes
    Stats,
    /// Print how to run the benchmark
    Bench,
    /// Manage accounts (admin creation via zxcvbn-validated password)
    Admin {
        #[command(subcommand)]
        action: AdminAction,
    },
    /// Backfill Open Library metadata (year, language, cover, subjects, genres)
    Enrich {
        /// Enriched CSV from scripts/extract_openlibrary.py
        #[arg(long, value_name = "PATH")]
        from_csv: String,
    },
    /// Seed demo circulation (patrons, copies, loans, holds, fines) and rebuild
    /// the time-aware co-borrow graph from real loans
    Circulation {
        #[command(subcommand)]
        action: CirculationAction,
    },
    /// Generate or import books plus synthetic co-borrow edges
    Seed {
        /// Import books from a CSV with isbn,title,author columns
        #[arg(long, value_name = "PATH")]
        from_csv: Option<String>,
        /// Number of books to generate/import (default 2000 synthetic, 100000 from CSV)
        #[arg(long)]
        count: Option<usize>,
        /// Number of distinct books eligible for co-borrows (default all synthetic, 10000 from CSV)
        #[arg(long)]
        lent_books: Option<usize>,
        /// Number of co-borrow events to record (default 2 × count synthetic, 2 × lent-books from CSV)
        #[arg(long)]
        edges: Option<usize>,
        /// Deterministic generator seed (also changes generated ISBNs)
        #[arg(long, default_value_t = 42)]
        seed: u64,
    },
}

#[derive(Subcommand)]
pub enum AdminAction {
    /// Create an approved admin account from the CLI
    Create {
        #[arg(long)]
        email: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        password: String,
    },
    /// List all admin and staff accounts
    List,
}

#[derive(Subcommand)]
pub enum CirculationAction {
    /// Seed demo patrons, copies, loans, holds and fines, then rebuild the graph
    Seed {
        #[arg(long, default_value_t = 120)]
        patrons: usize,
        #[arg(long, default_value_t = 10_000)]
        books: usize,
        #[arg(long, default_value_t = 42)]
        seed: u64,
    },
}

/// Parse arguments and run a CLI command if one was supplied.
///
/// Returns `false` when no subcommand was given, meaning the caller should
/// start the default web server.
pub async fn try_run() -> bool {
    let cli = Cli::parse();
    let Some(command) = cli.command else {
        return false;
    };

    match command {
        Command::Serve { bind } => {
            if let Err(e) = server::serve(&bind).await {
                eprintln!("server error: {e}");
                process::exit(1);
            }
        }
        Command::Status => status(),
        Command::Bench => println!("Run the benchmark with: cargo run --release --bin bench"),
        Command::Seed {
            from_csv,
            count,
            lent_books,
            edges,
            seed,
        } => {
            let pool = connection().await;
            let (books, lent_books, edge_events) = match &from_csv {
                Some(path) => {
                    let limit = count.unwrap_or(100_000);
                    let lent = lent_books.unwrap_or(10_000);
                    let edge_events = edges.unwrap_or_else(|| lent.saturating_mul(2));
                    match read_seed_csv(path, limit) {
                        Ok(books) => (books, Some(lent), edge_events),
                        Err(e) => {
                            eprintln!("reading {path}: {e}");
                            process::exit(1);
                        }
                    }
                }
                None => {
                    let count = count.unwrap_or(2_000);
                    let edge_events = edges.unwrap_or_else(|| count.saturating_mul(2));
                    (generate_seed_books(count, seed), lent_books, edge_events)
                }
            };
            match db::seed(&pool, &books, edge_events, seed, lent_books).await {
                Ok(report) => println!(
                    "seeded {} new books ({} lent) and {} co-borrow events \
                     (total: {} books, {} edges); restart a running server to reload the catalog",
                    report.inserted_books,
                    report.lent_books,
                    report.edge_events,
                    report.total_books,
                    report.total_edges,
                ),
                Err(e) => eprintln!("seeding: {e}"),
            }
        }
        Command::Admin { action } => {
            let pool = connection().await;
            match action {
                AdminAction::Create {
                    email,
                    name,
                    password,
                } => cmd_admin_create(&pool, &email, &name, &password).await,
                AdminAction::List => cmd_admin_list(&pool).await,
            }
        }
        Command::Enrich { from_csv } => {
            let pool = connection().await;
            cmd_enrich(&pool, &from_csv).await;
        }
        Command::Circulation { action } => {
            let pool = connection().await;
            match action {
                CirculationAction::Seed {
                    patrons,
                    books,
                    seed,
                } => cmd_circulation_seed(&pool, patrons, books, seed).await,
            }
        }
        Command::Reset => reset_db(),
        Command::Tables => {
            let pool = connection().await;
            print_tables(&pool).await;
        }
        Command::Add {
            isbn,
            title,
            author,
        } => {
            let pool = connection().await;
            let mut catalog = load_catalog(&pool).await;
            cmd_add(&pool, &mut catalog, isbn, title, author).await;
        }
        Command::Get { isbn } => {
            let pool = connection().await;
            let catalog = load_catalog(&pool).await;
            cmd_get(&catalog, isbn);
        }
        Command::Title { title } => {
            let title = title.join(" ");
            let pool = connection().await;
            let catalog = load_catalog(&pool).await;
            cmd_title(&catalog, title);
        }
        Command::Prefix { prefix, limit } => {
            let pool = connection().await;
            let catalog = load_catalog(&pool).await;
            cmd_prefix(&catalog, prefix, limit);
        }
        Command::Range { lo, hi, limit } => {
            let pool = connection().await;
            let catalog = load_catalog(&pool).await;
            cmd_range(&catalog, lo, hi, limit);
        }
        Command::Checkout { a, b } => {
            let pool = connection().await;
            let mut catalog = load_catalog(&pool).await;
            cmd_checkout(&pool, &mut catalog, a, b).await;
        }
        Command::Recommend { id, depth, limit } => {
            let pool = connection().await;
            let catalog = load_catalog(&pool).await;
            cmd_recommend(&catalog, id, depth, limit);
        }
        Command::Path { from, to } => {
            let pool = connection().await;
            let catalog = load_catalog(&pool).await;
            cmd_path(&catalog, from, to);
        }
        Command::Stats => {
            let pool = connection().await;
            let catalog = load_catalog(&pool).await;
            cmd_stats(&pool, &catalog).await;
        }
    }

    true
}

async fn connection() -> SqlitePool {
    db::connect().await.unwrap_or_else(|e| {
        eprintln!("opening {}: {e}", db::DB_FILE);
        process::exit(1);
    })
}

async fn load_catalog(pool: &SqlitePool) -> Catalog {
    db::load(pool, CAPACITY).await.unwrap_or_else(|e| {
        eprintln!("loading catalogue: {e}");
        process::exit(1);
    })
}

fn reset_db() {
    let candidates = [
        format!("{}-wal", db::DB_FILE),
        format!("{}-shm", db::DB_FILE),
        db::DB_FILE.to_string(),
    ];
    let mut removed_any = false;
    for path in candidates {
        match fs::remove_file(&path) {
            Ok(()) => {
                removed_any = true;
                println!("removed {path}");
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => eprintln!("removing {path}: {e}"),
        }
    }
    if !removed_any {
        println!("nothing to remove ({})", db::DB_FILE);
    }
}

async fn cmd_add(
    pool: &SqlitePool,
    catalog: &mut Catalog,
    isbn: String,
    title: String,
    author: String,
) {
    let isbn = normalise_isbn(&isbn);
    if catalog.find_by_isbn(&isbn).is_some() {
        eprintln!("duplicate ISBN {isbn}");
        return;
    }
    // DB-first: only update memory once the durable write succeeds.
    let id = match db::insert_book(pool, &isbn, &title, &author).await {
        Ok(id) => id,
        Err(e) => {
            eprintln!("saving: {e}");
            return;
        }
    };
    if let Err(e) = catalog.add_book(id, &isbn, &title, &author) {
        eprintln!("updating catalog: {e}");
        return;
    }
    println!("added book {id}: {title} ({isbn})");
}

fn cmd_get(catalog: &Catalog, isbn: String) {
    let isbn = normalise_isbn(&isbn);
    match catalog.find_by_isbn(&isbn) {
        Some(book) => println!("{book:?}"),
        None => println!("no book with ISBN {isbn}"),
    }
}

fn cmd_title(catalog: &Catalog, title: String) {
    let books = catalog.find_by_title(&title);
    if books.is_empty() {
        println!("no book titled '{title}'");
    } else {
        for book in books {
            println!("{book:?}");
        }
    }
}

fn cmd_prefix(catalog: &Catalog, prefix: String, limit: usize) {
    for book in catalog.autocomplete(&prefix, limit) {
        println!("  {:4}  {}", book.id, book.title);
    }
}

fn cmd_range(catalog: &Catalog, lo: String, hi: String, limit: Option<usize>) {
    for book in catalog.title_range(&lo, &hi, limit) {
        println!("  {:4}  {}", book.id, book.title);
    }
}

async fn cmd_checkout(pool: &SqlitePool, catalog: &mut Catalog, a: i32, b: i32) {
    if catalog.book(a).is_none() || catalog.book(b).is_none() {
        println!("cannot record co-borrow: both ids must be existing books");
        return;
    }
    if a == b {
        println!("cannot record co-borrow: self-loop on book {a} is not allowed");
        return;
    }
    // DB-first: only update memory once the durable write succeeds.
    if let Err(e) = db::save_checkout(pool, a, b).await {
        eprintln!("saving: {e}");
        return;
    }
    if let Err(e) = catalog.record_checkout(a, b) {
        eprintln!("updating catalog: {e}");
        return;
    }
    println!("recorded co-borrow {a} <-> {b}");
}

fn cmd_recommend(catalog: &Catalog, id: i32, depth: usize, limit: usize) {
    for (book, distance) in catalog.recommend(id, depth, limit) {
        println!("  distance {distance:.2}: {} ({})", book.title, book.isbn);
    }
}

fn cmd_path(catalog: &Catalog, from: i32, to: i32) {
    match catalog.shortest_path(from, to) {
        Some(path) => {
            let ids: Vec<i32> = path.iter().map(|book| book.id).collect();
            println!("{ids:?}");
        }
        None => println!("no path"),
    }
}

async fn cmd_stats(pool: &SqlitePool, catalog: &Catalog) {
    let (books, edges) = db::counts(pool).await.unwrap_or((0, 0));
    let stats = catalog.stats();
    println!(
        "sqlite: {books} books, {edges} edges | memory: titles={} isbns={} graph_nodes={} graph_edges={} avl_height={} hash_load={:.2}",
        stats.titles,
        stats.isbns,
        stats.graph_nodes,
        stats.graph_edges,
        stats.avl_height,
        stats.hash_load_factor,
    );
}

async fn print_tables(pool: &SqlitePool) {
    let (books, edges) = match db::counts(pool).await {
        Ok(c) => c,
        Err(e) => {
            eprintln!("reading tables: {e}");
            process::exit(1);
        }
    };
    println!("{}: {books} books, {edges} co-borrow edges", db::DB_FILE);
    for (id, isbn, title, author) in db::list_books(pool).await.unwrap_or_default() {
        println!("  {id:4}  {isbn}  {title}  {author}");
    }
    for (a, b) in db::list_checkouts(pool).await.unwrap_or_default() {
        println!("  edge {a} <-> {b}");
    }
}

/// Read up to `limit` valid rows from a CSV with `isbn,title,author` columns.
fn read_seed_csv(path: &str, limit: usize) -> LibrarianResult<Vec<(String, String, String)>> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(true)
        .from_path(path)
        .map_err(|e| LibrarianError::Csv(e.to_string()))?;
    let mut books = Vec::new();
    for result in reader.records() {
        if books.len() >= limit {
            break;
        }
        let record = result.map_err(|e| LibrarianError::Csv(e.to_string()))?;
        let (Some(isbn), Some(title), Some(author)) =
            (record.get(0), record.get(1), record.get(2))
        else {
            continue;
        };
        let isbn = normalise_isbn(isbn);
        let title = title.trim();
        let author = author.trim();
        if isbn.is_empty() || title.is_empty() {
            continue;
        }
        books.push((
            isbn,
            title.to_string(),
            if author.is_empty() {
                "Unknown".to_string()
            } else {
                author.to_string()
            },
        ));
    }
    Ok(books)
}

fn generate_seed_books(count: usize, seed: u64) -> Vec<(String, String, String)> {
    const ADJECTIVES: &[&str] = &[
        "Silent", "Hidden", "Golden", "Broken", "Distant", "Crimson", "Quiet", "Wandering",
        "Forgotten", "Burning", "Northern", "Southern", "Ancient", "Modern", "Secret",
        "Restless", "Gentle", "Savage", "Fading", "Bright", "Shadowed", "Endless", "Hollow",
        "Iron", "Velvet", "Stormy", "Winter", "Summer", "Autumn", "Crystal", "Lonely",
        "Midnight", "Scarlet", "Pale", "Wild", "Tender", "Fierce", "Curious", "Last", "First",
        "Drowned", "Luminous", "Fractured", "Woven", "Bitter", "Sweet", "Dusty", "Electric",
    ];
    const NOUNS: &[&str] = &[
        "Library", "Garden", "River", "Mountain", "Harbor", "Kingdom", "Compass", "Lantern",
        "Orchard", "Bridge", "Forest", "Island", "Archive", "Clockwork", "Gardenia", "Horizon",
        "Letter", "Map", "Mirror", "Ocean", "Passage", "Railway", "Orbit", "Station", "Tower",
        "Valley", "Voyage", "Window", "Winter", "Almanac", "Atlas", "Beacon", "Cabin", "Canopy",
        "Cathedral", "Chronicle", "Citadel", "Conservatory", "Cottage", "Courtyard", "Crossing",
        "Desert", "Envelope", "Fable", "Ferry", "Fountain", "Gallery", "Greenhouse",
    ];
    const FIRST_NAMES: &[&str] = &[
        "Ada", "Amelia", "Arthur", "Beatrice", "Caleb", "Clara", "Daniel", "Eleanor", "Elias",
        "Emma", "Felix", "Florence", "Gabriel", "Grace", "Hannah", "Henry", "Iris", "Isaac",
        "Jacob", "Josephine", "Julian", "Lena", "Leo", "Lydia", "Marcus", "Maya", "Nora",
        "Oliver", "Owen", "Phoebe", "Rosa", "Samuel", "Simon", "Sophia", "Theodore", "Vera",
        "Victor", "Willa", "Xavier", "Zoe",
    ];
    const LAST_NAMES: &[&str] = &[
        "Abbott", "Bennett", "Carter", "Dalton", "Ellis", "Foster", "Grant", "Hayes", "Ingram",
        "Jensen", "Keller", "Lawson", "Mercer", "Nolan", "Osborne", "Parker", "Quinn", "Reed",
        "Sawyer", "Turner", "Underwood", "Vance", "Walker", "Young", "Zimmerman", "Ashford",
        "Barlow", "Chambers", "Dawson", "Emerson", "Fairchild", "Galloway", "Hollis", "Ives",
        "Jennings", "Kingsley", "Langley", "Monroe", "Norris", "Prescott",
    ];

    let combos = ADJECTIVES.len() * NOUNS.len();
    let title_offset = (seed as usize).wrapping_mul(7919);
    let isbn_base = seed.wrapping_mul(1_000_003) % 10_000_000_000;

    (0..count)
        .map(|i| {
            let adj = ADJECTIVES[(i.wrapping_add(title_offset)) % ADJECTIVES.len()];
            let noun = NOUNS[((i / ADJECTIVES.len()).wrapping_add(title_offset)) % NOUNS.len()];
            let base_title = format!("The {adj} {noun}");
            let title = if i < combos {
                base_title
            } else {
                format!("{base_title} (Vol. {})", i / combos + 1)
            };

            let first = FIRST_NAMES[(i.wrapping_add(title_offset)) % FIRST_NAMES.len()];
            let last = LAST_NAMES[((i / FIRST_NAMES.len()).wrapping_add(title_offset))
                % LAST_NAMES.len()];
            let author = format!("{first} {last}");

            let isbn = format!("978{:010}", isbn_base.wrapping_add(i as u64) % 10_000_000_000);
            (isbn, title, author)
        })
        .collect()
}

async fn cmd_admin_create(pool: &SqlitePool, email: &str, name: &str, password: &str) {
    let email = email.trim().to_lowercase();
    if email.len() < 3 || !email.contains('@') || !email.contains('.') {
        eprintln!("valid email address is required");
        process::exit(1);
    }
    match auth::validate_password(password, &email, name, 4) {
        Ok(_) => {}
        Err(weak) => {
            eprintln!(
                "weak password ({}): {:?} suggestions={:?}",
                weak.reason, weak.strength.warning, weak.strength.suggestions
            );
            process::exit(1);
        }
    }
    let hash = match auth::hash_password(password) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("hashing password: {e}");
            process::exit(1);
        }
    };
    match auth_db::create_user(pool, &email, name, &hash, "admin", "approved").await {
        Ok(user) => println!(
            "created admin #{} <{}> ({})",
            user.id, user.email, user.display_name
        ),
        Err(e) => {
            eprintln!("creating admin: {e}");
            process::exit(1);
        }
    }
}

async fn cmd_admin_list(pool: &SqlitePool) {
    let (users, _) = auth_db::list_users(
        pool,
        &auth_db::UserFilter {
            role: Some("admin".into()),
            limit: 100,
            ..Default::default()
        },
    )
    .await
    .unwrap_or_default();
    let (staff, _) = auth_db::list_users(
        pool,
        &auth_db::UserFilter {
            role: Some("staff".into()),
            limit: 100,
            ..Default::default()
        },
    )
    .await
    .unwrap_or_default();
    for user in users.into_iter().chain(staff) {
        println!(
            "  {:3}  {:<8} {:<8} {} <{}>",
            user.id, user.role, user.status, user.email, user.display_name
        );
    }
}

async fn cmd_enrich(pool: &SqlitePool, path: &str) {
    let rows = match enrich::read_enriched_csv(path) {
        Ok(rows) => rows,
        Err(e) => {
            eprintln!("reading {path}: {e}");
            process::exit(1);
        }
    };
    match enrich::apply_enrichment(pool, &rows).await {
        Ok(report) => println!(
            "enriched {} books ({} unmatched, {} subject links); run `refresh` in the admin page or restart the server",
            report.matched, report.unmatched, report.subjects_written
        ),
        Err(e) => {
            eprintln!("enriching: {e}");
            process::exit(1);
        }
    }
}

async fn cmd_circulation_seed(pool: &SqlitePool, patrons: usize, books: usize, seed: u64) {
    match demo::seed_demo_circulation(pool, patrons, books, seed).await {
        Ok(report) => println!(
            "seeded demo circulation: {} patrons, {} copies across {} books, {} loans ({} returned, {} active, {} overdue), {} fines, {} holds, {} co-borrow edges; restart the server or press Refresh catalogue",
            report.patrons,
            report.copies,
            report.books_with_copies,
            report.loans,
            report.returned,
            report.active,
            report.overdue,
            report.fines,
            report.holds,
            report.edges,
        ),
        Err(e) => {
            eprintln!("seeding circulation: {e}");
            process::exit(1);
        }
    }
}

fn status() {
    println!("librarian DSA showcase — implementation status");
    println!();
    println!("  [DONE] 0. src/db.rs          SQLite schema + load/save");
    println!("  [DONE] 1. src/structs/trie.rs        insert / contains / prefixes");
    println!("  [DONE] 2. src/structs/hash_index.rs  hash / insert / get / remove");
    println!("  [DONE] 3. src/structs/avl.rs         insert / get / remove / range + rotations");
    println!("  [DONE] 4. src/structs/graph.rs       add_edge / neighbors / recommend / shortest_path");
    println!();
    println!("Wiring: src/lib.rs, src/catalog.rs, src/server/, src/cli.rs, src/main.rs");
    println!("Tests: cargo test   |   Benchmark: cargo run --release --bin bench");
}
