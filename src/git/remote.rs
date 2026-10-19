//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use auth_git2::GitAuthenticator;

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
    let repo = open_repository(path)?;
    let mut remote = repo.find_remote(remote)?;
    git_authenticator(https_auth).fetch(&repo, &mut remote, &[], None)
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
/// `ahead_behind` is `graph_ahead_behind(head, remote)` when tracking already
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

/// `ls-remote`, then a fetch when that tip is not local, so behind is exact.
///
/// Does not merge or check out. [`CatalogUpdateNeed::Current`] does not fetch.
pub fn catalog_sync_facts_counted(
    path: &Path,
    https_auth: Option<&HttpsPlaintextAuth>,
) -> Result<CatalogSyncFacts, git2::Error> {
    let facts = catalog_sync_facts_for_path(path, https_auth)?;
    if facts.counts_known || facts.need == CatalogUpdateNeed::Current {
        return Ok(facts);
    }
    let repo = open_repository(path)?;
    let remotes = remotes_of(&repo)?;
    let Some(remote_name) = default_remote_name(&remotes).map(str::to_owned) else {
        return Ok(facts);
    };
    drop(repo);
    fetch_remote(path, &remote_name, https_auth)?;
    let (ahead, behind) = unpublished_ahead_behind(path).unwrap_or((0, 0));
    let need = if behind > 0 {
        CatalogUpdateNeed::Pull
    } else {
        CatalogUpdateNeed::Current
    };
    Ok(CatalogSyncFacts {
        need,
        ahead,
        behind,
        counts_known: true,
    })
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
    let repo = open_repository(path)?;
    let counts_known = repo.find_commit(remote_oid).is_ok();
    let ahead_behind = if counts_known {
        repo.graph_ahead_behind(head_oid, remote_oid).ok()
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

fn upstream_tracking_oid(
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
    let (ahead, behind) = repo.graph_ahead_behind(head, upstream)?;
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
    let repo = open_repository(path).ok()?;
    let head = repo.head().ok()?;
    if repo.head_detached().ok()? || !head.is_branch() {
        return None;
    }
    let head_oid = head.target()?;
    let branch = head.shorthand().filter(|name| !name.is_empty())?;
    match upstream_tracking_oid(&repo, branch) {
        Ok(Some(upstream)) => repo.graph_ahead_behind(head_oid, upstream).ok(),
        Ok(None) => Some((count_commits_capped(&repo, head_oid), 0)),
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

fn count_commits_capped(repo: &git2::Repository, tip: git2::Oid) -> usize {
    let mut walk = match repo.revwalk() {
        Ok(walk) => walk,
        Err(_) => return 0,
    };
    if walk.push(tip).is_err() {
        return 0;
    }
    walk.take(UNPUBLISHED_AHEAD_CAP.saturating_add(1)).count()
}

/// Compare HEAD to the upstream tracking tip. Does not fetch, push, or merge.
///
/// A linked clone (clone.json committed on HEAD) is [`PushReadiness::Refused`]
/// before ahead/behind. Commit and Pull do not call this to decide.
pub fn classify_push_readiness(path: &Path) -> Result<PushReadiness, git2::Error> {
    if let Some(source) = crate::worktree::push_guard::committed_clone_source(path) {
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
        }
    }
}

impl std::error::Error for PullError {}

impl From<git2::Error> for PullError {
    fn from(err: git2::Error) -> Self {
        PullError::Git(err)
    }
}

/// Merge the upstream tracking tip into HEAD. No rebase. Does not push (T11).
pub fn pull_upstream(path: &Path) -> Result<PullResult, PullError> {
    let repo = open_repository(path)?;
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
    // L54: staged `.git-mgr/data` is set aside for the merge and put back
    // byte for byte, so the merge commit never takes it.
    let staged = StagedSet::read(&repo)?;
    let paths = staged.overlapping_paths(&repo, head_oid, upstream_oid)?;
    if !paths.is_empty() {
        return Err(PullError::StagedOverlap(StagedOverlap { paths }));
    }
    Ok(staged.with_set_aside(&repo, || {
        merge_upstream(&repo, head_oid, upstream_oid, &branch)
    })?)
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
        fast_forward_to(repo, upstream_oid, branch)?;
        return Ok(PullResult::FastForward);
    }
    if !analysis.is_normal() {
        return Err(git2::Error::from_str("cannot merge"));
    }
    // A linked clone's automatic .git-mgr commit is not on the source, so a
    // normal merge would put every source file into one local merge commit.
    // Move the branch onto the source tip when those are the only local
    // commits, or replay real project commits on top of that tip.
    if head_is_linked_clone(repo) && !clone_json_dirty(repo) {
        if metadata_only_divergence(repo, head_oid, upstream_oid)? {
            fast_forward_to(repo, upstream_oid, branch)?;
            return Ok(PullResult::FastForward);
        }
        if replay_local_commits(repo, head_oid, upstream_oid, branch)? {
            return Ok(PullResult::FastForward);
        }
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

const CLONE_JSON_REL: &str = ".git-mgr/data/clone.json";
const MGR_README_REL: &str = ".git-mgr/data/README.md";

/// Check the source tree out, then point the branch at it.
fn fast_forward_to(
    repo: &git2::Repository,
    upstream_oid: git2::Oid,
    branch: &str,
) -> Result<(), git2::Error> {
    let upstream = repo.find_commit(upstream_oid)?;
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.disable_filters(true);
    repo.checkout_tree(upstream.as_object(), Some(&mut checkout))?;
    let local_ref = format!("refs/heads/{branch}");
    let mut reference = repo.find_reference(&local_ref)?;
    reference.set_target(upstream_oid, "pull: fast-forward")?;
    repo.set_head(&local_ref)?;
    Ok(())
}

fn head_is_linked_clone(repo: &git2::Repository) -> bool {
    let Ok(head) = repo.head() else {
        return false;
    };
    let Ok(tree) = head.peel_to_tree() else {
        return false;
    };
    let Ok(entry) = tree.get_path(std::path::Path::new(CLONE_JSON_REL)) else {
        return false;
    };
    let Ok(blob) = repo.find_blob(entry.id()) else {
        return false;
    };
    let Ok(text) = std::str::from_utf8(blob.content()) else {
        return false;
    };
    crate::worktree::clone_record::CloneRecord::parse_linked(text).is_some()
}

fn clone_json_dirty(repo: &git2::Repository) -> bool {
    repo.status_file(std::path::Path::new(CLONE_JSON_REL))
        .is_ok_and(|status| !status.is_empty())
}

/// Commits reachable from `head` and not from `upstream`, oldest first.
fn commits_ahead_of_upstream(
    repo: &git2::Repository,
    head: git2::Oid,
    upstream: git2::Oid,
) -> Result<Vec<git2::Oid>, git2::Error> {
    let mut walk = repo.revwalk()?;
    walk.push(head)?;
    walk.hide(upstream)?;
    walk.set_sorting(git2::Sort::TOPOLOGICAL | git2::Sort::TIME)?;
    let mut ids = Vec::new();
    for oid in walk {
        ids.push(oid?);
    }
    ids.reverse();
    Ok(ids)
}

/// True when every commit unique to the clone changes only clone metadata.
fn metadata_only_divergence(
    repo: &git2::Repository,
    head: git2::Oid,
    upstream: git2::Oid,
) -> Result<bool, git2::Error> {
    let ids = commits_ahead_of_upstream(repo, head, upstream)?;
    if ids.is_empty() {
        return Ok(false);
    }
    for id in ids {
        if !commit_is_disposable_metadata(repo, &repo.find_commit(id)?)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// A commit whose diff against the source side is only app metadata.
///
/// An ordinary commit is compared with its parent. A merge is compared with
/// its second parent, which is the source tip that merge joined.
fn commit_is_disposable_metadata(
    repo: &git2::Repository,
    commit: &git2::Commit<'_>,
) -> Result<bool, git2::Error> {
    let parent = if commit.parent_count() == 1 {
        commit.parent(0)?
    } else if commit.parent_count() >= 2 {
        commit.parent(1)?
    } else {
        return Ok(false);
    };
    let diff = repo.diff_tree_to_tree(Some(&parent.tree()?), Some(&commit.tree()?), None)?;
    for delta in diff.deltas() {
        let path = delta.new_file().path().or_else(|| delta.old_file().path());
        let Some(path) = path else {
            return Ok(false);
        };
        if path == std::path::Path::new(CLONE_JSON_REL) {
            continue;
        }
        if path == std::path::Path::new(MGR_README_REL)
            && delta.status() != git2::Delta::Deleted
            && readme_blob_is_app_managed(repo, delta.new_file().id())?
        {
            continue;
        }
        return Ok(false);
    }
    Ok(true)
}

fn readme_blob_is_app_managed(repo: &git2::Repository, id: git2::Oid) -> Result<bool, git2::Error> {
    let blob = repo.find_blob(id)?;
    let text = std::str::from_utf8(blob.content()).unwrap_or("");
    Ok(crate::worktree::data::repo_icon_readme_app_managed(text))
}

/// Replay project commits onto `upstream`. `Ok(false)` leaves HEAD untouched
/// so the caller can merge. A conflict restores HEAD and returns `Ok(false)`.
fn replay_local_commits(
    repo: &git2::Repository,
    head_oid: git2::Oid,
    upstream_oid: git2::Oid,
    branch: &str,
) -> Result<bool, git2::Error> {
    let ids = commits_ahead_of_upstream(repo, head_oid, upstream_oid)?;
    let mut replay = Vec::new();
    for id in ids {
        let commit = repo.find_commit(id)?;
        if commit_is_disposable_metadata(repo, &commit)? {
            continue;
        }
        if commit.parent_count() != 1 {
            return Ok(false);
        }
        replay.push(id);
    }
    if replay.is_empty() {
        return Ok(false);
    }
    fast_forward_to(repo, upstream_oid, branch)?;
    match replay_each(repo, &replay) {
        Ok(true) => Ok(true),
        Ok(false) => {
            restore_branch(repo, branch, head_oid)?;
            Ok(false)
        }
        Err(err) => {
            restore_branch(repo, branch, head_oid)?;
            Err(err)
        }
    }
}

/// Cherry-pick `replay` onto the current tip. `Ok(false)` means a conflict.
fn replay_each(repo: &git2::Repository, replay: &[git2::Oid]) -> Result<bool, git2::Error> {
    for id in replay {
        let commit = repo.find_commit(*id)?;
        repo.cherrypick(&commit, None)?;
        let mut index = repo.index()?;
        if index.has_conflicts() {
            return Ok(false);
        }
        let tree_id = index.write_tree()?;
        let tree = repo.find_tree(tree_id)?;
        let parent = repo.head()?.peel_to_commit()?;
        let sig = repo.signature()?;
        let author = commit.author();
        let message = commit.message().unwrap_or("replay");
        repo.commit(Some("HEAD"), &author, &sig, message, &tree, &[&parent])?;
        repo.cleanup_state()?;
    }
    Ok(true)
}

fn restore_branch(
    repo: &git2::Repository,
    branch: &str,
    oid: git2::Oid,
) -> Result<(), git2::Error> {
    repo.cleanup_state()?;
    let commit = repo.find_commit(oid)?;
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.disable_filters(true).force();
    repo.checkout_tree(commit.as_object(), Some(&mut checkout))?;
    let local_ref = format!("refs/heads/{branch}");
    let mut reference = repo.find_reference(&local_ref)?;
    reference.set_target(oid, "pull: replay abort")?;
    repo.set_head(&local_ref)?;
    let mut index = repo.index()?;
    index.read_tree(&commit.tree()?)?;
    index.write()?;
    Ok(())
}

/// Continue a pull after the conflict-resolution commit.
///
/// Does not fetch. An up-to-date tip does not check files out again. A merge
/// that still conflicts leaves only those paths conflicted.
pub fn continue_pull(path: &Path) -> Result<ContinuePull, PullError> {
    let before = head_target(path)?;
    match pull_upstream(path)? {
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
}

/// Fetch `remote`, then [`continue_pull`]. Does not push.
pub fn fetch_and_continue_pull(
    path: &Path,
    remote: &str,
    https_auth: Option<&HttpsPlaintextAuth>,
) -> Result<ContinuePull, PullError> {
    fetch_remote(path, remote, https_auth)?;
    continue_pull(path)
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
    fetch_remote(path, remote, https_auth)?;
    pull_upstream(path)
}
