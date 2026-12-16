import { useEffect, useState } from 'react';
import { dateTime, t, useI18n } from '../i18n';
import { transport } from '../transport';
import type { CommitRange, Report } from '../types';

function periodFor(report: Report, range: CommitRange): [number, number] | null {
  if (range.base !== report.selection.base || range.head !== report.selection.head) return null;
  // Saved per-commit comparisons identify their exact members. Attribution
  // metadata only covers some checks and must never stand in for the range.
  const ids = report.changes.commits ?? [];
  const commits = ids.length ? range.commits.filter(commit => ids.includes(commit.id)) : range.commits;
  if (!commits.length || (ids.length && (new Set(ids).size !== ids.length || commits.length !== ids.length))) return null;
  if (new Set(commits.map(commit => commit.id)).size !== commits.length || commits.some(commit => !Number.isSafeInteger(commit.committedAt) || !Number.isFinite(new Date(commit.committedAt * 1000).getTime()))) return null;
  const dates = commits.map(commit => commit.committedAt);
  return [Math.min(...dates), Math.max(...dates)];
}

export function AnalysisMetadata({ report, repositoryAvailable }: { report: Report; repositoryAvailable: boolean }) {
  useI18n();
  const scope = `${report.projectId}:${report.id}:${report.selection.base}:${report.selection.head}`;
  const [result, setResult] = useState<{ scope: string; period: [number, number] | null } | null>(null);
  useEffect(() => {
    let disposed = false;
    setResult(null);
    if (repositoryAvailable) void transport.listRange({ projectId: report.projectId, base: report.selection.base, head: report.selection.head, since: null })
      .then(range => { if (!disposed) setResult({ scope, period: periodFor(report, range) }); })
      .catch(() => { if (!disposed) setResult({ scope, period: null }); });
    return () => { disposed = true; };
  }, [scope, repositoryAvailable]);
  const period = repositoryAvailable && result?.scope === scope ? result.period : null;
  const format = (timestamp: number) => dateTime(timestamp, { year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  const start = period ? format(period[0]) : '';
  const end = period ? format(period[1]) : '';
  const short = (revision: string) => /^0{40}$/.test(revision) ? t('common.start') : revision.slice(0, 8);
  return <div className="analysis-metadata">
    <p className="change-period" title={t('app.change_period_help')}><span>{t('app.change_period')}</span>{period ? <span><time dateTime={new Date(period[0] * 1000).toISOString()}>{start}</time>{start !== end && <> → <time dateTime={new Date(period[1] * 1000).toISOString()}>{end}</time></>}</span> : <span className="muted">{t(repositoryAvailable && (!result || result.scope !== scope) ? 'app.loading_period' : 'app.period_unavailable')}</span>}</p>
    <p className="explore-revisions"><span>{t('app.revisions')}</span><span title={report.selection.base}>{short(report.selection.base)}</span><span aria-label={t('app.compared')}>→</span><span title={report.selection.head}>{short(report.selection.head)}</span>{report.selection.additional && <span>{t('app.additional_checks')}</span>}</p>
    <p className="analysis-date">{t('app.analysis_saved', { date: dateTime(report.createdAt, { year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }) })}</p>
  </div>;
}
