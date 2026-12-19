//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::collections::HashMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

/// Which copy to keep when a stashed path already exists with different bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KeepSide {
    Current,
    Stashed,
}

/// How one stash path compares to the worktree.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StashPathKind {
    /// Not on disk. Unstash writes the blob.
    Apply,
    /// On disk and still HEAD (or the stash parent). Unstash would replace
    /// that committed copy.
    Head,
    /// Same bytes as the worktree. Unstash skips the write.
    Identical,
    /// Different bytes. `suggested` is the newer copy.
    Diverge {
        suggested: KeepSide,
        stash_unix: i64,
        worktree_unix: i64,
        stash_size: u64,
        worktree_size: u64,
    },
}

/// One path in a stash compared to the current worktree.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StashPathPreview {
    pub path: String,
    pub kind: StashPathKind,
}

/// Inspect a stash before pop. Does not write.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StashPopPreview {
    pub index: usize,
    pub paths: Vec<StashPathPreview>,
}

impl StashPopPreview {
    #[must_use]
    pub fn diverges(&self) -> Vec<&StashPathPreview> {
        self.paths
            .iter()
            .filter(|path| matches!(path.kind, StashPathKind::Diverge { .. }))
            .collect()
    }

    /// Existing worktree copies that differ from the stash blob.
    #[cfg(test)]
    #[must_use]
    pub fn needs_resolution(&self) -> bool {
        self.paths.iter().any(|path| {
            matches!(
                path.kind,
                StashPathKind::Head | StashPathKind::Diverge { .. }
            )
        })
    }

    #[cfg(test)]
    #[must_use]
    pub fn resolution_count(&self) -> usize {
        self.paths
            .iter()
            .filter(|path| {
                matches!(
                    path.kind,
                    StashPathKind::Head | StashPathKind::Diverge { .. }
                )
            })
            .count()
    }
}

/// Bulk keep rule for every diverging path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StashKeepAll {
    /// Policy used by tests; product Unstash-all uses Stashed / Current.
    #[allow(dead_code)] // keep-set: tests construct Newest; UI uses Stashed/Current
    Newest,
    Current,
    Stashed,
}

/// Newer timestamp wins. Equal times keep the current worktree file.
#[must_use]
pub fn suggested_keep(stash_unix: i64, worktree_unix: i64) -> KeepSide {
    if stash_unix > worktree_unix {
        KeepSide::Stashed
    } else {
        KeepSide::Current
    }
}

/// One git2 stash. Index `0` is the latest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StashEntry {
    pub index: usize,
    pub message: String,
    pub id: String,
    /// Paths in the stash versus its first parent.
    pub paths: Vec<String>,
}

#[cfg(test)]
pub(crate) use super::stash_calls::{list_stashes_calls, reset_list_stashes_calls};

/// List stashes, newest first. An empty stash list is an empty vec.
pub fn list_stashes(repo_path: &Path) -> Result<Vec<StashEntry>, git2::Error> {
    #[cfg(test)]
    super::stash_calls::note_list_stashes();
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
    stash_save_paths(repo_path, &[file], message)
}

/// Save the given status paths as **one** stash. Other staged files stay
/// staged. Other unstaged tracked files stay. Untracked files other than
/// `files` stay.
pub fn stash_save_paths(
    repo_path: &Path,
    files: &[&Path],
    message: &str,
) -> Result<String, git2::Error> {
    super::with_worktree_operation(repo_path, "save stash", || {
        stash_save_paths_locked(repo_path, files, message)
    })
}

