const API_BASE = import.meta.env.VITE_API_BASE ?? '/api';

export interface Book {
  id: number;
  isbn: string;
  title: string;
  author: string;
}

export interface BookListResponse {
  items: Book[];
  total: number;
  offset: number;
  limit: number;
}

export interface Neighbor {
  book: Book;
  weight: number;
}

export interface Recommendation {
  book: Book;
  distance: number;
}

export interface Edge {
  a: number;
  b: number;
  weight: number;
}

export interface PathResponse {
  path: Book[];
}

export interface CatalogStats {
  books: number;
  isbns: number;
  titles: number;
  avl_len: number;
  avl_height: number;
  graph_nodes: number;
  graph_edges: number;
  hash_load_factor: number;
}

export interface StatsResponse {
  db_books: number;
  db_edges: number;
  catalog: CatalogStats;
}

export interface CreateBookInput {
  isbn: string;
  title: string;
  author: string;
}

export class ApiError extends Error {
  status: number;
  code: string;

  constructor(message: string, status: number, code: string) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
  }
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(`${API_BASE}${path}`, {
    ...init,
    headers: {
      Accept: 'application/json',
      ...(init?.body ? { 'Content-Type': 'application/json' } : {}),
      ...init?.headers,
    },
  });

  if (!response.ok) {
    let message = `Request failed with status ${response.status}`;
    let code = 'unknown_error';
    try {
      const body = (await response.json()) as {
        error?: { code?: string; message?: string };
      };
      if (body.error?.message) message = body.error.message;
      if (body.error?.code) code = body.error.code;
    } catch {
      // Response was not JSON; keep the default message.
    }
    throw new ApiError(message, response.status, code);
  }

  if (response.status === 204) {
    return undefined as T;
  }
  return (await response.json()) as T;
}

function query(params: Record<string, string | number | undefined>): string {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value !== undefined && value !== '') search.set(key, String(value));
  }
  const serialized = search.toString();
  return serialized ? `?${serialized}` : '';
}

export function listBooks(options: {
  offset?: number;
  limit?: number;
  sort?: 'id' | 'title';
}): Promise<BookListResponse> {
  return request(`/books${query(options)}`);
}

export function getBook(id: number): Promise<Book> {
  return request(`/books/${id}`);
}

export function searchBooks(q: string, limit = 10): Promise<Book[]> {
  return request(`/search${query({ q, limit })}`);
}

export function rangeBooks(
  lo: string,
  hi: string,
  limit?: number,
): Promise<Book[]> {
  return request(`/books/range${query({ lo, hi, limit })}`);
}

export function createBook(input: CreateBookInput): Promise<Book> {
  return request('/books', {
    method: 'POST',
    body: JSON.stringify(input),
  });
}

export function deleteBook(id: number): Promise<void> {
  return request(`/books/${id}`, { method: 'DELETE' });
}

export function getNeighbors(id: number): Promise<Neighbor[]> {
  return request(`/books/${id}/neighbors`);
}

export function getRecommendations(
  id: number,
  depth = 2,
  limit = 10,
): Promise<Recommendation[]> {
  return request(`/books/${id}/recommendations${query({ depth, limit })}`);
}

export function getPath(from: number, to: number): Promise<PathResponse> {
  return request(`/path${query({ from, to })}`);
}

export function recordCoBorrow(a: number, b: number): Promise<Edge> {
  return request('/co-borrows', {
    method: 'POST',
    body: JSON.stringify({ a, b }),
  });
}

export function getStats(): Promise<StatsResponse> {
  return request('/stats');
}

export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  return 'Something went wrong';
}
