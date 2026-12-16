use super::*;
use serde_json::Value;

struct AttributionProvider(std::sync::Mutex<Option<Analysis>>);
impl AiProvider for AttributionProvider {
    fn analyze<'a>(&'a self, _: &'a ProviderConfig, _: Option<String>, _: &'a str, _: &'a [Focus], _: watch::Receiver<bool>) -> ProviderFuture<'a> {
        Box::pin(async move { Ok((self.0.lock().unwrap().take().expect("One synthetic response per analysis"), None)) })
    }
}

fn commit(repo: &Repository, text: &str, author: &str, email: &str, step: i64) -> String {
    let parent = repo.head().ok().and_then(|head| head.peel_to_commit().ok());
    let mut tree = repo.treebuilder(parent.as_ref().and_then(|parent| parent.tree().ok()).as_ref()).unwrap();
    tree.insert("request.ts", repo.blob(text.as_bytes()).unwrap(), 0o100644).unwrap();
    tree.insert(".mailmap", repo.blob(b"Anna Kovacs <anna@example.invalid> Alias <alias@example.invalid>\n").unwrap(), 0o100644).unwrap();
    let tree = repo.find_tree(tree.write().unwrap()).unwrap();
    let signature = Signature::new(author, email, &git2::Time::new(1_700_000_000 + step, 120)).unwrap();
    let committer = Signature::now("Integration Bot", "bot@example.invalid").unwrap();
    repo.commit(Some("HEAD"), &signature, &committer, &format!("Change {step}"), &tree, &parent.iter().collect::<Vec<_>>()).unwrap().to_string()
}

fn engine(source: &Path, data: &Path) -> (Engine, Arc<AttributionProvider>, Project) {
    let provider = Arc::new(AttributionProvider(std::sync::Mutex::new(None)));
    let engine = Engine::with_provider(data.into(), Arc::new(NoCredentials), provider.clone()).unwrap();
    engine.save_provider(config(), None, false).unwrap();
    let project = engine.open_project(source.into()).unwrap();
    (engine, provider, project)
}

fn prepare(engine: &Engine, project: &Project, base: &str, head: &str, mode: ComparisonMode) -> Prepared {
    // Every case must exercise its synthetic response rather than a prior cache.
    engine.clear_reports().unwrap();
    engine.prepare(Selection { project_id: project.id.clone(), base: base.into(), head: head.into(), focus: vec![Focus::Functional],
        description: String::new(), additional: false, original_report_id: None, mode }).unwrap()
}

fn diff(value: &Value, field: &str) -> String {
    value["commitAttribution"][field].as_str().unwrap_or_else(|| value["untrustedRepositoryDiff"].as_str().unwrap()).into()
}

fn line(diff: &str, needle: &str) -> u32 {
    diff.lines().find_map(|line| {
        let (index, text) = line.strip_prefix('[')?.split_once("] ")?;
        (text == needle).then(|| index.parse().unwrap())
    }).unwrap_or_else(|| panic!("Missing synthetic evidence: {needle}"))
}

fn related(prepared: &Prepared, id: &str, needle: &str) -> RelatedCommit {
    let value: Value = serde_json::from_str(&prepared.context).unwrap();
    let patches = diff(&value, "commitDiff");
    let final_diff = diff(&value, "finalDiff");
    let position = value["commitAttribution"]["commitIds"].as_array().unwrap().iter().position(|value| value.as_str() == Some(id)).unwrap() + 1;
    let mut current = 0;
    let commit_line = patches.lines().find_map(|line| {
        let (index, text) = line.strip_prefix('[')?.split_once("] ")?;
        if let Some(header) = text.strip_prefix("Commit ") { current = header.split(':').next().unwrap().parse::<usize>().unwrap(); }
        (current == position && text == needle).then(|| index.parse().unwrap())
    }).unwrap();
    RelatedCommit { commit_id: id.into(), evidence: vec![CommitEvidence { commit_line, final_line: line(&final_diff, needle) }] }
}

