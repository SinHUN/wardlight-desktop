import { workspaceFixture } from './workspace-fixture';
import React from 'react';
import { createRoot } from 'react-dom/client';
import { App } from '../src/App';
import { FunctionalMap } from '../src/components/FunctionalMap';
import { transport } from '../src/transport';
import { t, dateTime, setLanguage, type Language } from '../src/i18n';
import en from '../src/i18n/en.json';
import type { Check, FunctionalMap as MapData, ProviderConfig, Report } from '../src/types';

export async function testUiLayout(assert: (value: unknown, label: string) => void, delay: () => Promise<unknown>, language: Language = new URLSearchParams(location.search).get('language') === 'hu' ? 'hu' : 'en') {
  const parameters = new URLSearchParams(location.search);
  if (parameters.has('narrow-layout')) {
    // Desktop Chromium can impose a 500px minimum window. A same-origin frame
    // exercises an actual 390px CSS viewport rather than silently testing 500px.
    const previous = document.getElementById('root')!; previous.hidden = true;
    const frame = document.createElement('iframe'); frame.style.cssText = 'display:block;width:390px;height:840px;border:0;max-width:100%';
    const url = new URL(location.href); url.searchParams.delete('narrow-layout'); frame.src = url.href; document.body.append(frame);
    let result: { passed: boolean; checks: string[]; failure: string } | undefined;
    try {
      for (let i = 0; i < 300; i++) {
        const text = frame.contentDocument?.querySelector('#revision-picker-result')?.textContent;
        if (text) { result = JSON.parse(text); break; }
        await delay();
      }
      if (!result) throw Error('Narrow viewport checks did not complete');
      for (const check of result.checks) assert(true, `${check} (390px)`);
      if (!result.passed) throw Error(result.failure);
    } finally { if (!parameters.has('preview') || !result?.passed) { frame.remove(); previous.hidden = false; } }
    return;
  }
  setLanguage(language);
  const original = { ...transport };
  const previous = document.getElementById('root')!; previous.hidden = true;
  const host = document.createElement('div'); document.body.append(host); const root = createRoot(host);
  const features = Array.from({ length: 5 }, (_, index) => ({ id: `step_${index}`, label: `Business step ${index + 1}`, description: `Observable outcome ${index + 1}` }));
  const map: MapData = { features, relationships: [{ from: 'step_0', to: 'step_1', label: 'continues' }, { from: 'step_1', to: 'step_4', label: 'completes' }, { from: 'step_4', to: 'step_0', label: 'restarts' }] };
  let provider: ProviderConfig = { kind: 'codex_cli', codexPath: '', codexModel: '', endpoint: '', model: '', maxOutputTokens: 3000 };
  const project = { id: 'layout', name: 'Layout fixture', path: 'synthetic-only', head: 'b'.repeat(40), refs: [], commits: [] };
  const report: Report = { version: 1, id: 'layout-report', projectId: project.id, projectName: project.name, createdAt: 1700000000,
    selection: { projectId: project.id, base: 'a'.repeat(40), head: project.head, focus: ['functional'], description: '', additional: false },
    changes: { base: 'a'.repeat(40), head: project.head, includedFiles: 1, changedFiles: 1, excludedFiles: 0, truncated: false }, provider, usage: null,
    commitDetails: [{ id: 'c'.repeat(40), shortId: 'ccccccc', subject: 'Update repeated submissions', author: 'Fixture contributor', authorEmail: 'fixture@example.invalid', authoredAt: 1700000000 }],
    analysis: { summary: 'The completed result is updated.', hints: [{ id: 'repeated-submission', title: 'Review repeated submissions after an interrupted request', action: 'Submit a request, interrupt it, then retry. Check that the completed result appears once.', why: 'Retrying may leave a previous result visible.', focus: 'functional', attentionPercent: 100, featureIds: ['step_0'], relatedCommits: [{ commitId: 'c'.repeat(40), evidence: [{ commitLine: 1, finalLine: 1 }] }] }], decisions: [], map, assessment: { kind: 'behavioral', testingScope: 'targeted', explanation: 'Check completion of the flow.', internalChanges: [] } } };
  const workspace = workspaceFixture([project], [report]);
  report.selection.description = 'Repeated request recovery';
  report.createdAt = Date.parse('2026-11-22T13:43:00Z') / 1000;
  report.analysis.summary = 'The completed result is updated. ' + 'Interrupted requests now display the completed result after a retry. '.repeat(8);
  report.changes.truncated = true;
  report.analysis.hints.push({ ...report.analysis.hints[0], id: 'long-check', title: 'Check a long localized flow title with repeated context. '.repeat(5), action: 'Original instructions remain complete.\n'.repeat(18), focus: 'non_functional', relatedCommits: [] });
  let opened = 0, checked = 0;
  let savedChecks: Check[] = [];
  let rejectSave = false;
  transport.bootstrap = async () => ({ provider, workspace: workspace.snapshot(), hasKey: false, credentialError: null, language });
  transport.chooseProject = async () => { opened++; return workspace.chooseProject(); };
  transport.selectProject = workspace.selectProject;
  transport.selectAnalysis = workspace.selectAnalysis;
  transport.loadSession = async () => ({ checks: savedChecks });
  const commitDates = ['2026-11-21T12:00:00Z', '2026-11-18T12:00:00Z', '2026-11-20T12:00:00Z'].map(date => Date.parse(date) / 1000);
  transport.listRange = async request => ({ base: request.base, head: request.head, commits: commitDates.map((committedAt, index) => ({ id: [ 'c'.repeat(40), 'd'.repeat(40), request.head ][index], parent: request.base, label: 'Synthetic commit', committedAt })) });
  transport.saveCheck = async (_id, check) => { if (rejectSave) throw Error('Local data could not be saved or opened. Check available space and folder permissions.'); savedChecks = [...savedChecks.filter(item => item.hintId !== check.hintId), check]; return { checks: savedChecks }; };
  transport.loadInstructions = async () => ({ testingGuidelines: '', projectContext: '' });
  transport.checkCodex = async () => { checked++; return { authenticated: true, version: 'fixture', message: en['error.native.ready_using_your_existing_chatgpt_sign_in_codex_plan_limits_apply'] }; };
  transport.saveProvider = async value => { provider = value; };
  async function waitFor(read: () => unknown) { for (let i = 0; i < 100; i++) { if (read()) return; await delay(); } throw Error('UI layout fixture did not finish'); }
  const rect = (element: Element) => element.getBoundingClientRect();
  const button = (text: string) => [...host.querySelectorAll<HTMLButtonElement>('button')].find(item => item.textContent?.trim().endsWith(text))!;
  let keepPreview = false;
  try {
    root.render(<App />);
    await waitFor(() => host.querySelector<HTMLButtonElement>('.project-picker')?.disabled === false);
    const picker = host.querySelector<HTMLButtonElement>('.project-picker')!;
    const plus = rect(picker.querySelector('svg')!), symbol = rect(picker.querySelector('.project-symbol')!);
    assert(Math.abs(plus.top + plus.height / 2 - symbol.top - symbol.height / 2) < 1 && Math.abs(plus.left + plus.width / 2 - symbol.left - symbol.width / 2) < 1, 'Open Project plus is centered vertically and horizontally');
    assert(picker.children.length === 3 && picker.getAttribute('aria-expanded') === 'false', 'Project selector exposes a collapsed recent-project dropdown');
    const triangle = picker.querySelector('.disclosure-icon')!;
    assert(rect(triangle).width === 12 && rect(triangle).height === 12 && Math.abs(rect(triangle).top + 6 - rect(picker).top - rect(picker).height / 2) < 1, 'Sidebar disclosure triangle has a fixed size and is vertically centered');
    assert(host.querySelector('.sidebar-bottom')?.children.length === 1 && host.querySelector('.sidebar-bottom .settings-button'), 'Sidebar footer contains Settings without redundant workspace status');
    const indicator = host.querySelector('.private-label')!;
    assert(getComputedStyle(indicator).display !== 'none' && rect(indicator).right <= innerWidth, 'Read-only repository access remains visible within the window');
    assert(host.querySelector('h1')?.textContent === t('project.choose'), 'No-project state offers a compact repository entry point');
    assert(host.querySelectorAll('nav button').length === 1 && !host.querySelector('.selected-analysis'), 'Analysis views appear only after an analysis is selected');
    picker.click(); await delay(); host.querySelector<HTMLButtonElement>('.open-repository')!.click(); await waitFor(() => picker.textContent?.includes(project.name));
    assert(opened === 1, 'Open Project retains the folder-selection interaction');
    assert([...host.querySelectorAll<HTMLElement>('.change-form input, .change-form select, .focus-option, nav button')].every(item => rect(item).left >= 0 && rect(item).right <= innerWidth + 1) && host.querySelector<HTMLElement>('.change-form')!.scrollWidth <= host.querySelector<HTMLElement>('.change-form')!.clientWidth + 1, 'Analyze controls, translated focus wards and navigation fit the viewport');
    const measure = document.createElement('canvas').getContext('2d')!;
    assert([...host.querySelectorAll<HTMLSelectElement>('.range-options select')].every(item => { const style = getComputedStyle(item); measure.font = style.font; return measure.measureText(item.selectedOptions[0].textContent!).width <= item.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight) - 16; }), 'Range selectors display their translated selections without clipping');
    button(t('common.settings')).click(); await waitFor(() => host.querySelector('dialog[open] .codex-model input'));
    const dialog = host.querySelector('dialog')!, check = host.querySelector<HTMLButtonElement>('.codex-controls button')!, model = host.querySelector<HTMLInputElement>('.codex-model input')!;
    const label = host.querySelector('.codex-model > span')!, select = host.querySelector<HTMLSelectElement>('.provider-field select')!;
    assert(rect(check).right <= rect(model).left || rect(check).bottom <= rect(label).top, 'Model label/input and sign-in button never overlap');
    if (innerWidth > 480) {
      assert(rect(model).left >= rect(check).right + 12 && Math.abs(rect(model).bottom - rect(check).bottom) < 1, 'Desktop Codex model input sits beside and aligns with sign-in');
      assert(rect(select).width < rect(dialog).width - 70, 'Provider dropdown is compact inside the dialog');
    } else {
      assert(rect(label).top >= rect(check).bottom && rect(model).right <= rect(dialog).right - 16, 'Narrow Codex controls wrap without overflow');
    }
    assert(parseFloat(getComputedStyle(host.querySelector('.codex-auth')!).fontSize) < parseFloat(getComputedStyle(host.querySelector('.dialog-intro')!).fontSize), 'Codex authentication copy uses secondary typography');
    assert(dialog.scrollWidth <= dialog.clientWidth + 1 && rect(host.querySelector('.language-field select')!).right <= rect(dialog).right - 16, 'Language selector and translated Settings content fit without horizontal scrolling');
    check.click(); await waitFor(() => checked === 1 && host.querySelector('dialog [role=status]')?.textContent?.includes(t('error.native.ready_using_your_existing_chatgpt_sign_in_codex_plan_limits_apply')));
    assert(host.querySelector('[role=status]')?.textContent?.includes(t('error.native.ready_using_your_existing_chatgpt_sign_in_codex_plan_limits_apply')), 'Sign-in status still appears after checking');
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(model, 'fixture-model'); model.dispatchEvent(new Event('input', { bubbles: true })); await delay();
    button(t('settings.save')).click(); await waitFor(() => !host.querySelector('dialog[open]'));
    assert(provider.codexModel === 'fixture-model', 'Model editing and provider saving remain functional');
    // Mobile collapses the saved list; activate its existing handler synthetically.
    host.querySelector<HTMLButtonElement>('.saved-list button')!.click();
    await waitFor(() => host.querySelector('.hint-card'));
    assert(host.querySelector('.topbar strong')?.textContent === t('nav.guidance') && host.querySelector('h1')?.textContent === t('nav.guidance'), 'Test guidance breadcrumb and heading match its navigation label');
    const overview = host.querySelector<HTMLDetailsElement>('.overview-summary')!;
    const period = host.querySelector('.change-period')!;
    await waitFor(() => period.querySelectorAll('time').length === 2);
    assert(period.querySelector('time')?.textContent === dateTime(commitDates[1], { year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }) && period.querySelectorAll('time')[1].textContent === dateTime(commitDates[0], { year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }), 'Change period uses the earliest and latest included Git commit dates, excluding the base boundary');
    assert(parseFloat(getComputedStyle(period).fontSize) > parseFloat(getComputedStyle(host.querySelector('.analysis-date')!).fontSize) && parseFloat(getComputedStyle(period).fontSize) > parseFloat(getComputedStyle(host.querySelector('.explore-revisions')!).fontSize), 'Change period is visually primary to revisions and the saved timestamp');
    assert(!overview.open && overview.querySelector('.explore-summary')?.textContent === report.analysis.summary && host.querySelector('.coverage-warning')?.textContent === t('app.coverage_limit'), 'Compact overview preserves the original summary and keeps coverage limitations visible');
    overview.querySelector('summary')!.click(); await delay();
    assert(overview.querySelectorAll('summary > .disclosure-icon').length === 1 && !getComputedStyle(overview.querySelector('summary')!, '::after').content.includes('+'), 'Overview uses the shared triangle without an extra plus/minus indicator');
    assert(overview.open && getComputedStyle(overview.querySelector('.explore-summary')!).display === 'block', 'Long analysis summaries expand without truncating the original text');
    overview.querySelector('summary')!.click(); await delay();
    const card = host.querySelector('.hint-card')!, heading = card.querySelector('.hint-heading')!, band = card.querySelector('.hint-note-band')!, note = card.querySelector<HTMLDetailsElement>('.note-details')!, flow = card.querySelector<HTMLButtonElement>('.related-flow')!;
    const disclosure = card.querySelector<HTMLDetailsElement>('.hint-disclosure')!;
    const secondCard = host.querySelectorAll<HTMLElement>('.hint-card')[1], secondDisclosure = secondCard.querySelector<HTMLDetailsElement>('.hint-disclosure')!;
    assert(!disclosure.open && !secondDisclosure.open && card.querySelector('.hint-preview')!.checkVisibility() && !card.querySelector('.hint-action')!.checkVisibility(), 'Checks default to collapsed previews with the complete instructions hidden');
    const cardIcon = heading.querySelector('.disclosure-icon')!;
    assert(rect(cardIcon).width === 12 && rect(cardIcon).height === 12 && Math.abs(rect(cardIcon).top + 6 - rect(heading.querySelector('h3')!).top - rect(heading.querySelector('h3')!).height / 2) < 1, 'Collapsed card triangle is centered on the title row');
    assert(card.querySelector('.hint-number')?.textContent === '01' && secondCard.querySelector('.hint-number')?.textContent === '02', 'Check numbering preserves the generated ordering');
    assert(card.querySelector('.hint-status')?.textContent?.includes(t('card.not_checked')), 'Collapsed cards expose the persisted result');
    assert(host.querySelector('.analysis-date')?.textContent === t('app.analysis_saved', { date: dateTime(report.createdAt, { year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }) }), 'Header identifies the saved analysis date separately from Git dates');
    assert(!host.querySelector('.breadcrumb-analysis')?.textContent?.includes(report.analysis.summary) && !host.querySelector('.selected-analysis > p')?.textContent?.includes(report.analysis.summary), 'Navigation uses concise analysis identifiers without repeating generated summaries');
    if (innerWidth > 720) assert(rect(host.querySelector('.review-progress')!).left > rect(host.querySelector('.analysis-title')!).left && Math.abs(rect(host.querySelector('.review-progress')!).top - rect(host.querySelector('.explore-heading')!).top) < 2, 'Desktop review progress remains to the right of analysis context');
    (heading as HTMLElement).focus();
    assert(document.activeElement === heading && getComputedStyle(heading).outlineStyle !== 'none', 'Native card disclosure is keyboard focusable with a visible focus outline');
    (heading as HTMLElement).click(); secondCard.querySelector<HTMLElement>('.hint-heading')!.click(); await delay();
    assert(disclosure.open && secondDisclosure.open, 'Multiple checks can stay expanded independently');
    cardIcon.getAnimations().forEach(animation => animation.finish());
    const rotation = new DOMMatrix(getComputedStyle(cardIcon).transform);
    assert(Math.abs(rotation.a) < .001 && Math.abs(rotation.b - 1) < .001 && Math.abs(rotation.d) < .001 && Math.abs(rect(cardIcon).top + 6 - rect(heading.querySelector('h3')!).top - rect(heading.querySelector('h3')!).height / 2) < 1, 'Expanded card triangle rotates ninety degrees and retains its title-row center');
    assert(secondCard.querySelector('.hint-action')?.textContent === report.analysis.hints[1].action && secondCard.scrollWidth <= secondCard.clientWidth + 1, 'Long titles and multiline instructions remain complete without horizontal overflow');
    secondCard.querySelector<HTMLElement>('.hint-heading')!.click(); await delay();
    assert(disclosure.open && !secondDisclosure.open, 'Closing one check leaves the other check expanded');
    assert(heading.querySelector('h3')?.textContent === report.analysis.hints[0].title && heading.querySelector('.hint-focus')?.textContent === t('focus.functional'), 'Title and testing category share the card header band');
    assert(getComputedStyle(heading).backgroundColor === getComputedStyle(band).backgroundColor && getComputedStyle(heading).backgroundColor !== getComputedStyle(card).backgroundColor, 'Header and note footer share a subtle highlight distinct from the body');
    assert(rect(heading.querySelector('.hint-focus')!).right <= rect(card).right && rect(heading.querySelector('h3')!).right <= rect(card).right, 'Testing category and title fit within the card header');
    const insight = card.querySelector<HTMLDetailsElement>('.hint-reason')!;
    assert(insight.querySelector('summary')?.textContent === t('card.insight') && !insight.open, 'Analysis insight is initially collapsed');
    insight.querySelector('summary')!.click(); await delay();
    assert(insight.open && insight.querySelector('p')?.textContent === report.analysis.hints[0].why && card.querySelector('.hint-action')?.textContent === report.analysis.hints[0].action, 'Expanded insight and main testing instructions retain generated content');
    const status = card.querySelector<HTMLSelectElement>('.status-label select')!;
    if (card.clientWidth > 460) assert(rect(status).left > rect(card.querySelector('.hint-action')!).right, 'Desktop result selector sits beside the full instructions');
    assert(Math.abs(rect(status).right - rect(card).right + 19) < 4, 'Result dropdown remains aligned to the right card gutter');
    assert(band.contains(flow) && rect(note.querySelector('summary')!).right + 8 <= rect(flow).left && Math.abs(rect(flow).right - rect(status).right) < 2, 'Note disclosure and related-flow action share opposite sides of the footer without overlap');
    assert(note.querySelector('summary')?.textContent === t('card.add_note') && !note.open, 'Add a note remains a collapsed left-hand disclosure');
    note.querySelector('summary')!.click(); await delay();
    const textarea = note.querySelector('textarea')!;
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!.call(textarea, 'Result appears once.\nRetain this note.'); textarea.dispatchEvent(new Event('input', { bubbles: true })); await delay();
    assert(note.querySelector('summary')?.textContent === t('card.unsaved') && rect(textarea).right <= rect(card).right, 'Expanded notes use the full card width and show unsaved changes');
    (heading as HTMLElement).click(); await delay();
    assert(!disclosure.open && card.querySelector('.hint-draft')?.textContent === t('card.unsaved'), 'Collapsing a draft retains a visible unsaved-note indicator');
    (heading as HTMLElement).click(); await delay();
    assert(note.open && textarea.value === 'Result appears once.\nRetain this note.', 'Reopening a card preserves the note editor and unsaved text');
    note.querySelector('form')!.requestSubmit(); await waitFor(() => savedChecks[0]?.note === textarea.value && note.querySelector('button')?.disabled === true);
    assert(note.querySelector('summary')?.textContent === t('card.note'), 'Saving a note retains its content and updates the disclosure');
    for (const state of ['checked', 'skipped', 'unchecked', 'issue']) {
      status.value = state; status.dispatchEvent(new Event('change', { bubbles: true }));
      await waitFor(() => card.classList.contains(`status-${state}`));
      assert(savedChecks[0]?.status === state && savedChecks[0]?.note === textarea.value, `${state} review state preserves the saved note`);
      assert(disclosure.open && note.open && host.querySelector<HTMLProgressElement>('.review-progress progress')?.value === (state === 'unchecked' ? 0 : 1), `${state} selection preserves disclosure state and updates progress`);
    }
    (heading as HTMLElement).click(); await delay();
    assert(!disclosure.open && card.querySelector('.hint-status')?.textContent?.includes(t('card.issue')), 'Changed result stays visible after collapsing the card');
    (heading as HTMLElement).click(); await delay();
    rejectSave = true; status.value = 'checked'; status.dispatchEvent(new Event('change', { bubbles: true }));
    await waitFor(() => card.querySelector('[role=alert]'));
    (heading as HTMLElement).click(); await delay();
    assert(card.querySelector('[role=alert]')!.checkVisibility() && card.querySelector('.hint-status')?.textContent?.includes(t('card.issue')) && savedChecks[0]?.status === 'issue', 'Failed saves keep the persisted result and show an error even after collapsing');
    rejectSave = false; (heading as HTMLElement).click(); await delay();
    const contributor = card.querySelector<HTMLDetailsElement>('.related-contributors')!; contributor.querySelector('summary')!.click(); await delay();
    assert(contributor.open && contributor.textContent?.includes('Fixture contributor') && contributor.textContent?.includes('Update repeated submissions'), 'Contributor details remain expandable in the card body');
    assert(card.scrollWidth <= card.clientWidth + 1 && rect(card.querySelector('h3')!).right <= rect(card).right, 'Card header, body and controls fit the available width');
    note.querySelector('summary')!.click(); flow.click(); await waitFor(() => host.querySelector('.map-panel svg'));
    assert(!note.open && host.querySelector('.map-node.highlighted'), 'Related flow navigates to the feature map and highlights the check without toggling notes');
    assert(host.querySelector('.topbar strong')?.textContent === t('nav.map'), 'Feature map breadcrumb matches its navigation label');
    const panel = host.querySelector('.map-panel')!, svg = panel.querySelector<SVGSVGElement>('svg')!;
    assert(host.querySelectorAll('.map-content h1').length === 1 && host.querySelector('.map-title')?.textContent === t('nav.map') && !host.querySelector('.result-heading, .page-footer'), 'Map opens with one functional heading and no marketing header/footer');
    assert(rect(svg).top - rect(panel.querySelector('.section-heading')!).bottom <= 16 && panel.compareDocumentPosition(host.querySelector('.change-assessment')!) & Node.DOCUMENT_POSITION_FOLLOWING, 'Diagram precedes assessment information without an explanatory block');
    function insideViewBox(element: SVGGraphicsElement, container: SVGSVGElement) {
      const box = element.getBBox(), view = container.viewBox.baseVal;
      return box.x >= 0 && box.y >= 0 && box.x + box.width <= view.width && box.y + box.height <= view.height;
    }
    assert([...svg.querySelectorAll<SVGGraphicsElement>('.map-node, .map-edge')].every(item => insideViewBox(item, svg)), 'Map nodes and forward/reverse relationships fit the content bounds');
    const node = svg.querySelector<SVGGElement>('.map-node')!;
    node.dispatchEvent(new MouseEvent('click', { bubbles: true })); await delay();
    assert(node.getAttribute('aria-pressed') === 'true' && host.querySelector('.map-detail')?.textContent?.includes(features[0].description) && svg.querySelector('.map-edge.active'), 'Map selection reveals details and highlights relationships');
    node.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); await delay();
    assert(node.getAttribute('aria-pressed') === 'false', 'Map keyboard selection can be toggled');
    const flowList = panel.querySelector<HTMLDetailsElement>('details')!; flowList.querySelector('summary')!.click();
    assert(flowList.querySelector('summary > .disclosure-icon path')?.getAttribute('d') === cardIcon.querySelector('path')?.getAttribute('d'), 'Feature Map and check cards share the same disclosure triangle');
    assert(flowList.open && flowList.querySelectorAll('li').length === map.relationships.length, 'Flow list retains all functional relationships');
    let exported: Blob | undefined, filename = '';
    const createUrl = URL.createObjectURL, clickAnchor = HTMLAnchorElement.prototype.click;
    URL.createObjectURL = value => { exported = value as Blob; return 'blob:synthetic-map'; };
    HTMLAnchorElement.prototype.click = function () { filename = this.download; };
    try { button(t('map.export')).click(); } finally { URL.createObjectURL = createUrl; HTMLAnchorElement.prototype.click = clickAnchor; }
    assert(filename === 'wardlight-functional-map.mmd' && (await exported!.text()).includes('feature_4 -->|"restarts"| feature_0'), 'Mermaid export keeps the graph and download filename');
    const auxiliary = document.createElement('div'); host.append(auxiliary); const smallRoot = createRoot(auxiliary);
    try {
      for (const count of [1, 2, 12]) {
        const smallMap = { features: Array.from({ length: count }, (_, index) => ({ ...features[0], id: `small_${index}` })), relationships: [] };
        smallRoot.render(<FunctionalMap map={smallMap} highlighted={['small_0']} />); await delay();
        const smallSvg = auxiliary.querySelector<SVGSVGElement>('svg')!;
        assert([...smallSvg.querySelectorAll<SVGGraphicsElement>('.map-node')].every(item => insideViewBox(item, smallSvg)) && smallSvg.querySelector('.highlighted'), `${count}-feature map preserves bounds and check highlighting`);
        if (count === 1) assert(rect(smallSvg).width < 350 && rect(smallSvg).height < 150, 'Single-feature diagram does not reserve a full multi-column canvas');
      }
    } finally { smallRoot.unmount(); auxiliary.remove(); }
    assert(document.documentElement.scrollWidth <= innerWidth + 1, 'Narrow map scroll is contained without overflowing the page');
    button(t('nav.guidance')).click(); await waitFor(() => host.querySelector('.hint-card'));
    assert(host.querySelector<HTMLSelectElement>('.status-label select')?.value === 'issue' && host.querySelector('.note-details summary')?.textContent === t('card.note'), 'Returning to Test guidance preserves review status and notes');
    const preview = new URLSearchParams(location.search).get('preview') ?? '';
    if (!preview.startsWith('guidance')) { button(t('nav.map')).click(); await waitFor(() => host.querySelector('.map-panel svg')); }
    if (preview === 'guidance-expanded') {
      host.querySelector<HTMLElement>('.hint-heading')!.click(); await delay();
      if (innerWidth <= 720) host.querySelector('main')!.scrollTop += rect(host.querySelector('.hint-card')!).top - rect(host.querySelector('main')!).top - 12;
    }
    if (new URLSearchParams(location.search).get('preview') === 'settings') { button(t('common.settings')).click(); await waitFor(() => host.querySelector('dialog[open] .codex-model input')); }
    if (new URLSearchParams(location.search).get('preview') === 'analyze') { button(t('nav.new_analysis')).click(); await waitFor(() => host.querySelector('.change-form')); }
    keepPreview = new URLSearchParams(location.search).has('preview');
  } finally {
    Object.assign(transport, original);
    if (!keepPreview) { root.unmount(); host.remove(); previous.hidden = false; }
  }
}
