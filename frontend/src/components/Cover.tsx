import { useState } from 'react';

/** Cover thumbnail loaded lazily from Open Library (never stored locally). */
export default function Cover({
  coverId,
  size = 'S',
  className = 'cover-thumb',
  alt,
}: {
  coverId: number | null;
  size?: 'S' | 'M' | 'L';
  className?: string;
  alt: string;
}) {
  const [failed, setFailed] = useState(false);
  if (!coverId || failed) {
    return <span className={`${className} cover-placeholder`} aria-hidden="true">📖</span>;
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
