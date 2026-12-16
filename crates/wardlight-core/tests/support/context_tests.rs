use super::*;

fn save_fixture_report(data: &Path, report: &Report) {
    std::fs::write(data.join(format!("report-v1-{}.json", wardlight_core::hash(report.id.as_bytes()))), serde_json::to_vec(report).unwrap()).unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn previous_maps_keep_scope_and_invalidate_cache_when_effective_context_changes() {
    let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
    let (base, head) = fixture(source.path());
    let repo = Repository::open(source.path()).unwrap();
    let parent = repo.find_commit(git2::Oid::from_str(&head).unwrap()).unwrap();
    let mut tree = repo.treebuilder(Some(&parent.tree().unwrap())).unwrap();
    tree.insert("request.ts", repo.blob(b"export const result = 'next result';\n").unwrap(), 0o100644).unwrap();
    let signature = Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let next = repo.commit(Some("HEAD"), &signature, &signature, "Next", &repo.find_tree(tree.write().unwrap()).unwrap(), &[&parent]).unwrap().to_string();
    let provider = Arc::new(FixedProvider { calls: AtomicUsize::new(0) });
    let engine = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider.clone()).unwrap();
    engine.save_provider(config(), None, false).unwrap();
    let project = engine.open_project(source.path().into()).unwrap();
    let first = Selection { project_id: project.id, base, head: head.clone(), focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Cumulative };
    let prepared = engine.prepare(first.clone()).unwrap();
    let original = engine.analyze(prepared.id, true).await.unwrap();
    let selection = Selection { base: head, head: next, ..first };

    // Newer maps from other focuses and explicit follow-ups are not equivalent context.
    for additional in [false, true] {
        let mut other = original.clone(); other.id = format!("other-{additional}"); other.created_at += 10;
        if additional { other.selection.additional = true; }
        else { other.selection.focus = vec![Focus::Layout]; other.analysis.hints[0].focus = Focus::Layout; }
        other.analysis.map.features[0].label = "Unrelated map".into();
        save_fixture_report(data.path(), &other);
    }
    let prepared = engine.prepare(selection.clone()).unwrap();
    let context: serde_json::Value = serde_json::from_str(&prepared.context).unwrap();
    let previous = &context["previousFunctionalContext"];
    assert_eq!(previous["sourceReportId"], original.id);
    assert_eq!(previous["focus"], serde_json::json!(["functional"]));
    assert_eq!(previous["head"], selection.base);
    assert_eq!(previous["base"], original.selection.base);
    assert_eq!(previous["comparisonMode"], "cumulative");
    let other_focus = engine.prepare(Selection { focus: vec![Focus::DeeperBehavior], ..selection.clone() }).unwrap();
    assert!(serde_json::from_str::<serde_json::Value>(&other_focus.context).unwrap()["previousFunctionalContext"].is_null());
    // Restore the approved pending request after inspecting a different selection.
    let prepared = engine.prepare(selection.clone()).unwrap();
    let context_hash = wardlight_core::hash(prepared.context.as_bytes());
    let report = engine.analyze(prepared.id, true).await.unwrap();
    let provenance = report.provenance.as_ref().unwrap();
    assert_eq!(provenance.context_hash, context_hash);
    assert_eq!(provenance.previous_functional_context.as_ref().unwrap().report_id, original.id);
    assert_eq!(provenance.previous_functional_context.as_ref().unwrap().context_hash, wardlight_core::hash(&serde_json::to_vec(previous).unwrap()));
    assert!(engine.prepare(selection.clone()).unwrap().cached.is_some());
    engine.save_check(&report.id, Check { hint_id: "fresh-result".into(), status: CheckStatus::Checked, note: "Keep this result".into() }).unwrap();

    // A changed effective map must invalidate a cached result even with the same source ID.
    let mut updated = original; updated.analysis.map.features[0].description = "Updated functional context.".into();
    save_fixture_report(data.path(), &updated);
    let changed = engine.prepare(selection.clone()).unwrap();
    assert!(changed.cached.is_none());
    assert_ne!(wardlight_core::hash(changed.context.as_bytes()), context_hash);
    let new_report = engine.analyze(changed.id, true).await.unwrap();
    assert_ne!(new_report.id, report.id);
    assert_eq!(engine.session(&report.id).unwrap().checks[0].note, "Keep this result");
    assert_eq!(provider.calls.load(Ordering::SeqCst), 3);
    let reloaded = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider).unwrap();
    reloaded.open_project(source.path().into()).unwrap();
    assert_eq!(reloaded.prepare(selection).unwrap().cached.unwrap().id, new_report.id);
}

