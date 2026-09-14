//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::path::{Path, PathBuf};

/// One git2 stash. Index `0` is the latest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StashEntry {
    pub index: usize,
    pub message: String,
    pub id: String,
    /// Paths in the stash versus its first parent.
    pub paths: Vec<String>,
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
            paths: Vec::new(),
        });
        true
    })?;
    for entry in &mut entries {
        if let Ok(oid) = git2::Oid::from_str(&entry.id) {
            if let Ok(files) = commit_files(&repo, oid) {
                entry.paths = files.into_iter().map(|file| file.path).collect();
            }
        }
    }
    Ok(entries)
}

/// Save **one** status path. Other staged files stay staged. Other unstaged
/// tracked files stay. Untracked files other than `file` stay.
pub fn stash_save_path(
    repo_path: &Path,
    file: &Path,
    message: &str,
) -> Result<String, git2::Error> {
    let mut repo = open_worktree(repo_path)?;
    if repo.index()?.has_conflicts() {
        return Err(git2::Error::from_str("index has conflicts"));
    }
    let rel = worktree_rel(&repo, file)?;
    if rel
        .components()
        .any(|component| component.as_os_str() == ".git")
    {
        return Err(git2::Error::from_str("invalid path"));
    }
    let status = load_status(repo_path)?;
    let entry = status
        .entries
        .iter()
        .find(|entry| Path::new(&entry.path) == rel.as_path())
        .ok_or_else(|| git2::Error::from_str("nothing to stash"))?;
    if entry.staged == Some(StatusKind::Conflicted)
        || entry.unstaged == Some(StatusKind::Conflicted)
    {
        return Err(git2::Error::from_str("path is conflicted"));
    }
    let parked = park_unstaged_except(&repo, &status, Some(rel.as_path()))?;
    let others = snapshot_other_staged(&repo, &status, rel.as_path())?;
    for other in &others {
        unstage_path(repo_path, &other.rel)?;
        checkout_head_path(&repo, &other.rel)?;
    }
    if entry.staged.is_none() {
        stage_path(repo_path, &rel)?;
    }
    let sig = repo.signature()?;
    let trimmed = message.trim();
    let message = if trimmed.is_empty() { "WIP" } else { trimmed };
    let saved = repo.stash_save(&sig, message, None);
    restore_parked(&repo, &parked)?;
    restore_other_staged(&repo, &others)?;
    let oid = saved?;
    Ok(oid.to_string())
}

/// Save **staged** paths only. Unstaged tracked files are parked, then
/// restored. Untracked files stay. Requires at least one staged path.
pub fn stash_save(repo_path: &Path, message: &str) -> Result<String, git2::Error> {
    let mut repo = open_worktree(repo_path)?;
    if repo.index()?.has_conflicts() {
        return Err(git2::Error::from_str("index has conflicts"));
    }
    let status = load_status(repo_path)?;
    if status.staged_count() == 0 {
        return Err(git2::Error::from_str("nothing staged"));
    }
    let parked = park_unstaged_only(&repo, &status)?;
    let sig = repo.signature()?;
    let trimmed = message.trim();
    let message = if trimmed.is_empty() { "WIP" } else { trimmed };
    let saved = repo.stash_save(&sig, message, None);
    restore_parked(&repo, &parked)?;
    let oid = saved?;
    Ok(oid.to_string())
}

