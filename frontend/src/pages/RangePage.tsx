import { useState, type FormEvent } from 'react';
import { errorMessage, rangeBooks, type Book } from '../api';
import BookTable from '../components/BookTable';
import { Button } from '../components/ui/Button';
import Notice from '../components/ui/Notice';
import PageHeader from '../components/ui/PageHeader';

export default function RangePage() {
  const [lo, setLo] = useState('');
  const [hi, setHi] = useState('');
  const [limit, setLimit] = useState('');
  const [books, setBooks] = useState<Book[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    if (!lo.trim() || !hi.trim()) {
      setError('Enter both a lower and an upper title bound.');
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const parsedLimit = limit.trim() ? Number(limit) : undefined;
      if (parsedLimit !== undefined && (!Number.isInteger(parsedLimit) || parsedLimit < 1)) {
        setError('Limit must be a positive whole number.');
        setBooks(null);
        return;
      }
      setBooks(await rangeBooks(lo.trim(), hi.trim(), parsedLimit));
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }

  return (
    <section>
      <PageHeader title="Title range" subtitle="Inclusive title range from the AVL tree." />

      <form className="filter-bar" onSubmit={handleSubmit} noValidate>
        <div className="filter-row">
          <label className="field">
            From title
            <input value={lo} onChange={(event) => setLo(event.target.value)} placeholder="dune" />
          </label>
          <label className="field">
            To title
            <input value={hi} onChange={(event) => setHi(event.target.value)} placeholder="dune z" />
          </label>
          <label className="field field-tiny">
            Limit
            <input
              type="number"
              min={1}
              value={limit}
              onChange={(event) => setLimit(event.target.value)}
              placeholder="optional"
            />
          </label>
          <div className="filter-actions">
            <Button type="submit" variant="primary" disabled={loading}>
              {loading ? 'Searching…' : 'Show range'}
            </Button>
          </div>
        </div>
      </form>

      {error && <Notice tone="error">{error}</Notice>}
      {loading && <p className="state">Loading…</p>}
      {!loading && books && (
        <>
          {books.length > 0 && (
            <p className="toolbar-summary">
              {books.length} result{books.length === 1 ? '' : 's'}
            </p>
          )}
          <BookTable books={books} showAuthor />
        </>
      )}
    </section>
  );
}
