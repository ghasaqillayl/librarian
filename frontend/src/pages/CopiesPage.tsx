import { useCallback, useEffect, useState, type FormEvent } from 'react';
import { Link } from 'react-router-dom';
import {
  createCopy,
  errorMessage,
  listCopies,
  updateCopy,
  type Copy,
} from '../api';

const PAGE_SIZE = 25;
const CONDITIONS = ['new', 'good', 'fair', 'poor', 'damaged'];
const STATUSES = ['available', 'loaned', 'on_hold', 'lost', 'repair'];

export default function CopiesPage() {
  const [items, setItems] = useState<Copy[]>([]);
  const [total, setTotal] = useState(0);
  const [offset, setOffset] = useState(0);
  const [query, setQuery] = useState('');
  const [status, setStatus] = useState('');
  const [condition, setCondition] = useState('');
  const [onlyAvailable, setOnlyAvailable] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  const [showAdd, setShowAdd] = useState(false);
  const [newBookId, setNewBookId] = useState('');
  const [newBarcode, setNewBarcode] = useState('');
  const [newShelf, setNewShelf] = useState('');
  const [newCondition, setNewCondition] = useState('good');

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await listCopies({
        q: query.trim() || undefined,
        status: status || undefined,
        condition: condition || undefined,
        available: onlyAvailable ? true : undefined,
        offset,
        limit: PAGE_SIZE,
      });
      setItems(res.items);
      setTotal(res.total);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [query, status, condition, onlyAvailable, offset]);

  useEffect(() => {
    void load();
  }, [load]);

  async function handleUpdate(copy: Copy, patch: { status?: string; condition?: string }) {
    setError(null);
    setMessage(null);
    try {
      await updateCopy(copy.id, patch);
      setMessage(`Updated copy ${copy.barcode}.`);
      await load();
    } catch (err) {
      setError(errorMessage(err));
    }
  }

  async function handleAdd(event: FormEvent) {
    event.preventDefault();
    setError(null);
    setMessage(null);
    try {
      const created = await createCopy({
        book_id: Number(newBookId),
        barcode: newBarcode.trim(),
        shelf: newShelf.trim(),
        condition: newCondition,
        status: 'available',
      });
      setMessage(`Added copy ${created.barcode} for "${created.book_title}".`);
      setNewBookId('');
      setNewBarcode('');
      setNewShelf('');
      await load();
    } catch (err) {
      setError(errorMessage(err));
    }
  }

  const hasPrev = offset > 0;
  const hasNext = offset + PAGE_SIZE < total;

  return (
    <section>
      <header className="page-header">
        <div>
          <h1>Copies inventory</h1>
          <p className="muted">Real-time physical inventory: availability, shelf, condition and status.</p>
        </div>
        <button type="button" className="button primary" onClick={() => setShowAdd((v) => !v)}>
          {showAdd ? 'Close add form' : 'Add copy'}
        </button>
      </header>

      {showAdd && (
        <form className="panel form-stack" onSubmit={handleAdd} noValidate>
          <h2>Add a physical copy</h2>
          <div className="form-row">
            <label>
              Book id
              <input value={newBookId} onChange={(e) => setNewBookId(e.target.value)} inputMode="numeric" required />
            </label>
            <label>
              Barcode
              <input value={newBarcode} onChange={(e) => setNewBarcode(e.target.value)} required />
            </label>
            <label>
              Shelf
              <input value={newShelf} onChange={(e) => setNewShelf(e.target.value)} required />
            </label>
            <label>
              Condition
              <select value={newCondition} onChange={(e) => setNewCondition(e.target.value)}>
                {CONDITIONS.map((c) => (
                  <option key={c} value={c}>
                    {c}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <div className="actions">
            <button type="submit" className="button primary">
              Save copy
            </button>
          </div>
        </form>
      )}

      <div className="panel">
        <div className="form-row">
          <label>
            Search
            <input
              value={query}
              onChange={(e) => {
                setOffset(0);
                setQuery(e.target.value);
              }}
              placeholder="Barcode, title, author or shelf"
            />
          </label>
          <label className="narrow">
            Status
            <select
              value={status}
              onChange={(e) => {
                setOffset(0);
                setStatus(e.target.value);
              }}
            >
              <option value="">All</option>
              {STATUSES.map((s) => (
                <option key={s} value={s}>
                  {s}
                </option>
              ))}
            </select>
          </label>
          <label className="narrow">
            Condition
            <select
              value={condition}
              onChange={(e) => {
                setOffset(0);
                setCondition(e.target.value);
              }}
            >
              <option value="">All</option>
              {CONDITIONS.map((c) => (
                <option key={c} value={c}>
                  {c}
                </option>
              ))}
            </select>
          </label>
          <label className="checkbox-label">
            <input
              type="checkbox"
              checked={onlyAvailable}
              onChange={(e) => {
                setOffset(0);
                setOnlyAvailable(e.target.checked);
              }}
            />
            Available only
          </label>
        </div>
      </div>

      {error && <p className="state error-text">{error}</p>}
      {message && <p className="state success-text">{message}</p>}

      <div className="table-wrap">
        <table className="table">
          <thead>
            <tr>
              <th>Copy</th>
              <th>Book</th>
              <th>Barcode</th>
              <th>Shelf</th>
              <th>Condition</th>
              <th>Status</th>
              <th>Active loan</th>
            </tr>
          </thead>
          <tbody>
            {items.map((copy) => (
              <tr key={copy.id}>
                <td className="muted">{copy.id}</td>
                <td>
                  <Link to={`/books/${copy.book_id}`}>{copy.book_title}</Link>
                  <div className="muted small">{copy.book_author}</div>
                </td>
                <td className="mono">{copy.barcode}</td>
                <td>{copy.shelf}</td>
                <td>
                  <select
                    value={copy.condition}
                    onChange={(e) => void handleUpdate(copy, { condition: e.target.value })}
                    aria-label={`Condition of copy ${copy.barcode}`}
                  >
                    {CONDITIONS.map((c) => (
                      <option key={c} value={c}>
                        {c}
                      </option>
                    ))}
                  </select>
                </td>
                <td>
                  <select
                    value={copy.status}
                    onChange={(e) => void handleUpdate(copy, { status: e.target.value })}
                    aria-label={`Status of copy ${copy.barcode}`}
                  >
                    {STATUSES.map((s) => (
                      <option key={s} value={s}>
                        {s}
                      </option>
                    ))}
                  </select>
                </td>
                <td>{copy.active_loan_id ? `#${copy.active_loan_id}` : '—'}</td>
              </tr>
            ))}
          </tbody>
        </table>
        {!loading && items.length === 0 && <p className="state muted">No copies match these filters.</p>}
      </div>

      <div className="pagination">
        <button type="button" className="button" disabled={!hasPrev} onClick={() => setOffset(Math.max(0, offset - PAGE_SIZE))}>
          Previous
        </button>
        <span className="muted">
          {items.length === 0 ? 0 : offset + 1}–{offset + items.length} of {total}
        </span>
        <button type="button" className="button" disabled={!hasNext} onClick={() => setOffset(offset + PAGE_SIZE)}>
          Next
        </button>
      </div>
    </section>
  );
}
