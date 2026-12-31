import { useEffect, useState } from 'react';
import { errorMessage, getStats, type StatsResponse } from '../api';

export default function StatsPage() {
  const [stats, setStats] = useState<StatsResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    getStats()
      .then((response) => {
        if (!cancelled) setStats(response);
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
  }, []);

  return (
    <section>
      <header className="page-header">
        <div>
          <h1>Stats</h1>
          <p className="muted">SQLite row counts and in-memory structure sizes.</p>
        </div>
      </header>

      {loading && <p className="state">Loading stats…</p>}
      {error && <p className="state error-text">{error}</p>}
      {stats && (
        <>
          <h2>SQLite</h2>
          <div className="grid stats-grid">
            <StatCard label="Books" value={stats.db_books} />
            <StatCard label="Co-borrow edges" value={stats.db_edges} />
          </div>

          <h2>In-memory structures</h2>
          <div className="grid stats-grid">
            <StatCard label="Books" value={stats.catalog.books} />
            <StatCard label="ISBN entries" value={stats.catalog.isbns} />
            <StatCard label="Trie titles" value={stats.catalog.titles} />
            <StatCard label="AVL nodes" value={stats.catalog.avl_len} />
            <StatCard label="AVL height" value={stats.catalog.avl_height} />
            <StatCard label="Graph nodes" value={stats.catalog.graph_nodes} />
            <StatCard label="Graph edges" value={stats.catalog.graph_edges} />
            <StatCard
              label="Hash load factor"
              value={stats.catalog.hash_load_factor.toFixed(4)}
            />
            <StatCard label="Inverted-index books" value={stats.catalog.inverted_terms} />
            <StatCard label="Recommendation cache" value={stats.catalog.recommendation_cache_len} />
          </div>
        </>
      )}
    </section>
  );
}

function StatCard({ label, value }: { label: string; value: number | string }) {
  return (
    <div className="panel stat-card">
      <span className="stat-value">{value}</span>
      <span className="muted">{label}</span>
    </div>
  );
}
