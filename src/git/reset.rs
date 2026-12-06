//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Read-only view of the tip a soft undo would move off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoftUndoPreview {
    pub short_id: String,
    pub subject: String,
    pub body: String,
    pub paths: Vec<String>,
    /// Uncommitted paths that overlap the tip (stashed before the reset).
    pub conflicting_paths: Vec<String>,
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
    let paths: Vec<String> = commit_files(repo, commit.id())?
        .into_iter()
        .map(|file| file.path)
        .collect();
    let status = worktree_status(repo)?;
    let conflicting_paths = overlapping_uncommitted_paths(&status, &paths);
    Ok(SoftUndoPreview {
        short_id: info.short_id,
        subject,
        body,
        paths,
        conflicting_paths,
    })
}

/// Uncommitted status paths that overlap the undone commit (not merge
/// conflicted). Those later edits would mix with the restored staged files.
#[must_use]
pub fn overlapping_uncommitted_paths(
    status: &WorktreeStatus,
    commit_paths: &[String],
) -> Vec<String> {
    let commit: HashSet<&str> = commit_paths.iter().map(String::as_str).collect();
    status
        .entries
        .iter()
        .filter(|entry| {
            commit.contains(entry.path.as_str())
                && entry.staged != Some(StatusKind::Conflicted)
                && entry.unstaged != Some(StatusKind::Conflicted)
                && (entry.staged.is_some() || entry.unstaged.is_some())
        })
        .map(|entry| entry.path.clone())
        .collect()
}

/// Name the current HEAD commit and the paths it changed versus its parent.
pub fn load_soft_undo_preview(repo_path: &Path) -> Result<SoftUndoPreview, git2::Error> {
    let repo = open_repository(repo_path)?;
    let commit = repo.head()?.peel_to_commit()?;
    soft_undo_preview_for(&repo, &commit)
}

/// True when the tip is unpublished (`Ahead` or `NoUpstream`). Published
/// (`Even` / `Behind` / `Diverged`) is false. Classify errors stay with the
/// caller (fail closed).
#[must_use]
pub fn tip_unpublished_from_readiness(readiness: &PushReadiness) -> bool {
    matches!(
        readiness,
        PushReadiness::Ahead { .. } | PushReadiness::NoUpstream { .. }
    )
}

/// Move HEAD to its first parent and keep the undone tree in the index and
/// worktree. Allowed only when the tip is unpublished (`Ahead` or
/// `NoUpstream`). Uncommitted edits on the same paths are stashed first so
/// they do not mix with the restored staged files. Returns the undone tip so
/// the composer can restore the message.
pub fn soft_undo_last_commit(repo_path: &Path) -> Result<SoftUndoPreview, git2::Error> {
    super::with_worktree_operation(repo_path, "undo commit", || {
        soft_undo_last_commit_locked(repo_path)
    })
}

fn soft_undo_last_commit_locked(repo_path: &Path) -> Result<SoftUndoPreview, git2::Error> {
    let repo = open_repository(repo_path)?;
    if repo.is_bare() {
        return Err(git2::Error::from_str("bare repository"));
    }
    if merge_head_oid(&repo)?.is_some() {
        return Err(git2::Error::from_str("merge in progress"));
    }
    if repo.index()?.has_conflicts() {
        return Err(git2::Error::from_str("index has conflicts"));
    }
    let readiness = classify_push_readiness(repo_path)?;
    if !tip_unpublished_from_readiness(&readiness) {
        return Err(git2::Error::from_str("commit is published on upstream"));
    }
    let commit = repo.head()?.peel_to_commit()?;
    if commit.parent_count() == 0 {
        return Err(git2::Error::from_str("HEAD has no parent"));
    }
    let preview = soft_undo_preview_for(&repo, &commit)?;
    if !preview.conflicting_paths.is_empty() {
        let rels: Vec<PathBuf> = preview
            .conflicting_paths
            .iter()
            .map(PathBuf::from)
            .collect();
        let files: Vec<&Path> = rels.iter().map(PathBuf::as_path).collect();
        let message = format!("Undo last commit ({})", preview.short_id);
        stash_save_paths(repo_path, &files, &message)?;
    }
    let parent = commit.parent(0)?.into_object();
    repo.reset(&parent, git2::ResetType::Soft, None)?;
    Ok(preview)
}
