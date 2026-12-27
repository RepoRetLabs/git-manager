//! List Git worktrees under a user-granted projects folder.
//!
//! Listing uses `stat` of `.git` only. It does not parse gitdir files or
//! open Git. Library-origin open resolves then refuses paths (and gitdir
//! targets) outside the grant. This is a prefix guardrail, not a sandbox.

pub(crate) mod archive_pref;
pub(crate) mod archive_write;
pub(crate) mod archives;
pub(crate) mod cache;
pub(crate) mod clone_archive;
pub(crate) mod clone_batch;
pub(crate) mod clone_queue;
pub(crate) mod delete_copy;
pub(crate) mod identity_cache;
pub(crate) mod name_search;
pub(crate) mod picker_facts;
pub(crate) mod recents;
pub(crate) mod restore;

use std::cmp::Ordering;
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::git::{self, ResolveError};
use crate::worktree::mgr;

/// Maximum worktree rows returned by [`list_worktrees_under`].
pub const LIBRARY_ROW_CAP: usize = 200;

/// Why a library list or open failed.
#[derive(Debug)]
pub struct LibraryError {
    message: String,
}

impl LibraryError {
    fn outside_grant() -> Self {
        Self {
            message: "path is outside the projects folder".into(),
        }
    }

    fn already_repo() -> Self {
        Self {
            message: "already a Git repository".into(),
        }
    }

    fn dest_exists() -> Self {
        Self {
            message: "destination already exists".into(),
        }
    }

    fn invalid_name() -> Self {
        Self {
            message: "invalid folder name".into(),
        }
    }
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for LibraryError {}

impl From<ResolveError> for LibraryError {
    fn from(err: ResolveError) -> Self {
        Self {
            message: err.to_string(),
        }
    }
}

impl From<git2::Error> for LibraryError {
    fn from(err: git2::Error) -> Self {
        Self {
            message: err.to_string(),
        }
    }
}

/// Worktrees found under a grant, truncated at [`LIBRARY_ROW_CAP`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeList {
    pub paths: Vec<PathBuf>,
    pub truncated: bool,
}

/// `true` if both paths canonicalize and `path` is `root` or a descendant.
/// `false` if either path is missing, `canonicalize` fails, or `path` escapes
/// via `..` or a symlink.
#[must_use]
pub fn path_is_under_grant(root: &Path, path: &Path) -> bool {
    let (Ok(root), Ok(path)) = (fs::canonicalize(root), fs::canonicalize(path)) else {
        return false;
    };
    path == root || path.starts_with(&root)
}

/// A restore or clone-archive temp folder. Library scans skip these.
#[must_use]
pub fn is_hidden_work_dir(name: &str) -> bool {
    name.contains(".restore-") || name.contains(".clone-archive-")
}

/// A directory that contains `.git` (file or directory) and is not named `.git`.
#[must_use]
pub fn is_worktree_dir(path: &Path) -> bool {
    if !path.is_dir() {
        return false;
    }
    if path.file_name().is_some_and(|name| name == ".git") {
        return false;
    }
    path.join(".git").exists()
}

/// List first-level directories under `root` that are **not** worktrees.
///
/// Immediate children only. Skips `.git`, files, worktrees, and paths that
/// canonicalize outside the grant. Nested repos (`root/a/repo`) do not make
/// `a` a worktree; `a` is still listed here. Does not parse gitdir or call
/// `git2`. Order is directory mtime (newer first), then path.
#[must_use]
pub fn list_plain_dirs_under(root: &Path) -> WorktreeList {
    let Ok(grant) = fs::canonicalize(root) else {
        return WorktreeList {
            paths: Vec::new(),
            truncated: false,
        };
    };
    let mut paths = Vec::new();
    let Ok(entries) = fs::read_dir(&grant) else {
        return WorktreeList {
            paths,
            truncated: false,
        };
    };
    for entry in entries.flatten() {
        let child = entry.path();
        if child
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| {
                name == ".git" || archives::is_archives_dir_name(name) || is_hidden_work_dir(name)
            })
        {
            continue;
        }
        if !child.is_dir() {
            continue;
        }
        let Ok(canon) = fs::canonicalize(&child) else {
            continue;
        };
        if !path_is_under_grant(&grant, &canon) {
            continue;
        }
        if is_worktree_dir(&canon) {
            continue;
        }
        paths.push(canon);
    }
    paths.sort_by(|left, right| {
        dir_mtime(right)
            .cmp(&dir_mtime(left))
            .then_with(|| left.cmp(right))
    });
    let truncated = paths.len() > LIBRARY_ROW_CAP;
    paths.truncate(LIBRARY_ROW_CAP);
    WorktreeList { paths, truncated }
}

/// Ctrl+O keyboard sections: repositories (optional GitHub catalog button),
/// folders, then Change Repo Folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerNavSection {
    Repositories,
    Folders,
    ChangeFolder,
}

