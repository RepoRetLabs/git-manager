//! Local Git history, Restore, confirmed commit, conflict resolution,
//! explicit fetch/push, and Initiate Git.
//!
//! Open paths go through [`resolve_git_worktree`] (gitdir files are data).
//! Product code then opens with [`git2::Repository::open`] and walks commits.
//! [`list_commits_page`] is a newest-first slice of that `git log` walk;
//! [`list_all_branch_commits_page`] assigns View-all lanes from oid membership.
//! [`list_commits_touching_path`] lists HEAD first-parent commits that change
//! one jailed path; [`load_path_version_sides`] compares that commit’s blob to
//! the current worktree without checkout.
//! Restore moves one local branch to a commit; it hard-resets the worktree
//! only when that branch is HEAD. Changes mode stages worktree bytes as data
//! and commits the index after UI confirm. [`load_worktree_sides`] reads
//! worktree and index bytes as data for A/B (conflicted paths error).
//! Conflicts mode writes a confirmed resolution as data. Fetch and push run
//! only from explicit UI via
//! `auth-git2` (Push may report pack/transfer counts). Never fetch from open or from file monitors. No hooks.
//! [`ls_remote_branch_oid`] advertises a remote branch tip without updating refs.
//! [`catalog_update_need`] / [`catalog_update_need_for_path`] decide whether a
//! cloned Ctrl+Shift+O catalog row needs Pull (fetch+merge) vs current.
//! [`catalog_sync_facts_for_path`] is that check plus ahead/behind when the
//! advertised tip is already local. The count stops at 99+ and can be
//! cancelled. [`catalog_sync_facts_counted`] is that same local check. It does
//! not fetch. Fetch runs from Pull. A missing tip stays Fetch.
//! A stored depth does not walk commits that were never stored. A pinned
//! clone reports no behind count. Update from source still fetches that
//! depth when the user confirms. The History dropdown fetches parents of the
//! current snapshot when the depth goes up, and writes the shallow boundary
//! when it goes down. It does not move the files or the pin. Choosing a
//! snapshot date checks that commit out, keeps the depth, and pins an older
//! commit. The latest commit stays unpinned. Detach still only removes the
//! link. A stored depth keeps that shallow file, and Restore Link still
//! accepts the repository.
//! [`fetch_and_pull_upstream`] fetches then [`pull_upstream`] in one call.
//! [`init_repository`] creates a local worktree and writes local `user.name` /
//! `user.email` only. [`ensure_local_git_identity`] writes those keys only when
//! `repo.signature()` is missing (GitHub clones). [`clone_repository`] is an explicit clone via `auth-git2`
//! (credential helper / SSH agent). Confirmed HTTPS github.com clone, Fetch,
//! and Push may use optional [`HttpsPlaintextAuth`]; the token is not written
//! to git config. SSH remotes still use the SSH agent.
//! [`classify_push_readiness`] compares HEAD to the upstream tip without
//! fetch, push, or merge. A linked clone's private state blocks Push
//! before that comparison, and every remote stays blocked until Detach. [`unpublished_ahead_behind`] / [`unpublished_ahead_count`]
//! are that graph (no fetch; capped at 99+ with or without upstream, and a
//! finished pair is reused). [`pull_upstream`] fast-forwards
//! onto the tracking tip when safe. A linked clone refuses divergent histories
//! rather than replaying or merging them. No push. A
//! fast-forward checks that tree out before the branch moves, so the worktree matches
//! HEAD. [`add_origin`] sets `origin` once and refuses
//! userinfo. [`set_origin_and_upstream`] writes local origin and the current
//! branch upstream without connecting. [`remove_named_remotes`] deletes named remotes and their branch
//! upstream keys without connecting. [`discard_unstaged`] copies index bytes onto one worktree path
//! (untracked files are unlinked) and does not write the index.
//! [`apply_tracking_sync_checked`] removes the given paths from the index and
//! stages the others in one write. It takes `index.lock` before that write and
//! checks the saved stamp again while the lock is held. It refuses `.git-mgr`
//! and writes nothing for that request. The saved stamp is the checksum of the
//! bytes just written. Cache-tree and resolve-undo stay in that write. The
//! untracked cache and the fsmonitor extension are dropped, because both are
//! stale once entries change. A split index is left unchanged.
//! [`undo_tracking_sync`] takes `index.lock`, checks that stamp again, and
//! renames the lock over the index. Cache-tree and resolve-undo stay. An existing
//! lock writes nothing. A different repository writes nothing. A zero checksum
//! uses a hash of the whole file. On Windows a sharing violation on that
//! rename is retried for about 500ms.
//! [`discard_unstaged_all`] does the same for every unstaged path and skips
//! conflicted paths.
//! [`restore_path_from_commit`] pastes a blob at a commit over the current
//! jailed worktree file (unstaged) and does not write the index.
//! [`list_hunks`] lists git2 working-copy hunks with zero context so nearby
//! edits stay separate; [`stage_hunk`],
//! [`unstage_hunk`], and [`discard_hunk`] apply one hunk as data.
//! [`list_stashes`] lists git2 stashes; [`stash_save`] stashes staged
//! paths only; [`stash_save_path`] stashes one status path;
//! [`stash_save_paths`] stashes those status paths as one stash;
//! [`load_stash_file_sides`] previews a stash path;
//! [`stash_pop`] and [`stash_drop`] apply or remove one stash;
//! [`stash_drop_path`] removes one jailed path from a stash (siblings stay).
//! [`inspect_stash_pop`] compares stash blobs to the worktree; identical
//! paths skip, missing paths apply, HEAD-at-stash copies need a bulk keep
//! rule, and paths edited after the stash keep the newest unless the UI
//! picks otherwise.
//! [`stash_pop_resolved`] writes those choices then drops the stash.
//! [`unstash_path`] writes one jailed path then drops it from that stash’s
//! first-parent diff (restores the parent blob, or removes a stash-only path;
//! drops the stash when it was the last remaining path).
//! [`stash_drop_path`] removes that path from the stash without writing the
//! worktree.
//! [`keep_side_for_path`] maps a bulk Stashed / Latest rule onto one path.
//! [`unstash_all`] pops every stash from newest to oldest using one keep rule.
//! [`load_soft_undo_preview`] names the tip a soft undo would move off
//! (short id, subject, comment, paths).
//! [`soft_undo_last_commit`] moves HEAD to the first parent and keeps the
//! undone tree staged (unpublished tips only). Uncommitted edits that overlap
//! those paths are stashed first. It returns that preview so the GitHub
//! composer can restore the message.

