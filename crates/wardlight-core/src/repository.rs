use crate::model::*;
use git2::{DiffOptions, ObjectType, Oid, Patch, Repository, RepositoryOpenFlags, Sort};
use std::{fs, io::Read, path::{Path, PathBuf}};

#[derive(Clone)]
pub struct Changes { pub summary: ChangeSummary, pub text: String }

fn repo_error() -> AppError {
    AppError::new("repository", "This folder could not be read as a local Git repository. Check its location and permissions.")
}

fn git_open_error(error: git2::Error) -> AppError {
    if error.code() == git2::ErrorCode::Owner {
        AppError::new("repository_ownership", "Git blocked this repository because its folder belongs to another operating system account. Ask the owner or administrator to correct the folder ownership, then open it again.")
    } else { repo_error() }
}

pub fn open(path: &Path) -> Result<Repository> {
    check_metadata(path)?;
    // Force a bare view of the metadata even for a normal checkout. This prevents
    // diff processing from consulting source-tree files or attributes.
    let metadata = if path.join(".git").is_dir() { path.join(".git") } else { path.to_path_buf() };
    let repo = Repository::open_ext(&metadata, RepositoryOpenFlags::NO_SEARCH | RepositoryOpenFlags::NO_DOTGIT | RepositoryOpenFlags::BARE, std::iter::empty::<&Path>())
        .map_err(git_open_error)?;
    // Alternate object stores could silently read beyond the explicitly selected repository.
    if repo.path().join("objects/info/alternates").exists()
        || repo.commondir().join("objects/info/alternates").exists() {
        return Err(AppError::new("repository", "Repositories using an external object store are not supported."));
    }
    Ok(repo)
}

fn check_metadata(root: &Path) -> Result<()> {
    let metadata_root = if root.join(".git").exists() { root.join(".git") }
        else if root.join("HEAD").is_file() && root.join("objects").is_dir() { root.to_path_buf() }
        else { return Err(repo_error()); };
    let outside = || AppError::new("repository", "Choose a self-contained repository. Linked worktrees, symbolic links in Git metadata, and external object stores are not supported.");
    // Reject gitdir pointer files and symlink/junction metadata before libgit2 opens it.
    // Git objects are read directly; source-tree symlinks are never dereferenced.
    let canonical_root = root.canonicalize().map_err(|_| repo_error())?;
    if metadata_root.join("commondir").exists() || metadata_root.join("objects/info/alternates").exists() { return Err(outside()); }
    let mut pending = vec![metadata_root];
    let mut examined = 0usize;
    while let Some(path) = pending.pop() {
        examined += 1;
        if examined > 100_000 { return Err(AppError::new("limit", "This repository's Git metadata exceeds the initial safety limit.")); }
        let metadata = fs::symlink_metadata(&path).map_err(|_| repo_error())?;
        if metadata.file_type().is_symlink() { return Err(outside()); }
        #[cfg(windows)] {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 { return Err(outside()); }
        }
        if !path.canonicalize().map_err(|_| repo_error())?.starts_with(&canonical_root) { return Err(outside()); }
        if path.file_name().is_some_and(|n| n == ".git") && !metadata.is_dir() { return Err(outside()); }
        if metadata.is_dir() {
            for entry in fs::read_dir(&path).map_err(|_| repo_error())? {
                pending.push(entry.map_err(|_| repo_error())?.path());
                if examined + pending.len() > 100_000 { return Err(AppError::new("limit", "This repository's Git metadata exceeds the initial safety limit.")); }
            }
        }
    }
    let config_path = if root.join(".git").is_dir() { root.join(".git/config") } else { root.join("config") };
    let mut config = String::new();
    fs::File::open(config_path).map_err(|_| repo_error())?.take(128_001).read_to_string(&mut config).map_err(|_| repo_error())?;
    if config.len() > 128_000 || config.lines().any(|line| line.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase().starts_with("[include")) {
        return Err(AppError::new("repository", "Repositories with included Git configuration are not supported. Choose a self-contained repository."));
    }
    Ok(())
}

