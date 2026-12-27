//! Explicit source replacement. Recovery is preservation/manual, never replay.

use super::remote::FetchObservation;
use super::repair_journal::{open_at, private_dir, read_file, root};
use crate::worktree::clone_record::{self, CloneState};
use git2::{Oid, Repository};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

const FILE_LIMIT: u64 = 64 * 1024 * 1024;
const TOTAL_LIMIT: usize = 512 * 1024 * 1024;
const ENTRY_LIMIT: usize = 16_384;

fn error(message: impl std::fmt::Display) -> git2::Error {
    git2::Error::from_str(&message.to_string())
}

fn directory(dir: &File, name: &str) -> Result<File, git2::Error> {
    open_at(
        dir,
        name,
        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW,
        0,
    )
    .map_err(error)
}

fn valid_component(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.eq_ignore_ascii_case(".git")
        && !name.contains(['/', '\\', '\0'])
        && !name.chars().any(char::is_control)
}

fn scan_disk(workdir: &Path) -> Result<BTreeMap<String, DiskFile>, git2::Error> {
    use std::os::unix::fs::OpenOptionsExt;
    let root = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(workdir)
        .map_err(error)?;
    let mut files = BTreeMap::new();
    let mut pending = vec![(String::new(), root)];
    let mut entries = 0;
    let mut total = 0;
    while let Some((prefix, dir)) = pending.pop() {
        for item in
            std::fs::read_dir(format!("/proc/self/fd/{}", dir.as_raw_fd())).map_err(error)?
        {
            let item = item.map_err(error)?;
            let name = item
                .file_name()
                .into_string()
                .map_err(|_| error("non-UTF8 path is unsupported"))?;
            if prefix.is_empty() && name == ".git" {
                continue;
            }
            if !valid_component(&name) {
                return Err(error(format!("unsupported path: {prefix}{name}")));
            }
            entries += 1;
            let path = format!("{prefix}{name}");
            if entries > ENTRY_LIMIT || path.len() > 4096 || path.matches('/').count() > 64 {
                return Err(error("source comparison exceeds file/path limits"));
            }
            let metadata = item.metadata().map_err(error)?;
            // DirEntry::metadata does not follow symlinks.
            if metadata.is_dir() {
                pending.push((format!("{path}/"), directory(&dir, &name)?));
            } else if metadata.is_file() && metadata.nlink() == 1 {
                let bytes = read_file(&dir, &name, FILE_LIMIT, false)
                    .map_err(error)?
                    .ok_or_else(|| error("missing file"))?;
                total += bytes.len();
                if total > TOTAL_LIMIT {
                    return Err(error("source comparison exceeds byte limit"));
                }
                files.insert(
                    path,
                    DiskFile {
                        bytes,
                        mode: metadata.mode() & 0o777,
                    },
                );
            } else {
                return Err(error(format!("unsupported file type or hard link: {path}")));
            }
        }
    }
    Ok(files)
}

fn target_files(
    repo: &Repository,
    target: Oid,
) -> Result<BTreeMap<String, (Oid, u32)>, git2::Error> {
    let tree = repo.find_commit(target)?.tree()?;
    if !super::divergence::target_tree_is_readable(repo, &tree)? {
        return Err(error(
            "source contains unsupported, missing or oversized objects",
        ));
    }
    let mut result = BTreeMap::new();
    let mut pending = vec![(String::new(), tree.id())];
    while let Some((prefix, oid)) = pending.pop() {
        if prefix.len() > 4096 || prefix.matches('/').count() > 64 {
            return Err(error("source path limit exceeded"));
        }
        for entry in &repo.find_tree(oid)? {
            let name = entry
                .name()
                .filter(|name| valid_component(name))
                .ok_or_else(|| error("unsupported source path"))?;
            let path = format!("{prefix}{name}");
            if entry.kind() == Some(git2::ObjectType::Tree) {
                pending.push((format!("{path}/"), entry.id()));
            } else {
                result.insert(path, (entry.id(), entry.filemode() as u32 & 0o777));
            }
        }
    }
    Ok(result)
}

/// A stored depth keeps the shallow file after Detach. Restore runs while the
/// link is still off, so the check follows the recorded depth, not the link.
fn recorded_depth_allows_shallow(repo: &Repository) -> bool {
    repo.workdir().is_some_and(|dir| {
        clone_record::read_clone_state(dir).is_some_and(|state| state.depth.is_some())
    })
}

