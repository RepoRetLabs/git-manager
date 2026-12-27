//! sidebar helpers for the window shell.

use std::path::Path;

use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::glib::prelude::StaticType;
use gtk::prelude::{
    AdjustmentExt, ButtonExt, Cast, EditableExt, EventControllerExt, GestureSingleExt, RootExt,
    WidgetExt,
};

use super::*;
use crate::editor;
use crate::git::{self};
use crate::github::{self};
use crate::pane::{self};
use crate::workdir;

pub(crate) const SIDEBAR_MIN: f64 = 240.0;
/// Same outer width as the Center preview (`REPO_CARD_PANEL_WIDTH`).
pub(crate) const SIDEBAR_MAX: f64 = super::repo_card::REPO_CARD_PANEL_WIDTH as f64;
pub(crate) const SIDEBAR_FRACTION: f64 = 0.27;
pub(crate) const SIDEBAR_ROW_PX: i32 = 36;
pub(crate) const SIDEBAR_PAGE_FALLBACK: i32 = 8;

use super::session::{HistoryCursor, HistoryReload};
/// History and Changes share one width.
#[must_use]
pub(crate) fn sidebar_width_preset(_mode: git::SidebarMode) -> (f64, f64, f64) {
    (SIDEBAR_MIN, SIDEBAR_MAX, SIDEBAR_FRACTION)
}

/// Stack slide for a user-initiated sidebar switch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SidebarSlide {
    Up,
    Down,
    None,
}

/// One step toward GitHub (Up) or History (Down).
#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SidebarDir {
    Up,
    Down,
}

/// Why `apply_sidebar_mode` ran. Only a click animates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SidebarModeReason {
    UserClick,
    OpenRepo,
    Unload,
    Programmatic,
}

#[must_use]
pub(crate) fn sidebar_slide(from: git::SidebarMode, to: git::SidebarMode) -> SidebarSlide {
    match (from, to) {
        (git::SidebarMode::GitHub, git::SidebarMode::Changes)
        | (git::SidebarMode::Changes, git::SidebarMode::History) => SidebarSlide::Up,
        (git::SidebarMode::Changes, git::SidebarMode::GitHub)
        | (git::SidebarMode::History, git::SidebarMode::Changes) => SidebarSlide::Down,
        _ => SidebarSlide::None,
    }
}

#[cfg(test)]
#[must_use]
pub(crate) fn sidebar_neighbor(
    mode: git::SidebarMode,
    dir: SidebarDir,
) -> Option<git::SidebarMode> {
    match (mode, dir) {
        (git::SidebarMode::GitHub, SidebarDir::Down) => Some(git::SidebarMode::Changes),
        (git::SidebarMode::Changes, SidebarDir::Up) => Some(git::SidebarMode::GitHub),
        (git::SidebarMode::Changes, SidebarDir::Down) => Some(git::SidebarMode::History),
        (git::SidebarMode::History, SidebarDir::Up) => Some(git::SidebarMode::Changes),
        _ => None,
    }
}

#[cfg(test)]
#[must_use]
pub(crate) fn sidebar_step(mode: git::SidebarMode, dir: SidebarDir) -> git::SidebarMode {
    sidebar_neighbor(mode, dir).unwrap_or(mode)
}

#[cfg(test)]
#[must_use]
pub(crate) fn sidebar_content_child(mode: git::SidebarMode) -> &'static str {
    match mode {
        git::SidebarMode::GitHub => "github",
        git::SidebarMode::Changes | git::SidebarMode::History => "preview",
    }
}

#[cfg(test)]
#[must_use]
pub(crate) fn sidebar_stack_child(mode: git::SidebarMode) -> &'static str {
    match mode {
        git::SidebarMode::GitHub => "changes",
        git::SidebarMode::Changes | git::SidebarMode::History => "changes",
    }
}

#[must_use]
pub(crate) fn sidebar_mode_animates(reason: SidebarModeReason) -> bool {
    matches!(reason, SidebarModeReason::UserClick)
}

/// Live refresh does not change the left tab. Keep Files / GitHub / History
/// as the user left them (or Files on first open).
#[must_use]
pub(crate) fn sidebar_live_target(
    _current: git::SidebarMode,
    _has_work: bool,
    _inspecting: bool,
) -> Option<git::SidebarMode> {
    None
}

#[must_use]
pub(crate) fn sidebar_is_inspecting_state(
    history_file: bool,
    changes_file: bool,
    commit_expanded: bool,
    history_cursor: bool,
) -> bool {
    history_file || changes_file || commit_expanded || history_cursor
}

pub(crate) fn sidebar_is_inspecting(reload: &HistoryReload) -> bool {
    sidebar_is_inspecting_state(
        reload.selected_file.borrow().is_some(),
        reload.changes.current.borrow().is_some(),
        reload.history_open.get().is_some(),
        reload.history_cursor.get().is_some() || reload.history_nav_fresh.get(),
    )
}

pub(crate) fn sync_changes_pending_dot(reload: &HistoryReload, has_work: bool) {
    reload.changes_pending.set_visible(has_work);
}

pub(crate) fn maybe_live_sidebar_switch(reload: &HistoryReload) {
    let has_work = reload
        .changes
        .last
        .borrow()
        .as_ref()
        .is_some_and(|status| !status.is_clean());
    let Some(target) = sidebar_live_target(
        reload.sidebar_mode.get(),
        has_work,
        sidebar_is_inspecting(reload),
    ) else {
        return;
    };
    apply_sidebar_mode(reload, target, SidebarModeReason::Programmatic);
}

#[must_use]
pub(crate) fn sidebar_stack_transition(slide: SidebarSlide) -> gtk::StackTransitionType {
    match slide {
        SidebarSlide::Up => gtk::StackTransitionType::SlideUp,
        SidebarSlide::Down => gtk::StackTransitionType::SlideDown,
        SidebarSlide::None => gtk::StackTransitionType::None,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SidebarKey {
    Prev,
    Next,
    PagePrev,
    PageNext,
    First,
    Last,
    Expand,
    Collapse,
    Activate,
    Escape,
    Stage,
    Unstage,
}

#[must_use]
pub(crate) fn sidebar_key(
    key: gtk::gdk::Key,
    mods: gtk::gdk::ModifierType,
    in_composer: bool,
) -> Option<SidebarKey> {
    if in_composer {
        return None;
    }
    if mods.intersects(
        gtk::gdk::ModifierType::CONTROL_MASK
            | gtk::gdk::ModifierType::ALT_MASK
            | gtk::gdk::ModifierType::SUPER_MASK,
    ) {
        return None;
    }
    let shift = mods.contains(gtk::gdk::ModifierType::SHIFT_MASK);
    match key {
        gtk::gdk::Key::Up | gtk::gdk::Key::KP_Up | gtk::gdk::Key::uparrow => Some(SidebarKey::Prev),
        gtk::gdk::Key::Down | gtk::gdk::Key::KP_Down | gtk::gdk::Key::downarrow => {
            Some(SidebarKey::Next)
        }
        gtk::gdk::Key::Page_Up | gtk::gdk::Key::KP_Page_Up => Some(SidebarKey::PagePrev),
        gtk::gdk::Key::Page_Down | gtk::gdk::Key::KP_Page_Down => Some(SidebarKey::PageNext),
        gtk::gdk::Key::Home | gtk::gdk::Key::KP_Home => Some(SidebarKey::First),
        gtk::gdk::Key::End | gtk::gdk::Key::KP_End => Some(SidebarKey::Last),
        gtk::gdk::Key::Right | gtk::gdk::Key::KP_Right | gtk::gdk::Key::rightarrow => {
            Some(SidebarKey::Expand)
        }
        gtk::gdk::Key::Left | gtk::gdk::Key::KP_Left | gtk::gdk::Key::leftarrow => {
            Some(SidebarKey::Collapse)
        }
        gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter => Some(SidebarKey::Activate),
        gtk::gdk::Key::plus | gtk::gdk::Key::KP_Add => Some(SidebarKey::Stage),
        gtk::gdk::Key::equal if shift => Some(SidebarKey::Stage),
        gtk::gdk::Key::minus | gtk::gdk::Key::KP_Subtract => Some(SidebarKey::Unstage),
        gtk::gdk::Key::Escape => Some(SidebarKey::Escape),
        _ => None,
    }
}

/// Keys that assign the open conflict, in button order.
/// 1 Local, 2 Newest, 3 Oldest, 4 Pull. Ctrl+H toggles Hunk selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConflictAssign {
    Local,
    Newest,
    Oldest,
    Pull,
    Hunk,
}

#[must_use]
pub(crate) fn conflict_assign_from_key(
    key: gtk::gdk::Key,
    mods: gtk::gdk::ModifierType,
) -> Option<ConflictAssign> {
    if mods.intersects(
        gtk::gdk::ModifierType::ALT_MASK
            | gtk::gdk::ModifierType::SUPER_MASK
            | gtk::gdk::ModifierType::SHIFT_MASK,
    ) {
        return None;
    }
    let ctrl = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK);
    if ctrl {
        return match key {
            gtk::gdk::Key::h | gtk::gdk::Key::H => Some(ConflictAssign::Hunk),
            _ => None,
        };
    }
    match key {
        gtk::gdk::Key::_1 | gtk::gdk::Key::KP_1 => Some(ConflictAssign::Local),
        gtk::gdk::Key::_2 | gtk::gdk::Key::KP_2 => Some(ConflictAssign::Newest),
        gtk::gdk::Key::_3 | gtk::gdk::Key::KP_3 => Some(ConflictAssign::Oldest),
        gtk::gdk::Key::_4 | gtk::gdk::Key::KP_4 => Some(ConflictAssign::Pull),
        _ => None,
    }
}

/// Left or Right while Hunk selection is on. `None` when a modifier is held.
#[must_use]
pub(crate) fn conflict_hunk_arrow(key: gtk::gdk::Key, mods: gtk::gdk::ModifierType) -> Option<i32> {
    if mods.intersects(
        gtk::gdk::ModifierType::CONTROL_MASK
            | gtk::gdk::ModifierType::ALT_MASK
            | gtk::gdk::ModifierType::SUPER_MASK
            | gtk::gdk::ModifierType::SHIFT_MASK,
    ) {
        return None;
    }
    match key {
        gtk::gdk::Key::Left | gtk::gdk::Key::KP_Left | gtk::gdk::Key::leftarrow => Some(-1),
        gtk::gdk::Key::Right | gtk::gdk::Key::KP_Right | gtk::gdk::Key::rightarrow => Some(1),
        _ => None,
    }
}

