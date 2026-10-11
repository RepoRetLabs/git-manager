//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::path::{Path, PathBuf};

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

/// Working-tree status for Changes mode. No remotes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeStatus {
    pub entries: Vec<StatusEntry>,
    pub branch: Option<String>,
    pub detached: bool,
    pub unborn: bool,
}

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
/// are not changes and are not collected here. Files dimming uses
/// [`crate::worktree::ignore::IgnoreSet`]. `.git-mgr/` (app cache; lockstep
/// with `src/worktree/mgr.rs`) is omitted. Does not fetch.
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
        if skip_app_metadata_path(path) {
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
        if skip_app_metadata_path(&row_path) {
            continue;
        }
        entries.push(StatusEntry {
            path: row_path,
            staged,
            unstaged,
            renamed_from,
        });
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(WorktreeStatus {
        entries,
        branch,
        detached,
        unborn,
    })
}

/// `.git-mgr` at the worktree root. Keep the name equal to
/// [`crate::worktree::mgr::GIT_MGR_DIR`].
fn skip_app_metadata_path(path: &str) -> bool {
    path == ".git-mgr" || path.starts_with(".git-mgr/")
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
    let repo = open_repository(repo_path)?;
    let rel = worktree_rel(&repo, file)?;
    let mut index = repo.index()?;
    stage_rel(&repo, &mut index, &rel)?;
    index.write()?;
    Ok(())
}

/// Stage every unstaged path (whole files). Conflicted paths are skipped.
/// Worktree bytes are data; no filters. One index write.
pub fn stage_unstaged(repo_path: &Path) -> Result<usize, git2::Error> {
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
            Self::AppDir => formatter.write_str(TRACKING_SYNC_APP_DIR),
            Self::Git(err) => write!(formatter, "{err}"),
        }
    }
}

impl std::error::Error for TrackingSyncError {}

/// Modification time, size, and checksum of the index file at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IndexStamp {
    modified: Option<std::time::SystemTime>,
    len: u64,
    checksum: u64,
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
/// `stamp` is the index file after that Apply write.
#[derive(Clone, Debug, Default)]
pub struct TrackingUndo {
    removed: Vec<SavedIndexEntry>,
    added: Vec<String>,
    stamp: IndexStamp,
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
    let Ok(meta) = std::fs::metadata(&path) else {
        return IndexStamp::default();
    };
    let checksum = std::fs::read(&path)
        .map(|bytes| fnv1a64(&bytes))
        .unwrap_or(0);
    IndexStamp {
        modified: meta.modified().ok(),
        len: meta.len(),
        checksum,
    }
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
/// [`stage_rel`]. A lock, or a failure before the write, leaves the index
/// file unchanged. A `.git-mgr` path refuses the whole request before that
/// write.
pub fn apply_tracking_sync(
    repo: &git2::Repository,
    untrack: &[PathBuf],
    add: &[PathBuf],
) -> Result<SyncOutcome, TrackingSyncError> {
    for rel in untrack.iter().chain(add.iter()) {
        screen_rel(rel)?;
    }
    let mut index = open_tracking_index(repo)?;
    let mut removed = Vec::new();
    let mut untracked = 0usize;
    for rel in untrack {
        let rel = reject_escaping(rel)?;
        let rows = snapshot_stages(&index, rel);
        if rows.is_empty() {
            continue;
        }
        index.remove_path(rel).map_err(classify_tracking)?;
        removed.extend(rows);
        untracked += 1;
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
    }
    let mut outcome = SyncOutcome {
        untracked,
        added: added.len(),
        undo: TrackingUndo {
            removed,
            added,
            stamp: IndexStamp::default(),
        },
    };
    if outcome.untracked == 0 && outcome.added == 0 {
        return Ok(outcome);
    }
    index.write().map_err(classify_tracking)?;
    outcome.undo.stamp = index_stamp(repo);
    Ok(outcome)
}

/// Apply only when `stamp` still matches the index file.
///
/// A mismatch returns [`TrackingSyncError::Stale`] and writes nothing.
pub fn apply_tracking_sync_checked(
    repo: &git2::Repository,
    stamp: IndexStamp,
    untrack: &[PathBuf],
    add: &[PathBuf],
) -> Result<SyncOutcome, TrackingSyncError> {
    if index_stamp(repo) != stamp {
        return Err(TrackingSyncError::Stale);
    }
    apply_tracking_sync(repo, untrack, add)
}

/// Put the index back to the rows [`apply_tracking_sync`] saved.
///
/// Added paths are removed. Saved rows are `index.add` with their oids and
/// modes. One write. A lock writes nothing. A different index than the one
/// Apply stamped returns [`TrackingSyncError::SinceApply`] and writes nothing.
pub fn undo_tracking_sync(
    repo: &git2::Repository,
    undo: &TrackingUndo,
) -> Result<(), TrackingSyncError> {
    if undo.removed.is_empty() && undo.added.is_empty() {
        return Ok(());
    }
    if index_stamp(repo) != undo.stamp {
        return Err(TrackingSyncError::SinceApply);
    }
    let mut index = open_tracking_index(repo)?;
    for rel in &undo.added {
        let path = Path::new(rel);
        reject_escaping(path)?;
        match index.remove_path(path) {
            Ok(()) => {}
            Err(err) if err.code() == git2::ErrorCode::NotFound => {}
            Err(err) => return Err(classify_tracking(err)),
        }
    }
    for row in &undo.removed {
        index.add(&row.to_entry()).map_err(classify_tracking)?;
    }
    if index_stamp(repo) != undo.stamp {
        return Err(TrackingSyncError::SinceApply);
    }
    index.write().map_err(classify_tracking)?;
    Ok(())
}

fn open_tracking_index(repo: &git2::Repository) -> Result<git2::Index, TrackingSyncError> {
    if repo.path().join("index.lock").exists() {
        return Err(TrackingSyncError::Locked);
    }
    repo.index().map_err(classify_tracking)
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
}