fn require_supported(repo: &Repository) -> Result<(), git2::Error> {
    let depth_limited = recorded_depth_allows_shallow(repo);
    if repo.is_bare()
        || repo.is_worktree()
        || (repo.is_shallow() && !depth_limited)
        || repo.state() != git2::RepositoryState::Clean
    {
        return Err(error("source replacement requires a complete ordinary worktree without an active Git operation"));
    }
    let config = repo.config()?;
    let mut partial = false;
    config
        .entries(Some(
            r"^(extensions\.partialclone|remote\..*\.(promisor|partialclonefilter))$",
        ))?
        .for_each(|_| partial = true)?;
    if partial {
        return Err(error("partial or promisor repositories are unsupported"));
    }
    if depth_limited {
        super::divergence::validate_backup_objects_allowing_recorded_depth(repo)?;
    } else {
        super::validate_backup_objects(repo)?;
    }
    for key in ["core.sparseCheckout", "extensions.worktreeConfig"] {
        match config.get_bool(key) {
            Ok(true) => return Err(error(format!("unsupported configuration: {key}"))),
            Ok(false) => {}
            Err(err) if err.code() == git2::ErrorCode::NotFound => {}
            Err(err) => return Err(err),
        }
    }
    match config.get_string("core.autocrlf") {
        Ok(value)
            if !matches!(
                value.to_ascii_lowercase().as_str(),
                "false" | "no" | "off" | "0"
            ) =>
        {
            return Err(error("automatic line ending conversion is unsupported"))
        }
        Ok(_) => {}
        Err(err) if err.code() == git2::ErrorCode::NotFound => {}
        Err(err) => return Err(err),
    }
    if !super::divergence::supported_repair_index(repo)? {
        return Err(error("unsupported index format or extensions"));
    }
    let index = repo.index()?;
    if index.has_conflicts()
        || index.iter().any(|e| {
            e.flags & 0x8000 != 0
                || e.flags_extended != 0
                || !matches!(e.mode, 0o100644 | 0o100755)
                || !std::str::from_utf8(&e.path)
                    .is_ok_and(|path| path.split('/').all(valid_component))
        })
    {
        return Err(error(
            "index conflicts, special files or unsupported flags block source replacement",
        ));
    }
    Ok(())
}

pub(crate) fn require_unchanged_clone_baseline(
    repo: &Repository,
    base: Oid,
) -> Result<(), git2::Error> {
    require_supported(repo)?;
    let expected = target_files(repo, base)?;
    let unchanged = repo.head()?.target() == Some(base)
        && changed_index_paths(&repo.index()?, &expected)?.is_empty();
    let workdir = repo.workdir().ok_or_else(|| error("missing worktree"))?;
    let files = scan_disk(workdir)?;
    let matches = expected.iter().all(|(path, (oid, mode))| {
        files.get(path).is_some_and(|file| {
            file.mode & 0o111 == mode & 0o111
                && Oid::hash_object(git2::ObjectType::Blob, &file.bytes).ok() == Some(*oid)
        })
    });
    if !unchanged || !matches {
        return Err(error("Restore Link refused: independent history or staged/worktree edits differ from the saved source baseline. Keep this copy detached and clone the source separately."));
    }
    Ok(())
}

fn changed_index_paths(
    index: &git2::Index,
    expected: &BTreeMap<String, (Oid, u32)>,
) -> Result<Vec<String>, git2::Error> {
    let mut remaining = expected.clone();
    let mut changed = std::collections::BTreeSet::new();
    for entry in index.iter() {
        let path = std::str::from_utf8(&entry.path).map_err(error)?;
        if remaining.remove(path) != Some((entry.id, entry.mode & 0o777)) {
            changed.insert(path.to_owned());
        }
    }
    changed.extend(remaining.into_keys());
    Ok(changed.into_iter().collect())
}

pub(super) const PENDING: &str = "source-update.json";

