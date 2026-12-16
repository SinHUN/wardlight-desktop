import { workspaceFixture } from './workspace-fixture';
// Synthetic UI contract checks. No native repository, account, or AI access.
import React from 'react';
import { createRoot } from 'react-dom/client';
import { App } from '../src/App';
import { transport } from '../src/transport';
import type { Revision, RevisionMatch } from '../src/types';
import '../src/styles.css';
import { testRelatedContributors } from './related-contributors';
import { testSettingsInstructions } from './settings-instructions';
import { testUiLayout } from './ui-layout';
import { testAnalysisMetadata } from './analysis-metadata';
import { testLocalization } from './localization';
import { initializeLocalization } from '../src/i18n';
import { testWorkspace } from './workspace';

initializeLocalization();

const a: Revision = { value: `7660db3${'0'.repeat(33)}`, shortId: '7660db3', label: 'Account recovery', subject: 'Account recovery', committedAt: 1786957920 };
const b: Revision = { value: `1234567e8f9${'0'.repeat(29)}`, shortId: '1234567', label: 'Billing settings', subject: 'Billing settings', committedAt: 1786954320 };
const c: Revision = { value: `aaabbbb${'0'.repeat(33)}`, shortId: 'aaabbbb', label: 'Older settings', subject: 'Older settings', committedAt: 1786867920 };
const entries: RevisionMatch[] = [{ revision: a, references: [{ value: 'refs/heads/main', name: 'main', kind: 'branch' }, { value: 'refs/tags/v1', name: 'v1', kind: 'tag' }] }, { revision: b, references: [] }, { revision: c, references: [] }];
const provider = { kind: 'codex_cli' as const, codexPath: '', codexModel: '', endpoint: '', model: '', maxOutputTokens: 3000 };
const project = { id: 'fixture', name: 'Fixture project', path: 'synthetic-only', head: a.value, commits: [a, b, c], refs: [{ ...a, label: 'main', reference: 'refs/heads/main' }] };
const saved = { version: 1, id: 'saved', projectId: project.id, projectName: project.name, createdAt: 1786957920, selection: { projectId: project.id, base: b.value, head: a.value, mode: 'cumulative' as const, description: '', additional: false, focus: ['functional' as const] }, changes: { base: b.value, head: a.value, changedFiles: 1, includedFiles: 1, excludedFiles: 0, truncated: false }, provider, usage: null, analysis: { summary: 'Synthetic saved result.', hints: [], decisions: [], map: { features: [], relationships: [] } } };
const workspace = workspaceFixture([project], [saved]);
const copied: string[] = [], prepared: { base: string; head: string }[] = [];
const delay = (ms = 40) => new Promise(resolve => setTimeout(resolve, ms));
let deleted = false;
Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async (value: string) => { copied.push(value); } } });
Object.assign(transport, {
  bootstrap: async () => ({ provider, workspace: workspace.snapshot(), hasKey: false, credentialError: null }),
  chooseProject: workspace.chooseProject,
  selectProject: workspace.selectProject,
  selectAnalysis: workspace.selectAnalysis,
  loadSession: async () => ({ checks: [] }),
  listRange: async () => { throw Error('Synthetic Git metadata unavailable'); },
  searchRevisions: async (_: string, query: string) => {
    if (query === 'slow') { await delay(600); return { matches: [entries[2]], limited: false }; }
    if (query === 'broken') throw { message: 'Local history is unavailable.' };
    const needle = query.toLowerCase();
    return { matches: entries.filter(item => !needle || item.revision.subject.toLowerCase().includes(needle) || item.revision.value.includes(needle) || item.references.some(ref => ref.name.toLowerCase().includes(needle))), limited: query === 'limited' };
  },
  resolveRevision: async (_: string, value: string) => {
    if (value === 'ambiguous') throw { code: 'ambiguous_revision', message: 'More than one revision matches. Choose a specific result.' };
    if (value.startsWith('refs/') || value === 'main') {
      if (deleted) throw { message: 'That reference is unavailable locally.' };
      return { ...a, reference: value === 'main' ? 'refs/heads/main' : value };
    }
    const matches = [a, b, c].filter(item => value.length >= 4 && item.value.startsWith(value));
    if (matches.length === 1) return matches[0];
    throw { message: 'That revision is unavailable locally. Choose a result or enter a valid reference.' };
  },
  prepare: async (selection: { base: string; head: string }) => { prepared.push(selection); throw { message: 'Synthetic capture only.' }; },
});
createRoot(document.getElementById('root')!).render(<App />);

