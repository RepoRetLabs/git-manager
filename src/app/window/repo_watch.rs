//! repo watch helpers for the window shell.

use std::cell::{Cell, RefCell};
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

#[cfg(test)]
use std::sync::atomic::Ordering;
#[cfg(test)]
use std::sync::Arc;

use adw::prelude::*;
use gtk::gdk::prelude::ToplevelExt;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::{TextBufferExt, TextViewExt, WidgetExt};

use super::*;
use crate::editor;
use crate::git::{self};
use crate::github::{self, TokenStore};
use crate::pane;
use crate::recents;
use crate::settings;
use crate::workdir;

use super::session::{HistoryReload, OpenedGitDirs};

/// Paths chosen by one repository open. File monitors are created later, on the UI thread.
#[derive(Clone)]
struct WatchPlan {
    git_dir: PathBuf,
    common_dir: PathBuf,
    info_dir: Option<PathBuf>,
    config_path: PathBuf,
}

fn discover_watch_plan(repo_path: &Path) -> Option<WatchPlan> {
    let repo = git::open_repository(repo_path).ok()?;
    let git_dir = repo.path().to_path_buf();
    let common_dir = repo.commondir().to_path_buf();
    let info = common_dir.join("info");
    let info_dir = info.is_dir().then_some(info);
    let config_path = common_dir.join("config");
    Some(WatchPlan {
        git_dir,
        common_dir,
        info_dir,
        config_path,
    })
}

pub(crate) fn start_repo_watch(reload: &HistoryReload, repo_path: &Path) {
    let plan = discover_watch_plan(repo_path);
    install_repo_watch(reload, repo_path, plan.as_ref());
}

fn install_repo_watch(reload: &HistoryReload, repo_path: &Path, plan: Option<&WatchPlan>) {
    reload.monitors.borrow_mut().clear();
    reload.worktree_watches.borrow_mut().clear();
    reload.worktree_watch_capped.set(false);
    reload.excludes_watch.borrow_mut().take();
    reload.excludes_rules_pending.set(false);
    reload.files_pending.borrow_mut().clear();
    if let Some(id) = reload.git_config_debounce.borrow_mut().take() {
        id.remove();
    }
    let Some(plan) = plan else {
        reload.git_dirs.borrow_mut().take();
        reload.git_excludes.borrow_mut().take();
        arm_status_poll(reload);
        return;
    };
    *reload.git_dirs.borrow_mut() = Some(OpenedGitDirs {
        git: plan.git_dir.clone(),
        common: plan.common_dir.clone(),
    });
    let mut holders = Vec::new();
    attach_watch(&plan.git_dir, true, reload, &mut holders);
    for rel in git::GIT_WATCH_RELATIVE {
        let path = plan.git_dir.join(rel);
        let directory = *rel == "refs";
        let kind = if *rel == "index" {
            WatchKind::Index
        } else {
            WatchKind::Local
        };
        attach_watch_kind(&path, directory, reload, &mut holders, kind);
        if directory {
            attach_watch(&path.join("heads"), true, reload, &mut holders);
            attach_watch(&path.join("remotes"), true, reload, &mut holders);
        }
    }
    if let Some(info) = plan.info_dir.as_ref() {
        if !worktree_watch_full(reload, holders.len()) {
            attach_watch_kind(info, true, reload, &mut holders, WatchKind::InfoExclude);
        }
    }
    if !worktree_watch_full(reload, holders.len()) {
        attach_watch_kind(
            &plan.config_path,
            false,
            reload,
            &mut holders,
            WatchKind::GitConfig,
        );
    }
    *reload.monitors.borrow_mut() = holders;
    // Root, plus folders that are already open. Git metadata stays on `monitors`.
    attach_worktree_watch(repo_path, reload);
    attach_global_excludes_watch(repo_path, reload);
    begin_git_excludes_lookup(reload);
    arm_status_poll(reload);
}

/// Parent of each global excludes file. Only that file refreshes ignore rules.
fn attach_global_excludes_watch(repo_path: &Path, reload: &HistoryReload) {
    let Ok(repo) = git::open_repository(repo_path) else {
        return;
    };
    // The worker has not answered yet. Watch libgit2's folder now.
    let slots = excludes_watch_slots(reload);
    let queued = reload.clone();
    let watch = crate::host::linux::common::worktree::excludes_watch::watch_global_excludes(
        &repo,
        None,
        slots,
        move || {
            note_global_excludes_changed(&queued);
        },
    );
    drop(repo);
    *reload.excludes_watch.borrow_mut() = Some(watch);
}

/// A config change can point the global ignore file at another folder.
fn retarget_excludes_watch(reload: &HistoryReload) {
    let Some(repo_path) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let cached = cached_git_excludes_path(reload);
    let Ok(repo) = git::open_repository(&repo_path) else {
        return;
    };
    let slots = excludes_watch_slots(reload);
    let mut slot = reload.excludes_watch.borrow_mut();
    if let Some(watch) = slot.as_mut() {
        watch.retarget(&repo, cached.as_ref(), slots);
        return;
    }
    let queued = reload.clone();
    *slot = Some(
        crate::host::linux::common::worktree::excludes_watch::watch_global_excludes(
            &repo,
            cached.as_ref(),
            slots,
            move || note_global_excludes_changed(&queued),
        ),
    );
}

fn excludes_watch_slots(reload: &HistoryReload) -> usize {
    let stored = reload.monitors.borrow().len();
    let folders = reload.worktree_watches.borrow().len();
    WORKTREE_WATCH_CAP.saturating_sub(stored.saturating_add(folders))
}

/// The excludes watch saw its file. The path stays inside the watch.
fn note_global_excludes_changed(reload: &HistoryReload) {
    reload.excludes_rules_pending.set(true);
    schedule_files_disk_refresh(reload, None);
}

/// Cached git excludes file for this repository and generation.
///
/// Callers read this sealed file. They do not spawn git and they do not
/// receive the path.
pub(crate) fn cached_git_excludes_path(
    reload: &HistoryReload,
) -> Option<crate::worktree::ignore::GlobalIgnoreFile> {
    let opened = reload.opened_repo.borrow().clone()?;
    let gen = reload.git_excludes_gen.get();
    let answer = reload.git_excludes.borrow().clone()?;
    if !crate::worktree::ignore::excludes_answer_current(&opened, gen, &answer) {
        return None;
    }
    answer.excludes_file()
}

/// Ask git for the excludes file on a worker. The main loop keeps running.
pub(crate) fn begin_git_excludes_lookup(reload: &HistoryReload) {
    begin_git_excludes_lookup_env(reload, Vec::new());
}

#[cfg(test)]
pub(crate) fn begin_git_excludes_lookup_with_env(
    reload: &HistoryReload,
    env: &[(&str, &std::ffi::OsStr)],
) {
    let owned = env
        .iter()
        .map(|(key, value)| ((*key).to_string(), (*value).to_os_string()))
        .collect();
    begin_git_excludes_lookup_env(reload, owned);
}

fn begin_git_excludes_lookup_env(reload: &HistoryReload, env: Vec<(String, std::ffi::OsString)>) {
    begin_git_excludes_lookup_program(reload, env, std::ffi::OsString::from("git"));
}

#[cfg(test)]
pub(crate) fn begin_git_excludes_lookup_with_program(
    reload: &HistoryReload,
    env: &[(&str, &std::ffi::OsStr)],
    program: &std::ffi::OsStr,
) {
    let owned = env
        .iter()
        .map(|(key, value)| ((*key).to_string(), (*value).to_os_string()))
        .collect();
    begin_git_excludes_lookup_program(reload, owned, program.to_os_string());
}

fn begin_git_excludes_lookup_program(
    reload: &HistoryReload,
    env: Vec<(String, std::ffi::OsString)>,
    program: std::ffi::OsString,
) {
    let Some(repo_path) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let gen = reload.git_excludes_gen.get().saturating_add(1);
    reload.git_excludes_gen.set(gen);
    reload.git_excludes.borrow_mut().take();
    if let Some(id) = reload.git_excludes_poll.borrow_mut().take() {
        id.remove();
    }
    let (tx, rx) = std::sync::mpsc::channel();
    crate::worktree::ignore::spawn_git_excludes_lookup(repo_path, gen, env, program, tx);
    let queued = reload.clone();
    let rx = Rc::new(RefCell::new(rx));
    let id = glib::timeout_add_local(Duration::from_millis(20), move || {
        let message = {
            let incoming = rx.borrow();
            incoming.try_recv()
        };
        match message {
            Ok(answer) => {
                queued.git_excludes_poll.borrow_mut().take();
                apply_git_excludes_answer(&queued, answer);
                glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                queued.git_excludes_poll.borrow_mut().take();
                glib::ControlFlow::Break
            }
        }
    });
    *reload.git_excludes_poll.borrow_mut() = Some(id);
}

/// Store a current answer, move the excludes watches, and reload every rule.
///
/// A different repository or generation is dropped.
pub(crate) fn apply_git_excludes_answer(
    reload: &HistoryReload,
    answer: crate::worktree::ignore::GitExcludesAnswer,
) {
    let opened = reload.opened_repo.borrow().clone();
    let gen = reload.git_excludes_gen.get();
    let Some(opened) = opened else {
        return;
    };
    if !crate::worktree::ignore::excludes_answer_current(&opened, gen, &answer) {
        return;
    }
    *reload.git_excludes.borrow_mut() = Some(answer);
    retarget_excludes_watch(reload);
    refresh_ignore_surfaces(reload);
}

/// Reload ignore rules, Files, and status for the open repository.
///
/// Preferences and a git excludes change share this path.
pub(crate) fn refresh_ignore_surfaces(reload: &HistoryReload) {
    let Some(opened) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let cached = cached_git_excludes_path(reload);
    let set = reload.ignore_set.borrow().clone();
    if let Some(set) = set {
        if let Ok(repo) = git::open_repository(&opened) {
            set.note_source(
                &repo,
                crate::worktree::ignore::IgnoreSource::AllRules,
                cached.as_ref(),
            );
        }
    } else {
        rebuild_ignore_set(reload);
    }
    note_files_disk_refresh(reload);
    refresh_open_file_from_disk(reload);
    // A rule change refreshes status even while the window is hidden.
    // File-watch ticks use `request_status_while_shown` and do not.
    request_live_status(reload);
    repaint_cached_ignore_dims(reload);
}

/// Dim Files rows from the ignore set already in memory.
///
/// Runs only when the stored status fingerprint still matches. This does not
/// read the worktree or rebuild the file list.
fn repaint_cached_ignore_dims(reload: &HistoryReload) {
    if reload.changes.tab.get() != workdir::RepoTab::Repository {
        return;
    }
    let status = reload.changes.last.borrow().clone();
    let Some(status) = status else {
        return;
    };
    if !changes_status_unchanged(reload, &status) {
        return;
    }
    highlight_tree_place(reload);
}

/// Wait about 100ms, then start one excludes lookup for a config change.
fn schedule_git_config_refresh(reload: &HistoryReload) {
    if let Some(id) = reload.git_config_debounce.borrow_mut().take() {
        id.remove();
    }
    let queued = reload.clone();
    let id =
        glib::timeout_add_local_once(Duration::from_millis(IGNORE_RULE_REFRESH_MS), move || {
            queued.git_config_debounce.borrow_mut().take();
            begin_git_excludes_lookup(&queued);
        });
    *reload.git_config_debounce.borrow_mut() = Some(id);
}

#[cfg(test)]
pub(crate) fn git_excludes_lookup_settled(reload: &HistoryReload) -> bool {
    let Some(opened) = reload.opened_repo.borrow().clone() else {
        return false;
    };
    let gen = reload.git_excludes_gen.get();
    let answer = reload.git_excludes.borrow().clone();
    answer.is_some_and(|answer| {
        crate::worktree::ignore::excludes_answer_current(&opened, gen, &answer)
    })
}

fn attach_worktree_watch(root: &Path, reload: &HistoryReload) {
    sync_worktree_watches_at(reload, root);
}

/// Watch the root and every folder that is open in the Files tree.
///
/// A breadth-first walk visits the root first, then open folders. Collapsed
/// folders are dropped. Open folders that are already watched stay put when
/// the cap is hit. The cap logs once and then refuses further folders.
pub(crate) fn sync_worktree_watches(reload: &HistoryReload) {
    let Some(root) = reload.opened_repo.borrow().clone() else {
        return;
    };
    sync_worktree_watches_at(reload, &root);
}

fn sync_worktree_watches_at(reload: &HistoryReload, root: &Path) {
    let expanded = reload.changes.expanded.borrow().clone();
    let desired = with_open_file_watch(
        root,
        reload,
        with_mgr_data_watch(root, visible_watch_dirs(root, &expanded)),
    );
    let desired_set: HashSet<PathBuf> = desired.iter().cloned().collect();
    let stale: Vec<PathBuf> = reload
        .worktree_watches
        .borrow()
        .keys()
        .filter(|rel| !desired_set.contains(*rel))
        .cloned()
        .collect();
    for rel in stale {
        reload.worktree_watches.borrow_mut().remove(&rel);
    }
    let mut added = Vec::new();
    for rel in desired {
        let watched = reload.worktree_watches.borrow().contains_key(&rel);
        if watched {
            continue;
        }
        match try_add_worktree_watch(reload, root, &rel) {
            WatchAdd::Added => added.push(rel),
            WatchAdd::Capped => break,
            WatchAdd::Failed => {}
        }
    }
    for rel in added {
        rescan_ignore_dir(reload, &rel);
    }
}

fn worktree_watch_full(reload: &HistoryReload, pending: usize) -> bool {
    let stored = reload.monitors.borrow().len();
    let folders = reload.worktree_watches.borrow().len();
    stored.saturating_add(folders).saturating_add(pending) >= WORKTREE_WATCH_CAP
}

fn note_watch_cap(reload: &HistoryReload) {
    if reload.worktree_watch_capped.get() {
        return;
    }
    reload.worktree_watch_capped.set(true);
    eprintln!("git-mgr: folder watch stopped at {WORKTREE_WATCH_CAP} open folders");
}

enum WatchAdd {
    Added,
    Capped,
    Failed,
}

fn try_add_worktree_watch(reload: &HistoryReload, root: &Path, rel: &Path) -> WatchAdd {
    if worktree_watch_full(reload, 0) {
        note_watch_cap(reload);
        return WatchAdd::Capped;
    }
    let abs = if rel.as_os_str().is_empty() {
        root.to_path_buf()
    } else {
        root.join(rel)
    };
    let file = gio::File::for_path(&abs);
    let Ok(monitor) = file.monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
    else {
        return WatchAdd::Failed;
    };
    let root_cb = root.to_path_buf();
    monitor.connect_changed(clone!(
        #[strong]
        reload,
        move |_, file, other, _| {
            let Some(path) = file.path() else {
                return;
            };
            if worktree_event_skipped(&root_cb, &path) {
                return;
            }
            // The hidden partial is rewritten in chunks. Those events are not a
            // tree change. The job refreshes when the zip takes its final name.
            if path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(crate::worktree::compress::is_partial_name)
            {
                return;
            }
            if path
                .strip_prefix(&root_cb)
                .is_ok_and(|rel| rel == Path::new(".git-mgr/data/icon.svg"))
            {
                refresh_cloned_repo_icon(&reload, &root_cb);
            }
            // `.git-mgr` and `data/` stay watched after they appear, even when
            // the Files tree has not opened them. The repository mark reads
            // `data/icon.svg` from that watch.
            if path.strip_prefix(&root_cb).is_ok_and(|rel| {
                (rel == Path::new(".git-mgr") || rel == Path::new(".git-mgr/data"))
                    && path.is_dir()
                    && !path.is_symlink()
            }) {
                sync_worktree_watches(&reload);
            }
            let other_path = other.and_then(|file| file.path());
            let Some(event_path) = files_event_path(&path, other_path.as_deref()) else {
                return;
            };
            let git_dir = opened_git_dir(&reload);
            let refresh_path = files_refresh_path(&event_path, other, git_dir.as_ref());
            if is_save_temp(&refresh_path) {
                return;
            }
            schedule_files_disk_refresh(&reload, Some(&refresh_path));
        }
    ));
    reload
        .worktree_watches
        .borrow_mut()
        .insert(rel.to_path_buf(), monitor);
    WatchAdd::Added
}

