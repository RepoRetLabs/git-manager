//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::path::Path;

/// Restore one worktree path from the index. Untracked files are unlinked.
/// The index is not written.
pub fn discard_unstaged(repo_path: &Path, file: &Path) -> Result<(), git2::Error> {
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
