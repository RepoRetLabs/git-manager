//! Clone from GitHub panel (clone step 6, doc §4 "Clone dialog").
//!
//! A non-modal window: help line, monospace URL box with a gutter that
//! numbers non-empty lines, a history-depth dropdown and a clock on the help
//! row, an inline error line, Cancel and Clone. The dropdown and the clock
//! edit the selected public GitHub URL line. That line is a Files row: a
//! bright accent band, a dark gap under it, and the URL on the text-box
//! fill. One add row sits under the last line.
//! A line that is not at depth 0, or that has a chosen commit, shows a clock
//! mark on its right. The header
//! clock opens that line's current month and marks days that have a commit.
//! Choosing a dotted day loads that day's commits. Choosing a row shows its
//! message and becomes that line's snapshot. Clone is still a separate press.
//! It does not start a clone from the calendar.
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
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(test)]
use std::sync::Mutex;
use std::sync::{mpsc, Arc};
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;
use gtk::glib::clone;
use gtk::subclass::prelude::ObjectSubclassIsExt;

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

/// History steps on the clone URL row. `All` is a full fetch and omits `depth`.
pub(crate) const HISTORY_DEPTH_LABELS: &[&str] = &["0", "5", "10", "20", "50", "100", "All"];

/// `None` is All (a full history). An unknown index stays on the default step, 0.
#[must_use]
pub(crate) fn history_depth_choice(index: u32) -> Option<u64> {
    match HISTORY_DEPTH_LABELS.get(usize::try_from(index).unwrap_or(usize::MAX)) {
        Some(&"All") => None,
        Some(label) => Some(label.parse::<u64>().unwrap_or(0)),
        None => Some(0),
    }
}

/// Dropdown index for a stored depth. `None` is All.
///
/// A number that is not one of the steps shows `0`.
#[must_use]
pub(crate) fn history_depth_index(depth: Option<u64>) -> u32 {
    let index = match depth {
        None => HISTORY_DEPTH_LABELS.len() - 1,
        Some(depth) => HISTORY_DEPTH_LABELS
            .iter()
            .position(|label| label.parse::<u64>().ok() == Some(depth))
            .unwrap_or(0),
    };
    u32::try_from(index).unwrap_or(0)
}

/// The depth control edits this line when it is a public GitHub repository URL.
#[must_use]
pub(crate) fn history_depth_ready(line: &str) -> bool {
    crate::github::parse_clone_url(line).is_ok()
}

/// The first public GitHub URL in the box.
#[cfg(test)]
#[must_use]
pub(crate) fn calendar_repo(text: &str) -> Option<GithubRepoRef> {
    parse_clone_lines(text)
        .into_iter()
        .find_map(|(_, parsed)| parsed.ok())
}

const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

const MONTH_DOT_PX: i32 = 8;

/// English month title. `None` when `month` is outside 1–12.
#[must_use]
pub(crate) fn month_title(year: i32, month: i32) -> Option<String> {
    let name = MONTH_NAMES.get(usize::try_from(month).ok()?.checked_sub(1)?)?;
    Some(format!("{name} {year}"))
}

/// Days in `month` (`1`–`12`). February follows the Gregorian leap rule.
#[must_use]
pub(crate) fn days_in_month(year: i32, month: i32) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 400 == 0 || (year % 4 == 0 && year % 100 != 0) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Move `by` months. `None` outside year 1–9999.
#[must_use]
pub(crate) fn shift_month(year: i32, month: i32, by: i32) -> Option<(i32, i32)> {
    let index = year
        .checked_mul(12)?
        .checked_add(month - 1)?
        .checked_add(by)?;
    let next_year = index.div_euclid(12);
    let next_month = index.rem_euclid(12) + 1;
    (1..=9999)
        .contains(&next_year)
        .then_some((next_year, next_month))
}

fn current_month() -> Option<(i32, i32)> {
    let now = glib::DateTime::now_local().ok()?;
    Some((now.year(), now.month()))
}

/// Local midnight at the start of `month`, and local midnight at the start of
/// the next month, both as UTC timestamps for the commits query.
pub(crate) fn month_bounds(year: i32, month: i32) -> Option<(String, String)> {
    let start = glib::DateTime::from_local(year, month, 1, 0, 0, 0.0).ok()?;
    let (next_year, next_month) = shift_month(year, month, 1)?;
    let end = glib::DateTime::from_local(next_year, next_month, 1, 0, 0, 0.0).ok()?;
    let since = start.to_utc().ok()?.format_iso8601().ok()?.to_string();
    let until = end.to_utc().ok()?.format_iso8601().ok()?.to_string();
    Some((since, until))
}

/// Local midnight at the start of `day`, and local midnight at the start of
/// the next day, both as UTC timestamps for that day's commits query.
pub(crate) fn day_bounds(year: i32, month: i32, day: i32) -> Option<(String, String)> {
    let span = i32::from(days_in_month(year, month));
    if !(1..=span).contains(&day) {
        return None;
    }
    let start = glib::DateTime::from_local(year, month, day, 0, 0, 0.0).ok()?;
    let end = if day < span {
        glib::DateTime::from_local(year, month, day + 1, 0, 0, 0.0).ok()?
    } else {
        let (next_year, next_month) = shift_month(year, month, 1)?;
        glib::DateTime::from_local(next_year, next_month, 1, 0, 0, 0.0).ok()?
    };
    let since = start.to_utc().ok()?.format_iso8601().ok()?.to_string();
    let until = end.to_utc().ok()?.format_iso8601().ok()?.to_string();
    Some((since, until))
}

pub(crate) fn local_day_in_month(iso: &str, year: i32, month: i32) -> Option<u8> {
    let parsed = glib::DateTime::from_iso8601(iso, None).ok()?;
    let local = parsed.to_local().ok()?;
    if local.year() == year && local.month() == month {
        u8::try_from(local.day_of_month())
            .ok()
            .filter(|day| *day >= 1)
    } else {
        None
    }
}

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

/// Buffer line of the trailing add row. The empty box is that row.
/// A last line that still has text has no add row yet.
#[must_use]
pub(crate) fn add_row_index(text: &str) -> Option<usize> {
    if text.is_empty() {
        return Some(0);
    }
    let mut last = 0usize;
    let mut last_empty = false;
    for (index, line) in text.split('\n').enumerate() {
        last = index;
        last_empty = line.trim().is_empty();
    }
    last_empty.then_some(last)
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

/// Where Tab moves in the clone dialog. The URL box is the first stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PanelSlot {
    Box,
    Depth,
    Clock,
    Cancel,
    Clone,
}

/// Next focus stop. Inactive depth and clock are skipped.
#[must_use]
pub(crate) fn panel_tab(
    current: PanelSlot,
    shift: bool,
    depth_on: bool,
    clock_on: bool,
) -> PanelSlot {
    let mut order = vec![PanelSlot::Box];
    if depth_on {
        order.push(PanelSlot::Depth);
    }
    if clock_on {
        order.push(PanelSlot::Clock);
    }
    order.push(PanelSlot::Cancel);
    order.push(PanelSlot::Clone);
    let pos = order.iter().position(|slot| *slot == current).unwrap_or(0);
    let next = if shift {
        (pos + order.len() - 1) % order.len()
    } else {
        (pos + 1) % order.len()
    };
    order[next]
}

/// Tooltip on a line whose depth or commit is not the default.
pub(crate) const LINE_MARK_TIP: &str = "Commit history changed";

mod url_view {
    use std::cell::Cell;

    /// Accent above the glyphs, inside the selected band. A Files row is
    /// taller than the text.
    pub(super) const ROW_PAD: i32 = 4;
    /// Dark space under each entry, the gap between Files rows.
    pub(super) const ROW_GAP: i32 = 6;
    /// Blue space between the text box and the line clock.
    pub(super) const MARK_GAP: i32 = 10;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    #[derive(Debug)]
    pub struct CloneUrlView {
        pub(super) plate_line: Cell<i32>,
    }

