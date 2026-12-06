//! Worktree file tree: list, jail, create, delete, copy. No git hooks.
//!
//! Paths are relative to the open worktree. `.git` is never listed or a dest.
//! `.git-mgr` lists only `data/` ([`super::mgr::allow_files_rel`]).
//! Listing is local filesystem only.

use std::collections::{HashMap, HashSet};
#[cfg(test)]
use std::ffi::CStr;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::git::{FileSides, StatusSide};

/// Inner tab on the left pane. Labels are Files / GitHub / History.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RepoTab {
    #[default]
    Repository,
    Commits,
    History,
}

/// Per-worktree Files | GitHub | History place. Isolated across repo switches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoView {
    pub tab: RepoTab,
    pub tree_file: Option<PathBuf>,
    pub tree_cursor: Option<PathBuf>,
    /// Every selected Files row. A two-file view needs both, not only `tree_file`.
    pub tree_picks: Vec<PathBuf>,
    pub expanded: Vec<PathBuf>,
    pub github_file: Option<(String, StatusSide)>,
    pub history_commit: Option<usize>,
    pub history_file: Option<usize>,
    pub clipboard: Vec<PathBuf>,
    /// Files editor vertical place (`0` = top, [`SCROLL_PLACE_MAX`] = bottom).
    pub editor_scroll: u32,
    /// Markdown Viewer vertical place, same scale.
    pub viewer_scroll: u32,
    /// Left file of a two-file view. Editor half, then preview half.
    pub compare_left_editor: u32,
    pub compare_left_viewer: u32,
    /// Right file of a two-file view. Editor half, then preview half.
    pub compare_right_editor: u32,
    pub compare_right_viewer: u32,
}

/// Denominator for [`scroll_place`]: `0` is top, this value is the bottom.
pub const SCROLL_PLACE_MAX: u32 = 1_000_000;

/// Map an adjustment (`value` / (`upper` − `page`)) onto `0..=SCROLL_PLACE_MAX`.
#[must_use]
pub fn scroll_place(value: f64, upper: f64, page: f64) -> u32 {
    let span = (upper - page).max(0.0);
    if !(span > 0.0) || !value.is_finite() {
        return 0;
    }
    let t = (value / span).clamp(0.0, 1.0);
    (t * f64::from(SCROLL_PLACE_MAX)).round() as u32
}

/// Inverse of [`scroll_place`].
#[must_use]
pub fn scroll_value(place: u32, upper: f64, page: f64) -> f64 {
    let span = (upper - page).max(0.0);
    span * (f64::from(place.min(SCROLL_PLACE_MAX)) / f64::from(SCROLL_PLACE_MAX))
}

#[cfg(test)]
#[must_use]
pub fn repo_view_default() -> RepoView {
    RepoView::default()
}

/// Snapshot/restore when leaving one worktree for a different one.
#[must_use]
pub fn repo_view_should_isolate(previous: Option<&Path>, next: &Path) -> bool {
    previous.is_some_and(|prev| prev != next)
}

/// Stored tab for a returning visit; Files when this worktree has no snapshot.
#[must_use]
pub fn repo_view_tab(stored: Option<&RepoView>) -> RepoTab {
    stored.map_or(RepoTab::Repository, |view| view.tab)
}

/// Walk commits and build History expanders only when opening onto History.
#[must_use]
pub fn history_rows_needed(tab: Option<RepoTab>) -> bool {
    tab == Some(RepoTab::History)
}

/// Ctrl+O library rebuild is not required to switch sessions unless the picker is open.
#[must_use]
pub fn session_switch_rebuilds_library(isolate: bool, picker_open: bool) -> bool {
    !isolate || picker_open
}

/// Files tab (worktree tree). Internal variant stays `RepoTab::Repository`.
pub const TAB_FILES: &str = "Files";
/// GitHub tab (status/stage/commit). Internal variant stays `RepoTab::Commits`.
pub const TAB_GITHUB: &str = "GitHub";
/// History tab (commit expander list).
pub const TAB_HISTORY: &str = "History";

/// Ctrl+1 Files, Ctrl+2 GitHub, Ctrl+3 History. Other digits are none.
#[must_use]
pub fn repo_tab_for_ctrl_digit(digit: u8) -> Option<RepoTab> {
    match digit {
        1 => Some(RepoTab::Repository),
        2 => Some(RepoTab::Commits),
        3 => Some(RepoTab::History),
        _ => None,
    }
}

/// Ctrl+Shift+G opens the GitHub account slide-down signed in or out.
#[must_use]
pub fn github_account_shortcut_opens(_signed_in: bool) -> bool {
    true
}

/// Sidebar landing tab after a successful open. Always Files (not History).
#[must_use]
pub fn open_repo_tab(_has_conflicts: bool, _has_changes: bool) -> RepoTab {
    RepoTab::Repository
}

/// Tab after a status refresh.
/// A merge conflict that was not already showing opens GitHub.
/// An existing conflict keeps the current tab, so Files and History stay reachable.
#[must_use]
pub fn repo_tab_after_status(
    first: bool,
    was_conflicted: bool,
    now_conflicted: bool,
    current: RepoTab,
) -> RepoTab {
    if now_conflicted && (first || !was_conflicted) {
        RepoTab::Commits
    } else if first {
        open_repo_tab(false, false)
    } else {
        live_repo_tab(current, false, false, false)
    }
}

/// Tab after a status refresh. Keep the current tab (last active in this session).
#[must_use]
pub fn live_repo_tab(
    current: RepoTab,
    _user_chose: bool,
    _was_clean: bool,
    _is_clean: bool,
) -> RepoTab {
    current
}

/// File rows only. Section switchers are gone.
#[must_use]
pub fn tree_nav_len(file_count: usize) -> usize {
    file_count
}

/// Vertical chrome slots for one left-pane tab.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RepoSlot {
    Tabs,
    TreeActions,
    Tree,
    CommitLists,
    Composer,
    HistoryList,
}

/// Tabs, then that tab's body. No History switcher bar.
#[cfg(test)]
#[must_use]
pub fn repo_pane_slots(tab: RepoTab) -> &'static [RepoSlot] {
    match tab {
        RepoTab::Repository => &[RepoSlot::Tabs, RepoSlot::TreeActions, RepoSlot::Tree],
        RepoTab::Commits => &[RepoSlot::Tabs, RepoSlot::CommitLists, RepoSlot::Composer],
        RepoTab::History => &[RepoSlot::Tabs, RepoSlot::HistoryList],
    }
}

/// Repository|Commits stay on their own row (icons are `TreeActions`).
#[must_use]
pub fn tabs_row_is_switcher_only() -> bool {
    true
}

/// GDK button for the Repository tree context menu.
#[must_use]
pub fn tree_context_button() -> u32 {
    3
}

/// Where the pointer was when the context menu opened.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeMenuTarget {
    File,
    Folder,
    Empty,
    /// Two or more tree rows are selected.
    Many,
}

#[must_use]
pub fn tree_menu_target(on_row: bool, is_dir: bool, selected: usize) -> TreeMenuTarget {
    if !on_row {
        TreeMenuTarget::Empty
    } else if selected >= 2 {
        TreeMenuTarget::Many
    } else if is_dir {
        TreeMenuTarget::Folder
    } else {
        TreeMenuTarget::File
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeMenuItem {
    NewFile,
    NewFolder,
    Copy,
    Paste,
    Rename,
    Delete,
    Versions,
    PinWorklist,
    Properties,
    Expand,
    Collapse,
}

fn tree_menu_base(target: TreeMenuTarget) -> &'static [TreeMenuItem] {
    match target {
        TreeMenuTarget::File => &[
            TreeMenuItem::NewFile,
            TreeMenuItem::NewFolder,
            TreeMenuItem::Copy,
            TreeMenuItem::Paste,
            TreeMenuItem::Rename,
            TreeMenuItem::Delete,
            TreeMenuItem::PinWorklist,
            TreeMenuItem::Versions,
            TreeMenuItem::Properties,
        ],
        TreeMenuTarget::Folder => &[
            TreeMenuItem::NewFile,
            TreeMenuItem::NewFolder,
            TreeMenuItem::Copy,
            TreeMenuItem::Paste,
            TreeMenuItem::Rename,
            TreeMenuItem::Delete,
            TreeMenuItem::Properties,
        ],
        TreeMenuTarget::Empty => &[
            TreeMenuItem::NewFile,
            TreeMenuItem::NewFolder,
            TreeMenuItem::Paste,
        ],
        TreeMenuTarget::Many => &[
            TreeMenuItem::Copy,
            TreeMenuItem::Paste,
            TreeMenuItem::Delete,
            TreeMenuItem::Properties,
        ],
    }
}

/// Expand and Collapse sit above Properties, and only on a folder that has children.
#[must_use]
pub fn tree_menu_items(target: TreeMenuTarget, folder_has_children: bool) -> Vec<TreeMenuItem> {
    let mut items = tree_menu_base(target).to_vec();
    if target == TreeMenuTarget::Folder && folder_has_children {
        let at = items
            .iter()
            .position(|item| *item == TreeMenuItem::Properties)
            .unwrap_or(items.len());
        items.insert(at, TreeMenuItem::Collapse);
        items.insert(at, TreeMenuItem::Expand);
    }
    items
}

/// Locked `.git-mgr` and `data/` folders keep Copy and Paste and hide Rename and Delete.
#[must_use]
pub fn tree_menu_locked_hides(item: TreeMenuItem, locked_dir: bool) -> bool {
    locked_dir && matches!(item, TreeMenuItem::Rename | TreeMenuItem::Delete)
}

/// Paste is enabled when in-app copy, an OS file list / uri-list, or a screenshot image is present.
#[must_use]
pub fn tree_menu_paste_sensitive(
    internal: bool,
    os_file_list: bool,
    os_uri_list: bool,
    os_image: bool,
) -> bool {
    internal || os_file_list || os_uri_list || os_image
}

/// Existing jailed helpers — the menu does not add a write path.
/// Versions reuses the Files Current view. Properties is read-only metadata.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeMenuAction {
    CreateFile,
    CreateDir,
    Copy,
    Paste,
    Rename,
    Delete,
    Versions,
    PinWorklist,
    Properties,
    Expand,
    Collapse,
}

#[must_use]
pub fn tree_menu_action(item: TreeMenuItem) -> TreeMenuAction {
    match item {
        TreeMenuItem::NewFile => TreeMenuAction::CreateFile,
        TreeMenuItem::NewFolder => TreeMenuAction::CreateDir,
        TreeMenuItem::Copy => TreeMenuAction::Copy,
        TreeMenuItem::Paste => TreeMenuAction::Paste,
        TreeMenuItem::Rename => TreeMenuAction::Rename,
        TreeMenuItem::Delete => TreeMenuAction::Delete,
        TreeMenuItem::Versions => TreeMenuAction::Versions,
        TreeMenuItem::PinWorklist => TreeMenuAction::PinWorklist,
        TreeMenuItem::Properties => TreeMenuAction::Properties,
        TreeMenuItem::Expand => TreeMenuAction::Expand,
        TreeMenuItem::Collapse => TreeMenuAction::Collapse,
    }
}

/// GAction id on the files-page group (popover parent must see this prefix).
#[must_use]
pub fn tree_menu_action_name(item: TreeMenuItem) -> &'static str {
    match item {
        TreeMenuItem::NewFile => "tree.new-file",
        TreeMenuItem::NewFolder => "tree.new-folder",
        TreeMenuItem::Copy => "tree.copy",
        TreeMenuItem::Paste => "tree.paste",
        TreeMenuItem::Rename => "tree.rename",
        TreeMenuItem::Delete => "tree.delete",
        TreeMenuItem::Versions => "tree.versions",
        TreeMenuItem::PinWorklist => "tree.pin-worklist",
        TreeMenuItem::Properties => "tree.properties",
        TreeMenuItem::Expand => "tree.expand",
        TreeMenuItem::Collapse => "tree.collapse",
    }
}

/// Autohide would swallow the next right-click (dismiss only). Reuse instead.
/// Outside left-clicks (including markdown Preview) dismiss via capture
/// `wire_tree_menu_outside_dismiss`. Leaving the app dismisses via
/// `wire_tree_menu_app_inactive`.
#[must_use]
pub fn tree_menu_autohide() -> bool {
    false
}

/// Popover parent relative to the files `ScrolledWindow`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeMenuHost {
    OutsideScroll,
}

#[must_use]
pub fn tree_menu_host_kind() -> TreeMenuHost {
    TreeMenuHost::OutsideScroll
}