/// Root first, then each open folder whose parent is open. Shallow folders come first.
fn visible_watch_dirs(root: &Path, expanded: &HashSet<PathBuf>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut queue = VecDeque::new();
    let mut seen = HashSet::new();
    queue.push_back(PathBuf::new());
    while let Some(rel) = queue.pop_front() {
        if !seen.insert(rel.clone()) {
            continue;
        }
        if !rel.as_os_str().is_empty() && !expanded.contains(&rel) {
            continue;
        }
        if !rel.as_os_str().is_empty() && editor::worktree_watch_skips_rel(&rel) {
            continue;
        }
        let abs = if rel.as_os_str().is_empty() {
            root.to_path_buf()
        } else {
            root.join(&rel)
        };
        let Ok(meta) = std::fs::symlink_metadata(&abs) else {
            continue;
        };
        if !meta.is_dir() || meta.file_type().is_symlink() {
            continue;
        }
        out.push(rel.clone());
        let Ok(read) = std::fs::read_dir(&abs) else {
            continue;
        };
        for entry in read.flatten() {
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if editor::worktree_watch_skips(&name) {
                continue;
            }
            let child_rel = if rel.as_os_str().is_empty() {
                PathBuf::from(&name)
            } else {
                rel.join(&name)
            };
            if editor::worktree_watch_skips_rel(&child_rel) {
                continue;
            }
            if !expanded.contains(&child_rel) {
                continue;
            }
            let Ok(child) = std::fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if child.is_dir() && !child.file_type().is_symlink() {
                queue.push_back(child_rel);
            }
        }
    }
    out
}

/// `.git-mgr` and `.git-mgr/data` stay watched when those folders exist.
///
/// The Files tree may leave them collapsed. The repository mark still follows
/// `data/icon.svg`, and a later create of `data/` is picked up from `.git-mgr`.
/// These sit just after the root so the cap keeps them.
fn with_mgr_data_watch(root: &Path, mut desired: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut extra = Vec::new();
    for rel in [Path::new(".git-mgr"), Path::new(".git-mgr/data")] {
        if desired.iter().any(|have| have == rel) {
            continue;
        }
        let abs = root.join(rel);
        let Ok(meta) = std::fs::symlink_metadata(&abs) else {
            continue;
        };
        if meta.is_dir() && !meta.file_type().is_symlink() {
            extra.push(rel.to_path_buf());
        }
    }
    let at = usize::from(
        desired
            .first()
            .is_some_and(|rel| rel.as_os_str().is_empty()),
    );
    for (offset, rel) in extra.into_iter().enumerate() {
        desired.insert(at + offset, rel);
    }
    desired
}

/// The open file's folder stays watched after it is collapsed, and so does each compare side.
fn with_open_file_watch(
    root: &Path,
    reload: &HistoryReload,
    mut desired: Vec<PathBuf>,
) -> Vec<PathBuf> {
    let mut extra = Vec::new();
    for rel in open_watched_files(reload) {
        let Some(parent) = rel.parent() else {
            continue;
        };
        if parent.as_os_str().is_empty() || editor::worktree_watch_skips_rel(parent) {
            continue;
        }
        if desired.iter().any(|have| have == parent) || extra.iter().any(|have| have == parent) {
            continue;
        }
        let abs = root.join(parent);
        let Ok(meta) = std::fs::symlink_metadata(&abs) else {
            continue;
        };
        if meta.is_dir() && !meta.file_type().is_symlink() {
            extra.push(parent.to_path_buf());
        }
    }
    let at = usize::from(
        desired
            .first()
            .is_some_and(|rel| rel.as_os_str().is_empty()),
    );
    for (offset, rel) in extra.into_iter().enumerate() {
        desired.insert(at + offset, rel);
    }
    desired
}

fn open_watched_files(reload: &HistoryReload) -> Vec<PathBuf> {
    if reload.editor.compare_showing() {
        if let Some((left, right)) = reload.editor.compare_paths() {
            return vec![left, right];
        }
    }
    reload.editor.current_rel().into_iter().collect()
}

/// Re-read this folder's `.gitignore` after it was hidden. The file list reads the entries.
fn rescan_ignore_dir(reload: &HistoryReload, rel: &Path) {
    let Some(repo_path) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let Ok(repo) = git::open_repository(&repo_path) else {
        return;
    };
    let set = reload.ignore_set.borrow().clone();
    let Some(set) = set else {
        return;
    };
    let key = rel.to_string_lossy().replace('\\', "/");
    let cached = cached_git_excludes_path(reload);
    set.note_source(
        &repo,
        crate::worktree::ignore::IgnoreSource::Gitignore(key),
        cached.as_ref(),
    );
}

#[cfg(test)]
pub(crate) fn worktree_dir_watched(reload: &HistoryReload, rel: &Path) -> bool {
    reload.worktree_watches.borrow().contains_key(rel)
}

#[cfg(test)]
pub(crate) fn worktree_watch_len(reload: &HistoryReload) -> usize {
    reload.worktree_watches.borrow().len()
}

fn worktree_event_skipped(root: &Path, path: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(root) else {
        return true;
    };
    editor::worktree_watch_skips_rel(rel)
}

const WORKTREE_WATCH_CAP: usize = 2048;
const FILES_DISK_REFRESH_MS: u64 = 300;
const IGNORE_RULE_REFRESH_MS: u64 = 100;

/// A `.gitignore`, `info/exclude`, git config, or the index. Other paths keep the slower refresh.
///
/// With no git directory, a folder named `.git` still counts.
#[must_use]
pub(crate) fn files_disk_delay(path: &Path) -> Duration {
    if ignore_rule_path(path, None) {
        Duration::from_millis(IGNORE_RULE_REFRESH_MS)
    } else {
        Duration::from_millis(FILES_DISK_REFRESH_MS)
    }
}

/// Like [`files_disk_delay`]. The index matches the git directory. Config matches
/// that directory or the common git directory.
///
/// A separate git directory matches even when it has another name.
#[must_use]
pub(crate) fn files_disk_delay_at(path: &Path, dirs: Option<&OpenedGitDirs>) -> Duration {
    let Some(dirs) = dirs else {
        return files_disk_delay(path);
    };
    if ignore_rule_path(path, Some(dirs)) {
        Duration::from_millis(IGNORE_RULE_REFRESH_MS)
    } else {
        Duration::from_millis(FILES_DISK_REFRESH_MS)
    }
}

/// Cached git directory and common directory. This does not open libgit2.
fn opened_git_dir(reload: &HistoryReload) -> Option<OpenedGitDirs> {
    reload.git_dirs.borrow().clone()
}

fn ignore_rule_path(path: &Path, dirs: Option<&OpenedGitDirs>) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    if name == ".gitignore" {
        return true;
    }
    if name == "exclude"
        && path
            .parent()
            .and_then(|parent| parent.file_name())
            .and_then(|parent| parent.to_str())
            == Some("info")
    {
        return true;
    }
    if name == "index" {
        return match dirs {
            Some(dirs) => parent_matches(path, &dirs.git),
            None => path.components().any(|part| part.as_os_str() == ".git"),
        };
    }
    if name == "config" {
        return match dirs {
            Some(dirs) => parent_matches(path, &dirs.git) || parent_matches(path, &dirs.common),
            None => path.components().any(|part| part.as_os_str() == ".git"),
        };
    }
    false
}

fn parent_matches(path: &Path, dir: &Path) -> bool {
    path.parent().is_some_and(|parent| paths_match(parent, dir))
}

fn is_git_config_path(path: &Path, dirs: Option<&OpenedGitDirs>) -> bool {
    path.file_name().and_then(|name| name.to_str()) == Some("config")
        && ignore_rule_path(path, dirs)
}