pub fn inspect(path: &Path, id: String) -> Result<Project> {
    let repo = open(path)?;
    let head = repo.head().and_then(|h| h.peel_to_commit()).map_err(|_| AppError::new("repository", "Choose a repository with at least one commit."))?;
    let mut refs = Vec::new();
    for reference in repo.references().map_err(|_| repo_error())?.take(300).flatten() {
        if reference.is_branch() || reference.is_tag() || reference.is_remote() {
            if let (Ok(name), Ok(commit)) = (reference.shorthand(), reference.peel_to_commit()) {
                let mut item = revision(&commit);
                item.label = name.chars().filter(|c| !c.is_control()).take(160).collect();
                item.reference = reference.name().ok().filter(|name| name.len() <= 200).map(str::to_owned);
                refs.push(item);
            }
        }
    }
    let mut walk = repo.revwalk().map_err(|_| repo_error())?;
    walk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME).map_err(|_| repo_error())?;
    walk.push(head.id()).map_err(|_| repo_error())?;
    let commits = walk.take(80).flatten().filter_map(|oid| repo.find_commit(oid).ok()).map(|commit| revision(&commit)).collect();
    Ok(Project {
        id, name: path.file_name().unwrap_or_default().to_string_lossy().into(),
        path: path.to_string_lossy().into(), head: head.id().to_string(), refs, commits,
    })
}

pub(crate) fn revision(commit: &git2::Commit<'_>) -> Revision {
    let summary = commit.summary().ok().flatten().unwrap_or("Commit");
    let label: String = if likely_sensitive(summary) { "Commit".into() }
        else { summary.chars().filter(|c| !c.is_control()).take(100).collect() };
    let short_id = commit.as_object().short_id().ok().and_then(|id| id.as_str().ok().map(str::to_owned)).unwrap_or_else(|| commit.id().to_string());
    Revision { value: commit.id().to_string(), subject: label.clone(), label, short_id, committed_at: commit.time().seconds(), reference: None }
}

pub fn resolve(repo: &Repository, revision: &str) -> Result<Oid> {
    if revision.is_empty() || revision.len() > 200 || revision.chars().any(|c| c.is_control()) {
        return Err(AppError::new("selection", "Choose a valid base and target revision."));
    }
    repo.revparse_single(revision).and_then(|o| o.peel(ObjectType::Commit)).map(|o| o.id())
        .map_err(|_| AppError::new("selection", "That revision is unavailable locally. Choose a commit or branch already in this repository."))
}

