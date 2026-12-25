//! Worktree file tree: list, jail, create, delete, copy. No git hooks.
//!
//! Paths are relative to the open worktree. `.git` is never listed or a dest.
//! `.git-mgr` lists `README.md` and the `data/`, `keep/`, and `resource/`
//! trees ([`super::mgr::allow_files_rel`]).
//! Listing is local filesystem only.

use std::collections::{HashMap, HashSet};
#[cfg(test)]
use std::ffi::CStr;
use std::fmt;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};
#[cfg(test)]
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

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
    Compress,
    Extract,
    Copy,
    Paste,
    Rename,
    Delete,
    Versions,
    PinWorklist,
    Properties,
    Expand,
    Collapse,
    Open,
    OpenFiles,
    OpenTerminal,
    Activate,
    Tracking,
}

fn tree_menu_base(target: TreeMenuTarget) -> &'static [TreeMenuItem] {
    match target {
        TreeMenuTarget::File => &[
            TreeMenuItem::NewFile,
            TreeMenuItem::NewFolder,
            TreeMenuItem::Compress,
            TreeMenuItem::Copy,
            TreeMenuItem::Paste,
            TreeMenuItem::Rename,
            TreeMenuItem::Delete,
            TreeMenuItem::PinWorklist,
            TreeMenuItem::Open,
            TreeMenuItem::Versions,
            TreeMenuItem::Properties,
        ],
        TreeMenuTarget::Folder => &[
            TreeMenuItem::NewFile,
            TreeMenuItem::NewFolder,
            TreeMenuItem::Compress,
            TreeMenuItem::Copy,
            TreeMenuItem::Paste,
            TreeMenuItem::Rename,
            TreeMenuItem::Delete,
            TreeMenuItem::OpenFiles,
            TreeMenuItem::OpenTerminal,
            TreeMenuItem::Properties,
        ],
        TreeMenuTarget::Empty => &[
            TreeMenuItem::NewFile,
            TreeMenuItem::NewFolder,
            TreeMenuItem::Paste,
            TreeMenuItem::OpenFiles,
            TreeMenuItem::OpenTerminal,
        ],
        TreeMenuTarget::Many => &[
            TreeMenuItem::Copy,
            TreeMenuItem::Paste,
            TreeMenuItem::Delete,
            TreeMenuItem::Properties,
        ],
    }
}

/// Expand and Collapse sit above the open section. Open in Files and Open in
/// Terminal share that section, immediately above Properties. A file shows
/// Open and then Versions in that section. Only a folder with children shows
/// Expand and Collapse.
#[must_use]
pub fn tree_menu_items(target: TreeMenuTarget, folder_has_children: bool) -> Vec<TreeMenuItem> {
    let mut items = tree_menu_base(target).to_vec();
    if target == TreeMenuTarget::Folder && folder_has_children {
        let at = items
            .iter()
            .position(|item| matches!(item, TreeMenuItem::OpenFiles | TreeMenuItem::OpenTerminal))
            .or_else(|| {
                items
                    .iter()
                    .position(|item| *item == TreeMenuItem::Properties)
            })
            .unwrap_or(items.len());
        items.insert(at, TreeMenuItem::Collapse);
        items.insert(at, TreeMenuItem::Expand);
    }
    items
}

/// A `.zip` file uses Extract in the Compress slot. Other targets are unchanged.
#[must_use]
pub fn tree_menu_items_for(
    target: TreeMenuTarget,
    folder_has_children: bool,
    zip_file: bool,
    activate: bool,
) -> Vec<TreeMenuItem> {
    let mut items = tree_menu_items(target, folder_has_children);
    if zip_file {
        for item in &mut items {
            if *item == TreeMenuItem::Compress {
                *item = TreeMenuItem::Extract;
            }
        }
    }
    if activate {
        if let Some(at) = items
            .iter()
            .position(|item| *item == TreeMenuItem::OpenTerminal)
        {
            items.insert(at + 1, TreeMenuItem::Activate);
        }
    }
    items
}

/// `.git-mgr` itself does not accept New file, New folder, or Paste.
#[must_use]
pub fn mgr_root_menu_disabled(item: TreeMenuItem) -> bool {
    matches!(
        item,
        TreeMenuItem::NewFile | TreeMenuItem::NewFolder | TreeMenuItem::Paste
    )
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
    Compress,
    Extract,
    Copy,
    Paste,
    Rename,
    Delete,
    Versions,
    PinWorklist,
    Properties,
    Expand,
    Collapse,
    Open,
    OpenFiles,
    OpenTerminal,
    Activate,
    Tracking,
}

#[must_use]
pub fn tree_menu_action(item: TreeMenuItem) -> TreeMenuAction {
    match item {
        TreeMenuItem::NewFile => TreeMenuAction::CreateFile,
        TreeMenuItem::NewFolder => TreeMenuAction::CreateDir,
        TreeMenuItem::Compress => TreeMenuAction::Compress,
        TreeMenuItem::Extract => TreeMenuAction::Extract,
        TreeMenuItem::Copy => TreeMenuAction::Copy,
        TreeMenuItem::Paste => TreeMenuAction::Paste,
        TreeMenuItem::Rename => TreeMenuAction::Rename,
        TreeMenuItem::Delete => TreeMenuAction::Delete,
        TreeMenuItem::Versions => TreeMenuAction::Versions,
        TreeMenuItem::PinWorklist => TreeMenuAction::PinWorklist,
        TreeMenuItem::Properties => TreeMenuAction::Properties,
        TreeMenuItem::Expand => TreeMenuAction::Expand,
        TreeMenuItem::Collapse => TreeMenuAction::Collapse,
        TreeMenuItem::Open => TreeMenuAction::Open,
        TreeMenuItem::OpenFiles => TreeMenuAction::OpenFiles,
        TreeMenuItem::OpenTerminal => TreeMenuAction::OpenTerminal,
        TreeMenuItem::Activate => TreeMenuAction::Activate,
        TreeMenuItem::Tracking => TreeMenuAction::Tracking,
    }
}

/// GAction id on the files-page group (popover parent must see this prefix).
#[must_use]
pub fn tree_menu_action_name(item: TreeMenuItem) -> &'static str {
    match item {
        TreeMenuItem::NewFile => "tree.new-file",
        TreeMenuItem::NewFolder => "tree.new-folder",
        TreeMenuItem::Compress => "tree.compress",
        TreeMenuItem::Extract => "tree.extract",
        TreeMenuItem::Copy => "tree.copy",
        TreeMenuItem::Paste => "tree.paste",
        TreeMenuItem::Rename => "tree.rename",
        TreeMenuItem::Delete => "tree.delete",
        TreeMenuItem::Versions => "tree.versions",
        TreeMenuItem::PinWorklist => "tree.pin-worklist",
        TreeMenuItem::Properties => "tree.properties",
        TreeMenuItem::Expand => "tree.expand",
        TreeMenuItem::Collapse => "tree.collapse",
        TreeMenuItem::Open => "tree.open",
        TreeMenuItem::OpenFiles => "tree.open-files",
        TreeMenuItem::OpenTerminal => "tree.open-terminal",
        TreeMenuItem::Activate => "tree.activate",
        TreeMenuItem::Tracking => "tree.tracking",
    }
}

/// Directory for one new Tools terminal. Empty `rel` is the worktree root.
///
/// The path is canonical. A symlink is accepted only when its target is a
/// directory that stays inside the worktree. A file, a dangling link, and a
/// link that leaves the worktree are refused.
pub fn terminal_open_dir(workdir: &Path, rel: &Path) -> Result<PathBuf, WorkdirError> {
    rel_is_safe(rel)?;
    let root = canon_dir(workdir)?;
    let joined = if rel.as_os_str().is_empty() {
        root.clone()
    } else {
        root.join(rel)
    };
    let meta = fs::symlink_metadata(&joined).map_err(|_| WorkdirError::NotFound)?;
    let canon = if meta.file_type().is_symlink() {
        fs::canonicalize(&joined).map_err(|_| WorkdirError::Outside)?
    } else if meta.is_dir() {
        canon_dir(&joined)?
    } else {
        return Err(WorkdirError::NotFound);
    };
    ensure_under(&root, &canon)?;
    if !canon.is_dir() {
        return Err(WorkdirError::NotFound);
    }
    Ok(canon)
}

/// Icon for a directory that contains `pyvenv.cfg`.
pub const VENV_ICON: &str = "utilities-terminal-symbolic";

/// Menu row under Open in Terminal. The mark shows it belongs to that command.
pub const ACTIVATE_MENU_LABEL: &str = "└─ /activate";