fn paths_match(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    match (std::fs::canonicalize(left), std::fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

/// A safe-save leftover. The rename onto the real file is the event that matters.
pub(crate) fn is_save_temp(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.contains(".git-mgr-tmp-"))
}

/// Drop a save-temp path. A rename keeps the real file.
pub(crate) fn files_event_path(path: &Path, other: Option<&Path>) -> Option<PathBuf> {
    if !is_save_temp(path) {
        return Some(path.to_path_buf());
    }
    other.and_then(|other| (!is_save_temp(other)).then(|| other.to_path_buf()))
}

/// Prefer the ignore-rule side of a temp-file rename. Otherwise the changed path.
fn files_refresh_path(
    path: &Path,
    other: Option<&gio::File>,
    dirs: Option<&OpenedGitDirs>,
) -> PathBuf {
    if ignore_rule_path(path, dirs) {
        return path.to_path_buf();
    }
    if let Some(other_path) = other.and_then(gio::prelude::FileExt::path) {
        if ignore_rule_path(&other_path, dirs) {
            return other_path;
        }
    }
    path.to_path_buf()
}

fn remember_files_path(reload: &HistoryReload, path: &Path) {
    let mut pending = reload.files_pending.borrow_mut();
    if pending.iter().any(|have| have == path) {
        return;
    }
    pending.push(path.to_path_buf());
}

/// Worktree saves: refresh the Files list and a clean open buffer. No network.
///
/// One trailing timer. An ignore-rule path waits 100ms. Any other save resets
/// that wait to 300ms. Every path from that wait is kept. Two different paths
/// rebuild the whole snapshot. The callback only schedules.
pub(crate) fn schedule_files_disk_refresh(reload: &HistoryReload, changed: Option<&Path>) {
    #[cfg(test)]
    record_files_disk_paths(changed);
    if let Some(path) = changed {
        remember_files_path(reload, path);
    }
    let dirs = opened_git_dir(reload);
    let delay = changed
        .map(|path| files_disk_delay_at(path, dirs.as_ref()))
        .unwrap_or_else(|| Duration::from_millis(FILES_DISK_REFRESH_MS));
    if let Some(id) = reload.files_debounce.borrow_mut().take() {
        id.remove();
    }
    let queued = reload.clone();
    let id = glib::timeout_add_local_once(delay, move || {
        queued.files_debounce.borrow_mut().take();
        let excludes_hit = queued.excludes_rules_pending.get();
        queued.excludes_rules_pending.set(false);
        let paths = {
            let mut pending = queued.files_pending.borrow_mut();
            std::mem::take(&mut *pending)
        };
        note_files_disk_refresh(&queued);
        if excludes_hit && !paths.is_empty() {
            rebuild_ignore_set(&queued);
        } else if excludes_hit {
            if !apply_global_excludes_change(&queued) {
                rebuild_ignore_set(&queued);
            }
        } else if paths.len() >= 2 {
            rebuild_ignore_set(&queued);
        } else {
            let applied = paths
                .first()
                .is_some_and(|path| apply_ignore_source_change(&queued, path));
            if !applied {
                rebuild_ignore_set(&queued);
            }
        }
        sync_ignore_index(&queued);
        refresh_open_file_from_disk(&queued);
        request_status_while_shown(&queued);
        let tab = queued.changes.tab.get();
        if tab == workdir::RepoTab::Repository {
            refresh_tree(&queued);
        }
    });
    *reload.files_debounce.borrow_mut() = Some(id);
}

#[cfg(test)]
thread_local! {
    static FILES_DISK_REFRESH_COUNT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// Reload whose refreshes count. gtk::test runs every test on one thread, so
    /// reloads left over from earlier tests would otherwise add to this count.
    static FILES_DISK_REFRESH_OWNER: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn files_disk_refresh_id(reload: &HistoryReload) -> usize {
    Rc::as_ptr(&reload.files_pending) as usize
}

fn note_files_disk_refresh(reload: &HistoryReload) {
    #[cfg(not(test))]
    let _ = reload;
    #[cfg(test)]
    {
        let owner = FILES_DISK_REFRESH_OWNER.with(std::cell::Cell::get);
        if owner != 0 && owner != files_disk_refresh_id(reload) {
            return;
        }
        FILES_DISK_REFRESH_COUNT.with(|count| count.set(count.get().saturating_add(1)));
    }
}

/// Zero the count and count only `reload`'s refreshes from now on.
#[cfg(test)]
pub(crate) fn reset_files_disk_refresh_count(reload: &HistoryReload) {
    FILES_DISK_REFRESH_OWNER.with(|owner| owner.set(files_disk_refresh_id(reload)));
    FILES_DISK_REFRESH_COUNT.with(|count| count.set(0));
}

#[cfg(test)]
pub(crate) fn files_disk_refresh_count() -> u32 {
    FILES_DISK_REFRESH_COUNT.with(std::cell::Cell::get)
}

#[cfg(test)]
thread_local! {
    static RECORD_FILES_DISK_PATHS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static FILES_DISK_PATHS: std::cell::RefCell<Vec<PathBuf>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
fn record_files_disk_paths(path: Option<&Path>) {
    let recording = RECORD_FILES_DISK_PATHS.with(std::cell::Cell::get);
    if !recording {
        return;
    }
    FILES_DISK_PATHS.with(|saved| {
        saved
            .borrow_mut()
            .push(path.unwrap_or(Path::new("<none>")).to_path_buf());
    });
}

#[cfg(test)]
pub(crate) fn set_record_files_disk_paths(on: bool) {
    RECORD_FILES_DISK_PATHS.with(|flag| flag.set(on));
    if !on {
        clear_files_disk_paths();
    }
}

#[cfg(test)]
pub(crate) fn files_disk_paths() -> Vec<PathBuf> {
    FILES_DISK_PATHS.with(|saved| saved.borrow().clone())
}

#[cfg(test)]
pub(crate) fn clear_files_disk_paths() {
    FILES_DISK_PATHS.with(|saved| saved.borrow_mut().clear());
}

#[derive(Clone, Copy)]
enum WatchKind {
    /// Git metadata. Refreshes history on the slower local timer.
    Local,
    /// `info/` directory. Only the file `exclude` refreshes the Files list.
    InfoExclude,
    /// The index. Staging reloads tracked paths and refreshes the Files list.
    Index,
    /// Common git config. Drops every ignore rule.
    GitConfig,
}

/// Drop the rules this path affects, clear the dimming cache, and rebuild those rules.
///
/// A normal save returns false so the caller rebuilds the whole snapshot from disk.
fn apply_ignore_source_change(reload: &HistoryReload, changed: &Path) -> bool {
    let Some(repo_path) = reload.opened_repo.borrow().clone() else {
        return false;
    };
    let Ok(repo) = git::open_repository(&repo_path) else {
        return false;
    };
    let Some(workdir) = repo.workdir().map(Path::to_path_buf) else {
        return false;
    };
    let git_dir = repo.path().to_path_buf();
    let common_dir = repo.commondir();
    let Some(source) =
        crate::worktree::ignore::classify_ignore_source(&workdir, &git_dir, common_dir, changed)
    else {
        return false;
    };
    let set = {
        let guard = reload.ignore_set.borrow();
        guard.clone()
    };
    let Some(set) = set else {
        return false;
    };
    let cached = cached_git_excludes_path(reload);
    set.note_source(&repo, source, cached.as_ref());
    true
}

/// Global excludes changed. Reload shared rules without taking the path out.
fn apply_global_excludes_change(reload: &HistoryReload) -> bool {
    let Some(repo_path) = reload.opened_repo.borrow().clone() else {
        return false;
    };
    let Ok(repo) = git::open_repository(&repo_path) else {
        return false;
    };
    let set = {
        let guard = reload.ignore_set.borrow();
        guard.clone()
    };
    let Some(set) = set else {
        return false;
    };
    let cached = cached_git_excludes_path(reload);
    set.note_source(
        &repo,
        crate::worktree::ignore::IgnoreSource::AllRules,
        cached.as_ref(),
    );
    true
}

fn schedule_ignore_event(reload: &HistoryReload, file: &gio::File, other: Option<&gio::File>) {
    let Some(changed) = file.path() else {
        return;
    };
    let other_path = other.and_then(|file| file.path());
    let Some(changed) = files_event_path(&changed, other_path.as_deref()) else {
        return;
    };
    let git_dir = opened_git_dir(reload);
    let path = files_refresh_path(&changed, other, git_dir.as_ref());
    if is_save_temp(&path) {
        return;
    }
    if is_git_config_path(&path, git_dir.as_ref()) {
        schedule_git_config_refresh(reload);
        return;
    }
    if ignore_rule_path(&path, git_dir.as_ref()) {
        schedule_files_disk_refresh(reload, Some(&path));
    }
}

pub(crate) fn attach_watch(
    path: &Path,
    directory: bool,
    reload: &HistoryReload,
    holders: &mut Vec<gio::FileMonitor>,
) {
    attach_watch_kind(path, directory, reload, holders, WatchKind::Local);
}

fn attach_watch_kind(
    path: &Path,
    directory: bool,
    reload: &HistoryReload,
    holders: &mut Vec<gio::FileMonitor>,
    kind: WatchKind,
) {
    if directory && !path.is_dir() {
        return;
    }
    if !directory && !path.is_file() {
        return;
    }
    let file = gio::File::for_path(path);
    let monitor = if directory {
        file.monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
    } else {
        file.monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
    };
    let Ok(monitor) = monitor else {
        return;
    };
    monitor.connect_changed(clone!(
        #[strong]
        reload,
        move |_, file, other, _| match kind {
            WatchKind::Local => {
                schedule_ignore_event(&reload, file, other);
                schedule_local_refresh(&reload);
            }
            WatchKind::Index => {
                schedule_ignore_event(&reload, file, other);
                schedule_local_refresh(&reload);
            }
            WatchKind::InfoExclude => {
                schedule_ignore_event(&reload, file, other);
            }
            WatchKind::GitConfig => {
                schedule_ignore_event(&reload, file, other);
            }
        }
    ));
    holders.push(monitor);
}

/// Refresh History/Changes/Conflicts from disk. Never fetch.
pub(crate) fn schedule_local_refresh(reload: &HistoryReload) {
    if reload.refreshing.get() {
        reload.refresh_pending.set(true);
        return;
    }
    if let Some(id) = reload.debounce.borrow_mut().take() {
        id.remove();
    }
    let queued = reload.clone();
    let id = glib::timeout_add_local_once(Duration::from_millis(300), move || {
        run_local_refresh(&queued);
    });
    *reload.debounce.borrow_mut() = Some(id);
}

pub(crate) fn run_local_refresh(reload: &HistoryReload) {
    reload.debounce.borrow_mut().take();
    if reload.refreshing.get() {
        reload.refresh_pending.set(true);
        return;
    }
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return;
    };
    reload.refreshing.set(true);
    reload_history_scope(&path, reload);
    reload.refreshing.set(false);
    if reload.refresh_pending.get() {
        reload.refresh_pending.set(false);
        schedule_local_refresh(reload);
    }
    flush_status_pending(reload);
}

/// Focused window. A hidden or minimised window does not tick.
pub(crate) const STATUS_POLL_FOCUSED: Duration = Duration::from_secs(2);
/// Former unfocused interval. An unfocused window does not poll.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const STATUS_POLL_BLURRED: Duration = Duration::from_secs(5);

/// How long to wait before the next status read.
///
/// `None` pauses the timer. An unfocused, minimised, or hidden window pauses.
/// The same rule is used on every platform from the window's own visible,
/// active, and toplevel state.
#[must_use]
pub(crate) fn status_poll_delay(active: bool, visible: bool, minimized: bool) -> Option<Duration> {
    if !visible || minimized || !active {
        return None;
    }
    Some(STATUS_POLL_FOCUSED)
}

fn poll_window(reload: &HistoryReload) -> Option<gtk::Window> {
    let root = reload.overlay.root()?;
    root.downcast::<gtk::Window>().ok()
}

fn window_is_minimized(window: &gtk::Window) -> bool {
    let Some(surface) = window.surface() else {
        return false;
    };
    let Ok(toplevel) = surface.downcast::<gtk::gdk::Toplevel>() else {
        return false;
    };
    toplevel
        .state()
        .contains(gtk::gdk::ToplevelState::MINIMIZED)
}

/// Hidden and minimised windows do not start another status read from focus
/// or a file watch.
///
/// An ignore-rule change still reads. A shown window may read from a file
/// watch while it is unfocused. The interval timer stays paused until the
/// window is shown and focused.
pub(crate) fn status_window_paused(window: &gtk::Window) -> bool {
    !window.is_visible() || window_is_minimized(window)
}

fn reload_status_paused(reload: &HistoryReload) -> bool {
    poll_window(reload).is_some_and(|window| status_window_paused(&window))
}

fn request_status_while_shown(reload: &HistoryReload) {
    if reload_status_paused(reload) {
        return;
    }
    request_live_status(reload);
}

/// Replace the interval timer from the window's current state.
pub(crate) fn arm_status_poll(reload: &HistoryReload) {
    let existing = reload.status_poll.borrow_mut().take();
    if let Some(id) = existing {
        id.remove();
    }
    let open = reload.opened_repo.borrow().clone();
    if open.is_none() {
        return;
    }
    let Some(window) = poll_window(reload) else {
        return;
    };
    let active = window.is_active();
    let visible = window.is_visible();
    let minimized = window_is_minimized(&window);
    let Some(delay) = status_poll_delay(active, visible, minimized) else {
        // A read already running may finish. Drop the coalesced follow-up so
        // hiding or minimising does not start the next one when it returns.
        if !visible || minimized {
            reload.status_pending.set(false);
        }
        return;
    };
    let queued = reload.clone();
    let id = glib::timeout_add_local_once(delay, move || {
        let _slot = queued.status_poll.borrow_mut().take();
        request_live_status(&queued);
        arm_status_poll(&queued);
    });
    *reload.status_poll.borrow_mut() = Some(id);
}

/// Drop the interval timer. A read that already started keeps its flag until
/// that result arrives, and the bumped generation drops the result.
pub(crate) fn stop_status_poll(reload: &HistoryReload) {
    let poll = reload.status_poll.borrow_mut().take();
    if let Some(id) = poll {
        id.remove();
    }
    invalidate_live_status(reload);
    reload.status_pending.set(false);
    clear_changes_fingerprint(reload);
}

/// Drop a background result that started before this direct refresh.
pub(crate) fn invalidate_live_status(reload: &HistoryReload) {
    let next = reload.status_gen.get().saturating_add(1);
    reload.status_gen.set(next);
}

fn git_operation_running(reload: &HistoryReload, path: &Path) -> bool {
    reload.repo_busy.is_busy(path)
}

fn flush_status_pending(reload: &HistoryReload) {
    if reload.status_pending.get() {
        request_live_status(reload);
    }
}

/// Read status off the main thread. A second caller waits for this one.
pub(crate) fn request_live_status(reload: &HistoryReload) {
    let open = reload.opened_repo.borrow().clone();
    let Some(path) = open else {
        return;
    };
    let busy = reload.status_inflight.get()
        || reload.refreshing.get()
        || git_operation_running(reload, &path);
    if busy {
        reload.status_pending.set(true);
        return;
    }
    reload.status_pending.set(false);
    let gen = reload.status_gen.get().saturating_add(1);
    reload.status_gen.set(gen);
    reload.status_inflight_gen.set(gen);
    reload.status_inflight.set(true);
    note_status_run(reload);
    let watched = path.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    #[cfg(test)]
    let gate = Arc::clone(&reload.status_gate);
    std::thread::spawn(move || {
        #[cfg(test)]
        wait_out_status_hold(&gate);
        let mut status = git::load_status(&path).ok();
        if let Some(found) = status.as_mut() {
            stamp_status_disk(&path, found);
        }
        let _ = tx.send(status);
    });
    let previous = reload.status_apply_poll.borrow_mut().take();
    if let Some(id) = previous {
        id.remove();
    }
    let queued = reload.clone();
    let id = glib::timeout_add_local(Duration::from_millis(50), move || match rx.try_recv() {
        Ok(status) => {
            let _slot = queued.status_apply_poll.borrow_mut().take();
            apply_live_status(&queued, gen, &watched, status);
            glib::ControlFlow::Break
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
            let _slot = queued.status_apply_poll.borrow_mut().take();
            finish_status_read(&queued, gen);
            flush_status_pending(&queued);
            glib::ControlFlow::Break
        }
    });
    *reload.status_apply_poll.borrow_mut() = Some(id);
}

fn finish_status_read(reload: &HistoryReload, gen: u64) {
    if reload.status_inflight_gen.get() == gen {
        reload.status_inflight.set(false);
    }
}

fn apply_live_status(
    reload: &HistoryReload,
    gen: u64,
    watched: &Path,
    status: Option<git::WorktreeStatus>,
) {
    finish_status_read(reload, gen);
    let current = reload.status_gen.get();
    let open = reload.opened_repo.borrow().clone();
    let stale = gen != current || open.as_deref() != Some(watched);
    if stale {
        flush_status_pending(reload);
        return;
    }
    let Some(status) = status else {
        flush_status_pending(reload);
        return;
    };
    if changes_status_unchanged(reload, &status) {
        flush_status_pending(reload);
        return;
    }
    reload.pending_status.replace(Some(status));
    refresh_changes(reload);
    reload.editor.note_tracking_index_changed();
    flush_status_pending(reload);
}

#[cfg(test)]
fn wait_out_status_hold(gate: &super::session::StatusGate) {
    let mut hold = gate.hold.lock().expect("status hold");
    while *hold {
        hold = gate.cv.wait(hold).expect("status hold");
    }
}

fn note_status_run(reload: &HistoryReload) {
    #[cfg(test)]
    reload.status_gate.runs.fetch_add(1, Ordering::Relaxed);
    #[cfg(not(test))]
    let _ = reload;
}

#[cfg(test)]
pub(crate) fn status_run_count(reload: &HistoryReload) -> u32 {
    reload.status_gate.runs.load(Ordering::Relaxed)
}

#[cfg(test)]
pub(crate) fn reset_status_run_count(reload: &HistoryReload) {
    reload.status_gate.runs.store(0, Ordering::Relaxed);
}

/// Block this window's background status reads. The main thread does not wait.
#[cfg(test)]
pub(crate) fn hold_status_runs(reload: &HistoryReload, hold: bool) {
    let mut flag = reload.status_gate.hold.lock().expect("status hold");
    *flag = hold;
    if !hold {
        reload.status_gate.cv.notify_all();
    }
}

#[cfg(test)]
pub(crate) fn status_poll_armed(reload: &HistoryReload) -> bool {
    reload.status_poll.borrow().is_some()
}

pub(crate) fn do_fetch(reload: &HistoryReload) {
    let Some(path) = reload.opened_repo.borrow().clone() else {
        reload.post_toast(adw::Toast::new("Open a repository first."));
        return;
    };
    let remotes = match git::list_remotes(&path) {
        Ok(remotes) => remotes,
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!("Could not list remotes: {err}")));
            return;
        }
    };
    let Some(name) = git::default_remote_name(&remotes).map(str::to_owned) else {
        reload.post_toast(adw::Toast::new("No remotes configured."));
        return;
    };
    let url = remotes
        .iter()
        .find(|remote| remote.name == name)
        .map(|remote| remote.url.as_str())
        .unwrap_or("");
    if github_https_session_is_corrupt(url) {
        super::github_auth::present_github_session_invalid(
            reload,
            github::AccountChrome::GITHUB_SESSION_INVALID_TOAST,
        );
        return;
    }
    match run_with_github_https_auth(url, github::GithubNetworkReason::UserAction, |auth| {
        git::fetch_remote(&path, &name, auth).map_err(|err| err.to_string())
    }) {
        Ok(()) => {
            reload.post_toast(adw::Toast::new(&format!("Fetched from {name}.")));
            reload_history_scope(&path, reload);
        }
        Err(err) => {
            report_github_transport_error(reload, url, &github_https_failure_text(&err), "fetch")
        }
    }
}

fn report_github_transport_error(reload: &HistoryReload, url: &str, err: &str, verb: &str) {
    if github::github_git_error_is_cancelled(err) {
        reload.post_toast(adw::Toast::new("Upload cancelled."));
        return;
    }
    if err == github::AccountChrome::GITHUB_SESSION_INVALID_TOAST {
        super::github_auth::present_github_session_invalid(reload, err);
        return;
    }
    let github_https = url.trim().starts_with("https://github.com/");
    if github_https && github::github_git_error_is_connection_lost(err) {
        reload.post_toast(adw::Toast::new(
            "The connection was lost. The upload did not finish.",
        ));
        return;
    }
    reload.post_toast(adw::Toast::new(&format!("Could not {verb}: {err}")));
}

fn github_https_session_is_corrupt(url: &str) -> bool {
    if !url.trim().starts_with("https://github.com/") {
        return false;
    }
    let store = crate::host::linux::common::github::LibsecretTokenStore::new();
    match store.load() {
        Ok(Some(tokens)) => github::github_saved_session_is_unrecoverable(&tokens),
        _ => false,
    }
}

/// Push `path`. A second action on this repository is refused by name.
pub(crate) fn confirm_push_path(reload: &HistoryReload, path: &Path) {
    if super::repo_busy::refuse_if_busy(reload, path) {
        return;
    }
    if github::github_mode_enter_uses_transport() {
        return;
    }
    let path = path.to_path_buf();
    let remotes = match git::list_remotes(&path) {
        Ok(remotes) => remotes,
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!("Could not list remotes: {err}")));
            return;
        }
    };
    let login = settings::load_github_login(reload.settings.as_ref());
    let cache = reload.github_repos.borrow().clone();
    let status = git::load_status(&path).ok();
    let head_born = status
        .as_ref()
        .is_some_and(|status| !status.unborn && !status.detached);
    let basename = recents::basename_label(&path);
    let pairs: Vec<(&str, &str)> = remotes
        .iter()
        .map(|remote| (remote.name.as_str(), remote.url.as_str()))
        .collect();
    let plan = github::github_publish_plan(
        pairs.iter().copied(),
        &login,
        &cache,
        Some(basename.as_str()),
        head_born,
    );
    match plan.need {
        github::PublishNeed::SignInFirst => {
            reload.post_toast(adw::Toast::new(
                "Sign in with GitHub to create a repository and push.",
            ));
            return;
        }
        github::PublishNeed::RefuseUnborn => {
            reload.post_toast(adw::Toast::new(
                "Commit locally before creating a GitHub repository and pushing.",
            ));
            return;
        }
        github::PublishNeed::CreateAndPush => {
            if let Some(text) = super::repo_panel::create_and_push_stop(&path) {
                reload.post_toast(adw::Toast::new(&text));
                return;
            }
            present_publish_dialog(reload, &path, &plan.suggested_name, false);
            return;
        }
        github::PublishNeed::RefuseOtherOwner => {
            reload.post_toast(adw::Toast::new(
                "This github.com remote belongs to another account. Push still uses that remote.",
            ));
        }
        github::PublishNeed::PushExisting => {}
    }
    let (ahead, behind) = git::unpublished_ahead_behind(&path).unwrap_or((0, 0));
    let has_conflicts = status
        .as_ref()
        .is_some_and(git::WorktreeStatus::has_conflicts);
    let dirty = status.as_ref().is_some_and(|status| !status.is_clean());
    let catalog_need = github_sync_catalog_need_for(reload, &path);
    let need =
        github::github_sync_plan(plan.need, has_conflicts, dirty, ahead, behind, catalog_need);
    match need {
        github::GithubSyncNeed::CreateAndPush => {
            if let Some(text) = super::repo_panel::create_and_push_stop(&path) {
                reload.post_toast(adw::Toast::new(&text));
                return;
            }
            present_publish_dialog(reload, &path, &plan.suggested_name, false);
        }
        github::GithubSyncNeed::Conflicts => present_github_sync_conflicts(reload, &path),
        github::GithubSyncNeed::PullDirty => present_github_sync_pull_dirty(reload, &path),
        github::GithubSyncNeed::Pull => run_github_sync_pull(reload, &path, &remotes),
        github::GithubSyncNeed::Idle => {}
        github::GithubSyncNeed::Push { .. } => confirm_push_existing(
            reload,
            &path,
            &remotes,
            &login,
            head_born,
            &plan.suggested_name,
            None,
        ),
    }
}

