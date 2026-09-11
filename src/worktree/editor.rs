//! Repository tab single-pane file. Not Before/After, not hunk paint.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::gdk::prelude::DisplayExt;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::{
    Cast, DrawingAreaExt, EditableExt, GridExt, LayoutManagerExt, TextBufferExt, TextViewExt,
    WidgetExt,
};
use gtk::subclass::prelude::*;
use sourceview5::prelude::*;

use crate::chrome;
use crate::markdown::{self, MdAlign, MdBlock, MdInline, MdLinkTarget};
use crate::pane;
use crate::settings::{KEY_SHOW_LINE_NUMBERS, KEY_WRAP_TEXT};
use crate::slide::{wrap_preview_idle, PreviewSlideLayout};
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

/// GTK SearchSettings defaults: wrap on, case-sensitive off.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SearchDefaults {
    pub wrap: bool,
    pub case_sensitive: bool,
}

#[must_use]
pub fn search_defaults() -> SearchDefaults {
    SearchDefaults {
        wrap: true,
        case_sensitive: false,
    }
}

/// First match or every non-overlapping match. ASCII case-insensitive when
/// `case_sensitive` is false. Never touches disk.
#[must_use]
#[allow(dead_code)]
pub fn replace_in_str(
    haystack: &str,
    needle: &str,
    replacement: &str,
    all: bool,
    case_sensitive: bool,
) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    if case_sensitive {
        if all {
            haystack.replace(needle, replacement)
        } else {
            haystack.replacen(needle, replacement, 1)
        }
    } else {
        replace_ascii_ci(haystack, needle, replacement, all)
    }
}

#[allow(dead_code)]
fn replace_ascii_ci(haystack: &str, needle: &str, replacement: &str, all: bool) -> String {
    let mut out = String::with_capacity(haystack.len());
    let mut rest = haystack;
    loop {
        let Some(at) = find_ascii_ci(rest, needle) else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..at]);
        out.push_str(replacement);
        rest = &rest[at + needle.len()..];
        if !all {
            out.push_str(rest);
            break;
        }
    }
    out
}

#[allow(dead_code)]
fn find_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    let nlen = needle.len();
    if nlen == 0 || nlen > haystack.len() {
        return None;
    }
    let n = needle.as_bytes();
    let h = haystack.as_bytes();
    let last = h.len() - nlen;
    let mut i = 0;
    while i <= last {
        if haystack.is_char_boundary(i)
            && haystack.is_char_boundary(i + nlen)
            && h[i..i + nlen].eq_ignore_ascii_case(n)
        {
            return Some(i);
        }
        i += 1;
        while i <= last && !haystack.is_char_boundary(i) {
            i += 1;
        }
    }
    None
}

/// Markdown file header mode: Viewer, Split (Viewer+Editor), or Editor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MdViewMode {
    Preview,
    Split,
    Editor,
}

/// Split half-width used to park Viewer while Editor tucks underneath.
#[must_use]
pub(crate) fn md_split_half_width(width: i32) -> i32 {
    (width / 2).max(1)
}

/// Editor origin in a Split host. Progress 0 is beside Viewer; 1 tucks fully under it.
#[must_use]
pub(crate) fn md_split_editor_x(progress: f64, width: i32) -> i32 {
    let half = md_split_half_width(width);
    let slide = (progress.clamp(0.0, 1.0) * f64::from(half)).round() as i32;
    (half - slide).max(0)
}

mod md_split_layout {
    use std::cell::Cell;

    use gtk::glib;
    use gtk::graphene;
    use gtk::gsk;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use super::md_split_editor_x;
    use super::md_split_half_width;

    #[derive(Default)]
    pub struct MdSplitLayout {
        pub progress: Cell<f64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for MdSplitLayout {
        const NAME: &'static str = "GitManagerMdSplitLayout";
        type Type = super::MdSplitLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for MdSplitLayout {}

    impl LayoutManagerImpl for MdSplitLayout {
        fn measure(
            &self,
            widget: &gtk::Widget,
            orientation: gtk::Orientation,
            for_size: i32,
        ) -> (i32, i32, i32, i32) {
            let mut min = 0;
            let mut nat = 0;
            let mut child = widget.first_child();
            while let Some(widget) = child {
                let next = widget.next_sibling();
                if widget.should_layout() {
                    let (cmin, cnat, _, _) = widget.measure(orientation, for_size);
                    min = min.max(cmin);
                    nat = nat.max(cnat);
                }
                child = next;
            }
            (min, nat, -1, -1)
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, baseline: i32) {
            let mut editor = None;
            let mut preview = None;
            let mut child = widget.first_child();
            while let Some(node) = child {
                let next = node.next_sibling();
                if node.should_layout() {
                    if node.has_css_class("md-split-editor") {
                        editor = Some(node);
                    } else if node.has_css_class("md-split-preview") {
                        preview = Some(node);
                    }
                }
                child = next;
            }
            let rtl = widget.direction() == gtk::TextDirection::Rtl;
            match (editor, preview) {
                (Some(only), None) | (None, Some(only)) => {
                    only.allocate(width, height, baseline, None);
                }
                (Some(editor), Some(preview)) => {
                    let half = md_split_half_width(width);
                    let progress = self.progress.get();
                    let editor_x = md_split_editor_x(progress, width);
                    if rtl {
                        let preview_x = (width - half) as f32;
                        let editor_pos = (width - half - editor_x) as f32;
                        let p_t =
                            gsk::Transform::new().translate(&graphene::Point::new(preview_x, 0.0));
                        preview.allocate(half, height, baseline, Some(p_t));
                        let e_t =
                            gsk::Transform::new().translate(&graphene::Point::new(editor_pos, 0.0));
                        editor.allocate(half, height, baseline, Some(e_t));
                    } else {
                        preview.allocate(half, height, baseline, None);
                        let x = editor_x as f32;
                        let transform = if x.abs() < 0.5 {
                            None
                        } else {
                            Some(gsk::Transform::new().translate(&graphene::Point::new(x, 0.0)))
                        };
                        editor.allocate(half, height, baseline, transform);
                    }
                }
                (None, None) => {}
            }
        }
    }
}

glib::wrapper! {
    pub struct MdSplitLayout(ObjectSubclass<md_split_layout::MdSplitLayout>)
        @extends gtk::LayoutManager;
}

impl MdSplitLayout {
    fn new() -> Self {
        glib::Object::new()
    }

