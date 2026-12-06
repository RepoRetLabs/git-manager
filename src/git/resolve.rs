//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[derive(Debug)]
pub struct ResolveError {
    message: String,
}

impl ResolveError {
    fn not_found() -> Self {
        Self {
            message: "path not found".into(),
        }
    }

    fn not_a_repository() -> Self {
        Self {
            message: "not a Git repository".into(),
        }
    }

    fn unsafe_gitdir() -> Self {
        Self {
            message: "gitdir pointer is not allowed".into(),
        }
    }

    fn io(err: std::io::Error) -> Self {
        Self {
            message: err.to_string(),
        }
    }
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ResolveError {}

/// Resolve a CLI / Open / HANDLES_OPEN path to a Git worktree (or a bare repo).
///
/// A worktree directory that contains `.git` (dir or file) stays that path.
/// A `.git` **directory** argument opens its parent. A `.git` **file**
/// (`gitdir: …`) is read as data and opens the worktree; it is never executed.
/// Inner `gitdir` files that contain `..` are refused.
pub fn resolve_git_worktree(path: &Path) -> Result<PathBuf, ResolveError> {
    if !path.exists() {
        return Err(ResolveError::not_found());
    }
    if path.is_file() {
        return resolve_git_file(path);
    }
    if path.is_dir() {
        return resolve_git_directory(path);
    }
    Err(ResolveError::not_a_repository())
}

fn canon(path: &Path) -> Result<PathBuf, ResolveError> {
    fs::canonicalize(path).map_err(|_| ResolveError::not_found())
}

fn looks_like_git_dir(path: &Path) -> bool {
    path.join("HEAD").is_file()
        && (path.join("objects").is_dir() || path.join("commondir").is_file())
}

fn path_has_parent_or_prefix(path: &Path) -> bool {
    path.components()
        .any(|component| matches!(component, Component::ParentDir | Component::Prefix(_)))
}

/// Parse a worktree `.git` file. Relative `gitdir:` paths are joined to the
/// file's parent. NUL bytes are refused. Does not execute the file.
fn read_gitdir_pointer(file: &Path) -> Result<(PathBuf, bool), ResolveError> {
    let bytes = fs::read(file).map_err(ResolveError::io)?;
    if bytes.contains(&0) {
        return Err(ResolveError::unsafe_gitdir());
    }
    let text = String::from_utf8_lossy(&bytes);
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some(rest) = line.strip_prefix("gitdir:") else {
            return Err(ResolveError::not_a_repository());
        };
        let rest = rest.trim();
        if rest.is_empty() {
            return Err(ResolveError::unsafe_gitdir());
        }
        let raw = Path::new(rest);
        if raw.as_os_str().is_empty() {
            return Err(ResolveError::unsafe_gitdir());
        }
        let has_parent = path_has_parent_or_prefix(raw);
        let joined = if raw.is_absolute() {
            raw.to_path_buf()
        } else {
            file.parent()
                .map(|parent| parent.join(raw))
                .unwrap_or_else(|| raw.to_path_buf())
        };
        return Ok((joined, has_parent));
    }
    Err(ResolveError::not_a_repository())
}

fn validate_gitdir_target(target: &Path) -> Result<(), ResolveError> {
    let canon_target = fs::canonicalize(target).map_err(|_| ResolveError::not_a_repository())?;
    if looks_like_git_dir(&canon_target) {
        Ok(())
    } else {
        Err(ResolveError::not_a_repository())
    }
}

/// Canonical gitdir target when `worktree/.git` is a file. `None` if `.git` is
/// a directory (the git dir is inside the worktree).
#[allow(dead_code)] // `library::open_from_library` (P2 wires the UI).
pub(crate) fn worktree_gitdir_target(worktree: &Path) -> Result<Option<PathBuf>, ResolveError> {
    let dot_git = worktree.join(".git");
    if dot_git.is_dir() {
        return Ok(None);
    }
    if !dot_git.is_file() {
        return Ok(None);
    }
    let (target, _) = read_gitdir_pointer(&dot_git)?;
    let canon_target = fs::canonicalize(&target).map_err(|_| ResolveError::not_a_repository())?;
    Ok(Some(canon_target))
}

