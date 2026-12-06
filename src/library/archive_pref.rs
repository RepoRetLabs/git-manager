//! Per-repository automatic archive updates.
//! `{workdir}/.git-mgr/archive-auto.json`.
//!
//! Absent means follow Preferences. Not packed and not fingerprinted.
//! Never a token. Not a user jailed write.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::worktree::mgr;

/// Document version. Unknown versions load as absent.
pub const ARCHIVE_PREF_VERSION: u64 = 1;

/// File name under `{workdir}/.git-mgr/`.
pub const ARCHIVE_PREF_REL: &str = "archive-auto.json";

const ARCHIVE_PREF_MAX_BYTES: u64 = 4 * 1024;

/// `{workdir}/.git-mgr/archive-auto.json`. Does not create the directory.
#[must_use]
pub fn archive_pref_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join(ARCHIVE_PREF_REL)
}

/// Stored override. Missing, oversized, unknown, or bad files are absent.
#[must_use]
pub fn load_auto_update(workdir: &Path) -> Option<bool> {
    let path = archive_pref_path(workdir);
    let meta = fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > ARCHIVE_PREF_MAX_BYTES {
        return None;
    }
    let text = fs::read_to_string(&path).ok()?;
    parse_auto_update(&text)
}

/// Write `value`, or remove the file when `value` is absent.
///
/// A missing file is already absent. Creates `.git-mgr/` for a write.
pub fn store_auto_update(workdir: &Path, value: Option<bool>) -> io::Result<()> {
    crate::git::with_worktree_operation_io(workdir, "store archive preference", || {
        store_auto_update_locked(workdir, value)
    })
}

fn store_auto_update_locked(workdir: &Path, value: Option<bool>) -> io::Result<()> {
    let dest = archive_pref_path(workdir);
    let Some(value) = value else {
        return remove_pref(&dest);
    };
    let Some(parent) = dest.parent() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid archive preference path",
        ));
    };
    fs::create_dir_all(parent)?;
    let body =
        format!("{{\n  \"version\": {ARCHIVE_PREF_VERSION},\n  \"auto_update\": {value}\n}}\n");
    let tmp = dest.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(body.as_bytes())?;
        file.sync_all()?;
    }
    fs::rename(&tmp, &dest)
}

/// The repository value wins. Absent follows `default_on`.
#[must_use]
pub fn auto_update_effective(repo: Option<bool>, default_on: bool) -> bool {
    repo.unwrap_or(default_on)
}

/// `None` when the repository matches Preferences again.
#[must_use]
pub fn override_after_toggle(new: bool, default_on: bool) -> Option<bool> {
    if new == default_on {
        None
    } else {
        Some(new)
    }
}

fn remove_pref(dest: &Path) -> io::Result<()> {
    match fs::remove_file(dest) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

fn parse_auto_update(text: &str) -> Option<bool> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let map = value.as_object()?;
    if map.get("version")?.as_u64()? != ARCHIVE_PREF_VERSION {
        return None;
    }
    map.get("auto_update")?.as_bool()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_pref_round_trip() {
        let tmp = tempfile::tempdir().expect("temp");
        let work = tmp.path();
        assert!(load_auto_update(work).is_none());
        store_auto_update(work, Some(false)).expect("store");
        let path = archive_pref_path(work);
        assert!(path.is_file());
        assert_eq!(
            path.strip_prefix(work).ok().and_then(|rel| rel.to_str()),
            Some(".git-mgr/archive-auto.json")
        );
        assert_eq!(load_auto_update(work), Some(false));
        store_auto_update(work, None).expect("remove");
        assert!(!path.exists());
        assert!(load_auto_update(work).is_none());

        fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        fs::write(&path, vec![b'x'; 5 * 1024]).expect("oversize");
        assert!(load_auto_update(work).is_none());
        fs::write(&path, "{").expect("bad");
        assert!(load_auto_update(work).is_none());
        fs::write(&path, r#"{"version":2,"auto_update":true}"#).expect("version");
        assert!(load_auto_update(work).is_none());

        assert!(auto_update_effective(None, true));
        assert!(!auto_update_effective(None, false));
        assert!(auto_update_effective(Some(true), false));
        assert!(!auto_update_effective(Some(false), true));
        assert_eq!(override_after_toggle(true, true), None);
        assert_eq!(override_after_toggle(false, true), Some(false));
        assert_eq!(override_after_toggle(true, false), Some(true));
    }

    #[test]
    fn repair_lock_blocks_store_archive_preference() {
        let tmp = tempfile::tempdir().expect("tmp");
        let work = tmp.path().join("repo");
        fs::create_dir(&work).expect("repo dir");
        git2::Repository::init(&work).expect("repo");
        let path = archive_pref_path(&work);

        let result =
            crate::git::with_repair_lock_for_test(&work, || store_auto_update(&work, Some(true)));
        assert!(result.is_err(), "archive preference changed under repair");
        assert!(!path.exists(), "blocked preference writer created its file");
        store_auto_update(&work, Some(true)).expect("store after release");
        assert_eq!(load_auto_update(&work), Some(true));
    }

    #[test]
    fn archive_pref_is_not_packed() {
        let tmp = tempfile::tempdir().expect("temp");
        let repo_dir = tmp.path().join("notes");
        fs::create_dir(&repo_dir).expect("dir");
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        let repo = git2::Repository::init_opts(&repo_dir, &opts).expect("init");
        {
            let mut config = repo.config().expect("config");
            config.set_str("user.name", "Archive Pref").expect("name");
            config
                .set_str("user.email", "archive@example.test")
                .expect("email");
        }
        fs::write(repo_dir.join("keep.txt"), b"one").expect("file");
        let mut index = repo.index().expect("index");
        index.add_path(Path::new("keep.txt")).expect("add");
        index.write().expect("index write");
        let tree_id = index.write_tree().expect("tree");
        let tree = repo.find_tree(tree_id).expect("tree");
        let sig = git2::Signature::now("Archive Pref", "archive@example.test").expect("sig");
        repo.commit(Some("HEAD"), &sig, &sig, "add keep", &tree, &[])
            .expect("commit");
        let projects = tmp.path().join("projects");
        fs::create_dir(&projects).expect("projects");
        crate::library::archive_write::prepare_archive_zip(&repo_dir, &projects, false)
            .expect("zip");
        assert_eq!(
            crate::pack::manifest::classify(&repo_dir, &projects),
            crate::pack::manifest::ArchiveFreshness::Current
        );
        store_auto_update(&repo_dir, Some(false)).expect("store");
        assert_eq!(
            crate::pack::manifest::classify(&repo_dir, &projects),
            crate::pack::manifest::ArchiveFreshness::Current
        );
        let zip = crate::library::archive_write::archive_zip_for(&repo_dir, &projects);
        let file = fs::File::open(&zip).expect("open zip");
        let mut archive = zip::ZipArchive::new(file).expect("zip");
        for index in 0..archive.len() {
            let name = archive
                .by_index(index)
                .expect("entry")
                .name()
                .expect("entry name")
                .to_string();
            assert!(
                !name.contains("archive-auto.json"),
                "packed archive preference {name}"
            );
        }
    }
}
