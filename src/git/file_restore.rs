//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::path::{Component, Path};

/// Paste the blob at `file` in `commit_id` over the current jailed worktree
/// file. Does not write the index or create a commit. Git status then shows
/// an unstaged change of that path.
pub fn restore_path_from_commit(
    repo_path: &Path,
    file: &Path,
    commit_id: &str,
) -> Result<(), git2::Error> {
    super::with_worktree_operation(repo_path, "restore file", || {
        restore_path_from_commit_locked(repo_path, file, commit_id)
    })
}

fn restore_path_from_commit_locked(
    repo_path: &Path,
    file: &Path,
    commit_id: &str,
) -> Result<(), git2::Error> {
    let repo = open_repository(repo_path)?;
    let rel = worktree_rel(&repo, file)?;
    if rel
        .components()
        .any(|component| matches!(component, Component::Normal(name) if name == ".git"))
    {
        return Err(git2::Error::from_str("invalid path"));
    }
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let dest = workdir.join(&rel);
    if dest.is_dir() {
        return Err(git2::Error::from_str("path is a directory"));
    }
    let index = repo.index()?;
    if index.has_conflicts() && index.conflict_get(&rel).is_ok() {
        return Err(git2::Error::from_str("path is conflicted"));
    }
    drop(index);
    let commit = repo
        .find_object(parse_object_id(commit_id)?, None)?
        .peel_to_commit()?;
    let tree = commit.tree()?;
    let entry = match tree.get_path(&rel) {
        Ok(entry) => entry,
        Err(err) if err.code() == git2::ErrorCode::NotFound => {
            return Err(git2::Error::from_str("path not found in commit"));
        }
        Err(err) => return Err(err),
    };
    if entry.kind() != Some(git2::ObjectType::Blob) {
        return Err(git2::Error::from_str("path is a directory"));
    }
    let blob = repo.find_blob(entry.id())?;
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    }
    std::fs::write(&dest, blob.content()).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    Ok(())
}

/// Blob bytes at `file_path` in `commit_id`. Does not write the worktree.
pub fn load_commit_blob_bytes(
    repo_path: &Path,
    commit_id: &str,
    file_path: &str,
) -> Result<Vec<u8>, git2::Error> {
    let rel = Path::new(file_path);
    if rel.is_absolute()
        || rel.components().any(|component| match component {
            Component::ParentDir | Component::Prefix(_) | Component::RootDir => true,
            Component::Normal(name) if name == ".git" || name == ".git-mgr" => true,
            _ => false,
        })
    {
        return Err(git2::Error::from_str("invalid path"));
    }
    let repo = open_repository(repo_path)?;
    let commit = repo
        .find_object(parse_object_id(commit_id)?, None)?
        .peel_to_commit()?;
    let tree = commit.tree()?;
    let entry = match tree.get_path(rel) {
        Ok(entry) => entry,
        Err(err) if err.code() == git2::ErrorCode::NotFound => {
            return Err(git2::Error::from_str("path not found in commit"));
        }
        Err(err) => return Err(err),
    };
    if entry.kind() != Some(git2::ObjectType::Blob) {
        return Err(git2::Error::from_str("path is a directory"));
    }
    let blob = repo.find_blob(entry.id())?;
    Ok(blob.content().to_vec())
}