/// Up or Down while a conflict compare is open. `None` when a modifier is held.
#[must_use]
pub(crate) fn conflict_file_arrow(key: gtk::gdk::Key, mods: gtk::gdk::ModifierType) -> Option<i32> {
    if mods.intersects(
        gtk::gdk::ModifierType::CONTROL_MASK
            | gtk::gdk::ModifierType::ALT_MASK
            | gtk::gdk::ModifierType::SUPER_MASK
            | gtk::gdk::ModifierType::SHIFT_MASK,
    ) {
        return None;
    }
    match key {
        gtk::gdk::Key::Up | gtk::gdk::Key::KP_Up | gtk::gdk::Key::uparrow => Some(-1),
        gtk::gdk::Key::Down | gtk::gdk::Key::KP_Down | gtk::gdk::Key::downarrow => Some(1),
        _ => None,
    }
}

/// Step through a list. After Escape, `selected` is None and `cursor` is the
/// last place — arrows continue from there instead of jumping to the ends.
#[must_use]
pub(crate) fn list_nav_index(
    len: usize,
    selected: Option<usize>,
    cursor: Option<usize>,
    delta: i32,
) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let last = (len - 1) as i32;
    let from = match selected.or(cursor) {
        Some(i) => i as i32,
        None if delta > 0 => -1,
        None => last + 1,
    };
    Some((from + delta).clamp(0, last) as usize)
}

/// History nav: index 0 is the Changes button. With nothing selected, Down
/// starts at the first commit instead of landing on that button.
#[must_use]
pub(crate) fn history_step(
    len: usize,
    selected: Option<usize>,
    cursor: Option<usize>,
    delta: i32,
) -> Option<usize> {
    list_nav_index(len, selected, cursor, delta)
}

/// First list row. `switcher_at_start` is History (Changes button is index 0).
#[must_use]
pub(crate) fn list_nav_home(len: usize, switcher_at_start: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    if switcher_at_start && len > 1 {
        Some(1)
    } else {
        Some(0)
    }
}

/// Last list row. `switcher_at_end` is Changes (History button is last).
#[must_use]
pub(crate) fn list_nav_end(len: usize, switcher_at_end: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let last = len - 1;
    if switcher_at_end && last > 0 {
        Some(last - 1)
    } else {
        Some(last)
    }
}

#[must_use]
pub(crate) fn sidebar_page_step(view_height: i32, row_height: i32) -> i32 {
    let row = row_height.max(1);
    if view_height < row {
        SIDEBAR_PAGE_FALLBACK
    } else {
        (view_height / row).max(1)
    }
}

