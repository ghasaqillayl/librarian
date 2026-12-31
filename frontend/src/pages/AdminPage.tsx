import { useCallback, useEffect, useState, type FormEvent } from 'react';
import {
  approveUser,
  createStaff,
  errorMessage,
  getCacheStatus,
  listStaff,
  listUsers,
  refreshCache,
  reinstateUser,
  rejectUser,
  suspendUser,
  type CacheStatus,
  type User,
} from '../api';
import { useAuth } from '../context/AuthContext';

type Tab = 'pending' | 'users' | 'staff' | 'cache';

export default function AdminPage() {
  const { isAdmin, user: me } = useAuth();
  const [tab, setTab] = useState<Tab>('pending');
  const [pending, setPending] = useState<User[]>([]);
  const [users, setUsers] = useState<User[]>([]);
  const [staff, setStaff] = useState<User[]>([]);
  const [cache, setCache] = useState<CacheStatus | null>(null);
  const [query, setQuery] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      if (tab === 'pending') {
        const result = await listUsers({ status: 'pending', limit: 100 });
        setPending(result.items);
      } else if (tab === 'users') {
        const result = await listUsers({ q: query.trim() || undefined, limit: 100 });
        setUsers(result.items);
      } else if (tab === 'staff') {
        setStaff(await listStaff());
      } else {
        setCache(await getCacheStatus());
      }
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [tab, query]);

  useEffect(() => {
    void load();
  }, [load]);

  async function act(fn: () => Promise<unknown>, success: string) {
    setError(null);
    setMessage(null);
    try {
      await fn();
      setMessage(success);
      await load();
    } catch (err) {
      setError(errorMessage(err));
    }
  }

  async function handleRefresh() {
    setError(null);
    setMessage(null);
    try {
      const status = await refreshCache();
      setCache(status);
      setMessage(`Catalogue cache refreshed at ${formatTime(status.last_refresh)}.`);
    } catch (err) {
      setError(errorMessage(err));
    }
  }

  async function handleCreateStaff(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = event.currentTarget;
    const data = new FormData(form);
    setError(null);
    setMessage(null);
    try {
      const created = await createStaff({
        email: String(data.get('email') ?? '').trim(),
        display_name: String(data.get('display_name') ?? '').trim(),
        password: String(data.get('password') ?? ''),
      });
      setMessage(`Staff account ${created.email} created.`);
      form.reset();
      await load();
    } catch (err) {
      setError(errorMessage(err));
    }
  }

  return (
    <section>
      <header className="page-header">
        <div>
          <h1>Admin</h1>
          <p className="muted">Approve patrons, manage staff and refresh the live catalogue cache.</p>
        </div>
      </header>

      <div className="tabs">
        <button type="button" className={tab === 'pending' ? 'button active' : 'button'} onClick={() => setTab('pending')}>
          Pending approvals
        </button>
        <button type="button" className={tab === 'users' ? 'button active' : 'button'} onClick={() => setTab('users')}>
          All users
        </button>
        {isAdmin && (
          <button type="button" className={tab === 'staff' ? 'button active' : 'button'} onClick={() => setTab('staff')}>
            Staff management
          </button>
        )}
        <button type="button" className={tab === 'cache' ? 'button active' : 'button'} onClick={() => setTab('cache')}>
          Catalogue cache
        </button>
      </div>

      {error && <p className="state error-text">{error}</p>}
      {message && <p className="state success-text">{message}</p>}

      {tab === 'pending' && (
        <div className="panel">
          <h2>Pending patron accounts</h2>
          {loading && <p className="muted">Loading…</p>}
          {!loading && pending.length === 0 && <p className="muted">No pending signups.</p>}
          {pending.length > 0 && (
            <div className="table-wrap">
              <table className="table">
                <thead>
                  <tr>
                    <th>ID</th>
                    <th>Name</th>
                    <th>Email</th>
                    <th>Signed up</th>
                    <th>Actions</th>
                  </tr>
                </thead>
                <tbody>
                  {pending.map((u) => (
                    <tr key={u.id}>
                      <td className="muted">{u.id}</td>
                      <td>{u.display_name}</td>
                      <td>{u.email}</td>
                      <td>{formatTime(u.created_at)}</td>
                      <td className="actions">
                        <button
                          type="button"
                          className="button primary"
                          onClick={() => void act(() => approveUser(u.id), `Approved ${u.email}.`)}
                        >
                          Approve
                        </button>
                        <button
                          type="button"
                          className="button danger"
                          onClick={() => void act(() => rejectUser(u.id), `Rejected ${u.email}.`)}
                        >
                          Reject
                        </button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          <p className="hint">
            Signup codes are printed to the server console (6-digit, 5-minute expiry). Only patrons who
            verified their 2FA code appear here.
          </p>
        </div>
      )}

      {tab === 'users' && (
        <div className="panel">
          <form
            className="inline-form"
            onSubmit={(e) => {
              e.preventDefault();
              void load();
            }}
          >
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search name, email or card number"
            />
            <button type="submit" className="button">
              Search
            </button>
          </form>
          {loading && <p className="muted">Loading…</p>}
          {!loading && (
            <div className="table-wrap" style={{ marginTop: '1rem' }}>
              <table className="table">
                <thead>
                  <tr>
                    <th>ID</th>
                    <th>Name</th>
                    <th>Email</th>
                    <th>Role</th>
                    <th>Status</th>
                    <th>Card</th>
                    <th>Actions</th>
                  </tr>
                </thead>
                <tbody>
                  {users.map((u) => (
                    <tr key={u.id}>
                      <td className="muted">{u.id}</td>
                      <td>{u.display_name}</td>
                      <td>{u.email}</td>
                      <td>
                        <span className="badge">{u.role}</span>
                      </td>
                      <td>
                        <span className={`badge status-${u.status}`}>{u.status}</span>
                      </td>
                      <td className="mono">{u.card_number ?? '—'}</td>
                      <td className="actions">
                        {u.role === 'patron' && u.status === 'pending' && (
                          <button
                            type="button"
                            className="button primary"
                            onClick={() => void act(() => approveUser(u.id), `Approved ${u.email}.`)}
                          >
                            Approve
                          </button>
                        )}
                        {isAdmin && u.id !== me?.id && u.status !== 'suspended' && (
                          <button
                            type="button"
                            className="button danger"
                            onClick={() => void act(() => suspendUser(u.id), `Suspended ${u.email}.`)}
                          >
                            Suspend
                          </button>
                        )}
                        {isAdmin && u.status === 'suspended' && (
                          <button
                            type="button"
                            className="button"
                            onClick={() => void act(() => reinstateUser(u.id), `Reinstated ${u.email}.`)}
                          >
                            Reinstate
                          </button>
                        )}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
      )}

      {tab === 'staff' && isAdmin && (
        <>
          <form className="panel form-stack" onSubmit={handleCreateStaff} noValidate>
            <h2>Add staff account</h2>
            <p className="hint">Staff accounts are approved immediately and do not need 2FA. Password needs zxcvbn score ≥ 4.</p>
            <label>
              Email
              <input name="email" type="email" required />
            </label>
            <label>
              Display name
              <input name="display_name" required />
            </label>
            <label>
              Password
              <input name="password" type="password" required />
            </label>
            <div className="actions">
              <button type="submit" className="button primary">
                Create staff
              </button>
            </div>
          </form>
          <div className="panel">
            <h2>Staff accounts</h2>
            {staff.length === 0 ? (
              <p className="muted">No staff accounts yet.</p>
            ) : (
              <ul className="list">
                {staff.map((u) => (
                  <li key={u.id}>
                    <span>
                      {u.display_name} <span className="muted">{u.email}</span>
                    </span>
                    <span className={`badge status-${u.status}`}>{u.status}</span>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </>
      )}

      {tab === 'cache' && (
        <div className="panel">
          <h2>Live catalogue cache</h2>
          {cache ? (
            <>
              <p>
                Last refresh: <strong>{formatTime(cache.last_refresh)}</strong> · version {cache.version}{' '}
                {cache.stale ? <span className="badge status-suspended">stale</span> : <span className="badge status-approved">in sync</span>}
              </p>
              <p className="muted">
                SQLite: {cache.db_books} books, {cache.db_edges} co-borrow edges · In memory: {cache.catalog_books} books, {cache.catalog_edges} edges
              </p>
              <p className="hint">
                Refresh rebuilds the Trie, AVL, hash index, inverted index, time-aware co-borrow graph and patron trie from the database.
              </p>
              <button type="button" className="button primary" onClick={() => void handleRefresh()}>
                Refresh catalogue now
              </button>
            </>
          ) : (
            <p className="muted">{loading ? 'Loading…' : 'Unavailable'}</p>
          )}
        </div>
      )}
    </section>
  );
}

function formatTime(value: string | null): string {
  if (!value) return 'never';
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
}