/// Remembered look at one directory. `activate` is true only when `bin/activate` was a file.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct VenvMark {
    pub environment: bool,
    pub activate: bool,
}

struct VenvMemory {
    mtime: SystemTime,
    mark: VenvMark,
}

/// Session memory of environment folders. Dropped when the repository closes.
#[derive(Default)]
pub struct VenvCache {
    rows: HashMap<PathBuf, VenvMemory>,
}

#[cfg(test)]
static VENV_LOOKS: AtomicU64 = AtomicU64::new(0);

impl VenvCache {
    pub fn clear(&mut self) {
        self.rows.clear();
    }

    #[must_use]
    pub fn activates(&self, rel: &Path) -> bool {
        self.rows.get(rel).is_some_and(|row| row.mark.activate)
    }

    #[must_use]
    pub fn environment(&self, rel: &Path) -> bool {
        self.rows.get(rel).is_some_and(|row| row.mark.environment)
    }

    /// One look while `mtime` is new. A matching mtime returns the memory and does not stat.
    pub fn mark(&mut self, root: &Path, rel: &Path, mtime: SystemTime) -> VenvMark {
        if let Some(hit) = self.rows.get(rel) {
            if hit.mtime == mtime {
                return hit.mark;
            }
        }
        let mark = venv_look(root, rel);
        self.rows
            .insert(rel.to_path_buf(), VenvMemory { mtime, mark });
        mark
    }
}

fn venv_look(root: &Path, rel: &Path) -> VenvMark {
    #[cfg(test)]
    VENV_LOOKS.fetch_add(1, Ordering::SeqCst);
    let Ok(abs) = jail_abs(root, rel) else {
        return VenvMark::default();
    };
    let environment = abs.join("pyvenv.cfg").is_file();
    let activate = environment && abs.join("bin/activate").is_file();
    VenvMark {
        environment,
        activate,
    }
}

#[cfg(test)]
pub(crate) fn reset_venv_looks() {
    VENV_LOOKS.store(0, Ordering::SeqCst);
}

#[cfg(test)]
pub(crate) fn venv_looks() -> u64 {
    VENV_LOOKS.load(Ordering::SeqCst)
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
    /// Directory mtime from the listing stat. `None` for a file.
    pub mtime: Option<SystemTime>,
}

/// Visible row after expanding folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleRow {
    pub node: TreeNode,
    pub depth: usize,
    pub expanded: bool,
}

/// Vertical piece of one expanded folder's guide at this row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeGuideVert {
    /// Lower half of the folder row. The line leaves the arrow.
    Start,
    /// Full row. A later visible row is still inside this folder.
    Through,
    /// Upper half. This row is the last visible descendant.
    End,
}

/// One folder's vertical guide where it crosses a row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TreeGuideSpan {
    pub depth: usize,
    pub vert: TreeGuideVert,
}

/// Guide geometry for one visible row. `horiz_parent` is the expanded
/// folder whose arrow this direct child connects to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TreeGuide {
    pub verts: Vec<TreeGuideSpan>,
    pub horiz_parent: Option<usize>,
}

struct OpenGuide {
    depth: usize,
    row: usize,
    last_child: Option<usize>,
}

fn close_guide_frame(frame: OpenGuide, guides: &mut [TreeGuide]) {
    let Some(last) = frame.last_child else {
        return;
    };
    if let Some(span) = guides[last]
        .verts
        .iter_mut()
        .find(|span| span.depth == frame.depth)
    {
        span.vert = TreeGuideVert::End;
    }
    guides[frame.row].verts.push(TreeGuideSpan {
        depth: frame.depth,
        vert: TreeGuideVert::Start,
    });
}

/// Guide lines for the rows on screen. A collapsed folder adds none.
/// A line runs from an expanded folder through its visible descendants
/// and stops on the last of those rows. A direct child also gets the
/// horizontal stroke back to that folder.
#[must_use]
pub fn tree_guide_lines(rows: &[VisibleRow]) -> Vec<TreeGuide> {
    let mut guides = vec![
        TreeGuide {
            verts: Vec::new(),
            horiz_parent: None,
        };
        rows.len()
    ];
    let mut open: Vec<OpenGuide> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        while open.last().is_some_and(|frame| frame.depth >= row.depth) {
            close_guide_frame(open.pop().expect("guide frame"), &mut guides);
        }
        for frame in &mut open {
            frame.last_child = Some(index);
            guides[index].verts.push(TreeGuideSpan {
                depth: frame.depth,
                vert: TreeGuideVert::Through,
            });
        }
        if row.depth > 0 && open.iter().any(|frame| frame.depth + 1 == row.depth) {
            guides[index].horiz_parent = Some(row.depth - 1);
        }
        if row.node.is_dir && row.expanded {
            open.push(OpenGuide {
                depth: row.depth,
                row: index,
                last_child: None,
            });
        }
    }
    while let Some(frame) = open.pop() {
        close_guide_frame(frame, &mut guides);
    }
    guides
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
/// [`super::mgr::allow_files_rel`] allows (`README.md`, `data/`, `keep/`,
/// `resource/`, and their children).
fn skip_listed(parent_rel: &Path, name: &str) -> bool {
    if name == ".git" || super::compress::is_partial_name(name) {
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
    let rank = |node: &TreeNode| {
        if node.name == super::mgr::GIT_MGR_DIR {
            0
        } else if node.is_dir {
            1
        } else {
            2
        }
    };
    nodes.sort_by(|a, b| {
        rank(a)
            .cmp(&rank(b))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

#[cfg(test)]
static LIST_CHILDREN_CALLS: AtomicUsize = AtomicUsize::new(0);

/// How many times [`list_children`] has been entered since the last reset.
#[cfg(test)]
#[must_use]
pub(crate) fn list_children_calls() -> usize {
    LIST_CHILDREN_CALLS.load(Ordering::SeqCst)
}

/// Zero the [`list_children`] entry counter.
#[cfg(test)]
pub(crate) fn reset_list_children_calls() {
    LIST_CHILDREN_CALLS.store(0, Ordering::SeqCst);
}

/// Immediate children of `rel`. Omits `.git`. At the worktree root, includes
/// `.git-mgr`. Listing `.git-mgr` emits `README.md`, `data`, `keep`, and
/// `resource` when those names exist. Does not follow escaping dir symlinks.
pub fn list_children(workdir: &Path, rel: &Path) -> Result<Vec<TreeNode>, WorkdirError> {
    #[cfg(test)]
    LIST_CHILDREN_CALLS.fetch_add(1, Ordering::SeqCst);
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
            mtime: is_dir.then(|| meta.modified().unwrap_or(SystemTime::UNIX_EPOCH)),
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

pub(crate) fn rows_for_hits(hits: &[&Path], expanded: &HashSet<PathBuf>) -> Vec<VisibleRow> {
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
            mtime: None,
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
            mtime: None,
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
    /// Unix seconds of the birth time. Absent when the filesystem has none.
    pub created: Option<i64>,
    /// Pixel width for a jpeg, png, bmp, or svg file. Absent for every other path.
    pub width: Option<u32>,
    /// Pixel height for a jpeg, png, bmp, or svg file. Absent for every other path.
    pub height: Option<u32>,
    /// Lines, characters, and longest line describe this path.
    pub text_counts: bool,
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
    let (width, height) = if kind == PathKind::File {
        still_image_pixels(&abs, rel)
            .map(|(width, height)| (Some(width), Some(height)))
            .unwrap_or((None, None))
    } else {
        (None, None)
    };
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
        created: birth_unix_seconds(&meta),
        width,
        height,
        text_counts: path_has_text_counts(rel, &abs, kind),
    })
}

/// A folder and a text file keep the line rows. A still image, PDF, and other
/// non-text file do not.
fn path_has_text_counts(rel: &Path, abs: &Path, kind: PathKind) -> bool {
    if kind == PathKind::Folder {
        return true;
    }
    if kind != PathKind::File {
        return false;
    }
    if crate::preview::media::preview_kind(rel, None).is_some() || extension_is_non_text(rel) {
        return false;
    }
    text_prefix(abs)
}

fn extension_is_non_text(rel: &Path) -> bool {
    let Some(ext) = rel.extension().and_then(|ext| ext.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "gif"
            | "webp"
            | "ico"
            | "tif"
            | "tiff"
            | "heic"
            | "avif"
            | "mp3"
            | "wav"
            | "ogg"
            | "flac"
            | "m4a"
            | "aac"
            | "opus"
            | "mp4"
            | "mkv"
            | "webm"
            | "mov"
            | "avi"
            | "zip"
            | "gz"
            | "tgz"
            | "bz2"
            | "xz"
            | "7z"
            | "tar"
            | "rar"
            | "woff"
            | "woff2"
            | "ttf"
            | "otf"
            | "wasm"
            | "so"
            | "bin"
            | "exe"
            | "iso"
    )
}

/// Empty and UTF-8 without a NUL count as text. Anything else does not.
fn text_prefix(abs: &Path) -> bool {
    let mut file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(abs)
    {
        Ok(file) => file,
        Err(_) => return false,
    };
    let mut buf = [0u8; 8192];
    let n = match file.read(&mut buf) {
        Ok(n) => n,
        Err(_) => return false,
    };
    if n == 0 {
        return true;
    }
    let sample = &buf[..n];
    !sample.contains(&0) && std::str::from_utf8(sample).is_ok()
}

/// Birth time in Unix seconds. `None` when this filesystem has no birth time.
fn birth_unix_seconds(meta: &fs::Metadata) -> Option<i64> {
    let created = meta.created().ok()?;
    let elapsed = created.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(elapsed.as_secs()).ok()
}

/// Pixel size of a jailed regular file. A symlink is not opened. Audio, video,
/// and any other kind stay without a size. SVG external refs are not loaded.
fn still_image_pixels(abs: &Path, rel: &Path) -> Option<(u32, u32)> {
    match crate::preview::media::preview_kind(rel, None)? {
        crate::preview::media::PreviewKind::Raster | crate::preview::media::PreviewKind::Svg => {}
        crate::preview::media::PreviewKind::Pdf => return None,
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(abs)
        .ok()?;
    let len = file.metadata().ok()?.len();
    if len == 0 || len > crate::preview::media::IMAGE_BYTES_MAX {
        return None;
    }
    crate::preview::decode::still_pixel_size(rel, file)
}

/// `1 pixel` or `N pixels` for a Properties row.
#[must_use]
pub fn format_pixel_extent(pixels: u32) -> String {
    if pixels == 1 {
        "1 pixel".to_string()
    } else {
        format!("{pixels} pixels")
    }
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
/// `files folders bytes`, then `lines characters longest`, and exits before GTK starts.
pub const FOLDER_TALLY_ARG: &str = "--gm-folder-tally";

/// Private process flag for the whole repository. The child prints
/// `repository tracked total`, then `lines characters longest`.
pub const REPO_TALLY_ARG: &str = "--gm-repo-tally";

/// Private process flag. The child prints `count`, a tab, and a path for each
/// text file that contains every term. It does not start GTK.
pub const REPO_DEEP_ARG: &str = "--gm-repo-deep";

/// Whole-repository figures. `repository` includes `.git`. `tracked` is the
/// worktree size of indexed files. `total` is the worktree, including
/// untracked and ignored files, and does not include `.git`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RepoTally {
    pub repository: u64,
    pub tracked: u64,
    pub total: u64,
    pub lines: u64,
    pub characters: u64,
    pub longest_line: u64,
    /// Listed files. Ignored files and `.git` stay out. Empty until census-find fills them.
    pub rows: Vec<RepoFileRow>,
}

/// One listed file from the repository walk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoFileRow {
    pub path: String,
    pub bytes: u64,
    pub lines: u64,
    /// Unicode scalars. A binary file is 0.
    pub characters: u64,
    pub longest_line: u64,
    pub tracked: bool,
    pub text: bool,
    /// Unix seconds from the file's own metadata. A symlink is not followed.
    pub modified: i64,
}

/// The four search columns for one file. The path is the repository-relative path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoFindCells {
    pub file: String,
    pub path: String,
    pub line: String,
    pub size: String,
    pub modified: String,
}

/// Line-length number on a fresh search. Zero adds no bound.
pub const REPO_FIND_LONGEST_DEFAULT: u64 = 0;

/// Line-count number on a fresh search. Zero adds no bound.
pub const REPO_FIND_LINES_DEFAULT: u64 = 0;

/// Which stored line number filters. The other number waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepoLineKind {
    /// Longest line, excluding the line break.
    #[default]
    Length,
    /// Line count. An empty file counts as 0.
    Lines,
}

/// Which stored size number filters. The other number waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepoSizeKind {
    /// File size in bytes.
    #[default]
    Bytes,
    /// Character count. A binary file counts as 0.
    Characters,
}

