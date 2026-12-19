//! history list helpers for the window shell.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::glib::prelude::StaticType;
use gtk::prelude::{AdjustmentExt, ButtonExt, Cast, WidgetExt};

use super::*;
use crate::git::{self, BranchInfo, CommitFile, CommitInfo};

use super::session::{HistoryCursor, HistoryPageEvent, HistoryReload};
pub(crate) fn restore_change_preview(reload: &HistoryReload, status: &git::WorktreeStatus) {
    if reload.editor.versions.is_active() {
        return;
    }
    if stash_review_holds_preview(reload)
        || stash_files_view_open(reload)
        || github_account_view_open(reload)
    {
        return;
    }
    if reload.changes.change_picks.borrow().len() >= 2 {
        show_multi_pick_empty(reload);
        return;
    }
    let Some((path, last)) = reload.changes.current.borrow().clone() else {
        clamp_changes_cursor(reload);
        park_changes_cursor(reload);
        reload.preview.show_none();
        return;
    };
    let Some(entry) = status.entries.iter().find(|entry| entry.path == path) else {
        reload.changes.current.replace(None);
        clamp_changes_cursor(reload);
        park_changes_cursor(reload);
        reload.preview.show_none();
        return;
    };
    let Some(side) = change_preview_side(entry, last) else {
        reload.changes.current.replace(None);
        clamp_changes_cursor(reload);
        park_changes_cursor(reload);
        reload.preview.show_none();
        return;
    };
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    clear_change_row_highlights(reload);
    let list = match side {
        git::StatusSide::Unstaged => &reload.changes.unstaged,
        git::StatusSide::Staged => &reload.changes.staged,
    };
    highlight_change_row(list, &path);
    reload.changes.current.replace(Some((path.clone(), side)));
    reload.changes.cursor.replace(Some((path.clone(), side)));
    match git::load_worktree_sides(&repo, Path::new(&path), side) {
        Ok(sides) => {
            reload.preview.use_preview_line_counts(true);
            reload.preview.show_sides_if_changed(&sides);
        }
        Err(_) => reload.preview.show_none(),
    }
}

pub(crate) fn apply_branch_filter(reload: &HistoryReload, name: &str) {
    if reload.selected_branch.borrow().as_deref() == Some(name) {
        return;
    }
    if reload.opened_repo.borrow().is_none() {
        return;
    }
    *reload.selected_branch.borrow_mut() = Some(name.to_string());
    request_history_page(reload, None, true);
}

/// Load one newest-first page. Opens its own `git2::Repository` (worker-safe).
pub(crate) fn fetch_commit_page(
    path: &Path,
    branch: Option<&str>,
    after: Option<&str>,
) -> Result<git::CommitWalkPage, String> {
    match branch {
        Some(name) if name == VIEW_ALL_LABEL => {
            git::load_all_branch_commits_page(path, after, HISTORY_PAGE_SIZE)
        }
        Some(name) => git::load_commits_for_branch_page(path, name, after, HISTORY_PAGE_SIZE),
        None => git::load_commits_page(path, after, HISTORY_PAGE_SIZE),
    }
    .map_err(|err| err.to_string())
}

#[must_use]
pub(crate) fn history_page_is_current(event_gen: u64, current_gen: u64, repo_open: bool) -> bool {
    repo_open && event_gen == current_gen
}

#[must_use]
pub(crate) fn history_concat_page(
    stored: &[git::CommitInfo],
    page: &[git::CommitInfo],
    after: Option<&str>,
) -> Option<Vec<git::CommitInfo>> {
    match after {
        None => Some(page.to_vec()),
        Some(after_id) => {
            if stored.last().map(|commit| commit.id.as_str()) != Some(after_id) {
                return None;
            }
            let mut out = stored.to_vec();
            out.extend(page.iter().cloned());
            Some(out)
        }
    }
}

#[must_use]
pub(crate) fn history_oids_match_prefix(
    stored: &[git::CommitInfo],
    incoming: &[git::CommitInfo],
) -> bool {
    !incoming.is_empty()
        && incoming.len() <= stored.len()
        && incoming
            .iter()
            .zip(stored.iter())
            .all(|(left, right)| left.id == right.id)
}

pub(crate) fn request_history_refresh(reload: &HistoryReload) {
    reload
        .history_gen
        .set(reload.history_gen.get().wrapping_add(1));
    reload.history_exhausted.set(false);
    request_history_page(reload, None, false);
    super::arm_history_drain(reload);
}

pub(crate) fn request_history_page(reload: &HistoryReload, after: Option<String>, reset: bool) {
    if reset {
        reload
            .history_gen
            .set(reload.history_gen.get().wrapping_add(1));
        reload.history_exhausted.set(false);
        reload.history_ready.set(false);
        replace_rows(&[], reload);
    } else if after.is_some() && (reload.history_inflight.get() || reload.history_exhausted.get()) {
        return;
    }
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let branch = reload.selected_branch.borrow().clone();
    let gen = reload.history_gen.get();
    reload.history_inflight.set(true);
    super::arm_history_drain(reload);
    let tx = reload.history_tx.clone();
    std::thread::spawn(move || {
        let result = fetch_commit_page(&path, branch.as_deref(), after.as_deref());
        let _ = tx.send(HistoryPageEvent { gen, after, result });
    });
}

pub(crate) fn apply_history_page_event(reload: &HistoryReload, event: HistoryPageEvent) {
    if !history_page_is_current(
        event.gen,
        reload.history_gen.get(),
        reload.opened_repo.borrow().is_some(),
    ) {
        return;
    }
    reload.history_inflight.set(false);
    match event.result {
        Ok(page) => {
            let cursor = reload.history_cursor.get();
            let next = {
                let stored = reload.stored.borrow();
                history_concat_page(&stored, &page.commits, event.after.as_deref())
            };
            let Some(next) = next else {
                return;
            };
            if event.after.is_none() {
                let skip = history_oids_match_prefix(&reload.stored.borrow(), &page.commits);
                if skip {
                    reload.history_ready.set(true);
                } else {
                    replace_rows(&next, reload);
                    reload.history_ready.set(true);
                    restore_history_place(reload);
                }
            } else {
                *reload.stored.borrow_mut() = next;
                reload.history_cursor.set(cursor);
                apply_history_window(
                    reload,
                    history_first_visible(reload),
                    history_visible_count(reload),
                    false,
                );
            }
            reload.history_exhausted.set(page.exhausted);
            reveal_pending_history_commit(reload);
            maybe_request_history_more(reload);
        }
        Err(err) => {
            if event.after.is_none() {
                reload.history_ready.set(false);
            }
            reload.post_toast(adw::Toast::new(&format!("Could not list history: {err}")));
        }
    }
}

fn restore_history_place(reload: &HistoryReload) {
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let Some(view) = reload.repo_views.borrow().get(&path).cloned() else {
        return;
    };
    if view.tab != crate::workdir::RepoTab::History {
        return;
    }
    let Some(commit) = view.history_commit else {
        return;
    };
    if view.history_file.is_some() {
        history_ensure_visible(reload, commit);
        if let Some(expander) = history_expander_at(reload, commit) {
            expander.set_expanded(true);
        }
    }
    apply_history_cursor(
        reload,
        HistoryCursor {
            commit,
            file: view.history_file,
        },
        view.history_file.is_some(),
    );
}

