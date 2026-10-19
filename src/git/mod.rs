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
//! advertised tip is already local. [`catalog_sync_facts_counted`] fetches
//! when that tip is missing so the pull count is exact, and does not merge.
//! [`fetch_and_pull_upstream`] fetches then [`pull_upstream`] in one call.
//! [`init_repository`] creates a local worktree and writes local `user.name` /
//! `user.email` only. [`ensure_local_git_identity`] writes those keys only when
//! `repo.signature()` is missing (GitHub clones). [`clone_repository`] is an explicit clone via `auth-git2`
//! (credential helper / SSH agent). Confirmed HTTPS github.com clone, Fetch,
//! and Push may use optional [`HttpsPlaintextAuth`]; the token is not written
//! to git config. SSH remotes still use the SSH agent.
//! [`classify_push_readiness`] compares HEAD to the upstream tip without
//! fetch, push, or merge. A linked clone (clone.json on HEAD) is `Refused`
//! before that comparison, and every remote stays blocked until Detach. [`unpublished_ahead_behind`] / [`unpublished_ahead_count`]
//! are that graph (no fetch; capped without upstream). [`pull_upstream`] fast-forwards
//! onto the tracking tip, and on a linked clone also does that when the only local
//! commits are `.git-mgr` metadata. Other local commits on a linked clone are replayed
//! onto that tip when the replay is clean; a conflict merges instead. No push. A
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
mod file_restore;
mod hunk;
mod mgr_commit;
mod remote;
mod reset;
mod resolve;
mod restore;
mod staged_choice;
mod staged_set;
mod stash;
mod status;
mod walk;

pub use align::*;
pub use commit::*;
pub use conflict::*;
pub use discard::*;
pub use file_restore::*;
pub use hunk::*;
pub use mgr_commit::*;
pub use remote::*;
pub use reset::*;
pub use resolve::*;
pub use restore::*;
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

/// Distinct side-branch colors in the View-all list (wraps).
const LANE_COUNT: u8 = 8;

/// Conventional first-line length. Characters, including spaces.
pub const COMMIT_SUBJECT_LIMIT: usize = 50;
/// Conventional wrap width for the commit comment body.
pub const COMMIT_BODY_WIDTH: usize = 72;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
