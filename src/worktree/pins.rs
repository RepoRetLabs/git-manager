//! Worklist pins for one worktree. `{workdir}/.git-mgr/worklist/pins.json`.
//!
//! Paths are worktree-relative and stay in the order they were pinned.
//! A commit does not read or clear this file. Not a user jailed write.

use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use crate::worktree::mgr;

pub const PINS_VERSION: u64 = 1;
const PINS_MAX_BYTES: u64 = 256 * 1024;
const PINS_MAX_PATHS: usize = 1024;

/// `{workdir}/.git-mgr/worklist/pins.json`. Does not create the directory.
#[must_use]
pub fn pins_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join("worklist").join("pins.json")
}

/// A worktree-relative file path. Refuses absolute, `..`, `.git`, and `.git-mgr`.
#[must_use]
pub fn pin_rel_ok(rel: &str) -> bool {
    if rel.is_empty() || rel.contains('\0') || rel.contains('\\') {
        return false;
    }
    let path = Path::new(rel);
    if path.is_absolute() {
        return false;
    }
    let mut saw_name = false;
    for component in path.components() {
        match component {
            Component::Normal(name) => {
                let Some(name) = name.to_str() else {
                    return false;
                };
                if name == ".git" || name == mgr::GIT_MGR_DIR {
                    return false;
                }
                saw_name = true;
            }
            Component::CurDir => {}
            Component::ParentDir | Component::Prefix(_) | Component::RootDir => return false,
        }
    }
    saw_name
}

/// Load pin order. Missing, oversized, or unknown files are empty.
#[must_use]
pub fn load_pins(workdir: &Path) -> Vec<String> {
    let path = pins_path(workdir);
    let Ok(meta) = fs::metadata(&path) else {
        return Vec::new();
    };
    if !meta.is_file() || meta.len() > PINS_MAX_BYTES {
        return Vec::new();
    }
    let Ok(text) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    parse_pins(&text).unwrap_or_default()
}

/// Pins whose worktree file is present. Order matches `pins`. Missing paths stay stored.
#[must_use]
pub fn visible_pins(workdir: &Path, pins: &[String]) -> Vec<String> {
    pins.iter()
        .filter(|rel| pin_file_present(workdir, rel))
        .cloned()
        .collect()
}

/// Worktree-root file pinned when Preferences → Pin root README.md is on.
pub const ROOT_README: &str = "README.md";

/// Pin `README.md` at the worktree root when that file exists and is not pinned yet.
pub fn ensure_root_readme_pin(workdir: &Path) -> bool {
    if !pin_file_present(workdir, ROOT_README) {
        return false;
    }
    let mut pins = load_pins(workdir);
    if pins.iter().any(|path| path == ROOT_README) {
        return false;
    }
    if !pin_path(&mut pins, ROOT_README) {
        return false;
    }
    store_pins(workdir, &pins).is_ok()
}

/// Append `rel` when it is new. An existing pin stays where it is.
/// Returns false when `rel` is not a worktree-relative file path.
#[must_use]
pub fn pin_path(pins: &mut Vec<String>, rel: &str) -> bool {
    if !pin_rel_ok(rel) {
        return false;
    }
    if !pins.iter().any(|path| path == rel) {
        pins.push(rel.to_string());
    }
    true
}

/// Remove one pin. Other pins keep their order.
pub fn unpin_path(pins: &mut Vec<String>, rel: &str) {
    pins.retain(|path| path != rel);
}

/// Pin when absent, unpin when present.
#[must_use]
pub fn toggle_pin(pins: &mut Vec<String>, rel: &str) -> bool {
    if pins.iter().any(|path| path == rel) {
        unpin_path(pins, rel);
        return true;
    }
    pin_path(pins, rel)
}

/// Write pin order (create dirs; atomic rename). Empty `paths` still writes.
pub fn store_pins(workdir: &Path, pins: &[String]) -> io::Result<()> {
    crate::git::with_worktree_operation_io(workdir, "save worklist pins", || {
        if pins.iter().any(|rel| !pin_rel_ok(rel)) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "pin path is outside the worktree",
            ));
        }
        let dest = pins_path(workdir);
        let Some(parent) = dest.parent() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid pins path",
            ));
        };
        fs::create_dir_all(parent)?;
        let body = pins_body(pins);
        let tmp = dest.with_extension("json.tmp");
        {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(body.as_bytes())?;
            file.sync_all()?;
        }
        fs::rename(&tmp, &dest)
    })
}

fn pin_file_present(workdir: &Path, rel: &str) -> bool {
    if !pin_rel_ok(rel) {
        return false;
    }
    let Ok(abs) = crate::workdir::jail_abs(workdir, Path::new(rel)) else {
        return false;
    };
    fs::metadata(&abs).is_ok_and(|meta| meta.is_file())
}

