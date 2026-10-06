//! Visible `{projects}/archives/` folder for local repository zips.
//!
//! The directory name is `archives`, not a hidden folder. It is created on
//! first archive. A projects-folder change lists only that folder's
//! `archives/`. Zips left under a previous projects folder stay on disk.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Child of the projects folder. Not hidden.
pub const ARCHIVES_DIR_NAME: &str = "archives";

/// `{projects}/archives`.
#[must_use]
pub fn archives_dir(projects: &Path) -> PathBuf {
    projects.join(ARCHIVES_DIR_NAME)
}

/// True when `name` is the projects-folder archives directory.
#[must_use]
pub fn is_archives_dir_name(name: &str) -> bool {
    name == ARCHIVES_DIR_NAME
}

/// Create `{projects}/archives` if it is missing. The name stays visible.
pub fn ensure_archives_dir(projects: &Path) -> io::Result<PathBuf> {
    let dir = archives_dir(projects);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// `*.zip` files directly inside `{projects}/archives`, sorted by name.
#[must_use]
pub fn list_archive_zips(projects: &Path) -> Vec<PathBuf> {
    let dir = archives_dir(projects);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut zips = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let zip = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"));
        if zip {
            zips.push(path);
        }
    }
    zips.sort();
    zips
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archives_dir_is_visible_and_created() {
        let tmp = tempfile::tempdir().expect("temp");
        let created = ensure_archives_dir(tmp.path()).expect("create");
        assert_eq!(
            created.file_name().and_then(|name| name.to_str()),
            Some(ARCHIVES_DIR_NAME)
        );
        assert!(!ARCHIVES_DIR_NAME.starts_with('.'));
        assert!(created.is_dir());
        let again = ensure_archives_dir(tmp.path()).expect("again");
        assert_eq!(again, created);
    }

    #[test]
    fn library_scan_skips_the_archives_directory() {
        let tmp = tempfile::tempdir().expect("temp");
        let repo = tmp.path().join("demo");
        std::fs::create_dir(&repo).expect("repo");
        git2::Repository::init(&repo).expect("init demo");
        let archives = ensure_archives_dir(tmp.path()).expect("archives");
        git2::Repository::init(&archives).expect("init archives");
        let listed = crate::library::list_worktrees_ordered(tmp.path(), 1, &[]);
        assert!(listed.paths.iter().any(|path| path.ends_with("demo")));
        assert!(
            listed
                .paths
                .iter()
                .all(|path| path.file_name().and_then(|name| name.to_str())
                    != Some(ARCHIVES_DIR_NAME))
        );
        let folders = crate::library::list_plain_dirs_under(tmp.path());
        assert!(
            folders
                .paths
                .iter()
                .all(|path| path.file_name().and_then(|name| name.to_str())
                    != Some(ARCHIVES_DIR_NAME))
        );
    }
}
