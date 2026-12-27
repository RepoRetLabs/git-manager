//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::collections::HashMap;
use std::fmt;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use auth_git2::GitAuthenticator;

#[cfg(test)]
thread_local! {
    pub(super) static BEFORE_PULL_REF_COMMIT: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        std::cell::RefCell::new(None);
    pub(super) static AFTER_FETCH_BEFORE_PULL: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        std::cell::RefCell::new(None);
}

#[cfg(test)]
fn after_fetch_before_pull() {
    AFTER_FETCH_BEFORE_PULL.with(|hook| {
        if let Some(hook) = hook.borrow_mut().take() {
            hook();
        }
    });
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteInfo {
    pub name: String,
    pub url: String,
}

/// Relative paths under `.git/` to watch for live local refresh. Not fetch.
pub const GIT_WATCH_RELATIVE: &[&str] = &["HEAD", "index", "packed-refs", "MERGE_HEAD", "refs"];

/// Open `path` and list remotes from local config. Does not connect.
pub fn list_remotes(path: &Path) -> Result<Vec<RemoteInfo>, git2::Error> {
    remotes_of(&open_repository(path)?)
}

fn remotes_of(repo: &git2::Repository) -> Result<Vec<RemoteInfo>, git2::Error> {
    let names = repo.remotes()?;
    let mut out = Vec::new();
    for name in names.iter().flatten() {
        if name.is_empty() {
            continue;
        }
        let remote = repo.find_remote(name)?;
        out.push(RemoteInfo {
            name: name.to_string(),
            url: remote.url().unwrap_or("").to_string(),
        });
    }
    Ok(out)
}

/// Delete named remotes and clear `branch.<name>.remote` / `.merge` when
/// that upstream named one of them. Does not connect. Local commits stay.
pub fn remove_named_remotes(path: &Path, names: &[&str]) -> Result<Vec<String>, git2::Error> {
    with_worktree_operation(path, "remove repository remotes", || {
        remove_named_remotes_inner(path, names)
    })
}

fn remove_named_remotes_inner(path: &Path, names: &[&str]) -> Result<Vec<String>, git2::Error> {
    let repo = open_repository(path)?;
    let mut want = Vec::new();
    for name in names {
        if name.is_empty() || want.iter().any(|have: &String| have == *name) {
            continue;
        }
        if repo.find_remote(name).is_ok() {
            want.push((*name).to_string());
        }
    }
    if want.is_empty() {
        return Ok(Vec::new());
    }
    let mut tracked = Vec::new();
    if let Ok(branches) = repo.branches(Some(git2::BranchType::Local)) {
        for item in branches {
            let Ok((branch, _)) = item else {
                continue;
            };
            let Ok(Some(branch_name)) = branch.name() else {
                continue;
            };
            if branch_name.is_empty() {
                continue;
            }
            let key = format!("branch.{branch_name}.remote");
            let Ok(configured) = repo.config()?.get_string(&key) else {
                continue;
            };
            if want.iter().any(|name| name == &configured) {
                tracked.push(branch_name.to_string());
            }
        }
    }
    let mut removed = Vec::new();
    for name in &want {
        repo.remote_delete(name)?;
        removed.push(name.clone());
    }
    if !tracked.is_empty() {
        let mut config = repo.config()?;
        for branch_name in &tracked {
            let _ = config.remove(&format!("branch.{branch_name}.remote"));
            let _ = config.remove(&format!("branch.{branch_name}.merge"));
        }
    }
    Ok(removed)
}

/// Write local `origin` to `url` and point the current branch at it.
///
/// An existing origin is updated. A missing origin is added. Refuses an empty
/// URL and any URL that contains userinfo. Does not fetch, push, or connect.
pub fn set_origin_and_upstream(path: &Path, url: &str) -> Result<(), git2::Error> {
    with_worktree_operation(path, "set origin and upstream", || {
        set_origin_and_upstream_inner(path, url)
    })
}

fn set_origin_and_upstream_inner(path: &Path, url: &str) -> Result<(), git2::Error> {
    let url = url.trim();
    if url.is_empty() {
        return Err(git2::Error::from_str("origin URL is empty"));
    }
    if url.contains('@') {
        return Err(git2::Error::from_str(
            "origin URL must not contain userinfo",
        ));
    }
    let repo = open_repository(path)?;
    if repo.find_remote("origin").is_ok() {
        repo.remote_set_url("origin", url)?;
    } else {
        repo.remote("origin", url)?;
    }
    let Ok(head) = repo.head() else {
        return Ok(());
    };
    let Some(name) = head.shorthand() else {
        return Ok(());
    };
    if name.is_empty() || name.contains(['\n', '\r']) {
        return Ok(());
    }
    let mut config = repo.config()?;
    config.set_str(&format!("branch.{name}.remote"), "origin")?;
    config.set_str(
        &format!("branch.{name}.merge"),
        &format!("refs/heads/{name}"),
    )?;
    Ok(())
}

/// `origin` if present, else the first remote.
#[must_use]
pub fn default_remote_name(remotes: &[RemoteInfo]) -> Option<&str> {
    remotes
        .iter()
        .find(|remote| remote.name == "origin")
        .or(remotes.first())
        .map(|remote| remote.name.as_str())
}

/// Username + password for one HTTPS domain. Debug/Display redact the password.
#[derive(Clone, PartialEq, Eq)]
pub struct HttpsPlaintextAuth {
    domain: String,
    username: String,
    password: String,
}

impl HttpsPlaintextAuth {
    /// GitHub HTTPS git with an OAuth access token (`x-access-token`).
    #[must_use]
    pub fn github_oauth(token: impl Into<String>) -> Self {
        Self {
            domain: "github.com".into(),
            username: "x-access-token".into(),
            password: token.into(),
        }
    }

    #[must_use]
    pub fn domain(&self) -> &str {
        &self.domain
    }

    #[must_use]
    pub fn username(&self) -> &str {
        &self.username
    }

    #[must_use]
    pub fn password(&self) -> &str {
        &self.password
    }
}

impl fmt::Debug for HttpsPlaintextAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpsPlaintextAuth")
            .field("domain", &self.domain)
            .field("username", &self.username)
            .field("password", &"[redacted]")
            .finish()
    }
}

impl fmt::Display for HttpsPlaintextAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "HttpsPlaintextAuth {{ domain: {}, username: {}, password: [redacted] }}",
            self.domain, self.username
        )
    }
}

pub(crate) fn git_authenticator(https_auth: Option<&HttpsPlaintextAuth>) -> GitAuthenticator {
    let mut auth = GitAuthenticator::new();
    if let Some(creds) = https_auth {
        auth = auth.add_plaintext_credentials(creds.domain(), creds.username(), creds.password());
    }
    auth
}

/// Fetch `remote` using `auth-git2`. Does not merge or checkout.
/// `https_auth` is optional GitHub HTTPS OAuth; SSH remotes ignore it.
pub fn fetch_remote(
    path: &Path,
    remote: &str,
    https_auth: Option<&HttpsPlaintextAuth>,
) -> Result<(), git2::Error> {
    fetch_remote_stoppable(path, remote, https_auth, None)
}

/// Same as [`fetch_remote`]. `cancel` stops the fetch at the next credential,
/// side-band, or transfer check.
pub fn fetch_remote_stoppable(
    path: &Path,
    remote: &str,
    https_auth: Option<&HttpsPlaintextAuth>,
    cancel: Option<&AtomicBool>,
) -> Result<(), git2::Error> {
    if walk_is_cancelled(cancel) {
        return Err(git2::Error::from_str("fetch cancelled"));
    }
    let repo = open_repository(path)?;
    let lock = super::repair_journal::lock_sync_operation(&repo, "fetch")?;
    super::require_no_repair_journal(&repo)?;
    let mut remote = repo.find_remote(remote)?;
    let authenticator = git_authenticator(https_auth);
    let git_config = repo.config()?;
    let mut callbacks = git2::RemoteCallbacks::new();
    let mut creds = authenticator.credentials(&git_config);
    callbacks.credentials(move |url, username, allowed| {
        if walk_is_cancelled(cancel) {
            return Err(git2::Error::from_str("fetch cancelled"));
        }
        creds(url, username, allowed)
    });
    callbacks.sideband_progress(move |_| !walk_is_cancelled(cancel));
    callbacks.transfer_progress(move |_| !walk_is_cancelled(cancel));
    let mut options = git2::FetchOptions::new();
    options.remote_callbacks(callbacks);
    remote.fetch::<&str>(&[], Some(&mut options), None)?;
    super::repair_journal::verify_sync_lock(
        lock.as_ref(),
        &repo,
        "fetch may have updated local references",
    )
}

fn stored_linked_depth(path: &Path) -> Result<Option<u64>, git2::Error> {
    Ok(
        crate::worktree::clone_record::read_clone_state_checked(path)?
            .filter(|state| state.linked)
            .and_then(|state| state.depth),
    )
}

fn clone_is_pinned(path: &Path) -> Result<bool, git2::Error> {
    Ok(
        crate::worktree::clone_record::read_clone_state_checked(path)?
            .is_some_and(|state| state.linked && state.pinned),
    )
}

/// Behind count for a depth-limited clone. `0` is known only when HEAD is
/// already that tip. Any other tip is Fetch, with no walk.
fn limited_sync_facts(head: git2::Oid, remote: git2::Oid) -> CatalogSyncFacts {
    if head == remote {
        catalog_sync_even()
    } else {
        CatalogSyncFacts {
            need: CatalogUpdateNeed::Fetch,
            ahead: 0,
            behind: 0,
            counts_known: false,
        }
    }
}

