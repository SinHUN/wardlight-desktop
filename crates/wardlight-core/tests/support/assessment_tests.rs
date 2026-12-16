use super::*;

fn internal_only() -> Analysis {
    Analysis {
        summary: "The internal organization changed without an identified change in use.".into(),
        hints: vec![], map: FunctionalMap::default(), decisions: vec![],
        environment_changes: vec![],
        assessment: Some(ChangeAssessment {
            kind: ChangeKind::InternalOnly, testing_scope: TestingScope::None,
            explanation: "After successful build and startup checks, no additional manual check is suggested for the included change. Existing required checks still apply.".into(),
            internal_changes: vec![],
        }),
    }
}

#[test]
fn internal_only_none_requires_an_empty_map_and_no_invented_checks() {
    let pack = internal_only();
    assert!(analysis::validate_response(&pack, &[Focus::Functional]).is_ok());
    let mut with_map = pack.clone(); with_map.map = output().map;
    assert!(analysis::validate_response(&with_map, &[Focus::Functional]).is_err());
    let mut with_checks = pack; with_checks.hints = output().hints;
    assert!(analysis::validate_response(&with_checks, &[Focus::Functional]).is_err());
    let mut broad = output(); broad.assessment.as_mut().unwrap().kind = ChangeKind::InternalOnly;
    assert!(analysis::validate_response(&broad, &[Focus::Functional]).is_err());
    let mut technical = internal_only(); technical.assessment.as_mut().unwrap().explanation = "Inspect `InternalCoordinator`".into();
    assert!(analysis::validate_response(&technical, &[Focus::Functional]).is_err());
}

#[test]
fn sanity_is_small_justified_and_maps_only_the_actual_checks() {
    let mut pack = output();
    pack.assessment.as_mut().unwrap().kind = ChangeKind::InternalOnly;
    pack.assessment.as_mut().unwrap().testing_scope = TestingScope::Sanity;
    assert!(analysis::validate_response(&pack, &[Focus::Functional]).is_ok());
    let mut second = pack.hints[0].clone(); second.id = "second".into(); second.title = "A second action".into(); second.action = "Submit a second request. Check its result.".into();
    pack.hints[0].attention_percent = 50; second.attention_percent = 50; pack.hints.push(second);
    assert!(analysis::validate_response(&pack, &[Focus::Functional]).is_ok());
    let mut third = pack.hints[0].clone(); third.id = "third".into(); third.title = "A third action".into(); third.action = "Submit a third request. Check its result.".into();
    pack.hints[0].attention_percent = 40; pack.hints[1].attention_percent = 30; third.attention_percent = 30; pack.hints.push(third);
    assert!(analysis::validate_response(&pack, &[Focus::Functional]).is_err());
    pack.hints.pop(); pack.hints[0].attention_percent = 50; pack.hints[1].attention_percent = 50;
    pack.hints[0].why.clear();
    assert!(analysis::validate_response(&pack, &[Focus::Functional]).is_err());
    pack.hints[0].why = "The request entry point changed.".into();
    pack.map.features.push(Feature { id: "unrelated".into(), label: "Change account preferences".into(), description: String::new() });
    assert!(analysis::validate_response(&pack, &[Focus::Functional]).is_err());
}

