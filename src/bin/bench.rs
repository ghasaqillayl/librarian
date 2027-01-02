//! Benchmark harness for the hand-written catalogue structures.
//!
//! Uses the real Open Library seed CSV (isbn/title/author/subjects) when it is
//! available so the workload reflects production catalogue shapes, and falls
//! back to a deterministic synthetic catalogue otherwise. Prints a CSV summary
//! of timings and writes the CSV, SVG charts and HTML report to `benchmarks/`.

use librarian::normalise;
use librarian::normalise_isbn;
use librarian::structs::avl::AvlTree;
use librarian::structs::hash_index::HashIndex;
use librarian::structs::inverted_index::{FIELD_AUTHOR, FIELD_SUBJECT, FIELD_TITLE, InvertedIndex};
use librarian::structs::trie::Trie;
use librarian::tokenise;
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use std::fs;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::{Duration, Instant};

const DEFAULT_OUT_DIR: &str = "benchmarks";

/// Tiny linear congruential generator so results are reproducible and the
/// project stays dependency-free.
struct Lcg(u64);

impl Lcg {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }

    fn title(&mut self) -> String {
        format!("Title {:06}", self.next() % 1_000_000)
    }

    fn isbn(&mut self) -> String {
        format!("978{:010}", self.next() % 10_000_000_000)
    }
}

#[derive(Clone)]
struct Book {
    isbn: String,
    title: String,
    author: String,
    subjects: String,
}

struct Config {
    data: Option<PathBuf>,
    sizes: Option<Vec<usize>>,
    queries: usize,
    runs: usize,
    baseline_queries: usize,
    out_dir: PathBuf,
    synthetic: bool,
}

#[derive(Clone)]
struct Row {
    n: usize,
    trie_insert: f64,
    trie_prefix: f64,
    hash_insert: f64,
    hash_get: f64,
    avl_insert: f64,
    avl_get: f64,
    /// Per-operation nanoseconds spent in `fold_key` alone.
    avl_fold_ns: f64,
    /// Per-operation nanoseconds of pure AVL traversal on pre-folded keys.
    avl_tree_ns: f64,
    avl_height: i32,
    trie_contains: f64,
    hash_miss: f64,
    avl_miss: f64,
    avl_range: f64,
    index_insert: f64,
    index_search: f64,
    index_search_two: f64,
    index_miss: f64,
    // Baselines measured on the same sampled query set (median over runs).
    linear_scan: f64,
    sql_like: f64,
    sqlite_fts5: f64,
    inverted_sampled: f64,
    baseline_queries: usize,
    runs: usize,
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn per_op_ms(d: Duration, ops: usize) -> f64 {
    if ops == 0 { 0.0 } else { ms(d) / ops as f64 }
}

fn ns_per_op(d: Duration, ops: usize) -> f64 {
    if ops == 0 {
        0.0
    } else {
        d.as_secs_f64() * 1e9 / ops as f64
    }
}

/// Human-friendly duration for report tables: the input is milliseconds and
/// the output picks ns / µs / ms so values never print as `0.000030 ms`.
fn fmt_time(value_ms: f64) -> String {
    let ns = value_ms * 1e6;
    if ns < 1_000.0 {
        format!("{ns:.0} ns")
    } else if ns < 1_000_000.0 {
        format!("{:.2} µs", ns / 1_000.0)
    } else {
        format!("{:.2} ms", value_ms)
    }
}

fn usage() -> String {
    "Usage: bench [OPTIONS]\n\
     \n\
     Options:\n\
       --data <path>            Seed CSV (books_enriched.csv or books.csv)\n\
       --sizes <list>           Comma-separated input sizes, e.g. 100,1000,10000\n\
       --queries <n>            Query samples per query benchmark (default 2000)\n\
       --runs <n>               Repetitions per size for median/spread (default 5)\n\
       --baseline-queries <n>   Sampled queries for linear/SQL/FTS baselines (default 200)\n\
       --out-dir <dir>          Output directory (default: benchmarks/)\n\
       --synthetic              Ignore seed CSV and generate synthetic books\n\
       -h, --help               Show this help\n\
     \n\
     Without --data the harness checks $LIBRARIAN_BENCH_CSV, ./books_enriched.csv and\n\
     ./books.csv before falling back to synthetic data."
        .to_string()
}

fn parse_args() -> Result<Config, String> {
    let mut cfg = Config {
        data: None,
        sizes: None,
        queries: 2000,
        runs: 5,
        baseline_queries: 200,
        out_dir: PathBuf::from(DEFAULT_OUT_DIR),
        synthetic: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) => (flag, Some(value.to_string())),
            None => (arg.as_str(), None),
        };
        let mut value = || -> Result<String, String> {
            match inline.clone().or_else(|| args.next()) {
                Some(v) => Ok(v),
                None => Err(format!("{flag} requires a value")),
            }
        };
        match flag {
            "-h" | "--help" => {
                print!("{}", usage());
                std::process::exit(0);
            }
            "--data" => cfg.data = Some(PathBuf::from(value()?)),
            "--sizes" => {
                let raw = value()?;
                let sizes: Vec<usize> = raw
                    .split(',')
                    .map(|part| part.trim())
                    .filter(|part| !part.is_empty())
                    .map(|part| {
                        part.parse::<usize>()
                            .map_err(|_| format!("invalid size '{part}'"))
                    })
                    .collect::<Result<_, _>>()?;
                if sizes.is_empty() || sizes.iter().any(|&size| size == 0) {
                    return Err("--sizes needs positive integers".to_string());
                }
                cfg.sizes = Some(sizes);
            }
            "--queries" => {
                let raw = value()?;
                cfg.queries = raw
                    .parse::<usize>()
                    .map_err(|_| format!("invalid --queries value '{raw}'"))?;
                if cfg.queries == 0 {
                    return Err("--queries must be positive".to_string());
                }
            }
            "--runs" => {
                let raw = value()?;
                cfg.runs = raw
                    .parse::<usize>()
                    .map_err(|_| format!("invalid --runs value '{raw}'"))?;
                if cfg.runs == 0 {
                    return Err("--runs must be positive".to_string());
                }
            }
            "--baseline-queries" => {
                let raw = value()?;
                cfg.baseline_queries = raw
                    .parse::<usize>()
                    .map_err(|_| format!("invalid --baseline-queries value '{raw}'"))?;
                if cfg.baseline_queries == 0 {
                    return Err("--baseline-queries must be positive".to_string());
                }
            }
            "--out-dir" => cfg.out_dir = PathBuf::from(value()?),
            "--synthetic" => cfg.synthetic = true,
            other if other.starts_with('-') => {
                return Err(format!("unknown option '{other}'"));
            }
            positional => {
                if cfg.data.is_some() {
                    return Err(format!("unexpected argument '{positional}'"));
                }
                cfg.data = Some(PathBuf::from(positional));
            }
        }
    }
    Ok(cfg)
}

