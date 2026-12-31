import { useEffect, useMemo, useState, type FormEvent } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import Cover from '../components/Cover';
import {
  errorMessage,
  getFacets,
  listBooks,
  refreshCache,
  type BookListResponse,
  type Facets,
} from '../api';
import { useAuth } from '../context/AuthContext';

const PAGE_SIZE = 20;

export default function CataloguePage() {
  const { isStaff } = useAuth();
  const [searchParams, setSearchParams] = useSearchParams();
  const [facets, setFacets] = useState<Facets | null>(null);
  const [data, setData] = useState<BookListResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [refreshMessage, setRefreshMessage] = useState<string | null>(null);

  const q = searchParams.get('q') ?? '';
  const author = searchParams.get('author') ?? '';
  const genre = searchParams.get('genre') ?? '';
  const language = searchParams.get('language') ?? '';
  const yearFrom = searchParams.get('year_from') ?? '';
  const yearTo = searchParams.get('year_to') ?? '';
  const available = searchParams.get('available') === 'true';
  const sort = searchParams.get('sort') ?? '';
  const offset = Math.max(0, Math.floor(Number(searchParams.get('offset') ?? '0') || 0));

  const [form, setForm] = useState({ q, author, genre, language, yearFrom, yearTo, available });

  useEffect(() => {
    setForm({ q, author, genre, language, yearFrom, yearTo, available });
  }, [q, author, genre, language, yearFrom, yearTo, available]);

  useEffect(() => {
    getFacets()
      .then(setFacets)
      .catch(() => setFacets(null));
  }, []);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    listBooks({
      offset,
      limit: PAGE_SIZE,
      sort: sort || undefined,
      q: q || undefined,
      author: author || undefined,
      genre: genre || undefined,
      language: language || undefined,
      year_from: yearFrom ? Number(yearFrom) : undefined,
      year_to: yearTo ? Number(yearTo) : undefined,
      available: available || undefined,
    })
      .then((response) => {
        if (!cancelled) setData(response);
      })
      .catch((err) => {
        if (!cancelled) setError(errorMessage(err));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [offset, sort, q, author, genre, language, yearFrom, yearTo, available]);

  function applyParams(next: Record<string, string | undefined>, keepOffset = false) {
    const params = new URLSearchParams();
    const merged: Record<string, string | undefined> = {
      q,
      author,
      genre,
      language,
      year_from: yearFrom,
      year_to: yearTo,
      available: available ? 'true' : undefined,
      sort: sort || undefined,
      ...next,
    };
    for (const [key, value] of Object.entries(merged)) {
      if (value) params.set(key, value);
    }
    if (keepOffset && offset > 0) params.set('offset', String(offset));
    setSearchParams(params);
  }

  function handleSubmit(event: FormEvent) {
    event.preventDefault();
    applyParams({
      q: form.q.trim() || undefined,
      author: form.author.trim() || undefined,
      genre: form.genre || undefined,
      language: form.language || undefined,
      year_from: form.yearFrom || undefined,
      year_to: form.yearTo || undefined,
      available: form.available ? 'true' : undefined,
    });
  }

  async function handleRefresh() {
    setRefreshMessage(null);
    try {
      const status = await refreshCache();
      setRefreshMessage(`Catalogue refreshed (version ${status.version}).`);
      getFacets()
        .then(setFacets)
        .catch(() => undefined);
      // Trigger a reload of the current page.
      applyParams({}, true);
    } catch (err) {
      setRefreshMessage(errorMessage(err));
    }
  }

  const activeFilterCount = useMemo(
    () => [q, author, genre, language, yearFrom, yearTo].filter(Boolean).length + (available ? 1 : 0),
    [q, author, genre, language, yearFrom, yearTo, available],
  );

  const total = data?.total ?? 0;
  const hasPrev = offset > 0;
  const hasNext = offset + PAGE_SIZE < total;
  const page = Math.floor(offset / PAGE_SIZE) + 1;
  const pages = Math.max(1, Math.ceil(total / PAGE_SIZE));

  return (
    <section>
      <header className="page-header">
        <div>
          <h1>Catalogue</h1>
          <p className="muted">
            {data ? `${total.toLocaleString()} book${total === 1 ? '' : 's'}` : 'Browse the library'}
            {activeFilterCount > 0 ? ` · ${activeFilterCount} filter${activeFilterCount === 1 ? '' : 's'} active` : ''}
          </p>
        </div>
        <div className="actions">
          {isStaff && (
            <button type="button" className="button" onClick={() => void handleRefresh()}>
              Refresh catalogue
            </button>
          )}
          <Link to="/add" className="button">
            Add book
          </Link>
        </div>
      </header>
      {refreshMessage && <p className="muted">{refreshMessage}</p>}

      <form className="panel" onSubmit={handleSubmit}>
        <div className="form-row">
          <label className="grow">
            Search
            <input
              value={form.q}
              onChange={(e) => setForm({ ...form, q: e.target.value })}
              placeholder="Title, author or subject keywords"
            />
          </label>
          <label>
            Author
            <input
              value={form.author}
              onChange={(e) => setForm({ ...form, author: e.target.value })}
              placeholder="Any author name"
            />
          </label>
          <label className="narrow">
            Genre
            <select value={form.genre} onChange={(e) => setForm({ ...form, genre: e.target.value })}>
              <option value="">All genres</option>
              {facets?.genres.map(([name, count]) => (
                <option key={name} value={name}>
                  {name} ({count})
                </option>
              ))}
            </select>
          </label>
          <label className="narrow">
            Language
            <select value={form.language} onChange={(e) => setForm({ ...form, language: e.target.value })}>
              <option value="">All languages</option>
              {facets?.languages.map(([code, count]) => (
                <option key={code} value={code}>
                  {code} ({count})
                </option>
              ))}
            </select>
          </label>
          <label className="tiny">
            Year from
            <input
              type="number"
              value={form.yearFrom}
              onChange={(e) => setForm({ ...form, yearFrom: e.target.value })}
              placeholder={facets?.year_min ? String(facets.year_min) : '1900'}
            />
          </label>
          <label className="tiny">
            Year to
            <input
              type="number"
              value={form.yearTo}
              onChange={(e) => setForm({ ...form, yearTo: e.target.value })}
              placeholder={facets?.year_max ? String(facets.year_max) : '2026'}
            />
          </label>
        </div>
        <div className="form-row" style={{ marginTop: '0.75rem', alignItems: 'center' }}>
          <label className="checkbox-label">
            <input
              type="checkbox"
              checked={form.available}
              onChange={(e) => setForm({ ...form, available: e.target.checked })}
            />
            Available copies only
          </label>
          <div className="actions">
            <button type="submit" className="button primary">
              Apply filters
            </button>
            <button
              type="button"
              className="button"
              onClick={() => {
                setForm({ q: '', author: '', genre: '', language: '', yearFrom: '', yearTo: '', available: false });
                applyParams({
                  q: '',
                  author: '',
                  genre: '',
                  language: '',
                  year_from: '',
                  year_to: '',
                  available: '',
                });
              }}
            >
              Clear
            </button>
          </div>
          <label className="narrow" style={{ marginLeft: 'auto' }}>
            Sort
            <select value={sort} onChange={(e) => applyParams({ sort: e.target.value || undefined })}>
              <option value="">{q ? 'Relevance' : 'Title'}</option>
              <option value="title">Title</option>
              <option value="author">Author</option>
              <option value="year">Year</option>
              <option value="copies">Availability</option>
              <option value="id">ID</option>
            </select>
          </label>
        </div>
      </form>

      {loading && <p className="state">Loading catalogue…</p>}
      {error && <p className="state error-text">Could not load catalogue: {error}</p>}

      {!loading && !error && data && (
        <>
          {data.items.length === 0 ? (
            <div className="empty">
              <p>No books match your filters.</p>
              <button type="button" className="button" onClick={() => applyParams({ q: '', author: '', genre: '', language: '', year_from: '', year_to: '', available: '' })}>
                Clear filters
              </button>
            </div>
          ) : (
            <div className="table-wrap">
              <table className="table">
                <thead>
                  <tr>
                    <th>Cover</th>
                    <th>Title</th>
                    <th>Author</th>
                    <th>Year</th>
                    <th>Lang</th>
                    <th>Genre</th>
                    <th>Availability</th>
                  </tr>
                </thead>
                <tbody>
                  {data.items.map((book) => (
                    <tr key={book.id}>
                      <td>
                        <Cover coverId={book.cover_id} alt={`Cover of ${book.title}`} />
                      </td>
                      <td className="title-cell">
                        <Link to={`/books/${book.id}`}>{book.title}</Link>
                        <div className="muted small mono">{book.isbn}</div>
                      </td>
                      <td>{book.author}</td>
                      <td>{book.publish_year ?? '—'}</td>
                      <td>{book.language ?? '—'}</td>
                      <td>
                        <div className="chips">
                          {book.genres.slice(0, 2).map((g) => (
                            <span key={g} className="badge">
                              {g}
                            </span>
                          ))}
                        </div>
                      </td>
                      <td>
                        {book.total_copies === 0 ? (
                          <span className="muted small">No copies</span>
                        ) : book.available_copies > 0 ? (
                          <span className="badge status-approved">
                            {book.available_copies}/{book.total_copies} available
                          </span>
                        ) : (
                          <span className="badge status-suspended">0/{book.total_copies} available</span>
                        )}
                      </td>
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
              onClick={() => applyParams({ offset: offset - PAGE_SIZE > 0 ? String(offset - PAGE_SIZE) : undefined })}
            >
              Previous
            </button>
            <span className="muted">
              Page {page} of {pages} · showing {data.items.length === 0 ? 0 : offset + 1}–{offset + data.items.length} of {total}
            </span>
            <button
              type="button"
              className="button"
              disabled={!hasNext}
              onClick={() => applyParams({ offset: String(offset + PAGE_SIZE) })}
            >
              Next
            </button>
          </div>
        </>
      )}
    </section>
  );
}
