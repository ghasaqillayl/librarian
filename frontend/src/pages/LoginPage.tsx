import { useState, type FormEvent } from 'react';
import { Link, useNavigate } from 'react-router-dom';
import { errorMessage, login, type User } from '../api';
import { useAuth } from '../context/AuthContext';
import { Button } from '../components/ui/Button';
import Notice from '../components/ui/Notice';

export default function LoginPage() {
  const navigate = useNavigate();
  const { setUser } = useAuth();
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    setSubmitting(true);
    try {
      const user: User = await login(email.trim(), password);
      setUser(user);
      void navigate('/catalogue');
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <>
      <h1>Log in</h1>
      <p className="page-subtitle">Sign in with your library account.</p>
      <form className="form-stack" onSubmit={handleSubmit} noValidate>
        <label className="field">
          Email
          <input
            type="email"
            value={email}
            onChange={(e) => setEmail(e.target.value)}
            autoComplete="email"
            required
          />
        </label>
        <label className="field">
          Password
          <input
            type="password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            autoComplete="current-password"
            required
          />
        </label>
        {error && <Notice tone="error">{error}</Notice>}
        <div className="form-actions">
          <Button type="submit" variant="primary" disabled={submitting}>
            {submitting ? 'Signing in…' : 'Sign in'}
          </Button>
        </div>
      </form>
      <p className="auth-footer">
        New patron? <Link to="/signup">Create an account</Link>
      </p>
    </>
  );
}
