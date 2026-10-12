//! Review of a tracking-sync plan. Nothing here writes the index.
//!
//! Stop tracking starts checked. Start tracking starts unchecked.
//! Select all skips a secret, a key, a certificate, a file over 10 MB,
//! a build path, and an LFS add. A personal ignore rule starts unchecked.
//! Each list shows at most 500 rows. The rest still follow that section.
//! The two lists sit side by side. A window that cannot hold that width
//! stacks them, Stop tracking first. The host window's size sets that
//! width before the sheet is laid out, including when the window shrinks.
//! Each list's height is a whole number of rows, and at least three.
//! A shorter window scrolls the page. The dialog stays inside the
//! window, and the header and buttons stay on screen. Closing the
//! dialog disconnects the host window's size handlers. The dialog, the
//! page, and the lists are held weakly, and each check holds its section
//! weakly, so a closed review is freed.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;

use super::tracking_sync::{Plan, SyncPath};

pub(crate) const ROW_CAP: usize = 500;
pub(crate) const FILTER_AT: usize = 50;
pub(crate) const HUGE_BYTES: u64 = 10 * 1024 * 1024;
pub(crate) const WHOLE_REPO: &str = "These rules cover the whole repository";
pub(crate) const PUSH_BODY: &str = "Files stay on disk. After you commit and push, a file you stopped tracking disappears for everyone else on their next pull.";
pub(crate) const EMPTY_BODY: &str = "Tracking already matches the ignore rules.";
pub(crate) const MACHINE_NOTE: &str = "Only your machine ignores this";
pub(crate) const LFS_NOTE: &str = "LFS file: add with git lfs";
pub(crate) const EMPTY_STOP: &str = "Nothing to stop tracking";
pub(crate) const EMPTY_START: &str = "Nothing to start tracking";
const ROOT_CAPTION: &str = "Repository root";

/// Dialog content. 16 + 275 + 12 + 275 + 16.
const DIALOG_W: i32 = 594;
const DIALOG_H: i32 = 428;
const WINDOW_PAD: i32 = 48;
const DIALOG_MIN_W: i32 = 307;
const BOX_W: i32 = 275;
const BOX_GAP: i32 = 12;
const BOX_MIN_H: i32 = 96;
/// Measured row pitch under this GTK theme. The spec's 3px padding, 17px
/// name line, and 13px caption land at 39px: the content box is 33px and
/// the padding makes the rest. Rows stay at this pitch so nothing clips.
const ROW_H: i32 = 39;
/// Short windows stay on three rows (117px), above the 96px spec floor.
/// The page scrolls instead of clipping a row down to one line.
const LIST_MIN_ROWS: i32 = 3;
const BOX_ROWS: i32 = 6;
const BOX_MAX_H: i32 = ROW_H * BOX_ROWS;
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
    pub(crate) machine: bool,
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

fn row_caption(rel: &str, counts: &HashMap<(String, String), usize>, machine: bool) -> String {
    let mut text = folder_caption(rel, counts);
    if machine {
        text.push_str(" · ");
        text.push_str(MACHINE_NOTE);
    }
    text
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
    let machine = kind == Kind::Untrack
        && path
            .source
            .as_ref()
            .is_some_and(|hit| hit.source.this_machine_only());
    let (warn, warn_note) = if kind == Kind::Add {
        add_warning(&path.rel, workdir)
    } else {
        (false, String::new())
    };
    let note = join_notes(warn_note, kind == Kind::Add && path.lfs, machine);
    let mut row = ReviewRow {
        rel: path.rel.clone(),
        source,
        note,
        warn,
        lfs: path.lfs,
        machine,
        checked: false,
    };
    row.checked = default_checks(kind, &row);
    row
}

fn join_notes(warn_note: String, lfs: bool, machine: bool) -> String {
    let mut note = warn_note;
    if lfs {
        push_note(&mut note, LFS_NOTE);
    }
    if machine {
        push_note(&mut note, MACHINE_NOTE);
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
    kind == Kind::Untrack && !row.machine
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
        .selectable(true)
        .build();
    body.set_widget_name("tracking-body");
    let counts = collision_counts(&peer_rels(model));
    let untrack = build_section(&model.untrack, &counts);
    let add = build_section(&model.add, &counts);
    // Start stacked. Side-by-side columns cannot shrink below the wide
    // width, so a narrow host would warn before the first allocate.
    let columns = gtk::Box::new(gtk::Orientation::Vertical, BOX_GAP);
    columns.set_widget_name("tracking-columns");
    columns.set_halign(gtk::Align::Start);
    columns.set_hexpand(true);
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
    page.append(&body);
    page.append(&columns);
    // The lists keep their row height. This scroll takes the leftover space
    // so a short window keeps the header and the buttons on screen.
    let content_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .overlay_scrolling(false)
        .hexpand(true)
        .vexpand(true)
        .build();
    content_scroll.set_widget_name("tracking-content-scroll");
    content_scroll.set_child(Some(&page));
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_start(16);
    content.set_margin_end(16);
    content.set_margin_top(12);
    content.set_margin_bottom(16);
    content.append(&content_scroll);
    content.append(&buttons);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&content));
    let dialog = adw::Dialog::builder()
        .title("Sync tracking")
        .content_width(DIALOG_MIN_W)
        .content_height(DIALOG_MIN_W)
        .follows_content_size(false)
        .child(&view)
        .build();
    dialog.set_default_widget(Some(&cancel));
    bind_dialog_size(
        &dialog,
        &columns,
        &content_scroll,
        &page,
        &untrack.scroll,
        &add.scroll,
    );
    let untrack_live = untrack.live;
    let add_live = add.live;
    refresh_apply(&apply_btn, &untrack_live, &add_live);
    wire_apply_refresh(&apply_btn, &untrack_live, &add_live);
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