fn pins_body(pins: &[String]) -> String {
    let mut body = format!("{{\n  \"version\": {PINS_VERSION},\n  \"paths\": [");
    for (index, rel) in pins.iter().enumerate() {
        if index > 0 {
            body.push(',');
        }
        body.push_str("\n    ");
        body.push_str(&serde_json::to_string(rel).unwrap_or_else(|_| "\"\"".to_string()));
    }
    if !pins.is_empty() {
        body.push('\n');
        body.push_str("  ");
    }
    body.push_str("]\n}\n");
    body
}

fn parse_pins(text: &str) -> Option<Vec<String>> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let map = value.as_object()?;
    if map.get("version")?.as_u64()? != PINS_VERSION {
        return None;
    }
    let paths = map.get("paths")?.as_array()?;
    if paths.len() > PINS_MAX_PATHS {
        return None;
    }
    let mut pins = Vec::with_capacity(paths.len());
    for path in paths {
        let rel = path.as_str()?.trim();
        if !pin_rel_ok(rel) || pins.iter().any(|have| have == rel) {
            continue;
        }
        pins.push(rel.to_string());
    }
    Some(pins)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_rel_refuses_escape_and_app_dirs() {
        assert!(pin_rel_ok("src/main.rs"));
        assert!(pin_rel_ok("README.md"));
        assert!(!pin_rel_ok(""));
        assert!(!pin_rel_ok("../outside"));
        assert!(!pin_rel_ok("/etc/passwd"));
        assert!(!pin_rel_ok(".git/config"));
        assert!(!pin_rel_ok(".git-mgr/worklist/pins.json"));
        assert!(!pin_rel_ok("src/.git-mgr/x"));
        assert!(!pin_rel_ok("a\\b"));
    }

    #[test]
    fn pin_order_appends_and_unpin_keeps_the_rest() {
        let mut pins = Vec::new();
        assert!(pin_path(&mut pins, "a.rs"));
        assert!(pin_path(&mut pins, "b.rs"));
        assert!(pin_path(&mut pins, "a.rs"));
        assert!(!pin_path(&mut pins, "../nope"));
        assert_eq!(pins, vec!["a.rs".to_string(), "b.rs".to_string()]);
        assert!(toggle_pin(&mut pins, "c.rs"));
        assert_eq!(
            pins,
            vec!["a.rs".to_string(), "b.rs".to_string(), "c.rs".to_string()]
        );
        unpin_path(&mut pins, "b.rs");
        assert_eq!(pins, vec!["a.rs".to_string(), "c.rs".to_string()]);
        assert!(toggle_pin(&mut pins, "a.rs"));
        assert_eq!(pins, vec!["c.rs".to_string()]);
        pins.clear();
        assert!(pins.is_empty());
    }

    #[test]
    fn root_readme_pin_appends_when_the_file_exists() {
        let tmp = tempfile::tempdir().expect("temp");
        let workdir = tmp.path();
        assert!(!ensure_root_readme_pin(workdir));
        fs::write(workdir.join(ROOT_README), "# hi\n").expect("readme");
        assert!(ensure_root_readme_pin(workdir));
        assert_eq!(load_pins(workdir), vec![ROOT_README.to_string()]);
        assert!(!ensure_root_readme_pin(workdir));
        assert_eq!(load_pins(workdir), vec![ROOT_README.to_string()]);
    }

    #[test]
    fn pins_round_trip_without_a_commit() {
        let tmp = tempfile::tempdir().expect("temp");
        let workdir = tmp.path();
        fs::write(workdir.join("old.rs"), "old").expect("old");
        fs::write(workdir.join("new.rs"), "new").expect("new");
        assert!(load_pins(workdir).is_empty());
        let pins = vec!["old.rs".to_string(), "new.rs".to_string()];
        store_pins(workdir, &pins).expect("store");
        assert_eq!(load_pins(workdir), pins);
        assert_eq!(visible_pins(workdir, &pins), pins);
        fs::remove_file(workdir.join("old.rs")).expect("remove");
        assert_eq!(
            visible_pins(workdir, &load_pins(workdir)),
            vec!["new.rs".to_string()]
        );
        assert_eq!(load_pins(workdir), pins);
        store_pins(workdir, &[]).expect("clear");
        assert!(load_pins(workdir).is_empty());
        let path = pins_path(workdir);
        fs::write(&path, r#"{"version":99,"paths":["old.rs"]}"#).expect("bad");
        assert!(load_pins(workdir).is_empty());
        fs::write(
            &path,
            r#"{"version":1,"paths":["../x","ok.rs","ok.rs",".git/config"]}"#,
        )
        .expect("filter");
        assert_eq!(load_pins(workdir), vec!["ok.rs".to_string()]);
    }
}
