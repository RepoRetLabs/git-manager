//! Line-number renderer that skips collapsed (zero-height) rows.

use std::cell::RefCell;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sourceview5::prelude::*;
use sourceview5::subclass::prelude::*;

/// Markup/text used to measure gutter width. At least two digits, like
/// GtkSourceGutterRendererLines.
fn gutter_width_sample(line_count: i32) -> String {
    line_count.max(99).to_string()
}

/// `+` kept, `-` excluded. Drawn beside the line, not inside the commit text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineChoice {
    Kept,
    Excluded,
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct VisibleLineNumbers {
        changed_id: RefCell<Option<glib::SignalHandlerId>>,
        /// Hunk lines whose number cell uses the merge-order accent.
        pub(super) selected: RefCell<Vec<bool>>,
    }

    #[derive(Default)]
    pub struct HunkChoiceMarks {
        pub(super) marks: RefCell<Vec<Option<LineChoice>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for VisibleLineNumbers {
        const NAME: &'static str = "GitManagerVisibleLineNumbers";
        type Type = super::VisibleLineNumbers;
        type ParentType = sourceview5::GutterRenderer;
    }

    impl ObjectImpl for VisibleLineNumbers {}

    impl WidgetImpl for VisibleLineNumbers {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            if orientation == gtk::Orientation::Vertical {
                return (0, 0, -1, -1);
            }
            let renderer = self.obj();
            let line_count = renderer
                .buffer()
                .map(|buf| buf.line_count())
                .unwrap_or(1)
                .max(1);
            let sample = gutter_width_sample(line_count);
            let layout = renderer.create_pango_layout(Some(&sample));
            let (tw, _) = layout.pixel_size();
            let width = tw + renderer.xpad() * 2;
            (width, width, -1, -1)
        }
    }

    impl GutterRendererImpl for VisibleLineNumbers {
        fn change_buffer(&self, old_buffer: Option<&sourceview5::Buffer>) {
            if let Some(id) = self.changed_id.borrow_mut().take() {
                if let Some(old) = old_buffer {
                    old.disconnect(id);
                }
            }
            self.parent_change_buffer(old_buffer);
            let renderer = self.obj();
            if let Some(buf) = renderer.buffer() {
                let weak = renderer.downgrade();
                let id = buf.connect_changed(move |_| {
                    if let Some(r) = weak.upgrade() {
                        r.queue_resize();
                    }
                });
                *self.changed_id.borrow_mut() = Some(id);
            }
            renderer.queue_resize();
        }

        fn snapshot_line(
            &self,
            snapshot: &gtk::Snapshot,
            _lines: &sourceview5::GutterLines,
            line: u32,
        ) {
            let renderer = self.obj();
            let view = renderer.view();
            let buffer = view.buffer();
            let Some(iter) = buffer.iter_at_line(line as i32) else {
                return;
            };
            let (_, height) = view.line_yrange(&iter);
            if height <= 0 {
                return;
            }
            let text = format!("{}", line + 1);
            let layout = renderer.create_pango_layout(Some(&text));
            let (tw, th) = layout.pixel_size();
            let (x, y) = renderer.align_cell(line, tw as f32, th as f32);
            let selected = self
                .selected
                .borrow()
                .get(line as usize)
                .copied()
                .unwrap_or(false);
            if selected {
                let width = renderer.width().max(1) as f32;
                let (rx, ry, rw, rh) = merge_order_fill_rect(y, height as f32, width);
                snapshot.append_color(
                    &merge_order_number_bg(),
                    &gtk::graphene::Rect::new(rx, ry, rw, rh),
                );
            }
            let color = if selected {
                merge_order_number_fg()
            } else {
                line_number_rgba(&view)
            };
            snapshot.save();
            snapshot.translate(&gtk::graphene::Point::new(x, y));
            snapshot.append_layout(&layout, &color);
            snapshot.restore();
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for HunkChoiceMarks {
        const NAME: &'static str = "GitManagerHunkChoiceMarks";
        type Type = super::HunkChoiceMarks;
        type ParentType = sourceview5::GutterRenderer;
    }

    impl ObjectImpl for HunkChoiceMarks {}

    impl WidgetImpl for HunkChoiceMarks {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            if orientation == gtk::Orientation::Vertical {
                return (0, 0, -1, -1);
            }
            let renderer = self.obj();
            let layout = renderer.create_pango_layout(Some("+"));
            let (tw, _) = layout.pixel_size();
            let width = tw + renderer.xpad() * 2;
            (width, width, -1, -1)
        }
    }

    impl GutterRendererImpl for HunkChoiceMarks {
        fn snapshot_line(
            &self,
            snapshot: &gtk::Snapshot,
            _lines: &sourceview5::GutterLines,
            line: u32,
        ) {
            let Some(mark) = self.marks.borrow().get(line as usize).copied().flatten() else {
                return;
            };
            let renderer = self.obj();
            let view = renderer.view();
            let buffer = view.buffer();
            let Some(iter) = buffer.iter_at_line(line as i32) else {
                return;
            };
            let (_, height) = view.line_yrange(&iter);
            if height <= 0 {
                return;
            }
            let text = match mark {
                LineChoice::Kept => "+",
                LineChoice::Excluded => "-",
            };
            let layout = renderer.create_pango_layout(Some(text));
            let (tw, th) = layout.pixel_size();
            let (x, y) = renderer.align_cell(line, tw as f32, th as f32);
            snapshot.save();
            snapshot.translate(&gtk::graphene::Point::new(x, y));
            snapshot.append_layout(&layout, &choice_rgba(mark));
            snapshot.restore();
        }
    }
}

