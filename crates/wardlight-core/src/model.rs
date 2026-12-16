use serde::{Deserialize, Serialize};

pub const DATA_VERSION: u32 = 1;
pub const ANALYSIS_VERSION: &str = "black-box-v6-language";
pub const OUTPUT_SCHEMA_VERSION: &str = "analysis-v4-contributors";
pub const CONTEXT_LIMIT: usize = 48_000;
pub const INSTRUCTION_TEXT_LIMIT: usize = 4000;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Language { #[default] En, Hu }

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UiSettings { #[serde(default)] pub language: Language }

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InstructionSettings {
    pub testing_guidelines: String,
    pub project_context: String,
}

impl InstructionSettings {
    pub fn validate(&self) -> Result<()> {
        for value in [&self.testing_guidelines, &self.project_context] {
            if value.chars().count() > INSTRUCTION_TEXT_LIMIT {
                return Err(AppError::new("instructions", "Keep each instruction field under 4,000 characters."));
            }
            if value.chars().any(|c| c.is_control() && c != '\n' && c != '\r' && c != '\t') || crate::repository::likely_sensitive(value) {
                return Err(AppError::new("instructions", "Use plain text and remove credentials from testing instructions."));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: &'static str,
    pub message: String,
}

impl AppError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

pub type Result<T> = std::result::Result<T, AppError>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Focus { Functional, Layout, Interaction, DeeperBehavior, NonFunctional }

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderConfig {
    #[serde(default = "legacy_api_provider")]
    pub kind: ProviderKind,
    #[serde(default)]
    pub codex_path: String,
    #[serde(default)]
    pub codex_model: String,
    pub endpoint: String,
    pub model: String,
    pub max_output_tokens: u32,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind { #[default] CodexCli, OpenAiCompatible, LmStudio }

fn legacy_api_provider() -> ProviderKind { ProviderKind::OpenAiCompatible }

impl Default for ProviderConfig {
    fn default() -> Self {
        Self { kind: ProviderKind::CodexCli, codex_path: String::new(), codex_model: String::new(), endpoint: "https://api.openai.com/v1/chat/completions".into(), model: String::new(), max_output_tokens: 3000 }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
    pub head: String,
    pub refs: Vec<Revision>,
    pub commits: Vec<Revision>,
}

#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceView { #[default] NewAnalysis, Guidance, Map }

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecentProject {
    pub id: String,
    pub name: String,
    pub path: String,
    pub selected_analysis_id: Option<String>,
    pub view: WorkspaceView,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct WorkspaceSettings {
    pub current_project_id: Option<String>,
    pub projects: Vec<RecentProject>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub current_project: Option<RecentProject>,
    pub recent_projects: Vec<RecentProject>,
    pub project: Option<Project>,
    pub reports: Vec<Report>,
    pub repository_error: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Revision {
    pub value: String,
    pub label: String,
    pub subject: String,
    pub short_id: String,
    pub committed_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RevisionReference { pub value: String, pub name: String, pub kind: &'static str }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RevisionMatch { pub revision: Revision, pub references: Vec<RevisionReference> }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RevisionSearch { pub matches: Vec<RevisionMatch>, pub limited: bool }

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComparisonMode { #[default] Cumulative, Commits }

impl ComparisonMode {
    fn is_cumulative(&self) -> bool { *self == Self::Cumulative }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RangeRequest {
    pub project_id: String,
    pub base: String,
    pub head: String,
    pub since: Option<i64>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RangeCommit { pub id: String, pub parent: String, pub label: String, pub committed_at: i64 }

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitRange { pub base: String, pub head: String, pub commits: Vec<RangeCommit> }

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Selection {
    pub project_id: String,
    pub base: String,
    pub head: String,
    pub focus: Vec<Focus>,
    pub description: String,
    pub additional: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_report_id: Option<String>,
    #[serde(default, skip_serializing_if = "ComparisonMode::is_cumulative")]
    pub mode: ComparisonMode,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeSummary {
    pub base: String,
    pub head: String,
    pub changed_files: usize,
    pub included_files: usize,
    pub excluded_files: usize,
    pub truncated: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commits: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Prepared {
    pub id: String,
    pub provider_kind: ProviderKind,
    pub endpoint: String,
    pub model: String,
    pub context: String,
    pub context_bytes: usize,
    pub estimated_input_tokens: usize,
    pub max_output_tokens: Option<u32>,
    pub summary: ChangeSummary,
    pub cached: Option<Report>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Feature { pub id: String, pub label: String, pub description: String }

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Relationship { pub from: String, pub to: String, pub label: String }

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FunctionalMap { pub features: Vec<Feature>, pub relationships: Vec<Relationship> }

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Hint {
    pub id: String,
    pub title: String,
    pub action: String,
    pub why: String,
    pub focus: Focus,
    pub feature_ids: Vec<String>,
    pub attention_percent: u32,
    #[serde(default)]
    pub related_commits: Vec<RelatedCommit>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommitEvidence { pub commit_line: u32, pub final_line: u32 }

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RelatedCommit { pub commit_id: String, pub evidence: Vec<CommitEvidence> }

// One local snapshot per associated commit, shared by all checks. Never AI supplied.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommitDetail {
    pub id: String,
    pub short_id: String,
    pub subject: String,
    pub author: String,
    pub author_email: String,
    pub authored_at: i64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InternalChange { pub summary: String, pub commit_indexes: Vec<u16> }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind { InternalOnly, Behavioral, Mixed, Uncertain }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TestingScope { None, Sanity, Targeted }

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChangeAssessment {
    pub kind: ChangeKind,
    pub testing_scope: TestingScope,
    pub explanation: String,
    pub internal_changes: Vec<InternalChange>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoticeEvidence {
    pub name_line: u32,
    pub before_line: Option<u32>,
    pub after_line: Option<u32>,
    pub role_lines: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnvironmentKind { Dependency, Platform, Runtime }

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnvironmentChange {
    pub kind: EnvironmentKind,
    pub name: String,
    pub previous: Option<String>,
    pub current: Option<String>,
    pub role: String,
    pub summary: String,
    pub hint_ids: Vec<String>,
    pub commit_indexes: Vec<u16>,
    pub evidence: NoticeEvidence,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Analysis {
    pub summary: String,
    pub hints: Vec<Hint>,
    pub map: FunctionalMap,
    pub decisions: Vec<String>,
    // Old reports remain readable; fresh provider responses must include this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assessment: Option<ChangeAssessment>,
    #[serde(default)]
    pub environment_changes: Vec<EnvironmentChange>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage { pub input_tokens: u64, pub output_tokens: u64 }

// Hashes identify effective inputs without persisting source context or another map copy.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviousContextReference { pub report_id: String, pub context_hash: String }

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisProvenance {
    pub core_instruction_version: String,
    pub output_schema_version: String,
    pub instruction_hash: String,
    pub context_hash: String,
    pub previous_functional_context: Option<PreviousContextReference>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub version: u32,
    pub id: String,
    pub project_id: String,
    pub project_name: String,
    pub created_at: u64,
    pub selection: Selection,
    pub changes: ChangeSummary,
    pub provider: ProviderConfig,
    pub analysis: Analysis,
    // Absent on older reports; never infer or rewrite their generated language.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analysis_language: Option<Language>,
    pub usage: Option<Usage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commit_details: Vec<CommitDetail>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<AnalysisProvenance>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus { Unchecked, Checked, Skipped, Issue }

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Check { pub hint_id: String, pub status: CheckStatus, pub note: String }

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session { pub checks: Vec<Check> }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap { pub provider: ProviderConfig, pub has_key: bool, pub credential_error: Option<String>, pub workspace: Workspace, pub language: Language }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexStatus { pub version: String, pub authenticated: bool, pub message: String }