pub(crate) fn confirm_push_existing(
    reload: &HistoryReload,
    path: &Path,
    remotes: &[git::RemoteInfo],
    login: &str,
    head_born: bool,
    suggested_name: &str,
    catalog_slug: Option<&str>,
) {
    if !github::github_push_diagnostic_is_allowed(github::GithubNetworkReason::UserAction) {
        return;
    }
    if remotes.is_empty() {
        reload.post_toast(adw::Toast::new("No remotes configured."));
        return;
    }
    if matches!(
        git::classify_push_readiness(path),
        Ok(git::PushReadiness::Refused(_))
    ) {
        return;
    }
    let remote_name = git::default_remote_name(remotes)
        .unwrap_or("origin")
        .to_string();
    if crate::worktree::push_guard::check_remote(path, &remote_name).is_err() {
        return;
    }
    let url = remotes
        .iter()
        .find(|remote| remote.name == remote_name)
        .map(|remote| remote.url.as_str())
        .unwrap_or("");
    if github_https_session_is_corrupt(url) {
        super::github_auth::present_github_session_invalid(
            reload,
            github::AccountChrome::GITHUB_SESSION_INVALID_TOAST,
        );
        return;
    }
    if let Err(err) =
        run_with_github_https_auth(url, github::GithubNetworkReason::UserAction, |auth| {
            git::fetch_remote(path, &remote_name, auth).map_err(|err| err.to_string())
        })
    {
        let message = github_https_failure_text(&err);
        let github = github::github_repo_from_remotes(
            remotes
                .iter()
                .map(|remote| (remote.name.as_str(), remote.url.as_str())),
            Some("origin"),
        );
        let own_missing = github.as_ref().is_some_and(|repo| {
            !login.is_empty()
                && repo.owner.eq_ignore_ascii_case(login)
                && github::github_fetch_error_is_missing_repo(&message)
        });
        if own_missing && head_born {
            let opened = reload.opened_repo.borrow().clone();
            if super::library_picker::missing_repo_publish_for_open(opened.as_deref(), path) {
                present_publish_dialog(reload, path, suggested_name, true);
            } else {
                reload.post_toast(adw::Toast::new(
                    "Open this repository, then use Create & Push.",
                ));
            }
            return;
        }
        report_github_transport_error(reload, url, &message, "fetch");
        return;
    }
    reload_history_scope(path, reload);
    let readiness = match git::classify_push_readiness(path) {
        Ok(readiness) => readiness,
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!(
                "Could not compare with {remote_name}: {err}"
            )));
            return;
        }
    };
    match git::push_action(&readiness) {
        git::PushAction::SkipEven => {
            reload.post_toast(adw::Toast::new(&format!(
                "Already up to date with {remote_name}."
            )));
            if catalog_slug.is_some() {
                refresh_catalog_pull_push_button(reload, path);
            }
        }
        git::PushAction::ConfirmPush => {
            execute_push(reload, path, remotes, &remote_name, false);
            if catalog_slug.is_some() {
                refresh_catalog_pull_push_button(reload, path);
            }
        }
        git::PushAction::PauseForPull => {
            let status = git::load_status(path).ok();
            if let Some(slug) = catalog_slug {
                if status
                    .as_ref()
                    .is_some_and(git::WorktreeStatus::has_conflicts)
                {
                    present_github_catalog_pull_conflicts(reload, path, slug);
                } else if status.as_ref().is_some_and(|status| !status.is_clean()) {
                    let stage_path = path.to_path_buf();
                    present_github_catalog_pull_dirty(
                        reload,
                        path,
                        github::GITHUB_CATALOG_PULL_STAGE,
                        clone!(
                            #[strong]
                            reload,
                            move || stage_dirty_worktree_for_commit(&reload, &stage_path)
                        ),
                    );
                } else if github::github_sync_pull_is_allowed(
                    github::GithubNetworkReason::UserConfirm,
                ) {
                    run_github_catalog_pull(reload, slug);
                } else {
                    present_push_pause(reload, path, &remote_name, &readiness);
                }
            } else if status
                .as_ref()
                .is_some_and(git::WorktreeStatus::has_conflicts)
            {
                present_github_sync_conflicts(reload, path);
            } else if status.as_ref().is_some_and(|status| !status.is_clean()) {
                present_github_sync_pull_dirty(reload, path);
            } else if github::github_sync_pull_is_allowed(github::GithubNetworkReason::UserConfirm)
            {
                run_github_sync_pull(reload, path, remotes);
            } else {
                present_push_pause(reload, path, &remote_name, &readiness);
            }
        }
    }
}

pub(crate) fn present_github_sync_conflicts(reload: &HistoryReload, path: &Path) {
    let files = git::load_conflicts(path).unwrap_or_default();
    let paths: Vec<String> = files.into_iter().map(|file| file.path).collect();
    let resolve_path = path.to_path_buf();
    present_github_catalog_pull_assist(
        reload,
        github::GITHUB_CATALOG_PULL_CONFLICTS_HEADING,
        github::github_catalog_pull_conflicts_body(),
        &paths,
        "resolve",
        github::GITHUB_CATALOG_PULL_RESOLVE,
        clone!(
            #[strong]
            reload,
            move || {
                super::open_followup::open_then(
                    &reload,
                    &resolve_path,
                    super::open_followup::OpenFollowup::ResolveConflicts,
                );
            }
        ),
    );
}

pub(crate) fn present_github_sync_pull_dirty(reload: &HistoryReload, path: &Path) {
    let stage_path = path.to_path_buf();
    present_github_catalog_pull_dirty(
        reload,
        path,
        github::GITHUB_CATALOG_PULL_STAGE,
        clone!(
            #[strong]
            reload,
            move || stage_dirty_worktree_for_commit(&reload, &stage_path)
        ),
    );
}

/// Pull was refused because a merge is open.
///
/// Real conflicts and a dirty worktree still stop. A clean tree with no
/// conflicted files is an abandoned merge: return false so Pull clears it.
fn present_github_sync_merge_followup(reload: &HistoryReload, path: &Path) -> bool {
    let conflict_count = git::load_conflicts(path)
        .map(|files| files.len())
        .unwrap_or(0);
    let dirty = git::load_status(path).is_ok_and(|status| !status.is_clean());
    match github::merge_open_followup(conflict_count, dirty) {
        github::MergeOpenFollowup::Resolve => {
            present_github_sync_conflicts(reload, path);
            true
        }
        github::MergeOpenFollowup::Stage => {
            present_github_sync_pull_dirty(reload, path);
            true
        }
        github::MergeOpenFollowup::Continue => false,
    }
}

pub(crate) fn run_github_sync_pull(
    reload: &HistoryReload,
    path: &Path,
    remotes: &[git::RemoteInfo],
) {
    start_github_sync_pull(
        reload,
        path,
        remotes,
        PullFollow {
            after_merge: false,
            then_push: false,
            pin_confirmed: false,
        },
    );
}

/// Same pull as [`run_github_sync_pull`]. `then_push` continues into one push.
pub(crate) fn run_github_sync_pull_chained(
    reload: &HistoryReload,
    path: &Path,
    remotes: &[git::RemoteInfo],
    then_push: bool,
) {
    start_github_sync_pull(
        reload,
        path,
        remotes,
        PullFollow {
            after_merge: false,
            then_push,
            pin_confirmed: false,
        },
    );
}

#[derive(Clone, Copy)]
struct PullFollow {
    after_merge: bool,
    then_push: bool,
    pin_confirmed: bool,
}

/// `update` is the only response that leaves the snapshot.
#[must_use]
pub(crate) fn leave_pin_confirmed(response: &str) -> bool {
    response == "update"
}

/// Asks before a pinned snapshot is replaced. Cancel does not fetch.
pub(crate) fn build_leave_pin_dialog(on_update: impl Fn() + 'static) -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading("Leave this snapshot?")
        .body(
            "Update from source replaces these files with the latest tip and keeps this history depth. Cancel leaves the snapshot in place.",
        )
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("update", "Update");
    dialog.set_response_appearance("update", adw::ResponseAppearance::Suggested);
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog.connect_response(None, move |_, response| {
        if leave_pin_confirmed(response) {
            on_update();
        }
    });
    dialog
}

fn present_leave_pin_dialog(
    reload: &HistoryReload,
    path: &Path,
    remotes: &[git::RemoteInfo],
    follow: PullFollow,
) {
    let path = path.to_path_buf();
    let remotes = remotes.to_vec();
    let dialog = build_leave_pin_dialog(clone!(
        #[strong]
        reload,
        move || {
            start_github_sync_pull(
                &reload,
                &path,
                &remotes,
                PullFollow {
                    pin_confirmed: true,
                    ..follow
                },
            );
        }
    ));
    dialog.present(Some(&reload.overlay));
}

/// Pull waits while the clone-record commit is still running.
pub(crate) fn wait_for_clone_record(
    reload: &HistoryReload,
    path: &Path,
    again: impl Fn() + 'static,
) -> bool {
    if !crate::worktree::clone_record::clone_record_commit_running(&reload.clone_record_busy, path)
    {
        return false;
    }
    reload.post_toast(adw::Toast::new(
        crate::worktree::clone_record::CLONE_RECORD_WAIT,
    ));
    let reload = reload.clone();
    let path = path.to_path_buf();
    glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
        let still = crate::worktree::clone_record::clone_record_commit_running(
            &reload.clone_record_busy,
            &path,
        );
        if still {
            return glib::ControlFlow::Continue;
        }
        again();
        glib::ControlFlow::Break
    });
    true
}

/// After the conflict-resolution commit, pull whatever is still upstream.
/// Files the merge can combine are not left conflicted.
pub(crate) fn resume_pull_after_merge_commit(reload: &HistoryReload, path: &Path) {
    let clean =
        git::load_status(path).is_ok_and(|status| status.is_clean() && !status.has_conflicts());
    if !clean {
        return;
    }
    let remotes = git::list_remotes(path).unwrap_or_default();
    start_github_sync_pull(
        reload,
        path,
        &remotes,
        PullFollow {
            after_merge: true,
            then_push: false,
            pin_confirmed: false,
        },
    );
}

fn start_github_sync_pull(
    reload: &HistoryReload,
    path: &Path,
    remotes: &[git::RemoteInfo],
    follow: PullFollow,
) {
    if !follow.pin_confirmed
        && crate::worktree::clone_record::read_clone_state(path)
            .is_some_and(|state| state.linked && state.pinned)
    {
        present_leave_pin_dialog(reload, path, remotes, follow);
        return;
    }
    if wait_for_clone_record(reload, path, {
        let reload = reload.clone();
        let path = path.to_path_buf();
        let remotes = remotes.to_vec();
        move || start_github_sync_pull(&reload, &path, &remotes, follow)
    }) {
        return;
    }
    if super::repo_busy::refuse_if_busy(reload, path) {
        return;
    }
    if !github::github_sync_pull_is_allowed(github::GithubNetworkReason::UserConfirm) {
        return;
    }
    let remotes = remotes.to_vec();
    let path_buf = path.to_path_buf();
    with_pull_git_identity(
        reload,
        path,
        clone!(
            #[strong]
            reload,
            move || {
                run_github_sync_pull_ready(&reload, &path_buf, &remotes, follow, Vec::new());
            }
        ),
    );
}

/// `choices` is empty on the first try. After the R9.4 chooser it holds
/// one answer per staged path, and Pull runs again without a new fetch.
fn run_github_sync_pull_ready(
    reload: &HistoryReload,
    path: &Path,
    remotes: &[git::RemoteInfo],
    follow: PullFollow,
    choices: Vec<(String, git::StagedChoice)>,
) {
    if super::repo_busy::refuse_if_busy(reload, path) {
        return;
    }
    if !github::github_sync_pull_is_allowed(github::GithubNetworkReason::UserConfirm) {
        return;
    }
    if !follow.after_merge
        && git::merge_in_progress(path).unwrap_or(false)
        && present_github_sync_merge_followup(reload, path)
    {
        return;
    }
    let Some(name) = git::default_remote_name(remotes).map(str::to_owned) else {
        reload.post_toast(adw::Toast::new("No remotes configured."));
        return;
    };
    let url = remotes
        .iter()
        .find(|remote| remote.name == name)
        .map(|remote| remote.url.as_str())
        .unwrap_or("");
    let url = url.to_string();
    let path = path.to_path_buf();
    let guard = match reload
        .repo_busy
        .begin(&path, super::repo_busy::BusyKind::Pulling)
    {
        Ok(guard) => guard,
        Err(kind) => {
            let name = recents::basename_label(&path);
            reload.post_toast(adw::Toast::new(&super::repo_busy::busy_refusal(
                &name, kind,
            )));
            return;
        }
    };
    let watched = path.clone();
    let repo_name = recents::basename_label(&path);
    let after_merge = follow.after_merge;
    let then_push = follow.then_push;
    let remotes = remotes.to_vec();
    begin_push_progress(reload, &path, "Pulling…", false);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result =
            run_with_github_https_auth(&url, github::GithubNetworkReason::UserConfirm, |auth| {
                let lookup = crate::host::linux::common::github::AnonymousSoup3Lookup;
                let pulled = if !choices.is_empty() {
                    crate::worktree::clone_refresh::pull_with_choices_and_refresh(
                        &path, &choices, &lookup,
                    )
                    .map(git::ContinuePull::Pulled)
                } else if after_merge
                    || crate::worktree::clone_record::read_clone_state(&path)
                        .is_some_and(|state| state.linked)
                {
                    crate::worktree::clone_refresh::fetch_and_continue_pull_and_refresh(
                        &path, &name, auth, &lookup,
                    )
                } else {
                    crate::worktree::clone_refresh::fetch_and_pull_and_refresh(
                        &path, &name, auth, &lookup,
                    )
                    .map(git::ContinuePull::Pulled)
                };
                super::staged_chooser::pull_step(pulled)
            })
            .map_err(|err| github_https_failure_text(&err));
        let _ = tx.send((path, result));
    });
    let rx = Rc::new(RefCell::new(rx));
    let mut guard = Some(guard);
    glib::timeout_add_local(
        std::time::Duration::from_millis(50),
        clone!(
            #[strong]
            reload,
            move || match rx.borrow_mut().try_recv() {
                Ok((path, result)) => {
                    guard.take();
                    let result = match result {
                        Ok(super::staged_chooser::PullStep::Chooser(paths)) => {
                            finish_push_progress(&reload, &path, false);
                            let again = reload.clone();
                            let repo = path.clone();
                            let remotes = remotes.clone();
                            super::staged_chooser::present_staged_chooser(
                                &reload,
                                &path,
                                paths,
                                move |picked| {
                                    run_github_sync_pull_ready(
                                        &again, &repo, &remotes, follow, picked,
                                    );
                                },
                            );
                            return glib::ControlFlow::Break;
                        }
                        Ok(super::staged_chooser::PullStep::SourceUpdate(plan)) => {
                            finish_push_progress(&reload, &path, false);
                            super::staged_chooser::start_source_update(&reload, &path, *plan);
                            return glib::ControlFlow::Break;
                        }
                        Ok(super::staged_chooser::PullStep::SourceVerification(message)) => {
                            finish_push_progress(&reload, &path, false);
                            super::staged_chooser::present_source_verification(&reload, &message);
                            return glib::ControlFlow::Break;
                        }
                        Ok(super::staged_chooser::PullStep::Diverged(review)) => {
                            finish_push_progress(&reload, &path, false);
                            super::staged_chooser::present_divergence_review(
                                &reload, &path, review,
                            );
                            return glib::ControlFlow::Break;
                        }
                        Ok(super::staged_chooser::PullStep::RepairPending(message)) => {
                            finish_push_progress(&reload, &path, false);
                            super::staged_chooser::present_repair_pending(&reload, &message);
                            return glib::ControlFlow::Break;
                        }
                        Ok(super::staged_chooser::PullStep::Done(done)) => Ok(done),
                        Err(err) => Err(err),
                    };
                    apply_github_sync_continue(&reload, &path, result, then_push, &repo_name);
                    glib::ControlFlow::Break
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    guard.take();
                    finish_push_progress(&reload, &watched, false);
                    glib::ControlFlow::Break
                }
            }
        ),
    );
}

fn apply_github_sync_continue(
    reload: &HistoryReload,
    path: &Path,
    result: Result<git::ContinuePull, String>,
    then_push: bool,
    repo_name: &str,
) {
    finish_push_progress(reload, path, false);
    let staged_conflicts = git::load_conflicts(path).is_ok_and(|files| !files.is_empty());
    let open_resolver = staged_conflicts
        && matches!(
            result,
            Ok(git::ContinuePull::Pulled(
                git::PullResult::FastForward | git::PullResult::Merged
            ))
        );
    let landed = !staged_conflicts
        && matches!(
            result,
            Ok(git::ContinuePull::Pulled(
                git::PullResult::FastForward | git::PullResult::Merged
            ))
        );
    let settled = match result {
        Ok(git::ContinuePull::Current) => {
            reload.post_toast(adw::Toast::new(&super::sync_chain::sync_toast(
                repo_name,
                super::sync_chain::SyncToast::Current,
            )));
            true
        }
        Ok(git::ContinuePull::Pulled(git::PullResult::FastForward | git::PullResult::Merged))
            if staged_conflicts =>
        {
            false
        }
        Ok(git::ContinuePull::Pulled(git::PullResult::FastForward | git::PullResult::Merged)) => {
            reload.post_toast(adw::Toast::new(&super::sync_chain::sync_toast(
                repo_name,
                super::sync_chain::SyncToast::Pulled,
            )));
            true
        }
        Ok(
            git::ContinuePull::Pulled(git::PullResult::Conflicts) | git::ContinuePull::Conflicts,
        ) => {
            present_github_sync_conflicts(reload, path);
            false
        }
        Err(err) => {
            if github::github_catalog_pull_error_is_merge_in_progress(&err) {
                if !present_github_sync_merge_followup(reload, path) {
                    reload.post_toast(adw::Toast::new(&format!("Could not pull: {err}")));
                }
            } else if github::github_catalog_pull_error_is_dirty(&err) {
                present_github_sync_pull_dirty(reload, path);
            } else if !present_if_github_session_error(reload, &err) {
                reload.post_toast(adw::Toast::new(&format!("Could not pull: {err}")));
            }
            false
        }
    };
    if settled {
        note_github_sync_settled(reload, path);
    }
    if then_push && landed {
        super::sync_chain::push_after_pull(reload, path);
    }
    let opened = reload.opened_repo.borrow().clone();
    let open_here = opened.as_deref() == Some(path);
    if pull_finish_reloads_history(open_here) {
        reload_history_scope(path, reload);
        if settled {
            let status = reload.changes.last.borrow().clone();
            sync_github_publish_bar(reload, status.as_ref());
            sync_github_about_chrome(reload, super::library_picker::catalog_signed_in(reload));
        }
    }
    if open_resolver {
        super::open_followup::open_then(
            reload,
            path,
            super::open_followup::OpenFollowup::ResolveConflicts,
        );
    }
    refresh_catalog_pull_push_button(reload, path);
}

