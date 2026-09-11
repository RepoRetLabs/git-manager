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
            if self.inset.get() {
                let inset = pane::tools_empty_inset(progress, width);
                let child_w = (width - inset).max(1);
                let x = if widget.direction() == gtk::TextDirection::Rtl {
                    inset as f32
                } else {
                    0.0
                };
                let transform = if x.abs() < 0.5 {
                    None
                } else {
                    Some(gsk::Transform::new().translate(&graphene::Point::new(x, 0.0)))
                };
                child.allocate(child_w, height, baseline, transform);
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
            let transform = if x.abs() < 0.5 {
                None
            } else {
                Some(gsk::Transform::new().translate(&graphene::Point::new(x as f32, 0.0)))
            };
            let child_w = if span > 0 { span.max(width) } else { width };
            child.allocate(child_w, height, baseline, transform);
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
}
