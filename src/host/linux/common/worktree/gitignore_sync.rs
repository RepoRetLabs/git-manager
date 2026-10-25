//! Preview button that compares tracking with ignore rules off the main thread.
//!
//! The button is shown only while the open file is named `.gitignore`.
//! A click builds an [`IgnoreRules`] snapshot on a worker and walks there.
//! A second click, a file change, or a git job cancels that walk. A new walk
//! does not resume one that was already cancelled. Comparing and the spinner
//! wait briefly, so a fast compare stays on Sync tracking. They show only
//! while that compare is still running. The review lists what would change.
//! Apply and undo write the index on a worker.
//! Undo takes the index lock and writes nothing if that lock is held, the
//! index changed, or the undo is for a different repository. The file is not
//! saved or edited.
//!
//! Opening or saving that file, and an index change from the live status
//! tick, runs one quiet compare. Pending stop or start rows mark the button.
//! Apply or an empty plan clears the mark. Closing the file stops the walk.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
#[cfg(test)]
use std::sync::atomic::AtomicU32;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::sync::Arc;
#[cfg(test)]
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;
use gtk::glib::prelude::Cast;
#[cfg(test)]
use gtk::prelude::CheckButtonExt;
use gtk::prelude::ObjectExt;
use gtk::prelude::{ButtonExt, WidgetExt};

use super::editor::BUSY_FACE_WAIT;
use super::tracking_review::{self, ReviewDialog};
use crate::git::{self, IndexStamp, SyncOutcome, TrackingSyncError, TrackingUndo};
use crate::jobs::{self, JobHandle, JobRunner};
use crate::worktree::ignore::{GlobalIgnoreFile, IgnoreRules};
use crate::worktree::review_model::{self, ReviewModel};
use crate::worktree::tracking_sync;
#[cfg(test)]
use crate::worktree::tracking_sync::Plan;

const COMPARE_JOB: &str = "compare";
const PROBE_JOB: &str = "probe";
const SYNC_LABEL: &str = "Sync tracking";
const COMPARE_LABEL: &str = "Comparing…";
const SYNC_TIP: &str = "Compare tracked files with these ignore rules";
const STALE_ACCESS: &str = "Sync tracking, changes pending";
/// Automatic recomputes when the index moves during a compare.
const STALE_RETRIES: u8 = 2;
/// Collapse a burst of open, save, and status ticks into one walk.
const PROBE_DEBOUNCE: Duration = Duration::from_millis(200);

// Tests use a short debounce unless a test sets another wait.
#[cfg(test)]
thread_local! {
    static PROBE_DEBOUNCE_MS: Cell<u64> = const { Cell::new(1) };
}

fn probe_debounce() -> Duration {
    #[cfg(test)]
    {
        Duration::from_millis(PROBE_DEBOUNCE_MS.with(Cell::get))
    }
    #[cfg(not(test))]
    {
        PROBE_DEBOUNCE
    }
}

/// Replace the quiet-compare wait. `None` restores the test default of 1ms.
#[cfg(test)]
pub(crate) fn set_probe_debounce_for_test(millis: Option<u64>) {
    PROBE_DEBOUNCE_MS.with(|slot| slot.set(millis.unwrap_or(1)));
}

/// What the window paints after a worker finishes.
#[derive(Clone, Debug)]
pub(crate) enum TrackingSyncEvent {
    Compared,
    Applied(SyncOutcome),
    Undone,
    Locked,
    Failed(String),
}

/// One finished compare. Apply refuses it when the stamp no longer matches.
#[derive(Clone, Debug)]
pub(crate) struct ReadyCompare {
    #[cfg(test)]
    pub(crate) plan: Plan,
    pub(crate) stamp: IndexStamp,
    review: ReviewModel,
    repo: PathBuf,
}

/// Test walks park here so a stop then a start can overlap on purpose.
#[cfg(test)]
struct WalkOverlap {
    inner: Mutex<WalkInner>,
    cv: Condvar,
    entered: AtomicU32,
}

#[cfg(test)]
struct WalkInner {
    hold: bool,
    next_id: u64,
    members: Vec<WalkMember>,
    max_running: u32,
}

#[cfg(test)]
struct WalkMember {
    id: u64,
    cancel: Arc<AtomicBool>,
}

#[cfg(test)]
struct WalkPermit {
    gate: Arc<WalkOverlap>,
    id: u64,
}

#[cfg(test)]
impl WalkOverlap {
    fn new() -> Self {
        Self {
            inner: Mutex::new(WalkInner {
                hold: false,
                next_id: 1,
                members: Vec::new(),
                max_running: 0,
            }),
            cv: Condvar::new(),
            entered: AtomicU32::new(0),
        }
    }

    fn set_hold(&self, hold: bool) {
        let mut guard = self.inner.lock().expect("walk gate");
        guard.hold = hold;
        drop(guard);
        if !hold {
            self.cv.notify_all();
        }
    }

    fn entered(&self) -> u32 {
        self.entered.load(Ordering::SeqCst)
    }

    fn max_running(&self) -> u32 {
        self.inner.lock().expect("walk gate").max_running
    }

    fn idle(&self) -> bool {
        self.inner.lock().expect("walk gate").members.is_empty()
    }

