use super::*;
use std::{path::PathBuf, process::Command, sync::OnceLock};

fn compiled_fixture() -> &'static Path {
    static FIXTURE: OnceLock<tempfile::TempDir> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let directory = tempfile::tempdir().unwrap();
        let compiler = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/fake_codex.rs");
        let executable = directory.path().join(if cfg!(windows) { "fixture.exe" } else { "fixture" });
        assert!(Command::new(compiler).arg(source).arg("--edition=2021").arg("-o").arg(&executable).status().unwrap().success());
        directory
    }).path()
}

#[cfg(windows)]
#[test]
fn windows_codex_discovery_uses_native_path_and_npm_packages() {
    // Run discovery in a child test process so PATH changes cannot affect other tests.
    const EXPECTED: &str = "WARDLIGHT_TEST_CODEX_DISCOVERY";
    if let Some(expected) = std::env::var_os(EXPECTED) {
        assert_eq!(wardlight_core::codex::executable("").unwrap(), PathBuf::from(expected).canonicalize().unwrap());
        return;
    }
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    let target = if cfg!(target_arch = "aarch64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" };
    for layout in [
        "codex.exe".into(),
        format!("node_modules/@openai/codex/node_modules/@openai/codex-win32-{arch}/vendor/{target}/bin/codex.exe"),
        format!("node_modules/@openai/codex/vendor/{target}/bin/codex.exe"),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let cwd = tempfile::tempdir().unwrap();
        let executable = directory.path().join(layout);
        std::fs::create_dir_all(executable.parent().unwrap()).unwrap();
        std::fs::copy(compiled_fixture().join("fixture.exe"), &executable).unwrap();
        std::fs::create_dir(cwd.path().join("relative-bin")).unwrap();
        std::fs::copy(&executable, cwd.path().join("relative-bin/codex.exe")).unwrap();
        assert!(Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "codex_tests::windows_codex_discovery_uses_native_path_and_npm_packages"])
            .current_dir(cwd.path())
            .env("PATH", std::env::join_paths([Path::new("relative-bin"), directory.path()]).unwrap())
            .env(EXPECTED, &executable)
            .status().unwrap().success());
    }
}

fn fixture_config(mode: &str, events: &str) -> (tempfile::TempDir, ProviderConfig) {
    let folder = tempfile::tempdir().unwrap();
    let name = format!("fake-codex-{mode}{}", if cfg!(windows) { ".exe" } else { "" });
    let executable = folder.path().join(name);
    std::fs::copy(compiled_fixture().join(if cfg!(windows) { "fixture.exe" } else { "fixture" }), &executable).unwrap();
    std::fs::write(folder.path().join("response.jsonl"), events).unwrap();
    let config = ProviderConfig { codex_path: executable.to_string_lossy().into(), ..ProviderConfig::default() };
    (folder, config)
}

fn events() -> String {
    events_for(&output())
}

fn events_for(analysis: &Analysis) -> String {
    [serde_json::json!({"type":"thread.started","thread_id":"fixture"}), serde_json::json!({"type":"turn.started"}),
        serde_json::json!({"type":"item.completed","item":{"id":"notice","type":"error","message":"Non-fatal configuration notice"}}),
        serde_json::json!({"type":"item.updated","item":{"id":"plan","type":"todo_list","items":[]}}),
        serde_json::json!({"type":"item.completed","item":{"id":"response","type":"agent_message","text":serde_json::to_string(analysis).unwrap()}}),
        serde_json::json!({"type":"turn.completed","usage":{"input_tokens":321,"output_tokens":123,"cached_input_tokens":0}})
    ].into_iter().map(|event| event.to_string()).collect::<Vec<_>>().join("\n")
}

struct NoApiAccess;
impl Credentials for NoApiAccess {
    fn get(&self, _: &ProviderConfig) -> Result<Option<String>> { panic!("Codex must not read API credentials") }
    fn set(&self, _: &ProviderConfig, _: &str) -> Result<()> { panic!("Codex must not store API credentials") }
    fn remove(&self, _: &ProviderConfig) -> Result<()> { panic!("Codex must not remove API credentials") }
}

fn prepare(engine: &Engine, source: &Path, base: String, head: String) -> Prepared {
    let project = engine.open_project(source.to_path_buf()).unwrap();
    engine.prepare(Selection { project_id: project.id, base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Cumulative }).unwrap()
}

