//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::path::Path;

/// Move HEAD to its first parent and keep the undone tree in the index and
/// worktree. Allowed only when the tip is unpublished (`Ahead` or
/// `NoUpstream`).
#[allow(dead_code)] // GitHub-tab confirm is the later P5 commit.
pub fn soft_undo_last_commit(repo_path: &Path) -> Result<(), git2::Error> {
    let repo = open_repository(repo_path)?;
    if repo.is_bare() {
        return Err(git2::Error::from_str("bare repository"));
    }
    if merge_head_oid(&repo)?.is_some() {
        return Err(git2::Error::from_str("merge in progress"));
    }
    match classify_push_readiness(repo_path)? {
        PushReadiness::Ahead { .. } | PushReadiness::NoUpstream { .. } => {}
        PushReadiness::Even { .. }
        | PushReadiness::Behind { .. }
        | PushReadiness::Diverged { .. } => {
            return Err(git2::Error::from_str("commit is published on upstream"));
        }
    }
    let commit = repo.head()?.peel_to_commit()?;
    if commit.parent_count() == 0 {
        return Err(git2::Error::from_str("HEAD has no parent"));
    }
    let parent = commit.parent(0)?.into_object();
    repo.reset(&parent, git2::ResetType::Soft, None)
}
