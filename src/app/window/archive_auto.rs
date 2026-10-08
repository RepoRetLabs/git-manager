//! Background archive updates for a repository that already has a zip.
//!
//! A successful push waits 10 seconds. A quiet open repository waits 2 minutes
//! and runs only when the archive is out of date. The Preferences switch stops
//! both. Quit writes nothing. Close still updates a stale zip.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use gtk::glib;

use super::session::HistoryReload;
use crate::library::archive_write::{self, AutoArchiveKind};
use crate::settings;

pub(crate) fn schedule_push_archive(reload: &HistoryReload, repo: &Path) {
    if reload.archive_quit.load(Ordering::SeqCst) || archive_write::quit_schedules_archive() {
        return;
    }
    let now = Instant::now();
    archive_write::note_push_archive(&mut reload.archive_push_due.borrow_mut(), repo, now);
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
        if reload_timer.archive_quit.load(Ordering::SeqCst) {
            return glib::ControlFlow::Break;
        }
        let path_busy = reload_timer.repo_busy.is_busy(&repo);
        if archive_write::auto_when_busy(reload_timer.export_busy.get() || path_busy)
            == archive_write::BusyAuto::Rearm
        {
            reload_timer.archive_idle_held.set(true);
            return glib::ControlFlow::Break;
        }
        spawn_automatic_archive(&reload_timer, repo.clone(), AutoArchiveKind::Idle);
        glib::ControlFlow::Break
    });
    *reload.archive_idle_timer.borrow_mut() = Some(id);
}

/// The Preferences switch turned on. Drop queued updates. Do not latch quit.
pub(crate) fn clear_automatic_archive_timers(reload: &HistoryReload) {
    let stopped = settings::stop_automatic_archive_updates(reload.settings.as_ref());
    if !archive_write::clear_pending_if_stopped(stopped, &mut reload.archive_push_due.borrow_mut())
    {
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
    let stopped = settings::stop_automatic_archive_updates(reload.settings.as_ref());
    if archive_write::auto_archive_runs(
        stopped,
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

fn spawn_automatic_archive(reload: &HistoryReload, workdir: PathBuf, kind: AutoArchiveKind) {
    if reload.archive_quit.load(Ordering::SeqCst) || archive_write::quit_schedules_archive() {
        return;
    }
    let stopped = settings::stop_automatic_archive_updates(reload.settings.as_ref());
    if !archive_write::automatic_archive_updates_allowed(stopped) {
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
    let (tx, rx) = std::sync::mpsc::channel();
    let quit = std::sync::Arc::clone(&reload.archive_quit);
    std::thread::spawn(move || {
        let wrote = run_automatic_archive(&workdir, &projects, stopped, kind, &quit);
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
                note_archive_hold_cleared(&reload);
                glib::ControlFlow::Break
            }
            Ok(Err(err)) => {
                guard.take();
                reload.export_busy.set(false);
                reload.archive_writing.set(false);
                super::sidebar::sync_repo_chrome(&reload);
                reload
                    .overlay
                    .add_toast(adw::Toast::new(&crate::pack::export_failure_text(&err)));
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
                note_archive_hold_cleared(&reload);
                glib::ControlFlow::Break
            }
        }
    });
}

fn run_automatic_archive(
    workdir: &Path,
    projects: &Path,
    stopped: bool,
    kind: AutoArchiveKind,
    quit: &std::sync::atomic::AtomicBool,
) -> Result<bool, crate::pack::PackError> {
    if quit.load(Ordering::SeqCst) || archive_write::quit_schedules_archive() {
        return Ok(false);
    }
    let zip = archive_write::archive_zip_for(workdir, projects);
    let zip_exists = zip.is_file();
    let state = if zip_exists {
        crate::pack::manifest::classify(workdir, projects)
    } else {
        crate::pack::manifest::ArchiveFreshness::NotArchived
    };
    if !archive_write::auto_archive_runs(stopped, kind, zip_exists, state) {
        return Ok(false);
    }
    if quit.load(Ordering::SeqCst) || archive_write::quit_schedules_archive() {
        return Ok(false);
    }
    archive_write::prepare_archive_zip(workdir, projects, false)?;
    Ok(true)
}
