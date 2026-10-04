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

/// One `<<<<<<<` / `=======` / `>>>>>>>` block inside a worktree file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConflictRegion {
    /// Byte offset of the start marker, through the end marker's newline.
    pub start: usize,
    pub end: usize,
    pub local: String,
    pub pull: String,
}

/// What replaces one conflict block in the Result pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictRegionChoice {
    Local,
    Pull,
    /// Local lines, then pull lines.
    Both,
}

/// Marker blocks in order. A broken start marker with no end is skipped.
#[must_use]
pub fn conflict_regions(text: &str) -> Vec<ConflictRegion> {
    let lines = line_spans(text);
    let mut regions = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        if !is_conflict_start(lines[index].body) {
            index += 1;
            continue;
        }
        let start = lines[index].start;
        let mut mid = None;
        let mut end = None;
        let mut base = None;
        let mut look = index + 1;
        while look < lines.len() {
            if is_conflict_start(lines[look].body) {
                break;
            }
            if base.is_none() && mid.is_none() && is_conflict_base(lines[look].body) {
                base = Some(look);
            } else if mid.is_none() && is_conflict_mid(lines[look].body) {
                mid = Some(look);
            } else if mid.is_some() && is_conflict_end(lines[look].body) {
                end = Some(look);
                break;
            }
            look += 1;
        }
        let (Some(mid), Some(end_at)) = (mid, end) else {
            index += 1;
            continue;
        };
        let local_end = base.unwrap_or(mid);
        let local = text[lines[index].end..lines[local_end].start].to_string();
        let pull = text[lines[mid].end..lines[end_at].start].to_string();
        regions.push(ConflictRegion {
            start,
            end: lines[end_at].end,
            local,
            pull,
        });
        index = end_at + 1;
    }
    regions
}

/// True while a start marker is still in the text.
#[must_use]
pub fn conflict_markers_remain(text: &str) -> bool {
    line_spans(text)
        .iter()
        .any(|line| is_conflict_start(line.body))
}

/// Label beside Result. `count` is the number of marker blocks still in the text.
#[must_use]
pub fn conflict_region_label(index: usize, count: usize) -> String {
    if count == 0 {
        "Whole file".to_string()
    } else {
        format!("Conflict {} of {count}", index.saturating_add(1))
    }
}

/// Replace one marker block. `None` when `index` is past the blocks still present.
#[must_use]
#[cfg_attr(not(test), allow(dead_code))]
pub fn apply_conflict_region(
    text: &str,
    index: usize,
    choice: ConflictRegionChoice,
) -> Option<String> {
    let region = conflict_regions(text).into_iter().nth(index)?;
    let body = combine_conflict_sides(&region.local, &region.pull, choice);
    let body = finish_replaced_block(&body, text[..region.end].ends_with('\n'));
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..region.start]);
    out.push_str(&body);
    out.push_str(&text[region.end..]);
    Some(out)
}

/// Rendered Result text. `starts` locates each original block. `added` is the
/// byte range of each chosen replacement, which the Result pane paints green.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConflictRender {
    pub text: String,
    pub starts: Vec<usize>,
    pub added: Vec<(usize, usize)>,
}

/// Result text after applying each stored choice. Unset choices keep their marker block.
#[must_use]
pub fn render_conflict_choices(
    text: &str,
    choices: &[Option<ConflictRegionChoice>],
) -> ConflictRender {
    let regions = conflict_regions(text);
    let mut out = String::with_capacity(text.len());
    let mut starts = Vec::with_capacity(regions.len());
    let mut added = Vec::new();
    let mut cursor = 0;
    for (index, region) in regions.iter().enumerate() {
        out.push_str(&text[cursor..region.start]);
        starts.push(out.len());
        match choices.get(index).copied().flatten() {
            Some(choice) => {
                let body = combine_conflict_sides(&region.local, &region.pull, choice);
                let body = finish_replaced_block(&body, text[..region.end].ends_with('\n'));
                let start = out.len();
                out.push_str(&body);
                if out.len() > start {
                    added.push((start, out.len()));
                }
            }
            None => out.push_str(&text[region.start..region.end]),
        }
        cursor = region.end;
    }
    out.push_str(&text[cursor..]);
    ConflictRender {
        text: out,
        starts,
        added,
    }
}

/// Whole-file choice when the Result text has no marker blocks.
#[must_use]
pub fn combine_conflict_sides(local: &str, pull: &str, choice: ConflictRegionChoice) -> String {
    match choice {
        ConflictRegionChoice::Local => local.to_string(),
        ConflictRegionChoice::Pull => pull.to_string(),
        ConflictRegionChoice::Both => {
            if local.is_empty() {
                pull.to_string()
            } else if pull.is_empty() || local.ends_with('\n') {
                format!("{local}{pull}")
            } else {
                format!("{local}\n{pull}")
            }
        }
    }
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

/// Short ids of HEAD and `MERGE_HEAD` while a merge is in progress.
/// `None` when either parent is missing.
pub fn merge_parent_ids(path: &Path) -> Result<Option<(String, String)>, git2::Error> {
    let repo = open_repository(path)?;
    let Some(pull) = merge_head_oid(&repo)? else {
        return Ok(None);
    };
    let head = match repo.head() {
        Ok(head) => head.target(),
        Err(err) if is_unborn_or_missing_head(&err) => None,
        Err(err) => return Err(err),
    };
    let Some(head) = head else {
        return Ok(None);
    };
    Ok(Some((short_oid(head), short_oid(pull))))
}

fn short_oid(oid: git2::Oid) -> String {
    oid.to_string().chars().take(7).collect()
}

pub(crate) fn merge_head_oid(repo: &git2::Repository) -> Result<Option<git2::Oid>, git2::Error> {
    match repo.find_reference("MERGE_HEAD") {
        Ok(reference) => Ok(reference.target()),
        Err(err) if is_unborn_or_missing_head(&err) => Ok(None),
        Err(err) if err.code() == git2::ErrorCode::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

struct LineSpan<'a> {
    start: usize,
    end: usize,
    body: &'a str,
}

fn line_spans(text: &str) -> Vec<LineSpan<'_>> {
    let mut lines = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let rest = &text[start..];
        let (body_len, end) = match rest.find('\n') {
            Some(at) => (at, start + at + 1),
            None => (rest.len(), text.len()),
        };
        let body = &text[start..start + body_len];
        let body = body.strip_suffix('\r').unwrap_or(body);
        lines.push(LineSpan { start, end, body });
        if end == start {
            break;
        }
        start = end;
    }
    lines
}

fn is_conflict_start(line: &str) -> bool {
    line.starts_with("<<<<<<<")
}

fn is_conflict_base(line: &str) -> bool {
    line.starts_with("|||||||")
}

fn is_conflict_mid(line: &str) -> bool {
    line.starts_with("=======")
}

fn is_conflict_end(line: &str) -> bool {
    line.starts_with(">>>>>>>")
}

fn finish_replaced_block(body: &str, block_ended_with_newline: bool) -> String {
    if block_ended_with_newline && !body.is_empty() && !body.ends_with('\n') {
        format!("{body}\n")
    } else {
        body.to_string()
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
