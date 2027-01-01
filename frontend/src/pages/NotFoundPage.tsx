import { ButtonLink } from '../components/ui/Button';
import EmptyState from '../components/ui/EmptyState';

export default function NotFoundPage() {
  return (
    <section>
      <EmptyState
        title="Page not found"
        action={
          <div className="actions">
            <ButtonLink to="/catalogue" variant="primary">
              Back to catalogue
            </ButtonLink>
            <ButtonLink to="/" variant="secondary">
              Home
            </ButtonLink>
          </div>
        }
      >
        That page does not exist.
      </EmptyState>
    </section>
  );
}