fn validate_dot_git(dot_git: &Path) -> Result<(), ResolveError> {
    if dot_git.is_dir() {
        if looks_like_git_dir(dot_git) {
            return Ok(());
        }
        return Err(ResolveError::not_a_repository());
    }
    if !dot_git.is_file() {
        return Err(ResolveError::not_a_repository());
    }
    let (target, _) = read_gitdir_pointer(dot_git)?;
    validate_gitdir_target(&target)
}

fn worktree_from_inner_gitdir(file: &Path) -> Result<PathBuf, ResolveError> {
    let bytes = fs::read(file).map_err(ResolveError::io)?;
    if bytes.contains(&0) {
        return Err(ResolveError::unsafe_gitdir());
    }
    let text = String::from_utf8_lossy(&bytes);
    let raw = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    if raw.is_empty() {
        return Err(ResolveError::unsafe_gitdir());
    }
    let pointed = Path::new(raw);
    if path_has_parent_or_prefix(pointed) {
        return Err(ResolveError::unsafe_gitdir());
    }
    let joined = if pointed.is_absolute() {
        pointed.to_path_buf()
    } else {
        file.parent()
            .map(|parent| parent.join(pointed))
            .unwrap_or_else(|| pointed.to_path_buf())
    };
    let git_file = canon(&joined)?;
    let parent = git_file
        .parent()
        .ok_or_else(ResolveError::not_a_repository)?;
    Ok(canon(parent)?)
}

fn resolve_git_directory(path: &Path) -> Result<PathBuf, ResolveError> {
    let path = canon(path)?;
    let dot_git = path.join(".git");
    if dot_git.exists() {
        validate_dot_git(&dot_git)?;
        return Ok(path);
    }
    if looks_like_git_dir(&path) {
        if path.file_name().is_some_and(|name| name == ".git") {
            let parent = path.parent().ok_or_else(ResolveError::not_a_repository)?;
            return Ok(canon(parent)?);
        }
        let inner = path.join("gitdir");
        if inner.is_file() {
            return worktree_from_inner_gitdir(&inner);
        }
        return Ok(path);
    }
    Err(ResolveError::not_a_repository())
}

fn resolve_git_file(path: &Path) -> Result<PathBuf, ResolveError> {
    let path = canon(path)?;
    if path.file_name().is_some_and(|name| name == "gitdir") {
        return worktree_from_inner_gitdir(&path);
    }
    let (target, has_parent) = read_gitdir_pointer(&path)?;
    if has_parent && path.file_name().is_some_and(|name| name != ".git") {
        return Err(ResolveError::unsafe_gitdir());
    }
    validate_gitdir_target(&target)?;
    let parent = path.parent().ok_or_else(ResolveError::not_a_repository)?;
    let parent_dot = parent.join(".git");
    let named_dot_git = path.file_name().is_some_and(|name| name == ".git");
    let is_worktree_git = named_dot_git
        || fs::canonicalize(&parent_dot)
            .ok()
            .is_some_and(|dot| dot == path);
    if !is_worktree_git {
        return Err(ResolveError::not_a_repository());
    }
    Ok(canon(parent)?)
}

/// Open a local repository. Does not create, clone, or discover a parent.
///
/// App ignore rules are applied in memory on this handle. Nothing is written.
pub fn open_repository(path: &Path) -> Result<git2::Repository, git2::Error> {
    let repo = git2::Repository::open(path)?;
    let _ = crate::worktree::app_ignore::apply(&repo);
    Ok(repo)
}

/// Trimmed Git identity is ready when name is non-empty and email is
/// `local@domain` with both sides non-empty and a single `@`.
#[must_use]
pub fn git_identity_ready(name: &str, email: &str) -> bool {
    normalize_git_identity(name, email).is_some()
}