#[tokio::test(flavor = "current_thread")]
async fn attribution_supports_single_multiple_and_mailmapped_authors_in_both_modes_and_survives_offline_reopen() {
    for mode in [ComparisonMode::Cumulative, ComparisonMode::Commits] {
        for (count, multiple_authors) in [(1, false), (2, false), (2, true)] {
            let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
            let repo = Repository::init(source.path()).unwrap();
            let base = commit(&repo, "export const result = 'old';\nexport const retry = false;\n", "Fixture", "fixture@example.invalid", 0);
            let first = commit(&repo, "export const result = 'new';\nexport const retry = false;\n", "Alias", "alias@example.invalid", 1);
            let head = if count == 2 { commit(&repo, "export const result = 'new';\nexport const retry = true;\n",
                if multiple_authors { "Peter Smith" } else { "Anna Kovacs" }, if multiple_authors { "peter@example.invalid" } else { "anna@example.invalid" }, 2) } else { first.clone() };
            drop(repo);
            let before = repository_snapshot(source.path());
            let (engine, provider, project) = engine(source.path(), data.path());
            let prepared = prepare(&engine, &project, &base, &head, mode);
            assert!(prepared.context_bytes <= CONTEXT_LIMIT);
            if mode == ComparisonMode::Cumulative {
                let value: Value = serde_json::from_str(&prepared.context).unwrap();
                let original = repository::changes(source.path(), &base, &head).unwrap();
                let unnumbered = value["untrustedRepositoryDiff"].as_str().unwrap().lines().map(|line| line.split_once("] ").unwrap().1).collect::<Vec<_>>().join("\n") + "\n";
                assert_eq!(unnumbered, original.text, "Attribution must not shrink or alter the original comparison");
            }
            assert!(!prepared.context.contains("Anna Kovacs") && !prepared.context.contains("alias@example.invalid") && !prepared.context.contains("Integration Bot"));
            let mut pack = output();
            pack.hints[0].related_commits.push(related(&prepared, &first, "+export const result = 'new';"));
            if count == 2 { pack.hints[0].related_commits.push(related(&prepared, &head, "+export const retry = true;")); }
            *provider.0.lock().unwrap() = Some(pack);
            let report = engine.analyze(prepared.id, true).await.unwrap();
            assert_eq!(report.commit_details.len(), count);
            assert_eq!(report.commit_details[0].author, "Anna Kovacs");
            assert_eq!(report.commit_details[0].author_email, "anna@example.invalid");
            assert_eq!(report.commit_details[0].authored_at, 1_700_000_001);
            assert_eq!(report.commit_details.iter().map(|commit| &commit.author_email).collect::<std::collections::HashSet<_>>().len(), if multiple_authors { 2 } else { 1 });
            assert!(report.commit_details.iter().all(|commit| commit.id.starts_with(&commit.short_id)));
            assert_eq!(report.analysis.hints[0].action, output().hints[0].action);
            engine.save_check(&report.id, Check { hint_id: "fresh-result".into(), status: CheckStatus::Issue, note: "Saved tester note".into() }).unwrap();
            assert_eq!(repository_snapshot(source.path()), before);
            drop(engine); drop(source); // No repository or objects needed to display saved attribution.
            let reopened = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
            let saved = reopened.bootstrap().unwrap().workspace.reports.pop().unwrap();
            assert_eq!(saved.analysis.hints[0].related_commits.len(), count);
            assert_eq!(saved.commit_details[0].author, "Anna Kovacs");
            assert_eq!(reopened.session(&saved.id).unwrap().checks[0].note, "Saved tester note");
            // Actual old payloads omit both new fields and retain statuses/notes.
            let mut legacy = serde_json::to_value(&saved).unwrap();
            legacy.as_object_mut().unwrap().remove("commitDetails");
            legacy["analysis"]["hints"][0].as_object_mut().unwrap().remove("relatedCommits");
            std::fs::write(data.path().join(format!("report-v1-{}.json", wardlight_core::hash(saved.id.as_bytes()))), serde_json::to_vec(&legacy).unwrap()).unwrap();
            assert!(reopened.bootstrap().unwrap().workspace.reports[0].analysis.hints[0].related_commits.is_empty());
            assert!(matches!(reopened.session(&saved.id).unwrap().checks[0].status, CheckStatus::Issue));
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn forged_ambiguous_duplicate_and_wrong_commit_evidence_is_not_saved() {
    let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
    let repo = Repository::init(source.path()).unwrap();
    let base = commit(&repo, "export const result = 'old';\nexport const retry = false;\n", "Fixture", "fixture@example.invalid", 0);
    let first = commit(&repo, "export const result = 'new';\nexport const retry = false;\n", "Alias", "alias@example.invalid", 1);
    let head = commit(&repo, "export const result = 'new';\nexport const retry = true;\n", "Peter", "peter@example.invalid", 2);
    let (engine, provider, project) = engine(source.path(), data.path());
    for failure in ["forged", "abbreviated", "duplicate", "missing_line", "wrong_commit", "header", "no_evidence"] {
        let prepared = prepare(&engine, &project, &base, &head, ComparisonMode::Cumulative);
        let mut pack = output();
        let mut reference = related(&prepared, &first, "+export const result = 'new';");
        match failure {
            "forged" => reference.commit_id = "f".repeat(40),
            "abbreviated" => reference.commit_id.truncate(7),
            "duplicate" => pack.hints[0].related_commits.push(reference.clone()),
            "missing_line" => reference.evidence[0].commit_line = 9999,
            "wrong_commit" => reference.commit_id = head.clone(),
            "header" => reference.evidence[0].commit_line = 2,
            "no_evidence" => reference.evidence.clear(),
            _ => unreachable!(),
        }
        pack.hints[0].related_commits.push(reference);
        *provider.0.lock().unwrap() = Some(pack);
        let result = engine.analyze(prepared.id, true).await;
        if matches!(failure, "abbreviated" | "duplicate" | "no_evidence") {
            assert_eq!(result.err().unwrap().code, "invalid_response", "{failure}");
            assert!(engine.bootstrap().unwrap().workspace.reports.is_empty());
        } else {
            let report = result.unwrap();
            assert!(report.analysis.hints[0].related_commits.is_empty() && report.commit_details.is_empty(), "{failure}");
            assert_eq!(report.analysis.hints[0].action, output().hints[0].action);
        }
    }
    // Unsupported links do not erase independently supported contributions.
    let prepared = prepare(&engine, &project, &base, &head, ComparisonMode::Cumulative);
    let mut pack = output();
    let mut forged = related(&prepared, &first, "+export const result = 'new';"); forged.commit_id = "f".repeat(40);
    pack.hints[0].related_commits = vec![forged, related(&prepared, &head, "+export const retry = true;")];
    *provider.0.lock().unwrap() = Some(pack);
    let report = engine.analyze(prepared.id, true).await.unwrap();
    assert_eq!(report.analysis.hints[0].related_commits.len(), 1);
    assert_eq!(report.commit_details[0].id, head);
    // Ambiguous relevance remains unresolved without changing the test advice.
    let prepared = prepare(&engine, &project, &base, &head, ComparisonMode::Cumulative);
    *provider.0.lock().unwrap() = Some(output());
    let report = engine.analyze(prepared.id, true).await.unwrap();
    assert!(report.analysis.hints[0].related_commits.is_empty() && report.commit_details.is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn reverted_and_superseded_intermediate_changes_cannot_claim_active_attribution() {
    for reverted in [true, false] {
        let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
        let repo = Repository::init(source.path()).unwrap();
        let base = commit(&repo, "export const result = 'old';\nexport const retry = false;\n", "Fixture", "fixture@example.invalid", 0);
        let first = commit(&repo, "export const result = 'temporary';\nexport const retry = false;\n", "Alias", "alias@example.invalid", 1);
        let head = commit(&repo, &format!("export const result = '{}';\nexport const retry = true;\n", if reverted { "old" } else { "final" }), "Peter", "peter@example.invalid", 2);
        let (engine, provider, project) = engine(source.path(), data.path());
        let prepared = prepare(&engine, &project, &base, &head, ComparisonMode::Commits);
        let value: Value = serde_json::from_str(&prepared.context).unwrap();
        let patches = diff(&value, "commitDiff"); let final_diff = diff(&value, "finalDiff");
        let mut pack = output();
        pack.hints[0].related_commits = vec![RelatedCommit { commit_id: first.clone(), evidence: vec![CommitEvidence {
            commit_line: line(&patches, "+export const result = 'temporary';"), final_line: line(&final_diff, "+export const retry = true;") }] }];
        *provider.0.lock().unwrap() = Some(pack);
        assert!(engine.analyze(prepared.id, true).await.unwrap().analysis.hints[0].related_commits.is_empty());
        if !reverted {
            // The old removal survives, but cannot establish the intermediate replacement as active.
            let prepared = prepare(&engine, &project, &base, &head, ComparisonMode::Commits);
            let mut pack = output(); pack.hints[0].related_commits.push(related(&prepared, &first, "-export const result = 'old';"));
            *provider.0.lock().unwrap() = Some(pack);
            assert!(engine.analyze(prepared.id, true).await.unwrap().analysis.hints[0].related_commits.is_empty());
        }
        let prepared = prepare(&engine, &project, &base, &head, ComparisonMode::Commits);
        let mut pack = output(); pack.hints[0].related_commits.push(related(&prepared, &head, "+export const retry = true;"));
        *provider.0.lock().unwrap() = Some(pack);
        let report = engine.analyze(prepared.id, true).await.unwrap();
        assert_eq!(report.commit_details.len(), 1); assert_eq!(report.commit_details[0].id, head);
    }
}

#[tokio::test(flavor = "current_thread")]
async fn pure_deletions_can_be_related_without_an_added_line() {
    let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
    let repo = Repository::init(source.path()).unwrap();
    let base = commit(&repo, "export const result = 'old';\nexport const retry = false;\n", "Fixture", "fixture@example.invalid", 0);
    let head = commit(&repo, "export const result = 'old';\n", "Alias", "alias@example.invalid", 1);
    let (engine, provider, project) = engine(source.path(), data.path());
    let prepared = prepare(&engine, &project, &base, &head, ComparisonMode::Cumulative);
    let mut pack = output(); pack.hints[0].related_commits.push(related(&prepared, &head, "-export const retry = false;"));
    *provider.0.lock().unwrap() = Some(pack);
    assert_eq!(engine.analyze(prepared.id, true).await.unwrap().commit_details[0].id, head);
}

#[tokio::test(flavor = "current_thread")]
async fn divergent_or_large_histories_preserve_cumulative_analysis_without_guessing() {
    for large in [false, true] {
        let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
        let repo = Repository::init(source.path()).unwrap();
        let initial = commit(&repo, "export const result = 'old';\n", "Fixture", "fixture@example.invalid", 0);
        let base = commit(&repo, "export const result = 'branch';\n", "Alias", "alias@example.invalid", 1);
        if !large { repo.set_head_detached(git2::Oid::from_str(&initial).unwrap()).unwrap(); }
        let mut head = String::new();
        for step in 2..(if large { 103 } else { 3 }) {
            head = commit(&repo, &format!("export const result = '{step}';\n"), "Alias", "alias@example.invalid", step);
        }
        let (engine, provider, project) = engine(source.path(), data.path());
        let prepared = prepare(&engine, &project, &base, &head, ComparisonMode::Cumulative);
        let value: Value = serde_json::from_str(&prepared.context).unwrap();
        assert!(value["commitAttribution"].is_null());
        assert!(prepared.summary.commits.is_empty());
        assert_eq!(prepared.summary.included_files, 1);
        assert!(prepared.context.contains("-export const result = 'branch';"));
        *provider.0.lock().unwrap() = Some(output());
        let report = engine.analyze(prepared.id, true).await.unwrap();
        assert!(report.commit_details.is_empty());
        assert_eq!(report.analysis.hints[0].action, output().hints[0].action);
    }
}

#[tokio::test(flavor = "current_thread")]
async fn merged_changes_retain_original_authors_without_automatically_crediting_the_integrator() {
    let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
    let repo = Repository::init(source.path()).unwrap();
    let base = commit(&repo, "export const result = 'old';\nexport const retry = false;\n", "Fixture", "fixture@example.invalid", 0);
    let left = commit(&repo, "export const result = 'new';\nexport const retry = false;\n", "Alias", "alias@example.invalid", 1);
    repo.set_head_detached(git2::Oid::from_str(&base).unwrap()).unwrap();
    let right = commit(&repo, "export const result = 'old';\nexport const retry = true;\n", "Peter Smith", "peter@example.invalid", 2);
    repo.set_head_detached(git2::Oid::from_str(&left).unwrap()).unwrap();
    let left_commit = repo.find_commit(git2::Oid::from_str(&left).unwrap()).unwrap();
    let right_commit = repo.find_commit(git2::Oid::from_str(&right).unwrap()).unwrap();
    let left_tree = left_commit.tree().unwrap();
    let mut tree = repo.treebuilder(Some(&left_tree)).unwrap();
    tree.insert("request.ts", repo.blob(b"export const result = 'new';\nexport const retry = true;\nexport const confirm = true;\n").unwrap(), 0o100644).unwrap();
    let tree = repo.find_tree(tree.write().unwrap()).unwrap();
    let signature = Signature::now("Merge Integrator", "merge@example.invalid").unwrap();
    let head = repo.commit(Some("HEAD"), &signature, &signature, "Merge fixture", &tree, &[&left_commit, &right_commit]).unwrap().to_string();
    let (engine, provider, project) = engine(source.path(), data.path());
    let prepared = prepare(&engine, &project, &base, &head, ComparisonMode::Commits);
    assert_eq!(prepared.summary.commits.len(), 3);
    let mut pack = output();
    pack.hints[0].related_commits = vec![related(&prepared, &left, "+export const result = 'new';"), related(&prepared, &right, "+export const retry = true;")];
    *provider.0.lock().unwrap() = Some(pack);
    let report = engine.analyze(prepared.id, true).await.unwrap();
    assert_eq!(report.commit_details.len(), 2);
    assert!(!report.commit_details.iter().any(|commit| commit.id == head || commit.author == "Merge Integrator"));

    // An inherited branch change cannot make the integrator its first contact.
    let prepared = prepare(&engine, &project, &base, &head, ComparisonMode::Commits);
    let mut pack = output(); pack.hints[0].related_commits.push(related(&prepared, &head, "+export const retry = true;"));
    *provider.0.lock().unwrap() = Some(pack);
    assert!(engine.analyze(prepared.id, true).await.unwrap().analysis.hints[0].related_commits.is_empty());

    // Distinct changes introduced by the merge itself can still be associated.
    let prepared = prepare(&engine, &project, &base, &head, ComparisonMode::Commits);
    let mut pack = output(); pack.hints[0].related_commits.push(related(&prepared, &head, "+export const confirm = true;"));
    *provider.0.lock().unwrap() = Some(pack);
    assert_eq!(engine.analyze(prepared.id, true).await.unwrap().commit_details[0].author, "Merge Integrator");
}

#[tokio::test(flavor = "current_thread")]
async fn reverted_then_reintroduced_text_and_repeated_occurrences_remain_ambiguous() {
    for mode in [ComparisonMode::Cumulative, ComparisonMode::Commits] {
        for repeated_occurrences in [false, true] {
            let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
            let repo = Repository::init(source.path()).unwrap();
            let old = "export const result = 'old';\n";
            let new = "export const result = 'new';\n";
            let base = commit(&repo, &old.repeat(if repeated_occurrences { 2 } else { 1 }), "Fixture", "fixture@example.invalid", 0);
            let first = commit(&repo, &new.repeat(if repeated_occurrences { 2 } else { 1 }), "Alias", "alias@example.invalid", 1);
            let head = if repeated_occurrences { first.clone() } else {
                commit(&repo, old, "Reverter", "reverter@example.invalid", 2);
                commit(&repo, new, "Peter", "peter@example.invalid", 3)
            };
            let (engine, provider, project) = engine(source.path(), data.path());
            for id in std::collections::HashSet::from([first, head.clone()]) {
                let prepared = prepare(&engine, &project, &base, &head, mode);
                let mut pack = output(); pack.hints[0].related_commits.push(related(&prepared, &id, "+export const result = 'new';"));
                *provider.0.lock().unwrap() = Some(pack);
                let report = engine.analyze(prepared.id, true).await.unwrap();
                assert!(report.analysis.hints[0].related_commits.is_empty() && report.commit_details.is_empty());
                assert_eq!(report.analysis.hints[0].action, output().hints[0].action);
            }
            let prepared = prepare(&engine, &project, &base, &head, mode);
            *provider.0.lock().unwrap() = Some(output());
            let report = engine.analyze(prepared.id, true).await.unwrap();
            assert!(report.commit_details.is_empty());
            assert_eq!(report.analysis.hints[0].action, output().hints[0].action);
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn incomplete_patches_leave_attribution_unavailable_without_reducing_analysis_scope() {
    for mode in [ComparisonMode::Cumulative, ComparisonMode::Commits] {
        let source = tempfile::tempdir().unwrap(); let data = tempfile::tempdir().unwrap();
        let repo = Repository::init(source.path()).unwrap();
        let base = commit(&repo, "export const result = 'old';\n", "Fixture", "fixture@example.invalid", 0);
        let text: String = (0..700).map(|index| format!("export const result_{index} = 'new';\n")).collect();
        let head = commit(&repo, &text, "Alias", "alias@example.invalid", 1);
        let (engine, provider, project) = engine(source.path(), data.path());
        let prepared = prepare(&engine, &project, &base, &head, mode);
        assert!(prepared.summary.truncated);
        assert!(prepared.context_bytes <= CONTEXT_LIMIT);
        let value: Value = serde_json::from_str(&prepared.context).unwrap();
        assert!(value["commitAttribution"].is_null());
        assert!(value["untrustedRepositoryDiff"].as_str().unwrap().contains("+export const result_0"));
        let mut pack = output();
        pack.hints[0].related_commits.push(RelatedCommit { commit_id: head.clone(), evidence: vec![CommitEvidence { commit_line: 1, final_line: 1 }] });
        *provider.0.lock().unwrap() = Some(pack);
        assert!(engine.analyze(prepared.id, true).await.unwrap().commit_details.is_empty());
    }
}
