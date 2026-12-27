//! Ctrl+O row snapshot under `{workdir}/.git-mgr/library.json`.
//!
//! Local git2 facts plus optional `pushed_at` copied from an explicit
//! GitHub list. Never tokens. Never opens sockets. GitHub-mark pulse uses
//! unpublished ahead and upstream behind, not `pushed_at`.

use super::NeedsWorkHint;
use crate::git::{self};
use crate::github::{self};
use crate::worktree::mgr;
use serde_json::{Map, Value};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Cache document version. Unknown versions are ignored.
pub const LIBRARY_ROW_CACHE_VERSION: u64 = 1;

/// Path under [mgr::GIT_MGR_DIR] for the Ctrl+O row snapshot.
pub const LIBRARY_ROW_CACHE_REL: &str = "library.json";

const LIBRARY_ROW_CACHE_MAX_BYTES: u64 = 16 * 1024;

/// One worktree’s Ctrl+O row facts. Public metadata only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryRowSnapshot {
    pub status: Option<NeedsWorkHint>,
    pub github_owner: Option<String>,
    pub github_name: Option<String>,
    pub head_unix: Option<i64>,
    pub unpublished_ahead: Option<usize>,
    pub upstream_behind: Option<usize>,
    pub github_pushed_unix: Option<i64>,
}

impl LibraryRowSnapshot {
    /// Local github.com owner/name when both are present.
    #[must_use]
    pub fn github_ref(&self) -> Option<github::GithubRepoRef> {
        let owner = self.github_owner.as_deref()?.trim();
        let name = self.github_name.as_deref()?.trim();
        if owner.is_empty() || name.is_empty() {
            return None;
        }
        Some(github::GithubRepoRef {
            owner: owner.to_string(),
            name: name.to_string(),
        })
    }
}

/// `{workdir}/.git-mgr/library.json`.
#[must_use]
pub fn library_row_cache_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join(LIBRARY_ROW_CACHE_REL)
}

/// True when GitHub `pushed_at` is strictly newer than local HEAD.
///
/// Date compare only. Not used for GitHub-mark pulse (that is ahead/behind).
#[must_use]
#[cfg(test)]
pub fn github_remote_is_newer(head_unix: Option<i64>, pushed_unix: Option<i64>) -> bool {
    match (head_unix, pushed_unix) {
        (Some(head), Some(pushed)) => pushed > head,
        _ => false,
    }
}

/// True when the Ctrl+O GitHub mark should pulse (unpublished Push or tracking Pull).
///
/// Local graph only. Does not use GitHub `pushed_at` (that timestamp is later
/// than HEAD even when the branch is even). Does not fetch or open sockets.
#[must_use]
pub fn library_github_needs_sync(snap: &LibraryRowSnapshot) -> bool {
    snap.unpublished_ahead.is_some_and(|n| n > 0) || snap.upstream_behind.is_some_and(|n| n > 0)
}

/// Local git2 snapshot. `remotes` is the in-memory GitHub list (may be empty).
/// Does not fetch or call GitHub.
#[must_use]
pub fn snapshot_library_row(
    path: &Path,
    remotes: &[github::GithubRemoteRepo],
) -> Option<LibraryRowSnapshot> {
    let hint = super::needs_work_hint(path)?;
    let github = git::list_remotes(path).ok().and_then(|listed| {
        github::github_repo_from_remotes(
            listed
                .iter()
                .map(|remote| (remote.name.as_str(), remote.url.as_str())),
            Some("origin"),
        )
    });
    let pushed = github.as_ref().and_then(|local| {
        remotes
            .iter()
            .find(|remote| {
                local.owner.eq_ignore_ascii_case(&remote.owner)
                    && local.name.eq_ignore_ascii_case(&remote.name)
            })
            .and_then(|remote| remote.pushed_at_unix)
    });
    let pinned = crate::worktree::clone_record::read_clone_state(path)
        .is_some_and(|state| state.linked && state.pinned);
    let graph = if pinned {
        None
    } else {
        git::unpublished_ahead_behind(path)
    };
    Some(LibraryRowSnapshot {
        status: Some(hint),
        github_owner: github.as_ref().map(|repo| repo.owner.clone()),
        github_name: github.as_ref().map(|repo| repo.name.clone()),
        head_unix: git::head_commit_unix(path),
        unpublished_ahead: graph.map(|(ahead, _)| ahead),
        upstream_behind: graph.map(|(_, behind)| behind),
        github_pushed_unix: pushed,
    })
}

