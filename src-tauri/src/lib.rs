use std::sync::Arc;
use tauri::{Manager, State};
use tauri_plugin_dialog::DialogExt;
use wardlight_core::{hash, model::*, provider::Credentials, Engine};

struct OsCredentials;

fn credentials_error() -> AppError {
    AppError::new("credentials", "The operating system credential store is unavailable or locked. Unlock it and try again.")
}

impl OsCredentials {
    fn entry(config: &ProviderConfig) -> Result<keyring::Entry> {
        keyring::Entry::new("app.wardlight.provider", &hash(config.endpoint.as_bytes())).map_err(|_| credentials_error())
    }
}

impl Credentials for OsCredentials {
    fn get(&self, config: &ProviderConfig) -> Result<Option<String>> {
        match Self::entry(config)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(credentials_error()),
        }
    }
    fn set(&self, config: &ProviderConfig, secret: &str) -> Result<()> {
        Self::entry(config)?.set_password(secret).map_err(|_| credentials_error())
    }
    fn remove(&self, config: &ProviderConfig) -> Result<()> {
        match Self::entry(config)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(credentials_error()),
        }
    }
}

fn worker_error() -> AppError { AppError::new("internal", "The operation could not finish. Reopen the project and try again.") }

#[tauri::command]
async fn bootstrap(engine: State<'_, Arc<Engine>>) -> Result<Bootstrap> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.bootstrap()).await.map_err(|_| worker_error())?
}

#[tauri::command]
async fn choose_project(app: tauri::AppHandle, engine: State<'_, Arc<Engine>>) -> Result<Option<Workspace>> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = match engine.language()? {
            Language::En => include_str!("../../src/i18n/en.json"),
            Language::Hu => include_str!("../../src/i18n/hu.json"),
        };
        let catalog: serde_json::Value = serde_json::from_str(catalog).map_err(|_| worker_error())?;
        let Some(folder) = app.dialog().file().set_title(catalog["project.dialog_title"].as_str().unwrap_or("Wardlight")).blocking_pick_folder() else { return Ok(None); };
        let path = folder.into_path().map_err(|_| AppError::new("repository", "Choose a local folder."))?;
        engine.open_project(path)?;
        engine.workspace().map(Some)
    }).await.map_err(|_| worker_error())?
}

#[tauri::command]
async fn select_project(engine: State<'_, Arc<Engine>>, project_id: String) -> Result<Workspace> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.select_project(&project_id)).await.map_err(|_| worker_error())?
}

#[tauri::command]
async fn select_analysis(engine: State<'_, Arc<Engine>>, project_id: String, analysis_id: Option<String>, view: WorkspaceView) -> Result<()> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.select_analysis(&project_id, analysis_id, view)).await.map_err(|_| worker_error())?
}

#[tauri::command]
async fn save_provider(engine: State<'_, Arc<Engine>>, config: ProviderConfig, secret: Option<String>, remove_key: bool) -> Result<()> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.save_provider(config, secret, remove_key)).await.map_err(|_| worker_error())?
}

#[tauri::command]
async fn load_instructions(engine: State<'_, Arc<Engine>>, project_id: Option<String>) -> Result<InstructionSettings> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.instructions(project_id.as_deref())).await.map_err(|_| worker_error())?
}

#[tauri::command]
async fn save_instructions(engine: State<'_, Arc<Engine>>, project_id: Option<String>, settings: InstructionSettings) -> Result<()> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.save_instructions(project_id.as_deref(), settings)).await.map_err(|_| worker_error())?
}

#[tauri::command]
async fn save_language(engine: State<'_, Arc<Engine>>, language: Language) -> Result<()> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.save_language(language)).await.map_err(|_| worker_error())?
}

#[tauri::command]
async fn list_range(engine: State<'_, Arc<Engine>>, request: RangeRequest) -> Result<CommitRange> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.list_range(request)).await.map_err(|_| worker_error())?
}

#[tauri::command]
async fn resolve_revision(engine: State<'_, Arc<Engine>>, project_id: String, value: String) -> Result<Revision> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.resolve_revision(&project_id, &value)).await.map_err(|_| worker_error())?
}

#[tauri::command]
async fn search_revisions(engine: State<'_, Arc<Engine>>, project_id: String, query: String) -> Result<RevisionSearch> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.search_revisions(&project_id, &query)).await.map_err(|_| worker_error())?
}

#[tauri::command]
async fn prepare_analysis(engine: State<'_, Arc<Engine>>, selection: Selection) -> Result<Prepared> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.prepare(selection)).await.map_err(|_| worker_error())?
}

#[tauri::command]
async fn analyze(engine: State<'_, Arc<Engine>>, prepared_id: String, consent: bool) -> Result<Report> {
    engine.analyze(prepared_id, consent).await
}

#[tauri::command]
fn cancel_analysis(engine: State<'_, Arc<Engine>>) -> Result<()> { engine.cancel() }

#[tauri::command]
async fn check_codex(config: ProviderConfig) -> Result<CodexStatus> { wardlight_core::codex::status(&config).await }

#[tauri::command]
async fn load_session(engine: State<'_, Arc<Engine>>, report_id: String) -> Result<Session> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.session(&report_id)).await.map_err(|_| worker_error())?
}

#[tauri::command]
async fn save_check(engine: State<'_, Arc<Engine>>, report_id: String, check: Check) -> Result<Session> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.save_check(&report_id, check)).await.map_err(|_| worker_error())?
}

#[tauri::command]
async fn clear_reports(engine: State<'_, Arc<Engine>>) -> Result<()> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.clear_reports()).await.map_err(|_| worker_error())?
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let directory = app.path().app_local_data_dir()?;
            let engine = Engine::new(directory, Arc::new(OsCredentials))
                .map_err(|e| std::io::Error::other(e.message))?;
            app.manage(Arc::new(engine));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![bootstrap, choose_project, select_project, select_analysis, save_provider, load_instructions, save_instructions, save_language, list_range, resolve_revision, search_revisions, prepare_analysis, analyze, cancel_analysis, check_codex, load_session, save_check, clear_reports])
        .run(tauri::generate_context!())
        .expect("Wardlight could not start its desktop shell");
}

#[cfg(test)]
mod tests;
