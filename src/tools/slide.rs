//! Shared overlay slide: clip a child, then inset, cover-translate, or span-translate.
//!
//! One layout leaf for Tools chrome, Before/After, and the markdown Index.
//! Path: `src/tools/slide.rs` ([files.md](../../kit/rules/files.md) `src/<segment>/<module>`).

use std::cell::Cell;

use adw::prelude::*;
use gtk::glib;
use gtk::graphene;
use gtk::gsk;
use gtk::prelude::WidgetExt;
use gtk::subclass::prelude::*;

use crate::pane;

/// Pixel offset for a span slide (progress 0 idle, 1 fully off).
#[must_use]
pub fn span_slide_x(progress: f64, span: i32) -> f64 {
    -progress.clamp(0.0, 1.0) * f64::from(span.max(0))
}

/// LTR origin of the remainder pane beside a span column.
#[must_use]
pub fn span_row_fill_x(progress: f64, span: i32) -> f64 {
    f64::from(span.max(0)) + span_slide_x(progress, span)
}

/// Remainder width. Live frames keep `host - span`; rest-off is full host.
#[must_use]
pub fn span_row_fill_width(host: i32, span: i32, column_visible: bool) -> i32 {
    if column_visible {
        (host - span.max(0)).max(1)
    } else {
        host.max(1)
    }
}

/// Column still occupies the row (adjacent to the remainder). Rest-off parks it
/// off-screen instead of unmapping, so the remainder can expand in the same
/// allocate (unmap-then-resize leaves a one-frame hole).
#[must_use]
pub fn span_row_in_flow(progress: f64) -> bool {
    progress.clamp(0.0, 1.0) < 0.999
}

fn slide_transform(x: f64) -> Option<gsk::Transform> {
    if x.abs() < 0.5 {
        None
    } else {
        Some(gsk::Transform::new().translate(&graphene::Point::new(x as f32, 0.0)))
    }
}

mod preview_slide_layout {
    use super::*;

    #[derive(Default)]
    pub struct PreviewSlideLayout {
        pub progress: Cell<f64>,
        /// Empty StatusPage: shrink the child into the remaining overlay space
        /// so its contents recenter. Before|After uses a full-width translate.
        pub inset: Cell<bool>,
        /// When false, allocate only at rest (0 / 1 / 2) so SourceView wrap
        /// does not reflow every spring frame.
        pub live: Cell<bool>,
        pub layout_progress: Cell<f64>,
        /// When > 0, translate by [`span_slide_x`] instead of half-content cover.
        pub span: Cell<i32>,
        /// Two children: span column then remainder (Index + Preview).
        pub row: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PreviewSlideLayout {
        const NAME: &'static str = "GitManagerPreviewSlideLayout";
        type Type = super::PreviewSlideLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for PreviewSlideLayout {}

    impl LayoutManagerImpl for PreviewSlideLayout {
        fn measure(
            &self,
            widget: &gtk::Widget,
            orientation: gtk::Orientation,
            for_size: i32,
        ) -> (i32, i32, i32, i32) {
            if self.row.get() {
                return measure_row(widget, orientation, for_size);
            }
            widget
                .first_child()
                .map(|child| child.measure(orientation, for_size))
                .unwrap_or((0, 0, -1, -1))
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, baseline: i32) {
            if self.row.get() {
                self.allocate_row(widget, width, height, baseline);
                return;
            }
            let Some(child) = widget.first_child() else {
                return;
            };
            if !child.should_layout() {
                return;
            }
            let progress = self.layout_progress.get();
            if self.inset.get() {
                let inset = pane::tools_empty_inset(progress, width);
                let child_w = (width - inset).max(1);
                let x = if widget.direction() == gtk::TextDirection::Rtl {
                    f64::from(inset)
                } else {
                    0.0
                };
                child.allocate(child_w, height, baseline, slide_transform(x));
                return;
            }
            let span = self.span.get();
            let mut x = if span > 0 {
                span_slide_x(progress, span)
            } else {
                pane::tools_preview_slide_x(progress, width)
            };
            if widget.direction() == gtk::TextDirection::Rtl {
                x = -x;
            }
            let child_w = if span > 0 { span.max(width) } else { width };
            child.allocate(child_w, height, baseline, slide_transform(x));
        }
    }

    fn measure_row(
        widget: &gtk::Widget,
        orientation: gtk::Orientation,
        for_size: i32,
    ) -> (i32, i32, i32, i32) {
        let mut min = 0;
        let mut nat = 0;
        let mut child = widget.first_child();
        let horizontal = orientation == gtk::Orientation::Horizontal;
        while let Some(node) = child {
            let next = node.next_sibling();
            if node.should_layout() {
                let (cmin, cnat, _, _) = node.measure(orientation, for_size);
                if horizontal {
                    min += cmin;
                    nat += cnat;
                } else {
                    min = min.max(cmin);
                    nat = nat.max(cnat);
                }
            }
            child = next;
        }
        (min, nat, -1, -1)
    }

    impl PreviewSlideLayout {
        fn allocate_row(&self, widget: &gtk::Widget, width: i32, height: i32, baseline: i32) {
            let mut col = None;
            let mut fill = None;
            let mut child = widget.first_child();
            while let Some(node) = child {
                let next = node.next_sibling();
                if node.should_layout() {
                    if col.is_none() {
                        col = Some(node);
                    } else if fill.is_none() {
                        fill = Some(node);
                    }
                }
                child = next;
            }
            let (col, fill) = match (col, fill) {
                (Some(col), Some(fill)) => (Some(col), fill),
                (Some(only), None) | (None, Some(only)) => (None, only),
                (None, None) => return,
            };
            if let Some(col) = col {
                let span = self.span.get().max(1);
                let progress = self.layout_progress.get();
                let in_flow = span_row_in_flow(progress);
                let mut col_x = span_slide_x(progress, span);
                let mut fill_x = if in_flow {
                    span_row_fill_x(progress, span)
                } else {
                    0.0
                };
                let fill_w = span_row_fill_width(width, span, in_flow);
                if widget.direction() == gtk::TextDirection::Rtl {
                    col_x = f64::from(width) - col_x - f64::from(span);
                    fill_x = f64::from(width) - fill_x - f64::from(fill_w);
                }
                col.allocate(span, height, baseline, slide_transform(col_x));
                fill.allocate(fill_w, height, baseline, slide_transform(fill_x));
                return;
            }
            fill.allocate(width.max(1), height, baseline, None);
        }
    }
}

glib::wrapper! {
    pub struct PreviewSlideLayout(ObjectSubclass<preview_slide_layout::PreviewSlideLayout>)
        @extends gtk::LayoutManager;
}

impl PreviewSlideLayout {
    pub(crate) fn new() -> Self {
        let layout: Self = glib::Object::new();
        layout.imp().live.set(true);
        layout
    }

