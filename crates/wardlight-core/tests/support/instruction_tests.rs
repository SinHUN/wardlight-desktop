use super::*;

fn settings(guidelines: &str, context: &str) -> InstructionSettings {
    InstructionSettings { testing_guidelines: guidelines.into(), project_context: context.into() }
}

#[test]
fn instructions_are_global_or_repository_scoped_local_and_resettable() {
    let first = tempfile::tempdir().unwrap(); let second = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
    fixture(first.path()); fixture(second.path());
    let engine = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
    let a = engine.open_project(first.path().into()).unwrap();
    let b = engine.open_project(second.path().into()).unwrap();
    assert_eq!(engine.instructions(None).unwrap(), InstructionSettings::default());
    engine.save_instructions(Some(&a.id), settings("Prefer representative outcomes.", "Prioritize checkout.")).unwrap();
    assert_eq!(engine.instructions(Some(&b.id)).unwrap(), settings("Prefer representative outcomes.", ""));
    engine.save_instructions(Some(&b.id), settings("Keep setup brief.", "Prioritize account recovery.")).unwrap();
    engine.save_instructions(None, settings("Check persistent outcomes.", "")).unwrap();
    let reopened = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
    reopened.open_project(first.path().into()).unwrap(); reopened.open_project(second.path().into()).unwrap();
    assert_eq!(reopened.instructions(Some(&a.id)).unwrap(), settings("Check persistent outcomes.", "Prioritize checkout."));
    assert_eq!(reopened.instructions(Some(&b.id)).unwrap(), settings("Check persistent outcomes.", "Prioritize account recovery."));
    reopened.save_instructions(Some(&a.id), InstructionSettings::default()).unwrap();
    assert_eq!(reopened.instructions(Some(&a.id)).unwrap(), InstructionSettings::default());
    assert_eq!(reopened.instructions(Some(&b.id)).unwrap(), settings("", "Prioritize account recovery."));
    reopened.clear_reports().unwrap();
    assert_eq!(reopened.instructions(Some(&b.id)).unwrap().project_context, "Prioritize account recovery.");
    assert!(reopened.instructions(Some("not-opened")).is_err());
    assert!(reopened.save_instructions(Some("not-opened"), settings("", "Other project")).is_err());
    assert!(reopened.save_instructions(None, settings("", "Unscoped project context")).is_err());
    assert!(!first.path().join("instructions-v1.json").exists());
}

