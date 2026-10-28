//! Markdown Viewer/Editor split layout (not WebKit).

use std::path::PathBuf;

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

/// Every markdown file uses this one mode. A path does not get its own.
#[must_use]
pub(crate) fn md_view_shared(chosen: MdViewMode) -> MdViewMode {
    chosen
}

/// Preview and Editor keep both panes mapped at full width so scroll can follow.
/// A Tools cover stays on the half-width stack so the visible pane is not under the overlay.
#[must_use]
pub(crate) fn md_split_stack_full(mode: MdViewMode, covering_split: bool) -> bool {
    !covering_split && matches!(mode, MdViewMode::Preview | MdViewMode::Editor)
}

/// Split half-width used to park Viewer while Editor tucks underneath.
#[must_use]
pub(crate) fn md_split_half_width(width: i32) -> i32 {
    (width / 2).max(1)
}

/// Where the two compare columns sit during a swap.
/// Progress 0 leaves each column in its own half. Progress 1 places each in the other half.
#[must_use]
pub(crate) fn duo_swap_origins(progress: f64, width: i32) -> (i32, i32) {
    let half = md_split_half_width(width);
    let travel = (progress.clamp(0.0, 1.0) * f64::from(half)).round() as i32;
    let travel = travel.min(half);
    (travel, half - travel)
}

/// Exchange the two open paths. The left path becomes the right path.
#[must_use]
pub(crate) fn duo_swap_paths(
    left: &std::path::Path,
    right: &std::path::Path,
) -> (PathBuf, PathBuf) {
    (right.to_path_buf(), left.to_path_buf())
}

/// File 2 entering from the right edge, or leaving through it.
///
/// Progress 0 is side by side. Progress 1 gives file 1 the full width and parks
/// file 2 on the right edge. Narrow Tools keeps [`md_split_editor_x`] instead.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DuoEnterColumns {
    pub left_w: i32,
    pub right_x: i32,
    pub right_w: i32,
}

/// Preview | Editor hands off to a second file. The preview half stays put.
/// File 2 travels in from the right edge, through the column the editor held.
#[must_use]
pub(crate) fn duo_split_handoff_columns(progress: f64, width: i32) -> DuoEnterColumns {
    let width = width.max(0);
    let half = md_split_half_width(width).min(width);
    let t = progress.clamp(0.0, 1.0);
    let travel = ((t * f64::from(half)).round() as i32).clamp(0, half);
    DuoEnterColumns {
        left_w: half,
        right_x: half.saturating_add(travel).min(width),
        right_w: half,
    }
}

#[must_use]
pub(crate) fn duo_enter_columns(progress: f64, width: i32) -> DuoEnterColumns {
    let width = width.max(0);
    let half = md_split_half_width(width);
    let t = progress.clamp(0.0, 1.0);
    let travel = ((t * f64::from((width - half).max(0))).round() as i32).clamp(0, width);
    let right_x = half.saturating_add(travel).min(width);
    DuoEnterColumns {
        left_w: right_x,
        right_x,
        right_w: half,
    }
}

/// Editor origin in a Split host. Progress 0 is beside Viewer; 1 tucks fully under it.
#[must_use]
pub(crate) fn md_split_editor_x(progress: f64, width: i32) -> i32 {
    let half = md_split_half_width(width);
    let slide = (progress.clamp(0.0, 1.0) * f64::from(half)).round() as i32;
    (half - slide).max(0)
}

/// Editor half in the split host's coordinates.
/// `None` when the half is missing, still the full host, or only a sliver on the seam.
#[must_use]
pub(crate) fn split_editor_rect(
    host_w: i32,
    progress: f64,
    stack_full: bool,
    min_w: i32,
) -> Option<(i32, i32)> {
    if stack_full || host_w <= 1 {
        return None;
    }
    let half = md_split_half_width(host_w);
    if half <= 1 || half >= host_w.saturating_sub(1) {
        return None;
    }
    let x = md_split_editor_x(progress, host_w);
    let right = x.saturating_add(half).min(host_w);
    let left = if x >= half { x } else { half };
    let width = right.saturating_sub(left);
    if width < min_w.max(1) {
        return None;
    }
    Some((left, width))
}

