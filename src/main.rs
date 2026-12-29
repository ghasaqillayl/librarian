//! Command-line interface, parsed with clap.

use clap::{Parser, Subcommand};
use librarian::catalog::Catalog;
use librarian::db;
use librarian::normalise_isbn;
use sqlx::SqlitePool;
use std::{fs, process};

const CAPACITY: usize = 10_000;

#[derive(Parser)]
#[command(
    name = "librarian",
    version,
    about = "A small DSA showcase: library catalogue CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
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
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    match cli.command {
        Command::Status => status(),
        Command::Bench => println!("Run the benchmark with: cargo run --release --bin bench"),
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

fn status() {
    println!("librarian DSA showcase — implementation status");
    println!();
    println!("  [DONE] 0. src/db.rs          SQLite schema + load/save");
    println!("  [DONE] 1. src/trie.rs        insert / contains / prefixes");
    println!("  [DONE] 2. src/hash_index.rs  hash / insert / get / remove");
    println!("  [DONE] 3. src/avl.rs         insert / get / remove / range + rotations");
    println!("  [DONE] 4. src/graph.rs       add_edge / neighbors / recommend / shortest_path");
    println!();
    println!("Wiring: src/lib.rs, src/catalog.rs, src/main.rs, src/bin/bench.rs");
    println!("Tests: cargo test   |   Benchmark: cargo run --release --bin bench");
}
