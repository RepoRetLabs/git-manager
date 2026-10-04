//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictFile {
    pub path: String,
    pub binary: bool,
}

/// Ours / theirs / ancestor / worktree text for one conflicted path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictSides {
    pub path: String,
    pub ours: Option<String>,
    pub theirs: Option<String>,
    pub ancestor: Option<String>,
    pub result: Option<String>,
    pub binary: bool,
}

/// Conflicted index paths, sorted. Does not fetch.
pub fn load_conflicts(path: &Path) -> Result<Vec<ConflictFile>, git2::Error> {
    let repo = open_repository(path)?;
    let index = repo.index()?;
    if !index.has_conflicts() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for conflict in index.conflicts()? {
        let conflict = conflict?;
        let Some(rel) = conflict_path(&conflict) else {
            continue;
        };
        let sides = conflict_sides_in(&repo, &rel, &conflict)?;
        files.push(ConflictFile {
            path: rel.to_string_lossy().into_owned(),
            binary: sides.binary,
        });
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

/// Load ours / theirs / worktree text for one conflicted path.
pub fn load_conflict_sides(path: &Path, file: &Path) -> Result<ConflictSides, git2::Error> {
    let repo = open_repository(path)?;
    let rel = worktree_rel(&repo, file)?;
    let index = repo.index()?;
    let conflict = index.conflict_get(&rel)?;
    conflict_sides_in(&repo, &rel, &conflict)
}

/// Which copy a confirmed GitHub-tab resolution stages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictPick {
    /// Stage 2. The commit already on this branch.
    Local,
    /// Stage 3. The commit that pull merged in.
    Pull,
    /// Bytes currently in the worktree, including a hand edit.
    Worktree,
}

/// Stage one side of a conflict and drop the index stages.
/// A missing side removes the worktree file. No filters, mergetool, or checkout.
pub fn write_conflict_pick(
    path: &Path,
    file: &Path,
    pick: ConflictPick,
) -> Result<(), git2::Error> {
    let repo = open_repository(path)?;
    let rel = worktree_rel(&repo, file)?;
    let mut index = repo.index()?;
    let conflict = index.conflict_get(&rel)?;
    let bytes = match pick {
        ConflictPick::Local => stage_bytes(&repo, conflict.our.as_ref())?,
        ConflictPick::Pull => stage_bytes(&repo, conflict.their.as_ref())?,
        ConflictPick::Worktree => worktree_bytes(&repo, &rel)?,
    };
    if let Some(bytes) = bytes {
        drop(index);
        drop(repo);
        return write_resolution(path, file, &bytes);
    }
    resolve_absent(&repo, &mut index, &rel)
}

/// Write a confirmed resolution: worktree bytes as data, then stage and
/// drop the index conflict. No filters, mergetool, or checkout.
pub fn write_resolution(path: &Path, file: &Path, bytes: &[u8]) -> Result<(), git2::Error> {
    let repo = open_repository(path)?;
    let rel = worktree_rel(&repo, file)?;
    let mut index = repo.index()?;
    index.conflict_get(&rel)?;
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let abs = workdir.join(&rel);
    if let Some(parent) = abs.parent() {
        std::fs::create_dir_all(parent).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    }
    std::fs::write(&abs, bytes).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    let meta = std::fs::metadata(&abs).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    let entry = buffer_index_entry(&rel, blob_mode(&meta))?;
    index.add_frombuffer(&entry, bytes)?;
    index.conflict_remove(&rel)?;
    index.write()?;
    Ok(())
}

/// Whether a merge is in progress (`MERGE_HEAD`).
pub fn merge_in_progress(path: &Path) -> Result<bool, git2::Error> {
    Ok(merge_head_oid(&open_repository(path)?)?.is_some())
}

pub(crate) fn merge_head_oid(repo: &git2::Repository) -> Result<Option<git2::Oid>, git2::Error> {
    match repo.find_reference("MERGE_HEAD") {
        Ok(reference) => Ok(reference.target()),
        Err(err) if is_unborn_or_missing_head(&err) => Ok(None),
        Err(err) if err.code() == git2::ErrorCode::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

fn stage_bytes(
    repo: &git2::Repository,
    entry: Option<&git2::IndexEntry>,
) -> Result<Option<Vec<u8>>, git2::Error> {
    let Some(entry) = entry else {
        return Ok(None);
    };
    if entry.id.is_zero() {
        return Ok(None);
    }
    let blob = repo.find_blob(entry.id)?;
    Ok(Some(blob.content().to_vec()))
}

fn worktree_bytes(repo: &git2::Repository, rel: &Path) -> Result<Option<Vec<u8>>, git2::Error> {
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let abs = workdir.join(rel);
    if !abs.is_file() {
        return Ok(None);
    }
    std::fs::read(&abs)
        .map(Some)
        .map_err(|err| git2::Error::from_str(&err.to_string()))
}

fn resolve_absent(
    repo: &git2::Repository,
    index: &mut git2::Index,
    rel: &Path,
) -> Result<(), git2::Error> {
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let abs = workdir.join(rel);
    if abs.is_file() {
        std::fs::remove_file(&abs).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    }
    index.conflict_remove(rel)?;
    let _ = index.remove_path(rel);
    index.write()?;
    Ok(())
}

fn conflict_path(conflict: &git2::IndexConflict) -> Option<PathBuf> {
    conflict
        .our
        .as_ref()
        .or(conflict.their.as_ref())
        .or(conflict.ancestor.as_ref())
        .and_then(|entry| std::str::from_utf8(&entry.path).ok())
        .map(PathBuf::from)
}

fn conflict_sides_in(
    repo: &git2::Repository,
    rel: &Path,
    conflict: &git2::IndexConflict,
) -> Result<ConflictSides, git2::Error> {
    let (ours_bin, ours) = blob_from_index(repo, conflict.our.as_ref())?;
    let (theirs_bin, theirs) = blob_from_index(repo, conflict.their.as_ref())?;
    let (ancestor_bin, ancestor) = blob_from_index(repo, conflict.ancestor.as_ref())?;
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let (result_bin, result) = worktree_text(workdir, rel)?;
    Ok(ConflictSides {
        path: rel.to_string_lossy().into_owned(),
        ours,
        theirs,
        ancestor,
        result,
        binary: ours_bin || theirs_bin || ancestor_bin || result_bin,
    })
}

pub(crate) fn index_text(
    repo: &git2::Repository,
    index: &git2::Index,
    rel: &Path,
) -> Result<(bool, Option<String>), git2::Error> {
    blob_from_index(repo, index.get_path(rel, 0).as_ref())
}

pub(crate) fn head_text(
    repo: &git2::Repository,
    rel: &Path,
) -> Result<(bool, Option<String>), git2::Error> {
    let tree = match repo.head() {
        Ok(head) => Some(head.peel_to_tree()?),
        Err(err) if is_unborn_or_missing_head(&err) => None,
        Err(err) => return Err(err),
    };
    blob_text_at(repo, tree.as_ref(), &rel.to_string_lossy())
}

pub(crate) fn blob_from_index(
    repo: &git2::Repository,
    entry: Option<&git2::IndexEntry>,
) -> Result<(bool, Option<String>), git2::Error> {
    let Some(entry) = entry else {
        return Ok((false, None));
    };
    if entry.id.is_zero() {
        return Ok((false, None));
    }
    let blob = repo.find_blob(entry.id)?;
    if blob.is_binary() {
        Ok((true, None))
    } else {
        Ok((
            false,
            Some(String::from_utf8_lossy(blob.content()).into_owned()),
        ))
    }
}

pub(crate) fn worktree_text(
    workdir: &Path,
    rel: &Path,
) -> Result<(bool, Option<String>), git2::Error> {
    let abs = workdir.join(rel);
    if !abs.is_file() {
        return Ok((false, None));
    }
    let bytes = std::fs::read(&abs).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    if bytes.contains(&0) {
        Ok((true, None))
    } else {
        Ok((false, Some(String::from_utf8_lossy(&bytes).into_owned())))
    }
}

pub(crate) fn worktree_rel(repo: &git2::Repository, file: &Path) -> Result<PathBuf, git2::Error> {
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let abs = if file.is_absolute() {
        file.to_path_buf()
    } else {
        workdir.join(file)
    };
    let rel = abs
        .strip_prefix(workdir)
        .map_err(|_| git2::Error::from_str("path outside worktree"))?;
    if rel.as_os_str().is_empty()
        || rel
            .components()
            .any(|component| matches!(component, Component::ParentDir | Component::Prefix(_)))
    {
        return Err(git2::Error::from_str("invalid path"));
    }
    Ok(rel.to_path_buf())
}

pub(crate) fn blob_mode(meta: &std::fs::Metadata) -> u32 {
    if meta.permissions().mode() & 0o111 != 0 {
        0o100755
    } else {
        0o100644
    }
}

pub(crate) fn buffer_index_entry(rel: &Path, mode: u32) -> Result<git2::IndexEntry, git2::Error> {
    let path = rel
        .to_str()
        .ok_or_else(|| git2::Error::from_str("path is not UTF-8"))?
        .replace('\\', "/")
        .into_bytes();
    if path.contains(&0) {
        return Err(git2::Error::from_str("path contains NUL"));
    }
    Ok(git2::IndexEntry {
        ctime: git2::IndexTime::new(0, 0),
        mtime: git2::IndexTime::new(0, 0),
        dev: 0,
        ino: 0,
        mode,
        uid: 0,
        gid: 0,
        file_size: 0,
        id: git2::Oid::zero(),
        flags: 0,
        flags_extended: 0,
        path,
    })
}
