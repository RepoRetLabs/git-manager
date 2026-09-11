//! Markdown heading Index for the Files work page (not the worktree tree).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::graphene;
use gtk::gsk;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::markdown::{self, MdBlock};

/// Click lock so programmatic document scroll does not echo.
pub const REVEAL_LOCK: Duration = Duration::from_millis(280);
/// Index row flash after a click.
pub const OUTLINE_FLASH: Duration = Duration::from_millis(1000);

/// Natural Index column width. Tools overlay progress 0→1 slides this away.
pub const INDEX_WIDTH: i32 = 192;

/// 0 idle … 1 fully off (Tools overlay half). Extra overlay progress stays 1.
#[must_use]
pub fn index_slide_t(progress: f64) -> f64 {
    progress.clamp(0.0, 1.0)
}

/// Translate Index content left with the Tools spring. Layout width stays
/// [`INDEX_WIDTH`] until rest so Viewer/Editor do not wrap every frame.
#[must_use]
pub fn index_slide_x(progress: f64) -> f64 {
    -index_slide_t(progress) * f64::from(INDEX_WIDTH)
}

/// Column is in the work-page box only while the slide has not reached rest-off.
#[must_use]
pub fn index_column_visible(progress: f64) -> bool {
    index_slide_t(progress) < 0.999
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

mod index_slide_layout {
    use super::*;

    #[derive(Default)]
    pub struct IndexSlideLayout {
        pub slide: Cell<f64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for IndexSlideLayout {
        const NAME: &'static str = "GitManagerIndexSlideLayout";
        type Type = super::IndexSlideLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for IndexSlideLayout {}

    impl LayoutManagerImpl for IndexSlideLayout {
        fn measure(
            &self,
            widget: &gtk::Widget,
            orientation: gtk::Orientation,
            for_size: i32,
        ) -> (i32, i32, i32, i32) {
            widget
                .first_child()
                .map(|child| child.measure(orientation, for_size))
                .unwrap_or((0, 0, -1, -1))
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, baseline: i32) {
            let Some(child) = widget.first_child() else {
                return;
            };
            if !child.should_layout() {
                return;
            }
            let mut x = index_slide_x(self.slide.get());
            if widget.direction() == gtk::TextDirection::Rtl {
                x = -x;
            }
            let transform = if x.abs() < 0.5 {
                None
            } else {
                Some(gsk::Transform::new().translate(&graphene::Point::new(x as f32, 0.0)))
            };
            child.allocate(INDEX_WIDTH.max(width), height, baseline, transform);
        }
    }
}

glib::wrapper! {
    pub struct IndexSlideLayout(ObjectSubclass<index_slide_layout::IndexSlideLayout>)
        @extends gtk::LayoutManager;
}

impl IndexSlideLayout {
    fn new() -> Self {
        glib::Object::new()
    }

    fn set_slide(&self, slide: f64) {
        let slide = index_slide_t(slide);
        let imp = self.imp();
        if (imp.slide.get() - slide).abs() < 0.001 {
            return;
        }
        imp.slide.set(slide);
        self.layout_changed();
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
            MdBlock::Quote(inner) => collect_entries(inner, out),
            MdBlock::List { items, .. } => {
                for item in items {
                    collect_entries(item, out);
                }
            }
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
    slide: IndexSlideLayout,
    list: gtk::ListBox,
    empty: gtk::Label,
    scrolled: gtk::ScrolledWindow,
    entries: Rc<RefCell<Vec<IndexEntry>>>,
    followed: Rc<Cell<Option<u32>>>,
    jump: Rc<RefCell<Option<Rc<dyn Fn(u32)>>>>,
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
        let slide = IndexSlideLayout::new();
        let host = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        host.set_overflow(gtk::Overflow::Hidden);
        host.set_hexpand(false);
        host.set_vexpand(true);
        host.set_size_request(INDEX_WIDTH, -1);
        host.set_layout_manager(Some(slide.clone()));
        host.append(&inner);
        let index = Self {
            host,
            slide,
            list,
            empty,
            scrolled,
            entries: Rc::new(RefCell::new(Vec::new())),
            followed: Rc::new(Cell::new(None)),
            jump: Rc::new(RefCell::new(None)),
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
        index
    }

    #[must_use]
    pub fn widget(&self) -> &gtk::Box {
        &self.host
    }

    /// Slide with the Tools overlay spring. Column width is committed only at
    /// rest so markdown wrap does not run every frame.
    pub fn apply_tools_progress(&self, progress: f64, allowed: bool) {
        if !allowed || !index_column_visible(progress) {
            self.host.set_visible(false);
            self.slide.set_slide(0.0);
            self.host.set_size_request(INDEX_WIDTH, -1);
            return;
        }
        self.host.set_visible(true);
        self.host.set_size_request(INDEX_WIDTH, -1);
        self.slide.set_slide(progress);
    }

    pub fn connect_jump<F: Fn(u32) + 'static>(&self, f: F) {
        *self.jump.borrow_mut() = Some(Rc::new(f));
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
    }
}
