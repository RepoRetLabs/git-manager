//! Per-repository Git tracking for `.git-mgr`.
//!
//! Absent means off. The choice is `{workdir}/.git-mgr/track.json`.
//! The same split is written to `.git/info/exclude`. `.gitignore` is not written.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::worktree::mgr;

const VERSION: u64 = 1;
const FILE_NAME: &str = "track.json";
const MAX_BYTES: u64 = 4 * 1024;
const BLOCK_START: &str = "# git-manager:tracking";
const BLOCK_END: &str = "# git-manager:tracking-end";

/// Menu text. The inactive word is gray in the menu widget.
pub const TRACKING_MENU_LABEL: &str = "Tracking: on | off";

/// Markup for [`TRACKING_MENU_LABEL`]. The idle word and the bar are dimmed.
#[must_use]
pub fn tracking_menu_markup(on: bool) -> String {
    let word = |active: bool, text: &str| {
        if active {
            text.to_string()
        } else {
            format!("<span alpha=\"50%\">{text}</span>")
        }
    };
    format!(
        "Tracking: {} <span alpha=\"50%\">|</span> {}",
        word(on, "on"),
        word(!on, "off")
    )
}

/// True after the repository has turned tracking on.
#[must_use]
pub fn enabled(workdir: &Path) -> bool {
    let path = pref_path(workdir);
    let Ok(meta) = fs::symlink_metadata(&path) else {
        return false;
    };
    if !meta.file_type().is_file() || meta.len() > MAX_BYTES {
        return false;
    }
    let Ok(text) = fs::read_to_string(&path) else {
        return false;
    };
    parse_enabled(&text).unwrap_or(false)
}

/// A path Git Manager may stage. Paths outside `.git-mgr` are admitted.
/// Inside it, only `data/**`, `keep/**`, `resource/**`, and `README.md`
/// are admitted, and only while tracking is on.
#[must_use]
pub fn admits(workdir: Option<&Path>, rel: &str) -> bool {
    if !is_mgr_path(rel) {
        return true;
    }
    let Some(workdir) = workdir else {
        return false;
    };
    enabled(workdir) && admitted_rel(rel)
}

/// Flip the stored switch and rewrite `.git/info/exclude`. Does not commit.
pub fn flip(workdir: &Path) -> io::Result<bool> {
    let next = !enabled(workdir);
    apply(workdir, next)?;
    Ok(next)
}

/// Store `on` and rewrite `.git/info/exclude`. Does not commit.
///
/// Restore uses this so the switch recorded in the archive comes back.
/// `track.json` stays out of the zip.
pub fn apply(workdir: &Path, on: bool) -> io::Result<()> {
    crate::git::with_worktree_operation_io(workdir, "store .git-mgr tracking", || {
        write_pref(workdir, on)?;
        write_exclude(workdir, on)?;
        Ok(())
    })
}

/// Write the exclude block for the stored switch. Missing means off.
pub fn sync(workdir: &Path) -> io::Result<()> {
    let on = enabled(workdir);
    crate::git::with_worktree_operation_io(workdir, "sync .git-mgr tracking", || {
        write_exclude(workdir, on)
    })
}

fn pref_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join(FILE_NAME)
}

fn is_mgr_path(rel: &str) -> bool {
    rel == mgr::GIT_MGR_DIR || rel.starts_with(&format!("{}/", mgr::GIT_MGR_DIR))
}

fn admitted_rel(rel: &str) -> bool {
    rel == format!("{}/{}", mgr::GIT_MGR_DIR, mgr::GIT_MGR_README)
        || rel.starts_with(&format!("{}/{}/", mgr::GIT_MGR_DIR, mgr::GIT_MGR_DATA))
        || rel.starts_with(&format!("{}/{}/", mgr::GIT_MGR_DIR, mgr::GIT_MGR_KEEP))
        || rel.starts_with(&format!("{}/{}/", mgr::GIT_MGR_DIR, mgr::GIT_MGR_RESOURCE))
}

fn parse_enabled(text: &str) -> Option<bool> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let map = value.as_object()?;
    if map.get("version")?.as_u64()? != VERSION {
        return None;
    }
    map.get("tracking")?.as_bool()
}

fn write_pref(workdir: &Path, on: bool) -> io::Result<()> {
    let dest = pref_path(workdir);
    let Some(parent) = dest.parent() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid tracking preference path",
        ));
    };
    fs::create_dir_all(parent)?;
    let body = format!("{{\n  \"version\": {VERSION},\n  \"tracking\": {on}\n}}\n");
    let tmp = dest.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(body.as_bytes())?;
        file.sync_all()?;
    }
    fs::rename(&tmp, dest)
}