const checks: string[] = [];
const startedAt = performance.now();
const progress = document.createElement('script'); progress.id = 'revision-picker-progress'; progress.type = 'application/json'; document.body.append(progress);
function assert(value: unknown, label: string) {
  progress.textContent = JSON.stringify({ completed: checks.length, last: label, elapsedMs: Math.round(performance.now() - startedAt) });
  if (!value) throw Error(label); checks.push(label);
}
async function waitFor<T>(read: () => T, label: string): Promise<NonNullable<T>> {
  for (let attempt = 0; attempt < 100; attempt++) { const value = read(); if (value) return value as NonNullable<T>; await delay(20); }
  throw Error(`Timed out: ${label}`);
}
const from = () => document.getElementById('revision-From') as HTMLInputElement;
const to = () => document.getElementById('revision-To') as HTMLInputElement;
const options = () => [...document.querySelectorAll<HTMLElement>('[role=option]')];
function key(input: HTMLInputElement, name: string) { input.dispatchEvent(new KeyboardEvent('keydown', { key: name, bubbles: true })); }
async function type(input: HTMLInputElement, text: string) {
  input.focus(); await delay();
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, text);
  input.dispatchEvent(new Event('input', { bubbles: true })); await delay();
}
async function results() { await waitFor(() => options().length, 'search results'); }
async function capture() { const button = document.querySelector('.prepare-footer .primary') as HTMLButtonElement; button.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })); button.click(); await delay(); const selection = prepared.at(-1)!; (document.querySelector('.error-banner button') as HTMLButtonElement | null)?.click(); await delay(); return selection; }

