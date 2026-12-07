//! Multi-select and context menu for GitHub Unstaged/Staged and Stashed files.

use std::path::Path;

use adw::prelude::*;
use gtk::gdk::ModifierType;
use gtk::gio;
use gtk::glib::clone;
use gtk::prelude::{Cast, EventControllerExt, GestureExt, WidgetExt};

use super::*;
use crate::git::{self};
use crate::workdir;

use super::session::{ChangePick, HistoryReload};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ChangesMenuKind {
    Unstaged,
    Staged,
    Stashed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ChangesMenuItem {
    Stage,
    Unstage,
    Discard,
    Stash,
    Unstash,
    Delete,
    Edit,
}

#[must_use]
pub(crate) fn changes_menu_items(kind: ChangesMenuKind, n: usize) -> &'static [ChangesMenuItem] {
    match kind {
        ChangesMenuKind::Unstaged if n == 1 => &[
            ChangesMenuItem::Stage,
            ChangesMenuItem::Discard,
            ChangesMenuItem::Edit,
        ],
        ChangesMenuKind::Unstaged => &[ChangesMenuItem::Stage, ChangesMenuItem::Discard],
        ChangesMenuKind::Staged if n == 1 => &[
            ChangesMenuItem::Unstage,
            ChangesMenuItem::Stash,
            ChangesMenuItem::Edit,
        ],
        ChangesMenuKind::Staged => &[ChangesMenuItem::Unstage, ChangesMenuItem::Stash],
        ChangesMenuKind::Stashed => &[ChangesMenuItem::Unstash, ChangesMenuItem::Delete],
    }
}

#[must_use]
pub(crate) fn changes_menu_label(item: ChangesMenuItem, n: usize) -> String {
    let many = n > 1;
    match item {
        ChangesMenuItem::Stage if many => format!("Stage {n} files"),
        ChangesMenuItem::Stage => "Stage".into(),
        ChangesMenuItem::Unstage if many => format!("Unstage {n} files"),
        ChangesMenuItem::Unstage => "Unstage".into(),
        ChangesMenuItem::Discard if many => format!("Discard {n} files"),
        ChangesMenuItem::Discard => "Discard".into(),
        ChangesMenuItem::Stash if many => format!("Stash {n} files"),
        ChangesMenuItem::Stash => "Stash".into(),
        ChangesMenuItem::Unstash if many => format!("Unstash {n} files"),
        ChangesMenuItem::Unstash => "Unstash".into(),
        ChangesMenuItem::Delete if many => format!("Delete {n} files"),
        ChangesMenuItem::Delete => "Delete".into(),
        ChangesMenuItem::Edit => "Edit in Files".into(),
    }
}

#[must_use]
pub(crate) fn changes_menu_action_name(item: ChangesMenuItem) -> &'static str {
    match item {
        ChangesMenuItem::Stage => "change-menu.stage",
        ChangesMenuItem::Unstage => "change-menu.unstage",
        ChangesMenuItem::Discard => "change-menu.discard",
        ChangesMenuItem::Stash => "change-menu.stash",
        ChangesMenuItem::Unstash => "change-menu.unstash",
        ChangesMenuItem::Delete => "change-menu.delete",
        ChangesMenuItem::Edit => "change-menu.edit",
    }
}

#[must_use]
pub(crate) fn changes_menu_kind(picks: &[ChangePick]) -> Option<ChangesMenuKind> {
    if picks.is_empty() {
        return None;
    }
    match picks[0] {
        ChangePick::File {
            side: git::StatusSide::Unstaged,
            ..
        } if picks.iter().all(|pick| {
            matches!(
                pick,
                ChangePick::File {
                    side: git::StatusSide::Unstaged,
                    ..
                }
            )
        }) =>
        {
            Some(ChangesMenuKind::Unstaged)
        }
        ChangePick::File {
            side: git::StatusSide::Staged,
            ..
        } if picks.iter().all(|pick| {
            matches!(
                pick,
                ChangePick::File {
                    side: git::StatusSide::Staged,
                    ..
                }
            )
        }) =>
        {
            Some(ChangesMenuKind::Staged)
        }
        ChangePick::Stash { .. }
            if picks
                .iter()
                .all(|pick| matches!(pick, ChangePick::Stash { .. })) =>
        {
            Some(ChangesMenuKind::Stashed)
        }
        _ => None,
    }
}

