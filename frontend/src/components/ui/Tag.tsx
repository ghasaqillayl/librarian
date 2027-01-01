import type { ReactNode } from 'react';

export type TagTone = 'ok' | 'warn' | 'bad' | 'info' | 'neutral';

export default function Tag({ tone = 'neutral', children }: { tone?: TagTone; children: ReactNode }) {
  return <span className={`tag tag-${tone}`}>{children}</span>;
}
