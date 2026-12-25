//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Untracked,
    Added,
    Modified,
    /// `INDEX_RENAMED` or `WT_RENAMED`. Not an add paired with a delete.
    Renamed,
    Deleted,
    Conflicted,
}

/// Unstaged (index vs worktree) or staged (HEAD vs index) A/B.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatusSide {
    Unstaged,
    Staged,
}

/// Sidebar landing after a successful repository open. Not a Conflicts mode.
/// `GitHub` (the old home) is never the open default. Inner Files | GitHub |
/// History tabs are `open_repo_tab` (Files).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarMode {
    GitHub,
    Changes,
    History,
}

/// Open lands on Changes so the Files | GitHub | History row can show Files.
/// Never History (no auto-jump) and never `GitHub`.
#[must_use]
pub fn default_sidebar_mode(_has_conflicts: bool, _has_changes: bool) -> SidebarMode {
    SidebarMode::Changes
}

/// One worktree path as shown in Changes. `path` is relative to the worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusEntry {
    pub path: String,
    pub staged: Option<StatusKind>,
    pub unstaged: Option<StatusKind>,
    /// Previous path when this row is [`StatusKind::Renamed`].
    pub renamed_from: Option<String>,
}

/// Time and size of one worktree file. The status worker fills these.
/// [`WorktreeStatus`] equality ignores them, so the Changes list stays put.
/// The fingerprint includes them, so a later edit refreshes the open diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiskStamp {
    pub(crate) path: String,
    pub(crate) mtime_hi: u64,
    pub(crate) mtime_lo: u64,
    pub(crate) size: u64,
}

/// Working-tree status for Changes mode. No remotes.
#[derive(Debug, Clone)]
pub struct WorktreeStatus {
    pub entries: Vec<StatusEntry>,
    pub branch: Option<String>,
    pub detached: bool,
    pub unborn: bool,
    /// Modified, added, and untracked rows. Empty until the status worker stamps them.
    pub(crate) disk_stamps: Vec<DiskStamp>,
}

impl PartialEq for WorktreeStatus {
    fn eq(&self, other: &Self) -> bool {
        self.entries == other.entries
            && self.branch == other.branch
            && self.detached == other.detached
            && self.unborn == other.unborn
    }
}

impl Eq for WorktreeStatus {}

impl WorktreeStatus {
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.entries.is_empty()
    }

    #[must_use]
    pub fn has_conflicts(&self) -> bool {
        self.entries.iter().any(|entry| {
            entry.staged == Some(StatusKind::Conflicted)
                || entry.unstaged == Some(StatusKind::Conflicted)
        })
    }

    #[must_use]
    pub fn staged_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.staged.is_some())
            .count()
    }

    #[must_use]
    pub fn default_sidebar_mode(&self) -> SidebarMode {
        default_sidebar_mode(self.has_conflicts(), !self.is_clean())
    }
}

/// Open `path` and list staged / unstaged / untracked paths. Ignored paths
/// are not changes and are not collected here, except `.git-mgr/data`.
/// An untracked, app-generated data README is excluded from the result.
/// Files dimming uses [`crate::worktree::ignore::IgnoreSet`]. `.git-mgr/`
/// outside `data/` (app cache; lockstep with `src/worktree/mgr.rs`) is
/// omitted. Does not fetch.
pub fn load_status(path: &Path) -> Result<WorktreeStatus, git2::Error> {
    worktree_status(&open_repository(path)?)
}

/// HEAD commit author time as Unix seconds. Unborn or missing HEAD: `None`.
/// Does not fetch.
#[must_use]
pub fn head_commit_unix(path: &Path) -> Option<i64> {
    let repo = open_repository(path).ok()?;
    let commit = repo.head().ok()?.peel_to_commit().ok()?;
    Some(commit.time().seconds())
}

pub(crate) fn worktree_status(repo: &git2::Repository) -> Result<WorktreeStatus, git2::Error> {
    let unborn = match repo.head() {
        Ok(_) => false,
        Err(err) if is_unborn_or_missing_head(&err) => true,
        Err(err) => return Err(err),
    };
    let detached = if unborn { false } else { repo.head_detached()? };
    let branch = if unborn || detached {
        None
    } else {
        repo.head()?.shorthand().map(str::to_owned)
    };
    let mut opts = git2::StatusOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_unmodified(false)
        .exclude_submodules(true)
        // A staged rename is one row. Worktree renames stay a delete plus an
        // untracked file so stage and discard still see both paths.
        .renames_head_to_index(true);
    let statuses = repo.statuses(Some(&mut opts))?;
    let mut entries = Vec::new();
    for entry in statuses.iter() {
        let Some(path) = entry.path() else {
            continue;
        };
        if entry.status() == git2::Status::WT_NEW && generated_readme(repo, path) {
            continue;
        }
        if hidden_app_path(repo, path) && !entry.status().contains(git2::Status::CONFLICTED) {
            continue;
        }
        if entry.status().contains(git2::Status::IGNORED) {
            continue;
        }
        let (staged, unstaged) = status_kinds(entry.status());
        if staged.is_none() && unstaged.is_none() {
            continue;
        }
        let renamed = staged == Some(StatusKind::Renamed) || unstaged == Some(StatusKind::Renamed);
        let (row_path, renamed_from) = if renamed {
            rename_pair(&entry).map_or((path.to_string(), None), |(old, new)| (new, Some(old)))
        } else {
            (path.to_string(), None)
        };
        if hidden_app_path(repo, &row_path) && !entry.status().contains(git2::Status::CONFLICTED) {
            continue;
        }
        entries.push(StatusEntry {
            path: row_path,
            staged,
            unstaged,
            renamed_from,
        });
    }
    push_ignored_mgr_data(repo, &mut entries)?;
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(WorktreeStatus {
        entries,
        branch,
        detached,
        unborn,
        disk_stamps: Vec::new(),
    })
}

/// True when `.git-mgr` has a change that is not committed. Pull uses this
/// only while a merge is open, so a staged resolution keeps MERGE_HEAD.
/// Normal status lists `.git-mgr/data` and hides the rest of `.git-mgr`.
/// Untracked app cache files (`github/`, `worklist/`, `library.json`) do not
/// count; untracked files under `data/` do.
pub(crate) fn has_uncommitted_mgr_change(repo: &git2::Repository) -> Result<bool, git2::Error> {
    let mut opts = git2::StatusOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_unmodified(false)
        .exclude_submodules(true);
    let statuses = repo.statuses(Some(&mut opts))?;
    let tracked_change = git2::Status::INDEX_NEW
        | git2::Status::INDEX_MODIFIED
        | git2::Status::INDEX_DELETED
        | git2::Status::INDEX_RENAMED
        | git2::Status::INDEX_TYPECHANGE
        | git2::Status::WT_MODIFIED
        | git2::Status::WT_DELETED
        | git2::Status::WT_RENAMED
        | git2::Status::WT_TYPECHANGE
        | git2::Status::CONFLICTED;
    Ok(statuses.iter().any(|entry| {
        let Some(path) = entry.path() else {
            return false;
        };
        if !skip_app_metadata_path(path) || entry.status().contains(git2::Status::IGNORED) {
            return false;
        }
        entry.status().intersects(tracked_change)
            || (entry.status().contains(git2::Status::WT_NEW)
                && crate::worktree::mgr_track::admits(repo.workdir(), path))
    }))
}

/// `.git-mgr` at the worktree root. Keep the name equal to
/// [`crate::worktree::mgr::GIT_MGR_DIR`].
/// Conflicted paths are still listed so a merge cannot hide them.
fn skip_app_metadata_path(path: &str) -> bool {
    path == ".git-mgr" || path.starts_with(".git-mgr/")
}

/// `.git-mgr` stays out of status unless tracking is on and the path is
/// `data/**`, `keep/**`, `resource/**`, or `README.md`.
fn hidden_app_path(repo: &git2::Repository, path: &str) -> bool {
    skip_app_metadata_path(path) && !crate::worktree::mgr_track::admits(repo.workdir(), path)
}

const MGR_DATA_PREFIX: &str = ".git-mgr/data/";

fn generated_readme(repo: &git2::Repository, path: &str) -> bool {
    if path != ".git-mgr/data/README.md" {
        return false;
    }
    let Some(workdir) = repo.workdir() else {
        return false;
    };
    let readme = workdir.join(path);
    if !std::fs::symlink_metadata(&readme).is_ok_and(|meta| meta.file_type().is_file()) {
        return false;
    }
    let Ok(file) = std::fs::File::open(readme) else {
        return false;
    };
    let mut bytes = Vec::new();
    file.take(4096).read_to_end(&mut bytes).is_ok()
        && crate::worktree::data::repo_icon_readme_app_managed(&String::from_utf8_lossy(&bytes))
}