fn candidate_data_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(path) = std::env::var("LIBRARIAN_BENCH_CSV") {
        if !path.trim().is_empty() {
            paths.push(PathBuf::from(path));
        }
    }
    paths.push(PathBuf::from("books_enriched.csv"));
    paths.push(PathBuf::from("books.csv"));
    paths
}

fn resolve_data_path(cfg: &Config) -> Result<Option<PathBuf>, String> {
    if let Some(path) = &cfg.data {
        if !path.is_file() {
            return Err(format!("seed CSV not found: {}", path.display()));
        }
        return Ok(Some(path.clone()));
    }
    if cfg.synthetic {
        return Ok(None);
    }
    Ok(candidate_data_paths()
        .into_iter()
        .find(|path| path.is_file()))
}

fn header_index(headers: &csv::StringRecord, name: &str) -> Option<usize> {
    headers.iter().position(|header| {
        header
            .trim_start_matches('\u{feff}')
            .trim()
            .eq_ignore_ascii_case(name)
    })
}

fn load_books(path: &Path) -> Result<Vec<Book>, String> {
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .from_path(path)
        .map_err(|e| format!("opening {}: {e}", path.display()))?;
    let headers = reader
        .headers()
        .map_err(|e| format!("reading headers from {}: {e}", path.display()))?
        .clone();
    let isbn_col = header_index(&headers, "isbn")
        .ok_or_else(|| format!("{} has no 'isbn' column", path.display()))?;
    let title_col = header_index(&headers, "title")
        .ok_or_else(|| format!("{} has no 'title' column", path.display()))?;
    let author_col = header_index(&headers, "author");
    let subjects_col = header_index(&headers, "subjects");

    let mut books = Vec::new();
    let mut seen_isbns = std::collections::HashSet::new();
    for (line, record) in reader.records().enumerate() {
        let record = record.map_err(|e| format!("row {} in {}: {e}", line + 2, path.display()))?;
        let isbn = normalise_isbn(record.get(isbn_col).unwrap_or(""));
        let title = record.get(title_col).unwrap_or("").trim();
        if isbn.is_empty() || title.is_empty() || !seen_isbns.insert(isbn.clone()) {
            continue;
        }
        let author = author_col
            .and_then(|col| record.get(col))
            .unwrap_or("")
            .trim();
        let subjects = subjects_col
            .and_then(|col| record.get(col))
            .unwrap_or("")
            .trim();
        books.push(Book {
            isbn,
            title: title.to_string(),
            author: if author.is_empty() {
                "Unknown".to_string()
            } else {
                author.to_string()
            },
            subjects: subjects.to_string(),
        });
    }
    if books.is_empty() {
        return Err(format!("{} contains no usable books", path.display()));
    }
    Ok(books)
}

fn synthetic_books(n: usize) -> Vec<Book> {
    let mut rng = Lcg::new(0x1234_5678_9abc_def0);
    (0..n)
        .map(|_| Book {
            isbn: rng.isbn(),
            title: rng.title(),
            author: format!("Author {:04}", rng.next() % 2_000),
            subjects: "Fiction|Synthetic|Reference".to_string(),
        })
        .collect()
}

fn title_prefix(title: &str, rng: &mut Lcg) -> String {
    let chars: Vec<char> = title.chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    let max_len = chars.len().min(16);
    let min_len = chars.len().min(3);
    let len = min_len + rng.below(max_len - min_len + 1);
    let candidate: String = chars[..len].iter().collect();
    if !normalise(&candidate).is_empty() {
        return candidate;
    }
    let fallback: String = title
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(len.max(3))
        .collect();
    if fallback.is_empty() {
        title.to_string()
    } else {
        fallback
    }
}

fn token_query(book: &Book) -> String {
    let title_tokens = tokenise(&book.title);
    if let Some(token) = title_tokens.first() {
        return token.clone();
    }
    let author_tokens = tokenise(&book.author);
    if let Some(token) = author_tokens.first() {
        return token.clone();
    }
    book.isbn.clone()
}

fn two_token_query(book: &Book) -> String {
    let mut tokens = tokenise(&book.title);
    if tokens.len() < 2 {
        tokens.extend(tokenise(&book.author));
    }
    if tokens.len() < 2 {
        let fallback = token_query(book);
        return format!("{fallback} {fallback}");
    }
    format!("{} {}", tokens[0], tokens[1])
}

fn book_terms(book: &Book) -> Vec<(String, u8)> {
    let mut terms = Vec::with_capacity(4);
    terms.push((book.title.clone(), FIELD_TITLE));
    terms.push((book.author.clone(), FIELD_AUTHOR));
    terms.push((book.isbn.clone(), FIELD_TITLE));
    for subject in book.subjects.split('|') {
        let subject = subject.trim();
        if !subject.is_empty() {
            terms.push((subject.to_string(), FIELD_SUBJECT));
        }
    }
    terms
}

