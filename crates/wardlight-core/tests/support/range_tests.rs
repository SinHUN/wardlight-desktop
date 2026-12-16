use super::*;
use wardlight_core::ranges::EMPTY_REVISION;

fn commit(repo: &Repository, content: &str, seconds: i64, parents: &[git2::Oid]) -> git2::Oid {
    let signature = Signature::new("Fixture", "fixture@example.invalid", &git2::Time::new(seconds, 0)).unwrap();
    let mut tree = repo.treebuilder(None).unwrap();
    tree.insert("request.ts", repo.blob(content.as_bytes()).unwrap(), 0o100644).unwrap();
    let tree = repo.find_tree(tree.write().unwrap()).unwrap();
    let parents: Vec<_> = parents.iter().map(|id| repo.find_commit(*id).unwrap()).collect();
    repo.commit(None, &signature, &signature, "Synthetic range fixture", &tree, &parents.iter().collect::<Vec<_>>()).unwrap()
}

fn reverted_history(repo: &Repository) -> [git2::Oid; 3] {
    let base = commit(repo, "export const enabled = false;\n", 1000, &[]);
    let introduced = commit(repo, "export const enabled = true;\n", 2000, &[base]);
    let reverted = commit(repo, "export const enabled = false;\n", 3000, &[introduced]);
    repo.reference("refs/heads/main", reverted, true, "fixture").unwrap();
    repo.set_head("refs/heads/main").unwrap();
    [base, introduced, reverted]
}

#[test]
fn dates_are_inclusive_and_root_commits_can_be_selected() {
    let source = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let repo = Repository::init(source.path()).unwrap();
    let [base, introduced, reverted] = reverted_history(&repo);
    let engine = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
    let project = engine.open_project(source.path().into()).unwrap();
    let request = RangeRequest { project_id: project.id.clone(), base: String::new(), head: reverted.to_string(), since: Some(2000) };
    let range = engine.list_range(request.clone()).unwrap();
    assert_eq!(range.base, base.to_string());
    assert_eq!(range.commits.iter().map(|c| c.id.clone()).collect::<Vec<_>>(), vec![introduced.to_string(), reverted.to_string()]);
    assert_eq!(range.commits[0].parent, base.to_string());
    assert_eq!(range.commits.iter().map(|c| c.committed_at).collect::<Vec<_>>(), vec![2000, 3000]);
    let all = engine.list_range(RangeRequest { since: Some(500), ..request.clone() }).unwrap();
    assert_eq!(all.base, EMPTY_REVISION);
    assert_eq!(all.commits[0].parent, EMPTY_REVISION);
    let initial = engine.prepare(Selection { project_id: project.id, base: all.commits[0].parent.clone(), head: all.commits[0].id.clone(), focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Cumulative }).unwrap();
    assert_eq!(initial.summary.included_files, 1);
    assert!(initial.context.contains("+export const enabled = false"));
    assert_eq!(engine.list_range(RangeRequest { since: Some(3001), ..request.clone() }).err().unwrap().code, "selection");
    assert_eq!(engine.list_range(RangeRequest { since: Some(i64::MAX), ..request.clone() }).err().unwrap().code, "selection");
    assert_eq!(engine.list_range(RangeRequest { project_id: "not-opened".into(), ..request }).err().unwrap().code, "selection");
}

#[test]
fn revision_metadata_uses_committer_time_and_resolves_local_references_read_only() {
    let source = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let repo = Repository::init(source.path()).unwrap();
    let author = Signature::new("Fixture", "fixture@example.invalid", &git2::Time::new(1000, -300)).unwrap();
    let committer = Signature::new("Fixture", "fixture@example.invalid", &git2::Time::new(2000, 120)).unwrap();
    let tree_id = repo.treebuilder(None).unwrap().write().unwrap();
    let tree = repo.find_tree(tree_id).unwrap();
    let id = repo.commit(Some("refs/heads/main"), &author, &committer, "Account settings change", &tree, &[]).unwrap();
    repo.set_head("refs/heads/main").unwrap();
    let before = repository_snapshot(source.path());
    let engine = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
    let project = engine.open_project(source.path().into()).unwrap();
    assert_eq!(project.commits[0].committed_at, 2000);
    assert_eq!(project.refs.iter().find(|r| r.label == "main").unwrap().committed_at, 2000);
    assert_eq!(project.refs.iter().find(|r| r.label == "main").unwrap().reference.as_deref(), Some("refs/heads/main"));
    for value in ["main".to_owned(), "refs/heads/main".to_owned(), id.to_string()[..8].to_owned(), id.to_string()] {
        let revision = engine.resolve_revision(&project.id, &value).unwrap();
        assert_eq!(revision.value, id.to_string());
        assert_eq!(revision.label, "Account settings change");
        assert_eq!(serde_json::to_value(revision).unwrap()["committedAt"], 2000);
    }
    assert_eq!(engine.resolve_revision("not-opened", "main").err().unwrap().code, "selection");
    assert_eq!(engine.resolve_revision(&project.id, "missing-branch").err().unwrap().code, "selection");
    assert_eq!(engine.resolve_revision(&project.id, "main\n").err().unwrap().code, "selection");
    assert_eq!(repository_snapshot(source.path()), before);
}

