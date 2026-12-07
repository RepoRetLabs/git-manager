//! GitHub About cache under `{workdir}/.git-mgr/github/about.json`.
//!
//! Public description and star/watch/fork counts only. Never tokens.
//! Layout: [docs/project_build/git-mgr-dir.md].

use super::*;
use crate::worktree::mgr;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Cache document version. Unknown versions are ignored.
pub const GITHUB_ABOUT_CACHE_VERSION: u64 = 1;

/// Path under [mgr::GIT_MGR_DIR] for the About document.
pub const GITHUB_ABOUT_CACHE_REL: &str = "github/about.json";

const ABOUT_CACHE_MAX_BYTES: u64 = 64 * 1024;
const REPOS_CACHE_MAX_BYTES: u64 = 512 * 1024;

/// Cache document version for `{workdir}/.git-mgr/github/repos.json`.
pub const GITHUB_REPOS_CACHE_VERSION: u64 = 1;

/// Path under [mgr::GIT_MGR_DIR] for the signed-in catalog list.
pub const GITHUB_REPOS_CACHE_REL: &str = "github/repos.json";

/// Cache document version for `{workdir}/.git-mgr/github/catalog-about.json`.
pub const GITHUB_CATALOG_ABOUT_CACHE_VERSION: u64 = 1;

/// Path under [mgr::GIT_MGR_DIR] for catalog About (all listed repos).
pub const GITHUB_CATALOG_ABOUT_CACHE_REL: &str = "github/catalog-about.json";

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
        can_push: false,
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

fn cache_i64(map: &Map<String, Value>, key: &str) -> Option<i64> {
    map.get(key).and_then(Value::as_i64)
}

fn cache_bool(map: &Map<String, Value>, key: &str) -> Option<bool> {
    map.get(key).and_then(Value::as_bool)
}

/// `{workdir}/.git-mgr/github/repos.json`.
#[must_use]
pub fn github_repos_cache_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join(GITHUB_REPOS_CACHE_REL)
}

/// JSON for [store_github_repos_cache]. Public list metadata only.
#[must_use]
pub fn github_repos_cache_body(login: &str, list: &GithubRepoList) -> String {
    let repos: Vec<Value> = list
        .repos
        .iter()
        .map(|repo| {
            let mut row = serde_json::json!({
                "owner": repo.owner,
                "name": repo.name,
                "clone_url": repo.clone_url,
                "private": repo.private,
            });
            if let Some(pushed) = repo.pushed_at_unix {
                row["pushed_at_unix"] = serde_json::json!(pushed);
            }
            if repo.can_push {
                row["can_push"] = serde_json::json!(true);
            }
            row
        })
        .collect();
    serde_json::json!({
        "version": GITHUB_REPOS_CACHE_VERSION,
        "login": login.trim(),
        "installation_count": list.installation_count as u64,
        "repos": repos,
    })
    .to_string()
}

/// Parse a catalog cache. `login` must match (ASCII case-insensitive).
#[must_use]
pub fn parse_github_repos_cache(body: &str, login: &str) -> Option<GithubRepoList> {
    let login = login.trim();
    if login.is_empty() {
        return None;
    }
    let map = json_object(body).ok()?;
    let version = cache_u64(&map, "version")?;
    if version != GITHUB_REPOS_CACHE_VERSION {
        return None;
    }
    let stored = optional_string(&map, "login")?;
    if !stored.eq_ignore_ascii_case(login) || looks_like_oauth_token(&stored) {
        return None;
    }
    let installation_count = cache_u64(&map, "installation_count").unwrap_or(0) as usize;
    let rows = map.get("repos")?.as_array()?;
    let cap = USER_REPOS_PER_PAGE * USER_REPOS_MAX_PAGES as usize;
    if rows.len() > cap {
        return None;
    }
    let mut repos = Vec::with_capacity(rows.len());
    for value in rows {
        let row = value.as_object()?;
        let owner = optional_string(row, "owner").filter(|s| !s.is_empty())?;
        let name = optional_string(row, "name").filter(|s| !s.is_empty())?;
        let clone_url = optional_string(row, "clone_url").filter(|s| !s.is_empty())?;
        let private = cache_bool(row, "private")?;
        if looks_like_oauth_token(&owner)
            || looks_like_oauth_token(&name)
            || looks_like_oauth_token(&clone_url)
        {
            return None;
        }
        let repo = GithubRemoteRepo {
            owner,
            name,
            clone_url,
            private,
            pushed_at_unix: cache_i64(row, "pushed_at_unix"),
            can_push: cache_bool(row, "can_push").unwrap_or(false),
        };
        github_clone_url_to_fetch(&repo).ok()?;
        repos.push(repo);
    }
    Some(GithubRepoList {
        repos,
        installation_count,
    })
}

