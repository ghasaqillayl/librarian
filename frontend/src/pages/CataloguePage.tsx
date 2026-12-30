import { useEffect, useState } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import { errorMessage, listBooks, type BookListResponse } from '../api';

const PAGE_SIZE = 20;

export default function CataloguePage() {
  const [searchParams, setSearchParams] = useSearchParams();
  const rawOffset = Number(searchParams.get('offset') ?? '0');
  const offset = Number.isFinite(rawOffset) && rawOffset > 0 ? Math.floor(rawOffset) : 0;
  const sort = searchParams.get('sort') === 'title' ? 'title' : 'id';

  const [data, setData] = useState<BookListResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    listBooks({ offset, limit: PAGE_SIZE, sort })
      .then((response) => {
        if (cancelled) return;
        setData(response);
      })
      .catch((err) => {
        if (cancelled) return;
        setError(errorMessage(err));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [offset, sort]);

  function updateParams(nextOffset: number, nextSort: 'id' | 'title') {
    const next = new URLSearchParams();
    if (nextOffset > 0) next.set('offset', String(nextOffset));
    if (nextSort === 'title') next.set('sort', 'title');
    setSearchParams(next);
  }

  const total = data?.total ?? 0;
  const hasPrev = offset > 0;
  const hasNext = offset + PAGE_SIZE < total;

  return (
    <section>
      <header className="page-header">
        <div>
          <h1>Catalogue</h1>
          <p className="muted">
            {data ? `${total} book${total === 1 ? '' : 's'}` : 'Browse the library'}
          </p>
        </div>
        <div className="actions">
          <button
            type="button"
            className={sort === 'id' ? 'button active' : 'button'}
            onClick={() => updateParams(0, 'id')}
          >
            By id
          </button>
          <button
            type="button"
            className={sort === 'title' ? 'button active' : 'button'}
            onClick={() => updateParams(0, 'title')}
          >
            By title
          </button>
        </div>
      </header>

      {loading && <p className="state">Loading catalogue…</p>}
      {error && <p className="state error-text">Could not load catalogue: {error}</p>}

      {!loading && !error && data && (
        <>
          {data.items.length === 0 ? (
            <div className="empty">
              <p>No books in the catalogue yet.</p>
              <Link to="/add" className="button primary">
                Add the first book
              </Link>
            </div>
          ) : (
            <div className="table-wrap">
              <table className="table">
                <thead>
                  <tr>
                    <th>ID</th>
                    <th>Title</th>
                    <th>Author</th>
                    <th>ISBN</th>
                  </tr>
                </thead>
                <tbody>
                  {data.items.map((book) => (
                    <tr key={book.id}>
                      <td className="muted">{book.id}</td>
                      <td>
                        <Link to={`/books/${book.id}`}>{book.title}</Link>
                      </td>
                      <td>{book.author}</td>
                      <td className="mono">{book.isbn}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}

          <div className="pagination">
            <button
              type="button"
              className="button"
              disabled={!hasPrev}
              onClick={() => updateParams(Math.max(0, offset - PAGE_SIZE), sort)}
            >
              Previous
            </button>
            <span className="muted">
              Showing {data.items.length === 0 ? 0 : offset + 1}–
              {offset + data.items.length} of {total}
            </span>
            <button
              type="button"
              className="button"
              disabled={!hasNext}
              onClick={() => updateParams(offset + PAGE_SIZE, sort)}
            >
              Next
            </button>
          </div>
        </>
      )}
    </section>
  );
}
