import { DisclosureSummary } from './Disclosure';
import { t, useI18n, setLanguage, type Language } from '../i18n';
import { useEffect, useState } from 'react';
import type { CodexStatus, InstructionSettings, Project, ProviderConfig, ProviderKind } from '../types';
import { Dialog } from './Dialog';
import { errorMessage, transport } from '../transport';

export function Settings({ provider, hasKey, project, onClose, onSaved, onCleared }: { provider: ProviderConfig; hasKey: boolean; project: Project | null; onClose(): void; onSaved(): Promise<void>; onCleared(): void }) {
  const language = useI18n();
  const [config, setConfig] = useState(provider);
  const [httpDrafts, setHttpDrafts] = useState({
    open_ai_compatible: { endpoint: provider.kind === 'lm_studio' ? 'https://api.openai.com/v1/chat/completions' : provider.endpoint, model: provider.kind === 'lm_studio' ? '' : provider.model, maxOutputTokens: provider.maxOutputTokens },
    lm_studio: { endpoint: provider.kind === 'lm_studio' ? provider.endpoint : 'http://127.0.0.1:1234/v1/chat/completions', model: provider.kind === 'lm_studio' ? provider.model : '', maxOutputTokens: provider.maxOutputTokens },
  });
  const [secret, setSecret] = useState('');
  const [removeKey, setRemoveKey] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const [confirmClear, setConfirmClear] = useState(false);
  const [codexStatus, setCodexStatus] = useState<CodexStatus | null>(null);
  const [instructions, setInstructions] = useState<InstructionSettings>({ testingGuidelines: '', projectContext: '' });
  const [instructionsLoaded, setInstructionsLoaded] = useState(false);
  const [instructionError, setInstructionError] = useState<unknown>(null);
  const [instructionsSaved, setInstructionsSaved] = useState(false);
  useEffect(() => {
    let disposed = false;
    setInstructionsLoaded(false); setInstructions({ testingGuidelines: '', projectContext: '' }); setInstructionError(''); setInstructionsSaved(false);
    transport.loadInstructions(project?.id).then(value => { if (!disposed) { setInstructions(value); setInstructionsLoaded(true); } })
      .catch(error => { if (!disposed) setInstructionError(error); });
    return () => { disposed = true; };
  }, [project?.id]);
  function editInstructions(value: InstructionSettings) { setInstructions(value); setInstructionsSaved(false); setInstructionError(''); }
  async function saveInstructions() {
    setBusy(true); setInstructionError(''); setInstructionsSaved(false);
    try { await transport.saveInstructions(instructions, project?.id); setInstructionsSaved(true); }
    catch (error) { setInstructionError(error); }
    finally { setBusy(false); }
  }
  async function changeLanguage(value: Language) {
    setBusy(true); setError('');
    try { await transport.saveLanguage(value); setLanguage(value); }
    catch (error) { setError(error); }
    finally { setBusy(false); }
  }
  function chooseProvider(kind: ProviderKind) {
    const drafts = config.kind === 'codex_cli' ? httpDrafts : { ...httpDrafts, [config.kind]: { endpoint: config.endpoint, model: config.model, maxOutputTokens: config.maxOutputTokens } };
    setHttpDrafts(drafts);
    setConfig({ ...config, kind, ...(kind === 'codex_cli' ? {} : drafts[kind]) });
    setSecret(''); setRemoveKey(false); setCodexStatus(null); setError('');
  }
  async function checkCodex() {
    setBusy(true); setError(''); setCodexStatus(null);
    try { setCodexStatus(await transport.checkCodex(config)); }
    catch (error) { setError(error); }
    finally { setBusy(false); }
  }
  async function save() {
    setBusy(true); setError('');
    try { await transport.saveProvider(config, secret || undefined, removeKey); setSecret(''); await onSaved(); onClose(); }
    catch (error) { setError(error); }
    finally { setBusy(false); }
  }
  async function clear() {
    setBusy(true); setError('');
    try { await transport.clearReports(); onCleared(); setConfirmClear(false); }
    catch (error) { setError(error); }
    finally { setBusy(false); }
  }
  return <Dialog title={t('common.settings')} onClose={onClose} busy={busy}>
    <label className="field language-field">{t('settings.language')}<select value={language} disabled={busy} onChange={event => { void changeLanguage(event.target.value as Language); }}><option value="en">{t('language.en')}</option><option value="hu">{t('language.hu')}</option></select></label>
    <p className="dialog-intro">{t('settings.intro')}</p>
    <form onSubmit={event => { event.preventDefault(); void save(); }}>
      <fieldset disabled={busy} className="plain-fieldset">
        <label className="field provider-field">{t('settings.provider')}<select value={config.kind} onChange={event => chooseProvider(event.target.value as ProviderKind)}><option value="codex_cli">{t('settings.codex_provider')}</option><option value="lm_studio">{t('settings.lm_provider')}</option><option value="open_ai_compatible">{t('settings.api_provider')}</option></select></label>
        {config.kind === 'codex_cli' ? <>
          <p className="field-help codex-auth">{t('settings.codex_auth')}</p>
          <div className="codex-controls">
            <button type="button" className="secondary compact" onClick={() => void checkCodex()} disabled={busy}>{t('settings.check_signin')}</button>
            <label className="field codex-model"><span>{t('common.model')} <span className="field-help inline">{t('common.optional')}</span></span><input maxLength={120} value={config.codexModel} onChange={event => setConfig({ ...config, codexModel: event.target.value })} placeholder={t('settings.codex_default')} autoCapitalize="off" spellCheck={false} /></label>
          </div>
          {codexStatus && <p className={codexStatus.authenticated ? 'field-help' : 'inline-error'} role="status">{errorMessage(codexStatus.message)} · {codexStatus.version}</p>}
          <details className="settings-details"><DisclosureSummary>{t('settings.installation')}</DisclosureSummary><label className="field">{t('settings.native_executable')} <span className="field-help inline">{t('common.optional')}</span><input maxLength={2000} value={config.codexPath} onChange={event => { setConfig({ ...config, codexPath: event.target.value }); setCodexStatus(null); }} placeholder={t('settings.find_auto')} spellCheck={false} /><span className="field-help">{t('settings.executable_help')}</span></label><p className="field-help">{t('settings.codex_limit')}</p></details>
        </> : <>
        {config.kind === 'lm_studio' && <p className="dialog-intro">{t('settings.lm_help')}</p>}
        <label className="field">{t('settings.endpoint')}<input type="url" required maxLength={500} value={config.endpoint} onChange={event => { setConfig({ ...config, endpoint: event.target.value }); setRemoveKey(false); }} /><span className="field-help">{config.kind === 'lm_studio' ? t('settings.lm_endpoint') : t('settings.api_endpoint')}</span></label>
        <label className="field">{t('common.model')}<input required maxLength={120} value={config.model} onChange={event => setConfig({ ...config, model: event.target.value })} placeholder={config.kind === 'lm_studio' ? t('settings.lm_model') : t('settings.api_model')} autoCapitalize="off" spellCheck={false} /></label>
        <label className="field">{config.kind === 'lm_studio' ? t('settings.server_token') : t('settings.api_key')} <span className="field-help inline">{hasKey && config.endpoint === provider.endpoint ? t('settings.key_saved') : config.kind === 'lm_studio' ? t('settings.token_optional') : t('settings.key_optional')}</span><input type="password" value={secret} maxLength={4096} autoComplete="off" placeholder={t('settings.replace_key')} onChange={event => { setSecret(event.target.value); setRemoveKey(false); }} /><span className="field-help">{t('settings.key_store')}</span></label>
        {hasKey && config.endpoint === provider.endpoint && !secret && <label className="checkbox-row"><input type="checkbox" checked={removeKey} onChange={event => setRemoveKey(event.target.checked)} />{t('settings.remove_key')}</label>}
        <details className="settings-details"><DisclosureSummary>{t('settings.analysis_limit')}</DisclosureSummary><label className="field">{t('settings.max_tokens')}<input type="number" min={1000} max={6000} step={100} value={config.maxOutputTokens} onChange={event => setConfig({ ...config, maxOutputTokens: Number(event.target.value) })} /><span className="field-help">{config.kind === 'lm_studio' ? t('settings.lm_tokens') : t('settings.api_tokens')}</span></label></details>
        </>}
      </fieldset>
      {Boolean(error) && <p className="inline-error" role="alert">{errorMessage(error)}</p>}
      <div className="dialog-actions"><button type="button" className="secondary" disabled={busy} onClick={onClose}>{t('common.cancel')}</button><button className="primary" disabled={busy}>{busy ? t('common.saving') : t('settings.save')}</button></div>
    </form>
    <details className="settings-details">
      <DisclosureSummary>{t('settings.instructions')}</DisclosureSummary>
      <form onSubmit={event => { event.preventDefault(); void saveInstructions(); }}>
        <fieldset disabled={busy || !instructionsLoaded} className="plain-fieldset">
          <label className="field">{t('settings.guidelines')} <span className="field-help inline">{t('settings.global')}</span><textarea rows={3} maxLength={4000} value={instructions.testingGuidelines} onChange={event => editInstructions({ ...instructions, testingGuidelines: event.target.value })} /></label>
          <label className="field">{t('settings.project_context')} <span className="field-help inline">{project ? t('settings.project_optional', { project: project.name }) : t('settings.open_project')}</span><textarea rows={3} maxLength={4000} disabled={!project} value={instructions.projectContext} onChange={event => editInstructions({ ...instructions, projectContext: event.target.value })} /></label>
          <div className="dialog-actions"><button type="button" className="secondary compact" onClick={() => editInstructions({ testingGuidelines: '', projectContext: '' })}>{t('common.reset')}</button><button className="primary compact">{t('settings.save_instructions')}</button></div>
        </fieldset>
        {Boolean(instructionError) && <p className="inline-error" role="alert">{errorMessage(instructionError)}</p>}
        {instructionsSaved && <p className="field-help" role="status">{t('common.saved')}</p>}
      </form>
    </details>
    <details className="local-data"><DisclosureSummary>{t('settings.local_data')}</DisclosureSummary><p>{t('settings.data_help')}</p>
      {confirmClear ? <div className="confirm-row"><span>{t('settings.confirm_delete')}</span><button className="danger compact" disabled={busy} onClick={() => void clear()}>{t('settings.delete_all')}</button><button className="text-button" disabled={busy} onClick={() => setConfirmClear(false)}>{t('settings.keep')}</button></div> : <button className="text-button danger-text" disabled={busy} onClick={() => setConfirmClear(true)}>{t('settings.delete')}</button>}
    </details>
  </Dialog>;
}
