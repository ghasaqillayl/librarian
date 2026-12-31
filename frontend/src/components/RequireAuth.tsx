import type { ReactNode } from 'react';
import { Link, Navigate } from 'react-router-dom';
import { useAuth } from '../context/AuthContext';
import type { Role } from '../api';

export default function RequireAuth({
  roles,
  children,
}: {
  roles?: Role[];
  children: ReactNode;
}) {
  const { user, loading } = useAuth();

  if (loading) return <p className="state">Checking session…</p>;
  if (!user) return <Navigate to="/login" replace />;

  if (roles && !roles.includes(user.role)) {
    return (
      <section>
        <div className="empty">
          <h1>403 — Not authorised</h1>
          <p>Your account ({user.role}) does not have permission to view this page.</p>
          <Link to="/" className="button primary">
            Back to catalogue
          </Link>
        </div>
      </section>
    );
  }
  return <>{children}</>;
}
