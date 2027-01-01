import { Link, Outlet } from 'react-router-dom';

export default function AuthLayout() {
  return (
    <div className="auth-shell">
      <div className="auth-top">
        <Link to="/" className="auth-brand">
          <span className="brand-mark">L</span>
          <span>Librarian</span>
        </Link>
        <Link to="/" className="auth-back">
          ← Back to home
        </Link>
      </div>
      <div className="auth-card">
        <Outlet />
      </div>
    </div>
  );
}
