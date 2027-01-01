import { useState, type FormEvent } from 'react';
import { Link } from 'react-router-dom';
import {
  ApiError,
  errorMessage,
  passwordStrength,
  resendVerificationCode,
  signup,
  verifySignupEmail,
  type PasswordStrength,
} from '../api';
import { Button, ButtonLink } from '../components/ui/Button';
import Notice from '../components/ui/Notice';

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
      const result = await verifySignupEmail(email.trim(), code.trim());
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
      const result = await resendVerificationCode(email.trim());
      setMessage(result.message);
    } catch (err) {
      setError(errorMessage(err));
    }
  }

  return (
    <>
      <div className="auth-steps" aria-label="Signup progress">
        <span className={step === 'details' ? 'auth-step current' : 'auth-step'}>Details</span>
        <span className={step === 'code' ? 'auth-step current' : 'auth-step'}>Verify</span>
        <span className={step === 'pending' ? 'auth-step current' : 'auth-step'}>Approval</span>
      </div>

      {step === 'details' && (
        <>
          <h1>Create an account</h1>
          <p className="page-subtitle">Patron signup with a console email-verification code and staff approval.</p>
          <form className="form-stack" onSubmit={handleDetails} noValidate>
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
              Display name
              <input
                value={displayName}
                onChange={(e) => setDisplayName(e.target.value)}
                autoComplete="name"
                required
              />
            </label>
            <label className="field">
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
            {error && <Notice tone="error">{error}</Notice>}
            <div className="form-actions">
              <Button type="submit" variant="primary" disabled={submitting}>
                {submitting ? 'Creating…' : 'Sign up'}
              </Button>
            </div>
          </form>
          <p className="auth-footer">
            Already have an account? <Link to="/login">Log in</Link>
          </p>
        </>
      )}

      {step === 'code' && (
        <>
          <h1>Verify your email</h1>
          <p className="page-subtitle">
            Enter the 6-digit signup verification code for <strong>{email}</strong>.
          </p>
          <form className="form-stack" onSubmit={handleCode} noValidate>
            <p className="hint">
              <strong>For now the code is printed in the server console.</strong> It expires in 5 minutes.
            </p>
            <label className="field">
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
            {message && <Notice tone="info">{message}</Notice>}
            {error && <Notice tone="error">{error}</Notice>}
            <div className="form-actions">
              <Button type="submit" variant="primary" disabled={submitting}>
                {submitting ? 'Verifying…' : 'Verify code'}
              </Button>
              <Button variant="secondary" onClick={() => void handleResend()}>
                Resend code
              </Button>
            </div>
          </form>
        </>
      )}

      {step === 'pending' && (
        <>
          <h1>Awaiting approval</h1>
          <p className="page-subtitle">Your email is verified.</p>
          <div className="form-stack">
            <p>
              {message ??
                'An admin or staff member must approve your account before you can log in.'}
            </p>
            <div className="form-actions">
              <ButtonLink to="/login" variant="secondary">
                Go to login
              </ButtonLink>
            </div>
          </div>
        </>
      )}
    </>
  );
}