/// Set the history depth from the History tab.
///
/// A higher step fetches parents of the current snapshot. A lower step writes
/// `.git/shallow` so a later history walk stops at that limit, then records
/// the number. The files, the branch, and the pin stay. Objects past the
/// boundary may remain on disk. A later raise fetches them again.
pub fn apply_history_depth(path: &Path, depth: Option<u64>) -> Result<(), git2::Error> {
    let state = crate::worktree::clone_record::read_clone_state_checked(path)?
        .ok_or_else(|| git2::Error::from_str("not a cloned repository"))?;
    if !state.linked {
        return Err(git2::Error::from_str("not a linked clone"));
    }
    if state.depth == depth {
        return Ok(());
    }
    let raise = match (state.depth, depth) {
        (Some(have), Some(want)) => want > have,
        (Some(_), None) => true,
        _ => false,
    };
    if raise {
        if history_depth_is_local(path, depth)? {
            return record_local_history_depth(path, depth);
        }
        load_earlier_commits(path, depth)?;
        if let Some(depth) = depth {
            // The fetch can leave a deeper shallow cut. The dropdown number wins.
            limit_stored_history(path, depth)?;
        }
        Ok(())
    } else {
        let depth = depth.ok_or_else(|| git2::Error::from_str("history depth cannot shrink"))?;
        limit_stored_history(path, depth)?;
        crate::worktree::clone_record::record_history_depth(path, Some(depth))
    }
}

const SNAPSHOT_REF: &str = "refs/git-manager/snapshot";

/// Check out `sha` on a linked clone.
///
/// The object is fetched into [`SNAPSHOT_REF`] when it, or a parent the stored
/// depth still needs, is not already local. `refs/remotes/origin` stays where
/// it is. A tracked or staged change refuses. An untracked file stays. The
/// stored depth stays. An older commit is pinned. The advertised tip is not.
pub fn move_linked_snapshot(path: &Path, sha: &str) -> Result<(), git2::Error> {
    if !snapshot_sha_ok(sha) {
        return Err(git2::Error::from_str("snapshot commit is not a commit id"));
    }
    let sha = sha.to_ascii_lowercase();
    let oid = git2::Oid::from_str(&sha)?;
    let state = crate::worktree::clone_record::read_clone_state_checked(path)?
        .ok_or_else(|| git2::Error::from_str("not a cloned repository"))?;
    if !state.linked {
        return Err(git2::Error::from_str("not a linked clone"));
    }
    refuse_snapshot_edits(path)?;
    let repo = open_repository(path)?;
    super::require_no_repair_journal(&repo)?;
    if index_tracks_mgr(&repo)? {
        return Err(git2::Error::from_str(
            "Turn .git-mgr tracking off before choosing a snapshot.",
        ));
    }
    let head = repo
        .head()
        .map_err(|_| git2::Error::from_str("snapshot clone has no branch"))?;
    if !head.is_branch() {
        return Err(git2::Error::from_str("snapshot clone has no branch"));
    }
    let branch = head
        .shorthand()
        .ok_or_else(|| git2::Error::from_str("snapshot clone has no branch"))?
        .to_string();
    let remote_name = repo
        .config()
        .ok()
        .and_then(|config| config.get_string(&format!("branch.{branch}.remote")).ok())
        .unwrap_or_else(|| "origin".to_string());
    let remote = repo.find_remote(&remote_name)?;
    let url = remote.url().unwrap_or("").to_string();
    drop(remote);
    let head_oid = head
        .target()
        .ok_or_else(|| git2::Error::from_str("snapshot clone has no branch"))?;
    drop(head);
    if !snapshot_history_local(&repo, oid, state.depth) {
        if state.depth.is_some() && !super::shallow_clone_url(&url) {
            return Err(git2::Error::from_str(
                "this remote cannot fetch at the stored depth",
            ));
        }
        fetch_snapshot_object(&repo, &remote_name, &sha, state.depth)?;
    }
    let tip = advertised_branch_tip(&repo, &remote_name, &branch)?;
    let pinned = oid != tip;
    let moved = head_oid != oid;
    if moved {
        checkout_linked_snapshot(&repo, &branch, oid)?;
    }
    point_snapshot_ref(&repo, oid)?;
    drop(repo);
    crate::worktree::clone_record::record_chosen_snapshot(path, pinned)?;
    if moved {
        if let Some(depth) = state.depth {
            limit_stored_history(path, depth)?;
        }
    }
    Ok(())
}

/// Check out the advertised tip and leave it unpinned.
///
/// One git fetch at the stored depth. No commit list is downloaded. The link
/// and the depth stay, and a later update can follow newer commits.
pub fn follow_linked_source(path: &Path) -> Result<(), git2::Error> {
    let state = crate::worktree::clone_record::read_clone_state_checked(path)?
        .ok_or_else(|| git2::Error::from_str("not a cloned repository"))?;
    if !state.linked {
        return Err(git2::Error::from_str("not a linked clone"));
    }
    let repo = open_repository(path)?;
    let head = repo
        .head()
        .map_err(|_| git2::Error::from_str("snapshot clone has no branch"))?;
    if !head.is_branch() {
        return Err(git2::Error::from_str("snapshot clone has no branch"));
    }
    let branch = head
        .shorthand()
        .ok_or_else(|| git2::Error::from_str("snapshot clone has no branch"))?
        .to_string();
    let remote_name = repo
        .config()
        .ok()
        .and_then(|config| config.get_string(&format!("branch.{branch}.remote")).ok())
        .unwrap_or_else(|| "origin".to_string());
    let tip = advertised_branch_tip(&repo, &remote_name, &branch)?;
    drop(head);
    drop(repo);
    move_linked_snapshot(path, &tip.to_string())
}

fn snapshot_sha_ok(sha: &str) -> bool {
    sha.len() == 40 && sha.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn refuse_snapshot_edits(path: &Path) -> Result<(), git2::Error> {
    let status = super::load_status(path)?;
    let blocked = status.entries.iter().any(|entry| {
        entry.staged.is_some()
            || matches!(entry.unstaged, Some(kind) if kind != super::StatusKind::Untracked)
    });
    if blocked {
        Err(git2::Error::from_str(
            "Commit or discard changes before choosing a snapshot.",
        ))
    } else {
        Ok(())
    }
}

fn index_tracks_mgr(repo: &git2::Repository) -> Result<bool, git2::Error> {
    let index = repo.index()?;
    Ok(index.iter().any(|entry| {
        std::str::from_utf8(&entry.path)
            .is_ok_and(|path| path == ".git-mgr" || path.starts_with(".git-mgr/"))
    }))
}

/// The commit and every parent inside `depth` are already in the object store.
fn snapshot_history_local(repo: &git2::Repository, oid: git2::Oid, depth: Option<u64>) -> bool {
    if repo.find_commit(oid).is_err() {
        return false;
    }
    let Some(depth) = depth else {
        return true;
    };
    use std::collections::{HashSet, VecDeque};
    let mut queue = VecDeque::new();
    let mut seen = HashSet::new();
    queue.push_back((oid, 0u64));
    seen.insert(oid);
    while let Some((id, generation)) = queue.pop_front() {
        let Ok(commit) = repo.find_commit(id) else {
            return false;
        };
        if generation == depth {
            continue;
        }
        for index in 0..commit.parent_count() {
            let Ok(parent) = commit.parent_id(index) else {
                return false;
            };
            if repo.find_commit(parent).is_err() {
                return false;
            }
            if seen.insert(parent) {
                queue.push_back((parent, generation + 1));
            }
        }
    }
    true
}

fn fetch_snapshot_object(
    repo: &git2::Repository,
    remote_name: &str,
    sha: &str,
    depth: Option<u64>,
) -> Result<(), git2::Error> {
    let lock = super::repair_journal::lock_sync_operation(repo, "fetch")?;
    let mut callbacks = git2::RemoteCallbacks::new();
    callbacks.credentials(move |_url, _username, _allowed| {
        Err(git2::Error::new(
            git2::ErrorCode::Auth,
            git2::ErrorClass::Http,
            super::ANON_CLONE_REFUSED,
        ))
    });
    let fetch_depth = match depth {
        Some(depth) => super::linked_fetch_depth(depth)?,
        None => 0,
    };
    let mut options = git2::FetchOptions::new();
    options.depth(fetch_depth);
    options.download_tags(git2::AutotagOption::None);
    options.remote_callbacks(callbacks);
    let spec = format!("+{sha}:{SNAPSHOT_REF}");
    let mut remote = repo.find_remote(remote_name)?;
    remote.fetch(&[&spec], Some(&mut options), Some("snapshot"))?;
    super::repair_journal::verify_sync_lock(
        lock.as_ref(),
        repo,
        "fetch may have updated local references",
    )?;
    Ok(())
}

fn advertised_branch_tip(
    repo: &git2::Repository,
    remote_name: &str,
    branch: &str,
) -> Result<git2::Oid, git2::Error> {
    let mut remote = repo.find_remote(remote_name)?;
    let mut callbacks = git2::RemoteCallbacks::new();
    callbacks.credentials(move |_url, _username, _allowed| {
        Err(git2::Error::new(
            git2::ErrorCode::Auth,
            git2::ErrorClass::Http,
            super::ANON_CLONE_REFUSED,
        ))
    });
    let connection = remote.connect_auth(git2::Direction::Fetch, Some(callbacks), None)?;
    let want = format!("refs/heads/{branch}");
    connection
        .list()?
        .iter()
        .find(|head| head.name() == want)
        .map(git2::RemoteHead::oid)
        .ok_or_else(|| git2::Error::from_str("the source tip could not be read"))
}

fn point_snapshot_ref(repo: &git2::Repository, oid: git2::Oid) -> Result<(), git2::Error> {
    repo.reference(SNAPSHOT_REF, oid, true, "snapshot")?;
    Ok(())
}

fn checkout_linked_snapshot(
    repo: &git2::Repository,
    branch: &str,
    oid: git2::Oid,
) -> Result<(), git2::Error> {
    let commit = repo
        .find_commit(oid)
        .map_err(|_| git2::Error::from_str("snapshot commit is not in the clone"))?;
    let local = format!("refs/heads/{branch}");
    let mut reference = repo.find_reference(&local)?;
    reference.set_target(oid, "snapshot")?;
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.force().disable_filters(true);
    repo.checkout_tree(commit.as_object(), Some(&mut checkout))?;
    repo.set_head(&local)?;
    Ok(())
}

/// Hide commits beyond `depth` generations from the checked-out snapshot.
///
/// Fetch depth counts every parent, not only the first. Generation 0 is that
/// snapshot. Commits at `depth` that still have parents become the shallow
/// roots. A real root inside the window is not listed. When every commit
/// already fits, the shallow file is removed. Libgit2 reads that file when
/// the repository opens, and `revwalk` stops at those roots. `Commit::parent`
/// still returns an object that remains on disk, so this function drops the
/// open repository before it replaces the file.
fn limit_stored_history(path: &Path, depth: u64) -> Result<(), git2::Error> {
    let repo = open_repository(path)?;
    let head = repo
        .head()
        .and_then(|head| head.peel_to_commit())
        .map_err(|_| git2::Error::from_str("clone has no snapshot commit"))?;
    let boundary = shallow_boundary(&repo, head.id(), depth)?;
    let git_dir = repo.path().to_path_buf();
    drop(head);
    drop(repo);
    write_shallow_boundary(&git_dir, &boundary)
}

/// Parent ids stored in the commit object.
///
/// A shallow graft hides those ids from `parent_count`. The bytes are still
/// the original commit, so a later depth can see parents that remain on disk.
fn commit_parent_ids(commit: &git2::Commit<'_>) -> Vec<git2::Oid> {
    let Some(header) = commit.raw_header() else {
        return Vec::new();
    };
    header
        .lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("parent ")?.trim();
            if rest.len() < 40 {
                return None;
            }
            git2::Oid::from_str(&rest[..40]).ok()
        })
        .collect()
}

