import { useCallback, useEffect, useState, type FormEvent } from 'react';
import {
  cancelHold,
  checkout,
  errorMessage,
  listFines,
  listHolds,
  listLoans,
  listUsers,
  payFine,
  renewLoan,
  returnLoan,
  waiveFine,
  type Fine,
  type Hold,
  type Loan,
  type User,
} from '../api';
import { Button } from '../components/ui/Button';
import EmptyState from '../components/ui/EmptyState';
import Notice from '../components/ui/Notice';
import PageHeader from '../components/ui/PageHeader';
import Tabs, { type TabItem } from '../components/ui/Tabs';
import Tag from '../components/ui/Tag';

type Tab = 'checkout' | 'loans' | 'holds' | 'fines';

const TABS: TabItem<Tab>[] = [
  { value: 'checkout', label: 'Checkout' },
  { value: 'loans', label: 'Loans' },
  { value: 'holds', label: 'Holds' },
  { value: 'fines', label: 'Fines' },
];

export default function CirculationPage() {
  const [tab, setTab] = useState<Tab>('checkout');
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  return (
    <section>
      <PageHeader title="Circulation" subtitle="Checkout, returns, renewals, holds and fines." />

      <Tabs
        label="Circulation sections"
        items={TABS}
        value={tab}
        onChange={(next) => {
          setTab(next);
          setError(null);
          setMessage(null);
        }}
      />

      {error && <Notice tone="error">{error}</Notice>}
      {message && <Notice tone="success">{message}</Notice>}

      {tab === 'checkout' && <CheckoutTab onError={setError} onMessage={setMessage} />}
      {tab === 'loans' && (
        <LoansTab
          onError={setError}
          onMessage={setMessage}
          onDone={() => {
            setTab('checkout');
          }}
        />
      )}
      {tab === 'holds' && <HoldsTab onError={setError} onMessage={setMessage} />}
      {tab === 'fines' && <FinesTab onError={setError} onMessage={setMessage} />}
    </section>
  );
}

type TabProps = {
  onError: (msg: string | null) => void;
  onMessage: (msg: string | null) => void;
};

