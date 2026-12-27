//! GTK-free editor policy: dirty, leave, find/replace in strings, markdown-link Back, auto-save.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Comparing and a file-load indicator wait this long, so a fast job does not flash.
pub(crate) const BUSY_FACE_WAIT: Duration = Duration::from_millis(300);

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

/// Leave the editor only when clean or the caller already accepted the flush.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LeaveEditor {
    Stay,
    Leave,
}

/// Max markdown-link hops kept for Files Back and Forward.
pub const FILE_NAV_CAP: usize = 32;

/// GDK mouse Back (button 8 on typical mice).
pub const FILE_NAV_MOUSE_BACK: u32 = 8;

/// GDK mouse Forward (button 9 on typical mice).
pub const FILE_NAV_MOUSE_FORWARD: u32 = 9;

/// One Files-tab place left by a markdown Preview worktree link.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileNavEntry {
    pub rel: PathBuf,
    pub editor_scroll: u32,
    pub viewer_scroll: u32,
}

/// Back and Forward hops for markdown Preview links.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FileNavHistory {
    pub back: Vec<FileNavEntry>,
    pub forward: Vec<FileNavEntry>,
}

fn file_nav_trim(stack: &mut Vec<FileNavEntry>) {
    if stack.len() > FILE_NAV_CAP {
        let extra = stack.len() - FILE_NAV_CAP;
        stack.drain(..extra);
    }
}

/// Record `from` when opening a different worktree path.
/// Same-path hops stay put. A new link clears Forward.
pub fn file_nav_push(hist: &mut FileNavHistory, from: FileNavEntry, to: &Path) {
    if from.rel == to {
        return;
    }
    hist.forward.clear();
    hist.back.push(from);
    file_nav_trim(&mut hist.back);
}

/// Pop the previous file. Empty Back yields `None`.
#[must_use]
pub fn file_nav_back(hist: &mut FileNavHistory) -> Option<FileNavEntry> {
    hist.back.pop()
}

/// Pop the next file. Empty Forward yields `None`.
#[must_use]
pub fn file_nav_forward(hist: &mut FileNavHistory) -> Option<FileNavEntry> {
    hist.forward.pop()
}

/// Remember the file Back just left, so Forward can return to it.
pub fn file_nav_note_forward(hist: &mut FileNavHistory, left: FileNavEntry) {
    hist.forward.push(left);
    file_nav_trim(&mut hist.forward);
}

/// Remember the file Forward just left, so Back can return to it.
/// Does not clear Forward.
pub fn file_nav_note_back(hist: &mut FileNavHistory, left: FileNavEntry) {
    hist.back.push(left);
    file_nav_trim(&mut hist.back);
}

/// Drop Forward when the user leaves this file for a different one
/// outside Back / Forward.
pub fn file_nav_clear_forward(hist: &mut FileNavHistory) {
    hist.forward.clear();
}

/// Drop both hop lists (Close Repository / switch worktree).
pub fn file_nav_clear(hist: &mut FileNavHistory) {
    hist.back.clear();
    hist.forward.clear();
}

/// Header Back and Forward show when the markdown Preview pane is on screen.
/// That is Viewer and the Preview half of Split. Editor-only passes false.
#[must_use]
pub fn file_nav_chrome_shown(header_open: bool, preview_mode: bool) -> bool {
    header_open && preview_mode
}

/// Alt+Left / Alt+Right and the header buttons. Markdown Editor does not use them.
/// Tests lock this rule. The release hop path does not call it.
#[cfg(test)]
#[must_use]
pub fn file_nav_actions_allowed(header_open: bool, editor_mode: bool) -> bool {
    header_open && !editor_mode
}

/// Mouse Back and Forward on any open document, including Editor and two files.
#[must_use]
pub fn file_nav_mouse_allowed(file_open: bool) -> bool {
    file_open
}

/// Heading Index stays for markdown Viewer and Split. Editor hides it.
#[must_use]
pub fn index_header_shown(markdown: bool, editor_mode: bool) -> bool {
    markdown && !editor_mode
}

/// Inactive when that direction has no file.
#[must_use]
pub fn file_nav_direction_sensitive(header_open: bool, has_hop: bool) -> bool {
    header_open && has_hop
}

#[must_use]
pub fn leave_editor(dirty: bool, confirmed: bool) -> LeaveEditor {
    if dirty && !confirmed {
        LeaveEditor::Stay
    } else {
        LeaveEditor::Leave
    }
}

/// Syntax coloring stays on at and below this many characters.
pub const EDITOR_HIGHLIGHT_MAX: usize = 256 * 1024;

/// A code block at or below this size is syntax-colored in Preview.
pub const FENCE_HIGHLIGHT_MAX: usize = 24 * 1024;

/// Preview builds on the open click when it is no larger than this.
pub const MD_PREVIEW_SYNC_BLOCKS: usize = 40;