fn maybe_request_history_more(reload: &HistoryReload) {
    if reload.history_exhausted.get() || reload.history_inflight.get() {
        return;
    }
    let stored_len = reload.stored.borrow().len();
    if stored_len == 0 {
        return;
    }
    let end = reload.history_window.get().1;
    if end + HISTORY_OVERSCAN < stored_len {
        return;
    }
    let after = reload
        .stored
        .borrow()
        .last()
        .map(|commit| commit.id.clone());
    request_history_page(reload, after, false);
}

pub(crate) fn select_named_branch(reload: &HistoryReload, name: &str) {
    if reload.selected_branch.borrow().as_deref() == Some(name) {
        return;
    }
    let Some(model) = reload.branches.model() else {
        return;
    };
    let Ok(list) = model.downcast::<gtk::StringList>() else {
        return;
    };
    for i in 0..list.n_items() {
        if list.string(i).is_some_and(|item| item.as_str() == name) {
            reload.branches.set_selected(i);
            return;
        }
    }
}

pub(crate) fn maybe_select_changes_branch(reload: &HistoryReload) {
    let Some(name) = reload
        .changes
        .last
        .borrow()
        .as_ref()
        .and_then(git::changes_auto_branch)
        .map(str::to_owned)
    else {
        return;
    };
    select_named_branch(reload, &name);
}

pub(crate) fn fill_branch_dropdown(
    branches: &[BranchInfo],
    selected: Option<&str>,
    reload: &HistoryReload,
) {
    reload.ignore_branch.set(true);
    let mut names: Vec<&str> = branches.iter().map(|branch| branch.name.as_str()).collect();
    names.push(VIEW_ALL_LABEL);
    reload
        .branches
        .set_model(Some(&gtk::StringList::new(&names)));
    let index = selected
        .and_then(|name| names.iter().position(|item| *item == name))
        .unwrap_or(0);
    *reload.selected_branch.borrow_mut() = names.get(index).map(|name| (*name).to_string());
    reload.branches.set_selected(index as u32);
    reload.branches.set_sensitive(true);
    reload.ignore_branch.set(false);
}

pub(crate) fn dropdown_branch_name(dropdown: &gtk::DropDown) -> Option<String> {
    dropdown
        .selected_item()
        .and_then(|item| item.downcast::<gtk::StringObject>().ok())
        .map(|item| item.string().as_str().to_string())
}

pub(crate) fn ensure_history_rows(reload: &HistoryReload) {
    if reload.history_ready.get() || reload.history_inflight.get() {
        return;
    }
    request_history_page(reload, None, true);
}

pub(crate) const HISTORY_PAGE_SIZE: usize = 256;
pub(crate) const HISTORY_OVERSCAN: usize = 24;
pub(crate) const HISTORY_VISIBLE_FALLBACK: usize = 16;
pub(crate) const HISTORY_ROW_FALLBACK: i32 = 48;

/// Half-open stored indices to instantiate (viewport plus overscan).
#[must_use]
pub(crate) fn history_window_range(
    first_visible: usize,
    visible_count: usize,
    overscan: usize,
    stored_len: usize,
) -> std::ops::Range<usize> {
    if stored_len == 0 {
        return 0..0;
    }
    let start = first_visible.saturating_sub(overscan);
    let vis_end = first_visible.saturating_add(visible_count.max(1));
    let end = vis_end.saturating_add(overscan).min(stored_len);
    start.min(stored_len)..end
}

pub(crate) fn replace_rows(commits: &[CommitInfo], reload: &HistoryReload) {
    if reload.selected_branch.borrow().as_deref() == Some(VIEW_ALL_LABEL) {
        reload.list.add_css_class("view-all");
    } else {
        reload.list.remove_css_class("view-all");
    }
    *reload.stored.borrow_mut() = commits.to_vec();
    reload.history_filled.borrow_mut().clear();
    reload.history_open.set(None);
    reload.history_open_extra.set(0);
    reload.history_cursor.set(None);
    reload.history_window.set((0, 0));
    reload.expanders.borrow_mut().clear();
    if let Some(row) = reload.selected_file.borrow_mut().take() {
        row.remove_css_class("selected");
    }
    bind_history_scroll(reload);
    apply_history_window(reload, 0, history_visible_count(reload), true);
}

pub(crate) fn history_expander_at(
    reload: &HistoryReload,
    stored: usize,
) -> Option<adw::ExpanderRow> {
    let (start, end) = reload.history_window.get();
    if stored < start || stored >= end {
        return None;
    }
    reload.expanders.borrow().get(stored - start).cloned()
}

fn history_scrolled(reload: &HistoryReload) -> Option<gtk::ScrolledWindow> {
    reload
        .list
        .ancestor(gtk::ScrolledWindow::static_type())
        .and_then(|widget| widget.downcast::<gtk::ScrolledWindow>().ok())
}

fn collapsed_sample_height(reload: &HistoryReload) -> i32 {
    let rows = reload.expanders.borrow();
    let mut height = 0;
    for row in rows.iter() {
        if !row.is_expanded() {
            height = row.height();
            break;
        }
    }
    height
}

fn history_row_px(reload: &HistoryReload) -> i32 {
    let stored = reload.history_row_height.get();
    if stored > 8 {
        return stored;
    }
    let live = collapsed_sample_height(reload);
    if live > 8 {
        reload.history_row_height.set(live);
        live
    } else {
        HISTORY_ROW_FALLBACK
    }
}

fn history_open_extent(reload: &HistoryReload) -> Option<HistoryOpenExtent> {
    let index = reload.history_open.get()?;
    let extra_px = reload.history_open_extra.get();
    if extra_px <= 0 {
        None
    } else {
        Some(HistoryOpenExtent { index, extra_px })
    }
}

fn note_open_extra(reload: &HistoryReload, row: &adw::ExpanderRow) {
    if !row.is_expanded() {
        return;
    }
    let width = row.width();
    if width <= 1 {
        return;
    }
    // A wide allocation is already past the minimum. Do not measure the row
    // on the scroll path; a for-size of 1 is what GTK warns about.
    let min_width = if width >= 64 {
        2
    } else {
        row.measure(gtk::Orientation::Horizontal, -1).0
    };
    let Some(extra) =
        history_allocated_extra(width, min_width, row.height(), history_row_px(reload))
    else {
        return;
    };
    reload.history_open_extra.set(extra);
}

fn history_open_anchor(reload: &HistoryReload) -> Option<(usize, f64, f64)> {
    let index = reload.history_open.get()?;
    let row = history_expander_at(reload, index)?;
    let bounds = row.compute_bounds(&reload.list)?;
    let top = f64::from(bounds.y());
    let bottom = top + f64::from(bounds.height());
    if bounds.height() <= 0.0 {
        None
    } else {
        Some((index, top, bottom))
    }
}

