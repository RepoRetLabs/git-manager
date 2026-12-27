//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::cmp::Ordering;
use std::collections::{HashSet, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchInfo {
    /// Short name (`main`), not `refs/heads/main`.
    pub name: String,
    pub is_head: bool,
}

/// One commit as shown in the history list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitInfo {
    /// Full hex object id (40-character SHA-1).
    pub id: String,
    pub short_id: String,
    pub subject: String,
    pub author_name: String,
    pub time_seconds: i64,
    /// View-all only: side-branch color when the commit is not on main/master.
    pub lane: Option<CommitLane>,
}

/// Color index and local branch name for a View-all side-branch commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitLane {
    pub index: u8,
    pub branch: String,
}

/// Newest-first slice of a commit walk (`git log` order, not first-parent).
///
/// Pass [`Self::next_after`] as `after` to continue without duplicate or skip.
/// `next_after` is the last id on this page, or `None` when the page is empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitWalkPage {
    pub commits: Vec<CommitInfo>,
    pub exhausted: bool,
    pub next_after: Option<String>,
}

impl CommitWalkPage {
    fn from_commits(commits: Vec<CommitInfo>, exhausted: bool) -> Self {
        let next_after = commits.last().map(|commit| commit.id.clone());
        Self {
            commits,
            exhausted,
            next_after,
        }
    }

    fn empty_exhausted() -> Self {
        Self {
            commits: Vec::new(),
            exhausted: true,
            next_after: None,
        }
    }
}

/// Full commit message and unified diff versus the first parent.
///
/// `message` and `diff` are UTF-8 with lossy replacement (U+FFFD). They are
/// untrusted data: do not execute them. Binary blobs may appear as git2's
/// "Binary files … differ" marker rather than a text hunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitPreview {
    pub id: String,
    pub message: String,
    pub diff: String,
}

/// How a path changed versus the first parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileChangeKind {
    Added,
    Deleted,
    Modified,
    Renamed,
    Copied,
}

/// One path in a commit’s first-parent diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitFile {
    /// Path to show and to read from the new tree (new name if renamed).
    pub path: String,
    pub old_path: Option<String>,
    pub kind: FileChangeKind,
}

/// Before/after blob text for one path. Untrusted data; `binary` means do not render bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSides {
    pub path: String,
    pub old_text: Option<String>,
    pub new_text: Option<String>,
    pub binary: bool,
}

#[cfg(test)]
pub fn load_commits(path: &Path) -> Result<Vec<CommitInfo>, git2::Error> {
    list_commits(&open_repository(path)?)
}

/// Open `path` and list a newest-first page of commits reachable from HEAD.
#[cfg_attr(not(test), allow(dead_code))]
pub fn load_commits_page(
    path: &Path,
    after: Option<&str>,
    limit: usize,
) -> Result<CommitWalkPage, git2::Error> {
    load_commits_page_stoppable(path, after, limit, None)
}

/// Same as [`load_commits_page`]. `cancel` stops the walk between commits.
pub fn load_commits_page_stoppable(
    path: &Path,
    after: Option<&str>,
    limit: usize,
    cancel: Option<&AtomicBool>,
) -> Result<CommitWalkPage, git2::Error> {
    list_commits_page_stoppable(&open_repository(path)?, after, limit, cancel)
}

/// Open `path` and list local branches. Does not checkout or fetch.
pub fn load_local_branches(path: &Path) -> Result<Vec<BranchInfo>, git2::Error> {
    list_local_branches(&open_repository(path)?)
}

/// Preferred history default: `main`, else `master`.
pub fn primary_branch(branches: &[BranchInfo]) -> Option<&BranchInfo> {
    branches
        .iter()
        .find(|branch| branch.name.eq_ignore_ascii_case("main"))
        .or_else(|| {
            branches
                .iter()
                .find(|branch| branch.name.eq_ignore_ascii_case("master"))
        })
}

/// Branch shown when a repo opens: primary, else HEAD, else first listed.
pub fn default_history_branch(branches: &[BranchInfo]) -> Option<&str> {
    primary_branch(branches)
        .or_else(|| branches.iter().find(|branch| branch.is_head))
        .or_else(|| branches.first())
        .map(|branch| branch.name.as_str())
}

