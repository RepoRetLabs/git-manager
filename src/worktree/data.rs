//! Permanent app data under `{workdir}/.git-mgr/data/`.
//!
//! Not a GitHub cache. The About description is kept here and sent when the
//! repository is created on GitHub. A linked save that cannot reach GitHub
//! stays pending in this folder. Layout: [docs/project_build/git-mgr-dir.md].

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::github::github_clamp_repo_description;
use crate::worktree::mgr;

/// Document version for `{workdir}/.git-mgr/data/about.json`.
pub const LOCAL_ABOUT_VERSION: u64 = 1;

/// Path under [mgr::GIT_MGR_DIR].
pub const LOCAL_ABOUT_REL: &str = "data/about.json";

/// Descriptions waiting to reach GitHub, keyed by `owner/name`.
///
/// Used when that repository is not cloned on this computer. A cloned
/// worktree keeps the same flag on [LOCAL_ABOUT_REL].
pub const PENDING_ABOUT_REL: &str = "data/about-pending.json";

/// Stored About text. `pending` means a linked repository still needs upload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalAboutRecord {
    /// Clamped repository description.
    pub description: String,
    /// `true` after a save that could not reach GitHub.
    pub pending: bool,
}

const LOCAL_ABOUT_MAX_BYTES: u64 = 64 * 1024;
const PENDING_ABOUT_MAX_BYTES: u64 = 256 * 1024;

/// `{workdir}/.git-mgr/data/about.json`.
#[must_use]
pub fn local_about_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join(LOCAL_ABOUT_REL)
}

/// JSON for [store_local_about]. Description only. Never tokens.
#[must_use]
pub fn local_about_body(description: &str, pending: bool) -> String {
    serde_json::json!({
        "version": LOCAL_ABOUT_VERSION,
        "description": github_clamp_repo_description(description),
        "pending": pending,
    })
    .to_string()
}

/// Parse a local About file. Unknown versions are ignored. Missing `pending` is false.
#[must_use]
pub fn parse_local_about(body: &str) -> Option<LocalAboutRecord> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let map = value.as_object()?;
    let version = map.get("version")?.as_u64()?;
    if version != LOCAL_ABOUT_VERSION {
        return None;
    }
    let description = map.get("description")?.as_str().unwrap_or("");
    Some(LocalAboutRecord {
        description: github_clamp_repo_description(description),
        pending: map
            .get("pending")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
    })
}

/// Load the stored description. Missing or unreadable files are `None`.
#[must_use]
pub fn load_local_about(workdir: &Path) -> Option<String> {
    load_local_about_record(workdir).map(|record| record.description)
}

/// Load description and whether GitHub still needs this text.
#[must_use]
pub fn load_local_about_record(workdir: &Path) -> Option<LocalAboutRecord> {
    let path = local_about_path(workdir);
    let meta = fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > LOCAL_ABOUT_MAX_BYTES {
        return None;
    }
    let body = fs::read_to_string(&path).ok()?;
    parse_local_about(&body)
}

/// Write the description (create dirs; atomic rename). `pending` is the upload flag.
pub fn store_local_about(workdir: &Path, description: &str, pending: bool) -> io::Result<()> {
    let dest = local_about_path(workdir);
    write_atomic(&dest, &local_about_body(description, pending))
}

/// `{workdir}/.git-mgr/data/about-pending.json`.
#[must_use]
pub fn pending_about_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join(PENDING_ABOUT_REL)
}

/// Local description while a linked repository still needs upload.
#[must_use]
pub fn pending_local_description(workdir: &Path) -> Option<String> {
    let record = load_local_about_record(workdir)?;
    record.pending.then_some(record.description)
}

/// Pending text wins, including an empty clear. `None` keeps the server text.
#[must_use]
pub fn about_description_with_pending(server: &str, pending: Option<&str>) -> String {
    match pending {
        Some(text) => text.to_string(),
        None => server.to_string(),
    }
}

/// One waiting description. Missing files and unknown slugs are `None`.
#[must_use]
pub fn load_pending_about(workdir: &Path, slug: &str) -> Option<String> {
    let key = pending_about_key(slug)?;
    read_pending_map(workdir).ok()?.get(&key).cloned()
}

/// Remember a description that still needs `PATCH`. Unknown slugs are refused.
pub fn store_pending_about(workdir: &Path, slug: &str, description: &str) -> io::Result<()> {
    let key = pending_about_key(slug)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid repository name"))?;
    let mut repos = read_pending_map(workdir)?;
    repos.insert(key, github_clamp_repo_description(description));
    write_pending_map(workdir, &repos)
}

/// Drop one waiting description. An empty map removes the file.
pub fn clear_pending_about(workdir: &Path, slug: &str) -> io::Result<()> {
    let Some(key) = pending_about_key(slug) else {
        return Ok(());
    };
    let path = pending_about_path(workdir);
    if !path.exists() {
        return Ok(());
    }
    let mut repos = read_pending_map(workdir)?;
    if repos.remove(&key).is_none() {
        return Ok(());
    }
    if repos.is_empty() {
        fs::remove_file(path)?;
        return Ok(());
    }
    write_pending_map(workdir, &repos)
}

