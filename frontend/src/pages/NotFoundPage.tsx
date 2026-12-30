import { Link } from 'react-router-dom';

export default function NotFoundPage() {
  return (
    <section>
      <h1>Page not found</h1>
      <p className="muted">
        That page does not exist. <Link to="/">Back to the catalogue</Link>
      </p>
    </section>
  );
}
