use super::*;
use serde_json::{json, Value};
use tauri::{ipc::{CallbackFn, InvokeBody}, test::{get_ipc_response, mock_builder, mock_context, noop_assets, INVOKE_KEY}, webview::InvokeRequest};
use wardlight_core::provider::{AiProvider, ProviderFuture};

#[cfg(not(debug_assertions))]
#[test]
fn release_context_embeds_production_assets() {
    assert!(!tauri::is_dev(), "Release must enable tauri/custom-protocol");
    let context: tauri::Context<tauri::Wry> = tauri::generate_context!();
    // Windows loads the icon from the current executable, which is the library
    // test harness here. The EXE verifier checks the real app's icon resource.
    assert_eq!(context.config().identifier, "app.wardlight.desktop");
    let csp = serde_json::to_string(&context.config().app.security.csp).unwrap();
    assert!(csp.contains("connect-src ipc: http://ipc.localhost;"));
    assert!(!csp.contains("127.0.0.1:1420"));

    let assets = context.assets();
    let index = assets.get(&"index.html".into()).expect("Embedded index.html");
    let index = std::str::from_utf8(&index).unwrap();
    assert!(!index.contains("/@vite/client"));
    assert!(!index.contains("/src/main.tsx"));
    let dist = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../dist");
    let mut pending = vec![dist.clone()];
    let mut has_js = false;
    let mut has_css = false;
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() { pending.push(path); continue; }
            let key = path.strip_prefix(&dist).unwrap().to_str().unwrap().replace('\\', "/");
            assert!(assets.get(&key.clone().into()).is_some(), "Missing embedded asset: {key}");
            has_js |= key.ends_with(".js");
            has_css |= key.ends_with(".css");
        }
    }
    assert!(has_js && has_css, "Production JavaScript and styles must be embedded");
}

struct LocalCredentials;
impl Credentials for LocalCredentials {
    fn get(&self, _: &ProviderConfig) -> Result<Option<String>> { Ok(None) }
    fn set(&self, _: &ProviderConfig, _: &str) -> Result<()> { Ok(()) }
    fn remove(&self, _: &ProviderConfig) -> Result<()> { Ok(()) }
}

struct ControlledProvider;
impl AiProvider for ControlledProvider {
    fn analyze<'a>(&'a self, _: &'a ProviderConfig, _: Option<String>, _: &'a str, _: &'a [Focus], _: tokio::sync::watch::Receiver<bool>) -> ProviderFuture<'a> {
        Box::pin(async {
            Ok((Analysis {
                summary: "Submitting again refreshes the result.".into(),
                hints: vec![Hint {
                    id: "refresh".into(), title: "Fresh result after resubmission".into(),
                    action: "Submit two requests with different details. Check that the second result matches the latest details.".into(),
                    why: String::new(), focus: Focus::Functional, feature_ids: vec!["submit".into()], attention_percent: 100, related_commits: vec![],
                }],
                map: FunctionalMap { features: vec![Feature { id: "submit".into(), label: "Submit a request".into(), description: "Receive a result for the latest details.".into() }], relationships: vec![] },
                decisions: vec![],
                assessment: Some(ChangeAssessment { kind: ChangeKind::Behavioral, testing_scope: TestingScope::Targeted, explanation: "Check the visible result after submitting again.".into(), internal_changes: vec![] }),
                environment_changes: vec![],
            }, None))
        })
    }
}

