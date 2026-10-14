//! Push-back guard (clone step 10, doc L66/L110, build order R10.1-R10.4).
//!
//! A cloned repository never pushes back to the GitHub repository it was
//! cloned from. The source comes from `.git-mgr/data/clone.json` (worktree
//! file or HEAD blob), so the guard keeps holding after Detach (R10.4).
//! Remotes are matched by URL, never by name (R10.1). The URL Push would
//! use (`pushurl`, else `url`) is compared before and after the
//! `insteadOf` / `pushInsteadOf` rewrites, normalized for case, scheme,
//! user, trailing slash and `.git` (R10.2).

use std::path::Path;
use std::sync::atomic::AtomicBool;

use super::clone_record::{clone_json_path, CloneRecord, CLONE_JSON_REL};
use crate::git::{HttpsPlaintextAuth, PushProgress};
use crate::github::GithubRepoRef;

/// Why a push was refused before anything was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushBackRefused {
    pub remote: String,
    pub source: GithubRepoRef,
}

impl PushBackRefused {
    /// The user-facing reason (Tarz default, pending Shaine).
    #[must_use]
    pub fn reason(&self) -> String {
        format!(
            "Push refused: remote \u{201c}{}\u{201d} points at github.com/{}, the repository this one was cloned from. \
             Git Manager never pushes back to the source. Add your own remote to push.",
            self.remote,
            self.source.slug()
        )
    }
}

/// Lower-case `host/path` key for a remote URL: drops the scheme, any
/// `user@`, a trailing slash and a `.git` suffix; scp form becomes a path.
#[must_use]
pub fn normalize_remote_url(url: &str) -> String {
    let mut rest = url.trim().to_ascii_lowercase();
    let had_scheme = if let Some(pos) = rest.find("://") {
        rest = rest[pos + 3..].to_string();
        true
    } else {
        false
    };
    if let Some(pos) = rest.find('@') {
        if !rest[..pos].contains('/') {
            rest = rest[pos + 1..].to_string();
        }
    }
    if !had_scheme {
        if let Some(pos) = rest.find(':') {
            if !rest[..pos].contains('/') {
                rest.replace_range(pos..=pos, "/");
            }
        }
    }
    loop {
        let before = rest.len();
        while rest.ends_with('/') {
            rest.pop();
        }
        if let Some(stripped) = rest.strip_suffix(".git") {
            rest = stripped.to_string();
        }
        if rest.len() == before {
            break;
        }
    }
    rest
}

fn source_key(source: &GithubRepoRef) -> String {
    normalize_remote_url(&format!("https://github.com/{}", source.slug()))
}

/// Every clone.json source this repo carries: the worktree file and the
/// HEAD blob. Deleting the file alone does not lift the guard.
fn clone_sources(repo: &git2::Repository, workdir: &Path) -> Vec<GithubRepoRef> {
    let mut out = Vec::new();
    if let Some(record) = std::fs::read_to_string(clone_json_path(workdir))
        .ok()
        .and_then(|body| CloneRecord::parse(&body))
    {
        out.push(record.source);
    }
    let head_record = repo
        .head()
        .ok()
        .and_then(|head| head.peel_to_tree().ok())
        .and_then(|tree| tree.get_path(Path::new(CLONE_JSON_REL)).ok())
        .and_then(|entry| repo.find_blob(entry.id()).ok())
        .and_then(|blob| std::str::from_utf8(blob.content()).ok().map(str::to_string))
        .and_then(|body| CloneRecord::parse(&body));
    if let Some(record) = head_record {
        if !out.contains(&record.source) {
            out.push(record.source);
        }
    }
    out
}

/// Longest-prefix `url.<base>.<key>` rewrite, like git.
fn rewrite(config: &git2::Config, url: &str, key: &str) -> Option<String> {
    let mut best: Option<(usize, String)> = None;
    let mut entries = config.entries(Some(r"^url\..*\.")).ok()?;
    while let Some(entry) = entries.next() {
        let Ok(entry) = entry else { continue };
        let (Some(name), Some(prefix)) = (entry.name(), entry.value()) else {
            continue;
        };
        let Some(base) = name
            .strip_prefix("url.")
            .and_then(|tail| tail.strip_suffix(&format!(".{}", key.to_ascii_lowercase())))
        else {
            continue;
        };
        if url.starts_with(prefix) && best.as_ref().is_none_or(|(len, _)| prefix.len() > *len) {
            best = Some((prefix.len(), format!("{base}{}", &url[prefix.len()..])));
        }
    }
    best.map(|(_, url)| url)
}

/// The URLs a push to `remote` may reach: the raw push URL and its rewrites.
fn push_urls(config: &git2::Config, remote: &str) -> Vec<String> {
    let raw = config
        .get_string(&format!("remote.{remote}.pushurl"))
        .or_else(|_| config.get_string(&format!("remote.{remote}.url")))
        .unwrap_or_default();
    let mut out = vec![raw.clone()];
    out.extend(rewrite(config, &raw, "pushInsteadOf"));
    out.extend(rewrite(config, &raw, "insteadOf"));
    out
}

/// Refuse `remote` when any URL a push to it may reach is the clone source.
pub fn check_remote(workdir: &Path, remote: &str) -> Result<(), PushBackRefused> {
    let Ok(repo) = git2::Repository::open(workdir) else {
        return Ok(());
    };
    let sources = clone_sources(&repo, workdir);
    if sources.is_empty() {
        return Ok(());
    }
    let Ok(config) = repo.config().and_then(|mut config| config.snapshot()) else {
        return Ok(());
    };
    let keys: Vec<String> = push_urls(&config, remote)
        .iter()
        .map(|url| normalize_remote_url(url))
        .collect();
    for source in sources {
        let want = source_key(&source);
        if keys.contains(&want) {
            return Err(PushBackRefused {
                remote: remote.to_string(),
                source,
            });
        }
    }
    Ok(())
}

/// Refuse the remote Push would pick for HEAD (upstream, else the default
/// remote, R10.3). `None` when the push may go ahead.
#[must_use]
pub fn push_guard_reason(workdir: &Path) -> Option<String> {
    let repo = git2::Repository::open(workdir).ok()?;
    let head = repo.head().ok()?;
    let branch = head.shorthand()?.to_string();
    let remotes = crate::git::list_remotes(workdir).ok()?;
    let (remote, _) = crate::git::push_target(&repo, &branch, &remotes).ok()?;
    check_remote(workdir, &remote)
        .err()
        .map(|refused| refused.reason())
}

/// Push with the guard in front. A refusal sends nothing.
pub fn push_current_branch_guarded(
    workdir: &Path,
    https_auth: Option<&HttpsPlaintextAuth>,
    progress: Option<&std::sync::mpsc::Sender<PushProgress>>,
    cancelled: Option<&AtomicBool>,
) -> Result<(String, String), git2::Error> {
    if let Some(reason) = push_guard_reason(workdir) {
        return Err(git2::Error::from_str(&reason));
    }
    crate::git::push_current_branch_with_progress(workdir, https_auth, progress, cancelled)
}

#[cfg(test)]
mod tests;
