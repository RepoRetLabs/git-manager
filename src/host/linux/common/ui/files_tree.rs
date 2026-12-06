//! files tree helpers for the window shell.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::gio;
use gtk::gio::prelude::InputStreamExt;
use gtk::glib;
use gtk::glib::clone;
use gtk::glib::prelude::{IsA, StaticType, ToValue};
use gtk::prelude::{
    AdjustmentExt, ButtonExt, Cast, EditableExt, EntryExt, EventControllerExt, GestureExt,
    GtkWindowExt, ListBoxRowExt, PopoverExt, WidgetExt, WidgetExtManual,
};

use crate::editor;
use crate::git::{self};
use crate::identity::APP_ICON_SYMBOLIC;
use crate::pane::{self, ToolsPaneMode};
use crate::preview::media;
use crate::preview::previewers::binary_message;
use crate::window::changes_menu::*;
use crate::window::files_changes::*;
use crate::window::history_list::format_commit_time;
use crate::window::history_list::*;
use crate::window::library_picker::*;
use crate::window::picker::*;
use crate::window::repo_watch::*;
use crate::window::session::*;
use crate::window::sidebar::*;
use crate::window::tools_host::*;
use crate::workdir;
use crate::worktree::ignore::IgnoreSet;

#[cfg(test)]
use crate::window::session::CompareCollapse;
use crate::window::session::{HistoryReload, TreeScrollHold};
pub(crate) fn capture_repo_view(reload: &HistoryReload, repo: &Path) {
    let mut expanded: Vec<PathBuf> = reload.changes.expanded.borrow().iter().cloned().collect();
    expanded.sort();
    let history = reload.history_cursor.get();
    let (editor_scroll, viewer_scroll) = reload.editor.capture_scroll_place();
    let (compare_left_editor, compare_left_viewer, compare_right_editor, compare_right_viewer) =
        if reload.editor.compare_showing() {
            let (left_editor, left_viewer) = reload.editor.capture_compare_scroll(false);
            let (right_editor, right_viewer) = reload.editor.capture_compare_scroll(true);
            (left_editor, left_viewer, right_editor, right_viewer)
        } else {
            (0, 0, 0, 0)
        };
    let view = workdir::RepoView {
        tab: reload.changes.tab.get(),
        tree_file: reload.changes.tree_current.borrow().clone(),
        tree_cursor: reload.changes.tree_cursor.borrow().clone(),
        tree_picks: reload.changes.tree_picks.borrow().clone(),
        expanded,
        github_file: reload.changes.current.borrow().clone(),
        history_commit: history.map(|cursor| cursor.commit),
        history_file: history.and_then(|cursor| cursor.file),
        clipboard: reload.changes.clipboard.borrow().clone(),
        editor_scroll,
        viewer_scroll,
        compare_left_editor,
        compare_left_viewer,
        compare_right_editor,
        compare_right_viewer,
    };
    reload
        .repo_views
        .borrow_mut()
        .insert(repo.to_path_buf(), view);
}

pub(crate) fn reset_repo_view(reload: &HistoryReload) {
    reload.changes.last.replace(None);
    reload.changes.current.replace(None);
    reload.changes.cursor.replace(None);
    reload.changes.tab.set(workdir::RepoTab::Repository);
    reload.changes.tab_user.set(false);
    reload.changes.expanded.borrow_mut().clear();
    reload.changes.tree_current.replace(None);
    reload.changes.tree_cursor.replace(None);
    reload.changes.tree_picks.replace(Vec::new());
    reload.changes.tree_rows.replace(Vec::new());
    reload.changes.tree_source_paths.replace(None);
    reset_tree_index_state(reload);
    reload.changes.clipboard.replace(Vec::new());
    finish_tree_drag(reload);
    if !reload.changes.tree_filter.text().is_empty() {
        reload.changes.tree_filter.set_text("");
    }
    reload.history_cursor.set(None);
    if let Some(row) = reload.selected_file.borrow_mut().take() {
        row.remove_css_class("selected");
    }
    reload.changes.stash_review.replace(None);
    reload.changes.stash_review_continue.set(false);
    reload.preview.clear_stash_compare_chrome();
    reload.conflicts.use_both_paths.borrow_mut().clear();
    if github_account_view_open(reload) {
        set_github_account_open(reload, false);
    }
    if stash_files_view_open(reload) {
        set_stash_files_open(reload, false);
    }
    reload.preview.show_none();
    cancel_folder_tally(reload);
    let (title, body) = tree_empty_copy();
    reload.editor.show_none(title, body);
    reload.editor.clear_undo_buffers();
    reload.editor.clear_file_nav();
    reload.changes.tree_scroll.armed.set(false);
    reload.changes.tree_scroll.reveal.set(None);
    reload.changes.tree_scroll.saved.set(0.0);
    clear_files_typeahead(reload);
    if let Some(scroll) = files_tree_scrolled(&reload.changes.files) {
        scroll.vadjustment().set_value(0.0);
    }
    rebuild_ignore_set(reload);
}

pub(crate) fn reset_tree_index_state(reload: &HistoryReload) {
    reload.changes.tree_menu_rel.replace(None);
    reload.changes.tree_index.replace(Vec::new());
    reload.changes.tree_index_ready.set(false);
    reload.changes.tree_index_inflight.set(false);
    reload
        .changes
        .tree_index_gen
        .set(reload.changes.tree_index_gen.get().wrapping_add(1));
}

/// Replace the Files dimming snapshot in one assignment.
pub(crate) fn rebuild_ignore_set(reload: &HistoryReload) {
    let path = reload.opened_repo.borrow().clone();
    let cached = cached_git_excludes_path(reload);
    let next = path.and_then(|path| {
        git::open_repository(&path).ok().map(|repo| {
            let set = match cached.as_ref() {
                Some(excludes) => IgnoreSet::from_repo_with(&repo, Some(excludes)),
                None => IgnoreSet::from_repo(&repo),
            };
            Rc::new(set)
        })
    });
    *reload.ignore_set.borrow_mut() = next;
}

/// Reload tracked paths on the snapshot already in use.
///
/// A missing snapshot is built from the repository. Index rules stay cached
/// until a gitignore, exclude, or config watch drops them.
pub(crate) fn sync_ignore_index(reload: &HistoryReload) {
    let path = reload.opened_repo.borrow().clone();
    let set = {
        let guard = reload.ignore_set.borrow();
        guard.clone()
    };
    if let Some(path) = path.as_ref() {
        if let Some(set) = set {
            if let Ok(repo) = git::open_repository(path) {
                set.note_source(&repo, crate::worktree::ignore::IgnoreSource::Index, None);
                return;
            }
        }
    }
    rebuild_ignore_set(reload);
}

pub(crate) fn restore_repo_view(reload: &HistoryReload, repo: &Path) {
    let Some(view) = reload.repo_views.borrow().get(repo).cloned() else {
        return;
    };
    *reload.changes.expanded.borrow_mut() = view.expanded.iter().cloned().collect();
    let picks = if view.tree_picks.is_empty() {
        view.tree_file.clone().into_iter().collect()
    } else {
        view.tree_picks.clone()
    };
    reload
        .changes
        .tree_current
        .replace(view.tree_file.clone().or_else(|| picks.first().cloned()));
    reload
        .changes
        .tree_cursor
        .replace(view.tree_cursor.clone().or_else(|| view.tree_file.clone()));
    reload.changes.tree_picks.replace(picks.clone());
    reload.changes.clipboard.replace(view.clipboard.clone());
    reload.changes.current.replace(view.github_file.clone());
    reload.changes.cursor.replace(view.github_file.clone());
    reload
        .editor
        .queue_scroll_place(view.editor_scroll, view.viewer_scroll);
    let conflicted = reload
        .changes
        .last
        .borrow()
        .as_ref()
        .is_some_and(git::WorktreeStatus::has_conflicts);
    let tab = if conflicted {
        workdir::RepoTab::Commits
    } else {
        workdir::repo_view_tab(Some(&view))
    };
    show_repo_tab(reload, tab, false);
    if conflicted {
        show_open_conflict(reload);
        return;
    }
    if view.tab == workdir::RepoTab::Repository && picks.len() == 2 {
        reload.editor.queue_compare_scroll(
            view.compare_left_editor,
            view.compare_left_viewer,
            view.compare_right_editor,
            view.compare_right_viewer,
        );
        show_tree_picks_preview(reload);
    }
    if view.tab == workdir::RepoTab::History {
        if let Some(commit) = view.history_commit {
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
    }
}

/// Return to the empty canvas. The window and path button stay.
pub(crate) fn unload_repository(reload: &HistoryReload) {
    if reload.opened_repo.borrow().is_none() {
        return;
    }
    if let Some(repo) = reload.opened_repo.borrow().clone() {
        capture_repo_view(reload, &repo);
    }
    reload.monitors.borrow_mut().clear();
    reload.worktree_watches.borrow_mut().clear();
    reload.worktree_watch_capped.set(false);
    reload.excludes_watch.borrow_mut().take();
    reload.excludes_rules_pending.set(false);
    reload.files_pending.borrow_mut().clear();
    if let Some(id) = reload.debounce.borrow_mut().take() {
        id.remove();
    }
    if let Some(id) = reload.files_debounce.borrow_mut().take() {
        id.remove();
    }
    stop_status_poll(reload);
    reload.refreshing.set(false);
    reload.refresh_pending.set(false);
    *reload.opened_repo.borrow_mut() = None;
    *reload.selected_branch.borrow_mut() = None;
    if let Some(row) = reload.selected_file.borrow_mut().take() {
        row.remove_css_class("selected");
    }
    reload.changes.stash_review.replace(None);
    reload.changes.stash_review_continue.set(false);
    reload.preview.clear_stash_compare_chrome();
    reload.conflicts.use_both_paths.borrow_mut().clear();
    reload.preview.show_none();
    let (title, body) = tree_empty_copy();
    reload.editor.show_none(title, body);
    reload.editor.clear_undo_buffers();
    reload.editor.clear_file_nav();
    reload.changes.current.replace(None);
    reload.changes.cursor.replace(None);
    finish_tree_drag(reload);
    reload.history_cursor.set(None);
    replace_rows(&[], reload);
    reload.ignore_branch.set(true);
    reload.branches.set_model(Some(&gtk::StringList::new(&[])));
    reload.branches.set_sensitive(false);
    reload.ignore_branch.set(false);
    reload.stack.set_visible_child_name("empty");
    reload.tools_wide_closed_latch.set(true);
    apply_tools_pane_mode(reload, ToolsPaneMode::Hidden);
    if pane::tools_reset_expanded_on_hide(true) {
        reload.tools_expanded.set(false);
        sync_tools_full_button(reload);
    }
    close_all_tools_tabs(reload);
    activate_history_mode(reload);
    refresh_changes(reload);
    refresh_conflicts(reload);
    update_path_button(reload);
    sync_repo_chrome(reload);
}

pub(crate) fn wire_repo_tree(reload: &HistoryReload) {
    reload.changes.tab_files.connect_toggled(clone!(
        #[strong]
        reload,
        move |button| {
            if reload.changes.ignore_tab.get() || !button.is_active() {
                return;
            }
            show_repo_tab(&reload, workdir::RepoTab::Repository, true);
        }
    ));
    reload.changes.tab_commits.connect_toggled(clone!(
        #[strong]
        reload,
        move |button| {
            if reload.changes.ignore_tab.get() || !button.is_active() {
                return;
            }
            show_repo_tab(&reload, workdir::RepoTab::Commits, true);
        }
    ));
    reload.changes.tab_history.connect_toggled(clone!(
        #[strong]
        reload,
        move |button| {
            if reload.changes.ignore_tab.get() || !button.is_active() {
                return;
            }
            show_repo_tab(&reload, workdir::RepoTab::History, true);
        }
    ));
    reload.changes.new_file.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            reload.changes.tree_menu_rel.replace(None);
            prompt_tree_create(&reload, false);
        }
    ));
    reload.changes.new_folder.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            reload.changes.tree_menu_rel.replace(None);
            prompt_tree_create(&reload, true);
        }
    ));
    reload.changes.delete_file.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            reload.changes.tree_menu_rel.replace(None);
            confirm_tree_delete(&reload);
        }
    ));
    reload.changes.tree_filter.connect_changed(clone!(
        #[strong]
        reload,
        move |_| {
            clear_files_typeahead(&reload);
            schedule_tree_filter(&reload);
        }
    ));
    let drag_scroll_y = Rc::new(Cell::new(0.0f64));
    let drag_scroll_timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let drop = gtk::DropTarget::new(
        glib::Type::INVALID,
        gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY,
    );
    drop.set_types(&[gtk::gdk::FileList::static_type(), String::static_type()]);
    drop.set_preload(true);
    let drop_track = Rc::new(RefCell::new(TreeDropTrack {
        folder: None,
        timer: None,
    }));
    drop.connect_accept(|_, gdk_drop| {
        let formats = gdk_drop.formats();
        formats.contains_type(gtk::gdk::FileList::static_type())
            || formats.contain_mime_type(workdir::URI_LIST_MIME)
    });
    drop.connect_enter(clone!(
        #[strong]
        reload,
        #[strong]
        drop_track,
        move |target, _x, y| {
            if reload.changes.tree_drag_cancelled.get() {
                clear_tree_drop_hover(&reload, &drop_track);
                return gtk::gdk::DragAction::empty();
            }
            set_files_drop_highlight(&reload, true);
            update_tree_drop_hover(&reload, &drop_track, y);
            tree_drop_hover_action(&reload, y, tree_drop_action_for_target(target))
        }
    ));
    drop.connect_motion(clone!(
        #[strong]
        reload,
        #[strong]
        drop_track,
        #[strong]
        drag_scroll_y,
        #[strong]
        drag_scroll_timer,
        move |target, _x, y| {
            if reload.changes.tree_drag_cancelled.get() {
                clear_tree_drop_hover(&reload, &drop_track);
                return gtk::gdk::DragAction::empty();
            }
            set_files_drop_highlight(&reload, true);
            update_tree_drop_hover(&reload, &drop_track, y);
            drag_scroll_y.set(y);
            kick_files_drag_scroll(&reload, &drag_scroll_y, &drag_scroll_timer);
            tree_drop_hover_action(&reload, y, tree_drop_action_for_target(target))
        }
    ));
    drop.connect_leave(clone!(
        #[strong]
        reload,
        #[strong]
        drop_track,
        #[strong]
        drag_scroll_timer,
        move |_| {
            stop_files_drag_scroll(&drag_scroll_timer);
            clear_tree_drop_hover(&reload, &drop_track);
        }
    ));
    drop.connect_drop(clone!(
        #[strong]
        reload,
        #[strong]
        drop_track,
        #[strong]
        drag_scroll_timer,
        move |target, value, _x, y| {
            stop_files_drag_scroll(&drag_scroll_timer);
            if reload.changes.tree_drag_cancelled.get()
                || tree_drop_hits_source(&reload, y)
                || tree_drop_hover_refused(&reload, y)
            {
                clear_tree_drop_hover(&reload, &drop_track);
                finish_tree_drag(&reload);
                return false;
            }
            let op = tree_drop_op_for_target(target);
            let dest = tree_drop_dest(&reload, y);
            clear_tree_drop_hover(&reload, &drop_track);
            let handled = if op == workdir::TreeDropOp::Copy {
                paste_drop_value(&reload, value, &dest)
            } else {
                apply_drop_value(&reload, value, &dest, op)
            };
            finish_tree_drag(&reload);
            handled
        }
    ));
    reload.changes.files.set_vexpand(true);
    reload.changes.files.add_controller(drop);
    let empty = gtk::GestureClick::new();
    empty.set_button(1);
    empty.connect_pressed(clone!(
        #[strong]
        reload,
        move |_, n_press, x, y| {
            if n_press != 1 {
                return;
            }
            let list = reload.changes.files.clone();
            let hit_row = list
                .pick(x, y, gtk::PickFlags::DEFAULT)
                .is_some_and(widget_is_list_row);
            if workdir::tree_empty_list_deselects(hit_row) {
                deselect_tree_editor(&reload);
            }
        }
    ));
    reload.changes.files.add_controller(empty);
    wire_tree_context_menu(reload);
}

pub(crate) fn wire_tree_context_menu(reload: &HistoryReload) {
    let group = gio::SimpleActionGroup::new();
    let add = |name: &str, item: workdir::TreeMenuItem| {
        let action = gio::SimpleAction::new(name, None);
        action.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| handle_tree_menu(&reload, item)
        ));
        group.add_action(&action);
    };
    add("new-file", workdir::TreeMenuItem::NewFile);
    add("new-folder", workdir::TreeMenuItem::NewFolder);
    add("copy", workdir::TreeMenuItem::Copy);
    add("rename", workdir::TreeMenuItem::Rename);
    reload.changes.tree_paste.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| handle_tree_menu(&reload, workdir::TreeMenuItem::Paste)
    ));
    group.add_action(&reload.changes.tree_paste);
    reload.changes.files.clipboard().connect_changed(clone!(
        #[strong]
        reload,
        move |_| {
            if !reload.changes.clip_from_app.replace(false) {
                reload.changes.clipboard.borrow_mut().clear();
            }
            sync_tree_paste_enabled(&reload);
        }
    ));
    sync_tree_paste_enabled(reload);
    add("delete", workdir::TreeMenuItem::Delete);
    add("versions", workdir::TreeMenuItem::Versions);
    add("pin-worklist", workdir::TreeMenuItem::PinWorklist);
    add("properties", workdir::TreeMenuItem::Properties);
    add("expand", workdir::TreeMenuItem::Expand);
    add("collapse", workdir::TreeMenuItem::Collapse);
    reload
        .changes
        .files_page
        .insert_action_group("tree", Some(&group));
    // GTK 4.18 emits closed before the menu action. Drop the ring now and
    // leave tree_menu_rel until that action, or this idle, has finished.
    reload.changes.tree_menu.connect_closed(clone!(
        #[strong]
        reload,
        move |_| {
            clear_menu_target_ring(&reload);
            let still_targeted = reload.changes.tree_menu_rel.borrow().is_some();
            if !still_targeted {
                return;
            }
            let later = reload.clone();
            glib::idle_add_local_once(move || {
                if later.changes.tree_menu.is_visible() {
                    return;
                }
                later.changes.tree_menu_rel.replace(None);
                clear_menu_target_ring(&later);
            });
        }
    ));
    let right = gtk::GestureClick::new();
    right.set_button(workdir::tree_context_button());
    right.set_propagation_phase(gtk::PropagationPhase::Capture);
    right.connect_pressed(clone!(
        #[strong]
        reload,
        move |gesture, n_press, x, y| {
            if n_press != 1 {
                return;
            }
            let Some(origin) = gesture.widget() else {
                return;
            };
            if !open_tree_context_at(&reload, &origin, x, y) {
                return;
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
        }
    ));
    reload.changes.files_page.add_controller(right);
    wire_tree_menu_outside_dismiss(reload);
}

/// Left-click anywhere except the popover dismisses. Capture so widgets that
/// claim the click (markdown Preview) still close the menu. Autohide stays
/// off so a right-click on another row moves the menu instead of eating the
/// event.
pub(crate) fn wire_tree_menu_outside_dismiss(reload: &HistoryReload) {
    let dismiss = gtk::GestureClick::new();
    dismiss.set_button(1);
    dismiss.set_propagation_phase(gtk::PropagationPhase::Capture);
    dismiss.connect_pressed(clone!(
        #[strong]
        reload,
        move |gesture, n_press, x, y| {
            if n_press != 1 || !reload.changes.tree_menu.is_visible() {
                return;
            }
            let Some(origin) = gesture.widget() else {
                return;
            };
            if let Some(picked) = origin.pick(x, y, gtk::PickFlags::DEFAULT) {
                let menu = reload.changes.tree_menu.upcast_ref::<gtk::Widget>();
                if &picked == menu || menu.is_ancestor(&picked) {
                    return;
                }
            }
            dismiss_tree_menu(&reload);
        }
    ));
    reload.picker_host.add_controller(dismiss);
}

/// Clicking another window or the desktop deactivates this window; close the menu.
pub(crate) fn wire_tree_menu_app_inactive(reload: &HistoryReload, window: &adw::ApplicationWindow) {
    window.connect_is_active_notify(clone!(
        #[strong]
        reload,
        move |window| {
            if !window.is_active() {
                dismiss_tree_menu(&reload);
            }
        }
    ));
}

pub(crate) fn handle_tree_menu(reload: &HistoryReload, item: workdir::TreeMenuItem) {
    let menu_rel = reload.changes.tree_menu_rel.borrow().clone();
    hide_tree_menu(reload);
    reload.changes.tree_menu_rel.replace(menu_rel);
    match workdir::tree_menu_action(item) {
        workdir::TreeMenuAction::CreateFile => prompt_tree_create(reload, false),
        workdir::TreeMenuAction::CreateDir => prompt_tree_create(reload, true),
        workdir::TreeMenuAction::Copy => tree_copy(reload),
        workdir::TreeMenuAction::Paste => tree_paste(reload),
        workdir::TreeMenuAction::Rename => prompt_tree_rename(reload),
        workdir::TreeMenuAction::Delete => confirm_tree_delete(reload),
        workdir::TreeMenuAction::Versions => open_tree_file_versions(reload),
        workdir::TreeMenuAction::PinWorklist => pin_tree_file_to_worklist(reload),
        workdir::TreeMenuAction::Properties => show_tree_properties(reload),
        workdir::TreeMenuAction::Expand => tree_expand_folder(reload),
        workdir::TreeMenuAction::Collapse => tree_collapse_folder(reload),
    }
    reload.changes.tree_menu_rel.replace(None);
}

fn pin_tree_file_to_worklist(reload: &HistoryReload) {
    let Some(rel) = current_tree_rel(reload) else {
        return;
    };
    if current_tree_is_dir(reload, &rel) {
        return;
    }
    reload.editor.toggle_worklist_pin_path(&rel);
}

pub(crate) fn open_tree_file_versions(reload: &HistoryReload) {
    let Some(rel) = current_tree_rel(reload) else {
        return;
    };
    let is_dir = current_tree_is_dir(reload, &rel);
    let pdf = media::preview_kind(&rel, None) == Some(media::PreviewKind::Pdf);
    if !editor::file_versions_offered(true, is_dir, pdf) {
        return;
    }
    if editor_needs_leave(reload) && reload.editor.current_rel().as_deref() != Some(rel.as_path()) {
        request_leave_editor(reload, PendingLeave::FileVersions { rel });
        return;
    }
    apply_tree_file_versions(reload, &rel);
}

pub(crate) fn apply_tree_file_versions(reload: &HistoryReload, rel: &Path) {
    select_tree_path_apply(reload, rel, false);
    if reload.editor.current_rel().as_deref() != Some(rel) {
        return;
    }
    reload.editor.set_versions_active(true);
    enter_file_versions(reload);
}

pub(crate) fn show_tree_properties(reload: &HistoryReload) {
    let rels = {
        let menu_rel = reload.changes.tree_menu_rel.borrow().clone();
        let picks = reload.changes.tree_picks.borrow().clone();
        if let Some(rel) = menu_rel {
            if picks.len() >= 2 && picks.iter().any(|pick| pick == &rel) {
                picks
            } else {
                vec![rel]
            }
        } else if picks.len() >= 2 {
            picks
        } else {
            current_tree_rel(reload).into_iter().collect()
        }
    };
    if rels.is_empty() {
        return;
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let mut infos = Vec::new();
    for rel in &rels {
        match workdir::load_path_properties(&repo, rel) {
            Ok(info) => infos.push(info),
            Err(err) => {
                reload.post_toast(adw::Toast::new(&format!(
                    "Could not read properties: {err}"
                )));
                return;
            }
        }
    }
    let Some(sheet) = workdir::combine_path_properties(&infos) else {
        return;
    };
    present_path_properties(reload, &sheet, infos.first());
}

const PROPERTIES_DIALOG_WIDTH: i32 = 400;
const PROPERTIES_ICON_PX: i32 = 64;

fn properties_value_label(value: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(value)
        .selectable(true)
        .wrap(false)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .xalign(1.0)
        .hexpand(true)
        .halign(gtk::Align::Fill)
        .css_classes(["dim-label"])
        .build()
}

fn properties_row(title: &str, value: &str) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(title)
        .activatable(false)
        .build();
    let value = properties_value_label(value);
    value.set_hexpand(true);
    row.add_suffix(&value);
    row
}

fn properties_hero_icon(
    sheet: &workdir::CombinedProperties,
    one: Option<&workdir::PathProperties>,
) -> gtk::Image {
    let content_type = if sheet.count == 1 {
        match one.map(|info| info.kind) {
            Some(workdir::PathKind::Folder) => "inode/directory".to_string(),
            Some(workdir::PathKind::Symlink) => "inode/symlink".to_string(),
            Some(workdir::PathKind::File) => {
                let name = one.map(|info| info.name.as_str()).unwrap_or("");
                let (content_type, _) =
                    gio::content_type_guess(Some(Path::new(name)), None::<&[u8]>);
                content_type.to_string()
            }
            None => "text-x-generic".to_string(),
        }
    } else if sheet.files + sheet.links == 0 {
        "inode/directory".to_string()
    } else {
        "text-x-generic".to_string()
    };
    let image = gtk::Image::from_gicon(&gio::content_type_get_icon(&content_type));
    image.set_pixel_size(PROPERTIES_ICON_PX);
    image.set_halign(gtk::Align::Center);
    image
}

fn present_path_properties(
    reload: &HistoryReload,
    sheet: &workdir::CombinedProperties,
    one: Option<&workdir::PathProperties>,
) {
    let type_label = one
        .filter(|_| sheet.count == 1)
        .map(properties_type_label)
        .unwrap_or_else(|| workdir::combined_kind_label(sheet));
    let size = if sheet.count == 1 {
        one.map(|info| workdir::format_properties_size(info.kind, info.size, info.child_count))
            .unwrap_or_else(|| workdir::combined_size_label(sheet))
    } else {
        workdir::combined_size_label(sheet)
    };
    let size_title = if sheet.files + sheet.links == 0 {
        "Contents"
    } else {
        "Size"
    };
    let hero = gtk::Box::new(gtk::Orientation::Vertical, 8);
    hero.set_halign(gtk::Align::Center);
    hero.set_margin_top(12);
    hero.set_margin_bottom(4);
    hero.append(&properties_hero_icon(sheet, one));
    let name = gtk::Label::builder()
        .label(&sheet.name)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .justify(gtk::Justification::Center)
        .selectable(false)
        .can_focus(false)
        .css_classes(["title-2"])
        .build();
    hero.append(&name);
    let basic = adw::PreferencesGroup::new();
    basic.add(&properties_row("Type", &type_label));
    basic.add(&properties_row(size_title, &size));
    basic.add(&properties_row("Parent Folder", &sheet.location));
    let times = adw::PreferencesGroup::new();
    times.add(&properties_row(
        "Modified",
        &properties_time_range(sheet.modified_min, sheet.modified_max),
    ));
    times.add(&properties_row(
        "Accessed",
        &properties_time_range(sheet.accessed_min, sheet.accessed_max),
    ));
    let page = adw::PreferencesPage::new();
    page.add(&basic);
    page.add(&times);
    let inner = gtk::Box::new(gtk::Orientation::Vertical, 0);
    inner.set_hexpand(true);
    inner.set_size_request(PROPERTIES_DIALOG_WIDTH, -1);
    inner.append(&hero);
    inner.append(&page);
    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(true);
    header.set_title_widget(Some(&adw::WindowTitle::new("Properties", "")));
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&inner));
    let dialog = adw::Dialog::builder()
        .title("Properties")
        .content_width(PROPERTIES_DIALOG_WIDTH)
        .follows_content_size(true)
        .child(&view)
        .build();
    dialog.present(Some(&reload.overlay));
}

fn properties_time_range(min: i64, max: i64) -> String {
    if min == max {
        format_commit_time(min)
    } else {
        format!("{} – {}", format_commit_time(min), format_commit_time(max))
    }
}

fn properties_type_label(info: &workdir::PathProperties) -> String {
    match info.kind {
        workdir::PathKind::Folder => "Folder".to_string(),
        workdir::PathKind::Symlink => "Link".to_string(),
        workdir::PathKind::File => {
            let (content_type, _) =
                gio::content_type_guess(Some(Path::new(&info.name)), None::<&[u8]>);
            gio::content_type_get_description(&content_type).to_string()
        }
    }
}

pub(crate) fn tree_expand_folder(reload: &HistoryReload) {
    let Some(rel) = current_tree_rel(reload) else {
        return;
    };
    if !current_tree_is_dir(reload, &rel) {
        return;
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let children = match workdir::list_children(&repo, &rel) {
        Ok(nodes) => nodes,
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!("Could not list files: {err}")));
            return;
        }
    };
    let open = reload.changes.expanded.borrow().clone();
    let next = workdir::expand_folder_level(open, &rel, &children);
    *reload.changes.expanded.borrow_mut() = next;
    apply_tree_rows(reload);
}

pub(crate) fn tree_collapse_folder(reload: &HistoryReload) {
    let Some(rel) = current_tree_rel(reload) else {
        return;
    };
    if !current_tree_is_dir(reload, &rel) {
        return;
    }
    let open = reload.changes.expanded.borrow().clone();
    let next = workdir::collapse_folder_tree(open, &rel);
    *reload.changes.expanded.borrow_mut() = next;
    apply_tree_rows(reload);
}

pub(crate) fn hide_tree_menu(reload: &HistoryReload) {
    reload.changes.tree_menu_rel.replace(None);
    reload.changes.tree_menu.popdown();
    highlight_tree_place(reload);
}

pub(crate) fn dismiss_tree_menu(reload: &HistoryReload) {
    hide_tree_menu(reload);
}

pub(crate) fn open_tree_context_at(
    reload: &HistoryReload,
    origin: &gtk::Widget,
    x: f64,
    y: f64,
) -> bool {
    let list = reload.changes.files.clone();
    let Some(pt) = origin.compute_point(&list, &gtk::graphene::Point::new(x as f32, y as f32))
    else {
        return false;
    };
    if pt.y() < 0.0 {
        return false;
    }
    if let Some(row) = list.row_at_y(pt.y() as i32) {
        let Some(path) = change_row_path(&row) else {
            return false;
        };
        let is_dir = current_tree_is_dir(reload, Path::new(&path));
        show_tree_context(
            reload,
            Some(Path::new(&path)),
            is_dir,
            &list,
            f64::from(pt.x()),
            f64::from(pt.y()),
        );
        true
    } else {
        show_tree_context(
            reload,
            None,
            false,
            &list,
            f64::from(pt.x()),
            f64::from(pt.y()),
        );
        true
    }
}

pub(crate) fn tree_menu_host_widget(click: &gtk::Widget) -> gtk::Widget {
    debug_assert_eq!(
        workdir::tree_menu_host_kind(),
        workdir::TreeMenuHost::OutsideScroll
    );
    click
        .ancestor(gtk::ScrolledWindow::static_type())
        .and_then(|scroll| scroll.parent())
        .unwrap_or_else(|| click.clone())
}

pub(crate) fn tree_menu_model(
    target: workdir::TreeMenuTarget,
    pinned: bool,
    locked_dir: bool,
    folder_has_children: bool,
) -> gio::Menu {
    let menu = gio::Menu::new();
    let mut section = gio::Menu::new();
    let mut last_kind = None;
    for &item in &workdir::tree_menu_items(target, folder_has_children) {
        if workdir::tree_menu_locked_hides(item, locked_dir) {
            continue;
        }
        let kind = match item {
            workdir::TreeMenuItem::NewFile | workdir::TreeMenuItem::NewFolder => 0u8,
            workdir::TreeMenuItem::Copy
            | workdir::TreeMenuItem::Paste
            | workdir::TreeMenuItem::Rename => 1,
            workdir::TreeMenuItem::Delete => 2,
            workdir::TreeMenuItem::Expand | workdir::TreeMenuItem::Collapse => 3,
            workdir::TreeMenuItem::PinWorklist => 4,
            workdir::TreeMenuItem::Versions => 5,
            workdir::TreeMenuItem::Properties => 6,
        };
        if last_kind.is_some_and(|k| k != kind) {
            menu.append_section(None, &section);
            section = gio::Menu::new();
        }
        last_kind = Some(kind);
        let label = match item {
            workdir::TreeMenuItem::NewFile => "New file",
            workdir::TreeMenuItem::NewFolder => "New folder",
            workdir::TreeMenuItem::Copy => "Copy",
            workdir::TreeMenuItem::Paste => "Paste",
            workdir::TreeMenuItem::Rename => "Rename",
            workdir::TreeMenuItem::Delete => "Delete",
            workdir::TreeMenuItem::PinWorklist => editor::tree_pin_menu_label(pinned),
            workdir::TreeMenuItem::Versions => "Versions",
            workdir::TreeMenuItem::Properties => "Properties",
            workdir::TreeMenuItem::Expand => "Expand",
            workdir::TreeMenuItem::Collapse => "Collapse",
        };
        section.append(Some(label), Some(workdir::tree_menu_action_name(item)));
    }
    menu.append_section(None, &section);
    menu
}

pub(crate) fn sync_repo_tab(reload: &HistoryReload, status: &git::WorktreeStatus, first: bool) {
    reload.changes.tab_bar.set_visible(true);
    let was_conflicted = reload
        .changes
        .last
        .borrow()
        .as_ref()
        .is_some_and(git::WorktreeStatus::has_conflicts);
    let tab = workdir::repo_tab_after_status(
        first,
        was_conflicted,
        status.has_conflicts(),
        reload.changes.tab.get(),
    );
    if first {
        reload.changes.tab_user.set(false);
    }
    show_repo_tab(reload, tab, false);
}

#[derive(Clone)]
pub(crate) enum PendingLeave {
    SelectTree {
        rel: PathBuf,
        activate: bool,
    },
    EscapeDeselect,
    TreePicks {
        picks: Vec<PathBuf>,
        cursor: PathBuf,
    },
    ShowTab {
        tab: workdir::RepoTab,
        user: bool,
    },
    ShowGithubTab,
    ShowGithubAccount,
    Sidebar {
        mode: git::SidebarMode,
        reason: SidebarModeReason,
    },
    CloseRepo,
    OpenRepo {
        path: PathBuf,
        then: Option<crate::window::open_followup::OpenFollowup>,
    },
    OpenInFiles {
        rel: PathBuf,
    },
    FileVersions {
        rel: PathBuf,
    },
    MdLink {
        rel: PathBuf,
        fragment: Option<String>,
        from: Option<editor::FileNavEntry>,
    },
    /// Ctrl+click into the other half. The usual save runs first when that half is dirty.
    DuoLink {
        clicked_right: bool,
        rel: PathBuf,
        fragment: Option<String>,
    },
    FileNavBack,
    FileNavForward,
}

pub(crate) fn editor_needs_leave(reload: &HistoryReload) -> bool {
    matches!(
        editor::leave_editor(reload.editor.is_dirty(), false),
        editor::LeaveEditor::Stay
    )
}

/// Jump into Files without prompting when the buffer is clean or already `rel`.
#[must_use]
pub(crate) fn open_in_files_needs_leave(dirty: bool, current: Option<&Path>, rel: &Path) -> bool {
    dirty && current != Some(rel)
}

pub(crate) fn request_leave_editor(reload: &HistoryReload, pending: PendingLeave) {
    if !save_editor_file(reload) {
        return;
    }
    run_pending_leave(reload, pending);
}

pub(crate) fn run_pending_leave(reload: &HistoryReload, pending: PendingLeave) {
    match pending {
        PendingLeave::SelectTree { rel, activate } => {
            select_tree_path_apply(reload, &rel, activate);
        }
        PendingLeave::EscapeDeselect => deselect_tree_editor(reload),
        PendingLeave::TreePicks { picks, cursor } => {
            apply_tree_picks(reload, picks, cursor);
        }
        PendingLeave::ShowTab { tab, user } => show_repo_tab_apply(reload, tab, user),
        PendingLeave::ShowGithubTab => apply_github_tab(reload),
        PendingLeave::ShowGithubAccount => apply_github_account(reload),
        PendingLeave::Sidebar { mode, reason } => apply_sidebar_mode(reload, mode, reason),
        PendingLeave::CloseRepo => unload_repository(reload),
        PendingLeave::OpenRepo { path, then } => {
            load_history(&path, reload);
            crate::window::open_followup::after_pending_open(reload, &path, then);
        }
        PendingLeave::OpenInFiles { rel } => {
            show_repo_tab_apply(reload, workdir::RepoTab::Repository, true);
            reveal_tree_path(reload, &rel);
        }
        PendingLeave::FileVersions { rel } => apply_tree_file_versions(reload, &rel),
        PendingLeave::MdLink {
            rel,
            fragment,
            from,
        } => apply_md_link(reload, &rel, fragment.as_deref(), from),
        PendingLeave::DuoLink {
            clicked_right,
            rel,
            fragment,
        } => apply_duo_link(reload, clicked_right, &rel, fragment.as_deref()),
        PendingLeave::FileNavBack => apply_file_nav_back(reload),
        PendingLeave::FileNavForward => apply_file_nav_forward(reload),
    }
}

pub(crate) fn add_load_toast(reload: &HistoryReload, message: &str, error: bool) {
    let toast = adw::Toast::new(message);
    toast.set_timeout(0);
    if error {
        toast.set_priority(adw::ToastPriority::High);
    }
    reload.post_toast(toast.clone());
    #[cfg(test)]
    {
        reload.last_load_toast.borrow_mut().replace(toast);
    }
}

fn add_refusal_toast(reload: &HistoryReload, message: &str) {
    if let Some(old) = reload.refusal_toast.borrow_mut().take() {
        old.dismiss();
    }
    let toast = adw::Toast::new(message);
    toast.set_timeout(4);
    toast.set_priority(adw::ToastPriority::Normal);
    reload.post_toast(toast.clone());
    reload.refusal_toast.borrow_mut().replace(toast.clone());
    #[cfg(test)]
    {
        reload.last_load_toast.borrow_mut().replace(toast);
    }
}

fn paint_stream_rejected(reload: &HistoryReload, rel: PathBuf, binary: bool) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let file = workdir::WorktreeFile {
        rel,
        text: None,
        binary,
        editable: false,
    };
    paint_worktree_file(reload, &repo, &file, false);
}

pub(crate) fn bind_file_stream(reload: &HistoryReload) {
    if reload
        .header_host
        .child()
        .is_none_or(|child| child != reload.header.clone().upcast::<gtk::Widget>())
    {
        reload.header_host.set_child(Some(&reload.header));
    }
    if reload.load_bar.parent().as_ref() != Some(reload.header_host.upcast_ref()) {
        reload.header_host.add_overlay(&reload.load_bar);
    }
    let toast_reload = reload.clone();
    reload.editor.connect_stream_toast(move |text, error| {
        add_load_toast(&toast_reload, &text, error);
    });
    let rejected = reload.clone();
    reload.editor.connect_stream_rejected(move |rel, binary| {
        paint_stream_rejected(&rejected, rel, binary);
    });
    let refresh = reload.clone();
    reload.editor.connect_stream_refresh(move || {
        refresh_open_file_from_disk(&refresh);
    });
    let bar_reload = reload.clone();
    reload.editor.connect_load_indicator(move |state| {
        let on_editor = bar_reload.content_host.visible_child_name().as_deref() == Some("editor");
        if on_editor {
            if let Some((fraction, opacity)) = state {
                bar_reload.load_bar.set_fraction(fraction);
                bar_reload.load_bar.set_opacity(opacity);
                bar_reload
                    .load_bar
                    .set_visible(opacity > 0.0 || fraction > 0.0);
                return;
            }
        }
        bar_reload.load_bar.set_opacity(0.0);
    });
}

pub(crate) fn editor_search_available(reload: &HistoryReload) -> bool {
    reload.content_host.visible_child_name().as_deref() == Some("editor")
        && (reload.editor.file_page_showing() || reload.editor.markdown_page_showing())
}

fn editor_disk_mtime(repo: &Path, rel: &Path) -> Option<std::time::SystemTime> {
    let abs = workdir::jail_abs(repo, rel).ok()?;
    let meta = std::fs::symlink_metadata(abs).ok()?;
    if meta.file_type().is_dir() {
        return None;
    }
    meta.modified().ok()
}

/// Why a silent or explicit save did not write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SaveFailKind {
    /// Archive & Close is packing.
    ArchiveHold,
    /// No repository is open.
    NoRepo,
    /// The editor has no path.
    NoFile,
    /// Disk bytes differ from the last write.
    ChangedOnDisk,
    /// The save target is gone.
    NotFound,
    /// `write_file` failed. The kind is the I/O class when one is known.
    Write(Option<std::io::ErrorKind>),
    /// DBG17: still loading, and the user edited.
    StillLoading,
    /// DBG17: the load failed, and the user edited.
    ReadOnly,
}

/// One failed save. `detail` is error text, never file bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SaveFailure {
    pub(crate) kind: SaveFailKind,
    pub(crate) rel: Option<PathBuf>,
    pub(crate) repo: Option<PathBuf>,
    pub(crate) detail: String,
}

/// Result of the shared save core.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum EditorSave {
    /// Bytes were written.
    Saved,
    /// Nothing needed a write.
    Nothing,
    /// The write did not happen.
    Failed(SaveFailure),
}

pub(crate) fn save_editor_file(reload: &HistoryReload) -> bool {
    save_editor_file_kind(reload, true)
}

pub(crate) fn save_editor_file_auto(reload: &HistoryReload) -> bool {
    save_editor_file_kind(reload, false)
}

/// Close uses this. A missing file is [`SaveFailKind::NotFound`] and the buffer stays.
pub(crate) fn try_save_editor_file(reload: &HistoryReload) -> EditorSave {
    classify_editor_save(reload)
}

fn save_editor_file_kind(reload: &HistoryReload, explicit: bool) -> bool {
    match classify_editor_save(reload) {
        EditorSave::Saved | EditorSave::Nothing => true,
        EditorSave::Failed(failure) if failure.kind == SaveFailKind::NotFound => {
            if let Some(rel) = failure.rel.as_ref() {
                close_deleted_open_file(reload, rel);
            }
            true
        }
        EditorSave::Failed(failure) => {
            if let Some(text) = save_failure_toast(&failure) {
                let refusal = matches!(
                    failure.kind,
                    SaveFailKind::StillLoading | SaveFailKind::ReadOnly
                );
                if refusal {
                    if explicit {
                        add_refusal_toast(reload, &text);
                    }
                } else {
                    reload.post_toast(adw::Toast::new(&text));
                }
            }
            false
        }
    }
}

fn save_failure_toast(failure: &SaveFailure) -> Option<String> {
    match failure.kind {
        SaveFailKind::NoFile => None,
        SaveFailKind::NoRepo => Some("Could not save file: no repository is open.".to_string()),
        SaveFailKind::ArchiveHold => Some(failure.detail.clone()),
        SaveFailKind::ChangedOnDisk => {
            Some("This file changed on disk and was not saved.".to_string())
        }
        SaveFailKind::StillLoading => Some("Not saved. The file is still loading.".to_string()),
        SaveFailKind::ReadOnly => Some("Not saved. The file is read-only.".to_string()),
        SaveFailKind::Write(_) => Some(format!("Could not save file: {}", failure.detail)),
        SaveFailKind::NotFound => None,
    }
}

fn classify_editor_save(reload: &HistoryReload) -> EditorSave {
    crate::window::archive_auto::note_archive_activity(reload);
    if let Some(notice) =
        crate::library::archive_write::archive_hold_notice(reload.editor.editing_frozen())
    {
        return EditorSave::Failed(SaveFailure {
            kind: SaveFailKind::ArchiveHold,
            rel: reload.editor.current_rel(),
            repo: reload.opened_repo.borrow().clone(),
            detail: notice.to_string(),
        });
    }
    reload.editor.cancel_autosave();
    match reload.editor.save_load_guard() {
        editor::SaveLoadGuard::StillLoading => {
            return EditorSave::Failed(plain_failure(
                reload,
                SaveFailKind::StillLoading,
                "still loading",
            ));
        }
        editor::SaveLoadGuard::ReadOnly => {
            return EditorSave::Failed(plain_failure(reload, SaveFailKind::ReadOnly, "read-only"));
        }
        editor::SaveLoadGuard::Write => {}
    }
    let text = reload.editor.buffer_text();
    let differs = reload
        .editor
        .saved_text()
        .is_some_and(|saved| !editor::autosave_skips_identical(&saved, &text));
    if !differs {
        return EditorSave::Nothing;
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return EditorSave::Failed(SaveFailure {
            kind: SaveFailKind::NoRepo,
            rel: reload.editor.current_rel(),
            repo: None,
            detail: "no repository is open".to_string(),
        });
    };
    let Some(rel) = reload.editor.current_rel() else {
        return EditorSave::Failed(SaveFailure {
            kind: SaveFailKind::NoFile,
            rel: None,
            repo: Some(repo),
            detail: "no file is open".to_string(),
        });
    };
    if !open_file_exists_on_disk(&repo, &rel) {
        return EditorSave::Failed(SaveFailure {
            kind: SaveFailKind::NotFound,
            rel: Some(rel),
            repo: Some(repo),
            detail: "not found".to_string(),
        });
    }
    if let Some(stored) = reload.editor.stored_mtime() {
        let current = editor_disk_mtime(&repo, &rel);
        let mtime_ok = current.is_some_and(|disk| editor::autosave_mtime_matches(stored, disk));
        if !mtime_ok {
            let saved = reload.editor.saved_text().unwrap_or_default();
            let disk_text = workdir::load_file(&repo, &rel)
                .ok()
                .and_then(|file| file.text);
            let outside =
                disk_text.is_none_or(|disk| editor::autosave_refuses_stale_disk(&saved, &disk));
            if outside {
                return EditorSave::Failed(SaveFailure {
                    kind: SaveFailKind::ChangedOnDisk,
                    rel: Some(rel),
                    repo: Some(repo),
                    detail: "changed on disk".to_string(),
                });
            }
            if let Some(mtime) = current {
                reload.editor.set_file_mtime(mtime, true);
            }
        }
    }
    match workdir::write_file(&repo, &rel, &text) {
        Ok(()) => {
            if let Some(mtime) = editor_disk_mtime(&repo, &rel) {
                reload.editor.set_file_mtime(mtime, true);
            } else {
                reload.editor.clear_file_mtime();
            }
            reload.editor.mark_saved();
            // One status refresh so the new unstaged path picks up the name color.
            refresh_changes(reload);
            EditorSave::Saved
        }
        Err(err) => EditorSave::Failed(SaveFailure {
            kind: SaveFailKind::Write(io_kind_from_workdir(&err)),
            rel: Some(rel),
            repo: Some(repo),
            detail: err.to_string(),
        }),
    }
}

fn plain_failure(reload: &HistoryReload, kind: SaveFailKind, detail: &str) -> SaveFailure {
    SaveFailure {
        kind,
        rel: reload.editor.current_rel(),
        repo: reload.opened_repo.borrow().clone(),
        detail: detail.to_string(),
    }
}

fn io_kind_from_workdir(err: &workdir::WorkdirError) -> Option<std::io::ErrorKind> {
    match err {
        workdir::WorkdirError::Io { kind, .. } => Some(*kind),
        _ => None,
    }
}

pub(crate) fn show_repo_tab(reload: &HistoryReload, tab: workdir::RepoTab, user: bool) {
    if tab != workdir::RepoTab::Repository && editor_needs_leave(reload) {
        if user {
            hold_dirty_files_tab(reload, PendingLeave::ShowTab { tab, user });
        }
        return;
    }
    show_repo_tab_apply(reload, tab, user);
}

fn hold_dirty_files_tab(reload: &HistoryReload, pending: PendingLeave) {
    reload.changes.ignore_tab.set(true);
    reload.changes.tab_files.set_active(true);
    reload.changes.ignore_tab.set(false);
    request_leave_editor(reload, pending);
}

pub(crate) fn activate_files_tab(reload: &HistoryReload) {
    show_repo_tab(reload, workdir::RepoTab::Repository, true);
}

/// Ctrl+Shift+F from any tab: show Files and focus the path filter.
pub(crate) fn focus_files_filter(reload: &HistoryReload) {
    if reload.opened_repo.borrow().is_none() {
        return;
    }
    activate_files_tab(reload);
    let filter = reload.changes.tree_filter.clone();
    glib::idle_add_local_once(move || {
        let _ = filter.grab_focus();
        filter.select_region(0, -1);
    });
}

pub(crate) fn activate_github_tab(reload: &HistoryReload) {
    if editor_needs_leave(reload) {
        hold_dirty_files_tab(reload, PendingLeave::ShowGithubTab);
        return;
    }
    apply_github_tab(reload);
}

pub(crate) fn activate_history_tab(reload: &HistoryReload) {
    show_repo_tab(reload, workdir::RepoTab::History, true);
}

pub(crate) fn activate_github_account(reload: &HistoryReload) {
    if editor_needs_leave(reload) {
        hold_dirty_files_tab(reload, PendingLeave::ShowGithubAccount);
        return;
    }
    apply_github_account(reload);
}

fn apply_github_tab(reload: &HistoryReload) {
    show_repo_tab_apply(reload, workdir::RepoTab::Commits, true);
    if github_clean_account_holds(reload) {
        sync_github_clean_chrome(reload, true);
        if github_account_view_open(reload) {
            arm_account_push_default(reload, true);
        }
    } else {
        set_github_account_open(reload, false);
    }
}

fn apply_github_account(reload: &HistoryReload) {
    show_repo_tab_apply(reload, workdir::RepoTab::Commits, true);
    let open = github_account_view_open(reload);
    let has_items = github_account_has_commit_items(reload);
    if github_account_retracts(open, has_items) {
        reload.changes.github_account_auto.set(false);
        set_github_account_open(reload, false);
        return;
    }
    if open {
        return;
    }
    let signed_in = crate::window::library_picker::catalog_signed_in(reload);
    set_github_account_open(reload, workdir::github_account_shortcut_opens(signed_in));
    if github_account_view_open(reload) {
        arm_account_push_default(reload, true);
    }
}

pub(crate) fn show_repo_tab_apply(reload: &HistoryReload, tab: workdir::RepoTab, user: bool) {
    show_repo_tab_apply_at(reload, tab, user, true);
}

fn clear_version_chrome(reload: &HistoryReload) {
    reload.editor.set_versions_active(false);
    reload.preview.version_bar.set_visible(false);
    reload.preview.reset_diff_titles();
}

/// `paint_editor` is false when the caller paints the Files page itself and
/// must not flash **Select a file** or **Folder**.
pub(crate) fn show_repo_tab_apply_at(
    reload: &HistoryReload,
    tab: workdir::RepoTab,
    user: bool,
    paint_editor: bool,
) {
    if user {
        reload.changes.tab_user.set(true);
    }
    let staying_on_commits =
        tab == workdir::RepoTab::Commits && reload.changes.tab.get() == workdir::RepoTab::Commits;
    reload.changes.ignore_tab.set(true);
    reload.changes.tab.set(tab);
    match tab {
        workdir::RepoTab::Repository => {
            clear_account_push_default(reload);
            reload.sidebar_mode.set(git::SidebarMode::Changes);
            reload.changes.inner.set_visible_child_name("files");
            reload.changes.tab_files.set_active(true);
            reload.changes.composer.set_visible(false);
            refresh_tree(reload);
            if paint_editor {
                show_repository_editor(reload);
            }
            sync_compare_collapse(reload);
            let tools_closed = !pane::tools_pane_show_sidebar(reload.tools_mode.get());
            let parked = reload.compare_collapsed.borrow().is_some();
            if tools_closed && parked {
                restore_parked_compare(reload);
            }
        }
        workdir::RepoTab::Commits => {
            reload.sidebar_mode.set(git::SidebarMode::Changes);
            hide_tree_menu(reload);
            reload.changes.inner.set_visible_child_name("commits");
            reload.changes.tab_commits.set_active(true);
            reload.content_host.set_visible_child_name("preview");
            if github_account_view_open(reload) {
                arm_account_push_default(reload, false);
            }
            if !staying_on_commits {
                clear_version_chrome(reload);
                if let Some(status) = reload.changes.last.borrow().clone() {
                    sync_composer_visible(reload, Some(&status));
                    if status.has_conflicts() {
                        show_open_conflict(reload);
                    } else {
                        paint_github_tab_preview(reload, &status);
                    }
                }
            }
        }
        workdir::RepoTab::History => {
            clear_account_push_default(reload);
            clear_version_chrome(reload);
            hide_tree_menu(reload);
            ensure_history_rows(reload);
            reload.sidebar_mode.set(git::SidebarMode::History);
            reload.changes.inner.set_visible_child_name("history");
            reload.changes.tab_history.set_active(true);
            reload.changes.composer.set_visible(false);
            reload.sidebar_stack.set_visible_child_name("changes");
            reload.content_host.set_visible_child_name("preview");
            let (title, body) = history_empty_copy();
            reload.preview.set_empty_copy(title, body);
            if reload.selected_file.borrow().is_none() {
                reload.preview.show_none();
            }
            reveal_pending_history_commit(reload);
        }
    }
    reload.changes.ignore_tab.set(false);
    sync_changes_file_actions(reload);
}

/// Pull an outside save into the open Files editor.
/// A clean buffer takes the new bytes. Unsaved typing stays, with one notice.
pub(crate) fn refresh_open_file_from_disk(reload: &HistoryReload) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let Some(rel) = reload.editor.current_rel() else {
        return;
    };
    if !open_file_exists_on_disk(&repo, &rel) {
        close_deleted_open_file(reload, &rel);
        return;
    }
    if reload.editor.load_blocks_refresh() {
        return;
    }
    if reload.editor.versions.is_active() {
        return;
    }
    // SVG is valid text, but the Files page showing it is the image.
    if reload.editor.showing_media() {
        refresh_open_media_from_disk(reload, &repo, &rel);
        return;
    }
    let Ok(file) = workdir::load_file(&repo, &rel) else {
        return;
    };
    let Some(disk) = file.text else {
        return;
    };
    match editor::disk_refresh_action(
        reload.editor.is_dirty(),
        &reload.editor.buffer_text(),
        &disk,
    ) {
        editor::DiskRefresh::Same => {
            reload.editor.clear_external_warn();
            if let Some(mtime) = editor_disk_mtime(&repo, &rel) {
                reload.editor.set_file_mtime(mtime, true);
            }
        }
        editor::DiskRefresh::Reload => {
            reload.editor.adopt_external_text(&disk);
            if let Some(mtime) = editor_disk_mtime(&repo, &rel) {
                reload.editor.set_file_mtime(mtime, true);
            }
        }
        editor::DiskRefresh::KeepDirty => {
            let saved = reload.editor.saved_text().unwrap_or_default();
            if editor::autosave_echo_keeps_timer(&saved, &disk) {
                // Our own save, then more typing. Leave the quiet timer armed.
                reload.editor.clear_external_warn();
                if let Some(mtime) = editor_disk_mtime(&repo, &rel) {
                    reload.editor.set_file_mtime(mtime, true);
                }
            } else {
                // A real outside edit. A quiet autosave would refuse and toast again.
                reload.editor.cancel_autosave();
                let Some(mtime) = editor_disk_mtime(&repo, &rel) else {
                    return;
                };
                if reload.editor.claim_external_warn(mtime) {
                    reload.post_toast(adw::Toast::new(
                        "This file changed on disk and was not saved.",
                    ));
                }
            }
        }
    }
}

fn refresh_open_media_from_disk(reload: &HistoryReload, repo: &Path, rel: &Path) {
    let Some(kind) = media::preview_kind(rel, None) else {
        return;
    };
    let Some(mtime) = editor_disk_mtime(repo, rel) else {
        return;
    };
    if reload.editor.media_stamp_matches(mtime) {
        return;
    }
    let cap = media::media_byte_cap(kind);
    let Ok(Some(bytes)) = workdir::load_capped_bytes(repo, rel, cap) else {
        return;
    };
    if media::preview_kind(rel, Some(&bytes)) != Some(kind) {
        return;
    }
    reload.editor.refresh_shown_media(rel, &bytes);
    reload.editor.note_media_stamp(mtime);
}

fn open_file_exists_on_disk(repo: &Path, rel: &Path) -> bool {
    workdir::jail_abs(repo, rel)
        .ok()
        .and_then(|abs| std::fs::symlink_metadata(abs).ok())
        .is_some_and(|meta| !meta.file_type().is_dir())
}

fn close_deleted_open_file(reload: &HistoryReload, rel: &Path) {
    reload.editor.cancel_autosave();
    reload.editor.drop_undo_path(rel);
    if reload.changes.tree_current.borrow().as_deref() == Some(rel) {
        reload.changes.tree_current.replace(None);
    }
    if reload.changes.tree_cursor.borrow().as_deref() == Some(rel) {
        reload.changes.tree_cursor.replace(None);
    }
    let picks: Vec<PathBuf> = reload
        .changes
        .tree_picks
        .borrow()
        .iter()
        .filter(|path| path.as_path() != rel)
        .cloned()
        .collect();
    reload.changes.tree_picks.replace(picks.clone());
    highlight_tree_place(reload);
    close_file_versions(reload);
    reload.content_host.set_visible_child_name("editor");
    if picks.len() >= 2 {
        show_tree_picks_preview(reload);
    } else if let [only] = picks.as_slice() {
        select_tree_path_apply(reload, only, false);
    } else {
        let (title, body) = tree_empty_copy();
        reload.editor.show_none(title, body);
    }
}

fn sync_deleted_open_file(reload: &HistoryReload) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let Some(rel) = reload.editor.current_rel() else {
        return;
    };
    if !open_file_exists_on_disk(&repo, &rel) {
        close_deleted_open_file(reload, &rel);
    }
}

pub(crate) fn refresh_tree(reload: &HistoryReload) {
    let missing = reload.ignore_set.borrow().is_none();
    if missing {
        rebuild_ignore_set(reload);
    }
    reload.changes.tree_index.replace(Vec::new());
    reload.changes.tree_index_ready.set(false);
    reload.changes.tree_index_inflight.set(false);
    reload
        .changes
        .tree_index_gen
        .set(reload.changes.tree_index_gen.get().wrapping_add(1));
    apply_tree_rows(reload);
}

fn schedule_tree_filter(reload: &HistoryReload) {
    if reload.changes.tree_filter_queued.replace(true) {
        return;
    }
    let reload = reload.clone();
    glib::idle_add_local_once(move || {
        reload.changes.tree_filter_queued.set(false);
        apply_tree_rows(&reload);
    });
}

pub(crate) fn apply_tree_rows(reload: &HistoryReload) {
    // Opening a folder watches it. Collapsing stops that watch. The list then
    // re-reads the folder, so a hidden ignore change is current when it shows.
    if reload.opened_repo.borrow().is_some() {
        sync_worktree_watches(reload);
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        clear_listbox(&reload.changes.files);
        reload.changes.tree_rows.replace(Vec::new());
        sync_files_empty(reload, 0);
        return;
    };
    let source_paths = match git::source_owned_paths(&repo) {
        Ok(paths) => paths,
        Err(err) => {
            eprintln!("Cannot classify Local only files: {err}");
            None
        }
    };
    reload.changes.tree_source_paths.replace(source_paths);
    let query = reload.changes.tree_filter.text().to_string();
    if workdir::tree_filter_active(&query) {
        if !reload.changes.tree_index_ready.get() {
            if !reload.changes.tree_index_inflight.replace(true) {
                let gen = reload.changes.tree_index_gen.get().wrapping_add(1);
                reload.changes.tree_index_gen.set(gen);
                let reload_bg = reload.clone();
                let repo_bg = repo.clone();
                let repo_check = repo.clone();
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let walked = workdir::list_all_files(&repo_bg);
                    let _ = tx.send(walked);
                });
                glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
                    match rx.try_recv() {
                        Ok(walked) => {
                            if reload_bg.changes.tree_index_gen.get() != gen {
                                return glib::ControlFlow::Break;
                            }
                            reload_bg.changes.tree_index_inflight.set(false);
                            if reload_bg.opened_repo.borrow().as_deref()
                                != Some(repo_check.as_path())
                            {
                                return glib::ControlFlow::Break;
                            }
                            match walked {
                                Ok(files) => {
                                    reload_bg.changes.tree_index.replace(files);
                                    reload_bg.changes.tree_index_ready.set(true);
                                    apply_tree_rows(&reload_bg);
                                }
                                Err(err) => {
                                    reload_bg.post_toast(adw::Toast::new(&format!(
                                        "Could not list files: {err}"
                                    )));
                                }
                            }
                            glib::ControlFlow::Break
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            reload_bg.changes.tree_index_inflight.set(false);
                            glib::ControlFlow::Break
                        }
                    }
                });
            }
            if reload.changes.tree_index.borrow().is_empty() {
                let seed: Vec<PathBuf> = reload
                    .changes
                    .tree_rows
                    .borrow()
                    .iter()
                    .map(|row| row.node.rel.clone())
                    .collect();
                let rows =
                    workdir::filter_tree_rows(&seed, &query, &reload.changes.expanded.borrow());
                fill_tree_rows(reload, rows);
                return;
            }
        }
        let rows = workdir::filter_tree_rows(
            &reload.changes.tree_index.borrow(),
            &query,
            &reload.changes.expanded.borrow(),
        );
        fill_tree_rows(reload, rows);
        return;
    }
    match workdir::flatten_visible(&repo, &reload.changes.expanded.borrow()) {
        Ok(rows) => fill_tree_rows(reload, rows),
        Err(err) => reload.post_toast(adw::Toast::new(&format!("Could not list files: {err}"))),
    }
}

pub(crate) fn fill_tree_rows(reload: &HistoryReload, rows: Vec<workdir::VisibleRow>) {
    let count = rows.len();
    sync_files_empty(reload, count);
    let same = reload.changes.tree_rows.borrow().as_slice() == rows.as_slice();
    // reset_repo_view clears tree_rows without removing ListBox rows. An empty
    // repository then matches and would leave the previous files on screen.
    let widgets = listbox_file_count(&reload.changes.files);
    if same && widgets == count {
        ensure_files_tail(&reload.changes.files);
        highlight_tree_place(reload);
        return;
    }
    // Replacing a focused row scrolls the viewport to the top. Keep the offset,
    // and do not scroll-to-focus while the rows are swapped.
    let saved = files_tree_scroll_value(&reload.changes.files);
    let hold = reload.changes.tree_scroll.clone();
    hold.reveal.set(None);
    hold.saved.set(saved);
    hold.armed.set(true);
    if let Some(scroll) = files_tree_scrolled(&reload.changes.files) {
        if let Some(viewport) = files_tree_viewport(&scroll) {
            viewport.set_scroll_to_focus(false);
        }
    }
    bind_files_tree_scroll(reload);
    resync_tree_list(reload, &rows);
    reload.changes.tree_rows.replace(rows);
    let still = |path: &PathBuf| {
        reload
            .changes
            .tree_rows
            .borrow()
            .iter()
            .any(|row| &row.node.rel == path)
    };
    if reload
        .changes
        .tree_current
        .borrow()
        .as_ref()
        .is_some_and(|path| !still(path))
    {
        reload.changes.tree_current.replace(None);
    }
    if reload
        .changes
        .tree_cursor
        .borrow()
        .as_ref()
        .is_some_and(|path| !still(path))
    {
        reload.changes.tree_cursor.replace(None);
    }
    let picks: Vec<PathBuf> = reload
        .changes
        .tree_picks
        .borrow()
        .iter()
        .filter(|path| still(path))
        .cloned()
        .collect();
    reload.changes.tree_picks.replace(picks);
    highlight_tree_place(reload);
    if let Some(scroll) = files_tree_scrolled(&reload.changes.files) {
        apply_files_tree_scroll(&hold, &reload.changes.files, &scroll.vadjustment());
    }
    schedule_files_tree_scroll_settle(reload);
    sync_deleted_open_file(reload);
}

/// Nautilus list-view small (`NAUTILUS_LIST_ICON_SIZE_SMALL`).
const TREE_ICON_PX: i32 = 16;
/// Pin glyph, about 25% under the 16px row icons. The slot stays 16px.
const TREE_PIN_PX: i32 = 12;
/// Change-dot glyph. Same size as the GitHub-tab pending dot. The slot stays 16px.
const TREE_CHANGE_DOT_PX: i32 = 8;
/// Gap between the pin slot and the change-dot slot.
/// End-aligned glyphs keep the same edge-to-edge gap as the old centered pair.
const TREE_CHROME_GAP: i32 = 2;
/// Inset after the change-dot. The pair sits at the row's right edge.
const TREE_CHROME_END_PAD: i32 = 2;
const TREE_ROW_Y_PAD: i32 = 3;
/// Space above each Files row. Outside the selection, so the highlight stays put.
const TREE_ROW_GAP: i32 = 2;
/// Empty row under the last file. One file tall, not a selectable row.
const FILES_LIST_TAIL: &str = "files-list-tail";

/// Collapsed: `folder-visiting-symbolic`; expanded: `folder-open-symbolic`.
fn tree_folder_icon_name(expanded: bool) -> &'static str {
    if expanded {
        "folder-open-symbolic"
    } else {
        "folder-visiting-symbolic"
    }
}

fn tree_sized_icon(image: gtk::Image) -> gtk::Image {
    image.set_pixel_size(TREE_ICON_PX);
    image
}

/// A drag that starts on the folder arrow is not a move.
fn drag_point_on_folder_arrow(widget: &gtk::Widget, x: f64, y: f64) -> bool {
    let Some(arrow) = find_css_class(widget, "files-folder-arrow") else {
        return false;
    };
    // Before allocate, compute_bounds is a placeholder that covers the row origin.
    if arrow.width() < 1 || arrow.height() < 1 {
        return false;
    }
    let Some(bounds) = arrow.compute_bounds(widget) else {
        return false;
    };
    bounds.contains_point(&gtk::graphene::Point::new(x as f32, y as f32))
}

/// Fixed 16px column. The glyph can fade; the slot does not.
fn tree_chrome_slot() -> gtk::Box {
    let slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    slot.set_size_request(TREE_ICON_PX, TREE_ICON_PX);
    slot.set_halign(gtk::Align::Center);
    slot.set_valign(gtk::Align::Center);
    slot.set_can_target(false);
    slot
}

/// Keep the image in the layout so a hidden glyph still holds its column.
fn show_row_glyph(widget: &gtk::Widget, show: bool) {
    widget.set_visible(true);
    widget.set_opacity(if show { 1.0 } else { 0.0 });
    widget.set_can_target(false);
    widget.update_state(&[gtk::accessible::State::Hidden(!show)]);
}

/// Trailing `[pin][change-dot]`. Both slots stay allocated on every row.
fn local_only_status<'a>(
    status_paths: &'a [&str],
    source: Option<&std::collections::BTreeSet<String>>,
) -> Vec<&'a str> {
    let Some(source) = source else {
        return Vec::new();
    };
    status_paths
        .iter()
        .copied()
        .filter(|rel| !source.contains(*rel))
        .collect()
}

fn tree_row_chrome(
    is_dir: bool,
    status_paths: &[&str],
    rel: &str,
    pinned: bool,
    local_only: &[&str],
) -> gtk::Box {
    let chrome = gtk::Box::new(gtk::Orientation::Horizontal, TREE_CHROME_GAP);
    chrome.add_css_class("files-row-chrome");
    chrome.set_halign(gtk::Align::End);
    chrome.set_valign(gtk::Align::Center);
    chrome.set_hexpand(false);
    chrome.set_can_target(false);

    let pin_slot = tree_chrome_slot();
    let pin = gtk::Image::from_icon_name("view-pin-symbolic");
    pin.set_pixel_size(TREE_PIN_PX);
    pin.add_css_class("files-row-pin");
    pin.set_halign(gtk::Align::End);
    pin.set_valign(gtk::Align::Center);
    pin.set_tooltip_text(Some("Pinned to Worklist"));
    show_row_glyph(
        pin.upcast_ref(),
        editor::files_row_pin_visible(is_dir, pinned),
    );
    pin_slot.append(&pin);

    let dot_slot = tree_chrome_slot();
    let dot = gtk::Image::from_icon_name("media-record-symbolic");
    dot.set_pixel_size(TREE_CHANGE_DOT_PX);
    dot.add_css_class("changes-pending-dot");
    dot.add_css_class("files-row-change-dot");
    dot.set_halign(gtk::Align::End);
    dot.set_valign(gtk::Align::Center);
    dot.set_tooltip_text(Some("Uncommitted changes"));
    show_row_glyph(
        dot.upcast_ref(),
        editor::row_shows_uncommitted_change(is_dir, status_paths, rel, local_only),
    );
    dot_slot.append(&dot);

    chrome.append(&pin_slot);
    chrome.append(&dot_slot);
    chrome
}

pub(crate) fn append_tree_row(
    reload: &HistoryReload,
    row: &workdir::VisibleRow,
    set: Option<&IgnoreSet>,
) {
    let display = &row.node.name;
    let rel = row.node.rel.to_string_lossy().into_owned();
    let indent = 4 + i32::try_from(row.depth).unwrap_or(0) * 12;
    let name = gtk::Label::builder()
        .label(display.as_str())
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .xalign(0.0)
        .hexpand(true)
        .tooltip_text(&rel)
        .css_classes(["commit-file-name"])
        .build();
    let status_paths = loaded_status_paths(reload);
    let status_refs: Vec<&str> = status_paths.iter().map(String::as_str).collect();
    let local_only = {
        let source = reload.changes.tree_source_paths.borrow();
        local_only_status(&status_refs, source.as_ref())
    };
    sync_name_uncommitted(&name, row.node.is_dir, &status_refs, &rel, &local_only);
    let dimmed = set.is_some_and(|set| set.is_dimmed(&rel, row.node.is_dir));
    sync_name_ignored(&name, dimmed);
    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    box_.set_margin_start(indent);
    box_.set_margin_end(TREE_CHROME_END_PAD);
    box_.set_margin_top(TREE_ROW_Y_PAD);
    box_.set_margin_bottom(TREE_ROW_Y_PAD);
    let arrow_dragged = Rc::new(Cell::new(false));
    let row_dragged = Rc::new(Cell::new(false));
    let press_on_arrow = Rc::new(Cell::new(false));
    let _ = arrow_dragged.get();
    if row.node.is_dir {
        let icon_name = if row.expanded {
            "pan-down-symbolic"
        } else {
            "pan-end-symbolic"
        };
        let image = gtk::Image::from_icon_name(icon_name);
        image.set_pixel_size(TREE_ICON_PX);
        let arrow = gtk::Button::builder()
            .child(&image)
            .has_frame(false)
            .focus_on_click(false)
            .can_focus(false)
            .css_classes(["files-folder-arrow"])
            .build();
        arrow.set_size_request(TREE_ICON_PX, TREE_ICON_PX);
        arrow.set_valign(gtk::Align::Center);
        arrow.set_halign(gtk::Align::Center);
        let tip = if row.expanded { "Collapse" } else { "Expand" };
        arrow.set_tooltip_text(Some(tip));
        arrow.update_property(&[gtk::accessible::Property::Label(tip)]);
        let arrow_path = rel.clone();
        arrow.connect_clicked(clone!(
            #[strong]
            reload,
            #[strong]
            arrow_path,
            #[strong]
            arrow_dragged,
            move |_| {
                if arrow_dragged.replace(false) {
                    return;
                }
                toggle_tree_dir(&reload, Path::new(&arrow_path));
            }
        ));
        box_.append(&arrow);
        let folder = if row.node.rel == Path::new(".git-mgr") {
            APP_ICON_SYMBOLIC
        } else {
            tree_folder_icon_name(row.expanded)
        };
        box_.append(&tree_sized_icon(gtk::Image::from_icon_name(folder)));
    } else {
        let spacer = tree_sized_icon(gtk::Image::from_icon_name("pan-end-symbolic"));
        spacer.set_opacity(0.0);
        let slot = gtk::Overlay::new();
        slot.set_size_request(TREE_ICON_PX, TREE_ICON_PX);
        slot.set_can_target(false);
        slot.add_css_class("files-expander-slot");
        slot.set_child(Some(&spacer));
        let badge = gtk::Label::builder()
            .width_request(TREE_ICON_PX)
            .height_request(TREE_ICON_PX)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .visible(false)
            .can_target(false)
            .css_classes(["compare-pick-badge", "numeric"])
            .build();
        badge.update_state(&[gtk::accessible::State::Hidden(true)]);
        slot.add_overlay(&badge);
        box_.append(&slot);
        box_.append(&tree_sized_icon(file_mime_icon(&rel)));
    }
    box_.append(&name);
    if !row.node.is_dir {
        let mark = gtk::Image::from_icon_name("computer-symbolic");
        mark.set_pixel_size(TREE_ICON_PX);
        mark.set_valign(gtk::Align::Center);
        mark.add_css_class("files-local-only-icon");
        mark.set_tooltip_text(Some("Local only"));
        mark.set_visible(false);
        mark.update_property(&[gtk::accessible::Property::Label("Local only")]);
        box_.append(&mark);
    }
    box_.append(&tree_row_chrome(
        row.node.is_dir,
        &status_refs,
        &rel,
        reload.editor.worklist_has_pin(Path::new(&rel)),
        &local_only,
    ));
    let widget = gtk::ListBoxRow::builder()
        .child(&box_)
        .activatable(true)
        .selectable(true)
        .tooltip_text(&rel)
        .css_classes(["commit-file"])
        .build();
    widget.set_margin_top(TREE_ROW_GAP);
    let a11y = if row.node.is_dir {
        format!("{display}, folder")
    } else {
        display.clone()
    };
    widget.update_property(&[gtk::accessible::Property::Label(&a11y)]);
    sync_local_only(
        &widget,
        row.node.is_dir,
        &rel,
        reload.changes.tree_source_paths.borrow().as_ref(),
    );
    if let Some(repo) = reload.opened_repo.borrow().clone() {
        let src_rel = row.node.rel.clone();
        let repo_root = repo.clone();
        let source = gtk::DragSource::new();
        source.set_actions(gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY);
        source.connect_prepare(clone!(
            #[strong]
            reload,
            #[strong]
            arrow_dragged,
            #[strong]
            row_dragged,
            #[strong]
            repo_root,
            move |source, x, y| {
                let on_arrow = source
                    .widget()
                    .is_some_and(|widget| drag_point_on_folder_arrow(&widget, x, y));
                if on_arrow {
                    arrow_dragged.set(true);
                    return None;
                }
                arrow_dragged.set(false);
                row_dragged.set(true);
                let picks = reload.changes.tree_picks.borrow().clone();
                let rels = workdir::tree_drag_rels(&src_rel, &picks);
                reload
                    .changes
                    .tree_drag_source
                    .replace(Some(src_rel.clone()));
                reload.changes.tree_drag_cancelled.set(false);
                let files: Vec<gio::File> = rels
                    .iter()
                    .map(|rel| gio::File::for_path(repo_root.join(rel)))
                    .collect();
                let list = gtk::gdk::FileList::from_array(&files);
                Some(gtk::gdk::ContentProvider::for_value(&list.to_value()))
            }
        ));
        source.connect_drag_end(clone!(
            #[strong]
            reload,
            move |_, _, _| {
                finish_tree_drag(&reload);
            }
        ));
        source.connect_drag_cancel(clone!(
            #[strong]
            reload,
            move |_, _, _| {
                cancel_active_tree_drag(&reload);
                false
            }
        ));
        widget.add_controller(source);
    }
    // DragSource first; click after so capture hits press before drag.
    let click = gtk::GestureClick::new();
    let path = rel.clone();
    let is_dir = row.node.is_dir;
    click.connect_pressed(clone!(
        #[strong]
        reload,
        #[strong]
        row_dragged,
        #[strong]
        press_on_arrow,
        move |gesture, _n_press, x, y| {
            // Press starts a drag of the rows already selected. It does not select.
            row_dragged.set(false);
            let on_arrow = gesture
                .widget()
                .is_some_and(|widget| drag_point_on_folder_arrow(&widget, x, y));
            press_on_arrow.set(on_arrow);
            if !on_arrow {
                hide_tree_menu(&reload);
            }
        }
    ));
    click.connect_released(clone!(
        #[strong]
        reload,
        #[strong]
        path,
        #[strong]
        row_dragged,
        #[strong]
        press_on_arrow,
        move |gesture, n_press, x, y| {
            if !workdir::tree_pointer_selects(workdir::TreePointer::Release) {
                return;
            }
            if row_dragged.get() {
                return;
            }
            // Ctrl-click and Shift-click included. The button is the only toggle.
            let released_on_arrow = gesture
                .widget()
                .is_some_and(|widget| drag_point_on_folder_arrow(&widget, x, y));
            if press_on_arrow.get() || released_on_arrow {
                return;
            }
            hide_tree_menu(&reload);
            let mods = gesture.current_event_state();
            let ctrl = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK);
            let shift = mods.contains(gtk::gdk::ModifierType::SHIFT_MASK);
            if is_dir && workdir::tree_click_exclusive(ctrl, shift) {
                if n_press == 1 {
                    select_tree_path(&reload, Path::new(&path), false);
                } else if n_press == 2 {
                    select_tree_path(&reload, Path::new(&path), false);
                    let current = reload.changes.tree_current.borrow().clone();
                    if current.as_deref() == Some(Path::new(&path)) {
                        toggle_tree_dir(&reload, Path::new(&path));
                    }
                }
                return;
            }
            if !is_dir && workdir::tree_click_exclusive(ctrl, shift) {
                let clicked = PathBuf::from(&path);
                let repeat = file_click_repeats(&reload, &clicked);
                if n_press >= 2 || repeat {
                    reload.changes.tree_open_click.borrow_mut().take();
                    let repo = reload.opened_repo.borrow().clone();
                    if let Some(repo) = repo {
                        let open_reload = reload.clone();
                        let open_path = path.clone();
                        crate::host::linux::common::preview::launch::present_native_open(
                            reload.overlay.upcast_ref(),
                            &repo,
                            Path::new(&path),
                            Some(std::rc::Rc::new(move || {
                                on_tree_row_click(
                                    &open_reload,
                                    Path::new(&open_path),
                                    false,
                                    gtk::gdk::ModifierType::empty(),
                                );
                            })),
                        );
                    }
                    return;
                }
                *reload.changes.tree_open_click.borrow_mut() =
                    Some((clicked, std::time::Instant::now()));
            }
            if n_press != 1 {
                return;
            }
            on_tree_row_click(&reload, Path::new(&path), is_dir, mods);
        }
    ));
    widget.add_controller(click);
    reload.changes.files.append(&widget);
}

fn file_click_repeats(reload: &HistoryReload, path: &Path) -> bool {
    let last = reload.changes.tree_open_click.borrow().clone();
    let Some((last, at)) = last else {
        return false;
    };
    if last.as_path() != path {
        return false;
    }
    let limit = gtk::Settings::default()
        .map(|settings| settings.gtk_double_click_time())
        .unwrap_or(400);
    let limit = u64::try_from(limit).unwrap_or(400);
    at.elapsed() <= Duration::from_millis(limit)
}

fn clear_menu_target_ring(reload: &HistoryReload) {
    let mut i = 0;
    while let Some(row) = reload.changes.files.row_at_index(i) {
        row.remove_css_class("menu-target");
        i += 1;
    }
}

/// Right file hidden under the left one. Its Files row dims the selection.
fn tucked_compare_right(reload: &HistoryReload) -> Option<PathBuf> {
    if let Some(park) = reload.compare_collapsed.borrow().as_ref() {
        return Some(park.right.clone());
    }
    let tools_open = pane::tools_pane_show_sidebar(reload.tools_mode.get());
    if pane::tucked_file_row_dims(tools_open, reload.tools_wide_room.get())
        && reload.editor.compare_showing()
    {
        return reload.editor.compare_paths().map(|(_, right)| right);
    }
    None
}

/// Repaint the tucked file's selection dim when Tools opens, closes, or the room crosses wide.
pub(crate) fn sync_tucked_file_dim(reload: &HistoryReload) {
    let next = tucked_compare_right(reload);
    let changed = reload.changes.tucked_dim.borrow().as_ref() != next.as_ref();
    if changed {
        highlight_tree_place(reload);
    }
}

pub(crate) fn highlight_tree_place(reload: &HistoryReload) {
    let current = reload.changes.tree_current.borrow().clone();
    let cursor = reload.changes.tree_cursor.borrow().clone();
    let menu_rel = reload.changes.tree_menu_rel.borrow().clone();
    let parked_right = tucked_compare_right(reload);
    *reload.changes.tucked_dim.borrow_mut() = parked_right.clone();
    let status_paths = loaded_status_paths(reload);
    let status_refs: Vec<&str> = status_paths.iter().map(String::as_str).collect();
    let local_only = {
        let source = reload.changes.tree_source_paths.borrow();
        local_only_status(&status_refs, source.as_ref())
    };
    let set = reload.ignore_set.borrow().clone();
    let mut i = 0;
    while let Some(row) = reload.changes.files.row_at_index(i) {
        row.remove_css_class("selected");
        row.remove_css_class("nav-cursor");
        row.remove_css_class("menu-target");
        if let Some(path) = change_row_path(&row) {
            let picks = reload.changes.tree_picks.borrow();
            let mark = if picks.is_empty() {
                workdir::tree_highlight(current.as_deref(), cursor.as_deref(), Path::new(&path))
            } else {
                workdir::tree_highlight_picks(&picks, cursor.as_deref(), Path::new(&path))
            };
            match mark {
                workdir::TreeHighlight::Selected => row.add_css_class("selected"),
                workdir::TreeHighlight::Cursor => row.add_css_class("nav-cursor"),
                workdir::TreeHighlight::None => {}
            }
            if menu_rel.as_deref() == Some(Path::new(&path)) {
                row.add_css_class("menu-target");
            }
            if parked_right.as_deref() == Some(Path::new(&path)) {
                row.add_css_class("compare-parked");
            } else {
                row.remove_css_class("compare-parked");
            }
            let is_dir = tree_path_is_dir(reload, Path::new(&path));
            let pick = if picks.len() == 2 && !is_dir {
                picks
                    .iter()
                    .position(|item| item.as_path() == Path::new(&path))
            } else {
                None
            };
            if let Some(name) = tree_name_label(&row) {
                let display = name
                    .clone()
                    .downcast::<gtk::Label>()
                    .map(|label| label.text().to_string())
                    .unwrap_or_else(|_| path.clone());
                paint_compare_badge(&row, &name, pick, &display);
            }
            let pinned = reload.editor.worklist_has_pin(Path::new(&path));
            sync_tree_row_chrome(
                &row,
                is_dir,
                &status_refs,
                set.as_deref(),
                &path,
                pinned,
                &local_only,
            );
            sync_local_only(
                &row,
                is_dir,
                &path,
                reload.changes.tree_source_paths.borrow().as_ref(),
            );
        }
        i += 1;
    }
}

fn loaded_status_paths(reload: &HistoryReload) -> Vec<String> {
    let last = reload.changes.last.borrow();
    last.as_ref()
        .map(|status| {
            status
                .entries
                .iter()
                .map(|entry| entry.path.clone())
                .collect()
        })
        .unwrap_or_default()
}

fn tree_path_is_dir(reload: &HistoryReload, rel: &Path) -> bool {
    reload
        .changes
        .tree_rows
        .borrow()
        .iter()
        .any(|row| row.node.is_dir && row.node.rel == rel)
}

fn tree_name_label(row: &gtk::ListBoxRow) -> Option<gtk::Widget> {
    let child = row.child()?;
    let mut node = child.first_child();
    while let Some(widget) = node {
        if widget.has_css_class("commit-file-name") {
            return Some(widget);
        }
        node = widget.next_sibling();
    }
    None
}

fn sync_local_only(
    row: &gtk::ListBoxRow,
    is_dir: bool,
    rel: &str,
    source: Option<&std::collections::BTreeSet<String>>,
) {
    let local = !is_dir && source.is_some_and(|paths| !paths.contains(rel));
    if let Some(name) = tree_name_label(row) {
        if local {
            name.add_css_class("files-local-only");
        } else {
            name.remove_css_class("files-local-only");
        }
        name.set_tooltip_text(Some(&if local {
            format!("{rel}\nLocal only: absent from the last verified source snapshot")
        } else {
            rel.to_owned()
        }));
        if let Ok(name) = name.downcast::<gtk::Label>() {
            let label = if local {
                format!("{}, Local only", name.text())
            } else if is_dir {
                format!("{}, folder", name.text())
            } else {
                name.text().to_string()
            };
            row.update_property(&[gtk::accessible::Property::Label(&label)]);
        }
    }
    if let Some(mark) = tree_css_child(row, "files-local-only-icon") {
        mark.set_visible(local);
    }
}

/// Warning color on the file name only. Selection and drop stay on the row.
fn sync_name_uncommitted(
    name: &impl IsA<gtk::Widget>,
    is_dir: bool,
    status_paths: &[&str],
    rel: &str,
    local_only: &[&str],
) {
    let class = editor::files_uncommitted_class();
    if editor::row_shows_uncommitted_change(is_dir, status_paths, rel, local_only) {
        name.add_css_class(class);
    } else {
        name.remove_css_class(class);
    }
}

/// Dim a name the ignore snapshot says Git ignores.
fn sync_name_ignored(name: &impl IsA<gtk::Widget>, dimmed: bool) {
    let class = editor::files_ignored_class();
    if dimmed {
        name.add_css_class(class);
    } else {
        name.remove_css_class(class);
    }
}

fn sync_tree_row_chrome(
    row: &gtk::ListBoxRow,
    is_dir: bool,
    status_paths: &[&str],
    set: Option<&IgnoreSet>,
    rel: &str,
    pinned: bool,
    local_only: &[&str],
) {
    if let Some(name) = tree_name_label(row) {
        sync_name_uncommitted(&name, is_dir, status_paths, rel, local_only);
        let dimmed = set.is_some_and(|set| set.is_dimmed(rel, is_dir));
        sync_name_ignored(&name, dimmed);
    }
    if let Some(pin) = tree_css_child(row, "files-row-pin") {
        show_row_glyph(&pin, editor::files_row_pin_visible(is_dir, pinned));
    }
    if let Some(dot) = tree_css_child(row, "files-row-change-dot") {
        show_row_glyph(
            &dot,
            editor::row_shows_uncommitted_change(is_dir, status_paths, rel, local_only),
        );
    }
}

fn tree_css_child(row: &gtk::ListBoxRow, class: &str) -> Option<gtk::Widget> {
    row.child().and_then(|child| find_css_class(&child, class))
}

fn find_css_class(widget: &gtk::Widget, class: &str) -> Option<gtk::Widget> {
    if widget.has_css_class(class) {
        return Some(widget.clone());
    }
    let mut next = widget.first_child();
    while let Some(child) = next {
        if let Some(found) = find_css_class(&child, class) {
            return Some(found);
        }
        next = child.next_sibling();
    }
    None
}

/// Expand ancestor folders, show `rel` as selected, and open it.
/// Worklist pick on one half. That pane changes. The other file stays.
/// Files selects both and expands the changed file's folders.
pub(crate) fn replace_compare_side(reload: &HistoryReload, right: bool, chosen: &Path) {
    if tree_path_is_dir(reload, chosen) {
        return;
    }
    let Some((left, existing)) = reload.editor.compare_paths() else {
        reveal_tree_path(reload, chosen);
        return;
    };
    let Some((new_left, new_right)) = editor::duo_pick_paths(&left, &existing, right, chosen)
    else {
        return;
    };
    let kept = reload.editor.compare_side_mode(!right);
    let opened_markdown = crate::markdown::paths::is_markdown_path(chosen);
    if !reload.editor.nav_walk_active() {
        reload.editor.push_compare_file_nav(right, chosen);
    }
    reload
        .editor
        .arm_duo_side_replace(&new_left, &new_right, right, kept, opened_markdown);
    if reload.changes.tab.get() != workdir::RepoTab::Repository {
        show_repo_tab(reload, workdir::RepoTab::Repository, false);
    }
    let query = reload.changes.tree_filter.text().to_string();
    if workdir::tree_reveal_clears_filter(&query, &new_left)
        || workdir::tree_reveal_clears_filter(&query, &new_right)
    {
        reload.changes.tree_filter.set_text("");
    }
    {
        let mut expanded = reload.changes.expanded.borrow_mut();
        for dir in workdir::tree_ancestor_dirs(&new_left) {
            expanded.insert(dir);
        }
        for dir in workdir::tree_ancestor_dirs(&new_right) {
            expanded.insert(dir);
        }
    }
    apply_tree_rows(reload);
    apply_tree_picks(reload, vec![new_left, new_right], chosen.to_path_buf());
    scroll_tree_path_into_view(reload, chosen);
}

/// A Markdown folder link. Ancestors and this folder open in Files. The file does not.
pub(crate) fn expand_md_folder(reload: &HistoryReload, rel: &Path) {
    if reload.changes.tab.get() != workdir::RepoTab::Repository {
        show_repo_tab(reload, workdir::RepoTab::Repository, false);
    }
    {
        let mut expanded = reload.changes.expanded.borrow_mut();
        for dir in workdir::tree_ancestor_dirs(rel) {
            expanded.insert(dir);
        }
        expanded.insert(rel.to_path_buf());
    }
    let query = reload.changes.tree_filter.text().to_string();
    if workdir::tree_reveal_clears_filter(&query, rel) {
        reload.changes.tree_filter.set_text("");
    }
    apply_tree_rows(reload);
    select_tree_path_apply(reload, rel, false);
    scroll_tree_path_into_view(reload, rel);
}

pub(crate) fn reveal_tree_path(reload: &HistoryReload, rel: &Path) {
    let already =
        reload.changes.tree_current.borrow().as_deref() == Some(rel) && reload.editor.shows(rel);
    {
        let mut expanded = reload.changes.expanded.borrow_mut();
        for dir in workdir::tree_ancestor_dirs(rel) {
            expanded.insert(dir);
        }
    }
    let query = reload.changes.tree_filter.text().to_string();
    if workdir::tree_reveal_clears_filter(&query, rel) {
        reload.changes.tree_filter.set_text("");
    }
    apply_tree_rows(reload);
    if already {
        highlight_tree_place(reload);
    } else {
        select_tree_path_apply(reload, rel, false);
    }
    scroll_tree_path_into_view(reload, rel);
}

fn scroll_tree_path_into_view(reload: &HistoryReload, rel: &Path) {
    let mut i = 0;
    while let Some(row) = reload.changes.files.row_at_index(i) {
        if change_row_path(&row).is_some_and(|path| Path::new(&path) == rel) {
            reload.changes.tree_scroll.reveal.set(Some(i));
            row.grab_focus();
            bind_files_tree_scroll(reload);
            if let Some(scroll) = files_tree_scrolled(&reload.changes.files) {
                apply_files_tree_scroll(
                    &reload.changes.tree_scroll,
                    &reload.changes.files,
                    &scroll.vadjustment(),
                );
            }
            schedule_files_tree_scroll_settle(reload);
            return;
        }
        i += 1;
    }
}

fn files_tree_scrolled(list: &gtk::ListBox) -> Option<gtk::ScrolledWindow> {
    list.ancestor(gtk::ScrolledWindow::static_type())
        .and_then(|widget| widget.downcast().ok())
}

fn files_tree_scroll_value(list: &gtk::ListBox) -> f64 {
    files_tree_scrolled(list)
        .map(|scroll| scroll.vadjustment().value())
        .unwrap_or(0.0)
}

fn files_tree_viewport(scroll: &gtk::ScrolledWindow) -> Option<gtk::Viewport> {
    let mut child = scroll.first_child();
    while let Some(widget) = child {
        if let Ok(viewport) = widget.clone().downcast::<gtk::Viewport>() {
            return Some(viewport);
        }
        child = widget.first_child();
    }
    None
}

fn sync_files_empty(reload: &HistoryReload, row_count: usize) {
    let filtering = workdir::tree_filter_active(&reload.changes.tree_filter.text());
    let show =
        workdir::files_empty_visible(row_count, filtering, reload.opened_repo.borrow().is_some());
    reload.changes.files_empty.set_visible(show);
}

fn listbox_widget_count(list: &gtk::ListBox) -> usize {
    let mut n = 0i32;
    while list.row_at_index(n).is_some() {
        n += 1;
    }
    usize::try_from(n).unwrap_or(0)
}

fn row_is_files_tail(row: &gtk::ListBoxRow) -> bool {
    row.has_css_class(FILES_LIST_TAIL)
}

fn listbox_file_count(list: &gtk::ListBox) -> usize {
    let mut n = 0usize;
    let mut index = 0i32;
    while let Some(row) = list.row_at_index(index) {
        if !row_is_files_tail(&row) {
            n += 1;
        }
        index += 1;
    }
    n
}

fn remove_files_tail(list: &gtk::ListBox) {
    let mut index = 0i32;
    while let Some(row) = list.row_at_index(index) {
        if row_is_files_tail(&row) {
            list.remove(&row);
        } else {
            index += 1;
        }
    }
}

/// One file of empty space after the last row. Gone when the list is empty.
fn ensure_files_tail(list: &gtk::ListBox) {
    remove_files_tail(list);
    if listbox_file_count(list) == 0 {
        return;
    }
    let height = TREE_ICON_PX + TREE_ROW_Y_PAD * 2;
    let row = gtk::ListBoxRow::new();
    row.add_css_class(FILES_LIST_TAIL);
    row.set_selectable(false);
    row.set_activatable(false);
    row.set_can_focus(false);
    row.set_can_target(false);
    row.set_size_request(-1, height);
    list.append(&row);
}

/// Keep rows whose identity did not change so the viewport is not rebuilt from the top.
fn resync_tree_list(reload: &HistoryReload, rows: &[workdir::VisibleRow]) {
    let set = reload.ignore_set.borrow().clone();
    let list = &reload.changes.files;
    remove_files_tail(list);
    let old = reload.changes.tree_rows.borrow().clone();
    if listbox_widget_count(list) != old.len() {
        clear_listbox(list);
        for row in rows {
            append_tree_row(reload, row, set.as_deref());
        }
        ensure_files_tail(list);
        return;
    }
    let mut prefix = 0;
    while prefix < old.len() && prefix < rows.len() && old[prefix] == rows[prefix] {
        prefix += 1;
    }
    let mut index = old.len();
    while index > prefix {
        index -= 1;
        let Some(at) = i32::try_from(index).ok() else {
            break;
        };
        if let Some(row) = list.row_at_index(at) {
            list.remove(&row);
        }
    }
    for row in &rows[prefix..] {
        append_tree_row(reload, row, set.as_deref());
    }
    ensure_files_tail(list);
}

fn bind_files_tree_scroll(reload: &HistoryReload) {
    let hold = reload.changes.tree_scroll.clone();
    if hold.bound.replace(true) {
        return;
    }
    let Some(scroll) = files_tree_scrolled(&reload.changes.files) else {
        hold.bound.set(false);
        return;
    };
    let list = reload.changes.files.clone();
    let hold_changed = hold.clone();
    let list_changed = list.clone();
    scroll.vadjustment().connect_changed(move |adj| {
        apply_files_tree_scroll(&hold_changed, &list_changed, adj);
    });
    let hold_value = hold;
    scroll.vadjustment().connect_value_changed(move |adj| {
        apply_files_tree_scroll(&hold_value, &list, adj);
    });
}

fn apply_files_tree_scroll(hold: &TreeScrollHold, list: &gtk::ListBox, adj: &gtk::Adjustment) {
    if hold.applying.get() {
        return;
    }
    let reveal = hold.reveal.get();
    if !hold.armed.get() && reveal.is_none() {
        return;
    }
    let y = if let Some(index) = reveal {
        let Some(row) = list.row_at_index(index) else {
            return;
        };
        let Some(bounds) = row.compute_bounds(list) else {
            return;
        };
        let height = f64::from(bounds.height());
        if height <= 0.0 {
            return;
        }
        workdir::tree_scroll_row_into_view(
            adj.value(),
            adj.page_size(),
            adj.upper(),
            f64::from(bounds.y()),
            height,
        )
    } else {
        workdir::tree_scroll_after_rebuild(hold.saved.get(), adj.upper(), adj.page_size())
    };
    if (adj.value() - y).abs() <= 0.5 {
        return;
    }
    hold.applying.set(true);
    adj.set_value(y);
    hold.applying.set(false);
}

fn schedule_files_tree_scroll_settle(reload: &HistoryReload) {
    let hold = reload.changes.tree_scroll.clone();
    if hold.settle_queued.replace(true) {
        return;
    }
    let list = reload.changes.files.clone();
    let scroll = files_tree_scrolled(&list);
    glib::idle_add_local_once(move || {
        hold.settle_queued.set(false);
        if let Some(scroll) = scroll.as_ref() {
            apply_files_tree_scroll(&hold, &list, &scroll.vadjustment());
        }
        hold.armed.set(false);
        hold.reveal.set(None);
    });
}

pub(crate) fn open_md_link(reload: &HistoryReload, rel: &Path, fragment: Option<&str>) {
    if reload.editor.current_rel().as_deref() == Some(rel) {
        reload.editor.set_pending_fragment(fragment);
        select_tree_path(reload, rel, true);
        return;
    }
    let from = reload.editor.current_rel().map(|path| {
        let (editor_scroll, viewer_scroll) = reload.editor.capture_scroll_place();
        editor::FileNavEntry {
            rel: path,
            editor_scroll,
            viewer_scroll,
        }
    });
    let fragment = fragment.filter(|slug| !slug.is_empty()).map(str::to_string);
    if from.is_some() && editor_needs_leave(reload) {
        request_leave_editor(
            reload,
            PendingLeave::MdLink {
                rel: rel.to_path_buf(),
                fragment,
                from,
            },
        );
        return;
    }
    apply_md_link(reload, rel, fragment.as_deref(), from);
}

/// Ctrl+click. One file opens the second half. Two files use the other half.
/// A dirty half is saved through the same leave path as any other file switch.
pub(crate) fn open_md_link_other(
    reload: &HistoryReload,
    clicked_right: bool,
    rel: &Path,
    fragment: Option<&str>,
) {
    let fragment = fragment.filter(|slug| !slug.is_empty()).map(str::to_string);
    if duo_other_needs_leave(reload, clicked_right, rel) {
        request_leave_editor(
            reload,
            PendingLeave::DuoLink {
                clicked_right,
                rel: rel.to_path_buf(),
                fragment,
            },
        );
        return;
    }
    apply_duo_link(reload, clicked_right, rel, fragment.as_deref());
}

/// The other half is dirty when it is the open editor file and the buffer differs.
/// One open file is saved before the pair reloads it from disk.
fn duo_other_needs_leave(reload: &HistoryReload, clicked_right: bool, rel: &Path) -> bool {
    if !editor_needs_leave(reload) {
        return false;
    }
    let Some((left, right)) = reload.editor.compare_paths() else {
        return true;
    };
    let other = if clicked_right { left } else { right };
    other.as_path() != rel && reload.editor.current_rel().as_deref() == Some(other.as_path())
}

fn apply_duo_link(reload: &HistoryReload, clicked_right: bool, rel: &Path, fragment: Option<&str>) {
    if let Some((left, right)) = reload.editor.compare_paths() {
        let clicked = if clicked_right {
            right.as_path()
        } else {
            left.as_path()
        };
        if crate::markdown::links::duo_scrolls_this_half(clicked, rel) {
            reload
                .editor
                .scroll_compare_fragment(clicked_right, fragment);
            return;
        }
        let other_right = !clicked_right;
        let other = if other_right { right } else { left };
        if other.as_path() == rel {
            reload.editor.scroll_compare_fragment(other_right, fragment);
            return;
        }
        reload.editor.note_compare_fragment(other_right, fragment);
        replace_compare_side(reload, other_right, rel);
        return;
    }
    let Some(current) = reload.editor.current_rel() else {
        open_md_link(reload, rel, fragment);
        return;
    };
    reload.editor.note_compare_fragment(true, fragment);
    open_second_half(reload, &current, rel);
}

/// The open file stays on the left. `right` is the Ctrl+click target.
fn open_second_half(reload: &HistoryReload, left: &Path, right: &Path) {
    if tree_path_is_dir(reload, right) {
        return;
    }
    if reload.changes.tab.get() != workdir::RepoTab::Repository {
        show_repo_tab(reload, workdir::RepoTab::Repository, false);
    }
    let query = reload.changes.tree_filter.text().to_string();
    if workdir::tree_reveal_clears_filter(&query, left)
        || workdir::tree_reveal_clears_filter(&query, right)
    {
        reload.changes.tree_filter.set_text("");
    }
    {
        let mut expanded = reload.changes.expanded.borrow_mut();
        for dir in workdir::tree_ancestor_dirs(left) {
            expanded.insert(dir);
        }
        for dir in workdir::tree_ancestor_dirs(right) {
            expanded.insert(dir);
        }
    }
    apply_tree_rows(reload);
    apply_tree_picks(
        reload,
        vec![left.to_path_buf(), right.to_path_buf()],
        right.to_path_buf(),
    );
    scroll_tree_path_into_view(reload, right);
}

fn apply_md_link(
    reload: &HistoryReload,
    rel: &Path,
    fragment: Option<&str>,
    from: Option<editor::FileNavEntry>,
) {
    if let Some(entry) = from {
        reload.editor.push_file_nav(entry, rel);
    }
    reload.editor.set_pending_fragment(fragment);
    select_tree_path_apply(reload, rel, true);
}

pub(crate) fn request_file_nav_back(reload: &HistoryReload) {
    if reload.changes.tab.get() != workdir::RepoTab::Repository {
        return;
    }
    if reload.editor.compare_showing() {
        let right = reload.editor.compare_focus_is_right();
        if reload.editor.peek_compare_file_nav(right, false).is_some() {
            hop_compare_side(reload, right, false);
        }
        return;
    }
    if reload.editor.peek_file_nav().is_none() {
        return;
    }
    request_leave_editor(reload, PendingLeave::FileNavBack);
}

pub(crate) fn request_file_nav_forward(reload: &HistoryReload) {
    if reload.changes.tab.get() != workdir::RepoTab::Repository {
        return;
    }
    if reload.editor.compare_showing() {
        let right = reload.editor.compare_focus_is_right();
        if reload.editor.peek_compare_file_nav(right, true).is_some() {
            hop_compare_side(reload, right, true);
        }
        return;
    }
    if reload.editor.peek_file_nav_forward().is_none() {
        return;
    }
    request_leave_editor(reload, PendingLeave::FileNavForward);
}

fn apply_file_nav_back(reload: &HistoryReload) {
    apply_file_nav_hop(reload, FileNavHop::Back);
}

fn apply_file_nav_forward(reload: &HistoryReload) {
    apply_file_nav_hop(reload, FileNavHop::Forward);
}

enum FileNavHop {
    Back,
    Forward,
}

fn apply_file_nav_hop(reload: &HistoryReload, hop: FileNavHop) {
    let entry = match hop {
        FileNavHop::Back => reload.editor.peek_file_nav(),
        FileNavHop::Forward => reload.editor.peek_file_nav_forward(),
    };
    let Some(entry) = entry else {
        return;
    };
    let left = reload.editor.current_rel().map(|path| {
        let (editor_scroll, viewer_scroll) = reload.editor.capture_scroll_place();
        editor::FileNavEntry {
            rel: path,
            editor_scroll,
            viewer_scroll,
        }
    });
    reload
        .editor
        .queue_scroll_place(entry.editor_scroll, entry.viewer_scroll);
    reload.editor.set_nav_walk(true);
    select_tree_path_apply(reload, &entry.rel, true);
    reload.editor.set_nav_walk(false);
    if !reload.editor.shows(&entry.rel) {
        reload.editor.clear_pending_scroll();
        return;
    }
    match hop {
        FileNavHop::Back => {
            let _ = reload.editor.pop_file_nav();
            if let Some(left) = left {
                reload.editor.note_file_nav_forward(left);
            }
        }
        FileNavHop::Forward => {
            let _ = reload.editor.pop_file_nav_forward();
            if let Some(left) = left {
                reload.editor.note_file_nav_back(left);
            }
        }
    }
}

pub(crate) fn select_tree_path(reload: &HistoryReload, rel: &Path, activate: bool) {
    let same = reload.changes.tree_current.borrow().as_deref() == Some(rel);
    if !same && editor_needs_leave(reload) {
        request_leave_editor(
            reload,
            PendingLeave::SelectTree {
                rel: rel.to_path_buf(),
                activate,
            },
        );
        return;
    }
    select_tree_path_apply(reload, rel, activate);
}

pub(crate) fn on_tree_row_click(
    reload: &HistoryReload,
    rel: &Path,
    is_dir: bool,
    mods: gtk::gdk::ModifierType,
) {
    let ctrl = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK);
    let shift = mods.contains(gtk::gdk::ModifierType::SHIFT_MASK);
    let activate = matches!(workdir::tree_click(is_dir), workdir::TreeClick::ToggleDir)
        && workdir::tree_click_exclusive(ctrl, shift);
    if workdir::tree_click_exclusive(ctrl, shift) {
        select_tree_path(reload, rel, activate);
        return;
    }
    let ordered = tree_nav_items(reload);
    let key = rel.to_path_buf();
    let next = if shift {
        let picks = reload.changes.tree_picks.borrow().clone();
        let anchor = picks
            .first()
            .cloned()
            .or_else(|| reload.changes.tree_current.borrow().clone())
            .unwrap_or_else(|| key.clone());
        workdir::tree_range_picks(&ordered, &anchor, rel)
    } else {
        workdir::tree_toggle_picks(reload.changes.tree_picks.borrow().clone(), key.clone())
    };
    let leaving = tree_picks_leave_editor(reload, &next);
    if leaving {
        request_leave_editor(
            reload,
            PendingLeave::TreePicks {
                picks: next,
                cursor: key,
            },
        );
        return;
    }
    apply_tree_picks(reload, next, key);
}

fn tree_picks_leave_editor(reload: &HistoryReload, picks: &[PathBuf]) -> bool {
    if !editor_needs_leave(reload) {
        return false;
    }
    match picks {
        [only] => reload.editor.current_rel().as_deref() != Some(only.as_path()),
        [] => true,
        _ => true,
    }
}

fn apply_tree_picks(reload: &HistoryReload, picks: Vec<PathBuf>, cursor: PathBuf) {
    reload.changes.tree_picks.replace(picks.clone());
    reload.changes.tree_cursor.replace(Some(cursor));
    reload.changes.tree_current.replace(picks.first().cloned());
    highlight_tree_place(reload);
    show_tree_picks_preview(reload);
}

/// Files empty page when no path is open.
#[must_use]
pub(crate) fn tree_empty_copy() -> (&'static str, &'static str) {
    ("Select a file", "Choose a path in the repository tree.")
}

#[must_use]
pub(crate) fn tree_picks_empty_title(n: usize) -> String {
    change_picks_empty_title(n)
}

#[must_use]
pub(crate) fn tree_picks_empty_body(n: usize) -> &'static str {
    if n >= 2 {
        "Select one file to open."
    } else {
        tree_empty_copy().1
    }
}

pub(crate) fn show_tree_picks_preview(reload: &HistoryReload) {
    let picks = reload.changes.tree_picks.borrow().clone();
    match picks.as_slice() {
        [] => {
            cancel_folder_tally(reload);
            close_file_versions(reload);
            reload.content_host.set_visible_child_name("editor");
            reload
                .editor
                .show_none(&tree_picks_empty_title(0), tree_picks_empty_body(0));
        }
        [only] => select_tree_path_apply(reload, only, false),
        [left, right]
            if !tree_current_is_dir(reload, left) && !tree_current_is_dir(reload, right) =>
        {
            cancel_folder_tally(reload);
            // Narrow Tools tucks file 2. It does not replace the duo with file 1.
            reload.compare_collapsed.borrow_mut().take();
            show_tree_compare_files(reload, left, right);
        }
        picks => {
            close_file_versions(reload);
            reload.content_host.set_visible_child_name("editor");
            present_selection_summary(reload, picks);
        }
    }
}

#[cfg(test)]
fn remember_parked_compare(
    reload: &HistoryReload,
    left: &Path,
    right: &Path,
    left_mode: editor::MdViewMode,
    right_mode: editor::MdViewMode,
    repo: &Path,
) {
    reload.compare_collapsed.replace(Some(CompareCollapse {
        left: left.to_path_buf(),
        right: right.to_path_buf(),
        left_mode,
        right_mode,
        repo: repo.to_path_buf(),
    }));
}

/// Remember the pair, then show only the left file. Selection stays as it is.
#[cfg(test)]
fn park_compare_pair(reload: &HistoryReload, left: &Path, right: &Path) {
    let (left_mode, right_mode) = reload.editor.modes_for_compare_open(left, right);
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    remember_parked_compare(reload, left, right, left_mode, right_mode, &repo);
    if let Err(err) = open_worktree_file(reload, left, false) {
        reload.content_host.set_visible_child_name("editor");
        reload
            .editor
            .show_none(&tree_picks_empty_title(2), tree_picks_empty_body(2));
        reload.post_toast(adw::Toast::new(&format!("Could not open file: {err}")));
    }
    reload.editor.ensure_markdown_tools_preview();
    reload.editor.apply_parked_markdown_mode(left_mode);
    highlight_tree_place(reload);
}

/// Collapse the compare that is already on screen. Does not rewrite the tree.
#[cfg(test)]
pub(crate) fn park_open_compare(reload: &HistoryReload) {
    if reload.compare_collapsed.borrow().is_some() {
        return;
    }
    let Some((left, right)) = reload.editor.compare_paths() else {
        return;
    };
    park_compare_pair(reload, &left, &right);
}

/// Bring a parked pair back when the guards still hold. Otherwise drop it.
/// Off the Files tab the memory stays until Files is showing again.
/// A dirty left file is saved first. A refused save keeps the left file and toasts.
pub(crate) fn restore_parked_compare(reload: &HistoryReload) {
    if reload.changes.tab.get() != workdir::RepoTab::Repository {
        return;
    }
    let Some(park) = reload.compare_collapsed.borrow().clone() else {
        return;
    };
    let picks = reload.changes.tree_picks.borrow().clone();
    let repo = reload.opened_repo.borrow().clone();
    let same_files = picks.len() == 2 && picks[0] == park.left && picks[1] == park.right;
    let same_repo = repo.as_deref() == Some(park.repo.as_path());
    let folder =
        tree_current_is_dir(reload, &park.left) || tree_current_is_dir(reload, &park.right);
    reload.compare_collapsed.borrow_mut().take();
    if !same_files || !same_repo || folder {
        highlight_tree_place(reload);
        return;
    }
    if editor_needs_leave(reload) && !save_editor_file(reload) {
        highlight_tree_place(reload);
        return;
    }
    open_tree_compare(reload, &park.left, &park.right, false);
    reload
        .editor
        .reapply_compare_modes(park.left_mode, park.right_mode);
    highlight_tree_place(reload);
}

fn compare_side_summary(repo: &Path, file: &workdir::WorktreeFile) -> String {
    if let Some(text) = file.text.as_deref() {
        return text.to_owned();
    }
    let display = workdir::file_display_path(repo, &file.rel)
        .unwrap_or_else(|_| file.rel.to_string_lossy().into_owned());
    if file.binary {
        binary_message(&display)
    } else {
        format!("{display} is not shown as text.")
    }
}

/// The documents exchanged columns. Repaint 1 and 2. Do not read the files again.
pub(crate) fn note_duo_swap(reload: &HistoryReload, left: &Path, right: &Path) {
    reload
        .changes
        .tree_picks
        .replace(vec![left.to_path_buf(), right.to_path_buf()]);
    let cursor = if reload.editor.compare_focus_is_right() {
        right
    } else {
        left
    };
    reload
        .changes
        .tree_current
        .replace(Some(cursor.to_path_buf()));
    reload
        .changes
        .tree_cursor
        .replace(Some(cursor.to_path_buf()));
    highlight_tree_place(reload);
}

pub(crate) fn show_tree_compare_files(reload: &HistoryReload, left: &Path, right: &Path) {
    open_tree_compare(reload, left, right, true);
}

/// Reuse text already on that half. A changed path still comes from disk.
fn compare_side_head(
    reload: &HistoryReload,
    repo: &Path,
    rel: &Path,
    right: bool,
) -> Result<workdir::WorktreeFileHead, workdir::WorkdirError> {
    if !right {
        if let Some(text) = reload.editor.open_text_if_current(rel) {
            return Ok(workdir::WorktreeFileHead {
                file: workdir::WorktreeFile {
                    rel: rel.to_path_buf(),
                    text: Some(text),
                    binary: false,
                    editable: true,
                },
                truncated: false,
                size: 0,
            });
        }
    }
    if let Some(text) = reload.editor.compare_text_if_current(rel, right) {
        return Ok(workdir::WorktreeFileHead {
            file: workdir::WorktreeFile {
                rel: rel.to_path_buf(),
                text: Some(text),
                binary: false,
                editable: true,
            },
            truncated: false,
            size: 0,
        });
    }
    workdir::load_file_head(repo, rel)
}

/// Mouse Back or Forward on one half. The other file stays.
pub(crate) fn hop_compare_side(reload: &HistoryReload, right: bool, forward: bool) {
    let Some(entry) = reload.editor.peek_compare_file_nav(right, forward) else {
        return;
    };
    let Some((left, existing)) = reload.editor.compare_paths() else {
        return;
    };
    let current = if right { existing } else { left };
    let (editor_scroll, viewer_scroll) = reload.editor.capture_compare_scroll(right);
    let leaving = editor::FileNavEntry {
        rel: current,
        editor_scroll,
        viewer_scroll,
    };
    reload.editor.set_nav_walk(true);
    replace_compare_side(reload, right, &entry.rel);
    reload.editor.set_nav_walk(false);
    if !reload
        .editor
        .compare_paths()
        .is_some_and(|(left, existing)| {
            let now = if right { existing } else { left };
            now == entry.rel
        })
    {
        return;
    }
    let _ = reload.editor.pop_compare_file_nav(right, forward);
    reload
        .editor
        .note_compare_file_nav(right, !forward, leaving);
    reload
        .editor
        .place_compare_scroll(right, entry.editor_scroll, entry.viewer_scroll);
}

fn open_tree_compare(reload: &HistoryReload, left: &Path, right: &Path, unmaximize: bool) {
    close_file_versions(reload);
    if unmaximize {
        restore_tools_half_for_file_preview(reload);
    }
    reload.content_host.set_visible_child_name("editor");
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        reload.editor.clear_duo_side_replace();
        return;
    };
    if !reload.editor.acquire_buffer_lease(Some(&repo)) {
        reload.editor.clear_duo_side_replace();
        return;
    }
    let (Ok(left_head), Ok(right_head)) = (
        compare_side_head(reload, &repo, left, false),
        compare_side_head(reload, &repo, right, true),
    ) else {
        reload.editor.clear_duo_side_replace();
        reload
            .editor
            .show_none(&tree_picks_empty_title(2), tree_picks_empty_body(2));
        return;
    };
    let left_display = workdir::file_display_path(&repo, left)
        .unwrap_or_else(|_| left.to_string_lossy().into_owned());
    let right_display = workdir::file_display_path(&repo, right)
        .unwrap_or_else(|_| right.to_string_lossy().into_owned());
    let left_tip = files_header_tooltip(&repo, left);
    let right_tip = files_header_tooltip(&repo, right);
    let left_text = compare_side_summary(&repo, &left_head.file);
    let right_text = compare_side_summary(&repo, &right_head.file);
    let left_size = left_head.truncated.then_some(left_head.size);
    let right_size = right_head.truncated.then_some(right_head.size);
    reload.editor.note_compare_sizes(left_size, right_size);
    reload.editor.show_compare_files(
        left,
        &left_display,
        left_tip.as_deref(),
        &left_text,
        right,
        &right_display,
        right_tip.as_deref(),
        &right_text,
        Some(&repo),
    );
    if editor::compare_kept_side_streams(
        left_head.truncated,
        reload.editor.skip_compare_left_stream(),
    ) {
        if let Some(text) = left_head.file.text.as_deref() {
            let ticket = reload.editor.begin_compare_stream(
                editor::LoadSink::CompareLeft,
                left,
                &repo,
                left_head.size,
                text.len() as u64,
            );
            start_stream_load(reload, &repo, left, editor::LoadSink::CompareLeft, ticket);
        }
    }
    if editor::compare_kept_side_streams(
        right_head.truncated,
        reload.editor.skip_compare_right_stream(),
    ) {
        if let Some(text) = right_head.file.text.as_deref() {
            let ticket = reload.editor.begin_compare_stream(
                editor::LoadSink::CompareRight,
                right,
                &repo,
                right_head.size,
                text.len() as u64,
            );
            start_stream_load(reload, &repo, right, editor::LoadSink::CompareRight, ticket);
        }
    }
}

/// Worklist **Open in split view**: the open file stays on the left and `chosen` becomes the right file.
pub(crate) fn open_worklist_in_split(reload: &HistoryReload, chosen: &Path) {
    if tree_path_is_dir(reload, chosen) {
        return;
    }
    let compared = reload.editor.compare_paths();
    let parked = reload.compare_collapsed.borrow().clone();
    let left = compared
        .map(|(left, _)| left)
        .or_else(|| parked.map(|park| park.left))
        .or_else(|| reload.editor.current_rel());
    let Some(left) = left else {
        return;
    };
    if left.as_path() == chosen {
        return;
    }
    if reload.changes.tab.get() != workdir::RepoTab::Repository {
        show_repo_tab(reload, workdir::RepoTab::Repository, false);
    }
    let query = reload.changes.tree_filter.text().to_string();
    if workdir::tree_reveal_clears_filter(&query, &left)
        || workdir::tree_reveal_clears_filter(&query, chosen)
    {
        reload.changes.tree_filter.set_text("");
    }
    {
        let mut expanded = reload.changes.expanded.borrow_mut();
        for dir in workdir::tree_ancestor_dirs(&left) {
            expanded.insert(dir);
        }
        for dir in workdir::tree_ancestor_dirs(chosen) {
            expanded.insert(dir);
        }
    }
    apply_tree_rows(reload);
    apply_tree_picks(
        reload,
        vec![left, chosen.to_path_buf()],
        chosen.to_path_buf(),
    );
    scroll_tree_path_into_view(reload, chosen);
}

fn compare_pick_mark(index: usize) -> Option<(&'static str, &'static str, &'static str)> {
    match index {
        0 => Some(("1", "Left file in compare", "Compare file 1, left")),
        1 => Some(("2", "Right file in compare", "Compare file 2, right")),
        _ => None,
    }
}

fn row_compare_badge(row: &gtk::ListBoxRow) -> Option<gtk::Label> {
    fn walk(widget: &gtk::Widget) -> Option<gtk::Label> {
        if widget.has_css_class("compare-pick-badge") {
            return widget.clone().downcast().ok();
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            if let Some(found) = walk(&next) {
                return Some(found);
            }
            child = next.next_sibling();
        }
        None
    }
    row.child().and_then(|child| walk(child.upcast_ref()))
}

fn paint_compare_badge(
    row: &gtk::ListBoxRow,
    name: &gtk::Widget,
    pick: Option<usize>,
    display: &str,
) {
    let Some(badge) = row_compare_badge(row) else {
        return;
    };
    if let Some(index) = pick {
        if let Some((digit, tip, phrase)) = compare_pick_mark(index) {
            badge.set_text(digit);
            badge.set_tooltip_text(Some(tip));
            badge.set_visible(true);
            name.update_property(&[gtk::accessible::Property::Description(phrase)]);
            row.update_property(&[
                gtk::accessible::Property::Description(phrase),
                gtk::accessible::Property::Label(phrase),
            ]);
            return;
        }
    }
    badge.set_visible(false);
    badge.set_text("");
    badge.set_tooltip_text(None);
    name.update_property(&[gtk::accessible::Property::Description("")]);
    row.update_property(&[
        gtk::accessible::Property::Description(""),
        gtk::accessible::Property::Label(display),
    ]);
}

pub(crate) fn select_tree_path_apply(reload: &HistoryReload, rel: &Path, activate: bool) {
    if reload.editor.editing_frozen() {
        return;
    }
    let is_dir = reload
        .changes
        .tree_rows
        .borrow()
        .iter()
        .find(|row| row.node.rel == rel)
        .is_some_and(|row| row.node.is_dir);
    if !is_dir {
        reload.editor.drop_forward_on_leave(rel);
    }
    reload.changes.tree_cursor.replace(Some(rel.to_path_buf()));
    reload.changes.tree_picks.replace(vec![rel.to_path_buf()]);
    let same_file = reload.editor.current_rel().as_deref() == Some(rel);
    if is_dir {
        reload.changes.tree_current.replace(Some(rel.to_path_buf()));
        highlight_tree_place(reload);
        if activate {
            toggle_tree_dir(reload, rel);
        }
        close_file_versions(reload);
        reload.content_host.set_visible_child_name("editor");
        present_folder_tally(reload, rel);
        return;
    }
    cancel_folder_tally(reload);
    reload.changes.tree_current.replace(Some(rel.to_path_buf()));
    highlight_tree_place(reload);
    if !editor::versions_stays_open(same_file, true) {
        close_file_versions(reload);
    } else if reload.editor.versions.is_active() {
        return;
    }
    if reload.opened_repo.borrow().is_none() {
        return;
    }
    if let Err(err) = open_worktree_file(reload, rel, true) {
        deselect_tree_editor(reload);
        reload.post_toast(adw::Toast::new(&format!("Could not open file: {err}")));
    }
}

pub(crate) fn apply_folder_tally(
    reload: &HistoryReload,
    gen: u64,
    repo: &Path,
    rel: &Path,
    tally: workdir::FolderTally,
) {
    if reload.changes.folder_tally_gen.get() != gen {
        return;
    }
    let open = reload.opened_repo.borrow().clone();
    if open.as_deref() != Some(repo) {
        return;
    }
    let picks = reload.changes.tree_picks.borrow().clone();
    if picks.as_slice() != [rel.to_path_buf()] {
        return;
    }
    let tracked = reload.changes.folder_tally_rel.borrow().clone();
    if tracked.as_deref() != Some(rel) || !tree_current_is_dir(reload, rel) {
        return;
    }
    let name = rel
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Folder");
    reload
        .editor
        .show_folder_counts(name, &workdir::folder_tally_line(&tally));
}

pub(crate) fn apply_file_size_tally(
    reload: &HistoryReload,
    gen: u64,
    repo: &Path,
    rels: &[PathBuf],
    tally: workdir::FolderTally,
) {
    if reload.changes.folder_tally_gen.get() != gen {
        return;
    }
    let open = reload.opened_repo.borrow().clone();
    if open.as_deref() != Some(repo) {
        return;
    }
    let picks = reload.changes.tree_picks.borrow().clone();
    if picks.as_slice() != rels {
        return;
    }
    let tracked = reload.changes.file_size_rels.borrow().clone();
    if tracked.as_slice() != rels {
        return;
    }
    let title = tree_picks_empty_title(rels.len());
    let body = workdir::folder_tally_line(&tally);
    let folder = rels.iter().any(|rel| tree_current_is_dir(reload, rel));
    if folder {
        reload.editor.show_mixed_picks_counts(&title, &body);
    } else {
        reload.editor.show_files_size_total(&title, &body);
    }
}

fn cancel_folder_tally(reload: &HistoryReload) {
    let has_child = reload.changes.folder_tally_child.borrow().is_some();
    let has_rel = reload.changes.folder_tally_rel.borrow().is_some();
    let has_files = !reload.changes.file_size_rels.borrow().is_empty();
    if !has_child && !has_rel && !has_files {
        return;
    }
    let child = reload.changes.folder_tally_child.borrow_mut().take();
    if let Some(child) = child {
        child.force_exit();
    }
    reload.changes.folder_tally_rel.borrow_mut().take();
    reload.changes.folder_tally_repo.borrow_mut().take();
    reload.changes.file_size_rels.borrow_mut().clear();
    let gen = reload.changes.folder_tally_gen.get().wrapping_add(1);
    reload.changes.folder_tally_gen.set(gen);
}

fn present_folder_tally(reload: &HistoryReload, rel: &Path) {
    present_selection_summary(reload, &[rel.to_path_buf()]);
}

fn summary_already_showing(
    reload: &HistoryReload,
    repo: &Path,
    picks: &[PathBuf],
    one_folder: bool,
) -> bool {
    let same_repo = reload.changes.folder_tally_repo.borrow().as_deref() == Some(repo);
    if !same_repo {
        return false;
    }
    if one_folder {
        let same_rel =
            reload.changes.folder_tally_rel.borrow().as_deref() == Some(picks[0].as_path());
        let no_files = reload.changes.file_size_rels.borrow().is_empty();
        return same_rel && no_files;
    }
    let same_rels = reload.changes.file_size_rels.borrow().as_slice() == picks;
    let no_folder = reload.changes.folder_tally_rel.borrow().is_none();
    same_rels && no_folder
}

fn present_selection_summary(reload: &HistoryReload, picks: &[PathBuf]) {
    let repo = reload.opened_repo.borrow().clone();
    let Some(repo) = repo else {
        cancel_folder_tally(reload);
        return;
    };
    let one_folder = picks.len() == 1 && tree_current_is_dir(reload, &picks[0]);
    if summary_already_showing(reload, &repo, picks, one_folder) {
        return;
    }
    cancel_folder_tally(reload);
    let gen = reload.changes.folder_tally_gen.get();
    if one_folder {
        reload
            .changes
            .folder_tally_rel
            .replace(Some(picks[0].clone()));
        reload.changes.file_size_rels.borrow_mut().clear();
        let name = picks[0]
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Folder");
        reload.editor.show_folder_loading(name);
    } else {
        reload.changes.folder_tally_rel.borrow_mut().take();
        reload.changes.file_size_rels.replace(picks.to_vec());
        let title = tree_picks_empty_title(picks.len());
        let folder = picks.iter().any(|rel| tree_current_is_dir(reload, rel));
        if folder {
            reload.editor.show_mixed_picks_loading(&title);
        } else {
            reload.editor.show_files_size_loading(&title);
        }
    }
    reload.changes.folder_tally_repo.replace(Some(repo.clone()));
    spawn_selection_tally(reload, &repo, picks, gen);
}

fn spawn_selection_tally(reload: &HistoryReload, repo: &Path, rels: &[PathBuf], gen: u64) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let mut owned = Vec::with_capacity(rels.len() + 3);
    owned.push(exe.into_os_string());
    owned.push(std::ffi::OsString::from(workdir::FOLDER_TALLY_ARG));
    owned.push(repo.as_os_str().to_os_string());
    for rel in rels {
        owned.push(rel.as_os_str().to_os_string());
    }
    let argv: Vec<&std::ffi::OsStr> = owned.iter().map(std::ffi::OsString::as_os_str).collect();
    let Ok(child) = gio::Subprocess::newv(
        &argv,
        gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE,
    ) else {
        return;
    };
    reload
        .changes
        .folder_tally_child
        .replace(Some(child.clone()));
    let reload = reload.clone();
    let repo = repo.to_path_buf();
    let rels = rels.to_vec();
    child.communicate_utf8_async(None, None::<&gio::Cancellable>, move |result| {
        if reload.changes.folder_tally_gen.get() != gen {
            return;
        }
        let Ok((Some(text), _)) = result else {
            return;
        };
        let Some(tally) = workdir::parse_folder_tally_output(text.as_str()) else {
            return;
        };
        if rels.len() == 1 {
            let rel = rels[0].clone();
            let is_dir = tree_current_is_dir(&reload, &rel);
            if is_dir {
                apply_folder_tally(&reload, gen, &repo, &rel, tally);
                return;
            }
        }
        apply_file_size_tally(&reload, gen, &repo, &rels, tally);
    });
}

pub(crate) fn toggle_tree_dir(reload: &HistoryReload, rel: &Path) {
    let mut expanded = reload.changes.expanded.borrow_mut();
    if !expanded.remove(rel) {
        expanded.insert(rel.to_path_buf());
    }
    drop(expanded);
    apply_tree_rows(reload);
}

pub(crate) fn tree_current_is_dir(reload: &HistoryReload, rel: &Path) -> bool {
    reload
        .changes
        .tree_rows
        .borrow()
        .iter()
        .find(|row| row.node.rel == rel)
        .is_some_and(|row| row.node.is_dir)
}

/// Open one worktree file. `unmaximize` restores Tools to half a column.
/// The 9b collapse and a parked restore pass `false`.
fn open_worktree_file(reload: &HistoryReload, rel: &Path, unmaximize: bool) -> Result<(), String> {
    let repo = reload
        .opened_repo
        .borrow()
        .clone()
        .ok_or_else(|| "no repository is open.".to_string())?;
    if !reload.editor.acquire_buffer_lease(Some(&repo)) {
        return Err("cannot safely coordinate the editor with repair.".to_string());
    }
    if let Some((text, _)) = reload.editor.compare_memory(rel) {
        let file = workdir::WorktreeFile {
            rel: rel.to_path_buf(),
            text: Some(text),
            binary: false,
            editable: true,
        };
        if unmaximize {
            present_worktree_file(reload, &repo, &file);
        } else if !refresh_worktree_file_already_showing(reload, rel) {
            paint_worktree_file(reload, &repo, &file, false);
        }
        return Ok(());
    }
    if reload.editor.shows(rel)
        && !reload.editor.compare_showing()
        && reload.editor.editor_phase_loading()
    {
        return Ok(());
    }
    let head = match workdir::load_file_head(&repo, rel) {
        Ok(head) => head,
        Err(err) => {
            reload.editor.release_buffer_lease_if_empty();
            return Err(err.to_string());
        }
    };
    let streaming = head.truncated && head.file.text.is_some();
    let ticket = if streaming {
        let bytes = head
            .file
            .text
            .as_ref()
            .map(|text| text.len() as u64)
            .unwrap_or(0);
        Some(
            reload
                .editor
                .begin_editor_stream(rel, &repo, head.size, bytes),
        )
    } else {
        None
    };
    if !streaming {
        if unmaximize {
            present_worktree_file(reload, &repo, &head.file);
        } else if !refresh_worktree_file_already_showing(reload, rel) {
            paint_worktree_file(reload, &repo, &head.file, false);
        }
        return Ok(());
    }
    if unmaximize {
        restore_tools_half_for_file_preview(reload);
    }
    if refresh_worktree_file_already_showing(reload, rel) {
        reload.editor.cancel_editor_stream();
        return Ok(());
    }
    let loading = paint_worktree_file(reload, &repo, &head.file, true);
    if let Some(ticket) = ticket {
        if loading {
            start_stream_load(reload, &repo, rel, editor::LoadSink::Editor, ticket);
        }
    }
    Ok(())
}

fn start_stream_load(
    reload: &HistoryReload,
    repo: &Path,
    rel: &Path,
    sink: editor::LoadSink,
    ticket: editor::StreamTicket,
) {
    let abs = match workdir::jail_abs(repo, rel) {
        Ok(abs) => abs,
        Err(_) => {
            reload.editor.cancel_load_sink(sink);
            return;
        }
    };
    reload.editor.launch_stream(sink, abs, ticket);
}

pub(crate) fn present_worktree_file(
    reload: &HistoryReload,
    repo: &Path,
    file: &workdir::WorktreeFile,
) {
    restore_tools_half_for_file_preview(reload);
    if refresh_worktree_file_already_showing(reload, &file.rel) {
        return;
    }
    paint_worktree_file(reload, repo, file, false);
}

/// Shared already-showing branch.
fn refresh_worktree_file_already_showing(reload: &HistoryReload, rel: &Path) -> bool {
    if !(reload.editor.shows(rel) && !reload.editor.compare_showing()) {
        return false;
    }
    refresh_open_file_from_disk(reload);
    reload.content_host.set_visible_child_name("editor");
    reload.editor.apply_markdown_tools_preview();
    reload.editor.jump_pending_fragment();
    true
}

fn files_header_tooltip(repo: &Path, rel: &Path) -> Option<String> {
    let home = std::env::var_os("HOME");
    workdir::file_path_tooltip(repo, rel, home.as_deref().map(Path::new)).ok()
}

fn paint_worktree_file(
    reload: &HistoryReload,
    repo: &Path,
    file: &workdir::WorktreeFile,
    streaming: bool,
) -> bool {
    reload.editor.note_native_root(repo);
    reload.content_host.set_visible_child_name("editor");
    let display = workdir::file_display_path(repo, &file.rel)
        .unwrap_or_else(|_| file.rel.to_string_lossy().into_owned());
    let tooltip = files_header_tooltip(repo, &file.rel);
    if let Some(kind) = media::preview_kind(&file.rel, None) {
        if streaming {
            reload.editor.cancel_editor_stream();
        }
        let cap = media::media_byte_cap(kind);
        match workdir::load_capped_bytes(repo, &file.rel, cap) {
            Ok(Some(bytes)) if media::preview_kind(&file.rel, Some(&bytes)) == Some(kind) => {
                if reload
                    .editor
                    .show_media(&file.rel, &display, tooltip.as_deref(), kind, &bytes)
                {
                    return false;
                }
                let message = binary_message(&display);
                reload
                    .editor
                    .show_binary(&file.rel, &display, tooltip.as_deref(), &message);
                return false;
            }
            Ok(Some(_)) => {}
            Ok(None) if kind == media::PreviewKind::Raster => {
                if reload
                    .editor
                    .show_raster_over_limit(&file.rel, &display, tooltip.as_deref())
                {
                    return false;
                }
                let message = binary_message(&display);
                reload
                    .editor
                    .show_binary(&file.rel, &display, tooltip.as_deref(), &message);
                return false;
            }
            _ => {
                let message = binary_message(&display);
                reload
                    .editor
                    .show_binary(&file.rel, &display, tooltip.as_deref(), &message);
                return false;
            }
        }
    }
    if let Some(text) = file.text.as_deref() {
        reload.editor.show_file(
            &file.rel,
            &display,
            tooltip.as_deref(),
            text,
            &file.rel,
            Some(repo),
        );
        let loading = streaming && reload.editor.editor_phase_loading();
        if !loading {
            if let Some(mtime) = editor_disk_mtime(repo, &file.rel) {
                reload.editor.set_file_mtime(mtime, false);
            }
        }
        return loading;
    }
    let message = if file.binary {
        binary_message(&display)
    } else {
        format!("{display} cannot be shown as text.")
    };
    if streaming {
        reload.editor.cancel_editor_stream();
    }
    reload
        .editor
        .show_binary(&file.rel, &display, tooltip.as_deref(), &message);
    false
}

pub(crate) fn open_file_versions(reload: &HistoryReload) {
    if reload.editor.versions_syncing() {
        return;
    }
    if reload.editor.versions.is_active() {
        enter_file_versions(reload);
    } else {
        leave_file_versions(reload);
    }
}

pub(crate) fn close_file_versions(reload: &HistoryReload) {
    reload.editor.set_versions_active(false);
    leave_file_versions(reload);
}

fn enter_file_versions(reload: &HistoryReload) {
    let Some(rel) = reload.editor.current_rel() else {
        reload.editor.set_versions_active(false);
        return;
    };
    let pdf = media::preview_kind(&rel, None) == Some(media::PreviewKind::Pdf)
        || reload.editor.pdf_open();
    if !editor::file_versions_offered(true, false, pdf) {
        reload.editor.set_versions_active(false);
        return;
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        reload.editor.set_versions_active(false);
        return;
    };
    reload.preview.bind_version_nav(reload);
    match git::list_commits_touching_path(&repo, &rel) {
        Ok(commits) if commits.is_empty() => {
            reload.post_toast(adw::Toast::new("No other versions of this file."));
            reload.editor.set_versions_active(false);
        }
        Ok(mut commits) => {
            git::sort_path_commits_by_date(&mut commits);
            fill_version_dropdown(reload, &commits);
            let start = first_changed_file_version(&repo, &rel, &commits);
            reload.editor.versions_commits.replace(commits);
            reload.editor.versions_index.set(start);
            show_file_version_at(reload, start);
        }
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!("Could not list versions: {err}")));
            reload.editor.set_versions_active(false);
        }
    }
}

pub(crate) fn leave_file_versions(reload: &HistoryReload) {
    reload.preview.version_menu.dismiss();
    reload.editor.versions_commits.borrow_mut().clear();
    reload.editor.versions_index.set(0);
    reload.preview.version_bar.set_visible(false);
    reload.preview.reset_diff_titles();
    reload.content_host.set_visible_child_name("editor");
}

#[must_use]
pub(crate) fn restore_file_version_heading() -> &'static str {
    "Copy to current file?"
}

#[must_use]
pub(crate) fn restore_file_version_body(short_id: Option<&str>) -> String {
    let version = match short_id.filter(|id| !id.is_empty()) {
        Some(id) => format!("The selected version (commit {id})"),
        None => "The selected version".to_string(),
    };
    format!(
        "{version} will be copied into the existing file. Go to the GitHub tab to commit changes."
    )
}

pub(crate) fn confirm_restore_file_version(
    reload: &HistoryReload,
    trigger: &impl IsA<gtk::Widget>,
) {
    let Some(rel) = reload.editor.current_rel() else {
        return;
    };
    let index = reload.editor.versions_index.get();
    let commit = reload.editor.versions_commits.borrow().get(index).cloned();
    let Some(commit) = commit else {
        return;
    };
    let dialog = adw::AlertDialog::builder()
        .heading(restore_file_version_heading())
        .body(restore_file_version_body(Some(&commit.short_id)))
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("copy", "Copy");
    dialog.set_response_appearance("copy", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("copy"));
    dialog.set_close_response("cancel");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "copy" {
                    return;
                }
                apply_restore_file_version(&reload, &rel, &commit.id);
            }
        ),
    );
    dialog.present(Some(trigger));
}

fn apply_restore_file_version(reload: &HistoryReload, rel: &Path, commit_id: &str) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    match git::restore_path_from_commit(&repo, rel, commit_id) {
        Ok(()) => {
            reload.editor.set_versions_active(false);
            leave_file_versions(reload);
            match workdir::load_file(&repo, rel) {
                Ok(file) => {
                    paint_worktree_file(reload, &repo, &file, false);
                }
                Err(err) => {
                    reload.post_toast(adw::Toast::new(&format!("Could not open file: {err}")))
                }
            }
            refresh_changes(reload);
            reload.post_toast(adw::Toast::new("Copied into the current file."));
        }
        Err(err) => reload.post_toast(adw::Toast::new(&format!(
            "Could not copy this version: {err}"
        ))),
    }
}

fn first_changed_file_version(repo: &Path, rel: &Path, commits: &[git::CommitInfo]) -> usize {
    let same: Vec<bool> = commits
        .iter()
        .map(|commit| {
            git::load_path_version_sides(repo, rel, &commit.id)
                .map(|sides| git::file_sides_match_worktree(&sides))
                .unwrap_or(true)
        })
        .collect();
    git::first_changed_version_index(&same)
}

fn fill_version_dropdown(reload: &HistoryReload, commits: &[git::CommitInfo]) {
    let labels: Vec<String> = commits
        .iter()
        .map(|commit| {
            editor::version_dropdown_label(
                &format_commit_time(commit.time_seconds),
                &commit.short_id,
                &commit.subject,
            )
        })
        .collect();
    reload.preview.version_menu.set_rows(labels);
}

pub(crate) fn step_file_version(reload: &HistoryReload, delta: i32) {
    let n = reload.editor.versions_commits.borrow().len();
    if n == 0 {
        return;
    }
    let next = reload.editor.versions_index.get() as i32 + delta;
    if next < 0 || (next as usize) >= n {
        return;
    }
    show_file_version_at(reload, next as usize);
}

pub(crate) fn show_file_version_at(reload: &HistoryReload, index: usize) {
    let commit = reload.editor.versions_commits.borrow().get(index).cloned();
    let Some(commit) = commit else {
        return;
    };
    reload.editor.versions_index.set(index);
    let Some(rel) = reload.editor.current_rel() else {
        return;
    };
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    match git::load_path_version_sides(&repo, &rel, &commit.id) {
        Ok(sides) => {
            reload.preview.show_sides(&sides);
            let count = reload.editor.versions_commits.borrow().len();
            let when = format_commit_time(commit.time_seconds);
            let message = git::load_commit_preview(&repo, &commit.id)
                .map(|preview| preview.message)
                .unwrap_or_else(|_| commit.subject.clone());
            reload.preview.set_time_machine_chrome(
                &commit.id,
                &commit.short_id,
                &commit.author_name,
                &commit.subject,
                &when,
                &message,
                index,
                count,
            );
            reload.content_host.set_visible_child_name("preview");
        }
        Err(err) => reload.post_toast(adw::Toast::new(&format!("Could not load version: {err}"))),
    }
}

pub(crate) fn show_repository_editor(reload: &HistoryReload) {
    sync_deleted_open_file(reload);
    if reload.editor.versions.is_active() {
        return;
    }
    reload.content_host.set_visible_child_name("editor");
    if !editor::reload_allowed(reload.editor.is_dirty()) {
        return;
    }
    let picks = reload.changes.tree_picks.borrow().clone();
    if picks.len() >= 2 {
        if let [left, right] = picks.as_slice() {
            if !tree_current_is_dir(reload, left) && !tree_current_is_dir(reload, right) {
                let parked = reload.compare_collapsed.borrow().is_some();
                if parked {
                    return;
                }
                if !reload.editor.shows_compare(left, right) {
                    show_tree_compare_files(reload, left, right);
                }
                return;
            }
        }
        cancel_folder_tally(reload);
        reload.editor.show_none(
            &tree_picks_empty_title(picks.len()),
            tree_picks_empty_body(picks.len()),
        );
        return;
    }
    let Some(rel) = reload.changes.tree_current.borrow().clone() else {
        cancel_folder_tally(reload);
        let (title, body) = tree_empty_copy();
        reload.editor.show_none(title, body);
        return;
    };
    if tree_current_is_dir(reload, &rel) {
        present_folder_tally(reload, &rel);
        return;
    }
    cancel_folder_tally(reload);
    if reload.editor.shows(&rel) {
        return;
    }
    if reload.opened_repo.borrow().is_none() {
        return;
    }
    if open_worktree_file(reload, &rel, true).is_err() {
        deselect_tree_editor(reload);
    }
}

/// Esc from the editor. The open file stays selected so arrows move the list.
pub(crate) fn focus_files_tree(reload: &HistoryReload) {
    let rel = reload.changes.tree_cursor.borrow().clone();
    if let Some(rel) = rel.as_deref() {
        let mut index = 0i32;
        while let Some(row) = reload.changes.files.row_at_index(index) {
            if change_row_path(&row).is_some_and(|path| Path::new(&path) == rel) {
                if let Some(scroll) = files_tree_scrolled(&reload.changes.files) {
                    if let Some(viewport) = files_tree_viewport(&scroll) {
                        viewport.set_scroll_to_focus(false);
                    }
                }
                let _ = row.grab_focus();
                return;
            }
            index += 1;
        }
    }
    let _ = reload.changes.files.grab_focus();
}

pub(crate) fn deselect_tree_editor(reload: &HistoryReload) {
    clear_files_typeahead(reload);
    cancel_folder_tally(reload);
    reload.changes.tree_current.replace(None);
    reload.changes.tree_picks.replace(Vec::new());
    highlight_tree_place(reload);
    close_file_versions(reload);
    reload.content_host.set_visible_child_name("editor");
    let (title, body) = tree_empty_copy();
    reload.editor.show_none(title, body);
}

pub(crate) fn tree_nav_items(reload: &HistoryReload) -> Vec<PathBuf> {
    reload
        .changes
        .tree_rows
        .borrow()
        .iter()
        .map(|row| row.node.rel.clone())
        .collect()
}

pub(crate) fn tree_nav_place(
    reload: &HistoryReload,
    items: &[PathBuf],
) -> (Option<usize>, Option<usize>) {
    let selected = reload
        .changes
        .tree_current
        .borrow()
        .as_ref()
        .and_then(|path| items.iter().position(|item| item == path));
    let cursor = reload
        .changes
        .tree_cursor
        .borrow()
        .as_ref()
        .and_then(|path| items.iter().position(|item| item == path));
    (selected, cursor)
}

pub(crate) fn apply_tree_nav(reload: &HistoryReload, next: usize, items: &[PathBuf]) {
    select_tree_path(reload, &items[next], false);
}

pub(crate) fn navigate_tree(reload: &HistoryReload, delta: i32) {
    clear_files_typeahead(reload);
    let items = tree_nav_items(reload);
    let len = workdir::tree_nav_len(items.len());
    let (selected, cursor) = tree_nav_place(reload, &items);
    let Some(next) = changes_step(len, selected, cursor, delta) else {
        return;
    };
    apply_tree_nav(reload, next, &items);
    scroll_tree_cursor_into_view(reload);
}

pub(crate) fn navigate_tree_edge(reload: &HistoryReload, home: bool) {
    clear_files_typeahead(reload);
    let items = tree_nav_items(reload);
    let len = workdir::tree_nav_len(items.len());
    let next = if home {
        list_nav_home(len, false)
    } else {
        list_nav_end(len, false)
    };
    let Some(next) = next else {
        return;
    };
    apply_tree_nav(reload, next, &items);
    scroll_tree_cursor_into_view(reload);
}

/// Keep the keyboard row on screen. A row already in view does not move the list.
fn scroll_tree_cursor_into_view(reload: &HistoryReload) {
    let Some(rel) = reload.changes.tree_cursor.borrow().clone() else {
        return;
    };
    let mut index = 0i32;
    while let Some(row) = reload.changes.files.row_at_index(index) {
        if change_row_path(&row).is_some_and(|path| Path::new(&path) == rel) {
            let Some(scroll) = files_tree_scrolled(&reload.changes.files) else {
                return;
            };
            let Some(bounds) = row.compute_bounds(&reload.changes.files) else {
                return;
            };
            let adj = scroll.vadjustment();
            let y = workdir::tree_scroll_row_into_view(
                adj.value(),
                adj.page_size(),
                adj.upper(),
                f64::from(bounds.y()),
                f64::from(bounds.height()),
            );
            if (adj.value() - y).abs() > 0.5 {
                reload.changes.tree_scroll.saved.set(y);
                adj.set_value(y);
            }
            return;
        }
        index += 1;
    }
}

pub(crate) fn tree_page_delta(reload: &HistoryReload) -> i32 {
    let row = reload.changes.files.row_at_index(0);
    let row_h = sidebar_row_height(row.map(|r| r.height()).unwrap_or(0));
    sidebar_page_step(
        widget_viewport_height(reload.changes.files.upcast_ref()),
        row_h,
    )
}

pub(crate) fn tree_expand_current(reload: &HistoryReload) {
    clear_files_typeahead(reload);
    let Some(path) = reload.changes.tree_cursor.borrow().clone() else {
        return;
    };
    let row = reload
        .changes
        .tree_rows
        .borrow()
        .iter()
        .find(|row| row.node.rel == path)
        .cloned();
    let Some(row) = row else {
        return;
    };
    match workdir::tree_right(row.node.is_dir, row.expanded) {
        workdir::TreeDrill::Expand => {
            reload.changes.expanded.borrow_mut().insert(path);
            apply_tree_rows(reload);
        }
        workdir::TreeDrill::None => {}
        workdir::TreeDrill::Collapse | workdir::TreeDrill::Parent => {}
    }
}

pub(crate) fn tree_collapse_current(reload: &HistoryReload) {
    clear_files_typeahead(reload);
    let Some(path) = reload.changes.tree_cursor.borrow().clone() else {
        return;
    };
    let row = reload
        .changes
        .tree_rows
        .borrow()
        .iter()
        .find(|row| row.node.rel == path)
        .cloned();
    let Some(row) = row else {
        return;
    };
    if row.node.is_dir {
        toggle_tree_dir(reload, &path);
        return;
    }
    match workdir::tree_left(row.node.is_dir, row.expanded) {
        workdir::TreeDrill::Collapse => {
            reload.changes.expanded.borrow_mut().remove(&path);
            apply_tree_rows(reload);
        }
        workdir::TreeDrill::Parent => {
            if let Some(parent) = workdir::parent_rel(&path) {
                select_tree_path(reload, &parent, false);
            }
        }
        workdir::TreeDrill::Expand | workdir::TreeDrill::None => {}
    }
}

/// Letter, digit, punctuation, or space. Control characters and shortcuts stay put.
pub(crate) fn files_typeahead_char(key: gtk::gdk::Key, restricting_mod: bool) -> Option<char> {
    if restricting_mod {
        return None;
    }
    let ch = key.to_unicode()?;
    if ch.is_control() {
        return None;
    }
    Some(ch)
}

pub(crate) fn clear_files_typeahead(reload: &HistoryReload) {
    reload.changes.tree_typeahead.borrow_mut().clear();
    reload.changes.tree_typeahead_at.set(None);
}

/// Jump to the visible file or folder whose name starts with the typed letters.
/// The same letter again moves to the next match. A one-second pause starts over.
pub(crate) fn files_tree_typeahead(reload: &HistoryReload, ch: char) {
    let rows = reload.changes.tree_rows.borrow();
    let names: Vec<String> = rows.iter().map(|row| row.node.name.clone()).collect();
    let items: Vec<PathBuf> = rows.iter().map(|row| row.node.rel.clone()).collect();
    drop(rows);
    if items.is_empty() {
        return;
    }
    let now = Instant::now();
    let restart = reload.changes.tree_typeahead_at.get().is_none_or(|at| {
        picker_typeahead_should_restart(now.duration_since(at).as_millis(), PICKER_TYPEAHEAD_MS)
    });
    reload.changes.tree_typeahead_at.set(Some(now));
    let (selected, cursor) = tree_nav_place(reload, &items);
    let name_refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let index = {
        let mut buffer = reload.changes.tree_typeahead.borrow_mut();
        picker_typeahead_step(&name_refs, selected.or(cursor), &mut buffer, ch, restart)
    };
    let Some(index) = index else {
        return;
    };
    apply_tree_nav(reload, index, &items);
    scroll_tree_cursor_into_view(reload);
}

pub(crate) fn tree_edit_from_gdk(
    key: gtk::gdk::Key,
    mods: gtk::gdk::ModifierType,
) -> Option<workdir::TreeEdit> {
    let ctrl = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK);
    let shift = mods.contains(gtk::gdk::ModifierType::SHIFT_MASK);
    let alt = mods.contains(gtk::gdk::ModifierType::ALT_MASK);
    let super_key = mods.contains(gtk::gdk::ModifierType::SUPER_MASK);
    let edit = match key {
        gtk::gdk::Key::c | gtk::gdk::Key::C => workdir::EditKey::C,
        gtk::gdk::Key::v | gtk::gdk::Key::V => workdir::EditKey::V,
        gtk::gdk::Key::Delete | gtk::gdk::Key::KP_Delete => workdir::EditKey::Delete,
        gtk::gdk::Key::F2 => workdir::EditKey::F2,
        _ => return None,
    };
    workdir::tree_edit_key(ctrl, shift, alt, super_key, edit)
}

pub(crate) fn handle_tree_edit(reload: &HistoryReload, edit: workdir::TreeEdit) {
    reload.changes.tree_menu_rel.replace(None);
    match edit {
        workdir::TreeEdit::Copy => tree_copy(reload),
        workdir::TreeEdit::Paste => tree_paste(reload),
        workdir::TreeEdit::Delete => confirm_tree_delete(reload),
        workdir::TreeEdit::Rename => prompt_tree_rename(reload),
    }
}

pub(crate) fn sync_tree_paste_enabled(reload: &HistoryReload) {
    let internal = !reload.changes.clipboard.borrow().is_empty();
    let formats = reload.changes.files.clipboard().formats();
    let os_file_list = formats.contains_type(gtk::gdk::FileList::static_type());
    let os_uri_list = formats.contain_mime_type(workdir::URI_LIST_MIME)
        || formats.contain_mime_type(workdir::GNOME_COPIED_FILES_MIME);
    let os_image = workdir::clipboard_image_mime(
        formats.contain_mime_type(workdir::IMAGE_PNG_MIME),
        formats.contain_mime_type(workdir::IMAGE_JPEG_MIME),
    )
    .is_some();
    reload
        .changes
        .tree_paste
        .set_enabled(workdir::tree_menu_paste_sensitive(
            internal,
            os_file_list,
            os_uri_list,
            os_image,
        ));
}

pub(crate) fn current_paste_dest(reload: &HistoryReload) -> PathBuf {
    if let Some(rel) = reload.changes.tree_menu_rel.borrow().clone() {
        let is_dir = current_tree_is_dir(reload, &rel);
        return workdir::paste_dest(Some(&rel), is_dir);
    }
    let current = reload.changes.tree_current.borrow().clone();
    let picks = reload.changes.tree_picks.borrow().clone();
    match workdir::paste_selection_rel(current.as_deref(), &picks) {
        Some(rel) => {
            let is_dir = current_tree_is_dir(reload, rel);
            workdir::paste_dest(Some(rel), is_dir)
        }
        None => PathBuf::new(),
    }
}

pub(crate) fn tree_drop_dest(reload: &HistoryReload, y: f64) -> PathBuf {
    workdir::tree_drop_hover_dest(&tree_drop_hover_at(reload, y))
}

pub(crate) fn tree_copy(reload: &HistoryReload) {
    let menu = reload.changes.tree_menu_rel.borrow().clone();
    let picks = reload.changes.tree_picks.borrow().clone();
    let current = reload
        .changes
        .tree_current
        .borrow()
        .clone()
        .or_else(|| reload.changes.tree_cursor.borrow().clone());
    let rels = workdir::tree_action_rels(menu.as_deref(), &picks, current.as_deref());
    if rels.is_empty() {
        return;
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let files: Vec<gio::File> = rels
        .iter()
        .map(|rel| gio::File::for_path(repo.join(rel)))
        .collect();
    reload.changes.clipboard.replace(rels);
    reload.changes.clip_from_app.set(true);
    let list = gtk::gdk::FileList::from_array(&files);
    reload.changes.files.clipboard().set(&list);
}

pub(crate) fn tree_paste(reload: &HistoryReload) {
    let dest = current_paste_dest(reload);
    let internal = reload.changes.clipboard.borrow().clone();
    if !internal.is_empty() {
        let Some(repo) = reload.opened_repo.borrow().clone() else {
            return;
        };
        for src in internal {
            let name = src
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("copy")
                .to_string();
            if let Err(err) = workdir::copy_path(&repo, &src, &dest, &name) {
                reload.post_toast(adw::Toast::new(&format!("Could not paste: {err}")));
            }
        }
        refresh_changes(reload);
        refresh_tree(reload);
        return;
    }
    paste_os_clipboard(reload, dest);
}

fn paste_os_clipboard(reload: &HistoryReload, dest: PathBuf) {
    let clipboard = reload.changes.files.clipboard();
    clipboard.read_value_async(
        gtk::gdk::FileList::static_type(),
        glib::Priority::DEFAULT,
        None::<&gio::Cancellable>,
        clone!(
            #[strong]
            reload,
            move |result| {
                if let Ok(value) = result {
                    if let Ok(list) = value.get::<gtk::gdk::FileList>() {
                        let files = list.files();
                        if !files.is_empty() {
                            paste_gio_files(&reload, &files, &dest);
                            return;
                        }
                    }
                }
                paste_os_gnome(&reload, dest);
            }
        ),
    );
}

fn paste_os_gnome(reload: &HistoryReload, dest: PathBuf) {
    let clipboard = reload.changes.files.clipboard();
    clipboard.read_async(
        &[workdir::GNOME_COPIED_FILES_MIME],
        glib::Priority::DEFAULT,
        None::<&gio::Cancellable>,
        clone!(
            #[strong]
            reload,
            move |result| {
                let Ok((stream, _)) = result else {
                    paste_os_uri_list(&reload, dest);
                    return;
                };
                stream.read_bytes_async(
                    256 * 1024,
                    glib::Priority::DEFAULT,
                    None::<&gio::Cancellable>,
                    clone!(
                        #[strong]
                        reload,
                        move |result| {
                            let Ok(bytes) = result else {
                                paste_os_uri_list(&reload, dest);
                                return;
                            };
                            let Ok(text) = std::str::from_utf8(bytes.as_ref()) else {
                                paste_os_uri_list(&reload, dest);
                                return;
                            };
                            let copied = workdir::parse_gnome_copied_files(text);
                            if copied.paths.is_empty() {
                                paste_os_uri_list(&reload, dest);
                                return;
                            }
                            let op = if copied.cut {
                                workdir::TreeDropOp::Move
                            } else {
                                workdir::TreeDropOp::Copy
                            };
                            apply_drop_paths(&reload, &copied.paths, &dest, op);
                        }
                    ),
                );
            }
        ),
    );
}

fn paste_os_uri_list(reload: &HistoryReload, dest: PathBuf) {
    let clipboard = reload.changes.files.clipboard();
    clipboard.read_async(
        &[workdir::URI_LIST_MIME],
        glib::Priority::DEFAULT,
        None::<&gio::Cancellable>,
        clone!(
            #[strong]
            reload,
            move |result| {
                let Ok((stream, _)) = result else {
                    paste_os_image(&reload, dest);
                    return;
                };
                stream.read_bytes_async(
                    256 * 1024,
                    glib::Priority::DEFAULT,
                    None::<&gio::Cancellable>,
                    clone!(
                        #[strong]
                        reload,
                        move |result| {
                            let Ok(bytes) = result else {
                                return;
                            };
                            let Ok(text) = std::str::from_utf8(bytes.as_ref()) else {
                                paste_os_image(&reload, dest);
                                return;
                            };
                            let paths = workdir::paths_from_uri_list(text);
                            if paths.is_empty() {
                                paste_os_image(&reload, dest);
                                return;
                            }
                            paste_abs_paths(&reload, &paths, &dest);
                        }
                    ),
                );
            }
        ),
    );
}

fn paste_os_image(reload: &HistoryReload, dest: PathBuf) {
    let clipboard = reload.changes.files.clipboard();
    let formats = clipboard.formats();
    let Some(mime) = workdir::clipboard_image_mime(
        formats.contain_mime_type(workdir::IMAGE_PNG_MIME),
        formats.contain_mime_type(workdir::IMAGE_JPEG_MIME),
    ) else {
        return;
    };
    clipboard.read_async(
        &[mime],
        glib::Priority::DEFAULT,
        None::<&gio::Cancellable>,
        clone!(
            #[strong]
            reload,
            move |result| {
                let Ok((stream, _)) = result else {
                    return;
                };
                // One read returns the first pipe piece, often 64KB, not the whole image.
                read_screenshot_stream(stream, Rc::new(RefCell::new(Vec::new())), reload, dest);
            }
        ),
    );
}

fn read_screenshot_stream(
    stream: gio::InputStream,
    buf: Rc<RefCell<Vec<u8>>>,
    reload: HistoryReload,
    dest: PathBuf,
) {
    let next = stream.clone();
    stream.read_bytes_async(
        64 * 1024,
        glib::Priority::DEFAULT,
        None::<&gio::Cancellable>,
        move |result| {
            let Ok(bytes) = result else {
                reload.post_toast(adw::Toast::new("Could not read the screenshot"));
                return;
            };
            let mut owned = buf.borrow_mut();
            match workdir::append_screenshot_chunk(
                &mut owned,
                bytes.as_ref(),
                workdir::SCREENSHOT_READ_MAX,
            ) {
                Ok(true) => {
                    let done = owned.clone();
                    drop(owned);
                    finish_screenshot_paste(&reload, &dest, &done);
                }
                Ok(false) => {
                    drop(owned);
                    read_screenshot_stream(next, buf, reload, dest);
                }
                Err(()) => {
                    reload.post_toast(adw::Toast::new("Screenshot is too large to paste"));
                }
            }
        },
    );
}

fn finish_screenshot_paste(reload: &HistoryReload, dest: &Path, bytes: &[u8]) {
    let Some(ext) = workdir::screenshot_image_ext(bytes) else {
        reload.post_toast(adw::Toast::new("Clipboard image is not a PNG or JPEG"));
        return;
    };
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    match workdir::write_screenshot(&repo, dest, ext, bytes) {
        Ok(rel) => {
            if !dest.as_os_str().is_empty() {
                reload
                    .changes
                    .expanded
                    .borrow_mut()
                    .insert(dest.to_path_buf());
            }
            refresh_changes(reload);
            refresh_tree(reload);
            select_tree_path(reload, &rel, false);
        }
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!(
                "Could not paste screenshot: {err}"
            )));
        }
    }
}

fn paste_drop_value(reload: &HistoryReload, value: &glib::Value, dest: &Path) -> bool {
    apply_drop_value(reload, value, dest, workdir::TreeDropOp::Copy)
}

fn apply_drop_value(
    reload: &HistoryReload,
    value: &glib::Value,
    dest: &Path,
    op: workdir::TreeDropOp,
) -> bool {
    if let Ok(list) = value.get::<gtk::gdk::FileList>() {
        let paths: Vec<PathBuf> = list.files().iter().filter_map(gio::File::path).collect();
        apply_drop_paths(reload, &paths, dest, op);
        return true;
    }
    if let Ok(text) = value.get::<String>() {
        apply_drop_paths(reload, &workdir::paths_from_uri_list(&text), dest, op);
        return true;
    }
    false
}

pub(crate) fn paste_gio_files(reload: &HistoryReload, files: &[gio::File], dest: &Path) {
    let paths: Vec<PathBuf> = files.iter().filter_map(gio::File::path).collect();
    paste_abs_paths(reload, &paths, dest);
}

fn paste_abs_paths(reload: &HistoryReload, paths: &[PathBuf], dest: &Path) {
    apply_drop_paths(reload, paths, dest, workdir::TreeDropOp::Copy);
}

fn apply_drop_paths(
    reload: &HistoryReload,
    paths: &[PathBuf],
    dest: &Path,
    op: workdir::TreeDropOp,
) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let mut moved_last = None;
    for src in paths {
        if op == workdir::TreeDropOp::Move {
            if let Some(src_rel) = workdir::worktree_rel_for_abs(&repo, src) {
                match workdir::move_path(&repo, &src_rel, dest) {
                    Ok(dest_rel) => {
                        if dest_rel != src_rel {
                            retarget_tree_paths(reload, &src_rel, &dest_rel);
                            if let Some(cur) = reload.editor.current_rel() {
                                let next = workdir::retarget_rel(&cur, &src_rel, &dest_rel);
                                if next != cur {
                                    let display = workdir::file_display_path(&repo, &next)
                                        .unwrap_or_else(|_| next.display().to_string());
                                    let tooltip = files_header_tooltip(&repo, &next);
                                    reload.editor.retarget(&next, &display, tooltip.as_deref());
                                }
                            }
                            reload.editor.retarget_undo_paths(&src_rel, &dest_rel);
                            moved_last = Some(dest_rel);
                        }
                    }
                    Err(err) => {
                        reload.post_toast(adw::Toast::new(&format!("Could not move: {err}")));
                    }
                }
                continue;
            }
        }
        let name = src
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("copy")
            .to_string();
        if let Err(err) = workdir::paste_external(&repo, dest, src, &name) {
            reload.post_toast(adw::Toast::new(&format!("Could not drop: {err}")));
        }
    }
    refresh_changes(reload);
    refresh_tree(reload);
    if let Some(dest_rel) = moved_last {
        select_tree_path(reload, &dest_rel, false);
    }
}

fn tree_drop_ctrl_held(target: &gtk::DropTarget) -> bool {
    if target
        .current_event_state()
        .contains(gtk::gdk::ModifierType::CONTROL_MASK)
    {
        return true;
    }
    target.current_drop().is_some_and(|drop| {
        drop.actions() == gtk::gdk::DragAction::COPY
            && !drop.actions().contains(gtk::gdk::DragAction::MOVE)
    })
}

fn tree_drop_op_for_target(target: &gtk::DropTarget) -> workdir::TreeDropOp {
    workdir::tree_drop_op(tree_drop_ctrl_held(target))
}

fn tree_drop_action_for_target(target: &gtk::DropTarget) -> gtk::gdk::DragAction {
    match tree_drop_op_for_target(target) {
        workdir::TreeDropOp::Copy => gtk::gdk::DragAction::COPY,
        workdir::TreeDropOp::Move => gtk::gdk::DragAction::MOVE,
    }
}

pub(crate) fn tree_drag_in_progress(reload: &HistoryReload) -> bool {
    reload.changes.tree_drag_source.borrow().is_some()
        || reload
            .changes
            .files
            .has_css_class(workdir::FILES_DROP_TARGET_CLASS)
}

pub(crate) fn cancel_active_tree_drag(reload: &HistoryReload) {
    reload.changes.tree_drag_cancelled.set(true);
    apply_tree_drop_visuals(reload, None);
    set_files_drop_highlight(reload, false);
}

pub(crate) fn finish_tree_drag(reload: &HistoryReload) {
    reload.changes.tree_drag_source.replace(None);
    reload.changes.tree_drag_cancelled.set(false);
}

struct TreeDropTrack {
    folder: Option<PathBuf>,
    timer: Option<glib::SourceId>,
}

fn stop_files_drag_scroll(timer: &RefCell<Option<glib::SourceId>>) {
    if let Some(id) = timer.borrow_mut().take() {
        id.remove();
    }
}

/// Scroll while the pointer stays in the edge. One timer, not one per motion.
fn kick_files_drag_scroll(
    reload: &HistoryReload,
    drag_y: &Rc<Cell<f64>>,
    timer: &Rc<RefCell<Option<glib::SourceId>>>,
) {
    // `drag_y` arrives in list content coordinates. Keep the viewport place so a
    // held pointer stays in the edge after the content moves.
    let Some(scroll) = files_tree_scrolled(&reload.changes.files) else {
        stop_files_drag_scroll(timer);
        return;
    };
    let view_y = drag_y.get() - scroll.vadjustment().value();
    drag_y.set(view_y);
    if !step_files_drag_scroll(reload, view_y) {
        stop_files_drag_scroll(timer);
        return;
    }
    if timer.borrow().is_some() {
        return;
    }
    let reload = reload.clone();
    let drag_y = drag_y.clone();
    let timer_slot = timer.clone();
    let id = glib::timeout_add_local(Duration::from_millis(50), move || {
        if step_files_drag_scroll(&reload, drag_y.get()) {
            glib::ControlFlow::Continue
        } else {
            timer_slot.borrow_mut().take();
            glib::ControlFlow::Break
        }
    });
    timer.borrow_mut().replace(id);
}

fn step_files_drag_scroll(reload: &HistoryReload, view_y: f64) -> bool {
    let Some(scroll) = files_tree_scrolled(&reload.changes.files) else {
        return false;
    };
    let adj = scroll.vadjustment();
    let page = adj.page_size();
    let delta = workdir::files_drag_scroll_delta(view_y, page);
    if delta == 0.0 {
        return false;
    }
    let max = (adj.upper() - page).max(adj.lower());
    let next = (adj.value() + delta).clamp(adj.lower(), max);
    if (next - adj.value()).abs() < 0.5 {
        return false;
    }
    adj.set_value(next);
    true
}

fn tree_row_rel_at_y(reload: &HistoryReload, y: f64) -> Option<PathBuf> {
    let row = reload.changes.files.row_at_y(y as i32)?;
    let rel = change_row_path(&row)?;
    Some(PathBuf::from(rel))
}

fn tree_drop_hits_source(reload: &HistoryReload, y: f64) -> bool {
    let src = reload.changes.tree_drag_source.borrow().clone();
    let row = tree_row_rel_at_y(reload, y);
    workdir::tree_drag_hover_cancels_on_source(src.as_deref(), row.as_deref())
}

fn tree_drop_hover_at(reload: &HistoryReload, y: f64) -> workdir::TreeDropHover {
    if let Some(path) = tree_row_rel_at_y(reload, y) {
        let is_dir = current_tree_is_dir(reload, &path);
        return workdir::tree_drop_hover(Some(&path), is_dir);
    }
    workdir::tree_drop_hover(None, false)
}

fn tree_drop_hover_refused(reload: &HistoryReload, y: f64) -> bool {
    let src = reload.changes.tree_drag_source.borrow().clone();
    let dest = workdir::tree_drop_hover_dest(&tree_drop_hover_at(reload, y));
    workdir::tree_drop_hover_is_noop(src.as_deref(), &dest)
}

fn tree_drop_hover_action(
    reload: &HistoryReload,
    y: f64,
    offered: gtk::gdk::DragAction,
) -> gtk::gdk::DragAction {
    if reload.changes.tree_drag_cancelled.get() || tree_drop_hover_refused(reload, y) {
        return gtk::gdk::DragAction::empty();
    }
    offered
}

fn update_tree_drop_hover(reload: &HistoryReload, track: &Rc<RefCell<TreeDropTrack>>, y: f64) {
    let hover = tree_drop_hover_at(reload, y);
    let src = reload.changes.tree_drag_source.borrow().clone();
    let dest = workdir::tree_drop_hover_dest(&hover);
    if workdir::tree_drop_hover_is_noop(src.as_deref(), &dest) {
        clear_tree_drop_hover(reload, track);
        return;
    }
    apply_tree_drop_visuals(reload, Some(&hover));
    let folder = workdir::tree_drop_expand_folder(&hover).map(Path::to_path_buf);
    arm_tree_drop_expand(reload, track, folder);
}

fn clear_tree_drop_hover(reload: &HistoryReload, track: &Rc<RefCell<TreeDropTrack>>) {
    cancel_tree_drop_expand(track);
    apply_tree_drop_visuals(reload, None);
    set_files_drop_highlight(reload, false);
}

fn cancel_tree_drop_expand(track: &Rc<RefCell<TreeDropTrack>>) {
    let mut track = track.borrow_mut();
    if let Some(id) = track.timer.take() {
        id.remove();
    }
    track.folder = None;
}

fn arm_tree_drop_expand(
    reload: &HistoryReload,
    track: &Rc<RefCell<TreeDropTrack>>,
    folder: Option<PathBuf>,
) {
    let held = track.borrow().folder.clone();
    if !workdir::tree_drop_expand_resets(held.as_deref(), folder.as_deref()) {
        return;
    }
    cancel_tree_drop_expand(track);
    track.borrow_mut().folder = folder.clone();
    let Some(path) = folder else {
        return;
    };
    let queued = reload.clone();
    let fired = track.clone();
    let id = glib::timeout_add_local(
        Duration::from_millis(workdir::TREE_DROP_EXPAND_MS),
        move || {
            fired.borrow_mut().timer = None;
            let held = fired.borrow().folder.clone();
            if workdir::tree_drop_expand_holds(held.as_deref(), Some(path.as_path())) {
                expand_tree_drop_folder(&queued, &path);
            }
            glib::ControlFlow::Break
        },
    );
    track.borrow_mut().timer = Some(id);
}

fn expand_tree_drop_folder(reload: &HistoryReload, path: &Path) {
    if !current_tree_is_dir(reload, path) {
        return;
    }
    reload
        .changes
        .expanded
        .borrow_mut()
        .insert(path.to_path_buf());
    apply_tree_rows(reload);
    apply_tree_drop_visuals(
        reload,
        Some(&workdir::TreeDropHover::Folder(path.to_path_buf())),
    );
}

fn apply_tree_drop_visuals(reload: &HistoryReload, hover: Option<&workdir::TreeDropHover>) {
    let list = &reload.changes.files;
    list.remove_css_class(workdir::FILES_DROP_INSERT_END_CLASS);
    let mut i = 0;
    while let Some(row) = list.row_at_index(i) {
        row.remove_css_class(workdir::FILES_DROP_HOVER_CLASS);
        row.remove_css_class(workdir::FILES_DROP_INSERT_CLASS);
        if let (Some(hover), Some(rel)) = (hover, change_row_path(&row)) {
            let rel = Path::new(&rel);
            match hover {
                workdir::TreeDropHover::Folder(path) if rel == path.as_path() => {
                    row.add_css_class(workdir::FILES_DROP_HOVER_CLASS);
                }
                workdir::TreeDropHover::InsertFile(path) if rel == path.as_path() => {
                    row.add_css_class(workdir::FILES_DROP_INSERT_CLASS);
                }
                _ => {}
            }
        }
        i += 1;
    }
    if matches!(hover, Some(workdir::TreeDropHover::InsertEnd)) {
        list.add_css_class(workdir::FILES_DROP_INSERT_END_CLASS);
    }
}

fn set_files_drop_highlight(reload: &HistoryReload, on: bool) {
    if on {
        reload
            .changes
            .files
            .add_css_class(workdir::FILES_DROP_TARGET_CLASS);
    } else {
        reload
            .changes
            .files
            .remove_css_class(workdir::FILES_DROP_TARGET_CLASS);
    }
}

fn widget_is_list_row(widget: gtk::Widget) -> bool {
    widget.is::<gtk::ListBoxRow>() || widget.ancestor(gtk::ListBoxRow::static_type()).is_some()
}

/// Character range selected in the rename field.
///
/// A file selects the name before the last dot. A folder or a dotfile selects
/// the whole name. Offsets are characters, matching `Entry::select_region`.
#[must_use]
pub(crate) fn rename_basename_bounds(name: &str, folder: bool) -> (i32, i32) {
    let len = i32::try_from(name.chars().count()).unwrap_or(i32::MAX);
    if folder || name.starts_with('.') {
        return (0, len);
    }
    let Some(dot) = name.rfind('.') else {
        return (0, len);
    };
    let end = i32::try_from(name[..dot].chars().count()).unwrap_or(len);
    if end <= 0 {
        return (0, len);
    }
    (0, end)
}

pub(crate) fn prompt_tree_rename(reload: &HistoryReload) {
    let Some(rel) = current_tree_rel(reload) else {
        return;
    };
    if crate::worktree::mgr::files_dir_locked(&rel) {
        reload.post_toast(adw::Toast::new("That folder stays in place."));
        return;
    }
    let current = rel
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_string();
    if current.is_empty() {
        return;
    }
    let folder = current_tree_is_dir(reload, &rel);
    let bounds = rename_basename_bounds(&current, folder);
    let entry = gtk::Entry::builder().text(&current).build();
    let dialog = adw::AlertDialog::builder()
        .heading("Rename")
        .body("The new name stays in the same folder. Paths outside the worktree and .git are refused.")
        .build();
    dialog.set_extra_child(Some(&entry));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("rename", "Rename");
    dialog.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("rename"));
    dialog.set_close_response("cancel");
    connect_name_entry_activate(&entry, &dialog, "rename");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            #[weak]
            entry,
            move |_, response| {
                if response != "rename" {
                    return;
                }
                apply_tree_rename(&reload, &rel, entry.text().as_str());
            }
        ),
    );
    dialog.present(Some(&reload.changes.files));
    focus_tree_name_entry(&entry, Some(bounds));
}

pub(crate) fn apply_tree_rename(reload: &HistoryReload, rel: &Path, new_name: &str) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    match workdir::rename_path(&repo, rel, new_name) {
        Ok(dest) => {
            retarget_tree_paths(reload, rel, &dest);
            if let Some(cur) = reload.editor.current_rel() {
                let next = workdir::retarget_rel(&cur, rel, &dest);
                if next != cur {
                    let display = workdir::file_display_path(&repo, &next)
                        .unwrap_or_else(|_| next.display().to_string());
                    let tooltip = files_header_tooltip(&repo, &next);
                    reload.editor.retarget(&next, &display, tooltip.as_deref());
                }
            }
            reload.editor.retarget_undo_paths(rel, &dest);
            refresh_changes(reload);
            refresh_tree(reload);
            select_tree_path(reload, &dest, false);
        }
        Err(err) => reload.post_toast(adw::Toast::new(&format!("Could not rename: {err}"))),
    }
}

pub(crate) fn retarget_tree_paths(reload: &HistoryReload, from: &Path, to: &Path) {
    let mut expanded = reload.changes.expanded.borrow_mut();
    let next: HashSet<PathBuf> = expanded
        .iter()
        .map(|path| workdir::retarget_rel(path, from, to))
        .collect();
    *expanded = next;
    drop(expanded);
    let mut clip = reload.changes.clipboard.borrow_mut();
    for path in clip.iter_mut() {
        *path = workdir::retarget_rel(path, from, to);
    }
    if reload
        .changes
        .tree_current
        .borrow()
        .as_deref()
        .is_some_and(|path| path == from || path.starts_with(from))
    {
        let cur = reload.changes.tree_current.borrow().clone();
        if let Some(cur) = cur {
            reload
                .changes
                .tree_current
                .replace(Some(workdir::retarget_rel(&cur, from, to)));
        }
    }
    if reload
        .changes
        .tree_cursor
        .borrow()
        .as_deref()
        .is_some_and(|path| path == from || path.starts_with(from))
    {
        let cur = reload.changes.tree_cursor.borrow().clone();
        if let Some(cur) = cur {
            reload
                .changes
                .tree_cursor
                .replace(Some(workdir::retarget_rel(&cur, from, to)));
        }
    }
    let picks: Vec<PathBuf> = reload
        .changes
        .tree_picks
        .borrow()
        .iter()
        .map(|path| workdir::retarget_rel(path, from, to))
        .collect();
    reload.changes.tree_picks.replace(picks);
    if reload
        .changes
        .tree_menu_rel
        .borrow()
        .as_deref()
        .is_some_and(|path| path == from || path.starts_with(from))
    {
        let cur = reload.changes.tree_menu_rel.borrow().clone();
        if let Some(cur) = cur {
            reload
                .changes
                .tree_menu_rel
                .replace(Some(workdir::retarget_rel(&cur, from, to)));
        }
    }
}

pub(crate) fn prompt_tree_create(reload: &HistoryReload, folder: bool) {
    let dest = current_paste_dest(reload);
    let heading = if folder { "New folder" } else { "New file" };
    let entry = gtk::Entry::new();
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .body("The name is created in the selected folder.")
        .build();
    dialog.set_extra_child(Some(&entry));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("create", "Create");
    dialog.set_response_appearance("create", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("create"));
    dialog.set_close_response("cancel");
    connect_name_entry_activate(&entry, &dialog, "create");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            #[weak]
            entry,
            move |_, response| {
                if response != "create" {
                    return;
                }
                let Some(repo) = reload.opened_repo.borrow().clone() else {
                    return;
                };
                let name = entry.text();
                let result = if folder {
                    workdir::create_dir(&repo, &dest, name.as_str())
                } else {
                    workdir::create_file(&repo, &dest, name.as_str())
                };
                match result {
                    Ok(rel) => {
                        if !dest.as_os_str().is_empty() {
                            reload.changes.expanded.borrow_mut().insert(dest.clone());
                        }
                        refresh_changes(&reload);
                        refresh_tree(&reload);
                        select_tree_path(&reload, &rel, false);
                    }
                    Err(err) => {
                        reload.post_toast(adw::Toast::new(&format!("Could not create: {err}")))
                    }
                }
            }
        ),
    );
    dialog.present(Some(&reload.changes.files));
    focus_tree_name_entry(&entry, None);
}

/// Enter runs the dialog's primary response. The text field does not reach
/// the alert's default button on its own.
fn connect_name_entry_activate(
    entry: &gtk::Entry,
    dialog: &adw::AlertDialog,
    response: &'static str,
) {
    entry.connect_activate(clone!(
        #[weak]
        dialog,
        move |_| respond_name_dialog(&dialog, response)
    ));
}

fn respond_name_dialog(dialog: &adw::AlertDialog, response: &str) {
    if dialog.default_response().as_deref() == Some(response) {
        if let Some(button) = dialog
            .default_widget()
            .and_then(|widget| widget.downcast::<gtk::Button>().ok())
        {
            button.emit_clicked();
            return;
        }
    }
    dialog.emit_by_name::<()>("response", &[&response]);
}

/// One focus watch. The widget is weak so a closed dialog does not stay alive.
struct BasenameFocusWatch {
    widget: glib::WeakRef<gtk::Widget>,
    controller: gtk::EventControllerFocus,
}

struct BasenameFocusState {
    watches: RefCell<Vec<BasenameFocusWatch>>,
    entry: glib::WeakRef<gtk::Entry>,
    keeper: Cell<bool>,
}

fn entry_focus_targets(entry: &gtk::Entry) -> Vec<gtk::Widget> {
    let entry_widget = entry.clone().upcast::<gtk::Widget>();
    let mut targets = vec![entry_widget.clone()];
    if let Some(inner) = entry.delegate() {
        let inner = inner.upcast::<gtk::Widget>();
        if inner != entry_widget {
            targets.push(inner);
        }
    }
    targets
}

/// Remember the caret when focus leaves and put it back after focus selects all.
fn arm_rename_caret_keeper(entry: &gtk::Entry, initial_bounds: (i32, i32)) {
    let saved = Rc::new(Cell::new(Some(initial_bounds)));
    let Some(text) = entry.delegate() else {
        return;
    };
    let entry_notify = entry.downgrade();
    text.connect_notify_local(Some("has-focus"), move |widget, _| {
        let Some(entry) = entry_notify.upgrade() else {
            return;
        };
        if !widget.has_focus() {
            let bounds = entry.selection_bounds().unwrap_or_else(|| {
                let pos = entry.position();
                (pos, pos)
            });
            saved.set(Some(bounds));
            return;
        }
        let entry = entry.downgrade();
        let saved_enter = Rc::clone(&saved);
        glib::idle_add_local_once(move || {
            let Some(entry) = entry.upgrade() else {
                return;
            };
            let Some((start, end)) = saved_enter.get() else {
                return;
            };
            entry.select_region(start, end);
        });
    });
}

fn release_basename_focus(state: &BasenameFocusState, bounds: (i32, i32)) {
    let held = std::mem::take(&mut *state.watches.borrow_mut());
    if held.is_empty() {
        return;
    }
    for watch in held {
        let Some(widget) = watch.widget.upgrade() else {
            continue;
        };
        widget.remove_controller(&watch.controller);
    }
    if state.keeper.replace(true) {
        return;
    }
    let Some(entry) = state.entry.upgrade() else {
        return;
    };
    arm_rename_caret_keeper(&entry, bounds);
}

/// Keep `bounds` selected after focus settles.
///
/// The dialog grabs focus again on a later frame and selects the whole field.
/// Focus-in applies the basename after that synchronous pass. The next frames
/// apply it again, after the dialog's own delayed grab. That watch is removed
/// after the first reapply, and when the four-frame tick ends. A later refocus
/// puts back the caret the user left, instead of the basename.
fn select_basename_after_focus(entry: &gtk::Entry, start: i32, end: i32) {
    let initial = entry.text().to_string();
    let state = Rc::new(BasenameFocusState {
        watches: RefCell::new(Vec::new()),
        entry: entry.downgrade(),
        keeper: Cell::new(false),
    });
    for target in entry_focus_targets(entry) {
        let focus = gtk::EventControllerFocus::new();
        let entry = entry.downgrade();
        let state_enter = Rc::clone(&state);
        let initial_enter = initial.clone();
        focus.connect_enter(move |_| {
            let entry = entry.clone();
            let state_enter = Rc::clone(&state_enter);
            let initial_enter = initial_enter.clone();
            glib::idle_add_local_once(move || {
                if let Some(entry) = entry.upgrade() {
                    if entry.text().as_str() == initial_enter.as_str() {
                        entry.select_region(start, end);
                    }
                }
                release_basename_focus(&state_enter, (start, end));
            });
        });
        target.add_controller(focus.clone());
        state.watches.borrow_mut().push(BasenameFocusWatch {
            widget: target.downgrade(),
            controller: focus,
        });
    }
    let frames = Cell::new(0u8);
    let state_tick = Rc::clone(&state);
    entry.add_tick_callback(move |widget, _| {
        if widget.text().as_str() != initial.as_str() {
            release_basename_focus(&state_tick, (start, end));
            return glib::ControlFlow::Break;
        }
        let focused =
            widget.has_focus() || widget.delegate().is_some_and(|inner| inner.has_focus());
        if !focused {
            return glib::ControlFlow::Continue;
        }
        let n = frames.get().saturating_add(1);
        frames.set(n);
        widget.select_region(start, end);
        if n >= 4 {
            release_basename_focus(&state_tick, (start, end));
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}

fn focus_tree_name_entry(entry: &gtk::Entry, bounds: Option<(i32, i32)>) {
    if let Some((start, end)) = bounds {
        select_basename_after_focus(entry, start, end);
    }
    let entry = entry.downgrade();
    glib::idle_add_local_once(move || {
        let Some(entry) = entry.upgrade() else {
            return;
        };
        let _ = entry.grab_focus();
    });
}

#[must_use]
pub(crate) fn tree_delete_body(n: usize, display: &str) -> String {
    if n >= 2 {
        "Delete from worktree?".to_string()
    } else {
        format!("Delete {display} from the worktree?")
    }
}

/// Drop deleted paths from the Files selection and open whatever remains.
fn refresh_tree_after_delete(reload: &HistoryReload, targets: &[PathBuf]) {
    let path_deleted = |path: &Path| {
        targets
            .iter()
            .any(|del| path == del || path.starts_with(del))
    };
    let current_deleted = reload
        .changes
        .tree_current
        .borrow()
        .as_deref()
        .is_some_and(path_deleted);
    if current_deleted {
        reload.changes.tree_current.replace(None);
    }
    if reload
        .changes
        .tree_cursor
        .borrow()
        .as_deref()
        .is_some_and(path_deleted)
    {
        reload.changes.tree_cursor.replace(None);
    }
    let next_picks: Vec<PathBuf> = reload
        .changes
        .tree_picks
        .borrow()
        .iter()
        .filter(|path| !path_deleted(path))
        .cloned()
        .collect();
    let picks_changed = next_picks.len() != reload.changes.tree_picks.borrow().len();
    reload.changes.tree_picks.replace(next_picks.clone());
    if current_deleted || picks_changed {
        if next_picks.is_empty() && reload.changes.tree_current.borrow().is_none() {
            deselect_tree_editor(reload);
        } else {
            show_tree_picks_preview(reload);
        }
    }
}

fn trash_or_delete(
    repo: &Path,
    rel: &Path,
) -> Result<Option<workdir::TrashedItem>, workdir::WorkdirError> {
    trash_or_delete_with(repo, rel, |path| {
        gio::File::for_path(path)
            .trash(None::<&gio::Cancellable>)
            .is_ok()
    })
}

pub(crate) fn trash_or_delete_with(
    repo: &Path,
    rel: &Path,
    trash: impl FnOnce(&Path) -> bool,
) -> Result<Option<workdir::TrashedItem>, workdir::WorkdirError> {
    workdir::with_workdir_operation(repo, "delete worktree path", || {
        let abs = workdir::jailed_abs(repo, rel)?;
        let canonical = std::fs::canonicalize(&abs).unwrap_or_else(|_| abs.clone());
        if trash(&abs) {
            let name =
                workdir::latest_trash_name(&canonical).or_else(|| workdir::latest_trash_name(&abs));
            let original = if name.is_some() { canonical } else { abs };
            return Ok(name.map(|name| workdir::TrashedItem { original, name }));
        }
        workdir::delete_path(repo, rel)?;
        Ok(None)
    })
}

/// Ctrl+Z restores the last trashed Files delete before it touches the open document.
pub(crate) fn undo_files_delete(reload: &HistoryReload) -> bool {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return false;
    };
    let (operation, batch) =
        match take_files_delete_undo_batch(&repo, &reload.changes.files_delete_undo) {
            Ok(Some(undo)) => undo,
            Ok(None) => return false,
            Err(error) => {
                reload.post_toast(adw::Toast::new(&format!(
                    "Could not restore files: {error}"
                )));
                return false;
            }
        };
    let trash = workdir::user_trash_dir();
    let restore_error = workdir::restore_trashed_items(&repo, &trash, &batch).err();
    let verify_error = operation.and_then(|operation| {
        operation
            .verify("trash restore may have changed the worktree; inspect it before retrying")
            .err()
    });
    refresh_tree(reload);
    refresh_changes(reload);
    if let Some(error) = verify_error {
        reload.post_toast(adw::Toast::new(&format!(
            "Restore may have changed files; inspect the worktree before retrying: {error}"
        )));
    } else if let Some(error) = restore_error {
        reload.post_toast(adw::Toast::new(&format!(
            "Could not restore every deleted file: {error}"
        )));
    }
    crate::window::sidebar::sync_win_undo(reload);
    true
}

fn take_files_delete_undo_batch(
    repo: &Path,
    batches: &RefCell<Vec<Vec<workdir::TrashedItem>>>,
) -> Result<
    Option<(
        Option<crate::git::WorktreeOperationGuard>,
        Vec<workdir::TrashedItem>,
    )>,
    git2::Error,
> {
    if batches.borrow().is_empty() {
        return Ok(None);
    }
    let operation = crate::git::WorktreeOperationGuard::acquire(repo, "restore deleted files")?;
    let batch = batches.borrow_mut().pop();
    let Some(batch) = batch else {
        return Ok(None);
    };
    Ok(Some((operation, batch)))
}

pub(crate) fn note_files_delete_undo(reload: &HistoryReload) {
    crate::window::sidebar::sync_win_undo(reload);
}

fn tree_delete_targets(reload: &HistoryReload) -> Vec<PathBuf> {
    let menu = reload.changes.tree_menu_rel.borrow().clone();
    let picks = reload.changes.tree_picks.borrow().clone();
    let current = reload
        .changes
        .tree_current
        .borrow()
        .clone()
        .or_else(|| reload.changes.tree_cursor.borrow().clone());
    workdir::tree_action_rels(menu.as_deref(), &picks, current.as_deref())
}

pub(crate) fn confirm_tree_delete(reload: &HistoryReload) {
    let targets = tree_delete_targets(reload);
    let Some(first) = targets.first() else {
        return;
    };
    if targets
        .iter()
        .all(|path| crate::worktree::mgr::files_dir_locked(path))
    {
        reload.post_toast(adw::Toast::new("That folder stays in place."));
        return;
    }
    let display = first
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("this path");
    let dialog = adw::AlertDialog::builder()
        .heading("Delete")
        .body(tree_delete_body(targets.len(), display))
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("delete", "Delete");
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("delete"));
    dialog.set_close_response("cancel");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "delete" {
                    return;
                }
                let Some(repo) = reload.opened_repo.borrow().clone() else {
                    return;
                };
                let mut removed_icon = false;
                let mut trashed = Vec::new();
                let result = workdir::with_workdir_operation(
                    &repo,
                    "delete selected worktree paths",
                    || {
                        for rel in &targets {
                            if crate::worktree::mgr::files_dir_locked(rel) {
                                continue;
                            }
                            if let Some(item) = trash_or_delete(&repo, rel)? {
                                trashed.push(item);
                            }
                            if rel == Path::new(".git-mgr/data/icon.svg") {
                                removed_icon = true;
                            }
                            reload.editor.drop_undo_path(rel);
                            reload.changes.expanded.borrow_mut().remove(rel);
                        }
                        Ok(())
                    },
                );
                if !trashed.is_empty() {
                    reload.changes.files_delete_undo.borrow_mut().push(trashed);
                    note_files_delete_undo(&reload);
                }
                if removed_icon {
                    refresh_cloned_repo_icon(&reload, &repo);
                }
                refresh_tree_after_delete(&reload, &targets);
                refresh_changes(&reload);
                refresh_tree(&reload);
                if let Err(err) = result {
                    reload.post_toast(adw::Toast::new(&format!("Could not delete: {err}")));
                }
            }
        ),
    );
    dialog.present(Some(&reload.changes.files));
}

#[cfg(test)]
#[path = "../../../../app/window/dlstream_tests.rs"]
mod dlstream_tests;

#[cfg(test)]
mod open_in_files_tests {
    use std::os::unix::fs::PermissionsExt;

    use adw::prelude::AlertDialogExt;
    use gtk::prelude::{ButtonExt, Cast, EditableExt, EntryExt, GtkWindowExt, WidgetExt};

    use super::*;

    #[gtk::test]
    fn open_worktree_file_refuses_before_read_during_repair() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        git2::Repository::init(root).expect("repo");
        std::fs::write(root.join("note.txt"), "original\n").expect("file");
        reload.opened_repo.replace(Some(root.to_path_buf()));
        crate::git::with_repair_lock_for_test(root, || {
            let result = open_worktree_file(&reload, Path::new("note.txt"), false);
            assert!(
                result.is_err(),
                "open route must refuse before reading during repair"
            );
            assert!(reload.editor.current_rel().is_none());
        });
    }

    #[gtk::test]
    fn open_tree_compare_does_not_read_during_repair() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        git2::Repository::init(root).expect("repo");
        reload.opened_repo.replace(Some(root.to_path_buf()));
        reload.editor.show_none("Existing page", "");
        crate::git::with_repair_lock_for_test(root, || {
            open_tree_compare(
                &reload,
                Path::new("missing-one"),
                Path::new("missing-two"),
                false,
            );
            assert_eq!(
                reload.editor.empty_page_title(),
                "Existing page",
                "compare must refuse before reading paths during repair"
            );
        });
    }

    fn alert_with_heading(fragment: &str) -> Option<adw::AlertDialog> {
        fn walk(widget: &gtk::Widget, fragment: &str) -> Option<adw::AlertDialog> {
            if let Ok(dialog) = widget.clone().downcast::<adw::AlertDialog>() {
                if dialog
                    .heading()
                    .is_some_and(|heading| heading.contains(fragment))
                {
                    return Some(dialog);
                }
            }
            let mut child = widget.first_child();
            while let Some(node) = child {
                if let Some(found) = walk(&node, fragment) {
                    return Some(found);
                }
                child = node.next_sibling();
            }
            None
        }
        for widget in gtk::Window::list_toplevels() {
            if let Some(found) = walk(widget.upcast_ref(), fragment) {
                return Some(found);
            }
        }
        None
    }

    fn click_response(dialog: &adw::AlertDialog, id: &str) {
        assert!(
            dialog.has_response(id),
            "missing {id} heading {:?} body {:?}",
            dialog.heading(),
            dialog.body()
        );
        let label = dialog.response_label(id);
        assert!(!label.is_empty(), "missing {id}");
        let text = label.to_string();
        fn walk(widget: &gtk::Widget, text: &str) -> bool {
            if let Some(button) = widget.downcast_ref::<gtk::Button>() {
                if button.label().as_deref() == Some(text) {
                    button.emit_clicked();
                    return true;
                }
            }
            let mut child = widget.first_child();
            while let Some(node) = child {
                if walk(&node, text) {
                    return true;
                }
                child = node.next_sibling();
            }
            false
        }
        assert!(walk(dialog.upcast_ref(), &text), "clicked {text}");
    }

    #[gtk::test]
    fn file_double_click_asks_before_a_system_open() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo = init_repo(tmp.path());
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::write(work.join("notes.txt"), "notes\n").expect("notes");
        std::fs::create_dir(work.join("box")).expect("box");
        let script = work.join("run.sh");
        std::fs::write(&script, "echo\n").expect("script");
        let mut perms = std::fs::metadata(&script).expect("meta").permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).expect("mode");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        let sink = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let _guard = crate::host::linux::common::preview::launch::install_launch_sink(sink.clone());

        press_tree_row(&tree_row_for(&reload, "notes.txt"), 1);
        assert!(
            alert_with_heading("Open notes.txt").is_none(),
            "a single click asked the OS"
        );
        press_tree_row(&tree_row_for(&reload, "notes.txt"), 1);
        let dialog = alert_with_heading("Open notes.txt");
        assert!(
            dialog.is_some(),
            "a file double-click did not ask before opening"
        );
        assert!(
            sink.borrow().is_empty(),
            "a file double-click launched before confirm"
        );
        let dialog = dialog.expect("dialog");
        assert_eq!(dialog.default_response().as_deref(), Some("cancel"));
        click_response(&dialog, "open");
        let recorded = sink.borrow().clone();
        assert_eq!(recorded.len(), 1, "confirm did not ask the OS");
        assert!(recorded[0].contains("notes.txt"), "opened {}", recorded[0]);

        press_tree_row(&tree_row_for(&reload, "run.sh"), 1);
        press_tree_row(&tree_row_for(&reload, "run.sh"), 1);
        let held = alert_with_heading("run.sh was held");
        assert!(held.is_some(), "an executable double-click did not hold");
        let held = held.expect("held");
        assert!(
            !held.has_response("open"),
            "a held file still offered a system open"
        );
        assert!(held.has_response("editor"), "a text hold hid the editor");
        click_response(&held, "editor");
        assert_eq!(sink.borrow().len(), 1, "a held file launched");

        press_tree_row(&tree_row_for(&reload, "box"), 2);
        assert!(
            folder_is_open(&reload, "box"),
            "a folder double-click did not expand"
        );
        assert_eq!(
            sink.borrow().len(),
            1,
            "a folder double-click launched an app"
        );
    }

    #[test]
    fn open_in_files_needs_leave_dirty_other_path() {
        assert!(open_in_files_needs_leave(
            true,
            Some(Path::new("a.rs")),
            Path::new("b.rs")
        ));
        assert!(!open_in_files_needs_leave(
            false,
            Some(Path::new("a.rs")),
            Path::new("b.rs")
        ));
        assert!(!open_in_files_needs_leave(
            true,
            Some(Path::new("a.rs")),
            Path::new("a.rs")
        ));
        assert!(open_in_files_needs_leave(true, None, Path::new("a.rs")));
        assert!(!open_in_files_needs_leave(false, None, Path::new("a.rs")));
    }

    #[test]
    fn tree_picks_empty_copy() {
        let (title, body) = tree_empty_copy();
        assert_eq!(tree_picks_empty_title(0), title);
        assert_eq!(tree_picks_empty_title(2), "2 files selected");
        assert_eq!(tree_picks_empty_body(0), body);
        assert_eq!(tree_picks_empty_body(2), "Select one file to open.");
    }

    #[test]
    fn tree_empty_copy_is_the_only_files_empty_sentence() {
        const TREE: &str = include_str!("files_tree.rs");
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        const MENU: &str = include_str!("../../../../app/window/changes_menu.rs");
        const HOST: &str = include_str!("../../../../app/window/mod.rs");
        let body = ["Choose a path in the ", "repository tree."].concat();
        assert_eq!(TREE.matches(body.as_str()).count(), 1);
        assert_eq!(EDITOR.matches(body.as_str()).count(), 0);
        assert_eq!(MENU.matches(body.as_str()).count(), 0);
        assert_eq!(HOST.matches(body.as_str()).count(), 0);
        assert_eq!(
            crate::window::WINDOW_ORACLE.matches(body.as_str()).count(),
            1
        );
        let owner = TREE.find("fn tree_empty_copy").expect("owner");
        let owner_body = &TREE[owner..owner + 240];
        assert!(owner_body.contains(body.as_str()));
        assert!(owner_body.contains("Select a file"));
        assert!(EDITOR.contains("tree_empty_copy()"));
        assert!(MENU.contains("tree_empty_copy()"));
        assert!(!TREE.contains("show_none(\"Select a file\""));
        let (title, owned) = tree_empty_copy();
        assert_eq!(title, "Select a file");
        assert_eq!(owned, body);
    }

    #[test]
    fn tab_switch_side_effects_have_one_helper() {
        const TREE: &str = include_str!("files_tree.rs");
        const FOLLOW: &str = include_str!("../../../../app/window/open_followup.rs");
        const PICKER: &str = include_str!("../../../../app/window/library_picker.rs");
        let show = TREE.find("pub(crate) fn show_repo_tab(").expect("show");
        let hold_name = ["fn hold_dirty_", "files_tab"].concat();
        let show_end = TREE[show..].find(&format!("\n{hold_name}")).expect("hold");
        let show_body = &TREE[show..show + show_end];
        assert!(show_body.contains("hold_dirty_files_tab("));
        assert!(!show_body.contains("ignore_tab.set(true)"));
        assert!(!show_body.contains("tab_files.set_active(true)"));
        assert_eq!(TREE.matches(hold_name.as_str()).count(), 1);
        let apply = TREE.find("fn show_repo_tab_apply_at").expect("apply");
        let apply_end = TREE[apply..]
            .find("\n/// Pull an outside save")
            .expect("next");
        let apply_body = &TREE[apply..apply + apply_end];
        assert_eq!(apply_body.matches("clear_version_chrome(").count(), 2);
        assert!(!apply_body.contains("set_versions_active(false)"));
        assert!(!apply_body.contains("version_bar.set_visible(false)"));
        assert!(!apply_body.contains("reset_diff_titles()"));
        let clear_name = ["fn clear_version_", "chrome"].concat();
        assert_eq!(TREE.matches(clear_name.as_str()).count(), 1);
        let helper = TREE.find(clear_name.as_str()).expect("clear");
        let helper_body = &TREE[helper..helper + 280];
        assert!(helper_body.contains("set_versions_active(false)"));
        assert!(helper_body.contains("version_bar.set_visible(false)"));
        assert!(helper_body.contains("reset_diff_titles()"));
        let commit = FOLLOW.find("fn show_commit_tab").expect("commit");
        let commit_end = FOLLOW[commit..]
            .find("\nfn run_open_followup")
            .expect("run");
        let commit_body = &FOLLOW[commit..commit + commit_end];
        assert!(commit_body.contains("close_github_catalog(reload)"));
        assert!(commit_body.contains("set_github_account_open(reload, false)"));
        assert!(
            commit_body.contains("show_repo_tab(reload, crate::workdir::RepoTab::Commits, true)")
        );
        let picker = PICKER
            .find("fn show_github_tab_for_commit")
            .expect("picker");
        let picker_end = PICKER[picker..]
            .find("\npub(crate) fn focus_commit_subject")
            .expect("focus");
        let picker_body = &PICKER[picker..picker + picker_end];
        assert!(picker_body.contains("show_commit_tab("));
        assert!(!picker_body.contains("close_github_catalog"));
        assert!(!picker_body.contains("set_github_account_open"));
        assert!(!picker_body.contains("show_repo_tab"));
    }

    #[test]
    fn rename_selects_the_basename_only() {
        assert_eq!(rename_basename_bounds("notes.txt", false), (0, 5));
        assert_eq!(rename_basename_bounds("archive.tar.gz", false), (0, 11));
        assert_eq!(rename_basename_bounds("README", false), (0, 6));
        assert_eq!(rename_basename_bounds("café.txt", false), (0, 4));
        assert_eq!(rename_basename_bounds(".gitignore", false), (0, 10));
        assert_eq!(rename_basename_bounds(".env.local", false), (0, 10));
        assert_eq!(rename_basename_bounds("notes.dir", true), (0, 9));
        assert_eq!(rename_basename_bounds("docs", true), (0, 4));
        assert_eq!(rename_basename_bounds("", false), (0, 0));
        let src = include_str!("files_tree.rs");
        let rename = src.find("fn prompt_tree_rename").expect("rename");
        let create = src.find("fn prompt_tree_create").expect("create");
        let rename_body = &src[rename..create];
        assert!(rename_body.contains("rename_basename_bounds"));
        assert!(rename_body.contains("focus_tree_name_entry"));
        assert!(rename_body.contains("connect_name_entry_activate"));
        assert!(rename_body.contains("\"rename\""));
        assert!(rename_body.contains("#[weak]"));
        assert!(!rename_body.contains("select_region(0, -1)"));
        assert!(src.contains("fn select_basename_after_focus"));
        let create_body = &src[create
            ..src
                .find("fn connect_name_entry_activate")
                .expect("activate")];
        assert!(create_body.contains("connect_name_entry_activate"));
        assert!(create_body.contains("\"create\""));
        assert!(create_body.contains("#[weak]"));
        let helper = src.find("struct BasenameFocusWatch").expect("watch");
        let helper_body = &src[helper..src.find("fn tree_delete_body").expect("delete")];
        assert!(helper_body.contains("downgrade()"));
        assert!(helper_body.contains("connect_enter"));
        assert!(helper_body.contains("entry.grab_focus()"));
        assert!(helper_body.contains("select_region"));
        assert!(helper_body.contains("remove_controller"));
        let sidebar = include_str!("../../../../app/window/sidebar.rs");
        let keys = sidebar.find("fn handle_sidebar_key").expect("keys");
        let keys_body = &sidebar[keys..];
        let yield_at = keys_body.find("sidebar_focus_yields").expect("yield");
        let terminal_at = keys_body.find("ToolsTerminalKey::Yield").expect("terminal");
        assert!(yield_at < terminal_at);
    }

    #[gtk::test]
    fn refocus_after_end_keeps_the_caret() {
        let _ = adw::init();
        let _permit = crate::test_support::window_permit();
        let entry = gtk::Entry::new();
        entry.set_text("notes.txt");
        let other = gtk::Button::with_label("Cancel");
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        row.append(&entry);
        row.append(&other);
        let window = gtk::Window::new();
        window.set_child(Some(&row));
        let window = crate::test_support::TestWindow::adopt(window);
        window.present();
        let mapped = entry.clone();
        crate::test_support::pump_until("rename entry is mapped", move || mapped.is_mapped());
        activate_test_window(&window);
        select_basename_after_focus(&entry, 0, 5);
        assert!(entry.grab_focus(), "entry takes focus");
        let selected = entry.clone();
        crate::test_support::pump_until("basename is selected", move || {
            selected.selection_bounds() == Some((0, 5))
        });
        crate::test_support::pump_for(400);
        let text = entry
            .delegate()
            .and_then(|widget| widget.downcast::<gtk::Text>().ok())
            .expect("entry text");
        let end = i32::try_from(entry.text().chars().count()).expect("len");
        text.emit_move_cursor(gtk::MovementStep::BufferEnds, 1, false);
        // Plain End drops the selection. The signal leaves the anchor, so
        // collapse it the way that key does.
        entry.select_region(end, end);
        assert_eq!(entry.position(), end);
        assert_eq!(entry.selection_bounds(), None);
        assert!(other.grab_focus(), "Cancel takes focus");
        crate::test_support::drain_pending();
        activate_test_window(&window);
        assert!(entry.grab_focus(), "entry is focused again");
        crate::test_support::pump_for(200);
        assert_eq!(entry.position(), end, "caret stays at the end");
        assert_eq!(entry.selection_bounds(), None);
    }

    /// BUG-22: the caret keeper listens to has-focus, which only changes in
    /// the active window. Refocus there, so GtkText's select-all is undone.
    fn activate_test_window(window: &gtk::Window) {
        window.present();
        let active = window.clone();
        crate::test_support::pump_until("test window is active", move || active.is_active());
    }

    #[gtk::test]
    fn refocus_after_another_window_was_active_keeps_the_caret() {
        let _ = adw::init();
        let _permit = crate::test_support::window_permit();
        let entry = gtk::Entry::new();
        entry.set_text("notes.txt");
        let other = gtk::Button::with_label("Cancel");
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        row.append(&entry);
        row.append(&other);
        let window = gtk::Window::new();
        window.set_child(Some(&row));
        let window = crate::test_support::TestWindow::adopt(window);
        window.present();
        let mapped = entry.clone();
        crate::test_support::pump_until("rename entry is mapped", move || mapped.is_mapped());
        activate_test_window(&window);
        select_basename_after_focus(&entry, 0, 5);
        assert!(entry.grab_focus(), "entry takes focus");
        let selected = entry.clone();
        crate::test_support::pump_until("basename is selected", move || {
            selected.selection_bounds() == Some((0, 5))
        });
        crate::test_support::pump_for(400);
        let end = i32::try_from(entry.text().chars().count()).expect("len");
        entry.select_region(end, end);
        assert!(other.grab_focus(), "Cancel takes focus");
        // Another window takes activation, as a closing or opening test
        // window can during a full run.
        let thief = crate::test_support::TestWindow::adopt(gtk::Window::new());
        thief.present();
        let stolen = thief.clone();
        crate::test_support::pump_until("other window is active", move || stolen.is_active());
        drop(thief);
        activate_test_window(&window);
        assert!(entry.grab_focus(), "entry is focused again");
        crate::test_support::pump_for(200);
        assert_eq!(entry.position(), end, "caret stays at the end");
        assert_eq!(entry.selection_bounds(), None, "refocus kept select-all");
    }

    #[test]
    fn tree_delete_body_omits_undone() {
        let one = tree_delete_body(1, "LICENSE");
        assert_eq!(one, "Delete LICENSE from the worktree?");
        assert!(!one.contains("cannot be undone"));
        let many = tree_delete_body(2, "LICENSE");
        assert_eq!(many, "Delete from worktree?");
        assert!(!many.contains("LICENSE"));
    }

    #[test]
    fn restore_file_version_copy() {
        assert_eq!(restore_file_version_heading(), "Copy to current file?");
        let named = restore_file_version_body(Some("abc1234"));
        assert_eq!(
            named,
            "The selected version (commit abc1234) will be copied into the existing file. Go to the GitHub tab to commit changes."
        );
        let generic = restore_file_version_body(None);
        assert_eq!(
            generic,
            "The selected version will be copied into the existing file. Go to the GitHub tab to commit changes."
        );
        assert_eq!(restore_file_version_body(Some("")), generic);
    }

    #[gtk::test]
    fn ignored_row_gets_the_class() {
        use gtk::prelude::WidgetExt;

        let name = gtk::Label::new(Some("debug"));
        sync_name_ignored(&name, true);
        assert!(name.has_css_class("files-ignored"));
        sync_name_ignored(&name, false);
        assert!(!name.has_css_class("files-ignored"));

        let src = include_str!("files_tree.rs");
        for fn_name in ["fn append_tree_row", "fn sync_tree_row_chrome"] {
            let start = src.find(fn_name).expect(fn_name);
            let rest = &src[start..];
            let end = rest[fn_name.len()..]
                .find("\nfn ")
                .or_else(|| rest[fn_name.len()..].find("\npub("))
                .map(|at| fn_name.len() + at)
                .unwrap_or(rest.len());
            let body = &rest[..end];
            assert!(
                body.contains("sync_name_ignored"),
                "{fn_name} must dim ignored names"
            );
            assert!(body.contains("is_dimmed"), "{fn_name}");
            assert!(!body.contains("loaded_ignored_paths"), "{fn_name}");
            assert!(!body.contains("load_status("), "{fn_name}");
            assert!(!body.contains("git2::"), "{fn_name}");
        }
        let css = include_str!("../../../../../data/theme-selector.css");
        let start = css
            .find("list.repo-tree .commit-file-name.files-ignored")
            .expect("ignored rule");
        let end = css[start..].find('}').expect("rule end") + start;
        let rule = &css[start..=end];
        assert!(rule.contains("opacity"));
        assert!(!rule.contains("color"));
    }

    #[test]
    fn ignore_rule_refresh_is_faster_than_other_saves() {
        use std::path::Path;
        use std::time::Duration;

        assert_eq!(
            files_disk_delay(Path::new(".gitignore")),
            Duration::from_millis(100)
        );
        assert_eq!(
            files_disk_delay(Path::new("nested/.gitignore")),
            Duration::from_millis(100)
        );
        assert_eq!(
            files_disk_delay(Path::new(".git/info/exclude")),
            Duration::from_millis(100)
        );
        assert_eq!(
            files_disk_delay(Path::new("info/exclude")),
            Duration::from_millis(100)
        );
        assert_eq!(
            files_disk_delay(Path::new("noise.txt")),
            Duration::from_millis(300)
        );
        assert_eq!(
            files_disk_delay(Path::new(".note.md.git-mgr-tmp-9")),
            Duration::from_millis(300)
        );
        assert!(files_event_path(Path::new(".note.md.git-mgr-tmp-9"), None).is_none());
        assert_eq!(
            files_event_path(
                Path::new(".note.md.git-mgr-tmp-9"),
                Some(Path::new("note.md"))
            )
            .as_deref(),
            Some(Path::new("note.md"))
        );
        assert_eq!(
            files_event_path(
                Path::new("note.md"),
                Some(Path::new(".note.md.git-mgr-tmp-9"))
            )
            .as_deref(),
            Some(Path::new("note.md"))
        );
        assert_eq!(
            files_disk_delay(Path::new("exclude")),
            Duration::from_millis(300)
        );
        assert_eq!(
            files_disk_delay(Path::new("docs/info/other")),
            Duration::from_millis(300)
        );
        assert_eq!(
            files_disk_delay(Path::new(".git/config")),
            Duration::from_millis(100)
        );
        assert_eq!(
            files_disk_delay(Path::new(".git/index")),
            Duration::from_millis(100)
        );
        assert_eq!(
            files_disk_delay(Path::new("config")),
            Duration::from_millis(300)
        );
        let separate = tempfile::tempdir().expect("separate git dir");
        let git_dir = separate.path().join("sep.git");
        let work = separate.path().join("work");
        std::fs::create_dir_all(&work).expect("work");
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.no_dotgit_dir(true);
        opts.workdir_path(&work);
        let repo = git2::Repository::init_opts(&git_dir, &opts).expect("separate init");
        let actual = repo.path().to_path_buf();
        assert_ne!(
            actual.file_name().and_then(|name| name.to_str()),
            Some(".git")
        );
        let dirs = OpenedGitDirs {
            git: actual.clone(),
            common: actual.clone(),
        };
        assert_eq!(
            files_disk_delay_at(&actual.join("config"), Some(&dirs)),
            Duration::from_millis(100)
        );
        assert_eq!(
            files_disk_delay_at(&actual.join("index"), Some(&dirs)),
            Duration::from_millis(100)
        );
        assert_eq!(
            files_disk_delay_at(&work.join("config"), Some(&dirs)),
            Duration::from_millis(300)
        );
        let common = separate.path().join("common.git");
        let split = OpenedGitDirs {
            git: actual.clone(),
            common: common.clone(),
        };
        assert_eq!(
            files_disk_delay_at(&common.join("config"), Some(&split)),
            Duration::from_millis(100)
        );
        assert_eq!(
            files_disk_delay_at(&common.join("index"), Some(&split)),
            Duration::from_millis(300)
        );
        assert_eq!(
            files_disk_delay_at(&actual.join("index"), Some(&split)),
            Duration::from_millis(100)
        );
        assert_eq!(
            files_disk_delay_at(&actual.join("config"), Some(&split)),
            Duration::from_millis(100)
        );
        assert_eq!(
            files_disk_delay(&actual.join("config")),
            Duration::from_millis(300)
        );
        drop(repo);
        let watch = include_str!("../../../../app/window/repo_watch.rs");
        assert!(watch.contains("commondir()"));
        assert!(watch.contains("IGNORE_RULE_REFRESH_MS: u64 = 100"));
        assert!(watch.contains("FILES_DISK_REFRESH_MS: u64 = 300"));
        assert!(watch.contains("fn schedule_local_refresh"));
        assert!(watch.contains("Duration::from_millis(300)"));
        assert!(!watch.contains("excludesFile"));
        let remote = include_str!("../../../../git/remote.rs");
        assert!(remote.contains(r#"["HEAD", "index", "packed-refs", "MERGE_HEAD", "refs"]"#));
    }

    fn pump_ms(ms: u64) {
        crate::test_support::pump_for(ms);
    }

    fn pump_until(why: &str, ready: impl FnMut() -> bool) {
        crate::test_support::pump_until(why, ready);
    }

    #[gtk::test]
    fn local_only_marks_follow_link_state_without_row_changes() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().unwrap();
        let repo = init_repo(&tmp.path().join("work"));
        commit_keep(&repo);
        let work = repo.workdir().unwrap().to_path_buf();
        std::fs::write(work.join("local.txt"), "local\n").unwrap();
        crate::worktree::clone_record::record_clone(
            &work,
            &crate::worktree::clone_record::CloneRecord {
                source: crate::github::GithubRepoRef {
                    owner: "acme".into(),
                    name: "app".into(),
                },
                about: None,
                stars: None,
            },
        )
        .unwrap();
        reload.opened_repo.replace(Some(work.clone()));
        apply_tree_rows(&reload);
        let row = (0..listbox_file_count(&reload.changes.files))
            .filter_map(|i| reload.changes.files.row_at_index(i as i32))
            .find(|row| change_row_path(row).as_deref() == Some("local.txt"))
            .unwrap();
        let name = tree_name_label(&row).unwrap();
        assert!(name.has_css_class("files-local-only"));
        crate::worktree::clone_record::detach_clone_source(&work).unwrap();
        apply_tree_rows(&reload);
        assert!(
            !name.has_css_class("files-local-only"),
            "Detach must remove Local only on the existing row"
        );
        crate::worktree::clone_record::restore_clone_source(&work).unwrap();
        apply_tree_rows(&reload);
        assert!(
            name.has_css_class("files-local-only"),
            "Restore must update the existing row"
        );
        let mark = tree_css_child(&row, "files-local-only-icon").unwrap();
        assert!(mark.property::<bool>("visible"));
        assert_eq!(mark.tooltip_text().as_deref(), Some("Local only"));
        assert!(!name.has_css_class("files-uncommitted"));
        let dot = tree_css_child(&row, "files-row-change-dot").unwrap();
        assert_eq!(dot.opacity(), 0.0);
    }

    fn listed_dim(reload: &HistoryReload, rel: &str) -> Option<bool> {
        let mut i = 0;
        while let Some(row) = reload.changes.files.row_at_index(i) {
            if change_row_path(&row).as_deref() == Some(rel) {
                return Some(
                    tree_name_label(&row).is_some_and(|name| name.has_css_class("files-ignored")),
                );
            }
            i += 1;
        }
        None
    }

    fn atomic_write(path: &std::path::Path, body: &str) {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .expect("file name");
        let tmp = path.with_file_name(format!(".{name}.gm-tmp"));
        std::fs::write(&tmp, body).expect("temp write");
        std::fs::rename(&tmp, path).expect("rename into place");
    }

    fn row_dimmed(reload: &HistoryReload, rel: &str) -> bool {
        listed_dim(reload, rel).unwrap_or_else(|| panic!("no Files row for {rel}"))
    }

    #[gtk::test]
    fn returning_to_a_repo_keeps_the_two_file_selection() {
        use std::path::Path;

        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo_a = init_repo(&tmp.path().join("a"));
        commit_keep(&repo_a);
        let work_a = repo_a.workdir().expect("work a").to_path_buf();
        drop(repo_a);
        std::fs::write(work_a.join("left.txt"), "left\n").expect("left");
        std::fs::write(work_a.join("right.txt"), "right\n").expect("right");
        let repo_b = init_repo(&tmp.path().join("b"));
        commit_keep(&repo_b);
        let work_b = repo_b.workdir().expect("work b").to_path_buf();
        drop(repo_b);

        load_history(&work_a, &reload);
        stop_status_poll(&reload);
        reload
            .changes
            .tree_picks
            .replace(vec![PathBuf::from("left.txt"), PathBuf::from("right.txt")]);
        reload
            .changes
            .tree_current
            .replace(Some(PathBuf::from("left.txt")));
        show_tree_picks_preview(&reload);
        assert!(
            reload.editor.compare_showing(),
            "the two files did not open side by side"
        );

        load_history(&work_b, &reload);
        stop_status_poll(&reload);
        load_history(&work_a, &reload);
        stop_status_poll(&reload);

        assert_eq!(
            reload.changes.tree_picks.borrow().as_slice(),
            &[Path::new("left.txt"), Path::new("right.txt")],
            "returning to the repository dropped the two-file selection"
        );
        assert!(
            reload.editor.compare_showing(),
            "returning to the repository closed the side-by-side view"
        );
    }

    #[gtk::test]
    fn returning_to_a_repo_keeps_both_files_scrolled() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo_a = init_repo(&tmp.path().join("a"));
        commit_keep(&repo_a);
        let work_a = repo_a.workdir().expect("work a").to_path_buf();
        drop(repo_a);
        let body = (1..=240)
            .map(|n| format!("line {n} of the side by side file\n"))
            .collect::<String>();
        std::fs::write(work_a.join("left.txt"), &body).expect("left");
        std::fs::write(work_a.join("right.txt"), body.replace("line", "right")).expect("right");
        let repo_b = init_repo(&tmp.path().join("b"));
        commit_keep(&repo_b);
        let work_b = repo_b.workdir().expect("work b").to_path_buf();
        drop(repo_b);

        load_history(&work_a, &reload);
        stop_status_poll(&reload);
        reload
            .changes
            .tree_picks
            .replace(vec![PathBuf::from("left.txt"), PathBuf::from("right.txt")]);
        reload
            .changes
            .tree_current
            .replace(Some(PathBuf::from("left.txt")));
        show_tree_picks_preview(&reload);
        assert!(
            reload.editor.compare_showing(),
            "the two files did not open side by side"
        );
        pump_until("both files can scroll", || {
            let (_, left_upper, left_page) = reload.editor.compare_editor_metrics(false);
            let (_, right_upper, right_page) = reload.editor.compare_editor_metrics(true);
            !reload.editor.compare_open_pending_for_test()
                && left_upper > left_page + 80.0
                && right_upper > right_page + 80.0
        });
        let (_, left_upper, left_page) = reload.editor.compare_editor_metrics(false);
        let left_max = (left_upper - left_page).max(0.0);
        reload
            .editor
            .set_compare_editor_value(false, (left_max * 0.35).clamp(40.0, left_max));
        let (_, right_upper, right_page) = reload.editor.compare_editor_metrics(true);
        let right_max = (right_upper - right_page).max(0.0);
        reload
            .editor
            .set_compare_editor_value(true, (right_max * 0.70).clamp(40.0, right_max));
        let (left_saved, left_upper, left_page) = reload.editor.compare_editor_metrics(false);
        let (right_saved, right_upper, right_page) = reload.editor.compare_editor_metrics(true);
        assert!(
            left_saved > 30.0 && right_saved > 30.0,
            "could not place the two files before leaving ({left_saved}, {right_saved})"
        );
        let left_place = crate::workdir::scroll_place(left_saved, left_upper, left_page);
        let right_place = crate::workdir::scroll_place(right_saved, right_upper, right_page);

        load_history(&work_b, &reload);
        stop_status_poll(&reload);
        load_history(&work_a, &reload);
        stop_status_poll(&reload);
        pump_until("both files laid out again", || {
            let (_, left_upper, left_page) = reload.editor.compare_editor_metrics(false);
            let (_, right_upper, right_page) = reload.editor.compare_editor_metrics(true);
            !reload.editor.compare_open_pending_for_test()
                && left_upper > left_page + 80.0
                && right_upper > right_page + 80.0
        });
        pump_ms(80);
        let (left_back, left_upper, left_page) = reload.editor.compare_editor_metrics(false);
        let (right_back, right_upper, right_page) = reload.editor.compare_editor_metrics(true);
        let left_target = crate::workdir::scroll_value(left_place, left_upper, left_page);
        let right_target = crate::workdir::scroll_value(right_place, right_upper, right_page);
        assert!(
            (left_back - left_target).abs() < 48.0,
            "left file scroll reset to {left_back} instead of {left_target}"
        );
        assert!(
            (right_back - right_target).abs() < 48.0,
            "right file scroll reset to {right_back} instead of {right_target}"
        );
    }

    fn init_repo(dir: &std::path::Path) -> git2::Repository {
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        let repo = git2::Repository::init_opts(dir, &opts).expect("init");
        let mut config = repo.config().expect("config");
        config.set_str("user.name", "Tester").expect("name");
        config
            .set_str("user.email", "tester@example.com")
            .expect("email");
        let _ = config.set_bool("core.autocrlf", false);
        let excludes = dir.with_extension("excludes");
        std::fs::write(&excludes, b"").expect("excludes");
        config
            .set_str(
                "core.excludesFile",
                excludes.to_str().expect("excludes path"),
            )
            .expect("excludes");
        std::fs::create_dir_all(repo.path().join("info")).expect("info dir");
        repo
    }

    fn commit_keep(repo: &git2::Repository) {
        let work = repo.workdir().expect("worktree");
        std::fs::write(work.join("keep.txt"), "keep\n").expect("keep");
        let mut index = repo.index().expect("index");
        index
            .add_path(std::path::Path::new("keep.txt"))
            .expect("add");
        index.write().expect("index write");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = git2::Signature::now("Tester", "tester@example.com").expect("sig");
        repo.commit(Some("HEAD"), &sig, &sig, "keep", &tree, &[])
            .expect("commit");
    }

    /// Stops the Files refresh path log even when an assert fails first.
    struct StopPathLog;

    impl Drop for StopPathLog {
        fn drop(&mut self) {
            set_record_files_disk_paths(false);
        }
    }

    fn pump_watch(why: &str, ready: impl FnMut() -> bool) {
        let label = why.to_string();
        crate::test_support::pump_until_for(
            move || format!("{label}; count {}", files_disk_refresh_count()),
            10_000,
            ready,
        );
    }

    /// Wait until a burst has refreshed, then until nothing new arrives for
    /// about half a second. One to four refreshes count as merged.
    fn assert_writes_merged() {
        crate::test_support::pump_until_for(
            || format!("refreshes started; count {}", files_disk_refresh_count()),
            10_000,
            || files_disk_refresh_count() >= 1,
        );
        let seen = std::cell::Cell::new(files_disk_refresh_count());
        let since = std::cell::Cell::new(Instant::now());
        crate::test_support::pump_until_for(
            || {
                format!(
                    "20 writes gave {} refreshes; want them merged",
                    files_disk_refresh_count()
                )
            },
            10_000,
            || {
                let count = files_disk_refresh_count();
                if count != seen.get() {
                    seen.set(count);
                    since.set(Instant::now());
                    return false;
                }
                since.get().elapsed() >= Duration::from_millis(500)
            },
        );
        let count = files_disk_refresh_count();
        assert!(
            (1..=4).contains(&count),
            "20 writes gave {count} refreshes; want them merged"
        );
    }

    fn app_window(reload: &HistoryReload) -> adw::ApplicationWindow {
        reload
            .overlay
            .root()
            .expect("root")
            .downcast::<adw::ApplicationWindow>()
            .expect("application window")
    }

    fn focus_is_tree_row(window: &adw::ApplicationWindow) -> bool {
        let mut current = gtk::prelude::RootExt::focus(window);
        while let Some(widget) = current {
            if widget.downcast_ref::<gtk::ListBoxRow>().is_some() {
                return true;
            }
            current = widget.parent();
        }
        false
    }

    fn focused_entry(window: &adw::ApplicationWindow) -> Option<gtk::Entry> {
        let mut current = gtk::prelude::RootExt::focus(window);
        while let Some(widget) = current {
            if let Ok(entry) = widget.clone().downcast::<gtk::Entry>() {
                return Some(entry);
            }
            current = widget.parent();
        }
        None
    }

    fn alert_headings(root: &gtk::Widget) -> Vec<String> {
        let mut out = Vec::new();
        fn walk(widget: &gtk::Widget, out: &mut Vec<String>) {
            if let Some(dialog) = widget.downcast_ref::<adw::AlertDialog>() {
                if dialog.is_visible() {
                    out.push(dialog.heading().unwrap_or_default().to_string());
                }
            }
            let mut child = widget.first_child();
            while let Some(node) = child {
                walk(&node, out);
                child = node.next_sibling();
            }
        }
        walk(root, &mut out);
        out
    }

    fn click_dialog_button(root: &gtk::Widget, heading: &str, label: &str) -> bool {
        fn buttons(widget: &gtk::Widget, label: &str) -> bool {
            if let Some(button) = widget.downcast_ref::<gtk::Button>() {
                if button.is_visible() && button.label().as_deref() == Some(label) {
                    button.emit_clicked();
                    return true;
                }
            }
            let mut child = widget.first_child();
            while let Some(node) = child {
                if buttons(&node, label) {
                    return true;
                }
                child = node.next_sibling();
            }
            false
        }
        fn dialogs(widget: &gtk::Widget, heading: &str, label: &str) -> bool {
            if let Some(dialog) = widget.downcast_ref::<adw::AlertDialog>() {
                if dialog.is_visible() && dialog.heading().as_deref() == Some(heading) {
                    return buttons(dialog.upcast_ref(), label);
                }
            }
            let mut child = widget.first_child();
            while let Some(node) = child {
                if dialogs(&node, heading, label) {
                    return true;
                }
                child = node.next_sibling();
            }
            false
        }
        dialogs(root, heading, label)
    }

    /// A proceeded key reaches the entry. Printable text replaces the selection.
    fn type_over_selection(entry: &gtk::Entry, ch: char) {
        let mut chars: Vec<char> = entry.text().chars().collect();
        let len = i32::try_from(chars.len()).unwrap_or(i32::MAX);
        let (start, end) = entry.selection_bounds().unwrap_or_else(|| {
            let pos = entry.position();
            let pos = if pos < 0 { len } else { pos };
            (pos, pos)
        });
        let start = if start < 0 { len } else { start };
        let end = if end < 0 { len } else { end };
        let lo = usize::try_from(start.min(end).max(0)).unwrap_or(0);
        let hi = usize::try_from(start.max(end).max(0)).unwrap_or(chars.len());
        let hi = hi.min(chars.len());
        let lo = lo.min(hi);
        chars.drain(lo..hi);
        chars.insert(lo, ch);
        entry.set_text(&chars.into_iter().collect::<String>());
        entry.set_position(i32::try_from(lo).unwrap_or(0).saturating_add(1));
    }

    #[gtk::test]
    fn f2_rename_selects_the_basename_and_keeps_typing() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo = init_repo(tmp.path());
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        std::fs::write(work.join("notes.txt"), "notes\n").expect("notes");
        std::fs::create_dir(work.join("notes.dir")).expect("dir");
        std::fs::write(work.join("notes.dir").join("inside.txt"), "in\n").expect("inside");
        drop(repo);
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        refresh_changes(&reload);
        pump_watch("notes.txt is listed", || {
            listed_dim(&reload, "notes.txt").is_some()
        });
        assert!(
            crate::window::sidebar::tree_files_active(&reload),
            "F2 rename runs on the Files tab"
        );
        let window = app_window(&reload);
        window.present();
        activate_test_window(window.upcast_ref());
        select_tree_path(&reload, Path::new("notes.txt"), false);
        let win = window.clone();
        let files = reload.clone();
        pump_until("the file row has the keyboard", || {
            focus_files_tree(&files);
            focus_is_tree_row(&win)
        });
        let opened = crate::window::sidebar::handle_sidebar_key(
            &window,
            &reload,
            gtk::gdk::Key::F2,
            gtk::gdk::ModifierType::empty(),
        );
        assert_eq!(opened, glib::Propagation::Stop);
        let win = window.clone();
        pump_until("F2 focuses the name and selects the basename", || {
            focused_entry(&win).is_some_and(|entry| {
                entry.text().as_str() == "notes.txt" && entry.selection_bounds() == Some((0, 5))
            })
        });
        let entry = focused_entry(&window).expect("rename entry");
        // Select-on-focus selects the whole name for a moment. Wait until
        // the basename has held, instead of looking once after a fixed delay.
        let watched = entry.clone();
        let quiet_since = std::cell::Cell::new(None);
        pump_until("the basename stays selected", || {
            if watched.selection_bounds() == Some((0, 5)) {
                let start = quiet_since.get().unwrap_or_else(|| {
                    let now = std::time::Instant::now();
                    quiet_since.set(Some(now));
                    now
                });
                start.elapsed() >= std::time::Duration::from_millis(80)
            } else {
                quiet_since.set(None);
                false
            }
        });
        assert!(crate::window::sidebar::sidebar_focus_yields(
            entry.upcast_ref()
        ));
        let letter = crate::window::sidebar::handle_sidebar_key(
            &window,
            &reload,
            gtk::gdk::Key::a,
            gtk::gdk::ModifierType::empty(),
        );
        assert_eq!(letter, glib::Propagation::Proceed);
        type_over_selection(&entry, 'a');
        assert_eq!(entry.text().as_str(), "a.txt");
        let delete = crate::window::sidebar::handle_sidebar_key(
            &window,
            &reload,
            gtk::gdk::Key::Delete,
            gtk::gdk::ModifierType::empty(),
        );
        assert_eq!(delete, glib::Propagation::Proceed);
        pump_ms(50);
        let headings = alert_headings(window.upcast_ref());
        assert!(
            !headings.iter().any(|heading| heading == "Delete"),
            "Delete must not open the delete dialog: {headings:?}"
        );
        assert!(work.join("notes.txt").is_file(), "the file stays");
        entry.set_text("renamed.txt");
        entry.set_position(-1);
        let ret = crate::window::sidebar::handle_sidebar_key(
            &window,
            &reload,
            gtk::gdk::Key::Return,
            gtk::gdk::ModifierType::empty(),
        );
        assert_eq!(ret, glib::Propagation::Proceed);
        entry.emit_activate();
        assert!(work.join("renamed.txt").is_file(), "Enter renames");
        assert!(!work.join("notes.txt").exists());
        pump_watch("notes.dir is listed", || {
            listed_dim(&reload, "notes.dir").is_some()
        });
        select_tree_path(&reload, Path::new("notes.dir"), false);
        let win = window.clone();
        let files = reload.clone();
        pump_until("the folder row has the keyboard", || {
            focus_files_tree(&files);
            focus_is_tree_row(&win)
        });
        let folder = crate::window::sidebar::handle_sidebar_key(
            &window,
            &reload,
            gtk::gdk::Key::F2,
            gtk::gdk::ModifierType::empty(),
        );
        assert_eq!(folder, glib::Propagation::Stop);
        let win = window.clone();
        pump_until("a folder selects the whole name", || {
            focused_entry(&win).is_some_and(|entry| {
                entry.text().as_str() == "notes.dir" && entry.selection_bounds() == Some((0, 9))
            })
        });
        assert!(
            click_dialog_button(window.upcast_ref(), "Rename", "Cancel"),
            "cancel the folder rename"
        );
        prompt_tree_create(&reload, false);
        let win = window.clone();
        pump_until("new file focuses an empty name", || {
            focused_entry(&win).is_some_and(|entry| entry.text().is_empty())
        });
        let entry = focused_entry(&window).expect("new file entry");
        entry.set_text("made.txt");
        entry.emit_activate();
        assert!(
            work.join("notes.dir").join("made.txt").is_file(),
            "Enter creates"
        );
    }

    #[gtk::test]
    fn ignore_rules_dim_rows_after_a_short_refresh() {
        use std::path::{Path, PathBuf};

        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        std::fs::write(work.join("noise.txt"), "noise\n").expect("noise");
        std::fs::create_dir(work.join("nested")).expect("nested");
        std::fs::write(work.join("nested").join("secret.txt"), "secret\n").expect("secret");
        drop(repo);

        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        refresh_changes(&reload);
        pump_watch("noise.txt is listed", || {
            listed_dim(&reload, "noise.txt").is_some()
        });
        pump_ms(400);
        reset_files_disk_refresh_count(&reload);
        assert!(!row_dimmed(&reload, "noise.txt"));
        reload
            .changes
            .expanded
            .borrow_mut()
            .insert(PathBuf::from("nested"));
        refresh_tree(&reload);
        for i in 0..20 {
            atomic_write(&work.join("nested").join(".gitignore"), &format!("# {i}\n"));
        }
        assert_eq!(files_disk_refresh_count(), 0);
        assert_writes_merged();
        reset_files_disk_refresh_count(&reload);
        atomic_write(&work.join("note.txt"), "note\n");
        pump_ms(100);
        assert_eq!(files_disk_refresh_count(), 0);
        pump_watch("the note.txt refresh runs", || {
            files_disk_refresh_count() >= 1
        });
        assert_eq!(files_disk_refresh_count(), 1);

        atomic_write(&work.join(".gitignore"), "noise.txt\n");
        pump_watch("noise.txt is dimmed after .gitignore", || {
            listed_dim(&reload, "noise.txt") == Some(true) && files_disk_refresh_count() >= 1
        });

        reset_files_disk_refresh_count(&reload);
        atomic_write(&work.join(".gitignore"), "# none\n");
        pump_watch("noise.txt is shown again", || {
            listed_dim(&reload, "noise.txt") == Some(false)
        });

        reload
            .changes
            .expanded
            .borrow_mut()
            .insert(PathBuf::from("nested"));
        refresh_tree(&reload);
        assert!(!row_dimmed(&reload, "nested/secret.txt"));
        reset_files_disk_refresh_count(&reload);
        atomic_write(&work.join("nested").join(".gitignore"), "secret.txt\n");
        pump_watch("nested/secret.txt is dimmed", || {
            listed_dim(&reload, "nested/secret.txt") == Some(true)
        });

        reset_files_disk_refresh_count(&reload);
        for i in 0..20 {
            atomic_write(&work.join(".gitignore"), &format!("noise.txt\n# {i}\n"));
        }
        pump_ms(80);
        assert_eq!(files_disk_refresh_count(), 0);
        assert_writes_merged();
        assert_eq!(listed_dim(&reload, "noise.txt"), Some(true));

        reset_files_disk_refresh_count(&reload);
        atomic_write(&work.join(".gitignore"), "# none\n");
        pump_watch("noise.txt is shown before the global file", || {
            listed_dim(&reload, "noise.txt") == Some(false)
        });
        let excludes = main.with_extension("excludes");
        reset_files_disk_refresh_count(&reload);
        atomic_write(&excludes, "noise.txt\n");
        pump_watch("the global excludes file dims noise.txt", || {
            listed_dim(&reload, "noise.txt") == Some(true) && files_disk_refresh_count() >= 1
        });
        reset_files_disk_refresh_count(&reload);
        atomic_write(&excludes, "# none\n");
        pump_watch("the global excludes file shows noise.txt", || {
            listed_dim(&reload, "noise.txt") == Some(false)
        });

        std::fs::write(work.join("Case.txt"), "case\n").expect("case file");
        pump_watch("Case.txt is listed", || {
            listed_dim(&reload, "Case.txt").is_some()
        });
        reset_files_disk_refresh_count(&reload);
        atomic_write(&work.join(".gitignore"), "case.txt\n");
        pump_watch("Case.txt stays shown while ignorecase is off", || {
            listed_dim(&reload, "Case.txt") == Some(false) && files_disk_refresh_count() >= 1
        });
        reset_files_disk_refresh_count(&reload);
        {
            let repo = git::open_repository(&work).expect("repo");
            repo.config()
                .expect("config")
                .set_bool("core.ignorecase", true)
                .expect("ignorecase");
        }
        pump_watch("git config dims Case.txt", || {
            listed_dim(&reload, "Case.txt") == Some(true) && files_disk_refresh_count() >= 1
        });
        {
            let repo = git::open_repository(&work).expect("repo");
            repo.config()
                .expect("config")
                .set_bool("core.ignorecase", false)
                .expect("ignorecase");
        }
        pump_watch("git config shows Case.txt again", || {
            listed_dim(&reload, "Case.txt") == Some(false)
        });

        std::fs::create_dir(work.join("logs")).expect("logs");
        std::fs::write(work.join("logs").join("keep.txt"), "keep\n").expect("keep");
        std::fs::write(work.join("logs").join("out.txt"), "out\n").expect("out");
        reset_files_disk_refresh_count(&reload);
        atomic_write(&work.join(".gitignore"), "logs/\n");
        pump_watch("logs is dimmed", || {
            listed_dim(&reload, "logs") == Some(true)
        });
        reload
            .changes
            .expanded
            .borrow_mut()
            .insert(PathBuf::from("logs"));
        refresh_tree(&reload);
        assert!(row_dimmed(&reload, "logs/keep.txt"));
        assert!(row_dimmed(&reload, "logs/out.txt"));
        reset_files_disk_refresh_count(&reload);
        {
            let repo = git::open_repository(&work).expect("repo");
            let mut index = repo.index().expect("index");
            index.add_path(Path::new("logs/keep.txt")).expect("stage");
            index.write().expect("index write");
        }
        pump_watch("staging undims logs", || {
            listed_dim(&reload, "logs") == Some(false)
                && listed_dim(&reload, "logs/keep.txt") == Some(false)
                && listed_dim(&reload, "logs/out.txt") == Some(true)
        });

        let linked = tmp.path().join("linked");
        {
            let repo = git::open_repository(&work).expect("reopen");
            let head = repo.head().expect("head").peel_to_commit().expect("tip");
            let branch = repo.branch("linked", &head, false).expect("branch");
            let mut opts = git2::WorktreeAddOptions::new();
            opts.reference(Some(branch.get()));
            repo.worktree("linked", &linked, Some(&opts))
                .expect("linked worktree");
        }
        std::fs::write(linked.join("secret.txt"), "secret\n").expect("linked file");
        load_history(&linked, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        refresh_changes(&reload);
        pump_watch("the linked secret.txt is listed", || {
            listed_dim(&reload, "secret.txt").is_some()
        });
        reset_files_disk_refresh_count(&reload);
        assert!(!row_dimmed(&reload, "secret.txt"));
        let info = git::open_repository(&linked)
            .expect("linked repo")
            .commondir()
            .join("info");
        assert!(info.is_dir());
        atomic_write(&info.join("exclude"), "secret.txt\n");
        pump_watch("the linked secret.txt is dimmed", || {
            listed_dim(&reload, "secret.txt") == Some(true) && files_disk_refresh_count() >= 1
        });

        reset_files_disk_refresh_count(&reload);
        atomic_write(&info.join("exclude"), "# none\n");
        pump_watch("the linked secret.txt is shown again", || {
            listed_dim(&reload, "secret.txt") == Some(false)
        });
    }

    #[gtk::test]
    fn info_exclude_dims_from_the_live_watch() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        std::fs::write(work.join("noise.txt"), "noise\n").expect("noise");
        let exclude = repo.path().join("info").join("exclude");
        drop(repo);
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        refresh_changes(&reload);
        pump_until("noise.txt is listed", || {
            listed_dim(&reload, "noise.txt").is_some()
        });
        assert!(!row_dimmed(&reload, "noise.txt"));
        reset_files_disk_refresh_count(&reload);
        atomic_write(&exclude, "noise.txt\n");
        pump_until("info/exclude dims noise.txt", || {
            listed_dim(&reload, "noise.txt") == Some(true) && files_disk_refresh_count() >= 1
        });
        reset_files_disk_refresh_count(&reload);
        atomic_write(&exclude, "# none\n");
        pump_until("info/exclude shows noise.txt", || {
            listed_dim(&reload, "noise.txt") == Some(false)
        });
    }

    #[gtk::test]
    fn nested_gitignore_and_stage_both_apply_in_one_delay() {
        use std::path::{Path, PathBuf};

        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        std::fs::write(work.join(".gitignore"), "logs/\n").expect("gitignore");
        std::fs::create_dir(work.join("logs")).expect("logs");
        std::fs::write(work.join("logs").join("keep.txt"), "keep\n").expect("keep");
        std::fs::write(work.join("logs").join("out.txt"), "out\n").expect("out");
        std::fs::create_dir(work.join("nested")).expect("nested");
        std::fs::write(work.join("nested").join("secret.txt"), "secret\n").expect("secret");
        drop(repo);
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        refresh_changes(&reload);
        reload
            .changes
            .expanded
            .borrow_mut()
            .insert(PathBuf::from("logs"));
        reload
            .changes
            .expanded
            .borrow_mut()
            .insert(PathBuf::from("nested"));
        refresh_tree(&reload);
        pump_until("logs and secret.txt are listed", || {
            listed_dim(&reload, "logs").is_some()
                && listed_dim(&reload, "nested/secret.txt").is_some()
        });
        assert!(row_dimmed(&reload, "logs"));
        assert!(!row_dimmed(&reload, "nested/secret.txt"));
        pump_ms(400);
        reset_files_disk_refresh_count(&reload);
        atomic_write(&work.join("nested").join(".gitignore"), "secret.txt\n");
        {
            let repo = git::open_repository(&work).expect("repo");
            let mut index = repo.index().expect("index");
            index.add_path(Path::new("logs/keep.txt")).expect("stage");
            index.write().expect("index write");
        }
        pump_until("the gitignore and the stage both apply", || {
            listed_dim(&reload, "nested/secret.txt") == Some(true)
                && listed_dim(&reload, "logs") == Some(false)
                && listed_dim(&reload, "logs/keep.txt") == Some(false)
                && listed_dim(&reload, "logs/out.txt") == Some(true)
        });
    }

    #[gtk::test]
    fn moved_excludes_file_still_dims_after_the_watch_moves() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        std::fs::write(work.join("noise.txt"), "noise\n").expect("noise");
        let other = tmp.path().join("other-dir");
        std::fs::create_dir(&other).expect("other");
        let excludes = other.join("ignore");
        std::fs::write(&excludes, "# none\n").expect("new excludes");
        drop(repo);
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        refresh_changes(&reload);
        pump_until("noise.txt is listed", || {
            listed_dim(&reload, "noise.txt").is_some()
        });
        pump_ms(400);
        assert!(!row_dimmed(&reload, "noise.txt"));
        reset_files_disk_refresh_count(&reload);
        {
            let repo = git::open_repository(&work).expect("repo");
            repo.config()
                .expect("config")
                .set_str(
                    "core.excludesFile",
                    excludes.to_str().expect("excludes path"),
                )
                .expect("move excludes");
        }
        pump_until(
            "the config change settled and noise.txt stays shown",
            || files_disk_refresh_count() >= 1 && listed_dim(&reload, "noise.txt") == Some(false),
        );
        reset_files_disk_refresh_count(&reload);
        atomic_write(&excludes, "noise.txt\n");
        pump_until("the moved excludes file dims noise.txt", || {
            listed_dim(&reload, "noise.txt") == Some(true) && files_disk_refresh_count() >= 1
        });
    }

    #[gtk::test]
    fn separate_git_dir_stage_undims_the_folder() {
        use std::path::{Path, PathBuf};

        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let git_dir = tmp.path().join("sep.git");
        let work = tmp.path().join("work");
        std::fs::create_dir_all(&work).expect("work");
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        opts.no_dotgit_dir(true);
        opts.workdir_path(&work);
        let repo = git2::Repository::init_opts(&git_dir, &opts).expect("separate init");
        let mut config = repo.config().expect("config");
        config.set_str("user.name", "Tester").expect("name");
        config
            .set_str("user.email", "tester@example.com")
            .expect("email");
        let _ = config.set_bool("core.autocrlf", false);
        let excludes = tmp.path().join("sep.excludes");
        std::fs::write(&excludes, b"").expect("excludes");
        config
            .set_str(
                "core.excludesFile",
                excludes.to_str().expect("excludes path"),
            )
            .expect("excludes");
        drop(config);
        std::fs::create_dir_all(repo.path().join("info")).expect("info");
        assert_ne!(
            repo.path().file_name().and_then(|name| name.to_str()),
            Some(".git")
        );
        let work = repo.workdir().expect("work").to_path_buf();
        std::fs::write(work.join("keep.txt"), "keep\n").expect("keep");
        std::fs::write(work.join(".gitignore"), "logs/\n").expect("gitignore");
        std::fs::create_dir(work.join("logs")).expect("logs");
        std::fs::write(work.join("logs").join("keep.txt"), "keep\n").expect("log keep");
        std::fs::write(work.join("logs").join("out.txt"), "out\n").expect("log out");
        let mut index = repo.index().expect("index");
        index.add_path(Path::new("keep.txt")).expect("add keep");
        index.write().expect("index write");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = git2::Signature::now("Tester", "tester@example.com").expect("sig");
        repo.commit(Some("HEAD"), &sig, &sig, "keep", &tree, &[])
            .expect("commit");
        drop(index);
        drop(tree);
        drop(repo);
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        refresh_changes(&reload);
        reload
            .changes
            .expanded
            .borrow_mut()
            .insert(PathBuf::from("logs"));
        refresh_tree(&reload);
        pump_until("logs is listed", || listed_dim(&reload, "logs").is_some());
        assert!(row_dimmed(&reload, "logs"));
        {
            let repo = git::open_repository(&work).expect("repo");
            let mut index = repo.index().expect("index");
            index.add_path(Path::new("logs/keep.txt")).expect("stage");
            index.write().expect("index write");
        }
        pump_until("staging in the separate git dir undims logs", || {
            listed_dim(&reload, "logs") == Some(false)
                && listed_dim(&reload, "logs/keep.txt") == Some(false)
                && listed_dim(&reload, "logs/out.txt") == Some(true)
        });
    }

    fn commit_rels(repo: &git2::Repository, rels: &[&std::path::Path]) {
        let mut index = repo.index().expect("index");
        for rel in rels {
            index.add_path(rel).expect("add");
        }
        index.write().expect("index write");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = git2::Signature::now("Tester", "tester@example.com").expect("sig");
        repo.commit(Some("HEAD"), &sig, &sig, "track", &tree, &[])
            .expect("commit");
    }

    #[gtk::test]
    fn tracked_folders_dim_before_status_and_after_reset() {
        use std::path::PathBuf;

        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        let work = repo.workdir().expect("work").to_path_buf();
        let excludes = main.with_extension("excludes");
        std::fs::write(&excludes, "*.log\n").expect("global");
        std::fs::write(
            work.join(".gitignore"),
            "build/\n.hidden/\n.git-mgr/\n*.svg\n",
        )
        .expect("gitignore");
        std::fs::create_dir_all(work.join("build")).expect("build");
        std::fs::write(work.join("build").join("keep.txt"), "keep\n").expect("keep");
        std::fs::write(work.join("build").join("out"), "out\n").expect("out");
        std::fs::create_dir_all(work.join(".hidden")).expect("hidden");
        std::fs::write(work.join(".hidden").join("keep.txt"), "keep\n").expect("dot");
        std::fs::write(work.join(".hidden").join("out"), "out\n").expect("dot out");
        std::fs::write(work.join("notes.log"), "notes\n").expect("notes");
        std::fs::write(work.join("other.log"), "other\n").expect("other");
        std::fs::write(work.join("pic.svg"), "<svg/>\n").expect("svg");
        std::fs::create_dir_all(work.join(".git-mgr").join("data")).expect("mgr");
        std::fs::write(
            work.join(".git-mgr").join("data").join("icon.svg"),
            "<svg/>\n",
        )
        .expect("icon");
        commit_rels(
            &repo,
            &[
                Path::new("build/keep.txt"),
                Path::new(".hidden/keep.txt"),
                Path::new("notes.log"),
            ],
        );
        drop(repo);

        *reload.opened_repo.borrow_mut() = Some(work.clone());
        assert!(reload.changes.last.borrow().is_none());
        reset_repo_view(&reload);
        assert!(reload.changes.last.borrow().is_none());
        let set = reload.ignore_set.borrow().clone().expect("ignore set");
        let gen = set.gen;
        assert!(!set.is_dimmed("build", true));
        assert!(set.is_dimmed("build/out", false));
        assert!(!set.is_dimmed(".hidden", true));
        assert!(!set.is_dimmed(".git-mgr/data/icon.svg", false));
        drop(set);

        for dir in ["build", ".hidden", ".git-mgr", ".git-mgr/data"] {
            reload
                .changes
                .expanded
                .borrow_mut()
                .insert(PathBuf::from(dir));
        }
        refresh_tree(&reload);
        assert!(reload.changes.last.borrow().is_none());
        assert!(!row_dimmed(&reload, "build"));
        assert!(!row_dimmed(&reload, "build/keep.txt"));
        assert!(row_dimmed(&reload, "build/out"));
        assert!(!row_dimmed(&reload, ".hidden"));
        assert!(!row_dimmed(&reload, ".hidden/keep.txt"));
        assert!(row_dimmed(&reload, ".hidden/out"));
        assert!(!row_dimmed(&reload, ".git-mgr"));
        assert!(!row_dimmed(&reload, ".git-mgr/data/icon.svg"));
        assert!(row_dimmed(&reload, "pic.svg"));
        assert!(!row_dimmed(&reload, "notes.log"));
        assert!(row_dimmed(&reload, "other.log"));

        atomic_write(&work.join(".gitignore"), "# none\n");
        atomic_write(&excludes, "# none\n");
        reset_repo_view(&reload);
        assert!(reload.changes.last.borrow().is_none());
        let set = reload.ignore_set.borrow().clone().expect("rebuilt set");
        assert!(set.gen > gen);
        assert!(!set.is_dimmed("build/out", false));
        assert!(!set.is_dimmed("other.log", false));
        assert!(!set.is_dimmed("pic.svg", false));
        drop(set);
        for dir in ["build", ".hidden", ".git-mgr", ".git-mgr/data"] {
            reload
                .changes
                .expanded
                .borrow_mut()
                .insert(PathBuf::from(dir));
        }
        refresh_tree(&reload);
        assert!(!row_dimmed(&reload, "build"));
        assert!(!row_dimmed(&reload, "build/out"));
        assert!(!row_dimmed(&reload, ".hidden/out"));
        assert!(!row_dimmed(&reload, "pic.svg"));
        assert!(!row_dimmed(&reload, "other.log"));
        assert!(!row_dimmed(&reload, ".git-mgr/data/icon.svg"));
        assert!(reload.changes.last.borrow().is_none());
    }

    #[gtk::test]
    fn deleting_repo_icon_restores_the_colour_logo() {
        use crate::identity::APP_ICON;

        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        let icon = work.join(".git-mgr").join("data").join("icon.svg");
        std::fs::create_dir_all(icon.parent().expect("data")).expect("data");
        std::fs::write(
            &icon,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="rgb(226,27,36)"/></svg>"#,
        )
        .expect("icon");
        std::fs::write(work.join(".git-mgr").join("data").join("other.txt"), "x\n").expect("other");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        refresh_cloned_repo_icon(&reload, &work);
        assert!(
            reload.github_home.account_logo.paintable().is_some(),
            "a valid icon.svg paints onto the logo"
        );
        workdir::delete_path(&work, Path::new(".git-mgr/data/icon.svg")).expect("delete icon");
        pump_until("the colour app logo returns", || {
            reload.github_home.account_logo.paintable().is_none()
                && reload.github_home.account_logo.icon_name().as_deref() == Some(APP_ICON)
        });
        assert!(!APP_ICON.ends_with("-symbolic"));
        assert!(!icon.exists());
        assert!(work.join(".git-mgr").join("data").is_dir());
    }

    #[gtk::test]
    fn linked_worktree_shared_ignorecase_dims_the_row() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let linked = tmp.path().join("linked");
        {
            let repo = init_repo(&main);
            commit_keep(&repo);
            let head = repo.head().expect("head").peel_to_commit().expect("tip");
            let branch = repo.branch("linked", &head, false).expect("branch");
            let mut opts = git2::WorktreeAddOptions::new();
            opts.reference(Some(branch.get()));
            repo.worktree("linked", &linked, Some(&opts))
                .expect("linked worktree");
        }
        std::fs::write(linked.join("Case.txt"), "case\n").expect("case file");
        std::fs::write(linked.join(".gitignore"), "case.txt\n").expect("gitignore");
        load_history(&linked, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        refresh_changes(&reload);
        pump_until("Case.txt is listed", || {
            listed_dim(&reload, "Case.txt").is_some()
        });
        pump_until("the excludes lookup has settled", || {
            git_excludes_lookup_settled(&reload)
        });
        assert!(!row_dimmed(&reload, "Case.txt"));
        reset_files_disk_refresh_count(&reload);
        {
            let repo = git::open_repository(&linked).expect("linked repo");
            let common = repo.commondir().to_path_buf();
            let git_dir = repo.path().to_path_buf();
            assert_ne!(common, git_dir);
            repo.config()
                .expect("config")
                .set_bool("core.ignorecase", true)
                .expect("ignorecase");
        }
        pump_until("shared config dims Case.txt", || {
            listed_dim(&reload, "Case.txt") == Some(true) && files_disk_refresh_count() >= 1
        });
    }

    fn write_fake_git(dir: &Path, name: &str, script: &str) {
        let git_bin = dir.join(name);
        std::fs::write(&git_bin, script).expect("fake git");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&git_bin).expect("meta").permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&git_bin, perms).expect("chmod");
        }
    }

    #[gtk::test]
    #[cfg(unix)]
    fn slow_git_is_ignored_and_libgit2_rules_stay() {
        slow_git_is_ignored_and_libgit2_rules_stay_with(
            "git",
            "#!/bin/sh\nexec /bin/sleep 30\n",
            false,
        );
    }

    #[gtk::test]
    #[cfg(windows)]
    fn slow_git_is_ignored_and_libgit2_rules_stay() {
        slow_git_is_ignored_and_libgit2_rules_stay_with(
            "git.cmd",
            "@echo off\r\nping -n 31 127.0.0.1 >nul\r\n",
            true,
        );
    }

    fn slow_git_is_ignored_and_libgit2_rules_stay_with(name: &str, script: &str, full_path: bool) {
        use std::cell::Cell;

        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let bin = tmp.path().join("bin");
        std::fs::create_dir(&bin).expect("bin");
        write_fake_git(&bin, name, script);
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        let excludes = main.with_extension("excludes");
        std::fs::write(&excludes, "from-libgit2\n").expect("rules");
        std::fs::write(work.join("from-libgit2"), "lib\n").expect("lib file");
        std::fs::write(work.join("from-git-only"), "git\n").expect("git file");
        drop(repo);
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        refresh_changes(&reload);
        pump_until("both files are listed", || {
            listed_dim(&reload, "from-libgit2").is_some()
                && listed_dim(&reload, "from-git-only").is_some()
        });
        pump_until("the real git lookup settled", || {
            git_excludes_lookup_settled(&reload)
        });
        assert!(row_dimmed(&reload, "from-libgit2"));
        assert!(!row_dimmed(&reload, "from-git-only"));
        let ticks = std::rc::Rc::new(Cell::new(0u32));
        let tick = ticks.clone();
        let timer = glib::timeout_add_local(Duration::from_millis(40), move || {
            tick.set(tick.get().saturating_add(1));
            glib::ControlFlow::Continue
        });
        let started = Instant::now();
        if full_path {
            let program = bin.join(name);
            begin_git_excludes_lookup_with_program(
                &reload,
                &[("PATH", bin.as_os_str())],
                program.as_os_str(),
            );
        } else {
            begin_git_excludes_lookup_with_env(&reload, &[("PATH", bin.as_os_str())]);
        }
        assert!(
            started.elapsed() < Duration::from_millis(250),
            "starting the lookup blocked the caller: {:?}",
            started.elapsed()
        );
        pump_until("a timer ticks while git is still running", || {
            ticks.get() >= 3
        });
        assert!(
            started.elapsed() < Duration::from_millis(1500),
            "the main loop waited on git: {:?}",
            started.elapsed()
        );
        assert!(row_dimmed(&reload, "from-libgit2"));
        assert!(!row_dimmed(&reload, "from-git-only"));
        crate::test_support::pump_until_for(
            || "slow git finished".to_string(),
            5_000,
            || git_excludes_lookup_settled(&reload),
        );
        assert!(row_dimmed(&reload, "from-libgit2"));
        assert!(!row_dimmed(&reload, "from-git-only"));
        timer.remove();
    }

    #[gtk::test]
    fn stale_git_excludes_result_is_dropped() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        load_history(&work, &reload);
        stop_status_poll(&reload);
        pump_until("the excludes lookup has settled", || {
            git_excludes_lookup_settled(&reload)
        });
        let before = reload.git_excludes.borrow().clone();
        let gen = reload.git_excludes_gen.get();
        apply_git_excludes_answer(
            &reload,
            crate::worktree::ignore::GitExcludesAnswer::for_test(
                tmp.path().join("other"),
                gen,
                Some(tmp.path().join("nope")),
            ),
        );
        assert_eq!(reload.git_excludes.borrow().clone(), before);
        apply_git_excludes_answer(
            &reload,
            crate::worktree::ignore::GitExcludesAnswer::for_test(
                work.clone(),
                gen.saturating_add(1),
                Some(tmp.path().join("nope")),
            ),
        );
        assert_eq!(reload.git_excludes.borrow().clone(), before);
    }

    fn vim_backupcopy_no(path: &std::path::Path, body: &str) {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .expect("name");
        let backup = path.with_file_name(format!("{name}~"));
        if path.exists() {
            std::fs::rename(path, &backup).expect("rename aside");
        }
        std::fs::write(path, body).expect("vim write");
        let _ = std::fs::remove_file(backup);
    }

    fn expect_dim(reload: &HistoryReload, step: &str, rel: &str, dimmed: bool) {
        let why = format!("{step}: {rel} dimmed is {dimmed}");
        pump_watch(&why, || listed_dim(reload, rel) == Some(dimmed));
    }

    #[gtk::test]
    fn open_folder_toml_rules_follow_live_saves() {
        use std::path::{Path, PathBuf};

        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        let exclude = repo.path().join("info").join("exclude");
        drop(repo);
        std::fs::create_dir_all(work.join("sub").join("deep")).expect("deep");
        std::fs::write(work.join("sub").join("x.toml"), "x\n").expect("x");
        std::fs::write(work.join("sub").join("deep").join("x.toml"), "x\n").expect("deep x");
        std::fs::write(work.join("sub").join(".gitignore"), "# none\n").expect("gitignore");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        start_repo_watch(&reload, &work);
        assert!(worktree_dir_watched(&reload, Path::new("")));
        toggle_tree_dir(&reload, Path::new("sub"));
        toggle_tree_dir(&reload, Path::new("sub/deep"));
        assert!(worktree_dir_watched(&reload, Path::new("sub")));
        assert!(worktree_dir_watched(&reload, Path::new("sub/deep")));
        pump_watch("both x.toml rows are listed", || {
            listed_dim(&reload, "sub/x.toml").is_some()
                && listed_dim(&reload, "sub/deep/x.toml").is_some()
        });
        pump_ms(400);
        assert!(!row_dimmed(&reload, "sub/x.toml"));
        assert!(!row_dimmed(&reload, "sub/deep/x.toml"));

        let root_ignore = work.join(".gitignore");
        std::fs::write(&root_ignore, "*.toml\n").expect("root ignore");
        expect_dim(&reload, "root in place", "sub/x.toml", true);
        std::fs::write(&root_ignore, "# none\n").expect("root clear");
        expect_dim(&reload, "root clear", "sub/x.toml", false);

        let nested = work.join("sub").join(".gitignore");
        std::fs::write(&nested, "*.toml\n").expect("in place");
        expect_dim(&reload, "nested in place", "sub/x.toml", true);
        std::fs::write(&nested, "# none\n").expect("in place clear");
        expect_dim(&reload, "nested clear", "sub/x.toml", false);

        atomic_write(&nested, "*.toml\n");
        expect_dim(&reload, "rename", "sub/x.toml", true);
        atomic_write(&nested, "# none\n");
        expect_dim(&reload, "rename clear", "sub/x.toml", false);
        std::fs::write(&nested, "*.toml\n").expect("in place after rename");
        expect_dim(&reload, "in place after rename", "sub/x.toml", true);
        std::fs::write(&nested, "# none\n").expect("clear after rename");
        expect_dim(&reload, "clear after rename", "sub/x.toml", false);

        vim_backupcopy_no(&nested, "*.toml\n");
        expect_dim(&reload, "vim", "sub/x.toml", true);
        vim_backupcopy_no(&nested, "# none\n");
        expect_dim(&reload, "vim clear", "sub/x.toml", false);

        reload
            .changes
            .tree_current
            .replace(Some(PathBuf::from("sub/.gitignore")));
        reload
            .changes
            .tree_picks
            .replace(vec![PathBuf::from("sub/.gitignore")]);
        reload.editor.show_file(
            Path::new("sub/.gitignore"),
            "sub/.gitignore",
            None,
            "# none\n",
            Path::new("sub/.gitignore"),
            Some(&work),
        );
        reload.editor.set_buffer_text_for_test("*.toml\n");
        assert!(save_editor_file(&reload));
        expect_dim(&reload, "editor save", "sub/x.toml", true);
        reload.editor.set_buffer_text_for_test("# none\n");
        assert!(save_editor_file(&reload));
        expect_dim(&reload, "editor clear", "sub/x.toml", false);

        std::fs::remove_file(&nested).expect("remove nested ignore");
        expect_dim(&reload, "removed", "sub/x.toml", false);
        atomic_write(&nested, "*.toml\n");
        expect_dim(&reload, "new nested", "sub/x.toml", true);
        expect_dim(&reload, "new nested deep", "sub/deep/x.toml", true);
        atomic_write(&nested, "# none\n");
        expect_dim(&reload, "new nested clear", "sub/x.toml", false);

        let deep_ignore = work.join("sub").join("deep").join(".gitignore");
        atomic_write(&deep_ignore, "*.toml\n");
        expect_dim(&reload, "new deep", "sub/deep/x.toml", true);
        expect_dim(&reload, "new deep parent", "sub/x.toml", false);
        atomic_write(&deep_ignore, "# none\n");
        expect_dim(&reload, "new deep clear", "sub/deep/x.toml", false);

        std::fs::write(&exclude, "*.toml\n").expect("exclude in place");
        expect_dim(&reload, "exclude in place", "sub/x.toml", true);
        std::fs::write(&exclude, "# none\n").expect("exclude clear");
        expect_dim(&reload, "exclude clear", "sub/x.toml", false);
        atomic_write(&exclude, "*.toml\n");
        expect_dim(&reload, "exclude rename", "sub/x.toml", true);
        atomic_write(&exclude, "# none\n");
        expect_dim(&reload, "exclude rename clear", "sub/x.toml", false);
    }

    #[gtk::test]
    fn collapsed_folder_picks_up_ignore_on_expand() {
        use std::path::Path;

        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::create_dir(work.join("sub")).expect("sub");
        std::fs::write(work.join("sub").join("x.toml"), "x\n").expect("x");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        start_repo_watch(&reload, &work);
        pump_until("the excludes lookup has settled", || {
            git_excludes_lookup_settled(&reload)
        });
        toggle_tree_dir(&reload, Path::new("sub"));
        pump_watch("sub/x.toml is listed", || {
            listed_dim(&reload, "sub/x.toml").is_some()
        });
        assert!(!row_dimmed(&reload, "sub/x.toml"));
        assert!(worktree_dir_watched(&reload, Path::new("sub")));
        toggle_tree_dir(&reload, Path::new("sub"));
        assert!(!worktree_dir_watched(&reload, Path::new("sub")));
        assert!(worktree_dir_watched(&reload, Path::new("")));
        pump_until("the excludes lookup has settled", || {
            git_excludes_lookup_settled(&reload)
        });
        pump_ms(400);
        reset_files_disk_refresh_count(&reload);
        std::fs::write(work.join("sub").join(".gitignore"), "*.toml\n").expect("hidden ignore");
        std::fs::write(work.join("sub").join("born.txt"), "hi\n").expect("hidden file");
        pump_ms(500);
        assert_eq!(files_disk_refresh_count(), 0);
        toggle_tree_dir(&reload, Path::new("sub"));
        assert!(worktree_dir_watched(&reload, Path::new("sub")));
        pump_watch("the hidden edit shows on expand", || {
            listed_dim(&reload, "sub/x.toml") == Some(true)
                && listed_dim(&reload, "sub/born.txt") == Some(false)
        });
    }

    #[gtk::test]
    fn expanded_deep_folder_updates_past_the_watch_cap() {
        use std::path::Path;

        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        let wide = work.join("wide");
        std::fs::create_dir(&wide).expect("wide");
        for index in 0..2049 {
            std::fs::create_dir(wide.join(format!("d{index}"))).expect("wide dir");
        }
        std::fs::create_dir_all(work.join("deep").join("a").join("b")).expect("deep");
        std::fs::write(work.join("deep").join("a").join("b").join("x.toml"), "x\n").expect("x");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        start_repo_watch(&reload, &work);
        toggle_tree_dir(&reload, Path::new("deep"));
        toggle_tree_dir(&reload, Path::new("deep/a"));
        toggle_tree_dir(&reload, Path::new("deep/a/b"));
        assert!(worktree_dir_watched(&reload, Path::new("deep/a/b")));
        assert!(!worktree_dir_watched(&reload, Path::new("wide")));
        assert!(!worktree_dir_watched(&reload, Path::new("wide/d0")));
        assert!(worktree_watch_len(&reload) < 16);
        let watch = include_str!("../../../../app/window/repo_watch.rs");
        assert!(watch.contains("folder watch stopped at"));
        assert!(watch.contains("WORKTREE_WATCH_CAP: usize = 2048"));
        pump_until("the excludes lookup has settled", || {
            git_excludes_lookup_settled(&reload)
        });
        pump_watch("deep x.toml is listed", || {
            listed_dim(&reload, "deep/a/b/x.toml").is_some()
        });
        assert!(!row_dimmed(&reload, "deep/a/b/x.toml"));
        // Earlier tests share this thread's counters, so prove the unwatched
        // write was dropped: one inotify queue delivers events in order, so
        // once the later watched sentinel arrives, z.txt would have too.
        clear_files_disk_paths();
        set_record_files_disk_paths(true);
        let _stop_path_log = StopPathLog;
        std::fs::write(wide.join("d0").join("z.txt"), "z\n").expect("unwatched");
        let sentinel = work.join("deep").join("a").join("b").join("sentinel.txt");
        std::fs::write(&sentinel, "s\n").expect("watched sentinel");
        pump_watch(
            "the watched sentinel arrives after the unwatched write",
            || files_disk_paths().contains(&sentinel),
        );
        assert!(
            !files_disk_paths()
                .iter()
                .any(|path| path.starts_with(&wide)),
            "a write past the watch cap reached the Files refresh: {:?}",
            files_disk_paths()
        );
        atomic_write(
            &work.join("deep").join("a").join("b").join(".gitignore"),
            "*.toml\n",
        );
        expect_dim(&reload, "deep rename", "deep/a/b/x.toml", true);
        toggle_tree_dir(&reload, Path::new("deep/a/b"));
        assert!(!worktree_dir_watched(&reload, Path::new("deep/a/b")));
        unload_repository(&reload);
    }

    fn menu_labels(menu: &gio::Menu) -> Vec<String> {
        use gtk::prelude::Cast;

        let mut labels = Vec::new();
        append_menu_labels(menu.upcast_ref::<gio::MenuModel>(), &mut labels);
        labels
    }

    fn append_menu_labels(model: &gio::MenuModel, labels: &mut Vec<String>) {
        use gtk::gio::prelude::MenuModelExt;

        for index in 0..model.n_items() {
            if let Some(value) = model.item_attribute_value(index, gio::MENU_ATTRIBUTE_LABEL, None)
            {
                if let Some(label) = value.get::<String>() {
                    labels.push(label);
                }
            }
            if let Some(section) = model.item_link(index, gio::MENU_LINK_SECTION) {
                append_menu_labels(&section, labels);
            }
        }
    }

    #[gtk::test]
    fn expand_collapse_menu_shows_only_for_a_folder_with_children() {
        let labels =
            |target, children| menu_labels(&tree_menu_model(target, false, false, children));
        let folder = labels(workdir::TreeMenuTarget::Folder, true);
        assert!(folder.iter().any(|label| label == "Expand"));
        assert!(folder.iter().any(|label| label == "Collapse"));
        assert!(!folder.iter().any(|label| label.contains("All")));
        for (target, children) in [
            (workdir::TreeMenuTarget::Folder, false),
            (workdir::TreeMenuTarget::File, true),
            (workdir::TreeMenuTarget::Empty, true),
            (workdir::TreeMenuTarget::Many, true),
        ] {
            let shown = labels(target, children);
            assert!(
                !shown.iter().any(|label| label == "Expand"),
                "{target:?} children={children}"
            );
            assert!(
                !shown.iter().any(|label| label == "Collapse"),
                "{target:?} children={children}"
            );
        }
    }

    #[gtk::test]
    fn expand_opens_one_level_and_collapse_unwatches_the_subtree() {
        use std::path::{Path, PathBuf};

        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::create_dir_all(work.join("keep").join("nested")).expect("keep");
        std::fs::write(work.join("keep").join("a.txt"), "a\n").expect("keep file");
        std::fs::create_dir_all(work.join("sel").join("child").join("grand")).expect("grand");
        std::fs::create_dir(work.join("sel").join("blank")).expect("blank");
        std::fs::write(work.join("sel").join("file.txt"), "f\n").expect("file");
        std::fs::write(work.join("sel").join("child").join("c.txt"), "c\n").expect("child");
        std::fs::write(
            work.join("sel").join("child").join("grand").join("g.txt"),
            "g\n",
        )
        .expect("grand file");
        std::fs::create_dir(work.join("empty")).expect("empty");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        start_repo_watch(&reload, &work);
        toggle_tree_dir(&reload, Path::new("keep"));
        toggle_tree_dir(&reload, Path::new("keep/nested"));
        assert!(worktree_dir_watched(&reload, Path::new("")));
        assert!(worktree_dir_watched(&reload, Path::new("keep")));
        assert!(worktree_dir_watched(&reload, Path::new("keep/nested")));

        reload
            .changes
            .tree_current
            .replace(Some(PathBuf::from("sel")));
        reload
            .changes
            .tree_cursor
            .replace(Some(PathBuf::from("sel")));
        tree_expand_folder(&reload);

        let rows = reload.changes.tree_rows.borrow().clone();
        let expanded = |rel: &str| {
            rows.iter()
                .any(|row| row.node.rel == Path::new(rel) && row.expanded)
        };
        let listed = |rel: &str| rows.iter().any(|row| row.node.rel == Path::new(rel));
        assert!(expanded("sel"));
        assert!(expanded("sel/child"));
        assert!(expanded("sel/blank"));
        assert!(listed("sel/child/c.txt"));
        assert!(listed("sel/file.txt"));
        assert!(listed("sel/child/grand"));
        assert!(!expanded("sel/child/grand"));
        assert!(!listed("sel/child/grand/g.txt"));
        assert!(expanded("keep"));
        assert!(expanded("keep/nested"));
        assert!(listed("keep/a.txt"));
        assert!(listed("empty"));
        assert!(!expanded("empty"));
        drop(rows);
        assert!(worktree_dir_watched(&reload, Path::new("sel")));
        assert!(worktree_dir_watched(&reload, Path::new("sel/child")));
        assert!(worktree_dir_watched(&reload, Path::new("sel/blank")));
        assert!(!worktree_dir_watched(&reload, Path::new("sel/child/grand")));
        assert!(worktree_dir_watched(&reload, Path::new("keep")));
        assert!(worktree_dir_watched(&reload, Path::new("keep/nested")));
        assert!(worktree_dir_watched(&reload, Path::new("")));

        tree_collapse_folder(&reload);
        let rows = reload.changes.tree_rows.borrow().clone();
        assert!(rows
            .iter()
            .any(|row| row.node.rel == Path::new("sel") && !row.expanded));
        assert!(!rows
            .iter()
            .any(|row| row.node.rel.starts_with(Path::new("sel"))
                && row.node.rel != Path::new("sel")));
        assert!(rows
            .iter()
            .any(|row| row.node.rel == Path::new("keep/nested") && row.expanded));
        assert!(rows
            .iter()
            .any(|row| row.node.rel == Path::new("keep/a.txt")));
        drop(rows);
        assert!(!worktree_dir_watched(&reload, Path::new("sel")));
        assert!(!worktree_dir_watched(&reload, Path::new("sel/child")));
        assert!(!worktree_dir_watched(&reload, Path::new("sel/blank")));
        assert!(!worktree_dir_watched(&reload, Path::new("sel/child/grand")));
        assert!(worktree_dir_watched(&reload, Path::new("keep")));
        assert!(worktree_dir_watched(&reload, Path::new("keep/nested")));
        assert!(worktree_dir_watched(&reload, Path::new("")));
        assert!(reload
            .changes
            .expanded
            .borrow()
            .iter()
            .all(|path| !path.starts_with("sel")));
    }

    #[gtk::test]
    fn deleted_selected_file_stops_preview_container_and_clears_selection() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::write(work.join("gone.txt"), "hello\n").expect("write gone.txt");
        std::fs::write(work.join("second.txt"), "world\n").expect("write second.txt");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);

        select_tree_path(&reload, Path::new("gone.txt"), false);
        assert_eq!(
            reload.editor.current_rel().as_deref(),
            Some(Path::new("gone.txt"))
        );
        assert_eq!(
            reload.changes.tree_current.borrow().as_deref(),
            Some(Path::new("gone.txt"))
        );

        std::fs::remove_file(work.join("gone.txt")).expect("remove gone.txt");
        refresh_open_file_from_disk(&reload);
        assert!(reload.editor.current_rel().is_none());
        assert!(reload.changes.tree_current.borrow().is_none());
        assert!(reload.changes.tree_picks.borrow().is_empty());

        select_tree_path(&reload, Path::new("second.txt"), false);
        assert_eq!(
            reload.editor.current_rel().as_deref(),
            Some(Path::new("second.txt"))
        );
        std::fs::remove_file(work.join("second.txt")).expect("remove second.txt");
        select_tree_path_apply(&reload, Path::new("second.txt"), false);
        assert!(reload.editor.current_rel().is_none());
        assert!(reload.changes.tree_current.borrow().is_none());
        assert!(reload.changes.tree_picks.borrow().is_empty());
    }

    #[gtk::test]
    fn right_click_target_clears_on_escape_and_tab_switch() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::write(work.join("selected.txt"), "sel\n").expect("selected");
        std::fs::write(work.join("other.txt"), "other\n").expect("other");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);

        select_tree_path(&reload, Path::new("selected.txt"), false);
        assert_eq!(
            reload.changes.tree_picks.borrow().as_slice(),
            &[PathBuf::from("selected.txt")]
        );

        let window = app_window(&reload);
        window.present();
        show_tree_context(
            &reload,
            Some(Path::new("other.txt")),
            false,
            &reload.changes.files,
            4.0,
            4.0,
        );
        assert!(reload.changes.tree_menu.is_visible());
        assert_eq!(
            reload.changes.tree_picks.borrow().as_slice(),
            &[PathBuf::from("selected.txt")],
            "right-click leaves tree_picks unchanged"
        );
        assert_eq!(
            reload.changes.tree_menu_rel.borrow().as_deref(),
            Some(Path::new("other.txt"))
        );
        assert_eq!(
            current_tree_rel(&reload).as_deref(),
            Some(Path::new("other.txt"))
        );
        assert!(
            row_has_class(&reload, "other.txt", "menu-target"),
            "the clicked row keeps the menu ring"
        );
        assert!(
            !row_has_class(&reload, "selected.txt", "menu-target"),
            "the selected row is not the menu target"
        );
        assert!(row_has_class(&reload, "selected.txt", "selected"));

        // Escape hides the menu and clears tree_menu_rel so subsequent actions use the selection.
        let _ = handle_tree_sidebar_key(&reload, crate::window::sidebar::SidebarKey::Escape);
        assert!(reload.changes.tree_menu_rel.borrow().is_none());
        assert!(!row_has_class(&reload, "other.txt", "menu-target"));
        assert_eq!(
            current_tree_rel(&reload).as_deref(),
            Some(Path::new("selected.txt"))
        );
        assert_eq!(
            tree_delete_targets(&reload),
            vec![PathBuf::from("selected.txt")]
        );

        // Switching to GitHub or History also clears tree_menu_rel.
        show_tree_context(
            &reload,
            Some(Path::new("other.txt")),
            false,
            &reload.changes.files,
            4.0,
            4.0,
        );
        assert!(reload.changes.tree_menu_rel.borrow().is_some());
        assert!(row_has_class(&reload, "other.txt", "menu-target"));
        show_repo_tab(&reload, workdir::RepoTab::Commits, true);
        assert!(reload.changes.tree_menu_rel.borrow().is_none());
        assert!(!row_has_class(&reload, "other.txt", "menu-target"));

        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        show_tree_context(
            &reload,
            Some(Path::new("other.txt")),
            false,
            &reload.changes.files,
            4.0,
            4.0,
        );
        assert!(row_has_class(&reload, "other.txt", "menu-target"));
        reload.changes.tree_menu.popdown();
        assert!(
            !row_has_class(&reload, "other.txt", "menu-target"),
            "popdown clears the ring before the idle drops the target"
        );
        crate::test_support::drain_pending();
        assert!(reload.changes.tree_menu_rel.borrow().is_none());
        assert!(!row_has_class(&reload, "other.txt", "menu-target"));
        window.set_visible(false);
    }

    #[gtk::test]
    fn right_click_copy_uses_menu_target_not_selection() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::write(work.join("selected.txt"), "sel\n").expect("selected");
        std::fs::write(work.join("other.txt"), "other\n").expect("other");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);

        select_tree_path(&reload, Path::new("selected.txt"), false);
        let window = app_window(&reload);
        window.present();
        show_tree_context(
            &reload,
            Some(Path::new("other.txt")),
            false,
            &reload.changes.files,
            4.0,
            4.0,
        );
        assert!(reload.changes.tree_menu.is_visible());
        assert_eq!(
            reload.changes.tree_menu_rel.borrow().as_deref(),
            Some(Path::new("other.txt"))
        );

        // GTK 4.18 closes the popover, then runs the menu action.
        reload.changes.tree_menu.popdown();
        assert!(
            reload.changes.tree_menu_rel.borrow().is_some(),
            "closed must keep the right-click target until the action runs"
        );
        reload
            .changes
            .files_page
            .activate_action("tree.copy", None)
            .expect("tree.copy");
        assert_eq!(
            reload.changes.clipboard.borrow().as_slice(),
            &[PathBuf::from("other.txt")],
            "copy targets the right-clicked row, not the selection"
        );
        window.set_visible(false);
    }

    #[gtk::test]
    fn files_list_gap_sits_above_the_row_and_the_tail_is_one_file() {
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::write(work.join("a.txt"), "a\n").expect("a");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        let row = reload.changes.files.row_at_index(0).expect("a file row");
        assert_eq!(
            row.margin_top(),
            TREE_ROW_GAP,
            "the gap is above the selection"
        );
        let mut index = 0;
        let mut tail = None;
        while let Some(candidate) = reload.changes.files.row_at_index(index) {
            if candidate.has_css_class(FILES_LIST_TAIL) {
                tail = Some(candidate);
            }
            index += 1;
        }
        let tail = tail.expect("one file of space under the list");
        assert!(!tail.is_selectable());
        assert_eq!(tail.height_request(), TREE_ICON_PX + TREE_ROW_Y_PAD * 2);
    }

    #[gtk::test]
    fn copy_keeps_every_selected_file() {
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::write(work.join("a.txt"), "a\n").expect("a");
        std::fs::write(work.join("b.txt"), "b\n").expect("b");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        reload
            .changes
            .tree_picks
            .replace(vec![PathBuf::from("a.txt"), PathBuf::from("b.txt")]);
        reload
            .changes
            .tree_current
            .replace(Some(PathBuf::from("a.txt")));
        reload.changes.tree_menu_rel.replace(None);
        tree_copy(&reload);
        let copied = reload.changes.clipboard.borrow().clone();
        assert!(
            copied.len() == 2
                && copied.iter().any(|path| path.ends_with("a.txt"))
                && copied.iter().any(|path| path.ends_with("b.txt")),
            "copy kept {copied:?}"
        );
    }

    fn row_description_is(reload: &HistoryReload, rel: &str, expected: &str) -> bool {
        use gtk::glib::translate::ToGlibPtr;
        let expected = std::ffi::CString::new(expected).expect("description");
        let mut i = 0;
        while let Some(row) = reload.changes.files.row_at_index(i) {
            if change_row_path(&row).as_deref() == Some(rel) {
                let widget = row.upcast_ref::<gtk::Widget>();
                let stash = ToGlibPtr::<*mut gtk::ffi::GtkWidget>::to_glib_none(widget);
                return unsafe {
                    let msg = gtk::ffi::gtk_test_accessible_check_property(
                        stash.0.cast(),
                        gtk::ffi::GTK_ACCESSIBLE_PROPERTY_DESCRIPTION,
                        expected.as_ptr(),
                    );
                    let matched = msg.is_null();
                    if !matched {
                        gtk::glib::ffi::g_free(msg.cast());
                    }
                    matched
                };
            }
            i += 1;
        }
        false
    }

    fn row_badge(reload: &HistoryReload, rel: &str) -> Option<gtk::Label> {
        fn walk(widget: &gtk::Widget) -> Option<gtk::Label> {
            if widget.has_css_class("compare-pick-badge") {
                return widget.clone().downcast().ok();
            }
            let mut child = widget.first_child();
            while let Some(next) = child {
                if let Some(found) = walk(&next) {
                    return Some(found);
                }
                child = next.next_sibling();
            }
            None
        }
        let mut i = 0;
        while let Some(row) = reload.changes.files.row_at_index(i) {
            if change_row_path(&row).as_deref() == Some(rel) {
                return row.child().and_then(|child| walk(child.upcast_ref()));
            }
            i += 1;
        }
        None
    }

    #[gtk::test]
    fn compare_badges_number_the_two_files_and_stay_when_tools_parks_the_pair() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::create_dir(work.join("dir")).expect("dir");
        std::fs::write(work.join("a.txt"), "a\n").expect("a");
        std::fs::write(work.join("b.txt"), "b\n").expect("b");
        std::fs::write(work.join("c.txt"), "c\n").expect("c");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);

        select_tree_path(&reload, Path::new("a.txt"), false);
        assert!(
            row_badge(&reload, "a.txt").is_none_or(|badge| !badge.get_visible()),
            "one open file has no compare badge"
        );

        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        on_tree_row_click(&reload, Path::new("b.txt"), false, ctrl);
        let left = row_badge(&reload, "a.txt").expect("file a shows compare badge 1");
        let right = row_badge(&reload, "b.txt").expect("file b shows compare badge 2");
        assert!(left.get_visible(), "left badge is shown");
        assert!(right.get_visible(), "right badge is shown");
        assert_eq!(left.text().as_str(), "1");
        assert_eq!(right.text().as_str(), "2");
        assert_eq!(left.tooltip_text().as_deref(), Some("Left file in compare"));
        assert_eq!(
            right.tooltip_text().as_deref(),
            Some("Right file in compare")
        );
        assert!(
            row_description_is(&reload, "a.txt", "Compare file 1, left"),
            "the left row is announced as compare file 1"
        );
        assert!(
            row_description_is(&reload, "b.txt", "Compare file 2, right"),
            "the right row is announced as compare file 2"
        );
        assert!(
            row_badge(&reload, "dir").is_none(),
            "a folder has no compare badge"
        );

        park_compare_pair(&reload, Path::new("a.txt"), Path::new("b.txt"));
        assert!(!reload.editor.compare_showing());
        let parked = row_badge(&reload, "b.txt").expect("badge stays while Tools parks the pair");
        assert!(
            parked.get_visible(),
            "badge stays visible while Tools parks the pair"
        );
        assert_eq!(parked.text().as_str(), "2");

        on_tree_row_click(&reload, Path::new("c.txt"), false, ctrl);
        assert!(
            row_badge(&reload, "a.txt").is_none_or(|badge| !badge.get_visible()),
            "three files hide the compare badges"
        );
    }

    #[gtk::test]
    fn worklist_open_in_split_puts_the_open_file_on_the_left() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::write(work.join("a.txt"), "a\n").expect("a");
        std::fs::write(work.join("b.txt"), "b\n").expect("b");
        std::fs::write(work.join("c.txt"), "c\n").expect("c");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        select_tree_path(&reload, Path::new("a.txt"), false);
        reload.changes.tree_filter.set_text("nope");

        open_worklist_in_split(&reload, Path::new("b.txt"));
        assert!(
            reload
                .editor
                .shows_compare(Path::new("a.txt"), Path::new("b.txt")),
            "the open file stays left and the chosen file is right"
        );
        assert_eq!(
            reload.changes.tree_picks.borrow().clone(),
            vec![PathBuf::from("a.txt"), PathBuf::from("b.txt")]
        );
        assert!(
            reload.changes.tree_filter.text().is_empty(),
            "opening the split clears the file filter"
        );

        open_worklist_in_split(&reload, Path::new("c.txt"));
        assert!(
            reload
                .editor
                .shows_compare(Path::new("a.txt"), Path::new("c.txt")),
            "a pair replaces the right file"
        );
    }

    fn row_has_class(reload: &HistoryReload, rel: &str, class: &str) -> bool {
        let mut i = 0;
        while let Some(row) = reload.changes.files.row_at_index(i) {
            if change_row_path(&row).as_deref() == Some(rel) {
                return row.has_css_class(class);
            }
            i += 1;
        }
        panic!("no Files row for {rel}");
    }

    /// Y that `row_at_y` reports as `rel`. ListBox stores that Y in its own
    /// allocate pass, which is not the row widget's placeholder allocation.
    fn row_hit_y(reload: &HistoryReload, rel: &str) -> Option<f64> {
        let height = reload.changes.files.height();
        if height <= 0 {
            return None;
        }
        let mut y = 0;
        while y < height {
            if tree_row_rel_at_y(reload, f64::from(y)).as_deref() == Some(Path::new(rel)) {
                return Some(f64::from(y));
            }
            y += 1;
        }
        None
    }

    #[gtk::test]
    fn deselecting_second_file_closes_compare() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::write(work.join("a.txt"), "a\n").expect("a");
        std::fs::write(work.join("b.txt"), "b\n").expect("b");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);

        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        select_tree_path(&reload, Path::new("a.txt"), false);
        on_tree_row_click(&reload, Path::new("b.txt"), false, ctrl);
        assert!(
            reload.editor.compare_showing(),
            "two files open side by side"
        );
        on_tree_row_click(&reload, Path::new("b.txt"), false, ctrl);
        assert!(
            !reload.editor.compare_showing(),
            "ctrl-deselect of the second file leaves the first file"
        );
        assert_eq!(
            reload.editor.current_rel().as_deref(),
            Some(Path::new("a.txt"))
        );

        on_tree_row_click(&reload, Path::new("b.txt"), false, ctrl);
        assert!(reload.editor.compare_showing());
        std::fs::remove_file(work.join("b.txt")).expect("remove b.txt");
        refresh_tree_after_delete(&reload, &[PathBuf::from("b.txt")]);
        assert!(
            !reload.editor.compare_showing(),
            "deleting the right file leaves the left file"
        );
        assert_eq!(
            reload.editor.current_rel().as_deref(),
            Some(Path::new("a.txt"))
        );
    }

    #[gtk::test]
    fn tools_open_collapses_compare_on_narrow_window() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::write(work.join("a.txt"), "a\n").expect("a");
        std::fs::write(work.join("b.txt"), "b\n").expect("b");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);

        let window = app_window(&reload);
        window.present();
        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        select_tree_path(&reload, Path::new("a.txt"), false);
        on_tree_row_click(&reload, Path::new("b.txt"), false, ctrl);
        let wait = reload.clone();
        pump_until("tools split has a width", move || {
            wait.tools_split.width() > 0
        });
        assert!(reload.editor.compare_showing(), "two files open");
        reload
            .editor
            .set_compare_side_mode_for_test(true, editor::MdViewMode::Editor);
        let left_mode = reload.editor.compare_side_mode(false);

        let c = reload.tools_split.width();
        // Under three columns: clamp/content is about 0.6.
        reload.tools_clamp_px.set(c * 3 / 5);
        workdir::reset_load_file_head_count();
        apply_tools_pane_mode(&reload, ToolsPaneMode::Temporary);
        let wait = reload.clone();
        pump_until("tools slide rests open", move || {
            let progress = wait.preview.slide_progress.get();
            (progress - pane::TOOLS_SLIDE_HALF).abs() < pane::TOOLS_SLIDE_REST_EPS
                && !wait.tools_defer_open_rest.get()
        });
        assert!(
            reload.editor.compare_showing(),
            "a narrow Tools open keeps both files"
        );
        assert_eq!(
            workdir::load_file_head_count(),
            0,
            "opening Tools must not reload the open pair"
        );
        let tucked = reload.editor.compare_slide_progress();
        assert!(
            (tucked - pane::TOOLS_SLIDE_HALF).abs() < 0.05,
            "the right file tucks under the left (progress {tucked})"
        );
        assert_eq!(
            reload.editor.current_rel().as_deref(),
            Some(Path::new("a.txt"))
        );
        assert_eq!(
            reload.changes.tree_picks.borrow().clone(),
            vec![PathBuf::from("a.txt"), PathBuf::from("b.txt")]
        );
        assert!(
            tree_row_has_class(&reload, Path::new("b.txt"), "compare-parked"),
            "the tucked right file is dimmed"
        );
        assert!(
            !tree_row_has_class(&reload, Path::new("a.txt"), "compare-parked"),
            "the left file stays at full color"
        );

        apply_tools_pane_mode(&reload, ToolsPaneMode::Hidden);
        let wait = reload.clone();
        pump_until("tools slide rests closed", move || {
            wait.preview.slide_progress.get().abs() < pane::TOOLS_SLIDE_REST_EPS
        });
        assert!(
            reload
                .editor
                .shows_compare(Path::new("a.txt"), Path::new("b.txt")),
            "closing Tools brings the pair back"
        );
        let back = reload.editor.compare_slide_progress();
        assert!(
            back.abs() < 0.05,
            "closing Tools brings the right file back (progress {back})"
        );
        assert_eq!(reload.editor.compare_side_mode(false), left_mode);
        assert_eq!(
            reload.editor.compare_side_mode(true),
            editor::MdViewMode::Editor
        );
        assert!(
            !tree_row_has_class(&reload, Path::new("b.txt"), "compare-parked"),
            "closing Tools clears the dim on the right file"
        );

        // Three columns fit when the document column is a quarter of the file area.
        reload.tools_clamp_px.set(c / 4);
        apply_tools_pane_mode(&reload, ToolsPaneMode::Temporary);
        let wait = reload.clone();
        pump_until("wide tools slide rests", move || {
            let progress = wait.preview.slide_progress.get();
            (progress - pane::TOOLS_SLIDE_HALF).abs() < pane::TOOLS_SLIDE_REST_EPS
        });
        assert!(
            reload
                .editor
                .shows_compare(Path::new("a.txt"), Path::new("b.txt")),
            "a wide window keeps both files beside Tools"
        );

        // Under three columns. This ratio used to leave each file at a quarter.
        reload.tools_clamp_px.set(c * 2 / 5);
        sync_tools_wide_room(&reload);
        assert!(
            reload.editor.compare_showing(),
            "under three columns the right file stays tucked"
        );
        let tucked = reload.editor.compare_slide_progress();
        assert!(
            (tucked - pane::TOOLS_SLIDE_HALF).abs() < 0.05,
            "the right file tucks under the left (progress {tucked})"
        );
        assert!(
            tree_row_has_class(&reload, Path::new("b.txt"), "compare-parked"),
            "the tucked right file is dimmed"
        );
        let left_text = reload.editor.compare_side_text_for_test(false);
        apply_tools_pane_mode(&reload, ToolsPaneMode::Hidden);
        // Before any pump. The duo was never replaced, so both files are still up.
        assert!(
            reload
                .editor
                .shows_compare(Path::new("a.txt"), Path::new("b.txt")),
            "closing Tools keeps both files"
        );
        assert_eq!(
            reload.editor.compare_side_text_for_test(false),
            left_text,
            "closing Tools keeps the left file text"
        );
        window.set_visible(false);
    }

    #[gtk::test]
    fn park_compare_reuses_the_left_buffer() {
        let (reload, _permit, _tmp, _work) = present_pair(&[("a.txt", "a\n"), ("b.txt", "b\n")]);
        let window = app_window(&reload);
        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        select_tree_path(&reload, Path::new("a.txt"), false);
        on_tree_row_click(&reload, Path::new("b.txt"), false, ctrl);
        assert!(reload.editor.compare_showing(), "two files open");
        workdir::reset_load_file_head_count();
        park_open_compare(&reload);
        assert_eq!(
            workdir::load_file_head_count(),
            0,
            "park reuses the already open left buffer"
        );
        assert!(
            !reload.editor.compare_showing(),
            "the right file closes while the left stays open"
        );
        assert_eq!(reload.editor.buffer_text(), "a\n");
        window.set_visible(false);
    }

    fn tree_row_has_class(reload: &HistoryReload, rel: &Path, class: &str) -> bool {
        let mut index = 0;
        while let Some(row) = reload.changes.files.row_at_index(index) {
            if change_row_path(&row).is_some_and(|path| Path::new(&path) == rel) {
                return row.has_css_class(class);
            }
            index += 1;
        }
        false
    }

    fn present_pair(
        files: &[(&str, &str)],
    ) -> (
        HistoryReload,
        crate::test_support::WindowPermit,
        tempfile::TempDir,
        PathBuf,
    ) {
        let windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        for (name, text) in files {
            std::fs::write(work.join(name), text).expect(name);
        }
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        let window = app_window(&reload);
        window.present();
        let wait = reload.clone();
        pump_until("tools split has a width", move || {
            wait.tools_split.width() > 0
        });
        (reload, windows, tmp, work)
    }

    fn pump_slide_rest(reload: &HistoryReload) {
        let wait = reload.clone();
        pump_until("tools slide rests", move || {
            pane::tools_slide_at_rest(wait.preview.slide_progress.get())
        });
    }

    #[gtk::test]
    fn compare_tools_github_tab_keeps_the_pair() {
        let (reload, _permit, _tmp, _work) = present_pair(&[("a.txt", "a\n"), ("b.txt", "b\n")]);
        let window = app_window(&reload);
        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        select_tree_path(&reload, Path::new("a.txt"), false);
        on_tree_row_click(&reload, Path::new("b.txt"), false, ctrl);
        assert!(reload.editor.compare_showing(), "two files open");
        let c = reload.tools_split.width();
        reload.tools_clamp_px.set(c * 3 / 5);
        show_repo_tab(&reload, workdir::RepoTab::Commits, true);
        assert_eq!(
            reload.content_host.visible_child_name().as_deref(),
            Some("preview"),
            "GitHub shows the preview"
        );
        apply_tools_pane_mode(&reload, ToolsPaneMode::Temporary);
        pump_slide_rest(&reload);
        assert_eq!(
            reload.content_host.visible_child_name().as_deref(),
            Some("preview"),
            "opening Tools on GitHub leaves the preview up"
        );
        assert!(
            reload.editor.compare_showing(),
            "opening Tools on GitHub keeps the pair"
        );
        apply_tools_pane_mode(&reload, ToolsPaneMode::Hidden);
        pump_slide_rest(&reload);
        assert_eq!(
            reload.content_host.visible_child_name().as_deref(),
            Some("preview"),
            "closing Tools on GitHub leaves the preview up"
        );
        show_repo_tab(&reload, workdir::RepoTab::Repository, true);
        assert!(
            reload
                .editor
                .shows_compare(Path::new("a.txt"), Path::new("b.txt")),
            "Files brings the pair back"
        );
        window.set_visible(false);
    }

    #[gtk::test]
    fn compare_tools_maximize_stays_open() {
        let (reload, _permit, _tmp, _work) = present_pair(&[("a.txt", "a\n"), ("b.txt", "b\n")]);
        let window = app_window(&reload);
        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        select_tree_path(&reload, Path::new("a.txt"), false);
        on_tree_row_click(&reload, Path::new("b.txt"), false, ctrl);
        let c = reload.tools_split.width();
        reload.tools_clamp_px.set(c * 3 / 5);
        activate_toggle_tools_expanded(&reload);
        pump_slide_rest(&reload);
        assert!(
            reload.tools_expanded.get(),
            "maximized Tools stays maximized"
        );
        assert!(
            reload.editor.compare_showing(),
            "a narrow maximize keeps both files"
        );
        reload.tools_clamp_px.set(c / 5);
        sync_tools_wide_room(&reload);
        pump_slide_rest(&reload);
        assert!(
            reload.tools_expanded.get(),
            "widening the pair restores it without leaving maximize"
        );
        assert!(
            reload
                .editor
                .shows_compare(Path::new("a.txt"), Path::new("b.txt")),
            "a wider column brings the pair back while Tools stays open"
        );
        window.set_visible(false);
    }

    #[gtk::test]
    fn compare_tools_markdown_pair_keeps_modes() {
        let (reload, _permit, _tmp, _work) = present_pair(&[("a.md", "# A\n"), ("b.md", "# B\n")]);
        let window = app_window(&reload);
        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        select_tree_path(&reload, Path::new("a.md"), false);
        on_tree_row_click(&reload, Path::new("b.md"), false, ctrl);
        reload
            .editor
            .set_compare_side_mode_for_test(false, editor::MdViewMode::Editor);
        reload
            .editor
            .set_compare_side_mode_for_test(true, editor::MdViewMode::Preview);
        let c = reload.tools_split.width();
        reload.tools_clamp_px.set(c * 3 / 5);
        apply_tools_pane_mode(&reload, ToolsPaneMode::Temporary);
        pump_slide_rest(&reload);
        assert!(
            reload.editor.compare_showing(),
            "the markdown pair stays open"
        );
        assert_eq!(
            reload.editor.compare_side_mode(false),
            editor::MdViewMode::Editor,
            "Tools keeps the left pane's Editor"
        );
        assert_eq!(
            reload.editor.compare_side_mode(true),
            editor::MdViewMode::Preview,
            "Tools keeps the right pane's Preview"
        );
        assert!(
            !reload.editor.holds_preview_static(),
            "Tools does not cover that Editor as Preview"
        );
        apply_tools_pane_mode(&reload, ToolsPaneMode::Hidden);
        pump_slide_rest(&reload);
        assert!(
            reload
                .editor
                .shows_compare(Path::new("a.md"), Path::new("b.md")),
            "closing Tools brings the markdown pair back"
        );
        assert_eq!(
            reload.editor.compare_side_mode(false),
            editor::MdViewMode::Editor,
            "the left pane keeps Editor"
        );
        assert_eq!(
            reload.editor.compare_side_mode(true),
            editor::MdViewMode::Preview,
            "the right pane keeps Preview"
        );
        window.set_visible(false);
    }

    #[gtk::test]
    fn compare_tools_persistent_collapses() {
        let (reload, _permit, _tmp, _work) = present_pair(&[("a.txt", "a\n"), ("b.txt", "b\n")]);
        let window = app_window(&reload);
        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        select_tree_path(&reload, Path::new("a.txt"), false);
        on_tree_row_click(&reload, Path::new("b.txt"), false, ctrl);
        let c = reload.tools_split.width();
        reload.tools_clamp_px.set(c * 3 / 5);
        apply_tools_pane_mode(&reload, ToolsPaneMode::Persistent);
        pump_slide_rest(&reload);
        assert!(
            reload.editor.compare_showing(),
            "docked Tools keeps both files"
        );
        assert_eq!(
            reload.changes.tree_picks.borrow().clone(),
            vec![PathBuf::from("a.txt"), PathBuf::from("b.txt")]
        );
        apply_tools_pane_mode(&reload, ToolsPaneMode::Hidden);
        pump_slide_rest(&reload);
        assert!(
            reload
                .editor
                .shows_compare(Path::new("a.txt"), Path::new("b.txt")),
            "closing docked Tools brings the pair back"
        );
        window.set_visible(false);
    }

    #[gtk::test]
    fn compare_tools_ctrl_click_while_open() {
        let (reload, _permit, _tmp, work) = present_pair(&[("a.txt", "a\n"), ("b.txt", "b\n")]);
        let window = app_window(&reload);
        select_tree_path(&reload, Path::new("a.txt"), false);
        let c = reload.tools_split.width();
        reload.tools_clamp_px.set(c * 3 / 5);
        activate_toggle_tools_expanded(&reload);
        pump_slide_rest(&reload);
        assert!(reload.tools_expanded.get(), "Tools opens maximized");
        reload.editor.set_buffer_text_for_test("a\nedited\n");
        let edited = reload.editor.buffer_text();
        assert!(reload.editor.is_dirty(), "the left edit is dirty");
        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        on_tree_row_click(&reload, Path::new("b.txt"), false, ctrl);
        let disk = std::fs::read_to_string(work.join("a.txt")).expect("read a.txt");
        assert_eq!(disk, edited, "Ctrl+click saves the left edit to disk");
        assert!(
            !reload.editor.is_dirty(),
            "Ctrl+click leaves the buffer clean"
        );
        pump_slide_rest(&reload);
        assert!(
            reload
                .editor
                .shows_compare(Path::new("a.txt"), Path::new("b.txt")),
            "Ctrl+click while Tools is open keeps both files"
        );
        assert_eq!(
            reload.changes.tree_picks.borrow().clone(),
            vec![PathBuf::from("a.txt"), PathBuf::from("b.txt")]
        );
        assert_eq!(
            reload.editor.compare_side_text_for_test(false),
            edited,
            "the left edit stays"
        );
        apply_tools_pane_mode(&reload, ToolsPaneMode::Hidden);
        pump_slide_rest(&reload);
        assert!(
            reload
                .editor
                .shows_compare(Path::new("a.txt"), Path::new("b.txt")),
            "closing Tools brings the clicked pair back"
        );
        window.set_visible(false);
    }

    #[gtk::test]
    fn compare_tools_failed_load_stays_parked() {
        let (reload, _permit, _tmp, work) = present_pair(&[("a.txt", "a\n"), ("b.txt", "b\n")]);
        let window = app_window(&reload);
        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        select_tree_path(&reload, Path::new("a.txt"), false);
        on_tree_row_click(&reload, Path::new("b.txt"), false, ctrl);
        let c = reload.tools_split.width();
        reload.tools_clamp_px.set(c * 3 / 5);
        let path = work.join("a.txt");
        let mode = std::fs::Permissions::from_mode(0o000);
        std::fs::set_permissions(&path, mode).expect("chmod");
        apply_tools_pane_mode(&reload, ToolsPaneMode::Temporary);
        pump_slide_rest(&reload);
        assert!(
            reload.compare_collapsed.borrow().is_none(),
            "Tools does not park the open pair"
        );
        assert!(
            reload
                .editor
                .shows_compare(Path::new("a.txt"), Path::new("b.txt")),
            "a narrow Tools open keeps the pair already on screen"
        );
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644));
        window.set_visible(false);
    }

    #[gtk::test]
    fn compare_tools_ctrl_click_paints_failed_picks() {
        let (reload, _permit, _tmp, work) = present_pair(&[("a.txt", "a\n"), ("b.txt", "b\n")]);
        let window = app_window(&reload);
        select_tree_path(&reload, Path::new("a.txt"), false);
        let c = reload.tools_split.width();
        reload.tools_clamp_px.set(c * 3 / 5);
        apply_tools_pane_mode(&reload, ToolsPaneMode::Temporary);
        pump_slide_rest(&reload);
        assert_eq!(
            reload.editor.current_rel().as_deref(),
            Some(Path::new("a.txt"))
        );
        let path = work.join("b.txt");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).expect("chmod");
        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        on_tree_row_click(&reload, Path::new("b.txt"), false, ctrl);
        assert!(
            reload.editor.current_rel().is_none(),
            "a failed Ctrl+click paints the new picks"
        );
        assert_eq!(
            reload.content_host.visible_child_name().as_deref(),
            Some("editor"),
            "the painted picks stay on the Files page"
        );
        assert_eq!(
            reload.changes.tree_picks.borrow().clone(),
            vec![PathBuf::from("a.txt"), PathBuf::from("b.txt")]
        );
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644));
        window.set_visible(false);
    }

    #[gtk::test]
    fn compare_tools_zero_deployed_width_agrees() {
        let (reload, _permit, _tmp, _work) = present_pair(&[("a.txt", "a\n"), ("b.txt", "b\n")]);
        let window = app_window(&reload);
        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        select_tree_path(&reload, Path::new("a.txt"), false);
        on_tree_row_click(&reload, Path::new("b.txt"), false, ctrl);
        assert!(reload.editor.compare_showing(), "two files open");
        let c = reload.tools_split.width();
        let clamp = c * 3 / 5;
        reload.tools_wide_room.set(false);
        reload.tools_deployed_width.set(0);
        reload.tools_clamp_px.set(clamp);
        assert!(
            pane::tools_compare_collapses(false),
            "a room that is not wide closes the right file"
        );
        assert!(
            !pane::tools_compare_collapses(true),
            "a wide room keeps the pair even if the stored Tools width is 0"
        );
        reload.tools_mode.set(ToolsPaneMode::Temporary);
        sync_compare_collapse(&reload);
        let after_sync = reload.editor.compare_showing();
        show_tree_picks_preview(&reload);
        let after_click = reload.editor.compare_showing();
        assert!(
            after_sync,
            "a room that is not wide keeps the duo when the stored Tools width is 0"
        );
        assert_eq!(
            after_sync, after_click,
            "deployed width 0: sync and Ctrl+click agree"
        );
        window.set_visible(false);
    }

    #[gtk::test]
    fn drag_across_own_row_does_not_cancel() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::create_dir(work.join("alpha")).expect("alpha");
        std::fs::create_dir(work.join("bravo")).expect("bravo");
        std::fs::create_dir(work.join("charlie")).expect("charlie");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);

        let window = app_window(&reload);
        window.set_default_size(900, 700);
        window.present();
        let wait = reload.clone();
        pump_until("folder rows are hittable", move || {
            row_hit_y(&wait, "alpha").is_some()
                && row_hit_y(&wait, "bravo").is_some()
                && row_hit_y(&wait, "charlie").is_some()
        });

        reload
            .changes
            .tree_drag_source
            .replace(Some(PathBuf::from("bravo")));
        reload.changes.tree_drag_cancelled.set(false);
        let track = std::rc::Rc::new(std::cell::RefCell::new(TreeDropTrack {
            folder: None,
            timer: None,
        }));
        for rel in ["alpha", "bravo", "charlie"] {
            let y = row_hit_y(&reload, rel).expect("row height");
            assert_eq!(
                tree_row_rel_at_y(&reload, y).as_deref(),
                Some(Path::new(rel)),
                "pointer y must hit {rel}"
            );
            update_tree_drop_hover(&reload, &track, y);
            assert!(
                !reload.changes.tree_drag_cancelled.get(),
                "drag cancelled while hovering {rel}"
            );
            if rel == "bravo" {
                assert_eq!(
                    tree_drop_hover_action(&reload, y, gtk::gdk::DragAction::MOVE),
                    gtk::gdk::DragAction::empty(),
                    "hovering the dragged row is a no-drop"
                );
            }
        }
        window.set_visible(false);
    }

    fn tree_row_for(reload: &HistoryReload, rel: &str) -> gtk::ListBoxRow {
        let mut i = 0;
        while let Some(row) = reload.changes.files.row_at_index(i) {
            if change_row_path(&row).as_deref() == Some(rel) {
                return row;
            }
            i += 1;
        }
        panic!("no Files row for {rel}");
    }

    fn press_tree_row(row: &gtk::ListBoxRow, n_press: i32) {
        press_tree_row_at(row, n_press, 1.0, 1.0);
    }

    fn press_tree_row_at(row: &gtk::ListBoxRow, n_press: i32, x: f64, y: f64) {
        use gtk::gio::prelude::ListModelExt;
        let model = row.observe_controllers();
        let count = model.n_items();
        for index in 0..count {
            let Some(gesture) = model.item(index).and_downcast::<gtk::GestureClick>() else {
                continue;
            };
            gesture.emit_by_name::<()>("pressed", &[&n_press, &x, &y]);
            gesture.emit_by_name::<()>("released", &[&n_press, &x, &y]);
            return;
        }
        panic!("row has no click gesture");
    }

    /// Center of the arrow in the row's coordinates, once it is allocated.
    fn folder_arrow_press_point(row: &gtk::ListBoxRow) -> Option<(f64, f64)> {
        let arrow = super::find_css_class(row.upcast_ref(), "files-folder-arrow")?;
        if arrow.width() < 1 || arrow.height() < 1 {
            return None;
        }
        let bounds = arrow.compute_bounds(row.upcast_ref::<gtk::Widget>())?;
        if bounds.width() < 1.0 || bounds.height() < 1.0 {
            return None;
        }
        let x = f64::from(bounds.x()) + f64::from(bounds.width()) / 2.0;
        let y = f64::from(bounds.y()) + f64::from(bounds.height()) / 2.0;
        if !super::drag_point_on_folder_arrow(row.upcast_ref::<gtk::Widget>(), x, y) {
            return None;
        }
        Some((x, y))
    }

    fn folder_arrow(row: &gtk::ListBoxRow) -> gtk::Button {
        super::find_css_class(row.upcast_ref(), "files-folder-arrow")
            .and_then(|widget| widget.downcast().ok())
            .expect("folder arrow button")
    }

    fn arrow_icon(button: &gtk::Button) -> String {
        button
            .child()
            .and_then(|child| child.downcast::<gtk::Image>().ok())
            .and_then(|image| image.icon_name().map(|name| name.to_string()))
            .unwrap_or_default()
    }

    fn folder_is_open(reload: &HistoryReload, rel: &str) -> bool {
        reload
            .changes
            .expanded
            .borrow()
            .contains(std::path::Path::new(rel))
    }

    fn selected_tree_rel(reload: &HistoryReload) -> Option<std::path::PathBuf> {
        reload.changes.tree_current.borrow().clone()
    }

    #[gtk::test]
    fn folder_split_click_selects_arrow_and_double_click_expand() {
        use std::path::Path;

        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::create_dir_all(work.join("box")).expect("box");
        std::fs::write(work.join("box").join("note.txt"), "note\n").expect("note");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);

        let row = tree_row_for(&reload, "box");
        press_tree_row(&row, 1);
        assert!(
            !folder_is_open(&reload, "box"),
            "a single click selects the folder and does not expand it"
        );
        assert_eq!(
            selected_tree_rel(&reload).as_deref(),
            Some(Path::new("box")),
            "a single click selects the folder"
        );

        let arrow = folder_arrow(&row);
        assert_eq!(
            arrow_icon(&arrow),
            "pan-end-symbolic",
            "a collapsed folder arrow is pan-end-symbolic"
        );
        arrow.emit_clicked();
        assert!(
            folder_is_open(&reload, "box"),
            "activating the arrow expands the folder"
        );
        assert_eq!(
            selected_tree_rel(&reload).as_deref(),
            Some(Path::new("box")),
            "activating the arrow leaves the selection on that folder"
        );
        let opened = tree_row_for(&reload, "box");
        assert_eq!(
            arrow_icon(&folder_arrow(&opened)),
            "pan-down-symbolic",
            "an expanded folder arrow is pan-down-symbolic"
        );
        assert!(
            change_row_path(&tree_row_for(&reload, "box/note.txt")).is_some(),
            "expanding shows the file inside"
        );

        folder_arrow(&tree_row_for(&reload, "box")).emit_clicked();
        assert!(
            !folder_is_open(&reload, "box"),
            "activating the arrow again collapses the folder"
        );
        assert_eq!(
            selected_tree_rel(&reload).as_deref(),
            Some(Path::new("box")),
            "collapsing from the arrow keeps the selection"
        );

        let row = tree_row_for(&reload, "box");
        press_tree_row(&row, 1);
        assert!(
            !folder_is_open(&reload, "box"),
            "the first press of a double-click does not expand the folder"
        );
        press_tree_row(&tree_row_for(&reload, "box"), 2);
        assert!(
            folder_is_open(&reload, "box"),
            "a double-click expands the folder"
        );
        assert_eq!(
            selected_tree_rel(&reload).as_deref(),
            Some(Path::new("box")),
            "a double-click leaves the selection on that folder"
        );

        tree_expand_current(&reload);
        assert!(
            folder_is_open(&reload, "box"),
            "Right on an open folder leaves it open without moving the selection"
        );
        assert_eq!(
            selected_tree_rel(&reload).as_deref(),
            Some(Path::new("box"))
        );
        tree_collapse_current(&reload);
        assert!(
            !folder_is_open(&reload, "box"),
            "Left closes an open folder without moving the selection"
        );
        assert_eq!(
            selected_tree_rel(&reload).as_deref(),
            Some(Path::new("box"))
        );
    }

    #[gtk::test]
    fn arrow_click_expands_folder_and_keeps_file_selection() {
        use std::path::Path;

        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::create_dir_all(work.join("box")).expect("box");
        std::fs::write(work.join("box").join("note.txt"), "note\n").expect("note");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);

        let window = app_window(&reload);
        window.set_default_size(900, 700);
        window.present();
        let wait = reload.clone();
        pump_until("folder arrow is hittable", move || {
            folder_arrow_press_point(&tree_row_for(&wait, "box")).is_some()
        });

        press_tree_row(&tree_row_for(&reload, "keep.txt"), 1);
        assert_eq!(
            reload.changes.tree_current.borrow().clone().as_deref(),
            Some(Path::new("keep.txt")),
            "the file starts selected"
        );
        assert_eq!(
            reload.changes.tree_picks.borrow().clone(),
            vec![PathBuf::from("keep.txt")],
            "the file starts selected"
        );
        assert!(
            !folder_is_open(&reload, "box"),
            "the folder starts collapsed"
        );
        let preview = (
            reload.editor.shows(Path::new("keep.txt")),
            reload.editor.empty_page_title(),
            reload.editor.empty_page_is_spinner(),
            reload.editor.empty_page_lines(),
        );

        let row = tree_row_for(&reload, "box");
        let (x, y) = folder_arrow_press_point(&row).expect("arrow point");
        press_tree_row_at(&row, 1, x, y);
        folder_arrow(&row).emit_clicked();
        assert!(
            folder_is_open(&reload, "box"),
            "activating the arrow expands the folder"
        );
        assert_eq!(
            reload.changes.tree_current.borrow().clone().as_deref(),
            Some(Path::new("keep.txt")),
            "activating the arrow leaves tree_current on the selected file"
        );
        assert_eq!(
            reload.changes.tree_picks.borrow().clone(),
            vec![PathBuf::from("keep.txt")],
            "activating the arrow leaves tree_picks on the selected file"
        );
        assert_eq!(
            (
                reload.editor.shows(Path::new("keep.txt")),
                reload.editor.empty_page_title(),
                reload.editor.empty_page_is_spinner(),
                reload.editor.empty_page_lines(),
            ),
            preview,
            "activating the arrow leaves the preview on the selected file"
        );

        let wait = reload.clone();
        pump_until("expanded folder arrow is hittable", move || {
            folder_arrow_press_point(&tree_row_for(&wait, "box")).is_some()
        });
        let row = tree_row_for(&reload, "box");
        let (x, y) = folder_arrow_press_point(&row).expect("arrow point after expand");
        press_tree_row_at(&row, 1, x, y);
        press_tree_row_at(&row, 2, x, y);
        assert!(
            folder_is_open(&reload, "box"),
            "a row press on the arrow does not collapse the folder"
        );
        assert_eq!(
            reload.changes.tree_current.borrow().clone().as_deref(),
            Some(Path::new("keep.txt")),
            "a second press on the arrow leaves tree_current on the selected file"
        );
        assert_eq!(
            reload.changes.tree_picks.borrow().clone(),
            vec![PathBuf::from("keep.txt")],
            "a second press on the arrow leaves tree_picks on the selected file"
        );
        window.set_visible(false);
    }

    #[gtk::test]
    fn right_expands_collapsed_folder_and_leaves_it_open() {
        use std::path::Path;

        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::create_dir_all(work.join("box")).expect("box");
        std::fs::write(work.join("box").join("note.txt"), "note\n").expect("note");
        std::fs::write(work.join("root.txt"), "root\n").expect("root");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);

        press_tree_row(&tree_row_for(&reload, "box"), 1);
        assert!(
            !folder_is_open(&reload, "box"),
            "the folder starts collapsed"
        );
        let picks = reload.changes.tree_picks.borrow().clone();
        let current = reload.changes.tree_current.borrow().clone();
        let preview = (
            reload.editor.empty_page_title(),
            reload.editor.empty_page_is_spinner(),
            reload.editor.empty_page_lines(),
        );
        assert_eq!(picks, vec![PathBuf::from("box")]);
        assert_eq!(current.as_deref(), Some(Path::new("box")));

        tree_expand_current(&reload);
        assert!(
            folder_is_open(&reload, "box"),
            "Right expands a collapsed folder"
        );
        assert_eq!(reload.changes.tree_picks.borrow().clone(), picks);
        assert_eq!(reload.changes.tree_current.borrow().clone(), current);
        assert_eq!(
            (
                reload.editor.empty_page_title(),
                reload.editor.empty_page_is_spinner(),
                reload.editor.empty_page_lines(),
            ),
            preview,
            "Right does not change the preview"
        );

        tree_expand_current(&reload);
        assert!(
            folder_is_open(&reload, "box"),
            "Right on an open folder leaves it open"
        );
        assert_eq!(
            reload.changes.tree_picks.borrow().clone(),
            vec![PathBuf::from("box")],
            "Right leaves the selection on that folder"
        );
        assert_eq!(
            reload.changes.tree_current.borrow().clone().as_deref(),
            Some(Path::new("box")),
            "Right leaves the selection on that folder"
        );
        assert_eq!(
            (
                reload.editor.empty_page_title(),
                reload.editor.empty_page_is_spinner(),
                reload.editor.empty_page_lines(),
            ),
            preview,
            "Right on an open folder does not change the preview"
        );

        press_tree_row(&tree_row_for(&reload, "root.txt"), 1);
        let file_picks = reload.changes.tree_picks.borrow().clone();
        let file_current = reload.changes.tree_current.borrow().clone();
        let file_preview = (
            reload.editor.empty_page_title(),
            reload.editor.empty_page_is_spinner(),
            reload.editor.empty_page_lines(),
            reload.editor.shows(Path::new("root.txt")),
        );
        tree_expand_current(&reload);
        assert!(
            folder_is_open(&reload, "box"),
            "Right on a file does not collapse the open folder"
        );
        assert_eq!(reload.changes.tree_picks.borrow().clone(), file_picks);
        assert_eq!(reload.changes.tree_current.borrow().clone(), file_current);
        assert_eq!(
            (
                reload.editor.empty_page_title(),
                reload.editor.empty_page_is_spinner(),
                reload.editor.empty_page_lines(),
                reload.editor.shows(Path::new("root.txt")),
            ),
            file_preview,
            "Right on a file does not change the preview"
        );
    }

    #[gtk::test]
    fn folder_split_preview_shows_spinner_then_counts_and_drops_stale() {
        use std::path::Path;
        use std::time::Instant;

        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::create_dir_all(work.join("alpha")).expect("alpha");
        std::fs::write(work.join("alpha").join("hello.txt"), "hello").expect("hello");
        std::fs::create_dir_all(work.join("beta")).expect("beta");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        let opened = reload.opened_repo.borrow().clone().expect("repo");

        let started = Instant::now();
        press_tree_row(&tree_row_for(&reload, "alpha"), 1);
        assert!(
            started.elapsed() < std::time::Duration::from_millis(250),
            "selecting a folder blocked the caller: {:?}",
            started.elapsed()
        );
        assert_eq!(
            reload.editor.empty_page_description(),
            crate::editor::EditorPane::TALLY_LINE_HOLD,
            "selecting one folder reserves one description line before the numbers"
        );
        assert!(
            reload.editor.empty_page_child_unset(),
            "the loading line is not an extra status-page child"
        );
        assert_eq!(reload.editor.empty_page_title(), "alpha");
        assert!(
            reload.editor.empty_page_lines().is_empty(),
            "the numbers are not shown while the count is still running"
        );
        assert!(
            reload.changes.files.is_sensitive() && reload.path_button.is_sensitive(),
            "the Files list and header stay usable while the folder is counting"
        );
        let gen_alpha = reload.changes.folder_tally_gen.get();
        let alpha = workdir::tally_folder(&work, Path::new("alpha")).expect("alpha");

        press_tree_row(&tree_row_for(&reload, "beta"), 1);
        let gen_beta = reload.changes.folder_tally_gen.get();
        assert_ne!(gen_alpha, gen_beta, "a second folder starts a new count");
        assert_eq!(reload.editor.empty_page_title(), "beta");
        assert_eq!(
            reload.editor.empty_page_description(),
            crate::editor::EditorPane::TALLY_LINE_HOLD
        );
        apply_folder_tally(&reload, gen_alpha, &opened, Path::new("alpha"), alpha);
        assert_eq!(
            reload.editor.empty_page_description(),
            crate::editor::EditorPane::TALLY_LINE_HOLD,
            "a late count for alpha does not replace beta"
        );
        assert_eq!(
            reload.editor.empty_page_title(),
            "beta",
            "a late count for alpha does not change the selected folder"
        );
        let beta = workdir::tally_folder(&work, Path::new("beta")).expect("beta");
        apply_folder_tally(&reload, gen_beta, &opened, Path::new("beta"), beta);
        assert_eq!(
            reload.editor.empty_page_description(),
            workdir::folder_tally_line(&beta),
            "the preview shows beta's files, folders, and size"
        );
        assert!(
            reload.editor.empty_page_child_unset(),
            "the counts line is the description, not an extra child"
        );

        press_tree_row(&tree_row_for(&reload, "alpha"), 1);
        let gen_alpha_again = reload.changes.folder_tally_gen.get();
        assert_ne!(
            gen_alpha, gen_alpha_again,
            "selecting alpha again starts a new count"
        );
        assert_eq!(
            reload.editor.empty_page_description(),
            crate::editor::EditorPane::TALLY_LINE_HOLD,
            "selecting alpha again reserves the description line before the new numbers"
        );
        apply_folder_tally(&reload, gen_alpha, &opened, Path::new("alpha"), alpha);
        assert_eq!(
            reload.editor.empty_page_description(),
            crate::editor::EditorPane::TALLY_LINE_HOLD,
            "a late count from the first selection does not replace the new one"
        );
        apply_folder_tally(&reload, gen_alpha_again, &opened, Path::new("alpha"), alpha);
        assert!(
            !reload.editor.empty_page_is_spinner(),
            "the spinner stays off when the count arrives before the delay"
        );
        let lines = reload.editor.empty_page_description();
        assert_eq!(
            lines,
            workdir::folder_tally_line(&alpha),
            "the preview shows alpha's files, folders, and size"
        );
        assert!(
            lines.contains(&workdir::format_byte_size(alpha.bytes)),
            "the size uses format_byte_size"
        );
        assert!(reload.editor.empty_page_child_unset());
    }

    #[test]
    fn files_tab_arrow_css_is_16px() {
        const CSS: &str = include_str!("../../../../../data/theme-selector.css");
        let marker = "list.repo-tree button.files-folder-arrow";
        let start = CSS.find(marker);
        assert!(
            start.is_some(),
            "list.repo-tree button.files-folder-arrow is missing"
        );
        let rest = &CSS[start.expect("rule")..];
        let end = rest.find('}').expect("rule end");
        let block = &rest[..end];
        assert!(
            block.contains("min-height: 16px"),
            "the folder arrow button min-height is 16px"
        );
        assert!(
            block.contains("padding: 0"),
            "the folder arrow button padding is 0"
        );
        assert!(
            block.contains("border-radius: 0"),
            "the folder arrow is square: border-radius 0"
        );
        assert!(
            block.contains("background-color: transparent"),
            "the folder arrow background is transparent"
        );
        assert!(
            block.contains(":hover") && block.contains(":active"),
            "the folder arrow hover and active states stay square and transparent"
        );
    }

    #[gtk::test]
    fn files_tab_three_files_show_total_size() {
        use std::os::unix::fs::symlink;

        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::write(work.join("a.txt"), "aaaa").expect("a");
        std::fs::write(work.join("b.txt"), "bb").expect("b");
        std::fs::create_dir(work.join("box")).expect("box");
        std::fs::write(work.join("box").join("big.bin"), vec![b'x'; 5_000]).expect("nested");
        std::fs::write(tmp.path().join("outside.bin"), vec![b'y'; 8_000]).expect("outside");
        symlink("../outside.bin", work.join("link")).expect("link");
        let link_len = std::fs::symlink_metadata(work.join("link"))
            .expect("link meta")
            .len();
        let expected = 4 + 2 + link_len;
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        let opened = reload.opened_repo.borrow().clone().expect("repo");

        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        select_tree_path(&reload, Path::new("a.txt"), false);
        on_tree_row_click(&reload, Path::new("b.txt"), false, ctrl);
        assert!(reload.editor.compare_showing(), "two files still compare");
        on_tree_row_click(&reload, Path::new("link"), false, ctrl);
        assert!(
            !reload.editor.compare_showing(),
            "three files do not open the two-file compare"
        );
        assert_eq!(reload.editor.empty_page_title(), tree_picks_empty_title(3));
        let showed_loading =
            reload.editor.empty_page_description() == crate::editor::EditorPane::TALLY_LINE_HOLD;
        let gen = reload.changes.folder_tally_gen.get();
        let paths = vec![
            PathBuf::from("a.txt"),
            PathBuf::from("b.txt"),
            PathBuf::from("link"),
        ];
        let shown = workdir::FolderTally {
            files: 3,
            folders: 0,
            bytes: expected,
        };
        apply_file_size_tally(&reload, gen, &opened, &paths, shown);
        assert_eq!(
            reload.editor.empty_page_icon_name().as_deref(),
            Some("document-open-symbolic"),
            "three files keep the document icon"
        );
        assert_eq!(
            reload.editor.empty_page_description(),
            workdir::folder_tally_line(&shown),
            "three files show files, 0 folders, and size"
        );
        assert!(
            reload.editor.empty_page_child_unset(),
            "the counts line is the description, not an extra child"
        );
        assert!(
            showed_loading,
            "one description line is reserved until the counts replace it"
        );
        assert!(
            !reload.editor.compare_showing(),
            "the size page is not the two-file compare"
        );
        apply_file_size_tally(
            &reload,
            gen.wrapping_sub(1),
            &opened,
            &paths,
            workdir::FolderTally {
                files: 0,
                folders: 0,
                bytes: 1,
            },
        );
        assert_eq!(
            reload.editor.empty_page_description(),
            workdir::folder_tally_line(&shown),
            "a late count does not replace the current selection"
        );
        on_tree_row_click(&reload, Path::new("box"), false, ctrl);
        assert!(
            !reload.editor.compare_showing(),
            "a folder mixed with files does not open a compare"
        );
        let mixed_bytes = expected + 5_000;
        let mixed = workdir::FolderTally {
            files: 4,
            folders: 1,
            bytes: mixed_bytes,
        };
        let mixed_gen = reload.changes.folder_tally_gen.get();
        let mixed_picks = reload.changes.tree_picks.borrow().clone();
        apply_file_size_tally(&reload, mixed_gen, &opened, &mixed_picks, mixed);
        assert_eq!(
            (
                reload.editor.empty_page_description(),
                reload.editor.empty_page_icon_name(),
                reload.editor.empty_page_child_unset(),
            ),
            (
                workdir::folder_tally_line(&mixed),
                Some("folder-symbolic".to_string()),
                true,
            ),
            "a folder plus a file shows the summary, not Select one file to open"
        );
    }

    #[gtk::test]
    fn files_tab_folder_and_file_shows_summary() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::write(work.join("a.txt"), "aaaa").expect("a");
        std::fs::create_dir(work.join("box")).expect("box");
        std::fs::write(work.join("box").join("big.bin"), vec![b'x'; 5_000]).expect("nested");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        let opened = reload.opened_repo.borrow().clone().expect("repo");

        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        select_tree_path(&reload, Path::new("a.txt"), false);
        on_tree_row_click(&reload, Path::new("box"), false, ctrl);
        assert!(
            !reload.editor.compare_showing(),
            "a folder plus a file does not open compare"
        );
        let mixed = workdir::FolderTally {
            files: 2,
            folders: 1,
            bytes: 4 + 5_000,
        };
        let gen = reload.changes.folder_tally_gen.get();
        let picks = reload.changes.tree_picks.borrow().clone();
        apply_file_size_tally(&reload, gen, &opened, &picks, mixed);
        assert_eq!(
            (
                reload.editor.empty_page_description(),
                reload.editor.empty_page_icon_name(),
                reload.editor.empty_page_child_unset(),
            ),
            (
                workdir::folder_tally_line(&mixed),
                Some("folder-symbolic".to_string()),
                true,
            ),
            "a folder plus a file shows the summary, not Select one file to open"
        );
    }
}

#[cfg(test)]
mod files_delete_undo_tests {
    use super::*;

    #[test]
    fn files_delete_undo_batch_is_retained_if_operation_lock_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let repository = git2::Repository::init(temp.path()).unwrap();
        let lock_dir = repository.path().join("git-manager");
        std::fs::create_dir_all(&lock_dir).unwrap();
        std::fs::write(lock_dir.join("operation.lock"), b"unsafe").unwrap();

        let original = temp.path().join("removed.txt");
        let batches = RefCell::new(vec![vec![workdir::TrashedItem {
            original: original.clone(),
            name: "trash-entry".to_string(),
        }]]);
        let result = take_files_delete_undo_batch(temp.path(), &batches);

        assert!(result.is_err(), "unsafe operation lock must refuse restore");
        let queued = batches.borrow();
        assert_eq!(
            queued.len(),
            1,
            "refused restore must retain its undo batch"
        );
        assert_eq!(queued[0].len(), 1);
        assert_eq!(queued[0][0].original, original);
        assert_eq!(queued[0][0].name, "trash-entry");
    }
}