/// Before/after text for one path in a stash (first parent vs stash tree).
pub fn load_stash_file_sides(
    repo_path: &Path,
    index: usize,
    file: &str,
) -> Result<FileSides, git2::Error> {
    let mut repo = open_worktree(repo_path)?;
    let oid = stash_oid(&mut repo, index)?;
    file_sides(&repo, oid, file)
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

struct ParkedFile {
    rel: PathBuf,
    bytes: Option<Vec<u8>>,
}

fn park_unstaged_only(
    repo: &git2::Repository,
    status: &WorktreeStatus,
) -> Result<Vec<ParkedFile>, git2::Error> {
    park_unstaged_except(repo, status, None)
}

fn park_unstaged_except(
    repo: &git2::Repository,
    status: &WorktreeStatus,
    skip: Option<&Path>,
) -> Result<Vec<ParkedFile>, git2::Error> {
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let mut parked = Vec::new();
    for entry in &status.entries {
        if entry.staged.is_some() {
            continue;
        }
        match entry.unstaged {
            Some(StatusKind::Untracked) | None => continue,
            Some(_) => {}
        }
        let rel = PathBuf::from(&entry.path);
        if skip == Some(rel.as_path()) {
            continue;
        }
        let abs = workdir.join(&rel);
        let bytes = if abs.is_file() {
            Some(std::fs::read(&abs).map_err(|err| git2::Error::from_str(&err.to_string()))?)
        } else {
            None
        };
        let mut checkout = git2::build::CheckoutBuilder::new();
        checkout.force().disable_filters(true).path(&rel);
        repo.checkout_head(Some(&mut checkout))?;
        parked.push(ParkedFile { rel, bytes });
    }
    Ok(parked)
}

struct OtherStaged {
    rel: PathBuf,
    index_bytes: Vec<u8>,
    worktree_bytes: Option<Vec<u8>>,
}

fn snapshot_other_staged(
    repo: &git2::Repository,
    status: &WorktreeStatus,
    skip: &Path,
) -> Result<Vec<OtherStaged>, git2::Error> {
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let index = repo.index()?;
    let mut others = Vec::new();
    for entry in &status.entries {
        if entry.staged.is_none() {
            continue;
        }
        let rel = PathBuf::from(&entry.path);
        if rel.as_path() == skip {
            continue;
        }
        let Some(slot) = index.get_path(&rel, 0) else {
            continue;
        };
        let blob = repo.find_blob(slot.id)?;
        let abs = workdir.join(&rel);
        let worktree_bytes = if abs.is_file() {
            Some(std::fs::read(&abs).map_err(|err| git2::Error::from_str(&err.to_string()))?)
        } else {
            None
        };
        others.push(OtherStaged {
            rel,
            index_bytes: blob.content().to_vec(),
            worktree_bytes,
        });
    }
    Ok(others)
}

fn checkout_head_path(repo: &git2::Repository, rel: &Path) -> Result<(), git2::Error> {
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.force().disable_filters(true).path(rel);
    repo.checkout_head(Some(&mut checkout))?;
    Ok(())
}

fn restore_other_staged(
    repo: &git2::Repository,
    others: &[OtherStaged],
) -> Result<(), git2::Error> {
    if others.is_empty() {
        return Ok(());
    }
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let mut index = repo.index()?;
    for other in others {
        let mode = index.get_path(&other.rel, 0).map(|entry| entry.mode);
        let mode = mode.unwrap_or(0o100644);
        let entry = buffer_index_entry(&other.rel, mode)?;
        index.add_frombuffer(&entry, &other.index_bytes)?;
        let abs = workdir.join(&other.rel);
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| git2::Error::from_str(&err.to_string()))?;
        }
        match &other.worktree_bytes {
            Some(bytes) => {
                std::fs::write(&abs, bytes)
                    .map_err(|err| git2::Error::from_str(&err.to_string()))?;
            }
            None => {
                if abs.is_file() {
                    std::fs::remove_file(&abs)
                        .map_err(|err| git2::Error::from_str(&err.to_string()))?;
                }
            }
        }
    }
    index.write()?;
    Ok(())
}

fn restore_parked(repo: &git2::Repository, parked: &[ParkedFile]) -> Result<(), git2::Error> {
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    for file in parked {
        let abs = workdir.join(&file.rel);
        match &file.bytes {
            Some(bytes) => {
                if let Some(parent) = abs.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|err| git2::Error::from_str(&err.to_string()))?;
                }
                std::fs::write(&abs, bytes)
                    .map_err(|err| git2::Error::from_str(&err.to_string()))?;
            }
            None => {
                if abs.is_file() {
                    std::fs::remove_file(&abs)
                        .map_err(|err| git2::Error::from_str(&err.to_string()))?;
                }
            }
        }
    }
    Ok(())
}

fn open_worktree(repo_path: &Path) -> Result<git2::Repository, git2::Error> {
    let repo = open_repository(repo_path)?;
    if repo.is_bare() {
        return Err(git2::Error::from_str("bare repository"));
    }
    Ok(repo)
}

fn stash_oid(repo: &mut git2::Repository, index: usize) -> Result<git2::Oid, git2::Error> {
    let mut found = None;
    repo.stash_foreach(|i, _, id| {
        if i == index {
            found = Some(*id);
            return false;
        }
        true
    })?;
    found.ok_or_else(|| git2::Error::from_str("stash index out of range"))
}

fn refuse_missing_stash(repo: &mut git2::Repository, index: usize) -> Result<(), git2::Error> {
    stash_oid(repo, index).map(|_| ())
}