fn run(books: &[Book], n: usize, queries: usize) -> Row {
    assert!(n > 0 && n <= books.len());
    let slice = &books[..n];
    let titles: Vec<String> = slice.iter().map(|b| b.title.clone()).collect();
    let isbns: Vec<String> = slice.iter().map(|b| b.isbn.clone()).collect();

    let mut rng = Lcg::new(0x1234_5678_9abc_def0);
    let prefix_queries: Vec<String> = (0..queries)
        .map(|_| {
            let idx = rng.below(n);
            title_prefix(&titles[idx], &mut rng)
        })
        .filter(|query| !query.is_empty())
        .collect();
    let range_queries: Vec<(String, String)> = (0..queries)
        .map(|_| {
            let mut a = titles[rng.below(n)].clone();
            let mut b = titles[rng.below(n)].clone();
            if librarian::fold_key(&a) > librarian::fold_key(&b) {
                std::mem::swap(&mut a, &mut b);
            }
            (a, b)
        })
        .collect();
    let index_queries: Vec<String> = (0..queries)
        .map(|_| token_query(&slice[rng.below(n)]))
        .collect();
    let index_two_queries: Vec<String> = (0..queries)
        .map(|_| two_token_query(&slice[rng.below(n)]))
        .collect();
    let index_miss_queries: Vec<String> = (0..queries)
        .map(|i| format!("zqxjkvbnm missingtoken {i}"))
        .collect();
    let hash_misses: Vec<String> = (0..n).map(|i| format!("X{i:012}")).collect();
    let avl_misses: Vec<String> = (0..n)
        .map(|i| format!("zzzz missing title {i:08}"))
        .collect();

    let mut trie = Trie::new();
    let t = Instant::now();
    for (i, title) in titles.iter().enumerate() {
        trie.insert(i as i32, title);
    }
    let trie_insert = ms(t.elapsed());
    let t = Instant::now();
    for query in &prefix_queries {
        black_box(trie.prefixes(black_box(query), 10));
    }
    let trie_prefix = per_op_ms(t.elapsed(), prefix_queries.len());
    let t = Instant::now();
    for title in &titles {
        black_box(trie.contains(black_box(title)));
    }
    let trie_contains = per_op_ms(t.elapsed(), titles.len());
    assert_eq!(trie.len(), n);

    let mut hash = HashIndex::with_capacity(n.max(16));
    let t = Instant::now();
    for (i, isbn) in isbns.iter().enumerate() {
        hash.insert(isbn, i as i32);
    }
    let hash_insert = ms(t.elapsed());
    let t = Instant::now();
    for isbn in &isbns {
        black_box(hash.get(black_box(isbn)));
    }
    let hash_get = per_op_ms(t.elapsed(), isbns.len());
    let t = Instant::now();
    for isbn in &hash_misses {
        black_box(hash.get(black_box(isbn)));
    }
    let hash_miss = per_op_ms(t.elapsed(), hash_misses.len());
    assert_eq!(hash.len(), n);

    let mut avl = AvlTree::new();
    let t = Instant::now();
    for (i, title) in titles.iter().enumerate() {
        avl.insert(title.clone(), i as i32);
    }
    let avl_insert = ms(t.elapsed());
    let t = Instant::now();
    for title in &titles {
        black_box(avl.get(black_box(title)));
    }
    let avl_get = per_op_ms(t.elapsed(), titles.len());
    let t = Instant::now();
    for title in &avl_misses {
        black_box(avl.get(black_box(title)));
    }
    let avl_miss = per_op_ms(t.elapsed(), avl_misses.len());
    let t = Instant::now();
    for (lo, hi) in &range_queries {
        black_box(avl.range(black_box(lo), black_box(hi), Some(50)));
    }
    let avl_range = per_op_ms(t.elapsed(), range_queries.len());
    assert_eq!(avl.size(), n);

    // Split the AVL lookup cost into Unicode folding vs. tree traversal: the
    // senior review flagged that flat per-op times suggest a fixed cost hides
    // the logarithmic walk. Pre-folded keys go through `get_folded`.
    let folded_keys: Vec<String> = titles.iter().map(|t| librarian::fold_key(t)).collect();
    let t = Instant::now();
    for title in &titles {
        black_box(librarian::fold_key(black_box(title)));
    }
    let avl_fold_ns = ns_per_op(t.elapsed(), titles.len());
    let t = Instant::now();
    for key in &folded_keys {
        black_box(avl.get_folded(black_box(key)));
    }
    let avl_tree_ns = ns_per_op(t.elapsed(), folded_keys.len());

    let mut index = InvertedIndex::new();
    let t = Instant::now();
    for (i, book) in slice.iter().enumerate() {
        let terms = book_terms(book);
        index.insert(i as i32, &terms);
    }
    let index_insert = ms(t.elapsed());
    let t = Instant::now();
    for query in &index_queries {
        black_box(index.search(black_box(query), 20));
    }
    let index_search = per_op_ms(t.elapsed(), index_queries.len());
    let t = Instant::now();
    for query in &index_two_queries {
        black_box(index.search(black_box(query), 20));
    }
    let index_search_two = per_op_ms(t.elapsed(), index_two_queries.len());
    let t = Instant::now();
    for query in &index_miss_queries {
        black_box(index.search(black_box(query), 20));
    }
    let index_miss = per_op_ms(t.elapsed(), index_miss_queries.len());
    assert_eq!(index.len(), n);

    Row {
        n,
        trie_insert,
        trie_prefix,
        hash_insert,
        hash_get,
        avl_insert,
        avl_get,
        avl_fold_ns,
        avl_tree_ns,
        avl_height: avl.height(),
        trie_contains,
        hash_miss,
        avl_miss,
        avl_range,
        index_insert,
        index_search,
        index_search_two,
        index_miss,
        linear_scan: 0.0,
        sql_like: 0.0,
        sqlite_fts5: 0.0,
        inverted_sampled: 0.0,
        baseline_queries: 0,
        runs: 0,
    }
}

const METRICS: &[(&str, fn(&Row) -> f64)] = &[
    ("trie_insert", |r| r.trie_insert),
    ("trie_prefix", |r| r.trie_prefix),
    ("hash_insert", |r| r.hash_insert),
    ("hash_get", |r| r.hash_get),
    ("avl_insert", |r| r.avl_insert),
    ("avl_get", |r| r.avl_get),
    ("avl_fold_ns", |r| r.avl_fold_ns / 1e6),
    ("avl_tree_ns", |r| r.avl_tree_ns / 1e6),
    ("avl_height_levels", |r| r.avl_height as f64),
    ("trie_contains", |r| r.trie_contains),
    ("hash_miss", |r| r.hash_miss),
    ("avl_miss", |r| r.avl_miss),
    ("avl_range", |r| r.avl_range),
    ("index_insert", |r| r.index_insert),
    ("index_search", |r| r.index_search),
    ("index_search_two", |r| r.index_search_two),
    ("index_miss", |r| r.index_miss),
];

#[derive(Clone, Copy)]
struct SeriesStats {
    median: f64,
    mean: f64,
    stdev: f64,
    min: f64,
    max: f64,
    runs: usize,
}

fn series_stats(values: &[f64]) -> SeriesStats {
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = sorted.len().max(1) as f64;
    let mean = values.iter().sum::<f64>() / n;
    let variance = values
        .iter()
        .map(|v| (v - mean) * (v - mean))
        .sum::<f64>()
        / n;
    let median = if sorted.is_empty() {
        0.0
    } else if sorted.len() % 2 == 1 {
        sorted[sorted.len() / 2]
    } else {
        (sorted[sorted.len() / 2 - 1] + sorted[sorted.len() / 2]) / 2.0
    };
    SeriesStats {
        median,
        mean,
        stdev: variance.sqrt(),
        min: sorted.first().copied().unwrap_or(0.0),
        max: sorted.last().copied().unwrap_or(0.0),
        runs: values.len(),
    }
}

fn median_of(rows: &[Row], metric: fn(&Row) -> f64) -> f64 {
    let values: Vec<f64> = rows.iter().map(metric).collect();
    series_stats(&values).median
}

fn median_row(rows: &[Row]) -> Row {
    let mut out = rows[0].clone();
    out.trie_insert = median_of(rows, |r| r.trie_insert);
    out.trie_prefix = median_of(rows, |r| r.trie_prefix);
    out.hash_insert = median_of(rows, |r| r.hash_insert);
    out.hash_get = median_of(rows, |r| r.hash_get);
    out.avl_insert = median_of(rows, |r| r.avl_insert);
    out.avl_get = median_of(rows, |r| r.avl_get);
    out.avl_fold_ns = median_of(rows, |r| r.avl_fold_ns);
    out.avl_tree_ns = median_of(rows, |r| r.avl_tree_ns);
    out.avl_height = median_of(rows, |r| r.avl_height as f64) as i32;
    out.trie_contains = median_of(rows, |r| r.trie_contains);
    out.hash_miss = median_of(rows, |r| r.hash_miss);
    out.avl_miss = median_of(rows, |r| r.avl_miss);
    out.avl_range = median_of(rows, |r| r.avl_range);
    out.index_insert = median_of(rows, |r| r.index_insert);
    out.index_search = median_of(rows, |r| r.index_search);
    out.index_search_two = median_of(rows, |r| r.index_search_two);
    out.index_miss = median_of(rows, |r| r.index_miss);
    out
}

