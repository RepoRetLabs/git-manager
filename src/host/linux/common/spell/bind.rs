//! Error underlines and a suggestion section for one GTK text view.
//!
//! The checker stays in [`crate::spell::check`]. A buffer longer than [`MAX_BYTES`] is
//! left unmarked so the main thread is not held on that walk. The suggestion
//! rows are added to the view's extra menu. They do not replace it.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use gtk::gio;
use gtk::glib::prelude::ToVariant;
use gtk::glib::{self, ControlFlow};
use gtk::prelude::{
    ActionMapExt, Cast, EventControllerExt, GestureSingleExt, ObjectExt, TextBufferExt,
    TextViewExt, WidgetExt,
};

use crate::spell::check::{self, SpellReport};

const TAG: &str = "gm-spell-miss";
const HOOKED: &str = "gm-spell-hooked";
const MENU: &str = "gm-spell-menu";
const IGNORED: &str = "gm-spell-ignored";
const DELAY: Duration = Duration::from_millis(200);
const MAX_BYTES: usize = 200_000;

#[derive(Clone)]
struct WordHit {
    start: i32,
    end: i32,
    word: String,
}

pub(crate) fn attach(view: &impl glib::object::IsA<gtk::TextView>) {
    let view = view.as_ref().clone();
    install_menu(&view);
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
    let ignored = ignored_words(&buffer);
    for span in spans {
        let word = &text[span.start..span.end];
        let skip = {
            let held = ignored.borrow();
            held.contains(word)
        };
        if skip {
            continue;
        }
        let Some((from, to)) = char_offsets(&text, span.start, span.end) else {
            continue;
        };
        let start = buffer.iter_at_offset(from);
        let end = buffer.iter_at_offset(to);
        buffer.apply_tag(&tag, &start, &end);
    }
}

fn ignored_words(buffer: &gtk::TextBuffer) -> Rc<RefCell<HashSet<String>>> {
    if let Some(ptr) = unsafe { buffer.data::<Rc<RefCell<HashSet<String>>>>(IGNORED) } {
        return unsafe { ptr.as_ref() }.clone();
    }
    let words = Rc::new(RefCell::new(HashSet::new()));
    unsafe { buffer.set_data(IGNORED, words.clone()) };
    words
}

fn install_menu(view: &gtk::TextView) {
    if unsafe { view.data::<u8>(MENU) }.is_some() {
        return;
    }
    let section = gio::Menu::new();
    let Some(host) = spell_menu_host(view) else {
        return;
    };
    host.append_section(None, &section);
    unsafe { view.set_data(MENU, 1_u8) };
    let hit = Rc::new(RefCell::new(None));
    let group = gio::SimpleActionGroup::new();
    let apply = gio::SimpleAction::new("apply", Some(glib::VariantTy::STRING));
    let view_apply = view.clone();
    let hit_apply = hit.clone();
    apply.connect_activate(move |_, param| {
        let Some(param) = param else {
            return;
        };
        let Some(replacement) = param.str() else {
            return;
        };
        let replacement = replacement.to_string();
        let stored = hit_apply.borrow().clone();
        let Some(stored) = stored else {
            return;
        };
        replace_marked(&view_apply, &stored, &replacement);
    });
    group.add_action(&apply);
    let ignore = gio::SimpleAction::new("ignore", None);
    let view_ignore = view.clone();
    let hit_ignore = hit.clone();
    ignore.connect_activate(move |_, _| {
        let stored = hit_ignore.borrow().clone();
        let Some(stored) = stored else {
            return;
        };
        let words = ignored_words(&view_ignore.buffer());
        {
            let mut held = words.borrow_mut();
            held.insert(stored.word);
        }
        refresh(&view_ignore);
    });
    group.add_action(&ignore);
    view.insert_action_group("gm-spell", Some(&group));
    let click = gtk::GestureClick::new();
    click.set_button(gtk::gdk::BUTTON_SECONDARY);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    let view_click = view.clone();
    click.connect_pressed(move |_, n_press, x, y| {
        if n_press != 1 {
            return;
        }
        fill_suggestions(&view_click, &section, &hit, x, y);
    });
    view.add_controller(click);
}

/// Join a section onto the menu the view already has. A plain text view has
/// none yet, so one is installed. `set_extra_menu` is not used when a menu
/// is already there: that would drop Change Case, Back, and Forward.
fn spell_menu_host(view: &gtk::TextView) -> Option<gio::Menu> {
    match view.extra_menu() {
        Some(model) => model.downcast::<gio::Menu>().ok(),
        None => {
            let menu = gio::Menu::new();
            view.set_extra_menu(Some(&menu));
            Some(menu)
        }
    }
}

fn fill_suggestions(
    view: &gtk::TextView,
    section: &gio::Menu,
    hit: &Rc<RefCell<Option<WordHit>>>,
    x: f64,
    y: f64,
) {
    section.remove_all();
    {
        let mut slot = hit.borrow_mut();
        *slot = None;
    }
    if !view.is_editable() {
        return;
    }
    let Some(found) = marked_word(view, x, y) else {
        return;
    };
    for suggestion in check::suggestions(&found.word) {
        let item = gio::MenuItem::new(Some(&suggestion), None);
        item.set_action_and_target_value(Some("gm-spell.apply"), Some(&suggestion.to_variant()));
        section.append_item(&item);
    }
    let ignore = gio::Menu::new();
    ignore.append(Some("Ignore"), Some("gm-spell.ignore"));
    section.append_section(None, &ignore);
    let mut slot = hit.borrow_mut();
    *slot = Some(found);
}

fn marked_word(view: &gtk::TextView, x: f64, y: f64) -> Option<WordHit> {
    let buffer = view.buffer();
    let tag = buffer.tag_table().lookup(TAG)?;
    let (bx, by) = view.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
    let iter = view.iter_at_location(bx, by)?;
    let mut probe = iter;
    if !probe.has_tag(&tag) && (!probe.backward_char() || !probe.has_tag(&tag)) {
        return None;
    }
    let mut start = probe.clone();
    if !start.starts_tag(Some(&tag)) {
        let _ = start.backward_to_tag_toggle(Some(&tag));
    }
    let mut end = probe;
    if !end.ends_tag(Some(&tag)) {
        let _ = end.forward_to_tag_toggle(Some(&tag));
    }
    if start.offset() >= end.offset() {
        return None;
    }
    let word = buffer.text(&start, &end, false).to_string();
    if word.is_empty() {
        return None;
    }
    Some(WordHit {
        start: start.offset(),
        end: end.offset(),
        word,
    })
}

fn replace_marked(view: &gtk::TextView, hit: &WordHit, replacement: &str) {
    if !view.is_editable() || replacement == hit.word {
        return;
    }
    let buffer = view.buffer();
    let mut start = buffer.iter_at_offset(hit.start);
    let mut end = buffer.iter_at_offset(hit.end);
    if buffer.text(&start, &end, false).as_str() != hit.word {
        return;
    }
    buffer.begin_user_action();
    buffer.delete(&mut start, &mut end);
    buffer.insert(&mut start, replacement);
    buffer.end_user_action();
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
