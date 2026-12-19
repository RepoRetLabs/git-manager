//! Background archive updates for a repository that already has a zip.
//!
//! A successful commit or push waits 10 seconds on one per-path deadline, so
//! the two together write once. A quiet open repository waits 2 minutes and
//! runs only when the archive is out of date. Each repository can override
//! the Preferences default. Quit writes nothing. Close still updates a stale zip.

use std::path::{Path, PathBuf};
use std::rc::Rc;
#[cfg(test)]
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use gtk::glib;
use gtk::glib::clone;

use super::session::HistoryReload;
use crate::library::archive_pref;
use crate::library::archive_write::{self, AutoArchiveKind, AutoOutcome};
use crate::settings;

/// Queue one rewrite 10 seconds after a commit or a push of `repo`.
///
/// Returns without queueing when that repository's effective setting is off.
/// A commit and a push share `archive_push_due`, so the later one replaces
/// the deadline.
pub(crate) fn schedule_archive_after(reload: &HistoryReload, repo: &Path, kind: AutoArchiveKind) {
    if reload.archive_quit.load(Ordering::SeqCst) || archive_write::quit_schedules_archive() {
        return;
    }
    if !matches!(kind, AutoArchiveKind::Commit | AutoArchiveKind::Push) {
        return;
    }
    let default_on = settings::archive_auto_default_on(reload.settings.as_ref());
    let enabled =
        archive_pref::auto_update_effective(archive_pref::load_auto_update(repo), default_on);
    if !enabled {
        return;
    }
    let now = Instant::now();
    {
        let mut pending = reload.archive_push_due.borrow_mut();
        archive_write::note_push_archive(&mut pending, repo, now);
    }
    arm_push_timer(reload);
    note_archive_activity(reload);
}