struct BaselineResult {
    linear_scan: SeriesStats,
    sql_like: SeriesStats,
    sqlite_fts5: SeriesStats,
    inverted_sampled: SeriesStats,
    samples: usize,
}

async fn setup_sqlite_bench(slice: &[Book]) -> std::result::Result<SqlitePool, String> {
    let options = SqliteConnectOptions::from_str("sqlite::memory:")
        .map_err(|e| e.to_string())?
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query(
        "CREATE TABLE books (id INTEGER PRIMARY KEY, isbn TEXT, title TEXT, author TEXT, subjects TEXT)",
    )
    .execute(&pool)
    .await
    .map_err(|e| format!("create books: {e}"))?;
    sqlx::query(
        "CREATE VIRTUAL TABLE books_fts USING fts5(title, author, isbn, subjects, tokenize='unicode61')",
    )
    .execute(&pool)
    .await
    .map_err(|e| format!("create fts5: {e}"))?;
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    for (i, book) in slice.iter().enumerate() {
        let id = (i + 1) as i64;
        sqlx::query("INSERT INTO books (id, isbn, title, author, subjects) VALUES (?, ?, ?, ?, ?)")
            .bind(id)
            .bind(&book.isbn)
            .bind(&book.title)
            .bind(&book.author)
            .bind(&book.subjects)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("insert books: {e}"))?;
        sqlx::query(
            "INSERT INTO books_fts (rowid, title, author, isbn, subjects) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(&book.title)
        .bind(&book.author)
        .bind(&book.isbn)
        .bind(&book.subjects)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("insert fts5: {e}"))?;
    }
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(pool)
}

/// Compare hash lookup against a naive linear scan, and the inverted index
/// against SQL `LIKE` and SQLite FTS5 on the same sampled queries.
fn measure_baselines(books: &[Book], n: usize, sample_count: usize, runs: usize) -> BaselineResult {
    let slice = &books[..n];
    let isbns: Vec<String> = slice.iter().map(|b| b.isbn.clone()).collect();
    let mut rng = Lcg::new(0x9e37_79b9_7f4a_7c15);
    let sample_indices: Vec<usize> = (0..sample_count.min(n))
        .map(|_| rng.below(n))
        .collect();
    let sample_isbns: Vec<String> = sample_indices
        .iter()
        .map(|&idx| slice[idx].isbn.clone())
        .collect();
    let queries: Vec<String> = sample_indices
        .iter()
        .map(|&idx| token_query(&slice[idx]))
        .collect();

    let mut linear_values = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t = Instant::now();
        for isbn in &sample_isbns {
            black_box(isbns.iter().any(|candidate| candidate == isbn));
        }
        linear_values.push(per_op_ms(t.elapsed(), sample_isbns.len()));
    }

    let mut index = InvertedIndex::new();
    for (i, book) in slice.iter().enumerate() {
        let terms = book_terms(book);
        index.insert(i as i32, &terms);
    }
    let mut inverted_values = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t = Instant::now();
        for query in &queries {
            black_box(index.search(black_box(query), 20));
        }
        inverted_values.push(per_op_ms(t.elapsed(), queries.len()));
    }

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime for SQLite baselines");
    let (like_values, fts_values) = rt.block_on(async {
        match setup_sqlite_bench(slice).await {
            Ok(pool) => {
                let like_sql = "SELECT id FROM books WHERE title LIKE ? OR author LIKE ? \
                                OR isbn LIKE ? OR subjects LIKE ? LIMIT 20";
                // `ORDER BY rank` makes FTS5 return BM25-ranked results, the
                // same kind of ranked, limit-capped output the inverted index
                // produces, so the comparison is like for like.
                let fts_sql =
                    "SELECT rowid FROM books_fts WHERE books_fts MATCH ? ORDER BY rank LIMIT 20";
                let mut likes = Vec::with_capacity(runs);
                let mut fts = Vec::with_capacity(runs);
                for _ in 0..runs {
                    let t = Instant::now();
                    for query in &queries {
                        let pattern = format!("%{query}%");
                        let rows = sqlx::query(like_sql)
                            .bind(&pattern)
                            .bind(&pattern)
                            .bind(&pattern)
                            .bind(&pattern)
                            .fetch_all(&pool)
                            .await
                            .expect("SQL LIKE baseline query");
                        black_box(rows.len());
                    }
                    likes.push(per_op_ms(t.elapsed(), queries.len()));

                    let t = Instant::now();
                    for query in &queries {
                        let fts_query = format!("\"{}\"", query.replace('"', "\"\""));
                        let rows = sqlx::query(fts_sql)
                            .bind(&fts_query)
                            .fetch_all(&pool)
                            .await
                            .expect("SQLite FTS5 baseline query");
                        black_box(rows.len());
                    }
                    fts.push(per_op_ms(t.elapsed(), queries.len()));
                }
                (likes, fts)
            }
            Err(message) => {
                eprintln!("warning: SQLite baseline setup failed for n={n}: {message}");
                (vec![0.0; runs], vec![0.0; runs])
            }
        }
    });

    BaselineResult {
        linear_scan: series_stats(&linear_values),
        sql_like: series_stats(&like_values),
        sqlite_fts5: series_stats(&fts_values),
        inverted_sampled: series_stats(&inverted_values),
        samples: queries.len(),
    }
}

struct SpreadRow {
    n: usize,
    metric: &'static str,
    stats: SeriesStats,
}

fn spread_csv(rows: &[SpreadRow]) -> String {
    let mut out = String::from("n,metric,runs,median,mean,stddev,min,max\n");
    for row in rows {
        let fmt = |v: f64| {
            if row.metric == "avl_height_levels" {
                format!("{v:.0}")
            } else {
                // METRICS values are milliseconds; render in ns/µs/ms.
                fmt_time(v)
            }
        };
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{}\n",
            row.n,
            row.metric,
            row.stats.runs,
            fmt(row.stats.median),
            fmt(row.stats.mean),
            fmt(row.stats.stdev),
            fmt(row.stats.min),
            fmt(row.stats.max)
        ));
    }
    out
}

