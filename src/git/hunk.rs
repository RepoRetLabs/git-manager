//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::path::{Path, PathBuf};

/// One git2 diff hunk. Line starts are 1-based; `0` means an empty side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiffHunk {
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
}

/// git2 hunks for one path, or `binary` with an empty list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HunkList {
    pub hunks: Vec<DiffHunk>,
    pub binary: bool,
}

/// List git2 hunks for one unstaged (index vs worktree) or staged (HEAD vs index) path.
pub fn list_hunks(
    repo_path: &Path,
    file: &Path,
    side: StatusSide,
) -> Result<HunkList, git2::Error> {
    let repo = open_repository(repo_path)?;
    let rel = hunk_rel(&repo, file)?;
    refuse_conflicted(&repo, &rel)?;
    refuse_missing_or_dir(&repo, &rel)?;
    collect_hunks(&repo, &rel, side)
}

/// Stage one unstaged hunk into the index. The worktree is not written.
pub fn stage_hunk(repo_path: &Path, file: &Path, hunk_index: usize) -> Result<(), git2::Error> {
    apply_hunk_verb(repo_path, file, hunk_index, HunkVerb::Stage)
}

/// Drop one staged hunk from the index. The worktree is not written.
pub fn unstage_hunk(repo_path: &Path, file: &Path, hunk_index: usize) -> Result<(), git2::Error> {
    apply_hunk_verb(repo_path, file, hunk_index, HunkVerb::Unstage)
}

/// Restore one unstaged hunk onto the worktree. The index is not written.
pub fn discard_hunk(repo_path: &Path, file: &Path, hunk_index: usize) -> Result<(), git2::Error> {
    apply_hunk_verb(repo_path, file, hunk_index, HunkVerb::Discard)
}

#[derive(Clone, Copy)]
enum HunkVerb {
    Stage,
    Unstage,
    Discard,
}

fn apply_hunk_verb(
    repo_path: &Path,
    file: &Path,
    hunk_index: usize,
    verb: HunkVerb,
) -> Result<(), git2::Error> {
    super::with_worktree_operation(repo_path, "edit hunk", || {
        apply_hunk_verb_locked(repo_path, file, hunk_index, verb)
    })
}

fn apply_hunk_verb_locked(
    repo_path: &Path,
    file: &Path,
    hunk_index: usize,
    verb: HunkVerb,
) -> Result<(), git2::Error> {
    let repo = open_repository(repo_path)?;
    let rel = hunk_rel(&repo, file)?;
    refuse_conflicted(&repo, &rel)?;
    refuse_missing_or_dir(&repo, &rel)?;
    let side = match verb {
        HunkVerb::Stage | HunkVerb::Discard => StatusSide::Unstaged,
        HunkVerb::Unstage => StatusSide::Staged,
    };
    let listed = collect_hunks(&repo, &rel, side)?;
    if listed.binary {
        return Err(git2::Error::from_str("binary file"));
    }
    if hunk_index >= listed.hunks.len() {
        return Err(git2::Error::from_str("hunk index out of range"));
    }
    let (old, new) = side_text(&repo, &rel, side)?;
    let selected: Vec<usize> = match verb {
        HunkVerb::Stage => vec![hunk_index],
        HunkVerb::Unstage | HunkVerb::Discard => (0..listed.hunks.len())
            .filter(|i| *i != hunk_index)
            .collect(),
    };
    let bytes = reconstruct(&old, &new, &listed.hunks, &selected)?;
    match verb {
        HunkVerb::Stage => write_index_only(&repo, &rel, &bytes),
        HunkVerb::Unstage => write_unstage(&repo, &rel, &bytes),
        HunkVerb::Discard => write_worktree_only(&repo, &rel, &bytes),
    }
}

fn hunk_rel(repo: &git2::Repository, file: &Path) -> Result<PathBuf, git2::Error> {
    let rel = worktree_rel(repo, file)?;
    if rel
        .components()
        .any(|component| component.as_os_str() == ".git")
    {
        return Err(git2::Error::from_str("invalid path"));
    }
    Ok(rel)
}