#[tokio::test(flavor = "current_thread")]
async fn local_provider_sees_introduced_and_reverted_changes_and_saves_history_mode() {
    let source = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let repo = Repository::init(source.path()).unwrap();
    let [base, introduced, reverted] = reverted_history(&repo);
    let before = repository_snapshot(source.path());
    let (endpoint, received, worker) = http_response(200, completion(&output()), String::new(), Duration::ZERO);
    let engine = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
    engine.save_provider(ProviderConfig { kind: ProviderKind::LmStudio, endpoint, ..config() }, None, false).unwrap();
    let project = engine.open_project(source.path().into()).unwrap();
    let selection = Selection { project_id: project.id, base: base.to_string(), head: reverted.to_string(), focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Cumulative };
    let cumulative = engine.prepare(selection.clone()).unwrap();
    assert_eq!(cumulative.summary.changed_files, 0);
    assert_eq!(engine.analyze(cumulative.id, true).await.err().unwrap().code, "empty_context");
    let history = Selection { mode: ComparisonMode::Commits, ..selection };
    let prepared = engine.prepare(history.clone()).unwrap();
    assert_eq!(prepared.summary.commits, vec![introduced.to_string(), reverted.to_string()]);
    assert_eq!(prepared.summary.included_files, 2);
    let context: serde_json::Value = serde_json::from_str(&prepared.context).unwrap();
    let diff = context["untrustedRepositoryDiff"].as_str().unwrap();
    assert!(diff.contains("+export const enabled = true;"));
    assert!(diff.contains("+export const enabled = false;"));
    assert!(diff.find(&introduced.to_string()).unwrap() < diff.find(&reverted.to_string()).unwrap());
    assert!(!prepared.context.contains("Synthetic range fixture"));
    let report = engine.analyze(prepared.id, true).await.unwrap();
    let request = received.await.unwrap();
    assert!(!request.to_lowercase().contains("authorization:"));
    let (_, body) = request.split_once("\r\n\r\n").unwrap();
    let body: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(body["messages"][1]["content"], serde_json::to_string_pretty(&context).unwrap());
    assert_eq!(body["max_tokens"], 3000);
    assert!(engine.prepare(history.clone()).unwrap().cached.is_some());
    worker.join().unwrap();
    drop(engine);
    let reopened = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
    assert_eq!(reopened.bootstrap().unwrap().workspace.reports[0].selection.mode, ComparisonMode::Commits);
    assert_eq!(reopened.bootstrap().unwrap().workspace.reports[0].id, report.id);
    reopened.open_project(source.path().into()).unwrap();
    assert!(reopened.prepare(history).unwrap().cached.is_some());
    assert_eq!(repository_snapshot(source.path()), before);
}

#[test]
fn merged_branch_history_is_kept_and_unrelated_ranges_are_rejected() {
    let source = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let repo = Repository::init(source.path()).unwrap();
    let [base, introduced, reverted] = reverted_history(&repo);
    let main = commit(&repo, "export const enabled = false;\n", 2500, &[base]);
    let merge = commit(&repo, "export const enabled = false;\n", 4000, &[main, reverted]);
    repo.reference("refs/heads/main", merge, true, "fixture").unwrap();
    let engine = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
    let project = engine.open_project(source.path().into()).unwrap();
    let request = RangeRequest { project_id: project.id.clone(), base: base.to_string(), head: merge.to_string(), since: None };
    let range = engine.list_range(request.clone()).unwrap();
    assert_eq!(range.commits.len(), 4);
    let merge_entry = range.commits.iter().find(|c| c.id == merge.to_string()).unwrap();
    assert_eq!(merge_entry.parent, main.to_string());
    let prepared = engine.prepare(Selection { project_id: project.id, base: base.to_string(), head: merge.to_string(), focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Commits }).unwrap();
    assert!(prepared.summary.commits.contains(&introduced.to_string()));
    assert!(prepared.context.contains("+export const enabled = true;"));
    assert_eq!(engine.list_range(RangeRequest { base: main.to_string(), head: reverted.to_string(), ..request }).err().unwrap().code, "selection");
}

#[test]
fn ranges_are_bounded_and_old_selection_json_keeps_its_default_serialization() {
    let source = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let repo = Repository::init(source.path()).unwrap();
    let root = commit(&repo, "export const enabled = false;\n", 1000, &[]);
    let mut head = root;
    for seconds in 1001..=1100 { head = commit(&repo, &format!("export const sequence = {seconds};\n"), seconds, &[head]); }
    let request = RangeRequest { project_id: "unused".into(), base: root.to_string(), head: head.to_string(), since: None };
    assert_eq!(wardlight_core::ranges::list(&repo, &request).unwrap().commits.len(), 100);
    assert_eq!(wardlight_core::ranges::list(&repo, &RangeRequest { base: EMPTY_REVISION.into(), ..request }).err().unwrap().code, "limit");
    repo.reference("refs/heads/main", head, true, "fixture").unwrap();
    repo.set_head("refs/heads/main").unwrap();
    let engine = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
    let project = engine.open_project(source.path().into()).unwrap();
    let prepared = engine.prepare(Selection { project_id: project.id, base: root.to_string(), head: head.to_string(), focus: vec![Focus::Functional], description: String::new(), additional: false, original_report_id: None, mode: ComparisonMode::Commits }).unwrap();
    assert_eq!(prepared.summary.changed_files, 100);
    assert_eq!(prepared.summary.included_files, 40);
    assert_eq!(prepared.summary.excluded_files, 60);
    assert!(prepared.summary.truncated);
    assert!(prepared.context.len() <= CONTEXT_LIMIT);
    let old = serde_json::json!({"projectId":"fixture","base":"base","head":"head","focus":["functional"],"description":"","additional":false});
    let selection: Selection = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(selection.mode, ComparisonMode::Cumulative);
    assert_eq!(serde_json::to_value(selection).unwrap(), old);
}