/// Current checkout when Changes has uncommitted work. Does not checkout.
#[must_use]
pub fn changes_auto_branch(status: &WorktreeStatus) -> Option<&str> {
    if status.is_clean() || status.detached || status.unborn {
        None
    } else {
        status.branch.as_deref()
    }
}

/// Branch to select on open: dirty HEAD, else [`default_history_branch`].
#[must_use]
pub fn open_branch_name<'a>(
    status: Option<&'a WorktreeStatus>,
    branches: &'a [BranchInfo],
) -> Option<&'a str> {
    status
        .and_then(changes_auto_branch)
        .or_else(|| default_history_branch(branches))
}

/// Local `refs/heads/*`. `main`/`master` first; others by creation then name.
pub fn list_local_branches(repo: &git2::Repository) -> Result<Vec<BranchInfo>, git2::Error> {
    let mut branches = Vec::new();
    for branch in repo.branches(Some(git2::BranchType::Local))? {
        let (branch, _) = branch?;
        let Some(name) = branch.name()? else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        branches.push(BranchInfo {
            name: name.to_string(),
            is_head: branch.is_head(),
        });
    }
    branches.sort_by(|a, b| {
        primary_rank(&a.name)
            .cmp(&primary_rank(&b.name))
            .then_with(|| {
                branch_created_seconds(repo, &a.name).cmp(&branch_created_seconds(repo, &b.name))
            })
            .then_with(|| natural_cmp(&a.name, &b.name))
    });
    Ok(branches)
}

/// Open `path` and list a newest-first page of commits on local branch `name`.
#[cfg_attr(not(test), allow(dead_code))]
pub fn load_commits_for_branch_page(
    path: &Path,
    name: &str,
    after: Option<&str>,
    limit: usize,
) -> Result<CommitWalkPage, git2::Error> {
    load_commits_for_branch_page_stoppable(path, name, after, limit, None)
}

/// Same as [`load_commits_for_branch_page`]. `cancel` stops the walk.
pub fn load_commits_for_branch_page_stoppable(
    path: &Path,
    name: &str,
    after: Option<&str>,
    limit: usize,
    cancel: Option<&AtomicBool>,
) -> Result<CommitWalkPage, git2::Error> {
    list_commits_for_branch_page_stoppable(&open_repository(path)?, name, after, limit, cancel)
}

/// Walk a local branch like `git log <name>` (newest first). Empty if unborn.
#[cfg(test)]
pub fn list_commits_for_branch(
    repo: &git2::Repository,
    name: &str,
) -> Result<Vec<CommitInfo>, git2::Error> {
    Ok(list_commits_for_branch_page(repo, name, None, usize::MAX)?.commits)
}

/// Paged `git log <name>` (newest first). Empty and exhausted if unborn.
#[cfg_attr(not(test), allow(dead_code))]
pub fn list_commits_for_branch_page(
    repo: &git2::Repository,
    name: &str,
    after: Option<&str>,
    limit: usize,
) -> Result<CommitWalkPage, git2::Error> {
    list_commits_for_branch_page_stoppable(repo, name, after, limit, None)
}

fn list_commits_for_branch_page_stoppable(
    repo: &git2::Repository,
    name: &str,
    after: Option<&str>,
    limit: usize,
    cancel: Option<&AtomicBool>,
) -> Result<CommitWalkPage, git2::Error> {
    let branch = repo.find_branch(name, git2::BranchType::Local)?;
    let Some(oid) = branch.get().target() else {
        return Ok(CommitWalkPage::empty_exhausted());
    };
    list_commits_from_oid_page(repo, oid, after, limit, cancel)
}

/// Open `path` and list a newest-first page of the local-branch union.
#[cfg_attr(not(test), allow(dead_code))]
pub fn load_all_branch_commits_page(
    path: &Path,
    after: Option<&str>,
    limit: usize,
) -> Result<CommitWalkPage, git2::Error> {
    load_all_branch_commits_page_stoppable(path, after, limit, None)
}

/// Same as [`load_all_branch_commits_page`]. `cancel` stops the walk.
pub fn load_all_branch_commits_page_stoppable(
    path: &Path,
    after: Option<&str>,
    limit: usize,
    cancel: Option<&AtomicBool>,
) -> Result<CommitWalkPage, git2::Error> {
    list_all_branch_commits_page_stoppable(&open_repository(path)?, after, limit, cancel)
}

