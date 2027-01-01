import { Link } from 'react-router-dom';
import Cover from './Cover';
import EmptyState from './ui/EmptyState';
import type { Book } from '../api';

interface Props {
  books: Book[];
  showAuthor?: boolean;
  showCover?: boolean;
  showMeta?: boolean;
}

export default function BookTable({
  books,
  showAuthor = false,
  showCover = false,
  showMeta = false,
}: Props) {
  if (books.length === 0) {
    return <EmptyState title="No books in that range.">Try lowercase bounds like “a” to “z”.</EmptyState>;
  }
  return (
    <div className="table-wrap">
      <table className="table">
        <thead>
          <tr>
            <th>ID</th>
            <th>Title</th>
            {showAuthor && <th>Author</th>}
            {showMeta && <th>Year</th>}
            {showMeta && <th>Lang</th>}
            <th>ISBN</th>
          </tr>
        </thead>
        <tbody>
          {books.map((book) => (
            <tr key={book.id}>
              <td className="muted num">{book.id}</td>
              <td className="cell-book">
                <div className="book-cell">
                  {showCover && <Cover coverId={book.cover_id} alt={`Cover of ${book.title}`} title={book.title} />}
                  <Link to={`/books/${book.id}`} className="book-cell-title">
                    {book.title}
                  </Link>
                </div>
              </td>
              {showAuthor && <td>{book.author}</td>}
              {showMeta && <td className="num">{book.publish_year ?? '—'}</td>}
              {showMeta && <td>{book.language ?? '—'}</td>}
              <td className="mono">{book.isbn}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