/// What the longest-line mark explains.
pub const REPO_FIND_LONGEST_HINT: &str =
    "Characters on the longest line, excluding the line break.";

/// What the line-count mark explains.
pub const REPO_FIND_LINES_HINT: &str = "Number of lines. An empty file counts as 0.";

/// What the file-size mark explains.
pub const REPO_FIND_SIZE_HINT: &str = "Minimum size in bytes. Zero hides nothing.";

/// What the character-minimum mark explains.
pub const REPO_FIND_CHARACTER_HINT: &str = "Minimum character count. Zero hides nothing.";

/// Characters header while Deep search has results.
pub const REPO_FIND_CHARACTERS_HINT: &str = "Match count while Deep search is set.";

/// What From and To explain.
pub const REPO_FIND_DAY_HINT: &str = "A year, a month, or a day. Use - or /.";

/// Caption above the content field.
pub const REPO_FIND_DEEP_LABEL: &str = "Deep search";

/// Empty sample in the content field.
pub const REPO_FIND_DEEP_SAMPLE: &str = "Characters or strings";

/// How the repository file list is ordered. The default is newest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepoFindSort {
    /// Longest line, highest first.
    Longest,
    Lines,
    Size,
    /// Character count, highest first.
    Characters,
    Name,
    /// Newest modified time first.
    #[default]
    Modified,
    /// Deep-search occurrences, highest first.
    Matches,
}

/// In-memory filter for [`RepoTally::rows`]. Changing it does not walk again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoFindQuery {
    pub name: String,
    pub line_kind: RepoLineKind,
    pub longest_over: u64,
    pub lines_over: u64,
    pub size_kind: RepoSizeKind,
    /// Files smaller than this stay out when file size is selected. Zero hides nothing.
    pub min_bytes: u64,
    /// Files with fewer characters stay out when characters is selected. Zero hides nothing.
    pub min_characters: u64,
    pub sort: RepoFindSort,
    /// Inclusive start. `None` does not limit the early side.
    pub modified_from: Option<i64>,
    /// Inclusive end. `None` does not limit the late side.
    pub modified_to: Option<i64>,
    /// Path to occurrence sum. `None` leaves content search off.
    pub deep_hits: Option<HashMap<String, u64>>,
    /// Typed Deep search text. Empty leaves the length floors in charge.
    pub deep_text: String,
}

impl Default for RepoFindQuery {
    fn default() -> Self {
        Self {
            name: String::new(),
            line_kind: RepoLineKind::Length,
            longest_over: REPO_FIND_LONGEST_DEFAULT,
            lines_over: REPO_FIND_LINES_DEFAULT,
            size_kind: RepoSizeKind::Bytes,
            min_bytes: 0,
            min_characters: 0,
            sort: RepoFindSort::Modified,
            modified_from: None,
            modified_to: None,
            deep_hits: None,
            deep_text: String::new(),
        }
    }
}

/// File name, then the parent path. A file at the worktree root has no parent.
#[must_use]
pub fn repo_row_caption(path: &str) -> (&str, &str) {
    match path.rsplit_once('/') {
        Some((parent, file)) if !file.is_empty() => (file, parent),
        _ => (path, ""),
    }
}

/// How long a repository walk may run before the load dialog appears.
pub const REPO_LOAD_DIALOG_AFTER_MS: u64 = 1_000;

/// The dialog appears only after the wait, and only while that walk is still running.
#[must_use]
pub fn repo_load_dialog_due(elapsed_ms: u64, still_running: bool) -> bool {
    still_running && elapsed_ms >= REPO_LOAD_DIALOG_AFTER_MS
}

/// Pause after a key before the repository search applies.
pub const REPO_FIND_TYPE_LAG_MS: u64 = 750;

/// A newer key drops the search that an older key scheduled.
#[must_use]
pub fn repo_type_lag_applies(typed_gen: u64, current_gen: u64) -> bool {
    typed_gen == current_gen
}