/// Load the catalog list. Missing, oversized, or mismatched files are `None`.
#[must_use]
pub fn load_github_repos_cache(workdir: &Path, login: &str) -> Option<GithubRepoList> {
    let path = github_repos_cache_path(workdir);
    let meta = fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > REPOS_CACHE_MAX_BYTES {
        return None;
    }
    parse_github_repos_cache(&fs::read_to_string(&path).ok()?, login)
}

/// Write `{workdir}/.git-mgr/github/repos.json` (create dirs; atomic rename).
pub fn store_github_repos_cache(
    workdir: &Path,
    login: &str,
    list: &GithubRepoList,
) -> io::Result<()> {
    let dest = github_repos_cache_path(workdir);
    let Some(parent) = dest.parent() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid repos cache path",
        ));
    };
    fs::create_dir_all(parent)?;
    let body = github_repos_cache_body(login, list);
    if body.len() as u64 > REPOS_CACHE_MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "repos cache too large",
        ));
    }
    let tmp = dest.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(body.as_bytes())?;
        file.sync_all()?;
    }
    fs::rename(&tmp, &dest)
}

/// `{workdir}/.git-mgr/github/catalog-about.json`.
#[must_use]
pub fn github_catalog_about_cache_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join(GITHUB_CATALOG_ABOUT_CACHE_REL)
}

fn catalog_about_entry_json(about: &GithubRepoAbout) -> Value {
    serde_json::json!({
        "description": github_clamp_repo_description(&about.description),
        "stars": about.stars,
        "watching": about.watching,
        "forks": about.forks,
    })
}

fn parse_catalog_about_entry(value: &Value) -> Option<GithubRepoAbout> {
    let row = value.as_object()?;
    let description = optional_string(row, "description").unwrap_or_default();
    if looks_like_oauth_token(&description) {
        return None;
    }
    Some(GithubRepoAbout {
        description: github_clamp_repo_description(&description),
        stars: cache_u64(row, "stars")?,
        watching: cache_u64(row, "watching").unwrap_or(0),
        forks: cache_u64(row, "forks")?,
        can_push: false,
    })
}

/// JSON for [store_github_catalog_about_cache]. Public About only; never tokens.
#[must_use]
pub fn github_catalog_about_cache_body(
    login: &str,
    abouts: &HashMap<String, GithubRepoAbout>,
) -> String {
    let mut repos = serde_json::Map::new();
    for (slug, about) in abouts {
        let key = slug.trim().to_ascii_lowercase();
        if key.is_empty() || looks_like_oauth_token(&key) {
            continue;
        }
        repos.insert(key, catalog_about_entry_json(about));
    }
    serde_json::json!({
        "version": GITHUB_CATALOG_ABOUT_CACHE_VERSION,
        "login": login.trim(),
        "repos": repos,
    })
    .to_string()
}

/// Parse catalog About. `login` must match (ASCII case-insensitive).
#[must_use]
pub fn parse_github_catalog_about_cache(
    body: &str,
    login: &str,
) -> Option<HashMap<String, GithubRepoAbout>> {
    let login = login.trim();
    if login.is_empty() {
        return None;
    }
    let map = json_object(body).ok()?;
    let version = cache_u64(&map, "version")?;
    if version != GITHUB_CATALOG_ABOUT_CACHE_VERSION {
        return None;
    }
    let stored = optional_string(&map, "login")?;
    if !stored.eq_ignore_ascii_case(login) || looks_like_oauth_token(&stored) {
        return None;
    }
    let rows = map.get("repos")?.as_object()?;
    let cap = USER_REPOS_PER_PAGE * USER_REPOS_MAX_PAGES as usize;
    if rows.len() > cap {
        return None;
    }
    let mut out = HashMap::new();
    for (slug, value) in rows {
        let key = slug.trim().to_ascii_lowercase();
        if key.is_empty() || looks_like_oauth_token(&key) || !key.contains('/') {
            return None;
        }
        let about = parse_catalog_about_entry(value)?;
        out.insert(key, about);
    }
    Some(out)
}

