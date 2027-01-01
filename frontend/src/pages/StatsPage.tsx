import { useEffect, useState } from 'react';
import { errorMessage, getStats, type StatsResponse } from '../api';
import { ButtonLink } from '../components/ui/Button';
import Notice from '../components/ui/Notice';
import PageHeader from '../components/ui/PageHeader';
import { useAuth } from '../context/AuthContext';

export default function StatsPage() {
  const { isStaff } = useAuth();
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
      <PageHeader
        title="System stats"
        subtitle="SQLite row counts and in-memory structure sizes."
        actions={
          isStaff ? (
            <ButtonLink to="/analytics" variant="secondary">
              Analytics
            </ButtonLink>
          ) : undefined
        }
      />

      {loading && <p className="state">Loading stats…</p>}
      {error && <Notice tone="error">{error}</Notice>}
      {stats && (
        <>
          <p className="eyebrow section-title">SQLite</p>
          <div className="stat-grid">
            <Kpi label="Books" value={stats.db_books} tone="catalogue" />
            <Kpi label="Co-borrow edges" value={stats.db_edges} tone="catalogue" />
          </div>

          <p className="eyebrow section-title">In-memory structures</p>
          <div className="stat-grid">
            <Kpi label="Books" value={stats.catalog.books} tone="insights" />
            <Kpi label="ISBN entries" value={stats.catalog.isbns} tone="insights" />
            <Kpi label="Trie titles" value={stats.catalog.titles} tone="insights" />
            <Kpi label="AVL nodes" value={stats.catalog.avl_len} tone="insights" />
            <Kpi label="AVL height" value={stats.catalog.avl_height} tone="insights" />
            <Kpi label="Graph nodes" value={stats.catalog.graph_nodes} tone="insights" />
            <Kpi label="Graph edges" value={stats.catalog.graph_edges} tone="insights" />
            <Kpi label="Hash load factor" value={stats.catalog.hash_load_factor.toFixed(4)} tone="insights" />
            <Kpi label="Inverted-index books" value={stats.catalog.inverted_terms} tone="insights" />
            <Kpi label="Recommendation cache" value={stats.catalog.recommendation_cache_len} tone="insights" />
          </div>
        </>
      )}
    </section>
  );
}

function Kpi({ label, value, tone }: { label: string; value: number | string; tone: string }) {
  return (
    <div className={`kpi kpi-${tone}`}>
      <span className="kpi-label">{label}</span>
      <span className="kpi-value">{value}</span>
    </div>
  );
}
