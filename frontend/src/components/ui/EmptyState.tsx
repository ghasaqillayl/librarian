import type { ReactNode } from 'react';

interface Props {
  title: ReactNode;
  children?: ReactNode;
  action?: ReactNode;
}

export default function EmptyState({ title, children, action }: Props) {
  return (
    <div className="empty">
      <p className="empty-title">{title}</p>
      {children && <p className="empty-text">{children}</p>}
      {action && <div className="empty-action">{action}</div>}
    </div>
  );
}
