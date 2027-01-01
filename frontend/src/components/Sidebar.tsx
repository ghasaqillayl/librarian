import { useEffect, useRef, useState, type FormEvent } from 'react';
import { Link, NavLink, useLocation, useNavigate } from 'react-router-dom';
import { errorMessage, getCacheStatus, searchBooks, type Book, type CacheStatus } from '../api';
import { useAuth } from '../context/AuthContext';
import { Button, ButtonLink } from './ui/Button';

interface NavItemDef {
  to: string;
  label: string;
  end?: boolean;
}

interface NavGroupDef {
  id: string;
  label: string;
  tone: string;
  items: NavItemDef[];
}

function initials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return '?';
  const first = parts[0].charAt(0);
  const last = parts.length > 1 ? parts[parts.length - 1].charAt(0) : '';
  return `${first}${last}`.toUpperCase();
}

export default function Sidebar() {
  const { user, isStaff, logout } = useAuth();
  const location = useLocation();
  const navigate = useNavigate();
  const [cache, setCache] = useState<CacheStatus | null>(null);
  const [menuOpen, setMenuOpen] = useState(false);

  useEffect(() => {
    getCacheStatus()
      .then(setCache)
      .catch(() => setCache(null));
  }, []);

  useEffect(() => {
    setMenuOpen(false);
  }, [location.pathname]);

  async function handleLogout() {
    await logout();
    void navigate('/login');
  }

  const groups: NavGroupDef[] = [
    {
      id: 'catalogue',
      label: 'Catalogue',
      tone: 'catalogue',
      items: [
        { to: '/catalogue', label: 'Catalogue', end: true },
        { to: '/range', label: 'Title range' },
      ],
    },
  ];
  if (isStaff) {
    groups.push(
      {
        id: 'desk',
        label: 'Desk',
        tone: 'desk',
        items: [
          { to: '/circulation', label: 'Circulation' },
          { to: '/copies', label: 'Copies' },
        ],
      },
      {
        id: 'insights',
        label: 'Insights',
        tone: 'insights',
        items: [{ to: '/analytics', label: 'Analytics' }],
      },
      {
        id: 'admin',
        label: 'Administration',
        tone: 'admin',
        items: [{ to: '/admin', label: 'Admin' }],
      },
    );
  }
  if (user) {
    groups.push({
      id: 'account',
      label: 'My account',
      tone: 'account',
      items: [{ to: '/my-library', label: 'My Library' }],
    });
  }

  return (
    <aside className={menuOpen ? 'sidebar sidebar-open' : 'sidebar'}>
      <div className="sidebar-top">
        <Link to="/" className="brand">
          <span className="brand-mark">L</span>
          <span className="brand-copy">
            <span className="brand-name">Librarian</span>
            <span className="brand-sub">Catalogue &amp; circulation</span>
          </span>
        </Link>
        <button
          type="button"
          className="menu-toggle"
          aria-expanded={menuOpen}
          aria-controls="sidebar-body"
          onClick={() => setMenuOpen((open) => !open)}
        >
          {menuOpen ? 'Close' : 'Menu'}
        </button>
      </div>

      <div id="sidebar-body" className="sidebar-body">
        <SidebarSearch />

        <nav className="nav" aria-label="Main navigation">
          {groups.map((group) => (
            <div key={group.id} className={`nav-group tone-${group.tone}`}>
              <p className="nav-group-label">
                <span className="nav-group-dot" aria-hidden="true" />
                {group.label}
              </p>
              {group.items.map((item) => (
                <NavLink
                  key={item.to}
                  to={item.to}
                  end={item.end}
                  className={({ isActive }) => (isActive ? 'nav-link active' : 'nav-link')}
                >
                  {item.label}
                </NavLink>
              ))}
            </div>
          ))}
        </nav>

        <div className="sidebar-footer">
          <Link to="/stats" className="sidebar-utility">
            System stats
          </Link>
          <div className="cache-status">
            {cache ? (
              <>
                <span className={cache.stale ? 'dot stale' : 'dot'} aria-hidden="true" />
                <span>
                  Cache v{cache.version} · {cache.stale ? 'stale' : 'fresh'}
                </span>
              </>
            ) : (
              <span>Cache status unavailable</span>
            )}
          </div>
          {user ? (
            <div className="sidebar-user">
              <span className="user-tile" aria-hidden="true">
                {initials(user.display_name)}
              </span>
              <span className="user-meta">
                <span className="user-name">{user.display_name}</span>
                <span className="user-role">
                  {user.role}
                  {user.card_number ? ` · ${user.card_number}` : ''}
                </span>
              </span>
              <Button variant="ghost" size="sm" onClick={() => void handleLogout()}>
                Log out
              </Button>
            </div>
          ) : (
            <div className="sidebar-guest-actions">
              <ButtonLink to="/login" variant="primary" size="sm">
                Log in
              </ButtonLink>
              <ButtonLink to="/signup" variant="ghost" size="sm">
                Create account
              </ButtonLink>
            </div>
          )}
        </div>
      </div>
    </aside>
  );
}

function SidebarSearch() {
  const navigate = useNavigate();
  const inputRef = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState('');
  const [results, setResults] = useState<Book[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    function handleKeyDown(event: KeyboardEvent) {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        inputRef.current?.focus();
      }
    }
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, []);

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
    <div className="quick-jump">
      <form onSubmit={handleSubmit}>
        <input
          ref={inputRef}
          type="search"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder="Jump to title or author…"
          aria-label="Quick jump: search titles by prefix"
        />
        <kbd>Ctrl K</kbd>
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