fn history_scroll_first(reload: &HistoryReload, scroll_value: f64, row_px: f64) -> usize {
    if let Some(row) = reload
        .history_open
        .get()
        .and_then(|index| history_expander_at(reload, index))
    {
        note_open_extra(reload, &row);
    }
    let anchor = history_open_anchor(reload);
    history_first_visible_anchored(
        scroll_value,
        row_px,
        anchor.map(|(index, _, _)| index),
        history_open_extent(reload),
        anchor.map(|(_, top, _)| top),
        anchor.map(|(_, _, bottom)| bottom),
    )
}

fn schedule_open_extra(reload: &HistoryReload, row: &adw::ExpanderRow) {
    note_open_extra(reload, row);
    let reload = reload.clone();
    let row = row.clone();
    glib::idle_add_local_once(move || {
        if row.is_expanded() {
            note_open_extra(&reload, &row);
        }
    });
}

fn history_visible_count(reload: &HistoryReload) -> usize {
    let row = history_row_px(reload);
    let page = history_scrolled(reload)
        .map(|scroll| scroll.vadjustment().page_size() as i32)
        .unwrap_or(0);
    if page <= 0 {
        HISTORY_VISIBLE_FALLBACK
    } else {
        (page / row).max(1) as usize
    }
}

/// One open commit taller than a collapsed row by `extra_px`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HistoryOpenExtent {
    pub index: usize,
    pub extra_px: i32,
}

/// First stored index at the top of the viewport from a scroll offset.
#[must_use]
pub(crate) fn history_first_visible_index(scroll_value: f64, row_px: f64) -> usize {
    if row_px <= 0.0 {
        0
    } else {
        (scroll_value / row_px).floor().max(0.0) as usize
    }
}

/// First stored index at `scroll_value`. Pixels inside an open file list stay on that commit.
#[must_use]
pub(crate) fn history_first_visible_with_open(
    scroll_value: f64,
    row_px: f64,
    open: Option<HistoryOpenExtent>,
) -> usize {
    if row_px <= 0.0 || scroll_value <= 0.0 {
        return 0;
    }
    let Some(open) = open.filter(|open| open.extra_px > 0) else {
        return history_first_visible_index(scroll_value, row_px);
    };
    let extra = f64::from(open.extra_px);
    let top = open.index as f64 * row_px;
    let bottom = top + row_px + extra;
    if scroll_value < top {
        return history_first_visible_index(scroll_value, row_px);
    }
    if scroll_value < bottom {
        return open.index;
    }
    history_first_visible_index(scroll_value - extra, row_px)
}

/// Extra pixels of an open commit, taken from a real allocation only.
/// A width below the row's minimum is not measured.
#[must_use]
pub(crate) fn history_allocated_extra(
    width: i32,
    min_width: i32,
    height: i32,
    row_px: i32,
) -> Option<i32> {
    if width < min_width.max(2) || height <= row_px {
        None
    } else {
        Some(height.saturating_sub(row_px))
    }
}

/// First visible commit. A live open row holds the viewport even when its extra height is not stored yet.
#[must_use]
pub(crate) fn history_first_visible_anchored(
    scroll_value: f64,
    row_px: f64,
    open_index: Option<usize>,
    open: Option<HistoryOpenExtent>,
    row_top: Option<f64>,
    row_bottom: Option<f64>,
) -> usize {
    if let (Some(index), Some(top), Some(bottom)) = (open_index, row_top, row_bottom) {
        if bottom > top && scroll_value >= top && scroll_value < bottom {
            return index;
        }
    }
    history_first_visible_with_open(scroll_value, row_px, open)
}

/// Pixel height of stored commits `start..end`, including an open file list in that range.
#[must_use]
pub(crate) fn history_span_px(
    start: usize,
    end: usize,
    row_px: i32,
    open: Option<HistoryOpenExtent>,
) -> i32 {
    if end <= start {
        return 0;
    }
    let mut px = (end - start) as i32 * row_px.max(0);
    if let Some(open) = open.filter(|open| open.extra_px > 0) {
        if open.index >= start && open.index < end {
            px = px.saturating_add(open.extra_px);
        }
    }
    px
}

fn history_first_visible(reload: &HistoryReload) -> usize {
    let row = history_row_px(reload) as f64;
    history_scrolled(reload)
        .map(|scroll| history_scroll_first(reload, scroll.vadjustment().value(), row))
        .unwrap_or(0)
}

/// True when the painted expander window still covers the viewport.
#[must_use]
pub(crate) fn history_viewport_covers(
    first_visible: usize,
    visible_count: usize,
    window: (usize, usize),
) -> bool {
    if window.0 >= window.1 {
        return false;
    }
    let vis_end = first_visible.saturating_add(visible_count.max(1));
    first_visible >= window.0 && vis_end <= window.1
}

fn bind_history_scroll(reload: &HistoryReload) {
    if reload.history_scroll_bound.get() {
        return;
    }
    let Some(scroll) = history_scrolled(reload) else {
        return;
    };
    reload.history_scroll_bound.set(true);
    scroll.vadjustment().connect_value_changed(clone!(
        #[strong]
        reload,
        move |adj| {
            if reload.history_window_lock.get() {
                return;
            }
            reload.history_scroll_pin.set(None);
            let row = history_row_px(&reload) as f64;
            if row <= 0.0 {
                return;
            }
            let first = history_scroll_first(&reload, adj.value(), row);
            let vis = (adj.page_size() / row).ceil().max(1.0) as usize;
            apply_history_window(&reload, first, vis, false);
            maybe_request_history_more(&reload);
        }
    ));
}

fn history_spacer_row(px: i32) -> gtk::ListBoxRow {
    let px = px.max(0);
    let filler = gtk::Box::new(gtk::Orientation::Vertical, 0);
    filler.set_height_request(px);
    let row = gtk::ListBoxRow::builder()
        .activatable(false)
        .selectable(false)
        .css_classes(["history-spacer"])
        .child(&filler)
        .build();
    row.set_focusable(false);
    row.set_height_request(px);
    row
}

fn history_trailing_spacer(list: &gtk::ListBox) -> Option<gtk::ListBoxRow> {
    list.last_child()
        .and_then(|widget| widget.downcast::<gtk::ListBoxRow>().ok())
        .filter(|row| row.has_css_class("history-spacer"))
}

fn set_spacer_px(row: &gtk::ListBoxRow, px: i32) {
    let px = px.max(0);
    row.set_height_request(px);
    if let Some(child) = row.child() {
        child.set_height_request(px);
    }
}

fn history_sync_end_spacer(reload: &HistoryReload, end: usize, stored_len: usize) {
    let bot_px = history_span_px(
        end,
        stored_len,
        history_row_px(reload),
        history_open_extent(reload),
    );
    match history_trailing_spacer(&reload.list) {
        Some(row) if bot_px > 0 => set_spacer_px(&row, bot_px),
        Some(row) => reload.list.remove(&row),
        None if bot_px > 0 => reload.list.append(&history_spacer_row(bot_px)),
        None => {}
    }
}

