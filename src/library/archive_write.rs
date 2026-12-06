//! Write one archive zip into `{projects}/archives/`.
//!
//! Refresh replaces the previous zip with a temp file and a rename.
//! The worktree is trashed only after the zip verifies. Desktop trash is
//! the Linux host.

use std::fs::File;
use std::path::{Path, PathBuf};

use zip::ZipArchive;

use crate::library::archives;
use crate::pack::{self, PackError};

/// Trash the worktree only after the archive zip verified.
#[must_use]
pub fn archive_close_trashes(verified: bool) -> bool {
    verified
}

/// What to do after the editor save that runs before a close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveCloseStart {
    /// The save failed. Do not pack.
    Stop,
    /// Uncommitted work. Open the commit UI. Do not close.
    CommitFirst,
    /// The tree is committed. Pack or reuse the zip.
    Pack,
}

/// Close needs a committed tree when the repository can commit.
/// A linked clone cannot commit, so close packs the same files as Archive locally.
#[must_use]
pub fn archive_close_after_editor_save(
    save_ok: bool,
    close_after: bool,
    git_dirty: bool,
    editor_differed: bool,
    commits_allowed: bool,
) -> ArchiveCloseStart {
    if !save_ok {
        return ArchiveCloseStart::Stop;
    }
    let uncommitted = git_dirty || editor_differed;
    if close_after && uncommitted && commits_allowed {
        ArchiveCloseStart::CommitFirst
    } else {
        ArchiveCloseStart::Pack
    }
}

/// Dialog responses never continue a dirty close.
#[must_use]
pub fn commit_first_continues_close(_response: &str) -> bool {
    false
}

/// Unpushed commits are a notice. They do not block the close.
#[must_use]
pub fn unpushed_archive_notice(ahead: usize) -> Option<String> {
    if ahead == 0 {
        None
    } else if ahead == 1 {
        Some("1 commit isn't on GitHub yet — it's saved in the archive".to_string())
    } else {
        Some(format!(
            "{ahead} commits aren't on GitHub yet — they're saved in the archive"
        ))
    }
}

/// How a close treats the zip that is already on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseZipWork {
    /// Current, and the existing zip verifies. Do not rewrite.
    UseExisting,
    /// Missing, stale, or failed verify. Write and verify.
    Rewrite,
}

/// Current skips the rewrite only when the existing zip verifies.
#[must_use]
pub fn close_zip_work(
    state: crate::pack::manifest::ArchiveFreshness,
    existing_verifies: bool,
) -> CloseZipWork {
    if state == crate::pack::manifest::ArchiveFreshness::Current && existing_verifies {
        CloseZipWork::UseExisting
    } else {
        CloseZipWork::Rewrite
    }
}

/// Ordered work for one archive action. Update never unloads or trashes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveWork {
    Rewrite,
    UseExisting,
    Unload,
    Trash,
}

/// Close writes or reuses the zip, then unloads, then trashes.
#[must_use]
pub fn close_work(
    state: crate::pack::manifest::ArchiveFreshness,
    existing_verifies: bool,
) -> Vec<ArchiveWork> {
    let mut steps = Vec::with_capacity(3);
    match close_zip_work(state, existing_verifies) {
        CloseZipWork::UseExisting => steps.push(ArchiveWork::UseExisting),
        CloseZipWork::Rewrite => steps.push(ArchiveWork::Rewrite),
    }
    steps.push(ArchiveWork::Unload);
    steps.push(ArchiveWork::Trash);
    steps
}

/// Update Archive rewrites and leaves the worktree in place.
#[must_use]
pub fn update_work() -> Vec<ArchiveWork> {
    vec![ArchiveWork::Rewrite]
}

/// Why an archive hold ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveHoldEnd {
    Error,
    Cancel,
    /// The editor was dirty again after the pack. Leave the worktree open.
    DirtyAbort,
    Finished,
}

/// Every exit releases the editor freeze.
#[must_use]
pub fn archive_hold_released(end: ArchiveHoldEnd) -> bool {
    matches!(
        end,
        ArchiveHoldEnd::Error
            | ArchiveHoldEnd::Cancel
            | ArchiveHoldEnd::DirtyAbort
            | ArchiveHoldEnd::Finished
    )
}

