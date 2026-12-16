import { t, useI18n } from '../i18n';
import { useEffect, useRef, type ReactNode } from 'react';

export function Dialog({ title, children, onClose, wide = false, busy = false }: { title: string; children: ReactNode; onClose(): void; wide?: boolean; busy?: boolean }) {
  useI18n();
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    return () => dialog?.close();
  }, []);
  return <dialog ref={ref} className={wide ? 'dialog wide' : 'dialog'} aria-labelledby="dialog-title" onCancel={event => { event.preventDefault(); if (!busy) onClose(); }}>
    <div className="dialog-heading"><h2 id="dialog-title">{title}</h2><button className="icon-button" aria-label={t('dialog.close')} onClick={onClose} disabled={busy}>×</button></div>
    {children}
  </dialog>;
}