/// Words from a deep-search line. A `"` starts a phrase and the next `"` ends it.
/// The quotes are not part of the phrase. Words outside quotes split on whitespace.
/// Case is kept for display.
#[must_use]
pub fn repo_search_terms(text: &str) -> Vec<String> {
    let mut terms = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    for ch in text.chars() {
        if ch == '"' {
            if quoted {
                if !word.is_empty() {
                    terms.push(std::mem::take(&mut word));
                }
                quoted = false;
            } else {
                if !word.is_empty() {
                    terms.push(std::mem::take(&mut word));
                }
                quoted = true;
            }
            continue;
        }
        if !quoted && ch.is_whitespace() {
            if !word.is_empty() {
                terms.push(std::mem::take(&mut word));
            }
            continue;
        }
        word.push(ch);
    }
    if !word.is_empty() {
        terms.push(word);
    }
    terms
}

/// Case-insensitive counts for every term. `None` when any term is absent.
#[must_use]
pub fn repo_term_hits(text: &str, terms: &[&str]) -> Option<u64> {
    let terms = repo_term_needles(terms);
    if terms.is_empty() {
        return None;
    }
    let fold = fold_repo_text(text);
    let mut total = 0u64;
    for term in &terms {
        let found = repo_fold_ranges(&fold, term);
        if found.is_empty() {
            return None;
        }
        total = total.saturating_add(found.len() as u64);
    }
    Some(total)
}

/// Byte ranges of each term in the original text. Folding case maps back to those bytes.
#[must_use]
pub fn repo_term_ranges(text: &str, terms: &[&str]) -> Vec<(usize, usize)> {
    let terms = repo_term_needles(terms);
    if terms.is_empty() {
        return Vec::new();
    }
    let fold = fold_repo_text(text);
    let mut ranges = Vec::new();
    for term in &terms {
        ranges.extend(repo_fold_ranges(&fold, term));
    }
    ranges
}

/// One literal pattern for every word. A regex character matches itself.
#[must_use]
pub fn repo_term_pattern(terms: &[String]) -> Option<String> {
    let mut pattern = String::new();
    for term in terms {
        if term.is_empty() {
            continue;
        }
        if !pattern.is_empty() {
            pattern.push('|');
        }
        for ch in term.chars() {
            if matches!(
                ch,
                '\\' | '.' | '^' | '$' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|'
            ) {
                pattern.push('\\');
            }
            pattern.push(ch);
        }
    }
    if pattern.is_empty() {
        None
    } else {
        Some(pattern)
    }
}

fn repo_term_needles(terms: &[&str]) -> Vec<String> {
    terms
        .iter()
        .map(|term| term.trim().to_lowercase())
        .filter(|term| !term.is_empty())
        .collect()
}

struct RepoFold {
    text: String,
    start: Vec<usize>,
    end: Vec<usize>,
}

fn fold_repo_text(text: &str) -> RepoFold {
    let mut folded = String::new();
    let mut start = Vec::new();
    let mut end = Vec::new();
    for (index, ch) in text.char_indices() {
        let ch_end = index + ch.len_utf8();
        for lower in ch.to_lowercase() {
            let mut buf = [0u8; 4];
            let encoded = lower.encode_utf8(&mut buf);
            for _ in 0..encoded.len() {
                start.push(index);
                end.push(ch_end);
            }
            folded.push_str(encoded);
        }
    }
    RepoFold {
        text: folded,
        start,
        end,
    }
}

fn repo_fold_ranges(fold: &RepoFold, needle: &str) -> Vec<(usize, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }
    let mut ranges = Vec::new();
    let mut from = 0usize;
    while from < fold.text.len() {
        let Some(found) = fold.text[from..].find(needle) else {
            break;
        };
        let at = from + found;
        let last = at + needle.len() - 1;
        if last < fold.start.len() {
            ranges.push((fold.start[at], fold.end[last]));
        }
        let next = at + needle.len();
        if next <= from {
            break;
        }
        from = next;
    }
    ranges
}

/// A year, a month, or a day as the first and last UTC second of that period.
///
/// Parts are separated by `-` or `/`. A four-digit year and a two-digit month or day
/// are complete. A shorter prefix is unfinished and returns `None`. An impossible date
/// also returns `None`; [`repo_day_has_error`] reports that case.
#[must_use]
pub fn parse_repo_day_bounds(text: &str) -> Option<(i64, i64)> {
    match classify_repo_day(text) {
        RepoDayClass::Complete(bounds) => Some(bounds),
        _ => None,
    }
}

/// True when `text` cannot become a repository-search date.
#[must_use]
pub fn repo_day_has_error(text: &str) -> bool {
    matches!(classify_repo_day(text), RepoDayClass::Invalid)
}

enum RepoDayClass {
    Empty,
    Unfinished,
    Invalid,
    Complete((i64, i64)),
}

fn classify_repo_day(text: &str) -> RepoDayClass {
    let text = text.trim();
    if text.is_empty() {
        return RepoDayClass::Empty;
    }
    let bytes = text.as_bytes();
    let mut values = [0u32; 3];
    let mut lens = [0usize; 3];
    let mut count = 0usize;
    let mut index = 0usize;
    let mut trailing = false;
    while index < bytes.len() {
        if count == 3 {
            return RepoDayClass::Invalid;
        }
        let start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        let len = index - start;
        if len == 0 || (count == 0 && len > 4) || (count > 0 && len > 2) {
            return RepoDayClass::Invalid;
        }
        let Ok(value) = text[start..index].parse::<u32>() else {
            return RepoDayClass::Invalid;
        };
        values[count] = value;
        lens[count] = len;
        count += 1;
        if index == bytes.len() {
            break;
        }
        let sep = bytes[index];
        if sep != b'-' && sep != b'/' {
            return RepoDayClass::Invalid;
        }
        index += 1;
        if index == bytes.len() {
            trailing = true;
            break;
        }
    }
    if lens[0] < 4 || trailing || (count > 1 && lens[1] < 2) || (count > 2 && lens[2] < 2) {
        return RepoDayClass::Unfinished;
    }
    let year = values[0] as i32;
    match count {
        1 => year_period(year)
            .map(RepoDayClass::Complete)
            .unwrap_or(RepoDayClass::Invalid),
        2 => {
            let month = values[1];
            if !(1..=12).contains(&month) {
                return RepoDayClass::Invalid;
            }
            month_period(year, month)
                .map(RepoDayClass::Complete)
                .unwrap_or(RepoDayClass::Invalid)
        }
        3 => {
            let month = values[1];
            let day = values[2];
            if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
                return RepoDayClass::Invalid;
            }
            let Some(start) = days_from_civil(year, month, day).checked_mul(86_400) else {
                return RepoDayClass::Invalid;
            };
            let Some(end) = start.checked_add(86_399) else {
                return RepoDayClass::Invalid;
            };
            RepoDayClass::Complete((start, end))
        }
        _ => RepoDayClass::Invalid,
    }
}

fn year_period(year: i32) -> Option<(i64, i64)> {
    let start = days_from_civil(year, 1, 1).checked_mul(86_400)?;
    let next = days_from_civil(year.checked_add(1)?, 1, 1).checked_mul(86_400)?;
    let end = next.checked_sub(1)?;
    (end >= start).then_some((start, end))
}

fn month_period(year: i32, month: u32) -> Option<(i64, i64)> {
    let start = days_from_civil(year, month, 1).checked_mul(86_400)?;
    let (next_year, next_month) = if month == 12 {
        (year.checked_add(1)?, 1)
    } else {
        (year, month + 1)
    };
    let next = days_from_civil(next_year, next_month, 1).checked_mul(86_400)?;
    let end = next.checked_sub(1)?;
    (end >= start).then_some((start, end))
}

/// UTC calendar day for a Unix time.
#[must_use]
pub fn format_unix_day(seconds: i64) -> String {
    let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
    format!("{year:04}-{month:02}-{day:02}")
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// Days since 1970-01-01. Howard Hinnant's civil-from-days conversion.
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let year = year as i64 - i64::from(month <= 2);
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = (year - era * 400) as u64;
    let month_prime = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_prime as u64 + 2) / 5 + day as u64 - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era as i64 - 719_468
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = (shifted - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = year + i64::from(month <= 2);
    (year as i32, month as u32, day as u32)
}

/// True when the sort, kinds, numbers, dates, or content text differ from the defaults.
#[must_use]
pub fn repo_find_custom(
    line_kind: RepoLineKind,
    longest: u64,
    lines: u64,
    size_kind: RepoSizeKind,
    min_bytes: u64,
    min_characters: u64,
    from: &str,
    to: &str,
    text: &str,
    sort: RepoFindSort,
) -> bool {
    sort != RepoFindSort::Modified
        || line_kind != RepoLineKind::Length
        || longest != REPO_FIND_LONGEST_DEFAULT
        || lines != REPO_FIND_LINES_DEFAULT
        || size_kind != RepoSizeKind::Bytes
        || min_bytes != 0
        || min_characters != 0
        || !from.is_empty()
        || !to.is_empty()
        || !text.is_empty()
}

