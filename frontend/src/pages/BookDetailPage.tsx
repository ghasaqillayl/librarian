import { useCallback, useEffect, useState, type FormEvent } from 'react';
import { Link, useNavigate, useParams } from 'react-router-dom';
import Cover from '../components/Cover';
import { Button } from '../components/ui/Button';
import Notice from '../components/ui/Notice';
import Tag, { type TagTone } from '../components/ui/Tag';
import {
  checkout,
  deleteBook,
  errorMessage,
  getBook,
  getNeighbors,
  getPath,
  getRecommendations,
  listCopies,
  listUsers,
  placeHold,
  recordCoBorrow,
  type Book,
  type Copy,
  type Neighbor,
  type Recommendation,
  type User,
} from '../api';
import { useAuth } from '../context/AuthContext';

const HALF_LIVES = [30, 90, 180, 365];

function copyTone(status: string): TagTone {
  if (status === 'available') return 'ok';
  if (status === 'lost' || status === 'repair') return 'bad';
  return 'warn';
}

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
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [deleting, setDeleting] = useState(false);

  const [patronQuery, setPatronQuery] = useState('');
  const [patrons, setPatrons] = useState<User[]>([]);
  const [patron, setPatron] = useState<User | null>(null);
  const [checkingOut, setCheckingOut] = useState(false);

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

  useEffect(() => {
    const q = patronQuery.trim();
    if (!q || patron) {
      setPatrons([]);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      listUsers({ role: 'patron', status: 'approved', q, limit: 6 })
        .then((res) => {
          if (!cancelled) setPatrons(res.items);
        })
        .catch(() => {
          if (!cancelled) setPatrons([]);
        });
    }, 200);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [patronQuery, patron]);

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
    setDeleting(true);
    setActionError(null);
    try {
      await deleteBook(id);
      void navigate('/catalogue');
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
    if (!patron) {
      setActionError('Select an approved patron first.');
      return;
    }
    setCheckingOut(true);
    try {
      const result = await checkout({ patron_id: patron.id, book_id: id });
      setMessage(
        `Checked out "${result.loan.book_title}" to ${result.loan.patron_name}; due ${new Date(result.loan.due_at).toLocaleDateString()}.`,
      );
      setPatron(null);
      setPatronQuery('');
      setRefreshKey((k) => k + 1);
    } catch (err) {
      setActionError(errorMessage(err));
    } finally {
      setCheckingOut(false);
    }
  }

  if (loading) return <p className="state">Loading book…</p>;
  if (error || !book) {
    return (
      <section>
        <Notice tone="error">{error ?? 'Book not found.'}</Notice>
        <Link to="/catalogue" className="btn btn-secondary">
          Back to catalogue
        </Link>
      </section>
    );
  }

  return (
    <section>
      <Link to="/catalogue" className="back-link">
        ← Back to catalogue
      </Link>

      <header className="page-header">
        <div className="book-heading">
          <Cover
            coverId={book.cover_id}
            size="M"
            className="cover-large"
            alt={`Cover of ${book.title}`}
            title={book.title}
          />
          <div>
            <h1>{book.title}</h1>
            <div className="book-meta">
              <span>by {book.author}</span>
              <span className="mono">{book.isbn}</span>
              <span>Book #{book.id}</span>
            </div>
            <div className="book-meta">
              <span>{book.publish_year ? `Published ${book.publish_year}` : 'Publication year unknown'}</span>
              {book.language && <span>Language {book.language}</span>}
              {book.publisher && <span>{book.publisher}</span>}
            </div>
            <div className="book-tags">
              {book.genres.map((g) => (
                <Tag key={g} tone="neutral">
                  {g}
                </Tag>
              ))}
              <Tag tone={book.available_copies > 0 ? 'ok' : 'bad'}>
                {book.available_copies}/{book.total_copies} copies available
              </Tag>
            </div>
          </div>
        </div>
        <div className="page-actions">
          {user?.role === 'patron' && (
            <Button variant="primary" onClick={() => void handleHold()}>
              Place hold
            </Button>
          )}
          {isStaff && (
            <a href="#copies" className="btn btn-primary">
              Check out
            </a>
          )}
        </div>
      </header>

      {actionError && <Notice tone="error">{actionError}</Notice>}
      {message && <Notice tone="success">{message}</Notice>}

      {book.subjects.length > 0 && (
        <div className="panel">
          <h2 className="section-title">Subjects</h2>
          <div className="chips">
            {book.subjects.slice(0, 16).map((s) => (
              <span key={s} className="chip">
                {s}
              </span>
            ))}
          </div>
        </div>
      )}

      <div className="panel panel-bleed" id="copies">
        <div className="panel-head">
          <h2>Copies ({copies.length || book.total_copies})</h2>
        </div>
        {isStaff ? (
          <>
            {copies.length === 0 ? (
              <p className="panel-body muted">No physical copies recorded for this book.</p>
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
                        <td className="muted num">{copy.id}</td>
                        <td className="mono">{copy.barcode}</td>
                        <td>{copy.shelf}</td>
                        <td>{copy.condition}</td>
                        <td>
                          <Tag tone={copyTone(copy.status)}>{copy.status}</Tag>
                        </td>
                        <td>{copy.active_loan_id ? `#${copy.active_loan_id}` : '—'}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
            <div className="panel-body">
              <h3 className="section-title">Quick checkout</h3>
              <div className="form-stack">
                {patron ? (
                  <div className="selected-card">
                    <span>
                      <strong>{patron.display_name}</strong>{' '}
                      <span className="muted small">
                        &lt;{patron.email}&gt; · {patron.card_number ?? 'no card'}
                      </span>
                    </span>
                    <Button variant="ghost" size="sm" onClick={() => setPatron(null)}>
                      Change
                    </Button>
                  </div>
                ) : (
                  <label className="field">
                    Patron
                    <input
                      value={patronQuery}
                      onChange={(e) => setPatronQuery(e.target.value)}
                      placeholder="Search by name, email or card number"
                    />
                  </label>
                )}
                {!patron && patrons.length > 0 && (
                  <ul className="picker">
                    {patrons.map((p) => (
                      <li key={p.id}>
                        <button
                          type="button"
                          onClick={() => {
                            setPatron(p);
                            setPatrons([]);
                          }}
                        >
                          {p.display_name}{' '}
                          <span className="muted">
                            &lt;{p.email}&gt; · {p.card_number ?? 'no card'}
                          </span>
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
                <div className="form-actions">
                  <Button variant="primary" onClick={() => void handleCheckout()} disabled={checkingOut || !patron}>
                    {checkingOut ? 'Checking out…' : 'Check out'}
                  </Button>
                </div>
              </div>
              <p className="hint">Loan period is 14 days. Copies are picked automatically.</p>
            </div>
          </>
        ) : (
          <p className="panel-body muted">
            {book.available_copies} of {book.total_copies} copies currently available.
          </p>
        )}
      </div>

      <div className="grid two">
        <div className="panel">
          <h2 className="section-title">Co-borrow neighbours</h2>
          {neighbors.length === 0 ? (
            <p className="muted">No real co-borrow history for this book yet.</p>
          ) : (
            <ul className="list">
              {neighbors.map(({ book: neighbor, weight, score, last_coborrow_at }) => (
                <li key={neighbor.id}>
                  <Link to={`/books/${neighbor.id}`}>
                    {neighbor.title} <span className="muted">#{neighbor.id}</span>
                  </Link>
                  <Tag tone="neutral">
                    score {score.toFixed(2)} · ×{weight}
                    {last_coborrow_at ? ` · ${new Date(last_coborrow_at).toLocaleDateString()}` : ''}
                  </Tag>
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
                  <Tag tone="neutral">
                    dist {distance.toFixed(2)}
                    {score > 0 ? ` · score ${score.toFixed(2)}` : ''}
                    {last_coborrow_at ? ` · ${new Date(last_coborrow_at).toLocaleDateString()}` : ''}
                  </Tag>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>

      <div className="grid two">
        <div className="panel">
          <h2 className="section-title">Shortest path</h2>
          <p className="muted small">Find the shortest co-borrow chain from this book to another.</p>
          <form className="inline-form" onSubmit={handlePath} noValidate>
            <input
              type="number"
              min={1}
              value={toId}
              onChange={(event) => setToId(event.target.value)}
              placeholder="Target book id"
              aria-label="Target book id"
            />
            <Button type="submit" variant="primary" disabled={pathLoading}>
              {pathLoading ? 'Searching…' : 'Find path'}
            </Button>
          </form>
          {pathError && <p className="error-text small">{pathError}</p>}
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
            <h2 className="section-title">Manual co-borrow override</h2>
            <p className="muted small">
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
              <Button type="submit" variant="secondary" disabled={borrowing}>
                {borrowing ? 'Saving…' : 'Record co-borrow'}
              </Button>
            </form>
          </div>
        )}
      </div>

      {isStaff && (
        <div className="danger-zone">
          <div>
            <h2>Danger zone</h2>
            <p>Deleting this book removes it from the catalogue and circulation history.</p>
          </div>
          {confirmDelete ? (
            <div className="actions">
              <Button variant="danger-solid" onClick={() => void handleDelete()} disabled={deleting}>
                {deleting ? 'Deleting…' : 'Confirm delete'}
              </Button>
              <Button variant="ghost" onClick={() => setConfirmDelete(false)} disabled={deleting}>
                Cancel
              </Button>
            </div>
          ) : (
            <Button variant="danger" onClick={() => setConfirmDelete(true)}>
              Delete book
            </Button>
          )}
        </div>
      )}
    </section>
  );
}