/// Cancel the idle timer and start another 2 minutes for the open repository.
pub(crate) fn note_archive_activity(reload: &HistoryReload) {
    if let Some(id) = reload.archive_idle_timer.borrow_mut().take() {
        id.remove();
    }
    if reload.archive_quit.load(Ordering::SeqCst) || archive_write::quit_schedules_archive() {
        return;
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let now = Instant::now();
    let wait = archive_write::note_idle_archive(now).saturating_duration_since(now);
    let reload_timer = reload.clone();
    let id = glib::timeout_add_local(wait, move || {
        reload_timer.archive_idle_timer.borrow_mut().take();
        let focused = super::picker::path_button_window_is_active(&reload_timer.stack);
        idle_archive_due(&reload_timer, &repo, focused);
        glib::ControlFlow::Break
    });
    *reload.archive_idle_timer.borrow_mut() = Some(id);
}

/// Keep queued paths whose effective setting is still on.
///
/// Timers stay while any path remains. An empty map drops both timers.
/// Does not latch quit. `default_on` is the Preferences value already read.
pub(crate) fn clear_automatic_archive_timers(reload: &HistoryReload, default_on: bool) {
    let empty = {
        let mut pending = reload.archive_push_due.borrow_mut();
        archive_write::retain_enabled(&mut pending, |path| {
            archive_pref::auto_update_effective(archive_pref::load_auto_update(path), default_on)
        });
        pending.is_empty()
    };
    if !empty {
        return;
    }
    reload.archive_push_held.set(false);
    reload.archive_idle_held.set(false);
    if let Some(id) = reload.archive_push_timer.borrow_mut().take() {
        id.remove();
    }
    if let Some(id) = reload.archive_idle_timer.borrow_mut().take() {
        id.remove();
    }
}

/// A pack finished. Run one auto-update that waited.
pub(crate) fn note_archive_hold_cleared(reload: &HistoryReload) {
    if reload.export_busy.get() || reload.archive_quit.load(Ordering::SeqCst) {
        return;
    }
    if reload.archive_push_held.replace(false) {
        arm_push_timer(reload);
    }
    if reload.archive_idle_held.replace(false) {
        if let Some(repo) = reload.opened_repo.borrow().clone() {
            spawn_automatic_archive(reload, repo, AutoArchiveKind::Idle);
        }
    }
}

pub(crate) fn cancel_auto_archive(reload: &HistoryReload) {
    let default_on = settings::archive_auto_default_on(reload.settings.as_ref());
    if archive_write::auto_archive_runs(
        !default_on,
        AutoArchiveKind::Quit,
        true,
        crate::pack::manifest::ArchiveFreshness::OutOfDate,
    ) {
        return;
    }
    reload.archive_quit.store(true, Ordering::SeqCst);
    reload.archive_push_due.borrow_mut().clear();
    if let Some(id) = reload.archive_push_timer.borrow_mut().take() {
        id.remove();
    }
    if let Some(id) = reload.archive_idle_timer.borrow_mut().take() {
        id.remove();
    }
}

fn arm_push_timer(reload: &HistoryReload) {
    if let Some(id) = reload.archive_push_timer.borrow_mut().take() {
        id.remove();
    }
    if reload.archive_quit.load(Ordering::SeqCst) {
        reload.archive_push_due.borrow_mut().clear();
        return;
    }
    let now = Instant::now();
    let due = reload.archive_push_due.borrow().values().copied().min();
    let Some(due) = due else {
        return;
    };
    let wait = due.saturating_duration_since(now);
    let wait = if wait.is_zero() {
        Duration::from_millis(1)
    } else {
        wait
    };
    let reload_timer = reload.clone();
    let id = glib::timeout_add_local(wait, move || {
        reload_timer.archive_push_timer.borrow_mut().take();
        fire_due_pushes(&reload_timer);
        if !reload_timer.archive_push_held.get() {
            arm_push_timer(&reload_timer);
        }
        glib::ControlFlow::Break
    });
    *reload.archive_push_timer.borrow_mut() = Some(id);
}

fn fire_due_pushes(reload: &HistoryReload) {
    if reload.archive_quit.load(Ordering::SeqCst) || archive_write::quit_schedules_archive() {
        reload.archive_push_due.borrow_mut().clear();
        return;
    }
    let now = Instant::now();
    let ready: Vec<PathBuf> = reload
        .archive_push_due
        .borrow()
        .iter()
        .filter(|(_, due)| **due <= now)
        .map(|(path, _)| path.clone())
        .collect();
    let mut held = false;
    for path in ready {
        let path_busy = reload.repo_busy.is_busy(&path);
        if archive_write::auto_when_busy(reload.export_busy.get() || path_busy)
            == archive_write::BusyAuto::Rearm
        {
            let _ = archive_write::rearm_push_due(
                &mut reload.archive_push_due.borrow_mut(),
                &path,
                now,
            );
            held = true;
            continue;
        }
        reload.archive_push_due.borrow_mut().remove(&path);
        spawn_automatic_archive(reload, path, AutoArchiveKind::Push);
    }
    if held {
        reload.archive_push_held.set(true);
    }
}

/// Idle timer fired. Quit returns. A busy repository waits. Focus is read by the caller.
fn idle_archive_due(reload: &HistoryReload, repo: &Path, focused: bool) {
    if reload.archive_quit.load(Ordering::SeqCst) {
        return;
    }
    let path_busy = reload.repo_busy.is_busy(repo);
    if archive_write::auto_when_busy(reload.export_busy.get() || path_busy)
        == archive_write::BusyAuto::Rearm
    {
        reload.archive_idle_held.set(true);
        return;
    }
    if !focused {
        note_archive_activity(reload);
        return;
    }
    spawn_automatic_archive(reload, repo.to_path_buf(), AutoArchiveKind::Idle);
}

#[cfg(test)]
static SPAWN_AUTOMATIC_ARCHIVE_CALLS: AtomicUsize = AtomicUsize::new(0);

fn spawn_automatic_archive(reload: &HistoryReload, workdir: PathBuf, kind: AutoArchiveKind) {
    #[cfg(test)]
    SPAWN_AUTOMATIC_ARCHIVE_CALLS.fetch_add(1, Ordering::SeqCst);
    if reload.archive_quit.load(Ordering::SeqCst) || archive_write::quit_schedules_archive() {
        return;
    }
    let default_on = settings::archive_auto_default_on(reload.settings.as_ref());
    let enabled =
        archive_pref::auto_update_effective(archive_pref::load_auto_update(&workdir), default_on);
    if !enabled {
        return;
    }
    let Some(projects) = settings::load_projects_folder(reload.settings.as_ref()) else {
        return;
    };
    if reload.export_busy.get() {
        return;
    }
    reload.export_busy.set(true);
    reload.archive_writing.set(true);
    let guard = match reload
        .repo_busy
        .begin(&workdir, super::repo_busy::BusyKind::Archiving)
    {
        Ok(guard) => guard,
        Err(_) => {
            reload.export_busy.set(false);
            reload.archive_writing.set(false);
            super::sidebar::sync_repo_chrome(reload);
            return;
        }
    };
    super::sidebar::sync_repo_chrome(reload);
    let name = crate::recents::basename_label(&workdir);
    let zip = archive_write::archive_zip_for(&workdir, &projects);
    let (tx, rx) = std::sync::mpsc::channel();
    let quit = std::sync::Arc::clone(&reload.archive_quit);
    std::thread::spawn(move || {
        let wrote = run_automatic_archive(&workdir, &projects, default_on, kind, &quit);
        let _ = tx.send(wrote);
    });
    let rx = Rc::new(std::cell::RefCell::new(rx));
    let reload = reload.clone();
    let mut guard = Some(guard);
    glib::timeout_add_local(Duration::from_millis(50), move || {
        match rx.borrow_mut().try_recv() {
            Ok(Ok(wrote)) => {
                guard.take();
                reload.export_busy.set(false);
                reload.archive_writing.set(false);
                if wrote {
                    super::archive_freshness::request_archive_freshness(&reload);
                }
                super::sidebar::sync_repo_chrome(&reload);
                let outcome = if wrote {
                    AutoOutcome::Wrote
                } else {
                    AutoOutcome::Skipped
                };
                if let Some(text) = archive_write::auto_archive_toast(&name, outcome) {
                    let toast = adw::Toast::new(&text);
                    toast.set_button_label(Some("Show"));
                    let zip_for_show = zip.clone();
                    toast.connect_button_clicked(clone!(
                        #[strong]
                        reload,
                        move |_| {
                            super::library_picker::show_archived_zip(&reload, &zip_for_show);
                        }
                    ));
                    reload.post_toast(toast);
                }
                note_archive_hold_cleared(&reload);
                glib::ControlFlow::Break
            }
            Ok(Err(err)) => {
                guard.take();
                reload.export_busy.set(false);
                reload.archive_writing.set(false);
                super::sidebar::sync_repo_chrome(&reload);
                let text = crate::pack::export_failure_text(&err);
                if let Some(text) =
                    archive_write::auto_archive_toast(&name, AutoOutcome::Failed(text))
                {
                    reload.post_toast(adw::Toast::new(&text));
                }
                note_archive_activity(&reload);
                note_archive_hold_cleared(&reload);
                glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                guard.take();
                reload.export_busy.set(false);
                reload.archive_writing.set(false);
                super::sidebar::sync_repo_chrome(&reload);
                if let Some(text) =
                    archive_write::auto_archive_toast(&name, AutoOutcome::Disconnected)
                {
                    reload.post_toast(adw::Toast::new(&text));
                }
                note_archive_hold_cleared(&reload);
                glib::ControlFlow::Break
            }
        }
    });
}

fn run_automatic_archive(
    workdir: &Path,
    projects: &Path,
    default_on: bool,
    kind: AutoArchiveKind,
    quit: &std::sync::atomic::AtomicBool,
) -> Result<bool, crate::pack::PackError> {
    if quit.load(Ordering::SeqCst) || archive_write::quit_schedules_archive() {
        return Ok(false);
    }
    let enabled =
        archive_pref::auto_update_effective(archive_pref::load_auto_update(workdir), default_on);
    let zip = archive_write::archive_zip_for(workdir, projects);
    let zip_exists = zip.is_file();
    let state = if zip_exists {
        crate::pack::manifest::classify(workdir, projects)
    } else {
        crate::pack::manifest::ArchiveFreshness::NotArchived
    };
    if !archive_write::auto_archive_runs(!enabled, kind, zip_exists, state) {
        return Ok(false);
    }
    if quit.load(Ordering::SeqCst) || archive_write::quit_schedules_archive() {
        return Ok(false);
    }
    archive_write::prepare_archive_zip(workdir, projects, false)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn triggers_use_the_per_repo_gate() {
        let watch = include_str!("repo_watch.rs");
        let commit_at = watch.find("Created a local commit.").expect("commit toast");
        let commit_branch = &watch[commit_at..commit_at + 1200];
        assert!(commit_branch.contains("schedule_archive_after("));
        assert!(commit_branch.contains("AutoArchiveKind::Commit"));
        let plan = include_str!("../../github/sync_plan.rs");
        assert!(plan.contains("Pushed {name} to {remote} ({dst})."));
        let pushed = watch.find("SyncToast::Pushed").expect("push toast");
        let push_branch = &watch[pushed..pushed + 700];
        assert!(push_branch.contains("schedule_archive_after("));
        assert!(push_branch.contains("AutoArchiveKind::Push"));
        assert!(!watch.contains("stop_automatic_archive_updates"));
        let src = include_str!("archive_auto.rs");
        let spawn = src.find("fn spawn_automatic_archive").expect("spawn");
        let run = src.find("fn run_automatic_archive").expect("run");
        assert!(src[spawn..run].contains("load_auto_update"));
        assert!(src[run..].contains("load_auto_update"));
    }

    #[gtk::test]
    fn commit_while_pushing_rearms_without_a_toast() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("temp");
        let path = tmp.path().to_path_buf();
        archive_pref::store_auto_update(&path, Some(true)).expect("opt in");
        let guard = reload
            .repo_busy
            .begin(&path, super::super::repo_busy::BusyKind::Pushing)
            .expect("pushing");
        schedule_archive_after(&reload, &path, AutoArchiveKind::Commit);
        assert!(reload.archive_push_due.borrow().contains_key(&path));
        {
            let mut pending = reload.archive_push_due.borrow_mut();
            pending.insert(path.clone(), Instant::now() - Duration::from_secs(1));
        }
        fire_due_pushes(&reload);
        assert!(
            reload.archive_push_due.borrow().contains_key(&path),
            "a busy commit stays queued"
        );
        assert!(!reload.archive_writing.get());
        assert!(!reload.export_busy.get());
        drop(guard);
    }

    #[gtk::test]
    fn unfocused_idle_archive_rearms_without_packing() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("temp");
        let path = tmp.path().to_path_buf();
        *reload.opened_repo.borrow_mut() = Some(path.clone());
        let before = SPAWN_AUTOMATIC_ARCHIVE_CALLS.load(Ordering::SeqCst);
        idle_archive_due(&reload, &path, false);
        assert_eq!(
            SPAWN_AUTOMATIC_ARCHIVE_CALLS.load(Ordering::SeqCst),
            before,
            "unfocused idle archive packed"
        );
        assert!(
            reload.archive_idle_timer.borrow().is_some(),
            "unfocused idle archive left the timer clear"
        );
    }
}
