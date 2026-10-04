//! composer helpers for the window shell.

use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::{TextBufferExt, TextTagExt, TextViewExt, WidgetExt};

use crate::git::{self};

pub(crate) const COMPOSER_BODY_MIN_PX: i32 = 28;
pub(crate) const COMPOSER_BODY_MAX_PX: i32 = 132;
/// Same insets as the text view, so the gray suggestion does not jump when typing starts.
pub(crate) const COMPOSER_INSET_START: i32 = 4;
pub(crate) const COMPOSER_INSET_END: i32 = 22;
pub(crate) const COMPOSER_SUBJECT_INSET_TOP: i32 = 4;
pub(crate) const COMPOSER_SUBJECT_INSET_BOTTOM: i32 = 2;
pub(crate) const COMPOSER_COMMENT_INSET_TOP: i32 = 2;
pub(crate) const COMPOSER_COMMENT_INSET_BOTTOM: i32 = 26;

/// Gray hint over an empty composer field. `wrap` is the comment; the subject stays one line.
/// Insets match the text view so the first character stays put.
#[must_use]
pub(crate) fn composer_placeholder(text: &str, wrap: bool, top: i32, bottom: i32) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .halign(if wrap {
            gtk::Align::Fill
        } else {
            gtk::Align::Start
        })
        .valign(gtk::Align::Start)
        .xalign(0.0)
        .margin_start(COMPOSER_INSET_START)
        .margin_top(top)
        .margin_end(COMPOSER_INSET_END)
        .margin_bottom(bottom)
        .hexpand(true)
        .wrap(wrap)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .can_target(false)
        .sensitive(false)
        .css_classes(["dim-label"])
        .build()
}

/// Spaces alone still show the gray hint.
#[must_use]
pub(crate) fn composer_placeholder_visible(text: &str) -> bool {
    text.trim().is_empty()
}

/// Add when the field has no generated text. Edit when a suggestion is waiting.
/// Reset once the field has text, which clears it back to the gray suggestion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ComposerSuggest {
    Add,
    Edit,
    Reset,
}

/// The field name is not a suggestion. Blank labels are not a suggestion.
/// `field_empty` is the buffer trim. Text in the buffer asks for reset.
#[must_use]
pub(crate) fn composer_suggest(
    field_name: &str,
    label: &str,
    field_empty: bool,
) -> ComposerSuggest {
    if !field_empty {
        return ComposerSuggest::Reset;
    }
    let label = label.trim();
    if label.is_empty() || label == field_name {
        ComposerSuggest::Add
    } else {
        ComposerSuggest::Edit
    }
}

#[must_use]
pub(crate) fn composer_suggest_icon(kind: ComposerSuggest) -> &'static str {
    match kind {
        ComposerSuggest::Add => "list-add-symbolic",
        ComposerSuggest::Edit => "document-edit-symbolic",
        ComposerSuggest::Reset => "edit-undo-symbolic",
    }
}

#[must_use]
pub(crate) fn composer_suggest_tooltip(kind: ComposerSuggest, section: &str) -> String {
    match kind {
        ComposerSuggest::Add => format!("Add a {section}"),
        ComposerSuggest::Edit => format!("Edit suggested {section}"),
        ComposerSuggest::Reset => format!("Reset {section}"),
    }
}

/// Text to copy into the field. `None` leaves the buffer empty.
#[must_use]
pub(crate) fn composer_suggest_text(field_name: &str, label: &str) -> Option<String> {
    match composer_suggest(field_name, label, true) {
        ComposerSuggest::Add | ComposerSuggest::Reset => None,
        ComposerSuggest::Edit => Some(label.trim().to_string()),
    }
}

pub(crate) fn composer_field_overlay(
    view: &gtk::TextView,
    placeholder: &gtk::Label,
) -> gtk::Overlay {
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(view));
    overlay.add_overlay(placeholder);
    overlay
}

pub(crate) fn bind_composer_placeholder(view: &gtk::TextView, placeholder: &gtk::Label) {
    let show = |view: &gtk::TextView, placeholder: &gtk::Label| {
        placeholder.set_visible(composer_placeholder_visible(&composer_buffer_text(view)));
    };
    show(view, placeholder);
    view.buffer().connect_changed(clone!(
        #[strong]
        view,
        #[strong]
        placeholder,
        move |_| show(&view, &placeholder)
    ));
}

pub(crate) fn composer_buffer_text(view: &gtk::TextView) -> String {
    let buf = view.buffer();
    buf.text(&buf.start_iter(), &buf.end_iter(), false)
        .to_string()
}

pub(crate) fn set_composer_message(
    subject: &gtk::TextView,
    body: &gtk::TextView,
    subject_text: &str,
    body_text: &str,
) {
    subject.buffer().set_text(subject_text);
    body.buffer().set_text(body_text);
}

pub(crate) fn subject_overflow_rgba(dark: bool) -> gtk::gdk::RGBA {
    let spec = if dark { "#ff7b63" } else { "#c01c28" };
    gtk::gdk::RGBA::parse(spec).unwrap_or_else(|_| gtk::gdk::RGBA::new(0.75, 0.11, 0.16, 1.0))
}

pub(crate) fn apply_subject_overflow(buf: &gtk::TextBuffer) {
    let start = buf.start_iter();
    let end = buf.end_iter();
    buf.remove_tag_by_name("subject-overflow", &start, &end);
    let text = buf.text(&start, &end, false);
    let Some(offset) = git::subject_overflow_offset(&text) else {
        return;
    };
    let overflow = buf.iter_at_offset(offset as i32);
    buf.apply_tag_by_name("subject-overflow", &overflow, &end);
}