/// An untracked data file that a
/// user `.gitignore` or `info/exclude` rule covers is still listed as
/// untracked, so it can be staged, except the generated README.
fn push_ignored_mgr_data(
    repo: &git2::Repository,
    entries: &mut Vec<StatusEntry>,
) -> Result<(), git2::Error> {
    let Some(workdir) = repo.workdir() else {
        return Ok(());
    };
    if !crate::worktree::mgr_track::enabled(workdir) {
        return Ok(());
    }
    if !workdir.join(MGR_DATA_PREFIX).is_dir() {
        return Ok(());
    }
    let mut opts = git2::StatusOptions::new();
    opts.pathspec(MGR_DATA_PREFIX)
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(true)
        .recurse_ignored_dirs(true)
        .include_unmodified(false)
        .exclude_submodules(true);
    for entry in repo.statuses(Some(&mut opts))?.iter() {
        let Some(path) = entry.path() else {
            continue;
        };
        if !entry.status().contains(git2::Status::IGNORED)
            || !path.starts_with(MGR_DATA_PREFIX)
            || path.ends_with('/')
            || generated_readme(repo, path)
            || entries.iter().any(|row| row.path == path)
        {
            continue;
        }
        entries.push(StatusEntry {
            path: path.to_string(),
            staged: None,
            unstaged: Some(StatusKind::Untracked),
            renamed_from: None,
        });
    }
    Ok(())
}

/// Pull's clean check. A `.git-mgr/data` row never blocks: unstaged data
/// stays put (BUG-20) and staged data is set aside around the merge
/// ([`super::StagedSet`], L54). Any other row blocks.
pub(crate) fn blocks_pull(entry: &StatusEntry) -> bool {
    !entry.path.starts_with(MGR_DATA_PREFIX)
}

/// An image under `.git-mgr/data` (clone doc L44). Merges treat it as
/// binary: no conflict markers, keep mine or take theirs.
pub(crate) fn mgr_data_image(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.starts_with(MGR_DATA_PREFIX)
        && [".svg", ".png", ".jpg", ".jpeg", ".gif", ".webp", ".ico"]
            .iter()
            .any(|ext| lower.ends_with(ext))
}

/// After a merge stops on conflicts, put "mine" back into each conflicted
/// `.git-mgr/data` image so the file never holds conflict markers. The
/// conflict stays in the index for the resolver.
pub(crate) fn keep_ours_for_mgr_images(
    repo: &git2::Repository,
    index: &git2::Index,
) -> Result<(), git2::Error> {
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    for conflict in index.conflicts()? {
        let conflict = conflict?;
        let Some(ours) = conflict.our.as_ref() else {
            continue;
        };
        let Ok(rel) = std::str::from_utf8(&ours.path) else {
            continue;
        };
        if !mgr_data_image(rel) {
            continue;
        }
        let blob = repo.find_blob(ours.id)?;
        std::fs::write(workdir.join(rel), blob.content())
            .map_err(|err| git2::Error::from_str(&err.to_string()))?;
    }
    Ok(())
}

fn status_kinds(status: git2::Status) -> (Option<StatusKind>, Option<StatusKind>) {
    let conflicted = status.contains(git2::Status::CONFLICTED);
    let staged = if conflicted {
        Some(StatusKind::Conflicted)
    } else if status.contains(git2::Status::INDEX_RENAMED) {
        Some(StatusKind::Renamed)
    } else if status.contains(git2::Status::INDEX_NEW) {
        Some(StatusKind::Added)
    } else if status.contains(git2::Status::INDEX_DELETED) {
        Some(StatusKind::Deleted)
    } else if status.intersects(git2::Status::INDEX_MODIFIED | git2::Status::INDEX_TYPECHANGE) {
        Some(StatusKind::Modified)
    } else {
        None
    };
    let unstaged = if conflicted {
        Some(StatusKind::Conflicted)
    } else if status.contains(git2::Status::WT_RENAMED) {
        Some(StatusKind::Renamed)
    } else if status.contains(git2::Status::WT_NEW) {
        Some(StatusKind::Untracked)
    } else if status.contains(git2::Status::WT_DELETED) {
        Some(StatusKind::Deleted)
    } else if status.intersects(git2::Status::WT_MODIFIED | git2::Status::WT_TYPECHANGE) {
        Some(StatusKind::Modified)
    } else {
        None
    };
    (staged, unstaged)
}

/// Old path and new path for a rename delta. `None` when libgit2 did not pair them.
fn rename_pair(entry: &git2::StatusEntry<'_>) -> Option<(String, String)> {
    let delta = if entry.status().contains(git2::Status::INDEX_RENAMED) {
        entry.head_to_index()
    } else {
        entry.index_to_workdir()
    }?;
    let old = delta.old_file().path()?.to_str()?.to_string();
    let new = delta.new_file().path()?.to_str()?.to_string();
    (old != new && !old.is_empty() && !new.is_empty()).then_some((old, new))
}

/// The other path of a staged rename, when `rel` is the new path or the old one.
fn staged_rename_partner(
    repo: &git2::Repository,
    rel: &Path,
) -> Result<Option<PathBuf>, git2::Error> {
    let rel_str = rel.to_string_lossy();
    let status = worktree_status(repo)?;
    Ok(status.entries.into_iter().find_map(|entry| {
        if entry.staged != Some(StatusKind::Renamed) {
            return None;
        }
        let from = entry.renamed_from?;
        if entry.path == rel_str {
            Some(PathBuf::from(from))
        } else if from == rel_str {
            Some(PathBuf::from(entry.path))
        } else {
            None
        }
    }))
}

/// Before/after text for one unstaged or staged path. Conflicted paths
/// error (the GitHub tab preview owns those). Worktree and index bytes are
/// data; no filters.
pub fn load_worktree_sides(
    path: &Path,
    file: &Path,
    side: StatusSide,
) -> Result<FileSides, git2::Error> {
    let repo = open_repository(path)?;
    let rel = worktree_rel(&repo, file)?;
    let index = repo.index()?;
    if index.has_conflicts() && index.conflict_get(&rel).is_ok() {
        return Err(git2::Error::from_str("path is conflicted"));
    }
    let (old_bin, old_text, new_bin, new_text) = match side {
        StatusSide::Unstaged => {
            let (old_bin, old_text) = match index.get_path(&rel, 0) {
                Some(entry) => blob_from_index(&repo, Some(&entry))?,
                None => head_text(&repo, &rel)?,
            };
            let workdir = repo
                .workdir()
                .ok_or_else(|| git2::Error::from_str("bare repository"))?;
            let (new_bin, new_text) = worktree_text(workdir, &rel)?;
            (old_bin, old_text, new_bin, new_text)
        }
        StatusSide::Staged => {
            let (old_bin, old_text) = head_text(&repo, &rel)?;
            let (new_bin, new_text) = index_text(&repo, &index, &rel)?;
            (old_bin, old_text, new_bin, new_text)
        }
    };
    Ok(FileSides {
        path: rel.to_string_lossy().into_owned(),
        old_text,
        new_text,
        binary: old_bin || new_bin,
    })
}

/// Stage one worktree path (whole file). Worktree bytes are data; no filters.
pub fn stage_path(repo_path: &Path, file: &Path) -> Result<(), git2::Error> {
    super::with_worktree_operation(repo_path, "stage", || stage_path_locked(repo_path, file))
}

fn stage_path_locked(repo_path: &Path, file: &Path) -> Result<(), git2::Error> {
    let repo = open_repository(repo_path)?;
    let rel = worktree_rel(&repo, file)?;
    if !crate::worktree::mgr_track::admits(repo.workdir(), &rel.to_string_lossy()) {
        return Err(git2::Error::from_str(
            "That path stays out of Git until tracking is on.",
        ));
    }
    let mut index = repo.index()?;
    stage_rel(&repo, &mut index, &rel)?;
    index.write()?;
    Ok(())
}

/// Stage every unstaged path (whole files). Conflicted paths are skipped.
/// Worktree bytes are data; no filters. One index write.
pub fn stage_unstaged(repo_path: &Path) -> Result<usize, git2::Error> {
    super::with_worktree_operation(repo_path, "stage", || stage_unstaged_locked(repo_path))
}

fn stage_unstaged_locked(repo_path: &Path) -> Result<usize, git2::Error> {
    let status = load_status(repo_path)?;
    let repo = open_repository(repo_path)?;
    let mut index = repo.index()?;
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
        let rel = worktree_rel(&repo, Path::new(&entry.path))?;
        stage_rel(&repo, &mut index, &rel)?;
        n += 1;
    }
    if n > 0 {
        index.write()?;
    }
    Ok(n)
}

fn stage_rel(
    repo: &git2::Repository,
    index: &mut git2::Index,
    rel: &Path,
) -> Result<(), git2::Error> {
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let abs = workdir.join(rel);
    if abs.is_dir() {
        return Err(git2::Error::from_str("path is a directory"));
    }
    if abs.is_file() {
        let bytes = std::fs::read(&abs).map_err(|err| git2::Error::from_str(&err.to_string()))?;
        let meta =
            std::fs::metadata(&abs).map_err(|err| git2::Error::from_str(&err.to_string()))?;
        let entry = buffer_index_entry(rel, blob_mode(&meta))?;
        index.add_frombuffer(&entry, &bytes)?;
    } else {
        index.remove_path(rel)?;
    }
    Ok(())
}

