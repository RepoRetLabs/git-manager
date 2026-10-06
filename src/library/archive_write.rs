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

/// What to do after the editor save that runs before the dirty check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveCloseStart {
    /// The save failed. Do not pack.
    Stop,
    /// Close would pack uncommitted work. Ask first.
    Warn,
    /// Pack now.
    Pack,
}

/// Save first. An unsaved edit on a clean tree is uncommitted after that save.
#[must_use]
pub fn archive_close_after_editor_save(
    save_ok: bool,
    close_after: bool,
    git_dirty_before: bool,
    editor_differed: bool,
) -> ArchiveCloseStart {
    if !save_ok {
        return ArchiveCloseStart::Stop;
    }
    let uncommitted = git_dirty_before || editor_differed;
    if close_after && archive_close_needs_dirty_warning(uncommitted) {
        ArchiveCloseStart::Warn
    } else {
        ArchiveCloseStart::Pack
    }
}

/// What to do with a verified zip when Archive & Close finishes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerifiedClose {
    /// Keep the zip. Leave the worktree in place.
    KeepOpen,
    /// The target is the open worktree. Unload, then trash.
    UnloadThenTrash,
    /// The target is some other folder. Trash it.
    TrashOnly,
}

/// A dirty editor after the pack keeps the zip and skips unload and trash.
#[must_use]
pub fn verified_close(closing_open: bool, editor_dirty: bool) -> VerifiedClose {
    if closing_open && editor_dirty {
        VerifiedClose::KeepOpen
    } else if closing_open {
        VerifiedClose::UnloadThenTrash
    } else {
        VerifiedClose::TrashOnly
    }
}

/// Shown when a save or commit is refused because Archive & Close is packing.
pub const ARCHIVE_HOLD_NOTICE: &str = "Archiving — save will be available when it finishes";

/// `Some` when the editor is frozen for an archive in progress.
#[must_use]
pub fn archive_hold_notice(frozen: bool) -> Option<&'static str> {
    frozen.then_some(ARCHIVE_HOLD_NOTICE)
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
        assert_eq!(
            archive_close_after_editor_save(true, true, false, true),
            ArchiveCloseStart::Warn
        );
        assert_eq!(
            archive_close_after_editor_save(true, true, false, false),
            ArchiveCloseStart::Pack
        );
        assert_eq!(
            archive_close_after_editor_save(true, false, false, true),
            ArchiveCloseStart::Pack
        );
        assert_eq!(
            archive_close_after_editor_save(false, true, false, true),
            ArchiveCloseStart::Stop
        );
    }

    #[test]
    fn dirty_after_pack_keeps_the_zip_and_skips_unload_and_trash() {
        assert_eq!(verified_close(true, true), VerifiedClose::KeepOpen);
        assert_eq!(verified_close(true, false), VerifiedClose::UnloadThenTrash);
        assert_eq!(verified_close(false, true), VerifiedClose::TrashOnly);
        assert!(archive_close_trashes(true));
    }

    #[test]
    fn archive_hold_notice_is_only_while_frozen() {
        assert_eq!(archive_hold_notice(true), Some(ARCHIVE_HOLD_NOTICE));
        assert!(archive_hold_notice(false).is_none());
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
