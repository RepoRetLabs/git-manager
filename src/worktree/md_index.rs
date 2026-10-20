//! Markdown heading Index for the Files work page (not the worktree tree).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;

use crate::preview::markdown::{self, MdBlock};

/// Click lock so programmatic document scroll does not echo.
pub const REVEAL_LOCK: Duration = Duration::from_millis(280);
/// Index row flash after a click.
pub const OUTLINE_FLASH: Duration = Duration::from_millis(1000);
/// Delay before a temporary Index overlay retracts after the pointer leaves it
/// or enters Preview/Editor.
pub const OVERLAY_HIDE: Duration = Duration::from_millis(200);

/// Natural Index column width. Tools overlay progress 0→1 slides this away.
pub const INDEX_WIDTH: i32 = 192;
/// Markdown Preview width (px) below which Index is a temporary overlay, not a panel.
/// Split uses the Viewer half of the work page so a typical window can go overlay.
pub const INDEX_PANEL_MIN_HOST: i32 = 640;

/// How Index is presented over the markdown work page.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IndexKind {
    /// Takes Preview gutter (current slide-out panel).
    Panel,
    /// Floats over Preview; auto-hides when the pointer leaves.
    Overlay,
}

/// Viewer-only: full work-page width. Split: Viewer half. Independent of Index gutter.
#[must_use]
pub fn index_preview_width(work_page: i32, split: bool) -> i32 {
    if work_page <= 0 {
        0
    } else if split {
        work_page / 2
    } else {
        work_page
    }
}

/// Overlay when Tools is open or the markdown Preview is too narrow for a panel.
#[must_use]
pub fn index_kind(host_width: i32, tools_open: bool, current: IndexKind) -> IndexKind {
    if tools_open {
        return IndexKind::Overlay;
    }
    if host_width <= 0 {
        return current;
    }
    if host_width < INDEX_PANEL_MIN_HOST {
        IndexKind::Overlay
    } else {
        IndexKind::Panel
    }
}

/// Preview fill progress. Overlay never reserves the Index gutter.
#[must_use]
pub fn index_gutter_progress(kind: IndexKind, tools: f64, hide: f64) -> f64 {
    match kind {
        IndexKind::Panel => index_combined_progress(tools, hide),
        IndexKind::Overlay => 1.0,
    }
}

/// Index widget slide. Overlay ignores Tools so the user can peek while Tools is open.
#[must_use]
pub fn index_widget_progress(kind: IndexKind, tools: f64, hide: f64) -> f64 {
    match kind {
        IndexKind::Panel => index_combined_progress(tools, hide),
        IndexKind::Overlay => hide.clamp(0.0, 1.0),
    }
}

/// 0 idle … 1 fully off (Tools overlay half). Extra overlay progress stays 1.
#[must_use]
pub fn index_slide_t(progress: f64) -> f64 {
    progress.clamp(0.0, 1.0)
}

/// Index gutter progress: Tools overlay and the user hide spring, whichever is further off.
#[must_use]
pub fn index_combined_progress(tools: f64, hide: f64) -> f64 {
    index_slide_t(tools).max(hide.clamp(0.0, 1.0))
}

/// Translate Index content left with the Tools spring. Layout width stays
/// [`INDEX_WIDTH`] until rest so Viewer/Editor do not wrap every frame.
#[cfg(test)]
#[must_use]
pub fn index_slide_x(progress: f64) -> f64 {
    crate::slide::span_slide_x(index_slide_t(progress), INDEX_WIDTH)
}

/// Column is in the work-page flow only while the slide has not reached rest-off.
#[must_use]
pub fn index_column_visible(progress: f64) -> bool {
    crate::slide::span_row_in_flow(progress)
}

/// Rest column width (full or gone). Live frames keep [`INDEX_WIDTH`].
#[must_use]
#[cfg(test)]
pub fn index_width_for_tools_progress(progress: f64) -> i32 {
    if index_column_visible(progress) {
        INDEX_WIDTH
    } else {
        0
    }
}