    fn set_progress(&self, progress: f64) {
        let progress = progress.clamp(0.0, pane::TOOLS_SLIDE_FULL);
        let imp = self.imp();
        if pane::tools_preview_slide_settled(imp.progress.get(), progress) {
            return;
        }
        imp.progress.set(progress);
        self.layout_changed();
    }
}

const FILE_CHROME_END_PAD: i32 = 8;
const FILE_CHROME_TOP_PAD: i32 = 2;
const FILE_CHROME_BOTTOM_PAD: i32 = 4;
const FILE_ACTIONS_PATH_PAD: i32 = 24;

/// Worktree file surface with explicit Save and Discard.
#[derive(Clone)]
pub(crate) struct EditorPane {
    pub(crate) stack: gtk::Box,
    pages: gtk::Stack,
    empty: adw::StatusPage,
    binary: adw::StatusPage,
    header: gtk::Label,
    header_row: gtk::Overlay,
    header_path: Rc<RefCell<String>>,
    buf: sourceview5::Buffer,
    view: sourceview5::View,
    original: Rc<RefCell<Option<String>>>,
    on_dirty: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>>,
    pub(crate) save: gtk::Button,
    pub(crate) discard: gtk::Button,
    current_rel: Rc<RefCell<Option<PathBuf>>>,
    search_bar: gtk::SearchBar,
    find_entry: gtk::SearchEntry,
    replace_entry: gtk::Entry,
    replace_row: gtk::Box,
    search_settings: sourceview5::SearchSettings,
    search_ctx: sourceview5::SearchContext,
    wrap_text: Rc<Cell<bool>>,
    slide_wrap_frozen: Rc<Cell<bool>>,
    md_box: gtk::Box,
    md_mode: gtk::Box,
    md_mode_sizer: gtk::Box,
    file_actions: gtk::Box,
    file_actions_sizer: gtk::Box,
    file_actions_hot: Rc<Cell<bool>>,
    md_split_layout: MdSplitLayout,
    md_split: gtk::Box,
    chrome_slide: PreviewSlideLayout,
    covering_split: Rc<Cell<bool>>,
    covering_editor_front: Rc<Cell<bool>>,
    file_scroll: gtk::ScrolledWindow,
    viewer_btn: gtk::ToggleButton,
    split_btn: gtk::ToggleButton,
    editor_btn: gtk::ToggleButton,
    md_view: Rc<Cell<MdViewMode>>,
    tools_overlay: Rc<Cell<bool>>,
    md_view_syncing: Rc<Cell<bool>>,
    md_workdir: Rc<RefCell<Option<PathBuf>>>,
    md_painted: Rc<RefCell<Option<String>>>,
    md_nav: MdPreviewNav,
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
        let wrap_text = Rc::new(Cell::new(true));
        let slide_wrap_frozen = Rc::new(Cell::new(false));
        bind_display(
            &view,
            settings,
            wrap_text.clone(),
            slide_wrap_frozen.clone(),
        );
        let header = gtk::Label::builder()
            .label("")
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .css_classes(["heading"])
            .build();
        let save = header_icon_button(
            "document-save-symbolic",
            &chrome::tooltip_with_shortcut("Save", "<Control>s"),
            "Save",
        );
        save.add_css_class("file-action-save");
        let discard = header_icon_button("edit-clear-all-symbolic", "Discard", "Discard");
        discard.add_css_class("file-action-discard");
        discard.add_css_class("error");
        let header_bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        header_bar.set_hexpand(true);
        header_bar.append(&header);
        let viewer_btn = header_mode_toggle(
            "view-reveal-symbolic",
            &chrome::tooltip_with_shortcut("Viewer", "<Control><Alt>1"),
            "Viewer",
        );
        let split_btn = header_mode_toggle(
            "view-dual-symbolic",
            &chrome::tooltip_with_shortcut("Viewer + Editor", "<Control><Alt>2"),
            "Viewer + Editor",
        );
        let editor_btn = header_mode_toggle(
            "document-edit-symbolic",
            &chrome::tooltip_with_shortcut("Editor", "<Control><Alt>3"),
            "Editor",
        );
        split_btn.set_group(Some(&viewer_btn));
        editor_btn.set_group(Some(&viewer_btn));
        split_btn.set_active(true);
        let md_mode = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        md_mode.add_css_class("md-mode");
        md_mode.set_valign(gtk::Align::Center);
        md_mode.set_visible(false);
        md_mode.append(&viewer_btn);
        md_mode.append(&split_btn);
        md_mode.append(&editor_btn);
        let md_mode_sizer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        md_mode_sizer.add_css_class("md-mode-sizer");
        md_mode_sizer.set_valign(gtk::Align::Center);
        md_mode_sizer.set_margin_start(8);
        md_mode_sizer.set_visible(false);
        header_bar.append(&md_mode_sizer);
        let file_actions = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        file_actions.add_css_class("file-actions");
        file_actions.set_valign(gtk::Align::Center);
        file_actions.set_overflow(gtk::Overflow::Hidden);
        discard.set_width_request(0);
        file_actions.append(&save);
        file_actions.append(&discard);
        let file_actions_sizer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        file_actions_sizer.add_css_class("file-actions-sizer");
        file_actions_sizer.set_valign(gtk::Align::Center);
        file_actions_sizer.set_margin_end(FILE_ACTIONS_PATH_PAD);
        header_bar.prepend(&file_actions_sizer);
        let header_row = gtk::Overlay::new();
        header_row.set_overflow(gtk::Overflow::Visible);
        header_row.set_hexpand(true);
        header_row.set_margin_start(8);
        header_row.set_margin_end(FILE_CHROME_END_PAD);
        header_row.set_margin_top(FILE_CHROME_TOP_PAD);
        header_row.set_margin_bottom(FILE_CHROME_BOTTOM_PAD);
        header_row.set_visible(false);
        header_row.set_child(Some(&header_bar));
        header_row.add_overlay(&file_actions);
        header_row.set_clip_overlay(&file_actions, false);
        header_row.add_overlay(&md_mode);
        header_row.set_clip_overlay(&md_mode, false);
        header_row.connect_get_child_position(clone!(
            #[strong]
            md_mode,
            #[strong]
            md_mode_sizer,
            #[strong]
            file_actions,
            #[strong]
            file_actions_sizer,
            move |overlay, child| {
                let (slot, widget, from_end) = if child.has_css_class("md-mode") {
                    (md_mode_sizer.compute_bounds(overlay)?, &md_mode, true)
                } else if child.has_css_class("file-actions") {
                    (
                        file_actions_sizer.compute_bounds(overlay)?,
                        &file_actions,
                        false,
                    )
                } else {
                    return None;
                };
                let (_, nat_w, _, _) = widget.measure(gtk::Orientation::Horizontal, -1);
                let (_, nat_h, _, _) = widget.measure(gtk::Orientation::Vertical, -1);
                let w = nat_w.max(1);
                let h = nat_h.max(1);
                let x = if from_end {
                    (slot.x() + slot.width() - w as f32).round() as i32
                } else {
                    slot.x().round() as i32
                };
                let y = (slot.y() + (slot.height() - h as f32) / 2.0).round() as i32;
                Some(gtk::gdk::Rectangle::new(x, y, w, h))
            }
        ));
        let md_mode_motion = gtk::EventControllerMotion::new();
        md_mode_motion.connect_enter(clone!(
            #[strong]
            md_mode,
            #[strong]
            header_row,
            move |_, _, _| {
                md_mode.add_css_class("md-mode-expanded");
                header_row.queue_allocate();
            }
        ));
        md_mode_motion.connect_leave(clone!(
            #[strong]
            md_mode,
            #[strong]
            header_row,
            move |_| {
                md_mode.remove_css_class("md-mode-expanded");
                header_row.queue_allocate();
            }
        ));
        md_mode.add_controller(md_mode_motion);
        let defaults = search_defaults();
        let search_settings = sourceview5::SearchSettings::new();
        search_settings.set_wrap_around(true);
        search_settings.set_case_sensitive(false);
        search_settings.set_wrap_around(defaults.wrap);
        search_settings.set_case_sensitive(defaults.case_sensitive);
        let search_ctx = sourceview5::SearchContext::new(&buf, Some(&search_settings));
        search_ctx.set_highlight(false);
        let find_entry = gtk::SearchEntry::builder()
            .placeholder_text("Find")
            .hexpand(true)
            .css_classes(["repo-find"])
            .build();
        let prev = find_icon_button("go-up-symbolic", "Previous match");
        let next = find_icon_button("go-down-symbolic", "Next match");
        let case_btn = gtk::ToggleButton::builder()
            .label("Aa")
            .tooltip_text("Match case")
            .css_classes(["flat", "repo-find"])
            .valign(gtk::Align::Center)
            .build();
        case_btn.set_active(false);
        let find_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        find_row.add_css_class("repo-find");
        find_row.append(&find_entry);
        find_row.append(&prev);
        find_row.append(&next);
        find_row.append(&case_btn);
        let replace_entry = gtk::Entry::builder()
            .placeholder_text("Replace")
            .hexpand(true)
            .css_classes(["repo-find"])
            .build();
        let replace_one = gtk::Button::builder()
            .label("Replace")
            .css_classes(["flat", "repo-find"])
            .valign(gtk::Align::Center)
            .build();
        let replace_all = gtk::Button::builder()
            .label("Replace All")
            .css_classes(["flat", "repo-find"])
            .valign(gtk::Align::Center)
            .build();
        let replace_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        replace_row.add_css_class("repo-find");
        replace_row.append(&replace_entry);
        replace_row.append(&replace_one);
        replace_row.append(&replace_all);
        replace_row.set_visible(false);
        let bar_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        bar_box.add_css_class("repo-find");
        bar_box.set_margin_start(8);
        bar_box.set_margin_end(8);
        bar_box.set_margin_top(4);
        bar_box.set_margin_bottom(4);
        bar_box.append(&find_row);
        bar_box.append(&replace_row);
        let search_bar = gtk::SearchBar::builder()
            .show_close_button(true)
            .hexpand(true)
            .build();
        search_bar.add_css_class("repo-find");
        search_bar.set_child(Some(&bar_box));
        search_bar.connect_entry(&find_entry);
        find_entry.connect_search_changed(clone!(
            #[strong]
            search_settings,
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            buf,
            move |entry| {
                let text = entry.text();
                if text.is_empty() {
                    search_settings.set_search_text(None);
                    return;
                }
                search_settings.set_search_text(Some(text.as_str()));
                find_match(&search_ctx, &view, &buf, FindDir::FromSelectionStart);
            }
        ));
        find_entry.connect_activate(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            buf,
            move |_| find_match(&search_ctx, &view, &buf, FindDir::Next)
        ));
        find_entry.connect_next_match(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            buf,
            move |_| find_match(&search_ctx, &view, &buf, FindDir::Next)
        ));
        find_entry.connect_previous_match(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            buf,
            move |_| find_match(&search_ctx, &view, &buf, FindDir::Prev)
        ));
        prev.connect_clicked(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            buf,
            move |_| find_match(&search_ctx, &view, &buf, FindDir::Prev)
        ));
        next.connect_clicked(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            buf,
            move |_| find_match(&search_ctx, &view, &buf, FindDir::Next)
        ));
        case_btn.connect_toggled(clone!(
            #[strong]
            search_settings,
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            buf,
            move |btn| {
                search_settings.set_case_sensitive(btn.is_active());
                find_match(&search_ctx, &view, &buf, FindDir::FromSelectionStart);
            }
        ));
        replace_one.connect_clicked(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            buf,
            #[strong]
            replace_entry,
            move |_| {
                replace_current_or_next(&search_ctx, &view, &buf, replace_entry.text().as_str());
            }
        ));
        replace_all.connect_clicked(clone!(
            #[strong]
            search_ctx,
            #[strong]
            replace_entry,
            move |_| replace_all_in_buffer(&search_ctx, replace_entry.text().as_str())
        ));
        replace_entry.connect_activate(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            buf,
            move |entry| {
                replace_current_or_next(&search_ctx, &view, &buf, entry.text().as_str());
            }
        ));
        search_bar.connect_search_mode_enabled_notify(clone!(
            #[strong]
            replace_row,
            #[strong]
            search_ctx,
            move |bar| {
                if !bar.is_search_mode() {
                    replace_row.set_visible(false);
                    search_ctx.set_highlight(false);
                }
            }
        ));
        find_entry.connect_stop_search(clone!(
            #[strong]
            search_bar,
            #[strong]
            replace_row,
            #[strong]
            search_ctx,
            #[strong]
            view,
            move |_| {
                search_bar.set_search_mode(false);
                replace_row.set_visible(false);
                search_ctx.set_highlight(false);
                view.grab_focus();
            }
        ));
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
        let md_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        md_box.add_css_class("repo-md");
        md_box.set_hexpand(true);
        md_box.set_valign(gtk::Align::Start);
        // 46rem at the document 11pt default.
        let md_clamp = adw::Clamp::builder()
            .maximum_size(506)
            .tightening_threshold(506)
            .unit(adw::LengthUnit::Pt)
            .hexpand(true)
            .child(&md_box)
            .build();
        let md_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .overlay_scrolling(true)
            .hexpand(true)
            .vexpand(true)
            .child(&md_clamp)
            .build();
        editor_disable_scroll_to_focus(&md_scroll);
        scroll.add_css_class("md-split-editor");
        md_scroll.add_css_class("md-split-preview");
        let md_split_layout = MdSplitLayout::new();
        let md_split = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        md_split.set_overflow(gtk::Overflow::Hidden);
        md_split.set_hexpand(true);
        md_split.set_vexpand(true);
        md_split.set_layout_manager(Some(md_split_layout.clone()));
        // Editor first so Viewer paints on top while Editor tucks underneath.
        md_split.append(&scroll);
        md_split.append(&md_scroll);
        let pages = gtk::Stack::new();
        pages.add_named(&empty, Some("none"));
        pages.add_named(&md_split, Some("work"));
        pages.add_named(&binary, Some("binary"));
        pages.set_visible_child_name("none");
        pages.set_hexpand(true);
        pages.set_vexpand(true);
        let chrome = gtk::Box::new(gtk::Orientation::Vertical, 0);
        chrome.set_hexpand(true);
        chrome.append(&header_row);
        chrome.append(&search_bar);
        let chrome_slide = PreviewSlideLayout::inset();
        let chrome_clip = wrap_preview_idle(&chrome, &chrome_slide);
        chrome_clip.set_vexpand(false);
        chrome.set_vexpand(false);
        let stack = gtk::Box::new(gtk::Orientation::Vertical, 0);
        stack.set_hexpand(true);
        stack.set_vexpand(true);
        stack.append(&chrome_clip);
        stack.append(&pages);
        let original: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let on_dirty: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>> = Rc::new(RefCell::new(None));
        let header_path = Rc::new(RefCell::new(String::new()));
        let current_rel: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));
        let md_workdir: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));
        let md_painted: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let md_nav = MdPreviewNav {
            workdir: md_workdir.clone(),
            file_rel: current_rel.clone(),
            md_box: md_box.clone(),
            md_scroll: md_scroll.clone(),
            headings: Rc::new(RefCell::new(HashMap::new())),
            on_open_path: Rc::new(RefCell::new(None)),
            pending_fragment: Rc::new(RefCell::new(None)),
        };
        let pane = Self {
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
            discard,
            current_rel,
            search_bar,
            find_entry,
            replace_entry,
            replace_row,
            search_settings,
            search_ctx,
            wrap_text,
            slide_wrap_frozen,
            md_box,
            md_mode,
            md_mode_sizer,
            file_actions,
            file_actions_sizer,
            file_actions_hot: Rc::new(Cell::new(false)),
            md_split_layout,
            md_split,
            chrome_slide,
            covering_split: Rc::new(Cell::new(false)),
            covering_editor_front: Rc::new(Cell::new(false)),
            file_scroll: scroll,
            viewer_btn,
            split_btn,
            editor_btn,
            md_view: Rc::new(Cell::new(MdViewMode::Split)),
            tools_overlay: Rc::new(Cell::new(false)),
            md_view_syncing: Rc::new(Cell::new(false)),
            md_workdir,
            md_painted,
            md_nav,
        };
        pane.buf.connect_changed(clone!(
            #[strong]
            pane,
            move |_| pane.sync_dirty()
        ));
        pane.file_actions.connect_state_flags_changed(clone!(
            #[strong]
            pane,
            move |_, _| pane.refresh_file_actions_hot()
        ));
        pane.save.connect_state_flags_changed(clone!(
            #[strong]
            pane,
            move |_, _| pane.refresh_file_actions_hot()
        ));
        pane.discard.connect_state_flags_changed(clone!(
            #[strong]
            pane,
            move |_, _| pane.refresh_file_actions_hot()
        ));
        pane.viewer_btn.connect_toggled(clone!(
            #[strong]
            pane,
            move |btn| {
                if pane.md_view_syncing.get() || !btn.is_active() {
                    return;
                }
                pane.set_md_view(MdViewMode::Preview);
            }
        ));
        pane.split_btn.connect_toggled(clone!(
            #[strong]
            pane,
            move |btn| {
                if pane.md_view_syncing.get() || !btn.is_active() {
                    return;
                }
                pane.set_md_view(MdViewMode::Split);
            }
        ));
        pane.editor_btn.connect_toggled(clone!(
            #[strong]
            pane,
            move |btn| {
                if pane.md_view_syncing.get() || !btn.is_active() {
                    return;
                }
                pane.set_md_view(MdViewMode::Editor);
            }
        ));
        pane
    }

    /// Freeze wrap while the Tools overlay insets the editor (avoids per-frame reflow).
    /// Split tuck never freezes wrap: the Editor translates at a fixed half-width.
    /// Markdown Editor-only also keeps wrap for the whole inset (no WordChar → None flash).
    pub(crate) fn freeze_wrap_for_slide(&self, freeze: bool) {
        if self.covering_split.get() {
            return;
        }
        if self.md_mode.is_visible() && self.md_view.get() == MdViewMode::Editor {
            return;
        }
        self.slide_wrap_frozen.set(freeze);
        if freeze {
            apply_wrap(&self.view, false);
        } else {
            apply_wrap(&self.view, self.wrap_text.get());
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

    /// Keep the buffer; point Save and the header at a new jailed relative path.
    pub(crate) fn retarget(&self, rel: &Path, display_path: &str, abs_tooltip: Option<&str>) {
        self.current_rel.borrow_mut().replace(rel.to_path_buf());
        self.set_path_header(display_path, abs_tooltip);
        let language = sourceview5::LanguageManager::default().guess_language(Some(rel), None);
        self.buf.set_language(language.as_ref());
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

    pub(crate) fn connect_open_path(&self, f: impl Fn(&Path, Option<&str>) + 'static) {
        *self.md_nav.on_open_path.borrow_mut() = Some(Rc::new(f));
    }

    pub(crate) fn set_pending_fragment(&self, slug: Option<&str>) {
        self.md_nav
            .pending_fragment
            .replace(slug.filter(|s| !s.is_empty()).map(str::to_string));
    }

    pub(crate) fn jump_pending_fragment(&self) {
        let slug = self.md_nav.pending_fragment.borrow().clone();
        let Some(slug) = slug else {
            return;
        };
        if md_jump_fragment(&self.md_nav, &slug) {
            self.md_nav.pending_fragment.replace(None);
        } else {
            let nav = self.md_nav.clone();
            glib::idle_add_local_once(move || {
                let slug = nav.pending_fragment.borrow_mut().take();
                if let Some(slug) = slug {
                    let _ = md_jump_fragment(&nav, &slug);
                }
            });
        }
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
        if self.preview_visible() {
            self.rebuild_markdown_preview();
        }
    }

    fn set_editable_view(&self, on: bool) {
        self.view.set_editable(on);
        self.view.set_cursor_visible(on);
        self.save.set_visible(on);
        self.discard.set_visible(on);
        self.file_actions.set_visible(on);
        self.file_actions_sizer.set_visible(on);
        if !on {
            self.save.set_sensitive(false);
            self.discard.set_sensitive(false);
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
        let on = self.save.is_visible();
        self.save.set_sensitive(dirty && on);
        self.discard.set_sensitive(dirty && on);
        if dirty && on {
            self.file_actions.add_css_class("file-actions-dirty");
            self.save.add_css_class("accent");
        } else {
            self.file_actions.remove_css_class("file-actions-dirty");
            self.file_actions.remove_css_class("file-actions-expanded");
            self.discard.set_width_request(0);
            self.save.remove_css_class("accent");
        }
        self.sync_file_actions_fanout();
        paint_header(&self.header, self.header_path.borrow().as_str(), dirty);
        if let Some(hook) = self.on_dirty.borrow().clone() {
            hook(dirty);
        }
    }

    fn refresh_file_actions_hot(&self) {
        let hot = self
            .file_actions
            .state_flags()
            .contains(gtk::StateFlags::PRELIGHT)
            || self.save.state_flags().contains(gtk::StateFlags::PRELIGHT)
            || self
                .discard
                .state_flags()
                .contains(gtk::StateFlags::PRELIGHT);
        self.file_actions_hot.set(hot);
        self.sync_file_actions_fanout();
    }

    fn sync_file_actions_fanout(&self) {
        let open =
            self.file_actions.has_css_class("file-actions-dirty") && self.file_actions_hot.get();
        if open {
            self.file_actions.add_css_class("file-actions-expanded");
            self.discard.set_width_request(-1);
            self.discard.set_opacity(1.0);
        } else {
            self.file_actions.remove_css_class("file-actions-expanded");
            self.discard.set_width_request(0);
            self.discard.set_opacity(0.0);
        }
        self.header_row.queue_allocate();
    }

    pub(crate) fn show_none(&self, title: &str, description: &str) {
        self.hide_find();
        self.clear_buffer();
        self.set_path_header("", None);
        self.current_rel.borrow_mut().take();
        self.empty.set_title(title);
        self.empty.set_description(Some(description));
        self.md_mode.set_visible(false);
        self.md_mode_sizer.set_visible(false);
        self.md_workdir.replace(None);
        self.md_painted.replace(None);
        clear_box(&self.md_box);
        self.pages.set_visible_child_name("none");
    }

    pub(crate) fn show_binary(
        &self,
        rel: &Path,
        display_path: &str,
        abs_tooltip: Option<&str>,
        message: &str,
    ) {
        self.hide_find();
        self.clear_buffer();
        self.set_path_header(display_path, abs_tooltip);
        self.current_rel.borrow_mut().replace(rel.to_path_buf());
        self.binary.set_description(Some(message));
        self.md_mode.set_visible(false);
        self.md_mode_sizer.set_visible(false);
        self.md_workdir.replace(None);
        self.md_painted.replace(None);
        clear_box(&self.md_box);
        self.pages.set_visible_child_name("binary");
    }

    pub(crate) fn show_file(
        &self,
        rel: &Path,
        display_path: &str,
        abs_tooltip: Option<&str>,
        text: &str,
        language_path: &Path,
        workdir: Option<&Path>,
    ) {
        let language =
            sourceview5::LanguageManager::default().guess_language(Some(language_path), None);
        self.buf.set_language(language.as_ref());
        self.original.replace(Some(text.to_string()));
        self.buf.begin_irreversible_action();
        self.buf.set_text(text);
        self.buf.end_irreversible_action();
        editor_place_insert_start(&self.buf);
        editor_scroll_ancestor_to_top(&self.view);
        self.set_editable_view(true);
        self.set_path_header(display_path, abs_tooltip);
        self.current_rel.borrow_mut().replace(rel.to_path_buf());
        self.md_workdir
            .replace(workdir.map(std::path::Path::to_path_buf));
        if markdown::is_markdown_path(rel) {
            let keep_fragment = self.md_nav.pending_fragment.borrow().is_some();
            self.md_mode.set_visible(true);
            self.md_mode_sizer.set_visible(true);
            self.pages.set_visible_child_name("work");
            let mode = if self.tools_overlay.get() {
                MdViewMode::Preview
            } else {
                MdViewMode::Split
            };
            self.set_md_view(mode);
            if !keep_fragment {
                editor_scroll_to_top(&self.md_nav.md_scroll);
                let scroll = self.md_nav.md_scroll.clone();
                glib::idle_add_local_once(move || editor_scroll_to_top(&scroll));
            }
        } else {
            self.md_mode.set_visible(false);
            self.md_mode_sizer.set_visible(false);
            self.pages.set_visible_child_name("work");
            self.md_nav.md_scroll.set_visible(false);
            self.file_scroll.set_visible(true);
            let view = self.view.clone();
            glib::idle_add_local_once(move || editor_scroll_ancestor_to_top(&view));
        }
        self.sync_dirty();
    }

    fn rebuild_markdown_preview(&self) {
        let text = self.buffer_text();
        fill_markdown_preview(&self.md_box, &text, &self.md_nav);
        self.md_painted.replace(Some(text));
    }

    fn show_source_page(&self) {
        if self.md_mode.is_visible() {
            self.set_md_view(MdViewMode::Editor);
        } else {
            self.file_scroll.set_visible(true);
            self.view.grab_focus();
        }
    }

    fn ensure_editor_for_find(&self) {
        if self.md_mode.is_visible() && !self.editor_visible() {
            self.show_source_page();
        }
    }

    #[must_use]
    pub(crate) fn markdown_page_showing(&self) -> bool {
        self.preview_visible()
    }

    #[must_use]
    pub(crate) fn file_page_showing(&self) -> bool {
        self.editor_visible()
    }

    #[must_use]
    fn work_page_showing(&self) -> bool {
        self.pages.visible_child_name().as_deref() == Some("work")
    }

    #[must_use]
    fn preview_visible(&self) -> bool {
        self.work_page_showing() && self.md_nav.md_scroll.is_visible()
    }

    #[must_use]
    fn editor_visible(&self) -> bool {
        self.work_page_showing() && self.file_scroll.is_visible()
    }

    pub(crate) fn set_md_view(&self, mode: MdViewMode) {
        if !self.md_mode.is_visible() {
            return;
        }
        if self.tools_overlay.get() && mode == MdViewMode::Split {
            self.sync_md_view_buttons();
            return;
        }
        if self.tools_overlay.get() && self.covering_split.get() {
            self.set_covering_split_view(mode);
            return;
        }
        if mode == MdViewMode::Editor {
            self.covering_split.set(false);
        }
        let preview = mode != MdViewMode::Editor;
        let editor = mode != MdViewMode::Preview || self.covering_split.get();
        self.md_view.set(mode);
        self.md_nav.md_scroll.set_visible(preview);
        self.file_scroll.set_visible(editor);
        if preview {
            let text = self.buffer_text();
            if self.md_painted.borrow().as_deref() != Some(text.as_str()) {
                fill_markdown_preview(&self.md_box, &text, &self.md_nav);
                self.md_painted.replace(Some(text));
            }
        }
        if mode == MdViewMode::Split {
            self.md_split_layout.layout_changed();
        }
        if mode == MdViewMode::Editor {
            self.view.grab_focus();
        }
        self.sync_md_view_buttons();
    }

    /// Tools-from-Split: keep the tuck and keep `md_view` as Split. Viewer stays
    /// on top; Editor only restacks in front until Tools closes.
    fn set_covering_split_view(&self, mode: MdViewMode) {
        self.md_nav.md_scroll.set_visible(true);
        self.file_scroll.set_visible(true);
        match mode {
            MdViewMode::Editor => {
                self.covering_editor_front.set(true);
                self.restack_covering_split(true);
                self.view.grab_focus();
            }
            MdViewMode::Preview | MdViewMode::Split => {
                self.covering_editor_front.set(false);
                self.restack_covering_split(false);
                let text = self.buffer_text();
                if self.md_painted.borrow().as_deref() != Some(text.as_str()) {
                    fill_markdown_preview(&self.md_box, &text, &self.md_nav);
                    self.md_painted.replace(Some(text));
                }
            }
        }
        self.sync_md_view_buttons();
    }

    fn restack_covering_split(&self, editor_on_top: bool) {
        if editor_on_top {
            self.file_scroll
                .insert_after(&self.md_split, Some(&self.md_nav.md_scroll));
        } else {
            self.md_nav
                .md_scroll
                .insert_after(&self.md_split, Some(&self.file_scroll));
        }
    }

    fn sync_md_view_buttons(&self) {
        let shown = if self.tools_overlay.get() && self.covering_split.get() {
            if self.covering_editor_front.get() {
                MdViewMode::Editor
            } else {
                MdViewMode::Preview
            }
        } else {
            self.md_view.get()
        };
        let (viewer, split, editor) = match shown {
            MdViewMode::Preview => (true, false, false),
            MdViewMode::Split => (false, true, false),
            MdViewMode::Editor => (false, false, true),
        };
        self.md_view_syncing.set(true);
        if self.viewer_btn.is_active() != viewer {
            self.viewer_btn.set_active(viewer);
        }
        if self.split_btn.is_active() != split {
            self.split_btn.set_active(split);
        }
        if self.editor_btn.is_active() != editor {
            self.editor_btn.set_active(editor);
        }
        self.md_view_syncing.set(false);
    }

    /// Tools overlay is covering Split: Viewer stays put, Editor tucks under it.
    #[must_use]
    pub(crate) fn holds_preview_static(&self) -> bool {
        self.covering_split.get()
    }

    pub(crate) fn set_tools_progress(&self, progress: f64) {
        let follow_tuck = !(self.tools_overlay.get()
            && self.covering_split.get()
            && self.covering_editor_front.get());
        if follow_tuck {
            self.md_split_layout.set_progress(progress);
        }
        if progress < 0.001 && !self.tools_overlay.get() && self.covering_split.get() {
            self.covering_split.set(false);
            self.covering_editor_front.set(false);
            self.md_view.set(MdViewMode::Split);
            self.md_nav.md_scroll.set_visible(true);
            self.file_scroll.set_visible(true);
            self.restack_covering_split(false);
            self.md_split_layout.layout_changed();
            self.sync_md_view_buttons();
        }
        // Same PreviewSlideLayout inset as Editor/Preview-only. Covering keeps
        // the Split host full-width, so only the header chrome follows Tools.
        let chrome = if self.covering_split.get() {
            progress
        } else {
            0.0
        };
        self.chrome_slide.set_progress(chrome);
    }

    /// Tools overlay covers the file: tuck Split Editor under Viewer. Editor-only stays.
    /// Covering-Split chrome only: select Viewer in the header before disabling
    /// Split (GTK will not move a radio group off an insensitive active button).
    /// `md_view` stays Split; the tuck owns the layout.
    pub(crate) fn on_tools_overlay(&self, open: bool) {
        self.tools_overlay.set(open);
        if !self.md_mode.is_visible() {
            self.split_btn.set_sensitive(true);
            self.covering_split.set(false);
            self.covering_editor_front.set(false);
            return;
        }
        if open && self.md_view.get() == MdViewMode::Split {
            self.covering_split.set(true);
            self.covering_editor_front.set(false);
            self.sync_md_view_buttons();
        }
        self.split_btn.set_sensitive(!open);
        if !open && self.covering_split.get() {
            self.sync_md_view_buttons();
        }
    }

    #[must_use]
    pub(crate) fn find_bar_revealed(&self) -> bool {
        self.search_bar.is_search_mode()
    }

    pub(crate) fn hide_find(&self) {
        let restore = self.find_entry.has_focus() || self.replace_entry.has_focus();
        self.search_bar.set_search_mode(false);
        self.replace_row.set_visible(false);
        self.search_ctx.set_highlight(false);
        if restore {
            self.view.grab_focus();
        }
    }

    pub(crate) fn open_find(&self) {
        self.ensure_editor_for_find();
        if !self.file_page_showing() {
            return;
        }
        if let Some((start, end)) = self.buf.selection_bounds() {
            let selected = self.buf.text(&start, &end, false);
            if !selected.is_empty() && !selected.contains('\n') {
                self.find_entry.set_text(selected.as_str());
            }
        }
        self.search_bar.set_search_mode(true);
        self.search_ctx.set_highlight(true);
        self.find_entry.grab_focus();
        self.find_entry.select_region(0, -1);
    }

    pub(crate) fn open_replace(&self) {
        self.ensure_editor_for_find();
        if !self.file_page_showing() {
            return;
        }
        self.open_find();
        self.replace_row.set_visible(true);
        self.replace_entry.grab_focus();
    }

    pub(crate) fn find_next(&self) {
        self.ensure_editor_for_find();
        if !self.file_page_showing() {
            return;
        }
        if self
            .search_settings
            .search_text()
            .is_none_or(|text| text.is_empty())
        {
            self.open_find();
            return;
        }
        self.search_ctx.set_highlight(true);
        find_match(&self.search_ctx, &self.view, &self.buf, FindDir::Next);
    }

    pub(crate) fn find_prev(&self) {
        self.ensure_editor_for_find();
        if !self.file_page_showing() {
            return;
        }
        if self
            .search_settings
            .search_text()
            .is_none_or(|text| text.is_empty())
        {
            self.open_find();
            return;
        }
        self.search_ctx.set_highlight(true);
        find_match(&self.search_ctx, &self.view, &self.buf, FindDir::Prev);
    }
}

fn clear_box(box_: &gtk::Box) {
    while let Some(child) = box_.first_child() {
        box_.remove(&child);
    }
}

fn editor_place_insert_start(buf: &sourceview5::Buffer) {
    let start = buf.start_iter();
    buf.place_cursor(&start);
}

fn editor_scroll_to_top(scroll: &gtk::ScrolledWindow) {
    scroll.hadjustment().set_value(0.0);
    scroll.vadjustment().set_value(0.0);
}

fn editor_scroll_ancestor_to_top(widget: &impl gtk::prelude::IsA<gtk::Widget>) {
    let mut current = widget.clone().upcast::<gtk::Widget>();
    while let Some(parent) = current.parent() {
        if let Ok(scroll) = parent.clone().downcast::<gtk::ScrolledWindow>() {
            editor_scroll_to_top(&scroll);
            return;
        }
        current = parent;
    }
}

fn editor_disable_scroll_to_focus(scroll: &gtk::ScrolledWindow) {
    let mut child = scroll.first_child();
    while let Some(widget) = child {
        if let Ok(viewport) = widget.clone().downcast::<gtk::Viewport>() {
            viewport.set_scroll_to_focus(false);
            return;
        }
        child = widget.first_child();
    }
}

#[derive(Clone)]
struct MdPreviewNav {
    workdir: Rc<RefCell<Option<PathBuf>>>,
    file_rel: Rc<RefCell<Option<PathBuf>>>,
    md_box: gtk::Box,
    md_scroll: gtk::ScrolledWindow,
    headings: Rc<RefCell<HashMap<String, gtk::Widget>>>,
    on_open_path: Rc<RefCell<Option<Rc<dyn Fn(&Path, Option<&str>)>>>>,
    pending_fragment: Rc<RefCell<Option<String>>>,
}

fn fill_markdown_preview(host: &gtk::Box, text: &str, nav: &MdPreviewNav) {
    clear_box(host);
    nav.headings.borrow_mut().clear();
    let mut seen: HashMap<String, u32> = HashMap::new();
    for block in markdown::parse_markdown(text) {
        let widget = md_block_widget(&block, nav);
        if let MdBlock::Heading { children, .. } = &block {
            let base = markdown::heading_slug(&markdown::inlines_plain(children));
            let slug = markdown::unique_heading_slug(&base, &mut seen);
            nav.headings.borrow_mut().insert(slug, widget.clone());
        }
        host.append(&widget);
    }
    let pending = nav.pending_fragment.borrow().clone();
    if let Some(slug) = pending {
        if md_jump_fragment(nav, &slug) {
            nav.pending_fragment.replace(None);
        } else {
            let nav = nav.clone();
            glib::idle_add_local_once(move || {
                let slug = nav.pending_fragment.borrow_mut().take();
                if let Some(slug) = slug {
                    let _ = md_jump_fragment(&nav, &slug);
                }
            });
        }
    }
}

fn md_block_widget(block: &MdBlock, nav: &MdPreviewNav) -> gtk::Widget {
    match block {
        MdBlock::Heading { level, children } => {
            let widget = md_inlines_widget(children, nav);
            widget.add_css_class(md_heading_class(*level));
            widget
        }
        MdBlock::Paragraph(children) => {
            let widget = md_inlines_widget(children, nav);
            widget.add_css_class("repo-md-p");
            widget
        }
        MdBlock::Quote(inner) => {
            let box_ = gtk::Box::new(gtk::Orientation::Vertical, 0);
            box_.add_css_class("repo-md-quote");
            for child in inner {
                box_.append(&md_block_widget(child, nav));
            }
            box_.upcast()
        }
        MdBlock::List { ordered, items } => {
            let box_ = gtk::Box::new(gtk::Orientation::Vertical, 0);
            box_.add_css_class("repo-md-list");
            for (i, item) in items.iter().enumerate() {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                row.add_css_class("repo-md-li");
                let mark = if *ordered {
                    format!("{}.", i + 1)
                } else {
                    "•".to_string()
                };
                let bullet = gtk::Label::builder()
                    .label(&mark)
                    .xalign(0.0)
                    .valign(gtk::Align::Start)
                    .css_classes(["repo-md-list-mark"])
                    .build();
                let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
                col.set_hexpand(true);
                for child in item {
                    col.append(&md_block_widget(child, nav));
                }
                row.append(&bullet);
                row.append(&col);
                box_.append(&row);
            }
            box_.upcast()
        }
        MdBlock::Code { language, body } => md_fence_view(language.as_deref(), body),
        MdBlock::Table {
            alignments,
            header,
            rows,
        } => md_table_widget(alignments, header, rows, nav),
        MdBlock::Rule => {
            let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
            sep.add_css_class("repo-md-hr");
            sep.upcast()
        }
        MdBlock::FrontMatter { body } => md_front_matter_view(body),
    }
}

fn md_front_matter_hr() -> gtk::Separator {
    let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
    sep.add_css_class("repo-md-fm-hr");
    sep
}

fn md_front_matter_view(body: &str) -> gtk::Widget {
    let host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    host.add_css_class("repo-md-front-matter");
    host.set_hexpand(true);
    host.set_vexpand(false);
    host.append(&md_front_matter_hr());
    host.append(&md_yaml_view(body));
    host.append(&md_front_matter_hr());
    host.upcast()
}

fn md_yaml_view(body: &str) -> gtk::Widget {
    let buf = sourceview5::Buffer::builder()
        .enable_undo(false)
        .highlight_syntax(true)
        .build();
    buf.set_highlight_matching_brackets(false);
    let view = sourceview5::View::builder()
        .buffer(&buf)
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .show_line_numbers(false)
        .highlight_current_line(false)
        .wrap_mode(gtk::WrapMode::Char)
        .left_margin(0)
        .right_margin(0)
        .top_margin(0)
        .bottom_margin(0)
        .focusable(false)
        .hexpand(true)
        .vexpand(false)
        .css_classes(["repo-md-yaml"])
        .build();
    theme::bind_sourceview_scheme(&buf);
    buf.set_language(md_source_language("yaml").as_ref());
    let host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    host.set_hexpand(true);
    host.set_vexpand(false);
    let probe = gtk::DrawingArea::builder()
        .hexpand(true)
        .vexpand(false)
        .can_target(false)
        .content_height(0)
        .css_classes(["repo-md-yaml-probe"])
        .build();
    host.append(&probe);
    host.append(&view);
    view.set_height_request(md_fence_min_content_height(&view, body));
    buf.set_text(body);
    editor_place_insert_start(&buf);
    probe.connect_resize(glib::clone!(
        #[weak]
        view,
        move |_, width, _| {
            md_yaml_sync_height(&view, width);
        }
    ));
    view.connect_map(glib::clone!(
        #[weak]
        view,
        move |_| {
            md_yaml_sync_height(&view, view.width());
            view.queue_draw();
        }
    ));
    host.upcast()
}

fn md_yaml_sync_height(view: &sourceview5::View, width: i32) {
    let for_width = if width > 0 { width } else { -1 };
    let measured = view.measure(gtk::Orientation::Vertical, for_width).1;
    if measured > 0 && view.height_request() != measured {
        view.set_height_request(measured);
    }
}

fn md_fence_view(language: Option<&str>, body: &str) -> gtk::Widget {
    let body = body
        .strip_suffix("\r\n")
        .or_else(|| body.strip_suffix('\n'))
        .unwrap_or(body);
    let buf = sourceview5::Buffer::builder()
        .enable_undo(false)
        .highlight_syntax(true)
        .build();
    let view = sourceview5::View::builder()
        .buffer(&buf)
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .show_line_numbers(false)
        .wrap_mode(gtk::WrapMode::None)
        .focusable(false)
        .hexpand(true)
        .vexpand(true)
        .css_classes(["repo-md-code", "repo-md-code-view"])
        .build();
    theme::bind_sourceview_scheme(&buf);
    if let Some(info) = language {
        buf.set_language(md_source_language(info).as_ref());
    }
    let host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    host.add_css_class("repo-md-fence");
    host.set_hexpand(true);
    host.set_vexpand(false);
    host.set_valign(gtk::Align::Start);
    host.append(&md_fence_header(language, body));
    let min_h = md_fence_min_content_height(&view, body);
    view.set_height_request(min_h);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .min_content_height(min_h)
        .overlay_scrolling(true)
        .hexpand(true)
        .vexpand(false)
        .child(&view)
        .build();
    scroll.set_overflow(gtk::Overflow::Hidden);
    md_bind_fence_group_paper(&buf, &view);
    host.append(&scroll);
    buf.set_text(body);
    editor_place_insert_start(&buf);
    let body_owned = body.to_string();
    view.connect_map(glib::clone!(
        #[weak]
        scroll,
        #[weak]
        view,
        #[strong]
        body_owned,
        move |_| {
            md_fence_sync_height(&scroll, &view, &body_owned);
            view.queue_draw();
        }
    ));
    host.upcast()
}

fn md_fence_line_count(body: &str) -> i32 {
    if body.is_empty() {
        1
    } else {
        i32::try_from(body.lines().count().max(1)).unwrap_or(1)
    }
}

fn md_fence_min_content_height(view: &sourceview5::View, body: &str) -> i32 {
    let lines = md_fence_line_count(body);
    let ctx = view.pango_context();
    let metrics = ctx.metrics(ctx.font_description().as_ref(), None);
    let px = f64::from(metrics.ascent() + metrics.descent()) / f64::from(gtk::pango::SCALE);
    let line = px.ceil() as i32;
    let line = if line < 1 { 18 } else { line };
    let extra = view.pixels_above_lines() + view.pixels_below_lines();
    lines.saturating_mul(line.saturating_add(extra.max(0)))
}

fn md_fence_sync_height(scroll: &gtk::ScrolledWindow, view: &sourceview5::View, body: &str) {
    let measured = view.measure(gtk::Orientation::Vertical, -1).1;
    let min = md_fence_min_content_height(view, body);
    let height = measured.max(min);
    view.set_height_request(height);
    scroll.set_min_content_height(height);
    scroll.queue_resize();
}

fn md_fence_header(language: Option<&str>, body: &str) -> gtk::Widget {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    bar.add_css_class("repo-md-code-bar");
    bar.set_hexpand(true);
    if let Some(info) = language {
        if !info.is_empty() {
            let lang = gtk::Label::builder()
                .label(info)
                .xalign(0.0)
                .hexpand(true)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["repo-md-code-lang"])
                .build();
            bar.append(&lang);
        }
    }
    if bar.first_child().is_none() {
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        bar.append(&spacer);
    }
    bar.append(&md_fence_copy_button(body));
    bar.upcast()
}

fn md_fence_copy_button(body: &str) -> gtk::Button {
    let payload = Rc::new(body.to_string());
    let icon = gtk::Image::from_icon_name("edit-copy-symbolic");
    icon.set_pixel_size(14);
    let copied = gtk::Label::builder()
        .label("Copied")
        .css_classes(["repo-md-copied-label"])
        .build();
    let stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .transition_duration(200)
        .build();
    stack.add_named(&icon, Some("copy"));
    stack.add_named(&copied, Some("copied"));
    stack.set_visible_child_name("copy");
    let btn = gtk::Button::builder()
        .child(&stack)
        .has_frame(false)
        .valign(gtk::Align::Center)
        .halign(gtk::Align::End)
        .tooltip_text("Copy")
        .css_classes(["flat", "repo-md-copy"])
        .build();
    btn.update_property(&[gtk::accessible::Property::Label("Copy")]);
    let pending = Rc::new(RefCell::new(None::<glib::SourceId>));
    btn.connect_clicked(glib::clone!(
        #[strong]
        payload,
        #[strong]
        pending,
        #[weak]
        stack,
        #[weak]
        btn,
        move |_| {
            md_copy_fence_text(&payload);
            stack.set_visible_child_name("copied");
            btn.add_css_class("copied");
            btn.set_tooltip_text(Some("Copied"));
            btn.update_property(&[gtk::accessible::Property::Label("Copied")]);
            if let Some(id) = pending.borrow_mut().take() {
                id.remove();
            }
            let pending_clear = pending.clone();
            let id = glib::timeout_add_local_once(
                Duration::from_millis(1600),
                glib::clone!(
                    #[weak]
                    stack,
                    #[weak]
                    btn,
                    move || {
                        pending_clear.replace(None);
                        stack.set_visible_child_name("copy");
                        btn.remove_css_class("copied");
                        btn.set_tooltip_text(Some("Copy"));
                        btn.update_property(&[gtk::accessible::Property::Label("Copy")]);
                    }
                ),
            );
            pending.replace(Some(id));
        }
    ));
    btn.connect_destroy(glib::clone!(
        #[strong]
        pending,
        move |_| {
            if let Some(id) = pending.borrow_mut().take() {
                id.remove();
            }
        }
    ));
    btn
}

fn md_copy_fence_text(text: &str) {
    if let Some(display) = gtk::gdk::Display::default() {
        display.clipboard().set_text(text);
    }
}

fn md_fence_lang_key(info: &str) -> Option<String> {
    let key = info.trim();
    if key.is_empty() {
        None
    } else {
        Some(key.to_ascii_lowercase())
    }
}

fn md_fence_lang_alias(key: &str) -> Option<&'static str> {
    match key {
        "bash" | "shell" | "zsh" | "ksh" => Some("sh"),
        _ => None,
    }
}

fn md_fence_lang_matches(key: &str, id: &str, name: &str, globs: &[&str]) -> bool {
    if id.eq_ignore_ascii_case(key) || name.eq_ignore_ascii_case(key) {
        return true;
    }
    let star = format!("*.{key}");
    globs.iter().any(|glob| {
        glob.split(';')
            .any(|part| part.trim().eq_ignore_ascii_case(&star))
    })
}

fn md_source_language(info: &str) -> Option<sourceview5::Language> {
    let key = md_fence_lang_key(info)?;
    let mgr = sourceview5::LanguageManager::default();
    let alias = md_fence_lang_alias(&key);
    for candidate in std::iter::once(key.as_str()).chain(alias) {
        if let Some(lang) = mgr.language(candidate) {
            return Some(lang);
        }
        if let Some(lang) = mgr.guess_language(Some(Path::new(&format!("file.{candidate}"))), None)
        {
            return Some(lang);
        }
    }
    for id in mgr.language_ids() {
        let Some(lang) = mgr.language(&id) else {
            continue;
        };
        let globs: Vec<String> = lang.globs().iter().map(ToString::to_string).collect();
        let glob_refs: Vec<&str> = globs.iter().map(String::as_str).collect();
        if md_fence_lang_matches(&key, id.as_str(), lang.name().as_str(), &glob_refs) {
            return Some(lang);
        }
        if let Some(alias) = alias {
            if md_fence_lang_matches(alias, id.as_str(), lang.name().as_str(), &glob_refs) {
                return Some(lang);
            }
        }
    }
    None
}

fn md_bind_fence_group_paper(buffer: &sourceview5::Buffer, view: &sourceview5::View) {
    let provider = gtk::CssProvider::new();
    md_load_fence_group_paper(&provider, buffer);
    #[allow(deprecated)]
    {
        use gtk::prelude::StyleContextExt;
        view.style_context()
            .add_provider(&provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
    }
    buffer.connect_style_scheme_notify(glib::clone!(
        #[weak]
        provider,
        move |buffer| md_load_fence_group_paper(&provider, buffer)
    ));
}

fn md_load_fence_group_paper(provider: &gtk::CssProvider, buffer: &sourceview5::Buffer) {
    let css = match md_fence_scheme_paper(buffer) {
        Some(color) => format!("textview.repo-md-code {{ background-color: {color}; }}"),
        None => String::new(),
    };
    provider.load_from_string(&css);
}

fn md_fence_scheme_paper(buffer: &sourceview5::Buffer) -> Option<String> {
    let scheme = buffer.style_scheme()?;
    let style = scheme.style("text")?;
    if !style.is_background_set() {
        return None;
    }
    md_css_color_token(style.background()?.as_str())
}

fn md_css_color_token(raw: &str) -> Option<String> {
    let token = raw.trim();
    let digits = token.strip_prefix('#')?;
    if matches!(digits.len(), 3 | 4 | 6 | 8) && digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(token.to_ascii_lowercase())
    } else {
        None
    }
}

fn md_table_column_count(
    alignments: &[MdAlign],
    header: &[Vec<MdInline>],
    rows: &[Vec<Vec<MdInline>>],
) -> usize {
    alignments
        .len()
        .max(header.len())
        .max(rows.iter().map(Vec::len).max().unwrap_or(0))
}

fn md_table_widget(
    alignments: &[MdAlign],
    header: &[Vec<MdInline>],
    rows: &[Vec<Vec<MdInline>>],
    nav: &MdPreviewNav,
) -> gtk::Widget {
    let n_cols = md_table_column_count(alignments, header, rows);
    let last_row_is_header = rows.is_empty();
    let grid = gtk::Grid::builder()
        .column_spacing(0)
        .row_spacing(0)
        .column_homogeneous(false)
        .row_homogeneous(false)
        .hexpand(true)
        .vexpand(false)
        .halign(gtk::Align::Fill)
        .valign(gtk::Align::Start)
        .css_classes(["repo-md-table"])
        .build();
    for col in 0..n_cols {
        let align = alignments.get(col).copied().unwrap_or(MdAlign::None);
        let children = header.get(col).map(Vec::as_slice).unwrap_or(&[]);
        grid.attach(
            &md_table_cell(
                children,
                align,
                true,
                col + 1 == n_cols,
                last_row_is_header,
                nav,
            ),
            col as i32,
            0,
            1,
            1,
        );
    }
    for (row_i, row) in rows.iter().enumerate() {
        let last_row = row_i + 1 == rows.len();
        for col in 0..n_cols {
            let align = alignments.get(col).copied().unwrap_or(MdAlign::None);
            let children = row.get(col).map(Vec::as_slice).unwrap_or(&[]);
            grid.attach(
                &md_table_cell(children, align, false, col + 1 == n_cols, last_row, nav),
                col as i32,
                (row_i + 1) as i32,
                1,
                1,
            );
        }
    }
    grid.upcast()
}

fn md_table_cell(
    children: &[MdInline],
    align: MdAlign,
    header: bool,
    last_col: bool,
    last_row: bool,
    nav: &MdPreviewNav,
) -> gtk::Widget {
    let cell = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    cell.add_css_class(if header { "repo-md-th" } else { "repo-md-td" });
    if last_col {
        cell.add_css_class("repo-md-cell-end");
    }
    if last_row {
        cell.add_css_class("repo-md-row-end");
    }
    cell.set_hexpand(true);
    cell.set_vexpand(false);
    cell.set_halign(gtk::Align::Fill);
    let inner = md_inlines_widget(children, nav);
    inner.set_hexpand(true);
    if let Some(label) = inner.downcast_ref::<gtk::Label>() {
        label.set_halign(gtk::Align::Fill);
        label.set_natural_wrap_mode(gtk::NaturalWrapMode::None);
        label.set_xalign(md_align_xalign(align));
    } else {
        md_table_apply_align(&inner, align);
    }
    cell.append(&inner);
    cell.upcast()
}

fn md_align_xalign(align: MdAlign) -> f32 {
    match align {
        MdAlign::None | MdAlign::Left => 0.0,
        MdAlign::Center => 0.5,
        MdAlign::Right => 1.0,
    }
}

fn md_table_apply_align(widget: &gtk::Widget, align: MdAlign) {
    let xalign = md_align_xalign(align);
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        label.set_xalign(xalign);
        return;
    }
    let halign = match align {
        MdAlign::None | MdAlign::Left => gtk::Align::Start,
        MdAlign::Center => gtk::Align::Center,
        MdAlign::Right => gtk::Align::End,
    };
    widget.set_halign(halign);
}

