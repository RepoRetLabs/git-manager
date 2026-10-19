//! Review of a tracking-sync plan. Nothing here writes the index.
//!
//! Stop tracking starts checked. Start tracking starts unchecked.
//! Select all skips a secret, a key, a certificate, a file over 10 MB,
//! a build path, and an LFS add. A personal ignore rule starts unchecked.
//! Each list shows at most 500 rows. The rest still follow that section.
//! The two lists sit side by side in a fixed 594 by 428 review.
//! Each list is a fixed whole-row height, a multiple of 39px, and extra
//! rows scroll inside that list. Cancel and Apply sit on the bottom
//! padding. The lists keep that height and sit just above those buttons.
//! Each check holds its section weakly, so a closed review is freed.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;

use super::ignore::IgnoreScope;
use super::tracking_sync::{Plan, SyncPath};

pub(crate) const ROW_CAP: usize = 500;
pub(crate) const FILTER_AT: usize = 50;
pub(crate) const HUGE_BYTES: u64 = 10 * 1024 * 1024;
pub(crate) const WHOLE_REPO: &str = "These rules cover the whole repository";
pub(crate) const PUSH_BODY: &str = "Files stay on disk. After you commit and push, a file you stopped tracking disappears for everyone else on their next pull.";
pub(crate) const EMPTY_BODY: &str = "Tracking already matches the ignore rules.";
pub(crate) const MACHINE_NOTE: &str = "Only your machine ignores this";
pub(crate) const REPO_NOTE: &str = "Only this repository ignores this";
pub(crate) const APP_NOTE: &str = "Only this app ignores this";
pub(crate) const LFS_NOTE: &str = "LFS file: add with git lfs";
pub(crate) const EMPTY_STOP: &str = "Nothing to stop tracking";
pub(crate) const EMPTY_START: &str = "Nothing to start tracking";
const ROOT_CAPTION: &str = "Repository root";

/// Dialog content. 16 + 275 + 12 + 275 + 16. The review does not follow
/// the host window.
const DIALOG_W: i32 = 594;
const DIALOG_H: i32 = 428;
const BOX_W: i32 = 275;
const BOX_GAP: i32 = 12;
/// Measured row pitch under this GTK theme. The spec's 3px padding, 17px
/// name line, and 13px caption land at 39px: the content box is 33px and
/// the padding makes the rest. Rows stay at this pitch so nothing clips.
const ROW_H: i32 = 39;
/// Five rows keep the fixed 428px review. Six rows raise the sheet.
/// The minimum and the maximum are this same multiple of 39px, so the
/// list cannot stop between rows. Extra rows scroll inside the list.
const LIST_ROWS: i32 = 5;
const BOX_MAX_H: i32 = ROW_H * LIST_ROWS;
const ICON_PX: i32 = 16;

const BUILD_DIRS: &[&str] = &[
    "target",
    "node_modules",
    "dist",
    "build",
    "out",
    "__pycache__",
    ".next",
    ".nuxt",
    "coverage",
    ".gradle",
];

/// Which list a row belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Untrack,
    Add,
}

/// How paths past the row cap follow the section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rest {
    /// The hidden paths stay out.
    None,
    /// Hidden paths use the section's starting checks.
    Default,
    /// Hidden paths use Select all.
    Bulk,
}

/// One path in the review, visible or past the cap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReviewRow {
    pub(crate) rel: String,
    pub(crate) source: String,
    pub(crate) note: String,
    pub(crate) warn: bool,
    pub(crate) lfs: bool,
    /// Set on a Stop row that has a deciding rule. Start rows stay `None`.
    pub(crate) scope: Option<IgnoreScope>,
    pub(crate) checked: bool,
}

/// One side of the review.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SectionModel {
    pub(crate) kind: Kind,
    pub(crate) title: String,
    pub(crate) rows: Vec<ReviewRow>,
    pub(crate) hidden: Vec<ReviewRow>,
    pub(crate) rest: Rest,
}

/// Both sides. Built on the compare worker. The dialog only paints it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReviewModel {
    pub(crate) untrack: SectionModel,
    pub(crate) add: SectionModel,
}

impl ReviewModel {
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.untrack.total() == 0 && self.add.total() == 0
    }

    #[must_use]
    pub(crate) fn body(&self) -> &'static str {
        if self.is_empty() {
            EMPTY_BODY
        } else {
            PUSH_BODY
        }
    }
}

impl SectionModel {
    #[must_use]
    pub(crate) fn total(&self) -> usize {
        self.rows.len().saturating_add(self.hidden.len())
    }

    #[must_use]
    pub(crate) fn show_filter(&self) -> bool {
        self.total() > FILTER_AT
    }
}

/// Turn a plan into the two lists. `workdir` is only for file size and kind.
#[must_use]
pub(crate) fn from_plan(plan: &Plan, workdir: &Path) -> ReviewModel {
    ReviewModel {
        untrack: section_from(Kind::Untrack, &plan.untrack, workdir),
        add: section_from(Kind::Add, &plan.add, workdir),
    }
}

/// Paths this section would write, including the hidden rest.
#[must_use]
#[cfg(test)]
pub(crate) fn chosen_rels(section: &SectionModel) -> Vec<String> {
    let mut out = Vec::new();
    for row in &section.rows {
        if row.checked {
            out.push(row.rel.clone());
        }
    }
    for row in &section.hidden {
        if take_hidden(section.kind, section.rest, row) {
            out.push(row.rel.clone());
        }
    }
    out
}

/// Check every row Select all is allowed to check. Warnings and LFS adds stay off.
#[cfg(test)]
pub(crate) fn select_all(section: &mut SectionModel) {
    section.rest = Rest::Bulk;
    for row in &mut section.rows {
        row.checked = bulk_checks(section.kind, row);
    }
}

/// Label under a capped list. `None` when every path is on screen.
#[must_use]
pub(crate) fn more_label(hidden: usize) -> Option<String> {
    if hidden == 0 {
        None
    } else {
        Some(format!("and {hidden} more"))
    }
}

/// Worktree path from a `/`-separated relative path. A symlink is not opened.
#[must_use]
pub(crate) fn rel_path(rel: &str) -> PathBuf {
    let mut path = PathBuf::new();
    for part in rel.split('/') {
        if !part.is_empty() && part != "." {
            path.push(part);
        }
    }
    path
}

fn section_from(kind: Kind, paths: &[SyncPath], workdir: &Path) -> SectionModel {
    let mut rows = Vec::new();
    let mut hidden = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        let row = review_row(kind, path, workdir);
        if index < ROW_CAP {
            rows.push(row);
        } else {
            hidden.push(row);
        }
    }
    let rest = if kind == Kind::Untrack && !paths.is_empty() {
        Rest::Default
    } else {
        Rest::None
    };
    SectionModel {
        kind,
        title: section_title(kind, paths.len()),
        rows,
        hidden,
        rest,
    }
}

fn section_title(kind: Kind, total: usize) -> String {
    match kind {
        Kind::Untrack => format!("Stop tracking · {total}"),
        Kind::Add => format!("Start tracking · {total}"),
    }
}

struct PathParts {
    name: String,
    parent: Option<String>,
    grand: Option<String>,
}

fn path_parts(rel: &str) -> PathParts {
    let parts: Vec<&str> = rel.split('/').filter(|part| !part.is_empty()).collect();
    let name = parts.last().copied().unwrap_or(rel).to_string();
    let parent = parts
        .len()
        .checked_sub(2)
        .map(|index| parts[index].to_string());
    let grand = parts
        .len()
        .checked_sub(3)
        .map(|index| parts[index].to_string());
    PathParts {
        name,
        parent,
        grand,
    }
}

fn file_name(rel: &str) -> &str {
    rel.rsplit('/').find(|part| !part.is_empty()).unwrap_or(rel)
}

fn collision_counts(peers: &[String]) -> HashMap<(String, String), usize> {
    let mut counts = HashMap::new();
    for rel in peers {
        let part = path_parts(rel);
        let Some(parent) = part.parent else {
            continue;
        };
        *counts.entry((part.name, parent)).or_insert(0) += 1;
    }
    counts
}

/// Parent folder under the file name. Root files say [`ROOT_CAPTION`].
///
/// When another listed path has the same file name and the same parent
/// folder name, the caption is `grandparent/parent` for a row that has a
/// grandparent. Case-only names stay on the parent caption. The tooltip
/// carries the full path.
fn folder_caption(rel: &str, counts: &HashMap<(String, String), usize>) -> String {
    let part = path_parts(rel);
    let Some(parent) = part.parent else {
        return ROOT_CAPTION.to_string();
    };
    let collide = counts
        .get(&(part.name, parent.clone()))
        .is_some_and(|count| *count > 1);
    if collide {
        match part.grand {
            Some(grand) => format!("{grand}/{parent}"),
            None => parent,
        }
    } else {
        parent
    }
}

