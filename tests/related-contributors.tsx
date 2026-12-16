import React from 'react';
import { createRoot } from 'react-dom/client';
import { HintCard } from '../src/components/HintCard';
import type { Check, CommitDetail, Hint } from '../src/types';
import { dateTime } from '../src/i18n';

// Runs in the existing installed-browser CI harness with synthetic data only.
export async function testRelatedContributors(assert: (value: unknown, label: string) => void, delay: () => Promise<unknown>) {
  const host = document.createElement('div'); document.body.append(host);
  const root = createRoot(host);
  const first: CommitDetail = { id: '1'.repeat(40), shortId: '11111111', subject: 'Refresh submitted result', author: 'Anna Kovács', authorEmail: 'anna@example.invalid', authoredAt: 1700000000 };
  const second: CommitDetail = { ...first, id: '2'.repeat(40), shortId: '2222222', subject: 'Support a repeated request' };
  const third: CommitDetail = { ...second, id: '3'.repeat(40), shortId: '3333333', author: 'Peter Smith', authorEmail: 'peter@example.invalid' };
  const hint: Hint = { id: 'fixture', title: 'Check repeated requests', action: 'Submit twice and check the latest result.', why: 'The visible result changed.', focus: 'functional', attentionPercent: 100, featureIds: ['submit'], relatedCommits: [] };
  const saved: Check[] = []; let flowShown = false;
  const check: Check = { hintId: hint.id, status: 'unchecked', note: 'Existing note' };
  const render = async (commits: CommitDetail[], ids: string[], legacy = false) => {
    root.render(<HintCard hint={{ ...hint, relatedCommits: legacy ? undefined : ids.map(commitId => ({ commitId, evidence: [{ commitLine: 1, finalLine: 1 }] })) }} commits={commits} check={check} draft={check.note} onDraft={() => {}} onSave={async value => { saved.push(value); }} onShowFlow={() => { flowShown = true; }} />);
    await delay();
  };
  try {
    await render([first], [first.id]);
    host.querySelector<HTMLElement>('.hint-heading')!.click(); await delay();
    let details = host.querySelector<HTMLDetailsElement>('.related-contributors')!;
    assert(!details.open && details.querySelector('summary')!.textContent === 'Related contributor: Anna Kovács · 1 commit', 'Single-contributor attribution is compact and collapsed');
    details.querySelector('summary')!.click(); await delay();
    assert(details.open && details.textContent!.includes(first.subject) && details.textContent!.includes(first.shortId), 'Expanded attribution shows the Git subject and abbreviation');
    const time = details.querySelector('time')!;
    assert(time.textContent === dateTime(first.authoredAt) && time.dateTime === new Date(first.authoredAt * 1000).toISOString(), 'Commit timestamps use the selected locale and user timezone');
    const clipboard = navigator.clipboard; const copied: string[] = [];
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async (value: string) => { copied.push(value); } } });
    try {
      details.querySelector<HTMLButtonElement>('button')!.click(); await delay();
      assert(copied[0] === first.id && details.querySelector('[role=status]'), 'Commit copy uses the full Git hash');
      Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async () => { throw Error('Synthetic clipboard failure'); } } });
      details.querySelector<HTMLButtonElement>('button')!.click(); await delay();
      assert(details.querySelector<HTMLInputElement>('input[readonly]')?.value === first.id, 'Clipboard failure leaves the full hash available for selection');
    } finally { Object.defineProperty(navigator, 'clipboard', { configurable: true, value: clipboard }); }
    await render([first, second], [first.id, second.id]);
    assert(host.querySelector('.related-contributors summary')?.textContent === 'Related contributor: Anna Kovács · 2 commits', 'Multiple commits share one contributor summary');
    await render([third, second, first], [third.id, second.id, first.id]);
    assert(host.querySelector('.related-contributors summary')?.textContent === 'Related contributors: Anna Kovács, Peter Smith · 3 commits', 'Multiple contributors appear alphabetically without contact ranking');
    const status = host.querySelector<HTMLSelectElement>('.status-label select')!;
    status.value = 'issue'; status.dispatchEvent(new Event('change', { bubbles: true })); await delay();
    assert(saved[0]?.status === 'issue' && saved[0]?.note === 'Existing note', 'Attribution preserves review status and testing notes');
    [...host.querySelectorAll<HTMLButtonElement>('button')].find(button => button.textContent?.includes('View related flow'))!.click();
    assert(flowShown && host.querySelector('.hint-action')?.textContent === hint.action, 'Attribution preserves flow navigation and check wording');
    await render([], [], true);
    assert(!host.querySelector('.related-unavailable, .related-contributors'), 'Legacy analyses omit empty attribution without inventing contributors');
    await render([], [first.id]);
    assert(!host.querySelector('.related-unavailable, .related-contributors'), 'Missing saved commit metadata adds no repetitive placeholder');
  } finally { root.unmount(); host.remove(); }
}