fn history_append_window_rows(reload: &HistoryReload, from: usize, to: usize) {
    let slice: Vec<CommitInfo> = {
        let stored = reload.stored.borrow();
        if from >= to || to > stored.len() {
            return;
        }
        stored[from..to].to_vec()
    };
    if let Some(spacer) = history_trailing_spacer(&reload.list) {
        reload.list.remove(&spacer);
    }
    let open = reload.history_open.get();
    for (offset, commit) in slice.iter().enumerate() {
        let stored_index = from + offset;
        let row = commit_expander(commit, stored_index, reload);
        if open == Some(stored_index) {
            row.set_expanded(true);
        }
        reload.list.append(&row);
        reload.expanders.borrow_mut().push(row);
    }
}

fn restore_history_scroll_value(reload: &HistoryReload, value: f64) {
    let Some(scroll) = history_scrolled(reload) else {
        return;
    };
    let adj = scroll.vadjustment();
    let page = adj.page_size();
    let max = (adj.upper() - page).max(0.0);
    reload.history_window_lock.set(true);
    adj.set_value(value.clamp(0.0, max));
    reload.history_window_lock.set(false);
}

fn queue_history_row_measure(reload: &HistoryReload) {
    if reload.history_row_height.get() > 8 {
        return;
    }
    let reload = reload.clone();
    glib::idle_add_local_once(move || {
        let live = collapsed_sample_height(&reload);
        if live > 8 {
            reload.history_row_height.set(live);
            apply_history_window(
                &reload,
                history_first_visible(&reload),
                history_visible_count(&reload),
                true,
            );
        }
    });
}

pub(crate) fn apply_history_window(
    reload: &HistoryReload,
    first_visible: usize,
    visible_count: usize,
    force: bool,
) {
    let stored_len = reload.stored.borrow().len();
    let range = history_window_range(first_visible, visible_count, HISTORY_OVERSCAN, stored_len);
    let current = reload.history_window.get();
    if !force && history_viewport_covers(first_visible, visible_count, current) {
        if current.0 == range.start && range.end > current.1 {
            history_append_window_rows(reload, current.1, range.end);
            reload.history_window.set((current.0, range.end));
        }
        history_sync_end_spacer(reload, reload.history_window.get().1, stored_len);
        return;
    }
    if !force
        && current.0 == range.start
        && current.1 <= range.end
        && current.1 > current.0
        && !reload.expanders.borrow().is_empty()
    {
        if current.1 < range.end {
            history_append_window_rows(reload, current.1, range.end);
        }
        history_sync_end_spacer(reload, range.end, stored_len);
        reload.history_window.set((range.start, range.end));
        return;
    }
    if !force && current == (range.start, range.end) {
        history_sync_end_spacer(reload, range.end, stored_len);
        return;
    }
    let slice: Vec<CommitInfo> = reload.stored.borrow()[range.clone()].to_vec();
    let adj = history_scrolled(reload).map(|scroll| scroll.vadjustment());
    let captured = adj.as_ref().map(gtk::Adjustment::value).unwrap_or(0.0);
    let value = reload.history_scroll_pin.get().unwrap_or(captured);
    reload.history_window_lock.set(true);
    reload.list.remove_all();
    reload.expanders.borrow_mut().clear();
    reload.history_filled.borrow_mut().clear();
    let row_h = history_row_px(reload);
    let extent = history_open_extent(reload);
    if range.start > 0 {
        reload.list.append(&history_spacer_row(history_span_px(
            0,
            range.start,
            row_h,
            extent,
        )));
    }
    let open = reload.history_open.get();
    for (offset, commit) in slice.iter().enumerate() {
        let stored_index = range.start + offset;
        let row = commit_expander(commit, stored_index, reload);
        if open == Some(stored_index) {
            row.set_expanded(true);
        }
        reload.list.append(&row);
        reload.expanders.borrow_mut().push(row);
    }
    if range.end < stored_len {
        let extent = history_open_extent(reload);
        reload.list.append(&history_spacer_row(history_span_px(
            range.end, stored_len, row_h, extent,
        )));
    }
    reload.history_window.set((range.start, range.end));
    if let Some(adj) = adj {
        let extent = history_open_extent(reload);
        let total = f64::from(history_span_px(0, stored_len, row_h, extent));
        let page = adj.page_size();
        adj.set_upper(total.max(page));
        adj.set_value(value.clamp(0.0, (adj.upper() - page).max(0.0)));
    }
    reload.history_window_lock.set(false);
    restore_history_scroll_value(reload, value);
    let reload_idle = reload.clone();
    glib::idle_add_local_once(move || {
        restore_history_scroll_value(&reload_idle, value);
    });
    queue_history_row_measure(reload);
}

/// What to do while searching History for one commit id.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum HistoryRevealStep {
    Open(usize),
    /// First page has not arrived yet.
    Wait,
    LoadMore,
    /// Current branch filter does not contain it. Switch to the checkout.
    RetryBranch,
    Missing,
}

/// `other_branch` is a named branch that is not the checked-out branch.
#[must_use]
pub(crate) fn history_reveal_step(
    found: Option<usize>,
    ready: bool,
    exhausted: bool,
    inflight: bool,
    other_branch: bool,
    retried: bool,
) -> HistoryRevealStep {
    if let Some(index) = found {
        return HistoryRevealStep::Open(index);
    }
    if !ready || inflight {
        return HistoryRevealStep::Wait;
    }
    if !exhausted {
        return HistoryRevealStep::LoadMore;
    }
    if other_branch && !retried {
        return HistoryRevealStep::RetryBranch;
    }
    HistoryRevealStep::Missing
}

/// Switch to History and expand `commit_id` once that page is loaded.
pub(crate) fn open_history_commit(reload: &HistoryReload, commit_id: &str) {
    let commit_id = commit_id.trim();
    if commit_id.is_empty() {
        return;
    }
    reload.preview.dismiss_version_message();
    *reload.history_reveal_id.borrow_mut() = Some(commit_id.to_string());
    reload.history_reveal_retried.set(false);
    activate_history_tab(reload);
    if reload.changes.tab.get() != crate::workdir::RepoTab::History {
        reload.history_reveal_id.replace(None);
        reload.history_reveal_retried.set(false);
    }
}

pub(crate) fn reveal_pending_history_commit(reload: &HistoryReload) {
    let Some(id) = reload.history_reveal_id.borrow().clone() else {
        return;
    };
    let found = reload
        .stored
        .borrow()
        .iter()
        .position(|commit| commit.id == id);
    let other_branch = reload.history_exhausted.get()
        && reload
            .selected_branch
            .borrow()
            .as_deref()
            .is_some_and(|name| {
                name != VIEW_ALL_LABEL
                    && reload
                        .opened_repo
                        .borrow()
                        .as_ref()
                        .and_then(|path| checked_out_branch_name(path))
                        .as_deref()
                        != Some(name)
            });
    match history_reveal_step(
        found,
        reload.history_ready.get(),
        reload.history_exhausted.get(),
        reload.history_inflight.get(),
        other_branch,
        reload.history_reveal_retried.get(),
    ) {
        HistoryRevealStep::Open(index) => {
            reload.history_reveal_id.replace(None);
            reload.history_reveal_retried.set(false);
            open_stored_history_commit(reload, index);
        }
        HistoryRevealStep::Wait => {}
        HistoryRevealStep::LoadMore => {
            let after = reload
                .stored
                .borrow()
                .last()
                .map(|commit| commit.id.clone());
            request_history_page(reload, after, false);
        }
        HistoryRevealStep::RetryBranch => {
            reload.history_reveal_retried.set(true);
            let switched = reload
                .opened_repo
                .borrow()
                .as_ref()
                .and_then(|path| checked_out_branch_name(path))
                .is_some_and(|name| {
                    let before = reload.selected_branch.borrow().clone();
                    select_named_branch(reload, &name);
                    reload.selected_branch.borrow().as_deref() != before.as_deref()
                });
            if !switched {
                finish_history_reveal_missing(reload);
            }
        }
        HistoryRevealStep::Missing => finish_history_reveal_missing(reload),
    }
}