#[tokio::test(flavor = "current_thread")]
async fn instruction_provenance_identifies_the_approved_contract_without_source_copies() {
    let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
    let (base, head) = fixture(source.path());
    let engine = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), Arc::new(FixedProvider { calls: AtomicUsize::new(0) })).unwrap();
    engine.save_provider(config(), None, false).unwrap();
    let project = engine.open_project(source.path().into()).unwrap();
    let selection = Selection { project_id: project.id, base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Cumulative };
    let prepared = engine.prepare(selection.clone()).unwrap();
    let report = engine.analyze(prepared.id, true).await.unwrap();
    let provenance = report.provenance.as_ref().unwrap();
    assert_eq!(provenance.core_instruction_version, ANALYSIS_VERSION);
    assert_eq!(provenance.output_schema_version, OUTPUT_SCHEMA_VERSION);
    assert_eq!(provenance.instruction_hash, analysis::instruction_hash());
    assert!(provenance.previous_functional_context.is_none());
    let serialized = serde_json::to_string(&report).unwrap();
    assert!(!serialized.contains("export const") && !serialized.contains(analysis::SYSTEM_PROMPT));
    assert!(engine.prepare(selection.clone()).unwrap().cached.is_some());
    let changed = Selection { description: "The result should refresh after a second request.".into(), ..selection.clone() };
    assert!(engine.prepare(changed).unwrap().cached.is_none());
    engine.save_provider(ProviderConfig { max_output_tokens: 4000, ..config() }, None, false).unwrap();
    assert!(engine.prepare(selection).unwrap().cached.is_none());
}

#[tokio::test(flavor = "current_thread")]
async fn followups_use_the_selected_original_and_hash_the_effective_advice_to_avoid() {
    let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
    let (base, head) = fixture(source.path());
    let provider = Arc::new(FixedProvider { calls: AtomicUsize::new(0) });
    let engine = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider.clone()).unwrap();
    engine.save_provider(config(), None, false).unwrap();
    let project = engine.open_project(source.path().into()).unwrap();
    let selection = Selection { project_id: project.id, base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Cumulative };
    let prepared = engine.prepare(selection.clone()).unwrap();
    let mut original = engine.analyze(prepared.id, true).await.unwrap();
    original.analysis.hints[0].title = "Original scoped check".into();
    original.analysis.hints[0].action = "Submit an initial request and check the result.".into();
    save_fixture_report(data.path(), &original);
    let mut newer = original.clone(); newer.id = "newer-original".into(); newer.created_at += 10;
    newer.analysis.hints[0].title = "Newer scoped check".into();
    save_fixture_report(data.path(), &newer);
    let followup = Selection { additional: true, original_report_id: Some(original.id.clone()), ..selection };
    let prepared = engine.prepare(followup.clone()).unwrap();
    assert!(prepared.context.contains("Original scoped check") && !prepared.context.contains("Newer scoped check"));
    let report = engine.analyze(prepared.id, true).await.unwrap();
    assert_eq!(report.selection.original_report_id, Some(original.id.clone()));
    assert_eq!(engine.prepare(followup.clone()).unwrap().cached.unwrap().id, report.id);
    original.analysis.hints[0].action = "Submit a request with different details and check the result.".into();
    save_fixture_report(data.path(), &original);
    assert!(engine.prepare(followup.clone()).unwrap().cached.is_none());
    assert!(engine.prepare(Selection { original_report_id: Some("missing-original".into()), ..followup }).is_err());
    assert_eq!(provider.calls.load(Ordering::SeqCst), 2);
}

#[test]
fn comparison_contract_targets_final_behavior_and_preserves_regression_inference() {
    // Intentional wording assertions: no model call can deterministically test interpretation.
    let prompt = analysis::SYSTEM_PROMPT;
    for rule in ["net changes between the selected revisions", "intermediate changes to understand how the final state was reached",
        "recommendations primarily target final observable application behavior", "regression check", "direct proof of every hypothesis is not required"] {
        assert!(prompt.contains(rule));
    }
    let ui: serde_json::Value = serde_json::from_str(include_str!("../../../../src/i18n/en.json")).unwrap();
    assert_eq!(ui["range.intermediate"], "Examines intermediate changes to find risks in the final behavior.");
    assert_eq!(ui["range.net"], "Focuses on the net changes between the selected revisions.");
}
