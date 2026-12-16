import { DisclosureSummary } from './Disclosure';
import { t, useI18n } from '../i18n';
import type { CommitRange, ComparisonMode, Project } from '../types';
import { formatCommitTime, localTimeZone, RevisionPicker } from './RevisionPicker';

export interface ChangeRangeInput {
  kind: 'revisions' | 'last_seven_days' | 'since_date';
  base: string;
  head: string;
  sinceDate: string;
  mode: ComparisonMode;
  commit: string;
}

export const initialRange: ChangeRangeInput = { kind: 'revisions', base: '', head: '', sinceDate: '', mode: 'cumulative', commit: '' };

export function ChangeRangePicker({ project, value, range, disabled, onChange, onBrowse }: {
  project: Project;
  value: ChangeRangeInput;
  range: CommitRange | null;
  disabled: boolean;
  onChange(value: ChangeRangeInput): void;
  onBrowse(): void;
}) {
  const language = useI18n();
  return <>
    <div className="range-options">
      <label className="field">{t('range.choose')}<select value={value.kind} onChange={event => onChange({ ...value, kind: event.target.value as ChangeRangeInput['kind'] })}>
        <option value="revisions">{t('range.revisions')}</option>
        <option value="last_seven_days">{t('range.week')}</option>
        <option value="since_date">{t('range.since_date')}</option>
      </select></label>
      <label className="field">{t('range.how')}<select value={value.mode} disabled={Boolean(value.commit)} onChange={event => onChange({ ...value, mode: event.target.value as ComparisonMode })}>
        <option value="cumulative">{t('range.combined')}</option>
        <option value="commits">{t('range.commits')}</option>
      </select></label>
    </div>
    <div className="revision-pair">
      {value.kind === 'revisions' && <RevisionPicker label="From" project={project} value={value.base} disabled={disabled} onChange={base => onChange({ ...value, base })} />}
      {value.kind === 'last_seven_days' && <div className="revision-field"><span>{t('revision.from')}</span><p className="range-start">{t('range.week_start')}</p></div>}
      {value.kind === 'since_date' && <label className="field">{t('range.since')}<input lang={language} type="date" value={value.sinceDate} onChange={event => onChange({ ...value, sinceDate: event.target.value })} /><span className="field-help">{t('range.midnight')}</span></label>}
      <RevisionPicker label="To" project={project} value={value.head} disabled={disabled} onChange={head => onChange({ ...value, head })} />
    </div>
    <details className="range-history" onToggle={event => { if (event.currentTarget.open && !range && !disabled) onBrowse(); }}>
      <DisclosureSummary>{t('range.show')}{range ? ` · ${t('range.commit_count', { count: range.commits.length })}` : ''}</DisclosureSummary>
      {range ? <label className="field range-commits">{t('range.to_analyze')}<select value={value.commit} onChange={event => onChange({ ...value, commit: event.target.value })}>
        <option value="">{t('range.whole', { count: range.commits.length })}</option>
        {range.commits.map(commit => <option key={commit.id} value={commit.id} title={commit.id}>{formatCommitTime(commit.committedAt)} · {commit.id.slice(0, 8)} · {commit.label}</option>)}
      </select><span className="field-help">{t('range.oldest')}</span></label> : <button type="button" className="secondary compact" disabled={disabled} onClick={onBrowse}>{t('range.load')}</button>}
    </details>
    <div className="comparison-note"><p>{value.commit ? t('range.single') : value.mode === 'commits' ? t('range.intermediate') : t('range.net')}</p><details><DisclosureSummary>{t('range.details')}</DisclosureSummary><p>{t('range.details_text', { zone: localTimeZone })}</p></details></div>
  </>;
}
