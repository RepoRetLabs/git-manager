//! Line-number renderer that skips collapsed (zero-height) rows.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sourceview5::prelude::*;
use sourceview5::subclass::prelude::*;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct VisibleLineNumbers {}

    #[glib::object_subclass]
    impl ObjectSubclass for VisibleLineNumbers {
        const NAME: &'static str = "GitManagerVisibleLineNumbers";
        type Type = super::VisibleLineNumbers;
        type ParentType = sourceview5::GutterRenderer;
    }

    impl ObjectImpl for VisibleLineNumbers {}

    impl WidgetImpl for VisibleLineNumbers {}

    impl GutterRendererImpl for VisibleLineNumbers {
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
            snapshot.save();
            snapshot.translate(&gtk::graphene::Point::new(x, y));
            snapshot.append_layout(&layout, &renderer.color());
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
    renderer
}