    pub(crate) fn inset() -> Self {
        let layout = Self::new();
        layout.imp().inset.set(true);
        layout
    }

    /// Translate a fixed-width column (Index). Progress 0–1 maps idle → fully off.
    pub(crate) fn span(px: i32) -> Self {
        let layout = Self::new();
        layout.imp().span.set(px.max(1));
        layout
    }

    /// Span column plus remainder: both translate; remainder width commits at rest.
    pub(crate) fn row(px: i32) -> Self {
        let layout = Self::span(px);
        layout.imp().row.set(true);
        layout
    }

    pub(crate) fn set_progress(&self, progress: f64) {
        let progress = progress.clamp(0.0, pane::TOOLS_SLIDE_FULL);
        let imp = self.imp();
        if pane::tools_preview_slide_settled(imp.progress.get(), progress) {
            return;
        }
        imp.progress.set(progress);
        if imp.live.get() || pane::tools_slide_progress_is_rest(progress) {
            imp.layout_progress.set(progress);
            self.layout_changed();
        }
    }
}

/// Overlay spring used by Tools open/close and cover (clamped, no overshoot).
#[must_use]
pub fn overlay_spring_params() -> adw::SpringParams {
    adw::SpringParams::new(
        pane::TOOLS_SLIDE_DAMPING_RATIO,
        pane::TOOLS_SLIDE_MASS,
        pane::TOOLS_SLIDE_STIFFNESS,
    )
}

/// Clamped overlay spring. `target` receives progress each frame.
#[must_use]
pub fn overlay_spring(
    clock: &impl glib::object::IsA<gtk::Widget>,
    from: f64,
    to: f64,
    target: adw::CallbackAnimationTarget,
) -> adw::SpringAnimation {
    let anim = adw::SpringAnimation::new(clock, from, to, overlay_spring_params(), target);
    anim.set_clamp(true);
    anim
}

pub(crate) fn wrap_preview_idle(
    page: &impl glib::object::IsA<gtk::Widget>,
    layout: &PreviewSlideLayout,
) -> gtk::Box {
    let clip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    clip.set_overflow(gtk::Overflow::Hidden);
    clip.set_hexpand(true);
    clip.set_vexpand(true);
    clip.set_layout_manager(Some(layout.clone()));
    page.set_hexpand(true);
    page.set_vexpand(true);
    page.set_parent(&clip);
    clip
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn span_slide_x_tracks_progress() {
        assert!((span_slide_x(0.0, 192) - 0.0).abs() < 1e-9);
        assert!((span_slide_x(1.0, 192) + 192.0).abs() < 1e-9);
        assert!((span_slide_x(2.0, 192) + 192.0).abs() < 1e-9);
        assert!((span_slide_x(0.5, 192) + 96.0).abs() < 1e-9);
    }

    #[test]
    fn span_row_fill_tracks_column() {
        assert!((span_row_fill_x(0.0, 192) - 192.0).abs() < 1e-9);
        assert!((span_row_fill_x(1.0, 192) - 0.0).abs() < 1e-9);
        assert!((span_row_fill_x(0.5, 192) - 96.0).abs() < 1e-9);
        assert_eq!(span_row_fill_width(800, 192, true), 608);
        assert_eq!(span_row_fill_width(800, 192, false), 800);
        assert!(span_row_in_flow(0.0));
        assert!(span_row_in_flow(0.5));
        assert!(span_row_in_flow(0.998));
        assert!(!span_row_in_flow(0.999));
        assert!(!span_row_in_flow(1.0));
        assert!(!span_row_in_flow(2.0));
        assert_eq!(span_row_fill_width(800, 192, span_row_in_flow(0.5)), 608);
        assert_eq!(span_row_fill_width(800, 192, span_row_in_flow(1.0)), 800);
    }
}
