//! GitHub About cache under `{workdir}/.git-mgr/github/about.json`.
//!
//! Public description and star/watch/fork counts only. Never tokens.
//! Layout: [docs/project_build/git-mgr-dir.md].

use super::*;
use crate::worktree::mgr;
use serde_json::{Map, Value};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Cache document version. Unknown versions are ignored.
pub const GITHUB_ABOUT_CACHE_VERSION: u64 = 1;

/// Path under [mgr::GIT_MGR_DIR] for the About document.
pub const GITHUB_ABOUT_CACHE_REL: &str = "github/about.json";

const ABOUT_CACHE_MAX_BYTES: u64 = 64 * 1024;

/// `{workdir}/.git-mgr/github/about.json`.
#[must_use]
pub fn github_about_cache_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join(GITHUB_ABOUT_CACHE_REL)
}

/// JSON for [store_repo_about_cache]. Keys are public metadata only.
#[must_use]
pub fn github_about_cache_body(repo: &GithubRepoRef, about: &GithubRepoAbout) -> String {
    serde_json::json!({
        "version": GITHUB_ABOUT_CACHE_VERSION,
        "owner": repo.owner,
        "name": repo.name,
        "description": github_clamp_repo_description(&about.description),
        "stars": about.stars,
        "watching": about.watching,
        "forks": about.forks,
    })
    .to_string()
}

/// Parse a cache document. Owner/name must match `repo` (ASCII case-insensitive).
#[must_use]
pub fn parse_github_about_cache(body: &str, repo: &GithubRepoRef) -> Option<GithubRepoAbout> {
    let map = json_object(body).ok()?;
    let version = cache_u64(&map, "version")?;
    if version != GITHUB_ABOUT_CACHE_VERSION {
        return None;
    }
    let owner = optional_string(&map, "owner")?;
    let name = optional_string(&map, "name")?;
    if !owner.eq_ignore_ascii_case(&repo.owner) || !name.eq_ignore_ascii_case(&repo.name) {
        return None;
    }
    Some(GithubRepoAbout {
        description: github_clamp_repo_description(
            optional_string(&map, "description")
                .unwrap_or_default()
                .as_str(),
        ),
        stars: cache_u64(&map, "stars")?,
        watching: cache_u64(&map, "watching").unwrap_or(0),
        forks: cache_u64(&map, "forks")?,
    })
}

/// Load About from disk. Missing, oversized, or mismatched files are `None`.
#[must_use]
pub fn load_repo_about_cache(workdir: &Path, repo: &GithubRepoRef) -> Option<GithubRepoAbout> {
    let path = github_about_cache_path(workdir);
    let meta = fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > ABOUT_CACHE_MAX_BYTES {
        return None;
    }
    let body = fs::read_to_string(&path).ok()?;
    parse_github_about_cache(&body, repo)
}

/// Write About to `.git-mgr/github/about.json` (create dirs; atomic rename).
pub fn store_repo_about_cache(
    workdir: &Path,
    repo: &GithubRepoRef,
    about: &GithubRepoAbout,
) -> io::Result<()> {
    let dest = github_about_cache_path(workdir);
    let Some(parent) = dest.parent() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid About cache path",
        ));
    };
    fs::create_dir_all(parent)?;
    let body = github_about_cache_body(repo, about);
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
