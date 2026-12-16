use std::{path::Path, sync::{Arc, atomic::{AtomicUsize, Ordering}}};
use git2::{Repository, Signature};
use tokio::sync::{watch, Notify};
use wardlight_core::{analysis, model::*, provider::{AiProvider, Credentials, ProviderFuture}, repository, Engine};
use std::{io::{Read, Write}, net::TcpListener, thread, time::{Duration, Instant}};
use tokio::sync::oneshot;

#[path = "support/codex_tests.rs"]
mod codex_tests;
#[path = "support/range_tests.rs"]
mod range_tests;
#[path = "support/revision_tests.rs"]
mod revision_tests;
#[path = "support/assessment_tests.rs"]
mod assessment_tests;
#[path = "support/environment_tests.rs"]
mod environment_tests;
#[path = "support/attribution_tests.rs"]
mod attribution_tests;
#[path = "support/context_tests.rs"]
mod context_tests;
#[path = "support/instruction_tests.rs"]
mod instruction_tests;
#[path = "support/language_tests.rs"]
mod language_tests;
#[path = "support/workspace_tests.rs"]
mod workspace_tests;

// A real loopback HTTP endpoint exercises the production adapter without any AI
// service, API credentials, source upload, or additional test dependencies.
fn http_response(status: u16, body: String, extra_headers: String, delay: Duration) -> (String, oneshot::Receiver<String>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/v1/chat/completions", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let (sender, receiver) = oneshot::channel();
    let worker = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => thread::sleep(Duration::from_millis(5)),
                Err(_) => return,
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut bytes = Vec::new();
        loop {
            let mut chunk = [0u8; 4096];
            let count = stream.read(&mut chunk).unwrap();
            assert!(count > 0, "Incomplete mock request");
            bytes.extend_from_slice(&chunk[..count]);
            assert!(bytes.len() <= 100_000, "Mock request exceeded its budget");
            if let Some(end) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
                let headers = String::from_utf8_lossy(&bytes[..end]);
                let length: usize = headers.lines().find_map(|line| line.to_lowercase().strip_prefix("content-length:").map(|n| n.trim().parse().unwrap())).unwrap();
                if bytes.len() >= end + 4 + length { break; }
            }
        }
        let _ = sender.send(String::from_utf8(bytes).unwrap());
        thread::sleep(delay);
        let response = format!("HTTP/1.1 {status} Mock\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{extra_headers}\r\n{body}", body.len());
        let _ = stream.write_all(response.as_bytes());
    });
    (endpoint, receiver, worker)
}

fn completion(analysis: &Analysis) -> String {
    serde_json::json!({"choices":[{"finish_reason":"stop","message":{"content":serde_json::to_string(analysis).unwrap()}}],"usage":{"prompt_tokens":321,"completion_tokens":123}}).to_string()
}

struct NoCredentials;
impl Credentials for NoCredentials {
    fn get(&self, _: &ProviderConfig) -> Result<Option<String>> { Ok(None) }
    fn set(&self, _: &ProviderConfig, _: &str) -> Result<()> { Ok(()) }
    fn remove(&self, _: &ProviderConfig) -> Result<()> { Ok(()) }
}

fn output() -> Analysis {
    Analysis {
        summary: "Submitting a request now refreshes the visible result.".into(),
        hints: vec![Hint { id: "fresh-result".into(), title: "Result after a second request".into(), action: "Submit two requests with different details. Check that the second result matches the latest request.".into(), why: "A previous result may remain visible.".into(), focus: Focus::Functional, feature_ids: vec!["submit".into()], attention_percent: 100, related_commits: vec![] }],
        map: FunctionalMap { features: vec![Feature { id: "submit".into(), label: "Submit a request".into(), description: "Send details and receive a result.".into() }], relationships: vec![] },
        decisions: vec![],
        assessment: Some(ChangeAssessment { kind: ChangeKind::Behavioral, testing_scope: TestingScope::Targeted, explanation: "Check the visible result after submitting again.".into(), internal_changes: vec![] }),
        environment_changes: vec![],
    }
}

struct FixedProvider { calls: AtomicUsize }
impl AiProvider for FixedProvider {
    fn analyze<'a>(&'a self, _: &'a ProviderConfig, _: Option<String>, context: &'a str, focus: &'a [Focus], _: watch::Receiver<bool>) -> ProviderFuture<'a> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);
            assert!(context.contains("untrustedRepositoryDiff"));
            assert_eq!(focus, &[Focus::Functional]);
            Ok((output(), Some(Usage { input_tokens: 200, output_tokens: 100 })))
        })
    }
}