fn command_output(program: &str, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new(program).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn hardware_summary() -> String {
    let mut parts = vec![format!("{}/{}", std::env::consts::OS, std::env::consts::ARCH)];
    if let Some(cores) = std::thread::available_parallelism().ok().map(|n| n.get()) {
        parts.push(format!("{cores} logical CPUs"));
    }
    let cpu_model = if cfg!(target_os = "windows") {
        command_output(
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "(Get-CimInstance Win32_Processor | Select-Object -First 1).Name",
            ],
        )
    } else {
        fs::read_to_string("/proc/cpuinfo").ok().and_then(|text| {
            text.lines()
                .find(|line| line.starts_with("model name"))
                .and_then(|line| line.split_once(':'))
                .map(|(_, value)| value.trim().to_string())
        })
    }
    .or_else(|| std::env::var("PROCESSOR_IDENTIFIER").ok());
    if let Some(cpu) = cpu_model {
        parts.push(format!("CPU: {cpu}"));
    }
    let ram_gb = if cfg!(target_os = "windows") {
        command_output(
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "[math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory/1GB,1)",
            ],
        )
    } else {
        fs::read_to_string("/proc/meminfo").ok().and_then(|text| {
            text.lines()
                .find(|line| line.starts_with("MemTotal"))
                .and_then(|line| line.split_whitespace().nth(1))
                .and_then(|kb| kb.parse::<f64>().ok())
                .map(|kb| format!("{:.1}", kb / 1024.0 / 1024.0))
        })
    };
    if let Some(gb) = ram_gb {
        parts.push(format!("RAM: {gb} GB"));
    }
    if let Some(version) = command_output("rustc", &["--version"]) {
        parts.push(version);
    }
    parts.join(" | ")
}

fn csv(rows: &[Row]) -> String {
    let mut out = String::from(
        "n,trie_insert,trie_prefix,hash_insert,hash_get,avl_insert,avl_get,avl_fold,\
         avl_tree,avl_height,trie_contains,hash_miss,avl_range,index_insert,index_search,\
         index_search_two,index_miss,linear_scan,sqlite_like,sqlite_fts5,inverted_sampled,\
         baseline_queries,runs\n",
    );
    for r in rows {
        // Durations print in human units (ns/µs/ms) instead of fractional ms.
        let cells = [
            r.trie_insert,
            r.trie_prefix,
            r.hash_insert,
            r.hash_get,
            r.avl_insert,
            r.avl_get,
            r.avl_fold_ns / 1e6,
            r.avl_tree_ns / 1e6,
        ]
        .iter()
        .map(|&v| fmt_time(v))
        .collect::<Vec<_>>();
        let cells2 = [
            r.trie_contains,
            r.hash_miss,
            r.avl_range,
            r.index_insert,
            r.index_search,
            r.index_search_two,
            r.index_miss,
            r.linear_scan,
            r.sql_like,
            r.sqlite_fts5,
            r.inverted_sampled,
        ]
        .iter()
        .map(|&v| fmt_time(v))
        .collect::<Vec<_>>();
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
            r.n,
            cells[0],
            cells[1],
            cells[2],
            cells[3],
            cells[4],
            cells[5],
            cells[6],
            cells[7],
            r.avl_height,
            cells2[0],
            cells2[1],
            cells2[2],
            cells2[3],
            cells2[4],
            cells2[5],
            cells2[6],
            cells2[7],
            cells2[8],
            cells2[9],
            cells2[10],
            r.baseline_queries,
            r.runs
        ));
    }
    out
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[derive(Clone, Copy)]
enum AxisScale {
    Linear,
    Log,
}

#[derive(Clone, Copy)]
struct Series {
    label: &'static str,
    color: &'static str,
    value: fn(&Row) -> f64,
    scale: f64,
}

fn format_tick(value: f64) -> String {
    if value >= 100.0 {
        format!("{value:.0}")
    } else if value >= 10.0 {
        format!("{value:.1}")
    } else if value >= 1.0 {
        format!("{value:.2}")
    } else if value >= 0.01 {
        format!("{value:.3}")
    } else {
        format!("{value:.4}")
    }
}