pub fn safe_path(path: &Path) -> bool {
    let text = path.to_string_lossy().replace('\\', "/").to_lowercase();
    if path.is_absolute() || path.components().any(|c| !matches!(c, std::path::Component::Normal(_))) { return false; }
    let denied = ["node_modules", "vendor", "dist", "build", "target", ".git", ".aws", ".ssh", "coverage", ".next", "secrets", "credentials"];
    if text.split('/').any(|p| denied.contains(&p) || p.starts_with(".env") || p.contains("credential") || p.contains("secret") || p == "id_rsa" || p == "id_ed25519") { return false; }
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    if crate::dependency_metadata::supported(path) || [".nvmrc", ".node-version", ".python-version", ".ruby-version", "podfile", "gemfile"].contains(&name.as_str()) { return true; }
    if ["cargo.lock", "package-lock.json", "npm-shrinkwrap.json", "pnpm-lock.yaml", "yarn.lock", "poetry.lock", "composer.lock", "gemfile.lock"].contains(&name.as_str())
        || name.ends_with(".min.js") || name.ends_with(".map") { return false; }
    let extension = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    matches!(extension.as_str(), "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "java" | "kt" | "kts" | "gradle" | "cs" | "csproj" | "fsproj" | "vbproj" | "props" | "targets" | "go" | "rb" | "php" | "swift" | "pbxproj" | "xcconfig" | "c" | "cpp" | "h" | "html" | "css" | "scss" | "vue" | "svelte" | "md" | "txt" | "json" | "yaml" | "yml" | "toml" | "sql" | "xml" | "graphql" | "proto" | "feature")
}

pub fn likely_sensitive(text: &str) -> bool {
    let lower = text.to_lowercase();
    if ["-----begin", "private_key", "private key", "api_key", "apikey", "api-key", "client_secret", "access_token", "authorization:", "bearer ", "ghp_", "github_pat_", "sk-proj-", "akia"].iter().any(|marker| lower.contains(marker)) { return true; }
    // Normalize assignment syntax so JSON quotes and YAML spacing cannot bypass
    // the same safeguard used for environment-style credentials.
    let assignments: String = lower.chars().filter(|c| !c.is_whitespace() && *c != '"' && *c != '\'').collect();
    if ["password=", "password:", "passwd=", "passwd:", "pwd=", "pwd:", "token=", "token:", "secret=", "secret:", "authorization=", "authorization:", "privatekey", "secret_access_key"].iter().any(|marker| assignments.contains(marker)) { return true; }
    lower.split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
        .any(|word| word.starts_with("sk-") && word.len() >= 20)
}

fn eligible_blob(repo: &Repository, oid: Oid, mode: git2::FileMode, limit: usize) -> bool {
    if oid.is_zero() { return true; }
    if !matches!(mode, git2::FileMode::Blob | git2::FileMode::BlobExecutable) { return false; }
    let Ok((size, kind)) = repo.odb().and_then(|odb| odb.read_header(oid)) else { return false; };
    if size > limit || kind != ObjectType::Blob { return false; }
    let Ok(blob) = repo.find_blob(oid) else { return false; };
    if blob.size() > limit || blob.is_binary() { return false; }
    // Inspect only submitted diff text for credential keywords below. An
    // unchanged identifier or privacy-filter definition must not exclude an
    // unrelated source change. PEM material remains excluded at blob level,
    // including changes whose hunk no longer contains the key header.
    std::str::from_utf8(blob.content()).map(|text| !contains_private_key(text) && !xml_contains_credentials(text)).unwrap_or(false)
}

fn xml_contains_credentials(text: &str) -> bool {
    if !text.trim_start_matches('\u{feff}').trim_start().starts_with('<') { return false; }
    let compact: String = text.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    ["password", "passwd", "secret", "token", "apikey", "api_key", "clientsecret", "client_secret", "privatekey"].iter()
        .any(|key| compact.contains(&format!("<{key}")) || compact.contains(&format!(":{key}"))
            || compact.contains(&format!("{key}=")) || compact.contains(&format!("<key>{key}</key>")))
}

fn contains_private_key(text: &str) -> bool {
    text.split("-----BEGIN ").skip(1).any(|section| {
        matches!(section.split("-----").next().unwrap_or(""), "PRIVATE KEY" | "ENCRYPTED PRIVATE KEY" | "RSA PRIVATE KEY" | "EC PRIVATE KEY" | "DSA PRIVATE KEY" | "OPENSSH PRIVATE KEY")
    })
}

fn strip_hunk_labels(patch: &str) -> String {
    let mut result = String::with_capacity(patch.len());
    for line in patch.lines() {
        // Git may append a distant unchanged declaration after the closing @@.
        // Keep the actual hunk coordinates/content, without this heuristic label.
        let line = if line.starts_with("@@ ") {
            line[2..].find("@@").map(|end| &line[..end + 4]).unwrap_or(line)
        } else { line };
        result.push_str(line);
        result.push('\n');
    }
    result
}

pub fn changes(path: &Path, base: &str, head: &str) -> Result<Changes> {
    let repo = open(path)?;
    let base = crate::ranges::resolve_base(&repo, base)?;
    let head = resolve(&repo, head)?;
    changes_in(&repo, base, head)
}

pub(crate) fn changes_in(repo: &Repository, base: Oid, head: Oid) -> Result<Changes> {
    diff_in(repo, base, head, CONTEXT_LIMIT - 8000, 40)
}

pub(crate) fn changes_by_commit(repo: &Repository, base: Oid, head: Oid) -> Result<Changes> {
    changes_by_commit_bounded(repo, base, head, CONTEXT_LIMIT - 8000)
}

pub(crate) fn changes_by_commit_bounded(repo: &Repository, base: Oid, head: Oid, budget: usize) -> Result<Changes> {
    let commits = crate::ranges::commits(repo, base, head)?;
    let mut result = Changes { summary: ChangeSummary {
        base: base.to_string(), head: head.to_string(), changed_files: 0, included_files: 0,
        excluded_files: 0, truncated: false, commits: commits.iter().map(|c| c.id.clone()).collect(),
    }, text: String::new() };
    for (index, commit) in commits.into_iter().enumerate() {
        // Only hashes enter AI context; commit messages can contain private data.
        let header = format!("\nCommit {}: {} (compared with first parent {}):\n", index + 1, commit.id, commit.parent);
        let available = budget.saturating_sub(result.text.len());
        let piece = diff_in(repo, Oid::from_str(&commit.parent).map_err(|_| repo_error())?, Oid::from_str(&commit.id).map_err(|_| repo_error())?, available.saturating_sub(header.len()), 40usize.saturating_sub(result.summary.included_files))?;
        result.summary.changed_files += piece.summary.changed_files;
        result.summary.included_files += piece.summary.included_files;
        result.summary.excluded_files += piece.summary.excluded_files;
        result.summary.truncated |= piece.summary.truncated;
        if !piece.text.is_empty() { result.text.push_str(&header); result.text.push_str(&piece.text); }
    }
    Ok(result)
}

pub(crate) fn diff_in(repo: &Repository, base: Oid, head: Oid, budget: usize, file_budget: usize) -> Result<Changes> {
    let base_tree = if base.is_zero() { None } else { Some(repo.find_commit(base).and_then(|c| c.tree()).map_err(|_| repo_error())?) };
    let head_tree = repo.find_commit(head).and_then(|c| c.tree()).map_err(|_| repo_error())?;
    let mut options = DiffOptions::new();
    options.context_lines(5).max_size(128_000).include_typechange(true);
    let diff = repo.diff_tree_to_tree(base_tree.as_ref(), Some(&head_tree), Some(&mut options)).map_err(|_| repo_error())?;
    let mut text = String::new();
    let mut included = 0;
    let mut truncated = false;
    for (index, delta) in diff.deltas().enumerate() {
        if included >= file_budget || text.len() >= budget { truncated = true; break; }
        let old = delta.old_file();
        let new = delta.new_file();
        let metadata_path = new.path().filter(|p| crate::dependency_metadata::supported(p)).or_else(|| old.path().filter(|p| crate::dependency_metadata::supported(p)));
        let blob_limit = if metadata_path.is_some() { 1_000_000 } else { 128_000 };
        if old.path().is_some_and(|p| !safe_path(p)) || new.path().is_some_and(|p| !safe_path(p))
            || !eligible_blob(repo, old.id(), old.mode(), blob_limit) || !eligible_blob(repo, new.id(), new.mode(), blob_limit) { continue; }
        let piece = if let Some(path) = metadata_path {
            let Some(piece) = crate::dependency_metadata::patch(repo, old.id(), new.id(), path) else { continue; };
            if piece.is_empty() { continue; }
            piece
        } else {
            let Some(mut patch) = Patch::from_diff(&diff, index).map_err(|_| repo_error())? else { continue; };
            let buffer = patch.to_buf().map_err(|_| repo_error())?;
            let Ok(piece) = std::str::from_utf8(buffer.as_ref()) else { continue; };
            strip_hunk_labels(piece)
        };
        if likely_sensitive(&piece) { continue; }
        let remaining = budget.saturating_sub(text.len()).saturating_sub(1);
        if remaining == 0 { truncated = true; break; }
        let bounded = truncate(&piece, remaining.min(10_000));
        if bounded.is_empty() { truncated = true; break; }
        if bounded.len() < piece.len() { truncated = true; }
        text.push_str(bounded);
        text.push('\n');
        included += 1;
    }
    let count = diff.deltas().len();
    Ok(Changes { summary: ChangeSummary { base: base.to_string(), head: head.to_string(), changed_files: count, included_files: included, excluded_files: count.saturating_sub(included), truncated, commits: vec![] }, text })
}

pub fn canonical(path: PathBuf) -> Result<PathBuf> { path.canonicalize().map_err(|_| repo_error()) }

pub fn truncate(text: &str, limit: usize) -> &str {
    let mut end = text.len().min(limit);
    while !text.is_char_boundary(end) { end -= 1; }
    &text[..end]
}

pub(crate) fn commit_details(repo: &Repository, head: Oid, ids: &[String]) -> Result<Vec<CommitDetail>> {
    // Read only the selected target's committed .mailmap. Repository::mailmap
    // can consult external mailmap.file/config or a working-tree file.
    let tree = repo.find_commit(head).and_then(|c| c.tree()).map_err(|_| repo_error())?;
    let mailmap = match tree.get_path(Path::new(".mailmap")) {
        Ok(entry) => {
            if entry.filemode() != 0o100644 && entry.filemode() != 0o100755 { return Err(repo_error()); }
            let (size, kind) = repo.odb().and_then(|odb| odb.read_header(entry.id())).map_err(|_| repo_error())?;
            if size > 128_000 || kind != ObjectType::Blob { return Err(repo_error()); }
            let blob = repo.find_blob(entry.id()).map_err(|_| repo_error())?;
            Some(git2::Mailmap::from_buffer(std::str::from_utf8(blob.content()).map_err(|_| repo_error())?).map_err(|_| repo_error())?)
        }
        Err(error) if error.code() == git2::ErrorCode::NotFound => None,
        Err(_) => return Err(repo_error()),
    };
    let clean = |value: &str, limit| -> String {
        if likely_sensitive(value) { String::new() }
        else { value.chars().filter(|c| !c.is_control()).take(limit).collect() }
    };
    ids.iter().map(|id| {
        let commit = repo.find_commit(Oid::from_str(id).map_err(|_| repo_error())?).map_err(|_| repo_error())?;
        let author = commit.author();
        let author = match &mailmap { Some(map) => map.resolve_signature(&author).map_err(|_| repo_error())?, None => author };
        let revision = revision(&commit);
        let author_name = clean(author.name().ok().unwrap_or(""), 160);
        let author_email = clean(author.email().ok().unwrap_or(""), 254);
        if author_name.trim().is_empty() || author_email.trim().is_empty() { return Err(repo_error()); }
        let subject = clean(commit.summary().ok().flatten().unwrap_or("Commit"), 1000);
        Ok(CommitDetail { id: id.clone(), short_id: revision.short_id, subject: if subject.trim().is_empty() { "Commit".into() } else { subject },
            author: author_name, author_email,
            authored_at: author.when().seconds() })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ownership_error_is_actionable_and_hides_native_diagnostics() {
        let error = git_open_error(git2::Error::new(git2::ErrorCode::Owner, git2::ErrorClass::Repository, "private-native-diagnostic"));
        assert_eq!(error.code, "repository_ownership");
        assert!(error.message.contains("ownership"));
        assert!(!error.message.contains("private-native-diagnostic"));
    }
}