#[must_use]
pub(crate) fn click_selects_exclusive(ctrl: bool, shift: bool) -> bool {
    !ctrl && !shift
}

#[must_use]
pub(crate) fn toggle_pick(mut picks: Vec<ChangePick>, key: ChangePick) -> Vec<ChangePick> {
    if let Some(at) = picks.iter().position(|pick| pick == &key) {
        picks.remove(at);
    } else {
        picks.push(key);
    }
    picks
}

#[must_use]
pub(crate) fn range_picks(
    ordered: &[ChangePick],
    anchor: &ChangePick,
    end: &ChangePick,
) -> Vec<ChangePick> {
    let a = ordered.iter().position(|pick| pick == anchor).unwrap_or(0);
    let b = ordered.iter().position(|pick| pick == end).unwrap_or(0);
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    ordered[lo..=hi].to_vec()
}

#[must_use]
pub(crate) fn right_click_picks(picks: &[ChangePick], key: &ChangePick) -> Vec<ChangePick> {
    if picks.iter().any(|pick| pick == key) {
        picks.to_vec()
    } else {
        vec![key.clone()]
    }
}

/// Review each owns the preview; a Stashed vs Latest look must still allow the menu.
#[must_use]
pub(crate) fn changes_menu_blocked(reviewing: bool) -> bool {
    reviewing
}

#[must_use]
pub(crate) fn change_picks_empty_title(n: usize) -> String {
    if n >= 2 {
        format!("{n} files selected")
    } else {
        super::files_tree::tree_empty_copy().0.to_string()
    }
}

#[must_use]
pub(crate) fn change_picks_empty_body(n: usize) -> &'static str {
    if n >= 2 {
        "Select one file to compare before and after."
    } else {
        "Choose a path in the sidebar to compare before and after."
    }
}

pub(crate) fn wire_changes_menu(reload: &HistoryReload) {
    if reload.changes.change_menu_bound.get() {
        return;
    }
    reload.changes.change_menu_bound.set(true);
    let group = gio::SimpleActionGroup::new();
    let add = |name: &str, item: ChangesMenuItem| {
        let action = gio::SimpleAction::new(name, None);
        action.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| handle_changes_menu(&reload, item)
        ));
        group.add_action(&action);
    };
    add("stage", ChangesMenuItem::Stage);
    add("unstage", ChangesMenuItem::Unstage);
    add("discard", ChangesMenuItem::Discard);
    add("stash", ChangesMenuItem::Stash);
    add("unstash", ChangesMenuItem::Unstash);
    add("delete", ChangesMenuItem::Delete);
    add("edit", ChangesMenuItem::Edit);
    reload
        .changes
        .stash_files_stack
        .insert_action_group("change-menu", Some(&group));
    for list in [
        reload.changes.unstaged.clone(),
        reload.changes.staged.clone(),
        reload.changes.stashes.clone(),
    ] {
        let right = gtk::GestureClick::new();
        right.set_button(workdir::tree_context_button());
        right.set_propagation_phase(gtk::PropagationPhase::Capture);
        right.connect_pressed(clone!(
            #[strong]
            reload,
            #[strong]
            list,
            move |gesture, n_press, x, y| {
                if n_press != 1 {
                    return;
                }
                if open_changes_menu_at(&reload, &list, x, y) {
                    gesture.set_state(gtk::EventSequenceState::Claimed);
                }
            }
        ));
        list.add_controller(right);
    }
    wire_changes_menu_outside_dismiss(reload);
}

fn wire_changes_menu_outside_dismiss(reload: &HistoryReload) {
    let dismiss = gtk::GestureClick::new();
    dismiss.set_button(1);
    dismiss.set_propagation_phase(gtk::PropagationPhase::Capture);
    dismiss.connect_pressed(clone!(
        #[strong]
        reload,
        move |gesture, n_press, x, y| {
            if n_press != 1 || !reload.changes.change_menu.is_visible() {
                return;
            }
            let Some(origin) = gesture.widget() else {
                return;
            };
            if let Some(picked) = origin.pick(x, y, gtk::PickFlags::DEFAULT) {
                let menu = reload.changes.change_menu.upcast_ref::<gtk::Widget>();
                if &picked == menu || menu.is_ancestor(&picked) {
                    return;
                }
            }
            hide_changes_menu(&reload);
        }
    ));
    reload.picker_host.add_controller(dismiss);
}

