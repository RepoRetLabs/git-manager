//! Temp-clone a repository, write one verified archive, then remove the temp folder.
//!
//! The temp folder is `.clone-archive-{slug}-{nanos}` under the projects folder.
//! It is not a library row and it is not a Restore match. The zip is written
//! only through [`archive_write::write_verified_archive_named`].

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::library::archive_write;
use crate::pack::PackError;

/// Shown for an uncloned row that has no local slug or remote match.
#[must_use]
pub fn clone_archive_shown(uncloned: bool, local_match: bool) -> bool {
    uncloned && !local_match
}

/// A pack or restore already holds the window. Clone no longer refuses here:
/// catalog clone and Clone & Archive share the window queue.
#[cfg(test)]
#[must_use]
pub fn clone_archive_refused(export_busy: bool, clone_inflight: bool) -> bool {
    export_busy || clone_inflight
}

/// Hidden folder name for one temp clone. `slug` may contain `/`.
#[must_use]
pub fn clone_archive_temp_name(slug: &str, nanos: u128) -> String {
    let mut safe = String::new();
    for ch in slug.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            safe.push(ch);
        } else if !safe.ends_with('-') {
            safe.push('-');
        }
    }
    let safe = safe.trim_matches('-');
    if safe.is_empty() {
        format!(".clone-archive-repo-{nanos}")
    } else {
        format!(".clone-archive-{safe}-{nanos}")
    }
}

/// Monotonic suffix so two clicks do not share a folder.
#[must_use]
pub fn clone_archive_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|dur| dur.as_nanos())
        .unwrap_or(0)
}

/// Zip file name for the repository, not the temp folder.
#[must_use]
pub fn clone_archive_zip_name(repo_name: &str) -> Option<String> {
    let name = format!("{}.zip", repo_name.trim());
    archive_write::archive_zip_name_ok(&name).then_some(name)
}

/// Why the temp clone did not become an archive.
#[derive(Debug)]
pub enum CloneArchiveError {
    Cancelled,
    Pack(PackError),
    CloneRecord(String),
}

impl std::fmt::Display for CloneArchiveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => write!(f, "clone cancelled"),
            Self::Pack(err) => write!(f, "{err}"),
            Self::CloneRecord(err) => write!(f, "Could not record clone source: {err}"),
        }
    }
}

/// Write the verified zip, then remove `temp`. Cancel writes nothing.
///
/// `cancelled` is asked before packing and again just before the zip is
/// published, so a cancel during the archive phase still stops it (G1).
/// `temp` is removed only when its name is a clone-archive folder.
pub fn finish_clone_archive(
    temp: &Path,
    projects: &Path,
    repo_name: &str,
    cancelled: &dyn Fn() -> bool,
) -> Result<PathBuf, CloneArchiveError> {
    let result = if cancelled() {
        Err(CloneArchiveError::Cancelled)
    } else {
        match clone_archive_zip_name(repo_name) {
            Some(file_name) => match archive_write::write_verified_archive_named_unless(
                temp, projects, &file_name, cancelled,
            ) {
                Ok(Some(path)) => Ok(path),
                Ok(None) => Err(CloneArchiveError::Cancelled),
                Err(err) => Err(CloneArchiveError::Pack(err)),
            },
            None => Err(CloneArchiveError::Pack(PackError::UnsafePath)),
        }
    };
    wipe_clone_temp(temp);
    result
}

pub fn finish_linked_clone_archive(
    temp: &Path,
    projects: &Path,
    repo_name: &str,
    source: &crate::github::GithubRepoRef,
    cancelled: &dyn Fn() -> bool,
) -> Result<PathBuf, CloneArchiveError> {
    if cancelled() {
        wipe_clone_temp(temp);
        return Err(CloneArchiveError::Cancelled);
    }
    let record = crate::worktree::clone_record::CloneRecord {
        source: source.clone(),
        about: None,
        stars: None,
    };
    if let Err(err) = crate::worktree::clone_record::record_clone(temp, &record) {
        wipe_clone_temp(temp);
        return Err(CloneArchiveError::CloneRecord(err.to_string()));
    }
    finish_clone_archive(temp, projects, repo_name, cancelled)
}