fn refuse_conflicted(repo: &git2::Repository, rel: &Path) -> Result<(), git2::Error> {
    let index = repo.index()?;
    if index.has_conflicts() && index.conflict_get(rel).is_ok() {
        return Err(git2::Error::from_str("path is conflicted"));
    }
    Ok(())
}

fn refuse_missing_or_dir(repo: &git2::Repository, rel: &Path) -> Result<(), git2::Error> {
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let abs = workdir.join(rel);
    if abs.is_dir() {
        return Err(git2::Error::from_str("path is a directory"));
    }
    let in_worktree = abs.is_file();
    let in_index = repo.index()?.get_path(rel, 0).is_some();
    if !in_worktree && !in_index && !path_in_head(repo, rel)? {
        return Err(git2::Error::from_str("path not found"));
    }
    Ok(())
}

fn path_in_head(repo: &git2::Repository, rel: &Path) -> Result<bool, git2::Error> {
    match repo.head() {
        Ok(head) => match head.peel_to_tree()?.get_path(rel) {
            Ok(_) => Ok(true),
            Err(err) if err.code() == git2::ErrorCode::NotFound => Ok(false),
            Err(err) => Err(err),
        },
        Err(err) if is_unborn_or_missing_head(&err) => Ok(false),
        Err(err) => Err(err),
    }
}

fn collect_hunks(
    repo: &git2::Repository,
    rel: &Path,
    side: StatusSide,
) -> Result<HunkList, git2::Error> {
    if sides_binary(repo, rel, side)? {
        return Ok(HunkList {
            hunks: Vec::new(),
            binary: true,
        });
    }
    let diff = diff_for_side(repo, rel, side)?;
    let mut hunks = Vec::new();
    let mut binary = false;
    let mut file_cb = |delta: git2::DiffDelta<'_>, _: f32| -> bool {
        if delta_is_rel(&delta, rel)
            && (delta.flags().is_binary()
                || delta.old_file().is_binary()
                || delta.new_file().is_binary())
        {
            binary = true;
        }
        true
    };
    let mut hunk_cb = |delta: git2::DiffDelta<'_>, hunk: git2::DiffHunk<'_>| -> bool {
        if delta_is_rel(&delta, rel) {
            hunks.push(DiffHunk {
                old_start: hunk.old_start(),
                old_lines: hunk.old_lines(),
                new_start: hunk.new_start(),
                new_lines: hunk.new_lines(),
            });
        }
        true
    };
    diff.foreach(&mut file_cb, None, Some(&mut hunk_cb), None)?;
    if binary {
        hunks.clear();
    }
    Ok(HunkList { hunks, binary })
}

fn delta_is_rel(delta: &git2::DiffDelta<'_>, rel: &Path) -> bool {
    delta.new_file().path() == Some(rel) || delta.old_file().path() == Some(rel)
}

fn diff_for_side<'repo>(
    repo: &'repo git2::Repository,
    rel: &Path,
    side: StatusSide,
) -> Result<git2::Diff<'repo>, git2::Error> {
    let mut opts = git2::DiffOptions::new();
    // Zero context so nearby edits stay separate hunks. Default U3 merges
    // them, and Stage/Discard then rewrites the whole file.
    opts.context_lines(0)
        .interhunk_lines(0)
        .pathspec(rel)
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .show_untracked_content(true);
    match side {
        StatusSide::Unstaged => repo.diff_index_to_workdir(None, Some(&mut opts)),
        StatusSide::Staged => {
            let tree = match repo.head() {
                Ok(head) => Some(head.peel_to_tree()?),
                Err(err) if is_unborn_or_missing_head(&err) => None,
                Err(err) => return Err(err),
            };
            repo.diff_tree_to_index(tree.as_ref(), None, Some(&mut opts))
        }
    }
}

fn sides_binary(
    repo: &git2::Repository,
    rel: &Path,
    side: StatusSide,
) -> Result<bool, git2::Error> {
    let (old_bin, _, new_bin, _) = side_bytes(repo, rel, side)?;
    Ok(old_bin || new_bin)
}