pub(crate) fn wire_changes_menu_app_inactive(
    reload: &HistoryReload,
    window: &adw::ApplicationWindow,
) {
    window.connect_is_active_notify(clone!(
        #[strong]
        reload,
        move |window| {
            if !window.is_active() {
                hide_changes_menu(&reload);
            }
        }
    ));
}

fn hide_changes_menu(reload: &HistoryReload) {
    reload.changes.change_menu.popdown();
}

pub(crate) fn on_change_file_click(
    reload: &HistoryReload,
    path: &str,
    side: git::StatusSide,
    _row: &gtk::ListBoxRow,
    mods: ModifierType,
) {
    let key = ChangePick::File {
        path: path.to_string(),
        side,
    };
    apply_click_picks(reload, key, side_ordered(reload, side), mods);
    show_picks_preview(reload);
}

pub(crate) fn on_stash_file_click(
    reload: &HistoryReload,
    index: usize,
    path: &str,
    _row: &gtk::ListBoxRow,
    mods: ModifierType,
) {
    let key = ChangePick::Stash {
        index,
        path: path.to_string(),
    };
    apply_click_picks(reload, key, stash_ordered(reload), mods);
    show_picks_preview(reload);
}

pub(crate) fn exclusive_change_file(reload: &HistoryReload, path: &str, side: git::StatusSide) {
    reload.changes.change_picks.replace(vec![ChangePick::File {
        path: path.to_string(),
        side,
    }]);
}

pub(crate) fn exclusive_stash_file(reload: &HistoryReload, index: usize, path: &str) {
    reload.changes.change_picks.replace(vec![ChangePick::Stash {
        index,
        path: path.to_string(),
    }]);
}

pub(crate) fn ensure_change_file_pick(reload: &HistoryReload, path: &str, side: git::StatusSide) {
    let key = ChangePick::File {
        path: path.to_string(),
        side,
    };
    if !reload
        .changes
        .change_picks
        .borrow()
        .iter()
        .any(|pick| pick == &key)
    {
        exclusive_change_file(reload, path, side);
    }
}

pub(crate) fn ensure_stash_file_pick(reload: &HistoryReload, index: usize, path: &str) {
    let key = ChangePick::Stash {
        index,
        path: path.to_string(),
    };
    if !reload
        .changes
        .change_picks
        .borrow()
        .iter()
        .any(|pick| pick == &key)
    {
        exclusive_stash_file(reload, index, path);
    }
}

pub(crate) fn clear_change_picks(reload: &HistoryReload) {
    reload.changes.change_picks.replace(Vec::new());
}

pub(crate) fn paint_change_picks(reload: &HistoryReload) {
    let picks = reload.changes.change_picks.borrow().clone();
    for list in [
        &reload.changes.unstaged,
        &reload.changes.staged,
        &reload.changes.stashes,
        &reload.changes.conflicts,
    ] {
        let mut i = 0;
        while let Some(row) = list.row_at_index(i) {
            row.remove_css_class("selected");
            i += 1;
        }
    }
    for pick in &picks {
        if let Some(row) = pick_row(reload, pick) {
            row.add_css_class("selected");
        }
    }
    let conflict = reload.conflicts.current.borrow().clone();
    if let Some(path) = conflict.as_deref() {
        if conflict_row_highlight(
            reload.changes.current.borrow().is_some(),
            reload.preview.conflict_compare.get(),
            path,
        ) {
            highlight_change_row(&reload.changes.conflicts, path);
        }
    }
}

pub(crate) fn prune_change_picks(reload: &HistoryReload) {
    let status = reload.changes.last.borrow().clone();
    let listing = reload.changes.stash_listing.borrow().clone();
    let mut picks = reload.changes.change_picks.borrow().clone();
    picks.retain(|pick| match pick {
        ChangePick::File { path, side } => status.as_ref().is_some_and(|status| {
            status.entries.iter().any(|entry| {
                entry.path == *path
                    && match side {
                        git::StatusSide::Unstaged => entry.unstaged.is_some(),
                        git::StatusSide::Staged => entry.staged.is_some(),
                    }
            })
        }),
        ChangePick::Stash { index, path } => listing
            .iter()
            .any(|(stash, name, _)| stash == index && name == path),
    });
    reload.changes.change_picks.replace(picks);
    paint_change_picks(reload);
    if reload.changes.change_picks.borrow().len() >= 2 {
        show_multi_pick_empty(reload);
    }
}

