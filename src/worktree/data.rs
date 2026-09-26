//! Permanent app data under `{workdir}/.git-mgr/data/`.
//!
//! Not a GitHub cache. The About description is kept here and sent when the
//! repository is created on GitHub. Layout: [docs/project_build/git-mgr-dir.md].

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::github::github_clamp_repo_description;
use crate::worktree::mgr;

/// Document version for `{workdir}/.git-mgr/data/about.json`.
pub const LOCAL_ABOUT_VERSION: u64 = 1;

/// Path under [mgr::GIT_MGR_DIR].
pub const LOCAL_ABOUT_REL: &str = "data/about.json";

const LOCAL_ABOUT_MAX_BYTES: u64 = 64 * 1024;

/// `{workdir}/.git-mgr/data/about.json`.
#[must_use]
pub fn local_about_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join(LOCAL_ABOUT_REL)
}

/// JSON for [store_local_about]. Description only. Never tokens.
#[must_use]
pub fn local_about_body(description: &str) -> String {
    serde_json::json!({
        "version": LOCAL_ABOUT_VERSION,
        "description": github_clamp_repo_description(description),
    })
    .to_string()
}

/// Parse a local About file. Unknown versions are ignored.
#[must_use]
pub fn parse_local_about(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let map = value.as_object()?;
    let version = map.get("version")?.as_u64()?;
    if version != LOCAL_ABOUT_VERSION {
        return None;
    }
    let description = map.get("description")?.as_str().unwrap_or("");
    Some(github_clamp_repo_description(description))
}

/// Load the stored description. Missing or unreadable files are `None`.
#[must_use]
pub fn load_local_about(workdir: &Path) -> Option<String> {
    let path = local_about_path(workdir);
    let meta = fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > LOCAL_ABOUT_MAX_BYTES {
        return None;
    }
    let body = fs::read_to_string(&path).ok()?;
    parse_local_about(&body)
}

/// Write the description (create dirs; atomic rename). Empty text is stored.
pub fn store_local_about(workdir: &Path, description: &str) -> io::Result<()> {
    let dest = local_about_path(workdir);
    let Some(parent) = dest.parent() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid local About path",
        ));
    };
    fs::create_dir_all(parent)?;
    let body = local_about_body(description);
    let tmp = dest.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(body.as_bytes())?;
        file.sync_all()?;
    }
    fs::rename(&tmp, &dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_about_round_trip_clamps_and_rejects_unknown_version() {
        let body = local_about_body("  Hello  ");
        assert_eq!(parse_local_about(&body).as_deref(), Some("Hello"));
        assert!(parse_local_about(r#"{"version":2,"description":"x"}"#).is_none());
        assert!(parse_local_about("not json").is_none());
        let tmp = tempfile::tempdir().expect("temp");
        store_local_about(tmp.path(), "Saved here").expect("store");
        assert_eq!(
            local_about_path(tmp.path()),
            tmp.path().join(".git-mgr/data/about.json")
        );
        assert_eq!(load_local_about(tmp.path()).as_deref(), Some("Saved here"));
    }
}