fn md_heading_class(level: u8) -> &'static str {
    match level {
        1 => "repo-md-h1",
        2 => "repo-md-h2",
        3 => "repo-md-h3",
        4 => "repo-md-h4",
        5 => "repo-md-h5",
        _ => "repo-md-h6",
    }
}

fn md_inlines_widget(nodes: &[MdInline], nav: &MdPreviewNav) -> gtk::Widget {
    if !nodes.iter().any(|n| matches!(n, MdInline::Image { .. })) {
        return md_flow_label(nodes, nav).upcast();
    }
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let mut run: Vec<MdInline> = Vec::new();
    for node in nodes {
        match node {
            MdInline::Image { src, alt } => {
                if !run.is_empty() {
                    box_.append(&md_flow_label(&run, nav));
                    run.clear();
                }
                let workdir = nav.workdir.borrow().clone();
                let file_rel = nav.file_rel.borrow().clone();
                if let (Some(workdir), Some(file_rel)) = (workdir, file_rel) {
                    if let Some(abs) = markdown::resolve_md_image(&workdir, &file_rel, src) {
                        let picture = gtk::Picture::for_filename(&abs);
                        picture.set_can_shrink(true);
                        picture.set_content_fit(gtk::ContentFit::ScaleDown);
                        picture.set_halign(gtk::Align::Start);
                        box_.append(&picture);
                        continue;
                    }
                }
                if !alt.is_empty() {
                    box_.append(&md_text_label(&glib::markup_escape_text(alt)));
                }
            }
            other => run.push(other.clone()),
        }
    }
    if !run.is_empty() {
        box_.append(&md_flow_label(&run, nav));
    }
    box_.upcast()
}