pub(crate) fn source_owned_paths(
    workdir: &Path,
) -> Result<Option<std::collections::BTreeSet<String>>, git2::Error> {
    let Some(state) = clone_record::read_clone_state_checked(workdir)?.filter(|s| s.linked) else {
        return Ok(None);
    };
    let Some(base) = state.base else {
        return Ok(None);
    };
    let repo = super::open_repository(workdir)?;
    let mut paths = std::collections::BTreeSet::new();
    let mut pending = vec![(String::new(), repo.find_commit(base)?.tree_id())];
    while let Some((prefix, oid)) = pending.pop() {
        if prefix.len() > 4096 || prefix.matches('/').count() > 64 {
            return Err(error("source path limit exceeded"));
        }
        for entry in &repo.find_tree(oid)? {
            let name = entry
                .name()
                .filter(|s| valid_component(s))
                .ok_or_else(|| error("unsupported source path"))?;
            let path = format!("{prefix}{name}");
            if entry.kind() == Some(git2::ObjectType::Tree) {
                pending.push((format!("{path}/"), entry.id()));
            } else {
                paths.insert(path);
                if paths.len() > ENTRY_LIMIT {
                    return Err(error("source path count exceeded"));
                }
            }
        }
    }
    Ok(Some(paths))
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DiskFile {
    bytes: Vec<u8>,
    mode: u32,
}

#[derive(Clone)]
pub struct SourceUpdatePlan {
    pub(crate) branch: String,
    pub(crate) original: Oid,
    pub(crate) target: Oid,
    pub(crate) source: String,
    pub(crate) local_commits: usize,
    /// Commits on the source tip that are not in the checkout.
    source_commits: usize,
    pub(crate) overwritten: Vec<String>,
    pub(crate) local_only: Vec<String>,
    pub(crate) staged_changes: Vec<String>,
    workdir: PathBuf,
    identity: (u64, u64, u64, u64),
    index: Vec<u8>,
    clone: CloneState,
    clone_bytes: Option<Vec<u8>>,
    files: BTreeMap<String, DiskFile>,
    target_files: BTreeMap<String, (Oid, u32)>,
    observation: FetchObservation,
}

impl std::fmt::Debug for SourceUpdatePlan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SourceUpdatePlan")
            .field("branch", &self.branch)
            .field("original", &self.original)
            .field("target", &self.target)
            .field("source", &self.source)
            .field("local_commits", &self.local_commits)
            .field("source_commits", &self.source_commits)
            .field("overwritten_count", &self.overwritten.len())
            .field("local_only_count", &self.local_only.len())
            .field("staged_count", &self.staged_changes.len())
            .finish_non_exhaustive()
    }
}

impl SourceUpdatePlan {
    /// Source files this update writes into the worktree.
    #[must_use]
    pub(crate) fn source_file_count(&self) -> usize {
        self.target_files.len()
    }

    /// Worktree files copied into the recovery folder before those writes.
    #[must_use]
    pub(crate) fn recovery_file_count(&self) -> usize {
        self.files.len()
    }

    /// Source commits this update brings in.
    #[must_use]
    pub(crate) fn source_commit_count(&self) -> usize {
        self.source_commits
    }
}

const COMMIT_COUNT_CAP: usize = 100_000;

/// Commits reachable from `tip` and not from `hide`, capped at [`COMMIT_COUNT_CAP`] plus one.
fn counted_commits(repo: &Repository, tip: Oid, hide: Oid) -> Result<usize, git2::Error> {
    if tip == hide {
        return Ok(0);
    }
    let mut walk = repo.revwalk()?;
    walk.push(tip)?;
    walk.hide(hide)?;
    let mut count = 0usize;
    for oid in walk {
        oid?;
        count += 1;
        if count > COMMIT_COUNT_CAP {
            break;
        }
    }
    Ok(count)
}

/// The target attributes blob is the checkout blob, on the commit and on disk.
fn attributes_match_checkout(
    head_tree: &git2::Tree<'_>,
    workdir: &Path,
    path: &str,
    oid: Oid,
) -> Result<bool, git2::Error> {
    let entry = match head_tree.get_path(Path::new(path)) {
        Ok(entry) => entry,
        Err(err) if err.code() == git2::ErrorCode::NotFound => return Ok(false),
        Err(err) => return Err(err),
    };
    if entry.kind() != Some(git2::ObjectType::Blob) || entry.id() != oid {
        return Ok(false);
    }
    let bytes = match std::fs::read(workdir.join(path)) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(error(err)),
    };
    Ok(Oid::hash_object(git2::ObjectType::Blob, &bytes)? == oid)
}

/// One counted step of a source update. The totals are known before it starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SourceUpdateStep {
    /// Recovery copy of the current worktree files.
    Recovery,
    /// Replacement of each source file.
    Files,
}

/// How far one step has written. `current` runs from 1 through `total`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SourceUpdateProgress {
    pub step: SourceUpdateStep,
    pub current: usize,
    pub total: usize,
}

/// Opening line. Names the source commits and the source-file count.
#[must_use]
pub(crate) fn source_update_waiting_copy(source_commits: usize, source_files: usize) -> String {
    let commits = match source_commits {
        0 => None,
        1 => Some("1 source commit".to_string()),
        n if n > COMMIT_COUNT_CAP => Some("100000+ source commits".to_string()),
        n => Some(format!("{n} source commits")),
    };
    match (commits, source_files) {
        (None, 0) => "Updating from source…".to_string(),
        (None, 1) => "Updating 1 source file…".to_string(),
        (None, n) => format!("Updating {n} source files…"),
        (Some(commits), 0) => format!("Updating {commits}…"),
        (Some(commits), 1) => format!("Updating {commits}, 1 source file…"),
        (Some(commits), n) => format!("Updating {commits}, {n} source files…"),
    }
}

/// Refusal line. Names how many source commits stayed on the source.
#[must_use]
pub(crate) fn source_update_refused_copy(behind: usize, detail: &str) -> String {
    if behind == 0 {
        return detail.to_string();
    }
    let commits = if behind > COMMIT_COUNT_CAP {
        "100000+ source commits were not applied".to_string()
    } else if behind == 1 {
        "1 source commit was not applied".to_string()
    } else {
        format!("{behind} source commits were not applied")
    };
    format!("{commits}. {detail}")
}