/// Trimmed name and email when [`git_identity_ready`].
#[must_use]
pub fn normalize_git_identity(name: &str, email: &str) -> Option<(String, String)> {
    let name = name.trim();
    let email = email.trim();
    if name.is_empty() {
        return None;
    }
    match email.split_once('@') {
        Some((local, domain))
            if !local.is_empty()
                && !domain.is_empty()
                && !domain.contains('@')
                && !local.contains(char::is_whitespace)
                && !domain.contains(char::is_whitespace) =>
        {
            Some((name.to_string(), email.to_string()))
        }
        _ => None,
    }
}

/// `user.name` / `user.email` from Git's default config (read only).
#[must_use]
pub fn default_git_identity() -> (String, String) {
    let Ok(cfg) = git2::Config::open_default() else {
        return (String::new(), String::new());
    };
    (
        cfg.get_string("user.name").unwrap_or_default(),
        cfg.get_string("user.email").unwrap_or_default(),
    )
}

/// Write **local** `user.name` / `user.email` when `repo.signature()` is missing.
///
/// Does not overwrite an existing identity. Does not write global Git config.
pub fn ensure_local_git_identity(path: &Path, name: &str, email: &str) -> Result<(), git2::Error> {
    super::with_worktree_operation(path, "write local Git identity", || {
        ensure_local_git_identity_inner(path, name, email)
    })
}

fn ensure_local_git_identity_inner(
    path: &Path,
    name: &str,
    email: &str,
) -> Result<(), git2::Error> {
    let repo = open_repository(path)?;
    if repo.signature().is_ok() {
        return Ok(());
    }
    let Some((name, email)) = normalize_git_identity(name, email) else {
        return Err(git2::Error::from_str("name and email are required"));
    };
    let config = repo.config()?;
    let mut local = config.open_level(git2::ConfigLevel::Local)?;
    local.set_str("user.name", &name)?;
    local.set_str("user.email", &email)?;
    Ok(())
}

/// Create a Git worktree at an existing directory.
///
/// Writes **local** `user.name` / `user.email` only. Does not copy template
/// hooks, write global Git config, or create a commit.
pub fn init_repository(path: &Path, name: &str, email: &str) -> Result<PathBuf, git2::Error> {
    let Some((name, email)) = normalize_git_identity(name, email) else {
        return Err(git2::Error::from_str("name and email are required"));
    };
    if !path.is_dir() {
        return Err(git2::Error::from_str("path is not a directory"));
    }
    if path.join(".git").exists() {
        return Err(git2::Error::from_str("already a Git repository"));
    }
    let mut opts = git2::RepositoryInitOptions::new();
    opts.external_template(false);
    opts.initial_head("main");
    let repo = git2::Repository::init_opts(path, &opts)?;
    let config = repo.config()?;
    let mut local = config.open_level(git2::ConfigLevel::Local)?;
    local.set_str("user.name", &name)?;
    local.set_str("user.email", &email)?;
    Ok(path.to_path_buf())
}

/// Clone `url` into `dest` using `auth-git2`. Does not write a GitHub OAuth
/// token into the remote URL. Refuses an existing dest. Checkout disables
/// smudge/clean filters.
#[allow(dead_code)] // tests call this wrapper
pub fn clone_repository(url: &str, dest: &Path) -> Result<PathBuf, git2::Error> {
    clone_repository_with_progress(url, dest, None, None, None)
}

/// Object or checkout counts for one clone progress tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloneProgress {
    pub current: usize,
    pub total: usize,
}

/// Fraction for a clone progress bar. `0` total stays `0.0` (pulse instead).
#[must_use]
pub fn clone_progress_fraction(progress: CloneProgress) -> f64 {
    if progress.total == 0 {
        0.0
    } else {
        (progress.current as f64 / progress.total as f64).clamp(0.0, 1.0)
    }
}

#[must_use]
pub fn clone_progress_copy(progress: CloneProgress) -> String {
    if progress.total == 0 {
        "Cloning…".to_string()
    } else {
        format!("Cloning {}/{}", progress.current, progress.total)
    }
}