#[tokio::test(flavor = "current_thread")]
async fn customization_is_previewed_hashed_and_reset_without_changing_old_reports_or_notes() {
    let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
    let (base, head) = fixture(source.path());
    let provider = Arc::new(FixedProvider { calls: AtomicUsize::new(0) });
    let engine = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider.clone()).unwrap();
    let project = engine.open_project(source.path().into()).unwrap();
    let selection = Selection { project_id: project.id.clone(), base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Cumulative };
    let empty = engine.prepare(selection.clone()).unwrap();
    assert!(serde_json::from_str::<serde_json::Value>(&empty.context).unwrap().get("customInstructions").is_none());
    let baseline_context = empty.context.clone();
    let baseline = engine.analyze(empty.id, true).await.unwrap();
    engine.save_check(&baseline.id, Check { hint_id: "fresh-result".into(), status: CheckStatus::Checked, note: "Retain this note.".into() }).unwrap();
    engine.save_instructions(Some(&project.id), settings(" \r\n ", "\t")).unwrap();
    let whitespace = engine.prepare(selection.clone()).unwrap();
    assert_eq!(whitespace.context, baseline_context);
    assert_eq!(whitespace.cached.unwrap().id, baseline.id);
    let pending = engine.prepare(selection.clone()).unwrap();
    let custom = settings("Prefer one representative outcome.", "Prioritize purchase confirmation.");
    engine.save_instructions(Some(&project.id), custom.clone()).unwrap();
    assert_eq!(engine.analyze(pending.id, true).await.err().unwrap().code, "selection");
    let preview = engine.prepare(selection.clone()).unwrap();
    assert!(preview.cached.is_none());
    let context: serde_json::Value = serde_json::from_str(&preview.context).unwrap();
    assert_eq!(context["customInstructions"]["testingGuidelines"], custom.testing_guidelines);
    assert_eq!(context["customInstructions"]["projectContext"], custom.project_context);
    assert!(context["customInstructions"]["application"].as_str().unwrap().contains("Core instructions take precedence"));
    let customized = engine.analyze(preview.id, true).await.unwrap();
    assert_ne!(customized.id, baseline.id);
    assert_ne!(customized.provenance.as_ref().unwrap().instruction_hash, baseline.provenance.as_ref().unwrap().instruction_hash);
    let report_text = serde_json::to_string(&customized).unwrap();
    assert!(!report_text.contains(&custom.testing_guidelines) && !report_text.contains(&custom.project_context));
    assert_eq!(engine.prepare(selection.clone()).unwrap().cached.unwrap().id, customized.id);
    // Either field independently affects identity.
    engine.save_instructions(Some(&project.id), settings(&custom.testing_guidelines, "Prioritize cancellation.")).unwrap();
    assert!(engine.prepare(selection.clone()).unwrap().cached.is_none());
    engine.save_instructions(Some(&project.id), settings("Prioritize consequential failures.", &custom.project_context)).unwrap();
    assert!(engine.prepare(selection.clone()).unwrap().cached.is_none());
    engine.save_instructions(Some(&project.id), InstructionSettings::default()).unwrap();
    let reset = engine.prepare(selection).unwrap();
    assert_eq!(reset.context, baseline_context);
    assert_eq!(reset.cached.unwrap().id, baseline.id);
    assert_eq!(engine.session(&baseline.id).unwrap().checks[0].note, "Retain this note.");
    assert_eq!(provider.calls.load(Ordering::SeqCst), 2);
}

#[test]
fn instruction_limits_and_privacy_checks_apply_before_storage_and_analysis() {
    let data = tempfile::tempdir().unwrap();
    let engine = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
    for text in ["x".repeat(INSTRUCTION_TEXT_LIMIT + 1), "api_key=synthetic-only".into(), "Guideline\u{0}hidden".into()] {
        assert_eq!(engine.save_instructions(None, settings(&text, "")).unwrap_err().code, "instructions");
        assert_eq!(engine.instructions(None).unwrap(), InstructionSettings::default());
    }
    engine.save_instructions(None, settings("Keep useful hypotheses.\nAllow an empty check set.\t", "")).unwrap();
    // A modified local settings file cannot bypass outbound validation.
    std::fs::write(data.path().join("instructions-v1.json"), r#"{"testingGuidelines":"api_key=synthetic-only","projectContexts":{}}"#).unwrap();
    assert!(engine.instructions(None).is_err());
}

#[tokio::test(flavor = "current_thread")]
async fn both_http_providers_receive_customization_only_in_the_approved_user_context() {
    for kind in [ProviderKind::OpenAiCompatible, ProviderKind::LmStudio] {
        let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
        let (base, head) = fixture(source.path());
        let (endpoint, received, worker) = http_response(200, completion(&output()), String::new(), Duration::ZERO);
        let engine = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
        engine.save_provider(ProviderConfig { kind, endpoint, ..config() }, None, false).unwrap();
        let project = engine.open_project(source.path().into()).unwrap();
        engine.save_instructions(Some(&project.id), settings("Prefer representative checks.", "Prioritize checkout.")).unwrap();
        let preview = engine.prepare(Selection { project_id: project.id, base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Cumulative }).unwrap();
        let approved = preview.context.clone();
        engine.analyze(preview.id, true).await.unwrap();
        let request = received.await.unwrap();
        let body: serde_json::Value = serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(body["messages"][0]["content"], analysis::SYSTEM_PROMPT);
        assert_eq!(body["messages"][1]["content"], approved);
        assert_eq!(body["messages"].as_array().unwrap().len(), 2);
        assert!(approved.contains("Prefer representative checks.") && approved.contains("Prioritize checkout."));
        assert!(body.get("tools").is_none());
        worker.join().unwrap();
    }
}