    impl Default for CloneUrlView {
        fn default() -> Self {
            Self {
                plate_line: Cell::new(-1),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for CloneUrlView {
        const NAME: &'static str = "GitManagerCloneUrlView";
        type Type = super::CloneUrlView;
        type ParentType = gtk::TextView;
    }

    impl ObjectImpl for CloneUrlView {}

    impl WidgetImpl for CloneUrlView {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            self.paint_row(snapshot);
            self.parent_snapshot(snapshot);
        }
    }

    impl TextViewImpl for CloneUrlView {}

    impl CloneUrlView {
        /// Bright accent on the active row, with the glyph strip left clear
        /// so the text view's own fill stays the text box. The gap under the
        /// band is unpainted.
        fn paint_row(&self, snapshot: &gtk::Snapshot) {
            let line = self.plate_line.get();
            if line < 0 {
                return;
            }
            let view = self.obj();
            let width = view.width();
            if width <= 0 {
                return;
            }
            let Some(iter) = view.buffer().iter_at_line(line) else {
                return;
            };
            let (buf_y, height) = view.line_yrange(&iter);
            let above = view.pixels_above_lines().max(0);
            let below = view.pixels_below_lines().max(0);
            let glyph = height - above - below;
            if glyph <= 0 {
                return;
            }
            let gap = (below - above).max(0);
            let band = height - gap;
            if band <= 0 {
                return;
            }
            let (_, y) = view.buffer_to_window_coords(gtk::TextWindowType::Widget, 0, buf_y);
            let left = gutter_px(&view, gtk::TextWindowType::Left);
            let right = gutter_px(&view, gtk::TextWindowType::Right);
            let accent = accent_color(view.upcast_ref());
            let yf = y as f32;
            let band_f = band as f32;
            if left > 0 {
                snapshot.append_color(
                    &accent,
                    &gtk::graphene::Rect::new(0.0, yf, left as f32, band_f),
                );
            }
            if right > 0 {
                let x = (width - right).max(0) as f32;
                snapshot.append_color(
                    &accent,
                    &gtk::graphene::Rect::new(x, yf, right as f32, band_f),
                );
            }
            let well_x = left.max(0) as f32;
            let well_w = (width - left - right).max(0) as f32;
            if well_w <= 0.0 {
                return;
            }
            if above > 0 {
                snapshot.append_color(
                    &accent,
                    &gtk::graphene::Rect::new(well_x, yf, well_w, above as f32),
                );
            }
            let bottom = (band - above - glyph).max(0);
            if bottom > 0 {
                let by = y + above + glyph;
                snapshot.append_color(
                    &accent,
                    &gtk::graphene::Rect::new(well_x, by as f32, well_w, bottom as f32),
                );
            }
        }
    }

    fn gutter_px(view: &super::CloneUrlView, window: gtk::TextWindowType) -> i32 {
        view.gutter(window)
            .map(|widget| widget.width())
            .unwrap_or(0)
    }

    fn accent_color(view: &gtk::TextView) -> gtk::gdk::RGBA {
        #[allow(deprecated)]
        view.style_context()
            .lookup_color("accent_bg_color")
            .unwrap_or_else(|| gtk::gdk::RGBA::new(0.208, 0.518, 0.894, 1.0))
    }
}

glib::wrapper! {
    pub struct CloneUrlView(ObjectSubclass<url_view::CloneUrlView>)
        @extends gtk::TextView, gtk::Widget,
        @implements gtk::Accessible, gtk::AccessibleText, gtk::Buildable, gtk::ConstraintTarget, gtk::Scrollable;
}

impl CloneUrlView {
    fn new() -> Self {
        let view: Self = glib::Object::builder()
            .property("monospace", true)
            .property("accepts-tab", false)
            .property("wrap-mode", gtk::WrapMode::None)
            .property("top-margin", 6i32)
            .property("bottom-margin", 6i32)
            .property("left-margin", 6i32)
            .property("right-margin", 6i32)
            .build();
        view.set_pixels_above_lines(url_view::ROW_PAD);
        view.set_pixels_below_lines(url_view::ROW_PAD + url_view::ROW_GAP);
        view.add_css_class("clone-url-lines");
        view
    }

    fn set_plate_line(&self, line: i32) {
        if self.imp().plate_line.get() == line {
            return;
        }
        self.imp().plate_line.set(line);
        self.queue_draw();
    }

