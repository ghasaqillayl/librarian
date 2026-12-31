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

type Tab = 'checkout' | 'loans' | 'holds' | 'fines';

export default function CirculationPage() {
  const [tab, setTab] = useState<Tab>('checkout');
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  return (
    <section>
      <header className="page-header">
        <div>
          <h1>Circulation desk</h1>
          <p className="muted">Checkout, returns, renewals, holds and fines.</p>
        </div>
      </header>

      <div className="tabs">
        {(
          [
            ['checkout', 'Checkout'],
            ['loans', 'Loans & returns'],
            ['holds', 'Holds'],
            ['fines', 'Fines'],
          ] as [Tab, string][]
        ).map(([value, label]) => (
          <button
            key={value}
            type="button"
            className={tab === value ? 'button active' : 'button'}
            onClick={() => {
              setTab(value);
              setError(null);
              setMessage(null);
            }}
          >
            {label}
          </button>
        ))}
      </div>

      {error && <p className="state error-text">{error}</p>}
      {message && <p className="state success-text">{message}</p>}

      {tab === 'checkout' && <CheckoutTab onError={setError} onMessage={setMessage} />}
      {tab === 'loans' && <LoansTab onError={setError} onMessage={setMessage} onDone={() => {
        setTab('checkout');
      }} />}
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
    if (!q) {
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
  }, [patronQuery]);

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
    <form className="panel form-stack" onSubmit={handleSubmit} noValidate>
      <h2>Check out a copy</h2>
      <label>
        Patron (approved members)
        <input
          value={patron ? `${patron.display_name} <${patron.email}> (#${patron.id})` : patronQuery}
          onChange={(e) => {
            setPatron(null);
            setPatronQuery(e.target.value);
          }}
          placeholder="Search by name, email or card number"
        />
      </label>
      {!patron && patrons.length > 0 && (
        <ul className="list picker">
          {patrons.map((p) => (
            <li key={p.id}>
              <button
                type="button"
                className="link-button"
                onClick={() => {
                  setPatron(p);
                  setPatrons([]);
                }}
              >
                {p.display_name} <span className="muted">&lt;{p.email}&gt; · {p.card_number ?? 'no card'}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="form-row">
        <label>
          Copy id (optional)
          <input value={copyId} onChange={(e) => setCopyId(e.target.value)} inputMode="numeric" placeholder="e.g. 42" />
        </label>
        <label>
          Book id (auto-pick a copy)
          <input value={bookId} onChange={(e) => setBookId(e.target.value)} inputMode="numeric" placeholder="e.g. 1001" />
        </label>
      </div>
      <p className="hint">Loan period is 14 days, max 5 active loans per patron, max 2 renewals.</p>
      <div className="actions">
        <button type="submit" className="button primary" disabled={busy}>
          {busy ? 'Checking out…' : 'Check out'}
        </button>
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
    <div className="panel">
      <div className="form-row" style={{ marginBottom: '1rem' }}>
        <label className="narrow">
          Status
          <select value={status} onChange={(e) => setStatus(e.target.value)}>
            <option value="active">Active</option>
            <option value="overdue">Overdue</option>
            <option value="returned">Returned</option>
            <option value="">All</option>
          </select>
        </label>
        <label>
          Search
          <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Title, patron or barcode" />
        </label>
      </div>
      {loading && <p className="muted">Loading…</p>}
      {!loading && loans.length === 0 && <p className="muted">No loans match.</p>}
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
                <th>Renewals</th>
                <th>Actions</th>
              </tr>
            </thead>
            <tbody>
              {loans.map((loan) => (
                <tr key={loan.id}>
                  <td className="muted">{loan.id}</td>
                  <td>{loan.book_title}</td>
                  <td className="mono">{loan.barcode}</td>
                  <td>{loan.patron_name}</td>
                  <td>{formatDate(loan.checked_out_at)}</td>
                  <td>
                    {formatDate(loan.due_at)}{' '}
                    {loan.overdue && <span className="badge status-suspended">overdue</span>}
                    {loan.returned_at && <span className="badge status-approved">returned</span>}
                  </td>
                  <td>{loan.renewal_count}</td>
                  <td className="actions">
                    {!loan.returned_at && (
                      <>
                        <button
                          type="button"
                          className="button primary"
                          disabled={busyId === loan.id}
                          onClick={() => void handleReturn(loan)}
                        >
                          Return
                        </button>
                        <button
                          type="button"
                          className="button"
                          disabled={busyId === loan.id || loan.renewal_count >= 2}
                          onClick={() => void handleRenew(loan)}
                        >
                          Renew
                        </button>
                      </>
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
    <div className="panel">
      <div className="form-row" style={{ marginBottom: '1rem' }}>
        <label className="narrow">
          Status
          <select value={status} onChange={(e) => setStatus(e.target.value)}>
            <option value="waiting">Waiting</option>
            <option value="ready">Ready for pickup</option>
            <option value="">All</option>
          </select>
        </label>
      </div>
      {loading && <p className="muted">Loading…</p>}
      {!loading && holds.length === 0 && <p className="muted">No holds.</p>}
      {holds.length > 0 && (
        <div className="table-wrap">
          <table className="table">
            <thead>
              <tr>
                <th>#</th>
                <th>Position</th>
                <th>Book</th>
                <th>Patron</th>
                <th>Placed</th>
                <th>Status</th>
                <th>Pickup by</th>
                <th>Actions</th>
              </tr>
            </thead>
            <tbody>
              {holds.map((hold) => (
                <tr key={hold.id}>
                  <td className="muted">{hold.id}</td>
                  <td>{hold.position}</td>
                  <td>{hold.book_title}</td>
                  <td>{hold.patron_name}</td>
                  <td>{formatDate(hold.placed_at)}</td>
                  <td>
                    <span className={`badge status-${hold.status === 'ready' ? 'approved' : 'pending'}`}>{hold.status}</span>
                  </td>
                  <td>{hold.expires_at ? formatDate(hold.expires_at) : '—'}</td>
                  <td>
                    {(hold.status === 'waiting' || hold.status === 'ready') && (
                      <button type="button" className="button danger" onClick={() => void handleCancel(hold)}>
                        Cancel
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
    <div className="panel">
      <div className="form-row" style={{ marginBottom: '1rem' }}>
        <label className="narrow">
          Status
          <select value={status} onChange={(e) => setStatus(e.target.value)}>
            <option value="unpaid">Unpaid</option>
            <option value="paid">Paid</option>
            <option value="waived">Waived</option>
            <option value="">All</option>
          </select>
        </label>
        <p className="muted" style={{ alignSelf: 'flex-end' }}>
          Total unpaid: <strong>£{total.toFixed(2)}</strong>
        </p>
      </div>
      {loading && <p className="muted">Loading…</p>}
      {!loading && fines.length === 0 && <p className="muted">No fines.</p>}
      {fines.length > 0 && (
        <div className="table-wrap">
          <table className="table">
            <thead>
              <tr>
                <th>#</th>
                <th>Patron</th>
                <th>Amount</th>
                <th>Reason</th>
                <th>Assessed</th>
                <th>Status</th>
                <th>Actions</th>
              </tr>
            </thead>
            <tbody>
              {fines.map((fine) => (
                <tr key={fine.id}>
                  <td className="muted">{fine.id}</td>
                  <td>{fine.patron_name}</td>
                  <td>£{fine.amount.toFixed(2)}</td>
                  <td>{fine.reason}</td>
                  <td>{formatDate(fine.assessed_at)}</td>
                  <td>{fine.status}</td>
                  <td className="actions">
                    {fine.status === 'unpaid' && (
                      <>
                        <button type="button" className="button primary" onClick={() => void settle(fine.id, 'pay')}>
                          Mark paid
                        </button>
                        <button type="button" className="button" onClick={() => void settle(fine.id, 'waive')}>
                          Waive
                        </button>
                      </>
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