/// Visible-section order for picker navigation (T8).
#[must_use]
pub fn picker_nav_sections(
    has_repos: bool,
    has_folders: bool,
    choose_visible: bool,
) -> Vec<PickerNavSection> {
    let mut out = Vec::new();
    if has_repos {
        out.push(PickerNavSection::Repositories);
    }
    if has_folders {
        out.push(PickerNavSection::Folders);
    }
    if choose_visible {
        out.push(PickerNavSection::ChangeFolder);
    }
    out
}

/// `stat` of the directory itself. Not a git2 walk.
#[must_use]
pub fn dir_mtime(path: &Path) -> SystemTime {
    path.metadata()
        .and_then(|meta| meta.modified())
        .unwrap_or(UNIX_EPOCH)
}

/// List worktree directories under `root`.
///
/// Depth **1** (default): the grant itself if it is a worktree, plus immediate
/// child worktrees. Nested repos (`root/a/repo`) are omitted until `root/a` is
/// listed. Does not parse gitdir or call `git2`. Order is mtime (newer first)
/// when `opened` is empty — see [`list_worktrees_ordered`].
#[must_use]
#[allow(dead_code)] // list_worktrees_ordered is the product path; this wrap is for callers/tests.
pub fn list_worktrees_under(root: &Path, depth: u32) -> WorktreeList {
    list_worktrees_ordered(root, depth, &[])
}

/// Like [`list_worktrees_under`], with last-opened (canonical match in
/// `opened`, most recent first) before remaining paths by mtime. Truncates
/// **after** that sort.
#[must_use]
pub fn list_worktrees_ordered(root: &Path, depth: u32, opened: &[String]) -> WorktreeList {
    let Ok(grant) = fs::canonicalize(root) else {
        return WorktreeList {
            paths: Vec::new(),
            truncated: false,
        };
    };
    let mut paths = Vec::new();
    if is_worktree_dir(&grant) {
        paths.push(grant.clone());
    }
    if depth >= 1 {
        collect_child_worktrees(&grant, depth, &grant, &mut paths);
    }
    order_worktrees(&mut paths, opened);
    let truncated = paths.len() > LIBRARY_ROW_CAP;
    paths.truncate(LIBRARY_ROW_CAP);
    WorktreeList { paths, truncated }
}

/// Last-opened index (most recent = 0), then `.git`/directory mtime newer first.
pub fn order_worktrees(paths: &mut [PathBuf], opened: &[String]) {
    paths.sort_by(|left, right| cmp_worktrees(left, right, opened));
}

/// Compare two worktree paths for the projects panel.
#[must_use]
pub fn cmp_worktrees(left: &Path, right: &Path, opened: &[String]) -> Ordering {
    match (opened_rank(opened, left), opened_rank(opened, right)) {
        (Some(left_rank), Some(right_rank)) => left_rank
            .cmp(&right_rank)
            .then_with(|| worktree_mtime(right).cmp(&worktree_mtime(left)))
            .then_with(|| left.cmp(right)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => worktree_mtime(right)
            .cmp(&worktree_mtime(left))
            .then_with(|| left.cmp(right)),
    }
}

/// Index in `opened` (already most-recent first) after canonicalize.
#[must_use]
pub fn opened_rank(opened: &[String], path: &Path) -> Option<usize> {
    let canon = fs::canonicalize(path).ok();
    opened.iter().position(|stored| {
        let stored_path = Path::new(stored.as_str());
        stored_path == path
            || canon
                .as_ref()
                .is_some_and(|canon| stored_path == canon.as_path())
            || fs::canonicalize(stored_path).ok().as_ref() == canon.as_ref()
    })
}

/// `stat` of `path/.git` mtime, else `path`. Not a git2 walk.
#[must_use]
pub fn worktree_mtime(path: &Path) -> SystemTime {
    let git = path.join(".git");
    git.metadata()
        .and_then(|meta| meta.modified())
        .or_else(|_| path.metadata().and_then(|meta| meta.modified()))
        .unwrap_or(UNIX_EPOCH)
}

fn collect_child_worktrees(dir: &Path, depth: u32, grant: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let child = entry.path();
        if child
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| {
                name == ".git"
                    || is_hidden_work_dir(name)
                    || (dir == grant && archives::is_archives_dir_name(name))
            })
        {
            continue;
        }
        if !child.is_dir() {
            continue;
        }
        let Ok(canon) = fs::canonicalize(&child) else {
            continue;
        };
        if !path_is_under_grant(grant, &canon) {
            continue;
        }
        if is_worktree_dir(&canon) {
            out.push(canon);
            continue;
        }
        if depth > 1 {
            collect_child_worktrees(&canon, depth - 1, grant, out);
        }
    }
}

/// Resolve `path` then refuse it (and a gitdir file target) if it leaves `root`.
pub fn open_from_library(root: &Path, path: &Path) -> Result<PathBuf, LibraryError> {
    let resolved = git::resolve_git_worktree(path)?;
    if !path_is_under_grant(root, &resolved) {
        return Err(LibraryError::outside_grant());
    }
    if let Some(target) = git::worktree_gitdir_target(&resolved)? {
        if !path_is_under_grant(root, &target) {
            return Err(LibraryError::outside_grant());
        }
    }
    Ok(resolved)
}