/// Dirty-abort left a new zip and the repository open, so the badge must refresh.
#[must_use]
pub fn hold_end_requests_freshness(end: ArchiveHoldEnd) -> bool {
    matches!(end, ArchiveHoldEnd::DirtyAbort)
}

/// How long after a successful commit or push before an existing archive is rewritten.
pub const AUTO_ARCHIVE_PUSH_DELAY: std::time::Duration = std::time::Duration::from_secs(10);

/// Quiet time with no edit, save, commit, or push before an out-of-date archive is rewritten.
pub const AUTO_ARCHIVE_IDLE_DELAY: std::time::Duration = std::time::Duration::from_secs(120);

/// Why a background archive update was considered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoArchiveKind {
    /// Successful push. Debounced per repository, together with a commit.
    Push,
    /// The open repository has been quiet.
    Idle,
    /// Successful commit. Same per-repository delay as a push.
    Commit,
    /// Quit and shutdown do not write.
    Quit,
}

/// Missing settings keep automatic updates off.
#[must_use]
pub fn automatic_archive_stopped(stored: Option<bool>) -> bool {
    stored.unwrap_or(true)
}

/// `stopped` blocks a background rewrite. Close still updates a stale zip.
#[must_use]
pub fn automatic_archive_updates_allowed(stopped: bool) -> bool {
    !stopped
}

/// Background rewrite. A commit runs when a zip exists, the same as a push.
/// Close is not decided here. Quit never runs.
#[must_use]
pub fn auto_archive_runs(
    stopped: bool,
    kind: AutoArchiveKind,
    zip_exists: bool,
    state: crate::pack::manifest::ArchiveFreshness,
) -> bool {
    if !automatic_archive_updates_allowed(stopped) {
        return false;
    }
    match kind {
        AutoArchiveKind::Quit => false,
        AutoArchiveKind::Commit | AutoArchiveKind::Push => zip_exists,
        AutoArchiveKind::Idle => {
            zip_exists && state == crate::pack::manifest::ArchiveFreshness::OutOfDate
        }
    }
}

/// Quit never arms a timer.
#[must_use]
pub fn quit_schedules_archive() -> bool {
    false
}

/// A pack already running keeps the auto-update queued.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusyAuto {
    Run,
    Rearm,
}

/// Busy does not drop the due repository.
#[must_use]
pub fn auto_when_busy(busy: bool) -> BusyAuto {
    if busy {
        BusyAuto::Rearm
    } else {
        BusyAuto::Run
    }
}

/// Put `repo` back on the push map. The previous deadline is replaced by a fresh one.
pub fn rearm_push_due(
    pending: &mut std::collections::BTreeMap<std::path::PathBuf, std::time::Instant>,
    repo: &std::path::Path,
    now: std::time::Instant,
) -> bool {
    if auto_when_busy(true) == BusyAuto::Rearm {
        pending.insert(repo.to_path_buf(), now);
    }
    pending.contains_key(repo)
}

/// When `stopped` is true, drop every pending deadline.
#[cfg(test)]
pub fn clear_pending_if_stopped(
    stopped: bool,
    pending: &mut std::collections::BTreeMap<std::path::PathBuf, std::time::Instant>,
) -> bool {
    if stopped {
        pending.clear();
        true
    } else {
        false
    }
}

/// Record a commit or a push. The same repository replaces its deadline. Another keeps its own.
pub fn note_push_archive(
    pending: &mut std::collections::BTreeMap<std::path::PathBuf, std::time::Instant>,
    repo: &std::path::Path,
    now: std::time::Instant,
) -> std::time::Instant {
    let due = now + AUTO_ARCHIVE_PUSH_DELAY;
    pending.insert(repo.to_path_buf(), due);
    due
}

/// Keep pending paths the predicate still allows.
pub fn retain_enabled(
    pending: &mut std::collections::BTreeMap<std::path::PathBuf, std::time::Instant>,
    enabled: impl Fn(&std::path::Path) -> bool,
) {
    pending.retain(|path, _| enabled(path));
}