    #[cfg(test)]
    fn plate_line(&self) -> Option<i32> {
        let line = self.imp().plate_line.get();
        (line >= 0).then_some(line)
    }
}

fn gutter_line() -> gtk::Overlay {
    let label = gtk::Label::builder()
        .xalign(1.0)
        .width_chars(1)
        .valign(gtk::Align::Center)
        .margin_bottom(url_view::ROW_GAP)
        .css_classes(["monospace", "dim-label"])
        .build();
    let row = gtk::Overlay::builder().child(&label).build();
    let image = gtk::Image::from_icon_name("list-add-symbolic");
    image.set_pixel_size(12);
    image.set_visible(false);
    image.set_can_target(false);
    image.set_focusable(false);
    image.set_halign(gtk::Align::Center);
    image.set_valign(gtk::Align::Center);
    image.set_margin_bottom(url_view::ROW_GAP);
    image.add_css_class("clone-line-add");
    image.add_css_class("dim-label");
    row.add_overlay(&image);
    row
}

fn gutter_label(row: &gtk::Overlay) -> gtk::Label {
    row.child()
        .and_then(|child| child.downcast::<gtk::Label>().ok())
        .expect("gutter number")
}

fn gutter_add(row: &gtk::Overlay) -> gtk::Image {
    let mut child = row.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if let Ok(image) = widget.downcast::<gtk::Image>() {
            return image;
        }
    }
    panic!("add icon");
}

/// Number the gutter: one row per buffer line, so a bad line's number
/// can carry the `error` class (doc L171). The selected line's number sits
/// on the accent band. The last empty line shows `list-add-symbolic` and
/// no number. Reuses existing rows across edits. `line_px` is the full
/// line slot, including the dark gap.
pub(crate) fn paint_gutter(
    gutter: &gtk::Box,
    text: &str,
    bad: &[usize],
    selected: Option<usize>,
    line_px: i32,
) {
    let add_at = add_row_index(text);
    let mut cursor = gutter.first_child();
    for (index, number) in gutter_text(text).split('\n').enumerate() {
        let row = match cursor.take() {
            Some(widget) => {
                cursor = widget.next_sibling();
                match widget.downcast::<gtk::Overlay>() {
                    Ok(existing) => existing,
                    Err(other) => {
                        gutter.remove(&other);
                        let fresh = gutter_line();
                        gutter.append(&fresh);
                        fresh
                    }
                }
            }
            None => {
                let fresh = gutter_line();
                gutter.append(&fresh);
                fresh
            }
        };
        if line_px > 0 {
            row.set_size_request(-1, line_px);
        }
        let label = gutter_label(&row);
        let add = add_at == Some(index);
        if label.label().as_str() != number {
            label.set_label(number);
        }
        gutter_add(&row).set_visible(add);
        let chosen = selected == Some(index);
        if chosen {
            row.add_css_class("clone-line-active");
        } else if row.has_css_class("clone-line-active") {
            row.remove_css_class("clone-line-active");
        }
        let wrong = bad.contains(&(index + 1));
        if wrong {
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
            if chosen && label.has_css_class("dim-label") {
                label.remove_css_class("dim-label");
            }
            if !chosen && !label.has_css_class("dim-label") {
                label.add_css_class("dim-label");
            }
        }
        if chosen && label.has_css_class("dim-label") {
            label.remove_css_class("dim-label");
        }
    }
    while let Some(extra) = cursor {
        cursor = extra.next_sibling();
        gutter.remove(&extra);
    }
}

fn mark_row() -> gtk::Box {
    let row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .halign(gtk::Align::End)
        .valign(gtk::Align::Center)
        .can_target(false)
        .focusable(false)
        .build();
    let image = gtk::Image::from_icon_name("preferences-system-time-symbolic");
    image.set_pixel_size(12);
    image.set_visible(false);
    image.set_can_target(false);
    image.set_focusable(false);
    image.set_tooltip_text(Some(LINE_MARK_TIP));
    image.set_valign(gtk::Align::Center);
    image.set_margin_start(url_view::MARK_GAP);
    image.set_margin_bottom(url_view::ROW_GAP);
    image.add_css_class("clone-line-mark");
    row.append(&image);
    row
}

/// One right-gutter row per buffer line. `on` shows the clock mark.
/// `line_px` is the full line slot, including the dark gap. The active
/// row's icon uses the accent foreground, on the blue band.
pub(crate) fn paint_line_marks(
    column: &gtk::Box,
    line_px: i32,
    flagged: &[bool],
    selected: Option<usize>,
) {
    let mut cursor = column.first_child();
    for (index, on) in flagged.iter().enumerate() {
        let row = match cursor.take() {
            Some(widget) => {
                cursor = widget.next_sibling();
                match widget.downcast::<gtk::Box>() {
                    Ok(existing) => existing,
                    Err(other) => {
                        column.remove(&other);
                        let fresh = mark_row();
                        column.append(&fresh);
                        fresh
                    }
                }
            }
            None => {
                let fresh = mark_row();
                column.append(&fresh);
                fresh
            }
        };
        if line_px > 0 {
            row.set_size_request(-1, line_px);
        }
        row.set_hexpand(true);
        row.set_valign(gtk::Align::Fill);
        if selected == Some(index) {
            row.add_css_class("clone-line-active");
        } else if row.has_css_class("clone-line-active") {
            row.remove_css_class("clone-line-active");
        }
        if let Some(image) = row
            .first_child()
            .and_then(|child| child.downcast::<gtk::Image>().ok())
        {
            image.set_visible(*on);
        }
    }
    while let Some(extra) = cursor {
        cursor = extra.next_sibling();
        column.remove(&extra);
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
pub(crate) fn panel_key(
    key: gtk::gdk::Key,
    ctrl: bool,
    in_box: bool,
    hold_enter: bool,
) -> PanelKey {
    let enter = matches!(
        key,
        gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter | gtk::gdk::Key::ISO_Enter
    );
    if key == gtk::gdk::Key::Escape {
        PanelKey::Close
    } else if enter && (ctrl || (!in_box && !hold_enter)) {
        PanelKey::Clone
    } else {
        PanelKey::Pass
    }
}

enum MonthNote {
    Dates(Vec<u8>),
    Done,
    Failed(crate::github::MonthMiss),
}

enum DayNote {
    Rows(Vec<crate::github::DayCommit>),
    Done,
    Failed(crate::github::MonthMiss),
}

struct SnapshotPick {
    repo: GithubRepoRef,
}

/// Depth and commit for one URL line. The mark follows that line's text.
struct LineChoice {
    mark: gtk::TextMark,
    slug: String,
    /// `None` is All. Depth 0 with no commit is not stored.
    depth: Option<u64>,
    sha: Option<String>,
}

impl LineChoice {
    fn shows_mark(&self) -> bool {
        self.sha.is_some() || self.depth != Some(crate::git::LINKED_PUBLIC_CLONE_DEPTH)
    }
}

struct SelectedLine {
    line: i32,
    gutter: usize,
    repo: GithubRepoRef,
}

pub(crate) struct ClonePanel {
    pub(crate) window: adw::Window,
    pub(crate) view: gtk::TextView,
    pub(crate) depth: gtk::DropDown,
    pub(crate) clock: gtk::Button,
    pub(crate) month_popover: gtk::Popover,
    pub(crate) month_title: gtk::Label,
    pub(crate) month_prev: gtk::Button,
    pub(crate) month_next: gtk::Button,
    pub(crate) month_error: gtk::Label,
    pub(crate) month_spinner: adw::Spinner,
    month_grid: gtk::Grid,
    month_dots: RefCell<Vec<Option<gtk::Image>>>,
    month_shown: Cell<(i32, i32)>,
    month_repo: RefCell<Option<GithubRepoRef>>,
    month_gen: Arc<AtomicU64>,
    month_marks: RefCell<[bool; 32]>,
    pub(crate) day_list: gtk::ListBox,
    pub(crate) day_message: gtk::Label,
    day_pane: gtk::Box,
    day_commits: RefCell<Vec<crate::github::DayCommit>>,
    snapshot: RefCell<Option<SnapshotPick>>,
    choices: RefCell<Vec<LineChoice>>,
    bad_lines: RefCell<Vec<usize>>,
    /// Set while Clone clears the box, so the queue can still read each line.
    keeping: Cell<bool>,
    /// Set while the trailing add row is inserted, so that insert does not loop.
    adding_row: Cell<bool>,
    /// Set while an idle is waiting to insert the add row.
    add_queued: Cell<bool>,
    /// Set while the dropdown is loaded from a line, so that load does not write.
    applying: Cell<bool>,
    /// Set while the day list is cleared, so that clear does not drop a line's commit.
    restoring_days: Cell<bool>,
    lookup: Lookup,
    pub(crate) gutter: gtk::Box,
    pub(crate) marks: gtk::Box,
    pub(crate) line_no: gtk::Label,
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
        *self.bad_lines.borrow_mut() = bad.to_vec();
        self.repaint_chrome();
    }

    /// The step selected on the URL row. `None` is All.
    #[must_use]
    pub(crate) fn history_depth(&self) -> Option<u64> {
        history_depth_choice(self.depth.selected())
    }

    /// The accent dot for `day` (`1`–`31`) in the open month.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn month_dot(&self, day: u8) -> Option<gtk::Image> {
        self.month_dots.borrow().get(usize::from(day))?.clone()
    }

    /// The commit stored on the line that names `repo`.
    #[must_use]
    pub(crate) fn snapshot_sha_for(&self, repo: &GithubRepoRef) -> Option<String> {
        self.choices.borrow().iter().find_map(|choice| {
            choice
                .slug
                .eq_ignore_ascii_case(&repo.slug())
                .then(|| choice.sha.clone())
                .flatten()
        })
    }

    /// Depth stored on the line that names `repo`. An unmarked line stays at 0.
    #[must_use]
    pub(crate) fn depth_for(&self, repo: &GithubRepoRef) -> Option<u64> {
        self.choices
            .borrow()
            .iter()
            .find(|choice| choice.slug.eq_ignore_ascii_case(&repo.slug()))
            .map(|choice| choice.depth)
            .unwrap_or(Some(crate::git::LINKED_PUBLIC_CLONE_DEPTH))
    }

    fn buffer_line(buffer: &gtk::TextBuffer, line: i32) -> String {
        let Some(start) = buffer.iter_at_line(line) else {
            return String::new();
        };
        let mut end = start;
        if !end.ends_line() {
            end.forward_to_line_end();
        }
        buffer.text(&start, &end, false).to_string()
    }

    fn selected_line(&self) -> Option<SelectedLine> {
        let buffer = self.view.buffer();
        let line = buffer.iter_at_mark(&buffer.get_insert()).line();
        let text = Self::buffer_line(&buffer, line);
        if !history_depth_ready(&text) {
            return None;
        }
        let repo = crate::github::parse_clone_url(&text).ok()?;
        let mut gutter = 0usize;
        for index in 0..=line {
            if !Self::buffer_line(&buffer, index).trim().is_empty() {
                gutter += 1;
            }
        }
        Some(SelectedLine { line, gutter, repo })
    }

    fn choice_on_line(buffer: &gtk::TextBuffer, choice: &LineChoice) -> i32 {
        buffer.iter_at_mark(&choice.mark).line()
    }

    fn sync_choices(&self) {
        if self.keeping.get() {
            return;
        }
        let buffer = self.view.buffer();
        let old = std::mem::take(&mut *self.choices.borrow_mut());
        let mut kept = Vec::new();
        let mut seen = Vec::new();
        for choice in old {
            let line = Self::choice_on_line(&buffer, &choice);
            let text = Self::buffer_line(&buffer, line);
            match crate::github::parse_clone_url(&text) {
                Ok(repo) if repo.slug().eq_ignore_ascii_case(&choice.slug) => {
                    if seen.contains(&line) {
                        buffer.delete_mark(&choice.mark);
                    } else {
                        seen.push(line);
                        kept.push(LineChoice {
                            slug: repo.slug(),
                            ..choice
                        });
                    }
                }
                _ => buffer.delete_mark(&choice.mark),
            }
        }
        *self.choices.borrow_mut() = kept;
    }

    fn discard_choices(&self) {
        let buffer = self.view.buffer();
        for choice in self.choices.borrow_mut().drain(..) {
            buffer.delete_mark(&choice.mark);
        }
    }

    fn line_of_slug(&self, slug: &str) -> Option<i32> {
        let buffer = self.view.buffer();
        (0..buffer.line_count()).find(|line| {
            crate::github::parse_clone_url(&Self::buffer_line(&buffer, *line))
                .is_ok_and(|repo| repo.slug().eq_ignore_ascii_case(slug))
        })
    }

    fn stored_on_line(&self, line: i32) -> (Option<u64>, Option<String>) {
        let buffer = self.view.buffer();
        self.choices
            .borrow()
            .iter()
            .find(|choice| Self::choice_on_line(&buffer, choice) == line)
            .map(|choice| (choice.depth, choice.sha.clone()))
            .unwrap_or((Some(crate::git::LINKED_PUBLIC_CLONE_DEPTH), None))
    }

    fn write_line(&self, line: i32, slug: String, depth: Option<u64>, sha: Option<String>) {
        let buffer = self.view.buffer();
        let drop_choice = depth == Some(crate::git::LINKED_PUBLIC_CLONE_DEPTH) && sha.is_none();
        let existing = self
            .choices
            .borrow()
            .iter()
            .position(|choice| Self::choice_on_line(&buffer, choice) == line);
        if let Some(index) = existing {
            if drop_choice {
                let choice = self.choices.borrow_mut().remove(index);
                buffer.delete_mark(&choice.mark);
            } else if let Some(choice) = self.choices.borrow_mut().get_mut(index) {
                choice.slug = slug;
                choice.depth = depth;
                choice.sha = sha;
            }
            return;
        }
        if drop_choice {
            return;
        }
        let Some(iter) = buffer.iter_at_line(line) else {
            return;
        };
        let mark = buffer.create_mark(None, &iter, false);
        self.choices.borrow_mut().push(LineChoice {
            mark,
            slug,
            depth,
            sha,
        });
    }

    fn store_selected_depth(&self, depth: Option<u64>) {
        let Some(selected) = self.selected_line() else {
            return;
        };
        let (_, sha) = self.stored_on_line(selected.line);
        self.write_line(selected.line, selected.repo.slug(), depth, sha);
        self.repaint_chrome();
    }

    fn store_sha_for(&self, repo: &GithubRepoRef, sha: Option<String>) {
        let Some(line) = self.line_of_slug(&repo.slug()) else {
            return;
        };
        let (depth, _) = self.stored_on_line(line);
        self.write_line(line, repo.slug(), depth, sha);
        self.repaint_chrome();
    }

    fn flagged_lines(&self) -> Vec<bool> {
        let buffer = self.view.buffer();
        let mut flags = vec![false; usize::try_from(buffer.line_count()).unwrap_or(0)];
        for choice in self.choices.borrow().iter() {
            if !choice.shows_mark() {
                continue;
            }
            let line = usize::try_from(Self::choice_on_line(&buffer, choice)).unwrap_or(usize::MAX);
            if let Some(flag) = flags.get_mut(line) {
                *flag = true;
            }
        }
        flags
    }

    fn repaint_chrome(&self) {
        let buffer = self.view.buffer();
        let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
        let selected = self
            .selected_line()
            .map(|line| usize::try_from(line.line).unwrap_or(usize::MAX));
        let line_px = self
            .view
            .buffer()
            .iter_at_line(0)
            .map(|iter| self.view.line_yrange(&iter).1)
            .unwrap_or(0);
        paint_gutter(
            &self.gutter,
            &text,
            &self.bad_lines.borrow(),
            selected,
            line_px,
        );
        paint_line_marks(&self.marks, line_px, &self.flagged_lines(), selected);
        self.set_plate(selected.and_then(|line| i32::try_from(line).ok()));
    }

    /// The active line, or none when the cursor is not on a public GitHub URL.
    #[cfg(test)]
    pub(crate) fn plate_line(&self) -> Option<i32> {
        self.view
            .downcast_ref::<CloneUrlView>()
            .and_then(CloneUrlView::plate_line)
    }

    fn set_plate(&self, line: Option<i32>) {
        let Some(view) = self.view.downcast_ref::<CloneUrlView>() else {
            return;
        };
        view.set_plate_line(line.unwrap_or(-1));
    }

    /// The buffer needs its trailing add row. The insert itself waits for
    /// idle, so it does not run inside this buffer's `changed` signal.
    fn wants_add_row(&self) -> bool {
        if self.keeping.get() || self.adding_row.get() || self.add_queued.get() {
            return false;
        }
        let buffer = self.view.buffer();
        let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
        if text.is_empty() {
            return false;
        }
        let needed = text.chars().all(|ch| ch == '\n') || {
            let last = buffer.line_count() - 1;
            !Self::buffer_line(&buffer, last).trim().is_empty()
        };
        if needed {
            self.add_queued.set(true);
        }
        needed
    }

    /// Keep one empty add row under the last line of text. The empty box
    /// is that row already. A buffer of only newlines collapses to it.
    /// The cursor stays on the line the user was editing.
    pub(crate) fn finish_add_row(&self) {
        self.add_queued.set(false);
        if self.keeping.get() {
            return;
        }
        let buffer = self.view.buffer();
        let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
        if text.is_empty() {
            return;
        }
        if text.chars().all(|ch| ch == '\n') {
            self.adding_row.set(true);
            buffer.set_text("");
            self.adding_row.set(false);
            return;
        }
        let last = buffer.line_count() - 1;
        if Self::buffer_line(&buffer, last).trim().is_empty() {
            return;
        }
        let insert_at_end = buffer.iter_at_mark(&buffer.get_insert()).is_end();
        self.adding_row.set(true);
        let mut end = buffer.end_iter();
        buffer.insert(&mut end, "\n");
        self.adding_row.set(false);
        if insert_at_end {
            let line = buffer.line_count().saturating_sub(2);
            if let Some(mut iter) = buffer.iter_at_line(line) {
                if !iter.ends_line() {
                    iter.forward_to_line_end();
                }
                buffer.place_cursor(&iter);
            }
        }
    }

    fn refresh_controls(&self) {
        self.applying.set(true);
        match self.selected_line() {
            Some(selected) => {
                let (depth, _) = self.stored_on_line(selected.line);
                self.depth.set_selected(history_depth_index(depth));
                self.depth.set_sensitive(true);
                self.clock.set_sensitive(true);
                self.line_no.set_label(&selected.gutter.to_string());
                self.line_no.set_visible(true);
            }
            None => {
                self.depth.set_sensitive(false);
                self.clock.set_sensitive(false);
                self.line_no.set_visible(false);
            }
        }
        self.applying.set(false);
    }

    fn focus_inside(widget: &gtk::Widget) -> bool {
        if widget.has_focus() {
            return true;
        }
        widget
            .root()
            .and_then(|root| gtk::prelude::RootExt::focus(&root))
            .is_some_and(|focus| focus.is_ancestor(widget))
    }

    fn move_tab(&self, shift: bool) -> bool {
        let current = if self.view.has_focus() {
            PanelSlot::Box
        } else if Self::focus_inside(self.depth.upcast_ref()) {
            PanelSlot::Depth
        } else if self.clock.has_focus() {
            PanelSlot::Clock
        } else if self.cancel.has_focus() {
            PanelSlot::Cancel
        } else if self.clone.has_focus() {
            PanelSlot::Clone
        } else {
            return false;
        };
        let next = panel_tab(
            current,
            shift,
            self.depth.is_sensitive(),
            self.clock.is_sensitive(),
        );
        match next {
            PanelSlot::Box => {
                self.view.grab_focus();
            }
            PanelSlot::Depth => {
                self.depth.grab_focus();
            }
            PanelSlot::Clock => {
                self.clock.grab_focus();
            }
            PanelSlot::Cancel => {
                self.cancel.grab_focus();
            }
            PanelSlot::Clone => {
                self.clone.grab_focus();
            }
        }
        true
    }

    fn miss_copy(miss: crate::github::MonthMiss) -> &'static str {
        match miss {
            crate::github::MonthMiss::RateLimited => RATE_LIMITED_COPY,
            crate::github::MonthMiss::NotPublic => NOT_PUBLIC_COPY,
            crate::github::MonthMiss::Unreachable => UNREACHABLE_COPY,
        }
    }

