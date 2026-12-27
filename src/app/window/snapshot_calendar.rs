//! Snapshot date for a linked clone.
//!
//! The month asks for at most two commit pages and keeps the newest commit
//! on each day. Any day can be selected. A day with no loaded commit uses the
//! newest loaded commit before it. Use current follows the advertised tip
//! without another commit list.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;
use gtk::prelude::{BoxExt, ButtonExt, WidgetExt};

use super::clone_panel::{
    days_in_month, local_day_in_month, month_bounds, month_title, shift_month, NOT_PUBLIC_COPY,
    RATE_LIMITED_COPY, UNREACHABLE_COPY,
};
use super::session::HistoryReload;
use crate::github::{GithubRepoRef, MonthHit};

const MONTH_DOT_PX: i32 = 8;
/// Two pages cover a quiet month. A busier month keeps the newest days
/// instead of walking every commit and tripping the anonymous rate limit.
const SNAPSHOT_MONTH_PAGES: u32 = 2;
const DATE_BODY: &str = "Lock the files to a date, or follow the latest source.";
const NEWEST_DAYS: &str = "Showing the newest days. An empty date uses the commit before it.";
const NO_EARLIER_COMMIT: &str = "No earlier commit is loaded for that date.";

/// Newest loaded commit on `day`, or on the latest earlier day that has one.
#[must_use]
pub(crate) fn snapshot_commit_on_or_before(
    days: &[Option<MonthHit>],
    day: u8,
) -> Option<(u8, &MonthHit)> {
    let last = usize::from(day).min(days.len().saturating_sub(1));
    for index in (1..=last).rev() {
        if let Some(hit) = days.get(index).and_then(Option::as_ref) {
            let commit_day = u8::try_from(index).unwrap_or(day);
            return Some((commit_day, hit));
        }
    }
    None
}

fn snapshot_day_label(selected: u8, commit_day: u8, hit: &MonthHit) -> String {
    let id = crate::github::short_commit_id(&hit.sha).unwrap_or("");
    if selected == commit_day {
        format!("{selected} · {} · {id}", hit.subject)
    } else {
        format!("{selected} · from {commit_day} · {} · {id}", hit.subject)
    }
}

/// Another page is worth asking for only while this page is full and the cap
/// has not been reached.
#[must_use]
pub(crate) fn snapshot_month_continues(page_len: usize, pages_fetched: u32) -> bool {
    page_len >= crate::github::MONTH_PAGE_LEN && pages_fetched < SNAPSHOT_MONTH_PAGES
}

/// The date dialog. Enter stays on Cancel.
#[cfg(test)]
#[must_use]
pub(crate) fn build_snapshot_date_dialog() -> adw::Dialog {
    assemble("").0
}

/// Open the commit calendar for `path`. Cancel does not fetch or check out.
pub(crate) fn present_snapshot_calendar(reload: &HistoryReload, path: &Path) {
    if reload.history_snapshot_open.get() || reload.history_snapshot_busy.get() {
        return;
    }
    let Some(state) = crate::worktree::clone_record::read_clone_state(path) else {
        return;
    };
    if !state.linked {
        return;
    }
    let Some(branch) = linked_branch(path) else {
        return;
    };
    let Some((year, month)) = current_month() else {
        return;
    };
    reload.history_snapshot_open.set(true);
    let (dialog, view) = assemble(&branch);
    *view.repo.borrow_mut() = Some(state.record.source.clone());
    view.load_month(state.record.source, year, month);
    let path = path.to_path_buf();
    let target = reload.clone();
    let cancel_dialog = dialog.downgrade();
    view.cancel.connect_clicked(move |_| {
        if let Some(dialog) = cancel_dialog.upgrade() {
            dialog.close();
        }
    });
    let current_dialog = dialog.downgrade();
    let current_reload = reload.clone();
    let current_path = path.clone();
    view.use_current.connect_clicked(move |_| {
        if let Some(dialog) = current_dialog.upgrade() {
            dialog.close();
        }
        start_follow(&current_reload, current_path.clone());
    });
    let use_dialog = dialog.downgrade();
    let use_view = Rc::downgrade(&view);
    view.use_snapshot.connect_clicked(move |_| {
        let Some(view) = use_view.upgrade() else {
            return;
        };
        let Some(commit) = view.chosen.borrow().clone() else {
            return;
        };
        if let Some(dialog) = use_dialog.upgrade() {
            dialog.close();
        }
        start_snapshot_move(&target, path.clone(), commit.sha);
    });
    let closed_reload = reload.clone();
    let closed_view = Rc::clone(&view);
    dialog.connect_closed(move |_| {
        closed_view.retire();
        closed_reload.history_snapshot_open.set(false);
    });
    dialog.present(Some(&reload.overlay));
}

