//! Clone from GitHub panel (clone step 6, doc §4 "Clone dialog").
//!
//! A non-modal window: help line, monospace URL box with a gutter that
//! numbers non-empty lines, an inline error line, Cancel and Clone.
//! Clone queues every line and the panel stays open with one row per
//! repository (step 7): waiting, cloning, or failed with Retry. Before it
//! queues, Clone checks each line anonymously on a worker thread with a
//! spinner on the button (step 7c). Closing
//! it never touches running clones (R6.3). The header button and Ctrl+D open it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
#[cfg(test)]
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(test)]
use std::sync::Mutex;
use std::sync::{mpsc, Arc};
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;
use gtk::glib::clone;

use crate::github::{
    check_public, clone_lines_error_copy, clone_refused_as_not_public, parse_clone_lines,
    AnonymousLookup, CloneLineProblem, GithubRepoRef, PublicCheck,
};
use crate::library::clone_batch::{CloneBatch, RowState};
use crate::library::clone_queue::CloneQueue;

pub(crate) const PANEL_TITLE: &str = "Clone from GitHub";
pub(crate) const PANEL_HELP: &str = "Paste public GitHub repository URLs, one per line.";
pub(crate) const PANEL_PLACEHOLDER: &str = "https://github.com/owner/repo";
/// Row X tooltip and the row text for a repository the host refused.
pub(crate) const ROW_CANCEL_TIP: &str = "Cancel this clone";
pub(crate) const ROW_RETRY: &str = "Retry";
pub(crate) const NOT_PUBLIC_COPY: &str = "Can't be found or isn't public.";
pub(crate) const RATE_LIMITED_COPY: &str =
    "GitHub is limiting checks right now. Try again in a few minutes.";
pub(crate) const UNREACHABLE_COPY: &str =
    "Couldn't reach GitHub. Check your connection and try again.";
pub(crate) const CHECKING_LABEL: &str = "Checking repositories";
pub(crate) const PANEL_WIDTH: i32 = 594;

/// The anonymous public check the panel runs off the window thread.
pub(crate) type Lookup = Arc<dyn AnonymousLookup + Send + Sync>;
pub(crate) const PANEL_HEIGHT: i32 = 428;

/// Gutter text: non-empty lines are numbered 1, 2, 3 in order; blank
/// lines stay blank so the numbers line up with the text.
#[must_use]
pub(crate) fn gutter_text(text: &str) -> String {
    let mut next = 0;
    let mut out = Vec::new();
    for line in text.split('\n') {
        if line.trim().is_empty() {
            out.push(String::new());
        } else {
            next += 1;
            out.push(next.to_string());
        }
    }
    out.join("\n")
}

/// Why a valid URL cannot be queued (R6.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Known {
    Queued,
    Cloned,
}

/// What Clone does with the box: the repositories to queue in line order,
/// or the error line and the buffer line (1-based) to put the cursor on.
/// `known` says a repository is already queued or already cloned.
pub(crate) fn clone_submit(
    text: &str,
    known: &dyn Fn(&GithubRepoRef) -> Option<Known>,
) -> Result<Vec<(usize, GithubRepoRef)>, (String, usize)> {
    let lines = parse_clone_lines(text);
    let bad: Vec<usize> = lines
        .iter()
        .filter(|(_, parsed)| parsed.is_err())
        .map(|(line, _)| *line)
        .collect();
    if let Some(first) = bad.first() {
        let copy = clone_lines_error_copy(&bad, CloneLineProblem::NotGithubUrl).unwrap_or_default();
        return Err((copy, *first));
    }
    let mut repos: Vec<(usize, GithubRepoRef)> = Vec::new();
    for (line, parsed) in lines {
        let Ok(repo) = parsed else { continue };
        let slug = repo.slug();
        if let Some((first, _)) = repos
            .iter()
            .find(|(_, seen)| seen.slug().eq_ignore_ascii_case(&slug))
        {
            return Err((format!("Line {line} repeats line {first}."), line));
        }
        match known(&repo) {
            Some(Known::Queued) => {
                return Err((format!("Line {line} is already in the queue."), line));
            }
            Some(Known::Cloned) => return Err((format!("Line {line} is already cloned."), line)),
            None => repos.push((line, repo)),
        }
    }
    if repos.is_empty() {
        return Err((String::new(), 1));
    }
    Ok(repos)
}