fn history_depth_is_local(path: &Path, depth: Option<u64>) -> Result<bool, git2::Error> {
    let repo = open_repository(path)?;
    let head = repo
        .head()
        .and_then(|head| head.peel_to_commit())
        .map_err(|_| git2::Error::from_str("clone has no snapshot commit"))?;
    stored_history_present(&repo, head.id(), depth)
}

fn stored_history_present(
    repo: &git2::Repository,
    head: git2::Oid,
    depth: Option<u64>,
) -> Result<bool, git2::Error> {
    use std::collections::{HashSet, VecDeque};

    let mut queue = VecDeque::new();
    let mut seen = HashSet::new();
    queue.push_back((head, 0u64));
    while let Some((oid, generation)) = queue.pop_front() {
        if !seen.insert(oid) {
            continue;
        }
        let Ok(commit) = repo.find_commit(oid) else {
            return Ok(false);
        };
        if depth.is_some_and(|depth| generation == depth) {
            continue;
        }
        for parent in commit_parent_ids(&commit) {
            if repo.find_commit(parent).is_err() {
                return Ok(false);
            }
            queue.push_back((parent, generation.saturating_add(1)));
        }
    }
    Ok(true)
}

fn record_local_history_depth(path: &Path, depth: Option<u64>) -> Result<(), git2::Error> {
    match depth {
        Some(depth) => {
            limit_stored_history(path, depth)?;
            crate::worktree::clone_record::store_history_depth(path, Some(depth))
        }
        None => {
            let repo = open_repository(path)?;
            let git_dir = repo.path().to_path_buf();
            drop(repo);
            write_shallow_boundary(&git_dir, &[])?;
            crate::worktree::clone_record::store_history_depth(path, None)
        }
    }
}

/// Mark every local commit whose parent object is missing, then write
/// `.git/shallow`.
///
/// A ref can name a commit that is not the snapshot. Fetch reads that ref
/// while it negotiates. A missing parent there is `object not found` before
/// any pack arrives. Commits whose parents are still on disk stay out of the
/// file, so a depth of 0 does not hide history the machine already has.
fn seal_shallow_holes(path: &Path) -> Result<(), git2::Error> {
    use std::collections::{HashSet, VecDeque};

    let repo = open_repository(path)?;
    let mut queue = VecDeque::new();
    let mut seen = HashSet::new();
    let mut boundary = Vec::new();
    if let Ok(references) = repo.references() {
        for reference in references.flatten() {
            if let Ok(commit) = reference.peel_to_commit() {
                queue.push_back(commit.id());
            }
        }
    }
    while let Some(oid) = queue.pop_front() {
        if !seen.insert(oid) {
            continue;
        }
        let Ok(commit) = repo.find_commit(oid) else {
            continue;
        };
        let parents = commit_parent_ids(&commit);
        let mut missing = false;
        for parent in parents {
            if repo.find_commit(parent).is_ok() {
                queue.push_back(parent);
            } else {
                missing = true;
            }
        }
        if missing {
            boundary.push(oid);
        }
    }
    boundary.sort_unstable();
    boundary.dedup();
    let git_dir = repo.path().to_path_buf();
    drop(repo);
    write_shallow_boundary(&git_dir, &boundary)
}

fn restore_shallow_bytes(git_dir: &Path, saved: Option<&[u8]>) {
    let shallow = git_dir.join("shallow");
    match saved {
        Some(bytes) => {
            let _ = std::fs::write(&shallow, bytes);
        }
        None => {
            let _ = std::fs::remove_file(&shallow);
        }
    }
}

fn shallow_boundary(
    repo: &git2::Repository,
    head: git2::Oid,
    depth: u64,
) -> Result<Vec<git2::Oid>, git2::Error> {
    use std::collections::{HashSet, VecDeque};

    let mut queue = VecDeque::new();
    let mut seen = HashSet::new();
    queue.push_back((head, 0u64));
    seen.insert(head);
    let mut boundary = Vec::new();
    while let Some((oid, generation)) = queue.pop_front() {
        let commit = repo
            .find_commit(oid)
            .map_err(|_| git2::Error::from_str("clone has no snapshot commit"))?;
        let parents = commit_parent_ids(&commit);
        if generation == depth {
            if !parents.is_empty() {
                boundary.push(oid);
            }
            continue;
        }
        if parents
            .iter()
            .any(|parent| repo.find_commit(*parent).is_err())
        {
            boundary.push(oid);
            continue;
        }
        for parent in parents {
            if seen.insert(parent) {
                queue.push_back((parent, generation + 1));
            }
        }
    }
    boundary.sort_unstable();
    boundary.dedup();
    Ok(boundary)
}

fn write_shallow_boundary(git_dir: &Path, boundary: &[git2::Oid]) -> Result<(), git2::Error> {
    let shallow = git_dir.join("shallow");
    if boundary.is_empty() {
        return match std::fs::remove_file(&shallow) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(git2::Error::from_str(&err.to_string())),
        };
    }
    let mut body = String::new();
    for oid in boundary {
        body.push_str(&oid.to_string());
        body.push('\n');
    }
    let temp = git_dir.join(".shallow-git-manager");
    std::fs::write(&temp, body).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    if let Err(err) = std::fs::rename(&temp, &shallow) {
        let _ = std::fs::remove_file(&temp);
        return Err(git2::Error::from_str(&err.to_string()));
    }
    Ok(())
}

/// Parents of the checked-out snapshot, up to `depth`. `None` is the rest of
/// that commit's history.
///
/// The worktree, the branch, and the pin stay on that commit. The refspec
/// names the snapshot id, so a newer tip is not downloaded and the
/// remote-tracking branch is not moved to it.
pub fn load_earlier_commits(path: &Path, depth: Option<u64>) -> Result<(), git2::Error> {
    let state = crate::worktree::clone_record::read_clone_state_checked(path)?
        .ok_or_else(|| git2::Error::from_str("not a cloned repository"))?;
    if !state.linked {
        return Err(git2::Error::from_str("not a linked clone"));
    }
    match (state.depth, depth) {
        (None, _) => {
            return Err(git2::Error::from_str(
                "this clone already has its full history",
            ));
        }
        (Some(have), Some(want)) if want < have => {
            return Err(git2::Error::from_str("history depth cannot shrink"));
        }
        (Some(have), Some(want)) if want == have => return Ok(()),
        _ => {}
    }
    deepen_snapshot(path, depth)?;
    crate::worktree::clone_record::store_history_depth(path, depth)
}

fn deepen_snapshot(path: &Path, depth: Option<u64>) -> Result<(), git2::Error> {
    let repo = open_repository(path)?;
    super::require_no_repair_journal(&repo)?;
    let head = repo
        .head()
        .map_err(|_| git2::Error::from_str("snapshot clone has no branch"))?;
    if !head.is_branch() {
        return Err(git2::Error::from_str("snapshot clone has no branch"));
    }
    let remote_name = head
        .shorthand()
        .and_then(|branch| {
            repo.config()
                .ok()
                .and_then(|config| config.get_string(&format!("branch.{branch}.remote")).ok())
        })
        .unwrap_or_else(|| "origin".to_string());
    let remote = repo.find_remote(&remote_name)?;
    let url = remote.url().unwrap_or("").to_string();
    if !super::shallow_clone_url(&url) {
        return Err(git2::Error::from_str(
            "this remote cannot fetch at the stored depth",
        ));
    }
    drop(remote);
    let context = FetchContext::read(&repo, &remote_name).ok_or_else(|| {
        git2::Error::from_str("source-tip evidence is unavailable; no clone files were replaced")
    })?;
    let fetch_depth = match depth {
        Some(depth) => super::linked_fetch_depth(depth)?,
        None => i32::MAX,
    };
    let spec = format!("{}:{}", context.head, context.upstream_ref);
    let git_dir = repo.path().to_path_buf();
    let saved_shallow = std::fs::read(git_dir.join("shallow")).ok();
    drop(head);
    drop(repo);
    if let Err(err) = seal_shallow_holes(path) {
        restore_shallow_bytes(&git_dir, saved_shallow.as_deref());
        return Err(err);
    }
    let repo = open_repository(path)?;
    let fetched = fetch_sealed_snapshot(&repo, &remote_name, &spec, fetch_depth);
    if fetched.is_err() {
        restore_shallow_bytes(&git_dir, saved_shallow.as_deref());
    }
    fetched
}

