import { useEffect, useMemo, useState, type FormEvent } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import Cover from '../components/Cover';
import { Button, ButtonLink } from '../components/ui/Button';
import EmptyState from '../components/ui/EmptyState';
import Notice from '../components/ui/Notice';
import PageHeader from '../components/ui/PageHeader';
import Pagination from '../components/ui/Pagination';
import Tag from '../components/ui/Tag';
import {
  errorMessage,
  getFacets,
  listBooks,
  type BookListResponse,
  type Facets,
} from '../api';
import { useAuth } from '../context/AuthContext';

const PAGE_SIZE = 20;

const EMPTY_FORM = {
  q: '',
  author: '',
  genre: '',
  language: '',
  yearFrom: '',
  yearTo: '',
  available: false,
};

export default function CataloguePage() {
  const { isStaff } = useAuth();
  const [searchParams, setSearchParams] = useSearchParams();
  const [facets, setFacets] = useState<Facets | null>(null);
  const [data, setData] = useState<BookListResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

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
      q: q || undefined,
      author: author || undefined,
      genre: genre || undefined,
      language: language || undefined,
      year_from: yearFrom || undefined,
      year_to: yearTo || undefined,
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

  function clearAll() {
    setForm(EMPTY_FORM);
    applyParams({
      q: undefined,
      author: undefined,
      genre: undefined,
      language: undefined,
      year_from: undefined,
      year_to: undefined,
      available: undefined,
    });
  }

  const activeFilterCount = useMemo(
    () => [q, author, genre, language, yearFrom, yearTo].filter(Boolean).length + (available ? 1 : 0),
    [q, author, genre, language, yearFrom, yearTo, available],
  );

  const chips: { key: string; label: string; clear: () => void }[] = [];
  if (q) chips.push({ key: 'q', label: `Search: “${q}”`, clear: () => applyParams({ q: undefined }) });
  if (author) chips.push({ key: 'author', label: `Author: ${author}`, clear: () => applyParams({ author: undefined }) });
  if (genre) chips.push({ key: 'genre', label: `Genre: ${genre}`, clear: () => applyParams({ genre: undefined }) });
  if (language)
    chips.push({ key: 'language', label: `Language: ${language}`, clear: () => applyParams({ language: undefined }) });
  if (yearFrom || yearTo) {
    chips.push({
      key: 'year',
      label: `Year: ${yearFrom || '…'}–${yearTo || '…'}`,
      clear: () => applyParams({ year_from: undefined, year_to: undefined }),
    });
  }
  if (available)
    chips.push({ key: 'available', label: 'Available only', clear: () => applyParams({ available: undefined }) });

  const total = data?.total ?? 0;
  const hasPrev = offset > 0;
  const hasNext = offset + PAGE_SIZE < total;
  const page = Math.floor(offset / PAGE_SIZE) + 1;
  const pages = Math.max(1, Math.ceil(total / PAGE_SIZE));

  return (
    <section>
      <PageHeader
        title="Catalogue"
        subtitle={
          data
            ? `${total.toLocaleString()} book${total === 1 ? '' : 's'}${
                activeFilterCount > 0 ? ` · ${activeFilterCount} filter${activeFilterCount === 1 ? '' : 's'} active` : ''
              }`
            : 'Browse the library'
        }
        actions={
          isStaff ? (
            <ButtonLink to="/add" variant="primary">
              Add book
            </ButtonLink>
          ) : undefined
        }
      />

      <form className="filter-bar" onSubmit={handleSubmit}>
        <div className="filter-row">
          <label className="field field-grow">
            Search
            <input
              value={form.q}
              onChange={(e) => setForm({ ...form, q: e.target.value })}
              placeholder="Title, author or subject keywords"
            />
          </label>
          <label className="field field-narrow">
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
          <label className="field field-narrow">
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
          <label className="field field-narrow">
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
        <div className="filter-row">
          <label className="field">
            Author
            <input
              value={form.author}
              onChange={(e) => setForm({ ...form, author: e.target.value })}
              placeholder="Any author name"
            />
          </label>
          <label className="field field-tiny">
            Year from
            <input
              type="number"
              value={form.yearFrom}
              onChange={(e) => setForm({ ...form, yearFrom: e.target.value })}
              placeholder={facets?.year_min ? String(facets.year_min) : '1900'}
            />
          </label>
          <label className="field field-tiny">
            Year to
            <input
              type="number"
              value={form.yearTo}
              onChange={(e) => setForm({ ...form, yearTo: e.target.value })}
              placeholder={facets?.year_max ? String(facets.year_max) : '2026'}
            />
          </label>
          <label className="checkbox-field">
            <input
              type="checkbox"
              checked={form.available}
              onChange={(e) => setForm({ ...form, available: e.target.checked })}
            />
            Available only
          </label>
          <div className="filter-actions">
            <Button type="submit" variant="secondary">
              Apply
            </Button>
            <Button variant="ghost" onClick={clearAll}>
              Clear
            </Button>
          </div>
        </div>
        {chips.length > 0 && (
          <div className="filter-chips">
            <span className="filter-chips-label">Active</span>
            {chips.map((chip) => (
              <button
                key={chip.key}
                type="button"
                className="filter-chip"
                aria-label={`Remove filter ${chip.label}`}
                onClick={chip.clear}
              >
                {chip.label}
                <span className="x" aria-hidden="true">
                  ×
                </span>
              </button>
            ))}
          </div>
        )}
      </form>

      {error && <Notice tone="error">Could not load catalogue: {error}</Notice>}
      {loading && <p className="state">Loading catalogue…</p>}

      {!loading && data && (
        <>
          {data.items.length === 0 ? (
            <EmptyState
              title="No books match your filters."
              action={
                <Button variant="secondary" onClick={clearAll}>
                  Clear filters
                </Button>
              }
            />
          ) : (
            <div className="table-wrap">
              <table className="table">
                <thead>
                  <tr>
                    <th>Book</th>
                    <th className="cell-num">Year</th>
                    <th>Lang</th>
                    <th>Genres</th>
                    <th>Availability</th>
                  </tr>
                </thead>
                <tbody>
                  {data.items.map((book) => (
                    <tr key={book.id}>
                      <td className="cell-book">
                        <div className="book-cell">
                          <Cover coverId={book.cover_id} alt={`Cover of ${book.title}`} title={book.title} />
                          <div className="book-cell-text">
                            <Link to={`/books/${book.id}`} className="book-cell-title">
                              {book.title}
                            </Link>
                            <span className="book-cell-meta">
                              {book.author} · <span className="mono">{book.isbn}</span>
                            </span>
                          </div>
                        </div>
                      </td>
                      <td className="cell-num">{book.publish_year ?? '—'}</td>
                      <td>{book.language ?? '—'}</td>
                      <td className="wrap">
                        {book.genres.length === 0 ? (
                          <span className="muted">—</span>
                        ) : (
                          <div className="chips">
                            {book.genres.slice(0, 2).map((g) => (
                              <span key={g} className="chip">
                                {g}
                              </span>
                            ))}
                          </div>
                        )}
                      </td>
                      <td>
                        {book.total_copies === 0 ? (
                          <Tag tone="neutral">No copies</Tag>
                        ) : book.available_copies > 0 ? (
                          <Tag tone="ok">
                            {book.available_copies}/{book.total_copies} available
                          </Tag>
                        ) : (
                          <Tag tone="bad">
                            0/{book.total_copies} available
                          </Tag>
                        )}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}

          <Pagination
            offset={offset}
            count={data.items.length}
            total={total}
            page={page}
            pages={pages}
            hasPrev={hasPrev}
            hasNext={hasNext}
            onPrev={() => applyParams({ offset: offset - PAGE_SIZE > 0 ? String(offset - PAGE_SIZE) : undefined })}
            onNext={() => applyParams({ offset: String(offset + PAGE_SIZE) })}
          />
        </>
      )}
    </section>
  );
}