fn bind_dialog_size(
    dialog: &adw::Dialog,
    columns: &gtk::Box,
    content_scroll: &gtk::ScrolledWindow,
    page: &gtk::Box,
    stop: &gtk::ScrolledWindow,
    start: &gtk::ScrolledWindow,
) {
    let last = Rc::new(Cell::new((0, 0)));
    let snap_lock = Rc::new(Cell::new(false));
    let snap_queued = Rc::new(Cell::new(false));
    let host_hooks = Rc::new(RefCell::new(HostHooks::default()));
    // The idle runs from the content scroll and from both list
    // adjustments. A strong page or list there would keep that widget
    // alive after the review closes.
    let columns_weak = columns.downgrade();
    let content_weak = content_scroll.downgrade();
    let page_weak = page.downgrade();
    let stop_weak = stop.downgrade();
    let start_weak = start.downgrade();
    // Row caps are applied after this allocation, from an idle. Setting
    // them inside the size notify is too early: the viewport height is
    // still zero, and the list stays on its minimum.
    let queue_snap: Rc<dyn Fn()> = {
        let queued = Rc::clone(&snap_queued);
        let viewport = content_weak.clone();
        let page = page_weak.clone();
        let columns = columns_weak.clone();
        let stop = stop_weak.clone();
        let start = start_weak.clone();
        let lock = Rc::clone(&snap_lock);
        Rc::new(move || {
            if queued.replace(true) {
                return;
            }
            let queued = Rc::clone(&queued);
            let viewport = viewport.clone();
            let page = page.clone();
            let columns = columns.clone();
            let stop = stop.clone();
            let start = start.clone();
            let lock = Rc::clone(&lock);
            gtk::glib::idle_add_local_once(move || {
                queued.set(false);
                let Some(viewport) = viewport.upgrade() else {
                    return;
                };
                let Some(page) = page.upgrade() else {
                    return;
                };
                let Some(columns) = columns.upgrade() else {
                    return;
                };
                let Some(stop) = stop.upgrade() else {
                    return;
                };
                let Some(start) = start.upgrade() else {
                    return;
                };
                #[cfg(test)]
                note_list_snap();
                snap_list_heights(&viewport, &page, &columns, &stop, &start, &lock);
            });
        })
    };
    // A strong dialog in these callbacks would keep a closed review alive:
    // the sheet owns the scroll, and the scroll's notifies would own the sheet.
    let dialog_apply = dialog.downgrade();
    let columns_apply = columns.clone();
    let last_apply = Rc::clone(&last);
    let queue_for_apply = Rc::clone(&queue_snap);
    let apply: Rc<dyn Fn(i32, i32)> = Rc::new(move |width, height| {
        let Some(dialog_apply) = dialog_apply.upgrade() else {
            return;
        };
        #[cfg(test)]
        note_size_update();
        refresh_dialog_chrome(&dialog_apply, &columns_apply, &last_apply, width, height);
        queue_for_apply();
    });
    // Width and height are notified before the host lays out its children.
    // The sheet must already be stacked and capped by then.
    let apply_scroll = Rc::clone(&apply);
    let dialog_scroll = dialog.downgrade();
    content_scroll.connect_notify_local(Some("width"), move |_, _| {
        let Some(dialog_scroll) = dialog_scroll.upgrade() else {
            return;
        };
        let (width, height) = host_span(&dialog_scroll);
        apply_scroll(width, height);
    });
    let apply_scroll = Rc::clone(&apply);
    let dialog_scroll = dialog.downgrade();
    content_scroll.connect_notify_local(Some("height"), move |_, _| {
        let Some(dialog_scroll) = dialog_scroll.upgrade() else {
            return;
        };
        let (width, height) = host_span(&dialog_scroll);
        apply_scroll(width, height);
    });
    let queue_page = Rc::clone(&queue_snap);
    content_scroll
        .vadjustment()
        .connect_notify_local(Some("page-size"), move |_, _| {
            queue_page();
        });
    let queue_page = Rc::clone(&queue_snap);
    stop.vadjustment()
        .connect_notify_local(Some("page-size"), move |_, _| {
            queue_page();
        });
    let queue_page = Rc::clone(&queue_snap);
    start
        .vadjustment()
        .connect_notify_local(Some("page-size"), move |_, _| {
            queue_page();
        });
    // Default size is notified before the next measure. The allocated width
    // is notified before the host lays out its children. Either one runs
    // before the sheet asks for the previous wide size.
    let apply_host = Rc::clone(&apply);
    let hooks_map = Rc::clone(&host_hooks);
    let dialog_map = dialog.downgrade();
    dialog.connect_map(move |_| {
        let Some(dialog) = dialog_map.upgrade() else {
            return;
        };
        let Some(root) = dialog.root() else {
            return;
        };
        let connected = {
            let slot = hooks_map.borrow();
            !slot.ids.is_empty()
        };
        if !connected {
            let root_widget = root.clone().upcast::<gtk::Widget>();
            attach_host_size_hooks(&hooks_map, &root_widget, &apply_host);
        }
        if let Some((width, height)) = requested_size(&root) {
            apply_host(width, height);
        } else {
            apply_host(root.width(), root.height());
        }
    });
    let hooks_unmap = Rc::clone(&host_hooks);
    dialog.connect_unmap(move |_| {
        release_host_hooks(&hooks_unmap);
    });
    let hooks_closed = Rc::clone(&host_hooks);
    dialog.connect_closed(move |_| {
        release_host_hooks(&hooks_closed);
    });
}

#[derive(Default)]
struct HostHooks {
    root: Option<gtk::Widget>,
    ids: Vec<gtk::glib::SignalHandlerId>,
}

fn attach_host_size_hooks(
    hooks: &RefCell<HostHooks>,
    root: &gtk::Widget,
    apply: &Rc<dyn Fn(i32, i32)>,
) {
    let root_alloc = root.clone();
    let apply_alloc = Rc::clone(apply);
    let width_id = root.connect_notify_local(Some("width"), move |_, _| {
        apply_alloc(root_alloc.width(), root_alloc.height());
    });
    let root_alloc = root.clone();
    let apply_alloc = Rc::clone(apply);
    let height_id = root.connect_notify_local(Some("height"), move |_, _| {
        apply_alloc(root_alloc.width(), root_alloc.height());
    });
    let root_req = root.clone();
    let apply_req = Rc::clone(apply);
    let default_width_id = root.connect_notify_local(Some("default-width"), move |_, _| {
        if let Some((width, height)) = requested_size(&root_req) {
            apply_req(width, height);
        }
    });
    let root_req = root.clone();
    let apply_req = Rc::clone(apply);
    let default_height_id = root.connect_notify_local(Some("default-height"), move |_, _| {
        if let Some((width, height)) = requested_size(&root_req) {
            apply_req(width, height);
        }
    });
    let mut slot = hooks.borrow_mut();
    slot.root = Some(root.clone());
    slot.ids = vec![width_id, height_id, default_width_id, default_height_id];
}