/// Side the tree menu opens toward (into the content column).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeMenuSide {
    Right,
}

#[must_use]
pub fn tree_menu_position() -> TreeMenuSide {
    TreeMenuSide::Right
}

/// Paint for one Repository tree row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeHighlight {
    Selected,
    Cursor,
    None,
}

/// Current match wins; else cursor; else none. Paths compared as [`Path`].
#[must_use]
pub fn tree_highlight(current: Option<&Path>, cursor: Option<&Path>, row: &Path) -> TreeHighlight {
    if current == Some(row) {
        TreeHighlight::Selected
    } else if cursor == Some(row) {
        TreeHighlight::Cursor
    } else {
        TreeHighlight::None
    }
}

/// Selected if `row` is in `picks`; else cursor; else none.
#[must_use]
pub fn tree_highlight_picks(picks: &[PathBuf], cursor: Option<&Path>, row: &Path) -> TreeHighlight {
    if picks.iter().any(|path| path.as_path() == row) {
        TreeHighlight::Selected
    } else if cursor == Some(row) {
        TreeHighlight::Cursor
    } else {
        TreeHighlight::None
    }
}

/// Ctrl+click toggles; Shift+click is a range. Same as GitHub file lists.
#[must_use]
pub fn tree_click_exclusive(ctrl: bool, shift: bool) -> bool {
    !ctrl && !shift
}

#[must_use]
pub fn tree_toggle_picks(mut picks: Vec<PathBuf>, key: PathBuf) -> Vec<PathBuf> {
    if let Some(at) = picks.iter().position(|path| path == &key) {
        picks.remove(at);
    } else {
        picks.push(key);
    }
    picks
}

/// Paths a Files Copy or Delete acts on.
///
/// A menu click on a selected row uses every selected row. A menu click on
/// any other row uses that row alone. With no menu, the selection wins.
/// A lone current row is the fallback.
#[must_use]
pub fn tree_action_rels(
    menu: Option<&Path>,
    picks: &[PathBuf],
    current: Option<&Path>,
) -> Vec<PathBuf> {
    if let Some(rel) = menu {
        if picks.iter().any(|pick| pick.as_path() == rel) {
            tree_delete_roots(picks)
        } else {
            vec![rel.to_path_buf()]
        }
    } else if picks.is_empty() {
        current.into_iter().map(Path::to_path_buf).collect()
    } else {
        tree_delete_roots(picks)
    }
}

/// Drop nested picks when an ancestor is also selected (delete the parent).
#[must_use]
pub fn tree_delete_roots(paths: &[PathBuf]) -> Vec<PathBuf> {
    paths
        .iter()
        .filter(|path| {
            !paths
                .iter()
                .any(|other| *other != **path && path.starts_with(other))
        })
        .cloned()
        .collect()
}

#[must_use]
pub fn tree_range_picks(ordered: &[PathBuf], anchor: &Path, end: &Path) -> Vec<PathBuf> {
    let a = ordered
        .iter()
        .position(|path| path.as_path() == anchor)
        .unwrap_or(0);
    let b = ordered
        .iter()
        .position(|path| path.as_path() == end)
        .unwrap_or(0);
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    ordered[lo..=hi].to_vec()
}

/// Pointer click on a tree row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeClick {
    OpenFile,
    ToggleDir,
}

#[must_use]
pub fn tree_click(is_dir: bool) -> TreeClick {
    if is_dir {
        TreeClick::ToggleDir
    } else {
        TreeClick::OpenFile
    }
}

/// Vertical offset to keep after the Files list rebuilds.
/// The saved place stays. A shorter list clamps. A non-finite save is the top.
#[must_use]
pub fn tree_scroll_after_rebuild(saved: f64, new_upper: f64, page_size: f64) -> f64 {
    if !saved.is_finite() || saved <= 0.0 {
        return 0.0;
    }
    let max = (new_upper - page_size).max(0.0);
    if !max.is_finite() {
        return 0.0;
    }
    saved.min(max)
}

/// Offset that puts the row on screen. A row already in view does not move.
#[must_use]
pub fn tree_scroll_row_into_view(
    value: f64,
    page_size: f64,
    upper: f64,
    row_y: f64,
    row_height: f64,
) -> f64 {
    let page = if page_size.is_finite() {
        page_size.max(0.0)
    } else {
        0.0
    };
    let max = (upper - page).max(0.0);
    let current = if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    };
    if !max.is_finite() {
        return 0.0;
    }
    if !row_y.is_finite() || !row_height.is_finite() || row_height <= 0.0 {
        return current.min(max);
    }
    let top = row_y.max(0.0);
    let bottom = top + row_height;
    let next = if top < current {
        top
    } else if bottom > current + page {
        (bottom - page).max(0.0)
    } else {
        current
    };
    next.clamp(0.0, max)
}

/// Which pointer phase selects a tree row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreePointer {
    /// Button press starts a drag. It does not select. Named by the policy test.
    #[allow(dead_code)]
    Press,
    /// Button release selects, and only when that gesture was not a drag.
    Release,
}

#[must_use]
pub fn tree_pointer_selects(phase: TreePointer) -> bool {
    matches!(phase, TreePointer::Release)
}

/// Paths a Files drag carries.
///
/// A press on a selected row drags the rows already selected. A press on any
/// other row drags that row alone. The press does not change the selection.
#[must_use]
pub fn tree_drag_rels(pressed: &Path, picks: &[PathBuf]) -> Vec<PathBuf> {
    if picks.iter().any(|path| path.as_path() == pressed) {
        tree_delete_roots(picks)
    } else {
        vec![pressed.to_path_buf()]
    }
}

/// One directory entry. `rel` is worktree-relative (`""` is not used for rows).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeNode {
    pub name: String,
    pub rel: PathBuf,
    pub is_dir: bool,
}

/// Visible row after expanding folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleRow {
    pub node: TreeNode,
    pub depth: usize,
    pub expanded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkdirError {
    Outside,
    GitDir,
    AppDir,
    InvalidName,
    Exists,
    NotFound,
    InsideSource,
    Io {
        kind: std::io::ErrorKind,
        message: String,
    },
}

impl fmt::Display for WorkdirError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Outside => write!(f, "path outside worktree"),
            Self::GitDir => write!(f, "refusing .git path"),
            Self::AppDir => write!(f, "refusing .git-mgr path"),
            Self::InvalidName => write!(f, "invalid name"),
            Self::Exists => write!(f, "already exists"),
            Self::NotFound => write!(f, "not found"),
            Self::InsideSource => write!(f, "destination is inside the source"),
            Self::Io { message, .. } => write!(f, "{message}"),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeDrill {
    Expand,
    Collapse,
    Parent,
    None,
}

#[must_use]
pub fn tree_right(is_dir: bool, expanded: bool) -> TreeDrill {
    if is_dir && !expanded {
        TreeDrill::Expand
    } else {
        TreeDrill::None
    }
}

#[must_use]
pub fn tree_left(is_dir: bool, expanded: bool) -> TreeDrill {
    if is_dir && expanded {
        TreeDrill::Collapse
    } else {
        TreeDrill::Parent
    }
}

/// Parent of a relative path. `None` means the worktree root.
#[must_use]
pub fn parent_rel(rel: &Path) -> Option<PathBuf> {
    let parent = rel.parent()?;
    if parent.as_os_str().is_empty() {
        None
    } else {
        Some(parent.to_path_buf())
    }
}

/// Ancestor directories of `rel`, root-first. A file at the worktree root
/// yields an empty list.
#[must_use]
pub fn tree_ancestor_dirs(rel: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut parent = parent_rel(rel);
    while let Some(dir) = parent {
        dirs.push(dir.clone());
        parent = parent_rel(&dir);
    }
    dirs.reverse();
    dirs
}

/// True when a Files-tab filter would hide `rel` (so reveal should clear it).
#[must_use]
pub fn tree_reveal_clears_filter(query: &str, rel: &Path) -> bool {
    tree_filter_active(query) && !tree_path_matches(rel, query)
}

/// Folder → itself; file → parent; none → root.
#[must_use]
pub fn paste_dest(selected: Option<&Path>, is_dir: bool) -> PathBuf {
    match selected {
        None => PathBuf::new(),
        Some(rel) if is_dir => rel.to_path_buf(),
        Some(rel) => parent_rel(rel).unwrap_or_default(),
    }
}

/// Hold this long over a folder during a drag before it expands.
pub const TREE_DROP_EXPAND_MS: u64 = 1000;

/// Drop operation for a Files tree drop.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeDropOp {
    Move,
    Copy,
}

/// Control held during a drop copies; a plain drop moves.
#[must_use]
pub fn tree_drop_op(ctrl_held: bool) -> TreeDropOp {
    if ctrl_held {
        TreeDropOp::Copy
    } else {
        TreeDropOp::Move
    }
}

/// True when the pointer row is the dragged row.
///
/// Drop time still refuses that row. Hovering it does not cancel the drag.
#[must_use]
pub fn tree_drag_hover_cancels_on_source(
    source: Option<&Path>,
    hovered_row: Option<&Path>,
) -> bool {
    match (source, hovered_row) {
        (Some(src), Some(row)) => src == row,
        _ => false,
    }
}

/// Pointer place while a drag is over the Files list.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TreeDropHover {
    /// Folder row: selected-style highlight; expand after [`TREE_DROP_EXPAND_MS`].
    Folder(PathBuf),
    /// File row: insertion marker on that row; dest is the file's parent.
    InsertFile(PathBuf),
    /// Gap / list end: list-end marker; dest is worktree root.
    InsertEnd,
}

/// Folder vs file vs empty-list dest for a COPY drag at that row.
#[must_use]
pub fn tree_drop_hover(rel: Option<&Path>, is_dir: bool) -> TreeDropHover {
    match rel {
        Some(path) if is_dir => TreeDropHover::Folder(path.to_path_buf()),
        Some(path) => TreeDropHover::InsertFile(path.to_path_buf()),
        None => TreeDropHover::InsertEnd,
    }
}

/// Jailed COPY dest for [`tree_drop_hover`] (same rules as [`paste_dest`]).
#[must_use]
pub fn tree_drop_hover_dest(hover: &TreeDropHover) -> PathBuf {
    match hover {
        TreeDropHover::Folder(rel) => paste_dest(Some(rel), true),
        TreeDropHover::InsertFile(rel) => paste_dest(Some(rel), false),
        TreeDropHover::InsertEnd => paste_dest(None, false),
    }
}

/// No-drop when the hover dest is the source's parent, the source, or inside it.
///
/// A sibling folder is a move into that folder. The list-end gap is the worktree
/// root, so it is a no-drop only for an item that already lives there.
#[must_use]
pub fn tree_drop_hover_is_noop(source: Option<&Path>, dest: &Path) -> bool {
    let Some(source) = source else {
        return false;
    };
    if dest.as_os_str().is_empty() {
        return parent_rel(source).is_none();
    }
    if dest == source || dest.starts_with(source) {
        return true;
    }
    match parent_rel(source) {
        Some(parent) => dest == parent.as_path(),
        None => false,
    }
}

/// Folder to expand after the hold; files and gaps never auto-open.
#[must_use]
pub fn tree_drop_expand_folder(hover: &TreeDropHover) -> Option<&Path> {
    match hover {
        TreeDropHover::Folder(rel) => Some(rel.as_path()),
        TreeDropHover::InsertFile(_) | TreeDropHover::InsertEnd => None,
    }
}

/// Restart the expand timer when the folder dest identity changes.
#[must_use]
pub fn tree_drop_expand_resets(held: Option<&Path>, current: Option<&Path>) -> bool {
    held != current
}

/// Expand only while the pointer still names that same folder dest.
#[must_use]
pub fn tree_drop_expand_holds(held: Option<&Path>, current: Option<&Path>) -> bool {
    match (held, current) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// Rel for paste dest: `current`, else first pick. Empty selection is root
/// even if a keyboard cursor still points at a folder.
#[must_use]
pub fn paste_selection_rel<'a>(
    current: Option<&'a Path>,
    picks: &'a [PathBuf],
) -> Option<&'a Path> {
    current.or_else(|| picks.first().map(PathBuf::as_path))
}

/// Clipboard / drop MIME Nautilus uses when `GdkFileList` is absent.
pub const URI_LIST_MIME: &str = "text/uri-list";

/// GNOME Files copy. The first line is `copy` or `cut`, then `file:` URIs.
pub const GNOME_COPIED_FILES_MIME: &str = "x-special/gnome-copied-files";

