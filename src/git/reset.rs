//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::path::Path;

/// Read-only view of the tip a soft undo would move off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoftUndoPreview {
    pub short_id: String,
    pub subject: String,
    pub body: String,
    pub paths: Vec<String>,
}

fn commit_message_text(commit: &git2::Commit<'_>) -> String {
    commit.message().map_or_else(
        || String::from_utf8_lossy(commit.message_bytes()).into_owned(),
        str::to_owned,
    )
}

fn soft_undo_preview_for(
    repo: &git2::Repository,
    commit: &git2::Commit<'_>,
) -> Result<SoftUndoPreview, git2::Error> {
    let info = commit_info(commit);
    let (subject, body) = split_commit_message(&commit_message_text(commit));
    let paths = commit_files(repo, commit.id())?
        .into_iter()
        .map(|file| file.path)
        .collect();
    Ok(SoftUndoPreview {
        short_id: info.short_id,
        subject,
        body,
        paths,
    })
}

/// Name the current HEAD commit and the paths it changed versus its parent.
pub fn load_soft_undo_preview(repo_path: &Path) -> Result<SoftUndoPreview, git2::Error> {
    let repo = open_repository(repo_path)?;
    let commit = repo.head()?.peel_to_commit()?;
    soft_undo_preview_for(&repo, &commit)
}

/// Move HEAD to its first parent and keep the undone tree in the index and
/// worktree. Allowed only when the tip is unpublished (`Ahead` or
/// `NoUpstream`). Returns the undone tip so the composer can restore the
/// message.
pub fn soft_undo_last_commit(repo_path: &Path) -> Result<SoftUndoPreview, git2::Error> {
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
    let preview = soft_undo_preview_for(&repo, &commit)?;
    let parent = commit.parent(0)?.into_object();
    repo.reset(&parent, git2::ResetType::Soft, None)?;
    Ok(preview)
}