fn release_host_hooks(hooks: &RefCell<HostHooks>) {
    let (root, ids) = {
        let mut slot = hooks.borrow_mut();
        (slot.root.take(), std::mem::take(&mut slot.ids))
    };
    if let Some(root) = root {
        for id in ids {
            root.disconnect(id);
        }
    }
}

fn host_span(dialog: &adw::Dialog) -> (i32, i32) {
    dialog
        .root()
        .map(|root| (root.width(), root.height()))
        .unwrap_or((0, 0))
}

fn requested_size(root: &impl IsA<gtk::Widget>) -> Option<(i32, i32)> {
    let window = root
        .upcast_ref::<gtk::Widget>()
        .downcast_ref::<gtk::Window>()?;
    let width = window.default_width();
    let height = window.default_height();
    (width > 0 && height > 0).then_some((width, height))
}

fn refresh_dialog_chrome(
    dialog: &adw::Dialog,
    columns: &gtk::Box,
    last: &Cell<(i32, i32)>,
    width: i32,
    height: i32,
) {
    // The host window's size, not the sheet. The sheet's own width is the
    // content width, so reading it never shrinks the dialog.
    if width <= 0 || height <= 0 || (width, height) == last.get() {
        return;
    }
    let content_w = width
        .saturating_sub(WINDOW_PAD)
        .clamp(DIALOG_MIN_W, DIALOG_W);
    let content_h = height.saturating_sub(WINDOW_PAD).clamp(1, DIALOG_H);
    // Stack before setting the size. Adwaita raises content width to the
    // child's minimum, and side-by-side columns cannot go below the wide size.
    let orientation = if content_w < DIALOG_W {
        gtk::Orientation::Vertical
    } else {
        gtk::Orientation::Horizontal
    };
    if columns.orientation() != orientation {
        columns.set_orientation(orientation);
    }
    dialog.set_content_width(content_w);
    dialog.set_content_height(content_h);
    if dialog.content_width() != content_w || dialog.content_height() != content_h {
        return;
    }
    last.set((width, height));
}

/// Whole rows only. The viewport is what the list can show after the body,
/// the section headers, and the list border. Anything past six rows scrolls
/// inside the list.
fn snap_list_heights(
    viewport: &gtk::ScrolledWindow,
    page: &gtk::Box,
    columns: &gtk::Box,
    stop: &gtk::ScrolledWindow,
    start: &gtk::ScrolledWindow,
    lock: &Cell<bool>,
) {
    if lock.replace(true) {
        return;
    }
    let width = viewport.width();
    let height = viewport
        .height()
        .max(viewport.vadjustment().page_size().round() as i32);
    if width <= 0 || height <= 0 || !list_page_ready(stop) || !list_page_ready(start) {
        lock.set(false);
        return;
    }
    // A wide window that already shows whole rows keeps the six-row cap,
    // so the list can still grow up to it. Any shorter cap is applied,
    // including when this window was shrunk onto a size it could have
    // opened at. The floor inside that cap is three rows.
    let (stop_cap, start_cap) = list_caps(width, height, page, columns, stop, start);
    let at_full = stop_cap >= BOX_MAX_H && start_cap >= BOX_MAX_H;
    if !(at_full && list_is_whole(stop, viewport) && list_is_whole(start, viewport)) {
        apply_list_cap(stop, stop_cap);
        apply_list_cap(start, start_cap);
    }
    // A short window can fit one whole list and cut the next one. Pull the
    // viewport up to that next list so the cut is not through a row.
    clip_viewport_to_whole_lists(viewport, stop, start);
    lock.set(false);
}

fn list_page_ready(scroll: &gtk::ScrolledWindow) -> bool {
    if !has_tracking_row(scroll.upcast_ref()) {
        return true;
    }
    scroll.height() > 0 && scroll.vadjustment().page_size() >= 1.0
}

fn list_is_whole(scroll: &gtk::ScrolledWindow, viewport: &gtk::ScrolledWindow) -> bool {
    if !has_tracking_row(scroll.upcast_ref()) {
        return true;
    }
    let page = scroll.vadjustment().page_size().round() as i32;
    if page < ROW_H || page % ROW_H != 0 {
        return false;
    }
    let Some(bounds) = scroll.compute_bounds(viewport.upcast_ref::<gtk::Widget>()) else {
        return false;
    };
    // Fully on screen, or fully past the viewport. A slice of a list would
    // show part of a row.
    let top = bounds.y();
    let bottom = bounds.y() + bounds.height();
    let visible_bottom = viewport.height() as f32;
    let shown_top = top.max(0.0);
    let shown_bottom = bottom.min(visible_bottom);
    if shown_bottom - shown_top <= 1.0 {
        return true;
    }
    (top - shown_top).abs() <= 1.0 && (bottom - shown_bottom).abs() <= 1.0
}

fn clip_viewport_to_whole_lists(
    viewport: &gtk::ScrolledWindow,
    stop: &gtk::ScrolledWindow,
    start: &gtk::ScrolledWindow,
) {
    let margin = viewport.margin_bottom();
    let height = viewport.height();
    if height <= 0 {
        return;
    }
    let avail = height.saturating_add(margin);
    let mut clip = avail;
    for scroll in [stop, start] {
        if !has_tracking_row(scroll.upcast_ref()) {
            continue;
        }
        let Some(bounds) = scroll.compute_bounds(viewport.upcast_ref::<gtk::Widget>()) else {
            continue;
        };
        let top = bounds.y().round() as i32;
        let bottom = (bounds.y() + bounds.height()).round() as i32;
        if top < clip && bottom > avail {
            clip = top;
        }
    }
    let next = (avail - clip).max(0);
    if margin != next {
        viewport.set_margin_bottom(next);
    }
}