pub(crate) fn show_picks_preview(reload: &HistoryReload) {
    paint_change_picks(reload);
    let picks = reload.changes.change_picks.borrow().clone();
    match picks.len() {
        0 => show_one_file_empty(reload),
        1 => show_one_pick(reload, &picks[0]),
        n => {
            let _ = n;
            show_multi_pick_empty(reload);
        }
    }
}

fn show_one_file_empty(reload: &HistoryReload) {
    reload.changes.current.replace(None);
    clear_conflict_preview(reload);
    reload.preview.clear_stash_compare_chrome();
    reload
        .preview
        .set_empty_copy(&change_picks_empty_title(0), change_picks_empty_body(0));
    reload.preview.show_none();
}

pub(crate) fn show_multi_pick_empty(reload: &HistoryReload) {
    let n = reload.changes.change_picks.borrow().len();
    reload.preview.clear_stash_compare_chrome();
    reload
        .preview
        .set_empty_copy(&change_picks_empty_title(n), change_picks_empty_body(n));
    reload.preview.show_none();
}

fn show_one_pick(reload: &HistoryReload, pick: &ChangePick) {
    if let Some(row) = pick_row(reload, pick) {
        match pick {
            ChangePick::File { path, side } => show_change_sides(reload, path, *side, &row),
            ChangePick::Stash { index, path } => show_stash_file_sides(reload, *index, path, &row),
        }
        return;
    }
    // A windowed Changes list drops rows that left the screen. The file is
    // still selected; load its diff without scrolling back to it.
    if let ChangePick::File { path, side } = pick {
        let row = gtk::ListBoxRow::new();
        show_change_sides(reload, path, *side, &row);
        return;
    }
    show_one_file_empty(reload);
}

fn apply_click_picks(
    reload: &HistoryReload,
    key: ChangePick,
    ordered: Vec<ChangePick>,
    mods: ModifierType,
) {
    let ctrl = mods.contains(ModifierType::CONTROL_MASK);
    let shift = mods.contains(ModifierType::SHIFT_MASK);
    let next = if click_selects_exclusive(ctrl, shift) {
        vec![key]
    } else if shift {
        let picks = reload.changes.change_picks.borrow().clone();
        let anchor = picks.first().cloned().unwrap_or_else(|| key.clone());
        range_picks(&ordered, &anchor, &key)
    } else {
        toggle_pick(reload.changes.change_picks.borrow().clone(), key)
    };
    reload.changes.change_picks.replace(next);
}

fn side_ordered(reload: &HistoryReload, side: git::StatusSide) -> Vec<ChangePick> {
    let models = reload.changes.change_rows.borrow();
    let rows = match side {
        git::StatusSide::Unstaged => &models.unstaged,
        git::StatusSide::Staged => &models.staged,
    };
    rows.iter()
        .map(|row| ChangePick::File {
            path: row.path.clone(),
            side,
        })
        .collect()
}

fn stash_ordered(reload: &HistoryReload) -> Vec<ChangePick> {
    reload
        .changes
        .stash_listing
        .borrow()
        .iter()
        .map(|(index, path, _)| ChangePick::Stash {
            index: *index,
            path: path.clone(),
        })
        .collect()
}

fn pick_row(reload: &HistoryReload, pick: &ChangePick) -> Option<gtk::ListBoxRow> {
    match pick {
        ChangePick::File { path, side } => {
            let list = match side {
                git::StatusSide::Unstaged => &reload.changes.unstaged,
                git::StatusSide::Staged => &reload.changes.staged,
            };
            let mut i = 0;
            while let Some(row) = list.row_at_index(i) {
                if change_row_path(&row).as_deref() == Some(path.as_str()) {
                    return Some(row);
                }
                i += 1;
            }
            None
        }
        ChangePick::Stash { index, path } => {
            let listing = reload.changes.stash_listing.borrow();
            let at = listing
                .iter()
                .position(|(stash, name, _)| stash == index && name == path)?;
            reload.changes.stashes.row_at_index(at as i32)
        }
    }
}

