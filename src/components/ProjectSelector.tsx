import { DisclosureIcon } from './Disclosure';
import { useEffect, useRef, useState } from 'react';
import { t } from '../i18n';
import type { RecentProject } from '../types';

export function ProjectSelector({ current, projects, disabled, onSelect, onOpen }: {
  current: RecentProject | null; projects: RecentProject[]; disabled: boolean;
  onSelect(id: string): void; onOpen(): void;
}) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (!open) return;
    function outside(event: PointerEvent) { if (!root.current?.contains(event.target as Node)) setOpen(false); }
    function escape(event: KeyboardEvent) { if (event.key === 'Escape') { setOpen(false); trigger.current?.focus(); } }
    document.addEventListener('pointerdown', outside);
    document.addEventListener('keydown', escape);
    return () => { document.removeEventListener('pointerdown', outside); document.removeEventListener('keydown', escape); };
  }, [open]);
  return <div className="project-selector" ref={root}>
    <button ref={trigger} className="project-picker" aria-expanded={open && !disabled} aria-controls="project-options" aria-label={t('project.select')} title={current?.path} disabled={disabled} onClick={() => setOpen(!open)}>
      <span className="project-symbol" aria-hidden="true">{current ? current.name.charAt(0).toUpperCase() : <svg width="16" height="16" viewBox="0 0 16 16" fill="none" focusable="false"><path d="M8 3v10M3 8h10" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" /></svg>}</span>
      <span><strong>{current?.name ?? t('project.choose')}</strong></span><DisclosureIcon />
    </button>
    {open && !disabled && <div className="project-options" id="project-options" role="group" aria-label={t('project.recent')}>
      {projects.map(project => <button key={project.id} aria-current={project.id === current?.id ? 'true' : undefined} onClick={() => { setOpen(false); onSelect(project.id); }}><strong>{project.name}</strong><small>{project.path}</small></button>)}
      <button className="open-repository" onClick={() => { setOpen(false); onOpen(); }}>{t('project.open_another')}</button>
    </div>}
  </div>;
}
