use super::*;

fn source_pair(root: &Path, file: &str, before: &str, after: &str, role: bool) -> (String, String) {
    let repo = Repository::init(root).unwrap();
    let signature = Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let mut tree = repo.treebuilder(None).unwrap();
    tree.insert(file, repo.blob(before.as_bytes()).unwrap(), 0o100644).unwrap();
    if role { tree.insert("client.ts", repo.blob(b"import { tracker } from '@unlisted/new-sdk';\nexport function recordPurchase() {\n  tracker.record('purchase_completed');\n  return 'ok';\n}\n").unwrap(), 0o100644).unwrap(); }
    let old_tree = repo.find_tree(tree.write().unwrap()).unwrap();
    let base = repo.commit(Some("HEAD"), &signature, &signature, "Before", &old_tree, &[]).unwrap();
    tree.insert(file, repo.blob(after.as_bytes()).unwrap(), 0o100644).unwrap();
    if role { tree.insert("client.ts", repo.blob(b"import { tracker } from '@unlisted/new-sdk';\nexport function recordPurchase() {\n  tracker.record('purchase_completed');\n  return 'recorded';\n}\n").unwrap(), 0o100644).unwrap(); }
    let new_tree = repo.find_tree(tree.write().unwrap()).unwrap();
    let head = repo.commit(Some("HEAD"), &signature, &signature, "After", &new_tree, &[&repo.find_commit(base).unwrap()]).unwrap();
    (base.to_string(), head.to_string())
}

fn find_line(context: &str, origin: char, contains: &str) -> u32 {
    let value: serde_json::Value = serde_json::from_str(context).unwrap();
    value["untrustedRepositoryDiff"].as_str().unwrap().lines().find_map(|line| {
        let (index, body) = line.strip_prefix('[')?.split_once("] ")?;
        (body.starts_with(origin) && body.contains(contains)).then(|| index.parse().unwrap())
    }).expect("Fixture line must be in approved context")
}

fn information_only() -> Analysis {
    let mut pack = output(); pack.hints.clear(); pack.map = FunctionalMap::default();
    let assessment = pack.assessment.as_mut().unwrap();
    assessment.kind = ChangeKind::Uncertain; assessment.testing_scope = TestingScope::None;
    assessment.explanation = "A declared requirement changed. No specific user-facing check is established by the available context.".into();
    pack.summary = "A dependency or environment declaration changed.".into();
    pack
}

fn notice(context: &str, kind: EnvironmentKind, name: &str, previous: &str, current: &str) -> EnvironmentChange {
    let before = find_line(context, '-', previous); let after = find_line(context, '+', current);
    EnvironmentChange { kind, name: name.into(), previous: Some(previous.into()), current: Some(current.into()),
        role: String::new(), summary: "The declared version changed; its concrete user-facing effect is not established by the available context.".into(),
        hint_ids: vec![], commit_indexes: vec![1],
        evidence: NoticeEvidence { name_line: before, before_line: Some(before), after_line: Some(after), role_lines: vec![] } }
}

struct ScriptedProvider(std::sync::Mutex<Option<Analysis>>);
impl AiProvider for ScriptedProvider {
    fn analyze<'a>(&'a self, _: &'a ProviderConfig, _: Option<String>, _: &'a str, _: &'a [Focus], _: watch::Receiver<bool>) -> ProviderFuture<'a> {
        Box::pin(async move { Ok((self.0.lock().unwrap().take().expect("Exactly one request"), None)) })
    }
}