struct MonthView {
    gen: Arc<AtomicU64>,
    repo: RefCell<Option<GithubRepoRef>>,
    branch: RefCell<String>,
    lookup: super::clone_panel::Lookup,
    shown: Cell<(i32, i32)>,
    title: gtk::Label,
    grid: gtk::Grid,
    cells: RefCell<Vec<Option<gtk::Overlay>>>,
    dots: RefCell<Vec<Option<gtk::Image>>>,
    by_day: RefCell<[Option<MonthHit>; 32]>,
    selected: Cell<Option<u8>>,
    chosen: RefCell<Option<MonthHit>>,
    picked: gtk::Label,
    spinner: adw::Spinner,
    error: gtk::Label,
    saw_commit: Cell<bool>,
    use_snapshot: gtk::Button,
    use_current: gtk::Button,
    cancel: gtk::Button,
}

fn assemble(branch: &str) -> (adw::Dialog, Rc<MonthView>) {
    let heading = gtk::Label::builder()
        .label("Choose snapshot date")
        .css_classes(["title-4"])
        .halign(gtk::Align::Center)
        .focusable(false)
        .selectable(false)
        .build();
    let summary = gtk::Label::builder()
        .label(DATE_BODY)
        .css_classes(["dim-label"])
        .wrap(true)
        .justify(gtk::Justification::Center)
        .halign(gtk::Align::Center)
        .max_width_chars(42)
        .focusable(false)
        .selectable(false)
        .build();
    let title = gtk::Label::builder()
        .hexpand(true)
        .halign(gtk::Align::Center)
        .focusable(false)
        .selectable(false)
        .build();
    let prev = gtk::Button::from_icon_name("go-previous-symbolic");
    prev.set_tooltip_text(Some("Previous month"));
    prev.add_css_class("flat");
    let next = gtk::Button::from_icon_name("go-next-symbolic");
    next.set_tooltip_text(Some("Next month"));
    next.add_css_class("flat");
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    header.append(&prev);
    header.append(&title);
    header.append(&next);
    let grid = gtk::Grid::builder()
        .row_spacing(4)
        .column_spacing(0)
        .column_homogeneous(true)
        .halign(gtk::Align::Center)
        .build();
    let picked = gtk::Label::builder()
        .label("Select a date")
        .css_classes(["dim-label"])
        .halign(gtk::Align::Center)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .max_width_chars(42)
        .focusable(false)
        .selectable(false)
        .build();
    let error = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .justify(gtk::Justification::Center)
        .halign(gtk::Align::Center)
        .max_width_chars(42)
        .css_classes(["dim-label"])
        .visible(false)
        .focusable(false)
        .selectable(false)
        .build();
    let spinner = adw::Spinner::builder()
        .width_request(16)
        .height_request(16)
        .visible(false)
        .halign(gtk::Align::Center)
        .build();
    let use_current = gtk::Button::with_label("Use current");
    use_current.set_widget_name("snapshot-use-current");
    use_current.add_css_class("snapshot-date-action");
    use_current.set_tooltip_text(Some("Follow the latest source"));
    let cancel = gtk::Button::with_label("Cancel");
    cancel.set_widget_name("snapshot-cancel");
    cancel.add_css_class("snapshot-date-action");
    let use_snapshot = gtk::Button::with_label("Use snapshot");
    use_snapshot.set_widget_name("snapshot-use");
    use_snapshot.add_css_class("suggested-action");
    use_snapshot.add_css_class("snapshot-date-action");
    use_snapshot.set_sensitive(false);
    use_snapshot.set_tooltip_text(Some("Lock the files to the selected date"));
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let gap = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    gap.set_hexpand(true);
    actions.append(&use_current);
    actions.append(&gap);
    actions.append(&cancel);
    actions.append(&use_snapshot);
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(16)
        .margin_bottom(16)
        .margin_start(16)
        .margin_end(16)
        .build();
    column.append(&heading);
    column.append(&summary);
    column.append(&header);
    column.append(&grid);
    column.append(&picked);
    column.append(&spinner);
    column.append(&error);
    column.append(&actions);
    let dialog = adw::Dialog::new();
    dialog.set_child(Some(&column));
    dialog.add_css_class("snapshot-month");
    dialog.set_content_width(380);
    dialog.set_follows_content_size(true);
    dialog.set_presentation_mode(adw::DialogPresentationMode::Floating);
    dialog.set_default_widget(Some(&cancel));
    dialog.set_widget_name("snapshot-date");
    let view = Rc::new(MonthView {
        gen: Arc::new(AtomicU64::new(0)),
        repo: RefCell::new(None),
        branch: RefCell::new(branch.to_string()),
        lookup: Arc::new(crate::host::linux::common::github::AnonymousSoup3Lookup),
        shown: Cell::new((0, 0)),
        title,
        grid,
        cells: RefCell::new(Vec::new()),
        dots: RefCell::new(Vec::new()),
        by_day: RefCell::new(std::array::from_fn(|_| None)),
        selected: Cell::new(None),
        chosen: RefCell::new(None),
        picked,
        spinner,
        error,
        saw_commit: Cell::new(false),
        use_snapshot,
        use_current,
        cancel,
    });
    let prev_view = Rc::clone(&view);
    prev.connect_clicked(move |_| step_month(&prev_view, -1));
    let next_view = Rc::clone(&view);
    next.connect_clicked(move |_| step_month(&next_view, 1));
    (dialog, view)
}