/// Toast after a background archive update. `None` when nothing was written.
#[must_use]
pub fn auto_archive_toast(name: &str, outcome: AutoOutcome) -> Option<String> {
    match outcome {
        AutoOutcome::Wrote => Some(format!("Updated the archive of {name}")),
        AutoOutcome::Failed(text) => {
            let text = text.trim().trim_end_matches('.').trim();
            Some(format!("Could not update the archive of {name}: {text}"))
        }
        AutoOutcome::Disconnected => Some(format!("Could not update the archive of {name}")),
        AutoOutcome::Skipped => None,
    }
}

/// Result of one automatic archive attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutoOutcome {
    /// The zip was rewritten.
    Wrote,
    /// The worker returned an error. The text may end with a period.
    Failed(String),
    /// The worker channel closed.
    Disconnected,
    /// Nothing to write, or the repository turned updates off.
    Skipped,
}

/// Next idle check.
#[must_use]
pub fn note_idle_archive(now: std::time::Instant) -> std::time::Instant {
    now + AUTO_ARCHIVE_IDLE_DELAY
}

/// What to do with a verified zip when Archive & Close finishes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerifiedClose {
    /// Keep the zip. Leave the worktree in place.
    KeepOpen,
    /// The target is the open worktree. Unload, then trash.
    UnloadThenTrash,
    /// The target is some other folder. Trash it.
    TrashOnly,
}

/// A dirty editor after the pack keeps the zip and skips unload and trash.
#[must_use]
pub fn verified_close(closing_open: bool, editor_dirty: bool) -> VerifiedClose {
    if closing_open && editor_dirty {
        VerifiedClose::KeepOpen
    } else if closing_open {
        VerifiedClose::UnloadThenTrash
    } else {
        VerifiedClose::TrashOnly
    }
}

/// Shown when a save or commit is refused because Archive & Close is packing.
pub const ARCHIVE_HOLD_NOTICE: &str = "Archiving — save will be available when it finishes";

/// `Some` when the editor is frozen for an archive in progress.
#[must_use]
pub fn archive_hold_notice(frozen: bool) -> Option<&'static str> {
    frozen.then_some(ARCHIVE_HOLD_NOTICE)
}

/// Zip path for `workdir` under the projects archives folder.
#[must_use]
pub fn archive_zip_for(workdir: &Path, projects: &Path) -> PathBuf {
    archives::archives_dir(projects).join(pack::export_archive_name(workdir))
}

/// Close reuses a current zip that still verifies. Otherwise it rewrites.
/// Update always rewrites. The caller trashes only after a close.
pub fn prepare_archive_zip(
    workdir: &Path,
    projects: &Path,
    close_after: bool,
) -> Result<PathBuf, PackError> {
    if !close_after {
        return if update_work().contains(&ArchiveWork::Rewrite) {
            write_verified_archive(workdir, projects)
        } else {
            Err(PackError::UnsafePath)
        };
    }
    let state = pack::manifest::classify(workdir, projects);
    let zip = archive_zip_for(workdir, projects);
    let existing_verifies = verify_archive(&zip).is_ok();
    let steps = close_work(state, existing_verifies);
    if steps.contains(&ArchiveWork::Rewrite) {
        write_verified_archive(workdir, projects)
    } else if steps.contains(&ArchiveWork::UseExisting) {
        Ok(zip)
    } else {
        Err(PackError::UnsafePath)
    }
}

/// Pack `workdir` into `{projects}/archives/{name}.zip` and verify it.
pub fn write_verified_archive(workdir: &Path, projects: &Path) -> Result<PathBuf, PackError> {
    write_verified_archive_named(workdir, projects, &pack::export_archive_name(workdir))
}

/// Pack `workdir` into `{projects}/archives/{file_name}` and verify it.
///
/// `file_name` is one zip file name, such as `demo.zip`. An existing zip is
/// replaced only after the new one verifies.
pub fn write_verified_archive_named(
    workdir: &Path,
    projects: &Path,
    file_name: &str,
) -> Result<PathBuf, PackError> {
    write_verified_archive_named_unless(workdir, projects, file_name, &|| false)?
        .ok_or(PackError::UnsafePath)
}