#[tokio::test(flavor = "current_thread")]
async fn arbitrary_dependency_names_and_platform_requirements_are_evidence_checked() {
    for name in ["@unlisted/new-sdk", "org.unlisted:another-library", "IPHONEOS_DEPLOYMENT_TARGET"] {
        let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
        let platform = name == "IPHONEOS_DEPLOYMENT_TARGET";
        let (file, before, after) = if platform { ("project.pbxproj", "IPHONEOS_DEPLOYMENT_TARGET = 26.0;\n".into(), "IPHONEOS_DEPLOYMENT_TARGET = 27.0;\n".into()) }
            else if name.contains(':') { ("build.gradle", format!("implementation(\"{name}:1.0.0\")\n"), format!("implementation(\"{name}:2.0.0\")\n")) }
            else { ("package.json", serde_json::json!({"dependencies":{(name):"1.0.0"}}).to_string(), serde_json::json!({"dependencies":{(name):"2.0.0"}}).to_string()) };
        let (base, head) = source_pair(source.path(), file, &before, &after, false);
        let snapshot = repository_snapshot(source.path());
        let provider = Arc::new(ScriptedProvider(std::sync::Mutex::new(None)));
        let engine = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider.clone()).unwrap();
        let project = engine.open_project(source.path().into()).unwrap();
        let selection = Selection { project_id: project.id, base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Commits };
        let prepared = engine.prepare(selection.clone()).unwrap();
        let mut pack = information_only();
        pack.environment_changes.push(notice(&prepared.context, if platform { EnvironmentKind::Platform } else { EnvironmentKind::Dependency }, if platform { "Minimum supported iOS version" } else { name }, if platform { "26.0" } else { "1.0.0" }, if platform { "27.0" } else { "2.0.0" }));
        *provider.0.lock().unwrap() = Some(pack);
        let report = engine.analyze(prepared.id, true).await.unwrap();
        assert!(report.analysis.hints.is_empty()); assert!(report.analysis.map.features.is_empty());
        assert!(engine.prepare(selection.clone()).unwrap().cached.is_some());
        drop(engine);
        let reopened = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider).unwrap();
        assert_eq!(reopened.bootstrap().unwrap().workspace.reports[0].analysis.environment_changes[0].name, report.analysis.environment_changes[0].name);
        reopened.open_project(source.path().into()).unwrap();
        assert!(reopened.prepare(selection).unwrap().cached.is_some());
        assert_eq!(repository_snapshot(source.path()), snapshot);
    }
}

#[tokio::test(flavor = "current_thread")]
async fn known_role_can_link_one_check_through_the_local_http_provider() {
    let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
    let (base, head) = source_pair(source.path(), "package.json", "{\"dependencies\":{\"@unlisted/new-sdk\":\"1.0.0\"}}", "{\"dependencies\":{\"@unlisted/new-sdk\":\"2.0.0\"}}", true);
    let preview_engine = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
    let project = preview_engine.open_project(source.path().into()).unwrap();
    let selection = Selection { project_id: project.id, base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Commits };
    let context = preview_engine.prepare(selection.clone()).unwrap().context;
    let mut pack = output(); pack.assessment.as_mut().unwrap().testing_scope = TestingScope::Sanity;
    pack.summary = "Purchase reporting uses an updated external component.".into();
    pack.assessment.as_mut().unwrap().explanation = "One purchase reporting check is justified by the identified integration.".into();
    pack.hints[0].title = "Event after a completed purchase".into();
    pack.hints[0].action = "Complete one purchase. Check that it appears once in the approved event viewer.".into();
    pack.hints[0].why = "Purchase reporting uses the updated component.".into();
    pack.map.features[0].label = "Complete a purchase".into(); pack.map.features[0].description = "Record a completed purchase.".into();
    let mut update = notice(&context, EnvironmentKind::Dependency, "@unlisted/new-sdk", "1.0.0", "2.0.0");
    update.role = "Purchase event reporting".into(); update.summary = "The component used for reporting completed purchases was updated. Its upstream behavior changes have not been established.".into();
    update.hint_ids = vec![pack.hints[0].id.clone()];
    update.evidence.role_lines = vec![find_line(&context, ' ', "import { tracker }"), find_line(&context, ' ', "tracker.record")];
    pack.environment_changes.push(update);
    let (endpoint, received, worker) = http_response(200, completion(&pack), String::new(), Duration::ZERO);
    let engine = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
    engine.save_provider(ProviderConfig { kind: ProviderKind::LmStudio, endpoint, ..config() }, None, false).unwrap();
    engine.open_project(source.path().into()).unwrap();
    let prepared = engine.prepare(selection).unwrap();
    assert_eq!(prepared.context, context);
    let report = engine.analyze(prepared.id, true).await.unwrap();
    assert_eq!(report.analysis.environment_changes[0].hint_ids.len(), 1);
    let request = received.await.unwrap(); assert!(!request.contains("authorization:"));
    assert!(!serde_json::to_string(&report).unwrap().contains("tracker.record"));
    worker.join().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn fabricated_names_versions_provenance_and_unsupported_role_checks_are_rejected() {
    for invalid in ["name", "version", "line", "commit", "role", "count"] {
        let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
        let (base, head) = source_pair(source.path(), "package.json", "{\"dependencies\":{\"@unlisted/new-sdk\":\"1.0.0\"}}", "{\"dependencies\":{\"@unlisted/new-sdk\":\"2.0.0\"}}", false);
        let provider = Arc::new(ScriptedProvider(std::sync::Mutex::new(None)));
        let engine = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider.clone()).unwrap();
        let project = engine.open_project(source.path().into()).unwrap();
        let prepared = engine.prepare(Selection { project_id: project.id, base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Commits }).unwrap();
        let mut pack = information_only();
        let mut update = notice(&prepared.context, EnvironmentKind::Dependency, "@unlisted/new-sdk", "1.0.0", "2.0.0");
        match invalid {
            "name" => update.name = "invented-sdk".into(),
            "version" => update.current = Some("9.9.9".into()),
            "line" => update.evidence.after_line = Some(9999),
            "commit" => update.commit_indexes.clear(),
            "role" => { pack = output(); update.hint_ids = vec![pack.hints[0].id.clone()]; },
            "count" => pack.environment_changes = vec![update.clone(); 3],
            _ => unreachable!(),
        }
        pack.environment_changes.push(update);
        *provider.0.lock().unwrap() = Some(pack);
        assert_eq!(engine.analyze(prepared.id, true).await.err().unwrap().code, "invalid_response");
        assert!(engine.bootstrap().unwrap().workspace.reports.is_empty());
    }
}

