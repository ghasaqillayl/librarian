import { useState, type FormEvent } from 'react';
import { Link } from 'react-router-dom';
import { errorMessage, rangeBooks, type Book } from '../api';
import BookTable from '../components/BookTable';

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
      <header className="page-header">
        <div>
          <h1>Range browse</h1>
          <p className="muted">Inclusive title range, powered by the AVL tree.</p>
        </div>
      </header>

      <form className="panel form-row" onSubmit={handleSubmit} noValidate>
        <label>
          From title
          <input value={lo} onChange={(event) => setLo(event.target.value)} placeholder="dune" />
        </label>
        <label>
          To title
          <input value={hi} onChange={(event) => setHi(event.target.value)} placeholder="dune z" />
        </label>
        <label className="narrow">
          Limit
          <input
            type="number"
            min={1}
            value={limit}
            onChange={(event) => setLimit(event.target.value)}
            placeholder="optional"
          />
        </label>
        <button type="submit" className="button primary" disabled={loading}>
          {loading ? 'Searching…' : 'Search range'}
        </button>
      </form>

      {error && <p className="state error-text">{error}</p>}
      {loading && <p className="state">Loading…</p>}
      {!loading && books && books.length === 0 && (
        <p className="state muted">No books in that range. Try lowercase bounds like “a” to “z”.</p>
      )}
      {!loading && books && books.length > 0 && (
        <>
          <p className="muted">
            {books.length} result{books.length === 1 ? '' : 's'} —{' '}
            <Link to="/">back to catalogue</Link>
          </p>
          <BookTable books={books} showAuthor />
        </>
      )}
    </section>
  );
}
