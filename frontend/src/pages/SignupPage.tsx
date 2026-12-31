import { useState, type FormEvent } from 'react';
import { Link } from 'react-router-dom';
import {
  ApiError,
  errorMessage,
  passwordStrength,
  resend2fa,
  signup,
  verify2fa,
  type PasswordStrength,
} from '../api';

type Step = 'details' | 'code' | 'pending';

export default function SignupPage() {
  const [step, setStep] = useState<Step>('details');
  const [email, setEmail] = useState('');
  const [displayName, setDisplayName] = useState('');
  const [password, setPassword] = useState('');
  const [code, setCode] = useState('');
  const [strength, setStrength] = useState<PasswordStrength | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  async function checkStrength(value: string) {
    setPassword(value);
    if (!value) {
      setStrength(null);
      return;
    }
    try {
      const result = await passwordStrength(value, email, displayName);
      setStrength(result.strength);
    } catch {
      // Strength meter is advisory; ignore network errors here.
    }
  }

  async function handleDetails(event: FormEvent) {
    event.preventDefault();
    setError(null);
    setSubmitting(true);
    try {
      const result = await signup({ email: email.trim(), display_name: displayName.trim(), password });
      setMessage(result.message);
      setStep('code');
    } catch (err) {
      if (err instanceof ApiError && err.details) setStrength(err.details);
      setError(errorMessage(err));
    } finally {
      setSubmitting(false);
    }
  }

  async function handleCode(event: FormEvent) {
    event.preventDefault();
    setError(null);
    setSubmitting(true);
    try {
      const result = await verify2fa(email.trim(), code.trim());
      setMessage(result.message);
      setStep('pending');
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setSubmitting(false);
    }
  }

  async function handleResend() {
    setError(null);
    try {
      const result = await resend2fa(email.trim());
      setMessage(result.message);
    } catch (err) {
      setError(errorMessage(err));
    }
  }

  return (
    <section>
      <header className="page-header">
        <div>
          <h1>Create an account</h1>
          <p className="muted">Patron signup with email verification and staff approval.</p>
        </div>
      </header>

      {step === 'details' && (
        <form className="panel form-stack" onSubmit={handleDetails} noValidate>
          <label>
            Email
            <input
              type="email"
              value={email}
              onChange={(e) => setEmail(e.target.value)}
              autoComplete="email"
              required
            />
          </label>
          <label>
            Display name
            <input
              value={displayName}
              onChange={(e) => setDisplayName(e.target.value)}
              autoComplete="name"
              required
            />
          </label>
          <label>
            Password
            <input
              type="password"
              value={password}
              onChange={(e) => void checkStrength(e.target.value)}
              autoComplete="new-password"
              required
            />
            <span className="hint">Minimum 10 characters; assessed by zxcvbn (score ≥ 3).</span>
          </label>
          {strength && (
            <div className="strength">
              <div className="strength-bar">
                {[0, 1, 2, 3, 4].map((level) => (
                  <span
                    key={level}
                    className={level <= strength.score ? `strength-fill score-${strength.score}` : 'strength-fill'}
                  />
                ))}
              </div>
              <span className="hint">
                Strength {strength.score}/4
                {strength.warning ? ` — ${strength.warning}` : ''}
                {strength.suggestions.length > 0 ? ` · ${strength.suggestions.join('; ')}` : ''}
              </span>
            </div>
          )}
          {error && <p className="error-text">{error}</p>}
          <div className="actions">
            <button type="submit" className="button primary" disabled={submitting}>
              {submitting ? 'Creating…' : 'Sign up'}
            </button>
            <Link to="/login" className="button">
              Already have an account? Login
            </Link>
          </div>
        </form>
      )}

      {step === 'code' && (
        <form className="panel form-stack" onSubmit={handleCode} noValidate>
          <p>
            We sent a 6-digit code to your email. <strong>For now the code is printed in the server console.</strong>
            {' '}It expires in 5 minutes.
          </p>
          <label>
            6-digit code
            <input
              value={code}
              onChange={(e) => setCode(e.target.value)}
              inputMode="numeric"
              maxLength={6}
              placeholder="000000"
              required
            />
          </label>
          {message && <p className="muted">{message}</p>}
          {error && <p className="error-text">{error}</p>}
          <div className="actions">
            <button type="submit" className="button primary" disabled={submitting}>
              {submitting ? 'Verifying…' : 'Verify code'}
            </button>
            <button type="button" className="button" onClick={() => void handleResend()}>
              Resend code
            </button>
          </div>
        </form>
      )}

      {step === 'pending' && (
        <div className="panel">
          <h2>Awaiting approval</h2>
          <p>{message ?? 'Your email is verified. An admin or staff member must approve your account before you can log in.'}</p>
          <Link to="/login" className="button">
            Go to login
          </Link>
        </div>
      )}
    </section>
  );
}