fn step_month(view: &Rc<MonthView>, by: i32) {
    let Some(repo) = view.repo.borrow().clone() else {
        return;
    };
    let (year, month) = view.shown.get();
    let Some((year, month)) = shift_month(year, month, by) else {
        return;
    };
    view.load_month(repo, year, month);
}

fn current_month() -> Option<(i32, i32)> {
    let now = glib::DateTime::now_local().ok()?;
    Some((now.year(), now.month()))
}

fn linked_branch(path: &Path) -> Option<String> {
    let repo = git2::Repository::open(path).ok()?;
    let head = repo.head().ok()?;
    if !head.is_branch() {
        return None;
    }
    head.shorthand().map(str::to_string)
}

enum MonthNote {
    Hits(Vec<MonthHit>),
    Done { truncated: bool },
    Failed(crate::github::MonthMiss),
}

fn month_memory() -> &'static Mutex<HashMap<String, Vec<MonthHit>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Vec<MonthHit>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn store_month(key: &str, hits: &[MonthHit]) {
    if hits.is_empty() {
        return;
    }
    let mut cache = month_memory().lock().unwrap_or_else(|err| err.into_inner());
    if cache.len() >= 24 {
        cache.clear();
    }
    cache.insert(key.to_string(), hits.to_vec());
}

fn cache_key(repo: &GithubRepoRef, branch: &str, year: i32, month: i32) -> String {
    format!("{}#{}#{}#{}#{}", repo.owner, repo.name, branch, year, month)
}

impl MonthView {
    fn retire(&self) {
        self.gen.fetch_add(1, Ordering::AcqRel);
    }

    fn clear_choice(&self) {
        *self.chosen.borrow_mut() = None;
        *self.by_day.borrow_mut() = std::array::from_fn(|_| None);
        self.selected.set(None);
        self.picked.set_label("Select a date");
        self.use_snapshot.set_sensitive(false);
        self.saw_commit.set(false);
        for cell in self.cells.borrow().iter().flatten() {
            cell.remove_css_class("snapshot-day-selected");
        }
    }

