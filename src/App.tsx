import { AnalysisMetadata } from './components/AnalysisMetadata';
import { DisclosureSummary } from './components/Disclosure';
import { t, useI18n, dateTime, number, getLanguage, setLanguage, type MessageKey } from './i18n';
import { useEffect, useRef, useState } from 'react';
import { Dialog } from './components/Dialog';
import { Settings } from './components/Settings';
import { FunctionalMap } from './components/FunctionalMap';
import { HintCard } from './components/HintCard';
import { ChangeAssessment } from './components/ChangeAssessment';
import { EnvironmentChanges } from './components/EnvironmentChanges';
import { ChangeRangePicker, initialRange, type ChangeRangeInput } from './components/ChangeRangePicker';
import { ProjectSelector } from './components/ProjectSelector';
import { errorMessage, transport } from './transport';
import { focuses, type Bootstrap, type Check, type CommitRange, type Focus, type Prepared, type Project, type Report, type Selection, type Session, type Workspace, type WorkspaceView } from './types';

const defaultProvider = { kind: 'codex_cli' as const, codexPath: '', codexModel: '', endpoint: 'https://api.openai.com/v1/chat/completions', model: '', maxOutputTokens: 3000 };
const emptyWorkspace: Workspace = { currentProject: null, recentProjects: [], project: null, reports: [], repositoryError: null };
const short = (revision: string) => /^0{40}$/.test(revision) ? t('common.start') : revision.slice(0, 8);
const date = (timestamp: number) => dateTime(timestamp, { month: 'short', day: 'numeric' });
const concise = (text: string, limit: number) => {
  const line = text.trim().split(/\r?\n/)[0];
  return line.length > limit ? `${line.slice(0, limit).replace(/\s+\S*$/, '').trimEnd()}…` : line;
};
const analysisTitle = (report: Report) => concise(report.selection.description.trim() || report.analysis.summary, 140);
const analysisLabel = (report: Report) => report.selection.description.trim() ? concise(report.selection.description, 52) : t('app.analysis_label', { revision: short(report.selection.head) });

