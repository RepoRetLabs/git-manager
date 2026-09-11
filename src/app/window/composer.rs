//! composer helpers for the window shell.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::{Once, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use adw::prelude::*;
use gtk::gdk::prelude::SurfaceExt;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::glib::prelude::{IsA, StaticType, ToValue};
use gtk::prelude::{
    AdjustmentExt, ButtonExt, Cast, EditableExt, EventControllerExt, GestureExt, ObjectExt,
    SettingsExt, TextBufferExt, TextTagExt, TextViewExt, WidgetExt,
};
use sourceview5::prelude::BufferExt;
use vte4::prelude::TerminalExt;

use super::*;
use crate::chrome;
use crate::editor;
use crate::git::{self, AlignKind, BranchInfo, CommitFile, CommitInfo, FileSides};
use crate::github::{self, TokenStore};
use crate::identity::{APP_ID, APP_NAME};
use crate::library;
use crate::pane::{self, ToolsPaneMode};
use crate::preview_view::{PreviewDiffView, HUNK_RULE_PX};
use crate::recents;
use crate::settings::{
    self, KEY_LINE_CHANGE_ONLY, KEY_PROJECTS_FOLDER, KEY_SHOW_LINE_NUMBERS, KEY_STYLE_VARIANT,
    KEY_WRAP_TEXT,
};
use crate::slide::{wrap_preview_idle, PreviewSlideLayout};
use crate::terminal;
use crate::theme;
use crate::workdir;

pub(crate) const COMPOSER_BODY_MIN_PX: i32 = 28;
pub(crate) const COMPOSER_BODY_MAX_PX: i32 = 132;

use super::session::{
    ChangesPane, ConflictsPane, GitHubHomePane, HistoryCursor, HistoryReload, PreviewAlign,
    PreviewPane,
};
pub(crate) fn composer_placeholder(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Start)
        .margin_start(8)
        .margin_top(4)
        .can_target(false)
        .css_classes(["dim-label", "caption"])
        .build()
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
    placeholder.set_visible(view.buffer().char_count() == 0);
    view.buffer().connect_changed(clone!(
        #[strong]
        view,
        #[strong]
        placeholder,
        move |_| placeholder.set_visible(view.buffer().char_count() == 0)
    ));
}

pub(crate) fn composer_buffer_text(view: &gtk::TextView) -> String {
    let buf = view.buffer();
    buf.text(&buf.start_iter(), &buf.end_iter(), false)
        .to_string()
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