    fn show_hits(&self, hits: &[MonthHit]) {
        let year = self.shown.get().0;
        let month = self.shown.get().1;
        let mut days = self.by_day.borrow_mut();
        let dots = self.dots.borrow();
        for hit in hits {
            let Some(day) = local_day_in_month(&hit.at, year, month) else {
                continue;
            };
            let index = usize::from(day);
            if days.get(index).is_some_and(Option::is_some) {
                continue;
            }
            if let Some(slot) = days.get_mut(index) {
                *slot = Some(hit.clone());
            }
            if let Some(Some(dot)) = dots.get(index) {
                dot.set_visible(true);
                self.saw_commit.set(true);
            }
        }
        if let Some(day) = self.selected.get() {
            self.apply_day(day);
        }
    }

    fn apply_day(&self, day: u8) {
        self.selected.set(Some(day));
        for (index, cell) in self.cells.borrow().iter().enumerate() {
            let Some(cell) = cell else {
                continue;
            };
            if index == usize::from(day) {
                cell.add_css_class("snapshot-day-selected");
            } else {
                cell.remove_css_class("snapshot-day-selected");
            }
        }
        let resolved = snapshot_commit_on_or_before(&self.by_day.borrow()[..], day)
            .map(|(commit_day, hit)| (commit_day, hit.clone()));
        let Some((commit_day, hit)) = resolved else {
            self.picked.set_label(NO_EARLIER_COMMIT);
            *self.chosen.borrow_mut() = None;
            self.use_snapshot.set_sensitive(false);
            return;
        };
        self.picked
            .set_label(&snapshot_day_label(day, commit_day, &hit));
        *self.chosen.borrow_mut() = Some(hit);
        self.use_snapshot.set_sensitive(true);
    }

    fn choose_day(self: &Rc<Self>, day: u8) {
        self.apply_day(day);
    }

    fn paint(self: &Rc<Self>, year: i32, month: i32) {
        while let Some(child) = self.grid.first_child() {
            self.grid.remove(&child);
        }
        for (column, name) in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
            .iter()
            .enumerate()
        {
            let label = gtk::Label::builder()
                .label(*name)
                .css_classes(["dim-label"])
                .halign(gtk::Align::Center)
                .hexpand(true)
                .focusable(false)
                .build();
            self.grid
                .attach(&label, i32::try_from(column).unwrap_or(0), 0, 1, 1);
        }
        let mut dots = vec![None; 32];
        let mut cells = vec![None; 32];
        let lead = glib::DateTime::from_local(year, month, 1, 12, 0, 0.0)
            .ok()
            .map(|day| day.day_of_week().saturating_sub(1))
            .unwrap_or(0);
        let span = i32::from(days_in_month(year, month));
        for day in 1..=span {
            let slot = lead + day - 1;
            let cell = gtk::Overlay::new();
            cell.set_size_request(36, 36);
            cell.set_halign(gtk::Align::Center);
            cell.set_valign(gtk::Align::Center);
            cell.add_css_class("snapshot-day");
            cell.set_focusable(false);
            let number = gtk::Label::builder()
                .label(day.to_string())
                .halign(gtk::Align::Center)
                .valign(gtk::Align::Center)
                .hexpand(true)
                .vexpand(true)
                .focusable(false)
                .can_target(false)
                .build();
            let dot = gtk::Image::from_icon_name("media-record-symbolic");
            dot.set_pixel_size(MONTH_DOT_PX);
            dot.add_css_class("files-row-change-dot");
            dot.set_visible(false);
            dot.set_can_target(false);
            dot.set_halign(gtk::Align::Center);
            dot.set_valign(gtk::Align::End);
            dot.set_margin_bottom(2);
            cell.set_child(Some(&number));
            cell.add_overlay(&dot);
            let gesture = gtk::GestureClick::new();
            gesture.set_button(gtk::gdk::BUTTON_PRIMARY);
            let view = Rc::clone(self);
            let day_number = u8::try_from(day).unwrap_or(0);
            gesture.connect_released(move |gesture, presses, _, _| {
                if presses != 1 {
                    return;
                }
                gesture.set_state(gtk::EventSequenceState::Claimed);
                view.choose_day(day_number);
            });
            cell.add_controller(gesture);
            if let Ok(index) = usize::try_from(day) {
                dots[index] = Some(dot);
                cells[index] = Some(cell.clone());
            }
            self.grid
                .attach(&cell, slot.rem_euclid(7), 1 + slot.div_euclid(7), 1, 1);
        }
        *self.dots.borrow_mut() = dots;
        *self.cells.borrow_mut() = cells;
    }

