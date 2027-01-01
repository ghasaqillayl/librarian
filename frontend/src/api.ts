const API_BASE = import.meta.env.VITE_API_BASE ?? '/api';

export type Role = 'admin' | 'staff' | 'patron';
export type UserStatus = 'pending' | 'approved' | 'rejected' | 'suspended';

export interface User {
  id: number;
  email: string;
  display_name: string;
  role: Role;
  status: UserStatus;
  card_number: string | null;
  created_at: string;
}

export interface Book {
  id: number;
  isbn: string;
  title: string;
  author: string;
  publish_year: number | null;
  language: string | null;
  publisher: string | null;
  cover_id: number | null;
  genres: string[];
  subjects: string[];
  available_copies: number;
  total_copies: number;
  popularity: number;
}

export interface BookListResponse {
  items: Book[];
  total: number;
  offset: number;
  limit: number;
}

export interface BookQuery {
  offset?: number;
  limit?: number;
  sort?: string;
  dir?: 'asc' | 'desc';
  q?: string;
  author?: string;
  genre?: string;
  subject?: string;
  language?: string;
  year_from?: number;
  year_to?: number;
  available?: boolean;
}

export interface Facets {
  genres: [string, number][];
  languages: [string, number][];
  authors: [string, number][];
  subjects: [string, number][];
  year_min: number | null;
  year_max: number | null;
}

export interface Neighbor {
  book: Book;
  weight: number;
  score: number;
  last_coborrow_at: string | null;
}

export interface Recommendation {
  book: Book;
  distance: number;
  score: number;
  last_coborrow_at: string | null;
}

export interface Edge {
  a: number;
  b: number;
  weight: number;
  score: number;
  last_coborrow_at: string | null;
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
  inverted_terms: number;
  recommendation_cache_len: number;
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

export interface PasswordStrength {
  score: number;
  guesses_log10: number;
  warning: string | null;
  suggestions: string[];
}

export interface PasswordStrengthResponse {
  strength: PasswordStrength;
  acceptable_patron: boolean;
  acceptable_staff: boolean;
}

export interface UserListResponse {
  items: User[];
  total: number;
  offset: number;
  limit: number;
}

export interface CacheStatus {
  last_refresh: string | null;
  version: number;
  db_books: number;
  catalog_books: number;
  db_edges: number;
  catalog_edges: number;
  stale: boolean;
}

export interface Copy {
  id: number;
  book_id: number;
  barcode: string;
  shelf: string;
  condition: string;
  status: string;
  acquired_at: string;
  notes: string | null;
  book_title: string;
  book_author: string;
  active_loan_id: number | null;
}

export interface Loan {
  id: number;
  copy_id: number;
  book_id: number;
  patron_id: number;
  checked_out_at: string;
  due_at: string;
  returned_at: string | null;
  renewal_count: number;
  book_title: string;
  book_author: string;
  patron_name: string;
  barcode: string;
  overdue: boolean;
}

export interface Hold {
  id: number;
  book_id: number;
  patron_id: number;
  placed_at: string;
  expires_at: string | null;
  status: string;
  position: number;
  book_title: string;
  patron_name: string;
  copy_id: number | null;
}

export interface Fine {
  id: number;
  patron_id: number;
  loan_id: number | null;
  amount: number;
  reason: string;
  assessed_at: string;
  paid_at: string | null;
  status: string;
  patron_name: string;
}

export interface Paged<T> {
  items: T[];
  total: number;
  offset: number;
  limit: number;
}

export interface Analytics {
  days: number;
  overview: {
    books: number;
    copies: number;
    available_copies: number;
    active_loans: number;
    overdue_loans: number;
    approved_patrons: number;
    pending_patrons: number;
    active_holds: number;
    unpaid_fines: number;
    coborrow_edges: number;
    cache_last_refresh: string | null;
  };
  timeseries: { day: string; checkouts: number; returns: number; renewals: number }[];
  top_books: {
    id: number;
    title: string;
    author: string;
    publish_year: number | null;
    language: string | null;
    cover_id: number | null;
    loans: number;
  }[];
  top_authors: { label: string; count: number }[];
  by_genre: { label: string; count: number }[];
  by_language: { label: string; count: number }[];
  inventory: {
    by_condition: { label: string; count: number }[];
    by_status: { label: string; count: number }[];
    shelves: number;
    availability_rate: number;
  };
  patron_activity: {
    top_patrons: { label: string; count: number }[];
    approval_queue: number;
    unpaid_fine_total: number;
  };
}

export interface RecentCoborrow {
  a: number;
  b: number;
  title_a: string;
  title_b: string;
  weight: number;
  score: number;
  last_coborrow_at: string;
}

export class ApiError extends Error {
  status: number;
  code: string;
  details?: PasswordStrength;

