import { invoke, isTauri } from '@tauri-apps/api/core';
import { localizeMessage, type Language } from './i18n';
import en from './i18n/en.json';
import type { Bootstrap, Check, CodexStatus, CommitRange, InstructionSettings, Prepared, ProviderConfig, RangeRequest, Report, Revision, RevisionSearch, Selection, Session, Workspace, WorkspaceView } from './types';

// A future authenticated loopback HTTP transport can implement this boundary.
export interface Transport {
  bootstrap(): Promise<Bootstrap>;
  chooseProject(): Promise<Workspace | null>;
  selectProject(projectId: string): Promise<Workspace>;
  selectAnalysis(projectId: string, analysisId: string | null, view: WorkspaceView): Promise<void>;
  listRange(request: RangeRequest): Promise<CommitRange>;
  resolveRevision(projectId: string, value: string): Promise<Revision>;
  searchRevisions(projectId: string, query: string): Promise<RevisionSearch>;
  saveProvider(config: ProviderConfig, secret?: string, removeKey?: boolean): Promise<void>;
  loadInstructions(projectId?: string): Promise<InstructionSettings>;
  saveInstructions(settings: InstructionSettings, projectId?: string): Promise<void>;
  saveLanguage(language: Language): Promise<void>;
  prepare(selection: Selection): Promise<Prepared>;
  analyze(preparedId: string, consent: boolean): Promise<Report>;
  cancel(): Promise<void>;
  loadSession(reportId: string): Promise<Session>;
  saveCheck(reportId: string, check: Check): Promise<Session>;
  clearReports(): Promise<void>;
  checkCodex(config: ProviderConfig): Promise<CodexStatus>;
}

async function command<T>(name: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) throw { code: 'desktop_required', message: en['error.desktop'] };
  return invoke<T>(name, args);
}

export const transport: Transport = {
  bootstrap: () => command('bootstrap'),
  chooseProject: () => command('choose_project'),
  selectProject: (projectId) => command('select_project', { projectId }),
  selectAnalysis: (projectId, analysisId, view) => command('select_analysis', { projectId, analysisId, view }),
  listRange: (request) => command('list_range', { request }),
  resolveRevision: (projectId, value) => command('resolve_revision', { projectId, value }),
  searchRevisions: (projectId, query) => command('search_revisions', { projectId, query }),
  saveProvider: (config, secret, removeKey = false) => command('save_provider', { config, secret: secret || null, removeKey }),
  loadInstructions: (projectId) => command('load_instructions', { projectId: projectId ?? null }),
  saveInstructions: (settings, projectId) => command('save_instructions', { settings, projectId: projectId ?? null }),
  saveLanguage: (language) => command('save_language', { language }),
  prepare: (selection) => command('prepare_analysis', { selection }),
  analyze: (preparedId, consent) => command('analyze', { preparedId, consent }),
  cancel: () => command('cancel_analysis'),
  loadSession: (reportId) => command('load_session', { reportId }),
  saveCheck: (reportId, check) => command('save_check', { reportId, check }),
  clearReports: () => command('clear_reports'),
  checkCodex: (config) => command('check_codex', { config }),
};

export function errorMessage(error: unknown): string {
  return localizeMessage(error);
}
