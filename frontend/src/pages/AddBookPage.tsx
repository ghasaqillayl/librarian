import { useState, type FormEvent } from 'react';
import { Link, useNavigate } from 'react-router-dom';
import { createBook, errorMessage } from '../api';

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
      <header className="page-header">
        <div>
          <h1>Add book</h1>
          <p className="muted">Add a new title to the catalogue.</p>
        </div>
      </header>

      <form className="panel form-stack" onSubmit={handleSubmit} noValidate>
        <label>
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

        <label>
          Title
          <input
            value={title}
            onChange={(event) => setTitle(event.target.value)}
            placeholder="Effective Java"
          />
        </label>

        <label>
          Author
          <input
            value={author}
            onChange={(event) => setAuthor(event.target.value)}
            placeholder="Joshua Bloch"
          />
        </label>

        {error && <p className="error-text">{error}</p>}

        <div className="actions">
          <button type="submit" className="button primary" disabled={submitting}>
            {submitting ? 'Adding…' : 'Add book'}
          </button>
          <Link to="/" className="button">
            Cancel
          </Link>
        </div>
      </form>
    </section>
  );
}