/// Unstage one path (mixed reset to HEAD, or drop a newly staged path).
pub fn unstage_path(repo_path: &Path, file: &Path) -> Result<(), git2::Error> {
    super::with_worktree_operation(repo_path, "unstage", || {
        unstage_path_locked(repo_path, file)
    })
}

fn unstage_path_locked(repo_path: &Path, file: &Path) -> Result<(), git2::Error> {
    let repo = open_repository(repo_path)?;
    let rel = worktree_rel(&repo, file)?;
    let partner = staged_rename_partner(&repo, &rel)?;
    match repo.head() {
        Ok(head) => {
            let object = head.peel(git2::ObjectType::Commit)?;
            let mut paths = vec![rel];
            if let Some(partner) = partner {
                paths.push(partner);
            }
            repo.reset_default(Some(&object), paths.iter().map(PathBuf::as_path))?;
        }
        Err(err) if is_unborn_or_missing_head(&err) => {
            let mut index = repo.index()?;
            let _ = index.remove_path(&rel);
            index.write()?;
        }
        Err(err) => return Err(err),
    }
    Ok(())
}

/// Unstage every staged path. Conflicted paths are skipped. One index write.
pub fn unstage_staged(repo_path: &Path) -> Result<usize, git2::Error> {
    super::with_worktree_operation(repo_path, "unstage", || unstage_staged_locked(repo_path))
}

fn unstage_staged_locked(repo_path: &Path) -> Result<usize, git2::Error> {
    let status = load_status(repo_path)?;
    let mut rels = Vec::new();
    for entry in &status.entries {
        if entry.staged == Some(StatusKind::Conflicted)
            || entry.unstaged == Some(StatusKind::Conflicted)
        {
            continue;
        }
        if entry.staged.is_none() {
            continue;
        }
        if entry.staged == Some(StatusKind::Renamed) {
            if let Some(from) = &entry.renamed_from {
                rels.push(PathBuf::from(from));
            }
        }
        rels.push(PathBuf::from(&entry.path));
    }
    rels.sort();
    rels.dedup();
    if rels.is_empty() {
        return Ok(0);
    }
    let n = rels.len();
    let repo = open_repository(repo_path)?;
    match repo.head() {
        Ok(head) => {
            let object = head.peel(git2::ObjectType::Commit)?;
            repo.reset_default(Some(&object), rels.iter().map(PathBuf::as_path))?;
        }
        Err(err) if is_unborn_or_missing_head(&err) => {
            let mut index = repo.index()?;
            for rel in &rels {
                let _ = index.remove_path(rel);
            }
            index.write()?;
        }
        Err(err) => return Err(err),
    }
    Ok(n)
}

/// Shown when the index lock is held. Nothing was written.
pub const TRACKING_SYNC_LOCKED: &str = "Another Git process is using this repository. Try again.";

/// Shown when Undo sees a different index than Apply wrote.
pub const TRACKING_SYNC_SINCE_APPLY: &str = "The index changed after Apply. Nothing was written.";

/// Shown when Undo is aimed at another repository than Apply. Nothing was written.
pub const TRACKING_SYNC_DIFFERENT_REPO: &str =
    "Undo applies to a different repository. Nothing was written.";

/// Shown when Apply is asked to change `.git-mgr`. Nothing was written.
pub const TRACKING_SYNC_APP_DIR: &str = "Sync tracking does not change .git-mgr.";

/// Why a tracking-sync index write did not happen.
#[derive(Debug)]
pub enum TrackingSyncError {
    /// `index.lock` is present, or libgit2 reports the index locked.
    Locked,
    /// The index changed after the compare. The caller compares again.
    Stale,
    /// The index changed after Apply. Undo did not write.
    SinceApply,
    /// Undo was saved for another repository. Nothing was written.
    DifferentRepo,
    /// A path is `.git-mgr` or a file inside it.
    AppDir,
    /// Any other git2 failure. The index file was not written.
    Git(git2::Error),
}

impl std::fmt::Display for TrackingSyncError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Locked => formatter.write_str(TRACKING_SYNC_LOCKED),
            Self::Stale => formatter.write_str("The index changed. Compare again."),
            Self::SinceApply => formatter.write_str(TRACKING_SYNC_SINCE_APPLY),
            Self::DifferentRepo => formatter.write_str(TRACKING_SYNC_DIFFERENT_REPO),
            Self::AppDir => formatter.write_str(TRACKING_SYNC_APP_DIR),
            Self::Git(err) => write!(formatter, "{err}"),
        }
    }
}

impl std::error::Error for TrackingSyncError {}

fn with_tracking_operation<T>(
    repo: &git2::Repository,
    action: &str,
    operation: impl FnOnce() -> Result<T, TrackingSyncError>,
) -> Result<T, TrackingSyncError> {
    let path = repo.workdir().unwrap_or_else(|| repo.path());
    let guard = crate::git::WorktreeOperationGuard::acquire(path, action)
        .map_err(TrackingSyncError::Git)?;
    let result = operation();
    if let Some(guard) = guard {
        if let Err(error) = guard.verify(&format!(
            "{action} may have changed the repository; inspect it before retrying"
        )) {
            return Err(TrackingSyncError::Git(match result {
                Ok(_) => error,
                Err(operation_error) => {
                    git2::Error::from_str(&format!("{operation_error}; {error}"))
                }
            }));
        }
    }
    result
}

/// Trailing index checksum, or a hash of the whole file when that checksum is zero.
///
/// `trailer_len` is 20 or 32. A zero trailer is what `index.skipHash` writes, so
/// `content` is then the FNV-1a hash of every byte. A missing index is the zero stamp.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IndexStamp {
    trailer: [u8; 32],
    trailer_len: u8,
    content: u64,
}

/// One index row saved so Undo can put it back.
#[derive(Clone, Debug)]
pub struct SavedIndexEntry {
    ctime: git2::IndexTime,
    mtime: git2::IndexTime,
    dev: u32,
    ino: u32,
    mode: u32,
    uid: u32,
    gid: u32,
    file_size: u32,
    id: git2::Oid,
    flags: u16,
    flags_extended: u16,
    path: Vec<u8>,
}

/// Index rows removed by apply, and paths apply staged.
///
/// `stamp` is taken from the bytes Apply wrote. `repo` is that repository's git directory.
#[derive(Clone, Debug, Default)]
pub struct TrackingUndo {
    removed: Vec<SavedIndexEntry>,
    added: Vec<String>,
    stamp: IndexStamp,
    repo: PathBuf,
}

/// What one apply wrote. `undo` restores that index.
#[derive(Clone, Debug)]
pub struct SyncOutcome {
    pub untracked: usize,
    pub added: usize,
    pub undo: TrackingUndo,
}

/// Read the index file's stamp. A missing index is a zero stamp.
#[must_use]
pub fn index_stamp(repo: &git2::Repository) -> IndexStamp {
    let path = repo.path().join("index");
    let Ok(bytes) = std::fs::read(&path) else {
        return IndexStamp::default();
    };
    stamp_of(&bytes, checksum_len(repo))
}

fn checksum_len(repo: &git2::Repository) -> usize {
    if object_format_sha256(repo) {
        32
    } else {
        20
    }
}

fn object_format_sha256(repo: &git2::Repository) -> bool {
    if let Ok(config) = repo.config() {
        if let Ok(value) = config.get_string("extensions.objectFormat") {
            return value.eq_ignore_ascii_case("sha256");
        }
    }
    let path = repo.commondir().join("config");
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    text.lines().any(|line| {
        let line = line.trim();
        if line.starts_with('#') || line.starts_with(';') {
            return false;
        }
        let Some((key, value)) = line.split_once('=') else {
            return false;
        };
        key.trim().eq_ignore_ascii_case("objectformat")
            && value.trim().eq_ignore_ascii_case("sha256")
    })
}

fn stamp_of(bytes: &[u8], hash_len: usize) -> IndexStamp {
    let hash_len = if hash_len == 32 { 32 } else { 20 };
    if bytes.len() >= hash_len {
        let trailer = &bytes[bytes.len() - hash_len..];
        if trailer.iter().any(|byte| *byte != 0) {
            let mut raw = [0u8; 32];
            raw[..hash_len].copy_from_slice(trailer);
            return IndexStamp {
                trailer: raw,
                trailer_len: hash_len as u8,
                content: 0,
            };
        }
    }
    IndexStamp {
        trailer: [0u8; 32],
        trailer_len: hash_len as u8,
        content: fnv1a64(bytes),
    }
}

