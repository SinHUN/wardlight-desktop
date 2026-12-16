use crate::{model::*, repository};
use git2::{Oid, Repository, Sort};
use std::{collections::{HashMap, HashSet}, time::{Duration, Instant}};

const MAX_REFS: usize = 2048;
const MAX_HISTORY: usize = 20_000;
const MAX_RESULTS: usize = 30;
const SEARCH_TIME: Duration = Duration::from_millis(250);

fn query(value: &str) -> Result<&str> {
    if value.len() > 200 || value.chars().any(char::is_control) {
        return Err(AppError::new("selection", "Use a shorter search or reference, on a single line."));
    }
    Ok(value.trim())
}

fn ambiguous() -> AppError { AppError::new("ambiguous_revision", "More than one revision matches. Use a longer hash or choose a specific commit, branch, or tag.") }
fn unavailable() -> AppError { AppError::new("selection", "That revision is unavailable locally. Choose a result or enter a valid reference.") }

// Picker confirmation remains Git's prefix-based resolution, never substring or
// subject search. Explicit namespaces disambiguate equally named branches/tags.
pub fn resolve(repo: &Repository, value: &str) -> Result<Revision> {
    let value = query(value)?;
    if value.is_empty() { return Err(unavailable()); }
    let mut named = None;
    if !value.starts_with("refs/") && value != "HEAD" && !(value.len() == 40 && value.bytes().all(|c| c.is_ascii_hexdigit())) {
        // Git's normal short-name namespaces, without scanning every reference.
        for candidate in [value.to_owned(), format!("refs/{value}"), format!("refs/tags/{value}"), format!("refs/heads/{value}"), format!("refs/remotes/{value}"), format!("refs/remotes/{value}/HEAD")] {
            let Ok(reference) = repo.find_reference(&candidate) else { continue; };
            let name = reference.name().map_err(|_| unavailable())?;
            if named.as_deref().is_some_and(|previous| previous != name) { return Err(ambiguous()); }
            named = Some(name.to_owned());
        }
    }
    let identity = named.as_deref().unwrap_or(value);
    let object = repo.revparse_single(identity).map_err(|error| if error.code() == git2::ErrorCode::Ambiguous { ambiguous() } else { unavailable() })?;
    let commit = object.peel_to_commit().map_err(|_| unavailable())?;
    let mut revision = repository::revision(&commit);
    if repo.find_reference(identity).is_ok() { revision.reference = Some(identity.to_owned()); }
    Ok(revision)
}

fn rank(id: &str, subject: &str, names: &[RevisionReference], query: &str) -> Option<u8> {
    if query.is_empty() || id == query || names.iter().any(|name| name.value.to_lowercase() == query || name.name.to_lowercase() == query) { Some(0) }
    else if id.starts_with(query) { Some(1) }
    else if id.contains(query) { Some(2) }
    else if subject.to_lowercase().contains(query) || names.iter().any(|name| name.name.to_lowercase().contains(query) || name.value.to_lowercase().contains(query)) { Some(3) }
    else { None }
}

pub fn search(repo: &Repository, value: &str) -> Result<RevisionSearch> {
    let value = query(value)?;
    let needle = value.to_lowercase();
    let deadline = Instant::now() + SEARCH_TIME;
    let mut limited = false;
    let mut names: HashMap<Oid, Vec<RevisionReference>> = HashMap::new();
    let mut walk = repo.revwalk().map_err(|_| unavailable())?;
    walk.set_sorting(Sort::TIME).map_err(|_| unavailable())?;
    if let Ok(head) = repo.head().and_then(|r| r.peel_to_commit()) { walk.push(head.id()).map_err(|_| unavailable())?; }
    for (index, reference) in repo.references().map_err(|_| unavailable())?.enumerate() {
        if index >= MAX_REFS || Instant::now() >= deadline { limited = true; break; }
        let reference = reference.map_err(|_| unavailable())?;
        if !(reference.is_branch() || reference.is_remote() || reference.is_tag()) { continue; }
        let (Ok(name), Ok(full), Ok(commit)) = (reference.shorthand(), reference.name(), reference.peel_to_commit()) else { continue; };
        if full.len() > 200 { limited = true; continue; }
        walk.push(commit.id()).map_err(|_| unavailable())?;
        names.entry(commit.id()).or_default().push(RevisionReference { value: full.to_owned(), name: name.chars().filter(|c| !c.is_control()).take(160).collect(), kind: if reference.is_tag() { "tag" } else { "branch" } });
    }
    // An exact/prefix reference can point beyond the history/time window. Include
    // its object directly without weakening Git's confirmation/ambiguity rules.
    // Typing must not evaluate history-search revision expressions (e.g. :/text).
    let direct = if value.len() >= 4 && value.len() <= 40 && value.bytes().all(|c| c.is_ascii_hexdigit()) {
        repo.revparse_single(value).ok().and_then(|o| o.peel_to_commit().ok()).map(|c| c.id())
    } else if value.is_empty() { None } else {
        repo.find_reference(value).or_else(|_| repo.resolve_reference_from_short_name(value)).ok().and_then(|r| r.peel_to_commit().ok()).map(|c| c.id())
    };
    let mut visited = HashSet::new();
    let mut candidates = Vec::new();
    for (index, id) in direct.into_iter().map(Ok).chain(walk).enumerate() {
        if index >= MAX_HISTORY || (index > 0 && Instant::now() >= deadline) { limited = true; break; }
        let id = id.map_err(|_| unavailable())?;
        if !visited.insert(id) { continue; }
        let commit = repo.find_commit(id).map_err(|_| unavailable())?;
        let mut aliases = names.remove(&id).unwrap_or_default();
        let message = commit.message().unwrap_or("Commit");
        let message = if let Some((end, _)) = message.char_indices().nth(4096) { limited = true; &message[..end] } else { message };
        let Some(score) = rank(&id.to_string(), message, &aliases, &needle) else { continue; };
        aliases.sort_by_key(|name| (name.name.to_lowercase() != needle && name.value.to_lowercase() != needle, name.value.clone()));
        if aliases.len() > 8 { aliases.truncate(8); limited = true; }
        candidates.push((score, RevisionMatch { revision: repository::revision(&commit), references: aliases }));
        // Empty search is intentionally just a small recent browse view.
        if value.is_empty() && candidates.len() == MAX_RESULTS { limited = true; break; }
    }
    candidates.sort_by(|(a, left), (b, right)| a.cmp(b).then_with(|| right.revision.committed_at.cmp(&left.revision.committed_at)).then_with(|| left.revision.value.cmp(&right.revision.value)));
    if candidates.len() > MAX_RESULTS { candidates.truncate(MAX_RESULTS); limited = true; }
    Ok(RevisionSearch { matches: candidates.into_iter().map(|(_, item)| item).collect(), limited })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranking_prefers_exact_then_prefix_fragment_and_subject() {
        let refs = [RevisionReference { value: "refs/heads/main".into(), name: "main".into(), kind: "branch" }];
        assert_eq!(rank("abcdef", "account", &[], "abcdef"), Some(0));
        assert_eq!(rank("abcdef", "account", &[], "abc"), Some(1));
        assert_eq!(rank("abcdef", "account", &[], "cde"), Some(2));
        assert_eq!(rank("abcdef", "Account recovery", &[], "recovery"), Some(3));
        assert_eq!(rank("abcdef", "account", &refs, "main"), Some(0));
        assert_eq!(rank("abcdef", "account", &[], "missing"), None);
    }
}
