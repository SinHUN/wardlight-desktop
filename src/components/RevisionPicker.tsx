import { DisclosureIcon } from './Disclosure';
import { t, useI18n, dateTime, localTimeZone } from '../i18n';
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { errorMessage, transport } from '../transport';
import type { Project, Revision, RevisionMatch, RevisionSearch } from '../types';

export { localTimeZone };
export function formatCommitTime(seconds: number): string {
  return dateTime(seconds, { year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', timeZoneName: 'short' });
}

export function RevisionPicker({ label, project, value, disabled, onChange }: {
  label: 'From' | 'To'; project: Project; value: string; disabled: boolean; onChange(value: string): void;
}) {
  useI18n();
  const field = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const confirmation = useRef(0);
  const known = [...project.commits, ...project.refs].find(revision => revision.value === value);
  const [resolved, setResolved] = useState<{ project: string; input: string; revision: Revision } | null>(null);
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [results, setResults] = useState<{ query: string; data: RevisionSearch | null }>({ query: '', data: null });
  const [active, setActive] = useState(-1);
  const [confirming, setConfirming] = useState(false);
  const [searchError, setSearchError] = useState<unknown>(null);
  const [message, setMessage] = useState<unknown>(null);
  const [copyMessage, setCopyMessage] = useState<unknown>(null);
  const [position, setPosition] = useState({ left: 0, top: 0, width: 0, maxHeight: 300, up: false });
  const beforeFirstCommit = label === 'From' && /^0{40}$/.test(value);
  const cached = resolved?.project === project.id && resolved.input === value ? resolved.revision : null;
  const revision = cached ?? known;
  const identity = revision?.reference?.replace(/^refs\/(heads|tags|remotes)\//, '');
  const display = beforeFirstCommit ? t('revision.before_first') : revision ? `${identity ? `${identity} · ` : ''}${revision.shortId} · ${revision.subject}` : value;
  const listId = `revision-${label}-results`;
  const found = results.query === query ? results.data : null;
  const matches = found?.matches ?? [];
  // A commit appears once, with explicit branch/tag choices underneath it.
  const ordered = query ? matches : [...matches.filter(item => item.references.length), ...matches.filter(item => !item.references.length)];
  const choices = ordered.flatMap(item => [{ value: item.revision.value, name: item.revision.subject, kind: 'commit', item }, ...item.references.map(reference => ({ ...reference, item }))]);

  function close() {
    confirmation.current++; setOpen(false); setQuery(''); setActive(-1); setSearchError(''); setConfirming(false);
  }
  function browse() {
    if (disabled) return;
    setOpen(true); setQuery(''); setActive(-1); setSearchError(''); input.current?.focus();
  }
  useEffect(() => { close(); setCopyMessage(''); }, [project.id, value, disabled]);
  useEffect(() => () => { confirmation.current++; }, []);
  useEffect(() => {
    let active = true;
    setMessage('');
    if (disabled || known || cached || beforeFirstCommit || !value) return;
    transport.resolveRevision(project.id, value).then(revision => {
      if (active) setResolved({ project: project.id, input: value, revision });
    }).catch(() => { if (active) setMessage(t('revision.unavailable')); });
    return () => { active = false; };
  }, [project.id, value, known, cached, beforeFirstCommit, disabled]);
  useEffect(() => {
    if (!open || disabled) return;
    let current = true;
    setResults({ query, data: null }); setSearchError(''); setActive(-1);
    const timer = window.setTimeout(() => {
      transport.searchRevisions(project.id, query).then(data => {
        if (current) setResults({ query, data });
      }).catch(error => { if (current) setSearchError(error); });
    }, query ? 180 : 0);
    return () => { current = false; window.clearTimeout(timer); };
  }, [open, query, project.id, disabled]);
  useLayoutEffect(() => {
    if (!open) return;
    function place() {
      const rect = input.current?.parentElement?.getBoundingClientRect();
      if (!rect) return;
      if (rect.bottom < 8 || rect.top > window.innerHeight - 8) { close(); return; }
      const below = window.innerHeight - rect.bottom - 8, above = rect.top - 8;
      const up = below < 200 && above > below;
      const width = Math.min(rect.width, window.innerWidth - 16);
      setPosition({ left: Math.max(8, Math.min(rect.left, window.innerWidth - width - 8)), top: up ? rect.top - 4 : rect.bottom + 4, width, maxHeight: Math.max(0, Math.min(320, up ? above : below)), up });
    }
    function outside(event: PointerEvent) {
      if (!field.current?.contains(event.target as Node) && !panel.current?.contains(event.target as Node)) close();
    }
    place();
    window.addEventListener('resize', place); document.addEventListener('scroll', place, true); document.addEventListener('pointerdown', outside, true);
    window.addEventListener('blur', close);
    return () => { window.removeEventListener('resize', place); document.removeEventListener('scroll', place, true); document.removeEventListener('pointerdown', outside, true); window.removeEventListener('blur', close); };
  }, [open]);
  useEffect(() => {
    const option = document.getElementById(`${listId}-${active}`), viewport = panel.current;
    if (!option || !viewport) return;
    const item = option.getBoundingClientRect(), bounds = viewport.getBoundingClientRect();
    if (item.top < bounds.top) viewport.scrollTop -= bounds.top - item.top;
    else if (item.bottom > bounds.bottom) viewport.scrollTop += item.bottom - bounds.bottom;
  }, [active, listId]);

  async function select(candidate: string) {
    const token = ++confirmation.current;
    setConfirming(true); setSearchError('');
    try {
      if (label === 'From' && /^0{40}$/.test(candidate)) { onChange(candidate); close(); return; }
      const next = await transport.resolveRevision(project.id, candidate);
      if (confirmation.current !== token) return;
      const selection = next.reference ?? next.value;
      setResolved({ project: project.id, input: selection, revision: next });
      onChange(selection); close();
    } catch (error) { if (confirmation.current === token) setSearchError(error); }
    finally { if (confirmation.current === token) setConfirming(false); }
  }
  async function copyHash() {
    if (!revision) return;
    try { await navigator.clipboard.writeText(revision.value); setCopyMessage(t('revision.copied')); }
    catch { setCopyMessage({ key: 'revision.copy_unavailable', values: { hash: revision.value } }); }
  }
  function result(item: RevisionMatch) {
    return <div className="revision-result-group" role="group" aria-label={item.revision.subject} key={item.revision.value}>
      {choices.map((choice, index) => choice.item !== item ? null : <div key={choice.value} id={`${listId}-${index}`} role="option" aria-selected={choice.value === value} className={`revision-result ${choice.kind === 'commit' ? '' : 'revision-alias'}${index === active ? ' focused' : ''}${choice.value === value ? ' selected' : ''}`} onMouseDown={event => event.preventDefault()} onMouseMove={() => setActive(index)} onClick={() => { if (!confirming) void select(choice.value); }}>
        {choice.kind === 'commit' ? <><div><span className="revision-result-hash">{item.revision.shortId}</span><strong>{item.revision.subject}</strong><span className="revision-kind">{t('revision.commit')}</span></div><span className="revision-result-date">{formatCommitTime(item.revision.committedAt)}</span></> : <><span className="revision-kind">{choice.kind === 'tag' ? t('revision.tag') : t('revision.branch')}</span><span>{choice.name}</span></>}
      </div>)}
    </div>;
  }
  return <div className="revision-field" ref={field} onBlur={event => { if (event.relatedTarget && !field.current?.contains(event.relatedTarget as Node) && !panel.current?.contains(event.relatedTarget as Node)) close(); }}>
    <label htmlFor={`revision-${label}`}>{t(label === 'From' ? 'revision.from' : 'revision.to')}</label>
    <div className="revision-input">
      <input ref={input} id={`revision-${label}`} role="combobox" aria-expanded={open} aria-autocomplete="list" aria-controls={open ? listId : undefined} aria-activedescendant={open && active >= 0 ? `${listId}-${active}` : undefined} value={open ? query : display} title={revision ? `${display}\n${revision.value}` : value} onFocus={() => { if (!open) browse(); }} onClick={() => { if (!open) browse(); }} onCompositionStart={() => { if (!open) browse(); }} onPaste={event => { if (!open) { event.preventDefault(); setOpen(true); setQuery(event.clipboardData.getData('text').trim().slice(0, 200)); setActive(-1); setSearchError(''); } }} onChange={event => { confirmation.current++; setOpen(true); setConfirming(false); setQuery(event.target.value); setActive(-1); setSearchError(''); }} onKeyDown={event => {
        if (event.nativeEvent.isComposing) return;
        if (!open && !event.ctrlKey && !event.metaKey && !event.altKey && (event.key.length === 1 || event.key === 'Backspace' || event.key === 'Delete')) { event.preventDefault(); setOpen(true); setQuery(event.key.length === 1 ? event.key : ''); setActive(-1); setSearchError(''); }
        else if (event.key === 'Escape' && open) { event.preventDefault(); event.stopPropagation(); close(); }
        else if (event.key === 'Tab') close();
        else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') { event.preventDefault(); if (!open) browse(); else setActive(current => !choices.length ? -1 : current < 0 ? event.key === 'ArrowDown' ? 0 : choices.length - 1 : (current + (event.key === 'ArrowDown' ? 1 : -1) + choices.length) % choices.length); }
        else if (event.key === 'Enter') { event.preventDefault(); if (!open) browse(); else if (!confirming && (active >= 0 || query.trim())) void select(active >= 0 ? choices[active].value : query.trim()); }
      }} placeholder={t('revision.search')} maxLength={200} spellCheck={false} autoComplete="off" aria-describedby={`revision-${label}-info`} />
      <button type="button" className="revision-chevron" aria-label={t(label === 'From' ? open ? 'revision.close_from' : 'revision.open_from' : open ? 'revision.close_to' : 'revision.open_to')} aria-expanded={open} onMouseDown={event => event.preventDefault()} onClick={() => { if (open) close(); else browse(); }}><DisclosureIcon /></button>
    </div>
    <div id={`revision-${label}-info`} className="revision-info" aria-live="polite">
      {beforeFirstCommit ? <span>{t('revision.no_earlier')}</span> : revision ? <><span>{formatCommitTime(revision.committedAt)}</span><button type="button" className="text-button revision-copy" title={t('revision.copy_title', { hash: revision.value })} aria-label={t(label === 'From' ? 'revision.copy_from' : 'revision.copy_to', { hash: revision.value })} onClick={() => void copyHash()}>{t('revision.copy')}</button></> : <span>{message ? errorMessage(message) : value ? t('revision.looking_up') : t('revision.choose')}</span>}
      {Boolean(copyMessage) && <span className="revision-copy-message" role="status">{errorMessage(copyMessage)}</span>}
    </div>
    {open && createPortal(<div ref={panel} className={`revision-results${position.up ? ' opens-up' : ''}`} style={{ left: position.left, top: position.top, width: position.width, maxHeight: position.maxHeight, transform: position.up ? 'translateY(-100%)' : undefined }} id={listId} role="listbox" aria-label={t(label === 'From' ? 'revision.from_list' : 'revision.to_list')}>
      {(confirming || (!found && !searchError)) && <p className="revision-search-status" role="status">{confirming ? t('revision.checking') : t('revision.searching')}</p>}
      {Boolean(searchError) && <p className="revision-search-error" role="alert">{errorMessage(searchError)}</p>}
      {found && !matches.length && <p className="revision-search-status">{found.limited ? t('revision.no_matches_limited') : t('revision.no_matches')}</p>}
      {query ? ordered.map(result) : <>{ordered.some(item => item.references.length) && <><div className="revision-section">{t('revision.branches')}</div>{ordered.filter(item => item.references.length).map(result)}</>}{ordered.some(item => !item.references.length) && <><div className="revision-section">{t('revision.recent')}</div>{ordered.filter(item => !item.references.length).map(result)}</>}</>}
      {found?.limited && <p className="revision-search-status">{query ? t('revision.limited') : t('revision.search_back')}</p>}
    </div>, document.body)}
  </div>;
}