fn has_tracking_row(widget: &gtk::Widget) -> bool {
    if widget.widget_name().as_str() == "tracking-row" && widget.is_visible() {
        return true;
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        if has_tracking_row(&widget) {
            return true;
        }
        child = widget.next_sibling();
    }
    false
}

fn list_caps(
    width: i32,
    height: i32,
    page: &gtk::Box,
    columns: &gtk::Box,
    stop: &gtk::ScrolledWindow,
    start: &gtk::ScrolledWindow,
) -> (i32, i32) {
    let lead = lead_height(page, width);
    let room = height - lead;
    let stop_chrome = beside_height(stop);
    let start_chrome = beside_height(start);
    let frame = scroll_frame(stop).max(scroll_frame(start));
    if columns.orientation() == gtk::Orientation::Horizontal {
        let cap = snap_row(room - stop_chrome.max(start_chrome) - frame);
        return (cap, cap);
    }
    let chrome = stop_chrome + start_chrome + columns.spacing() + frame * 2;
    let rows = ((room - chrome) / ROW_H).max(0);
    if rows >= BOX_ROWS * 2 {
        return (BOX_MAX_H, BOX_MAX_H);
    }
    let stop_rows = ((rows + 1) / 2).clamp(LIST_MIN_ROWS, BOX_ROWS);
    let start_rows = (rows / 2).clamp(LIST_MIN_ROWS, BOX_ROWS);
    (stop_rows * ROW_H, start_rows * ROW_H)
}

fn snap_row(height: i32) -> i32 {
    let rows = (height / ROW_H).clamp(LIST_MIN_ROWS, BOX_ROWS);
    rows * ROW_H
}

fn lead_height(page: &gtk::Box, width: i32) -> i32 {
    let Some(body) = page.first_child() else {
        return 0;
    };
    if !body.is_visible() {
        return 0;
    }
    let (_, nat, _, _) = body.measure(gtk::Orientation::Vertical, width.max(1));
    nat + page.spacing()
}

fn beside_height(scroll: &gtk::ScrolledWindow) -> i32 {
    let Some(section) = scroll
        .parent()
        .and_then(|widget| widget.downcast::<gtk::Box>().ok())
    else {
        return 0;
    };
    let spacing = section.spacing();
    let mut total = 0;
    let mut slots = 0i32;
    let mut child = section.first_child();
    while let Some(widget) = child {
        let next = widget.next_sibling();
        if widget.is_visible() {
            slots += 1;
            if widget != scroll.clone().upcast::<gtk::Widget>() {
                let (_, nat, _, _) =
                    widget.measure(gtk::Orientation::Vertical, widget.width().max(BOX_W));
                total += nat;
            }
        }
        child = next;
    }
    total + spacing * slots.saturating_sub(1)
}

fn scroll_frame(scroll: &gtk::ScrolledWindow) -> i32 {
    let (_, nat, _, _) = scroll.measure(gtk::Orientation::Vertical, BOX_W);
    // The 1px border sits outside the content height. Keep at least that
    // pair of edges even when the content is already clamped to the cap.
    (nat - scroll.max_content_height()).max(2)
}

fn apply_list_cap(scroll: &gtk::ScrolledWindow, cap: i32) {
    let cap = snap_row(cap);
    // Below six rows the minimum and the maximum are the same multiple, so
    // the box cannot stop between them and leave a partial row. At six
    // rows the minimum stays lower and the list still tops out on a row.
    let (min, max) = if cap >= BOX_MAX_H {
        (BOX_MIN_H, BOX_MAX_H)
    } else {
        (cap, cap)
    };
    if max >= scroll.min_content_height() {
        if scroll.max_content_height() != max {
            scroll.set_max_content_height(max);
        }
        if scroll.min_content_height() != min {
            scroll.set_min_content_height(min);
        }
    } else if scroll.min_content_height() != min {
        scroll.set_min_content_height(min);
        if scroll.max_content_height() != max {
            scroll.set_max_content_height(max);
        }
    } else if scroll.max_content_height() != max {
        scroll.set_max_content_height(max);
    }
}

struct SectionWidgets {
    widget: gtk::Box,
    scroll: gtk::ScrolledWindow,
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
    machine: bool,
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
        let (wrap, check) = build_row(row, &row_caption(&row.rel, counts, row.machine));
        list.append(&wrap);
        row_widgets.push((row.rel.clone(), check.clone()));
        live_rows.push(LiveRow {
            rel: row.rel.clone(),
            check,
            warn: row.warn,
            lfs: row.lfs,
            machine: row.machine,
        });
    }
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .overlay_scrolling(false)
        .propagate_natural_height(true)
        .min_content_height(BOX_MIN_H)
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
        scroll,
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
    host.set_size_request(-1, BOX_MIN_H);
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
            machine: row.machine,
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

#[cfg(test)]
thread_local! {
    static SIZE_UPDATES: Cell<u32> = const { Cell::new(0) };
    static LIST_SNAPS: Cell<u32> = const { Cell::new(0) };
}

#[cfg(test)]
fn note_size_update() {
    SIZE_UPDATES.with(|cell| cell.set(cell.get().saturating_add(1)));
}

#[cfg(test)]
fn note_list_snap() {
    LIST_SNAPS.with(|cell| cell.set(cell.get().saturating_add(1)));
}

#[cfg(test)]
fn size_updates() -> u32 {
    SIZE_UPDATES.with(Cell::get)
}

#[cfg(test)]
fn list_snaps() -> u32 {
    LIST_SNAPS.with(Cell::get)
}