#[tokio::test(flavor = "current_thread")]
async fn codex_subprocess_uses_chatgpt_and_saves_results_without_api_credentials() {
    let (_binary, config) = fixture_config("success", &events());
    let data = tempfile::tempdir().unwrap(); let source = tempfile::tempdir().unwrap();
    let (base, head) = fixture(source.path());
    let engine = Engine::new(data.path().into(), Arc::new(NoApiAccess)).unwrap();
    assert_eq!(engine.bootstrap().unwrap().provider.kind, ProviderKind::CodexCli);
    engine.save_provider(config.clone(), None, false).unwrap();
    assert!(wardlight_core::codex::status(&config).await.unwrap().authenticated);
    let prepared = prepare(&engine, source.path(), base.clone(), head.clone());
    assert!(prepared.max_output_tokens.is_none());
    assert_eq!(engine.analyze(prepared.id.clone(), false).await.err().unwrap().code, "consent");
    let report = engine.analyze(prepared.id, true).await.unwrap();
    assert_eq!(report.provider.kind, ProviderKind::CodexCli);
    assert_eq!(report.usage.as_ref().unwrap().input_tokens, 321);
    engine.save_check(&report.id, Check { hint_id: "fresh-result".into(), status: CheckStatus::Checked, note: "Latest result is shown.".into() }).unwrap();
    let cached = prepare(&engine, source.path(), base, head);
    assert!(cached.cached.is_some());
    std::fs::remove_file(&config.codex_path).unwrap();
    assert_eq!(engine.analyze(cached.id, false).await.unwrap().id, report.id);
    drop(engine);
    let reopened = Engine::new(data.path().into(), Arc::new(NoApiAccess)).unwrap();
    assert_eq!(reopened.bootstrap().unwrap().workspace.reports[0].id, report.id);
    assert_eq!(reopened.session(&report.id).unwrap().checks[0].note, "Latest result is shown.");
}

#[tokio::test(flavor = "current_thread")]
async fn codex_language_and_custom_instructions_use_approved_stdin_with_unchanged_isolation() {
    for language in [Language::En, Language::Hu] {
        let expected = super::language_tests::localized_output(language, false);
        let (binary, config) = fixture_config("custom", &events_for(&expected));
        std::fs::write(binary.path().join("expected-instructions.txt"), analysis::SYSTEM_PROMPT).unwrap();
        std::fs::write(binary.path().join("expected-schema.txt"), analysis::schema().to_string()).unwrap();
        let data = tempfile::tempdir().unwrap(); let source = tempfile::tempdir().unwrap();
        let (base, head) = fixture(source.path());
        let engine = Engine::new(data.path().into(), Arc::new(NoApiAccess)).unwrap();
        engine.save_provider(config, None, false).unwrap();
        engine.save_language(language).unwrap();
        let project = engine.open_project(source.path().into()).unwrap();
        engine.save_instructions(Some(&project.id), InstructionSettings {
            testing_guidelines: "GLOBAL_GUIDELINE_MARKER: prefer representative checks.".into(),
            project_context: "PROJECT_CONTEXT_MARKER: prioritize checkout.".into(),
        }).unwrap();
        let preview = prepare(&engine, source.path(), base, head);
        std::fs::write(binary.path().join("expected-context.txt"), &preview.context).unwrap();
        assert!(preview.context.contains("customInstructions"));
        assert_eq!(serde_json::from_str::<serde_json::Value>(&preview.context).unwrap()["analysisLanguage"], serde_json::to_value(language).unwrap());
        let report = engine.analyze(preview.id, true).await.unwrap();
        assert_eq!(report.analysis_language, Some(language));
        assert_eq!(serde_json::to_value(report.analysis).unwrap(), serde_json::to_value(expected).unwrap());
    }
}

#[tokio::test(flavor = "current_thread")]
async fn codex_rejects_api_login_errors_malformed_or_tool_output_and_overflow() {
    for (mode, response, expected) in [
        ("api-auth", events(), "codex_auth"), ("signed-out", events(), "codex_auth"),
        ("failure", events(), "codex"), ("malformed", "not JSON".into(), "invalid_response"),
        ("tools", serde_json::json!({"type":"item.completed","item":{"type":"command_execution"}}).to_string(), "codex"),
        ("oversized", events(), "limit"),
    ] {
        let (_binary, config) = fixture_config(mode, &response);
        let data = tempfile::tempdir().unwrap(); let source = tempfile::tempdir().unwrap();
        let (base, head) = fixture(source.path());
        let engine = Engine::new(data.path().into(), Arc::new(NoApiAccess)).unwrap();
        engine.save_provider(config, None, false).unwrap();
        let prepared = prepare(&engine, source.path(), base, head);
        let error = engine.analyze(prepared.id, true).await.err().unwrap();
        assert_eq!(error.code, expected);
        assert!(!error.message.contains("fake-private-key"));
        assert!(engine.bootstrap().unwrap().workspace.reports.is_empty());
    }
}