pub(crate) fn build_push_confirm_dialog(branch: &str, remote_name: &str) -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading(format!("Push {branch}?"))
        .body(format!(
            "Push the current local branch to {remote_name}. This is not a force push."
        ))
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("push", "Push");
    dialog.set_response_appearance("push", adw::ResponseAppearance::Suggested);
    apply_confirm_keys(&dialog, ConfirmDefault::Main("push"));
    dialog
}

#[allow(dead_code)]
pub(crate) fn present_push_confirm(
    reload: &HistoryReload,
    path: &std::path::Path,
    remotes: &[git::RemoteInfo],
    remote_name: &str,
    branch: &str,
) {
    let dialog = build_push_confirm_dialog(branch, remote_name);
    let path = path.to_path_buf();
    let remotes = remotes.to_vec();
    let remote_name = remote_name.to_string();
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "push" {
                    return;
                }
                execute_push(&reload, &path, &remotes, &remote_name, false);
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

pub(crate) fn build_push_pause_dialog(body: &str) -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading("Cannot push yet")
        .body(body)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("pull", "Pull");
    dialog.set_response_appearance("pull", adw::ResponseAppearance::Suggested);
    apply_confirm_keys(&dialog, ConfirmDefault::Main("pull"));
    dialog
}

pub(crate) fn present_push_pause(
    reload: &HistoryReload,
    path: &std::path::Path,
    remote_name: &str,
    readiness: &git::PushReadiness,
) {
    let head = readiness.head();
    let upstream = readiness.upstream();
    let origin_line = match upstream {
        Some(tip) => format!("{remote_name} is {} ({}).", tip.short_id(), tip.subject()),
        None => format!("{remote_name} has no tracking tip."),
    };
    let body = format!(
        "HEAD is {} ({}).\n{origin_line}\nPull to merge, then Push again. This is not a force push.",
        head.short_id(),
        head.subject()
    );
    let dialog = build_push_pause_dialog(&body);
    let path = path.to_path_buf();
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "pull" {
                    return;
                }
                // On a worker, through the linked-clone refresh and the
                // R9.4 chooser, like the Pull button.
                let remotes = git::list_remotes(&path).unwrap_or_default();
                run_github_sync_pull(&reload, &path, &remotes);
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

pub(crate) fn present_create_push_popup(reload: &HistoryReload) {
    let bar = gtk::ProgressBar::builder()
        .hexpand(true)
        .pulse_step(0.08)
        .build();
    bar.update_property(&[gtk::accessible::Property::Label("Upload progress")]);
    let status = gtk::Label::builder()
        .label("Checking repository name…")
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .build();
    let eta = gtk::Label::builder()
        .label("Estimating time…")
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .css_classes(["dim-label"])
        .build();
    let cancel_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let cancel = gtk::Button::builder()
        .label("Cancel")
        .halign(gtk::Align::Center)
        .css_classes(["file-versions-text"])
        .build();
    cancel.update_property(&[gtk::accessible::Property::Label("Cancel")]);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_margin_top(12);
    body.set_margin_bottom(12);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_valign(gtk::Align::Center);
    body.set_vexpand(true);
    body.append(&status);
    body.append(&bar);
    body.append(&eta);
    body.append(&cancel);
    // Fixed content area. Wider than the first progress window, tall enough
    // for the step line, bar, estimate, and Cancel. The body stays centered.
    let dialog = adw::Dialog::builder()
        .title(github::GITHUB_CATALOG_CREATE_PUSH)
        .content_width(540)
        .content_height(160)
        .follows_content_size(false)
        .can_close(true)
        .child(&body)
        .build();
    let flag = std::sync::Arc::clone(&cancel_flag);
    cancel.connect_clicked(clone!(
        #[strong]
        dialog,
        move |_| {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            dialog.force_close();
        }
    ));
    let flag = std::sync::Arc::clone(&cancel_flag);
    dialog.connect_closed(move |_| {
        flag.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    dialog.present(Some(&reload.overlay));
    *reload.create_push_popup.borrow_mut() = Some(super::session::CreatePushPopup {
        dialog,
        bar,
        status,
        eta,
        started: std::time::Instant::now(),
        cancel: cancel_flag,
    });
    super::files_changes::sync_github_publish_bar(reload, reload.changes.last.borrow().as_ref());
}

pub(crate) fn set_create_push_step(reload: &HistoryReload, label: &str) {
    let popup = reload.create_push_popup.borrow();
    let Some(popup) = popup.as_ref() else {
        return;
    };
    popup.status.set_label(label);
    popup.bar.pulse();
    popup.eta.set_label("Estimating time…");
}

fn paint_create_push_popup(reload: &HistoryReload, progress: git::PushProgress) {
    let popup = reload.create_push_popup.borrow();
    let Some(popup) = popup.as_ref() else {
        return;
    };
    let copy = git::push_progress_copy(progress);
    popup.status.set_label(&copy);
    let fraction = git::push_progress_fraction(progress);
    if progress.total == 0 {
        popup.bar.pulse();
        popup.eta.set_label("Estimating time…");
        return;
    }
    popup.bar.set_fraction(fraction);
    popup
        .eta
        .set_label(&git::clone_eta_copy(popup.started.elapsed(), fraction));
}

pub(crate) fn close_create_push_popup(reload: &HistoryReload) {
    if let Some(popup) = reload.create_push_popup.borrow_mut().take() {
        // force_close still runs after the user has already closed the window.
        popup.dialog.force_close();
    }
}

fn open_path_is(reload: &HistoryReload, path: &Path) -> bool {
    let opened = reload.opened_repo.borrow().clone();
    opened
        .as_deref()
        .is_some_and(|open| super::library_picker::catalog_same_path(open, path))
}

fn shown_panel_path(panel: &super::repo_panel::RepoPanelChrome) -> Option<PathBuf> {
    let target = panel.target.borrow().clone();
    match target {
        Some(super::repo_panel::RepoPanelTarget::Path(path)) => Some(path),
        _ => None,
    }
}

fn transfer_kinds() -> &'static [super::repo_busy::BusyKind] {
    use super::repo_busy::BusyKind;
    &[BusyKind::Pulling, BusyKind::Pushing, BusyKind::Creating]
}

fn path_transfer_pending(reload: &HistoryReload, path: &Path) -> bool {
    let kind = reload.repo_busy.kind(path);
    kind.is_some_and(|kind| transfer_kinds().contains(&kind))
        && !reload.repo_busy.is_determinate(path)
}

/// Determinate transfer bar. `done` and `overall` are file counts.
pub(crate) fn paint_transfer_count(
    reload: &HistoryReload,
    path: &Path,
    text: &str,
    done: usize,
    overall: usize,
) {
    reload.repo_busy.mark_determinate(path);
    let fraction = git::source_update_fraction(done, overall);
    for_each_transfer_bar(reload, path, |bar| {
        bar.set_visible(true);
        bar.set_fraction(fraction);
        bar.set_text(Some(text));
    });
}

pub(crate) fn begin_push_progress(
    reload: &HistoryReload,
    path: &Path,
    text: &str,
    on_button: bool,
) {
    if open_path_is(reload, path) {
        reload.push.set_enabled(false);
        reload.github_home.publish_push.set_sensitive(false);
    }
    if on_button {
        paint_push_button_copy(reload, path, text);
        for_each_transfer_bar(reload, path, |bar| {
            bar.set_visible(false);
            bar.set_fraction(0.0);
        });
    } else {
        for_each_transfer_bar(reload, path, |bar| {
            bar.set_fraction(0.0);
            bar.set_text(Some(text));
            bar.set_visible(true);
            bar.pulse();
        });
    }
    ensure_push_pulse(reload);
}

/// Count on the inactive Push button. The separate bar stays hidden.
fn paint_push_button_copy(reload: &HistoryReload, path: &Path, text: &str) {
    if open_path_is(reload, path) {
        let button = &reload.github_home.publish_push;
        button.set_label(text);
        button.set_sensitive(false);
        button.remove_css_class("suggested-action");
        button.update_property(&[gtk::accessible::Property::Label(text)]);
    }
    let Some(pane) = reload.github_catalog_pane.borrow().clone() else {
        return;
    };
    let shown = shown_panel_path(&pane.panel);
    if !shown
        .as_deref()
        .is_some_and(|shown| super::library_picker::catalog_same_path(shown, path))
    {
        return;
    }
    if !pane.panel.primary.is_visible() {
        return;
    }
    pane.panel.primary.set_label(text);
    pane.panel.primary.set_sensitive(false);
    pane.panel.primary.remove_css_class("suggested-action");
    pane.panel
        .primary
        .update_property(&[gtk::accessible::Property::Label(text)]);
}

fn restore_catalog_push_button(reload: &HistoryReload, path: &Path) {
    if !super::library_picker::center_shows_path(reload, path) {
        return;
    }
    refresh_catalog_pull_push_button(reload, path);
}

fn stop_push_pulse(reload: &HistoryReload) {
    if let Some(id) = reload.push_pulse.borrow_mut().take() {
        id.remove();
    }
}

pub(crate) fn ensure_push_pulse(reload: &HistoryReload) {
    if reload.push_pulse.borrow().is_some() {
        return;
    }
    let pulse = glib::timeout_add_local(
        std::time::Duration::from_millis(100),
        clone!(
            #[strong]
            reload,
            move || {
                if !reload.repo_busy.any(transfer_kinds()) {
                    // Break removes this source. Drop the id so a later stop does not remove it again.
                    reload.push_pulse.borrow_mut().take();
                    return glib::ControlFlow::Break;
                }
                pulse_transfer_bars(&reload);
                glib::ControlFlow::Continue
            }
        ),
    );
    *reload.push_pulse.borrow_mut() = Some(pulse);
}

fn pulse_transfer_bars(reload: &HistoryReload) {
    let opened = reload.opened_repo.borrow().clone();
    if let Some(path) = opened.as_deref() {
        if path_transfer_pending(reload, path) {
            let bar = &reload.github_home.publish_progress;
            if bar.is_visible() {
                bar.pulse();
            }
        }
    }
    if let Some(pane) = reload.github_catalog_pane.borrow().clone() {
        let shown = shown_panel_path(&pane.panel);
        if let Some(path) = shown.as_deref() {
            if path_transfer_pending(reload, path) && pane.panel.progress.is_visible() {
                pane.panel.progress.pulse();
            }
        }
    }
    if reload.repo_busy.has_indeterminate(transfer_kinds()) {
        if let Some(popup) = reload.create_push_popup.borrow().as_ref() {
            popup.bar.pulse();
        }
    }
}

fn for_each_transfer_bar(
    reload: &HistoryReload,
    path: &Path,
    mut paint: impl FnMut(&gtk::ProgressBar),
) {
    if open_path_is(reload, path) {
        paint(&reload.github_home.publish_progress);
    }
    if let Some(pane) = reload.github_catalog_pane.borrow().clone() {
        let shown = shown_panel_path(&pane.panel);
        if shown
            .as_deref()
            .is_some_and(|shown| super::library_picker::catalog_same_path(shown, path))
        {
            paint(&pane.panel.progress);
        }
    }
}

fn apply_push_progress(
    reload: &HistoryReload,
    path: &Path,
    progress: git::PushProgress,
    popup: bool,
) {
    paint_push_button_copy(reload, path, &git::push_progress_button_copy(progress));
    if progress.total == 0 {
        if popup {
            paint_create_push_popup(reload, progress);
        }
        return;
    }
    reload.repo_busy.mark_determinate(path);
    if popup {
        paint_create_push_popup(reload, progress);
    }
}

pub(crate) fn finish_push_progress(reload: &HistoryReload, path: &Path, popup: bool) {
    for_each_transfer_bar(reload, path, |bar| {
        bar.set_visible(false);
        bar.set_fraction(0.0);
        bar.set_text(None);
    });
    if open_path_is(reload, path) && !reload.repo_busy.is_busy(path) {
        reload.push.set_enabled(true);
    }
    if open_path_is(reload, path) {
        let status = reload.changes.last.borrow().clone();
        sync_github_publish_bar(reload, status.as_ref());
    }
    if !reload.repo_busy.any(transfer_kinds()) {
        stop_push_pulse(reload);
    }
    if popup {
        close_create_push_popup(reload);
    }
    restore_catalog_push_button(reload, path);
    super::archive_auto::note_archive_hold_cleared(reload);
}

pub(crate) fn execute_push(
    reload: &HistoryReload,
    path: &std::path::Path,
    remotes: &[git::RemoteInfo],
    remote_name: &str,
    popup: bool,
) {
    if super::repo_busy::refuse_if_busy(reload, path) {
        return;
    }
    let url_for_auth = remotes
        .iter()
        .find(|remote| remote.name == remote_name)
        .map(|remote| remote.url.clone())
        .unwrap_or_default();
    if github_https_session_is_corrupt(&url_for_auth) {
        if popup {
            close_create_push_popup(reload);
        }
        super::github_auth::present_github_session_invalid(
            reload,
            github::AccountChrome::GITHUB_SESSION_INVALID_TOAST,
        );
        super::center_panel::paint_center_selection(reload);
        return;
    }
    let guard = match reload
        .repo_busy
        .begin(path, super::repo_busy::BusyKind::Pushing)
    {
        Ok(guard) => guard,
        Err(kind) => {
            let name = recents::basename_label(path);
            reload.post_toast(adw::Toast::new(&super::repo_busy::busy_refusal(
                &name, kind,
            )));
            if popup {
                close_create_push_popup(reload);
            }
            super::center_panel::paint_center_selection(reload);
            return;
        }
    };
    if popup && reload.create_push_popup.borrow().is_none() {
        present_create_push_popup(reload);
    }
    if popup {
        set_create_push_step(reload, "Pushing…");
    }
    let cancel = if popup {
        let popup = reload.create_push_popup.borrow();
        popup
            .as_ref()
            .map(|popup| std::sync::Arc::clone(&popup.cancel))
    } else {
        None
    };
    let cancel_flag = cancel.clone();
    let worker_url = url_for_auth.clone();
    let path = path.to_path_buf();
    let watched = path.clone();
    let repo_name = recents::basename_label(&path);
    let (progress_tx, progress_rx) = std::sync::mpsc::channel();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    begin_push_progress(reload, &path, "Pushing…", true);
    std::thread::spawn(move || {
        let result = run_with_github_https_auth(
            &worker_url,
            github::GithubNetworkReason::UserConfirm,
            |auth| {
                crate::worktree::push_guard::push_current_branch_guarded(
                    &path,
                    auth,
                    Some(&progress_tx),
                    cancel.as_deref(),
                )
                .map_err(|err| err.to_string())
            },
        )
        .map_err(|err| github_https_failure_text(&err));
        drop(progress_tx);
        let _ = done_tx.send((path, result));
    });
    let progress_rx = Rc::new(RefCell::new(progress_rx));
    let done_rx = Rc::new(RefCell::new(done_rx));
    let mut guard = Some(guard);
    glib::timeout_add_local(
        std::time::Duration::from_millis(50),
        clone!(
            #[strong]
            reload,
            #[strong]
            url_for_auth,
            move || {
                while let Ok(progress) = progress_rx.borrow_mut().try_recv() {
                    apply_push_progress(&reload, &watched, progress, popup);
                }
                match done_rx.borrow_mut().try_recv() {
                    Ok((path, result)) => {
                        while let Ok(progress) = progress_rx.borrow_mut().try_recv() {
                            apply_push_progress(&reload, &path, progress, popup);
                        }
                        let user_cancelled = cancel_flag
                            .as_ref()
                            .is_some_and(|flag| flag.load(std::sync::atomic::Ordering::SeqCst));
                        guard.take();
                        finish_push_progress(&reload, &path, popup);
                        match result {
                            Ok((remote, dst)) if !user_cancelled => {
                                reload.post_toast(adw::Toast::new(&super::sync_chain::sync_toast(
                                    &repo_name,
                                    super::sync_chain::SyncToast::Pushed {
                                        remote: &remote,
                                        dst: &dst,
                                    },
                                )));
                                super::archive_auto::schedule_archive_after(
                                    &reload,
                                    &path,
                                    crate::library::archive_write::AutoArchiveKind::Push,
                                );
                                settle_sync_facts(&reload, &path);
                                if open_path_is(&reload, &path) {
                                    reload_history_scope(&path, &reload);
                                    let status = reload.changes.last.borrow().clone();
                                    sync_github_publish_bar(&reload, status.as_ref());
                                }
                                refresh_catalog_pull_push_button(&reload, &path);
                            }
                            Ok(_) => {
                                super::center_panel::paint_center_selection(&reload);
                                reload.post_toast(adw::Toast::new("Upload cancelled."));
                            }
                            Err(_err) if user_cancelled => {
                                super::center_panel::paint_center_selection(&reload);
                                reload.post_toast(adw::Toast::new("Upload cancelled."));
                            }
                            Err(err) => {
                                super::center_panel::paint_center_selection(&reload);
                                report_github_transport_error(&reload, &url_for_auth, &err, "push")
                            }
                        }
                        glib::ControlFlow::Break
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        guard.take();
                        finish_push_progress(&reload, &watched, popup);
                        glib::ControlFlow::Break
                    }
                }
            }
        ),
    );
}

pub(crate) fn load_history(path: &Path, reload: &HistoryReload) {
    let _ = load_history_then(path, reload, None);
}

/// Open `path`. When unsaved edits park the open, `then` rides on that leave.
///
/// Returns `then` when this call finished the open itself. A background read
/// returns `None` and runs `then` only if that open is still current when it
/// finishes. The leave prompt's own handler runs it when the user saves or discards.
pub(crate) fn load_history_then(
    path: &Path,
    reload: &HistoryReload,
    then: Option<super::open_followup::OpenFollowup>,
) -> Option<super::open_followup::OpenFollowup> {
    let leaving = editor_needs_leave(reload);
    let opened_now = reload.opened_repo.borrow().clone();
    let switching = leaving && opened_now.as_ref().is_some_and(|open| open != path);
    if switching {
        stash_open_followup(reload, then);
        request_leave_editor(
            reload,
            PendingLeave::OpenRepo {
                path: path.to_path_buf(),
                then,
            },
        );
        let opened_after = reload.opened_repo.borrow().clone();
        if opened_after == opened_now {
            let _ = take_open_followup(reload);
        }
        return None;
    }
    let path = match git::resolve_git_worktree(path) {
        Ok(path) => path,
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!(
                "Could not open repository: {err}"
            )));
            return then;
        }
    };
    let repos = reload.github_repos.borrow().clone();
    if let Err(err) = crate::worktree::clone_record::adopt_pushable_clone(&path, &repos) {
        reload.post_toast(adw::Toast::new(&format!(
            "Could not open {} for commits: {err}",
            recents::basename_label(&path)
        )));
    }
    let carried = take_open_followup(reload).or(then);
    let previous = reload.opened_repo.borrow().clone();
    let isolate = workdir::repo_view_should_isolate(previous.as_deref(), &path);
    let need_history =
        workdir::history_rows_needed(reload.repo_views.borrow().get(&path).map(|view| view.tab));
    if isolate {
        if let Some(prev) = previous.as_ref() {
            capture_repo_view(reload, prev);
        }
    }
    if previous.as_deref() != Some(path.as_path()) {
        if let Some(previous) = previous.as_ref() {
            super::library_picker::cancel_pull_check_for_path(reload, previous);
        }
        crate::host::linux::common::ui::compress_job::stop_quiet(reload);
        reload.changes.venv_cache.borrow_mut().clear();
    }
    *reload.opened_repo.borrow_mut() = Some(path.clone());
    super::history_list::sync_history_depth(reload);
    sync_library_open_sessions(reload);
    if crate::settings::pin_root_readme(reload.settings.as_ref()) {
        let _ = crate::editor::ensure_root_readme_pin(&path);
    }
    pane::tools_session_touch(&mut reload.tools_session_mru.borrow_mut(), &path);
    if isolate {
        reset_repo_view(reload);
    }
    reload.preview.show_none();
    if let Some(settings) = reload.settings.as_ref() {
        if let Err(err) = crate::host::linux::common::library::remember(Some(settings), &path) {
            reload.post_toast(adw::Toast::new(&err.to_string()));
        }
    }
    reload.path_button.set_active(false);
    update_path_button(reload);
    if workdir::session_switch_rebuilds_library(isolate, reload.picker_open.get()) {
        reload.library_monitors.borrow_mut().clear();
        refresh_recent_ui(reload);
    }
    reload.stack.set_visible_child_name("open");
    show_open_load_bar(reload);
    let gen = bump_open_generation(reload);
    super::history_list::cancel_history_walk(reload);
    reload
        .history_gen
        .set(reload.history_gen.get().wrapping_add(1));
    reload.history_inflight.set(false);
    reload
        .changes
        .line_stat_gen
        .set(reload.changes.line_stat_gen.get().wrapping_add(1));
    let line_stat_poll = reload.changes.line_stat_poll.borrow_mut().take();
    if let Some(id) = line_stat_poll {
        id.remove();
    }
    invalidate_live_status(reload);
    let files_timer = reload.files_debounce.borrow_mut().take();
    if let Some(id) = files_timer {
        id.remove();
    }
    let local_timer = reload.debounce.borrow_mut().take();
    if let Some(id) = local_timer {
        id.remove();
    }
    reload.files_pending.borrow_mut().clear();
    #[cfg(test)]
    if !open_is_held(reload) {
        let excludes = cached_git_excludes_path(reload);
        let expanded = saved_open_expanded(reload, &path);
        let finished = read_repository_open(
            &path,
            None,
            previous,
            isolate,
            need_history,
            carried,
            excludes,
            &expanded,
        );
        let opened = apply_finished_open(reload, gen, finished, false);
        return opened.then_some(carried).flatten();
    }
    schedule_repository_read(reload, gen, path, previous, isolate, need_history, carried);
    None
}