/// Files over either limit whose path contains `name`. Ignored files are already absent.
#[must_use]
pub fn filter_repo_files<'a>(
    rows: &'a [RepoFileRow],
    query: &RepoFindQuery,
) -> Vec<&'a RepoFileRow> {
    let needle = query.name.trim().to_lowercase();
    let mut matched: Vec<&RepoFileRow> = rows
        .iter()
        .filter(|row| {
            let name_ok = needle.is_empty() || row.path.to_lowercase().contains(&needle);
            let dated = query.modified_from.is_none_or(|from| row.modified >= from)
                && query.modified_to.is_none_or(|to| row.modified <= to);
            let sized = match query.size_kind {
                RepoSizeKind::Bytes => query.min_bytes == 0 || row.bytes >= query.min_bytes,
                RepoSizeKind::Characters => {
                    query.min_characters == 0 || row.characters >= query.min_characters
                }
            };
            let over = if query.deep_hits.is_some() {
                query
                    .deep_hits
                    .as_ref()
                    .is_some_and(|hits| hits.get(&row.path).is_some_and(|count| *count > 0))
            } else {
                match query.line_kind {
                    RepoLineKind::Length => {
                        query.longest_over == 0 || row.longest_line > query.longest_over
                    }
                    RepoLineKind::Lines => query.lines_over == 0 || row.lines > query.lines_over,
                }
            };
            name_ok && dated && sized && over
        })
        .collect();
    matched.sort_by(|left, right| {
        let hits = |row: &RepoFileRow| {
            query
                .deep_hits
                .as_ref()
                .and_then(|hits| hits.get(&row.path))
                .copied()
                .unwrap_or(0)
        };
        match query.sort {
            RepoFindSort::Longest => right
                .longest_line
                .cmp(&left.longest_line)
                .then(right.lines.cmp(&left.lines))
                .then(right.bytes.cmp(&left.bytes))
                .then(left.path.cmp(&right.path)),
            RepoFindSort::Lines => right
                .lines
                .cmp(&left.lines)
                .then(right.longest_line.cmp(&left.longest_line))
                .then(right.bytes.cmp(&left.bytes))
                .then(left.path.cmp(&right.path)),
            RepoFindSort::Size => right
                .bytes
                .cmp(&left.bytes)
                .then(right.longest_line.cmp(&left.longest_line))
                .then(right.lines.cmp(&left.lines))
                .then(left.path.cmp(&right.path)),
            RepoFindSort::Characters => right
                .characters
                .cmp(&left.characters)
                .then(left.path.cmp(&right.path)),
            RepoFindSort::Name => left.path.cmp(&right.path),
            RepoFindSort::Modified => right
                .modified
                .cmp(&left.modified)
                .then(left.path.cmp(&right.path)),
            RepoFindSort::Matches => hits(right)
                .cmp(&hits(left))
                .then(left.path.cmp(&right.path)),
        }
    });
    matched
}

/// Files rows for the tree. `linked` uses the repository search. Otherwise the
/// path words and globs stay. Ancestor folders of a matching file stay.
#[must_use]
pub fn files_tree_rows(
    files: &[PathBuf],
    repo_rows: &[RepoFileRow],
    linked: bool,
    path_query: &str,
    repo_query: &RepoFindQuery,
    expanded: &HashSet<PathBuf>,
) -> Vec<VisibleRow> {
    if !linked {
        return filter_tree_rows(files, path_query, expanded);
    }
    let hits: Vec<PathBuf> = filter_repo_files(repo_rows, repo_query)
        .into_iter()
        .map(|row| PathBuf::from(&row.path))
        .collect();
    let refs: Vec<&Path> = hits.iter().map(PathBuf::as_path).collect();
    rows_for_hits(&refs, expanded)
}

/// Six repository figures as a Markdown table.
#[must_use]
pub fn repo_data_markdown(tally: &RepoTally) -> String {
    let [size, text] = repository_tally_bands(tally);
    let mut out = String::from("## Repository data\n\n| | |\n| --- | ---: |\n");
    for figure in size.iter().chain(text.iter()) {
        out.push_str("| ");
        out.push_str(figure.label);
        out.push_str(" | ");
        out.push_str(&markdown_table_cell(&figure.value));
        out.push_str(" |\n");
    }
    out
}

/// The current name, limits, sort, and matching rows as Markdown.
/// `root` is the repository path named once above the table.
#[must_use]
pub fn repo_search_markdown(root: &Path, tally: &RepoTally, query: &RepoFindQuery) -> String {
    let matched = filter_repo_files(&tally.rows, query);
    let name = query.name.trim();
    let name_cell = if name.is_empty() {
        "(any)".to_string()
    } else {
        format!("`{}`", markdown_inline_code(name))
    };
    let sort = repo_find_sort_phrase(query.sort);
    let root_cell = markdown_inline_code(&root.display().to_string());
    let limits = repo_find_limits(query);
    let mut out = format!(
        "\
## Repository search

`{root_cell}`

- **Name:** {name_cell}
- **Limits:** {limits}
- **Sort:** {sort}
- **Matches:** {matches}
",
        matches = matched.len(),
    );
    if query.deep_hits.is_some() {
        out.push_str("- **Characters:** ");
        out.push_str(REPO_FIND_CHARACTERS_HINT);
        out.push('\n');
    }
    out.push('\n');
    out.push_str("| ");
    out.push_str(&repo_find_column_names(query).join(" | "));
    out.push_str(" |\n| --- | ---: | ---: | --- |\n");
    for row in matched {
        let cells = repo_find_row_cells(row, query);
        out.push_str("| ");
        out.push_str(&repo_markdown_file_link(&cells.file, &cells.path));
        out.push_str(" | ");
        out.push_str(&cells.line);
        out.push_str(" | ");
        out.push_str(&cells.size);
        out.push_str(" | ");
        out.push_str(&cells.modified);
        out.push_str(" |\n");
    }
    out
}

/// Sort phrase copied with the report.
#[must_use]
pub fn repo_find_sort_phrase(sort: RepoFindSort) -> &'static str {
    match sort {
        RepoFindSort::Longest => "Line length (desc)",
        RepoFindSort::Lines => "Lines (desc)",
        RepoFindSort::Size => "File size (desc)",
        RepoFindSort::Characters => "Characters (desc)",
        RepoFindSort::Name => "Name (asc)",
        RepoFindSort::Modified => "Modified Date (desc)",
        RepoFindSort::Matches => "Matches (desc)",
    }
}

/// Limits line. Only bounds that are on are listed, joined with "and".
#[must_use]
pub fn repo_find_limits(query: &RepoFindQuery) -> String {
    let mut parts = Vec::new();
    if query.deep_hits.is_some() {
        parts.push(format!(
            "Deep search is active: `{}`",
            markdown_inline_code(&query.deep_text)
        ));
    } else {
        match query.line_kind {
            RepoLineKind::Length if query.longest_over > 0 => {
                parts.push(format!(
                    "line length > {}",
                    format_grouped_count(query.longest_over)
                ));
            }
            RepoLineKind::Lines if query.lines_over > 0 => {
                parts.push(format!(
                    "lines > {}",
                    format_grouped_count(query.lines_over)
                ));
            }
            _ => {}
        }
    }
    match query.size_kind {
        RepoSizeKind::Bytes if query.min_bytes > 0 => {
            parts.push(format!(
                "file size ≥ {}",
                format_grouped_count(query.min_bytes)
            ));
        }
        RepoSizeKind::Characters if query.min_characters > 0 => {
            parts.push(format!(
                "characters ≥ {}",
                format_grouped_count(query.min_characters)
            ));
        }
        _ => {}
    }
    if parts.is_empty() {
        "none".to_string()
    } else {
        parts.join(" and ")
    }
}

/// Headers for the visible search table.
#[must_use]
pub fn repo_find_column_names(query: &RepoFindQuery) -> [&'static str; 4] {
    let line = if query.deep_hits.is_some() {
        "Matches"
    } else {
        match query.line_kind {
            RepoLineKind::Length => "Line length",
            RepoLineKind::Lines => "Lines",
        }
    };
    let size = match query.size_kind {
        RepoSizeKind::Bytes => "Size",
        RepoSizeKind::Characters => "Characters",
    };
    ["Filename", line, size, "Modified"]
}

