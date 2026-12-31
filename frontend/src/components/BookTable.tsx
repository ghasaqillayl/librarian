import { Link } from 'react-router-dom';
import Cover from './Cover';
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
  return (
    <div className="table-wrap">
      <table className="table">
        <thead>
          <tr>
            {showCover && <th>Cover</th>}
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
              {showCover && (
                <td>
                  <Cover coverId={book.cover_id} alt={`Cover of ${book.title}`} />
                </td>
              )}
              <td className="muted">{book.id}</td>
              <td>
                <Link to={`/books/${book.id}`}>{book.title}</Link>
              </td>
              {showAuthor && <td>{book.author}</td>}
              {showMeta && <td>{book.publish_year ?? '—'}</td>}
              {showMeta && <td>{book.language ?? '—'}</td>}
              <td className="mono">{book.isbn}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
