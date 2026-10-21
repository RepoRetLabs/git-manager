//! Error underlines for one GTK text view.
//!
//! The checker stays in [`super::check`]. A buffer longer than [`MAX_BYTES`] is
//! left unmarked so the main thread is not held on that walk.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib::{self, ControlFlow};
use gtk::prelude::{ObjectExt, TextBufferExt, TextViewExt};

use super::check::{self, SpellReport};

const TAG: &str = "gm-spell-miss";
const HOOKED: &str = "gm-spell-hooked";
const DELAY: Duration = Duration::from_millis(200);
const MAX_BYTES: usize = 200_000;

pub(crate) fn attach(view: &impl glib::object::IsA<gtk::TextView>) {
    let view = view.as_ref().clone();
    let pending = Rc::new(Cell::new(None));
    hook_buffer(&view, &pending);
    let pending_for_notify = pending.clone();
    view.connect_notify_local(Some("buffer"), move |view, _| {
        hook_buffer(view, &pending_for_notify);
    });
}

fn hook_buffer(view: &gtk::TextView, pending: &Rc<Cell<Option<glib::SourceId>>>) {
    let buffer = view.buffer();
    if buffer.tag_table().lookup(TAG).is_none() {
        let tag = gtk::TextTag::builder()
            .name(TAG)
            .underline(gtk::pango::Underline::Error)
            .build();
        buffer.tag_table().add(&tag);
    }
    let hooked = unsafe { buffer.data::<u8>(HOOKED) }.is_some();
    if !hooked {
        unsafe { buffer.set_data(HOOKED, 1_u8) };
        let pending_for_edit = pending.clone();
        let view_for_edit = view.clone();
        buffer.connect_changed(move |_| {
            schedule(&view_for_edit, &pending_for_edit);
        });
    }
    schedule(view, pending);
}

fn schedule(view: &gtk::TextView, pending: &Rc<Cell<Option<glib::SourceId>>>) {
    if let Some(id) = pending.replace(None) {
        id.remove();
    }
    let pending_for_tick = pending.clone();
    let view = view.clone();
    let id = glib::timeout_add_local(DELAY, move || {
        pending_for_tick.set(None);
        refresh(&view);
        ControlFlow::Break
    });
    pending.set(Some(id));
}

fn refresh(view: &gtk::TextView) {
    let buffer = view.buffer();
    let Some(tag) = buffer.tag_table().lookup(TAG) else {
        return;
    };
    let start = buffer.start_iter();
    let end = buffer.end_iter();
    buffer.remove_tag(&tag, &start, &end);
    let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
    if text.len() > MAX_BYTES {
        return;
    }
    let SpellReport::Words(spans) = check::check_text(&text) else {
        return;
    };
    let current = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
    if current != text {
        return;
    }
    for span in spans {
        let Some((from, to)) = char_offsets(&text, span.start, span.end) else {
            continue;
        };
        let start = buffer.iter_at_offset(from);
        let end = buffer.iter_at_offset(to);
        buffer.apply_tag(&tag, &start, &end);
    }
}

fn char_offsets(text: &str, start: usize, end: usize) -> Option<(i32, i32)> {
    if start > end
        || end > text.len()
        || !text.is_char_boundary(start)
        || !text.is_char_boundary(end)
    {
        return None;
    }
    let from = i32::try_from(text[..start].chars().count()).ok()?;
    let to = i32::try_from(text[..end].chars().count()).ok()?;
    Some((from, to))
}
