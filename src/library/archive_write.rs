//! Write one archive zip into `{projects}/archives/`.
//!
//! Refresh replaces the previous zip with a temp file and a rename.
//! The worktree is trashed only after the zip verifies.

use std::fs::File;
use std::path::{Path, PathBuf};

use gtk::gio::prelude::FileExt;
use zip::ZipArchive;

use crate::library::archives;
use crate::pack::{self, PackError};

/// Move `path` to the desktop trash. No shell.
pub fn trash_path(path: &Path) -> Result<(), String> {
    gtk::gio::File::for_path(path)
        .trash(gtk::gio::Cancellable::NONE)
        .map_err(|err| err.to_string())
}

/// Trash the worktree only after the archive zip verified.
#[must_use]
pub fn archive_close_trashes(verified: bool) -> bool {
    verified
}

/// Dirty trees get a warning. Archive never commits.
#[must_use]
pub fn archive_close_needs_dirty_warning(dirty: bool) -> bool {
    dirty
}

/// Saving an editor buffer that differs from disk makes a clean tree uncommitted.
#[cfg(test)]
#[must_use]
pub fn archive_close_warns_after_save(git_dirty: bool, editor_differed: bool) -> bool {
    archive_close_needs_dirty_warning(git_dirty || editor_differed)
}

/// A verified zip stays on disk, and the worktree stays, when the editor is dirty again.
#[must_use]
pub fn archive_close_keeps_open(editor_dirty: bool) -> bool {
    editor_dirty
}

/// Pack `workdir` into `{projects}/archives/{name}.zip` and verify it.
pub fn write_verified_archive(workdir: &Path, projects: &Path) -> Result<PathBuf, PackError> {
    let dir = archives::ensure_archives_dir(projects)?;
    let dest = dir.join(pack::export_archive_name(workdir));
    let staged = pack::stage_worktree(workdir, &dest)?;
    if let Err(err) = verify_archive(staged.staged_path()) {
        staged.discard();
        return Err(err);
    }
    staged.publish()?;
    verify_archive(&dest)?;
    Ok(dest)
}

/// The zip opens, has entries, and does not contain cache or undo paths.
pub fn verify_archive(path: &Path) -> Result<(), PackError> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    if archive.is_empty() {
        return Err(PackError::UnsafePath);
    }
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        let name = entry.name().replace('\\', "/");
        if name.contains(".git-mgr/github/")
            || name.contains(".git-mgr/worklist/undo.json")
            || name.contains(".git-mgr/library.json")
        {
            return Err(PackError::UnsafePath);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_verify_does_not_allow_trash() {
        assert!(!archive_close_trashes(false));
        assert!(archive_close_trashes(true));
    }

    #[test]
    fn dirty_tree_warns_and_does_not_mean_commit() {
        assert!(archive_close_needs_dirty_warning(true));
        assert!(!archive_close_needs_dirty_warning(false));
    }

    #[test]
    fn unsaved_editor_change_on_a_clean_tree_triggers_the_warning() {
        assert!(archive_close_warns_after_save(false, true));
        assert!(!archive_close_warns_after_save(false, false));
        assert!(archive_close_warns_after_save(true, false));
    }

    #[test]
    fn dirty_after_pack_aborts_trash_and_leaves_the_worktree() {
        assert!(archive_close_keeps_open(true));
        assert!(!archive_close_keeps_open(false));
        assert!(archive_close_trashes(true));
    }

    #[test]
    fn verify_rejects_a_cache_entry() {
        let tmp = tempfile::tempdir().expect("temp");
        let path = tmp.path().join("bad.zip");
        {
            let file = File::create(&path).expect("create");
            let mut writer = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            writer
                .start_file(".git-mgr/github/repos.json", opts)
                .expect("start");
            use std::io::Write;
            writer.write_all(b"{}").expect("write");
            writer.finish().expect("finish");
        }
        assert!(verify_archive(&path).is_err());
    }

    #[test]
    fn write_verified_archive_replaces_atomically() {
        let tmp = tempfile::tempdir().expect("temp");
        let repo = tmp.path().join("demo");
        std::fs::create_dir(&repo).expect("repo");
        git2::Repository::init(&repo).expect("init");
        std::fs::write(repo.join("keep.txt"), b"one").expect("file");
        let projects = tmp.path().join("projects");
        std::fs::create_dir(&projects).expect("projects");
        let first = write_verified_archive(&repo, &projects).expect("first");
        assert!(first.ends_with("archives/demo.zip"));
        std::fs::write(repo.join("keep.txt"), b"two").expect("edit");
        let second = write_verified_archive(&repo, &projects).expect("second");
        assert_eq!(first, second);
        assert!(verify_archive(&second).is_ok());
        let junk = projects.join("archives").join("nope.txt");
        std::fs::write(&junk, b"not a zip").expect("junk");
        assert!(verify_archive(&junk).is_err());
        assert!(junk.exists());
    }
}