#[test]
fn commands_round_trip_the_frontend_contract_and_saved_notes() {
    let source = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let repo = git2::Repository::init(source.path()).unwrap();
    let signature = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let mut tree = repo.treebuilder(None).unwrap();
    tree.insert("request.ts", repo.blob(b"export const result = 'old';").unwrap(), 0o100644).unwrap();
    let base_tree = repo.find_tree(tree.write().unwrap()).unwrap();
    let base = repo.commit(Some("HEAD"), &signature, &signature, "Initial", &base_tree, &[]).unwrap();
    tree.insert("request.ts", repo.blob(b"export const result = 'new';").unwrap(), 0o100644).unwrap();
    let head_tree = repo.find_tree(tree.write().unwrap()).unwrap();
    let head = repo.commit(Some("HEAD"), &signature, &signature, "Refresh", &head_tree, &[&repo.find_commit(base).unwrap()]).unwrap();
    let engine = Arc::new(Engine::with_provider(data.path().into(), Arc::new(LocalCredentials), Arc::new(ControlledProvider)).unwrap());
    let project = engine.open_project(source.path().into()).unwrap();
    let app = mock_builder().manage(engine.clone())
        .invoke_handler(tauri::generate_handler![bootstrap, select_project, select_analysis, save_provider, load_instructions, save_instructions, save_language, list_range, resolve_revision, search_revisions, prepare_analysis, analyze, cancel_analysis, check_codex, load_session, save_check, clear_reports])
        .build(mock_context(noop_assets())).unwrap();
    let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default()).build().unwrap();
    let invoke = |cmd: &str, body: Value| -> std::result::Result<Value, Value> {
        get_ipc_response(&window, InvokeRequest {
            cmd: cmd.into(), callback: CallbackFn(0), error: CallbackFn(1),
            url: "http://tauri.localhost".parse().unwrap(), body: InvokeBody::Json(body),
            headers: Default::default(), invoke_key: INVOKE_KEY.into(),
        }).map(|body| body.deserialize::<Value>().unwrap())
    };
    let bootstrap = invoke("bootstrap", json!({})).unwrap();
    assert_eq!(bootstrap["hasKey"], false);
    assert_eq!(bootstrap["provider"]["kind"], "codex_cli");
    assert_eq!(bootstrap["language"], "en");
    invoke("save_language", json!({"language":"hu"})).unwrap();
    assert_eq!(invoke("bootstrap", json!({})).unwrap()["language"], "hu");
    assert!(invoke("save_language", json!({"language":"unsupported"})).is_err());
    assert_eq!(invoke("check_codex", json!({"config":{"kind":"codex_cli","codexPath":"relative.exe","endpoint":"","model":"","maxOutputTokens":3000}})).unwrap_err()["code"], "provider");
    assert!(bootstrap["workspace"]["reports"].as_array().unwrap().is_empty());
    invoke("save_provider", json!({"config":{"endpoint":"http://127.0.0.1:1/v1/chat/completions","model":"controlled","maxOutputTokens":3000},"secret":null,"removeKey":false})).unwrap();
    assert_eq!(invoke("load_instructions", json!({"projectId":null})).unwrap(), json!({"testingGuidelines":"","projectContext":""}));
    let instructions = json!({"testingGuidelines":"Prefer representative checks.","projectContext":"Prioritize checkout."});
    invoke("save_instructions", json!({"projectId":project.id,"settings":instructions})).unwrap();
    assert_eq!(invoke("load_instructions", json!({"projectId":project.id})).unwrap(), instructions);
    assert_eq!(invoke("load_instructions", json!({"projectId":null})).unwrap()["projectContext"], "");
    assert_eq!(invoke("save_instructions", json!({"projectId":"not-opened","settings":instructions})).unwrap_err()["code"], "selection");
    let selection = json!({"projectId":project.id,"base":base.to_string(),"head":head.to_string(),"focus":["functional"],"description":"Refresh the result.","additional":false});
    let range = invoke("list_range", json!({"request":{"projectId":project.id,"base":base.to_string(),"head":head.to_string(),"since":null}})).unwrap();
    let resolved = invoke("resolve_revision", json!({"projectId":project.id,"value":"HEAD"})).unwrap();
    assert_eq!(resolved["value"], head.to_string());
    let searched = invoke("search_revisions", json!({"projectId":project.id,"query":"Refresh"})).unwrap();
    assert_eq!(searched["matches"][0]["revision"]["value"], head.to_string());
    assert!(searched["matches"][0]["revision"]["shortId"].as_str().unwrap().len() >= 4);
    assert_eq!(resolved["committedAt"], repo.find_commit(head).unwrap().time().seconds());
    assert_eq!(range["commits"][0]["committedAt"], resolved["committedAt"]);
    assert_eq!(invoke("resolve_revision", json!({"projectId":"not-opened","value":"HEAD"})).unwrap_err()["code"], "selection");
    assert_eq!(range["commits"][0]["id"], head.to_string());
    assert_eq!(range["commits"][0]["parent"], base.to_string());
    let prepared = invoke("prepare_analysis", json!({"selection":selection})).unwrap();
    let context: Value = serde_json::from_str(prepared["context"].as_str().unwrap()).unwrap();
    assert_eq!(context["customInstructions"]["projectContext"], instructions["projectContext"]);
    assert_eq!(prepared["summary"]["includedFiles"], 1);
    assert_eq!(invoke("analyze", json!({"preparedId":prepared["id"],"consent":false})).unwrap_err()["code"], "consent");
    let report = invoke("analyze", json!({"preparedId":prepared["id"],"consent":true})).unwrap();
    assert_eq!(report["analysisLanguage"], "hu");
    let id = report["id"].as_str().unwrap();
    invoke("select_analysis", json!({"projectId":project.id,"analysisId":id,"view":"map"})).unwrap();
    assert_eq!(invoke("bootstrap", json!({})).unwrap()["workspace"]["currentProject"]["selectedAnalysisId"], id);
    assert_eq!(invoke("select_project", json!({"projectId":project.id})).unwrap()["currentProject"]["view"], "map");
    assert_eq!(report["analysis"]["hints"][0]["title"], "Fresh result after resubmission");
    invoke("save_check", json!({"reportId":id,"check":{"hintId":"refresh","status":"checked","note":"Latest result is visible."}})).unwrap();
    assert_eq!(invoke("load_session", json!({"reportId":id})).unwrap()["checks"][0]["note"], "Latest result is visible.");
    assert_eq!(invoke("prepare_analysis", json!({"selection":selection})).unwrap()["cached"]["id"], id);
    assert_eq!(invoke("bootstrap", json!({})).unwrap()["workspace"]["reports"][0]["id"], id);
    invoke("clear_reports", json!({})).unwrap();
    assert!(invoke("bootstrap", json!({})).unwrap()["workspace"]["reports"].as_array().unwrap().is_empty());
    let mut local_config = json!({"kind":"lm_studio","endpoint":"https://example.com/v1/chat/completions","model":"controlled-local","maxOutputTokens":3000});
    assert_eq!(invoke("save_provider", json!({"config":local_config,"secret":null,"removeKey":false})).unwrap_err()["code"], "provider");
    local_config["endpoint"] = json!("http://127.0.0.1:1234/v1/chat/completions");
    invoke("save_provider", json!({"config":local_config,"secret":null,"removeKey":false})).unwrap();
    let mut history_selection = selection.clone();
    history_selection["mode"] = json!("commits");
    let local_prepared = invoke("prepare_analysis", json!({"selection":history_selection})).unwrap();
    assert_eq!(local_prepared["providerKind"], "lm_studio");
    assert_eq!(local_prepared["maxOutputTokens"], 3000);
    assert_eq!(local_prepared["summary"]["commits"][0], head.to_string());
    let local_report = invoke("analyze", json!({"preparedId":local_prepared["id"],"consent":true})).unwrap();
    assert_eq!(local_report["provider"]["kind"], "lm_studio");
    assert_eq!(local_report["selection"]["mode"], "commits");
    assert_eq!(local_report["analysis"]["assessment"]["kind"], "behavioral");
    assert_eq!(invoke("bootstrap", json!({})).unwrap()["workspace"]["reports"][0]["id"], local_report["id"]);
}

