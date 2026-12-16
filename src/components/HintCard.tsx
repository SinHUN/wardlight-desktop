import { DisclosureSummary } from './Disclosure';
import { t, number, useI18n } from '../i18n';
import { useId, useState } from 'react';
import { focuses, type Check, type CheckStatus, type CommitDetail, type Hint } from '../types';
import { errorMessage } from '../transport';
import { RelatedContributors } from './RelatedContributors';

export function HintCard({ hint, ordinal = 1, commits = [], check, draft, onDraft, onSave, onShowFlow }: {
  ordinal?: number;
  commits?: CommitDetail[];
  hint: Hint; check: Check; draft: string; onDraft(note: string): void;
  onSave(check: Check): Promise<void>; onShowFlow(): void;
}) {
  useI18n();
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const [saved, setSaved] = useState(false);
  const titleId = useId();
  const focus = focuses.find(item => item.id === hint.focus);
  const statusLabel = { unchecked: t('card.not_checked'), checked: t('card.checked'), skipped: t('card.skipped'), issue: t('card.issue') }[check.status];
  const statusIcon = { unchecked: '○', checked: '✓', skipped: '−', issue: '!' }[check.status];
  async function save(status: CheckStatus) {
    setSaving(true); setError(''); setSaved(false);
    try { await onSave({ hintId: hint.id, status, note: draft }); setSaved(true); }
    catch (error) { setError(error); }
    finally { setSaving(false); }
  }
  return <article className={`hint-card status-${check.status}`} aria-labelledby={titleId}>
    <details className="hint-disclosure">
      <DisclosureSummary className="hint-heading" structured>
        <span className="hint-number">{number(ordinal).padStart(2, '0')}</span>
        <h3 id={titleId}>{hint.title}</h3>
        <span className="hint-focus">{focus ? t(focus.label) : hint.focus}</span>
        <span className="hint-status"><span aria-hidden="true">{statusIcon}</span>{statusLabel}</span>
        <span className="hint-preview">{hint.action}</span>
        {draft !== check.note && <span className="hint-draft">{t('card.unsaved')}</span>}
      </DisclosureSummary>
      <div className="hint-body">
        <div className="hint-instructions">
          <p className="hint-action">{hint.action}</p>
          {hint.why && <details className="hint-reason"><DisclosureSummary>{t('card.insight')}</DisclosureSummary><p>{hint.why}</p></details>}
          <RelatedContributors hint={hint} commits={commits} />
        </div>
        <div className="hint-footer">
          <label className="status-label"><span aria-hidden="true">{t('card.result')}</span><span className="sr-only">{t('card.result_for', { title: hint.title })}</span><select value={check.status} disabled={saving} onChange={event => void save(event.target.value as CheckStatus)}>
            <option value="unchecked">{t('card.not_checked')}</option><option value="checked">{t('card.checked')}</option><option value="skipped">{t('card.skipped')}</option><option value="issue">{t('card.issue')}</option>
          </select></label>
          {(saving || saved) && <p className="check-save-status" role="status">{saving ? t('common.saving') : t('card.saved_local')}</p>}
        </div>
      </div>
      <div className={`hint-note-band${hint.featureIds.length > 0 ? ' has-flow' : ''}`}>
        <details className="note-details"><DisclosureSummary>{draft !== check.note ? t('card.unsaved') : draft ? t('card.note') : t('card.add_note')}</DisclosureSummary>
          <form onSubmit={event => { event.preventDefault(); void save(check.status); }}>
            <label className="sr-only" htmlFor={`note-${hint.id}`}>{t('card.note')}</label>
            <textarea id={`note-${hint.id}`} value={draft} maxLength={1000} rows={3} placeholder={t('card.note_placeholder')} disabled={saving} onChange={event => { onDraft(event.target.value); setSaved(false); }} />
            <div className="note-actions"><span className="muted">{t('card.counter', { count: number(draft.length), limit: number(1000) })}</span><button className="secondary compact" disabled={saving || draft === check.note}>{t('card.save_note')}</button></div>
          </form>
        </details>
        {hint.featureIds.length > 0 && <button className="text-button related-flow" onClick={onShowFlow}>{t('card.flow')}</button>}
      </div>
    </details>
    {Boolean(error) && <p className="inline-error" role="alert">{errorMessage(error)}</p>}
  </article>;
}