fn open_changes_menu_at(reload: &HistoryReload, list: &gtk::ListBox, x: f64, y: f64) -> bool {
    if changes_menu_blocked(reload.changes.stash_review.borrow().is_some()) {
        return false;
    }
    let Some(picked) = list.pick(x, y, gtk::PickFlags::DEFAULT) else {
        return false;
    };
    let Some(row) = picked
        .ancestor(gtk::ListBoxRow::static_type())
        .and_then(|widget| widget.downcast::<gtk::ListBoxRow>().ok())
    else {
        return false;
    };
    let Some(key) = pick_from_row(reload, list, &row) else {
        return false;
    };
    popup_changes_menu(reload, key, &row, list.upcast_ref(), x, y)
}

pub(crate) fn on_stash_file_right_click(
    reload: &HistoryReload,
    index: usize,
    path: &str,
    row: &gtk::ListBoxRow,
    origin: &gtk::Widget,
    x: f64,
    y: f64,
) -> bool {
    if changes_menu_blocked(reload.changes.stash_review.borrow().is_some()) {
        return false;
    }
    let key = ChangePick::Stash {
        index,
        path: path.to_string(),
    };
    popup_changes_menu(reload, key, row, origin, x, y)
}

fn popup_changes_menu(
    reload: &HistoryReload,
    key: ChangePick,
    _row: &gtk::ListBoxRow,
    origin: &gtk::Widget,
    x: f64,
    y: f64,
) -> bool {
    let next = right_click_picks(&reload.changes.change_picks.borrow(), &key);
    reload.changes.change_picks.replace(next);
    show_picks_preview(reload);
    let picks = reload.changes.change_picks.borrow().clone();
    let Some(kind) = changes_menu_kind(&picks) else {
        return false;
    };
    let model = changes_menu_model(kind, picks.len());
    let popover = &reload.changes.change_menu;
    let host = reload
        .changes
        .stash_files_stack
        .clone()
        .upcast::<gtk::Widget>();
    let pt = origin
        .compute_point(&host, &gtk::graphene::Point::new(x as f32, y as f32))
        .unwrap_or_else(|| gtk::graphene::Point::new(x as f32, y as f32));
    popover.set_menu_model(Some(&model));
    popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(
        pt.x().round() as i32,
        pt.y().round() as i32,
        1,
        1,
    )));
    popover.popup();
    true
}

fn pick_from_row(
    reload: &HistoryReload,
    list: &gtk::ListBox,
    row: &gtk::ListBoxRow,
) -> Option<ChangePick> {
    if list == &reload.changes.stashes {
        let mut i = 0;
        while let Some(at) = list.row_at_index(i) {
            if at.upcast_ref::<gtk::Widget>() == row.upcast_ref::<gtk::Widget>() {
                let listing = reload.changes.stash_listing.borrow();
                let (index, path, _) = listing.get(i as usize)?;
                return Some(ChangePick::Stash {
                    index: *index,
                    path: path.clone(),
                });
            }
            i += 1;
        }
        return None;
    }
    let path = change_row_path(row)?;
    let side = if list == &reload.changes.unstaged {
        git::StatusSide::Unstaged
    } else {
        git::StatusSide::Staged
    };
    Some(ChangePick::File { path, side })
}

fn changes_menu_model(kind: ChangesMenuKind, n: usize) -> gio::Menu {
    let menu = gio::Menu::new();
    for item in changes_menu_items(kind, n) {
        menu.append(
            Some(&changes_menu_label(*item, n)),
            Some(changes_menu_action_name(*item)),
        );
    }
    menu
}

fn handle_changes_menu(reload: &HistoryReload, item: ChangesMenuItem) {
    hide_changes_menu(reload);
    let picks = reload.changes.change_picks.borrow().clone();
    if picks.is_empty() {
        return;
    }
    match item {
        ChangesMenuItem::Stage => stage_picks(reload, &picks, true),
        ChangesMenuItem::Unstage => stage_picks(reload, &picks, false),
        ChangesMenuItem::Discard => confirm_discard_picks(reload, &picks),
        ChangesMenuItem::Stash => stash_picks(reload, &picks),
        ChangesMenuItem::Unstash => unstash_picks(reload, &picks),
        ChangesMenuItem::Delete => confirm_delete_picks(reload, &picks),
        ChangesMenuItem::Edit => {
            if let Some(ChangePick::File { path, .. }) = picks.first() {
                open_change_path_in_files(reload, Path::new(path));
            }
        }
    }
}

