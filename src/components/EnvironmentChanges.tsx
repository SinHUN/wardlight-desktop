import { DisclosureSummary } from './Disclosure';
import { t, useI18n } from '../i18n';
import type { EnvironmentChange } from '../types';

const labels = { dependency: 'environment.dependency', platform: 'environment.platform', runtime: 'environment.runtime' } as const;

export function EnvironmentChanges({ changes, commits, compact = false }: { changes: EnvironmentChange[]; commits: string[]; compact?: boolean }) {
  useI18n();
  if (!changes.length) return null;
  return <section className={`environment-changes${compact ? ' environment-compact' : ''}`} aria-label={t('environment.title')}>
    <h2>{t('environment.title')}</h2>
    <ul>{changes.map((change, index) => {
      const version = `${change.previous === null ? t('environment.added') : change.previous} → ${change.current === null ? t('environment.removed') : change.current}`;
      const context = <><p>{change.summary}</p>
        {change.role && <p className="environment-role">{t('environment.role', { role: change.role })}</p>}
        {change.commitIndexes.length > 0 && <small>{t('environment.commits', { commits: change.commitIndexes.map(position => commits[position - 1]?.slice(0, 8)).filter(Boolean).join(', ') })}</small>}
      </>;
      const relevance = !change.role ? t('environment.unknown') : change.hintIds.length ? compact ? t('environment.related') : t('environment.below') : t('environment.info');
      return <li key={index}>{compact ? <details>
        <DisclosureSummary><strong>{change.name}</strong><span className="environment-version">{version}</span><span className="environment-relevance">{t(labels[change.kind])} · {relevance}</span></DisclosureSummary>
        {context}
      </details> : <>
        <div className="environment-heading"><strong>{change.name}</strong><span>{t(labels[change.kind])} · {relevance}</span></div>
        <p className="environment-version">{version}</p>{context}
      </>}</li>;
    })}</ul>
  </section>;
}