/// Remaining-time caption from elapsed time and completed fraction.
#[must_use]
pub fn clone_eta_copy(elapsed: Duration, fraction: f64) -> String {
    if !fraction.is_finite() || fraction < 0.02 {
        return "Estimating time…".to_string();
    }
    let remaining = elapsed.as_secs_f64() * (1.0 - fraction) / fraction;
    let secs = remaining.max(0.0).round() as u64;
    if secs < 5 {
        "About a few seconds left".to_string()
    } else if secs < 60 {
        format!("About {secs} seconds left")
    } else {
        let minutes = secs.div_ceil(60);
        if minutes == 1 {
            "About 1 minute left".to_string()
        } else {
            format!("About {minutes} minutes left")
        }
    }
}

/// Same as [`clone_repository`], with optional HTTPS OAuth, progress ticks,
/// and a cancel flag. Does not write the token into the remote URL.
pub fn clone_repository_with_progress(
    url: &str,
    dest: &Path,
    https_auth: Option<&super::HttpsPlaintextAuth>,
    progress: Option<&std::sync::mpsc::Sender<CloneProgress>>,
    cancelled: Option<&AtomicBool>,
) -> Result<PathBuf, git2::Error> {
    clone_with(
        url,
        dest,
        CloneAccess::Account(https_auth),
        progress,
        cancelled,
    )
}

/// Message on the error an anonymous clone returns when the host asks for
/// credentials. Step 2 maps it to "can't be found or isn't public".
pub const ANON_CLONE_REFUSED: &str = "anonymous clone: the host asked for credentials";

/// Public-only clone. No token, no credential helper, no prompt, and no
/// SSH key. A host that asks for credentials fails with
/// [`ANON_CLONE_REFUSED`] (`ErrorCode::Auth`).
pub fn clone_public_anonymous(
    url: &str,
    dest: &Path,
    progress: Option<&std::sync::mpsc::Sender<CloneProgress>>,
    cancelled: Option<&AtomicBool>,
) -> Result<PathBuf, git2::Error> {
    clone_with(url, dest, CloneAccess::Anonymous, progress, cancelled)
}

#[derive(Clone, Copy)]
enum CloneAccess<'a> {
    Account(Option<&'a super::HttpsPlaintextAuth>),
    Anonymous,
}

fn clone_with(
    url: &str,
    dest: &Path,
    access: CloneAccess<'_>,
    progress: Option<&std::sync::mpsc::Sender<CloneProgress>>,
    cancelled: Option<&AtomicBool>,
) -> Result<PathBuf, git2::Error> {
    clone_with_before_start(url, dest, access, progress, cancelled, || {}, || {})
}

#[cfg(test)]
pub(super) fn clone_public_before_start_for_test(
    url: &str,
    dest: &Path,
    before_start: impl FnOnce(),
    after_reserve: impl FnOnce(),
) -> Result<PathBuf, git2::Error> {
    clone_with_before_start(
        url,
        dest,
        CloneAccess::Anonymous,
        None,
        None,
        before_start,
        after_reserve,
    )
}