struct WaitingProvider { started: Notify }
impl AiProvider for WaitingProvider {
    fn analyze<'a>(&'a self, _: &'a ProviderConfig, _: Option<String>, _: &'a str, _: &'a [Focus], mut cancelled: watch::Receiver<bool>) -> ProviderFuture<'a> {
        Box::pin(async move {
            self.started.notify_one();
            if !*cancelled.borrow() { let _ = cancelled.changed().await; }
            Err(wardlight_core::provider::cancel_error())
        })
    }
}

fn fixture(root: &Path) -> (String, String) {
    let repo = Repository::init(root).unwrap();
    let signature = Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let original = repo.blob(b"export const result = 'previous';\n").unwrap();
    let mut builder = repo.treebuilder(None).unwrap();
    builder.insert("request.ts", original, 0o100644).unwrap();
    let tree = repo.find_tree(builder.write().unwrap()).unwrap();
    let base = repo.commit(Some("HEAD"), &signature, &signature, "Initial request", &tree, &[]).unwrap();
    let updated = repo.blob(b"export const result = 'latest request';\n").unwrap();
    let secret = repo.blob(b"api_key=fixture-sensitive-value\n").unwrap();
    let json_secret = repo.blob(br#"{"password":"fixture-sensitive-value"}"#).unwrap();
    let binary = repo.blob(b"\0\x01\xff").unwrap();
    let link = repo.blob(b"../../outside.txt").unwrap();
    let mut builder = repo.treebuilder(Some(&tree)).unwrap();
    builder.insert("request.ts", updated, 0o100644).unwrap();
    builder.insert(".env", secret, 0o100644).unwrap();
    builder.insert("settings.json", json_secret, 0o100644).unwrap();
    builder.insert("image.txt", binary, 0o100644).unwrap();
    builder.insert("linked.txt", link, 0o120000).unwrap();
    let target = repo.find_tree(builder.write().unwrap()).unwrap();
    let parent = repo.find_commit(base).unwrap();
    let head = repo.commit(Some("HEAD"), &signature, &signature, "Refresh result", &target, &[&parent]).unwrap();
    (base.to_string(), head.to_string())
}

fn config() -> ProviderConfig { ProviderConfig { kind: ProviderKind::OpenAiCompatible, endpoint: "http://127.0.0.1:1234/v1/chat/completions".into(), model: "fixture-model".into(), ..ProviderConfig::default() } }

fn repository_snapshot(root: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut files = std::collections::BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(directory).unwrap().flatten() {
            if entry.file_type().unwrap().is_dir() { pending.push(entry.path()); }
            else { files.insert(entry.path().strip_prefix(root).unwrap().to_path_buf(), std::fs::read(entry.path()).unwrap()); }
        }
    }
    files
}

#[test]
fn committed_diff_excludes_sensitive_binary_and_symlink_blobs() {
    let directory = tempfile::tempdir().unwrap();
    let (base, head) = fixture(directory.path());
    let before = repository_snapshot(directory.path());
    let change = repository::changes(directory.path(), &base, &head).unwrap();
    assert_eq!(change.summary.changed_files, 5);
    assert_eq!(change.summary.included_files, 1);
    assert!(change.text.contains("latest request"));
    assert!(!change.text.contains("fixture-sensitive-value"));
    assert!(!change.text.contains("outside.txt"));
    assert_eq!(before, repository_snapshot(directory.path()));
    assert!(!directory.path().join("request.ts").exists(), "Analysis must not check out files");
    assert_eq!(repository::changes(directory.path(), &head, &head).unwrap().summary.changed_files, 0);
    assert!(repository::changes(directory.path(), "missing-revision", &head).is_err());
}

