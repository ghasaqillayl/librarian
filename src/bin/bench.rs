//! Benchmark harness. Deterministic (no `rand` dependency), writes CSV + SVG.
//!
//! Panics with "not yet implemented" until the algorithm bodies exist — that
//! is expected in scaffold mode.

use librarian::structs::avl::AvlTree;
use librarian::structs::hash_index::HashIndex;
use librarian::structs::trie::Trie;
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
    for (i, title) in titles.iter().enumerate() {
        trie.insert(i as i32, title);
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
            r.n,
            r.trie_insert,
            r.trie_prefix,
            r.hash_insert,
            r.hash_get,
            r.avl_insert,
            r.avl_get,
            r.avl_height
        ));
    }
    out
}

fn svg(rows: &[Row]) -> String {
    let (w, h) = (760.0, 400.0);
    let (left, right, top, bottom) = (104.0, 36.0, 64.0, 96.0);
    let plot_w = w - left - right;
    let plot_h = h - top - bottom;

    // Microseconds read better than 0.000xxx ms. Add headroom so the highest
    // point does not touch the top grid line.
    let peak_us = rows
        .iter()
        .map(|r| r.trie_prefix.max(r.hash_get).max(r.avl_get))
        .fold(0.000001_f64, f64::max)
        * 1000.0;
    let max_us = peak_us * 1.15;

    let x = |i: usize| {
        left + if rows.len() > 1 {
            i as f64 * plot_w / (rows.len() - 1) as f64
        } else {
            plot_w / 2.0
        }
    };
    let y = |us: f64| top + plot_h - (us / max_us) * plot_h;

    let series = |pick: fn(&Row) -> f64, color: &str| {
        let points: Vec<String> = rows
            .iter()
            .enumerate()
            .map(|(i, r)| format!("{:.1},{:.1}", x(i), y(pick(r) * 1000.0)))
            .collect();
        let dots: String = rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                format!(
                    "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"3.5\" fill=\"{}\"/>",
                    x(i),
                    y(pick(r) * 1000.0),
                    color
                )
            })
            .collect();
        format!(
            "<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.5\" \
             stroke-linejoin=\"round\"/>\n{}",
            points.join(" "),
            color,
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

    let grid = [0.0, 0.25, 0.5, 0.75, 1.0]
        .iter()
        .map(|f| {
            let gy = y(f * max_us);
            format!(
                "<line x1=\"{left}\" y1=\"{gy:.1}\" x2=\"{}\" y2=\"{gy:.1}\" stroke=\"#e5e7eb\"/>\n\
                 <text x=\"{}\" y=\"{gy:.1}\" dy=\"0.35em\" text-anchor=\"end\" font-size=\"11\" \
                 fill=\"#6b7280\">{:.2}</text>",
                w - right,
                left - 12.0,
                f * max_us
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

    let legend_y = h - 24.0;
    let swatch = |sx: f64, color: &str, name: &str| {
        format!(
            "<rect x=\"{sx}\" y=\"{}\" width=\"12\" height=\"12\" rx=\"2\" fill=\"{color}\"/>\
             <text x=\"{}\" y=\"{legend_y}\" font-size=\"12\" fill=\"#374151\">{name}</text>",
            legend_y - 10.0,
            sx + 18.0
        )
    };
    let legend = [
        swatch(left, "#2563eb", "trie prefix"),
        swatch(left + 190.0, "#dc2626", "hash get"),
        swatch(left + 360.0, "#059669", "avl get"),
    ]
    .join("\n");

    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\" \
         viewBox=\"0 0 {w:.0} {h:.0}\" font-family=\"system-ui, -apple-system, sans-serif\">\n\
           <rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>\n\
           <text x=\"{left}\" y=\"32\" font-size=\"16\" font-weight=\"bold\" \
           fill=\"#111827\">Lookup time (µs) vs. input size</text>\n\
           {vgrid}\n{grid}\n{axes}\n{labels}\n\
           <text x=\"{}\" y=\"{}\" text-anchor=\"middle\" font-size=\"11\" \
           fill=\"#6b7280\">input size (n)</text>\n\
           {}\n{}\n{}\n\
           {legend}\n\
         </svg>\n",
        left + plot_w / 2.0,
        top + plot_h + 46.0,
        series(|r| r.trie_prefix, "#2563eb"),
        series(|r| r.hash_get, "#dc2626"),
        series(|r| r.avl_get, "#059669"),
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