fn fetch_sealed_snapshot(
    repo: &git2::Repository,
    remote_name: &str,
    spec: &str,
    fetch_depth: i32,
) -> Result<(), git2::Error> {
    let lock = super::repair_journal::lock_sync_operation(repo, "fetch")?;
    let mut callbacks = git2::RemoteCallbacks::new();
    callbacks.credentials(move |_url, _username, _allowed| {
        Err(git2::Error::new(
            git2::ErrorCode::Auth,
            git2::ErrorClass::Http,
            super::ANON_CLONE_REFUSED,
        ))
    });
    let mut options = git2::FetchOptions::new();
    options.depth(fetch_depth);
    options.download_tags(git2::AutotagOption::None);
    options.remote_callbacks(callbacks);
    let mut remote = repo.find_remote(remote_name)?;
    remote.fetch(&[spec], Some(&mut options), Some("earlier"))?;
    super::repair_journal::verify_sync_lock(
        lock.as_ref(),
        repo,
        "fetch may have updated local references",
    )?;
    Ok(())
}

/// Fetch the tracked branch at the stored depth. No tags. No other branches.
fn fetch_at_stored_depth(
    path: &Path,
    remote_name: &str,
    depth: u64,
    https_auth: Option<&HttpsPlaintextAuth>,
) -> Result<Option<FetchObservation>, git2::Error> {
    let repo = open_repository(path)?;
    super::require_no_repair_journal(&repo)?;
    let remote = repo.find_remote(remote_name)?;
    let url = remote.url().unwrap_or("");
    if !super::shallow_clone_url(url) {
        return Err(git2::Error::from_str(
            "this remote cannot fetch at the stored depth",
        ));
    }
    let context = FetchContext::read(&repo, remote_name).ok_or_else(|| {
        git2::Error::from_str("source-tip evidence is unavailable; no clone files were replaced")
    })?;
    let spec = format!("+{}:{}", context.source_ref, context.upstream_ref);
    let depth = super::linked_fetch_depth(depth)?;
    drop(remote);
    let lock = super::repair_journal::lock_sync_operation(&repo, "fetch")?;
    let authenticator = git_authenticator(https_auth);
    let git_config = repo.config()?;
    let mut callbacks = git2::RemoteCallbacks::new();
    let mut creds = authenticator.credentials(&git_config);
    callbacks.credentials(move |url, username, allowed| creds(url, username, allowed));
    let mut options = git2::FetchOptions::new();
    options.depth(depth);
    options.download_tags(git2::AutotagOption::None);
    options.remote_callbacks(callbacks);
    let mut remote = repo.find_remote(remote_name)?;
    remote.fetch(&[&spec], Some(&mut options), None)?;
    super::repair_journal::verify_sync_lock(
        lock.as_ref(),
        &repo,
        "fetch may have updated local references",
    )?;
    drop(remote);
    drop(repo);
    let repo = open_repository(path)?;
    let advertised_tip = repo.refname_to_id(&context.upstream_ref)?;
    Ok(Some(FetchObservation {
        context,
        advertised_tip,
        github_source_tip_confirmed: false,
    }))
}

fn walk_is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
}

fn graph_walk_cancelled() -> git2::Error {
    git2::Error::from_str("graph walk cancelled")
}

fn graph_count_cache() -> &'static Mutex<HashMap<(git2::Oid, git2::Oid), (usize, usize)>> {
    static CACHE: OnceLock<Mutex<HashMap<(git2::Oid, git2::Oid), (usize, usize)>>> =
        OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Commits reachable from `tip` and not from `other`, stopping at `limit`.
///
/// No topological sort. That sort reads the whole history before the first
/// commit, so a cap and a cancel flag would not run until the walk finished.
fn count_exclusive(
    repo: &git2::Repository,
    tip: git2::Oid,
    other: git2::Oid,
    cancel: Option<&AtomicBool>,
    limit: usize,
) -> Result<usize, git2::Error> {
    if walk_is_cancelled(cancel) {
        return Err(graph_walk_cancelled());
    }
    let mut walk = repo.revwalk()?;
    walk.push(tip)?;
    walk.hide(other)?;
    let mut count = 0usize;
    for oid in walk {
        if walk_is_cancelled(cancel) {
            return Err(graph_walk_cancelled());
        }
        oid?;
        count += 1;
        if count >= limit {
            break;
        }
    }
    Ok(count)
}

/// Ahead and behind, capped at [`UNPUBLISHED_AHEAD_CAP`] plus one.
///
/// The extra one is what the GitHub labels render as `99+`. The same pair of
/// commits keeps the same answer, so a finished count is reused.
fn ahead_behind_limited(
    repo: &git2::Repository,
    head: git2::Oid,
    upstream: git2::Oid,
    cancel: Option<&AtomicBool>,
) -> Result<(usize, usize), git2::Error> {
    if head == upstream {
        return Ok((0, 0));
    }
    if !walk_is_cancelled(cancel) {
        if let Some(cached) = graph_count_cache()
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .get(&(head, upstream))
            .copied()
        {
            return Ok(cached);
        }
    }
    let limit = UNPUBLISHED_AHEAD_CAP.saturating_add(1);
    let ahead = count_exclusive(repo, head, upstream, cancel, limit)?;
    let behind = count_exclusive(repo, upstream, head, cancel, limit)?;
    let mut cache = graph_count_cache()
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    if cache.len() >= 128 {
        cache.clear();
    }
    cache.insert((head, upstream), (ahead, behind));
    Ok((ahead, behind))
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FetchContext {
    branch: String,
    head: git2::Oid,
    remote: String,
    source_ref: String,
    upstream_ref: String,
    fetch_configuration_digest: Vec<u8>,
    git_dir_identity: (u64, u64),
    workdir_identity: (u64, u64),
}

impl FetchContext {
    fn read(repo: &git2::Repository, selected_remote: &str) -> Option<Self> {
        let head = repo.head().ok()?;
        if !head.is_branch() || repo.head_detached().ok()? {
            return None;
        }
        let branch = head.shorthand()?.to_owned();
        let config = repo.config().ok()?;
        let remote = config.get_string(&format!("branch.{branch}.remote")).ok()?;
        let source_ref = config.get_string(&format!("branch.{branch}.merge")).ok()?;
        if remote != selected_remote || !source_ref.starts_with("refs/heads/") {
            return None;
        }
        let configured_remote = repo.find_remote(&remote).ok()?;
        let fetch_refspec_bytes = configured_remote.fetch_refspecs().ok()?;
        let refspecs: Vec<_> = configured_remote
            .refspecs()
            .filter(|refspec| refspec.direction() == git2::Direction::Fetch)
            .collect();
        if refspecs.len() != fetch_refspec_bytes.iter_bytes().count() {
            return None;
        }
        let upstream_ref = repo
            .branch_upstream_name(&format!("refs/heads/{branch}"))
            .ok()?
            .as_str()?
            .to_owned();
        if !fetch_refspec_maps_to(&refspecs, &source_ref, &upstream_ref) {
            return None;
        }
        let mut digest = glib::Checksum::new(glib::ChecksumType::Sha256)?;
        for value in
            std::iter::once(configured_remote.url_bytes()).chain(fetch_refspec_bytes.iter_bytes())
        {
            digest.update(&(value.len() as u64).to_be_bytes());
            digest.update(value);
        }
        let git_dir = std::fs::metadata(repo.path()).ok()?;
        let workdir = std::fs::metadata(repo.workdir()?).ok()?;
        Some(Self {
            branch,
            head: head.target()?,
            remote,
            source_ref,
            upstream_ref,
            fetch_configuration_digest: digest.digest(),
            git_dir_identity: (git_dir.dev(), git_dir.ino()),
            workdir_identity: (workdir.dev(), workdir.ino()),
        })
    }
}

fn fetch_refspec_maps_to(
    refspecs: &[git2::Refspec<'_>],
    source_ref: &str,
    upstream_ref: &str,
) -> bool {
    let mut matched = false;
    for refspec in refspecs {
        if refspec.src().is_none() || refspec.dst().is_none() {
            return false;
        }
        if !refspec.src_matches(source_ref) {
            continue;
        }
        let Ok(destination) = refspec.transform(source_ref) else {
            return false;
        };
        if destination.as_str() != Some(upstream_ref) || matched {
            return false;
        }
        matched = true;
    }
    matched
}

#[derive(Clone, Debug)]
pub(crate) struct FetchObservation {
    context: FetchContext,
    advertised_tip: git2::Oid,
    github_source_tip_confirmed: bool,
}

impl FetchObservation {
    #[cfg(test)]
    pub(crate) fn for_test(repo: &git2::Repository, remote: &str, tip: git2::Oid) -> Self {
        Self {
            context: FetchContext::read(repo, remote).expect("fetch context"),
            advertised_tip: tip,
            github_source_tip_confirmed: true,
        }
    }

    pub(crate) fn source_ref(&self) -> &str {
        &self.context.source_ref
    }

    /// A successful fetch already at HEAD needs no replacement or API lookup.
    pub(crate) fn is_current(&self, repo: &git2::Repository) -> bool {
        self.context.head == self.advertised_tip
            && FetchContext::read(repo, &self.context.remote).as_ref() == Some(&self.context)
            && repo.refname_to_id(&self.context.upstream_ref).ok() == Some(self.advertised_tip)
    }

    pub(crate) fn confirm_github_source_tip(&mut self, source_tip: git2::Oid) -> bool {
        self.github_source_tip_confirmed = source_tip == self.advertised_tip;
        self.github_source_tip_confirmed
    }

    pub(super) fn matches_tracking(
        &self,
        repo: &git2::Repository,
        branch: &str,
        upstream: git2::Oid,
    ) -> Option<bool> {
        if !self.github_source_tip_confirmed
            || self.context.branch != branch
            || FetchContext::read(repo, &self.context.remote).as_ref() != Some(&self.context)
        {
            return None;
        }
        Some(self.advertised_tip == upstream)
    }
}

pub(crate) fn fetch_for_pull(
    path: &Path,
    remote: &str,
    https_auth: Option<&HttpsPlaintextAuth>,
) -> Result<Option<FetchObservation>, git2::Error> {
    crate::worktree::clone_record::require_source_updates_allowed(path)?;
    let repo = open_repository(path)?;
    super::require_no_repair_journal(&repo)?;
    if let Some(depth) = stored_linked_depth(path)? {
        return fetch_at_stored_depth(path, remote, depth, https_auth);
    }
    let Some(context) = FetchContext::read(&repo, remote) else {
        fetch_remote(path, remote, https_auth)?;
        return Ok(None);
    };
    let advertised =
        super::fetch_advertisement::fetch(path, remote, &context.source_ref, https_auth)?;
    Ok(advertised.map(|advertised_tip| FetchObservation {
        context,
        advertised_tip,
        github_source_tip_confirmed: false,
    }))
}

/// Advertised remote tip for `branch` (`ls-remote`). Does not update refs.
pub fn ls_remote_branch_oid(
    path: &Path,
    remote: &str,
    branch: &str,
    https_auth: Option<&HttpsPlaintextAuth>,
) -> Result<git2::Oid, git2::Error> {
    let repo = open_repository(path)?;
    let mut remote = repo.find_remote(remote)?;
    let authenticator = git_authenticator(https_auth);
    let git_config = repo.config()?;
    let mut callbacks = git2::RemoteCallbacks::new();
    callbacks.credentials(authenticator.credentials(&git_config));
    let connection = remote.connect_auth(git2::Direction::Fetch, Some(callbacks), None)?;
    let want = format!("refs/heads/{branch}");
    let list = connection.list()?;
    list.iter()
        .find(|head| head.name() == want)
        .or_else(|| list.iter().find(|head| head.name() == "HEAD"))
        .map(git2::RemoteHead::oid)
        .ok_or_else(|| git2::Error::from_str("remote branch not found"))
}

/// Whether a cloned catalog row needs Fetch, Pull, or is current.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogUpdateNeed {
    Current,
    Fetch,
    Pull,
}

/// `ls-remote` plus a local graph against the advertised tip.
///
/// [`CatalogSyncFacts::counts_known`] is false when that tip is not in the
/// local object database. Ahead and behind are then zero; the caller keeps
/// the tracking-ref graph for any count it already has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CatalogSyncFacts {
    /// Same classify as [`catalog_update_need_for_path`].
    pub need: CatalogUpdateNeed,
    /// Commits on HEAD that are not on the remote tip, when that tip is local.
    pub ahead: usize,
    /// Commits on the remote tip that are not on HEAD, when that tip is local.
    pub behind: usize,
    /// Remote tip object is already local, so [`Self::ahead`] and [`Self::behind`] are exact.
    pub counts_known: bool,
}

