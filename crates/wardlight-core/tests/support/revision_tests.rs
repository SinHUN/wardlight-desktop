use super::*;
use std::collections::HashMap;

fn commit(repo: &Repository, subject: &str, seconds: i64, parent: Option<git2::Oid>) -> git2::Oid {
    let author = Signature::new("Fixture", "fixture@example.invalid", &git2::Time::new(seconds - 500, -300)).unwrap();
    let committer = Signature::new("Fixture", "fixture@example.invalid", &git2::Time::new(seconds, 120)).unwrap();
    let tree = repo.find_tree(repo.treebuilder(None).unwrap().write().unwrap()).unwrap();
    let parent = parent.map(|id| repo.find_commit(id).unwrap());
    repo.commit(None, &author, &committer, subject, &tree, &parent.iter().collect::<Vec<_>>()).unwrap()
}

#[test]
fn searches_old_history_and_other_branches_without_duplicates_or_repository_writes() {
    let source = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let repo = Repository::init(source.path()).unwrap();
    let old = commit(&repo, "Recover ACCOUNT settings\n\nHandle expired recovery codes", 1000, None);
    let mut head = old;
    for index in 0..100 { head = commit(&repo, &format!("Routine change mentioning {old}"), 2000 + index, Some(head)); }
    repo.reference("refs/heads/main", head, true, "fixture").unwrap();
    repo.reference("refs/heads/recovery", old, true, "fixture").unwrap();
    repo.reference("refs/tags/recovery-start", old, true, "fixture").unwrap();
    let side = commit(&repo, "Independent billing change", 3000, None);
    repo.reference("refs/heads/billing", side, true, "fixture").unwrap();
    repo.set_head("refs/heads/main").unwrap();
    let before = repository_snapshot(source.path());
    let engine = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
    let project = engine.open_project(source.path().into()).unwrap();
    assert!(!project.commits.iter().any(|c| c.value == old.to_string()));
    for needle in ["account".to_owned(), "EXPIRED recovery codes".to_owned(), old.to_string()[5..14].to_owned(), old.to_string()[..9].to_owned(), old.to_string(), "recovery".to_owned()] {
        let result = engine.search_revisions(&project.id, &needle).unwrap();
        assert_eq!(result.matches[0].revision.value, old.to_string());
        assert_eq!(result.matches.iter().filter(|m| m.revision.value == old.to_string()).count(), 1);
        assert_eq!(result.matches[0].references.len(), 2);
        assert_eq!(result.matches[0].revision.committed_at, 1000);
    }
    assert_eq!(engine.search_revisions(&project.id, "billing").unwrap().matches[0].revision.value, side.to_string());
    let named = engine.resolve_revision(&project.id, "recovery").unwrap();
    assert_eq!(named.reference.as_deref(), Some("refs/heads/recovery"));
    assert_eq!(named.subject, "Recover ACCOUNT settings");
    assert_eq!(engine.resolve_revision(&project.id, &named.short_id).unwrap().value, old.to_string());
    assert!(engine.resolve_revision(&project.id, "ACCOUNT settings").is_err());
    assert_eq!(engine.search_revisions(&project.id, "routine").unwrap().matches.len(), 30);
    assert!(engine.search_revisions(&project.id, "routine").unwrap().limited);
    assert!(engine.search_revisions(&project.id, "not-found").unwrap().matches.is_empty());
    assert!(engine.search_revisions(&project.id, &"x".repeat(201)).is_err());
    assert!(engine.search_revisions("not-opened", "main").is_err());
    assert_eq!(repository_snapshot(source.path()), before);
}

#[test]
fn ambiguous_names_and_hashes_require_explicit_confirmation_and_git_abbreviations_are_unique() {
    let source = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let repo = Repository::init(source.path()).unwrap();
    repo.config().unwrap().set_i32("core.abbrev", 4).unwrap();
    let mut seen = HashMap::new();
    let mut collision = None;
    for index in 0..5000 {
        let id = commit(&repo, &format!("Collision fixture {index}"), 1000 + index, None);
        let prefix = id.to_string()[..4].to_owned();
        if let Some(previous) = seen.insert(prefix.clone(), id) { collision = Some((previous, id, prefix)); break; }
    }
    let (first, second, prefix) = collision.expect("Deterministic synthetic objects have a short prefix collision");
    repo.reference("refs/heads/main", first, true, "fixture").unwrap();
    repo.reference("refs/heads/shared", first, true, "fixture").unwrap();
    repo.reference("refs/tags/shared", second, true, "fixture").unwrap();
    repo.set_head("refs/heads/main").unwrap();
    let engine = Engine::new(data.path().into(), Arc::new(NoCredentials)).unwrap();
    let project = engine.open_project(source.path().into()).unwrap();
    assert_eq!(engine.resolve_revision(&project.id, "shared").err().unwrap().code, "ambiguous_revision");
    assert_eq!(engine.resolve_revision(&project.id, &prefix).err().unwrap().code, "ambiguous_revision");
    assert_eq!(engine.resolve_revision(&project.id, "refs/tags/shared").unwrap().value, second.to_string());
    for id in [first, second] {
        let resolved = engine.resolve_revision(&project.id, &id.to_string()).unwrap();
        assert!(resolved.short_id.len() > 4);
        assert_eq!(engine.resolve_revision(&project.id, &resolved.short_id).unwrap().value, id.to_string());
    }
    repo.find_reference("refs/heads/shared").unwrap().delete().unwrap();
    assert!(engine.resolve_revision(&project.id, "refs/heads/shared").is_err());
}
