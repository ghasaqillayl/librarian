import { useState, type FormEvent } from 'react';
import { useNavigate } from 'react-router-dom';
import { createBook, errorMessage } from '../api';
import { Button, ButtonLink } from '../components/ui/Button';
import Notice from '../components/ui/Notice';
import PageHeader from '../components/ui/PageHeader';

function normaliseIsbn(value: string): string {
  return value.replace(/[^0-9A-Za-z]/g, '').toUpperCase();
}

export default function AddBookPage() {
  const navigate = useNavigate();
  const [isbn, setIsbn] = useState('');
  const [title, setTitle] = useState('');
  const [author, setAuthor] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    setError(null);

    if (!normaliseIsbn(isbn)) {
      setError('ISBN is required.');
      return;
    }
    if (!title.trim()) {
      setError('Title is required.');
      return;
    }
    if (!author.trim()) {
      setError('Author is required.');
      return;
    }

    setSubmitting(true);
    try {
      const created = await createBook({ isbn, title, author });
      navigate(`/books/${created.id}`);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setSubmitting(false);
    }
  }

  const normalisedPreview = normaliseIsbn(isbn);

  return (
    <section>
      <PageHeader
        title="Add book"
        subtitle="Add a new title to the catalogue."
        back={{ to: '/catalogue', label: 'Back to catalogue' }}
      />

      <form className="panel form-stack" onSubmit={handleSubmit} noValidate>
        <label className="field">
          ISBN
          <input
            value={isbn}
            onChange={(event) => setIsbn(event.target.value)}
            placeholder="978-0-13-468599-1"
          />
          <span className="hint">
            Normalised: <span className="mono">{normalisedPreview || '—'}</span>
          </span>
        </label>

        <label className="field">
          Title
          <input
            value={title}
            onChange={(event) => setTitle(event.target.value)}
            placeholder="Effective Java"
          />
        </label>

        <label className="field">
          Author
          <input
            value={author}
            onChange={(event) => setAuthor(event.target.value)}
            placeholder="Joshua Bloch"
          />
        </label>

        {error && <Notice tone="error">{error}</Notice>}

        <div className="form-actions">
          <Button type="submit" variant="primary" disabled={submitting}>
            {submitting ? 'Adding…' : 'Add book'}
          </Button>
          <ButtonLink to="/catalogue" variant="ghost">
            Cancel
          </ButtonLink>
        </div>
      </form>
    </section>
  );
}
