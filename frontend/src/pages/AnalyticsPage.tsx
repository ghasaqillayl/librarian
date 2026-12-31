import { useEffect, useState } from 'react';
import { Link } from 'react-router-dom';
import { errorMessage, getAnalytics, getRecentCoborrows, type Analytics, type RecentCoborrow } from '../api';

export default function AnalyticsPage() {
  const [days, setDays] = useState(30);
  const [data, setData] = useState<Analytics | null>(null);
  const [recent, setRecent] = useState<RecentCoborrow[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    Promise.all([getAnalytics(days), getRecentCoborrows(days)])
      .then(([analytics, coborrows]) => {
        if (cancelled) return;
        setData(analytics);
        setRecent(coborrows);
      })
      .catch((err) => {
        if (!cancelled) setError(errorMessage(err));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [days]);

  return (
    <section>
      <header className="page-header">
        <div>
          <h1>Analytics</h1>
          <p className="muted">Circulation, inventory and patron activity from live SQLite data.</p>
        </div>
        <div className="actions">
          {[30, 90, 365].map((d) => (
            <button key={d} type="button" className={days === d ? 'button active' : 'button'} onClick={() => setDays(d)}>
              {d} days
            </button>
          ))}
        </div>
      </header>

      {loading && <p className="state">Loading analytics…</p>}
      {error && <p className="state error-text">{error}</p>}

      {!loading && data && (
        <>
          <div className="grid stats-grid">
            <Stat label="Books" value={data.overview.books} />
            <Stat label="Copies" value={data.overview.copies} />
            <Stat label="Available copies" value={data.overview.available_copies} />
            <Stat label="Active loans" value={data.overview.active_loans} />
            <Stat label="Overdue loans" value={data.overview.overdue_loans} danger={data.overview.overdue_loans > 0} />
            <Stat label="Approved patrons" value={data.overview.approved_patrons} />
            <Stat label="Pending approvals" value={data.overview.pending_patrons} />
            <Stat label="Active holds" value={data.overview.active_holds} />
            <Stat label="Unpaid fines" value={`£${data.overview.unpaid_fines.toFixed(2)}`} />
            <Stat label="Co-borrow edges" value={data.overview.coborrow_edges} />
            <Stat label="Availability" value={`${data.inventory.availability_rate}%`} />
            <Stat label="Shelves" value={data.inventory.shelves} />
          </div>

          <div className="panel">
            <h2>Circulation over the last {data.days} days</h2>
            <TimeseriesChart points={data.timeseries} />
          </div>

          <div className="grid two">
            <div className="panel">
              <h2>Top borrowed books</h2>
              {data.top_books.length === 0 ? (
                <p className="muted">No loans in this period.</p>
              ) : (
                <ul className="list">
                  {data.top_books.map((book) => (
                    <li key={book.id}>
                      <Link to={`/books/${book.id}`}>
                        {book.title} <span className="muted">· {book.author}</span>
                      </Link>
                      <span className="badge">{book.loans} loans</span>
                    </li>
                  ))}
                </ul>
              )}
            </div>
            <div className="panel">
              <h2>Top authors</h2>
              <Bars items={data.top_authors} />
            </div>
          </div>

          <div className="grid two">
            <div className="panel">
              <h2>Loans by genre</h2>
              <Bars items={data.by_genre} />
            </div>
            <div className="panel">
              <h2>Loans by language</h2>
              <Bars items={data.by_language} />
            </div>
          </div>

          <div className="grid two">
            <div className="panel">
              <h2>Inventory by condition</h2>
              <Bars items={data.inventory.by_condition} />
            </div>
            <div className="panel">
              <h2>Inventory by status</h2>
              <Bars items={data.inventory.by_status} />
            </div>
          </div>

          <div className="grid two">
            <div className="panel">
              <h2>Most active patrons</h2>
              <Bars items={data.patron_activity.top_patrons} />
            </div>
            <div className="panel">
              <h2>Recent co-borrows (decayed score)</h2>
              {recent.length === 0 ? (
                <p className="muted">No co-borrows in this period.</p>
              ) : (
                <ul className="list">
                  {recent.slice(0, 10).map((edge) => (
                    <li key={`${edge.a}-${edge.b}`}>
                      <span>
                        <Link to={`/books/${edge.a}`}>{edge.title_a}</Link>
                        {' ↔ '}
                        <Link to={`/books/${edge.b}`}>{edge.title_b}</Link>
                      </span>
                      <span className="badge">score {edge.score.toFixed(2)} · ×{edge.weight}</span>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          </div>
        </>
      )}
    </section>
  );
}

function Stat({ label, value, danger }: { label: string; value: number | string; danger?: boolean }) {
  return (
    <div className="panel stat-card">
      <span className="muted small">{label}</span>
      <span className={danger ? 'stat-value error-text' : 'stat-value'}>{value}</span>
    </div>
  );
}

function Bars({ items }: { items: { label: string; count: number }[] }) {
  if (items.length === 0) return <p className="muted">No data yet.</p>;
  const max = Math.max(...items.map((i) => i.count), 1);
  return (
    <ul className="bars">
      {items.map((item) => (
        <li key={item.label}>
          <span className="bar-label" title={item.label}>
            {item.label}
          </span>
          <span className="bar-track">
            <span className="bar-fill" style={{ width: `${(item.count / max) * 100}%` }} />
          </span>
          <span className="bar-count">{item.count}</span>
        </li>
      ))}
    </ul>
  );
}

function TimeseriesChart({ points }: { points: Analytics['timeseries'] }) {
  if (points.length === 0) return <p className="muted">No data yet.</p>;
  const width = 720;
  const height = 180;
  const pad = 24;
  const max = Math.max(...points.flatMap((p) => [p.checkouts, p.returns]), 1);
  const stepX = points.length > 1 ? (width - pad * 2) / (points.length - 1) : 0;
  const y = (v: number) => height - pad - (v / max) * (height - pad * 2);
  const line = (key: 'checkouts' | 'returns') =>
    points.map((p, i) => `${i === 0 ? 'M' : 'L'} ${pad + i * stepX},${y(p[key])}`).join(' ');
  return (
    <div className="chart-wrap">
      <svg viewBox={`0 0 ${width} ${height}`} className="chart" role="img" aria-label="Daily checkouts and returns">
        <line x1={pad} y1={height - pad} x2={width - pad} y2={height - pad} stroke="#e5e7eb" />
        <line x1={pad} y1={pad} x2={pad} y2={height - pad} stroke="#e5e7eb" />
        <path d={line('checkouts')} fill="none" stroke="#2563eb" strokeWidth="2" />
        <path d={line('returns')} fill="none" stroke="#15803d" strokeWidth="2" />
        <text x={pad} y={pad - 8} fontSize="11" fill="#2563eb">checkouts</text>
        <text x={pad + 70} y={pad - 8} fontSize="11" fill="#15803d">returns</text>
        <text x={pad} y={height - 6} fontSize="10" fill="#6b7280">{points[0]?.day}</text>
        <text x={width - pad - 64} y={height - 6} fontSize="10" fill="#6b7280">
          {points[points.length - 1]?.day}
        </text>
        <text x={4} y={pad + 4} fontSize="10" fill="#6b7280">{max}</text>
      </svg>
    </div>
  );
}