fn checked_out_branch_name(path: &Path) -> Option<String> {
    git::load_local_branches(path)
        .ok()?
        .into_iter()
        .find(|branch| branch.is_head)
        .map(|branch| branch.name)
}

fn open_stored_history_commit(reload: &HistoryReload, index: usize) {
    reload.history_open.set(Some(index));
    scroll_history_to_stored(reload, index);
    if let Some(row) = history_expander_at(reload, index) {
        row.set_expanded(true);
    }
    apply_history_cursor(
        reload,
        HistoryCursor {
            commit: index,
            file: None,
        },
        false,
    );
    // Focus and the list rebuild both move the adjustment. Place the
    // commit again after those, and once more on idle.
    scroll_history_to_stored(reload, index);
}

/// Pixel offset of a stored History row when every row is `row_px` tall.
#[must_use]
pub(crate) fn history_reveal_scroll_px(index: usize, row_px: i32) -> f64 {
    f64::from(row_px.max(1)) * index as f64
}

/// Scroll target so the commit's top meets the list viewport.
/// A live allocation wins. `0` from an unallocated later row falls back
/// to the uniform-row estimate.
#[must_use]
pub(crate) fn history_commit_scroll_y(
    bounds_y: Option<f64>,
    index: usize,
    row_px: i32,
    open: Option<HistoryOpenExtent>,
) -> f64 {
    if let Some(y) = bounds_y {
        if y > 0.0 || index == 0 {
            return y.max(0.0);
        }
    }
    let mut y = history_reveal_scroll_px(index, row_px);
    if let Some(open) = open.filter(|open| open.extra_px > 0 && open.index < index) {
        y += f64::from(open.extra_px);
    }
    y
}

fn history_commit_top_px(reload: &HistoryReload, stored: usize) -> f64 {
    let bounds_y = history_expander_at(reload, stored).and_then(|row| {
        row.compute_bounds(&reload.list)
            .map(|bounds| f64::from(bounds.y()))
    });
    history_commit_scroll_y(
        bounds_y,
        stored,
        history_row_px(reload),
        history_open_extent(reload),
    )
}

fn place_history_scroll(reload: &HistoryReload, px: f64) {
    let Some(scroll) = history_scrolled(reload) else {
        return;
    };
    let adj = scroll.vadjustment();
    let max = (adj.upper() - adj.page_size()).max(0.0);
    reload.history_window_lock.set(true);
    adj.set_value(px.clamp(0.0, max));
    reload.history_window_lock.set(false);
}

fn finish_history_reveal_missing(reload: &HistoryReload) {
    reload.history_reveal_id.replace(None);
    reload.history_reveal_retried.set(false);
    reload.post_toast(adw::Toast::new("That commit is not in this history."));
}

pub(crate) fn history_ensure_visible(reload: &HistoryReload, stored: usize) {
    let (start, end) = reload.history_window.get();
    if stored >= start && stored < end {
        return;
    }
    scroll_history_to_stored(reload, stored);
}

fn scroll_history_to_stored(reload: &HistoryReload, stored: usize) {
    let px = history_commit_top_px(reload, stored);
    reload.history_scroll_pin.set(Some(px));
    let (start, end) = reload.history_window.get();
    if stored < start || stored >= end {
        let vis = history_visible_count(reload);
        let first = stored.saturating_sub(vis / 2);
        apply_history_window(reload, first, vis, false);
    }
    place_history_scroll(reload, px);
    let reload = reload.clone();
    glib::idle_add_local_once(move || {
        let Some(_) = reload.history_scroll_pin.take() else {
            return;
        };
        // Allocation is ready here, so the row top meets the viewport
        // under the tab bar instead of the uniform-row estimate.
        place_history_scroll(&reload, history_commit_top_px(&reload, stored));
    });
}

/// History expander copy is plain text (`use-markup` off). Do not Pango-escape:
/// with markup off, `&amp;` shows as a literal.
pub(crate) fn history_expander_subtitle(subject: &str) -> &str {
    subject
}

pub(crate) fn commit_expander(
    commit: &CommitInfo,
    stored_index: usize,
    reload: &HistoryReload,
) -> adw::ExpanderRow {
    let row = adw::ExpanderRow::builder()
        .use_markup(false)
        .title(format!(
            "{}  {}",
            format_commit_time(commit.time_seconds),
            commit.short_id
        ))
        .title_lines(1)
        .subtitle_lines(1)
        .expanded(false)
        .enable_expansion(true)
        .build();
    // Builder construct properties apply together; subtitle at construct still
    // hits Pango while use-markup is default true. Set it after build.
    row.set_subtitle(history_expander_subtitle(commit.subject.as_str()));
    if let Some(lane) = &commit.lane {
        row.add_css_class("commit-lane");
        row.add_css_class(&format!("commit-lane-{}", lane.index));
        let chip = gtk::Label::builder()
            .label(lane.branch.as_str())
            .halign(gtk::Align::End)
            .valign(gtk::Align::Center)
            .hexpand(false)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(14)
            .single_line_mode(true)
            .css_classes([
                "commit-lane-chip",
                &format!("commit-lane-chip-{}", lane.index),
            ])
            .build();
        attach_chip_on_subtitle(&row, &chip);
    }
    let commit_id = commit.id.clone();
    let author_name = commit.author_name.clone();
    let short_id = commit.short_id.clone();
    row.connect_expanded_notify(clone!(
        #[strong]
        reload,
        #[strong]
        commit_id,
        #[strong]
        author_name,
        #[strong]
        short_id,
        move |row| {
            if !row.is_expanded() {
                row.remove_css_class("commit-open");
                row.remove_css_class("nav-cursor");
                forget_selected_file_under(&reload, row.upcast_ref());
                if reload.history_open.get() == Some(stored_index) {
                    reload.history_open.set(None);
                    reload.history_open_extra.set(0);
                }
                reload.preview.show_none();
                maybe_live_sidebar_switch(&reload);
                return;
            }
            row.add_css_class("commit-open");
            reload.history_open.set(Some(stored_index));
            for other in reload.expanders.borrow().iter() {
                if other != row {
                    other.set_expanded(false);
                }
            }
            fill_expander(
                row,
                &commit_id,
                &short_id,
                &author_name,
                &reload.history_filled,
                &reload,
            );
            let keep_file = reload
                .history_cursor
                .get()
                .is_some_and(|cursor| cursor.commit == stored_index && cursor.file.is_some());
            if !keep_file {
                reload.history_cursor.set(Some(HistoryCursor {
                    commit: stored_index,
                    file: None,
                }));
            }
            schedule_open_extra(&reload, row);
        }
    ));
    row.set_expanded(false);
    row
}