    fn cancel_month(&self) {
        self.month_gen.fetch_add(1, Ordering::AcqRel);
        self.month_spinner.set_visible(false);
    }

    fn show_month_days(&self, days: &[u8]) {
        let dots = self.month_dots.borrow();
        let mut marks = self.month_marks.borrow_mut();
        for day in days {
            let index = usize::from(*day);
            if let Some(mark) = marks.get_mut(index) {
                *mark = true;
            }
            if let Some(Some(dot)) = dots.get(index) {
                dot.set_visible(true);
            }
        }
    }

    fn reset_day_rows(&self) {
        self.restoring_days.set(true);
        *self.snapshot.borrow_mut() = None;
        self.day_commits.borrow_mut().clear();
        self.day_message.set_label("");
        while let Some(row) = self.day_list.row_at_index(0) {
            self.day_list.remove(&row);
        }
        self.restoring_days.set(false);
    }

    fn show_day_rows(&self, commits: &[crate::github::DayCommit]) {
        for commit in commits {
            if self
                .day_commits
                .borrow()
                .iter()
                .any(|have| have.sha == commit.sha)
            {
                continue;
            }
            self.day_commits.borrow_mut().push(commit.clone());
            self.day_list.append(&day_row(commit));
        }
    }

    fn paint_month_grid(self: &Rc<Self>, year: i32, month: i32) {
        while let Some(child) = self.month_grid.first_child() {
            self.month_grid.remove(&child);
        }
        for (column, name) in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
            .iter()
            .enumerate()
        {
            let label = gtk::Label::builder()
                .label(*name)
                .css_classes(["dim-label"])
                .focusable(false)
                .build();
            self.month_grid
                .attach(&label, i32::try_from(column).unwrap_or(0), 0, 1, 1);
        }
        let mut dots = vec![None; 32];
        *self.month_marks.borrow_mut() = [false; 32];
        let lead = glib::DateTime::from_local(year, month, 1, 12, 0, 0.0)
            .ok()
            .map(|day| day.day_of_week().saturating_sub(1))
            .unwrap_or(0);
        let span = i32::from(days_in_month(year, month));
        for day in 1..=span {
            let slot = lead + day - 1;
            let cell = gtk::Box::new(gtk::Orientation::Vertical, 0);
            cell.set_size_request(32, 36);
            cell.set_focusable(false);
            let number = gtk::Label::new(Some(&day.to_string()));
            number.set_focusable(false);
            number.set_can_target(false);
            let dot = gtk::Image::from_icon_name("media-record-symbolic");
            dot.set_pixel_size(MONTH_DOT_PX);
            dot.add_css_class("files-row-change-dot");
            dot.set_visible(false);
            dot.set_can_target(false);
            cell.append(&number);
            cell.append(&dot);
            let gesture = gtk::GestureClick::new();
            gesture.set_button(gtk::gdk::BUTTON_PRIMARY);
            let panel = Rc::clone(self);
            let day_number = u8::try_from(day).unwrap_or(0);
            gesture.connect_released(move |gesture, presses, _, _| {
                if presses != 1 {
                    return;
                }
                gesture.set_state(gtk::EventSequenceState::Claimed);
                panel.choose_day(day_number);
            });
            cell.add_controller(gesture);
            if let Ok(index) = usize::try_from(day) {
                dots[index] = Some(dot);
            }
            self.month_grid
                .attach(&cell, slot.rem_euclid(7), 1 + slot.div_euclid(7), 1, 1);
        }
        *self.month_dots.borrow_mut() = dots;
    }

