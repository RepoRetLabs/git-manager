//! Repository tab single-pane file. Not Before/After, not hunk paint.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use gtk::glib::clone;
use gtk::prelude::{TextBufferExt, TextViewExt};
use sourceview5::prelude::*;

use crate::chrome;
use crate::settings::{KEY_SHOW_LINE_NUMBERS, KEY_WRAP_TEXT};
use crate::theme;

#[must_use]
#[allow(dead_code)]
pub fn file_uses_diff_tags() -> bool {
    false
}

#[must_use]
#[allow(dead_code)]
pub fn file_hides_unchanged_lines(_line_change_only: bool) -> bool {
    false
}

/// True iff the buffer text is not the loaded original.
#[must_use]
pub fn buffer_dirty(original: &str, now: &str) -> bool {
    original != now
}

/// 1s refresh must not `set_text` while the buffer is dirty.
#[must_use]
pub fn reload_allowed(dirty: bool) -> bool {
    !dirty
}

/// Leave the editor only when clean or the user confirmed Save/Discard.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LeaveEditor {
    Stay,
    Leave,
}

#[must_use]
pub fn leave_editor(dirty: bool, confirmed: bool) -> LeaveEditor {
    if dirty && !confirmed {
        LeaveEditor::Stay
    } else {
        LeaveEditor::Leave
    }
}

#[must_use]
#[allow(dead_code)]
pub fn editor_undo_enabled() -> bool {
    true
}

/// Worktree file surface with explicit Save.
#[derive(Clone)]
pub(crate) struct EditorPane {
    pub(crate) stack: gtk::Box,
    pages: gtk::Stack,
    empty: adw::StatusPage,
    binary: adw::StatusPage,
    header: gtk::Label,
    header_row: gtk::Box,
    header_path: Rc<RefCell<String>>,
    buf: sourceview5::Buffer,
    view: sourceview5::View,
    original: Rc<RefCell<Option<String>>>,
    on_dirty: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>>,
    pub(crate) save: gtk::Button,
    current_rel: Rc<RefCell<Option<PathBuf>>>,
}

impl EditorPane {
    pub(crate) fn new(settings: Option<&gio::Settings>) -> Self {
        let buf = sourceview5::Buffer::builder().enable_undo(true).build();
        theme::bind_sourceview_scheme(&buf);
        let view = sourceview5::View::builder()
            .buffer(&buf)
            .editable(true)
            .cursor_visible(true)
            .monospace(true)
            .show_line_numbers(true)
            .wrap_mode(gtk::WrapMode::WordChar)
            .enable_snippets(false)
            .left_margin(8)
            .right_margin(8)
            .top_margin(8)
            .bottom_margin(8)
            .hexpand(true)
            .vexpand(true)
            .build();
        view.add_css_class("repo-editor");
        view.set_editable(false);
        view.set_cursor_visible(false);
        bind_display(&view, settings);
        let header = gtk::Label::builder()
            .label("")
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .css_classes(["heading"])
            .build();
        let save = gtk::Button::builder()
            .label("Save")
            .sensitive(false)
            .visible(false)
            .valign(gtk::Align::Center)
            .tooltip_text(chrome::tooltip_with_shortcut("Save", "<Control>s"))
            .css_classes(["suggested-action"])
            .build();
        let header_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        header_row.set_margin_start(8);
        header_row.set_margin_end(8);
        header_row.set_margin_top(8);
        header_row.set_margin_bottom(4);
        header_row.set_visible(false);
        header_row.append(&header);
        header_row.append(&save);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .overlay_scrolling(true)
            .hexpand(true)
            .vexpand(true)
            .child(&view)
            .build();
        let empty = adw::StatusPage::builder()
            .title("Select a file")
            .description("Choose a path in the repository tree.")
            .icon_name("document-open-symbolic")
            .build();
        let binary = adw::StatusPage::builder()
            .title("Binary file")
            .description("This path is binary and is not shown as text.")
            .icon_name("folder-documents-symbolic")
            .build();
        let pages = gtk::Stack::new();
        pages.add_named(&empty, Some("none"));
        pages.add_named(&scroll, Some("file"));
        pages.add_named(&binary, Some("binary"));
        pages.set_visible_child_name("none");
        pages.set_hexpand(true);
        pages.set_vexpand(true);
        let stack = gtk::Box::new(gtk::Orientation::Vertical, 0);
        stack.set_hexpand(true);
        stack.set_vexpand(true);
        stack.append(&header_row);
        stack.append(&pages);
        let original: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let on_dirty: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>> = Rc::new(RefCell::new(None));
        let header_path = Rc::new(RefCell::new(String::new()));
        buf.connect_changed(clone!(
            #[strong]
            original,
            #[strong]
            on_dirty,
            #[strong]
            save,
            #[strong]
            header,
            #[strong]
            header_path,
            move |buf| {
                let now = buf.text(&buf.start_iter(), &buf.end_iter(), true);
                let dirty = original
                    .borrow()
                    .as_ref()
                    .is_some_and(|orig| buffer_dirty(orig, now.as_str()));
                save.set_sensitive(dirty);
                paint_header(&header, header_path.borrow().as_str(), dirty);
                if let Some(hook) = on_dirty.borrow().clone() {
                    hook(dirty);
                }
            }
        ));
        Self {
            stack,
            pages,
            empty,
            binary,
            header,
            header_row,
            header_path,
            buf,
            view,
            original,
            on_dirty,
            save,
            current_rel: Rc::new(RefCell::new(None)),
        }
    }