fn show_open_load_bar(reload: &HistoryReload) {
    reload.load_bar.set_fraction(0.0);
    reload.load_bar.set_opacity(1.0);
    reload.load_bar.set_visible(true);
    reload.load_bar.pulse();
}

fn hide_open_load_bar(reload: &HistoryReload) {
    reload.load_bar.set_opacity(0.0);
    reload.load_bar.set_visible(false);
    reload.load_bar.set_fraction(0.0);
}

const OPEN_FOLLOWUP: &str = "gm-open-followup";

fn stash_open_followup(reload: &HistoryReload, then: Option<super::open_followup::OpenFollowup>) {
    let Some(then) = then else {
        return;
    };
    unsafe {
        reload.stack.set_data(OPEN_FOLLOWUP, then);
    }
}

fn take_open_followup(reload: &HistoryReload) -> Option<super::open_followup::OpenFollowup> {
    unsafe { reload.stack.steal_data(OPEN_FOLLOWUP) }
}

fn schedule_repository_read(
    reload: &HistoryReload,
    gen: u64,
    path: PathBuf,
    previous: Option<PathBuf>,
    isolate: bool,
    need_history: bool,
    then: Option<super::open_followup::OpenFollowup>,
) {
    #[cfg(test)]
    let hold = Some(open_hold(reload));
    #[cfg(test)]
    open_hold(reload)
        .status_entered
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let excludes = cached_git_excludes_path(reload);
    let expanded = saved_open_expanded(reload, &path);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let finished = read_repository_open(
            &path,
            #[cfg(test)]
            hold,
            previous,
            isolate,
            need_history,
            then,
            excludes,
            &expanded,
        );
        let _ = tx.send(finished);
    });
    let queued = reload.clone();
    glib::timeout_add_local(Duration::from_millis(50), move || match rx.try_recv() {
        Ok(finished) => {
            let _opened = apply_finished_open(&queued, gen, finished, true);
            glib::ControlFlow::Break
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(std::sync::mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
    });
}

fn read_repository_open(
    path: &Path,
    #[cfg(test)] hold: Option<Arc<OpenHold>>,
    previous: Option<PathBuf>,
    isolate: bool,
    need_history: bool,
    then: Option<super::open_followup::OpenFollowup>,
    excludes: Option<crate::worktree::ignore::GlobalIgnoreFile>,
    expanded: &HashSet<PathBuf>,
) -> FinishedOpen {
    #[cfg(test)]
    if let Some(gate) = hold.as_ref() {
        let mut flag = gate.hold.lock().expect("open hold");
        while *flag {
            flag = gate.cv.wait(flag).expect("open hold");
        }
    }
    let (branches, branch_error) = match git::load_local_branches(path) {
        Ok(branches) => (branches, None),
        Err(err) => (Vec::new(), Some(err.to_string())),
    };
    #[cfg(test)]
    if let Some(gate) = hold.as_ref() {
        gate.status_entered
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }
    if branch_error.is_none() {
        let _ = crate::worktree::mgr_track::sync(path);
    }
    let mut status = if branch_error.is_none() {
        git::load_status(path).ok()
    } else {
        None
    };
    if let Some(found) = status.as_mut() {
        stamp_status_disk(path, found);
    }
    let selected = git::open_branch_name(status.as_ref(), &branches).map(str::to_owned);
    let watch = if branch_error.is_none() {
        discover_watch_plan(path)
    } else {
        None
    };
    if branch_error.is_none() {
        let _ = crate::worktree::data::ensure_user_pockets(path);
    }
    let (stashes, stash_error, root_rows, root_error, ignore) = if branch_error.is_none() {
        open_tree_snapshot(path, excludes.as_ref(), expanded)
    } else {
        (Vec::new(), None, Vec::new(), None, None)
    };
    FinishedOpen {
        path: path.to_path_buf(),
        branches,
        status,
        selected,
        previous,
        isolate,
        need_history,
        branch_error,
        watch,
        then,
        stashes,
        stash_error,
        root_rows,
        root_error,
        ignore,
    }
}

/// Expanded paths saved for `path`. An absent view is an empty set.
fn saved_open_expanded(reload: &HistoryReload, path: &Path) -> HashSet<PathBuf> {
    let views = reload.repo_views.borrow();
    match views.get(path) {
        Some(view) => view.expanded.iter().cloned().collect(),
        None => HashSet::new(),
    }
}

/// Stashes, the visible file rows, and the ignore snapshot. Runs on the open worker.
fn open_tree_snapshot(
    path: &Path,
    excludes: Option<&crate::worktree::ignore::GlobalIgnoreFile>,
    expanded: &HashSet<PathBuf>,
) -> (
    Vec<git::StashEntry>,
    Option<String>,
    Vec<workdir::VisibleRow>,
    Option<String>,
    Option<crate::worktree::ignore::IgnoreSet>,
) {
    let (stashes, stash_error) = match git::list_stashes(path) {
        Ok(entries) => (entries, None),
        Err(err) => (Vec::new(), Some(err.to_string())),
    };
    let (root_rows, root_error) = match workdir::flatten_visible(path, expanded) {
        Ok(rows) => (rows, None),
        Err(err) => (Vec::new(), Some(err.to_string())),
    };
    let ignore = git::open_repository(path).ok().map(|repo| match excludes {
        Some(file) => crate::worktree::ignore::IgnoreSet::from_repo_with(&repo, Some(file)),
        None => crate::worktree::ignore::IgnoreSet::from_repo(&repo),
    });
    (stashes, stash_error, root_rows, root_error, ignore)
}

const OPEN_GEN: &str = "gm-open-gen";

fn open_generation(reload: &HistoryReload) -> u64 {
    unsafe { reload.stack.data::<u64>(OPEN_GEN) }
        .map(|ptr| unsafe { *ptr.as_ref() })
        .unwrap_or(0)
}

fn set_open_generation(reload: &HistoryReload, gen: u64) {
    unsafe {
        reload.stack.set_data(OPEN_GEN, gen);
    }
}

fn bump_open_generation(reload: &HistoryReload) -> u64 {
    let next = open_generation(reload).saturating_add(1);
    set_open_generation(reload, next);
    next
}

#[cfg(test)]
const OPEN_HOLD: &str = "gm-open-hold";

#[cfg(test)]
struct OpenHold {
    hold: std::sync::Mutex<bool>,
    cv: std::sync::Condvar,
    status_entered: std::sync::atomic::AtomicBool,
}

#[cfg(test)]
fn open_hold(reload: &HistoryReload) -> Arc<OpenHold> {
    if let Some(ptr) = unsafe { reload.stack.data::<Arc<OpenHold>>(OPEN_HOLD) } {
        return unsafe { ptr.as_ref() }.clone();
    }
    let created = Arc::new(OpenHold {
        hold: std::sync::Mutex::new(false),
        cv: std::sync::Condvar::new(),
        status_entered: std::sync::atomic::AtomicBool::new(false),
    });
    unsafe {
        reload.stack.set_data(OPEN_HOLD, Arc::clone(&created));
    }
    created
}

#[cfg(test)]
fn open_is_held(reload: &HistoryReload) -> bool {
    *open_hold(reload).hold.lock().expect("open hold")
}

#[cfg(test)]
fn hold_open_runs(reload: &HistoryReload, hold: bool) {
    let gate = open_hold(reload);
    let mut flag = gate.hold.lock().expect("open hold");
    *flag = hold;
    if !hold {
        gate.cv.notify_all();
    }
}

#[cfg(test)]
fn open_status_entered(reload: &HistoryReload) -> bool {
    open_hold(reload)
        .status_entered
        .load(std::sync::atomic::Ordering::SeqCst)
}

#[cfg(test)]
struct ReleaseOpenHold(Arc<OpenHold>);

#[cfg(test)]
impl Drop for ReleaseOpenHold {
    fn drop(&mut self) {
        let mut flag = self.0.hold.lock().expect("open hold");
        *flag = false;
        self.0.cv.notify_all();
    }
}

const OPEN_PAINT: &str = "gm-open-paint";

struct OpenPaint {
    stashes: RefCell<Vec<git::StashEntry>>,
    stash_error: RefCell<Option<String>>,
    root_rows: RefCell<Vec<workdir::VisibleRow>>,
    active: Cell<bool>,
    stashes_taken: Cell<bool>,
}

fn store_open_paint(reload: &HistoryReload, finished: &mut FinishedOpen) {
    let stashes = std::mem::take(&mut finished.stashes);
    let stash_error = finished.stash_error.take();
    let root_rows = std::mem::take(&mut finished.root_rows);
    let paint = OpenPaint {
        stashes: RefCell::new(stashes),
        stash_error: RefCell::new(stash_error),
        root_rows: RefCell::new(root_rows),
        active: Cell::new(true),
        stashes_taken: Cell::new(false),
    };
    unsafe {
        reload.stack.set_data(OPEN_PAINT, paint);
    }
}

fn clear_open_paint(reload: &HistoryReload) {
    let taken: Option<OpenPaint> = unsafe { reload.stack.steal_data(OPEN_PAINT) };
    drop(taken);
}

struct EndOpenPaint<'a>(&'a HistoryReload);

impl Drop for EndOpenPaint<'_> {
    fn drop(&mut self) {
        clear_open_paint(self.0);
    }
}

/// Stash rows captured by the open worker. `None` means this is not that paint.
pub(crate) fn take_open_stashes(
    reload: &HistoryReload,
) -> Option<(Vec<git::StashEntry>, Option<String>)> {
    let ptr = unsafe { reload.stack.data::<OpenPaint>(OPEN_PAINT) }?;
    let paint = unsafe { ptr.as_ref() };
    if !paint.active.get() {
        return None;
    }
    if paint.stashes_taken.replace(true) {
        return Some((Vec::new(), None));
    }
    let entries = {
        let mut stashes = paint.stashes.borrow_mut();
        std::mem::take(&mut *stashes)
    };
    let error = {
        let mut stash_error = paint.stash_error.borrow_mut();
        stash_error.take()
    };
    Some((entries, error))
}

/// Visible rows captured by the open worker. `None` means this is not that paint.
pub(crate) fn supplied_open_root_rows(reload: &HistoryReload) -> Option<Vec<workdir::VisibleRow>> {
    let ptr = unsafe { reload.stack.data::<OpenPaint>(OPEN_PAINT) }?;
    let paint = unsafe { ptr.as_ref() };
    if !paint.active.get() {
        return None;
    }
    let rows = {
        let borrowed = paint.root_rows.borrow();
        borrowed.clone()
    };
    Some(rows)
}

