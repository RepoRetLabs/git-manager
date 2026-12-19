//! Clean… from the card menu.
//!
//! Ignored untracked files are deleted on disk. `.git` and `.git-mgr` stay.
//! The system trash is not used. GitHub is never contacted.

use std::path::{Component, Path, PathBuf};

use adw::prelude::*;
use gtk::glib;

use super::session::HistoryReload;
use crate::library::delete_copy;
use crate::workdir::format_byte_size;

/// Ignored untracked paths an archive would leave out, and their byte size.
pub(crate) struct IgnoredClean {
    paths: Vec<PathBuf>,
    bytes: u64,
}

/// Result of deleting that set. An escaped path is named and left in place.
pub(crate) struct CleanRemoved {
    freed: u64,
    skipped: Vec<String>,
}

/// Local git2 status, ignored paths included. Not `git clean`.
pub(crate) fn measure_ignored(workdir: &Path) -> Result<IgnoredClean, String> {
    let repo = git2::Repository::open(workdir).map_err(|err| err.to_string())?;
    let mut opts = git2::StatusOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(false)
        .include_ignored(true)
        .recurse_ignored_dirs(false)
        .include_unmodified(false)
        .exclude_submodules(true);
    let statuses = repo
        .statuses(Some(&mut opts))
        .map_err(|err| err.to_string())?;
    let index = repo.index().map_err(|err| err.to_string())?;
    let mut paths = Vec::new();
    for entry in statuses.iter() {
        let Some(path) = entry.path() else {
            continue;
        };
        if !entry.status().contains(git2::Status::IGNORED) || tracked_bits(entry.status()) {
            continue;
        }
        let rel = path.trim_end_matches('/');
        if rel.is_empty() || index.get_path(Path::new(rel), 0).is_some() || kept_root(rel) {
            continue;
        }
        paths.push(PathBuf::from(rel));
    }
    paths.sort();
    paths.dedup();
    let root = workdir
        .canonicalize()
        .unwrap_or_else(|_| workdir.to_path_buf());
    let bytes = paths.iter().map(|path| bytes_of(&root, path)).sum();
    Ok(IgnoredClean { paths, bytes })
}

/// `.git`, `.git-mgr`, and anything under either stay, even when ignored.
fn kept_root(rel: &str) -> bool {
    rel == ".git" || rel.starts_with(".git/") || rel == ".git-mgr" || rel.starts_with(".git-mgr/")
}

fn tracked_bits(status: git2::Status) -> bool {
    status.intersects(
        git2::Status::INDEX_NEW
            | git2::Status::INDEX_MODIFIED
            | git2::Status::INDEX_DELETED
            | git2::Status::INDEX_RENAMED
            | git2::Status::INDEX_TYPECHANGE
            | git2::Status::WT_MODIFIED
            | git2::Status::WT_DELETED
            | git2::Status::WT_RENAMED
            | git2::Status::WT_TYPECHANGE
            | git2::Status::CONFLICTED,
    )
}

/// Delete `paths` on disk. A symlink is unlinked and not followed.
pub(crate) fn delete_ignored(workdir: &Path, paths: &[PathBuf]) -> Result<CleanRemoved, String> {
    let guard = crate::git::WorktreeOperationGuard::acquire(workdir, "clean ignored files")
        .map_err(|err| err.to_string())?;
    let Some(guard) = guard else {
        return Err("Not a repository folder.".to_string());
    };
    let root = workdir
        .canonicalize()
        .unwrap_or_else(|_| workdir.to_path_buf());
    let mut removed = CleanRemoved {
        freed: 0,
        skipped: Vec::new(),
    };
    for path in paths {
        remove_one(&root, path, &mut removed);
    }
    guard
        .verify("worktree may have changed during clean")
        .map_err(|err| err.to_string())?;
    Ok(removed)
}

fn remove_one(root: &Path, rel: &Path, removed: &mut CleanRemoved) {
    if !lexical_inside(rel) {
        removed.skipped.push(rel.display().to_string());
        return;
    }
    let abs = root.join(rel);
    let Ok(meta) = std::fs::symlink_metadata(&abs) else {
        return;
    };
    let kind = meta.file_type();
    if kind.is_symlink() {
        if std::fs::remove_file(&abs).is_ok() {
            removed.freed += meta.len();
        } else {
            removed.skipped.push(rel.display().to_string());
        }
        return;
    }
    if kind.is_dir() {
        if !canonical_inside(root, &abs) {
            removed.skipped.push(rel.display().to_string());
            return;
        }
        remove_children(root, &abs, removed);
        if std::fs::remove_dir(&abs).is_err() && abs.exists() {
            removed.skipped.push(rel.display().to_string());
        }
        return;
    }
    if !canonical_inside(root, &abs) {
        removed.skipped.push(rel.display().to_string());
        return;
    }
    if std::fs::remove_file(&abs).is_ok() {
        removed.freed += meta.len();
    } else {
        removed.skipped.push(rel.display().to_string());
    }
}