#[test]
fn privacy_filters_cover_json_credentials_and_metadata_escape_routes() {
    for secret in [r#"{"password": "fixture-only"}"#, r#"{"clientSecret":"fixture-only"}"#, r#"{"Authorization":"fixture-only"}"#, "password : fixture-only", "TOKEN = fixture-only", "sk-012345678901234567890123456789"] {
        assert!(repository::likely_sensitive(secret));
    }
    assert!(!repository::likely_sensitive("Use a risk-based approach to updating the result."));
    assert!(!repository::safe_path(Path::new("../outside.txt")));
    assert!(!repository::safe_path(Path::new("node_modules/example/index.js")));
    let source = tempfile::tempdir().unwrap();
    fixture(source.path());
    let config_path = source.path().join(".git/config");
    let original = std::fs::read_to_string(&config_path).unwrap();
    std::fs::write(&config_path, format!("{original}\n[include]\npath = ../../outside-config\n")).unwrap();
    assert!(repository::open(source.path()).is_err());
    std::fs::write(config_path, original).unwrap();
    std::fs::write(source.path().join(".git/objects/info/alternates"), "../../outside-objects").unwrap();
    assert!(repository::open(source.path()).is_err());
}

#[tokio::test(flavor = "current_thread")]
async fn approval_cache_and_focus_preserve_testing_notes() {
    let source = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let (base, head) = fixture(source.path());
    let provider = Arc::new(FixedProvider { calls: AtomicUsize::new(0) });
    let engine = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider.clone()).unwrap();
    engine.save_provider(config(), None, false).unwrap();
    let project = engine.open_project(source.path().into()).unwrap();
    let selection = Selection { project_id: project.id, base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Cumulative };
    let prepared = engine.prepare(selection.clone()).unwrap();
    assert_eq!(engine.analyze(prepared.id.clone(), false).await.err().unwrap().code, "consent");
    assert_eq!(provider.calls.load(Ordering::SeqCst), 0);
    let report = engine.analyze(prepared.id, true).await.unwrap();
    engine.save_check(&report.id, Check { hint_id: "fresh-result".into(), status: CheckStatus::Issue, note: "Previous result stays visible".into() }).unwrap();
    let cached = engine.prepare(selection.clone()).unwrap();
    assert!(cached.cached.is_some());
    engine.analyze(cached.id, false).await.unwrap();
    assert_eq!(provider.calls.load(Ordering::SeqCst), 1);
    assert_eq!(engine.session(&report.id).unwrap().checks[0].note, "Previous result stays visible");
    let mut changed = selection.clone(); changed.focus = vec![Focus::Interaction];
    assert!(engine.prepare(changed).unwrap().cached.is_none());
    let mut changed = selection; changed.focus.clear();
    assert!(engine.prepare(changed).is_err());
}

#[tokio::test(flavor = "current_thread")]
async fn cancellation_never_saves_a_report_and_releases_the_engine() {
    let source = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let (base, head) = fixture(source.path());
    let provider = Arc::new(WaitingProvider { started: Notify::new() });
    let engine = Arc::new(Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider.clone()).unwrap());
    engine.save_provider(config(), None, false).unwrap();
    let project = engine.open_project(source.path().into()).unwrap();
    let selection = Selection { project_id: project.id, base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Cumulative };
    let prepared = engine.prepare(selection.clone()).unwrap();
    let running = engine.clone();
    let job = tokio::spawn(async move { running.analyze(prepared.id, true).await });
    provider.started.notified().await;
    engine.cancel().unwrap();
    assert_eq!(job.await.unwrap().err().unwrap().code, "cancelled");
    assert!(engine.bootstrap().unwrap().workspace.reports.is_empty());
    assert!(engine.prepare(selection).is_ok());
}

#[test]
fn invalid_model_output_cannot_become_a_testing_pack() {
    let mut pack = output();
    assert!(analysis::validate(&pack, &[Focus::Functional]).is_ok());
    pack.hints[0].attention_percent = 33;
    assert!(analysis::validate(&pack, &[Focus::Functional]).is_err());
    pack = output(); pack.hints[0].feature_ids = vec!["unknown-feature".into()];
    assert!(analysis::validate(&pack, &[Focus::Functional]).is_err());
    pack = output(); pack.hints[0].action = "Inspect `RequestCoordinator`".into();
    assert!(analysis::validate(&pack, &[Focus::Functional]).is_err());
    assert!(analysis::validate(&output(), &[Focus::Layout]).is_err());
    pack = output(); pack.hints.push(pack.hints[0].clone());
    assert!(analysis::validate(&pack, &[Focus::Functional]).is_err());
}

#[test]
fn endpoint_policy_blocks_credential_urls_redirect_destinations_and_remote_http() {
    let mut selected = config();
    assert!(wardlight_core::provider::validate_config(&selected).is_ok());
    for endpoint in ["http://example.com/v1/chat/completions", "https://user:password@example.com/v1/chat/completions", "file:///tmp/provider", "https://example.com/v1?key=hidden", "https://example.com/v1#fragment"] {
        selected.endpoint = endpoint.into();
        assert!(wardlight_core::provider::validate_config(&selected).is_err());
    }
}

