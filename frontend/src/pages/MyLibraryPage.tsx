import { useCallback, useEffect, useState } from 'react';
import { Link } from 'react-router-dom';
import { Button, ButtonLink } from '../components/ui/Button';
import Notice from '../components/ui/Notice';
import PageHeader from '../components/ui/PageHeader';
import Tag from '../components/ui/Tag';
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
      <PageHeader
        title="My Library"
        subtitle={
          <>
            {user?.display_name} · {user?.email} · card <span className="mono">{user?.card_number ?? '—'}</span>
          </>
        }
      />

      {loading && <p className="state">Loading your library…</p>}
      {error && <Notice tone="error">{error}</Notice>}
      {message && <Notice tone="success">{message}</Notice>}

      {!loading && (
        <>
          <div className="stat-grid">
            <div className="kpi kpi-catalogue">
              <span className="kpi-label">Active loans</span>
              <span className="kpi-value">{activeLoans.length}</span>
            </div>
            <div className="kpi kpi-insights">
              <span className="kpi-label">Holds</span>
              <span className="kpi-value">{holds.length}</span>
            </div>
            <div className={unpaid > 0 ? 'kpi kpi-warn' : 'kpi kpi-account'}>
              <span className="kpi-label">Unpaid fines</span>
              <span className={unpaid > 0 ? 'kpi-value bad' : 'kpi-value'}>£{unpaid.toFixed(2)}</span>
            </div>
          </div>

          <div className="panel panel-bleed">
            <div className="panel-head">
              <h2>Active loans ({activeLoans.length})</h2>
            </div>
            {activeLoans.length === 0 ? (
              <div className="panel-body">
                <p className="muted">You have no books checked out.</p>
                <div className="form-actions">
                  <ButtonLink to="/catalogue" variant="secondary" size="sm">
                    Browse catalogue
                  </ButtonLink>
                </div>
              </div>
            ) : (
              <div className="table-wrap">
                <table className="table">
                  <thead>
                    <tr>
                      <th>Book</th>
                      <th>Copy</th>
                      <th>Checked out</th>
                      <th>Due</th>
                      <th className="cell-num">Renewals</th>
                      <th className="cell-actions">Actions</th>
                    </tr>
                  </thead>
                  <tbody>
                    {activeLoans.map((loan) => (
                      <tr key={loan.id} className={loan.overdue ? 'row-overdue' : undefined}>
                        <td className="cell-book">
                          <Link to={`/books/${loan.book_id}`} className="book-cell-title">
                            {loan.book_title}
                          </Link>
                        </td>
                        <td className="mono">{loan.barcode}</td>
                        <td className="num">{formatDate(loan.checked_out_at)}</td>
                        <td>
                          <span className="num">{formatDate(loan.due_at)}</span>
                          {loan.overdue && (
                            <>
                              {' '}
                              <Tag tone="bad">overdue</Tag>
                            </>
                          )}
                        </td>
                        <td className="cell-num">{loan.renewal_count}</td>
                        <td className="cell-actions">
                          <Button
                            size="sm"
                            variant="secondary"
                            disabled={loan.renewal_count >= 2}
                            onClick={() => void handleRenew(loan)}
                          >
                            Renew
                          </Button>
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
              <h2 className="section-title">My holds ({holds.length})</h2>
              {holds.length === 0 ? (
                <p className="muted">No active holds.</p>
              ) : (
                <ul className="list">
                  {holds.map((hold) => (
                    <li key={hold.id}>
                      <span>
                        <Link to={`/books/${hold.book_id}`}>{hold.book_title}</Link>{' '}
                        <Tag tone={hold.status === 'ready' ? 'ok' : 'warn'}>{hold.status}</Tag>
                        {hold.status === 'waiting' && <span className="muted small"> position {hold.position}</span>}
                        {hold.expires_at && hold.status === 'ready' && (
                          <span className="muted small"> · pickup by {formatDate(hold.expires_at)}</span>
                        )}
                      </span>
                      <Button size="sm" variant="danger" onClick={() => void handleCancelHold(hold)}>
                        Cancel
                      </Button>
                    </li>
                  ))}
                </ul>
              )}
            </div>

            <div className="panel">
              <h2 className="section-title">My fines</h2>
              <p className="muted small">
                Unpaid total: <strong className="num">£{unpaid.toFixed(2)}</strong>
              </p>
              {fines.length === 0 ? (
                <p className="muted">No fines on your account.</p>
              ) : (
                <ul className="list">
                  {fines.map((fine) => (
                    <li key={fine.id}>
                      <span>
                        <span className="num">£{fine.amount.toFixed(2)}</span> · {fine.reason} · {formatDate(fine.assessed_at)}
                      </span>
                      <Tag tone={fine.status === 'paid' ? 'ok' : fine.status === 'waived' ? 'neutral' : 'bad'}>
                        {fine.status}
                      </Tag>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          </div>

          <div className="panel">
            <h2 className="section-title">Loan history ({history.length})</h2>
            {history.length === 0 ? (
              <p className="muted">No returned loans yet.</p>
            ) : (
              <ul className="list">
                {history.map((loan) => (
                  <li key={loan.id}>
                    <span>
                      <Link to={`/books/${loan.book_id}`}>{loan.book_title}</Link>
                    </span>
                    <span className="muted small num">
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