  constructor(message: string, status: number, code: string, details?: PasswordStrength) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
    this.details = details;
  }
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(`${API_BASE}${path}`, {
    ...init,
    credentials: 'include',
    headers: {
      Accept: 'application/json',
      ...(init?.body ? { 'Content-Type': 'application/json' } : {}),
      ...init?.headers,
    },
  });

  if (!response.ok) {
    let message = `Request failed with status ${response.status}`;
    let code = 'unknown_error';
    let details: PasswordStrength | undefined;
    try {
      const body = (await response.json()) as {
        error?: { code?: string; message?: string; details?: PasswordStrength };
      };
      if (body.error?.message) message = body.error.message;
      if (body.error?.code) code = body.error.code;
      details = body.error?.details;
    } catch {
      // Response was not JSON; keep the default message.
    }
    throw new ApiError(message, response.status, code, details);
  }

  if (response.status === 204) {
    return undefined as T;
  }
  return (await response.json()) as T;
}

function query(params: Record<string, string | number | boolean | undefined | null>): string {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value !== undefined && value !== null && value !== '') search.set(key, String(value));
  }
  const serialized = search.toString();
  return serialized ? `?${serialized}` : '';
}

// ---- Catalogue ------------------------------------------------------------

export function listBooks(options: BookQuery): Promise<BookListResponse> {
  return request(`/books${query(options as Record<string, string | number | boolean | undefined>)}`);
}

export function getBook(id: number): Promise<Book> {
  return request(`/books/${id}`);
}

export function searchBooks(q: string, limit = 10, field?: 'title' | 'author' | 'patron'): Promise<Book[]> {
  return request(`/search${query({ q, limit, field })}`);
}

export function searchFullText(q: string, limit = 20): Promise<Book[]> {
  return request(`/search${query({ q, limit, mode: 'full' })}`);
}

export function searchAuthors(q: string, limit = 10): Promise<string[]> {
  return request(`/search${query({ q, limit, field: 'author' })}`);
}

export function searchPatrons(q: string, limit = 10): Promise<string[]> {
  return request(`/search${query({ q, limit, field: 'patron' })}`);
}

export function getFacets(): Promise<Facets> {
  return request('/facets');
}

export function rangeBooks(lo: string, hi: string, limit?: number): Promise<Book[]> {
  return request(`/books/range${query({ lo, hi, limit })}`);
}

export function createBook(input: CreateBookInput): Promise<Book> {
  return request('/books', { method: 'POST', body: JSON.stringify(input) });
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
  halfLifeDays = 90,
): Promise<Recommendation[]> {
  return request(`/books/${id}/recommendations${query({ depth, limit, half_life_days: halfLifeDays })}`);
}

export function getPath(from: number, to: number): Promise<PathResponse> {
  return request(`/path${query({ from, to })}`);
}

export function recordCoBorrow(a: number, b: number): Promise<Edge> {
  return request('/co-borrows', { method: 'POST', body: JSON.stringify({ a, b }) });
}

export function getStats(): Promise<StatsResponse> {
  return request('/stats');
}

// ---- Auth & admin ---------------------------------------------------------

export function signup(input: {
  email: string;
  display_name: string;
  password: string;
}): Promise<{ user_id: number; email: string; status: string; message: string }> {
  return request('/auth/signup', { method: 'POST', body: JSON.stringify(input) });
}

export function verifySignupEmail(email: string, code: string): Promise<{ status: string; message: string }> {
  return request('/auth/verify-email', { method: 'POST', body: JSON.stringify({ email, code }) });
}

export function resendVerificationCode(email: string): Promise<{ status: string; message: string }> {
  return request('/auth/resend-verification', { method: 'POST', body: JSON.stringify({ email, code: '' }) });
}

export function login(email: string, password: string): Promise<User> {
  return request('/auth/login', { method: 'POST', body: JSON.stringify({ email, password }) });
}

export function logout(): Promise<void> {
  return request('/auth/logout', { method: 'POST' });
}

export function getMe(): Promise<User> {
  return request('/auth/me');
}