/// File name linking to its repository-relative path. The target is not `file://`.
fn repo_markdown_file_link(file: &str, path: &str) -> String {
    let target = markdown_link_target(path);
    format!("[{}]({target})", markdown_link_text(file))
}

/// Link text. A pipe, bracket, or backslash stays inside the table cell.
fn markdown_link_text(text: &str) -> String {
    let flat = text.replace(['\n', '\r'], " ");
    let mut out = String::new();
    for ch in flat.chars() {
        match ch {
            '\\' | '[' | ']' | '|' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// Link target. A space or parenthesis uses angle brackets so the path stays one target.
fn markdown_link_target(text: &str) -> String {
    let flat = text.replace(['\n', '\r'], " ");
    let bracketed = flat.contains([' ', '(', ')', '<', '>']);
    let mut out = String::new();
    for ch in flat.chars() {
        match ch {
            '|' => {
                out.push('\\');
                out.push(ch);
            }
            '>' if bracketed => out.push_str("%3E"),
            _ => out.push(ch),
        }
    }
    if bracketed {
        format!("<{out}>")
    } else {
        out
    }
}

/// One code span. A backtick in the text would close the span.
fn markdown_inline_code(text: &str) -> String {
    text.replace(['\n', '\r'], " ").replace('`', "'")
}

/// A table cell. A pipe in a path must not start a new column.
fn markdown_table_cell(text: &str) -> String {
    text.replace(['\n', '\r'], " ").replace('|', "\\|")
}

/// `shown of listed files`. Zero stays visible.
#[must_use]
pub fn repo_find_count_label(shown: u64, listed: u64) -> String {
    let word = if listed == 1 { "file" } else { "files" };
    format!(
        "{} of {} {word}",
        format_grouped_count(shown),
        format_grouped_count(listed)
    )
}

/// Column text for one search row. The path is the full repository-relative path.
/// Deep search replaces the line figure with that file’s match count.
#[must_use]
pub fn repo_find_row_cells(row: &RepoFileRow, query: &RepoFindQuery) -> RepoFindCells {
    let (file, _) = repo_row_caption(&row.path);
    let line = if let Some(hits) = query.deep_hits.as_ref() {
        format_grouped_count(hits.get(&row.path).copied().unwrap_or(0))
    } else {
        match query.line_kind {
            RepoLineKind::Length => format_grouped_count(row.longest_line),
            RepoLineKind::Lines => format_grouped_count(row.lines),
        }
    };
    let size = match query.size_kind {
        RepoSizeKind::Bytes => format_byte_size(row.bytes),
        RepoSizeKind::Characters => format_grouped_count(row.characters),
    };
    RepoFindCells {
        file: file.to_string(),
        path: row.path.clone(),
        line,
        size,
        modified: format_unix_day(row.modified),
    }
}

/// Count the opened repository. Text totals use the worktree walk and skip
/// `.git`, ignored files, and binary files.
pub fn tally_repository(workdir: &Path) -> Result<RepoTally, WorkdirError> {
    let (tracked, tracked_paths) = tracked_index(workdir);
    let ignore = load_tally_ignore(workdir);
    let root = canon_dir(workdir)?;
    let abs = jail_abs(workdir, Path::new(""))?;
    let meta = fs::symlink_metadata(&abs).map_err(io_err)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(WorkdirError::NotFound);
    }
    let mut work = FolderTally::default();
    let mut rows = Vec::new();
    tally_walk(
        &root,
        &abs,
        Path::new(""),
        ignore.as_ref(),
        &mut work,
        true,
        &mut rows,
        &tracked_paths,
    )?;
    rows.sort_by(|left, right| left.path.cmp(&right.path));
    let git_bytes = git_tree_bytes(workdir);
    Ok(RepoTally {
        repository: work.bytes.saturating_add(git_bytes),
        tracked,
        total: work.bytes,
        lines: work.lines,
        characters: work.characters,
        longest_line: work.longest_line,
        rows,
    })
}

/// Text files that contain every term. The count is the sum of occurrences.
/// Ignored files, binary files, and `.git` stay out. Symlinks are not followed.
pub fn deep_search_repository(
    workdir: &Path,
    terms: &[String],
) -> Result<Vec<(String, u64)>, WorkdirError> {
    let terms_ref: Vec<&str> = terms
        .iter()
        .map(String::as_str)
        .filter(|term| !term.is_empty())
        .collect();
    if terms_ref.is_empty() {
        return Ok(Vec::new());
    }
    let ignore = load_tally_ignore(workdir);
    let root = canon_dir(workdir)?;
    let abs = jail_abs(workdir, Path::new(""))?;
    let mut hits = Vec::new();
    deep_walk(
        &root,
        &abs,
        Path::new(""),
        ignore.as_ref(),
        &terms_ref,
        &mut hits,
    )?;
    hits.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(&right.0)));
    Ok(hits)
}

fn deep_walk(
    root: &Path,
    dir_abs: &Path,
    dir_rel: &Path,
    ignore: Option<&super::ignore::IgnoreSet>,
    terms: &[&str],
    hits: &mut Vec<(String, u64)>,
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
            continue;
        }
        if kind.is_dir() {
            deep_walk(root, &child_abs, &child_rel, ignore, terms, hits)?;
            continue;
        }
        if text_ignored(ignore, &child_rel) {
            continue;
        }
        let Some(path) = child_rel.to_str() else {
            continue;
        };
        let Some(text) = read_text_for_search(&child_abs) else {
            continue;
        };
        if let Some(count) = repo_term_hits(&text, terms) {
            hits.push((path.to_string(), count));
        }
    }
    Ok(())
}

fn read_text_for_search(abs: &Path) -> Option<String> {
    let file = fs::File::open(abs).ok()?;
    let mut reader = io::BufReader::new(file);
    let mut carry = Vec::new();
    let mut buf = [0u8; 8192];
    let mut text = String::new();
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => return None,
        };
        match stream_cut(&mut carry, &buf[..n]) {
            Ok(Some(piece)) => text.push_str(&piece),
            Ok(None) => {}
            Err(_) => return None,
        }
    }
    match stream_flush(&mut carry) {
        Ok(Some(piece)) => text.push_str(&piece),
        Ok(None) => {}
        Err(_) => return None,
    }
    Some(text)
}

/// `count`, a tab, and the repository-relative path.
#[must_use]
pub fn parse_repo_deep_output(text: &str) -> Option<HashMap<String, u64>> {
    let mut hits = HashMap::new();
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        let (count, path) = line.split_once('\t')?;
        let count = count.parse().ok()?;
        if !repo_row_path_ok(path) {
            return None;
        }
        hits.insert(path.to_string(), count);
    }
    Some(hits)
}

fn repo_deep_child_text(hits: &[(String, u64)]) -> String {
    let mut text = String::new();
    for (path, count) in hits {
        text.push_str(&format!("{count}\t{path}\n"));
    }
    text
}

/// Bytes of the `.git` file or directory inside the worktree. Symlinks add
/// their own length and are not followed. Text is not counted.
fn git_tree_bytes(workdir: &Path) -> u64 {
    let git = workdir.join(".git");
    let Ok(meta) = fs::symlink_metadata(&git) else {
        return 0;
    };
    if meta.file_type().is_symlink() || meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    let mut total = 0u64;
    let mut stack = vec![git];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if meta.file_type().is_symlink() || meta.is_file() {
                total = total.saturating_add(meta.len());
            } else if meta.is_dir() {
                stack.push(entry.path());
            }
        }
    }
    total
}

/// Worktree bytes of indexed files. A missing file adds nothing. A gitlink
/// adds nothing. The pack size is not used.
/// Indexed worktree bytes, and the paths those bytes came from.
fn tracked_index(workdir: &Path) -> (u64, HashSet<String>) {
    let Ok(repo) = git2::Repository::open(workdir) else {
        return (0, HashSet::new());
    };
    let Ok(index) = repo.index() else {
        return (0, HashSet::new());
    };
    let mut seen = HashSet::new();
    let mut total = 0u64;
    for entry in index.iter() {
        if entry.mode == 0o160000 {
            continue;
        }
        let Ok(rel) = std::str::from_utf8(&entry.path) else {
            continue;
        };
        if !seen.insert(rel.to_string()) {
            continue;
        }
        if rel.split('/').any(|part| part.is_empty() || part == "..") {
            continue;
        }
        let abs = workdir.join(rel);
        let Ok(meta) = fs::symlink_metadata(&abs) else {
            continue;
        };
        if meta.file_type().is_symlink() || meta.is_file() {
            total = total.saturating_add(meta.len());
        }
    }
    (total, seen)
}