/// Remove a clone-archive temp folder. Other paths are left in place.
pub fn wipe_clone_temp(temp: &Path) {
    let Some(name) = temp.file_name().and_then(|name| name.to_str()) else {
        return;
    };
    if !name.contains(".clone-archive-") {
        return;
    }
    if temp.exists() {
        let _ = fs::remove_dir_all(temp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::ZipArchive;

    fn commit_repo(path: &Path) {
        let repo = git2::Repository::init(path).expect("init");
        let mut config = repo.config().expect("config");
        config.set_str("user.name", "Tester").expect("name");
        config
            .set_str("user.email", "tester@localhost")
            .expect("email");
        fs::write(path.join("keep.txt"), b"yes").expect("file");
        let mut index = repo.index().expect("index");
        index.add_path(Path::new("keep.txt")).expect("add");
        let tree_id = index.write_tree().expect("tree");
        let tree = repo.find_tree(tree_id).expect("tree");
        let sig = repo.signature().expect("sig");
        repo.commit(Some("HEAD"), &sig, &sig, "init", &tree, &[])
            .expect("commit");
    }

    #[test]
    fn uncloned_row_shows_clone_archive_until_a_local_match() {
        assert!(clone_archive_shown(true, false));
        assert!(!clone_archive_shown(true, true));
        assert!(!clone_archive_shown(false, false));
        assert!(!clone_archive_refused(false, false));
        assert!(clone_archive_refused(true, false));
        assert!(clone_archive_refused(false, true));
        assert_eq!(
            clone_archive_temp_name("acme/app", 7),
            ".clone-archive-acme-app-7"
        );
        assert!(crate::library::is_hidden_work_dir(
            ".clone-archive-acme-app-7"
        ));
    }

    #[test]
    fn clone_archive_zip_exists_temp_is_gone_and_manifest_has_no_userinfo() {
        let tmp = tempfile::tempdir().expect("temp");
        let origin = tmp.path().join("origin");
        fs::create_dir(&origin).expect("origin");
        commit_repo(&origin);
        let projects = tmp.path().join("projects");
        fs::create_dir(&projects).expect("projects");
        let temp = projects.join(clone_archive_temp_name("acme/app", 11));
        let url = format!("file://{}", origin.canonicalize().expect("canon").display());
        crate::git::clone_repository(&url, &temp).expect("clone");
        assert!(temp.join(".git").is_dir());
        let zip = finish_clone_archive(&temp, &projects, "app", &|| false).expect("archive");
        assert!(!temp.exists());
        assert!(zip.ends_with("archives/app.zip"));
        archive_write::verify_archive(&zip).expect("verify");
        let manifest = crate::pack::manifest::read_manifest(&zip).expect("manifest");
        assert!(!manifest.remote_url.contains('@'));
        let file = fs::File::open(&zip).expect("open");
        let mut archive = ZipArchive::new(file).expect("zip");
        assert!(!archive.is_empty());
        for index in 0..archive.len() {
            let entry = archive.by_index(index).expect("entry");
            let mode = entry.unix_mode().unwrap_or(0);
            let name = entry.name().expect("entry name");
            assert_ne!(mode & 0o170000, 0o120000, "{name}");
        }

        let again = projects.join(clone_archive_temp_name("acme/app", 12));
        crate::git::clone_repository(&url, &again).expect("second");
        fs::write(again.join("keep.txt"), b"two").expect("edit");
        let replaced = finish_clone_archive(&again, &projects, "app", &|| false).expect("rewrite");
        assert_eq!(replaced, zip);
        assert!(!again.exists());
        archive_write::verify_archive(&replaced).expect("rewritten");
    }

    #[test]
    fn clone_and_archive_preserves_source_guard() {
        let tmp = tempfile::tempdir().expect("temp");
        let origin = tmp.path().join("origin");
        fs::create_dir(&origin).expect("origin");
        commit_repo(&origin);
        let projects = tmp.path().join("projects");
        fs::create_dir(&projects).expect("projects");
        let temp = projects.join(clone_archive_temp_name("acme/app", 11));
        let url = format!("file://{}", origin.canonicalize().expect("canon").display());
        crate::git::clone_repository(&url, &temp).expect("clone");
        let source = crate::github::GithubRepoRef {
            owner: "acme".into(),
            name: "app".into(),
        };
        let zip = finish_linked_clone_archive(&temp, &projects, "app", &source, &|| false)
            .expect("archive");
        let (restored, _) =
            crate::library::restore::restore_into_projects(&zip, &projects, "restored")
                .expect("restore");
        let state =
            crate::worktree::clone_record::read_clone_state_checked(&restored).expect("read state");
        assert!(state.is_some(), "clone source lost during archive");
        let state = state.expect("asserted state");
        assert_eq!(state.record.source, source);
        assert!(state.linked);
        assert!(
            crate::worktree::push_guard::committed_clone_source(&restored)
                .expect("guard")
                .is_some()
        );
    }

    #[test]
    fn failed_pack_leaves_no_temp_and_no_partial_zip() {
        let tmp = tempfile::tempdir().expect("temp");
        let projects = tmp.path();
        let archives = projects.join("archives");
        fs::create_dir(&archives).expect("archives");
        let kept = archives.join("app.zip");
        fs::write(&kept, b"keep-me").expect("prior");
        let temp = projects.join(clone_archive_temp_name("acme/app", 3));
        fs::create_dir(&temp).expect("temp");
        fs::write(temp.join("note.txt"), b"x").expect("note");
        assert!(finish_clone_archive(&temp, projects, "app", &|| false).is_err());
        assert!(!temp.exists());
        assert_eq!(fs::read(&kept).expect("kept"), b"keep-me");
        let extras: Vec<_> = fs::read_dir(&archives)
            .expect("list")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name != "app.zip")
            .collect();
        assert!(extras.is_empty());
    }

    #[test]
    fn cancel_wipes_the_temp_and_does_not_publish() {
        let tmp = tempfile::tempdir().expect("temp");
        let projects = tmp.path();
        let origin = projects.join("origin");
        fs::create_dir(&origin).expect("origin");
        commit_repo(&origin);
        let temp = projects.join(clone_archive_temp_name("acme/app", 4));
        let url = format!("file://{}", origin.canonicalize().expect("canon").display());
        crate::git::clone_repository(&url, &temp).expect("clone");
        assert!(matches!(
            finish_clone_archive(&temp, projects, "app", &|| true),
            Err(CloneArchiveError::Cancelled)
        ));
        assert!(!temp.exists());
        assert!(!projects.join("archives").join("app.zip").exists());
    }

    #[test]
    fn cancel_during_archive_phase_publishes_nothing() {
        let tmp = tempfile::tempdir().expect("temp");
        let projects = tmp.path();
        let origin = projects.join("origin");
        fs::create_dir(&origin).expect("origin");
        commit_repo(&origin);
        let archives = projects.join("archives");
        fs::create_dir(&archives).expect("archives");
        let kept = archives.join("app.zip");
        fs::write(&kept, b"keep-me").expect("prior");
        let temp = projects.join(clone_archive_temp_name("acme/app", 6));
        let url = format!("file://{}", origin.canonicalize().expect("canon").display());
        crate::git::clone_repository(&url, &temp).expect("clone");
        // Not cancelled when the zip phase starts; Cancel lands while it packs.
        let asked = std::cell::Cell::new(0);
        let cancelled = || {
            asked.set(asked.get() + 1);
            asked.get() > 1
        };
        assert!(matches!(
            finish_clone_archive(&temp, projects, "app", &cancelled),
            Err(CloneArchiveError::Cancelled)
        ));
        assert_eq!(asked.get(), 2, "asked again before publishing");
        assert!(!temp.exists(), "temp clone removed");
        assert_eq!(
            fs::read(&kept).expect("kept"),
            b"keep-me",
            "old zip untouched"
        );
        let names: Vec<_> = fs::read_dir(&archives)
            .expect("list")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["app.zip"], "no staged zip left behind");
    }

    #[test]
    fn library_scan_skips_the_temp_clone() {
        let tmp = tempfile::tempdir().expect("temp");
        let projects = tmp.path();
        let temp = projects.join(clone_archive_temp_name("acme/app", 5));
        fs::create_dir(&temp).expect("temp");
        commit_repo(&temp);
        let listed = crate::library::list_worktrees_under(projects, 1);
        assert!(listed.paths.is_empty());
        let identity = crate::library::restore::ArchiveIdentity {
            folder_name: String::new(),
            slug: String::new(),
            remote_url: "configured-remote".to_string(),
        };
        let repo = git2::Repository::open(&temp).expect("open");
        repo.remote("origin", "configured-remote").expect("remote");
        drop(repo);
        assert!(crate::library::restore::matching_worktree(projects, &identity, None).is_none());
        let real = projects.join("app");
        fs::create_dir(&real).expect("real");
        let repo = git2::Repository::init(&real).expect("init");
        repo.remote("origin", "configured-remote").expect("remote");
        drop(repo);
        assert!(crate::library::restore::matching_worktree(projects, &identity, None).is_some());
        assert!(!clone_archive_shown(true, true));
    }

    #[test]
    fn clone_archive_ui_uses_the_archive_writer_and_full_clone() {
        let home = include_str!("../app/window/github_home.rs");
        let start = home.find("fn confirm_clone_archive").expect("confirm");
        let end = home[start..]
            .find("fn finish_github_clone_ok")
            .expect("after")
            + start;
        let body = &home[start..end];
        assert!(body.contains("clone_repository_with_progress"));
        assert!(body.contains("finish_linked_clone_archive"));
        assert!(body.contains("Clone & Archive"));
        assert!(!body.contains("depth"));
        assert!(!body.contains("remote_delete"));
        let writer = include_str!("clone_archive.rs");
        assert!(writer.contains("write_verified_archive_named"));
    }
}