/// Union of local branches. Commits not on main/master get a side-branch lane.
#[cfg(test)]
pub fn list_all_branch_commits(repo: &git2::Repository) -> Result<Vec<CommitInfo>, git2::Error> {
    Ok(list_all_branch_commits_page(repo, None, usize::MAX)?.commits)
}

/// Paged union of local branches. Lane assignment uses oid membership, not a
/// second `CommitInfo` walk per branch.
#[cfg_attr(not(test), allow(dead_code))]
pub fn list_all_branch_commits_page(
    repo: &git2::Repository,
    after: Option<&str>,
    limit: usize,
) -> Result<CommitWalkPage, git2::Error> {
    list_all_branch_commits_page_stoppable(repo, after, limit, None)
}

fn list_all_branch_commits_page_stoppable(
    repo: &git2::Repository,
    after: Option<&str>,
    limit: usize,
    cancel: Option<&AtomicBool>,
) -> Result<CommitWalkPage, git2::Error> {
    let branches = list_local_branches(repo)?;
    if branches.is_empty() {
        return Ok(CommitWalkPage::empty_exhausted());
    }
    let trunk = default_history_branch(&branches);
    let mut trunk_ids = None;
    if let Some(name) = trunk {
        if let Some(oid) = branch_target_oid(repo, name)? {
            trunk_ids = Some(collect_reachable_oids(repo, oid, cancel)?);
        }
    }
    let side_names: Vec<&str> = branches
        .iter()
        .filter(|branch| trunk.is_none_or(|name| branch.name != name))
        .map(|branch| branch.name.as_str())
        .collect();
    let mut side_ids = Vec::new();
    for name in &side_names {
        let ids = match branch_target_oid(repo, name)? {
            Some(oid) => collect_reachable_oids(repo, oid, cancel)?,
            None => Arc::new(HashSet::new()),
        };
        side_ids.push(ids);
    }
    let mut walk = repo.revwalk()?;
    walk.set_sorting(git2::Sort::TIME)?;
    for branch in &branches {
        if let Some(oid) = branch_target_oid(repo, &branch.name)? {
            walk.push(oid)?;
        }
    }
    take_walk_page(repo, walk, after, limit, cancel, |info, oid| {
        if !trunk_ids.as_ref().is_some_and(|ids| ids.contains(oid)) {
            info.lane = side_ids
                .iter()
                .position(|ids| ids.contains(oid))
                .map(|index| CommitLane {
                    index: (index as u8) % LANE_COUNT,
                    branch: side_names[index].to_string(),
                });
        }
    })
}

/// Walk commits like `git log` (HEAD, newest first). Empty if HEAD is unborn.
#[cfg(test)]
pub fn list_commits(repo: &git2::Repository) -> Result<Vec<CommitInfo>, git2::Error> {
    Ok(list_commits_page(repo, None, usize::MAX)?.commits)
}

/// Paged `git log` from HEAD (newest first). Empty and exhausted if unborn.
#[cfg_attr(not(test), allow(dead_code))]
pub fn list_commits_page(
    repo: &git2::Repository,
    after: Option<&str>,
    limit: usize,
) -> Result<CommitWalkPage, git2::Error> {
    list_commits_page_stoppable(repo, after, limit, None)
}

fn list_commits_page_stoppable(
    repo: &git2::Repository,
    after: Option<&str>,
    limit: usize,
    cancel: Option<&AtomicBool>,
) -> Result<CommitWalkPage, git2::Error> {
    let head_oid = match repo.head() {
        Ok(head) => head.target(),
        Err(err) if is_unborn_or_missing_head(&err) => return Ok(CommitWalkPage::empty_exhausted()),
        Err(err) => return Err(err),
    };
    let Some(head_oid) = head_oid else {
        return Ok(CommitWalkPage::empty_exhausted());
    };
    list_commits_from_oid_page(repo, head_oid, after, limit, cancel)
}

fn list_commits_from_oid_page(
    repo: &git2::Repository,
    oid: git2::Oid,
    after: Option<&str>,
    limit: usize,
    cancel: Option<&AtomicBool>,
) -> Result<CommitWalkPage, git2::Error> {
    let mut walk = repo.revwalk()?;
    walk.set_sorting(git2::Sort::TIME)?;
    walk.push(oid)?;
    take_walk_page(repo, walk, after, limit, cancel, |_, _| {})
}