/// Bar text for one finished file in the recovery copy or the source write.
#[must_use]
pub(crate) fn source_update_progress_copy(progress: SourceUpdateProgress) -> String {
    let SourceUpdateProgress {
        step,
        current,
        total,
    } = progress;
    match step {
        SourceUpdateStep::Recovery => format!("Saving recovery copy {current} / {total}"),
        SourceUpdateStep::Files => {
            let word = if total == 1 { "file" } else { "files" };
            format!("Writing source {word} {current} / {total}")
        }
    }
}

/// Fraction of recovery files plus source files. An empty plan stays at 0.
#[must_use]
pub(crate) fn source_update_fraction(done: usize, overall: usize) -> f64 {
    if overall == 0 {
        0.0
    } else {
        (done as f64 / overall as f64).clamp(0.0, 1.0)
    }
}

/// Test helper. The window uses [`apply_source_update_reporting`].
#[cfg(test)]
pub(crate) fn apply_source_update(
    plan: &SourceUpdatePlan,
    lookup: &(impl crate::github::AnonymousLookup + ?Sized),
) -> Result<PathBuf, String> {
    apply_source_update_reporting(plan, lookup, &mut |_| {})
}

/// Apply a confirmed source update. `progress` runs after each saved or written file.
pub(crate) fn apply_source_update_reporting(
    plan: &SourceUpdatePlan,
    lookup: &(impl crate::github::AnonymousLookup + ?Sized),
    progress: &mut impl FnMut(SourceUpdateProgress),
) -> Result<PathBuf, String> {
    apply_with_probe(plan, lookup, &mut |_| Ok(()), progress)
}

fn create_dir_mode(parent: &File, name: &str, mode: u32) -> Result<File, git2::Error> {
    let c = std::ffi::CString::new(name).map_err(error)?;
    // SAFETY: parent and the checked C string remain valid for mkdirat.
    if unsafe { libc::mkdirat(parent.as_raw_fd(), c.as_ptr(), mode) } != 0 {
        return Err(error(io::Error::last_os_error()));
    }
    parent.sync_all().map_err(error)?;
    directory(parent, name)
}

fn create_dir(parent: &File, name: &str) -> Result<File, git2::Error> {
    create_dir_mode(parent, name, 0o700)
}

fn write_new(dir: &File, name: &str, bytes: &[u8]) -> Result<File, git2::Error> {
    let mut file = open_at(
        dir,
        name,
        libc::O_RDWR | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW,
        0o600,
    )
    .map_err(error)?;
    file.write_all(bytes).map_err(error)?;
    file.sync_all().map_err(error)?;
    dir.sync_all().map_err(error)?;
    if read_file(dir, name, bytes.len() as u64, false)
        .map_err(error)?
        .as_deref()
        != Some(bytes)
    {
        return Err(error("written recovery file did not verify"));
    }
    Ok(file)
}

fn nested_parent(
    root: &File,
    path: &str,
    create: bool,
    mode: u32,
) -> Result<(File, String), git2::Error> {
    let mut dir = root.try_clone().map_err(error)?;
    let mut parts = path.split('/').peekable();
    while let Some(part) = parts.next() {
        if !valid_component(part) {
            return Err(error("unsafe source path"));
        }
        if parts.peek().is_none() {
            return Ok((dir, part.to_owned()));
        }
        dir = match open_at(
            &dir,
            part,
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW,
            0,
        ) {
            Ok(next) => next,
            Err(err) if create && err.kind() == io::ErrorKind::NotFound => {
                create_dir_mode(&dir, part, mode)?
            }
            Err(err) => return Err(error(err)),
        };
    }
    Err(error("empty path"))
}

fn save_path(root: &File, path: &str, bytes: &[u8]) -> Result<(), git2::Error> {
    let (parent, name) = nested_parent(root, path, true, 0o700)?;
    write_new(&parent, &name, bytes)?;
    Ok(())
}

fn rename_at(from: &File, old: &str, to: &File, new: &str) -> Result<(), git2::Error> {
    let old = std::ffi::CString::new(old).map_err(error)?;
    let new = std::ffi::CString::new(new).map_err(error)?;
    // SAFETY: directories and names are valid throughout renameat.
    if unsafe { libc::renameat(from.as_raw_fd(), old.as_ptr(), to.as_raw_fd(), new.as_ptr()) } != 0
    {
        return Err(error(io::Error::last_os_error()));
    }
    from.sync_all().map_err(error)?;
    to.sync_all().map_err(error)
}