/// Load catalog About. Missing, oversized, or mismatched files are `None`.
#[must_use]
pub fn load_github_catalog_about_cache(
    workdir: &Path,
    login: &str,
) -> Option<HashMap<String, GithubRepoAbout>> {
    let path = github_catalog_about_cache_path(workdir);
    let meta = fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > REPOS_CACHE_MAX_BYTES {
        return None;
    }
    parse_github_catalog_about_cache(&fs::read_to_string(&path).ok()?, login)
}

/// Write `{workdir}/.git-mgr/github/catalog-about.json` (create dirs; atomic rename).
pub fn store_github_catalog_about_cache(
    workdir: &Path,
    login: &str,
    abouts: &HashMap<String, GithubRepoAbout>,
) -> io::Result<()> {
    let dest = github_catalog_about_cache_path(workdir);
    let Some(parent) = dest.parent() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid catalog About cache path",
        ));
    };
    fs::create_dir_all(parent)?;
    let body = github_catalog_about_cache_body(login, abouts);
    if body.len() as u64 > REPOS_CACHE_MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "catalog About cache too large",
        ));
    }
    let tmp = dest.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(body.as_bytes())?;
        file.sync_all()?;
    }
    fs::rename(&tmp, &dest)
}

/// Insert or replace one slug in the catalog About cache.
pub fn upsert_github_catalog_about_cache(
    workdir: &Path,
    login: &str,
    slug: &str,
    about: &GithubRepoAbout,
) -> io::Result<()> {
    let key = slug.trim().to_ascii_lowercase();
    if key.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "empty catalog About slug",
        ));
    }
    let mut abouts = load_github_catalog_about_cache(workdir, login).unwrap_or_default();
    abouts.insert(key, about.clone());
    store_github_catalog_about_cache(workdir, login, &abouts)
}

/// Same catalog rows (slug, visibility, clone URL, `pushed_at`).
#[must_use]
pub fn github_repo_lists_match(left: &[GithubRemoteRepo], right: &[GithubRemoteRepo]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.iter().zip(right).all(|(a, b)| {
        a.owner.eq_ignore_ascii_case(&b.owner)
            && a.name.eq_ignore_ascii_case(&b.name)
            && a.private == b.private
            && a.clone_url == b.clone_url
            && a.pushed_at_unix == b.pushed_at_unix
            && a.can_push == b.can_push
    })
}

/// Same Repository Center rows (slug, visibility, clone URL). `pushed_at` may differ.
/// A background refresh uses this so a timestamp change does not rebuild the list.
#[must_use]
pub fn github_catalog_rows_same(left: &[GithubRemoteRepo], right: &[GithubRemoteRepo]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.iter().zip(right).all(|(a, b)| {
        a.owner.eq_ignore_ascii_case(&b.owner)
            && a.name.eq_ignore_ascii_case(&b.name)
            && a.private == b.private
            && a.clone_url == b.clone_url
    })
}

#[cfg(test)]
mod repos_cache_tests {
    use super::*;

    fn sample_list() -> GithubRepoList {
        GithubRepoList {
            repos: vec![GithubRemoteRepo {
                owner: "acme".into(),
                name: "app".into(),
                clone_url: "https://github.com/acme/app.git".into(),
                private: false,
                pushed_at_unix: Some(0),
                can_push: true,
            }],
            installation_count: 1,
        }
    }

    #[test]
    fn github_repos_cache_roundtrip_and_rejects_other_login() {
        let list = sample_list();
        let body = github_repos_cache_body("alice", &list);
        let parsed = parse_github_repos_cache(&body, "Alice").expect("parse");
        assert!(github_repo_lists_match(&parsed.repos, &list.repos));
        assert!(github_catalog_rows_same(&parsed.repos, &list.repos));
        assert_eq!(parsed.installation_count, 1);
        assert!(parsed.repos[0].can_push);
        let mut without_push = serde_json::from_str::<serde_json::Value>(&body).expect("json");
        without_push["repos"][0]
            .as_object_mut()
            .expect("row")
            .remove("can_push");
        let older = parse_github_repos_cache(&without_push.to_string(), "alice").expect("older");
        assert!(!older.repos[0].can_push);
        assert!(parse_github_repos_cache(&body, "bob").is_none());
        assert!(parse_github_repos_cache(
            "{\"version\":9,\"login\":\"alice\",\"repos\":[]}",
            "alice"
        )
        .is_none());
    }