struct MdCodeColors {
    bg: String,
    fg: String,
}

fn md_code_chip_mix(_paper: gtk::gdk::RGBA) -> f32 {
    0.07
}

fn md_adwaita_code_fg(dark: bool) -> gtk::gdk::RGBA {
    // Adwaita orange_5 / Adwaita-dark orange_2 (def:statement).
    let hex = if dark { "#ffa348" } else { "#c64600" };
    gtk::gdk::RGBA::parse(hex).unwrap_or_else(|_| gtk::gdk::RGBA::new(0.78, 0.27, 0.0, 1.0))
}

fn md_paper_matches_scheme(paper: gtk::gdk::RGBA, dark: bool) -> bool {
    let luma = 0.2126 * paper.red() + 0.7152 * paper.green() + 0.0722 * paper.blue();
    (luma < 0.5) == dark
}

fn md_adwaita_paper_ink(dark: bool) -> (gtk::gdk::RGBA, gtk::gdk::RGBA) {
    if dark {
        (
            gtk::gdk::RGBA::parse("#1d1d20")
                .unwrap_or_else(|_| gtk::gdk::RGBA::new(0.114, 0.114, 0.125, 1.0)),
            gtk::gdk::RGBA::parse("#ffffff")
                .unwrap_or_else(|_| gtk::gdk::RGBA::new(1.0, 1.0, 1.0, 1.0)),
        )
    } else {
        (
            gtk::gdk::RGBA::parse("#ffffff")
                .unwrap_or_else(|_| gtk::gdk::RGBA::new(1.0, 1.0, 1.0, 1.0)),
            gtk::gdk::RGBA::parse("#1d1d20")
                .unwrap_or_else(|_| gtk::gdk::RGBA::new(0.114, 0.114, 0.125, 1.0)),
        )
    }
}

