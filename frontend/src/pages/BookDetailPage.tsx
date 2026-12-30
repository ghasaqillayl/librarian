import { useEffect, useState, type FormEvent } from 'react';
import { Link, useNavigate, useParams } from 'react-router-dom';
import {
  deleteBook,
  errorMessage,
  getBook,
  getNeighbors,
  getPath,
  getRecommendations,
  recordCoBorrow,
  type Book,
  type Neighbor,
  type Recommendation,
} from '../api';

export default function BookDetailPage() {
  const params = useParams();
  const navigate = useNavigate();
  const id = Number(params.id);
  const validId = Number.isInteger(id) && id > 0;

  const [book, setBook] = useState<Book | null>(null);
  const [neighbors, setNeighbors] = useState<Neighbor[]>([]);
  const [recommendations, setRecommendations] = useState<Recommendation[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [refreshKey, setRefreshKey] = useState(0);

  const [otherId, setOtherId] = useState('');
  const [borrowing, setBorrowing] = useState(false);
  const [borrowError, setBorrowError] = useState<string | null>(null);
  const [borrowMessage, setBorrowMessage] = useState<string | null>(null);

  const [toId, setToId] = useState('');
  const [path, setPath] = useState<Book[] | null>(null);
  const [pathError, setPathError] = useState<string | null>(null);
  const [pathLoading, setPathLoading] = useState(false);

  const [deleteError, setDeleteError] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);

  useEffect(() => {
    if (!validId) {
      setLoading(false);
      setError('Invalid book id.');
      return;
    }

    let cancelled = false;
    setLoading(true);
    setError(null);
    Promise.all([
      getBook(id),
      getNeighbors(id),
      getRecommendations(id, 2, 10),
    ])
      .then(([loadedBook, loadedNeighbors, loadedRecommendations]) => {
        if (cancelled) return;
        setBook(loadedBook);
        setNeighbors(loadedNeighbors);
        setRecommendations(loadedRecommendations);
      })
      .catch((err) => {
        if (cancelled) return;
        setBook(null);
        setError(errorMessage(err));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [id, validId, refreshKey]);

  async function handleCoBorrow(event: FormEvent) {
    event.preventDefault();
    setBorrowError(null);
    setBorrowMessage(null);
    const other = Number(otherId);
    if (!Number.isInteger(other) || other <= 0) {
      setBorrowError('Enter a valid book id.');
      return;
    }
    setBorrowing(true);
    try {
      const edge = await recordCoBorrow(id, other);
      setBorrowMessage(
        `Recorded co-borrow between #${edge.a} and #${edge.b} (weight ${edge.weight}).`,
      );
      setOtherId('');
      setRefreshKey((key) => key + 1);
    } catch (err) {
      setBorrowError(errorMessage(err));
    } finally {
      setBorrowing(false);
    }
  }

  async function handlePath(event: FormEvent) {
    event.preventDefault();
    setPathError(null);
    setPath(null);
    const target = Number(toId);
    if (!Number.isInteger(target) || target <= 0) {
      setPathError('Enter a valid target book id.');
      return;
    }
    setPathLoading(true);
    try {
      const response = await getPath(id, target);
      setPath(response.path);
    } catch (err) {
      setPathError(errorMessage(err));
    } finally {
      setPathLoading(false);
    }
  }

  async function handleDelete() {
    if (!window.confirm(`Delete “${book?.title ?? 'this book'}”?`)) return;
    setDeleting(true);
    setDeleteError(null);
    try {
      await deleteBook(id);
      navigate('/');
    } catch (err) {
      setDeleteError(errorMessage(err));
      setDeleting(false);
    }
  }

  if (loading) return <p className="state">Loading book…</p>;
  if (error || !book) {
    return (
      <section>
        <p className="state error-text">{error ?? 'Book not found.'}</p>
        <Link to="/" className="button">
          Back to catalogue
        </Link>
      </section>
    );
  }

  return (
    <section>
      <Link to="/" className="back-link">
        ← Back to catalogue
      </Link>

      <header className="page-header">
        <div>
          <h1>{book.title}</h1>
          <p className="muted">
            by {book.author} · <span className="mono">{book.isbn}</span> · book #{book.id}
          </p>
        </div>
        <button
          type="button"
          className="button danger"
          onClick={handleDelete}
          disabled={deleting}
        >
          {deleting ? 'Deleting…' : 'Delete book'}
        </button>
      </header>
      {deleteError && <p className="state error-text">{deleteError}</p>}

      <div className="grid two">
        <div className="panel">
          <h2>Co-borrow neighbours</h2>
          {neighbors.length === 0 ? (
            <p className="muted">No co-borrow edges recorded for this book yet.</p>
          ) : (
            <ul className="list">
              {neighbors.map(({ book: neighbor, weight }) => (
                <li key={neighbor.id}>
                  <Link to={`/books/${neighbor.id}`}>
                    {neighbor.title} <span className="muted">#{neighbor.id}</span>
                  </Link>
                  <span className="badge">weight {weight}</span>
                </li>
              ))}
            </ul>
          )}
        </div>

        <div className="panel">
          <h2>Recommendations</h2>
          {recommendations.length === 0 ? (
            <p className="muted">No recommendations yet — record a co-borrow to build the graph.</p>
          ) : (
            <ul className="list">
              {recommendations.map(({ book: rec, distance }) => (
                <li key={rec.id}>
                  <Link to={`/books/${rec.id}`}>
                    {rec.title} <span className="muted">#{rec.id}</span>
                  </Link>
                  <span className="badge">distance {distance.toFixed(2)}</span>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>

      <div className="grid two">
        <div className="panel">
          <h2>Record a co-borrow</h2>
          <p className="muted">
            Enter the id of another book checked out at the same time as this one.
          </p>
          <form className="inline-form" onSubmit={handleCoBorrow} noValidate>
            <input
              type="number"
              min={1}
              value={otherId}
              onChange={(event) => setOtherId(event.target.value)}
              placeholder="Other book id"
              aria-label="Other book id"
            />
            <button type="submit" className="button primary" disabled={borrowing}>
              {borrowing ? 'Saving…' : 'Record co-borrow'}
            </button>
          </form>
          {borrowError && <p className="error-text">{borrowError}</p>}
          {borrowMessage && <p className="success-text">{borrowMessage}</p>}
        </div>

        <div className="panel">
          <h2>Shortest path</h2>
          <p className="muted">Find the shortest co-borrow chain from this book to another.</p>
          <form className="inline-form" onSubmit={handlePath} noValidate>
            <input
              type="number"
              min={1}
              value={toId}
              onChange={(event) => setToId(event.target.value)}
              placeholder="Target book id"
              aria-label="Target book id"
            />
            <button type="submit" className="button primary" disabled={pathLoading}>
              {pathLoading ? 'Searching…' : 'Find path'}
            </button>
          </form>
          {pathError && <p className="error-text">{pathError}</p>}
          {path && (
            <p className="path-result">
              {path.map((step, index) => (
                <span key={step.id}>
                  {index > 0 && <span className="muted"> → </span>}
                  <Link to={`/books/${step.id}`}>{step.title}</Link>
                </span>
              ))}
            </p>
          )}
        </div>
      </div>
    </section>
  );
}
