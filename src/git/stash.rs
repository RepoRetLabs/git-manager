//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::path::Path;

/// Default stash message when the caller passes only whitespace.
const DEFAULT_STASH_MESSAGE: &str = "WIP";

/// One git2 stash. Index `0` is the latest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StashEntry {
    pub index: usize,
    pub message: String,
    pub id: String,
}

/// List stashes, newest first. An empty stash list is an empty vec.
pub fn list_stashes(repo_path: &Path) -> Result<Vec<StashEntry>, git2::Error> {
    let mut repo = open_worktree(repo_path)?;
    let mut entries = Vec::new();
    repo.stash_foreach(|index, message, id| {
        entries.push(StashEntry {
            index,
            message: message.to_string(),
            id: id.to_string(),
        });
        true
    })?;
    Ok(entries)
}

/// Save staged files (and other unsaved edits to tracked files). Untracked
/// files stay in the worktree. Empty trimmed `message` uses
/// [`DEFAULT_STASH_MESSAGE`]. Requires at least one staged path.
pub fn stash_save(repo_path: &Path, message: &str) -> Result<String, git2::Error> {
    let mut repo = open_worktree(repo_path)?;
    if repo.index()?.has_conflicts() {
        return Err(git2::Error::from_str("index has conflicts"));
    }
    let status = load_status(repo_path)?;
    if status.staged_count() == 0 {
        return Err(git2::Error::from_str("nothing staged"));
    }
    let sig = repo.signature()?;
    let trimmed = message.trim();
    let message = if trimmed.is_empty() {
        DEFAULT_STASH_MESSAGE
    } else {
        trimmed
    };
    let oid = repo.stash_save(&sig, message, None)?;
    Ok(oid.to_string())
}

/// Apply one stash onto the worktree and drop it. Checkout filters stay off.
pub fn stash_pop(repo_path: &Path, index: usize) -> Result<(), git2::Error> {
    let mut repo = open_worktree(repo_path)?;
    refuse_missing_stash(&mut repo, index)?;
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.disable_filters(true);
    let mut opts = git2::StashApplyOptions::new();
    opts.checkout_options(checkout);
    repo.stash_pop(index, Some(&mut opts))
}

/// Remove one stash without applying it.
pub fn stash_drop(repo_path: &Path, index: usize) -> Result<(), git2::Error> {
    let mut repo = open_worktree(repo_path)?;
    refuse_missing_stash(&mut repo, index)?;
    repo.stash_drop(index)
}

fn open_worktree(repo_path: &Path) -> Result<git2::Repository, git2::Error> {
    let repo = open_repository(repo_path)?;
    if repo.is_bare() {
        return Err(git2::Error::from_str("bare repository"));
    }
    Ok(repo)
}

fn refuse_missing_stash(repo: &mut git2::Repository, index: usize) -> Result<(), git2::Error> {
    let mut n = 0;
    repo.stash_foreach(|_, _, _| {
        n += 1;
        true
    })?;
    if index >= n {
        return Err(git2::Error::from_str("stash index out of range"));
    }
    Ok(())
}