fn side_text(
    repo: &git2::Repository,
    rel: &Path,
    side: StatusSide,
) -> Result<(Vec<u8>, Vec<u8>), git2::Error> {
    let (old_bin, old, new_bin, new) = side_bytes(repo, rel, side)?;
    if old_bin || new_bin {
        return Err(git2::Error::from_str("binary file"));
    }
    Ok((old.unwrap_or_default(), new.unwrap_or_default()))
}

fn side_bytes(
    repo: &git2::Repository,
    rel: &Path,
    side: StatusSide,
) -> Result<(bool, Option<Vec<u8>>, bool, Option<Vec<u8>>), git2::Error> {
    match side {
        StatusSide::Unstaged => {
            let index = repo.index()?;
            let (old_bin, old) = match index.get_path(rel, 0) {
                Some(entry) => oid_bytes(repo, entry.id)?,
                None => (false, None),
            };
            let workdir = repo
                .workdir()
                .ok_or_else(|| git2::Error::from_str("bare repository"))?;
            let (new_bin, new) = file_bytes(&workdir.join(rel))?;
            Ok((old_bin, old, new_bin, new))
        }
        StatusSide::Staged => {
            let (old_bin, old) = head_bytes(repo, rel)?;
            let index = repo.index()?;
            let (new_bin, new) = match index.get_path(rel, 0) {
                Some(entry) => oid_bytes(repo, entry.id)?,
                None => (false, None),
            };
            Ok((old_bin, old, new_bin, new))
        }
    }
}

fn head_bytes(repo: &git2::Repository, rel: &Path) -> Result<(bool, Option<Vec<u8>>), git2::Error> {
    let tree = match repo.head() {
        Ok(head) => Some(head.peel_to_tree()?),
        Err(err) if is_unborn_or_missing_head(&err) => None,
        Err(err) => return Err(err),
    };
    let Some(tree) = tree else {
        return Ok((false, None));
    };
    match tree.get_path(rel) {
        Ok(entry) => oid_bytes(repo, entry.id()),
        Err(err) if err.code() == git2::ErrorCode::NotFound => Ok((false, None)),
        Err(err) => Err(err),
    }
}

fn oid_bytes(
    repo: &git2::Repository,
    id: git2::Oid,
) -> Result<(bool, Option<Vec<u8>>), git2::Error> {
    if id.is_zero() {
        return Ok((false, None));
    }
    let blob = repo.find_blob(id)?;
    let bytes = blob.content().to_vec();
    if blob.is_binary() || bytes.contains(&0) {
        Ok((true, None))
    } else {
        Ok((false, Some(bytes)))
    }
}

fn file_bytes(abs: &Path) -> Result<(bool, Option<Vec<u8>>), git2::Error> {
    if !abs.is_file() {
        return Ok((false, None));
    }
    let bytes = std::fs::read(abs).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    if bytes.contains(&0) {
        Ok((true, None))
    } else {
        Ok((false, Some(bytes)))
    }
}

fn reconstruct(
    old: &[u8],
    new: &[u8],
    hunks: &[DiffHunk],
    selected: &[usize],
) -> Result<Vec<u8>, git2::Error> {
    let (mut old_lines, old_ended) = split_text(old);
    let (new_lines, new_ended) = split_text(new);
    let mut order = selected.to_vec();
    order.sort_unstable();
    for &i in order.iter().rev() {
        let hunk = hunks
            .get(i)
            .ok_or_else(|| git2::Error::from_str("hunk index out of range"))?;
        let (old_a, old_b) = line_span(hunk.old_start, hunk.old_lines, old_lines.len())?;
        let (new_a, new_b) = line_span(hunk.new_start, hunk.new_lines, new_lines.len())?;
        let replacement = new_lines[new_a..new_b].to_vec();
        old_lines.splice(old_a..old_b, replacement);
    }
    let ended = if old_lines.is_empty() {
        false
    } else {
        old_ended || new_ended
    };
    Ok(join_lines(&old_lines, ended))
}