fn wire_apply_refresh(apply_btn: &gtk::Button, untrack: &Rc<LiveSection>, add: &Rc<LiveSection>) {
    // Each check owns this callback, and the section owns the check.
    // A strong section would keep the check after the review closes.
    let untrack_weak = Rc::downgrade(untrack);
    let add_weak = Rc::downgrade(add);
    for live in [Rc::clone(untrack), Rc::clone(add)] {
        for row in &live.rows {
            let apply = apply_btn.clone();
            let untrack = untrack_weak.clone();
            let add = add_weak.clone();
            row.check.connect_toggled(move |_| {
                let Some(untrack) = untrack.upgrade() else {
                    return;
                };
                let Some(add) = add.upgrade() else {
                    return;
                };
                refresh_apply(&apply, &untrack, &add);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worktree::ignore::{IgnoreMatch, IgnoreMatchSource};
    use crate::worktree::tracking_sync::SyncPath;
    use gtk::prelude::{IsA, ObjectExt, WidgetExt};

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
        assert!(!model.untrack.rows[1].checked);
        assert_eq!(model.untrack.rows[1].source, "global");
        assert!(model.untrack.rows[1].note.contains(MACHINE_NOTE));
        assert!(!model.untrack.rows[2].checked);
        assert_eq!(model.untrack.rows[2].source, "info/exclude:3");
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
            row_caption("notes.log", &collision_counts(&["notes.log".into()]), true),
            format!("{ROOT_CAPTION} · {MACHINE_NOTE}")
        );
    }

    fn present_review(review: &ReviewDialog, width: i32, height: i32) -> adw::Window {
        let win = adw::Window::new();
        win.set_default_size(width, height);
        win.present();
        review.dialog.present(Some(&win));
        win
    }

    static SHEET_WARNINGS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

    fn remember_sheet_warning(_domain: Option<&str>, _level: gtk::glib::LogLevel, message: &str) {
        if message.contains("AdwFloatingSheet") {
            if let Ok(mut warnings) = SHEET_WARNINGS.lock() {
                warnings.push(message.to_string());
            }
        }
    }

    fn sheet_warnings() -> &'static std::sync::Mutex<Vec<String>> {
        static INSTALL: std::sync::Once = std::sync::Once::new();
        INSTALL.call_once(|| {
            let levels = gtk::glib::LogLevels::LEVEL_WARNING | gtk::glib::LogLevels::LEVEL_CRITICAL;
            gtk::glib::log_set_handler(
                Some("Adwaita"),
                levels,
                false,
                false,
                remember_sheet_warning,
            );
            gtk::glib::log_set_handler(
                Some("libadwaita"),
                levels,
                false,
                false,
                remember_sheet_warning,
            );
        });
        &SHEET_WARNINGS
    }

    fn fitted_content(window_w: i32, window_h: i32) -> (i32, i32) {
        let content_w = window_w
            .saturating_sub(WINDOW_PAD)
            .clamp(DIALOG_MIN_W, DIALOG_W);
        let content_h = window_h.saturating_sub(WINDOW_PAD).clamp(1, DIALOG_H);
        (content_w, content_h)
    }

    fn find_close(root: &gtk::Widget) -> Option<gtk::Widget> {
        if root.has_css_class("close") || root.widget_name() == "close" {
            return Some(root.clone());
        }
        let mut child = root.first_child();
        while let Some(widget) = child {
            if let Some(found) = find_close(&widget) {
                return Some(found);
            }
            child = widget.next_sibling();
        }
        None
    }

    fn assert_review_fits(review: &ReviewDialog, win: &adw::Window, window_w: i32, window_h: i32) {
        use gtk::prelude::WidgetExt;

        let (expect_w, expect_h) = fitted_content(window_w, window_h);
        assert_eq!(
            win.width(),
            window_w,
            "host width {} wanted {window_w}",
            win.width()
        );
        assert_eq!(
            win.height(),
            window_h,
            "host height {} wanted {window_h}",
            win.height()
        );
        assert_eq!(review.dialog.content_width(), expect_w);
        assert_eq!(review.dialog.content_height(), expect_h);
        let bounds = review
            .dialog
            .compute_bounds(win.upcast_ref::<gtk::Widget>())
            .expect("dialog bounds");
        assert!(
            bounds.x() >= -1.0 && bounds.y() >= -1.0,
            "dialog at {},{} size {}x{}",
            bounds.x(),
            bounds.y(),
            bounds.width(),
            bounds.height()
        );
        assert!(
            bounds.x() + bounds.width() <= window_w as f32 + 1.0
                && bounds.y() + bounds.height() <= window_h as f32 + 1.0,
            "dialog {},{} {}x{} outside {window_w}x{window_h}",
            bounds.x(),
            bounds.y(),
            bounds.width(),
            bounds.height()
        );
        let close = find_close(review.dialog.upcast_ref()).expect("close button");
        let close_at = close
            .compute_bounds(win.upcast_ref::<gtk::Widget>())
            .expect("close bounds");
        assert!(
            close_at.y() >= -1.0
                && close_at.y() + close_at.height() <= window_h as f32 + 1.0
                && close_at.x() >= -1.0
                && close_at.x() + close_at.width() <= window_w as f32 + 1.0,
            "close at {},{} {}x{}",
            close_at.x(),
            close_at.y(),
            close_at.width(),
            close_at.height()
        );
        let warnings = sheet_warnings().lock().expect("warnings").clone();
        assert!(
            warnings.is_empty(),
            "Adwaita warning: {}",
            warnings.join("; ")
        );
        assert!(
            button_inside(&review.cancel, win, window_w, window_h),
            "Cancel is outside {window_w}x{window_h}"
        );
        assert!(
            button_inside(&review.apply_btn, win, window_w, window_h),
            "Apply is outside {window_w}x{window_h}"
        );
    }

    fn button_inside(
        widget: &impl IsA<gtk::Widget>,
        win: &adw::Window,
        width: i32,
        height: i32,
    ) -> bool {
        let widget = widget.upcast_ref::<gtk::Widget>();
        if !widget.is_visible() {
            return false;
        }
        let Some(at) = widget.compute_bounds(win.upcast_ref::<gtk::Widget>()) else {
            return false;
        };
        at.width() > 1.0
            && at.height() > 1.0
            && at.x() >= -1.0
            && at.y() >= -1.0
            && at.x() + at.width() <= width as f32 + 1.0
            && at.y() + at.height() <= height as f32 + 1.0
    }

    fn lists_show_whole_rows(root: &gtk::Widget) -> bool {
        let Some(viewport) = find_named(root, "tracking-content-scroll") else {
            return false;
        };
        let Ok(viewport) = viewport.downcast::<gtk::ScrolledWindow>() else {
            return false;
        };
        for name in ["tracking-stop-scroll", "tracking-start-scroll"] {
            let Some(scroll) = find_named(root, name) else {
                return false;
            };
            let Ok(scroll) = scroll.downcast::<gtk::ScrolledWindow>() else {
                return false;
            };
            if !super::list_is_whole(&scroll, &viewport) {
                return false;
            }
        }
        true
    }

    fn assert_lists_show_whole_rows(root: &gtk::Widget) {
        assert!(lists_show_whole_rows(root), "a list shows part of a row");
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
    fn review_layout_rows_root_empty_and_stacking() {
        use gtk::prelude::{BoxExt, ButtonExt, OrientableExt, WidgetExt};

        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        load_theme();
        let model = from_plan(&sample_plan(), Path::new("/no/such/worktree"));
        let review = build_dialog(&model);
        assert!(!review.dialog.follows_content_size());
        assert_eq!(review.body.text().as_str(), PUSH_BODY);
        let win = present_review(&review, 960, 760);
        crate::test_support::pump_until_for(
            || {
                format!(
                    "wide {}x{} body {}",
                    review.dialog.content_width(),
                    review.dialog.content_height(),
                    review.body.width()
                )
            },
            10_000,
            || {
                review.dialog.content_width() == DIALOG_W
                    && review.dialog.content_height() == DIALOG_H
                    && review.body.width() >= 540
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
        assert_eq!(stop.min_content_height(), BOX_MIN_H);
        assert_eq!(stop.max_content_height(), BOX_MAX_H);
        assert_eq!(BOX_MAX_H % ROW_H, 0);
        assert_eq!(stop.max_content_height() % ROW_H, 0);
        assert!(stop.max_content_height() <= BOX_MAX_H);
        assert_lists_show_whole_rows(review.dialog.upcast_ref());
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
        let narrow = present_review(&empty, 420, 700);
        crate::test_support::pump_until_for(
            || {
                let stacked = find_named(empty.dialog.upcast_ref(), "tracking-columns");
                format!(
                    "narrow {} stacked {}",
                    empty.dialog.content_width(),
                    stacked
                        .as_ref()
                        .and_then(|widget| widget.downcast_ref::<gtk::Box>())
                        .map(|box_| format!("{:?}", box_.orientation()))
                        .unwrap_or_else(|| "missing".to_string())
                )
            },
            10_000,
            || {
                let width = empty.dialog.content_width();
                if !(DIALOG_MIN_W..DIALOG_W).contains(&width) {
                    return false;
                }
                let Some(stacked) = find_named(empty.dialog.upcast_ref(), "tracking-columns")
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
                let Ok(stacked) = stacked.downcast::<gtk::Box>() else {
                    return false;
                };
                if stacked.orientation() != gtk::Orientation::Vertical {
                    return false;
                }
                let Some(stop_b) = stop.compute_bounds(&stacked) else {
                    return false;
                };
                let Some(start_b) = start.compute_bounds(&stacked) else {
                    return false;
                };
                stop_b.y() + 1.0 < start_b.y() && (stop_b.x() - start_b.x()).abs() <= 1.0
            },
        );
        let width = empty.dialog.content_width();
        assert!((DIALOG_MIN_W..DIALOG_W).contains(&width), "width {width}");
        let stacked = find_named(empty.dialog.upcast_ref(), "tracking-columns")
            .expect("stacked")
            .downcast::<gtk::Box>()
            .expect("box");
        assert_eq!(stacked.orientation(), gtk::Orientation::Vertical);
        let stop = find_named(empty.dialog.upcast_ref(), "tracking-stop-scroll").expect("stop");
        let start = find_named(empty.dialog.upcast_ref(), "tracking-start-scroll").expect("start");
        let stop_b = stop.compute_bounds(&stacked).expect("stop");
        let start_b = start.compute_bounds(&stacked).expect("start");
        assert!(stop_b.y() < start_b.y(), "stop should be first");
        assert!((stop_b.x() - start_b.x()).abs() <= 1.0);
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
        assert_eq!(empty.body.text().as_str(), EMPTY_BODY);
        drop(narrow);
        empty.dialog.close();
    }

    #[gtk::test]
    fn review_fits_narrow_windows() {
        use gtk::prelude::WidgetExt;

        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        load_theme();
        let mut plan = sample_plan();
        for index in 0..10 {
            plan.untrack.push(path_row(
                &format!("extra-u{index}.txt"),
                Some(gitignore(4)),
                false,
            ));
            plan.add
                .push(path_row(&format!("extra-a{index}.txt"), None, false));
        }
        let model = from_plan(&plan, Path::new("/no/such/worktree"));
        for (width, height) in [(620, 500), (560, 600), (420, 380)] {
            sheet_warnings().lock().expect("warnings").clear();
            let review = build_dialog(&model);
            let win = present_review(&review, width, height);
            let (expect_w, expect_h) = fitted_content(width, height);
            crate::test_support::pump_until_for(
                || {
                    format!(
                        "{width}x{height} host {}x{} content {}x{} rows {} buttons {} {}",
                        win.width(),
                        win.height(),
                        review.dialog.content_width(),
                        review.dialog.content_height(),
                        lists_show_whole_rows(review.dialog.upcast_ref()),
                        button_inside(&review.cancel, &win, width, height),
                        button_inside(&review.apply_btn, &win, width, height)
                    )
                },
                10_000,
                || {
                    if win.width() != width
                        || win.height() != height
                        || review.dialog.content_width() != expect_w
                        || review.dialog.content_height() != expect_h
                    {
                        return false;
                    }
                    let Some(bounds) = review
                        .dialog
                        .compute_bounds(win.upcast_ref::<gtk::Widget>())
                    else {
                        return false;
                    };
                    let inside = bounds.x() >= -1.0
                        && bounds.y() >= -1.0
                        && bounds.x() + bounds.width() <= width as f32 + 1.0
                        && bounds.y() + bounds.height() <= height as f32 + 1.0;
                    if !inside {
                        return false;
                    }
                    let Some(close) = find_close(review.dialog.upcast_ref()) else {
                        return false;
                    };
                    let Some(close_at) = close.compute_bounds(win.upcast_ref::<gtk::Widget>())
                    else {
                        return false;
                    };
                    close_at.y() >= -1.0
                        && close_at.x() >= -1.0
                        && close_at.y() + close_at.height() <= height as f32 + 1.0
                        && close_at.x() + close_at.width() <= width as f32 + 1.0
                        && lists_show_whole_rows(review.dialog.upcast_ref())
                        && button_inside(&review.cancel, &win, width, height)
                        && button_inside(&review.apply_btn, &win, width, height)
                },
            );
            assert_review_fits(&review, &win, width, height);
            assert_lists_show_whole_rows(review.dialog.upcast_ref());
            let columns = find_named(review.dialog.upcast_ref(), "tracking-columns")
                .expect("columns")
                .downcast::<gtk::Box>()
                .expect("columns box");
            let stacked = expect_w < DIALOG_W;
            assert_eq!(
                columns.orientation(),
                if stacked {
                    gtk::Orientation::Vertical
                } else {
                    gtk::Orientation::Horizontal
                }
            );
            review.dialog.close();
            drop(win);
            crate::test_support::drain_pending();
        }

        sheet_warnings().lock().expect("warnings").clear();
        let review = build_dialog(&model);
        let win = present_review(&review, 960, 760);
        let (wide_w, wide_h) = fitted_content(960, 760);
        crate::test_support::pump_until_for(
            || {
                format!(
                    "wide host {}x{} content {}x{}",
                    win.width(),
                    win.height(),
                    review.dialog.content_width(),
                    review.dialog.content_height()
                )
            },
            10_000,
            || {
                win.width() == 960
                    && win.height() == 760
                    && review.dialog.content_width() == wide_w
                    && review.dialog.content_height() == wide_h
                    && lists_show_whole_rows(review.dialog.upcast_ref())
                    && button_inside(&review.cancel, &win, 960, 760)
                    && button_inside(&review.apply_btn, &win, 960, 760)
            },
        );
        assert_review_fits(&review, &win, 960, 760);
        assert_lists_show_whole_rows(review.dialog.upcast_ref());
        sheet_warnings().lock().expect("warnings").clear();
        win.set_default_size(560, 760);
        let (narrow_w, narrow_h) = fitted_content(560, 760);
        crate::test_support::pump_until_for(
            || {
                let warnings = sheet_warnings().lock().expect("warnings").clone();
                format!(
                    "shrink host {}x{} content {}x{} warnings {}",
                    win.width(),
                    win.height(),
                    review.dialog.content_width(),
                    review.dialog.content_height(),
                    warnings.join("; ")
                )
            },
            10_000,
            || {
                win.width() == 560
                    && win.height() == 760
                    && review.dialog.content_width() == narrow_w
                    && review.dialog.content_height() == narrow_h
                    && lists_show_whole_rows(review.dialog.upcast_ref())
                    && button_inside(&review.cancel, &win, 560, 760)
                    && button_inside(&review.apply_btn, &win, 560, 760)
                    && sheet_warnings().lock().expect("warnings").is_empty()
            },
        );
        assert_review_fits(&review, &win, 560, 760);
        assert_lists_show_whole_rows(review.dialog.upcast_ref());
        let columns = find_named(review.dialog.upcast_ref(), "tracking-columns")
            .expect("columns")
            .downcast::<gtk::Box>()
            .expect("columns box");
        assert_eq!(columns.orientation(), gtk::Orientation::Vertical);
        review.dialog.close();
        drop(win);
        crate::test_support::drain_pending();
    }

    fn tall_plan() -> Plan {
        let mut plan = sample_plan();
        for index in 0..12 {
            plan.untrack.push(path_row(
                &format!("extra-u{index}.txt"),
                Some(gitignore(4)),
                false,
            ));
            plan.add
                .push(path_row(&format!("extra-a{index}.txt"), None, false));
        }
        plan
    }

    fn list_heights(root: &gtk::Widget) -> Option<(i32, i32)> {
        let stop = find_named(root, "tracking-stop-scroll")?;
        let start = find_named(root, "tracking-start-scroll")?;
        Some((stop.height(), start.height()))
    }

    fn wait_for_stacked_lists(review: &ReviewDialog, win: &adw::Window, width: i32, height: i32) {
        use gtk::prelude::OrientableExt;
        let (expect_w, expect_h) = fitted_content(width, height);
        let seen = std::cell::Cell::new((0, 0));
        let stable = std::cell::Cell::new(0u8);
        crate::test_support::pump_until_for(
            || {
                let heights = list_heights(review.dialog.upcast_ref());
                format!(
                    "{width}x{height} host {}x{} content {}x{} lists {heights:?} rows {} stable {}",
                    win.width(),
                    win.height(),
                    review.dialog.content_width(),
                    review.dialog.content_height(),
                    lists_show_whole_rows(review.dialog.upcast_ref()),
                    stable.get()
                )
            },
            10_000,
            || {
                if win.width() != width
                    || win.height() != height
                    || review.dialog.content_width() != expect_w
                    || review.dialog.content_height() != expect_h
                {
                    stable.set(0);
                    return false;
                }
                let Some(heights) = list_heights(review.dialog.upcast_ref()) else {
                    stable.set(0);
                    return false;
                };
                if heights.0 < BOX_MIN_H || heights.1 < BOX_MIN_H {
                    stable.set(0);
                    return false;
                }
                let Some(columns) = find_named(review.dialog.upcast_ref(), "tracking-columns")
                else {
                    stable.set(0);
                    return false;
                };
                let Ok(columns) = columns.downcast::<gtk::Box>() else {
                    stable.set(0);
                    return false;
                };
                if columns.orientation() != gtk::Orientation::Vertical {
                    stable.set(0);
                    return false;
                }
                if !lists_show_whole_rows(review.dialog.upcast_ref())
                    || !button_inside(&review.cancel, win, width, height)
                    || !button_inside(&review.apply_btn, win, width, height)
                    || !sheet_warnings().lock().expect("warnings").is_empty()
                {
                    stable.set(0);
                    return false;
                }
                if seen.get() != heights {
                    seen.set(heights);
                    stable.set(0);
                    return false;
                }
                stable.set(stable.get().saturating_add(1));
                stable.get() >= 4
            },
        );
    }

    #[gtk::test]
    fn stacked_lists_keep_the_minimum_height() {
        use gtk::prelude::WidgetExt;

        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        load_theme();
        let model = from_plan(&tall_plan(), Path::new("/no/such/worktree"));
        for (width, height) in [(560, 600), (420, 380)] {
            sheet_warnings().lock().expect("warnings").clear();
            let opened = build_dialog(&model);
            let opened_win = present_review(&opened, width, height);
            wait_for_stacked_lists(&opened, &opened_win, width, height);
            let opened_heights = list_heights(opened.dialog.upcast_ref()).expect("opened lists");
            assert!(
                opened_heights.0 >= BOX_MIN_H && opened_heights.1 >= BOX_MIN_H,
                "opened lists {opened_heights:?} below {BOX_MIN_H}"
            );
            assert_lists_show_whole_rows(opened.dialog.upcast_ref());
            assert_review_fits(&opened, &opened_win, width, height);
            opened.dialog.close();
            drop(opened_win);
            drop(opened);
            crate::test_support::drain_pending();

            sheet_warnings().lock().expect("warnings").clear();
            let shrunk = build_dialog(&model);
            let shrunk_win = present_review(&shrunk, 960, 760);
            let (wide_w, wide_h) = fitted_content(960, 760);
            crate::test_support::pump_until_for(
                || {
                    format!(
                        "wide host {}x{} content {}x{}",
                        shrunk_win.width(),
                        shrunk_win.height(),
                        shrunk.dialog.content_width(),
                        shrunk.dialog.content_height()
                    )
                },
                10_000,
                || {
                    shrunk_win.width() == 960
                        && shrunk_win.height() == 760
                        && shrunk.dialog.content_width() == wide_w
                        && shrunk.dialog.content_height() == wide_h
                        && lists_show_whole_rows(shrunk.dialog.upcast_ref())
                },
            );
            sheet_warnings().lock().expect("warnings").clear();
            shrunk_win.set_default_size(width, height);
            wait_for_stacked_lists(&shrunk, &shrunk_win, width, height);
            let shrunk_heights = list_heights(shrunk.dialog.upcast_ref()).expect("shrunk lists");
            assert_eq!(
                shrunk_heights, opened_heights,
                "shrink {width}x{height} lists {shrunk_heights:?} opened {opened_heights:?}"
            );
            assert!(
                shrunk_heights.0 >= BOX_MIN_H && shrunk_heights.1 >= BOX_MIN_H,
                "shrunk lists {shrunk_heights:?} below {BOX_MIN_H}"
            );
            assert_lists_show_whole_rows(shrunk.dialog.upcast_ref());
            assert_review_fits(&shrunk, &shrunk_win, width, height);
            shrunk.dialog.close();
            drop(shrunk_win);
            drop(shrunk);
            crate::test_support::drain_pending();
        }
    }

    #[gtk::test]
    fn closed_reviews_ignore_a_later_resize() {
        use gtk::prelude::WidgetExt;

        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        load_theme();
        let win = adw::Window::new();
        win.set_default_size(960, 760);
        win.present();
        crate::test_support::pump_until_for(
            || format!("host {}x{}", win.width(), win.height()),
            10_000,
            || win.width() == 960 && win.height() == 760,
        );
        let model = from_plan(&sample_plan(), Path::new("/no/such/worktree"));
        for _ in 0..4 {
            let review = build_dialog(&model);
            review.dialog.present(Some(&win));
            crate::test_support::pump_until_for(
                || format!("content {}", review.dialog.content_width()),
                10_000,
                || review.dialog.content_width() == DIALOG_W && review.dialog.is_mapped(),
            );
            review.dialog.close();
            drop(review);
            crate::test_support::drain_pending();
        }
        crate::test_support::pump_for(400);
        crate::test_support::drain_pending();
        let sizes = size_updates();
        let snaps = list_snaps();
        win.set_default_size(700, 640);
        crate::test_support::pump_for(400);
        crate::test_support::drain_pending();
        assert_eq!(win.default_width(), 700);
        assert_eq!(win.default_height(), 640);
        assert_eq!(size_updates(), sizes, "a closed review updated its size");
        assert_eq!(list_snaps(), snaps, "a closed review snapped its lists");
        drop(win);
        crate::test_support::drain_pending();
    }

    #[gtk::test]
    fn closed_reviews_are_freed() {
        const CLOSED_REVIEWS: usize = 6;

        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let win = adw::Window::new();
        win.set_default_size(960, 760);
        win.present();
        crate::test_support::pump_until_for(
            || format!("host {}x{}", win.width(), win.height()),
            10_000,
            || win.width() == 960 && win.height() == 760,
        );
        let model = from_plan(&sample_plan(), Path::new("/no/such/worktree"));
        struct Closed {
            dialog: gtk::glib::WeakRef<adw::Dialog>,
            content: gtk::glib::WeakRef<gtk::ScrolledWindow>,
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
                10_000,
                || review.dialog.content_width() == DIALOG_W && review.dialog.is_mapped(),
            );
            let root = review.dialog.upcast_ref::<gtk::Widget>();
            let parts = Closed {
                dialog: review.dialog.downgrade(),
                content: scroll(root, "tracking-content-scroll"),
                stop: scroll(root, "tracking-stop-scroll"),
                start: scroll(root, "tracking-start-scroll"),
                check: review.rows.first().expect("review row").1.downgrade(),
            };
            review.dialog.close();
            drop(review);
            closed.push(parts);
            crate::test_support::drain_pending();
        }
        let lingering = |parts: &Closed| {
            parts.dialog.upgrade().is_some()
                || parts.content.upgrade().is_some()
                || parts.stop.upgrade().is_some()
                || parts.start.upgrade().is_some()
                || parts.check.upgrade().is_some()
        };
        crate::test_support::pump_until_for(
            || {
                let alive = closed.iter().filter(|parts| lingering(parts)).count();
                format!("{alive} closed reviews still alive")
            },
            2_000,
            || closed.iter().all(|parts| !lingering(parts)),
        );
        for parts in &closed {
            assert!(
                parts.dialog.upgrade().is_none(),
                "a closed review was not freed"
            );
            assert!(
                parts.content.upgrade().is_none(),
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