mod align;
mod commit;
mod conflict;
mod discard;
mod divergence;
mod fetch_advertisement;
mod file_restore;
mod hunk;
mod line_stats;
mod remote;
#[allow(dead_code)]
mod repair_journal;
mod reset;
mod resolve;
mod restore;
mod source_update;
mod staged_choice;
mod staged_set;
mod stash;
#[cfg(test)]
mod stash_calls;
mod status;
mod walk;

pub(crate) struct WorktreeBufferLease {
    directory: std::fs::File,
    path: std::path::PathBuf,
}

impl WorktreeBufferLease {
    fn acquire(path: &std::path::Path, operation: i32) -> std::io::Result<Self> {
        use std::os::fd::AsRawFd;
        use std::os::unix::fs::OpenOptionsExt;
        let directory = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_CLOEXEC)
            .open(path)?;
        // SAFETY: the open directory descriptor is retained for the lease lifetime.
        if unsafe { libc::flock(directory.as_raw_fd(), operation | libc::LOCK_NB) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        let lease = Self {
            directory,
            path: path.to_path_buf(),
        };
        lease.verify(path)?;
        Ok(lease)
    }

    pub(crate) fn shared(path: &std::path::Path) -> std::io::Result<Self> {
        Self::acquire(path, libc::LOCK_SH)
    }

    pub(crate) fn same_path(&self, path: &std::path::Path) -> bool {
        self.path == path
    }

    fn exclusive(path: &std::path::Path) -> std::io::Result<Self> {
        Self::acquire(path, libc::LOCK_EX)
    }

    pub(crate) fn verify(&self, path: &std::path::Path) -> std::io::Result<()> {
        use std::os::unix::fs::MetadataExt;
        let held = self.directory.metadata()?;
        let current = std::fs::metadata(path)?;
        let original = std::fs::metadata(&self.path)?;
        if !current.is_dir()
            || held.dev() != current.dev()
            || held.ino() != current.ino()
            || held.dev() != original.dev()
            || held.ino() != original.ino()
        {
            return Err(std::io::Error::other("worktree directory changed"));
        }
        Ok(())
    }
}

pub(crate) struct WorktreeOperationGuard {
    repo: git2::Repository,
    lock: Option<repair_journal::RepairOperationLock>,
}