    #[must_use]
    pub(crate) fn shows(&self, rel: &Path) -> bool {
        self.current_rel.borrow().as_deref() == Some(rel)
    }

    #[must_use]
    pub(crate) fn current_rel(&self) -> Option<PathBuf> {
        self.current_rel.borrow().clone()
    }

    #[must_use]
    pub(crate) fn display_path(&self) -> String {
        self.header_path.borrow().clone()
    }

    #[must_use]
    pub(crate) fn buffer_text(&self) -> String {
        self.buf
            .text(&self.buf.start_iter(), &self.buf.end_iter(), true)
            .to_string()
    }

    #[must_use]
    pub(crate) fn is_dirty(&self) -> bool {
        match self.original.borrow().as_ref() {
            Some(orig) => buffer_dirty(orig, &self.buffer_text()),
            None => false,
        }
    }

    pub(crate) fn connect_dirty_changed(&self, f: impl Fn(bool) + 'static) {
        *self.on_dirty.borrow_mut() = Some(Rc::new(f));
    }

    pub(crate) fn mark_saved(&self) {
        self.original.replace(Some(self.buffer_text()));
        self.sync_dirty();
    }

    pub(crate) fn discard_edits(&self) {
        let Some(orig) = self.original.borrow().clone() else {
            return;
        };
        self.buf.begin_irreversible_action();
        self.buf.set_text(&orig);
        self.buf.end_irreversible_action();
        self.sync_dirty();
    }

    fn set_editable_view(&self, on: bool) {
        self.view.set_editable(on);
        self.view.set_cursor_visible(on);
        self.save.set_visible(on);
        if !on {
            self.save.set_sensitive(false);
        }
    }

    fn set_path_header(&self, display_path: &str, abs_tooltip: Option<&str>) {
        let show = !display_path.is_empty();
        self.header_path.replace(display_path.to_string());
        self.header.set_tooltip_text(abs_tooltip);
        self.header_row.set_visible(show);
        paint_header(&self.header, display_path, self.is_dirty());
    }

    fn clear_buffer(&self) {
        self.original.replace(None);
        self.buf.begin_irreversible_action();
        self.buf.set_text("");
        self.buf.end_irreversible_action();
        self.buf.set_language(None::<&sourceview5::Language>);
        self.set_editable_view(false);
        self.sync_dirty();
    }

    fn sync_dirty(&self) {
        let dirty = self.is_dirty();
        self.save.set_sensitive(dirty && self.save.is_visible());
        paint_header(&self.header, self.header_path.borrow().as_str(), dirty);
        if let Some(hook) = self.on_dirty.borrow().clone() {
            hook(dirty);
        }
    }

    pub(crate) fn show_none(&self, title: &str, description: &str) {
        self.clear_buffer();
        self.set_path_header("", None);
        self.current_rel.borrow_mut().take();
        self.empty.set_title(title);
        self.empty.set_description(Some(description));
        self.pages.set_visible_child_name("none");
    }

    pub(crate) fn show_binary(
        &self,
        rel: &Path,
        display_path: &str,
        abs_tooltip: Option<&str>,
        message: &str,
    ) {
        self.clear_buffer();
        self.set_path_header(display_path, abs_tooltip);
        self.current_rel.borrow_mut().replace(rel.to_path_buf());
        self.binary.set_description(Some(message));
        self.pages.set_visible_child_name("binary");
    }

