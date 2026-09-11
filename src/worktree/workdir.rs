//! Worktree file tree: list, jail, create, delete, copy. No git hooks.
//!
//! Paths are relative to the open worktree. `.git` is never listed or a dest.
//! Listing is local filesystem only.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::git::FileSides;

/// Inner tab on the left pane. Labels are Files / GitHub / History.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RepoTab {
    Repository,
    Commits,
    History,
}

/// Files tab (worktree tree). Internal variant stays `RepoTab::Repository`.
pub const TAB_FILES: &str = "Files";
/// GitHub tab (status/stage/commit). Internal variant stays `RepoTab::Commits`.
pub const TAB_GITHUB: &str = "GitHub";
/// History tab (commit expander list).
pub const TAB_HISTORY: &str = "History";

/// Sidebar landing tab after a successful open.
#[must_use]
pub fn open_repo_tab(has_conflicts: bool, has_changes: bool) -> RepoTab {
    if has_conflicts || has_changes {
        RepoTab::Commits
    } else {
        RepoTab::History
    }
}

/// Tab after a status refresh. Files stays when the user chose it.
/// Becoming clean selects History. Becoming dirty from History selects Commits.
#[must_use]
pub fn live_repo_tab(
    current: RepoTab,
    user_chose: bool,
    _was_clean: bool,
    is_clean: bool,
) -> RepoTab {
    if current == RepoTab::Repository && user_chose {
        return RepoTab::Repository;
    }
    if is_clean {
        return RepoTab::History;
    }
    if current == RepoTab::Commits {
        return RepoTab::Commits;
    }
    RepoTab::Commits
}

/// File rows only. Section switchers are gone.
#[must_use]
pub fn tree_nav_len(file_count: usize) -> usize {
    file_count
}

/// Vertical chrome slots for one left-pane tab.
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

/// Right-click never opens a file or toggles a folder.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeSecondary {
    SelectOnly,
}

#[must_use]
pub fn tree_secondary_click() -> TreeSecondary {
    TreeSecondary::SelectOnly
}

/// Where the pointer was when the context menu opened.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeMenuTarget {
    File,
    Folder,
    Empty,
}

#[must_use]
pub fn tree_menu_target(on_row: bool, is_dir: bool) -> TreeMenuTarget {
    if !on_row {
        TreeMenuTarget::Empty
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
    ExpandAll,
    CollapseAll,
}

#[must_use]
pub fn tree_menu_items(target: TreeMenuTarget) -> &'static [TreeMenuItem] {
    match target {
        TreeMenuTarget::File | TreeMenuTarget::Folder => &[
            TreeMenuItem::NewFile,
            TreeMenuItem::NewFolder,
            TreeMenuItem::Copy,
            TreeMenuItem::Paste,
            TreeMenuItem::Rename,
            TreeMenuItem::Delete,
            TreeMenuItem::ExpandAll,
            TreeMenuItem::CollapseAll,
        ],
        TreeMenuTarget::Empty => &[
            TreeMenuItem::NewFile,
            TreeMenuItem::NewFolder,
            TreeMenuItem::Paste,
            TreeMenuItem::ExpandAll,
            TreeMenuItem::CollapseAll,
        ],
    }
}

#[must_use]
pub fn tree_menu_paste_sensitive(has_clipboard: bool) -> bool {
    has_clipboard
}

/// Existing jailed helpers — the menu does not add a write path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeMenuAction {
    CreateFile,
    CreateDir,
    Copy,
    Paste,
    Rename,
    Delete,
    ExpandAll,
    CollapseAll,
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
        TreeMenuItem::ExpandAll => TreeMenuAction::ExpandAll,
        TreeMenuItem::CollapseAll => TreeMenuAction::CollapseAll,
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
        TreeMenuItem::ExpandAll => "tree.expand-all",
        TreeMenuItem::CollapseAll => "tree.collapse-all",
    }
}

/// Autohide would swallow the next right-click (dismiss only). Reuse instead.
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

/// Which pointer phase selects a tree row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreePointer {
    Press,
    /// Policy counterpart of [`TreePointer::Press`]; used by T4.
    #[allow(dead_code)]
    Release,
}

#[must_use]
pub fn tree_pointer_selects(phase: TreePointer) -> bool {
    matches!(phase, TreePointer::Press)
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
    InvalidName,
    Exists,
    NotFound,
    InsideSource,
    Io(String),
}

impl fmt::Display for WorkdirError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Outside => write!(f, "path outside worktree"),
            Self::GitDir => write!(f, "refusing .git path"),
            Self::InvalidName => write!(f, "invalid name"),
            Self::Exists => write!(f, "already exists"),
            Self::NotFound => write!(f, "not found"),
            Self::InsideSource => write!(f, "destination is inside the source"),
            Self::Io(msg) => write!(f, "{msg}"),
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

/// Folder → itself; file → parent; none → root.
#[must_use]
pub fn paste_dest(selected: Option<&Path>, is_dir: bool) -> PathBuf {
    match selected {
        None => PathBuf::new(),
        Some(rel) if is_dir => rel.to_path_buf(),
        Some(rel) => parent_rel(rel).unwrap_or_default(),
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
    if name.is_empty() || name == "." || name == ".." || name == ".git" {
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
    WorkdirError::Io(err.to_string())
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
    Ok(())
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
    name == ".git"
}

fn sort_nodes(nodes: &mut [TreeNode]) {
    nodes.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    });
}