fn verify_plan(plan: &SourceUpdatePlan, repo: &Repository) -> Result<(), git2::Error> {
    require_supported(repo)?;
    require_configured_source(
        repo,
        plan.branch.trim_start_matches("refs/heads/"),
        &plan.clone,
    )?;
    let git = root(repo).map_err(error)?.metadata().map_err(error)?;
    let disk = std::fs::symlink_metadata(&plan.workdir).map_err(error)?;
    if plan.identity != (git.dev(), git.ino(), disk.dev(), disk.ino())
        || repo.head()?.name() != Some(&plan.branch)
        || repo.head()?.target() != Some(plan.original)
        || clone_record::read_clone_state_checked(&plan.workdir)?.as_ref() != Some(&plan.clone)
        || private_clone_bytes(repo)? != plan.clone_bytes
        || super::repair_journal::read_index_for_preview(repo).map_err(error)? != plan.index
        || scan_disk(&plan.workdir)? != plan.files
        || super::remote::upstream_tracking_oid(
            repo,
            plan.branch.trim_start_matches("refs/heads/"),
        )? != Some(plan.target)
        || plan.observation.matches_tracking(
            repo,
            plan.branch.trim_start_matches("refs/heads/"),
            plan.target,
        ) != Some(true)
    {
        return Err(error(
            "repository changed while preparing the source update; refresh and try again",
        ));
    }
    Ok(())
}

fn private_clone_bytes(repo: &Repository) -> Result<Option<Vec<u8>>, git2::Error> {
    let git = root(repo).map_err(error)?;
    let dir = match private_dir(&git, false) {
        Ok(dir) => dir,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(error(err)),
    };
    read_file(&dir, "clone.json", 1024 * 1024, true).map_err(error)
}

fn require_configured_source(
    repo: &Repository,
    branch: &str,
    clone: &CloneState,
) -> Result<(), git2::Error> {
    let config = repo.config()?;
    let remote = config.get_string(&format!("branch.{branch}.remote"))?;
    let url = config.get_string(&format!("remote.{remote}.url"))?;
    let expected = format!("https://github.com/{}", clone.record.source.slug());
    if !url
        .strip_suffix(".git")
        .unwrap_or(&url)
        .eq_ignore_ascii_case(&expected)
    {
        return Err(error(
            "configured remote does not match the saved HTTPS GitHub source",
        ));
    }
    Ok(())
}

fn sync_ref(repo: &Repository, name: &str) -> Result<(), git2::Error> {
    let git = root(repo).map_err(error)?;
    let (parent, name) = nested_parent(&git, name, false, 0o700)?;
    let file = open_at(&parent, &name, libc::O_RDONLY | libc::O_NOFOLLOW, 0).map_err(error)?;
    file.sync_all().map_err(error)?;
    parent.sync_all().map_err(error)?;
    git.sync_all().map_err(error)
}