/// JSON for [store_library_row_cache].
#[must_use]
pub fn library_row_cache_body(snap: &LibraryRowSnapshot) -> String {
    let mut body = serde_json::json!({
        "version": LIBRARY_ROW_CACHE_VERSION,
    });
    if let Some(status) = snap.status {
        body["status"] = serde_json::json!(status.cache_key());
    }
    if let Some(owner) = snap
        .github_owner
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        body["github_owner"] = serde_json::json!(owner);
    }
    if let Some(name) = snap
        .github_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        body["github_name"] = serde_json::json!(name);
    }
    if let Some(head) = snap.head_unix {
        body["head_unix"] = serde_json::json!(head);
    }
    if let Some(ahead) = snap.unpublished_ahead {
        body["unpublished_ahead"] = serde_json::json!(ahead as u64);
    }
    if let Some(behind) = snap.upstream_behind {
        body["upstream_behind"] = serde_json::json!(behind as u64);
    }
    if let Some(pushed) = snap.github_pushed_unix {
        body["github_pushed_unix"] = serde_json::json!(pushed);
    }
    body.to_string()
}

/// Parse a cache document. Unknown versions and token-looking strings are `None`.
#[must_use]
pub fn parse_library_row_cache(body: &str) -> Option<LibraryRowSnapshot> {
    let map = serde_json::from_str::<Value>(body)
        .ok()?
        .as_object()?
        .clone();
    let version = cache_u64(&map, "version")?;
    if version != LIBRARY_ROW_CACHE_VERSION {
        return None;
    }
    let owner = cache_opt_string(&map, "github_owner")?;
    let name = cache_opt_string(&map, "github_name")?;
    if owner.as_deref().is_some_and(github::looks_like_oauth_token)
        || name.as_deref().is_some_and(github::looks_like_oauth_token)
    {
        return None;
    }
    Some(LibraryRowSnapshot {
        status: cache_opt_string(&map, "status")?
            .as_deref()
            .and_then(NeedsWorkHint::from_cache_key),
        github_owner: owner,
        github_name: name,
        head_unix: cache_opt_i64(&map, "head_unix"),
        unpublished_ahead: cache_u64(&map, "unpublished_ahead").map(|n| n as usize),
        upstream_behind: cache_u64(&map, "upstream_behind").map(|n| n as usize),
        github_pushed_unix: cache_opt_i64(&map, "github_pushed_unix"),
    })
}

/// Load a row snapshot. Missing or oversized files are `None`.
#[must_use]
pub fn load_library_row_cache(workdir: &Path) -> Option<LibraryRowSnapshot> {
    let path = library_row_cache_path(workdir);
    let meta = fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > LIBRARY_ROW_CACHE_MAX_BYTES {
        return None;
    }
    parse_library_row_cache(&fs::read_to_string(&path).ok()?)
}

/// Write `{workdir}/.git-mgr/library.json` (create dirs; atomic rename).
pub fn store_library_row_cache(workdir: &Path, snap: &LibraryRowSnapshot) -> io::Result<()> {
    crate::git::with_worktree_operation_io(workdir, "store library row cache", || {
        store_library_row_cache_locked(workdir, snap)
    })
}

fn store_library_row_cache_locked(workdir: &Path, snap: &LibraryRowSnapshot) -> io::Result<()> {
    let dest = library_row_cache_path(workdir);
    let Some(parent) = dest.parent() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid library cache path",
        ));
    };
    fs::create_dir_all(parent)?;
    let body = library_row_cache_body(snap);
    let tmp = dest.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(body.as_bytes())?;
        file.sync_all()?;
    }
    fs::rename(&tmp, &dest)
}

fn cache_u64(map: &Map<String, Value>, key: &str) -> Option<u64> {
    map.get(key).and_then(Value::as_u64)
}

fn cache_opt_i64(map: &Map<String, Value>, key: &str) -> Option<i64> {
    map.get(key).and_then(Value::as_i64)
}