    /// Load the commits on a dotted day. A day with no dot does nothing.
    pub(crate) fn choose_day(self: &Rc<Self>, day: u8) {
        let marked = self
            .month_marks
            .borrow()
            .get(usize::from(day))
            .copied()
            .unwrap_or(false);
        if !marked {
            return;
        }
        let (year, month) = self.month_shown.get();
        self.load_day(year, month, day);
    }

    fn load_day(self: &Rc<Self>, year: i32, month: i32, day: u8) {
        let Some(repo) = self.month_repo.borrow().clone() else {
            return;
        };
        let Some((since, until)) = day_bounds(year, month, i32::from(day)) else {
            return;
        };
        self.reset_day_rows();
        self.day_pane.set_visible(true);
        self.month_error.set_visible(false);
        self.month_spinner.set_visible(true);
        let ticket = self.month_gen.fetch_add(1, Ordering::AcqRel) + 1;
        let gen = Arc::clone(&self.month_gen);
        let lookup = Arc::clone(&self.lookup);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let cancel = AtomicBool::new(false);
            let stopped = || gen.load(Ordering::Acquire) != ticket;
            if stopped() {
                return;
            }
            let branch = match crate::github::load_default_branch(lookup.as_ref(), &repo, &cancel) {
                Ok(branch) => branch,
                Err(miss) => {
                    if !stopped() {
                        let _ = tx.send(DayNote::Failed(miss));
                    }
                    return;
                }
            };
            let mut page = 1u32;
            loop {
                if stopped() {
                    return;
                }
                let batch = match crate::github::load_day_page(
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
                        if !stopped() {
                            let _ = tx.send(DayNote::Failed(miss));
                        }
                        return;
                    }
                };
                let rows: Vec<_> = batch
                    .commits
                    .into_iter()
                    .filter(|commit| local_day_in_month(&commit.at, year, month) == Some(day))
                    .collect();
                if stopped() {
                    return;
                }
                if !rows.is_empty() {
                    let _ = tx.send(DayNote::Rows(rows));
                }
                match crate::github::month_after_page(batch.len, page, 0, 0) {
                    crate::github::MonthStep::Another => page += 1,
                    crate::github::MonthStep::Finished => {
                        let _ = tx.send(DayNote::Done);
                        return;
                    }
                    crate::github::MonthStep::TooLong => {
                        let _ = tx.send(DayNote::Failed(crate::github::MonthMiss::Unreachable));
                        return;
                    }
                }
            }
        });
        let panel = Rc::clone(self);
        glib::timeout_add_local(Duration::from_millis(20), move || {
            if panel.month_gen.load(Ordering::Acquire) != ticket {
                return glib::ControlFlow::Break;
            }
            loop {
                match rx.try_recv() {
                    Ok(DayNote::Rows(rows)) => panel.show_day_rows(&rows),
                    Ok(DayNote::Done) => {
                        panel.month_spinner.set_visible(false);
                        panel.month_error.set_visible(false);
                        return glib::ControlFlow::Break;
                    }
                    Ok(DayNote::Failed(miss)) => {
                        panel.reset_day_rows();
                        panel.month_spinner.set_visible(false);
                        panel.month_error.set_label(Self::miss_copy(miss));
                        panel.month_error.set_visible(true);
                        return glib::ControlFlow::Break;
                    }
                    Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        if panel.month_gen.load(Ordering::Acquire) == ticket
                            && panel.month_spinner.is_visible()
                        {
                            panel.reset_day_rows();
                            panel.month_spinner.set_visible(false);
                            panel.month_error.set_label(UNREACHABLE_COPY);
                            panel.month_error.set_visible(true);
                        }
                        return glib::ControlFlow::Break;
                    }
                }
            }
        });
    }

    fn load_month(self: &Rc<Self>, repo: GithubRepoRef, year: i32, month: i32) {
        self.reset_day_rows();
        self.day_pane.set_visible(false);
        let Some(title) = month_title(year, month) else {
            return;
        };
        let Some((since, until)) = month_bounds(year, month) else {
            self.month_error.set_label(UNREACHABLE_COPY);
            self.month_error.set_visible(true);
            self.month_spinner.set_visible(false);
            return;
        };
        self.month_shown.set((year, month));
        *self.month_repo.borrow_mut() = Some(repo.clone());
        self.month_title.set_label(&title);
        self.paint_month_grid(year, month);
        self.month_error.set_visible(false);
        self.month_spinner.set_visible(true);
        let ticket = self.month_gen.fetch_add(1, Ordering::AcqRel) + 1;
        let gen = Arc::clone(&self.month_gen);
        let lookup = Arc::clone(&self.lookup);
        let span = days_in_month(year, month);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let cancel = AtomicBool::new(false);
            let stopped = || gen.load(Ordering::Acquire) != ticket;
            if stopped() {
                return;
            }
            let branch = match crate::github::load_default_branch(lookup.as_ref(), &repo, &cancel) {
                Ok(branch) => branch,
                Err(miss) => {
                    if !stopped() {
                        let _ = tx.send(MonthNote::Failed(miss));
                    }
                    return;
                }
            };
            let mut page = 1u32;
            let mut seen = [false; 32];
            let mut known = 0u8;
            loop {
                if stopped() {
                    return;
                }
                let batch = match crate::github::load_commit_page(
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
                        if !stopped() {
                            let _ = tx.send(MonthNote::Failed(miss));
                        }
                        return;
                    }
                };
                let mut days = Vec::new();
                for date in &batch.dates {
                    if let Some(day) = local_day_in_month(date, year, month) {
                        let index = usize::from(day);
                        if index < seen.len() && !seen[index] {
                            seen[index] = true;
                            known = known.saturating_add(1);
                            days.push(day);
                        }
                    }
                }
                if stopped() {
                    return;
                }
                let _ = tx.send(MonthNote::Dates(days));
                match crate::github::month_after_page(batch.len, page, known, span) {
                    crate::github::MonthStep::Another => page += 1,
                    crate::github::MonthStep::Finished => {
                        let _ = tx.send(MonthNote::Done);
                        return;
                    }
                    crate::github::MonthStep::TooLong => {
                        let _ = tx.send(MonthNote::Failed(crate::github::MonthMiss::Unreachable));
                        return;
                    }
                }
            }
        });
        let panel = Rc::clone(self);
        glib::timeout_add_local(Duration::from_millis(20), move || {
            if panel.month_gen.load(Ordering::Acquire) != ticket {
                return glib::ControlFlow::Break;
            }
            loop {
                match rx.try_recv() {
                    Ok(MonthNote::Dates(days)) => panel.show_month_days(&days),
                    Ok(MonthNote::Done) => {
                        panel.month_spinner.set_visible(false);
                        panel.month_error.set_visible(false);
                        return glib::ControlFlow::Break;
                    }
                    Ok(MonthNote::Failed(miss)) => {
                        panel.month_spinner.set_visible(false);
                        panel.month_error.set_label(Self::miss_copy(miss));
                        panel.month_error.set_visible(true);
                        return glib::ControlFlow::Break;
                    }
                    Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        if panel.month_gen.load(Ordering::Acquire) == ticket
                            && panel.month_spinner.is_visible()
                        {
                            panel.month_spinner.set_visible(false);
                            panel.month_error.set_label(UNREACHABLE_COPY);
                            panel.month_error.set_visible(true);
                        }
                        return glib::ControlFlow::Break;
                    }
                }
            }
        });
    }

    fn open_current_month(self: &Rc<Self>) {
        let Some(selected) = self.selected_line() else {
            return;
        };
        let repo = selected.repo;
        let Some((year, month)) = current_month() else {
            return;
        };
        self.load_month(repo, year, month);
        self.month_popover.popup();
    }

    fn shift_open_month(self: &Rc<Self>, by: i32) {
        let (year, month) = self.month_shown.get();
        let Some((year, month)) = shift_month(year, month, by) else {
            return;
        };
        let Some(repo) = self.month_repo.borrow().clone() else {
            return;
        };
        self.load_month(repo, year, month);
    }

    fn retarget_month(self: &Rc<Self>) {
        let selected = self.selected_line();
        let moved = self.snapshot.borrow().as_ref().is_some_and(|pick| {
            selected
                .as_ref()
                .is_none_or(|line| !line.repo.slug().eq_ignore_ascii_case(&pick.repo.slug()))
        });
        if moved {
            self.reset_day_rows();
            self.day_pane.set_visible(false);
        }
        if !self.month_popover.is_visible() {
            return;
        }
        match selected {
            Some(selected) => {
                let same =
                    self.month_repo.borrow().as_ref().is_some_and(|saved| {
                        saved.slug().eq_ignore_ascii_case(&selected.repo.slug())
                    });
                if !same {
                    let (year, month) = self.month_shown.get();
                    self.load_month(selected.repo, year, month);
                }
            }
            None => {
                self.cancel_month();
                self.month_popover.popdown();
            }
        }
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
    let view: gtk::TextView = CloneUrlView::new().upcast();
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
    paint_gutter(&gutter, "", &[], None, 0);
    view.set_gutter(gtk::TextWindowType::Left, Some(&gutter));
    let marks = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .valign(gtk::Align::Start)
        .margin_top(6)
        .margin_end(4)
        .focusable(false)
        .can_target(false)
        .build();
    view.set_gutter(gtk::TextWindowType::Right, Some(&marks));
    let placeholder_gutter = gtk::Label::builder()
        .xalign(1.0)
        .width_chars(1)
        .css_classes(["monospace", "dim-label"])
        .margin_start(6)
        .margin_end(6)
        .margin_top(6 + url_view::ROW_PAD)
        .can_target(false)
        .focusable(false)
        .build();
    let placeholder = gtk::Label::builder()
        .label(PANEL_PLACEHOLDER)
        .css_classes(["monospace", "dim-label"])
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Start)
        .margin_top(6 + url_view::ROW_PAD)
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
        .hexpand(true)
        .vexpand(true)
        .has_frame(true)
        .focusable(false)
        .build();
    let depth = gtk::DropDown::from_strings(HISTORY_DEPTH_LABELS);
    depth.set_selected(0);
    depth.set_sensitive(false);
    depth.set_tooltip_text(Some("History depth"));
    depth.update_property(&[gtk::accessible::Property::Label("History depth")]);
    let depth_label = gtk::Label::builder()
        .label("History")
        .css_classes(["dim-label"])
        .valign(gtk::Align::Center)
        .focusable(false)
        .selectable(false)
        .build();
    let line_no = gtk::Label::builder()
        .width_chars(2)
        .xalign(1.0)
        .css_classes(["monospace"])
        .visible(false)
        .focusable(false)
        .selectable(false)
        .build();
    line_no.update_property(&[gtk::accessible::Property::Label("Selected line")]);
    let depth_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    depth_box.set_valign(gtk::Align::Center);
    depth_box.append(&line_no);
    depth_box.append(&depth_label);
    depth_box.append(&depth);
    let clock = gtk::Button::from_icon_name("preferences-system-time-symbolic");
    clock.set_sensitive(false);
    clock.set_tooltip_text(Some("Commit days"));
    clock.update_property(&[gtk::accessible::Property::Label("Commit days")]);
    let month_title = gtk::Label::builder()
        .label("")
        .hexpand(true)
        .halign(gtk::Align::Center)
        .focusable(false)
        .selectable(false)
        .build();
    let month_prev = gtk::Button::from_icon_name("go-previous-symbolic");
    month_prev.set_tooltip_text(Some("Previous month"));
    let month_next = gtk::Button::from_icon_name("go-next-symbolic");
    month_next.set_tooltip_text(Some("Next month"));
    let month_header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    month_header.append(&month_prev);
    month_header.append(&month_title);
    month_header.append(&month_next);
    let month_grid = gtk::Grid::builder()
        .row_spacing(2)
        .column_spacing(2)
        .halign(gtk::Align::Center)
        .build();
    let month_error = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .max_width_chars(28)
        .css_classes(["error"])
        .visible(false)
        .focusable(false)
        .selectable(false)
        .build();
    let month_spinner = adw::Spinner::builder()
        .width_request(16)
        .height_request(16)
        .visible(false)
        .halign(gtk::Align::Center)
        .build();
    let month_body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .margin_top(8)
        .margin_bottom(8)
        .margin_start(8)
        .margin_end(8)
        .build();
    month_body.append(&month_header);
    month_body.append(&month_grid);
    month_body.append(&month_spinner);
    month_body.append(&month_error);
    let day_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["boxed-list"])
        .build();
    day_list.update_property(&[gtk::accessible::Property::Label("Commits on this day")]);
    let day_scroll = gtk::ScrolledWindow::builder()
        .child(&day_list)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(120)
        .width_request(240)
        .vexpand(true)
        .focusable(false)
        .build();
    let day_message = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .selectable(true)
        .max_width_chars(36)
        .focusable(false)
        .build();
    day_message.update_property(&[gtk::accessible::Property::Label("Commit message")]);
    let day_pane = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .visible(false)
        .build();
    day_pane.append(&day_scroll);
    day_pane.append(&day_message);
    let month_columns = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    month_columns.append(&month_body);
    month_columns.append(&day_pane);
    let month_popover = gtk::Popover::builder()
        .has_arrow(true)
        .position(gtk::PositionType::Bottom)
        .css_classes(["snapshot-month"])
        .child(&month_columns)
        .build();
    month_popover.set_parent(&clock);
    depth_box.append(&clock);
    help.set_hexpand(true);
    help.set_valign(gtk::Align::Center);
    let help_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    help_row.append(&help);
    help_row.append(&depth_box);
    let url_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    url_row.set_vexpand(true);
    url_row.append(&scrolled);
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
    content.append(&help_row);
    content.append(&url_row);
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
        depth,
        clock,
        month_popover,
        month_title,
        month_prev,
        month_next,
        month_error,
        month_spinner,
        month_grid,
        month_dots: RefCell::new(vec![None; 32]),
        month_shown: Cell::new((0, 0)),
        month_repo: RefCell::new(None),
        month_gen: Arc::new(AtomicU64::new(0)),
        month_marks: RefCell::new([false; 32]),
        day_list: day_list.clone(),
        day_message: day_message.clone(),
        day_pane: day_pane.clone(),
        day_commits: RefCell::new(Vec::new()),
        snapshot: RefCell::new(None),
        choices: RefCell::new(Vec::new()),
        bad_lines: RefCell::new(Vec::new()),
        keeping: Cell::new(false),
        adding_row: Cell::new(false),
        add_queued: Cell::new(false),
        applying: Cell::new(false),
        restoring_days: Cell::new(false),
        lookup: Arc::clone(&lookup),
        gutter,
        marks,
        line_no,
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
        #[weak(rename_to = error)]
        panel.error,
        #[weak(rename_to = clone_button)]
        panel.clone,
        #[weak]
        placeholder_row,
        move |buffer| {
            if let Some(panel) = edited.upgrade() {
                let maintaining = panel.adding_row.get();
                if !maintaining && panel.wants_add_row() {
                    let later = edited.clone();
                    glib::idle_add_local_once(move || {
                        if let Some(panel) = later.upgrade() {
                            panel.finish_add_row();
                        }
                    });
                }
                if !maintaining {
                    panel.bad_lines.borrow_mut().clear();
                    panel.sync_choices();
                    panel.refresh_controls();
                    panel.retarget_month();
                    panel.check.set(panel.check.get() + 1);
                    if panel.checking() {
                        panel.show_spinner(false);
                    }
                }
                panel.repaint_chrome();
            }
            let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
            placeholder_row.set_visible(text.is_empty());
            clone_button.set_sensitive(text.lines().any(|line| !line.trim().is_empty()));
            let maintaining = edited.upgrade().is_some_and(|panel| panel.adding_row.get());
            if !maintaining {
                error.set_visible(false);
            }
        }
    ));
    let moved = Rc::downgrade(&panel);
    buffer.connect_mark_set(move |buffer, _iter, mark| {
        if mark != &buffer.get_insert() {
            return;
        }
        let Some(panel) = moved.upgrade() else {
            return;
        };
        if panel.adding_row.get() {
            return;
        }
        panel.repaint_chrome();
        panel.refresh_controls();
        panel.retarget_month();
    });
    let depth_pick = Rc::downgrade(&panel);
    panel.depth.connect_selected_notify(move |_| {
        let Some(panel) = depth_pick.upgrade() else {
            return;
        };
        if panel.applying.get() || !panel.depth.is_sensitive() {
            return;
        }
        panel.store_selected_depth(panel.history_depth());
    });
    let mapped = Rc::downgrade(&panel);
    panel.view.connect_map(move |_| {
        if let Some(panel) = mapped.upgrade() {
            panel.repaint_chrome();
        }
    });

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
                        panel.keeping.set(true);
                        panel.view.buffer().set_text("");
                        on_clone(repos.iter().map(|(_, repo)| repo.clone()).collect());
                        panel.keeping.set(false);
                        panel.discard_choices();
                        panel.repaint_chrome();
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
    let day_pick = Rc::downgrade(&panel);
    panel.day_list.connect_row_selected(move |_, row| {
        let Some(panel) = day_pick.upgrade() else {
            return;
        };
        if panel.restoring_days.get() {
            return;
        }
        let Some(row) = row else {
            *panel.snapshot.borrow_mut() = None;
            panel.day_message.set_label("");
            if let Some(repo) = panel.month_repo.borrow().clone() {
                panel.store_sha_for(&repo, None);
            }
            return;
        };
        let index = usize::try_from(row.index()).ok();
        let commit = index.and_then(|index| panel.day_commits.borrow().get(index).cloned());
        let Some(commit) = commit else {
            return;
        };
        panel.day_message.set_label(&commit.message);
        let Some(repo) = panel.month_repo.borrow().clone() else {
            return;
        };
        *panel.snapshot.borrow_mut() = Some(SnapshotPick { repo: repo.clone() });
        panel.store_sha_for(&repo, Some(commit.sha));
    });
    let clock_open = Rc::downgrade(&panel);
    panel.clock.connect_clicked(move |_| {
        let Some(panel) = clock_open.upgrade() else {
            return;
        };
        if !panel.clock.is_sensitive() {
            return;
        }
        if panel.month_popover.is_visible() {
            panel.cancel_month();
            panel.month_popover.popdown();
        } else {
            panel.open_current_month();
        }
    });
    let month_prev = Rc::downgrade(&panel);
    panel.month_prev.connect_clicked(move |_| {
        if let Some(panel) = month_prev.upgrade() {
            panel.shift_open_month(-1);
        }
    });
    let month_next = Rc::downgrade(&panel);
    panel.month_next.connect_clicked(move |_| {
        if let Some(panel) = month_next.upgrade() {
            panel.shift_open_month(1);
        }
    });
    let month_popover = panel.month_popover.clone();
    panel.clock.connect_destroy(move |_| {
        month_popover.unparent();
    });
    let hidden = Rc::downgrade(&panel);
    panel.window.connect_hide(move |_| {
        if let Some(panel) = hidden.upgrade() {
            panel.check.set(panel.check.get() + 1);
            if panel.checking() {
                panel.show_spinner(false);
            }
            panel.error.set_visible(false);
            panel.cancel_month();
        }
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let tab_panel = Rc::downgrade(&panel);
    keys.connect_key_pressed(clone!(
        #[strong]
        run,
        #[weak(rename_to = window)]
        panel.window,
        #[weak(rename_to = view)]
        panel.view,
        #[weak(rename_to = clock)]
        panel.clock,
        #[weak(rename_to = month_popover)]
        panel.month_popover,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, state| {
            if matches!(key, gtk::gdk::Key::Tab | gtk::gdk::Key::ISO_Left_Tab) {
                if let Some(panel) = tab_panel.upgrade() {
                    let shift = state.contains(gtk::gdk::ModifierType::SHIFT_MASK)
                        || key == gtk::gdk::Key::ISO_Left_Tab;
                    if panel.move_tab(shift) {
                        return glib::Propagation::Stop;
                    }
                }
            }
            let ctrl = state.contains(gtk::gdk::ModifierType::CONTROL_MASK);
            let hold_enter = clock.has_focus() || month_popover.is_visible();
            match panel_key(key, ctrl, view.has_focus(), hold_enter) {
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
    /// `None` is a full history. `Some(n)` is the stored depth.
    record: RefCell<
        Option<Arc<dyn Fn(&str, &PathBuf, Option<u64>, bool) -> Result<(), String> + Send + Sync>>,
    >,
    /// Depth chosen on the URL row when each slug was queued. `None` is All.
    depths: RefCell<HashMap<String, Option<u64>>>,
    /// Commit chosen for that slug. Absent clones the tip and stays unpinned.
    snapshots: RefCell<HashMap<String, String>>,
    /// Runs on the UI thread after a clone is recorded: library refresh and toast.
    on_landed: RefCell<Rc<dyn Fn(&str, &PathBuf)>>,
    on_success: RefCell<Rc<dyn Fn()>>,
    /// Runs on the UI thread whenever queue or row state changes.
    on_state_change: RefCell<Rc<dyn Fn()>>,
    /// Catalog and Clone & Archive jobs, keyed by slug. A failure stays for Retry.
    jobs: RefCell<HashMap<String, CloneJob>>,
    /// Latest transfer sample from the active clone worker.
    progress_slot: Arc<crate::git::CloneProgressSlot>,
    started: Cell<Option<std::time::Instant>>,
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
                let depth = bound.panel.depth_for(&repo);
                let sha = bound.panel.snapshot_sha_for(&repo);
                let added = {
                    let mut batch = bound.batch.borrow_mut();
                    let mut queue = bound.queue.borrow_mut();
                    batch.add(&mut queue, &slug)
                };
                if added {
                    bound.remember_depth(&slug, depth);
                    bound.remember_snapshot(&slug, sha);
                }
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
    let bound = Rc::new(PanelQueue {
        panel,
        progress: progress.clone(),
        batch,
        queue,
        source,
        worker: RefCell::new(None),
        record: RefCell::new(None),
        depths: RefCell::new(HashMap::new()),
        snapshots: RefCell::new(HashMap::new()),
        on_landed: RefCell::new(Rc::new(|_, _| {})),
        on_success: RefCell::new(Rc::new(|| {})),
        on_state_change: RefCell::new(Rc::new(|| {})),
        jobs: RefCell::new(HashMap::new()),
        progress_slot: Arc::new(crate::git::CloneProgressSlot::new()),
        started: Cell::new(None),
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
        record: Arc<dyn Fn(&str, &PathBuf, Option<u64>, bool) -> Result<(), String> + Send + Sync>,
    ) {
        *self.record.borrow_mut() = Some(record);
    }

    fn remember_depth(&self, slug: &str, depth: Option<u64>) {
        self.depths.borrow_mut().insert(slug.to_string(), depth);
    }

    fn remember_snapshot(&self, slug: &str, sha: Option<String>) {
        let mut snapshots = self.snapshots.borrow_mut();
        match sha {
            Some(sha) => {
                snapshots.insert(slug.to_string(), sha);
            }
            None => {
                snapshots.remove(slug);
            }
        }
    }

    fn chosen_snapshot(&self, slug: &str) -> Option<String> {
        self.snapshots.borrow().get(slug).cloned()
    }

    /// Depth stored for `slug`. A slug queued without a choice stays at 0.
    fn chosen_depth(&self, slug: &str) -> Option<u64> {
        self.depths
            .borrow()
            .get(slug)
            .copied()
            .unwrap_or(Some(crate::git::LINKED_PUBLIC_CLONE_DEPTH))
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

    /// Shared sample the clone worker updates and the progress timers read.
    #[must_use]
    pub(crate) fn progress_slot(&self) -> Arc<crate::git::CloneProgressSlot> {
        Arc::clone(&self.progress_slot)
    }

    /// Read the latest sample once and return `(tick, elapsed)`.
    #[must_use]
    pub(crate) fn current_progress(&self) -> (crate::git::CloneProgress, Option<Duration>) {
        let tick = self.progress_slot.latest();
        if self.started.get().is_none() && (tick.current > 0 || tick.total > 0) {
            self.started.set(Some(std::time::Instant::now()));
        }
        let elapsed = self.started.get().map(|start| start.elapsed());
        (tick, elapsed)
    }

    fn reset_progress(&self) {
        self.progress_slot.reset();
        self.started.set(None);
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
        let progress_slot = Arc::clone(&self.progress_slot);
        let flag = cancel.clone();
        let record = self.record.borrow().clone();
        let slug_for_record = slug.clone();
        let stored = self
            .chosen_depth(&slug)
            .filter(|_| crate::git::shallow_clone_url(&url));
        let sha = self.chosen_snapshot(&slug);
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
                        // `stored` is the URL-row step. All and a file URL are a full fetch.
                        // `sha` checks that commit out. Absent clones the tip.
                        let result = (if let Some(sha) = sha.clone() {
                            crate::git::clone_public_snapshot(
                                &url,
                                &checkout,
                                &sha,
                                stored,
                                Some(progress_slot.as_ref()),
                                Some(&flag),
                            )
                            .map(|landed| landed.pinned)
                        } else {
                            crate::git::clone_public_at_depth(
                                &url,
                                &checkout,
                                stored,
                                Some(progress_slot.as_ref()),
                                Some(&flag),
                            )
                            .map(|_| false)
                        })
                        .and_then(|pinned| {
                            if dest.exists() {
                                return Err(git2::Error::from_str("destination already exists"));
                            }
                            std::fs::rename(&checkout, &dest)
                                .map_err(|err| git2::Error::from_str(&err.to_string()))?;
                            Ok((dest.clone(), pinned))
                        })
                        .map_err(|err| row_failure_copy(err.message()));
                        match std::fs::remove_dir(&staging) {
                            Ok(()) => result,
                            Err(err) => match result {
                                Ok((path, _)) => Err(format!(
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
                    Ok((path, pinned)) => match record {
                        Some(record) => {
                            record(&slug_for_record, &path, stored, pinned).map(|()| path)
                        }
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

fn day_row(commit: &crate::github::DayCommit) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let subject = gtk::Label::builder()
        .label(&commit.subject)
        .halign(gtk::Align::Start)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .focusable(false)
        .build();
    let id = gtk::Label::builder()
        .label(crate::github::short_commit_id(&commit.sha).unwrap_or(""))
        .css_classes(["dim-label", "monospace"])
        .focusable(false)
        .build();
    line.append(&subject);
    line.append(&id);
    row.set_child(Some(&line));
    row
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
