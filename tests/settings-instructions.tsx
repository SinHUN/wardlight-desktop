import React from 'react';
import { createRoot } from 'react-dom/client';
import { Settings } from '../src/components/Settings';
import { transport } from '../src/transport';
import type { InstructionSettings, Project } from '../src/types';

export async function testSettingsInstructions(assert: (value: unknown, label: string) => void, delay: () => Promise<unknown>) {
  const host = document.createElement('div'); document.body.append(host);
  const root = createRoot(host);
  const originalLoad = transport.loadInstructions, originalSave = transport.saveInstructions, originalProvider = transport.saveProvider;
  let guidelines = 'Prefer representative outcomes.', saves = 0, providerSaves = 0, closed = false;
  const contexts = new Map<string, string>();
  const provider = { kind: 'codex_cli' as const, codexPath: '', codexModel: '', endpoint: '', model: '', maxOutputTokens: 3000 };
  const project = (id: string): Project => ({ id, name: `Project ${id}`, path: 'synthetic-only', head: '', refs: [], commits: [] });
  const areas = () => [...host.querySelectorAll<HTMLTextAreaElement>('textarea')];
  const form = () => areas()[0].closest('form')!;
  async function waitFor(read: () => unknown) { for (let i = 0; i < 100; i++) { if (read()) return; await delay(); } throw Error('Settings did not finish loading'); }
  let generation = 0;
  async function render(scope: Project | null) {
    root.render(<Settings key={generation++} provider={provider} hasKey={false} project={scope} onClose={() => { closed = true; }} onSaved={async () => {}} onCleared={() => {}} />);
    await delay();
    await waitFor(() => areas().length === 2 && !areas()[0].matches(':disabled'));
  }
  async function type(area: HTMLTextAreaElement, value: string) {
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!.call(area, value);
    area.dispatchEvent(new Event('input', { bubbles: true })); await delay();
  }
  async function save() { form().requestSubmit(); await waitFor(() => form().querySelector('[role=status]') || form().querySelector('[role=alert]')); }
  transport.loadInstructions = async id => ({ testingGuidelines: guidelines, projectContext: id ? contexts.get(id) ?? '' : '' });
  transport.saveInstructions = async (value: InstructionSettings, id?: string) => {
    saves++; guidelines = value.testingGuidelines;
    if (id) contexts.set(id, value.projectContext);
  };
  transport.saveProvider = async () => { providerSaves++; };
  try {
    await render(null);
    assert(areas()[0].value === guidelines && areas()[1].disabled && areas()[1].value === '', 'Settings allows global guidelines without a selected repository');
    assert(areas().every(area => area.maxLength === 4000 && area.rows === 3), 'Instruction editors are compact bounded plain-text fields');
    await type(areas()[0], 'Check persistent outcomes.'); await save();
    assert(guidelines === 'Check persistent outcomes.' && providerSaves === 0, 'Saving instructions is independent of provider settings');
    await render(project('A'));
    host.querySelector<HTMLDetailsElement>('details.settings-details:has(textarea)')!.open = true;
    await type(areas()[1], 'Prioritize checkout.'); await save();
    assert(contexts.get('A') === 'Prioritize checkout.', 'Project Context saves for the active repository');
    await render(project('B'));
    assert(areas()[0].value === guidelines && areas()[1].value === '', 'Another repository receives global guidelines without the first project context');
    await type(areas()[1], 'Prioritize account recovery.'); await save();
    await render(project('A'));
    assert(areas()[1].value === 'Prioritize checkout.', 'Reopening Settings restores the repository context');
    const beforeReset = saves;
    [...form().querySelectorAll<HTMLButtonElement>('button')].find(button => button.textContent === 'Reset')!.click(); await delay();
    assert(areas().every(area => area.value === '') && saves === beforeReset, 'Reset clears only the instruction drafts until saved');
    await save();
    assert(guidelines === '' && contexts.get('A') === '' && contexts.get('B') === 'Prioritize account recovery.', 'Saving Reset preserves other repositories and provider settings');
    await render(project('B'));
    await type(areas()[1], 'Unsaved change');
    host.querySelector<HTMLButtonElement>('[aria-label="Close dialog"]')!.click();
    assert(closed && contexts.get('B') === 'Prioritize account recovery.', 'Closing Settings does not save instruction drafts');
    await render(project('B'));
    transport.saveInstructions = async () => { throw { message: 'Synthetic save failure.' }; };
    await type(areas()[1], 'Retry this draft'); await save();
    assert(form().querySelector('[role=alert]')?.textContent === 'Synthetic save failure.' && areas()[1].value === 'Retry this draft', 'Failed saves preserve the editable instruction draft');
    transport.loadInstructions = async () => { throw { message: 'Synthetic load failure.' }; };
    root.render(<Settings key={generation++} provider={provider} hasKey={false} project={null} onClose={() => {}} onSaved={async () => {}} onCleared={() => {}} />);
    await waitFor(() => host.querySelector('[role=alert]')?.textContent === 'Synthetic load failure.');
    assert(areas()[0].matches(':disabled') && form().querySelector('button')?.matches(':disabled'), 'Failed loading cannot overwrite saved instructions with empty drafts');
  } finally {
    transport.loadInstructions = originalLoad; transport.saveInstructions = originalSave; transport.saveProvider = originalProvider;
    root.unmount(); host.remove();
  }
}
