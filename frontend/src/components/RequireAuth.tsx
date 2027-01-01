import type { ReactNode } from 'react';
import { Navigate } from 'react-router-dom';
import { useAuth } from '../context/AuthContext';
import { ButtonLink } from './ui/Button';
import EmptyState from './ui/EmptyState';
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
      <EmptyState
        title="403 — Not authorised"
        action={
          <ButtonLink to="/catalogue" variant="primary">
            Back to catalogue
          </ButtonLink>
        }
      >
        Your account ({user.role}) does not have permission to view this page.
      </EmptyState>
    );
  }
  return <>{children}</>;
}