    pub(crate) fn show_file(
        &self,
        rel: &Path,
        display_path: &str,
        abs_tooltip: Option<&str>,
        text: &str,
        language_path: &Path,
    ) {
        let language =
            sourceview5::LanguageManager::default().guess_language(Some(language_path), None);
        self.buf.set_language(language.as_ref());
        self.original.replace(Some(text.to_string()));
        self.buf.begin_irreversible_action();
        self.buf.set_text(text);
        self.buf.end_irreversible_action();
        self.set_editable_view(true);
        self.set_path_header(display_path, abs_tooltip);
        self.current_rel.borrow_mut().replace(rel.to_path_buf());
        self.pages.set_visible_child_name("file");
        self.sync_dirty();
    }
}

fn paint_header(header: &gtk::Label, display_path: &str, dirty: bool) {
    if display_path.is_empty() {
        header.set_label("");
        return;
    }
    if dirty {
        header.set_label(&format!("• {display_path}"));
    } else {
        header.set_label(display_path);
    }
}

fn bind_display(view: &sourceview5::View, settings: Option<&gio::Settings>) {
    let show_numbers = settings
        .map(|settings| settings.boolean(KEY_SHOW_LINE_NUMBERS))
        .unwrap_or(true);
    let wrap = settings
        .map(|settings| settings.boolean(KEY_WRAP_TEXT))
        .unwrap_or(true);
    view.set_show_line_numbers(show_numbers);
    apply_wrap(view, wrap);
    let Some(settings) = settings.cloned() else {
        return;
    };
    settings.connect_changed(
        Some(KEY_SHOW_LINE_NUMBERS),
        clone!(
            #[weak]
            view,
            move |settings, _| {
                view.set_show_line_numbers(settings.boolean(KEY_SHOW_LINE_NUMBERS));
            }
        ),
    );
    settings.connect_changed(
        Some(KEY_WRAP_TEXT),
        clone!(
            #[weak]
            view,
            move |settings, _| {
                apply_wrap(&view, settings.boolean(KEY_WRAP_TEXT));
            }
        ),
    );
}

fn apply_wrap(view: &sourceview5::View, wrap: bool) {
    if wrap {
        view.set_wrap_mode(gtk::WrapMode::WordChar);
        view.set_pixels_inside_wrap(8);
    } else {
        view.set_wrap_mode(gtk::WrapMode::None);
        view.set_pixels_inside_wrap(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t13_buffer_dirty_iff_bytes_differ() {
        assert!(!buffer_dirty("", ""));
        assert!(!buffer_dirty("a", "a"));
        assert!(buffer_dirty("", "a"));
        assert!(buffer_dirty("a", ""));
        assert!(buffer_dirty("a", "b"));
        assert!(buffer_dirty("hi\n", "hi"));
    }

    #[test]
    fn t14_reload_allowed_false_when_dirty() {
        assert!(reload_allowed(false));
        assert!(!reload_allowed(true));
        const WINDOW: &str = include_str!("window.rs");
        let start = WINDOW
            .find("fn show_repository_editor")
            .expect("show_repository_editor");
        let rest = &WINDOW[start..];
        let end = rest
            .find("fn handle_tree_sidebar_key")
            .expect("handle_tree_sidebar_key");
        let body = &rest[..end];
        assert!(body.contains("reload_allowed") || body.contains("is_dirty"));
    }

    #[test]
    fn t15_leave_editor_stays_if_dirty_unconfirmed() {
        assert_eq!(leave_editor(true, false), LeaveEditor::Stay);
        assert_eq!(leave_editor(true, true), LeaveEditor::Leave);
        assert_eq!(leave_editor(false, false), LeaveEditor::Leave);
        assert_eq!(leave_editor(false, true), LeaveEditor::Leave);
    }

    #[test]
    fn t16_editor_undo_enabled_preview_stays_false() {
        assert!(editor_undo_enabled());
        const EDITOR: &str = include_str!("editor.rs");
        let start = EDITOR.find("pub(crate) fn new").expect("EditorPane::new");
        let rest = &EDITOR[start..];
        let end = rest.find("pub(crate) fn shows").expect("shows");
        let body = &rest[..end];
        assert!(body.contains("enable_undo(true)"));
        assert!(body.contains("editable(true)"));
        const WINDOW: &str = include_str!("window.rs");
        let start = WINDOW
            .find("fn build_preview_pane")
            .expect("build_preview_pane");
        let rest = &WINDOW[start..];
        let end = rest.find("ensure_diff_tags").expect("ensure_diff_tags");
        let body = &rest[..end];
        assert!(body.contains("enable_undo(false)"));
        assert!(!body.contains("enable_undo(true)"));
    }
}