#[test]
fn lock_projections_hide_urls_and_transitive_npm_noise_and_fail_closed() {
    for swift in [false, true] {
        let source = tempfile::tempdir().unwrap();
        let file = if swift { "Package.resolved" } else { "package-lock.json" };
        let content = |version: &str| if swift { serde_json::json!({"version":3,"pins":[{"identity":"arbitrary-sdk","kind":"remoteSourceControl","location":"https://private.invalid/project.git","state":{"version":version,"revision":"fixture-revision"}}],"unusedPadding":"x".repeat(140_000)}).to_string() }
            else { serde_json::json!({"lockfileVersion":3,"packages":{"":{"dependencies":{"arbitrary-sdk":"*"}},"node_modules/arbitrary-sdk":{"version":version,"resolved":"https://private.invalid/package.tgz","integrity":"fixture-integrity"},"node_modules/transitive-only":{"version":version}}}).to_string() };
        let (base, head) = source_pair(source.path(), file, &content("1.0.0"), &content("2.0.0"), false);
        let changes = repository::changes(source.path(), &base, &head).unwrap();
        assert_eq!(changes.summary.included_files, 1);
        assert!(changes.text.contains("arbitrary-sdk")); assert!(changes.text.contains("1.0.0")); assert!(changes.text.contains("2.0.0"));
        assert!(!changes.text.contains("private.invalid")); assert!(!changes.text.contains("transitive-only")); assert!(!changes.text.contains("integrity"));
    }
    let source = tempfile::tempdir().unwrap();
    let (base, head) = source_pair(source.path(), "package-lock.json", "malformed https://private.invalid/before", "malformed https://private.invalid/after", false);
    let changes = repository::changes(source.path(), &base, &head).unwrap();
    assert_eq!(changes.summary.included_files, 0); assert!(changes.text.is_empty());
    assert!(!repository::safe_path(Path::new("PACKAGE-LOCK.JSON")));
}

