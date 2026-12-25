//! Zip export of one repository.
//!
//! Membership is a sanitized `.git/` directory, the push-parity worktree
//! (honors `.gitignore` and exclude), and `.git-mgr/data/**`, `keep/**`,
//! `resource/**`, and `README.md`. Caches, `worklist/undo.json`, and OAuth
//! tokens stay out. Data files are stored first. The write is a temp file
//! in the destination directory,
//! then a rename. The window packs with [`stage_export`] off the GTK thread.

mod closed;
mod gate;
mod gitdir;
pub mod manifest;
mod membership;
mod write;

#[cfg(test)]
mod tests;

use std::fs;
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::thread::JoinHandle;

use crate::git;

/// Why a pack did not finish. Display text never includes secret values.
#[derive(Debug)]
pub enum PackError {
    Io(std::io::Error),
    Git(git2::Error),
    Zip(zip::result::ZipError),
    NotARepository,
    UnsafePath,
    /// The temp zip was removed on purpose before rename.
    FailedBeforePublish,
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(err) => write!(f, "export failed: {err}"),
            Self::Git(err) => write!(f, "export failed: {err}"),
            Self::Zip(err) => write!(f, "export failed: {err}"),
            Self::NotARepository => write!(f, "export needs a Git worktree"),
            Self::UnsafePath => write!(f, "export refused an unsafe path"),
            Self::FailedBeforePublish => write!(f, "export did not finish"),
        }
    }
}

impl std::error::Error for PackError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Git(err) => Some(err),
            Self::Zip(err) => Some(err),
            Self::NotARepository | Self::UnsafePath | Self::FailedBeforePublish => None,
        }
    }
}

impl From<std::io::Error> for PackError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<git2::Error> for PackError {
    fn from(err: git2::Error) -> Self {
        Self::Git(err)
    }
}

impl From<zip::result::ZipError> for PackError {
    fn from(err: zip::result::ZipError) -> Self {
        Self::Zip(err)
    }
}

fn with_pack_operation<T>(
    workdir: &Path,
    action: &str,
    operation: impl FnOnce() -> Result<T, PackError>,
) -> Result<T, PackError> {
    let guard = git::WorktreeOperationGuard::acquire(workdir, action)?;
    let result = operation();
    if let Some(guard) = guard {
        if let Err(error) = guard.verify(&format!(
            "{action} may have changed the repository; inspect it before retrying"
        )) {
            return Err(PackError::Git(match result {
                Ok(_) => error,
                Err(operation_error) => {
                    git2::Error::from_str(&format!("{operation_error}; {error}"))
                }
            }));
        }
    }
    result
}

/// One file the zip will contain.
pub(crate) struct Planned {
    pub(crate) zip_path: String,
    pub(crate) body: Body,
    pub(crate) store: bool,
}

pub(crate) enum Body {
    File(PathBuf),
    Text(String),
}

/// Test seam. Production passes [`StagePlan::publish`].
#[derive(Clone, Copy)]
pub(crate) struct StagePlan {
    pub(crate) fail_before_publish: bool,
}

impl StagePlan {
    pub(crate) const fn publish() -> Self {
        Self {
            fail_before_publish: false,
        }
    }
}

/// A finished zip that is not at `dest` yet.
///
/// Dropping this deletes the temp file. [`StagedPack::publish`] renames it
/// onto `dest`. [`StagedPack::discard`] deletes it.
#[derive(Debug)]
pub struct StagedPack {
    temp: PathBuf,
    dest: PathBuf,
    bytes: u64,
    /// Worktree-relative link paths that were not packed. No absolute paths.
    skipped_links: Vec<String>,
}

impl StagedPack {
    pub(crate) fn from_temp(temp: PathBuf, dest: PathBuf, bytes: u64) -> Self {
        Self {
            temp,
            dest,
            bytes,
            skipped_links: Vec::new(),
        }
    }

    /// Link paths skipped because they were outside the worktree, broken, or looping.
    #[must_use]
    pub fn skipped_links(&self) -> &[String] {
        &self.skipped_links
    }

    /// Temp zip path. Verify this before [`Self::publish`].
    #[must_use]
    pub fn staged_path(&self) -> &Path {
        &self.temp
    }