fn pending_about_segment(part: &str) -> bool {
    if part.is_empty() || part == "." || part == ".." || part.len() > 100 {
        return false;
    }
    part.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

fn pending_about_key(slug: &str) -> Option<String> {
    let slug = slug.trim().to_ascii_lowercase();
    let (owner, name) = slug.split_once('/')?;
    if !pending_about_segment(owner) || !pending_about_segment(name) {
        return None;
    }
    Some(format!("{owner}/{name}"))
}

fn read_pending_map(workdir: &Path) -> io::Result<BTreeMap<String, String>> {
    let path = pending_about_path(workdir);
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    let meta = fs::metadata(&path)?;
    if !meta.is_file() || meta.len() > PENDING_ABOUT_MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "pending About file is unreadable",
        ));
    }
    let body = fs::read_to_string(&path)?;
    parse_pending_about(&body).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "pending About file is unreadable",
        )
    })
}

fn parse_pending_about(body: &str) -> Option<BTreeMap<String, String>> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let map = value.as_object()?;
    let version = map.get("version")?.as_u64()?;
    if version != LOCAL_ABOUT_VERSION {
        return None;
    }
    let repos = map.get("repos")?.as_object()?;
    let mut out = BTreeMap::new();
    for (key, value) in repos {
        let Some(key) = pending_about_key(key) else {
            continue;
        };
        let Some(text) = value.as_str() else {
            continue;
        };
        out.insert(key, github_clamp_repo_description(text));
    }
    Some(out)
}

fn write_pending_map(workdir: &Path, repos: &BTreeMap<String, String>) -> io::Result<()> {
    let body = serde_json::json!({
        "version": LOCAL_ABOUT_VERSION,
        "repos": repos,
    })
    .to_string();
    write_atomic(&pending_about_path(workdir), &body)
}

fn write_atomic(dest: &Path, body: &str) -> io::Result<()> {
    let Some(parent) = dest.parent() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid local About path",
        ));
    };
    fs::create_dir_all(parent)?;
    let tmp = dest.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(body.as_bytes())?;
        file.sync_all()?;
    }
    fs::rename(&tmp, dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_about_round_trip_clamps_and_rejects_unknown_version() {
        let body = local_about_body("  Hello  ", true);
        let parsed = parse_local_about(&body).expect("parse");
        assert_eq!(parsed.description, "Hello");
        assert!(parsed.pending);
        let older = parse_local_about(r#"{"version":1,"description":"kept"}"#).expect("old");
        assert_eq!(older.description, "kept");
        assert!(!older.pending);
        assert!(parse_local_about(r#"{"version":2,"description":"x"}"#).is_none());
        assert!(parse_local_about("not json").is_none());
        let tmp = tempfile::tempdir().expect("temp");
        store_local_about(tmp.path(), "Saved here", false).expect("store");
        assert_eq!(
            local_about_path(tmp.path()),
            tmp.path().join(".git-mgr/data/about.json")
        );
        assert_eq!(load_local_about(tmp.path()).as_deref(), Some("Saved here"));
        assert!(pending_local_description(tmp.path()).is_none());
        store_local_about(tmp.path(), "Waiting", true).expect("pending");
        assert_eq!(
            pending_local_description(tmp.path()).as_deref(),
            Some("Waiting")
        );
        assert_eq!(about_description_with_pending("server", Some("")), "");
        assert_eq!(
            about_description_with_pending("server", Some("local")),
            "local"
        );
        assert_eq!(about_description_with_pending("server", None), "server");
    }

    #[test]
    fn pending_about_map_round_trip_clears_and_rejects_bad_slugs() {
        let tmp = tempfile::tempdir().expect("temp");
        store_pending_about(tmp.path(), "Owner/Name", "  Cloud  ").expect("store");
        store_pending_about(tmp.path(), "other/repo", "Keep").expect("second");
        assert_eq!(
            pending_about_path(tmp.path()),
            tmp.path().join(".git-mgr/data/about-pending.json")
        );
        assert_eq!(
            load_pending_about(tmp.path(), "owner/name").as_deref(),
            Some("Cloud")
        );
        assert_eq!(
            load_pending_about(tmp.path(), "other/repo").as_deref(),
            Some("Keep")
        );
        assert!(load_pending_about(tmp.path(), "no-slash").is_none());
        assert!(store_pending_about(tmp.path(), "../etc", "no").is_err());
        clear_pending_about(tmp.path(), "owner/name").expect("clear");
        assert!(load_pending_about(tmp.path(), "owner/name").is_none());
        assert_eq!(
            load_pending_about(tmp.path(), "other/repo").as_deref(),
            Some("Keep")
        );
        clear_pending_about(tmp.path(), "other/repo").expect("clear last");
        assert!(!pending_about_path(tmp.path()).exists());
        assert!(parse_pending_about(r#"{"version":2,"repos":{}}"#).is_none());
    }
}