    fn reset(&self) {
        let mut guard = self.inner.lock().expect("walk gate");
        guard.members.clear();
        guard.max_running = 0;
        guard.next_id = 1;
        self.entered.store(0, Ordering::SeqCst);
    }

    fn enter(self: &Arc<Self>, cancel: &Arc<AtomicBool>) -> Option<WalkPermit> {
        let mut guard = self.inner.lock().expect("walk gate");
        if cancel.load(Ordering::SeqCst) {
            return None;
        }
        let id = guard.next_id;
        guard.next_id = guard.next_id.wrapping_add(1);
        guard.members.push(WalkMember {
            id,
            cancel: Arc::clone(cancel),
        });
        self.entered.fetch_add(1, Ordering::SeqCst);
        guard.note_running();
        // Stay parked until the test releases the gate. Leaving early would
        // drop this walk before a stop-then-start can be counted.
        while guard.hold {
            guard = self.cv.wait(guard).expect("walk gate");
        }
        if cancel.load(Ordering::SeqCst) {
            guard.members.retain(|member| member.id != id);
            return None;
        }
        Some(WalkPermit {
            gate: Arc::clone(self),
            id,
        })
    }

    fn leave(&self, id: u64) {
        let mut guard = self.inner.lock().expect("walk gate");
        guard.members.retain(|member| member.id != id);
    }
}

#[cfg(test)]
impl WalkInner {
    fn note_running(&mut self) {
        let running = self
            .members
            .iter()
            .filter(|member| !member.cancel.load(Ordering::SeqCst))
            .count() as u32;
        self.max_running = self.max_running.max(running);
    }
}

#[cfg(test)]
impl Drop for WalkPermit {
    fn drop(&mut self) {
        self.gate.leave(self.id);
    }
}

#[derive(Clone)]
pub(crate) struct GitignoreSync {
    pub(crate) button: gtk::Button,
    pub(crate) sizer: gtk::Box,
    label: gtk::Label,
    spinner: gtk::Spinner,
    comparing: Rc<Cell<bool>>,
    /// Comparing and the spinner. Set only after [`BUSY_FACE_WAIT`] while still comparing.
    busy_face: Rc<Cell<bool>>,
    busy_timer: Rc<RefCell<Option<glib::SourceId>>>,
    applying: Rc<Cell<bool>>,
    git_job: Rc<Cell<bool>>,
    shown: Rc<Cell<bool>>,
    gen: Rc<Cell<u64>>,
    retries: Rc<Cell<u8>>,
    cancel: Rc<RefCell<Arc<AtomicBool>>>,
    workdir: Rc<RefCell<Option<PathBuf>>>,
    open_rel: Rc<RefCell<Option<PathBuf>>>,
    excludes_of: Rc<RefCell<Option<Rc<dyn Fn() -> Option<GlobalIgnoreFile>>>>>,
    ready: Rc<RefCell<Option<ReadyCompare>>>,
    undo: Rc<RefCell<Option<TrackingUndo>>>,
    on_event: Rc<RefCell<Option<Rc<dyn Fn(TrackingSyncEvent)>>>>,
    wired: Rc<Cell<bool>>,
    open_review: Rc<RefCell<Option<ReviewDialog>>>,
    undo_toast: Rc<RefCell<Option<adw::Toast>>>,
    pending_stop: Rc<Cell<usize>>,
    pending_start: Rc<Cell<usize>>,
    access: Rc<RefCell<String>>,
    probe_timer: Rc<RefCell<Option<glib::SourceId>>>,
    probe_busy: Rc<Cell<bool>>,
    probe_again: Rc<Cell<bool>>,
    probe_force: Rc<Cell<bool>>,
    probe_gen: Rc<Cell<u64>>,
    probe_cancel: Rc<RefCell<Arc<AtomicBool>>>,
    compare_job: Rc<RefCell<Option<JobHandle>>>,
    probe_job: Rc<RefCell<Option<JobHandle>>>,
    runner: JobRunner,
    #[cfg(test)]
    walk_gate: Arc<WalkOverlap>,
    probe_runs: Rc<Cell<u32>>,
    probed_stamp: Rc<RefCell<Option<IndexStamp>>>,
}

