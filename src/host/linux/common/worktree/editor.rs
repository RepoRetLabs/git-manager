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
    LayoutManagerExt, NativeExt, ObjectExt, PopoverExt, TextBufferExt, TextViewExt, WidgetExt,
};
use sourceview5::prelude::*;

use super::gitignore_sync::{GitignoreSync, TrackingSyncEvent};
use crate::chrome;
use crate::markdown::paths;
use crate::pane;
use crate::preview::markdown;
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

pub use crate::worktree::policy::*;
#[path = "stream_load.rs"]
mod stream_load;
use crate::host::linux::common::markdown::helper as md_helper;
use crate::host::linux::common::markdown::index as md_index;
use crate::host::linux::common::markdown::preview as md_preview;
pub(crate) use crate::host::linux::common::markdown::preview::*;
use crate::host::linux::common::markdown::printer as md_print;
#[cfg(test)]
use crate::host::linux::common::markdown::split as md_split;
pub(crate) use crate::host::linux::common::markdown::split::*;
pub(crate) use crate::preview::media_view::MeasureEscape;
use crate::worktree::pins;
pub(crate) use pins::ensure_root_readme_pin;
#[cfg(test)]
pub(crate) use stream_load::{
    abort_tracked_panes_for_test, load_label_visible_seen_for_test,
    note_load_label_visible_for_test, reset_load_label_visible_seen_for_test,
    reset_reveal_remove_count_for_test, reveal_remove_count_for_test, set_reveal_wait_for_test,
    set_track_panes_for_test, ReplaceDrive,
};
pub(crate) use stream_load::{LoadPhase, LoadSink, SaveLoadGuard, StreamTicket};

use super::editor_scroll;
use super::preview_scroll;
use crate::host::linux::common::markdown::index::{IndexKind, MdIndex, INDEX_WIDTH};
use crate::worktree::scroll_gate::{ScrollCue, ScrollGate};
use crate::worktree::scroll_sync::{self, RestoreTarget, ScrollAnchor, ScrollDriver};

pub(crate) const FILE_CHROME_END_PAD: i32 = 8;
/// Same duration and easing as the Open Repository list (`PICKER_ANIM_MS`).
pub(crate) const FILE_EDITED_MENU_MS: u32 = 220;
pub(crate) const FILE_EDITED_MENU_MAX_H: i32 = 320;
/// Overlap so the list meets the path control, as the repository list meets its button.
pub(crate) const FILE_EDITED_JOIN: i32 = 1;
/// Matches `.file-undo-sizer` / `.file-redo-sizer` so the editor-half pair does not overlap.
pub(crate) const UNDO_SLOT: i32 = 38;
pub(crate) const FILE_CHROME_TOP_PAD: i32 = 2;
pub(crate) const FILE_CHROME_BOTTOM_PAD: i32 = 4;
const FILE_ACTIONS_PATH_PAD: i32 = 24;
/// One Editor `heading_points` pass per frame (md-v3 S3).
const SCROLL_FRAME: Duration = Duration::from_millis(16);

/// Live file buffers kept while the window stays focused. The open file stays.
const LIVE_UNDO_FILES: usize = 8;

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
    /// `Loading` until the streamed tail has been appended.
    load: LoadPhase,
    /// Newer opens sort later. Close drops the whole map.
    seen: u64,
    /// A change arrived while the file was still read-only. Defence only.
    user_edit_during_load: bool,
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

/// Saved vertical places for both files in a side-by-side view.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CompareScrollPlace {
    pub left_editor: u32,
    pub left_viewer: u32,
    pub right_editor: u32,
    pub right_viewer: u32,
}

/// Text from one compare Editor pane, ready for `write_file`.
#[derive(Clone, Debug)]
pub(crate) struct ComparePaneWrite {
    pub(crate) right: bool,
    pub(crate) rel: PathBuf,
    pub(crate) text: String,
    pub(crate) saved: String,
    pub(crate) mtime: Option<SystemTime>,
}

/// Worktree file surface. Save flushes immediately; typing auto-saves after the quiet period.
#[derive(Clone)]
pub(crate) struct EditorPane {
    pub(crate) stack: gtk::Box,
    pages: gtk::Stack,
    /// Search page. It takes the preview slot and returns to the page underneath.
    repo_search_host: gtk::Box,
    /// Preview page to show again when search closes.
    repo_search_return: Rc<RefCell<Option<String>>>,
    /// Told when search takes the preview and when it leaves.
    repo_search_page: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>>,
    /// Set when the sheet is built. Avoids walking the sheet to find Copy.
    repo_copy_button: Rc<RefCell<Option<gtk::Button>>>,
    /// File bar while `search` is the visible preview. The results half holds
    /// the title, count, Copy, and Close. The preview half holds Open.
    /// Both halves use the search split's fraction.
    repo_search_bar: gtk::Widget,
    /// List-side share of the search split and of this bar. `2/3`, `1/3`, or `1/2`.
    repo_search_share: Rc<Cell<f64>>,
    /// View-mode radios that were showing when the search bar took the header.
    search_held_md: Rc<Cell<bool>>,
    repo_search_count_slot: gtk::Box,
    repo_search_copy_slot: gtk::Box,
    repo_search_open_slot: gtk::Box,
    repo_search_close: gtk::Button,
    on_repo_search_close: Rc<RefCell<Option<Rc<dyn Fn()>>>>,
    empty: adw::StatusPage,
    /// 16px spinner on the summary description line. Not the status-page child.
    tally_spin: gtk::Spinner,
    tally_spin_gen: Rc<Cell<u64>>,
    binary: adw::StatusPage,
    /// Preview Extract on a zip. The Files window installs this.
    zip_extract: Rc<RefCell<Option<Rc<dyn Fn(PathBuf)>>>>,
    /// Bumps when another zip preview starts, so a late read does not paint.
    zip_report_gen: Rc<Cell<u64>>,
    /// Cancel or Extract. Sits at the bottom of the preview, outside the centered figures.
    zip_action: gtk::Box,
    media: MediaView,
    preview_host: registry::PreviewHost,
    pub(crate) header: gtk::Label,
    pub(crate) menu_label: gtk::Label,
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
    pub(crate) path_stack: gtk::Stack,
    pub(crate) path_slot: gtk::Box,
    /// Closed Worklist width. Stays in the header while the bar is overlaid.
    edited_bar_slot: gtk::Box,
    edited_arrow: gtk::Image,
    edited_candidates: Rc<RefCell<Vec<EditedCandidate>>>,
    edited_root: Rc<RefCell<Option<PathBuf>>>,
    buffer_lease: Rc<RefCell<Option<crate::git::WorktreeBufferLease>>>,
    /// Worktree for the preview Open button. Set when a file is painted.
    native_root: Rc<RefCell<Option<PathBuf>>>,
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
    split_menu_btn: gtk::Button,
    pin_menu_rel: Rc<RefCell<Option<String>>>,
    on_worklist_github: Rc<RefCell<Option<Rc<dyn Fn(&str)>>>>,
    on_worklist_split: Rc<RefCell<Option<Rc<dyn Fn(&str)>>>>,
    on_edited_file: Rc<RefCell<Option<Rc<dyn Fn(&Path)>>>>,
    on_duo_pick: Rc<RefCell<Option<Rc<dyn Fn(bool, &Path)>>>>,
    /// `right`, then `forward`. Mouse Back and Forward on one compare half.
    on_compare_nav: Rc<RefCell<Option<Rc<dyn Fn(bool, bool)>>>>,
    /// Enables Back, then Forward, on the document menu.
    on_nav_dirs: Rc<RefCell<Option<Rc<dyn Fn(bool, bool)>>>>,
    pub(crate) header_row: gtk::Overlay,
    duo_rule: gtk::Box,
    header_path: Rc<RefCell<String>>,
    /// Shared by every clone. Find/replace and undo read this, not a construction-time buffer.
    buf: LiveBuffer,
    /// Empty buffer for none/binary/media. File buffers stay in `undo_files`.
    scratch: sourceview5::Buffer,
    pub(crate) view: sourceview5::View,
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
    /// Paths whose undo and redo were emptied while unfocused.
    /// An empty stack for one of these stays in `undo.json` until the next edit.
    undo_idle_kept: Rc<RefCell<std::collections::HashSet<PathBuf>>>,
    /// Split: Undo and Redo are positioned at the editor half, not in the left flow.
    pub(crate) undo_anchor_half: Rc<Cell<bool>>,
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
    compare_left_file_nav: Rc<RefCell<FileNavHistory>>,
    compare_right_file_nav: Rc<RefCell<FileNavHistory>>,
    /// Back / Forward is opening a hop. Do not clear Forward for that open.
    nav_walk: Rc<Cell<bool>>,
    pub(crate) versions: gtk::ToggleButton,
    pub(crate) versions_commits: Rc<RefCell<Vec<crate::git::CommitInfo>>>,
    pub(crate) versions_index: Rc<Cell<usize>>,
    versions_syncing: Rc<Cell<bool>>,
    pub(crate) versions_sizer: gtk::Box,
    image_measure: gtk::ToggleButton,
    pdf_settings: gtk::MenuButton,
    pub(crate) pdf_settings_sizer: gtk::Box,
    pub(crate) gitignore: GitignoreSync,
    pub(crate) current_rel: Rc<RefCell<Option<PathBuf>>>,
    search_bar: gtk::SearchBar,
    find_entry: gtk::SearchEntry,
    replace_entry: gtk::Entry,
    replace_row: gtk::Box,
    search_settings: sourceview5::SearchSettings,
    /// Rebuilt when the live buffer changes. Closures borrow this; they do not keep the first context.
    search_ctx: Rc<RefCell<sourceview5::SearchContext>>,
    wrap_text: Rc<Cell<bool>>,
    slide_wrap_frozen: Rc<Cell<bool>>,
    wrap_motion: Rc<RefCell<WidthMotionSet>>,
    /// A non-rest Tools frame has run. The next rest stops the hold and wraps once.
    duo_wrap_seen: Rc<Cell<bool>>,
    resize_settle_gen: Rc<Cell<u64>>,
    resize_watch_armed: Rc<Cell<bool>>,
    /// False until the first surface size has settled. That size is not a resize.
    resize_watch_ready: Rc<Cell<bool>>,
    resize_surface_width: Rc<Cell<i32>>,
    view_wrap_hold: slide::WrapWidthHold,
    pub(crate) view_wrap_host: gtk::Box,
    /// Direct child of the markdown split. The preview scroll lives inside this hold.
    md_preview_host: gtk::Box,
    compare_left_wrap_hold: slide::WrapWidthHold,
    compare_right_wrap_hold: slide::WrapWidthHold,
    /// True while a window resize is still changing size. The settle timer clears it.
    resize_drag: Rc<Cell<bool>>,
    md_box: gtk::Box,
    pub(crate) md_mode: gtk::Box,
    pub(crate) md_mode_sizer: gtk::Box,
    file_actions: gtk::Box,
    file_actions_sizer: gtk::Box,
    pub(crate) index_btn: gtk::ToggleButton,
    index_sizer: gtk::Box,
    md_split_layout: MdSplitLayout,
    md_split: gtk::Box,
    chrome_slide: PreviewSlideLayout,
    pub(crate) covering_split: Rc<Cell<bool>>,
    pub(crate) covering_editor_front: Rc<Cell<bool>>,
    file_scroll: gtk::ScrolledWindow,
    viewer_btn: gtk::ToggleButton,
    pub(crate) split_btn: gtk::ToggleButton,
    editor_btn: gtk::ToggleButton,
    pub(crate) md_view: Rc<Cell<MdViewMode>>,
    /// One view mode for every markdown file. Split until the user picks another.
    md_view_session: Rc<Cell<MdViewMode>>,
    pub(crate) tools_overlay: Rc<Cell<bool>>,
    tools_wide: Rc<Cell<bool>>,
    md_view_syncing: Rc<Cell<bool>>,
    pub(crate) md_workdir: Rc<RefCell<Option<PathBuf>>>,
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
    /// First editor line requested by Repository search. Zero keeps the open-top pin.
    open_line: Rc<Cell<i32>>,
    /// File line kept at the top after word wrap lays out again. Zero during the open-top pin.
    open_anchor: Rc<Cell<i32>>,
    /// Last measured y of `open_anchor`. Negative until that line has been placed.
    open_anchor_y: Rc<Cell<i32>>,
    /// Non-zero while a disk reload is putting the source scroll back.
    reload_scroll_gen: Rc<Cell<u32>>,
    reload_scroll_seq: Rc<Cell<u32>>,
    /// Re-apply the Tools column inset after a Split hold releases it.
    on_tools_column: Rc<RefCell<Option<Rc<dyn Fn()>>>>,
    /// Window editor-slide inset. A narrow compare pins this at 0.
    host_slide: Rc<RefCell<Option<PreviewSlideLayout>>>,
    pending_scroll: Rc<Cell<Option<(u32, u32)>>>,
    /// Scroll places for both files, applied when a saved pair opens again.
    pending_compare_scroll: Rc<Cell<Option<CompareScrollPlace>>>,
    viewer_ignore: Rc<Cell<u8>>,
    viewer_queued: Rc<Cell<bool>>,
    last_edit: Rc<Cell<Option<Instant>>>,
    /// Wheel or scrollbar. Heading sync resumes even if the quiet period is open.
    user_scrolled: Rc<Cell<bool>>,
    /// One quiet-period source. A newer edit removes it and arms another.
    autosave_source: Rc<RefCell<Option<glib::SourceId>>>,
    on_autosave: Rc<RefCell<Option<Rc<dyn Fn()>>>>,
    /// Archive & Close holds the buffer until the pack finishes.
    editing_frozen: Rc<Cell<bool>>,
    /// An automatic save returned while the file was still loading.
    autosave_after_load: Rc<Cell<bool>>,
    /// The changed-on-disk choice asked to write this buffer once.
    overwrite_stale_disk: Rc<Cell<bool>>,
    /// Next write of this compare pane may replace a file changed outside the editor.
    compare_stale_overwrite: Rc<Cell<Option<bool>>>,
    /// Reload / Write is about a compare pane, not the single open file.
    disk_choice_compare: Rc<Cell<bool>>,
    disk_choice_right: Rc<Cell<bool>>,
    preview_rebuild_queued: Rc<Cell<bool>>,
    /// Preview paint is waiting until the Editor column has settled.
    preview_layout_wait: Rc<Cell<bool>>,
    md_index: MdIndex,
    pub(crate) show_index: Rc<Cell<bool>>,
    pub(crate) index_tools_progress: Rc<Cell<f64>>,
    pub(crate) index_hide_progress: Rc<Cell<f64>>,
    index_slide_anim: Rc<RefCell<Option<adw::SpringAnimation>>>,
    index_slide_gen: Rc<Cell<u32>>,
    pub(crate) index_kind: Rc<Cell<IndexKind>>,
    index_pointer_inside: Rc<Cell<bool>>,
    index_hide_gen: Rc<Cell<u32>>,
    index_width_tick: Rc<Cell<bool>>,
    index_last_preview_width: Rc<Cell<i32>>,
    /// Header column tick is running. Cleared once the column repeats.
    column_tick: Rc<Cell<bool>>,
    /// Editor header bar. The helper group is packed here, left of the mode cluster.
    pub(crate) file_header: gtk::Box,
    /// Italic, bold, lists, table, picture, and link. One group for the focused editor.
    pub(crate) md_helper: md_helper::Chrome,
    work_page: gtk::Overlay,
    preview_slide: PreviewSlideLayout,
    compare_layout: MdSplitLayout,
    compare_split: gtk::Box,
    compare_left_stack: gtk::Stack,
    compare_right_stack: gtk::Stack,
    compare_left_buf: sourceview5::Buffer,
    compare_right_buf: sourceview5::Buffer,
    pub(crate) compare_left_view: sourceview5::View,
    pub(crate) compare_right_view: sourceview5::View,
    compare_left_scroll: gtk::ScrolledWindow,
    compare_right_scroll: gtk::ScrolledWindow,
    compare_left_md_box: gtk::Box,
    compare_right_md_box: gtk::Box,
    compare_left_md_scroll: gtk::ScrolledWindow,
    compare_right_md_scroll: gtk::ScrolledWindow,
    compare_left_md_nav: MdPreviewNav,
    compare_right_md_nav: MdPreviewNav,
    compare_left_md_painted: Rc<RefCell<Option<String>>>,
    compare_right_md_painted: Rc<RefCell<Option<String>>>,
    compare_pair: Rc<RefCell<Option<(PathBuf, PathBuf)>>>,
    pub(crate) compare_left_bar: CompareBar,
    pub(crate) compare_right_bar: CompareBar,
    compare_left_mode: Rc<Cell<MdViewMode>>,
    compare_right_mode: Rc<Cell<MdViewMode>>,
    /// Last text written for an Editor pane. Preview keeps this empty.
    compare_left_saved: Rc<RefCell<Option<String>>>,
    compare_right_saved: Rc<RefCell<Option<String>>>,
    compare_left_mtime: Rc<Cell<Option<SystemTime>>>,
    compare_right_mtime: Rc<Cell<Option<SystemTime>>>,
    /// Programmatic compare text. Those `changed` signals are not edits.
    compare_applying: Rc<Cell<bool>>,
    pub(crate) compare_focus_right: Rc<Cell<bool>>,
    /// Compare is showing on the shared header. Undo stays off while this is set.
    duo_header: Rc<Cell<bool>>,
    /// Compare spring progress for the file 2 header half. Not the layout object.
    compare_header_progress: Rc<Cell<f64>>,
    /// True while file 2 enters or leaves at the right edge. Narrow Tools is false.
    compare_from_right: Rc<Cell<bool>>,
    compare_swap: Rc<Cell<f64>>,
    /// Tuck progress to restore after a swap while Tools holds file 2 under file 1.
    compare_swap_tuck: Rc<Cell<f64>>,
    compare_swap_anim: Rc<RefCell<Option<adw::TimedAnimation>>>,
    compare_swap_gen: Rc<Cell<u32>>,
    on_compare_swapped: Rc<RefCell<Option<Rc<dyn Fn(PathBuf, PathBuf)>>>>,
    compare_mode_sync: Rc<Cell<bool>>,
    compare_anim: Rc<RefCell<Option<adw::SpringAnimation>>>,
    compare_anim_gen: Rc<Cell<u32>>,
    /// Runs after file 2 has left through the right edge.
    compare_exit: Rc<RefCell<Option<Rc<dyn Fn()>>>>,
    /// The single-file preview widgets are the compare-left preview. Do not rebuild them.
    preserve_main_preview: Rc<Cell<bool>>,
    /// File 1's preview scroller is currently the left column.
    /// Shared by every clone. A header tick captured before the pair opened must see it.
    file1_preview_scroller_in_pair: Rc<Cell<bool>>,
    /// 1 when the single preview is the old right column's widgets. -1 otherwise.
    carried_from_right: Cell<i8>,
    /// Skip a new CompareLeft / CompareRight stream for the side that stayed.
    compare_skip_left_stream: Cell<bool>,
    compare_skip_right_stream: Cell<bool>,
    /// Remainder, stream chunks, and Markdown wait until the open spring finishes.
    compare_open_pending: Rc<Cell<bool>>,
    compare_open_defer: Rc<RefCell<CompareOpenDefer>>,
    /// Worklist replace of one side. Consumed by the next compare open or park.
    pending_duo_keep: Rc<RefCell<Option<PendingDuoKeep>>>,
    loads: Rc<stream_load::LoadMachine>,
    editor_load_label: gtk::Label,
    on_load_indicator: Rc<RefCell<Option<Rc<dyn Fn(Option<(f64, f64)>)>>>>,
    on_stream_toast: Rc<RefCell<Option<Rc<dyn Fn(String, bool)>>>>,
    on_stream_rejected: Rc<RefCell<Option<Rc<dyn Fn(PathBuf, bool)>>>>,
    on_stream_refresh: Rc<RefCell<Option<Rc<dyn Fn()>>>>,
    #[cfg(test)]
    watch_copies: Rc<Cell<u64>>,
    scroll_apply_pending: Rc<Cell<bool>>,
}

fn status_part(page: &adw::StatusPage, class: &str) -> Option<gtk::Widget> {
    fn walk(widget: &gtk::Widget, class: &str) -> Option<gtk::Widget> {
        if widget.has_css_class(class) {
            return Some(widget.clone());
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            if let Some(found) = walk(&next, class) {
                return Some(found);
            }
            child = next.next_sibling();
        }
        None
    }
    walk(page.upcast_ref(), class)
}

