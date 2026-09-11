//! Tools overlay slide: inset remaining content, or translate Before|After.

use std::cell::Cell;

use gtk::glib;
use gtk::graphene;
use gtk::gsk;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::pane;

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
            if self.inset.get() {
                let inset = pane::tools_empty_inset(self.layout_progress.get(), width);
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
            let mut x = pane::tools_preview_slide_x(self.layout_progress.get(), width);
            if widget.direction() == gtk::TextDirection::Rtl {
                x = -x;
            }
            let transform = if x.abs() < 0.5 {
                None
            } else {
                Some(gsk::Transform::new().translate(&graphene::Point::new(x as f32, 0.0)))
            };
            child.allocate(width, height, baseline, transform);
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
