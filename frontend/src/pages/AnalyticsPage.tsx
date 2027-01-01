import { useEffect, useState } from 'react';
import { Link } from 'react-router-dom';
import Notice from '../components/ui/Notice';
import PageHeader from '../components/ui/PageHeader';
import Tag from '../components/ui/Tag';
import { errorMessage, getAnalytics, getRecentCoborrows, type Analytics, type RecentCoborrow } from '../api';

const RANGES = [30, 90, 365];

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
      <PageHeader
        title="Analytics"
        subtitle="Circulation, inventory and patron activity from live data."
        actions={
          <div className="segmented" role="group" aria-label="Time range">
            {RANGES.map((d) => (
              <button
                key={d}
                type="button"
                className={days === d ? 'segment segment-active' : 'segment'}
                aria-pressed={days === d}
                onClick={() => setDays(d)}
              >
                {d} days
              </button>
            ))}
          </div>
        }
      />

      {loading && <p className="state">Loading analytics…</p>}
      {error && <Notice tone="error">{error}</Notice>}

      {!loading && data && (
        <>
          <div className="stat-grid">
            <Kpi label="Books" value={data.overview.books} tone="catalogue" />
            <Kpi label="Copies" value={data.overview.copies} tone="catalogue" />
            <Kpi label="Available copies" value={data.overview.available_copies} tone="account" />
            <Kpi label="Active loans" value={data.overview.active_loans} tone="insights" />
            <Kpi
              label="Overdue loans"
              value={data.overview.overdue_loans}
              tone="warn"
              bad={data.overview.overdue_loans > 0}
            />
            <Kpi label="Approved patrons" value={data.overview.approved_patrons} tone="account" />
            <Kpi label="Pending approvals" value={data.overview.pending_patrons} tone="admin" />
            <Kpi label="Active holds" value={data.overview.active_holds} tone="insights" />
            <Kpi
              label="Unpaid fines"
              value={`£${data.overview.unpaid_fines.toFixed(2)}`}
              tone="warn"
              bad={data.overview.unpaid_fines > 0}
            />
            <Kpi label="Co-borrow edges" value={data.overview.coborrow_edges} tone="admin" />
            <Kpi label="Availability" value={`${data.inventory.availability_rate}%`} tone="account" />
            <Kpi label="Shelves" value={data.inventory.shelves} tone="desk" />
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
                      <Tag tone="neutral">{book.loans} loans</Tag>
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
                      <Tag tone="neutral">
                        score {edge.score.toFixed(2)} · ×{edge.weight}
                      </Tag>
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

function Kpi({
  label,
  value,
  tone,
  bad,
}: {
  label: string;
  value: number | string;
  tone: string;
  bad?: boolean;
}) {
  return (
    <div className={`kpi kpi-${tone}`}>
      <span className="kpi-label">{label}</span>
      <span className={bad ? 'kpi-value bad' : 'kpi-value'}>{value}</span>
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
        <line x1={pad} y1={height - pad} x2={width - pad} y2={height - pad} className="chart-axis" />
        <line x1={pad} y1={pad} x2={pad} y2={height - pad} className="chart-axis" />
        <path d={line('checkouts')} className="chart-checkouts" strokeWidth="2" />
        <path d={line('returns')} className="chart-returns" strokeWidth="2" />
        <text x={pad} y={pad - 8} fontSize="11" className="chart-legend-checkouts">
          checkouts
        </text>
        <text x={pad + 70} y={pad - 8} fontSize="11" className="chart-legend-returns">
          returns
        </text>
        <text x={pad} y={height - 6} className="chart-tick">
          {points[0]?.day}
        </text>
        <text x={width - pad - 64} y={height - 6} className="chart-tick">
          {points[points.length - 1]?.day}
        </text>
        <text x={4} y={pad + 4} className="chart-tick">
          {max}
        </text>
      </svg>
    </div>
  );
}