fn branch_target_oid(
    repo: &git2::Repository,
    name: &str,
) -> Result<Option<git2::Oid>, git2::Error> {
    let branch = repo.find_branch(name, git2::BranchType::Local)?;
    Ok(branch.get().target())
}

fn history_walk_cancelled() -> git2::Error {
    git2::Error::from_str("history walk cancelled")
}

fn history_is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(AtomicOrdering::Relaxed))
}

fn reachable_cache() -> &'static Mutex<VecDeque<(git2::Oid, Arc<HashSet<git2::Oid>>)>> {
    static CACHE: OnceLock<Mutex<VecDeque<(git2::Oid, Arc<HashSet<git2::Oid>>)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(VecDeque::new()))
}

/// Reachable oids from `tip`. Does not build [`CommitInfo`].
///
/// A finished tip is reused. Date order is enough for membership, so this
/// walk can stop when `cancel` is set instead of sorting the whole graph first.
fn collect_reachable_oids(
    repo: &git2::Repository,
    tip: git2::Oid,
    cancel: Option<&AtomicBool>,
) -> Result<Arc<HashSet<git2::Oid>>, git2::Error> {
    if history_is_cancelled(cancel) {
        return Err(history_walk_cancelled());
    }
    if let Some(found) = reachable_cache()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .iter()
        .find(|(oid, _)| *oid == tip)
    {
        return Ok(Arc::clone(&found.1));
    }
    let mut walk = repo.revwalk()?;
    walk.set_sorting(git2::Sort::TIME)?;
    walk.push(tip)?;
    let mut ids = HashSet::new();
    for oid in walk {
        if history_is_cancelled(cancel) {
            return Err(history_walk_cancelled());
        }
        ids.insert(oid?);
    }
    let ids = Arc::new(ids);
    let mut cache = reachable_cache()
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    cache.retain(|(oid, _)| *oid != tip);
    cache.push_front((tip, Arc::clone(&ids)));
    while cache.len() > 8 {
        cache.pop_back();
    }
    Ok(ids)
}

fn take_walk_page(
    repo: &git2::Repository,
    walk: git2::Revwalk<'_>,
    after: Option<&str>,
    limit: usize,
    cancel: Option<&AtomicBool>,
    mut annotate: impl FnMut(&mut CommitInfo, &git2::Oid),
) -> Result<CommitWalkPage, git2::Error> {
    let after_oid = match after {
        Some(id) => Some(parse_object_id(id)?),
        None => None,
    };
    let mut commits = Vec::new();
    let mut seen = HashSet::new();
    let mut skipping = after_oid.is_some();
    let mut found_after = after_oid.is_none();
    let mut saw_more = false;
    for oid in walk {
        if history_is_cancelled(cancel) {
            return Err(history_walk_cancelled());
        }
        let oid = oid?;
        if !seen.insert(oid) {
            continue;
        }
        if skipping {
            if Some(oid) == after_oid {
                skipping = false;
                found_after = true;
            }
            continue;
        }
        if commits.len() == limit {
            saw_more = true;
            break;
        }
        let commit = repo.find_commit(oid)?;
        let mut info = commit_info(&commit);
        annotate(&mut info, &oid);
        commits.push(info);
    }
    if after_oid.is_some() && !found_after {
        return Err(git2::Error::from_str("commit cursor is not on this walk"));
    }
    Ok(CommitWalkPage::from_commits(commits, !saw_more))
}

/// Open `path` and load the preview for a full hex object id.
pub fn load_commit_preview(path: &Path, id: &str) -> Result<CommitPreview, git2::Error> {
    commit_preview(&open_repository(path)?, parse_object_id(id)?)
}

/// Full raw message and first-parent unified diff. Root commits use an empty tree.
pub fn commit_preview(
    repo: &git2::Repository,
    oid: git2::Oid,
) -> Result<CommitPreview, git2::Error> {
    let commit = repo.find_commit(oid)?;
    let diff = first_parent_diff(repo, &commit)?;
    Ok(CommitPreview {
        id: commit.id().to_string(),
        message: String::from_utf8_lossy(commit.message_raw_bytes()).into_owned(),
        diff: format_unified_patch(&diff)?,
    })
}

/// Open `path` and list paths changed in `id` versus the first parent.
pub fn load_commit_files(path: &Path, id: &str) -> Result<Vec<CommitFile>, git2::Error> {
    commit_files(&open_repository(path)?, parse_object_id(id)?)
}