fn row_caption(
    rel: &str,
    counts: &HashMap<(String, String), usize>,
    scope: Option<IgnoreScope>,
) -> String {
    let mut text = folder_caption(rel, counts);
    if let Some(note) = scope.and_then(scope_note) {
        text.push_str(" · ");
        text.push_str(note);
    }
    text
}

fn scope_note(scope: IgnoreScope) -> Option<&'static str> {
    match scope {
        IgnoreScope::Shared => None,
        IgnoreScope::Repo => Some(REPO_NOTE),
        IgnoreScope::Machine => Some(MACHINE_NOTE),
        IgnoreScope::App => Some(APP_NOTE),
    }
}

fn peer_rels(model: &ReviewModel) -> Vec<String> {
    let mut rels = Vec::new();
    for section in [&model.untrack, &model.add] {
        rels.extend(section.rows.iter().map(|row| row.rel.clone()));
        rels.extend(section.hidden.iter().map(|row| row.rel.clone()));
    }
    rels
}

fn review_row(kind: Kind, path: &SyncPath, workdir: &Path) -> ReviewRow {
    let source = path
        .source
        .as_ref()
        .map(|hit| hit.source.label())
        .unwrap_or_default();
    let scope = (kind == Kind::Untrack)
        .then(|| path.source.as_ref().map(|hit| hit.source.scope()))
        .flatten();
    let (warn, warn_note) = if kind == Kind::Add {
        add_warning(&path.rel, workdir)
    } else {
        (false, String::new())
    };
    let note = join_notes(warn_note, kind == Kind::Add && path.lfs, scope);
    let mut row = ReviewRow {
        rel: path.rel.clone(),
        source,
        note,
        warn,
        lfs: path.lfs,
        scope,
        checked: false,
    };
    row.checked = default_checks(kind, &row);
    row
}

fn join_notes(warn_note: String, lfs: bool, scope: Option<IgnoreScope>) -> String {
    let mut note = warn_note;
    if lfs {
        push_note(&mut note, LFS_NOTE);
    }
    if let Some(extra) = scope.and_then(scope_note) {
        push_note(&mut note, extra);
    }
    note
}

fn push_note(note: &mut String, extra: &str) {
    if !note.is_empty() {
        note.push('\n');
    }
    note.push_str(extra);
}

fn default_checks(kind: Kind, row: &ReviewRow) -> bool {
    kind == Kind::Untrack && row.scope.unwrap_or(IgnoreScope::Shared) == IgnoreScope::Shared
}

fn bulk_checks(kind: Kind, row: &ReviewRow) -> bool {
    if row.warn {
        return false;
    }
    !(kind == Kind::Add && row.lfs)
}

fn take_hidden(kind: Kind, rest: Rest, row: &ReviewRow) -> bool {
    match rest {
        Rest::None => false,
        Rest::Default => default_checks(kind, row),
        Rest::Bulk => bulk_checks(kind, row),
    }
}

fn add_warning(rel: &str, workdir: &Path) -> (bool, String) {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    if let Some(note) = secret_note(name) {
        return (true, note.to_string());
    }
    let abs = workdir.join(rel_path(rel));
    let meta = std::fs::symlink_metadata(&abs).ok();
    if meta
        .as_ref()
        .is_some_and(|info| info.file_type().is_file() && info.len() > HUGE_BYTES)
    {
        return (true, "Larger than 10 MB".to_string());
    }
    let is_dir = meta.as_ref().is_some_and(|info| info.file_type().is_dir());
    if build_dir(rel, is_dir) {
        return (true, "Build output".to_string());
    }
    (false, String::new())
}

fn secret_note(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with(".env") {
        return Some(".env file");
    }
    if lower.starts_with("id_rsa") || lower.ends_with(".pem") || lower.ends_with(".key") {
        return Some("Private key");
    }
    if lower.ends_with(".p12") {
        return Some("Certificate");
    }
    None
}

fn build_dir(rel: &str, is_dir: bool) -> bool {
    let parts: Vec<&str> = rel.split('/').filter(|part| !part.is_empty()).collect();
    let Some(last) = parts.len().checked_sub(1) else {
        return false;
    };
    parts.iter().enumerate().any(|(index, part)| {
        if !is_build_name(part) {
            return false;
        }
        index < last || is_dir
    })
}

fn is_build_name(part: &str) -> bool {
    let lower = part.to_ascii_lowercase();
    BUILD_DIRS.iter().any(|name| *name == lower)
}

/// Widgets for one open review. Apply reads the checks. It does not edit a file.
pub(crate) struct ReviewDialog {
    pub(crate) dialog: adw::Dialog,
    #[cfg(test)]
    pub(crate) titles: adw::WindowTitle,
    #[cfg(test)]
    pub(crate) body: gtk::Label,
    #[cfg(test)]
    pub(crate) rows: Vec<(String, gtk::CheckButton)>,
    #[cfg(test)]
    pub(crate) add_select_all: gtk::Button,
    pub(crate) cancel: gtk::Button,
    pub(crate) apply_btn: gtk::Button,
    collect: Rc<dyn Fn() -> (Vec<PathBuf>, Vec<PathBuf>)>,
}

impl ReviewDialog {
    #[must_use]
    pub(crate) fn collect(&self) -> (Vec<PathBuf>, Vec<PathBuf>) {
        (self.collect)()
    }
}

#[must_use]
pub(crate) fn build_dialog(model: &ReviewModel) -> ReviewDialog {
    let titles = adw::WindowTitle::new("Sync tracking", WHOLE_REPO);
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&titles));
    header.set_show_start_title_buttons(false);
    header.set_show_end_title_buttons(true);
    let body = gtk::Label::builder()
        .label(model.body())
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .hexpand(true)
        .halign(gtk::Align::Fill)
        .selectable(false)
        .focusable(false)
        .build();
    body.set_widget_name("tracking-body");
    let counts = collision_counts(&peer_rels(model));
    let untrack = build_section(&model.untrack, &counts);
    let add = build_section(&model.add, &counts);
    let columns = gtk::Box::new(gtk::Orientation::Horizontal, BOX_GAP);
    columns.set_widget_name("tracking-columns");
    columns.set_halign(gtk::Align::Start);
    columns.set_hexpand(true);
    columns.set_vexpand(true);
    columns.set_valign(gtk::Align::End);
    columns.append(&untrack.widget);
    columns.append(&add.widget);
    let cancel = gtk::Button::with_label("Cancel");
    let apply_btn = gtk::Button::with_label("Apply");
    apply_btn.add_css_class("suggested-action");
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&cancel);
    buttons.append(&apply_btn);
    let page = gtk::Box::new(gtk::Orientation::Vertical, 12);
    page.set_vexpand(true);
    page.set_widget_name("tracking-page");
    page.append(&body);
    page.append(&columns);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_start(16);
    content.set_margin_end(16);
    content.set_margin_top(12);
    content.set_margin_bottom(16);
    content.append(&page);
    content.append(&buttons);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&content));
    let dialog = adw::Dialog::builder()
        .title("Sync tracking")
        .content_width(DIALOG_W)
        .content_height(DIALOG_H)
        .follows_content_size(false)
        .child(&view)
        .build();
    let untrack_live = untrack.live;
    let add_live = add.live;
    refresh_apply(&apply_btn, &untrack_live, &add_live);
    // Enter follows Apply only while a checked row would change the index.
    arm_apply_default(&dialog, &apply_btn, &cancel);
    crate::preview::link_review::focus_dialog_start(&dialog, &apply_btn);
    wire_apply_refresh(&dialog, &apply_btn, &cancel, &untrack_live, &add_live);
    let collect = Rc::new(move || (collect_live(&untrack_live), collect_live(&add_live)));
    #[cfg(test)]
    let mut rows = untrack.rows;
    #[cfg(test)]
    rows.extend(add.rows);
    ReviewDialog {
        dialog,
        #[cfg(test)]
        titles,
        #[cfg(test)]
        body,
        #[cfg(test)]
        rows,
        #[cfg(test)]
        add_select_all: add.select_all,
        cancel,
        apply_btn,
        collect,
    }
}

struct SectionWidgets {
    widget: gtk::Box,
    #[cfg(test)]
    rows: Vec<(String, gtk::CheckButton)>,
    #[cfg(test)]
    select_all: gtk::Button,
    live: Rc<LiveSection>,
}

