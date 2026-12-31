import { useCallback, useEffect, useState } from 'react';
import { Link } from 'react-router-dom';
import {
  cancelHold,
  errorMessage,
  listFines,
  listHolds,
  myLoans,
  renewLoan,
  type Fine,
  type Hold,
  type Loan,
} from '../api';
import { useAuth } from '../context/AuthContext';
import { formatDate } from './CirculationPage';

export default function MyLibraryPage() {
  const { user } = useAuth();
  const [loans, setLoans] = useState<Loan[]>([]);
  const [holds, setHolds] = useState<Hold[]>([]);
  const [fines, setFines] = useState<Fine[]>([]);
  const [unpaid, setUnpaid] = useState(0);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [loanList, holdList, fineList] = await Promise.all([myLoans(), listHolds(), listFines()]);
      setLoans(loanList);
      setHolds(holdList);
      setFines(fineList.items);
      setUnpaid(fineList.total_unpaid);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  async function handleRenew(loan: Loan) {
    setError(null);
    setMessage(null);
    try {
      const updated = await renewLoan(loan.id);
      setMessage(`Renewed "${loan.book_title}" — new due date ${formatDate(updated.due_at)}.`);
      await load();
    } catch (err) {
      setError(errorMessage(err));
    }
  }

  async function handleCancelHold(hold: Hold) {
    setError(null);
    setMessage(null);
    try {
      await cancelHold(hold.id);
      setMessage(`Cancelled hold for "${hold.book_title}".`);
      await load();
    } catch (err) {
      setError(errorMessage(err));
    }
  }

  const activeLoans = loans.filter((l) => !l.returned_at);
  const history = loans.filter((l) => l.returned_at);

  return (
    <section>
      <header className="page-header">
        <div>
          <h1>My Library</h1>
          <p className="muted">
            {user?.display_name} · {user?.email} · card <span className="mono">{user?.card_number ?? '—'}</span>
          </p>
        </div>
      </header>

      {loading && <p className="state">Loading your library…</p>}
      {error && <p className="state error-text">{error}</p>}
      {message && <p className="state success-text">{message}</p>}

      {!loading && (
        <>
          <div className="panel">
            <h2>Active loans ({activeLoans.length})</h2>
            {activeLoans.length === 0 ? (
              <p className="muted">You have no books checked out. Browse the catalogue to place a hold.</p>
            ) : (
              <div className="table-wrap">
                <table className="table">
                  <thead>
                    <tr>
                      <th>Book</th>
                      <th>Copy</th>
                      <th>Checked out</th>
                      <th>Due</th>
                      <th>Renewals</th>
                      <th>Actions</th>
                    </tr>
                  </thead>
                  <tbody>
                    {activeLoans.map((loan) => (
                      <tr key={loan.id}>
                        <td>
                          <Link to={`/books/${loan.book_id}`}>{loan.book_title}</Link>
                        </td>
                        <td className="mono">{loan.barcode}</td>
                        <td>{formatDate(loan.checked_out_at)}</td>
                        <td>
                          {formatDate(loan.due_at)} {loan.overdue && <span className="badge status-suspended">overdue</span>}
                        </td>
                        <td>{loan.renewal_count}</td>
                        <td>
                          <button
                            type="button"
                            className="button"
                            disabled={loan.renewal_count >= 2}
                            onClick={() => void handleRenew(loan)}
                          >
                            Renew
                          </button>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </div>

          <div className="grid two">
            <div className="panel">
              <h2>My holds ({holds.length})</h2>
              {holds.length === 0 ? (
                <p className="muted">No active holds.</p>
              ) : (
                <ul className="list">
                  {holds.map((hold) => (
                    <li key={hold.id}>
                      <span>
                        <Link to={`/books/${hold.book_id}`}>{hold.book_title}</Link>{' '}
                        <span className="badge">{hold.status}</span>
                        {hold.status === 'waiting' && <span className="muted"> position {hold.position}</span>}
                        {hold.expires_at && hold.status === 'ready' && (
                          <span className="muted"> · pickup by {formatDate(hold.expires_at)}</span>
                        )}
                      </span>
                      <button type="button" className="button danger" onClick={() => void handleCancelHold(hold)}>
                        Cancel
                      </button>
                    </li>
                  ))}
                </ul>
              )}
            </div>

            <div className="panel">
              <h2>My fines</h2>
              <p className="muted">
                Unpaid total: <strong>£{unpaid.toFixed(2)}</strong>
              </p>
              {fines.length === 0 ? (
                <p className="muted">No fines on your account.</p>
              ) : (
                <ul className="list">
                  {fines.map((fine) => (
                    <li key={fine.id}>
                      <span>
                        £{fine.amount.toFixed(2)} · {fine.reason} · {formatDate(fine.assessed_at)}
                      </span>
                      <span className={`badge status-${fine.status === 'unpaid' ? 'suspended' : 'approved'}`}>
                        {fine.status}
                      </span>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          </div>

          <div className="panel">
            <h2>Loan history ({history.length})</h2>
            {history.length === 0 ? (
              <p className="muted">No returned loans yet.</p>
            ) : (
              <ul className="list">
                {history.map((loan) => (
                  <li key={loan.id}>
                    <span>
                      <Link to={`/books/${loan.book_id}`}>{loan.book_title}</Link>
                    </span>
                    <span className="muted">
                      {formatDate(loan.checked_out_at)} → {formatDate(loan.returned_at)}
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </>
      )}
    </section>
  );
}