/// Files, folders, and bytes under one folder. The folder itself is not included.
///
/// `lines`, `characters`, and `longest_line` count text files only. Ignored
/// files and binary files stay in `files` and `bytes` and add nothing here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FolderTally {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
    pub lines: u64,
    pub characters: u64,
    pub longest_line: u64,
}

/// Count everything under `rel` that the Files list can show.
///
/// A symlink is one file. Its size is the link's own length. The walk does not
/// follow it and does not leave the worktree. A directory named `.git` is skipped.
/// Text totals skip a binary file and a file the Files list would dim.
pub fn tally_folder(workdir: &Path, rel: &Path) -> Result<FolderTally, WorkdirError> {
    let ignore = load_tally_ignore(workdir);
    tally_folder_counted(workdir, rel, ignore.as_ref())
}

fn tally_folder_counted(
    workdir: &Path,
    rel: &Path,
    ignore: Option<&super::ignore::IgnoreSet>,
) -> Result<FolderTally, WorkdirError> {
    let root = canon_dir(workdir)?;
    let abs = jail_abs(workdir, rel)?;
    let meta = fs::symlink_metadata(&abs).map_err(io_err)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(WorkdirError::NotFound);
    }
    let mut tally = FolderTally::default();
    let mut rows = Vec::new();
    tally_walk(
        &root,
        &abs,
        rel,
        ignore,
        &mut tally,
        false,
        &mut rows,
        &HashSet::new(),
    )?;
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
    let ignore = load_tally_ignore(workdir);
    let outermost: Vec<PathBuf> = unique
        .iter()
        .filter(|rel| {
            !unique
                .iter()
                .any(|other| other != *rel && rel.starts_with(other))
        })
        .cloned()
        .collect();
    let mut tally = FolderTally::default();
    for rel in &outermost {
        match selected_kind(&root, rel)? {
            SelectedKind::Dir => {
                tally.folders = tally.folders.saturating_add(1);
                let inner = tally_folder_counted(workdir, rel, ignore.as_ref())?;
                add_folder_tally(&mut tally, &inner);
            }
            SelectedKind::File { bytes, symlink } => {
                tally.files = tally.files.saturating_add(1);
                tally.bytes = tally.bytes.saturating_add(bytes);
                if !symlink && !text_ignored(ignore.as_ref(), rel) {
                    if let TextRead::Text(acc) = read_text_sample(&root.join(rel)) {
                        add_text_sample(&mut tally, &acc);
                    }
                }
            }
        }
    }
    Ok(tally)
}

fn add_folder_tally(total: &mut FolderTally, inner: &FolderTally) {
    total.files = total.files.saturating_add(inner.files);
    total.folders = total.folders.saturating_add(inner.folders);
    total.bytes = total.bytes.saturating_add(inner.bytes);
    total.lines = total.lines.saturating_add(inner.lines);
    total.characters = total.characters.saturating_add(inner.characters);
    if inner.longest_line > total.longest_line {
        total.longest_line = inner.longest_line;
    }
}

enum SelectedKind {
    File { bytes: u64, symlink: bool },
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
            return Ok(SelectedKind::File {
                bytes: meta.len(),
                symlink: true,
            });
        }
        if last {
            if meta.is_dir() {
                return Ok(SelectedKind::Dir);
            }
            return Ok(SelectedKind::File {
                bytes: meta.len(),
                symlink: false,
            });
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
    ignore: Option<&super::ignore::IgnoreSet>,
    tally: &mut FolderTally,
    collect: bool,
    rows: &mut Vec<RepoFileRow>,
    tracked: &HashSet<String>,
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
            if collect && !text_ignored(ignore, &child_rel) {
                push_repo_row(rows, &child_rel, meta.len(), meta.mtime(), None, tracked);
            }
            continue;
        }
        if kind.is_dir() {
            tally.folders = tally.folders.saturating_add(1);
            tally_walk(
                root, &child_abs, &child_rel, ignore, tally, collect, rows, tracked,
            )?;
            continue;
        }
        tally.files = tally.files.saturating_add(1);
        tally.bytes = tally.bytes.saturating_add(meta.len());
        if text_ignored(ignore, &child_rel) {
            continue;
        }
        match read_text_sample(&child_abs) {
            TextRead::Text(acc) => {
                add_text_sample(tally, &acc);
                if collect {
                    push_repo_row(
                        rows,
                        &child_rel,
                        meta.len(),
                        meta.mtime(),
                        Some(&acc),
                        tracked,
                    );
                }
            }
            TextRead::NotText => {
                if collect {
                    push_repo_row(rows, &child_rel, meta.len(), meta.mtime(), None, tracked);
                }
            }
        }
    }
    Ok(())
}

fn push_repo_row(
    rows: &mut Vec<RepoFileRow>,
    rel: &Path,
    bytes: u64,
    modified: i64,
    sample: Option<&TextAcc>,
    tracked: &HashSet<String>,
) {
    let Some(path) = rel.to_str() else {
        return;
    };
    let (lines, characters, longest_line, text) = match sample {
        Some(acc) => (acc.lines, acc.characters, acc.longest, true),
        None => (0, 0, 0, false),
    };
    rows.push(RepoFileRow {
        path: path.to_string(),
        bytes,
        lines,
        characters,
        longest_line,
        tracked: tracked.contains(path),
        text,
        modified,
    });
}

fn load_tally_ignore(workdir: &Path) -> Option<super::ignore::IgnoreSet> {
    let repo = git2::Repository::open(workdir).ok()?;
    Some(super::ignore::IgnoreSet::from_repo(&repo))
}

/// Files the list dims stay in the byte total and out of the text total.
fn text_ignored(ignore: Option<&super::ignore::IgnoreSet>, rel: &Path) -> bool {
    let Some(ignore) = ignore else {
        return false;
    };
    let Some(rel) = rel.to_str() else {
        return true;
    };
    ignore.is_dimmed(rel, false)
}

#[derive(Default)]
struct TextAcc {
    lines: u64,
    characters: u64,
    longest: u64,
    open: u64,
}

impl TextAcc {
    fn push(&mut self, text: &str) {
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            self.characters = self.characters.saturating_add(1);
            match ch {
                '\n' => self.finish_line(),
                '\r' => {
                    self.finish_line();
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                        self.characters = self.characters.saturating_add(1);
                    }
                }
                _ => self.open = self.open.saturating_add(1),
            }
        }
    }

    fn finish_line(&mut self) {
        self.lines = self.lines.saturating_add(1);
        if self.open > self.longest {
            self.longest = self.open;
        }
        self.open = 0;
    }

    fn finish(&mut self) {
        if self.open > 0 {
            self.finish_line();
        }
    }
}

enum TextRead {
    Text(TextAcc),
    NotText,
}

fn add_text_sample(tally: &mut FolderTally, acc: &TextAcc) {
    tally.lines = tally.lines.saturating_add(acc.lines);
    tally.characters = tally.characters.saturating_add(acc.characters);
    if acc.longest > tally.longest_line {
        tally.longest_line = acc.longest;
    }
}

/// Stream one file. A NUL or a byte sequence that is not UTF-8 is not text.
fn read_text_sample(abs: &Path) -> TextRead {
    let Ok(file) = fs::File::open(abs) else {
        return TextRead::NotText;
    };
    let mut reader = io::BufReader::new(file);
    let mut carry = Vec::new();
    let mut buf = [0u8; 8192];
    let mut acc = TextAcc::default();
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => return TextRead::NotText,
        };
        match stream_cut(&mut carry, &buf[..n]) {
            Ok(Some(text)) => acc.push(&text),
            Ok(None) => {}
            Err(_) => return TextRead::NotText,
        }
    }
    match stream_flush(&mut carry) {
        Ok(Some(text)) => acc.push(&text),
        Ok(None) => {}
        Err(_) => return TextRead::NotText,
    }
    acc.finish();
    TextRead::Text(acc)
}

/// One caption and its value on the selection summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TallyFigure {
    pub label: &'static str,
    pub value: String,
}