#[must_use]
pub(crate) fn sidebar_row_height(allocated: i32) -> i32 {
    if (24..=56).contains(&allocated) {
        allocated
    } else {
        SIDEBAR_ROW_PX
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum HistoryEscape {
    DeselectFile,
    Collapse,
}

/// Escape and Left step out one level: file, then expanded commit.
#[must_use]
pub(crate) fn history_escape_kind(file_selected: bool, expanded: bool) -> Option<HistoryEscape> {
    if file_selected {
        Some(HistoryEscape::DeselectFile)
    } else if expanded {
        Some(HistoryEscape::Collapse)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum HistoryDrill {
    Expand,
    FirstFile,
    SelectFile,
}

/// Right and Enter step in: expand, then first file; Enter also re-selects.
#[must_use]
pub(crate) fn history_right_kind(
    on_file: bool,
    expanded: bool,
    file_count: usize,
) -> Option<HistoryDrill> {
    if on_file {
        None
    } else if !expanded {
        Some(HistoryDrill::Expand)
    } else if file_count > 0 {
        Some(HistoryDrill::FirstFile)
    } else {
        None
    }
}

#[must_use]
pub(crate) fn history_activate_kind(
    on_file: bool,
    expanded: bool,
    file_count: usize,
) -> Option<HistoryDrill> {
    if on_file {
        Some(HistoryDrill::SelectFile)
    } else {
        history_right_kind(false, expanded, file_count)
    }
}

#[must_use]
pub(crate) fn changes_nav_len(file_count: usize) -> usize {
    file_count
}

#[must_use]
pub(crate) fn changes_step(
    len: usize,
    selected: Option<usize>,
    cursor: Option<usize>,
    delta: i32,
) -> Option<usize> {
    list_nav_index(len, selected, cursor, delta)
}

#[cfg(test)]
#[must_use]
pub(crate) fn history_nav_len(row_count: usize) -> usize {
    row_count
}

#[cfg(test)]
#[must_use]
pub(crate) fn history_nav_items_from(expanded: &[bool], files: &[usize]) -> Vec<HistoryCursor> {
    let mut out = Vec::new();
    for (i, (is_open, n)) in expanded.iter().zip(files.iter()).enumerate() {
        out.push(HistoryCursor {
            commit: i,
            file: None,
        });
        if *is_open {
            for f in 0..*n {
                out.push(HistoryCursor {
                    commit: i,
                    file: Some(f),
                });
            }
        }
    }
    out
}

#[must_use]
pub(crate) fn history_flat_len(stored_len: usize, open: Option<usize>, files: usize) -> usize {
    stored_len.saturating_add(if open.is_some() { files } else { 0 })
}

#[must_use]
pub(crate) fn history_flat_index(
    stored_len: usize,
    open: Option<usize>,
    files: usize,
    cursor: HistoryCursor,
) -> Option<usize> {
    if cursor.commit >= stored_len {
        return None;
    }
    let extra = match open {
        Some(o) if o < cursor.commit => files,
        _ => 0,
    };
    let base = cursor.commit.saturating_add(extra);
    match cursor.file {
        None => Some(base),
        Some(file) if open == Some(cursor.commit) && file < files => Some(base + 1 + file),
        Some(_) => Some(base),
    }
}

#[must_use]
pub(crate) fn history_cursor_at(
    stored_len: usize,
    open: Option<usize>,
    files: usize,
    flat: usize,
) -> Option<HistoryCursor> {
    let len = history_flat_len(stored_len, open, files);
    if stored_len == 0 || flat >= len {
        return None;
    }
    match open {
        Some(o) if o < stored_len => {
            if flat < o {
                Some(HistoryCursor {
                    commit: flat,
                    file: None,
                })
            } else if flat == o {
                Some(HistoryCursor {
                    commit: o,
                    file: None,
                })
            } else if flat <= o + files {
                Some(HistoryCursor {
                    commit: o,
                    file: Some(flat - o - 1),
                })
            } else {
                Some(HistoryCursor {
                    commit: flat - files,
                    file: None,
                })
            }
        }
        _ => Some(HistoryCursor {
            commit: flat,
            file: None,
        }),
    }
}

#[must_use]
pub(crate) fn history_cursor_step(
    stored_len: usize,
    open: Option<usize>,
    files: usize,
    selected: Option<HistoryCursor>,
    cursor: Option<HistoryCursor>,
    delta: i32,
) -> Option<HistoryCursor> {
    let len = history_flat_len(stored_len, open, files);
    let selected_i = selected.and_then(|cur| history_flat_index(stored_len, open, files, cur));
    let cursor_i = cursor.and_then(|cur| history_flat_index(stored_len, open, files, cur));
    let next = history_step(len, selected_i, cursor_i, delta)?;
    history_cursor_at(stored_len, open, files, next)
}

fn history_nav_open_files(reload: &HistoryReload) -> (usize, Option<usize>, usize) {
    let stored_len = reload.stored.borrow().len();
    let open = reload
        .history_open
        .get()
        .filter(|index| *index < stored_len);
    let files = open
        .and_then(|index| history_expander_at(reload, index))
        .map(|row| expander_file_rows(&row).len())
        .unwrap_or(0);
    (stored_len, open, files)
}

pub(crate) fn changes_files_active(reload: &HistoryReload) -> bool {
    reload.opened_repo.borrow().is_some() && reload.sidebar_mode.get() == git::SidebarMode::Changes
}

pub(crate) fn history_nav_active(reload: &HistoryReload) -> bool {
    reload.opened_repo.borrow().is_some() && reload.sidebar_mode.get() == git::SidebarMode::History
}

pub(crate) fn sync_changes_file_actions(reload: &HistoryReload) {
    let on = commits_files_active(reload);
    reload.stage_all_action.set_enabled(on);
    reload.unstage_all_action.set_enabled(on);
}

pub(crate) fn commits_files_active(reload: &HistoryReload) -> bool {
    changes_files_active(reload) && reload.changes.tab.get() == workdir::RepoTab::Commits
}

pub(crate) fn tree_files_active(reload: &HistoryReload) -> bool {
    changes_files_active(reload) && reload.changes.tab.get() == workdir::RepoTab::Repository
}

/// Move to another conflict file. `false` when that list is hidden or empty.
pub(crate) fn navigate_conflict_file(reload: &HistoryReload, delta: i32) -> bool {
    if !reload.changes.conflicts_wrap.get_visible() {
        return false;
    }
    let paths: Vec<String> = reload
        .changes
        .change_rows
        .borrow()
        .conflicts
        .iter()
        .map(|row| row.path.clone())
        .collect();
    if paths.is_empty() {
        return false;
    }
    let selected = reload
        .conflicts
        .current
        .borrow()
        .as_ref()
        .and_then(|path| paths.iter().position(|item| item == path));
    let Some(next) = list_nav_index(paths.len(), selected, selected, delta) else {
        return false;
    };
    let path = paths[next].clone();
    show_conflict_file(reload, &path);
    if let Some(row) = reveal_conflict_row(reload, &path) {
        row.grab_focus();
    }
    true
}

fn focus_blocks_conflict_keys(widget: &gtk::Widget) -> bool {
    widget_has_css_ancestor(widget, "changes-composer")
        || widget_has_css_ancestor(widget, "conflict-result")
}

fn apply_conflict_assign(reload: &HistoryReload, assign: ConflictAssign) {
    let parent = reload.preview.use_local.upcast_ref::<gtk::Widget>();
    match assign {
        ConflictAssign::Local => {
            apply_conflict_region_choice(reload, git::ConflictRegionChoice::Local, parent);
        }
        ConflictAssign::Pull => {
            apply_conflict_region_choice(reload, git::ConflictRegionChoice::Pull, parent);
        }
        ConflictAssign::Newest => apply_both_merge_order(reload, true, parent),
        ConflictAssign::Oldest => apply_both_merge_order(reload, false, parent),
        ConflictAssign::Hunk => {
            let button = &reload.preview.conflict_hunk;
            if button.is_visible() && button.is_sensitive() {
                button.set_active(!button.is_active());
            }
        }
    }
}

pub(crate) fn changes_nav_items(reload: &HistoryReload) -> Vec<(String, git::StatusSide)> {
    let show_unstaged = reload.changes.unstaged_wrap.get_visible();
    let show_staged = reload.changes.staged_wrap.get_visible();
    let models = reload.changes.change_rows.borrow();
    let mut items = Vec::new();
    if show_unstaged {
        for row in &models.unstaged {
            items.push((row.path.clone(), git::StatusSide::Unstaged));
        }
    }
    if show_staged {
        for row in &models.staged {
            items.push((row.path.clone(), git::StatusSide::Staged));
        }
    }
    items
}

/// One text-field check for typeahead and for yielding the window capture.
fn node_is_text_field(widget: &gtk::Widget) -> bool {
    if let Some(entry) = widget.downcast_ref::<gtk::SearchEntry>() {
        return entry.is_editable();
    }
    if let Some(entry) = widget.downcast_ref::<gtk::Entry>() {
        return entry.is_editable();
    }
    if let Some(text) = widget.downcast_ref::<gtk::Text>() {
        return text.is_editable();
    }
    if let Some(view) = widget.downcast_ref::<gtk::TextView>() {
        return view.is_editable();
    }
    false
}

fn focus_is_text_input(widget: &gtk::Widget) -> bool {
    let mut current = Some(widget.clone());
    while let Some(node) = current {
        if node_is_text_field(&node) {
            return true;
        }
        current = node.parent();
    }
    false
}

/// The window captures keys before a dialog sees them. Yield for a dialog or a
/// text field. Find, the file filter, and the editor keep the path below, so
/// Escape there still closes Find and still returns from the editor.
#[must_use]
pub(crate) fn sidebar_capture_yields(in_dialog: bool, editable_text: bool) -> bool {
    in_dialog || editable_text
}

/// Areas that keep their own keys. Enter, yield, and proceed share this list.
const FOCUS_AREAS: &[&str] = &[
    "repo-find",
    "repo-data-find",
    "repo-tree-filter",
    "repo-editor",
    "changes-composer",
    "history-branch",
    "picker-dropdown",
    "tools-session-list",
    "change-github-about",
];

fn focus_in_area(widget: &gtk::Widget) -> bool {
    FOCUS_AREAS
        .iter()
        .any(|class| widget_has_css_ancestor(widget, class))
}

fn sidebar_text_keeps_policy(widget: &gtk::Widget) -> bool {
    focus_in_area(widget) || focus_is_tools_widget(widget)
}

fn focus_is_yielded_text(widget: &gtk::Widget) -> bool {
    if sidebar_text_keeps_policy(widget) {
        return false;
    }
    focus_is_text_input(widget)
}

/// A click here takes keys from the Tools terminal. The widget is held weakly
/// so the controller does not keep the preview, left pane, or toolbar alive.
pub(crate) fn bind_click_leaves_terminal(host: &gtk::Widget) {
    let weak = host.downgrade();
    let click = gtk::GestureClick::new();
    click.set_exclusive(false);
    click.set_propagation_phase(gtk::PropagationPhase::Bubble);
    click.connect_pressed(move |gesture, _, x, y| {
        if let Some(host) = weak.upgrade() {
            click_leaves_terminal(&host, x, y);
        }
        let _ = gesture.set_state(gtk::EventSequenceState::Denied);
    });
    host.add_controller(click);
}

fn click_leaves_terminal(host: &gtk::Widget, x: f64, y: f64) {
    let Some(root) = host.root() else {
        return;
    };
    let Some(focus) = root.focus() else {
        return;
    };
    if !focus_is_tools_terminal(&focus) {
        return;
    }
    let target = host
        .pick(x, y, gtk::PickFlags::DEFAULT)
        .unwrap_or_else(|| host.clone());
    if focus_is_tools_terminal(&target) {
        return;
    }
    focus_clicked(&target, host);
}

fn focus_clicked(target: &gtk::Widget, host: &gtk::Widget) {
    let mut current = Some(target.clone());
    while let Some(widget) = current {
        if widget.can_focus() && widget.grab_focus() {
            return;
        }
        if widget == *host {
            break;
        }
        current = widget.parent();
    }
    host.set_can_focus(true);
    let _ = host.grab_focus();
}

/// M measures an open image. A text field, the find bar, and Tools keep the key.
fn measure_key_reaches_image(widget: &gtk::Widget) -> bool {
    if focus_is_text_input(widget)
        || focus_is_tools_terminal(widget)
        || focus_is_tools_widget(widget)
    {
        return false;
    }
    const TYPING: &[&str] = &[
        "repo-find",
        "repo-data-find",
        "repo-tree-filter",
        "changes-composer",
        "history-branch",
        "picker-dropdown",
    ];
    !TYPING
        .iter()
        .any(|class| widget_has_css_ancestor(widget, class))
}

pub(crate) fn sidebar_focus_yields(widget: &gtk::Widget) -> bool {
    let in_dialog = widget.ancestor(adw::Dialog::static_type()).is_some();
    sidebar_capture_yields(in_dialog, focus_is_yielded_text(widget))
}

pub(crate) fn handle_sidebar_key(
    window: &adw::ApplicationWindow,
    reload: &HistoryReload,
    key: gtk::gdk::Key,
    mods: gtk::gdk::ModifierType,
) -> glib::Propagation {
    let focus = gtk::prelude::RootExt::focus(window);
    if focus.as_ref().is_some_and(sidebar_focus_yields) {
        return glib::Propagation::Proceed;
    }
    let terminal = focus.as_ref().is_some_and(focus_is_tools_terminal);
    match pane::tools_terminal_key(terminal) {
        pane::ToolsTerminalKey::Yield => return glib::Propagation::Proceed,
        pane::ToolsTerminalKey::Pass => {}
    }
    if reload.picker_open.get()
        || reload.editor.edited_menu_is_open()
        || reload.preview.version_menu.is_open()
    {
        return glib::Propagation::Proceed;
    }
    // Enter copies the open version. The shared focus list keeps Enter.
    let enter_field = focus.as_ref().is_some_and(sidebar_text_keeps_policy);
    if reload.preview.version_bar.is_visible()
        && !reload.editor.find_bar_revealed()
        && !enter_field
        && editor::version_plain_activate(
            matches!(
                key,
                gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter | gtk::gdk::Key::ISO_Enter
            ),
            mods.contains(gtk::gdk::ModifierType::CONTROL_MASK),
            mods.contains(gtk::gdk::ModifierType::ALT_MASK),
            mods.contains(gtk::gdk::ModifierType::SUPER_MASK),
            mods.contains(gtk::gdk::ModifierType::SHIFT_MASK),
        )
        && reload.preview.version_restore.is_sensitive()
    {
        reload.preview.version_restore.emit_clicked();
        return glib::Propagation::Stop;
    }
    if reload.preview.conflict_compare.get()
        && matches!(
            conflict_assign_from_key(key, mods),
            Some(ConflictAssign::Hunk)
        )
    {
        apply_conflict_assign(reload, ConflictAssign::Hunk);
        return glib::Propagation::Stop;
    }
    let conflict_keys_open = reload.preview.conflict_compare.get()
        && focus
            .as_ref()
            .is_none_or(|widget| !focus_blocks_conflict_keys(widget));
    if conflict_keys_open {
        if let Some(assign) = conflict_assign_from_key(key, mods) {
            apply_conflict_assign(reload, assign);
            return glib::Propagation::Stop;
        }
        if let Some(delta) = conflict_file_arrow(key, mods) {
            if navigate_conflict_file(reload, delta) {
                return glib::Propagation::Stop;
            }
        }
        if reload.preview.conflict_hunk.is_active() {
            if let Some(delta) = conflict_hunk_arrow(key, mods) {
                step_conflict_region(reload, delta);
                return glib::Propagation::Stop;
            }
        }
    }
    if key == gtk::gdk::Key::Escape && tree_drag_in_progress(reload) {
        cancel_active_tree_drag(reload);
        return glib::Propagation::Stop;
    }
    if key == gtk::gdk::Key::Escape && reload.editor.find_bar_revealed() {
        reload.editor.hide_find();
        return glib::Propagation::Stop;
    }
    if key == gtk::gdk::Key::Escape
        && !mods.intersects(
            gtk::gdk::ModifierType::CONTROL_MASK
                | gtk::gdk::ModifierType::ALT_MASK
                | gtk::gdk::ModifierType::SUPER_MASK,
        )
    {
        match reload.editor.image_measure_escape() {
            editor::MeasureEscape::Cleared => return glib::Propagation::Stop,
            editor::MeasureEscape::ReleaseFile => {
                request_leave_editor(reload, PendingLeave::EscapeDeselect);
                return glib::Propagation::Stop;
            }
            editor::MeasureEscape::Pass => {}
        }
    }
    let measure_letter = editor::plain_measure_letter(
        matches!(key, gtk::gdk::Key::m | gtk::gdk::Key::M),
        mods.contains(gtk::gdk::ModifierType::CONTROL_MASK),
        mods.contains(gtk::gdk::ModifierType::ALT_MASK),
        mods.contains(gtk::gdk::ModifierType::SUPER_MASK),
    );
    if measure_letter
        && focus.as_ref().is_none_or(measure_key_reaches_image)
        && reload.editor.toggle_image_measure()
    {
        return glib::Propagation::Stop;
    }
    if key == gtk::gdk::Key::Escape
        && tree_files_active(reload)
        && focus
            .as_ref()
            .is_some_and(|widget| widget_has_css_ancestor(widget, "repo-editor"))
        && editor::files_tree_escape(true) == editor::FilesTreeEscape::ReturnToTree
    {
        focus_files_tree(reload);
        return glib::Propagation::Stop;
    }
    // Proceed so tree copy and navigation do not steal keys from those fields.
    if focus.as_ref().is_some_and(focus_in_area) {
        return glib::Propagation::Proceed;
    }
    let in_tools = focus.as_ref().is_some_and(focus_is_tools_widget);
    if pane::tools_sidebar_keys_proceed(
        in_tools,
        key == gtk::gdk::Key::Escape,
        reload.tools_mode.get(),
    ) {
        return glib::Propagation::Proceed;
    }
    if key == gtk::gdk::Key::Escape && pane::tools_escape_hides(reload.tools_mode.get(), in_tools) {
        reload.tools_wide_closed_latch.set(true);
        apply_tools_pane_mode(reload, pane::tools_hide(reload.tools_mode.get()));
        return glib::Propagation::Stop;
    }
    if tree_files_active(reload) {
        if let Some(edit) = tree_edit_from_gdk(key, mods) {
            handle_tree_edit(reload, edit);
            return glib::Propagation::Stop;
        }
    }
    let Some(action) = sidebar_key(key, mods, false) else {
        if tree_files_active(reload) {
            let restricting = picker_nav_restricting_mod(mods);
            if let Some(ch) = files_typeahead_char(key, restricting) {
                let typing = focus.as_ref().is_some_and(focus_is_text_input);
                if !typing {
                    files_tree_typeahead(reload, ch);
                    return glib::Propagation::Stop;
                }
            }
        }
        return glib::Propagation::Proceed;
    };
    match reload.sidebar_mode.get() {
        git::SidebarMode::Changes => handle_changes_sidebar_key(reload, action),
        git::SidebarMode::History => handle_history_sidebar_key(reload, action),
        git::SidebarMode::GitHub => handle_github_sidebar_key(reload, action),
    }
}

pub(crate) fn handle_changes_sidebar_key(
    reload: &HistoryReload,
    action: SidebarKey,
) -> glib::Propagation {
    if !changes_files_active(reload) {
        return glib::Propagation::Proceed;
    }
    if reload.changes.tab.get() == workdir::RepoTab::Repository {
        return handle_tree_sidebar_key(reload, action);
    }
    if reload.changes.tab.get() == workdir::RepoTab::History {
        return handle_history_sidebar_key(reload, action);
    }
    if github_account_view_open(reload) {
        if action == SidebarKey::Activate {
            let button = &reload.github_home.publish_push;
            if button.is_visible() && button.is_sensitive() {
                button.emit_clicked();
            }
            return glib::Propagation::Stop;
        }
        if action == SidebarKey::Escape && !github_clean_account_holds(reload) {
            set_github_account_open(reload, false);
        }
        return glib::Propagation::Stop;
    }
    match action {
        SidebarKey::Prev => {
            if !navigate_conflict_file(reload, -1) {
                navigate_changes_file(reload, -1);
            }
        }
        SidebarKey::Next => {
            if !navigate_conflict_file(reload, 1) {
                navigate_changes_file(reload, 1);
            }
        }
        SidebarKey::PagePrev => navigate_changes_file(reload, -changes_page_delta(reload)),
        SidebarKey::PageNext => navigate_changes_file(reload, changes_page_delta(reload)),
        SidebarKey::First => navigate_changes_edge(reload, true),
        SidebarKey::Last => navigate_changes_edge(reload, false),
        SidebarKey::Stage => stage_or_unstage_current(reload, true),
        SidebarKey::Unstage => stage_or_unstage_current(reload, false),
        SidebarKey::Escape => {
            if reload.changes.stash_review.borrow().is_some() || reload.preview.stash_compare.get()
            {
                cancel_stash_review(reload);
                return glib::Propagation::Stop;
            }
            if !sidebar_file_is_selected(
                git::SidebarMode::Changes,
                reload.changes.current.borrow().is_some(),
                false,
            ) {
                return glib::Propagation::Proceed;
            }
            clear_sidebar_file_preview(reload);
        }
        SidebarKey::Activate => {
            if reload.changes.current.borrow().is_some() {
                return glib::Propagation::Stop;
            }
            let Some((path, side)) = reload.changes.cursor.borrow().clone() else {
                return glib::Propagation::Proceed;
            };
            activate_changes_file(reload, &path, side);
        }
        SidebarKey::Expand | SidebarKey::Collapse => return glib::Propagation::Proceed,
    }
    glib::Propagation::Stop
}

pub(crate) fn handle_history_sidebar_key(
    reload: &HistoryReload,
    action: SidebarKey,
) -> glib::Propagation {
    if !history_nav_active(reload) {
        return glib::Propagation::Proceed;
    }
    match action {
        SidebarKey::Prev => navigate_history(reload, -1),
        SidebarKey::Next => navigate_history(reload, 1),
        SidebarKey::PagePrev => navigate_history(reload, -history_page_delta(reload)),
        SidebarKey::PageNext => navigate_history(reload, history_page_delta(reload)),
        SidebarKey::First => navigate_history_edge(reload, true),
        SidebarKey::Last => navigate_history_edge(reload, false),
        SidebarKey::Expand => {
            if !history_drill(reload, false) {
                return glib::Propagation::Proceed;
            }
        }
        SidebarKey::Activate => {
            if !history_drill(reload, true) {
                return glib::Propagation::Proceed;
            }
        }
        SidebarKey::Collapse | SidebarKey::Escape => {
            if !history_step_out(reload) {
                return glib::Propagation::Proceed;
            }
        }
        SidebarKey::Stage | SidebarKey::Unstage => return glib::Propagation::Proceed,
    }
    glib::Propagation::Stop
}

pub(crate) fn handle_github_sidebar_key(
    _reload: &HistoryReload,
    _action: SidebarKey,
) -> glib::Propagation {
    glib::Propagation::Proceed
}

#[must_use]
pub(crate) fn sidebar_file_is_selected(
    mode: git::SidebarMode,
    changes_file: bool,
    history_file: bool,
) -> bool {
    match mode {
        git::SidebarMode::Changes => changes_file,
        git::SidebarMode::History => history_file,
        git::SidebarMode::GitHub => false,
    }
}

pub(crate) fn changes_nav_place(
    reload: &HistoryReload,
    items: &[(String, git::StatusSide)],
) -> (Option<usize>, Option<usize>) {
    let selected = reload
        .changes
        .current
        .borrow()
        .as_ref()
        .and_then(|(path, side)| items.iter().position(|(p, s)| p == path && s == side));
    let cursor = reload
        .changes
        .cursor
        .borrow()
        .as_ref()
        .and_then(|(path, side)| items.iter().position(|(p, s)| p == path && s == side));
    (selected, cursor)
}

pub(crate) fn apply_changes_nav(
    reload: &HistoryReload,
    next: usize,
    items: &[(String, git::StatusSide)],
) {
    let (path, side) = &items[next];
    activate_changes_file(reload, path, *side);
}

pub(crate) fn navigate_changes_file(reload: &HistoryReload, delta: i32) {
    let items = changes_nav_items(reload);
    let len = changes_nav_len(items.len());
    let (selected, cursor) = changes_nav_place(reload, &items);
    let Some(next) = changes_step(len, selected, cursor, delta) else {
        return;
    };
    apply_changes_nav(reload, next, &items);
}

pub(crate) fn navigate_changes_edge(reload: &HistoryReload, home: bool) {
    let items = changes_nav_items(reload);
    let len = changes_nav_len(items.len());
    let next = if home {
        list_nav_home(len, false)
    } else {
        list_nav_end(len, false)
    };
    let Some(next) = next else {
        return;
    };
    apply_changes_nav(reload, next, &items);
}

pub(crate) fn changes_page_delta(reload: &HistoryReload) -> i32 {
    let row_h = sidebar_row_height(reload.changes.change_row_px.get());
    sidebar_page_step(
        widget_viewport_height(reload.changes.unstaged.upcast_ref()),
        row_h,
    )
}

pub(crate) fn activate_changes_file(reload: &HistoryReload, path: &str, side: git::StatusSide) {
    let Some(row) = reveal_change_row(reload, path, side) else {
        return;
    };
    exclusive_change_file(reload, path, side);
    show_change_sides(reload, path, side, &row);
    row.grab_focus();
}

pub(crate) fn park_changes_cursor(reload: &HistoryReload) {
    clear_change_row_highlights(reload);
    let Some((path, side)) = reload.changes.cursor.borrow().clone() else {
        return;
    };
    let list = match side {
        git::StatusSide::Unstaged => &reload.changes.unstaged,
        git::StatusSide::Staged => &reload.changes.staged,
    };
    highlight_change_row_class(list, &path, "nav-cursor");
    let mut i = 0;
    while let Some(row) = list.row_at_index(i) {
        if change_row_path(&row).as_deref() == Some(path.as_str()) {
            row.grab_focus();
            return;
        }
        i += 1;
    }
}

pub(crate) fn expander_file_rows(expander: &adw::ExpanderRow) -> Vec<gtk::ListBoxRow> {
    let mut out = Vec::new();
    collect_css_list_rows(expander.upcast_ref(), "commit-file", &mut out);
    out
}

pub(crate) fn collect_css_list_rows(
    widget: &gtk::Widget,
    class: &str,
    out: &mut Vec<gtk::ListBoxRow>,
) {
    if let Ok(row) = widget.clone().downcast::<gtk::ListBoxRow>() {
        if row.has_css_class(class) {
            out.push(row);
            return;
        }
    }
    let mut child = widget.first_child();
    while let Some(node) = child {
        collect_css_list_rows(&node, class, out);
        child = node.next_sibling();
    }
}

pub(crate) fn navigate_history(reload: &HistoryReload, delta: i32) {
    let (stored_len, open, files) = history_nav_open_files(reload);
    let selected = if reload.selected_file.borrow().is_some() {
        reload.history_cursor.get()
    } else {
        reload
            .history_cursor
            .get()
            .filter(|cursor| cursor.file.is_none())
    };
    let cursor = if reload.history_nav_fresh.get() {
        reload.history_nav_fresh.set(false);
        None
    } else {
        reload.history_cursor.get()
    };
    let Some(next) = history_cursor_step(stored_len, open, files, selected, cursor, delta) else {
        return;
    };
    apply_history_cursor(reload, next, true);
}

pub(crate) fn navigate_history_edge(reload: &HistoryReload, home: bool) {
    let (stored_len, open, files) = history_nav_open_files(reload);
    let len = history_flat_len(stored_len, open, files);
    let next = if home {
        list_nav_home(len, false)
    } else {
        list_nav_end(len, false)
    };
    let Some(next) = next else {
        return;
    };
    let Some(cursor) = history_cursor_at(stored_len, open, files, next) else {
        return;
    };
    apply_history_cursor(reload, cursor, true);
}

pub(crate) fn history_page_delta(reload: &HistoryReload) -> i32 {
    let row_h = sidebar_row_height(
        reload
            .expanders
            .borrow()
            .first()
            .map(|row| row.height())
            .unwrap_or(0),
    );
    sidebar_page_step(widget_viewport_height(reload.list.upcast_ref()), row_h)
}

pub(crate) fn widget_viewport_height(widget: &gtk::Widget) -> i32 {
    let mut node = Some(widget.clone());
    while let Some(current) = node {
        if let Ok(scroll) = current.clone().downcast::<gtk::ScrolledWindow>() {
            let page = scroll.vadjustment().page_size() as i32;
            if page > 0 {
                return page;
            }
            return scroll.height();
        }
        node = current.parent();
    }
    widget.height()
}

pub(crate) fn history_drill(reload: &HistoryReload, activate: bool) -> bool {
    if reload.stored.borrow().is_empty() {
        return false;
    }
    let cursor = match reload.history_cursor.get() {
        Some(cursor) => cursor,
        None => {
            let first = HistoryCursor {
                commit: 0,
                file: None,
            };
            apply_history_cursor(reload, first, false);
            first
        }
    };
    history_ensure_visible(reload, cursor.commit);
    let Some(expander) = history_expander_at(reload, cursor.commit) else {
        return false;
    };
    let file_count = expander_file_rows(&expander).len();
    let kind = if activate {
        history_activate_kind(cursor.file.is_some(), expander.is_expanded(), file_count)
    } else {
        history_right_kind(cursor.file.is_some(), expander.is_expanded(), file_count)
    };
    let Some(kind) = kind else {
        return false;
    };
    match kind {
        HistoryDrill::Expand => {
            expander.set_expanded(true);
            apply_history_cursor(
                reload,
                HistoryCursor {
                    commit: cursor.commit,
                    file: None,
                },
                false,
            );
        }
        HistoryDrill::FirstFile => {
            if !expander.is_expanded() {
                expander.set_expanded(true);
            }
            apply_history_cursor(
                reload,
                HistoryCursor {
                    commit: cursor.commit,
                    file: Some(0),
                },
                true,
            );
        }
        HistoryDrill::SelectFile => apply_history_cursor(reload, cursor, true),
    }
    true
}

pub(crate) fn history_step_out(reload: &HistoryReload) -> bool {
    let cursor = reload.history_cursor.get();
    let expanded =
        cursor.and_then(|cur| history_expander_at(reload, cur.commit).map(|row| row.is_expanded()));
    let Some(kind) = history_escape_kind(
        reload.selected_file.borrow().is_some(),
        expanded.unwrap_or(false),
    ) else {
        return false;
    };
    match kind {
        HistoryEscape::DeselectFile => {
            clear_file_selection(&reload.selected_file, &reload.preview);
            if let Some(cursor) = cursor {
                apply_history_cursor(reload, cursor, false);
            }
        }
        HistoryEscape::Collapse => {
            if let Some(cursor) = cursor {
                if let Some(expander) = history_expander_at(reload, cursor.commit) {
                    expander.set_expanded(false);
                }
                apply_history_cursor(
                    reload,
                    HistoryCursor {
                        commit: cursor.commit,
                        file: None,
                    },
                    false,
                );
            }
        }
    }
    true
}

/// History empty page when no commit file is chosen.
#[must_use]
pub(crate) fn history_empty_copy() -> (&'static str, &'static str) {
    (
        "Select a file",
        "Expand a commit and choose a file to compare before and after.",
    )
}

pub(crate) fn apply_history_cursor(
    reload: &HistoryReload,
    cursor: HistoryCursor,
    select_file: bool,
) {
    reload.history_nav_fresh.set(false);
    reload.history_cursor.set(Some(cursor));
    history_ensure_visible(reload, cursor.commit);
    clear_history_nav_highlights(reload);
    let Some(expander) = history_expander_at(reload, cursor.commit) else {
        return;
    };
    match cursor.file {
        None => {
            expander.add_css_class("nav-cursor");
            let _ = expander.grab_focus();
            if reload.selected_file.borrow().is_some() {
                clear_file_selection(&reload.selected_file, &reload.preview);
            }
            let (title, body) = history_empty_copy();
            reload.preview.set_empty_copy(title, body);
            reload.preview.show_none();
        }
        Some(index) => {
            let files = expander_file_rows(&expander);
            let Some(row) = files.get(index) else {
                expander.add_css_class("nav-cursor");
                let _ = expander.grab_focus();
                return;
            };
            row.add_css_class("nav-cursor");
            if select_file {
                row.activate();
            }
            let _ = row.grab_focus();
        }
    }
}

pub(crate) fn clear_history_nav_highlights(reload: &HistoryReload) {
    for expander in reload.expanders.borrow().iter() {
        expander.remove_css_class("nav-cursor");
        for row in expander_file_rows(expander) {
            row.remove_css_class("nav-cursor");
        }
    }
}

pub(crate) fn history_locate_file(
    reload: &HistoryReload,
    row: &gtk::ListBoxRow,
) -> Option<HistoryCursor> {
    let start = reload.history_window.get().0;
    for (offset, expander) in reload.expanders.borrow().iter().enumerate() {
        for (file, candidate) in expander_file_rows(expander).iter().enumerate() {
            if candidate == row {
                return Some(HistoryCursor {
                    commit: start + offset,
                    file: Some(file),
                });
            }
        }
    }
    None
}

pub(crate) fn forget_selected_file_under(reload: &HistoryReload, ancestor: &gtk::Widget) {
    let Some(row) = reload.selected_file.borrow().clone() else {
        return;
    };
    if row.upcast_ref::<gtk::Widget>() == ancestor || row.is_ancestor(ancestor) {
        clear_file_selection(&reload.selected_file, &reload.preview);
    }
}

pub(crate) fn stage_or_unstage_current(reload: &HistoryReload, stage: bool) {
    let Some((path, side)) = reload.changes.current.borrow().clone() else {
        return;
    };
    if stage && side != git::StatusSide::Unstaged {
        return;
    }
    if !stage && side != git::StatusSide::Staged {
        return;
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let result = if stage {
        git::stage_path(&repo, Path::new(&path))
    } else {
        git::unstage_path(&repo, Path::new(&path))
    };
    match result {
        Ok(()) => refresh_changes(reload),
        Err(err) => reload.post_toast(adw::Toast::new(&format!("Could not update index: {err}"))),
    }
}

pub(crate) fn apply_sidebar_mode(
    reload: &HistoryReload,
    mode: git::SidebarMode,
    reason: SidebarModeReason,
) {
    if matches!(mode, git::SidebarMode::History | git::SidebarMode::GitHub)
        && editor_needs_leave(reload)
    {
        match reason {
            SidebarModeReason::UserClick => {
                request_leave_editor(reload, PendingLeave::Sidebar { mode, reason });
                return;
            }
            SidebarModeReason::Programmatic => return,
            SidebarModeReason::OpenRepo | SidebarModeReason::Unload => {}
        }
    }
    if mode == git::SidebarMode::GitHub {
        return;
    }
    if mode != git::SidebarMode::History {
        reload.history_nav_fresh.set(false);
    }
    let from = reload.sidebar_mode.get();
    let (min, max, fraction) = sidebar_width_preset(mode);
    reload.split.set_min_sidebar_width(min);
    reload.split.set_max_sidebar_width(max);
    reload.split.set_sidebar_width_fraction(fraction);
    let slide = if sidebar_mode_animates(reason) {
        sidebar_slide(from, mode)
    } else {
        SidebarSlide::None
    };
    reload
        .sidebar_stack
        .set_transition_type(sidebar_stack_transition(slide));
    reload.sidebar_mode.set(mode);
    reload.split.queue_allocate();
    let repo_open = reload.opened_repo.borrow().is_some();
    reload.branches.set_visible(repo_open);
    match mode {
        git::SidebarMode::History => {
            show_repo_tab_apply(reload, workdir::RepoTab::History, false);
        }
        git::SidebarMode::Changes => {
            if let Some(row) = reload.selected_file.borrow_mut().take() {
                row.remove_css_class("selected");
            }
            if reason == SidebarModeReason::OpenRepo {
                let status = {
                    let mut pending = reload.pending_status.borrow_mut();
                    pending.take()
                };
                let status = status.unwrap_or_else(|| git::WorktreeStatus {
                    entries: Vec::new(),
                    branch: None,
                    detached: false,
                    unborn: false,
                    disk_stamps: Vec::new(),
                });
                fill_changes(&status, reload);
            } else {
                refresh_changes(reload);
            }
            maybe_select_changes_branch(reload);
        }
        git::SidebarMode::GitHub => {}
    }
    sync_github_browser_actions(
        reload,
        github::GithubBrowserChrome {
            show_open: false,
            show_compare: false,
            show_new_pr: false,
        },
    );
    sync_changes_file_actions(reload);
}

/// Ctrl+Z is on when the document can undo or a Files delete is waiting.
/// The waiting delete wins only while the Files list has the keyboard.
#[must_use]
pub(crate) fn win_undo_enabled(reload: &HistoryReload) -> bool {
    reload.editor.can_undo() || !reload.changes.files_delete_undo.borrow().is_empty()
}

pub(crate) fn sync_win_undo(reload: &HistoryReload) {
    let open = reload.opened_repo.borrow().is_some();
    reload.undo.set_enabled(open && win_undo_enabled(reload));
}

/// Repo-only HeaderBar chrome. Hidden until a worktree is open.
pub(crate) fn repo_chrome_visible(repo_open: bool) -> bool {
    repo_open
}

pub(crate) fn sync_repo_chrome(reload: &HistoryReload) {
    let visible = repo_chrome_visible(reload.opened_repo.borrow().is_some());
    reload.history_toggle.set_visible(visible);
    reload.tools_toggle.set_visible(visible);
    reload.branches.set_visible(visible);
    reload.toggle_history.set_enabled(visible);
    reload.toggle_tools.set_enabled(visible);
    reload
        .toggle_tools_expanded
        .set_enabled(pane::tools_toggle_expanded_enabled(visible));
    reload.new_tools_tab.set_enabled(visible);
    sync_close_tools_tab(reload);
    reload.show_changes.set_enabled(visible);
    reload.show_history.set_enabled(visible);
    reload.show_github.set_enabled(false);
    reload.show_files_tab.set_enabled(visible);
    reload.filter_files.set_enabled(visible);
    reload.repo_search.set_enabled(visible);
    reload.show_github_tab.set_enabled(visible);
    reload.show_history_tab.set_enabled(visible);
    reload.show_github_account.set_enabled(visible);
    reload.fetch.set_enabled(visible);
    let opened = reload.opened_repo.borrow().clone();
    let opened_busy = opened
        .as_ref()
        .is_some_and(|path| reload.repo_busy.is_busy(path));
    reload.editor.set_git_job_running(opened_busy);
    reload.push.set_enabled(visible && !opened_busy);
    reload.close_repository.set_enabled(visible);
    let pack_target = super::library_picker::repo_action_target(reload).is_some();
    reload
        .export_repository
        .set_enabled(crate::pack::export_action_enabled(
            pack_target,
            reload.export_busy.get(),
        ));
    let can_archive = pack_target && !reload.export_busy.get();
    let labels = crate::pack::manifest::action_labels(reload.archive_state.get());
    reload
        .archive_action
        .set_enabled(can_archive && labels.archive.is_some());
    reload
        .archive_close_action
        .set_enabled(can_archive && labels.close.is_some());
    reload
        .delete_repository
        .set_enabled(super::repo_delete::delete_repository_enabled(
            pack_target,
            reload.export_busy.get(),
        ));
    reload
        .clean_repository
        .set_enabled(super::repo_delete::delete_repository_enabled(
            pack_target,
            reload.export_busy.get(),
        ));
    super::archive_freshness::request_archive_freshness(reload);
    reload
        .save_file
        .set_enabled(visible && reload.editor.is_dirty());
    sync_win_undo(reload);
    reload.redo.set_enabled(visible && reload.editor.can_redo());
    sync_changes_file_actions(reload);
}

pub(crate) fn activate_history_mode(reload: &HistoryReload) {
    apply_sidebar_mode(reload, git::SidebarMode::History, SidebarModeReason::Unload);
}

pub(crate) fn handle_tree_sidebar_key(
    reload: &HistoryReload,
    action: SidebarKey,
) -> glib::Propagation {
    match action {
        SidebarKey::Prev => navigate_tree(reload, -1),
        SidebarKey::Next => navigate_tree(reload, 1),
        SidebarKey::PagePrev => navigate_tree(reload, -tree_page_delta(reload)),
        SidebarKey::PageNext => navigate_tree(reload, tree_page_delta(reload)),
        SidebarKey::First => navigate_tree_edge(reload, true),
        SidebarKey::Last => navigate_tree_edge(reload, false),
        SidebarKey::Expand => tree_expand_current(reload),
        SidebarKey::Collapse => tree_collapse_current(reload),
        SidebarKey::Activate => {
            // The cursor borrow must end before select_tree_path replaces it.
            // An if-let keeps that borrow for the whole block and panics.
            let path = reload.changes.tree_cursor.borrow().clone();
            let Some(path) = path else {
                return glib::Propagation::Stop;
            };
            let is_dir = tree_current_is_dir(reload, &path);
            match editor::files_tree_enter(is_dir) {
                editor::FilesTreeEnter::ToggleDir => select_tree_path(reload, &path, true),
                editor::FilesTreeEnter::EditFile => {
                    if crate::host::linux::common::ui::compress_job::is_dest(reload, &path) {
                        select_tree_path(reload, &path, false);
                    } else if !reload.editor.shows(&path) {
                        select_tree_path(reload, &path, false);
                        let _ = reload.editor.focus_for_edit();
                    } else {
                        let _ = reload.editor.focus_for_edit();
                    }
                }
            }
        }
        SidebarKey::Escape => {
            if reload.changes.tree_menu.is_visible() {
                hide_tree_menu(reload);
                return glib::Propagation::Stop;
            }
            if reload.editor.versions.is_active() {
                close_file_versions(reload);
                return glib::Propagation::Stop;
            }
            if editor::files_tree_escape(false) == editor::FilesTreeEscape::Deselect {
                request_leave_editor(reload, PendingLeave::EscapeDeselect);
            }
        }
        SidebarKey::Stage | SidebarKey::Unstage => return glib::Propagation::Stop,
    }
    glib::Propagation::Stop
}

pub(crate) fn sync_changes_layout(reload: &HistoryReload, status: &git::WorktreeStatus) {
    let leaving_history = reload.changes.tab.get() == workdir::RepoTab::History;
    if !leaving_history {
        reload
            .sidebar_stack
            .set_transition_type(gtk::StackTransitionType::None);
    }
    if status.has_conflicts() {
        layout_merge_conflicts(reload, status);
        return;
    }
    if reload.preview.conflict_compare.get() {
        reload.preview.reset_diff_titles();
    }
    reload.sidebar_stack.set_visible_child_name("changes");
    reload.changes.tab_bar.set_visible(true);
    if reload.changes.tab.get() == workdir::RepoTab::Repository {
        sync_composer_visible(reload, Some(status));
        show_repository_editor(reload);
        sync_changes_file_actions(reload);
        return;
    }
    reload.content_host.set_visible_child_name("preview");
    sync_composer_visible(reload, Some(status));
    if stash_files_view_open(reload) || github_account_view_open(reload) {
        if github_account_view_open(reload) {
            paint_account_empty(reload, status);
        }
        sync_changes_file_actions(reload);
        return;
    }
    paint_github_tab_preview(reload, status);
    sync_changes_file_actions(reload);
}

/// Merge conflicts stay on Files | GitHub | History. GitHub uses the file preview.
fn layout_merge_conflicts(reload: &HistoryReload, status: &git::WorktreeStatus) {
    sync_composer_visible(reload, Some(status));
    reload.changes.tab_bar.set_visible(true);
    reload.sidebar_stack.set_visible_child_name("changes");
    if reload.changes.tab.get() == workdir::RepoTab::Repository {
        if reload.preview.conflict_compare.get() {
            reload.preview.reset_diff_titles();
        }
        if reload.content_host.visible_child_name().as_deref() != Some("editor") {
            show_repository_editor(reload);
        }
        sync_changes_file_actions(reload);
        return;
    }
    if reload.changes.tab.get() != workdir::RepoTab::Commits {
        if reload.preview.conflict_compare.get() {
            reload.preview.reset_diff_titles();
        }
        sync_changes_file_actions(reload);
        return;
    }
    reload.content_host.set_visible_child_name("preview");
    let file_selected = reload.changes.current.borrow().is_some();
    let open = reload.conflicts.current.borrow().clone();
    let path_ok = open
        .as_deref()
        .is_some_and(|path| conflict_path_in_status(status, path));
    let showing = reload.preview.conflict_compare.get() && path_ok;
    let reopen = reload.preview.conflict_compare.get() && open.is_some() && !path_ok;
    match github_conflict_preview(file_selected, showing, reopen) {
        GithubConflictPreview::KeepFile => {
            if reload.preview.conflict_compare.get() {
                reload.preview.reset_diff_titles();
            }
            restore_change_preview(reload, status);
        }
        GithubConflictPreview::KeepConflict | GithubConflictPreview::LeaveEmpty => {}
        GithubConflictPreview::OpenConflict => show_open_conflict(reload),
    }
    sync_changes_file_actions(reload);
}

/// The open conflict path is still a conflicted status row.
#[must_use]
fn conflict_path_in_status(status: &git::WorktreeStatus, path: &str) -> bool {
    status.entries.iter().any(|entry| {
        entry.path == path
            && (entry.staged == Some(git::StatusKind::Conflicted)
                || entry.unstaged == Some(git::StatusKind::Conflicted))
    })
}

/// What the GitHub tab shows while conflicts exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GithubConflictPreview {
    /// An unstaged or staged file is selected. Leave that preview alone.
    KeepFile,
    /// The conflict compare is already open. Do not rebuild it.
    KeepConflict,
    /// Nothing is selected. Leave the empty preview. Do not load a conflict.
    LeaveEmpty,
    /// The conflict that was open is no longer conflicted. Move to the next one.
    OpenConflict,
}

/// A selected file wins. An idle refresh must not open or rebuild the conflict.
/// `reopen` is set only when the path already on screen is no longer conflicted.
#[must_use]
pub(crate) fn github_conflict_preview(
    file_selected: bool,
    conflict_showing: bool,
    reopen: bool,
) -> GithubConflictPreview {
    if file_selected {
        return GithubConflictPreview::KeepFile;
    }
    if conflict_showing {
        return GithubConflictPreview::KeepConflict;
    }
    if reopen {
        return GithubConflictPreview::OpenConflict;
    }
    GithubConflictPreview::LeaveEmpty
}

/// The conflict row stays highlighted only while its resolution is the preview.
#[must_use]
pub(crate) fn conflict_row_highlight(
    file_selected: bool,
    conflict_showing: bool,
    conflict_path: &str,
) -> bool {
    !file_selected && conflict_showing && !conflict_path.is_empty()
}

/// Same conflict is already on screen. Do not load or repaint it again.
#[must_use]
pub(crate) fn conflict_already_open(showing: bool, open: Option<&str>, path: &str) -> bool {
    showing && open == Some(path)
}

/// Empty GitHub-tab preview. Repository Management is not a file list, so it
/// never asks to select a file. A clean worktree uses the Changes clean page
/// wording. A dirty one names the count the refresh already has.
#[must_use]
pub(crate) fn github_tab_empty_copy(
    account_open: bool,
    changes: Option<usize>,
) -> (String, &'static str) {
    if account_open {
        if let Some(count) = changes.filter(|count| *count > 0) {
            return (local_change_title(count), DIRTY_EMPTY_BODY);
        }
        return ("No local changes".to_string(), CLEAN_EMPTY_BODY);
    }
    if changes == Some(0) {
        return ("No local changes".to_string(), CLEAN_EMPTY_BODY);
    }
    (
        "Select a file".to_string(),
        "Choose a path in the sidebar to compare before and after.",
    )
}

/// Description on the Changes clean page (`files_changes.rs`).
const CLEAN_EMPTY_BODY: &str = "The working tree matches the current commit.";
/// Repository Management is open and the refresh counted changes.
const DIRTY_EMPTY_BODY: &str = "The working tree has changes since the current commit.";

#[must_use]
fn local_change_title(count: usize) -> String {
    if count == 1 {
        "1 local change".to_string()
    } else {
        format!("{count} local changes")
    }
}

/// `false` when that title and description are already showing, so a later
/// refresh does not repaint the page. A matching title with a stale body
/// still updates.
fn apply_github_tab_empty(
    reload: &HistoryReload,
    account_open: bool,
    changes: Option<usize>,
) -> bool {
    let (title, body) = github_tab_empty_copy(account_open, changes);
    reload.preview.set_empty_copy(&title, body)
}

fn refreshed_change_count(reload: &HistoryReload) -> Option<usize> {
    let status = reload.changes.last.borrow().clone();
    status.map(|status| commit_change_count(reload, &status))
}

/// Repository Management empty preview. An unchanged page skips the repaint.
fn paint_account_empty(reload: &HistoryReload, status: &git::WorktreeStatus) {
    let count = commit_change_count(reload, status);
    let changed = apply_github_tab_empty(reload, true, Some(count));
    if status.has_conflicts() || count > 0 {
        return;
    }
    reload.changes.current.replace(None);
    let already_clear = reload.preview.stack.visible_child_name().as_deref() == Some("none");
    if changed || !already_clear {
        reload.preview.show_none();
    }
}

/// GitHub-tab preview empty copy. Does not blank a file that is still in status.
pub(crate) fn paint_github_tab_preview(reload: &HistoryReload, status: &git::WorktreeStatus) {
    if stash_review_holds_preview(reload)
        || stash_files_view_open(reload)
        || super::branch_review::worktree_review_open(reload)
    {
        return;
    }
    let account_open = github_account_view_open(reload);
    if account_open {
        paint_account_empty(reload, status);
        return;
    }
    let count = commit_change_count(reload, status);
    if !status.has_conflicts() && count == 0 {
        reload.changes.current.replace(None);
        apply_github_tab_empty(reload, false, Some(0));
        reload.preview.show_none();
        return;
    }
    restore_change_preview(reload, status);
    if reload.preview.stack.visible_child_name().as_deref() == Some("none") {
        apply_github_tab_empty(reload, false, Some(count));
    }
}

/// Sidebar list shortcuts must not consume keys while a Tools terminal is focused.
/// While Versions is open, Alt+Left / Alt+Right step Older / Newer and
/// Ctrl+M opens Commit message. Markdown Back / Forward and Index keep
/// those keys the rest of the time.
pub(crate) fn sync_version_step_accels(window: &adw::ApplicationWindow, versions_open: bool) {
    let Some(app) = window.application() else {
        return;
    };
    let terminal =
        gtk::prelude::RootExt::focus(window).is_some_and(|widget| focus_is_tools_terminal(&widget));
    if terminal {
        app.set_accels_for_action("win.md-nav-back", &[]);
        app.set_accels_for_action("win.md-nav-forward", &[]);
        app.set_accels_for_action("win.toggle-index", &[]);
        app.set_accels_for_action("win.version-older", &[]);
        app.set_accels_for_action("win.version-newer", &[]);
        app.set_accels_for_action("win.version-message", &[]);
        return;
    }
    if versions_open {
        app.set_accels_for_action("win.md-nav-back", &[]);
        app.set_accels_for_action("win.md-nav-forward", &[]);
        app.set_accels_for_action("win.toggle-index", &[]);
        app.set_accels_for_action("win.version-older", &["<Alt>Left"]);
        app.set_accels_for_action("win.version-newer", &["<Alt>Right"]);
        app.set_accels_for_action("win.version-message", &["<Control>m"]);
    } else {
        app.set_accels_for_action("win.version-older", &[]);
        app.set_accels_for_action("win.version-newer", &[]);
        app.set_accels_for_action("win.version-message", &[]);
        app.set_accels_for_action("win.md-nav-back", &["<Alt>Left"]);
        app.set_accels_for_action("win.md-nav-forward", &["<Alt>Right"]);
        app.set_accels_for_action("win.toggle-index", &["<Control>m"]);
    }
}

/// Suspend startup accelerators while the VTE has the keyboard.
/// Ctrl+], Ctrl+Shift+], and Ctrl+= stay bound. Other chords return
/// when focus leaves the terminal.
/// Ctrl+P prints only while a Markdown file is the one on screen.
/// The Tools terminal keeps the key (`win.print-markdown` in the capture table).
pub(crate) fn sync_print_markdown_accel(window: &adw::ApplicationWindow, markdown: bool) {
    let Some(app) = window.application() else {
        return;
    };
    let terminal =
        gtk::prelude::RootExt::focus(window).is_some_and(|widget| focus_is_tools_terminal(&widget));
    let on = markdown && !terminal;
    let accels: &[&str] = if on { &["<Control>p"] } else { &[] };
    app.set_accels_for_action("win.print-markdown", accels);
    set_simple_enabled(window, "print-markdown", on);
}

pub(crate) fn sync_terminal_capture_accels(window: &adw::ApplicationWindow, terminal: bool) {
    let Some(app) = window.application() else {
        return;
    };
    for binding in pane::tools_capture_accel_table() {
        let accels = if terminal {
            binding.while_terminal
        } else {
            binding.normally
        };
        app.set_accels_for_action(binding.action, accels);
    }
}

pub(crate) fn sync_sidebar_accels_for_tools_focus(
    window: &adw::ApplicationWindow,
    in_tools: bool,
    versions_sensitive: bool,
) {
    if let Some(app) = window.application() {
        if in_tools {
            app.set_accels_for_action("win.commit", &[]);
            app.set_accels_for_action("win.stage-all", &[]);
            app.set_accels_for_action("win.unstage-all", &[]);
            app.set_accels_for_action("win.save-file", &[]);
            app.set_accels_for_action("win.undo", &[]);
            app.set_accels_for_action("win.redo", &[]);
            app.set_accels_for_action("win.find", &[]);
            app.set_accels_for_action("win.replace", &[]);
            app.set_accels_for_action("win.find-next", &[]);
            app.set_accels_for_action("win.find-prev", &[]);
            app.set_accels_for_action("win.toggle-versions", &[]);
            app.set_accels_for_action("win.toggle-line-changes", &[]);
            app.set_accels_for_action("win.worklist-pin", &[]);
        } else {
            app.set_accels_for_action("win.commit", &["<Control>Return"]);
            app.set_accels_for_action("win.stage-all", &["<Control>plus", "<Control>KP_Add"]);
            app.set_accels_for_action(
                "win.unstage-all",
                &["<Control>minus", "<Control>KP_Subtract"],
            );
            app.set_accels_for_action("win.save-file", &["<Control>s"]);
            app.set_accels_for_action("win.undo", &["<Control>z"]);
            app.set_accels_for_action("win.redo", &["<Control><Shift>z", "<Control>y"]);
            app.set_accels_for_action("win.find", &["<Control>f"]);
            app.set_accels_for_action("win.replace", &["<Control>h"]);
            app.set_accels_for_action("win.find-next", &["F3"]);
            app.set_accels_for_action("win.find-prev", &["<Shift>F3"]);
            app.set_accels_for_action("win.toggle-versions", &["<Control><Shift>v"]);
            if !versions_sensitive {
                app.set_accels_for_action("win.toggle-versions", &[]);
            }
            app.set_accels_for_action("win.toggle-line-changes", &["<Control>l"]);
            app.set_accels_for_action("win.worklist-pin", crate::editor::worklist_pin_accels());
        }
    }
    let versions_on = editor::versions_actions_enabled(versions_sensitive, in_tools);
    set_simple_enabled(window, "toggle-versions", versions_on);
    set_simple_enabled(window, "version-older", versions_sensitive);
    set_simple_enabled(window, "version-newer", versions_sensitive);
    set_simple_enabled(window, "version-message", versions_sensitive);
}

fn set_simple_enabled(window: &adw::ApplicationWindow, name: &str, on: bool) {
    let Some(action) = window.lookup_action(name) else {
        return;
    };
    let Ok(simple) = action.downcast::<gio::SimpleAction>() else {
        return;
    };
    simple.set_enabled(on);
}

/// Drop the GitHub-tab file preview. The row is no longer selected.
pub(crate) fn deselect_change_file_preview(reload: &HistoryReload) {
    reload.changes.current.replace(None);
    reload.changes.cursor.replace(None);
    reload.changes.stash_current.replace(None);
    clear_change_picks(reload);
    clear_conflict_preview(reload);
    paint_change_picks(reload);
    clear_change_row_highlights(reload);
    reload.preview.clear_stash_compare_chrome();
    reload.preview.clear_hunk_chrome();
    let account_open = github_account_view_open(reload);
    let changes = refreshed_change_count(reload);
    apply_github_tab_empty(reload, account_open, changes);
    reload.preview.show_none();
}

/// Bind Ctrl+C to Worklist copy only while that list is open.
/// A focused Tools terminal keeps Ctrl+C. An empty binding leaves Files-tree copy alone.
pub(crate) fn sync_worklist_copy_accel(window: &adw::ApplicationWindow, menu_open: bool) {
    let Some(app) = window.application() else {
        return;
    };
    let in_tools =
        gtk::prelude::RootExt::focus(window).is_some_and(|widget| focus_is_tools_widget(&widget));
    let accels = editor::worklist_copy_accel(menu_open, in_tools);
    app.set_accels_for_action("win.copy-worklist-path", accels);
    if let Some(action) = window.lookup_action("copy-worklist-path") {
        if let Some(simple) = action.downcast_ref::<gio::SimpleAction>() {
            simple.set_enabled(!accels.is_empty());
        }
    }
}

pub(crate) fn clear_sidebar_file_preview(reload: &HistoryReload) {
    match reload.sidebar_mode.get() {
        git::SidebarMode::Changes => {
            reload.changes.current.replace(None);
            reload.changes.stash_current.replace(None);
            clear_change_picks(reload);
            clear_conflict_preview(reload);
            paint_change_picks(reload);
            reload.preview.clear_stash_compare_chrome();
            let account_open = github_account_view_open(reload);
            let changes = refreshed_change_count(reload);
            apply_github_tab_empty(reload, account_open, changes);
            reload.preview.show_none();
            park_changes_cursor(reload);
        }
        git::SidebarMode::History => {
            clear_file_selection(&reload.selected_file, &reload.preview);
            if let Some(cursor) = reload.history_cursor.get() {
                apply_history_cursor(reload, cursor, false);
            }
        }
        git::SidebarMode::GitHub => {}
    }
    maybe_live_sidebar_switch(reload);
}

pub(crate) fn append_picker_list_nav_targets(list: &gtk::ListBox, out: &mut Vec<gtk::Widget>) {
    if !list.is_visible() {
        return;
    }
    let mut index = 0;
    while let Some(row) = list.row_at_index(index) {
        if row.is_visible() {
            out.push(row.clone().upcast());
            if row
                .downcast_ref::<adw::ExpanderRow>()
                .is_some_and(adw::ExpanderRow::is_expanded)
            {
                collect_nested_action_rows(row.upcast_ref(), out);
            }
        }
        index += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::{
        bind_click_leaves_terminal, conflict_already_open, conflict_row_highlight, focus_in_area,
        focus_is_text_input, github_conflict_preview, node_is_text_field, sidebar_capture_yields,
        GithubConflictPreview, FOCUS_AREAS,
    };
    use crate::git;
    use crate::pane::{self, ToolsTerminalKey};
    use adw::prelude::*;
    use gtk::gio::prelude::ListModelExt;
    use gtk::glib::object::ObjectExt;

    fn emit_press(click: &gtk::GestureClick) {
        let presses = 1_i32;
        let x = 4_f64;
        let y = 4_f64;
        click.emit_by_name::<()>("pressed", &[&presses, &x, &y]);
    }

    fn click_controller(host: &gtk::Widget) -> gtk::GestureClick {
        let model = host.observe_controllers();
        for index in 0..model.n_items() {
            if let Some(click) = model
                .item(index)
                .and_then(|item| item.downcast::<gtk::GestureClick>().ok())
            {
                return click;
            }
        }
        panic!("missing click");
    }

    fn terminal_has_keys(window: &gtk::Window) -> bool {
        let focused = gtk::prelude::RootExt::focus(&*window)
            .is_some_and(|widget| super::super::focus_is_tools_terminal(&widget));
        let decision = if focused {
            ToolsTerminalKey::Yield
        } else {
            ToolsTerminalKey::Pass
        };
        assert_eq!(pane::tools_terminal_key(focused), decision);
        focused
    }

    #[gtk::test]
    fn repo_editor_is_on_the_shared_list_and_detector() {
        let _ = adw::init();
        assert!(FOCUS_AREAS.contains(&"repo-editor"));
        let view = gtk::TextView::new();
        view.set_editable(true);
        view.add_css_class("repo-editor");
        let widget = view.upcast_ref::<gtk::Widget>();
        assert!(focus_in_area(widget));
        assert!(node_is_text_field(widget));
        assert!(focus_is_text_input(widget));
        let source = include_str!("sidebar.rs");
        let detector = ["fn node_is_", "text_field("].concat();
        let retired = ["fn node_is_", "yielded_text"].concat();
        assert_eq!(source.matches(detector.as_str()).count(), 1);
        assert!(!source.contains(&retired));
        assert!(source
            .contains("let enter_field = focus.as_ref().is_some_and(sidebar_text_keeps_policy)"));
        assert!(source.contains("focus.as_ref().is_some_and(focus_in_area)"));
        let window = include_str!("mod.rs");
        assert!(window.contains("bind_click_leaves_terminal(content_host.upcast_ref())"));
        assert!(window.contains("bind_click_leaves_terminal(history_pane.upcast_ref())"));
        assert!(window.contains("bind_click_leaves_terminal(header.upcast_ref())"));
    }

    #[gtk::test]
    fn click_on_preview_left_or_toolbar_leaves_the_terminal() {
        let _ = adw::init();
        let _permit = crate::test_support::window_permit();
        let terminal = gtk::TextView::new();
        terminal.add_css_class("tools-terminal");
        terminal.set_can_focus(true);
        terminal.set_size_request(80, 40);

        let preview_text = gtk::TextView::new();
        preview_text.set_editable(true);
        preview_text.add_css_class("repo-editor");
        preview_text.set_can_focus(true);
        preview_text.set_size_request(80, 40);
        let preview = gtk::Box::new(gtk::Orientation::Vertical, 0);
        preview.append(&preview_text);
        bind_click_leaves_terminal(preview.upcast_ref());

        let left = gtk::ListBox::new();
        left.set_can_focus(true);
        left.set_size_request(80, 40);
        left.append(&gtk::Label::new(Some("notes")));
        bind_click_leaves_terminal(left.upcast_ref());

        let tool = gtk::Button::with_label("Open");
        tool.set_can_focus(true);
        let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        toolbar.append(&tool);
        toolbar.set_size_request(80, 40);
        bind_click_leaves_terminal(toolbar.upcast_ref());

        let back = gtk::GestureClick::new();
        let terminal_focus = terminal.clone();
        back.connect_pressed(move |_, _, _, _| {
            let _ = terminal_focus.grab_focus();
        });
        terminal.add_controller(back.clone());

        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.append(&left);
        row.append(&preview);
        row.append(&terminal);
        let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        page.append(&toolbar);
        page.append(&row);
        let window = gtk::Window::new();
        window.set_child(Some(&page));
        let window = crate::test_support::TestWindow::adopt(window);
        window.present();
        let mapped = terminal.clone();
        crate::test_support::pump_until("terminal is mapped", move || mapped.is_mapped());

        let leave = |host: &gtk::Widget| {
            assert!(terminal.grab_focus());
            crate::test_support::drain_pending();
            assert!(terminal_has_keys(&window));
            emit_press(&click_controller(host));
            crate::test_support::drain_pending();
            assert!(
                !terminal_has_keys(&window),
                "click moves keys off the terminal"
            );
        };
        leave(preview.upcast_ref());
        assert_eq!(
            gtk::prelude::RootExt::focus(&*window).as_ref(),
            Some(preview_text.upcast_ref::<gtk::Widget>())
        );
        leave(left.upcast_ref());
        leave(toolbar.upcast_ref());
        assert_eq!(
            gtk::prelude::RootExt::focus(&*window).as_ref(),
            Some(tool.upcast_ref::<gtk::Widget>())
        );

        emit_press(&back);
        crate::test_support::drain_pending();
        assert!(
            terminal_has_keys(&window),
            "clicking the terminal gets keys"
        );
    }

    #[test]
    fn capture_yields_for_a_dialog_or_a_text_field() {
        assert!(sidebar_capture_yields(true, false));
        assert!(sidebar_capture_yields(false, true));
        assert!(sidebar_capture_yields(true, true));
        assert!(!sidebar_capture_yields(false, false));
    }

    #[test]
    fn selected_file_keeps_the_github_preview() {
        assert_eq!(
            github_conflict_preview(true, false, true),
            GithubConflictPreview::KeepFile
        );
        assert_eq!(
            github_conflict_preview(true, true, false),
            GithubConflictPreview::KeepFile
        );
        assert_eq!(
            github_conflict_preview(false, true, false),
            GithubConflictPreview::KeepConflict
        );
        assert_eq!(
            github_conflict_preview(false, true, true),
            GithubConflictPreview::KeepConflict
        );
        assert_eq!(
            github_conflict_preview(false, false, false),
            GithubConflictPreview::LeaveEmpty
        );
        assert_eq!(
            github_conflict_preview(false, false, true),
            GithubConflictPreview::OpenConflict
        );
    }

    #[test]
    fn conflict_row_stays_highlighted_without_a_reload() {
        assert!(conflict_row_highlight(false, true, "notes.md"));
        assert!(!conflict_row_highlight(true, true, "notes.md"));
        assert!(!conflict_row_highlight(false, false, "notes.md"));
        assert!(!conflict_row_highlight(false, true, ""));
        assert!(conflict_already_open(true, Some("notes.md"), "notes.md"));
        assert!(!conflict_already_open(true, Some("notes.md"), "other.md"));
        assert!(!conflict_already_open(false, Some("notes.md"), "notes.md"));
    }

    fn worktree_status(count: usize) -> git::WorktreeStatus {
        let entries = (0..count)
            .map(|index| git::StatusEntry {
                path: format!("note{index}.txt"),
                staged: None,
                unstaged: Some(git::StatusKind::Modified),
                renamed_from: None,
            })
            .collect();
        git::WorktreeStatus {
            entries,
            branch: Some("main".to_string()),
            detached: false,
            unborn: false,
            disk_stamps: Vec::new(),
        }
    }

    fn open_account(
        reload: &super::super::session::HistoryReload,
        count: usize,
    ) -> git::WorktreeStatus {
        let status = worktree_status(count);
        reload.sidebar_mode.set(git::SidebarMode::Changes);
        reload.changes.tab.set(crate::workdir::RepoTab::Commits);
        reload.changes.last.replace(Some(status.clone()));
        reload.changes.github_account_open.set(true);
        status
    }

    #[test]
    fn account_empty_copy_names_the_refresh_count() {
        assert_eq!(
            super::github_tab_empty_copy(true, Some(1)).0,
            "1 local change"
        );
        assert_eq!(
            super::github_tab_empty_copy(true, Some(4)).0,
            "4 local changes"
        );
        let (clean_title, clean_body) = super::github_tab_empty_copy(true, Some(0));
        assert_eq!(clean_title, "No local changes");
        assert_eq!(clean_body, "The working tree matches the current commit.");
        assert_ne!(
            super::github_tab_empty_copy(true, Some(2)).0,
            "Select a file"
        );
        assert_eq!(
            super::github_tab_empty_copy(false, Some(2)).0,
            "Select a file"
        );
    }

    #[gtk::test]
    fn account_view_clear_keeps_no_local_changes() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let _status = open_account(&reload, 0);
        reload.preview.set_empty_copy(
            "No local changes",
            "The working tree matches the current commit.",
        );
        super::clear_sidebar_file_preview(&reload);
        assert_eq!(reload.preview.empty.title().as_str(), "No local changes");
        assert_eq!(
            reload.preview.empty.description().as_deref(),
            Some("The working tree matches the current commit.")
        );
    }

    #[gtk::test]
    fn account_view_dirty_names_the_change_count() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let one = open_account(&reload, 1);
        reload.preview.set_empty_copy(
            "Select a file",
            "Choose a path in the sidebar to compare before and after.",
        );
        super::clear_sidebar_file_preview(&reload);
        assert_eq!(reload.preview.empty.title().as_str(), "1 local change");
        reload.preview.set_empty_copy(
            "Select a file",
            "Choose a path in the sidebar to compare before and after.",
        );
        super::deselect_change_file_preview(&reload);
        assert_eq!(reload.preview.empty.title().as_str(), "1 local change");
        reload.preview.set_empty_copy(
            "Select a file",
            "Choose a path in the sidebar to compare before and after.",
        );
        super::paint_github_tab_preview(&reload, &one);
        assert_eq!(reload.preview.empty.title().as_str(), "1 local change");

        let many = open_account(&reload, 4);
        reload.preview.set_empty_copy(
            "Select a file",
            "Choose a path in the sidebar to compare before and after.",
        );
        super::sync_changes_layout(&reload, &many);
        assert_eq!(reload.preview.empty.title().as_str(), "4 local changes");
        super::clear_sidebar_file_preview(&reload);
        assert_eq!(reload.preview.empty.title().as_str(), "4 local changes");
        super::deselect_change_file_preview(&reload);
        assert_eq!(reload.preview.empty.title().as_str(), "4 local changes");
        super::paint_github_tab_preview(&reload, &many);
        assert_eq!(reload.preview.empty.title().as_str(), "4 local changes");
    }

    #[test]
    fn history_empty_copy_is_the_only_history_sentence() {
        const SIDEBAR: &str = include_str!("sidebar.rs");
        const TREE: &str = include_str!("../../host/linux/common/ui/files_tree.rs");
        const WINDOW: &str = include_str!("mod.rs");
        let body = [
            "Expand a commit and choose a file ",
            "to compare before and after.",
        ]
        .concat();
        assert_eq!(SIDEBAR.matches(body.as_str()).count(), 1);
        assert_eq!(TREE.matches(body.as_str()).count(), 0);
        assert_eq!(WINDOW.matches(body.as_str()).count(), 0);
        let owner = SIDEBAR.find("fn history_empty_copy").expect("owner");
        assert!(SIDEBAR[owner..owner + 320].contains(body.as_str()));
        assert!(TREE.contains("history_empty_copy()"));
        assert!(WINDOW.contains("history_empty_copy()"));
        assert!(SIDEBAR.matches("history_empty_copy()").count() >= 2);
        let (title, owned) = super::history_empty_copy();
        assert_eq!(title, "Select a file");
        assert_eq!(owned, body);
    }

    #[gtk::test]
    fn unchanged_account_title_does_not_repaint() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let status = open_account(&reload, 2);
        let body = "The working tree has changes since the current commit.";
        reload.preview.set_empty_copy("2 local changes", body);
        super::sync_changes_layout(&reload, &status);
        super::paint_github_tab_preview(&reload, &status);
        assert_eq!(reload.preview.empty.title().as_str(), "2 local changes");
        assert_eq!(reload.preview.empty.description().as_deref(), Some(body));

        let (history_title, history_body) = super::history_empty_copy();
        reload
            .preview
            .set_empty_copy("2 local changes", history_body);
        super::sync_changes_layout(&reload, &status);
        super::paint_github_tab_preview(&reload, &status);
        assert_eq!(reload.preview.empty.title().as_str(), "2 local changes");
        assert_eq!(reload.preview.empty.description().as_deref(), Some(body));

        reload.changes.github_account_open.set(false);
        reload.preview.set_empty_copy(history_title, history_body);
        super::paint_github_tab_preview(&reload, &status);
        assert_eq!(reload.preview.empty.title().as_str(), "Select a file");
        assert_eq!(
            reload.preview.empty.description().as_deref(),
            Some("Choose a path in the sidebar to compare before and after.")
        );
    }
}