/// How far inside the Files viewport a drag starts scrolling.
pub const FILES_DRAG_SCROLL_EDGE: f64 = 48.0;

/// Signed scroll step while a drag is `pointer_in_view` pixels into the viewport.
/// The step grows as the pointer nears the screen edge, and is zero in the middle.
/// A short page has no edge zone.
#[must_use]
pub fn files_drag_scroll_delta(pointer_in_view: f64, page: f64) -> f64 {
    if !pointer_in_view.is_finite() || !page.is_finite() || page <= 32.0 {
        return 0.0;
    }
    let edge = FILES_DRAG_SCROLL_EDGE.min(page / 3.0);
    let depth = if pointer_in_view < edge {
        edge - pointer_in_view
    } else if pointer_in_view > page - edge {
        pointer_in_view - (page - edge)
    } else {
        return 0.0;
    };
    let t = (depth / edge).clamp(0.0, 1.0);
    let step = 6.0 + t * t * 50.0;
    if pointer_in_view < edge {
        -step
    } else {
        step
    }
}

/// One GNOME Files clipboard body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GnomeCopied {
    pub cut: bool,
    pub paths: Vec<PathBuf>,
}

/// `copy` or `cut`, then `file:` URIs. Anything else is empty.
#[must_use]
pub fn parse_gnome_copied_files(text: &str) -> GnomeCopied {
    let mut lines = text.lines();
    let Some(op) = lines.next() else {
        return GnomeCopied {
            cut: false,
            paths: Vec::new(),
        };
    };
    let op = op.trim().trim_end_matches('\r');
    let cut = match op {
        "cut" => true,
        "copy" => false,
        _ => {
            return GnomeCopied {
                cut: false,
                paths: Vec::new(),
            };
        }
    };
    GnomeCopied {
        cut,
        paths: lines.filter_map(file_uri_list_line).collect(),
    }
}

pub const IMAGE_PNG_MIME: &str = "image/png";

pub const IMAGE_JPEG_MIME: &str = "image/jpeg";

/// Largest screenshot read from the clipboard.
pub const SCREENSHOT_READ_MAX: usize = 32 * 1024 * 1024;

/// Prefer PNG when both image types are on the clipboard.
#[must_use]
pub fn clipboard_image_mime(has_png: bool, has_jpeg: bool) -> Option<&'static str> {
    if has_png {
        Some(IMAGE_PNG_MIME)
    } else if has_jpeg {
        Some(IMAGE_JPEG_MIME)
    } else {
        None
    }
}

/// Append one clipboard chunk. An empty chunk means the stream finished.
/// `Err` means the assembled image would pass [`SCREENSHOT_READ_MAX`].
pub fn append_screenshot_chunk(buf: &mut Vec<u8>, chunk: &[u8], max: usize) -> Result<bool, ()> {
    if chunk.is_empty() {
        return Ok(true);
    }
    if buf.len().saturating_add(chunk.len()) > max {
        return Err(());
    }
    buf.extend_from_slice(chunk);
    Ok(false)
}

/// File extension for a clipboard image, after the magic bytes match.
#[must_use]
pub fn screenshot_image_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        Some("jpg")
    } else {
        None
    }
}

/// Write clipboard image bytes into a jailed folder as `Screenshot.png` or `Screenshot.jpg`.
pub fn write_screenshot(
    workdir: &Path,
    parent_rel: &Path,
    ext: &str,
    bytes: &[u8],
) -> Result<PathBuf, WorkdirError> {
    if screenshot_image_ext(bytes) != Some(ext) {
        return Err(WorkdirError::NotFound);
    }
    let preferred = format!("Screenshot.{ext}");
    validate_name(&preferred)?;
    let parent = jail_abs(workdir, parent_rel)?;
    if !parent.is_dir() {
        return Err(WorkdirError::NotFound);
    }
    let name = unique_name(&parent, &preferred);
    validate_name(&name)?;
    let dest_rel = if parent_rel.as_os_str().is_empty() {
        PathBuf::from(&name)
    } else {
        parent_rel.join(&name)
    };
    refuse_mgr_dir_mutation(&dest_rel)?;
    rel_is_safe(&dest_rel)?;
    let dest = parent.join(&name);
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&dest)
        .and_then(|mut file| {
            use std::io::Write;
            file.write_all(bytes)?;
            Ok(())
        })
        .map_err(|err| {
            if err.kind() == io::ErrorKind::AlreadyExists {
                WorkdirError::Exists
            } else {
                io_err(err)
            }
        })?;
    Ok(dest_rel)
}

/// CSS class on the Files list host while a file drop is over it.
pub const FILES_DROP_TARGET_CLASS: &str = "files-drop-target";

/// Folder under a COPY drag; same paint as click-selected (`selected`).
pub const FILES_DROP_HOVER_CLASS: &str = "drop-hover";

/// Insertion marker on a file row (copy into that file's parent).
pub const FILES_DROP_INSERT_CLASS: &str = "files-drop-insert";

/// Insertion marker at the list end (copy into the worktree root).
pub const FILES_DROP_INSERT_END_CLASS: &str = "files-drop-insert-end";

/// Primary click on the Files list deselects only when it did not hit a row.
#[must_use]
pub fn tree_empty_list_deselects(hit_row: bool) -> bool {
    !hit_row
}

/// Local `file:` paths from a `text/uri-list` body. Comments, blanks, and
/// non-file URIs are skipped.
#[must_use]
pub fn paths_from_uri_list(text: &str) -> Vec<PathBuf> {
    text.lines().filter_map(file_uri_list_line).collect()
}

fn file_uri_list_line(line: &str) -> Option<PathBuf> {
    let line = line.trim().trim_end_matches('\r').trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    file_uri_to_path(line)
}

fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let uri = uri.split_once('#').map_or(uri, |(head, _)| head);
    let uri = uri.split_once('?').map_or(uri, |(head, _)| head);
    let rest = uri.strip_prefix("file:")?;
    let path = file_uri_path(rest)?;
    let decoded = percent_decode_path(path)?;
    if !decoded.starts_with('/') {
        return None;
    }
    Some(PathBuf::from(decoded))
}

fn file_uri_path(rest: &str) -> Option<&str> {
    if let Some(after) = rest.strip_prefix("//") {
        if after.starts_with('/') {
            return Some(after);
        }
        let local = after.strip_prefix("localhost")?;
        if local.starts_with('/') {
            Some(local)
        } else {
            None
        }
    } else if rest.starts_with('/') {
        Some(rest)
    } else {
        None
    }
}

fn percent_decode_path(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_nibble(bytes[i + 1])?;
            let lo = hex_nibble(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EditKey {
    C,
    V,
    Delete,
    F2,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeEdit {
    Copy,
    Paste,
    Delete,
    Rename,
}

#[must_use]
pub fn tree_edit_key(
    ctrl: bool,
    shift: bool,
    alt: bool,
    super_key: bool,
    key: EditKey,
) -> Option<TreeEdit> {
    if alt || super_key {
        return None;
    }
    if ctrl {
        if shift {
            return None;
        }
        return match key {
            EditKey::C => Some(TreeEdit::Copy),
            EditKey::V => Some(TreeEdit::Paste),
            EditKey::Delete | EditKey::F2 => None,
        };
    }
    match key {
        EditKey::Delete => Some(TreeEdit::Delete),
        EditKey::F2 if !shift => Some(TreeEdit::Rename),
        EditKey::C | EditKey::V | EditKey::F2 => None,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeCreate {
    File,
    Folder,
}

#[must_use]
pub fn tree_create_key(
    ctrl: bool,
    shift: bool,
    alt: bool,
    super_key: bool,
    n: bool,
) -> Option<TreeCreate> {
    if !n || !ctrl || alt || super_key {
        return None;
    }
    if shift {
        Some(TreeCreate::Folder)
    } else {
        Some(TreeCreate::File)
    }
}

pub fn validate_name(name: &str) -> Result<(), WorkdirError> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name == ".git"
        || super::mgr::is_mgr_name(name)
    {
        return Err(WorkdirError::InvalidName);
    }
    if name.contains('/') || name.contains('\\') || name.contains('\0') {
        return Err(WorkdirError::InvalidName);
    }
    if Path::new(name)
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(WorkdirError::InvalidName);
    }
    Ok(())
}

fn io_err(err: io::Error) -> WorkdirError {
    WorkdirError::Io {
        kind: err.kind(),
        message: err.to_string(),
    }
}

pub(crate) fn with_workdir_operation<T>(
    workdir: &Path,
    action: &str,
    operation: impl FnOnce() -> Result<T, WorkdirError>,
) -> Result<T, WorkdirError> {
    let guard = crate::git::WorktreeOperationGuard::acquire(workdir, action)
        .map_err(|error| io_err(io::Error::other(error.message().to_string())))?;
    let result = operation();
    if let Some(guard) = guard {
        if let Err(error) = guard.verify(&format!(
            "{action} may have changed the worktree; inspect it before retrying"
        )) {
            let message = match result {
                Ok(_) => error.message().to_string(),
                Err(operation_error) => format!("{operation_error}; {}", error.message()),
            };
            return Err(io_err(io::Error::other(message)));
        }
    }
    result
}

fn canon_dir(path: &Path) -> Result<PathBuf, WorkdirError> {
    fs::canonicalize(path).map_err(io_err)
}

fn rel_is_safe(rel: &Path) -> Result<(), WorkdirError> {
    if rel.is_absolute() {
        return Err(WorkdirError::Outside);
    }
    for component in rel.components() {
        match component {
            Component::Normal(name) => {
                if name == ".git" {
                    return Err(WorkdirError::GitDir);
                }
            }
            Component::CurDir => {}
            Component::ParentDir | Component::Prefix(_) | Component::RootDir => {
                return Err(WorkdirError::Outside);
            }
        }
    }
    if !super::mgr::allow_files_rel(rel) {
        return Err(WorkdirError::AppDir);
    }
    Ok(())
}

fn is_under(root: &Path, path: &Path) -> bool {
    path == root || path.strip_prefix(root).is_ok()
}

fn ensure_under(root: &Path, path: &Path) -> Result<(), WorkdirError> {
    if !is_under(root, path) {
        return Err(WorkdirError::Outside);
    }
    let git = root.join(".git");
    if path == git || is_under(&git, path) {
        return Err(WorkdirError::GitDir);
    }
    let rel = path.strip_prefix(root).unwrap_or(Path::new(""));
    if !super::mgr::allow_files_rel(rel) {
        return Err(WorkdirError::AppDir);
    }
    Ok(())
}

/// Absolute path for a system open.
///
/// A symlink is accepted only when [`fs::canonicalize`] stays on a file
/// inside the worktree. A dangling link is [`WorkdirError::Outside`].
/// Delete and create keep using [`jail_abs`], which can still name the link.
pub fn jail_open_abs(workdir: &Path, rel: &Path) -> Result<PathBuf, WorkdirError> {
    rel_is_safe(rel)?;
    let root = canon_dir(workdir)?;
    if rel.as_os_str().is_empty() {
        return Err(WorkdirError::Outside);
    }
    let joined = root.join(rel);
    let meta = fs::symlink_metadata(&joined).map_err(|_| WorkdirError::NotFound)?;
    if meta.is_dir() {
        return Err(WorkdirError::Outside);
    }
    let canon = canon_dir(&joined).map_err(|_| WorkdirError::Outside)?;
    ensure_under(&root, &canon)?;
    if !canon.is_file() {
        return Err(WorkdirError::Outside);
    }
    Ok(canon)
}

/// Absolute path for a worktree-relative `rel` (`""` is the worktree).
pub fn jail_abs(workdir: &Path, rel: &Path) -> Result<PathBuf, WorkdirError> {
    rel_is_safe(rel)?;
    let root = canon_dir(workdir)?;
    if rel.as_os_str().is_empty() {
        return Ok(root);
    }
    let joined = root.join(rel);
    if joined.exists() {
        let canon = canon_dir(&joined)?;
        ensure_under(&root, &canon)?;
        Ok(canon)
    } else {
        let parent = joined.parent().ok_or(WorkdirError::Outside)?;
        if !parent.exists() {
            return Err(WorkdirError::NotFound);
        }
        let canon_parent = canon_dir(parent)?;
        ensure_under(&root, &canon_parent)?;
        Ok(joined)
    }
}

fn skip_name(name: &str) -> bool {
    name == ".git" || super::mgr::is_mgr_name(name)
}

/// List filter. `.git` stays hidden. `.git-mgr` shows only where
/// [`super::mgr::allow_files_rel`] allows (`data/` and its children).
fn skip_listed(parent_rel: &Path, name: &str) -> bool {
    if name == ".git" {
        return true;
    }
    let child_rel = if parent_rel.as_os_str().is_empty() {
        PathBuf::from(name)
    } else {
        parent_rel.join(name)
    };
    !super::mgr::allow_files_rel(&child_rel)
}

fn refuse_mgr_dir_mutation(rel: &Path) -> Result<(), WorkdirError> {
    if super::mgr::files_dir_locked(rel) {
        Err(WorkdirError::AppDir)
    } else {
        Ok(())
    }
}

fn sort_nodes(nodes: &mut [TreeNode]) {
    nodes.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    });
}

/// Immediate children of `rel`. Omits `.git`. At the worktree root, includes
/// `.git-mgr`. Listing `.git-mgr` emits only `data`. Does not follow
/// escaping dir symlinks.
pub fn list_children(workdir: &Path, rel: &Path) -> Result<Vec<TreeNode>, WorkdirError> {
    let abs = jail_abs(workdir, rel)?;
    if !abs.is_dir() {
        return Err(WorkdirError::NotFound);
    }
    let root = canon_dir(workdir)?;
    let mut nodes = Vec::new();
    let entries = fs::read_dir(&abs).map_err(io_err)?;
    for entry in entries {
        let entry = entry.map_err(io_err)?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if skip_listed(rel, name) {
            continue;
        }
        let child_rel = if rel.as_os_str().is_empty() {
            PathBuf::from(name)
        } else {
            rel.join(name)
        };
        if rel_is_safe(&child_rel).is_err() {
            continue;
        }
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            Err(_) => continue,
        };
        let is_dir = meta.is_dir();
        if is_dir {
            let Ok(canon) = fs::canonicalize(entry.path()) else {
                continue;
            };
            if ensure_under(&root, &canon).is_err() {
                continue;
            }
        }
        nodes.push(TreeNode {
            name: name.to_string(),
            rel: child_rel,
            is_dir,
        });
    }
    sort_nodes(&mut nodes);
    Ok(nodes)
}