/// The error line after the public check, and the buffer lines (1-based)
/// whose gutter numbers turn red. Lines GitHub answered for come first;
/// a rate limit or a network failure is not the line's fault, so it marks
/// no line.
#[must_use]
pub(crate) fn check_copy(checked: &[(usize, PublicCheck)]) -> Option<(String, Vec<usize>)> {
    let hidden: Vec<usize> = checked
        .iter()
        .filter(|(_, check)| *check == PublicCheck::NotPublic)
        .map(|(line, _)| *line)
        .collect();
    if let Some(copy) = clone_lines_error_copy(&hidden, CloneLineProblem::NotPublic) {
        return Some((copy, hidden));
    }
    if checked
        .iter()
        .any(|(_, check)| *check == PublicCheck::RateLimited)
    {
        return Some((RATE_LIMITED_COPY.to_string(), Vec::new()));
    }
    checked
        .iter()
        .any(|(_, check)| matches!(check, PublicCheck::Unreachable(_)))
        .then(|| (UNREACHABLE_COPY.to_string(), Vec::new()))
}

/// Number the gutter: one label per buffer line, so a bad line's number
/// can carry the `error` class (doc L171). Reuses existing child labels
/// across edits to avoid tearing down and reallocating widgets on every
/// keystroke.
pub(crate) fn paint_gutter(gutter: &gtk::Box, text: &str, bad: &[usize]) {
    let mut cursor = gutter.first_child();
    for (index, number) in gutter_text(text).split('\n').enumerate() {
        let label = match cursor.take() {
            Some(widget) => {
                cursor = widget.next_sibling();
                match widget.downcast::<gtk::Label>() {
                    Ok(existing) => {
                        if existing.label().as_str() != number {
                            existing.set_label(number);
                        }
                        existing
                    }
                    Err(other) => {
                        gutter.remove(&other);
                        let fresh = gtk::Label::builder()
                            .label(number)
                            .xalign(1.0)
                            .width_chars(1)
                            .css_classes(["monospace", "dim-label"])
                            .build();
                        gutter.append(&fresh);
                        fresh
                    }
                }
            }
            None => {
                let fresh = gtk::Label::builder()
                    .label(number)
                    .xalign(1.0)
                    .width_chars(1)
                    .css_classes(["monospace", "dim-label"])
                    .build();
                gutter.append(&fresh);
                fresh
            }
        };
        if bad.contains(&(index + 1)) {
            if label.has_css_class("dim-label") {
                label.remove_css_class("dim-label");
            }
            if !label.has_css_class("error") {
                label.add_css_class("error");
            }
        } else {
            if label.has_css_class("error") {
                label.remove_css_class("error");
            }
            if !label.has_css_class("dim-label") {
                label.add_css_class("dim-label");
            }
        }
    }
    while let Some(extra) = cursor {
        cursor = extra.next_sibling();
        gutter.remove(&extra);
    }
}

/// What a key press in the panel does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PanelKey {
    /// Escape: close without cloning.
    Close,
    /// Ctrl+Enter anywhere, or Enter outside the URL box: run Clone.
    Clone,
    /// Anything else, including Enter in the box (a new line).
    Pass,
}

#[must_use]
pub(crate) fn panel_key(key: gtk::gdk::Key, ctrl: bool, in_box: bool) -> PanelKey {
    let enter = matches!(
        key,
        gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter | gtk::gdk::Key::ISO_Enter
    );
    if key == gtk::gdk::Key::Escape {
        PanelKey::Close
    } else if enter && (ctrl || !in_box) {
        PanelKey::Clone
    } else {
        PanelKey::Pass
    }
}

pub(crate) struct ClonePanel {
    pub(crate) window: adw::Window,
    pub(crate) view: gtk::TextView,
    pub(crate) gutter: gtk::Box,
    // Test-only handle. The label stays packed in the dialog.
    #[cfg(test)]
    pub(crate) help: gtk::Label,
    pub(crate) error: gtk::Label,
    pub(crate) cancel: gtk::Button,
    pub(crate) clone: gtk::Button,
    pub(crate) progress_slot: gtk::Box,
    pub(crate) rows: gtk::ListBox,
    pub(crate) spinner: adw::Spinner,
    /// Bumped by every edit, so a check that finishes late is dropped.
    check: Cell<u64>,
    checking: Cell<bool>,
}

impl ClonePanel {
    /// A public check is running and Clone shows the spinner.
    #[must_use]
    pub(crate) fn checking(&self) -> bool {
        self.checking.get()
    }

    fn show_spinner(&self, on: bool) {
        self.checking.set(on);
        if on {
            let width = self.clone.width();
            self.clone.set_size_request(width, -1);
            self.clone.set_child(Some(&self.spinner));
            self.clone
                .update_property(&[gtk::accessible::Property::Label(CHECKING_LABEL)]);
        } else {
            self.clone.set_label("Clone");
            self.clone.set_size_request(-1, -1);
            self.clone.reset_property(gtk::AccessibleProperty::Label);
        }
    }

