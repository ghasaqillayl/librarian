import { useCallback, useEffect, useState, type FormEvent } from 'react';
import { Link, useNavigate, useParams } from 'react-router-dom';
import Cover from '../components/Cover';
import {
  checkout,
  deleteBook,
  errorMessage,
  getBook,
  getNeighbors,
  getPath,
  getRecommendations,
  listCopies,
  placeHold,
  recordCoBorrow,
  type Book,
  type Copy,
  type Neighbor,
  type Recommendation,
} from '../api';
import { useAuth } from '../context/AuthContext';

const HALF_LIVES = [30, 90, 180, 365];

export default function BookDetailPage() {
  const params = useParams();
  const navigate = useNavigate();
  const { user, isStaff, isAdmin } = useAuth();
  const id = Number(params.id);
  const validId = Number.isInteger(id) && id > 0;

  const [book, setBook] = useState<Book | null>(null);
  const [neighbors, setNeighbors] = useState<Neighbor[]>([]);
  const [recommendations, setRecommendations] = useState<Recommendation[]>([]);
  const [copies, setCopies] = useState<Copy[]>([]);
  const [halfLife, setHalfLife] = useState(90);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [refreshKey, setRefreshKey] = useState(0);
  const [message, setMessage] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);

  const [otherId, setOtherId] = useState('');
  const [borrowing, setBorrowing] = useState(false);

  const [toId, setToId] = useState('');
  const [path, setPath] = useState<Book[] | null>(null);
  const [pathError, setPathError] = useState<string | null>(null);
  const [pathLoading, setPathLoading] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [patronId, setPatronId] = useState('');

  useEffect(() => {
    if (!validId) {
      setLoading(false);
      setError('Invalid book id.');
      return;
    }
    let cancelled = false;
    setLoading(true);
    setError(null);
    Promise.all([getBook(id), getNeighbors(id), getRecommendations(id, 2, 10, halfLife)])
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
  }, [id, validId, refreshKey, halfLife]);

  const loadCopies = useCallback(async () => {
    if (!isStaff || !validId) return;
    try {
      const res = await listCopies({ book_id: id, limit: 50 });
      setCopies(res.items);
    } catch {
      setCopies([]);
    }
  }, [id, isStaff, validId]);

  useEffect(() => {
    void loadCopies();
  }, [loadCopies, refreshKey]);

  async function handleCoBorrow(event: FormEvent) {
    event.preventDefault();
    setActionError(null);
    setMessage(null);
    const other = Number(otherId);
    if (!Number.isInteger(other) || other <= 0) {
      setActionError('Enter a valid book id.');
      return;
    }
    setBorrowing(true);
    try {
      const edge = await recordCoBorrow(id, other);
      setMessage(`Recorded co-borrow #${edge.a} ↔ #${edge.b} (score ${edge.score.toFixed(2)}).`);
      setOtherId('');
      setRefreshKey((k) => k + 1);
    } catch (err) {
      setActionError(errorMessage(err));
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
    setActionError(null);
    try {
      await deleteBook(id);
      void navigate('/');
    } catch (err) {
      setActionError(errorMessage(err));
      setDeleting(false);
    }
  }

  async function handleHold() {
    setActionError(null);
    setMessage(null);
    try {
      const hold = await placeHold(id);
      setMessage(
        hold.status === 'ready'
          ? `Hold placed — copy reserved for pickup until ${new Date(hold.expires_at ?? '').toLocaleDateString()}.`
          : `Hold placed — queue position ${hold.position}.`,
      );
    } catch (err) {
      setActionError(errorMessage(err));
    }
  }

  async function handleCheckout() {
    setActionError(null);
    setMessage(null);
    const patron = Number(patronId);
    if (!Number.isInteger(patron) || patron <= 0) {
      setActionError('Enter a valid patron id.');
      return;
    }
    try {
      const result = await checkout({ patron_id: patron, book_id: id });
      setMessage(
        `Checked out "${result.loan.book_title}" to ${result.loan.patron_name}; due ${new Date(result.loan.due_at).toLocaleDateString()}.`,
      );
      setRefreshKey((k) => k + 1);
    } catch (err) {
      setActionError(errorMessage(err));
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

      <header className="page-header book-header">
        <div className="book-heading">
          <Cover coverId={book.cover_id} size="M" className="cover-large" alt={`Cover of ${book.title}`} />
          <div>
            <h1>{book.title}</h1>
            <p className="muted">
              by {book.author} · <span className="mono">{book.isbn}</span> · book #{book.id}
            </p>
            <p className="muted">
              {book.publish_year ? `Published ${book.publish_year}` : 'Publication year unknown'}
              {book.language ? ` · Language ${book.language}` : ''}
              {book.publisher ? ` · ${book.publisher}` : ''}
            </p>
            <div className="chips" style={{ marginTop: '0.4rem' }}>
              {book.genres.map((g) => (
                <span key={g} className="badge">
                  {g}
                </span>
              ))}
              <span className={book.available_copies > 0 ? 'badge status-approved' : 'badge status-suspended'}>
                {book.available_copies}/{book.total_copies} copies available
              </span>
            </div>
          </div>
        </div>
        <div className="actions">
          {user?.role === 'patron' && (
            <button type="button" className="button primary" onClick={() => void handleHold()}>
              Place hold
            </button>
          )}
          {isStaff && (
            <button type="button" className="button danger" onClick={() => void handleDelete()} disabled={deleting}>
              {deleting ? 'Deleting…' : 'Delete book'}
            </button>
          )}
        </div>
      </header>

      {actionError && <p className="state error-text">{actionError}</p>}
      {message && <p className="state success-text">{message}</p>}

      {book.subjects.length > 0 && (
        <div className="panel">
          <h2>Subjects</h2>
          <div className="chips">
            {book.subjects.slice(0, 16).map((s) => (
              <span key={s} className="chip">
                {s}
              </span>
            ))}
          </div>
        </div>
      )}

      <div className="panel">
        <h2>Copies ({copies.length || book.total_copies})</h2>
        {isStaff ? (
          copies.length === 0 ? (
            <p className="muted">No physical copies recorded for this book.</p>
          ) : (
            <div className="table-wrap">
              <table className="table">
                <thead>
                  <tr>
                    <th>Copy</th>
                    <th>Barcode</th>
                    <th>Shelf</th>
                    <th>Condition</th>
                    <th>Status</th>
                    <th>Active loan</th>
                  </tr>
                </thead>
                <tbody>
                  {copies.map((copy) => (
                    <tr key={copy.id}>
                      <td className="muted">{copy.id}</td>
                      <td className="mono">{copy.barcode}</td>
                      <td>{copy.shelf}</td>
                      <td>{copy.condition}</td>
                      <td>
                        <span className={`badge status-${copy.status === 'available' ? 'approved' : 'pending'}`}>
                          {copy.status}
                        </span>
                      </td>
                      <td>{copy.active_loan_id ? `#${copy.active_loan_id}` : '—'}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )
        ) : (
          <p className="muted">
            {book.available_copies} of {book.total_copies} copies currently available.
          </p>
        )}
        {isStaff && (
          <div className="inline-form" style={{ marginTop: '0.75rem', maxWidth: 420 }}>
            <input
              value={patronId}
              onChange={(e) => setPatronId(e.target.value)}
              placeholder="Patron id to check out this book"
              inputMode="numeric"
            />
            <button type="button" className="button primary" onClick={() => void handleCheckout()}>
              Quick checkout
            </button>
          </div>
        )}
      </div>

      <div className="grid two">
        <div className="panel">
          <h2>Co-borrow neighbours</h2>
          {neighbors.length === 0 ? (
            <p className="muted">No real co-borrow history for this book yet.</p>
          ) : (
            <ul className="list">
              {neighbors.map(({ book: neighbor, weight, score, last_coborrow_at }) => (
                <li key={neighbor.id}>
                  <Link to={`/books/${neighbor.id}`}>
                    {neighbor.title} <span className="muted">#{neighbor.id}</span>
                  </Link>
                  <span className="badge">
                    score {score.toFixed(2)} · ×{weight}
                    {last_coborrow_at ? ` · ${new Date(last_coborrow_at).toLocaleDateString()}` : ''}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </div>

        <div className="panel">
          <div className="panel-head">
            <h2>Recommendations</h2>
            <select value={halfLife} onChange={(e) => setHalfLife(Number(e.target.value))} aria-label="Recency half-life">
              {HALF_LIVES.map((h) => (
                <option key={h} value={h}>
                  half-life {h}d
                </option>
              ))}
            </select>
          </div>
          {recommendations.length === 0 ? (
            <p className="muted">No recommendations yet — real co-borrows build the graph.</p>
          ) : (
            <ul className="list">
              {recommendations.map(({ book: rec, distance, score, last_coborrow_at }) => (
                <li key={rec.id}>
                  <Link to={`/books/${rec.id}`}>
                    {rec.title} <span className="muted">#{rec.id}</span>
                  </Link>
                  <span className="badge">
                    dist {distance.toFixed(2)}
                    {score > 0 ? ` · score ${score.toFixed(2)}` : ''}
                    {last_coborrow_at ? ` · ${new Date(last_coborrow_at).toLocaleDateString()}` : ''}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>

      <div className="grid two">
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

        {isAdmin && (
          <div className="panel">
            <h2>Manual co-borrow override (admin)</h2>
            <p className="muted">
              Legacy admin-only override; normal co-borrow edges are created automatically from real loans.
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
          </div>
        )}
      </div>
    </section>
  );
}