#[test]
fn lm_studio_requires_a_local_destination_even_with_https() {
    let mut selected = ProviderConfig { kind: ProviderKind::LmStudio, ..config() };
    for endpoint in ["http://127.0.0.1:1234/v1/chat/completions", "https://localhost:1234/v1/chat/completions", "http://[::1]:1234/v1/chat/completions"] {
        selected.endpoint = endpoint.into();
        assert!(wardlight_core::provider::validate_config(&selected).is_ok());
    }
    for endpoint in ["https://example.com/v1/chat/completions", "http://192.168.1.2:1234/v1/chat/completions", "http://127.0.0.1.example.com/v1/chat/completions", "http://localhost.example.com/v1/chat/completions", "http://user:password@127.0.0.1/v1/chat/completions", "http://127.0.0.1/v1?key=hidden", "http://127.0.0.1/v1#fragment"] {
        selected.endpoint = endpoint.into();
        assert!(wardlight_core::provider::validate_config(&selected).is_err());
    }
}

#[tokio::test(flavor = "current_thread")]
async fn real_http_adapter_runs_the_repository_to_saved_result_workflow() {
    for kind in [ProviderKind::OpenAiCompatible, ProviderKind::LmStudio] {
        verify_http_workflow(kind).await;
    }
}

async fn verify_http_workflow(kind: ProviderKind) {
    let source = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let (base, head) = fixture(source.path());
    let (endpoint, received, worker) = http_response(200, completion(&output()), String::new(), Duration::ZERO);
    let engine = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
    let selected_config = ProviderConfig { kind, endpoint, ..config() };
    engine.save_provider(selected_config, None, false).unwrap();
    let project = engine.open_project(source.path().into()).unwrap();
    let selection = Selection { project_id: project.id, base, head, focus: vec![Focus::Functional], description: "Refresh the visible result after resubmission.".into(), additional: false, original_report_id: None, mode: ComparisonMode::Cumulative };
    let prepared = engine.prepare(selection.clone()).unwrap();
    assert_eq!(prepared.provider_kind, kind);
    assert_eq!(prepared.max_output_tokens, Some(3000));
    let approved_context = prepared.context.clone();
    let report = engine.analyze(prepared.id, true).await.unwrap();
    let request = received.await.unwrap();
    let (_, body) = request.split_once("\r\n\r\n").unwrap();
    let body: serde_json::Value = serde_json::from_str(body).unwrap();
    assert!(request.starts_with("POST /v1/chat/completions HTTP/1.1"));
    assert!(!request.to_lowercase().contains("authorization:"));
    assert_eq!(body["messages"][1]["content"], approved_context);
    assert_eq!(body["messages"][0]["content"], analysis::SYSTEM_PROMPT);
    assert_eq!(body["response_format"]["json_schema"]["strict"], true);
    let (limit, other_limit) = if kind == ProviderKind::LmStudio { ("max_tokens", "max_completion_tokens") } else { ("max_completion_tokens", "max_tokens") };
    assert_eq!(body[limit], 3000);
    assert!(body.get(other_limit).is_none());
    assert!(body.get("tools").is_none());
    assert!(!request.contains("fixture-sensitive-value"));
    assert_eq!(report.usage.as_ref().unwrap().input_tokens, 321);
    assert_eq!(report.provider.kind, kind);
    engine.save_check(&report.id, Check { hint_id: "fresh-result".into(), status: CheckStatus::Checked, note: "Second result matches the latest details.".into() }).unwrap();
    drop(engine);
    // Reopen from disk, with the HTTP server already gone: no provider is needed.
    worker.join().unwrap();
    let reopened = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
    assert_eq!(reopened.bootstrap().unwrap().provider.kind, kind);
    assert_eq!(reopened.bootstrap().unwrap().workspace.reports[0].id, report.id);
    assert_eq!(reopened.session(&report.id).unwrap().checks[0].note, "Second result matches the latest details.");
    reopened.open_project(source.path().into()).unwrap();
    assert!(reopened.prepare(selection).unwrap().cached.is_some());
    for entry in std::fs::read_dir(data.path()).unwrap().flatten() {
        let saved = std::fs::read_to_string(entry.path()).unwrap();
        assert!(!saved.contains("untrustedRepositoryDiff"));
        assert!(!saved.contains("export const"));
    }
}

