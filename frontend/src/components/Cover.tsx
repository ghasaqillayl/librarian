import { useState } from 'react';

/** Cover thumbnail loaded lazily from Open Library (never stored locally). */
export default function Cover({
  coverId,
  size = 'S',
  className = 'cover-thumb',
  alt,
  title,
}: {
  coverId: number | null;
  size?: 'S' | 'M' | 'L';
  className?: string;
  alt: string;
  title?: string;
}) {
  const [failed, setFailed] = useState(false);
  if (!coverId || failed) {
    const source = (title ?? alt).replace(/^cover of\s+/i, '').trim();
    const initial = (source.charAt(0) || '·').toUpperCase();
    return (
      <span className={`${className} cover-placeholder`} aria-hidden="true">
        <span className="cover-mono">{initial}</span>
      </span>
    );
  }
  return (
    <img
      src={`https://covers.openlibrary.org/b/id/${coverId}-${size}.jpg?default=false`}
      alt={alt}
      className={className}
      loading="lazy"
      onError={() => setFailed(true)}
    />
  );
}