/// Classify HEAD vs tracking vs advertised remote tip.
///
/// `ahead_behind` is the capped graph of `(head, remote)` when tracking already
/// matches that remote oid. Does not fetch.
#[must_use]
pub fn catalog_update_need(
    head: Option<git2::Oid>,
    tracking: Option<git2::Oid>,
    remote: Option<git2::Oid>,
    ahead_behind: Option<(usize, usize)>,
) -> CatalogUpdateNeed {
    let Some(remote) = remote else {
        return CatalogUpdateNeed::Current;
    };
    if head == Some(remote) {
        return CatalogUpdateNeed::Current;
    }
    if tracking != Some(remote) {
        return CatalogUpdateNeed::Fetch;
    }
    match ahead_behind {
        Some((_, 0)) | None => CatalogUpdateNeed::Current,
        Some((_, _)) => CatalogUpdateNeed::Pull,
    }
}

fn catalog_sync_even() -> CatalogSyncFacts {
    CatalogSyncFacts {
        need: CatalogUpdateNeed::Current,
        ahead: 0,
        behind: 0,
        counts_known: true,
    }
}

/// Local `ls-remote` classify. Does not fetch.
///
/// A missing tip stays [`CatalogUpdateNeed::Fetch`]. Fetch runs when the user
/// pulls, not while a row is only being counted. [`CatalogUpdateNeed::Current`]
/// does not fetch.
#[cfg_attr(not(test), allow(dead_code))]
pub fn catalog_sync_facts_counted(
    path: &Path,
    https_auth: Option<&HttpsPlaintextAuth>,
) -> Result<CatalogSyncFacts, git2::Error> {
    catalog_sync_facts_for_path(path, https_auth)
}

/// `ls-remote` plus local graph. Does not fetch, merge, or checkout.
#[cfg_attr(not(test), allow(dead_code))]
pub fn catalog_update_need_for_path(
    path: &Path,
    https_auth: Option<&HttpsPlaintextAuth>,
) -> Result<CatalogUpdateNeed, git2::Error> {
    catalog_sync_facts_for_path(path, https_auth).map(|facts| facts.need)
}

/// `ls-remote` plus ahead/behind when the advertised tip is already local.
///
/// Does not fetch, merge, or checkout. A missing tip object is
/// [`CatalogUpdateNeed::Fetch`] with [`CatalogSyncFacts::counts_known`] false.
pub fn catalog_sync_facts_for_path(
    path: &Path,
    https_auth: Option<&HttpsPlaintextAuth>,
) -> Result<CatalogSyncFacts, git2::Error> {
    catalog_sync_facts_for_path_stoppable(path, https_auth, None)
}

/// Same as [`catalog_sync_facts_for_path`]. `cancel` stops the commit count.
pub fn catalog_sync_facts_for_path_stoppable(
    path: &Path,
    https_auth: Option<&HttpsPlaintextAuth>,
    cancel: Option<&AtomicBool>,
) -> Result<CatalogSyncFacts, git2::Error> {
    if walk_is_cancelled(cancel) {
        return Err(graph_walk_cancelled());
    }
    crate::worktree::clone_record::require_source_updates_allowed(path)?;
    if clone_is_pinned(path)? {
        return Ok(catalog_sync_even());
    }
    let limited = stored_linked_depth(path)?.is_some();
    let repo = open_repository(path)?;
    let head = match repo.head() {
        Ok(head) => head,
        Err(err) if is_unborn_or_missing_head(&err) => {
            return Ok(catalog_sync_even());
        }
        Err(err) => return Err(err),
    };
    if repo.head_detached()? || !head.is_branch() {
        return Ok(catalog_sync_even());
    }
    let Some(head_oid) = head.target() else {
        return Ok(catalog_sync_even());
    };
    let branch = head
        .shorthand()
        .filter(|name| !name.is_empty())
        .ok_or_else(|| git2::Error::from_str("detached HEAD"))?
        .to_string();
    drop(head);
    let remotes = remotes_of(&repo)?;
    let Some(remote_name) = default_remote_name(&remotes).map(str::to_owned) else {
        return Ok(catalog_sync_even());
    };
    let tracking = upstream_tracking_oid(&repo, &branch)?;
    drop(repo);
    let remote_oid = ls_remote_branch_oid(path, &remote_name, &branch, https_auth)?;
    if walk_is_cancelled(cancel) {
        return Err(graph_walk_cancelled());
    }
    if limited {
        return Ok(limited_sync_facts(head_oid, remote_oid));
    }
    let repo = open_repository(path)?;
    let counts_known = repo.find_commit(remote_oid).is_ok();
    let ahead_behind = if counts_known {
        match ahead_behind_limited(&repo, head_oid, remote_oid, cancel) {
            Ok(counts) => Some(counts),
            Err(err) if err.message().contains("cancelled") => return Err(err),
            Err(_) => None,
        }
    } else {
        None
    };
    let (ahead, behind) = ahead_behind.unwrap_or((0, 0));
    let need = catalog_update_need(
        Some(head_oid),
        tracking,
        Some(remote_oid),
        if tracking == Some(remote_oid) {
            ahead_behind
        } else {
            None
        },
    );
    Ok(CatalogSyncFacts {
        need,
        ahead,
        behind,
        counts_known,
    })
}

/// Pack or transfer counts for one Push progress tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PushProgress {
    pub current: usize,
    pub total: usize,
}

/// Fraction for a progress bar. `0` total stays `0.0` (pulse instead).
#[must_use]
pub fn push_progress_fraction(progress: PushProgress) -> f64 {
    if progress.total == 0 {
        0.0
    } else {
        (progress.current as f64 / progress.total as f64).clamp(0.0, 1.0)
    }
}

#[must_use]
pub fn push_progress_copy(progress: PushProgress) -> String {
    if progress.total == 0 {
        "Pushing…".to_string()
    } else {
        format!("Pushing {}/{}", progress.current, progress.total)
    }
}

/// Step name and count for the inactive Push button. Unknown size stays **Pushing…**.
#[must_use]
pub fn push_progress_button_copy(progress: PushProgress) -> String {
    if progress.total == 0 {
        "Pushing…".to_string()
    } else {
        format!("Pushing {} / {}", progress.current, progress.total)
    }
}

/// Push the current local branch to its upstream, else `{default}/{branch}`.
/// No force. Refuses detached HEAD and missing remotes.
/// `https_auth` is optional GitHub HTTPS OAuth; SSH remotes ignore it.
#[cfg(test)]
pub fn push_current_branch(
    path: &Path,
    https_auth: Option<&HttpsPlaintextAuth>,
) -> Result<(String, String), git2::Error> {
    push_current_branch_with_progress(path, https_auth, None, None)
}