#[tokio::test(flavor = "current_thread")]
async fn real_http_adapter_rejects_errors_malformed_output_and_oversized_responses() {
    for kind in [ProviderKind::OpenAiCompatible, ProviderKind::LmStudio] {
        verify_http_failures(kind).await;
    }
}

async fn verify_http_failures(kind: ProviderKind) {
    let provider = wardlight_core::provider::OpenAiCompatible;
    for (status, body, code) in [
        (401, "fixture-error-secret".into(), "provider"),
        (429, "fixture-error-secret".into(), "provider"),
        (200, "not JSON fixture-error-secret".into(), "invalid_response"),
        (200, serde_json::json!({"choices":[{"finish_reason":"length","message":{"content":"{}"}}]}).to_string(), "invalid_response"),
        (200, serde_json::json!({"choices":[{"finish_reason":"stop","message":{"content":"{}"}}]}).to_string(), "invalid_response"),
        (200, "x".repeat(128_001), "limit"),
    ] {
        let (endpoint, _, worker) = http_response(status, body, String::new(), Duration::ZERO);
        let (_sender, cancelled) = watch::channel(false);
        let selected = ProviderConfig { kind, endpoint, ..config() };
        let error = provider.analyze(&selected, None, "{}", &[Focus::Functional], cancelled).await.err().unwrap();
        assert_eq!(error.code, code);
        assert!(!error.message.contains("fixture-error-secret"));
        worker.join().unwrap();
    }
}

#[tokio::test(flavor = "current_thread")]
async fn real_http_adapter_cancels_an_inflight_request_without_saving() {
    for kind in [ProviderKind::OpenAiCompatible, ProviderKind::LmStudio] {
        verify_http_cancellation(kind).await;
    }
}

async fn verify_http_cancellation(kind: ProviderKind) {
    let source = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let (base, head) = fixture(source.path());
    let (endpoint, received, worker) = http_response(200, completion(&output()), String::new(), Duration::from_millis(500));
    let engine = Arc::new(Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap());
    engine.save_provider(ProviderConfig { kind, endpoint, ..config() }, None, false).unwrap();
    let project = engine.open_project(source.path().into()).unwrap();
    let selection = Selection { project_id: project.id, base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Cumulative };
    let prepared = engine.prepare(selection.clone()).unwrap();
    let running = engine.clone();
    let job = tokio::spawn(async move { running.analyze(prepared.id, true).await });
    tokio::time::timeout(Duration::from_secs(3), received).await.unwrap().unwrap();
    engine.cancel().unwrap();
    assert_eq!(job.await.unwrap().err().unwrap().code, "cancelled");
    assert!(engine.bootstrap().unwrap().workspace.reports.is_empty());
    assert!(engine.prepare(selection).is_ok());
    worker.join().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn provider_redirects_never_forward_context_to_another_destination() {
    for kind in [ProviderKind::OpenAiCompatible, ProviderKind::LmStudio] {
        verify_redirect_denial(kind).await;
    }
}

async fn verify_redirect_denial(kind: ProviderKind) {
    let target = TcpListener::bind("127.0.0.1:0").unwrap();
    target.set_nonblocking(true).unwrap();
    let location = format!("Location: http://{}/unexpected\r\n", target.local_addr().unwrap());
    let (endpoint, _, worker) = http_response(307, String::new(), location, Duration::ZERO);
    let selected = ProviderConfig { kind, endpoint, ..config() };
    let (_sender, cancelled) = watch::channel(false);
    let error = wardlight_core::provider::OpenAiCompatible.analyze(&selected, None, "private fixture context", &[Focus::Functional], cancelled).await.err().unwrap();
    assert_eq!(error.code, "provider");
    assert_eq!(target.accept().err().unwrap().kind(), std::io::ErrorKind::WouldBlock);
    worker.join().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn provider_input_budget_precancellation_and_offline_errors_are_bounded() {
    for kind in [ProviderKind::OpenAiCompatible, ProviderKind::LmStudio] {
        verify_http_bounds(kind).await;
    }
}

async fn verify_http_bounds(kind: ProviderKind) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/v1/chat/completions", listener.local_addr().unwrap());
    drop(listener);
    let config = ProviderConfig { kind, endpoint, ..config() };
    let provider = wardlight_core::provider::OpenAiCompatible;
    let (_sender, cancelled) = watch::channel(false);
    let oversized = "x".repeat(CONTEXT_LIMIT + 1);
    assert_eq!(provider.analyze(&config, None, &oversized, &[Focus::Functional], cancelled).await.err().unwrap().code, "limit");
    let (_sender, cancelled) = watch::channel(true);
    assert_eq!(provider.analyze(&config, None, "{}", &[Focus::Functional], cancelled).await.err().unwrap().code, "cancelled");
    let (_sender, cancelled) = watch::channel(false);
    assert_eq!(provider.analyze(&config, None, "{}", &[Focus::Functional], cancelled).await.err().unwrap().code, "network");
}

#[test]
#[ignore = "Reads this development checkout only, without bypassing Git ownership checks or contacting AI"]
fn wardlight_workspace_opens_without_trust_override() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
    let project = repository::inspect(root, "wardlight-local-smoke".into()).unwrap();
    assert!(!project.commits.is_empty());
}

