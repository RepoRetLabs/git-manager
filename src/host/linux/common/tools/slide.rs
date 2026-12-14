//! Shared overlay slide: clip a child, then inset, cover-translate, or span-translate.
//!
//! One layout leaf for Tools chrome, Before/After, and the markdown Index.
//! Path: `src/host/linux/common/tools/slide.rs` ([files.md](../../../../../kit/rules/files.md)).

use std::cell::Cell;
use std::rc::Rc;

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

/// Remainder width: `host` minus the remaining Index gutter (`span * (1 - t)`).
#[must_use]
pub fn span_row_fill_width(host: i32, span: i32, progress: f64) -> i32 {
    (host - span_row_fill_x(progress, span).round() as i32).max(1)
}

/// Column still occupies the row (adjacent to the remainder). Rest-off parks it
/// off-screen instead of unmapping, so the remainder can expand in the same
/// allocate (unmap-then-resize leaves a one-frame hole).
#[must_use]
pub fn span_row_in_flow(progress: f64) -> bool {
    progress.clamp(0.0, 1.0) < 0.999
}

/// Preview left edge beside an overlay Index (tracks [`span_row_fill_x`]).
#[cfg(test)]
#[must_use]
pub fn index_overlay_gutter(allowed: bool, progress: f64, span: i32) -> i32 {
    if !allowed {
        0
    } else {
        span_row_fill_x(progress, span).round() as i32
    }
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
        /// so its contents recenter. Before|After uses a full-width translate
        /// unless [`Self::wide`] is true.
        pub inset: Cell<bool>,
        /// Wide window room: every content page insets by [`Self::clamp_px`].
        pub wide: Cell<bool>,
        /// Wide two-file compare: inset by one third of the host, with Tools.
        pub pair: Cell<bool>,
        /// Document column width in logical pixels (`MD_PREVIEW_CLAMP_PT`).
        pub clamp_px: Cell<i32>,
        /// When false, allocate only at rest (0 / 1 / 2) so SourceView wrap
        /// does not reflow every spring frame.
        pub live: Cell<bool>,
        pub layout_progress: Cell<f64>,
        /// When > 0, translate by [`span_slide_x`] instead of half-content cover.
        pub span: Cell<i32>,
        /// One child: remainder beside a span column (markdown Preview).
        pub fill: Cell<bool>,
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
            let progress = self.layout_progress.get();
            let span = self.span.get();
            if span == 0 {
                let deployed = pane::tools_deployed_width(
                    width,
                    self.clamp_px.get(),
                    self.wide.get(),
                    self.pair.get(),
                );
                if self.inset.get() || self.wide.get() {
                    let inset = pane::tools_empty_inset(progress, width, deployed);
                    let remain = (width - inset).max(0);
                    // A 1px strip is thinner than the header margins and allocates at a negative width.
                    let child_w = if pane::tools_column_below_header(remain) {
                        0
                    } else {
                        remain
                    };
                    let x = if widget.direction() == gtk::TextDirection::Rtl {
                        f64::from(inset)
                    } else {
                        0.0
                    };
                    child.allocate(child_w, height, baseline, slide_transform(x));
                    return;
                }
                let mut x = pane::tools_preview_slide_x(progress, width, deployed);
                if widget.direction() == gtk::TextDirection::Rtl {
                    x = -x;
                }
                child.allocate(width, height, baseline, slide_transform(x));
                return;
            }
            if self.fill.get() {
                let mut x = span_row_fill_x(progress, span);
                let child_w = span_row_fill_width(width, span, progress);
                if widget.direction() == gtk::TextDirection::Rtl {
                    x = f64::from(width) - x - f64::from(child_w);
                }
                child.allocate(child_w, height, baseline, slide_transform(x));
                return;
            }
            let mut x = span_slide_x(progress, span);
            if widget.direction() == gtk::TextDirection::Rtl {
                x = -x;
            }
            let child_w = span.max(width);
            child.allocate(child_w, height, baseline, slide_transform(x));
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

    /// Pixels left for the document after this Tools inset.
    #[must_use]
    pub(crate) fn document_remain_px(&self, content_width: i32, progress: f64) -> i32 {
        if content_width <= 0 {
            return 0;
        }
        let imp = self.imp();
        if imp.span.get() != 0 || !(imp.inset.get() || imp.wide.get()) {
            return content_width;
        }
        let deployed = pane::tools_deployed_width(
            content_width,
            imp.clamp_px.get(),
            imp.wide.get(),
            imp.pair.get(),
        );
        let inset = pane::tools_empty_inset(progress, content_width, deployed);
        (content_width - inset).max(0)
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

    /// Remainder beside a span column: width and origin track the Index gutter.
    pub(crate) fn fill_span(px: i32) -> Self {
        let layout = Self::span(px);
        layout.imp().fill.set(true);
        layout
    }

    pub(crate) fn set_wide_column(&self, wide: bool, clamp_px: i32) {
        let imp = self.imp();
        let changed = imp.wide.replace(wide) != wide || imp.clamp_px.replace(clamp_px) != clamp_px;
        if changed {
            self.layout_changed();
        }
    }

    /// A wide Files document shares the host in thirds. Other pages stay on the column cap.
    pub(crate) fn set_pair_thirds(&self, pair: bool) {
        if self.imp().pair.replace(pair) != pair {
            self.layout_changed();
        }
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn progress(&self) -> f64 {
        self.imp().progress.get()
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

mod wrap_width_hold {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::*;

    #[derive(Default)]
    pub struct WrapWidthHold {
        /// Pinned child width. 0 follows the parent allocation.
        pub hold: Cell<i32>,
        /// Last width the child was given while not pinned.
        pub last: Cell<i32>,
        /// Pin started before a width existed. The next allocate keeps that width.
        pub capture: Cell<bool>,
        vert_for: Cell<i32>,
        vert: Cell<(i32, i32, i32, i32)>,
        vert_ok: Cell<bool>,
        horz_for: Cell<i32>,
        horz: Cell<(i32, i32, i32, i32)>,
        horz_ok: Cell<bool>,
        /// Runs before a real width change reaches the child. Preview uses it
        /// to keep only the on-screen blocks in the layout.
        pub on_width: RefCell<Option<Rc<dyn Fn(i32)>>>,
    }

    impl WrapWidthHold {
        pub(super) fn clear_cache(&self) {
            self.vert_ok.set(false);
            self.horz_ok.set(false);
        }

        fn cached(
            &self,
            orientation: gtk::Orientation,
            for_size: i32,
        ) -> Option<(i32, i32, i32, i32)> {
            if orientation == gtk::Orientation::Vertical
                && self.vert_ok.get()
                && self.vert_for.get() == for_size
            {
                return Some(self.vert.get());
            }
            if orientation == gtk::Orientation::Horizontal
                && self.horz_ok.get()
                && self.horz_for.get() == for_size
            {
                return Some(self.horz.get());
            }
            None
        }

        fn store(
            &self,
            orientation: gtk::Orientation,
            for_size: i32,
            measured: (i32, i32, i32, i32),
        ) {
            if orientation == gtk::Orientation::Vertical {
                self.vert_for.set(for_size);
                self.vert.set(measured);
                self.vert_ok.set(true);
            } else {
                self.horz_for.set(for_size);
                self.horz.set(measured);
                self.horz_ok.set(true);
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for WrapWidthHold {
        const NAME: &'static str = "GitManagerWrapWidthHold";
        type Type = super::WrapWidthHold;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for WrapWidthHold {}

    impl LayoutManagerImpl for WrapWidthHold {
        fn measure(
            &self,
            widget: &gtk::Widget,
            orientation: gtk::Orientation,
            for_size: i32,
        ) -> (i32, i32, i32, i32) {
            let Some(child) = widget.first_child() else {
                return (0, 0, -1, -1);
            };
            // A vertical measure at the new width is what rewraps a SourceView.
            // While pinned, measure once at the held width and reuse that.
            let pinned = self.hold.get() > 0;
            let for_size = if pinned && orientation == gtk::Orientation::Vertical {
                self.hold.get()
            } else {
                for_size
            };
            let hit = if pinned {
                self.cached(orientation, for_size)
            } else {
                None
            };
            if let Some(hit) = hit {
                return hit;
            }
            let measured = child.measure(orientation, for_size);
            if pinned {
                self.store(orientation, for_size, measured);
            }
            measured
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, baseline: i32) {
            let Some(child) = widget.first_child() else {
                return;
            };
            if !child.should_layout() {
                return;
            }
            if self.capture.get() && self.hold.get() <= 0 && width > 0 {
                self.capture.set(false);
                self.hold.set(width);
                self.clear_cache();
            }
            let hold = self.hold.get();
            let child_w = if hold > 0 { hold } else { width };
            if hold == 0 && width > 0 && self.last.get() > 0 && width != self.last.get() {
                let hook = self.on_width.borrow().clone();
                if let Some(hook) = hook {
                    hook(width);
                }
            }
            if hold == 0 && width > 0 {
                self.last.set(width);
            }
            child.allocate(child_w, height, baseline, None);
        }
    }
}

glib::wrapper! {
    pub struct WrapWidthHold(ObjectSubclass<wrap_width_hold::WrapWidthHold>)
        @extends gtk::LayoutManager;
}

impl WrapWidthHold {
    pub(crate) fn new() -> Self {
        glib::Object::new()
    }

    /// Keep the width from the last unpinned allocate.
    /// A pin with no width yet captures the next allocate for the whole motion.
    pub(crate) fn pin(&self) {
        let imp = self.imp();
        if imp.hold.get() > 0 {
            return;
        }
        let width = imp.last.get();
        if width <= 0 {
            imp.capture.set(true);
            return;
        }
        imp.capture.set(false);
        imp.hold.set(width);
        self.layout_changed();
    }

    pub(crate) fn unpin(&self) {
        let imp = self.imp();
        imp.capture.set(false);
        imp.clear_cache();
        if imp.hold.replace(0) > 0 {
            self.layout_changed();
        }
    }

    /// Called when the child is about to receive a new width.
    pub(crate) fn on_width(&self, f: impl Fn(i32) + 'static) {
        *self.imp().on_width.borrow_mut() = Some(Rc::new(f));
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
        assert_eq!(span_row_fill_width(800, 192, 0.0), 608);
        assert_eq!(span_row_fill_width(800, 192, 0.5), 704);
        assert_eq!(span_row_fill_width(800, 192, 1.0), 800);
        assert_eq!(span_row_fill_width(800, 192, 2.0), 800);
        assert!(span_row_in_flow(0.0));
        assert!(span_row_in_flow(0.5));
        assert!(span_row_in_flow(0.998));
        assert!(!span_row_in_flow(0.999));
        assert!(!span_row_in_flow(1.0));
        assert!(!span_row_in_flow(2.0));
        assert_eq!(index_overlay_gutter(true, 0.0, 192), 192);
        assert_eq!(index_overlay_gutter(true, 0.5, 192), 96);
        assert_eq!(index_overlay_gutter(true, 1.0, 192), 0);
        assert_eq!(index_overlay_gutter(false, 0.0, 192), 0);
    }
}
