import { DisclosureSummary } from './Disclosure';
import { t, useI18n, type MessageKey } from '../i18n';
import type { ChangeAssessment as Assessment, ChangeKind } from '../types';

const labels: Record<ChangeKind, MessageKey> = {
  internal_only: 'assessment.internal',
  behavioral: 'assessment.behavior',
  mixed: 'assessment.mixed',
  uncertain: 'assessment.uncertain',
};

export function ChangeAssessment({ assessment, commits, compact = false }: { assessment: Assessment; commits: string[]; compact?: boolean }) {
  useI18n();
  const scope = assessment.testingScope === 'none' ? assessment.kind === 'uncertain' ? t('assessment.no_specific') : t('assessment.no_additional')
    : assessment.testingScope === 'sanity' ? t('assessment.sanity') : t('assessment.targeted');
  const explanation = <>
    <p>{assessment.explanation}</p>
    {(assessment.testingScope !== 'targeted' || assessment.kind === 'internal_only') && <p className="assessment-condition">{t(compact ? 'assessment.condition_short' : 'assessment.condition')}</p>}
    {assessment.internalChanges.length > 0 && <details className="assessment-internal"><DisclosureSummary>{t('assessment.internal_group')}</DisclosureSummary><ul>
      {assessment.internalChanges.map((change, index) => <li key={index}><p>{change.summary}</p>{change.commitIndexes.length > 0 && <small>{t('assessment.commits', { commits: change.commitIndexes.map(position => commits[position - 1]?.slice(0, 8)).filter(Boolean).join(', ') })}</small>}</li>)}
    </ul></details>}
  </>;
  if (compact && assessment.testingScope === 'targeted' && assessment.kind !== 'uncertain') return <details className="change-assessment assessment-compact">
    <DisclosureSummary>{t(labels[assessment.kind])}{t(assessment.internalChanges.length > 0 ? 'assessment.excluded' : 'assessment.scope_details')}</DisclosureSummary>
    {explanation}
  </details>;
  return <section className={`change-assessment${compact ? ' assessment-compact' : ''}`} aria-label={t('assessment.scope')}>
    <div className="assessment-heading"><h2>{scope}</h2><span>{t(labels[assessment.kind])}</span></div>
    {explanation}
  </section>;
}