pub(crate) fn install_subject_overflow_tag(buf: &gtk::TextBuffer) {
    let tag = gtk::TextTag::builder().name("subject-overflow").build();
    let manager = adw::StyleManager::default();
    tag.set_foreground_rgba(Some(&subject_overflow_rgba(manager.is_dark())));
    buf.tag_table().add(&tag);
    manager.connect_dark_notify(clone!(
        #[strong]
        tag,
        move |manager| {
            tag.set_foreground_rgba(Some(&subject_overflow_rgba(manager.is_dark())));
        }
    ));
    buf.connect_changed(apply_subject_overflow);
}

pub(crate) fn wire_composer_focus(subject: &gtk::TextView, body: &gtk::TextView) {
    let subject_keys = gtk::EventControllerKey::new();
    subject_keys.connect_key_pressed(clone!(
        #[strong]
        body,
        move |_, key, _, mods| {
            if composer_ctrl_enter(key, mods) {
                glib::Propagation::Proceed
            } else if key == gtk::gdk::Key::Return || key == gtk::gdk::Key::KP_Enter {
                body.grab_focus();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        }
    ));
    subject.add_controller(subject_keys);
    let body_keys = gtk::EventControllerKey::new();
    body_keys.connect_key_pressed(clone!(
        #[strong]
        subject,
        #[strong]
        body,
        move |_, key, _, _| {
            if key == gtk::gdk::Key::BackSpace {
                let buf = body.buffer();
                let insert = buf.iter_at_mark(&buf.get_insert());
                let has_selection = buf.selection_bounds().is_some();
                if comment_backspace_moves_to_subject(insert.offset(), has_selection) {
                    subject.grab_focus();
                    return glib::Propagation::Stop;
                }
            }
            glib::Propagation::Proceed
        }
    ));
    body.add_controller(body_keys);
}

/// Jump to the subject only at an empty caret on the first comment
/// character. A selection (including Select All) must stay in the comment
/// so Backspace can delete it.
#[must_use]
pub(crate) fn comment_backspace_moves_to_subject(insert_offset: i32, has_selection: bool) -> bool {
    insert_offset == 0 && !has_selection
}

#[must_use]
pub(crate) fn composer_ctrl_enter(key: gtk::gdk::Key, mods: gtk::gdk::ModifierType) -> bool {
    let ctrl = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK);
    let extra = mods.intersects(
        gtk::gdk::ModifierType::ALT_MASK
            | gtk::gdk::ModifierType::SHIFT_MASK
            | gtk::gdk::ModifierType::SUPER_MASK,
    );
    ctrl && !extra && (key == gtk::gdk::Key::Return || key == gtk::gdk::Key::KP_Enter)
}

#[cfg(test)]
mod tests {
    use super::composer_placeholder_visible;

    #[test]
    fn placeholder_hides_only_when_trim_is_non_empty() {
        assert!(composer_placeholder_visible(""));
        assert!(composer_placeholder_visible("   "));
        assert!(composer_placeholder_visible("\n\t"));
        assert!(!composer_placeholder_visible("docs: add note"));
        assert!(!composer_placeholder_visible("  docs: add note  "));
    }

    #[test]
    fn suggest_icon_edits_generated_text_and_adds_when_there_is_none() {
        use super::{
            composer_suggest, composer_suggest_icon, composer_suggest_text,
            composer_suggest_tooltip, ComposerSuggest,
        };
        assert_eq!(
            composer_suggest("Commit subject", "Commit subject", true),
            ComposerSuggest::Add
        );
        assert_eq!(
            composer_suggest("Commit comment", "  ", true),
            ComposerSuggest::Add
        );
        assert_eq!(
            composer_suggest("Commit subject", "rename note.txt to moved.txt", true),
            ComposerSuggest::Edit
        );
        assert_eq!(
            composer_suggest("Commit subject", "rename note.txt to moved.txt", false),
            ComposerSuggest::Reset
        );
        assert_eq!(
            composer_suggest("Commit comment", "Commit comment", false),
            ComposerSuggest::Reset
        );
        assert_eq!(
            composer_suggest_icon(ComposerSuggest::Add),
            "list-add-symbolic"
        );
        assert_eq!(
            composer_suggest_icon(ComposerSuggest::Edit),
            "document-edit-symbolic"
        );
        assert_eq!(
            composer_suggest_icon(ComposerSuggest::Reset),
            "edit-undo-symbolic"
        );
        assert_eq!(
            composer_suggest_tooltip(ComposerSuggest::Add, "subject"),
            "Add a subject"
        );
        assert_eq!(
            composer_suggest_tooltip(ComposerSuggest::Edit, "comment"),
            "Edit suggested comment"
        );
        assert_eq!(
            composer_suggest_tooltip(ComposerSuggest::Reset, "subject"),
            "Reset subject"
        );
        assert_eq!(
            composer_suggest_text("Commit subject", "Commit subject"),
            None
        );
        assert_eq!(
            composer_suggest_text("Commit comment", "Commit comment"),
            None
        );
        assert_eq!(
            composer_suggest_text("Commit subject", " rename note.txt to moved.txt "),
            Some("rename note.txt to moved.txt".to_string())
        );
    }
}