fn find_tally_figures(widget: &gtk::Widget) -> Option<gtk::Widget> {
    if widget.has_css_class("tally-figures") {
        return Some(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(next) = child {
        if let Some(found) = find_tally_figures(&next) {
            return Some(found);
        }
        child = next.next_sibling();
    }
    None
}

fn find_class_button(widget: &gtk::Widget, class: &str) -> Option<gtk::Button> {
    if let Some(button) = widget.downcast_ref::<gtk::Button>() {
        if button.has_css_class(class) {
            return Some(button.clone());
        }
    }
    let mut child = widget.first_child();
    while let Some(next) = child {
        if let Some(found) = find_class_button(&next, class) {
            return Some(found);
        }
        child = next.next_sibling();
    }
    None
}

/// Width a header slot reserves. The allocated width is the content box.
/// `measure` includes the theme margin, so the path stops before that gap.
fn header_slot_px(widget: &impl gtk::prelude::WidgetExt, floor: i32) -> i32 {
    let (min_w, nat_w, _, _) = widget.measure(gtk::Orientation::Horizontal, -1);
    nat_w.max(min_w).max(widget.width()).max(floor)
}

fn header_split_half(overlay: &gtk::Overlay) -> bool {
    unsafe {
        match overlay.data::<bool>("gm-md-split-half") {
            Some(ptr) => *ptr.as_ref(),
            None => false,
        }
    }
}

/// Editor half in header coordinates. The origin is the split host.
/// The x and width come from the layout, or from the header width when the
/// header allocates before `md_split` has its first width.
fn split_half_in_header(
    header: &gtk::Widget,
    split: &gtk::Widget,
    layout: &MdSplitLayout,
    root: &gtk::Widget,
) -> Option<(i32, i32)> {
    let head_w = header.width();
    let split_w = split.width();
    if split_w > 1 && head_w > 1 {
        if let (Some(split_b), Some(head_b)) =
            (split.compute_bounds(root), header.compute_bounds(root))
        {
            if split_b.width() > 1.0 && head_b.width() > 1.0 {
                let (local_x, width) = split_editor_rect(
                    split_w,
                    layout.progress(),
                    layout.stack_full(),
                    FILE_CHROME_END_PAD + UNDO_SLOT * 2,
                )?;
                let origin = md_helper::editor_column_x(
                    split_b.x().round() as i32,
                    head_b.x().round() as i32,
                );
                return Some((origin.saturating_add(local_x), width));
            }
        }
    }
    if head_w <= 1 {
        return None;
    }
    let root_w = root.width();
    let host_w = if root_w > 1 {
        root_w
    } else {
        head_w
            .saturating_add(header.margin_start())
            .saturating_add(header.margin_end())
    };
    let (local_x, width) = split_editor_rect(
        host_w,
        layout.progress(),
        layout.stack_full(),
        FILE_CHROME_END_PAD + UNDO_SLOT * 2,
    )?;
    let origin = local_x.saturating_sub(header.margin_start());
    Some((origin, width))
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
        crate::spell::attach(&view);
        bind_mark_keys(&view);
        bind_list_keys(&view);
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
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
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
        let split_menu_btn = gtk::Button::builder()
            .label("Open in split view")
            .has_frame(false)
            .hexpand(true)
            .visible(false)
            .css_classes(["flat", "worklist-menu-item"])
            .build();
        pin_menu.append(&pin_menu_btn);
        pin_menu.append(&split_menu_btn);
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
        let editor_load_label = stream_load::load_caption();
        header_bar.append(&editor_load_label);
        let md_helper = md_helper::build();
        let versions = header_versions_button();
        let image_measure = header_measure_button();
        let image_measure_syncing = Rc::new(Cell::new(false));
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
        let index_btn =
            header_index_toggle(&chrome::tooltip_with_shortcut("Markdown Map", "<Control>m"));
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
        header_row.add_overlay(&image_measure);
        header_row.set_clip_overlay(&image_measure, false);
        header_row.add_overlay(&gitignore.button);
        header_row.set_clip_overlay(&gitignore.button, false);
        header_row.add_overlay(&md_mode);
        header_row.set_clip_overlay(&md_mode, false);
        let duo_rule = gtk::Box::new(gtk::Orientation::Vertical, 0);
        duo_rule.add_css_class("compare-duo-rule");
        duo_rule.set_can_target(false);
        duo_rule.set_visible(false);
        header_row.add_overlay(&duo_rule);
        header_row.set_clip_overlay(&duo_rule, false);
        let repo_search_title = gtk::Label::new(Some("Repository search"));
        repo_search_title.add_css_class("heading");
        repo_search_title.set_halign(gtk::Align::Start);
        repo_search_title.set_valign(gtk::Align::Center);
        repo_search_title.set_margin_start(8);
        repo_search_title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let repo_search_count_slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        repo_search_count_slot.set_halign(gtk::Align::Start);
        repo_search_count_slot.set_valign(gtk::Align::Center);
        let repo_search_copy_slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        repo_search_copy_slot.set_valign(gtk::Align::Center);
        let repo_search_close = gtk::Button::from_icon_name("window-close-symbolic");
        repo_search_close.set_widget_name("repo-search-close");
        repo_search_close.set_tooltip_text(Some("Close"));
        repo_search_close.add_css_class("flat");
        repo_search_close.set_valign(gtk::Align::Center);
        repo_search_close.update_property(&[gtk::accessible::Property::Label("Close")]);
        let repo_search_end = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        repo_search_end.set_halign(gtk::Align::End);
        repo_search_end.set_hexpand(true);
        repo_search_end.set_valign(gtk::Align::Center);
        repo_search_end.set_margin_end(FILE_CHROME_END_PAD);
        repo_search_end.append(&repo_search_copy_slot);
        repo_search_end.append(&repo_search_close);
        let repo_search_lead = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        repo_search_lead.set_hexpand(true);
        repo_search_lead.append(&repo_search_title);
        repo_search_lead.append(&repo_search_count_slot);
        repo_search_lead.append(&repo_search_end);
        let repo_search_open_slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        repo_search_open_slot.set_halign(gtk::Align::Fill);
        repo_search_open_slot.set_hexpand(true);
        repo_search_open_slot.set_valign(gtk::Align::Center);
        let (repo_search_bar, repo_search_share) =
            crate::host::linux::common::ui::files_tree::new_repo_search_file_bar(
                &repo_search_lead,
                &repo_search_open_slot,
            );
        header_row.add_overlay(&repo_search_bar);
        header_row.set_clip_overlay(&repo_search_bar, false);
        header_row.set_measure_overlay(&repo_search_bar, true);
        let on_repo_search_close: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
        let undo_anchor_half = Rc::new(Cell::new(false));
        let undo_anchor = undo_anchor_half.clone();
        // Editor wrap is created below. Allocate reads it.
        // `stack` is the common ancestor. A strong ref from this signal would cycle.
        let editor_column_root: Rc<gtk::glib::WeakRef<gtk::Widget>> =
            Rc::new(gtk::glib::WeakRef::default());
        let undo_column_root = editor_column_root.clone();
        let split_layout_slot: Rc<RefCell<Option<MdSplitLayout>>> = Rc::new(RefCell::new(None));
        let split_widget_slot: Rc<RefCell<Option<gtk::Widget>>> = Rc::new(RefCell::new(None));
        let split_layout_for_pos = split_layout_slot.clone();
        let split_widget_for_pos = split_widget_slot.clone();
        let settled_column = md_helper.settled_column.clone();
        let duo_header = Rc::new(Cell::new(false));
        let duo_on = duo_header.clone();
        let compare_header_progress = Rc::new(Cell::new(0.0));
        let duo_progress = compare_header_progress.clone();
        let compare_from_right = Rc::new(Cell::new(false));
        let duo_from_right = compare_from_right.clone();
        let compare_swap = Rc::new(Cell::new(0.0));
        let duo_swap = compare_swap.clone();
        let duo_left: Rc<RefCell<Option<gtk::Widget>>> = Rc::new(RefCell::new(None));
        let duo_right: Rc<RefCell<Option<gtk::Widget>>> = Rc::new(RefCell::new(None));
        let duo_split: Rc<RefCell<Option<gtk::Widget>>> = Rc::new(RefCell::new(None));
        let gitignore_sizer = gitignore.sizer.clone();
        header_row.connect_get_child_position(clone!(
            #[strong]
            duo_on,
            #[strong]
            duo_progress,
            #[strong]
            duo_from_right,
            #[strong]
            duo_swap,
            #[strong]
            duo_left,
            #[strong]
            duo_right,
            #[strong]
            duo_split,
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
            #[strong]
            undo_column_root,
            #[strong]
            split_layout_for_pos,
            #[strong]
            split_widget_for_pos,
            #[strong]
            settled_column,
            move |overlay, child| {
                if child.has_css_class("repo-search-file-bar") {
                    let w = overlay.width().max(1);
                    let h = overlay.height().max(1);
                    return Some(gtk::gdk::Rectangle::new(0, 0, w, h));
                }
                let current_split_half = || {
                    let layout = {
                        let slot = split_layout_for_pos.borrow();
                        slot.clone()
                    };
                    let widget = {
                        let slot = split_widget_for_pos.borrow();
                        slot.clone()
                    };
                    let root = undo_column_root.upgrade();
                    let measured = match (layout, widget, root) {
                        (Some(layout), Some(widget), Some(root)) => split_half_in_header(
                            overlay.upcast_ref(),
                            &widget,
                            &layout,
                            root.upcast_ref(),
                        ),
                        _ => None,
                    };
                    if let Some(col) = measured {
                        settled_column.set(Some(col));
                        Some(col)
                    } else {
                        settled_column.get()
                    }
                };
                if child.has_css_class("md-helper") {
                    let (_, nat_w, _, _) = child.measure(gtk::Orientation::Horizontal, -1);
                    let (_, nat_h, _, _) = child.measure(gtk::Orientation::Vertical, -1);
                    let h = nat_h.max(1);
                    let y = ((overlay.height() - h) / 2).max(0);
                    let (w, h) = md_helper::overlay_size(nat_w, nat_h);
                    if header_split_half(overlay) {
                        let column = current_split_half();
                        let place = md_helper::pill_overlay_place(
                            overlay.width(),
                            overlay.height(),
                            w,
                            h,
                            true,
                            column,
                            column,
                        );
                        let x = if place.hidden {
                            column
                                .map(|(column_x, _)| column_x.saturating_add(FILE_CHROME_END_PAD))
                                .unwrap_or_else(|| md_split_half_width(overlay.width()))
                        } else {
                            place.x
                        };
                        return Some(gtk::gdk::Rectangle::new(x, y, w, h));
                    }
                    let place = md_helper::pill_overlay_place(
                        overlay.width(),
                        overlay.height(),
                        nat_w,
                        nat_h,
                        false,
                        Some((0, overlay.width().max(0))),
                        None,
                    );
                    let (w, h) = md_helper::overlay_size(place.w, place.h);
                    return Some(gtk::gdk::Rectangle::new(place.x, place.y.max(0), w, h));
                }
                if duo_on.get() {
                    let right = {
                        let slot = duo_right.borrow();
                        slot.clone()
                    };
                    let left = {
                        let slot = duo_left.borrow();
                        slot.clone()
                    };
                    let split = {
                        let slot = duo_split.borrow();
                        slot.clone()
                    };
                    let side = if right.as_ref().is_some_and(|widget| widget == child) {
                        Some(true)
                    } else if left.as_ref().is_some_and(|widget| widget == child) {
                        Some(false)
                    } else {
                        None
                    };
                    if child.has_css_class("compare-duo-rule") {
                        if !duo_on.get() {
                            return Some(gtk::gdk::Rectangle::new(0, 0, 0, 0));
                        }
                        let split_w = split.as_ref().map(|widget| widget.width()).unwrap_or(0);
                        let header_w = overlay.width();
                        let slots = duo_header_now(
                            duo_progress.get(),
                            split_w,
                            header_w,
                            DUO_EDGE_PAD_PX,
                            duo_from_right.get(),
                            duo_split_holds_preview(&split),
                        );
                        let h = overlay.height().max(1);
                        return Some(gtk::gdk::Rectangle::new(slots.rule_x, 0, 1, h));
                    }
                    if let Some(is_right) = side {
                        let split_w = split.as_ref().map(|widget| widget.width()).unwrap_or(0);
                        let header_w = overlay.width();
                        let min_right = if is_right {
                            child.measure(gtk::Orientation::Horizontal, -1).0
                        } else {
                            0
                        };
                        let slots = duo_header_now(
                            duo_progress.get(),
                            split_w,
                            header_w,
                            min_right.max(DUO_EDGE_PAD_PX),
                            duo_from_right.get(),
                            duo_split_holds_preview(&split),
                        );
                        let travel = duo_swap_travel(duo_swap.get(), slots.left_w);
                        let (x, w) = if is_right {
                            (
                                slots.right_x.saturating_sub(travel),
                                slots.alloc_w.max(min_right).max(1),
                            )
                        } else {
                            (travel.max(0), slots.left_w.max(1))
                        };
                        let w = w.max(1);
                        let (_, nat_h, _, _) = child.measure(gtk::Orientation::Vertical, -1);
                        let h = nat_h.max(1);
                        let y = ((overlay.height() - h) / 2).max(0);
                        return Some(gtk::gdk::Rectangle::new(x, y, w, h));
                    }
                }
                let (slot, from_end) = if child.has_css_class("md-mode") {
                    (md_mode_sizer.compute_bounds(overlay)?, true)
                } else if child.has_css_class("file-nav-back") {
                    (nav_back_sizer.compute_bounds(overlay)?, false)
                } else if child.has_css_class("file-nav-forward") {
                    (nav_forward_sizer.compute_bounds(overlay)?, false)
                } else if child.has_css_class("file-undo") || child.has_css_class("file-redo") {
                    if undo_anchor.get() {
                        let column = current_split_half();
                        let place = md_helper::split_chrome_place(
                            column,
                            1,
                            None,
                            FILE_CHROME_END_PAD,
                            UNDO_SLOT,
                        );
                        let fallback_x = md_split_half_width(overlay.width())
                            .saturating_add(FILE_CHROME_END_PAD);
                        let x0 = if place.hidden {
                            if child.has_css_class("file-redo") {
                                fallback_x.saturating_add(UNDO_SLOT)
                            } else {
                                fallback_x
                            }
                        } else if child.has_css_class("file-redo") {
                            place.redo_x
                        } else {
                            place.undo_x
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
                } else if child.has_css_class("file-versions")
                    || child.has_css_class("file-measure")
                {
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
        let reload_scroll_gen = Rc::new(Cell::new(0));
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
            #[strong]
            reload_scroll_gen,
            move |entry| {
                let text = entry.text();
                if text.is_empty() {
                    search_settings.set_search_text(None);
                    return;
                }
                search_settings.set_search_text(Some(text.as_str()));
                find_in_live(
                    &search_ctx,
                    &live_buf,
                    &view,
                    &reload_scroll_gen,
                    FindDir::FromSelectionStart,
                );
            }
        ));
        find_entry.connect_activate(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            live_buf,
            #[strong]
            reload_scroll_gen,
            move |_| find_in_live(
                &search_ctx,
                &live_buf,
                &view,
                &reload_scroll_gen,
                FindDir::Next
            )
        ));
        find_entry.connect_next_match(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            live_buf,
            #[strong]
            reload_scroll_gen,
            move |_| find_in_live(
                &search_ctx,
                &live_buf,
                &view,
                &reload_scroll_gen,
                FindDir::Next
            )
        ));
        find_entry.connect_previous_match(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            live_buf,
            #[strong]
            reload_scroll_gen,
            move |_| find_in_live(
                &search_ctx,
                &live_buf,
                &view,
                &reload_scroll_gen,
                FindDir::Prev
            )
        ));
        prev.connect_clicked(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            live_buf,
            #[strong]
            reload_scroll_gen,
            move |_| find_in_live(
                &search_ctx,
                &live_buf,
                &view,
                &reload_scroll_gen,
                FindDir::Prev
            )
        ));
        next.connect_clicked(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            live_buf,
            #[strong]
            reload_scroll_gen,
            move |_| find_in_live(
                &search_ctx,
                &live_buf,
                &view,
                &reload_scroll_gen,
                FindDir::Next
            )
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
            #[strong]
            reload_scroll_gen,
            move |btn| {
                search_settings.set_case_sensitive(btn.is_active());
                find_in_live(
                    &search_ctx,
                    &live_buf,
                    &view,
                    &reload_scroll_gen,
                    FindDir::FromSelectionStart,
                );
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
            #[strong]
            reload_scroll_gen,
            move |_| {
                if !view.is_editable() {
                    return;
                }
                replace_in_live(
                    &search_ctx,
                    &live_buf,
                    &view,
                    &reload_scroll_gen,
                    replace_entry.text().as_str(),
                );
            }
        ));
        replace_all.connect_clicked(clone!(
            #[strong]
            search_ctx,
            #[strong]
            replace_entry,
            #[strong]
            view,
            #[strong]
            reload_scroll_gen,
            move |_| {
                if !view.is_editable() {
                    return;
                }
                replace_all_live(
                    &search_ctx,
                    &reload_scroll_gen,
                    replace_entry.text().as_str(),
                );
            }
        ));
        replace_entry.connect_activate(clone!(
            #[strong]
            search_ctx,
            #[strong]
            view,
            #[strong]
            live_buf,
            #[strong]
            reload_scroll_gen,
            move |entry| {
                if !view.is_editable() {
                    return;
                }
                replace_in_live(
                    &search_ctx,
                    &live_buf,
                    &view,
                    &reload_scroll_gen,
                    entry.text().as_str(),
                );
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
        let file_scroll = gtk::ScrolledWindow::builder()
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
        let binary_open = gtk::Button::with_label("Open");
        binary_open.set_halign(gtk::Align::Center);
        binary_open.set_hexpand(false);
        binary.set_child(Some(&binary_open));
        let media = MediaView::new();
        {
            let button = image_measure.clone();
            let syncing = image_measure_syncing.clone();
            media.connect_measure_mode(move |on| {
                if button.is_active() == on {
                    return;
                }
                syncing.set(true);
                button.set_active(on);
                syncing.set(false);
            });
            let media_for_button = media.clone();
            let syncing = image_measure_syncing.clone();
            image_measure.connect_toggled(move |button| {
                if syncing.get() {
                    return;
                }
                media_for_button.set_measure_mode(button.is_active());
            });
        }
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
        let resize_drag = Rc::new(Cell::new(false));
        file_scroll.add_css_class("md-split-editor");
        md_scroll.add_css_class("md-split-preview");
        let (md_preview_host, md_preview_hold) = pack_wrap_hold(&md_scroll);
        md_preview_host.add_css_class("md-split-preview");
        {
            let host = md_box.clone();
            let scroll = md_scroll.clone();
            let drag = resize_drag.clone();
            md_preview_hold.on_width(move |_| {
                if !drag.get() {
                    return;
                }
                park_preview_window(&scroll, &host);
            });
        }
        let md_split_layout = MdSplitLayout::new();
        split_layout_slot.replace(Some(md_split_layout.clone()));
        let md_split = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        md_split.set_overflow(gtk::Overflow::Hidden);
        md_split.set_hexpand(true);
        md_split.set_vexpand(true);
        md_split.set_layout_manager(Some(md_split_layout.clone()));
        // Editor first so Viewer paints on top while Editor tucks underneath.
        // The source view stays the scrolled window's child so its adjustment
        // still tracks the buffer. The hold pins that window, not the view.
        // The marker layer paints the link grab above the text.
        let marker_layer = gtk::Overlay::new();
        marker_layer.add_css_class("md-link-marker-layer");
        marker_layer.set_hexpand(true);
        marker_layer.set_vexpand(true);
        marker_layer.set_child(Some(&file_scroll));
        let (scroll, view_wrap_hold) = pack_wrap_hold(&marker_layer);
        scroll.add_css_class("md-split-editor");
        header_row.queue_allocate();
        md_split.append(&scroll);
        md_split.append(&md_preview_host);
        split_widget_slot.replace(Some(md_split.clone().upcast()));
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
        let tally_spin = gtk::Spinner::new();
        tally_spin.set_size_request(16, 16);
        tally_spin.set_halign(gtk::Align::Center);
        tally_spin.set_valign(gtk::Align::Start);
        tally_spin.set_can_target(false);
        tally_spin.set_visible(false);
        tally_spin.add_css_class("tally-line-spinner");
        let repo_pages = gtk::Stack::new();
        repo_pages.add_css_class("repo-report-pages");
        repo_pages.set_hexpand(true);
        repo_pages.set_vexpand(true);
        repo_pages.set_transition_type(gtk::StackTransitionType::None);
        let repo_search_open = gtk::Button::new();
        repo_search_open.add_css_class("pill");
        repo_search_open.add_css_class("repo-search-open");
        repo_search_open.set_halign(gtk::Align::Center);
        repo_search_open.set_valign(gtk::Align::End);
        repo_search_open.set_margin_bottom(24);
        repo_search_open.set_visible(false);
        let open_content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        open_content.append(&gtk::Image::from_icon_name("system-search-symbolic"));
        open_content.append(&gtk::Label::new(Some("Repository search")));
        repo_search_open.set_child(Some(&open_content));
        let data_page = gtk::Overlay::new();
        data_page.add_css_class("repo-data-page");
        data_page.set_hexpand(true);
        data_page.set_vexpand(true);
        data_page.set_child(Some(&empty));
        data_page.add_overlay(&repo_search_open);
        let zip_action = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        zip_action.set_halign(gtk::Align::Center);
        zip_action.set_valign(gtk::Align::End);
        zip_action.set_margin_bottom(24);
        zip_action.set_visible(false);
        data_page.add_overlay(&zip_action);
        repo_pages.add_named(&data_page, Some("data"));
        let repo_search_host = gtk::Box::new(gtk::Orientation::Vertical, 0);
        repo_search_host.set_hexpand(true);
        repo_search_host.set_vexpand(true);
        repo_search_host.add_css_class("repo-search-host");
        let tally_overlay = gtk::Overlay::new();
        tally_overlay.set_hexpand(true);
        tally_overlay.set_vexpand(true);
        tally_overlay.set_child(Some(&repo_pages));
        tally_overlay.add_overlay(&tally_spin);
        let pages = gtk::Stack::new();
        pages.set_hhomogeneous(false);
        pages.set_vhomogeneous(false);
        pages.add_named(&tally_overlay, Some("none"));
        pages.add_named(&work_page, Some("work"));
        pages.add_named(&binary, Some("binary"));
        pages.add_named(&media.root, Some("media"));
        let (
            compare_layout,
            compare_split,
            compare_left_stack,
            compare_right_stack,
            compare_left_buf,
            compare_right_buf,
            compare_left_view,
            compare_right_view,
            compare_left_scroll,
            compare_right_scroll,
            compare_left_md_box,
            compare_right_md_box,
            compare_left_md_scroll,
            compare_right_md_scroll,
            compare_left_bar,
            compare_right_bar,
            compare_left_wrap_hold,
            compare_right_wrap_hold,
            compare_left_preview_hold,
            compare_right_preview_hold,
        ) = build_compare_page(settings, wrap_text.clone(), slide_wrap_frozen.clone());
        {
            let host = compare_left_md_box.clone();
            let scroll = compare_left_md_scroll.clone();
            let drag = resize_drag.clone();
            compare_left_preview_hold.on_width(move |_| {
                if !drag.get() {
                    return;
                }
                park_preview_window(&scroll, &host);
            });
        }
        {
            let host = compare_right_md_box.clone();
            let scroll = compare_right_md_scroll.clone();
            let drag = resize_drag.clone();
            compare_right_preview_hold.on_width(move |_| {
                if !drag.get() {
                    return;
                }
                park_preview_window(&scroll, &host);
            });
        }
        {
            let left = compare_left_bar.half.clone().upcast();
            let right = compare_right_bar.half.clone().upcast();
            let split = compare_split.clone().upcast();
            let mut left_slot = duo_left.borrow_mut();
            *left_slot = Some(left);
            drop(left_slot);
            let mut right_slot = duo_right.borrow_mut();
            *right_slot = Some(right);
            drop(right_slot);
            let mut split_slot = duo_split.borrow_mut();
            *split_slot = Some(split);
        }
        let column_watch: Rc<RefCell<Option<EditorPane>>> = Rc::new(RefCell::new(None));
        {
            let header = header_row.clone();
            let duo = duo_header.clone();
            let right_half = compare_right_bar.half.clone();
            let rule = duo_rule.clone();
            let progress = compare_header_progress.clone();
            let resizing = resize_drag.clone();
            let watch_slot = column_watch.clone();
            compare_split.connect_notify_local(Some("width"), move |split, _| {
                let pane = {
                    let slot = watch_slot.borrow();
                    slot.clone()
                };
                if let Some(pane) = pane {
                    pane.start_header_column_watch();
                    pane.start_index_width_watch();
                }
                if !duo_header_follows_split(duo.get(), true) {
                    return;
                }
                let duo_on = duo.get();
                let slide = progress.get();
                let split_w = split.width();
                let header_w = header.width();
                let hold = split
                    .layout_manager()
                    .and_then(|manager| manager.downcast::<MdSplitLayout>().ok())
                    .is_some_and(|layout| layout.hold_left());
                apply_duo_right_half(&right_half, &rule, duo_on, slide, split_w, header_w, hold);
                if resizing.get() {
                    return;
                }
                header.queue_allocate();
            });
        }
        if CompareHeaderPlan::current().uses_shared_header() {
            header_row.add_overlay(&compare_left_bar.half);
            header_row.set_clip_overlay(&compare_left_bar.half, false);
            header_row.add_overlay(&compare_right_bar.half);
            header_row.set_clip_overlay(&compare_right_bar.half, false);
        }
        pages.add_named(&compare_split, Some("compare"));
        pages.add_named(&repo_search_host, Some("search"));
        pages.set_transition_type(gtk::StackTransitionType::None);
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
        editor_column_root.set(Some(stack.upcast_ref()));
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
            on_open_other: Rc::new(RefCell::new(None)),
            on_expand_dir: Rc::new(RefCell::new(None)),
            pending_fragment: Rc::new(RefCell::new(None)),
            fill_gen: Rc::new(Cell::new(0)),
            painted_blocks: Rc::new(RefCell::new(Vec::new())),
            scroll_hold: Rc::new(Cell::new(false)),
            carried_scroll: Rc::new(Cell::new(None)),
            fill_scroll: Rc::new(Cell::new(PreviewFillScroll::Preserve)),
            link_popover: Rc::new(RefCell::new(None)),
            source: Rc::new(RefCell::new(String::new())),
            yaml_hidden: Rc::new(Cell::new(false)),
            yaml_file: Rc::new(RefCell::new(None)),
            yaml_tracked: Rc::new(Cell::new(false)),
            source_view: view.downgrade(),
        };
        let compare_left_md_nav = MdPreviewNav {
            workdir: md_workdir.clone(),
            file_rel: Rc::new(RefCell::new(None)),
            md_box: compare_left_md_box.clone(),
            md_scroll: compare_left_md_scroll.clone(),
            headings: Rc::new(RefCell::new(HashMap::new())),
            heading_at: Rc::new(RefCell::new(Vec::new())),
            y_cache: Rc::new(RefCell::new(None)),
            on_open_path: Rc::new(RefCell::new(None)),
            on_open_other: Rc::new(RefCell::new(None)),
            on_expand_dir: Rc::new(RefCell::new(None)),
            pending_fragment: Rc::new(RefCell::new(None)),
            fill_gen: Rc::new(Cell::new(0)),
            painted_blocks: Rc::new(RefCell::new(Vec::new())),
            scroll_hold: Rc::new(Cell::new(false)),
            carried_scroll: Rc::new(Cell::new(None)),
            fill_scroll: Rc::new(Cell::new(PreviewFillScroll::Preserve)),
            link_popover: Rc::new(RefCell::new(None)),
            source: Rc::new(RefCell::new(String::new())),
            yaml_hidden: Rc::new(Cell::new(false)),
            yaml_file: Rc::new(RefCell::new(None)),
            yaml_tracked: Rc::new(Cell::new(false)),
            source_view: gtk::glib::WeakRef::default(),
        };
        let compare_right_md_nav = MdPreviewNav {
            workdir: md_workdir.clone(),
            file_rel: Rc::new(RefCell::new(None)),
            md_box: compare_right_md_box.clone(),
            md_scroll: compare_right_md_scroll.clone(),
            headings: Rc::new(RefCell::new(HashMap::new())),
            heading_at: Rc::new(RefCell::new(Vec::new())),
            y_cache: Rc::new(RefCell::new(None)),
            on_open_path: Rc::new(RefCell::new(None)),
            on_open_other: Rc::new(RefCell::new(None)),
            on_expand_dir: Rc::new(RefCell::new(None)),
            pending_fragment: Rc::new(RefCell::new(None)),
            fill_gen: Rc::new(Cell::new(0)),
            painted_blocks: Rc::new(RefCell::new(Vec::new())),
            scroll_hold: Rc::new(Cell::new(false)),
            carried_scroll: Rc::new(Cell::new(None)),
            fill_scroll: Rc::new(Cell::new(PreviewFillScroll::Preserve)),
            link_popover: Rc::new(RefCell::new(None)),
            source: Rc::new(RefCell::new(String::new())),
            yaml_hidden: Rc::new(Cell::new(false)),
            yaml_file: Rc::new(RefCell::new(None)),
            yaml_tracked: Rc::new(Cell::new(false)),
            source_view: gtk::glib::WeakRef::default(),
        };
        let show_index = settings::show_index(settings);
        let pane = Self {
            stack,
            pages,
            repo_search_host,
            repo_search_return: Rc::new(RefCell::new(None)),
            repo_search_page: Rc::new(RefCell::new(None)),
            repo_copy_button: Rc::new(RefCell::new(None)),
            repo_search_bar,
            repo_search_share,
            search_held_md: Rc::new(Cell::new(false)),
            repo_search_count_slot,
            repo_search_copy_slot,
            repo_search_open_slot,
            repo_search_close,
            on_repo_search_close,
            empty,
            tally_spin,
            tally_spin_gen: Rc::new(Cell::new(0)),
            binary,
            zip_extract: Rc::new(RefCell::new(None)),
            zip_report_gen: Rc::new(Cell::new(0)),
            zip_action,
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
            buffer_lease: Rc::new(RefCell::new(None)),
            native_root: Rc::new(RefCell::new(None)),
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
            split_menu_btn,
            pin_menu_rel,
            on_worklist_github: Rc::new(RefCell::new(None)),
            on_worklist_split: Rc::new(RefCell::new(None)),
            on_edited_file: Rc::new(RefCell::new(None)),
            on_duo_pick: Rc::new(RefCell::new(None)),
            on_compare_nav: Rc::new(RefCell::new(None)),
            on_nav_dirs: Rc::new(RefCell::new(None)),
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
            undo_idle_kept: Rc::new(RefCell::new(std::collections::HashSet::new())),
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
            compare_left_file_nav: Rc::new(RefCell::new(FileNavHistory::default())),
            compare_right_file_nav: Rc::new(RefCell::new(FileNavHistory::default())),
            nav_walk: Rc::new(Cell::new(false)),
            versions,
            versions_commits: Rc::new(RefCell::new(Vec::new())),
            versions_index: Rc::new(Cell::new(0)),
            versions_syncing: Rc::new(Cell::new(false)),
            versions_sizer,
            image_measure,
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
            wrap_motion: Rc::new(RefCell::new(WidthMotionSet::default())),
            duo_wrap_seen: Rc::new(Cell::new(false)),
            resize_settle_gen: Rc::new(Cell::new(0)),
            resize_watch_armed: Rc::new(Cell::new(false)),
            resize_watch_ready: Rc::new(Cell::new(false)),
            resize_surface_width: Rc::new(Cell::new(0)),
            view_wrap_hold,
            view_wrap_host: scroll,
            md_preview_host,
            compare_left_wrap_hold,
            compare_right_wrap_hold,
            resize_drag,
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
            file_scroll,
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
            open_line: Rc::new(Cell::new(0)),
            open_anchor: Rc::new(Cell::new(0)),
            open_anchor_y: Rc::new(Cell::new(-1)),
            reload_scroll_gen,
            reload_scroll_seq: Rc::new(Cell::new(0)),
            on_tools_column: Rc::new(RefCell::new(None)),
            host_slide: Rc::new(RefCell::new(None)),
            pending_scroll: Rc::new(Cell::new(None)),
            pending_compare_scroll: Rc::new(Cell::new(None)),
            viewer_ignore: Rc::new(Cell::new(0)),
            viewer_queued: Rc::new(Cell::new(false)),
            last_edit: Rc::new(Cell::new(None)),
            user_scrolled: Rc::new(Cell::new(false)),
            autosave_source: Rc::new(RefCell::new(None)),
            on_autosave: Rc::new(RefCell::new(None)),
            editing_frozen: Rc::new(Cell::new(false)),
            autosave_after_load: Rc::new(Cell::new(false)),
            overwrite_stale_disk: Rc::new(Cell::new(false)),
            compare_stale_overwrite: Rc::new(Cell::new(None)),
            disk_choice_compare: Rc::new(Cell::new(false)),
            disk_choice_right: Rc::new(Cell::new(false)),
            preview_rebuild_queued: Rc::new(Cell::new(false)),
            preview_layout_wait: Rc::new(Cell::new(false)),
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
            column_tick: Rc::new(Cell::new(false)),
            file_header: header_bar.clone(),
            md_helper,
            work_page,
            preview_slide,
            compare_layout,
            compare_split,
            compare_left_stack,
            compare_right_stack,
            compare_left_buf,
            compare_right_buf,
            compare_left_view,
            compare_right_view,
            compare_left_scroll,
            compare_right_scroll,
            compare_left_md_box,
            compare_right_md_box,
            compare_left_md_scroll,
            compare_right_md_scroll,
            compare_left_md_nav,
            compare_right_md_nav,
            compare_left_md_painted: Rc::new(RefCell::new(None)),
            compare_right_md_painted: Rc::new(RefCell::new(None)),
            compare_pair: Rc::new(RefCell::new(None)),
            compare_left_bar,
            compare_right_bar,
            compare_left_mode: Rc::new(Cell::new(MdViewMode::Preview)),
            compare_right_mode: Rc::new(Cell::new(MdViewMode::Preview)),
            compare_left_saved: Rc::new(RefCell::new(None)),
            compare_right_saved: Rc::new(RefCell::new(None)),
            compare_left_mtime: Rc::new(Cell::new(None)),
            compare_right_mtime: Rc::new(Cell::new(None)),
            compare_applying: Rc::new(Cell::new(false)),
            compare_focus_right: Rc::new(Cell::new(false)),
            duo_header,
            duo_rule,
            compare_header_progress,
            compare_from_right,
            compare_swap,
            compare_swap_tuck: Rc::new(Cell::new(0.0)),
            compare_swap_anim: Rc::new(RefCell::new(None)),
            compare_swap_gen: Rc::new(Cell::new(0)),
            on_compare_swapped: Rc::new(RefCell::new(None)),
            compare_mode_sync: Rc::new(Cell::new(false)),
            compare_anim: Rc::new(RefCell::new(None)),
            compare_anim_gen: Rc::new(Cell::new(0)),
            compare_exit: Rc::new(RefCell::new(None)),
            preserve_main_preview: Rc::new(Cell::new(false)),
            file1_preview_scroller_in_pair: Rc::new(Cell::new(false)),
            carried_from_right: Cell::new(-1),
            compare_skip_left_stream: Cell::new(false),
            compare_skip_right_stream: Cell::new(false),
            compare_open_pending: Rc::new(Cell::new(false)),
            compare_open_defer: Rc::new(RefCell::new(CompareOpenDefer::default())),
            pending_duo_keep: Rc::new(RefCell::new(None)),
            loads: Rc::new(stream_load::LoadMachine::new()),
            editor_load_label,
            on_load_indicator: Rc::new(RefCell::new(None)),
            on_stream_toast: Rc::new(RefCell::new(None)),
            on_stream_rejected: Rc::new(RefCell::new(None)),
            on_stream_refresh: Rc::new(RefCell::new(None)),
            #[cfg(test)]
            watch_copies: Rc::new(Cell::new(0)),
            scroll_apply_pending: Rc::new(Cell::new(false)),
        };
        let open_rel = pane.current_rel.clone();
        let open_root = pane.native_root.clone();
        let open_fallback = pane.edited_root.clone();
        let open_parent = binary_open.clone();
        let zip_extract = pane.zip_extract.clone();
        binary_open.connect_clicked(move |_| {
            let rel = open_rel.borrow().clone();
            let Some(rel) = rel else {
                return;
            };
            if crate::worktree::compress::is_zip_name(&rel) {
                if let Some(extract) = zip_extract.borrow().clone() {
                    extract(rel);
                }
                return;
            }
            let root = open_root
                .borrow()
                .clone()
                .or_else(|| open_fallback.borrow().clone());
            if let Some(root) = root {
                crate::host::linux::common::preview::launch::present_native_open(
                    open_parent.upcast_ref(),
                    &root,
                    &rel,
                    None,
                );
            }
        });
        let watch = pane.clone();
        pane.empty
            .connect_notify_local(Some("height"), move |_, _| {
                let spinning = watch.tally_spin.is_visible();
                if spinning {
                    watch.place_tally_spinner();
                }
            });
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
        pane.repo_search_close.connect_clicked(clone!(
            #[strong]
            pane,
            move |_| {
                let hook = pane.on_repo_search_close.borrow().clone();
                if let Some(hook) = hook {
                    hook();
                }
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
        pane.split_menu_btn.connect_clicked(clone!(
            #[strong]
            pane,
            move |_| {
                let rel = pane.pin_menu_rel.borrow().clone();
                pane.pin_popover.popdown();
                pane.close_edited_menu();
                if let Some(rel) = rel {
                    if let Some(hook) = pane.on_worklist_split.borrow().clone() {
                        hook(&rel);
                    }
                }
            }
        ));
        pane.buf.connect_changed(clone!(
            #[strong]
            pane,
            move |_| {
                pane.note_typing();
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
                if n_press != 1 || !pane.single_file_mouse_nav(false) {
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
                if n_press != 1 || !pane.single_file_mouse_nav(true) {
                    return;
                }
                pane.nav_forward.emit_clicked();
                gesture.set_state(gtk::EventSequenceState::Claimed);
            }
        ));
        pane.stack.add_controller(mouse_forward);
        attach_doc_nav_menu(&pane.view);
        attach_doc_nav_menu(&pane.compare_left_view);
        attach_doc_nav_menu(&pane.compare_right_view);
        bind_insert_menu(&pane.view);
        bind_md_helper(&pane);
        attach_doc_nav_popover(&pane.md_nav.md_scroll, &pane.md_nav);
        attach_doc_nav_popover(&pane.compare_left_md_scroll, &pane.compare_left_md_nav);
        attach_doc_nav_popover(&pane.compare_right_md_scroll, &pane.compare_right_md_nav);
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
        pane.md_index.connect_insert_link({
            let pane = pane.clone();
            move |line, text| pane.insert_heading_link(line, &text)
        });
        pane.bind_markdown_link_drop();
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
            move |_| {
                pane.start_index_width_watch();
                pane.start_header_column_watch();
            }
        ));
        pane.start_index_width_watch();
        pane.start_header_column_watch();
        pane.wire_compare_bars();
        pane.watch_compare_buffers();
        pane.watch_window_wrap_width();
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
        *column_watch.borrow_mut() = Some(pane.clone());
        #[cfg(test)]
        stream_load::note_tracked_pane(&pane);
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

    /// Direct navigation ends pending scroll placement. A coasting fling does not.
    fn wire_open_top_cancel(&self) {
        let scroll_events =
            gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        scroll_events.set_propagation_phase(gtk::PropagationPhase::Capture);
        scroll_events.connect_scroll({
            let pane = self.clone();
            move |_, _, _| {
                pane.note_user_scroll();
                pane.clear_open_anchor();
                pane.open_top_gen.set(0);
                pane.reload_scroll_gen.set(0);
                glib::Propagation::Proceed
            }
        });
        self.view.add_controller(scroll_events);
        let click = gtk::GestureClick::new();
        click.set_button(1);
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        click.connect_pressed({
            let pane = self.clone();
            move |_, _, _, _| {
                pane.note_user_scroll();
                pane.clear_open_anchor();
                pane.open_top_gen.set(0);
                pane.reload_scroll_gen.set(0);
            }
        });
        self.file_scroll.vscrollbar().add_controller(click);
        let editor_click = gtk::GestureClick::new();
        editor_click.set_button(1);
        editor_click.set_propagation_phase(gtk::PropagationPhase::Capture);
        editor_click.connect_pressed({
            let pane = self.clone();
            move |_, _, _, _| pane.end_reload_scroll()
        });
        self.view.add_controller(editor_click);
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed({
            let pane = self.clone();
            move |_, _, _, _| {
                pane.end_reload_scroll();
                glib::Propagation::Proceed
            }
        });
        self.view.add_controller(keys);
        self.view.connect_move_cursor({
            let pane = self.clone();
            move |_, _, _, _| pane.end_reload_scroll()
        });
        self.view.connect_move_viewport({
            let pane = self.clone();
            move |_, _, _| pane.end_reload_scroll()
        });
        let preview_wheel =
            gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        preview_wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        preview_wheel.connect_scroll({
            let pane = self.clone();
            move |_, _, _| {
                pane.note_user_scroll();
                if pane.scroll_sync_live() {
                    pane.end_reload_scroll();
                }
                if pane.md_nav.carried_scroll.take().is_some() {
                    pane.md_nav.scroll_hold.set(false);
                }
                glib::Propagation::Proceed
            }
        });
        self.md_nav.md_scroll.add_controller(preview_wheel);
        let preview_bar = gtk::GestureClick::new();
        preview_bar.set_button(1);
        preview_bar.connect_pressed({
            let pane = self.clone();
            move |_, _, _, _| {
                pane.note_user_scroll();
                if pane.scroll_sync_live() {
                    pane.end_reload_scroll();
                }
                if pane.md_nav.carried_scroll.take().is_some() {
                    pane.md_nav.scroll_hold.set(false);
                }
            }
        });
        self.md_nav
            .md_scroll
            .vscrollbar()
            .add_controller(preview_bar);
        let anchor = self.open_anchor.clone();
        let anchor_y = self.open_anchor_y.clone();
        let busy = Rc::new(Cell::new(false));
        let view = self.view.clone();
        let scroll = self.file_scroll.clone();
        self.file_scroll.vadjustment().connect_changed(move |_| {
            settle_editor_open_line(&view, &scroll, &anchor, &anchor_y, &busy);
        });
    }

    fn clear_open_anchor(&self) {
        self.open_anchor.set(0);
        self.open_anchor_y.set(-1);
    }

    /// While a new file is opening, put back a coasting scroll that is not at the top.
    fn hold_open_top(&self) -> bool {
        if self.open_top_gen.get() == 0 {
            return false;
        }
        if !self.file_scroll.is_mapped() {
            return true;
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
        let typing = self.prefer_caret();
        let lines = self.heading_line_numbers();
        let anchor = if typing {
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
        // Same caret span still has to win over a later heading sample.
        if !typing && anchor == self.last_anchor.get() {
            return;
        }
        self.last_driver.set(ScrollDriver::Editor);
        self.apply_anchor_to_viewer(anchor);
    }

    #[must_use]
    fn prefer_caret(&self) -> bool {
        scroll_sync::follow_caret_while_typing(
            self.last_edit.get().map(|t| t.elapsed()),
            self.user_scrolled.get(),
        )
    }

    fn note_typing(&self) {
        self.last_edit.set(Some(Instant::now()));
        self.user_scrolled.set(false);
    }

    fn note_user_scroll(&self) {
        self.user_scrolled.set(true);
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
        if self.prefer_caret() {
            self.flush_editor_scroll();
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
        !self.compare_showing()
            && index_header_shown(self.md_mode.is_visible(), self.markdown_editor_shown())
    }

    fn sync_index_visible(&self) {
        if self.repo_search_showing() {
            return;
        }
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
        self.conceal_file_bar_for_search();
        if self.index_btn.is_active() != self.show_index.get() {
            self.md_view_syncing.set(true);
            self.index_btn.set_active(self.show_index.get());
            self.md_view_syncing.set(false);
        }
        self.header_row.queue_allocate();
        md_helper::fit(self);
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
        if self.repo_search_showing() {
            return;
        }
        let has_file = has_file && !self.compare_showing();
        let pdf = has_file && !is_dir && self.media.is_open_pdf();
        let on = file_versions_offered(has_file, is_dir, pdf);
        self.versions.set_sensitive(on);
        let header_open = !self.header_path.borrow().is_empty() && !self.compare_showing();
        let chrome = versions_header_shown(
            header_open,
            self.md_mode.is_visible(),
            self.tools_overlay.get() && !self.tools_wide.get(),
            self.markdown_preview_shown(),
        );
        let still = has_file && !is_dir && self.media.is_still_image();
        let show_measure = image_header_measure_shown(chrome, still);
        self.versions.set_visible(chrome && !show_measure);
        self.image_measure.set_visible(show_measure);
        self.versions_sizer.set_visible(chrome);
        if !still && self.media.measure_is_on() {
            self.media.set_measure_mode(false);
        }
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
        self.conceal_file_bar_for_search();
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
    #[must_use]
    pub(crate) fn markdown_editor_shown(&self) -> bool {
        if !self.md_mode.is_visible() {
            return false;
        }
        if self.covering_split.get() {
            return self.tools_overlay.get() && self.covering_editor_front.get();
        }
        self.md_view.get() == MdViewMode::Editor
    }

    /// Half/half Split. Covering Tools is a full-width Viewer or Editor, not this.
    pub(crate) fn split_half_visible(&self) -> bool {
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
        if self.repo_search_showing() {
            return;
        }
        self.sync_undo_redo();
        self.sync_md_helper();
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
            if w <= 1 || w != pane.index_last_preview_width.replace(w) {
                if w > 1 {
                    pane.recompute_index_kind();
                }
                return glib::ControlFlow::Continue;
            }
            pane.index_width_tick.set(false);
            glib::ControlFlow::Break
        });
        self.recompute_index_kind();
    }

    /// Sample the editor column until the same width repeats, then stop.
    /// Width and map handlers call this again.
    fn start_header_column_watch(&self) {
        if self.column_tick.get() {
            return;
        }
        self.column_tick.set(true);
        let pane = self.clone();
        self.header_row.add_tick_callback(move |_, _| {
            let sample = pane.header_column_sample();
            let (stored, hits, _) = md_helper::note_column_sample(
                pane.md_helper.column_prev.get(),
                pane.md_helper.column_hits.get(),
                sample,
            );
            pane.md_helper.column_prev.set(stored);
            pane.md_helper.column_hits.set(hits);
            if sample.is_none() {
                return glib::ControlFlow::Continue;
            }
            let changed = pane.md_helper.settled_column.replace(sample) != sample;
            if changed {
                let _ = md_helper::sync_helper_collapse(&pane);
                pane.header_row.queue_allocate();
                return glib::ControlFlow::Continue;
            }
            pane.column_tick.set(false);
            glib::ControlFlow::Break
        });
    }

    fn header_column_sample(&self) -> Option<(i32, i32)> {
        let header = &self.header_row;
        if header_split_half(header) {
            split_half_in_header(
                header.upcast_ref(),
                self.md_split.upcast_ref(),
                &self.md_split_layout,
                self.stack.upcast_ref(),
            )
        } else if header.width() > 1 {
            Some((0, header.width()))
        } else {
            None
        }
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

    /// Ctrl+P. The print walk runs here, not on each keystroke.
    /// Cancelling the dialog does not write this buffer.
    pub(crate) fn print_markdown(&self, window: &adw::ApplicationWindow) {
        let Some((title, src, rel, workdir)) = self.markdown_print_job() else {
            return;
        };
        md_print::present_markdown_print(
            window,
            &title,
            &src,
            workdir.as_deref(),
            Some(rel.as_path()),
        );
    }

    fn markdown_print_job(&self) -> Option<(String, String, PathBuf, Option<PathBuf>)> {
        if !self.markdown_file_on_screen() {
            return None;
        }
        let workdir = self.md_workdir.borrow().clone();
        if self.compare_showing() {
            let right = self.compare_focus_right.get();
            let rel = self.compare_bar_rel(right)?;
            let buf = if right {
                &self.compare_right_buf
            } else {
                &self.compare_left_buf
            };
            let src = buffer_string(buf);
            let title = print_job_title(&rel);
            return Some((title, src, rel, workdir));
        }
        let rel = self.current_rel.borrow().clone()?;
        let src = self.buffer_text();
        let title = print_job_title(&rel);
        Some((title, src, rel, workdir))
    }

    /// The focused document is a viewable text file (Markdown, source code, or plain text).
    /// A compare uses the focused half. Binary and media pages return `false`.
    #[must_use]
    pub(crate) fn markdown_file_on_screen(&self) -> bool {
        if self.embedded_help.get() {
            return false;
        }
        if self.compare_showing() {
            let right = self.compare_focus_right.get();
            return self.compare_bar_rel(right).is_some();
        }
        self.work_page_showing() && self.current_rel.borrow().is_some()
    }

    fn sync_markdown_print_chord(&self) {
        let Some(root) = self.view.root() else {
            return;
        };
        let Ok(window) = root.downcast::<adw::ApplicationWindow>() else {
            return;
        };
        let markdown = self.markdown_file_on_screen();
        crate::window::sync_print_markdown_accel(&window, markdown);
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
        self.end_reload_scroll();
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

    /// Tools open and close change the column width. While that motion, the
    /// compare spring, or a window resize is in progress, keep the last wrap
    /// width. The narrow tuck holds its column, so the pin is invisible there.
    /// A wide markdown page changes the editor width, so that view wraps live.
    /// The last motion to stop wraps once.
    pub(crate) fn freeze_wrap_for_slide(&self, freeze: bool) {
        self.settle_width_motion(WidthMotion::Tools, freeze);
    }

    fn settle_width_motion(&self, motion: WidthMotion, active: bool) {
        if !self.note_width_motion(motion, active) {
            return;
        }
        let wrap = self.wrap_text.get();
        apply_wrap(&self.view, wrap);
        self.apply_visible_compare_wrap(wrap);
    }

    fn note_width_motion(&self, motion: WidthMotion, active: bool) -> bool {
        let (run, moving) = {
            let mut set = self.wrap_motion.borrow_mut();
            let run = set.note(motion, active);
            (run, set.in_progress())
        };
        self.slide_wrap_frozen.set(moving);
        if moving {
            self.pin_wrap_holds();
        } else {
            self.unpin_wrap_holds();
        }
        run
    }

    fn pin_wrap_holds(&self) {
        if self.tools_wide.get() && self.markdown_column_thirds() {
            // The editor column is a live fraction of the window. A pin would
            // keep the old measure and jump when the motion stops.
            self.view_wrap_hold.unpin();
        } else {
            self.view_wrap_hold.pin();
        }
        self.compare_left_wrap_hold.pin();
        self.compare_right_wrap_hold.pin();
    }

    fn unpin_wrap_holds(&self) {
        self.view_wrap_hold.unpin();
        self.compare_left_wrap_hold.unpin();
        self.compare_right_wrap_hold.unpin();
    }

    fn apply_visible_compare_wrap(&self, wrap: bool) {
        if !self.compare_showing() {
            return;
        }
        if self.compare_left_stack.visible_child_name().as_deref() == Some("editor") {
            apply_wrap(&self.compare_left_view, wrap);
        }
        if self.compare_right_stack.visible_child_name().as_deref() == Some("editor") {
            apply_wrap(&self.compare_right_view, wrap);
        }
    }

    fn watch_window_wrap_width(&self) {
        let pane = self.clone();
        self.stack.connect_realize(move |widget| {
            if pane.resize_watch_armed.replace(true) {
                return;
            }
            let Some(root) = widget.root() else {
                pane.resize_watch_armed.set(false);
                return;
            };
            let Some(native) = root.native() else {
                pane.resize_watch_armed.set(false);
                return;
            };
            let Some(surface) = native.surface() else {
                pane.resize_watch_armed.set(false);
                return;
            };
            let pane = pane.clone();
            let arm_once = Rc::new(Cell::new(false));
            surface.connect_layout(move |_, width, _| {
                let prev = pane.resize_surface_width.replace(width);
                if !pane.resize_watch_ready.get() {
                    if width > 0 && !arm_once.replace(true) {
                        let pane = pane.clone();
                        // The first non-zero size is the present, not a resize.
                        glib::idle_add_local_once(move || {
                            pane.resize_watch_ready.set(true);
                        });
                    }
                    return;
                }
                if prev == width {
                    return;
                }
                pane.note_window_resize();
            });
        });
    }

    fn note_window_resize(&self) {
        let gen = self.resize_settle_gen.get().wrapping_add(1);
        self.resize_settle_gen.set(gen);
        self.resize_drag.set(true);
        // The header width property does not notify, so the helper would keep
        // the margins from the last mode change. Place it for this size.
        md_helper::fit(self);
        self.start_header_column_watch();
        self.start_index_width_watch();
        self.park_open_previews();
        self.settle_width_motion(WidthMotion::Resize, true);
        let pane = self.clone();
        // The next idle still runs during a drag. Wait until the size stays still.
        glib::timeout_add_local(Duration::from_millis(RESIZE_SETTLE_MS), move || {
            if pane.resize_settle_gen.get() != gen {
                return glib::ControlFlow::Break;
            }
            pane.resize_drag.set(false);
            let pane = pane.clone();
            // Let the new size paint, then reflow the source views and the
            // parked preview blocks.
            glib::idle_add_local_once(move || {
                if pane.resize_settle_gen.get() != gen || pane.resize_drag.get() {
                    return;
                }
                pane.settle_width_motion(WidthMotion::Resize, false);
                if duo_header_follows_split(pane.duo_header.get(), true) {
                    pane.header_row.queue_allocate();
                }
                pane.reveal_parked_previews();
            });
            glib::ControlFlow::Break
        });
    }

    fn park_open_previews(&self) {
        park_preview_window(&self.md_nav.md_scroll, &self.md_box);
        park_preview_window(&self.compare_left_md_scroll, &self.compare_left_md_box);
        park_preview_window(&self.compare_right_md_scroll, &self.compare_right_md_box);
    }

    fn reveal_parked_previews(&self) {
        let gen = self.resize_settle_gen.get();
        let pane = self.clone();
        glib::idle_add_local(move || {
            if pane.resize_settle_gen.get() != gen || pane.resize_drag.get() {
                return glib::ControlFlow::Break;
            }
            let more = release_preview_chunk(&pane.md_box)
                || release_preview_chunk(&pane.compare_left_md_box)
                || release_preview_chunk(&pane.compare_right_md_box);
            if more {
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        });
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

    pub(crate) fn queue_compare_scroll(
        &self,
        left_editor: u32,
        left_viewer: u32,
        right_editor: u32,
        right_viewer: u32,
    ) {
        self.pending_compare_scroll.set(Some(CompareScrollPlace {
            left_editor,
            left_viewer,
            right_editor,
            right_viewer,
        }));
    }

    fn apply_pending_compare_scroll(&self) {
        let Some(place) = self.pending_compare_scroll.take() else {
            return;
        };
        if place.left_editor == 0
            && place.left_viewer == 0
            && place.right_editor == 0
            && place.right_viewer == 0
        {
            return;
        }
        schedule_scrolled_place(self.compare_left_scroll.clone(), place.left_editor);
        schedule_scrolled_place(self.compare_left_md_scroll.clone(), place.left_viewer);
        schedule_scrolled_place(self.compare_right_scroll.clone(), place.right_editor);
        schedule_scrolled_place(self.compare_right_md_scroll.clone(), place.right_viewer);
    }

    pub(crate) fn focus_open_document(&self) -> bool {
        if self.repo_search_showing() {
            return false;
        }
        if self.compare_showing() {
            let right = self.compare_focus_right.get();
            let view = if right {
                &self.compare_right_view
            } else {
                &self.compare_left_view
            };
            let preview = if right {
                &self.compare_right_md_scroll
            } else {
                &self.compare_left_md_scroll
            };
            return view.grab_focus() || preview.grab_focus();
        }
        if self.work_page_showing() {
            return self.view.grab_focus() || self.md_nav.md_scroll.grab_focus();
        }
        false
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
        if self.compare_showing() {
            if mode == MdViewMode::Split {
                return;
            }
            self.set_compare_pane_mode(self.compare_focus_right.get(), mode);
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
        !self.compare_showing()
            && file_nav_chrome_shown(
                !self.header_path.borrow().is_empty(),
                self.markdown_nav_preview_on_screen(),
            )
    }

    /// Keyboard and header hops. Markdown Editor does not use them.
    /// Tests lock this rule. The release hop path does not call it.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn file_nav_actions(&self) -> bool {
        !self.compare_showing()
            && file_nav_actions_allowed(
                !self.header_path.borrow().is_empty(),
                self.markdown_editor_shown(),
            )
    }

    /// Mouse Back and Forward on the single document, including Editor.
    /// Two files use the half under the pointer instead.
    #[must_use]
    fn single_file_mouse_nav(&self, forward: bool) -> bool {
        if self.compare_showing() || !file_nav_mouse_allowed(!self.header_path.borrow().is_empty())
        {
            return false;
        }
        if forward {
            self.peek_file_nav_forward().is_some()
        } else {
            self.peek_file_nav().is_some()
        }
    }

    pub(crate) fn connect_compare_nav(&self, f: impl Fn(bool, bool) + 'static) {
        *self.on_compare_nav.borrow_mut() = Some(Rc::new(f));
    }

    #[must_use]
    pub(crate) fn nav_walk_active(&self) -> bool {
        self.nav_walk.get()
    }

    /// Text already on screen for this path. Skips a second disk read.
    #[must_use]
    pub(crate) fn compare_text_if_current(&self, rel: &Path, right: bool) -> Option<String> {
        if self.compare_open_pending.get() {
            return None;
        }
        let (left, existing) = self.compare_paths()?;
        let current = if right { existing } else { left };
        if current.as_path() != rel {
            return None;
        }
        let buf = if right {
            &self.compare_right_buf
        } else {
            &self.compare_left_buf
        };
        let text = buf
            .text(&buf.start_iter(), &buf.end_iter(), false)
            .to_string();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }

    /// The one open file, already in the editor. Not a disk read.
    #[must_use]
    pub(crate) fn open_text_if_current(&self, rel: &Path) -> Option<String> {
        if self.compare_showing() || self.editor_phase_loading() {
            return None;
        }
        if self.current_rel.borrow().as_deref() != Some(rel) {
            return None;
        }
        let text = self.buffer_text();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }

    /// Text already in a compare column for `rel`. `bool` is the right column.
    #[must_use]
    pub(crate) fn compare_memory(&self, rel: &Path) -> Option<(String, bool)> {
        let (left, right) = self.compare_paths()?;
        let (buf, right) = if left.as_path() == rel {
            (&self.compare_left_buf, false)
        } else if right.as_path() == rel {
            (&self.compare_right_buf, true)
        } else {
            return None;
        };
        let text = buf
            .text(&buf.start_iter(), &buf.end_iter(), false)
            .to_string();
        if text.is_empty() {
            None
        } else {
            Some((text, right))
        }
    }

    #[must_use]
    pub(crate) fn skip_compare_left_stream(&self) -> bool {
        self.compare_skip_left_stream.get()
    }

    #[must_use]
    pub(crate) fn skip_compare_right_stream(&self) -> bool {
        self.compare_skip_right_stream.get()
    }

    pub(crate) fn push_compare_file_nav(&self, right: bool, to: &Path) {
        let Some((left, existing)) = self.compare_paths() else {
            return;
        };
        let rel = if right { existing } else { left };
        let (editor_scroll, viewer_scroll) = self.capture_compare_scroll(right);
        let hist = if right {
            &self.compare_right_file_nav
        } else {
            &self.compare_left_file_nav
        };
        file_nav_push(
            &mut hist.borrow_mut(),
            FileNavEntry {
                rel,
                editor_scroll,
                viewer_scroll,
            },
            to,
        );
        self.publish_nav_dirs();
    }

    #[must_use]
    pub(crate) fn peek_compare_file_nav(&self, right: bool, forward: bool) -> Option<FileNavEntry> {
        let hist = if right {
            self.compare_right_file_nav.borrow()
        } else {
            self.compare_left_file_nav.borrow()
        };
        if forward {
            hist.forward.last().cloned()
        } else {
            hist.back.last().cloned()
        }
    }

    pub(crate) fn pop_compare_file_nav(&self, right: bool, forward: bool) -> Option<FileNavEntry> {
        let hist = if right {
            &self.compare_right_file_nav
        } else {
            &self.compare_left_file_nav
        };
        let mut hist = hist.borrow_mut();
        let entry = if forward {
            file_nav_forward(&mut hist)
        } else {
            file_nav_back(&mut hist)
        };
        drop(hist);
        self.publish_nav_dirs();
        entry
    }

    pub(crate) fn note_compare_file_nav(&self, right: bool, forward: bool, entry: FileNavEntry) {
        let hist = if right {
            &self.compare_right_file_nav
        } else {
            &self.compare_left_file_nav
        };
        let mut hist = hist.borrow_mut();
        if forward {
            file_nav_note_forward(&mut hist, entry);
        } else {
            file_nav_note_back(&mut hist, entry);
        }
        drop(hist);
        self.publish_nav_dirs();
    }

    pub(crate) fn capture_compare_scroll(&self, right: bool) -> (u32, u32) {
        if right {
            (
                scrolled_place(&self.compare_right_scroll),
                scrolled_place(&self.compare_right_md_scroll),
            )
        } else {
            (
                scrolled_place(&self.compare_left_scroll),
                scrolled_place(&self.compare_left_md_scroll),
            )
        }
    }

    pub(crate) fn place_compare_scroll(&self, right: bool, editor_scroll: u32, viewer_scroll: u32) {
        if right {
            apply_scrolled_place(&self.compare_right_scroll, editor_scroll);
            apply_scrolled_place(&self.compare_right_md_scroll, viewer_scroll);
        } else {
            apply_scrolled_place(&self.compare_left_scroll, editor_scroll);
            apply_scrolled_place(&self.compare_left_md_scroll, viewer_scroll);
        }
    }

    fn sync_file_nav(&self) {
        if self.repo_search_showing() {
            return;
        }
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
        self.publish_nav_dirs();
        self.conceal_file_bar_for_search();
    }

    fn nav_dirs_enabled(&self) -> (bool, bool) {
        if self.compare_showing() {
            let right = self.compare_focus_right.get();
            (
                self.peek_compare_file_nav(right, false).is_some(),
                self.peek_compare_file_nav(right, true).is_some(),
            )
        } else {
            (
                self.peek_file_nav().is_some(),
                self.peek_file_nav_forward().is_some(),
            )
        }
    }

    fn publish_nav_dirs(&self) {
        let (back, forward) = self.nav_dirs_enabled();
        let hook = self.on_nav_dirs.borrow().clone();
        if let Some(hook) = hook {
            hook(back, forward);
        }
    }

    pub(crate) fn connect_nav_dirs(&self, f: impl Fn(bool, bool) + 'static) {
        *self.on_nav_dirs.borrow_mut() = Some(Rc::new(f));
        self.publish_nav_dirs();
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
        self.conceal_file_bar_for_search();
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

    pub(crate) fn set_git_excludes_reader(
        &self,
        read: Rc<dyn Fn() -> Option<crate::worktree::ignore::GlobalIgnoreFile>>,
    ) {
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
    pub(crate) fn show_undo_toast_for_test(&self, stopped: usize, started: usize) {
        self.gitignore.show_undo_toast_for_test(stopped, started);
    }

    #[cfg(test)]
    pub(crate) fn dismiss_undo_toast_for_test(&self) {
        self.gitignore.dismiss_undo_toast_for_test();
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
    pub(crate) fn tracking_sync_plan(&self) -> Option<crate::worktree::tracking_sync::Plan> {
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
        buffer_string(&self.live())
    }

    /// Replace the open buffer so a test can save it through `save_editor_file`.
    #[cfg(test)]
    pub(crate) fn set_buffer_text_for_test(&self, text: &str) {
        self.live().set_text(text);
    }

    /// Text in one compare column. `right` selects the right pane.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn compare_side_text_for_test(&self, right: bool) -> String {
        let buf = if right {
            &self.compare_right_buf
        } else {
            &self.compare_left_buf
        };
        buf.text(&buf.start_iter(), &buf.end_iter(), true)
            .to_string()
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
        if !self.view.is_editable() {
            return;
        }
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
        if !self.view.is_editable() {
            return;
        }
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
        self.abort_all_streams();
        self.cancel_autosave();
        self.cancel_undo_flush();
        self.undo_files.borrow_mut().clear();
        self.undo_dropped.borrow_mut().clear();
        if let Some(root) = self.edited_root.borrow().clone() {
            let _ = crate::worktree::undo::store_undo(&root, &std::collections::BTreeMap::new());
        }
        self.original.replace(None);
        self.detach_to_scratch();
        {
            let scratch = self.scratch.clone();
            scratch.begin_irreversible_action();
            scratch.set_text("");
            scratch.end_irreversible_action();
        }
        // A pending slide would open the next file. Close discards that.
        self.compare_exit.borrow_mut().take();
        self.clear_compare_page();
        self.current_rel.borrow_mut().take();
        self.sync_undo_redo();
        // Close drops the worktree lock even when a path or compare page
        // is still set. Those leftovers must not keep the previous directory.
        self.buffer_lease.borrow_mut().take();
    }

    pub(crate) fn release_buffer_lease_if_empty(&self) {
        if self.current_rel.borrow().is_none()
            && self.undo_files.borrow().is_empty()
            && !self.compare_showing()
        {
            self.buffer_lease.borrow_mut().take();
        }
    }

    pub(crate) fn close_saved_buffers_for_source_update(&self) -> Result<(), String> {
        if self.compare_showing() {
            return Err("Close the Files comparison before replacing from source.".into());
        }
        if self.is_dirty()
            || self.undo_files.borrow().values().any(|entry| {
                entry.user_edit_during_load
                    || entry
                        .buf
                        .text(&entry.buf.start_iter(), &entry.buf.end_iter(), true)
                        .as_str()
                        != entry.original
            })
        {
            return Err("Save all edited Files buffers before replacing from source.".into());
        }
        self.abort_all_streams();
        self.cancel_autosave();
        self.cancel_undo_flush();
        self.undo_files.borrow_mut().clear();
        self.undo_dropped.borrow_mut().clear();
        self.detach_to_scratch();
        self.current_rel.borrow_mut().take();
        self.show_none("Source update", "Open a file again after the update.");
        self.release_buffer_lease_if_empty();
        Ok(())
    }

    pub(crate) fn acquire_buffer_lease(&self, workdir: Option<&Path>) -> bool {
        let Some(workdir) = workdir else {
            return true;
        };
        let result = {
            let existing = self.buffer_lease.borrow();
            // verify only checks the directory this lease already holds.
            // A different directory takes its own shared lock.
            if let Some(lease) = existing.as_ref().filter(|lease| lease.same_path(workdir)) {
                lease.verify(workdir)
            } else {
                drop(existing);
                crate::git::WorktreeBufferLease::shared(workdir).map(|lease| {
                    self.buffer_lease.borrow_mut().replace(lease);
                })
            }
        };
        if let Err(error) = result {
            let message = format!("Cannot safely coordinate the editor with repair: {error}");
            let hook = self.on_stream_toast.borrow().clone();
            if let Some(hook) = hook {
                hook(message, true);
            } else {
                eprintln!("{message}");
            }
            return false;
        }
        true
    }

    /// Forget one deleted worktree path and any buffer stored under it.
    /// The open file is gone. Clear that path without dropping undo for other files.
    pub(crate) fn close_missing_open_file(&self, rel: &Path) {
        if self.current_rel.borrow().as_deref() != Some(rel) {
            return;
        }
        self.cancel_autosave();
        self.hide_find();
        self.clear_buffer();
        self.set_path_header("", None);
        self.current_rel.borrow_mut().take();
        self.sync_gitignore_button(None);
        self.pages.set_visible_child_name("none");
        self.sync_undo_redo();
        self.release_buffer_lease_if_empty();
    }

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
        if self.compare_editors_dirty() {
            return true;
        }
        if self.load_is_clean_partial() {
            return false;
        }
        match self.original.borrow().as_ref() {
            Some(orig) => buffer_dirty(orig, &self.buffer_text()),
            None => false,
        }
    }

    /// One Editor pane's text, path, and the mtime captured with that text.
    #[must_use]
    pub(crate) fn compare_save_pending(&self, right: bool) -> Option<ComparePaneWrite> {
        if !self.compare_pane_dirty(right) {
            return None;
        }
        let rel = self.compare_bar_rel(right)?;
        let saved = self.compare_saved(right).borrow().clone()?;
        let mtime = self.compare_mtime(right).get();
        Some(ComparePaneWrite {
            right,
            rel,
            text: self.compare_buffer_text(right),
            saved,
            mtime,
        })
    }

    /// The pane was written. The baseline becomes `text`, and that path's undo entry matches.
    pub(crate) fn note_compare_written(&self, right: bool, text: &str, mtime: Option<SystemTime>) {
        self.compare_saved(right).replace(Some(text.to_string()));
        self.compare_mtime(right).set(mtime);
        if let Some(rel) = self.compare_bar_rel(right) {
            self.stamp_undo_saved(&rel, text, mtime);
        }
        self.sync_dirty();
    }

    /// Unsaved typing in one compare pane. The other pane does not count.
    #[must_use]
    pub(crate) fn compare_side_unsaved(&self, right: bool) -> bool {
        self.compare_pane_dirty(right)
    }

    /// Text in one compare pane.
    #[must_use]
    pub(crate) fn compare_side_text(&self, right: bool) -> String {
        self.compare_buffer_text(right)
    }

    /// Last saved text for one compare pane.
    #[must_use]
    pub(crate) fn compare_saved_text(&self, right: bool) -> Option<String> {
        let saved = self.compare_saved(right);
        saved.borrow().clone()
    }

    /// Replace one clean compare pane with bytes from outside this editor.
    pub(crate) fn adopt_compare_disk(&self, right: bool, text: &str, mtime: Option<SystemTime>) {
        let buf = if right {
            self.compare_right_buf.clone()
        } else {
            self.compare_left_buf.clone()
        };
        self.compare_applying.set(true);
        buf.begin_irreversible_action();
        buf.set_text(text);
        buf.end_irreversible_action();
        self.compare_applying.set(false);
        self.compare_saved(right).replace(Some(text.to_string()));
        self.compare_mtime(right).set(mtime);
        if let Some(rel) = self.compare_bar_rel(right) {
            self.stamp_undo_saved(&rel, text, mtime);
        }
        self.apply_compare_side(right);
        self.cancel_autosave();
        self.sync_dirty();
    }

    /// A clean path whose stored mtime is not the file's mtime should be read again.
    #[must_use]
    pub(crate) fn clean_path_mtime_moved(&self, rel: &Path, disk_mtime: SystemTime) -> bool {
        if self.path_unsaved(rel) {
            return false;
        }
        self.path_stored_mtime(rel)
            .is_some_and(|stored| stored != disk_mtime)
    }

    /// The next write of this compare pane may replace an outside edit.
    pub(crate) fn allow_compare_stale(&self, right: bool) {
        self.compare_stale_overwrite.set(Some(right));
    }

    #[must_use]
    pub(crate) fn take_compare_stale(&self, right: bool) -> bool {
        if self.compare_stale_overwrite.get() == Some(right) {
            self.compare_stale_overwrite.set(None);
            true
        } else {
            false
        }
    }

    /// Reload / Write targets this compare pane.
    pub(crate) fn arm_disk_choice_compare(&self, right: bool) {
        self.disk_choice_compare.set(true);
        self.disk_choice_right.set(right);
    }

    pub(crate) fn clear_disk_choice_compare(&self) {
        self.disk_choice_compare.set(false);
    }

    /// `Some(right)` when the open Reload / Write choice is a compare pane.
    #[must_use]
    pub(crate) fn peek_disk_choice_compare(&self) -> Option<bool> {
        if self.disk_choice_compare.get() {
            Some(self.disk_choice_right.get())
        } else {
            None
        }
    }

    /// Take the compare-pane choice. `None` is the single open file.
    #[must_use]
    pub(crate) fn take_disk_choice_compare(&self) -> Option<bool> {
        let choice = self.peek_disk_choice_compare();
        self.clear_disk_choice_compare();
        choice
    }

    fn path_unsaved(&self, rel: &Path) -> bool {
        if self.compare_showing() {
            if let Some((left, right)) = self.compare_paths() {
                if left == rel {
                    return self.compare_pane_dirty(false);
                }
                if right == rel {
                    return self.compare_pane_dirty(true);
                }
            }
        }
        let found = {
            let map = self.undo_files.borrow();
            map.get(rel)
                .map(|entry| (entry.buf.clone(), entry.original.clone()))
        };
        let Some((buf, original)) = found else {
            return false;
        };
        let text = buf
            .text(&buf.start_iter(), &buf.end_iter(), true)
            .to_string();
        text != original
    }

    fn path_stored_mtime(&self, rel: &Path) -> Option<SystemTime> {
        let from_undo = {
            let map = self.undo_files.borrow();
            map.get(rel).and_then(|entry| entry.mtime)
        };
        if from_undo.is_some() {
            return from_undo;
        }
        let (left, right) = self.compare_paths()?;
        if left == rel {
            self.compare_left_mtime.get()
        } else if right == rel {
            self.compare_right_mtime.get()
        } else {
            None
        }
    }

    /// One path, one buffer. A compare save stores that path's text and mtime.
    fn stamp_undo_saved(&self, rel: &Path, text: &str, mtime: Option<SystemTime>) {
        let existing = {
            let map = self.undo_files.borrow();
            map.get(rel).map(|entry| entry.buf.clone())
        };
        let Some(buf) = existing else {
            self.insert_undo_saved(rel, text, mtime);
            return;
        };
        let current = buf
            .text(&buf.start_iter(), &buf.end_iter(), true)
            .to_string();
        if current != text {
            self.disk_reload.set(true);
            buf.begin_irreversible_action();
            buf.set_text(text);
            buf.end_irreversible_action();
            self.disk_reload.set(false);
        }
        let mut map = self.undo_files.borrow_mut();
        let Some(entry) = map.get_mut(rel) else {
            return;
        };
        if current != text {
            entry.floor = text.to_string();
            entry.undo.clear();
            entry.redo.clear();
        }
        entry.original = text.to_string();
        entry.captured.clone_from(&entry.original);
        if mtime.is_some() {
            entry.mtime = mtime;
        }
    }

    fn insert_undo_saved(&self, rel: &Path, text: &str, mtime: Option<SystemTime>) {
        let buf = sourceview5::Buffer::builder().enable_undo(true).build();
        self.disk_reload.set(true);
        buf.begin_irreversible_action();
        buf.set_text(text);
        buf.end_irreversible_action();
        self.disk_reload.set(false);
        self.undo_files.borrow_mut().insert(
            rel.to_path_buf(),
            FileUndo {
                buf: buf.clone(),
                floor: text.to_string(),
                original: text.to_string(),
                mtime,
                captured: text.to_string(),
                undo: Vec::new(),
                redo: Vec::new(),
                load: stream_load::LoadPhase::Complete,
                user_edit_during_load: false,
                seen: undo_seen_tick(),
            },
        );
        self.watch_file_buffer(rel, &buf);
        self.evict_idle_undo_files();
    }

    fn stamp_undo_mtime(&self, rel: &Path, mtime: SystemTime) {
        let mut map = self.undo_files.borrow_mut();
        let Some(entry) = map.get_mut(rel) else {
            return;
        };
        entry.mtime = Some(mtime);
    }

    /// The compare pane saw the same bytes with a new stamp.
    pub(crate) fn note_compare_disk_same(&self, right: bool, mtime: SystemTime) {
        self.compare_mtime(right).set(Some(mtime));
        if let Some(rel) = self.compare_bar_rel(right) {
            self.stamp_undo_mtime(&rel, mtime);
        }
    }

    fn compare_editors_dirty(&self) -> bool {
        self.compare_pane_dirty(false) || self.compare_pane_dirty(true)
    }

    fn compare_pane_dirty(&self, right: bool) -> bool {
        if !self.compare_pane_accepts_edits(right) {
            return false;
        }
        let saved = self.compare_saved(right).borrow().clone();
        let Some(saved) = saved else {
            return false;
        };
        buffer_dirty(&saved, &self.compare_buffer_text(right))
    }

    /// Non-markdown panes edit in place. A Markdown pane edits only in Editor.
    fn compare_pane_accepts_edits(&self, right: bool) -> bool {
        if !self.compare_showing() {
            return false;
        }
        let Some(rel) = self.compare_bar_rel(right) else {
            return false;
        };
        let mode = if right {
            self.compare_right_mode.get()
        } else {
            self.compare_left_mode.get()
        };
        !paths::is_markdown_path(&rel) || mode == MdViewMode::Editor
    }

    fn compare_buffer_text(&self, right: bool) -> String {
        let buf = if right {
            &self.compare_right_buf
        } else {
            &self.compare_left_buf
        };
        buf.text(&buf.start_iter(), &buf.end_iter(), true)
            .to_string()
    }

    fn compare_saved(&self, right: bool) -> &Rc<RefCell<Option<String>>> {
        if right {
            &self.compare_right_saved
        } else {
            &self.compare_left_saved
        }
    }

    fn compare_mtime(&self, right: bool) -> &Rc<Cell<Option<SystemTime>>> {
        if right {
            &self.compare_right_mtime
        } else {
            &self.compare_left_mtime
        }
    }

    fn capture_compare_baseline(&self, right: bool) {
        if !self.compare_pane_accepts_edits(right) {
            self.compare_saved(right).replace(None);
            self.compare_mtime(right).set(None);
            return;
        }
        let text = self.compare_buffer_text(right);
        self.compare_saved(right).replace(Some(text));
        self.stamp_compare_mtime(right);
    }

    fn stamp_compare_mtime(&self, right: bool) {
        let root = self.md_workdir.borrow().clone();
        let rel = self.compare_bar_rel(right);
        let (Some(root), Some(rel)) = (root, rel) else {
            return;
        };
        let Ok(abs) = crate::workdir::jail_abs(&root, &rel) else {
            return;
        };
        let Ok(meta) = std::fs::symlink_metadata(abs) else {
            return;
        };
        if meta.is_dir() {
            return;
        }
        if let Ok(mtime) = meta.modified() {
            self.compare_mtime(right).set(Some(mtime));
        }
    }

    fn clear_compare_baselines(&self) {
        self.compare_left_saved.replace(None);
        self.compare_right_saved.replace(None);
        self.compare_left_mtime.set(None);
        self.compare_right_mtime.set(None);
    }

    fn on_compare_buffer_changed(&self, right: bool) {
        if self.compare_applying.get() || self.compare_open_pending.get() {
            return;
        }
        self.refill_compare_preview(right);
        if self.compare_side_streaming(right) || !self.compare_pane_accepts_edits(right) {
            return;
        }
        self.note_typing();
        self.sync_dirty_while_typing();
        self.arm_autosave();
    }

    /// A markdown pane shows the buffer it has now, not the last paint.
    fn refill_compare_preview(&self, right: bool) {
        let Some(rel) = self.compare_bar_rel(right) else {
            return;
        };
        if !paths::is_markdown_path(&rel) {
            return;
        }
        let mode = if right {
            self.compare_right_mode.get()
        } else {
            self.compare_left_mode.get()
        };
        if mode == MdViewMode::Editor {
            return;
        }
        self.apply_compare_side(right);
    }

    fn watch_compare_buffers(&self) {
        self.watch_compare_buffer(false);
        self.watch_compare_buffer(true);
    }

    fn watch_compare_buffer(&self, right: bool) {
        let pane = self.clone();
        let buf = if right {
            self.compare_right_buf.clone()
        } else {
            self.compare_left_buf.clone()
        };
        buf.connect_changed(move |_| pane.on_compare_buffer_changed(right));
    }

    pub(crate) fn connect_dirty_changed(&self, f: impl Fn(bool) + 'static) {
        *self.on_dirty.borrow_mut() = Some(Rc::new(f));
    }

    pub(crate) fn connect_undo_changed(&self, f: impl Fn(bool, bool) + 'static) {
        *self.on_undo.borrow_mut() = Some(Rc::new(f));
    }

    pub(crate) fn connect_expand_dir(&self, f: impl Fn(&Path) + 'static) {
        let open: Rc<dyn Fn(&Path)> = Rc::new(f);
        *self.md_nav.on_expand_dir.borrow_mut() = Some(Rc::clone(&open));
        *self.compare_left_md_nav.on_expand_dir.borrow_mut() = Some(Rc::clone(&open));
        *self.compare_right_md_nav.on_expand_dir.borrow_mut() = Some(open);
    }

    /// Right-click on the Markdown Map. A selection is the label. Otherwise the heading is.
    fn insert_heading_link(&self, line: u32, heading: &str) {
        if !self.view.is_editable() {
            return;
        }
        let rel = self.current_rel.borrow().clone();
        if !rel.as_deref().is_some_and(paths::is_markdown_path) {
            return;
        }
        let buf = self.view.buffer();
        let full = buf
            .text(&buf.start_iter(), &buf.end_iter(), true)
            .to_string();
        let entries = md_index::entries_from_markdown(&full);
        let pairs: Vec<(u32, &str)> = entries
            .iter()
            .map(|entry| (entry.line, entry.text.as_str()))
            .collect();
        let Some(slug) = crate::markdown::links::slug_for_heading(&pairs, line) else {
            return;
        };
        let label = selection_label(&buf).unwrap_or_else(|| heading.to_string());
        insert_user_text(
            &self.view,
            &crate::markdown::links::in_file_link(&label, &slug),
        );
    }

    fn bind_markdown_link_drop(&self) {
        let drop = gtk::DropTarget::new(glib::Type::INVALID, gtk::gdk::DragAction::COPY);
        drop.set_types(&[gtk::gdk::FileList::static_type(), glib::types::Type::STRING]);
        drop.set_preload(true);
        let pane = self.clone();
        drop.connect_drop(move |_, value, x, y| pane.insert_dropped_link(value, x, y));
        self.view.add_controller(drop);
    }

    fn insert_dropped_link(&self, value: &glib::Value, x: f64, y: f64) -> bool {
        if !self.view.is_editable() {
            return false;
        }
        let from = self.current_rel.borrow().clone();
        let Some(from) = from else {
            return false;
        };
        if !paths::is_markdown_path(&from) {
            return false;
        }
        let root = self.md_workdir.borrow().clone();
        let Some(root) = root else {
            return false;
        };
        let Some(src) = first_drop_path(value) else {
            return false;
        };
        let picture = preview_picture_file(&src);
        if let Some(rel) = crate::markdown::links::repo_link(&root, &from, &src) {
            if crate::markdown::links::leaves_repository(&root, &from, &rel) {
                return true;
            }
            place_drop_caret(&self.view, x, y);
            if picture {
                insert_chosen_picture(&self.view, &root, &from, &src, None);
            } else {
                let name = src
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("link");
                insert_user_text(
                    &self.view,
                    &crate::markdown::links::markdown_link(name, &rel),
                );
            }
            return true;
        }
        if picture {
            return true;
        }
        place_drop_caret(&self.view, x, y);
        self.ask_outside_link(src, root, from);
        true
    }

    fn ask_outside_link(&self, src: PathBuf, root: PathBuf, from: PathBuf) {
        let Some(window) = self
            .view
            .root()
            .and_then(|root| root.downcast::<gtk::Window>().ok())
        else {
            return;
        };
        let dialog = adw::AlertDialog::builder()
            .heading("This link may break")
            .body("This file is outside the repository. The link may break if the repository is moved or shared.")
            .build();
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("full", "Keep full path");
        dialog.add_response("copy", "Copy into repository");
        dialog.set_response_appearance("copy", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("copy"));
        let pane = self.clone();
        dialog.connect_response(None, move |_, response| {
            if response == "full" {
                let name = src
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("link");
                let text = crate::markdown::links::markdown_link(name, &src.display().to_string());
                insert_user_text(&pane.view, &text);
                return;
            }
            if response != "copy" {
                return;
            }
            let Some(copied) = copy_into_import(&root, &src) else {
                return;
            };
            let Some(rel) = crate::markdown::links::repo_link(&root, &from, &copied) else {
                return;
            };
            if crate::markdown::links::leaves_repository(&root, &from, &rel) {
                return;
            }
            let name = copied
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("link");
            insert_user_text(
                &pane.view,
                &crate::markdown::links::markdown_link(name, &rel),
            );
        });
        dialog.present(Some(&window));
    }

    /// Ctrl+click. `clicked_right` is the half under the pointer. One file uses false.
    pub(crate) fn connect_open_other(&self, f: impl Fn(bool, &Path, Option<&str>) + 'static) {
        let hook: Rc<dyn Fn(bool, &Path, Option<&str>)> = Rc::new(f);
        self.bind_open_other(&self.md_nav, false, Rc::clone(&hook));
        self.bind_open_other(&self.compare_left_md_nav, false, Rc::clone(&hook));
        self.bind_open_other(&self.compare_right_md_nav, true, hook);
    }

    fn bind_open_other(
        &self,
        nav: &MdPreviewNav,
        clicked_right: bool,
        hook: Rc<dyn Fn(bool, &Path, Option<&str>)>,
    ) {
        *nav.on_open_other.borrow_mut() = Some(Rc::new(move |rel, fragment| {
            hook(clicked_right, rel, fragment);
        }));
    }

    /// Remember a heading for the half that is about to open. The fill scrolls.
    pub(crate) fn note_compare_fragment(&self, right: bool, slug: Option<&str>) {
        let nav = if right {
            &self.compare_right_md_nav
        } else {
            &self.compare_left_md_nav
        };
        nav.pending_fragment
            .replace(slug.filter(|text| !text.is_empty()).map(str::to_string));
    }

    /// Scroll a half that already shows this document. Does not replace the file.
    pub(crate) fn scroll_compare_fragment(&self, right: bool, slug: Option<&str>) {
        let Some(slug) = slug.filter(|text| !text.is_empty()) else {
            return;
        };
        let nav = if right {
            &self.compare_right_md_nav
        } else {
            &self.compare_left_md_nav
        };
        if md_jump_fragment(nav, slug) {
            nav.pending_fragment.replace(None);
        } else {
            nav.pending_fragment.replace(Some(slug.to_string()));
        }
        self.scroll_compare_editor_fragment(right, slug);
    }

    fn scroll_compare_editor_fragment(&self, right: bool, slug: &str) {
        let (buf, view) = if right {
            (&self.compare_right_buf, &self.compare_right_view)
        } else {
            (&self.compare_left_buf, &self.compare_left_view)
        };
        let full = buf
            .text(&buf.start_iter(), &buf.end_iter(), true)
            .to_string();
        let entries = md_index::entries_from_markdown(&full);
        let mut seen = HashMap::new();
        for entry in entries {
            let got =
                markdown::unique_heading_slug(&markdown::heading_slug(&entry.text), &mut seen);
            if !got.eq_ignore_ascii_case(slug) {
                continue;
            }
            let Some(line) = i32::try_from(entry.line)
                .ok()
                .and_then(|line| line.checked_sub(1))
            else {
                return;
            };
            let Some(mut iter) = buf.iter_at_line(line) else {
                return;
            };
            let _ = view.scroll_to_iter(&mut iter, 0.1, true, 0.0, 0.0);
            return;
        }
    }

    pub(crate) fn connect_open_path(&self, f: impl Fn(&Path, Option<&str>) + 'static) {
        let open: Rc<dyn Fn(&Path, Option<&str>)> = Rc::new(f);
        *self.md_nav.on_open_path.borrow_mut() = Some(Rc::clone(&open));
        self.bind_compare_link(false, Rc::clone(&open));
        self.bind_compare_link(true, open);
    }

    /// A Markdown link in one half. Same file jumps. Another file replaces that half.
    /// Ctrl+click uses [`Self::connect_open_other`] and the other half.
    fn bind_compare_link(&self, right: bool, fallback: Rc<dyn Fn(&Path, Option<&str>)>) {
        let pane = self.clone();
        let nav = if right {
            self.compare_right_md_nav.clone()
        } else {
            self.compare_left_md_nav.clone()
        };
        let jumped = nav.clone();
        *nav.on_open_path.borrow_mut() =
            Some(Rc::new(move |rel, fragment| {
                if !pane.compare_showing() {
                    fallback(rel, fragment);
                    return;
                }
                let slug = fragment.filter(|text| !text.is_empty()).map(str::to_string);
                jumped.pending_fragment.replace(slug);
                let same = pane.compare_paths().is_some_and(|(left, existing)| {
                    if right {
                        existing == rel
                    } else {
                        left == rel
                    }
                });
                if same {
                    let pending = jumped.pending_fragment.borrow().clone();
                    if let Some(pending) = pending {
                        if md_preview::md_jump_fragment(&jumped, &pending) {
                            jumped.pending_fragment.replace(None);
                        }
                    }
                    return;
                }
                let hook = pane.on_duo_pick.borrow().clone();
                if let Some(hook) = hook {
                    hook(right, rel);
                } else {
                    fallback(rel, fragment);
                }
            }));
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

    /// The main buffer has no file. It is not something Close Repository can write.
    pub(crate) fn forget_detached_baseline(&self) {
        self.original.replace(None);
        self.sync_dirty();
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
        // The quiet-period flush can already have stored the pre-save baseline.
        // A later open compares the file with that baseline and would drop the
        // history. Write the saved baseline now.
        self.flush_undo_store();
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
        self.clear_open_anchor();
        self.open_top_gen.set(0);
        let saved = self.file_scroll.vadjustment().value();
        let saved_upper = self.file_scroll.vadjustment().upper();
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
        let gen = self.begin_reload_scroll();
        restore_editor_scroll(
            self.file_scroll.downgrade(),
            ReloadScroll {
                value: saved,
                upper_before: saved_upper,
                gen,
                reload_gen: self.reload_scroll_gen.clone(),
                open_top_gen: self.open_top_gen.clone(),
            },
        );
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

    /// A clean reused buffer was behind the bytes just read. Scroll is left to the open.
    fn adopt_reused_disk(&self, rel: &Path, text: &str) {
        self.disk_reload.set(true);
        self.clear_open_anchor();
        self.open_top_gen.set(0);
        self.original.replace(Some(text.to_string()));
        let buf = self.live();
        buf.begin_irreversible_action();
        buf.set_text(text);
        buf.end_irreversible_action();
        {
            let mut map = self.undo_files.borrow_mut();
            if let Some(entry) = map.get_mut(rel) {
                entry.floor = text.to_string();
                entry.original = text.to_string();
                entry.captured.clone_from(&entry.original);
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
    }

    /// A new file view ends a disk-reload scroll that is still running.
    /// `show_file` and `load_file_buffer` call this. Compare, empty, binary,
    /// and media replace the view through `clear_buffer`, which calls this too.
    /// The reload writes the buffer in place, so it does not come through here
    /// and does not cancel the loop it just armed.
    fn end_reload_scroll(&self) {
        self.reload_scroll_gen.set(0);
    }

    fn begin_reload_scroll(&self) -> u32 {
        let gen = self.reload_scroll_seq.get().wrapping_add(1).max(1);
        self.reload_scroll_seq.set(gen);
        self.reload_scroll_gen.set(gen);
        gen
    }

    fn scroll_editor_to(&self, value: f64) {
        self.end_reload_scroll();
        self.file_scroll.vadjustment().set_value(value);
    }

    fn schedule_editor_scroll_place(&self, place: u32) {
        self.end_reload_scroll();
        schedule_scrolled_place(self.file_scroll.clone(), place);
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

    /// Right-click **Open in split view** opens that file beside the current one.
    pub(crate) fn connect_worklist_split(&self, f: impl Fn(&str) + 'static) {
        *self.on_worklist_split.borrow_mut() = Some(Rc::new(f));
    }

    pub(crate) fn connect_edited_file(&self, f: impl Fn(&Path) + 'static) {
        *self.on_edited_file.borrow_mut() = Some(Rc::new(f));
    }

    /// A Worklist pick while two files are open. `right` is the half that opened the list.
    pub(crate) fn connect_duo_pick(&self, f: impl Fn(bool, &Path) + 'static) {
        *self.on_duo_pick.borrow_mut() = Some(Rc::new(f));
    }

    /// Files list updates 1 and 2 after the documents exchange columns.
    pub(crate) fn connect_compare_swapped(&self, f: impl Fn(PathBuf, PathBuf) + 'static) {
        *self.on_compare_swapped.borrow_mut() = Some(Rc::new(f));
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

    /// File name for the half that opened Worklist.
    fn duo_open_label(&self) -> String {
        let bar = if self.compare_focus_right.get() {
            &self.compare_right_bar
        } else {
            &self.compare_left_bar
        };
        bar.title.text().to_string()
    }

    /// The overlay bar is only mapped while the path stack shows Worklist.
    /// A duo half keeps that bar for the open list even though the header slot is hidden.
    fn sync_edited_bar_use(&self) {
        if self.repo_search_showing() {
            self.edited_bar.set_visible(false);
            self.edited_panel.set_visible(false);
            return;
        }
        let on_menu = self.path_stack.visible_child_name().as_deref() == Some("menu");
        let duo_open =
            self.duo_header.get() && (self.edited_open.get() || self.edited_panel.is_visible());
        let shown = duo_open
            || (on_menu
                && (self.edited_bar_slot.is_mapped()
                    || self
                        .menu_host
                        .borrow()
                        .as_ref()
                        .is_some_and(|host| !host.is_mapped())));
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

    /// Worklist can open, so Ctrl+E stays live when Versions is closed.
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
        let anchor = if self.duo_header.get() {
            let btn = if self.compare_focus_right.get() {
                self.compare_right_bar.name_btn.clone()
            } else {
                self.compare_left_bar.name_btn.clone()
            };
            btn.compute_bounds(&host)
        } else {
            None
        };
        let Some(bounds) = anchor.or_else(|| {
            self.edited_bar_slot
                .compute_bounds(&host)
                .or_else(|| self.path_menu.compute_bounds(&host))
        }) else {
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
        let name_w = if self.duo_header.get() {
            let btn = if self.compare_focus_right.get() {
                &self.compare_right_bar.name_btn
            } else {
                &self.compare_left_bar.name_btn
            };
            btn.width().max(btn.size_request().0)
        } else {
            slot_w
        };
        let from_w = duo_list_from_width(name_w, slot_w, self.duo_header.get());
        let bar_y = bounds.y().round() as i32;
        let bar_h = (bounds.height().round() as i32).max(1);
        self.edited_bar_rest.set(from_w);
        self.edited_bar.set_size_request(from_w, -1);
        self.present_worklist_header();
        if self.duo_header.get() {
            let label = self.duo_open_label();
            self.menu_label.set_label(&label);
            self.header.set_label(&label);
            let btn = if self.compare_focus_right.get() {
                &self.compare_right_bar.name_btn
            } else {
                &self.compare_left_bar.name_btn
            };
            btn.set_opacity(0.0);
        }
        self.edited_open.set(true);
        self.sync_edited_bar_use();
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
        if self.compare_swap_running() {
            return;
        }
        let duo = self.duo_header.get();
        let right = self.compare_focus_right.get();
        self.close_edited_menu();
        if duo {
            let hook = self.on_duo_pick.clone();
            glib::idle_add_local_once(move || {
                let pick = hook.borrow().clone();
                if let Some(pick) = pick {
                    pick(right, Path::new(&rel));
                }
            });
            return;
        }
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
        let y = crate::worktree::workdir::tree_scroll_row_into_view(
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
        self.compare_left_bar.name_btn.set_opacity(1.0);
        self.compare_right_bar.name_btn.set_opacity(1.0);
        let path = self.header_path.borrow().clone();
        if path.is_empty() && self.duo_header.get() {
            let duo = self.duo_open_label();
            if !duo.is_empty() {
                paint_header(&self.header, &self.menu_label, &duo);
            }
        } else {
            paint_header(&self.header, &self.menu_label, &path);
        }
        self.sync_path_cap();
        self.sync_header_pin();
        self.sync_edited_bar_slot();
        self.sync_undo_redo();
        self.sync_edited_bar_use();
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
        if self.md_helper.group.is_visible() {
            let (min_w, nat_w, _, _) = self
                .md_helper
                .group
                .measure(gtk::Orientation::Horizontal, -1);
            right += nat_w.max(min_w);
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
        let has_file = self.current_rel.borrow().is_some() && !self.compare_showing();
        let menu_open = self.edited_open.get() || self.edited_bar.has_css_class("file-edited-open");
        let show = worklist_header_pin_shown(has_file, menu_open, dropdown);
        self.header_pin.set_visible(show);
        self.sync_edited_bar_slot();
        if show {
            self.paint_header_pin();
        }
        self.conceal_file_bar_for_search();
    }

    fn paint_header_pin(&self) {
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
        if self.compare_showing() {
            let right = self.compare_focus_right.get();
            return self
                .compare_bar_rel(right)
                .as_ref()
                .and_then(|path| path.to_str().map(str::to_owned));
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
        let current = self.current_rel.borrow().clone();
        let compared = self.compare_paths();
        let left = compared.map(|(left, _)| left).or(current);
        let show_split = left
            .as_ref()
            .and_then(|path| path.to_str())
            .is_some_and(|path| path != rel);
        self.split_menu_btn.set_visible(show_split);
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
        let current = if self.compare_showing() {
            let right = self.compare_focus_right.get();
            self.compare_bar_rel(right)
                .as_ref()
                .and_then(|path| path.to_str().map(str::to_owned))
        } else {
            self.current_rel
                .borrow()
                .as_ref()
                .and_then(|path| path.to_str().map(str::to_owned))
        };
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
        let duo_arrow = menu.active && CompareHeaderPlan::current().uses_shared_header();
        self.compare_left_bar.arrow.set_visible(duo_arrow);
        self.compare_right_bar.arrow.set_visible(duo_arrow);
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
            chrome::tooltip_with_shortcut("Edited-files List", "<Control>e")
        } else if menu_active {
            chrome::tooltip_with_shortcut(&path, "<Control>e")
        } else {
            path
        };
        self.menu_label.set_tooltip_text(Some(&tip));
        self.path_menu.set_tooltip_text(Some(&tip));
    }

    /// Keep the path in the viewer half, and clear of the mode cluster.
    pub(crate) fn sync_path_cap(&self) {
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
            if self.blocks_edit() {
                self.set_view_loading(true);
            } else {
                self.set_editable_view(true);
            }
            if self.single_buffer_dirty() {
                self.arm_autosave();
            }
        }
    }

    /// Remember an automatic save that ran before the file could be written.
    pub(crate) fn note_autosave_when_ready(&self) {
        self.autosave_after_load.set(true);
    }

    /// The next stale-disk refusal writes the buffer instead of stopping.
    pub(crate) fn allow_stale_overwrite(&self) {
        self.overwrite_stale_disk.set(true);
    }

    pub(crate) fn take_stale_overwrite(&self) -> bool {
        let armed = self.overwrite_stale_disk.get();
        self.overwrite_stale_disk.set(false);
        armed
    }

    /// Dirty single-file text. Compare panes stay on their own flush.
    fn single_buffer_dirty(&self) -> bool {
        if self.load_is_clean_partial() {
            return false;
        }
        self.original
            .borrow()
            .as_ref()
            .is_some_and(|orig| buffer_dirty(orig, &self.buffer_text()))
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
                crate::worktree::undo::UndoCapture::Redo
            } else {
                crate::worktree::undo::UndoCapture::Undo
            }
        } else {
            crate::worktree::undo::UndoCapture::Edit
        };
        let has_entry = {
            let files = self.undo_files.borrow();
            files.contains_key(rel)
        };
        if !has_entry {
            return;
        }
        let retained = {
            let kept = self.undo_idle_kept.borrow();
            kept.contains(rel)
        };
        if retained {
            let root = {
                let edited = self.edited_root.borrow();
                edited.clone()
            };
            let restored = root.and_then(|root| {
                let mut loaded = crate::worktree::undo::load_undo(&root);
                rel.to_str()
                    .and_then(|key| loaded.remove(key).map(|record| (record.undo, record.redo)))
            });
            if let Some((undo, redo)) = restored {
                let mut files = self.undo_files.borrow_mut();
                if let Some(entry) = files.get_mut(rel) {
                    entry.undo = undo;
                    entry.redo = redo;
                }
            }
            let mut kept = self.undo_idle_kept.borrow_mut();
            kept.remove(rel);
        }
        let changed = {
            let mut map = self.undo_files.borrow_mut();
            let Some(entry) = map.get_mut(rel) else {
                return;
            };
            crate::worktree::undo::capture_history(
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

    /// Write undo stacks now. Close uses this because the quiet timer dies with the window.
    pub(crate) fn flush_undo_now(&self) {
        self.flush_undo_store();
    }

    /// Write serializable stacks for paths that still have undo or redo steps.
    ///
    /// `false` when the edited root is missing or the write fails. Callers that
    /// drop stacks must keep them in that case.
    fn flush_undo_store(&self) -> bool {
        self.cancel_undo_flush();
        let Some(root) = self.edited_root.borrow().clone() else {
            return false;
        };
        let mut files = crate::worktree::undo::load_undo(&root);
        for rel in self.undo_dropped.borrow().iter() {
            files.remove(rel);
        }
        for (path, entry) in self.undo_files.borrow().iter() {
            let Some(rel) = path.to_str() else {
                continue;
            };
            if Self::entry_skips_flush(entry.load) {
                continue;
            }
            if entry.undo.is_empty() && entry.redo.is_empty() {
                let retained = {
                    let kept = self.undo_idle_kept.borrow();
                    kept.contains(path)
                };
                if !retained {
                    files.remove(rel);
                }
                continue;
            }
            if !crate::worktree::undo::undo_rel_ok(rel) {
                continue;
            }
            files.insert(
                rel.to_string(),
                crate::worktree::undo::FileUndoRecord {
                    floor: entry.floor.clone(),
                    original: entry.original.clone(),
                    undo: entry.undo.clone(),
                    redo: entry.redo.clone(),
                },
            );
        }
        crate::worktree::undo::store_undo(&root, &files).is_ok()
    }

    /// Write every stack, then drop undo and redo for files that are not open.
    ///
    /// The open path keeps its buffer and both stacks. A load that is still
    /// reading or has failed keeps its stacks. Other entries keep their buffer,
    /// floor, original, and captured text. Their emptied stacks stay in the
    /// undo file until the next edit of that path. A missing root or a failed
    /// write keeps every stack.
    pub(crate) fn release_unfocused_undo(&self) {
        if !self.flush_undo_store() {
            return;
        }
        let current = self.current_rel.borrow().clone();
        let mut files = self.undo_files.borrow_mut();
        let mut kept = self.undo_idle_kept.borrow_mut();
        for (path, entry) in files.iter_mut() {
            if current.as_ref().is_some_and(|open| open == path) {
                continue;
            }
            if Self::entry_skips_flush(entry.load) {
                continue;
            }
            entry.undo = Vec::new();
            entry.redo = Vec::new();
            kept.insert(path.clone());
        }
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
        if !self.compare_editors_dirty() {
            let current = self.buffer_text();
            let last = self.original.borrow().clone().unwrap_or_default();
            if autosave_skips_identical(&last, &current) {
                return;
            }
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
        self.sync_md_helper();
    }

    fn set_path_header(&self, display_path: &str, abs_tooltip: Option<&str>) {
        self.header_path.replace(display_path.to_string());
        self.header.set_tooltip_text(abs_tooltip);
        self.sync_path_tooltip(self.path_stack.visible_child_name().as_deref() == Some("menu"));
        // The bar stays up with no file. Versions is the control that hides.
        // Maximize hides it once the column is thinner than the header margins.
        self.sync_header_for_tools_cover(self.index_tools_progress.get());
        paint_header(&self.header, &self.menu_label, display_path);
        self.sync_header_pin();
        self.sync_duo_header();
    }

    fn clear_buffer(&self) {
        self.cancel_editor_stream();
        self.end_reload_scroll();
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

    /// Stop the single-file editor without removing its buffer or its scroll offset.
    fn clear_buffer_keep_place(&self) {
        self.cancel_editor_stream();
        self.end_reload_scroll();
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
        self.deliver_autosave_after_load();
        self.apply_dirty(true);
    }

    /// Arm after the load can accept a write. A still-loading guard keeps the flag.
    fn deliver_autosave_after_load(&self) {
        if !self.autosave_after_load.get() {
            return;
        }
        if !matches!(self.save_load_guard(), stream_load::SaveLoadGuard::Write) {
            return;
        }
        self.autosave_after_load.set(false);
        if !self.single_buffer_dirty() {
            return;
        }
        if self.last_edit.get().is_none() {
            self.note_typing();
        }
        self.arm_autosave();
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
        if self.editor_phase_loading() {
            return;
        }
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
        if self.repo_search_showing() {
            return;
        }
        let buf = self.live();
        let open = self.header_row.is_visible() && !self.duo_header.get();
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
        let half_ready = !self.split_half_visible()
            || self.md_helper.settled_column.get().is_some()
            || self.header_row.width() > 1
            || self.md_split.width() > 1
            || !self.md_split_layout.stack_full();
        let anchor = undo_redo_anchors_editor_half(show && self.split_half_visible()) && half_ready;
        self.undo_anchor_half.set(anchor);
        let steps = undo_redo_steps(open, self.at_document_floor(), can_undo, can_redo);
        let undo_on = steps.undo;
        let redo_on = steps.redo;
        self.md_helper.undo_show.set(show);
        let mapped = show;
        let layout = self.undo_sizer.is_visible() != (show && !anchor)
            || self.redo_sizer.is_visible() != (show && !anchor)
            || self.undo.is_visible() != mapped;
        self.undo.set_visible(mapped);
        self.undo.set_sensitive(undo_on);
        self.undo_sizer.set_visible(show && !anchor);
        self.redo.set_visible(mapped);
        self.redo.set_sensitive(redo_on);
        self.redo_sizer.set_visible(show && !anchor);
        if layout {
            self.header_row.queue_allocate();
            md_helper::fit(self);
        }
        if let Some(hook) = self.on_undo.borrow().clone() {
            hook(show && undo_on, show && redo_on);
        }
        self.conceal_file_bar_for_search();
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

    fn snapshot_open_pane(&self) -> CarriedOpen {
        let cursor = self.view.buffer().cursor_position().max(0);
        CarriedOpen {
            editor_y: self.file_scroll.vadjustment().value(),
            preview_y: self.md_nav.md_scroll.vadjustment().value(),
            cursor,
        }
    }

    /// File 1's preview scroller becomes the left column. The offset stays on it.
    fn borrow_file1_preview_scroller(&self) {
        if self.file1_preview_scroller_in_pair.get() {
            return;
        }
        swap_widget_parents(
            self.md_nav.md_scroll.upcast_ref(),
            self.compare_left_md_scroll.upcast_ref(),
        );
        self.file1_preview_scroller_in_pair.set(true);
    }

    fn restore_file1_preview_scroller(&self) {
        if !self.file1_preview_scroller_in_pair.get() {
            return;
        }
        swap_widget_parents(
            self.md_nav.md_scroll.upcast_ref(),
            self.compare_left_md_scroll.upcast_ref(),
        );
        self.file1_preview_scroller_in_pair.set(false);
    }

    fn keep_carried_left_preview(&self, text: &str) {
        self.compare_left_md_painted.replace(Some(text.to_string()));
        let mut defer = self.compare_open_defer.borrow_mut();
        defer.left.preview_from_rest = true;
        defer.left.painted = true;
        defer.left.rest.clear();
    }

    fn place_compare_cursor(&self, right: bool, offset: i32) {
        let buf = if right {
            &self.compare_right_buf
        } else {
            &self.compare_left_buf
        };
        let iter = buf.iter_at_offset(offset.max(0));
        buf.place_cursor(&iter);
    }

    /// Pull the compare preview for `rel` into the single-file preview before the pair is cleared.
    fn detach_compare_preview(&self, rel: &Path) -> Option<CarriedOpen> {
        let (left, right) = self.compare_paths()?;
        if left.as_path() == rel && self.file1_preview_scroller_in_pair.get() {
            let cursor = self.compare_left_view.buffer().cursor_position().max(0);
            // The editor scroller never left the work page. Do not copy the parked
            // compare editor's offset onto it.
            let carried = CarriedOpen {
                editor_y: self.file_scroll.vadjustment().value(),
                preview_y: self.md_nav.md_scroll.vadjustment().value(),
                cursor,
            };
            self.restore_file1_preview_scroller();
            self.carried_from_right.set(0);
            return Some(carried);
        }
        let from_right = if left.as_path() == rel {
            false
        } else if right.as_path() == rel {
            true
        } else {
            return None;
        };
        let (preview, preview_scroll, editor_scroll, view, nav) = if from_right {
            (
                &self.compare_right_md_box,
                &self.compare_right_md_scroll,
                &self.compare_right_scroll,
                &self.compare_right_view,
                &self.compare_right_md_nav,
            )
        } else {
            (
                &self.compare_left_md_box,
                &self.compare_left_md_scroll,
                &self.compare_left_scroll,
                &self.compare_left_view,
                &self.compare_left_md_nav,
            )
        };
        if from_right {
            clear_box(&self.md_box);
        }
        reparent_children(preview, &self.md_box);
        if from_right {
            copy_preview_nav(nav, &self.md_nav);
            self.carried_from_right.set(1);
        } else {
            self.carried_from_right.set(0);
        }
        let cursor = view.buffer().cursor_position().max(0);
        Some(CarriedOpen {
            editor_y: editor_scroll.vadjustment().value(),
            preview_y: preview_scroll.vadjustment().value(),
            cursor,
        })
    }

    fn clear_markdown_widgets(&self) {
        if self.preserve_main_preview.get() {
            return;
        }
        release_markdown_column(&self.md_nav, &self.md_painted);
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
        self.sync_md_helper();
        self.conceal_file_bar_for_search();
    }

    fn sync_md_helper(&self) {
        md_helper::sync(self);
    }

    fn show_work_page(&self, md: bool) {
        self.present_preview_page("work");
        self.set_md_mode_chrome(md);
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
        self.covered_page_is("compare")
    }

    pub(crate) fn release_repository_markdown(&self) {
        // A compare slide can park the main preview behind either column.
        release_markdown_column(&self.md_nav, &self.md_painted);
        release_markdown_column(&self.compare_left_md_nav, &self.compare_left_md_painted);
        release_markdown_column(&self.compare_right_md_nav, &self.compare_right_md_painted);
    }

    /// Drop a markdown preview that is not on screen, including its widgets.
    ///
    /// The saved source stays while Preview or Split is on the editor page.
    /// A compare side stays while that side is Preview. This does not refill a page.
    pub(crate) fn drop_offscreen_markdown_paint(&self, editor_page: bool) {
        if !(editor_page && self.markdown_nav_preview_on_screen())
            && !self.preserve_main_preview.get()
        {
            release_markdown_column(&self.md_nav, &self.md_painted);
        }
        if !self.compare_showing() || self.compare_left_mode.get() == MdViewMode::Editor {
            release_markdown_column(&self.compare_left_md_nav, &self.compare_left_md_painted);
        }
        if !self.compare_showing() || self.compare_right_mode.get() == MdViewMode::Editor {
            release_markdown_column(&self.compare_right_md_nav, &self.compare_right_md_painted);
        }
    }

    /// Paint the open file's preview again after it was dropped off screen.
    pub(crate) fn restore_offscreen_markdown(&self) {
        if self.preserve_main_preview.get() || self.embedded_help.get() || self.compare_showing() {
            return;
        }
        let open = self.current_rel.borrow().is_some();
        if open && self.markdown_nav_preview_on_screen() && !preview_box_has_body(&self.md_box) {
            self.paint_markdown_preview();
        }
    }

    /// A markdown page is on screen. Wide editor wrap follows that column.
    /// Preview, Split, and Editor all count. A compare does not.
    #[must_use]
    pub(crate) fn markdown_column_thirds(&self) -> bool {
        self.md_mode.is_visible() && !self.compare_showing()
    }

    /// Files is showing, so a wide Tools column is one third.
    /// No file selected still counts. A compare is counted apart from this.
    #[must_use]
    pub(crate) fn document_column_thirds(&self) -> bool {
        !self.compare_showing()
    }

    /// Compare-split progress. 0 is side by side. 1 tucks the right file under the left.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn compare_slide_progress(&self) -> f64 {
        self.compare_header_progress.get()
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

    #[must_use]
    pub(crate) fn compare_paths(&self) -> Option<(PathBuf, PathBuf)> {
        self.compare_pair.borrow().clone()
    }

    #[must_use]
    pub(crate) fn compare_side_mode(&self, right: bool) -> MdViewMode {
        if right {
            self.compare_right_mode.get()
        } else {
            self.compare_left_mode.get()
        }
    }

    /// Worklist replaced one side. The next compare open or Tools park consumes this.
    pub(crate) fn arm_duo_side_replace(
        &self,
        left: &Path,
        right: &Path,
        replaced_right: bool,
        kept: MdViewMode,
        opened_markdown: bool,
    ) {
        let plan = DuoKeep::after_side_replace(kept, opened_markdown, false);
        *self.pending_duo_keep.borrow_mut() = Some(PendingDuoKeep {
            left: left.to_path_buf(),
            right: right.to_path_buf(),
            replaced_right,
            plan,
        });
    }

    pub(crate) fn clear_duo_side_replace(&self) {
        self.pending_duo_keep.borrow_mut().take();
    }

    /// Modes for a pair that is about to park. A pending one-side replace wins.
    #[cfg(test)]
    pub(crate) fn modes_for_compare_open(
        &self,
        left: &Path,
        right: &Path,
    ) -> (MdViewMode, MdViewMode) {
        let armed = self.pending_duo_keep.borrow_mut().take();
        if let Some(arm) = armed.filter(|arm| arm.left == left && arm.right == right) {
            if arm.replaced_right {
                return (arm.plan.kept, arm.plan.opened);
            }
            return (arm.plan.opened, arm.plan.kept);
        }
        (self.compare_left_mode.get(), self.compare_right_mode.get())
    }

    /// Narrow Tools parked the pair. The single page keeps the left pane's mode.
    /// The overlay flag may still be false: the park runs, then `on_tools_overlay`
    /// covers a Split page as Preview. Set the mode first so Editor is not that Split.
    #[cfg(test)]
    pub(crate) fn apply_parked_markdown_mode(&self, left_mode: MdViewMode) {
        if self.compare_showing() || self.tools_wide.get() {
            return;
        }
        let rel = self.current_rel.borrow().clone();
        let Some(rel) = rel else {
            return;
        };
        if !paths::is_markdown_path(&rel) {
            return;
        }
        let plan = DuoKeep::after_side_replace(left_mode, true, true);
        self.set_md_view(plan.tools_page);
    }

    /// Put both compare modes back after the pair returns. Focus ends on the left.
    pub(crate) fn reapply_compare_modes(&self, left: MdViewMode, right: MdViewMode) {
        if !self.compare_showing() {
            return;
        }
        self.set_compare_focus(true);
        self.choose_md_view(right);
        self.set_compare_focus(false);
        self.choose_md_view(left);
        self.focus_compare_left();
    }

    fn focus_compare_left(&self) {
        let rel = self.compare_bar_rel(false);
        let markdown = rel.as_deref().is_some_and(paths::is_markdown_path);
        if markdown && self.compare_left_mode.get() != MdViewMode::Editor {
            self.compare_left_md_scroll.grab_focus();
        } else {
            self.compare_left_view.grab_focus();
        }
    }

    /// Markdown opened under Tools uses the tucked Preview. Call after a collapse
    /// when `show_file` did not already land there.
    #[cfg(test)]
    pub(crate) fn ensure_markdown_tools_preview(&self) {
        let Some(rel) = self.current_rel.borrow().clone() else {
            return;
        };
        if !paths::is_markdown_path(&rel) {
            return;
        }
        if !self.tools_overlay.get() || self.tools_wide.get() {
            return;
        }
        let ready = match self.md_view.get() {
            MdViewMode::Split => self.holds_preview_static(),
            MdViewMode::Preview | MdViewMode::Editor => true,
        };
        if !ready {
            self.apply_markdown_tools_preview();
        }
    }

    #[cfg(test)]
    pub(crate) fn set_compare_side_mode_for_test(&self, right: bool, mode: MdViewMode) {
        self.set_compare_focus(right);
        self.choose_md_view(mode);
    }

    fn stop_compare_slide(&self) {
        self.compare_anim_gen
            .set(self.compare_anim_gen.get().wrapping_add(1));
        let anim = self.compare_anim.borrow_mut().take();
        if let Some(anim) = anim {
            anim.pause();
            self.settle_width_motion(WidthMotion::Compare, false);
        }
        let exit = self.compare_exit.borrow_mut().take();
        if let Some(exit) = exit {
            exit();
        }
    }

    #[must_use]
    pub(crate) fn compare_focus_is_right(&self) -> bool {
        self.compare_focus_right.get()
    }

    fn set_compare_focus(&self, right: bool) {
        let changed = self.compare_focus_right.get() != right;
        self.compare_focus_right.set(right);
        self.sync_load_bar();
        self.publish_nav_dirs();
        if changed && self.compare_showing() {
            self.refresh_edited_menu();
        }
        self.sync_markdown_print_chord();
        self.sync_md_helper();
    }

    /// File 1 and file 2 on the one header, or the single-file path when not.
    fn sync_duo_header(&self) {
        let plan = CompareHeaderPlan::current();
        let paired = self.compare_pair.borrow().is_some();
        let on = plan.uses_shared_header() && paired && self.compare_showing();
        self.duo_header.set(on);
        self.compare_left_bar.half.set_visible(on);
        self.sync_duo_right_half();
        let show_bar = !on;
        self.compare_left_bar.bar.set_visible(show_bar);
        self.compare_right_bar.bar.set_visible(show_bar);
        // The file name on each half is the Worklist. The shared path button
        // would paint "Worklist" over that name.
        self.path_slot.set_visible(!on);
        self.path_slot.set_can_target(!on);
        self.header_row
            .set_size_request(-1, if on { 38 } else { -1 });
        if on {
            self.header_row.queue_allocate();
        }
        self.sync_undo_redo();
        self.conceal_file_bar_for_search();
    }

    fn set_compare_from_right(&self, from_right: bool) {
        self.compare_from_right.set(from_right);
        self.compare_layout.set_from_right(from_right);
        if self.duo_header.get() {
            self.header_row.queue_allocate();
        }
    }

    fn note_compare_slide_progress(&self, progress: f64) {
        self.compare_layout
            .set_from_right(self.compare_from_right.get());
        self.compare_layout.set_progress(progress);
        self.compare_header_progress
            .set(progress.clamp(0.0, pane::TOOLS_SLIDE_FULL));
        self.sync_duo_right_half();
        if self.duo_header.get() {
            self.header_row.queue_allocate();
        }
    }

    /// Fade file 2's header half when its column has closed.
    /// Hiding it allocates 0×0, and the 8px margin becomes −8.
    fn sync_duo_right_half(&self) {
        let duo_on = self.duo_header.get();
        let slide = self.compare_header_progress.get();
        let split_w = self.compare_split.width();
        let header_w = self.header_row.width();
        apply_duo_right_half(
            &self.compare_right_bar.half,
            &self.duo_rule,
            duo_on,
            slide,
            split_w,
            header_w,
            self.compare_layout.hold_left(),
        );
    }

    fn compare_swap_running(&self) -> bool {
        self.compare_swap_anim.borrow().is_some()
    }

    fn compare_swap_allowed(&self) -> bool {
        if !self.compare_showing() || self.compare_swap_running() {
            return false;
        }
        if self.compare_open_pending.get()
            || self.compare_left_bar.load_label.is_visible()
            || self.compare_right_bar.load_label.is_visible()
        {
            return false;
        }
        self.compare_pair.borrow().is_some()
    }

    fn restore_swap_tuck(&self) {
        let tuck = self.compare_swap_tuck.replace(0.0);
        if tuck > 0.02 && self.compare_showing() {
            self.note_compare_slide_progress(tuck);
        }
    }

    /// Double-click on 1 or 2. The documents cross. The numbers stay on their columns.
    pub(crate) fn swap_compare_sides(&self) {
        if !self.compare_swap_allowed() {
            return;
        }
        let tuck = self.compare_header_progress.get();
        self.compare_swap_tuck.set(tuck);
        if tuck > 0.02 {
            // Tools has file 2 tucked. Open both columns so the cross can play,
            // then the finish puts the tuck back on the new right file.
            self.note_compare_slide_progress(0.0);
        }
        let gen = self.compare_swap_gen.get().wrapping_add(1);
        self.compare_swap_gen.set(gen);
        let pane = self.clone();
        let target = adw::CallbackAnimationTarget::new(move |t| {
            if pane.compare_swap_gen.get() != gen {
                return;
            }
            pane.paint_compare_swap(t);
        });
        let anim =
            adw::TimedAnimation::new(&self.compare_split, 0.0, 1.0, FILE_EDITED_MENU_MS, target);
        anim.set_easing(adw::Easing::EaseOutCubic);
        let pane = self.clone();
        anim.connect_done(move |_| {
            if pane.compare_swap_gen.get() != gen {
                return;
            }
            pane.compare_swap_anim.borrow_mut().take();
            pane.commit_compare_swap();
            pane.paint_compare_swap(0.0);
            pane.restore_swap_tuck();
        });
        *self.compare_swap_anim.borrow_mut() = Some(anim.clone());
        anim.play();
    }

    fn stop_compare_swap(&self) {
        self.compare_swap_gen
            .set(self.compare_swap_gen.get().wrapping_add(1));
        let anim = self.compare_swap_anim.borrow_mut().take();
        if let Some(anim) = anim {
            anim.pause();
        }
        self.paint_compare_swap(0.0);
        self.restore_swap_tuck();
    }

    fn paint_compare_swap(&self, progress: f64) {
        let progress = progress.clamp(0.0, 1.0);
        self.compare_swap.set(progress);
        self.compare_layout.set_swap(progress);
        // The halves carry the names. A negative margin on the number makes
        // GTK measure the circle below its 34px minimum, and the 1 stretches.
        let diameter = VERSIONS_CIRCLE_PX;
        for badge in [&self.compare_left_bar.badge, &self.compare_right_bar.badge] {
            badge.set_margin_start(0);
            badge.set_margin_end(0);
            badge.set_size_request(diameter, diameter);
            badge.set_hexpand(false);
        }
        self.compare_left_bar
            .half
            .set_overflow(gtk::Overflow::Hidden);
        self.compare_right_bar
            .half
            .set_overflow(gtk::Overflow::Hidden);
        let pad = DUO_EDGE_PAD_PX;
        let (left_start, left_end) = duo_half_pads_for_travel(false, pad, progress);
        self.compare_left_bar.half.set_margin_start(left_start);
        self.compare_left_bar.half.set_margin_end(left_end);
        let (right_start, right_end) = duo_half_pads_for_travel(true, pad, progress);
        self.compare_right_bar.half.set_margin_start(right_start);
        self.compare_right_bar.half.set_margin_end(right_end);
        self.header_row.queue_allocate();
    }

    fn commit_compare_swap(&self) {
        let Some((left, right)) = self.compare_pair.borrow().clone() else {
            return;
        };
        let (left, right) = duo_swap_paths(&left, &right);
        let left_editor = self.compare_left_scroll.vadjustment().value();
        let right_editor = self.compare_right_scroll.vadjustment().value();
        let left_viewer = self.compare_left_md_scroll.vadjustment().value();
        let right_viewer = self.compare_right_md_scroll.vadjustment().value();
        self.compare_pair
            .replace(Some((left.clone(), right.clone())));
        let left_mode = self
            .compare_left_mode
            .replace(self.compare_right_mode.get());
        self.compare_right_mode.set(left_mode);
        self.compare_applying.set(true);
        swap_buffer_document(&self.compare_left_buf, &self.compare_right_buf);
        self.compare_applying.set(false);
        let left_saved = self.compare_left_saved.borrow().clone();
        let right_saved = self.compare_right_saved.borrow().clone();
        self.compare_left_saved.replace(right_saved);
        self.compare_right_saved.replace(left_saved);
        let left_mtime = self.compare_left_mtime.get();
        self.compare_left_mtime.set(self.compare_right_mtime.get());
        self.compare_right_mtime.set(left_mtime);
        // Leave the preview widgets in their columns. A link label closes over
        // that column's nav, so moving the widget would report the other side
        // and resolve the href from the other file.
        swap_preview_document(&self.compare_left_md_nav, &self.compare_right_md_nav);
        // The nav's block cache crossed with the file, but the widgets did not.
        // A patch would treat that cache as already on screen and leave the old link.
        clear_box(&self.compare_left_md_box);
        clear_box(&self.compare_right_md_box);
        self.compare_left_md_nav.painted_blocks.borrow_mut().clear();
        self.compare_right_md_nav
            .painted_blocks
            .borrow_mut()
            .clear();
        self.compare_left_md_painted.replace(None);
        self.compare_right_md_painted.replace(None);
        self.compare_left_md_nav
            .fill_scroll
            .set(PreviewFillScroll::Preserve);
        self.compare_right_md_nav
            .fill_scroll
            .set(PreviewFillScroll::Preserve);
        {
            let mut open = self.compare_open_defer.borrow_mut();
            let left = std::mem::take(&mut open.left);
            let right = std::mem::take(&mut open.right);
            open.left = right;
            open.right = left;
            open.left.preview_from_rest = false;
            open.right.preview_from_rest = false;
            let chars = open.left_chars;
            open.left_chars = open.right_chars;
            open.right_chars = chars;
        }
        {
            let mut left_nav = self.compare_left_file_nav.borrow_mut();
            let mut right_nav = self.compare_right_file_nav.borrow_mut();
            std::mem::swap(&mut *left_nav, &mut *right_nav);
        }
        swap_side_title(&self.compare_left_bar, &self.compare_right_bar);
        self.compare_left_scroll
            .vadjustment()
            .set_value(right_editor);
        self.compare_right_scroll
            .vadjustment()
            .set_value(left_editor);
        self.compare_left_md_scroll
            .vadjustment()
            .set_value(right_viewer);
        self.compare_right_md_scroll
            .vadjustment()
            .set_value(left_viewer);
        self.apply_compare_side(false);
        self.apply_compare_side(true);
        self.compare_left_scroll
            .vadjustment()
            .set_value(right_editor);
        self.compare_right_scroll
            .vadjustment()
            .set_value(left_editor);
        self.compare_left_md_scroll
            .vadjustment()
            .set_value(right_viewer);
        self.compare_right_md_scroll
            .vadjustment()
            .set_value(left_viewer);
        self.set_compare_focus(!self.compare_focus_right.get());
        self.publish_nav_dirs();
        if let Some(hook) = self.on_compare_swapped.borrow().clone() {
            hook(left, right);
        }
    }

    fn clear_compare_page(&self) {
        self.stop_compare_swap();
        self.abort_compare_streams();
        // The exit callback snapshots file 1's scrollers. Restoring them first
        // makes that snapshot read the parked column, which is at the top.
        self.stop_compare_slide();
        self.restore_file1_preview_scroller();
        let was_compare = self.compare_pair.borrow_mut().take().is_some();
        if was_compare {
            self.compare_applying.set(true);
            self.compare_left_buf.begin_irreversible_action();
            self.compare_left_buf.set_text("");
            self.compare_left_buf.end_irreversible_action();
            self.compare_right_buf.begin_irreversible_action();
            self.compare_right_buf.set_text("");
            self.compare_right_buf.end_irreversible_action();
            self.compare_applying.set(false);
            self.clear_compare_baselines();
            clear_box(&self.compare_left_md_box);
            clear_box(&self.compare_right_md_box);
            self.compare_left_md_painted.replace(None);
            self.compare_right_md_painted.replace(None);
            self.compare_left_md_nav.file_rel.replace(None);
            if self.carried_from_right.get() != 1 {
                self.compare_right_md_nav.file_rel.replace(None);
            }
            self.note_compare_slide_progress(0.0);
            self.compare_left_mode.set(MdViewMode::Preview);
            self.compare_right_mode.set(MdViewMode::Preview);
            self.set_compare_focus(false);
            self.pending_duo_keep.borrow_mut().take();
        }
        self.compare_open_pending.set(false);
        *self.compare_open_defer.borrow_mut() = CompareOpenDefer::default();
        self.sync_duo_header();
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
        workdir: Option<&Path>,
    ) {
        if !self.acquire_buffer_lease(workdir) {
            self.abort_compare_streams();
            return;
        }
        if self.file1_preview_scroller_in_pair.get()
            && self
                .compare_paths()
                .is_some_and(|(left, _)| left.as_path() != left_rel)
        {
            self.restore_file1_preview_scroller();
        }
        self.stop_compare_swap();
        let previous = self.compare_pair.borrow().clone();
        let showing = self.compare_showing();
        let same_pair = showing
            && previous
                .as_ref()
                .is_some_and(|(left, right)| left == left_rel && right == right_rel);
        let left_was = self.compare_left_mode.get();
        let right_was = self.compare_right_mode.get();
        let armed = self.pending_duo_keep.borrow_mut().take();
        let detected = if showing && !same_pair {
            match previous.as_ref() {
                Some((left, right)) if left == left_rel && right != right_rel => Some(true),
                Some((left, right)) if right == right_rel && left != left_rel => Some(false),
                _ => None,
            }
        } else {
            None
        };
        let side = if let Some(arm) =
            armed.filter(|arm| arm.left == left_rel && arm.right == right_rel && !same_pair)
        {
            Some((arm.replaced_right, arm.plan))
        } else {
            detected.map(|replaced_right| {
                let kept = if replaced_right { left_was } else { right_was };
                let opened = if replaced_right { right_rel } else { left_rel };
                let plan =
                    DuoKeep::after_side_replace(kept, paths::is_markdown_path(opened), false);
                (replaced_right, plan)
            })
        };
        let keep_left = !showing && self.current_rel.borrow().as_deref() == Some(left_rel);
        let carried = if keep_left {
            Some(self.snapshot_open_pane())
        } else {
            None
        };
        self.compare_skip_left_stream.set(
            keep_left
                || side
                    .as_ref()
                    .is_some_and(|(replaced_right, _)| *replaced_right),
        );
        self.compare_skip_right_stream.set(
            side.as_ref()
                .is_some_and(|(replaced_right, _)| !*replaced_right),
        );
        self.stop_compare_slide();
        self.release_embedded_help();
        self.hide_find();
        if keep_left {
            if self.md_nav.scroll_hold.get() {
                if let Some(open) = carried.as_ref().filter(|open| open.preview_y > 0.5) {
                    self.md_nav.carried_scroll.set(Some(open.preview_y));
                }
            }
            self.preserve_main_preview.set(true);
            self.borrow_file1_preview_scroller();
        }
        if keep_left || self.file1_preview_scroller_in_pair.get() {
            // The editor view stays on this file. Swapping in the empty scratch
            // shrinks the adjustment and the offset is clamped away.
            self.clear_buffer_keep_place();
        } else {
            self.clear_buffer();
        }
        self.current_rel
            .borrow_mut()
            .replace(left_rel.to_path_buf());
        self.sync_gitignore_button(None);
        self.refresh_edited_menu();
        self.md_workdir
            .replace(workdir.map(std::path::Path::to_path_buf));
        self.drop_markdown_preview();
        self.md_index.set_headings(Vec::new());
        self.preview_host.close(self);
        self.media.note_raster_target(None, None);
        self.media.clear();
        self.media_stamp.set(None);
        self.pending_scroll.set(None);

        let lang_mgr = sourceview5::LanguageManager::default();
        let left_lang = lang_mgr.guess_language(Some(left_rel), None);
        let right_lang = lang_mgr.guess_language(Some(right_rel), None);
        let sizes = self.take_compare_sizes();
        let left_chars = sizes
            .and_then(|(left, _)| left)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0);
        let right_chars = sizes
            .and_then(|(_, right)| right)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0);
        {
            let mut defer = self.compare_open_defer.borrow_mut();
            defer.left_chars = left_chars;
            defer.right_chars = right_chars;
        }
        // A new pair waits to color until the spring ends. A one-side pick
        // colors the new file before its text lands, and leaves the other buffer.
        let replaced_right = side.map(|(right, _)| right);
        if replaced_right.is_none() {
            self.compare_left_buf.set_language(left_lang.as_ref());
            self.compare_right_buf.set_language(right_lang.as_ref());
        } else if replaced_right == Some(true) {
            self.compare_right_buf.set_language(right_lang.as_ref());
        } else {
            self.compare_left_buf.set_language(left_lang.as_ref());
        }

        self.compare_left_md_nav
            .file_rel
            .replace(Some(left_rel.to_path_buf()));
        self.compare_right_md_nav
            .file_rel
            .replace(Some(right_rel.to_path_buf()));
        let reset_left = compare_open_resets_side(same_pair, replaced_right, false, keep_left);
        let reset_right = compare_open_resets_side(same_pair, replaced_right, true, keep_left);
        let keep_compare_scroll = self.pending_compare_scroll.get().is_some_and(|place| {
            place.left_editor > 0
                || place.left_viewer > 0
                || place.right_editor > 0
                || place.right_viewer > 0
        });
        if reset_left && !keep_compare_scroll {
            self.compare_left_md_painted.replace(None);
            self.compare_left_md_nav
                .fill_scroll
                .set(PreviewFillScroll::Top);
            editor_scroll_to_top(&self.compare_left_scroll);
            editor_scroll_to_top(&self.compare_left_md_scroll);
        }
        if reset_right && !keep_compare_scroll {
            self.compare_right_md_painted.replace(None);
            self.compare_right_md_nav
                .fill_scroll
                .set(PreviewFillScroll::Top);
            editor_scroll_to_top(&self.compare_right_scroll);
            editor_scroll_to_top(&self.compare_right_md_scroll);
        }
        if !reset_left {
            self.compare_left_md_nav
                .fill_scroll
                .set(PreviewFillScroll::Preserve);
        }
        if !reset_right {
            self.compare_right_md_nav
                .fill_scroll
                .set(PreviewFillScroll::Preserve);
        }
        if keep_compare_scroll {
            self.compare_left_md_nav
                .fill_scroll
                .set(PreviewFillScroll::Preserve);
            self.compare_right_md_nav
                .fill_scroll
                .set(PreviewFillScroll::Preserve);
        }

        *self.compare_pair.borrow_mut() = Some((left_rel.to_path_buf(), right_rel.to_path_buf()));
        self.compare_layout.set_stack_full(false);
        self.present_preview_page("compare");
        self.set_md_mode_chrome(false);
        if let Some((replaced_right, plan)) = side {
            if replaced_right {
                self.compare_left_mode.set(plan.kept);
                self.compare_right_mode.set(plan.opened);
            } else {
                self.compare_right_mode.set(plan.kept);
                self.compare_left_mode.set(plan.opened);
            }
        } else if !same_pair {
            if keep_left {
                let mode = match self.md_view.get() {
                    MdViewMode::Editor => MdViewMode::Editor,
                    MdViewMode::Preview | MdViewMode::Split => MdViewMode::Preview,
                };
                self.compare_left_mode.set(mode);
            } else {
                self.compare_left_mode.set(MdViewMode::Preview);
            }
            self.compare_right_mode.set(MdViewMode::Preview);
            self.set_compare_focus(false);
        }
        self.compare_left_bar.title.set_text(left_display);
        self.compare_left_bar.title.set_tooltip_text(left_tooltip);
        self.compare_left_bar
            .name_btn
            .set_tooltip_text(Some(&chrome::tooltip_with_shortcut(
                left_display,
                "<Control>e",
            )));
        self.compare_right_bar.title.set_text(right_display);
        self.compare_right_bar.title.set_tooltip_text(right_tooltip);
        self.compare_right_bar
            .name_btn
            .set_tooltip_text(Some(&chrome::tooltip_with_shortcut(
                right_display,
                "<Control>e",
            )));
        self.sync_index_visible();
        self.sync_tools_column();
        self.sync_file_versions(false, false);
        self.sync_file_nav();
        self.sync_duo_header();
        // Narrow Tools already owns this progress. The open spring would be a second motion.
        let motion = duo_tools_motion(self.tools_wide.get(), self.index_tools_progress.get());
        let tuck_owns =
            !motion.host_follows() && motion.compare_progress() > pane::TOOLS_SLIDE_REST_EPS;
        let play_spring = !tuck_owns
            && match side {
                Some((_, plan)) => plan.play_open_spring,
                None => !same_pair,
            };
        // Preview | Editor keeps the preview half. File 2 takes the editor column.
        self.compare_layout
            .set_hold_left(play_spring && keep_left && self.md_view.get() == MdViewMode::Split);
        // Freeze wrap before the first insert. An unmapped compare finishes
        // inline and must not leave wrap frozen.
        if play_spring && self.compare_split.is_mapped() {
            self.settle_width_motion(WidthMotion::Compare, true);
        }
        self.paint_compare_open_text(
            left_rel,
            left_text,
            right_rel,
            right_text,
            replaced_right,
            keep_left,
        );
        if let Some(carried) = carried {
            self.keep_carried_left_preview(left_text);
            self.place_compare_cursor(false, carried.cursor);
        }
        self.apply_compare_side(false);
        self.apply_compare_side(true);
        self.compare_left_md_nav
            .fill_scroll
            .set(PreviewFillScroll::Preserve);
        self.compare_right_md_nav
            .fill_scroll
            .set(PreviewFillScroll::Preserve);

        if play_spring {
            self.play_compare_open_slide();
        } else {
            if tuck_owns {
                self.set_compare_from_right(false);
                self.note_compare_slide_progress(motion.compare_progress());
                self.pin_host_slide(0.0);
                self.settle_width_motion(WidthMotion::Compare, false);
            } else if side.is_some() {
                self.note_compare_slide_progress(0.0);
                self.settle_width_motion(WidthMotion::Compare, false);
            }
            if self.compare_open_pending.get() {
                self.finish_deferred_compare_load();
            }
        }
        if !self.compare_open_pending.get() {
            self.apply_pending_compare_scroll();
        }
        self.sync_markdown_print_chord();
    }

    /// First slice into an Editor pane. A Viewer pane stays empty so the spring
    /// does not wait on that editor. The tail and Markdown follow the spring.
    fn paint_compare_open_text(
        &self,
        left_rel: &Path,
        left_text: &str,
        right_rel: &Path,
        right_text: &str,
        replaced_right: Option<bool>,
        keep_left: bool,
    ) {
        let defer = CompareOpenPlan::current().defers_remainder_and_markdown();
        self.compare_open_pending.set(defer);
        if !defer {
            {
                let mut open = self.compare_open_defer.borrow_mut();
                open.left.preview_from_rest = false;
                open.right.preview_from_rest = false;
            }
            if replaced_right != Some(true) {
                self.write_compare_open_text(false, left_text);
            }
            if replaced_right != Some(false) {
                self.write_compare_open_text(true, right_text);
            }
            return;
        }
        if replaced_right != Some(true) {
            if replaced_right == Some(false) {
                self.arm_compare_open_defer(
                    false,
                    left_text,
                    self.compare_open_paints_editor(left_rel, false),
                );
                self.keep_compare_open_side(true);
            } else if keep_left {
                // The preview widgets already show this file. Keep its text in the buffer.
                self.write_compare_open_text(false, left_text);
                self.keep_compare_open_side(false);
            } else {
                self.arm_compare_open_defer(
                    false,
                    left_text,
                    self.compare_open_paints_editor(left_rel, false),
                );
            }
        } else {
            self.keep_compare_open_side(false);
        }
        if replaced_right != Some(false) {
            self.arm_compare_open_defer(
                true,
                right_text,
                self.compare_open_paints_editor(right_rel, true),
            );
        }
    }

    /// The pane that was not picked. Leave its buffer, scroll, and coloring.
    fn keep_compare_open_side(&self, right: bool) {
        let mut defer = self.compare_open_defer.borrow_mut();
        let side = if right {
            &mut defer.right
        } else {
            &mut defer.left
        };
        side.rest.clear();
        side.held.clear();
        side.reload = false;
        side.painted = true;
        side.preview_from_rest = true;
    }

    fn write_compare_open_text(&self, right: bool, text: &str) {
        let buf = if right {
            &self.compare_right_buf
        } else {
            &self.compare_left_buf
        };
        buf.set_highlight_syntax(editor_highlights(text.chars().count()));
        self.compare_applying.set(true);
        buf.begin_irreversible_action();
        buf.set_text(text);
        buf.end_irreversible_action();
        self.compare_applying.set(false);
        if !self.compare_open_pending.get() {
            self.capture_compare_baseline(right);
        }
    }

    fn compare_exit_can_slide(&self) -> bool {
        self.compare_pair.borrow().is_some()
            && self.compare_split.is_mapped()
            && self.compare_from_right.get()
            && self.compare_header_progress.get() <= pane::TOOLS_SLIDE_REST_EPS
    }

    /// File 2 leaves through the right edge, then `then` runs with the pair cleared.
    fn play_compare_close_slide(&self, then: Rc<dyn Fn()>) {
        self.stop_compare_slide();
        self.compare_layout.set_hold_left(false);
        *self.compare_exit.borrow_mut() = Some(then);
        self.set_compare_from_right(true);
        let from = self.compare_header_progress.get();
        let slide = self.clone();
        let target = adw::CallbackAnimationTarget::new(move |value| {
            slide.note_compare_slide_progress(value);
        });
        let anim =
            crate::slide::overlay_spring(&self.compare_split, from, pane::TOOLS_SLIDE_FULL, target);
        let gen = self.compare_anim_gen.get();
        let pane = self.clone();
        anim.connect_done(move |_| {
            if pane.compare_anim_gen.get() != gen {
                return;
            }
            let anim = pane.compare_anim.borrow_mut().take();
            drop(anim);
            pane.set_compare_from_right(false);
            pane.clear_compare_page();
        });
        *self.compare_anim.borrow_mut() = Some(anim.clone());
        anim.play();
    }

    fn paint_compare_exit_left(&self, display: &str, text: &str) {
        self.compare_left_stack.set_visible_child_name("editor");
        self.compare_left_view.set_editable(false);
        self.compare_left_view.set_cursor_visible(false);
        self.compare_left_bar.title.set_text(display);
        self.write_compare_open_text(false, text);
    }

    fn compare_open_paints_editor(&self, rel: &Path, right: bool) -> bool {
        let mode = if right {
            self.compare_right_mode.get()
        } else {
            self.compare_left_mode.get()
        };
        !paths::is_markdown_path(rel) || mode == MdViewMode::Editor
    }

    fn arm_compare_open_defer(&self, right: bool, text: &str, paint_editor: bool) {
        let (slice, tail) = compare_open_slice(text);
        let (shown, rest) = if paint_editor {
            (slice.to_string(), tail.to_string())
        } else {
            (String::new(), text.to_string())
        };
        {
            let mut defer = self.compare_open_defer.borrow_mut();
            let side = if right {
                &mut defer.right
            } else {
                &mut defer.left
            };
            side.rest = rest;
            side.held.clear();
            side.reload = false;
            side.painted = paint_editor;
            side.preview_from_rest = false;
        }
        let buf = if right {
            &self.compare_right_buf
        } else {
            &self.compare_left_buf
        };
        if paint_editor {
            buf.set_highlight_syntax(editor_highlights(text.chars().count()));
        }
        self.compare_applying.set(true);
        buf.begin_irreversible_action();
        buf.set_text(&shown);
        buf.end_irreversible_action();
        self.compare_applying.set(false);
    }

    fn paint_deferred_editor_slice(&self, right: bool) {
        let full = {
            let mut defer = self.compare_open_defer.borrow_mut();
            let side = if right {
                &mut defer.right
            } else {
                &mut defer.left
            };
            if side.painted || side.reload {
                return;
            }
            side.painted = true;
            std::mem::take(&mut side.rest)
        };
        let (slice, tail) = compare_open_slice(&full);
        let tail = tail.to_string();
        let slice = slice.to_string();
        {
            let mut defer = self.compare_open_defer.borrow_mut();
            let side = if right {
                &mut defer.right
            } else {
                &mut defer.left
            };
            side.rest = tail;
        }
        let buf = if right {
            &self.compare_right_buf
        } else {
            &self.compare_left_buf
        };
        self.compare_applying.set(true);
        buf.set_text(&slice);
        self.compare_applying.set(false);
    }

    fn hold_compare_stream_chunk(&self, right: bool, text: &str) {
        let mut defer = self.compare_open_defer.borrow_mut();
        let side = if right {
            &mut defer.right
        } else {
            &mut defer.left
        };
        side.held.push_str(text);
    }

    fn mark_compare_reload(&self, right: bool) {
        let mut defer = self.compare_open_defer.borrow_mut();
        let side = if right {
            &mut defer.right
        } else {
            &mut defer.left
        };
        side.reload = true;
    }

    #[cfg(test)]
    fn stage_compare_background_text(&self, right: bool, full_text: &str) {
        {
            let mut defer = self.compare_open_defer.borrow_mut();
            let side = if right {
                &mut defer.right
            } else {
                &mut defer.left
            };
            side.rest = full_text.to_string();
            side.held.clear();
            side.reload = false;
            side.painted = false;
        }
        if right {
            self.compare_right_md_painted.replace(None);
        } else {
            self.compare_left_md_painted.replace(None);
        }
    }

    fn finish_deferred_compare_load(&self) {
        if !self.compare_open_pending.replace(false) {
            return;
        }
        self.compare_applying.set(true);
        self.finish_compare_side_after_spring(false);
        self.finish_compare_side_after_spring(true);
        self.compare_applying.set(false);
        self.capture_compare_baseline(false);
        self.capture_compare_baseline(true);
        self.apply_compare_side(false);
        self.apply_compare_side(true);
        self.apply_pending_compare_scroll();
    }

    fn finish_compare_side_after_spring(&self, right: bool) {
        let (rest, held, reload, painted) = {
            let mut defer = self.compare_open_defer.borrow_mut();
            let side = if right {
                &mut defer.right
            } else {
                &mut defer.left
            };
            let taken = (
                std::mem::take(&mut side.rest),
                std::mem::take(&mut side.held),
                side.reload,
                side.painted,
            );
            side.reload = false;
            side.painted = false;
            taken
        };
        let buf = if right {
            self.compare_right_buf.clone()
        } else {
            self.compare_left_buf.clone()
        };
        if reload && self.reload_compare_buffer(right, &buf) {
            return;
        }
        let mode = if right {
            self.compare_right_mode.get()
        } else {
            self.compare_left_mode.get()
        };
        let rel = self.compare_bar_rel(right);
        let viewer = !painted
            && mode != MdViewMode::Editor
            && rel
                .as_ref()
                .is_some_and(|path| paths::is_markdown_path(path));
        if viewer {
            let mut markdown = rest;
            markdown.push_str(&held);
            let (md_box, nav, painted_cell) = if right {
                (
                    &self.compare_right_md_box,
                    &self.compare_right_md_nav,
                    &self.compare_right_md_painted,
                )
            } else {
                (
                    &self.compare_left_md_box,
                    &self.compare_left_md_nav,
                    &self.compare_left_md_painted,
                )
            };
            fill_markdown_preview(md_box, &markdown, nav);
            buf.set_text(&markdown);
            painted_cell.replace(Some(markdown));
            let mut open = self.compare_open_defer.borrow_mut();
            let side = if right {
                &mut open.right
            } else {
                &mut open.left
            };
            side.preview_from_rest = true;
            return;
        }
        if painted {
            if !rest.is_empty() {
                stream_load::insert_keeping_end(&buf, &rest);
            }
        } else {
            buf.set_text(&rest);
        }
        if !held.is_empty() {
            stream_load::insert_keeping_end(&buf, &held);
        }
    }

    fn reload_compare_buffer(&self, right: bool, buf: &sourceview5::Buffer) -> bool {
        let root = self.md_workdir.borrow().clone();
        let rel = self.compare_bar_rel(right);
        let (Some(root), Some(rel)) = (root, rel) else {
            return false;
        };
        let Ok(file) = crate::workdir::load_file(&root, &rel) else {
            return false;
        };
        let Some(text) = file.text else {
            return false;
        };
        buf.set_text(&text);
        true
    }

    pub(crate) fn compare_bar_rel(&self, right: bool) -> Option<PathBuf> {
        let (left, right_rel) = self.compare_pair.borrow().clone()?;
        Some(if right { right_rel } else { left })
    }

    /// One pane's Preview or Editor. The other pane and `md_view_session` stay put.
    fn set_compare_pane_mode(&self, right: bool, mode: MdViewMode) {
        let mode = match mode {
            MdViewMode::Editor => MdViewMode::Editor,
            MdViewMode::Preview | MdViewMode::Split => MdViewMode::Preview,
        };
        let previous = if right {
            self.compare_right_mode.get()
        } else {
            self.compare_left_mode.get()
        };
        if previous == MdViewMode::Editor
            && mode != MdViewMode::Editor
            && self.compare_pane_dirty(right)
        {
            let hook = self.on_autosave.borrow().clone();
            if let Some(hook) = hook {
                hook();
                if self.compare_pane_dirty(right) {
                    self.apply_compare_side(right);
                    return;
                }
            }
        }
        if right {
            self.compare_right_mode.set(mode);
        } else {
            self.compare_left_mode.set(mode);
        }
        if self.compare_open_pending.get() && mode == MdViewMode::Editor {
            self.paint_deferred_editor_slice(right);
        }
        self.apply_compare_side(right);
        if mode == MdViewMode::Editor && self.compare_saved(right).borrow().is_none() {
            self.capture_compare_baseline(right);
        }
    }

    fn apply_compare_side(&self, right: bool) {
        let Some(rel) = self.compare_bar_rel(right) else {
            return;
        };
        let mode = if right {
            self.compare_right_mode.get()
        } else {
            self.compare_left_mode.get()
        };
        let bar = if right {
            &self.compare_right_bar
        } else {
            &self.compare_left_bar
        };
        let is_md = paths::is_markdown_path(&rel);
        let show_preview = is_md && mode != MdViewMode::Editor;
        if show_preview {
            let (buf, painted, md_box, nav, stack) = if right {
                (
                    &self.compare_right_buf,
                    &self.compare_right_md_painted,
                    &self.compare_right_md_box,
                    &self.compare_right_md_nav,
                    &self.compare_right_stack,
                )
            } else {
                (
                    &self.compare_left_buf,
                    &self.compare_left_md_painted,
                    &self.compare_left_md_box,
                    &self.compare_left_md_nav,
                    &self.compare_left_stack,
                )
            };
            if self.compare_open_pending.get() {
                // Viewer shows its page now. The tree waits until the spring ends,
                // and this pane's editor is not what that spring waits on.
                stack.set_visible_child_name("preview");
            } else {
                let from_rest = {
                    let mut open = self.compare_open_defer.borrow_mut();
                    let side = if right {
                        &mut open.right
                    } else {
                        &mut open.left
                    };
                    let ready = side.preview_from_rest;
                    side.preview_from_rest = false;
                    ready
                };
                if !from_rest {
                    let text = buf
                        .text(&buf.start_iter(), &buf.end_iter(), false)
                        .to_string();
                    let already = painted.borrow().as_deref() == Some(text.as_str());
                    if !already {
                        fill_markdown_preview(md_box, &text, nav);
                        painted.replace(Some(text));
                    }
                }
                stack.set_visible_child_name("preview");
            }
        } else {
            let buf = if right {
                &self.compare_right_buf
            } else {
                &self.compare_left_buf
            };
            if !self.compare_open_pending.get() {
                let noted = {
                    let open = self.compare_open_defer.borrow();
                    if right {
                        open.right_chars
                    } else {
                        open.left_chars
                    }
                };
                let count = usize::try_from(buf.char_count()).unwrap_or(usize::MAX);
                let lang = buf.language();
                buf.set_highlight_syntax(editor_highlights(count.max(noted)));
                if let Some(lang) = lang {
                    buf.set_language(Some(&lang));
                }
            }
            if right {
                self.compare_right_stack.set_visible_child_name("editor");
            } else {
                self.compare_left_stack.set_visible_child_name("editor");
            }
        }
        bar.modes.set_visible(is_md);
        place_duo_checked_outside(
            &bar.modes,
            &bar.viewer,
            &bar.editor,
            mode != MdViewMode::Editor,
        );
        place_duo_preview_inset(&bar.mode_sizer, mode != MdViewMode::Editor);
        self.compare_mode_sync.set(true);
        bar.viewer.set_active(mode != MdViewMode::Editor);
        bar.editor.set_active(mode == MdViewMode::Editor);
        self.compare_mode_sync.set(false);
        let editable = !is_md || mode == MdViewMode::Editor;
        let view = if right {
            &self.compare_right_view
        } else {
            &self.compare_left_view
        };
        view.set_editable(editable);
        view.set_cursor_visible(editable);
        self.sync_md_helper();
    }

    fn wire_compare_bars(&self) {
        self.wire_compare_bar(false);
        self.wire_compare_bar(true);
        self.watch_compare_focus(&self.compare_left_view, false);
        self.watch_compare_focus(&self.compare_right_view, true);
        self.watch_compare_focus(&self.compare_left_md_scroll, false);
        self.watch_compare_focus(&self.compare_right_md_scroll, true);
        // File 1's preview scroller is this one while a second file is open.
        self.watch_compare_focus(&self.md_nav.md_scroll, false);
        // Preview labels cannot take focus, so a press on the column is what
        // marks the pane. Leave the sequence unclaimed so the bar still clicks.
        self.watch_compare_press(&self.compare_left_bar.col, false);
        self.watch_compare_press(&self.compare_right_bar.col, true);
        self.watch_compare_press(&self.compare_left_bar.half, false);
        self.watch_compare_press(&self.compare_right_bar.half, true);
        self.watch_compare_mouse_nav(&self.compare_left_view, false);
        self.watch_compare_mouse_nav(&self.compare_left_md_scroll, false);
        self.watch_compare_mouse_nav(&self.compare_right_view, true);
        self.watch_compare_mouse_nav(&self.compare_right_md_scroll, true);
        self.watch_compare_mouse_nav(&self.md_nav.md_scroll, false);
    }

    fn watch_compare_mouse_nav(&self, widget: &impl gtk::prelude::WidgetExt, right: bool) {
        let back = gtk::GestureClick::new();
        back.set_button(FILE_NAV_MOUSE_BACK);
        back.set_propagation_phase(gtk::PropagationPhase::Capture);
        let pane = self.clone();
        back.connect_pressed(move |gesture, n_press, _, _| {
            if n_press != 1 || !pane.compare_showing() {
                return;
            }
            let hook = pane.on_compare_nav.borrow().clone();
            if let Some(hook) = hook {
                hook(right, false);
                gesture.set_state(gtk::EventSequenceState::Claimed);
            }
        });
        widget.add_controller(back);
        let forward = gtk::GestureClick::new();
        forward.set_button(FILE_NAV_MOUSE_FORWARD);
        forward.set_propagation_phase(gtk::PropagationPhase::Capture);
        let pane = self.clone();
        forward.connect_pressed(move |gesture, n_press, _, _| {
            if n_press != 1 || !pane.compare_showing() {
                return;
            }
            let hook = pane.on_compare_nav.borrow().clone();
            if let Some(hook) = hook {
                hook(right, true);
                gesture.set_state(gtk::EventSequenceState::Claimed);
            }
        });
        widget.add_controller(forward);
    }

    fn watch_compare_press(&self, widget: &impl gtk::prelude::WidgetExt, right: bool) {
        let click = gtk::GestureClick::new();
        click.set_button(0);
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let pane = self.clone();
        click.connect_pressed(move |_, _, _, _| {
            pane.set_compare_focus(right);
        });
        widget.add_controller(click);
    }

    fn watch_compare_focus(&self, widget: &impl gtk::prelude::WidgetExt, right: bool) {
        let focus = gtk::EventControllerFocus::new();
        let pane = self.clone();
        focus.connect_enter(move |_| {
            if pane.compare_showing() {
                pane.set_compare_focus(right);
            }
        });
        widget.add_controller(focus);
    }

    fn wire_compare_bar(&self, right: bool) {
        let bar = if right {
            &self.compare_right_bar
        } else {
            &self.compare_left_bar
        };
        let swap_pane = self.clone();
        let swap_click = gtk::GestureClick::new();
        swap_click.set_button(gtk::gdk::BUTTON_PRIMARY);
        swap_click.connect_pressed(move |gesture, n_press, _, _| {
            if n_press == 2 {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                swap_pane.swap_compare_sides();
            }
        });
        bar.badge.add_controller(swap_click);
        let pane = self.clone();
        bar.name_btn.connect_clicked(move |_| {
            let was_right = pane.compare_focus_right.get();
            let open = pane.edited_open.get();
            pane.set_compare_focus(right);
            if open && was_right != right {
                pane.close_edited_menu();
                pane.open_edited_menu();
                return;
            }
            pane.toggle_edited_menu();
        });
        let pane = self.clone();
        bar.viewer.connect_toggled(move |btn| {
            if pane.compare_mode_sync.get() || !btn.is_active() {
                return;
            }
            pane.set_compare_pane_mode(right, MdViewMode::Preview);
        });
        let pane = self.clone();
        bar.editor.connect_toggled(move |btn| {
            if pane.compare_mode_sync.get() || !btn.is_active() {
                return;
            }
            pane.set_compare_pane_mode(right, MdViewMode::Editor);
        });
        let pane = self.clone();
        let pin = bar.pin.clone();
        bar.menu.connect_show(move |_| {
            let pinned = pane.compare_bar_rel(right).is_some_and(|rel| {
                rel.to_str()
                    .is_some_and(|text| pane.edited_pins.borrow().iter().any(|pin| pin == text))
            });
            pin.set_label(if pinned { "Unpin" } else { "Pin" });
        });
        let pane = self.clone();
        let menu = bar.menu.clone();
        bar.pin.connect_clicked(move |_| {
            menu.popdown();
            let Some(rel) = pane.compare_bar_rel(right) else {
                return;
            };
            let Some(text) = rel.to_str() else {
                return;
            };
            pane.toggle_pin_rel(text);
        });
        let pane = self.clone();
        let menu = bar.menu.clone();
        bar.copy.connect_clicked(move |_| {
            menu.popdown();
            let Some(rel) = pane.compare_bar_rel(right) else {
                return;
            };
            let Some(text) = rel.to_str() else {
                return;
            };
            let copied = worklist_copy_text(text);
            if let Some(display) = gtk::gdk::Display::default() {
                display.clipboard().set_text(&copied);
            }
        });
    }

    fn play_compare_open_slide(&self) {
        self.stop_compare_slide();
        self.set_compare_from_right(true);
        if !self.compare_split.is_mapped() {
            self.compare_layout.set_hold_left(false);
            self.note_compare_slide_progress(0.0);
            // No spring runs while the compare is unmapped. Finish now.
            self.finish_deferred_compare_load();
            return;
        }
        // Hold wrap before the first progress frame. Done wraps once.
        self.settle_width_motion(WidthMotion::Compare, true);
        self.note_compare_slide_progress(pane::TOOLS_SLIDE_FULL);
        let slide = self.clone();
        let target = adw::CallbackAnimationTarget::new(move |value| {
            slide.note_compare_slide_progress(value);
        });
        let anim =
            crate::slide::overlay_spring(&self.compare_split, pane::TOOLS_SLIDE_FULL, 0.0, target);
        let gen = self.compare_anim_gen.get();
        let pane = self.clone();
        anim.connect_done(move |_| {
            if pane.compare_anim_gen.get() != gen {
                return;
            }
            let anim = pane.compare_anim.borrow_mut().take();
            drop(anim);
            pane.compare_layout.set_hold_left(false);
            pane.note_compare_slide_progress(0.0);
            pane.settle_width_motion(WidthMotion::Compare, false);
            pane.finish_deferred_compare_load();
        });
        *self.compare_anim.borrow_mut() = Some(anim.clone());
        anim.play();
    }

    #[cfg(test)]
    pub(crate) fn complete_background_compare_load(&self, rel: &Path, full_text: &str) {
        if !self.compare_showing() {
            return;
        }
        if self.compare_open_pending.get() {
            let pair = self.compare_pair.borrow().clone();
            let Some((left, right)) = pair else {
                return;
            };
            if left == rel {
                self.stage_compare_background_text(false, full_text);
            }
            if right == rel {
                self.stage_compare_background_text(true, full_text);
            }
            return;
        }
        let pair = self.compare_pair.borrow().clone();
        let Some((left, right)) = pair else {
            return;
        };
        self.compare_applying.set(true);
        if left == rel {
            let val = self.compare_left_scroll.vadjustment().value();
            self.compare_left_buf
                .set_highlight_syntax(editor_highlights(full_text.len()));
            self.compare_left_buf.begin_irreversible_action();
            self.compare_left_buf.set_text(full_text);
            self.compare_left_buf.end_irreversible_action();
            self.compare_left_scroll.vadjustment().set_value(val);
            self.compare_left_md_painted.replace(None);
        }
        if right == rel {
            let val = self.compare_right_scroll.vadjustment().value();
            self.compare_right_buf
                .set_highlight_syntax(editor_highlights(full_text.len()));
            self.compare_right_buf.begin_irreversible_action();
            self.compare_right_buf.set_text(full_text);
            self.compare_right_buf.end_irreversible_action();
            self.compare_right_scroll.vadjustment().set_value(val);
            self.compare_right_md_painted.replace(None);
        }
        self.compare_applying.set(false);
        if left == rel {
            self.capture_compare_baseline(false);
            self.apply_compare_side(false);
        }
        if right == rel {
            self.capture_compare_baseline(true);
            self.apply_compare_side(true);
        }
    }

    pub(crate) fn show_status_child(&self, title: &str, icon: &str, child: &gtk::Widget) {
        self.prepare_empty_page(title, "");
        self.empty.set_icon_name(Some(icon));
        self.empty.set_child(Some(child));
    }

    /// Dim the zipper icon the same way as the repository report, without that report's search button.
    pub(crate) fn note_compress_card(&self) {
        self.empty.add_css_class("compress-card");
    }

    /// Park Cancel or Extract at the bottom, so it does not lift the centered figures.
    pub(crate) fn place_zip_action(&self, button: &gtk::Button) {
        self.clear_zip_action();
        button.set_halign(gtk::Align::Center);
        self.zip_action.append(button);
        self.zip_action.set_visible(true);
    }

    fn clear_zip_action(&self) {
        while let Some(child) = self.zip_action.first_child() {
            self.zip_action.remove(&child);
        }
        self.zip_action.set_visible(false);
    }

    #[must_use]
    pub(crate) fn status_is_compress_card(&self) -> bool {
        self.empty.has_css_class("compress-card")
            && self.pages.visible_child_name().as_deref() == Some("none")
            && self
                .empty
                .child()
                .is_some_and(|child| child.has_css_class("compress-card"))
    }

    pub(crate) fn show_none(&self, title: &str, description: &str) {
        self.prepare_empty_page(title, description);
        self.empty.set_child(None::<&gtk::Widget>);
        self.empty.set_icon_name(Some("document-open-symbolic"));
    }

    /// Blank figure value so the two bands keep their height while the count runs.
    pub(crate) const TALLY_VALUE_HOLD: &'static str = "\u{00a0}";

    /// Title of the empty-selection report.
    pub(crate) const REPO_DATA_TITLE: &'static str = "Repository data";

    /// Folder name and folder icon. The two bands are reserved immediately.
    /// A 16px spinner joins that block only if the count is still running.
    pub(crate) fn show_folder_loading(&self, name: &str) {
        self.begin_tally_bands(name, "folder-symbolic", true);
    }

    /// Folder name, folder icon, and size then text. The file count stays.
    pub(crate) fn show_folder_counts(&self, name: &str, tally: &crate::workdir::FolderTally) {
        self.finish_tally_bands(name, "folder-symbolic", true, tally);
    }

    /// File-count title. The document icon stays. The file count is not repeated.
    pub(crate) fn show_files_size_loading(&self, title: &str) {
        self.begin_tally_bands(title, "document-open-symbolic", false);
    }

    /// File-count title and size then text. The document icon stays.
    pub(crate) fn show_files_size_total(&self, title: &str, tally: &crate::workdir::FolderTally) {
        self.finish_tally_bands(title, "document-open-symbolic", false, tally);
    }

    /// Count title and folder icon. The file count stays because a folder is in the set.
    pub(crate) fn show_mixed_picks_loading(&self, title: &str) {
        self.begin_tally_bands(title, "folder-symbolic", true);
    }

    /// Count title, folder icon, and size then text.
    pub(crate) fn show_mixed_picks_counts(&self, title: &str, tally: &crate::workdir::FolderTally) {
        self.finish_tally_bands(title, "folder-symbolic", true, tally);
    }

    /// Repository report. The two bands are reserved immediately.
    pub(crate) fn show_repo_loading(&self) {
        self.prepare_empty_page(Self::REPO_DATA_TITLE, "");
        self.empty.set_icon_name(Some("folder-symbolic"));
        self.empty.add_css_class("repo-data-hero");
        self.mount_repo_page(None);
        if !self.repo_search_showing() {
            self.set_repo_copy_ready(false, false);
        }
        self.repo_search_open_button().set_visible(true);
        self.arm_tally_spinner();
    }

    /// Repository report with size, then text. Files and folders stay off.
    pub(crate) fn show_repo_counts(&self, tally: &crate::workdir::RepoTally) {
        self.prepare_empty_page(Self::REPO_DATA_TITLE, "");
        self.empty.set_icon_name(Some("folder-symbolic"));
        self.empty.add_css_class("repo-data-hero");
        self.mount_repo_page(Some(tally));
        if !self.repo_search_showing() {
            self.set_repo_copy_ready(false, true);
        }
        self.repo_search_open_button().set_visible(true);
    }

    fn mount_repo_page(&self, tally: Option<&crate::workdir::RepoTally>) {
        let page = gtk::Box::new(gtk::Orientation::Vertical, 24);
        page.set_hexpand(true);
        page.append(&Self::tally_figures_box(&Self::repo_figure_bands(tally)));
        self.empty.set_child(Some(&page));
    }

    fn repo_pages(&self) -> gtk::Stack {
        let mut next = self.empty.parent();
        while let Some(widget) = next {
            if widget.has_css_class("repo-report-pages") {
                return widget.downcast::<gtk::Stack>().expect("repository pages");
            }
            next = widget.parent();
        }
        panic!("repository pages");
    }

    /// Search sheet. The file list is built into this box the first time search opens.
    pub(crate) fn repo_search_host(&self) -> gtk::Box {
        self.repo_search_host.clone()
    }

    pub(crate) fn repo_search_open_button(&self) -> gtk::Button {
        let data = self
            .repo_pages()
            .child_by_name("data")
            .expect("repository data page");
        find_class_button(&data, "repo-search-open").expect("repository search")
    }

    pub(crate) fn remember_repo_copy_button(&self, button: &gtk::Button) {
        self.repo_copy_button.replace(Some(button.clone()));
    }

    pub(crate) fn repo_search_bar_widget(&self) -> gtk::Widget {
        self.repo_search_bar.clone()
    }

    pub(crate) fn repo_search_share(&self) -> Rc<Cell<f64>> {
        self.repo_search_share.clone()
    }

    /// Count and Copy leave the search page and sit on the results half.
    pub(crate) fn place_repo_search_file_bar(&self, count: &gtk::Label, copy: &gtk::Button) {
        reparent_into(&self.repo_search_count_slot, count);
        reparent_into(&self.repo_search_copy_slot, copy);
        count.set_margin_bottom(0);
        count.set_valign(gtk::Align::Center);
    }

    /// Open sits on the preview half of the same bar.
    pub(crate) fn place_repo_search_open(&self, open: &gtk::Button) {
        reparent_into(&self.repo_search_open_slot, open);
    }

    /// Close on the file bar. The Files tab runs `close_repo_search`.
    pub(crate) fn connect_repo_search_close(&self, f: impl Fn() + 'static) {
        *self.on_repo_search_close.borrow_mut() = Some(Rc::new(f));
    }

    /// Search owns the file bar. Document controls hide until search leaves.
    fn conceal_file_bar_for_search(&self) {
        if !self.repo_search_showing() {
            return;
        }
        if !self.repo_search_bar.get_visible() {
            self.search_held_md.set(self.md_mode.get_visible());
        }
        self.header_row.set_visible(true);
        self.header_row.set_margin_start(0);
        self.header_row.set_margin_end(0);
        self.header_row.set_margin_top(0);
        self.header_row.set_margin_bottom(0);
        self.repo_search_bar.set_visible(true);
        self.nav_back.set_visible(false);
        self.nav_back_sizer.set_visible(false);
        self.nav_forward.set_visible(false);
        self.nav_forward_sizer.set_visible(false);
        self.path_stack.set_visible(false);
        self.path_slot.set_visible(false);
        self.path_slot.set_can_target(false);
        self.header_pin.set_visible(false);
        self.versions.set_visible(false);
        self.image_measure.set_visible(false);
        self.versions_sizer.set_visible(false);
        self.undo.set_visible(false);
        self.undo_sizer.set_visible(false);
        self.redo.set_visible(false);
        self.redo_sizer.set_visible(false);
        self.md_mode.set_visible(false);
        self.md_mode_sizer.set_visible(false);
        self.index_btn.set_visible(false);
        self.index_sizer.set_visible(false);
        self.pdf_settings.set_visible(false);
        self.pdf_settings_sizer.set_visible(false);
        self.gitignore.button.set_visible(false);
        self.gitignore.sizer.set_visible(false);
        self.edited_bar.set_visible(false);
        self.edited_panel.set_visible(false);
    }

    /// The covered page paints its own header. Nothing here is forced on.
    fn restore_file_bar_after_search(&self) {
        let held_md = self.search_held_md.get();
        self.repo_search_bar.set_visible(false);
        self.header_row.set_margin_start(8);
        self.header_row.set_margin_end(FILE_CHROME_END_PAD);
        self.header_row.set_margin_top(FILE_CHROME_TOP_PAD);
        self.header_row.set_margin_bottom(FILE_CHROME_BOTTOM_PAD);
        self.path_stack.set_visible(true);
        let path = self.header_path.borrow().clone();
        let tip = self.header.tooltip_text().map(|text| text.to_string());
        self.set_path_header(&path, tip.as_deref());
        if held_md {
            self.set_md_mode_chrome(true);
        }
        self.sync_tools_header_chrome();
        self.sync_index_visible();
        self.sync_gitignore_button(None);
        self.sync_edited_bar_use();
        if self.edited_open.get() && self.edited_bar.is_visible() {
            self.edited_panel.set_visible(true);
        }
    }

    pub(crate) fn repo_copy_button_opt(&self) -> Option<gtk::Button> {
        self.repo_copy_button.borrow().clone()
    }

    #[cfg(test)]
    pub(crate) fn repo_copy_button(&self) -> gtk::Button {
        self.repo_copy_button_opt().expect("repository copy")
    }

    /// Leave search and show the preview that was up when it opened.
    pub(crate) fn park_repo_on_data(&self) {
        let was_open = self.repo_search_showing();
        if was_open {
            let back = self
                .repo_search_return
                .borrow()
                .clone()
                .unwrap_or_else(|| "none".to_string());
            self.pages.set_visible_child_name(&back);
        }
        if let Some(button) = self.repo_copy_button_opt() {
            button.set_visible(false);
        }
        self.repo_search_open_button()
            .set_visible(self.empty.has_css_class("repo-data-hero"));
        if was_open {
            self.restore_file_bar_after_search();
            self.emit_repo_search_page();
        }
    }

    /// Take the preview slot. The page underneath is remembered.
    pub(crate) fn show_repo_search(&self) {
        if self.repo_search_showing() {
            return;
        }
        let current = self.pages.visible_child_name().map(|name| name.to_string());
        self.repo_search_return.replace(current);
        self.pages.set_visible_child_name("search");
        self.conceal_file_bar_for_search();
        self.emit_repo_search_page();
    }

    pub(crate) fn repo_search_showing(&self) -> bool {
        self.pages.visible_child_name().as_deref() == Some("search")
    }

    /// Runs when search becomes the preview, or when that page leaves.
    pub(crate) fn connect_repo_search_page(&self, handler: impl Fn(bool) + 'static) {
        self.repo_search_page.replace(Some(Rc::new(handler)));
    }

    fn emit_repo_search_page(&self) {
        let showing = self.repo_search_showing();
        let handler = self.repo_search_page.borrow().clone();
        if let Some(handler) = handler {
            handler(showing);
        }
    }

    /// Visible preview page, including search.
    #[cfg(test)]
    pub(crate) fn preview_page_name(&self) -> Option<String> {
        self.pages.visible_child_name().map(|name| name.to_string())
    }

    /// Page search is covering. Search itself reports the page it will return to.
    fn covered_page_is(&self, name: &str) -> bool {
        if self.repo_search_showing() {
            return self.repo_search_return.borrow().as_deref() == Some(name);
        }
        self.pages.visible_child_name().as_deref() == Some(name)
    }

    /// Show `name`, or remember it while search is the visible page.
    fn present_preview_page(&self, name: &str) {
        if self.repo_search_showing() {
            self.repo_search_return.replace(Some(name.to_string()));
            return;
        }
        self.pages.set_visible_child_name(name);
    }

    /// Return key focus to the preview that stayed under the sheet.
    pub(crate) fn focus_covered_preview(&self) {
        if self.compare_showing() {
            let _ = self.compare_left_view.grab_focus();
            return;
        }
        if self.work_page_showing() {
            let _ = self.view.grab_focus();
        }
    }

    /// Copy belongs to the search page. The figures page keeps it hidden.
    pub(crate) fn set_repo_copy_ready(&self, showing: bool, ready: bool) {
        let Some(button) = self.repo_copy_button_opt() else {
            return;
        };
        button.set_visible(showing);
        button.set_sensitive(ready);
    }

    /// Repository bands. A missing tally keeps the blank values.
    #[must_use]
    pub(crate) fn repo_figure_bands(
        tally: Option<&crate::workdir::RepoTally>,
    ) -> [Vec<crate::workdir::TallyFigure>; 2] {
        let [mut size, mut text] = crate::workdir::repository_tally_bands(
            tally.unwrap_or(&crate::workdir::RepoTally::default()),
        );
        if tally.is_none() {
            let hold = Self::TALLY_VALUE_HOLD.to_string();
            for figure in size.iter_mut().chain(text.iter_mut()) {
                figure.value.clone_from(&hold);
            }
        }
        [size, text]
    }

    /// The two bands, shared by the status page and the repository sheet.
    #[must_use]
    pub(crate) fn tally_figures_box(bands: &[Vec<crate::workdir::TallyFigure>; 2]) -> gtk::Box {
        let figures = gtk::Box::new(gtk::Orientation::Vertical, 18);
        figures.set_halign(gtk::Align::Center);
        figures.set_hexpand(true);
        figures.set_can_focus(false);
        figures.add_css_class("tally-figures");
        figures.append(&Self::tally_band(&bands[0]));
        figures.append(&Self::tally_band(&bands[1]));
        figures
    }

    fn begin_tally_bands(&self, title: &str, icon: &str, include_files: bool) {
        self.prepare_empty_page(title, "");
        self.empty.set_icon_name(Some(icon));
        self.mount_tally_figures(include_files, None);
        self.arm_tally_spinner();
    }

    fn arm_tally_spinner(&self) {
        let gen = self.tally_spin_gen.get();
        let pane = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(150), move || {
            if pane.tally_spin_gen.get() != gen {
                return;
            }
            pane.show_tally_line_spinner();
        });
    }

    fn finish_tally_bands(
        &self,
        title: &str,
        icon: &str,
        include_files: bool,
        tally: &crate::workdir::FolderTally,
    ) {
        self.prepare_empty_page(title, "");
        self.empty.set_icon_name(Some(icon));
        self.mount_tally_figures(include_files, Some(tally));
    }

    fn mount_tally_figures(
        &self,
        include_files: bool,
        tally: Option<&crate::workdir::FolderTally>,
    ) {
        let hold = Self::TALLY_VALUE_HOLD.to_string();
        let [mut size, mut text] = crate::workdir::selection_tally_bands(
            tally.unwrap_or(&crate::workdir::FolderTally::default()),
            include_files,
        );
        if tally.is_none() {
            for figure in size.iter_mut().chain(text.iter_mut()) {
                figure.value.clone_from(&hold);
            }
        }
        self.mount_tally_bands(&[size, text]);
    }

    fn mount_tally_bands(&self, bands: &[Vec<crate::workdir::TallyFigure>; 2]) {
        self.empty.set_child(Some(&Self::tally_figures_box(bands)));
    }

    fn tally_band(figures: &[crate::workdir::TallyFigure]) -> adw::WrapBox {
        let band = adw::WrapBox::new();
        band.set_halign(gtk::Align::Center);
        band.set_hexpand(true);
        band.set_align(0.5);
        band.set_justify(adw::JustifyMode::None);
        band.set_child_spacing(24);
        band.set_line_spacing(8);
        band.set_wrap_policy(adw::WrapPolicy::Natural);
        band.set_can_focus(false);
        band.add_css_class("tally-band");
        for figure in figures {
            band.append(&Self::tally_metric(figure.label, &figure.value));
        }
        band
    }

    fn tally_metric(caption: &str, value: &str) -> gtk::Box {
        let metric = gtk::Box::new(gtk::Orientation::Vertical, 2);
        metric.set_halign(gtk::Align::Center);
        metric.set_can_focus(false);
        metric.add_css_class("tally-metric");
        let caption_label = gtk::Label::new(Some(caption));
        caption_label.add_css_class("dim-label");
        caption_label.add_css_class("caption");
        caption_label.set_halign(gtk::Align::Center);
        let value_label = gtk::Label::new(Some(value));
        value_label.add_css_class("tally-value");
        value_label.set_halign(gtk::Align::Center);
        metric.append(&caption_label);
        metric.append(&value_label);
        metric
    }

    fn dismiss_tally_spinner(&self) {
        let gen = self.tally_spin_gen.get().wrapping_add(1);
        self.tally_spin_gen.set(gen);
        self.tally_spin.stop();
        self.tally_spin.set_visible(false);
    }

    fn show_tally_line_spinner(&self) {
        self.tally_spin.set_visible(true);
        self.tally_spin.start();
        self.place_tally_spinner();
    }

    fn place_tally_spinner(&self) {
        let Some(root) = self.empty.child() else {
            return;
        };
        let figures = find_tally_figures(&root).unwrap_or(root);
        let Some(host) = self.tally_spin.parent() else {
            return;
        };
        let Some(bounds) = figures.compute_bounds(&host) else {
            return;
        };
        let y = bounds.y().round() as i32;
        let height = bounds.height().round() as i32;
        let top = y + (height - 16) / 2;
        self.tally_spin.set_margin_top(top.max(0));
    }

    fn pin_description_line(&self, one_line: bool) {
        let Some(label) = status_part(&self.empty, "description")
            .and_then(|widget| widget.downcast::<gtk::Label>().ok())
        else {
            return;
        };
        if one_line {
            label.set_wrap(false);
            label.set_lines(1);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        } else {
            label.set_wrap(true);
            label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            label.set_lines(-1);
            label.set_ellipsize(gtk::pango::EllipsizeMode::None);
        }
    }

    fn prepare_empty_page(&self, title: &str, description: &str) {
        if self.compare_exit_can_slide() {
            let pane = self.clone();
            let title = title.to_string();
            let description = description.to_string();
            self.play_compare_close_slide(Rc::new(move || {
                pane.prepare_empty_page(&title, &description);
            }));
            return;
        }
        self.dismiss_tally_spinner();
        self.empty.remove_css_class("repo-data-hero");
        self.empty.remove_css_class("compress-card");
        self.empty.remove_css_class("zip-facts");
        self.clear_zip_action();
        // Search is the visible preview. Refresh the figures underneath it
        // without leaving that page or dropping the file it covers.
        if self.repo_search_showing() {
            let _unchanged = crate::window::set_empty_copy(&self.empty, title, description);
            return;
        }
        self.park_repo_on_data();
        self.set_repo_copy_ready(false, false);
        self.pin_description_line(false);
        self.pending_compare_scroll.set(None);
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
        self.sync_markdown_print_chord();
        // Nothing is selected. A clean file's buffer and its three text copies go.
        // A file with unsaved edits stays.
        self.drop_clean_undo_files();
        self.release_buffer_lease_if_empty();
    }

    pub(crate) fn empty_page_title(&self) -> String {
        self.empty.title().to_string()
    }

    #[cfg(test)]
    pub(crate) fn empty_page_child(&self) -> Option<gtk::Widget> {
        self.empty.child()
    }

    #[cfg(test)]
    pub(crate) fn empty_page_icon_name(&self) -> Option<String> {
        self.empty.icon_name().map(|name| name.to_string())
    }

    #[cfg(test)]
    pub(crate) fn empty_page_is_spinner(&self) -> bool {
        self.tally_spin.is_visible() && self.tally_spin.is_spinning()
    }

    #[cfg(test)]
    pub(crate) fn empty_page_child_unset(&self) -> bool {
        self.empty.child().is_none()
    }

    #[cfg(test)]
    pub(crate) fn reveal_tally_line_spinner(&self) {
        self.show_tally_line_spinner();
    }

    #[cfg(test)]
    pub(crate) fn tally_spinner_request(&self) -> (i32, i32) {
        (
            self.tally_spin.width_request(),
            self.tally_spin.height_request(),
        )
    }

    #[cfg(test)]
    pub(crate) fn empty_page_figures_height(&self) -> i32 {
        let Some(child) = self.empty.child() else {
            return 0;
        };
        let (_min, natural, _, _) = child.measure(gtk::Orientation::Vertical, -1);
        natural
    }

    #[cfg(test)]
    pub(crate) fn empty_page_icon_title_y(&self) -> Option<(f32, f32)> {
        let page = self.empty.clone().upcast::<gtk::Widget>();
        let icon = status_part(&self.empty, "icon")?;
        let title = status_part(&self.empty, "title")?;
        let icon_y = icon.compute_bounds(&page)?.y();
        let title_y = title.compute_bounds(&page)?.y();
        Some((icon_y, title_y))
    }

    #[cfg(test)]
    pub(crate) fn empty_page_lines(&self) -> String {
        self.empty
            .child()
            .and_then(|child| child.downcast::<gtk::Label>().ok())
            .map(|label| label.text().to_string())
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub(crate) fn empty_page_description(&self) -> String {
        self.empty
            .description()
            .map(|text| text.to_string())
            .unwrap_or_default()
    }

    /// Caption and value labels on the status-page figures, in reading order.
    #[cfg(test)]
    pub(crate) fn empty_page_figure_labels(&self) -> Vec<String> {
        fn walk(widget: &gtk::Widget, out: &mut Vec<String>) {
            if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                out.push(label.label().to_string());
            }
            let mut next = widget.first_child();
            while let Some(child) = next {
                walk(&child, out);
                next = child.next_sibling();
            }
        }
        let mut out = Vec::new();
        if let Some(child) = self.empty.child() {
            let figures = find_tally_figures(child.upcast_ref()).unwrap_or(child);
            walk(figures.upcast_ref(), &mut out);
        }
        out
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

    pub(crate) fn on_zip_extract(&self, extract: Rc<dyn Fn(PathBuf)>) {
        *self.zip_extract.borrow_mut() = Some(extract);
    }

    fn sync_binary_action(&self, rel: &Path) {
        let zip = crate::worktree::compress::is_zip_name(rel);
        self.binary.set_icon_name(Some(if zip {
            "package-x-generic-symbolic"
        } else {
            "folder-documents-symbolic"
        }));
        let Some(button) = self
            .binary
            .child()
            .and_then(|child| child.downcast::<gtk::Button>().ok())
        else {
            return;
        };
        let label = if zip { "Extract" } else { "Open" };
        button.set_label(label);
        button.set_tooltip_text(Some(label));
    }

    pub(crate) fn note_native_root(&self, root: &Path) {
        *self.native_root.borrow_mut() = Some(root.to_path_buf());
    }

    pub(crate) fn show_binary(
        &self,
        rel: &Path,
        display_path: &str,
        abs_tooltip: Option<&str>,
        message: &str,
    ) {
        if crate::worktree::compress::is_zip_name(rel) {
            self.show_zip_facts(rel, display_path, abs_tooltip);
            return;
        }
        if self.compare_exit_can_slide() {
            let pane = self.clone();
            let rel = rel.to_path_buf();
            let display_path = display_path.to_string();
            let tooltip = abs_tooltip.map(str::to_string);
            let message = message.to_string();
            self.play_compare_close_slide(Rc::new(move || {
                pane.show_binary(&rel, &display_path, tooltip.as_deref(), &message);
            }));
            return;
        }
        self.clear_compare_page();
        self.release_embedded_help();
        self.hide_find();
        self.clear_buffer();
        self.set_path_header(display_path, abs_tooltip);
        self.current_rel.borrow_mut().replace(rel.to_path_buf());
        self.sync_gitignore_button(None);
        self.refresh_edited_menu();
        self.binary.set_description(Some(message));
        self.sync_binary_action(rel);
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
        self.sync_markdown_print_chord();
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

    /// Finished zip. Same two bands as the compress card, with the final sizes.
    fn show_zip_facts(&self, rel: &Path, display_path: &str, abs_tooltip: Option<&str>) {
        if self.compare_exit_can_slide() {
            let pane = self.clone();
            let rel = rel.to_path_buf();
            let display_path = display_path.to_string();
            let tooltip = abs_tooltip.map(str::to_string);
            self.play_compare_close_slide(Rc::new(move || {
                pane.show_zip_facts(&rel, &display_path, tooltip.as_deref());
            }));
            return;
        }
        if self.zip_facts_showing(rel) {
            return;
        }
        let gen = self.zip_report_gen.get().wrapping_add(1);
        self.zip_report_gen.set(gen);
        let title = rel
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(display_path);
        let (files, files_value) = Self::tally_value_metric("Files", "…");
        let (saved, saved_value) = Self::tally_value_metric("Saved", "…");
        let (source, source_value) = Self::tally_value_metric("Source", "…");
        let (plain, plain_value) = Self::tally_value_metric("Uncompressed", "…");
        let (zip_size, zip_value) = Self::tally_value_metric("Compressed", "…");
        let (ratio, ratio_value) = Self::tally_value_metric("Ratio", "…");
        let figures = gtk::Box::new(gtk::Orientation::Vertical, 18);
        figures.set_halign(gtk::Align::Center);
        figures.set_hexpand(true);
        figures.set_can_focus(false);
        figures.add_css_class("tally-figures");
        figures.add_css_class("zip-facts");
        figures.append(&Self::tally_value_band(&[files, saved, source]));
        figures.append(&Self::tally_value_band(&[plain, zip_size, ratio]));
        let button = self.zip_extract_button();
        self.show_status_child(title, "package-x-generic-symbolic", figures.upcast_ref());
        self.empty.add_css_class("zip-facts");
        self.place_zip_action(&button);
        self.set_path_header(display_path, abs_tooltip);
        self.current_rel.borrow_mut().replace(rel.to_path_buf());
        self.sync_gitignore_button(None);
        self.refresh_edited_menu();
        self.sync_file_versions(false, false);
        self.sync_file_nav();
        self.sync_undo_redo();
        self.sync_markdown_print_chord();
        self.spawn_zip_facts(
            rel,
            gen,
            files_value,
            saved_value,
            source_value,
            plain_value,
            zip_value,
            ratio_value,
        );
    }

    fn zip_facts_showing(&self, rel: &Path) -> bool {
        self.current_rel.borrow().as_deref() == Some(rel)
            && self.empty.has_css_class("zip-facts")
            && self.pages.visible_child_name().as_deref() == Some("none")
            && self
                .empty
                .child()
                .is_some_and(|child| child.has_css_class("zip-facts"))
    }

    fn zip_extract_button(&self) -> gtk::Button {
        let button = gtk::Button::with_label("Extract");
        button.set_halign(gtk::Align::Center);
        let pane = self.clone();
        button.connect_clicked(move |_| {
            let Some(rel) = pane.current_rel.borrow().clone() else {
                return;
            };
            let Some(extract) = pane.zip_extract.borrow().clone() else {
                return;
            };
            extract(rel);
        });
        button
    }

    fn spawn_zip_facts(
        &self,
        rel: &Path,
        gen: u64,
        files: gtk::Label,
        saved: gtk::Label,
        source: gtk::Label,
        plain: gtk::Label,
        zip_size: gtk::Label,
        ratio: gtk::Label,
    ) {
        let Some(root) = self.native_root.borrow().clone() else {
            Self::paint_zip_facts_missing(&files, &saved, &source, &plain, &zip_size, &ratio);
            return;
        };
        let rel = rel.to_path_buf();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::worktree::compress::read_zip_facts(&root, &rel));
        });
        let pane = self.clone();
        glib::timeout_add_local(Duration::from_millis(40), move || {
            if pane.zip_report_gen.get() != gen {
                return glib::ControlFlow::Break;
            }
            match rx.try_recv() {
                Ok(Ok(facts)) => {
                    files.set_label(&crate::worktree::compress::files_label(facts.files));
                    saved.set_label(&crate::worktree::compress::saved_label(&facts));
                    source.set_label(&facts.source);
                    plain.set_label(&crate::workdir::format_byte_size(facts.uncompressed));
                    zip_size.set_label(&crate::workdir::format_byte_size(facts.compressed));
                    ratio.set_label(&crate::worktree::compress::size_share_label(
                        facts.compressed,
                        facts.uncompressed,
                    ));
                    glib::ControlFlow::Break
                }
                Ok(Err(_)) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    Self::paint_zip_facts_missing(
                        &files, &saved, &source, &plain, &zip_size, &ratio,
                    );
                    glib::ControlFlow::Break
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            }
        });
    }

    fn paint_zip_facts_missing(
        files: &gtk::Label,
        saved: &gtk::Label,
        source: &gtk::Label,
        plain: &gtk::Label,
        zip_size: &gtk::Label,
        ratio: &gtk::Label,
    ) {
        for label in [files, saved, source, plain, zip_size, ratio] {
            label.set_label("—");
        }
    }

    fn tally_value_metric(caption: &str, value: &str) -> (gtk::Box, gtk::Label) {
        let metric = gtk::Box::new(gtk::Orientation::Vertical, 2);
        metric.set_halign(gtk::Align::Center);
        metric.set_can_focus(false);
        metric.add_css_class("tally-metric");
        let caption_label = gtk::Label::new(Some(caption));
        caption_label.add_css_class("dim-label");
        caption_label.add_css_class("caption");
        caption_label.set_halign(gtk::Align::Center);
        let value_label = gtk::Label::new(Some(value));
        value_label.add_css_class("tally-value");
        value_label.set_halign(gtk::Align::Center);
        metric.append(&caption_label);
        metric.append(&value_label);
        (metric, value_label)
    }

    fn tally_value_band(metrics: &[gtk::Box]) -> adw::WrapBox {
        let band = adw::WrapBox::new();
        band.set_halign(gtk::Align::Center);
        band.set_hexpand(true);
        band.set_align(0.5);
        band.set_justify(adw::JustifyMode::None);
        band.set_child_spacing(24);
        band.set_line_spacing(8);
        band.set_wrap_policy(adw::WrapPolicy::Natural);
        band.set_can_focus(false);
        band.add_css_class("tally-band");
        for metric in metrics {
            band.append(metric);
        }
        band
    }

    pub(crate) fn set_image_file_commands(
        &self,
        commands: crate::preview::media_view::ImageFileCommands,
    ) {
        self.media.set_image_file_commands(commands);
    }

    /// Escape while Measure is on. A rectangle clears first. The next press releases the file.
    pub(crate) fn image_measure_escape(&self) -> crate::preview::media_view::MeasureEscape {
        self.media.measure_escape()
    }

    /// Plain M while a still image is open. Other files leave the key alone.
    pub(crate) fn toggle_image_measure(&self) -> bool {
        if !self.media.is_still_image() {
            return false;
        }
        self.media.set_measure_mode(!self.media.measure_is_on());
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
        if self.compare_exit_can_slide() {
            let pane = self.clone();
            let rel = rel.to_path_buf();
            let display_path = display_path.to_string();
            let tooltip = abs_tooltip.map(str::to_string);
            self.play_compare_close_slide(Rc::new(move || {
                pane.finish_media_page(&rel, &display_path, tooltip.as_deref(), kind, sides);
            }));
            return;
        }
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
        self.present_preview_page("media");
        self.sync_file_versions(true, false);
        self.sync_file_nav();
        self.sync_markdown_print_chord();
        self.sync_undo_redo();
    }

    /// Remember the source-preview line Repository search should open on.
    pub(crate) fn queue_repo_open_line(&self, line: i32) {
        self.open_line.set(line.max(0));
    }

    /// Take the queued line. A later open does not reuse it.
    pub(crate) fn take_repo_open_line(&self) -> i32 {
        self.open_line.replace(0)
    }

    pub(crate) fn repo_open_line_pending(&self) -> bool {
        self.open_line.get() > 0
    }

    /// Compare is leaving through its slide, and `show_file` will run again.
    pub(crate) fn repo_compare_close_pending(&self) -> bool {
        self.compare_exit.borrow().is_some()
    }

    pub(crate) fn place_repo_open_line(&self, line: i32) {
        if line <= 0 {
            self.clear_open_anchor();
            return;
        }
        place_editor_open_line(&self.view, &self.file_scroll, line);
        if let Some(iter) = self.view.buffer().iter_at_line(line) {
            self.open_anchor_y.set(self.view.iter_location(&iter).y());
        }
        self.open_anchor.set(line);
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
        if !self.acquire_buffer_lease(workdir) {
            self.cancel_editor_stream();
            return;
        }
        if self.compare_exit_can_slide() {
            self.paint_compare_exit_left(display_path, text);
            let pane = self.clone();
            let rel = rel.to_path_buf();
            let display_path = display_path.to_string();
            let tooltip = abs_tooltip.map(str::to_string);
            let text = text.to_string();
            let language_path = language_path.to_path_buf();
            let workdir = workdir.map(Path::to_path_buf);
            self.play_compare_close_slide(Rc::new(move || {
                pane.show_file(
                    &rel,
                    &display_path,
                    tooltip.as_deref(),
                    &text,
                    &language_path,
                    workdir.as_deref(),
                );
            }));
            return;
        }
        self.end_reload_scroll();
        // Paint the new name before the pair header gives the path slot back.
        // An empty path there is the idle Worklist label.
        self.set_path_header(display_path, abs_tooltip);
        let carried_back = self.detach_compare_preview(rel);
        if carried_back.is_some() {
            self.preserve_main_preview.set(true);
        } else {
            self.preserve_main_preview.set(false);
            self.carried_from_right.set(-1);
        }
        self.clear_compare_page();
        let carried_home = carried_back.is_some() && preview_box_has_body(&self.md_box);
        if carried_home {
            self.md_painted.replace(Some(text.to_string()));
        } else if !preview_box_has_body(&self.md_box) {
            self.preserve_main_preview.set(false);
            self.md_painted.replace(None);
        }
        self.release_embedded_help();
        let stream = self.take_editor_stream();
        if stream.is_none() {
            self.cancel_editor_stream();
        }
        let language =
            sourceview5::LanguageManager::default().guess_language(Some(language_path), None);
        let reused = self.reuse_file_buffer(rel);
        let mut adopted_disk = false;
        if reused {
            if stream.is_some() {
                self.cancel_editor_stream();
            }
            let saved = self.original.borrow().clone();
            let clean = saved.as_deref() == Some(self.buffer_text().as_str());
            if clean && self.buffer_text() != text {
                self.adopt_reused_disk(rel, text);
                adopted_disk = true;
            }
        } else {
            self.load_file_buffer(rel, text, language.as_ref(), workdir, stream);
            if carried_back.is_none() {
                editor_place_insert_start(&self.live());
            }
        }
        if let Some(back) = carried_back.as_ref() {
            let iter = self.live().iter_at_offset(back.cursor.max(0));
            self.live().place_cursor(&iter);
        }
        let loading = !reused && stream.is_some();
        let restore = self.pending_scroll.take();
        if loading {
            self.stash_stream_scroll(restore);
        }
        let carried_scroll = carried_back
            .as_ref()
            .is_some_and(|back| back.editor_y > 0.5 || back.preview_y > 0.5);
        let keep_scroll =
            carried_scroll || restore.is_some_and(|(editor, viewer)| editor > 0 || viewer > 0);
        // A new generation stops the previous file's pin. Zero leaves Back / Forward alone.
        let gen = self.open_top_gen.get().wrapping_add(1).max(1);
        if !keep_scroll {
            let open_line = self.open_line.replace(0);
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
                open_line,
                self.open_anchor.clone(),
                self.open_anchor_y.clone(),
            );
        } else {
            self.open_line.set(0);
            self.clear_open_anchor();
            self.restore_gen.set(self.restore_gen.get().wrapping_add(1));
            self.open_top_gen.set(0);
        }
        if self.editing_frozen.get() {
            self.set_editable_view(false);
        } else if loading || self.blocks_edit() {
            self.set_view_loading(true);
        } else {
            self.set_editable_view(true);
        }
        self.preview_host.close(self);
        self.media.clear();
        self.media_stamp.set(None);
        self.set_path_header(display_path, abs_tooltip);
        self.current_rel.borrow_mut().replace(rel.to_path_buf());
        if adopted_disk {
            if let Some(root) = workdir {
                if let Some(mtime) = disk_mtime_of(root, rel) {
                    self.set_file_mtime(mtime, true);
                }
            }
        }
        self.sync_gitignore_button(workdir);
        self.refresh_edited_menu();
        self.md_workdir
            .replace(workdir.map(std::path::Path::to_path_buf));
        if paths::is_markdown_path(rel) {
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
            if self.preview_visible() && !loading && !carried_home {
                self.rebuild_markdown_preview();
            }
            // Loading finishes the scroll later. A pending heading owns it.
            if !loading && !keep_fragment {
                if let Some(back) = carried_back.as_ref() {
                    self.clear_open_anchor();
                    self.open_top_gen.set(0);
                    self.md_nav
                        .md_scroll
                        .vadjustment()
                        .set_value(back.preview_y);
                    self.scroll_editor_to(back.editor_y);
                } else if let Some((editor, viewer)) = restore.filter(|_| keep_scroll) {
                    self.viewer_ignore.set(2);
                    self.last_anchor.set(ScrollAnchor::ratio(
                        f64::from(editor) / f64::from(crate::workdir::SCROLL_PLACE_MAX),
                    ));
                    self.schedule_editor_scroll_place(editor);
                    schedule_scrolled_place(self.md_nav.md_scroll.clone(), viewer);
                } else {
                    self.viewer_ignore.set(2);
                    self.last_anchor.set(ScrollAnchor::ratio(0.0));
                    editor_scroll_to_top(&self.md_nav.md_scroll);
                    let scroll = self.md_nav.md_scroll.clone();
                    glib::idle_add_local_once(move || editor_scroll_to_top(&scroll));
                }
            }
            self.md_nav.fill_scroll.set(PreviewFillScroll::Preserve);
        } else {
            self.show_work_page(false);
            self.set_preview_pane_visible(false);
            self.set_editor_pane_visible(true);
            // The Tools markdown cover turns targeting off so the editor
            // does not take the wheel. A source file is that target again.
            self.file_scroll.set_can_target(true);
            self.md_index.set_headings(Vec::new());
            self.sync_index_visible();
            if !loading {
                if let Some((editor, _)) = restore.filter(|_| keep_scroll) {
                    self.schedule_editor_scroll_place(editor);
                }
            }
            let shown = self.buffer_text();
            let bytes = shown.into_bytes();
            if !loading {
                let _opened = self
                    .preview_host
                    .open(self, rel, Some(&bytes), &bytes, false);
            }
        }
        self.sync_dirty();
        self.sync_file_versions(true, false);
        self.sync_file_nav();
        self.sync_markdown_print_chord();
        self.sync_md_helper();
    }

    /// Paint embedded help in the preview pane. The editor stays hidden and the text is not a file.
    /// **Icon info** writes `.git-mgr/data/README.md` instead of calling this.
    #[allow(dead_code)]
    pub(crate) fn show_repository_icon_help(&self, markdown: &str) {
        if self.compare_exit_can_slide() {
            let pane = self.clone();
            let markdown = markdown.to_string();
            self.play_compare_close_slide(Rc::new(move || {
                pane.show_repository_icon_help(&markdown);
            }));
            return;
        }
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
        self.sync_markdown_print_chord();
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

    /// Paint the preview after the header frame that gives the toolbar a width.
    /// The parse does not run on the mode-switch turn.
    fn schedule_preview_after_column(&self) {
        if self.embedded_help.get() || self.preview_layout_wait.get() {
            return;
        }
        self.preview_layout_wait.set(true);
        let pane = self.clone();
        let tries = Rc::new(Cell::new(0u8));
        self.header_row.add_tick_callback(move |header, _| {
            let n = tries.get().saturating_add(1);
            tries.set(n);
            let helper_w = pane.md_helper.group.width();
            let undo_w = pane.undo.width();
            let icons = helper_w > 1 || undo_w > 1;
            let no_width = header.width() <= 1 && n >= 2;
            if (header.width() > 1 && icons) || no_width || n >= 8 {
                pane.preview_layout_wait.set(false);
                pane.paint_markdown_preview();
                return gtk::glib::ControlFlow::Break;
            }
            gtk::glib::ControlFlow::Continue
        });
    }

    fn paint_markdown_preview(&self) {
        // A tick captured while the file was alone must not refill this box from
        // the scratch buffer once that same scroller is the left column.
        if self.embedded_help.get()
            || self.file1_preview_scroller_in_pair.get()
            || self.compare_showing()
        {
            return;
        }
        let text = self.buffer_text();
        let painted = self.md_painted.borrow().as_deref() == Some(text.as_str());
        if painted && preview_box_has_body(&self.md_box) {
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
            self.set_editor_pane_visible(true);
            self.view.grab_focus();
        }
    }

    /// Files-tree Enter. Preview becomes the editor. The caret takes the keyboard.
    pub(crate) fn focus_for_edit(&self) -> bool {
        if self.current_rel.borrow().is_none() {
            return false;
        }
        if self.repo_search_showing() || !self.work_page_showing() {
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
        self.covered_page_is("work")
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
            self.sync_md_helper();
            return;
        }
        if self.compare_showing() {
            self.sync_md_helper();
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
            self.sync_md_helper();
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
            self.sync_md_helper();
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
        self.set_preview_pane_visible(preview);
        self.set_editor_pane_visible(editor);
        self.md_split_layout.set_stack_full(stack);
        if stack {
            self.restack_covering_split(mode == MdViewMode::Editor);
        }
        self.file_scroll.set_can_target(mode != MdViewMode::Preview);
        self.md_nav
            .md_scroll
            .set_can_target(mode != MdViewMode::Editor);
        if mode == MdViewMode::Split {
            self.md_split_layout.layout_changed();
        }
        if preview && !self.embedded_help.get() {
            self.schedule_preview_after_column();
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
        self.sync_md_helper();
    }

    fn hold_embedded_preview(&self) {
        if !self.embedded_help.get() {
            return;
        }
        self.set_editor_pane_visible(false);
        self.file_scroll.set_can_target(false);
        self.set_preview_pane_visible(true);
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
    fn set_preview_pane_visible(&self, visible: bool) {
        self.md_nav.md_scroll.set_visible(visible);
        self.md_preview_host.set_visible(visible);
    }

    fn set_editor_pane_visible(&self, visible: bool) {
        self.file_scroll.set_visible(visible);
        self.view_wrap_host.set_visible(visible);
    }

    fn set_covering_split_view(&self, mode: MdViewMode) {
        self.set_preview_pane_visible(true);
        self.set_editor_pane_visible(true);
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
                self.md_split_layout.layout_changed();
                self.schedule_preview_after_column();
            }
        }
        self.sync_index_visible();
        self.sync_md_view_buttons();
        self.sync_md_split_pane_rule();
        self.sync_tools_header_chrome();
    }

    fn restack_covering_split(&self, editor_on_top: bool) {
        // The preview scroll lives in `md_preview_host`. Moving the scroll
        // itself fails: its parent is the hold, not the split.
        if editor_on_top {
            self.view_wrap_host
                .insert_after(&self.md_split, Some(&self.md_preview_host));
        } else {
            self.md_preview_host
                .insert_after(&self.md_split, Some(&self.view_wrap_host));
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
        if self.compare_showing() {
            self.sync_tools_column();
            self.sync_tools_header_chrome();
            self.sync_path_cap();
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

    /// Search uses the whole document. The Tools slide value stays in the snapshot.
    pub(crate) fn park_tools_inset_for_search(&self, document: Option<PreviewSlideLayout>) {
        if let Some(document) = document {
            document.set_progress(0.0);
        }
        self.chrome_slide.set_progress(0.0);
    }

    /// Put the Tools inset back. A static Split keeps the host full width.
    pub(crate) fn restore_tools_inset_after_search(
        &self,
        document: Option<PreviewSlideLayout>,
        progress: f64,
    ) {
        let document_progress = if self.holds_preview_static() {
            0.0
        } else {
            progress
        };
        let chrome = if self.holds_preview_static() {
            progress
        } else {
            0.0
        };
        if let Some(document) = document {
            document.set_progress(document_progress);
        }
        self.chrome_slide.set_progress(chrome);
    }

    /// Window owns the editor-slide inset. Bind it once so a narrow compare can pin it.
    pub(crate) fn bind_tools_host_slide(&self, slide: PreviewSlideLayout) {
        let mut slot = self.host_slide.borrow_mut();
        if slot.is_none() {
            *slot = Some(slide);
        }
    }

    fn pin_host_slide(&self, progress: f64) {
        let slide = self.host_slide.borrow().clone();
        if let Some(slide) = slide {
            slide.set_progress(progress);
        }
    }

    /// Narrow compare follows the Markdown Split tuck. Wide stays side by side.
    /// A running open spring must not write a second progress on the same frame.
    fn apply_duo_tools_motion(&self, progress: f64) {
        if !self.compare_showing() || self.compare_swap_running() {
            return;
        }
        let motion = duo_tools_motion(self.tools_wide.get(), progress);
        let running = self.compare_anim.borrow().is_some();
        if running {
            self.stop_compare_slide();
            self.finish_deferred_compare_load();
        }
        // Narrow Tools keeps the tuck under file 1. Wide stays side by side,
        // so a later open can enter from the right edge.
        self.set_compare_from_right(motion.host_follows());
        self.note_compare_slide_progress(motion.compare_progress());
        if !motion.host_follows() {
            self.pin_host_slide(0.0);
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

    /// Non-rest Tools frames pin both compare sources. Rest wraps once.
    fn hold_width_for_tools_frame(&self, progress: f64) {
        let wide = self.tools_wide.get();
        if !compare_sources_lay_out(wide, progress) {
            self.duo_wrap_seen.set(true);
            self.settle_width_motion(WidthMotion::Tools, true);
            return;
        }
        if self.duo_wrap_seen.replace(false) {
            self.settle_width_motion(WidthMotion::Tools, false);
        }
    }

    pub(crate) fn set_tools_progress(&self, progress: f64) {
        self.hold_width_for_tools_frame(progress);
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
            && !self.compare_showing()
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
        self.apply_duo_tools_motion(progress);
        self.sync_header_for_tools_cover(progress);
        // Maximize changes the column width without a window resize, so the
        // preview park from a drag would otherwise stay hidden.
        if pane::tools_slide_at_rest(progress) {
            self.reveal_parked_previews();
        }
    }

    /// Hide Worklist and the pin once Maximize has covered the document column.
    fn sync_header_for_tools_cover(&self, progress: f64) {
        if self.repo_search_showing() {
            return;
        }
        let full = self
            .stack
            .parent()
            .map(|parent| parent.width())
            .unwrap_or(0);
        if full <= 0 {
            self.header_row.set_visible(true);
            return;
        }
        let remain = self
            .host_slide
            .borrow()
            .as_ref()
            .map(|slide| slide.document_remain_px(full, progress))
            .unwrap_or(full);
        self.header_row
            .set_visible(!pane::tools_column_below_header(remain));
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
        if self.compare_showing() {
            self.sync_tools_header_chrome();
            self.sync_path_cap();
            return;
        }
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
        find_in_live(
            &self.search_ctx,
            &self.buf,
            &self.view,
            &self.reload_scroll_gen,
            FindDir::Next,
        );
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
        find_in_live(
            &self.search_ctx,
            &self.buf,
            &self.view,
            &self.reload_scroll_gen,
            FindDir::Prev,
        );
    }

    /// Install a buffer this path already has. The stored text and undo stack stay as they are.
    fn reuse_file_buffer(&self, rel: &Path) -> bool {
        let phase = self.undo_files.borrow().get(rel).map(|entry| entry.load);
        if matches!(phase, Some(LoadPhase::Loading { .. } | LoadPhase::Failed)) {
            self.undo_files.borrow_mut().remove(rel);
            return false;
        }
        let (buf, original) = {
            let mut map = self.undo_files.borrow_mut();
            let Some(entry) = map.get_mut(rel) else {
                return false;
            };
            entry.seen = undo_seen_tick();
            (entry.buf.clone(), entry.original.clone())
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
        stream: Option<stream_load::StreamTicket>,
    ) {
        self.end_reload_scroll();
        let buf = sourceview5::Buffer::builder().enable_undo(true).build();
        let loaded = text.to_string();
        let loading = stream.is_some();
        let plan = if loading {
            None
        } else {
            workdir.and_then(|root| self.take_undo_restore(root, rel, &loaded))
        };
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
        let highlight_len = stream
            .map(|ticket| usize::try_from(ticket.size).unwrap_or(usize::MAX))
            .unwrap_or(text.len());
        if !editor_highlights(highlight_len) {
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
                load: self.phase_for_new_entry(stream),
                user_edit_during_load: false,
                seen: undo_seen_tick(),
            },
        );
        if loading {
            self.remember_stream_head(text);
        }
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
        self.evict_idle_undo_files();
    }

    /// Empty selection drops every clean file. The open file and a dirty buffer stay.
    fn drop_clean_undo_files(&self) {
        let pins = self.pinned_undo_paths();
        let victims: Vec<PathBuf> = {
            let files = self.undo_files.borrow();
            files
                .iter()
                .filter(|(path, entry)| undo_entry_evictable(path, entry, &pins))
                .map(|(path, _)| path.clone())
                .collect()
        };
        if victims.is_empty() {
            return;
        }
        let mut files = self.undo_files.borrow_mut();
        let mut idle = self.undo_idle_kept.borrow_mut();
        for path in victims {
            files.remove(&path);
            idle.remove(&path);
        }
    }

    fn evict_idle_undo_files(&self) {
        let pins = self.pinned_undo_paths();
        loop {
            let victim = {
                let files = self.undo_files.borrow();
                if files.len() <= LIVE_UNDO_FILES {
                    return;
                }
                files
                    .iter()
                    .filter(|(path, entry)| undo_entry_evictable(path, entry, &pins))
                    .min_by_key(|(_, entry)| entry.seen)
                    .map(|(path, _)| path.clone())
            };
            let Some(victim) = victim else {
                return;
            };
            self.undo_files.borrow_mut().remove(&victim);
            self.undo_idle_kept.borrow_mut().remove(&victim);
        }
    }

    fn pinned_undo_paths(&self) -> Vec<PathBuf> {
        let mut pins = Vec::new();
        if let Some(path) = self.current_rel.borrow().clone() {
            pins.push(path);
        }
        if let Some((left, right)) = self.compare_paths() {
            pins.push(left);
            pins.push(right);
        }
        pins
    }

    /// `None` when there is no entry, or the file bytes are not the saved baseline.
    /// An outside edit drops that path from `undo.json` and leaves the other paths.
    fn take_undo_restore(
        &self,
        workdir: &Path,
        rel: &Path,
        disk: &str,
    ) -> Option<crate::worktree::undo::UndoReplay> {
        let key = rel.to_str()?;
        if !crate::worktree::undo::undo_rel_ok(key) {
            return None;
        }
        let mut files = crate::worktree::undo::load_undo(workdir);
        let record = files.get(key)?.clone();
        match crate::worktree::undo::plan_undo_restore(disk, &record) {
            Some(plan) => Some(plan),
            None => {
                files.remove(key);
                let _ = crate::worktree::undo::store_undo(workdir, &files);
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
            #[cfg(test)]
            pane.watch_copies
                .set(pane.watch_copies.get().saturating_add(1));
            if pane.mark_user_edit_during_load() {
                return;
            }
            let next = buf
                .text(&buf.start_iter(), &buf.end_iter(), true)
                .to_string();
            pane.note_history(&watched, &next);
            pane.note_typing();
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

fn undo_seen_tick() -> u64 {
    static TICK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    TICK.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

fn undo_entry_evictable(path: &Path, entry: &FileUndo, pins: &[PathBuf]) -> bool {
    if pins.iter().any(|pin| pin == path) {
        return false;
    }
    if entry.user_edit_during_load {
        return false;
    }
    if matches!(entry.load, LoadPhase::Loading { .. } | LoadPhase::Failed) {
        return false;
    }
    let text = entry
        .buf
        .text(&entry.buf.start_iter(), &entry.buf.end_iter(), true);
    text.as_str() == entry.original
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
        self.present_preview_page("binary");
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

fn replay_undo_plan(buf: &sourceview5::Buffer, plan: &crate::worktree::undo::UndoReplay) {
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

fn bind_list_keys(view: &sourceview5::View) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let view_keys = view.clone();
    keys.connect_key_pressed(move |_, key, _, mods| {
        if !view_keys.is_editable() {
            return gtk::glib::Propagation::Proceed;
        }
        let mods = mods
            & (gtk::gdk::ModifierType::CONTROL_MASK
                | gtk::gdk::ModifierType::SHIFT_MASK
                | gtk::gdk::ModifierType::ALT_MASK
                | gtk::gdk::ModifierType::SUPER_MASK);
        if !mods.is_empty() {
            return gtk::glib::Propagation::Proceed;
        }
        if key == gtk::gdk::Key::Tab {
            apply_list_tab(&view_keys);
            return gtk::glib::Propagation::Stop;
        }
        if matches!(key, gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter)
            && apply_list_enter(&view_keys)
        {
            return gtk::glib::Propagation::Stop;
        }
        gtk::glib::Propagation::Proceed
    });
    view.add_controller(keys);
}

fn apply_list_enter(view: &sourceview5::View) -> bool {
    let buf = view.buffer();
    if let Some((start, end)) = buf.selection_bounds() {
        if start.offset() != end.offset() {
            return false;
        }
    }
    let full = buf
        .text(&buf.start_iter(), &buf.end_iter(), true)
        .to_string();
    let byte = bytes_for_chars(&full, buf.cursor_position().max(0));
    let edit = crate::markdown::lists::enter_list(&full, byte);
    if !edit.changed {
        return false;
    }
    edit_source_span(view, &full, edit.start, edit.end, &edit.insert, edit.caret);
    true
}

fn apply_list_tab(view: &sourceview5::View) {
    let buf = view.buffer();
    let full = buf
        .text(&buf.start_iter(), &buf.end_iter(), true)
        .to_string();
    let (char_start, char_end) = match buf.selection_bounds() {
        Some((start, end)) => (start.offset(), end.offset()),
        None => {
            let caret = buf.cursor_position().max(0);
            (caret, caret)
        }
    };
    let start = bytes_for_chars(&full, char_start);
    let end = bytes_for_chars(&full, char_end);
    let (start, end) = if start <= end {
        (start, end)
    } else {
        (end, start)
    };
    let edit = crate::markdown::lists::nest_lines(&full, start, end);
    if edit.changed {
        edit_source_span(view, &full, edit.start, edit.end, &edit.insert, edit.caret);
        return;
    }
    let insert = crate::markdown::lists::tab_indent();
    edit_source_span(view, &full, start, end, insert, start + insert.len());
}

/// One undo step for a list continuation, demotion, nest, or two-space Tab.
pub(crate) fn edit_source_span(
    view: &sourceview5::View,
    full: &str,
    start: usize,
    end: usize,
    insert: &str,
    caret: usize,
) {
    let buf = view.buffer();
    buf.begin_user_action();
    let mut from = buf.iter_at_offset(chars_for_bytes(full, start));
    let mut to = buf.iter_at_offset(chars_for_bytes(full, end));
    if start != end {
        buf.delete(&mut from, &mut to);
    }
    if !insert.is_empty() {
        buf.insert(&mut from, insert);
    }
    let mut next = String::with_capacity(full.len() - (end - start) + insert.len());
    next.push_str(&full[..start]);
    next.push_str(insert);
    next.push_str(&full[end..]);
    let cursor = buf.iter_at_offset(chars_for_bytes(&next, caret));
    buf.place_cursor(&cursor);
    buf.end_user_action();
}

fn bind_mark_keys(view: &sourceview5::View) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let view_keys = view.clone();
    keys.connect_key_pressed(move |_, key, _, mods| {
        let Some(kind) = source_mark_kind(key, mods) else {
            return gtk::glib::Propagation::Proceed;
        };
        if !view_keys.is_editable() {
            return gtk::glib::Propagation::Proceed;
        }
        apply_source_mark(&view_keys, kind);
        gtk::glib::Propagation::Stop
    });
    view.add_controller(keys);
}

fn source_mark_kind(
    key: gtk::gdk::Key,
    mods: gtk::gdk::ModifierType,
) -> Option<crate::markdown::marks::MarkKind> {
    use crate::markdown::marks::MarkKind;
    let mods = mods
        & (gtk::gdk::ModifierType::CONTROL_MASK
            | gtk::gdk::ModifierType::SHIFT_MASK
            | gtk::gdk::ModifierType::ALT_MASK
            | gtk::gdk::ModifierType::SUPER_MASK);
    if mods != gtk::gdk::ModifierType::CONTROL_MASK {
        return None;
    }
    match key {
        gtk::gdk::Key::i | gtk::gdk::Key::I => Some(MarkKind::Italic),
        gtk::gdk::Key::b | gtk::gdk::Key::B => Some(MarkKind::Bold),
        _ => None,
    }
}

/// One undo step: delete and insert stay inside one user action.
pub(crate) fn apply_source_mark(view: &sourceview5::View, kind: crate::markdown::marks::MarkKind) {
    let buf = view.buffer();
    let full = buf
        .text(&buf.start_iter(), &buf.end_iter(), true)
        .to_string();
    let (char_start, char_end) = match buf.selection_bounds() {
        Some((start, end)) => (start.offset(), end.offset()),
        None => {
            let caret = buf.cursor_position().max(0);
            (caret, caret)
        }
    };
    let byte_start = bytes_for_chars(&full, char_start);
    let byte_end = bytes_for_chars(&full, char_end);
    let edit = crate::markdown::marks::toggle_mark(&full, byte_start, byte_end, kind);
    if !edit.changed {
        return;
    }
    buf.begin_user_action();
    let mut start = buf.iter_at_offset(chars_for_bytes(&full, edit.start));
    let mut end = buf.iter_at_offset(chars_for_bytes(&full, edit.end));
    buf.delete(&mut start, &mut end);
    buf.insert(&mut start, &edit.insert);
    let mut next = String::with_capacity(full.len() - (edit.end - edit.start) + edit.insert.len());
    next.push_str(&full[..edit.start]);
    next.push_str(&edit.insert);
    next.push_str(&full[edit.end..]);
    let sel_from = chars_for_bytes(&next, edit.sel_start);
    let sel_to = chars_for_bytes(&next, edit.sel_end);
    let insert_at = buf.iter_at_offset(sel_to);
    let bound_at = buf.iter_at_offset(sel_from);
    buf.select_range(&insert_at, &bound_at);
    buf.end_user_action();
}

pub(crate) fn bytes_for_chars(text: &str, chars: i32) -> usize {
    if chars <= 0 {
        return 0;
    }
    text.char_indices()
        .nth(usize::try_from(chars).unwrap_or(0))
        .map(|(index, _)| index)
        .unwrap_or(text.len())
}

fn chars_for_bytes(text: &str, byte: usize) -> i32 {
    let byte = byte.min(text.len());
    let byte = if text.is_char_boundary(byte) {
        byte
    } else {
        text.char_indices()
            .map(|(index, _)| index)
            .take_while(|index| *index < byte)
            .last()
            .unwrap_or(0)
    };
    i32::try_from(text[..byte].chars().count()).unwrap_or(0)
}

/// GTK 4.18 does not move the caret on a secondary click, so a click with no
/// selection places it before the text view opens its menu. Italic and bold
/// are not rows on that menu.
fn bind_insert_menu(view: &sourceview5::View) {
    let Some(existing) = view.extra_menu() else {
        return;
    };
    if existing.downcast::<gio::Menu>().is_err() {
        return;
    }
    let click = gtk::GestureClick::new();
    click.set_button(gtk::gdk::BUTTON_SECONDARY);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    let view_click = view.clone();
    click.connect_pressed(move |_, n_press, x, y| {
        if n_press != 1 {
            return;
        }
        let editable = view_click.is_editable();
        let buf = view_click.buffer();
        if editable && buf.selection_bounds().is_none() {
            place_source_caret(&view_click, x, y);
        }
    });
    view.add_controller(click);
}

fn place_source_caret(view: &sourceview5::View, x: f64, y: f64) {
    let (bx, by) = view.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
    let Some(iter) = view.iter_at_location(bx, by) else {
        return;
    };
    view.buffer().place_cursor(&iter);
}

/// Move the caret to the drop point before the link is written. A miss uses the
/// closest buffer position, not the caret from the last click.
pub(crate) fn place_drop_caret(view: &sourceview5::View, x: f64, y: f64) {
    let (bx, by) = view.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
    let iter = drop_caret_iter(view, bx, by);
    view.buffer().place_cursor(&iter);
}

pub(crate) fn drop_caret_iter(view: &sourceview5::View, bx: i32, by: i32) -> gtk::TextIter {
    if let Some(iter) = view.iter_at_location(bx, by) {
        return iter;
    }
    if let Some(iter) = iter_at_position_closest(view, bx, by) {
        return iter;
    }
    let (mut line, line_top) = view.line_at_y(by);
    let (_top, height) = view.line_yrange(&line);
    let probe = line_top.saturating_add(height / 2);
    if let Some(iter) = iter_at_position_closest(view, bx, probe) {
        return iter;
    }
    let start_x = view.iter_location(&line).x();
    if bx > start_x && !line.ends_line() {
        let _ = line.forward_to_line_end();
    }
    line
}

fn iter_at_position_closest(view: &sourceview5::View, bx: i32, by: i32) -> Option<gtk::TextIter> {
    let (mut iter, trailing) = view.iter_at_position(bx, by)?;
    if trailing > 0 {
        iter.forward_chars(trailing);
    }
    Some(iter)
}

fn bind_md_helper(pane: &EditorPane) {
    md_helper::bind(pane);
}

pub(crate) fn present_picture_dialog(
    view: &sourceview5::View,
    root: &Path,
    from: &Path,
    alt: Option<String>,
) {
    use gtk::gio::prelude::FileExt;
    let Some(window) = view
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok())
    else {
        return;
    };
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Pictures"));
    for mime in ["image/png", "image/jpeg", "image/bmp", "image/svg+xml"] {
        filter.add_mime_type(mime);
    }
    for suffix in ["png", "jpg", "jpeg", "bmp", "svg"] {
        filter.add_suffix(suffix);
    }
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let dialog = gtk::FileDialog::builder()
        .title("Picture")
        .modal(true)
        .accept_label("Insert")
        .default_filter(&filter)
        .filters(&filters)
        .build();
    let parent = from.parent().filter(|dir| !dir.as_os_str().is_empty());
    let start = match parent {
        Some(dir) => root.join(dir),
        None => root.to_path_buf(),
    };
    if start.is_dir() {
        dialog.set_initial_folder(Some(&gio::File::for_path(&start)));
    }
    let view = view.clone();
    let root = root.to_path_buf();
    let from = from.to_path_buf();
    dialog.open(Some(&window), gio::Cancellable::NONE, move |result| {
        let Ok(file) = result else {
            return;
        };
        let Some(path) = file.path() else {
            return;
        };
        insert_chosen_picture(&view, &root, &from, &path, alt.as_deref());
    });
}

fn preview_picture_file(src: &Path) -> bool {
    matches!(
        crate::preview::media::preview_kind(src, None),
        Some(PreviewKind::Raster | PreviewKind::Svg)
    )
}

/// Relative image target the preview opens, or `None` when the file is outside,
/// over the byte cap, a refused SVG, or not a picture the preview accepts.
fn picture_target(root: &Path, from: &Path, src: &Path) -> Option<String> {
    let rel = crate::markdown::links::repo_link(root, from, src)?;
    if crate::markdown::links::leaves_repository(root, from, &rel) {
        return None;
    }
    let abs = paths::resolve_md_image(root, from, &rel)?;
    let root_abs = crate::workdir::jail_abs(root, Path::new("")).ok()?;
    let work_rel = abs.strip_prefix(&root_abs).ok()?;
    let loaded =
        crate::workdir::load_capped_bytes(root, work_rel, crate::preview::media::IMAGE_BYTES_MAX);
    let bytes = loaded.ok()??;
    match crate::preview::media::preview_kind(work_rel, Some(&bytes)) {
        Some(PreviewKind::Raster) => {}
        Some(PreviewKind::Svg) => {
            let text = std::str::from_utf8(&bytes).ok()?;
            if crate::preview::safety::svg_risk_denied(text) {
                return None;
            }
        }
        Some(PreviewKind::Pdf) | None => return None,
    }
    Some(rel)
}

fn insert_chosen_picture(
    view: &sourceview5::View,
    root: &Path,
    from: &Path,
    src: &Path,
    alt: Option<&str>,
) {
    if !view.is_editable() {
        return;
    }
    let Some(rel) = picture_target(root, from, src) else {
        return;
    };
    let stem = src
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("image");
    let name = alt.filter(|text| !text.trim().is_empty()).unwrap_or(stem);
    insert_user_text(view, &crate::markdown::links::markdown_image(name, &rel));
}

fn selection_label(buf: &gtk::TextBuffer) -> Option<String> {
    let (start, end) = buf.selection_bounds()?;
    if start.offset() == end.offset() {
        return None;
    }
    let text = buf.text(&start, &end, true).to_string();
    let label = crate::markdown::links::link_label(&text);
    if label == "link" && text.trim().is_empty() {
        None
    } else {
        Some(label)
    }
}

/// One undo step. A selection is replaced. Otherwise the text goes in at the caret.
pub(crate) fn insert_user_text(view: &sourceview5::View, text: &str) {
    if text.is_empty() || !view.is_editable() {
        return;
    }
    let buf = view.buffer();
    buf.begin_user_action();
    if let Some((mut start, mut end)) = buf.selection_bounds() {
        if start.offset() != end.offset() {
            buf.delete(&mut start, &mut end);
        }
        buf.insert(&mut start, text);
    } else {
        buf.insert_at_cursor(text);
    }
    buf.end_user_action();
}

fn first_drop_path(value: &glib::Value) -> Option<PathBuf> {
    use gtk::gio::prelude::FileExt;
    if let Ok(list) = value.get::<gtk::gdk::FileList>() {
        return list.files().into_iter().find_map(|file| file.path());
    }
    if let Ok(text) = value.get::<String>() {
        return crate::workdir::paths_from_uri_list(&text)
            .into_iter()
            .next();
    }
    None
}

fn copy_into_import(root: &Path, src: &Path) -> Option<PathBuf> {
    let name = src.file_name().and_then(|name| name.to_str())?;
    let dir = root.join(crate::markdown::links::IMPORT_DIR);
    std::fs::create_dir_all(&dir).ok()?;
    let dest_name =
        crate::markdown::links::spare_import_name(name, |candidate| dir.join(candidate).exists());
    if dest_name.is_empty() {
        return None;
    }
    let dest = dir.join(&dest_name);
    if src.is_dir() {
        copy_import_dir(src, &dest).ok()?;
    } else if src.is_file() {
        std::fs::copy(src, &dest).ok()?;
    } else {
        return None;
    }
    Some(dest)
}

fn copy_import_dir(src: &Path, dest: &Path) -> std::io::Result<()> {
    std::fs::create_dir(dest)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            continue;
        }
        let to = dest.join(entry.file_name());
        if kind.is_dir() {
            copy_import_dir(&entry.path(), &to)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

/// One undo step. The caret moves to the end of the inserted text.
pub(crate) fn apply_source_insert(view: &sourceview5::View, text: &str) {
    if text.is_empty() || !view.is_editable() {
        return;
    }
    let buf = view.buffer();
    buf.begin_user_action();
    buf.insert_at_cursor(text);
    buf.end_user_action();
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

pub(crate) const SCROLL_PLACE_TRIES: u8 = 8;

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
    line: i32,
    open_anchor: Rc<Cell<i32>>,
    open_anchor_y: Rc<Cell<i32>>,
) {
    open_anchor.set(0);
    open_anchor_y.set(-1);
    cancel_scroll_coast(&scroll);
    let buffer = view.buffer();
    let start = buffer.start_iter();
    let mark = buffer.create_mark(None, &start, true);
    view.scroll_to_mark(&mark, 0.0, true, 0.0, 0.0);
    force_editor_top(&scroll);
    let frames = Rc::new(Cell::new(0u8));
    let at_top = Rc::new(Cell::new(0u8));
    scroll.add_tick_callback(move |widget, _| {
        // A hidden scroller may not tick again until another file opens.
        let Some(buffer) = mark.buffer() else {
            return glib::ControlFlow::Break;
        };
        if open_top_gen.get() != gen || view.buffer() != buffer {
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
            if line > 0 {
                place_editor_open_line(&view, &scroll, line);
                if let Some(iter) = view.buffer().iter_at_line(line) {
                    open_anchor_y.set(view.iter_location(&iter).y());
                }
                open_anchor.set(line);
            }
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

/// Put the open line back at the top when word wrap changes its y.
/// A zero anchor means the open-top pin is still running, or the line is the top.
fn settle_editor_open_line(
    view: &sourceview5::View,
    scroll: &gtk::ScrolledWindow,
    anchor: &Cell<i32>,
    anchor_y: &Cell<i32>,
    busy: &Cell<bool>,
) {
    let line = anchor.get();
    if line <= 0 || busy.replace(true) {
        return;
    }
    let Some(iter) = view.buffer().iter_at_line(line) else {
        busy.set(false);
        return;
    };
    let y = view.iter_location(&iter).y();
    let rect = view.visible_rect();
    let (top, _) = view.line_at_y(rect.y());
    let last = anchor_y.get();
    let y_moved = last >= 0 && y != last;
    let aligned = top.line() == line && (rect.y() - y).abs() <= 4;
    if !aligned || y_moved {
        place_editor_open_line(view, scroll, line);
        if let Some(iter) = view.buffer().iter_at_line(line) {
            anchor_y.set(view.iter_location(&iter).y());
        }
    } else {
        anchor_y.set(y);
    }
    busy.set(false);
}

fn place_editor_open_line(view: &sourceview5::View, scroll: &gtk::ScrolledWindow, line: i32) {
    if line <= 0 {
        return;
    }
    let buffer = view.buffer();
    let Some(iter) = buffer.iter_at_line(line) else {
        return;
    };
    let y = view.iter_location(&iter).y();
    let adj = scroll.vadjustment();
    let max = (adj.upper() - adj.page_size()).max(0.0);
    adj.set_value(f64::from(y).clamp(0.0, max));
    let rect = view.visible_rect();
    let (top, _) = view.line_at_y(rect.y());
    if top.line() < line {
        let gap = f64::from(y.saturating_sub(rect.y())).max(1.0);
        adj.set_value((adj.value() + gap).clamp(0.0, max));
    }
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

/// Longest a disk reload keeps putting the source scroll back.
const RELOAD_SCROLL_DEADLINE: Duration = Duration::from_millis(1500);
/// Checks in a row with the same height before a reload scroll counts as placed.
const RELOAD_SCROLL_STABLE: u8 = 2;
/// What one reload-scroll check does with the adjustment.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ReloadStep {
    /// Keep waiting. `expected` is the value the next check compares against.
    Continue { expected: f64 },
    /// The height covers the saved offset, so write it.
    Write,
    /// Something else moved the scroll.
    End,
}

/// Decide one tick of the disk-reload scroll loop.
/// A value on the clamp maximum below the saved offset is a half-measured
/// height, so the loop keeps going. Before the first write, layout may move
/// the value anywhere; explicit navigation cancels the job separately.
fn reload_tick(value: f64, expected: f64, max: f64, saved: f64, wrote: bool) -> ReloadStep {
    let moved = (value - expected).abs() > 0.5;
    let at_clamp = (value - max).abs() <= 0.5 && value + 0.5 < saved;
    if wrote && moved && !at_clamp {
        return ReloadStep::End;
    }
    let expected = if at_clamp || !wrote { value } else { expected };
    let covers = max + 0.5 >= saved;
    if covers && (value - saved).abs() > 0.5 {
        return ReloadStep::Write;
    }
    ReloadStep::Continue { expected }
}

struct ReloadScroll {
    value: f64,
    upper_before: f64,
    gen: u32,
    reload_gen: Rc<Cell<u32>>,
    open_top_gen: Rc<Cell<u32>>,
}

/// Put the source scroll back after a buffer swap.
/// Replacing the text makes the view measure the new text over several
/// frames, and the height is partial in between. A write against a partial
/// height clamps to it and sticks, so this writes only once the height covers
/// the old offset again. It ends when the height has been re-measured and holds
/// for a few checks, or at the deadline. A new open, another scroll write, or a
/// newer reload ends it. Before the first write, changes can come from partial
/// layout, while explicit navigation cancels the job. The widget is weak so a
/// closed editor does not stay alive.
fn restore_editor_scroll(scroll: glib::WeakRef<gtk::ScrolledWindow>, job: ReloadScroll) {
    let armed = scroll
        .upgrade()
        .map(|widget| widget.vadjustment().value())
        .unwrap_or(job.value);
    let deadline = Instant::now() + RELOAD_SCROLL_DEADLINE;
    let last_upper = Cell::new(f64::NAN);
    let stable = Cell::new(0u8);
    let relaid = Cell::new(false);
    // Last value this loop wrote, or the value when it was armed.
    // A clamp replaces that, so the leftover is not a later setter.
    let expected = Cell::new(armed);
    let wrote = Cell::new(false);
    glib::timeout_add_local(Duration::from_millis(16), move || {
        if job.reload_gen.get() != job.gen || job.open_top_gen.get() != 0 {
            return glib::ControlFlow::Break;
        }
        let Some(scroll) = scroll.upgrade() else {
            job.reload_gen.set(0);
            return glib::ControlFlow::Break;
        };
        let adj = scroll.vadjustment();
        let upper = adj.upper();
        let max = (upper - adj.page_size()).max(0.0);
        let value = adj.value();
        match reload_tick(value, expected.get(), max, job.value, wrote.get()) {
            ReloadStep::End => {
                job.reload_gen.set(0);
                return glib::ControlFlow::Break;
            }
            ReloadStep::Continue { expected: next } => expected.set(next),
            ReloadStep::Write => {
                adj.set_value(job.value);
                expected.set(adj.value());
                wrote.set(true);
            }
        }
        if (upper - job.upper_before).abs() > 0.5 {
            relaid.set(true);
        }
        let same = (upper - last_upper.get()).abs() <= 0.5;
        last_upper.set(upper);
        stable.set(if same {
            stable.get().saturating_add(1)
        } else {
            0
        });
        let covers = max + 0.5 >= job.value;
        let settled = covers && relaid.get() && stable.get() >= RELOAD_SCROLL_STABLE;
        if settled || Instant::now() >= deadline {
            // A shorter file keeps the nearest place it has.
            if !covers {
                adj.set_value(job.value.min(max));
            }
            job.reload_gen.set(0);
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
}

#[cfg(test)]
impl EditorPane {
    /// True while a disk reload is still putting the source scroll back.
    pub(crate) fn reload_scroll_pending(&self) -> bool {
        self.reload_scroll_gen.get() != 0
    }

    pub(crate) fn compare_open_pending_for_test(&self) -> bool {
        self.compare_open_pending.get()
    }

    pub(crate) fn compare_editor_metrics(&self, right: bool) -> (f64, f64, f64) {
        let scroll = if right {
            &self.compare_right_scroll
        } else {
            &self.compare_left_scroll
        };
        let adj = scroll.vadjustment();
        (adj.value(), adj.upper(), adj.page_size())
    }

    pub(crate) fn set_compare_editor_value(&self, right: bool, value: f64) {
        let scroll = if right {
            &self.compare_right_scroll
        } else {
            &self.compare_left_scroll
        };
        scroll.vadjustment().set_value(value);
    }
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
            viewport.set_vscroll_policy(gtk::ScrollablePolicy::Natural);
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

fn header_measure_button() -> gtk::ToggleButton {
    let image = gtk::Image::from_icon_name("ruler-right-symbolic");
    image.set_pixel_size(16);
    let btn = gtk::ToggleButton::builder()
        .child(&image)
        .has_frame(false)
        .tooltip_text(chrome::tooltip_with_shortcut("Measure", "M"))
        .css_classes(["flat", "circular", "file-measure"])
        .valign(gtk::Align::Center)
        .visible(false)
        .build();
    btn.update_property(&[gtk::accessible::Property::Label("Measure".into())]);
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
    reload_scroll_gen: &Cell<u32>,
    dir: FindDir,
) {
    let ctx = ctx.borrow().clone();
    let buf = buf.current();
    find_match(&ctx, view, &buf, reload_scroll_gen, dir);
}

fn replace_in_live(
    ctx: &Rc<RefCell<sourceview5::SearchContext>>,
    buf: &LiveBuffer,
    view: &sourceview5::View,
    reload_scroll_gen: &Cell<u32>,
    replacement: &str,
) {
    let ctx = ctx.borrow().clone();
    let buf = buf.current();
    replace_current_or_next(&ctx, view, &buf, reload_scroll_gen, replacement);
}

fn replace_all_live(
    ctx: &Rc<RefCell<sourceview5::SearchContext>>,
    reload_scroll_gen: &Cell<u32>,
    replacement: &str,
) {
    let ctx = ctx.borrow().clone();
    replace_all_in_buffer(&ctx, reload_scroll_gen, replacement);
}

fn find_match(
    ctx: &sourceview5::SearchContext,
    view: &sourceview5::View,
    buf: &sourceview5::Buffer,
    reload_scroll_gen: &Cell<u32>,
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
        reload_scroll_gen.set(0);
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
    reload_scroll_gen: &Cell<u32>,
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
        reload_scroll_gen.set(0);
        if ctx.replace(&mut start, &mut end, replacement).is_err() {
            return;
        }
        find_match(ctx, view, buf, reload_scroll_gen, FindDir::Next);
        return;
    }
    find_match(ctx, view, buf, reload_scroll_gen, FindDir::Next);
    if let Some((mut start, mut end)) = selection_is_match(ctx, buf) {
        if ctx.replace(&mut start, &mut end, replacement).is_ok() {
            find_match(ctx, view, buf, reload_scroll_gen, FindDir::Next);
        }
    }
}

fn replace_all_in_buffer(
    ctx: &sourceview5::SearchContext,
    reload_scroll_gen: &Cell<u32>,
    replacement: &str,
) {
    if ctx
        .settings()
        .search_text()
        .is_none_or(|text| text.is_empty())
    {
        return;
    }
    reload_scroll_gen.set(0);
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
        if let Ok(tip) = crate::worktree::workdir::file_path_tooltip(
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
        copy_btn.connect_clicked(move |button| {
            EditorPane::copy_row_path(&copy_rel, button, &row_copy_stack);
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

fn buffer_string(buf: &sourceview5::Buffer) -> String {
    buf.text(&buf.start_iter(), &buf.end_iter(), true)
        .to_string()
}

fn print_job_title(rel: &Path) -> String {
    rel.file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("Markdown")
        .to_string()
}

/// Path text only. Dirty and auto-save must not append a dot or change the label.
fn header_path_label(display_path: &str, dirty: bool) -> String {
    let _ = dirty;
    display_path.to_string()
}

fn reparent_into(slot: &gtk::Box, widget: &impl IsA<gtk::Widget>) {
    let widget = widget.upcast_ref::<gtk::Widget>();
    if widget.parent().as_ref() == Some(slot.upcast_ref::<gtk::Widget>()) {
        return;
    }
    if widget.parent().is_some() {
        widget.unparent();
    }
    slot.append(widget);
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

const PREVIEW_PARK_KEY: &str = "gm-park-h";
const PREVIEW_SPACER: &str = md_preview::PREVIEW_SPACER;

fn park_preview_window(scroll: &gtk::ScrolledWindow, host: &gtk::Box) {
    if box_has_spacer(host) {
        return;
    }
    let view_h = f64::from(scroll.height());
    if view_h < 2.0 {
        return;
    }
    let scroll_y = scroll.vadjustment().value();
    let mut plan = Vec::new();
    let mut child = host.first_child();
    let mut measured = false;
    while let Some(widget) = child {
        child = widget.next_sibling();
        if widget.has_css_class(PREVIEW_SPACER) || !widget.is_visible() {
            continue;
        }
        let Some(bounds) = widget.compute_bounds(host) else {
            continue;
        };
        let height = bounds.height();
        if height <= 1.0 {
            continue;
        }
        measured = true;
        let keep = preview_block_in_live_window(
            f64::from(bounds.y()),
            f64::from(height),
            scroll_y,
            view_h,
        );
        plan.push((
            widget,
            height.round() as i32,
            keep,
            f64::from(bounds.y()) < scroll_y,
        ));
    }
    if !measured {
        return;
    }
    let mut before = 0;
    let mut after = 0;
    let mut hidden = 0;
    for (widget, height, keep, above) in plan {
        if keep {
            continue;
        }
        hidden += 1;
        // gtk-rs stores the height beside the widget. The key is only read back here.
        unsafe { widget.set_data(PREVIEW_PARK_KEY, height) };
        widget.set_visible(false);
        if above {
            before += height;
        } else {
            after += height;
        }
    }
    if hidden == 0 {
        return;
    }
    if before > 0 {
        host.prepend(&preview_spacer(before));
    }
    if after > 0 {
        host.append(&preview_spacer(after));
    }
}

/// Reveal a few parked blocks. `true` while any remain.
fn release_preview_chunk(host: &gtk::Box) -> bool {
    let mut before = Vec::new();
    let mut after = Vec::new();
    let mut seen_visible = false;
    let mut child = host.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if widget.has_css_class(PREVIEW_SPACER) {
            continue;
        }
        if widget.is_visible() {
            seen_visible = true;
            continue;
        }
        if unsafe { widget.data::<i32>(PREVIEW_PARK_KEY) }.is_none() {
            continue;
        }
        if seen_visible {
            after.push(widget);
        } else {
            before.push(widget);
        }
    }
    if before.is_empty() && after.is_empty() {
        remove_preview_spacers(host);
        return false;
    }
    let half = (MD_PREVIEW_CHUNK / 2).max(1);
    let mut reveal = Vec::new();
    let before_take = half.min(before.len());
    reveal.extend(before.iter().rev().take(before_take).cloned());
    reveal.extend(after.iter().take(half).cloned());
    let mut head = 0;
    let mut tail = 0;
    for widget in &reveal {
        let height = parked_height(widget);
        unsafe { widget.steal_data::<i32>(PREVIEW_PARK_KEY) };
        widget.set_visible(true);
        if before.iter().any(|item| item == widget) {
            head += height;
        } else {
            tail += height;
        }
    }
    shrink_preview_spacer(host, true, head);
    shrink_preview_spacer(host, false, tail);
    true
}

fn parked_height(widget: &gtk::Widget) -> i32 {
    unsafe { widget.data::<i32>(PREVIEW_PARK_KEY) }
        .map(|ptr| unsafe { *ptr.as_ref() })
        .unwrap_or(0)
}

fn preview_spacer(height: i32) -> gtk::Box {
    let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    spacer.add_css_class(PREVIEW_SPACER);
    let height = height.max(1);
    unsafe { spacer.set_data(PREVIEW_PARK_KEY, height) };
    spacer.set_size_request(-1, height);
    spacer
}

fn box_has_spacer(host: &gtk::Box) -> bool {
    let mut child = host.first_child();
    while let Some(widget) = child {
        if widget.has_css_class(PREVIEW_SPACER) {
            return true;
        }
        child = widget.next_sibling();
    }
    false
}

fn shrink_preview_spacer(host: &gtk::Box, head: bool, by: i32) {
    if by <= 0 {
        return;
    }
    let spacer = if head {
        host.first_child()
    } else {
        host.last_child()
    };
    let Some(spacer) = spacer else {
        return;
    };
    if !spacer.has_css_class(PREVIEW_SPACER) {
        return;
    }
    let next = parked_height(&spacer) - by;
    if next <= 1 {
        spacer.unparent();
        return;
    }
    unsafe { spacer.set_data(PREVIEW_PARK_KEY, next) };
    spacer.set_size_request(-1, next);
}

fn remove_preview_spacers(host: &gtk::Box) {
    let mut child = host.first_child();
    let mut drop = Vec::new();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if widget.has_css_class(PREVIEW_SPACER) {
            drop.push(widget);
        }
    }
    for widget in drop {
        widget.unparent();
    }
}

fn apply_wrap(view: &sourceview5::View, wrap: bool) {
    let mode = if wrap {
        gtk::WrapMode::WordChar
    } else {
        gtk::WrapMode::None
    };
    if view.wrap_mode() == mode {
        return;
    }
    view.set_wrap_mode(mode);
    view.set_pixels_inside_wrap(if wrap { 8 } else { 0 });
}

/// Quiet time after the last resize event before both documents reflow.
const RESIZE_SETTLE_MS: u64 = 150;

#[derive(Clone)]
pub(crate) struct CompareBar {
    col: gtk::Box,
    badge: gtk::Label,
    /// Shared-header half. Hidden unless the compare plan uses that header.
    pub(crate) half: gtk::Box,
    /// Column bar. Hidden when the shared header is showing.
    bar: gtk::Box,
    title: gtk::Label,
    name_btn: gtk::Button,
    arrow: gtk::Image,
    modes: gtk::Box,
    pub(crate) mode_sizer: gtk::Box,
    viewer: gtk::ToggleButton,
    editor: gtk::ToggleButton,
    menu: gtk::Popover,
    pin: gtk::Button,
    copy: gtk::Button,
    load_label: gtk::Label,
}

fn compare_bar(stack: &gtk::Stack, is_right: bool) -> CompareBar {
    let title = gtk::Label::builder()
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .halign(gtk::Align::Start)
        .hexpand(false)
        .xalign(0.0)
        .build();
    title.add_css_class("compare-pane-name");
    title.add_css_class("heading");
    let (digit, tip, phrase) = if is_right {
        ("2", "Right file in compare", "Compare file 2, right")
    } else {
        ("1", "Left file in compare", "Compare file 1, left")
    };
    title.update_property(&[gtk::accessible::Property::Description(phrase)]);
    let badge = gtk::Label::builder()
        .label(digit)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .hexpand(false)
        .can_target(false)
        .tooltip_text(tip)
        .css_classes(["compare-pick-badge", "numeric", "heading"])
        .build();
    let mark = DuoMark::current();
    // The number stays a label. It can take a double-click that swaps the documents.
    badge.set_can_target(true);
    let diameter = if mark.number_radius_full {
        mark.number_px
    } else {
        FILE_LIST_BADGE_PX
    };
    badge.set_size_request(diameter, diameter);
    if mark.number_centered_on_heading {
        badge.set_halign(gtk::Align::Center);
        badge.set_valign(gtk::Align::Center);
        badge.set_xalign(0.5);
    } else {
        badge.set_halign(gtk::Align::Center);
        badge.set_valign(gtk::Align::Start);
        badge.set_xalign(0.0);
    }
    badge.update_state(&[gtk::accessible::State::Hidden(true)]);
    let viewer = header_mode_toggle(
        "view-reveal-symbolic",
        &chrome::tooltip_with_shortcut("Viewer", "<Control><Alt>1"),
        "Viewer",
    );
    let editor = header_mode_toggle(
        "document-edit-symbolic",
        &chrome::tooltip_with_shortcut("Editor", "<Control><Alt>3"),
        "Editor",
    );
    editor.set_group(Some(&viewer));
    viewer.set_active(true);
    let modes = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    modes.add_css_class("compare-pane-modes");
    if DuoHalfChrome::current().modes_one_cluster {
        modes.add_css_class("md-mode");
    }
    if DuoMark::current().peek_toward_name {
        modes.append(&editor);
        modes.append(&viewer);
    } else {
        modes.append(&viewer);
        modes.append(&editor);
    }
    modes.set_visible(false);
    let mode_sizer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    mode_sizer.add_css_class("compare-duo-mode-sizer");
    mode_sizer.set_valign(gtk::Align::Center);
    mode_sizer.append(&modes);
    // End-aligned sizer: a wider cluster moves toward the name. The right
    // edge stays on the half, and Preview adds the rest inset outside it.
    if mark.cluster_at_end && mark.growth_toward_name {
        mode_sizer.set_halign(gtk::Align::End);
        mode_sizer.set_hexpand(false);
        modes.set_halign(gtk::Align::End);
        modes.set_hexpand(false);
    } else {
        mode_sizer.set_halign(gtk::Align::Start);
        mode_sizer.set_hexpand(false);
        modes.set_halign(gtk::Align::Start);
        modes.set_hexpand(false);
    }
    place_duo_preview_inset(&mode_sizer, true);
    let sizer_motion = gtk::EventControllerMotion::new();
    let sizer_enter = mode_sizer.clone();
    let modes_enter = modes.clone();
    sizer_motion.connect_enter(move |_, _, _| {
        sizer_enter.add_css_class("md-mode-expanded");
        modes_enter.add_css_class("md-mode-expanded");
        sizer_enter.queue_allocate();
    });
    let sizer_leave = mode_sizer.clone();
    let modes_leave = modes.clone();
    sizer_motion.connect_leave(move |_| {
        sizer_leave.remove_css_class("md-mode-expanded");
        modes_leave.remove_css_class("md-mode-expanded");
        sizer_leave.queue_allocate();
    });
    mode_sizer.add_controller(sizer_motion);
    let pin = gtk::Button::builder()
        .label("Pin")
        .has_frame(false)
        .hexpand(true)
        .css_classes(["flat"])
        .build();
    let copy = gtk::Button::builder()
        .label("Copy path")
        .has_frame(false)
        .hexpand(true)
        .css_classes(["flat"])
        .build();
    let menu_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    menu_box.append(&pin);
    menu_box.append(&copy);
    let menu = gtk::Popover::builder()
        .autohide(true)
        .has_arrow(false)
        .child(&menu_box)
        .build();
    let menu_btn = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .popover(&menu)
        .has_frame(false)
        .css_classes(["flat", "circular"])
        .valign(gtk::Align::Center)
        .tooltip_text("Pin and copy path")
        .build();
    let load_label = stream_load::load_caption();
    let arrow = gtk::Image::from_icon_name("pan-down-symbolic");
    arrow.set_pixel_size(12);
    arrow.set_valign(gtk::Align::Center);
    arrow.set_can_target(false);
    arrow.set_visible(false);
    let name_btn = gtk::Button::builder()
        .hexpand(true)
        .halign(gtk::Align::Fill)
        .valign(gtk::Align::Center)
        .has_frame(false)
        .css_classes(["flat", "file-edited-menu", "compare-duo-name"])
        .build();
    name_btn.set_hexpand(false);
    name_btn.set_halign(gtk::Align::Start);
    let gap = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    gap.set_hexpand(true);
    gap.add_css_class("compare-duo-gap");
    let half = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    half.add_css_class("compare-duo-half");
    half.set_overflow(gtk::Overflow::Hidden);
    if mark.half_fills_column {
        half.set_hexpand(true);
        half.set_halign(gtk::Align::Fill);
    } else {
        half.set_hexpand(false);
        half.set_halign(gtk::Align::Start);
    }
    half.set_valign(gtk::Align::Center);
    let (margin_start, margin_end) = duo_half_pads(is_right, DuoMark::current().edge_pad);
    half.set_margin_start(margin_start);
    half.set_margin_end(margin_end);
    half.set_visible(false);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.set_margin_start(8);
    bar.set_margin_end(8);
    bar.set_margin_top(4);
    bar.set_margin_bottom(4);
    let plan = CompareHeaderPlan::current();
    if plan.uses_shared_header() {
        let name_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        name_box.set_hexpand(false);
        name_box.append(&title);
        name_box.append(&arrow);
        name_btn.set_child(Some(&name_box));
        half.append(&badge);
        half.append(&name_btn);
        half.append(&load_label);
        half.append(&gap);
        half.append(&mode_sizer);
        if DuoHalfChrome::current().hamburger {
            half.append(&menu_btn);
        }
    } else {
        bar.add_css_class("compare-pane-bar");
        bar.append(&badge);
        bar.append(&title);
        bar.append(&load_label);
        bar.append(&modes);
        bar.append(&menu_btn);
    }
    let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    col.set_hexpand(true);
    col.set_vexpand(true);
    col.add_css_class("compare-pane");
    if is_right {
        col.add_css_class("md-split-editor");
    } else {
        col.add_css_class("md-split-preview");
        col.add_css_class("pane-rule-start");
    }
    if plan.uses_per_file_bar() {
        col.append(&bar);
    }
    col.append(stack);
    CompareBar {
        col,
        badge,
        half,
        bar,
        title,
        name_btn,
        arrow,
        modes,
        mode_sizer,
        viewer,
        editor,
        menu,
        pin,
        copy,
        load_label,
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
    gtk::Stack,
    gtk::Stack,
    sourceview5::Buffer,
    sourceview5::Buffer,
    sourceview5::View,
    sourceview5::View,
    gtk::ScrolledWindow,
    gtk::ScrolledWindow,
    gtk::Box,
    gtk::Box,
    gtk::ScrolledWindow,
    gtk::ScrolledWindow,
    CompareBar,
    CompareBar,
    slide::WrapWidthHold,
    slide::WrapWidthHold,
    slide::WrapWidthHold,
    slide::WrapWidthHold,
) {
    let build_side = |_: bool| {
        let buf = sourceview5::Buffer::builder().enable_undo(true).build();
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
        crate::spell::attach(&view);
        bind_mark_keys(&view);
        bind_list_keys(&view);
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
        let (scroll_host, wrap_hold) = pack_wrap_hold(&scroll);
        let md_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        md_box.add_css_class("repo-md");
        md_box.set_hexpand(true);
        md_box.set_valign(gtk::Align::Start);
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
        let (preview_host, preview_hold) = pack_wrap_hold(&md_scroll);
        let stack = gtk::Stack::new();
        stack.set_hexpand(true);
        stack.set_vexpand(true);
        // Only the page on screen is measured. The hidden editor or preview
        // of a large file must not reflow on every resize pixel.
        stack.set_hhomogeneous(false);
        stack.set_vhomogeneous(false);
        stack.add_named(&scroll_host, Some("editor"));
        stack.add_named(&preview_host, Some("preview"));
        stack.set_visible_child_name("editor");
        (
            buf,
            view,
            scroll,
            md_box,
            md_scroll,
            stack,
            wrap_hold,
            preview_hold,
        )
    };
    let (
        left_buf,
        left_view,
        left_scroll,
        left_md_box,
        left_md_scroll,
        left_stack,
        left_hold,
        left_preview_hold,
    ) = build_side(false);
    let (
        right_buf,
        right_view,
        right_scroll,
        right_md_box,
        right_md_scroll,
        right_stack,
        right_hold,
        right_preview_hold,
    ) = build_side(true);
    let left_bar = compare_bar(&left_stack, false);
    let right_bar = compare_bar(&right_stack, true);
    let layout = MdSplitLayout::new();
    let split = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    split.set_overflow(gtk::Overflow::Hidden);
    split.set_hexpand(true);
    split.set_vexpand(true);
    split.set_layout_manager(Some(layout.clone()));
    // Right column first so left column paints on top while right slides out from underneath.
    split.append(&right_bar.col);
    split.append(&left_bar.col);
    (
        layout,
        split,
        left_stack,
        right_stack,
        left_buf,
        right_buf,
        left_view,
        right_view,
        left_scroll,
        right_scroll,
        left_md_box,
        right_md_box,
        left_md_scroll,
        right_md_scroll,
        left_bar,
        right_bar,
        left_hold,
        right_hold,
        left_preview_hold,
        right_preview_hold,
    )
}

/// Add Back and Forward to the menu GtkSourceView already installed.
/// Do not call `set_extra_menu`: that replaces the model GTK joins with
/// Cut, Copy, Paste, Undo, and Select All.
fn attach_doc_nav_menu(view: &sourceview5::View) {
    let Some(existing) = view.extra_menu() else {
        return;
    };
    let Ok(menu) = existing.downcast::<gtk::gio::Menu>() else {
        return;
    };
    menu.append(Some("Back"), Some("win.md-nav-back"));
    menu.append(Some("Forward"), Some("win.md-nav-forward"));
}

fn preview_text_item(label: &str, action: &str, icon: &str) -> gtk::gio::MenuItem {
    let item = gtk::gio::MenuItem::new(Some(label), Some(action));
    item.set_attribute_value("touch-icon", Some(&icon.to_variant()));
    item
}

fn append_preview_section(menu: &gtk::gio::Menu, items: &[gtk::gio::MenuItem]) {
    let section = gtk::gio::Menu::new();
    for item in items {
        section.append_item(item);
    }
    menu.append_section(None, &section);
}

/// The same sections as a text view's context menu. Paste and the other
/// edit actions stay visible and inactive. Back and Forward follow them.
fn preview_context_menu() -> gtk::gio::Menu {
    let menu = gtk::gio::Menu::new();
    append_preview_section(
        &menu,
        &[
            preview_text_item("Cu_t", "clipboard.cut", "edit-cut-symbolic"),
            preview_text_item("_Copy", "clipboard.copy", "edit-copy-symbolic"),
            preview_text_item("_Paste", "clipboard.paste", "edit-paste-symbolic"),
            preview_text_item("_Delete", "selection.delete", "edit-delete-symbolic"),
        ],
    );
    append_preview_section(
        &menu,
        &[
            preview_text_item("_Undo", "text.undo", "edit-undo-symbolic"),
            preview_text_item("_Redo", "text.redo", "edit-redo-symbolic"),
        ],
    );
    append_preview_section(
        &menu,
        &[preview_text_item(
            "Select _All",
            "selection.select-all",
            "edit-select-all-symbolic",
        )],
    );
    append_preview_section(
        &menu,
        &[
            preview_text_item("Back", "win.md-nav-back", "go-previous-symbolic"),
            preview_text_item("Forward", "win.md-nav-forward", "go-next-symbolic"),
        ],
    );
    menu
}

fn install_inert_preview_actions(
    widget: &impl gtk::prelude::WidgetExt,
    nav: &md_preview::MdPreviewNav,
) -> gtk::gio::SimpleAction {
    let add = |prefix: &str, names: &[&str]| {
        let group = gtk::gio::SimpleActionGroup::new();
        for name in names {
            let action = gtk::gio::SimpleAction::new(name, None);
            action.set_enabled(false);
            group.add_action(&action);
        }
        widget.insert_action_group(prefix, Some(&group));
    };
    add("selection", &["delete", "select-all"]);
    add("text", &["undo", "redo"]);
    let clipboard = gtk::gio::SimpleActionGroup::new();
    for name in ["cut", "paste"] {
        let action = gtk::gio::SimpleAction::new(name, None);
        action.set_enabled(false);
        clipboard.add_action(&action);
    }
    let copy = gtk::gio::SimpleAction::new("copy", None);
    copy.set_enabled(false);
    let nav_copy = nav.clone();
    let widget_copy = widget.clone();
    copy.connect_activate(move |_, _| {
        let Some(text) = md_preview::preview_selected_source(&nav_copy) else {
            return;
        };
        widget_copy.clipboard().set_text(&text);
    });
    clipboard.add_action(&copy);
    widget.insert_action_group("clipboard", Some(&clipboard));
    copy
}

fn attach_doc_nav_popover(
    widget: &(impl gtk::prelude::WidgetExt + Clone),
    nav: &md_preview::MdPreviewNav,
) {
    let copy = install_inert_preview_actions(widget, nav);
    let nav_menu = nav.clone();
    let popover = gtk::PopoverMenu::from_model(Some(&preview_context_menu()));
    popover.set_parent(widget);
    popover.set_has_arrow(false);
    let pop = popover.clone();
    let click = gtk::GestureClick::new();
    click.set_button(gtk::gdk::BUTTON_SECONDARY);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    click.connect_pressed(move |gesture, n_press, x, y| {
        if n_press != 1 {
            return;
        }
        copy.set_enabled(md_preview::preview_selected_source(&nav_menu).is_some());
        pop.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        pop.popup();
        gesture.set_state(gtk::EventSequenceState::Claimed);
    });
    widget.add_controller(click);
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let nav_keys = nav.clone();
    let widget_keys = widget.clone();
    keys.connect_key_pressed(move |_, key, _, mods| {
        let mods = mods
            & (gtk::gdk::ModifierType::CONTROL_MASK
                | gtk::gdk::ModifierType::SHIFT_MASK
                | gtk::gdk::ModifierType::ALT_MASK
                | gtk::gdk::ModifierType::SUPER_MASK);
        let copy_key = (key == gtk::gdk::Key::c || key == gtk::gdk::Key::C)
            && mods == gtk::gdk::ModifierType::CONTROL_MASK;
        if !copy_key {
            return gtk::glib::Propagation::Proceed;
        }
        let Some(text) = md_preview::preview_selected_source(&nav_keys) else {
            return gtk::glib::Propagation::Proceed;
        };
        widget_keys.clipboard().set_text(&text);
        gtk::glib::Propagation::Stop
    });
    widget.add_controller(keys);
}

fn pack_wrap_hold(child: &impl gtk::prelude::IsA<gtk::Widget>) -> (gtk::Box, slide::WrapWidthHold) {
    let child = child.as_ref();
    let hold = slide::WrapWidthHold::new();
    let host = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    host.set_overflow(gtk::Overflow::Hidden);
    host.set_hexpand(true);
    host.set_vexpand(true);
    host.set_layout_manager(Some(hold.clone()));
    child.set_parent(&host);
    (host, hold)
}

/// X of the toolbar split line. It is the last pixel of the left half,
/// matching `pane-rule-start` on the left file pane.
#[must_use]
pub(crate) fn duo_toolbar_rule_x(origin: i32) -> i32 {
    origin.saturating_sub(1)
}

/// Width the Worklist bar starts from. A duo half starts at its name button.
/// A single file starts at the header slot.
#[must_use]
pub(crate) fn duo_list_from_width(name_w: i32, slot_w: i32, duo: bool) -> i32 {
    if duo { name_w } else { slot_w }.max(1)
}

/// The checked mode button is last, so its circle is the outer edge.
/// The other button's rest peek sits toward the name.
fn place_duo_checked_outside(
    modes: &gtk::Box,
    viewer: &gtk::ToggleButton,
    editor: &gtk::ToggleButton,
    preview: bool,
) {
    if !DuoMark::current().peek_toward_name {
        return;
    }
    modes.remove(viewer);
    modes.remove(editor);
    if preview {
        modes.append(editor);
        modes.append(viewer);
    } else {
        modes.append(viewer);
        modes.append(editor);
    }
}

/// End margin so a Preview cluster's Editor stays inside the half.
fn place_duo_preview_inset(sizer: &gtk::Box, preview_checked: bool) {
    sizer.set_margin_end(DuoMark::current().preview_rest_inset(preview_checked));
}

/// Versions control. The duo number copies this diameter.
pub(crate) const VERSIONS_CIRCLE_PX: i32 = 34;
/// Files-list number. A duo half must not keep this size.
pub(crate) const FILE_LIST_BADGE_PX: i32 = 16;
const _: () = assert!(FILE_LIST_BADGE_PX < VERSIONS_CIRCLE_PX);
/// One Viewer or Editor button in the mode cluster. Used by layout tests.
#[cfg(test)]
pub(crate) const MODE_BUTTON_PX: i32 = 34;
/// Unchecked mode button while the cluster is at rest. Used by layout tests.
#[cfg(test)]
pub(crate) const MODE_PEEK_PX: i32 = 10;
/// Pad beside the duo split, and the header's own outer inset.
/// A half does not add this again on its outer edge.
pub(crate) const DUO_EDGE_PAD_PX: i32 = 8;

/// Start and end margins for one duo half.
/// The header already insets the outer edges, so only the split side is padded.
#[must_use]
pub(crate) fn duo_half_pads(is_right: bool, pad: i32) -> (i32, i32) {
    if is_right {
        (pad, 0)
    } else {
        (0, pad)
    }
}

/// Seam pad while a half is crossing. The pad stays on the center edge of
/// whichever side that half currently occupies.
#[must_use]
pub(crate) fn duo_half_pads_for_travel(is_right: bool, pad: i32, progress: f64) -> (i32, i32) {
    let t = progress.clamp(0.0, 1.0);
    let (home_start, home_end) = duo_half_pads(is_right, pad);
    let (away_start, away_end) = duo_half_pads(!is_right, pad);
    let mix =
        |home: i32, away: i32| ((1.0 - t) * f64::from(home) + t * f64::from(away)).round() as i32;
    (mix(home_start, away_start), mix(home_end, away_end))
}

/// The duo header must be placed again after the file split grows.
/// A resize allocates the header before that new width exists.
#[must_use]
pub(crate) fn duo_header_follows_split(duo: bool, split_width_changed: bool) -> bool {
    duo && split_width_changed
}

/// File-number circle and Viewer/Editor cluster for one duo half.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DuoMark {
    /// Diameter of the number circle, in px.
    pub number_px: i32,
    /// Full circle, the same radius token as a `circular` control (`999px`).
    pub number_radius_full: bool,
    /// The number is a `gtk::Label`, not a button.
    pub number_is_label: bool,
    /// Vertically centered on the file-name heading.
    pub number_centered_on_heading: bool,
    /// The half fills its column.
    pub half_fills_column: bool,
    /// The name and chevron stay one control. They do not absorb the gap.
    pub name_compact: bool,
    /// Viewer and Editor pack at the end of the half.
    pub cluster_at_end: bool,
    /// Hover grows the cluster toward the name. The end stays put.
    pub growth_toward_name: bool,
    /// Space after the cluster when Preview is checked, in px.
    pub preview_rest_inset_px: i32,
    /// Pad on each edge of a half. The seam is this pad on both sides of the split.
    pub edge_pad: i32,
    /// The rest peek sits toward the name, so the pad is measured from the visible circle.
    pub peek_toward_name: bool,
}

/// Rest and hovered edges of the mode cluster, in half coordinates.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DuoClusterLayout {
    pub number_px: i32,
    pub number_is_label: bool,
    pub number_centered_on_heading: bool,
    pub number_radius_full: bool,
    pub rest_x: i32,
    pub rest_end: i32,
    pub grown_x: i32,
    pub grown_end: i32,
    pub half_w: i32,
}

impl DuoMark {
    /// The number matches the Versions circle and is centered on the heading.
    /// The cluster fills the half, packs at the end, and grows toward the name.
    /// Preview rest is inset by the unchecked Editor's growth.
    #[must_use]
    pub(crate) fn current() -> Self {
        Self {
            number_px: VERSIONS_CIRCLE_PX,
            number_radius_full: true,
            number_is_label: true,
            number_centered_on_heading: true,
            half_fills_column: true,
            name_compact: true,
            cluster_at_end: true,
            growth_toward_name: true,
            preview_rest_inset_px: 0,
            edge_pad: DUO_EDGE_PAD_PX,
            peek_toward_name: true,
        }
    }

    /// `true` when the number is the Versions circle, centered, and a label.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn number_matches_versions_circle(self) -> bool {
        self.number_px == VERSIONS_CIRCLE_PX
            && self.number_radius_full
            && self.number_is_label
            && self.number_centered_on_heading
    }

    /// Inset after the cluster when Preview is the checked mode.
    /// Zero unless the cluster is at the end and grows toward the name.
    #[must_use]
    pub(crate) fn preview_rest_inset(self, preview_checked: bool) -> i32 {
        if preview_checked
            && self.half_fills_column
            && self.cluster_at_end
            && self.growth_toward_name
        {
            self.preview_rest_inset_px
        } else {
            0
        }
    }

    /// Cluster edges for one half. `preview_checked` is Viewer active.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn layout(self, half_w: i32, preview_checked: bool) -> DuoClusterLayout {
        let rest_w = MODE_BUTTON_PX + MODE_PEEK_PX;
        let grown_w = MODE_BUTTON_PX + MODE_BUTTON_PX;
        let (rest_x, rest_end, grown_x, grown_end) =
            if self.half_fills_column && self.cluster_at_end && self.growth_toward_name {
                let inset = if self.peek_toward_name {
                    self.edge_pad
                } else {
                    self.preview_rest_inset(preview_checked)
                };
                let rest_end = half_w - inset;
                let grown_end = rest_end;
                (rest_end - rest_w, rest_end, grown_end - grown_w, grown_end)
            } else {
                let rest_x = self.number_px + 6;
                (rest_x, rest_x + rest_w, rest_x, rest_x + grown_w)
            };
        DuoClusterLayout {
            number_px: self.number_px,
            number_is_label: self.number_is_label,
            number_centered_on_heading: self.number_centered_on_heading,
            number_radius_full: self.number_radius_full,
            rest_x,
            rest_end,
            grown_x,
            grown_end,
            half_w,
        }
    }
}

/// Closed chrome for one half of a two-file header.
///
/// The file name is the Worklist button. Pin and Copy path stay on the open
/// list. Viewer and Editor share one cluster. There is no hamburger.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DuoHalfChrome {
    pub name_opens_worklist: bool,
    pub separate_worklist_button: bool,
    pub hamburger: bool,
    pub modes_one_cluster: bool,
}

impl DuoHalfChrome {
    /// The file name opens Worklist. No second Worklist button, no hamburger.
    /// Viewer and Editor are one cluster.
    #[must_use]
    pub(crate) fn current() -> Self {
        Self {
            name_opens_worklist: true,
            separate_worklist_button: false,
            hamburger: false,
            modes_one_cluster: true,
        }
    }
}

/// One-side Worklist replace, and the single page a narrow Tools park shows.
///
/// `kept` is the pane that was not replaced. `opened_markdown` is the new file.
/// `tools_narrow` is Tools open on a window that parks the pair.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DuoKeep {
    pub play_open_spring: bool,
    pub kept: MdViewMode,
    pub opened: MdViewMode,
    pub tools_page: MdViewMode,
}

impl DuoKeep {
    /// The untouched pane keeps its mode. A new Markdown file opens in Preview.
    /// A plain text file stays an editor. The open spring does not play.
    /// Narrow Tools shows that same kept mode instead of forcing Preview.
    /// A wide window does not park, so it does not retarget a mode either.
    #[must_use]
    pub(crate) fn after_side_replace(
        kept: MdViewMode,
        opened_markdown: bool,
        tools_narrow: bool,
    ) -> Self {
        let kept = match kept {
            MdViewMode::Editor => MdViewMode::Editor,
            MdViewMode::Preview | MdViewMode::Split => MdViewMode::Preview,
        };
        let opened = if opened_markdown {
            MdViewMode::Preview
        } else {
            MdViewMode::Editor
        };
        // Narrow used to force Preview. Wide never retargets. Both keep the pane.
        let _ = tools_narrow;
        Self {
            play_open_spring: false,
            kept,
            opened,
            tools_page: kept,
        }
    }
}

/// Pick path remembered until the compare open or the Tools park consumes it.
#[derive(Clone, Debug)]
struct PendingDuoKeep {
    left: PathBuf,
    right: PathBuf,
    replaced_right: bool,
    plan: DuoKeep,
}

struct CarriedOpen {
    editor_y: f64,
    preview_y: f64,
    cursor: i32,
}

fn reparent_children(from: &gtk::Box, to: &gtk::Box) {
    let mut kids = Vec::new();
    let mut child = from.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        kids.push(widget);
    }
    for widget in kids {
        widget.unparent();
        to.append(&widget);
    }
}

fn copy_preview_nav(from: &MdPreviewNav, to: &MdPreviewNav) {
    *to.headings.borrow_mut() = from.headings.borrow().clone();
    *to.heading_at.borrow_mut() = from.heading_at.borrow().clone();
    *to.yaml_file.borrow_mut() = from.yaml_file.borrow().clone();
    to.yaml_hidden.set(from.yaml_hidden.get());
    to.yaml_tracked.set(from.yaml_tracked.get());
    *to.painted_blocks.borrow_mut() = from.painted_blocks.borrow().clone();
    *to.source.borrow_mut() = from.source.borrow().clone();
}

fn swap_widget_parents(a: &gtk::Widget, b: &gtk::Widget) {
    let Some(parent_a) = a.parent() else {
        return;
    };
    let Some(parent_b) = b.parent() else {
        return;
    };
    if parent_a == parent_b {
        return;
    }
    a.unparent();
    b.unparent();
    a.set_parent(&parent_b);
    b.set_parent(&parent_a);
}

fn disk_mtime_of(root: &Path, rel: &Path) -> Option<SystemTime> {
    let abs = crate::workdir::jail_abs(root, rel).ok()?;
    let meta = std::fs::symlink_metadata(abs).ok()?;
    if meta.is_dir() {
        return None;
    }
    meta.modified().ok()
}

/// Drop one preview column: widgets, parsed blocks, and the stored source.
fn release_markdown_column(
    nav: &crate::host::linux::common::markdown::preview::MdPreviewNav,
    painted: &Rc<RefCell<Option<String>>>,
) {
    nav.fill_gen.set(nav.fill_gen.get().wrapping_add(1));
    nav.scroll_hold.set(false);
    nav.carried_scroll.set(None);
    nav.painted_blocks.take();
    painted.replace(None);
    nav.source.take();
    nav.headings.take();
    nav.heading_at.take();
    nav.y_cache.replace(None);
    crate::host::linux::common::markdown::link_review::close_md_link_review(nav);
    clear_box(&nav.md_box);
}

fn preview_box_has_body(host: &gtk::Box) -> bool {
    let mut child = host.first_child();
    while let Some(widget) = child {
        if !widget.has_css_class(PREVIEW_SPACER) {
            return true;
        }
        child = widget.next_sibling();
    }
    false
}

/// A fresh pair resets both sides. A one-side pick resets only that side.
/// `keep_left` is a no-pair open of the file already on screen: only the new
/// right side resets.
#[must_use]
pub(crate) fn compare_open_resets_side(
    same_pair: bool,
    replaced_right: Option<bool>,
    right: bool,
    keep_left: bool,
) -> bool {
    if same_pair {
        return false;
    }
    if keep_left && replaced_right.is_none() {
        return right;
    }
    match replaced_right {
        None => true,
        Some(replaced) => replaced == right,
    }
}

/// A kept side does not start another stream. `truncated` is the disk head.
#[must_use]
pub(crate) fn compare_kept_side_streams(truncated: bool, kept: bool) -> bool {
    truncated && !kept
}

/// A Worklist pick while two files are open replaces only that side.
/// The other file stays. Picking either file that is already open does nothing.
#[must_use]
pub(crate) fn duo_pick_paths(
    left: &Path,
    right: &Path,
    pick_right: bool,
    pick: &Path,
) -> Option<(PathBuf, PathBuf)> {
    if pick.as_os_str().is_empty() || pick == left || pick == right {
        return None;
    }
    if pick_right {
        Some((left.to_path_buf(), pick.to_path_buf()))
    } else {
        Some((pick.to_path_buf(), right.to_path_buf()))
    }
}

/// Where a compare open paints the two file names.
///
/// `shared` is the one file header, split into the two halves.
/// `per_file_bar` is the column `compare-pane-bar` under that header.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct CompareHeaderPlan {
    shared: bool,
    per_file_bar: bool,
}

impl CompareHeaderPlan {
    /// File 1 and file 2 share the one file header. Neither column has a bar.
    #[must_use]
    pub(crate) fn current() -> Self {
        Self {
            shared: true,
            per_file_bar: false,
        }
    }

    /// `true` when file 1 and file 2 share the one file header.
    #[must_use]
    pub(crate) fn uses_shared_header(self) -> bool {
        self.shared
    }

    /// `true` when each column keeps its own name bar.
    #[must_use]
    pub(crate) fn uses_per_file_bar(self) -> bool {
        self.per_file_bar
    }
}

/// How two open files follow Tools.
///
/// `compare_progress` is the compare split: 0 is side by side, 1 tucks the
/// right file fully under the left (the Markdown Split editor tuck).
/// `host_follows` is the editor-slide inset. It stays false while that tuck
/// is the motion, so the pair is not translated as well.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DuoToolsMotion {
    compare_progress: f64,
    host_follows: bool,
}

impl DuoToolsMotion {
    /// Compare-split progress for this Tools frame.
    #[must_use]
    pub(crate) fn compare_progress(self) -> f64 {
        self.compare_progress
    }

    /// `true` when the editor-slide inset still moves the whole pair.
    #[must_use]
    pub(crate) fn host_follows(self) -> bool {
        self.host_follows
    }
}

/// `true` when this Tools frame lays out the compare source views.
///
/// Closed, half, and full lay out once. A narrow tuck and a wide host inset
/// are in progress, so neither compare source lays out on those frames.
#[must_use]
pub(crate) fn compare_sources_lay_out(wide: bool, tools_progress: f64) -> bool {
    let _motion = duo_tools_motion(wide, tools_progress);
    pane::tools_slide_progress_is_rest(tools_progress)
}

/// Tools motion for two open files.
///
/// Wide keeps them side by side in the Tools column. Narrow uses the same
/// progress as Markdown Split and does not also translate the pair.
#[must_use]
pub(crate) fn duo_tools_motion(wide: bool, tools_progress: f64) -> DuoToolsMotion {
    if wide {
        DuoToolsMotion {
            compare_progress: 0.0,
            host_follows: true,
        }
    } else {
        DuoToolsMotion {
            compare_progress: tools_progress,
            host_follows: false,
        }
    }
}

/// Header halves while file 2 tucks.
///
/// File 1 keeps the side-by-side width. File 2 stays in that right column and
/// shrinks there. Below `min_right`, `right_w` is 0 and the half fades, but
/// `alloc_w` stays the full right column so GTK is not given a 0×0 box.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DuoHeaderSlots {
    pub left_w: i32,
    pub right_x: i32,
    pub right_w: i32,
    pub alloc_w: i32,
    pub rule_x: i32,
}

#[must_use]
pub(crate) fn duo_header_slots(
    progress: f64,
    split_w: i32,
    header_w: i32,
    min_right: i32,
) -> DuoHeaderSlots {
    let header_w = header_w.max(0);
    let rest = compare_duo_right_x(0.0, split_w, header_w).min(header_w);
    let span = (header_w - rest).max(0);
    let t = progress.clamp(0.0, 1.0);
    let remain = ((1.0 - t) * f64::from(span)).round() as i32;
    let right_w = if remain < min_right.max(0) {
        0
    } else {
        remain.min(span)
    };
    // A closed column still occupies its side-by-side width. Opacity hides it.
    let alloc_w = if right_w > 0 { right_w } else { span };
    let rule_x = duo_toolbar_rule_x(rest).min(header_w.saturating_sub(1).max(0));
    DuoHeaderSlots {
        left_w: rest,
        right_x: rest,
        right_w,
        alloc_w,
        rule_x,
    }
}

/// Header while file 2 enters from the right or leaves through it.
/// Progress 0 matches the side-by-side halves. Progress 1 gives file 1 the full
/// header and parks file 2 on the right edge.
#[must_use]
pub(crate) fn duo_enter_header_slots(
    progress: f64,
    header_w: i32,
    min_right: i32,
) -> DuoHeaderSlots {
    let header_w = header_w.max(0);
    let cols = duo_enter_columns(progress, header_w);
    duo_motion_header_slots(cols, header_w, min_right)
}

fn duo_handoff_header_slots(progress: f64, header_w: i32, min_right: i32) -> DuoHeaderSlots {
    let header_w = header_w.max(0);
    let cols = duo_split_handoff_columns(progress, header_w);
    duo_motion_header_slots(cols, header_w, min_right)
}

fn duo_motion_header_slots(cols: DuoEnterColumns, header_w: i32, min_right: i32) -> DuoHeaderSlots {
    let header_w = header_w.max(0);
    let visible = (header_w - cols.right_x).max(0);
    let min_right = min_right.max(0);
    let right_w = if visible < min_right {
        0
    } else {
        cols.right_w.min(visible)
    };
    let alloc_w = if right_w > 0 {
        right_w
    } else {
        cols.right_w.max(1)
    };
    let rule_x = cols.right_x.min(header_w.saturating_sub(1).max(0));
    DuoHeaderSlots {
        left_w: cols.left_w.min(header_w).max(1),
        right_x: cols.right_x.min(header_w),
        right_w,
        alloc_w,
        rule_x,
    }
}

fn duo_header_now(
    progress: f64,
    split_w: i32,
    header_w: i32,
    min_right: i32,
    from_right: bool,
    hold_preview: bool,
) -> DuoHeaderSlots {
    if from_right && hold_preview {
        duo_handoff_header_slots(progress, header_w, min_right)
    } else if from_right {
        duo_enter_header_slots(progress, header_w, min_right)
    } else {
        duo_header_slots(progress, split_w, header_w, min_right)
    }
}

fn duo_split_holds_preview(split: &Option<gtk::Widget>) -> bool {
    split
        .as_ref()
        .and_then(|widget| widget.layout_manager())
        .and_then(|manager| manager.downcast::<MdSplitLayout>().ok())
        .is_some_and(|layout| layout.hold_left())
}

/// Fade file 2's half when its column has closed. It stays visible so GTK
/// does not allocate the cleared 0×0 size from a hide.
fn apply_duo_right_half(
    half: &gtk::Box,
    rule: &gtk::Box,
    duo: bool,
    progress: f64,
    split_w: i32,
    header_w: i32,
    hold_preview: bool,
) {
    if !duo {
        half.set_opacity(1.0);
        half.set_can_target(false);
        half.set_visible(false);
        rule.set_opacity(1.0);
        rule.set_can_target(false);
        rule.set_visible(false);
        return;
    }
    if !half.get_visible() {
        half.set_visible(true);
    }
    if !rule.get_visible() {
        rule.set_visible(true);
    }
    let min_w = half.measure(gtk::Orientation::Horizontal, -1).0;
    let min_right = min_w.max(DUO_EDGE_PAD_PX);
    let shown = if hold_preview {
        duo_handoff_header_slots(progress, header_w, min_right).right_w > 0
    } else {
        duo_header_slots(progress, split_w, header_w, min_right).right_w > 0
    };
    let opacity = if shown { 1.0 } else { 0.0 };
    half.set_opacity(opacity);
    half.set_can_target(shown);
    rule.set_opacity(opacity);
    rule.set_can_target(false);
}

/// How far a swap has carried one column, in px.
#[must_use]
pub(crate) fn duo_swap_travel(progress: f64, span: i32) -> i32 {
    let span = span.max(0);
    let travel = (progress.clamp(0.0, 1.0) * f64::from(span)).round() as i32;
    travel.min(span)
}

fn swap_buffer_document(left: &sourceview5::Buffer, right: &sourceview5::Buffer) {
    let left_text = left.text(&left.start_iter(), &left.end_iter(), true);
    let right_text = right.text(&right.start_iter(), &right.end_iter(), true);
    let left_lang = left.language();
    let right_lang = right.language();
    left.set_language(right_lang.as_ref());
    right.set_language(left_lang.as_ref());
    left.set_text(&right_text);
    right.set_text(&left_text);
}

fn swap_preview_document(left: &MdPreviewNav, right: &MdPreviewNav) {
    std::mem::swap(
        &mut *left.file_rel.borrow_mut(),
        &mut *right.file_rel.borrow_mut(),
    );
    std::mem::swap(
        &mut *left.headings.borrow_mut(),
        &mut *right.headings.borrow_mut(),
    );
    std::mem::swap(
        &mut *left.heading_at.borrow_mut(),
        &mut *right.heading_at.borrow_mut(),
    );
    std::mem::swap(
        &mut *left.y_cache.borrow_mut(),
        &mut *right.y_cache.borrow_mut(),
    );
    std::mem::swap(
        &mut *left.pending_fragment.borrow_mut(),
        &mut *right.pending_fragment.borrow_mut(),
    );
    std::mem::swap(
        &mut *left.painted_blocks.borrow_mut(),
        &mut *right.painted_blocks.borrow_mut(),
    );
    std::mem::swap(
        &mut *left.source.borrow_mut(),
        &mut *right.source.borrow_mut(),
    );
    let gen = left.fill_gen.replace(right.fill_gen.get());
    right.fill_gen.set(gen);
    let hidden = left.yaml_hidden.replace(right.yaml_hidden.get());
    right.yaml_hidden.set(hidden);
    let tracked = left.yaml_tracked.replace(right.yaml_tracked.get());
    right.yaml_tracked.set(tracked);
    std::mem::swap(
        &mut *left.yaml_file.borrow_mut(),
        &mut *right.yaml_file.borrow_mut(),
    );
}

fn swap_side_title(left: &CompareBar, right: &CompareBar) {
    let left_title = left.title.text().to_string();
    let right_title = right.title.text().to_string();
    left.title.set_text(&right_title);
    right.title.set_text(&left_title);
    let left_tip = left.title.tooltip_text().map(|text| text.to_string());
    let right_tip = right.title.tooltip_text().map(|text| text.to_string());
    left.title.set_tooltip_text(right_tip.as_deref());
    right.title.set_tooltip_text(left_tip.as_deref());
    let left_name = left.name_btn.tooltip_text().map(|text| text.to_string());
    let right_name = right.name_btn.tooltip_text().map(|text| text.to_string());
    left.name_btn.set_tooltip_text(right_name.as_deref());
    right.name_btn.set_tooltip_text(left_name.as_deref());
}

/// Left edge of file 2 on the shared header, in that header's coordinates.
/// `split_w` is the compare split. `header_w` is the header overlay.
#[must_use]
pub(crate) fn compare_duo_right_x(progress: f64, split_w: i32, header_w: i32) -> i32 {
    let width = if split_w > 0 {
        split_w
    } else {
        header_w.max(0)
    };
    let origin = md_split_editor_x(progress, width);
    let inset = (width - header_w).max(0) / 2;
    (origin - inset).max(0)
}

/// One step of a compare open.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CompareOpenStep {
    FirstSlice,
    Spring,
    FullBuffer,
    Markdown,
}

/// Order of work for opening two files. GTK-free so a test can name it alone.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct CompareOpenPlan {
    steps: &'static [CompareOpenStep],
}

impl CompareOpenPlan {
    /// First slice, then the spring, then the remainder and Markdown.
    #[must_use]
    pub(crate) fn current() -> Self {
        Self {
            steps: &[
                CompareOpenStep::FirstSlice,
                CompareOpenStep::Spring,
                CompareOpenStep::FullBuffer,
                CompareOpenStep::Markdown,
            ],
        }
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn steps(self) -> &'static [CompareOpenStep] {
        self.steps
    }

    fn pos(self, step: CompareOpenStep) -> usize {
        self.steps
            .iter()
            .position(|item| *item == step)
            .unwrap_or(usize::MAX)
    }

    /// `true` when the full buffer is applied before the spring starts.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn spring_starts_after_full_text(self) -> bool {
        self.pos(CompareOpenStep::Spring) > self.pos(CompareOpenStep::FullBuffer)
    }

    /// `true` when the spring starts before the full buffer and before Markdown.
    #[must_use]
    pub(crate) fn defers_remainder_and_markdown(self) -> bool {
        let spring = self.pos(CompareOpenStep::Spring);
        spring < self.pos(CompareOpenStep::FullBuffer)
            && spring < self.pos(CompareOpenStep::Markdown)
    }
}

/// `true` when a compare open still writes the full text before the spring.
#[cfg(test)]
#[must_use]
pub(crate) fn spring_starts_after_full_text() -> bool {
    CompareOpenPlan::current().spring_starts_after_full_text()
}

/// Head of a compare buffer, cut on a char boundary, and the unpainted tail.
#[must_use]
pub(crate) fn compare_open_slice(text: &str) -> (&str, &str) {
    let mut end = crate::workdir::FIRST_CHUNK_BYTES.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text.split_at(end)
}

/// Text and stream chunks kept off the compare buffers until the open spring ends.
#[derive(Default)]
struct CompareSideDefer {
    rest: String,
    held: String,
    reload: bool,
    painted: bool,
    /// Preview was filled from `rest`. The next apply must not copy the buffer.
    preview_from_rest: bool,
}

#[derive(Default)]
struct CompareOpenDefer {
    left: CompareSideDefer,
    right: CompareSideDefer,
    /// Noted file size for highlight. Zero when the open text is the whole file.
    left_chars: usize,
    right_chars: usize,
}

/// Tools, the compare-open spring, and a window resize share one motion set.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WidthMotion {
    Tools,
    Compare,
    Resize,
}

/// Which of those motions are still changing the host width.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct WidthMotionSet {
    tools: bool,
    compare: bool,
    resize: bool,
}

impl WidthMotionSet {
    #[must_use]
    pub(crate) fn in_progress(self) -> bool {
        self.tools || self.compare || self.resize
    }

    /// `true` only when this update stops the last motion. That frame wraps once.
    #[must_use]
    pub(crate) fn note(&mut self, motion: WidthMotion, active: bool) -> bool {
        let was = self.in_progress();
        match motion {
            WidthMotion::Tools => self.tools = active,
            WidthMotion::Compare => self.compare = active,
            WidthMotion::Resize => self.resize = active,
        }
        was && !self.in_progress()
    }
}

#[cfg(test)]
#[path = "editor_tests.rs"]
mod tests;
