import { createRoot } from 'react-dom/client';
import { flushSync } from 'react-dom';
import { AnalysisMetadata } from '../src/components/AnalysisMetadata';
import { dateTime, t } from '../src/i18n';
import { transport } from '../src/transport';
import type { CommitRange, RangeRequest, Report } from '../src/types';

export async function testAnalysisMetadata(assert: (value: unknown, label: string) => void, delay: () => Promise<unknown>) {
  const original = transport.listRange;
  const host = document.createElement('div'); document.body.append(host); const root = createRoot(host);
  const base = 'a'.repeat(40), head = 'b'.repeat(40), branch = 'c'.repeat(40), first = 'd'.repeat(40);
  const dates = ['2026-11-21T12:00:00Z', '2026-11-18T12:00:00Z', '2026-11-20T12:00:00Z'].map(date => Date.parse(date) / 1000);
  const report: Report = { version: 1, id: 'metadata', projectId: 'synthetic', projectName: 'Synthetic', createdAt: 1800000000,
    selection: { projectId: 'synthetic', base, head, focus: ['functional'], description: '', additional: false },
    changes: { base, head, includedFiles: 1, changedFiles: 1, excludedFiles: 0, truncated: false },
    analysis: { summary: 'Original saved summary', hints: [], decisions: [], map: { features: [], relationships: [] } },
    provider: { kind: 'codex_cli', codexPath: '', codexModel: '', endpoint: '', model: '', maxOutputTokens: 3000 }, usage: null,
    commitDetails: [{ id: head, shortId: 'bbbbbbbb', subject: 'Attribution subset', author: 'Fixture', authorEmail: 'fixture@example.invalid', authoredAt: 1700000000 }] };
  const range: CommitRange = { base, head, commits: [branch, first, head].map((id, index) => ({ id, parent: base, label: 'Synthetic', committedAt: dates[index] })) };
  const requests: RangeRequest[] = [];
  let response: CommitRange = range;
  let serial = 0;
  transport.listRange = async request => { requests.push(request); return response; };
  const render = async (value: Report, available = true) => { flushSync(() => root.render(<AnalysisMetadata report={value} repositoryAvailable={available} />)); await delay(); };
  const timeValues = () => [...host.querySelectorAll('.change-period time')].map(time => time.textContent);
  const format = (date: number) => dateTime(date, { year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  try {
    await render(report);
    assert(requests.length === 1 && requests[0].projectId === report.projectId && requests[0].base === base && requests[0].head === head && requests[0].since === null, 'Period reads only the saved comparison through the local Git range transport');
    assert(timeValues().join('|') === [format(dates[1]), format(dates[0])].join('|'), 'Period spans all included commits, including merged branches and nonmonotonic commit dates');
    assert(host.querySelectorAll('.explore-revisions [title]').length === 2 && host.querySelector('.analysis-date')?.textContent?.includes(dateTime(report.createdAt, { year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' })), 'Revision hashes and the independent analysis timestamp remain available');
    await render({ ...report, id: 'per-commit', changes: { ...report.changes, commits: [head, branch] }, selection: { ...report.selection, mode: 'commits' } });
    assert(timeValues().join('|') === [format(dates[2]), format(dates[0])].join('|'), 'Saved per-commit comparisons use exactly their recorded members');
    await render({ ...report, id: 'single', changes: { ...report.changes, commits: [head] } });
    assert(timeValues().length === 1 && timeValues()[0] === format(dates[2]), 'A single included date is shown once without a false range');
    const sameDay = ['2026-11-21T08:17:00Z', '2026-11-21T15:42:00Z'].map(date => Date.parse(date) / 1000);
    response = { ...range, commits: range.commits.slice(0, 2).map((commit, index) => ({ ...commit, committedAt: sameDay[index] })) };
    await render({ ...report, id: 'same-day' });
    assert(timeValues().length === 2 && timeValues().join('|') === sameDay.map(format).join('|'), 'Commits within the same day retain distinct hours and minutes at both ends of the period');
    const invalid = [
      { ...range, commits: [] },
      { ...range, base: head },
      { ...range, head: base },
      { ...range, commits: [range.commits[0], range.commits[0]] },
      { ...range, commits: [{ ...range.commits[0], committedAt: NaN }] },
      { ...range, commits: [{ ...range.commits[0], committedAt: 9e15 }] },
    ];
    for (const value of invalid) {
      response = value; await render({ ...report, id: `invalid-${serial++}` });
      assert(!timeValues().length && host.querySelector('.change-period')?.textContent?.includes(t('app.period_unavailable')), 'Incomplete, mismatched or invalid Git dates never produce a fabricated period');
    }
    response = range;
    await render({ ...report, id: 'missing-member', changes: { ...report.changes, commits: [head, base] } });
    assert(!timeValues().length, 'Missing saved commit members do not fall back to a partial date range');
    const count = requests.length;
    await render({ ...report, id: 'offline' }, false);
    assert(requests.length === count && !timeValues().length && host.querySelector('.change-period')?.textContent?.includes(t('app.period_unavailable')), 'Unavailable repositories do not trigger lookups or reuse partial author metadata');
    transport.listRange = async () => { throw Error('Synthetic shallow or unavailable history'); };
    await render({ ...report, id: 'failed-history' });
    assert(!timeValues().length && host.querySelector('.change-period')?.textContent?.includes(t('app.period_unavailable')) && host.querySelector('.explore-revisions')?.textContent?.includes('bbbbbbbb'), 'Unresolvable or over-limit history retains revisions and degrades gracefully');
    let release: ((value: CommitRange) => void) | undefined;
    transport.listRange = async () => new Promise(resolve => { release = resolve; });
    await render({ ...report, id: 'slow-old-report' });
    assert(host.querySelector('.change-period')?.textContent?.includes(t('app.loading_period')), 'Pending Git metadata does not display dates from another analysis');
    transport.listRange = async () => ({ ...range, commits: [range.commits[2]] });
    await render({ ...report, id: 'next-report' });
    release!(range); await delay();
    assert(timeValues().length === 1 && timeValues()[0] === format(dates[2]), 'A late Git response cannot overwrite a newly selected analysis period');
    transport.listRange = async () => new Promise(resolve => { release = resolve; });
    await render({ ...report, id: 'closed-repository' });
    await render({ ...report, id: 'closed-repository' }, false);
    release!(range); await delay();
    assert(!timeValues().length && host.querySelector('.change-period')?.textContent?.includes(t('app.period_unavailable')), 'Closing a repository discards its pending metadata result');
  } finally { root.unmount(); host.remove(); transport.listRange = original; }
}