/// One Index row: ATX/setext heading from the IR.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexEntry {
    pub level: u8,
    pub text: String,
    pub line: u32,
}

/// Headings for the Index list. Skips `line == 0` and YAML front matter.
#[must_use]
pub fn entries_from_markdown(src: &str) -> Vec<IndexEntry> {
    let mut out = Vec::new();
    collect_entries(&markdown::parse_markdown(src), &mut out);
    out
}

fn collect_entries(blocks: &[MdBlock], out: &mut Vec<IndexEntry>) {
    for block in blocks {
        match block {
            MdBlock::Heading {
                level,
                children,
                line,
            } if *line > 0 => {
                out.push(IndexEntry {
                    level: *level,
                    text: markdown::inlines_plain(children),
                    line: *line,
                });
            }
            MdBlock::Quote(inner) | MdBlock::Alert { body: inner, .. } => {
                collect_entries(inner, out);
            }
            MdBlock::List { items, .. } => {
                for item in items {
                    collect_entries(&item.blocks, out);
                }
            }
            MdBlock::FootnoteDef { children, .. } => collect_entries(children, out),
            _ => {}
        }
    }
}

/// Scroll so `row` sits in the middle of the viewport, clamped at 0 / max.
/// At the start the highlight can sit above center; at the end, below.
#[must_use]
pub fn centered_scroll_value(row_y: f64, row_height: f64, page: f64, upper: f64) -> f64 {
    if page <= 0.0 {
        return 0.0;
    }
    let max = (upper - page).max(0.0);
    (row_y + row_height / 2.0 - page / 2.0).clamp(0.0, max)
}

/// Sidebar list of document headings. Click reports the 1-based source line.
#[derive(Clone)]
pub struct MdIndex {
    host: gtk::Box,
    progress: Rc<Cell<f64>>,
    list: gtk::ListBox,
    empty: gtk::Label,
    scrolled: gtk::ScrolledWindow,
    entries: Rc<RefCell<Vec<IndexEntry>>>,
    followed: Rc<Cell<Option<u32>>>,
    jump: Rc<RefCell<Option<Rc<dyn Fn(u32)>>>>,
    insert_link: Rc<RefCell<Option<Rc<dyn Fn(u32, String)>>>>,
}