#[tokio::test(flavor = "current_thread")]
async fn codex_cancellation_terminates_the_native_child() {
    let (binary, config) = fixture_config("delayed", &events());
    let data = tempfile::tempdir().unwrap(); let source = tempfile::tempdir().unwrap();
    let (base, head) = fixture(source.path());
    let engine = Arc::new(Engine::new(data.path().into(), Arc::new(NoApiAccess)).unwrap());
    engine.save_provider(config, None, false).unwrap();
    let prepared = prepare(&engine, source.path(), base, head);
    let running = engine.clone();
    let task = tokio::spawn(async move { running.analyze(prepared.id, true).await });
    tokio::time::timeout(Duration::from_secs(5), async { while !binary.path().join("started").exists() { tokio::time::sleep(Duration::from_millis(10)).await; } }).await.unwrap();
    engine.cancel().unwrap();
    assert_eq!(task.await.unwrap().err().unwrap().code, "cancelled");
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert!(!binary.path().join("finished").exists(), "A cancelled Codex process must not continue running");
    assert!(engine.bootstrap().unwrap().workspace.reports.is_empty());
}

#[test]
fn legacy_api_settings_and_reports_remain_readable() {
    let data = tempfile::tempdir().unwrap();
    std::fs::write(data.path().join("provider-v1.json"), r#"{"endpoint":"https://api.openai.com/v1/chat/completions","model":"retained-api-model","maxOutputTokens":3000}"#).unwrap();
    let migrated = Engine::new(data.path().into(), Arc::new(NoApiAccess)).unwrap().bootstrap().unwrap();
    assert_eq!(migrated.provider.kind, ProviderKind::CodexCli);
    assert_eq!(migrated.provider.model, "retained-api-model");
    assert!(migrated.provider.codex_model.is_empty());
    let legacy: ProviderConfig = serde_json::from_value(serde_json::json!({"endpoint":"https://api.openai.com/v1/chat/completions","model":"fixture","maxOutputTokens":3000})).unwrap();
    assert_eq!(legacy.kind, ProviderKind::OpenAiCompatible);
    let mut report = serde_json::to_value(Report { version: DATA_VERSION, id: "legacy".into(), project_id: "fixture".into(), project_name: "Fixture".into(), created_at: 0,
        selection: Selection { project_id: "fixture".into(), base: "base".into(), head: "head".into(), focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Cumulative },
        changes: ChangeSummary { base: "base".into(), head: "head".into(), changed_files: 1, included_files: 1, excluded_files: 0, truncated: false, commits: vec![] }, provider: legacy, analysis: output(), analysis_language: None, usage: None, commit_details: vec![], provenance: None }).unwrap();
    report["provider"].as_object_mut().unwrap().remove("kind");
    report["provider"].as_object_mut().unwrap().remove("codexPath");
    report["provider"].as_object_mut().unwrap().remove("codexModel");
    report["analysis"].as_object_mut().unwrap().remove("assessment");
    report["analysis"].as_object_mut().unwrap().remove("environmentChanges");
    assert_eq!(serde_json::from_value::<Report>(report).unwrap().provider.kind, ProviderKind::OpenAiCompatible);
    assert!(wardlight_core::codex::executable("relative-codex.exe").is_err());
    let absent = PathBuf::from(if cfg!(windows) { "Z:/wardlight-missing-codex.exe" } else { "/wardlight-missing-codex" });
    assert!(wardlight_core::codex::executable(&absent.to_string_lossy()).is_err());
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "Checks only the installed CLI version/help and cached ChatGPT sign-in; never starts analysis"]
async fn installed_codex_preflight_makes_no_model_request() {
    let status = wardlight_core::codex::status(&ProviderConfig::default()).await.unwrap();
    assert!(status.authenticated, "Use a ChatGPT-authenticated Codex installation for this opt-in check");
}
