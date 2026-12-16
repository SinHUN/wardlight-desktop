use crate::{model::*, repository};
use git2::{Oid, Repository, Sort};
use std::time::{SystemTime, UNIX_EPOCH};

pub const EMPTY_REVISION: &str = "0000000000000000000000000000000000000000";
const MAX_COMMITS: usize = 100;

fn history_error() -> AppError { AppError::new("selection", "This history could not be read completely. Choose a smaller range with locally available commits.") }

pub fn resolve_base(repo: &Repository, value: &str) -> Result<Oid> {
    if value == EMPTY_REVISION { Ok(Oid::zero()) } else { repository::resolve(repo, value) }
}

pub fn list(repo: &Repository, request: &RangeRequest) -> Result<CommitRange> {
    let head = repository::resolve(repo, &request.head)?;
    let base = if let Some(since) = request.since {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_| history_error())?.as_secs() as i64;
        if since < 0 || since > now { return Err(AppError::new("selection", "Choose a starting date that is not in the future.")); }
        let mut current = repo.find_commit(head).map_err(|_| history_error())?;
        let mut boundary = None;
        // Date windows follow the target's first-parent integration history.
        // The complete reachable range, including merged branches, is listed below.
        for _ in 0..10_000 {
            if current.time().seconds() < since { boundary = Some(current.id()); break; }
            if current.parent_count() == 0 { boundary = Some(Oid::zero()); break; }
            current = current.parent(0).map_err(|_| history_error())?;
        }
        boundary.ok_or_else(history_error)?
    } else { resolve_base(repo, &request.base)? };
    let commits = commits(repo, base, head)?;
    if commits.is_empty() { return Err(AppError::new("selection", "No commits were found in this range. Choose an earlier date or another comparison.")); }
    Ok(CommitRange { base: base.to_string(), head: head.to_string(), commits })
}

pub(crate) fn commits(repo: &Repository, base: Oid, head: Oid) -> Result<Vec<RangeCommit>> {
    if !base.is_zero() && base != head && !repo.graph_descendant_of(head, base).map_err(|_| history_error())? {
        return Err(AppError::new("selection", "To review individual commits, choose a starting point in the target's history."));
    }
    let mut walk = repo.revwalk().map_err(|_| history_error())?;
    walk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME | Sort::REVERSE).map_err(|_| history_error())?;
    walk.push(head).map_err(|_| history_error())?;
    if !base.is_zero() { walk.hide(base).map_err(|_| history_error())?; }
    let mut result = Vec::new();
    for oid in walk.take(MAX_COMMITS + 1) {
        if result.len() == MAX_COMMITS { return Err(AppError::new("limit", "This range contains more than 100 commits. Choose a shorter period or a later starting point.")); }
        let commit = repo.find_commit(oid.map_err(|_| history_error())?).map_err(|_| history_error())?;
        let revision = repository::revision(&commit);
        let parent = if commit.parent_count() == 0 { Oid::zero() } else { commit.parent_id(0).map_err(|_| history_error())? };
        result.push(RangeCommit { id: revision.value, parent: parent.to_string(), label: revision.label, committed_at: revision.committed_at });
    }
    Ok(result)
}
