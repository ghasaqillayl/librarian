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
import { Button } from '../components/ui/Button';
import EmptyState from '../components/ui/EmptyState';
import Notice from '../components/ui/Notice';
import PageHeader from '../components/ui/PageHeader';
import Tabs, { type TabItem } from '../components/ui/Tabs';
import Tag, { type TagTone } from '../components/ui/Tag';
import { useAuth } from '../context/AuthContext';

type Tab = 'pending' | 'users' | 'staff' | 'cache';

function statusTone(status: string): TagTone {
  if (status === 'approved') return 'ok';
  if (status === 'pending') return 'warn';
  return 'bad';
}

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
  const [showCreateStaff, setShowCreateStaff] = useState(false);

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
      setShowCreateStaff(false);
      await load();
    } catch (err) {
      setError(errorMessage(err));
    }
  }

  const tabs: TabItem<Tab>[] = [
    { value: 'pending', label: 'Pending approvals', count: loading && pending.length === 0 ? undefined : pending.length },
    { value: 'users', label: 'All users' },
  ];
  if (isAdmin) tabs.push({ value: 'staff', label: 'Staff management' });
  tabs.push({ value: 'cache', label: 'Catalogue cache' });

  return (
    <section>
      <PageHeader
        title="Admin"
        subtitle="Approve patrons, manage staff and refresh the live catalogue cache."
      />

      <Tabs label="Admin sections" items={tabs} value={tab} onChange={setTab} />

      {error && <Notice tone="error">{error}</Notice>}
      {message && <Notice tone="success">{message}</Notice>}

      {tab === 'pending' && (
        <div className="panel panel-bleed">
          <div className="panel-head">
            <h2>Pending patron accounts</h2>
          </div>
          {!loading && pending.length === 0 ? (
            <p className="panel-body muted">Queue clear — no pending signups.</p>
          ) : (
            <div className="table-wrap">
              <table className="table">
                <thead>
                  <tr>
                    <th>ID</th>
                    <th>Name</th>
                    <th>Email</th>
                    <th>Signed up</th>
                    <th className="cell-actions">Actions</th>
                  </tr>
                </thead>
                <tbody>
                  {pending.map((u) => (
                    <tr key={u.id}>
                      <td className="muted num">{u.id}</td>
                      <td>{u.display_name}</td>
                      <td>{u.email}</td>
                      <td className="num">{formatTime(u.created_at)}</td>
                      <td className="cell-actions">
                        <div className="actions">
                          <Button
                            size="sm"
                            variant="secondary"
                            onClick={() => void act(() => approveUser(u.id), `Approved ${u.email}.`)}
                          >
                            Approve
                          </Button>
                          <Button
                            size="sm"
                            variant="danger"
                            onClick={() => void act(() => rejectUser(u.id), `Rejected ${u.email}.`)}
                          >
                            Reject
                          </Button>
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          <p className="hint">
            Signup verification codes are printed to the server console (6-digit, 5-minute expiry). Only
            patrons who verified their email code appear here.
          </p>
        </div>
      )}

      {tab === 'users' && (
        <div>
          <div className="toolbar">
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
                aria-label="Search users"
              />
              <Button type="submit" variant="secondary">
                Search
              </Button>
            </form>
          </div>
          {loading && <p className="state">Loading users…</p>}
          {!loading && users.length === 0 && <EmptyState title="No users match." />}
          {!loading && users.length > 0 && (
            <div className="table-wrap">
              <table className="table">
                <thead>
                  <tr>
                    <th>ID</th>
                    <th>Name</th>
                    <th>Email</th>
                    <th>Role</th>
                    <th>Status</th>
                    <th>Card</th>
                    <th className="cell-actions">Actions</th>
                  </tr>
                </thead>
                <tbody>
                  {users.map((u) => (
                    <tr key={u.id}>
                      <td className="muted num">{u.id}</td>
                      <td>{u.display_name}</td>
                      <td>{u.email}</td>
                      <td>
                        <Tag tone="neutral">{u.role}</Tag>
                      </td>
                      <td>
                        <Tag tone={statusTone(u.status)}>{u.status}</Tag>
                      </td>
                      <td className="mono">{u.card_number ?? '—'}</td>
                      <td className="cell-actions">
                        <div className="actions">
                          {u.role === 'patron' && u.status === 'pending' && (
                            <Button
                              size="sm"
                              variant="secondary"
                              onClick={() => void act(() => approveUser(u.id), `Approved ${u.email}.`)}
                            >
                              Approve
                            </Button>
                          )}
                          {isAdmin && u.id !== me?.id && u.status !== 'suspended' && (
                            <Button
                              size="sm"
                              variant="danger"
                              onClick={() => void act(() => suspendUser(u.id), `Suspended ${u.email}.`)}
                            >
                              Suspend
                            </Button>
                          )}
                          {isAdmin && u.status === 'suspended' && (
                            <Button
                              size="sm"
                              variant="secondary"
                              onClick={() => void act(() => reinstateUser(u.id), `Reinstated ${u.email}.`)}
                            >
                              Reinstate
                            </Button>
                          )}
                        </div>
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
        <div className="panel panel-bleed">
          <div className="panel-head">
            <h2>Staff accounts</h2>
            <Button size="sm" variant="secondary" onClick={() => setShowCreateStaff((open) => !open)}>
              {showCreateStaff ? 'Close form' : 'Add staff'}
            </Button>
          </div>
          {showCreateStaff && (
            <form className="panel-body form-stack" onSubmit={handleCreateStaff} noValidate>
              <p className="hint">
                Staff accounts are approved immediately and skip the signup verification step. Password needs zxcvbn score ≥ 4.
              </p>
              <label className="field">
                Email
                <input name="email" type="email" required />
              </label>
              <label className="field">
                Display name
                <input name="display_name" required />
              </label>
              <label className="field">
                Password
                <input name="password" type="password" required />
              </label>
              <div className="form-actions">
                <Button type="submit" variant="primary">
                  Create staff
                </Button>
                <Button variant="ghost" onClick={() => setShowCreateStaff(false)}>
                  Cancel
                </Button>
              </div>
            </form>
          )}
          {staff.length === 0 ? (
            <p className="panel-body muted">No staff accounts yet.</p>
          ) : (
            <div className="table-wrap">
              <table className="table">
                <thead>
                  <tr>
                    <th>Name</th>
                    <th>Email</th>
                    <th>Status</th>
                  </tr>
                </thead>
                <tbody>
                  {staff.map((u) => (
                    <tr key={u.id}>
                      <td>{u.display_name}</td>
                      <td>{u.email}</td>
                      <td>
                        <Tag tone={statusTone(u.status)}>{u.status}</Tag>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
      )}

      {tab === 'cache' && (
        <div>
          {cache ? (
            <>
              <div className="stat-grid">
                <Kpi label="Version" value={cache.version} tone="admin" />
                <Kpi
                  label="Sync state"
                  value={cache.stale ? 'Stale' : 'In sync'}
                  tone={cache.stale ? 'warn' : 'insights'}
                  bad={cache.stale}
                />
                <Kpi label="DB books" value={cache.db_books.toLocaleString()} tone="insights" />
                <Kpi label="DB co-borrow edges" value={cache.db_edges.toLocaleString()} tone="insights" />
                <Kpi label="Memory books" value={cache.catalog_books.toLocaleString()} tone="account" />
                <Kpi label="Memory edges" value={cache.catalog_edges.toLocaleString()} tone="account" />
              </div>
              <div className="panel">
                <div className="panel-head">
                  <div>
                    <h2>Catalogue cache</h2>
                    <p className="muted small">Last refresh: {formatTime(cache.last_refresh)}</p>
                  </div>
                  <Button variant="primary" onClick={() => void handleRefresh()}>
                    Refresh catalogue
                  </Button>
                </div>
                <p className="hint">
                  Refresh rebuilds the Trie, AVL, hash index, inverted index, time-aware co-borrow graph and
                  patron trie from the database.
                </p>
              </div>
            </>
          ) : (
            <p className="state">{loading ? 'Loading cache status…' : 'Cache status unavailable.'}</p>
          )}
        </div>
      )}
    </section>
  );
}

function Kpi({ label, value, tone, bad }: { label: string; value: number | string; tone: string; bad?: boolean }) {
  return (
    <div className={`kpi kpi-${tone}`}>
      <span className="kpi-label">{label}</span>
      <span className={bad ? 'kpi-value bad' : 'kpi-value'}>{value}</span>
    </div>
  );
}

function formatTime(value: string | null): string {
  if (!value) return 'never';
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
}