    fn show_note(&self, text: &str, error: bool) {
        self.error.set_label(text);
        if error {
            self.error.remove_css_class("dim-label");
            self.error.add_css_class("error");
        } else {
            self.error.remove_css_class("error");
            self.error.add_css_class("dim-label");
        }
        self.error.set_visible(true);
    }

    fn finish_load(&self, truncated: bool) {
        self.spinner.set_visible(false);
        if truncated {
            self.show_note(NEWEST_DAYS, false);
        } else if !self.error.is_visible() {
            self.error.set_visible(false);
        }
    }

    fn fail_load(&self, miss: crate::github::MonthMiss) {
        self.spinner.set_visible(false);
        if self.saw_commit.get() {
            self.show_note(NEWEST_DAYS, false);
            return;
        }
        let text = match miss {
            crate::github::MonthMiss::RateLimited => RATE_LIMITED_COPY,
            crate::github::MonthMiss::NotPublic => NOT_PUBLIC_COPY,
            crate::github::MonthMiss::Unreachable => UNREACHABLE_COPY,
        };
        self.show_note(text, true);
    }

    fn load_month(self: &Rc<Self>, repo: GithubRepoRef, year: i32, month: i32) {
        self.clear_choice();
        let Some(title) = month_title(year, month) else {
            return;
        };
        let Some((since, until)) = month_bounds(year, month) else {
            self.show_note(UNREACHABLE_COPY, true);
            self.spinner.set_visible(false);
            return;
        };
        self.shown.set((year, month));
        *self.repo.borrow_mut() = Some(repo.clone());
        self.title.set_label(&title);
        self.paint(year, month);
        self.error.set_visible(false);
        let branch = self.branch.borrow().clone();
        let key = cache_key(&repo, &branch, year, month);
        if let Some(hits) = month_memory()
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .get(&key)
            .cloned()
        {
            self.show_hits(&hits);
            self.finish_load(false);
            return;
        }
        self.spinner.set_visible(true);
        let ticket = self.gen.fetch_add(1, Ordering::AcqRel) + 1;
        let gen = Arc::clone(&self.gen);
        let lookup = Arc::clone(&self.lookup);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let cancel = AtomicBool::new(false);
            let stopped = || gen.load(Ordering::Acquire) != ticket;
            let mut page = 1u32;
            let mut kept = Vec::new();
            loop {
                if stopped() {
                    return;
                }
                let batch = match crate::github::load_month_hits(
                    lookup.as_ref(),
                    &repo,
                    &branch,
                    &since,
                    &until,
                    page,
                    &cancel,
                ) {
                    Ok(batch) => batch,
                    Err(miss) => {
                        if !kept.is_empty() {
                            store_month(&key, &kept);
                        }
                        if !stopped() {
                            let _ = tx.send(MonthNote::Failed(miss));
                        }
                        return;
                    }
                };
                if stopped() {
                    return;
                }
                if !batch.commits.is_empty() {
                    kept.extend(batch.commits.iter().cloned());
                    let _ = tx.send(MonthNote::Hits(batch.commits));
                }
                if !snapshot_month_continues(batch.len, page) {
                    let truncated = batch.len >= crate::github::MONTH_PAGE_LEN;
                    store_month(&key, &kept);
                    let _ = tx.send(MonthNote::Done { truncated });
                    return;
                }
                page += 1;
            }
        });
        let view = Rc::clone(self);
        glib::timeout_add_local(Duration::from_millis(20), move || {
            if view.gen.load(Ordering::Acquire) != ticket {
                return glib::ControlFlow::Break;
            }
            loop {
                match rx.try_recv() {
                    Ok(MonthNote::Hits(hits)) => view.show_hits(&hits),
                    Ok(MonthNote::Done { truncated }) => {
                        view.finish_load(truncated);
                        return glib::ControlFlow::Break;
                    }
                    Ok(MonthNote::Failed(miss)) => {
                        view.fail_load(miss);
                        return glib::ControlFlow::Break;
                    }
                    Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        if view.gen.load(Ordering::Acquire) == ticket && view.spinner.is_visible() {
                            view.fail_load(crate::github::MonthMiss::Unreachable);
                        }
                        return glib::ControlFlow::Break;
                    }
                }
            }
        });
    }
}