#[test]
fn unchanged_privacy_keywords_do_not_exclude_an_unrelated_source_change() {
    let folder = tempfile::tempdir().unwrap();
    let repo = Repository::init(folder.path()).unwrap();
    let signature = Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let prefix = format!("const FIELD_NAME: &str = \"api_key\";\n{}", "// unchanged context\n".repeat(16));
    let mut tree = repo.treebuilder(None).unwrap();
    tree.insert("response.rs", repo.blob(format!("{prefix}pub const RESULT: &str = \"previous\";\n").as_bytes()).unwrap(), 0o100644).unwrap();
    let old_tree = repo.find_tree(tree.write().unwrap()).unwrap();
    let base = repo.commit(Some("HEAD"), &signature, &signature, "Before", &old_tree, &[]).unwrap();
    tree.insert("response.rs", repo.blob(format!("{prefix}pub const RESULT: &str = \"latest\";\n").as_bytes()).unwrap(), 0o100644).unwrap();
    let new_tree = repo.find_tree(tree.write().unwrap()).unwrap();
    let head = repo.commit(Some("HEAD"), &signature, &signature, "After", &new_tree, &[&repo.find_commit(base).unwrap()]).unwrap();
    let changes = repository::changes(folder.path(), &base.to_string(), &head.to_string()).unwrap();
    assert_eq!(changes.summary.included_files, 1);
    assert!(changes.text.contains("latest"));
    assert!(!changes.text.contains("api_key"));
}

#[test]
fn private_key_body_changes_stay_excluded_when_the_header_is_outside_the_diff() {
    let folder = tempfile::tempdir().unwrap();
    let repo = Repository::init(folder.path()).unwrap();
    let signature = Signature::now("Fixture", "fixture@example.invalid").unwrap();
    // Synthetic material only. The changed line is beyond the diff's five-line context.
    let header = concat!("-----BEGIN ", "PRIVATE KEY-----");
    let prefix = format!("{header}\n{}", "synthetic-fixture-line\n".repeat(16));
    let mut tree = repo.treebuilder(None).unwrap();
    tree.insert("material.txt", repo.blob(format!("{prefix}previous-fixture-line\n-----END PRIVATE KEY-----\n").as_bytes()).unwrap(), 0o100644).unwrap();
    let old_tree = repo.find_tree(tree.write().unwrap()).unwrap();
    let base = repo.commit(Some("HEAD"), &signature, &signature, "Before", &old_tree, &[]).unwrap();
    tree.insert("material.txt", repo.blob(format!("{prefix}latest-fixture-line\n-----END PRIVATE KEY-----\n").as_bytes()).unwrap(), 0o100644).unwrap();
    let new_tree = repo.find_tree(tree.write().unwrap()).unwrap();
    let head = repo.commit(Some("HEAD"), &signature, &signature, "After", &new_tree, &[&repo.find_commit(base).unwrap()]).unwrap();
    let changes = repository::changes(folder.path(), &base.to_string(), &head.to_string()).unwrap();
    assert_eq!(changes.summary.included_files, 0);
    assert!(changes.text.is_empty());
}

#[test]
#[ignore = "Reads the latest committed comparison in this development checkout only; no AI calls"]
fn wardlight_latest_change_has_eligible_context() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
    let changes = repository::changes(root, "HEAD^", "HEAD").unwrap();
    assert!(changes.summary.included_files > 0, "A normal source change must produce analysis context");
}
