//! Small hand-rolled CLI. No clap: parsing is not part of the showcase.

use librarian::db;
use rusqlite::Connection;
use std::{env, fs, process};

const CAPACITY: usize = 10_000;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        help();
        return;
    }

    match args[0].as_str() {
        "help" => help(),
        "status" => status(),
        "bench" => println!("Run the benchmark with: cargo run --release --bin bench"),
        "reset" => match fs::remove_file(db::DB_FILE) {
            Ok(()) => println!("removed {}", db::DB_FILE),
            Err(e) => println!("nothing to remove ({e})"),
        },
        "tables" => print_tables(&connection()),
        command => {
            let conn = connection();
            // SQLite holds the data; the four hand-written structures are
            // rebuilt from it so every command can use their fast lookups.
            let mut catalog = match db::load(&conn, CAPACITY) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("loading catalogue: {e}");
                    process::exit(1);
                }
            };

            match command {
                "add" => {
                    if !need(&args, 4, "add <isbn> <title> <author>") { return; }
                    let id = catalog.add_book(&args[1], &args[2], &args[3]);
                    saved(db::save_book(&conn, id, &args[1], &args[2], &args[3]));
                    println!("added book {id}: {} ({})", args[2], args[1]);
                }
                "get" => {
                    if !need(&args, 2, "get <isbn>") { return; }
                    match catalog.find_by_isbn(&args[1]) {
                        Some(book) => println!("{book:?}"),
                        None => println!("no book with ISBN {}", args[1]),
                    }
                }
                "title" => {
                    if !need(&args, 2, "title <exact title>") { return; }
                    let title = args[1..].join(" ");
                    match catalog.find_by_title(&title) {
                        Some(book) => println!("{book:?}"),
                        None => println!("no book titled '{title}'"),
                    }
                }
                "prefix" => {
                    if !need(&args, 2, "prefix <prefix>") { return; }
                    for title in catalog.autocomplete(&args[1], 10) {
                        println!("  {title}");
                    }
                }
                "range" => {
                    if !need(&args, 3, "range <lo> <hi>") { return; }
                    for (title, id) in catalog.by_title.range(&args[1], &args[2]) {
                        println!("  {id:4}  {title}");
                    }
                }
                "checkout" => {
                    if !need(&args, 3, "checkout <book-id> <book-id>") { return; }
                    let (a, b) = (parse(&args[1]), parse(&args[2]));
                    if catalog.book(a).is_none() || catalog.book(b).is_none() {
                        println!("both ids must be existing books");
                        return;
                    }
                    catalog.record_checkout(a, b);
                    saved(db::save_checkout(&conn, a, b));
                    println!("recorded co-borrow {a} <-> {b}");
                }
                "recommend" => {
                    if !need(&args, 2, "recommend <book-id> [depth] [limit]") { return; }
                    let seed = parse(&args[1]);
                    let depth = args.get(2).map(|s| parse(s)).unwrap_or(2);
                    let limit = args.get(3).map(|s| parse(s) as usize).unwrap_or(10);
                    for (book, distance) in catalog.recommend(seed, depth as usize, limit) {
                        println!("  hop {distance}: {} ({})", book.title, book.isbn);
                    }
                }
                "path" => {
                    if !need(&args, 3, "path <from-id> <to-id>") { return; }
                    let (a, b) = (parse(&args[1]), parse(&args[2]));
                    match catalog.graph.shortest_path(a, b) {
                        Some(path) => println!("{path:?}"),
                        None => println!("no path"),
                    }
                }
                "stats" => {
                    let (books, edges) = db::counts(&conn).unwrap_or((0, 0));
                    println!(
                        "sqlite: {books} books, {edges} edges | memory: titles={} isbns={} graph_nodes={} avl_height={}",
                        catalog.titles.len(),
                        catalog.by_isbn.len(),
                        catalog.graph.node_count(),
                        catalog.by_title.height(),
                    );
                }
                other => {
                    println!("unknown command: {other}");
                    help();
                }
            }
        }
    }
}

fn connection() -> Connection {
    db::open().unwrap_or_else(|e| {
        eprintln!("opening {}: {e}", db::DB_FILE);
        process::exit(1);
    })
}

fn saved(result: rusqlite::Result<()>) {
    if let Err(e) = result {
        eprintln!("saving: {e}");
        process::exit(1);
    }
}

fn print_tables(conn: &Connection) {
    let (books, edges) = match db::counts(conn) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("reading tables: {e}");
            process::exit(1);
        }
    };
    println!("{}: {books} books, {edges} co-borrow edges", db::DB_FILE);
    for (id, isbn, title, author) in db::list_books(conn).unwrap_or_default() {
        println!("  {id:4}  {isbn}  {title}  {author}");
    }
    for (a, b) in db::list_checkouts(conn).unwrap_or_default() {
        println!("  edge {a} <-> {b}");
    }
}

fn need(args: &[String], n: usize, usage: &str) -> bool {
    if args.len() < n {
        println!("usage: {usage}");
        false
    } else {
        true
    }
}

fn parse(s: &str) -> i32 {
    s.parse().unwrap_or_else(|_| {
        eprintln!("expected an integer, got '{s}'");
        std::process::exit(2);
    })
}

fn help() {
    println!("librarian DSA showcase — scaffold mode");
    println!();
    println!("Commands:");
    println!("  status                     show the implementation checklist");
    println!("  tables                     inspect SQLite directly (works now)");
    println!("  reset                      delete the SQLite file");
    println!("  add <isbn> <title>         insert into SQLite + all four structures");
    println!("  get <isbn>                 O(1) hash lookup");
    println!("  title <exact title>        O(log n) AVL lookup");
    println!("  prefix <prefix>            trie autocomplete");
    println!("  range <lo> <hi>            AVL range query");
    println!("  checkout <id> <id>         add a co-borrow edge");
    println!("  recommend <id> [depth] [limit]   BFS recommendations");
    println!("  path <from> <to>           BFS shortest path");
    println!("  stats                      persisted vs in-memory structure sizes");
    println!("  bench                      how to run the benchmark");
    println!();
    println!("Algorithm bodies are todo!() until you implement them. See README.md.");
}

fn status() {
    println!("librarian DSA showcase — implementation status");
    println!();
    println!("  [DONE] 0. src/db.rs          SQLite schema + load/save (boilerplate)");
    println!("  [TODO] 1. src/trie.rs        insert / contains / prefixes");
    println!("  [TODO] 2. src/hash_index.rs  hash / insert / get / remove");
    println!("  [TODO] 3. src/avl.rs         insert / get / remove / range + rotations");
    println!("  [TODO] 4. src/graph.rs       add_edge / neighbors / recommend / shortest_path");
    println!();
    println!("Wiring (already done): src/lib.rs, src/catalog.rs, src/main.rs, src/bin/bench.rs");
    println!("Tests: cargo test   |   Benchmark: cargo run --release --bin bench");
}