/// Flatten expanded folders. `expanded` holds worktree-relative dir paths.
pub fn flatten_visible(
    workdir: &Path,
    expanded: &HashSet<PathBuf>,
) -> Result<Vec<VisibleRow>, WorkdirError> {
    let mut out = Vec::new();
    flatten_walk(workdir, Path::new(""), 0, expanded, &mut out)?;
    Ok(out)
}

fn flatten_walk(
    workdir: &Path,
    rel: &Path,
    depth: usize,
    expanded: &HashSet<PathBuf>,
    out: &mut Vec<VisibleRow>,
) -> Result<(), WorkdirError> {
    for node in list_children(workdir, rel)? {
        let is_expanded = node.is_dir && expanded.contains(&node.rel);
        let child_rel = node.rel.clone();
        let is_dir = node.is_dir;
        out.push(VisibleRow {
            node,
            depth,
            expanded: is_expanded,
        });
        if is_dir && is_expanded {
            flatten_walk(workdir, &child_rel, depth + 1, expanded, out)?;
        }
    }
    Ok(())
}

/// Whitespace-only query shows the normal expanded tree.
#[must_use]
pub fn tree_filter_active(query: &str) -> bool {
    !query.trim().is_empty()
}

/// Files-list title when the open worktree has no listed paths.
pub const FILES_EMPTY_TITLE: &str = "Empty Repository";

/// Files-list hint under [`FILES_EMPTY_TITLE`].
pub const FILES_EMPTY_BODY: &str = "Create a File (Ctrl+N) or a Folder (Ctrl+Shift+N).";

/// Show the empty-repository notice only for an open worktree with no rows
/// and no active filter. A filter that matches nothing stays blank.
#[must_use]
pub fn files_empty_visible(row_count: usize, filtering: bool, repo_open: bool) -> bool {
    repo_open && row_count == 0 && !filtering
}

fn tree_filter_tokens(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .filter(|token| !token.is_empty())
        .map(|token| token.to_lowercase())
        .collect()
}

fn token_is_glob(token: &str) -> bool {
    token.contains('*') || token.contains('?')
}

fn glob_match(pat: &str, text: &str) -> bool {
    glob_match_bytes(pat.as_bytes(), text.as_bytes())
}

/// Typeahead: `*.m` also tries `*.m*` so `.md` still hits while typing.
fn glob_token_matches(token: &str, name: &str, path: &str) -> bool {
    if glob_match(token, name) || glob_match(token, path) {
        return true;
    }
    if token.ends_with('*') {
        return false;
    }
    let mut prefix = String::with_capacity(token.len() + 1);
    prefix.push_str(token);
    prefix.push('*');
    glob_match(&prefix, name) || glob_match(&prefix, path)
}

fn glob_match_bytes(pat: &[u8], text: &[u8]) -> bool {
    let mut i = 0;
    let mut j = 0;
    let mut star_i = None;
    let mut star_j = 0;
    while j < text.len() {
        if i < pat.len() && (pat[i] == b'?' || pat[i] == text[j]) {
            i += 1;
            j += 1;
        } else if i < pat.len() && pat[i] == b'*' {
            star_i = Some(i);
            star_j = j;
            i += 1;
        } else if let Some(si) = star_i {
            i = si + 1;
            star_j += 1;
            j = star_j;
        } else {
            return false;
        }
    }
    while i < pat.len() && pat[i] == b'*' {
        i += 1;
    }
    i == pat.len()
}

fn path_filter_key(rel: &Path) -> String {
    rel.components()
        .filter_map(|component| match component {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
        .to_lowercase()
}

/// Ordered substring tokens on the relative path; `*` / `?` tokens are globs
/// against the basename or the full relative path. Case-insensitive.
#[must_use]
pub fn tree_path_matches(rel: &Path, query: &str) -> bool {
    let tokens = tree_filter_tokens(query);
    if tokens.is_empty() {
        return true;
    }
    let path = path_filter_key(rel);
    let name = rel
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_lowercase();
    let mut rest = path.as_str();
    for token in &tokens {
        if token_is_glob(token) {
            if !glob_token_matches(token, &name, &path) {
                return false;
            }
        } else {
            match rest.find(token.as_str()) {
                Some(at) => rest = &rest[at + token.len()..],
                None => return false,
            }
        }
    }
    true
}

/// Every worktree file under `workdir`. Skips `.git` and hidden `.git-mgr`
/// siblings (`github/`, `worklist/`, `library.json`). Does not follow
/// escaping dir symlinks. No git2.
pub fn list_all_files(workdir: &Path) -> Result<Vec<PathBuf>, WorkdirError> {
    let mut out = Vec::new();
    collect_files(workdir, Path::new(""), &mut out)?;
    Ok(out)
}

fn collect_files(workdir: &Path, rel: &Path, out: &mut Vec<PathBuf>) -> Result<(), WorkdirError> {
    for node in list_children(workdir, rel)? {
        if node.is_dir {
            collect_files(workdir, &node.rel, out)?;
        } else {
            out.push(node.rel);
        }
    }
    Ok(())
}

/// True when the Files list would show at least one child of `rel`.
#[must_use]
pub fn folder_has_children(workdir: &Path, rel: &Path) -> bool {
    list_children(workdir, rel).is_ok_and(|nodes| !nodes.is_empty())
}

/// Open `rel` and each immediate child folder.
///
/// A folder already open under `rel` stays in the set. Closing a folder in
/// between with the arrow removes only that folder, so Expand opens it again
/// when something further down is still open.
#[must_use]
pub fn expand_folder_level(
    mut open: HashSet<PathBuf>,
    rel: &Path,
    children: &[TreeNode],
) -> HashSet<PathBuf> {
    if children.is_empty() {
        return open;
    }
    let deeper: Vec<PathBuf> = open
        .iter()
        .filter(|path| path.starts_with(rel) && path.as_path() != rel)
        .cloned()
        .collect();
    open.insert(rel.to_path_buf());
    for child in children {
        if child.is_dir {
            open.insert(child.rel.clone());
        }
    }
    for path in deeper {
        let mut parent = parent_rel(&path);
        while let Some(dir) = parent {
            if !dir.starts_with(rel) || dir == rel {
                break;
            }
            let next = parent_rel(&dir);
            open.insert(dir);
            parent = next;
        }
        open.insert(path);
    }
    open
}

/// Drop `rel` and every path under it. Other open folders stay.
#[must_use]
pub fn collapse_folder_tree(mut open: HashSet<PathBuf>, rel: &Path) -> HashSet<PathBuf> {
    open.retain(|path| path != rel && !path.starts_with(rel));
    open
}

/// Matching files plus ancestor directories. Empty folders are omitted.
/// Directories follow `expanded` (not auto-opened). Same dirs-first sort as
/// `list_children`.
#[must_use]
pub fn filter_tree_rows(
    files: &[PathBuf],
    query: &str,
    expanded: &HashSet<PathBuf>,
) -> Vec<VisibleRow> {
    if !tree_filter_active(query) {
        return Vec::new();
    }
    let hits: Vec<&Path> = files
        .iter()
        .filter(|rel| tree_path_matches(rel, query))
        .map(PathBuf::as_path)
        .collect();
    rows_for_hits(&hits, expanded)
}

fn rows_for_hits(hits: &[&Path], expanded: &HashSet<PathBuf>) -> Vec<VisibleRow> {
    let mut dirs = HashSet::new();
    for hit in hits {
        let mut parent = parent_rel(hit);
        while let Some(dir) = parent {
            dirs.insert(dir.clone());
            parent = parent_rel(&dir);
        }
    }
    let mut kids: HashMap<PathBuf, Vec<TreeNode>> = HashMap::new();
    for dir in &dirs {
        let Some(name) = dir.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let parent = parent_rel(dir).unwrap_or_default();
        kids.entry(parent).or_default().push(TreeNode {
            name: name.to_string(),
            rel: dir.clone(),
            is_dir: true,
        });
    }
    for hit in hits {
        let Some(name) = hit.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let parent = parent_rel(hit).unwrap_or_default();
        kids.entry(parent).or_default().push(TreeNode {
            name: name.to_string(),
            rel: hit.to_path_buf(),
            is_dir: false,
        });
    }
    for nodes in kids.values_mut() {
        sort_nodes(nodes);
    }
    let mut out = Vec::new();
    walk_filter_kids(Path::new(""), 0, &kids, expanded, &mut out);
    out
}

fn walk_filter_kids(
    parent: &Path,
    depth: usize,
    kids: &HashMap<PathBuf, Vec<TreeNode>>,
    expanded: &HashSet<PathBuf>,
    out: &mut Vec<VisibleRow>,
) {
    let Some(nodes) = kids.get(parent) else {
        return;
    };
    for node in nodes {
        let is_dir = node.is_dir;
        let child = node.rel.clone();
        let is_expanded = is_dir && expanded.contains(&child);
        out.push(VisibleRow {
            node: node.clone(),
            depth,
            expanded: is_expanded,
        });
        if is_expanded {
            walk_filter_kids(&child, depth + 1, kids, expanded, out);
        }
    }
}

#[must_use]
pub fn unique_name(parent: &Path, name: &str) -> String {
    if !parent.join(name).exists() {
        return name.to_string();
    }
    let (stem, ext) = split_filename(name);
    for i in 1..1000 {
        let candidate = if ext.is_empty() {
            format!("{stem} ({i})")
        } else {
            format!("{stem} ({i}).{ext}")
        };
        if !parent.join(&candidate).exists() {
            return candidate;
        }
    }
    name.to_string()
}

fn split_filename(name: &str) -> (String, String) {
    match name.rfind('.') {
        Some(idx) if idx > 0 => (name[..idx].to_string(), name[idx + 1..].to_string()),
        _ => (name.to_string(), String::new()),
    }
}

pub fn create_file(workdir: &Path, parent_rel: &Path, name: &str) -> Result<PathBuf, WorkdirError> {
    with_workdir_operation(workdir, "create worktree file", || {
        validate_name(name)?;
        let parent = jail_abs(workdir, parent_rel)?;
        if !parent.is_dir() {
            return Err(WorkdirError::NotFound);
        }
        let dest_rel = if parent_rel.as_os_str().is_empty() {
            PathBuf::from(name)
        } else {
            parent_rel.join(name)
        };
        refuse_mgr_dir_mutation(&dest_rel)?;
        rel_is_safe(&dest_rel)?;
        let dest = parent.join(name);
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dest)
            .map_err(|err| {
                if err.kind() == io::ErrorKind::AlreadyExists {
                    WorkdirError::Exists
                } else {
                    io_err(err)
                }
            })?;
        Ok(dest_rel)
    })
}

pub fn create_dir(workdir: &Path, parent_rel: &Path, name: &str) -> Result<PathBuf, WorkdirError> {
    with_workdir_operation(workdir, "create worktree directory", || {
        validate_name(name)?;
        let parent = jail_abs(workdir, parent_rel)?;
        if !parent.is_dir() {
            return Err(WorkdirError::NotFound);
        }
        let dest_rel = if parent_rel.as_os_str().is_empty() {
            PathBuf::from(name)
        } else {
            parent_rel.join(name)
        };
        refuse_mgr_dir_mutation(&dest_rel)?;
        rel_is_safe(&dest_rel)?;
        let dest = parent.join(name);
        fs::create_dir(&dest).map_err(|err| {
            if err.kind() == io::ErrorKind::AlreadyExists {
                WorkdirError::Exists
            } else {
                io_err(err)
            }
        })?;
        Ok(dest_rel)
    })
}

pub fn delete_path(workdir: &Path, rel: &Path) -> Result<(), WorkdirError> {
    with_workdir_operation(workdir, "delete worktree path", || {
        if rel.as_os_str().is_empty() {
            return Err(WorkdirError::InvalidName);
        }
        refuse_mgr_dir_mutation(rel)?;
        let abs = jail_abs(workdir, rel)?;
        unlink_abs(&abs)
    })
}

/// One Files delete that landed in the desktop trash and can be put back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashedItem {
    pub original: PathBuf,
    pub name: String,
}

