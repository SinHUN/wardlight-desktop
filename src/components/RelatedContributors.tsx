import { DisclosureSummary } from './Disclosure';
import { t, dateTime, useI18n } from '../i18n';
import { useState } from 'react';
import type { CommitDetail, Hint } from '../types';

export function RelatedContributors({ hint, commits }: { hint: Hint; commits: CommitDetail[] }) {
  useI18n();
  const [copied, setCopied] = useState('');
  const [copyError, setCopyError] = useState(false);
  const ids = new Set(hint.relatedCommits?.map(commit => commit.commitId) ?? []);
  const related = commits.filter(commit => ids.has(commit.id));
  if (!ids.size || related.length !== ids.size || related.some(commit => !commit.author.trim())) {
    return null;
  }
  const authors = new Map<string, CommitDetail>();
  for (const commit of related) authors.set(commit.authorEmail.toLowerCase() || commit.author, commit);
  // Alphabetical presentation carries no inferred relevance ranking.
  const contributors = [...authors.values()].sort((a, b) => a.author.localeCompare(b.author) || a.authorEmail.localeCompare(b.authorEmail));
  const names = contributors.map(commit => contributors.some(other => other !== commit && other.author === commit.author)
    ? commit.authorEmail ? `${commit.author} (${commit.authorEmail})` : t('contributors.identity', { author: commit.author }) : commit.author);
  async function copy(id: string) {
    setCopyError(false); setCopied('');
    try { await navigator.clipboard.writeText(id); setCopied(id); }
    catch { setCopyError(true); }
  }
  return <details className="related-contributors">
    <DisclosureSummary>{t(contributors.length === 1 ? 'contributors.heading_one' : 'contributors.heading_other', { names: names.join(', '), count: related.length })}</DisclosureSummary>
    <p className="related-context">{t('contributors.context')}</p>
    <ul>{related.map(commit => {
      const date = new Date(commit.authoredAt * 1000);
      const validDate = Number.isFinite(date.getTime());
      return <li key={commit.id}>
      <span className="related-subject">{commit.subject}</span>
      <span className="related-commit-meta"><button type="button" className="text-button" title={t('contributors.copy_title', { hash: commit.id })} aria-label={t('contributors.copy_label', { hash: commit.id })} onClick={() => void copy(commit.id)}>{commit.shortId}</button>
        <span title={commit.authorEmail}>{commit.author}</span>
        <time dateTime={validDate ? date.toISOString() : undefined}>{dateTime(commit.authoredAt)}</time>
      </span>
    </li>; })}</ul>
    {copied && <p role="status">{t('contributors.copied')}</p>}
    {copyError && <div><p role="alert">{t('contributors.copy_failed')}</p>{related.map(commit => <input key={commit.id} aria-label={t('contributors.full_hash', { subject: commit.subject })} readOnly value={commit.id} onFocus={event => event.target.select()} />)}</div>}
  </details>;
}