export function App() {
  useI18n();
  const [data, setData] = useState<Bootstrap>({ provider: defaultProvider, hasKey: false, credentialError: null, workspace: emptyWorkspace });
  const workspace = data.workspace;
  const currentProject = workspace.currentProject;
  const project = workspace.project?.id === currentProject?.id ? workspace.project : null;
  const reports = workspace.reports.filter(item => item.projectId === currentProject?.id);
  const report = reports.find(item => item.id === currentProject?.selectedAnalysisId) ?? null;
  const page = currentProject?.view ?? 'new_analysis';
  const [change, setChange] = useState<ChangeRangeInput>(initialRange);
  const [range, setRange] = useState<CommitRange | null>(null);
  const [focus, setFocus] = useState<Focus[]>(['functional']);
  const [description, setDescription] = useState('');
  const [session, setSession] = useState<Session | null>(null);
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const [preview, setPreview] = useState<Prepared | null>(null);
  const [consent, setConsent] = useState(false);
  const [settings, setSettings] = useState(false);
  const [busy, setBusy] = useState<MessageKey | ''>('');
  const [error, setError] = useState<unknown>(null);
  const [highlighted, setHighlighted] = useState<string[]>([]);
  const [sessionLoading, setSessionLoading] = useState(false);
  const [navigationPending, setNavigationPending] = useState(false);
  const transition = useRef(false);
  const reportGeneration = useRef(0);
  const mainRef = useRef<HTMLElement>(null);
  const [initializing, setInitializing] = useState(true);

  async function refresh() {
    const next = await transport.bootstrap(); setData(next); setLanguage(next.language ?? getLanguage());
    if (next.workspace.currentProject?.id !== currentProject?.id || next.workspace.currentProject?.selectedAnalysisId !== currentProject?.selectedAnalysisId) await installWorkspace(next.workspace);
    if (next.credentialError) setError(next.credentialError);
  }
  useEffect(() => {
    let disposed = false;
    void (async () => {
      try {
        const value = await transport.bootstrap();
        if (disposed) return;
        setData(value); setLanguage(value.language ?? getLanguage());
        await installWorkspace(value.workspace);
        if (!disposed && value.credentialError) setError(value.credentialError);
      } catch (error) { if (!disposed) setError(error); }
      finally { if (!disposed) setInitializing(false); }
    })();
    return () => { disposed = true; reportGeneration.current++; };
  }, []);
  useEffect(() => { mainRef.current?.scrollTo({ top: 0 }); }, [page, report?.id]);

  function resetForm(repository: Project | null) {
    setChange({ ...initialRange, base: repository?.commits[1]?.value ?? repository?.head ?? '', head: repository?.head ?? '' });
    setRange(null); setDescription(''); setFocus(['functional']); setPreview(null); setConsent(false);
  }
  async function loadNotes(next: Report, generation: number) {
    setSessionLoading(true);
    try { const saved = await transport.loadSession(next.id); if (generation === reportGeneration.current) setSession(saved); }
    catch (error) { if (generation === reportGeneration.current) setError(error); }
    finally { if (generation === reportGeneration.current) setSessionLoading(false); }
  }
  async function installWorkspace(next: Workspace) {
    const generation = ++reportGeneration.current;
    setData(current => ({ ...current, workspace: next })); setSession(null); setDrafts({}); setHighlighted([]); setSessionLoading(false);
    resetForm(next.project);
    const selected = next.reports.find(item => item.id === next.currentProject?.selectedAnalysisId && item.projectId === next.currentProject.id);
    if (selected) await loadNotes(selected, generation);
  }
  async function navigate(view: WorkspaceView, next: Report | null = report) {
    if (!currentProject || transition.current || (next && next.projectId !== currentProject.id)) return;
    transition.current = true; setNavigationPending(true); setError(''); setPreview(null); setConsent(false);
    const changed = next?.id !== report?.id;
    const generation = changed ? ++reportGeneration.current : reportGeneration.current;
    if (changed) { setSession(null); setHighlighted([]); }
    setData(current => {
      if (current.workspace.currentProject?.id !== currentProject.id) return current;
      const selected = { ...current.workspace.currentProject, selectedAnalysisId: next?.id ?? null, view };
      return { ...current, workspace: { ...current.workspace, currentProject: selected, recentProjects: current.workspace.recentProjects.map(item => item.id === selected.id ? selected : item) } };
    });
    try {
      await transport.selectAnalysis(currentProject.id, next?.id ?? null, view);
      if (next && (changed || !session)) await loadNotes(next, generation);
    } catch (error) { if (generation === reportGeneration.current) setError(error); }
    finally { transition.current = false; setNavigationPending(false); }
  }
  async function chooseProject(projectId?: string) {
    if (transition.current) return;
    transition.current = true;
    setBusy('app.busy_opening'); setError('');
    try {
      if (projectId) {
        reportGeneration.current++; setSession(null); setDrafts({}); setHighlighted([]); setPreview(null); setRange(null);
        setData(current => ({ ...current, workspace: { ...emptyWorkspace, recentProjects: current.workspace.recentProjects, currentProject: current.workspace.recentProjects.find(item => item.id === projectId) ?? null } }));
      }
      const next = projectId ? await transport.selectProject(projectId) : await transport.chooseProject();
      if (next) await installWorkspace(next);
    } catch (error) { setError(error); }
    finally { setBusy(''); transition.current = false; }
  }
  function changeRange(next: ChangeRangeInput) {
    if (next.kind !== change.kind || next.base !== change.base || next.head !== change.head || next.sinceDate !== change.sinceDate) { setRange(null); next = { ...next, commit: '' }; }
    setChange(next);
  }
  async function resolveRange() {
    if (!project) throw new Error(t('app.error_project'));
    const since = change.kind === 'last_seven_days' ? Math.floor(Date.now() / 1000) - 7 * 86400 : change.kind === 'since_date' ? Math.floor(new Date(`${change.sinceDate}T00:00:00`).getTime() / 1000) : null;
    if (since !== null && !Number.isFinite(since)) throw new Error(t('app.error_date'));
    setRange(null);
    const next = await transport.listRange({ projectId: project.id, base: change.base, head: change.head, since });
    setRange(next);
    if (change.commit && !next.commits.some(item => item.id === change.commit)) setChange(current => ({ ...current, commit: '' }));
    return next;
  }
  async function browseRange() {
    setBusy('app.busy_range'); setError('');
    try { await resolveRange(); } catch (error) { setError(error); }
    finally { setBusy(''); }
  }
  async function prepare(additional = false) {
    if (!project) return;
    if (data.provider.kind !== 'codex_cli' && !data.provider.model) { setSettings(true); return; }
    setBusy('app.busy_prepare'); setError('');
    try {
      let selection: Selection;
      if (additional && report) { selection = { ...report.selection, additional: true, originalReportId: report.id }; }
      else {
        let comparison = { base: change.base, head: change.head, mode: change.mode };
        if (change.kind !== 'revisions' || change.mode === 'commits' || change.commit) {
          const selectedRange = await resolveRange();
          comparison = { base: selectedRange.base, head: selectedRange.head, mode: change.mode };
          if (change.commit) {
            const commit = selectedRange.commits.find(item => item.id === change.commit);
            if (!commit) throw new Error(t('app.error_commit'));
            comparison = { base: commit.parent, head: commit.id, mode: 'cumulative' };
          }
        }
        selection = { projectId: project.id, ...comparison, focus, description, additional: false };
      }
      const next = await transport.prepare(selection);
      if (next.cached) {
        const cached = next.cached;
        setData(current => ({ ...current, workspace: { ...current.workspace, reports: [cached, ...current.workspace.reports.filter(item => item.id !== cached.id)].slice(0, 100) } }));
        await navigate('guidance', cached);
      }
      else if (next.summary.changedFiles === 0) { setError(t('app.error_no_changes')); }
      else if (next.summary.includedFiles === 0) { setError({ key: 'app.all_excluded', values: { count: next.summary.changedFiles } }); }
      else { setPreview(next); setConsent(false); }
    } catch (error) { setError(error); }
    finally { setBusy(''); }
  }
  async function analyze() {
    if (!preview) return;
    setBusy('app.finding_checks'); setError('');
    try {
      const result = await transport.analyze(preview.id, consent);
      setPreview(null); setData(current => ({ ...current, workspace: { ...current.workspace, reports: [result, ...current.workspace.reports.filter(item => item.id !== result.id)].slice(0, 100) } }));
      await navigate('guidance', result);
    } catch (error) { setError(error); setPreview(null); }
    finally { setBusy(''); }
  }
  async function saveCheck(check: Check) {
    if (!report) return;
    const reportId = report.id;
    const generation = reportGeneration.current;
    await transport.saveCheck(reportId, check);
    // Merge only this check so overlapping card saves cannot overwrite newer UI state.
    if (reportGeneration.current === generation) setSession(current => current ? { checks: [...current.checks.filter(item => item.hintId !== check.hintId), check] } : current);
  }
  function clearReports() {
    reportGeneration.current++; setSession(null); setDrafts({}); setHighlighted([]); resetForm(project);
    setData(current => ({ ...current, workspace: { ...current.workspace, reports: [], currentProject: current.workspace.currentProject ? { ...current.workspace.currentProject, selectedAnalysisId: null, view: 'new_analysis' } : null, recentProjects: current.workspace.recentProjects.map(item => ({ ...item, selectedAnalysisId: null, view: 'new_analysis' })) } }));
  }
  const working = Boolean(busy) || initializing || navigationPending || sessionLoading;
  const providerReady = data.provider.kind === 'codex_cli' || Boolean(data.provider.model);
  const providerLabel = data.provider.kind === 'codex_cli' ? t('app.codex_label') : data.provider.kind === 'lm_studio' ? `LM Studio · ${data.provider.model || t('common.choose_model')}` : data.provider.model || t('common.connect_api');
  const checked = report?.analysis.hints.filter(hint => session?.checks.some(check => check.hintId === hint.id && check.status !== 'unchecked')).length ?? 0;
  const summaryInTitle = report ? report.analysis.summary.trim() === analysisTitle(report) : false;

  return <div className={`app-shell${page === 'guidance' ? ' explore-shell' : page === 'new_analysis' ? ' changes-shell' : ''}`}>
    <a className="skip-link" href="#main">{t('app.skip')}</a>
    <aside className="sidebar">
      <div className="brand"><span className="brand-mark" aria-hidden="true">◈</span><span>Wardlight</span></div>
      <ProjectSelector current={currentProject} projects={workspace.recentProjects} disabled={working} onSelect={id => void chooseProject(id)} onOpen={() => void chooseProject()} />
      <nav className="new-analysis-nav" aria-label={t('nav.workspace')}><button className={page === 'new_analysis' && currentProject ? 'active' : ''} aria-current={page === 'new_analysis' && currentProject ? 'page' : undefined} onClick={() => void navigate('new_analysis')} disabled={working || !currentProject}><span aria-hidden="true">+</span>{t('nav.new_analysis')}</button></nav>
      {report && <div className="selected-analysis">
        <div className="nav-label">{t('app.selected_analysis')}</div><p title={report.selection.description || report.analysis.summary}>{analysisLabel(report)}</p>
        <nav aria-label={t('app.selected_analysis')}><button className={page === 'guidance' ? 'active' : ''} aria-current={page === 'guidance' ? 'page' : undefined} onClick={() => void navigate('guidance')} disabled={working}><span aria-hidden="true">◇</span>{t('nav.guidance')}</button><button className={page === 'map' ? 'active' : ''} aria-current={page === 'map' ? 'page' : undefined} onClick={() => { setHighlighted([]); void navigate('map'); }} disabled={working}><span aria-hidden="true">⌘</span>{t('nav.map')}</button></nav>
      </div>}
      {currentProject && <><div className="saved-heading"><span className="nav-label">{t('app.saved_analyses')}</span><span>{reports.length || ''}</span></div>
      <div className="saved-list">{reports.length ? reports.map(item => <button key={item.id} disabled={working} className={report?.id === item.id ? 'selected' : ''} aria-current={report?.id === item.id ? 'true' : undefined} onClick={() => void navigate('guidance', item)}><strong title={item.selection.description || item.analysis.summary}>{analysisLabel(item)}{item.selection.additional ? t('app.more_ideas_suffix') : ''}</strong><small className="saved-date">{date(item.createdAt)}</small><span>{short(item.selection.base)} → {short(item.selection.head)}</span></button>) : <p>{t('app.saved_empty')}</p>}</div></>}
      <div className="sidebar-bottom"><button className="settings-button" disabled={working} onClick={() => setSettings(true)}><span aria-hidden="true">⚙</span>{t('common.settings')}</button></div>
    </aside>
    <main ref={mainRef} id="main" tabIndex={-1}>
      <header className="topbar"><div><span>{currentProject?.name ?? t('app.workspace')}</span>{currentProject && <><span className="breadcrumb-separator">/</span>{page !== 'new_analysis' && report && <><span className="breadcrumb-analysis" title={report.selection.description || report.analysis.summary}>{date(report.createdAt)}</span><span className="breadcrumb-separator">/</span></>}<strong>{page === 'new_analysis' ? t('nav.new_analysis') : page === 'guidance' ? t('nav.guidance') : t('nav.map')}</strong></>}</div><span className="private-label"><span aria-hidden="true">◉</span> {t('app.readonly')}</span></header>
      <div className={`content${page === 'guidance' ? ' explore-content' : page === 'new_analysis' ? ' changes-content' : ' map-content'}`}>
        {Boolean(error) && <div className="error-banner" role="alert"><span>{errorMessage(error)}</span><button className="icon-button" aria-label={t('app.dismiss')} onClick={() => setError('')}>×</button></div>}
        {busy && !preview && <div className="progress-banner" role="status"><span className="spinner" />{busy ? t(busy) : ''}…</div>}
        {workspace.repositoryError && <div className="repository-notice" role="status"><div><strong>{t('project.unavailable')}</strong><p>{errorMessage(workspace.repositoryError)}</p></div><button className="secondary compact" disabled={working} onClick={() => void chooseProject(currentProject?.id)}>{t('project.retry')}</button></div>}
        {!currentProject && !initializing && <section className="empty-workspace"><h1>{t('project.choose')}</h1><p>{t('project.empty')}</p><button className="primary" disabled={working} onClick={() => void chooseProject()}>{t('project.open_another')}</button></section>}
        {currentProject && page === 'new_analysis' && <>
          <header className="changes-heading"><h1>{t('nav.new_analysis')}</h1></header>
          {!project ? !busy && <p className="empty-small">{t('project.repository_needed')}</p> : <div className="change-form">
            <section className="panel"><h2>{t('app.compare')}</h2>
              <fieldset disabled={working} className="plain-fieldset">
                <ChangeRangePicker project={project} value={change} range={range} disabled={working} onChange={changeRange} onBrowse={() => void browseRange()} />
                <details className="change-detail"><DisclosureSummary>{t('app.change_context')} <span className="muted">{t('common.optional')}</span></DisclosureSummary><label className="field"><span className="sr-only">{t('app.change_description')}</span><textarea value={description} onChange={event => setDescription(event.target.value)} maxLength={2500} rows={3} placeholder={t('app.description_placeholder')} /></label></details>
              </fieldset>
            </section>
            <section className="panel"><h2>{t('app.focus')}</h2><fieldset disabled={working} className="focus-grid plain-fieldset"><legend className="sr-only">{t('app.testing_focus')}</legend>{focuses.map(item => <label key={item.id} className={`focus-option ${focus.includes(item.id) ? 'selected' : ''}`}><input type="checkbox" checked={focus.includes(item.id)} onChange={event => setFocus(current => event.target.checked ? [...current, item.id] : current.filter(id => id !== item.id))} /><span><strong>{t(item.label)}</strong><small>{t(item.detail)}</small></span></label>)}</fieldset></section>
            <div className="prepare-footer"><div><strong>{providerLabel}</strong><p>{providerReady ? t('app.review_context') : t('app.approved_endpoint')}</p></div><button className="primary" disabled={working || !change.head.trim() || (change.kind === 'revisions' && !change.base.trim()) || (change.kind === 'since_date' && !change.sinceDate) || !focus.length} onClick={() => void prepare()}>{providerReady ? t('app.review_analyze') : t('app.setup_provider')}<span aria-hidden="true">→</span></button></div>
          </div>}
        </>}
        {currentProject && page !== 'new_analysis' && !report && !busy && <section className="empty-workspace"><h1>{t('app.no_analysis')}</h1><p>{t('app.choose_analysis')}</p><button className="primary" disabled={working} onClick={() => void navigate('new_analysis')}>{t('nav.new_analysis')}</button></section>}
        {page !== 'new_analysis' && report && <>
          {page === 'guidance' ? <header className="explore-header">
            <div className="explore-heading"><div><h1>{t('nav.guidance')}</h1><h2 className="analysis-title" title={report.selection.description || report.analysis.summary}>{analysisTitle(report)}</h2><AnalysisMetadata report={report} repositoryAvailable={project?.id === report.projectId} /></div>
              <div className="review-progress" role="status">{sessionLoading ? <span>{t('app.loading_results')}</span> : <><span>{t('app.reviewed', { done: number(checked), count: number(report.analysis.hints.length) })}</span>{report.analysis.hints.length > 0 && <progress value={checked} max={report.analysis.hints.length} aria-label={t('app.checks_reviewed')} />}</>}</div>
            </div>
          </header> : null}
          {page === 'guidance' && (!summaryInTitle || report.analysis.assessment || report.changes.truncated) && <section className="analysis-overview" aria-label={t('app.overview')}>
            {!summaryInTitle && <details className="overview-summary"><DisclosureSummary><span className="explore-summary">{report.analysis.summary}</span><span className="overview-affordance">{t('app.overview')}</span></DisclosureSummary></details>}
            {report.analysis.assessment && <ChangeAssessment assessment={report.analysis.assessment} commits={report.changes.commits ?? []} compact />}
            {report.changes.truncated && <p className="coverage-warning">{t('app.coverage_limit')}</p>}
          </section>}
          {page === 'guidance' ? <>
            {(report.analysis.hints.length > 0 || !report.analysis.assessment) && <div className="section-heading"><h2>{report.analysis.hints.length ? t('app.suggested') : t('app.no_checks')}</h2>{report.analysis.map.features.length > 0 && <button className="text-button" disabled={working} onClick={() => { setHighlighted([]); void navigate('map'); }}>{t('app.open_map')}</button>}</div>}
            {sessionLoading ? <p className="muted" role="status">{t('app.opening_notes')}</p> : !session ? <button className="secondary compact" disabled={working} onClick={() => void navigate('guidance')}>{t('project.retry_notes')}</button> : <div className="hints-list">{report.analysis.hints.map((hint, index) => {
              const check = session.checks.find(item => item.hintId === hint.id) ?? { hintId: hint.id, status: 'unchecked' as const, note: '' };
              const key = `${report.id}:${hint.id}`;
              return <HintCard key={key} ordinal={index + 1} hint={hint} commits={report.commitDetails ?? []} check={check} draft={drafts[key] ?? check.note} onDraft={note => setDrafts(current => ({ ...current, [key]: note }))} onSave={saveCheck} onShowFlow={() => { setHighlighted(hint.featureIds); void navigate('map'); }} />;
            })}</div>}
            <EnvironmentChanges changes={report.analysis.environmentChanges ?? []} commits={report.changes.commits ?? []} compact />
            {report.analysis.decisions.length > 0 && <details className="analysis-decisions"><DisclosureSummary>{t('app.why_set')}</DisclosureSummary><ul>{report.analysis.decisions.map((decision, index) => <li key={index}>{decision}</li>)}</ul></details>}
            {!report.selection.additional && report.analysis.assessment?.testingScope !== 'none' && project?.id === report.projectId && <div className="more-ideas"><button className="secondary compact" disabled={working} onClick={() => void prepare(true)}>{t('app.more_checks')}</button></div>}
          </> : <>
            <FunctionalMap key={report.id} map={report.analysis.map} highlighted={highlighted} emptyMessage={report.analysis.assessment?.testingScope === 'none' ? report.analysis.assessment.kind === 'uncertain' ? t('app.map_uncertain') : t('app.map_none') : undefined} />
            {report.analysis.assessment && <ChangeAssessment assessment={report.analysis.assessment} commits={report.changes.commits ?? []} compact />}
            <EnvironmentChanges changes={report.analysis.environmentChanges ?? []} commits={report.changes.commits ?? []} compact />
          </>}
          <details className="analysis-details"><DisclosureSummary>{t('app.details')}</DisclosureSummary><dl><dt>{t('common.saved')}</dt><dd>{date(report.createdAt)}</dd>{page === 'map' && <><dt>{t('app.change')}</dt><dd>{short(report.selection.base)} → {short(report.selection.head)}</dd>{report.selection.additional && <><dt>{t('app.advice')}</dt><dd>{t('app.additional_checks')}</dd></>}</>}<dt>{t('app.focus_short')}</dt><dd>{report.selection.focus.map(id => { const focus = focuses.find(item => item.id === id); return focus ? t(focus.label) : id; }).join(', ')}</dd><dt>{t('app.context')}</dt><dd>{t('app.files_included', { included: number(report.changes.includedFiles), count: number(report.changes.changedFiles) })}{report.changes.truncated ? t('app.size_limit') : ''}</dd><dt>{t('app.review')}</dt><dd>{report.selection.mode === 'commits' ? t('range.each_count', { count: report.changes.commits?.length ?? 0 }) : t('range.combined')}</dd><dt>{t('common.model')}</dt><dd>{report.provider.kind === 'codex_cli' ? report.provider.codexModel || t('settings.codex_default') : report.provider.model}</dd><dt>{t('app.destination')}</dt><dd>{report.provider.kind === 'codex_cli' ? 'Codex CLI → ChatGPT' : report.provider.endpoint}</dd>{report.usage && <><dt>{t('app.usage')}</dt><dd>{t('app.tokens', { input: number(report.usage.inputTokens), output: number(report.usage.outputTokens) })}</dd></>}</dl></details>
        </>}
      </div>
    </main>
    {settings && <Settings provider={data.provider} hasKey={data.hasKey} project={project} onClose={() => setSettings(false)} onSaved={refresh} onCleared={clearReports} />}
    {preview && <Dialog title={busy ? t('app.analyzing') : t('app.review_sending')} wide busy={Boolean(busy)} onClose={() => setPreview(null)}>
      {busy ? <div className="analysis-progress"><span className="spinner large" /><h3>{t('app.finding_checks')}</h3><p>{t('app.looking_change')}</p><button className="secondary" onClick={() => { void transport.cancel().catch(error => setError(error)); }}>{t('app.cancel_analysis')}</button></div> : <>
        <p className="dialog-intro">{t('app.preview_intro')}</p>
        <dl className="preview-facts"><dt>{t('app.destination')}</dt><dd>{preview.endpoint}</dd><dt>{t('common.model')}</dt><dd>{preview.providerKind === 'codex_cli' && preview.model === 'Codex default' ? t('settings.codex_default') : preview.model}</dd><dt>{t('app.change')}</dt><dd>{short(preview.summary.base)} → {short(preview.summary.head)}</dd><dt>{t('app.context')}</dt><dd>{t('app.files_kb', { included: number(preview.summary.includedFiles), count: number(preview.summary.changedFiles), size: number(Math.ceil(preview.contextBytes / 1024)) })}</dd><dt>{t('app.review')}</dt><dd>{preview.summary.commits?.length ? t('range.each_count', { count: preview.summary.commits.length }) : t('range.combined')}</dd><dt>{t('app.request_budget')}</dt><dd>{t('app.input_budget', { count: number(preview.estimatedInputTokens) })}{preview.maxOutputTokens !== null ? t('app.output_budget', { count: number(preview.maxOutputTokens) }) : t('app.plan_limits')}</dd></dl>
        {preview.providerKind === 'codex_cli' && <p className="context-note">{t('app.codex_preview')}</p>}
        {preview.providerKind === 'lm_studio' && <p className="context-note">{t('app.lm_preview')}</p>}
        {(preview.summary.excludedFiles > 0 || preview.summary.truncated) && <p className="context-note">{t('app.excluded', { count: number(preview.summary.excludedFiles) })}{preview.summary.truncated && t('app.context_shortened')}{t('app.smaller_comparison')}</p>}
        <details className="context-preview"><DisclosureSummary>{t('app.inspect_context')}</DisclosureSummary><pre tabIndex={0}>{preview.context}</pre></details>
        <label className="consent checkbox-row"><input type="checkbox" checked={consent} onChange={event => setConsent(event.target.checked)} /><span>{t('app.approve')}</span></label>
        <div className="dialog-actions"><button className="secondary" onClick={() => setPreview(null)}>{t('common.back')}</button><button className="primary" disabled={!consent || preview.summary.includedFiles === 0} onClick={() => void analyze()}>{t('app.analyze_action')}</button></div>
      </>}
    </Dialog>}
  </div>;
}