/// Sum of code-block and front-matter characters that still builds immediately.
pub const MD_PREVIEW_SYNC_FENCE_CHARS: usize = 24 * 1024;

/// Blocks appended per idle slice once a preview is too heavy to build at once.
pub const MD_PREVIEW_CHUNK: usize = 12;

/// Large sources skip syntax coloring so the open click can return.
#[must_use]
pub fn editor_highlights(chars: usize) -> bool {
    chars <= EDITOR_HIGHLIGHT_MAX
}

/// Large fences skip syntax coloring. The text still shows.
#[must_use]
pub fn fence_highlights(chars: usize) -> bool {
    chars <= FENCE_HIGHLIGHT_MAX
}

/// A block stays in the live preview when it sits in the visible screen
/// plus half a screen above and below (200% of the viewport).
#[must_use]
pub fn preview_block_in_live_window(
    block_y: f64,
    block_h: f64,
    scroll_y: f64,
    view_h: f64,
) -> bool {
    if view_h <= 0.0 {
        return true;
    }
    let top = scroll_y - view_h * 0.5;
    let bot = scroll_y + view_h * 1.5;
    block_y + block_h >= top && block_y <= bot
}

/// A heavy preview fills across idle turns instead of one frozen frame.
#[must_use]
pub fn markdown_preview_yields(blocks: usize, fence_chars: usize) -> bool {
    blocks > MD_PREVIEW_SYNC_BLOCKS || fence_chars > MD_PREVIEW_SYNC_FENCE_CHARS
}

/// How a preview fill treats the scrolled window.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PreviewFillScroll {
    /// Same file, live edit. Keep the pixel offset.
    Preserve,
    /// A different file. Open at the top.
    Top,
    /// Back / Forward or a heading fragment owns the adjustment.
    Leave,
}

/// Past GTK's 200ms smooth-scroll before a stable top counts.
pub const OPEN_TOP_MIN_FRAMES: u8 = 20;

/// Top readings in a row that mean a coasting scroll has stopped writing.
pub const OPEN_TOP_STABLE_FRAMES: u8 = 8;

/// Give up the pin so a later user scroll is not trapped. About 1.5s at 60Hz.
pub const OPEN_TOP_MAX_FRAMES: u8 = 90;

/// Stop pinning a newly opened file to line 1.
/// Eight frames loses to a touchpad fling: GTK keeps writing the previous
/// file's offset, and a short file clamps that offset to its last line.
#[must_use]
pub fn open_top_done(frames: u8, frames_at_top: u8) -> bool {
    if frames >= OPEN_TOP_MAX_FRAMES {
        return true;
    }
    frames >= OPEN_TOP_MIN_FRAMES && frames_at_top >= OPEN_TOP_STABLE_FRAMES
}

/// Scroll offset to apply after a preview fill.
/// `None` leaves the adjustment alone.
#[must_use]
pub fn preview_fill_held(kind: PreviewFillScroll, current: f64) -> Option<f64> {
    match kind {
        PreviewFillScroll::Preserve => Some(current),
        PreviewFillScroll::Top => Some(0.0),
        PreviewFillScroll::Leave => None,
    }
}

/// Header Save stays hidden. Auto-save writes the buffer; Ctrl+S still flushes.
/// Typing must not reveal the icon. `editable` and `dirty` do not show it.
#[must_use]
pub fn file_actions_shown(editable: bool, dirty: bool) -> bool {
    let _ = (editable, dirty);
    false
}

/// Quiet period after the latest edit before an auto-save is due. Does not write.
pub const AUTOSAVE_QUIET: Duration = Duration::from_millis(1500);

/// True when time since the latest edit has reached [`AUTOSAVE_QUIET`].
/// A newer edit is a smaller elapsed, so it postpones the write.
#[must_use]
pub fn autosave_due(elapsed_since_latest_edit: Duration) -> bool {
    elapsed_since_latest_edit >= AUTOSAVE_QUIET
}

/// True when the buffer matches the last successful write, so no disk write is needed.
#[must_use]
pub fn autosave_skips_identical(last_written: &str, current: &str) -> bool {
    last_written == current
}

/// True when the on-disk mtime is still the stamp from load or the last successful write.
#[must_use]
pub fn autosave_mtime_matches(stored: SystemTime, current: SystemTime) -> bool {
    stored == current
}

/// A moved mtime is an outside edit only when the bytes differ from the last write.
/// The same bytes are a stale stamp (this app's own save, or a timestamp touch).
#[must_use]
pub fn autosave_refuses_stale_disk(last_written: &str, disk: &str) -> bool {
    last_written != disk
}

/// The file watch saw this editor's own write while newer keystrokes are still
/// in the buffer. The quiet timer must keep running.
/// Disk bytes that differ from the last write are an outside edit, and that
/// timer is cancelled so it does not toast on every quiet period.
#[must_use]
pub fn autosave_echo_keeps_timer(last_written: &str, disk: &str) -> bool {
    last_written == disk
}