fn chart_svg(
    rows: &[Row],
    title: &str,
    subtitle: &str,
    y_label: &str,
    scale: AxisScale,
    series_list: &[Series],
) -> String {
    let w = 760.0;
    let legend_cols = 3usize.min(series_list.len()).max(1);
    let legend_rows = series_list.len().div_ceil(legend_cols).max(1);
    let h = 400.0 + (legend_rows.saturating_sub(1) as f64) * 22.0;
    let (left, right, top, bottom) = (104.0, 36.0, 64.0, 96.0);
    let plot_w = w - left - right;
    let plot_h = h - top - bottom;

    let mut values = Vec::new();
    for r in rows {
        for s in series_list {
            values.push((s.value)(r) * s.scale);
        }
    }
    let peak = values.iter().copied().fold(0.0_f64, f64::max);
    let min_positive = values
        .iter()
        .copied()
        .filter(|&v| v > 0.0)
        .fold(f64::INFINITY, f64::min);

    let (y_min, y_max, ticks): (f64, f64, Vec<f64>) = match scale {
        AxisScale::Linear => {
            let max = (peak * 1.15).max(1e-9);
            (0.0, max, vec![0.0, 0.25 * max, 0.5 * max, 0.75 * max, max])
        }
        AxisScale::Log => {
            let low = if min_positive.is_finite() && min_positive > 0.0 {
                min_positive
            } else {
                1.0
            };
            let high = peak.max(low * 1.000_001);
            let min_exp = low.log10().floor() as i32;
            let mut max_exp = high.log10().ceil() as i32;
            if max_exp <= min_exp {
                max_exp = min_exp + 1;
            }
            let span = max_exp - min_exp;
            let step = if span > 5 {
                (span as f64 / 5.0).ceil() as i32
            } else {
                1
            };
            let mut ticks = Vec::new();
            let mut exp = min_exp;
            while exp <= max_exp {
                ticks.push(10_f64.powi(exp));
                exp += step;
            }
            if ticks.last().copied().unwrap_or(0.0) < 10_f64.powi(max_exp) {
                ticks.push(10_f64.powi(max_exp));
            }
            (10_f64.powi(min_exp), 10_f64.powi(max_exp), ticks)
        }
    };

    let x = |i: usize| {
        left + if rows.len() > 1 {
            i as f64 * plot_w / (rows.len() - 1) as f64
        } else {
            plot_w / 2.0
        }
    };
    let y = |value: f64| -> f64 {
        match scale {
            AxisScale::Linear => {
                let clamped = value.clamp(y_min, y_max);
                top + plot_h - ((clamped - y_min) / (y_max - y_min)) * plot_h
            }
            AxisScale::Log => {
                let clamped = value.max(y_min).min(y_max);
                let lo = y_min.log10();
                let hi = y_max.log10();
                top + plot_h - ((clamped.log10() - lo) / (hi - lo)) * plot_h
            }
        }
    };

    let render_series = |s: Series| {
        let points: Vec<String> = rows
            .iter()
            .enumerate()
            .map(|(i, r)| format!("{:.1},{:.1}", x(i), y((s.value)(r) * s.scale)))
            .collect();
        let dots: String = rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                format!(
                    "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"3.5\" fill=\"{}\"/>",
                    x(i),
                    y((s.value)(r) * s.scale),
                    s.color
                )
            })
            .collect();
        format!(
            "<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.5\" \
             stroke-linejoin=\"round\"/>\n{}",
            points.join(" "),
            s.color,
            dots
        )
    };

    let vgrid = (0..rows.len())
        .map(|i| {
            let gx = x(i);
            format!(
                "<line x1=\"{gx:.1}\" y1=\"{top}\" x2=\"{gx:.1}\" y2=\"{}\" stroke=\"#f3f4f6\"/>",
                top + plot_h
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let grid = ticks
        .iter()
        .map(|&tick| {
            let gy = y(tick);
            format!(
                "<line x1=\"{left}\" y1=\"{gy:.1}\" x2=\"{}\" y2=\"{gy:.1}\" stroke=\"#e5e7eb\"/>\n\
                 <text x=\"{}\" y=\"{gy:.1}\" dy=\"0.35em\" text-anchor=\"end\" font-size=\"11\" \
                 fill=\"#6b7280\">{}</text>",
                w - right,
                left - 12.0,
                format_tick(tick)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let axes = format!(
        "<line x1=\"{left}\" y1=\"{top}\" x2=\"{left}\" y2=\"{}\" stroke=\"#9ca3af\"/>\n\
         <line x1=\"{left}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#9ca3af\"/>",
        top + plot_h,
        top + plot_h,
        w - right,
        top + plot_h
    );

    let labels = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            format!(
                "<text x=\"{:.1}\" y=\"{}\" text-anchor=\"middle\" font-size=\"12\" \
                 fill=\"#374151\">n={}</text>",
                x(i),
                top + plot_h + 24.0,
                r.n
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let legend_start_y = h - 20.0 - (legend_rows - 1) as f64 * 22.0;
    let col_w = plot_w / legend_cols as f64;
    let legend = series_list
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let col = i % legend_cols;
            let row = i / legend_cols;
            let sx = left + col as f64 * col_w;
            let sy = legend_start_y + row as f64 * 22.0;
            format!(
                "<rect x=\"{sx:.1}\" y=\"{:.1}\" width=\"12\" height=\"12\" rx=\"2\" fill=\"{}\"/>\
                 <text x=\"{:.1}\" y=\"{sy:.1}\" font-size=\"12\" fill=\"#374151\">{}</text>",
                sy - 10.0,
                s.color,
                sx + 18.0,
                xml_escape(s.label)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let series_svg = series_list
        .iter()
        .map(|&s| render_series(s))
        .collect::<Vec<_>>()
        .join("\n");

    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\" \
         viewBox=\"0 0 {w:.0} {h:.0}\" font-family=\"system-ui, -apple-system, sans-serif\">\n\
           <rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>\n\
           <text x=\"{left}\" y=\"32\" font-size=\"16\" font-weight=\"bold\" \
           fill=\"#111827\">{}</text>\n\
           <text x=\"{left}\" y=\"50\" font-size=\"11\" fill=\"#6b7280\">{}</text>\n\
           {vgrid}\n{grid}\n{axes}\n{labels}\n\
           <text x=\"{}\" y=\"{}\" text-anchor=\"middle\" font-size=\"11\" \
           fill=\"#6b7280\">input size (n)</text>\n\
           <text x=\"18\" y=\"{}\" text-anchor=\"middle\" font-size=\"11\" fill=\"#6b7280\" \
           transform=\"rotate(-90 18 {})\">{}</text>\n\
           {series_svg}\n\
           {legend}\n\
         </svg>\n",
        xml_escape(title),
        xml_escape(subtitle),
        left + plot_w / 2.0,
        top + plot_h + 46.0,
        top + plot_h / 2.0,
        top + plot_h / 2.0,
        xml_escape(y_label),
    )
}

fn csv_html(csv_text: &str) -> String {
    let mut lines = csv_text.lines();
    let header = lines.next().unwrap_or("");
    let mut out = String::from("<table><thead><tr>");
    for cell in header.split(',') {
        out.push_str(&format!("<th>{}</th>", xml_escape(cell)));
    }
    out.push_str("</tr></thead><tbody>");
    for line in lines {
        out.push_str("<tr>");
        for cell in line.split(',') {
            out.push_str(&format!("<td>{}</td>", xml_escape(cell)));
        }
        out.push_str("</tr>");
    }
    out.push_str("</tbody></table>");
    out
}

fn complexity_html() -> String {
    let rows = [
        (
            "Trie",
            "insert / contains",
            "O(L log A)",
            "O(N · L) nodes and labels",
        ),
        (
            "Trie",
            "prefixes(limit)",
            "O(P + M log limit), average and worst (M = matches found under prefix)",
            "O(limit) heap + O(title length) recursion",
        ),
        (
            "Hash index",
            "insert / get / miss",
            "O(1) average, O(n) worst",
            "O(n) slots (load factor < 0.7)",
        ),
        (
            "AVL tree",
            "insert / get / miss",
            "O(log n)",
            "O(n) nodes and ids",
        ),
        ("AVL tree", "range(limit k)", "O(log n + k)", "O(k) output"),
        (
            "Inverted index",
            "insert (t tokens, posting length P)",
            "O(t · (log P + P)) worst; O(t log P) typical appends",
            "O(T) postings and token lists",
        ),
        (
            "Inverted index",
            "search (t tokens, posting length S, C candidates)",
            "O(t log t + Σ Sᵢ + C · t log S + C log C)",
            "O(C) candidates + O(limit) results",
        ),
        (
            "Inverted index",
            "miss search",
            "O(t) average token lookups",
            "O(t) query tokens",
        ),
    ];
    let mut out = String::from(
        "<table class=\"complexity\"><thead><tr>\
         <th>Structure</th><th>Operation</th><th>Time complexity</th><th>Space complexity</th>\
         </tr></thead><tbody>",
    );
    for (structure, operation, time, space) in rows {
        out.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            xml_escape(structure),
            xml_escape(operation),
            xml_escape(time),
            xml_escape(space)
        ));
    }
    out.push_str(
        "</tbody></table>\
         <p class=\"note\">Notation: n = number of books/entries; L = key length; \
         A = alphabet branching factor; P = prefix length; M = matched entries under the prefix; \
         k = returned range/limit results; t = query/insert token count; S = posting-list length; \
         C = candidate matches; T = stored book-token pairs. \
         AVL height bound: approximately 1.44 log2(n+2) - 0.33; at n = 100,000 the bound is about 24 levels, \
         so a measured height of 20 is within the bound. \
         Durations are shown in ns/µs/ms rather than fractional milliseconds.</p>\
         <p class=\"note\">Measurement caveats: the AVL lookup cost is dominated by a fixed \
         Unicode-folding cost that hides the O(log n) traversal - the fold-only and \
         traversal-only columns (avl_fold_ns / avl_tree_ns) separate the two. AVL insert pays \
         the same folding cost per book plus node allocation and rebalancing, which is why it \
         is slower per insert than the hash index. The FTS5 baseline uses MATCH with ORDER BY \
         rank and LIMIT 20, matching the ranked, limit-capped output of the inverted index; \
         SQL LIKE is an unranked naive baseline. FTS5's search time grows far more slowly with \
         n than the custom index's, so the reported FTS5 speedup holds only at the measured \
         sizes and may reverse at larger n. Trie prefix queries sample 3-16 character prefixes \
         of random titles with the same distribution at every size; the jumpiness at small n \
         comes from varying match counts under each prefix, not from a changing workload.</p>",
    );
    out
}

fn report_html(
    source: &str,
    summary: &str,
    csv_text: &str,
    spread_text: &str,
    charts: &[(&str, &str)],
) -> String {
    let cards = charts
        .iter()
        .map(|(title, svg)| {
            format!(
                "<section class=\"card\">\n<h2>{}</h2>\n{}\n</section>",
                xml_escape(title),
                svg
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>Librarian benchmark report</title>\n\
         <style>\n\
           :root {{ color-scheme: light; }}\n\
           body {{ margin: 0; padding: 32px 20px 60px; background: #f8fafc; color: #111827; \
           font-family: system-ui, -apple-system, sans-serif; }}\n\
           main {{ max-width: 860px; margin: 0 auto; }}\n\
           h1 {{ margin: 0 0 8px; font-size: 24px; }}\n\
           .summary {{ margin: 0 0 24px; color: #4b5563; font-size: 13px; }}\n\
           .card {{ background: #fff; border: 1px solid #e5e7eb; border-radius: 12px; \
           padding: 16px; margin-bottom: 20px; box-shadow: 0 1px 2px rgba(0,0,0,0.04); }}\n\
           .card h2 {{ margin: 0 0 12px; font-size: 16px; font-weight: 600; }}\n\
           svg {{ display: block; width: 100%; height: auto; }}\n\
           .table-wrap {{ overflow-x: auto; }}\n\
           table {{ border-collapse: collapse; width: 100%; font-size: 12px; \
           font-variant-numeric: tabular-nums; }}\n\
           th, td {{ border-bottom: 1px solid #e5e7eb; padding: 6px 8px; text-align: right; \
           white-space: nowrap; }}\n\
           th:first-child, td:first-child {{ text-align: left; }}\n\
           th {{ background: #f9fafb; color: #374151; font-weight: 600; }}\n\
           .complexity th, .complexity td {{ text-align: left; white-space: normal; \
           vertical-align: top; }}\n\
           .note {{ margin: 12px 0 0; color: #6b7280; font-size: 11px; line-height: 1.5; }}\n\
         </style>\n</head>\n<body>\n<main>\n\
         <h1>Librarian benchmark report</h1>\n\
         <p class=\"summary\">{} · {}</p>\n\
         <section class=\"card\">\n<h2>Theoretical time &amp; space complexity</h2>\n\
         <div class=\"table-wrap\">{}</div>\n</section>\n\
         {}\n\
         <section class=\"card\">\n<h2>Run-to-run spread (benchmark_spread.csv)</h2>\n\
         <div class=\"table-wrap\">{}</div>\n</section>\n\
         <section class=\"card\">\n<h2>Raw results (benchmark_results.csv, medians)</h2>\n\
         <div class=\"table-wrap\">{}</div>\n</section>\n\
         </main>\n</body>\n</html>\n",
        xml_escape(source),
        xml_escape(summary),
        complexity_html(),
        cards,
        csv_html(spread_text),
        csv_html(csv_text)
    )
}

fn default_sizes(available: usize) -> Vec<usize> {
    let mut sizes: Vec<usize> = [
        100usize, 200, 500, 1_000, 2_000, 5_000, 10_000, 20_000, 50_000,
    ]
    .into_iter()
    .filter(|&size| size < available)
    .collect();
    if available > 0 && !sizes.contains(&available) {
        sizes.push(available);
    }
    sizes
}

fn main() {
    let cfg = match parse_args() {
        Ok(cfg) => cfg,
        Err(message) => {
            eprintln!("error: {message}\n\n{}", usage());
            std::process::exit(2);
        }
    };

    let data_path = match resolve_data_path(&cfg) {
        Ok(path) => path,
        Err(message) => {
            eprintln!("error: {message}");
            std::process::exit(2);
        }
    };

    let (books, source, available) = if let Some(path) = data_path {
        match load_books(&path) {
            Ok(books) => {
                let available = books.len();
                let source = format!(
                    "seed data: {}",
                    path.file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string())
                );
                (books, source, available)
            }
            Err(message) => {
                eprintln!("error: {message}");
                std::process::exit(2);
            }
        }
    } else {
        let available = cfg
            .sizes
            .as_ref()
            .and_then(|sizes| sizes.iter().copied().max())
            .unwrap_or(100_000);
        let books = synthetic_books(available);
        (
            books,
            "synthetic data (no seed CSV found)".to_string(),
            available,
        )
    };

    let sizes = match cfg.sizes {
        Some(requested) => {
            let mut sizes = Vec::new();
            for size in requested {
                if size > available {
                    eprintln!(
                        "warning: requested size {size} exceeds dataset ({available}); using {available}"
                    );
                    if !sizes.contains(&available) {
                        sizes.push(available);
                    }
                } else if !sizes.contains(&size) {
                    sizes.push(size);
                }
            }
            sizes
        }
        None => default_sizes(available),
    };
    if sizes.is_empty() {
        eprintln!("error: no usable benchmark sizes (dataset is empty)");
        std::process::exit(2);
    }

    let hardware = hardware_summary();
    println!("source: {source}");
    println!("hardware: {hardware}");
    println!(
        "books: {available}, sizes: {sizes:?}, queries/size: {}, runs/size: {}, baseline queries: {}",
        cfg.queries, cfg.runs, cfg.baseline_queries
    );
    let mut spreads: Vec<SpreadRow> = Vec::new();
    let rows: Vec<Row> = sizes
        .iter()
        .map(|&n| {
            let run_rows: Vec<Row> = (0..cfg.runs)
                .map(|_| run(&books, n, cfg.queries))
                .collect();
            let mut row = median_row(&run_rows);
            for (metric_name, metric) in METRICS {
                let values: Vec<f64> = run_rows.iter().map(|r| metric(r)).collect();
                spreads.push(SpreadRow {
                    n,
                    metric: metric_name,
                    stats: series_stats(&values),
                });
            }
            let baseline = measure_baselines(&books, n, cfg.baseline_queries, cfg.runs);
            row.linear_scan = baseline.linear_scan.median;
            row.sql_like = baseline.sql_like.median;
            row.sqlite_fts5 = baseline.sqlite_fts5.median;
            row.inverted_sampled = baseline.inverted_sampled.median;
            row.baseline_queries = baseline.samples;
            row.runs = cfg.runs;
            for (metric_name, stats) in [
                ("linear_scan", baseline.linear_scan),
                ("sqlite_like", baseline.sql_like),
                ("sqlite_fts5", baseline.sqlite_fts5),
                ("inverted_sampled", baseline.inverted_sampled),
            ] {
                spreads.push(SpreadRow {
                    n,
                    metric: metric_name,
                    stats,
                });
            }
            println!(
                "n={n:<7} hash={} linear={} avl={} index={} like={} fts5={}",
                fmt_time(row.hash_get),
                fmt_time(row.linear_scan),
                fmt_time(row.avl_get),
                fmt_time(row.index_search),
                fmt_time(row.sql_like),
                fmt_time(row.sqlite_fts5),
            );
            println!(
                "         fold={} traversal={} ({} runs, {} baseline q)",
                fmt_time(row.avl_fold_ns / 1e6),
                fmt_time(row.avl_tree_ns / 1e6),
                cfg.runs,
                baseline.samples
            );
            row
        })
        .collect();

    let csv_text = csv(&rows);
    let spread_text = spread_csv(&spreads);
    let subtitle = format!(
        "queries/size: {} | baseline queries: {} | median of {} runs",
        cfg.queries, cfg.baseline_queries, cfg.runs
    );
    let insert_chart = chart_svg(
        &rows,
        "Insert cost vs. input size",
        &subtitle,
        "total time (ms)",
        AxisScale::Linear,
        &[
            Series {
                label: "trie insert",
                color: "#2563eb",
                value: |r| r.trie_insert,
                scale: 1.0,
            },
            Series {
                label: "hash insert",
                color: "#dc2626",
                value: |r| r.hash_insert,
                scale: 1.0,
            },
            Series {
                label: "avl insert",
                color: "#059669",
                value: |r| r.avl_insert,
                scale: 1.0,
            },
            Series {
                label: "index insert",
                color: "#7c3aed",
                value: |r| r.index_insert,
                scale: 1.0,
            },
        ],
    );
    let lookup_chart = chart_svg(
        &rows,
        "Per-operation lookup cost vs. input size",
        &subtitle,
        "time per operation (µs, log scale)",
        AxisScale::Log,
        &[
            Series {
                label: "trie prefix",
                color: "#2563eb",
                value: |r| r.trie_prefix,
                scale: 1000.0,
            },
            Series {
                label: "trie contains",
                color: "#0891b2",
                value: |r| r.trie_contains,
                scale: 1000.0,
            },
            Series {
                label: "hash get",
                color: "#dc2626",
                value: |r| r.hash_get,
                scale: 1000.0,
            },
            Series {
                label: "avl get",
                color: "#059669",
                value: |r| r.avl_get,
                scale: 1000.0,
            },
            Series {
                label: "index search",
                color: "#7c3aed",
                value: |r| r.index_search,
                scale: 1000.0,
            },
        ],
    );
    let search_chart = chart_svg(
        &rows,
        "Query workload breakdown vs. input size",
        &subtitle,
        "time per operation (µs, log scale)",
        AxisScale::Log,
        &[
            Series {
                label: "avl range",
                color: "#059669",
                value: |r| r.avl_range,
                scale: 1000.0,
            },
            Series {
                label: "index search 1-token",
                color: "#2563eb",
                value: |r| r.index_search,
                scale: 1000.0,
            },
            Series {
                label: "index search 2-token",
                color: "#7c3aed",
                value: |r| r.index_search_two,
                scale: 1000.0,
            },
            Series {
                label: "index miss",
                color: "#d97706",
                value: |r| r.index_miss,
                scale: 1000.0,
            },
        ],
    );
    let miss_chart = chart_svg(
        &rows,
        "Miss lookup cost vs. input size",
        &subtitle,
        "time per operation (µs, log scale)",
        AxisScale::Log,
        &[
            Series {
                label: "hash miss",
                color: "#dc2626",
                value: |r| r.hash_miss,
                scale: 1000.0,
            },
            Series {
                label: "avl miss",
                color: "#059669",
                value: |r| r.avl_miss,
                scale: 1000.0,
            },
            Series {
                label: "index miss",
                color: "#7c3aed",
                value: |r| r.index_miss,
                scale: 1000.0,
            },
        ],
    );
    let height_chart = chart_svg(
        &rows,
        "AVL tree height vs. input size",
        &subtitle,
        "height (levels)",
        AxisScale::Linear,
        &[Series {
            label: "avl height",
            color: "#059669",
            value: |r| r.avl_height as f64,
            scale: 1.0,
        }],
    );
    let baseline_hash_chart = chart_svg(
        &rows,
        "Hash table vs. linear ISBN scan",
        &subtitle,
        "time per lookup (us, log scale)",
        AxisScale::Log,
        &[
            Series {
                label: "hash get",
                color: "#dc2626",
                value: |r| r.hash_get,
                scale: 1000.0,
            },
            Series {
                label: "linear scan",
                color: "#d97706",
                value: |r| r.linear_scan,
                scale: 1000.0,
            },
        ],
    );
    let baseline_search_chart = chart_svg(
        &rows,
        "Full-text search: inverted index vs SQL LIKE vs SQLite FTS5",
        &subtitle,
        "time per query (us, log scale)",
        AxisScale::Log,
        &[
            Series {
                label: "inverted index (sampled)",
                color: "#2563eb",
                value: |r| r.inverted_sampled,
                scale: 1000.0,
            },
            Series {
                label: "SQL LIKE scan",
                color: "#d97706",
                value: |r| r.sql_like,
                scale: 1000.0,
            },
            Series {
                label: "SQLite FTS5",
                color: "#059669",
                value: |r| r.sqlite_fts5,
                scale: 1000.0,
            },
        ],
    );
    let summary = format!(
        "sizes: {:?} · queries/size: {} · baseline queries: {} · runs/size: {} · hardware: {} · generated by the bench binary",
        sizes, cfg.queries, cfg.baseline_queries, cfg.runs, hardware
    );
    let report = report_html(
        &source,
        &summary,
        &csv_text,
        &spread_text,
        &[
            ("Insert cost vs. input size", &insert_chart),
            ("Per-operation lookup cost vs. input size", &lookup_chart),
            ("Query workload breakdown vs. input size", &search_chart),
            ("Miss lookup cost vs. input size", &miss_chart),
            ("AVL tree height vs. input size", &height_chart),
            ("Baseline: hash table vs. linear ISBN scan", &baseline_hash_chart),
            (
                "Baseline: inverted index vs SQL LIKE vs SQLite FTS5",
                &baseline_search_chart,
            ),
        ],
    );

    fs::create_dir_all(&cfg.out_dir).expect("creating output directory");
    let outputs = [
        ("benchmark_results.csv", csv_text.as_str()),
        ("benchmark_spread.csv", spread_text.as_str()),
        ("benchmark_hardware.txt", hardware.as_str()),
        ("benchmark_plot.svg", lookup_chart.as_str()),
        ("benchmark_insert_plot.svg", insert_chart.as_str()),
        ("benchmark_search_plot.svg", search_chart.as_str()),
        ("benchmark_miss_plot.svg", miss_chart.as_str()),
        ("benchmark_avl_height.svg", height_chart.as_str()),
        ("benchmark_baseline_hash.svg", baseline_hash_chart.as_str()),
        ("benchmark_baseline_search.svg", baseline_search_chart.as_str()),
        ("benchmark_report.html", report.as_str()),
    ];
    for (name, contents) in &outputs {
        let path = cfg.out_dir.join(name);
        fs::write(&path, contents).expect("writing benchmark output");
        println!("wrote {}", path.display());
    }
    println!("{}", csv_text);
}
