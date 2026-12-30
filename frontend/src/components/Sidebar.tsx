import { useEffect, useState, type FormEvent } from 'react';
import { NavLink, useNavigate } from 'react-router-dom';
import { errorMessage, searchBooks, type Book } from '../api';

const links = [
  { to: '/', label: 'Catalogue', end: true },
  { to: '/range', label: 'Range browse' },
  { to: '/add', label: 'Add book' },
  { to: '/stats', label: 'Stats' },
];

export default function Sidebar() {
  return (
    <aside className="sidebar">
      <div className="brand">
        <span className="brand-mark">L</span>
        <span>Librarian</span>
      </div>

      <SidebarSearch />

      <nav className="nav">
        {links.map((link) => (
          <NavLink
            key={link.to}
            to={link.to}
            end={link.end}
            className={({ isActive }) => (isActive ? 'nav-link active' : 'nav-link')}
          >
            {link.label}
          </NavLink>
        ))}
      </nav>
    </aside>
  );
}

function SidebarSearch() {
  const navigate = useNavigate();
  const [query, setQuery] = useState('');
  const [results, setResults] = useState<Book[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const trimmed = query.trim();
    if (!trimmed) {
      setResults([]);
      setLoading(false);
      setError(null);
      return;
    }

    let cancelled = false;
    setLoading(true);
    const timer = window.setTimeout(() => {
      searchBooks(trimmed, 10)
        .then((books) => {
          if (cancelled) return;
          setResults(books);
          setError(null);
        })
        .catch((err) => {
          if (cancelled) return;
          setResults([]);
          setError(errorMessage(err));
        })
        .finally(() => {
          if (!cancelled) setLoading(false);
        });
    }, 200);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [query]);

  function goToBook(book: Book) {
    navigate(`/books/${book.id}`);
    setQuery('');
    setResults([]);
  }

  function handleSubmit(event: FormEvent) {
    event.preventDefault();
    if (results.length > 0) goToBook(results[0]);
  }

  return (
    <div className="sidebar-search">
      <form onSubmit={handleSubmit}>
        <input
          type="search"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder="Search titles…"
          aria-label="Search titles by prefix"
        />
      </form>
      {loading && <p className="search-hint">Searching…</p>}
      {error && <p className="search-hint error-text">{error}</p>}
      {!loading && !error && query.trim() && results.length === 0 && (
        <p className="search-hint">No matching titles</p>
      )}
      {results.length > 0 && (
        <ul className="search-results">
          {results.map((book) => (
            <li key={book.id}>
              <button type="button" onClick={() => goToBook(book)}>
                <span className="search-title">{book.title}</span>
                <span className="search-meta">
                  #{book.id} · {book.author}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