/// Immediate children of `rel`. Omits `.git`. Does not follow escaping dir symlinks.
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
        if skip_name(name) {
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

/// Every worktree file under `workdir`. Skips `.git`. Does not follow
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

/// Every worktree directory under `workdir`. Skips `.git`.
pub fn list_all_dirs(workdir: &Path) -> Result<HashSet<PathBuf>, WorkdirError> {
    let mut out = HashSet::new();
    collect_dirs(workdir, Path::new(""), &mut out)?;
    Ok(out)
}

fn collect_dirs(
    workdir: &Path,
    rel: &Path,
    out: &mut HashSet<PathBuf>,
) -> Result<(), WorkdirError> {
    for node in list_children(workdir, rel)? {
        if node.is_dir {
            out.insert(node.rel.clone());
            collect_dirs(workdir, &node.rel, out)?;
        }
    }
    Ok(())
}

/// Ancestor directories of files matching `query`. Empty query: empty set.
#[must_use]
pub fn filter_match_dirs(files: &[PathBuf], query: &str) -> HashSet<PathBuf> {
    let mut dirs = HashSet::new();
    if !tree_filter_active(query) {
        return dirs;
    }
    for rel in files {
        if !tree_path_matches(rel, query) {
            continue;
        }
        let mut parent = parent_rel(rel);
        while let Some(dir) = parent {
            dirs.insert(dir.clone());
            parent = parent_rel(&dir);
        }
    }
    dirs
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
}

pub fn create_dir(workdir: &Path, parent_rel: &Path, name: &str) -> Result<PathBuf, WorkdirError> {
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
}

pub fn delete_path(workdir: &Path, rel: &Path) -> Result<(), WorkdirError> {
    if rel.as_os_str().is_empty() {
        return Err(WorkdirError::InvalidName);
    }
    let abs = jail_abs(workdir, rel)?;
    let meta = fs::symlink_metadata(&abs).map_err(|_| WorkdirError::NotFound)?;
    if meta.is_dir() {
        fs::remove_dir_all(&abs).map_err(io_err)?;
    } else {
        fs::remove_file(&abs).map_err(io_err)?;
    }
    Ok(())
}

/// Same-parent basename change. Refuses `.git`, `..`, existing dest, and outside.
pub fn rename_path(workdir: &Path, rel: &Path, new_name: &str) -> Result<PathBuf, WorkdirError> {
    if rel.as_os_str().is_empty() {
        return Err(WorkdirError::InvalidName);
    }
    validate_name(new_name)?;
    let src = jail_abs(workdir, rel)?;
    if !src.exists() {
        return Err(WorkdirError::NotFound);
    }
    let dest_rel = match parent_rel(rel) {
        Some(parent) => parent.join(new_name),
        None => PathBuf::from(new_name),
    };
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

pub fn copy_path(
    workdir: &Path,
    src_rel: &Path,
    dest_parent: &Path,
    dest_name: &str,
) -> Result<PathBuf, WorkdirError> {
    let src = jail_abs(workdir, src_rel)?;
    copy_abs_into(workdir, &src, dest_parent, dest_name)
}

/// Copy an absolute source (Files drop or clipboard) into a jailed dest folder.
pub fn paste_external(
    workdir: &Path,
    dest_parent: &Path,
    src_abs: &Path,
    dest_name: &str,
) -> Result<PathBuf, WorkdirError> {
    if !src_abs.exists() {
        return Err(WorkdirError::NotFound);
    }
    copy_abs_into(workdir, src_abs, dest_parent, dest_name)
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
const EDITOR_TEXT_MAX: u64 = 2 * 1024 * 1024;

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

/// Overwrite an existing jailed worktree file. Bytes as data; no git2, no hooks.
pub fn write_file(workdir: &Path, rel: &Path, contents: &str) -> Result<(), WorkdirError> {
    let abs = jail_abs(workdir, rel)?;
    let meta = fs::symlink_metadata(&abs).map_err(|_| WorkdirError::NotFound)?;
    if meta.is_dir() {
        return Err(WorkdirError::NotFound);
    }
    fs::write(&abs, contents.as_bytes()).map_err(io_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn tree() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().expect("temp");
        fs::create_dir_all(tmp.path().join(".git")).expect("git");
        fs::create_dir_all(tmp.path().join("src")).expect("src");
        fs::write(tmp.path().join("README.md"), "hi\n").expect("readme");
        fs::write(tmp.path().join("src/main.rs"), "fn main() {}\n").expect("main");
        tmp
    }

    #[test]
    fn t1_open_repo_tab_clean_is_history() {
        assert_eq!(open_repo_tab(false, false), RepoTab::History);
        assert_eq!(open_repo_tab(false, true), RepoTab::Commits);
        assert_eq!(open_repo_tab(true, false), RepoTab::Commits);
        assert_eq!(open_repo_tab(true, true), RepoTab::Commits);
    }

    #[test]
    fn t2_live_repo_tab_files_stays_and_clean_goes_history() {
        assert_eq!(
            live_repo_tab(RepoTab::Commits, false, false, true),
            RepoTab::History
        );
        assert_eq!(
            live_repo_tab(RepoTab::Repository, true, false, false),
            RepoTab::Repository
        );
        assert_eq!(
            live_repo_tab(RepoTab::Commits, true, true, true),
            RepoTab::History
        );
        assert_eq!(
            live_repo_tab(RepoTab::History, false, true, false),
            RepoTab::Commits
        );
        assert_eq!(
            live_repo_tab(RepoTab::History, false, false, true),
            RepoTab::History
        );
        assert_eq!(
            live_repo_tab(RepoTab::Repository, false, true, false),
            RepoTab::Commits
        );
    }

    #[test]
    fn t3_tab_labels_are_files_github_history() {
        assert_eq!(TAB_FILES, "Files");
        assert_eq!(TAB_GITHUB, "GitHub");
        assert_eq!(TAB_HISTORY, "History");
        assert_ne!(TAB_FILES, "Repository");
        assert_ne!(TAB_GITHUB, "Commits");
    }

    #[test]
    fn t4_jail_refuses_dotdot_absolute_and_git() {
        let tmp = tree();
        assert!(matches!(
            jail_abs(tmp.path(), Path::new("..")),
            Err(WorkdirError::Outside)
        ));
        assert!(matches!(
            jail_abs(tmp.path(), Path::new("/tmp")),
            Err(WorkdirError::Outside)
        ));
        assert!(matches!(
            jail_abs(tmp.path(), Path::new(".git")),
            Err(WorkdirError::GitDir)
        ));
        assert!(matches!(
            jail_abs(tmp.path(), Path::new(".git/config")),
            Err(WorkdirError::GitDir)
        ));
        assert!(jail_abs(tmp.path(), Path::new("README.md")).is_ok());
    }

    #[test]
    fn t5_list_children_skips_git_and_sorts_dirs_first() {
        let tmp = tree();
        let kids = list_children(tmp.path(), Path::new("")).expect("list");
        assert!(kids.iter().all(|n| n.name != ".git"));
        assert_eq!(kids[0].name, "src");
        assert!(kids[0].is_dir);
        assert!(kids.iter().any(|n| n.name == "README.md" && !n.is_dir));
    }

    #[test]
    fn t6_flatten_respects_expanded_and_drills() {
        let tmp = tree();
        let collapsed = flatten_visible(tmp.path(), &HashSet::new()).expect("flat");
        assert!(collapsed.iter().all(|r| r.node.name != "main.rs"));
        let mut expanded = HashSet::new();
        expanded.insert(PathBuf::from("src"));
        let open = flatten_visible(tmp.path(), &expanded).expect("open");
        assert!(open
            .iter()
            .any(|r| r.node.name == "main.rs" && r.depth == 1));
        assert_eq!(tree_right(true, false), TreeDrill::Expand);
        assert_eq!(tree_right(true, true), TreeDrill::None);
        assert_eq!(tree_left(true, true), TreeDrill::Collapse);
        assert_eq!(tree_left(false, false), TreeDrill::Parent);
        assert_eq!(
            parent_rel(Path::new("src/main.rs")),
            Some(PathBuf::from("src"))
        );
        assert_eq!(parent_rel(Path::new("README.md")), None);
    }

    #[test]
    fn t7_create_refuses_git_dotdot_empty_and_overwrite() {
        let tmp = tree();
        assert!(matches!(
            create_file(tmp.path(), Path::new(""), ".git"),
            Err(WorkdirError::InvalidName)
        ));
        assert!(matches!(
            create_file(tmp.path(), Path::new(""), ".."),
            Err(WorkdirError::InvalidName)
        ));
        assert!(matches!(
            create_file(tmp.path(), Path::new(""), ""),
            Err(WorkdirError::InvalidName)
        ));
        assert!(matches!(
            create_file(tmp.path(), Path::new(""), "README.md"),
            Err(WorkdirError::Exists)
        ));
        let made = create_file(tmp.path(), Path::new("src"), "lib.rs").expect("create");
        assert_eq!(made, PathBuf::from("src/lib.rs"));
        let dir = create_dir(tmp.path(), Path::new(""), "docs").expect("dir");
        assert_eq!(dir, PathBuf::from("docs"));
    }

    #[test]
    fn t8_delete_refuses_git_and_outside() {
        let tmp = tree();
        assert!(matches!(
            delete_path(tmp.path(), Path::new(".git")),
            Err(WorkdirError::GitDir)
        ));
        assert!(matches!(
            delete_path(tmp.path(), Path::new("..")),
            Err(WorkdirError::Outside)
        ));
        create_file(tmp.path(), Path::new(""), "gone.txt").expect("file");
        delete_path(tmp.path(), Path::new("gone.txt")).expect("delete");
        assert!(!tmp.path().join("gone.txt").exists());
    }

    #[test]
    fn t9_copy_refuses_inside_src_and_git_dest() {
        let tmp = tree();
        assert!(matches!(
            copy_path(tmp.path(), Path::new("src"), Path::new("src"), "nested"),
            Err(WorkdirError::InsideSource)
        ));
        assert!(matches!(
            copy_path(tmp.path(), Path::new("README.md"), Path::new(".git"), "x"),
            Err(WorkdirError::GitDir)
        ));
        let dest = copy_path(
            tmp.path(),
            Path::new("README.md"),
            Path::new(""),
            "README.md",
        )
        .expect("copy");
        assert_eq!(dest, PathBuf::from("README (1).md"));
    }

    #[test]
    fn t10_paste_external_jails_symlink_dest() {
        let tmp = tree();
        let outside = tempfile::tempdir().expect("out");
        fs::write(outside.path().join("secret.txt"), "nope\n").expect("secret");
        let leak = tmp.path().join("leak");
        symlink(outside.path(), &leak).expect("symlink");
        let err = paste_external(
            tmp.path(),
            Path::new("leak"),
            &outside.path().join("secret.txt"),
            "secret.txt",
        )
        .expect_err("jail");
        assert!(matches!(err, WorkdirError::Outside | WorkdirError::GitDir));
        let ok = paste_external(
            tmp.path(),
            Path::new(""),
            &outside.path().join("secret.txt"),
            "secret.txt",
        )
        .expect("paste");
        assert_eq!(ok, PathBuf::from("secret.txt"));
        assert_eq!(
            fs::read_to_string(tmp.path().join("secret.txt")).expect("read"),
            "nope\n"
        );
    }

    #[test]
    fn t11_unique_name_uses_numbered_suffix() {
        let tmp = tree();
        assert_eq!(unique_name(tmp.path(), "README.md"), "README (1).md");
        fs::write(tmp.path().join("README (1).md"), "x").expect("one");
        assert_eq!(unique_name(tmp.path(), "README.md"), "README (2).md");
        assert_eq!(unique_name(tmp.path(), "missing.txt"), "missing.txt");
    }

    #[test]
    fn t12_paste_dest_folder_file_or_root() {
        assert_eq!(
            paste_dest(Some(Path::new("src")), true),
            PathBuf::from("src")
        );
        assert_eq!(
            paste_dest(Some(Path::new("src/main.rs")), false),
            PathBuf::from("src")
        );
        assert_eq!(paste_dest(None, false), PathBuf::new());
        assert_eq!(
            paste_dest(Some(Path::new("README.md")), false),
            PathBuf::new()
        );
    }

    #[test]
    fn t13_tree_nav_len_is_file_count() {
        assert_eq!(tree_nav_len(0), 0);
        assert_eq!(tree_nav_len(3), 3);
    }

    #[test]
    fn t14_tree_edit_keys_need_documented_modifiers() {
        assert_eq!(
            tree_edit_key(true, false, false, false, EditKey::C),
            Some(TreeEdit::Copy)
        );
        assert_eq!(
            tree_edit_key(true, false, false, false, EditKey::V),
            Some(TreeEdit::Paste)
        );
        assert_eq!(
            tree_edit_key(false, false, false, false, EditKey::Delete),
            Some(TreeEdit::Delete)
        );
        assert_eq!(
            tree_edit_key(false, false, false, false, EditKey::F2),
            Some(TreeEdit::Rename)
        );
        assert_eq!(tree_edit_key(true, false, false, false, EditKey::F2), None);
        assert_eq!(tree_edit_key(true, true, false, false, EditKey::C), None);
        assert_eq!(tree_edit_key(false, false, false, false, EditKey::C), None);
        assert_eq!(tree_edit_key(true, false, true, false, EditKey::V), None);
    }

    #[test]
    fn t15_list_and_jail_are_local_paths_only() {
        let tmp = tree();
        let kids = list_children(tmp.path(), Path::new("")).expect("list");
        assert!(!kids.is_empty());
        assert!(jail_abs(tmp.path(), Path::new("src")).is_ok());
    }

    #[test]
    fn t16_git_is_never_a_write_dest() {
        let tmp = tree();
        assert!(matches!(
            create_dir(tmp.path(), Path::new(""), ".git"),
            Err(WorkdirError::InvalidName)
        ));
        assert!(matches!(
            create_file(tmp.path(), Path::new(".git"), "x"),
            Err(WorkdirError::GitDir)
        ));
        assert!(matches!(
            copy_path(tmp.path(), Path::new("README.md"), Path::new(".git"), "x"),
            Err(WorkdirError::GitDir)
        ));
        assert!(matches!(
            paste_external(
                tmp.path(),
                Path::new(".git"),
                &tmp.path().join("README.md"),
                "x"
            ),
            Err(WorkdirError::GitDir)
        ));
        assert!(matches!(
            delete_path(tmp.path(), Path::new(".git/config")),
            Err(WorkdirError::GitDir)
        ));
    }

    #[test]
    fn t1_tree_highlight_selected_cursor_none() {
        let row = Path::new("src/main.rs");
        assert_eq!(
            tree_highlight(Some(row), Some(row), row),
            TreeHighlight::Selected
        );
        assert_eq!(
            tree_highlight(Some(Path::new("README.md")), Some(row), row),
            TreeHighlight::Cursor
        );
        assert_eq!(tree_highlight(None, Some(row), row), TreeHighlight::Cursor);
        assert_eq!(
            tree_highlight(Some(Path::new("README.md")), Some(Path::new("src")), row),
            TreeHighlight::None
        );
        assert_eq!(tree_highlight(None, None, row), TreeHighlight::None);
        let owned = PathBuf::from("src/main.rs");
        assert_eq!(
            tree_highlight(Some(owned.as_path()), None, row),
            TreeHighlight::Selected
        );
    }

    #[test]
    fn t2_tree_click_file_open_dir_toggle() {
        assert_eq!(tree_click(false), TreeClick::OpenFile);
        assert_eq!(tree_click(true), TreeClick::ToggleDir);
    }

    #[test]
    fn t3_tree_selected_css_uses_accent() {
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let selected = "list.repo-tree > row.commit-file.selected {";
        let cursor = "list.repo-tree > row.commit-file.nav-cursor:not(.selected) {";
        let name = "list.repo-tree > row.commit-file.selected .commit-file-name {";
        assert!(CSS.contains(selected));
        assert!(CSS.contains(cursor));
        assert!(CSS.contains(name));
        let start = CSS.find(selected).expect("repo-tree selected");
        let block = &CSS[start..];
        let end = block
            .find(".boxed-list > row.expander list > row.commit-message-row")
            .unwrap_or(800.min(block.len()));
        let block = &block[..end];
        assert!(block.contains("@accent_bg_color"));
        assert!(block.contains("@accent_fg_color"));
        assert!(
            !block.contains('#'),
            "repo-tree highlight must not hardcode RGB"
        );
        assert!(
            !block.to_ascii_lowercase().contains("rgb("),
            "repo-tree highlight must not hardcode RGB"
        );
    }

    #[test]
    fn t4_tree_pointer_selects_on_press() {
        assert!(tree_pointer_selects(TreePointer::Press));
        assert!(!tree_pointer_selects(TreePointer::Release));
        const WINDOW: &str = include_str!("../app/window.rs");
        let start = WINDOW.find("fn append_tree_row").expect("append_tree_row");
        let rest = &WINDOW[start..];
        let end = rest.find("fn highlight_tree_place").unwrap_or(rest.len());
        let body = &rest[..end];
        assert!(body.contains("connect_pressed"));
        assert!(body.contains("n_press != 1"));
        assert!(!body.contains("connect_released"));
        assert!(!body.contains("connect_activate"));
        let drag = body.find("DragSource").expect("DragSource");
        let click = body.find("GestureClick").expect("GestureClick");
        assert!(
            drag < click,
            "DragSource must be added before GestureClick so capture hits click first"
        );
        assert!(body.contains("DragAction::COPY"));
    }

    #[test]
    fn t5_tree_nav_len_is_file_count() {
        assert_eq!(tree_nav_len(0), 0);
        assert_eq!(tree_nav_len(3), 3);
    }

    #[test]
    fn load_preview_is_after_only_text() {
        let tmp = tree();
        let sides = load_preview(tmp.path(), Path::new("README.md")).expect("preview");
        assert_eq!(sides.old_text, None);
        assert_eq!(sides.new_text.as_deref(), Some("hi\n"));
        assert!(!sides.binary);
    }

    #[test]
    fn t6_load_file_is_worktree_file_not_sides() {
        let tmp = tree();
        let file = load_file(tmp.path(), Path::new("README.md")).expect("load");
        assert_eq!(file.rel, PathBuf::from("README.md"));
        assert_eq!(file.text.as_deref(), Some("hi\n"));
        assert!(!file.binary);
        assert!(file.editable);
        const SRC: &str = include_str!("workdir.rs");
        let start = SRC.find("pub struct WorktreeFile").expect("WorktreeFile");
        let rest = &SRC[start..];
        let end = rest.find("pub fn load_file").expect("load_file");
        let block = &rest[..end];
        assert!(!block.contains("old_text"));
        assert!(!block.contains("FileSides"));
    }

    #[test]
    fn t7_load_file_skips_align_and_diff_tags() {
        assert!(!crate::editor::file_uses_diff_tags());
        const WORKDIR: &str = include_str!("workdir.rs");
        let start = WORKDIR.find("pub fn load_file").expect("load_file");
        let rest = &WORKDIR[start..];
        let end = rest
            .find("pub fn file_display_path")
            .expect("file_display_path");
        let body = &rest[..end];
        assert!(!body.contains("align_sides"));
        const WINDOW: &str = include_str!("../app/window.rs");
        let start = WINDOW
            .find("fn select_tree_path")
            .expect("select_tree_path");
        let rest = &WINDOW[start..];
        let end = rest.find("fn toggle_tree_dir").expect("toggle_tree_dir");
        let body = &rest[..end];
        assert!(body.contains("load_file"));
        assert!(!body.contains("load_preview"));
        assert!(!body.contains("show_sides"));
    }

    #[test]
    fn t8_file_display_path_repo_slash_rel() {
        let tmp = tempfile::tempdir().expect("temp");
        let root = tmp.path().join("git-manager");
        fs::create_dir(&root).expect("repo");
        let rel = Path::new("crates/app/src/window.rs");
        assert_eq!(
            file_display_path(&root, rel).expect("path"),
            "./crates/app/src/window.rs"
        );
        assert_eq!(
            file_display_path(&root, Path::new("README.md")).expect("root file"),
            "./README.md"
        );
        assert_eq!(file_display_path(&root, Path::new("")).expect("root"), "./");
        assert!(matches!(
            file_display_path(&root, Path::new("..")),
            Err(WorkdirError::Outside)
        ));
        assert!(matches!(
            file_display_path(&root, Path::new(".git")),
            Err(WorkdirError::GitDir)
        ));
        assert!(matches!(
            file_display_path(&root, Path::new(".git/config")),
            Err(WorkdirError::GitDir)
        ));
        assert!(matches!(
            file_display_path(Path::new("/"), rel),
            Err(WorkdirError::InvalidName)
        ));
    }

    #[test]
    fn t9_dir_nul_invalid_utf8_not_editable() {
        let tmp = tree();
        assert!(matches!(
            load_file(tmp.path(), Path::new("src")),
            Err(WorkdirError::NotFound)
        ));
        fs::write(tmp.path().join("nul.bin"), b"a\0b").expect("nul");
        let bin = load_file(tmp.path(), Path::new("nul.bin")).expect("nul");
        assert!(bin.binary);
        assert!(bin.text.is_none());
        assert!(!bin.editable);
        fs::write(tmp.path().join("bad.txt"), [0xff, 0xfe, b'x']).expect("utf8");
        let bad = load_file(tmp.path(), Path::new("bad.txt")).expect("bad");
        assert!(!bad.binary);
        assert!(bad.text.is_none());
        assert!(!bad.editable);
        let big = vec![b'a'; (EDITOR_TEXT_MAX as usize).saturating_add(1)];
        fs::write(tmp.path().join("big.txt"), &big).expect("big");
        let large = load_file(tmp.path(), Path::new("big.txt")).expect("large");
        assert!(large.text.is_none());
        assert!(!large.editable);
        assert!(!large.binary);
    }

    #[test]
    fn t10_line_change_only_does_not_hide_worktree_file() {
        assert!(!crate::editor::file_uses_diff_tags());
        assert!(!crate::editor::file_hides_unchanged_lines(true));
        assert!(!crate::editor::file_hides_unchanged_lines(false));
        const SRC: &str = include_str!("workdir.rs");
        let start = SRC.find("pub struct WorktreeFile").expect("WorktreeFile");
        let rest = &SRC[start..];
        let end = rest.find("pub fn load_file").expect("load_file");
        let block = &rest[..end];
        assert!(!block.contains("hunk"));
        assert!(!block.contains("line_change"));
        assert!(!block.contains("old_text"));
    }

    #[test]
    fn t11_write_file_overwrites_and_jails() {
        let tmp = tree();
        write_file(tmp.path(), Path::new("README.md"), "new\n").expect("write");
        assert_eq!(
            fs::read_to_string(tmp.path().join("README.md")).expect("read"),
            "new\n"
        );
        assert!(matches!(
            write_file(tmp.path(), Path::new(".."), "x"),
            Err(WorkdirError::Outside)
        ));
        assert!(matches!(
            write_file(tmp.path(), Path::new("/tmp"), "x"),
            Err(WorkdirError::Outside)
        ));
        assert!(matches!(
            write_file(tmp.path(), Path::new(".git"), "x"),
            Err(WorkdirError::GitDir)
        ));
        assert!(matches!(
            write_file(tmp.path(), Path::new(".git/config"), "x"),
            Err(WorkdirError::GitDir)
        ));
        assert!(matches!(
            write_file(tmp.path(), Path::new("src"), "x"),
            Err(WorkdirError::NotFound)
        ));
        assert!(matches!(
            write_file(tmp.path(), Path::new("missing.txt"), "x"),
            Err(WorkdirError::NotFound)
        ));
        assert!(!tmp.path().join("missing.txt").exists());
        let outside = tempfile::tempdir().expect("out");
        let leak = tmp.path().join("leak");
        symlink(outside.path(), &leak).expect("symlink");
        fs::write(outside.path().join("secret.txt"), "keep\n").expect("secret");
        assert!(matches!(
            write_file(tmp.path(), Path::new("leak/secret.txt"), "nope\n"),
            Err(WorkdirError::Outside | WorkdirError::GitDir | WorkdirError::NotFound)
        ));
        assert_eq!(
            fs::read_to_string(outside.path().join("secret.txt")).expect("kept"),
            "keep\n"
        );
    }

    #[test]
    fn t12_write_file_has_no_git2_type() {
        const SRC: &str = include_str!("workdir.rs");
        let write_at = SRC.find("pub fn write_file").expect("write_file");
        let write_rest = &SRC[write_at..];
        let write_end = write_rest.find("#[cfg(test)]").expect("tests");
        let write_body = &write_rest[..write_end];
        assert!(!write_body.contains("git2"));
        assert!(!write_body.contains("Command"));
        let load_at = SRC.find("pub fn load_file").expect("load_file");
        let load_sig = &SRC[load_at..load_at + 80];
        assert!(!load_sig.contains("git2"));
        let write_sig = &SRC[write_at..write_at + 80];
        assert!(!write_sig.contains("git2"));
    }

    #[test]
    fn t20_write_file_is_local_bytes() {
        let tmp = tree();
        write_file(tmp.path(), Path::new("src/main.rs"), "fn main() { 1 }\n").expect("write");
        assert_eq!(
            fs::read_to_string(tmp.path().join("src/main.rs")).expect("read"),
            "fn main() { 1 }\n"
        );
        assert!(matches!(
            write_file(tmp.path(), Path::new(".git/HEAD"), "x"),
            Err(WorkdirError::GitDir)
        ));
        const SRC: &str = include_str!("workdir.rs");
        let start = SRC.find("pub fn write_file").expect("write_file");
        let rest = &SRC[start..];
        let end = rest.find("#[cfg(test)]").expect("tests");
        let body = &rest[..end];
        assert!(!body.contains("git2"));
        assert!(!body.contains("Command"));
        assert!(!body.contains("hook"));
        assert!(!body.contains("smudge"));
        assert!(!body.contains("clean"));
    }

    #[test]
    fn t1_repo_pane_slots_have_no_history_switcher() {
        assert_eq!(
            repo_pane_slots(RepoTab::Repository),
            &[RepoSlot::Tabs, RepoSlot::TreeActions, RepoSlot::Tree]
        );
        assert_eq!(
            repo_pane_slots(RepoTab::Commits),
            &[RepoSlot::Tabs, RepoSlot::CommitLists, RepoSlot::Composer]
        );
        assert_eq!(
            repo_pane_slots(RepoTab::History),
            &[RepoSlot::Tabs, RepoSlot::HistoryList]
        );
        assert!(!repo_pane_slots(RepoTab::Commits).contains(&RepoSlot::TreeActions));
        const WINDOW: &str = include_str!("../app/window.rs");
        let start = WINDOW
            .find("fn build_changes_pane")
            .expect("build_changes_pane");
        let rest = &WINDOW[start..];
        let end = rest.find("fn changes_section").unwrap_or(rest.len());
        let body = &rest[..end];
        assert!(!body.contains("add_top_bar(&to_github)"));
        assert!(!body.contains("add_bottom_bar(&to_history)"));
        assert!(body.contains("inner.add_named(&history_page"));
        assert!(
            !body.contains("add_bottom_bar(&composer)"),
            "composer stays in the GitHub tab body"
        );
    }

    #[test]
    fn t3_tabs_row_is_switcher_only() {
        assert!(tabs_row_is_switcher_only());
        const WINDOW: &str = include_str!("../app/window.rs");
        let start = WINDOW
            .find("fn build_changes_pane")
            .expect("build_changes_pane");
        let rest = &WINDOW[start..];
        let end = rest.find("fn changes_section").unwrap_or(rest.len());
        let body = &rest[..end];
        assert!(body.contains("tab_bar.append(&tabs)"));
        assert!(
            !body.contains("tab_bar.append(&tree_actions)"),
            "tree actions must not share the Files|GitHub|History row"
        );
        assert!(body.contains("files_page.append(&tree_actions)"));
        assert!(body.contains("commits_page.append(&composer)"));
        assert!(body.contains("tabs.append(&tab_history)"));
        assert!(body.contains("tabs.set_homogeneous(true)"));
        assert!(body.contains("workdir::TAB_FILES"));
        assert!(body.contains("workdir::TAB_GITHUB"));
        assert!(body.contains("workdir::TAB_HISTORY"));
    }

    #[test]
    fn t10_ctrl_up_down_accels_removed() {
        const MAIN: &str = include_str!("../main.rs");
        assert!(!MAIN.contains("win.sidebar-up"));
        assert!(!MAIN.contains("win.sidebar-down"));
        const CHROME: &str = include_str!("../app/chrome.rs");
        assert!(!CHROME.contains("<Ctrl>Up"));
        assert!(!CHROME.contains("<Ctrl>Down"));
        const WINDOW: &str = include_str!("../app/window.rs");
        assert!(!WINDOW.contains("sidebar_stack.add_named(&github_page"));
        assert!(!WINDOW.contains("add_named(&github_page"));
        assert!(!WINDOW.contains("lists_pane.add_top_bar(&to_github)"));
    }

    #[test]
    fn t4_tree_nav_len_is_file_count() {
        assert_eq!(tree_nav_len(0), 0);
        assert_eq!(tree_nav_len(3), 3);
    }

    #[test]
    fn t5_tree_context_button_is_right_click() {
        assert_eq!(tree_context_button(), 3);
        const WINDOW: &str = include_str!("../app/window.rs");
        assert!(WINDOW.contains("set_button(workdir::tree_context_button())"));
    }

    #[test]
    fn t6_tree_secondary_click_is_select_only() {
        assert_eq!(tree_secondary_click(), TreeSecondary::SelectOnly);
        const WINDOW: &str = include_str!("../app/window.rs");
        let start = WINDOW
            .find("fn show_tree_context")
            .expect("show_tree_context");
        let rest = &WINDOW[start..];
        let end = rest.find("\nfn ").unwrap_or(rest.len().min(1200));
        let body = &rest[..end];
        assert!(body.contains("select_tree_path"));
        assert!(body.contains("false"));
        assert!(!body.contains("tree_click("));
    }

    #[test]
    fn t7_tree_menu_items_file_has_copy_delete_empty_does_not() {
        let file = tree_menu_items(TreeMenuTarget::File);
        let folder = tree_menu_items(TreeMenuTarget::Folder);
        let empty = tree_menu_items(TreeMenuTarget::Empty);
        assert!(file.contains(&TreeMenuItem::Copy));
        assert!(file.contains(&TreeMenuItem::Delete));
        assert!(file.contains(&TreeMenuItem::Rename));
        assert!(folder.contains(&TreeMenuItem::Copy));
        assert!(folder.contains(&TreeMenuItem::Delete));
        assert!(folder.contains(&TreeMenuItem::Rename));
        assert!(!empty.contains(&TreeMenuItem::Copy));
        assert!(!empty.contains(&TreeMenuItem::Delete));
        assert!(!empty.contains(&TreeMenuItem::Rename));
        assert!(empty.contains(&TreeMenuItem::NewFile));
        assert!(empty.contains(&TreeMenuItem::Paste));
        assert_eq!(tree_menu_target(false, true), TreeMenuTarget::Empty);
        assert_eq!(tree_menu_target(true, true), TreeMenuTarget::Folder);
        assert_eq!(tree_menu_target(true, false), TreeMenuTarget::File);
    }

    #[test]
    fn t8_tree_menu_paste_sensitive_iff_clipboard() {
        assert!(tree_menu_paste_sensitive(true));
        assert!(!tree_menu_paste_sensitive(false));
    }

    #[test]
    fn t9_tree_menu_maps_to_existing_actions() {
        assert_eq!(
            tree_menu_action(TreeMenuItem::NewFile),
            TreeMenuAction::CreateFile
        );
        assert_eq!(
            tree_menu_action(TreeMenuItem::NewFolder),
            TreeMenuAction::CreateDir
        );
        assert_eq!(tree_menu_action(TreeMenuItem::Copy), TreeMenuAction::Copy);
        assert_eq!(tree_menu_action(TreeMenuItem::Paste), TreeMenuAction::Paste);
        assert_eq!(
            tree_menu_action(TreeMenuItem::Rename),
            TreeMenuAction::Rename
        );
        assert_eq!(
            tree_menu_action(TreeMenuItem::Delete),
            TreeMenuAction::Delete
        );
        const WINDOW: &str = include_str!("../app/window.rs");
        let start = WINDOW
            .find("fn handle_tree_menu")
            .expect("handle_tree_menu");
        let rest = &WINDOW[start..];
        let end = rest
            .find("fn tree_menu_model")
            .unwrap_or(rest.len().min(2500));
        let body = &rest[..end];
        assert!(body.contains("prompt_tree_create"));
        assert!(body.contains("tree_copy"));
        assert!(body.contains("tree_paste"));
        assert!(body.contains("prompt_tree_rename"));
        assert!(body.contains("confirm_tree_delete"));
        assert!(!body.contains("write_file"));
        assert!(!body.contains("git2"));
    }

    #[test]
    fn t10_tree_menu_is_not_a_write() {
        const SRC: &str = include_str!("workdir.rs");
        let start = SRC
            .find("pub fn tree_menu_action")
            .expect("tree_menu_action");
        let rest = &SRC[start..];
        let end = rest
            .find("/// Popover parent")
            .expect("menu host policy follows tree_menu_action");
        let body = &rest[..end];
        assert!(!body.contains("write_file"));
        assert!(!body.contains("fs::write"));
        assert!(!body.contains("git2"));
        assert!(!body.contains("hook"));
        let tmp = tree();
        assert!(matches!(
            create_file(tmp.path(), Path::new(".git"), "x"),
            Err(WorkdirError::GitDir)
        ));
        assert!(matches!(
            delete_path(tmp.path(), Path::new(".git/config")),
            Err(WorkdirError::GitDir)
        ));
    }

    #[test]
    fn t1_tree_menu_host_is_outside_scroll() {
        assert_eq!(tree_menu_host_kind(), TreeMenuHost::OutsideScroll);
    }

    #[test]
    fn t2_tree_menu_position_is_right() {
        assert_eq!(tree_menu_position(), TreeMenuSide::Right);
    }

    #[test]
    fn t3_show_tree_context_parents_outside_scroll() {
        const WINDOW: &str = include_str!("../app/window.rs");
        assert!(WINDOW.contains("insert_action_group(\"tree\""));
        assert!(WINDOW.contains("files_page"));
        assert!(WINDOW.contains("set_parent(&files_page)"));
        assert!(WINDOW.contains("set_autohide(workdir::tree_menu_autohide())"));
        let start = WINDOW
            .find("fn show_tree_context")
            .expect("show_tree_context");
        let rest = &WINDOW[start..];
        let end = rest
            .find("fn tree_menu_model")
            .unwrap_or(rest.len().min(2500));
        let body = &rest[..end];
        assert!(body.contains("ScrolledWindow"));
        assert!(body.contains("ancestor"));
        assert!(body.contains("set_menu_model"));
        assert!(body.contains("popup"));
        assert!(!body.contains("unparent"));
        assert!(!body.contains("set_parent(parent)"));
        assert!(!tree_menu_autohide());
        assert_eq!(tree_menu_action_name(TreeMenuItem::Copy), "tree.copy");
        assert!(tree_menu_action_name(TreeMenuItem::NewFile).starts_with("tree."));
    }

    #[test]
    fn t4_tree_nav_len_after_menu_host() {
        assert_eq!(tree_nav_len(0), 0);
        assert_eq!(tree_nav_len(3), 3);
    }

    #[test]
    fn t5_rename_path_changes_basename_and_jails() {
        let tmp = tree();
        let dest = rename_path(tmp.path(), Path::new("README.md"), "NOTES.md").expect("rename");
        assert_eq!(dest, PathBuf::from("NOTES.md"));
        assert!(!tmp.path().join("README.md").exists());
        assert_eq!(
            fs::read_to_string(tmp.path().join("NOTES.md")).expect("read"),
            "hi\n"
        );
        assert!(matches!(
            rename_path(tmp.path(), Path::new("NOTES.md"), ".git"),
            Err(WorkdirError::InvalidName)
        ));
        assert!(matches!(
            rename_path(tmp.path(), Path::new("NOTES.md"), ".."),
            Err(WorkdirError::InvalidName)
        ));
        fs::write(tmp.path().join("src/lib.rs"), "x").expect("exist");
        assert!(matches!(
            rename_path(tmp.path(), Path::new("src/main.rs"), "lib.rs"),
            Err(WorkdirError::Exists)
        ));
        assert!(matches!(
            rename_path(tmp.path(), Path::new(""), "x"),
            Err(WorkdirError::InvalidName)
        ));
    }

    #[test]
    fn t6_rename_path_has_no_git2() {
        const SRC: &str = include_str!("workdir.rs");
        let start = SRC.find("pub fn rename_path").expect("rename_path");
        let rest = &SRC[start..];
        let end = rest.find("pub fn retarget_rel").expect("retarget_rel");
        let body = &rest[..end];
        assert!(!body.contains("git2"));
        assert!(!body.contains("Command"));
        assert!(!body.contains("hook"));
        assert!(body.contains("fs::rename"));
    }

    #[test]
    fn t7_rename_is_on_file_menu_not_empty() {
        assert!(tree_menu_items(TreeMenuTarget::File).contains(&TreeMenuItem::Rename));
        assert!(!tree_menu_items(TreeMenuTarget::Empty).contains(&TreeMenuItem::Rename));
    }

    #[test]
    fn t8_f2_without_mods_is_rename() {
        assert_eq!(
            tree_edit_key(false, false, false, false, EditKey::F2),
            Some(TreeEdit::Rename)
        );
        assert_eq!(tree_edit_key(false, true, false, false, EditKey::F2), None);
        assert_eq!(tree_edit_key(true, false, false, false, EditKey::F2), None);
        assert_eq!(
            retarget_rel(Path::new("src/main.rs"), Path::new("src"), Path::new("lib")),
            PathBuf::from("lib/main.rs")
        );
        assert_eq!(
            retarget_rel(Path::new("README.md"), Path::new("src"), Path::new("lib")),
            PathBuf::from("README.md")
        );
    }

    #[test]
    fn t9_rename_is_jailed_write() {
        let tmp = tree();
        assert!(matches!(
            rename_path(tmp.path(), Path::new(".git/HEAD"), "x"),
            Err(WorkdirError::GitDir)
        ));
        assert!(tmp.path().join(".git").exists());
        const SRC: &str = include_str!("workdir.rs");
        let start = SRC.find("pub fn rename_path").expect("rename_path");
        let rest = &SRC[start..];
        let end = rest.find("pub fn retarget_rel").expect("retarget_rel");
        let body = &rest[..end];
        assert!(!body.contains("hook"));
        assert!(!body.contains("smudge"));
    }

    #[test]
    fn t10_ctrl_n_is_new_file_ctrl_shift_n_is_folder() {
        assert_eq!(
            tree_create_key(true, false, false, false, true),
            Some(TreeCreate::File)
        );
        assert_eq!(
            tree_create_key(true, true, false, false, true),
            Some(TreeCreate::Folder)
        );
        assert_eq!(tree_create_key(false, false, false, false, true), None);
        assert_eq!(tree_create_key(true, false, true, false, true), None);
    }

    #[test]
    fn t11_delete_without_ctrl_is_still_delete() {
        assert_eq!(
            tree_edit_key(false, false, false, false, EditKey::Delete),
            Some(TreeEdit::Delete)
        );
        assert_eq!(
            tree_edit_key(true, false, false, false, EditKey::Delete),
            None
        );
    }

    #[test]
    fn t12_new_window_is_not_ctrl_n() {
        const MAIN: &str = include_str!("../main.rs");
        assert!(MAIN.contains("win.tree-new-file"));
        assert!(MAIN.contains("<Control>n"));
        assert!(MAIN.contains("win.tree-new-folder"));
        assert!(!MAIN.contains("app.set_accels_for_action(\"app.new-window\""));
    }

    #[test]
    fn t13_shortcuts_overlay_lists_new_file_not_new_window() {
        const CHROME: &str = include_str!("../app/chrome.rs");
        assert!(CHROME.contains("New file"));
        assert!(CHROME.contains("<Ctrl>n"));
        assert!(CHROME.contains("New folder"));
        assert!(CHROME.contains("<Ctrl><Shift>n"));
        assert!(CHROME.contains("Rename"));
        let general_start = CHROME.find("title(\"General\")").expect("general");
        let general =
            &CHROME[general_start..CHROME.find("title(\"Commits\")").unwrap_or(CHROME.len())];
        assert!(!general.contains("New window"));
        assert!(!general.contains("<Ctrl>N"));
    }

    #[test]
    fn t1_tree_filter_whitespace_is_inactive() {
        assert!(!tree_filter_active(""));
        assert!(!tree_filter_active("   \t"));
        assert!(tree_filter_active("*.md"));
        assert!(tree_path_matches(Path::new("src/main.rs"), "   "));
    }

    #[test]
    fn t2_tree_filter_ordered_substrings() {
        assert!(tree_path_matches(Path::new("src/main.rs"), "src main"));
        assert!(!tree_path_matches(Path::new("src/main.rs"), "main src"));
        assert!(tree_path_matches(Path::new("src/main.rs"), "src"));
    }

    #[test]
    fn t3_tree_filter_glob_md() {
        assert!(tree_path_matches(Path::new("README.md"), "*.md"));
        assert!(tree_path_matches(Path::new("docs/a.md"), "*.md"));
        assert!(!tree_path_matches(Path::new("src/main.rs"), "*.md"));
        assert!(tree_path_matches(Path::new("src/main.rs"), "*.rs"));
    }

    #[test]
    fn t1_tree_filter_glob_prefix_md() {
        assert!(tree_path_matches(Path::new("README.md"), "*.m"));
        assert!(tree_path_matches(Path::new("docs/a.md"), "*.m"));
        assert!(tree_path_matches(Path::new("README.md"), "*.md"));
        assert!(!tree_path_matches(Path::new("src/main.rs"), "*.m"));
    }

    #[test]
    fn t2_tree_filter_glob_md_still_exact_enough() {
        assert!(tree_path_matches(Path::new("README.md"), "*.md"));
        assert!(!tree_path_matches(Path::new("src/main.rs"), "*.md"));
    }

    #[test]
    fn t3_tree_filter_glob_rs_not_md() {
        assert!(!tree_path_matches(Path::new("README.md"), "*.rs"));
        assert!(tree_path_matches(Path::new("src/main.rs"), "*.rs"));
    }

    #[test]
    fn t4_tree_filter_ordered_substrings_still_hold() {
        assert!(tree_path_matches(Path::new("src/main.rs"), "src main"));
        assert!(!tree_path_matches(Path::new("src/main.rs"), "main src"));
    }

    #[test]
    fn t4_tree_filter_readme_and_md() {
        assert!(tree_path_matches(
            Path::new("docs/README.md"),
            "readme *.md"
        ));
        assert!(!tree_path_matches(
            Path::new("docs/README.txt"),
            "readme *.md"
        ));
        assert!(!tree_path_matches(Path::new("src/main.rs"), "readme *.md"));
    }

    #[test]
    fn t5_tree_filter_case_insensitive() {
        assert!(tree_path_matches(Path::new("README.md"), "ReadMe"));
        assert!(tree_path_matches(Path::new("src/Main.rs"), "SRC *.RS"));
    }

    #[test]
    fn t6_tree_filter_keeps_ancestors_drops_empty() {
        let files = [
            PathBuf::from("README.md"),
            PathBuf::from("src/main.rs"),
            PathBuf::from("docs/guide.md"),
            PathBuf::from("empty/never.rs"),
        ];
        let mut open = HashSet::new();
        open.insert(PathBuf::from("docs"));
        let rows = filter_tree_rows(&files, "*.md", &open);
        assert!(rows
            .iter()
            .any(|row| row.node.rel == Path::new("README.md")));
        assert!(rows
            .iter()
            .any(|row| row.node.rel == Path::new("docs") && row.node.is_dir && row.expanded));
        assert!(rows
            .iter()
            .any(|row| row.node.rel == Path::new("docs/guide.md") && row.depth == 1));
        assert!(!rows.iter().any(|row| row.node.rel == Path::new("src")));
        assert!(!rows.iter().any(|row| row.node.rel == Path::new("empty")));
        assert!(!rows
            .iter()
            .any(|row| row.node.rel == Path::new("src/main.rs")));
        assert!(filter_tree_rows(&files, "   ", &HashSet::new()).is_empty());
    }

    #[test]
    fn t7_tree_filter_dirs_first() {
        let files = [
            PathBuf::from("zeta.txt"),
            PathBuf::from("alpha/a.rs"),
            PathBuf::from("beta/b.rs"),
        ];
        let mut open = HashSet::new();
        open.insert(PathBuf::from("alpha"));
        open.insert(PathBuf::from("beta"));
        let rows = filter_tree_rows(&files, "*", &open);
        assert!(rows[0].node.is_dir);
        assert_eq!(rows[0].node.name, "alpha");
        let names: Vec<&str> = rows.iter().map(|row| row.node.name.as_str()).collect();
        let alpha = names.iter().position(|n| *n == "alpha").expect("alpha");
        let beta = names.iter().position(|n| *n == "beta").expect("beta");
        let zeta = names.iter().position(|n| *n == "zeta.txt").expect("zeta");
        assert!(alpha < beta);
        assert!(beta < zeta);
        assert!(rows
            .iter()
            .any(|row| row.node.name == "zeta.txt" && !row.node.is_dir));
    }

    #[test]
    fn t8_list_all_files_skips_git_no_git2() {
        let tmp = tree();
        fs::create_dir_all(tmp.path().join("docs")).expect("docs");
        fs::write(tmp.path().join("docs/note.md"), "n\n").expect("note");
        fs::write(tmp.path().join(".git/HEAD"), "ref\n").expect("head");
        let files = list_all_files(tmp.path()).expect("list");
        assert!(files.iter().any(|p| p == Path::new("README.md")));
        assert!(files.iter().any(|p| p == Path::new("src/main.rs")));
        assert!(files.iter().any(|p| p == Path::new("docs/note.md")));
        assert!(files.iter().all(|p| !p.starts_with(".git")));
        assert!(files.iter().all(|p| p.file_name().is_some()));
        const SRC: &str = include_str!("workdir.rs");
        let start = SRC.find("pub fn list_all_files").expect("list_all_files");
        let rest = &SRC[start..];
        let end = rest.find("pub fn filter_tree_rows").unwrap_or(400);
        let body = &rest[..end];
        assert!(!body.contains("git2"));
        assert!(!body.contains("Command"));
    }

    #[test]
    fn t9_tree_filter_entry_is_left_of_icons() {
        const WINDOW: &str = include_str!("../app/window.rs");
        let start = WINDOW.find("let tree_filter").expect("tree_filter");
        let chunk = &WINDOW[start..WINDOW.find("let tab_bar").unwrap_or(start + 1200)];
        let filter_at = chunk
            .find("tree_actions.append(&tree_filter)")
            .expect("filter pack");
        let icons_at = chunk
            .find("tree_actions.append(&tree_icons)")
            .expect("icons pack");
        assert!(filter_at < icons_at);
        assert!(chunk.contains("tree_icons.append(&new_file)"));
        assert!(chunk.contains("tree_icons.append(&new_folder)"));
        assert!(chunk.contains("tree_icons.append(&delete_file)"));
    }

    #[test]
    fn t10_sidebar_keys_proceed_in_tree_filter() {
        const WINDOW: &str = include_str!("../app/window.rs");
        let start = WINDOW
            .find("fn handle_sidebar_key")
            .expect("handle_sidebar_key");
        let rest = &WINDOW[start..];
        let end = rest.find("fn handle_changes_sidebar_key").unwrap_or(1600);
        let body = &rest[..end];
        assert!(body.contains("repo-tree-filter"));
    }

    #[test]
    fn t11_refresh_tree_filters_from_index() {
        const WINDOW: &str = include_str!("../app/window.rs");
        assert!(WINDOW.contains("fn apply_tree_rows"));
        let start = WINDOW.find("fn apply_tree_rows").expect("apply_tree_rows");
        let rest = &WINDOW[start..];
        let end = rest.find("fn fill_tree_rows").unwrap_or(1600);
        let body = &rest[..end];
        assert!(body.contains("tree_index"));
        assert!(body.contains("list_all_files"));
        assert!(body.contains("filter_tree_rows"));
        assert!(WINDOW.contains("tree_filter.connect_changed"));
    }

    #[test]
    fn t12_tree_filter_does_not_steal_ctrl_f() {
        const CHROME: &str = include_str!("../app/chrome.rs");
        assert!(CHROME.contains("Find"));
        assert!(CHROME.contains("<Ctrl>f"));
        let tree_start = CHROME.find("title(\"Files\")").expect("tree group");
        let tree = &CHROME[tree_start..CHROME.find("title(\"History\")").unwrap_or(CHROME.len())];
        assert!(!tree.contains("Filter files"));
        assert!(!tree.contains("<Ctrl><Shift>f"));
    }

    #[test]
    fn t5_tree_filter_collapsed_hides_nested() {
        let files = [
            PathBuf::from("README.md"),
            PathBuf::from("src/main.rs"),
            PathBuf::from("docs/guide.md"),
            PathBuf::from("empty/never.rs"),
        ];
        let rows = filter_tree_rows(&files, "*.md", &HashSet::new());
        assert!(rows
            .iter()
            .any(|row| row.node.rel == Path::new("README.md")));
        assert!(rows
            .iter()
            .any(|row| { row.node.rel == Path::new("docs") && row.node.is_dir && !row.expanded }));
        assert!(!rows
            .iter()
            .any(|row| row.node.rel == Path::new("docs/guide.md")));
        assert!(!rows.iter().any(|row| row.node.rel == Path::new("src")));
        assert!(!rows.iter().any(|row| row.node.rel == Path::new("empty")));
    }

    #[test]
    fn t6_tree_filter_expanded_shows_nested() {
        let files = [
            PathBuf::from("README.md"),
            PathBuf::from("docs/guide.md"),
            PathBuf::from("src/main.rs"),
        ];
        let mut open = HashSet::new();
        open.insert(PathBuf::from("docs"));
        let rows = filter_tree_rows(&files, "*.md", &open);
        assert!(rows
            .iter()
            .any(|row| row.node.rel == Path::new("docs") && row.expanded));
        assert!(rows
            .iter()
            .any(|row| row.node.rel == Path::new("docs/guide.md") && row.depth == 1));
    }

    #[test]
    fn t7_tree_menu_includes_expand_collapse_all() {
        for target in [
            TreeMenuTarget::File,
            TreeMenuTarget::Folder,
            TreeMenuTarget::Empty,
        ] {
            let items = tree_menu_items(target);
            assert!(items.contains(&TreeMenuItem::ExpandAll), "{target:?}");
            assert!(items.contains(&TreeMenuItem::CollapseAll), "{target:?}");
        }
    }

    #[test]
    fn t8_tree_menu_expand_collapse_action_names() {
        assert_eq!(
            tree_menu_action_name(TreeMenuItem::ExpandAll),
            "tree.expand-all"
        );
        assert_eq!(
            tree_menu_action_name(TreeMenuItem::CollapseAll),
            "tree.collapse-all"
        );
        assert_eq!(
            tree_menu_action(TreeMenuItem::ExpandAll),
            TreeMenuAction::ExpandAll
        );
        assert_eq!(
            tree_menu_action(TreeMenuItem::CollapseAll),
            TreeMenuAction::CollapseAll
        );
    }

    #[test]
    fn t9_apply_tree_rows_passes_expanded() {
        const WINDOW: &str = include_str!("../app/window.rs");
        let start = WINDOW.find("fn apply_tree_rows").expect("apply_tree_rows");
        let rest = &WINDOW[start..];
        let end = rest.find("fn fill_tree_rows").unwrap_or(1600);
        let body = &rest[..end];
        assert!(body.contains("filter_tree_rows"));
        assert!(body.contains("&reload.changes.expanded.borrow()"));
    }

    #[test]
    fn t10_wire_tree_context_menu_expand_collapse() {
        const WINDOW: &str = include_str!("../app/window.rs");
        let start = WINDOW
            .find("fn wire_tree_context_menu")
            .expect("wire_tree_context_menu");
        let rest = &WINDOW[start..];
        let end = rest.find("fn handle_tree_menu").unwrap_or(1600);
        let body = &rest[..end];
        assert!(body.contains("expand-all"));
        assert!(body.contains("collapse-all"));
        let expand_at = WINDOW.find("fn tree_expand_all").expect("tree_expand_all");
        let collapse_at = WINDOW
            .find("fn tree_collapse_all")
            .expect("tree_collapse_all");
        let expand = &WINDOW[expand_at..collapse_at];
        assert!(expand.contains("apply_tree_rows"));
        assert!(!expand.contains("refresh_tree"));
        let collapse = &WINDOW[collapse_at..collapse_at + 400];
        assert!(collapse.contains("apply_tree_rows"));
        assert!(collapse.contains("expanded.borrow_mut().clear()"));
    }
}