fn repo_mark(repo: &git2::Repository) -> PathBuf {
    let path = repo.path();
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Stop tracking `untrack` and stage `add`, in one index write.
///
/// Untrack is `remove_path` (the worktree file stays). Add goes through
/// [`stage_rel`]. The write takes `index.lock` before it reads the index.
/// A lock, or a failure before the write, leaves the index file unchanged.
/// A `.git-mgr` path refuses the whole request before that write.
///
/// Product code passes a saved stamp through [`apply_tracking_sync_checked`].
#[cfg(test)]
pub fn apply_tracking_sync(
    repo: &git2::Repository,
    untrack: &[PathBuf],
    add: &[PathBuf],
) -> Result<SyncOutcome, TrackingSyncError> {
    apply_tracking_sync_locked(repo, None, untrack, add)
}

/// Apply only when `stamp` still matches the index file.
///
/// The stamp is checked once here, then again after `index.lock` is held.
/// A mismatch returns [`TrackingSyncError::Stale`] and writes nothing.
pub fn apply_tracking_sync_checked(
    repo: &git2::Repository,
    stamp: IndexStamp,
    untrack: &[PathBuf],
    add: &[PathBuf],
) -> Result<SyncOutcome, TrackingSyncError> {
    with_tracking_operation(repo, "apply tracking sync", || {
        if index_stamp(repo) != stamp {
            return Err(TrackingSyncError::Stale);
        }
        apply_tracking_sync_locked(repo, Some(stamp), untrack, add)
    })
}

fn apply_tracking_sync_locked(
    repo: &git2::Repository,
    expected: Option<IndexStamp>,
    untrack: &[PathBuf],
    add: &[PathBuf],
) -> Result<SyncOutcome, TrackingSyncError> {
    for rel in untrack.iter().chain(add.iter()) {
        screen_rel(rel)?;
    }
    let lock = IndexLock::acquire(repo)?;
    if let Some(stamp) = expected {
        if index_stamp(repo) != stamp {
            return Err(TrackingSyncError::Stale);
        }
    }
    let original = std::fs::read(repo.path().join("index")).unwrap_or_default();
    let mut index = repo.index().map_err(classify_tracking)?;
    index.read(true).map_err(classify_tracking)?;
    let mut removed = Vec::new();
    let mut untracked = 0usize;
    let mut touched = Vec::new();
    for rel in untrack {
        let rel = reject_escaping(rel)?;
        let rows = snapshot_stages(&index, rel);
        if rows.is_empty() {
            continue;
        }
        index.remove_path(rel).map_err(classify_tracking)?;
        removed.extend(rows);
        untracked += 1;
        remember_path(&mut touched, rel);
    }
    let mut added = Vec::new();
    for rel in add {
        let rel = reject_escaping(rel)?;
        stage_rel(repo, &mut index, rel).map_err(classify_tracking)?;
        let text = rel
            .to_str()
            .ok_or_else(|| TrackingSyncError::Git(git2::Error::from_str("path is not UTF-8")))?
            .replace('\\', "/");
        added.push(text);
        remember_path(&mut touched, rel);
    }
    let mut outcome = SyncOutcome {
        untracked,
        added: added.len(),
        undo: TrackingUndo {
            removed,
            added,
            stamp: IndexStamp::default(),
            repo: PathBuf::new(),
        },
    };
    if outcome.untracked == 0 && outcome.added == 0 {
        return Ok(outcome);
    }
    if let Some(stamp) = expected {
        if index_stamp(repo) != stamp {
            return Err(TrackingSyncError::Stale);
        }
    }
    let bytes = mutated_index_bytes(&index, &original, &touched, checksum_len(repo))?;
    let stamp = stamp_of(&bytes, checksum_len(repo));
    lock.publish(&bytes)?;
    outcome.undo.stamp = stamp;
    outcome.undo.repo = repo_mark(repo);
    Ok(outcome)
}

/// Put the index back to the rows [`apply_tracking_sync_checked`] saved.
///
/// Added paths are removed. Saved rows are `index.add` with their oids and
/// modes. Undo creates `index.lock` exclusively, checks the stamp again, writes
/// those bytes to the lock, and renames it over the index. An existing lock
/// aborts and writes nothing. A different index than Apply stamped returns
/// [`TrackingSyncError::SinceApply`]. Another repository returns
/// [`TrackingSyncError::DifferentRepo`].
pub fn undo_tracking_sync(
    repo: &git2::Repository,
    undo: &TrackingUndo,
) -> Result<(), TrackingSyncError> {
    with_tracking_operation(repo, "undo tracking sync", || {
        undo_tracking_sync_locked(repo, undo)
    })
}

fn undo_tracking_sync_locked(
    repo: &git2::Repository,
    undo: &TrackingUndo,
) -> Result<(), TrackingSyncError> {
    if undo.removed.is_empty() && undo.added.is_empty() {
        return Ok(());
    }
    if repo_mark(repo) != undo.repo {
        return Err(TrackingSyncError::DifferentRepo);
    }
    let lock = IndexLock::acquire(repo)?;
    if index_stamp(repo) != undo.stamp {
        return Err(TrackingSyncError::SinceApply);
    }
    let original = std::fs::read(repo.path().join("index")).unwrap_or_default();
    let mut index = repo.index().map_err(classify_tracking)?;
    index.read(true).map_err(classify_tracking)?;
    let mut touched = Vec::new();
    for rel in &undo.added {
        let path = Path::new(rel);
        reject_escaping(path)?;
        match index.remove_path(path) {
            Ok(()) => {}
            Err(err) if err.code() == git2::ErrorCode::NotFound => {}
            Err(err) => return Err(classify_tracking(err)),
        }
        remember_path(&mut touched, path);
    }
    for row in &undo.removed {
        index.add(&row.to_entry()).map_err(classify_tracking)?;
        remember_path(&mut touched, &path_from_bytes(&row.path));
    }
    if index_stamp(repo) != undo.stamp {
        return Err(TrackingSyncError::SinceApply);
    }
    let bytes = mutated_index_bytes(&index, &original, &touched, checksum_len(repo))?;
    if index_stamp(repo) != undo.stamp {
        return Err(TrackingSyncError::SinceApply);
    }
    lock.publish(&bytes)
}

/// Exclusive `index.lock`. Drop removes it unless [`IndexLock::publish`] renamed it.
struct IndexLock {
    path: PathBuf,
    file: Option<std::fs::File>,
    armed: bool,
}

impl IndexLock {
    fn acquire(repo: &git2::Repository) -> Result<Self, TrackingSyncError> {
        let path = repo.path().join("index.lock");
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => Ok(Self {
                path,
                file: Some(file),
                armed: true,
            }),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                Err(TrackingSyncError::Locked)
            }
            Err(err) => Err(io_tracking(err)),
        }
    }

    fn publish(mut self, bytes: &[u8]) -> Result<(), TrackingSyncError> {
        let Some(mut file) = self.file.take() else {
            return Err(TrackingSyncError::Git(git2::Error::from_str(
                "index lock is closed",
            )));
        };
        let wrote = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        if let Err(err) = wrote {
            return Err(io_tracking(err));
        }
        let index_path = self.path.with_file_name("index");
        if let Err(err) = rename_index_lock(&self.path, &index_path) {
            return Err(io_tracking(err));
        }
        self.armed = false;
        Ok(())
    }
}

/// Replace the index with the lock file.
///
/// Windows can refuse the rename with a sharing violation while a scanner
/// still has the index open. Those attempts are retried for about 500ms.
fn rename_index_lock(from: &Path, to: &Path) -> std::io::Result<()> {
    let started = Instant::now();
    let mut pause = Duration::from_millis(25);
    loop {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(err)
                if sharing_violation(&err) && started.elapsed() < Duration::from_millis(500) =>
            {
                std::thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_millis(100));
            }
            Err(err) => return Err(err),
        }
    }
}

fn sharing_violation(err: &std::io::Error) -> bool {
    cfg!(windows) && err.raw_os_error() == Some(32)
}

impl Drop for IndexLock {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        self.file.take();
        let _ = std::fs::remove_file(&self.path);
    }
}

fn io_tracking(err: std::io::Error) -> TrackingSyncError {
    TrackingSyncError::Git(git2::Error::from_str(&err.to_string()))
}

fn remember_path(paths: &mut Vec<PathBuf>, rel: &Path) {
    if paths.iter().any(|have| have == rel) {
        return;
    }
    paths.push(rel.to_path_buf());
}

fn path_from_bytes(bytes: &[u8]) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
    }
    #[cfg(not(unix))]
    {
        PathBuf::from(String::from_utf8_lossy(bytes).as_ref())
    }
}

/// Bytes for the mutated index, written into the caller's held `index.lock`.
///
/// libgit2 writes the real index, so TREE, REUC, and NAME stay. UNTR and FSMN
/// are dropped: git invalidates the untracked cache and the fsmonitor bitmap
/// when entries change, and rebuilds both. The split-index `link` record is
/// copied when the entry list could be read. A split index uses a mandatory
/// `link` record that libgit2 will not open, so that file is left unchanged.
fn mutated_index_bytes(
    index: &git2::Index,
    original: &[u8],
    touched: &[PathBuf],
    hash_len: usize,
) -> Result<Vec<u8>, TrackingSyncError> {
    if !original.starts_with(b"DIRC") {
        return snapshot_index_bytes(index);
    }
    let mut preserved = PreservedIndex::load(original)?;
    for rel in touched {
        mirror_stages(index, &mut preserved.index, rel)?;
    }
    let written = preserved.bytes()?;
    let carried = extensions_to_carry(original, hash_len);
    attach_carried(written, &carried, hash_len)
}