#[test]
fn mixed_results_separate_internal_parts_and_validate_commit_provenance() {
    let mut pack = output();
    let assessment = pack.assessment.as_mut().unwrap();
    assessment.kind = ChangeKind::Mixed;
    assert!(analysis::validate_response(&pack, &[Focus::Functional]).is_err());
    pack.assessment.as_mut().unwrap().internal_changes.push(InternalChange { summary: "Shared preparation was reorganized without identified changes in use.".into(), commit_indexes: vec![1] });
    assert!(analysis::validate_response(&pack, &[Focus::Functional]).is_ok());
    assert!(analysis::validate_commit_references(&pack, 2).is_ok());
    assert!(analysis::validate_commit_references(&pack, 0).is_err());
    pack.assessment.as_mut().unwrap().internal_changes[0].commit_indexes = vec![3];
    assert!(analysis::validate_commit_references(&pack, 2).is_err());
    pack.assessment.as_mut().unwrap().internal_changes[0].commit_indexes = vec![1, 1];
    assert!(analysis::validate_response(&pack, &[Focus::Functional]).is_err());
    pack.assessment.as_mut().unwrap().internal_changes[0].commit_indexes = vec![];
    pack.map.features.push(Feature { id: "unrelated".into(), label: "Read notifications".into(), description: String::new() });
    assert!(analysis::validate_response(&pack, &[Focus::Functional]).is_err());
    let mut uncertain = internal_only(); uncertain.assessment.as_mut().unwrap().kind = ChangeKind::Uncertain;
    uncertain.assessment.as_mut().unwrap().explanation = "The available context is insufficient to identify a useful check. Choose a smaller comparison.".into();
    assert!(analysis::validate_response(&uncertain, &[Focus::Functional]).is_ok());
    let mut legacy = output(); legacy.assessment = None;
    assert!(analysis::validate(&legacy, &[Focus::Functional]).is_ok());
    assert!(analysis::validate_response(&legacy, &[Focus::Functional]).is_err());
}

fn refactor_fixture(root: &Path, mixed: bool) -> (String, String) {
    let repo = Repository::init(root).unwrap();
    let signature = Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let mut tree = repo.treebuilder(None).unwrap();
    tree.insert("request.ts", repo.blob(b"export function submit(value) { return value.trim(); }\n").unwrap(), 0o100644).unwrap();
    let initial_tree = repo.find_tree(tree.write().unwrap()).unwrap();
    let base = repo.commit(Some("HEAD"), &signature, &signature, "Initial", &initial_tree, &[]).unwrap();
    tree.insert("request.ts", repo.blob(b"import { normalize } from './normalizer';\nexport function submit(value) { return normalize(value); }\n").unwrap(), 0o100644).unwrap();
    tree.insert("normalizer.ts", repo.blob(b"export function normalize(value) { return value.trim(); }\n").unwrap(), 0o100644).unwrap();
    let organized_tree = repo.find_tree(tree.write().unwrap()).unwrap();
    let organized = repo.commit(Some("HEAD"), &signature, &signature, "Reorganize preparation", &organized_tree, &[&repo.find_commit(base).unwrap()]).unwrap();
    let head = if mixed {
        tree.insert("request.ts", repo.blob(b"import { normalize } from './normalizer';\nexport function submit(value) { return normalize(value).slice(0, 3); }\n").unwrap(), 0o100644).unwrap();
        let changed_tree = repo.find_tree(tree.write().unwrap()).unwrap();
        repo.commit(Some("HEAD"), &signature, &signature, "Shorten the result", &changed_tree, &[&repo.find_commit(organized).unwrap()]).unwrap()
    } else { organized };
    (base.to_string(), head.to_string())
}

#[tokio::test(flavor = "current_thread")]
async fn controlled_local_provider_preserves_internal_and_mixed_assessments_through_storage() {
    for mixed in [false, true] {
        let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
        let (base, head) = refactor_fixture(source.path(), mixed);
        let before = repository_snapshot(source.path());
        let mut pack = if mixed { output() } else { internal_only() };
        if mixed {
            pack.summary = "Longer requests now return a shorter result.".into();
            pack.hints[0].title = "Result for a longer request".into();
            pack.hints[0].action = "Submit a long request. Check that the returned result has the intended length.".into();
            pack.hints[0].why = "Longer input may produce a different result.".into();
            pack.assessment.as_mut().unwrap().kind = ChangeKind::Mixed;
        }
        pack.assessment.as_mut().unwrap().internal_changes.push(InternalChange { summary: "Shared input preparation was reorganized without an identified change in use.".into(), commit_indexes: vec![1] });
        let (endpoint, received, worker) = http_response(200, completion(&pack), String::new(), Duration::ZERO);
        let engine = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
        engine.save_provider(ProviderConfig { kind: ProviderKind::LmStudio, endpoint, ..config() }, None, false).unwrap();
        let project = engine.open_project(source.path().into()).unwrap();
        let selection = Selection { project_id: project.id, base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Commits };
        let prepared = engine.prepare(selection.clone()).unwrap();
        let report = engine.analyze(prepared.id, true).await.unwrap();
        let request = received.await.unwrap();
        let (_, body) = request.split_once("\r\n\r\n").unwrap();
        let body: serde_json::Value = serde_json::from_str(body).unwrap();
        assert!(body["response_format"]["json_schema"]["schema"]["required"].as_array().unwrap().contains(&serde_json::json!("assessment")));
        assert_eq!(report.analysis.assessment.as_ref().unwrap().kind, if mixed { ChangeKind::Mixed } else { ChangeKind::InternalOnly });
        assert_eq!(report.analysis.hints.len(), if mixed { 1 } else { 0 });
        if !mixed { assert!(report.analysis.map.features.is_empty()); }
        worker.join().unwrap(); drop(engine);
        let reopened = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
        assert_eq!(reopened.bootstrap().unwrap().workspace.reports[0].analysis.assessment.as_ref().unwrap().internal_changes[0].commit_indexes, vec![1]);
        reopened.open_project(source.path().into()).unwrap();
        assert!(reopened.prepare(selection).unwrap().cached.is_some());
        assert_eq!(repository_snapshot(source.path()), before);
    }
}