/// Initiate Git under the grant. Refuses paths outside the grant and paths
/// that are already worktrees. Uses [`git::init_repository`].
pub fn init_from_library(
    root: &Path,
    path: &Path,
    name: &str,
    email: &str,
) -> Result<PathBuf, LibraryError> {
    if !path_is_under_grant(root, path) {
        return Err(LibraryError::outside_grant());
    }
    if is_worktree_dir(path) {
        return Err(LibraryError::already_repo());
    }
    Ok(git::init_repository(path, name, email)?)
}

/// First-level folder name under the grant (T9). Rejects `..`, separators, and
/// empty names so a clone dest cannot walk out of the projects folder.
#[must_use]
pub fn is_clone_folder_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

/// `{grant}/{name}` for a clone that does not yet exist (T9).
///
/// `grant` must canonicalize. `name` is a single folder component. Existing
/// dest (worktree or not) is refused. A name that would escape is refused.
pub fn resolve_clone_destination(grant: &Path, name: &str) -> Result<PathBuf, LibraryError> {
    if !is_clone_folder_name(name) {
        return Err(LibraryError::outside_grant());
    }
    let grant = fs::canonicalize(grant).map_err(|_| LibraryError::outside_grant())?;
    let dest = grant.join(name);
    if dest.exists() {
        let canon = fs::canonicalize(&dest).map_err(|_| LibraryError::outside_grant())?;
        if !path_is_under_grant(&grant, &canon) {
            return Err(LibraryError::outside_grant());
        }
        if is_worktree_dir(&canon) {
            return Err(LibraryError::already_repo());
        }
        return Err(LibraryError::dest_exists());
    }
    if dest.parent() != Some(grant.as_path()) {
        return Err(LibraryError::outside_grant());
    }
    Ok(dest)
}

/// One new folder directly under the projects grant.
///
/// Trims `name`. Refuses an empty name, `.`, `..`, `.git`, `.git-mgr`,
/// separators, control characters, a path that is not a single child of the
/// canonical grant, and a destination that already exists.
pub fn create_repository_folder(grant: &Path, name: &str) -> Result<PathBuf, LibraryError> {
    let name = name.trim();
    if !repository_folder_name_ok(name) {
        return Err(LibraryError::invalid_name());
    }
    let grant = fs::canonicalize(grant).map_err(|_| LibraryError::outside_grant())?;
    let dest = grant.join(name);
    if dest.parent() != Some(grant.as_path()) {
        return Err(LibraryError::outside_grant());
    }
    if dest.symlink_metadata().is_ok() {
        return Err(LibraryError::dest_exists());
    }
    fs::create_dir(&dest).map_err(|err| LibraryError {
        message: err.to_string(),
    })?;
    Ok(dest)
}

/// Single folder component safe to create under the projects grant.
#[must_use]
pub fn repository_folder_name_ok(name: &str) -> bool {
    if name.is_empty() || name == "." || name == ".." || name == ".git" || name == mgr::GIT_MGR_DIR
    {
        return false;
    }
    if name
        .chars()
        .any(|c| c.is_control() || c == '/' || c == '\\')
    {
        return false;
    }
    let mut components = Path::new(name).components();
    matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
}

/// Local library badge. Never fetch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NeedsWorkHint {
    Clean,
    Dirty,
    Conflicted,
    Detached,
    Unborn,
}

impl NeedsWorkHint {
    /// Unborn wins over all. Conflicted wins over dirty. Dirty wins over
    /// detached. Clean detached stays [`Self::Detached`].
    #[must_use]
    pub fn from_status(status: &git::WorktreeStatus) -> Self {
        if status.unborn {
            Self::Unborn
        } else if status.has_conflicts() {
            Self::Conflicted
        } else if !status.is_clean() {
            Self::Dirty
        } else if status.detached {
            Self::Detached
        } else {
            Self::Clean
        }
    }

    #[must_use]
    pub fn caption(self) -> &'static str {
        match self {
            Self::Clean => "Clean",
            Self::Dirty => "Uncommitted changes",
            Self::Conflicted => "Conflicts",
            Self::Detached => "Detached HEAD",
            Self::Unborn => "No commits yet",
        }
    }

    /// Stable key for `.git-mgr/library.json`.
    #[must_use]
    pub fn cache_key(self) -> &'static str {
        match self {
            Self::Clean => "clean",
            Self::Dirty => "dirty",
            Self::Conflicted => "conflicted",
            Self::Detached => "detached",
            Self::Unborn => "unborn",
        }
    }

    /// Inverse of [Self::cache_key]. Unknown keys are `None`.
    #[must_use]
    pub fn from_cache_key(key: &str) -> Option<Self> {
        match key.trim() {
            "clean" => Some(Self::Clean),
            "dirty" => Some(Self::Dirty),
            "conflicted" => Some(Self::Conflicted),
            "detached" => Some(Self::Detached),
            "unborn" => Some(Self::Unborn),
            _ => None,
        }
    }

    /// Adwaita symbolic for the Ctrl+O row suffix.
    #[must_use]
    pub fn icon_name(self) -> &'static str {
        match self {
            Self::Clean | Self::Detached => "selection-mode-symbolic",
            Self::Dirty | Self::Conflicted => "help-about-symbolic",
            Self::Unborn => "mail-mark-junk-symbolic",
        }
    }

    /// Adwaita color class: green clean, yellow uncommitted, red no commits.
    #[must_use]
    pub fn color_class(self) -> &'static str {
        match self {
            Self::Clean | Self::Detached => "success",
            Self::Dirty | Self::Conflicted => "warning",
            Self::Unborn => "error",
        }
    }
}