/// What to do when the open Files buffer and the worktree file disagree.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiskRefresh {
    /// Bytes match. A timestamp touch does not reload.
    Same,
    /// The buffer has no unsaved typing. Show the new disk bytes.
    Reload,
    /// Unsaved typing stays. The caller tells the user.
    KeepDirty,
}

/// `dirty` is unsaved editor typing, not merely “the path is uncommitted in Git”.
#[must_use]
pub fn disk_refresh_action(dirty: bool, buffer: &str, disk: &str) -> DiskRefresh {
    if buffer == disk {
        DiskRefresh::Same
    } else if dirty {
        DiskRefresh::KeepDirty
    } else {
        DiskRefresh::Reload
    }
}

/// Directory names a worktree file watch must not descend into.
/// `.git-mgr` is not in this list: the watch enters it and then keeps
/// `data/`, `keep/`, and `resource/` ([`worktree_watch_skips_rel`]).
#[must_use]
pub fn worktree_watch_skips(name: &str) -> bool {
    matches!(name, ".git" | "target" | "node_modules")
}

/// Skip a worktree-relative watch path. Descends into `.git-mgr/data`,
/// `.git-mgr/keep`, and `.git-mgr/resource` only.
#[must_use]
pub fn worktree_watch_skips_rel(rel: &Path) -> bool {
    for component in rel.components() {
        let std::path::Component::Normal(name) = component else {
            return true;
        };
        let Some(name) = name.to_str() else {
            return true;
        };
        if worktree_watch_skips(name) {
            return true;
        }
    }
    !crate::worktree::mgr::allow_files_rel(rel)
}

/// Undo stays unless that path was in the successful commit.
/// `saved` and `switched_away` are ignored: saving and switching files do not drop the stack.
#[must_use]
#[allow(dead_code)]
pub fn undo_retained(saved: bool, switched_away: bool, path_in_successful_commit: bool) -> bool {
    let _ = (saved, switched_away);
    !path_in_successful_commit
}

/// Header Undo and Redo stay in the bar while the file header is up.
/// No selected file still shows them. An empty stack disables the button.
/// It does not hide it.
/// Markdown Preview hides them. Tools on a markdown file hides them unless
/// Editor is the mode on screen. They stay hidden while Split is sliding
/// back out from under Tools, so they do not flash beside Index.
#[must_use]
pub fn undo_redo_header_shown(
    header_open: bool,
    markdown: bool,
    tools_open: bool,
    edit_mode: bool,
    preview_mode: bool,
    split_closing: bool,
) -> bool {
    if !header_open || (markdown && preview_mode) || split_closing {
        return false;
    }
    !(markdown && tools_open && !edit_mode)
}

/// Undo and Redo stay in the header while Worklist is open.
/// Hiding them collapses their slots and shifts the path button left.
#[must_use]
pub fn undo_redo_shown_with_worklist(header_shown: bool, _worklist_open: bool) -> bool {
    header_shown
}

/// Enter on the Files tree. A folder still expands. A file takes the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilesTreeEnter {
    ToggleDir,
    EditFile,
}

#[must_use]
pub fn files_tree_enter(is_dir: bool) -> FilesTreeEnter {
    if is_dir {
        FilesTreeEnter::ToggleDir
    } else {
        FilesTreeEnter::EditFile
    }
}

/// Ctrl+Z steps one stack. The Files list restores a trashed delete.
/// Any other focus, including an open document, steps that document.
/// A delete still waiting in the trash does not take the document's key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UndoChord {
    Document,
    FilesDelete,
}

#[must_use]
pub fn undo_chord(files_list_focused: bool) -> UndoChord {
    if files_list_focused {
        UndoChord::FilesDelete
    } else {
        UndoChord::Document
    }
}

/// Esc on the Files tab. The editor gives the keyboard back to the file list.
/// The list keeps the open file so the next arrow moves between files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilesTreeEscape {
    ReturnToTree,
    Deselect,
}

#[must_use]
pub fn files_tree_escape(editor_focused: bool) -> FilesTreeEscape {
    if editor_focused {
        FilesTreeEscape::ReturnToTree
    } else {
        FilesTreeEscape::Deselect
    }
}

/// Split shows Undo and Redo at the left edge of the editor half.
#[must_use]
pub fn undo_redo_anchors_editor_half(split_half_visible: bool) -> bool {
    split_half_visible
}

/// Markdown Preview hides Versions. Tools on a markdown file hides it too.
/// Editor mode does not bring it back while Tools is open.
/// No selected file hides it. A folder is not a file.
#[must_use]
pub fn versions_header_shown(
    header_open: bool,
    markdown: bool,
    tools_open: bool,
    preview_mode: bool,
) -> bool {
    header_open && !(markdown && (tools_open || preview_mode))
}