/// Paths in the first-parent diff (added/deleted/modified/renamed/copied).
pub fn commit_files(
    repo: &git2::Repository,
    oid: git2::Oid,
) -> Result<Vec<CommitFile>, git2::Error> {
    let commit = repo.find_commit(oid)?;
    let diff = first_parent_diff(repo, &commit)?;
    let mut files = Vec::new();
    for delta in diff.deltas() {
        let Some(kind) = file_change_kind(delta.status()) else {
            continue;
        };
        let new_path = path_from_diff_file(delta.new_file());
        let old_path = path_from_diff_file(delta.old_file());
        let path = new_path
            .clone()
            .or_else(|| old_path.clone())
            .unwrap_or_else(|| "(unknown)".to_string());
        files.push(CommitFile {
            path,
            old_path,
            kind,
        });
    }
    Ok(files)
}

/// Open `path` and load before/after text for `file_path` in commit `id`.
pub fn load_file_sides(path: &Path, id: &str, file_path: &str) -> Result<FileSides, git2::Error> {
    file_sides(&open_repository(path)?, parse_object_id(id)?, file_path)
}

/// Before (first parent) and after (commit tree) text for one path.
pub fn file_sides(
    repo: &git2::Repository,
    oid: git2::Oid,
    file_path: &str,
) -> Result<FileSides, git2::Error> {
    let files = commit_files(repo, oid)?;
    let file = files
        .iter()
        .find(|file| file.path == file_path || file.old_path.as_deref() == Some(file_path))
        .ok_or_else(|| git2::Error::from_str("path not in commit diff"))?;
    let commit = repo.find_commit(oid)?;
    let new_tree = commit.tree()?;
    let parent_tree = if commit.parent_count() == 0 {
        None
    } else {
        Some(commit.parent(0)?.tree()?)
    };
    let old_lookup = file.old_path.as_deref().unwrap_or(file.path.as_str());
    let (old_binary, old_text) = blob_text_at(repo, parent_tree.as_ref(), old_lookup)?;
    let (new_binary, new_text) = blob_text_at(repo, Some(&new_tree), file.path.as_str())?;
    Ok(FileSides {
        path: file.path.clone(),
        old_text,
        new_text,
        binary: old_binary || new_binary,
    })
}

/// True when the selected commit blob matches Current (worktree).
#[must_use]
pub fn file_sides_match_worktree(sides: &FileSides) -> bool {
    !sides.binary && sides.old_text == sides.new_text
}

/// First version that differs from Current. `same[i]` is true when commit `i` matches the worktree.
#[must_use]
pub fn first_changed_version_index(same: &[bool]) -> usize {
    same.iter().position(|is_same| !*is_same).unwrap_or(0)
}

/// Newest date first, then commit id. Used by the Files Versions dropdown.
pub fn sort_path_commits_by_date(commits: &mut [CommitInfo]) {
    commits.sort_by(|left, right| {
        right
            .time_seconds
            .cmp(&left.time_seconds)
            .then_with(|| left.id.cmp(&right.id))
    });
}