fn apply_with_probe(
    plan: &SourceUpdatePlan,
    lookup: &(impl crate::github::AnonymousLookup + ?Sized),
    probe: &mut impl FnMut(&str) -> Result<(), git2::Error>,
    progress: &mut impl FnMut(SourceUpdateProgress),
) -> Result<PathBuf, String> {
    let mut backup_path = None;
    let mut inner = || -> Result<PathBuf, git2::Error> {
        use std::os::unix::fs::OpenOptionsExt;
        let repo = super::open_repository(&plan.workdir)?;
        let lock = super::repair_journal::lock_repair_operation(&repo)
            .map_err(|e| error(format!("Close Files and conflict editors (including other app windows) before updating: {e}")))?;
        super::require_no_repair_journal(&repo)?;
        verify_plan(plan, &repo)?;
        super::verify_backup_history(&repo, plan.original)?;
        let source_tip = crate::github::github_branch_ref_tip_checked(
            lookup,
            &plan.clone.record.source,
            plan.observation.source_ref(),
        )
        .map_err(error)?;
        if source_tip != plan.target {
            return Err(error(
                "source branch changed while preparing the update; refresh and try again",
            ));
        }
        verify_plan(plan, &repo)?;
        let git = root(&repo).map_err(error)?;
        let private = private_dir(&git, false).map_err(error)?;
        let id = glib::uuid_string_random().to_string();
        let backup_name = format!("source-backup-{id}");
        let backup = create_dir(&private, &backup_name)?;
        let path = repo.path().join("git-manager").join(&backup_name);
        backup_path = Some(path.clone());
        let backup_ref = format!("refs/git-manager/repair-backups/source-{id}");
        let manifest = serde_json::to_vec_pretty(&serde_json::json!({
            "version":1,"id":id,"original":plan.original.to_string(),
            "target":plan.target.to_string(),"branch":plan.branch,"backup_ref":backup_ref,
            "disk_modes":plan.files.iter().map(|(p,f)|(p.clone(),f.mode)).collect::<BTreeMap<_,_>>(),
            "source_paths":plan.target_files.keys().collect::<Vec<_>>(),
            "original_private_clone":plan.clone_bytes.is_some(),
        })).map_err(error)?;
        write_new(&backup, "manifest.json", &manifest)?;
        write_new(&backup, "original-index", &plan.index)?;
        write_new(
            &backup,
            "original-clone.json",
            plan.clone_bytes
                .as_deref()
                .unwrap_or(plan.clone.body().as_bytes()),
        )?;
        let disk_backup = create_dir(&backup, "disk")?;
        let recovery_total = plan.files.len();
        for (index, (path, file)) in plan.files.iter().enumerate() {
            save_path(&disk_backup, path, &file.bytes)?;
            progress(SourceUpdateProgress {
                step: SourceUpdateStep::Recovery,
                current: index + 1,
                total: recovery_total,
            });
        }
        let staged = create_dir(&backup, "staged")?;
        let index = repo.index()?;
        let mut total = 0usize;
        for entry in index.iter() {
            let path = std::str::from_utf8(&entry.path).map_err(error)?;
            let blob = repo.find_blob(entry.id)?;
            if blob.content().len() as u64 > FILE_LIMIT {
                return Err(error("staged blob exceeds backup limit"));
            }
            total += blob.content().len();
            if total > TOTAL_LIMIT {
                return Err(error("staged backup exceeds byte limit"));
            }
            save_path(&staged, path, blob.content())?;
        }
        repo.reference(
            &backup_ref,
            plan.original,
            false,
            "preserve before source replacement",
        )?;
        sync_ref(&repo, &backup_ref)?;
        if repo.find_reference(&backup_ref)?.target() != Some(plan.original) {
            return Err(error("backup ref changed"));
        }
        let target_path = path.join("target-index");
        // A separate on-disk index avoids checkout and never touches local-only files.
        let mut empty = b"DIRC\x00\x00\x00\x02\x00\x00\x00\x00".to_vec();
        empty.extend_from_slice(&super::status::sha1(&empty));
        write_new(&backup, "target-index", &empty)?;
        let mut on_disk = git2::Index::open(&target_path)?;
        on_disk.read_tree(&repo.find_commit(plan.target)?.tree()?)?;
        on_disk.write()?;
        let target_bytes = read_file(&backup, "target-index", 32 * 1024 * 1024, false)
            .map_err(error)?
            .ok_or_else(|| error("missing target index"))?;
        if !super::divergence::supported_repair_index_bytes(&target_bytes) {
            return Err(error("unsupported generated target index"));
        }
        open_at(
            &backup,
            "target-index",
            libc::O_RDONLY | libc::O_NOFOLLOW,
            0,
        )
        .map_err(error)?
        .sync_all()
        .map_err(error)?;
        backup.sync_all().map_err(error)?;
        let mut transaction = repo.transaction()?;
        transaction.lock_ref("HEAD")?;
        transaction.lock_ref(&plan.branch)?;
        transaction.lock_ref(&backup_ref)?;
        let mut index_lock =
            super::repair_journal::RecoveryGitLock::create(&git, "index.lock").map_err(error)?;
        let mut packed_lock =
            super::repair_journal::RecoveryGitLock::create(&git, "packed-refs.lock")
                .map_err(error)?;
        verify_plan(plan, &repo)?;
        lock.verify(&repo).map_err(error)?;
        let marker_bytes =
            serde_json::to_vec(&serde_json::json!({"version":1,"backup":backup_name,"id":id}))
                .map_err(error)?;
        let marker = write_new(&private, PENDING, &marker_bytes)?;
        probe("prepared")?;
        let worktree = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(&plan.workdir)
            .map_err(error)?;
        let source_total = plan.target_files.len();
        for (index, (path, (oid, mode))) in plan.target_files.iter().enumerate() {
            lock.verify(&repo).map_err(error)?;
            let (parent, name) = nested_parent(&worktree, path, true, 0o755)?;
            let actual = read_file(&parent, &name, FILE_LIMIT, true).map_err(error)?;
            if actual.as_deref() != plan.files.get(path).map(|file| file.bytes.as_slice()) {
                return Err(error(format!("file changed during update: {path}")));
            }
            let temp = format!(".gm-source-{id}");
            let blob = repo.find_blob(*oid)?;
            let file = write_new(&parent, &temp, blob.content())?;
            // SAFETY: file is still the newly created target file descriptor.
            if unsafe { libc::fchmod(file.as_raw_fd(), *mode) } != 0 {
                return Err(error(io::Error::last_os_error()));
            }
            file.sync_all().map_err(error)?;
            rename_at(&parent, &temp, &parent, &name)?;
            progress(SourceUpdateProgress {
                step: SourceUpdateStep::Files,
                current: index + 1,
                total: source_total,
            });
            probe("file")?;
        }
        let actual = scan_disk(&plan.workdir)?;
        verify_target_files(plan, &repo, &actual)?;
        transaction.set_target(
            &plan.branch,
            plan.target,
            None,
            "replace from linked source",
        )?;
        transaction.commit()?;
        sync_ref(&repo, &plan.branch)?;
        probe("ref")?;
        lock.verify(&repo).map_err(error)?;
        index_lock.install(&target_bytes).map_err(error)?;
        probe("index")?;
        let mut clone = plan.clone.clone();
        let tip = repo.find_commit(plan.target)?;
        clone_record::note_fetched_tip(&mut clone, &tip);
        lock.verify(&repo).map_err(error)?;
        clone_record::write_private_state(&plan.workdir, &clone).map_err(error)?;
        private.sync_all().map_err(error)?;
        probe("clone")?;
        let mut refs = repo.transaction()?;
        refs.lock_ref("HEAD")?;
        refs.lock_ref(&plan.branch)?;
        refs.lock_ref(&backup_ref)?;
        let mut final_index_lock =
            super::repair_journal::RecoveryGitLock::create(&git, "index.lock").map_err(error)?;
        verify_target_files(plan, &repo, &scan_disk(&plan.workdir)?)?;
        if repo.head()?.name() != Some(&plan.branch)
            || repo.head()?.target() != Some(plan.target)
            || repo.find_reference(&backup_ref)?.target() != Some(plan.original)
            || clone_record::read_clone_state_checked(&plan.workdir)?.as_ref() != Some(&clone)
            || super::repair_journal::read_index_for_preview(&repo).map_err(error)? != target_bytes
        {
            return Err(error(
                "completed source state did not verify; preserve backup and pending marker",
            ));
        }
        lock.verify(&repo).map_err(error)?;
        final_index_lock.verify().map_err(error)?;
        packed_lock.verify().map_err(error)?;
        let current =
            open_at(&private, PENDING, libc::O_RDONLY | libc::O_NOFOLLOW, 0).map_err(error)?;
        if !super::repair_journal::same_file(
            &marker.metadata().map_err(error)?,
            &current.metadata().map_err(error)?,
        ) || read_file(&private, PENDING, 4096, false)
            .map_err(error)?
            .as_deref()
            != Some(&marker_bytes)
        {
            return Err(error("source update marker changed"));
        }
        // Retain the completed marker with the backup instead of deleting recovery evidence.
        final_index_lock.release().map_err(error)?;
        packed_lock.release().map_err(error)?;
        rename_at(&private, PENDING, &backup, "completed.json")?;
        Ok(path)
    };
    inner().map_err(|e| format!("Source update did not finish: {e}. {}",
        backup_path.map_or_else(|| "No replacement was started.".into(), |path| format!("Preserve recovery data at {}. If source-update.json remains, do not retry or remove Git locks; inspect the actual state and use the recovery instructions.", path.display()))))
}

