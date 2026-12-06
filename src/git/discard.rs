//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::path::Path;

/// Restore one worktree path from the index. Untracked files are unlinked.
/// The index is not written.
pub fn discard_unstaged(repo_path: &Path, file: &Path) -> Result<(), git2::Error> {
    super::with_worktree_operation(repo_path, "discard worktree changes", || {
        discard_unstaged_locked(repo_path, file)
    })
}

fn discard_unstaged_locked(repo_path: &Path, file: &Path) -> Result<(), git2::Error> {
    let repo = open_repository(repo_path)?;
    let rel = worktree_rel(&repo, file)?;
    if rel
        .components()
        .any(|component| component.as_os_str() == ".git")
    {
        return Err(git2::Error::from_str("invalid path"));
    }
    let index = repo.index()?;
    if index.has_conflicts() && index.conflict_get(&rel).is_ok() {
        return Err(git2::Error::from_str("path is conflicted"));
    }
    if index.get_path(&rel, 0).is_none() {
        let workdir = repo
            .workdir()
            .ok_or_else(|| git2::Error::from_str("bare repository"))?;
        let abs = workdir.join(&rel);
        if abs.is_dir() {
            return Err(git2::Error::from_str("path is a directory"));
        }
        return match std::fs::remove_file(&abs) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(git2::Error::from_str(&err.to_string())),
        };
    }
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout
        .force()
        .disable_filters(true)
        .update_index(false)
        .path(rel.as_path());
    repo.checkout_index(None, Some(&mut checkout))
}

/// Restore every unstaged worktree path from the index. Untracked files are
/// unlinked. Conflicted paths and staged-only paths are skipped. The index is
/// not written.
pub fn discard_unstaged_all(repo_path: &Path) -> Result<usize, git2::Error> {
    super::with_worktree_operation(repo_path, "discard worktree changes", || {
        discard_unstaged_all_locked(repo_path)
    })
}

fn discard_unstaged_all_locked(repo_path: &Path) -> Result<usize, git2::Error> {
    let status = load_status(repo_path)?;
    let mut n = 0;
    for entry in &status.entries {
        if entry.staged == Some(StatusKind::Conflicted)
            || entry.unstaged == Some(StatusKind::Conflicted)
        {
            continue;
        }
        if entry.unstaged.is_none() {
            continue;
        }
        discard_unstaged_locked(repo_path, Path::new(&entry.path))?;
        n += 1;
    }
    Ok(n)
}
