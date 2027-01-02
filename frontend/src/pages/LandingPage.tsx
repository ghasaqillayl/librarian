import { Link } from 'react-router-dom';
import { ButtonLink } from '../components/ui/Button';
import { useAuth } from '../context/AuthContext';

const GITHUB_URL = 'https://github.com/ghasaqillayl/librarian';

const STRUCTURES = [
  {
    name: 'Flat open-addressed hash table',
    operation: 'ISBN lookup, duplicate detection',
    why: 'Linear probing with tombstones, power-of-two growth at 70% load; no per-bucket allocations.',
    measured: '0.000075 ms get · 3,355× vs linear scan',
  },
  {
    name: 'AVL tree with subtree sizes',
    operation: 'Exact title, title ranges, rank paging',
    why: 'Guaranteed O(log n) height; subtree sizes skip whole blocks for O(log n + limit) offset paging.',
    measured: '0.001464 ms get · height 20 at 100k',
  },
  {
    name: 'Prefix trie + bounded heap',
    operation: 'Popularity-ranked autocomplete',
    why: 'Titles, authors and patrons; ties broken by popularity then label, with a bounded top-k heap.',
    measured: '0.029 ms → 0.358 ms prefix',
  },
  {
    name: 'Inverted index',
    operation: 'Ranked full-text search',
    why: 'Field weights: title 3, author 2, ISBN and subjects 1. Intersection starts from the shortest posting list.',
    measured: '0.0485 ms single token · 396× vs LIKE',
  },
  {
    name: 'Co-borrow graph + early-exit Dijkstra',
    operation: 'Recommendations and shortest path',
    why: '30-day co-borrow window; exponential decay with a 90-day half-life so recent pairs rank higher.',
    measured: '25,714 edges in demo data',
  },
  {
    name: 'FIFO queue, stable merge sort, LRU',
    operation: 'BFS ordering, ranking, recommendation cache',
    why: 'Two-stack queue (amortised O(1)), stable merge sort, 512-entry version-keyed LRU cache.',
    measured: '78 tests passing',
  },
];

const HEADLINES = [
  {
    value: '3,355×',
    label: 'Hash vs linear ISBN scan',
    sub: '0.000075 ms vs 0.251652 ms at n = 100,000',
    accent: 'accent-catalogue',
  },
  {
    value: '20',
    label: 'AVL height at 100k keys',
    sub: 'AVL bound ≈ 24 levels · get 0.001464 ms',
    accent: 'accent-insights',
  },
  {
    value: '396×',
    label: 'Inverted index vs SQL LIKE',
    sub: '0.0485 ms vs 19.240 ms per query',
    accent: 'accent-admin',
  },
  {
    value: '2.7×',
    label: 'Faster than SQLite FTS5',
    sub: '0.0485 ms vs 0.131 ms on the sampled workload',
    accent: 'accent-desk',
  },
];

const FIGURES = [
  {
    src: '/benchmarks/benchmark_plot.svg',
    title: 'Per-operation lookup cost (log scale)',
    text: 'Hash get stays flat across four orders of magnitude while AVL get and trie prefix grow with the catalogue.',
  },
  {
    src: '/benchmarks/benchmark_baseline_hash.svg',
    title: 'Baseline: hash table vs linear ISBN scan',
    text: '3,355× faster at 100,000 books; the linear baseline grows as expected.',
  },
  {
    src: '/benchmarks/benchmark_baseline_search.svg',
    title: 'Baseline: inverted index vs SQL LIKE vs FTS5',
    text: 'At 100,000 books the custom index is 396× faster than SQL LIKE and about 2.7× faster than SQLite FTS5.',
  },
  {
    src: '/benchmarks/benchmark_avl_height.svg',
    title: 'AVL tree height growth',
    text: 'Height reaches 20 levels at 100,000 keys, below the AVL bound of about 24 levels.',
  },
  {
    src: '/benchmarks/benchmark_insert_plot.svg',
    title: 'Insert cost per structure',
    text: 'Hashing stays cheapest; AVL pays for balancing and the inverted index pays for tokenising postings.',
  },
  {
    src: '/benchmarks/benchmark_search_plot.svg',
    title: 'Query workload breakdown',
    text: 'Range, single-token, two-token and miss latencies measured on the same catalogue sizes.',
  },
  {
    src: '/benchmarks/benchmark_miss_plot.svg',
    title: 'Miss lookup cost',
    text: 'Unsuccessful lookups stay low and predictable for the hash table, AVL tree and inverted index.',
  },
];

