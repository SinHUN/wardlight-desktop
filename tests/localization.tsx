import { workspaceFixture } from './workspace-fixture';
import React from 'react';
import { createRoot } from 'react-dom/client';
import { App } from '../src/App';
import { t, getLanguage, setLanguage, dateTime, number, localizeMessage, type Language } from '../src/i18n';
import { transport } from '../src/transport';
import type { Report } from '../src/types';

export async function testLocalization(assert: (value: unknown, label: string) => void, delay: () => Promise<unknown>) {
  const original = { ...transport };
  const host = document.createElement('div'); document.body.append(host); let root = createRoot(host);
  const previous = document.getElementById('root')!; previous.hidden = true;
  let persisted: Language = 'en', saves = 0, rejectSave = false, providerSaves = 0;
  const provider = { kind: 'codex_cli' as const, codexPath: '', codexModel: '', endpoint: '', model: '', maxOutputTokens: 3000 };
  const first = { value: 'a'.repeat(40), shortId: 'aaaaaaa', label: 'Git subject: Árvíztűrő', subject: 'Git subject: Árvíztűrő', committedAt: 1700000000 };
  const second = { ...first, value: 'b'.repeat(40), shortId: 'bbbbbbb' };
  const project = { id: 'localized', name: 'Unchanged project', path: 'synthetic-only', head: first.value, refs: [], commits: [first, second] };
  const report: Report = { version: 1, id: 'saved', projectId: project.id, projectName: project.name, createdAt: first.committedAt,
    provider, usage: null, selection: { projectId: project.id, base: second.value, head: first.value, focus: ['functional'], description: 'Original user context.', additional: false },
    changes: { base: second.value, head: first.value, changedFiles: 1, includedFiles: 1, excludedFiles: 0, truncated: false },
    analysis: { summary: 'Original AI summary.', decisions: ['Original AI decision.'], hints: [{ id: 'saved-check', title: 'Original AI title.', action: 'Original AI instructions.', why: 'Original AI insight.', focus: 'functional', attentionPercent: 100, featureIds: [] }], map: { features: [], relationships: [] } } };
  const workspace = workspaceFixture([project], [report]);
  const note = 'Original note. Megőrzött jegyzet.';
  transport.bootstrap = async () => ({ provider, hasKey: false, credentialError: null, workspace: workspace.snapshot(), language: persisted });
  transport.saveLanguage = async value => { if (rejectSave) throw { code: 'storage', message: 'Local data could not be saved or opened. Check available space and folder permissions.' }; persisted = value; saves++; };
  transport.chooseProject = workspace.chooseProject;
  transport.selectProject = workspace.selectProject;
  transport.selectAnalysis = workspace.selectAnalysis;
  transport.loadInstructions = async () => ({ testingGuidelines: 'Original guidelines.', projectContext: 'Original project context.' });
  transport.saveProvider = async () => { providerSaves++; };
  transport.loadSession = async () => ({ checks: [{ hintId: 'saved-check', status: 'checked', note }] });
  transport.prepare = async () => ({ id: 'preview', providerKind: 'codex_cli', endpoint: 'Codex CLI → ChatGPT', model: 'Codex default', context: '{"untrustedRepositoryDiff":"unchanged diff","userDescription":"Original context."}', contextBytes: 1024, estimatedInputTokens: 400, maxOutputTokens: null, summary: report.changes, cached: null });
  async function waitFor(read: () => unknown) { for (let i = 0; i < 100; i++) { if (read()) return; await delay(); } throw Error('Localization fixture did not finish'); }
  const button = (key: Parameters<typeof t>[0]) => [...host.querySelectorAll<HTMLButtonElement>('button')].find(item => item.textContent?.trim().includes(t(key)))!;
  async function openSettings() { button('common.settings').click(); await waitFor(() => host.querySelector('.language-field select:not(:disabled)') && host.querySelector('textarea:not(:disabled)')); }
  async function switchTo(value: Language) {
    const select = host.querySelector<HTMLSelectElement>('.language-field select')!;
    select.value = value; select.dispatchEvent(new Event('change', { bubbles: true }));
    await waitFor(() => !select.disabled && getLanguage() === value);
  }
  const closeSettings = () => host.querySelector<HTMLButtonElement>('dialog .icon-button')!.click();
  async function type(field: HTMLInputElement | HTMLTextAreaElement, value: string) {
    Object.getOwnPropertyDescriptor(field instanceof HTMLInputElement ? HTMLInputElement.prototype : HTMLTextAreaElement.prototype, 'value')!.set!.call(field, value);
    field.dispatchEvent(new Event('input', { bubbles: true })); await delay();
  }
  try {
    setLanguage('en'); root.render(<App />);
    await waitFor(() => host.querySelector('.project-picker:not(:disabled)'));
    assert(host.querySelector('h1')?.textContent === t('project.choose') && document.documentElement.lang === 'en', 'English is the default UI language');
    await openSettings();
    assert([...host.querySelectorAll('.language-field option')].map(item => item.textContent).join('|') === 'English|Magyar', 'Language options use their own names');
    const areas = [...host.querySelectorAll<HTMLTextAreaElement>('textarea')];
    await type(areas[0], 'Unsaved guidelines.');
    await switchTo('hu');
    assert(persisted === 'hu' && document.documentElement.lang === 'hu' && host.querySelector('h1')?.textContent === t('project.choose') && host.querySelector('dialog h2')?.textContent === t('common.settings'), 'Selecting Magyar persists and immediately updates the open Settings dialog and underlying screen');
    assert(areas[0].value === 'Unsaved guidelines.' && providerSaves === 0, 'Switching language preserves instruction drafts without saving provider settings');
    const providerSelect = host.querySelector<HTMLSelectElement>('.provider-field select')!;
    providerSelect.value = 'open_ai_compatible'; providerSelect.dispatchEvent(new Event('change', { bubbles: true })); await delay();
    const endpoint = host.querySelector<HTMLInputElement>('input[type=url]')!;
    await type(endpoint, 'invalid-url'); endpoint.checkValidity();
    assert(endpoint.validationMessage === t('validation.url'), 'Native form validation uses the selected language');
    await switchTo('en');
    assert(endpoint.validationMessage === t('validation.url') && endpoint.value === 'invalid-url', 'Language switching updates an existing validation message without changing form input');
    await type(endpoint, 'https://fixture.invalid/v1/chat/completions');
    assert(endpoint.checkValidity(), 'Editing invalid input clears localized custom validity');
    rejectSave = true;
    const languageSelect = host.querySelector<HTMLSelectElement>('.language-field select')!;
    languageSelect.value = 'hu'; languageSelect.dispatchEvent(new Event('change', { bubbles: true }));
    await waitFor(() => host.querySelector('dialog [role=alert]'));
    assert(getLanguage() === 'en' && persisted === 'en' && host.querySelector('dialog [role=alert]')?.textContent === localizeMessage('Local data could not be saved or opened. Check available space and folder permissions.'), 'A failed language save reports the error and retains the previous language');
    rejectSave = false; await switchTo('hu'); closeSettings(); await delay();
    host.querySelector<HTMLButtonElement>('.project-picker')!.click(); await delay(); host.querySelector<HTMLButtonElement>('.open-repository')!.click(); await waitFor(() => host.querySelector('#revision-To'));
    assert(host.querySelector<HTMLInputElement>('#revision-To')?.value.includes(first.subject) && host.querySelector<HTMLInputElement>('#revision-To')?.value.includes(first.shortId), 'Hungarian UI leaves Git subjects and identifiers unchanged');
    assert(host.querySelector('.focus-grid')?.textContent?.includes(t('focus.functional_detail')), 'Focus ward labels and descriptions are translated');
    button('app.review_analyze').click(); await waitFor(() => host.querySelector('dialog .context-preview'));
    assert(host.querySelector('dialog h2')?.textContent === t('app.review_sending') && host.querySelector('.context-preview pre')?.textContent === '{"untrustedRepositoryDiff":"unchanged diff","userDescription":"Original context."}', 'Analysis preview translates its UI and preserves approved context verbatim');
    button('common.back').click(); await delay();
    host.querySelector<HTMLButtonElement>('.saved-list button')!.click(); await waitFor(() => host.querySelector('.hint-card'));
    assert((host.querySelector('.explore-summary') ?? host.querySelector('.analysis-title'))?.textContent === report.analysis.summary && host.querySelector('.hint-action')?.textContent === report.analysis.hints[0].action, 'Existing AI-generated analysis is never translated');
    await openSettings(); await switchTo('en'); closeSettings(); await delay();
    assert(host.querySelector('.hint-heading h3')?.textContent === report.analysis.hints[0].title && host.querySelector('.note-details textarea')?.textContent === note && host.querySelector<HTMLSelectElement>('.status-label select')?.value === 'checked', 'Switching on Test guidance preserves generated content, review states and saved notes');
    button('nav.map').click(); await delay();
    assert(host.querySelector('.empty-small')?.textContent === t('map.empty'), 'Feature map empty state is localized');
    await openSettings(); await switchTo('hu'); closeSettings(); await delay();
    assert(host.querySelector('h1')?.textContent === t('nav.map') && host.querySelector('.empty-small')?.textContent === t('map.empty'), 'Feature map and empty state update immediately');
    root.unmount(); setLanguage('en');
    root = createRoot(host);
    root.render(<App />); await waitFor(() => getLanguage() === 'hu' && host.querySelector('.project-picker:not(:disabled)'));
    assert(host.querySelector('h1')?.textContent === t('nav.map') && saves === 5, 'Restarting restores the persisted UI language and selected analysis view through bootstrap');

    for (const selected of ['en', 'hu'] as const) {
      setLanguage(selected); const locale = selected === 'hu' ? 'hu-HU' : 'en-US';
      for (const count of [0, 1, 2, 1000]) assert(t('range.commit_count', { count }) === `${new Intl.NumberFormat(locale).format(count)} ${selected === 'en' && count !== 1 ? 'commits' : 'commit'}`, `${selected}: plurals and numeric interpolation (${count})`);
      assert(t('contributors.heading_one', { names: 'Fixture', count: 2 }).endsWith('2 commits') === (selected === 'en'), `${selected}: one contributor can have multiple commits`);
      assert(number(12345.67) === new Intl.NumberFormat(locale).format(12345.67), `${selected}: numeric formatting`);
      assert(t('contributors.copy_label', { hash: first.value }).includes(first.value), `${selected}: interpolation preserves technical identifiers`);
      assert(localizeMessage({ message: 'Analysis cancelled.' }) === (selected === 'hu' ? 'Az elemzés megszakítva.' : 'Analysis cancelled.'), `${selected}: native errors are localized at display time`);
      for (const iso of ['2026-03-29T00:30:00Z', '2026-03-29T01:30:00Z', '2026-10-25T00:30:00Z', '2026-10-25T01:30:00Z']) {
        const options: Intl.DateTimeFormatOptions = { timeZone: 'Europe/Budapest', dateStyle: 'short', timeStyle: 'long' };
        assert(dateTime(Date.parse(iso) / 1000, options) === new Intl.DateTimeFormat(locale, options).format(new Date(iso)), `${selected}: timezone and DST preserved at ${iso}`);
      }
      const clock: Intl.DateTimeFormatOptions = { timeZone: 'Europe/Budapest', hour: '2-digit', minute: '2-digit', hourCycle: 'h23' };
      assert(dateTime(Date.parse('2026-03-29T00:30:00Z') / 1000, clock) === '01:30' && dateTime(Date.parse('2026-03-29T01:30:00Z') / 1000, clock) === '03:30', `${selected}: spring daylight saving skips the missing hour`);
      assert(dateTime(Date.parse('2026-10-25T00:30:00Z') / 1000, clock) === '02:30' && dateTime(Date.parse('2026-10-25T01:30:00Z') / 1000, clock) === '02:30', `${selected}: autumn daylight saving preserves both repeated-hour timestamps`);
      assert(dateTime(Number.NaN) === t('date.unavailable'), `${selected}: invalid dates have a translated fallback`);
    }
  } finally { Object.assign(transport, original); root.unmount(); host.remove(); previous.hidden = false; setLanguage('en'); }
}
