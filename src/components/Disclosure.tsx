import type { ReactNode } from 'react';

export function DisclosureIcon() {
  return <svg className="disclosure-icon" width="12" height="12" viewBox="0 0 16 16" aria-hidden="true" focusable="false"><path d="M4 3 12 8 4 13Z" fill="currentColor" /></svg>;
}

export function DisclosureSummary({ children, className, structured = false }: { children: ReactNode; className?: string; structured?: boolean }) {
  return <summary className={className}><DisclosureIcon />{structured ? children : <span className="disclosure-label">{children}</span>}</summary>;
}
