//! Repository tab single-pane file. Not Before/After, not hunk paint.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use adw::prelude::*;
use gtk::gio;

use gtk::gio::prelude::SettingsExt;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::{
    AdjustmentExt, ButtonExt, Cast, CheckButtonExt, EditableExt, EventControllerExt, GestureExt,
    LayoutManagerExt, ObjectExt, PopoverExt, TextBufferExt, TextViewExt, WidgetExt,
};
use sourceview5::prelude::*;

use super::gitignore_sync::{GitignoreSync, TrackingSyncEvent};
use crate::chrome;
use crate::markdown;
use crate::pane;
use crate::preview::media::PreviewKind;
use crate::preview::media_view::MediaView;
use crate::preview::previewers::binary_message;
use crate::preview::registry::{self, PreviewSlot, RegisteredKind};
use crate::preview::view::PdfAutomaticChoice;
use crate::settings::{
    self, KEY_PDF_DEFAULT_ZOOM, KEY_SHOW_INDEX, KEY_SHOW_LINE_NUMBERS, KEY_WRAP_TEXT,
};
use crate::slide::{self, wrap_preview_idle, PreviewSlideLayout};
use crate::theme;

#[path = "policy.rs"]
mod policy;
pub use policy::*;
#[path = "md_split.rs"]
mod md_split;
#[path = "pins.rs"]
mod pins;
pub(crate) use md_split::*;
pub(crate) use pins::ensure_root_readme_pin;
#[path = "md_preview.rs"]
mod md_preview;
pub(crate) use md_preview::*;

use super::editor_scroll;
use super::md_index::{self, IndexKind, MdIndex, INDEX_WIDTH};
use super::preview_scroll;
use super::scroll_gate::{ScrollCue, ScrollGate};
use super::scroll_sync::{self, RestoreTarget, ScrollAnchor, ScrollDriver};

const FILE_CHROME_END_PAD: i32 = 8;
/// Same duration and easing as the Open Repository list (`PICKER_ANIM_MS`).
pub(crate) const FILE_EDITED_MENU_MS: u32 = 220;
pub(crate) const FILE_EDITED_MENU_MAX_H: i32 = 320;
/// Overlap so the list meets the path control, as the repository list meets its button.
pub(crate) const FILE_EDITED_JOIN: i32 = 1;
/// Matches `.file-undo-sizer` / `.file-redo-sizer` so the editor-half pair does not overlap.
const UNDO_SLOT: i32 = 38;
const FILE_CHROME_TOP_PAD: i32 = 2;
const FILE_CHROME_BOTTOM_PAD: i32 = 4;
const FILE_ACTIONS_PATH_PAD: i32 = 24;
/// One Editor `heading_points` pass per frame (md-v3 S3).
const SCROLL_FRAME: Duration = Duration::from_millis(16);

/// One path's undo stack. The load text is the undo floor; `original` is the dirty baseline.
struct FileUndo {
    buf: sourceview5::Buffer,
    /// Text from the irreversible load. Auto-save does not move this.
    floor: String,
    original: String,
    /// Mtime stamped at first load and after each successful write. `None` skips the clobber guard.
    mtime: Option<SystemTime>,
    /// Last buffer text recorded for the serializable stack.
    captured: String,
    /// Previous texts, oldest first. Not the live buffer.
    undo: Vec<String>,
    /// Next redo first.
    redo: Vec<String>,
}

/// Live editor buffer. `EditorPane` is cloned, and a plain field replace would not reach other clones.
#[derive(Clone)]
struct LiveBuffer {
    inner: Rc<RefCell<sourceview5::Buffer>>,
}

impl LiveBuffer {
    fn new(buf: sourceview5::Buffer) -> Self {
        Self {
            inner: Rc::new(RefCell::new(buf)),
        }
    }

    fn current(&self) -> sourceview5::Buffer {
        self.inner.borrow().clone()
    }

    fn install(&self, buf: &sourceview5::Buffer) {
        *self.inner.borrow_mut() = buf.clone();
    }

    fn connect_changed(&self, f: impl Fn(&sourceview5::Buffer) + 'static) {
        self.inner.borrow().connect_changed(f);
    }
}

/// List rect and open-bar rect for one Worklist frame. One cache.
#[derive(Clone, Copy, PartialEq, Eq)]
struct EditedFrame {
    list_x: i32,
    list_y: i32,
    list_w: i32,
    list_h: i32,
    bar_x: i32,
    bar_y: i32,
    bar_w: i32,
    bar_h: i32,
    list_on: bool,
}

/// Worktree file surface. Save flushes immediately; typing auto-saves after the quiet period.
#[derive(Clone)]
pub(crate) struct EditorPane {
    pub(crate) stack: gtk::Box,
    pages: gtk::Stack,
    empty: adw::StatusPage,
    binary: adw::StatusPage,
    media: MediaView,
    preview_host: registry::PreviewHost,
    header: gtk::Label,
    menu_label: gtk::Label,
    path_menu: gtk::Button,
    edited_panel: gtk::Box,
    edited_rows: gtk::Box,
    edited_scroll: gtk::ScrolledWindow,
    edited_rows_shown: Rc<RefCell<Vec<EditedFileMenuRow>>>,
    edited_rows_n: Rc<Cell<i32>>,
    edited_h: Rc<Cell<i32>>,
    edited_w: Rc<Cell<i32>>,
    edited_alloc: Rc<Cell<Option<EditedFrame>>>,
    menu_host: Rc<RefCell<Option<gtk::Overlay>>>,
    /// Content height, and the height the open animation grows to.
    edited_full: Rc<Cell<i32>>,
    edited_target: Rc<Cell<i32>>,
    edited_open: Rc<Cell<bool>>,
    /// Highlighted Worklist row while the menu is open.
    edited_nav: Rc<Cell<Option<usize>>>,
    /// File that highlight names. Enter opens this, not whatever widget
    /// now sits at the index, while the list is still opening.
    edited_intent: Rc<RefCell<Option<String>>>,
    edited_anim: Rc<RefCell<Option<adw::TimedAnimation>>>,
    edited_anim_gen: Rc<Cell<u32>>,
    on_edited_menu_active: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>>,
    on_pins_changed: Rc<RefCell<Option<Rc<dyn Fn()>>>>,
    on_worklist_open: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>>,
    path_stack: gtk::Stack,
    path_slot: gtk::Box,
    /// Closed Worklist width. Stays in the header while the bar is overlaid.
    edited_bar_slot: gtk::Box,
    edited_arrow: gtk::Image,
    edited_candidates: Rc<RefCell<Vec<EditedCandidate>>>,
    edited_root: Rc<RefCell<Option<PathBuf>>>,
    edited_pins: Rc<RefCell<Vec<String>>>,
    edited_hover: Rc<Cell<Option<usize>>>,
    edited_bar: gtk::Box,
    edited_bar_rest: Rc<Cell<i32>>,
    clear_pins: gtk::Button,
    copy_path: gtk::Button,
    copy_path_stack: gtk::Stack,
    copy_path_flash: Rc<RefCell<Option<glib::SourceId>>>,
    header_pin: gtk::Button,
    pin_popover: gtk::Popover,
    pin_menu_btn: gtk::Button,
    github_menu_btn: gtk::Button,
    pin_menu_rel: Rc<RefCell<Option<String>>>,
    on_worklist_github: Rc<RefCell<Option<Rc<dyn Fn(&str)>>>>,
    on_edited_file: Rc<RefCell<Option<Rc<dyn Fn(&Path)>>>>,
    header_row: gtk::Overlay,
    header_path: Rc<RefCell<String>>,
    /// Shared by every clone. Find/replace and undo read this, not a construction-time buffer.
    buf: LiveBuffer,
    /// Empty buffer for none/binary/media. File buffers stay in `undo_files`.
    scratch: sourceview5::Buffer,
    view: sourceview5::View,
    /// Rel path → buffer and dirty baseline. Close drops the map; a commit drops one path's stack.
    undo_files: Rc<RefCell<HashMap<PathBuf, FileUndo>>>,
    original: Rc<RefCell<Option<String>>>,
    on_dirty: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>>,
    on_undo: Rc<RefCell<Option<Rc<dyn Fn(bool, bool)>>>>,
    /// One idle confirm for a both-clear undo reading. Shared by every clone.
    undo_settle_armed: Rc<Cell<bool>>,
    /// True while `undo()` / `redo()` is applying. `changed` then sees stale flags.
    history_applying: Rc<Cell<bool>>,
    /// True while an outside save is replacing a clean buffer. Not an undo step.
    disk_reload: Rc<Cell<bool>>,
    /// Last outside mtime already reported while the buffer stayed dirty.
    external_warn: Rc<RefCell<Option<SystemTime>>>,
    /// Modification time of the bytes currently on the media page.
    media_stamp: Rc<Cell<Option<SystemTime>>>,
    /// True when `history_applying` is a redo. Undo is the other direction.
    history_redo: Rc<Cell<bool>>,
    /// Debounced write of the serializable stacks. A newer edit resets it.
    undo_flush: Rc<RefCell<Option<glib::SourceId>>>,
    /// Paths removed from the session map that must leave `undo.json`.
    undo_dropped: Rc<RefCell<std::collections::HashSet<String>>>,
    /// Split: Undo and Redo are positioned at the editor half, not in the left flow.
    undo_anchor_half: Rc<Cell<bool>>,
    pub(crate) undo: gtk::Button,
    pub(crate) redo: gtk::Button,
    undo_sizer: gtk::Box,
    redo_sizer: gtk::Box,
    pub(crate) save: gtk::Button,
    pub(crate) nav_back: gtk::Button,
    pub(crate) nav_forward: gtk::Button,
    nav_back_sizer: gtk::Box,
    nav_forward_sizer: gtk::Box,
    file_nav: Rc<RefCell<FileNavHistory>>,
    /// Back / Forward is opening a hop. Do not clear Forward for that open.
    nav_walk: Rc<Cell<bool>>,
    pub(crate) versions: gtk::ToggleButton,
    pub(crate) versions_commits: Rc<RefCell<Vec<crate::git::CommitInfo>>>,
    pub(crate) versions_index: Rc<Cell<usize>>,
    versions_syncing: Rc<Cell<bool>>,
    versions_sizer: gtk::Box,
    pdf_settings: gtk::MenuButton,
    pdf_settings_sizer: gtk::Box,
    gitignore: GitignoreSync,
    current_rel: Rc<RefCell<Option<PathBuf>>>,
    search_bar: gtk::SearchBar,
    find_entry: gtk::SearchEntry,
    replace_entry: gtk::Entry,
    replace_row: gtk::Box,
    search_settings: sourceview5::SearchSettings,
    /// Rebuilt when the live buffer changes. Closures borrow this; they do not keep the first context.
    search_ctx: Rc<RefCell<sourceview5::SearchContext>>,
    wrap_text: Rc<Cell<bool>>,
    slide_wrap_frozen: Rc<Cell<bool>>,
    md_box: gtk::Box,
    md_mode: gtk::Box,
    md_mode_sizer: gtk::Box,
    file_actions: gtk::Box,
    file_actions_sizer: gtk::Box,
    index_btn: gtk::ToggleButton,
    index_sizer: gtk::Box,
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
    /// One view mode for every markdown file. Split until the user picks another.
    md_view_session: Rc<Cell<MdViewMode>>,
    tools_overlay: Rc<Cell<bool>>,
    tools_wide: Rc<Cell<bool>>,
    md_view_syncing: Rc<Cell<bool>>,
    md_workdir: Rc<RefCell<Option<PathBuf>>>,
    md_painted: Rc<RefCell<Option<String>>>,
    /// Preview shows embedded help, not the editor buffer and not a worktree path.
    embedded_help: Rc<Cell<bool>>,
    md_nav: MdPreviewNav,
    scroll_sync: Rc<Cell<bool>>,
    scroll_lock: Rc<Cell<bool>>,
    scroll_gate: Rc<RefCell<ScrollGate>>,
    last_anchor: Rc<Cell<ScrollAnchor>>,
    last_driver: Rc<Cell<ScrollDriver>>,
    restore_gen: Rc<Cell<u32>>,
    /// Non-zero while a new file must stay at line 1. A user scroll clears it.
    open_top_gen: Rc<Cell<u32>>,
    /// Re-apply the Tools column inset after a Split hold releases it.
    on_tools_column: Rc<RefCell<Option<Rc<dyn Fn()>>>>,
    pending_scroll: Rc<Cell<Option<(u32, u32)>>>,
    viewer_ignore: Rc<Cell<u8>>,
    viewer_queued: Rc<Cell<bool>>,
    last_edit: Rc<Cell<Option<Instant>>>,
    /// One quiet-period source. A newer edit removes it and arms another.
    autosave_source: Rc<RefCell<Option<glib::SourceId>>>,
    on_autosave: Rc<RefCell<Option<Rc<dyn Fn()>>>>,
    /// Archive & Close holds the buffer until the pack finishes.
    editing_frozen: Rc<Cell<bool>>,
    preview_rebuild_queued: Rc<Cell<bool>>,
    md_index: MdIndex,
    show_index: Rc<Cell<bool>>,
    index_tools_progress: Rc<Cell<f64>>,
    index_hide_progress: Rc<Cell<f64>>,
    index_slide_anim: Rc<RefCell<Option<adw::SpringAnimation>>>,
    index_slide_gen: Rc<Cell<u32>>,
    index_kind: Rc<Cell<IndexKind>>,
    index_pointer_inside: Rc<Cell<bool>>,
    index_hide_gen: Rc<Cell<u32>>,
    index_width_tick: Rc<Cell<bool>>,
    index_last_preview_width: Rc<Cell<i32>>,
    work_page: gtk::Overlay,
    preview_slide: PreviewSlideLayout,
    compare_layout: MdSplitLayout,
    compare_split: gtk::Box,
    compare_left_buf: sourceview5::Buffer,
    compare_right_buf: sourceview5::Buffer,
    compare_left_view: sourceview5::View,
    compare_right_view: sourceview5::View,
    compare_left_scroll: gtk::ScrolledWindow,
    compare_right_scroll: gtk::ScrolledWindow,
    compare_left_title: gtk::Label,
    compare_right_title: gtk::Label,
    compare_pair: Rc<RefCell<Option<(PathBuf, PathBuf)>>>,
    compare_anim: Rc<RefCell<Option<adw::SpringAnimation>>>,
    compare_anim_gen: Rc<Cell<u32>>,
}