pub(crate) fn attach_chip_on_subtitle(row: &adw::ExpanderRow, chip: &gtk::Label) {
    let Some(title_box) = find_css_box(row.upcast_ref(), "title") else {
        return;
    };
    let Some(subtitle) = title_box.last_child() else {
        return;
    };
    if !subtitle.has_css_class("subtitle") {
        return;
    }
    title_box.remove(&subtitle);
    subtitle.set_hexpand(true);
    subtitle.set_halign(gtk::Align::Start);
    let line = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(6)
        .hexpand(true)
        .css_classes(["commit-lane-subtitle"])
        .build();
    line.append(&subtitle);
    line.append(chip);
    title_box.append(&line);
}

pub(crate) fn find_css_box(widget: &gtk::Widget, class: &str) -> Option<gtk::Box> {
    if widget.has_css_class(class) {
        if let Ok(box_) = widget.clone().downcast::<gtk::Box>() {
            return Some(box_);
        }
    }
    let mut child = widget.first_child();
    while let Some(node) = child {
        if let Some(found) = find_css_box(&node, class) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

pub(crate) fn fill_expander(
    row: &adw::ExpanderRow,
    commit_id: &str,
    short_id: &str,
    author_name: &str,
    filled: &RefCell<HashSet<String>>,
    reload: &HistoryReload,
) {
    if filled.borrow().contains(commit_id) {
        return;
    }
    let Some(repo_path) = reload.opened_repo.borrow().clone() else {
        reload.post_toast(adw::Toast::new("No repository is open."));
        return;
    };
    let files = match git::load_commit_files(&repo_path, commit_id) {
        Ok(files) => files,
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!(
                "Could not list commit files: {err}"
            )));
            return;
        }
    };
    let message = match git::load_commit_preview(&repo_path, commit_id) {
        Ok(preview) => preview.message,
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!(
                "Could not load commit message: {err}"
            )));
            return;
        }
    };
    for file in files {
        row.add_row(&file_row(file, commit_id, &repo_path, reload));
    }
    row.add_row(&message_row(&message));
    let branch = restore_target_branch(reload, commit_id);
    let is_tip = branch.as_ref().is_some_and(|name| {
        git::branch_tip_id(&repo_path, name)
            .ok()
            .is_some_and(|tip| tip == commit_id)
    });
    row.add_row(&meta_row(
        commit_id,
        short_id,
        author_name,
        &repo_path,
        branch,
        is_tip,
        reload,
    ));
    filled.borrow_mut().insert(commit_id.to_string());
}

pub(crate) fn file_row(
    file: CommitFile,
    commit_id: &str,
    repo_path: &Path,
    reload: &HistoryReload,
) -> gtk::ListBoxRow {
    let path = file.path.clone();
    let display = Path::new(&file.path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(file.path.as_str());
    let name = gtk::Label::builder()
        .label(display)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .xalign(0.0)
        .hexpand(true)
        .tooltip_text(file.path.as_str())
        .css_classes(["commit-file-name"])
        .build();
    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    box_.set_margin_start(4);
    box_.set_margin_end(8);
    box_.set_margin_top(6);
    box_.set_margin_bottom(6);
    box_.append(&file_mime_icon(&file.path));
    box_.append(&name);
    let row = gtk::ListBoxRow::builder()
        .child(&box_)
        .activatable(true)
        .selectable(true)
        .css_classes(["commit-file"])
        .build();
    let commit_id = commit_id.to_string();
    let repo_path = repo_path.to_path_buf();
    let select = Rc::new(clone!(
        #[strong]
        reload,
        #[strong]
        row,
        move || {
            if let Some(previous) = reload.selected_file.borrow_mut().take() {
                previous.remove_css_class("selected");
            }
            row.add_css_class("selected");
            *reload.selected_file.borrow_mut() = Some(row.clone());
            if let Some(cursor) = history_locate_file(&reload, &row) {
                reload.history_nav_fresh.set(false);
                reload.history_cursor.set(Some(cursor));
                clear_history_nav_highlights(&reload);
                row.add_css_class("nav-cursor");
            }
            match git::load_file_sides(&repo_path, &commit_id, &path) {
                Ok(sides) => {
                    // A History file preview stages that commit's blob bytes, not the
                    // worktree file, so images and other media show the selected version.
                    let blob = git::load_commit_blob_bytes(&repo_path, &commit_id, &path).ok();
                    reload.preview.stage_media_blob(blob);
                    restore_tools_half_for_file_preview(&reload);
                    reload.preview.use_preview_line_counts(false);
                    reload.preview.show_sides(&sides);
                    reload.preview.present_hunk_toggle(false, sides.binary);
                }
                Err(err) => {
                    reload.post_toast(adw::Toast::new(&format!("Could not load file: {err}")))
                }
            }
        }
    ));
    row.connect_activate(clone!(
        #[strong]
        select,
        move |_| select()
    ));
    let click = gtk::GestureClick::new();
    click.connect_released(clone!(
        #[strong]
        select,
        move |_, _, _, _| select()
    ));
    row.add_controller(click);
    row
}

pub(crate) fn file_mime_icon(path: &str) -> gtk::Image {
    let (content_type, _) = gio::content_type_guess(Some(Path::new(path)), None::<&[u8]>);
    let image = gtk::Image::from_gicon(&gio::content_type_get_icon(&content_type));
    image.set_pixel_size(14);
    image.add_css_class("commit-file-icon");
    image
}

pub(crate) fn message_row(message: &str) -> gtk::ListBoxRow {
    let label = gtk::Label::builder()
        .label(message)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .selectable(true)
        .css_classes(["commit-message", "monospace"])
        .build();
    gtk::ListBoxRow::builder()
        .child(&label)
        .activatable(false)
        .selectable(false)
        .css_classes(["commit-message-row"])
        .build()
}

pub(crate) fn meta_row(
    commit_id: &str,
    short_id: &str,
    author_name: &str,
    repo_path: &Path,
    branch: Option<String>,
    is_tip: bool,
    reload: &HistoryReload,
) -> gtk::ListBoxRow {
    let user = gtk::Label::builder()
        .label(author_name)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["caption", "dim-label"])
        .build();
    let hash = gtk::Button::builder()
        .label(short_id)
        .has_frame(false)
        .css_classes(["flat", "commit-hash", "monospace"])
        .tooltip_text("Copy commit id")
        .build();
    let full_id = commit_id.to_string();
    let short = short_id.to_string();
    hash.connect_clicked(move |button| {
        if let Some(display) = gtk::gdk::Display::default() {
            display.clipboard().set_text(&full_id);
        }
        button.set_label("Copied");
        button.add_css_class("copied");
        let button = button.clone();
        let short = short.clone();
        glib::timeout_add_local_once(Duration::from_millis(900), move || {
            button.set_label(&short);
            button.remove_css_class("copied");
        });
    });
    let restore = gtk::Button::builder()
        .label("Restore")
        .css_classes(["destructive-action", "commit-restore"])
        .tooltip_text(restore_tooltip(branch.as_deref(), is_tip))
        .sensitive(branch.is_some() && !is_tip)
        .build();
    let commit_id = commit_id.to_string();
    let repo_path = repo_path.to_path_buf();
    restore.connect_clicked(clone!(
        #[strong]
        reload,
        move |button| confirm_restore(button, &repo_path, &commit_id, branch.as_deref(), &reload)
    ));
    let left = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    left.set_hexpand(true);
    let right = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    right.set_hexpand(true);
    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    box_.set_margin_start(8);
    box_.set_margin_end(8);
    box_.set_margin_top(4);
    box_.set_margin_bottom(4);
    box_.append(&hash);
    box_.append(&left);
    box_.append(&user);
    box_.append(&right);
    box_.append(&restore);
    gtk::ListBoxRow::builder()
        .child(&box_)
        .activatable(false)
        .selectable(false)
        .css_classes(["commit-meta"])
        .build()
}