/// Enabled only when that direction has a step and the header is open.
#[must_use]
pub fn undo_redo_header_sensitive(header_open: bool, can_step: bool) -> bool {
    header_open && can_step
}

/// GTK clears both undo and redo for the whole keystroke, then restores the
/// stack when that user action ends. A buffer `changed` in that window is
/// not a settled reading and must not disable the header buttons.
/// Auto-save is not what turns them back on.
#[must_use]
pub fn undo_redo_reading_settled(during_change: bool, can_undo: bool, can_redo: bool) -> bool {
    !during_change || can_undo || can_redo
}

/// How to apply a `can-undo` / `can-redo` pair to the header buttons.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UndoFlagApply {
    /// At least one direction is available. GTK reports that only after the
    /// user action has restored the stack, so both directions are settled.
    Now,
    /// Both flags are clear. That is also the reading for an open keystroke,
    /// including `end-user-action` (it runs before the stack is restored).
    /// Confirm on idle. Do not turn the buttons off in this call.
    ConfirmLater,
}

/// Header Undo / Redo for one settled reading.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UndoRedoSteps {
    pub undo: bool,
    pub redo: bool,
}

/// Manual undo back to the opened document turns Undo off and leaves Redo on.
/// `at_floor` is the opened text, not the auto-save baseline. Retyping that
/// same text (no redo step) still allows Undo.
#[must_use]
pub fn undo_redo_steps(
    header_open: bool,
    at_floor: bool,
    can_undo: bool,
    can_redo: bool,
) -> UndoRedoSteps {
    if !header_open {
        return UndoRedoSteps {
            undo: false,
            redo: false,
        };
    }
    if at_floor && can_redo {
        return UndoRedoSteps {
            undo: false,
            redo: undo_redo_header_sensitive(true, true),
        };
    }
    UndoRedoSteps {
        undo: undo_redo_header_sensitive(true, can_undo),
        redo: undo_redo_header_sensitive(true, can_redo),
    }
}

/// `end-user-action` still sees both flags clear. The `can-undo` notify that
/// follows is the settled pair. A both-clear notify may be the start of the
/// next keystroke, so it must not disable the buttons until idle.
#[must_use]
pub fn undo_flag_apply(can_undo: bool, can_redo: bool) -> UndoFlagApply {
    if can_undo || can_redo {
        UndoFlagApply::Now
    } else {
        UndoFlagApply::ConfirmLater
    }
}

/// Files-tree class for a path not in HEAD. Not a success class and not an accent class.
#[must_use]
pub fn files_uncommitted_class() -> &'static str {
    "files-uncommitted"
}

/// True when a file is in the loaded status set, or a directory contains one.
/// The repository root is unmarked.
#[must_use]
pub fn row_is_uncommitted(is_dir: bool, status_paths: &[&str], rel: &str) -> bool {
    if rel.is_empty() {
        return false;
    }
    if !is_dir {
        return status_paths.contains(&rel);
    }
    let prefix = format!("{rel}/");
    status_paths.iter().any(|path| path.starts_with(&prefix))
}

/// Files-tree class for a path Git ignores. Opacity, not a color, so a
/// selected row still shows it.
#[must_use]
pub fn files_ignored_class() -> &'static str {
    "files-ignored"
}

/// Files-tree pin glyph. Directories are not pinned on the row.
#[must_use]
pub fn files_row_pin_visible(is_dir: bool, pinned: bool) -> bool {
    !is_dir && pinned
}

/// Local-file icon. A local-only file keeps it. A folder shows it only while
/// collapsed, so opening the folder moves the icon to the next step down.
#[must_use]
pub fn row_shows_local_guide(is_dir: bool, expanded: bool, marks_local: bool) -> bool {
    marks_local && (!is_dir || !expanded)
}

/// Uncommitted tint and change dot. Local-only paths stay green without that mark,
/// and a folder is unmarked when every changed child is local-only.
#[must_use]
pub fn row_shows_uncommitted_change(
    is_dir: bool,
    status_paths: &[&str],
    rel: &str,
    local_only: &[&str],
) -> bool {
    if local_only.is_empty() {
        return row_is_uncommitted(is_dir, status_paths, rel);
    }
    if rel.is_empty() {
        return false;
    }
    let skipped = |path: &str| local_only.iter().any(|item| *item == path);
    if !is_dir {
        return !skipped(rel) && status_paths.contains(&rel);
    }
    let prefix = format!("{rel}/");
    status_paths
        .iter()
        .any(|path| path.starts_with(&prefix) && !skipped(path))
}

/// One side of an uncommitted path. Git status maps onto this; policy stays git-free.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditedFileKind {
    Untracked,
    Added,
    Modified,
    Deleted,
    Conflicted,
}