struct FinishedOpen {
    path: PathBuf,
    branches: Vec<git::BranchInfo>,
    status: Option<git::WorktreeStatus>,
    selected: Option<String>,
    previous: Option<PathBuf>,
    isolate: bool,
    need_history: bool,
    branch_error: Option<String>,
    watch: Option<WatchPlan>,
    then: Option<super::open_followup::OpenFollowup>,
    stashes: Vec<git::StashEntry>,
    stash_error: Option<String>,
    root_rows: Vec<workdir::VisibleRow>,
    root_error: Option<String>,
    ignore: Option<crate::worktree::ignore::IgnoreSet>,
}

fn open_still_current(reload: &HistoryReload, gen: u64, path: &Path) -> bool {
    gen == open_generation(reload) && reload.opened_repo.borrow().as_deref() == Some(path)
}

/// Apply one finished repository read on the UI thread.
///
/// `gen` names the open that started the read. A generation that is no longer
/// the one on screen does not restore the view and does not replace monitors.
fn apply_finished_open(
    reload: &HistoryReload,
    gen: u64,
    mut finished: FinishedOpen,
    run_followup: bool,
) -> bool {
    if !open_still_current(reload, gen, &finished.path) {
        return false;
    }
    if let Some(err) = finished.branch_error.as_deref() {
        reload.post_toast(adw::Toast::new(&format!(
            "Could not open repository: {err}"
        )));
        install_repo_watch(reload, &finished.path, None);
        hide_open_load_bar(reload);
        return false;
    }
    fill_branch_dropdown(&finished.branches, finished.selected.as_deref(), reload);
    if finished.need_history {
        request_history_page(reload, None, true);
    } else {
        replace_rows(&[], reload);
        reload.history_ready.set(false);
    }
    reload.stack.set_visible_child_name("open");
    sync_repo_chrome(reload);
    if let Some(plan) = finished.watch.as_ref() {
        install_repo_watch(reload, &finished.path, Some(plan));
    } else {
        start_repo_watch(reload, &finished.path);
    }
    if let Some(err) = finished.root_error.as_deref() {
        reload.post_toast(adw::Toast::new(&format!("Could not list files: {err}")));
    }
    if let Some(set) = finished.ignore.take() {
        let set = Rc::new(set);
        *reload.ignore_set.borrow_mut() = Some(set);
    }
    reload.pending_status.replace(finished.status.clone());
    {
        store_open_paint(reload, &mut finished);
        let _end_paint = EndOpenPaint(reload);
        let mode = finished
            .status
            .as_ref()
            .map(git::WorktreeStatus::default_sidebar_mode)
            .unwrap_or(git::SidebarMode::Changes);
        apply_sidebar_mode(reload, mode, SidebarModeReason::OpenRepo);
        if finished.isolate || finished.previous.is_none() {
            restore_repo_view(reload, &finished.path);
        }
    }
    sync_tools_tabs_on_repo_change(reload, finished.previous.as_deref(), &finished.path);
    maybe_auto_open_tools_when_wide(reload);
    schedule_repo_icon_readme(reload, &finished.path);
    super::archive_auto::note_archive_activity(reload);
    hide_open_load_bar(reload);
    if run_followup {
        if let Some(followup) = finished.then {
            super::open_followup::after_pending_open(reload, &finished.path, Some(followup));
        }
    }
    true
}

pub(crate) fn reload_history_scope(path: &Path, reload: &HistoryReload) {
    if reload.history_ready.get() || reload.history_inflight.get() {
        if !stash_review_holds_preview(reload) {
            reload.preview.show_none();
        }
        let _ = path;
        request_history_refresh(reload);
    }
    request_live_status(reload);
    refresh_conflicts(reload);
}

/// Body under **Commit to {branch}?** The composer and the lists already show the files and the message.
#[must_use]
pub(crate) fn confirm_commit_body() -> &'static str {
    "This writes the index and moves the branch. It cannot be undone from Git Manager."
}

pub(crate) fn confirm_commit(reload: &HistoryReload) {
    if let Some(notice) =
        crate::library::archive_write::archive_hold_notice(reload.editor.editing_frozen())
    {
        reload.post_toast(adw::Toast::new(notice));
        return;
    }
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let status = match git::load_status(&path) {
        Ok(status) => status,
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!("Could not list changes: {err}")));
            return;
        }
    };
    if status.has_conflicts() {
        reload.post_toast(adw::Toast::new(
            "Index has conflicts. Resolve them before committing.",
        ));
        return;
    }
    if status.detached {
        reload.post_toast(adw::Toast::new("Cannot commit on a detached HEAD."));
        return;
    }
    let message = commit_message(reload);
    let (subject, _) = git::split_commit_message(&message);
    if subject.is_empty() {
        reload.post_toast(adw::Toast::new("Enter a commit subject."));
        return;
    }
    let branch = status.branch.clone().unwrap_or_else(|| "HEAD".to_string());
    let merging = git::merge_in_progress(&path).unwrap_or(false);
    let heading = if status.unborn {
        "Create the first commit?".to_string()
    } else {
        format!("Commit to {branch}?")
    };
    let body = confirm_commit_body();
    let dialog = adw::AlertDialog::builder()
        .heading(&heading)
        .body(body)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("commit", "Commit");
    dialog.set_response_appearance("commit", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("commit"));
    dialog.set_close_response("cancel");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "commit" {
                    return;
                }
                with_worktree_git_identity(
                    &reload,
                    &path,
                    "Could not commit",
                    clone!(
                        #[strong]
                        reload,
                        #[strong]
                        path,
                        #[strong]
                        message,
                        move || {
                if !save_editor_file(&reload) {
                    return;
                }
                match git::commit_index(&path, &message) {
                    Ok(id) => {
                        match git::load_commit_files(&path, &id) {
                            Ok(files) => {
                                let mut undo_paths = Vec::new();
                                for file in files {
                                    if file.path != "(unknown)" {
                                        undo_paths.push(PathBuf::from(&file.path));
                                    }
                                    if let Some(old) = file.old_path {
                                        if old != file.path {
                                            undo_paths.push(PathBuf::from(old));
                                        }
                                    }
                                }
                                reload.editor.drop_committed_undo(&undo_paths);
                            }
                            Err(err) => {
                                reload.post_toast(adw::Toast::new(&format!(
                                    "Could not list commit files: {err}"
                                )));
                            }
                        }
                        reload
                            .post_toast(adw::Toast::new("Created a local commit."));
                        reload.changes.subject.buffer().set_text("");
                        reload.changes.body.buffer().set_text("");
                        refresh_changes(&reload);
                        deselect_change_file_preview(&reload);
                        super::archive_auto::schedule_archive_after(
                            &reload,
                            &path,
                            crate::library::archive_write::AutoArchiveKind::Commit,
                        );
                        super::archive_auto::note_archive_activity(&reload);
                        reload_history_scope(&path, &reload);
                        if merging {
                            resume_pull_after_merge_commit(&reload, &path);
                        }
                    }
                    Err(err) => {
                        let text = err.message().to_string();
                        let toast = if text.contains("config") || text.contains("signature") {
                            format!("Could not commit: {err}. Set user.name and user.email in Git.")
                        } else {
                            format!("Could not commit: {err}")
                        };
                        reload.post_toast(adw::Toast::new(&toast));
                    }
                }
                        }
                    ),
                );
            }
        ),
    );
    dialog.present(Some(&reload.changes.commit));
}

#[cfg(test)]
mod live_status_tests {
    use std::path::Path;

    use super::super::files_changes::{
        change_row_path, changes_repaint_count, reset_changes_repaint_count,
    };
    use super::super::repo_busy::BusyKind;
    use super::*;

    #[test]
    fn status_poll_delay_follows_focus_and_pauses_when_hidden() {
        assert_eq!(
            status_poll_delay(true, true, false),
            Some(STATUS_POLL_FOCUSED)
        );
        assert_eq!(status_poll_delay(false, true, false), None);
        assert_eq!(STATUS_POLL_FOCUSED.as_secs(), 2);
        assert_eq!(STATUS_POLL_BLURRED.as_secs(), 5);
        assert!(status_poll_delay(true, false, false).is_none());
        assert!(status_poll_delay(false, false, false).is_none());
        assert!(status_poll_delay(true, true, true).is_none());
        assert!(status_poll_delay(false, true, true).is_none());
    }

    fn init_repo(dir: &Path) -> git2::Repository {
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        let repo = git2::Repository::init_opts(dir, &opts).expect("init");
        let mut config = repo.config().expect("config");
        config.set_str("user.name", "Tester").expect("name");
        config
            .set_str("user.email", "tester@invalid")
            .expect("email");
        repo
    }

    fn commit_keep(repo: &git2::Repository) {
        let work = repo.workdir().expect("worktree");
        std::fs::create_dir(work.join("nested")).expect("nested");
        std::fs::write(work.join("nested").join("keep.txt"), "keep\n").expect("keep");
        let mut index = repo.index().expect("index");
        index.add_path(Path::new("nested/keep.txt")).expect("add");
        index.write().expect("index write");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = git2::Signature::now("Tester", "tester@invalid").expect("sig");
        repo.commit(Some("HEAD"), &sig, &sig, "keep", &tree, &[])
            .expect("commit");
    }

    /// A user-owned `.git-mgr/data/README.md`, committed, so the open-time
    /// icon README write keeps it and status does not change.
    fn commit_user_mgr_readme(repo: &git2::Repository) {
        let work = repo.workdir().expect("worktree");
        let data = work.join(".git-mgr").join("data");
        std::fs::create_dir_all(&data).expect("data");
        std::fs::write(data.join("README.md"), "# Notes\n").expect("readme");
        let mut index = repo.index().expect("index");
        index
            .add_path(Path::new(".git-mgr/data/README.md"))
            .expect("add");
        index.write().expect("index write");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = git2::Signature::now("Tester", "tester@invalid").expect("sig");
        let parent = repo.head().expect("head").peel_to_commit().expect("parent");
        repo.commit(Some("HEAD"), &sig, &sig, "readme", &tree, &[&parent])
            .expect("commit");
    }

    fn host_window(reload: &HistoryReload) -> gtk::Window {
        reload
            .overlay
            .root()
            .expect("root")
            .downcast::<gtk::Window>()
            .expect("window")
    }

    /// `None` when no window manager will move focus off `window`.
    fn blur_window(window: &gtk::Window) -> Option<gtk::Window> {
        let other = gtk::Window::new();
        other.set_default_size(480, 320);
        other.present();
        crate::test_support::track_window(&other);
        window.set_can_focus(false);
        let watch = window.clone();
        let hold = other.clone();
        let blurred = crate::test_support::try_pump_until_for(2_000, move || {
            if watch.is_active() {
                hold.present();
            }
            !watch.is_active()
        });
        blurred.then_some(other)
    }

    fn unstaged_has(reload: &HistoryReload, rel: &str) -> bool {
        let mut index = 0;
        while let Some(row) = reload.changes.unstaged.row_at_index(index) {
            if change_row_path(&row).as_deref() == Some(rel) {
                return true;
            }
            index += 1;
        }
        false
    }

    struct ReleaseHold(Arc<super::super::session::StatusGate>);

    impl Drop for ReleaseHold {
        fn drop(&mut self) {
            let mut flag = self.0.hold.lock().expect("status hold");
            *flag = false;
            self.0.cv.notify_all();
        }
    }

    struct StopPathLog;

    impl Drop for StopPathLog {
        fn drop(&mut self) {
            set_record_files_disk_paths(false);
        }
    }

    /// `false` on X11 when no window manager has set `_NET_SUPPORTING_WM_CHECK`.
    /// Wayland has a compositor, so the live-refresh test runs there.
    fn window_manager_present() -> bool {
        let Some(display) = gtk::gdk::Display::default() else {
            return false;
        };
        if display.backend() != gtk::gdk::Backend::X11 {
            return true;
        }
        x11_supporting_wm()
    }

    /// libX11 is linked only on Unix desktops other than macOS. Windows,
    /// macOS, and any other target return false so `cargo test` does not
    /// need that library.
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    fn x11_supporting_wm() -> bool {
        false
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn x11_supporting_wm() -> bool {
        use std::ffi::{c_char, c_int, c_long, c_uchar, c_ulong, c_void, CString};

        #[link(name = "X11")]
        extern "C" {
            fn XOpenDisplay(name: *const c_char) -> *mut c_void;
            fn XCloseDisplay(display: *mut c_void) -> c_int;
            fn XDefaultRootWindow(display: *mut c_void) -> c_ulong;
            fn XInternAtom(
                display: *mut c_void,
                name: *const c_char,
                only_if_exists: c_int,
            ) -> c_ulong;
            fn XGetWindowProperty(
                display: *mut c_void,
                window: c_ulong,
                property: c_ulong,
                long_offset: c_long,
                long_length: c_long,
                delete: c_int,
                req_type: c_ulong,
                actual_type: *mut c_ulong,
                actual_format: *mut c_int,
                nitems: *mut c_ulong,
                bytes_after: *mut c_ulong,
                prop: *mut *mut c_uchar,
            ) -> c_int;
            fn XFree(data: *mut c_void) -> c_int;
        }

        let name = CString::new("_NET_SUPPORTING_WM_CHECK").expect("atom");
        unsafe {
            let display = XOpenDisplay(std::ptr::null());
            if display.is_null() {
                return false;
            }
            let root = XDefaultRootWindow(display);
            let atom = XInternAtom(display, name.as_ptr(), 1);
            if atom == 0 {
                XCloseDisplay(display);
                return false;
            }
            let mut actual_type = 0;
            let mut actual_format = 0;
            let mut nitems = 0;
            let mut bytes_after = 0;
            let mut prop: *mut c_uchar = std::ptr::null_mut();
            let status = XGetWindowProperty(
                display,
                root,
                atom,
                0,
                1,
                0,
                33,
                &mut actual_type,
                &mut actual_format,
                &mut nitems,
                &mut bytes_after,
                &mut prop,
            );
            let present = status == 0 && !prop.is_null() && nitems > 0;
            if !prop.is_null() {
                XFree(prop.cast());
            }
            XCloseDisplay(display);
            present
        }
    }

    #[gtk::test]
    fn stale_open_generation_skips_restore_and_monitors() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().to_path_buf();
        let monitor = gio::File::for_path(&path)
            .monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
            .expect("monitor");
        reload.monitors.borrow_mut().push(monitor);
        let before = reload.monitors.borrow().len();
        let marker = std::path::PathBuf::from("from-stale-open");
        reload.changes.expanded.borrow_mut().clear();
        let view = crate::workdir::RepoView {
            tree_file: Some(std::path::PathBuf::from("nested/keep.txt")),
            expanded: vec![marker.clone()],
            ..crate::workdir::RepoView::default()
        };
        reload.repo_views.borrow_mut().insert(path.clone(), view);
        reload.changes.tree_current.replace(None);
        *reload.opened_repo.borrow_mut() = Some(path.clone());
        set_open_generation(&reload, 2);
        apply_finished_open(
            &reload,
            1,
            FinishedOpen {
                path,
                branches: Vec::new(),
                status: None,
                selected: None,
                previous: None,
                isolate: false,
                need_history: false,
                branch_error: None,
                watch: None,
                then: None,
                stashes: Vec::new(),
                stash_error: None,
                root_rows: Vec::new(),
                root_error: None,
                ignore: None,
            },
            false,
        );
        assert!(
            !reload.changes.expanded.borrow().contains(&marker),
            "restore_repo_view ran for a stale open"
        );
        assert!(
            reload.changes.tree_current.borrow().is_none(),
            "restore_repo_view ran for a stale open"
        );
        assert_eq!(
            reload.monitors.borrow().len(),
            before,
            "monitor set changed for a stale open"
        );
    }

