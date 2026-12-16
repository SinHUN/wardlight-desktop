import { createRoot } from 'react-dom/client';
import { App } from '../src/App';
import { transport } from '../src/transport';
import { t, setLanguage } from '../src/i18n';
import type { Check, Project, Report, Selection } from '../src/types';
import { workspaceFixture } from './workspace-fixture';

export async function testWorkspace(assert: (value: unknown, label: string) => void, delay: () => Promise<unknown>) {
  const original = { ...transport };
  const previous = document.getElementById('root')!; previous.hidden = true;
  const host = document.createElement('div'); document.body.append(host); let root = createRoot(host);
  const provider = { kind: 'codex_cli' as const, codexPath: '', codexModel: '', endpoint: '', model: '', maxOutputTokens: 3000 };
  const project = (id: string): Project => ({ id, name: `Project ${id}`, path: `/synthetic/${id}`, head: 'b'.repeat(40), refs: [], commits: [] });
  const a = project('A'), b = project('B');
  function report(project: Project, suffix: string): Report {
    return { version: 1, id: `${project.id}-${suffix}`, projectId: project.id, projectName: project.name, createdAt: 1700000000,
      selection: { projectId: project.id, base: 'a'.repeat(40), head: project.head, focus: ['functional'], description: `Analysis ${project.id}-${suffix}`, additional: false },
      changes: { base: 'a'.repeat(40), head: project.head, changedFiles: 1, includedFiles: 1, excludedFiles: 0, truncated: false }, provider, usage: null,
      analysis: { summary: `Result ${project.id}-${suffix}`, decisions: [], hints: [{ id: 'shared-hint-id', title: `Check ${project.id}-${suffix}`, action: `Action ${project.id}-${suffix}`, why: '', focus: 'functional', attentionPercent: 100, featureIds: [`feature-${project.id}-${suffix}`] }],
        map: { features: [{ id: `feature-${project.id}-${suffix}`, label: `Feature ${project.id}-${suffix}`, description: `Flow ${project.id}-${suffix}` }], relationships: [] } } };
  }
  const a1 = report(a, 'one'), a2 = report(a, 'two'), b1 = report(b, 'one'), created = report(b, 'new');
  const store = workspaceFixture([a, b], [a1, a2, b1]);
  const notes = new Map<string, Check[]>();
  let prepares = 0, analyses = 0, releaseSave: (() => void) | undefined;
  let delaySave = false, blockProject: (() => void) | undefined;
  let cached: Report | null = null;
  const selected: Selection[] = [];
  Object.assign(transport, {
    bootstrap: async () => ({ provider, hasKey: false, credentialError: null, language: 'en', workspace: store.snapshot() }),
    chooseProject: store.chooseProject,
    selectProject: async (id: string) => {
      if (id === b.id && blockProject) await new Promise<void>(resolve => { blockProject = resolve; });
      return store.selectProject(id);
    },
    selectAnalysis: store.selectAnalysis,
    loadSession: async (id: string) => ({ checks: structuredClone(notes.get(id) ?? []) }),
    saveCheck: async (id: string, check: Check) => {
      notes.set(id, [structuredClone(check)]);
      if (delaySave) { delaySave = false; await new Promise<void>(resolve => { releaseSave = resolve; }); }
      return { checks: structuredClone(notes.get(id)!) };
    },
    prepare: async (selection: Selection) => {
      prepares++; selected.push(selection);
      return { id: 'synthetic-preview', providerKind: 'codex_cli', endpoint: 'synthetic-only', model: 'fixture', context: '{}', contextBytes: 2, estimatedInputTokens: 1, maxOutputTokens: null, summary: created.changes, cached };
    },
    analyze: async (_id: string, consent: boolean) => { assert(consent, 'New analysis retains explicit context approval'); analyses++; store.reports.unshift(created); return created; },
  });
  async function waitFor(read: () => unknown) { for (let i = 0; i < 100; i++) { if (read()) return; await delay(); } throw Error('Workspace fixture did not finish'); }
  const buttons = () => [...host.querySelectorAll<HTMLButtonElement>('button')];
  const button = (key: Parameters<typeof t>[0]) => buttons().find(item => item.textContent?.trim().endsWith(t(key)))!;
  const ready = () => host.querySelector<HTMLButtonElement>('.project-picker')?.disabled === false;
  async function switchProject(id: string) {
    host.querySelector<HTMLButtonElement>('.project-picker')!.click(); await delay();
    [...host.querySelectorAll<HTMLButtonElement>('.project-options button')].find(item => item.querySelector('strong')?.textContent === `Project ${id}`)!.click();
    await waitFor(() => ready() && host.querySelector('.project-picker')?.textContent?.includes(`Project ${id}`));
  }
  async function openReport(id: string) {
    [...host.querySelectorAll<HTMLButtonElement>('.saved-list button')].find(item => item.querySelector('strong')?.textContent === `Analysis ${id}`)!.click();
    await waitFor(() => ready() && host.querySelector('.hint-heading h3')?.textContent === `Check ${id}`);
  }
  try {
    setLanguage('en'); root.render(<App />); await waitFor(ready);
    assert(!host.querySelector('.saved-list') && !host.querySelector('.selected-analysis') && host.querySelector('h1')?.textContent === t('project.choose'), 'No project exposes no global reports or analysis views');
    await switchProject(a.id);
    assert(host.querySelectorAll('.saved-list button').length === 2 && !host.querySelector('.saved-list')?.textContent?.includes('B-one'), 'Saved analyses are scoped to the current project');
    assert(prepares === 0 && analyses === 0 && host.querySelector('h1')?.textContent === t('nav.new_analysis'), 'Opening a project never prepares or starts an analysis');
    await openReport(a1.id);
    assert(host.querySelectorAll('.selected-analysis nav button').length === 2, 'Selecting an analysis exposes its Test guidance and Feature map views');
    host.querySelector<HTMLElement>('.hint-heading')!.click(); await delay();
    host.querySelector<HTMLButtonElement>('.note-details summary')!.click(); await delay();
    const textarea = host.querySelector<HTMLTextAreaElement>('.note-details textarea')!;
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!.call(textarea, 'Only Project A');
    textarea.dispatchEvent(new Event('input', { bubbles: true })); await delay();
    delaySave = true; host.querySelector<HTMLFormElement>('.note-details form')!.requestSubmit(); await waitFor(() => releaseSave);
    await switchProject(b.id);
    assert(!host.querySelector('.hint-card') && !host.textContent?.includes('Check A-one'), 'Project switching clears old report content and notes immediately');
    await openReport(b1.id); releaseSave!(); await delay();
    assert(host.querySelector<HTMLTextAreaElement>('.note-details textarea')!.value === '', 'A late note-save response cannot contaminate another project sharing the hint ID');
    button('nav.map').click(); await waitFor(() => ready() && host.querySelector('.map-panel'));
    assert(host.querySelector('.node-label')?.textContent === 'Feature B-one', 'Feature map always belongs to the selected analysis');
    await switchProject(a.id);
    assert(host.querySelector('.hint-heading h3')?.textContent === 'Check A-one' && host.querySelector<HTMLTextAreaElement>('.note-details textarea')?.value === 'Only Project A', 'Switching back restores the selected analysis and saved notes');
    await openReport(a2.id);
    assert(host.querySelector<HTMLTextAreaElement>('.note-details textarea')!.value === '', 'Selecting another saved analysis does not inherit notes by hint ID');
    button('nav.map').click(); await waitFor(() => ready() && host.querySelector('.map-panel'));
    root.unmount(); root = createRoot(host); root.render(<App />); await waitFor(ready);
    assert(host.querySelector('.project-picker')?.textContent?.includes('Project A') && host.querySelector('.node-label')?.textContent === 'Feature A-two', 'Restart restores the last project, selected analysis and view');
    assert(prepares === 0 && analyses === 0, 'Restore and navigation make no analysis requests');
    store.missing.add(a.id); root.unmount(); root = createRoot(host); root.render(<App />); await waitFor(ready);
    assert(host.querySelector('.repository-notice') && host.querySelector('.node-label')?.textContent === 'Feature A-two', 'Missing repositories preserve offline access to the intended saved map');
    button('nav.new_analysis').click(); await waitFor(() => ready() && host.querySelector('h1')?.textContent === t('nav.new_analysis'));
    assert(!host.querySelector('.change-form') && host.textContent?.includes(t('project.repository_needed')), 'Unavailable repositories cannot start a new analysis');
    store.missing.delete(a.id); button('project.retry').click(); await waitFor(() => ready() && host.querySelector('.change-form'));
    assert(!host.querySelector('.repository-notice'), 'Retry reopens a recovered repository without analysis');
    blockProject = () => {};
    host.querySelector<HTMLButtonElement>('.project-picker')!.click(); await delay();
    [...host.querySelectorAll<HTMLButtonElement>('.project-options button')].find(item => item.querySelector('strong')?.textContent === b.name)!.click(); await delay();
    assert(!host.querySelector('.hint-card, .map-panel') && !host.textContent?.includes('Check A-two'), 'A delayed project-open response never leaves stale analysis content visible');
    blockProject!(); blockProject = undefined; await waitFor(ready);
    button('nav.new_analysis').click(); await waitFor(() => ready() && host.querySelector('.prepare-footer .primary'));
    host.querySelector<HTMLButtonElement>('.prepare-footer .primary')!.click(); await waitFor(() => host.querySelector('dialog[open] .consent input'));
    assert(selected.at(-1)?.projectId === b.id && analyses === 0, 'New analysis prepares only the current project and waits for approval');
    host.querySelector<HTMLInputElement>('.consent input')!.click(); await delay();
    host.querySelector<HTMLButtonElement>('dialog .dialog-actions .primary')!.click(); await waitFor(() => ready() && host.querySelector('.hint-heading h3')?.textContent === 'Check B-new');
    assert(analyses === 1 && host.querySelector('.saved-list')?.textContent?.includes('Analysis B-new') && !host.querySelector('.saved-list')?.textContent?.includes('Analysis A'), 'Creating and saving an analysis activates it only within its project');
    button('nav.map').click(); await waitFor(() => ready() && host.querySelector('.map-panel'));
    assert(host.querySelector('.node-label')?.textContent === 'Feature B-new', 'New analysis guidance and map refer to the same result');
    cached = b1; button('nav.new_analysis').click(); await waitFor(() => ready() && host.querySelector('.prepare-footer .primary'));
    host.querySelector<HTMLButtonElement>('.prepare-footer .primary')!.click(); await waitFor(() => ready() && host.querySelector('.hint-heading h3')?.textContent === 'Check B-one');
    assert(analyses === 1 && !host.querySelector('dialog[open]'), 'A cached analysis activates its own views without another AI request');
  } finally { releaseSave?.(); blockProject?.(); root.unmount(); host.remove(); previous.hidden = false; Object.assign(transport, original); }
}
