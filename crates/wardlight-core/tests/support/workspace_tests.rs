use super::*;

#[tokio::test(flavor = "current_thread")]
async fn workspace_keeps_selected_analysis_outside_the_recent_report_limit() {
    let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
    let (base, head) = fixture(source.path());
    let provider = Arc::new(FixedProvider { calls: AtomicUsize::new(0) });
    let engine = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider.clone()).unwrap();
    let project = engine.open_project(source.path().into()).unwrap();
    let preview = engine.prepare(Selection { project_id: project.id.clone(), base, head, focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Cumulative }).unwrap();
    let selected = engine.analyze(preview.id, true).await.unwrap();
    engine.select_analysis(&project.id, Some(selected.id.clone()), WorkspaceView::Map).unwrap();
    for index in 1..=101 {
        let mut newer = selected.clone(); newer.id = format!("newer-{index}"); newer.created_at += index;
        let path = data.path().join(format!("report-v1-{}.json", wardlight_core::hash(newer.id.as_bytes())));
        std::fs::write(path, serde_json::to_vec(&newer).unwrap()).unwrap();
    }
    drop(engine);
    let reopened = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider.clone()).unwrap();
    let workspace = reopened.bootstrap().unwrap().workspace;
    assert_eq!(workspace.reports.len(), 100);
    assert!(workspace.reports.iter().any(|report| report.id == selected.id));
    let current = workspace.current_project.unwrap();
    assert_eq!(current.selected_analysis_id.as_deref(), Some(selected.id.as_str()));
    assert_eq!(current.view, WorkspaceView::Map);
    assert_eq!(provider.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn workspace_restores_projects_scopes_reports_and_keeps_missing_repositories_offline() {
    let source = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let a_path = source.path().join("A"); let b_path = source.path().join("B");
    std::fs::create_dir(&a_path).unwrap(); std::fs::create_dir(&b_path).unwrap();
    let (a_base, a_head) = fixture(&a_path); let (b_base, b_head) = fixture(&b_path);
    let before = repository_snapshot(source.path());
    let provider = Arc::new(FixedProvider { calls: AtomicUsize::new(0) });
    let engine = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider.clone()).unwrap();
    assert!(engine.bootstrap().unwrap().workspace.current_project.is_none());
    let a = engine.open_project(a_path.clone()).unwrap();
    let selection = |id: &str, base: String, head: String| Selection {
        project_id: id.into(), base, head, focus: vec![Focus::Functional], description: String::new(),
        additional: false, original_report_id: None, mode: ComparisonMode::Cumulative,
    };
    let a_preview = engine.prepare(selection(&a.id, a_base.clone(), a_head.clone())).unwrap();
    assert_eq!(engine.analyze(a_preview.id.clone(), false).await.err().unwrap().code, "consent");
    let a_report = engine.analyze(a_preview.id, true).await.unwrap();
    engine.save_check(&a_report.id, Check { hint_id: "fresh-result".into(), status: CheckStatus::Checked, note: "Project A note.".into() }).unwrap();
    engine.select_analysis(&a.id, Some(a_report.id.clone()), WorkspaceView::Map).unwrap();
    let stale_preview = engine.prepare(selection(&a.id, a_base, a_head)).unwrap();
    let b = engine.open_project(b_path.clone()).unwrap();
    assert_eq!(engine.analyze(stale_preview.id, true).await.err().unwrap().code, "selection");
    let b_preview = engine.prepare(selection(&b.id, b_base, b_head)).unwrap();
    let b_report = engine.analyze(b_preview.id, true).await.unwrap();
    engine.select_analysis(&b.id, Some(b_report.id.clone()), WorkspaceView::Guidance).unwrap();
    assert!(engine.select_analysis(&b.id, Some(a_report.id.clone()), WorkspaceView::Map).is_err());
    assert!(engine.select_analysis(&a.id, Some(a_report.id.clone()), WorkspaceView::Map).is_err());
    assert!(engine.select_analysis(&b.id, None, WorkspaceView::Guidance).is_err());
    assert!(engine.select_project("not-a-recent-project").is_err());
    let workspace = engine.bootstrap().unwrap().workspace;
    assert_eq!(workspace.current_project.unwrap().id, b.id);
    assert_eq!(workspace.reports.len(), 1); assert_eq!(workspace.reports[0].id, b_report.id);
    let workspace = engine.select_project(&a.id).unwrap();
    assert_eq!(workspace.current_project.as_ref().unwrap().view, WorkspaceView::Map);
    assert_eq!(workspace.reports.len(), 1); assert_eq!(workspace.reports[0].id, a_report.id);
    assert_eq!(workspace.recent_projects.len(), 2);
    assert_eq!(workspace.recent_projects[0].id, a.id);
    assert_eq!(provider.calls.load(Ordering::SeqCst), 2, "Navigation must not call a provider");
    assert_eq!(before, repository_snapshot(source.path()), "Workspace changes must never write into repositories");
    drop(engine);

    let engine = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider.clone()).unwrap();
    let workspace = engine.bootstrap().unwrap().workspace;
    assert_eq!(workspace.project.unwrap().id, a.id);
    let current = workspace.current_project.unwrap();
    assert_eq!(current.selected_analysis_id.as_deref(), Some(a_report.id.as_str()));
    assert_eq!(current.view, WorkspaceView::Map);
    assert_eq!(engine.session(&a_report.id).unwrap().checks[0].note, "Project A note.");
    drop(engine);
    std::fs::rename(&a_path, source.path().join("moved-A")).unwrap();

    let engine = Engine::with_provider(data.path().into(), Arc::new(NoCredentials), provider.clone()).unwrap();
    let workspace = engine.bootstrap().unwrap().workspace;
    assert!(workspace.project.is_none()); assert!(workspace.repository_error.is_some());
    assert_eq!(workspace.current_project.as_ref().unwrap().id, a.id);
    assert_eq!(workspace.reports[0].id, a_report.id);
    assert_eq!(engine.session(&a_report.id).unwrap().checks[0].note, "Project A note.");
    engine.select_analysis(&a.id, Some(a_report.id.clone()), WorkspaceView::Guidance).unwrap();
    let workspace = engine.select_project(&b.id).unwrap();
    assert!(workspace.repository_error.is_none()); assert_eq!(workspace.project.unwrap().id, b.id);
    assert_eq!(workspace.current_project.unwrap().selected_analysis_id.as_deref(), Some(b_report.id.as_str()));
    engine.clear_reports().unwrap();
    let workspace = engine.bootstrap().unwrap().workspace;
    assert!(workspace.reports.is_empty());
    assert!(workspace.recent_projects.iter().all(|item| item.selected_analysis_id.is_none() && item.view == WorkspaceView::NewAnalysis));
    assert_eq!(provider.calls.load(Ordering::SeqCst), 2);
}