/// One status path considered for the Worklist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditedCandidate {
    pub rel: String,
    pub staged: Option<EditedFileKind>,
    pub unstaged: Option<EditedFileKind>,
    /// Worktree modification time, milliseconds since the Unix epoch.
    /// Unreadable paths are 0 and sort last.
    pub modified_ms: i64,
}

/// One row in the Worklist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditedFileMenuRow {
    pub rel: String,
    pub label: String,
    pub current: bool,
    pub pinned: bool,
    /// Keyboard highlight when the list opens. The header file is not a row.
    pub highlight: bool,
}

/// Openable uncommitted paths. Active at two or more while a file is open.
/// With no file selected, one or more is enough so the control can name itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditedFileMenu {
    pub active: bool,
    pub rows: Vec<EditedFileMenuRow>,
}

/// A worktree file can be opened. A deletion that removed the file is omitted.
#[must_use]
pub fn edited_file_openable(
    staged: Option<EditedFileKind>,
    unstaged: Option<EditedFileKind>,
) -> bool {
    let unstaged_deleted = unstaged == Some(EditedFileKind::Deleted);
    let only_staged_delete = unstaged.is_none() && staged == Some(EditedFileKind::Deleted);
    !unstaged_deleted && !only_staged_delete && (staged.is_some() || unstaged.is_some())
}

/// Header and menu label for a worktree-relative path.
#[must_use]
pub fn edited_file_label(rel: &str) -> String {
    if rel.is_empty() {
        "./".to_string()
    } else {
        format!("./{rel}")
    }
}

/// Progressive path candidates for Worklist labels, starting with the full path
/// and then trimming directory segments from the top-level directory down
/// toward the nearest directory before the file name.
#[must_use]
pub fn worklist_path_candidates(display_path: &str) -> Vec<String> {
    if display_path.is_empty() || display_path == "./" {
        return vec![display_path.to_string()];
    }
    let rel = display_path.strip_prefix("./").unwrap_or(display_path);
    let parts: Vec<&str> = rel.split('/').filter(|part| !part.is_empty()).collect();
    if parts.len() <= 1 {
        return vec![display_path.to_string()];
    }
    let mut out = Vec::with_capacity(parts.len());
    out.push(display_path.to_string());
    for drop_count in 1..parts.len() {
        out.push(format!("…/{}", parts[drop_count..].join("/")));
    }
    out
}

/// Condense a Worklist path to fit within `max_chars` by trimming top-level
/// directory segments first and keeping the directories nearest to the file.
/// If even `…/<filename>` exceeds `max_chars`, returns that last candidate so
/// the widget's end-ellipsization keeps the label within bounds.
#[must_use]
pub fn condense_worklist_path(display_path: &str, max_chars: usize) -> String {
    let candidates = worklist_path_candidates(display_path);
    for candidate in &candidates {
        if candidate.chars().count() <= max_chars {
            return candidate.clone();
        }
    }
    candidates
        .into_iter()
        .last()
        .unwrap_or_else(|| display_path.to_string())
}

/// Clipboard text for a Worklist path. Same `./<rel>` string as the row.
#[must_use]
pub fn worklist_copy_text(rel: &str) -> String {
    edited_file_label(rel)
}

/// `<Control>c` copies the Worklist path only while that list is open
/// and the Tools terminal is not focused.
#[must_use]
pub const fn worklist_copy_accel(menu_open: bool, tools_focused: bool) -> &'static [&'static str] {
    if menu_open && !tools_focused {
        &["<Control>c"]
    } else {
        &[]
    }
}

/// Edited-files control when no file is selected.
pub const WORKLIST_LABEL: &str = "Worklist (Ctrl+E)";

/// Dim class when that label is showing and nothing can be opened.
pub const RECENT_EDITS_IDLE_CLASS: &str = "recent-edits-idle";

/// The Worklist label is inactive when no file is open and the menu has no rows.
#[must_use]
pub fn worklist_label_idle(display_path_empty: bool, menu_active: bool) -> bool {
    display_path_empty && !menu_active
}

/// Button or plain text for the edited-files spot.
/// A selected file keeps its path. No file names the menu.
#[must_use]
pub fn edited_menu_button_label(display_path: &str) -> &str {
    if display_path.is_empty() {
        WORKLIST_LABEL
    } else {
        display_path
    }
}

/// Keyboard move inside the open Worklist.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EditedMenuNav {
    Prev,
    Next,
    Activate,
    Close,
    Unpin,
}

/// Highlight index after Up or Down. Stops at the ends. Empty list is none.
/// No highlight yet: Down lands on the first row, Up on the last.
#[must_use]
pub fn edited_menu_nav_index(len: usize, current: Option<usize>, delta: i32) -> Option<usize> {
    if len == 0 || delta == 0 {
        return None;
    }
    let last = (len - 1) as i32;
    let from = match current {
        Some(index) => index as i32,
        None if delta > 0 => -1,
        None => last + 1,
    };
    Some((from + delta).clamp(0, last) as usize)
}