/// Width a header slot reserves. The allocated width is the content box.
/// `measure` includes the theme margin, so the path stops before that gap.
fn header_slot_px(widget: &impl gtk::prelude::WidgetExt, floor: i32) -> i32 {
    let (min_w, nat_w, _, _) = widget.measure(gtk::Orientation::Horizontal, -1);
    nat_w.max(min_w).max(widget.width()).max(floor)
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
            .show_line_numbers(false)
            .highlight_current_line(false)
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
            .halign(gtk::Align::Start)
            .hexpand(false)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["heading"])
            .build();
        let menu_label = gtk::Label::builder()
            .label("")
            .xalign(0.0)
            .halign(gtk::Align::Start)
            .hexpand(false)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["heading"])
            .build();
        let save = header_icon_button(
            "document-save-symbolic",
            &chrome::tooltip_with_shortcut("Save", "<Control>s"),
            "Save",
        );
        save.add_css_class("file-action-save");
        let undo = header_icon_button(
            "edit-undo-symbolic",
            &chrome::tooltip_with_shortcut("Undo", "<Control>z"),
            "Undo",
        );
        undo.add_css_class("file-undo");
        let redo = header_icon_button(
            "edit-redo-symbolic",
            &chrome::tooltip_with_shortcuts("Redo", &["<Control><Shift>z", "<Control>y"]),
            "Redo",
        );
        redo.add_css_class("file-redo");
        let undo_sizer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        undo_sizer.add_css_class("file-undo-sizer");
        undo_sizer.set_valign(gtk::Align::Center);
        undo_sizer.set_visible(false);
        let redo_sizer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        redo_sizer.add_css_class("file-redo-sizer");
        redo_sizer.set_valign(gtk::Align::Center);
        redo_sizer.set_visible(false);
        let header_bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        header_bar.set_hexpand(true);
        let edited_arrow = gtk::Image::from_icon_name("pan-down-symbolic");
        edited_arrow.set_pixel_size(12);
        edited_arrow.set_valign(gtk::Align::Center);
        let path_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        path_box.set_hexpand(false);
        path_box.set_halign(gtk::Align::Start);
        path_box.set_valign(gtk::Align::Center);
        path_box.append(&menu_label);
        path_box.append(&edited_arrow);
        let path_menu = gtk::Button::builder()
            .child(&path_box)
            .hexpand(false)
            .halign(gtk::Align::Start)
            .valign(gtk::Align::Center)
            .has_frame(false)
            .css_classes(["flat", "file-edited-menu"])
            .build();
        let edited_rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
        edited_rows.add_css_class("file-edited-menu-rows");
        let edited_scroll = gtk::ScrolledWindow::builder()
            .child(&edited_rows)
            .hexpand(true)
            .vexpand(true)
            .propagate_natural_width(false)
            .propagate_natural_height(false)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .build();
        let clear_pins_icon = gtk::Image::from_icon_name("user-trash-symbolic");
        clear_pins_icon.set_pixel_size(16);
        let clear_pins = gtk::Button::builder()
            .child(&clear_pins_icon)
            .halign(gtk::Align::End)
            .valign(gtk::Align::Center)
            .has_frame(false)
            .sensitive(false)
            .visible(false)
            .css_classes(["flat", "file-edited-clear-pins"])
            .tooltip_text("Clear all pins")
            .build();
        clear_pins.update_property(&[gtk::accessible::Property::Label("Clear all pins")]);
        let copy_icon = gtk::Image::from_icon_name("edit-copy-symbolic");
        copy_icon.set_pixel_size(16);
        let copy_done = gtk::Label::builder()
            .label("Copied")
            .css_classes(["file-edited-copied-label"])
            .build();
        let copy_path_stack = gtk::Stack::builder()
            .hhomogeneous(false)
            .transition_type(gtk::StackTransitionType::Crossfade)
            .transition_duration(200)
            .build();
        copy_path_stack.add_named(&copy_icon, Some("copy"));
        copy_path_stack.add_named(&copy_done, Some("copied"));
        copy_path_stack.set_visible_child_name("copy");
        let copy_path = gtk::Button::builder()
            .child(&copy_path_stack)
            .has_frame(false)
            .valign(gtk::Align::Center)
            .halign(gtk::Align::Center)
            .visible(false)
            .sensitive(false)
            .tooltip_text(chrome::tooltip_with_shortcut("Copy path", "<Control>c"))
            .css_classes(["flat", "file-edited-copy-path"])
            .build();
        copy_path.update_property(&[gtk::accessible::Property::Label("Copy path")]);
        let copy_path_flash = Rc::new(RefCell::new(None));
        let header_pin = gtk::Button::from_icon_name("view-pin-symbolic");
        header_pin.set_has_frame(false);
        header_pin.set_valign(gtk::Align::Center);
        header_pin.set_visible(false);
        header_pin.set_tooltip_text(Some("Pin"));
        header_pin.add_css_class("flat");
        header_pin.add_css_class("file-edited-pin");
        header_pin.add_css_class("file-edited-header-pin");
        if let Some(image) = header_pin.child().and_downcast::<gtk::Image>() {
            image.set_pixel_size(16);
        }
        let edited_bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        edited_bar.add_css_class("file-edited-bar");
        edited_bar.set_overflow(gtk::Overflow::Hidden);
        edited_bar.append(&path_menu);
        edited_bar.append(&header_pin);
        edited_bar.append(&copy_path);
        edited_bar.append(&clear_pins);
        let edited_bar_slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        edited_bar_slot.set_halign(gtk::Align::Start);
        edited_bar_slot.set_valign(gtk::Align::Center);
        edited_bar_slot.add_css_class("file-edited-bar-slot");
        edited_bar_slot.append(&edited_bar);
        let pin_menu = gtk::Box::new(gtk::Orientation::Vertical, 0);
        pin_menu.add_css_class("worklist-menu");
        let pin_menu_btn = gtk::Button::builder()
            .label("Pin")
            .has_frame(false)
            .hexpand(true)
            .css_classes(["flat", "worklist-menu-item"])
            .build();
        let github_menu_btn = gtk::Button::builder()
            .label("Go to GitHub to Commit")
            .has_frame(false)
            .hexpand(true)
            .css_classes(["flat", "worklist-menu-item"])
            .build();
        pin_menu.append(&pin_menu_btn);
        pin_menu.append(&github_menu_btn);
        let pin_popover = gtk::Popover::builder()
            .autohide(true)
            .has_arrow(false)
            .child(&pin_menu)
            .css_classes(["worklist-menu"])
            .build();
        let pin_menu_rel: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let edited_panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
        edited_panel.add_css_class("file-edited-dropdown");
        edited_panel.set_overflow(gtk::Overflow::Hidden);
        edited_panel.set_can_target(false);
        edited_panel.set_opacity(0.0);
        edited_panel.set_visible(false);
        edited_panel.append(&edited_scroll);
        let edited_h = Rc::new(Cell::new(1));
        let edited_w = Rc::new(Cell::new(1));
        let edited_alloc = Rc::new(Cell::new(None));
        let path_stack = gtk::Stack::new();
        path_stack.set_hhomogeneous(false);
        path_stack.set_vhomogeneous(false);
        path_stack.set_hexpand(false);
        path_stack.set_halign(gtk::Align::Start);
        path_stack.set_valign(gtk::Align::Center);
        path_stack.add_named(&header, Some("plain"));
        path_stack.add_named(&edited_bar_slot, Some("menu"));
        path_stack.set_visible_child_name("plain");
        let path_slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        path_slot.set_hexpand(true);
        path_slot.set_halign(gtk::Align::Fill);
        path_slot.set_valign(gtk::Align::Center);
        path_slot.append(&path_stack);
        header_bar.append(&path_slot);
        let versions = header_versions_button();
        let versions_sizer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        versions_sizer.add_css_class("file-versions-sizer");
        versions_sizer.set_valign(gtk::Align::Center);
        versions_sizer.set_visible(false);
        let pdf_settings = header_pdf_settings_button();
        let pdf_settings_sizer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        pdf_settings_sizer.add_css_class("file-pdf-settings-sizer");
        pdf_settings_sizer.set_valign(gtk::Align::Center);
        pdf_settings_sizer.set_visible(false);
        let gitignore = GitignoreSync::new();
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
        md_mode_sizer.set_visible(false);
        header_bar.append(&md_mode_sizer);
        header_bar.append(&gitignore.sizer);
        // Far right, after the view-mode cluster. The cluster grows toward the
        // path, so Versions stays put. The PDF gear sits immediately left of
        // Versions and is hidden for every other file. Sync tracking shows
        // only for a .gitignore, so that slot and the gear are never both up.
        header_bar.append(&pdf_settings_sizer);
        header_bar.append(&versions_sizer);
        let file_actions = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        file_actions.add_css_class("file-actions");
        file_actions.set_valign(gtk::Align::Center);
        file_actions.set_visible(false);
        file_actions.append(&save);
        let file_actions_sizer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        file_actions_sizer.add_css_class("file-actions-sizer");
        file_actions_sizer.set_valign(gtk::Align::Center);
        file_actions_sizer.set_margin_end(FILE_ACTIONS_PATH_PAD);
        file_actions_sizer.set_visible(false);
        let index_btn = header_index_toggle(&chrome::tooltip_with_shortcut("Index", "<Control>i"));
        index_btn.set_active(settings::show_index(settings));
        let index_sizer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        index_sizer.add_css_class("md-index-toggle-sizer");
        index_sizer.set_valign(gtk::Align::Center);
        index_sizer.set_visible(false);
        let nav_back = header_icon_button(
            "go-previous-symbolic",
            &chrome::tooltip_with_shortcut("Back", "<Alt>Left"),
            "Back",
        );
        nav_back.add_css_class("file-nav-back");
        nav_back.remove_css_class("circular");
        let nav_forward = header_icon_button(
            "go-next-symbolic",
            &chrome::tooltip_with_shortcut("Forward", "<Alt>Right"),
            "Forward",
        );
        nav_forward.add_css_class("file-nav-forward");
        nav_forward.remove_css_class("circular");
        let nav_back_sizer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        nav_back_sizer.add_css_class("file-nav-back-sizer");
        nav_back_sizer.set_valign(gtk::Align::Center);
        nav_back_sizer.set_visible(false);
        let nav_forward_sizer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        nav_forward_sizer.add_css_class("file-nav-forward-sizer");
        nav_forward_sizer.set_valign(gtk::Align::Center);
        nav_forward_sizer.set_margin_end(6);
        nav_forward_sizer.set_visible(false);
        header_bar.prepend(&file_actions_sizer);
        header_bar.prepend(&redo_sizer);
        header_bar.prepend(&undo_sizer);
        header_bar.prepend(&index_sizer);
        header_bar.prepend(&nav_forward_sizer);
        header_bar.prepend(&nav_back_sizer);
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
        header_row.add_overlay(&undo);
        header_row.set_clip_overlay(&undo, false);
        header_row.add_overlay(&redo);
        header_row.set_clip_overlay(&redo, false);
        header_row.add_overlay(&nav_back);
        header_row.set_clip_overlay(&nav_back, false);
        header_row.add_overlay(&nav_forward);
        header_row.set_clip_overlay(&nav_forward, false);
        header_row.add_overlay(&index_btn);
        header_row.set_clip_overlay(&index_btn, false);
        header_row.add_overlay(&pdf_settings);
        header_row.set_clip_overlay(&pdf_settings, false);
        header_row.add_overlay(&versions);
        header_row.set_clip_overlay(&versions, false);
        header_row.add_overlay(&gitignore.button);
        header_row.set_clip_overlay(&gitignore.button, false);
        header_row.add_overlay(&md_mode);
        header_row.set_clip_overlay(&md_mode, false);
        let undo_anchor_half = Rc::new(Cell::new(false));
        let undo_anchor = undo_anchor_half.clone();
        let gitignore_sizer = gitignore.sizer.clone();
        header_row.connect_get_child_position(clone!(
            #[strong]
            md_mode_sizer,
            #[strong]
            file_actions_sizer,
            #[strong]
            nav_back_sizer,
            #[strong]
            nav_forward_sizer,
            #[strong]
            index_sizer,
            #[strong]
            undo_sizer,
            #[strong]
            redo_sizer,
            #[strong]
            versions_sizer,
            #[strong]
            pdf_settings_sizer,
            #[strong]
            gitignore_sizer,
            move |overlay, child| {
                let (slot, from_end) = if child.has_css_class("md-mode") {
                    (md_mode_sizer.compute_bounds(overlay)?, true)
                } else if child.has_css_class("file-nav-back") {
                    (nav_back_sizer.compute_bounds(overlay)?, false)
                } else if child.has_css_class("file-nav-forward") {
                    (nav_forward_sizer.compute_bounds(overlay)?, false)
                } else if child.has_css_class("file-undo") || child.has_css_class("file-redo") {
                    if undo_anchor.get() {
                        let origin = md_split_editor_x(0.0, overlay.width()) + FILE_CHROME_END_PAD;
                        let x0 = if child.has_css_class("file-redo") {
                            origin + UNDO_SLOT
                        } else {
                            origin
                        };
                        let (_, nat_w, _, _) = child.measure(gtk::Orientation::Horizontal, -1);
                        let (_, nat_h, _, _) = child.measure(gtk::Orientation::Vertical, -1);
                        let w = nat_w.max(1);
                        let h = nat_h.max(1);
                        let y = ((overlay.height() - h) / 2).max(0);
                        return Some(gtk::gdk::Rectangle::new(x0, y, w, h));
                    }
                    let slot = if child.has_css_class("file-redo") {
                        redo_sizer.compute_bounds(overlay)?
                    } else {
                        undo_sizer.compute_bounds(overlay)?
                    };
                    (slot, false)
                } else if child.has_css_class("md-index-toggle") {
                    (index_sizer.compute_bounds(overlay)?, false)
                } else if child.has_css_class("gitignore-sync") {
                    // Right edge of the 168px slot, beside Versions. The spare
                    // width stays toward the path, so Comparing… does not jump.
                    (gitignore_sizer.compute_bounds(overlay)?, true)
                } else if child.has_css_class("file-pdf-settings") {
                    (pdf_settings_sizer.compute_bounds(overlay)?, false)
                } else if child.has_css_class("file-versions") {
                    (versions_sizer.compute_bounds(overlay)?, false)
                } else if child.has_css_class("file-actions") {
                    (file_actions_sizer.compute_bounds(overlay)?, false)
                } else {
                    return None;
                };
                let (_, nat_w, _, _) = child.measure(gtk::Orientation::Horizontal, -1);
                let (_, nat_h, _, _) = child.measure(gtk::Orientation::Vertical, -1);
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
            md_mode_sizer,
            #[strong]
            header_row,
            move |_, _, _| {
                md_mode.add_css_class("md-mode-expanded");
                md_mode_sizer.add_css_class("md-mode-expanded");
                header_row.queue_allocate();
            }
        ));
        md_mode_motion.connect_leave(clone!(
            #[strong]
            md_mode,
            #[strong]
            md_mode_sizer,
            #[strong]
            header_row,
            move |_| {
                md_mode.remove_css_class("md-mode-expanded");
                md_mode_sizer.remove_css_class("md-mode-expanded");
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
        let live_buf = LiveBuffer::new(buf.clone());
        let scratch = buf.clone();
        let search_ctx = Rc::new(RefCell::new(sourceview5::SearchContext::new(
            &buf,
            Some(&search_settings),
        )));
        search_ctx.borrow().set_highlight(false);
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
            live_buf,
            move |entry| {
                let text = entry.text();
                if text.is_empty() {
                    search_settings.set_search_text(None);
                    return;
                }
                search_settings.set_search_text(Some(text.as_str()));
                find_in_live(&search_ctx, &live_buf, &view, FindDir::FromSelectionStart);
            }
        ));
        find_entry.connect_activate(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            live_buf,
            move |_| find_in_live(&search_ctx, &live_buf, &view, FindDir::Next)
        ));
        find_entry.connect_next_match(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            live_buf,
            move |_| find_in_live(&search_ctx, &live_buf, &view, FindDir::Next)
        ));
        find_entry.connect_previous_match(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            live_buf,
            move |_| find_in_live(&search_ctx, &live_buf, &view, FindDir::Prev)
        ));
        prev.connect_clicked(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            live_buf,
            move |_| find_in_live(&search_ctx, &live_buf, &view, FindDir::Prev)
        ));
        next.connect_clicked(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            live_buf,
            move |_| find_in_live(&search_ctx, &live_buf, &view, FindDir::Next)
        ));
        case_btn.connect_toggled(clone!(
            #[strong]
            search_settings,
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            live_buf,
            move |btn| {
                search_settings.set_case_sensitive(btn.is_active());
                find_in_live(&search_ctx, &live_buf, &view, FindDir::FromSelectionStart);
            }
        ));
        replace_one.connect_clicked(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            live_buf,
            #[strong]
            replace_entry,
            move |_| {
                replace_in_live(&search_ctx, &live_buf, &view, replace_entry.text().as_str());
            }
        ));
        replace_all.connect_clicked(clone!(
            #[strong]
            search_ctx,
            #[strong]
            replace_entry,
            move |_| replace_all_live(&search_ctx, replace_entry.text().as_str())
        ));
        replace_entry.connect_activate(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            live_buf,
            move |entry| {
                replace_in_live(&search_ctx, &live_buf, &view, entry.text().as_str());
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
                    search_ctx.borrow().set_highlight(false);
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
                search_ctx.borrow().set_highlight(false);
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
        let (empty_title, empty_body) = crate::window::tree_empty_copy();
        let empty = adw::StatusPage::builder()
            .title(empty_title)
            .description(empty_body)
            .icon_name("document-open-symbolic")
            .build();
        let binary = adw::StatusPage::builder()
            .title("Binary file")
            .description("This path is binary and is not shown as text.")
            .icon_name("folder-documents-symbolic")
            .build();
        let media = MediaView::new();
        let md_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        md_box.add_css_class("repo-md");
        md_box.set_hexpand(true);
        md_box.set_valign(gtk::Align::Start);
        // 46rem at the document 11pt size. A wider pane centers the column.
        // Below the cap the child gets the full allocation, so Split and
        // Tools still reflow the prose. The cap is not copied from the
        // scroll width (an early width used to stick and center a sliver).
        let md_clamp = adw::Clamp::builder()
            .maximum_size(MD_PREVIEW_CLAMP_PT)
            .tightening_threshold(MD_PREVIEW_CLAMP_PT)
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
        let md_index = MdIndex::new();
        let preview_slide = PreviewSlideLayout::fill_span(INDEX_WIDTH);
        let preview_clip = wrap_preview_idle(&md_split, &preview_slide);
        let work_page = gtk::Overlay::new();
        work_page.add_css_class("md-work-page");
        work_page.set_hexpand(true);
        work_page.set_vexpand(true);
        work_page.set_overflow(gtk::Overflow::Hidden);
        work_page.set_child(Some(&preview_clip));
        work_page.add_overlay(md_index.widget());
        work_page.connect_get_child_position(clone!(
            #[strong]
            md_index,
            move |overlay, child| {
                if !child.has_css_class("md-index") {
                    return None;
                }
                let span = INDEX_WIDTH;
                let mut x = crate::slide::span_slide_x(md_index.slide_progress(), span);
                if overlay.direction() == gtk::TextDirection::Rtl {
                    x = f64::from(overlay.width() - span) - x;
                }
                Some(gtk::gdk::Rectangle::new(
                    x.round() as i32,
                    0,
                    span,
                    overlay.height().max(1),
                ))
            }
        ));
        let pages = gtk::Stack::new();
        pages.add_named(&empty, Some("none"));
        pages.add_named(&work_page, Some("work"));
        pages.add_named(&binary, Some("binary"));
        pages.add_named(&media.root, Some("media"));
        let (
            compare_layout,
            compare_split,
            compare_left_buf,
            compare_right_buf,
            compare_left_view,
            compare_right_view,
            compare_left_scroll,
            compare_right_scroll,
            compare_left_title,
            compare_right_title,
        ) = build_compare_page(settings, wrap_text.clone(), slide_wrap_frozen.clone());
        pages.add_named(&compare_split, Some("compare"));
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
        let on_undo: Rc<RefCell<Option<Rc<dyn Fn(bool, bool)>>>> = Rc::new(RefCell::new(None));
        let undo_settle_armed = Rc::new(Cell::new(false));
        let history_applying = Rc::new(Cell::new(false));
        let history_redo = Rc::new(Cell::new(false));
        let undo_files: Rc<RefCell<HashMap<PathBuf, FileUndo>>> =
            Rc::new(RefCell::new(HashMap::new()));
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
            heading_at: Rc::new(RefCell::new(Vec::new())),
            y_cache: Rc::new(RefCell::new(None)),
            on_open_path: Rc::new(RefCell::new(None)),
            pending_fragment: Rc::new(RefCell::new(None)),
            fill_gen: Rc::new(Cell::new(0)),
            painted_blocks: Rc::new(RefCell::new(Vec::new())),
            scroll_hold: Rc::new(Cell::new(false)),
            fill_scroll: Rc::new(Cell::new(PreviewFillScroll::Preserve)),
            link_popover: Rc::new(RefCell::new(None)),
        };
        let show_index = settings::show_index(settings);
        let pane = Self {
            stack,
            pages,
            empty,
            binary,
            media,
            preview_host: registry::PreviewHost::new(),
            header,
            menu_label,
            path_menu,
            edited_panel,
            edited_rows,
            edited_scroll,
            edited_rows_shown: Rc::new(RefCell::new(Vec::new())),
            edited_rows_n: Rc::new(Cell::new(-1)),
            edited_h,
            edited_w,
            edited_alloc,
            menu_host: Rc::new(RefCell::new(None)),
            edited_full: Rc::new(Cell::new(1)),
            edited_target: Rc::new(Cell::new(0)),
            edited_open: Rc::new(Cell::new(false)),
            edited_nav: Rc::new(Cell::new(None)),
            edited_intent: Rc::new(RefCell::new(None)),
            edited_anim: Rc::new(RefCell::new(None)),
            edited_anim_gen: Rc::new(Cell::new(0)),
            on_edited_menu_active: Rc::new(RefCell::new(None)),
            on_pins_changed: Rc::new(RefCell::new(None)),
            on_worklist_open: Rc::new(RefCell::new(None)),
            path_stack,
            path_slot,
            edited_bar_slot,
            edited_arrow,
            edited_candidates: Rc::new(RefCell::new(Vec::new())),
            edited_root: Rc::new(RefCell::new(None)),
            edited_pins: Rc::new(RefCell::new(Vec::new())),
            edited_hover: Rc::new(Cell::new(None)),
            edited_bar,
            edited_bar_rest: Rc::new(Cell::new(0)),
            clear_pins,
            copy_path,
            copy_path_stack,
            copy_path_flash,
            header_pin,
            pin_popover,
            pin_menu_btn,
            github_menu_btn,
            pin_menu_rel,
            on_worklist_github: Rc::new(RefCell::new(None)),
            on_edited_file: Rc::new(RefCell::new(None)),
            header_row,
            header_path,
            buf: live_buf,
            scratch,
            view,
            undo_files,
            original,
            on_dirty,
            on_undo,
            undo_settle_armed,
            history_applying,
            disk_reload: Rc::new(Cell::new(false)),
            external_warn: Rc::new(RefCell::new(None)),
            media_stamp: Rc::new(Cell::new(None)),
            history_redo,
            undo_flush: Rc::new(RefCell::new(None)),
            undo_dropped: Rc::new(RefCell::new(std::collections::HashSet::new())),
            undo_anchor_half: undo_anchor_half.clone(),
            undo,
            redo,
            undo_sizer,
            redo_sizer,
            save,
            nav_back,
            nav_forward,
            nav_back_sizer,
            nav_forward_sizer,
            file_nav: Rc::new(RefCell::new(FileNavHistory::default())),
            nav_walk: Rc::new(Cell::new(false)),
            versions,
            versions_commits: Rc::new(RefCell::new(Vec::new())),
            versions_index: Rc::new(Cell::new(0)),
            versions_syncing: Rc::new(Cell::new(false)),
            versions_sizer,
            pdf_settings,
            pdf_settings_sizer,
            gitignore,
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
            index_btn,
            index_sizer,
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
            md_view_session: Rc::new(Cell::new(MdViewMode::Split)),
            tools_overlay: Rc::new(Cell::new(false)),
            tools_wide: Rc::new(Cell::new(false)),
            md_view_syncing: Rc::new(Cell::new(false)),
            md_workdir,
            md_painted,
            embedded_help: Rc::new(Cell::new(false)),
            md_nav,
            scroll_sync: Rc::new(Cell::new(settings::scroll_sync(settings))),
            scroll_lock: Rc::new(Cell::new(false)),
            scroll_gate: Rc::new(RefCell::new(ScrollGate::default())),
            last_anchor: Rc::new(Cell::new(ScrollAnchor::ratio(0.0))),
            last_driver: Rc::new(Cell::new(ScrollDriver::Viewer)),
            restore_gen: Rc::new(Cell::new(0)),
            open_top_gen: Rc::new(Cell::new(0)),
            on_tools_column: Rc::new(RefCell::new(None)),
            pending_scroll: Rc::new(Cell::new(None)),
            viewer_ignore: Rc::new(Cell::new(0)),
            viewer_queued: Rc::new(Cell::new(false)),
            last_edit: Rc::new(Cell::new(None)),
            autosave_source: Rc::new(RefCell::new(None)),
            on_autosave: Rc::new(RefCell::new(None)),
            editing_frozen: Rc::new(Cell::new(false)),
            preview_rebuild_queued: Rc::new(Cell::new(false)),
            md_index,
            show_index: Rc::new(Cell::new(show_index)),
            index_tools_progress: Rc::new(Cell::new(0.0)),
            index_hide_progress: Rc::new(Cell::new(if show_index { 0.0 } else { 1.0 })),
            index_slide_anim: Rc::new(RefCell::new(None)),
            index_slide_gen: Rc::new(Cell::new(0)),
            index_kind: Rc::new(Cell::new(IndexKind::Panel)),
            index_pointer_inside: Rc::new(Cell::new(false)),
            index_hide_gen: Rc::new(Cell::new(0)),
            index_width_tick: Rc::new(Cell::new(false)),
            index_last_preview_width: Rc::new(Cell::new(0)),
            work_page,
            preview_slide,
            compare_layout,
            compare_split,
            compare_left_buf,
            compare_right_buf,
            compare_left_view,
            compare_right_view,
            compare_left_scroll,
            compare_right_scroll,
            compare_left_title,
            compare_right_title,
            compare_pair: Rc::new(RefCell::new(None)),
            compare_anim: Rc::new(RefCell::new(None)),
            compare_anim_gen: Rc::new(Cell::new(0)),
        };
        let watch = pane.clone();
        pane.header_row
            .connect_notify_local(Some("width"), move |_, _| watch.sync_path_cap());
        let watch = pane.clone();
        pane.edited_bar_slot
            .connect_map(move |_| watch.sync_edited_bar_use());
        let watch = pane.clone();
        pane.edited_bar_slot
            .connect_unmap(move |_| watch.sync_edited_bar_use());
        pane.path_menu.connect_clicked(clone!(
            #[strong]
            pane,
            move |_| pane.toggle_edited_menu()
        ));
        pane.clear_pins.connect_clicked(clone!(
            #[strong]
            pane,
            move |_| pane.clear_worklist_pins()
        ));
        pane.copy_path.connect_clicked(clone!(
            #[strong]
            pane,
            move |_| pane.copy_header_path()
        ));
        let copy_flash = pane.copy_path_flash.clone();
        pane.copy_path.connect_destroy(move |_| {
            if let Some(id) = copy_flash.borrow_mut().take() {
                id.remove();
            }
        });
        pane.header_pin.connect_clicked(clone!(
            #[strong]
            pane,
            move |_| {
                let Some(rel) = pane
                    .current_rel
                    .borrow()
                    .as_ref()
                    .and_then(|path| path.to_str().map(str::to_owned))
                else {
                    return;
                };
                pane.toggle_pin_rel(&rel);
            }
        ));
        pane.pin_menu_btn.connect_clicked(clone!(
            #[strong]
            pane,
            move |_| {
                let rel = pane.pin_menu_rel.borrow().clone();
                pane.pin_popover.popdown();
                if let Some(rel) = rel {
                    pane.toggle_pin_rel(&rel);
                }
            }
        ));
        pane.github_menu_btn.connect_clicked(clone!(
            #[strong]
            pane,
            move |_| {
                let rel = pane.pin_menu_rel.borrow().clone();
                pane.pin_popover.popdown();
                pane.close_edited_menu();
                if let Some(rel) = rel {
                    if let Some(hook) = pane.on_worklist_github.borrow().clone() {
                        hook(&rel);
                    }
                }
            }
        ));
        pane.buf.connect_changed(clone!(
            #[strong]
            pane,
            move |_| {
                pane.last_edit.set(Some(Instant::now()));
                pane.sync_dirty_while_typing();
                pane.push_scroll_sync();
                pane.schedule_markdown_preview_rebuild();
            }
        ));
        let mouse_back = gtk::GestureClick::new();
        mouse_back.set_button(FILE_NAV_MOUSE_BACK);
        mouse_back.set_propagation_phase(gtk::PropagationPhase::Capture);
        mouse_back.connect_pressed(clone!(
            #[strong]
            pane,
            move |gesture, n_press, _, _| {
                if n_press != 1 || !pane.file_nav_actions() || pane.peek_file_nav().is_none() {
                    return;
                }
                pane.nav_back.emit_clicked();
                gesture.set_state(gtk::EventSequenceState::Claimed);
            }
        ));
        pane.stack.add_controller(mouse_back);
        let mouse_forward = gtk::GestureClick::new();
        mouse_forward.set_button(FILE_NAV_MOUSE_FORWARD);
        mouse_forward.set_propagation_phase(gtk::PropagationPhase::Capture);
        mouse_forward.connect_pressed(clone!(
            #[strong]
            pane,
            move |gesture, n_press, _, _| {
                if n_press != 1
                    || !pane.file_nav_actions()
                    || pane.peek_file_nav_forward().is_none()
                {
                    return;
                }
                pane.nav_forward.emit_clicked();
                gesture.set_state(gtk::EventSequenceState::Claimed);
            }
        ));
        pane.stack.add_controller(mouse_forward);
        pane.viewer_btn.connect_toggled(clone!(
            #[strong]
            pane,
            move |btn| {
                if pane.md_view_syncing.get() || !btn.is_active() {
                    return;
                }
                pane.choose_md_view(MdViewMode::Preview);
            }
        ));
        pane.split_btn.connect_toggled(clone!(
            #[strong]
            pane,
            move |btn| {
                if pane.md_view_syncing.get() || !btn.is_active() {
                    return;
                }
                pane.choose_md_view(MdViewMode::Split);
            }
        ));
        pane.editor_btn.connect_toggled(clone!(
            #[strong]
            pane,
            move |btn| {
                if pane.md_view_syncing.get() || !btn.is_active() {
                    return;
                }
                pane.choose_md_view(MdViewMode::Editor);
            }
        ));
        pane.gitignore.wire();
        pane.wire_pdf_settings(settings);
        pane.wire_markdown_scroll(settings);
        pane.wire_open_top_cancel();
        pane.md_index.connect_jump({
            let pane = pane.clone();
            move |line| pane.reveal_heading(line)
        });
        let index_bound = settings.is_some_and(|settings| {
            settings::bind_active(settings, KEY_SHOW_INDEX, &pane.index_btn, "active", false)
        });
        if !index_bound {
            pane.index_btn.connect_toggled(clone!(
                #[strong]
                pane,
                move |btn| {
                    if pane.md_view_syncing.get() {
                        return;
                    }
                    let next = btn.is_active();
                    if next == pane.show_index.get() {
                        return;
                    }
                    pane.show_index.set(next);
                    pane.play_index_slide(if next { 0.0 } else { 1.0 });
                }
            ));
        }
        pane.sync_index_visible();
        pane.work_page.connect_map(clone!(
            #[strong]
            pane,
            move |_| pane.start_index_width_watch()
        ));
        pane.start_index_width_watch();
        let index_motion = gtk::EventControllerMotion::new();
        index_motion.connect_enter(clone!(
            #[strong]
            pane,
            move |_, _, _| {
                pane.index_pointer_inside.set(true);
                pane.cancel_index_overlay_hide();
            }
        ));
        index_motion.connect_leave(clone!(
            #[strong]
            pane,
            move |_| {
                pane.index_pointer_inside.set(false);
                pane.schedule_index_overlay_hide();
            }
        ));
        pane.md_index.widget().add_controller(index_motion);
        if let Some(preview) = pane.work_page.child() {
            let click = gtk::GestureClick::new();
            click.connect_pressed(clone!(
                #[strong]
                pane,
                move |_, _, _, _| pane.dismiss_index_overlay()
            ));
            preview.add_controller(click);
            let doc_motion = gtk::EventControllerMotion::new();
            doc_motion.connect_enter(clone!(
                #[strong]
                pane,
                move |_, _, _| pane.schedule_index_overlay_hide()
            ));
            preview.add_controller(doc_motion);
        }
        pane
    }

    fn wire_pdf_settings(&self, settings: Option<&gio::Settings>) {
        let token = settings::pdf_default_zoom(settings);
        self.media
            .set_pdf_automatic_choice(PdfAutomaticChoice::from_token(&token));
        let popover = gtk::Popover::new();
        popover.add_css_class("file-pdf-settings");
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.set_width_request(PDF_SETTINGS_POPOVER_PX);
        let title = gtk::Label::new(Some("Default zoom"));
        title.add_css_class("dim-label");
        title.add_css_class("file-pdf-settings-title");
        title.set_halign(gtk::Align::Start);
        title.set_xalign(0.0);
        column.append(&title);
        let choices = [
            ("fit-width", "Fit width"),
            ("fit-page", "Fit page"),
            ("100", "100%"),
            ("125", "125%"),
            ("150", "150%"),
            ("200", "200%"),
        ];
        let mut rows: Vec<(String, gtk::CheckButton)> = Vec::new();
        let mut group: Option<gtk::CheckButton> = None;
        for (name, label) in choices {
            let row = gtk::CheckButton::with_label(label);
            row.add_css_class("file-pdf-settings-row");
            row.set_widget_name(name);
            if let Some(first) = group.as_ref() {
                row.set_group(Some(first));
            } else {
                group = Some(row.clone());
            }
            column.append(&row);
            rows.push((name.to_string(), row));
        }
        let rule = gtk::Separator::new(gtk::Orientation::Horizontal);
        column.append(&rule);
        let reset = gtk::Button::with_label("Reset to default");
        reset.add_css_class("flat");
        reset.add_css_class("file-pdf-settings-reset");
        reset.set_widget_name("pdf-zoom-reset");
        column.append(&reset);
        popover.set_child(Some(&column));
        self.pdf_settings.set_popover(Some(&popover));
        let syncing = Rc::new(Cell::new(false));
        let rows_paint = rows.clone();
        let reset_paint = reset.clone();
        let media = self.media.clone();
        let syncing_paint = syncing.clone();
        let paint = Rc::new(move |token: String| {
            syncing_paint.set(true);
            for (name, row) in &rows_paint {
                if name == &token && !row.is_active() {
                    row.set_active(true);
                }
            }
            let at_default = token == "100";
            reset_paint.set_sensitive(!at_default);
            if at_default {
                reset_paint.set_tooltip_text(Some("Already the default (100%)"));
            } else {
                reset_paint.set_tooltip_text(None);
            }
            syncing_paint.set(false);
            media.set_pdf_automatic_choice(PdfAutomaticChoice::from_token(&token));
        });
        (*paint)(token);
        let watched = settings.cloned().or_else(settings::load);
        for (name, row) in &rows {
            let paint = paint.clone();
            let name = name.clone();
            let syncing = syncing.clone();
            let watched = watched.clone();
            row.connect_toggled(move |btn| {
                if syncing.get() || !btn.is_active() {
                    return;
                }
                let Some(settings) = watched.clone() else {
                    (*paint)(settings::pdf_default_zoom(None));
                    return;
                };
                if settings::set_pdf_default_zoom(&settings, &name).is_err() {
                    let current = settings::pdf_default_zoom(Some(&settings));
                    (*paint)(current);
                }
            });
        }
        let syncing_reset = syncing.clone();
        let watched_reset = watched.clone();
        reset.connect_clicked(move |_| {
            if syncing_reset.get() {
                return;
            }
            let Some(settings) = watched_reset.clone() else {
                return;
            };
            let _ = settings::reset_pdf_options(&settings);
        });
        if let Some(settings) = watched {
            if settings::key_ready(&settings, KEY_PDF_DEFAULT_ZOOM) {
                let paint = paint.clone();
                settings.connect_changed(Some(KEY_PDF_DEFAULT_ZOOM), move |settings, _| {
                    let token = settings::pdf_default_zoom(Some(settings));
                    (*paint)(token);
                });
            }
        }
    }

    fn wire_markdown_scroll(&self, settings: Option<&gio::Settings>) {
        self.file_scroll.vadjustment().connect_value_changed({
            let pane = self.clone();
            move |_| {
                if pane.hold_open_top() {
                    return;
                }
                pane.arm_editor_scroll();
            }
        });
        self.md_nav.md_scroll.vadjustment().connect_value_changed({
            let pane = self.clone();
            move |_| pane.on_viewer_scroll()
        });
        self.md_nav.md_scroll.vadjustment().connect_changed({
            let pane = self.clone();
            move |_| {
                pane.md_nav.y_cache.replace(None);
            }
        });
        let Some(settings) = settings.cloned() else {
            return;
        };
        if !settings::key_ready(&settings, KEY_SHOW_INDEX) {
            return;
        }
        settings.connect_changed(Some(KEY_SHOW_INDEX), {
            let pane = self.clone();
            move |settings, _| {
                pane.show_index.set(settings::show_index(Some(settings)));
                pane.play_index_slide(if pane.show_index.get() { 0.0 } else { 1.0 });
            }
        });
    }

    /// Wheel and scrollbar input end the open-at-top pin. A coasting fling does not.
    fn wire_open_top_cancel(&self) {
        let scroll_events =
            gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        scroll_events.set_propagation_phase(gtk::PropagationPhase::Capture);
        scroll_events.connect_scroll({
            let pane = self.clone();
            move |_, _, _| {
                pane.open_top_gen.set(0);
                glib::Propagation::Proceed
            }
        });
        self.view.add_controller(scroll_events);
        let click = gtk::GestureClick::new();
        click.set_button(1);
        click.connect_pressed({
            let pane = self.clone();
            move |_, _, _, _| {
                pane.open_top_gen.set(0);
            }
        });
        self.file_scroll.vscrollbar().add_controller(click);
    }

    /// While a new file is opening, put back a coasting scroll that is not at the top.
    fn hold_open_top(&self) -> bool {
        if self.open_top_gen.get() == 0 {
            return false;
        }
        let adj = self.file_scroll.vadjustment();
        if adj.value() > 0.5 {
            adj.set_value(0.0);
        }
        true
    }

    #[must_use]
    fn scroll_sync_live(&self) -> bool {
        self.scroll_sync.get()
            && self.md_view.get() == MdViewMode::Split
            && !self.covering_split.get()
            && self.preview_visible()
            && self.editor_visible()
    }

    fn push_scroll_sync(&self) {
        if !self.scroll_sync_live() {
            return;
        }
        self.arm_editor_scroll();
    }

    fn arm_editor_scroll(&self) {
        if self.scroll_lock.get() {
            return;
        }
        if !self.md_mode.is_visible() || !self.editor_visible() {
            return;
        }
        if self.scroll_gate.borrow_mut().on_pulse() != ScrollCue::Flush {
            return;
        }
        let pane = self.clone();
        glib::timeout_add_local_once(SCROLL_FRAME, move || {
            if pane.scroll_gate.borrow_mut().on_timer() {
                pane.flush_editor_scroll();
            }
        });
    }

    fn flush_editor_scroll(&self) {
        if self.scroll_lock.get() || self.md_nav.scroll_hold.get() {
            return;
        }
        if !pane::tools_slide_at_rest(self.index_tools_progress.get()) {
            return;
        }
        let lines = self.heading_line_numbers();
        let anchor = if self.prefer_caret() {
            editor_scroll::editor_caret_anchor(&self.view, &lines)
        } else {
            editor_scroll::editor_scroll_anchor(&self.view, &lines)
        };
        self.md_index.follow_heading(anchor.current_heading());
        let record = scroll_sync::records_editor_scroll(
            self.covering_split.get(),
            self.covering_editor_front.get(),
        ) && self.md_view.get() != MdViewMode::Preview;
        let live = self.scroll_sync_live();
        if !live {
            if record && anchor != self.last_anchor.get() {
                self.last_anchor.set(anchor);
                self.last_driver.set(ScrollDriver::Editor);
                if scroll_sync::follow_stacked_peer(self.scroll_sync.get(), live, record)
                    && self.preview_visible()
                {
                    self.apply_anchor_to_viewer(anchor);
                }
            }
            return;
        }
        if anchor == self.last_anchor.get() {
            return;
        }
        self.last_driver.set(ScrollDriver::Editor);
        self.apply_anchor_to_viewer(anchor);
    }

    #[must_use]
    fn prefer_caret(&self) -> bool {
        editor_scroll::prefer_caret_elapsed(self.last_edit.get().map(|t| t.elapsed()))
    }

    fn on_viewer_scroll(&self) {
        if self.md_nav.scroll_hold.get() {
            return;
        }
        let ignore = self.viewer_ignore.get();
        if ignore > 0 {
            self.viewer_ignore.set(ignore.saturating_sub(1));
            return;
        }
        if self.scroll_lock.get() || !self.preview_visible() {
            return;
        }
        if self.viewer_queued.get() {
            return;
        }
        self.viewer_queued.set(true);
        let pane = self.clone();
        glib::idle_add_local_once(move || {
            pane.viewer_queued.set(false);
            pane.flush_viewer_scroll();
        });
    }

    fn flush_viewer_scroll(&self) {
        if self.scroll_lock.get() || !self.preview_visible() {
            return;
        }
        if !pane::tools_slide_at_rest(self.index_tools_progress.get()) {
            return;
        }
        let points = self.viewer_heading_points();
        let anchor =
            preview_scroll::preview_scroll_anchor(&self.md_nav.md_scroll, &self.md_box, &points);
        self.md_index.follow_heading(anchor.current_heading());
        let record = scroll_sync::records_viewer_scroll(
            self.covering_split.get(),
            self.covering_editor_front.get(),
        ) && self.md_view.get() != MdViewMode::Editor;
        let live = self.scroll_sync_live();
        if !live {
            if record && anchor != self.last_anchor.get() {
                self.last_anchor.set(anchor);
                self.last_driver.set(ScrollDriver::Viewer);
                if scroll_sync::follow_stacked_peer(self.scroll_sync.get(), live, record)
                    && self.editor_visible()
                {
                    self.apply_anchor_to_editor(anchor);
                }
            }
            return;
        }
        if anchor == self.last_anchor.get() {
            return;
        }
        self.last_driver.set(ScrollDriver::Viewer);
        self.apply_anchor_to_editor(anchor);
    }

    fn apply_anchor_to_editor(&self, anchor: ScrollAnchor) {
        self.scroll_lock.set(true);
        if let Some(adj) = self.view.vadjustment() {
            editor_scroll::apply_anchor_to_editor(
                &self.view,
                &adj,
                &self.heading_line_numbers(),
                anchor,
            );
        }
        self.last_anchor.set(anchor);
        self.scroll_lock.set(false);
    }

    fn apply_anchor_to_viewer(&self, anchor: ScrollAnchor) {
        self.scroll_lock.set(true);
        self.viewer_ignore.set(2);
        let points = self.viewer_heading_points();
        preview_scroll::apply_anchor_to_preview(
            &self.md_nav.md_scroll,
            &self.md_box,
            &points,
            anchor,
        );
        self.last_anchor.set(anchor);
        self.scroll_lock.set(false);
    }

    fn restore_scroll_sync(&self) {
        self.begin_restore_scroll(false);
    }

    fn restore_scroll_after_uncover(&self) {
        self.md_nav.y_cache.replace(None);
        self.viewer_ignore.set(2);
        self.begin_restore_scroll(true);
    }

    fn begin_restore_scroll(&self, uncover: bool) {
        if !self.scroll_sync.get() {
            self.scroll_lock.set(false);
            return;
        }
        self.scroll_lock.set(true);
        let gen = self.restore_gen.get().wrapping_add(1);
        self.restore_gen.set(gen);
        self.schedule_restore_scroll(gen, SCROLL_PLACE_TRIES, uncover);
    }

    fn schedule_restore_scroll(&self, gen: u32, tries: u8, uncover: bool) {
        let pane = self.clone();
        glib::idle_add_local_once(move || {
            if pane.restore_gen.get() != gen {
                return;
            }
            let target = if uncover {
                scroll_sync::restore_uncover(
                    pane.scroll_sync.get(),
                    pane.preview_visible(),
                    pane.editor_visible(),
                )
            } else {
                scroll_sync::restore_peer(
                    pane.scroll_sync.get(),
                    pane.last_driver.get(),
                    pane.preview_visible(),
                    pane.editor_visible(),
                )
            };
            if target == RestoreTarget::None {
                pane.scroll_lock.set(false);
                return;
            }
            let need_editor = matches!(target, RestoreTarget::Editor | RestoreTarget::Both);
            let need_viewer = matches!(target, RestoreTarget::Viewer | RestoreTarget::Both);
            let editor_ready = !need_editor || pane.view.visible_rect().height() > 0;
            let viewer_ready =
                !need_viewer || pane.md_nav.md_scroll.vadjustment().page_size() > 0.0;
            if !(editor_ready && viewer_ready) && tries > 0 {
                pane.schedule_restore_scroll(gen, tries.saturating_sub(1), uncover);
                return;
            }
            let anchor = pane.last_anchor.get();
            if need_editor {
                if let Some(adj) = pane.view.vadjustment() {
                    editor_scroll::apply_anchor_to_editor(
                        &pane.view,
                        &adj,
                        &pane.heading_line_numbers(),
                        anchor,
                    );
                }
            }
            if need_viewer {
                pane.viewer_ignore.set(2);
                let points = pane.viewer_heading_points();
                preview_scroll::apply_anchor_to_preview(
                    &pane.md_nav.md_scroll,
                    &pane.md_box,
                    &points,
                    anchor,
                );
            }
            pane.md_index.follow_heading(anchor.current_heading());
            pane.scroll_lock.set(false);
        });
    }

    fn viewer_heading_points(&self) -> Vec<(u32, f64)> {
        let widgets = self.md_nav.heading_at.borrow().clone();
        let mut cache = self.md_nav.y_cache.borrow_mut();
        preview_scroll::cached_heading_points(&mut cache, &self.md_box, &widgets)
    }

    fn heading_line_numbers(&self) -> Vec<u32> {
        self.md_nav
            .heading_at
            .borrow()
            .iter()
            .map(|(line, _)| *line)
            .collect()
    }

    fn refresh_index(&self) {
        self.md_index
            .set_headings(md_index::entries_from_markdown(&self.buffer_text()));
        self.sync_index_visible();
    }

    fn index_chrome_allowed(&self) -> bool {
        index_header_shown(self.md_mode.is_visible(), self.markdown_editor_shown())
    }

    fn sync_index_visible(&self) {
        let allowed = self.index_chrome_allowed();
        let kind = self.index_kind.get();
        let tools = self.index_tools_progress.get();
        let hide = self.index_hide_progress.get();
        let widget = if allowed {
            md_index::index_widget_progress(kind, tools, hide)
        } else {
            1.0
        };
        let gutter = if allowed {
            md_index::index_gutter_progress(kind, tools, hide)
        } else {
            1.0
        };
        self.md_index.apply_tools_progress(widget, allowed);
        self.preview_slide.set_progress(gutter);
        let chrome = allowed;
        self.index_btn.set_visible(chrome);
        self.index_sizer.set_visible(chrome);
        if self.index_btn.is_active() != self.show_index.get() {
            self.md_view_syncing.set(true);
            self.index_btn.set_active(self.show_index.get());
            self.md_view_syncing.set(false);
        }
        self.header_row.queue_allocate();
    }

    pub(crate) fn set_versions_active(&self, on: bool) {
        if self.versions.is_active() == on {
            return;
        }
        self.versions_syncing.set(true);
        self.versions.set_active(on);
        self.versions_syncing.set(false);
    }

    #[must_use]
    pub(crate) fn versions_syncing(&self) -> bool {
        self.versions_syncing.get()
    }

    fn sync_file_versions(&self, has_file: bool, is_dir: bool) {
        let pdf = has_file && !is_dir && self.media.is_open_pdf();
        let on = file_versions_offered(has_file, is_dir, pdf);
        self.versions.set_sensitive(on);
        let header_open = !self.header_path.borrow().is_empty();
        let chrome = versions_header_shown(
            header_open,
            self.md_mode.is_visible(),
            self.tools_overlay.get() && !self.tools_wide.get(),
            self.markdown_preview_shown(),
        );
        self.versions.set_visible(chrome);
        self.versions_sizer.set_visible(chrome);
        let versions_tip = if pdf && chrome {
            versions_pdf_tooltip().to_string()
        } else {
            chrome::tooltip_with_shortcut("Versions", "<Control><Shift>v")
        };
        self.versions.set_tooltip_text(Some(&versions_tip));
        let gear = pdf && chrome;
        self.pdf_settings.set_visible(gear);
        self.pdf_settings_sizer.set_visible(gear);
        if !gear {
            self.pdf_settings.popdown();
        }
        if !on || !chrome {
            self.set_versions_active(false);
        }
        self.header_row.queue_allocate();
        self.sync_path_cap();
    }

    /// Viewer is the mode on screen, including Tools covering Split as Viewer.
    fn markdown_preview_shown(&self) -> bool {
        if !self.md_mode.is_visible() {
            return false;
        }
        if self.covering_split.get() {
            return self.tools_overlay.get() && !self.covering_editor_front.get();
        }
        self.md_view.get() == MdViewMode::Preview
    }

    /// Preview pane is on screen: Viewer, Split, or Tools covering as Viewer.
    /// `markdown_preview_shown` excludes Split, so nav chrome must not use it.
    fn markdown_nav_preview_on_screen(&self) -> bool {
        self.md_mode.is_visible() && !self.markdown_editor_shown()
    }

    /// Editor button is the mode on screen, including Editor brought forward over Tools.
    fn markdown_editor_shown(&self) -> bool {
        if !self.md_mode.is_visible() {
            return false;
        }
        if self.covering_split.get() {
            return self.tools_overlay.get() && self.covering_editor_front.get();
        }
        self.md_view.get() == MdViewMode::Editor
    }

    /// Half/half Split. Covering Tools is a full-width Viewer or Editor, not this.
    fn split_half_visible(&self) -> bool {
        self.md_mode.is_visible()
            && !self.covering_split.get()
            && (!self.tools_overlay.get() || self.tools_wide.get())
            && self.md_view.get() == MdViewMode::Split
    }

    /// Tools has started closing and the editor half is not in place yet.
    fn split_closing_under_tools(&self) -> bool {
        self.md_mode.is_visible()
            && self.covering_split.get()
            && !self.tools_overlay.get()
            && self.md_view.get() == MdViewMode::Split
    }

    fn sync_tools_header_chrome(&self) {
        self.sync_undo_redo();
        self.sync_file_nav();
        let open = !self.header_path.borrow().is_empty();
        self.sync_file_versions(open, false);
    }

    fn index_measure_preview_width(&self) -> i32 {
        let host = self.work_page.width().max(self.pages.width());
        md_index::index_preview_width(
            host,
            self.md_view.get() == MdViewMode::Split
                && self.md_nav.md_scroll.is_visible()
                && self.file_scroll.is_visible(),
        )
    }

    fn start_index_width_watch(&self) {
        if self.index_width_tick.get() {
            self.recompute_index_kind();
            return;
        }
        self.index_width_tick.set(true);
        let pane = self.clone();
        self.work_page.add_tick_callback(move |_, _| {
            if !pane.work_page.is_mapped() {
                pane.index_width_tick.set(false);
                return glib::ControlFlow::Break;
            }
            let w = pane.index_measure_preview_width();
            if w != pane.index_last_preview_width.replace(w) {
                pane.recompute_index_kind();
            }
            glib::ControlFlow::Continue
        });
        self.recompute_index_kind();
    }

    fn recompute_index_kind(&self) {
        let prev = self.index_kind.get();
        let next = md_index::index_kind(
            self.index_measure_preview_width(),
            self.tools_overlay.get() || self.covering_split.get(),
            prev,
        );
        if next == prev {
            return;
        }
        self.index_kind.set(next);
        if next == IndexKind::Overlay
            && prev == IndexKind::Panel
            && self.show_index.get()
            && !self.index_pointer_inside.get()
        {
            self.dismiss_index_overlay();
        }
        self.sync_index_visible();
    }

    fn cancel_index_overlay_hide(&self) {
        self.index_hide_gen
            .set(self.index_hide_gen.get().wrapping_add(1));
    }

    fn schedule_index_overlay_hide(&self) {
        if self.index_kind.get() != IndexKind::Overlay || !self.show_index.get() {
            return;
        }
        if self.index_pointer_inside.get() {
            return;
        }
        let gen = self.index_hide_gen.get().wrapping_add(1);
        self.index_hide_gen.set(gen);
        let pane = self.clone();
        glib::timeout_add_local(md_index::OVERLAY_HIDE, move || {
            if pane.index_hide_gen.get() != gen || pane.index_pointer_inside.get() {
                return glib::ControlFlow::Break;
            }
            pane.dismiss_index_overlay();
            glib::ControlFlow::Break
        });
    }

    fn dismiss_index_overlay(&self) {
        if self.index_kind.get() != IndexKind::Overlay || !self.show_index.get() {
            return;
        }
        self.cancel_index_overlay_hide();
        self.show_index.set(false);
        if let Some(settings) = settings::load() {
            if settings::set_show_index(&settings, false).is_ok() {
                return;
            }
        }
        self.play_index_slide(1.0);
    }

    fn stop_index_slide(&self) {
        self.index_slide_gen
            .set(self.index_slide_gen.get().wrapping_add(1));
        if let Some(anim) = self.index_slide_anim.borrow_mut().take() {
            anim.pause();
        }
    }

    fn play_index_slide(&self, to: f64) {
        let to = to.clamp(0.0, 1.0);
        if to < 0.5 {
            self.cancel_index_overlay_hide();
        }
        let from = self.index_hide_progress.get();
        if pane::tools_preview_slide_settled(from, to) {
            self.index_hide_progress.set(to);
            self.sync_index_visible();
            return;
        }
        self.stop_index_slide();
        let clock = self.stack.clone();
        if !clock.is_mapped() {
            self.index_hide_progress.set(to);
            self.sync_index_visible();
            return;
        }
        let pane = self.clone();
        let target = adw::CallbackAnimationTarget::new(clone!(
            #[strong]
            pane,
            move |value| {
                pane.index_hide_progress.set(value);
                pane.sync_index_visible();
            }
        ));
        let anim = slide::overlay_spring(&clock, from, to, target);
        let gen = self.index_slide_gen.get();
        anim.connect_done(clone!(
            #[strong]
            pane,
            move |_| {
                if pane.index_slide_gen.get() != gen {
                    return;
                }
                pane.index_slide_anim.borrow_mut().take();
                pane.index_hide_progress.set(to);
                pane.sync_index_visible();
            }
        ));
        *self.index_slide_anim.borrow_mut() = Some(anim.clone());
        anim.play();
    }

    pub(crate) fn toggle_index(&self) {
        if !self.index_chrome_allowed() {
            return;
        }
        let next = !self.show_index.get();
        self.show_index.set(next);
        if let Some(settings) = settings::load() {
            if settings::set_show_index(&settings, next).is_ok() {
                return;
            }
        }
        self.play_index_slide(if next { 0.0 } else { 1.0 });
    }

    fn reveal_heading(&self, line: u32) {
        let anchor = ScrollAnchor::heading(line, line, 0.0);
        self.scroll_lock.set(true);
        self.viewer_ignore.set(2);
        if self.preview_visible() {
            let points = self.viewer_heading_points();
            preview_scroll::apply_anchor_to_preview(
                &self.md_nav.md_scroll,
                &self.md_box,
                &points,
                anchor,
            );
        }
        if self.editor_visible() {
            if let Some(adj) = self.view.vadjustment() {
                editor_scroll::apply_anchor_to_editor(
                    &self.view,
                    &adj,
                    &self.heading_line_numbers(),
                    anchor,
                );
            }
        }
        self.last_anchor.set(anchor);
        self.md_index.follow_heading(Some(line));
        let pane = self.clone();
        glib::timeout_add_local_once(md_index::REVEAL_LOCK, move || {
            pane.scroll_lock.set(false);
        });
    }

    /// Tools open and close change the column width. Keep the user's wrap so
    /// lines reflow with the pane, in the editor and while viewing a file.
    pub(crate) fn freeze_wrap_for_slide(&self, _freeze: bool) {
        self.slide_wrap_frozen.set(false);
        let wrap = self.wrap_text.get();
        apply_wrap(&self.view, wrap);
        apply_wrap(&self.compare_left_view, wrap);
        apply_wrap(&self.compare_right_view, wrap);
    }

    #[must_use]
    pub(crate) fn shows(&self, rel: &Path) -> bool {
        self.current_rel.borrow().as_deref() == Some(rel)
    }

    #[must_use]
    pub(crate) fn capture_scroll_place(&self) -> (u32, u32) {
        (
            scrolled_place(&self.file_scroll),
            scrolled_place(&self.md_nav.md_scroll),
        )
    }

    pub(crate) fn queue_scroll_place(&self, editor: u32, viewer: u32) {
        self.pending_scroll.set(Some((editor, viewer)));
    }

    pub(crate) fn clear_pending_scroll(&self) {
        self.pending_scroll.set(None);
    }

    pub(crate) fn push_file_nav(&self, from: FileNavEntry, to: &Path) {
        file_nav_push(&mut self.file_nav.borrow_mut(), from, to);
        self.sync_file_nav();
    }

    #[must_use]
    pub(crate) fn peek_file_nav(&self) -> Option<FileNavEntry> {
        self.file_nav.borrow().back.last().cloned()
    }

    #[must_use]
    pub(crate) fn peek_file_nav_forward(&self) -> Option<FileNavEntry> {
        self.file_nav.borrow().forward.last().cloned()
    }

    pub(crate) fn pop_file_nav(&self) -> Option<FileNavEntry> {
        let entry = file_nav_back(&mut self.file_nav.borrow_mut());
        self.sync_file_nav();
        entry
    }

    pub(crate) fn pop_file_nav_forward(&self) -> Option<FileNavEntry> {
        let entry = file_nav_forward(&mut self.file_nav.borrow_mut());
        self.sync_file_nav();
        entry
    }

    pub(crate) fn note_file_nav_forward(&self, left: FileNavEntry) {
        file_nav_note_forward(&mut self.file_nav.borrow_mut(), left);
        self.sync_file_nav();
    }

    pub(crate) fn note_file_nav_back(&self, left: FileNavEntry) {
        file_nav_note_back(&mut self.file_nav.borrow_mut(), left);
        self.sync_file_nav();
    }

    pub(crate) fn set_nav_walk(&self, on: bool) {
        self.nav_walk.set(on);
    }

    /// Opening a different file outside Back / Forward drops Forward.
    pub(crate) fn drop_forward_on_leave(&self, next: &Path) {
        if self.nav_walk.get() {
            return;
        }
        if self.current_rel.borrow().as_deref() == Some(next) {
            return;
        }
        file_nav_clear_forward(&mut self.file_nav.borrow_mut());
        self.sync_file_nav();
    }

    pub(crate) fn clear_file_nav(&self) {
        file_nav_clear(&mut self.file_nav.borrow_mut());
        self.sync_file_nav();
    }

    /// Header buttons and Ctrl+Alt+1/2/3. Every markdown file opens in this mode.
    pub(crate) fn choose_md_view(&self, mode: MdViewMode) {
        if self.embedded_help.get() {
            return;
        }
        self.remember_md_view(mode);
        self.set_md_view(mode);
    }

    /// Header button choice. Every markdown file opens in this mode.
    fn remember_md_view(&self, mode: MdViewMode) {
        self.md_view_session.set(md_view_shared(mode));
    }

    fn md_view_for_markdown(&self) -> MdViewMode {
        md_view_shared(self.md_view_session.get())
    }

    /// Header Back / Forward. Shown while the Preview pane is on screen.
    #[must_use]
    pub(crate) fn file_nav_shown(&self) -> bool {
        file_nav_chrome_shown(
            !self.header_path.borrow().is_empty(),
            self.markdown_nav_preview_on_screen(),
        )
    }

    /// Keyboard and mouse hops. Markdown Editor does not use them.
    #[must_use]
    pub(crate) fn file_nav_actions(&self) -> bool {
        file_nav_actions_allowed(
            !self.header_path.borrow().is_empty(),
            self.markdown_editor_shown(),
        )
    }

    fn sync_file_nav(&self) {
        let header = !self.header_path.borrow().is_empty();
        let show = self.file_nav_shown();
        let hist = self.file_nav.borrow();
        let back_on = file_nav_direction_sensitive(header, !hist.back.is_empty());
        let forward_on = file_nav_direction_sensitive(header, !hist.forward.is_empty());
        drop(hist);
        self.nav_back.set_visible(show);
        self.nav_back.set_sensitive(back_on);
        self.nav_back_sizer.set_visible(show);
        self.nav_forward.set_visible(show);
        self.nav_forward.set_sensitive(forward_on);
        self.nav_forward_sizer.set_visible(show);
        self.header_row.queue_allocate();
    }

    #[must_use]
    pub(crate) fn current_rel(&self) -> Option<PathBuf> {
        self.current_rel.borrow().clone()
    }

    /// The open preview is a PDF. A corrupt PDF that fell back to binary is not.
    #[must_use]
    pub(crate) fn pdf_open(&self) -> bool {
        self.media.is_open_pdf()
    }

    fn sync_gitignore_button(&self, workdir: Option<&Path>) {
        let rel = self.current_rel.borrow().clone();
        self.gitignore.note_open(rel.as_deref(), workdir);
        self.header_row.queue_allocate();
    }

    pub(crate) fn set_git_job_running(&self, running: bool) {
        self.gitignore.set_git_job(running);
    }

    /// The open `.gitignore` was written.
    pub(crate) fn note_tracking_saved(&self) {
        self.gitignore.note_saved();
    }

    /// The live status tick saw a new index fingerprint.
    pub(crate) fn note_tracking_index_changed(&self) {
        self.gitignore.note_index_changed();
    }

    pub(crate) fn set_git_excludes_reader(&self, read: Rc<dyn Fn() -> Option<PathBuf>>) {
        self.gitignore.set_excludes_reader(read);
    }

    pub(crate) fn connect_tracking_sync(&self, hook: Rc<dyn Fn(TrackingSyncEvent)>) {
        self.gitignore.connect(hook);
    }

    #[cfg(test)]
    pub(crate) fn hold_tracking_walk_for_test(&self, hold: bool) {
        self.gitignore.hold_walk_for_test(hold);
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn gitignore_sync_button(&self) -> gtk::Button {
        self.gitignore.button.clone()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn gitignore_sync_label(&self) -> String {
        self.gitignore.caption()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn tracking_access_label(&self) -> String {
        self.gitignore.access_label()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn tracking_suggested(&self) -> bool {
        self.gitignore.button.has_css_class("suggested-action")
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn tracking_probe_runs(&self) -> u32 {
        self.gitignore.probe_runs()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn tracking_probe_busy(&self) -> bool {
        self.gitignore.probe_busy()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn tracking_sync_counts(&self) -> Option<(usize, usize)> {
        self.gitignore.counts()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn tracking_sync_plan(&self) -> Option<super::tracking_sync::Plan> {
        self.gitignore.plan()
    }

    #[cfg(test)]
    pub(crate) fn apply_tracking_selection(&self, untrack: Vec<PathBuf>, add: Vec<PathBuf>) {
        self.gitignore.apply_lists(untrack, add);
    }

    #[cfg(test)]
    pub(crate) fn undo_tracking_selection(&self) {
        self.gitignore.undo_last();
    }

    #[cfg(test)]
    pub(crate) fn tracking_review_open(&self) -> bool {
        self.gitignore.review_open()
    }

    #[cfg(test)]
    pub(crate) fn tracking_review_checked(&self, rel: &str) -> Option<bool> {
        self.gitignore.review_row_checked(rel)
    }

    #[cfg(test)]
    pub(crate) fn tracking_review_subtitle(&self) -> Option<String> {
        self.gitignore.review_subtitle()
    }

    #[cfg(test)]
    pub(crate) fn tracking_review_body(&self) -> Option<String> {
        self.gitignore.review_body()
    }

    #[cfg(test)]
    pub(crate) fn tracking_review_select_all_adds(&self) {
        self.gitignore.review_click_add_select_all();
    }

    #[cfg(test)]
    pub(crate) fn tracking_review_cancel(&self) {
        self.gitignore.review_click_cancel();
    }

    #[cfg(test)]
    pub(crate) fn tracking_review_apply(&self) {
        self.gitignore.review_click_apply();
    }

    #[cfg(test)]
    pub(crate) fn tracking_undo_toast(&self) -> Option<String> {
        self.gitignore.undo_toast_title()
    }

    #[cfg(test)]
    pub(crate) fn tracking_undo_button(&self) -> Option<String> {
        self.gitignore.undo_toast_button()
    }

    #[cfg(test)]
    pub(crate) fn tracking_undo_click(&self) {
        self.gitignore.click_undo_toast();
    }

    /// Keep the buffer; point Save and the header at a new jailed relative path.
    pub(crate) fn retarget(&self, rel: &Path, display_path: &str, abs_tooltip: Option<&str>) {
        self.current_rel.borrow_mut().replace(rel.to_path_buf());
        self.sync_gitignore_button(None);
        self.set_path_header(display_path, abs_tooltip);
        self.refresh_edited_menu();
        let language = sourceview5::LanguageManager::default().guess_language(Some(rel), None);
        self.live().set_language(language.as_ref());
    }

    /// Move stored undo buffers when a worktree path is renamed, including children of a folder.
    pub(crate) fn retarget_undo_paths(&self, from: &Path, to: &Path) {
        {
            let mut map = self.undo_files.borrow_mut();
            let keys: Vec<PathBuf> = map.keys().cloned().collect();
            let mut moved = Vec::new();
            for key in keys {
                let next = crate::workdir::retarget_rel(&key, from, to);
                if next != key {
                    if let Some(rel) = key.to_str() {
                        self.undo_dropped.borrow_mut().insert(rel.to_string());
                    }
                    let entry = map.remove(&key).expect("undo path");
                    moved.push((next, entry));
                }
            }
            for (next, entry) in moved {
                map.insert(next, entry);
            }
        }
        self.flush_undo_store();
    }

    fn live(&self) -> sourceview5::Buffer {
        self.buf.current()
    }

    #[must_use]
    pub(crate) fn buffer_text(&self) -> String {
        let buf = self.live();
        buf.text(&buf.start_iter(), &buf.end_iter(), true)
            .to_string()
    }

    /// Replace the open buffer so a test can save it through `save_editor_file`.
    #[cfg(test)]
    pub(crate) fn set_buffer_text_for_test(&self, text: &str) {
        self.live().set_text(text);
    }

    #[must_use]
    pub(crate) fn can_undo(&self) -> bool {
        self.live().can_undo()
    }

    #[must_use]
    pub(crate) fn can_redo(&self) -> bool {
        self.live().can_redo()
    }

    pub(crate) fn edit_undo(&self) {
        self.history_redo.set(false);
        self.history_applying.set(true);
        let buf = self.live();
        if buf.can_undo() {
            buf.undo();
        }
        self.history_applying.set(false);
        self.sync_undo_redo();
    }

    pub(crate) fn edit_redo(&self) {
        self.history_redo.set(true);
        self.history_applying.set(true);
        let buf = self.live();
        if buf.can_redo() {
            buf.redo();
        }
        self.history_applying.set(false);
        self.sync_undo_redo();
    }

    /// Drop every retained file buffer. Close Repository.
    pub(crate) fn clear_undo_buffers(&self) {
        self.cancel_autosave();
        self.cancel_undo_flush();
        self.undo_files.borrow_mut().clear();
        self.undo_dropped.borrow_mut().clear();
        if let Some(root) = self.edited_root.borrow().clone() {
            let _ = super::undo::store_undo(&root, &std::collections::BTreeMap::new());
        }
        self.detach_to_scratch();
        self.sync_undo_redo();
    }

    /// Forget one deleted worktree path and any buffer stored under it.
    pub(crate) fn drop_undo_path(&self, rel: &Path) {
        let keys: Vec<PathBuf> = self
            .undo_files
            .borrow()
            .keys()
            .filter(|key| key.as_path() == rel || key.starts_with(rel))
            .cloned()
            .collect();
        let buffers: Vec<sourceview5::Buffer> = {
            let mut map = self.undo_files.borrow_mut();
            keys.into_iter()
                .filter_map(|key| {
                    if let Some(rel) = key.to_str() {
                        self.undo_dropped.borrow_mut().insert(rel.to_string());
                    }
                    map.remove(&key).map(|entry| entry.buf)
                })
                .collect()
        };
        let live = self.live();
        let mut detached = false;
        for buf in buffers {
            if same_buffer(&buf, &live) {
                detached = true;
            }
            buf.begin_irreversible_action();
            buf.end_irreversible_action();
        }
        if detached {
            self.detach_to_scratch();
        }
        self.flush_undo_store();
        self.sync_undo_redo();
    }

    /// Clear undo stacks for paths in a successful commit. Other paths stay.
    pub(crate) fn drop_committed_undo(&self, paths: &[PathBuf]) {
        let buffers: Vec<sourceview5::Buffer> = {
            let map = self.undo_files.borrow();
            paths
                .iter()
                .filter_map(|path| map.get(path).map(|entry| entry.buf.clone()))
                .collect()
        };
        for buf in buffers {
            buf.begin_irreversible_action();
            buf.end_irreversible_action();
        }
        {
            let mut map = self.undo_files.borrow_mut();
            for path in paths {
                if let Some(entry) = map.get_mut(path) {
                    entry.undo.clear();
                    entry.redo.clear();
                }
            }
        }
        self.flush_undo_store();
        self.sync_undo_redo();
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

    pub(crate) fn connect_undo_changed(&self, f: impl Fn(bool, bool) + 'static) {
        *self.on_undo.borrow_mut() = Some(Rc::new(f));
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

    /// Remember the bytes just written. Does not reload the buffer or clear undo.
    pub(crate) fn mark_saved(&self) {
        let text = self.buffer_text();
        self.original.replace(Some(text.clone()));
        if let Some(rel) = self.current_rel.borrow().clone() {
            if let Some(entry) = self.undo_files.borrow_mut().get_mut(&rel) {
                entry.original = text;
            }
        }
        self.sync_dirty();
        self.note_tracking_saved();
    }

    #[must_use]
    pub(crate) fn saved_text(&self) -> Option<String> {
        self.original.borrow().clone()
    }

    #[must_use]
    pub(crate) fn stored_mtime(&self) -> Option<SystemTime> {
        let rel = self.current_rel.borrow().clone()?;
        self.undo_files
            .borrow()
            .get(&rel)
            .and_then(|entry| entry.mtime)
    }

    /// First load stamps only while empty. A successful write overwrites the stamp.
    pub(crate) fn set_file_mtime(&self, mtime: SystemTime, overwrite: bool) {
        let Some(rel) = self.current_rel.borrow().clone() else {
            return;
        };
        let mut map = self.undo_files.borrow_mut();
        let Some(entry) = map.get_mut(&rel) else {
            return;
        };
        if overwrite || entry.mtime.is_none() {
            entry.mtime = Some(mtime);
        }
    }

    /// Replace a clean buffer with bytes written outside this editor.
    /// The new text is the floor. Scroll stays when the offset still fits.
    pub(crate) fn adopt_external_text(&self, text: &str) {
        self.disk_reload.set(true);
        // A reload is not a new open. The open-top pin must not clamp this.
        self.open_top_gen.set(0);
        let saved = self.file_scroll.vadjustment().value();
        self.original.replace(Some(text.to_string()));
        let buf = self.live();
        let offset = buf.cursor_position();
        buf.begin_irreversible_action();
        buf.set_text(text);
        buf.end_irreversible_action();
        if offset >= 0 {
            let at = offset.min(buf.char_count());
            let iter = buf.iter_at_offset(at);
            buf.place_cursor(&iter);
        }
        restore_editor_scroll(self.file_scroll.downgrade(), saved, SCROLL_PLACE_TRIES);
        if let Some(rel) = self.current_rel.borrow().clone() {
            if let Some(entry) = self.undo_files.borrow_mut().get_mut(&rel) {
                entry.floor = text.to_string();
                entry.original.clone_from(&entry.floor);
                entry.captured.clone_from(&entry.floor);
                entry.undo.clear();
                entry.redo.clear();
            }
        }
        self.disk_reload.set(false);
        self.cancel_autosave();
        self.external_warn.replace(None);
        self.flush_undo_store();
        self.sync_dirty();
        self.sync_undo_redo();
        if self.preview_visible() {
            self.rebuild_markdown_preview();
        }
    }

    /// True the first time this mtime is seen while the buffer stays dirty.
    pub(crate) fn claim_external_warn(&self, mtime: SystemTime) -> bool {
        let mut slot = self.external_warn.borrow_mut();
        if slot.as_ref() == Some(&mtime) {
            return false;
        }
        *slot = Some(mtime);
        true
    }

    pub(crate) fn clear_external_warn(&self) {
        self.external_warn.replace(None);
    }

    #[must_use]
    pub(crate) fn showing_media(&self) -> bool {
        self.pages.visible_child_name().as_deref() == Some("media")
    }

    #[must_use]
    pub(crate) fn media_stamp_matches(&self, mtime: SystemTime) -> bool {
        self.media_stamp.get() == Some(mtime)
    }

    pub(crate) fn note_media_stamp(&self, mtime: SystemTime) {
        self.media_stamp.set(Some(mtime));
    }

    /// Decode `bytes` when they differ from the picture on screen.
    /// The same bytes keep Fit, zoom, and the PDF page.
    pub(crate) fn replace_media_if_changed(&self, kind: PreviewKind, bytes: &[u8]) -> bool {
        if self.media.same_bytes(bytes) {
            return false;
        }
        self.media.show(kind, bytes)
    }

    /// Refresh the open picture through the preview host. Same bytes stay put.
    pub(crate) fn refresh_shown_media(&self, rel: &Path, bytes: &[u8]) {
        let opened = self
            .preview_host
            .refresh(self, rel, Some(bytes), bytes, false);
        if opened.sides {
            self.md_split.queue_allocate();
        }
    }

    pub(crate) fn clear_file_mtime(&self) {
        let Some(rel) = self.current_rel.borrow().clone() else {
            return;
        };
        if let Some(entry) = self.undo_files.borrow_mut().get_mut(&rel) {
            entry.mtime = None;
        }
    }

    pub(crate) fn connect_autosave(&self, f: impl Fn() + 'static) {
        *self.on_autosave.borrow_mut() = Some(Rc::new(f));
    }

    /// Replace the uncommitted paths that feed Worklist. `root` is the open
    /// worktree; pins load from `.git-mgr/worklist/pins.json` there.
    pub(crate) fn set_edited_candidates(&self, root: Option<&Path>, rows: Vec<EditedCandidate>) {
        *self.edited_root.borrow_mut() = root.map(Path::to_path_buf);
        *self.edited_candidates.borrow_mut() = rows;
        self.refresh_edited_menu();
    }

    /// Ctrl+Shift+. Pins the hovered or highlighted Worklist row, or the open file.
    pub(crate) fn toggle_worklist_pin(&self) {
        let Some(rel) = self.worklist_target_rel() else {
            return;
        };
        self.toggle_pin_rel(&rel);
    }

    /// True when `rel` is stored in this worktree's pin list.
    #[must_use]
    pub(crate) fn worklist_has_pin(&self, rel: &Path) -> bool {
        let Some(text) = rel.to_str() else {
            return false;
        };
        self.edited_pins.borrow().iter().any(|pin| pin == text)
    }

    /// Pin or unpin one worktree file. Used by the Files tree menu.
    pub(crate) fn toggle_worklist_pin_path(&self, rel: &Path) {
        let Some(text) = rel.to_str() else {
            return;
        };
        self.toggle_pin_rel(text);
    }

    /// Delete while Worklist is open. Unpins the hovered or highlighted row.
    pub(crate) fn unpin_worklist_target(&self) {
        if !self.edited_open.get() {
            return;
        }
        let Some(rel) = self.worklist_row_rel() else {
            return;
        };
        if !self.edited_pins.borrow().iter().any(|pin| pin == &rel) {
            return;
        }
        let mut pins = self.edited_pins.borrow().clone();
        pins::unpin_path(&mut pins, &rel);
        self.write_pins(pins);
    }

    /// Right-click **Go to GitHub to Commit** switches to that tab.
    pub(crate) fn connect_worklist_github(&self, f: impl Fn(&str) + 'static) {
        *self.on_worklist_github.borrow_mut() = Some(Rc::new(f));
    }

    pub(crate) fn connect_edited_file(&self, f: impl Fn(&Path) + 'static) {
        *self.on_edited_file.borrow_mut() = Some(Rc::new(f));
    }

    pub(crate) fn connect_edited_menu_active(&self, f: impl Fn(bool) + 'static) {
        *self.on_edited_menu_active.borrow_mut() = Some(Rc::new(f));
    }

    /// Files tree repaints pin columns after Worklist pins are stored or reloaded.
    pub(crate) fn connect_pins_changed(&self, f: impl Fn() + 'static) {
        *self.on_pins_changed.borrow_mut() = Some(Rc::new(f));
    }

    /// `true` when the Worklist list opens, `false` when it closes.
    pub(crate) fn connect_worklist_open(&self, f: impl Fn(bool) + 'static) {
        *self.on_worklist_open.borrow_mut() = Some(Rc::new(f));
    }

    /// Parent the file list and the open bar on the window overlay.
    /// The slot in the header keeps the closed button's width.
    pub(crate) fn bind_menu_host(&self, host: &gtk::Overlay) {
        if self.menu_host.borrow().is_some() {
            return;
        }
        host.add_overlay(&self.edited_panel);
        host.set_clip_overlay(&self.edited_panel, false);
        let (_, nat_w, _, _) = self.edited_bar.measure(gtk::Orientation::Horizontal, -1);
        let (_, nat_h, _, _) = self.edited_bar.measure(gtk::Orientation::Vertical, -1);
        self.edited_bar.unparent();
        host.add_overlay(&self.edited_bar);
        host.set_clip_overlay(&self.edited_bar, false);
        self.edited_bar_slot
            .set_size_request(nat_w.max(1), nat_h.max(1));
        *self.menu_host.borrow_mut() = Some(host.clone());
        self.sync_edited_bar_use();
    }

    /// The overlay bar is only mapped while the path stack shows Worklist.
    fn sync_edited_bar_use(&self) {
        let on_menu = self.path_stack.visible_child_name().as_deref() == Some("menu");
        let shown = on_menu
            && (self.edited_bar_slot.is_mapped()
                || self
                    .menu_host
                    .borrow()
                    .as_ref()
                    .is_some_and(|host| !host.is_mapped()));
        self.edited_bar.set_visible(shown);
        self.path_menu.set_can_focus(shown);
        if !shown && (self.edited_open.get() || self.edited_panel.is_visible()) {
            self.close_edited_menu();
        }
    }

    #[must_use]
    pub(crate) fn edited_menu_is_open(&self) -> bool {
        self.edited_open.get()
    }

    /// Worklist can open, so Ctrl+B stays live when Versions is closed.
    #[must_use]
    pub(crate) fn edited_files_accel_on(&self) -> bool {
        self.path_stack.visible_child_name().as_deref() == Some("menu")
    }

    /// Cached list rectangle. Empty cache is 1×1.
    #[must_use]
    pub(crate) fn edited_menu_rect(&self) -> (i32, i32, i32, i32) {
        let cached = self
            .edited_alloc
            .get()
            .filter(|frame| frame.list_on)
            .map(|frame| (frame.list_x, frame.list_y, frame.list_w, frame.list_h));
        edited_overlay_rect(cached)
    }

    /// Cached open-bar rectangle. A closed bar uses the header slot.
    #[must_use]
    pub(crate) fn edited_bar_rect(&self) -> (i32, i32, i32, i32) {
        if let Some(frame) = self.edited_alloc.get() {
            if frame.bar_w > 0 {
                return (
                    frame.bar_x,
                    frame.bar_y,
                    frame.bar_w.max(1),
                    frame.bar_h.max(1),
                );
            }
        }
        self.closed_bar_rect()
    }

    fn closed_bar_rect(&self) -> (i32, i32, i32, i32) {
        let Some(host) = self.menu_host.borrow().clone() else {
            return (0, 0, 1, 1);
        };
        self.edited_bar_slot
            .compute_bounds(&host)
            .map(|bounds| {
                (
                    bounds.x().round() as i32,
                    bounds.y().round() as i32,
                    (bounds.width().round() as i32).max(1),
                    (bounds.height().round() as i32).max(1),
                )
            })
            .unwrap_or((0, 0, 1, 1))
    }

    /// Hit box for the bar and the list. The bar lives on the overlay, so its
    /// own bounds are the rect an outside click follows.
    pub(crate) fn edited_dismiss_bounds(
        &self,
        host: &impl IsA<gtk::Widget>,
    ) -> (Option<(f32, f32, f32, f32)>, Option<(f32, f32, f32, f32)>) {
        let button = self
            .edited_bar
            .compute_bounds(host)
            .map(|bounds| (bounds.x(), bounds.y(), bounds.width(), bounds.height()));
        let list = self
            .edited_panel
            .compute_bounds(host)
            .map(|bounds| (bounds.x(), bounds.y(), bounds.width(), bounds.height()));
        (button, list)
    }

    pub(crate) fn dismiss_edited_menu(&self) {
        self.close_edited_menu();
    }

    pub(crate) fn toggle_edited_menu(&self) {
        if self.path_stack.visible_child_name().as_deref() != Some("menu") {
            return;
        }
        if self.edited_open.get() {
            self.close_edited_menu();
        } else {
            self.open_edited_menu();
        }
    }

    fn open_edited_menu(&self) {
        if self.edited_open.get() {
            return;
        }
        let Some(host) = self.menu_host.borrow().clone() else {
            return;
        };
        let rows = self.edited_rows_shown.borrow().len() as i32;
        self.prepare_edited_body(rows);
        let Some(bounds) = self
            .edited_bar_slot
            .compute_bounds(&host)
            .or_else(|| self.path_menu.compute_bounds(&host))
        else {
            return;
        };
        let Some((x, y, width, target_h)) = edited_menu_placement(
            bounds.x(),
            bounds.y(),
            bounds.width(),
            bounds.height(),
            self.edited_w.get(),
            self.edited_target.get().max(1),
            host.width(),
            host.height(),
            FILE_EDITED_MENU_MAX_H,
            FILE_EDITED_JOIN,
        ) else {
            return;
        };
        let room = edited_overlay_room(host.width(), x);
        let full_bar_w = self
            .menu_button_text_px()
            .saturating_add(self.copy_path_width())
            .saturating_add(self.clear_pins_width());
        let width = if room > 0 {
            width.max(full_bar_w.min(room))
        } else {
            width.max(full_bar_w)
        };
        self.condense_edited_rows_for_width(width);
        self.edited_target.set(target_h);
        self.assign_edited_scroll_content(width, target_h);
        self.edited_scroll
            .set_vscrollbar_policy(gtk::PolicyType::Never);
        self.header_pin.set_visible(false);
        let slot_w = self
            .edited_bar_slot
            .width()
            .max(self.edited_bar_slot.size_request().0)
            .max(1);
        let slot_h = self
            .edited_bar_slot
            .height()
            .max(self.edited_bar_slot.size_request().1)
            .max(1);
        self.edited_bar_slot.set_size_request(slot_w, slot_h);
        let from_w = slot_w;
        let bar_y = bounds.y().round() as i32;
        let bar_h = (bounds.height().round() as i32).max(1);
        self.edited_bar_rest.set(from_w);
        self.edited_bar.set_size_request(from_w, -1);
        self.present_worklist_header();
        self.edited_open.set(true);
        // A previous open can leave the scroll parked on another row.
        // The highlight starts at the top, so the reveal starts there too.
        self.edited_scroll.vadjustment().set_value(0.0);
        self.edited_panel.set_can_target(true);
        self.edited_panel.set_opacity(1.0);
        self.edited_panel.set_visible(true);
        self.show_edited_frame(x, y, from_w, 1, bar_y, bar_h);
        self.play_edited_frame(x, y, from_w, width, 1, target_h, bar_y, bar_h, false);
        let current = self
            .edited_rows_shown
            .borrow()
            .iter()
            .position(|row| row.highlight);
        let initial = edited_menu_initial_index(self.edited_rows_shown.borrow().len(), current);
        self.paint_edited_nav(initial);
        self.remember_edited_intent(initial);
        self.notify_worklist_open(true);
    }

    /// Up or Down while Worklist is open.
    pub(crate) fn edited_menu_move(&self, delta: i32) {
        if !self.edited_open.get() {
            return;
        }
        self.edited_hover.set(None);
        let len = self.edited_rows_shown.borrow().len();
        let Some(index) = edited_menu_nav_index(len, self.edited_nav.get(), delta) else {
            return;
        };
        self.paint_edited_nav(Some(index));
        self.remember_edited_intent(Some(index));
    }

    /// Enter while Worklist is open. Opens the highlighted file.
    /// The open animation must not retarget that file.
    pub(crate) fn edited_menu_activate(&self) {
        if !self.edited_open.get() {
            return;
        }
        let intent = self.edited_intent.borrow().clone();
        if let Some(rel) = intent {
            let listed = self
                .edited_rows_shown
                .borrow()
                .iter()
                .any(|row| row.rel == rel);
            if listed {
                self.queue_edited_pick(rel);
                return;
            }
        }
        let index = match self.edited_nav.get() {
            Some(index) => index,
            None => {
                let current = self
                    .edited_rows_shown
                    .borrow()
                    .iter()
                    .position(|row| row.highlight);
                let Some(index) =
                    edited_menu_initial_index(self.edited_rows_shown.borrow().len(), current)
                else {
                    return;
                };
                self.paint_edited_nav(Some(index));
                index
            }
        };
        let Some(button) = self.edited_row_widget(index).and_then(|widget| {
            widget
                .first_child()
                .and_then(|child| child.downcast::<gtk::Button>().ok())
        }) else {
            return;
        };
        button.emit_clicked();
    }

    /// The file the highlight names right now.
    fn remember_edited_intent(&self, index: Option<usize>) {
        let rel = index.and_then(|index| {
            self.edited_rows_shown
                .borrow()
                .get(index)
                .map(|row| row.rel.clone())
        });
        *self.edited_intent.borrow_mut() = rel;
    }

    /// Open one Worklist path. The load waits one idle so the close can start.
    fn queue_edited_pick(&self, rel: String) {
        self.close_edited_menu();
        let hook = self.on_edited_file.clone();
        glib::idle_add_local_once(move || {
            let pick = hook.borrow().clone();
            if let Some(pick) = pick {
                pick(Path::new(&rel));
            }
        });
    }

    fn edited_open_anim_playing(&self) -> bool {
        self.edited_open.get()
            && self
                .edited_anim
                .borrow()
                .as_ref()
                .is_some_and(|anim| anim.state() == adw::AnimationState::Playing)
    }

    fn paint_edited_nav(&self, index: Option<usize>) {
        self.edited_nav.set(index);
        let mut at = 0usize;
        let mut child = self.edited_rows.first_child();
        while let Some(widget) = child {
            if Some(at) == index {
                widget.add_css_class("edited-nav-current");
            } else {
                widget.remove_css_class("edited-nav-current");
            }
            at += 1;
            child = widget.next_sibling();
        }
        if let Some(index) = index {
            self.reveal_edited_nav_row(index);
        }
        self.sync_copy_path();
    }

    fn edited_row_widget(&self, index: usize) -> Option<gtk::Widget> {
        let mut at = 0usize;
        let mut child = self.edited_rows.first_child();
        while let Some(widget) = child {
            if at == index {
                return Some(widget);
            }
            at += 1;
            child = widget.next_sibling();
        }
        None
    }

    fn reveal_edited_nav_row(&self, index: usize) {
        // The viewport is a few pixels tall while the list grows. Scrolling
        // to fit a row in that sliver parks the view on the next row.
        if self.edited_open_anim_playing() {
            return;
        }
        let Some((top, height)) = edited_row_span(&self.edited_rows, index) else {
            return;
        };
        if self.edited_full.get() > self.edited_scroll.height().max(1) {
            self.edited_scroll
                .set_vscrollbar_policy(gtk::PolicyType::Automatic);
        }
        let adj = self.edited_scroll.vadjustment();
        let y = super::workdir::tree_scroll_row_into_view(
            adj.value(),
            adj.page_size(),
            adj.upper(),
            top,
            height,
        );
        if (adj.value() - y).abs() > 0.5 {
            adj.set_value(y);
        }
    }

    /// Up, Down, Enter, and Escape for the open Worklist list.
    /// Ctrl, Alt, and Super stay with their own shortcuts.
    #[must_use]
    pub(crate) fn edited_menu_key_action(
        key: gtk::gdk::Key,
        mods: gtk::gdk::ModifierType,
    ) -> Option<EditedMenuNav> {
        if mods.intersects(
            gtk::gdk::ModifierType::CONTROL_MASK
                | gtk::gdk::ModifierType::ALT_MASK
                | gtk::gdk::ModifierType::SUPER_MASK,
        ) {
            return None;
        }
        match key {
            gtk::gdk::Key::Up | gtk::gdk::Key::KP_Up | gtk::gdk::Key::uparrow => {
                Some(EditedMenuNav::Prev)
            }
            gtk::gdk::Key::Down | gtk::gdk::Key::KP_Down | gtk::gdk::Key::downarrow => {
                Some(EditedMenuNav::Next)
            }
            gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter => Some(EditedMenuNav::Activate),
            gtk::gdk::Key::Escape => Some(EditedMenuNav::Close),
            gtk::gdk::Key::Delete | gtk::gdk::Key::KP_Delete => Some(EditedMenuNav::Unpin),
            _ => None,
        }
    }

    fn close_edited_menu(&self) {
        if !self.edited_open.get() && !self.edited_panel.is_visible() {
            return;
        }
        self.edited_open.set(false);
        self.edited_hover.set(None);
        self.edited_intent.borrow_mut().take();
        self.pin_popover.popdown();
        self.paint_edited_nav(None);
        self.notify_worklist_open(false);
        let (x, y, width, height, bar_y, bar_h) = self
            .edited_alloc
            .get()
            .filter(|frame| frame.list_on)
            .map(|frame| {
                (
                    frame.list_x,
                    frame.list_y,
                    frame.list_w.max(1),
                    frame.list_h.max(1),
                    frame.bar_y,
                    frame.bar_h.max(1),
                )
            })
            .unwrap_or((0, 0, 1, 1, 0, 1));
        // Height first, at the open width. Shrinking the bar while the list is
        // still on screen opens a gap under the header.
        self.play_edited_frame(x, y, width, width, height, 1, bar_y, bar_h, true);
    }

    /// Size the rows once, before the click, so open does not measure or resize.
    fn prepare_edited_body(&self, rows: i32) {
        let room = self.worklist_overlay_room();
        if room > 0 {
            self.condense_edited_rows_for_width(room);
        }
        let width = self.edited_target_w().max(1);
        if width <= 1 {
            return;
        }
        self.condense_edited_rows_for_width(width);
        if rows == self.edited_rows_n.get()
            && width == self.edited_w.get()
            && self.edited_target.get() > 1
        {
            return;
        }
        // Drop a previous minimum. After the header file leaves the list,
        // that minimum was still one row tall and showed as empty space.
        self.edited_rows.set_size_request(-1, -1);
        let (_, measured, _, _) = self.edited_rows.measure(gtk::Orientation::Vertical, -1);
        let (full, visible) = edited_menu_heights(rows, measured, FILE_EDITED_MENU_MAX_H);
        self.edited_w.set(width);
        self.edited_rows_n.set(rows);
        self.edited_full.set(full);
        self.edited_target.set(visible);
        if self.edited_rows.size_request().1 != full {
            self.edited_rows.set_size_request(-1, full);
        }
        self.assign_edited_scroll_content(width, visible);
    }

    fn condense_edited_rows_for_width(&self, list_width: i32) {
        let rows = self.edited_rows_shown.borrow();
        let mut child = self.edited_rows.first_child();
        let mut index = 0usize;
        while let Some(widget) = child {
            if let Some(row) = rows.get(index) {
                if let Some(label) = edited_row_label_widget(&widget) {
                    let row_chrome = if row.current { 98 } else { 74 };
                    let text_budget = list_width.saturating_sub(row_chrome);
                    let shown = condense_label_for_px(&label, &row.label, text_budget);
                    if label.text().as_str() != shown {
                        label.set_label(&shown);
                    }
                }
            }
            index += 1;
            child = widget.next_sibling();
        }
    }

    /// Set the list scroll's content size. GTK asserts if a new maximum is
    /// below the minimum left by the previous file, so both axes are cleared
    /// before the new pair is applied.
    fn assign_edited_scroll_content(&self, width: i32, max_h: i32) {
        if scroll_content_needs_reset(
            self.edited_scroll.min_content_width(),
            self.edited_scroll.max_content_width(),
            width,
        ) {
            self.edited_scroll.set_max_content_width(-1);
            self.edited_scroll.set_min_content_width(-1);
        }
        if scroll_content_needs_reset(
            self.edited_scroll.min_content_height(),
            self.edited_scroll.max_content_height(),
            max_h,
        ) {
            self.edited_scroll.set_max_content_height(-1);
            self.edited_scroll.set_min_content_height(-1);
        }
        if width < 0 || max_h < 0 {
            return;
        }
        let width = width.max(1);
        let max_h = max_h.max(1);
        self.edited_scroll.set_min_content_width(width);
        self.edited_scroll.set_max_content_width(width);
        self.edited_scroll.set_max_content_height(max_h);
    }

    /// Write the list and bar rectangles together, then allocate the host.
    fn show_edited_frame(&self, x: i32, y: i32, width: i32, height: i32, bar_y: i32, bar_h: i32) {
        let height = height.max(1);
        let host_w = self
            .menu_host
            .borrow()
            .clone()
            .map(|host| host.width())
            .unwrap_or(0);
        let (bar_x, bar_y, width, bar_h) = edited_open_bar_rect(x, bar_y, bar_h, width, host_w);
        let width = width.max(1);
        let next = EditedFrame {
            list_x: x,
            list_y: y,
            list_w: width,
            list_h: height,
            bar_x,
            bar_y,
            bar_w: width,
            bar_h,
            list_on: true,
        };
        self.edited_h.set(height);
        self.edited_w.set(width);
        self.edited_panel.set_size_request(width, height);
        self.edited_bar.set_size_request(width, -1);
        self.path_menu.set_hexpand(true);
        if height < self.edited_target.get().max(1) {
            self.edited_scroll
                .set_vscrollbar_policy(gtk::PolicyType::Never);
        } else if self.edited_full.get() > height {
            self.edited_scroll
                .set_vscrollbar_policy(gtk::PolicyType::Automatic);
        }
        if self.edited_alloc.get() == Some(next) {
            return;
        }
        self.edited_alloc.set(Some(next));
        if let Some(host) = self.menu_host.borrow().as_ref() {
            host.queue_allocate();
        }
    }

    fn present_worklist_header(&self) {
        self.clear_pins.set_visible(true);
        self.clear_pins.set_opacity(0.0);
        self.copy_path.set_visible(true);
        self.copy_path.set_opacity(0.0);
        self.edited_bar.add_css_class("file-edited-open");
        self.path_menu.add_css_class("file-edited-open");
        self.edited_panel.add_css_class("file-edited-joined");
        self.sync_undo_redo();
    }

    fn restore_worklist_button(&self) {
        self.clear_pins.set_opacity(0.0);
        self.clear_pins.set_visible(false);
        self.copy_path.set_opacity(0.0);
        self.copy_path.set_visible(false);
        self.path_menu.set_hexpand(false);
        self.edited_bar.set_size_request(-1, -1);
        self.edited_alloc.set(None);
        self.edited_bar.remove_css_class("file-edited-open");
        self.path_menu.remove_css_class("file-edited-open");
        self.edited_panel.remove_css_class("file-edited-joined");
        paint_header(&self.header, &self.menu_label, &self.header_path.borrow());
        self.sync_path_cap();
        self.sync_header_pin();
        self.sync_edited_bar_slot();
        self.sync_undo_redo();
        if let Some(host) = self.menu_host.borrow().as_ref() {
            host.queue_allocate();
        }
    }

    fn play_edited_frame(
        &self,
        x: i32,
        y: i32,
        from_w: i32,
        to_w: i32,
        from_h: i32,
        to_h: i32,
        bar_y: i32,
        bar_h: i32,
        close: bool,
    ) {
        if let Some(anim) = self.edited_anim.borrow_mut().take() {
            anim.pause();
        }
        self.edited_anim_gen
            .set(self.edited_anim_gen.get().saturating_add(1));
        let gen = self.edited_anim_gen.get();
        if from_w == to_w && from_h == to_h {
            self.finish_edited_frame(x, y, to_w, to_h, bar_y, bar_h, close, gen);
            return;
        }
        let pane = self.clone();
        let target = adw::CallbackAnimationTarget::new(move |t| {
            if pane.edited_anim_gen.get() != gen {
                return;
            }
            let w = if close {
                from_w.max(1)
            } else {
                lerp_px(from_w, to_w, t)
            };
            let h = lerp_px(from_h, to_h, t);
            pane.show_edited_frame(x, y, w, h, bar_y, bar_h);
            if !close {
                let capped = pane.edited_w.get().max(1);
                pane.edited_bar.set_size_request(capped, -1);
            }
            let fade = if close { 1.0 - t } else { t };
            let fade = fade.clamp(0.0, 1.0);
            pane.clear_pins.set_opacity(fade);
            pane.copy_path.set_opacity(fade);
        });
        let anim =
            adw::TimedAnimation::new(&self.edited_panel, 0.0, 1.0, FILE_EDITED_MENU_MS, target);
        anim.set_easing(adw::Easing::EaseOutCubic);
        let pane = self.clone();
        anim.connect_done(move |_| {
            if pane.edited_anim_gen.get() != gen {
                return;
            }
            pane.edited_anim.borrow_mut().take();
            pane.finish_edited_frame(x, y, to_w, to_h, bar_y, bar_h, close, gen);
        });
        *self.edited_anim.borrow_mut() = Some(anim.clone());
        anim.play();
    }

    fn finish_edited_frame(
        &self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        bar_y: i32,
        bar_h: i32,
        close: bool,
        gen: u32,
    ) {
        if self.edited_anim_gen.get() != gen {
            return;
        }
        if close {
            self.edited_panel.set_visible(false);
            self.edited_panel.set_can_target(false);
            self.edited_panel.set_opacity(0.0);
            if let Some(mut frame) = self.edited_alloc.get() {
                frame.list_on = false;
                self.edited_alloc.set(Some(frame));
            }
            self.assign_edited_scroll_content(-1, -1);
            self.edited_scroll
                .set_vscrollbar_policy(gtk::PolicyType::Never);
            self.shrink_worklist_bar();
            if let Some(host) = self.menu_host.borrow().as_ref() {
                host.queue_allocate();
            }
            return;
        }
        self.show_edited_frame(x, y, width.max(1), height.max(1), bar_y, bar_h);
        let capped = self.edited_w.get().max(1);
        self.edited_bar.set_size_request(capped, -1);
        self.clear_pins.set_opacity(1.0);
        self.copy_path.set_opacity(1.0);
        if self.edited_full.get() > height {
            self.edited_scroll
                .set_vscrollbar_policy(gtk::PolicyType::Automatic);
        }
        if let Some(index) = self.edited_nav.get() {
            self.reveal_edited_nav_row(index);
        }
    }

    /// Room the closed path may use before the mode cluster.
    /// While Worklist is open, this is the host cap shared with the list.
    fn path_limit_px(&self) -> i32 {
        if self.edited_open.get() || self.edited_bar.has_css_class("file-edited-open") {
            return self.worklist_overlay_room();
        }
        let width = self.header_row.width();
        if width <= 1 {
            return 0;
        }
        let left = self
            .path_slot
            .compute_bounds(&self.header_row)
            .map(|bounds| bounds.x().round() as i32)
            .unwrap_or(0);
        let mut right = 0;
        if self.md_mode_sizer.is_visible() {
            right += header_slot_px(&self.md_mode_sizer, 54);
        }
        if self.pdf_settings_sizer.is_visible() {
            right += header_slot_px(&self.pdf_settings_sizer, 38);
        }
        if self.versions_sizer.is_visible() {
            right += header_slot_px(&self.versions_sizer, 38);
        }
        if self.gitignore.sizer.is_visible() {
            right += header_slot_px(&self.gitignore.sizer, 168);
        }
        let viewer_half = self.md_mode.is_visible()
            && !self.md_split_layout.stack_full()
            && !self.covering_split.get();
        file_path_max_px(
            width,
            left,
            right,
            viewer_half,
            md_split_half_width(width),
            12,
        )
    }

    fn clear_pins_width(&self) -> i32 {
        let hidden = !self.clear_pins.is_visible();
        if hidden {
            self.clear_pins.set_visible(true);
        }
        let (_, nat, _, _) = self.clear_pins.measure(gtk::Orientation::Horizontal, -1);
        if hidden {
            self.clear_pins.set_visible(false);
        }
        nat.max(1)
    }

    fn copy_path_width(&self) -> i32 {
        let hidden = !self.copy_path.is_visible();
        if hidden {
            self.copy_path.set_visible(true);
        }
        let (_, nat, _, _) = self.copy_path.measure(gtk::Orientation::Horizontal, -1);
        if hidden {
            self.copy_path.set_visible(false);
        }
        nat.max(1)
    }

    /// Ease the bar back to the closed button after the list has gone.
    fn shrink_worklist_bar(&self) {
        self.clear_pins.set_visible(false);
        self.clear_pins.set_opacity(0.0);
        self.copy_path.set_visible(false);
        self.copy_path.set_opacity(0.0);
        let from = self.edited_bar.width().max(self.edited_w.get()).max(1);
        let to = self.edited_bar_rest.get().max(1);
        if from == to {
            self.restore_worklist_button();
            return;
        }
        if let Some(anim) = self.edited_anim.borrow_mut().take() {
            anim.pause();
        }
        self.edited_anim_gen
            .set(self.edited_anim_gen.get().saturating_add(1));
        let gen = self.edited_anim_gen.get();
        let pane = self.clone();
        let target = adw::CallbackAnimationTarget::new(move |t| {
            if pane.edited_anim_gen.get() != gen {
                return;
            }
            pane.paint_bar_width(lerp_px(from, to, t));
        });
        let anim =
            adw::TimedAnimation::new(&self.edited_bar, 0.0, 1.0, FILE_EDITED_MENU_MS, target);
        anim.set_easing(adw::Easing::EaseOutCubic);
        let pane = self.clone();
        anim.connect_done(move |_| {
            if pane.edited_anim_gen.get() != gen {
                return;
            }
            pane.edited_anim.borrow_mut().take();
            pane.restore_worklist_button();
        });
        *self.edited_anim.borrow_mut() = Some(anim.clone());
        anim.play();
    }

    /// Full path width. An ellipsized label's allocated width stops near 30
    /// characters, which left the open header wider than the list.
    fn menu_button_text_px(&self) -> i32 {
        if self.path_menu.width() > 1
            && !self.edited_open.get()
            && !self.edited_bar.has_css_class("file-edited-open")
        {
            return self.path_menu.width();
        }
        let text = self.menu_label.text();
        let layout = self.menu_label.create_pango_layout(Some(&text));
        let (text_w, _) = layout.pixel_size();
        // 8px left + 8px right padding + 4px spacing + 12px arrow = 32px.
        let button_w = text_w.saturating_add(32);
        let (_, button_nat, _, _) = self.path_menu.measure(gtk::Orientation::Horizontal, -1);
        if self.edited_open.get() || self.edited_bar.has_css_class("file-edited-open") {
            button_w.max(1)
        } else {
            button_w.max(button_nat).max(1)
        }
    }

    fn rows_text_px(&self) -> i32 {
        let mut text_w = 0;
        let mut child = self.edited_rows.first_child();
        if child.is_some() {
            while let Some(widget) = child {
                if let Some(label) = edited_row_label_widget(&widget) {
                    let text = label.text();
                    let layout = label.create_pango_layout(Some(&text));
                    let (w, _) = layout.pixel_size();
                    text_w = text_w.max(w);
                }
                child = widget.next_sibling();
            }
            // Copy button (30px), pin button (32px), and row horizontal padding (12px).
            return text_w.saturating_add(74).max(1);
        }
        for row in self.edited_rows_shown.borrow().iter() {
            let layout = self.menu_label.create_pango_layout(Some(&row.label));
            let (w, _) = layout.pixel_size();
            text_w = text_w.max(w);
        }
        let (_, rows_nat, _, _) = self.edited_rows.measure(gtk::Orientation::Horizontal, -1);
        text_w.saturating_add(74).max(rows_nat)
    }

    fn edited_target_w(&self) -> i32 {
        let room = self.worklist_overlay_room();
        let trailing = self
            .copy_path_width()
            .saturating_add(self.clear_pins_width());
        let button_w = self.menu_button_text_px();
        let capped_button_w = if room > 0 {
            button_w.min(room.saturating_sub(trailing).max(1))
        } else {
            button_w
        };
        worklist_shared_width(capped_button_w, self.rows_text_px(), trailing, room)
    }

    /// Host room from the closed slot, the same cap the list uses.
    fn worklist_overlay_room(&self) -> i32 {
        let Some(host) = self.menu_host.borrow().clone() else {
            return 0;
        };
        let origin = self
            .edited_bar_slot
            .compute_bounds(&host)
            .map(|bounds| bounds.x().round() as i32)
            .unwrap_or(0);
        let room = edited_overlay_room(host.width(), origin);
        if room <= 0 {
            return 0;
        }
        let slot_w = self
            .edited_bar_slot
            .width()
            .max(self.edited_bar_slot.size_request().0)
            .max(1);
        room.max(slot_w)
    }

    /// Animate the overlay bar width. The list, when it is up, uses that width.
    fn paint_bar_width(&self, width: i32) {
        let host_w = self
            .menu_host
            .borrow()
            .clone()
            .map(|host| host.width())
            .unwrap_or(0);
        let Some(mut frame) = self.edited_alloc.get() else {
            self.edited_bar.set_size_request(width.max(1), -1);
            return;
        };
        let (_, _, bar_w, _) =
            edited_open_bar_rect(frame.bar_x, frame.bar_y, frame.bar_h, width, host_w);
        frame.bar_w = bar_w;
        if frame.list_on {
            frame.list_w = bar_w;
        }
        self.edited_bar.set_size_request(bar_w, -1);
        if self.edited_alloc.get() == Some(frame) {
            return;
        }
        self.edited_alloc.set(Some(frame));
        if let Some(host) = self.menu_host.borrow().as_ref() {
            host.queue_allocate();
        }
    }

    /// Keep the header placeholder at the closed bar's size.
    fn sync_edited_bar_slot(&self) {
        if self.menu_host.borrow().is_none() {
            return;
        }
        if self.edited_open.get() || self.edited_bar.has_css_class("file-edited-open") {
            return;
        }
        let (_, nat_w, _, _) = self.edited_bar.measure(gtk::Orientation::Horizontal, -1);
        let (_, nat_h, _, _) = self.edited_bar.measure(gtk::Orientation::Vertical, -1);
        let width = nat_w.max(1);
        let height = nat_h.max(1);
        if self.edited_bar_slot.size_request() != (width, height) {
            self.edited_bar_slot.set_size_request(width, height);
        }
    }

    fn sync_header_pin(&self) {
        let dropdown = self.path_stack.visible_child_name().as_deref() == Some("menu");
        let has_file = self.current_rel.borrow().is_some();
        let menu_open = self.edited_open.get() || self.edited_bar.has_css_class("file-edited-open");
        let show = worklist_header_pin_shown(has_file, menu_open, dropdown);
        self.header_pin.set_visible(show);
        self.sync_edited_bar_slot();
        if !show {
            return;
        }
        let pinned = self
            .current_rel
            .borrow()
            .as_ref()
            .and_then(|path| path.to_str().map(str::to_owned))
            .is_some_and(|rel| self.edited_pins.borrow().iter().any(|pin| pin == &rel));
        if pinned {
            self.header_pin.add_css_class("pinned");
            self.header_pin.set_tooltip_text(Some("Unpin"));
        } else {
            self.header_pin.remove_css_class("pinned");
            self.header_pin.set_tooltip_text(Some("Pin"));
        }
    }

    fn worklist_row_rel(&self) -> Option<String> {
        let index = self.edited_hover.get().or_else(|| self.edited_nav.get())?;
        self.edited_rows_shown
            .borrow()
            .get(index)
            .map(|row| row.rel.clone())
    }

    fn worklist_target_rel(&self) -> Option<String> {
        if self.edited_open.get() {
            if let Some(rel) = self.worklist_row_rel() {
                return Some(rel);
            }
        }
        self.current_rel
            .borrow()
            .as_ref()
            .and_then(|path| path.to_str().map(str::to_owned))
    }

    /// Highlighted or hovered Worklist row, otherwise the open file.
    /// None when the list is closed or no path is chosen.
    fn worklist_copy_rel(&self) -> Option<String> {
        if !self.edited_open.get() {
            return None;
        }
        self.worklist_target_rel()
    }

    fn sync_copy_path(&self) {
        self.copy_path
            .set_sensitive(self.worklist_copy_rel().is_some());
    }

    /// Copy `./<rel>` for the Worklist target. No-op when the list is closed.
    pub(crate) fn copy_worklist_path(&self) {
        let Some(rel) = self.worklist_copy_rel() else {
            return;
        };
        let text = worklist_copy_text(&rel);
        if let Some(display) = gtk::gdk::Display::default() {
            display.clipboard().set_text(&text);
        }
        if let Some(index) = self.edited_hover.get().or_else(|| self.edited_nav.get()) {
            if let Some(row_widget) = self.edited_row_widget(index) {
                if let Some((copy_btn, copy_stack)) = edited_row_copy_widgets(&row_widget) {
                    flash_copy_button(&copy_btn, &copy_stack);
                    return;
                }
            }
        }
        self.flash_copy_path();
    }

    fn copy_header_path(&self) {
        let Some(rel) = self
            .current_rel
            .borrow()
            .as_ref()
            .and_then(|path| path.to_str().map(str::to_owned))
            .or_else(|| self.worklist_copy_rel())
        else {
            return;
        };
        let text = worklist_copy_text(&rel);
        if let Some(display) = gtk::gdk::Display::default() {
            display.clipboard().set_text(&text);
        }
        self.flash_copy_path();
    }

    fn copy_row_path(rel: &str, copy_btn: &gtk::Button, copy_stack: &gtk::Stack) {
        let text = worklist_copy_text(rel);
        if let Some(display) = gtk::gdk::Display::default() {
            display.clipboard().set_text(&text);
        }
        flash_copy_button(copy_btn, copy_stack);
    }

    /// Crossfade the copy icon to **Copied**, then restore it.
    fn flash_copy_path(&self) {
        self.copy_path_stack.set_visible_child_name("copied");
        self.copy_path.add_css_class("copied");
        self.copy_path.set_tooltip_text(Some("Copied"));
        self.copy_path
            .update_property(&[gtk::accessible::Property::Label("Copied")]);
        if let Some(id) = self.copy_path_flash.borrow_mut().take() {
            id.remove();
        }
        let pane = self.clone();
        let id = glib::timeout_add_local_once(Duration::from_millis(1600), move || {
            pane.copy_path_flash.borrow_mut().take();
            pane.restore_copy_path_icon();
        });
        *self.copy_path_flash.borrow_mut() = Some(id);
    }

    fn restore_copy_path_icon(&self) {
        self.copy_path_stack.set_visible_child_name("copy");
        self.copy_path.remove_css_class("copied");
        self.copy_path
            .set_tooltip_text(Some(&chrome::tooltip_with_shortcut(
                "Copy path",
                "<Control>c",
            )));
        self.copy_path
            .update_property(&[gtk::accessible::Property::Label("Copy path")]);
    }

    fn notify_worklist_open(&self, open: bool) {
        if let Some(hook) = self.on_worklist_open.borrow().clone() {
            hook(open);
        }
    }

    fn toggle_pin_rel(&self, rel: &str) {
        let mut pins = self.edited_pins.borrow().clone();
        if !pins::toggle_pin(&mut pins, rel) {
            return;
        }
        self.write_pins(pins);
    }

    fn clear_worklist_pins(&self) {
        self.write_pins(Vec::new());
    }

    fn write_pins(&self, pins: Vec<String>) {
        let Some(root) = self.edited_root.borrow().clone() else {
            return;
        };
        if pins::store_pins(&root, &pins).is_ok() {
            self.refresh_edited_menu();
        }
    }

    fn popup_pin_menu(&self, rel: &str, anchor: &gtk::Widget) {
        let pinned = self.edited_pins.borrow().iter().any(|pin| pin == rel);
        self.pin_menu_btn
            .set_label(if pinned { "Unpin" } else { "Pin" });
        *self.pin_menu_rel.borrow_mut() = Some(rel.to_string());
        self.pin_popover.unparent();
        self.pin_popover.set_parent(anchor);
        self.pin_popover.popup();
    }

    fn fill_edited_rows(&self, rows: &[EditedFileMenuRow]) {
        self.pin_popover.popdown();
        self.pin_popover.unparent();
        fill_edited_rows_into(self, &self.edited_rows, rows);
    }

    fn refresh_edited_menu(&self) {
        let current = self
            .current_rel
            .borrow()
            .as_ref()
            .and_then(|path| path.to_str().map(str::to_owned));
        let root = self.edited_root.borrow().clone();
        let stored = root
            .as_ref()
            .map(|root| pins::load_pins(root))
            .unwrap_or_default();
        let visible = root
            .as_ref()
            .map(|root| pins::visible_pins(root, &stored))
            .unwrap_or_default();
        *self.edited_pins.borrow_mut() = stored.clone();
        self.clear_pins.set_sensitive(!stored.is_empty());
        let menu = edited_file_menu(
            &self.edited_candidates.borrow(),
            &visible,
            stored.len(),
            current.as_deref(),
        );
        self.edited_arrow.set_visible(menu.active);
        let changed = self.edited_rows_shown.borrow().as_slice() != menu.rows.as_slice();
        if changed {
            *self.edited_rows_shown.borrow_mut() = menu.rows.clone();
            self.fill_edited_rows(&menu.rows);
            self.edited_rows_n.set(-1);
        }
        self.path_stack
            .set_visible_child_name(if menu.active { "menu" } else { "plain" });
        self.sync_edited_bar_use();
        if menu.active {
            self.prepare_edited_body(menu.rows.len() as i32);
        } else {
            self.edited_rows_shown.borrow_mut().clear();
            self.edited_rows_n.set(-1);
            self.edited_target.set(0);
            if self.edited_open.get() {
                self.close_edited_menu();
            } else {
                self.edited_panel.set_visible(false);
            }
        }
        if let Some(hook) = self.on_edited_menu_active.borrow().clone() {
            hook(menu.active);
        }
        if worklist_label_idle(self.header_path.borrow().is_empty(), menu.active) {
            self.header.add_css_class(RECENT_EDITS_IDLE_CLASS);
        } else {
            self.header.remove_css_class(RECENT_EDITS_IDLE_CLASS);
        }
        self.sync_path_tooltip(menu.active);
        self.sync_path_cap();
        self.sync_header_pin();
        self.sync_copy_path();
        if let Some(hook) = self.on_pins_changed.borrow().clone() {
            hook();
        }
    }

    fn sync_path_tooltip(&self, menu_active: bool) {
        let path = self
            .header
            .tooltip_text()
            .map(|text| text.to_string())
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| self.header_path.borrow().clone());
        self.header
            .set_tooltip_text((!path.is_empty()).then_some(path.as_str()));
        let tip = if path.is_empty() {
            edited_menu_button_label("").to_string()
        } else if menu_active {
            chrome::tooltip_with_shortcut(&path, "<Control>b")
        } else {
            path
        };
        self.menu_label.set_tooltip_text(Some(&tip));
        self.path_menu.set_tooltip_text(Some(&tip));
    }

    /// Keep the path in the viewer half, and clear of the mode cluster.
    fn sync_path_cap(&self) {
        if self.edited_open.get() || self.edited_bar.has_css_class("file-edited-open") {
            return;
        }
        let max_px = self.path_limit_px();
        if max_px <= 0 && self.header_row.width() <= 1 {
            return;
        }
        // Tools already insets the header to the visible column. Halving again
        // squeezes the path into a few characters beside the mode cluster.
        let arrow = if self.path_stack.visible_child_name().as_deref() == Some("menu") {
            16
        } else {
            0
        };
        let text_px = max_px.saturating_sub(arrow);
        let chars = label_chars_for_px(&self.header, text_px);
        let display_path = self.header_path.borrow().clone();
        if !display_path.is_empty() {
            let condensed = condense_label_for_px(&self.header, &display_path, text_px);
            if self.header.text().as_str() != condensed {
                self.header.set_label(&condensed);
            }
            if self.menu_label.text().as_str() != condensed {
                self.menu_label.set_label(&condensed);
            }
        }
        self.header.set_max_width_chars(chars);
        self.menu_label.set_max_width_chars(chars);
        self.sync_edited_bar_slot();
    }

    pub(crate) fn editing_frozen(&self) -> bool {
        self.editing_frozen.get()
    }

    /// Stop typing, auto-save, and later re-enabling of the view until thawed.
    pub(crate) fn set_editing_frozen(&self, frozen: bool) {
        self.editing_frozen.set(frozen);
        if frozen {
            self.cancel_autosave();
            self.set_editable_view(false);
        } else if self.current_rel.borrow().is_some() {
            self.set_editable_view(true);
        }
    }

    pub(crate) fn cancel_autosave(&self) {
        if let Some(id) = self.autosave_source.borrow_mut().take() {
            id.remove();
        }
    }

    fn cancel_undo_flush(&self) {
        if let Some(id) = self.undo_flush.borrow_mut().take() {
            id.remove();
        }
    }

    fn note_history(&self, rel: &Path, next: &str) {
        if self.disk_reload.get() {
            return;
        }
        let kind = if self.history_applying.get() {
            if self.history_redo.get() {
                super::undo::UndoCapture::Redo
            } else {
                super::undo::UndoCapture::Undo
            }
        } else {
            super::undo::UndoCapture::Edit
        };
        let changed = {
            let mut map = self.undo_files.borrow_mut();
            let Some(entry) = map.get_mut(rel) else {
                return;
            };
            super::undo::capture_history(
                &mut entry.undo,
                &mut entry.redo,
                &mut entry.captured,
                next,
                kind,
            )
        };
        if changed {
            self.arm_undo_flush();
        }
    }

    fn arm_undo_flush(&self) {
        self.cancel_undo_flush();
        let pane = self.clone();
        let id = glib::timeout_add_local_once(AUTOSAVE_QUIET, move || {
            pane.undo_flush.borrow_mut().take();
            pane.flush_undo_store();
        });
        *self.undo_flush.borrow_mut() = Some(id);
    }

    /// Write serializable stacks for paths that still have undo or redo steps.
    fn flush_undo_store(&self) {
        self.cancel_undo_flush();
        let Some(root) = self.edited_root.borrow().clone() else {
            return;
        };
        let mut files = super::undo::load_undo(&root);
        for rel in self.undo_dropped.borrow().iter() {
            files.remove(rel);
        }
        for (path, entry) in self.undo_files.borrow().iter() {
            let Some(rel) = path.to_str() else {
                continue;
            };
            if entry.undo.is_empty() && entry.redo.is_empty() {
                files.remove(rel);
                continue;
            }
            if !super::undo::undo_rel_ok(rel) {
                continue;
            }
            files.insert(
                rel.to_string(),
                super::undo::FileUndoRecord {
                    floor: entry.floor.clone(),
                    original: entry.original.clone(),
                    undo: entry.undo.clone(),
                    redo: entry.redo.clone(),
                },
            );
        }
        let _ = super::undo::store_undo(&root, &files);
    }

    fn arm_autosave(&self) {
        self.arm_autosave_after(AUTOSAVE_QUIET);
    }

    fn arm_autosave_after(&self, delay: Duration) {
        self.cancel_autosave();
        let pane = self.clone();
        let delay = if delay.is_zero() {
            Duration::from_millis(1)
        } else {
            delay
        };
        let id = glib::timeout_add_local_once(delay, move || {
            pane.autosave_source.borrow_mut().take();
            pane.fire_autosave();
        });
        *self.autosave_source.borrow_mut() = Some(id);
    }

    fn fire_autosave(&self) {
        let Some(at) = self.last_edit.get() else {
            return;
        };
        let elapsed = at.elapsed();
        if !autosave_due(elapsed) {
            self.arm_autosave_after(AUTOSAVE_QUIET.saturating_sub(elapsed));
            return;
        }
        let current = self.buffer_text();
        let last = self.original.borrow().clone().unwrap_or_default();
        if autosave_skips_identical(&last, &current) {
            return;
        }
        if let Some(hook) = self.on_autosave.borrow().clone() {
            hook();
        }
        self.flush_undo_store();
    }

    fn set_editable_view(&self, on: bool) {
        self.view.set_editable(on);
        self.view.set_cursor_visible(on);
        self.sync_file_actions();
    }

    fn set_path_header(&self, display_path: &str, abs_tooltip: Option<&str>) {
        self.header_path.replace(display_path.to_string());
        self.header.set_tooltip_text(abs_tooltip);
        self.sync_path_tooltip(self.path_stack.visible_child_name().as_deref() == Some("menu"));
        // The bar stays up with no file. Versions is the control that hides.
        self.header_row.set_visible(true);
        paint_header(&self.header, &self.menu_label, display_path);
        self.sync_header_pin();
        self.sync_undo_redo();
    }

    fn clear_buffer(&self) {
        self.original.replace(None);
        self.detach_to_scratch();
        let scratch = self.scratch.clone();
        scratch.begin_irreversible_action();
        scratch.set_text("");
        scratch.end_irreversible_action();
        scratch.set_language(None::<&sourceview5::Language>);
        self.set_editable_view(false);
        self.sync_dirty();
    }

    /// Point the view at the scratch buffer. Does not `set_text` on a stored file buffer.
    fn detach_to_scratch(&self) {
        let scratch = self.scratch.clone();
        if same_buffer(&self.live(), &scratch) {
            return;
        }
        self.view.set_buffer(Some(&scratch));
        self.buf.install(&scratch);
        self.rebuild_search_context(&scratch);
    }

    fn sync_dirty(&self) {
        self.apply_dirty(true);
    }

    /// Keystroke path. GTK reports both undo and redo false until the user
    /// action ends, which is before auto-save. Do not apply that reading.
    fn sync_dirty_while_typing(&self) {
        self.apply_dirty(false);
    }

    fn apply_dirty(&self, settle_undo: bool) {
        let dirty = self.is_dirty();
        self.sync_file_actions();
        if settle_undo {
            self.sync_undo_redo();
        } else {
            self.sync_undo_from_change();
        }
        if let Some(hook) = self.on_dirty.borrow().clone() {
            hook(dirty);
        }
    }

    /// Opened document text. Not the auto-save baseline.
    fn at_document_floor(&self) -> bool {
        let Some(rel) = self.current_rel.borrow().clone() else {
            return false;
        };
        let Some(floor) = self
            .undo_files
            .borrow()
            .get(&rel)
            .map(|entry| entry.floor.clone())
        else {
            return false;
        };
        self.buffer_text() == floor
    }

    /// Ignore the mid-keystroke clear. The settled pair arrives on `can-undo`.
    /// `undo()` / `redo()` also emit `changed` before the flags move.
    fn sync_undo_from_change(&self) {
        if self.history_applying.get() {
            return;
        }
        let buf = self.live();
        if undo_redo_reading_settled(true, buf.can_undo(), buf.can_redo()) {
            self.sync_undo_redo();
        }
    }

    /// `notify::can-undo` / `can-redo`. A both-clear value is also the open
    /// keystroke (`end-user-action` fires before this notify restores the stack).
    fn on_undo_flag_notify(&self) {
        let buf = self.live();
        match undo_flag_apply(buf.can_undo(), buf.can_redo()) {
            UndoFlagApply::Now => self.sync_undo_redo(),
            UndoFlagApply::ConfirmLater => self.arm_undo_settle(),
        }
    }

    /// Re-read after the keystroke. The in-user clear must not stick.
    fn arm_undo_settle(&self) {
        if self.undo_settle_armed.replace(true) {
            return;
        }
        let pane = self.clone();
        glib::idle_add_local_once(move || {
            pane.undo_settle_armed.set(false);
            pane.sync_undo_redo();
        });
    }

    /// Undo and Redo stay in the header while the file bar is up.
    /// No selected file disables them. It does not hide them or follow dirty.
    fn sync_undo_redo(&self) {
        let buf = self.live();
        let open = self.header_row.is_visible();
        let can_undo = buf.can_undo();
        let can_redo = buf.can_redo();
        let show = undo_redo_shown_with_worklist(
            undo_redo_header_shown(
                open,
                self.md_mode.is_visible(),
                self.tools_overlay.get() && !self.tools_wide.get(),
                self.markdown_editor_shown(),
                self.markdown_preview_shown(),
                self.split_closing_under_tools(),
            ),
            self.edited_open.get() || self.edited_bar.has_css_class("file-edited-open"),
        );
        let anchor = undo_redo_anchors_editor_half(show && self.split_half_visible());
        self.undo_anchor_half.set(anchor);
        let steps = undo_redo_steps(open, self.at_document_floor(), can_undo, can_redo);
        let undo_on = steps.undo;
        let redo_on = steps.redo;
        let layout = self.undo_sizer.is_visible() != (show && !anchor)
            || self.redo_sizer.is_visible() != (show && !anchor)
            || self.undo.is_visible() != show;
        self.undo.set_visible(show);
        self.undo.set_sensitive(undo_on);
        self.undo_sizer.set_visible(show && !anchor);
        self.redo.set_visible(show);
        self.redo.set_sensitive(redo_on);
        self.redo_sizer.set_visible(show && !anchor);
        if layout {
            self.header_row.queue_allocate();
        }
        if let Some(hook) = self.on_undo.borrow().clone() {
            hook(show && undo_on, show && redo_on);
        }
    }

    /// Save stays hidden. Auto-save writes; Ctrl+S still flushes.
    /// A quiet keystroke must not allocate the header.
    fn sync_file_actions(&self) {
        let show = file_actions_shown(self.view.is_editable(), self.is_dirty());
        if self.save.is_visible() == show && self.file_actions.is_visible() == show {
            return;
        }
        self.save.set_visible(show);
        self.save.set_sensitive(show);
        self.file_actions.set_visible(show);
        self.file_actions_sizer.set_visible(show);
        if show {
            self.save.add_css_class("accent");
        } else {
            self.save.remove_css_class("accent");
        }
        self.header_row.queue_allocate();
    }

    fn drop_markdown_preview(&self) {
        self.preview_host.close_if(self, RegisteredKind::Markdown);
        self.clear_markdown_widgets();
    }

    fn clear_markdown_widgets(&self) {
        self.md_nav
            .fill_gen
            .set(self.md_nav.fill_gen.get().wrapping_add(1));
        self.md_nav.scroll_hold.set(false);
        self.md_nav.painted_blocks.borrow_mut().clear();
        self.md_painted.replace(None);
        clear_box(&self.md_box);
    }

    fn set_md_mode_chrome(&self, on: bool) {
        if on {
            self.md_mode.set_visible(true);
            self.md_mode_sizer.set_visible(true);
        } else {
            self.md_mode.set_visible(false);
            self.md_mode_sizer.set_visible(false);
            self.md_mode.remove_css_class("md-mode-expanded");
            self.md_mode_sizer.remove_css_class("md-mode-expanded");
            // A source file must not keep a markdown cover. That flag used to
            // freeze the file column at full width under Tools.
            let release_column = self.covering_split.get();
            self.covering_split.set(false);
            self.covering_editor_front.set(false);
            if release_column {
                self.sync_tools_column();
            }
        }
    }

    fn show_work_page(&self, md: bool) {
        self.set_md_mode_chrome(md);
        self.pages.set_visible_child_name("work");
    }

    /// Window owns `editor_slide`. Call this when Split no longer holds the host full width.
    pub(crate) fn bind_tools_column(&self, hook: Rc<dyn Fn()>) {
        *self.on_tools_column.borrow_mut() = Some(hook);
    }

    fn sync_tools_column(&self) {
        if let Some(hook) = self.on_tools_column.borrow().clone() {
            hook();
        }
    }

    #[must_use]
    pub(crate) fn compare_showing(&self) -> bool {
        self.pages.visible_child_name().as_deref() == Some("compare")
    }

    #[must_use]
    pub(crate) fn shows_compare(&self, left: &Path, right: &Path) -> bool {
        self.compare_showing()
            && self
                .compare_pair
                .borrow()
                .as_ref()
                .is_some_and(|(a, b)| a == left && b == right)
    }

    fn stop_compare_slide(&self) {
        self.compare_anim_gen
            .set(self.compare_anim_gen.get().wrapping_add(1));
        if let Some(anim) = self.compare_anim.borrow_mut().take() {
            anim.pause();
        }
    }

    fn clear_compare_page(&self) {
        self.stop_compare_slide();
        let was_compare = self.compare_pair.borrow_mut().take().is_some();
        if was_compare {
            self.compare_left_buf.set_text("");
            self.compare_right_buf.set_text("");
            self.compare_layout.set_progress(0.0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn show_compare_files(
        &self,
        left_rel: &Path,
        left_display: &str,
        left_tooltip: Option<&str>,
        left_text: &str,
        right_rel: &Path,
        right_display: &str,
        right_tooltip: Option<&str>,
        right_text: &str,
    ) {
        let same_pair = self.shows_compare(left_rel, right_rel);
        self.stop_compare_slide();
        self.release_embedded_help();
        self.hide_find();
        self.clear_buffer();
        let header_display = format!("{left_display}  ·  {right_display}");
        let header_tip = match (left_tooltip, right_tooltip) {
            (Some(l), Some(r)) => Some(format!("{l}  ·  {r}")),
            (Some(l), None) => Some(l.to_string()),
            (None, Some(r)) => Some(r.to_string()),
            (None, None) => None,
        };
        self.set_path_header(&header_display, header_tip.as_deref());
        self.current_rel
            .borrow_mut()
            .replace(left_rel.to_path_buf());
        self.sync_gitignore_button(None);
        self.refresh_edited_menu();
        self.set_md_mode_chrome(false);
        self.md_workdir.replace(None);
        self.drop_markdown_preview();
        self.md_index.set_headings(Vec::new());
        self.sync_index_visible();
        self.preview_host.close(self);
        self.media.note_raster_target(None, None);
        self.media.clear();
        self.media_stamp.set(None);
        self.pending_scroll.set(None);

        let lang_mgr = sourceview5::LanguageManager::default();
        let left_lang = lang_mgr.guess_language(Some(left_rel), None);
        let right_lang = lang_mgr.guess_language(Some(right_rel), None);
        self.compare_left_buf
            .set_highlight_syntax(editor_highlights(left_text.len()));
        self.compare_left_buf.set_language(left_lang.as_ref());
        self.compare_left_buf.set_text(left_text);
        self.compare_right_buf
            .set_highlight_syntax(editor_highlights(right_text.len()));
        self.compare_right_buf.set_language(right_lang.as_ref());
        self.compare_right_buf.set_text(right_text);

        self.compare_left_title.set_label(left_display);
        self.compare_left_title.set_tooltip_text(left_tooltip);
        self.compare_right_title.set_label(right_display);
        self.compare_right_title.set_tooltip_text(right_tooltip);
        if !same_pair {
            editor_scroll_to_top(&self.compare_left_scroll);
            editor_scroll_to_top(&self.compare_right_scroll);
        }
        *self.compare_pair.borrow_mut() = Some((left_rel.to_path_buf(), right_rel.to_path_buf()));
        self.compare_layout.set_stack_full(false);
        self.pages.set_visible_child_name("compare");
        self.sync_tools_column();
        self.sync_file_versions(false, false);
        self.sync_file_nav();
        self.sync_undo_redo();
        if !same_pair {
            self.play_compare_open_slide();
        }
    }

    fn play_compare_open_slide(&self) {
        self.stop_compare_slide();
        if !self.compare_split.is_mapped() {
            self.compare_layout.set_progress(0.0);
            return;
        }
        self.compare_layout.set_progress(pane::TOOLS_SLIDE_FULL);
        let layout = self.compare_layout.clone();
        let target = adw::CallbackAnimationTarget::new(move |value| {
            layout.set_progress(value);
        });
        let anim =
            crate::slide::overlay_spring(&self.compare_split, pane::TOOLS_SLIDE_FULL, 0.0, target);
        let gen = self.compare_anim_gen.get();
        let pane = self.clone();
        anim.connect_done(move |_| {
            if pane.compare_anim_gen.get() != gen {
                return;
            }
            pane.compare_anim.borrow_mut().take();
            pane.compare_layout.set_progress(0.0);
        });
        *self.compare_anim.borrow_mut() = Some(anim.clone());
        anim.play();
    }

    pub(crate) fn complete_background_compare_load(&self, rel: &Path, full_text: &str) {
        if !self.compare_showing() {
            return;
        }
        let pair = self.compare_pair.borrow().clone();
        let Some((left, right)) = pair else {
            return;
        };
        if left == rel {
            let val = self.compare_left_scroll.vadjustment().value();
            self.compare_left_buf
                .set_highlight_syntax(editor_highlights(full_text.len()));
            self.compare_left_buf.set_text(full_text);
            self.compare_left_scroll.vadjustment().set_value(val);
        }
        if right == rel {
            let val = self.compare_right_scroll.vadjustment().value();
            self.compare_right_buf
                .set_highlight_syntax(editor_highlights(full_text.len()));
            self.compare_right_buf.set_text(full_text);
            self.compare_right_scroll.vadjustment().set_value(val);
        }
    }

    pub(crate) fn show_none(&self, title: &str, description: &str) {
        self.clear_compare_page();
        self.release_embedded_help();
        self.hide_find();
        self.clear_buffer();
        self.set_path_header("", None);
        self.current_rel.borrow_mut().take();
        self.sync_gitignore_button(None);
        self.refresh_edited_menu();
        let _unchanged = crate::window::set_empty_copy(&self.empty, title, description);
        self.set_md_mode_chrome(false);
        // The empty page shares the file column. A Split hold leaves that
        // column full width; recenter it beside an open Tools pane.
        self.sync_tools_column();
        self.md_workdir.replace(None);
        self.drop_markdown_preview();
        self.md_index.set_headings(Vec::new());
        self.sync_index_visible();
        self.preview_host.close(self);
        self.media.note_raster_target(None, None);
        self.media.clear();
        self.pending_scroll.set(None);
        self.pages.set_visible_child_name("none");
        self.media_stamp.set(None);
        self.sync_file_versions(false, false);
        self.sync_file_nav();
        self.sync_undo_redo();
    }

    /// The open measure runs after `show`. On its last failure, leave the media page.
    fn arm_corrupt_pdf_binary(&self, rel: &Path, display_path: &str, abs_tooltip: Option<&str>) {
        let pane = self.clone();
        let media = self.media.clone();
        let rel = rel.to_path_buf();
        let display_path = display_path.to_string();
        let tooltip = abs_tooltip.map(str::to_string);
        media.connect_unreadable(move || {
            let open = pane.current_rel.borrow().clone();
            if open.as_deref() != Some(rel.as_path()) {
                return;
            }
            let message = binary_message(&display_path);
            pane.show_binary(&rel, &display_path, tooltip.as_deref(), &message);
        });
    }

    pub(crate) fn show_binary(
        &self,
        rel: &Path,
        display_path: &str,
        abs_tooltip: Option<&str>,
        message: &str,
    ) {
        self.clear_compare_page();
        self.release_embedded_help();
        self.hide_find();
        self.clear_buffer();
        self.set_path_header(display_path, abs_tooltip);
        self.current_rel.borrow_mut().replace(rel.to_path_buf());
        self.sync_gitignore_button(None);
        self.refresh_edited_menu();
        self.binary.set_description(Some(message));
        self.set_md_mode_chrome(false);
        self.md_workdir.replace(None);
        self.drop_markdown_preview();
        self.md_index.set_headings(Vec::new());
        self.sync_index_visible();
        self.media.clear();
        self.media_stamp.set(None);
        let _opened = self.preview_host.open_fallback(self, rel);
        self.sync_file_versions(false, false);
        self.sync_file_nav();
        self.sync_undo_redo();
    }

    pub(crate) fn show_media(
        &self,
        rel: &Path,
        display_path: &str,
        abs_tooltip: Option<&str>,
        kind: PreviewKind,
        bytes: &[u8],
    ) -> bool {
        self.release_embedded_help();
        self.note_raster_file(rel);
        let opened = self.preview_host.open(self, rel, Some(bytes), bytes, false);
        if !opened.shown {
            return false;
        }
        self.finish_media_page(rel, display_path, abs_tooltip, kind, opened.sides);
        true
    }

    /// The file is past the raster byte cap, so its bytes were not loaded.
    pub(crate) fn show_raster_over_limit(
        &self,
        rel: &Path,
        display_path: &str,
        abs_tooltip: Option<&str>,
    ) -> bool {
        self.release_embedded_help();
        self.note_raster_file(rel);
        let opened = self.preview_host.open_over_limit(self, rel);
        if !opened.shown {
            return false;
        }
        self.finish_media_page(rel, display_path, abs_tooltip, PreviewKind::Raster, false);
        true
    }

    fn note_raster_file(&self, rel: &Path) {
        let root = self.edited_root.borrow().clone();
        self.media.note_raster_target(root.as_deref(), Some(rel));
    }

    fn finish_media_page(
        &self,
        rel: &Path,
        display_path: &str,
        abs_tooltip: Option<&str>,
        kind: PreviewKind,
        sides: bool,
    ) {
        self.clear_compare_page();
        if sides {
            self.md_split.queue_allocate();
        }
        self.hide_find();
        self.clear_buffer();
        self.set_editable_view(false);
        self.set_path_header(display_path, abs_tooltip);
        self.current_rel.borrow_mut().replace(rel.to_path_buf());
        if kind == PreviewKind::Pdf {
            self.arm_corrupt_pdf_binary(rel, display_path, abs_tooltip);
        } else {
            self.media.clear_unreadable();
        }
        self.sync_gitignore_button(None);
        self.refresh_edited_menu();
        self.set_md_mode_chrome(false);
        self.md_workdir.replace(None);
        self.drop_markdown_preview();
        self.md_index.set_headings(Vec::new());
        self.sync_index_visible();
        self.media_stamp.set(None);
        self.pages.set_visible_child_name("media");
        self.sync_file_versions(true, false);
        self.sync_file_nav();
        self.sync_undo_redo();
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
        self.clear_compare_page();
        self.release_embedded_help();
        let language =
            sourceview5::LanguageManager::default().guess_language(Some(language_path), None);
        if !self.reuse_file_buffer(rel) {
            self.load_file_buffer(rel, text, language.as_ref(), workdir);
            editor_place_insert_start(&self.live());
        }
        let restore = self.pending_scroll.take();
        let keep_scroll = restore.is_some_and(|(editor, viewer)| editor > 0 || viewer > 0);
        // A new generation stops the previous file's pin. Zero leaves Back / Forward alone.
        let gen = self.open_top_gen.get().wrapping_add(1).max(1);
        if !keep_scroll {
            // Drop a pending heading restore from the file we just left.
            // Otherwise it lands on this buffer after layout and clamps to the bottom.
            self.restore_gen.set(self.restore_gen.get().wrapping_add(1));
            self.last_anchor.set(ScrollAnchor::ratio(0.0));
            self.scroll_lock.set(false);
            self.open_top_gen.set(gen);
            schedule_open_top(
                self.view.clone(),
                self.file_scroll.clone(),
                gen,
                self.open_top_gen.clone(),
            );
        } else {
            self.open_top_gen.set(0);
        }
        if self.editing_frozen.get() {
            self.set_editable_view(false);
        } else {
            self.set_editable_view(true);
        }
        self.preview_host.close(self);
        self.media.clear();
        self.media_stamp.set(None);
        self.set_path_header(display_path, abs_tooltip);
        self.current_rel.borrow_mut().replace(rel.to_path_buf());
        self.sync_gitignore_button(workdir);
        self.refresh_edited_menu();
        self.md_workdir
            .replace(workdir.map(std::path::Path::to_path_buf));
        if markdown::is_markdown_path(rel) {
            let keep_fragment = self.md_nav.pending_fragment.borrow().is_some();
            self.md_nav
                .fill_scroll
                .set(if keep_fragment || keep_scroll {
                    PreviewFillScroll::Leave
                } else {
                    PreviewFillScroll::Top
                });
            self.show_work_page(true);
            let mode = self.md_view_for_markdown();
            if md_open_covers_as_preview(self.tools_overlay.get() && !self.tools_wide.get()) {
                self.apply_markdown_tools_preview();
            } else {
                if self.covering_split.get() {
                    self.covering_split.set(false);
                    self.covering_editor_front.set(false);
                }
                match mode {
                    MdViewMode::Split => self.set_md_view(MdViewMode::Split),
                    MdViewMode::Preview => self.set_md_view(MdViewMode::Preview),
                    MdViewMode::Editor => self.set_md_view(MdViewMode::Editor),
                }
            }
            if self.preview_visible() {
                self.rebuild_markdown_preview();
            }
            if keep_fragment {
            } else if let Some((editor, viewer)) = restore.filter(|_| keep_scroll) {
                self.viewer_ignore.set(2);
                self.last_anchor.set(ScrollAnchor::ratio(
                    f64::from(editor) / f64::from(crate::workdir::SCROLL_PLACE_MAX),
                ));
                schedule_scrolled_place(self.file_scroll.clone(), editor);
                schedule_scrolled_place(self.md_nav.md_scroll.clone(), viewer);
            } else {
                self.viewer_ignore.set(2);
                self.last_anchor.set(ScrollAnchor::ratio(0.0));
                editor_scroll_to_top(&self.md_nav.md_scroll);
                let scroll = self.md_nav.md_scroll.clone();
                glib::idle_add_local_once(move || editor_scroll_to_top(&scroll));
            }
            self.md_nav.fill_scroll.set(PreviewFillScroll::Preserve);
        } else {
            self.show_work_page(false);
            self.md_nav.md_scroll.set_visible(false);
            self.file_scroll.set_visible(true);
            // The Tools markdown cover turns targeting off so the editor
            // does not take the wheel. A source file is that target again.
            self.file_scroll.set_can_target(true);
            self.md_index.set_headings(Vec::new());
            self.sync_index_visible();
            if let Some((editor, _)) = restore.filter(|_| keep_scroll) {
                schedule_scrolled_place(self.file_scroll.clone(), editor);
            }
            let shown = self.buffer_text();
            let bytes = shown.into_bytes();
            let _opened = self
                .preview_host
                .open(self, rel, Some(&bytes), &bytes, false);
        }
        self.sync_dirty();
        self.sync_file_versions(true, false);
        self.sync_file_nav();
    }

    /// Paint embedded help in the preview pane. The editor stays hidden and the text is not a file.
    /// **Icon info** writes `.git-mgr/data/README.md` instead of calling this.
    #[allow(dead_code)]
    pub(crate) fn show_repository_icon_help(&self, markdown: &str) {
        self.clear_compare_page();
        self.cancel_autosave();
        self.hide_find();
        self.current_rel.borrow_mut().take();
        self.sync_gitignore_button(None);
        self.clear_buffer();
        self.set_editable_view(false);
        self.embedded_help.set(true);
        self.preview_host.close(self);
        self.media.clear();
        self.media_stamp.set(None);
        self.md_workdir.replace(None);
        self.pending_scroll.set(None);
        self.show_work_page(true);
        self.set_md_view(MdViewMode::Preview);
        self.md_nav.fill_scroll.set(PreviewFillScroll::Top);
        fill_markdown_preview(&self.md_box, markdown, &self.md_nav);
        self.md_painted.replace(Some(markdown.to_string()));
        self.md_index
            .set_headings(md_index::entries_from_markdown(markdown));
        self.sync_index_visible();
        self.set_path_header("Repository icon", Some("How to set .git-mgr/data/icon.svg"));
        self.refresh_edited_menu();
        self.sync_file_versions(false, false);
        self.sync_file_nav();
        self.sync_undo_redo();
        self.hold_embedded_preview();
        editor_scroll_to_top(&self.md_nav.md_scroll);
    }

    fn schedule_markdown_preview_rebuild(&self) {
        if !self.preview_visible() {
            return;
        }
        if self.preview_rebuild_queued.get() {
            return;
        }
        self.preview_rebuild_queued.set(true);
        let pane = self.clone();
        glib::timeout_add_local_once(SCROLL_FRAME, move || {
            pane.preview_rebuild_queued.set(false);
            if pane.preview_visible() {
                pane.rebuild_markdown_preview();
            }
        });
    }

    fn rebuild_markdown_preview(&self) {
        if self.embedded_help.get() {
            return;
        }
        let Some(rel) = self.current_rel.borrow().clone() else {
            return;
        };
        let text = self.buffer_text();
        let opened =
            self.preview_host
                .refresh(self, &rel, Some(text.as_bytes()), text.as_bytes(), false);
        if opened.sides {
            self.md_split.queue_allocate();
        }
    }

    /// Read-only Markdown paint. Undo, scroll, and the source buffer stay here.
    fn paint_markdown_preview(&self) {
        if self.embedded_help.get() {
            return;
        }
        let text = self.buffer_text();
        if self.md_painted.borrow().as_deref() == Some(text.as_str()) {
            return;
        }
        fill_markdown_preview(&self.md_box, &text, &self.md_nav);
        self.md_painted.replace(Some(text));
        self.refresh_index();
    }

    fn show_source_page(&self) {
        if self.md_mode.is_visible() {
            self.set_md_view(MdViewMode::Editor);
        } else {
            self.file_scroll.set_visible(true);
            self.view.grab_focus();
        }
    }

    /// Files-tree Enter. Preview becomes the editor. The caret takes the keyboard.
    pub(crate) fn focus_for_edit(&self) -> bool {
        if self.current_rel.borrow().is_none() {
            return false;
        }
        if self.pages.visible_child_name().as_deref() != Some("work") {
            return false;
        }
        if self.md_mode.is_visible() && !self.editor_visible() {
            self.show_source_page();
            return true;
        }
        if !self.view.is_editable() {
            return false;
        }
        self.view.grab_focus();
        true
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
        if self.tools_overlay.get() && !self.tools_wide.get() && mode == MdViewMode::Split {
            self.md_view.set(MdViewMode::Split);
            self.covering_split.set(true);
            self.covering_editor_front.set(false);
            self.set_covering_split_view(MdViewMode::Preview);
            // Half geometry: Preview holds, Editor slides with Tools.
            self.md_split_layout.set_stack_full(false);
            self.pin_split_tuck();
            // The empty page insets the column. Split needs the full host again
            // or Preview sits in half of that column with a gap before Tools.
            self.sync_tools_column();
            self.sync_md_view_buttons();
            self.sync_tools_header_chrome();
            self.sync_path_cap();
            self.hold_embedded_preview();
            return;
        }
        if self.tools_overlay.get() && !self.tools_wide.get() && self.covering_split.get() {
            self.md_view.set(mode);
            self.set_covering_split_view(mode);
            self.md_split_layout
                .set_stack_full(mode != MdViewMode::Split);
            self.pin_split_tuck();
            self.sync_tools_column();
            self.sync_tools_header_chrome();
            self.sync_path_cap();
            self.hold_embedded_preview();
            return;
        }
        if mode == MdViewMode::Editor {
            self.covering_split.set(false);
        }
        let covering = self.covering_split.get();
        let prev = self.md_view.get();
        let stack = md_split_stack_full(mode, covering);
        let was_stack = md_split_stack_full(prev, covering);
        let preview = mode != MdViewMode::Editor || stack;
        let editor = mode != MdViewMode::Preview || stack;
        self.md_view.set(mode);
        self.md_nav.md_scroll.set_visible(preview);
        self.file_scroll.set_visible(editor);
        self.md_split_layout.set_stack_full(stack);
        if stack {
            self.restack_covering_split(mode == MdViewMode::Editor);
        }
        self.file_scroll.set_can_target(mode != MdViewMode::Preview);
        self.md_nav
            .md_scroll
            .set_can_target(mode != MdViewMode::Editor);
        if preview && !self.embedded_help.get() {
            let text = self.buffer_text();
            if self.md_painted.borrow().as_deref() != Some(text.as_str()) {
                fill_markdown_preview(&self.md_box, &text, &self.md_nav);
                self.md_painted.replace(Some(text));
                self.refresh_index();
            }
        }
        if mode == MdViewMode::Split {
            self.md_split_layout.layout_changed();
        }
        if mode == MdViewMode::Editor {
            self.view.grab_focus();
        }
        self.recompute_index_kind();
        self.sync_index_visible();
        self.sync_md_view_buttons();
        self.sync_md_split_pane_rule();
        if stack != was_stack {
            self.restore_scroll_after_uncover();
        } else if !stack {
            self.restore_scroll_sync();
        }
        self.sync_tools_header_chrome();
        self.sync_path_cap();
        self.hold_embedded_preview();
    }

    fn hold_embedded_preview(&self) {
        if !self.embedded_help.get() {
            return;
        }
        self.file_scroll.set_visible(false);
        self.file_scroll.set_can_target(false);
        self.md_nav.md_scroll.set_visible(true);
        self.md_nav.md_scroll.set_can_target(true);
        self.viewer_btn.set_sensitive(false);
        self.split_btn.set_sensitive(false);
        self.editor_btn.set_sensitive(false);
    }

    fn release_embedded_help(&self) {
        self.embedded_help.set(false);
        self.viewer_btn.set_sensitive(true);
        self.split_btn.set_sensitive(true);
        self.editor_btn.set_sensitive(true);
    }

    fn sync_md_split_pane_rule(&self) {
        if self.md_nav.md_scroll.is_visible()
            && self.file_scroll.is_visible()
            && !self.md_split_layout.stack_full()
        {
            self.md_nav.md_scroll.add_css_class("pane-rule-start");
        } else {
            self.md_nav.md_scroll.remove_css_class("pane-rule-start");
        }
    }

    /// Tools is open. Split keeps half width so Preview can hold while Editor
    /// slides. Editor-only fills the inset file column.
    fn set_covering_split_view(&self, mode: MdViewMode) {
        self.md_nav.md_scroll.set_visible(true);
        self.file_scroll.set_visible(true);
        match mode {
            MdViewMode::Editor => {
                self.covering_editor_front.set(true);
                self.restack_covering_split(true);
                self.file_scroll.set_can_target(true);
                self.md_nav.md_scroll.set_can_target(false);
                self.md_split_layout.set_stack_full(true);
                self.view.grab_focus();
            }
            MdViewMode::Preview | MdViewMode::Split => {
                self.covering_editor_front.set(false);
                self.restack_covering_split(false);
                self.file_scroll.set_can_target(false);
                self.md_nav.md_scroll.set_can_target(true);
                // Split holds Preview at half width. Preview-only fills the inset column.
                self.md_split_layout
                    .set_stack_full(self.md_view.get() != MdViewMode::Split);
                let text = self.buffer_text();
                if self.md_painted.borrow().as_deref() != Some(text.as_str()) {
                    fill_markdown_preview(&self.md_box, &text, &self.md_nav);
                    self.md_painted.replace(Some(text));
                    self.refresh_index();
                }
            }
        }
        self.sync_index_visible();
        self.sync_md_view_buttons();
        self.sync_md_split_pane_rule();
        self.sync_tools_header_chrome();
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
        let shown = if self.covering_split.get() {
            if !self.tools_overlay.get() {
                MdViewMode::Split
            } else if self.covering_editor_front.get() {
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

    pub(crate) fn set_tools_wide(&self, wide: bool, clamp_px: i32) {
        self.chrome_slide.set_wide_column(wide, clamp_px);
        if self.tools_wide.replace(wide) == wide {
            return;
        }
        if !self.tools_overlay.get() {
            return;
        }
        if wide {
            if self.covering_split.get() {
                self.covering_split.set(false);
                self.covering_editor_front.set(false);
            }
            self.split_btn.set_sensitive(true);
            self.md_split_layout.set_progress(0.0);
            self.chrome_slide.set_progress(0.0);
            if self.md_mode.is_visible() {
                let mode = self.md_view_for_markdown();
                self.set_md_view(mode);
            }
            self.sync_tools_column();
            self.sync_tools_header_chrome();
            self.sync_path_cap();
        } else {
            self.on_tools_overlay(true);
            self.sync_tools_column();
        }
    }

    /// Native Split under Tools. Preview stays put; Editor slides with the pane.
    /// Other files follow the column inset instead.
    #[must_use]
    pub(crate) fn holds_preview_static(&self) -> bool {
        self.covering_split.get()
            && !self.covering_editor_front.get()
            && self.md_view.get() == MdViewMode::Split
    }

    pub(crate) fn set_tools_progress(&self, progress: f64) {
        self.index_tools_progress.set(progress);
        let follow_tuck = !self.tools_wide.get()
            && !(self.tools_overlay.get()
                && self.covering_split.get()
                && self.covering_editor_front.get());
        if follow_tuck {
            self.md_split_layout.set_progress(progress);
        } else if self.tools_wide.get() {
            self.md_split_layout.set_progress(0.0);
        }
        if !self.tools_overlay.get() && self.covering_split.get() {
            // Split: keep half width so Preview holds and Editor can slide out.
            // Other modes keep filling the column as it grows back.
            self.md_split_layout
                .set_stack_full(!self.holds_preview_static());
        }
        if progress < pane::TOOLS_SLIDE_REST_EPS
            && !self.tools_overlay.get()
            && self.covering_split.get()
        {
            self.covering_split.set(false);
            self.covering_editor_front.set(false);
            let mode = self.md_view_for_markdown();
            self.md_view.set(mode);
            let stack = md_split_stack_full(mode, false);
            self.md_nav
                .md_scroll
                .set_visible(mode != MdViewMode::Editor || stack);
            self.file_scroll
                .set_visible(mode != MdViewMode::Preview || stack);
            self.md_split_layout.set_stack_full(stack);
            if stack {
                self.restack_covering_split(mode == MdViewMode::Editor);
            }
            self.split_btn.set_sensitive(true);
            self.file_scroll.set_can_target(mode != MdViewMode::Preview);
            self.md_nav
                .md_scroll
                .set_can_target(mode != MdViewMode::Editor);
            self.sync_md_view_buttons();
            self.sync_md_split_pane_rule();
            self.recompute_index_kind();
            self.sync_tools_header_chrome();
        }
        // Split holds the host full width, so the header tracks Tools on its own.
        // Every other file already insets the whole column, including the header.
        let chrome = if self.holds_preview_static() {
            progress
        } else {
            0.0
        };
        self.chrome_slide.set_progress(chrome);
        self.sync_path_cap();
        if !self.covering_split.get() {
            self.sync_index_visible();
        }
    }

    /// Docked Tools has no overlay spring: snap Index collapsed or restored.
    pub(crate) fn snap_index_tools_collapsed(&self, collapsed: bool) {
        self.index_tools_progress
            .set(if collapsed { 1.0 } else { 0.0 });
        self.sync_index_visible();
    }

    /// Tools overlay covers Split as Viewer. Editor-only stays Editor.
    /// Select Viewer before disabling Split: GTK will not move a radio group
    /// off an insensitive active button. `md_view` stays Split.
    /// The tuck keeps Viewer at half width. A full-width stack would grow it
    /// under the Tools overlay.
    pub(crate) fn on_tools_overlay(&self, open: bool) {
        self.tools_overlay.set(open);
        if !self.md_mode.is_visible() || self.tools_wide.get() {
            self.split_btn.set_sensitive(true);
            self.covering_split.set(false);
            self.covering_editor_front.set(false);
            self.recompute_index_kind();
            self.sync_index_visible();
            self.sync_tools_header_chrome();
            self.sync_path_cap();
            return;
        }
        if open && self.md_view.get() == MdViewMode::Split && !self.covering_split.get() {
            self.covering_split.set(true);
            self.covering_editor_front.set(false);
            self.sync_md_view_buttons();
            // A prior Editor visit leaves the editor widget above the viewer.
            self.restack_covering_split(false);
            self.md_split_layout.set_stack_full(false);
            self.pin_split_tuck();
        }
        if open && self.md_view.get() == MdViewMode::Preview {
            self.restack_covering_split(false);
        }
        self.split_btn
            .set_sensitive(!open && !self.covering_split.get());
        if !open && self.covering_split.get() {
            self.sync_md_view_buttons();
        }
        self.recompute_index_kind();
        self.sync_index_visible();
        self.sync_tools_header_chrome();
        self.sync_path_cap();
    }

    /// Markdown open while Tools is showing, including a Preview link and a
    /// session switch. Uses the remembered mode. Preview and Editor fill the
    /// column beside Tools. Split restores the full host so Preview meets the pane.
    pub(crate) fn apply_markdown_tools_preview(&self) {
        if !self.md_mode.is_visible()
            || self.tools_wide.get()
            || !md_open_covers_as_preview(self.tools_overlay.get())
        {
            return;
        }
        let mode = self.md_view_for_markdown();
        if mode == MdViewMode::Split {
            self.md_view.set(MdViewMode::Split);
            self.covering_split.set(true);
            self.covering_editor_front.set(false);
            self.set_covering_split_view(MdViewMode::Preview);
            self.md_split_layout.set_stack_full(false);
            self.pin_split_tuck();
            // Tools is already open, so the column may still be inset from the
            // empty page. Restore the full host so Preview meets the pane.
            self.sync_tools_column();
            self.sync_tools_header_chrome();
            self.sync_path_cap();
            return;
        }
        self.set_md_view(mode);
        self.sync_tools_column();
    }

    /// After Tools opens or a session switch, paint the remembered markdown mode.
    pub(crate) fn reapply_markdown_view(&self) {
        if !self.md_mode.is_visible() {
            return;
        }
        let mode = self.md_view_for_markdown();
        if self.tools_overlay.get() && !self.tools_wide.get() {
            self.apply_markdown_tools_preview();
            return;
        }
        if self.covering_split.get() {
            self.covering_split.set(false);
            self.covering_editor_front.set(false);
        }
        self.set_md_view(mode);
    }

    /// Tools is already open: keep the editor tucked at the overlay's progress.
    /// A file open must not leave both panes side by side under the pane.
    fn pin_split_tuck(&self) {
        if !self.tools_overlay.get() || self.tools_wide.get() {
            return;
        }
        let progress = self.index_tools_progress.get();
        if progress + pane::TOOLS_SLIDE_REST_EPS < pane::TOOLS_SLIDE_HALF {
            return;
        }
        self.md_split_layout.set_progress(progress);
    }

    #[must_use]
    pub(crate) fn find_bar_revealed(&self) -> bool {
        self.search_bar.is_search_mode()
    }

    pub(crate) fn hide_find(&self) {
        let restore = self.find_entry.has_focus() || self.replace_entry.has_focus();
        self.search_bar.set_search_mode(false);
        self.replace_row.set_visible(false);
        self.search_ctx.borrow().set_highlight(false);
        if restore {
            self.view.grab_focus();
        }
    }

    pub(crate) fn open_find(&self) {
        self.ensure_editor_for_find();
        if !self.file_page_showing() {
            return;
        }
        let buf = self.live();
        if let Some((start, end)) = buf.selection_bounds() {
            let selected = buf.text(&start, &end, false);
            if !selected.is_empty() && !selected.contains('\n') {
                self.find_entry.set_text(selected.as_str());
            }
        }
        self.search_bar.set_search_mode(true);
        self.search_ctx.borrow().set_highlight(true);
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
        self.search_ctx.borrow().set_highlight(true);
        find_in_live(&self.search_ctx, &self.buf, &self.view, FindDir::Next);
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
        self.search_ctx.borrow().set_highlight(true);
        find_in_live(&self.search_ctx, &self.buf, &self.view, FindDir::Prev);
    }

    /// Install a buffer this path already has. The stored text and undo stack stay as they are.
    fn reuse_file_buffer(&self, rel: &Path) -> bool {
        let found = self
            .undo_files
            .borrow()
            .get(rel)
            .map(|entry| (entry.buf.clone(), entry.original.clone()));
        let Some((buf, original)) = found else {
            return false;
        };
        self.view.set_buffer(Some(&buf));
        self.buf.install(&buf);
        self.rebuild_search_context(&buf);
        self.original.replace(Some(original));
        true
    }

    /// First open this session. The irreversible load is the undo floor.
    /// A stored history is replayed only when `text` is still that file's
    /// saved baseline. `reuse_file_buffer` does not read the store again.
    fn load_file_buffer(
        &self,
        rel: &Path,
        text: &str,
        language: Option<&sourceview5::Language>,
        workdir: Option<&Path>,
    ) {
        let buf = sourceview5::Buffer::builder().enable_undo(true).build();
        let loaded = text.to_string();
        let plan = workdir.and_then(|root| self.take_undo_restore(root, rel, &loaded));
        let base = plan
            .as_ref()
            .map(|plan| plan.floor.clone())
            .unwrap_or_else(|| loaded.clone());
        // Before style or the view touches the buffer.
        buf.begin_irreversible_action();
        buf.set_text(&base);
        buf.end_irreversible_action();
        if let Some(plan) = &plan {
            replay_undo_plan(&buf, plan);
        }
        if !editor_highlights(text.len()) {
            buf.set_highlight_syntax(false);
        }
        theme::bind_sourceview_scheme(&buf);
        buf.set_language(language);
        self.undo_files.borrow_mut().insert(
            rel.to_path_buf(),
            FileUndo {
                buf: buf.clone(),
                floor: String::new(),
                original: String::new(),
                mtime: None,
                captured: String::new(),
                undo: Vec::new(),
                redo: Vec::new(),
            },
        );
        if let Some(plan) = plan {
            if let Some(entry) = self.undo_files.borrow_mut().get_mut(rel) {
                entry.floor.clone_from(&plan.floor);
                entry.original.clone_from(&plan.original);
                entry.captured.clone_from(&loaded);
                entry.undo.clone_from(&plan.undo);
                entry.redo.clone_from(&plan.redo);
            }
            self.original.replace(Some(plan.original));
        } else if let Some(entry) = self.undo_files.borrow_mut().get_mut(rel) {
            entry.floor.clone_from(&loaded);
            entry.original.clone_from(&loaded);
            entry.captured.clone_from(&loaded);
            entry.undo.clear();
            entry.redo.clear();
            self.original.replace(Some(loaded));
        }
        self.view.set_buffer(Some(&buf));
        self.buf.install(&buf);
        self.rebuild_search_context(&buf);
        // After the text is in. A watch during set_text would rebuild preview
        // and record the replay as new edits.
        self.watch_file_buffer(rel, &buf);
    }

    /// Replace an initial first-chunk slice with the full file bytes read off the UI thread.
    /// Keeps cursor/scroll place and replays any persisted undo stack against the full disk baseline.
    pub(crate) fn complete_background_file_load(
        &self,
        rel: &Path,
        full_text: &str,
        workdir: Option<&Path>,
    ) {
        if self.current_rel().as_deref() != Some(rel) || self.is_dirty() {
            return;
        }
        let Some(buf) = self
            .undo_files
            .borrow()
            .get(rel)
            .map(|entry| entry.buf.clone())
        else {
            return;
        };
        let loaded = full_text.to_string();
        let plan = workdir.and_then(|root| self.take_undo_restore(root, rel, &loaded));
        let base = plan
            .as_ref()
            .map(|plan| plan.floor.clone())
            .unwrap_or_else(|| loaded.clone());
        let cursor_offset = buf.iter_at_mark(&buf.get_insert()).offset();
        let scroll_val = self.file_scroll.vadjustment().value();
        self.disk_reload.set(true);
        self.history_applying.set(true);
        buf.begin_irreversible_action();
        buf.set_text(&base);
        buf.end_irreversible_action();
        if let Some(plan) = &plan {
            replay_undo_plan(&buf, plan);
        }
        if !editor_highlights(full_text.len()) {
            buf.set_highlight_syntax(false);
        }
        let clamped_offset = cursor_offset.clamp(0, buf.char_count());
        let iter = buf.iter_at_offset(clamped_offset);
        buf.place_cursor(&iter);
        self.history_applying.set(false);
        self.disk_reload.set(false);
        if let Some(plan) = plan {
            if let Some(entry) = self.undo_files.borrow_mut().get_mut(rel) {
                entry.floor.clone_from(&plan.floor);
                entry.original.clone_from(&plan.original);
                entry.captured.clone_from(&loaded);
                entry.undo.clone_from(&plan.undo);
                entry.redo.clone_from(&plan.redo);
            }
            self.original.replace(Some(plan.original));
        } else if let Some(entry) = self.undo_files.borrow_mut().get_mut(rel) {
            entry.floor.clone_from(&loaded);
            entry.original.clone_from(&loaded);
            entry.captured.clone_from(&loaded);
            entry.undo.clear();
            entry.redo.clear();
            self.original.replace(Some(loaded));
        }
        self.file_scroll.vadjustment().set_value(scroll_val);
        self.sync_dirty_while_typing();
        self.sync_undo_redo();
        if self.preview_visible() {
            self.rebuild_markdown_preview();
        }
    }

    /// `None` when there is no entry, or the file bytes are not the saved baseline.
    /// An outside edit drops that path from `undo.json` and leaves the other paths.
    fn take_undo_restore(
        &self,
        workdir: &Path,
        rel: &Path,
        disk: &str,
    ) -> Option<super::undo::UndoReplay> {
        let key = rel.to_str()?;
        if !super::undo::undo_rel_ok(key) {
            return None;
        }
        let mut files = super::undo::load_undo(workdir);
        let record = files.get(key)?.clone();
        match super::undo::plan_undo_restore(disk, &record) {
            Some(plan) => Some(plan),
            None => {
                files.remove(key);
                let _ = super::undo::store_undo(workdir, &files);
                None
            }
        }
    }

    fn watch_file_buffer(&self, rel: &Path, buf: &sourceview5::Buffer) {
        let pane = self.clone();
        let watched = rel.to_path_buf();
        buf.connect_changed(move |buf| {
            if pane.disk_reload.get() {
                return;
            }
            let next = buf
                .text(&buf.start_iter(), &buf.end_iter(), true)
                .to_string();
            pane.note_history(&watched, &next);
            pane.last_edit.set(Some(Instant::now()));
            pane.sync_dirty_while_typing();
            pane.push_scroll_sync();
            pane.schedule_markdown_preview_rebuild();
            pane.arm_autosave();
        });
        // `end-user-action` still reports both flags clear. The notify after
        // it restores the stack. A both-clear notify waits for idle.
        let pane = self.clone();
        buf.connect_can_undo_notify(move |_| {
            pane.on_undo_flag_notify();
        });
        let pane = self.clone();
        buf.connect_can_redo_notify(move |_| {
            pane.on_undo_flag_notify();
        });
    }

    fn rebuild_search_context(&self, buf: &sourceview5::Buffer) {
        let ctx = sourceview5::SearchContext::new(buf, Some(&self.search_settings));
        ctx.set_highlight(self.search_bar.is_search_mode());
        *self.search_ctx.borrow_mut() = ctx;
    }
}

impl PreviewSlot for EditorPane {
    fn mount_media(&self, kind: PreviewKind, bytes: &[u8]) -> bool {
        self.media.show(kind, bytes)
    }

    fn refresh_media(&self, kind: PreviewKind, bytes: &[u8]) -> bool {
        if self.media.same_bytes(bytes) {
            return true;
        }
        self.replace_media_if_changed(kind, bytes)
    }

    fn resize_media(&self, _kind: PreviewKind) {
        self.media.root.queue_allocate();
    }

    fn teardown_media(&self, _kind: PreviewKind) {
        self.media.clear();
    }

    fn show_over_limit(&self, kind: RegisteredKind) -> bool {
        if kind != RegisteredKind::Raster {
            return false;
        }
        self.media.present_raster_limit();
        true
    }

    fn mount_markdown(&self, bytes: &[u8]) -> bool {
        if !registry::len_allowed(crate::workdir::EDITOR_TEXT_MAX, bytes.len()) {
            return false;
        }
        self.paint_markdown_preview();
        true
    }

    fn refresh_markdown(&self, bytes: &[u8]) -> bool {
        self.mount_markdown(bytes)
    }

    fn resize_markdown(&self) {
        self.md_nav.md_scroll.queue_allocate();
    }

    fn teardown_markdown(&self) {
        self.clear_markdown_widgets();
    }

    fn mount_text(&self, bytes: &[u8]) -> bool {
        crate::preview::previewers::text::is_text_bytes(bytes)
    }

    fn refresh_text(&self, bytes: &[u8]) -> bool {
        self.mount_text(bytes)
    }

    fn resize_text(&self) {
        self.file_scroll.queue_allocate();
    }

    fn teardown_text(&self) {}

    fn mount_binary(&self, _bytes: &[u8]) -> bool {
        self.pages.set_visible_child_name("binary");
        true
    }

    fn refresh_binary(&self, bytes: &[u8]) -> bool {
        self.mount_binary(bytes)
    }

    fn resize_binary(&self) {
        self.binary.queue_allocate();
    }

    fn teardown_binary(&self) {}

    fn widget_for(&self, kind: RegisteredKind) -> Option<gtk::Widget> {
        match kind {
            RegisteredKind::Markdown => Some(self.md_box.clone().upcast()),
            RegisteredKind::Text => Some(self.view.clone().upcast()),
            RegisteredKind::Binary => Some(self.binary.clone().upcast()),
            RegisteredKind::Raster | RegisteredKind::Svg | RegisteredKind::Pdf => {
                Some(self.media.root.clone().upcast())
            }
        }
    }
}

fn replay_undo_plan(buf: &sourceview5::Buffer, plan: &super::undo::UndoReplay) {
    for step in &plan.forward {
        buf.begin_user_action();
        let mut start = buf.start_iter();
        let mut end = buf.end_iter();
        buf.delete(&mut start, &mut end);
        let mut start = buf.start_iter();
        buf.insert(&mut start, step);
        buf.end_user_action();
    }
    for _ in 0..plan.rewind {
        if buf.can_undo() {
            buf.undo();
        }
    }
}

pub(crate) fn clear_box(box_: &gtk::Box) {
    while let Some(child) = box_.first_child() {
        box_.remove(&child);
    }
}

pub(crate) fn editor_place_insert_start(buf: &sourceview5::Buffer) {
    let start = buf.start_iter();
    buf.place_cursor(&start);
}

fn editor_scroll_to_top(scroll: &gtk::ScrolledWindow) {
    scroll.hadjustment().set_value(0.0);
    scroll.vadjustment().set_value(0.0);
}

fn scrolled_place(scroll: &gtk::ScrolledWindow) -> u32 {
    let adj = scroll.vadjustment();
    crate::workdir::scroll_place(adj.value(), adj.upper(), adj.page_size())
}

fn apply_scrolled_place(scroll: &gtk::ScrolledWindow, place: u32) {
    let adj = scroll.vadjustment();
    adj.set_value(crate::workdir::scroll_value(
        place,
        adj.upper(),
        adj.page_size(),
    ));
}

const SCROLL_PLACE_TRIES: u8 = 8;

/// Keep a newly opened source view on line 1.
/// `set_value(0)` for a few frames loses to a touchpad fling, which writes the
/// previous file's offset again. On a short file that offset is the last line.
/// Turning kinetic scrolling off cancels that fling. A value that is already 0
/// does not emit, so the text view can keep the old y offset; nudging the
/// upper bound forces the emit that parks the screen on the first line.
fn schedule_open_top(
    view: sourceview5::View,
    scroll: gtk::ScrolledWindow,
    gen: u32,
    open_top_gen: Rc<Cell<u32>>,
) {
    cancel_scroll_coast(&scroll);
    let buffer = view.buffer();
    let start = buffer.start_iter();
    let mark = buffer.create_mark(None, &start, true);
    view.scroll_to_mark(&mark, 0.0, true, 0.0, 0.0);
    force_editor_top(&scroll);
    let frames = Rc::new(Cell::new(0u8));
    let at_top = Rc::new(Cell::new(0u8));
    scroll.add_tick_callback(move |widget, _| {
        if open_top_gen.get() != gen {
            buffer.delete_mark(&mark);
            return glib::ControlFlow::Break;
        }
        let Some(scroll) = widget.clone().downcast::<gtk::ScrolledWindow>().ok() else {
            buffer.delete_mark(&mark);
            return glib::ControlFlow::Break;
        };
        let n = frames.get().saturating_add(1);
        frames.set(n);
        let top = source_view_at_top(&view, &scroll);
        let stable = if top {
            at_top.get().saturating_add(1)
        } else {
            0
        };
        at_top.set(stable);
        if !top {
            force_editor_top(&scroll);
        }
        if open_top_done(n, stable) {
            open_top_gen.set(0);
            buffer.delete_mark(&mark);
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}

fn cancel_scroll_coast(scroll: &gtk::ScrolledWindow) {
    let kinetic = scroll.is_kinetic_scrolling();
    if kinetic {
        scroll.set_kinetic_scrolling(false);
        scroll.set_kinetic_scrolling(true);
    } else {
        scroll.set_kinetic_scrolling(true);
        scroll.set_kinetic_scrolling(false);
    }
}

fn source_view_at_top(view: &sourceview5::View, scroll: &gtk::ScrolledWindow) -> bool {
    if scroll.vadjustment().value() > 0.5 {
        return false;
    }
    let rect = view.visible_rect();
    let (iter, _) = view.line_at_y(rect.y());
    iter.line() == 0 && rect.y() <= 1
}

fn force_editor_top(scroll: &gtk::ScrolledWindow) {
    let adj = scroll.vadjustment();
    let upper = adj.upper();
    let room = upper - adj.page_size();
    if room < 1.0 {
        adj.set_upper(upper + 64.0);
    }
    if adj.value() <= 0.5 {
        adj.set_value(1.0);
    }
    adj.set_value(0.0);
    if room < 1.0 {
        adj.set_upper(upper);
    }
}

/// Put the source scroll back after a buffer swap.
/// Replacing the text clamps the adjustment to the top. One later write
/// restores the place once the new height exists. The widget is weak so
/// a closed editor does not stay alive for the retries.
fn restore_editor_scroll(scroll: glib::WeakRef<gtk::ScrolledWindow>, value: f64, tries: u8) {
    glib::idle_add_local_once(move || {
        let Some(scroll) = scroll.upgrade() else {
            return;
        };
        let adj = scroll.vadjustment();
        let max = (adj.upper() - adj.page_size()).max(0.0);
        if max < 1.0 && tries > 0 {
            restore_editor_scroll(scroll.downgrade(), value, tries - 1);
            return;
        }
        adj.set_value(value.min(max));
    });
}

fn schedule_scrolled_place(scroll: gtk::ScrolledWindow, place: u32) {
    schedule_scrolled_place_try(scroll, place, SCROLL_PLACE_TRIES);
}

fn schedule_scrolled_place_try(scroll: gtk::ScrolledWindow, place: u32, tries: u8) {
    glib::idle_add_local_once(move || {
        let adj = scroll.vadjustment();
        let ready = adj.upper() > adj.page_size();
        if ready || tries == 0 {
            apply_scrolled_place(&scroll, place);
            return;
        }
        schedule_scrolled_place_try(scroll, place, tries.saturating_sub(1));
    });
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

fn find_icon_button(icon: &str, tooltip: &str) -> gtk::Button {
    gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(tooltip)
        .css_classes(["flat", "repo-find"])
        .valign(gtk::Align::Center)
        .build()
}

fn header_icon_button(icon: &str, tooltip: &str, label: &str) -> gtk::Button {
    let image = gtk::Image::from_icon_name(icon);
    image.set_pixel_size(16);
    let btn = gtk::Button::builder()
        .child(&image)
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

/// Content width. With the theme padding the bubble measures 160.
const PDF_SETTINGS_POPOVER_PX: i32 = 146;

fn header_pdf_settings_button() -> gtk::MenuButton {
    let image = gtk::Image::from_icon_name("applications-system-symbolic");
    image.set_pixel_size(16);
    let btn = gtk::MenuButton::builder()
        .child(&image)
        .has_frame(false)
        .css_classes(["flat", "file-pdf-settings"])
        .valign(gtk::Align::Center)
        .visible(false)
        .build();
    btn.update_property(&[gtk::accessible::Property::Label("PDF settings")]);
    btn
}

fn header_versions_button() -> gtk::ToggleButton {
    let image = gtk::Image::from_icon_name("document-open-recent-symbolic");
    image.set_pixel_size(16);
    let btn = gtk::ToggleButton::builder()
        .child(&image)
        .has_frame(false)
        .tooltip_text(chrome::tooltip_with_shortcut(
            "Versions",
            "<Control><Shift>v",
        ))
        .css_classes(["flat", "circular", "file-versions"])
        .valign(gtk::Align::Center)
        .sensitive(false)
        .visible(false)
        .build();
    btn.update_property(&[gtk::accessible::Property::Label("Versions".into())]);
    btn
}

fn header_index_toggle(tooltip: &str) -> gtk::ToggleButton {
    let image = gtk::Image::from_icon_name("view-list-symbolic");
    image.set_pixel_size(16);
    let btn = gtk::ToggleButton::builder()
        .child(&image)
        .has_frame(false)
        .tooltip_text(tooltip)
        .css_classes(["flat", "circular", "md-index-toggle"])
        .valign(gtk::Align::Center)
        .visible(false)
        .build();
    btn.update_property(&[gtk::accessible::Property::Label("Index".into())]);
    btn
}

fn header_mode_toggle(icon: &str, tooltip: &str, label: &str) -> gtk::ToggleButton {
    let image = gtk::Image::from_icon_name(icon);
    image.set_pixel_size(16);
    let btn = gtk::ToggleButton::builder()
        .child(&image)
        .has_frame(false)
        .tooltip_text(tooltip)
        .css_classes(["flat", "circular"])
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

fn same_buffer(a: &sourceview5::Buffer, b: &sourceview5::Buffer) -> bool {
    a == b
}

fn find_in_live(
    ctx: &Rc<RefCell<sourceview5::SearchContext>>,
    buf: &LiveBuffer,
    view: &sourceview5::View,
    dir: FindDir,
) {
    let ctx = ctx.borrow().clone();
    let buf = buf.current();
    find_match(&ctx, view, &buf, dir);
}

fn replace_in_live(
    ctx: &Rc<RefCell<sourceview5::SearchContext>>,
    buf: &LiveBuffer,
    view: &sourceview5::View,
    replacement: &str,
) {
    let ctx = ctx.borrow().clone();
    let buf = buf.current();
    replace_current_or_next(&ctx, view, &buf, replacement);
}

fn replace_all_live(ctx: &Rc<RefCell<sourceview5::SearchContext>>, replacement: &str) {
    let ctx = ctx.borrow().clone();
    replace_all_in_buffer(&ctx, replacement);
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

/// Content offset of one Worklist row, from the heights of the rows above it.
fn edited_row_span(rows: &gtk::Box, index: usize) -> Option<(f64, f64)> {
    let mut top = 0.0;
    let mut at = 0usize;
    let mut child = rows.first_child();
    while let Some(widget) = child {
        let height = f64::from(widget.height());
        if at == index {
            if height <= 0.0 {
                return None;
            }
            return Some((top, height));
        }
        if height > 0.0 {
            top += height;
        }
        at += 1;
        child = widget.next_sibling();
    }
    None
}

fn edited_row_label_widget(row_widget: &gtk::Widget) -> Option<gtk::Label> {
    let path_btn = row_widget.first_child()?.downcast::<gtk::Button>().ok()?;
    let line = path_btn.child()?.downcast::<gtk::Box>().ok()?;
    line.first_child()?.downcast::<gtk::Label>().ok()
}

fn edited_row_copy_widgets(row_widget: &gtk::Widget) -> Option<(gtk::Button, gtk::Stack)> {
    let path_btn = row_widget.first_child()?;
    let copy_btn = path_btn.next_sibling()?.downcast::<gtk::Button>().ok()?;
    let copy_stack = copy_btn.child()?.downcast::<gtk::Stack>().ok()?;
    Some((copy_btn, copy_stack))
}

fn flash_copy_button(copy_btn: &gtk::Button, copy_stack: &gtk::Stack) {
    copy_stack.set_visible_child_name("copied");
    copy_btn.add_css_class("copied");
    copy_btn.set_tooltip_text(Some("Copied"));
    copy_btn.update_property(&[gtk::accessible::Property::Label("Copied")]);
    let btn = copy_btn.clone();
    let stack = copy_stack.clone();
    glib::timeout_add_local_once(Duration::from_millis(1600), move || {
        stack.set_visible_child_name("copy");
        btn.remove_css_class("copied");
        btn.set_tooltip_text(Some(&chrome::tooltip_with_shortcut(
            "Copy path",
            "<Control>c",
        )));
        btn.update_property(&[gtk::accessible::Property::Label("Copy path")]);
    });
}

fn edited_row_tooltip(root: Option<&Path>, row: &EditedFileMenuRow) -> String {
    if let Some(repo) = root {
        let home = std::env::var_os("HOME");
        if let Ok(tip) = super::workdir::file_path_tooltip(
            repo,
            Path::new(&row.rel),
            home.as_deref().map(Path::new),
        ) {
            if !tip.is_empty() {
                return tip;
            }
        }
    }
    row.label.clone()
}

fn condense_label_for_px(label: &gtk::Label, display_path: &str, max_px: i32) -> String {
    if max_px <= 0 {
        return display_path.to_string();
    }
    let max_chars = label_chars_for_px(label, max_px) as usize;
    let candidates = worklist_path_candidates(display_path);
    for candidate in &candidates {
        let layout = label.create_pango_layout(Some(candidate));
        let (w, _) = layout.pixel_size();
        if w <= max_px && candidate.chars().count() <= max_chars {
            return candidate.clone();
        }
    }
    condense_worklist_path(display_path, max_chars)
}

fn fill_edited_rows_into(pane: &EditorPane, rows_box: &gtk::Box, rows: &[EditedFileMenuRow]) {
    clear_box(rows_box);
    let root = pane.edited_root.borrow().clone();
    for (index, row) in rows.iter().enumerate() {
        let tip = edited_row_tooltip(root.as_deref(), row);
        let label = gtk::Label::builder()
            .label(&row.label)
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .tooltip_text(&tip)
            .build();
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        line.append(&label);
        if row.current {
            let mark = gtk::Image::from_icon_name("object-select-symbolic");
            mark.set_pixel_size(16);
            line.append(&mark);
        }
        let path_btn = gtk::Button::builder()
            .child(&line)
            .has_frame(false)
            .hexpand(true)
            .tooltip_text(&tip)
            .css_classes(["flat", "file-edited-path"])
            .build();
        let rel = row.rel.clone();
        let pick_pane = pane.clone();
        path_btn.connect_clicked(move |_| pick_pane.queue_edited_pick(rel.clone()));
        let row_copy_icon = gtk::Image::from_icon_name("edit-copy-symbolic");
        row_copy_icon.set_pixel_size(16);
        let row_copy_done = gtk::Label::builder()
            .label("Copied")
            .css_classes(["file-edited-copied-label"])
            .build();
        let row_copy_stack = gtk::Stack::builder()
            .hhomogeneous(false)
            .transition_type(gtk::StackTransitionType::Crossfade)
            .transition_duration(200)
            .build();
        row_copy_stack.add_named(&row_copy_icon, Some("copy"));
        row_copy_stack.add_named(&row_copy_done, Some("copied"));
        row_copy_stack.set_visible_child_name("copy");
        let copy_btn = gtk::Button::builder()
            .child(&row_copy_stack)
            .has_frame(false)
            .valign(gtk::Align::Center)
            .tooltip_text(chrome::tooltip_with_shortcut("Copy path", "<Control>c"))
            .css_classes(["flat", "file-edited-copy-path", "file-edited-row-copy"])
            .build();
        copy_btn.update_property(&[gtk::accessible::Property::Label("Copy path")]);
        let copy_rel = row.rel.clone();
        let copy_btn_ref = copy_btn.clone();
        let copy_stack_ref = row_copy_stack.clone();
        copy_btn.connect_clicked(move |_| {
            EditorPane::copy_row_path(&copy_rel, &copy_btn_ref, &copy_stack_ref);
        });
        let pin_btn = gtk::Button::from_icon_name("view-pin-symbolic");
        pin_btn.set_has_frame(false);
        pin_btn.set_valign(gtk::Align::Center);
        pin_btn.set_tooltip_text(Some(if row.pinned { "Unpin" } else { "Pin" }));
        pin_btn.add_css_class("flat");
        pin_btn.add_css_class("file-edited-pin");
        if let Some(image) = pin_btn.child().and_downcast::<gtk::Image>() {
            image.set_pixel_size(16);
        }
        if row.pinned {
            pin_btn.add_css_class("pinned");
        }
        let pin_rel = row.rel.clone();
        let pin_pane = pane.clone();
        pin_btn.connect_clicked(move |_| pin_pane.toggle_pin_rel(&pin_rel));
        let item = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        item.add_css_class("file-edited-row");
        item.append(&path_btn);
        item.append(&copy_btn);
        item.append(&pin_btn);
        let hover = gtk::EventControllerMotion::new();
        let hover_pane = pane.clone();
        hover.connect_enter(move |_, _, _| {
            hover_pane.edited_hover.set(Some(index));
            hover_pane.sync_copy_path();
        });
        let leave_pane = pane.clone();
        hover.connect_leave(move |_| {
            if leave_pane.edited_hover.get() == Some(index) {
                leave_pane.edited_hover.set(None);
                leave_pane.sync_copy_path();
            }
        });
        item.add_controller(hover);
        let menu_click = gtk::GestureClick::new();
        menu_click.set_button(3);
        menu_click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let menu_rel = row.rel.clone();
        let menu_pane = pane.clone();
        menu_click.connect_pressed(move |gesture, _, _, _| {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            if let Some(widget) = gesture.widget() {
                menu_pane.popup_pin_menu(&menu_rel, &widget);
            }
        });
        item.add_controller(menu_click);
        rows_box.append(&item);
    }
}

fn lerp_px(from: i32, to: i32, t: f64) -> i32 {
    (f64::from(from) + f64::from(to - from) * t)
        .round()
        .max(1.0) as i32
}

fn label_chars_for_px(label: &gtk::Label, max_px: i32) -> i32 {
    if max_px <= 0 {
        return 1;
    }
    let ctx = label.pango_context();
    let metrics = ctx.metrics(ctx.font_description().as_ref(), None);
    let char_pango = metrics
        .approximate_char_width()
        .max(metrics.approximate_digit_width())
        .max(1);
    let char_px = ((char_pango + gtk::pango::SCALE - 1) / gtk::pango::SCALE).max(1);
    (max_px / char_px).max(1)
}

/// Path text only. Dirty and auto-save must not append a dot or change the label.
fn header_path_label(display_path: &str, dirty: bool) -> String {
    let _ = dirty;
    display_path.to_string()
}

fn paint_header(header: &gtk::Label, menu_label: &gtk::Label, display_path: &str) {
    let text = header_path_label(display_path, false);
    let shown = edited_menu_button_label(&text);
    header.set_label(shown);
    menu_label.set_label(shown);
}

fn bind_display(
    view: &sourceview5::View,
    settings: Option<&gio::Settings>,
    wrap_text: Rc<Cell<bool>>,
    slide_wrap_frozen: Rc<Cell<bool>>,
) {
    let show_numbers = settings::show_line_numbers(settings);
    let wrap = settings::wrap_text(settings);
    wrap_text.set(wrap);
    // Same gutter as Versions. The built-in line renderer is a different
    // width, so the source reflowed when Versions opened.
    let numbers = crate::line_gutter::install(view);
    view.set_show_line_numbers(false);
    numbers.set_visible(show_numbers);
    apply_wrap(view, wrap);
    let Some(settings) = settings.cloned() else {
        return;
    };
    if settings::key_ready(&settings, KEY_SHOW_LINE_NUMBERS) {
        settings.connect_changed(
            Some(KEY_SHOW_LINE_NUMBERS),
            clone!(
                #[strong]
                numbers,
                move |settings, _| {
                    numbers.set_visible(settings::show_line_numbers(Some(settings)));
                }
            ),
        );
    }
    if settings::key_ready(&settings, KEY_WRAP_TEXT) {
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
                    let wrap = settings::wrap_text(Some(settings));
                    wrap_text.set(wrap);
                    if !slide_wrap_frozen.get() {
                        apply_wrap(&view, wrap);
                    }
                }
            ),
        );
    }
}

/// 46rem at the document 11pt size (506pt). At the usual 96 DPI text scale
/// that is 675px (`506 × 96/72`). A larger text scale draws it wider
/// (about 775px near 110 DPI). AdwClamp centers Preview once the pane is
/// wider than this. A narrower pane still gives the child the full width.
pub(crate) const MD_PREVIEW_CLAMP_PT: i32 = 46 * 11;

fn apply_wrap(view: &sourceview5::View, wrap: bool) {
    if wrap {
        view.set_wrap_mode(gtk::WrapMode::WordChar);
        view.set_pixels_inside_wrap(8);
    } else {
        view.set_wrap_mode(gtk::WrapMode::None);
        view.set_pixels_inside_wrap(0);
    }
}

#[allow(clippy::type_complexity)]
fn build_compare_page(
    settings: Option<&gio::Settings>,
    wrap_text: Rc<Cell<bool>>,
    slide_wrap_frozen: Rc<Cell<bool>>,
) -> (
    MdSplitLayout,
    gtk::Box,
    sourceview5::Buffer,
    sourceview5::Buffer,
    sourceview5::View,
    sourceview5::View,
    gtk::ScrolledWindow,
    gtk::ScrolledWindow,
    gtk::Label,
    gtk::Label,
) {
    let build_side = |is_right: bool| {
        let buf = sourceview5::Buffer::builder().enable_undo(false).build();
        theme::bind_sourceview_scheme(&buf);
        let view = sourceview5::View::builder()
            .buffer(&buf)
            .editable(false)
            .cursor_visible(false)
            .monospace(true)
            .show_line_numbers(false)
            .highlight_current_line(false)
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
        bind_display(
            &view,
            settings,
            wrap_text.clone(),
            slide_wrap_frozen.clone(),
        );
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .overlay_scrolling(true)
            .hexpand(true)
            .vexpand(true)
            .child(&view)
            .build();
        editor_disable_scroll_to_focus(&scroll);
        let title = gtk::Label::builder()
            .label("")
            .xalign(0.0)
            .halign(gtk::Align::Start)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .margin_start(12)
            .margin_end(12)
            .margin_top(6)
            .margin_bottom(6)
            .css_classes(["heading", "caption"])
            .build();
        let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
        col.set_hexpand(true);
        col.set_vexpand(true);
        if is_right {
            col.add_css_class("md-split-editor");
            col.add_css_class("pane-rule-start");
        } else {
            col.add_css_class("md-split-preview");
        }
        col.append(&title);
        col.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        col.append(&scroll);
        (buf, view, scroll, title, col)
    };
    let (left_buf, left_view, left_scroll, left_title, left_col) = build_side(false);
    let (right_buf, right_view, right_scroll, right_title, right_col) = build_side(true);
    let layout = MdSplitLayout::new();
    let split = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    split.set_overflow(gtk::Overflow::Hidden);
    split.set_hexpand(true);
    split.set_vexpand(true);
    split.set_layout_manager(Some(layout.clone()));
    // Right column first so left column paints on top while right slides out from underneath.
    split.append(&right_col);
    split.append(&left_col);
    (
        layout,
        split,
        left_buf,
        right_buf,
        left_view,
        right_view,
        left_scroll,
        right_scroll,
        left_title,
        right_title,
    )
}

#[cfg(test)]
#[path = "editor_tests.rs"]
mod tests;