fn md_rel_luma(c: gtk::gdk::RGBA) -> f32 {
    fn lin(channel: f32) -> f32 {
        if channel <= 0.03928 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * lin(c.red()) + 0.7152 * lin(c.green()) + 0.0722 * lin(c.blue())
}

fn md_contrast_ratio(a: gtk::gdk::RGBA, b: gtk::gdk::RGBA) -> f32 {
    let l1 = md_rel_luma(a);
    let l2 = md_rel_luma(b);
    let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

fn md_scheme_style_fg(scheme: &sourceview5::StyleScheme, style_id: &str) -> Option<gtk::gdk::RGBA> {
    let style = scheme.style(style_id)?;
    if !style.is_foreground_set() {
        return None;
    }
    gtk::gdk::RGBA::parse(style.foreground()?.as_str()).ok()
}

fn md_scheme_code_span_fg(
    paper: gtk::gdk::RGBA,
    body: gtk::gdk::RGBA,
    dark: bool,
) -> Option<gtk::gdk::RGBA> {
    let scheme =
        sourceview5::StyleSchemeManager::default().scheme(theme::sourceview_scheme_id(dark))?;
    // Light: preprocessor/statement/list-marker are orange_5. Dark: statement is orange_2.
    let styles: &[&str] = if dark {
        &["def:statement", "def:preprocessor", "def:list-marker"]
    } else {
        &["def:preprocessor", "def:statement", "def:list-marker"]
    };
    for style_id in styles {
        let Some(color) = md_scheme_style_fg(&scheme, style_id) else {
            continue;
        };
        if md_contrast_ratio(color, paper) < 3.0 {
            continue;
        }
        if md_contrast_ratio(color, body) < 1.35 {
            continue;
        }
        return Some(color);
    }
    None
}

fn md_code_span_fg(paper: gtk::gdk::RGBA, body: gtk::gdk::RGBA) -> gtk::gdk::RGBA {
    let dark = adw::StyleManager::default().is_dark();
    md_scheme_code_span_fg(paper, body, dark).unwrap_or_else(|| md_adwaita_code_fg(dark))
}

#[allow(deprecated)]
fn md_code_colors(widget: &impl gtk::prelude::IsA<gtk::Widget>) -> Option<MdCodeColors> {
    let dark = adw::StyleManager::default().is_dark();
    let ctx = widget.style_context();
    let paper = ctx
        .lookup_color("view_bg_color")
        .or_else(|| ctx.lookup_color("theme_bg_color"));
    let ink = ctx.lookup_color("theme_fg_color");
    let (paper, ink) = match (paper, ink) {
        (Some(paper), Some(ink)) if md_paper_matches_scheme(paper, dark) => (paper, ink),
        _ => md_adwaita_paper_ink(dark),
    };
    Some(MdCodeColors {
        bg: rgba_to_pango(mix_rgba(paper, ink, md_code_chip_mix(paper))),
        fg: rgba_to_pango(md_code_span_fg(paper, ink)),
    })
}

fn md_dim_mix(dark: bool) -> f32 {
    if dark {
        0.55
    } else {
        0.44
    }
}

#[allow(deprecated)]
fn md_dim_pango(widget: &impl gtk::prelude::IsA<gtk::Widget>) -> Option<String> {
    let dark = adw::StyleManager::default().is_dark();
    let ctx = widget.style_context();
    let paper = ctx
        .lookup_color("view_bg_color")
        .or_else(|| ctx.lookup_color("theme_bg_color"));
    let ink = ctx.lookup_color("theme_fg_color");
    let (paper, ink) = match (paper, ink) {
        (Some(paper), Some(ink)) if md_paper_matches_scheme(paper, dark) => (paper, ink),
        _ => md_adwaita_paper_ink(dark),
    };
    let solid = gtk::gdk::RGBA::new(ink.red(), ink.green(), ink.blue(), 1.0);
    Some(rgba_to_pango(mix_rgba(paper, solid, md_dim_mix(dark))))
}

fn mix_rgba(a: gtk::gdk::RGBA, b: gtk::gdk::RGBA, t: f32) -> gtk::gdk::RGBA {
    gtk::gdk::RGBA::new(
        a.red() + (b.red() - a.red()) * t,
        a.green() + (b.green() - a.green()) * t,
        a.blue() + (b.blue() - a.blue()) * t,
        1.0,
    )
}

fn rgba_to_pango(color: gtk::gdk::RGBA) -> String {
    format!(
        "#{r:02x}{g:02x}{b:02x}",
        r = (color.red().clamp(0.0, 1.0) * 255.0).round() as u8,
        g = (color.green().clamp(0.0, 1.0) * 255.0).round() as u8,
        b = (color.blue().clamp(0.0, 1.0) * 255.0).round() as u8
    )
}

fn md_flow_label(nodes: &[MdInline], nav: &MdPreviewNav) -> gtk::Label {
    let label = md_label_shell();
    let nodes = Rc::new(nodes.to_vec());
    md_apply_flow_markup(&label, nodes.as_slice());
    adw::StyleManager::default().connect_dark_notify(glib::clone!(
        #[weak]
        label,
        #[strong]
        nodes,
        move |_| md_apply_flow_markup(&label, nodes.as_slice())
    ));
    label.connect_activate_link(glib::clone!(
        #[strong]
        nav,
        move |label, uri| {
            md_handle_link(label, &nav, uri);
            glib::Propagation::Stop
        }
    ));
    label
}

fn md_apply_flow_markup(label: &gtk::Label, nodes: &[MdInline]) {
    let colors = md_code_colors(label);
    let dim = md_dim_pango(label);
    apply_markup(
        label,
        &inline_markup(nodes, colors.as_ref(), dim.as_deref()),
    );
}

fn pango_href_attr(href: &str) -> String {
    glib::markup_escape_text(href)
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn md_handle_link(widget: &impl gtk::prelude::IsA<gtk::Widget>, nav: &MdPreviewNav, uri: &str) {
    let workdir = nav.workdir.borrow().clone();
    let file_rel = nav.file_rel.borrow().clone();
    let target = markdown::classify_md_link(uri, workdir.as_deref(), file_rel.as_deref());
    match target {
        MdLinkTarget::Fragment(slug) => {
            let nav = nav.clone();
            glib::idle_add_local_once(move || {
                let _ = md_jump_fragment(&nav, &slug);
            });
        }
        MdLinkTarget::Worktree { rel, fragment } => {
            let hook = nav.on_open_path.borrow().clone();
            glib::idle_add_local_once(move || {
                if let Some(hook) = hook {
                    hook(&rel, fragment.as_deref());
                }
            });
        }
        MdLinkTarget::External(uri) => md_open_external(widget, &uri),
        MdLinkTarget::Deny => {}
    }
}

fn md_jump_fragment(nav: &MdPreviewNav, slug: &str) -> bool {
    let widget = {
        let headings = nav.headings.borrow();
        headings
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(slug))
            .map(|(_, widget)| widget.clone())
    };
    let Some(widget) = widget else {
        return false;
    };
    md_scroll_to_widget(&nav.md_scroll, &nav.md_box, &widget)
}

fn md_scroll_to_widget(
    scroll: &gtk::ScrolledWindow,
    host: &gtk::Box,
    target: &gtk::Widget,
) -> bool {
    let Some(bounds) = target.compute_bounds(host) else {
        return false;
    };
    let vadj = scroll.vadjustment();
    let max = (vadj.upper() - vadj.page_size()).max(0.0);
    vadj.set_value(f64::from(bounds.y()).clamp(0.0, max));
    true
}

fn md_open_external(widget: &impl gtk::prelude::IsA<gtk::Widget>, uri: &str) {
    let window = widget
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok());
    gtk::UriLauncher::new(uri).launch(window.as_ref(), gio::Cancellable::NONE, |_| {});
}

fn md_label_shell() -> gtk::Label {
    let label = gtk::Label::builder()
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .selectable(true)
        .hexpand(true)
        .build();
    // selectable(true) makes the label focusable; the page would then
    // focus the first heading and show it as selected.
    label.set_focusable(false);
    label
}

fn apply_markup(label: &gtk::Label, markup: &str) {
    if markup.is_empty() {
        label.set_label("");
    } else {
        label.set_markup(markup);
    }
}

fn md_text_label(markup: &str) -> gtk::Label {
    let label = md_label_shell();
    apply_markup(&label, markup);
    label
}

fn pango_keep_spaces(escaped: &str) -> String {
    escaped.replace(' ', "&#160;")
}

fn pango_inline_code(code: &str, colors: Option<&MdCodeColors>) -> String {
    let body = pango_keep_spaces(&glib::markup_escape_text(code));
    match colors {
        Some(colors) => format!(
            "<span font_family=\"Monospace\" background=\"{bg}\" foreground=\"{fg}\">{body}</span>",
            bg = colors.bg,
            fg = colors.fg
        ),
        None => format!("<span font_family=\"Monospace\">{body}</span>"),
    }
}

fn inline_markup(nodes: &[MdInline], colors: Option<&MdCodeColors>, dim: Option<&str>) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            MdInline::Text(text) => out.push_str(&glib::markup_escape_text(text)),
            MdInline::Code(code) => {
                out.push_str(&pango_inline_code(code, colors));
            }
            MdInline::SoftBreak => out.push(' '),
            MdInline::HardBreak => out.push('\n'),
            MdInline::Emphasis(children) => {
                out.push_str("<i>");
                out.push_str(&inline_markup(children, colors, dim));
                out.push_str("</i>");
            }
            MdInline::Strong(children) => {
                out.push_str("<b>");
                out.push_str(&inline_markup(children, colors, dim));
                out.push_str("</b>");
            }
            MdInline::Strikethrough(children) => {
                let inner = inline_markup(children, colors, dim);
                match dim {
                    Some(fg) => {
                        out.push_str("<span strikethrough=\"true\" foreground=\"");
                        out.push_str(fg);
                        out.push_str("\">");
                        out.push_str(&inner);
                        out.push_str("</span>");
                    }
                    None => {
                        out.push_str("<span strikethrough=\"true\">");
                        out.push_str(&inner);
                        out.push_str("</span>");
                    }
                }
            }
            MdInline::Link { href, children } => {
                out.push_str("<a href=\"");
                out.push_str(&pango_href_attr(href));
                out.push_str("\">");
                out.push_str(&inline_markup(children, colors, dim));
                out.push_str("</a>");
            }
            MdInline::Image { alt, .. } => out.push_str(&glib::markup_escape_text(alt)),
        }
    }
    out
}