    /// Decimal byte length of the temp zip.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Path the zip will take after [`Self::publish`].
    #[cfg(test)]
    #[must_use]
    pub fn dest(&self) -> &Path {
        &self.dest
    }

    /// Rename the temp zip onto the destination. Replaces an existing file.
    pub fn publish(mut self) -> Result<(), PackError> {
        fs::rename(&self.temp, &self.dest)?;
        self.temp.clear();
        Ok(())
    }

    /// Delete the temp zip. The destination is left untouched.
    pub fn discard(mut self) {
        self.remove_temp();
    }

    fn remove_temp(&mut self) {
        if self.temp.as_os_str().is_empty() {
            return;
        }
        let _ = fs::remove_file(&self.temp);
        self.temp.clear();
    }
}

impl Drop for StagedPack {
    fn drop(&mut self) {
        self.remove_temp();
    }
}

/// How much Git history an export keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackScope {
    /// Sanitized `.git/` plus the worktree and the packed `.git-mgr` pockets.
    Full,
    /// Worktree and the packed `.git-mgr` pockets only.
    WithoutGit,
}

pub use closed::stage_closed_archive;
pub use gate::{finish_for_gate, size_gate_choice, zip_exceeds_size_gate, OversizeFinish};

/// Pack `workdir` to a temp zip beside `dest`. Does not rename onto `dest`.
///
/// Export calls [`stage_worktree_scope`]. Archive calls [`stage_archive`].
#[cfg(test)]
pub fn stage_worktree(workdir: &Path, dest: &Path) -> Result<StagedPack, PackError> {
    stage_worktree_scope(workdir, dest, PackScope::Full)
}

/// Archive pack. Same membership as [`stage_worktree`], plus a stored manifest.
pub fn stage_archive(workdir: &Path, dest: &Path) -> Result<StagedPack, PackError> {
    with_pack_operation(workdir, "stage archive", || {
        stage_archive_locked(workdir, dest)
    })
}

fn stage_archive_locked(workdir: &Path, dest: &Path) -> Result<StagedPack, PackError> {
    let repo = git::open_repository(workdir)?;
    git::require_no_repair_journal(&repo)?;
    if repo.is_bare() || repo.workdir().is_none() {
        return Err(PackError::NotARepository);
    }
    let (mut planned, skipped) = membership::collect(workdir, &repo, dest)?;
    gitdir::collect_clone_state(&repo, &mut planned)?;
    let backup_refs = manifest::repair_backup_refs(&repo)?;
    let mut checked = std::collections::HashSet::new();
    for (_, oid) in &backup_refs {
        let oid = git2::Oid::from_str(oid)?;
        if checked.insert(oid) {
            git::verify_backup_history(&repo, oid)?;
        }
    }
    let fingerprint = manifest::fingerprint_of(workdir, &planned, &backup_refs)?;
    let json = manifest::to_json(&manifest::compose(workdir, &repo, &fingerprint))?;
    planned.insert(
        manifest::MANIFEST_ZIP_PATH.to_string(),
        Planned {
            zip_path: manifest::MANIFEST_ZIP_PATH.to_string(),
            body: Body::Text(json),
            store: true,
        },
    );
    gitdir::collect(&repo, &mut planned)?;
    let mut staged = write::stage_planned(&planned, dest, StagePlan::publish())?;
    git::require_no_repair_journal(&repo)?;
    if manifest::repair_backup_refs(&repo)? != backup_refs {
        return Err(PackError::Io(std::io::Error::other(
            "repair backup refs changed while archiving; retry the archive",
        )));
    }
    staged.skipped_links = skipped;
    Ok(staged)
}

/// [`stage_worktree`] with [`PackScope::WithoutGit`] when the user skips history.
pub fn stage_worktree_scope(
    workdir: &Path,
    dest: &Path,
    scope: PackScope,
) -> Result<StagedPack, PackError> {
    stage_worktree_scope_plan(workdir, dest, scope, StagePlan::publish())
}

#[cfg(test)]
pub(crate) fn stage_worktree_plan(
    workdir: &Path,
    dest: &Path,
    plan: StagePlan,
) -> Result<StagedPack, PackError> {
    stage_worktree_scope_plan(workdir, dest, PackScope::Full, plan)
}