fn mirror_stages(
    from: &git2::Index,
    to: &mut git2::Index,
    rel: &Path,
) -> Result<(), TrackingSyncError> {
    match to.remove_path(rel) {
        Ok(()) => {}
        Err(err) if err.code() == git2::ErrorCode::NotFound => {}
        Err(err) => return Err(classify_tracking(err)),
    }
    for stage in 0..4 {
        if let Some(entry) = from.get_path(rel, stage) {
            to.add(&entry).map_err(classify_tracking)?;
        }
    }
    Ok(())
}

struct PreservedIndex {
    _clean: TempIndex,
    index: git2::Index,
}

impl PreservedIndex {
    fn load(original: &[u8]) -> Result<Self, TrackingSyncError> {
        let path = temp_index_path();
        let clean = TempIndex(path.clone());
        std::fs::write(&path, original).map_err(io_tracking)?;
        let index = git2::Index::open(&path).map_err(classify_tracking)?;
        Ok(Self {
            _clean: clean,
            index,
        })
    }

    fn bytes(&mut self) -> Result<Vec<u8>, TrackingSyncError> {
        self.index.write().map_err(classify_tracking)?;
        let Some(path) = self.index.path() else {
            return Err(TrackingSyncError::Git(git2::Error::from_str(
                "index has no path",
            )));
        };
        std::fs::read(path).map_err(io_tracking)
    }
}

fn attach_carried(
    mut bytes: Vec<u8>,
    carried: &[u8],
    hash_len: usize,
) -> Result<Vec<u8>, TrackingSyncError> {
    if carried.is_empty() || hash_len != 20 || bytes.len() < 20 {
        return Ok(bytes);
    }
    let at = bytes.len() - 20;
    bytes.splice(at..at, carried.iter().copied());
    let digest = sha1(&bytes[..bytes.len() - 20]);
    let end = bytes.len();
    bytes[end - 20..].copy_from_slice(&digest);
    Ok(bytes)
}

/// Optional extensions libgit2 does not write back.
///
/// TREE, REUC, and NAME are rewritten by libgit2. EOIE and IEOT store offsets
/// into the old entry list, so they are not copied. UNTR and FSMN are not
/// copied, because both are stale once entries change. `link` is copied when
/// the entry list could be read; libgit2 rejects that mandatory record up front.
fn extensions_to_carry(bytes: &[u8], hash_len: usize) -> Vec<u8> {
    let Some(start) = entry_section_end(bytes, hash_len) else {
        return Vec::new();
    };
    if hash_len == 0 || bytes.len() < hash_len || start > bytes.len() - hash_len {
        return Vec::new();
    }
    let end = bytes.len() - hash_len;
    let mut pos = start;
    let mut out = Vec::new();
    while pos + 8 <= end {
        let sig = [bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]];
        let size = u32::from_be_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        if pos + 8 + size > end {
            return Vec::new();
        }
        let skip = matches!(
            &sig,
            b"TREE" | b"REUC" | b"NAME" | b"EOIE" | b"IEOT" | b"UNTR" | b"FSMN"
        );
        if !skip {
            out.extend_from_slice(&bytes[pos..pos + 8 + size]);
        }
        pos += 8 + size;
    }
    if pos != end {
        return Vec::new();
    }
    out
}

#[cfg(test)]
fn extension_signatures(bytes: &[u8]) -> Vec<[u8; 4]> {
    let Some(start) = entry_section_end(bytes, 20) else {
        return Vec::new();
    };
    if bytes.len() < 20 || start > bytes.len() - 20 {
        return Vec::new();
    }
    let end = bytes.len() - 20;
    let mut pos = start;
    let mut out = Vec::new();
    while pos + 8 <= end {
        let sig = [bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]];
        let size = u32::from_be_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        if pos + 8 + size > end {
            return Vec::new();
        }
        out.push(sig);
        pos += 8 + size;
    }
    if pos != end {
        return Vec::new();
    }
    out
}

pub(super) fn entry_section_end(bytes: &[u8], hash_len: usize) -> Option<usize> {
    if bytes.len() < 12 + hash_len || &bytes[0..4] != b"DIRC" {
        return None;
    }
    let version = u32::from_be_bytes(bytes[4..8].try_into().ok()?);
    if !(2..=4).contains(&version) {
        return None;
    }
    let count = u32::from_be_bytes(bytes[8..12].try_into().ok()?) as usize;
    let oid_len = if hash_len == 32 { 32 } else { 20 };
    let mut pos = 12usize;
    let mut previous = Vec::new();
    for _ in 0..count {
        pos = next_index_entry(bytes, pos, version, oid_len, &mut previous)?;
    }
    Some(pos)
}

fn next_index_entry(
    bytes: &[u8],
    pos: usize,
    version: u32,
    oid_len: usize,
    previous: &mut Vec<u8>,
) -> Option<usize> {
    if pos + 40 + oid_len + 2 > bytes.len() {
        return None;
    }
    let flags = u16::from_be_bytes([bytes[pos + 40 + oid_len], bytes[pos + 41 + oid_len]]);
    let mut at = pos + 40 + oid_len + 2;
    if version >= 3 && (flags & 0x4000) != 0 {
        if at + 2 > bytes.len() {
            return None;
        }
        at += 2;
    }
    if version >= 4 {
        let (strip, used) = decode_varint(&bytes[at..])?;
        at += used;
        let nul = bytes[at..].iter().position(|byte| *byte == 0)?;
        let suffix = bytes[at..at + nul].to_vec();
        at += nul + 1;
        if strip > previous.len() {
            return None;
        }
        previous.truncate(previous.len() - strip);
        previous.extend_from_slice(&suffix);
        return Some(at);
    }
    let name_len = (flags & 0x0fff) as usize;
    if name_len < 0x0fff {
        if at + name_len >= bytes.len() || bytes[at + name_len] != 0 {
            return None;
        }
        at += name_len + 1;
    } else {
        let nul = bytes[at..].iter().position(|byte| *byte == 0)?;
        at += nul + 1;
    }
    while (at - pos) % 8 != 0 {
        at += 1;
    }
    if at > bytes.len() {
        return None;
    }
    Some(at)
}

fn decode_varint(bytes: &[u8]) -> Option<(usize, usize)> {
    let mut value: usize = 0;
    for (used, byte) in bytes.iter().enumerate() {
        if used == 8 {
            return None;
        }
        value = (value << 7) | usize::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            return Some((value, used + 1));
        }
    }
    None
}

pub(super) fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut words = [0u32; 80];
        for (slot, item) in words.iter_mut().take(16).enumerate() {
            let start = slot * 4;
            *item = u32::from_be_bytes([
                chunk[start],
                chunk[start + 1],
                chunk[start + 2],
                chunk[start + 3],
            ]);
        }
        for slot in 16..80 {
            words[slot] = (words[slot - 3] ^ words[slot - 8] ^ words[slot - 14] ^ words[slot - 16])
                .rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (slot, word) in words.iter().copied().enumerate() {
            let (f, k) = if slot < 20 {
                ((b & c) | ((!b) & d), 0x5A82_7999)
            } else if slot < 40 {
                (b ^ c ^ d, 0x6ED9_EBA1)
            } else if slot < 60 {
                ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC)
            } else {
                (b ^ c ^ d, 0xCA62_C1D6)
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }
    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}

fn temp_index_path() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("git-mgr-{}-{n}.index", std::process::id()))
}

/// Bytes libgit2 would write for `index`, including its trailing checksum.
fn snapshot_index_bytes(index: &git2::Index) -> Result<Vec<u8>, TrackingSyncError> {
    let path = temp_index_path();
    let _clean = TempIndex(path.clone());
    let mut bare = git2::Index::open(&path).map_err(classify_tracking)?;
    let version = index.version();
    if (2..=4).contains(&version) {
        bare.set_version(version).map_err(classify_tracking)?;
    }
    for entry in index.iter() {
        bare.add(&entry).map_err(classify_tracking)?;
    }
    bare.write().map_err(classify_tracking)?;
    std::fs::read(&path).map_err(io_tracking)
}

struct TempIndex(PathBuf);

impl Drop for TempIndex {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let mut lock = self.0.as_os_str().to_os_string();
        lock.push(".lock");
        let _ = std::fs::remove_file(lock);
    }
}

fn classify_tracking(err: git2::Error) -> TrackingSyncError {
    if err.code() == git2::ErrorCode::Locked || err.message().contains("index.lock") {
        TrackingSyncError::Locked
    } else {
        TrackingSyncError::Git(err)
    }
}

