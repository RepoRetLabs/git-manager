//! Markdown Viewer/Editor split layout (not WebKit).

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::pane;

/// Markdown file header mode: Viewer, Split (Viewer+Editor), or Editor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MdViewMode {
    Preview,
    Split,
    Editor,
}

/// Opening markdown keeps Split stored; Tools overlay covers it as Viewer.
#[must_use]
pub(crate) fn md_open_covers_as_preview(tools_overlay: bool) -> bool {
    tools_overlay
}

/// A file keeps the mode the user left it in. A new file uses the last choice.
#[must_use]
pub(crate) fn md_view_persisted(stored: Option<MdViewMode>, session: MdViewMode) -> MdViewMode {
    stored.unwrap_or(session)
}

/// Preview and Editor keep both panes mapped at full width so scroll can follow.
/// Covering Preview is not this helper: `set_covering_split_view` stacks full
/// so Viewer is not a visible Split column.
#[must_use]
pub(crate) fn md_split_stack_full(mode: MdViewMode, covering_split: bool) -> bool {
    !covering_split && matches!(mode, MdViewMode::Preview | MdViewMode::Editor)
}

/// Tools covering Viewer: full-width stack, not half/half Split geometry.
#[must_use]
pub(crate) fn md_covering_preview_full_width(
    covering_split: bool,
    covering_editor_front: bool,
) -> bool {
    covering_split && !covering_editor_front
}

/// Split half-width used to park Viewer while Editor tucks underneath.
#[must_use]
pub(crate) fn md_split_half_width(width: i32) -> i32 {
    (width / 2).max(1)
}

/// Editor origin in a Split host. Progress 0 is beside Viewer; 1 tucks fully under it.
#[must_use]
pub(crate) fn md_split_editor_x(progress: f64, width: i32) -> i32 {
    let half = md_split_half_width(width);
    let slide = (progress.clamp(0.0, 1.0) * f64::from(half)).round() as i32;
    (half - slide).max(0)
}

mod md_split_layout {
    use std::cell::Cell;

    use gtk::glib;
    use gtk::graphene;
    use gtk::gsk;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use super::md_split_editor_x;
    use super::md_split_half_width;

    #[derive(Default)]
    pub struct MdSplitLayout {
        pub progress: Cell<f64>,
        pub stack_full: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for MdSplitLayout {
        const NAME: &'static str = "GitManagerMdSplitLayout";
        type Type = super::MdSplitLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for MdSplitLayout {}

    impl LayoutManagerImpl for MdSplitLayout {
        fn measure(
            &self,
            widget: &gtk::Widget,
            orientation: gtk::Orientation,
            for_size: i32,
        ) -> (i32, i32, i32, i32) {
            let mut min = 0;
            let mut nat = 0;
            let mut child = widget.first_child();
            while let Some(widget) = child {
                let next = widget.next_sibling();
                if widget.should_layout() {
                    let (cmin, cnat, _, _) = widget.measure(orientation, for_size);
                    min = min.max(cmin);
                    nat = nat.max(cnat);
                }
                child = next;
            }
            (min, nat, -1, -1)
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, baseline: i32) {
            let mut editor = None;
            let mut preview = None;
            let mut child = widget.first_child();
            while let Some(node) = child {
                let next = node.next_sibling();
                if node.should_layout() {
                    if node.has_css_class("md-split-editor") {
                        editor = Some(node);
                    } else if node.has_css_class("md-split-preview") {
                        preview = Some(node);
                    }
                }
                child = next;
            }
            let rtl = widget.direction() == gtk::TextDirection::Rtl;
            match (editor, preview) {
                (Some(only), None) | (None, Some(only)) => {
                    only.allocate(width, height, baseline, None);
                }
                (Some(editor), Some(preview)) => {
                    if self.stack_full.get() {
                        preview.allocate(width, height, baseline, None);
                        editor.allocate(width, height, baseline, None);
                        return;
                    }
                    let half = md_split_half_width(width);
                    let progress = self.progress.get();
                    let editor_x = md_split_editor_x(progress, width);
                    if rtl {
                        let preview_x = (width - half) as f32;
                        let editor_pos = (width - half - editor_x) as f32;
                        let p_t =
                            gsk::Transform::new().translate(&graphene::Point::new(preview_x, 0.0));
                        preview.allocate(half, height, baseline, Some(p_t));
                        let e_t =
                            gsk::Transform::new().translate(&graphene::Point::new(editor_pos, 0.0));
                        editor.allocate(half, height, baseline, Some(e_t));
                    } else {
                        preview.allocate(half, height, baseline, None);
                        let x = editor_x as f32;
                        let transform = if x.abs() < 0.5 {
                            None
                        } else {
                            Some(gsk::Transform::new().translate(&graphene::Point::new(x, 0.0)))
                        };
                        editor.allocate(half, height, baseline, transform);
                    }
                }
                (None, None) => {}
            }
        }
    }
}

glib::wrapper! {
    pub struct MdSplitLayout(ObjectSubclass<md_split_layout::MdSplitLayout>)
        @extends gtk::LayoutManager;
}

impl MdSplitLayout {
    pub(crate) fn new() -> Self {
        glib::Object::new()
    }

    pub(crate) fn set_stack_full(&self, stack: bool) {
        let imp = self.imp();
        if imp.stack_full.get() == stack {
            return;
        }
        imp.stack_full.set(stack);
        self.layout_changed();
    }

    #[must_use]
    pub(crate) fn stack_full(&self) -> bool {
        self.imp().stack_full.get()
    }

    pub(crate) fn set_progress(&self, progress: f64) {
        let progress = progress.clamp(0.0, pane::TOOLS_SLIDE_FULL);
        let imp = self.imp();
        if pane::tools_preview_slide_settled(imp.progress.get(), progress) {
            return;
        }
        imp.progress.set(progress);
        self.layout_changed();
    }
}