/// Same as [`push_current_branch`], reporting pack/transfer counts when `progress` is set.
/// `cancelled` stops the push at the next credential, side-band, or negotiation check.
pub fn push_current_branch_with_progress(
    path: &Path,
    https_auth: Option<&HttpsPlaintextAuth>,
    progress: Option<&std::sync::mpsc::Sender<PushProgress>>,
    cancelled: Option<&AtomicBool>,
) -> Result<(String, String), git2::Error> {
    let repo = open_repository(path)?;
    let lock = super::repair_journal::lock_sync_operation(&repo, "Push")?;
    super::require_no_repair_journal(&repo)?;
    if repo.head_detached()? {
        return Err(git2::Error::from_str("detached HEAD"));
    }
    let head = repo.head()?;
    if !head.is_branch() {
        return Err(git2::Error::from_str("detached HEAD"));
    }
    let branch = head
        .shorthand()
        .filter(|name| !name.is_empty())
        .ok_or_else(|| git2::Error::from_str("detached HEAD"))?
        .to_string();
    let remotes = remotes_of(&repo)?;
    let (remote_name, dst) = push_target(&repo, &branch, &remotes)?;
    let refspec = format!("refs/heads/{branch}:{dst}");
    let mut remote = repo.find_remote(&remote_name)?;
    let authenticator = git_authenticator(https_auth);
    let git_config = repo.config()?;
    let mut callbacks = git2::RemoteCallbacks::new();
    let mut creds = authenticator.credentials(&git_config);
    callbacks.credentials(move |url, username, allowed| {
        if cancelled.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
            return Err(git2::Error::from_str("push cancelled"));
        }
        creds(url, username, allowed)
    });
    callbacks
        .sideband_progress(move |_| !cancelled.is_some_and(|flag| flag.load(Ordering::SeqCst)));
    callbacks.push_negotiation(move |_| {
        if cancelled.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
            Err(git2::Error::from_str("push cancelled"))
        } else {
            Ok(())
        }
    });
    if let Some(tx) = progress {
        let pack_tx = tx.clone();
        let send_tx = tx.clone();
        callbacks.pack_progress(move |_stage, current, total| {
            let _ = pack_tx.send(PushProgress { current, total });
        });
        callbacks.push_transfer_progress(move |current, total, _bytes| {
            let _ = send_tx.send(PushProgress { current, total });
        });
    }
    let mut options = git2::PushOptions::new();
    options.remote_callbacks(callbacks);
    remote.push(&[&refspec], Some(&mut options))?;
    super::repair_journal::verify_sync_lock(
        lock.as_ref(),
        &repo,
        "Push may have updated the remote",
    )?;
    Ok((remote_name, dst))
}

pub(crate) fn push_target(
    repo: &git2::Repository,
    branch: &str,
    remotes: &[RemoteInfo],
) -> Result<(String, String), git2::Error> {
    let local_ref = format!("refs/heads/{branch}");
    if let (Ok(remote), Ok(upstream)) = (
        repo.branch_upstream_remote(&local_ref),
        repo.branch_upstream_name(&local_ref),
    ) {
        let remote = remote.as_str().unwrap_or("").to_string();
        let upstream = upstream.as_str().unwrap_or("");
        if !remote.is_empty() {
            let prefix = format!("refs/remotes/{remote}/");
            let dst = upstream
                .strip_prefix(&prefix)
                .map(|rest| format!("refs/heads/{rest}"))
                .unwrap_or_else(|| format!("refs/heads/{branch}"));
            return Ok((remote, dst));
        }
    }
    let remote = default_remote_name(remotes)
        .ok_or_else(|| git2::Error::from_str("no remotes configured"))?
        .to_string();
    Ok((remote, format!("refs/heads/{branch}")))
}

/// Short id length in Debug/Display (T4).
const TIP_SHORT_LEN: usize = 7;

/// One commit tip for Push classify (full id + subject). Debug shows the short id.
#[derive(Clone, PartialEq, Eq)]
pub struct CommitTip {
    pub(crate) id: String,
    pub(crate) subject: String,
}

impl CommitTip {
    fn from_commit(commit: &git2::Commit<'_>) -> Self {
        Self {
            id: commit.id().to_string(),
            subject: commit.summary().unwrap_or("").to_string(),
        }
    }

    #[must_use]
    #[allow(dead_code)]
    pub fn id(&self) -> &str {
        &self.id
    }

    #[must_use]
    pub fn short_id(&self) -> &str {
        let end = self.id.len().min(TIP_SHORT_LEN);
        &self.id[..end]
    }

    #[must_use]
    pub fn subject(&self) -> &str {
        &self.subject
    }
}

impl fmt::Debug for CommitTip {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommitTip")
            .field("id", &self.short_id())
            .field("subject", &self.subject)
            .finish()
    }
}

impl fmt::Display for CommitTip {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.short_id(), self.subject)
    }
}

/// Why Push is refused before ahead/behind is considered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PushRefusal {
    /// HEAD commits `.git-mgr/data/clone.json`. Every remote is blocked.
    LinkedClone {
        source: crate::github::GithubRepoRef,
    },
}

/// HEAD versus the upstream tracking tip. Does not fetch, push, or merge.
///
/// [`PushReadiness::Refused`] is checked first. A linked clone never falls
/// through to ahead/behind.
#[derive(Clone, PartialEq, Eq)]
pub enum PushReadiness {
    Even {
        head: CommitTip,
        upstream: CommitTip,
    },
    Ahead {
        head: CommitTip,
        upstream: CommitTip,
    },
    Behind {
        head: CommitTip,
        upstream: CommitTip,
    },
    Diverged {
        head: CommitTip,
        upstream: CommitTip,
    },
    NoUpstream {
        head: CommitTip,
    },
    Refused(PushRefusal),
}

impl PushReadiness {
    #[must_use]
    #[allow(dead_code)]
    pub fn may_push(&self) -> bool {
        matches!(self, Self::Ahead { .. } | Self::NoUpstream { .. })
    }

    #[must_use]
    pub fn head(&self) -> &CommitTip {
        match self {
            Self::Even { head, .. }
            | Self::Ahead { head, .. }
            | Self::Behind { head, .. }
            | Self::Diverged { head, .. }
            | Self::NoUpstream { head } => head,
            Self::Refused(_) => refused_tip(),
        }
    }

    #[must_use]
    pub fn upstream(&self) -> Option<&CommitTip> {
        match self {
            Self::Even { upstream, .. }
            | Self::Ahead { upstream, .. }
            | Self::Behind { upstream, .. }
            | Self::Diverged { upstream, .. } => Some(upstream),
            Self::NoUpstream { .. } | Self::Refused(_) => None,
        }
    }
}

fn refused_tip() -> &'static CommitTip {
    static TIP: std::sync::OnceLock<CommitTip> = std::sync::OnceLock::new();
    TIP.get_or_init(|| CommitTip {
        id: String::new(),
        subject: String::new(),
    })
}

/// What Push should do after classify (T6–T8). There is no force action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushAction {
    SkipEven,
    ConfirmPush,
    PauseForPull,
}

/// Map readiness to the Push UI. Does not fetch, push, or merge.
#[must_use]
pub fn push_action(readiness: &PushReadiness) -> PushAction {
    match readiness {
        PushReadiness::Even { .. } => PushAction::SkipEven,
        PushReadiness::Ahead { .. } | PushReadiness::NoUpstream { .. } => PushAction::ConfirmPush,
        PushReadiness::Behind { .. } | PushReadiness::Diverged { .. } => PushAction::PauseForPull,
        // Confirm returns before this. SkipEven is not shown for a link block.
        PushReadiness::Refused(_) => PushAction::SkipEven,
    }
}

/// Result of merging the upstream tracking tip into HEAD. Does not push.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullResult {
    FastForward,
    Merged,
    Conflicts,
}

/// Pull that continues after the user committed a conflict resolution.
///
/// [`ContinuePull::Current`] changes no files. A pulled fast-forward or clean
/// merge does. Conflicts are only paths that still overlap; paths the merge
/// could combine stay out of the conflict list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContinuePull {
    /// Upstream is already in HEAD. The worktree is left as committed.
    Current,
    /// Fast-forward or a clean merge. `Conflicts` is not used here.
    Pulled(PullResult),
    /// Overlapping paths still conflict. Other paths are merged, not conflicted.
    Conflicts,
}

impl fmt::Debug for PushReadiness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Even { head, upstream } => f
                .debug_struct("Even")
                .field("head", &head.short_id())
                .field("upstream", &upstream.short_id())
                .finish(),
            Self::Ahead { head, upstream } => f
                .debug_struct("Ahead")
                .field("head", &head.short_id())
                .field("upstream", &upstream.short_id())
                .finish(),
            Self::Behind { head, upstream } => f
                .debug_struct("Behind")
                .field("head", &head.short_id())
                .field("upstream", &upstream.short_id())
                .finish(),
            Self::Diverged { head, upstream } => f
                .debug_struct("Diverged")
                .field("head", &head.short_id())
                .field("upstream", &upstream.short_id())
                .finish(),
            Self::NoUpstream { head } => f
                .debug_struct("NoUpstream")
                .field("head", &head.short_id())
                .finish(),
            Self::Refused(PushRefusal::LinkedClone { source }) => f
                .debug_struct("Refused")
                .field("linked", &format!("github.com/{}", source.slug()))
                .finish(),
        }
    }
}

impl fmt::Display for PushReadiness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Even { head, upstream } => {
                write!(f, "Even {{ head: {head}, upstream: {upstream} }}")
            }
            Self::Ahead { head, upstream } => {
                write!(f, "Ahead {{ head: {head}, upstream: {upstream} }}")
            }
            Self::Behind { head, upstream } => {
                write!(f, "Behind {{ head: {head}, upstream: {upstream} }}")
            }
            Self::Diverged { head, upstream } => {
                write!(f, "Diverged {{ head: {head}, upstream: {upstream} }}")
            }
            Self::NoUpstream { head } => write!(f, "NoUpstream {{ head: {head} }}"),
            Self::Refused(PushRefusal::LinkedClone { source }) => {
                write!(f, "Refused {{ linked: github.com/{} }}", source.slug())
            }
        }
    }
}

fn commit_tip(repo: &git2::Repository, oid: git2::Oid) -> Result<CommitTip, git2::Error> {
    Ok(CommitTip::from_commit(&repo.find_commit(oid)?))
}