fn remove_children(root: &Path, dir: &Path, removed: &mut CleanRemoved) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let abs = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&abs) else {
            continue;
        };
        let kind = meta.file_type();
        if kind.is_symlink() {
            if std::fs::remove_file(&abs).is_ok() {
                removed.freed += meta.len();
            } else {
                removed.skipped.push(display_under(root, &abs));
            }
            continue;
        }
        if kind.is_dir() {
            if !canonical_inside(root, &abs) {
                removed.skipped.push(display_under(root, &abs));
                continue;
            }
            remove_children(root, &abs, removed);
            let _ = std::fs::remove_dir(&abs);
            continue;
        }
        if !canonical_inside(root, &abs) {
            removed.skipped.push(display_under(root, &abs));
            continue;
        }
        if std::fs::remove_file(&abs).is_ok() {
            removed.freed += meta.len();
        } else {
            removed.skipped.push(display_under(root, &abs));
        }
    }
}

fn bytes_of(root: &Path, rel: &Path) -> u64 {
    if !lexical_inside(rel) {
        return 0;
    }
    let abs = root.join(rel);
    let Ok(meta) = std::fs::symlink_metadata(&abs) else {
        return 0;
    };
    let kind = meta.file_type();
    if kind.is_symlink() {
        return meta.len();
    }
    if kind.is_dir() {
        if !canonical_inside(root, &abs) {
            return 0;
        }
        return dir_bytes(root, &abs);
    }
    if canonical_inside(root, &abs) {
        meta.len()
    } else {
        0
    }
}

fn dir_bytes(root: &Path, dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0;
    for entry in entries.flatten() {
        let abs = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&abs) else {
            continue;
        };
        let kind = meta.file_type();
        if kind.is_symlink() {
            total += meta.len();
        } else if kind.is_dir() {
            if canonical_inside(root, &abs) {
                total += dir_bytes(root, &abs);
            }
        } else if canonical_inside(root, &abs) {
            total += meta.len();
        }
    }
    total
}

fn lexical_inside(rel: &Path) -> bool {
    let mut depth = 0i32;
    for component in rel.components() {
        match component {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    depth > 0
}

fn canonical_inside(root: &Path, path: &Path) -> bool {
    let Ok(canon) = path.canonicalize() else {
        return false;
    };
    canon.starts_with(root)
}

fn display_under(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}

fn clean_body(clean: &IgnoredClean) -> String {
    let names = clean
        .paths
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "This deletes {names} ({}). .git and .git-mgr stay.",
        format_byte_size(clean.bytes)
    )
}

fn freed_toast(removed: &CleanRemoved) -> String {
    let size = format_byte_size(removed.freed);
    if removed.skipped.is_empty() {
        format!("Freed {size}.")
    } else {
        format!("Skipped {}. Freed {size}.", removed.skipped.join(", "))
    }
}

/// Same target as Delete. Measure off the UI thread, then confirm.
pub(crate) fn present_clean_repository(reload: &HistoryReload) {
    let Some(path) = super::library_picker::repo_action_target(reload) else {
        return;
    };
    if super::repo_busy::refuse_if_busy(reload, &path) {
        return;
    }
    if delete_copy::delete_blocked_while_archiving(reload.export_busy.get()) {
        reload.post_toast(adw::Toast::new(
            "An archive is still being written. Clean can run when it finishes.",
        ));
        return;
    }
    let measured = path.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(measure_ignored(&measured));
    });
    let rx = std::rc::Rc::new(std::cell::RefCell::new(rx));
    let reload = reload.clone();
    glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
        let received = rx.borrow_mut().try_recv();
        match received {
            Ok(result) => {
                finish_measure(&reload, &path, result);
                glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
        }
    });
}

fn finish_measure(reload: &HistoryReload, path: &Path, result: Result<IgnoredClean, String>) {
    let current = super::library_picker::repo_action_target(reload);
    if current.as_deref() != Some(path) {
        reload.post_toast(adw::Toast::new(
            "The repository changed. Clean was not opened.",
        ));
        return;
    }
    if super::repo_busy::refuse_if_busy(reload, path) {
        return;
    }
    if delete_copy::delete_blocked_while_archiving(reload.export_busy.get()) {
        reload.post_toast(adw::Toast::new(
            "An archive is still being written. Clean can run when it finishes.",
        ));
        return;
    }
    let clean = match result {
        Ok(clean) => clean,
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!(
                "Could not list ignored files: {err}"
            )));
            return;
        }
    };
    if clean.paths.is_empty() {
        reload.post_toast(adw::Toast::new("No ignored files to remove."));
        return;
    }
    present_clean_dialog(reload, path.to_path_buf(), clean);
}