    #[test]
    fn github_catalog_rows_same_ignores_pushed_at() {
        let left = sample_list().repos;
        let mut right = left.clone();
        assert!(github_catalog_rows_same(&left, &right));
        right[0].pushed_at_unix = Some(10);
        assert!(github_catalog_rows_same(&left, &right));
        assert!(!github_repo_lists_match(&left, &right));
        right[0].pushed_at_unix = Some(0);
        right[0].can_push = false;
        assert!(github_catalog_rows_same(&left, &right));
        assert!(!github_repo_lists_match(&left, &right));
        right[0].can_push = true;
        right[0].private = true;
        assert!(!github_catalog_rows_same(&left, &right));
        right[0].private = false;
        right.push(GithubRemoteRepo {
            owner: "acme".into(),
            name: "other".into(),
            clone_url: "https://github.com/acme/other.git".into(),
            private: false,
            pushed_at_unix: Some(1),
            can_push: false,
        });
        assert!(!github_catalog_rows_same(&left, &right));
    }

    #[test]
    fn github_repos_cache_rejects_token_clone_url() {
        let mut list = sample_list();
        list.repos[0].clone_url = "https://ghu_leak@github.com/acme/app.git".into();
        let body = github_repos_cache_body("alice", &list);
        assert!(parse_github_repos_cache(&body, "alice").is_none());
    }

    #[test]
    fn store_github_repos_cache_writes_under_git_mgr() {
        let tmp = tempfile::TempDir::new().expect("tmp");
        let list = sample_list();
        store_github_repos_cache(tmp.path(), "alice", &list).expect("store");
        let path = github_repos_cache_path(tmp.path());
        assert!(path.ends_with(".git-mgr/github/repos.json"));
        let loaded = load_github_repos_cache(tmp.path(), "alice").expect("load");
        assert_eq!(loaded.repos[0].slug(), "acme/app");
    }
}

#[cfg(test)]
mod catalog_about_cache_tests {
    use super::*;

    fn sample_about() -> GithubRepoAbout {
        GithubRepoAbout {
            description: "A library".into(),
            stars: 12,
            watching: 3,
            forks: 1,
            can_push: false,
        }
    }

    #[test]
    fn catalog_about_cache_roundtrip_and_rejects_other_login() {
        let mut abouts = HashMap::new();
        abouts.insert("acme/app".into(), sample_about());
        let body = github_catalog_about_cache_body("alice", &abouts);
        assert!(body.contains("\"version\":1"));
        assert!(!body.contains("access_token"));
        let parsed = parse_github_catalog_about_cache(&body, "Alice").expect("parse");
        assert_eq!(parsed.get("acme/app").expect("row"), &sample_about());
        assert!(parse_github_catalog_about_cache(&body, "bob").is_none());
        assert!(parse_github_catalog_about_cache(
            "{\"version\":9,\"login\":\"alice\",\"repos\":{}}",
            "alice"
        )
        .is_none());
    }

    #[test]
    fn upsert_catalog_about_cache_writes_under_git_mgr() {
        let tmp = tempfile::TempDir::new().expect("tmp");
        upsert_github_catalog_about_cache(tmp.path(), "alice", "Acme/App", &sample_about())
            .expect("upsert");
        let path = github_catalog_about_cache_path(tmp.path());
        assert!(path.ends_with(".git-mgr/github/catalog-about.json"));
        let loaded = load_github_catalog_about_cache(tmp.path(), "alice").expect("load");
        assert_eq!(loaded.get("acme/app").expect("row"), &sample_about());
        let extra = GithubRepoAbout {
            description: "Other".into(),
            stars: 0,
            watching: 0,
            forks: 0,
            can_push: false,
        };
        upsert_github_catalog_about_cache(tmp.path(), "alice", "acme/other", &extra)
            .expect("merge");
        let merged = load_github_catalog_about_cache(tmp.path(), "alice").expect("merged");
        assert_eq!(merged.len(), 2);
        assert_eq!(
            merged.get("acme/app").expect("kept").description,
            "A library"
        );
    }
}