mod md_split_layout {
    use std::cell::Cell;

    use gtk::glib;
    use gtk::graphene;
    use gtk::gsk;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use super::duo_swap_origins;
    use super::md_split_editor_x;
    use super::md_split_half_width;

    #[derive(Default)]
    pub struct MdSplitLayout {
        pub progress: Cell<f64>,
        pub swap: Cell<f64>,
        pub stack_full: Cell<bool>,
        /// File 2 enters and leaves at the right edge. Narrow Tools leaves this false
        /// and keeps the tuck under file 1.
        pub from_right: Cell<bool>,
        /// Preview | Editor keeps file 1 at half width while file 2 enters.
        pub hold_left: Cell<bool>,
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
                    let swap = self.swap.get();
                    if swap > 0.001 {
                        let (left_x, right_x) = duo_swap_origins(swap, width);
                        let (preview_x, editor_x) = if rtl {
                            (width - half - left_x, width - half - right_x)
                        } else {
                            (left_x, right_x)
                        };
                        let place = |widget: &gtk::Widget, x: i32| {
                            let transform = if x.abs() < 1 {
                                None
                            } else {
                                Some(
                                    gsk::Transform::new()
                                        .translate(&graphene::Point::new(x as f32, 0.0)),
                                )
                            };
                            widget.allocate(half, height, baseline, transform);
                        };
                        place(&preview, preview_x);
                        place(&editor, editor_x);
                        return;
                    }
                    let progress = self.progress.get();
                    if self.from_right.get() {
                        let cols = if self.hold_left.get() {
                            super::duo_split_handoff_columns(progress, width)
                        } else {
                            super::duo_enter_columns(progress, width)
                        };
                        if rtl {
                            let file1_x = (width - cols.left_w) as f32;
                            let file2_x = (width - cols.right_x - cols.right_w) as f32;
                            let p_t = gsk::Transform::new()
                                .translate(&graphene::Point::new(file1_x, 0.0));
                            preview.allocate(cols.left_w, height, baseline, Some(p_t));
                            let e_t = gsk::Transform::new()
                                .translate(&graphene::Point::new(file2_x, 0.0));
                            editor.allocate(cols.right_w, height, baseline, Some(e_t));
                        } else {
                            preview.allocate(cols.left_w, height, baseline, None);
                            let x = cols.right_x as f32;
                            let transform = if x.abs() < 0.5 {
                                None
                            } else {
                                Some(gsk::Transform::new().translate(&graphene::Point::new(x, 0.0)))
                            };
                            editor.allocate(cols.right_w, height, baseline, transform);
                        }
                        return;
                    }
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

    pub(crate) fn set_swap(&self, swap: f64) {
        let swap = swap.clamp(0.0, 1.0);
        let imp = self.imp();
        if (imp.swap.get() - swap).abs() < 0.0001 {
            return;
        }
        imp.swap.set(swap);
        self.layout_changed();
    }

    #[must_use]
    pub(crate) fn progress(&self) -> f64 {
        self.imp().progress.get()
    }

    pub(crate) fn set_from_right(&self, from_right: bool) {
        let imp = self.imp();
        if imp.from_right.get() == from_right {
            return;
        }
        imp.from_right.set(from_right);
        self.layout_changed();
    }

    pub(crate) fn set_hold_left(&self, hold: bool) {
        let imp = self.imp();
        if imp.hold_left.get() == hold {
            return;
        }
        imp.hold_left.set(hold);
        self.layout_changed();
    }

    #[must_use]
    pub(crate) fn hold_left(&self) -> bool {
        self.imp().hold_left.get()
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