// PATH_LOG_BEGIN
/// HEAD first-parent commits that change `file` (newest first). Exact path only.
pub fn list_commits_touching_path(
    repo_path: &Path,
    file: &Path,
) -> Result<Vec<CommitInfo>, git2::Error> {
    let repo = open_repository(repo_path)?;
    let rel = jailed_worktree_rel(&repo, file)?;
    let mut oid = match repo.head() {
        Ok(head) => match head.peel_to_commit() {
            Ok(commit) => commit.id(),
            Err(err) if is_unborn_or_missing_head(&err) => return Ok(Vec::new()),
            Err(err) => return Err(err),
        },
        Err(err) if is_unborn_or_missing_head(&err) => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let mut commits = Vec::new();
    loop {
        let commit = repo.find_commit(oid)?;
        let tree = commit.tree()?;
        let parent_oid = if commit.parent_count() == 0 {
            None
        } else {
            Some(commit.parent_id(0)?)
        };
        let parent_tree = match parent_oid {
            Some(parent) => Some(repo.find_commit(parent)?.tree()?),
            None => None,
        };
        let new_id = tree_entry_id_at(&tree, &rel)?;
        let old_id = match parent_tree.as_ref() {
            Some(parent_tree) => tree_entry_id_at(parent_tree, &rel)?,
            None => None,
        };
        if new_id != old_id {
            commits.push(commit_info(&commit));
        }
        match parent_oid {
            Some(parent) => oid = parent,
            None => break,
        }
    }
    Ok(commits)
}

/// Blob at `commit_id` versus current worktree bytes. Does not checkout.
pub fn load_path_version_sides(
    repo_path: &Path,
    file: &Path,
    commit_id: &str,
) -> Result<FileSides, git2::Error> {
    let repo = open_repository(repo_path)?;
    let rel = jailed_worktree_rel(&repo, file)?;
    let commit = repo.find_commit(parse_object_id(commit_id)?)?;
    let tree = commit.tree()?;
    let rel_str = rel.to_string_lossy();
    let (old_binary, old_text) = blob_text_at(&repo, Some(&tree), rel_str.as_ref())?;
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let (new_binary, new_text) = worktree_text(workdir, &rel)?;
    Ok(FileSides {
        path: rel_str.into_owned(),
        old_text,
        new_text,
        binary: old_binary || new_binary,
    })
}

fn jailed_worktree_rel(repo: &git2::Repository, file: &Path) -> Result<PathBuf, git2::Error> {
    let rel = worktree_rel(repo, file)?;
    if rel
        .components()
        .any(|component| matches!(component, Component::Normal(name) if name == ".git"))
    {
        return Err(git2::Error::from_str("invalid path"));
    }
    Ok(rel)
}

fn tree_entry_id_at(tree: &git2::Tree<'_>, rel: &Path) -> Result<Option<git2::Oid>, git2::Error> {
    match tree.get_path(rel) {
        Ok(entry) => Ok(Some(entry.id())),
        Err(err) if err.code() == git2::ErrorCode::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}
// PATH_LOG_END

/// Tip object id of a local branch.
pub fn branch_tip_id(path: &Path, branch: &str) -> Result<String, git2::Error> {
    let repo = open_repository(path)?;
    let git_branch = repo.find_branch(branch, git2::BranchType::Local)?;
    git_branch
        .get()
        .target()
        .map(|oid| oid.to_string())
        .ok_or_else(|| git2::Error::from_str("branch has no tip"))
}

/// Whether `branch` is the current HEAD.
pub fn branch_is_checked_out(path: &Path, branch: &str) -> Result<bool, git2::Error> {
    Ok(open_repository(path)?
        .find_branch(branch, git2::BranchType::Local)?
        .is_head())
}

fn first_parent_diff<'repo>(
    repo: &'repo git2::Repository,
    commit: &git2::Commit<'repo>,
) -> Result<git2::Diff<'repo>, git2::Error> {
    let new_tree = commit.tree()?;
    let parent_tree = if commit.parent_count() == 0 {
        None
    } else {
        Some(commit.parent(0)?.tree()?)
    };
    let mut opts = git2::DiffOptions::new();
    opts.context_lines(3).id_abbrev(COMMIT_ID_HEX_LEN as u16);
    repo.diff_tree_to_tree(parent_tree.as_ref(), Some(&new_tree), Some(&mut opts))
}

fn file_change_kind(status: git2::Delta) -> Option<FileChangeKind> {
    match status {
        git2::Delta::Added => Some(FileChangeKind::Added),
        git2::Delta::Deleted => Some(FileChangeKind::Deleted),
        git2::Delta::Modified | git2::Delta::Typechange => Some(FileChangeKind::Modified),
        git2::Delta::Renamed => Some(FileChangeKind::Renamed),
        git2::Delta::Copied => Some(FileChangeKind::Copied),
        _ => None,
    }
}

fn path_from_diff_file(file: git2::DiffFile<'_>) -> Option<String> {
    file.path()
        .map(|path| path.to_string_lossy().into_owned())
        .filter(|path| !path.is_empty())
}

pub(crate) fn blob_text_at(
    repo: &git2::Repository,
    tree: Option<&git2::Tree<'_>>,
    path: &str,
) -> Result<(bool, Option<String>), git2::Error> {
    let Some(tree) = tree else {
        return Ok((false, None));
    };
    match tree.get_path(Path::new(path)) {
        Ok(entry) => {
            let object = entry.to_object(repo)?;
            let blob = object.peel_to_blob()?;
            if blob.is_binary() {
                Ok((true, None))
            } else {
                Ok((
                    false,
                    Some(String::from_utf8_lossy(blob.content()).into_owned()),
                ))
            }
        }
        Err(err) if err.code() == git2::ErrorCode::NotFound => Ok((false, None)),
        Err(err) => Err(err),
    }
}