/// Size band, then text band. `include_files` is false when the title already
/// says how many files are selected.
#[must_use]
pub(crate) fn selection_tally_bands(
    tally: &FolderTally,
    include_files: bool,
) -> [Vec<TallyFigure>; 2] {
    let mut size = Vec::new();
    if include_files {
        size.push(TallyFigure {
            label: "Files",
            value: format_grouped_count(tally.files),
        });
    }
    size.push(TallyFigure {
        label: "Folders",
        value: format_grouped_count(tally.folders),
    });
    size.push(TallyFigure {
        label: "Size",
        value: format_byte_size(tally.bytes),
    });
    let text = vec![
        TallyFigure {
            label: "Lines",
            value: format_grouped_count(tally.lines),
        },
        TallyFigure {
            label: "Characters",
            value: format_grouped_count(tally.characters),
        },
        TallyFigure {
            label: "Longest line",
            value: format_grouped_count(tally.longest_line),
        },
    ];
    [size, text]
}

/// Digits grouped by three. The interface is English, so the separator is a comma.
#[must_use]
pub fn format_grouped_count(n: u64) -> String {
    let raw = n.to_string();
    let mut out = String::new();
    for (i, ch) in raw.chars().enumerate() {
        if i > 0 && (raw.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Where one search row places the filename and the three figures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RepoColumnPlace {
    pub filename: i32,
    pub columns: [i32; 3],
}

/// Width of a search row before the pane gives it any spare room.
#[must_use]
pub fn repo_column_request(gap: i32, filename_floor: i32, columns: [i32; 3]) -> i32 {
    filename_floor.max(0)
        + columns
            .iter()
            .copied()
            .map(|width| width.max(0))
            .sum::<i32>()
        + gap.max(0).saturating_mul(3)
}

/// Place figure columns at their text width. Spare room goes to the filename.
/// A short allocation does not shrink a figure.
#[must_use]
pub fn place_repo_columns(
    available: i32,
    gap: i32,
    filename_floor: i32,
    columns: [i32; 3],
) -> RepoColumnPlace {
    let columns = columns.map(|width| width.max(0));
    let request = repo_column_request(gap, filename_floor, columns);
    let floor = filename_floor.max(0);
    let filename = if available > request {
        floor + available - request
    } else {
        floor
    };
    RepoColumnPlace { filename, columns }
}

/// Space between the filename and each metric column.
pub const REPO_FIND_COLUMN_GAP: i32 = 16;

/// The filename keeps at least this much of the row.
pub const REPO_FIND_FILENAME_FLOOR: i32 = 96;

/// Size line, then an optional text line, from the tally child.
///
/// The size line is `files folders bytes`. The text line is
/// `lines characters longest`. A size line alone leaves the text fields at 0.
#[must_use]
pub fn parse_folder_tally_output(text: &str) -> Option<FolderTally> {
    let mut lines = text.lines();
    let size = lines.next()?;
    let mut parts = size.split_whitespace();
    let files = parts.next()?.parse().ok()?;
    let folders = parts.next()?.parse().ok()?;
    let bytes = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let mut tally = FolderTally {
        files,
        folders,
        bytes,
        ..FolderTally::default()
    };
    if let Some(detail) = lines.next() {
        let mut parts = detail.split_whitespace();
        tally.lines = parts.next()?.parse().ok()?;
        tally.characters = parts.next()?.parse().ok()?;
        tally.longest_line = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
    }
    if lines.next().is_some() {
        return None;
    }
    Some(tally)
}

/// Two lines for the tally child. The size line is first.
fn folder_tally_child_text(tally: &FolderTally) -> String {
    format!(
        "{} {} {}\n{} {} {}\n",
        tally.files, tally.folders, tally.bytes, tally.lines, tally.characters, tally.longest_line
    )
}

/// Size band, then text band, for the repository page.
#[must_use]
pub(crate) fn repository_tally_bands(tally: &RepoTally) -> [Vec<TallyFigure>; 2] {
    let size = vec![
        TallyFigure {
            label: "Repository",
            value: format_byte_size(tally.repository),
        },
        TallyFigure {
            label: "Tracked",
            value: format_byte_size(tally.tracked),
        },
        TallyFigure {
            label: "Total",
            value: format_byte_size(tally.total),
        },
    ];
    let text = vec![
        TallyFigure {
            label: "Lines",
            value: format_grouped_count(tally.lines),
        },
        TallyFigure {
            label: "Characters",
            value: format_grouped_count(tally.characters),
        },
        TallyFigure {
            label: "Longest line",
            value: format_grouped_count(tally.longest_line),
        },
    ];
    [size, text]
}

/// `repository tracked total`, then `lines characters longest`, then one
/// tab-separated row per listed file.
#[must_use]
pub fn parse_repo_tally_output(text: &str) -> Option<RepoTally> {
    let mut lines = text.lines();
    let size = lines.next()?;
    let mut parts = size.split_whitespace();
    let repository = parts.next()?.parse().ok()?;
    let tracked = parts.next()?.parse().ok()?;
    let total = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let detail = lines.next()?;
    let mut parts = detail.split_whitespace();
    let line_count = parts.next()?.parse().ok()?;
    let characters = parts.next()?.parse().ok()?;
    let longest_line = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let mut rows = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        rows.push(parse_repo_file_row(line)?);
    }
    Some(RepoTally {
        repository,
        tracked,
        total,
        lines: line_count,
        characters,
        longest_line,
        rows,
    })
}

fn parse_repo_file_row(line: &str) -> Option<RepoFileRow> {
    let mut parts = line.splitn(8, '\t');
    let bytes = parts.next()?.parse().ok()?;
    let lines = parts.next()?.parse().ok()?;
    let characters = parts.next()?.parse().ok()?;
    let longest_line = parts.next()?.parse().ok()?;
    let tracked = match parts.next()? {
        "1" => true,
        "0" => false,
        _ => return None,
    };
    let text = match parts.next()? {
        "1" => true,
        "0" => false,
        _ => return None,
    };
    let modified = parts.next()?.parse().ok()?;
    let path = parts.next()?.to_string();
    if !repo_row_path_ok(&path) {
        return None;
    }
    Some(RepoFileRow {
        path,
        bytes,
        lines,
        characters,
        longest_line,
        tracked,
        text,
        modified,
    })
}

fn repo_row_path_ok(path: &str) -> bool {
    !path.is_empty()
        && !path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
}

fn repo_tally_child_text(tally: &RepoTally) -> String {
    let mut text = format!(
        "{} {} {}\n{} {} {}\n",
        tally.repository,
        tally.tracked,
        tally.total,
        tally.lines,
        tally.characters,
        tally.longest_line
    );
    for row in &tally.rows {
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            row.bytes,
            row.lines,
            row.characters,
            row.longest_line,
            u8::from(row.tracked),
            u8::from(row.text),
            row.modified,
            row.path
        ));
    }
    text
}

/// Handle the private tally invocation. `None` when `args` is not that mode.
/// `Some(0)` prints the size line, then the text line, for every selected path.
/// Does not start GTK.
pub fn folder_tally_from_invocation(args: &[std::ffi::OsString]) -> Option<i32> {
    if args.first().and_then(|arg| arg.to_str()) == Some(REPO_DEEP_ARG) {
        let Some(repo) = args.get(1) else {
            return Some(1);
        };
        let terms = args
            .iter()
            .skip(2)
            .filter_map(|arg| arg.to_str().map(str::to_string))
            .collect::<Vec<_>>();
        return match deep_search_repository(Path::new(repo), &terms) {
            Ok(hits) => {
                print!("{}", repo_deep_child_text(&hits));
                let _ = std::io::stdout().flush();
                Some(0)
            }
            Err(_) => Some(1),
        };
    }
    if args.first().and_then(|arg| arg.to_str()) == Some(REPO_TALLY_ARG) {
        let Some(repo) = args.get(1) else {
            return Some(1);
        };
        if args.len() != 2 {
            return Some(1);
        }
        return match tally_repository(Path::new(repo)) {
            Ok(tally) => {
                print!("{}", repo_tally_child_text(&tally));
                let _ = std::io::stdout().flush();
                Some(0)
            }
            Err(_) => Some(1),
        };
    }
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
            print!("{}", folder_tally_child_text(&tally));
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
    /// Birth-time span. `None` when any selected path has no birth time.
    pub created_min: Option<i64>,
    pub created_max: Option<i64>,
    /// Line rows stay when any selected path is text or a folder.
    pub show_text_counts: bool,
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
    let mut created_min = first.created;
    let mut created_max = first.created;
    let mut show_text_counts = false;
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
        created_min = match (created_min, item.created) {
            (Some(low), Some(value)) => Some(low.min(value)),
            _ => None,
        };
        created_max = match (created_max, item.created) {
            (Some(high), Some(value)) => Some(high.max(value)),
            _ => None,
        };
        if item.kind == PathKind::Folder || item.text_counts {
            show_text_counts = true;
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
        created_min,
        created_max,
        show_text_counts,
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