#[cfg(windows)]
#[test]
fn windows_credential_store_round_trip_uses_only_a_synthetic_key() {
    let unique = format!("{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());
    let config = ProviderConfig { kind: ProviderKind::OpenAiCompatible, endpoint: format!("http://127.0.0.1/wardlight-validation-{unique}"), model: "controlled".into(), ..ProviderConfig::default() };
    struct Cleanup(ProviderConfig);
    impl Drop for Cleanup { fn drop(&mut self) { let _ = OsCredentials.remove(&self.0); } }
    let _cleanup = Cleanup(config.clone());
    assert!(OsCredentials.get(&config).unwrap().is_none());
    OsCredentials.set(&config, "synthetic-local-validation-value").unwrap();
    assert_eq!(OsCredentials.get(&config).unwrap().as_deref(), Some("synthetic-local-validation-value"));
    OsCredentials.remove(&config).unwrap();
    assert!(OsCredentials.get(&config).unwrap().is_none());
}

#[test]
#[ignore = "Explicit opt-in only: performs ONE real ChatGPT-authenticated Codex analysis of an approved local repository"]
fn live_codex_round_trip() {
    assert_eq!(std::env::var("WARDLIGHT_LIVE_CODEX").as_deref(), Ok("1"), "Real Codex usage requires explicit opt-in");
    let source = std::path::PathBuf::from(std::env::var_os("WARDLIGHT_LIVE_REPO").expect("Set the approved repository path"));
    let directory = std::path::PathBuf::from(std::env::var_os("WARDLIGHT_LIVE_DATA_DIR").expect("Set the intended app data directory"));
    let head_before = std::fs::read(source.join(".git/HEAD")).unwrap();
    let index_before = std::fs::read(source.join(".git/index")).ok();
    let engine = Arc::new(Engine::new(directory.clone(), Arc::new(OsCredentials)).unwrap());
    assert_eq!(engine.bootstrap().unwrap().provider.kind, ProviderKind::CodexCli, "This check must never use an API provider");
    let project = engine.open_project(source.clone()).unwrap();
    let app = mock_builder().manage(engine.clone())
        .invoke_handler(tauri::generate_handler![bootstrap, prepare_analysis, analyze, load_session, save_check])
        .build(mock_context(noop_assets())).unwrap();
    let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default()).build().unwrap();
    let invoke = |cmd: &str, body: Value| -> std::result::Result<Value, Value> {
        get_ipc_response(&window, InvokeRequest {
            cmd: cmd.into(), callback: CallbackFn(0), error: CallbackFn(1),
            url: "http://tauri.localhost".parse().unwrap(), body: InvokeBody::Json(body),
            headers: Default::default(), invoke_key: INVOKE_KEY.into(),
        }).map(|body| body.deserialize::<Value>().unwrap())
    };
    let selection = json!({"projectId":project.id,"base":"HEAD^","head":"HEAD","focus":["layout","interaction"],
        "description":"A small bottom-padding adjustment to a map-screen button. Focus on visual alignment, clipping, and whether the control remains easy to use.","additional":false});
    let preview = invoke("prepare_analysis", json!({"selection":selection})).unwrap();
    assert!(preview["cached"].is_null(), "A cached result would not verify live Codex execution");
    assert!(preview["summary"]["includedFiles"].as_u64().unwrap() > 0);
    println!("Live context: {} file(s), {} bytes", preview["summary"]["includedFiles"], preview["contextBytes"]);
    // The test operator explicitly approved this repository and one real analysis.
    let report = invoke("analyze", json!({"preparedId":preview["id"],"consent":true})).unwrap();
    assert_eq!(report["provider"]["kind"], "codex_cli");
    let id = report["id"].as_str().unwrap();
    let hints = report["analysis"]["hints"].as_array().unwrap();
    assert!(!report["analysis"]["summary"].as_str().unwrap().is_empty());
    println!("Summary: {}", report["analysis"]["summary"].as_str().unwrap());
    for hint in hints { println!("Check: {} — {}", hint["title"].as_str().unwrap(), hint["action"].as_str().unwrap()); }
    if let Some(hint) = hints.first() {
        invoke("save_check", json!({"reportId":id,"check":{"hintId":hint["id"],"status":"unchecked","note":"Live Codex integration verified; the suggested manual check has not been performed."}})).unwrap();
        assert_eq!(invoke("load_session", json!({"reportId":id})).unwrap()["checks"][0]["status"], "unchecked");
    }
    let cached = invoke("prepare_analysis", json!({"selection":selection})).unwrap();
    assert_eq!(cached["cached"]["id"], id);
    assert_eq!(invoke("analyze", json!({"preparedId":cached["id"],"consent":false})).unwrap()["id"], id);
    let reopened = Engine::new(directory, Arc::new(OsCredentials)).unwrap();
    assert!(reopened.bootstrap().unwrap().workspace.reports.iter().any(|saved| saved.id == id));
    if !hints.is_empty() { assert!(!reopened.session(id).unwrap().checks.is_empty()); }
    assert_eq!(head_before, std::fs::read(source.join(".git/HEAD")).unwrap());
    assert_eq!(index_before, std::fs::read(source.join(".git/index")).ok());
    println!("Live Codex + Tauri IPC + persisted result + cached reopening: OK; {} hint(s); report {}", hints.len(), id);
}