pub(crate) fn parse_object_id(id: &str) -> Result<git2::Oid, git2::Error> {
    if id.len() != COMMIT_ID_HEX_LEN {
        return Err(git2::Error::from_str(
            "commit id must be a 40-character hex object id",
        ));
    }
    git2::Oid::from_str(id)
}

fn format_unified_patch(diff: &git2::Diff<'_>) -> Result<String, git2::Error> {
    let mut out = Vec::new();
    diff.print(git2::DiffFormat::Patch, |_delta, _hunk, line| {
        if matches!(line.origin(), '+' | '-' | ' ') {
            out.push(line.origin() as u8);
        }
        out.extend_from_slice(line.content());
        true
    })?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

pub(crate) fn commit_info(commit: &git2::Commit<'_>) -> CommitInfo {
    let id = commit.id().to_string();
    let short_id = id.chars().take(7).collect();
    let message = commit.message().map_or_else(
        || String::from_utf8_lossy(commit.message_bytes()).into_owned(),
        str::to_owned,
    );
    let author = commit.author();
    let author_name = author
        .name()
        .filter(|name| !name.is_empty())
        .or_else(|| author.email())
        .unwrap_or("Unknown")
        .to_string();
    CommitInfo {
        id,
        short_id,
        subject: subject_from_message(&message),
        author_name,
        time_seconds: commit.time().seconds(),
        lane: None,
    }
}

fn primary_rank(name: &str) -> u8 {
    if name.eq_ignore_ascii_case("main") {
        0
    } else if name.eq_ignore_ascii_case("master") {
        1
    } else {
        2
    }
}

fn branch_created_seconds(repo: &git2::Repository, name: &str) -> i64 {
    if let Ok(reflog) = repo.reflog(&format!("refs/heads/{name}")) {
        if let Some(entry) = reflog.len().checked_sub(1).and_then(|i| reflog.get(i)) {
            return entry.committer().when().seconds();
        }
    }
    repo.find_branch(name, git2::BranchType::Local)
        .ok()
        .and_then(|branch| branch.get().target())
        .and_then(|oid| repo.find_commit(oid).ok())
        .map(|commit| commit.time().seconds())
        .unwrap_or(i64::MAX)
}

fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut a_rest = a;
    let mut b_rest = b;
    loop {
        match (next_name_chunk(&mut a_rest), next_name_chunk(&mut b_rest)) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(NameChunk::Num(left)), Some(NameChunk::Num(right))) => {
                if left != right {
                    return left.cmp(&right);
                }
            }
            (Some(NameChunk::Text(left)), Some(NameChunk::Text(right))) => {
                let order = left.cmp(right);
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(NameChunk::Num(_)), Some(NameChunk::Text(_))) => return Ordering::Less,
            (Some(NameChunk::Text(_)), Some(NameChunk::Num(_))) => return Ordering::Greater,
        }
    }
}

enum NameChunk<'a> {
    Num(u64),
    Text(&'a str),
}

fn next_name_chunk<'a>(rest: &mut &'a str) -> Option<NameChunk<'a>> {
    if rest.is_empty() {
        return None;
    }
    let first = rest.chars().next()?;
    if first.is_ascii_digit() {
        let end = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        let num = rest[..end].parse().unwrap_or(0);
        *rest = &rest[end..];
        Some(NameChunk::Num(num))
    } else {
        let end = rest
            .find(|c: char| c.is_ascii_digit())
            .unwrap_or(rest.len());
        let text = &rest[..end];
        *rest = &rest[end..];
        Some(NameChunk::Text(text))
    }
}

pub(crate) fn is_unborn_or_missing_head(err: &git2::Error) -> bool {
    matches!(
        err.code(),
        git2::ErrorCode::UnbornBranch | git2::ErrorCode::NotFound
    ) || (err.code() == git2::ErrorCode::GenericError && err.class() == git2::ErrorClass::Reference)
}

fn subject_from_message(message: &str) -> String {
    let subject = message.lines().next().unwrap_or("").trim();
    if subject.is_empty() {
        "(no subject)".to_string()
    } else {
        subject.to_string()
    }
}
