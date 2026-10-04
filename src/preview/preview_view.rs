//! Before/After preview view: custom line gutter and hunk-separator paint.

use std::cell::{Cell, RefCell};

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sourceview5::subclass::prelude::*;

use crate::line_gutter::{HunkChoiceMarks, VisibleLineNumbers};

/// Two 1px rules with 3px between them.
pub(crate) const HUNK_RULE_PX: i32 = 5;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct PreviewDiffView {
        pub hunk_ends: RefCell<Vec<usize>>,
        pub gap_px: Cell<i32>,
        pub change_only: Cell<bool>,
        pub line_numbers: RefCell<Option<VisibleLineNumbers>>,
        pub choice_marks: RefCell<Option<HunkChoiceMarks>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PreviewDiffView {
        const NAME: &'static str = "GitManagerPreviewDiffView";
        type Type = super::PreviewDiffView;
        type ParentType = sourceview5::View;
    }

    impl ObjectImpl for PreviewDiffView {}

    impl WidgetImpl for PreviewDiffView {}

    impl TextViewImpl for PreviewDiffView {
        fn snapshot_layer(&self, layer: gtk::TextViewLayer, snapshot: gtk::Snapshot) {
            self.parent_snapshot_layer(layer, snapshot.clone());
            if layer != gtk::TextViewLayer::AboveText {
                return;
            }
            self.paint_hunk_separators(&snapshot);
        }
    }

    impl ViewImpl for PreviewDiffView {}

    impl PreviewDiffView {
        fn paint_hunk_separators(&self, snapshot: &gtk::Snapshot) {
            let change_only = self.change_only.get();
            let gap = self.gap_px.get();
            if !change_only || gap <= 0 {
                return;
            }
            let view = self.obj();
            let buffer = view.buffer();
            let vis = view.visible_rect();
            let x = vis.x() as f32;
            let w = vis.width().max(1) as f32;
            let color = view.color().with_alpha(0.32);
            let row = (gap - HUNK_RULE_PX) / 2;
            // GTK 4.18 snapshot_layer is already translated by -xoffset/-yoffset.
            for &line in self.hunk_ends.borrow().iter() {
                let Some(iter) = buffer.iter_at_line(line as i32) else {
                    continue;
                };
                let (y, height) = view.line_yrange(&iter);
                if height <= gap {
                    continue;
                }
                let gap_top = y + height - gap;
                let y1 = (gap_top + row) as f32;
                let y2 = y1 + (HUNK_RULE_PX - 1) as f32;
                snapshot.append_color(&color, &gtk::graphene::Rect::new(x, y1, w, 1.0));
                snapshot.append_color(&color, &gtk::graphene::Rect::new(x, y2, w, 1.0));
            }
        }
    }
}

glib::wrapper! {
    pub struct PreviewDiffView(ObjectSubclass<imp::PreviewDiffView>)
        @extends sourceview5::View, gtk::TextView, gtk::Widget,
        @implements gtk::Accessible, gtk::AccessibleText, gtk::Buildable, gtk::ConstraintTarget, gtk::Scrollable;
}

impl PreviewDiffView {
    pub fn new(buffer: &sourceview5::Buffer) -> Self {
        let view: Self = glib::Object::builder()
            .property("buffer", buffer)
            .property("editable", false)
            .property("monospace", true)
            .property("show-line-numbers", false)
            .property("highlight-current-line", false)
            .property("wrap-mode", gtk::WrapMode::WordChar)
            .property("cursor-visible", false)
            .property("enable-snippets", false)
            .property("left-margin", 8)
            .property("right-margin", 8)
            .property("top-margin", 8)
            .property("bottom-margin", 8)
            .build();
        view.add_css_class("repo-editor");
        let renderer = crate::line_gutter::install(view.upcast_ref());
        view.imp().line_numbers.replace(Some(renderer));
        let choices = crate::line_gutter::install_choice_marks(view.upcast_ref());
        view.imp().choice_marks.replace(Some(choices));
        view
    }

    /// `+` kept and `-` excluded. An empty list hides the column.
    pub fn set_hunk_choice_marks(&self, marks: &[Option<crate::git::HunkLineSign>]) {
        let mapped = marks
            .iter()
            .map(|sign| {
                sign.map(|sign| match sign {
                    crate::git::HunkLineSign::Kept => crate::line_gutter::LineChoice::Kept,
                    crate::git::HunkLineSign::Excluded => crate::line_gutter::LineChoice::Excluded,
                })
            })
            .collect();
        let renderer = self.imp().choice_marks.borrow();
        let Some(renderer) = renderer.as_ref() else {
            return;
        };
        renderer.set_marks(mapped);
    }

    /// Accent behind line numbers for the commit written first. Empty clears it.
    pub fn set_merge_order_lines(&self, lines: &[bool]) {
        let renderer = self.imp().line_numbers.borrow();
        let Some(renderer) = renderer.as_ref() else {
            return;
        };
        renderer.set_merge_order_lines(lines);
    }

    pub fn set_hunk_separators(&self, change_only: bool, ends: &[usize], gap_px: i32) {
        let imp = self.imp();
        imp.change_only.set(change_only);
        imp.gap_px.set(gap_px);
        imp.hunk_ends.replace(ends.to_vec());
        self.queue_draw();
    }

    pub fn set_show_line_numbers_visible(&self, visible: bool) {
        if let Some(renderer) = self.imp().line_numbers.borrow().as_ref() {
            renderer.set_visible(visible);
            renderer.queue_resize();
        }
    }
}