fn split_text(bytes: &[u8]) -> (Vec<Vec<u8>>, bool) {
    if bytes.is_empty() {
        return (Vec::new(), false);
    }
    let ended = bytes.last() == Some(&b'\n');
    let body = if ended {
        &bytes[..bytes.len() - 1]
    } else {
        bytes
    };
    if body.is_empty() {
        return (vec![Vec::new()], true);
    }
    (
        body.split(|byte| *byte == b'\n')
            .map(<[u8]>::to_vec)
            .collect(),
        ended,
    )
}

fn join_lines(lines: &[Vec<u8>], ended: bool) -> Vec<u8> {
    if lines.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            out.push(b'\n');
        }
        out.extend_from_slice(line);
    }
    if ended {
        out.push(b'\n');
    }
    out
}

fn line_span(start: u32, lines: u32, len: usize) -> Result<(usize, usize), git2::Error> {
    let (a, b) = if start == 0 || lines == 0 {
        let at = start as usize;
        (at, at)
    } else {
        let a = start as usize - 1;
        (a, a + lines as usize)
    };
    if a > len || b > len {
        return Err(git2::Error::from_str("hunk range out of bounds"));
    }
    Ok((a, b))
}

fn write_index_only(repo: &git2::Repository, rel: &Path, bytes: &[u8]) -> Result<(), git2::Error> {
    let mut index = repo.index()?;
    add_bytes(&mut index, repo, rel, bytes)?;
    index.write()?;
    Ok(())
}

fn write_unstage(repo: &git2::Repository, rel: &Path, bytes: &[u8]) -> Result<(), git2::Error> {
    let (head_bin, head) = head_bytes(repo, rel)?;
    if head_bin {
        return Err(git2::Error::from_str("binary file"));
    }
    if head.as_deref() == Some(bytes) {
        return reset_path_to_head(repo, rel);
    }
    if head.is_none() && bytes.is_empty() {
        let mut index = repo.index()?;
        let _ = index.remove_path(rel);
        index.write()?;
        return Ok(());
    }
    write_index_only(repo, rel, bytes)
}

fn reset_path_to_head(repo: &git2::Repository, rel: &Path) -> Result<(), git2::Error> {
    match repo.head() {
        Ok(head) => {
            let object = head.peel(git2::ObjectType::Commit)?;
            repo.reset_default(Some(&object), std::iter::once(rel))?;
            Ok(())
        }
        Err(err) if is_unborn_or_missing_head(&err) => {
            let mut index = repo.index()?;
            let _ = index.remove_path(rel);
            index.write()?;
            Ok(())
        }
        Err(err) => Err(err),
    }
}

fn write_worktree_only(
    repo: &git2::Repository,
    rel: &Path,
    bytes: &[u8],
) -> Result<(), git2::Error> {
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let abs = workdir.join(rel);
    let untracked_only = repo.index()?.get_path(rel, 0).is_none();
    if bytes.is_empty() && untracked_only {
        return match std::fs::remove_file(&abs) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(git2::Error::from_str(&err.to_string())),
        };
    }
    std::fs::write(&abs, bytes).map_err(|err| git2::Error::from_str(&err.to_string()))
}

fn add_bytes(
    index: &mut git2::Index,
    repo: &git2::Repository,
    rel: &Path,
    bytes: &[u8],
) -> Result<(), git2::Error> {
    let mode = if let Some(entry) = index.get_path(rel, 0) {
        entry.mode
    } else {
        let workdir = repo
            .workdir()
            .ok_or_else(|| git2::Error::from_str("bare repository"))?;
        let abs = workdir.join(rel);
        if abs.is_file() {
            let meta =
                std::fs::metadata(&abs).map_err(|err| git2::Error::from_str(&err.to_string()))?;
            blob_mode(&meta)
        } else {
            0o100644
        }
    };
    let entry = buffer_index_entry(rel, mode)?;
    index.add_frombuffer(&entry, bytes)?;
    Ok(())
}
