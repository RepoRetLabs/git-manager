//! Push block for a linked clone (11d0).
//!
//! A repository whose HEAD commit contains `.git-mgr/data/clone.json` is
//! linked to that source. Every push to every remote is refused until Detach
//! removes that link. Commit and Pull stay allowed. The 2026-10-14 decision
//! supersedes build-order v2.1 L433 and R10.3, and the R10.4 reading that
//! own remotes may be pushed while the clone stays linked.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use super::clone_record::{read_clone_state, CloneRecord, CLONE_JSON_REL};
use crate::git::{HttpsPlaintextAuth, PushProgress};
use crate::github::GithubRepoRef;

/// Lower-case `host/path` key for a remote URL: drops the scheme, any
/// `user@`, a trailing slash and a `.git` suffix; scp form becomes a path.
#[must_use]
pub fn normalize_remote_url(url: &str) -> String {
    let mut rest = url.trim().to_ascii_lowercase();
    if let Some((_, after)) = rest.split_once("://") {
        rest = after.to_string();
    }
    if let Some((_, after)) = rest.split_once('@') {
        rest = after.to_string();
    }
    if let Some((host, path)) = rest.split_once(':') {
        if !host.contains('/') {
            rest = format!("{host}/{}", path.trim_start_matches('/'));
        }
    }
    while rest.ends_with('/') {
        rest.pop();
    }
    if let Some(stripped) = rest.strip_suffix(".git") {
        rest = stripped.to_string();
    }
    while rest.ends_with('/') {
        rest.pop();
    }
    rest
}

/// `clone.json` committed on HEAD. While linked, every remote is blocked.
/// After Detach (`"linked": false`), pushes to the user's own remote are
/// allowed, and pushes to a remote pointing at the original source stay blocked.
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
    let state = CloneRecord::parse_state(body)?;
    if state.linked {
        return Some(state.record.source);
    }
    if push_target_matches_source(&repo, &state.record.source) {
        return Some(state.record.source);
    }
    None
}

fn push_target_matches_source(repo: &git2::Repository, source: &GithubRepoRef) -> bool {
    let Ok(head) = repo.head() else {
        return false;
    };
    let Some(branch) = head.shorthand().filter(|s| !s.is_empty()) else {
        return false;
    };
    let Ok(remotes) = crate::git::list_remotes(repo.workdir().unwrap_or_else(|| repo.path()))
    else {
        return false;
    };
    let Ok((remote_name, _)) = crate::git::push_target(repo, branch, &remotes) else {
        return false;
    };
    remote_matches_source(repo, &remote_name, source)
}

fn remote_matches_source(
    repo: &git2::Repository,
    remote_name: &str,
    source: &GithubRepoRef,
) -> bool {
    let Ok(remote) = repo.find_remote(remote_name) else {
        return false;
    };
    let target = format!("github.com/{}", source.slug()).to_ascii_lowercase();
    for raw in [remote.pushurl(), remote.url()].into_iter().flatten() {
        if normalize_remote_url(raw) == target {
            return true;
        }
    }
    false
}

/// Check whether `remote_name` in `workdir` is allowed to push.
/// Linked clones refuse every remote; detached clones refuse any remote
/// whose URL points back at the original clone source.
pub fn check_remote(workdir: &Path, remote_name: &str) -> Result<(), String> {
    let Some(state) = read_clone_state(workdir) else {
        return Ok(());
    };
    if state.linked {
        return Err(linked_push_status(&state.record.source));
    }
    let Ok(repo) = git2::Repository::open(workdir) else {
        return Ok(());
    };
    if remote_matches_source(&repo, remote_name, &state.record.source) {
        return Err(linked_push_status(&state.record.source));
    }
    Ok(())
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
#[path = "push_guard_tests.rs"]
mod tests;
