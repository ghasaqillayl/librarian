import { Button } from './Button';

interface Props {
  offset: number;
  count: number;
  total: number;
  page?: number;
  pages?: number;
  hasPrev: boolean;
  hasNext: boolean;
  onPrev: () => void;
  onNext: () => void;
}

export default function Pagination({ offset, count, total, page, pages, hasPrev, hasNext, onPrev, onNext }: Props) {
  const from = count === 0 ? 0 : offset + 1;
  const to = offset + count;
  return (
    <nav className="pagination" aria-label="Pagination">
      <span className="pagination-info">
        Showing {from}–{to} of {total.toLocaleString()}
      </span>
      <div className="pagination-controls">
        <Button size="sm" onClick={onPrev} disabled={!hasPrev}>
          Previous
        </Button>
        {page !== undefined && pages !== undefined && (
          <span className="pagination-page">
            Page {page} / {pages}
          </span>
        )}
        <Button size="sm" onClick={onNext} disabled={!hasNext}>
          Next
        </Button>
      </div>
    </nav>
  );
}