/// Row to highlight when the menu opens. Prefers the file already on screen.
#[must_use]
pub fn edited_menu_initial_index(len: usize, current: Option<usize>) -> Option<usize> {
    if len == 0 {
        None
    } else {
        Some(current.unwrap_or(0).min(len - 1))
    }
}

/// The path is a menu when several files can be opened, or when nothing is
/// selected and at least one recent edit can be opened.
#[must_use]
pub fn edited_path_shows_menu(openable: usize, file_open: bool) -> bool {
    if file_open {
        edited_file_menu_active(openable)
    } else {
        openable > 0
    }
}

/// Worklist rows. Pins come first, in pin order, including a clean file.
/// Other openable paths follow, newest worktree modification first.
/// The same time keeps path order. `stored_pins` keeps the menu available
/// when every pinned file is missing, so Clear all Pins can still run.
///
/// The file already shown in the header is left out when it is pinned or
/// edited. Opening the list highlights the first remaining row.
#[must_use]
pub fn edited_file_menu(
    entries: &[EditedCandidate],
    pins: &[String],
    stored_pins: usize,
    current: Option<&str>,
) -> EditedFileMenu {
    let mut rows = Vec::new();
    for rel in pins {
        rows.push(worklist_row(rel, true));
    }
    let mut rest: Vec<&EditedCandidate> = entries
        .iter()
        .filter(|entry| edited_file_openable(entry.staged, entry.unstaged))
        .filter(|entry| pins.iter().all(|pin| pin != &entry.rel))
        .collect();
    rest.sort_by(|a, b| {
        b.modified_ms
            .cmp(&a.modified_ms)
            .then_with(|| a.rel.cmp(&b.rel))
    });
    for entry in &rest {
        rows.push(worklist_row(&entry.rel, false));
    }
    let listed = rows.len();
    omit_header_worklist_row(&mut rows, current);
    EditedFileMenu {
        active: stored_pins > 0 || edited_path_shows_menu(listed, current.is_some()),
        rows,
    }
}

fn worklist_row(rel: &str, pinned: bool) -> EditedFileMenuRow {
    EditedFileMenuRow {
        rel: rel.to_string(),
        label: edited_file_label(rel),
        current: false,
        pinned,
        highlight: false,
    }
}

/// Drop the header file. The first remaining row is the open highlight.
fn omit_header_worklist_row(rows: &mut Vec<EditedFileMenuRow>, current: Option<&str>) {
    let Some(rel) = current else {
        return;
    };
    if let Some(index) = rows.iter().position(|row| row.rel == rel) {
        rows.remove(index);
    }
}

/// One width for the open Worklist bar and the list under it.
/// `cap` is the path's room before the header controls. `0` means uncapped.
/// `trailing_w` is Copy path plus Clear all Pins.
#[must_use]
pub fn worklist_shared_width(button_w: i32, rows_w: i32, trailing_w: i32, cap: i32) -> i32 {
    let button_w = button_w.max(1);
    // The open bar is the path plus the trailing controls. The list matches
    // that, even when the path is longer than the label's ellipsized width.
    let floor = button_w.saturating_add(trailing_w.max(0)).max(button_w);
    let want = rows_w.max(floor);
    if cap > 0 {
        want.min(cap.max(floor)).max(floor)
    } else {
        want
    }
}

/// Pin beside the closed Worklist button. Only for the open file, and only
/// while that button is showing and the list is closed.
#[must_use]
pub fn worklist_header_pin_shown(has_file: bool, menu_open: bool, dropdown: bool) -> bool {
    has_file && !menu_open && dropdown
}

/// Actions that leave the Files view or open another overlay.
/// Live accelerators for these names close Worklist. `win.edited-files` is not
/// one of them: that chord toggles the list.
#[must_use]
pub fn worklist_nav_actions() -> &'static [&'static str] {
    &[
        "win.show-files-tab",
        "win.show-github-tab",
        "win.show-history-tab",
        "win.open-repository-list",
        "win.github-catalog",
        "win.show-github-account",
        "win.push",
        "win.filter-files",
        "win.toggle-history",
        "win.toggle-tools",
        "win.new-tools-tab",
        "win.cycle-tools-session",
        "win.show-primary-menu",
        "win.show-help-overlay",
        "win.preferences",
        "win.toggle-fullscreen",
        "app.about",
        "app.quit",
    ]
}

/// True when `action` is a navigation chord that should close Worklist.
#[must_use]
pub fn worklist_closes_on_action(action: &str) -> bool {
    worklist_nav_actions().contains(&action)
}

/// Ctrl+Shift+. pins the file open on the Files tab.
/// Shift makes the keyval `greater` on a US layout, so both names match.
#[must_use]
pub fn worklist_pin_accels() -> &'static [&'static str] {
    &["<Control><Shift>period", "<Control><Shift>greater"]
}

