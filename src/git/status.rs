//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Untracked,
    Added,
    Modified,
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

/// Open `path` and list staged / unstaged / untracked paths. Ignored files
/// and `.git-mgr/` (app cache; lockstep with `src/worktree/mgr.rs`) are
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
        .include_ignored(false)
        .include_unmodified(false)
        .exclude_submodules(true);
    let statuses = repo.statuses(Some(&mut opts))?;
    let mut entries = Vec::new();
    for entry in statuses.iter() {
        let Some(path) = entry.path() else {
            continue;
        };
        if skip_app_metadata_path(path) {
            continue;
        }
        let (staged, unstaged) = status_kinds(entry.status());
        if staged.is_none() && unstaged.is_none() {
            continue;
        }
        entries.push(StatusEntry {
            path: path.to_string(),
            staged,
            unstaged,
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
    } else if status.contains(git2::Status::INDEX_NEW) {
        Some(StatusKind::Added)
    } else if status.contains(git2::Status::INDEX_DELETED) {
        Some(StatusKind::Deleted)
    } else if status.intersects(
        git2::Status::INDEX_MODIFIED | git2::Status::INDEX_TYPECHANGE | git2::Status::INDEX_RENAMED,
    ) {
        Some(StatusKind::Modified)
    } else {
        None
    };
    let unstaged = if conflicted {
        Some(StatusKind::Conflicted)
    } else if status.contains(git2::Status::WT_NEW) {
        Some(StatusKind::Untracked)
    } else if status.contains(git2::Status::WT_DELETED) {
        Some(StatusKind::Deleted)
    } else if status.intersects(
        git2::Status::WT_MODIFIED | git2::Status::WT_TYPECHANGE | git2::Status::WT_RENAMED,
    ) {
        Some(StatusKind::Modified)
    } else {
        None
    };
    (staged, unstaged)
}

/// Before/after text for one unstaged or staged path. Conflicted paths
/// error (the Changes wizard owns those). Worktree and index bytes are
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
    match repo.head() {
        Ok(head) => {
            let object = head.peel(git2::ObjectType::Commit)?;
            repo.reset_default(Some(&object), std::iter::once(rel.as_path()))?;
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
        rels.push(PathBuf::from(&entry.path));
    }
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