fn reject_escaping(path: &Path) -> Result<&Path, TrackingSyncError> {
    if path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err(TrackingSyncError::Git(git2::Error::from_str(
            "path escapes the worktree",
        )));
    }
    Ok(path)
}

/// `.git-mgr` at the worktree root, including paths inside it.
fn is_app_dir(path: &Path) -> bool {
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::Normal(name) => return name == ".git-mgr",
            _ => return false,
        }
    }
    false
}

fn screen_rel(path: &Path) -> Result<&Path, TrackingSyncError> {
    let path = reject_escaping(path)?;
    if is_app_dir(path) {
        return Err(TrackingSyncError::AppDir);
    }
    Ok(path)
}

fn snapshot_stages(index: &git2::Index, rel: &Path) -> Vec<SavedIndexEntry> {
    let mut saved = Vec::new();
    for stage in 0..4 {
        if let Some(entry) = index.get_path(rel, stage) {
            saved.push(SavedIndexEntry::from_entry(&entry));
        }
    }
    saved
}

impl SavedIndexEntry {
    fn from_entry(entry: &git2::IndexEntry) -> Self {
        Self {
            ctime: entry.ctime,
            mtime: entry.mtime,
            dev: entry.dev,
            ino: entry.ino,
            mode: entry.mode,
            uid: entry.uid,
            gid: entry.gid,
            file_size: entry.file_size,
            id: entry.id,
            flags: entry.flags,
            flags_extended: entry.flags_extended,
            path: entry.path.clone(),
        }
    }

    fn to_entry(&self) -> git2::IndexEntry {
        git2::IndexEntry {
            ctime: self.ctime,
            mtime: self.mtime,
            dev: self.dev,
            ino: self.ino,
            mode: self.mode,
            uid: self.uid,
            gid: self.gid,
            file_size: self.file_size,
            id: self.id,
            flags: self.flags,
            flags_extended: self.flags_extended,
            path: self.path.clone(),
        }
    }
}

#[cfg(test)]
mod tracking_apply_tests {
    use super::*;

    fn git_on_path() -> bool {
        std::process::Command::new("git")
            .arg("--version")
            .output()
            .is_ok_and(|out| out.status.success())
    }

    fn need_git(test: &str) -> bool {
        if git_on_path() {
            return true;
        }
        eprintln!("{test}: git is not on PATH; skipping");
        false
    }