/// True for Ctrl+Shift+. with no Alt or Super.
#[must_use]
pub fn worklist_pin_chord(
    period: bool,
    greater: bool,
    control: bool,
    shift: bool,
    alt: bool,
    super_mod: bool,
) -> bool {
    (period || greater) && control && shift && !alt && !super_mod
}

/// Files-tree label for pinning the clicked file.
#[must_use]
pub fn tree_pin_menu_label(pinned: bool) -> &'static str {
    if pinned {
        "Unpin from Worklist"
    } else {
        "Pin to Worklist"
    }
}

/// The path menu opens when two or more uncommitted files can be opened.
#[must_use]
pub fn edited_file_menu_active(openable: usize) -> bool {
    openable >= 2
}

/// A press closes the open menu only when it is outside the path button and the list.
///
/// The button's own click is the toggle. Treating that press as outside closes
/// the menu and the button then opens it again on release.
#[must_use]
pub fn edited_menu_press_closes(open: bool, on_button: bool, on_panel: bool) -> bool {
    open && !on_button && !on_panel
}

/// Rectangle of the edited-files list in the window overlay.
///
/// `None` when the host has no size, so open leaves the menu closed.
/// The top edge meets the path button with `join` pixels of overlap.
/// Width is the wider of the button and the rows, clamped to the host.
/// Height stops at `max_h` and at the space under the button.
#[must_use]
pub fn edited_menu_placement(
    button_x: f32,
    button_y: f32,
    button_w: f32,
    button_h: f32,
    content_w: i32,
    content_h: i32,
    host_w: i32,
    host_h: i32,
    max_h: i32,
    join: i32,
) -> Option<(i32, i32, i32, i32)> {
    if host_w <= 0 || host_h <= 0 {
        return None;
    }
    let x = button_x.round() as i32;
    let y = (button_y + button_h).round() as i32 - join;
    let button_px = (button_w.round() as i32).max(1);
    let room = (host_w - x).saturating_sub(8).max(button_px);
    let width = content_w.max(button_px).min(room).max(1);
    let room_h = (host_h - y).max(1);
    let height = content_h.max(1).min(max_h.max(1)).min(room_h);
    Some((x, y, width, height))
}

/// Pixels from `origin_x` to the host edge, minus the overlay margin.
/// `0` when the host has no width. This is the open bar and list cap.
#[must_use]
pub fn edited_overlay_room(host_w: i32, origin_x: i32) -> i32 {
    if host_w <= 0 {
        return 0;
    }
    (host_w - origin_x).saturating_sub(8).max(1)
}

/// Open Worklist bar on the window overlay.
///
/// `list_w` is this frame's list width. The bar uses that width, so the
/// two match. `host_w` is the only cap. The rect may pass the Versions slot.
#[must_use]
pub fn edited_open_bar_rect(
    button_x: i32,
    button_y: i32,
    button_h: i32,
    list_w: i32,
    host_w: i32,
) -> (i32, i32, i32, i32) {
    let list_w = list_w.max(1);
    let width = if host_w > 0 {
        list_w.min(edited_overlay_room(host_w, button_x).max(1))
    } else {
        list_w
    };
    (button_x, button_y, width.max(1), button_h.max(1))
}

/// Overlay rect for `get-child-position`. An empty cache is 1×1 so GTK's
/// default placer (natural size at the origin) cannot cover the window.
#[must_use]
pub fn edited_overlay_rect(cached: Option<(i32, i32, i32, i32)>) -> (i32, i32, i32, i32) {
    cached.unwrap_or((0, 0, 1, 1))
}

/// GTK rejects a scrolled-window minimum above the current maximum, and a
/// maximum below the current minimum. `-1` means unset.
/// `next < 0` asks to clear a pair that is still set.
#[must_use]
pub fn scroll_content_needs_reset(current_min: i32, current_max: i32, next: i32) -> bool {
    if next < 0 {
        return current_min >= 0 || current_max >= 0;
    }
    (current_min >= 0 && next < current_min) || (current_max >= 0 && next > current_max)
}

/// CSS min-height of one edited-files row (`button.flat.file-edited-row`).
pub const EDITED_MENU_ROW_PX: i32 = 32;

/// Full list height and the height the open animation grows to.
///
/// `measured` is the rows' natural height at the menu width. A cold measure
/// often returns a single row; that stride is scaled by `rows` so the animation
/// covers every file. A measure that already covers the list is kept.
#[must_use]
pub fn edited_menu_heights(rows: i32, measured: i32, max_h: i32) -> (i32, i32) {
    let cap = max_h.max(1);
    if rows <= 0 {
        return (1, 1);
    }
    let measured = measured.max(0);
    let full = if rows == 1 {
        measured.max(EDITED_MENU_ROW_PX)
    } else if measured < EDITED_MENU_ROW_PX.saturating_mul(2) {
        let one = measured.max(EDITED_MENU_ROW_PX);
        rows.saturating_mul(one)
    } else {
        measured.max(rows.saturating_mul(EDITED_MENU_ROW_PX))
    };
    let full = full.max(1);
    (full, full.min(cap))
}