fn present_clean_dialog(reload: &HistoryReload, path: PathBuf, clean: IgnoredClean) {
    let body = clean_body(&clean);
    let paths = clean.paths;
    let dialog = adw::AlertDialog::builder()
        .heading("Clean ignored files?")
        .body(body)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("clean", "Clean");
    super::apply_confirm_keys(&dialog, super::ConfirmDefault::Cancel);
    let reload_for_response = reload.clone();
    dialog.connect_response(None, move |_, response| {
        if response != "clean" {
            return;
        }
        if super::repo_busy::refuse_if_busy(&reload_for_response, &path) {
            return;
        }
        if delete_copy::delete_blocked_while_archiving(reload_for_response.export_busy.get()) {
            reload_for_response.post_toast(adw::Toast::new(
                "An archive is still being written. Clean can run when it finishes.",
            ));
            return;
        }
        let workdir = path.clone();
        let paths = paths.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(delete_ignored(&workdir, &paths));
        });
        let rx = std::rc::Rc::new(std::cell::RefCell::new(rx));
        let reload = reload_for_response.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
            let received = rx.borrow_mut().try_recv();
            match received {
                Ok(result) => {
                    match result {
                        Ok(removed) => {
                            reload.post_toast(adw::Toast::new(&freed_toast(&removed)));
                        }
                        Err(err) => {
                            reload.post_toast(adw::Toast::new(&format!(
                                "Could not clean ignored files: {err}"
                            )));
                        }
                    }
                    glib::ControlFlow::Break
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
            }
        });
    });
    dialog.present(Some(&reload.overlay));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_git_mgr_path(path: &Path) -> bool {
        let text = path.to_string_lossy();
        let text = text.trim_end_matches('/');
        text == ".git-mgr" || text.starts_with(".git-mgr/")
    }

    #[test]
    fn clean_removes_ignored_files_and_keeps_git_mgr() {
        let root_dir = tempfile::tempdir().expect("repo");
        let outside_dir = tempfile::tempdir().expect("outside");
        let root = root_dir.path();
        let repo = git2::Repository::init(root).expect("init");
        let mut config = repo.config().expect("config");
        config.set_str("user.name", "Tester").expect("name");
        config
            .set_str("user.email", "test@example.invalid")
            .expect("email");
        std::fs::write(root.join(".gitignore"), "build/\nkeep-tracked.txt\n").expect("ignore");
        std::fs::write(root.join("keep-tracked.txt"), "tracked\n").expect("tracked");
        let mut index = repo.index().expect("index");
        index.add_path(Path::new("keep-tracked.txt")).expect("add");
        index.write().expect("index");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = repo.signature().expect("signature");
        repo.commit(Some("HEAD"), &sig, &sig, "keep", &tree, &[])
            .expect("commit");
        std::fs::write(root.join("note.txt"), "note\n").expect("note");
        std::fs::create_dir_all(root.join("build")).expect("build");
        std::fs::write(root.join("build/out.o"), b"obj").expect("object");
        std::fs::write(repo.path().join("info/exclude"), ".git-mgr/\n").expect("exclude");
        std::fs::create_dir_all(root.join(".git-mgr/github")).expect("mgr");
        std::fs::write(root.join(".git-mgr/github/cache.json"), b"{}").expect("cache");
        let outside = outside_dir.path().join("secret.txt");
        std::fs::write(&outside, b"keep-me").expect("outside");
        std::os::unix::fs::symlink(&outside, root.join("build/away")).expect("symlink");

        let measured = measure_ignored(root).expect("measure");
        let listed = measured
            .paths
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join(", ");
        assert!(
            !measured.paths.iter().any(|path| is_git_mgr_path(path)),
            "selector still returns .git-mgr before that path is excluded: {listed}"
        );
        delete_ignored(root, &measured.paths).expect("clean");
        assert!(!root.join("build").exists(), "build/ stays");
        assert_eq!(std::fs::read(&outside).expect("outside"), b"keep-me");
        assert_eq!(
            std::fs::read_to_string(root.join("note.txt")).expect("note"),
            "note\n"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("keep-tracked.txt")).expect("tracked"),
            "tracked\n"
        );
        assert!(root.join(".git").is_dir(), ".git stays");
        assert_eq!(
            std::fs::read(root.join(".git-mgr/github/cache.json")).expect("cache"),
            b"{}"
        );
    }
}