impl MdIndex {
    #[must_use]
    pub fn new() -> Self {
        let heading = gtk::Label::builder()
            .label("Index")
            .xalign(0.0)
            .css_classes(["heading"])
            .margin_start(12)
            .margin_end(12)
            .margin_top(12)
            .margin_bottom(6)
            .build();
        let empty = gtk::Label::builder()
            .label("No headings")
            .xalign(0.0)
            .css_classes(["dim-label"])
            .margin_start(12)
            .margin_end(12)
            .margin_top(6)
            .build();
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::Single)
            .css_classes(["navigation-sidebar"])
            .hexpand(true)
            .vexpand(true)
            .build();
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .child(&list)
            .hexpand(true)
            .vexpand(true)
            .build();
        let inner = gtk::Box::new(gtk::Orientation::Vertical, 0);
        inner.add_css_class("sidebar");
        inner.add_css_class("md-index");
        inner.set_hexpand(false);
        inner.set_vexpand(true);
        inner.set_size_request(INDEX_WIDTH, -1);
        inner.append(&heading);
        inner.append(&empty);
        inner.append(&scrolled);
        inner.set_halign(gtk::Align::Start);
        inner.set_valign(gtk::Align::Fill);
        let index = Self {
            host: inner,
            progress: Rc::new(Cell::new(0.0)),
            list,
            empty,
            scrolled,
            entries: Rc::new(RefCell::new(Vec::new())),
            followed: Rc::new(Cell::new(None)),
            jump: Rc::new(RefCell::new(None)),
            insert_link: Rc::new(RefCell::new(None)),
        };
        index.list.connect_row_activated(glib::clone!(
            #[strong]
            index,
            move |_, row| {
                let idx = row.index();
                if idx < 0 {
                    return;
                }
                let line = index
                    .entries
                    .borrow()
                    .get(idx as usize)
                    .map(|entry| entry.line);
                if let Some(line) = line {
                    if let Some(jump) = index.jump.borrow().clone() {
                        jump(line);
                    }
                    index.flash_row(row);
                }
            }
        ));
        let click = gtk::GestureClick::new();
        click.set_button(gtk::gdk::BUTTON_SECONDARY);
        click.connect_pressed(glib::clone!(
            #[strong]
            index,
            move |gesture, n_press, x, y| {
                if n_press != 1 {
                    return;
                }
                let Some(widget) = gesture.widget() else {
                    return;
                };
                let Some(picked) = widget.pick(x, y, gtk::PickFlags::DEFAULT) else {
                    return;
                };
                let Some(row) = picked
                    .ancestor(gtk::ListBoxRow::static_type())
                    .and_then(|widget| widget.downcast::<gtk::ListBoxRow>().ok())
                else {
                    return;
                };
                let idx = row.index();
                if idx < 0 {
                    return;
                }
                let entry = index.entries.borrow().get(idx as usize).cloned();
                let Some(entry) = entry else {
                    return;
                };
                let hook = index.insert_link.borrow().clone();
                if let Some(hook) = hook {
                    hook(entry.line, entry.text);
                }
            }
        ));
        index.list.add_controller(click);
        index
    }

    #[must_use]
    pub fn widget(&self) -> &gtk::Box {
        &self.host
    }

    /// Overlay Index stays one widget (sidebar background + text). Progress
    /// is applied by the work-page overlay position, not an inner translate.
    pub fn apply_tools_progress(&self, progress: f64, allowed: bool) {
        self.host.set_visible(allowed);
        self.host
            .set_can_target(allowed && index_column_visible(progress));
        self.progress.set(if allowed { progress } else { 1.0 });
        self.host.queue_allocate();
        if let Some(parent) = self.host.parent() {
            parent.queue_allocate();
        }
    }

    #[must_use]
    pub fn slide_progress(&self) -> f64 {
        self.progress.get()
    }

    pub fn connect_jump<F: Fn(u32) + 'static>(&self, f: F) {
        *self.jump.borrow_mut() = Some(Rc::new(f));
    }

    /// Right-click inserts `[label](#slug)`. A left click still jumps.
    pub fn connect_insert_link<F: Fn(u32, String) + 'static>(&self, f: F) {
        *self.insert_link.borrow_mut() = Some(Rc::new(f));
    }

    pub fn set_headings(&self, entries: Vec<IndexEntry>) {
        self.followed.set(None);
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        let empty = entries.is_empty();
        self.empty.set_visible(empty);
        self.scrolled.set_visible(!empty);
        for entry in &entries {
            let indent = i32::from(entry.level.saturating_sub(1)) * 12;
            let label = gtk::Label::builder()
                .label(entry.text.as_str())
                .xalign(0.0)
                .hexpand(true)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .margin_start(8 + indent)
                .build();
            let row = gtk::ListBoxRow::new();
            row.set_child(Some(&label));
            row.set_tooltip_text(Some("Right-click inserts a link to this heading"));
            self.list.append(&row);
        }
        *self.entries.borrow_mut() = entries;
    }

    /// Select the heading at `line` and center once it is past mid-list.
    pub fn follow_heading(&self, line: Option<u32>) {
        if self.followed.get() == line {
            return;
        }
        let Some(line) = line else {
            self.followed.set(None);
            self.list.unselect_all();
            return;
        };
        let idx = self
            .entries
            .borrow()
            .iter()
            .position(|entry| entry.line == line);
        let Some(idx) = idx else {
            self.followed.set(None);
            self.list.unselect_all();
            return;
        };
        let idx = i32::try_from(idx).unwrap_or(i32::MAX);
        self.followed.set(Some(line));
        let Some(row) = self.list.row_at_index(idx) else {
            return;
        };
        self.list.select_row(Some(&row));
        self.center_row(&row);
    }

    fn center_row(&self, row: &gtk::ListBoxRow) {
        let Some(bounds) = row.compute_bounds(&self.list) else {
            return;
        };
        let adj = self.scrolled.vadjustment();
        let target = centered_scroll_value(
            f64::from(bounds.y()),
            f64::from(bounds.height()),
            adj.page_size(),
            adj.upper(),
        );
        if (adj.value() - target).abs() < 1.0 {
            return;
        }
        adj.set_value(target);
    }

    fn flash_row(&self, row: &gtk::ListBoxRow) {
        row.add_css_class("accent");
        let row = row.clone();
        glib::timeout_add_local_once(OUTLINE_FLASH, move || {
            row.remove_css_class("accent");
        });
    }
}