function CheckoutTab({ onError, onMessage }: TabProps) {
  const [patronQuery, setPatronQuery] = useState('');
  const [patrons, setPatrons] = useState<User[]>([]);
  const [patron, setPatron] = useState<User | null>(null);
  const [copyId, setCopyId] = useState('');
  const [bookId, setBookId] = useState('');
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    const q = patronQuery.trim();
    if (!q || patron) {
      setPatrons([]);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      listUsers({ role: 'patron', status: 'approved', q, limit: 8 })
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

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    onError(null);
    onMessage(null);
    if (!patron) {
      onError('Select an approved patron first.');
      return;
    }
    const copy = copyId.trim() ? Number(copyId) : undefined;
    const book = bookId.trim() ? Number(bookId) : undefined;
    if (copy === undefined && book === undefined) {
      onError('Enter a copy id or a book id.');
      return;
    }
    setBusy(true);
    try {
      const result = await checkout({
        patron_id: patron.id,
        copy_id: copy,
        book_id: copy === undefined ? book : undefined,
      });
      onMessage(
        `Checked out "${result.loan.book_title}" (copy ${result.loan.barcode}) to ${result.loan.patron_name}; due ${formatDate(result.loan.due_at)}. Co-borrow edges recorded: ${result.edges_recorded}.`,
      );
      setCopyId('');
      setBookId('');
      setPatron(null);
      setPatronQuery('');
    } catch (err) {
      onError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <form onSubmit={handleSubmit} noValidate>
      <div className="checkout-grid">
        <div className="panel">
          <h2 className="section-title">Patron</h2>
          <div className="checkout-patron">
            {patron ? (
              <div className="selected-card">
                <span>
                  <strong>{patron.display_name}</strong>{' '}
                  <span className="muted small">
                    &lt;{patron.email}&gt; · {patron.card_number ?? 'no card'}
                  </span>
                </span>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => {
                    setPatron(null);
                    setPatronQuery('');
                  }}
                >
                  Change
                </Button>
              </div>
            ) : (
              <>
                <label className="field">
                  Approved patron
                  <input
                    value={patronQuery}
                    onChange={(e) => setPatronQuery(e.target.value)}
                    placeholder="Search by name, email or card number"
                  />
                </label>
                {patrons.length > 0 && (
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
              </>
            )}
          </div>
        </div>

        <div className="panel">
          <h2 className="section-title">Item</h2>
          <div className="checkout-patron">
            <label className="field">
              Copy id (optional)
              <input value={copyId} onChange={(e) => setCopyId(e.target.value)} inputMode="numeric" placeholder="e.g. 42" />
            </label>
            <label className="field">
              Book id (auto-pick a copy)
              <input value={bookId} onChange={(e) => setBookId(e.target.value)} inputMode="numeric" placeholder="e.g. 1001" />
            </label>
            <p className="hint">Enter one: a copy id takes precedence over a book id.</p>
          </div>
        </div>
      </div>

      <div className="checkout-foot">
        <p className="hint">Loan period is 14 days, max 5 active loans per patron, max 2 renewals.</p>
        <div className="actions">
          <Button type="submit" variant="primary" disabled={busy}>
            {busy ? 'Checking out…' : 'Check out'}
          </Button>
        </div>
      </div>
    </form>
  );
}

function LoansTab({ onError, onMessage }: TabProps & { onDone?: () => void }) {
  const [status, setStatus] = useState('active');
  const [query, setQuery] = useState('');
  const [loans, setLoans] = useState<Loan[]>([]);
  const [loading, setLoading] = useState(false);
  const [busyId, setBusyId] = useState<number | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    onError(null);
    try {
      const res = await listLoans({ status: status || undefined, q: query.trim() || undefined, limit: 100 });
      setLoans(res.items);
    } catch (err) {
      onError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [status, query, onError]);

  useEffect(() => {
    void load();
  }, [load]);

  async function handleReturn(loan: Loan) {
    setBusyId(loan.id);
    onError(null);
    onMessage(null);
    try {
      const result = await returnLoan(loan.id);
      onMessage(
        `Returned "${loan.book_title}"${result.fine_amount > 0 ? ` — overdue fine £${result.fine_amount.toFixed(2)} assessed` : ''}${result.promoted_hold ? ` — hold #${result.promoted_hold} marked ready` : ''}.`,
      );
      await load();
    } catch (err) {
      onError(errorMessage(err));
    } finally {
      setBusyId(null);
    }
  }

  async function handleRenew(loan: Loan) {
    setBusyId(loan.id);
    onError(null);
    onMessage(null);
    try {
      const updated = await renewLoan(loan.id);
      onMessage(`Renewed "${loan.book_title}" — new due date ${formatDate(updated.due_at)}.`);
      await load();
    } catch (err) {
      onError(errorMessage(err));
    } finally {
      setBusyId(null);
    }
  }

  return (
    <div>
      <div className="toolbar">
        <div className="toolbar-filters">
          <label className="field field-narrow">
            Status
            <select value={status} onChange={(e) => setStatus(e.target.value)}>
              <option value="active">Active</option>
              <option value="overdue">Overdue</option>
              <option value="returned">Returned</option>
              <option value="">All</option>
            </select>
          </label>
          <label className="field">
            Search
            <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Title, patron or barcode" />
          </label>
        </div>
      </div>

      {loading && <p className="state">Loading loans…</p>}
      {!loading && loans.length === 0 && <EmptyState title="No loans match." />}
      {loans.length > 0 && (
        <div className="table-wrap">
          <table className="table">
            <thead>
              <tr>
                <th>#</th>
                <th>Book</th>
                <th>Copy</th>
                <th>Patron</th>
                <th>Checked out</th>
                <th>Due</th>
                <th className="cell-num">Renewals</th>
                <th className="cell-actions">Actions</th>
              </tr>
            </thead>
            <tbody>
              {loans.map((loan) => (
                <tr key={loan.id} className={loan.overdue && !loan.returned_at ? 'row-overdue' : undefined}>
                  <td className="muted num">{loan.id}</td>
                  <td className="cell-book">{loan.book_title}</td>
                  <td className="mono">{loan.barcode}</td>
                  <td>{loan.patron_name}</td>
                  <td className="num">{formatDate(loan.checked_out_at)}</td>
                  <td>
                    <span className="num">{formatDate(loan.due_at)}</span>
                    {loan.overdue && !loan.returned_at && (
                      <>
                        {' '}
                        <Tag tone="bad">overdue</Tag>
                      </>
                    )}
                    {loan.returned_at && (
                      <>
                        {' '}
                        <Tag tone="ok">returned</Tag>
                      </>
                    )}
                  </td>
                  <td className="cell-num">{loan.renewal_count}</td>
                  <td className="cell-actions">
                    {!loan.returned_at && (
                      <div className="actions">
                        <Button
                          size="sm"
                          variant="secondary"
                          disabled={busyId === loan.id}
                          onClick={() => void handleReturn(loan)}
                        >
                          Return
                        </Button>
                        <Button
                          size="sm"
                          variant="ghost"
                          disabled={busyId === loan.id || loan.renewal_count >= 2}
                          onClick={() => void handleRenew(loan)}
                        >
                          Renew
                        </Button>
                      </div>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}

function HoldsTab({ onError, onMessage }: TabProps) {
  const [holds, setHolds] = useState<Hold[]>([]);
  const [status, setStatus] = useState('waiting');
  const [loading, setLoading] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    onError(null);
    try {
      setHolds(await listHolds({ status: status || undefined }));
    } catch (err) {
      onError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [status, onError]);

  useEffect(() => {
    void load();
  }, [load]);

  async function handleCancel(hold: Hold) {
    try {
      await cancelHold(hold.id);
      onMessage(`Cancelled hold #${hold.id}.`);
      await load();
    } catch (err) {
      onError(errorMessage(err));
    }
  }

  return (
    <div>
      <div className="toolbar">
        <div className="toolbar-filters">
          <label className="field field-narrow">
            Status
            <select value={status} onChange={(e) => setStatus(e.target.value)}>
              <option value="waiting">Waiting</option>
              <option value="ready">Ready for pickup</option>
              <option value="">All</option>
            </select>
          </label>
        </div>
      </div>

      {loading && <p className="state">Loading holds…</p>}
      {!loading && holds.length === 0 && <EmptyState title="No holds." />}
      {holds.length > 0 && (
        <div className="table-wrap">
          <table className="table">
            <thead>
              <tr>
                <th>#</th>
                <th className="cell-num">Position</th>
                <th>Book</th>
                <th>Patron</th>
                <th>Placed</th>
                <th>Status</th>
                <th>Pickup by</th>
                <th className="cell-actions">Actions</th>
              </tr>
            </thead>
            <tbody>
              {holds.map((hold) => (
                <tr key={hold.id}>
                  <td className="muted num">{hold.id}</td>
                  <td className="cell-num">{hold.position}</td>
                  <td className="cell-book">{hold.book_title}</td>
                  <td>{hold.patron_name}</td>
                  <td className="num">{formatDate(hold.placed_at)}</td>
                  <td>
                    <Tag tone={hold.status === 'ready' ? 'ok' : 'warn'}>{hold.status}</Tag>
                  </td>
                  <td className="num">{hold.expires_at ? formatDate(hold.expires_at) : '—'}</td>
                  <td className="cell-actions">
                    {(hold.status === 'waiting' || hold.status === 'ready') && (
                      <Button size="sm" variant="danger" onClick={() => void handleCancel(hold)}>
                        Cancel
                      </Button>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}

function FinesTab({ onError, onMessage }: TabProps) {
  const [fines, setFines] = useState<Fine[]>([]);
  const [total, setTotal] = useState(0);
  const [status, setStatus] = useState('unpaid');
  const [loading, setLoading] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    onError(null);
    try {
      const res = await listFines({ status: status || undefined });
      setFines(res.items);
      setTotal(res.total_unpaid);
    } catch (err) {
      onError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [status, onError]);

  useEffect(() => {
    void load();
  }, [load]);

  async function settle(id: number, kind: 'pay' | 'waive') {
    try {
      if (kind === 'pay') await payFine(id);
      else await waiveFine(id);
      onMessage(`Fine #${id} ${kind === 'pay' ? 'marked paid' : 'waived'}.`);
      await load();
    } catch (err) {
      onError(errorMessage(err));
    }
  }

  return (
    <div>
      <div className="toolbar">
        <div className="toolbar-filters">
          <label className="field field-narrow">
            Status
            <select value={status} onChange={(e) => setStatus(e.target.value)}>
              <option value="unpaid">Unpaid</option>
              <option value="paid">Paid</option>
              <option value="waived">Waived</option>
              <option value="">All</option>
            </select>
          </label>
        </div>
        <p className="toolbar-summary">
          Unpaid total: <strong>£{total.toFixed(2)}</strong>
        </p>
      </div>

      {loading && <p className="state">Loading fines…</p>}
      {!loading && fines.length === 0 && <EmptyState title="No fines." />}
      {fines.length > 0 && (
        <div className="table-wrap">
          <table className="table">
            <thead>
              <tr>
                <th>#</th>
                <th>Patron</th>
                <th className="cell-num">Amount</th>
                <th>Reason</th>
                <th>Assessed</th>
                <th>Status</th>
                <th className="cell-actions">Actions</th>
              </tr>
            </thead>
            <tbody>
              {fines.map((fine) => (
                <tr key={fine.id}>
                  <td className="muted num">{fine.id}</td>
                  <td>{fine.patron_name}</td>
                  <td className="cell-num num">£{fine.amount.toFixed(2)}</td>
                  <td>{fine.reason}</td>
                  <td className="num">{formatDate(fine.assessed_at)}</td>
                  <td>
                    <Tag tone={fine.status === 'paid' ? 'ok' : fine.status === 'waived' ? 'neutral' : 'bad'}>
                      {fine.status}
                    </Tag>
                  </td>
                  <td className="cell-actions">
                    {fine.status === 'unpaid' && (
                      <div className="actions">
                        <Button size="sm" variant="secondary" onClick={() => void settle(fine.id, 'pay')}>
                          Mark paid
                        </Button>
                        <Button size="sm" variant="ghost" onClick={() => void settle(fine.id, 'waive')}>
                          Waive
                        </Button>
                      </div>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}

export function formatDate(value: string | null): string {
  if (!value) return '—';
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : date.toLocaleDateString();
}
