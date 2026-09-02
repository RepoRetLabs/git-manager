//! Recently opened repository paths in GSettings.
//!
//! Absolute local filesystem paths only. Never contents, diffs, or credentials.

use std::path::Path;

use gtk::gio;
use gtk::gio::prelude::*;

pub const KEY_RECENT_REPOSITORIES: &str = "recent-repositories";
pub const RECENT_CAP: usize = 10;
/// How many recent paths the header repository panel lists. The store stays `RECENT_CAP`.
pub const HOME_CAP: usize = 5;

/// Most-recent first. `opened` is stored as the given string if it is an
/// absolute path; relative and empty strings are ignored. Duplicates (path
/// equality) move to the front. Length is capped at `cap` (drop oldest).
#[must_use]
pub fn merge_recent(existing: &[String], opened: &str, cap: usize) -> Vec<String> {
    let mut out = Vec::new();
    if !opened.is_empty() && Path::new(opened).is_absolute() {
        out.push(opened.to_string());
        for path in existing {
            if path != opened {
                out.push(path.clone());
            }
        }
    } else {
        out.extend(existing.iter().cloned());
    }
    out.truncate(cap);
    out
}

#[must_use]
pub fn load(settings: Option<&gio::Settings>) -> Vec<String> {
    let Some(settings) = settings else {
        return Vec::new();
    };
    settings
        .strv(KEY_RECENT_REPOSITORIES)
        .iter()
        .filter(|path| !path.is_empty())
        .map(|path| path.to_string())
        .collect()
}

/// Remember a successfully opened repo. No-op if settings is None.
/// Store the path as UTF-8 (`to_string_lossy`). Prefer canonicalize when it
/// succeeds, else the absolute path as given. Skip if not absolute after that.
pub fn remember(settings: Option<&gio::Settings>, path: &Path) {
    let Some(settings) = settings else {
        return;
    };
    let stored = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if !stored.is_absolute() {
        return;
    }
    let opened = stored.to_string_lossy();
    let merged = merge_recent(&load(Some(settings)), opened.as_ref(), RECENT_CAP);
    let _ = settings.set_strv(KEY_RECENT_REPOSITORIES, merged);
}

/// Most-recent-first paths that still exist as directories, capped at `cap`.
/// Missing or non-directory entries are skipped so the home list does not
/// lead with dead rows. Does not rewrite GSettings.
#[must_use]
pub fn visible_home_paths(stored: &[String], cap: usize) -> Vec<String> {
    stored
        .iter()
        .filter(|path| Path::new(path.as_str()).is_dir())
        .take(cap)
        .cloned()
        .collect()
}

/// Last path component for a home/list title. Falls back to [`display_path`].
#[must_use]
pub fn basename_label(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| display_path(path))
}

/// For HeaderBar/menu: replace `$HOME` prefix with `~` when possible.
#[must_use]
pub fn display_path(path: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME").filter(|home| !home.is_empty()) {
        if let Ok(rest) = path.strip_prefix(&home) {
            let rest = rest.to_string_lossy();
            if rest.is_empty() {
                return "~".into();
            }
            return format!("~/{rest}");
        }
    }
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    #[test]
    fn merge_recent_most_recent_first() {
        let existing = ["/old".to_string(), "/older".to_string()];
        assert_eq!(
            merge_recent(&existing, "/new", RECENT_CAP),
            vec!["/new", "/old", "/older"]
        );
    }

    #[test]
    fn merge_recent_duplicate_moves_to_front() {
        let existing = [
            "/a".to_string(),
            "/b".to_string(),
            "/c".to_string(),
            "/b".to_string(),
        ];
        assert_eq!(
            merge_recent(&existing, "/b", RECENT_CAP),
            vec!["/b", "/a", "/c"]
        );
    }

    #[test]
    fn merge_recent_cap_10_drops_oldest() {
        let existing: Vec<String> = (0..10).map(|i| format!("/repo-{i}")).collect();
        let merged = merge_recent(&existing, "/repo-new", RECENT_CAP);
        assert_eq!(merged.len(), 10);
        assert_eq!(merged[0], "/repo-new");
        assert_eq!(&merged[1..], &existing[..9]);
        assert!(!merged.iter().any(|path| path == "/repo-9"));
    }

    #[test]
    fn merge_recent_ignores_empty_and_relative() {
        let existing = vec!["/abs".to_string()];
        assert_eq!(merge_recent(&existing, "", RECENT_CAP), existing);
        assert_eq!(merge_recent(&existing, "rel", RECENT_CAP), existing);
        assert_eq!(merge_recent(&existing, "foo/bar", RECENT_CAP), existing);
        assert_eq!(merge_recent(&existing, "./repo", RECENT_CAP), existing);
        assert_eq!(merge_recent(&[], ".", RECENT_CAP), Vec::<String>::new());
    }

    #[test]
    fn display_path_prefixes_tilde_for_home_relative() {
        let Some(home) = std::env::var_os("HOME") else {
            return;
        };
        let home = PathBuf::from(home);
        if !home.is_absolute() {
            return;
        }
        let nested = home.join("code").join("git-manager");
        assert_eq!(display_path(&nested), "~/code/git-manager");
        assert_eq!(display_path(&home), "~");
    }

    #[test]
    fn display_path_leaves_non_home_absolute_unchanged() {
        let path = Path::new("/opt/git-manager-recents-fixture/repo");
        if std::env::var_os("HOME")
            .as_deref()
            .is_some_and(|home| !home.is_empty() && path.starts_with(home))
        {
            return;
        }
        assert_eq!(display_path(path), "/opt/git-manager-recents-fixture/repo");
    }

    #[test]
    fn home_slice_is_five_most_recent() {
        let existing: Vec<String> = (0..10).map(|i| format!("/repo-{i}")).collect();
        let merged = merge_recent(&existing, "/repo-new", RECENT_CAP);
        let home: Vec<_> = merged.into_iter().take(HOME_CAP).collect();
        assert_eq!(
            home,
            vec!["/repo-new", "/repo-0", "/repo-1", "/repo-2", "/repo-3"]
        );
    }

    #[test]
    fn basename_label_uses_last_component() {
        assert_eq!(
            basename_label(Path::new("/home/me/code/git-manager")),
            "git-manager"
        );
        assert_eq!(basename_label(Path::new("/")), display_path(Path::new("/")));
    }

    #[test]
    fn visible_home_paths_skips_missing_and_caps() {
        let tmp = std::env::temp_dir().join(format!(
            "git-manager-home-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&tmp).expect("temp home fixture");
        let a = tmp.join("a");
        let b = tmp.join("b");
        let c = tmp.join("c");
        std::fs::create_dir_all(&a).expect("a");
        std::fs::create_dir_all(&b).expect("b");
        std::fs::create_dir_all(&c).expect("c");
        let missing = tmp.join("missing-not-created");
        let stored = vec![
            a.to_string_lossy().into_owned(),
            missing.to_string_lossy().into_owned(),
            b.to_string_lossy().into_owned(),
            c.to_string_lossy().into_owned(),
        ];
        let home = visible_home_paths(&stored, 2);
        assert_eq!(
            home,
            vec![
                a.to_string_lossy().into_owned(),
                b.to_string_lossy().into_owned()
            ]
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
