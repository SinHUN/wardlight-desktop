import type { Language, MessageKey } from './i18n';
export type Focus = 'functional' | 'layout' | 'interaction' | 'deeper_behavior' | 'non_functional';
export const focuses: { id: Focus; label: MessageKey; detail: MessageKey }[] = [
  { id: 'functional', label: 'focus.functional', detail: 'focus.functional_detail' },
  { id: 'layout', label: 'focus.layout', detail: 'focus.layout_detail' },
  { id: 'interaction', label: 'focus.interaction', detail: 'focus.interaction_detail' },
  { id: 'deeper_behavior', label: 'focus.deeper_behavior', detail: 'focus.deeper_behavior_detail' },
  { id: 'non_functional', label: 'focus.non_functional', detail: 'focus.non_functional_detail' },
];
export type ProviderKind = 'codex_cli' | 'open_ai_compatible' | 'lm_studio';
export interface ProviderConfig { kind: ProviderKind; codexPath: string; codexModel: string; endpoint: string; model: string; maxOutputTokens: number }
export interface InstructionSettings { testingGuidelines: string; projectContext: string }
export interface CodexStatus { version: string; authenticated: boolean; message: string }
export interface Revision { value: string; label: string; subject: string; shortId: string; committedAt: number; reference?: string }
export interface RevisionReference { value: string; name: string; kind: 'branch' | 'tag' }
export interface RevisionMatch { revision: Revision; references: RevisionReference[] }
export interface RevisionSearch { matches: RevisionMatch[]; limited: boolean }
export interface Project { id: string; name: string; path: string; head: string; refs: Revision[]; commits: Revision[] }
export type WorkspaceView = 'new_analysis' | 'guidance' | 'map';
export interface RecentProject { id: string; name: string; path: string; selectedAnalysisId: string | null; view: WorkspaceView }
export interface Workspace { currentProject: RecentProject | null; recentProjects: RecentProject[]; project: Project | null; reports: Report[]; repositoryError: string | null }
export type ComparisonMode = 'cumulative' | 'commits';
export interface RangeRequest { projectId: string; base: string; head: string; since: number | null }
export interface RangeCommit { id: string; parent: string; label: string; committedAt: number }
export interface CommitRange { base: string; head: string; commits: RangeCommit[] }
export interface Selection { projectId: string; base: string; head: string; focus: Focus[]; description: string; additional: boolean; mode?: ComparisonMode; originalReportId?: string }
export interface ChangeSummary { base: string; head: string; changedFiles: number; includedFiles: number; excludedFiles: number; truncated: boolean; commits?: string[] }
export interface Feature { id: string; label: string; description: string }
export interface Relationship { from: string; to: string; label: string }
export interface FunctionalMap { features: Feature[]; relationships: Relationship[] }
export interface RelatedCommit { commitId: string; evidence: { commitLine: number; finalLine: number }[] }
export interface CommitDetail { id: string; shortId: string; subject: string; author: string; authorEmail: string; authoredAt: number }
export interface Hint { id: string; title: string; action: string; why: string; focus: Focus; featureIds: string[]; attentionPercent: number; relatedCommits?: RelatedCommit[] }
export type ChangeKind = 'internal_only' | 'behavioral' | 'mixed' | 'uncertain';
export type TestingScope = 'none' | 'sanity' | 'targeted';
export interface InternalChange { summary: string; commitIndexes: number[] }
export interface ChangeAssessment { kind: ChangeKind; testingScope: TestingScope; explanation: string; internalChanges: InternalChange[] }
export interface EnvironmentChange { kind: 'dependency' | 'platform' | 'runtime'; name: string; previous: string | null; current: string | null; role: string; summary: string; hintIds: string[]; commitIndexes: number[] }
export interface Analysis { summary: string; hints: Hint[]; map: FunctionalMap; decisions: string[]; assessment?: ChangeAssessment | null; environmentChanges?: EnvironmentChange[] }
export interface Usage { inputTokens: number; outputTokens: number }
export interface AnalysisProvenance { coreInstructionVersion: string; outputSchemaVersion: string; instructionHash: string; contextHash: string; previousFunctionalContext: { reportId: string; contextHash: string } | null }
export interface Report { version: number; id: string; projectId: string; projectName: string; createdAt: number; selection: Selection; changes: ChangeSummary; provider: ProviderConfig; analysis: Analysis; analysisLanguage?: Language; usage: Usage | null; commitDetails?: CommitDetail[]; provenance?: AnalysisProvenance }
export interface Prepared { id: string; providerKind: ProviderKind; endpoint: string; model: string; context: string; contextBytes: number; estimatedInputTokens: number; maxOutputTokens: number | null; summary: ChangeSummary; cached: Report | null }
export type CheckStatus = 'unchecked' | 'checked' | 'skipped' | 'issue';
export interface Check { hintId: string; status: CheckStatus; note: string }
export interface Session { checks: Check[] }
export interface Bootstrap { provider: ProviderConfig; hasKey: boolean; credentialError: string | null; workspace: Workspace; language?: Language }
export interface AppError { code: string; message: string }