fn stash_save_paths_locked(
    repo_path: &Path,
    files: &[&Path],
    message: &str,
) -> Result<String, git2::Error> {
    if files.is_empty() {
        return Err(git2::Error::from_str("nothing to stash"));
    }
    let mut repo = open_worktree(repo_path)?;
    if repo.index()?.has_conflicts() {
        return Err(git2::Error::from_str("index has conflicts"));
    }
    let mut rels = Vec::new();
    for file in files {
        let rel = worktree_rel(&repo, file)?;
        if rel
            .components()
            .any(|component| component.as_os_str() == ".git")
        {
            return Err(git2::Error::from_str("invalid path"));
        }
        if !rels.contains(&rel) {
            rels.push(rel);
        }
    }
    let status = load_status(repo_path)?;
    for rel in &rels {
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
    }
    let skip: Vec<&Path> = rels.iter().map(PathBuf::as_path).collect();
    let parked = park_unstaged_except(&repo, &status, &skip)?;
    let others = snapshot_other_staged(&repo, &status, &skip)?;
    for other in &others {
        unstage_path(repo_path, &other.rel)?;
        checkout_head_path(&repo, &other.rel)?;
    }
    for rel in &rels {
        let staged = status
            .entries
            .iter()
            .find(|entry| Path::new(&entry.path) == rel.as_path())
            .and_then(|entry| entry.staged);
        if staged.is_none() {
            stage_path(repo_path, rel)?;
        }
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
    super::with_worktree_operation(repo_path, "save stash", || {
        stash_save_locked(repo_path, message)
    })
}

fn stash_save_locked(repo_path: &Path, message: &str) -> Result<String, git2::Error> {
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

/// Stashed blob only (no worktree side).
pub fn load_stash_only_sides(
    repo_path: &Path,
    index: usize,
    file: &str,
) -> Result<FileSides, git2::Error> {
    let mut repo = open_worktree(repo_path)?;
    let oid = stash_oid(&mut repo, index)?;
    let commit = repo.find_commit(oid)?;
    let tree = commit.tree()?;
    let rel = worktree_rel(&repo, Path::new(file))?;
    let (stash_bin, stash_text) = match blob_bytes_at(&repo, &tree, &rel)? {
        Some(bytes) if bytes.contains(&0) => (true, None),
        Some(bytes) => (false, Some(String::from_utf8_lossy(&bytes).into_owned())),
        None => (false, None),
    };
    Ok(FileSides {
        path: rel.to_string_lossy().into_owned(),
        old_text: None,
        new_text: stash_text,
        binary: stash_bin,
    })
}

/// Stashed blob (Before) versus current worktree (After / Latest).
pub fn load_stash_vs_worktree_sides(
    repo_path: &Path,
    index: usize,
    file: &str,
) -> Result<FileSides, git2::Error> {
    let mut repo = open_worktree(repo_path)?;
    let oid = stash_oid(&mut repo, index)?;
    let commit = repo.find_commit(oid)?;
    let tree = commit.tree()?;
    let rel = worktree_rel(&repo, Path::new(file))?;
    let (stash_bin, stash_text) = match blob_bytes_at(&repo, &tree, &rel)? {
        Some(bytes) if bytes.contains(&0) => (true, None),
        Some(bytes) => (false, Some(String::from_utf8_lossy(&bytes).into_owned())),
        None => (false, None),
    };
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let (wt_bin, wt_text) = worktree_text(workdir, &rel)?;
    Ok(FileSides {
        path: rel.to_string_lossy().into_owned(),
        old_text: stash_text,
        new_text: wt_text,
        binary: stash_bin || wt_bin,
    })
}

/// Before/after text for one path in a stash (first parent vs stash tree).
#[cfg(test)]
pub fn load_stash_file_sides(
    repo_path: &Path,
    index: usize,
    file: &str,
) -> Result<FileSides, git2::Error> {
    let mut repo = open_worktree(repo_path)?;
    let oid = stash_oid(&mut repo, index)?;
    file_sides(&repo, oid, file)
}

/// Compare stash blobs to the worktree. No write.
pub fn inspect_stash_pop(repo_path: &Path, index: usize) -> Result<StashPopPreview, git2::Error> {
    let mut repo = open_worktree(repo_path)?;
    let oid = stash_oid(&mut repo, index)?;
    let commit = repo.find_commit(oid)?;
    let stash_unix = commit.time().seconds();
    let tree = commit.tree()?;
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let files = commit_files(&repo, oid)?;
    let mut paths = Vec::new();
    for file in files {
        let rel = PathBuf::from(&file.path);
        if rel
            .components()
            .any(|component| component.as_os_str() == ".git")
        {
            continue;
        }
        let kind = classify_stash_path(&repo, &commit, &tree, workdir, &rel, stash_unix)?;
        paths.push(StashPathPreview {
            path: file.path,
            kind,
        });
    }
    Ok(StashPopPreview { index, paths })
}

/// Classify one stash path against the worktree. No write.
pub fn inspect_stash_path(
    repo_path: &Path,
    index: usize,
    file: &str,
) -> Result<StashPathKind, git2::Error> {
    let mut repo = open_worktree(repo_path)?;
    let oid = stash_oid(&mut repo, index)?;
    let commit = repo.find_commit(oid)?;
    let stash_unix = commit.time().seconds();
    let tree = commit.tree()?;
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let rel = worktree_rel(&repo, Path::new(file))?;
    classify_stash_path(&repo, &commit, &tree, workdir, &rel, stash_unix)
}

fn classify_stash_path(
    repo: &git2::Repository,
    commit: &git2::Commit<'_>,
    tree: &git2::Tree<'_>,
    workdir: &Path,
    rel: &Path,
    stash_unix: i64,
) -> Result<StashPathKind, git2::Error> {
    let stash_bytes = blob_bytes_at(repo, tree, rel)?;
    let parent_bytes = tree_blob_at(repo, commit.parent(0).ok().as_ref(), rel)?;
    let head_bytes = tree_blob_at(
        repo,
        repo.head()
            .ok()
            .and_then(|head| head.peel_to_commit().ok())
            .as_ref(),
        rel,
    )?;
    let abs = workdir.join(rel);
    if !abs.is_file() {
        return Ok(StashPathKind::Apply);
    }
    let worktree_bytes =
        std::fs::read(&abs).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    if Some(worktree_bytes.as_slice()) == stash_bytes.as_deref() {
        return Ok(StashPathKind::Identical);
    }
    if Some(worktree_bytes.as_slice()) == parent_bytes.as_deref()
        || Some(worktree_bytes.as_slice()) == head_bytes.as_deref()
    {
        return Ok(StashPathKind::Head);
    }
    let worktree_unix = std::fs::metadata(&abs)
        .map(|meta| meta.mtime())
        .unwrap_or(0);
    Ok(StashPathKind::Diverge {
        suggested: suggested_keep(stash_unix, worktree_unix),
        stash_unix,
        worktree_unix,
        stash_size: stash_bytes.map(|bytes| bytes.len() as u64).unwrap_or(0),
        worktree_size: worktree_bytes.len() as u64,
    })
}

/// Write stash blobs per `resolutions` (diverging paths only), skip identical,
/// write missing, then drop the stash. Bytes as data; no checkout filters.
pub fn stash_pop_resolved(
    repo_path: &Path,
    index: usize,
    resolutions: &HashMap<String, KeepSide>,
) -> Result<(), git2::Error> {
    super::with_worktree_operation(repo_path, "apply stash", || {
        stash_pop_resolved_locked(repo_path, index, resolutions)
    })
}

fn stash_pop_resolved_locked(
    repo_path: &Path,
    index: usize,
    resolutions: &HashMap<String, KeepSide>,
) -> Result<(), git2::Error> {
    let preview = inspect_stash_pop(repo_path, index)?;
    let mut repo = open_worktree(repo_path)?;
    let oid = stash_oid(&mut repo, index)?;
    let commit = repo.find_commit(oid)?;
    let tree = commit.tree()?;
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    for path in &preview.paths {
        let rel = Path::new(&path.path);
        match path.kind {
            StashPathKind::Identical => {}
            StashPathKind::Apply => {
                write_stash_blob(&repo, workdir, &tree, rel)?;
            }
            StashPathKind::Head => {
                let keep = resolutions
                    .get(&path.path)
                    .copied()
                    .unwrap_or(KeepSide::Current);
                if keep == KeepSide::Stashed {
                    write_stash_blob(&repo, workdir, &tree, rel)?;
                }
            }
            StashPathKind::Diverge { suggested, .. } => {
                let keep = resolutions.get(&path.path).copied().unwrap_or(suggested);
                if keep == KeepSide::Stashed {
                    write_stash_blob(&repo, workdir, &tree, rel)?;
                }
            }
        }
    }
    drop(tree);
    drop(commit);
    repo.stash_drop(index)
}

/// Write one stash path onto the worktree (per `keep`), then drop that path
/// from the stash’s first-parent diff (restore the parent blob, or remove a
/// stash-only path). Drops the stash when it was the last remaining path.
/// Bytes as data; no checkout filters; dest never under `.git`.
pub fn unstash_path(
    repo_path: &Path,
    index: usize,
    file: &str,
    keep: KeepSide,
) -> Result<(), git2::Error> {
    super::with_worktree_operation(repo_path, "apply stash path", || {
        unstash_path_locked(repo_path, index, file, keep)
    })
}

fn unstash_path_locked(
    repo_path: &Path,
    index: usize,
    file: &str,
    keep: KeepSide,
) -> Result<(), git2::Error> {
    let mut repo = open_worktree(repo_path)?;
    let rel = worktree_rel(&repo, Path::new(file))?;
    if rel
        .components()
        .any(|component| matches!(component, Component::Normal(name) if name == ".git"))
    {
        return Err(git2::Error::from_str("invalid path"));
    }
    let oid = stash_oid(&mut repo, index)?;
    let commit = repo.find_commit(oid)?;
    let tree = commit.tree()?;
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let stash_unix = commit.time().seconds();
    let kind = classify_stash_path(&repo, &commit, &tree, workdir, &rel, stash_unix)?;
    match kind {
        StashPathKind::Identical => {}
        StashPathKind::Apply => write_stash_blob(&repo, workdir, &tree, &rel)?,
        StashPathKind::Head | StashPathKind::Diverge { .. } => {
            if keep == KeepSide::Stashed {
                write_stash_blob(&repo, workdir, &tree, &rel)?;
            }
        }
    }
    drop(tree);
    drop(commit);
    drop_stash_path_in_repo(&mut repo, index, &rel)
}

/// Remove one path from a stash without writing the worktree. Drops the
/// stash when it was the last remaining path. Dest never under `.git`.
pub fn stash_drop_path(repo_path: &Path, index: usize, file: &str) -> Result<(), git2::Error> {
    super::with_worktree_operation(repo_path, "drop stash path", || {
        stash_drop_path_locked(repo_path, index, file)
    })
}

fn stash_drop_path_locked(repo_path: &Path, index: usize, file: &str) -> Result<(), git2::Error> {
    let mut repo = open_worktree(repo_path)?;
    let rel = worktree_rel(&repo, Path::new(file))?;
    if rel
        .components()
        .any(|component| matches!(component, Component::Normal(name) if name == ".git"))
    {
        return Err(git2::Error::from_str("invalid path"));
    }
    drop_stash_path_in_repo(&mut repo, index, &rel)
}

fn drop_stash_path_in_repo(
    repo: &mut git2::Repository,
    index: usize,
    rel: &Path,
) -> Result<(), git2::Error> {
    let oid = stash_oid(repo, index)?;
    let commit = repo.find_commit(oid)?;
    let tree = commit.tree()?;
    let files = commit_files(repo, oid)?;
    let remaining = files.iter().any(|entry| Path::new(&entry.path) != rel);
    if !remaining {
        drop(tree);
        drop(commit);
        repo.stash_drop(index)?;
        return Ok(());
    }
    let spec = match commit.parent(0) {
        Ok(parent) => tree_entry_spec(&parent.tree()?, rel)?,
        Err(_) => None,
    };
    let new_tree_oid = tree_set_path(repo, &tree, rel, spec)?;
    let new_tree = repo.find_tree(new_tree_oid)?;
    if new_tree.is_empty() {
        drop(new_tree);
        drop(tree);
        drop(commit);
        repo.stash_drop(index)?;
        return Ok(());
    }
    let new_oid = commit.amend(None, None, None, None, None, Some(&new_tree))?;
    drop(new_tree);
    drop(tree);
    drop(commit);
    replace_stash_oid(repo, index, new_oid)
}

fn tree_entry_spec(
    tree: &git2::Tree<'_>,
    rel: &Path,
) -> Result<Option<(git2::Oid, i32)>, git2::Error> {
    match tree.get_path(rel) {
        Ok(entry) => Ok(Some((entry.id(), entry.filemode()))),
        Err(err) if err.code() == git2::ErrorCode::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

/// Put `spec` at `rel`, or remove `rel` when `spec` is `None`.
/// Restoring the first-parent blob keeps `commit_files` from listing a
/// deletion, which would keep the path in Stashed files after Unstash.
fn tree_set_path(
    repo: &git2::Repository,
    tree: &git2::Tree<'_>,
    rel: &Path,
    spec: Option<(git2::Oid, i32)>,
) -> Result<git2::Oid, git2::Error> {
    let mut comps = rel.components();
    let Some(Component::Normal(first)) = comps.next() else {
        return Err(git2::Error::from_str("invalid path"));
    };
    let name = first
        .to_str()
        .ok_or_else(|| git2::Error::from_str("invalid path"))?;
    let rest = comps.as_path();
    let mut builder = repo.treebuilder(Some(tree))?;
    if rest.as_os_str().is_empty() {
        match spec {
            None => {
                if tree.get_name(name).is_some() {
                    builder.remove(name)?;
                }
            }
            Some((oid, mode)) => {
                builder.insert(name, oid, mode)?;
            }
        }
    } else {
        match spec {
            None => {
                let Some(entry) = tree.get_name(name) else {
                    return builder.write();
                };
                let subtree = repo.find_tree(entry.id())?;
                let new_sub = tree_set_path(repo, &subtree, rest, None)?;
                let new_tree = repo.find_tree(new_sub)?;
                if new_tree.is_empty() {
                    builder.remove(name)?;
                } else {
                    builder.insert(name, new_sub, 0o040_000)?;
                }
            }
            Some(_) => {
                let subtree = match tree.get_name(name) {
                    Some(entry) if entry.kind() == Some(git2::ObjectType::Tree) => {
                        repo.find_tree(entry.id())?
                    }
                    _ => {
                        let empty = repo.treebuilder(None)?.write()?;
                        repo.find_tree(empty)?
                    }
                };
                let new_sub = tree_set_path(repo, &subtree, rest, spec)?;
                builder.insert(name, new_sub, 0o040_000)?;
            }
        }
    }
    builder.write()
}

fn replace_stash_oid(
    repo: &mut git2::Repository,
    index: usize,
    new_oid: git2::Oid,
) -> Result<(), git2::Error> {
    let mut stack = Vec::new();
    repo.stash_foreach(|_, message, oid| {
        stack.push((*oid, message.to_string()));
        true
    })?;
    if index >= stack.len() {
        return Err(git2::Error::from_str("stash index out of range"));
    }
    stack[index].0 = new_oid;
    loop {
        let mut any = false;
        repo.stash_foreach(|_, _, _| {
            any = true;
            false
        })?;
        if !any {
            break;
        }
        repo.stash_drop(0)?;
    }
    let (head_oid, head_msg) = stack
        .first()
        .ok_or_else(|| git2::Error::from_str("stash index out of range"))?;
    let head_msg = if head_msg.is_empty() {
        "WIP"
    } else {
        head_msg.as_str()
    };
    repo.reference("refs/stash", *head_oid, true, head_msg)?;
    repo.reference_ensure_log("refs/stash")?;
    let mut log = repo.reflog("refs/stash")?;
    while !log.is_empty() {
        log.remove(0, false)?;
    }
    let sig = repo.signature()?;
    for (oid, message) in stack.iter().rev() {
        let msg = if message.is_empty() {
            None
        } else {
            Some(message.as_str())
        };
        log.append(*oid, &sig, msg)?;
    }
    log.write()?;
    Ok(())
}

/// Keep side for one stash path from a bulk Stashed / Latest / newest rule.
#[must_use]
pub fn keep_side_for_path(kind: &StashPathKind, rule: StashKeepAll) -> KeepSide {
    match kind {
        StashPathKind::Diverge { suggested, .. } => match rule {
            StashKeepAll::Newest => *suggested,
            StashKeepAll::Current => KeepSide::Current,
            StashKeepAll::Stashed => KeepSide::Stashed,
        },
        StashPathKind::Head => match rule {
            StashKeepAll::Current => KeepSide::Current,
            StashKeepAll::Newest | StashKeepAll::Stashed => KeepSide::Stashed,
        },
        StashPathKind::Apply | StashPathKind::Identical => KeepSide::Stashed,
    }
}

/// Fill resolutions for every diverging path from a bulk rule.
#[must_use]
pub fn resolutions_from_keep_all(
    preview: &StashPopPreview,
    rule: StashKeepAll,
) -> HashMap<String, KeepSide> {
    let mut map = HashMap::new();
    for path in &preview.paths {
        if matches!(path.kind, StashPathKind::Apply | StashPathKind::Identical) {
            continue;
        }
        map.insert(path.path.clone(), keep_side_for_path(&path.kind, rule));
    }
    map
}

/// Pop every stash from newest to oldest. Diverging paths follow `rule`.
pub fn unstash_all(repo_path: &Path, rule: StashKeepAll) -> Result<usize, git2::Error> {
    super::with_worktree_operation(repo_path, "apply all stashes", || {
        unstash_all_locked(repo_path, rule)
    })
}

fn unstash_all_locked(repo_path: &Path, rule: StashKeepAll) -> Result<usize, git2::Error> {
    let start = list_stashes(repo_path)?.len();
    let mut applied = 0usize;
    for _ in 0..start {
        if list_stashes(repo_path)?.is_empty() {
            break;
        }
        let preview = inspect_stash_pop(repo_path, 0)?;
        let map = resolutions_from_keep_all(&preview, rule);
        stash_pop_resolved(repo_path, 0, &map)?;
        applied += 1;
    }
    Ok(applied)
}

fn tree_blob_at(
    repo: &git2::Repository,
    commit: Option<&git2::Commit<'_>>,
    rel: &Path,
) -> Result<Option<Vec<u8>>, git2::Error> {
    let Some(commit) = commit else {
        return Ok(None);
    };
    match commit.tree() {
        Ok(tree) => blob_bytes_at(repo, &tree, rel),
        Err(_) => Ok(None),
    }
}

fn blob_bytes_at(
    repo: &git2::Repository,
    tree: &git2::Tree<'_>,
    rel: &Path,
) -> Result<Option<Vec<u8>>, git2::Error> {
    match tree.get_path(rel) {
        Ok(entry) => {
            let object = entry.to_object(repo)?;
            let blob = object.peel_to_blob()?;
            Ok(Some(blob.content().to_vec()))
        }
        Err(err) if err.code() == git2::ErrorCode::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

fn write_stash_blob(
    repo: &git2::Repository,
    workdir: &Path,
    tree: &git2::Tree<'_>,
    rel: &Path,
) -> Result<(), git2::Error> {
    if rel
        .components()
        .any(|component| component.as_os_str() == ".git")
    {
        return Err(git2::Error::from_str("invalid path"));
    }
    let abs = workdir.join(rel);
    let Some(bytes) = blob_bytes_at(repo, tree, rel)? else {
        if abs.is_file() {
            std::fs::remove_file(&abs).map_err(|err| git2::Error::from_str(&err.to_string()))?;
        }
        return Ok(());
    };
    if let Some(parent) = abs.parent() {
        std::fs::create_dir_all(parent).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    }
    std::fs::write(&abs, bytes).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    Ok(())
}

/// Apply one stash onto the worktree and drop it. Checkout filters stay off.
#[cfg(test)]
pub fn stash_pop(repo_path: &Path, index: usize) -> Result<(), git2::Error> {
    super::with_worktree_operation(repo_path, "apply stash", || {
        stash_pop_locked(repo_path, index)
    })
}

#[cfg(test)]
fn stash_pop_locked(repo_path: &Path, index: usize) -> Result<(), git2::Error> {
    let mut repo = open_worktree(repo_path)?;
    refuse_missing_stash(&mut repo, index)?;
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.disable_filters(true);
    let mut opts = git2::StashApplyOptions::new();
    opts.checkout_options(checkout);
    repo.stash_pop(index, Some(&mut opts))
}

/// Remove one stash without applying it.
#[cfg(test)]
pub fn stash_drop(repo_path: &Path, index: usize) -> Result<(), git2::Error> {
    super::with_worktree_operation(repo_path, "drop stash", || {
        stash_drop_locked(repo_path, index)
    })
}

#[cfg(test)]
fn stash_drop_locked(repo_path: &Path, index: usize) -> Result<(), git2::Error> {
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
    park_unstaged_except(repo, status, &[])
}

fn park_unstaged_except(
    repo: &git2::Repository,
    status: &WorktreeStatus,
    skip: &[&Path],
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
        if skip.contains(&rel.as_path()) {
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
    skip: &[&Path],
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
        if skip.contains(&rel.as_path()) {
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

#[cfg(test)]
fn refuse_missing_stash(repo: &mut git2::Repository, index: usize) -> Result<(), git2::Error> {
    stash_oid(repo, index).map(|_| ())
}