fn cache_opt_string(map: &Map<String, Value>, key: &str) -> Option<Option<String>> {
    match map.get(key) {
        None => Some(None),
        Some(Value::String(text)) => {
            let text = text.trim();
            if text.is_empty() {
                Some(None)
            } else {
                Some(Some(text.to_string()))
            }
        }
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_remote_is_newer_requires_both_times() {
        assert!(!github_remote_is_newer(None, Some(2)));
        assert!(!github_remote_is_newer(Some(2), None));
        assert!(!github_remote_is_newer(Some(2), Some(2)));
        assert!(github_remote_is_newer(Some(1), Some(2)));
        assert!(!github_remote_is_newer(Some(3), Some(2)));
    }

    #[test]
    fn library_github_needs_sync_is_ahead_or_behind_not_pushed_at() {
        let idle = LibraryRowSnapshot {
            status: Some(NeedsWorkHint::Clean),
            github_owner: Some("acme".into()),
            github_name: Some("app".into()),
            head_unix: Some(10),
            unpublished_ahead: Some(0),
            upstream_behind: Some(0),
            github_pushed_unix: Some(11),
        };
        assert!(
            !library_github_needs_sync(&idle),
            "newer pushed_at must not pulse when the tracking branch is even"
        );
        let mut ahead = idle.clone();
        ahead.unpublished_ahead = Some(2);
        assert!(library_github_needs_sync(&ahead));
        let mut behind = idle.clone();
        behind.upstream_behind = Some(1);
        assert!(library_github_needs_sync(&behind));
        let mut missing = idle;
        missing.unpublished_ahead = None;
        missing.upstream_behind = None;
        assert!(!library_github_needs_sync(&missing));
    }

    #[test]
    fn library_row_cache_roundtrip_and_rejects_unknown_version() {
        let snap = LibraryRowSnapshot {
            status: Some(NeedsWorkHint::Dirty),
            github_owner: Some("acme".into()),
            github_name: Some("app".into()),
            head_unix: Some(100),
            unpublished_ahead: Some(2),
            upstream_behind: Some(0),
            github_pushed_unix: Some(150),
        };
        let parsed = parse_library_row_cache(&library_row_cache_body(&snap)).expect("parse");
        assert_eq!(parsed, snap);
        assert!(github_remote_is_newer(
            parsed.head_unix,
            parsed.github_pushed_unix
        ));
        assert_eq!(parsed.github_ref().expect("ref").slug(), "acme/app");
        assert!(parse_library_row_cache("{\"version\":99}").is_none());
        assert!(parse_library_row_cache("{\"version\":1,\"github_owner\":\"ghu_leak\"}").is_none());
    }

    #[test]
    fn store_library_row_cache_writes_under_git_mgr() {
        let tmp = tempfile::TempDir::new().expect("tmp");
        let work = tmp.path();
        let snap = LibraryRowSnapshot {
            status: Some(NeedsWorkHint::Clean),
            github_owner: None,
            github_name: None,
            head_unix: Some(1),
            unpublished_ahead: Some(0),
            upstream_behind: Some(0),
            github_pushed_unix: None,
        };
        store_library_row_cache(work, &snap).expect("store");
        let path = library_row_cache_path(work);
        assert!(path.ends_with(".git-mgr/library.json"));
        let loaded = load_library_row_cache(work).expect("load");
        assert_eq!(loaded.status, Some(NeedsWorkHint::Clean));
        assert_eq!(loaded.head_unix, Some(1));
    }

    #[test]
    fn repair_lock_blocks_store_library_row_cache() {
        let tmp = tempfile::TempDir::new().expect("tmp");
        let work = tmp.path().join("repo");
        fs::create_dir(&work).expect("repo dir");
        git2::Repository::init(&work).expect("repo");
        let snap = LibraryRowSnapshot {
            status: Some(NeedsWorkHint::Clean),
            github_owner: None,
            github_name: None,
            head_unix: Some(1),
            unpublished_ahead: Some(0),
            upstream_behind: Some(0),
            github_pushed_unix: None,
        };
        let path = library_row_cache_path(&work);

        let result =
            crate::git::with_repair_lock_for_test(&work, || store_library_row_cache(&work, &snap));
        assert!(result.is_err(), "library cache changed under repair");
        assert!(!path.exists(), "blocked cache writer created its file");
        store_library_row_cache(&work, &snap).expect("store after release");
        assert!(load_library_row_cache(&work).is_some());
    }
}