glib::wrapper! {
    pub struct VisibleLineNumbers(ObjectSubclass<imp::VisibleLineNumbers>)
        @extends sourceview5::GutterRenderer, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl VisibleLineNumbers {
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// Accent fill behind line numbers for a merge-order hunk. An empty
    /// list clears it. The commit text and the `+` / `-` column are not painted.
    pub fn set_merge_order_lines(&self, lines: &[bool]) {
        *self.imp().selected.borrow_mut() = lines.to_vec();
        self.queue_draw();
    }
}

/// Background for one line-number cell. `cell_y` is the line top from
/// `align_cell`, not the gutter origin.
pub(crate) fn merge_order_fill_rect(
    cell_y: f32,
    cell_height: f32,
    cell_width: f32,
) -> (f32, f32, f32, f32) {
    (0.0, cell_y, cell_width.max(1.0), cell_height.max(1.0))
}

fn merge_order_number_fg() -> gtk::gdk::RGBA {
    adw::StyleManager::default().accent_color_rgba()
}

fn merge_order_number_bg() -> gtk::gdk::RGBA {
    let mut color = merge_order_number_fg();
    color.set_alpha(0.32);
    color
}

glib::wrapper! {
    pub struct HunkChoiceMarks(ObjectSubclass<imp::HunkChoiceMarks>)
        @extends sourceview5::GutterRenderer, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl HunkChoiceMarks {
    pub fn new() -> Self {
        glib::Object::new()
    }

    pub fn set_marks(&self, marks: Vec<Option<LineChoice>>) {
        let show = marks.iter().any(Option::is_some);
        *self.imp().marks.borrow_mut() = marks;
        self.set_visible(show);
        self.queue_resize();
        self.queue_draw();
    }
}

fn choice_rgba(mark: LineChoice) -> gtk::gdk::RGBA {
    match mark {
        LineChoice::Kept => gtk::gdk::RGBA::new(0.20, 0.62, 0.36, 1.0),
        LineChoice::Excluded => gtk::gdk::RGBA::new(0.78, 0.28, 0.24, 1.0),
    }
}

/// `+` / `-` column between the line numbers and the text. Hidden until a choice exists.
pub fn install_choice_marks(view: &sourceview5::View) -> HunkChoiceMarks {
    let gutter = sourceview5::prelude::ViewExt::gutter(view, gtk::TextWindowType::Left);
    let renderer = HunkChoiceMarks::new();
    renderer.set_xalign(0.5);
    renderer.set_yalign(0.0);
    renderer.set_alignment_mode(sourceview5::GutterRendererAlignmentMode::First);
    renderer.set_xpad(4);
    renderer.set_visible(false);
    gutter.insert(&renderer, -10);
    renderer
}

/// Scheme `line-numbers` ink, so the Files editor and Versions share one gutter.
fn line_number_rgba(view: &sourceview5::View) -> gtk::gdk::RGBA {
    if let Ok(buffer) = view.buffer().downcast::<sourceview5::Buffer>() {
        if let Some(scheme) = buffer.style_scheme() {
            if let Some(style) = scheme.style("line-numbers") {
                if style.is_foreground_set() {
                    if let Some(spec) = style.foreground() {
                        if let Ok(rgba) = gtk::gdk::RGBA::parse(spec.as_str()) {
                            return rgba;
                        }
                    }
                }
            }
        }
    }
    let mut color = view.color();
    color.set_alpha(0.55);
    color
}

/// Remove the built-in line renderer (`GutterRendererLines` is-a Text) and use ours.
pub fn install(view: &sourceview5::View) -> VisibleLineNumbers {
    let gutter = sourceview5::prelude::ViewExt::gutter(view, gtk::TextWindowType::Left);
    let mut child = gutter.first_child();
    while let Some(widget) = child {
        let next = widget.next_sibling();
        if let Some(builtin) = widget.downcast_ref::<sourceview5::GutterRendererText>() {
            gutter.remove(builtin);
        }
        child = next;
    }
    let renderer = VisibleLineNumbers::new();
    renderer.set_xalign(1.0);
    renderer.set_yalign(0.0);
    renderer.set_alignment_mode(sourceview5::GutterRendererAlignmentMode::First);
    renderer.set_xpad(6);
    gutter.insert(&renderer, -30);
    renderer.queue_resize();
    renderer
}

#[cfg(test)]
mod tests {
    use super::{gutter_width_sample, merge_order_fill_rect};

    #[test]
    fn gutter_width_sample_uses_at_least_two_digits() {
        assert_eq!(gutter_width_sample(1), "99");
        assert_eq!(gutter_width_sample(50), "99");
        assert_eq!(gutter_width_sample(100), "100");
        assert_eq!(gutter_width_sample(1000), "1000");
    }

    #[test]
    fn merge_order_fill_sits_on_the_line() {
        assert_eq!(
            merge_order_fill_rect(42.0, 18.0, 28.0),
            (0.0, 42.0, 28.0, 18.0)
        );
        assert_ne!(merge_order_fill_rect(42.0, 18.0, 28.0).1, 0.0);
    }
}