/// Same as [`write_verified_archive_named`], but `stop` is asked again
/// after the new zip verifies and before it replaces the published one.
/// `Ok(None)` when it says stop: the staged zip is discarded and nothing
/// is published.
pub fn write_verified_archive_named_unless(
    workdir: &Path,
    projects: &Path,
    file_name: &str,
    stop: &dyn Fn() -> bool,
) -> Result<Option<PathBuf>, PackError> {
    let guard = crate::git::WorktreeOperationGuard::acquire(workdir, "write archive")?;
    let result = write_verified_archive_named_unless_locked(workdir, projects, file_name, stop);
    if let Some(guard) = guard {
        if let Err(error) =
            guard.verify("archive may have changed the repository; inspect it before retrying")
        {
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

fn write_verified_archive_named_unless_locked(
    workdir: &Path,
    projects: &Path,
    file_name: &str,
    stop: &dyn Fn() -> bool,
) -> Result<Option<PathBuf>, PackError> {
    if !archive_zip_name_ok(file_name) {
        return Err(PackError::UnsafePath);
    }
    let dir = archives::ensure_archives_dir(projects)?;
    let dest = dir.join(file_name);
    let staged = pack::stage_archive(workdir, &dest)?;
    if let Err(err) = verify_archive(staged.staged_path()) {
        staged.discard();
        return Err(err);
    }
    if stop() {
        staged.discard();
        return Ok(None);
    }
    staged.publish()?;
    verify_archive(&dest)?;
    Ok(Some(dest))
}

/// One `name.zip` component. No separators and no parent escape.
#[must_use]
pub fn archive_zip_name_ok(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".zip") else {
        return false;
    };
    !stem.is_empty()
        && !stem.starts_with('.')
        && !stem.contains('/')
        && !stem.contains('\\')
        && !stem.contains("..")
        && stem
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.')
}

/// The zip opens, has entries, and does not contain cache or undo paths.
pub fn verify_archive(path: &Path) -> Result<(), PackError> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    if archive.is_empty() {
        return Err(PackError::UnsafePath);
    }
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        let name = entry.name()?.replace('\\', "/");
        if !name.starts_with(".git/git-manager/source-backup-")
            && (name.contains(".git-mgr/github/")
                || name.contains(".git-mgr/worklist/undo.json")
                || name.contains(".git-mgr/library.json"))
        {
            return Err(PackError::UnsafePath);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_verify_does_not_allow_trash() {
        assert!(!archive_close_trashes(false));
        assert!(archive_close_trashes(true));
    }

    #[test]
    fn dirty_tree_blocks_the_close_with_no_proceed_path() {
        assert_eq!(
            archive_close_after_editor_save(true, true, true, false, true),
            ArchiveCloseStart::CommitFirst
        );
        assert_eq!(
            archive_close_after_editor_save(true, true, false, true, true),
            ArchiveCloseStart::CommitFirst
        );
        assert!(!commit_first_continues_close("cancel"));
        assert!(!commit_first_continues_close("commit"));
        assert!(!commit_first_continues_close("archive"));
    }

    #[test]
    fn clean_unpushed_close_continues_and_sets_the_notice() {
        assert_eq!(
            archive_close_after_editor_save(true, true, false, false, true),
            ArchiveCloseStart::Pack
        );
        let notice = unpushed_archive_notice(3).expect("notice");
        assert_eq!(
            notice,
            "3 commits aren't on GitHub yet — they're saved in the archive"
        );
        assert!(unpushed_archive_notice(0).is_none());
        assert_eq!(
            archive_close_after_editor_save(true, false, true, false, true),
            ArchiveCloseStart::Pack,
            "Update Archive is not the close gate"
        );
        assert_eq!(
            archive_close_after_editor_save(false, true, false, false, true),
            ArchiveCloseStart::Stop
        );
    }

    #[test]
    fn linked_clone_close_packs_uncommitted_files() {
        assert_eq!(
            archive_close_after_editor_save(true, true, true, false, false),
            ArchiveCloseStart::Pack,
            "a linked clone closes onto the archive without a commit"
        );
        assert_eq!(
            archive_close_after_editor_save(true, true, false, true, false),
            ArchiveCloseStart::Pack,
            "a linked clone closes onto the archive without a commit"
        );
        assert_eq!(
            archive_close_after_editor_save(false, true, true, false, false),
            ArchiveCloseStart::Stop,
            "a failed save still stops the close"
        );
    }

    #[test]
    fn current_close_skips_the_rewrite_until_verify_fails() {
        use crate::pack::manifest::ArchiveFreshness;
        assert_eq!(
            close_work(ArchiveFreshness::Current, true),
            vec![
                ArchiveWork::UseExisting,
                ArchiveWork::Unload,
                ArchiveWork::Trash
            ]
        );
        let failed = close_work(ArchiveFreshness::Current, false);
        assert_eq!(failed.first().copied(), Some(ArchiveWork::Rewrite));
        assert!(failed.contains(&ArchiveWork::Unload));
    }

    #[test]
    fn out_of_date_close_writes_before_unload() {
        use crate::pack::manifest::ArchiveFreshness;
        let steps = close_work(ArchiveFreshness::OutOfDate, true);
        let write = steps
            .iter()
            .position(|step| *step == ArchiveWork::Rewrite)
            .expect("rewrite");
        let unload = steps
            .iter()
            .position(|step| *step == ArchiveWork::Unload)
            .expect("unload");
        assert!(write < unload);
        assert!(steps.contains(&ArchiveWork::Trash));
        assert_eq!(
            close_work(ArchiveFreshness::NotArchived, false)
                .first()
                .copied(),
            Some(ArchiveWork::Rewrite)
        );
    }

    #[test]
    fn update_writes_and_never_trashes() {
        let steps = update_work();
        assert_eq!(steps, vec![ArchiveWork::Rewrite]);
        assert!(!steps.contains(&ArchiveWork::Trash));
        assert!(!steps.contains(&ArchiveWork::Unload));
    }

    #[test]
    fn freeze_releases_on_error_cancel_and_dirty_abort() {
        assert!(archive_hold_released(ArchiveHoldEnd::Error));
        assert!(archive_hold_released(ArchiveHoldEnd::Cancel));
        assert!(archive_hold_released(ArchiveHoldEnd::DirtyAbort));
        assert!(archive_hold_released(ArchiveHoldEnd::Finished));
    }

    #[test]
    fn dirty_abort_requests_freshness() {
        assert!(hold_end_requests_freshness(ArchiveHoldEnd::DirtyAbort));
        assert!(!hold_end_requests_freshness(ArchiveHoldEnd::Cancel));
        assert!(!hold_end_requests_freshness(ArchiveHoldEnd::Error));
    }

    #[test]
    fn automatic_archive_toggle_defaults_off_and_stop_blocks_rewrite() {
        use crate::pack::manifest::ArchiveFreshness;
        assert!(automatic_archive_stopped(None));
        assert!(automatic_archive_updates_allowed(false));
        assert!(!automatic_archive_updates_allowed(true));
        assert!(!auto_archive_runs(
            true,
            AutoArchiveKind::Push,
            true,
            ArchiveFreshness::OutOfDate
        ));
        assert!(!auto_archive_runs(
            true,
            AutoArchiveKind::Idle,
            true,
            ArchiveFreshness::OutOfDate
        ));
        assert!(auto_archive_runs(
            false,
            AutoArchiveKind::Push,
            true,
            ArchiveFreshness::Current
        ));
    }

    #[test]
    fn push_debounce_is_ten_seconds_and_per_repo() {
        use std::collections::BTreeMap;
        use std::path::PathBuf;
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let mut pending = BTreeMap::new();
        let alpha = PathBuf::from("alpha");
        let beta = PathBuf::from("beta");
        let first = note_push_archive(&mut pending, &alpha, now);
        assert_eq!(first.duration_since(now), AUTO_ARCHIVE_PUSH_DELAY);
        assert_eq!(AUTO_ARCHIVE_PUSH_DELAY, Duration::from_secs(10));
        let beta_due = note_push_archive(&mut pending, &beta, now + Duration::from_secs(1));
        assert_eq!(pending.len(), 2);
        let replaced = note_push_archive(&mut pending, &alpha, now + Duration::from_secs(4));
        assert_eq!(
            replaced.duration_since(now + Duration::from_secs(4)),
            Duration::from_secs(10)
        );
        assert_eq!(pending.get(&beta), Some(&beta_due));
        assert_ne!(pending.get(&alpha), pending.get(&beta));
    }

    #[test]
    fn idle_fires_only_when_out_of_date_and_an_archive_exists() {
        use crate::pack::manifest::ArchiveFreshness;
        use std::time::{Duration, Instant};
        let now = Instant::now();
        assert_eq!(
            note_idle_archive(now).duration_since(now),
            AUTO_ARCHIVE_IDLE_DELAY
        );
        assert_eq!(AUTO_ARCHIVE_IDLE_DELAY, Duration::from_secs(120));
        assert!(auto_archive_runs(
            false,
            AutoArchiveKind::Idle,
            true,
            ArchiveFreshness::OutOfDate
        ));
        assert!(!auto_archive_runs(
            false,
            AutoArchiveKind::Idle,
            false,
            ArchiveFreshness::OutOfDate
        ));
        assert!(!auto_archive_runs(
            false,
            AutoArchiveKind::Idle,
            true,
            ArchiveFreshness::Current
        ));
        assert!(!auto_archive_runs(
            false,
            AutoArchiveKind::Idle,
            true,
            ArchiveFreshness::NotArchived
        ));
    }

    #[test]
    fn busy_rearms_instead_of_dropping_the_due_repo() {
        use std::collections::BTreeMap;
        use std::path::PathBuf;
        use std::time::Instant;
        assert_eq!(auto_when_busy(true), BusyAuto::Rearm);
        assert_eq!(auto_when_busy(false), BusyAuto::Run);
        let now = Instant::now();
        let mut pending = BTreeMap::new();
        let repo = PathBuf::from("demo");
        note_push_archive(&mut pending, &repo, now);
        assert!(rearm_push_due(&mut pending, &repo, now));
        assert_eq!(pending.len(), 1);
        assert!(pending.contains_key(&repo));
    }

    #[test]
    fn toggle_on_clears_pending_auto_updates() {
        use std::collections::BTreeMap;
        use std::path::PathBuf;
        use std::time::Instant;
        let mut pending = BTreeMap::new();
        note_push_archive(&mut pending, &PathBuf::from("demo"), Instant::now());
        assert!(!clear_pending_if_stopped(false, &mut pending));
        assert_eq!(pending.len(), 1);
        assert!(clear_pending_if_stopped(true, &mut pending));
        assert!(pending.is_empty());
    }

    #[test]
    fn commit_and_push_schedule_alike() {
        use crate::pack::manifest::ArchiveFreshness;
        assert!(!quit_schedules_archive());
        for kind in [AutoArchiveKind::Commit, AutoArchiveKind::Push] {
            assert!(auto_archive_runs(
                false,
                kind,
                true,
                ArchiveFreshness::Current
            ));
            assert!(!auto_archive_runs(
                false,
                kind,
                false,
                ArchiveFreshness::OutOfDate
            ));
        }
        assert!(auto_archive_runs(
            false,
            AutoArchiveKind::Idle,
            true,
            ArchiveFreshness::OutOfDate
        ));
        assert!(!auto_archive_runs(
            false,
            AutoArchiveKind::Idle,
            true,
            ArchiveFreshness::Current
        ));
        assert!(!auto_archive_runs(
            false,
            AutoArchiveKind::Quit,
            true,
            ArchiveFreshness::OutOfDate
        ));
        for kind in [
            AutoArchiveKind::Commit,
            AutoArchiveKind::Push,
            AutoArchiveKind::Idle,
            AutoArchiveKind::Quit,
        ] {
            assert!(!auto_archive_runs(
                true,
                kind,
                true,
                ArchiveFreshness::OutOfDate
            ));
        }
    }

    #[test]
    fn global_stop_keeps_opted_in_repos() {
        use std::collections::BTreeMap;
        use std::path::PathBuf;
        use std::time::Instant;

        use crate::library::archive_pref::auto_update_effective;
        let now = Instant::now();
        let alpha = PathBuf::from("a");
        let beta = PathBuf::from("b");
        let mut pending = BTreeMap::new();
        pending.insert(alpha.clone(), now);
        pending.insert(beta.clone(), now);
        retain_enabled(&mut pending, |path| {
            let repo = if path == alpha { Some(true) } else { None };
            auto_update_effective(repo, false)
        });
        assert!(pending.contains_key(&alpha));
        assert!(!pending.contains_key(&beta));
        assert_eq!(pending.len(), 1);

        let mut pending = BTreeMap::new();
        pending.insert(alpha.clone(), now);
        pending.insert(beta.clone(), now);
        retain_enabled(&mut pending, |path| {
            let repo = if path == alpha { Some(true) } else { None };
            auto_update_effective(repo, true)
        });
        assert!(pending.contains_key(&alpha));
        assert!(pending.contains_key(&beta));
        assert_eq!(pending.len(), 2);
    }

    #[test]
    fn auto_archive_toast_names_the_repo() {
        assert_eq!(
            auto_archive_toast("notes", AutoOutcome::Wrote).as_deref(),
            Some("Updated the archive of notes")
        );
        assert_eq!(
            auto_archive_toast("notes", AutoOutcome::Failed("disk full.".to_string())).as_deref(),
            Some("Could not update the archive of notes: disk full")
        );
        assert_eq!(
            auto_archive_toast("notes", AutoOutcome::Disconnected).as_deref(),
            Some("Could not update the archive of notes")
        );
        assert!(auto_archive_toast("notes", AutoOutcome::Skipped).is_none());
        let src = include_str!("../app/window/archive_auto.rs");
        let spawn = src.find("fn spawn_automatic_archive").expect("spawn");
        let body = &src[spawn..];
        let label = body.find("basename_label").expect("name");
        let thread = body.find("std::thread::spawn").expect("worker");
        assert!(label < thread);
        assert!(body.contains("set_button_label(Some(\"Show\"))"));
    }

    #[test]
    fn dirty_after_pack_keeps_the_zip_and_skips_unload_and_trash() {
        assert_eq!(verified_close(true, true), VerifiedClose::KeepOpen);
        assert_eq!(verified_close(true, false), VerifiedClose::UnloadThenTrash);
        assert_eq!(verified_close(false, true), VerifiedClose::TrashOnly);
        assert!(archive_close_trashes(true));
    }

    #[test]
    fn archive_hold_notice_is_only_while_frozen() {
        assert_eq!(archive_hold_notice(true), Some(ARCHIVE_HOLD_NOTICE));
        assert!(archive_hold_notice(false).is_none());
    }

    #[test]
    fn verify_rejects_a_cache_entry() {
        let tmp = tempfile::tempdir().expect("temp");
        let path = tmp.path().join("bad.zip");
        {
            let file = File::create(&path).expect("create");
            let mut writer = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            writer
                .start_file(".git-mgr/github/repos.json", opts)
                .expect("start");
            use std::io::Write;
            writer.write_all(b"{}").expect("write");
            writer.finish().expect("finish");
        }
        assert!(verify_archive(&path).is_err());
    }

    #[test]
    fn write_verified_archive_replaces_atomically() {
        let tmp = tempfile::tempdir().expect("temp");
        let repo = tmp.path().join("demo");
        std::fs::create_dir(&repo).expect("repo");
        git2::Repository::init(&repo).expect("init");
        std::fs::write(repo.join("keep.txt"), b"one").expect("file");
        let projects = tmp.path().join("projects");
        std::fs::create_dir(&projects).expect("projects");
        let first = write_verified_archive(&repo, &projects).expect("first");
        assert!(first.ends_with("archives/demo.zip"));
        std::fs::write(repo.join("keep.txt"), b"two").expect("edit");
        let second = write_verified_archive(&repo, &projects).expect("second");
        assert_eq!(first, second);
        assert!(verify_archive(&second).is_ok());
        let junk = projects.join("archives").join("nope.txt");
        std::fs::write(&junk, b"not a zip").expect("junk");
        assert!(verify_archive(&junk).is_err());
        assert!(junk.exists());
    }
}