#[test]
fn private_xml_values_remain_excluded_when_the_key_is_outside_the_hunk() {
    let source = tempfile::tempdir().unwrap();
    let prefix = format!("\u{feff}<Project>\n<cfg:Password>fixture-only</cfg:Password>\n{}", "<!-- padding -->\n".repeat(15));
    let (base, head) = source_pair(source.path(), "project.csproj", &format!("{prefix}<TargetFramework>net8.0</TargetFramework>\n</Project>"), &format!("{prefix}<TargetFramework>net9.0</TargetFramework>\n</Project>"), false);
    let changes = repository::changes(source.path(), &base, &head).unwrap();
    assert_eq!(changes.summary.included_files, 0); assert!(changes.text.is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn declaration_values_cannot_be_borrowed_from_other_dependencies_or_requirements() {
    for (file, before, after, kind, name, old, new) in [
        ("package.json", r#"{"dependencies":{"wanted":"1.0.0","other":"9.0.0"}}"#, r#"{"dependencies":{"wanted":"2.0.0","other":"10.0.0"}}"#, EnvironmentKind::Dependency, "wanted", "9.0.0", "10.0.0"),
        ("package.json", "{\n\"wanted\": \"1.0.0\",\n\"other\": \"9.0.0\"\n}", "{\n\"wanted\": \"2.0.0\",\n\"other\": \"10.0.0\"\n}", EnvironmentKind::Dependency, "wanted", "1.0.0", "10.0.0"),
        ("project.pbxproj", "APP_MINIMUM = 12.0;\nTEST_MINIMUM = 16.0;\n", "APP_MINIMUM = 13.0;\nTEST_MINIMUM = 17.0;\n", EnvironmentKind::Platform, "Minimum supported OS", "12.0", "17.0"),
        ("project.pbxproj", "APP_MINIMUM = 12.0; TEST_MINIMUM = 16.0;\n", "APP_MINIMUM = 13.0; TEST_MINIMUM = 17.0;\n", EnvironmentKind::Platform, "Minimum supported OS", "12.0", "17.0"),
        ("package.json", r#"{"engines":{"node":"16","npm":"8"}}"#, r#"{"engines":{"node":"18","npm":"9"}}"#, EnvironmentKind::Runtime, "Node requirement", "16", "9"),
        ("project.csproj", "<Project><MinimumOS>12.0</MinimumOS><TestOS>16.0</TestOS></Project>", "<Project><MinimumOS>13.0</MinimumOS><TestOS>17.0</TestOS></Project>", EnvironmentKind::Platform, "Minimum supported OS", "12.0", "17.0"),
    ] {
        let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
        let (base, head) = source_pair(source.path(), file, before, after, false);
        let provider = Arc::new(ScriptedProvider(std::sync::Mutex::new(None)));
        let engine = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider.clone()).unwrap();
        let project = engine.open_project(source.path().into()).unwrap();
        let prepared = engine.prepare(Selection { project_id: project.id, base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Commits }).unwrap();
        let mut update = notice(&prepared.context, kind, name, old, new);
        if kind == EnvironmentKind::Dependency { update.evidence.name_line = find_line(&prepared.context, '-', "wanted"); }
        let mut pack = information_only(); pack.environment_changes.push(update);
        *provider.0.lock().unwrap() = Some(pack);
        assert_eq!(engine.analyze(prepared.id, true).await.err().unwrap().code, "invalid_response", "{file}: {old} -> {new}");
        assert!(engine.bootstrap().unwrap().workspace.reports.is_empty());
    }
}

#[tokio::test(flavor = "current_thread")]
async fn literal_and_multiline_declarations_remain_valid_without_proving_functional_impact() {
    for (file, before, after, kind, name, old, new) in [
        ("package.json", r#"{"dependencies":{"wanted":"1.0.0","other":"9.0.0"}}"#, r#"{"dependencies":{"wanted":"2.0.0","other":"10.0.0"}}"#, EnvironmentKind::Dependency, "wanted", "1.0.0", "2.0.0"),
        ("package.json", "{\n\"wanted\": {\n\"version\": \"1.0.0\"\n},\n\"other\": {\n\"version\": \"9.0.0\"\n}\n}", "{\n\"wanted\": {\n\"version\": \"2.0.0\"\n},\n\"other\": {\n\"version\": \"10.0.0\"\n}\n}", EnvironmentKind::Dependency, "wanted", "1.0.0", "2.0.0"),
        ("Cargo.toml", "wanted = \"1.0.0\"\n", "wanted = \"2.0.0\"\n", EnvironmentKind::Dependency, "wanted", "1.0.0", "2.0.0"),
        ("Cargo.toml", "wanted = { version = \"1.0.0\", features = [\"std\"] } # runtime\n", "wanted = { version = \"2.0.0\", features = [\"std\"] } # runtime\n", EnvironmentKind::Dependency, "wanted", "1.0.0", "2.0.0"),
        ("project.csproj", "<Project><PackageReference Include=\"wanted\" Version=\"1.0.0\" /></Project>", "<Project><PackageReference Include=\"wanted\" Version=\"2.0.0\" /></Project>", EnvironmentKind::Dependency, "wanted", "1.0.0", "2.0.0"),
        ("project.csproj", "<Project><MinimumOS>12.0</MinimumOS><TestOS>16.0</TestOS></Project>", "<Project><MinimumOS>13.0</MinimumOS><TestOS>17.0</TestOS></Project>", EnvironmentKind::Platform, "Minimum supported OS", "12.0", "13.0"),
        (".nvmrc", "18\n", "20\n", EnvironmentKind::Runtime, "Node requirement", "18", "20"),
    ] {
        let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
        let (base, head) = source_pair(source.path(), file, before, after, false);
        let provider = Arc::new(ScriptedProvider(std::sync::Mutex::new(None)));
        let engine = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider.clone()).unwrap();
        let project = engine.open_project(source.path().into()).unwrap();
        let prepared = engine.prepare(Selection { project_id: project.id, base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Commits }).unwrap();
        let mut update = notice(&prepared.context, kind, name, old, new);
        if kind == EnvironmentKind::Dependency {
            let context: serde_json::Value = serde_json::from_str(&prepared.context).unwrap();
            update.evidence.name_line = context["untrustedRepositoryDiff"].as_str().unwrap().lines().find_map(|line| {
                let (index, body) = line.strip_prefix('[')?.split_once("] ")?;
                (body.starts_with([' ', '-', '+']) && body.contains(name)).then(|| index.parse().unwrap())
            }).unwrap();
        }
        let mut pack = information_only(); pack.environment_changes.push(update);
        *provider.0.lock().unwrap() = Some(pack);
        assert!(engine.analyze(prepared.id, true).await.is_ok(), "{file}");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn complete_net_evidence_rejects_intermediate_or_reverted_environment_versions() {
    for reverted in [false, true] {
        for intermediate in [false, true] {
            if reverted && !intermediate { continue; }
            let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
            let content = |version| format!("{{\"wanted\":\"{version}\"}}\n");
            let (base, middle) = source_pair(source.path(), "package.json", &content("1.0.0"), &content("2.0.0"), false);
            let repo = Repository::open(source.path()).unwrap();
            let parent = repo.find_commit(git2::Oid::from_str(&middle).unwrap()).unwrap();
            let mut tree = repo.treebuilder(Some(&parent.tree().unwrap())).unwrap();
            tree.insert("package.json", repo.blob(content(if reverted { "1.0.0" } else { "3.0.0" }).as_bytes()).unwrap(), 0o100644).unwrap();
            let signature = Signature::now("Fixture", "fixture@example.invalid").unwrap();
            let head = repo.commit(Some("HEAD"), &signature, &signature, "Final", &repo.find_tree(tree.write().unwrap()).unwrap(), &[&parent]).unwrap().to_string();
            let provider = Arc::new(ScriptedProvider(std::sync::Mutex::new(None)));
            let engine = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider.clone()).unwrap();
            let project = engine.open_project(source.path().into()).unwrap();
            let prepared = engine.prepare(Selection { project_id: project.id, base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Commits }).unwrap();
            let context: serde_json::Value = serde_json::from_str(&prepared.context).unwrap();
            assert!(!context["commitAttribution"].is_null());
            let mut update = notice(&prepared.context, EnvironmentKind::Dependency, "wanted", "1.0.0", if intermediate { "2.0.0" } else { "3.0.0" });
            if !intermediate { update.commit_indexes = vec![1, 2]; }
            let mut pack = information_only(); pack.environment_changes.push(update);
            *provider.0.lock().unwrap() = Some(pack);
            let result = engine.analyze(prepared.id, true).await;
            assert_eq!(result.is_ok(), !intermediate, "reverted={reverted}, intermediate={intermediate}");
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn multiline_dependency_evidence_stays_inside_the_named_record_even_for_equal_versions() {
    let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
    let content = |wanted, other| format!("{{\n\"wanted\": {{\n\"version\": \"{wanted}\"\n}},\n\"other\": {{\n\"version\": \"{other}\"\n}}\n}}\n");
    let (base, head) = source_pair(source.path(), "package.json", &content("1.0.0", "9.0.0"), &content("2.0.0", "2.0.0"), false);
    let provider = Arc::new(ScriptedProvider(std::sync::Mutex::new(None)));
    let engine = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider.clone()).unwrap();
    let project = engine.open_project(source.path().into()).unwrap();
    let prepared = engine.prepare(Selection { project_id: project.id, base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Commits }).unwrap();
    let mut update = notice(&prepared.context, EnvironmentKind::Dependency, "wanted", "1.0.0", "2.0.0");
    update.evidence.name_line = find_line(&prepared.context, ' ', "wanted");
    let context: serde_json::Value = serde_json::from_str(&prepared.context).unwrap();
    update.evidence.after_line = context["untrustedRepositoryDiff"].as_str().unwrap().lines().filter_map(|line| {
        let (index, body) = line.strip_prefix('[')?.split_once("] ")?;
        (body.starts_with('+') && body.contains("2.0.0")).then(|| index.parse().unwrap())
    }).last();
    let mut pack = information_only(); pack.environment_changes.push(update);
    *provider.0.lock().unwrap() = Some(pack);
    assert_eq!(engine.analyze(prepared.id, true).await.err().unwrap().code, "invalid_response");
}