fn start_snapshot_move(reload: &HistoryReload, path: PathBuf, sha: String) {
    start_snapshot_job(reload, path, move |fetch_path| {
        crate::git::move_linked_snapshot(fetch_path, &sha).map_err(|err| err.to_string())
    });
}

fn start_follow(reload: &HistoryReload, path: PathBuf) {
    start_snapshot_job(reload, path, |fetch_path| {
        crate::git::follow_linked_source(fetch_path).map_err(|err| err.to_string())
    });
}

fn start_snapshot_job(
    reload: &HistoryReload,
    path: PathBuf,
    work: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
) {
    reload.history_snapshot_busy.set(true);
    super::history_list::sync_history_depth(reload);
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let fetch_path = path.clone();
    std::thread::spawn(move || {
        let _ = tx.send(work(&fetch_path));
    });
    let target = reload.clone();
    glib::timeout_add_local(Duration::from_millis(20), move || {
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Err("the snapshot move stopped".to_string())
            }
        };
        target.history_snapshot_busy.set(false);
        if target.opened_repo.borrow().as_deref() == Some(path.as_path()) {
            match result {
                Ok(()) => {
                    super::history_list::request_history_refresh(&target);
                    super::files_changes::refresh_changes(&target);
                }
                Err(err) => {
                    target.post_toast(adw::Toast::new(&format!(
                        "Could not choose that snapshot: {err}"
                    )));
                }
            }
        } else if let Err(err) = result {
            target.post_toast(adw::Toast::new(&format!(
                "Could not choose that snapshot: {err}"
            )));
        }
        super::history_list::sync_history_depth(&target);
        glib::ControlFlow::Break
    });
}

#[cfg(test)]
mod tests {
    use super::{snapshot_commit_on_or_before, snapshot_day_label, snapshot_month_continues};
    use crate::github::{MonthHit, MONTH_PAGE_LEN};

    fn hit(sha: &str, subject: &str) -> MonthHit {
        MonthHit {
            sha: sha.to_string(),
            subject: subject.to_string(),
            at: String::new(),
        }
    }

    #[test]
    fn snapshot_month_stops_after_two_full_pages() {
        assert!(snapshot_month_continues(MONTH_PAGE_LEN, 1));
        assert!(!snapshot_month_continues(MONTH_PAGE_LEN, 2));
        assert!(!snapshot_month_continues(MONTH_PAGE_LEN - 1, 1));
    }

    #[test]
    fn empty_day_uses_the_newest_earlier_commit() {
        let mut days = vec![None; 32];
        days[24] = Some(hit("a".repeat(40).as_str(), "older"));
        days[26] = Some(hit("b".repeat(40).as_str(), "newer"));
        let (day, chosen) = snapshot_commit_on_or_before(&days, 26).expect("on the day");
        assert_eq!(day, 26);
        assert_eq!(chosen.subject, "newer");
        let (day, chosen) = snapshot_commit_on_or_before(&days, 25).expect("the day before");
        assert_eq!(day, 24);
        assert_eq!(chosen.subject, "older");
        let (day, chosen) = snapshot_commit_on_or_before(&days, 31).expect("after the last dot");
        assert_eq!(day, 26);
        assert_eq!(chosen.subject, "newer");
        assert!(snapshot_commit_on_or_before(&days, 23).is_none());
        assert!(snapshot_commit_on_or_before(&days, 0).is_none());
        let on_day = snapshot_day_label(26, 26, days[26].as_ref().expect("hit"));
        assert!(on_day.starts_with("26 · newer · "));
        let earlier = snapshot_day_label(25, 24, days[24].as_ref().expect("hit"));
        assert!(earlier.starts_with("25 · from 24 · older · "));
    }
}
