import { useEffect, useState, type FormEvent } from 'react';
import { Link, NavLink, useNavigate } from 'react-router-dom';
import { errorMessage, getCacheStatus, refreshCache, searchBooks, type Book, type CacheStatus } from '../api';
import { useAuth } from '../context/AuthContext';

interface NavItem {
  to: string;
  label: string;
  end?: boolean;
}

export default function Sidebar() {
  const { user, isStaff, isAdmin, logout } = useAuth();
  const navigate = useNavigate();
  const [cache, setCache] = useState<CacheStatus | null>(null);

  async function loadCache() {
    try {
      setCache(await getCacheStatus());
    } catch {
      setCache(null);
    }
  }

  useEffect(() => {
    void loadCache();
  }, []);

  async function handleLogout() {
    await logout();
    void navigate('/login');
  }

  const publicLinks: NavItem[] = [
    { to: '/', label: 'Catalogue', end: true },
    { to: '/range', label: 'Range browse' },
  ];
  const staffLinks: NavItem[] = [
    { to: '/copies', label: 'Copies inventory' },
    { to: '/circulation', label: 'Circulation desk' },
    { to: '/analytics', label: 'Analytics' },
    { to: '/admin', label: 'Admin' },
    { to: '/add', label: 'Add book' },
  ];
  const patronLinks: NavItem[] = [{ to: '/my-library', label: 'My Library' }];
  const systemLinks: NavItem[] = [{ to: '/stats', label: 'System stats' }];

  return (
    <aside className="sidebar">
      <div className="brand">
        <span className="brand-mark">L</span>
        <span>Librarian</span>
      </div>

      <SidebarSearch />

      <nav className="nav">
        {publicLinks.map((link) => (
          <NavItemLink key={link.to} item={link} />
        ))}
        {isStaff && staffLinks.map((link) => <NavItemLink key={link.to} item={link} />)}
        {user?.role === 'patron' && patronLinks.map((link) => <NavItemLink key={link.to} item={link} />)}
        {systemLinks.map((link) => (
          <NavItemLink key={link.to} item={link} />
        ))}
      </nav>

      <div className="cache-pill">
        {cache ? (
          <>
            <span className={cache.stale ? 'dot stale' : 'dot'} />
            <span className="small">
              Cache v{cache.version} · {cache.stale ? 'stale' : 'fresh'}
            </span>
            {isStaff && (
              <button
                type="button"
                className="link-button small"
                onClick={() => void refreshCache().then(setCache).catch(() => loadCache())}
              >
                Refresh
              </button>
            )}
          </>
        ) : (
          <span className="small">Cache status unavailable</span>
        )}
      </div>

      <div className="sidebar-user">
        {user ? (
          <>
            <span className="user-name">{user.display_name}</span>
            <span className="user-role small">
              {user.role}
              {user.card_number ? ` · ${user.card_number}` : ''}
            </span>
            <button type="button" className="button small" onClick={() => void handleLogout()}>
              Log out
            </button>
          </>
        ) : (
          <>
            <Link to="/login" className="nav-link">
              Login
            </Link>
            <Link to="/signup" className="nav-link">
              Sign up
            </Link>
          </>
        )}
        {isAdmin ? <span className="user-role small">admin tools enabled</span> : null}
      </div>
    </aside>
  );
}

function NavItemLink({ item }: { item: NavItem }) {
  return (
    <NavLink
      to={item.to}
      end={item.end}
      className={({ isActive }) => (isActive ? 'nav-link active' : 'nav-link')}
    >
      {item.label}
    </NavLink>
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
    void navigate(`/books/${book.id}`);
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
