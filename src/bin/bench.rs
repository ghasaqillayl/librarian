//! Benchmark harness. Deterministic (no `rand` dependency), writes CSV + SVG.
//!
//! Panics with "not yet implemented" until the algorithm bodies exist — that
//! is expected in scaffold mode.

use librarian::avl::AvlTree;
use librarian::hash_index::HashIndex;
use librarian::trie::Trie;
use std::fs;
use std::time::{Duration, Instant};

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

    fn title(&mut self) -> String {
        format!("Title {:06}", self.next() % 1_000_000)
    }

    fn isbn(&mut self) -> String {
        format!("978{:010}", self.next() % 10_000_000_000)
    }
}

struct Row {
    n: usize,
    trie_insert: f64,
    trie_prefix: f64,
    hash_insert: f64,
    hash_get: f64,
    avl_insert: f64,
    avl_get: f64,
    avl_height: i32,
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn run(n: usize) -> Row {
    let mut rng = Lcg::new(0x1234_5678_9abc_def0);
    let titles: Vec<String> = (0..n).map(|_| rng.title()).collect();
    let isbns: Vec<String> = (0..n).map(|_| rng.isbn()).collect();
    const QUERIES: usize = 2000;

    let mut trie = Trie::new();
    let t = Instant::now();
    for title in &titles {
        trie.insert(title);
    }
    let trie_insert = ms(t.elapsed());
    let t = Instant::now();
    for _ in 0..QUERIES {
        let _ = trie.prefixes("Title 1", 10);
    }
    let trie_prefix = ms(t.elapsed()) / QUERIES as f64;

    let mut hash = HashIndex::with_capacity(n.max(16));
    let t = Instant::now();
    for (i, isbn) in isbns.iter().enumerate() {
        hash.insert(isbn, i as i32);
    }
    let hash_insert = ms(t.elapsed());
    let t = Instant::now();
    for isbn in &isbns {
        let _ = hash.get(isbn);
    }
    let hash_get = ms(t.elapsed()) / n as f64;

    let mut avl = AvlTree::new();
    let t = Instant::now();
    for (i, title) in titles.iter().enumerate() {
        avl.insert(title.clone(), i as i32);
    }
    let avl_insert = ms(t.elapsed());
    let t = Instant::now();
    for title in &titles {
        let _ = avl.get(title);
    }
    let avl_get = ms(t.elapsed()) / n as f64;

    Row {
        n,
        trie_insert,
        trie_prefix,
        hash_insert,
        hash_get,
        avl_insert,
        avl_get,
        avl_height: avl.height(),
    }
}

fn csv(rows: &[Row]) -> String {
    let mut out = String::from(
        "n,trie_insert_ms,trie_prefix_ms,hash_insert_ms,hash_get_ms,avl_insert_ms,avl_get_ms,avl_height\n",
    );
    for r in rows {
        out.push_str(&format!(
            "{},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{}\n",
            r.n, r.trie_insert, r.trie_prefix, r.hash_insert, r.hash_get, r.avl_insert, r.avl_get,
            r.avl_height
        ));
    }
    out
}

fn svg(rows: &[Row]) -> String {
    let (w, h, pad) = (720.0, 360.0, 56.0);
    let max_v = rows
        .iter()
        .map(|r| r.trie_prefix.max(r.hash_get).max(r.avl_get))
        .fold(0.000001_f64, f64::max);
    let x = |i: usize| pad + i as f64 * (w - 2.0 * pad) / rows.len().saturating_sub(1).max(1) as f64;
    let y = |v: f64| h - pad - (v / max_v) * (h - 2.0 * pad);

    let line = |pick: fn(&Row) -> f64, color: &str| {
        let points: Vec<String> = rows
            .iter()
            .enumerate()
            .map(|(i, r)| format!("{:.1},{:.1}", x(i), y(pick(r))))
            .collect();
        format!(
            "<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.5\"/>",
            points.join(" "),
            color
        )
    };

    let grid = [0.0, 0.25, 0.5, 0.75, 1.0]
        .iter()
        .map(|f| {
            let gy = h - pad - f * (h - 2.0 * pad);
            format!(
                "<line x1=\"{pad}\" y1=\"{gy:.1}\" x2=\"{}\" y2=\"{gy:.1}\" stroke=\"#e5e7eb\"/>\
                 <text x=\"{:.1}\" y=\"{:.1}\" font-size=\"11\" fill=\"#6b7280\">{} ms</text>",
                w - pad, pad - 8.0, gy + 4.0, f * max_v
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let labels = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            format!(
                "<text x=\"{:.1}\" y=\"{}\" font-size=\"12\" text-anchor=\"middle\" fill=\"#374151\">n={}</text>",
                x(i), h - pad + 20.0, r.n
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\">\n\
           <rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>\n\
           <text x=\"{pad}\" y=\"30\" font-size=\"16\" font-weight=\"bold\" fill=\"#111827\">Lookup time vs. input size</text>\n\
           {grid}\n{labels}\n\
           {}\n{}\n{}\n\
           <rect x=\"{pad}\" y=\"318\" width=\"12\" height=\"12\" fill=\"#2563eb\"/><text x=\"{}\" y=\"328\" font-size=\"12\">trie prefix</text>\n\
           <rect x=\"260\" y=\"318\" width=\"12\" height=\"12\" fill=\"#dc2626\"/><text x=\"278\" y=\"328\" font-size=\"12\">hash get</text>\n\
           <rect x=\"400\" y=\"318\" width=\"12\" height=\"12\" fill=\"#059669\"/><text x=\"418\" y=\"328\" font-size=\"12\">avl get</text>\n\
         </svg>\n",
        line(|r| r.trie_prefix, "#2563eb"),
        line(|r| r.hash_get, "#dc2626"),
        line(|r| r.avl_get, "#059669"),
        pad + 18.0,
    )
}

fn main() {
    let sizes = [100usize, 1_000, 10_000, 50_000];
    let rows: Vec<Row> = sizes.iter().map(|&n| run(n)).collect();

    fs::write("benchmark_results.csv", csv(&rows)).expect("writing CSV");
    fs::write("benchmark_plot.svg", svg(&rows)).expect("writing SVG");

    println!("{}", csv(&rows));
    println!("wrote benchmark_results.csv and benchmark_plot.svg");
}