impl GitignoreSync {
    pub(crate) fn new() -> Self {
        let label = gtk::Label::new(Some(SYNC_LABEL));
        let spinner = gtk::Spinner::new();
        spinner.set_visible(false);
        spinner.set_width_request(16);
        spinner.set_height_request(16);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        row.append(&spinner);
        row.append(&label);
        let button = gtk::Button::builder()
            .child(&row)
            .has_frame(false)
            .sensitive(false)
            .visible(false)
            .tooltip_text(SYNC_TIP)
            .css_classes(["flat", "gitignore-sync"])
            .valign(gtk::Align::Center)
            .build();
        button.update_property(&[gtk::accessible::Property::Label(SYNC_LABEL)]);
        let sizer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        sizer.add_css_class("gitignore-sync-sizer");
        sizer.set_valign(gtk::Align::Center);
        sizer.set_visible(false);
        Self {
            button,
            sizer,
            label,
            spinner,
            comparing: Rc::new(Cell::new(false)),
            busy_face: Rc::new(Cell::new(false)),
            busy_timer: Rc::new(RefCell::new(None)),
            applying: Rc::new(Cell::new(false)),
            git_job: Rc::new(Cell::new(false)),
            shown: Rc::new(Cell::new(false)),
            gen: Rc::new(Cell::new(0)),
            retries: Rc::new(Cell::new(0)),
            cancel: Rc::new(RefCell::new(Arc::new(AtomicBool::new(false)))),
            workdir: Rc::new(RefCell::new(None)),
            open_rel: Rc::new(RefCell::new(None)),
            excludes_of: Rc::new(RefCell::new(None)),
            ready: Rc::new(RefCell::new(None)),
            undo: Rc::new(RefCell::new(None)),
            on_event: Rc::new(RefCell::new(None)),
            wired: Rc::new(Cell::new(false)),
            open_review: Rc::new(RefCell::new(None)),
            undo_toast: Rc::new(RefCell::new(None)),
            pending_stop: Rc::new(Cell::new(0)),
            pending_start: Rc::new(Cell::new(0)),
            access: Rc::new(RefCell::new(SYNC_LABEL.to_string())),
            probe_timer: Rc::new(RefCell::new(None)),
            probe_busy: Rc::new(Cell::new(false)),
            probe_again: Rc::new(Cell::new(false)),
            probe_force: Rc::new(Cell::new(false)),
            probe_gen: Rc::new(Cell::new(0)),
            probe_cancel: Rc::new(RefCell::new(Arc::new(AtomicBool::new(false)))),
            compare_job: Rc::new(RefCell::new(None)),
            probe_job: Rc::new(RefCell::new(None)),
            runner: JobRunner::new(),
            #[cfg(test)]
            walk_gate: Arc::new(WalkOverlap::new()),
            probe_runs: Rc::new(Cell::new(0)),
            probed_stamp: Rc::new(RefCell::new(None)),
        }
    }

    pub(crate) fn wire(&self) {
        if self.wired.replace(true) {
            return;
        }
        let sync = self.clone();
        self.button.connect_clicked(move |_| sync.on_click());
    }

    pub(crate) fn set_excludes_reader(&self, read: Rc<dyn Fn() -> Option<GlobalIgnoreFile>>) {
        *self.excludes_of.borrow_mut() = Some(read);
    }

    pub(crate) fn connect(&self, f: Rc<dyn Fn(TrackingSyncEvent)>) {
        *self.on_event.borrow_mut() = Some(f);
    }

