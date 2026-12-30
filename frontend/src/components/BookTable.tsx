import { Link } from 'react-router-dom';
import type { Book } from '../api';

interface Props {
  books: Book[];
  showAuthor?: boolean;
}

export default function BookTable({ books, showAuthor = false }: Props) {
  return (
    <div className="table-wrap">
      <table className="table">
        <thead>
          <tr>
            <th>ID</th>
            <th>Title</th>
            {showAuthor && <th>Author</th>}
            <th>ISBN</th>
          </tr>
        </thead>
        <tbody>
          {books.map((book) => (
            <tr key={book.id}>
              <td className="muted">{book.id}</td>
              <td>
                <Link to={`/books/${book.id}`}>{book.title}</Link>
              </td>
              {showAuthor && <td>{book.author}</td>}
              <td className="mono">{book.isbn}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