    fn mark_lines(&self, bad: &[usize]) {
        let buffer = self.view.buffer();
        let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
        paint_gutter(&self.gutter, &text, bad);
    }
}

/// Build and present the panel over `parent`. `on_clone` gets the valid
/// repositories in line order; the box clears and the panel stays open.
pub(crate) fn present_clone_panel(
    parent: &impl IsA<gtk::Window>,
    known: impl Fn(&GithubRepoRef) -> Option<Known> + 'static,
    lookup: Lookup,
    on_clone: impl Fn(Vec<GithubRepoRef>) + 'static,
    show: bool,
) -> Rc<ClonePanel> {
    let help = gtk::Label::builder()
        .label(PANEL_HELP)
        .xalign(0.0)
        .wrap(true)
        .selectable(false)
        .focusable(false)
        .build();
    let view = gtk::TextView::builder()
        .monospace(true)
        .accepts_tab(false)
        .wrap_mode(gtk::WrapMode::None)
        .top_margin(6)
        .bottom_margin(6)
        .left_margin(6)
        .right_margin(6)
        .build();
    view.update_property(&[gtk::accessible::Property::Label("Repository URLs")]);
    crate::spell::attach(&view);
    let gutter = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .valign(gtk::Align::Start)
        .margin_start(6)
        .margin_end(6)
        .margin_top(6)
        .focusable(false)
        .build();
    paint_gutter(&gutter, "", &[]);
    view.set_gutter(gtk::TextWindowType::Left, Some(&gutter));
    let placeholder_gutter = gtk::Label::builder()
        .xalign(1.0)
        .width_chars(1)
        .css_classes(["monospace", "dim-label"])
        .margin_start(6)
        .margin_end(6)
        .margin_top(6)
        .can_target(false)
        .focusable(false)
        .build();
    let placeholder = gtk::Label::builder()
        .label(PANEL_PLACEHOLDER)
        .css_classes(["monospace", "dim-label"])
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Start)
        .margin_top(6)
        .margin_start(6)
        .can_target(false)
        .focusable(false)
        .build();
    let placeholder_row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Start)
        .can_target(false)
        .focusable(false)
        .build();
    placeholder_row.append(&placeholder_gutter);
    placeholder_row.append(&placeholder);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&view));
    overlay.add_overlay(&placeholder_row);
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&overlay)
        .vexpand(true)
        .has_frame(true)
        .focusable(false)
        .build();
    let error = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .css_classes(["error"])
        .visible(false)
        .build();
    let cancel = gtk::Button::with_label("Cancel");
    let clone_button = gtk::Button::builder()
        .label("Clone")
        .css_classes(["suggested-action"])
        .sensitive(false)
        .build();
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&cancel);
    buttons.append(&clone_button);
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(16)
        .margin_start(16)
        .margin_end(16)
        .build();
    content.append(&help);
    content.append(&scrolled);
    content.append(&error);
    let progress_slot = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .visible(false)
        .build();
    let rows = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .visible(false)
        .build();
    rows.update_property(&[gtk::accessible::Property::Label("Clone queue")]);
    content.append(&progress_slot);
    content.append(&rows);
    content.append(&buttons);
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(&content));
    let window = adw::Window::builder()
        .title(PANEL_TITLE)
        .modal(false)
        .hide_on_close(true)
        .transient_for(parent)
        .default_width(PANEL_WIDTH)
        .default_height(PANEL_HEIGHT)
        .resizable(false)
        .content(&toolbar)
        .build();
    window.set_default_widget(Some(&clone_button));
    window.connect_realize(clone!(
        #[weak]
        clone_button,
        move |window| window.set_default_widget(Some(&clone_button))
    ));
    // GTK drops the default widget's style class after the button is gone
    // otherwise (a CRITICAL at teardown).
    window.connect_unrealize(|window| window.set_default_widget(None::<&gtk::Widget>));
    let panel = Rc::new(ClonePanel {
        window,
        view,
        gutter,
        #[cfg(test)]
        help,
        error,
        cancel,
        clone: clone_button,
        progress_slot,
        rows,
        spinner: adw::Spinner::builder()
            .width_request(16)
            .height_request(16)
            .build(),
        check: Cell::new(0),
        checking: Cell::new(false),
    });

    let buffer = panel.view.buffer();
    let edited = Rc::downgrade(&panel);
    buffer.connect_changed(clone!(
        #[weak(rename_to = gutter)]
        panel.gutter,
        #[weak(rename_to = error)]
        panel.error,
        #[weak(rename_to = clone_button)]
        panel.clone,
        #[weak]
        placeholder_row,
        move |buffer| {
            let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
            paint_gutter(&gutter, &text, &[]);
            placeholder_row.set_visible(text.is_empty());
            clone_button.set_sensitive(text.lines().any(|line| !line.trim().is_empty()));
            error.set_visible(false);
            if let Some(panel) = edited.upgrade() {
                panel.check.set(panel.check.get() + 1);
                if panel.checking() {
                    panel.show_spinner(false);
                }
            }
        }
    ));

    let on_clone = Rc::new(on_clone);
    let run = {
        let weak = Rc::downgrade(&panel);
        let on_clone = on_clone.clone();
        move || {
            let Some(panel) = weak.upgrade() else {
                return;
            };
            if !panel.clone.is_sensitive() || panel.checking() {
                return;
            }
            let buffer = panel.view.buffer();
            let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
            let repos = match clone_submit(&text, &known) {
                Ok(repos) => repos,
                Err((copy, line)) => {
                    let urls: Vec<usize> = parse_clone_lines(&text)
                        .into_iter()
                        .filter(|(_, parsed)| parsed.is_err())
                        .map(|(line, _)| line)
                        .collect();
                    let bad = match (copy.is_empty(), urls.is_empty()) {
                        (true, _) => Vec::new(),
                        (false, true) => vec![line],
                        (false, false) => urls,
                    };
                    show_error(&panel, &copy, &bad, Some(line));
                    return;
                }
            };
            let todo = repos.clone();
            let lookup = lookup.clone();
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let checked: Vec<(usize, PublicCheck)> = todo
                    .iter()
                    .map(|(line, repo)| (*line, check_public(lookup.as_ref(), repo)))
                    .collect();
                let _ = tx.send(checked);
            });
            let ticket = panel.check.get();
            panel.show_spinner(true);
            let weak = Rc::downgrade(&panel);
            let on_clone = on_clone.clone();
            glib::timeout_add_local(Duration::from_millis(20), move || {
                let Some(panel) = weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                if panel.check.get() != ticket {
                    return glib::ControlFlow::Break;
                }
                let checked = match rx.try_recv() {
                    Ok(checked) => checked,
                    Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        vec![(0, PublicCheck::Unreachable("check stopped".into()))]
                    }
                };
                panel.show_spinner(false);
                match check_copy(&checked) {
                    Some((copy, bad)) => show_error(&panel, &copy, &bad, bad.first().copied()),
                    None => {
                        panel.view.buffer().set_text("");
                        on_clone(repos.iter().map(|(_, repo)| repo.clone()).collect());
                    }
                }
                glib::ControlFlow::Break
            });
        }
    };
    let run = Rc::new(run);
    panel.clone.connect_clicked(clone!(
        #[strong]
        run,
        move |_| run()
    ));
    panel.cancel.connect_clicked(clone!(
        #[weak(rename_to = window)]
        panel.window,
        move |_| window.close()
    ));
    let hidden = Rc::downgrade(&panel);
    panel.window.connect_hide(move |_| {
        if let Some(panel) = hidden.upgrade() {
            panel.check.set(panel.check.get() + 1);
            if panel.checking() {
                panel.show_spinner(false);
            }
            panel.error.set_visible(false);
        }
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(clone!(
        #[strong]
        run,
        #[weak(rename_to = window)]
        panel.window,
        #[weak(rename_to = view)]
        panel.view,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, state| {
            let ctrl = state.contains(gtk::gdk::ModifierType::CONTROL_MASK);
            match panel_key(key, ctrl, view.has_focus()) {
                PanelKey::Close => window.close(),
                PanelKey::Clone => run(),
                PanelKey::Pass => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        }
    ));
    panel.window.add_controller(keys);
    if show {
        panel.window.present();
        panel.view.grab_focus();
    }
    let buffer = panel.view.buffer();
    buffer.place_cursor(&buffer.start_iter());
    panel
}

/// Show `copy` on the error line, redden the `bad` gutter numbers, and put
/// the cursor at the start of buffer line `cursor` (1-based).
fn show_error(panel: &ClonePanel, copy: &str, bad: &[usize], cursor: Option<usize>) {
    panel.error.set_label(copy);
    panel.error.set_visible(!copy.is_empty());
    panel.mark_lines(bad);
    let buffer = panel.view.buffer();
    if let Some(line) = cursor {
        let line = i32::try_from(line.saturating_sub(1)).unwrap_or(0);
        if let Some(start) = buffer.iter_at_line(line) {
            buffer.place_cursor(&start);
        }
    }
    panel.view.grab_focus();
}

/// Where a queued repository comes from and lands. Production gives the
/// GitHub URL and the projects folder; tests give `file://` sources.
pub(crate) struct CloneSource {
    pub(crate) url_for: Box<dyn Fn(&str) -> String>,
    pub(crate) dest_for: Box<dyn Fn(&str) -> PathBuf>,
}

/// Production source: `https://github.com/{owner}/{name}.git` into `projects/<name>`.
#[must_use]
pub(crate) fn production_clone_source(projects: &std::path::Path) -> CloneSource {
    let projects = projects.to_path_buf();
    CloneSource {
        url_for: Box::new(|slug| format!("https://github.com/{slug}.git")),
        dest_for: Box::new(move |slug| {
            let name = slug.rsplit('/').next().unwrap_or(slug);
            projects.join(name)
        }),
    }
}

/// Reserve a staging folder beside the final folder without replacing an existing path.
fn clone_staging_dest(dest: &std::path::Path) -> PathBuf {
    let name = dest
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("repo");
    dest.with_file_name(format!(".gm-clone-{name}"))
}

/// One queued catalog or archive clone. The panel's own rows leave this empty
/// and use the anonymous source. The run closure does the whole clone.
pub(crate) struct CloneJob {
    pub(crate) run: Arc<dyn Fn(&Arc<AtomicBool>) -> Result<PathBuf, String> + Send + Sync>,
    /// UI thread, after a successful run. The path is the one `run` returned.
    pub(crate) on_ok: Rc<dyn Fn(&str, &Path)>,
    /// UI thread after success or failure, once per attempt.
    pub(crate) on_end: Option<Rc<dyn Fn()>>,
}

/// The panel bound to the shared queue: Clone queues rows, the rows' X
/// and Retry act on them, and one worker at a time runs them (B3/B4).
pub(crate) struct PanelQueue {
    pub(crate) panel: Rc<ClonePanel>,
    pub(crate) progress: super::github_home::CloneProgressArea,
    pub(crate) batch: Rc<RefCell<CloneBatch>>,
    queue: Rc<RefCell<CloneQueue>>,
    source: CloneSource,
    worker: RefCell<Option<glib::SourceId>>,
    /// Runs on the clone worker after the files land, before the row clears.
    record: RefCell<Option<Arc<dyn Fn(&str, &PathBuf) -> Result<(), String> + Send + Sync>>>,
    /// Runs on the UI thread after a clone is recorded: library refresh and toast.
    on_landed: RefCell<Rc<dyn Fn(&str, &PathBuf)>>,
    on_success: RefCell<Rc<dyn Fn()>>,
    /// Runs on the UI thread whenever queue or row state changes.
    on_state_change: RefCell<Rc<dyn Fn()>>,
    /// Catalog and Clone & Archive jobs, keyed by slug. A failure stays for Retry.
    jobs: RefCell<HashMap<String, CloneJob>>,
    /// Live transfer progress from the active clone worker.
    tick_tx: mpsc::Sender<crate::git::CloneProgress>,
    tick_rx: RefCell<mpsc::Receiver<crate::git::CloneProgress>>,
    started: Cell<Option<std::time::Instant>>,
    last_tick: Cell<crate::git::CloneProgress>,
    /// Start and finish order. Tests read this. One worker appends it.
    #[cfg(test)]
    pub(crate) trace: Arc<Mutex<Vec<String>>>,
    /// When set, enqueue adds a waiting row and does not start the worker.
    #[cfg(test)]
    pub(crate) defer_start: Cell<bool>,
    /// Clones inside `run` at once. More than one means the queue overlapped.
    #[cfg(test)]
    active: Arc<AtomicUsize>,
}

/// Open the panel over `parent` on the shared `queue`. `cloned` says a
/// repository already has a folder (R6.2).
pub(crate) fn present_queue_panel(
    parent: &impl IsA<gtk::Window>,
    queue: Rc<RefCell<CloneQueue>>,
    source: CloneSource,
    lookup: Lookup,
    cloned: impl Fn(&GithubRepoRef) -> bool + 'static,
    show: bool,
) -> Rc<PanelQueue> {
    let batch = Rc::new(RefCell::new(CloneBatch::default()));
    let held = batch.clone();
    let slot: Rc<RefCell<std::rc::Weak<PanelQueue>>> = Rc::default();
    let on_clone = {
        let slot = slot.clone();
        move |repos: Vec<GithubRepoRef>| {
            let Some(bound) = slot.borrow().upgrade() else {
                return;
            };
            for repo in repos {
                let slug = repo.slug();
                let mut batch = bound.batch.borrow_mut();
                let mut queue = bound.queue.borrow_mut();
                let _ = batch.add(&mut queue, &slug);
            }
            bound.changed();
        }
    };
    let panel = present_clone_panel(
        parent,
        move |repo| {
            if held.borrow().holds(&repo.slug()) {
                Some(Known::Queued)
            } else if cloned(repo) {
                Some(Known::Cloned)
            } else {
                None
            }
        },
        lookup,
        on_clone,
        show,
    );
    let progress = super::github_home::CloneProgressArea::new(Rc::clone(&queue));
    panel.progress_slot.append(&progress.root);
    let (tick_tx, tick_rx) = mpsc::channel();
    let bound = Rc::new(PanelQueue {
        panel,
        progress: progress.clone(),
        batch,
        queue,
        source,
        worker: RefCell::new(None),
        record: RefCell::new(None),
        on_landed: RefCell::new(Rc::new(|_, _| {})),
        on_success: RefCell::new(Rc::new(|| {})),
        on_state_change: RefCell::new(Rc::new(|| {})),
        jobs: RefCell::new(HashMap::new()),
        tick_tx,
        tick_rx: RefCell::new(tick_rx),
        started: Cell::new(None),
        last_tick: Cell::new(crate::git::CloneProgress {
            current: 0,
            total: 0,
        }),
        #[cfg(test)]
        trace: Arc::new(Mutex::new(Vec::new())),
        #[cfg(test)]
        defer_start: Cell::new(false),
        #[cfg(test)]
        active: Arc::new(AtomicUsize::new(0)),
    });
    *slot.borrow_mut() = Rc::downgrade(&bound);
    let cancel_weak = Rc::downgrade(&bound);
    progress.cancel_all.connect_clicked(move |_| {
        if let Some(bound) = cancel_weak.upgrade() {
            bound.batch.borrow_mut().sweep();
            bound.paint_rows();
        }
    });
    bound
}

impl PanelQueue {
    /// The window queue this panel clones into.
    // Test-only. Later units enqueue through the window's clone_queue.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn queue_handle(&self) -> Rc<RefCell<CloneQueue>> {
        Rc::clone(&self.queue)
    }

    pub(crate) fn set_record(
        &self,
        record: Arc<dyn Fn(&str, &PathBuf) -> Result<(), String> + Send + Sync>,
    ) {
        *self.record.borrow_mut() = Some(record);
    }

    pub(crate) fn set_on_landed(&self, on_landed: Rc<dyn Fn(&str, &PathBuf)>) {
        *self.on_landed.borrow_mut() = on_landed;
    }

    pub(crate) fn set_on_success(&self, on_success: Rc<dyn Fn()>) {
        *self.on_success.borrow_mut() = on_success;
    }

    pub(crate) fn set_on_state_change(&self, on_state_change: Rc<dyn Fn()>) {
        *self.on_state_change.borrow_mut() = on_state_change;
    }

    fn sync_progress(&self) {
        self.progress.sync();
        let busy = self.queue.borrow().busy();
        self.panel.progress_slot.set_visible(busy);
        if busy {
            let (tick, elapsed) = self.current_progress();
            let fraction = crate::git::clone_progress_fraction(tick);
            if fraction > 0.0 {
                self.progress.bar.set_fraction(fraction);
            } else {
                self.progress.bar.pulse();
            }
            self.progress
                .bar
                .set_text(Some(&crate::library::clone_queue::progress_line(
                    tick, elapsed,
                )));
        }
        let notify = self.on_state_change.borrow().clone();
        notify();
    }

    /// Sender for transfer progress ticks from a custom [`CloneJob`] worker.
    #[must_use]
    pub(crate) fn tick_sender(&self) -> mpsc::Sender<crate::git::CloneProgress> {
        self.tick_tx.clone()
    }

    /// Drain pending transfer progress ticks and return `(latest_tick, elapsed)`.
    #[must_use]
    pub(crate) fn current_progress(&self) -> (crate::git::CloneProgress, Option<Duration>) {
        self.drain_ticks();
        let tick = self.last_tick.get();
        let elapsed = self.started.get().map(|start| start.elapsed());
        (tick, elapsed)
    }

    fn drain_ticks(&self) {
        let rx = self.tick_rx.borrow_mut();
        while let Ok(tick) = rx.try_recv() {
            if self.started.get().is_none() && (tick.current > 0 || tick.total > 0) {
                self.started.set(Some(std::time::Instant::now()));
            }
            self.last_tick.set(tick);
        }
    }

    fn reset_progress(&self) {
        let rx = self.tick_rx.borrow_mut();
        while rx.try_recv().is_ok() {}
        self.started.set(None);
        self.last_tick.set(crate::git::CloneProgress {
            current: 0,
            total: 0,
        });
    }

    /// Queue `slug`. `job` replaces the anonymous clone for that slug.
    /// A slug that is already waiting or cloning is left as it is.
    pub(crate) fn enqueue_with(self: &Rc<Self>, slug: &str, job: Option<CloneJob>) -> bool {
        let added = {
            let mut batch = self.batch.borrow_mut();
            let mut queue = self.queue.borrow_mut();
            batch.add(&mut queue, slug)
        };
        if !added {
            return false;
        }
        if let Some(job) = job {
            self.jobs.borrow_mut().insert(slug.to_string(), job);
        }
        self.changed();
        true
    }

    /// Queue a failed slug again. The job stored for that slug is kept.
    #[cfg(test)]
    pub(crate) fn retry_slug(self: &Rc<Self>, slug: &str) -> bool {
        let added = {
            let mut batch = self.batch.borrow_mut();
            let mut queue = self.queue.borrow_mut();
            batch.retry(&mut queue, slug)
        };
        if added {
            self.changed();
        }
        added
    }

    /// Repaint the rows and start the next clone when nothing runs.
    pub(crate) fn changed(self: &Rc<Self>) {
        #[cfg(test)]
        if self.defer_start.get() {
            self.paint_rows();
            return;
        }
        self.paint_rows();
        if self.worker.borrow().is_some() {
            return;
        }
        let next = {
            let mut batch = self.batch.borrow_mut();
            let mut queue = self.queue.borrow_mut();
            batch.next(&mut queue)
        };
        let Some((slug, cancel)) = next else {
            return;
        };
        self.reset_progress();
        self.paint_rows();
        let url = (self.source.url_for)(&slug);
        let dest = (self.source.dest_for)(&slug);
        let (done_tx, done_rx) = mpsc::channel();
        let tick_tx = self.tick_tx.clone();
        let flag = cancel.clone();
        let record = self.record.borrow().clone();
        let slug_for_record = slug.clone();
        let custom = self
            .jobs
            .borrow()
            .get(&slug)
            .map(|job| Arc::clone(&job.run));
        #[cfg(test)]
        let trace = Arc::clone(&self.trace);
        #[cfg(test)]
        let active = Arc::clone(&self.active);
        std::thread::spawn(move || {
            #[cfg(test)]
            {
                let now = active.fetch_add(1, Ordering::SeqCst);
                let mut log = trace.lock().expect("trace");
                log.push(format!("start {slug_for_record}"));
                if now > 0 {
                    log.push("overlap".to_string());
                }
            }
            let result = if let Some(run) = custom {
                run(&flag)
            } else {
                let staging = clone_staging_dest(&dest);
                let mut builder = std::fs::DirBuilder::new();
                #[cfg(unix)]
                {
                    use std::os::unix::fs::DirBuilderExt;
                    builder.mode(0o700);
                }
                let cloned = builder
                    .create(&staging)
                    .map_err(|err| {
                        format!(
                            "Could not reserve clone staging directory {}: {err}",
                            staging.display()
                        )
                    })
                    .and_then(|()| {
                        let checkout = staging.join("checkout");
                        let result =
                            crate::git::clone_public_anonymous(&url, &checkout, Some(&tick_tx), Some(&flag))
                        .and_then(|_| {
                            if dest.exists() {
                                return Err(git2::Error::from_str("destination already exists"));
                            }
                            std::fs::rename(&checkout, &dest)
                                .map_err(|err| git2::Error::from_str(&err.to_string()))
                        })
                        .map(|_| dest.clone())
                        .map_err(|err| row_failure_copy(err.message()));
                        match std::fs::remove_dir(&staging) {
                            Ok(()) => result,
                            Err(err) => match result {
                                Ok(path) => Err(format!(
                                    "Clone completed at {}, but staging directory {} could not be removed: {err}",
                                    path.display(),
                                    staging.display()
                                )),
                                Err(reason) => Err(format!(
                                    "{reason}; staging directory {} could not be removed: {err}",
                                    staging.display()
                                )),
                            },
                        }
                    });
                match cloned {
                    Ok(path) => match record {
                        Some(record) => record(&slug_for_record, &path).map(|()| path),
                        None => Ok(path),
                    },
                    Err(err) => Err(err),
                }
            };
            #[cfg(test)]
            {
                active.fetch_sub(1, Ordering::SeqCst);
                trace
                    .lock()
                    .expect("trace")
                    .push(format!("finish {slug_for_record}"));
            }
            let _ = done_tx.send(result);
        });
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local(Duration::from_millis(20), move || {
            let Some(bound) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            bound.sync_progress();
            let result = match done_rx.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => Err("The clone worker stopped.".into()),
            };
            bound.finish(&cancel, result);
            glib::ControlFlow::Break
        });
        *self.worker.borrow_mut() = Some(id);
    }

    fn finish(self: &Rc<Self>, cancel: &Arc<AtomicBool>, result: Result<PathBuf, String>) {
        self.worker.borrow_mut().take();
        self.reset_progress();
        let slug = self
            .batch
            .borrow()
            .rows()
            .iter()
            .find_map(|row| Arc::ptr_eq(&row.cancel, cancel).then(|| row.slug.clone()));
        let status = result.as_ref().map(|_| ()).map_err(Clone::clone);
        {
            let mut batch = self.batch.borrow_mut();
            let mut queue = self.queue.borrow_mut();
            batch.done(&mut queue, cancel, status);
        }
        if let Some(slug) = slug.clone() {
            let end = self
                .jobs
                .borrow()
                .get(&slug)
                .and_then(|job| job.on_end.clone());
            if let Some(end) = end {
                end();
            }
        }
        let ok = result.is_ok();
        if ok && !cancel.load(Ordering::SeqCst) {
            let on_success = self.on_success.borrow().clone();
            on_success();
        }
        if let Ok(path) = result {
            if let Some(slug) = slug {
                let job = self.jobs.borrow_mut().remove(&slug);
                if let Some(job) = job {
                    (job.on_ok)(&slug, &path);
                } else {
                    let landed = self.on_landed.borrow().clone();
                    landed(&slug, &path);
                }
            }
        }
        self.changed();
        if ok
            && !self.queue.borrow().busy()
            && self.batch.borrow().rows().is_empty()
            && !self.panel.checking()
            && self.panel.view.buffer().char_count() == 0
        {
            self.panel.window.close();
        }
    }

    fn paint_rows(self: &Rc<Self>) {
        self.sync_progress();
        let list = &self.panel.rows;
        while let Some(child) = list.first_child() {
            list.remove(&child);
        }
        let rows = self.batch.borrow().rows().to_vec();
        list.set_visible(!rows.is_empty());
        for row in rows {
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            line.set_margin_start(12);
            line.set_margin_end(6);
            line.set_margin_top(6);
            line.set_margin_bottom(6);
            let name = gtk::Label::builder()
                .label(&row.slug)
                .xalign(0.0)
                .hexpand(true)
                .ellipsize(gtk::pango::EllipsizeMode::Middle)
                .build();
            let state = gtk::Label::builder()
                .label(row_state_copy(&row.state))
                .css_classes(["dim-label", "caption"])
                .build();
            line.append(&name);
            line.append(&state);
            let slug = row.slug.clone();
            let weak = Rc::downgrade(self);
            let button = if matches!(row.state, RowState::Failed(_)) {
                let retry = gtk::Button::with_label(ROW_RETRY);
                retry.connect_clicked(move |_| {
                    if let Some(bound) = weak.upgrade() {
                        {
                            let mut batch = bound.batch.borrow_mut();
                            let mut queue = bound.queue.borrow_mut();
                            let _ = batch.retry(&mut queue, &slug);
                        }
                        bound.changed();
                    }
                });
                retry
            } else {
                let x = gtk::Button::builder()
                    .icon_name("window-close-symbolic")
                    .css_classes(["flat", "circular"])
                    .tooltip_text(ROW_CANCEL_TIP)
                    .build();
                x.update_property(&[gtk::accessible::Property::Label(&format!(
                    "Cancel clone of {}",
                    row.slug
                ))]);
                x.connect_clicked(move |_| {
                    if let Some(bound) = weak.upgrade() {
                        {
                            let mut batch = bound.batch.borrow_mut();
                            let mut queue = bound.queue.borrow_mut();
                            batch.cancel(&mut queue, &slug);
                        }
                        bound.paint_rows();
                    }
                });
                x
            };
            line.append(&button);
            list.append(&line);
        }
    }
}

/// The small state text on a row.
#[must_use]
pub(crate) fn row_state_copy(state: &RowState) -> String {
    match state {
        RowState::Waiting => "Waiting".to_string(),
        RowState::Cloning => "Cloning…".to_string(),
        RowState::Failed(reason) => reason.clone(),
    }
}

/// A failed clone's row text. A host that asked for credentials reads as
/// not public (step 2).
#[must_use]
pub(crate) fn row_failure_copy(message: &str) -> String {
    if clone_refused_as_not_public(message) {
        NOT_PUBLIC_COPY.to_string()
    } else {
        format!("Couldn't clone: {message}")
    }
}

#[cfg(test)]
#[path = "clone_panel_join_queue_tests.rs"]
mod clone_join_queue;
#[cfg(test)]
#[path = "clone_panel_live_tests.rs"]
mod clone_live;
#[cfg(test)]
#[path = "clone_panel_tests.rs"]
mod tests;