fn stage_picks(reload: &HistoryReload, picks: &[ChangePick], stage: bool) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let mut err = None;
    for pick in picks {
        let ChangePick::File { path, .. } = pick else {
            continue;
        };
        let result = if stage {
            git::stage_path(&repo, Path::new(path))
        } else {
            git::unstage_path(&repo, Path::new(path))
        };
        if let Err(e) = result {
            err = Some(e);
            break;
        }
    }
    match err {
        None => refresh_changes(reload),
        Some(err) => reload.post_toast(adw::Toast::new(&format!("Could not update index: {err}"))),
    }
}

fn stash_picks(reload: &HistoryReload, picks: &[ChangePick]) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let files: Vec<String> = picks
        .iter()
        .filter_map(|pick| match pick {
            ChangePick::File { path, .. } => Some(path.clone()),
            _ => None,
        })
        .collect();
    let work = repo.clone();
    with_worktree_git_identity(
        reload,
        &repo,
        "Could not stash file",
        clone!(
            #[strong]
            reload,
            move || {
                let mut err = None;
                for path in &files {
                    if let Err(e) = git::stash_save_path(&work, Path::new(path), "") {
                        err = Some(e);
                        break;
                    }
                }
                match err {
                    None => refresh_changes(&reload),
                    Some(err) => {
                        reload.post_toast(adw::Toast::new(&format!("Could not stash file: {err}")))
                    }
                }
            }
        ),
    );
}

fn unstash_picks(reload: &HistoryReload, picks: &[ChangePick]) {
    let mut stash_picks: Vec<(usize, String)> = picks
        .iter()
        .filter_map(|pick| match pick {
            ChangePick::Stash { index, path } => Some((*index, path.clone())),
            _ => None,
        })
        .collect();
    stash_picks.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    unstash_selected_files(reload, &stash_picks, &reload.changes.stash_files_stack);
}

pub(crate) fn build_discard_picks_dialog(heading: &str, body: &str) -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .body(body)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("discard", "Discard");
    dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog
}

pub(crate) fn build_delete_picks_dialog(heading: &str, body: &str) -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .body(body)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("drop", "Delete");
    dialog.set_response_appearance("drop", adw::ResponseAppearance::Destructive);
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog
}

fn confirm_discard_picks(reload: &HistoryReload, picks: &[ChangePick]) {
    let paths: Vec<String> = picks
        .iter()
        .filter_map(|pick| match pick {
            ChangePick::File { path, .. } => Some(path.clone()),
            _ => None,
        })
        .collect();
    if paths.is_empty() {
        return;
    }
    let n = paths.len();
    let heading = if n == 1 {
        let untracked = unstaged_is_untracked(reload, &paths[0]);
        discard_unstaged_heading(untracked).to_string()
    } else {
        format!("Discard {n} files?")
    };
    let body = if n == 1 {
        discard_unstaged_body(&paths[0], unstaged_is_untracked(reload, &paths[0]))
    } else {
        format!(
            "This restores saved files to their last saved state and permanently deletes untracked files.\n{}",
            paths.join("\n")
        )
    };
    let dialog = build_discard_picks_dialog(&heading, &body);
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "discard" {
                    return;
                }
                discard_paths(&reload, &paths);
            }
        ),
    );
    dialog.present(Some(&reload.changes.stash_files_stack));
}

fn discard_paths(reload: &HistoryReload, paths: &[String]) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let mut err = None;
    for path in paths {
        if let Err(e) = git::discard_unstaged(&repo, Path::new(path)) {
            err = Some(e);
            break;
        }
    }
    match err {
        None => refresh_changes(reload),
        Some(err) => reload.post_toast(adw::Toast::new(&format!(
            "Could not discard unstaged changes: {err}"
        ))),
    }
}