pub(crate) fn stage_worktree_scope_plan(
    workdir: &Path,
    dest: &Path,
    scope: PackScope,
    plan: StagePlan,
) -> Result<StagedPack, PackError> {
    with_pack_operation(workdir, "stage export", || {
        stage_worktree_scope_locked(workdir, dest, scope, plan)
    })
}

fn stage_worktree_scope_locked(
    workdir: &Path,
    dest: &Path,
    scope: PackScope,
    plan: StagePlan,
) -> Result<StagedPack, PackError> {
    let repo = git::open_repository(workdir)?;
    if repo.is_bare() || repo.workdir().is_none() {
        return Err(PackError::NotARepository);
    }
    let (mut planned, skipped) = membership::collect(workdir, &repo, dest)?;
    if scope == PackScope::Full {
        gitdir::collect(&repo, &mut planned)?;
    }
    let mut staged = write::stage_planned(&planned, dest, plan)?;
    staged.skipped_links = skipped;
    Ok(staged)
}

/// Run [`stage_worktree`] on a background thread.
#[cfg(test)]
#[must_use]
pub fn stage_worktree_off_thread(
    workdir: PathBuf,
    dest: PathBuf,
) -> JoinHandle<Result<StagedPack, PackError>> {
    std::thread::spawn(move || stage_worktree(&workdir, &dest))
}

/// Worktree directory, or a closed `.zip` archive.
#[derive(Clone, Debug)]
pub enum ExportSource {
    Worktree(PathBuf),
    ClosedArchive(PathBuf),
}

/// A `.zip` file is a closed archive. Anything else is a worktree path.
#[must_use]
pub fn export_source(path: &Path) -> ExportSource {
    let zip = path.is_file()
        && path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"));
    if zip {
        ExportSource::ClosedArchive(path.to_path_buf())
    } else {
        ExportSource::Worktree(path.to_path_buf())
    }
}

/// Stage `source` at `scope` beside `dest`.
pub fn stage_export(
    source: &ExportSource,
    dest: &Path,
    scope: PackScope,
) -> Result<StagedPack, PackError> {
    match source {
        ExportSource::Worktree(path) => stage_worktree_scope(path, dest, scope),
        ExportSource::ClosedArchive(path) => stage_closed_archive(path, dest, scope),
    }
}

/// `win.export-repository` is sensitive when a target is open and no pack is running.
#[must_use]
pub fn export_action_enabled(has_target: bool, busy: bool) -> bool {
    has_target && !busy
}

/// Save dialog file name. `repo` and `repo.zip` both become `repo.zip`.
#[must_use]
pub fn export_archive_name(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("repository");
    format!("{stem}.zip")
}

/// Keep a `.zip` suffix on the chosen path.
#[must_use]
pub fn export_dest_path(path: &Path) -> PathBuf {
    let zip = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"));
    if zip {
        return path.to_path_buf();
    }
    let mut name = path
        .file_name()
        .map(std::ffi::OsStr::to_os_string)
        .unwrap_or_else(|| std::ffi::OsString::from("repository"));
    name.push(".zip");
    path.with_file_name(name)
}

/// Success toast. A non-zero skip count is a count only, never a path.
#[must_use]
pub fn export_success_toast(dest: &Path, skipped: usize) -> String {
    let name = dest
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("repository.zip");
    if skipped == 0 {
        format!("Exported {name}.")
    } else if skipped == 1 {
        format!("Exported {name}. 1 link skipped.")
    } else {
        format!("Exported {name}. {skipped} links skipped.")
    }
}

/// Stderr detail for skipped links. Paths are worktree-relative with `/`.
pub fn log_skipped_export_links(links: &[String]) {
    for rel in links {
        if rel.is_empty()
            || rel.starts_with('/')
            || rel.contains('\\')
            || rel
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..")
        {
            continue;
        }
        eprintln!("git-mgr export: skipped link {rel}");
    }
}

/// Failure text for a toast. Secret-shaped git errors become a generic line.
#[must_use]
pub fn export_failure_text(err: &PackError) -> String {
    let text = err.to_string();
    if gitdir::value_is_secret(&text) {
        "Export failed.".to_string()
    } else {
        text
    }
}