impl WorktreeOperationGuard {
    pub(crate) fn acquire(
        path: &std::path::Path,
        action: &str,
    ) -> Result<Option<Self>, git2::Error> {
        let repo = match open_repository(path) {
            Ok(repo) => repo,
            Err(error) if error.code() == git2::ErrorCode::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let lock = repair_journal::lock_sync_operation(&repo, action)?;
        require_no_repair_journal(&repo)?;
        Ok(Some(Self { repo, lock }))
    }

    pub(crate) fn verify(&self, uncertainty: &str) -> Result<(), git2::Error> {
        repair_journal::verify_sync_lock(self.lock.as_ref(), &self.repo, uncertainty)
    }
}

pub(crate) fn with_worktree_operation<T>(
    path: &std::path::Path,
    action: &str,
    operation: impl FnOnce() -> Result<T, git2::Error>,
) -> Result<T, git2::Error> {
    let guard = WorktreeOperationGuard::acquire(path, action)?;
    let result = operation();
    if let Some(guard) = guard {
        if let Err(error) = guard.verify(&format!(
            "{action} may have changed the repository; inspect it before retrying"
        )) {
            return Err(match result {
                Ok(_) => error,
                Err(operation_error) => {
                    git2::Error::from_str(&format!("{operation_error}; {error}"))
                }
            });
        }
    }
    result
}

pub(crate) fn with_worktree_operation_io<T>(
    path: &std::path::Path,
    action: &str,
    operation: impl FnOnce() -> std::io::Result<T>,
) -> std::io::Result<T> {
    let guard = WorktreeOperationGuard::acquire(path, action)
        .map_err(|error| std::io::Error::other(error.message().to_string()))?;
    let result = operation();
    if let Some(guard) = guard {
        if let Err(error) = guard.verify(&format!(
            "{action} may have changed the repository; inspect it before retrying"
        )) {
            return Err(match result {
                Ok(_) => std::io::Error::other(error.message().to_string()),
                Err(operation_error) => {
                    std::io::Error::other(format!("{operation_error}; {}", error.message()))
                }
            });
        }
    }
    result
}

#[cfg(test)]
pub(crate) fn test_repair_lock_can_be_acquired(path: &std::path::Path) -> bool {
    open_repository(path)
        .ok()
        .and_then(|repo| repair_journal::lock_repair_operation(&repo).ok())
        .is_some()
}

#[cfg(test)]
pub(crate) fn with_repair_lock_for_test<T>(
    path: &std::path::Path,
    operation: impl FnOnce() -> T,
) -> T {
    let repo = open_repository(path).expect("repo");
    let _lock = repair_journal::lock_repair_operation(&repo).expect("repair lock");
    operation()
}

pub use align::*;
pub use commit::*;
pub use conflict::*;
pub use discard::*;
pub use divergence::{create_divergence_backup, DivergenceReview};
pub(crate) use divergence::{
    repair_pending_message, require_no_repair_journal, validate_backup_objects,
    verify_backup_history,
};
pub use file_restore::*;
pub use hunk::*;
pub use line_stats::*;
pub(crate) use remote::check_repair_for_pull;
pub use remote::*;
pub use reset::*;
pub use resolve::*;
pub use restore::*;
#[cfg(test)]
pub(crate) use source_update::apply_source_update;
pub use source_update::SourceUpdatePlan;
pub(crate) use source_update::{
    apply_source_update_reporting, preview_source_update, require_unchanged_clone_baseline,
    source_owned_paths, source_update_fraction, source_update_is_current,
    source_update_progress_copy, source_update_waiting_copy, SourceUpdateProgress,
    SourceUpdateStep,
};
pub use staged_choice::*;
pub use stash::*;
pub use status::*;
pub use walk::*;

#[cfg(test)]
pub(crate) use align::split_display_lines;
pub(crate) use conflict::{
    blob_from_index, blob_mode, buffer_index_entry, head_text, index_text, merge_head_oid,
    worktree_rel, worktree_text,
};
pub(crate) use staged_set::StagedSet;
pub(crate) use status::{
    blocks_pull, has_uncommitted_mgr_change, keep_ours_for_mgr_images, mgr_data_image,
    worktree_status,
};
pub(crate) use walk::{blob_text_at, is_unborn_or_missing_head, parse_object_id};

/// SHA-1 hex length. [`git2::Oid::from_str`] zero-pads shorter strings.
const COMMIT_ID_HEX_LEN: usize = 40;

/// One libgit2 pack window. The 64-bit library default is 1 GiB.
pub(crate) const PACK_WINDOW_BYTES: usize = 16 * 1024 * 1024;
/// Pack windows mapped at once. The 64-bit library default is 8 GiB.
pub(crate) const PACK_MAPPED_LIMIT: usize = 64 * 1024 * 1024;
/// Pack files kept mapped. The library default `0` is unlimited.
pub(crate) const PACK_FILE_LIMIT: usize = 16;

/// Cap process-wide libgit2 pack maps.
///
/// `main` calls this before any worker thread. A dropped `Repository` does
/// not drop those maps, and the library default file limit is unlimited.
pub(crate) fn cap_pack_windows() {
    // SAFETY: `main` calls this before any worker thread. The pack-window
    // test calls it on one thread and restores the previous limits.
    unsafe {
        let _ = git2::opts::set_mwindow_size(PACK_WINDOW_BYTES);
        let _ = git2::opts::set_mwindow_mapped_limit(PACK_MAPPED_LIMIT);
        let _ = git2::opts::set_mwindow_file_limit(PACK_FILE_LIMIT);
    }
}

/// Distinct side-branch colors in the View-all list (wraps).
const LANE_COUNT: u8 = 8;

/// Conventional first-line length. Characters, including spaces.
pub const COMMIT_SUBJECT_LIMIT: usize = 50;
/// Conventional wrap width for the commit comment body.
pub const COMMIT_BODY_WIDTH: usize = 72;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