fn exclude_block(on: bool) -> String {
    let rules = if on {
        format!(
            "{dir}/*\n!{dir}/{readme}\n!{dir}/{data}/\n!{dir}/{keep}/\n!{dir}/{resource}/\n",
            dir = mgr::GIT_MGR_DIR,
            readme = mgr::GIT_MGR_README,
            data = mgr::GIT_MGR_DATA,
            keep = mgr::GIT_MGR_KEEP,
            resource = mgr::GIT_MGR_RESOURCE,
        )
    } else {
        format!("{}/\n", mgr::GIT_MGR_DIR)
    };
    format!("{BLOCK_START}\n{rules}{BLOCK_END}\n")
}

fn splice_block(existing: &str, block: &str) -> String {
    let mut out = String::new();
    let mut skipping = false;
    for line in existing.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\n', '\r']);
        if trimmed == BLOCK_START {
            skipping = true;
            continue;
        }
        if skipping {
            if trimmed == BLOCK_END {
                skipping = false;
            }
            continue;
        }
        out.push_str(line);
    }
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(block);
    out
}

fn write_exclude(workdir: &Path, on: bool) -> io::Result<()> {
    let repo = match crate::git::open_repository(workdir) {
        Ok(repo) => repo,
        Err(err) if err.code() == git2::ErrorCode::NotFound => return Ok(()),
        Err(err) => return Err(io::Error::other(err.message().to_string())),
    };
    let dest = repo.path().join("info").join("exclude");
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let existing = fs::read_to_string(&dest).unwrap_or_default();
    let body = splice_block(&existing, &exclude_block(on));
    let tmp = dest.with_extension("exclude.tmp");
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
    fn tracking_defaults_off_and_flips_without_touching_gitignore() {
        let tmp = tempfile::tempdir().expect("temp");
        let repo = git2::Repository::init(tmp.path()).expect("init");
        assert!(!enabled(tmp.path()));
        assert!(!admits(Some(tmp.path()), ".git-mgr/data/icon.svg"));
        assert!(admits(Some(tmp.path()), "README.md"));
        fs::write(tmp.path().join(".gitignore"), "notes.log\n").expect("ignore");
        let on = flip(tmp.path()).expect("on");
        assert!(on);
        assert!(enabled(tmp.path()));
        assert!(admits(Some(tmp.path()), ".git-mgr/data/icon.svg"));
        assert!(admits(Some(tmp.path()), ".git-mgr/keep/a.txt"));
        assert!(admits(Some(tmp.path()), ".git-mgr/resource/maps/a.png"));
        assert!(admits(
            Some(tmp.path()),
            &format!(".git-mgr/{}", mgr::GIT_MGR_README)
        ));
        assert!(!admits(Some(tmp.path()), ".git-mgr/github/about.json"));
        assert!(!admits(Some(tmp.path()), ".git-mgr/library.json"));
        assert!(!admits(Some(tmp.path()), ".git-mgr/junk/x.txt"));
        let exclude = fs::read_to_string(repo.path().join("info/exclude")).expect("exclude");
        assert!(exclude.contains(".git-mgr/*\n"));
        assert!(exclude.contains("!.git-mgr/data/\n"));
        assert!(exclude.contains("!.git-mgr/keep/\n"));
        assert!(exclude.contains("!.git-mgr/resource/\n"));
        assert!(exclude.contains("!.git-mgr/README.md\n"));
        assert_eq!(
            fs::read_to_string(tmp.path().join(".gitignore")).expect("ignore"),
            "notes.log\n"
        );
        fs::write(
            repo.path().join("info/exclude"),
            format!("secret.env\n{exclude}"),
        )
        .expect("user line");
        assert!(!flip(tmp.path()).expect("off"));
        let exclude = fs::read_to_string(repo.path().join("info/exclude")).expect("exclude");
        assert!(exclude.starts_with("secret.env\n"));
        assert!(exclude.contains(".git-mgr/\n"));
        assert!(!exclude.contains("!.git-mgr/data/\n"));
        assert_eq!(
            fs::read_to_string(tmp.path().join(".gitignore")).expect("ignore"),
            "notes.log\n"
        );
        let dim_off = tracking_menu_markup(false);
        assert!(dim_off.contains("<span alpha=\"50%\">on</span>"));
        assert!(dim_off.contains("<span alpha=\"50%\">|</span>"));
        assert!(dim_off.contains("> off"));
        assert!(!dim_off.contains("<span alpha=\"50%\">off</span>"));
        let dim_on = tracking_menu_markup(true);
        assert!(dim_on.contains("<span alpha=\"50%\">off</span>"));
        assert!(dim_on.contains("<span alpha=\"50%\">|</span>"));
        assert!(dim_on.contains(": on <"));
        assert!(!dim_on.contains("<span alpha=\"50%\">on</span>"));
    }
}