struct LiveSection {
    kind: Kind,
    rows: Vec<LiveRow>,
    hidden: Vec<ReviewRow>,
    rest: Cell<Rest>,
}

struct LiveRow {
    rel: String,
    check: gtk::CheckButton,
    warn: bool,
    lfs: bool,
    scope: Option<IgnoreScope>,
}

fn build_section(
    model: &SectionModel,
    counts: &HashMap<(String, String), usize>,
) -> SectionWidgets {
    let title = gtk::Label::builder()
        .label(&model.title)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .hexpand(true)
        .build();
    title.set_widget_name(match model.kind {
        Kind::Untrack => "tracking-stop-title",
        Kind::Add => "tracking-start-title",
    });
    let select_all = gtk::Button::with_label("Select all");
    select_all.set_sensitive(model.total() > 0);
    select_all.set_widget_name(match model.kind {
        Kind::Untrack => "tracking-stop-select",
        Kind::Add => "tracking-start-select",
    });
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    head.append(&title);
    head.append(&select_all);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let mut row_widgets = Vec::new();
    let mut live_rows = Vec::new();
    for row in &model.rows {
        let (wrap, check) = build_row(row, &row_caption(&row.rel, counts, row.scope));
        list.append(&wrap);
        row_widgets.push((row.rel.clone(), check.clone()));
        live_rows.push(LiveRow {
            rel: row.rel.clone(),
            check,
            warn: row.warn,
            lfs: row.lfs,
            scope: row.scope,
        });
    }
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .overlay_scrolling(false)
        .propagate_natural_height(true)
        .min_content_height(BOX_MAX_H)
        .max_content_height(BOX_MAX_H)
        .width_request(BOX_W)
        .build();
    scroll.add_css_class("tracking-review-list");
    scroll.set_vexpand(false);
    scroll.set_valign(gtk::Align::Start);
    scroll.set_widget_name(match model.kind {
        Kind::Untrack => "tracking-stop-scroll",
        Kind::Add => "tracking-start-scroll",
    });
    if model.rows.is_empty() {
        scroll.set_child(Some(&empty_box(model.kind)));
    } else {
        scroll.set_child(Some(&list));
    }
    let filter = gtk::SearchEntry::builder()
        .placeholder_text("Filter")
        .visible(model.show_filter())
        .build();
    filter.set_search_delay(0);
    filter.set_widget_name(match model.kind {
        Kind::Untrack => "tracking-stop-filter",
        Kind::Add => "tracking-start-filter",
    });
    let filter_rows = row_widgets.clone();
    filter.connect_search_changed(move |entry| {
        let query = entry.text().to_lowercase();
        for (rel, check) in &filter_rows {
            let show = query.is_empty() || rel.to_lowercase().contains(&query);
            set_row_visible(check, show);
        }
    });
    let widget = gtk::Box::new(gtk::Orientation::Vertical, 6);
    widget.set_width_request(BOX_W);
    widget.set_halign(gtk::Align::Start);
    widget.append(&head);
    widget.append(&filter);
    widget.append(&scroll);
    if let Some(text) = more_label(model.hidden.len()) {
        let more = gtk::Label::builder()
            .label(&text)
            .xalign(0.0)
            .css_classes(["dim-label"])
            .build();
        more.set_widget_name("tracking-more");
        widget.append(&more);
    }
    let live = Rc::new(LiveSection {
        kind: model.kind,
        rows: live_rows,
        hidden: model.hidden.clone(),
        rest: Cell::new(model.rest),
    });
    wire_section(&select_all, &live);
    SectionWidgets {
        widget,
        #[cfg(test)]
        rows: row_widgets,
        #[cfg(test)]
        select_all,
        live,
    }
}

fn empty_box(kind: Kind) -> gtk::Box {
    let text = match kind {
        Kind::Untrack => EMPTY_STOP,
        Kind::Add => EMPTY_START,
    };
    let label = gtk::Label::builder()
        .label(text)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .vexpand(true)
        .css_classes(["dim-label"])
        .build();
    label.set_widget_name(match kind {
        Kind::Untrack => "tracking-stop-empty",
        Kind::Add => "tracking-start-empty",
    });
    let host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    // No width request. The list's 1px border would make a BOX_W request
    // measure two pixels wider than the column.
    host.set_size_request(-1, BOX_MAX_H);
    host.append(&label);
    host
}

fn set_row_visible(check: &gtk::CheckButton, show: bool) {
    let row = check
        .parent()
        .and_then(|line| line.parent())
        .unwrap_or_else(|| check.clone().upcast::<gtk::Widget>());
    row.set_visible(show);
}

fn build_row(row: &ReviewRow, caption: &str) -> (gtk::Box, gtk::CheckButton) {
    let check = gtk::CheckButton::new();
    check.add_css_class("tracking-review-check");
    check.set_active(row.checked);
    check.set_valign(gtk::Align::Center);
    check.set_halign(gtk::Align::Center);
    check.set_size_request(ICON_PX, ICON_PX);
    let icon = file_icon(&row.rel);
    icon.set_valign(gtk::Align::Center);
    icon.set_widget_name("tracking-mime");
    let name = gtk::Label::builder()
        .label(file_name(&row.rel))
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .xalign(0.0)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .css_classes(["tracking-review-name"])
        .build();
    name.set_widget_name("tracking-name");
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    line.set_margin_start(4);
    line.set_margin_end(8);
    line.append(&check);
    line.append(&icon);
    line.append(&name);
    if row.warn {
        let mark = gtk::Image::from_icon_name("dialog-warning-symbolic");
        mark.set_pixel_size(ICON_PX);
        mark.set_valign(gtk::Align::Center);
        mark.set_widget_name("tracking-warn");
        mark.set_tooltip_text(row.note.lines().next());
        line.append(&mark);
    }
    if row.lfs {
        let mark = gtk::Image::from_icon_name("package-x-generic-symbolic");
        mark.set_pixel_size(ICON_PX);
        mark.set_valign(gtk::Align::Center);
        mark.set_widget_name("tracking-lfs");
        mark.set_tooltip_text(Some(LFS_NOTE));
        line.append(&mark);
    }
    let caption_label = gtk::Label::builder()
        .label(caption)
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .xalign(0.0)
        .hexpand(true)
        .css_classes(["caption", "dim-label", "tracking-review-caption"])
        .build();
    caption_label.set_margin_start(48);
    caption_label.set_margin_end(8);
    caption_label.set_widget_name("tracking-caption");
    let wrap = gtk::Box::new(gtk::Orientation::Vertical, 0);
    wrap.add_css_class("tracking-review-row");
    wrap.set_widget_name("tracking-row");
    wrap.set_height_request(ROW_H);
    wrap.set_tooltip_text(Some(&row.rel));
    wrap.append(&line);
    wrap.append(&caption_label);
    (wrap, check)
}

fn file_icon(rel: &str) -> gtk::Image {
    let (content_type, _) = gio::content_type_guess(Some(Path::new(rel)), None::<&[u8]>);
    let image = gtk::Image::from_gicon(&gio::content_type_get_icon(&content_type));
    image.set_pixel_size(ICON_PX);
    image.add_css_class("commit-file-icon");
    image
}

fn wire_section(select_all: &gtk::Button, live: &Rc<LiveSection>) {
    let select_live = Rc::clone(live);
    select_all.connect_clicked(move |_| {
        paint_checks(&select_live, Rest::Bulk);
    });
}

fn paint_checks(live: &LiveSection, rest: Rest) {
    live.rest.set(rest);
    for row in &live.rows {
        let flags = ReviewRow {
            rel: row.rel.clone(),
            source: String::new(),
            note: String::new(),
            warn: row.warn,
            lfs: row.lfs,
            scope: row.scope,
            checked: false,
        };
        let on = match rest {
            Rest::None => false,
            Rest::Default => default_checks(live.kind, &flags),
            Rest::Bulk => bulk_checks(live.kind, &flags),
        };
        row.check.set_active(on);
    }
}

fn collect_live(live: &LiveSection) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for row in &live.rows {
        if row.check.is_active() {
            out.push(rel_path(&row.rel));
        }
    }
    let rest = live.rest.get();
    for row in &live.hidden {
        if take_hidden(live.kind, rest, row) {
            out.push(rel_path(&row.rel));
        }
    }
    out
}

fn refresh_apply(apply_btn: &gtk::Button, untrack: &LiveSection, add: &LiveSection) {
    let any = !collect_live(untrack).is_empty() || !collect_live(add).is_empty();
    apply_btn.set_sensitive(any);
}