fn clone_with_before_start(
    url: &str,
    dest: &Path,
    access: CloneAccess<'_>,
    progress: Option<&std::sync::mpsc::Sender<CloneProgress>>,
    cancelled: Option<&AtomicBool>,
    before_start: impl FnOnce(),
    after_reserve: impl FnOnce(),
) -> Result<PathBuf, git2::Error> {
    if url.is_empty() {
        return Err(git2::Error::from_str("clone URL is empty"));
    }
    if dest.exists() {
        return Err(git2::Error::from_str("destination already exists"));
    }
    if cancelled.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
        return Err(git2::Error::from_str("clone cancelled"));
    }
    let (authenticator, git_config) = match access {
        CloneAccess::Account(https_auth) => (
            Some(super::git_authenticator(https_auth)),
            git2::Config::open_default()?,
        ),
        CloneAccess::Anonymous => (None, git2::Config::new()?),
    };
    let mut repo_builder = git2::build::RepoBuilder::new();
    let mut fetch_options = git2::FetchOptions::new();
    let mut remote_callbacks = git2::RemoteCallbacks::new();
    let mut creds = authenticator
        .as_ref()
        .map(|auth| auth.credentials(&git_config));
    remote_callbacks.credentials(move |url, username, allowed| {
        if cancelled.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
            return Err(git2::Error::from_str("clone cancelled"));
        }
        match creds.as_mut() {
            Some(creds) => creds(url, username, allowed),
            None => Err(git2::Error::new(
                git2::ErrorCode::Auth,
                git2::ErrorClass::Http,
                ANON_CLONE_REFUSED,
            )),
        }
    });
    if let Some(tx) = progress {
        let fetch_tx = tx.clone();
        remote_callbacks.transfer_progress(move |stats| {
            if cancelled.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
                return false;
            }
            let _ = fetch_tx.send(CloneProgress {
                current: stats.received_objects(),
                total: stats.total_objects(),
            });
            true
        });
    }
    fetch_options.remote_callbacks(remote_callbacks);
    repo_builder.fetch_options(fetch_options);
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.disable_filters(true);
    if let Some(tx) = progress {
        let checkout_tx = tx.clone();
        checkout.progress(move |_path, current, total| {
            let _ = checkout_tx.send(CloneProgress { current, total });
        });
    }
    repo_builder.with_checkout(checkout);
    before_start();
    fs::create_dir(dest).map_err(|err| {
        git2::Error::from_str(&format!("cannot reserve clone destination: {err}"))
    })?;
    let reserved = fs::symlink_metadata(dest).map_err(|err| {
        git2::Error::from_str(&format!("cannot inspect clone destination: {err}"))
    })?;
    after_reserve();
    match repo_builder.clone(url, dest) {
        Ok(_) => {
            if cancelled.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
                return Err(cleanup_failed_clone(
                    dest,
                    &reserved,
                    git2::Error::from_str("clone cancelled"),
                ));
            }
            Ok(dest.to_path_buf())
        }
        Err(err) => {
            // A stop from the transfer callback surfaces as an indexer
            // error; report it as the cancel it was.
            let reason = if cancelled.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
                git2::Error::from_str("clone cancelled")
            } else {
                err
            };
            Err(cleanup_failed_clone(dest, &reserved, reason))
        }
    }
}

fn cleanup_failed_clone(dest: &Path, reserved: &fs::Metadata, reason: git2::Error) -> git2::Error {
    use std::os::unix::fs::MetadataExt;

    match fs::symlink_metadata(dest) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => reason,
        Err(err) => git2::Error::from_str(&format!(
            "{reason}; cannot inspect clone destination {}: {err}",
            dest.display()
        )),
        Ok(current)
            if current.file_type().is_dir()
                && current.dev() == reserved.dev()
                && current.ino() == reserved.ino() =>
        {
            match fs::remove_dir_all(dest) {
                Ok(()) => reason,
                Err(err) => git2::Error::from_str(&format!(
                    "{reason}; cannot remove incomplete clone {}: {err}",
                    dest.display()
                )),
            }
        }
        Ok(_) => git2::Error::from_str(&format!(
            "{reason}; clone destination {} changed and was preserved",
            dest.display()
        )),
    }
}

/// Add `origin` with `url`. Refuses an existing `origin` (no force). Refuses
/// URLs with userinfo (`@`) so a token cannot land in git config (T12).
pub fn add_origin(path: &Path, url: &str) -> Result<(), git2::Error> {
    let url = url.trim();
    if url.is_empty() {
        return Err(git2::Error::from_str("origin URL is empty"));
    }
    if url.contains('@') {
        return Err(git2::Error::from_str(
            "origin URL must not contain userinfo",
        ));
    }
    super::with_worktree_operation(path, "add origin", || add_origin_locked(path, url))
}

fn add_origin_locked(path: &Path, url: &str) -> Result<(), git2::Error> {
    let repo = open_repository(path)?;
    if repo.find_remote("origin").is_ok() {
        return Err(git2::Error::from_str("origin already exists"));
    }
    repo.remote("origin", url)?;
    Ok(())
}