fn verify_target_files(
    plan: &SourceUpdatePlan,
    repo: &Repository,
    actual: &BTreeMap<String, DiskFile>,
) -> Result<(), git2::Error> {
    for (path, (oid, mode)) in &plan.target_files {
        let file = actual
            .get(path)
            .ok_or_else(|| error(format!("missing source file: {path}")))?;
        if file.mode & 0o111 != mode & 0o111
            || Oid::hash_object(git2::ObjectType::Blob, &file.bytes)? != *oid
        {
            return Err(error(format!("source file did not verify: {path}")));
        }
        repo.find_blob(*oid)?;
    }
    for path in &plan.local_only {
        if actual.get(path) != plan.files.get(path) {
            return Err(error(format!("local-only file changed: {path}")));
        }
    }
    if actual.len() != plan.target_files.len() + plan.local_only.len() {
        return Err(error("worktree membership changed during replacement"));
    }
    Ok(())
}

pub(crate) fn source_update_is_current(
    workdir: &Path,
    observation: &FetchObservation,
) -> Result<bool, git2::Error> {
    let repo = super::open_repository(workdir)?;
    super::require_no_repair_journal(&repo)?;
    let clone = clone_record::read_clone_state_checked(workdir)?
        .filter(|state| state.linked)
        .ok_or_else(|| error("source updates require a linked clone"))?;
    let head = repo.head()?;
    let branch = head.shorthand().ok_or_else(|| error("invalid branch"))?;
    require_configured_source(&repo, branch, &clone)?;
    Ok(observation.is_current(&repo))
}

