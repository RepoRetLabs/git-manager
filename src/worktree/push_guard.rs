//! Push block for a linked clone (clone step 11d0).
//!
//! A repository whose HEAD commit contains `.git-mgr/data/clone.json` is
//! linked to that source. Every push to every remote is refused until Detach
//! removes that link. Commit and Pull stay allowed. The 2026-10-14 decision
//! supersedes build-order v2.1 L433 and R10.3, and the R10.4 reading that
//! own remotes may be pushed while the clone stays linked.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use super::clone_record::{CloneRecord, CLONE_JSON_REL};
use crate::git::{HttpsPlaintextAuth, PushProgress};
use crate::github::GithubRepoRef;

/// `clone.json` committed on HEAD. A worktree-only file is not a link.
/// Deleting the worktree file does not unlink; only Detach does.
#[must_use]
pub fn committed_clone_source(workdir: &Path) -> Option<GithubRepoRef> {
    let repo = git2::Repository::open(workdir).ok()?;
    let head = repo.head().ok()?;
    if !head.is_branch() {
        return None;
    }
    let tree = head.peel_to_tree().ok()?;
    let entry = tree.get_path(Path::new(CLONE_JSON_REL)).ok()?;
    let blob = repo.find_blob(entry.id()).ok()?;
    let body = std::str::from_utf8(blob.content()).ok()?;
    CloneRecord::parse(body).map(|record| record.source)
}

/// Status line and the worker's refusal. Same words in both places.
#[must_use]
pub fn linked_push_status(source: &GithubRepoRef) -> String {
    format!(
        "This repository mirrors github.com/{}, so it can't push. Detach it to push your own changes.",
        source.slug()
    )
}

/// Tooltip on the insensitive Push button.
#[must_use]
pub fn linked_push_tooltip(source: &GithubRepoRef) -> String {
    format!("Linked to github.com/{}. Detach to push.", source.slug())
}

/// Push with the link block in front. A linked clone sends nothing.
pub fn push_current_branch_guarded(
    workdir: &Path,
    https_auth: Option<&HttpsPlaintextAuth>,
    progress: Option<&std::sync::mpsc::Sender<PushProgress>>,
    cancelled: Option<&AtomicBool>,
) -> Result<(String, String), git2::Error> {
    if let Some(source) = committed_clone_source(workdir) {
        return Err(git2::Error::from_str(&linked_push_status(&source)));
    }
    crate::git::push_current_branch_with_progress(workdir, https_auth, progress, cancelled)
}

#[cfg(test)]
mod tests;