/// Enter activates the focused button. Keep that on Apply only while it can run.
///
/// A focused button can still activate after it turns insensitive, so move the
/// keyboard to Cancel when Apply keeps it.
fn arm_apply_default(dialog: &adw::Dialog, apply_btn: &gtk::Button, cancel: &gtk::Button) {
    if apply_btn.is_sensitive() {
        dialog.set_default_widget(Some(apply_btn));
        return;
    }
    let armed = dialog
        .default_widget()
        .is_some_and(|widget| widget == apply_btn.clone().upcast::<gtk::Widget>());
    if armed {
        dialog.set_default_widget(None::<&gtk::Widget>);
    }
    if apply_btn.is_focus() {
        let _ = cancel.grab_focus();
    }
}

fn wire_apply_refresh(
    dialog: &adw::Dialog,
    apply_btn: &gtk::Button,
    cancel: &gtk::Button,
    untrack: &Rc<LiveSection>,
    add: &Rc<LiveSection>,
) {
    // Each check owns this callback, and the section owns the check.
    // A strong section or dialog would keep the review after it closes.
    let untrack_weak = Rc::downgrade(untrack);
    let add_weak = Rc::downgrade(add);
    let dialog_weak = dialog.downgrade();
    let cancel_weak = cancel.downgrade();
    for live in [Rc::clone(untrack), Rc::clone(add)] {
        for row in &live.rows {
            let apply = apply_btn.clone();
            let untrack = untrack_weak.clone();
            let add = add_weak.clone();
            let dialog_weak = dialog_weak.clone();
            let cancel_weak = cancel_weak.clone();
            row.check.connect_toggled(move |_| {
                let Some(untrack) = untrack.upgrade() else {
                    return;
                };
                let Some(add) = add.upgrade() else {
                    return;
                };
                refresh_apply(&apply, &untrack, &add);
                let Some(dialog) = dialog_weak.upgrade() else {
                    return;
                };
                let Some(cancel) = cancel_weak.upgrade() else {
                    return;
                };
                arm_apply_default(&dialog, &apply, &cancel);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worktree::ignore::{IgnoreMatch, IgnoreMatchSource};
    use crate::worktree::tracking_sync::SyncPath;
    use gtk::prelude::{ObjectExt, WidgetExt};

    /// Return on a shown button. The dialog's Return binding activates the
    /// default widget through the window. GTK emits clicked when that key is
    /// released, and only once the button is realized.
    fn release_return(button: &gtk::Button) {
        use gtk::glib::translate::IntoGlib;

        let button = button.clone();
        crate::test_support::pump_until_for(
            || "Apply is on screen".to_string(),
            5_000,
            || button.is_realized(),
        );
        let keyval = gtk::gdk::Key::Return.into_glib();
        let state = gtk::gdk::ModifierType::empty();
        let root = button.root().expect("dialog root");
        root.emit_by_name::<()>("activate-default", &[]);
        let controllers = button.observe_controllers();
        let mut released = false;
        for index in 0..controllers.n_items() {
            let Some(item) = controllers.item(index) else {
                continue;
            };
            let Ok(controller) = item.downcast::<gtk::EventControllerKey>() else {
                continue;
            };
            let _ = controller.emit_by_name::<bool>("key-pressed", &[&keyval, &0u32, &state]);
            controller.emit_by_name::<()>("key-released", &[&keyval, &0u32, &state]);
            released = true;
        }
        assert!(released, "button key controller");
    }

    fn path_row(rel: &str, source: Option<IgnoreMatch>, lfs: bool) -> SyncPath {
        SyncPath {
            rel: rel.to_string(),
            source,
            lfs,
        }
    }

    fn gitignore(line: u32) -> IgnoreMatch {
        IgnoreMatch {
            ignored: true,
            source: IgnoreMatchSource::Gitignore {
                dir: String::new(),
                line,
            },
        }
    }

    #[test]
    fn defaults_warnings_and_personal_rules() {
        let mut plan = Plan::default();
        plan.untrack
            .push(path_row("keep.txt", Some(gitignore(12)), false));
        plan.untrack.push(path_row(
            "notes.log",
            Some(IgnoreMatch {
                ignored: true,
                source: IgnoreMatchSource::Global,
            }),
            false,
        ));
        plan.untrack.push(path_row(
            "local.tmp",
            Some(IgnoreMatch {
                ignored: true,
                source: IgnoreMatchSource::InfoExclude { line: 3 },
            }),
            false,
        ));
        plan.add.push(path_row("new.txt", None, false));
        plan.add.push(path_row(".env", None, false));
        plan.add.push(path_row(".env.local", None, false));
        plan.add.push(path_row("id_rsa", None, false));
        plan.add.push(path_row("server.pem", None, false));
        plan.add.push(path_row("token.key", None, false));
        plan.add.push(path_row("store.p12", None, false));
        plan.add.push(path_row("target/app.o", None, false));
        plan.add.push(path_row("build", None, false));
        plan.add.push(path_row("pic.bin", None, true));
        let model = from_plan(&plan, Path::new("/no/such/worktree"));
        assert_eq!(model.untrack.title, "Stop tracking · 3");
        assert_eq!(model.add.title, "Start tracking · 10");
        assert!(PUSH_BODY.contains("Files stay on disk"));
        assert_eq!(model.body(), PUSH_BODY);
        let keep = &model.untrack.rows[0];
        assert!(keep.checked);
        assert_eq!(keep.source, ".gitignore:12");
        assert!(!keep.note.contains(REPO_NOTE));
        assert!(!keep.note.contains(MACHINE_NOTE));
        assert!(!keep.note.contains(APP_NOTE));
        assert!(!model.untrack.rows[1].checked);
        assert_eq!(model.untrack.rows[1].source, "global");
        assert!(model.untrack.rows[1].note.contains(MACHINE_NOTE));
        assert!(!model.untrack.rows[2].checked);
        assert_eq!(model.untrack.rows[2].source, "info/exclude:3");
        assert_eq!(
            model.untrack.rows[2].note,
            "Only this repository ignores this"
        );
        assert!(
            !model.untrack.rows[2].note.contains(MACHINE_NOTE),
            "a repository exclude is not the machine rule"
        );
        assert!(model.add.rows.iter().all(|row| !row.checked));
        let mut adds = model.add.clone();
        select_all(&mut adds);
        let chosen = chosen_rels(&adds);
        assert!(chosen.contains(&"new.txt".to_string()));
        assert!(!chosen.iter().any(|rel| rel == ".env"));
        assert!(!chosen.iter().any(|rel| rel == ".env.local"));
        assert!(!chosen.iter().any(|rel| rel == "id_rsa"));
        assert!(!chosen.iter().any(|rel| rel == "server.pem"));
        assert!(!chosen.iter().any(|rel| rel == "token.key"));
        assert!(!chosen.iter().any(|rel| rel == "store.p12"));
        assert!(!chosen.iter().any(|rel| rel == "target/app.o"));
        assert!(chosen.contains(&"build".to_string()), "{chosen:?}");
        assert!(!chosen.iter().any(|rel| rel == "pic.bin"));
        assert!(adds
            .rows
            .iter()
            .any(|row| row.rel == "pic.bin" && row.note.contains(LFS_NOTE)));
        let mut tracked = model.untrack.clone();
        select_all(&mut tracked);
        let tracked_rels = chosen_rels(&tracked);
        assert!(tracked_rels.contains(&"notes.log".to_string()));
    }

    #[test]
    fn cap_keeps_the_hidden_rest_and_shows_a_filter() {
        let mut plan = Plan::default();
        for index in 0..501 {
            plan.untrack.push(path_row(
                &format!("f{index:04}.txt"),
                Some(gitignore(1)),
                false,
            ));
        }
        for index in 0..51 {
            plan.add
                .push(path_row(&format!("n{index:02}.txt"), None, false));
        }
        let model = from_plan(&plan, Path::new("/no/such/worktree"));
        assert_eq!(model.untrack.rows.len(), 500);
        assert_eq!(model.untrack.hidden.len(), 1);
        assert_eq!(more_label(1).as_deref(), Some("and 1 more"));
        assert!(model.untrack.show_filter());
        assert!(model.add.show_filter());
        assert_eq!(chosen_rels(&model.untrack).len(), 501);
        let mut few = Plan::default();
        for index in 0..50 {
            few.add
                .push(path_row(&format!("n{index:02}.txt"), None, false));
        }
        let few = from_plan(&few, Path::new("/no/such/worktree"));
        assert!(!few.add.show_filter());
        assert!(!few.is_empty());
        assert_eq!(
            ReviewModel {
                untrack: section_from(Kind::Untrack, &[], Path::new("/no")),
                add: section_from(Kind::Add, &[], Path::new("/no")),
            }
            .body(),
            EMPTY_BODY
        );
    }

    #[test]
    fn huge_file_warns_and_a_symlink_does_not_follow() {
        let dir = tempfile::tempdir().expect("dir");
        let huge = dir.path().join("blob.bin");
        let file = std::fs::File::create(&huge).expect("blob");
        file.set_len(HUGE_BYTES + 1).expect("len");
        drop(file);
        let mut plan = Plan::default();
        plan.add.push(path_row("blob.bin", None, false));
        let model = from_plan(&plan, dir.path());
        assert!(model.add.rows[0].warn);
        assert!(model.add.rows[0].note.contains("Larger than 10 MB"));
        assert!(!bulk_checks(Kind::Add, &model.add.rows[0]));

        #[cfg(unix)]
        {
            let link = dir.path().join("link.bin");
            std::os::unix::fs::symlink(&huge, &link).expect("link");
            let mut linked = Plan::default();
            linked.add.push(path_row("link.bin", None, false));
            let linked = from_plan(&linked, dir.path());
            assert!(
                !linked.add.rows[0].warn,
                "a symlink is the link, not the file it names"
            );
        }
    }

    #[test]
    fn nested_gitignore_source_uses_its_directory() {
        let source = IgnoreMatchSource::Gitignore {
            dir: "nested".to_string(),
            line: 4,
        };
        assert_eq!(source.label(), "nested/.gitignore:4");
    }

    #[test]
    fn captions_name_the_parent_root_and_collisions() {
        let peers = vec![
            "keep.txt".to_string(),
            "File.txt".to_string(),
            "file.txt".to_string(),
            "docs/readme.txt".to_string(),
            "docs/plan/a.txt".to_string(),
            "notes/plan/a.txt".to_string(),
            "plan/a.txt".to_string(),
            "src/only.rs".to_string(),
        ];
        let counts = collision_counts(&peers);
        assert_eq!(folder_caption("keep.txt", &counts), ROOT_CAPTION);
        assert_eq!(folder_caption("File.txt", &counts), ROOT_CAPTION);
        assert_eq!(folder_caption("file.txt", &counts), ROOT_CAPTION);
        assert_eq!(folder_caption("docs/readme.txt", &counts), "docs");
        assert_eq!(folder_caption("docs/plan/a.txt", &counts), "docs/plan");
        assert_eq!(folder_caption("notes/plan/a.txt", &counts), "notes/plan");
        assert_eq!(folder_caption("plan/a.txt", &counts), "plan");
        assert_eq!(folder_caption("src/only.rs", &counts), "src");
        assert_eq!(
            row_caption(
                "notes.log",
                &collision_counts(&["notes.log".into()]),
                Some(IgnoreScope::Machine),
            ),
            format!("{ROOT_CAPTION} · {MACHINE_NOTE}")
        );
    }

    fn stopped(rel: &str, source: IgnoreMatchSource) -> SyncPath {
        path_row(
            rel,
            Some(IgnoreMatch {
                ignored: true,
                source,
            }),
            false,
        )
    }

    #[test]
    fn hidden_repo_rows_stay_unchecked() {
        let mut plan = Plan::default();
        for index in 0..=ROW_CAP {
            plan.untrack.push(stopped(
                &format!("local-{index}.tmp"),
                IgnoreMatchSource::InfoExclude { line: 1 },
            ));
        }
        let model = from_plan(&plan, Path::new("/no"));
        assert!(chosen_rels(&model.untrack).is_empty());
        let mut section = model.untrack.clone();
        select_all(&mut section);
        assert_eq!(chosen_rels(&section).len(), ROW_CAP + 1);
    }

    #[test]
    fn select_all_checks_every_stop_scope() {
        let mut plan = Plan::default();
        plan.untrack.push(stopped(
            "local.tmp",
            IgnoreMatchSource::InfoExclude { line: 1 },
        ));
        plan.untrack
            .push(stopped("notes.log", IgnoreMatchSource::Global));
        plan.untrack
            .push(stopped("scratch.log", IgnoreMatchSource::App { line: 1 }));
        plan.add.push(path_row(".env", None, false));
        let model = from_plan(&plan, Path::new("/no"));
        assert_eq!(model.untrack.rows[0].note, REPO_NOTE);
        assert_eq!(model.untrack.rows[1].note, MACHINE_NOTE);
        assert_eq!(model.untrack.rows[2].note, APP_NOTE);
        assert!(model.untrack.rows.iter().all(|row| !row.checked));
        assert!(chosen_rels(&model.untrack).is_empty());
        let mut stop = model.untrack.clone();
        select_all(&mut stop);
        let chosen = chosen_rels(&stop);
        assert!(chosen.contains(&"local.tmp".to_string()));
        assert!(chosen.contains(&"notes.log".to_string()));
        assert!(chosen.contains(&"scratch.log".to_string()));
        let mut adds = model.add.clone();
        select_all(&mut adds);
        assert!(!chosen_rels(&adds).iter().any(|rel| rel == ".env"));
    }

    #[test]
    fn same_basename_captions_stay_distinct() {
        let mut plan = Plan::default();
        plan.untrack.push(stopped(
            "File.txt",
            IgnoreMatchSource::Gitignore {
                dir: String::new(),
                line: 1,
            },
        ));
        plan.untrack
            .push(stopped("file.txt", IgnoreMatchSource::Global));
        let model = from_plan(&plan, Path::new("/no"));
        let counts = collision_counts(&peer_rels(&model));
        let shared = row_caption("File.txt", &counts, model.untrack.rows[0].scope);
        let machine = row_caption("file.txt", &counts, model.untrack.rows[1].scope);
        assert_ne!(shared, machine);
        assert!(machine.contains(MACHINE_NOTE));
        assert!(!shared.contains(MACHINE_NOTE));
        assert!(!shared.contains("excludes"));
        assert!(!machine.contains("excludes"));
    }

    #[test]
    fn checking_a_local_row_keeps_push_body() {
        let mut plan = Plan::default();
        plan.untrack.push(stopped(
            "local.tmp",
            IgnoreMatchSource::InfoExclude { line: 2 },
        ));
        let model = from_plan(&plan, Path::new("/no"));
        assert_eq!(model.body(), PUSH_BODY);
        assert_eq!(model.untrack.rows[0].note, REPO_NOTE);
        let mut row = model.untrack.rows[0].clone();
        row.checked = true;
        assert_eq!(row.note, REPO_NOTE);
        assert_eq!(model.body(), PUSH_BODY);
    }

    fn present_review(review: &ReviewDialog, width: i32, height: i32) -> adw::Window {
        let win = adw::Window::new();
        win.set_default_size(width, height);
        win.present();
        review.dialog.present(Some(&win));
        win
    }

    fn load_theme() {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(crate::theme::THEME_CSS);
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
    }

    fn find_named(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
        if root.widget_name().as_str() == name {
            return Some(root.clone());
        }
        let mut child = root.first_child();
        while let Some(widget) = child {
            if let Some(found) = find_named(&widget, name) {
                return Some(found);
            }
            child = widget.next_sibling();
        }
        None
    }

    fn find_all(root: &gtk::Widget, name: &str, out: &mut Vec<gtk::Widget>) {
        if root.widget_name().as_str() == name {
            out.push(root.clone());
        }
        let mut child = root.first_child();
        while let Some(widget) = child {
            find_all(&widget, name, out);
            child = widget.next_sibling();
        }
    }

    fn sample_plan() -> Plan {
        let mut plan = Plan::default();
        plan.untrack
            .push(path_row("keep.txt", Some(gitignore(1)), false));
        plan.untrack
            .push(path_row("docs/plan/a.txt", Some(gitignore(2)), false));
        plan.untrack
            .push(path_row("notes/plan/a.txt", Some(gitignore(3)), false));
        plan.untrack.push(path_row(
            "src/lib.rs",
            Some(IgnoreMatch {
                ignored: true,
                source: IgnoreMatchSource::Global,
            }),
            false,
        ));
        plan.add.push(path_row("new.txt", None, false));
        plan.add.push(path_row(".env", None, false));
        plan.add.push(path_row(
            "assets/very-long-file-name-that-will-not-fit-in-the-row.bin",
            None,
            true,
        ));
        plan
    }

    #[gtk::test]
    fn review_layout_rows_root_and_empty() {
        use gtk::prelude::{BoxExt, ButtonExt, CheckButtonExt, OrientableExt, WidgetExt};

        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        load_theme();
        let model = from_plan(&sample_plan(), Path::new("/no/such/worktree"));
        let review = build_dialog(&model);
        assert!(!review.dialog.follows_content_size());
        assert_eq!(review.body.text().as_str(), PUSH_BODY);
        let win = present_review(&review, 960, 760);
        let list_page = |name: &str| {
            find_named(review.dialog.upcast_ref(), name)
                .and_then(|widget| widget.downcast::<gtk::ScrolledWindow>().ok())
                .map(|scroll| scroll.vadjustment().page_size().round() as i32)
        };
        crate::test_support::pump_until_for(
            || {
                format!(
                    "wide {}x{} body {} pages {:?}/{:?}",
                    review.dialog.content_width(),
                    review.dialog.content_height(),
                    review.body.width(),
                    list_page("tracking-stop-scroll"),
                    list_page("tracking-start-scroll")
                )
            },
            10_000,
            || {
                review.dialog.content_width() == DIALOG_W
                    && review.dialog.content_height() == DIALOG_H
                    && review.body.width() >= 540
                    && list_page("tracking-stop-scroll") == Some(BOX_MAX_H)
                    && list_page("tracking-start-scroll") == Some(BOX_MAX_H)
            },
        );
        assert_eq!(review.dialog.content_width(), DIALOG_W);
        assert_eq!(review.dialog.content_height(), DIALOG_H);
        assert!(
            (review.body.width() - (DIALOG_W - 32)).abs() <= 4,
            "description width {}",
            review.body.width()
        );
        let columns = find_named(review.dialog.upcast_ref(), "tracking-columns")
            .expect("columns")
            .downcast::<gtk::Box>()
            .expect("columns box");
        assert_eq!(columns.orientation(), gtk::Orientation::Horizontal);
        assert_eq!(columns.spacing(), BOX_GAP);
        let stop = find_named(review.dialog.upcast_ref(), "tracking-stop-scroll")
            .expect("stop")
            .downcast::<gtk::ScrolledWindow>()
            .expect("stop scroll");
        let start = find_named(review.dialog.upcast_ref(), "tracking-start-scroll")
            .expect("start")
            .downcast::<gtk::ScrolledWindow>()
            .expect("start scroll");
        let stop_b = stop.compute_bounds(&columns).expect("stop bounds");
        let start_b = start.compute_bounds(&columns).expect("start bounds");
        assert!((stop_b.width().round() as i32 - BOX_W).abs() <= 1);
        assert!((start_b.width().round() as i32 - BOX_W).abs() <= 1);
        let gap = (start_b.x() - (stop_b.x() + stop_b.width())).round() as i32;
        assert_eq!(gap, BOX_GAP, "side gap {gap}");
        assert!((stop_b.y() - start_b.y()).abs() <= 1.0);
        assert_eq!(stop.min_content_height(), BOX_MAX_H);
        assert_eq!(stop.max_content_height(), BOX_MAX_H);
        assert_eq!(start.min_content_height(), BOX_MAX_H);
        assert_eq!(start.max_content_height(), BOX_MAX_H);
        assert_eq!(BOX_MAX_H % ROW_H, 0);
        let stop_page = stop.vadjustment().page_size().round() as i32;
        let start_page = start.vadjustment().page_size().round() as i32;
        assert_eq!(stop_page, BOX_MAX_H, "stop page {stop_page}");
        assert_eq!(start_page, BOX_MAX_H, "start page {start_page}");
        assert!(find_named(review.dialog.upcast_ref(), "tracking-content-scroll").is_none());
        assert!(!stop.is_overlay_scrolling());
        assert!(!start.is_overlay_scrolling());
        let stop_title = find_named(review.dialog.upcast_ref(), "tracking-stop-title")
            .expect("stop title")
            .downcast::<gtk::Label>()
            .expect("stop label");
        let start_title = find_named(review.dialog.upcast_ref(), "tracking-start-title")
            .expect("start title")
            .downcast::<gtk::Label>()
            .expect("start label");
        assert_eq!(stop_title.label().as_str(), model.untrack.title.as_str());
        assert_eq!(start_title.label().as_str(), model.add.title.as_str());
        assert!(stop_title.label().starts_with("Stop tracking · "));
        assert!(start_title.label().starts_with("Start tracking · "));
        let stop_select = find_named(review.dialog.upcast_ref(), "tracking-stop-select")
            .expect("stop select")
            .downcast::<gtk::Button>()
            .expect("button");
        assert!(stop_select.is_sensitive());
        assert!(review.add_select_all.is_sensitive());
        assert!(review.apply_btn.has_css_class("suggested-action"));
        assert_eq!(review.cancel.label().as_deref(), Some("Cancel"));
        assert!(!review.body.is_selectable());
        assert!(!review.body.is_focusable());
        assert!(review.body.selection_bounds().is_none());
        assert!(!review.body.is_focus());
        crate::test_support::pump_until_for(
            || "apply focus".to_string(),
            5_000,
            || review.apply_btn.is_focus(),
        );
        assert!(review.apply_btn.is_focus());
        assert!(review
            .dialog
            .default_widget()
            .is_some_and(|widget| widget == review.apply_btn.clone().upcast::<gtk::Widget>()));
        let presses = std::rc::Rc::new(std::cell::Cell::new(0u32));
        let count = std::rc::Rc::clone(&presses);
        review
            .apply_btn
            .connect_clicked(move |_| count.set(count.get().saturating_add(1)));
        // Enter starts the button press. GTK emits clicked when that key
        // is released, while Apply can run.
        release_return(&review.apply_btn);
        assert_eq!(presses.get(), 1, "Enter applies");
        for (_, check) in &review.rows {
            check.set_active(false);
        }
        assert!(!review.apply_btn.is_sensitive());
        assert!(review.dialog.default_widget().is_none());
        assert!(!review.apply_btn.is_focus());
        if review.cancel.is_focus() {
            release_return(&review.cancel);
        } else if let Some(root) = review.dialog.root() {
            root.emit_by_name::<()>("activate-default", &[]);
        }
        let _ = review.dialog.activate_action("default.activate", None);
        crate::test_support::pump_for(400);
        assert_eq!(presses.get(), 1, "Enter skips an unavailable Apply");
        let mut rows = Vec::new();
        find_all(review.dialog.upcast_ref(), "tracking-row", &mut rows);
        assert_eq!(rows.len(), model.untrack.rows.len() + model.add.rows.len());
        for row in &rows {
            let (_, nat_h, _, _) = row.measure(gtk::Orientation::Vertical, row.width().max(1));
            let line = row.first_child().expect("line");
            let caption = line.next_sibling().expect("caption");
            let (_, line_nat, _, _) = line.measure(gtk::Orientation::Vertical, -1);
            let (_, cap_nat, _, _) = caption.measure(gtk::Orientation::Vertical, -1);
            assert!(
                line.height() + 1 >= line_nat && caption.height() + 1 >= cap_nat,
                "clipped line {}/{} caption {}/{} row {} nat {nat_h}",
                line.height(),
                line_nat,
                caption.height(),
                cap_nat,
                row.height()
            );
            let parent = row.parent().expect("list");
            let bounds = row.compute_bounds(&parent).expect("row bounds");
            assert_eq!(
                bounds.height().round() as i32,
                ROW_H,
                "row pitch {} content {}",
                bounds.height(),
                row.height()
            );
        }
        let caption_of = |rel: &str| -> String {
            let check = review
                .rows
                .iter()
                .find(|(path, _)| path == rel)
                .map(|(_, check)| check.clone())
                .unwrap_or_else(|| panic!("{rel}"));
            let wrap = check
                .parent()
                .and_then(|line| line.parent())
                .unwrap_or_else(|| panic!("{rel} row"));
            assert_eq!(wrap.tooltip_text().as_deref(), Some(rel));
            let mut captions = Vec::new();
            find_all(&wrap, "tracking-caption", &mut captions);
            captions[0]
                .clone()
                .downcast::<gtk::Label>()
                .expect("caption")
                .label()
                .to_string()
        };
        assert_eq!(caption_of("keep.txt"), ROOT_CAPTION);
        assert_eq!(caption_of("new.txt"), ROOT_CAPTION);
        assert_eq!(caption_of("docs/plan/a.txt"), "docs/plan");
        assert_eq!(caption_of("notes/plan/a.txt"), "notes/plan");
        assert_eq!(caption_of("src/lib.rs"), format!("src · {MACHINE_NOTE}"));
        let env = review
            .rows
            .iter()
            .find(|(path, _)| path == ".env")
            .map(|(_, check)| check.clone())
            .expect(".env");
        let env_row = env
            .parent()
            .and_then(|line| line.parent())
            .expect("env row");
        assert!(find_named(&env_row, "tracking-warn").is_some());
        let lfs = review
            .rows
            .iter()
            .find(|(path, _)| path.ends_with(".bin"))
            .map(|(_, check)| check.clone())
            .expect("lfs");
        let lfs_row = lfs
            .parent()
            .and_then(|line| line.parent())
            .expect("lfs row");
        let lfs_icon = find_named(&lfs_row, "tracking-lfs").expect("lfs icon");
        assert_eq!(
            lfs_icon
                .downcast::<gtk::Image>()
                .expect("image")
                .pixel_size(),
            ICON_PX
        );
        let mime = find_named(&lfs_row, "tracking-mime")
            .expect("mime")
            .downcast::<gtk::Image>()
            .expect("mime image");
        assert_eq!(mime.pixel_size(), ICON_PX);
        let name = find_named(&lfs_row, "tracking-name")
            .expect("name")
            .downcast::<gtk::Label>()
            .expect("name label");
        assert_eq!(name.ellipsize(), gtk::pango::EllipsizeMode::End);
        let (_, name_nat, _, _) = name.measure(gtk::Orientation::Horizontal, -1);
        assert!(
            name.width() + 1 < name_nat,
            "long name did not ellipsize: alloc {} natural {name_nat}",
            name.width()
        );
        let caption = find_named(&lfs_row, "tracking-caption")
            .expect("caption")
            .downcast::<gtk::Label>()
            .expect("caption label");
        assert_eq!(caption.ellipsize(), gtk::pango::EllipsizeMode::Middle);
        drop(win);
        review.dialog.close();
        crate::test_support::drain_pending();

        let empty = build_dialog(&from_plan(&Plan::default(), Path::new("/no")));
        let empty_win = present_review(&empty, 960, 760);
        crate::test_support::pump_until_for(
            || {
                let columns = find_named(empty.dialog.upcast_ref(), "tracking-columns");
                let gap = columns.as_ref().and_then(|columns| {
                    let stop = find_named(empty.dialog.upcast_ref(), "tracking-stop-scroll")?;
                    let start = find_named(empty.dialog.upcast_ref(), "tracking-start-scroll")?;
                    let stop_b = stop.compute_bounds(columns)?;
                    let start_b = start.compute_bounds(columns)?;
                    Some((start_b.x() - (stop_b.x() + stop_b.width())).round() as i32)
                });
                format!(
                    "empty {}x{} gap {gap:?}",
                    empty.dialog.content_width(),
                    empty.dialog.content_height()
                )
            },
            10_000,
            || {
                if empty.dialog.content_width() != DIALOG_W
                    || empty.dialog.content_height() != DIALOG_H
                {
                    return false;
                }
                let Some(columns) = find_named(empty.dialog.upcast_ref(), "tracking-columns")
                else {
                    return false;
                };
                let Some(stop) = find_named(empty.dialog.upcast_ref(), "tracking-stop-scroll")
                else {
                    return false;
                };
                let Some(start) = find_named(empty.dialog.upcast_ref(), "tracking-start-scroll")
                else {
                    return false;
                };
                let Some(stop_b) = stop.compute_bounds(&columns) else {
                    return false;
                };
                let Some(start_b) = start.compute_bounds(&columns) else {
                    return false;
                };
                let gap = (start_b.x() - (stop_b.x() + stop_b.width())).round() as i32;
                (stop_b.width().round() as i32 - BOX_W).abs() <= 1
                    && (start_b.width().round() as i32 - BOX_W).abs() <= 1
                    && gap == BOX_GAP
                    && (stop_b.y() - start_b.y()).abs() <= 1.0
            },
        );
        assert_eq!(empty.dialog.content_width(), DIALOG_W);
        assert_eq!(empty.dialog.content_height(), DIALOG_H);
        let columns = find_named(empty.dialog.upcast_ref(), "tracking-columns")
            .expect("columns")
            .downcast::<gtk::Box>()
            .expect("box");
        assert_eq!(columns.orientation(), gtk::Orientation::Horizontal);
        let stop = find_named(empty.dialog.upcast_ref(), "tracking-stop-scroll").expect("stop");
        let start = find_named(empty.dialog.upcast_ref(), "tracking-start-scroll").expect("start");
        let stop_b = stop.compute_bounds(&columns).expect("stop");
        let start_b = start.compute_bounds(&columns).expect("start");
        assert!((stop_b.y() - start_b.y()).abs() <= 1.0);
        let gap = (start_b.x() - (stop_b.x() + stop_b.width())).round() as i32;
        assert_eq!(gap, BOX_GAP, "empty side gap {gap}");
        let stop_empty = find_named(empty.dialog.upcast_ref(), "tracking-stop-empty")
            .expect("stop empty")
            .downcast::<gtk::Label>()
            .expect("label");
        let start_empty = find_named(empty.dialog.upcast_ref(), "tracking-start-empty")
            .expect("start empty")
            .downcast::<gtk::Label>()
            .expect("label");
        assert_eq!(stop_empty.label().as_str(), EMPTY_STOP);
        assert_eq!(start_empty.label().as_str(), EMPTY_START);
        let empty_host = stop_empty.parent().expect("empty host");
        let (empty_min, empty_nat, _, _) = empty_host.measure(gtk::Orientation::Horizontal, -1);
        assert!(
            empty_min <= BOX_W && empty_nat <= BOX_W,
            "empty box measures {empty_min}/{empty_nat}, border included"
        );
        assert!(stop_empty.has_css_class("dim-label"));
        assert_eq!(stop_empty.halign(), gtk::Align::Center);
        let stop_select = find_named(empty.dialog.upcast_ref(), "tracking-stop-select")
            .expect("select")
            .downcast::<gtk::Button>()
            .expect("button");
        assert!(!stop_select.is_sensitive());
        assert!(!empty.add_select_all.is_sensitive());
        assert!(!empty.apply_btn.is_sensitive());
        assert!(empty.dialog.default_widget().is_none());
        assert!(!empty.body.is_selectable());
        assert!(empty.body.selection_bounds().is_none());
        assert!(!empty.body.is_focus());
        assert!(!empty.apply_btn.is_focus());
        let empty_presses = std::rc::Rc::new(std::cell::Cell::new(0u32));
        let empty_count = std::rc::Rc::clone(&empty_presses);
        empty
            .apply_btn
            .connect_clicked(move |_| empty_count.set(empty_count.get().saturating_add(1)));
        let _ = empty.dialog.activate_action("default.activate", None);
        if empty.cancel.is_focus() {
            release_return(&empty.cancel);
        }
        crate::test_support::pump_for(400);
        assert_eq!(empty_presses.get(), 0, "Enter does not apply");
        assert_eq!(empty.body.text().as_str(), EMPTY_BODY);
        drop(empty_win);
        empty.dialog.close();
    }

    #[gtk::test]
    fn review_buttons_sit_on_the_bottom_padding() {
        use gtk::prelude::WidgetExt;

        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        load_theme();
        let filled = build_dialog(&from_plan(&sample_plan(), Path::new("/no/such/worktree")));
        let empty = build_dialog(&from_plan(&Plan::default(), Path::new("/no")));
        let filled_win = present_review(&filled, 960, 760);
        let empty_win = present_review(&empty, 960, 760);
        assert_lists_above_buttons(&filled);
        assert_lists_above_buttons(&empty);
        assert!(filled.apply_btn.has_css_class("suggested-action"));
        assert!(filled
            .dialog
            .default_widget()
            .is_some_and(|widget| widget == filled.apply_btn.clone().upcast::<gtk::Widget>()));
        assert!(!filled.body.is_selectable());
        assert!(filled.body.selection_bounds().is_none());
        assert_eq!(filled.body.ellipsize(), gtk::pango::EllipsizeMode::None);
        assert!(!empty.body.is_selectable());
        assert!(empty.body.selection_bounds().is_none());
        drop(filled_win);
        drop(empty_win);
        filled.dialog.close();
        empty.dialog.close();
    }

    fn assert_lists_above_buttons(review: &ReviewDialog) {
        use gtk::prelude::WidgetExt;

        let buttons = review.cancel.parent().expect("button row");
        let content = buttons.parent().expect("content");
        crate::test_support::pump_until_for(
            || {
                let gap = list_gap(review, &content);
                format!(
                    "{}x{} content {} gap {gap:?} stop {:?}",
                    review.dialog.content_width(),
                    review.dialog.content_height(),
                    content.height(),
                    scroll_height(review, "tracking-stop-scroll")
                )
            },
            10_000,
            || lists_are_seated(review, &content),
        );
        assert!(lists_are_seated(review, &content));
        assert_eq!(review.dialog.content_width(), DIALOG_W);
        assert_eq!(review.dialog.content_height(), DIALOG_H);
        assert_eq!(content.margin_bottom(), 16);
        let buttons_b = buttons.compute_bounds(&content).expect("buttons");
        let button_bottom = (buttons_b.y() + buttons_b.height()).round() as i32;
        assert_eq!(
            button_bottom,
            content.height(),
            "buttons sit above the bottom padding"
        );
        for name in ["tracking-stop-scroll", "tracking-start-scroll"] {
            let scroll = find_named(review.dialog.upcast_ref(), name)
                .expect(name)
                .downcast::<gtk::ScrolledWindow>()
                .expect("scroll");
            assert_eq!(scroll.min_content_height(), BOX_MAX_H);
            assert_eq!(scroll.max_content_height(), BOX_MAX_H);
            assert_eq!(scroll.height(), BOX_MAX_H, "{name} grew");
            let bounds = scroll.compute_bounds(&content).expect(name);
            let gap = (buttons_b.y() - (bounds.y() + bounds.height())).round() as i32;
            assert_eq!(gap, 12, "{name} ends {gap}px above the buttons");
        }
        let columns = find_named(review.dialog.upcast_ref(), "tracking-columns").expect("columns");
        let columns_b = columns.compute_bounds(&content).expect("columns");
        let columns_gap = (buttons_b.y() - (columns_b.y() + columns_b.height())).round() as i32;
        assert_eq!(
            columns_gap, 12,
            "columns end {columns_gap}px above the buttons"
        );
    }

    fn scroll_height(review: &ReviewDialog, name: &str) -> Option<i32> {
        use gtk::prelude::WidgetExt;

        find_named(review.dialog.upcast_ref(), name).map(|scroll| scroll.height())
    }

    fn list_gap(review: &ReviewDialog, content: &gtk::Widget) -> Option<i32> {
        use gtk::prelude::WidgetExt;

        let buttons = review.cancel.parent()?;
        let scroll = find_named(review.dialog.upcast_ref(), "tracking-stop-scroll")?;
        let buttons_b = buttons.compute_bounds(content)?;
        let scroll_b = scroll.compute_bounds(content)?;
        Some((buttons_b.y() - (scroll_b.y() + scroll_b.height())).round() as i32)
    }

    fn lists_are_seated(review: &ReviewDialog, content: &gtk::Widget) -> bool {
        use gtk::prelude::WidgetExt;

        if review.dialog.content_width() != DIALOG_W || review.dialog.content_height() != DIALOG_H {
            return false;
        }
        let Some(buttons) = review.cancel.parent() else {
            return false;
        };
        let Some(buttons_b) = buttons.compute_bounds(content) else {
            return false;
        };
        let button_bottom = (buttons_b.y() + buttons_b.height()).round() as i32;
        if content.height() < 200 || button_bottom != content.height() {
            return false;
        }
        for name in ["tracking-stop-scroll", "tracking-start-scroll"] {
            let Some(scroll) = find_named(review.dialog.upcast_ref(), name) else {
                return false;
            };
            if scroll.height() != BOX_MAX_H {
                return false;
            }
            let Some(bounds) = scroll.compute_bounds(content) else {
                return false;
            };
            let gap = (buttons_b.y() - (bounds.y() + bounds.height())).round() as i32;
            if gap != 12 {
                return false;
            }
        }
        true
    }

    #[gtk::test]
    fn closed_reviews_are_freed() {
        const CLOSED_REVIEWS: usize = 6;

        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let win = adw::Window::new();
        win.set_default_size(960, 760);
        let host = crate::test_support::TestWindow::adopt(win.clone().upcast());
        win.present();
        crate::test_support::pump_until_for(
            || format!("host {}x{}", win.width(), win.height()),
            30_000,
            || win.width() == 960 && win.height() == 760,
        );
        let model = from_plan(&sample_plan(), Path::new("/no/such/worktree"));
        struct Closed {
            dialog: gtk::glib::WeakRef<adw::Dialog>,
            page: gtk::glib::WeakRef<gtk::Box>,
            stop: gtk::glib::WeakRef<gtk::ScrolledWindow>,
            start: gtk::glib::WeakRef<gtk::ScrolledWindow>,
            check: gtk::glib::WeakRef<gtk::CheckButton>,
        }
        let scroll = |root: &gtk::Widget, name: &str| {
            find_named(root, name)
                .unwrap_or_else(|| panic!("{name} missing"))
                .downcast::<gtk::ScrolledWindow>()
                .unwrap_or_else(|_| panic!("{name} is not a scroll"))
                .downgrade()
        };
        let mut closed = Vec::with_capacity(CLOSED_REVIEWS);
        for _ in 0..CLOSED_REVIEWS {
            let review = build_dialog(&model);
            review.dialog.present(Some(&win));
            crate::test_support::pump_until_for(
                || format!("content {}", review.dialog.content_width()),
                30_000,
                || review.dialog.content_width() == DIALOG_W && review.dialog.is_mapped(),
            );
            let root = review.dialog.upcast_ref::<gtk::Widget>();
            let parts = Closed {
                dialog: review.dialog.downgrade(),
                page: find_named(root, "tracking-page")
                    .expect("page")
                    .downcast::<gtk::Box>()
                    .expect("page box")
                    .downgrade(),
                stop: scroll(root, "tracking-stop-scroll"),
                start: scroll(root, "tracking-start-scroll"),
                check: review.rows.first().expect("review row").1.downgrade(),
            };
            let closing = parts.dialog.clone();
            review.dialog.close();
            drop(review);
            crate::test_support::pump_until_for(
                || "closed review dialog unmapped".to_string(),
                30_000,
                || !closing.upgrade().is_some_and(|d| d.is_mapped()),
            );
            closed.push(parts);
        }
        let lingering = |parts: &Closed| {
            parts.dialog.upgrade().is_some()
                || parts.page.upgrade().is_some()
                || parts.stop.upgrade().is_some()
                || parts.start.upgrade().is_some()
                || parts.check.upgrade().is_some()
        };
        crate::test_support::pump_until_for(
            || {
                let alive = closed.iter().filter(|parts| lingering(parts)).count();
                format!("{alive} closed reviews still alive")
            },
            30_000,
            || closed.iter().all(|parts| !lingering(parts)),
        );
        for parts in &closed {
            assert!(
                parts.dialog.upgrade().is_none(),
                "a closed review was not freed"
            );
            assert!(
                parts.page.upgrade().is_none(),
                "a closed review page was not freed"
            );
            assert!(
                parts.stop.upgrade().is_none(),
                "a closed review list was not freed"
            );
            assert!(
                parts.start.upgrade().is_none(),
                "a closed review list was not freed"
            );
            assert!(
                parts.check.upgrade().is_none(),
                "a closed review check was not freed"
            );
        }
        drop(win);
        drop(host);
        crate::test_support::drain_pending();
    }

    #[gtk::test]
    fn filter_hides_the_whole_row() {
        use gtk::prelude::{EditableExt, WidgetExt};

        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let mut plan = Plan::default();
        for index in 0..51 {
            plan.add
                .push(path_row(&format!("n{index:02}.txt"), None, false));
        }
        let review = build_dialog(&from_plan(&plan, Path::new("/no")));
        let win = present_review(&review, 960, 760);
        let filter = find_named(review.dialog.upcast_ref(), "tracking-start-filter")
            .expect("filter")
            .downcast::<gtk::SearchEntry>()
            .expect("entry");
        assert!(filter.is_visible());
        filter.set_text("n00");
        let review_rows = &review.rows;
        let row_visible = |rel: &str| {
            review_rows
                .iter()
                .find(|(path, _)| path == rel)
                .and_then(|(_, check)| check.parent())
                .and_then(|line| line.parent())
                .is_some_and(|row| row.is_visible())
        };
        crate::test_support::pump_until_for(
            || "filter rows".to_string(),
            10_000,
            || row_visible("n00.txt") && !row_visible("n01.txt"),
        );
        assert!(row_visible("n00.txt"));
        assert!(!row_visible("n01.txt"));
        drop(win);
        review.dialog.close();
    }
}