    /// Click path on the UI thread, before branch listing and status: the compare
    /// flush, worktree resolve, clone adopt, storing the path, the path button,
    /// the load bar, and the library refresh when that rule already says to rebuild.
    ///
    /// Off the UI thread: local branches, status, and the git open that chooses
    /// watch paths.
    ///
    /// Still on the UI thread, and only when this open's generation is current:
    /// creating the file monitors and replacing that set, the branch control,
    /// history, the sidebar, restoring the saved view, and hiding the load bar.
    /// The global excludes watch still opens the repository on this thread.
    /// Later status and history results stay on their own generations.
    #[gtk::test]
    fn open_returns_before_status_and_paints_the_load_bar() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo = init_repo(tmp.path());
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        let monitor = gio::File::for_path(&work)
            .monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
            .expect("monitor");
        reload.monitors.borrow_mut().push(monitor);
        let before = reload.monitors.borrow().len();
        hold_open_runs(&reload, true);
        let _release = ReleaseOpenHold(open_hold(&reload));
        let _returned = load_history_then(&work, &reload, None);
        assert_eq!(
            reload.monitors.borrow().len(),
            before,
            "open replaced monitors before returning to the UI loop"
        );
        assert!(
            !open_status_entered(&reload),
            "git status finished before the open returned"
        );
        assert!(
            reload.load_bar.get_visible() && reload.load_bar.opacity() > 0.5,
            "open did not paint the load bar before returning"
        );
        assert_eq!(
            reload.path_label.label().as_str(),
            crate::recents::basename_label(&work)
        );
        assert_eq!(reload.opened_repo.borrow().as_deref(), Some(work.as_path()));
        hold_open_runs(&reload, false);
        let reload_wait = reload.clone();
        crate::test_support::pump_until("open apply finished", move || {
            open_status_entered(&reload_wait)
                && reload_wait.load_bar.opacity() == 0.0
                && reload_wait.monitors.borrow().len() != before
        });
    }

    /// A newer open drops the previous repository's history page, line stats,
    /// and waiting file refresh before the open worker is released.
    #[gtk::test]
    fn switch_drops_stale_history_before_the_open_read() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo = init_repo(tmp.path());
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        let old_history_gen = reload.history_gen.get();
        let old_line_stat_gen = reload.changes.line_stat_gen.get();
        assert_eq!(old_history_gen, 0, "a fresh reload starts history_gen at 0");
        assert_eq!(
            old_line_stat_gen, 0,
            "a fresh reload starts line_stat_gen at 0"
        );
        reload.history_inflight.set(true);
        {
            let mut pending = reload.files_pending.borrow_mut();
            pending.push(work.join("nested/keep.txt"));
        }
        schedule_files_disk_refresh(&reload, None);
        schedule_local_refresh(&reload);
        assert!(
            reload.files_debounce.borrow().is_some(),
            "files_debounce is armed before the open"
        );
        assert!(
            reload.debounce.borrow().is_some(),
            "debounce is armed before the open"
        );
        hold_open_runs(&reload, true);
        let _release = ReleaseOpenHold(open_hold(&reload));
        let _returned = load_history_then(&work, &reload, None);
        let history_gen = reload.history_gen.get();
        let line_stat_gen = reload.changes.line_stat_gen.get();
        assert!(
            history_gen > old_history_gen,
            "history_gen stayed {history_gen} after a newer open"
        );
        assert!(
            line_stat_gen > old_line_stat_gen,
            "line_stat_gen stayed {line_stat_gen} after a newer open"
        );
        assert!(
            !reload.history_inflight.get(),
            "history_inflight stayed set across the open"
        );
        let pending_left = reload.files_pending.borrow().len();
        assert_eq!(
            pending_left, 0,
            "files_pending kept {pending_left} path(s) from the previous repository"
        );
        assert!(
            reload.files_debounce.borrow().is_none(),
            "files_debounce stayed armed"
        );
        assert!(reload.debounce.borrow().is_none(), "debounce stayed armed");
        assert!(
            !crate::window::history_list::history_page_is_current(
                old_history_gen,
                history_gen,
                true
            ),
            "a history page from generation {old_history_gen} is still current at {history_gen}"
        );
        hold_open_runs(&reload, false);
    }

    /// A finished open paints stashes and the file list from the payload.
    /// It does not list them again on the thread that applies the open.
    #[gtk::test]
    fn finished_open_does_not_list_stashes_or_children() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo = init_repo(tmp.path());
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        let status = git::load_status(&work).expect("status");
        {
            let mut opened = reload.opened_repo.borrow_mut();
            *opened = Some(work.clone());
        }
        let gen = bump_open_generation(&reload);
        let root_rows = vec![workdir::VisibleRow {
            node: workdir::TreeNode {
                name: "nested".to_string(),
                rel: std::path::PathBuf::from("nested"),
                is_dir: true,
                mtime: None,
            },
            depth: 0,
            expanded: false,
        }];
        let stashes = Vec::new();
        git::reset_list_stashes_calls();
        workdir::reset_list_children_calls();
        let _opened = apply_finished_open(
            &reload,
            gen,
            FinishedOpen {
                path: work.clone(),
                branches: Vec::new(),
                status: Some(status),
                selected: Some("main".to_string()),
                previous: None,
                isolate: false,
                need_history: false,
                branch_error: None,
                watch: None,
                then: None,
                stashes,
                stash_error: None,
                root_rows,
                root_error: None,
                ignore: None,
            },
            false,
        );
        let stash_calls = git::list_stashes_calls();
        let child_calls = workdir::list_children_calls();
        assert!(
            stash_calls == 0 && child_calls == 0,
            "finished open listed stashes {stash_calls} time(s) and children {child_calls} time(s)"
        );
    }

    /// Returning to a repository shows the folder that was open, including its child.
    #[gtk::test]
    fn open_restores_an_expanded_folder() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo = init_repo(tmp.path());
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        let view = workdir::RepoView {
            expanded: vec![std::path::PathBuf::from("nested")],
            ..workdir::RepoView::default()
        };
        reload.repo_views.borrow_mut().insert(work.clone(), view);
        let _returned = load_history_then(&work, &reload, None);
        let rows = {
            let borrowed = reload.changes.tree_rows.borrow();
            borrowed.clone()
        };
        let nested_open = rows
            .iter()
            .any(|row| row.node.rel == Path::new("nested") && row.expanded);
        let child = rows
            .iter()
            .any(|row| row.node.rel == Path::new("nested/keep.txt"));
        assert!(
            nested_open && child,
            "open left nested expanded={nested_open} and keep.txt present={child}"
        );
    }

    /// The load bar is up, and the ignore walk has not started, while the open worker is held.
    #[gtk::test]
    fn open_returns_before_the_ignore_walk() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo = init_repo(tmp.path());
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        let previous = tmp.path().join("previous-repo");
        std::fs::create_dir_all(&previous).expect("previous");
        {
            let mut opened = reload.opened_repo.borrow_mut();
            *opened = Some(previous);
        }
        hold_open_runs(&reload, true);
        let _release = ReleaseOpenHold(open_hold(&reload));
        crate::host::linux::common::ui::files_tree::reset_rebuild_ignore_set_calls();
        let _returned = load_history_then(&work, &reload, None);
        assert!(
            reload.load_bar.get_visible() && reload.load_bar.opacity() > 0.5,
            "open did not paint the load bar before returning"
        );
        let walks = crate::host::linux::common::ui::files_tree::rebuild_ignore_set_calls();
        assert_eq!(
            walks, 0,
            "rebuild_ignore_set ran {walks} time(s) before the open returned"
        );
        hold_open_runs(&reload, false);
        let reload_wait = reload.clone();
        crate::test_support::pump_until("open apply finished", move || {
            open_status_entered(&reload_wait) && reload_wait.load_bar.opacity() == 0.0
        });
    }

    /// A collapsed-folder edit stays out of Changes while the window is unfocused.
    /// Focusing the window reads status and lists the file. The status poll
    /// stays down for the whole unfocused stretch, and Changes is not repainted.
    #[gtk::test]
    fn collapsed_edit_waits_for_focus_and_an_unfocused_window_does_not_poll() {
        // Every wait below ends on a condition; the deadline only bounds a
        // loaded :0 run, so a passing run is not slower.
        const SETTLE_MS: u64 = 30_000;
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        if !window_manager_present() {
            eprintln!(
                "collapsed_edit_waits_for_focus_and_an_unfocused_window_does_not_poll: \
                 no window manager (_NET_SUPPORTING_WM_CHECK is unset); skipping"
            );
            return;
        }
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo = init_repo(tmp.path());
        commit_keep(&repo);
        commit_user_mgr_readme(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        load_history(&work, &reload);
        let watched = reload
            .worktree_watches
            .borrow()
            .contains_key(Path::new("nested"));
        assert!(!watched, "a collapsed folder stays off the file watches");
        reset_changes_repaint_count(&reload);
        reset_status_run_count(&reload);
        let window = host_window(&reload);
        let Some(blur) = blur_window(&window) else {
            eprintln!(
                "collapsed_edit_waits_for_focus_and_an_unfocused_window_does_not_poll: \
                 no window manager (the repository window stayed focused); skipping"
            );
            stop_status_poll(&reload);
            unload_repository(&reload);
            return;
        };
        window.set_visible(true);
        let watch = window.clone();
        let hold = blur.clone();
        crate::test_support::pump_until_for(
            || "the shown repository window stays unfocused".to_string(),
            SETTLE_MS,
            move || {
                if watch.is_active() {
                    hold.present();
                }
                watch.is_visible() && !watch.is_active()
            },
        );
        assert!(
            !window.is_active(),
            "the live check runs while the window is unfocused"
        );
        let watch = window.clone();
        let hold = blur.clone();
        let reload_wait = reload.clone();
        crate::test_support::pump_until_for(
            || "status poll stops while the window is unfocused".to_string(),
            SETTLE_MS,
            move || {
                if watch.is_active() {
                    hold.present();
                }
                watch.is_visible()
                    && !watch.is_active()
                    && !status_poll_armed(&reload_wait)
                    && !reload_wait.status_inflight.get()
            },
        );
        assert!(
            !status_poll_armed(&reload),
            "an unfocused window kept the status poll"
        );
        let readme = work.join(".git-mgr").join("data").join("README.md");
        let mut idle_passes = 0u32;
        crate::test_support::pump_until_for(
            || {
                let excludes_pending = reload.git_excludes_poll.borrow().is_some();
                let excludes_ready = reload.git_excludes.borrow().is_some();
                format!(
                    "startup watches settled, readme {}, debounce {}, inflight {}, excludes pending {excludes_pending}, ready {excludes_ready}",
                    readme.is_file(),
                    reload.files_debounce.borrow().is_some(),
                    reload.status_inflight.get()
                )
            },
            SETTLE_MS,
            || {
                let debounce_idle = reload.files_debounce.borrow().is_none();
                let excludes_idle = reload.git_excludes_poll.borrow().is_none()
                    && reload.git_excludes.borrow().is_some();
                let idle = readme.is_file()
                    && debounce_idle
                    && excludes_idle
                    && !reload.status_inflight.get()
                    && !reload.status_pending.get();
                if idle {
                    idle_passes = idle_passes.saturating_add(1);
                } else {
                    idle_passes = 0;
                }
                idle_passes >= 3
            },
        );
        assert_eq!(
            changes_repaint_count(&reload),
            0,
            "settling watches does not repaint an unchanged Changes list"
        );
        assert!(
            !status_poll_armed(&reload),
            "settling watches armed the status poll while unfocused"
        );
        clear_files_disk_paths();
        set_record_files_disk_paths(true);
        let _stop_path_log = StopPathLog;
        let runs_before = status_run_count(&reload);
        std::fs::write(work.join("nested").join("live.txt"), "live\n").expect("edit");
        let mut idle_passes = 0u32;
        let mut regained = false;
        let watch = window.clone();
        let hold = blur.clone();
        let reload_quiet = reload.clone();
        let stayed = crate::test_support::try_pump_until_for(SETTLE_MS, || {
            if watch.is_active() {
                hold.present();
            }
            if watch.is_active() {
                regained = true;
                return true;
            }
            let quiet = !status_poll_armed(&reload_quiet)
                && !reload_quiet.status_inflight.get()
                && !reload_quiet.status_pending.get()
                && reload_quiet.files_debounce.borrow().is_none()
                && !unstaged_has(&reload_quiet, "nested/live.txt")
                && status_run_count(&reload_quiet) == runs_before;
            if quiet {
                idle_passes = idle_passes.saturating_add(1);
            } else {
                idle_passes = 0;
            }
            idle_passes >= 3
        });
        if regained {
            eprintln!(
                "collapsed_edit_waits_for_focus_and_an_unfocused_window_does_not_poll: \
                 the repository window regained focus; skipping"
            );
            stop_status_poll(&reload);
            unload_repository(&reload);
            return;
        }
        assert!(
            stayed,
            "unfocused edit did not stay quiet, active {}, runs {} -> {}, listed {}, poll {}",
            window.is_active(),
            runs_before,
            status_run_count(&reload),
            unstaged_has(&reload, "nested/live.txt"),
            status_poll_armed(&reload)
        );
        // Other tests on this GTK thread can log their own paths here.
        let ours: Vec<_> = files_disk_paths()
            .into_iter()
            .filter(|path| path.starts_with(&work))
            .collect();
        assert!(
            ours.is_empty(),
            "a collapsed folder edit is not a file watch, paths {ours:?}"
        );
        assert_eq!(
            changes_repaint_count(&reload),
            0,
            "an unfocused window repainted Changes"
        );
        blur.set_visible(false);
        window.set_can_focus(true);
        window.present();
        let reload_focus = reload.clone();
        let showed = crate::test_support::try_pump_until_for(SETTLE_MS, || {
            window.is_active() && unstaged_has(&reload_focus, "nested/live.txt")
        });
        assert!(
            showed,
            "nested/live.txt stayed out of Changes after focus, active {}, runs {} -> {}",
            window.is_active(),
            runs_before,
            status_run_count(&reload)
        );
        assert!(
            status_run_count(&reload) > runs_before,
            "focus did not read status, runs {} -> {}",
            runs_before,
            status_run_count(&reload)
        );
        unload_repository(&reload);
    }

    #[gtk::test]
    fn status_ticks_pause_while_the_window_is_hidden() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo = init_repo(tmp.path());
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        load_history(&work, &reload);
        let window = host_window(&reload);
        window.set_visible(true);
        crate::test_support::pump_until_for(
            || "the status poll is armed while the window is shown".to_string(),
            2_000,
            || status_poll_armed(&reload),
        );
        window.set_visible(false);
        crate::test_support::pump_until_for(
            || {
                format!(
                    "status ticks pause while hidden, armed {}, runs {}",
                    status_poll_armed(&reload),
                    status_run_count(&reload)
                )
            },
            2_000,
            || !status_poll_armed(&reload) && !window.is_visible(),
        );
        let runs = status_run_count(&reload);
        crate::test_support::pump_until_for(
            || {
                format!(
                    "a hidden window does not start another status read, runs {runs}, now {}",
                    status_run_count(&reload)
                )
            },
            2_000,
            || {
                !status_poll_armed(&reload)
                    && status_run_count(&reload) == runs
                    && !reload.status_inflight.get()
            },
        );
        assert!(!status_poll_armed(&reload));
        unload_repository(&reload);
    }

    #[gtk::test]
    fn status_run_in_flight_is_not_duplicated() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let _release = ReleaseHold(Arc::clone(&reload.status_gate));
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo = init_repo(tmp.path());
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        load_history(&work, &reload);
        stop_status_poll(&reload);
        crate::test_support::pump_until_for(
            || {
                format!(
                    "the status read from open finished, inflight {}",
                    reload.status_inflight.get()
                )
            },
            7_000,
            || !reload.status_inflight.get(),
        );
        reset_status_run_count(&reload);
        let path = reload.opened_repo.borrow().clone().expect("open");
        let busy = reload
            .repo_busy
            .begin(&path, BusyKind::Pulling)
            .expect("busy");
        request_live_status(&reload);
        assert_eq!(
            status_run_count(&reload),
            0,
            "a git operation skips the status read"
        );
        assert!(reload.status_pending.get());
        drop(busy);
        reload.status_pending.set(false);
        hold_status_runs(&reload, true);
        request_live_status(&reload);
        crate::test_support::pump_until_for(
            || {
                format!(
                    "one status read started, runs {}",
                    status_run_count(&reload)
                )
            },
            2_000,
            || status_run_count(&reload) == 1 && reload.status_inflight.get(),
        );
        request_live_status(&reload);
        request_live_status(&reload);
        crate::test_support::pump_until_for(
            || {
                format!(
                    "the in-flight read stays single, runs {}, pending {}",
                    status_run_count(&reload),
                    reload.status_pending.get()
                )
            },
            2_000,
            || reload.status_pending.get() && status_run_count(&reload) == 1,
        );
        assert_eq!(status_run_count(&reload), 1);
        let held = status_run_count(&reload);
        hold_status_runs(&reload, false);
        crate::test_support::pump_until_for(
            || {
                format!(
                    "the held status read finished, runs {}",
                    status_run_count(&reload)
                )
            },
            7_000,
            || !reload.status_inflight.get() && !reload.status_pending.get(),
        );
        // The two requests above stayed one read. A delayed focus or poll
        // tick can start one more after that waiting read finishes.
        let runs = status_run_count(&reload);
        assert!(
            runs > held && runs <= held.saturating_add(2),
            "a waiting tick becomes one more read, not a pile, runs {runs}"
        );
        unload_repository(&reload);
    }
}