/// Pixels the Files path may use before the viewer half or the mode cluster.
///
/// `left` and `right` are the chrome already reserved. In a half-width viewer
/// the path stops at that column. Otherwise it stops before the right chrome.
#[must_use]
pub fn file_path_max_px(
    header_width: i32,
    left: i32,
    right: i32,
    viewer_half: bool,
    half_width: i32,
    gap: i32,
) -> i32 {
    let before_right = header_width
        .saturating_sub(left)
        .saturating_sub(right)
        .saturating_sub(gap);
    if !viewer_half {
        return before_right.max(0);
    }
    let before_half = half_width.saturating_sub(left).saturating_sub(gap);
    before_right.min(before_half).max(0)
}

/// Versions is live only for a real file, not a folder or empty/binary page.
#[must_use]
pub fn file_versions_sensitive(has_file: bool, is_dir: bool) -> bool {
    has_file && !is_dir
}

/// Versions does nothing for a PDF. The button stays visible.
#[must_use]
pub fn file_versions_offered(has_file: bool, is_dir: bool, pdf: bool) -> bool {
    file_versions_sensitive(has_file, is_dir) && !pdf
}

/// A still image puts Measure in the path-bar Versions slot.
#[must_use]
pub fn image_header_measure_shown(chrome: bool, still_image: bool) -> bool {
    chrome && still_image
}

/// Plain M toggles Measure. Ctrl, Alt, and Super keep their own shortcuts.
#[must_use]
pub fn plain_measure_letter(letter_m: bool, ctrl: bool, alt: bool, super_key: bool) -> bool {
    letter_m && !ctrl && !alt && !super_key
}

/// Header tooltip while a PDF is open.
#[must_use]
pub fn versions_pdf_tooltip() -> &'static str {
    "Versions aren't available for PDFs"
}

/// Window Versions actions stay on only for a live, non-PDF file outside Tools.
#[must_use]
pub fn versions_actions_enabled(sensitive: bool, tools_focused: bool) -> bool {
    sensitive && !tools_focused
}

/// Versions stays on only while that same sole file remains selected.
#[must_use]
pub fn versions_stays_open(same_file: bool, sole_file: bool) -> bool {
    same_file && sole_file
}

/// Adwaita symbolic for Versions **Commit message**.
#[must_use]
pub fn versions_commit_message_icon() -> &'static str {
    "help-about-symbolic"
}

/// Adwaita symbolic for **Copy into current file**.
#[must_use]
pub fn versions_copy_icon() -> &'static str {
    "application-exit-symbolic"
}

/// Framed Versions **Close**. Same control style as After **Open**, and it
/// takes that slot on the right of After while Versions is open.
#[must_use]
pub fn versions_close_label() -> &'static str {
    "Close"
}

/// Versions left pane has no Then heading; the commit list is the place.
#[must_use]
pub fn time_machine_shows_then_title() -> bool {
    false
}

/// After-pane title for the Files time-machine view (worktree side).
#[must_use]
pub fn time_machine_current_label() -> &'static str {
    "Current"
}

/// Accessible name for the Versions line-change-only control.
#[cfg(test)]
#[must_use]
pub fn line_change_only_check_label() -> &'static str {
    "Changes"
}

/// Versions line-change glyph (`data/icons/Adwaita/view/delta-symbolic.svg`).
#[must_use]
pub fn line_change_only_check_icon() -> &'static str {
    "delta-symbolic"
}

/// Tooltip for [`line_change_only_check_label`].
#[must_use]
pub fn line_change_only_check_tooltip() -> &'static str {
    "Show line changes"
}

/// Enter copies the open version into the file. The commit list keeps Enter
/// while it is open. Shift, Ctrl, Alt, and Super stay with their own keys.
#[must_use]
pub fn version_plain_activate(
    is_return: bool,
    control: bool,
    alt: bool,
    super_key: bool,
    shift: bool,
) -> bool {
    is_return && !control && !alt && !super_key && !shift
}

/// One Versions dropdown row: date, then commit id, then subject.
#[must_use]
pub fn version_dropdown_label(when: &str, short_id: &str, subject: &str) -> String {
    let mut label = String::new();
    if !when.is_empty() {
        label.push_str(when);
        label.push_str("  ");
    }
    label.push_str(short_id);
    if !subject.is_empty() {
        label.push_str("  ");
        label.push_str(subject);
    }
    label
}

/// History expander title, reused by the Versions commit-message card.
#[must_use]
pub fn version_commit_title(when: &str, short_id: &str) -> String {
    format!("{when}  {short_id}")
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