let failure = '';
try {
  if (new URLSearchParams(location.search).has('workspace-only')) {
    await testWorkspace(assert, delay);
  } else if (new URLSearchParams(location.search).has('localization-only')) {
    await testLocalization(assert, delay);
  } else if (new URLSearchParams(location.search).has('layout-only')) {
    await testAnalysisMetadata(assert, delay);
    await testUiLayout(assert, delay);
  } else if (new URLSearchParams(location.search).has('settings-only')) {
    await testSettingsInstructions(assert, delay);
  } else {
  await waitFor(() => document.querySelector('.project-picker:not(:disabled)'), 'project picker');
  (document.querySelector('.project-picker') as HTMLButtonElement).click(); await delay(); (document.querySelector('.open-repository') as HTMLButtonElement).click(); await waitFor(() => to()?.value.includes(a.shortId), 'initial selection');
  assert(to().value === `${a.shortId} · ${a.subject}`, 'Selected commit uses its Git abbreviation and subject');
  assert(!document.querySelector('#revision-To-info')!.textContent!.includes(a.shortId), 'Metadata does not repeat the short hash');
  (document.querySelector('#revision-To-info button') as HTMLButtonElement).click(); await delay();
  assert(copied.at(-1) === a.value, 'Copy uses the full commit identifier');

  await type(to(), 'recovery'); await results();
  assert(options().filter(option => option.textContent!.includes('Account recovery')).length === 1, 'Multiple references share one commit result');
  assert(options().some(option => option.textContent!.includes('Branch')) && options().some(option => option.textContent!.includes('Tag')), 'Branch and tag choices are explicit');
  key(to(), 'Enter'); await delay();
  assert(document.querySelector('[role=alert]')?.textContent?.includes('unavailable'), 'Subject match is not silently selected by Enter');
  key(to(), 'Escape'); await delay(); assert(to().value.includes(a.shortId), 'Escape restores the previous selection');
  key(to(), 'b'); await delay(); assert(to().value === 'b' && to().getAttribute('aria-expanded') === 'true', 'Typing after Escape starts a fresh query'); key(to(), 'Escape'); await delay();

  await type(to(), 'billing'); await results(); key(to(), 'ArrowDown'); await delay();
  assert(to().getAttribute('aria-activedescendant') === options()[0].id, 'ArrowDown focuses the first result');
  key(to(), 'Enter'); await waitFor(() => to().value.includes(b.shortId), 'keyboard selection');
  assert((await capture()).head === b.value, 'Explicit keyboard choice updates the validated revision');
  await type(to(), 'unfinished'); key(to(), 'Escape'); await delay();
  assert((await capture()).head === b.value, 'Cancelled query never changes the analysis target');
  await type(to(), 'unfinished'); assert((await capture()).head === b.value && to().value.includes(b.shortId), 'Outside dismissal restores the selected revision before analysis');
  await type(to(), 'e8f9'); await results(); key(to(), 'Enter'); await delay();
  assert(document.querySelector('[role=alert]')?.textContent?.includes('unavailable'), 'Hash fragments do not weaken Git prefix confirmation');
  key(to(), 'Escape'); await delay();

  await type(to(), a.shortId); key(to(), 'Enter'); await waitFor(() => to().getAttribute('aria-expanded') === 'false' && to().value.includes(a.shortId), 'manual hash confirmation');
  assert((await capture()).head === a.value, 'Valid manual prefix resolves to its full hash');
  await type(to(), 'ambiguous'); key(to(), 'Enter'); await delay();
  assert(document.querySelector('[role=alert]')?.textContent?.includes('More than one'), 'Ambiguous confirmation remains unresolved');
  key(to(), 'Escape'); await delay(); assert((await capture()).head === a.value, 'Ambiguous input preserves the validated target');

  await type(to(), 'main'); await results();
  options().find(option => option.textContent?.includes('Branch') && option.textContent.includes('main'))!.click();
  await waitFor(() => to().value.startsWith('main ·'), 'branch identity');
  assert(to().value.includes(a.shortId) && to().value.includes(a.subject), 'Branch identity includes resolved commit details');
  assert((await capture()).head === 'refs/heads/main', 'Branch selection preserves its canonical reference');
  await type(from(), c.shortId); key(from(), 'Enter'); await waitFor(() => from().getAttribute('aria-expanded') === 'false' && from().value.includes(c.shortId), 'from selection');
  const independent = await capture();
  assert(independent.head === 'refs/heads/main' && independent.base === c.value, 'From and To selections are independent');

  await type(to(), 'slow'); assert(document.querySelector('.revision-search-status')?.textContent?.includes('Searching'), 'Search has a loading state'); await delay(220); await type(to(), 'billing'); await results(); await delay(650);
  assert(!options().some(option => option.textContent?.includes(c.subject)), 'Stale search responses cannot replace current results');
  key(to(), 'Escape'); await delay();
  await type(to(), 'nothing-matches'); await waitFor(() => document.querySelector('.revision-search-status')?.textContent?.includes('No revisions'), 'empty state');
  key(to(), 'Tab'); await delay(); assert(to().getAttribute('aria-expanded') === 'false', 'Tab dismisses unfinished search');
  await type(to(), 'broken'); await waitFor(() => document.querySelector('[role=alert]')?.textContent?.includes('history is unavailable'), 'search failure'); key(to(), 'Escape'); await delay();

  (document.querySelector('.saved-list button') as HTMLButtonElement).click(); await delay();
  (document.querySelectorAll('nav button')[0] as HTMLButtonElement).click(); await waitFor(() => to()?.value.startsWith('main ·'), 'return to Analyze');
  assert(from().value.includes(c.shortId), 'Validated revisions survive navigation');
  deleted = true; await type(to(), 'main'); key(to(), 'Enter'); await delay();
  assert(document.querySelector('[role=alert]')?.textContent?.includes('unavailable'), 'Deleted reference is handled without committing a replacement');
  key(to(), 'Escape'); await delay(); deleted = false;

  to().parentElement!.style.position = 'fixed'; to().parentElement!.style.bottom = '12px'; to().parentElement!.style.width = '340px';
  to().click(); await results(); await delay();
  let panel = document.querySelector('.revision-results')!;
  assert(panel.classList.contains('opens-up'), 'Dropdown opens upward near the window bottom');
  const bounds = panel.getBoundingClientRect();
  assert(bounds.top >= 0 && bounds.bottom <= innerHeight && bounds.left >= 0 && bounds.right <= innerWidth, 'Dropdown is constrained to the window');
  key(to(), 'ArrowUp'); await delay(); assert(to().getAttribute('aria-activedescendant') === options().at(-1)!.id, 'ArrowUp starts at the last result');
  key(to(), 'Escape'); await delay(); to().parentElement!.removeAttribute('style');
  to().focus(); to().click(); await results();
  assert(!document.documentElement.scrollTop, 'Dropdown navigation does not scroll the document');
  if (!new URLSearchParams(location.search).has('picker-only')) {
  await testRelatedContributors(assert, delay);
  await testSettingsInstructions(assert, delay);
  await testWorkspace(assert, delay);
  await testAnalysisMetadata(assert, delay);
  await testUiLayout(assert, delay);
  await testLocalization(assert, delay);
  await testUiLayout(assert, delay, 'hu');
  }
  }
} catch (error) { failure = String(error); }
const output = document.createElement('script'); output.id = 'revision-picker-result'; output.type = 'application/json'; output.textContent = JSON.stringify({ passed: !failure, checks, failure, elapsedMs: Math.round(performance.now() - startedAt) }); document.body.append(output);