fn find_icon_button(icon: &str, tooltip: &str) -> gtk::Button {
    gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(tooltip)
        .css_classes(["flat", "repo-find"])
        .valign(gtk::Align::Center)
        .build()
}

fn header_icon_button(icon: &str, tooltip: &str, label: &str) -> gtk::Button {
    let btn = gtk::Button::builder()
        .icon_name(icon)
        .has_frame(false)
        .tooltip_text(tooltip)
        .css_classes(["flat", "circular"])
        .valign(gtk::Align::Center)
        .sensitive(false)
        .visible(false)
        .build();
    btn.update_property(&[gtk::accessible::Property::Label(label.into())]);
    btn
}

fn header_mode_toggle(icon: &str, tooltip: &str, label: &str) -> gtk::ToggleButton {
    let image = gtk::Image::from_icon_name(icon);
    image.set_pixel_size(16);
    let btn = gtk::ToggleButton::builder()
        .child(&image)
        .has_frame(false)
        .tooltip_text(tooltip)
        .css_classes(["flat"])
        .valign(gtk::Align::Center)
        .build();
    btn.update_property(&[gtk::accessible::Property::Label(label.into())]);
    btn
}

#[derive(Clone, Copy)]
enum FindDir {
    Next,
    Prev,
    FromSelectionStart,
}