/// Absolute jailed path for a Files delete. The caller tries the trash first.
pub fn jailed_abs(workdir: &Path, rel: &Path) -> Result<PathBuf, WorkdirError> {
    if rel.as_os_str().is_empty() {
        return Err(WorkdirError::InvalidName);
    }
    refuse_mgr_dir_mutation(rel)?;
    jail_abs(workdir, rel)
}

fn unlink_abs(abs: &Path) -> Result<(), WorkdirError> {
    let meta = fs::symlink_metadata(abs).map_err(|_| WorkdirError::NotFound)?;
    if meta.is_dir() {
        fs::remove_dir_all(abs).map_err(io_err)?;
    } else {
        fs::remove_file(abs).map_err(io_err)?;
    }
    Ok(())
}

/// `$XDG_DATA_HOME/Trash`, the trash GIO uses for a file on this machine.
#[must_use]
pub fn user_trash_dir() -> PathBuf {
    if let Some(data) = std::env::var_os("XDG_DATA_HOME") {
        if !data.is_empty() {
            return PathBuf::from(data).join("Trash");
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".local/share/Trash");
    }
    PathBuf::from("/tmp/Trash")
}

/// `Path=` from a freedesktop `.trashinfo` body. Percent-encoding is decoded.
#[must_use]
pub fn trashinfo_original(body: &str) -> Option<PathBuf> {
    for line in body.lines() {
        let line = line.trim().trim_end_matches('\r');
        let Some(rest) = line.strip_prefix("Path=") else {
            continue;
        };
        let decoded = percent_decode_path(rest).unwrap_or_else(|| rest.to_string());
        if decoded.starts_with('/') {
            return Some(PathBuf::from(decoded));
        }
    }
    None
}

/// Newest trash entry whose `Path=` is `original`.
#[must_use]
pub fn latest_trash_name(original: &Path) -> Option<String> {
    let info = user_trash_dir().join("info");
    let entries = fs::read_dir(&info).ok()?;
    let mut best: Option<(std::time::SystemTime, String)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Some(stem) = name.strip_suffix(".trashinfo") else {
            continue;
        };
        let Ok(body) = fs::read_to_string(&path) else {
            continue;
        };
        let Some(recorded) = trashinfo_original(&body) else {
            continue;
        };
        if recorded != original {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        let replace = match &best {
            None => true,
            Some((when, _)) => modified >= *when,
        };
        if replace {
            best = Some((modified, stem.to_string()));
        }
    }
    best.map(|(_, name)| name)
}

pub(crate) fn restore_trashed_items(
    workdir: &Path,
    trash_root: &Path,
    items: &[TrashedItem],
) -> Result<(), WorkdirError> {
    with_workdir_operation(workdir, "restore deleted worktree paths", || {
        let mut first_error = None;
        for item in items {
            if let Err(error) = restore_trashed_item_inner(trash_root, item) {
                first_error.get_or_insert(error);
            }
        }
        first_error.map_or(Ok(()), Err)
    })
}

fn restore_trashed_item_inner(trash_root: &Path, item: &TrashedItem) -> Result<(), WorkdirError> {
    if item.name.is_empty() || item.name.contains('/') || item.name.contains('\0') {
        return Err(WorkdirError::InvalidName);
    }
    let src = trash_root.join("files").join(&item.name);
    if item.original.exists() {
        return Err(WorkdirError::Exists);
    }
    let Some(parent) = item.original.parent() else {
        return Err(WorkdirError::NotFound);
    };
    if !parent.is_dir() {
        return Err(WorkdirError::NotFound);
    }
    fs::rename(&src, &item.original).map_err(io_err)?;
    let _ = fs::remove_file(
        trash_root
            .join("info")
            .join(format!("{}.trashinfo", item.name)),
    );
    Ok(())
}

/// Same-parent basename change. Refuses `.git`, `..`, existing dest, and outside.
pub fn rename_path(workdir: &Path, rel: &Path, new_name: &str) -> Result<PathBuf, WorkdirError> {
    with_workdir_operation(workdir, "rename worktree path", || {
        if rel.as_os_str().is_empty() {
            return Err(WorkdirError::InvalidName);
        }
        refuse_mgr_dir_mutation(rel)?;
        validate_name(new_name)?;
        let src = jail_abs(workdir, rel)?;
        if !src.exists() {
            return Err(WorkdirError::NotFound);
        }
        let dest_rel = match parent_rel(rel) {
            Some(parent) => parent.join(new_name),
            None => PathBuf::from(new_name),
        };
        refuse_mgr_dir_mutation(&dest_rel)?;
        rel_is_safe(&dest_rel)?;
        if dest_rel == *rel {
            return Ok(dest_rel);
        }
        let dest = jail_abs(workdir, &dest_rel)?;
        if dest.exists() {
            return Err(WorkdirError::Exists);
        }
        fs::rename(&src, &dest).map_err(io_err)?;
        Ok(dest_rel)
    })
}

/// After a rename, map a stored relative path onto the new name.
#[must_use]
pub fn retarget_rel(current: &Path, from: &Path, to: &Path) -> PathBuf {
    if current == from {
        return to.to_path_buf();
    }
    match current.strip_prefix(from) {
        Ok(rest) => to.join(rest),
        Err(_) => current.to_path_buf(),
    }
}

/// Move a worktree file or folder into `dest_parent`.
///
/// Folders move with `fs::rename` just like files. Moving into the same parent
/// is a no-op; moving a folder into itself or a child returns `InsideSource`.
pub fn move_path(
    workdir: &Path,
    src_rel: &Path,
    dest_parent: &Path,
) -> Result<PathBuf, WorkdirError> {
    with_workdir_operation(workdir, "move worktree path", || {
        if src_rel.as_os_str().is_empty() {
            return Err(WorkdirError::InvalidName);
        }
        refuse_mgr_dir_mutation(src_rel)?;
        let name = src_rel
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or(WorkdirError::InvalidName)?;
        validate_name(name)?;
        let src = jail_abs(workdir, src_rel)?;
        if !src.exists() {
            return Err(WorkdirError::NotFound);
        }
        let parent = jail_abs(workdir, dest_parent)?;
        if !parent.is_dir() {
            return Err(WorkdirError::NotFound);
        }
        let dest_rel = if dest_parent.as_os_str().is_empty() {
            PathBuf::from(name)
        } else {
            dest_parent.join(name)
        };
        refuse_mgr_dir_mutation(&dest_rel)?;
        rel_is_safe(&dest_rel)?;
        if dest_rel == *src_rel {
            return Ok(dest_rel);
        }
        if src.is_dir() && (dest_parent == src_rel || dest_parent.starts_with(src_rel)) {
            return Err(WorkdirError::InsideSource);
        }
        let dest = parent.join(name);
        if src.is_dir() {
            let src_canon = fs::canonicalize(&src).unwrap_or_else(|_| src.clone());
            if is_under(&src_canon, &dest) {
                return Err(WorkdirError::InsideSource);
            }
        }
        if dest.exists() {
            return Err(WorkdirError::Exists);
        }
        fs::rename(&src, &dest).map_err(io_err)?;
        Ok(dest_rel)
    })
}

/// Map an absolute path back to its worktree-relative path when it lives inside `workdir`.
#[must_use]
pub fn worktree_rel_for_abs(workdir: &Path, abs: &Path) -> Option<PathBuf> {
    if let Ok(rel) = abs.strip_prefix(workdir) {
        if !rel.as_os_str().is_empty() && rel_is_safe(rel).is_ok() {
            return Some(rel.to_path_buf());
        }
    }
    let canon_root = fs::canonicalize(workdir).ok()?;
    let canon_abs = fs::canonicalize(abs).ok()?;
    let rel = canon_abs.strip_prefix(&canon_root).ok()?;
    if rel.as_os_str().is_empty() || rel_is_safe(rel).is_err() {
        return None;
    }
    Some(rel.to_path_buf())
}

pub fn copy_path(
    workdir: &Path,
    src_rel: &Path,
    dest_parent: &Path,
    dest_name: &str,
) -> Result<PathBuf, WorkdirError> {
    with_workdir_operation(workdir, "copy worktree path", || {
        refuse_mgr_dir_mutation(src_rel)?;
        let src = jail_abs(workdir, src_rel)?;
        copy_abs_into(workdir, &src, dest_parent, dest_name)
    })
}

/// Copy an absolute source (Files drop or clipboard) into a jailed dest folder.
pub fn paste_external(
    workdir: &Path,
    dest_parent: &Path,
    src_abs: &Path,
    dest_name: &str,
) -> Result<PathBuf, WorkdirError> {
    with_workdir_operation(workdir, "paste into worktree", || {
        if !src_abs.exists() {
            return Err(WorkdirError::NotFound);
        }
        copy_abs_into(workdir, src_abs, dest_parent, dest_name)
    })
}

fn copy_abs_into(
    workdir: &Path,
    src_abs: &Path,
    dest_parent: &Path,
    dest_name: &str,
) -> Result<PathBuf, WorkdirError> {
    validate_name(dest_name)?;
    let parent = jail_abs(workdir, dest_parent)?;
    if !parent.is_dir() {
        return Err(WorkdirError::NotFound);
    }
    let name = unique_name(&parent, dest_name);
    validate_name(&name)?;
    let dest = parent.join(&name);
    let dest_rel = if dest_parent.as_os_str().is_empty() {
        PathBuf::from(&name)
    } else {
        dest_parent.join(&name)
    };
    rel_is_safe(&dest_rel)?;
    if src_abs.is_dir() {
        let src_canon = match fs::canonicalize(src_abs) {
            Ok(path) => path,
            Err(_) => src_abs.to_path_buf(),
        };
        if is_under(&src_canon, &dest) {
            return Err(WorkdirError::InsideSource);
        }
        copy_dir_all(src_abs, &dest)?;
    } else {
        fs::copy(src_abs, &dest).map_err(io_err)?;
    }
    Ok(dest_rel)
}

fn copy_dir_all(src: &Path, dest: &Path) -> Result<(), WorkdirError> {
    fs::create_dir(dest).map_err(io_err)?;
    for entry in fs::read_dir(src).map_err(io_err)? {
        let entry = entry.map_err(io_err)?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if skip_name(name) {
            continue;
        }
        let from = entry.path();
        let to = dest.join(name);
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            Err(_) => continue,
        };
        if meta.is_dir() {
            if from.is_symlink() {
                continue;
            }
            copy_dir_all(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(io_err)?;
        }
    }
    Ok(())
}

/// Worktree bytes as After-only preview data. No filters.
/// Tree open uses [`load_file`]; Commits/History tests still call this.
#[allow(dead_code)]
pub fn load_preview(workdir: &Path, rel: &Path) -> Result<FileSides, WorkdirError> {
    let abs = jail_abs(workdir, rel)?;
    if abs.is_dir() {
        return Err(WorkdirError::NotFound);
    }
    let bytes = fs::read(&abs).map_err(io_err)?;
    let binary = bytes.contains(&0);
    let text = if binary {
        None
    } else {
        Some(String::from_utf8_lossy(&bytes).into_owned())
    };
    Ok(FileSides {
        path: rel.to_string_lossy().into_owned(),
        old_text: None,
        new_text: text,
        binary,
    })
}