pub(super) fn upstream_tracking_oid(
    repo: &git2::Repository,
    branch: &str,
) -> Result<Option<git2::Oid>, git2::Error> {
    let local_ref = format!("refs/heads/{branch}");
    if let Ok(name) = repo.branch_upstream_name(&local_ref) {
        if let Some(name) = name.as_str().filter(|name| !name.is_empty()) {
            match repo.refname_to_id(name) {
                Ok(oid) => return Ok(Some(oid)),
                Err(err) if err.code() == git2::ErrorCode::NotFound => {}
                Err(err) => return Err(err),
            }
        }
    }
    let remotes = remotes_of(repo)?;
    let Some(remote) = default_remote_name(&remotes) else {
        return Ok(None);
    };
    let tracking = format!("refs/remotes/{remote}/{branch}");
    match repo.refname_to_id(&tracking) {
        Ok(oid) => Ok(Some(oid)),
        Err(err) if err.code() == git2::ErrorCode::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

fn classify_oids(
    repo: &git2::Repository,
    head: git2::Oid,
    upstream: git2::Oid,
) -> Result<PushReadiness, git2::Error> {
    let head_tip = commit_tip(repo, head)?;
    let upstream_tip = commit_tip(repo, upstream)?;
    if head == upstream {
        return Ok(PushReadiness::Even {
            head: head_tip,
            upstream: upstream_tip,
        });
    }
    let (ahead, behind) = ahead_behind_limited(repo, head, upstream, None)?;
    Ok(match (ahead, behind) {
        (_, 0) => PushReadiness::Ahead {
            head: head_tip,
            upstream: upstream_tip,
        },
        (0, _) => PushReadiness::Behind {
            head: head_tip,
            upstream: upstream_tip,
        },
        _ => PushReadiness::Diverged {
            head: head_tip,
            upstream: upstream_tip,
        },
    })
}

/// Cap for unpublished commit counts shown in GitHub-tab Push chrome.
pub const UNPUBLISHED_AHEAD_CAP: usize = 99;

/// Ahead and behind vs the upstream tracking tip.
///
/// Does not fetch. No upstream: `(HEAD length capped, 0)`. Unborn/detached: `None`.
#[must_use]
pub fn unpublished_ahead_behind(path: &Path) -> Option<(usize, usize)> {
    unpublished_ahead_behind_stoppable(path, None)
}

/// Same as [`unpublished_ahead_behind`]. `cancel` stops the commit count.
///
/// A cancelled walk is `None` and is not cached.
#[must_use]
pub fn unpublished_ahead_behind_stoppable(
    path: &Path,
    cancel: Option<&AtomicBool>,
) -> Option<(usize, usize)> {
    if walk_is_cancelled(cancel) {
        return None;
    }
    let repo = open_repository(path).ok()?;
    let head = repo.head().ok()?;
    if repo.head_detached().ok()? || !head.is_branch() {
        return None;
    }
    let head_oid = head.target()?;
    let branch = head.shorthand().filter(|name| !name.is_empty())?;
    match upstream_tracking_oid(&repo, branch) {
        Ok(Some(upstream)) => ahead_behind_limited(&repo, head_oid, upstream, cancel).ok(),
        Ok(None) => count_commits_capped_stoppable(&repo, head_oid, cancel).map(|ahead| (ahead, 0)),
        Err(_) => None,
    }
}

/// How many commits on HEAD are not on the upstream tracking tip.
///
/// Does not fetch. No upstream: walks HEAD (capped). Unborn/detached: `None`.
#[must_use]
pub fn unpublished_ahead_count(path: &Path) -> Option<usize> {
    unpublished_ahead_behind(path).map(|(ahead, _)| ahead)
}

fn count_commits_capped_stoppable(
    repo: &git2::Repository,
    tip: git2::Oid,
    cancel: Option<&AtomicBool>,
) -> Option<usize> {
    if walk_is_cancelled(cancel) {
        return None;
    }
    let mut walk = repo.revwalk().ok()?;
    walk.push(tip).ok()?;
    let mut count = 0usize;
    for oid in walk.take(UNPUBLISHED_AHEAD_CAP.saturating_add(1)) {
        if walk_is_cancelled(cancel) {
            return None;
        }
        oid.ok()?;
        count += 1;
    }
    Some(count)
}

/// Compare HEAD to the upstream tracking tip. Does not fetch, push, or merge.
///
/// A linked clone (clone.json committed on HEAD) is [`PushReadiness::Refused`]
/// before ahead/behind. Commit and Pull do not call this to decide.
pub fn classify_push_readiness(path: &Path) -> Result<PushReadiness, git2::Error> {
    if let Some(source) = crate::worktree::push_guard::committed_clone_source(path)? {
        return Ok(PushReadiness::Refused(PushRefusal::LinkedClone { source }));
    }
    let repo = open_repository(path)?;
    let head = match repo.head() {
        Ok(head) => head,
        Err(err) if is_unborn_or_missing_head(&err) => {
            return Err(git2::Error::from_str("unborn HEAD"));
        }
        Err(err) => return Err(err),
    };
    if repo.head_detached()? || !head.is_branch() {
        return Err(git2::Error::from_str("detached HEAD"));
    }
    let head_oid = head
        .target()
        .ok_or_else(|| git2::Error::from_str("unborn HEAD"))?;
    let branch = head
        .shorthand()
        .filter(|name| !name.is_empty())
        .ok_or_else(|| git2::Error::from_str("detached HEAD"))?;
    let Some(upstream_oid) = upstream_tracking_oid(&repo, branch)? else {
        return Ok(PushReadiness::NoUpstream {
            head: commit_tip(&repo, head_oid)?,
        });
    };
    classify_oids(&repo, head_oid, upstream_oid)
}

/// Why Pull stopped without pulling.
#[derive(Debug)]
pub enum PullError {
    /// Any libgit2 or state refusal ("dirty worktree", "merge in progress", ...).
    Git(git2::Error),
    /// A staged path also changes upstream (clone doc L54). Nothing was
    /// changed. Pull shows the guided choice for these paths (R9.4).
    StagedOverlap(StagedOverlap),
    /// Linked histories diverged; this read-only review contains local commits.
    LinkedDivergence(Box<crate::git::DivergenceReview>),
    /// Verified replacement plan; the UI releases saved editor leases before apply.
    SourceUpdate(Box<super::SourceUpdatePlan>),
    /// Source verification refused before preview or replacement.
    SourceVerification(String),
    /// An unfinished repair requires preservation and manual inspection.
    RepairPending(String),
}

/// The staged paths that upstream also changes, sorted and unique.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StagedOverlap {
    paths: Vec<String>,
}

impl StagedOverlap {
    /// The paths the R9.4 chooser offers Keep mine / Take theirs / Open in
    /// editor for.
    pub fn paths(&self) -> &[String] {
        &self.paths
    }
}

impl PullError {
    /// The refusal text without the path list.
    pub fn message(&self) -> &str {
        match self {
            PullError::Git(err) => err.message(),
            PullError::StagedOverlap(_) => "staged change overlaps upstream",
            PullError::LinkedDivergence(_) => {
                "local and upstream history diverged; review local commits before pulling"
            }
            PullError::SourceUpdate(_) => "verified source update is ready to apply",
            PullError::SourceVerification(message) => message,
            PullError::RepairPending(message) => message,
        }
    }
}

impl std::fmt::Display for PullError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PullError::Git(err) => err.fmt(f),
            PullError::StagedOverlap(overlap) => {
                write!(f, "{}: {}", self.message(), overlap.paths.join(", "))
            }
            PullError::LinkedDivergence(_) => f.write_str(self.message()),
            PullError::SourceUpdate(_) => f.write_str(self.message()),
            PullError::SourceVerification(message) => f.write_str(message),
            PullError::RepairPending(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for PullError {}

impl From<git2::Error> for PullError {
    fn from(err: git2::Error) -> Self {
        PullError::Git(err)
    }
}

pub(crate) fn check_repair_for_pull(path: &Path) -> Result<(), PullError> {
    let repo = open_repository(path)?;
    match super::repair_pending_message(&repo)? {
        Some(message) => Err(PullError::RepairPending(message)),
        None => Ok(()),
    }
}

/// Merge the upstream tracking tip into HEAD. No rebase. Does not push (T11).
pub fn pull_upstream(path: &Path) -> Result<PullResult, PullError> {
    pull_upstream_with_fetch(path, None)
}

pub(crate) fn pull_upstream_with_fetch(
    path: &Path,
    observation: Option<&FetchObservation>,
) -> Result<PullResult, PullError> {
    with_pull_lock(path, || pull_upstream_locked(path, observation))
}

pub(crate) fn with_pull_lock<T>(
    path: &Path,
    operation: impl FnOnce() -> Result<T, PullError>,
) -> Result<T, PullError> {
    let repo = open_repository(path)?;
    let lock = super::repair_journal::lock_sync_operation(&repo, "Pull")?;
    let result = operation();
    if let Err(error) = super::repair_journal::verify_sync_lock(
        lock.as_ref(),
        &repo,
        "Pull may have changed the repository; inspect it before retrying",
    ) {
        return match result {
            Ok(_) => Err(error.into()),
            Err(original) => Err(git2::Error::from_str(&format!("{original}; {error}")).into()),
        };
    }
    result
}

fn pull_upstream_locked(
    path: &Path,
    observation: Option<&FetchObservation>,
) -> Result<PullResult, PullError> {
    crate::worktree::clone_record::require_source_updates_allowed(path)?;
    check_repair_for_pull(path)?;
    let repo = open_repository(path)?;
    super::require_no_repair_journal(&repo)?;
    let clone_state = crate::worktree::clone_record::ensure_local_clone_state(path)?;
    if clone_state.as_ref().is_some_and(|state| state.linked)
        && repo.state() != git2::RepositoryState::Clean
    {
        return Err(git2::Error::from_str("An active Git operation blocks source replacement. Resolve it outside the linked update route first.").into());
    }
    let head = match repo.head() {
        Ok(head) => head,
        Err(err) if is_unborn_or_missing_head(&err) => {
            return Err(git2::Error::from_str("unborn HEAD").into());
        }
        Err(err) => return Err(err.into()),
    };
    if repo.head_detached()? || !head.is_branch() {
        return Err(git2::Error::from_str("detached HEAD").into());
    }
    let head_oid = head
        .target()
        .ok_or_else(|| git2::Error::from_str("unborn HEAD"))?;
    let branch = head
        .shorthand()
        .filter(|name| !name.is_empty())
        .ok_or_else(|| git2::Error::from_str("detached HEAD"))?
        .to_string();
    if merge_head_oid(&repo)?.is_some() {
        let status = worktree_status(&repo)?;
        if status.has_conflicts() {
            return Err(git2::Error::from_str("merge in progress").into());
        }
        // BUG-20b: a `.git-mgr` change is part of this merge, so Pull keeps
        // MERGE_HEAD instead of dropping it.
        if has_uncommitted_mgr_change(&repo)? {
            return Err(git2::Error::from_str("merge in progress").into());
        }
        if !status.is_clean() {
            return Err(git2::Error::from_str("dirty worktree").into());
        }
        // The resolution was discarded. Nothing is left to commit, so Pull
        // drops the merge and brings the upstream commit in again.
        repo.cleanup_state()?;
    }
    let status = worktree_status(&repo)?;
    if status.has_conflicts() || status.entries.iter().any(blocks_pull) {
        return Err(git2::Error::from_str("dirty worktree").into());
    }
    let Some(upstream_oid) = upstream_tracking_oid(&repo, &branch)? else {
        return Err(git2::Error::from_str("no upstream").into());
    };
    if head_oid == upstream_oid {
        return Ok(PullResult::FastForward);
    }
    if clone_state.as_ref().is_some_and(|state| state.linked) {
        let (ahead, behind) = ahead_behind_limited(&repo, head_oid, upstream_oid, None)?;
        if ahead > 0 && behind > 0 {
            return Err(PullError::LinkedDivergence(Box::new(
                super::divergence::inspect(&repo, &branch, head_oid, upstream_oid, observation)?,
            )));
        }
        return Err(git2::Error::from_str(
            "Linked clones require Update from source with a verified preview; ordinary Pull cannot replace their files."
        ).into());
    }
    // L54: staged `.git-mgr/data` is set aside for the merge and put back
    // byte for byte, so the merge commit never takes it.
    let staged = StagedSet::read(&repo)?;
    let paths = staged.overlapping_paths(&repo, head_oid, upstream_oid)?;
    if !paths.is_empty() {
        if clone_state.as_ref().is_some_and(|state| state.linked) {
            return Err(git2::Error::from_str(
                "staged changes overlap the linked source; commit or stash them before pulling",
            )
            .into());
        }
        return Err(PullError::StagedOverlap(StagedOverlap { paths }));
    }
    let result = staged.with_set_aside(&repo, || {
        merge_upstream(&repo, head_oid, upstream_oid, &branch)
    })?;
    Ok(result)
}

/// The fetch-free half of [`pull_upstream`]: fast-forward or merge commit.
fn merge_upstream(
    repo: &git2::Repository,
    head_oid: git2::Oid,
    upstream_oid: git2::Oid,
    branch: &str,
) -> Result<PullResult, git2::Error> {
    let annotated = repo.find_annotated_commit(upstream_oid)?;
    let (analysis, _) = repo.merge_analysis(&[&annotated])?;
    if analysis.is_up_to_date() {
        return Ok(PullResult::FastForward);
    }
    if analysis.is_fast_forward() {
        // libgit2's checkout baseline is HEAD. Moving the branch first makes
        // that baseline the upstream tree, so the worktree is left unchanged
        // and the pulled paths show up as staged changes.
        fast_forward_to(repo, head_oid, upstream_oid, branch)?;
        return Ok(PullResult::FastForward);
    }
    if !analysis.is_normal() {
        return Err(git2::Error::from_str("cannot merge"));
    }
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout
        .allow_conflicts(true)
        .conflict_style_merge(true)
        .disable_filters(true);
    repo.merge(&[&annotated], None, Some(&mut checkout))?;
    let mut index = repo.index()?;
    if index.has_conflicts() {
        keep_ours_for_mgr_images(repo, &index)?;
        return Ok(PullResult::Conflicts);
    }
    index.write()?;
    let tree_id = index.write_tree()?;
    let tree = repo.find_tree(tree_id)?;
    let sig = repo.signature()?;
    let parent = repo.find_commit(head_oid)?;
    let merge_parent = repo.find_commit(upstream_oid)?;
    let local_ref = format!("refs/heads/{branch}");
    let label = repo
        .branch_upstream_name(&local_ref)
        .ok()
        .and_then(|name| name.as_str().map(str::to_owned))
        .unwrap_or_else(|| "upstream".to_string());
    let message = format!("Merge {label}");
    repo.commit(
        Some("HEAD"),
        &sig,
        &sig,
        &message,
        &tree,
        &[&parent, &merge_parent],
    )?;
    repo.cleanup_state()?;
    Ok(PullResult::Merged)
}

/// Check the source tree out, then point the branch at it.
fn fast_forward_to(
    repo: &git2::Repository,
    head_oid: git2::Oid,
    upstream_oid: git2::Oid,
    branch: &str,
) -> Result<(), git2::Error> {
    let upstream = repo.find_commit(upstream_oid)?;
    let local_ref = format!("refs/heads/{branch}");
    let mut transaction = repo.transaction()?;
    transaction.lock_ref(&local_ref)?;
    let reference = repo.find_reference(&local_ref)?;
    if reference.target() != Some(head_oid) {
        return Err(git2::Error::from_str("branch changed during Pull"));
    }
    transaction.set_target(&local_ref, upstream_oid, None, "pull: fast-forward")?;
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.disable_filters(true);
    repo.checkout_tree(upstream.as_object(), Some(&mut checkout))
        .map_err(|err| {
            git2::Error::from_str(&format!(
                "Pull checkout failed; checkout may have changed the worktree or index: {err}. Inspect the repository before retrying"
            ))
        })?;
    #[cfg(test)]
    BEFORE_PULL_REF_COMMIT.with(|hook| {
        let hook = hook.borrow_mut().take();
        if let Some(hook) = hook {
            hook();
        }
    });
    transaction.commit().map_err(|err| {
        git2::Error::from_str(&format!(
            "Pull could not update the branch; checkout may have changed the worktree or index: {err}. Inspect the repository before retrying"
        ))
    })?;
    Ok(())
}

/// Continue a pull after the conflict-resolution commit.
///
/// Does not fetch. An up-to-date tip does not check files out again. A merge
/// that still conflicts leaves only those paths conflicted.
pub fn continue_pull(path: &Path) -> Result<ContinuePull, PullError> {
    continue_pull_with_fetch(path, None)
}

pub(crate) fn continue_pull_with_fetch(
    path: &Path,
    observation: Option<&FetchObservation>,
) -> Result<ContinuePull, PullError> {
    with_pull_lock(path, || {
        let before = head_target(path)?;
        match pull_upstream_with_fetch(path, observation)? {
            PullResult::Conflicts => Ok(ContinuePull::Conflicts),
            result => {
                let after = head_target(path)?;
                if after == before {
                    Ok(ContinuePull::Current)
                } else {
                    Ok(ContinuePull::Pulled(result))
                }
            }
        }
    })
}

/// Fetch `remote`, then [`continue_pull`]. Does not push.
pub fn fetch_and_continue_pull(
    path: &Path,
    remote: &str,
    https_auth: Option<&HttpsPlaintextAuth>,
) -> Result<ContinuePull, PullError> {
    with_pull_lock(path, || {
        check_repair_for_pull(path)?;
        fetch_remote(path, remote, https_auth)?;
        #[cfg(test)]
        after_fetch_before_pull();
        continue_pull(path)
    })
}

fn head_target(path: &Path) -> Result<git2::Oid, git2::Error> {
    open_repository(path)?
        .head()?
        .target()
        .ok_or_else(|| git2::Error::from_str("unborn HEAD"))
}

/// Fetch `remote` then merge the tracking tip into HEAD. No rebase. Does not push.
pub fn fetch_and_pull_upstream(
    path: &Path,
    remote: &str,
    https_auth: Option<&HttpsPlaintextAuth>,
) -> Result<PullResult, PullError> {
    with_pull_lock(path, || {
        check_repair_for_pull(path)?;
        fetch_remote(path, remote, https_auth)?;
        #[cfg(test)]
        after_fetch_before_pull();
        pull_upstream(path)
    })
}

#[cfg(test)]
mod fetch_context_tests {
    use super::*;

    #[test]
    fn fetch_context_rejects_unmapped_upstream_refspec() {
        let temp = tempfile::tempdir().expect("tempdir");
        let mut options = git2::RepositoryInitOptions::new();
        options.initial_head("main");
        let repo = git2::Repository::init_opts(temp.path(), &options).expect("repo");
        let signature = git2::Signature::now("test", "test@example.invalid").expect("signature");
        let tree_id = repo
            .treebuilder(None)
            .expect("treebuilder")
            .write()
            .expect("tree");
        let tree = repo.find_tree(tree_id).expect("tree");
        repo.commit(Some("HEAD"), &signature, &signature, "initial", &tree, &[])
            .expect("commit");
        drop(tree);
        repo.remote("origin", "https://example.test/repo.git")
            .expect("remote");

        let mut config = repo.config().expect("config");
        config
            .remove("remote.origin.fetch")
            .expect("remove default fetch refspec");
        config
            .set_str(
                "remote.origin.fetch",
                "+refs/heads/other:refs/remotes/origin/other",
            )
            .expect("set fetch refspec");
        config
            .set_str("branch.main.remote", "origin")
            .expect("branch remote");
        config
            .set_str("branch.main.merge", "refs/heads/main")
            .expect("branch merge");
        drop(config);

        assert!(
            FetchContext::read(&repo, "origin").is_none(),
            "must reject an advertised source branch with no tracking-ref mapping"
        );
    }
}