    /// `rel` is the open file. `workdir` updates the repository when set.
    pub(crate) fn note_open(&self, rel: Option<&Path>, workdir: Option<&Path>) {
        let workdir_changed = if let Some(dir) = workdir {
            let next = dir.to_path_buf();
            let changed = self.workdir.borrow().as_ref() != Some(&next);
            *self.workdir.borrow_mut() = Some(next);
            changed
        } else {
            false
        };
        let next = rel.map(Path::to_path_buf);
        let changed = self.open_rel.borrow().as_ref() != next.as_ref();
        *self.open_rel.borrow_mut() = next;
        if changed {
            self.dismiss_review();
        }
        let name = rel
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str());
        let show = name == Some(".gitignore");
        let was = self.shown.get();
        if changed && self.comparing.get() {
            self.stop_compare();
        }
        if !show || changed {
            self.stop_probe();
            let _stamp = self.probed_stamp.borrow_mut().take();
        }
        if !show {
            self.clear_pending();
        }
        self.shown.set(show);
        self.button.set_visible(show);
        self.sizer.set_visible(show);
        if show && (!was || changed || workdir_changed) {
            self.schedule_probe(true);
        }
        self.paint();
    }

    /// The open `.gitignore` was written. One quiet compare follows.
    pub(crate) fn note_saved(&self) {
        if self.shown.get() {
            self.schedule_probe(true);
        }
    }

    /// The live status tick saw an index change. Skip the walk when the stamp matches.
    pub(crate) fn note_index_changed(&self) {
        if self.shown.get() {
            self.schedule_probe(false);
        }
    }

    pub(crate) fn set_git_job(&self, running: bool) {
        let was = self.git_job.replace(running);
        if running {
            self.dismiss_review();
            self.stop_probe();
        }
        if running && self.comparing.get() {
            self.stop_compare();
        }
        if was && !running {
            self.schedule_probe(true);
        }
        self.paint();
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn caption(&self) -> String {
        self.label.text().to_string()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn access_label(&self) -> String {
        self.access.borrow().clone()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn probe_runs(&self) -> u32 {
        self.probe_runs.get()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn probe_busy(&self) -> bool {
        self.probe_busy.get()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn counts(&self) -> Option<(usize, usize)> {
        self.ready
            .borrow()
            .as_ref()
            .map(|ready| (ready.plan.untrack.len(), ready.plan.add.len()))
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn plan(&self) -> Option<Plan> {
        self.ready.borrow().as_ref().map(|ready| ready.plan.clone())
    }

    /// Stage the chosen paths from the last compare, unless the index moved.
    pub(crate) fn apply_lists(&self, untrack: Vec<PathBuf>, add: Vec<PathBuf>) {
        if self.git_job.get() || self.applying.get() || self.comparing.get() {
            return;
        }
        let Some(ready) = self.ready.borrow().clone() else {
            return;
        };
        self.applying.set(true);
        self.paint();
        let sync = self.clone();
        spawn(
            move || {
                let opened = git::open_repository(&ready.repo).map_err(TrackingSyncError::Git)?;
                git::apply_tracking_sync_checked(&opened, ready.stamp, &untrack, &add)
            },
            move |result| {
                sync.applying.set(false);
                match result {
                    Ok(outcome) => {
                        sync.clear_pending();
                        sync.stop_probe();
                        *sync.undo.borrow_mut() = Some(outcome.undo.clone());
                        sync.show_undo_toast(outcome.untracked, outcome.added);
                        sync.emit(TrackingSyncEvent::Applied(outcome));
                    }
                    Err(TrackingSyncError::Locked) => sync.emit(TrackingSyncEvent::Locked),
                    Err(TrackingSyncError::Stale) => {
                        sync.retries.set(0);
                        sync.start_compare();
                    }
                    Err(err) => sync.emit(TrackingSyncEvent::Failed(err.to_string())),
                }
                sync.paint();
            },
        );
    }

    /// Restore the index rows the last apply saved.
    pub(crate) fn undo_last(&self) {
        if self.git_job.get() || self.applying.get() || self.comparing.get() {
            return;
        }
        let Some(undo) = self.undo.borrow().clone() else {
            return;
        };
        let Some(repo) = self.workdir.borrow().clone() else {
            return;
        };
        self.applying.set(true);
        self.paint();
        let sync = self.clone();
        spawn(
            move || {
                let opened = git::open_repository(&repo).map_err(TrackingSyncError::Git)?;
                git::undo_tracking_sync(&opened, &undo)
            },
            move |result| {
                sync.applying.set(false);
                match result {
                    Ok(()) => {
                        sync.undo.borrow_mut().take();
                        sync.ready.borrow_mut().take();
                        sync.emit(TrackingSyncEvent::Undone);
                    }
                    Err(TrackingSyncError::Locked) => sync.emit(TrackingSyncEvent::Locked),
                    Err(err) => sync.emit(TrackingSyncEvent::Failed(err.to_string())),
                }
                sync.paint();
            },
        );
    }

    fn on_click(&self) {
        if self.git_job.get() || self.applying.get() {
            return;
        }
        self.dismiss_review();
        self.stop_probe();
        if self.comparing.get() {
            self.stop_compare();
            self.paint();
            return;
        }
        self.retries.set(0);
        self.start_compare();
    }

    fn stop_compare(&self) {
        jobs::cancel_flag(&self.cancel);
        let job = self.compare_job.borrow_mut().take();
        drop(job);
        self.gen.set(self.gen.get().wrapping_add(1));
        self.comparing.set(false);
        self.drop_busy_face();
    }

    fn drop_busy_face(&self) {
        let pending = self.busy_timer.borrow_mut().take();
        if let Some(id) = pending {
            id.remove();
        }
        self.busy_face.set(false);
    }

    fn arm_busy_face(&self) {
        self.drop_busy_face();
        let sync = self.clone();
        let id = glib::timeout_add_local_once(BUSY_FACE_WAIT, move || {
            let _slot = sync.busy_timer.borrow_mut().take();
            if !sync.comparing.get() {
                return;
            }
            sync.busy_face.set(true);
            sync.paint();
        });
        *self.busy_timer.borrow_mut() = Some(id);
    }

    fn start_compare(&self) {
        self.stop_probe();
        let Some(repo) = self.workdir.borrow().clone() else {
            return;
        };
        let read = self.excludes_of.borrow().clone();
        let excludes = read.as_ref().and_then(|read| read());
        let gen = self.gen.get().wrapping_add(1);
        self.gen.set(gen);
        let cancel = jobs::install_flag(&self.cancel);
        self.comparing.set(true);
        self.ready.borrow_mut().take();
        self.arm_busy_face();
        #[cfg(test)]
        let gate = Arc::clone(&self.walk_gate);
        let sync = self.clone();
        let worker_cancel = Arc::clone(&cancel);
        let handle = self.runner.spawn(
            COMPARE_JOB,
            cancel,
            move || {
                #[cfg(test)]
                let _permit = match gate.enter(&worker_cancel) {
                    Some(permit) => permit,
                    None => return Ok(CompareDone::Cancelled),
                };
                run_compare(&repo, excludes.as_ref(), &worker_cancel)
            },
            move |result| {
                if gen != sync.gen.get() {
                    return;
                }
                sync.comparing.set(false);
                sync.drop_busy_face();
                let Some(result) = result else {
                    sync.emit(TrackingSyncEvent::Failed(
                        "The compare stopped before it finished.".to_string(),
                    ));
                    sync.paint();
                    return;
                };
                match result {
                    Ok(CompareDone::Ready(ready)) => {
                        sync.remember_ready(&ready);
                        *sync.ready.borrow_mut() = Some(*ready);
                        sync.retries.set(0);
                        sync.open_review_dialog();
                        sync.emit(TrackingSyncEvent::Compared);
                    }
                    Ok(CompareDone::Cancelled) => {}
                    Ok(CompareDone::Stale) => {
                        let cancelled = jobs::flag_is_set(&sync.cancel);
                        let again = sync.retries.get() < STALE_RETRIES
                            && sync.shown.get()
                            && !sync.git_job.get()
                            && !cancelled;
                        if again {
                            sync.retries.set(sync.retries.get().saturating_add(1));
                            sync.start_compare();
                            return;
                        }
                    }
                    Err(err) => sync.emit(TrackingSyncEvent::Failed(err)),
                }
                sync.paint();
            },
        );
        *self.compare_job.borrow_mut() = Some(handle);
    }

    fn paint(&self) {
        let busy = self.busy_face.get();
        let text = if busy { COMPARE_LABEL } else { SYNC_LABEL };
        self.label.set_text(text);
        self.spinner.set_visible(busy);
        self.spinner.set_spinning(busy);
        let comparing = self.comparing.get();
        let enabled =
            self.shown.get() && !self.git_job.get() && (comparing || !self.applying.get());
        self.button.set_sensitive(enabled);
        let stop = self.pending_stop.get();
        let start = self.pending_start.get();
        let pending = self.shown.get() && (stop > 0 || start > 0);
        if pending {
            self.button.add_css_class("suggested-action");
        } else {
            self.button.remove_css_class("suggested-action");
        }
        let access = if busy {
            COMPARE_LABEL
        } else if pending {
            STALE_ACCESS
        } else {
            SYNC_LABEL
        };
        *self.access.borrow_mut() = access.to_string();
        self.button
            .update_property(&[gtk::accessible::Property::Label(access)]);
        if pending {
            self.button
                .set_tooltip_text(Some(&pending_tip(stop, start)));
        } else {
            self.button.set_tooltip_text(Some(SYNC_TIP));
        }
    }

    fn remember_ready(&self, ready: &ReadyCompare) {
        self.pending_stop.set(ready.review.untrack.total());
        self.pending_start.set(ready.review.add.total());
        *self.probed_stamp.borrow_mut() = Some(ready.stamp);
    }

    fn clear_pending(&self) {
        self.pending_stop.set(0);
        self.pending_start.set(0);
    }

    /// `force` walks even when the index stamp is unchanged (open or save).
    fn schedule_probe(&self, force: bool) {
        if !self.shown.get() || self.workdir.borrow().is_none() {
            return;
        }
        if self.comparing.get() || self.applying.get() || self.git_job.get() {
            return;
        }
        if force {
            self.probe_force.set(true);
        }
        if self.probe_busy.get() {
            self.probe_again.set(true);
            return;
        }
        let pending = self.probe_timer.borrow_mut().take();
        if let Some(id) = pending {
            id.remove();
        }
        let sync = self.clone();
        let id = glib::timeout_add_local_once(probe_debounce(), move || {
            let _slot = sync.probe_timer.borrow_mut().take();
            sync.start_probe();
        });
        *self.probe_timer.borrow_mut() = Some(id);
    }

    fn stop_probe(&self) {
        let pending = self.probe_timer.borrow_mut().take();
        if let Some(id) = pending {
            id.remove();
        }
        self.probe_again.set(false);
        self.probe_force.set(false);
        if self.probe_busy.get() {
            jobs::cancel_flag(&self.probe_cancel);
            let job = self.probe_job.borrow_mut().take();
            drop(job);
            self.probe_gen.set(self.probe_gen.get().wrapping_add(1));
            self.probe_busy.set(false);
        }
    }

    fn start_probe(&self) {
        if !self.shown.get() || self.comparing.get() || self.applying.get() || self.git_job.get() {
            self.probe_force.set(false);
            return;
        }
        let Some(repo) = self.workdir.borrow().clone() else {
            return;
        };
        let read = self.excludes_of.borrow().clone();
        let excludes = read.as_ref().and_then(|read| read());
        let force = self.probe_force.replace(false);
        let known = *self.probed_stamp.borrow();
        let gen = self.probe_gen.get().wrapping_add(1);
        self.probe_gen.set(gen);
        let cancel = jobs::install_flag(&self.probe_cancel);
        self.probe_busy.set(true);
        self.probe_runs.set(self.probe_runs.get().saturating_add(1));
        #[cfg(test)]
        let gate = Arc::clone(&self.walk_gate);
        let sync = self.clone();
        let worker_cancel = Arc::clone(&cancel);
        let handle = self.runner.spawn(
            PROBE_JOB,
            cancel,
            move || {
                #[cfg(test)]
                let _permit = match gate.enter(&worker_cancel) {
                    Some(permit) => permit,
                    None => return Ok(ProbeDone::Cancelled),
                };
                run_probe(&repo, excludes.as_ref(), &worker_cancel, force, known)
            },
            move |result| {
                if gen != sync.probe_gen.get() {
                    return;
                }
                sync.probe_busy.set(false);
                if let Some(Ok(ProbeDone::Ready(ready))) = result {
                    if sync.shown.get() {
                        sync.remember_ready(&ready);
                        *sync.ready.borrow_mut() = Some(*ready);
                    }
                }
                sync.paint();
                let again = sync.probe_again.replace(false);
                let follow = again
                    && sync.shown.get()
                    && !sync.comparing.get()
                    && !sync.applying.get()
                    && !sync.git_job.get();
                if follow {
                    sync.schedule_probe(false);
                }
            },
        );
        *self.probe_job.borrow_mut() = Some(handle);
    }

    fn open_review_dialog(&self) {
        if self.button.root().is_none() || !self.shown.get() {
            return;
        }
        let Some(ready) = self.ready.borrow().clone() else {
            return;
        };
        self.dismiss_review();
        let review = tracking_review::build_dialog(&ready.review);
        let dialog = review.dialog.clone();
        let cancel = review.cancel.clone();
        let apply_btn = review.apply_btn.clone();
        let sync = self.clone();
        cancel.connect_clicked(move |_| sync.dismiss_review());
        let sync = self.clone();
        apply_btn.connect_clicked(move |_| {
            let chosen = {
                let slot = sync.open_review.borrow();
                slot.as_ref().map(ReviewDialog::collect)
            };
            sync.dismiss_review();
            if let Some((untrack, add)) = chosen {
                sync.apply_lists(untrack, add);
            }
        });
        let sync = self.clone();
        let expected = dialog.clone();
        dialog.connect_closed(move |_| {
            let same = {
                let slot = sync.open_review.borrow();
                slot.as_ref().is_some_and(|open| open.dialog == expected)
            };
            if same {
                sync.open_review.borrow_mut().take();
            }
        });
        *self.open_review.borrow_mut() = Some(review);
        dialog.present(Some(&self.button));
    }

    fn dismiss_review(&self) {
        let open = self.open_review.borrow_mut().take();
        if let Some(open) = open {
            open.dialog.close();
        }
    }

    fn show_undo_toast(&self, stopped: usize, started: usize) {
        let text = format!("Stopped tracking {stopped}, started tracking {started}");
        let toast = adw::Toast::new(&text);
        toast.set_button_label(Some("Undo"));
        toast.set_timeout(30);
        let sync = self.clone();
        toast.connect_button_clicked(move |_| sync.undo_last());
        *self.undo_toast.borrow_mut() = Some(toast.clone());
        if let Some(overlay) = toast_host(&self.button) {
            deliver_overlay_toast(&overlay, toast);
        }
    }

    #[cfg(test)]
    pub(crate) fn show_undo_toast_for_test(&self, stopped: usize, started: usize) {
        self.show_undo_toast(stopped, started);
    }

    #[cfg(test)]
    pub(crate) fn dismiss_undo_toast_for_test(&self) {
        let toast = self.undo_toast.borrow().clone();
        if let Some(toast) = toast {
            toast.dismiss();
        }
    }

    #[cfg(test)]
    pub(crate) fn hold_walk_for_test(&self, hold: bool) {
        self.walk_gate.set_hold(hold);
    }

    #[cfg(test)]
    pub(crate) fn review_open(&self) -> bool {
        self.open_review.borrow().is_some()
    }

    #[cfg(test)]
    pub(crate) fn review_row_checked(&self, rel: &str) -> Option<bool> {
        self.open_review.borrow().as_ref().and_then(|review| {
            review
                .rows
                .iter()
                .find(|(path, _)| path == rel)
                .map(|(_, check)| check.is_active())
        })
    }

    #[cfg(test)]
    pub(crate) fn review_subtitle(&self) -> Option<String> {
        self.open_review
            .borrow()
            .as_ref()
            .map(|review| review.titles.subtitle().to_string())
    }

    #[cfg(test)]
    pub(crate) fn review_body(&self) -> Option<String> {
        self.open_review
            .borrow()
            .as_ref()
            .map(|review| review.body.text().to_string())
    }

    #[cfg(test)]
    pub(crate) fn review_click_add_select_all(&self) {
        let button = self
            .open_review
            .borrow()
            .as_ref()
            .map(|review| review.add_select_all.clone());
        if let Some(button) = button {
            button.emit_clicked();
        }
    }

    #[cfg(test)]
    pub(crate) fn review_click_cancel(&self) {
        let button = self
            .open_review
            .borrow()
            .as_ref()
            .map(|review| review.cancel.clone());
        if let Some(button) = button {
            button.emit_clicked();
        }
    }

    #[cfg(test)]
    pub(crate) fn review_click_apply(&self) {
        let button = self
            .open_review
            .borrow()
            .as_ref()
            .map(|review| review.apply_btn.clone());
        if let Some(button) = button {
            button.emit_clicked();
        }
    }

    #[cfg(test)]
    pub(crate) fn undo_toast_title(&self) -> Option<String> {
        self.undo_toast
            .borrow()
            .as_ref()
            .and_then(|toast| toast.title().map(|text| text.to_string()))
    }

    #[cfg(test)]
    pub(crate) fn undo_toast_button(&self) -> Option<String> {
        self.undo_toast
            .borrow()
            .as_ref()
            .and_then(|toast| toast.button_label().map(|text| text.to_string()))
    }

    #[cfg(test)]
    pub(crate) fn click_undo_toast(&self) {
        let toast = self.undo_toast.borrow().clone();
        if let Some(toast) = toast {
            toast.emit_by_name::<()>("button-clicked", &[]);
        }
    }

    fn emit(&self, event: TrackingSyncEvent) {
        let Some(hook) = self.on_event.borrow().clone() else {
            return;
        };
        hook(event);
    }
}

enum CompareDone {
    // The review model is large. Keep the other variants small.
    Ready(Box<ReadyCompare>),
    Cancelled,
    Stale,
}

fn run_compare(
    repo_path: &Path,
    excludes: Option<&GlobalIgnoreFile>,
    cancel: &AtomicBool,
) -> Result<CompareDone, String> {
    if cancel.load(Ordering::Relaxed) {
        return Ok(CompareDone::Cancelled);
    }
    let repo = git::open_repository(repo_path).map_err(|err| err.to_string())?;
    let rules = IgnoreRules::from_parts(&repo, excludes);
    let stamp = git::index_stamp(&repo);
    let Some(plan) = tracking_sync::tracking_sync_plan_cancel(&repo, &rules, cancel) else {
        return Ok(CompareDone::Cancelled);
    };
    if cancel.load(Ordering::Relaxed) {
        return Ok(CompareDone::Cancelled);
    }
    if git::index_stamp(&repo) != stamp {
        return Ok(CompareDone::Stale);
    }
    let review = review_model::from_plan(&plan, repo_path);
    Ok(CompareDone::Ready(Box::new(ReadyCompare {
        #[cfg(test)]
        plan,
        stamp,
        review,
        repo: repo_path.to_path_buf(),
    })))
}

fn pending_tip(stop: usize, start: usize) -> String {
    format!("{stop} to stop, {start} to start")
}

enum ProbeDone {
    // The review model is large. Keep the other variants small.
    Ready(Box<ReadyCompare>),
    Unchanged,
    Cancelled,
    Stale,
}

fn run_probe(
    repo_path: &Path,
    excludes: Option<&GlobalIgnoreFile>,
    cancel: &AtomicBool,
    force: bool,
    known: Option<IndexStamp>,
) -> Result<ProbeDone, String> {
    if cancel.load(Ordering::Relaxed) {
        return Ok(ProbeDone::Cancelled);
    }
    if !force {
        if let Some(known) = known {
            let repo = git::open_repository(repo_path).map_err(|err| err.to_string())?;
            if git::index_stamp(&repo) == known {
                return Ok(ProbeDone::Unchanged);
            }
        }
    }
    let mut retries = 0u8;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(ProbeDone::Cancelled);
        }
        match run_compare(repo_path, excludes, cancel)? {
            CompareDone::Ready(ready) => return Ok(ProbeDone::Ready(ready)),
            CompareDone::Cancelled => return Ok(ProbeDone::Cancelled),
            CompareDone::Stale => {
                if retries >= STALE_RETRIES {
                    return Ok(ProbeDone::Stale);
                }
                retries = retries.saturating_add(1);
            }
        }
    }
}

const TOAST_POST_KEY: &str = "gm-toast-post";

/// Window installs this so Sync tracking's Undo toast uses the same poster.
pub(crate) fn install_toast_poster(
    overlay: &adw::ToastOverlay,
    post: impl Fn(adw::Toast) + 'static,
) {
    let post: Rc<dyn Fn(adw::Toast)> = Rc::new(post);
    unsafe {
        overlay.set_data(TOAST_POST_KEY, post);
    }
}

pub(crate) fn deliver_overlay_toast(overlay: &adw::ToastOverlay, toast: adw::Toast) {
    let hook = unsafe { overlay.data::<Rc<dyn Fn(adw::Toast)>>(TOAST_POST_KEY) };
    if let Some(hook) = hook {
        let hook = unsafe { hook.as_ref() }.clone();
        hook(toast);
        return;
    }
    overlay.add_toast(toast);
}

fn toast_host(start: &impl IsA<gtk::Widget>) -> Option<adw::ToastOverlay> {
    let mut current = Some(start.clone().upcast::<gtk::Widget>());
    while let Some(widget) = current {
        if let Ok(overlay) = widget.clone().downcast::<adw::ToastOverlay>() {
            return Some(overlay);
        }
        current = widget.parent();
    }
    None
}

/// Apply and undo stay on this worker. The compare and the probe use [`JobRunner`].
fn spawn<T, F, H>(work: F, done: H)
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
    H: Fn(T) + 'static,
{
    // glib 0.22 has no `MainContext::channel`. The worker sends on a channel.
    // A glib timeout on the main context delivers that value. GTK objects stay
    // on this thread.
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    let receiver = Rc::new(RefCell::new(Some(receiver)));
    glib::timeout_add_local(Duration::from_millis(16), move || {
        let message = {
            let mut slot = receiver.borrow_mut();
            let status = slot.as_ref().map(|incoming| incoming.try_recv());
            match status {
                Some(Ok(value)) => Some(value),
                Some(Err(TryRecvError::Empty)) => None,
                Some(Err(TryRecvError::Disconnected)) | None => {
                    slot.take();
                    None
                }
            }
        };
        let Some(message) = message else {
            let gone = receiver.borrow().is_none();
            if gone {
                return glib::ControlFlow::Break;
            }
            return glib::ControlFlow::Continue;
        };
        done(message);
        glib::ControlFlow::Break
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Releases parked walks if the test fails before it does.
    struct ReleaseHold(Arc<WalkOverlap>);

    impl Drop for ReleaseHold {
        fn drop(&mut self) {
            self.0.set_hold(false);
        }
    }

    fn sync_for_walks() -> GitignoreSync {
        let _ = adw::init();
        set_probe_debounce_for_test(Some(1));
        let sync = GitignoreSync::new();
        sync.shown.set(true);
        *sync.workdir.borrow_mut() = Some(std::env::temp_dir());
        sync
    }

    fn wait_entered(sync: &GitignoreSync, count: u32) {
        let gate = Arc::clone(&sync.walk_gate);
        crate::test_support::pump_until_for(
            || format!("walks entered {count}, now {}", gate.entered()),
            30_000,
            || gate.entered() >= count,
        );
    }

    fn wait_idle(sync: &GitignoreSync) {
        let gate = Arc::clone(&sync.walk_gate);
        crate::test_support::pump_until_for(
            || "the cancelled walk left".to_string(),
            30_000,
            || gate.idle(),
        );
    }

    #[test]
    fn probe_debounce_stays_200ms() {
        assert_eq!(PROBE_DEBOUNCE, Duration::from_millis(200));
    }

    #[test]
    fn busy_face_waits_300ms() {
        assert_eq!(BUSY_FACE_WAIT, Duration::from_millis(300));
    }

    fn face_is_sync(sync: &GitignoreSync) -> bool {
        sync.label.text().as_str() == SYNC_LABEL
            && !sync.spinner.is_visible()
            && !sync.spinner.is_spinning()
            && !sync.busy_face.get()
            && sync.access_label() == SYNC_LABEL
    }

    /// A compare that stops before the wait never shows Comparing.
    #[gtk::test]
    fn fast_compare_skips_the_busy_face() {
        let sync = sync_for_walks();
        sync.button.set_visible(true);
        sync.start_compare();
        assert!(
            face_is_sync(&sync),
            "a compare that has not waited flashed Comparing"
        );
        sync.stop_compare();
        sync.paint();
        assert!(
            sync.busy_timer.borrow().is_none(),
            "the wait was still armed"
        );
        assert!(face_is_sync(&sync));
        crate::test_support::pump_for(380);
        assert!(
            face_is_sync(&sync),
            "Comparing appeared after the compare had stopped"
        );
        wait_idle(&sync);
    }

    /// A compare that is still running after the wait shows Comparing.
    #[gtk::test]
    fn slow_compare_shows_the_busy_face() {
        let sync = sync_for_walks();
        sync.button.set_visible(true);
        let _release = ReleaseHold(Arc::clone(&sync.walk_gate));
        sync.walk_gate.set_hold(true);
        let started = std::time::Instant::now();
        sync.start_compare();
        assert!(face_is_sync(&sync));
        // Wait on the face itself, then prove it waited. A fixed pump window
        // can overrun the 300ms wait on a loaded run.
        crate::test_support::pump_until_for(
            || format!("busy face {}", sync.label.text()),
            30_000,
            || sync.busy_face.get(),
        );
        assert!(
            started.elapsed() >= BUSY_FACE_WAIT,
            "Comparing showed after {:?}, before the wait",
            started.elapsed()
        );
        assert_eq!(sync.label.text().as_str(), COMPARE_LABEL);
        assert!(
            sync.spinner.is_visible() && sync.spinner.is_spinning(),
            "visible {} spinning {}",
            sync.spinner.is_visible(),
            sync.spinner.is_spinning()
        );
        assert_eq!(sync.access_label(), COMPARE_LABEL);
        assert!(sync.comparing.get());
        sync.stop_compare();
        sync.paint();
        assert!(face_is_sync(&sync));
        sync.walk_gate.set_hold(false);
        wait_idle(&sync);
    }

    /// Stop, then start at once. The cancelled walk stays cancelled.
    #[gtk::test]
    fn stop_then_start_runs_one_walk() {
        let sync = sync_for_walks();
        let _release = ReleaseHold(Arc::clone(&sync.walk_gate));
        sync.walk_gate.set_hold(true);
        sync.start_probe();
        wait_entered(&sync, 1);
        sync.stop_probe();
        sync.start_probe();
        wait_entered(&sync, 2);
        assert_eq!(
            sync.walk_gate.max_running(),
            1,
            "a new probe walk left the cancelled one running"
        );
        assert_eq!(sync.probe_runs(), 2);
        sync.stop_probe();
        sync.walk_gate.set_hold(false);
        wait_idle(&sync);

        sync.walk_gate.reset();
        sync.walk_gate.set_hold(true);
        sync.start_compare();
        wait_entered(&sync, 1);
        sync.stop_compare();
        sync.start_compare();
        wait_entered(&sync, 2);
        assert_eq!(
            sync.walk_gate.max_running(),
            1,
            "a new compare walk left the cancelled one running"
        );
        sync.stop_compare();
        sync.walk_gate.set_hold(false);
        wait_idle(&sync);
    }
}