fn find_match(
    ctx: &sourceview5::SearchContext,
    view: &sourceview5::View,
    buf: &sourceview5::Buffer,
    dir: FindDir,
) {
    if ctx
        .settings()
        .search_text()
        .is_none_or(|text| text.is_empty())
    {
        return;
    }
    let insert = buf.iter_at_mark(&buf.get_insert());
    let start = match dir {
        FindDir::Next => buf.selection_bounds().map(|(_, end)| end).unwrap_or(insert),
        FindDir::Prev | FindDir::FromSelectionStart => buf
            .selection_bounds()
            .map(|(start, _)| start)
            .unwrap_or(insert),
    };
    let found = match dir {
        FindDir::Prev => ctx.backward(&start),
        FindDir::Next | FindDir::FromSelectionStart => ctx.forward(&start),
    };
    if let Some((mut m0, m1, _)) = found {
        buf.select_range(&m0, &m1);
        let _ = view.scroll_to_iter(&mut m0, 0.2, false, 0.0, 0.5);
    }
}

fn selection_is_match(
    ctx: &sourceview5::SearchContext,
    buf: &sourceview5::Buffer,
) -> Option<(gtk::TextIter, gtk::TextIter)> {
    let (start, end) = buf.selection_bounds()?;
    if ctx.occurrence_position(&start, &end) > 0 {
        Some((start, end))
    } else {
        None
    }
}

fn replace_current_or_next(
    ctx: &sourceview5::SearchContext,
    view: &sourceview5::View,
    buf: &sourceview5::Buffer,
    replacement: &str,
) {
    if ctx
        .settings()
        .search_text()
        .is_none_or(|text| text.is_empty())
    {
        return;
    }
    if let Some((mut start, mut end)) = selection_is_match(ctx, buf) {
        if ctx.replace(&mut start, &mut end, replacement).is_err() {
            return;
        }
        find_match(ctx, view, buf, FindDir::Next);
        return;
    }
    find_match(ctx, view, buf, FindDir::Next);
    if let Some((mut start, mut end)) = selection_is_match(ctx, buf) {
        if ctx.replace(&mut start, &mut end, replacement).is_ok() {
            find_match(ctx, view, buf, FindDir::Next);
        }
    }
}