/// Worktree bytes for the Repository editor. No diff sides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeFile {
    pub rel: PathBuf,
    pub text: Option<String>,
    pub binary: bool,
    pub editable: bool,
}

/// Files larger than this are not loaded into the editor.
pub(crate) const EDITOR_TEXT_MAX: u64 = 2 * 1024 * 1024;
/// First slice painted before the remainder of a large file is read off the UI thread.
pub const FIRST_CHUNK_BYTES: usize = 64 * 1024;

pub fn load_file(workdir: &Path, rel: &Path) -> Result<WorktreeFile, WorkdirError> {
    let abs = jail_abs(workdir, rel)?;
    if abs.is_dir() {
        return Err(WorkdirError::NotFound);
    }
    if fs::metadata(&abs).map(|meta| meta.len()).unwrap_or(0) > EDITOR_TEXT_MAX {
        return Ok(WorktreeFile {
            rel: rel.to_path_buf(),
            text: None,
            binary: false,
            editable: false,
        });
    }
    let bytes = fs::read(&abs).map_err(io_err)?;
    if bytes.contains(&0) {
        return Ok(WorktreeFile {
            rel: rel.to_path_buf(),
            text: None,
            binary: true,
            editable: false,
        });
    }
    match String::from_utf8(bytes) {
        Ok(text) => Ok(WorktreeFile {
            rel: rel.to_path_buf(),
            text: Some(text),
            binary: false,
            editable: true,
        }),
        Err(_) => Ok(WorktreeFile {
            rel: rel.to_path_buf(),
            text: None,
            binary: false,
            editable: false,
        }),
    }
}

/// Initial slice of a worktree file plus whether a background pass should read the rest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeFileHead {
    pub file: WorktreeFile,
    pub truncated: bool,
    /// Byte length of the file at the moment the head was read.
    pub size: u64,
}

/// Later stream reads use this size. The head stays [`FIRST_CHUNK_BYTES`].
pub const STREAM_CHUNK_BYTES: usize = 256 * 1024;

/// Why a streaming read stopped before the whole file was text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StreamFail {
    Io(String),
    Binary,
    NotUtf8,
    TooLarge,
}

/// One message from the streaming reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StreamMsg {
    Chunk {
        text: String,
        bytes_through: u64,
    },
    Done {
        len: u64,
        mtime: std::time::SystemTime,
        changed: bool,
    },
    Fail(StreamFail),
}

/// Valid UTF-8 prefix of a byte chunk cut at an arbitrary byte count.
/// Strips up to 3 trailing continuation bytes when the chunk boundary lands
/// inside a multi-byte scalar; returns `None` if earlier bytes are not UTF-8.
#[must_use]
pub fn trim_utf8_chunk(bytes: &[u8]) -> Option<&str> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Some(text),
        Err(err) => {
            if err.error_len().is_some() {
                None
            } else {
                std::str::from_utf8(&bytes[..err.valid_up_to()]).ok()
            }
        }
    }
}

#[cfg(test)]
static LOAD_FILE_HEAD_COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Zero the `load_file_head` counter so a test can count the next park.
#[cfg(test)]
pub(crate) fn reset_load_file_head_count() {
    LOAD_FILE_HEAD_COUNT.store(0, std::sync::atomic::Ordering::SeqCst);
}

/// How many times `load_file_head` has run since the last reset.
#[cfg(test)]
#[must_use]
pub(crate) fn load_file_head_count() -> u64 {
    LOAD_FILE_HEAD_COUNT.load(std::sync::atomic::Ordering::SeqCst)
}

pub fn load_file_head(workdir: &Path, rel: &Path) -> Result<WorktreeFileHead, WorkdirError> {
    #[cfg(test)]
    LOAD_FILE_HEAD_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    use std::io::Read as _;
    let abs = jail_abs(workdir, rel)?;
    if abs.is_dir() {
        return Err(WorkdirError::NotFound);
    }
    let len = fs::metadata(&abs).map(|meta| meta.len()).unwrap_or(0);
    if len > EDITOR_TEXT_MAX {
        return Ok(WorktreeFileHead {
            file: WorktreeFile {
                rel: rel.to_path_buf(),
                text: None,
                binary: false,
                editable: false,
            },
            truncated: false,
            size: len,
        });
    }
    if len <= FIRST_CHUNK_BYTES as u64 {
        return load_file(workdir, rel).map(|file| WorktreeFileHead {
            file,
            truncated: false,
            size: len,
        });
    }
    let handle = fs::File::open(&abs).map_err(io_err)?;
    let mut bytes = Vec::with_capacity(FIRST_CHUNK_BYTES);
    handle
        .take(FIRST_CHUNK_BYTES as u64)
        .read_to_end(&mut bytes)
        .map_err(io_err)?;
    let truncated = u64::try_from(bytes.len()).unwrap_or(0) < len;
    if bytes.contains(&0) {
        return Ok(WorktreeFileHead {
            file: WorktreeFile {
                rel: rel.to_path_buf(),
                text: None,
                binary: true,
                editable: false,
            },
            truncated: false,
            size: len,
        });
    }
    match trim_utf8_chunk(&bytes) {
        Some(slice) => Ok(WorktreeFileHead {
            file: WorktreeFile {
                rel: rel.to_path_buf(),
                text: Some(slice.to_owned()),
                binary: false,
                editable: true,
            },
            truncated,
            size: len,
        }),
        None => Ok(WorktreeFileHead {
            file: WorktreeFile {
                rel: rel.to_path_buf(),
                text: None,
                binary: false,
                editable: false,
            },
            truncated: false,
            size: len,
        }),
    }
}

/// Cut a stream block on a newline, or on a UTF-8 boundary when the line is longer.
///
/// Leftover bytes stay in `carry`. A NUL is binary. An invalid sequence is not UTF-8.
pub(crate) fn stream_cut(carry: &mut Vec<u8>, read: &[u8]) -> Result<Option<String>, StreamFail> {
    if read.is_empty() && carry.is_empty() {
        return Ok(None);
    }
    let mut block = std::mem::take(carry);
    block.extend_from_slice(read);
    if block.contains(&0) {
        return Err(StreamFail::Binary);
    }
    let newline = block.iter().rposition(|byte| *byte == b'\n');
    let mut cut_at = if let Some(pos) = newline {
        pos + 1
    } else {
        match trim_utf8_chunk(&block) {
            None => return Err(StreamFail::NotUtf8),
            Some(text) => text.len(),
        }
    };
    if newline.is_none() && cut_at > 0 && block[cut_at - 1] == b'\r' {
        cut_at -= 1;
    }
    if cut_at == 0 {
        *carry = block;
        return Ok(None);
    }
    let kept = block[..cut_at].to_vec();
    *carry = block[cut_at..].to_vec();
    match String::from_utf8(kept) {
        Ok(text) => Ok(Some(text)),
        Err(err) => {
            if err.utf8_error().error_len().is_some() {
                Err(StreamFail::NotUtf8)
            } else {
                let valid = err.utf8_error().valid_up_to();
                let mut back = err.into_bytes();
                let rest = back.split_off(valid);
                carry.splice(0..0, rest);
                match String::from_utf8(back) {
                    Ok(text) if !text.is_empty() => Ok(Some(text)),
                    _ => Ok(None),
                }
            }
        }
    }
}

/// Finish a stream: a leftover invalid sequence is not UTF-8.
pub(crate) fn stream_flush(carry: &mut Vec<u8>) -> Result<Option<String>, StreamFail> {
    if carry.is_empty() {
        return Ok(None);
    }
    if carry.contains(&0) {
        return Err(StreamFail::Binary);
    }
    match String::from_utf8(std::mem::take(carry)) {
        Ok(text) => Ok(Some(text)),
        Err(_) => Err(StreamFail::NotUtf8),
    }
}

#[cfg(test)]
struct StreamGates {
    hold: std::sync::Mutex<bool>,
    hold_cv: std::sync::Condvar,
    step: std::sync::Mutex<i64>,
    step_cv: std::sync::Condvar,
    fail_after: std::sync::atomic::AtomicI64,
    chunk: std::sync::atomic::AtomicUsize,
}

#[cfg(test)]
fn stream_gates() -> &'static StreamGates {
    static GATES: std::sync::OnceLock<StreamGates> = std::sync::OnceLock::new();
    GATES.get_or_init(|| StreamGates {
        hold: std::sync::Mutex::new(false),
        hold_cv: std::sync::Condvar::new(),
        step: std::sync::Mutex::new(-1),
        step_cv: std::sync::Condvar::new(),
        fail_after: std::sync::atomic::AtomicI64::new(-1),
        chunk: std::sync::atomic::AtomicUsize::new(0),
    })
}

/// Clear HOLD, STEP, FAIL_AFTER, and the chunk override.
#[cfg(test)]
pub(crate) fn reset_stream_gates() {
    let gates = stream_gates();
    *gates.hold.lock().expect("hold") = false;
    gates.hold_cv.notify_all();
    *gates.step.lock().expect("step") = -1;
    gates.step_cv.notify_all();
    gates
        .fail_after
        .store(-1, std::sync::atomic::Ordering::SeqCst);
    gates.chunk.store(0, std::sync::atomic::Ordering::SeqCst);
}

/// Block the reader before its first read. A 10s cap releases it.
#[cfg(test)]
pub(crate) fn set_stream_hold(on: bool) {
    let gates = stream_gates();
    *gates.hold.lock().expect("hold") = on;
    if !on {
        gates.hold_cv.notify_all();
    }
}

/// `budget` chunks may be read. `-1` does not wait. `0` waits for a release.
#[cfg(test)]
pub(crate) fn set_stream_step(budget: i64) {
    let gates = stream_gates();
    *gates.step.lock().expect("step") = budget;
    gates.step_cv.notify_all();
}

/// Allow `extra` more chunks through the STEP gate.
#[cfg(test)]
pub(crate) fn release_stream_steps(extra: i64) {
    let gates = stream_gates();
    let mut step = gates.step.lock().expect("step");
    if *step < 0 {
        return;
    }
    *step = step.saturating_add(extra);
    gates.step_cv.notify_all();
}

/// Io after `n` streamed chunks. `-1` disables the fault.
#[cfg(test)]
pub(crate) fn set_stream_fail_after(n: i64) {
    stream_gates()
        .fail_after
        .store(n, std::sync::atomic::Ordering::SeqCst);
}

/// Override the stream chunk size. `0` uses [`STREAM_CHUNK_BYTES`].
#[cfg(test)]
pub(crate) fn set_stream_chunk_bytes(n: usize) {
    stream_gates()
        .chunk
        .store(n, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(test)]
fn stream_chunk_len() -> usize {
    let custom = stream_gates()
        .chunk
        .load(std::sync::atomic::Ordering::SeqCst);
    if custom == 0 {
        STREAM_CHUNK_BYTES
    } else {
        custom
    }
}

#[cfg(not(test))]
fn stream_chunk_len() -> usize {
    STREAM_CHUNK_BYTES
}

#[cfg(test)]
fn stream_wait_hold(cancel: &std::sync::atomic::AtomicBool) {
    let gates = stream_gates();
    let start = std::time::Instant::now();
    let mut hold = gates.hold.lock().expect("hold");
    while *hold {
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        if start.elapsed() >= std::time::Duration::from_secs(10) {
            return;
        }
        let (next, _) = gates
            .hold_cv
            .wait_timeout(hold, std::time::Duration::from_millis(50))
            .expect("hold wait");
        hold = next;
    }
}

#[cfg(not(test))]
fn stream_wait_hold(_cancel: &std::sync::atomic::AtomicBool) {}

#[cfg(test)]
fn stream_wait_step(cancel: &std::sync::atomic::AtomicBool) -> bool {
    let gates = stream_gates();
    let mut step = gates.step.lock().expect("step");
    loop {
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return false;
        }
        if *step < 0 {
            return true;
        }
        if *step > 0 {
            *step -= 1;
            return true;
        }
        let (next, _) = gates
            .step_cv
            .wait_timeout(step, std::time::Duration::from_millis(50))
            .expect("step wait");
        step = next;
    }
}

#[cfg(not(test))]
fn stream_wait_step(_cancel: &std::sync::atomic::AtomicBool) -> bool {
    true
}