/// Paint and watch when the library **row** is on screen.
///
/// Status icons start hidden, so GTK never maps them until after paint.
/// Gating on `icon_mapped` leaves every row blank.
#[must_use]
pub fn library_status_should_update(row_mapped: bool, _icon_mapped: bool) -> bool {
    row_mapped
}

/// `load_status` only. Returns `None` if the path is not a readable repo.
///
/// A linked clone cannot commit. Files absent from its saved source tree do
/// not count, so the repository list and Repository Center keep the clean icon.
#[must_use]
pub fn needs_work_hint(path: &Path) -> Option<NeedsWorkHint> {
    git::load_status(path)
        .ok()
        .map(|status| library_work_hint(path, &status))
}

/// A path counts toward commit chrome. On a linked clone, a file absent from
/// the source snapshot does not. `owned` is `None` for every other repository.
#[must_use]
pub fn entry_counts_as_commit(
    path: &str,
    renamed_from: Option<&str>,
    owned: Option<&std::collections::BTreeSet<String>>,
) -> bool {
    let Some(owned) = owned else {
        return true;
    };
    owned.contains(path) || renamed_from.is_some_and(|from| owned.contains(from))
}

/// Work-state icon for one already loaded status.
///
/// Local-only paths on a linked clone are omitted. An ordinary repository,
/// a detached clone, and a source-owned edit keep [`NeedsWorkHint::from_status`].
#[must_use]
pub fn library_work_hint(path: &Path, status: &git::WorktreeStatus) -> NeedsWorkHint {
    let Some(owned) = git::source_owned_paths(path).ok().flatten() else {
        return NeedsWorkHint::from_status(status);
    };
    let mut visible = status.clone();
    visible
        .entries
        .retain(|entry| owned.contains(entry.path.as_str()));
    NeedsWorkHint::from_status(&visible)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn local_only_paths_do_not_count_as_commits() {
        let mut owned = std::collections::BTreeSet::new();
        owned.insert("src/app.rs".to_string());
        assert!(entry_counts_as_commit("src/app.rs", None, Some(&owned)));
        assert!(entry_counts_as_commit(
            "src/app-new.rs",
            Some("src/app.rs"),
            Some(&owned)
        ));
        assert!(
            !entry_counts_as_commit("crates/gpu/tests/it/fallback.rs", None, Some(&owned)),
            "a file absent from the source snapshot is not a commit"
        );
        assert!(entry_counts_as_commit(
            "crates/gpu/tests/it/fallback.rs",
            None,
            None
        ));
    }

    fn unique_dir() -> PathBuf {
        std::env::temp_dir().join(format!(
            "git-manager-lib-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ))
    }

    fn init_repo(dir: &Path) {
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        git2::Repository::init_opts(dir, &opts).expect("init");
    }

    fn same_canon(left: &Path, right: &Path) -> bool {
        left.canonicalize().ok() == right.canonicalize().ok()
    }

    fn list_contains(list: &WorktreeList, path: &Path) -> bool {
        list.paths.iter().any(|entry| same_canon(entry, path))
    }

    #[test]
    fn path_is_under_grant_accepts_self_and_child() {
        let tmp = unique_dir();
        let child = tmp.join("app");
        std::fs::create_dir_all(&child).expect("dirs");
        assert!(path_is_under_grant(&tmp, &tmp));
        assert!(path_is_under_grant(&tmp, &child));
        assert!(!path_is_under_grant(&tmp, Path::new("/tmp")));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn path_is_under_grant_rejects_parent_escape() {
        let tmp = unique_dir();
        std::fs::create_dir_all(&tmp).expect("dir");
        let escaped = tmp.join("..").join(".ssh");
        assert!(!path_is_under_grant(&tmp, &escaped));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn list_child_worktree_omits_plain_and_git_dir_row() {
        let grant = unique_dir();
        let app = grant.join("app");
        let plain = grant.join("notes");
        std::fs::create_dir_all(&plain).expect("plain");
        init_repo(&app);
        let list = list_worktrees_under(&grant, 1);
        assert!(list_contains(&list, &app));
        assert!(!list_contains(&list, &plain));
        assert!(!list_contains(&list, &app.join(".git")));
        assert!(!list.truncated);
        let _ = std::fs::remove_dir_all(&grant);
    }

    #[test]
    fn list_depth_one_omits_nested_repo() {
        let grant = unique_dir();
        let nested = grant.join("a").join("repo");
        std::fs::create_dir_all(nested.parent().expect("parent")).expect("a");
        init_repo(&nested);
        let at_grant = list_worktrees_under(&grant, 1);
        assert!(!list_contains(&at_grant, &nested));
        let at_a = list_worktrees_under(&grant.join("a"), 1);
        assert!(list_contains(&at_a, &nested));
        let _ = std::fs::remove_dir_all(&grant);
    }

    #[test]
    fn list_omits_symlink_outside_grant() {
        let grant = unique_dir();
        std::fs::create_dir_all(&grant).expect("grant");
        let outside = unique_dir();
        init_repo(&outside);
        let link = grant.join("out");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &link).expect("symlink");
        let list = list_worktrees_under(&grant, 1);
        assert!(!list_contains(&list, &outside));
        assert!(!list.paths.iter().any(|path| same_canon(path, &link)));
        let _ = std::fs::remove_dir_all(&grant);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn list_includes_grant_when_it_is_a_worktree() {
        let grant = unique_dir();
        std::fs::create_dir_all(&grant).expect("grant");
        init_repo(&grant);
        let list = list_worktrees_under(&grant, 1);
        assert_eq!(list.paths.len(), 1);
        assert!(list_contains(&list, &grant));
        let _ = std::fs::remove_dir_all(&grant);
    }

    #[test]
    fn gitdir_pointing_outside_is_listed_but_open_fails() {
        let grant = unique_dir();
        let child = grant.join("linked");
        std::fs::create_dir_all(&child).expect("child");
        let outside = unique_dir();
        init_repo(&outside);
        let gitdir = format!("gitdir: {}\n", outside.join(".git").display());
        std::fs::write(child.join(".git"), gitdir).expect("gitdir file");
        let list = list_worktrees_under(&grant, 1);
        assert!(list_contains(&list, &child));
        let err = open_from_library(&grant, &child).expect_err("jail");
        assert!(err.to_string().contains("outside"));
        let _ = std::fs::remove_dir_all(&grant);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn open_from_library_accepts_child_worktree() {
        let grant = unique_dir();
        let app = grant.join("app");
        std::fs::create_dir_all(grant.join("plain")).expect("plain");
        init_repo(&app);
        let opened = open_from_library(&grant, &app).expect("open");
        assert!(same_canon(&opened, &app));
        let _ = std::fs::remove_dir_all(&grant);
    }

    fn commit_file(repo: &git2::Repository, name: &str, content: &str, message: &str) -> git2::Oid {
        let workdir = repo.workdir().expect("workdir");
        std::fs::write(workdir.join(name), content).expect("write");
        let mut index = repo.index().expect("index");
        index.add_path(Path::new(name)).expect("stage");
        index.write().expect("write index");
        let tree_id = index.write_tree().expect("tree");
        let tree = repo.find_tree(tree_id).expect("find tree");
        let sig = git2::Signature::now("P3 Tester", "p3@example.test").expect("sig");
        let parent = repo.head().ok().and_then(|head| head.peel_to_commit().ok());
        let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parents)
            .expect("commit")
    }

    #[test]
    fn needs_work_hint_unborn_clean_dirty_detached() {
        let dir = unique_dir();
        std::fs::create_dir_all(&dir).expect("dir");
        let repo = {
            let mut opts = git2::RepositoryInitOptions::new();
            opts.external_template(false);
            opts.initial_head("main");
            git2::Repository::init_opts(&dir, &opts).expect("init")
        };
        assert_eq!(needs_work_hint(&dir), Some(NeedsWorkHint::Unborn));
        let oid = commit_file(&repo, "note.txt", "one\n", "first");
        assert_eq!(needs_work_hint(&dir), Some(NeedsWorkHint::Clean));
        std::fs::write(dir.join("note.txt"), "two\n").expect("dirty");
        assert_eq!(needs_work_hint(&dir), Some(NeedsWorkHint::Dirty));
        repo.set_head_detached(oid).expect("detach");
        assert_eq!(
            needs_work_hint(&dir),
            Some(NeedsWorkHint::Dirty),
            "uncommitted work wins over detached HEAD"
        );
        std::fs::write(dir.join("note.txt"), "one\n").expect("restore");
        assert_eq!(needs_work_hint(&dir), Some(NeedsWorkHint::Detached));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn linked_clone_local_files_keep_the_clean_status_icon() {
        let dir = unique_dir();
        std::fs::create_dir_all(&dir).expect("dir");
        let repo = {
            let mut opts = git2::RepositoryInitOptions::new();
            opts.external_template(false);
            opts.initial_head("main");
            git2::Repository::init_opts(&dir, &opts).expect("init")
        };
        commit_file(&repo, "note.txt", "one\n", "first");
        std::fs::write(dir.join("local.txt"), "keep\n").expect("local");
        assert_eq!(
            needs_work_hint(&dir),
            Some(NeedsWorkHint::Dirty),
            "an ordinary repository still counts an added file"
        );
        crate::worktree::clone_record::record_clone(
            &dir,
            &crate::worktree::clone_record::CloneRecord {
                source: crate::github::GithubRepoRef {
                    owner: "acme".into(),
                    name: "notes".into(),
                },
                about: None,
                stars: None,
            },
        )
        .expect("record");
        let hint = needs_work_hint(&dir).expect("hint");
        assert_eq!(hint, NeedsWorkHint::Clean);
        assert_eq!(hint.icon_name(), "selection-mode-symbolic");
        assert_eq!(hint.caption(), "Clean");
        assert_eq!(hint.color_class(), "success");
        std::fs::write(dir.join("note.txt"), "edited\n").expect("source edit");
        assert_eq!(
            needs_work_hint(&dir),
            Some(NeedsWorkHint::Dirty),
            "a source-file edit still counts"
        );
        std::fs::write(dir.join("note.txt"), "one\n").expect("restore");
        crate::worktree::clone_record::detach_clone_source(&dir).expect("detach");
        assert_eq!(
            needs_work_hint(&dir),
            Some(NeedsWorkHint::Dirty),
            "detach counts the added file again"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn worktree_status(
        unborn: bool,
        detached: bool,
        entries: Vec<git::StatusEntry>,
    ) -> git::WorktreeStatus {
        git::WorktreeStatus {
            entries,
            branch: None,
            detached,
            unborn,
            disk_stamps: Vec::new(),
        }
    }

    fn dirty_entry() -> git::StatusEntry {
        git::StatusEntry {
            path: "a.txt".into(),
            staged: None,
            unstaged: Some(git::StatusKind::Modified),
            renamed_from: None,
        }
    }

    fn conflict_entry() -> git::StatusEntry {
        git::StatusEntry {
            path: "a.txt".into(),
            staged: Some(git::StatusKind::Conflicted),
            unstaged: Some(git::StatusKind::Conflicted),
            renamed_from: None,
        }
    }

    #[test]
    fn needs_work_hint_icons_and_colors() {
        let cases = [
            (
                NeedsWorkHint::Clean,
                "selection-mode-symbolic",
                "success",
                "Clean",
            ),
            (
                NeedsWorkHint::Detached,
                "selection-mode-symbolic",
                "success",
                "Detached HEAD",
            ),
            (
                NeedsWorkHint::Dirty,
                "help-about-symbolic",
                "warning",
                "Uncommitted changes",
            ),
            (
                NeedsWorkHint::Conflicted,
                "help-about-symbolic",
                "warning",
                "Conflicts",
            ),
            (
                NeedsWorkHint::Unborn,
                "mail-mark-junk-symbolic",
                "error",
                "No commits yet",
            ),
        ];
        for (hint, icon, color, caption) in cases {
            assert_eq!(hint.icon_name(), icon);
            assert_eq!(hint.color_class(), color);
            assert_eq!(hint.caption(), caption);
        }
        assert_eq!(
            NeedsWorkHint::from_status(&worktree_status(true, false, vec![dirty_entry()])),
            NeedsWorkHint::Unborn
        );
        assert_eq!(
            NeedsWorkHint::from_status(&worktree_status(false, true, vec![conflict_entry()])),
            NeedsWorkHint::Conflicted
        );
        assert_eq!(
            NeedsWorkHint::from_status(&worktree_status(false, true, vec![dirty_entry()])),
            NeedsWorkHint::Dirty
        );
        assert_eq!(
            NeedsWorkHint::from_status(&worktree_status(false, true, Vec::new())),
            NeedsWorkHint::Detached
        );
        assert_eq!(
            NeedsWorkHint::from_status(&worktree_status(false, false, Vec::new())),
            NeedsWorkHint::Clean
        );
    }

    #[test]
    fn library_status_updates_when_row_mapped_even_if_icon_hidden() {
        assert!(
            library_status_should_update(true, false),
            "hidden suffix icons are not GTK-mapped; a mapped row must still paint"
        );
        assert!(library_status_should_update(true, true));
        assert!(!library_status_should_update(false, false));
        assert!(
            !library_status_should_update(false, true),
            "an unmapped row stays skipped even if a leftover icon is mapped"
        );
    }

    #[test]
    fn library_status_icons_are_vendored() {
        let icons = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/icons/Adwaita");
        for name in [
            "library/selection-mode-symbolic.svg",
            "library/help-about-symbolic.svg",
            "library/mail-mark-junk-symbolic.svg",
            "github/mail-reply-sender-symbolic.svg",
            "edit/edit-clear-all-symbolic.svg",
            "document/document-revert-rtl-symbolic.svg",
            "document/document-revert-symbolic.svg",
        ] {
            let path = icons.join(name);
            assert!(path.is_file(), "vendored icon missing: {}", path.display());
        }
    }

    #[test]
    fn needs_work_hint_conflicted_wins_over_dirty() {
        let dir = unique_dir();
        std::fs::create_dir_all(&dir).expect("dir");
        let repo = {
            let mut opts = git2::RepositoryInitOptions::new();
            opts.external_template(false);
            opts.initial_head("main");
            git2::Repository::init_opts(&dir, &opts).expect("init")
        };
        let base = commit_file(&repo, "alpha.txt", "base\n", "base");
        let base_commit = repo.find_commit(base).expect("base");
        repo.branch("topic", &base_commit, false).expect("topic");
        drop(base_commit);
        repo.set_head("refs/heads/topic").expect("topic head");
        let mut checkout = git2::build::CheckoutBuilder::new();
        checkout.force().disable_filters(true);
        repo.checkout_head(Some(&mut checkout)).expect("topic tree");
        commit_file(&repo, "alpha.txt", "theirs\n", "theirs");
        let theirs = repo
            .head()
            .expect("topic")
            .peel_to_commit()
            .expect("c")
            .id();
        repo.set_head("refs/heads/main").expect("main head");
        checkout.force().disable_filters(true);
        repo.checkout_head(Some(&mut checkout)).expect("ours tree");
        commit_file(&repo, "alpha.txt", "ours\n", "ours");
        let annotated = repo.find_annotated_commit(theirs).expect("annotated");
        let mut merge_checkout = git2::build::CheckoutBuilder::new();
        merge_checkout
            .allow_conflicts(true)
            .conflict_style_merge(true)
            .disable_filters(true);
        repo.merge(&[&annotated], None, Some(&mut merge_checkout))
            .expect("merge");
        drop(annotated);
        assert_eq!(needs_work_hint(&dir), Some(NeedsWorkHint::Conflicted));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn set_git_mtime(worktree: &Path, secs: u64) {
        let git = worktree.join(".git");
        let time = UNIX_EPOCH + std::time::Duration::from_secs(secs);
        std::fs::File::open(&git)
            .expect("open .git")
            .set_modified(time)
            .expect("mtime");
    }

    #[test]
    fn order_worktrees_opened_then_mtime() {
        let grant = unique_dir();
        let older = grant.join("aaa");
        let opened = grant.join("bbb");
        let newer = grant.join("ccc");
        std::fs::create_dir_all(&grant).expect("grant");
        init_repo(&older);
        init_repo(&opened);
        init_repo(&newer);
        set_git_mtime(&older, 1_000);
        set_git_mtime(&opened, 500);
        set_git_mtime(&newer, 2_000);
        let opened_store = vec![opened.to_string_lossy().into_owned()];
        let listed = list_worktrees_ordered(&grant, 1, &opened_store);
        assert_eq!(listed.paths.len(), 3);
        assert!(same_canon(&listed.paths[0], &opened));
        assert!(same_canon(&listed.paths[1], &newer));
        assert!(same_canon(&listed.paths[2], &older));
        let _ = std::fs::remove_dir_all(&grant);
    }

    #[test]
    fn order_worktrees_mtime_when_not_opened() {
        let grant = unique_dir();
        let older = grant.join("aaa");
        let newer = grant.join("zzz");
        std::fs::create_dir_all(&grant).expect("grant");
        init_repo(&older);
        init_repo(&newer);
        set_git_mtime(&older, 1_000);
        set_git_mtime(&newer, 2_000);
        let listed = list_worktrees_under(&grant, 1);
        assert_eq!(listed.paths.len(), 2);
        assert!(same_canon(&listed.paths[0], &newer));
        assert!(same_canon(&listed.paths[1], &older));
        let _ = std::fs::remove_dir_all(&grant);
    }

    #[test]
    fn list_plain_dirs_includes_first_level_and_omits_worktree() {
        let grant = unique_dir();
        let app = grant.join("app");
        let notes = grant.join("notes");
        std::fs::create_dir_all(&notes).expect("plain");
        init_repo(&app);
        let folders = list_plain_dirs_under(&grant);
        assert!(list_contains(&folders, &notes));
        assert!(!list_contains(&folders, &app));
        assert!(!list_contains(&folders, &app.join(".git")));
        assert!(!folders.truncated);
        let repos = list_worktrees_under(&grant, 1);
        assert!(list_contains(&repos, &app));
        assert!(!list_contains(&repos, &notes));
        let _ = std::fs::remove_dir_all(&grant);
    }

    #[test]
    fn list_plain_dirs_lists_parent_of_nested_repo() {
        let grant = unique_dir();
        let nested = grant.join("a").join("repo");
        std::fs::create_dir_all(nested.parent().expect("parent")).expect("a");
        init_repo(&nested);
        let folders = list_plain_dirs_under(&grant);
        assert!(list_contains(&folders, &grant.join("a")));
        assert!(!list_contains(&folders, &nested));
        let at_grant = list_worktrees_under(&grant, 1);
        assert!(!list_contains(&at_grant, &nested));
        let _ = std::fs::remove_dir_all(&grant);
    }

    #[test]
    fn list_plain_dirs_omits_symlink_outside_grant() {
        let grant = unique_dir();
        std::fs::create_dir_all(&grant).expect("grant");
        let outside = unique_dir();
        std::fs::create_dir_all(&outside).expect("outside");
        let link = grant.join("out");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &link).expect("symlink");
        let folders = list_plain_dirs_under(&grant);
        assert!(!list_contains(&folders, &outside));
        assert!(!folders.paths.iter().any(|path| same_canon(path, &link)));
        let _ = std::fs::remove_dir_all(&grant);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn list_plain_dirs_omits_grant_when_it_is_a_worktree() {
        let grant = unique_dir();
        std::fs::create_dir_all(&grant).expect("grant");
        init_repo(&grant);
        let folders = list_plain_dirs_under(&grant);
        assert!(!list_contains(&folders, &grant));
        assert!(folders.paths.is_empty());
        let _ = std::fs::remove_dir_all(&grant);
    }

    #[test]
    fn picker_nav_sections_repos_then_folders_then_choose() {
        assert_eq!(
            picker_nav_sections(true, true, true),
            vec![
                PickerNavSection::Repositories,
                PickerNavSection::Folders,
                PickerNavSection::ChangeFolder,
            ]
        );
        assert_eq!(
            picker_nav_sections(false, true, true),
            vec![PickerNavSection::Folders, PickerNavSection::ChangeFolder,]
        );
        assert_eq!(
            picker_nav_sections(true, false, true),
            vec![
                PickerNavSection::Repositories,
                PickerNavSection::ChangeFolder,
            ]
        );
        assert_eq!(picker_nav_sections(false, false, false), Vec::new());
    }

    #[test]
    fn t9_picker_nav_sections_has_no_github_overlay() {
        assert_eq!(
            picker_nav_sections(true, true, true),
            vec![
                PickerNavSection::Repositories,
                PickerNavSection::Folders,
                PickerNavSection::ChangeFolder,
            ]
        );
        assert_eq!(
            picker_nav_sections(false, false, true),
            vec![PickerNavSection::ChangeFolder,]
        );
    }

    #[test]
    fn init_from_library_jails_and_refuses_worktree() {
        let grant = unique_dir();
        let plain = grant.join("notes");
        let app = grant.join("app");
        std::fs::create_dir_all(&plain).expect("plain");
        init_repo(&app);
        let outside = unique_dir();
        std::fs::create_dir_all(&outside).expect("out");
        let err = init_from_library(&grant, &outside, "Ada", "ada@example.test").expect_err("jail");
        assert!(err.to_string().contains("outside"));
        let err = init_from_library(&grant, &app, "Ada", "ada@example.test").expect_err("exists");
        assert!(err.to_string().contains("already"));
        let opened = init_from_library(&grant, &plain, "Ada", "ada@example.test").expect("init");
        assert!(same_canon(&opened, &plain));
        assert!(is_worktree_dir(&plain));
        let _ = std::fs::remove_dir_all(&grant);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn t9_clone_destination_stays_under_grant() {
        let grant = unique_dir();
        std::fs::create_dir_all(&grant).expect("grant");
        let dest = resolve_clone_destination(&grant, "app").expect("dest");
        assert_eq!(dest, grant.canonicalize().expect("canon").join("app"));
        assert!(is_clone_folder_name("app"));
        assert!(is_clone_folder_name("git-manager"));
        assert!(!is_clone_folder_name(""));
        assert!(!is_clone_folder_name(".."));
        assert!(!is_clone_folder_name("."));
        assert!(!is_clone_folder_name("a/b"));
        assert!(!is_clone_folder_name("../escape"));
        assert!(resolve_clone_destination(&grant, "..").is_err());
        assert!(resolve_clone_destination(&grant, "a/b").is_err());
        let existing = grant.join("notes");
        std::fs::create_dir_all(&existing).expect("notes");
        let err = resolve_clone_destination(&grant, "notes").expect_err("exists");
        assert!(err.to_string().contains("exists"));
        init_repo(&grant.join("repo"));
        let err = resolve_clone_destination(&grant, "repo").expect_err("repo");
        assert!(err.to_string().contains("already"));
        let _ = std::fs::remove_dir_all(&grant);
    }

    #[test]
    fn create_repository_folder_then_init_stays_under_grant() {
        let grant = unique_dir();
        std::fs::create_dir_all(&grant).expect("grant");
        let dest = create_repository_folder(&grant, " My Repo ").expect("create");
        let grant = grant.canonicalize().expect("canon");
        assert_eq!(dest.parent(), Some(grant.as_path()));
        assert!(dest.is_dir());
        assert!(repository_folder_name_ok("笔记"));
        assert!(!repository_folder_name_ok(""));
        assert!(!repository_folder_name_ok("."));
        assert!(!repository_folder_name_ok(".."));
        assert!(!repository_folder_name_ok(".git"));
        assert!(!repository_folder_name_ok(".git-mgr"));
        assert!(!repository_folder_name_ok("a/b"));
        assert!(!repository_folder_name_ok("../escape"));
        assert!(!repository_folder_name_ok("a\nb"));
        assert!(create_repository_folder(&grant, "../escape").is_err());
        assert!(create_repository_folder(&grant, ".git").is_err());
        assert!(create_repository_folder(&grant, ".git-mgr").is_err());
        assert!(create_repository_folder(&grant, " ").is_err());
        let again = create_repository_folder(&grant, "My Repo").expect_err("exists");
        assert!(again.to_string().contains("exists"));
        let opened = init_from_library(&grant, &dest, "Ada", "ada@example.test").expect("init");
        assert!(is_worktree_dir(&opened));
        let _ = std::fs::remove_dir_all(&grant);
    }
}