#[tokio::test(flavor = "current_thread")]
async fn missing_assessment_or_forged_commit_provenance_never_gets_saved() {
    for missing in [true, false] {
        let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
        let (base, head) = refactor_fixture(source.path(), false);
        let mut pack = internal_only();
        if missing { pack.assessment = None; }
        else { pack.assessment.as_mut().unwrap().internal_changes.push(InternalChange { summary: "Internal preparation changed.".into(), commit_indexes: vec![2] }); }
        let (endpoint, _, worker) = http_response(200, completion(&pack), String::new(), Duration::ZERO);
        let engine = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
        engine.save_provider(ProviderConfig { kind: ProviderKind::LmStudio, endpoint, ..config() }, None, false).unwrap();
        let project = engine.open_project(source.path().into()).unwrap();
        let prepared = engine.prepare(Selection { project_id: project.id, base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Commits }).unwrap();
        assert_eq!(engine.analyze(prepared.id, true).await.err().unwrap().code, "invalid_response");
        assert!(engine.bootstrap().unwrap().workspace.reports.is_empty());
        worker.join().unwrap();
    }
}

#[tokio::test(flavor = "current_thread")]
async fn legacy_results_keep_notes_and_support_explicit_followups_without_stale_cache_reuse() {
    let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
    let (base, head) = fixture(source.path());
    let provider = Arc::new(FixedProvider { calls: AtomicUsize::new(0) });
    let engine = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider.clone()).unwrap();
    engine.save_provider(config(), None, false).unwrap();
    let project = engine.open_project(source.path().into()).unwrap();
    let selection = Selection { project_id: project.id, base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Cumulative };
    let prepared = engine.prepare(selection.clone()).unwrap();
    let report = engine.analyze(prepared.id, true).await.unwrap();
    let mut legacy = report.clone();
    legacy.id = wardlight_core::hash(&serde_json::to_vec(&("black-box-v1", &selection, &legacy.provider)).unwrap());
    legacy.analysis.assessment = None;
    legacy.provenance = None;
    std::fs::write(data.path().join(format!("report-v1-{}.json", wardlight_core::hash(legacy.id.as_bytes()))), serde_json::to_vec(&legacy).unwrap()).unwrap();
    std::fs::remove_file(data.path().join(format!("report-v1-{}.json", wardlight_core::hash(report.id.as_bytes())))).unwrap();
    engine.save_check(&legacy.id, Check { hint_id: "fresh-result".into(), status: CheckStatus::Checked, note: "Existing notes are retained.".into() }).unwrap();
    assert!(engine.bootstrap().unwrap().workspace.reports[0].analysis.assessment.is_none());
    assert!(engine.bootstrap().unwrap().workspace.reports[0].provenance.is_none());
    assert!(engine.prepare(selection.clone()).unwrap().cached.is_none());
    let followup = engine.prepare(Selection { additional: true, ..selection }).unwrap();
    assert!(followup.context.contains("fresh-result"));
    assert_eq!(engine.session(&legacy.id).unwrap().checks[0].note, "Existing notes are retained.");
    assert_eq!(provider.calls.load(Ordering::SeqCst), 1);
}