pub(crate) fn preview_source_update(
    workdir: &Path,
    observation: &FetchObservation,
) -> Result<Option<SourceUpdatePlan>, git2::Error> {
    let repo = super::open_repository(workdir)?;
    super::require_no_repair_journal(&repo)?;
    require_supported(&repo)?;
    let clone = clone_record::read_clone_state_checked(workdir)?
        .filter(|s| s.linked)
        .ok_or_else(|| error("source updates require a linked clone"))?;
    let head = repo.head()?;
    if !head.is_branch() {
        return Err(error("detached HEAD"));
    }
    let branch = head
        .name()
        .ok_or_else(|| error("invalid branch"))?
        .to_owned();
    let original = head.target().ok_or_else(|| error("unborn HEAD"))?;
    let short = head.shorthand().ok_or_else(|| error("invalid branch"))?;
    let target = super::remote::upstream_tracking_oid(&repo, short)?
        .ok_or_else(|| error("no source upstream"))?;
    let upstream = repo
        .find_branch(short, git2::BranchType::Local)?
        .upstream()?;
    require_configured_source(&repo, short, &clone)?;
    if observation.matches_tracking(&repo, short, target) != Some(true)
        || upstream.get().target() != Some(target)
    {
        return Err(error(
            "verified source-tip evidence is unavailable or changed; refresh and review again",
        ));
    }
    let git_root = root(&repo).map_err(error)?;
    for name in ["index.lock", "HEAD.lock", "packed-refs.lock"] {
        super::repair_journal::ensure_absent(&git_root, name).map_err(error)?;
    }
    let index = super::repair_journal::read_index_for_preview(&repo).map_err(error)?;
    let clone_bytes = private_clone_bytes(&repo)?;
    let files = scan_disk(workdir)?;
    let target_files = target_files(&repo, target)?;
    let head_tree = repo.find_commit(original)?.tree()?;
    let source_commits = counted_commits(&repo, target, original)?;
    let mut overwritten = Vec::new();
    for (path, (oid, mode)) in &target_files {
        let rel = Path::new(path);
        let mut parent = rel.parent();
        while let Some(path) = parent.filter(|p| !p.as_os_str().is_empty()) {
            if files.contains_key(path.to_str().ok_or_else(|| error("invalid path"))?) {
                return Err(error(format!(
                    "file/directory collision: {}",
                    path.display()
                )));
            }
            parent = path.parent();
        }
        if files.keys().any(|p| p.starts_with(&format!("{path}/"))) || workdir.join(path).is_dir() {
            return Err(error(format!("file/directory collision: {path}")));
        }
        if path.split('/').any(|part| part == ".gitattributes")
            && !attributes_match_checkout(&head_tree, workdir, path, *oid)?
        {
            return Err(error(source_update_refused_copy(
                source_commits,
                &format!("source attributes differ from the checkout: {path}"),
            )));
        }
        for attr in [
            "filter",
            "text",
            "eol",
            "crlf",
            "ident",
            "working-tree-encoding",
        ] {
            if !matches!(
                git2::AttrValue::from_bytes(repo.get_attr_bytes(
                    Path::new(path),
                    attr,
                    Default::default()
                )?),
                git2::AttrValue::Unspecified | git2::AttrValue::False
            ) {
                return Err(error(source_update_refused_copy(
                    source_commits,
                    &format!("unsupported {attr} attribute: {path}"),
                )));
            }
        }
        let matches = files.get(path).is_some_and(|f| {
            f.mode & 0o111 == mode & 0o111
                && Oid::hash_object(git2::ObjectType::Blob, &f.bytes).ok() == Some(*oid)
        });
        if !matches {
            overwritten.push(path.clone());
        }
    }
    let local_only = files
        .keys()
        .filter(|p| !target_files.contains_key(*p))
        .cloned()
        .collect();
    let staged_changes =
        changed_index_paths(&repo.index()?, &self::target_files(&repo, original)?)?;
    let current_index = repo.index()?;
    let index_differs = current_index.len() != target_files.len()
        || current_index.iter().any(|entry| {
            std::str::from_utf8(&entry.path)
                .ok()
                .and_then(|path| target_files.get(path))
                != Some(&(entry.id, entry.mode & 0o777))
        });
    if original == target && overwritten.is_empty() && !index_differs {
        return Ok(None);
    }
    let local_commits = counted_commits(&repo, original, target)?;
    if local_commits > COMMIT_COUNT_CAP {
        return Err(error("local history exceeds comparison limit"));
    }
    let git = git_root.metadata().map_err(error)?;
    let disk = std::fs::symlink_metadata(workdir).map_err(error)?;
    Ok(Some(SourceUpdatePlan {
        branch,
        original,
        target,
        source: clone.record.source.slug(),
        local_commits,
        source_commits,
        overwritten,
        local_only,
        staged_changes,
        workdir: workdir.to_path_buf(),
        identity: (git.dev(), git.ino(), disk.dev(), disk.ino()),
        index,
        clone,
        clone_bytes,
        files,
        target_files,
        observation: observation.clone(),
    }))
}

#[cfg(test)]
#[path = "source_update_tests.rs"]
mod tests;
