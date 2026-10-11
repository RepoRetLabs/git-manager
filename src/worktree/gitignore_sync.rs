//! Preview button that compares tracking with ignore rules off the main thread.
//!
//! The button is shown only while the open file is named `.gitignore`.
//! A click builds an [`IgnoreRules`] snapshot on a worker and walks there.
//! A second click, a file change, or a git job cancels that walk. The review
//! lists what would change. Apply and undo write the index on a worker.
//! A lock writes nothing. The file is not saved or edited.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;
use gtk::glib::prelude::Cast;
#[cfg(test)]
use gtk::glib::prelude::ObjectExt;
#[cfg(test)]
use gtk::prelude::CheckButtonExt;
use gtk::prelude::{ButtonExt, WidgetExt};

use super::ignore::IgnoreRules;
use super::tracking_review::{self, ReviewDialog};
use super::tracking_sync::{self, Plan};
use crate::git::{self, IndexStamp, SyncOutcome, TrackingSyncError, TrackingUndo};

const SYNC_LABEL: &str = "Sync tracking…";
const COMPARE_LABEL: &str = "Comparing…";
const SYNC_TIP: &str = "Compare tracked files with these ignore rules";
/// Automatic recomputes when the index moves during a compare.
const STALE_RETRIES: u8 = 2;

/// What the window paints after a worker finishes.
#[derive(Clone, Debug)]
#[cfg_attr(not(test), allow(dead_code))] // apply and undo emit these; the dialog calls them
pub(crate) enum TrackingSyncEvent {
    Compared,
    Applied(SyncOutcome),
    Undone,
    Locked,
    Failed(String),
}

/// One finished compare. Apply refuses it when the stamp no longer matches.
#[derive(Clone, Debug)]
#[cfg_attr(not(test), allow(dead_code))] // the dialog reads the plan; tests read it now
pub(crate) struct ReadyCompare {
    pub(crate) plan: Plan,
    pub(crate) stamp: IndexStamp,
    review: tracking_review::ReviewModel,
    repo: PathBuf,
}

