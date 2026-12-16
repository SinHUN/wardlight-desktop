use crate::{hash, model::*};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io::{Read, Write}, path::{Path, PathBuf}};

pub struct Storage { root: PathBuf }

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredInstructions { testing_guidelines: String, project_contexts: BTreeMap<String, String> }

fn error() -> AppError { AppError::new("storage", "Local data could not be saved or opened. Check available space and folder permissions.") }

impl Storage {
    pub fn new(root: PathBuf) -> Result<Self> {
        fs::create_dir_all(&root).map_err(|_| error())?;
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).map_err(|_| error())?;
        }
        Ok(Self { root })
    }

    fn path(&self, kind: &str, id: &str) -> PathBuf { self.root.join(format!("{kind}-{}.json", hash(id.as_bytes()))) }

    fn read<T: DeserializeOwned>(&self, path: &Path) -> Result<Option<T>> {
        let file = match fs::File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(error()),
        };
        let mut bytes = Vec::new();
        file.take(1_000_001).read_to_end(&mut bytes).map_err(|_| error())?;
        if bytes.len() > 1_000_000 { return Err(error()); }
        serde_json::from_slice(&bytes).map(Some).map_err(|_| AppError::new("storage", "A saved item is damaged or from an unsupported version. It has been kept unchanged."))
    }

    fn write<T: Serialize>(&self, path: &Path, value: &T) -> Result<()> {
        let mut temporary = tempfile::NamedTempFile::new_in(&self.root).map_err(|_| error())?;
        serde_json::to_writer(temporary.as_file_mut(), value).map_err(|_| error())?;
        temporary.as_file_mut().flush().map_err(|_| error())?;
        temporary.as_file().sync_all().map_err(|_| error())?;
        temporary.persist(path).map_err(|_| error())?;
        Ok(())
    }

    pub fn provider(&self) -> Result<ProviderConfig> {
        let Some(mut value) = self.read::<serde_json::Value>(&self.root.join("provider-v1.json"))? else { return Ok(ProviderConfig::default()); };
        // Old settings had only an API provider. Make the newly requested Codex
        // default explicit while retaining the API endpoint/model/key for opt-in use.
        // Reports deserialize separately and keep their original API attribution.
        if value.is_object() && value.get("kind").is_none() { value["kind"] = serde_json::json!("codex_cli"); }
        serde_json::from_value(value).map_err(|_| error())
    }
    pub fn save_provider(&self, config: &ProviderConfig) -> Result<()> { self.write(&self.root.join("provider-v1.json"), config) }
    pub fn language(&self) -> Result<Language> {
        Ok(self.read::<UiSettings>(&self.root.join("ui-settings-v1.json"))?.unwrap_or_default().language)
    }
    pub fn save_language(&self, language: Language) -> Result<()> {
        self.write(&self.root.join("ui-settings-v1.json"), &UiSettings { language })
    }
    pub fn workspace(&self) -> Result<WorkspaceSettings> { Ok(self.read(&self.root.join("workspace-v1.json"))?.unwrap_or_default()) }
    pub fn save_workspace(&self, settings: &WorkspaceSettings) -> Result<()> { self.write(&self.root.join("workspace-v1.json"), settings) }
    pub fn instructions(&self, project_id: Option<&str>) -> Result<InstructionSettings> {
        let stored: StoredInstructions = self.read(&self.root.join("instructions-v1.json"))?.unwrap_or_default();
        let settings = InstructionSettings {
            testing_guidelines: stored.testing_guidelines,
            project_context: project_id.and_then(|id| stored.project_contexts.get(id)).cloned().unwrap_or_default(),
        };
        settings.validate()?;
        Ok(settings)
    }
    pub fn save_instructions(&self, project_id: Option<&str>, settings: &InstructionSettings) -> Result<()> {
        let path = self.root.join("instructions-v1.json");
        let mut stored: StoredInstructions = self.read(&path)?.unwrap_or_default();
        stored.testing_guidelines = settings.testing_guidelines.clone();
        if let Some(id) = project_id {
            if settings.project_context.trim().is_empty() { stored.project_contexts.remove(id); }
            else { stored.project_contexts.insert(id.into(), settings.project_context.clone()); }
        }
        if serde_json::to_vec(&stored).map_err(|_| error())?.len() > 1_000_000 { return Err(error()); }
        self.write(&path, &stored)
    }
    pub fn report(&self, id: &str) -> Result<Option<Report>> {
        Ok(self.read::<Report>(&self.path("report-v1", id))?.filter(|r| r.version == DATA_VERSION && r.id == id && crate::analysis::validate_report(r).is_ok()))
    }
    pub fn save_report(&self, report: &Report) -> Result<()> { self.write(&self.path("report-v1", &report.id), report) }
    pub fn session(&self, id: &str) -> Result<Session> { Ok(self.read(&self.path("session-v1", id))?.unwrap_or_default()) }
    pub fn save_session(&self, id: &str, session: &Session) -> Result<()> { self.write(&self.path("session-v1", id), session) }

    pub fn reports(&self) -> Result<Vec<Report>> {
        self.read_reports(None)
    }

    pub fn project_reports(&self, project_id: &str) -> Result<Vec<Report>> {
        self.read_reports(Some(project_id))
    }

    fn read_reports(&self, project_id: Option<&str>) -> Result<Vec<Report>> {
        let mut reports = Vec::new();
        for entry in fs::read_dir(&self.root).map_err(|_| error())?.flatten() {
            if entry.file_name().to_string_lossy().starts_with("report-v1-") {
                // A damaged cache item must not block all other saved work.
                if let Ok(Some(report)) = self.read::<Report>(&entry.path()) {
                    if report.version == DATA_VERSION && project_id.is_none_or(|id| report.project_id == id) && crate::analysis::validate_report(&report).is_ok() { reports.push(report); }
                }
            }
        }
        reports.sort_by_key(|r| std::cmp::Reverse(r.created_at));
        reports.truncate(100);
        Ok(reports)
    }

    pub fn clear_reports(&self) -> Result<()> {
        for entry in fs::read_dir(&self.root).map_err(|_| error())?.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("report-v1-") || name.starts_with("session-v1-") {
                fs::remove_file(entry.path()).map_err(|_| error())?;
            }
        }
        Ok(())
    }
}