    fn git(dir: &std::path::Path, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .expect("spawn git");
        assert!(
            output.status.success(),
            "git {args:?} failed\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    struct Repo {
        dir: tempfile::TempDir,
    }

    impl Repo {
        fn new() -> Self {
            let dir = tempfile::tempdir().expect("repo dir");
            git(dir.path(), &["init", "-q", "-b", "main"]);
            git(dir.path(), &["config", "user.email", "t@t.local"]);
            git(dir.path(), &["config", "user.name", "t"]);
            let hooks = dir.path().join("no-hooks");
            std::fs::create_dir_all(&hooks).expect("hooks");
            git(
                dir.path(),
                &[
                    "config",
                    "core.hooksPath",
                    hooks.to_str().expect("hooks path"),
                ],
            );
            std::fs::write(dir.path().join("keep.txt"), b"one\n").expect("keep");
            git(dir.path(), &["add", "keep.txt"]);
            git(dir.path(), &["commit", "-q", "-m", "init"]);
            Self { dir }
        }

        fn path(&self) -> &std::path::Path {
            self.dir.path()
        }

        fn open(&self) -> git2::Repository {
            git2::Repository::open(self.path()).expect("open")
        }
    }

    #[test]
    fn apply_untrack_keeps_the_file_and_stages_a_deletion() {
        if !need_git("apply_untrack_keeps_the_file_and_stages_a_deletion") {
            return;
        }
        let repo = Repo::new();
        std::fs::write(repo.path().join("keep.txt"), b"changed\n").expect("edit");
        git(repo.path(), &["add", "keep.txt"]);
        let listed = git(repo.path(), &["ls-files", "-s", "keep.txt"]);
        std::fs::write(repo.path().join(".gitignore"), b"keep.txt\n").expect("ignore");
        std::fs::write(repo.path().join("new.txt"), b"new\n").expect("new");
        let git_repo = repo.open();
        let outcome = apply_tracking_sync(
            &git_repo,
            &[PathBuf::from("keep.txt")],
            &[PathBuf::from("new.txt")],
        )
        .expect("apply");
        assert_eq!(outcome.untracked, 1);
        assert_eq!(outcome.added, 1);
        assert_eq!(
            std::fs::read(repo.path().join("keep.txt")).expect("disk"),
            b"changed\n"
        );
        assert_eq!(
            std::fs::read(repo.path().join("new.txt")).expect("new disk"),
            b"new\n"
        );
        let cached = git(repo.path(), &["diff", "--cached", "--name-status"]);
        assert!(cached.contains("D\tkeep.txt"), "{cached}");
        assert!(cached.contains("A\tnew.txt"), "{cached}");
        undo_tracking_sync(&git_repo, &outcome.undo).expect("undo");
        assert_eq!(git(repo.path(), &["ls-files", "-s", "keep.txt"]), listed);
        assert!(
            git(repo.path(), &["ls-files", "--", "new.txt"]).is_empty(),
            "undo left new.txt in the index"
        );
        assert_eq!(
            std::fs::read(repo.path().join("new.txt")).expect("new still on disk"),
            b"new\n"
        );
    }

    #[test]
    fn index_lock_apply_and_undo_write_nothing() {
        if !need_git("index_lock_apply_and_undo_write_nothing") {
            return;
        }
        let repo = Repo::new();
        std::fs::write(repo.path().join("new.txt"), b"new\n").expect("new");
        let git_repo = repo.open();
        let before = git(repo.path(), &["ls-files"]);
        let lock = git_repo.path().join("index.lock");
        std::fs::write(&lock, b"").expect("lock");
        let err = apply_tracking_sync(
            &git_repo,
            &[PathBuf::from("keep.txt")],
            &[PathBuf::from("new.txt")],
        )
        .expect_err("locked apply");
        assert!(matches!(err, TrackingSyncError::Locked), "{err}");
        assert_eq!(err.to_string(), TRACKING_SYNC_LOCKED);
        assert_eq!(git(repo.path(), &["ls-files"]), before);
        assert_eq!(
            std::fs::read(repo.path().join("keep.txt")).expect("keep"),
            b"one\n"
        );
        std::fs::remove_file(&lock).expect("unlock");
        let outcome = apply_tracking_sync(
            &git_repo,
            &[PathBuf::from("keep.txt")],
            &[PathBuf::from("new.txt")],
        )
        .expect("apply");
        std::fs::write(&lock, b"").expect("lock again");
        let undo_err = undo_tracking_sync(&git_repo, &outcome.undo).expect_err("locked undo");
        assert!(matches!(undo_err, TrackingSyncError::Locked));
        std::fs::remove_file(&lock).expect("unlock again");
        let cached = git(repo.path(), &["diff", "--cached", "--name-status"]);
        assert!(cached.contains("D\tkeep.txt"), "{cached}");
        assert!(cached.contains("A\tnew.txt"), "{cached}");
    }

    #[test]
    fn stale_stamp_does_not_write() {
        if !need_git("stale_stamp_does_not_write") {
            return;
        }
        let repo = Repo::new();
        let git_repo = repo.open();
        let stamp = index_stamp(&git_repo);
        std::fs::write(repo.path().join("other.txt"), b"o\n").expect("other");
        git(repo.path(), &["add", "other.txt"]);
        let err = apply_tracking_sync_checked(&git_repo, stamp, &[PathBuf::from("keep.txt")], &[])
            .expect_err("stale");
        assert!(matches!(err, TrackingSyncError::Stale), "{err}");
        assert!(git(repo.path(), &["ls-files"]).contains("keep.txt"));
        assert!(!git(repo.path(), &["diff", "--cached", "--name-status"]).contains('D'));
    }

    #[test]
    fn apply_refuses_git_mgr_and_writes_nothing() {
        if !need_git("apply_refuses_git_mgr_and_writes_nothing") {
            return;
        }
        let repo = Repo::new();
        let mgr = repo.path().join(".git-mgr").join("data");
        std::fs::create_dir_all(&mgr).expect("mgr");
        std::fs::write(mgr.join("icon.svg"), b"<svg/>").expect("icon");
        std::fs::write(repo.path().join("new.txt"), b"new\n").expect("new");
        let git_repo = repo.open();
        let before = git(repo.path(), &["ls-files"]);
        let err = apply_tracking_sync(
            &git_repo,
            &[
                PathBuf::from("keep.txt"),
                PathBuf::from(".git-mgr/data/icon.svg"),
            ],
            &[PathBuf::from("new.txt"), PathBuf::from(".git-mgr")],
        )
        .expect_err("app dir");
        assert!(matches!(err, TrackingSyncError::AppDir), "{err}");
        assert_eq!(err.to_string(), TRACKING_SYNC_APP_DIR);
        assert_eq!(git(repo.path(), &["ls-files"]), before);
        assert!(
            !git(repo.path(), &["diff", "--cached", "--name-status"]).contains('D'),
            "refused apply still staged a deletion"
        );
        assert_eq!(
            std::fs::read(mgr.join("icon.svg")).expect("icon stays"),
            b"<svg/>"
        );
        let alone =
            apply_tracking_sync(&git_repo, &[], &[PathBuf::from("./.git-mgr/data/icon.svg")])
                .expect_err("dotted app dir");
        assert!(matches!(alone, TrackingSyncError::AppDir), "{alone}");
        assert_eq!(git(repo.path(), &["ls-files"]), before);
    }

    #[test]
    fn undo_refuses_when_the_index_changed_after_apply() {
        if !need_git("undo_refuses_when_the_index_changed_after_apply") {
            return;
        }
        let repo = Repo::new();
        std::fs::write(repo.path().join("new.txt"), b"new\n").expect("new");
        let git_repo = repo.open();
        let outcome = apply_tracking_sync(
            &git_repo,
            &[PathBuf::from("keep.txt")],
            &[PathBuf::from("new.txt")],
        )
        .expect("apply");
        std::fs::write(repo.path().join("other.txt"), b"o\n").expect("other");
        git(repo.path(), &["add", "other.txt"]);
        let err = undo_tracking_sync(&git_repo, &outcome.undo).expect_err("stale undo");
        assert!(matches!(err, TrackingSyncError::SinceApply), "{err}");
        assert_eq!(err.to_string(), TRACKING_SYNC_SINCE_APPLY);
        let cached = git(repo.path(), &["diff", "--cached", "--name-status"]);
        assert!(cached.contains("D\tkeep.txt"), "{cached}");
        assert!(cached.contains("A\tnew.txt"), "{cached}");
        assert!(
            git(repo.path(), &["ls-files"]).contains("other.txt"),
            "undo overwrote the later stage"
        );
    }

    fn restore_mtime(path: &std::path::Path, mtime: std::time::SystemTime) {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .expect("open index");
        file.set_modified(mtime).expect("restore mtime");
    }

    #[test]
    fn undo_refuses_same_size_rewrite_when_mtime_is_restored() {
        if !need_git("undo_refuses_same_size_rewrite_when_mtime_is_restored") {
            return;
        }
        let repo = Repo::new();
        std::fs::write(repo.path().join("new.txt"), b"new\n").expect("new");
        let git_repo = repo.open();
        let outcome = apply_tracking_sync(
            &git_repo,
            &[PathBuf::from("keep.txt")],
            &[PathBuf::from("new.txt")],
        )
        .expect("apply");
        let index = git_repo.path().join("index");
        let written = std::fs::read(&index).expect("index");
        assert_eq!(index_stamp(&git_repo), outcome.undo.stamp);
        let mtime = std::fs::metadata(&index)
            .expect("meta")
            .modified()
            .expect("mtime");
        let earlier = mtime
            .checked_sub(std::time::Duration::from_secs(30))
            .expect("earlier");
        restore_mtime(&index, earlier);
        assert_eq!(
            index_stamp(&git_repo),
            outcome.undo.stamp,
            "mtime alone must not change the stamp"
        );
        restore_mtime(&index, mtime);
        let mut rewritten = written.clone();
        assert!(rewritten.len() > 24);
        rewritten[16] ^= 0x5a;
        let last = rewritten.len() - 1;
        rewritten[last] ^= 0x5a;
        assert_eq!(rewritten.len(), written.len());
        std::fs::write(&index, &rewritten).expect("rewrite");
        restore_mtime(&index, mtime);
        assert_eq!(
            std::fs::metadata(&index)
                .expect("meta")
                .modified()
                .expect("mtime"),
            mtime
        );
        let err = undo_tracking_sync(&git_repo, &outcome.undo).expect_err("rewritten");
        assert!(matches!(err, TrackingSyncError::SinceApply), "{err}");
        assert_eq!(err.to_string(), TRACKING_SYNC_SINCE_APPLY);
        assert_eq!(std::fs::read(&index).expect("index stays"), rewritten);
        assert!(!git_repo.path().join("index.lock").exists());
    }

    #[test]
    fn existing_index_lock_makes_undo_abort_without_writing() {
        if !need_git("existing_index_lock_makes_undo_abort_without_writing") {
            return;
        }
        let repo = Repo::new();
        std::fs::write(repo.path().join("new.txt"), b"new\n").expect("new");
        let git_repo = repo.open();
        let outcome = apply_tracking_sync(
            &git_repo,
            &[PathBuf::from("keep.txt")],
            &[PathBuf::from("new.txt")],
        )
        .expect("apply");
        let index = git_repo.path().join("index");
        let before = std::fs::read(&index).expect("index");
        let lock = git_repo.path().join("index.lock");
        std::fs::write(&lock, b"held").expect("lock");
        let err = undo_tracking_sync(&git_repo, &outcome.undo).expect_err("locked");
        assert!(matches!(err, TrackingSyncError::Locked), "{err}");
        assert_eq!(err.to_string(), TRACKING_SYNC_LOCKED);
        assert_eq!(std::fs::read(&index).expect("index stays"), before);
        assert_eq!(std::fs::read(&lock).expect("lock stays"), b"held");
    }

    #[test]
    fn skip_hash_fallback_refuses_a_same_size_body_change() {
        if !need_git("skip_hash_fallback_refuses_a_same_size_body_change") {
            return;
        }
        let repo = Repo::new();
        git(repo.path(), &["config", "index.skipHash", "true"]);
        std::fs::write(repo.path().join("new.txt"), b"new\n").expect("new");
        let git_repo = repo.open();
        let outcome = apply_tracking_sync(
            &git_repo,
            &[PathBuf::from("keep.txt")],
            &[PathBuf::from("new.txt")],
        )
        .expect("apply");
        let index = git_repo.path().join("index");
        let mut bytes = std::fs::read(&index).expect("index");
        assert!(bytes.len() > 40);
        let trailer = bytes.len() - 20;
        for byte in &mut bytes[trailer..] {
            *byte = 0;
        }
        std::fs::write(&index, &bytes).expect("zero trailer");
        let stamp = index_stamp(&git_repo);
        assert_ne!(stamp, outcome.undo.stamp);
        let mut undo = outcome.undo.clone();
        undo.stamp = stamp;
        let mtime = std::fs::metadata(&index)
            .expect("meta")
            .modified()
            .expect("mtime");
        bytes[16] ^= 0x11;
        assert!(bytes[bytes.len() - 20..].iter().all(|byte| *byte == 0));
        std::fs::write(&index, &bytes).expect("body");
        restore_mtime(&index, mtime);
        assert_ne!(index_stamp(&git_repo), undo.stamp);
        let err = undo_tracking_sync(&git_repo, &undo).expect_err("skip hash");
        assert!(matches!(err, TrackingSyncError::SinceApply), "{err}");
        assert_eq!(std::fs::read(&index).expect("index stays"), bytes);
        assert!(!git_repo.path().join("index.lock").exists());
    }

    #[test]
    fn sha256_stamp_covers_the_full_trailer() {
        if !need_git("sha256_stamp_covers_the_full_trailer") {
            return;
        }
        let dir = tempfile::tempdir().expect("repo dir");
        git(
            dir.path(),
            &["init", "-q", "--object-format=sha256", "-b", "main"],
        );
        git(dir.path(), &["config", "user.email", "t@t.local"]);
        git(dir.path(), &["config", "user.name", "t"]);
        let hooks = dir.path().join("no-hooks");
        std::fs::create_dir_all(&hooks).expect("hooks");
        git(
            dir.path(),
            &[
                "config",
                "core.hooksPath",
                hooks.to_str().expect("hooks path"),
            ],
        );
        std::fs::write(dir.path().join("keep.txt"), b"one\n").expect("keep");
        git(dir.path(), &["add", "keep.txt"]);
        let Ok(git_repo) = git2::Repository::open(dir.path()) else {
            // The SHA-1 trailer check below can't be reached because libgit2 can't open SHA-256 repos.
            eprintln!("sha256_stamp_covers_the_full_trailer: libgit2 could not open sha256");
            return;
        };
        let index = git_repo.path().join("index");
        let original = std::fs::read(&index).expect("index");
        assert!(original.len() > 32);
        assert!(
            original[original.len() - 20..]
                .iter()
                .any(|byte| *byte != 0),
            "last 20 bytes are zero, so a short trailer would not be a useful check"
        );
        let stamp = index_stamp(&git_repo);
        let mtime = std::fs::metadata(&index)
            .expect("meta")
            .modified()
            .expect("mtime");
        let mut rewritten = original.clone();
        let at = rewritten.len() - 32;
        rewritten[at] ^= 0xff;
        assert_eq!(
            &rewritten[rewritten.len() - 20..],
            &original[original.len() - 20..]
        );
        std::fs::write(&index, &rewritten).expect("rewrite");
        restore_mtime(&index, mtime);
        assert_ne!(index_stamp(&git_repo), stamp);
    }

    #[test]
    fn undo_refuses_a_different_repository() {
        if !need_git("undo_refuses_a_different_repository") {
            return;
        }
        let repo = Repo::new();
        let other = Repo::new();
        std::fs::write(repo.path().join("new.txt"), b"new\n").expect("new");
        let git_repo = repo.open();
        let outcome = apply_tracking_sync(
            &git_repo,
            &[PathBuf::from("keep.txt")],
            &[PathBuf::from("new.txt")],
        )
        .expect("apply");
        let other_repo = other.open();
        let other_index = other_repo.path().join("index");
        let before = std::fs::read(&other_index).expect("other index");
        let err = undo_tracking_sync(&other_repo, &outcome.undo).expect_err("other repo");
        assert!(matches!(err, TrackingSyncError::DifferentRepo), "{err}");
        assert_eq!(err.to_string(), TRACKING_SYNC_DIFFERENT_REPO);
        assert!(!err.to_string().contains("index changed"));
        assert_eq!(std::fs::read(&other_index).expect("other stays"), before);
        assert!(!other_repo.path().join("index.lock").exists());
        let cached = git(repo.path(), &["diff", "--cached", "--name-status"]);
        assert!(cached.contains("D\tkeep.txt"), "{cached}");
    }

    fn has_ext(bytes: &[u8], sig: &[u8; 4]) -> bool {
        extension_signatures(bytes).iter().any(|have| have == sig)
    }

    fn insert_extension(bytes: &mut Vec<u8>, sig: &[u8; 4], body: &[u8]) {
        let at = bytes.len() - 20;
        let mut chunk = Vec::new();
        chunk.extend_from_slice(sig);
        chunk.extend_from_slice(&(body.len() as u32).to_be_bytes());
        chunk.extend_from_slice(body);
        bytes.splice(at..at, chunk);
        let digest = sha1(&bytes[..bytes.len() - 20]);
        let end = bytes.len();
        bytes[end - 20..].copy_from_slice(&digest);
    }

    #[test]
    fn sha1_of_abc() {
        assert_eq!(
            sha1(b"abc"),
            [
                0xa9, 0x99, 0x3e, 0x36, 0x47, 0x06, 0x81, 0x6a, 0xba, 0x3e, 0x25, 0x71, 0x78, 0x50,
                0xc2, 0x6c, 0x9c, 0xd0, 0xd8, 0x9d,
            ]
        );
    }

    #[test]
    fn apply_and_undo_keep_tree_and_reuc() {
        if !need_git("apply_and_undo_keep_tree_and_reuc") {
            return;
        }
        let repo = Repo::new();
        std::fs::write(repo.path().join("side.txt"), b"side\n").expect("side");
        git(repo.path(), &["add", "side.txt"]);
        git(repo.path(), &["commit", "-q", "-m", "side"]);
        git(repo.path(), &["checkout", "-q", "-b", "other"]);
        std::fs::write(repo.path().join("side.txt"), b"side-b\n").expect("side b");
        git(repo.path(), &["add", "side.txt"]);
        git(repo.path(), &["commit", "-q", "-m", "other"]);
        git(repo.path(), &["checkout", "-q", "main"]);
        std::fs::write(repo.path().join("side.txt"), b"side-c\n").expect("side c");
        git(repo.path(), &["add", "side.txt"]);
        git(repo.path(), &["commit", "-q", "-m", "main side"]);
        let merged = std::process::Command::new("git")
            .arg("-C")
            .arg(repo.path())
            .args(["merge", "other"])
            .output()
            .expect("merge");
        assert!(
            !merged.status.success(),
            "merge was expected to conflict\n{}",
            String::from_utf8_lossy(&merged.stderr)
        );
        std::fs::write(repo.path().join("side.txt"), b"side-d\n").expect("resolved");
        git(repo.path(), &["add", "side.txt"]);
        let git_repo = repo.open();
        let index = git_repo.path().join("index");
        let mut before = std::fs::read(&index).expect("index");
        assert!(has_ext(&before, b"TREE"), "resolve did not write TREE");
        assert!(has_ext(&before, b"REUC"), "resolve did not write REUC");
        insert_extension(&mut before, b"UNTR", b"kept-untracked");
        insert_extension(&mut before, b"FSMN", b"kept-fsmonitor");
        std::fs::write(&index, &before).expect("extensions");
        assert!(has_ext(&before, b"UNTR"));
        assert!(has_ext(&before, b"FSMN"));
        std::fs::write(repo.path().join("new.txt"), b"new\n").expect("new");
        let outcome = apply_tracking_sync(
            &git_repo,
            &[PathBuf::from("keep.txt")],
            &[PathBuf::from("new.txt")],
        )
        .expect("apply");
        let applied = std::fs::read(&index).expect("applied index");
        for sig in [b"TREE", b"REUC"] {
            assert!(has_ext(&applied, sig), "missing {sig:?} after apply");
        }
        for sig in [b"UNTR", b"FSMN"] {
            assert!(!has_ext(&applied, sig), "stale {sig:?} stayed after apply");
        }
        let cached = git(repo.path(), &["diff", "--cached", "--name-status"]);
        assert!(cached.contains("D\tkeep.txt"), "{cached}");
        assert!(cached.contains("A\tnew.txt"), "{cached}");
        let written = git(repo.path(), &["write-tree"]);
        let head = git(repo.path(), &["rev-parse", "HEAD^{tree}"]);
        assert_ne!(
            written.trim(),
            head.trim(),
            "stale cache-tree was committed"
        );
        std::fs::write(&index, &applied).expect("restore apply bytes");
        undo_tracking_sync(&git_repo, &outcome.undo).expect("undo");
        let restored = std::fs::read(&index).expect("restored index");
        for sig in [b"TREE", b"REUC"] {
            assert!(has_ext(&restored, sig), "missing {sig:?} after undo");
        }
        for sig in [b"UNTR", b"FSMN"] {
            assert!(!has_ext(&restored, sig), "stale {sig:?} stayed after undo");
        }
        assert!(git(repo.path(), &["ls-files"]).contains("keep.txt"));
        assert!(git(repo.path(), &["ls-files", "--", "new.txt"]).is_empty());
        assert!(!git_repo.path().join("index.lock").exists());
        let mut split = restored.clone();
        insert_extension(&mut split, b"link", b"kept-split");
        std::fs::write(&index, &split).expect("split index");
        let err = apply_tracking_sync(
            &git_repo,
            &[PathBuf::from("keep.txt")],
            &[PathBuf::from("new.txt")],
        )
        .expect_err("split index stays closed");
        assert!(matches!(err, TrackingSyncError::Git(_)), "{err}");
        assert_eq!(std::fs::read(&index).expect("split stays"), split);
        assert!(!git_repo.path().join("index.lock").exists());
    }

    #[test]
    fn untrack_with_untracked_cache_shows_in_porcelain() {
        if !need_git("untrack_with_untracked_cache_shows_in_porcelain") {
            return;
        }
        let repo = Repo::new();
        std::fs::create_dir(repo.path().join("d")).expect("d");
        std::fs::write(repo.path().join("d").join("a.txt"), b"a\n").expect("a");
        std::fs::write(repo.path().join("d").join("stay.txt"), b"stay\n").expect("stay");
        git(repo.path(), &["add", "d/a.txt", "d/stay.txt"]);
        git(repo.path(), &["commit", "-q", "-m", "sub"]);
        git(repo.path(), &["config", "core.untrackedCache", "true"]);
        git(repo.path(), &["update-index", "--untracked-cache"]);
        git(repo.path(), &["status"]);
        let git_repo = repo.open();
        let index = git_repo.path().join("index");
        let before = std::fs::read(&index).expect("index");
        assert!(has_ext(&before, b"UNTR"), "untracked cache was not written");
        let outcome = apply_tracking_sync(
            &git_repo,
            &[PathBuf::from("keep.txt"), PathBuf::from("d/a.txt")],
            &[],
        )
        .expect("apply");
        assert_eq!(outcome.untracked, 2);
        assert!(repo.path().join("keep.txt").is_file());
        assert!(repo.path().join("d").join("a.txt").is_file());
        let applied = std::fs::read(&index).expect("applied index");
        assert!(
            !has_ext(&applied, b"UNTR"),
            "stale untracked cache stayed on the index"
        );
        assert!(
            !has_ext(&applied, b"FSMN"),
            "stale fsmonitor extension stayed on the index"
        );
        let porcelain = git(repo.path(), &["status", "--porcelain"]);
        assert!(
            porcelain.lines().any(|line| line == "?? keep.txt"),
            "{porcelain}"
        );
        assert!(
            porcelain.lines().any(|line| line == "?? d/a.txt"),
            "{porcelain}"
        );
    }
}