pub(crate) fn restore_target_branch(reload: &HistoryReload, commit_id: &str) -> Option<String> {
    let selected = reload.selected_branch.borrow().clone()?;
    if selected != VIEW_ALL_LABEL {
        return Some(selected);
    }
    if let Some(branch) = reload
        .stored
        .borrow()
        .iter()
        .find(|commit| commit.id == commit_id)
        .and_then(|commit| commit.lane.as_ref().map(|lane| lane.branch.clone()))
    {
        return Some(branch);
    }
    let path = reload.opened_repo.borrow().clone()?;
    git::load_local_branches(&path)
        .ok()
        .and_then(|branches| git::default_history_branch(&branches).map(str::to_owned))
}

pub(crate) fn restore_tooltip(branch: Option<&str>, is_tip: bool) -> String {
    if is_tip {
        return "Already the latest commit on this branch".to_string();
    }
    match branch {
        Some(name) => format!("Discard later commits on {name} only"),
        None => "No branch to restore".to_string(),
    }
}

pub(crate) fn build_restore_commit_dialog(heading: &str, body: &str) -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .body(body)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("restore", "Restore");
    dialog.set_response_appearance("restore", adw::ResponseAppearance::Destructive);
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog
}

pub(crate) fn confirm_restore(
    trigger: &gtk::Button,
    repo_path: &Path,
    commit_id: &str,
    branch: Option<&str>,
    reload: &HistoryReload,
) {
    let Some(branch) = branch.map(str::to_owned) else {
        reload.post_toast(adw::Toast::new("No branch to restore."));
        return;
    };
    let on_head = git::branch_is_checked_out(repo_path, &branch).unwrap_or(false);
    let body = if on_head {
        format!(
            "Later commits on {branch} will be discarded and the working tree will match this commit. Other branches are not changed. This cannot be undone from Git Manager."
        )
    } else {
        format!(
            "Later commits on {branch} will be discarded. Other branches and the working tree are not changed. This cannot be undone from Git Manager."
        )
    };
    let dialog = build_restore_commit_dialog("Restore this commit?", &body);
    let repo_path = repo_path.to_path_buf();
    let commit_id = commit_id.to_string();
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "restore" {
                    return;
                }
                match git::restore_branch_to_commit(&repo_path, &branch, &commit_id) {
                    Ok(()) => {
                        let toast =
                            if git::branch_is_checked_out(&repo_path, &branch).unwrap_or(false) {
                                format!("Restored {branch} and the working tree.")
                            } else {
                                format!("Restored branch {branch}.")
                            };
                        reload.post_toast(adw::Toast::new(&toast));
                        reload_history_scope(&repo_path, &reload);
                    }
                    Err(err) => {
                        reload.post_toast(adw::Toast::new(&format!("Could not restore: {err}")))
                    }
                }
            }
        ),
    );
    dialog.present(Some(trigger));
}

pub(crate) fn format_commit_time(seconds: i64) -> String {
    glib::DateTime::from_unix_local(seconds)
        .ok()
        .and_then(|dt| dt.format("%Y-%m-%d %H:%M").ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| seconds.to_string())
}

#[cfg(test)]
mod tests {
    use super::{
        history_allocated_extra, history_commit_scroll_y, history_concat_page,
        history_expander_subtitle, history_first_visible_anchored, history_first_visible_index,
        history_first_visible_with_open, history_oids_match_prefix, history_page_is_current,
        history_reveal_scroll_px, history_reveal_step, history_span_px, history_viewport_covers,
        history_window_range, HistoryOpenExtent, HistoryRevealStep,
    };
    use crate::git;

    #[test]
    fn t9_ampersand_subject_stays_plain() {
        assert_eq!(history_expander_subtitle("APIs & AI"), "APIs & AI");
        assert_eq!(
            history_expander_subtitle("Roles & Responsibilities"),
            "Roles & Responsibilities"
        );
        assert_eq!(history_expander_subtitle("a < b"), "a < b");
        assert!(!history_expander_subtitle("APIs & AI").contains("&amp;"));
        assert_eq!(
            history_reveal_step(Some(4), true, false, false, true, false),
            HistoryRevealStep::Open(4)
        );
        assert_eq!(
            history_reveal_step(None, false, false, false, false, false),
            HistoryRevealStep::Wait
        );
        assert_eq!(
            history_reveal_step(None, true, false, true, false, false),
            HistoryRevealStep::Wait
        );
        assert_eq!(
            history_reveal_step(None, true, false, false, false, false),
            HistoryRevealStep::LoadMore
        );
        assert_eq!(
            history_reveal_step(None, true, true, false, true, false),
            HistoryRevealStep::RetryBranch
        );
        assert_eq!(
            history_reveal_step(None, true, true, false, true, true),
            HistoryRevealStep::Missing
        );
        assert_eq!(
            history_reveal_step(None, true, true, false, false, false),
            HistoryRevealStep::Missing
        );
        assert_eq!(history_reveal_scroll_px(0, 48), 0.0);
        assert_eq!(history_reveal_scroll_px(3, 48), 144.0);
        assert_eq!(history_reveal_scroll_px(3, 0), 3.0);
        assert_eq!(history_commit_scroll_y(Some(120.5), 4, 48, None), 120.5);
        assert_eq!(history_commit_scroll_y(None, 3, 48, None), 144.0);
        assert_eq!(history_commit_scroll_y(Some(0.0), 5, 48, None), 240.0);
        assert_eq!(history_commit_scroll_y(Some(0.0), 0, 48, None), 0.0);
        let history = include_str!("history_list.rs");
        let apply = history
            .find("pub(crate) fn apply_history_window")
            .expect("apply");
        assert!(history[apply..apply + 5000].contains("history_scroll_pin"));
        let jump = history.find("fn scroll_history_to_stored").expect("scroll");
        assert!(history[jump..jump + 1200].contains("history_scroll_pin.take()"));
    }

