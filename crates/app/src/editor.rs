//! Repository tab single-pane file. Not Before/After, not hunk paint.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use gtk::glib::clone;
use sourceview5::prelude::*;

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

/// Read-only worktree file surface.
#[derive(Clone)]
pub(crate) struct EditorPane {
    pub(crate) stack: gtk::Box,
    pages: gtk::Stack,
    empty: adw::StatusPage,
    binary: adw::StatusPage,
    header: gtk::Label,
    header_row: gtk::Box,
    buf: sourceview5::Buffer,
    current_rel: Rc<RefCell<Option<PathBuf>>>,
}

impl EditorPane {
    pub(crate) fn new(settings: Option<&gio::Settings>) -> Self {
        let buf = sourceview5::Buffer::builder().enable_undo(false).build();
        theme::bind_sourceview_scheme(&buf);
        let view = sourceview5::View::builder()
            .buffer(&buf)
            .editable(false)
            .cursor_visible(false)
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
        bind_display(&view, settings);
        let header = gtk::Label::builder()
            .label("")
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .css_classes(["heading"])
            .build();
        let header_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        header_row.set_margin_start(8);
        header_row.set_margin_end(8);
        header_row.set_margin_top(8);
        header_row.set_margin_bottom(4);
        header_row.set_visible(false);
        header_row.append(&header);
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
        Self {
            stack,
            pages,
            empty,
            binary,
            header,
            header_row,
            buf,
            current_rel: Rc::new(RefCell::new(None)),
        }
    }

    #[must_use]
    pub(crate) fn shows(&self, rel: &Path) -> bool {
        self.current_rel.borrow().as_deref() == Some(rel)
    }

    fn set_path_header(&self, display_path: &str, abs_tooltip: Option<&str>) {
        let show = !display_path.is_empty();
        self.header.set_label(display_path);
        self.header.set_tooltip_text(abs_tooltip);
        self.header_row.set_visible(show);
    }

    pub(crate) fn show_none(&self, title: &str, description: &str) {
        self.buf.set_text("");
        self.buf.set_language(None::<&sourceview5::Language>);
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
        self.buf.set_text("");
        self.buf.set_language(None::<&sourceview5::Language>);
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
        self.buf.set_text(text);
        self.set_path_header(display_path, abs_tooltip);
        self.current_rel.borrow_mut().replace(rel.to_path_buf());
        self.pages.set_visible_child_name("file");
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