function ReportDownload() {
  return (
    <details className="report-download">
      <summary className="btn btn-secondary">
        Download report
        <span className="report-caret" aria-hidden="true">
          ▾
        </span>
      </summary>
      <div className="report-menu" aria-label="Project report download formats">
        <a href="/report/internship-report.html" download="internship-report.html">
          <span>HTML</span>
          <span className="report-format-note">Self-contained web page · images embedded</span>
        </a>
        <a href="/report/internship-report.md" download="internship-report.md">
          <span>Markdown (.md)</span>
          <span className="report-format-note">Report source with image links</span>
        </a>
        <a href="/report/internship-report.docx" download="internship-report.docx">
          <span>Word (.docx)</span>
          <span className="report-format-note">All figures embedded</span>
        </a>
      </div>
    </details>
  );
}

export default function LandingPage() {
  const { user } = useAuth();

  return (
    <div className="landing">
      <header className="landing-header">
        <div className="landing-header-inner">
          <Link to="/" className="landing-brand">
            <span className="brand-mark">L</span>
            <span className="landing-brand-text">
              <span className="landing-brand-name">Librarian</span>
              <span className="landing-brand-sub">Internship project report</span>
            </span>
          </Link>
          <nav className="landing-nav" aria-label="Landing sections">
            <a href="#overview">Overview</a>
            <a href="#structures">Structures</a>
            <a href="#benchmarks">Benchmarks</a>
            <a href="#verification">Verification</a>
            <a href={GITHUB_URL} target="_blank" rel="noreferrer">
              GitHub ↗
            </a>
          </nav>
          <div className="landing-header-actions">
            {user ? (
              <ButtonLink to="/catalogue" variant="primary" size="sm">
                Open catalogue
              </ButtonLink>
            ) : (
              <>
                <ButtonLink to="/login" variant="secondary" size="sm">
                  Log in
                </ButtonLink>
                <ButtonLink to="/signup" variant="primary" size="sm">
                  Create account
                </ButtonLink>
              </>
            )}
          </div>
        </div>
      </header>

      <div className="landing-notice" role="note">
        <div className="landing-container landing-notice-inner">
          <strong>Backend not deployed.</strong>
          <span>
            This site is the static front end only; the Rust API is not hosted publicly. To test the
            application, run it locally: <code>cargo run</code> for the API and{' '}
            <code>npm run dev</code> in <code>frontend/</code>. Setup steps are in the{' '}
            <a href={GITHUB_URL} target="_blank" rel="noreferrer">
              GitHub repository
            </a>
            .
          </span>
        </div>
      </div>

      <main>
        <section className="landing-hero" aria-labelledby="landing-title">
          <div className="landing-container">
            <div className="landing-hero-grid">
              <div className="landing-hero-copy">
                <p className="eyebrow landing-eyebrow">31 December 2026</p>
                <h1 id="landing-title">Library Management System</h1>
                <p className="landing-lead">
                  A library management system built as an internship project: catalogue, copies, loans,
                  renewals, holds, fines, staff roles, analytics and recommendations. Data is stored in
                  SQLite and indexed in memory with hand-written data structures.
                </p>
                <div className="landing-cta-row">
                  {user ? (
                    <>
                      <ButtonLink to="/catalogue" variant="primary">
                        Open the catalogue
                      </ButtonLink>
                      <ButtonLink to="/my-library" variant="secondary">
                        My Library
                      </ButtonLink>
                    </>
                  ) : (
                    <>
                      <ButtonLink to="/login" variant="primary">
                        Log in to the app
                      </ButtonLink>
                      <ButtonLink to="/signup" variant="secondary">
                        Create an account
                      </ButtonLink>
                    </>
                  )}
                  <ReportDownload />
                </div>
              </div>

              <aside className="landing-hero-panel" aria-label="Seeded demo dataset">
                <p className="eyebrow">Seeded demo dataset</p>
                <div className="landing-hero-stats">
                  <div className="landing-hero-stat accent-catalogue">
                    <span className="landing-stat-value">100,000</span>
                    <span className="landing-stat-label">Books indexed</span>
                  </div>
                  <div className="landing-hero-stat accent-desk">
                    <span className="landing-stat-value">17,953</span>
                    <span className="landing-stat-label">Physical copies</span>
                  </div>
                  <div className="landing-hero-stat accent-insights">
                    <span className="landing-stat-value">2,207</span>
                    <span className="landing-stat-label">Real loans</span>
                  </div>
                  <div className="landing-hero-stat accent-admin">
                    <span className="landing-stat-value">25,714</span>
                    <span className="landing-stat-label">Co-borrow edges</span>
                  </div>
                </div>
                <span className="hint">
                  Plus 122 demo patrons, 223 fines, 26 holds and 126,506 subject links. In-memory indices are
                  rebuilt from SQLite at startup and on catalogue refresh.
                </span>
              </aside>
            </div>
          </div>
        </section>

        <section className="landing-section" id="overview" aria-labelledby="overview-title">
          <div className="landing-container">
            <div className="landing-section-head">
              <p className="eyebrow accent-catalogue">Overview</p>
              <h2 id="overview-title">What the system does</h2>
              <p>
                Records are stored in SQLite. Reads and writes are served by in-memory indices built for
                each access pattern.
              </p>
            </div>
            <div className="landing-feature-grid">
              <article className="landing-card accent-catalogue">
                <h3>Catalogue &amp; discovery</h3>
                <p>
                  Full-text search, genre/language/year facets, covers, live availability and inclusive
                  title-range browsing over the in-memory indices.
                </p>
                <span className="landing-card-meta">Hash · AVL · Trie · Inverted index</span>
              </article>
              <article className="landing-card accent-desk">
                <h3>Circulation desk</h3>
                <p>
                  14-day loans, a five-loan cap, two renewals, FIFO holds with reserved-copy pickup, 3-day
                  pickup windows and £0.25/day overdue fines.
                </p>
                <span className="landing-card-meta">Transactional rules · partial unique indexes</span>
              </article>
              <article className="landing-card accent-admin">
                <h3>Accounts &amp; roles</h3>
                <p>
                  Argon2id passwords, zxcvbn strength checks, a signup verification code, staff approval and
                  admin/staff/patron guards with hashed HttpOnly session cookies.
                </p>
                <span className="landing-card-meta">Signup verification · approval queue · RBAC</span>
              </article>
              <article className="landing-card accent-insights">
                <h3>Analytics &amp; operations</h3>
                <p>
                  KPI overview, daily checkout/return series, top books and authors, inventory breakdowns,
                  co-borrow activity and a one-click live catalogue refresh.
                </p>
                <span className="landing-card-meta">SQL aggregates · cache refresh · DSA stats</span>
              </article>
            </div>
          </div>
        </section>

        <section className="landing-section" id="structures" aria-labelledby="structures-title">
          <div className="landing-container">
            <div className="landing-section-head">
              <p className="eyebrow accent-insights">Data structures</p>
              <h2 id="structures-title">Data structures used</h2>
              <p>
                Five catalogue structures, a two-stack FIFO queue and a stable merge sort are hand-written
                in <span className="mono">src/structs/</span>. The LRU cache uses the{' '}
                <span className="mono">lru</span> crate; graph containers use standard Rust collections.
              </p>
            </div>
            <div className="landing-table-wrap">
              <table className="landing-table">
                <thead>
                  <tr>
                    <th scope="col">Structure</th>
                    <th scope="col">Drives</th>
                    <th scope="col">Why it fits</th>
                    <th scope="col">Measured at 100k</th>
                  </tr>
                </thead>
                <tbody>
                  {STRUCTURES.map((item) => (
                    <tr key={item.name}>
                      <td>{item.name}</td>
                      <td>{item.operation}</td>
                      <td>{item.why}</td>
                      <td>{item.measured}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        </section>

        <section className="landing-section" id="benchmarks" aria-labelledby="benchmarks-title">
          <div className="landing-container">
            <div className="landing-section-head">
              <p className="eyebrow accent-desk">Benchmarks</p>
              <h2 id="benchmarks-title">Benchmarks: 100,000 books, five runs per size</h2>
              <p>
                Release build on an Intel Core i7-9850H (12 logical CPUs, 31.8 GB RAM, Rust 1.98.0). Sizes
                run from 100 to 100,000 rows with 2,000 queries per size and 200 sampled baseline queries per
                size; the numbers below are medians of five runs.
              </p>
              <div className="landing-links">
                <a href="/benchmarks/benchmark_report.html" target="_blank" rel="noreferrer">
                  Open the full benchmark report ↗
                </a>
                <a href="/benchmarks/benchmark_results.csv" target="_blank" rel="noreferrer">
                  Results CSV ↗
                </a>
                <a href="/benchmarks/benchmark_hardware.txt" target="_blank" rel="noreferrer">
                  Hardware &amp; toolchain ↗
                </a>
              </div>
            </div>

            <div className="landing-metrics">
              {HEADLINES.map((item) => (
                <div key={item.label} className={`landing-metric ${item.accent}`}>
                  <span className="landing-metric-value">{item.value}</span>
                  <span className="landing-metric-label">{item.label}</span>
                  <span className="landing-metric-sub">{item.sub}</span>
                </div>
              ))}
            </div>

            <div className="landing-figures">
              {FIGURES.map((figure) => (
                <figure key={figure.src} className="landing-figure">
                  <img src={figure.src} alt={figure.title} />
                  <figcaption>
                    <strong>{figure.title}</strong>
                    <span>{figure.text}</span>
                  </figcaption>
                </figure>
              ))}
            </div>
          </div>
        </section>

        <section className="landing-section" id="verification" aria-labelledby="verification-title">
          <div className="landing-container">
            <div className="landing-section-head">
              <p className="eyebrow accent-account">Testing</p>
              <h2 id="verification-title">Testing and verification</h2>
              <p>
                Correctness is checked at the structure, domain and HTTP levels; performance is measured
                with repeatable multi-run benchmarks and baseline comparisons.
              </p>
            </div>

            <div className="landing-verify-grid">
              <article className="landing-verify accent-account">
                <h3>78 Rust tests pass</h3>
                <p>
                  72 unit, 3 circulation integration and 3 HTTP API integration tests cover rotations,
                  collisions, accent folding, early-exit Dijkstra, hold pickup, RBAC and rate-limit scope.
                </p>
                <span className="landing-code">cargo test --all-targets</span>
              </article>
              <article className="landing-verify accent-catalogue">
                <h3>Frontend builds clean</h3>
                <p>
                  TypeScript type check and Vite production build pass with no errors across every role and
                  workflow, from public catalogue to admin cache refresh.
                </p>
                <span className="landing-code">cd frontend &amp;&amp; npm run build</span>
              </article>
              <article className="landing-verify accent-insights">
                <h3>Benchmarks are reproducible</h3>
                <p>
                  One release binary sweeps 10 sizes with 5 runs each, writes medians and run spread, and
                  regenerates the CSV, SVG graphs and HTML report.
                </p>
                <span className="landing-code">cargo run --release --bin bench</span>
              </article>
            </div>

            <p className="landing-dataset-strip">
              <strong>Demo dataset:</strong> 100,000 enriched books · 126,506 subject links · 122 patrons ·
              17,953 copies · 2,207 loans · 223 fines · 26 holds · 25,714 time-decayed co-borrow edges ·{' '}
              <strong>SQLite ~47 MB</strong>
            </p>
          </div>
        </section>

        <section className="landing-section" aria-labelledby="scope-title">
          <div className="landing-container">
            <div className="landing-section-head">
              <p className="eyebrow accent-admin">Scope</p>
              <h2 id="scope-title">Limitations</h2>
            </div>
            <div className="landing-limits">
              <ul>
                <li>
                  <strong>Signup verification delivery:</strong> the six-digit code is printed to the server
                  console as a local stand-in for email. It is requested only at signup; login itself is
                  email + password.
                </li>
                <li>
                  <strong>Single-node architecture:</strong> SQLite plus process-local in-memory indices.
                  External or CLI edits require a live catalogue refresh; there is no distributed cache or
                  multi-instance consistency.
                </li>
                <li>
                  <strong>Search semantics:</strong> deterministic weighted token matching without stemming,
                  fuzzy matching or IDF. SQLite FTS5 remains a stronger general-purpose alternative, and the
                  2.7× comparison is for the sampled single-token workload only.
                </li>
                <li>
                  <strong>Hand-written scope:</strong> five core catalogue structures, the FIFO queue and
                  merge sort are custom; the LRU cache uses the <span className="mono">lru</span> crate and
                  graph containers use standard Rust collections.
                </li>
              </ul>
            </div>
          </div>
        </section>

        <section className="landing-cta" aria-labelledby="landing-cta-title">
          <div className="landing-cta-inner">
            <div>
              <p className="eyebrow">Running application</p>
              <h2 id="landing-cta-title">Try the application</h2>
              <p>
                Log in with a staff or patron account to open the catalogue, circulation desk and analytics.
                Patron sign-ups need staff approval.
              </p>
            </div>
            <div className="landing-cta-actions">
              {user ? (
                <>
                  <ButtonLink to="/catalogue" variant="primary">
                    Open catalogue
                  </ButtonLink>
                  <ButtonLink to="/my-library" variant="secondary">
                    My Library
                  </ButtonLink>
                </>
              ) : (
                <>
                  <ButtonLink to="/login" variant="primary">
                    Log in
                  </ButtonLink>
                  <ButtonLink to="/signup" variant="secondary">
                    Create account
                  </ButtonLink>
                </>
              )}
              <ReportDownload />
            </div>
          </div>
        </section>
      </main>

      <footer className="landing-footer">
        <div className="landing-footer-inner">
          <span>Librarian — internship project report · Muhammad Sadique · 31 December 2026</span>
          <div className="landing-footer-links">
            <a href={GITHUB_URL} target="_blank" rel="noreferrer">
              GitHub repository ↗
            </a>
            <Link to="/catalogue">Catalogue</Link>
            <a href="/benchmarks/benchmark_report.html" target="_blank" rel="noreferrer">
              Benchmark report
            </a>
            <Link to="/login">Log in</Link>
            <Link to="/signup">Create account</Link>
          </div>
        </div>
      </footer>
    </div>
  );
}