#[derive(Clone)]
pub(crate) struct GitignoreSync {
    pub(crate) button: gtk::Button,
    pub(crate) sizer: gtk::Box,
    label: gtk::Label,
    spinner: gtk::Spinner,
    comparing: Rc<Cell<bool>>,
    applying: Rc<Cell<bool>>,
    git_job: Rc<Cell<bool>>,
    shown: Rc<Cell<bool>>,
    gen: Rc<Cell<u64>>,
    retries: Rc<Cell<u8>>,
    cancel: Arc<AtomicBool>,
    workdir: Rc<RefCell<Option<PathBuf>>>,
    open_rel: Rc<RefCell<Option<PathBuf>>>,
    excludes_of: Rc<RefCell<Option<Rc<dyn Fn() -> Option<PathBuf>>>>>,
    ready: Rc<RefCell<Option<ReadyCompare>>>,
    undo: Rc<RefCell<Option<TrackingUndo>>>,
    on_event: Rc<RefCell<Option<Rc<dyn Fn(TrackingSyncEvent)>>>>,
    wired: Rc<Cell<bool>>,
    open_review: Rc<RefCell<Option<ReviewDialog>>>,
    undo_toast: Rc<RefCell<Option<adw::Toast>>>,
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
        sizer.set_margin_start(8);
        sizer.set_visible(false);
        Self {
            button,
            sizer,
            label,
            spinner,
            comparing: Rc::new(Cell::new(false)),
            applying: Rc::new(Cell::new(false)),
            git_job: Rc::new(Cell::new(false)),
            shown: Rc::new(Cell::new(false)),
            gen: Rc::new(Cell::new(0)),
            retries: Rc::new(Cell::new(0)),
            cancel: Arc::new(AtomicBool::new(false)),
            workdir: Rc::new(RefCell::new(None)),
            open_rel: Rc::new(RefCell::new(None)),
            excludes_of: Rc::new(RefCell::new(None)),
            ready: Rc::new(RefCell::new(None)),
            undo: Rc::new(RefCell::new(None)),
            on_event: Rc::new(RefCell::new(None)),
            wired: Rc::new(Cell::new(false)),
            open_review: Rc::new(RefCell::new(None)),
            undo_toast: Rc::new(RefCell::new(None)),
        }
    }

    pub(crate) fn wire(&self) {
        if self.wired.replace(true) {
            return;
        }
        let sync = self.clone();
        self.button.connect_clicked(move |_| sync.on_click());
    }

    pub(crate) fn set_excludes_reader(&self, read: Rc<dyn Fn() -> Option<PathBuf>>) {
        *self.excludes_of.borrow_mut() = Some(read);
    }

    pub(crate) fn connect(&self, f: Rc<dyn Fn(TrackingSyncEvent)>) {
        *self.on_event.borrow_mut() = Some(f);
    }

    /// `rel` is the open file. `workdir` updates the repository when set.
    pub(crate) fn note_open(&self, rel: Option<&Path>, workdir: Option<&Path>) {
        if let Some(dir) = workdir {
            *self.workdir.borrow_mut() = Some(dir.to_path_buf());
        }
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
        if changed && self.comparing.get() {
            self.stop_compare();
        }
        self.shown.set(show);
        self.button.set_visible(show);
        self.sizer.set_visible(show);
        self.paint();
    }

    pub(crate) fn set_git_job(&self, running: bool) {
        self.git_job.set(running);
        if running {
            self.dismiss_review();
        }
        if running && self.comparing.get() {
            self.stop_compare();
        }
        self.paint();
    }

    #[must_use]
    #[cfg_attr(not(test), allow(dead_code))] // tests read the label text
    pub(crate) fn caption(&self) -> String {
        self.label.text().to_string()
    }

    #[must_use]
    #[cfg_attr(not(test), allow(dead_code))] // tests and the dialog read the counts
    pub(crate) fn counts(&self) -> Option<(usize, usize)> {
        self.ready
            .borrow()
            .as_ref()
            .map(|ready| (ready.plan.untrack.len(), ready.plan.add.len()))
    }

    #[must_use]
    #[cfg_attr(not(test), allow(dead_code))] // tests and the dialog read the plan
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
                        *sync.undo.borrow_mut() = Some(outcome.undo.clone());
                        sync.show_undo_toast(outcome.untracked, outcome.added);
                        sync.emit(TrackingSyncEvent::Applied(outcome));
                    }
                    Err(TrackingSyncError::Locked) => sync.emit(TrackingSyncEvent::Locked),
                    Err(TrackingSyncError::Stale) => {
                        sync.retries.set(0);
                        sync.start_compare();
                    }
                    Err(TrackingSyncError::Git(err)) => {
                        sync.emit(TrackingSyncEvent::Failed(err.to_string()));
                    }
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
        if self.comparing.get() {
            self.stop_compare();
            self.paint();
            return;
        }
        self.retries.set(0);
        self.start_compare();
    }

    fn stop_compare(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        self.gen.set(self.gen.get().wrapping_add(1));
        self.comparing.set(false);
    }

    fn start_compare(&self) {
        let Some(repo) = self.workdir.borrow().clone() else {
            return;
        };
        let read = self.excludes_of.borrow().clone();
        let excludes = read.as_ref().and_then(|read| read());
        let gen = self.gen.get().wrapping_add(1);
        self.gen.set(gen);
        self.cancel.store(false, Ordering::SeqCst);
        self.comparing.set(true);
        self.ready.borrow_mut().take();
        self.paint();
        let cancel = Arc::clone(&self.cancel);
        let sync = self.clone();
        spawn(
            move || run_compare(&repo, excludes.as_deref(), &cancel),
            move |result| {
                if gen != sync.gen.get() {
                    return;
                }
                sync.comparing.set(false);
                match result {
                    Ok(CompareDone::Ready(ready)) => {
                        *sync.ready.borrow_mut() = Some(*ready);
                        sync.retries.set(0);
                        sync.open_review_dialog();
                        sync.emit(TrackingSyncEvent::Compared);
                    }
                    Ok(CompareDone::Cancelled) => {}
                    Ok(CompareDone::Stale) => {
                        let again = sync.retries.get() < STALE_RETRIES
                            && sync.shown.get()
                            && !sync.git_job.get()
                            && !sync.cancel.load(Ordering::SeqCst);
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
    }

    fn paint(&self) {
        let comparing = self.comparing.get();
        let text = if comparing { COMPARE_LABEL } else { SYNC_LABEL };
        self.label.set_text(text);
        self.spinner.set_visible(comparing);
        self.spinner.set_spinning(comparing);
        let enabled =
            self.shown.get() && !self.git_job.get() && (comparing || !self.applying.get());
        self.button.set_sensitive(enabled);
        self.button
            .update_property(&[gtk::accessible::Property::Label(text)]);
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
            overlay.add_toast(toast);
        }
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
    excludes: Option<&Path>,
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
    let review = tracking_review::from_plan(&plan, repo_path);
    Ok(CompareDone::Ready(Box::new(ReadyCompare {
        plan,
        stamp,
        review,
        repo: repo_path.to_path_buf(),
    })))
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