fn confirm_delete_picks(reload: &HistoryReload, picks: &[ChangePick]) {
    let mut files: Vec<(usize, String)> = picks
        .iter()
        .filter_map(|pick| match pick {
            ChangePick::Stash { index, path } => Some((*index, path.clone())),
            _ => None,
        })
        .collect();
    if files.is_empty() {
        return;
    }
    files.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let n = files.len();
    let heading = if n == 1 {
        stash_drop_heading().to_string()
    } else {
        format!("Delete {n} files?")
    };
    let body = if n == 1 {
        stash_drop_path_body(&files[0].1)
    } else {
        format!(
            "This removes those files from Stashed files. Other files stay. This cannot be undone from Git Manager.\n{}",
            files
                .iter()
                .map(|(_, path)| path.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        )
    };
    let dialog = build_delete_picks_dialog(&heading, &body);
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "drop" {
                    return;
                }
                drop_stash_picks(&reload, &files);
            }
        ),
    );
    dialog.present(Some(&reload.changes.stash_files_stack));
}

fn drop_stash_picks(reload: &HistoryReload, files: &[(usize, String)]) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let mut err = None;
    for (index, path) in files {
        if let Err(e) = git::stash_drop_path(&repo, *index, path) {
            err = Some(e);
            break;
        }
    }
    match err {
        None => refresh_changes(reload),
        Some(err) => reload.post_toast(adw::Toast::new(&format!("Could not delete file: {err}"))),
    }
}

fn unstaged_is_untracked(reload: &HistoryReload, path: &str) -> bool {
    reload.changes.last.borrow().as_ref().is_some_and(|status| {
        status
            .entries
            .iter()
            .any(|entry| entry.path == path && entry.unstaged == Some(git::StatusKind::Untracked))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_items_hide_edit_when_many() {
        assert!(changes_menu_items(ChangesMenuKind::Unstaged, 1).contains(&ChangesMenuItem::Edit));
        assert!(!changes_menu_items(ChangesMenuKind::Unstaged, 2).contains(&ChangesMenuItem::Edit));
        assert_eq!(
            changes_menu_items(ChangesMenuKind::Stashed, 3),
            &[ChangesMenuItem::Unstash, ChangesMenuItem::Delete]
        );
    }

    #[test]
    fn labels_count_when_many() {
        assert_eq!(changes_menu_label(ChangesMenuItem::Stage, 1), "Stage");
        assert_eq!(
            changes_menu_label(ChangesMenuItem::Stage, 3),
            "Stage 3 files"
        );
        assert_eq!(
            changes_menu_label(ChangesMenuItem::Delete, 2),
            "Delete 2 files"
        );
    }

    #[test]
    fn click_and_right_click_picks() {
        let a = ChangePick::File {
            path: "a.rs".into(),
            side: git::StatusSide::Unstaged,
        };
        let b = ChangePick::File {
            path: "b.rs".into(),
            side: git::StatusSide::Unstaged,
        };
        assert!(click_selects_exclusive(false, false));
        assert!(!click_selects_exclusive(true, false));
        assert_eq!(toggle_pick(vec![a.clone()], a.clone()), Vec::new());
        assert_eq!(
            toggle_pick(vec![a.clone()], b.clone()),
            vec![a.clone(), b.clone()]
        );
        let ordered = vec![a.clone(), b.clone()];
        assert_eq!(range_picks(&ordered, &a, &b), ordered);
        assert_eq!(
            right_click_picks(&[a.clone(), b.clone()], &a),
            vec![a.clone(), b.clone()]
        );
        assert_eq!(right_click_picks(&[a.clone()], &b), vec![b]);
        assert!(!changes_menu_blocked(false));
        assert!(changes_menu_blocked(true));
        assert_eq!(change_picks_empty_title(0), "Select a file");
        assert_eq!(change_picks_empty_title(2), "2 files selected");
        assert_eq!(change_picks_empty_title(3), "3 files selected");
        assert_eq!(
            change_picks_empty_body(0),
            "Choose a path in the sidebar to compare before and after."
        );
        assert_eq!(
            change_picks_empty_body(2),
            "Select one file to compare before and after."
        );
    }

    #[test]
    fn kind_requires_one_list() {
        let unstaged = ChangePick::File {
            path: "a.rs".into(),
            side: git::StatusSide::Unstaged,
        };
        let staged = ChangePick::File {
            path: "a.rs".into(),
            side: git::StatusSide::Staged,
        };
        assert_eq!(
            changes_menu_kind(&[unstaged.clone()]),
            Some(ChangesMenuKind::Unstaged)
        );
        assert_eq!(changes_menu_kind(&[unstaged, staged]), None);
        assert_eq!(changes_menu_kind(&[]), None);
    }
}