    #[test]
    fn t9_history_window_range_clamps_viewport_and_overscan() {
        assert_eq!(history_window_range(0, 10, 24, 0), 0..0);
        assert_eq!(history_window_range(0, 10, 24, 5), 0..5);
        assert_eq!(history_window_range(0, 10, 24, 100), 0..34);
        assert_eq!(history_window_range(50, 10, 24, 100), 26..84);
        assert_eq!(history_window_range(90, 10, 24, 100), 66..100);
        assert_eq!(history_window_range(0, 0, 24, 10), 0..10);
    }

    #[test]
    fn t9_page_append_keeps_scroll_first_visible() {
        let first = 50;
        let vis = 10;
        let overscan = 24;
        let range = history_window_range(first, vis, overscan, 256);
        assert_eq!(range, 26..84);
        let kept = history_window_range(first, vis, overscan, 512);
        assert_eq!(kept, 26..84);
        let shifted = history_window_range(range.start, vis, overscan, 512);
        assert_eq!(shifted, 2..60);
        assert_ne!(kept, shifted);
    }

    #[test]
    fn t9_history_first_visible_index_from_scroll() {
        assert_eq!(history_first_visible_index(0.0, 48.0), 0);
        assert_eq!(history_first_visible_index(47.9, 48.0), 0);
        assert_eq!(history_first_visible_index(48.0, 48.0), 1);
        assert_eq!(history_first_visible_index(480.0, 48.0), 10);
        assert_eq!(history_first_visible_index(100.0, 0.0), 0);
    }

    #[test]
    fn t9_open_commit_scroll_stays_on_that_commit() {
        let open = Some(HistoryOpenExtent {
            index: 10,
            extra_px: 2400,
        });
        let inside = 10.0 * 48.0 + 800.0;
        assert_eq!(history_first_visible_with_open(inside, 48.0, open), 10);
        let past = 10.0 * 48.0 + 48.0 + 2400.0;
        assert_eq!(history_first_visible_with_open(past, 48.0, open), 11);
        assert_eq!(history_first_visible_with_open(9.0 * 48.0, 48.0, open), 9);
        assert_eq!(history_first_visible_with_open(inside, 48.0, None), 26);
        assert_eq!(history_span_px(0, 30, 48, open), 30 * 48 + 2400);
        assert_eq!(history_span_px(0, 10, 48, open), 10 * 48);
        assert_eq!(
            history_commit_scroll_y(None, 12, 48, open),
            12.0 * 48.0 + 2400.0
        );
        let history = include_str!("history_list.rs");
        let scroll = history
            .find("fn bind_history_scroll")
            .expect("bind_history_scroll");
        assert!(
            history[scroll..scroll + 1800].contains("history_scroll_first"),
            "scroll must keep an open file list on that commit"
        );
        let apply = history
            .find("pub(crate) fn apply_history_window")
            .expect("apply");
        assert!(
            history[apply..apply + 4500].contains("history_span_px"),
            "spacers must include an open commit that sits outside the window"
        );
    }

    #[test]
    fn t9_open_row_allocation_holds_the_viewport() {
        let inside = 10.0 * 48.0 + 800.0;
        let row_top = 10.0 * 48.0;
        let row_bottom = row_top + 48.0 + 2400.0;
        assert_eq!(
            history_first_visible_anchored(
                inside,
                48.0,
                Some(10),
                None,
                Some(row_top),
                Some(row_bottom)
            ),
            10
        );
        let open = Some(HistoryOpenExtent {
            index: 10,
            extra_px: 2400,
        });
        let past = row_bottom;
        assert_eq!(
            history_first_visible_anchored(
                past,
                48.0,
                Some(10),
                open,
                Some(row_top),
                Some(row_bottom)
            ),
            11
        );
        assert_eq!(
            history_first_visible_anchored(
                100.0,
                48.0,
                Some(10),
                open,
                Some(row_top),
                Some(row_bottom)
            ),
            2
        );
        assert_eq!(history_allocated_extra(1, 220, 5000, 48), None);
        assert_eq!(history_allocated_extra(0, 220, 0, 48), None);
        assert_eq!(history_allocated_extra(800, 220, 2448, 48), Some(2400));
        let history = include_str!("history_list.rs");
        let note = history.find("fn note_open_extra").expect("note");
        assert!(
            !history[note..note + 1200].contains("width().max(1)"),
            "an unallocated expander must not be measured at width 1"
        );
        assert!(
            history[note..note + 1200].contains("history_allocated_extra"),
            "open-row height must come from a real allocation"
        );
    }

    #[test]
    fn t9_history_viewport_covers_instantiated_window() {
        assert!(!history_viewport_covers(0, 10, (0, 0)));
        assert!(history_viewport_covers(50, 10, (26, 84)));
        assert!(!history_viewport_covers(80, 10, (26, 84)));
        assert!(history_viewport_covers(0, 10, (0, 34)));
        assert!(!history_viewport_covers(0, 10, (26, 84)));
    }

    #[test]
    fn t16_stale_generation_is_dropped() {
        assert!(history_page_is_current(3, 3, true));
        assert!(!history_page_is_current(2, 3, true));
        assert!(!history_page_is_current(3, 3, false));
    }

    #[test]
    fn t17_next_page_appends_after_last_id() {
        let a = git::CommitInfo {
            id: "a".repeat(40),
            short_id: "aaaaaaa".into(),
            subject: "one".into(),
            author_name: "A".into(),
            time_seconds: 1,
            lane: None,
        };
        let b = git::CommitInfo {
            id: "b".repeat(40),
            short_id: "bbbbbbb".into(),
            subject: "two".into(),
            author_name: "B".into(),
            time_seconds: 2,
            lane: None,
        };
        let first = history_concat_page(&[], &[a.clone()], None).expect("first");
        assert_eq!(first[0].id, a.id);
        let second =
            history_concat_page(&first, &[b.clone()], Some(a.id.as_str())).expect("append");
        assert_eq!(second.len(), 2);
        assert_eq!(second[1].id, b.id);
        assert!(
            history_concat_page(&first, std::slice::from_ref(&b), Some(b.id.as_str())).is_none()
        );
    }

    #[test]
    fn t18_oid_prefix_skips_unchanged_refresh() {
        let a = git::CommitInfo {
            id: "a".repeat(40),
            short_id: "aaaaaaa".into(),
            subject: "one".into(),
            author_name: "A".into(),
            time_seconds: 1,
            lane: None,
        };
        let b = git::CommitInfo {
            id: "b".repeat(40),
            short_id: "bbbbbbb".into(),
            subject: "two".into(),
            author_name: "B".into(),
            time_seconds: 2,
            lane: None,
        };
        let stored = vec![a.clone(), b.clone()];
        assert!(history_oids_match_prefix(&stored, std::slice::from_ref(&a)));
        assert!(history_oids_match_prefix(&stored, &stored));
        assert!(!history_oids_match_prefix(
            &stored,
            std::slice::from_ref(&b)
        ));
        assert!(!history_oids_match_prefix(&[], std::slice::from_ref(&a)));
    }
}