export function passwordStrength(
  password: string,
  email = '',
  display_name = '',
): Promise<PasswordStrengthResponse> {
  return request('/auth/password-strength', {
    method: 'POST',
    body: JSON.stringify({ password, email, display_name }),
  });
}

export function listUsers(params: {
  status?: string;
  role?: string;
  q?: string;
  offset?: number;
  limit?: number;
}): Promise<UserListResponse> {
  return request(`/admin/users${query(params)}`);
}

export function approveUser(id: number): Promise<User> {
  return request(`/admin/users/${id}/approve`, { method: 'POST' });
}

export function rejectUser(id: number): Promise<User> {
  return request(`/admin/users/${id}/reject`, { method: 'POST' });
}

export function suspendUser(id: number): Promise<User> {
  return request(`/admin/users/${id}/suspend`, { method: 'POST' });
}

export function reinstateUser(id: number): Promise<User> {
  return request(`/admin/users/${id}/reinstate`, { method: 'POST' });
}

export function createStaff(input: {
  email: string;
  display_name: string;
  password: string;
}): Promise<User> {
  return request('/admin/staff', { method: 'POST', body: JSON.stringify(input) });
}

export function listStaff(): Promise<User[]> {
  return request('/admin/staff');
}

export function getCacheStatus(): Promise<CacheStatus> {
  return request('/cache/status');
}

export function refreshCache(): Promise<CacheStatus> {
  return request('/admin/cache/refresh', { method: 'POST' });
}

// ---- Circulation ----------------------------------------------------------

export function listCopies(params: {
  book_id?: number;
  status?: string;
  condition?: string;
  shelf?: string;
  available?: boolean;
  q?: string;
  offset?: number;
  limit?: number;
}): Promise<Paged<Copy>> {
  return request(`/copies${query(params)}`);
}

export function createCopy(input: {
  book_id: number;
  barcode: string;
  shelf: string;
  condition: string;
  status: string;
}): Promise<Copy> {
  return request('/copies', { method: 'POST', body: JSON.stringify(input) });
}

export function updateCopy(
  id: number,
  input: { shelf?: string; condition?: string; status?: string },
): Promise<Copy> {
  return request(`/copies/${id}`, { method: 'PATCH', body: JSON.stringify(input) });
}

export function checkout(input: {
  patron_id: number;
  copy_id?: number;
  book_id?: number;
}): Promise<{ loan: Loan; edges_recorded: number }> {
  return request('/circulation/checkout', { method: 'POST', body: JSON.stringify(input) });
}

export function returnLoan(loanId: number): Promise<{ loan: Loan; fine_amount: number; promoted_hold: number | null }> {
  return request(`/circulation/returns/${loanId}`, { method: 'POST' });
}

export function renewLoan(loanId: number): Promise<Loan> {
  return request(`/circulation/loans/${loanId}/renew`, { method: 'POST' });
}

export function listLoans(params: {
  status?: string;
  patron_id?: number;
  book_id?: number;
  q?: string;
  offset?: number;
  limit?: number;
}): Promise<Paged<Loan>> {
  return request(`/circulation/loans${query(params)}`);
}

export function myLoans(): Promise<Loan[]> {
  return request('/me/loans');
}

export function placeHold(bookId: number): Promise<Hold> {
  return request('/holds', { method: 'POST', body: JSON.stringify({ book_id: bookId }) });
}

export function listHolds(params: {
  book_id?: number;
  status?: string;
  patron_id?: number;
} = {}): Promise<Hold[]> {
  return request(`/holds${query(params)}`);
}

export function cancelHold(id: number): Promise<void> {
  return request(`/holds/${id}`, { method: 'DELETE' });
}

export function listFines(params: { patron_id?: number; status?: string } = {}): Promise<{
  items: Fine[];
  total_unpaid: number;
}> {
  return request(`/fines${query(params)}`);
}

export function payFine(id: number): Promise<{ id: number; status: string }> {
  return request(`/fines/${id}/pay`, { method: 'POST' });
}

export function waiveFine(id: number): Promise<{ id: number; status: string }> {
  return request(`/fines/${id}/waive`, { method: 'POST' });
}

export function getAnalytics(days = 30): Promise<Analytics> {
  return request(`/analytics${query({ days })}`);
}

export function getRecentCoborrows(days = 30): Promise<RecentCoborrow[]> {
  return request(`/analytics/recent-coborrows${query({ days })}`);
}

export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  return 'Something went wrong';
}