#[cfg(test)]
fn stream_should_fail(sent: u64) -> bool {
    let limit = stream_gates()
        .fail_after
        .load(std::sync::atomic::Ordering::SeqCst);
    limit >= 0 && sent >= u64::try_from(limit).unwrap_or(0)
}

#[cfg(not(test))]
fn stream_should_fail(_sent: u64) -> bool {
    false
}

fn path_len(path: &Path) -> u64 {
    fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
}

/// Read `path` from `head_off` to EOF and send chunks. Checks `cancel` between reads.
pub(crate) fn read_file_stream(
    path: &Path,
    head_off: u64,
    cancel: &std::sync::atomic::AtomicBool,
    tx: &std::sync::mpsc::Sender<StreamMsg>,
) {
    use std::io::{Read, Seek, SeekFrom};
    let start_meta = fs::metadata(path);
    let (start_len, start_mtime) = match start_meta {
        Ok(meta) => (meta.len(), meta.modified().unwrap_or(std::time::UNIX_EPOCH)),
        Err(err) => {
            let _ = tx.send(StreamMsg::Fail(StreamFail::Io(err.to_string())));
            return;
        }
    };
    if start_len > EDITOR_TEXT_MAX {
        let _ = tx.send(StreamMsg::Fail(StreamFail::TooLarge));
        return;
    }
    stream_wait_hold(cancel);
    if cancel.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    if path_len(path) > EDITOR_TEXT_MAX {
        let _ = tx.send(StreamMsg::Fail(StreamFail::TooLarge));
        return;
    }
    let mut file = match fs::File::open(path) {
        Ok(file) => file,
        Err(err) => {
            let _ = tx.send(StreamMsg::Fail(StreamFail::Io(err.to_string())));
            return;
        }
    };
    if file.seek(SeekFrom::Start(head_off)).is_err() {
        let _ = tx.send(StreamMsg::Fail(StreamFail::Io("seek failed".to_string())));
        return;
    }
    let mut carry = Vec::new();
    let mut sent = 0u64;
    let mut emitted = head_off;
    let chunk_len = stream_chunk_len().max(1);
    loop {
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        if stream_should_fail(sent) {
            let _ = tx.send(StreamMsg::Fail(StreamFail::Io("read failed".to_string())));
            return;
        }
        if path_len(path) > EDITOR_TEXT_MAX || emitted > EDITOR_TEXT_MAX {
            let _ = tx.send(StreamMsg::Fail(StreamFail::TooLarge));
            return;
        }
        if !stream_wait_step(cancel) {
            return;
        }
        let mut buf = vec![0u8; chunk_len];
        let n = match file.read(&mut buf) {
            Ok(n) => n,
            Err(err) => {
                let _ = tx.send(StreamMsg::Fail(StreamFail::Io(err.to_string())));
                return;
            }
        };
        if n == 0 {
            break;
        }
        match stream_cut(&mut carry, &buf[..n]) {
            Ok(Some(text)) => {
                emitted = emitted.saturating_add(u64::try_from(text.len()).unwrap_or(0));
                if emitted > EDITOR_TEXT_MAX {
                    let _ = tx.send(StreamMsg::Fail(StreamFail::TooLarge));
                    return;
                }
                sent = sent.saturating_add(1);
                let _ = tx.send(StreamMsg::Chunk {
                    text,
                    bytes_through: emitted,
                });
            }
            Ok(None) => {}
            Err(err) => {
                let _ = tx.send(StreamMsg::Fail(err));
                return;
            }
        }
    }
    if stream_should_fail(sent) {
        let _ = tx.send(StreamMsg::Fail(StreamFail::Io("read failed".to_string())));
        return;
    }
    match stream_flush(&mut carry) {
        Ok(Some(text)) => {
            emitted = emitted.saturating_add(u64::try_from(text.len()).unwrap_or(0));
            if emitted > EDITOR_TEXT_MAX {
                let _ = tx.send(StreamMsg::Fail(StreamFail::TooLarge));
                return;
            }
            let _ = tx.send(StreamMsg::Chunk {
                text,
                bytes_through: emitted,
            });
        }
        Ok(None) => {}
        Err(err) => {
            let _ = tx.send(StreamMsg::Fail(err));
            return;
        }
    }
    if path_len(path) > EDITOR_TEXT_MAX {
        let _ = tx.send(StreamMsg::Fail(StreamFail::TooLarge));
        return;
    }
    let end_meta = fs::metadata(path).ok();
    let end_len = end_meta
        .as_ref()
        .map(|meta| meta.len())
        .unwrap_or(start_len);
    let end_mtime = end_meta
        .and_then(|meta| meta.modified().ok())
        .unwrap_or(start_mtime);
    let changed = end_len != start_len || end_mtime != start_mtime;
    let _ = tx.send(StreamMsg::Done {
        len: start_len,
        mtime: start_mtime,
        changed,
    });
}

/// Jailed file bytes up to `cap`. `None` when the file is larger than `cap`.
pub fn load_capped_bytes(
    workdir: &Path,
    rel: &Path,
    cap: u64,
) -> Result<Option<Vec<u8>>, WorkdirError> {
    let abs = jail_abs(workdir, rel)?;
    if abs.is_dir() {
        return Err(WorkdirError::NotFound);
    }
    let len = fs::metadata(&abs).map(|meta| meta.len()).unwrap_or(0);
    if len > cap {
        return Ok(None);
    }
    let bytes = fs::read(&abs).map_err(io_err)?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > cap {
        return Ok(None);
    }
    Ok(Some(bytes))
}

/// `./<rel>` with `/` separators. `./` is the open worktree root.
pub fn file_display_path(workdir: &Path, rel: &Path) -> Result<String, WorkdirError> {
    rel_is_safe(rel)?;
    let _repo = workdir
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .ok_or(WorkdirError::InvalidName)?;
    if rel.as_os_str().is_empty() {
        return Ok("./".to_string());
    }
    let rel_disp = rel
        .components()
        .filter_map(|component| match component {
            Component::Normal(name) => name.to_str(),
            Component::CurDir => None,
            Component::ParentDir | Component::Prefix(_) | Component::RootDir => None,
        })
        .collect::<Vec<_>>()
        .join("/");
    if rel_disp.is_empty() {
        Ok("./".to_string())
    } else {
        Ok(format!("./{rel_disp}"))
    }
}

/// Files header tooltip: the repository opened with Ctrl+O, plus `rel`.
///
/// `$HOME` is written as `.` (`./code/git-manager/README.md`). The on-screen
/// label stays [`file_display_path`] (`./<rel>`). The string follows the
/// selected folder.
pub fn file_path_tooltip(
    workdir: &Path,
    rel: &Path,
    home: Option<&Path>,
) -> Result<String, WorkdirError> {
    rel_is_safe(rel)?;
    let mut abs = workdir.to_path_buf();
    for component in rel.components() {
        if let Component::Normal(name) = component {
            abs.push(name);
        }
    }
    Ok(home_dot_path(&abs, home))
}

/// Kind shown on the Files Properties sheet.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PathKind {
    File,
    Folder,
    Symlink,
}

/// Read-only metadata for a jailed worktree path. Not a write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathProperties {
    pub name: String,
    pub kind: PathKind,
    pub size: u64,
    pub child_count: Option<usize>,
    pub location: String,
    pub modified: i64,
    pub accessed: i64,
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
}

/// Stat a jailed path. Refuses `.git` and paths outside the worktree.
pub fn load_path_properties(workdir: &Path, rel: &Path) -> Result<PathProperties, WorkdirError> {
    let abs = jail_abs(workdir, rel)?;
    let meta = fs::symlink_metadata(&abs).map_err(|_| WorkdirError::NotFound)?;
    let name = rel
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or(".")
        .to_string();
    let kind = if meta.file_type().is_symlink() {
        PathKind::Symlink
    } else if meta.is_dir() {
        PathKind::Folder
    } else {
        PathKind::File
    };
    let child_count = if kind == PathKind::Folder {
        Some(list_children(workdir, rel)?.len())
    } else {
        None
    };
    let parent = rel.parent().unwrap_or_else(|| Path::new(""));
    let parent_abs = if parent.as_os_str().is_empty() {
        workdir.to_path_buf()
    } else {
        jail_abs(workdir, parent)?
    };
    let parent_abs = parent_abs.canonicalize().unwrap_or(parent_abs);
    let home = std::env::var_os("HOME");
    let location = home_relative_path(&parent_abs, home.as_deref().map(Path::new));
    Ok(PathProperties {
        name,
        kind,
        size: meta.len(),
        child_count,
        location,
        modified: meta.mtime(),
        accessed: meta.atime(),
        mode: meta.mode(),
        uid: meta.uid(),
        gid: meta.gid(),
    })
}

/// Absolute path with `$HOME` shown as `~` when it is a prefix.
#[must_use]
pub fn home_relative_path(abs: &Path, home: Option<&Path>) -> String {
    if let Some(home) = home {
        if abs == home {
            return "~".to_string();
        }
        if let Ok(rest) = abs.strip_prefix(home) {
            return format!("~/{}", rest.display());
        }
    }
    abs.display().to_string()
}

/// Absolute path with `$HOME` written as `.` (`./code/git-manager/README.md`).
#[must_use]
pub fn home_dot_path(abs: &Path, home: Option<&Path>) -> String {
    if let Some(home) = home {
        if abs == home {
            return ".".to_string();
        }
        if let Ok(rest) = abs.strip_prefix(home) {
            let rest = rest.display().to_string();
            if rest.is_empty() {
                return ".".to_string();
            }
            return format!("./{rest}");
        }
    }
    abs.display().to_string()
}

/// Private process flag. Not a user-facing verb. The child prints
/// `files folders bytes` and exits before GTK starts.
pub const FOLDER_TALLY_ARG: &str = "--gm-folder-tally";

/// Files, folders, and bytes under one folder. The folder itself is not included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FolderTally {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
}

/// Count everything under `rel` that the Files list can show.
///
/// A symlink is one file. Its size is the link's own length. The walk does not
/// follow it and does not leave the worktree. A directory named `.git` is skipped.
pub fn tally_folder(workdir: &Path, rel: &Path) -> Result<FolderTally, WorkdirError> {
    let root = canon_dir(workdir)?;
    let abs = jail_abs(workdir, rel)?;
    let meta = fs::symlink_metadata(&abs).map_err(io_err)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(WorkdirError::NotFound);
    }
    let mut tally = FolderTally {
        files: 0,
        folders: 0,
        bytes: 0,
    };
    tally_walk(&root, &abs, rel, &mut tally)?;
    Ok(tally)
}

/// Files, folders, and bytes for one Files selection.
///
/// One real folder matches [`tally_folder`]: descendants only, not the folder
/// itself. Any other set counts each outermost selected folder as one folder
/// plus its descendants, and each outermost selected file as one file. A path
/// inside another selected path is not counted again. A symlink is one file
/// of its own length and is not followed. A files-only set has `folders == 0`.
pub fn tally_selection(workdir: &Path, rels: &[PathBuf]) -> Result<FolderTally, WorkdirError> {
    let root = canon_dir(workdir)?;
    let mut unique = Vec::new();
    for rel in rels {
        if !unique.iter().any(|have| have == rel) {
            unique.push(rel.clone());
        }
    }
    if unique.len() == 1 && matches!(selected_kind(&root, &unique[0])?, SelectedKind::Dir) {
        return tally_folder(workdir, &unique[0]);
    }
    let outermost: Vec<PathBuf> = unique
        .iter()
        .filter(|rel| {
            !unique
                .iter()
                .any(|other| other != *rel && rel.starts_with(other))
        })
        .cloned()
        .collect();
    let mut tally = FolderTally {
        files: 0,
        folders: 0,
        bytes: 0,
    };
    for rel in &outermost {
        match selected_kind(&root, rel)? {
            SelectedKind::Dir => {
                tally.folders = tally.folders.saturating_add(1);
                let inner = tally_folder(workdir, rel)?;
                tally.files = tally.files.saturating_add(inner.files);
                tally.folders = tally.folders.saturating_add(inner.folders);
                tally.bytes = tally.bytes.saturating_add(inner.bytes);
            }
            SelectedKind::File { bytes } => {
                tally.files = tally.files.saturating_add(1);
                tally.bytes = tally.bytes.saturating_add(bytes);
            }
        }
    }
    Ok(tally)
}

enum SelectedKind {
    File { bytes: u64 },
    Dir,
}