impl Default for MdIndex {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t46_entries_match_ir_and_skip_yaml() {
        let src = "---\n# comment\n---\n\n# A\n\n## B\n";
        let entries = entries_from_markdown(src);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].level, 1);
        assert_eq!(entries[0].text, "A");
        assert_eq!(entries[1].level, 2);
        assert_eq!(entries[1].text, "B");
        assert!(include_str!("md_index.rs").contains("No headings"));
    }

    #[test]
    fn t48_centered_scroll_value() {
        assert_eq!(centered_scroll_value(40.0, 20.0, 200.0, 80.0), 0.0);
        assert_eq!(centered_scroll_value(10.0, 20.0, 200.0, 1000.0), 0.0);
        assert_eq!(centered_scroll_value(80.0, 20.0, 200.0, 1000.0), 0.0);
        assert!((centered_scroll_value(500.0, 20.0, 200.0, 1000.0) - 410.0).abs() < 1e-9);
        assert_eq!(centered_scroll_value(980.0, 20.0, 200.0, 1000.0), 800.0);
    }

    #[test]
    fn t55_index_width_tracks_tools_progress() {
        assert_eq!(index_width_for_tools_progress(0.0), INDEX_WIDTH);
        assert_eq!(index_width_for_tools_progress(0.5), INDEX_WIDTH);
        assert_eq!(index_width_for_tools_progress(1.0), 0);
        assert_eq!(index_width_for_tools_progress(2.0), 0);
        assert!((index_slide_x(0.0) - 0.0).abs() < 1e-9);
        assert!((index_slide_x(1.0) + f64::from(INDEX_WIDTH)).abs() < 1e-9);
        assert!(index_column_visible(0.5));
        assert!(!index_column_visible(1.0));
        assert!((index_combined_progress(0.0, 0.0) - 0.0).abs() < 1e-9);
        assert!((index_combined_progress(0.5, 0.0) - 0.5).abs() < 1e-9);
        assert!((index_combined_progress(0.0, 1.0) - 1.0).abs() < 1e-9);
        assert!((index_combined_progress(0.3, 0.7) - 0.7).abs() < 1e-9);
        assert!((index_combined_progress(2.0, 0.0) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn t56_index_kind_overlay_when_narrow_or_tools() {
        assert_eq!(index_preview_width(1280, true), 640);
        assert_eq!(index_preview_width(639, false), 639);
        assert_eq!(index_preview_width(0, true), 0);
        assert_eq!(index_kind(800, false, IndexKind::Panel), IndexKind::Panel);
        assert_eq!(index_kind(640, false, IndexKind::Overlay), IndexKind::Panel);
        assert_eq!(index_kind(639, false, IndexKind::Panel), IndexKind::Overlay);
        assert_eq!(index_kind(800, true, IndexKind::Panel), IndexKind::Overlay);
        assert_eq!(index_kind(0, false, IndexKind::Panel), IndexKind::Panel);
        assert_eq!(
            index_kind(639, false, IndexKind::Overlay),
            IndexKind::Overlay
        );
        assert_eq!(index_gutter_progress(IndexKind::Overlay, 0.0, 0.0), 1.0);
        assert!((index_widget_progress(IndexKind::Overlay, 1.0, 0.0) - 0.0).abs() < 1e-9);
        assert!((index_widget_progress(IndexKind::Panel, 1.0, 0.0) - 1.0).abs() < 1e-9);
        assert!((index_gutter_progress(IndexKind::Panel, 0.0, 0.0) - 0.0).abs() < 1e-9);
    }
}