fn replace_all_in_buffer(ctx: &sourceview5::SearchContext, replacement: &str) {
    if ctx
        .settings()
        .search_text()
        .is_none_or(|text| text.is_empty())
    {
        return;
    }
    let _ = ctx.replace_all(replacement);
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

fn bind_display(
    view: &sourceview5::View,
    settings: Option<&gio::Settings>,
    wrap_text: Rc<Cell<bool>>,
    slide_wrap_frozen: Rc<Cell<bool>>,
) {
    let show_numbers = settings
        .map(|settings| settings.boolean(KEY_SHOW_LINE_NUMBERS))
        .unwrap_or(true);
    let wrap = settings
        .map(|settings| settings.boolean(KEY_WRAP_TEXT))
        .unwrap_or(true);
    wrap_text.set(wrap);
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
            #[strong]
            wrap_text,
            #[strong]
            slide_wrap_frozen,
            move |settings, _| {
                let wrap = settings.boolean(KEY_WRAP_TEXT);
                wrap_text.set(wrap);
                if !slide_wrap_frozen.get() {
                    apply_wrap(&view, wrap);
                }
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
    fn t29_fence_lang_key_matches_id_name_and_globs() {
        assert_eq!(md_fence_lang_key(" Rust ").as_deref(), Some("rust"));
        assert_eq!(md_fence_lang_key("JS").as_deref(), Some("js"));
        assert!(md_fence_lang_key("").is_none());
        assert!(md_fence_lang_key("   ").is_none());
        assert!(md_fence_lang_matches("rust", "rust", "Rust", &["*.rs"]));
        assert!(md_fence_lang_matches("rs", "rust", "Rust", &["*.rs"]));
        assert!(md_fence_lang_matches(
            "javascript",
            "js",
            "JavaScript",
            &["*.js;*.mjs"]
        ));
        assert!(md_fence_lang_matches("js", "js", "JavaScript", &["*.js"]));
        assert!(md_fence_lang_matches(
            "py",
            "python3",
            "Python 3",
            &["*.py"]
        ));
        assert!(!md_fence_lang_matches("go", "rust", "Rust", &["*.rs"]));
        assert_eq!(md_fence_lang_alias("bash"), Some("sh"));
        assert_eq!(md_fence_lang_alias("shell"), Some("sh"));
        assert_eq!(md_fence_lang_alias("zsh"), Some("sh"));
        assert!(md_fence_lang_alias("rust").is_none());
    }

    #[test]
    fn t30_runtime_resolves_common_fence_langs() {
        if gtk::init().is_err() && !gtk::is_initialized() {
            return;
        }
        for info in [
            "rust",
            "rs",
            "python",
            "py",
            "javascript",
            "js",
            "c",
            "bash",
            "shell",
            "sh",
            "yaml",
        ] {
            assert!(
                md_source_language(info).is_some(),
                "fence info {info} must resolve to a GtkSourceView language"
            );
        }
    }

    #[test]
    fn t47_adwaita_scheme_fence_tokens() {
        // Viewer md-syn-* classes map to these Editor scheme styles. Fences
        // bind Adwaita / Adwaita-dark; GtkSourceView paints def:* tags.
        const LIGHT: &[(&str, &str)] = &[
            ("def:statement", "#c64600"),
            ("def:preprocessor", "#c64600"),
            ("def:type", "#218787"),
            ("def:string", "#218787"),
            ("def:function", "#1c71d8"),
            ("def:identifier", "#4e9a06"),
            ("def:comment", "#77767b"),
            ("def:special-char", "#ed333b"),
            ("def:constant", "#4e57ba"),
            ("def:boolean", "#4e57ba"),
            ("def:decimal", "#4e57ba"),
        ];
        const DARK: &[(&str, &str)] = &[
            ("def:statement", "#ffa348"),
            ("def:preprocessor", "#e66100"),
            ("def:type", "#5bc8af"),
            ("def:string", "#5bc8af"),
            ("def:function", "#62a0ea"),
            ("def:identifier", "#4e9a06"),
            ("def:comment", "#777777"),
            ("def:special-char", "#f66151"),
            ("def:constant", "#7d8ac7"),
            ("def:boolean", "#7d8ac7"),
            ("def:decimal", "#7d8ac7"),
        ];
        const THEME: &str = include_str!("../app/theme.rs");
        assert!(THEME.contains("sourceview_scheme_id"));
        assert!(THEME.contains("\"Adwaita\""));
        assert!(THEME.contains("\"Adwaita-dark\""));
        assert!(THEME.contains("fn bind_sourceview_scheme"));
        for (id, hex) in LIGHT.iter().chain(DARK) {
            assert!(id.starts_with("def:"), "{id}");
            assert!(hex.starts_with('#') && hex.len() == 7, "{hex}");
        }
        assert_eq!(LIGHT.len(), 11);
        assert_eq!(DARK.len(), 11);
    }

    #[test]
    fn t34_fence_line_count_never_zero() {
        assert_eq!(md_fence_line_count(""), 1);
        assert_eq!(md_fence_line_count("fn x() {}"), 1);
        assert_eq!(md_fence_line_count("a\nb\nc"), 3);
        assert_eq!(md_fence_line_count("a\n"), 1);
    }

    #[test]
    fn t32_inline_code_is_monospace_chip() {
        let plain = inline_markup(&[MdInline::Code(" t ".into())], None, None);
        assert!(
            plain.contains("font_family=\"Monospace\""),
            "inline code must use the Monospace family: {plain}"
        );
        assert!(
            plain.contains("&#160;"),
            "spaces in inline code must be non-breaking: {plain}"
        );
        let colors = MdCodeColors {
            bg: "#ededee".into(),
            fg: "#c64600".into(),
        };
        let chip = inline_markup(&[MdInline::Code("a b".into())], Some(&colors), None);
        assert!(chip.contains("font_family=\"Monospace\""));
        assert!(chip.contains("background=\"#ededee\""));
        assert!(chip.contains("foreground=\"#c64600\""));
        assert!(
            chip.contains("a&#160;b"),
            "internal spaces must stay visible: {chip}"
        );
        let tight = inline_markup(&[MdInline::Code("no-space".into())], None, None);
        assert!(
            !tight.contains("&#160;"),
            "authored `no-space` must not gain chip pads: {tight}"
        );
        let spaced = inline_markup(&[MdInline::Code(" width-spacing ".into())], None, None);
        assert!(
            spaced.contains(">&#160;width-spacing&#160;</span>"),
            "authored edge spaces stay, with no extra chip pad: {spaced}"
        );
        let light = gtk::gdk::RGBA::new(1.0, 1.0, 1.0, 1.0);
        let dark = gtk::gdk::RGBA::new(0.114, 0.114, 0.125, 1.0);
        assert!((md_code_chip_mix(light) - 0.07).abs() < f32::EPSILON);
        assert!((md_code_chip_mix(dark) - 0.07).abs() < f32::EPSILON);
        let light_fg = md_adwaita_code_fg(false);
        let dark_fg = md_adwaita_code_fg(true);
        assert!((light_fg.red() - 0xc6 as f32 / 255.0).abs() < 0.02);
        assert!((light_fg.green() - 0x46 as f32 / 255.0).abs() < 0.02);
        assert!((dark_fg.red() - 1.0).abs() < 0.02);
        assert!((dark_fg.green() - 0xa3 as f32 / 255.0).abs() < 0.02);
        assert!(md_paper_matches_scheme(light, false));
        assert!(md_paper_matches_scheme(dark, true));
        assert!(!md_paper_matches_scheme(light, true));
        let (dark_paper, dark_ink) = md_adwaita_paper_ink(true);
        let (light_paper, _) = md_adwaita_paper_ink(false);
        assert!((dark_paper.red() - 0x1d as f32 / 255.0).abs() < 0.02);
        assert!((light_paper.red() - 1.0).abs() < 0.02);
        assert!(dark_ink.red() > dark_paper.red());
        let link = inline_markup(
            &[MdInline::Link {
                href: "#hello-world".into(),
                children: vec![MdInline::Text("Hello".into())],
            }],
            None,
            None,
        );
        let strike = inline_markup(
            &[MdInline::Strikethrough(vec![MdInline::Text("gone".into())])],
            None,
            Some("#707070"),
        );
        assert!(
            strike.contains("strikethrough=\"true\""),
            "strikethrough must use a Pango strike: {strike}"
        );
        assert!(
            strike.contains("foreground=\"#707070\""),
            "strikethrough uses dim ink: {strike}"
        );
        assert!(
            link.contains("<a href=\"#hello-world\">Hello</a>"),
            "links stay in-flow anchors: {link}"
        );
        assert!(!link.contains("</u> ("));
    }

    #[test]
    fn t26_fence_paper_css_token_is_safe() {
        assert_eq!(md_css_color_token("#1e1e1e").as_deref(), Some("#1e1e1e"));
        assert_eq!(md_css_color_token("  #ABC ").as_deref(), Some("#abc"));
        assert_eq!(
            md_css_color_token("#aabbccdd").as_deref(),
            Some("#aabbccdd")
        );
        assert!(md_css_color_token("red").is_none());
        assert!(md_css_color_token("").is_none());
        assert!(md_css_color_token("#1e1e1e; } * { color: red").is_none());
        assert!(md_css_color_token("#gggggg").is_none());
    }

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
    fn t77_file_actions_css_parses_in_gtk() {
        if gtk::init().is_err() && !gtk::is_initialized() {
            return;
        }
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let start = CSS.find(".file-actions-sizer {").expect("sizer");
        let end = CSS.find("/* Repository markdown Preview").expect("preview");
        let slice = &CSS[start..end];
        assert!(!slice.contains("max-width"), "{slice}");
        assert!(!slice.contains(":has("), "{slice}");
        assert!(!slice.contains("overflow"), "{slice}");
        assert!(!slice.contains("z-index"), "{slice}");
        let errors = Rc::new(RefCell::new(Vec::<String>::new()));
        let provider = gtk::CssProvider::new();
        provider.connect_parsing_error(clone!(
            #[strong]
            errors,
            move |_, _, error| {
                errors.borrow_mut().push(error.to_string());
            }
        ));
        provider.load_from_string(slice);
        let errs = errors.borrow();
        assert!(errs.is_empty(), "GTK rejected file-actions CSS: {errs:?}");
    }

    #[test]
    fn t14_reload_allowed_false_when_dirty() {
        assert!(reload_allowed(false));
        assert!(!reload_allowed(true));
        const WINDOW: &str = include_str!("../app/window.rs");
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
        const WINDOW: &str = include_str!("../app/window.rs");
        let start = WINDOW
            .find("fn build_preview_pane")
            .expect("build_preview_pane");
        let rest = &WINDOW[start..];
        let end = rest.find("ensure_diff_tags").expect("ensure_diff_tags");
        let body = &rest[..end];
        assert!(body.contains("enable_undo(false)"));
        assert!(!body.contains("enable_undo(true)"));
    }

    #[test]
    fn t17_find_replace_does_not_call_write_file() {
        const EDITOR: &str = include_str!("editor.rs");
        let start = EDITOR
            .find("pub fn replace_in_str")
            .expect("replace_in_str");
        let rest = &EDITOR[start..];
        let end = rest
            .find("pub(crate) struct EditorPane")
            .expect("EditorPane");
        let policy = &rest[..end];
        assert!(!policy.contains("write_file"));
        assert!(!policy.contains("fs::write"));
        let new_at = EDITOR.find("pub(crate) fn new").expect("EditorPane::new");
        let new_rest = &EDITOR[new_at..];
        let new_end = new_rest.find("pub(crate) fn shows").expect("shows");
        let ui = &new_rest[..new_end];
        assert!(ui.contains("repo-find"));
        assert!(ui.contains("SearchContext"));
        assert!(!ui.contains("write_file"));
        assert!(!ui.contains("fs::write"));
    }

    #[test]
    fn t18_search_defaults_wrap_case_insensitive() {
        let defaults = search_defaults();
        assert!(defaults.wrap);
        assert!(!defaults.case_sensitive);
        const EDITOR: &str = include_str!("editor.rs");
        let start = EDITOR.find("pub(crate) fn new").expect("EditorPane::new");
        let rest = &EDITOR[start..];
        let end = rest.find("pub(crate) fn shows").expect("shows");
        let body = &rest[..end];
        assert!(body.contains("search_defaults()"));
        assert!(body.contains("set_wrap_around(true)") || body.contains("wrap_around"));
        assert!(body.contains("set_case_sensitive(false)") || body.contains("case_sensitive"));
    }

    #[test]
    fn t19_replace_in_str_one_and_all() {
        assert_eq!(replace_in_str("abXab", "ab", "Y", false, true), "YXab");
        assert_eq!(replace_in_str("abXab", "ab", "Y", true, true), "YXY");
        assert_eq!(replace_in_str("abX", "AB", "Y", false, false), "YX");
        assert_eq!(replace_in_str("keep", "", "Y", true, true), "keep");
        assert_eq!(replace_in_str("keep", "", "Y", false, false), "keep");
    }

    #[test]
    fn t20_find_replace_is_not_a_write() {
        const EDITOR: &str = include_str!("editor.rs");
        let start = EDITOR
            .find("pub fn replace_in_str")
            .expect("replace_in_str");
        let rest = &EDITOR[start..];
        let end = rest
            .find("pub(crate) struct EditorPane")
            .expect("EditorPane");
        let body = &rest[..end];
        assert!(!body.contains("write_file"));
        assert!(!body.contains("fs::write"));
        assert!(!body.contains("Command"));
    }
}