/// Classify `rel` without following a symlink. A symlink is a file.
fn selected_kind(root: &Path, rel: &Path) -> Result<SelectedKind, WorkdirError> {
    rel_is_safe(rel)?;
    if rel.as_os_str().is_empty() {
        return Ok(SelectedKind::Dir);
    }
    let mut abs = root.to_path_buf();
    let mut comps = rel.components().peekable();
    while let Some(component) = comps.next() {
        let Component::Normal(name) = component else {
            return Err(WorkdirError::Outside);
        };
        abs.push(name);
        if !is_under(root, &abs) {
            return Err(WorkdirError::Outside);
        }
        let meta = fs::symlink_metadata(&abs).map_err(io_err)?;
        let last = comps.peek().is_none();
        if meta.file_type().is_symlink() {
            if !last {
                return Err(WorkdirError::NotFound);
            }
            return Ok(SelectedKind::File { bytes: meta.len() });
        }
        if last {
            if meta.is_dir() {
                return Ok(SelectedKind::Dir);
            }
            return Ok(SelectedKind::File { bytes: meta.len() });
        }
        if !meta.is_dir() {
            return Err(WorkdirError::NotFound);
        }
    }
    Ok(SelectedKind::Dir)
}

fn tally_walk(
    root: &Path,
    dir_abs: &Path,
    dir_rel: &Path,
    tally: &mut FolderTally,
) -> Result<(), WorkdirError> {
    let entries = fs::read_dir(dir_abs).map_err(io_err)?;
    for entry in entries {
        let Ok(entry) = entry else {
            continue;
        };
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if skip_listed(dir_rel, name) {
            continue;
        }
        let child_abs = dir_abs.join(name);
        if !is_under(root, &child_abs) {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&child_abs) else {
            continue;
        };
        let child_rel = if dir_rel.as_os_str().is_empty() {
            PathBuf::from(name)
        } else {
            dir_rel.join(name)
        };
        let kind = meta.file_type();
        if kind.is_symlink() {
            tally.files = tally.files.saturating_add(1);
            tally.bytes = tally.bytes.saturating_add(meta.len());
            continue;
        }
        if kind.is_dir() {
            tally.folders = tally.folders.saturating_add(1);
            tally_walk(root, &child_abs, &child_rel, tally)?;
            continue;
        }
        tally.files = tally.files.saturating_add(1);
        tally.bytes = tally.bytes.saturating_add(meta.len());
    }
    Ok(())
}

/// One preview line: files, folders, and [`format_byte_size`], separated by ` · `.
#[must_use]
pub fn folder_tally_line(tally: &FolderTally) -> String {
    let files = if tally.files == 1 {
        "1 file".to_string()
    } else {
        format!("{} files", tally.files)
    };
    let folders = if tally.folders == 1 {
        "1 folder".to_string()
    } else {
        format!("{} folders", tally.folders)
    };
    format!(
        "{files} \u{00b7} {folders} \u{00b7} {}",
        format_byte_size(tally.bytes)
    )
}

/// `files folders bytes` from the tally child. `None` when the text is anything else.
#[must_use]
pub fn parse_folder_tally_output(text: &str) -> Option<FolderTally> {
    let mut parts = text.split_whitespace();
    let files = parts.next()?.parse().ok()?;
    let folders = parts.next()?.parse().ok()?;
    let bytes = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(FolderTally {
        files,
        folders,
        bytes,
    })
}

/// Handle the private tally invocation. `None` when `args` is not that mode.
/// `Some(0)` prints `files folders bytes` for every selected path.
/// Does not start GTK.
pub fn folder_tally_from_invocation(args: &[std::ffi::OsString]) -> Option<i32> {
    if args.first().and_then(|arg| arg.to_str()) != Some(FOLDER_TALLY_ARG) {
        return None;
    }
    let Some(repo) = args.get(1) else {
        return Some(1);
    };
    let mut rels: Vec<PathBuf> = args.iter().skip(2).map(PathBuf::from).collect();
    if rels.is_empty() {
        rels.push(PathBuf::new());
    }
    match tally_selection(Path::new(repo), &rels) {
        Ok(tally) => {
            println!("{} {} {}", tally.files, tally.folders, tally.bytes);
            let _ = std::io::stdout().flush();
            Some(0)
        }
        Err(_) => Some(1),
    }
}

/// SI size for a regular file (`1 kB` = 1000 bytes).
#[must_use]
pub fn format_byte_size(n: u64) -> String {
    const K: f64 = 1000.0;
    if n < 1000 {
        if n == 1 {
            "1 byte".to_string()
        } else {
            format!("{n} bytes")
        }
    } else if (n as f64) < K * K {
        format!("{:.1} kB", n as f64 / K)
    } else if (n as f64) < K * K * K {
        format!("{:.1} MB", n as f64 / (K * K))
    } else {
        format!("{:.1} GB", n as f64 / (K * K * K))
    }
}

/// Combined read-only metadata for one or more jailed paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CombinedProperties {
    pub count: usize,
    pub name: String,
    pub files: usize,
    pub folders: usize,
    pub links: usize,
    pub size: u64,
    pub location: String,
    pub modified_min: i64,
    pub modified_max: i64,
    pub accessed_min: i64,
    pub accessed_max: i64,
    pub mode: Option<u32>,
    pub uid: Option<u32>,
    pub gid: Option<u32>,
}

#[must_use]
pub fn combine_path_properties(items: &[PathProperties]) -> Option<CombinedProperties> {
    let first = items.first()?;
    let count = items.len();
    let name = if count == 1 {
        first.name.clone()
    } else {
        format!("{count} items")
    };
    let mut files = 0usize;
    let mut folders = 0usize;
    let mut links = 0usize;
    let mut size = 0u64;
    let mut modified_min = first.modified;
    let mut modified_max = first.modified;
    let mut accessed_min = first.accessed;
    let mut accessed_max = first.accessed;
    let mut mode = Some(first.mode);
    let mut uid = Some(first.uid);
    let mut gid = Some(first.gid);
    let mut location = first.location.clone();
    for item in items {
        match item.kind {
            PathKind::File => {
                files += 1;
                size += item.size;
            }
            PathKind::Folder => folders += 1,
            PathKind::Symlink => {
                links += 1;
                size += item.size;
            }
        }
        modified_min = modified_min.min(item.modified);
        modified_max = modified_max.max(item.modified);
        accessed_min = accessed_min.min(item.accessed);
        accessed_max = accessed_max.max(item.accessed);
        if mode != Some(item.mode) {
            mode = None;
        }
        if uid != Some(item.uid) {
            uid = None;
        }
        if gid != Some(item.gid) {
            gid = None;
        }
        if item.location != location {
            location = "Multiple locations".to_string();
        }
    }
    Some(CombinedProperties {
        count,
        name,
        files,
        folders,
        links,
        size,
        location,
        modified_min,
        modified_max,
        accessed_min,
        accessed_max,
        mode,
        uid,
        gid,
    })
}

#[must_use]
pub fn combined_kind_label(sheet: &CombinedProperties) -> String {
    if sheet.count == 1 {
        return match (sheet.files, sheet.folders, sheet.links) {
            (1, 0, 0) => "File".to_string(),
            (0, 1, 0) => "Folder".to_string(),
            (0, 0, 1) => "Link".to_string(),
            _ => "Item".to_string(),
        };
    }
    let mut parts = Vec::new();
    if sheet.files > 0 {
        parts.push(if sheet.files == 1 {
            "1 file".to_string()
        } else {
            format!("{} files", sheet.files)
        });
    }
    if sheet.folders > 0 {
        parts.push(if sheet.folders == 1 {
            "1 folder".to_string()
        } else {
            format!("{} folders", sheet.folders)
        });
    }
    if sheet.links > 0 {
        parts.push(if sheet.links == 1 {
            "1 link".to_string()
        } else {
            format!("{} links", sheet.links)
        });
    }
    parts.join(", ")
}

#[must_use]
pub fn combined_size_label(sheet: &CombinedProperties) -> String {
    if sheet.files + sheet.links == 0 {
        if sheet.folders == 1 {
            "1 folder".to_string()
        } else {
            format!("{} folders", sheet.folders)
        }
    } else {
        format_byte_size(sheet.size)
    }
}

#[cfg(test)]
#[must_use]
pub fn combined_or_mixed(value: Option<String>) -> String {
    value.unwrap_or_else(|| "Mixed".to_string())
}

/// Folder item count, or byte size for a file or link.
#[must_use]
pub fn format_properties_size(kind: PathKind, size: u64, child_count: Option<usize>) -> String {
    match kind {
        PathKind::Folder => {
            let n = child_count.unwrap_or(0);
            if n == 1 {
                "1 item".to_string()
            } else {
                format!("{n} items")
            }
        }
        PathKind::File | PathKind::Symlink => format_byte_size(size),
    }
}

/// `rw-r--r-- (644)` from the permission bits.
#[cfg(test)]
#[must_use]
pub fn format_unix_mode(mode: u32) -> String {
    let perm = mode & 0o777;
    let bit = |mask: u32, ch: char| if perm & mask != 0 { ch } else { '-' };
    format!(
        "{}{}{}{}{}{}{}{}{} ({perm:o})",
        bit(0o400, 'r'),
        bit(0o200, 'w'),
        bit(0o100, 'x'),
        bit(0o040, 'r'),
        bit(0o020, 'w'),
        bit(0o010, 'x'),
        bit(0o004, 'r'),
        bit(0o002, 'w'),
        bit(0o001, 'x'),
    )
}

/// Login name for `uid`, or the numeric id when `/etc/passwd` has no row.
#[cfg(test)]
#[must_use]
pub fn unix_user_name(uid: u32) -> String {
    // SAFETY: getpwuid returns a pointer into a libc buffer; the name is
    // copied into an owned String before any later libc call.
    unsafe {
        let ptr = libc::getpwuid(uid);
        if ptr.is_null() {
            return uid.to_string();
        }
        CStr::from_ptr((*ptr).pw_name)
            .to_string_lossy()
            .into_owned()
    }
}

/// Group name for `gid`, or the numeric id when `/etc/group` has no row.
#[cfg(test)]
#[must_use]
pub fn unix_group_name(gid: u32) -> String {
    // SAFETY: getgrgid returns a pointer into a libc buffer; the name is
    // copied into an owned String before any later libc call.
    unsafe {
        let ptr = libc::getgrgid(gid);
        if ptr.is_null() {
            return gid.to_string();
        }
        CStr::from_ptr((*ptr).gr_name)
            .to_string_lossy()
            .into_owned()
    }
}

static SAVE_TICK: AtomicU64 = AtomicU64::new(1);

/// `.{filename}.git-mgr-tmp-{pid}-{tick}` beside `dest`.
fn save_temp_path(dest: &Path) -> Result<PathBuf, WorkdirError> {
    let name = dest
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(WorkdirError::NotFound)?;
    let parent = dest.parent().ok_or(WorkdirError::NotFound)?;
    let tick = SAVE_TICK.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(".{name}.git-mgr-tmp-{}-{tick}", std::process::id());
    Ok(parent.join(tmp_name))
}

/// Overwrite an existing jailed worktree file. Bytes as data; no git2, no hooks.
///
/// The new bytes go to a temp file in the same directory, then that file
/// replaces the destination. A crash before the rename leaves the old bytes.
pub fn write_file(workdir: &Path, rel: &Path, contents: &str) -> Result<(), WorkdirError> {
    let operation = crate::git::WorktreeOperationGuard::acquire(workdir, "editor save")
        .map_err(|error| io_err(io::Error::other(error.message())))?;
    let abs = jail_abs(workdir, rel)?;
    let meta = fs::symlink_metadata(&abs).map_err(|_| WorkdirError::NotFound)?;
    if meta.is_dir() || meta.file_type().is_symlink() {
        return Err(WorkdirError::NotFound);
    }
    if meta.permissions().readonly() {
        return Err(io_err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "file is read-only",
        )));
    }
    let parent = abs.parent().ok_or(WorkdirError::NotFound)?;
    let tmp = save_temp_path(&abs)?;
    (|| -> Result<(), WorkdirError> {
        let mut file = fs::File::create(&tmp).map_err(io_err)?;
        file.set_permissions(meta.permissions()).map_err(io_err)?;
        file.write_all(contents.as_bytes()).map_err(io_err)?;
        file.sync_all().map_err(io_err)?;
        Ok(())
    })()?;
    fs::rename(&tmp, &abs).map_err(io_err)?;
    if let Ok(dir) = fs::File::open(parent) {
        let _ = dir.sync_all();
    }
    if let Some(operation) = operation {
        operation
            .verify("editor save may have changed the worktree")
            .map_err(|error| io_err(io::Error::other(error.message())))?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "workdir_tests.rs"]
mod tests;
