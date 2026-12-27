//! files tree helpers for the window shell.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
#[cfg(test)]
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, Once, OnceLock};
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::gio;
use gtk::gio::prelude::{IconExt, InputStreamExt};
use gtk::glib;
use gtk::glib::clone;
use gtk::glib::prelude::{IsA, StaticType, ToValue, ToVariant};
use gtk::prelude::{
    AdjustmentExt, BoxExt, ButtonExt, Cast, EditableExt, EntryExt, EventControllerExt, GestureExt,
    GtkWindowExt, ListBoxRowExt, PopoverExt, TextViewExt, ToggleButtonExt, WidgetExt,
    WidgetExtManual,
};
use gtk::subclass::prelude::ObjectSubclassIsExt;
use sourceview5::prelude::ViewExt;

use super::repo_columns::{RepoColumnLayout, RepoColumnShare};
use crate::editor;
use crate::git::{self};
use crate::host::linux::common::markdown::preview::{
    apply_repo_term_highlight, fill_markdown_preview, markdown_search_paint,
    refresh_markdown_search, MdPreviewNav,
};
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

/// Close ends that working session. Switching still uses [`capture_repo_view`].
pub(crate) fn forget_repo_session(reload: &HistoryReload, repo: &Path) {
    reload
        .repo_views
        .borrow_mut()
        .retain(|path, _| !catalog_same_path(path, repo));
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
    clear_tree_source_cache(reload);
    drop_repo_search_memory(reload);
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
    show_files_empty(reload);
    reload.editor.clear_undo_buffers();
    reload.editor.clear_file_nav();
    reload.changes.tree_scroll.armed.set(false);
    reload.changes.tree_scroll.reveal.set(None);
    reload.changes.tree_scroll.saved.set(0.0);
    clear_files_typeahead(reload);
    if let Some(scroll) = files_tree_scrolled(&reload.changes.files) {
        scroll.vadjustment().set_value(0.0);
    }
    *reload.ignore_set.borrow_mut() = None;
}

/// Drop search indexes when repository search is closed.
///
/// The parameters page keeps them. Ready and in-flight clear, then the
/// generation bump stops the existing 16ms walk from writing the index back.
/// This does not start another walk.
pub(crate) fn drop_idle_search_hits(reload: &HistoryReload) {
    let child = reload
        .changes
        .repo_search_cover
        .visible_child_name()
        .map(|name| name.to_string());
    if child.as_deref() == Some("parameters") {
        return;
    }
    reload.changes.tree_index.replace(Vec::new());
    reload.changes.repo_deep_hits.replace(None);
    reload.changes.repo_find_hits.replace(Vec::new());
    reload.changes.tree_index_ready.set(false);
    reload.changes.tree_index_inflight.set(false);
    reload
        .changes
        .tree_index_gen
        .set(reload.changes.tree_index_gen.get().wrapping_add(1));
}

/// Drop the file-name index, search hits, and tally for the repository being left.
///
/// Close and a repository switch both use this. Idle search keeps its own
/// parameters-page exception in [`drop_idle_search_hits`].
pub(crate) fn drop_repo_search_memory(reload: &HistoryReload) {
    reset_tree_index_state(reload);
    reload.changes.repo_deep_hits.replace(None);
    reload.changes.repo_find_hits.replace(Vec::new());
    reload.changes.repo_tally_cache.borrow_mut().take();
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

#[cfg(test)]
static REBUILD_IGNORE_SET_CALLS: AtomicUsize = AtomicUsize::new(0);

/// How many times [`rebuild_ignore_set`] has been entered since the last reset.
#[cfg(test)]
#[must_use]
pub(crate) fn rebuild_ignore_set_calls() -> usize {
    REBUILD_IGNORE_SET_CALLS.load(Ordering::SeqCst)
}

/// Zero the [`rebuild_ignore_set`] entry counter.
#[cfg(test)]
pub(crate) fn reset_rebuild_ignore_set_calls() {
    REBUILD_IGNORE_SET_CALLS.store(0, Ordering::SeqCst);
}

/// Replace the Files dimming snapshot in one assignment.
pub(crate) fn rebuild_ignore_set(reload: &HistoryReload) {
    #[cfg(test)]
    REBUILD_IGNORE_SET_CALLS.fetch_add(1, Ordering::SeqCst);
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
    let closing = reload.opened_repo.borrow().clone();
    let Some(closing) = closing else {
        return;
    };
    cancel_pull_check_for_path(reload, &closing);
    forget_repo_session(reload, &closing);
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
    super::compress_job::stop_quiet(reload);
    reload.changes.venv_cache.borrow_mut().clear();
    stop_status_poll(reload);
    reload.refreshing.set(false);
    reload.refresh_pending.set(false);
    *reload.opened_repo.borrow_mut() = None;
    crate::window::history_list::sync_history_depth(reload);
    *reload.selected_branch.borrow_mut() = None;
    if let Some(row) = reload.selected_file.borrow_mut().take() {
        row.remove_css_class("selected");
    }
    reload.changes.stash_review.replace(None);
    reload.changes.stash_review_continue.set(false);
    reload.preview.clear_stash_compare_chrome();
    reload.conflicts.use_both_paths.borrow_mut().clear();
    reload.preview.show_none();
    show_files_empty(reload);
    reload.editor.clear_undo_buffers();
    reload.editor.release_repository_markdown();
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
    drop_repo_search_memory(reload);
    update_path_button(reload);
    sync_repo_chrome(reload);
    sync_library_open_sessions(reload);
    #[cfg(target_env = "gnu")]
    glib::idle_add_local_once(|| {
        // Let GTK finish the close callbacks before returning free pages to Linux.
        // SAFETY: glibc's malloc_trim is thread-safe and takes no pointers.
        unsafe { libc::malloc_trim(0) };
    });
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
    reload.changes.repo_tree_sync.connect_toggled(clone!(
        #[strong]
        reload,
        move |button| {
            if reload.changes.repo_sync_hold.get() {
                return;
            }
            if button.is_active() {
                if !reveal_linked_search(&reload) {
                    reload.changes.repo_sync_hold.set(true);
                    button.set_active(false);
                    reload.changes.repo_sync_hold.set(false);
                }
            } else if reload.editor.repo_search_showing() {
                close_repo_search(&reload);
            }
        }
    ));
    {
        let reload_page = reload.clone();
        reload.editor.connect_repo_search_page(move |showing| {
            follow_repo_search(&reload_page, showing);
            if showing {
                schedule_repo_search_fill(&reload_page);
            } else if reload_page.changes.files_link_keep.borrow().is_some() {
                schedule_repo_search_restore(&reload_page);
            }
        });
    }
    {
        let reload_close = reload.clone();
        reload
            .editor
            .connect_repo_search_close(move || close_repo_search(&reload_close));
    }
    reload.changes.tree_filter.connect_changed(clone!(
        #[strong]
        reload,
        move |entry| {
            if !tree_filter_skips_walk(&reload) {
                clear_files_typeahead(&reload);
                schedule_tree_filter(&reload);
                return;
            }
            if reload.changes.repo_name_echo.get() {
                return;
            }
            clear_files_typeahead(&reload);
            let text = entry.text().to_string();
            reload.changes.repo_find_name.replace(text);
            refill_repo_find(&reload);
        }
    ));
    let filter_keys = gtk::EventControllerKey::new();
    filter_keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    filter_keys.connect_key_pressed(clone!(
        #[strong]
        reload,
        move |_, key, _, _| {
            if key != gtk::gdk::Key::Escape {
                return glib::Propagation::Proceed;
            }
            repo_search_filter_escape(&reload)
        }
    ));
    reload.changes.tree_filter.add_controller(filter_keys);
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
    reload.changes.tree_menu_new_file.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| handle_tree_menu(&reload, workdir::TreeMenuItem::NewFile)
    ));
    reload.changes.tree_menu_new_folder.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| handle_tree_menu(&reload, workdir::TreeMenuItem::NewFolder)
    ));
    group.add_action(&reload.changes.tree_menu_new_file);
    group.add_action(&reload.changes.tree_menu_new_folder);
    add("compress", workdir::TreeMenuItem::Compress);
    add("extract", workdir::TreeMenuItem::Extract);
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
    add("open", workdir::TreeMenuItem::Open);
    add("open-files", workdir::TreeMenuItem::OpenFiles);
    add("open-terminal", workdir::TreeMenuItem::OpenTerminal);
    add("activate", workdir::TreeMenuItem::Activate);
    reload.changes.tree_menu_tracking.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| flip_mgr_tracking(&reload)
    ));
    group.add_action(&reload.changes.tree_menu_tracking);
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
    let extract_reload = reload.clone();
    reload.editor.on_zip_extract(Rc::new(move |rel| {
        super::compress_job::extract_path(&extract_reload, &rel);
    }));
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
        workdir::TreeMenuAction::Compress => super::compress_job::prompt(reload),
        workdir::TreeMenuAction::Extract => super::compress_job::extract(reload),
        workdir::TreeMenuAction::Copy => tree_copy(reload),
        workdir::TreeMenuAction::Paste => tree_paste(reload),
        workdir::TreeMenuAction::Rename => prompt_tree_rename(reload),
        workdir::TreeMenuAction::Delete => confirm_tree_delete(reload),
        workdir::TreeMenuAction::Versions => open_tree_file_versions(reload),
        workdir::TreeMenuAction::PinWorklist => pin_tree_file_to_worklist(reload),
        workdir::TreeMenuAction::Properties => show_tree_properties(reload),
        workdir::TreeMenuAction::Expand => tree_expand_folder(reload),
        workdir::TreeMenuAction::Collapse => tree_collapse_folder(reload),
        workdir::TreeMenuAction::Open => open_tree_file(reload),
        workdir::TreeMenuAction::OpenFiles => open_tree_in_files(reload),
        workdir::TreeMenuAction::OpenTerminal => open_tree_in_terminal(reload),
        workdir::TreeMenuAction::Activate => open_tree_activate(reload),
        workdir::TreeMenuAction::Tracking => flip_mgr_tracking(reload),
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
    if editor_needs_leave(reload)
        && (reload.editor.compare_showing()
            || reload.editor.current_rel().as_deref() != Some(rel.as_path()))
    {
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
    present_listed_properties(reload, rels);
}

/// Properties for one path. The Files selection is left as it is.
pub(crate) fn show_one_path_properties(reload: &HistoryReload, rel: &Path) {
    if rel.as_os_str().is_empty() {
        return;
    }
    present_listed_properties(reload, vec![rel.to_path_buf()]);
}

fn present_listed_properties(reload: &HistoryReload, rels: Vec<PathBuf>) {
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
    let (dialog, lines, characters, longest) =
        present_path_properties(reload, &sheet, infos.first(), rels.first());
    let gen = reload.changes.properties_tally_gen.get().wrapping_add(1);
    reload.changes.properties_tally_gen.set(gen);
    reload.changes.properties_text.replace(Some(PropertiesText {
        repo: repo.clone(),
        rels: rels.clone(),
        lines: lines.clone(),
        characters: characters.clone(),
        longest: longest.clone(),
    }));
    dialog.connect_closed(clone!(
        #[strong]
        reload,
        move |_| {
            if reload.changes.properties_tally_gen.get() != gen {
                return;
            }
            reload.changes.properties_text.borrow_mut().take();
            reload.changes.properties_tally_gen.set(gen.wrapping_add(1));
        }
    ));
    let cached = reload.changes.selection_tally.borrow().clone();
    if let Some(cache) = cached {
        if cache.repo == repo && same_tally_rels(&cache.rels, &rels) {
            fill_properties_text(&lines, &characters, &longest, &cache.tally);
            return;
        }
    }
    if preview_tally_covers(reload, &repo, &rels) {
        return;
    }
    spawn_properties_tally(reload, &repo, &rels, gen);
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
    rel: Option<&PathBuf>,
) -> (adw::Dialog, gtk::Label, gtk::Label, gtk::Label) {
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
    if sheet.count == 1 {
        if let Some(info) = one {
            if let (Some(width), Some(height)) = (info.width, info.height) {
                basic.add(&properties_row(
                    "Width",
                    &workdir::format_pixel_extent(width),
                ));
                basic.add(&properties_row(
                    "Height",
                    &workdir::format_pixel_extent(height),
                ));
            }
        }
    }
    basic.add(&properties_row("Parent Folder", &sheet.location));
    let (line_row, lines) = properties_value_row("Lines", "…");
    let (character_row, characters) = properties_value_row("Characters", "…");
    let (longest_row, longest) = properties_value_row("Longest line", "…");
    let show_text = sheet.show_text_counts;
    line_row.set_visible(show_text);
    character_row.set_visible(show_text);
    longest_row.set_visible(show_text);
    basic.add(&line_row);
    basic.add(&character_row);
    basic.add(&longest_row);
    let times = adw::PreferencesGroup::new();
    if let (Some(created_min), Some(created_max)) = (sheet.created_min, sheet.created_max) {
        times.add(&properties_row(
            "Created",
            &properties_time_range(created_min, created_max),
        ));
    }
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
    if sheet.count == 1 {
        if let (Some(info), Some(rel)) = (one, rel) {
            add_image_comment(reload, &page, info, rel);
        }
    }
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
    (dialog, lines, characters, longest)
}

fn properties_value_row(title: &str, value: &str) -> (adw::ActionRow, gtk::Label) {
    let row = adw::ActionRow::builder()
        .title(title)
        .activatable(false)
        .build();
    let value = properties_value_label(value);
    value.set_hexpand(true);
    row.add_suffix(&value);
    (row, value)
}

fn properties_time_range(min: i64, max: i64) -> String {
    if min == max {
        format_commit_time(min)
    } else {
        format!("{} – {}", format_commit_time(min), format_commit_time(max))
    }
}

const GNOME_COMMENT_ATTR: &str = "metadata::comment";
const GNOME_COMMENT_MAX: usize = 2048;

fn add_image_comment(
    reload: &HistoryReload,
    page: &adw::PreferencesPage,
    info: &workdir::PathProperties,
    rel: &Path,
) {
    if info.kind != workdir::PathKind::File {
        return;
    }
    let still = matches!(
        crate::preview::media::preview_kind(Path::new(&info.name), None),
        Some(crate::preview::media::PreviewKind::Raster | crate::preview::media::PreviewKind::Svg)
    );
    if !still {
        return;
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let Ok(abs) = workdir::jail_open_abs(&repo, rel) else {
        return;
    };
    let row = adw::EntryRow::builder()
        .title("Comment")
        .text(read_gnome_comment(&abs))
        .build();
    let group = adw::PreferencesGroup::new();
    group.add(&row);
    page.add(&group);
    let saved = Rc::new(RefCell::new(row.text().to_string()));
    let focus = gtk::EventControllerFocus::new();
    focus.connect_leave(clone!(
        #[strong]
        reload,
        #[strong]
        abs,
        #[strong]
        row,
        #[strong]
        saved,
        move |_| store_gnome_comment(&reload, &abs, &row, &saved)
    ));
    row.add_controller(focus);
    row.connect_apply(clone!(
        #[strong]
        reload,
        #[strong]
        abs,
        #[strong]
        saved,
        move |row| store_gnome_comment(&reload, &abs, row, &saved)
    ));
}

fn store_gnome_comment(
    reload: &HistoryReload,
    abs: &Path,
    row: &adw::EntryRow,
    saved: &Rc<RefCell<String>>,
) {
    let mut text = row.text().to_string();
    if text.chars().count() > GNOME_COMMENT_MAX {
        text = text.chars().take(GNOME_COMMENT_MAX).collect();
        row.set_text(&text);
    }
    if text == *saved.borrow() {
        return;
    }
    if let Err(err) = write_gnome_comment(abs, &text) {
        reload.post_toast(adw::Toast::new(&format!(
            "Could not save the comment: {err}"
        )));
        return;
    }
    *saved.borrow_mut() = text;
}

fn read_gnome_comment(abs: &Path) -> String {
    use gtk::gio::prelude::FileExt;
    let file = gio::File::for_path(abs);
    file.query_info(
        GNOME_COMMENT_ATTR,
        gio::FileQueryInfoFlags::NONE,
        gio::Cancellable::NONE,
    )
    .ok()
    .and_then(|info| {
        info.attribute_string(GNOME_COMMENT_ATTR)
            .map(|value| value.to_string())
    })
    .unwrap_or_default()
}

fn write_gnome_comment(abs: &Path, text: &str) -> Result<(), String> {
    use gtk::gio::prelude::FileExt;
    let file = gio::File::for_path(abs);
    file.set_attribute_string(
        GNOME_COMMENT_ATTR,
        text,
        gio::FileQueryInfoFlags::NONE,
        gio::Cancellable::NONE,
    )
    .map_err(|err| err.message().to_string())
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

/// Ask, then hand one jailed file to the system handler. A held file is not launched.
fn open_tree_file(reload: &HistoryReload) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let Some(rel) = reload.changes.tree_menu_rel.borrow().clone() else {
        return;
    };
    if rel.as_os_str().is_empty() {
        return;
    }
    let open_reload = reload.clone();
    let open_path = rel.clone();
    crate::host::linux::common::preview::launch::present_native_open(
        reload.overlay.upcast_ref(),
        &repo,
        &rel,
        Some(std::rc::Rc::new(move || {
            on_tree_row_click(
                &open_reload,
                &open_path,
                false,
                gtk::gdk::ModifierType::empty(),
            );
        })),
    );
}

fn open_tree_in_files(reload: &HistoryReload) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let rel = reload
        .changes
        .tree_menu_rel
        .borrow()
        .clone()
        .unwrap_or_default();
    match workdir::terminal_open_dir(&repo, &rel) {
        Ok(dir) => {
            if let Err(err) = launch_gnome_files(&dir) {
                reload.post_toast(adw::Toast::new(&format!("Could not open in Files: {err}")));
            }
        }
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!("Could not open in Files: {err}")));
        }
    }
}

/// One `gio open` of an already jailed directory. The tree is left unchanged.
fn launch_gnome_files(dir: &Path) -> Result<(), String> {
    let output = std::process::Command::new("gio")
        .arg("open")
        .arg(dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .output()
        .map_err(|err| err.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(gnome_files_failure(output.status, &output.stderr))
    }
}

pub(crate) fn gnome_files_failure(status: std::process::ExitStatus, stderr: &[u8]) -> String {
    let detail = String::from_utf8_lossy(stderr);
    let line = detail
        .lines()
        .find(|line| !line.trim().is_empty())
        .map(str::trim)
        .unwrap_or("");
    if line.is_empty() {
        format!("gio open exited {status}")
    } else {
        line.to_string()
    }
}

fn open_tree_activate(reload: &HistoryReload) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let Some(rel) = reload.changes.tree_menu_rel.borrow().clone() else {
        return;
    };
    if !reload.changes.venv_cache.borrow().activates(&rel) {
        return;
    }
    let Some(name) = rel.file_name().and_then(|name| name.to_str()) else {
        return;
    };
    let parent = rel.parent().unwrap_or(Path::new(""));
    match workdir::terminal_open_dir(&repo, parent) {
        Ok(dir) => {
            let line = pane::terminal_activate_line(name);
            open_tools_terminal_running(reload, &dir, &line);
        }
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!(
                "Could not open a terminal: {err}"
            )));
        }
    }
}

fn open_tree_in_terminal(reload: &HistoryReload) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let rel = reload
        .changes
        .tree_menu_rel
        .borrow()
        .clone()
        .unwrap_or_default();
    match workdir::terminal_open_dir(&repo, &rel) {
        Ok(dir) => open_tools_terminal_at(reload, &dir),
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!(
                "Could not open a terminal: {err}"
            )));
        }
    }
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
    create_only: bool,
    zip_file: bool,
    activate: bool,
    tracking: Option<bool>,
) -> gio::Menu {
    let menu = gio::Menu::new();
    if let Some(on) = tracking {
        let section = gio::Menu::new();
        let item = gio::MenuItem::new(
            Some(&crate::worktree::mgr_track::tracking_menu_markup(on)),
            Some(workdir::tree_menu_action_name(
                workdir::TreeMenuItem::Tracking,
            )),
        );
        // GTK reads `use-markup` as a string. A boolean is ignored.
        // A stateful action would reserve the check column on every row.
        item.set_attribute_value("use-markup", Some(&"yes".to_variant()));
        section.append_item(&item);
        menu.append_section(None, &section);
    }
    let mut section = gio::Menu::new();
    let mut last_kind = None;
    for &item in &workdir::tree_menu_items_for(target, folder_has_children, zip_file, activate) {
        if tracking.is_some() && workdir::mgr_root_menu_disabled(item) {
            continue;
        }
        if workdir::tree_menu_locked_hides(item, locked_dir) {
            continue;
        }
        if create_only
            && !matches!(
                item,
                workdir::TreeMenuItem::NewFile | workdir::TreeMenuItem::NewFolder
            )
        {
            continue;
        }
        let kind = match item {
            workdir::TreeMenuItem::NewFile
            | workdir::TreeMenuItem::NewFolder
            | workdir::TreeMenuItem::Compress
            | workdir::TreeMenuItem::Extract => 0u8,
            workdir::TreeMenuItem::Copy
            | workdir::TreeMenuItem::Paste
            | workdir::TreeMenuItem::Rename => 1,
            workdir::TreeMenuItem::Delete => 2,
            workdir::TreeMenuItem::Expand | workdir::TreeMenuItem::Collapse => 3,
            workdir::TreeMenuItem::PinWorklist => 4,
            workdir::TreeMenuItem::Properties => 6,
            workdir::TreeMenuItem::Open
            | workdir::TreeMenuItem::Versions
            | workdir::TreeMenuItem::OpenFiles
            | workdir::TreeMenuItem::OpenTerminal => 7,
            workdir::TreeMenuItem::Activate => 7,
            workdir::TreeMenuItem::Tracking => 8,
        };
        if last_kind.is_some_and(|k| k != kind) {
            menu.append_section(None, &section);
            section = gio::Menu::new();
        }
        last_kind = Some(kind);
        let label = match item {
            workdir::TreeMenuItem::NewFile => "New file",
            workdir::TreeMenuItem::NewFolder => "New folder",
            workdir::TreeMenuItem::Compress => "Compress",
            workdir::TreeMenuItem::Extract => "Extract",
            workdir::TreeMenuItem::Copy => "Copy",
            workdir::TreeMenuItem::Paste => "Paste",
            workdir::TreeMenuItem::Rename => "Rename",
            workdir::TreeMenuItem::Delete => "Delete",
            workdir::TreeMenuItem::PinWorklist => editor::tree_pin_menu_label(pinned),
            workdir::TreeMenuItem::Versions => "Versions",
            workdir::TreeMenuItem::Properties => "Properties",
            workdir::TreeMenuItem::Expand => "Expand",
            workdir::TreeMenuItem::Collapse => "Collapse",
            workdir::TreeMenuItem::Open => "Open",
            workdir::TreeMenuItem::OpenFiles => "Open in Files",
            workdir::TreeMenuItem::OpenTerminal => "Open in Terminal",
            workdir::TreeMenuItem::Activate => workdir::ACTIVATE_MENU_LABEL,
            workdir::TreeMenuItem::Tracking => crate::worktree::mgr_track::TRACKING_MENU_LABEL,
        };
        section.append(Some(label), Some(workdir::tree_menu_action_name(item)));
    }
    menu.append_section(None, &section);
    menu
}

fn flip_mgr_tracking(reload: &HistoryReload) {
    let Some(root) = reload.opened_repo.borrow().clone() else {
        return;
    };
    if current_tree_rel(reload).as_deref() != Some(Path::new(crate::worktree::mgr::GIT_MGR_DIR)) {
        return;
    }
    if crate::worktree::mgr_track::flip(&root).is_err() {
        reload.post_toast(adw::Toast::new("Could not change tracking."));
        return;
    }
    refresh_changes(reload);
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
    /// Title-bar review path: GitHub tab, that file, Show line changes on.
    ShowGithubChange {
        path: String,
    },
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
        PendingLeave::ShowGithubChange { path } => show_github_change(reload, &path),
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
            if !explicit && failure.kind == SaveFailKind::StillLoading {
                reload.editor.note_autosave_when_ready();
            }
            if failure.kind == SaveFailKind::ChangedOnDisk && failure.detail == "changed on disk" {
                reload.editor.clear_disk_choice_compare();
                offer_changed_on_disk(reload);
            } else if failure.kind == SaveFailKind::ChangedOnDisk
                && reload.editor.peek_disk_choice_compare().is_some()
            {
                let side = reload.editor.peek_disk_choice_compare();
                offer_changed_on_disk_for(reload, side);
            }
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
        SaveFailKind::NoRepo => Some("Could not save file: no repository is open.".to_string()),
        SaveFailKind::ArchiveHold => Some(failure.detail.clone()),
        SaveFailKind::ChangedOnDisk => {
            if failure.detail == "changed on disk" {
                Some("This file changed on disk and was not saved.".to_string())
            } else {
                Some(failure.detail.clone())
            }
        }
        SaveFailKind::StillLoading => Some("Not saved. The file is still loading.".to_string()),
        SaveFailKind::ReadOnly => Some("Not saved. The file is read-only.".to_string()),
        SaveFailKind::Write(_) => Some(format!("Could not save file: {}", failure.detail)),
        SaveFailKind::NotFound => None,
    }
}

fn flush_compare_editors(reload: &HistoryReload) -> EditorSave {
    let mut wrote = false;
    for right in [false, true] {
        let Some(pending) = reload.editor.compare_save_pending(right) else {
            continue;
        };
        match write_compare_pane(reload, &pending) {
            EditorSave::Saved => wrote = true,
            EditorSave::Nothing => {}
            EditorSave::Failed(failure) => return EditorSave::Failed(failure),
        }
    }
    if wrote {
        EditorSave::Saved
    } else {
        EditorSave::Nothing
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
    let compare_wrote = match flush_compare_editors(reload) {
        EditorSave::Failed(failure) => return EditorSave::Failed(failure),
        EditorSave::Saved => true,
        EditorSave::Nothing => false,
    };
    let text = reload.editor.buffer_text();
    let differs = reload
        .editor
        .saved_text()
        .is_some_and(|saved| !editor::autosave_skips_identical(&saved, &text));
    if compare_wrote && !differs {
        return EditorSave::Saved;
    }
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
        // A buffer with no path is not a file. Dropping the baseline lets
        // Close Repository finish instead of stopping on a silent failure.
        reload.editor.forget_detached_baseline();
        return EditorSave::Nothing;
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
            if outside && !reload.editor.take_stale_overwrite() {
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

fn write_compare_pane(reload: &HistoryReload, pending: &editor::ComparePaneWrite) -> EditorSave {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return EditorSave::Failed(SaveFailure {
            kind: SaveFailKind::NoRepo,
            rel: Some(pending.rel.clone()),
            repo: None,
            detail: "no repository is open".to_string(),
        });
    };
    if !open_file_exists_on_disk(&repo, &pending.rel) {
        return EditorSave::Failed(SaveFailure {
            kind: SaveFailKind::NotFound,
            rel: Some(pending.rel.clone()),
            repo: Some(repo),
            detail: pending.rel.display().to_string(),
        });
    }
    if let Some(stored) = pending.mtime {
        let current = editor_disk_mtime(&repo, &pending.rel);
        let mtime_ok = current.is_some_and(|disk| editor::autosave_mtime_matches(stored, disk));
        if !mtime_ok {
            let disk_text = workdir::load_file(&repo, &pending.rel)
                .ok()
                .and_then(|file| file.text);
            let outside = disk_text
                .is_none_or(|disk| editor::autosave_refuses_stale_disk(&pending.saved, &disk));
            if outside && !reload.editor.take_compare_stale(pending.right) {
                reload.editor.arm_disk_choice_compare(pending.right);
                let name = pending.rel.display().to_string();
                return EditorSave::Failed(SaveFailure {
                    kind: SaveFailKind::ChangedOnDisk,
                    rel: Some(pending.rel.clone()),
                    repo: Some(repo),
                    detail: format!("{name} changed on disk and was not saved."),
                });
            }
            // Disk matches the last editor text. The stamp moved without an outside edit.
        }
    }
    match workdir::write_file(&repo, &pending.rel, &pending.text) {
        Ok(()) => {
            let mtime = editor_disk_mtime(&repo, &pending.rel);
            reload
                .editor
                .note_compare_written(pending.right, &pending.text, mtime);
            refresh_changes(reload);
            EditorSave::Saved
        }
        Err(err) => EditorSave::Failed(SaveFailure {
            kind: SaveFailKind::Write(io_kind_from_workdir(&err)),
            rel: Some(pending.rel.clone()),
            repo: Some(repo),
            detail: format!("{}: {err}", pending.rel.display()),
        }),
    }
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

/// Ctrl+Alt+F from any tab: show Files and toggle Repository search.
pub(crate) fn activate_repo_search(reload: &HistoryReload) {
    let opened_repo = reload.opened_repo.borrow().is_some();
    if !opened_repo {
        return;
    }
    activate_files_tab(reload);
    let active = reload.changes.repo_tree_sync.is_active();
    reload.changes.repo_tree_sync.set_active(!active);
    let filter = reload.changes.tree_filter.clone();
    glib::idle_add_local_once(move || {
        let _ = filter.grab_focus();
        filter.select_region(0, -1);
    });
}

/// Open the GitHub tab on one change from the title-bar review.
pub(crate) fn show_github_change(reload: &HistoryReload, path: &str) {
    apply_github_tab(reload);
    crate::window::branch_review::finish_review_file(reload, path);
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
    let status = reload.changes.last.borrow().clone();
    if github_clean_account_holds(reload) {
        sync_github_clean_chrome(reload, status.as_ref());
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
            let status = reload.changes.last.borrow().clone();
            sync_github_clean_chrome(reload, status.as_ref());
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
/// Each compare pane uses that rule on its own.
pub(crate) fn refresh_open_file_from_disk(reload: &HistoryReload) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    // A missing single file closes even while a load or Versions is up.
    // A missing compare side stays; that pane is refreshed only when idle.
    if reload.editor.compare_showing() {
        if !reload.editor.load_blocks_refresh() && !reload.editor.versions.is_active() {
            refresh_compare_from_disk(reload, &repo);
        }
        return;
    }
    let Some(rel) = reload.editor.current_rel() else {
        return;
    };
    // The reserved zip is not an open document. A disk tick must not replace
    // its card or drop the Files selection while the write is still running.
    if super::compress_job::is_dest(reload, &rel) {
        return;
    }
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
    reload.editor.restore_offscreen_markdown();
}

fn refresh_compare_from_disk(reload: &HistoryReload, repo: &Path) {
    refresh_compare_side(reload, repo, false);
    refresh_compare_side(reload, repo, true);
}

fn refresh_compare_side(reload: &HistoryReload, repo: &Path, right: bool) {
    let Some(rel) = reload.editor.compare_bar_rel(right) else {
        return;
    };
    if !open_file_exists_on_disk(repo, &rel) {
        return;
    }
    let Ok(file) = workdir::load_file(repo, &rel) else {
        return;
    };
    let Some(disk) = file.text else {
        return;
    };
    let dirty = reload.editor.compare_side_unsaved(right);
    let buffer = reload.editor.compare_side_text(right);
    match editor::disk_refresh_action(dirty, &buffer, &disk) {
        editor::DiskRefresh::Same => {
            if let Some(mtime) = editor_disk_mtime(repo, &rel) {
                reload.editor.note_compare_disk_same(right, mtime);
            }
        }
        editor::DiskRefresh::Reload => {
            let mtime = editor_disk_mtime(repo, &rel);
            reload.editor.adopt_compare_disk(right, &disk, mtime);
        }
        editor::DiskRefresh::KeepDirty => {
            let saved = reload.editor.compare_saved_text(right).unwrap_or_default();
            if editor::autosave_echo_keeps_timer(&saved, &disk) {
                if let Some(mtime) = editor_disk_mtime(repo, &rel) {
                    reload.editor.note_compare_disk_same(right, mtime);
                }
            } else {
                reload.editor.cancel_autosave();
                let Some(mtime) = editor_disk_mtime(repo, &rel) else {
                    return;
                };
                if reload.editor.claim_external_warn(mtime) {
                    offer_changed_on_disk_for(reload, Some(right));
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
    reload.editor.close_missing_open_file(rel);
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
        show_files_empty(reload);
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

/// Build the Files list from the open worker's rows. Does not walk the worktree.
///
/// The source snapshot is loaded here when this repository has none yet.
/// This path does not go through [`apply_tree_rows`]. A warm snapshot for the
/// same base commit is kept: dropping it and walking again opens the
/// repository while the source reachability check is already running.
fn paint_open_root_rows(reload: &HistoryReload, rows: Vec<workdir::VisibleRow>) {
    let repo_open = reload.opened_repo.borrow().is_some();
    if repo_open {
        sync_worktree_watches(reload);
    }
    if let Some(repo) = reload.opened_repo.borrow().clone() {
        refresh_tree_source_cache(reload, &repo);
    }
    reload.changes.tree_index.replace(Vec::new());
    reload.changes.tree_index_ready.set(false);
    reload.changes.tree_index_inflight.set(false);
    reload
        .changes
        .tree_index_gen
        .set(reload.changes.tree_index_gen.get().wrapping_add(1));
    present_tree_rows(reload, rows);
    refresh_repository_tally(reload);
}

pub(crate) fn refresh_tree(reload: &HistoryReload) {
    if let Some(nodes) = supplied_open_root_rows(reload) {
        paint_open_root_rows(reload, nodes);
        return;
    }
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
    refresh_repository_tally(reload);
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

/// Name echo and an open search must not rebuild the Files tree.
fn tree_filter_skips_walk(reload: &HistoryReload) -> bool {
    reload.changes.repo_name_echo.get() || reload.editor.repo_search_showing()
}

fn clear_tree_source_cache(reload: &HistoryReload) {
    reload.changes.tree_source_paths.replace(None);
    reload.changes.tree_source_base.replace(None);
}

/// Local-only marks follow the clone link. A path set cached while linked
/// must not survive Detach, and a restored link fills it again.
///
/// The same base commit keeps the snapshot. Re-reading it on every Files
/// paint opens the repository on the UI thread while the source check runs.
pub(crate) fn refresh_tree_source_cache(reload: &HistoryReload, repo: &Path) {
    let state = crate::worktree::clone_record::read_clone_state_checked(repo)
        .ok()
        .flatten();
    let linked = state.as_ref().is_some_and(|state| state.linked);
    if !linked {
        if reload.changes.tree_source_paths.borrow().is_some()
            || reload.changes.tree_source_base.borrow().is_some()
        {
            clear_tree_source_cache(reload);
        }
        return;
    }
    let base = state.and_then(|state| state.base);
    let warm = reload.changes.tree_source_paths.borrow().is_some()
        && reload.changes.tree_source_base.borrow().as_ref() == base.as_ref();
    if warm {
        return;
    }
    match git::source_owned_paths(repo) {
        Ok(paths) => {
            reload.changes.tree_source_paths.replace(paths);
            reload.changes.tree_source_base.replace(base);
        }
        Err(err) => {
            eprintln!("Cannot classify Local only files: {err}");
            if reload.changes.tree_source_base.borrow().as_ref() != base.as_ref() {
                clear_tree_source_cache(reload);
            }
        }
    }
}

pub(crate) fn apply_tree_rows(reload: &HistoryReload) {
    // Opening a folder watches it. Collapsing stops that watch, except the
    // folder of a file that is still open. The list then re-reads the folder,
    // so a hidden ignore change is current when it shows.
    if reload.opened_repo.borrow().is_some() {
        sync_worktree_watches(reload);
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        clear_listbox(&reload.changes.files);
        reload.changes.tree_rows.replace(Vec::new());
        sync_files_empty(reload, 0);
        return;
    };
    refresh_tree_source_cache(reload, &repo);
    let query = reload.changes.tree_filter.text().to_string();
    if reload.changes.repo_tree_linked.get() {
        let have_hits = reload.changes.repo_search_widgets.borrow().is_some();
        let rows = if have_hits {
            linked_rows_from_hits(reload)
        } else {
            let repo_query = repo_find_query(reload);
            let repo_rows = {
                let cache = reload.changes.repo_tally_cache.borrow();
                cache
                    .as_ref()
                    .map(|(_, tally)| tally.rows.clone())
                    .unwrap_or_default()
            };
            workdir::files_tree_rows(
                &[],
                &repo_rows,
                true,
                "",
                &repo_query,
                &reload.changes.expanded.borrow(),
            )
        };
        present_tree_rows(reload, rows);
        return;
    }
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
                present_tree_rows(reload, rows);
                return;
            }
        }
        let rows = workdir::filter_tree_rows(
            &reload.changes.tree_index.borrow(),
            &query,
            &reload.changes.expanded.borrow(),
        );
        present_tree_rows(reload, rows);
        return;
    }
    match workdir::flatten_visible(&repo, &reload.changes.expanded.borrow()) {
        Ok(rows) => present_tree_rows(reload, rows),
        Err(err) => reload.post_toast(adw::Toast::new(&format!("Could not list files: {err}"))),
    }
}

pub(crate) fn fill_tree_rows(reload: &HistoryReload, rows: Vec<workdir::VisibleRow>) {
    let count = rows.len();
    sync_files_empty(reload, count);
    let same = tree_rows_same(&reload.changes.tree_rows.borrow(), &rows);
    // reset_repo_view clears tree_rows without removing ListBox rows. An empty
    // repository then matches and would leave the previous files on screen.
    // A finished zip keeps the same path, so this return would also leave its bar.
    let widgets = listbox_file_count(&reload.changes.files);
    let chrome_stale = compress_chrome_stale(reload, &rows);
    let icons_stale = venv_icons_stale(reload, &rows);
    if same && widgets == count && !chrome_stale && !icons_stale {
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
    prune_missing_tree_place(reload);
    highlight_tree_place(reload);
    if let Some(scroll) = files_tree_scrolled(&reload.changes.files) {
        apply_files_tree_scroll(&hold, &reload.changes.files, &scroll.vadjustment());
    }
    schedule_files_tree_scroll_settle(reload);
    sync_deleted_open_file(reload);
}

/// Path, name, and expansion. The directory mtime is a cache key, not a new row.
fn tree_rows_same(left: &[workdir::VisibleRow], right: &[workdir::VisibleRow]) -> bool {
    left.len() == right.len()
        && left.iter().zip(right).all(|(left, right)| {
            left.depth == right.depth
                && left.expanded == right.expanded
                && left.node.name == right.node.name
                && left.node.rel == right.node.rel
                && left.node.is_dir == right.node.is_dir
        })
}

/// True when a remembered environment mark would paint a different icon.
fn venv_icons_stale(reload: &HistoryReload, rows: &[workdir::VisibleRow]) -> bool {
    let Some(root) = reload.opened_repo.borrow().clone() else {
        return false;
    };
    let mut cache = reload.changes.venv_cache.borrow_mut();
    rows.iter().any(|row| {
        let Some(mtime) = row.node.mtime else {
            return false;
        };
        let before = cache.environment(&row.node.rel);
        let after = cache.mark(&root, &row.node.rel, mtime).environment;
        before != after
    })
}

/// Show `rows` without building a Files row that is already on screen.
fn present_tree_rows(reload: &HistoryReload, rows: Vec<workdir::VisibleRow>) {
    if reload.changes.repo_tree_linked.get() {
        if conceal_linked_files(reload, &rows) {
            return;
        }
    } else if restore_linked_files(reload, &rows) {
        return;
    }
    release_files_link_filter(reload);
    fill_tree_rows(reload, rows);
}

fn conceal_linked_files(reload: &HistoryReload, rows: &[workdir::VisibleRow]) -> bool {
    let wanted: HashSet<PathBuf> = rows.iter().map(|row| row.node.rel.clone()).collect();
    let present = files_widget_paths(&reload.changes.files);
    if wanted.iter().any(|path| !present.contains(path)) {
        return false;
    }
    install_files_link_filter(reload);
    reload.changes.files_link_keep.replace(Some(wanted));
    reload.changes.files.invalidate_filter();
    commit_visible_rows(reload, rows.to_vec());
    true
}

fn restore_linked_files(reload: &HistoryReload, rows: &[workdir::VisibleRow]) -> bool {
    let active = reload.changes.files_link_keep.borrow().is_some();
    if !active {
        return false;
    }
    let wanted: HashSet<PathBuf> = rows.iter().map(|row| row.node.rel.clone()).collect();
    let present = files_widget_paths(&reload.changes.files);
    if present != wanted {
        return false;
    }
    release_files_link_filter(reload);
    commit_visible_rows(reload, rows.to_vec());
    true
}

fn release_files_link_filter(reload: &HistoryReload) {
    let active = reload.changes.files_link_keep.borrow().is_some();
    if !active {
        return;
    }
    reload.changes.files_link_keep.replace(None);
    if reload.changes.files_link_filter_on.get() {
        reload.changes.files.invalidate_filter();
    }
}

fn install_files_link_filter(reload: &HistoryReload) {
    if reload.changes.files_link_filter_on.replace(true) {
        return;
    }
    let keep = reload.changes.files_link_keep.clone();
    reload.changes.files.set_filter_func(move |row| {
        let tail = row.has_css_class(FILES_LIST_TAIL);
        let path = row.tooltip_text().map(|text| text.to_string());
        let keep = keep.borrow();
        let Some(shown) = keep.as_ref() else {
            return true;
        };
        if tail {
            return !shown.is_empty();
        }
        path.is_some_and(|path| shown.contains(Path::new(&path)))
    });
}

fn files_widget_paths(list: &gtk::ListBox) -> HashSet<PathBuf> {
    let mut paths = HashSet::new();
    let mut index = 0;
    while let Some(row) = list.row_at_index(index) {
        if !row_is_files_tail(&row) {
            if let Some(path) = change_row_path(&row) {
                paths.insert(PathBuf::from(path));
            }
        }
        index += 1;
    }
    paths
}

fn commit_visible_rows(reload: &HistoryReload, rows: Vec<workdir::VisibleRow>) {
    sync_files_empty(reload, rows.len());
    reload.changes.tree_rows.replace(rows);
    prune_missing_tree_place(reload);
    highlight_tree_place(reload);
    sync_deleted_open_file(reload);
}

fn prune_missing_tree_place(reload: &HistoryReload) {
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
}

/// Nautilus list-view small (`NAUTILUS_LIST_ICON_SIZE_SMALL`).
const TREE_ICON_PX: i32 = 16;
/// Left inset of a depth-0 row. Guide lines use the same origin.
const TREE_INDENT_BASE: i32 = 4;
/// Extra inset for each nested level. Guide lines use the same step.
const TREE_INDENT_STEP: i32 = 12;
/// Gap between the arrow slot and the file or folder icon.
const TREE_BOX_SPACING: i32 = 6;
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
fn pointer_on_local_icon(widget: &gtk::Widget, x: f64, y: f64) -> bool {
    let Some(icon) = find_css_class(widget, "files-local-only-icon") else {
        return false;
    };
    if !icon.is_visible() || icon.width() < 1 || icon.height() < 1 {
        return false;
    }
    let Some(bounds) = icon.compute_bounds(widget) else {
        return false;
    };
    bounds.contains_point(&gtk::graphene::Point::new(x as f32, y as f32))
}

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
    guide: &workdir::TreeGuide,
    set: Option<&IgnoreSet>,
    status_paths: &[&str],
    local_only: &[&str],
) {
    let display = &row.node.name;
    let rel = row.node.rel.to_string_lossy().into_owned();
    let indent = TREE_INDENT_BASE + i32::try_from(row.depth).unwrap_or(0) * TREE_INDENT_STEP;
    let name = gtk::Label::builder()
        .label(display.as_str())
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .xalign(0.0)
        .hexpand(true)
        .tooltip_text(&rel)
        .css_classes(["commit-file-name"])
        .build();
    sync_name_uncommitted(&name, row.node.is_dir, status_paths, &rel, local_only);
    let compressing = super::compress_job::is_dest(reload, row.node.rel.as_path());
    if compressing {
        name.add_css_class("files-compress-name");
        sync_name_ignored(&name, false);
    } else {
        let dimmed = set.is_some_and(|set| set.is_dimmed(&rel, row.node.is_dir));
        sync_name_ignored(&name, dimmed);
    }
    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, TREE_BOX_SPACING);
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
        } else if row.node.mtime.is_some_and(|mtime| {
            reload.opened_repo.borrow().as_ref().is_some_and(|root| {
                reload
                    .changes
                    .venv_cache
                    .borrow_mut()
                    .mark(root, &row.node.rel, mtime)
                    .environment
            })
        }) {
            workdir::VENV_ICON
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
    box_.append(&tree_row_chrome(
        row.node.is_dir,
        status_paths,
        &rel,
        reload.editor.worklist_has_pin(Path::new(&rel)),
        local_only,
    ));
    let glyph = gtk::Image::from_icon_name("computer-symbolic");
    glyph.set_pixel_size(TREE_ICON_PX);
    let mark = gtk::Button::builder()
        .child(&glyph)
        .has_frame(false)
        .focus_on_click(false)
        .can_focus(false)
        .css_classes(["flat", "files-local-only-icon"])
        .build();
    mark.set_valign(gtk::Align::Center);
    mark.set_halign(gtk::Align::End);
    mark.set_tooltip_text(Some("Local only"));
    mark.set_visible(false);
    mark.update_property(&[gtk::accessible::Property::Label("Local only")]);
    let mark_path = rel.clone();
    mark.connect_clicked(clone!(
        #[strong]
        reload,
        #[strong]
        mark_path,
        move |_| follow_local_icon(&reload, Path::new(&mark_path))
    ));
    box_.append(&mark);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&box_));
    overlay.set_overflow(gtk::Overflow::Visible);
    if guide.horiz_parent.is_some() || !guide.verts.is_empty() {
        overlay.add_overlay(&tree_guide_layer(guide, row.depth, row.node.is_dir));
    }
    if compressing {
        let bar = gtk::ProgressBar::new();
        bar.add_css_class("files-compress-bar");
        bar.set_valign(gtk::Align::End);
        bar.set_vexpand(false);
        bar.set_hexpand(true);
        bar.set_height_request(2);
        bar.set_can_target(false);
        overlay.add_overlay(&bar);
        super::compress_job::attach_bar(reload, &bar);
    }
    let widget = gtk::ListBoxRow::builder()
        .child(&overlay)
        .activatable(true)
        .selectable(true)
        .tooltip_text(&rel)
        .css_classes(["commit-file"])
        .build();
    if compressing {
        widget.add_css_class("files-compressing");
    }
    widget.set_overflow(gtk::Overflow::Visible);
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
        row.expanded,
        local_only,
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
                if super::compress_job::is_dest(&reload, &src_rel) {
                    return None;
                }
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
            let on_local = gesture
                .widget()
                .is_some_and(|widget| pointer_on_local_icon(&widget, x, y));
            if on_local {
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
                    if super::compress_job::is_dest(&reload, Path::new(&path)) {
                        return;
                    }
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
    at.elapsed() <= double_click_limit()
}

fn cancel_repo_search_reclick(slot: &RefCell<Option<(glib::SourceId, String)>>) {
    let pending = slot.borrow_mut().take();
    if let Some((id, _)) = pending {
        id.remove();
    }
}

fn double_click_limit() -> Duration {
    let limit = gtk::Settings::default()
        .map(|settings| settings.gtk_double_click_time())
        .unwrap_or(400);
    let limit = u64::try_from(limit).unwrap_or(400);
    Duration::from_millis(limit)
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
            let expanded = reload.changes.expanded.borrow().contains(Path::new(&path));
            sync_local_only(
                &row,
                is_dir,
                &path,
                expanded,
                &local_only,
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
    row.child()
        .and_then(|child| find_css_class(&child, "commit-file-name"))
}

fn sync_local_only(
    row: &gtk::ListBoxRow,
    is_dir: bool,
    rel: &str,
    expanded: bool,
    local_only: &[&str],
    source: Option<&std::collections::BTreeSet<String>>,
) {
    let marks_local = if is_dir {
        let prefix = format!("{rel}/");
        local_only.iter().any(|path| path.starts_with(&prefix))
    } else {
        source.is_some_and(|paths| !paths.contains(rel))
    };
    let show = editor::row_shows_local_guide(is_dir, expanded, marks_local);
    let file_local = !is_dir && marks_local;
    if let Some(name) = tree_name_label(row) {
        if file_local {
            name.add_css_class("files-local-only");
        } else {
            name.remove_css_class("files-local-only");
        }
        name.set_tooltip_text(Some(&if file_local {
            format!("{rel}\nLocal only: absent from the last verified source snapshot")
        } else {
            rel.to_owned()
        }));
        if let Ok(name) = name.downcast::<gtk::Label>() {
            let label = if file_local {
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
        mark.set_visible(show);
        let tip = if is_dir {
            "Show the local file"
        } else {
            "Local only"
        };
        mark.set_tooltip_text(Some(tip));
        mark.update_property(&[gtk::accessible::Property::Label(tip)]);
    }
}

/// The icon on a folder opens the path to its local file. Several local files
/// open only this folder, so the next icon shows the choice.
fn follow_local_icon(reload: &HistoryReload, rel: &Path) {
    let status_paths = loaded_status_paths(reload);
    let refs: Vec<&str> = status_paths.iter().map(String::as_str).collect();
    let local = {
        let source = reload.changes.tree_source_paths.borrow();
        local_only_status(&refs, source.as_ref())
    };
    let rel_text = rel.to_string_lossy();
    let under: Vec<&str> = if tree_path_is_dir(reload, rel) {
        let prefix = format!("{rel_text}/");
        local
            .into_iter()
            .filter(|path| path.starts_with(&prefix))
            .collect()
    } else {
        local.into_iter().filter(|path| *path == rel_text).collect()
    };
    if under.is_empty() {
        return;
    }
    if under.len() == 1 {
        reveal_tree_path(reload, Path::new(under[0]));
        return;
    }
    reload
        .changes
        .expanded
        .borrow_mut()
        .insert(rel.to_path_buf());
    apply_tree_rows(reload);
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
    let compressing = row.has_css_class("files-compressing");
    if let Some(name) = tree_name_label(row) {
        sync_name_uncommitted(&name, is_dir, status_paths, rel, local_only);
        if compressing {
            name.add_css_class("files-compress-name");
            sync_name_ignored(&name, false);
        } else {
            name.remove_css_class("files-compress-name");
            let dimmed = set.is_some_and(|set| set.is_dimmed(rel, is_dir));
            sync_name_ignored(&name, dimmed);
        }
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
    if !save_editor_file(reload) {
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
    let filtering = reload.changes.repo_tree_linked.get()
        || workdir::tree_filter_active(&reload.changes.tree_filter.text());
    let show =
        workdir::files_empty_visible(row_count, filtering, reload.opened_repo.borrow().is_some());
    reload.changes.files_empty.set_visible(show);
}

/// Take the accent line off every row. A finished zip keeps the same path, so a
/// list that skips the rebuild would leave the line up.
pub(crate) fn clear_compress_row_chrome(reload: &HistoryReload) {
    let mut index = 0i32;
    while let Some(row) = reload.changes.files.row_at_index(index) {
        if row.has_css_class("files-compressing") {
            row.remove_css_class("files-compressing");
            strip_compress_bars(row.upcast_ref());
            if let Some(name) = tree_name_label(&row) {
                name.remove_css_class("files-compress-name");
            }
        }
        index += 1;
    }
}

fn strip_compress_bars(widget: &gtk::Widget) {
    let mut next = widget.first_child();
    while let Some(child) = next {
        let following = child.next_sibling();
        if child.has_css_class("files-compress-bar") {
            child.unparent();
        } else {
            strip_compress_bars(&child);
        }
        next = following;
    }
}

fn compress_chrome_stale(reload: &HistoryReload, rows: &[workdir::VisibleRow]) -> bool {
    rows.iter().enumerate().any(|(index, row)| {
        compress_row_needs_rebuild(reload, &reload.changes.files, index, row.node.rel.as_path())
    })
}

/// The accent line is painted on the row widget. A finished job keeps the same
/// path, so the list would otherwise reuse that widget and leave the line up.
fn compress_row_needs_rebuild(
    reload: &HistoryReload,
    list: &gtk::ListBox,
    index: usize,
    rel: &Path,
) -> bool {
    let Ok(index) = i32::try_from(index) else {
        return true;
    };
    let Some(row) = list.row_at_index(index) else {
        return true;
    };
    row.has_css_class("files-compressing") != super::compress_job::is_dest(reload, rel)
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
    let status_paths = loaded_status_paths(reload);
    let status_refs: Vec<&str> = status_paths.iter().map(String::as_str).collect();
    let local_only = {
        let source = reload.changes.tree_source_paths.borrow();
        local_only_status(&status_refs, source.as_ref())
    };
    let list = &reload.changes.files;
    remove_files_tail(list);
    let old = reload.changes.tree_rows.borrow().clone();
    let guides = workdir::tree_guide_lines(rows);
    if listbox_widget_count(list) != old.len() {
        clear_listbox(list);
        for (row, guide) in rows.iter().zip(guides.iter()) {
            append_tree_row(
                reload,
                row,
                guide,
                set.as_deref(),
                &status_refs,
                &local_only,
            );
        }
        ensure_files_tail(list);
        return;
    }
    let old_guides = workdir::tree_guide_lines(&old);
    let mut prefix = 0;
    while prefix < old.len()
        && prefix < rows.len()
        && old[prefix] == rows[prefix]
        && old_guides[prefix] == guides[prefix]
        && !compress_row_needs_rebuild(reload, list, prefix, rows[prefix].node.rel.as_path())
    {
        prefix += 1;
    }
    let mut index = old.len();
    while index > prefix {
        index -= 1;
        let Some(row) = list.last_child() else {
            break;
        };
        list.remove(&row);
    }
    for (row, guide) in rows[prefix..].iter().zip(guides[prefix..].iter()) {
        append_tree_row(
            reload,
            row,
            guide,
            set.as_deref(),
            &status_refs,
            &local_only,
        );
    }
    ensure_files_tail(list);
}

fn tree_guide_layer(guide: &workdir::TreeGuide, depth: usize, is_dir: bool) -> gtk::DrawingArea {
    let guide = guide.clone();
    let area = gtk::DrawingArea::new();
    area.add_css_class("files-tree-guide");
    area.set_can_target(false);
    area.set_can_focus(false);
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_overflow(gtk::Overflow::Visible);
    area.set_accessible_role(gtk::AccessibleRole::Presentation);
    area.set_draw_func(move |area, context, _width, height| {
        paint_tree_guide(area, context, height, &guide, depth, is_dir);
    });
    area
}

fn guide_arrow_center(depth: usize) -> f64 {
    let depth_px = i32::try_from(depth).unwrap_or(i32::MAX);
    f64::from(TREE_INDENT_BASE.saturating_add(depth_px.saturating_mul(TREE_INDENT_STEP)))
        + f64::from(TREE_ICON_PX) / 2.0
}

fn guide_join_x(depth: usize, is_dir: bool) -> f64 {
    if is_dir {
        return guide_arrow_center(depth);
    }
    let depth_px = i32::try_from(depth).unwrap_or(i32::MAX);
    f64::from(
        TREE_INDENT_BASE
            .saturating_add(depth_px.saturating_mul(TREE_INDENT_STEP))
            .saturating_add(TREE_ICON_PX)
            .saturating_add(TREE_BOX_SPACING),
    )
}

fn paint_guide_segment(context: &gtk::cairo::Context, x0: f64, y0: f64, x1: f64, y1: f64) {
    context.move_to(x0, y0);
    context.line_to(x1, y1);
}

fn paint_tree_guide(
    area: &gtk::DrawingArea,
    context: &gtk::cairo::Context,
    height: i32,
    guide: &workdir::TreeGuide,
    depth: usize,
    is_dir: bool,
) {
    let color = area.color();
    let bottom = f64::from(height);
    let mid = bottom / 2.0;
    // The row's top margin is the gap between rows. Extend through it so the
    // line stays continuous from the folder arrow to the last descendant.
    let top = -f64::from(TREE_ROW_GAP);
    context.set_source_rgba(
        f64::from(color.red()),
        f64::from(color.green()),
        f64::from(color.blue()),
        f64::from(color.alpha()),
    );
    context.set_line_width(1.0);
    context.set_line_cap(gtk::cairo::LineCap::Square);
    let _ = context.save();
    context.reset_clip();
    for span in &guide.verts {
        let x = guide_arrow_center(span.depth);
        let (y0, y1) = match span.vert {
            workdir::TreeGuideVert::Start => (mid, bottom),
            workdir::TreeGuideVert::End => (top, mid),
            workdir::TreeGuideVert::Through => (top, bottom),
        };
        paint_guide_segment(context, x, y0, x, y1);
    }
    if let Some(parent) = guide.horiz_parent {
        let x0 = guide_arrow_center(parent);
        let x1 = guide_join_x(depth, is_dir);
        if x1 > x0 {
            paint_guide_segment(context, x0, mid, x1, mid);
        }
    }
    let _ = context.stroke();
    let _ = context.restore();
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
    if reload.editor.compare_showing() {
        return true;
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
    if editor_needs_leave(reload) && (!same || reload.editor.compare_showing()) {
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
    if reload.editor.compare_showing() {
        return true;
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
            present_repository_data(reload);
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
/// A clean buffer with a moved mtime is read again.
fn compare_side_head(
    reload: &HistoryReload,
    repo: &Path,
    rel: &Path,
    right: bool,
) -> Result<workdir::WorktreeFileHead, workdir::WorkdirError> {
    let stale = editor_disk_mtime(repo, rel)
        .is_some_and(|mtime| reload.editor.clean_path_mtime_moved(rel, mtime));
    if !stale && !right {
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
    if !stale {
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
    if !save_editor_file(reload) {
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
    if super::compress_job::is_dest(reload, rel) {
        super::compress_job::show_card(reload);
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
    reload.editor.show_folder_counts(name, &tally);
    let one = [rel.to_path_buf()];
    remember_selection_tally(reload, repo, &one, &tally);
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
    let folder = rels.iter().any(|rel| tree_current_is_dir(reload, rel));
    if folder {
        reload.editor.show_mixed_picks_counts(&title, &tally);
    } else {
        reload.editor.show_files_size_total(&title, &tally);
    }
    remember_selection_tally(reload, repo, rels, &tally);
}

fn remember_selection_tally(
    reload: &HistoryReload,
    repo: &Path,
    rels: &[PathBuf],
    tally: &workdir::FolderTally,
) {
    reload
        .changes
        .selection_tally
        .replace(Some(SelectionTallyCache {
            repo: repo.to_path_buf(),
            rels: rels.to_vec(),
            tally: *tally,
        }));
    fill_open_properties(reload, repo, rels, tally);
}

fn fill_open_properties(
    reload: &HistoryReload,
    repo: &Path,
    rels: &[PathBuf],
    tally: &workdir::FolderTally,
) {
    let Some(text) = reload.changes.properties_text.borrow().clone() else {
        return;
    };
    if text.repo != repo || !same_tally_rels(&text.rels, rels) {
        return;
    }
    fill_properties_text(&text.lines, &text.characters, &text.longest, tally);
}

fn fill_properties_text(
    lines: &gtk::Label,
    characters: &gtk::Label,
    longest: &gtk::Label,
    tally: &workdir::FolderTally,
) {
    lines.set_label(&tally.lines.to_string());
    characters.set_label(&tally.characters.to_string());
    longest.set_label(&tally.longest_line.to_string());
}

fn same_tally_rels(left: &[PathBuf], right: &[PathBuf]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut left = left.to_vec();
    let mut right = right.to_vec();
    left.sort();
    right.sort();
    left == right
}

fn preview_tally_covers(reload: &HistoryReload, repo: &Path, rels: &[PathBuf]) -> bool {
    if reload.changes.folder_tally_repo.borrow().as_deref() != Some(repo) {
        return false;
    }
    if rels.len() == 1 && tree_current_is_dir(reload, &rels[0]) {
        return reload.changes.folder_tally_rel.borrow().as_deref() == Some(rels[0].as_path());
    }
    same_tally_rels(reload.changes.file_size_rels.borrow().as_slice(), rels)
}

fn spawn_properties_tally(reload: &HistoryReload, repo: &Path, rels: &[PathBuf], gen: u64) {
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
    let reload = reload.clone();
    let repo = repo.to_path_buf();
    let rels = rels.to_vec();
    child.communicate_utf8_async(None, None::<&gio::Cancellable>, move |result| {
        if reload.changes.properties_tally_gen.get() != gen {
            return;
        }
        let Ok((Some(text), _)) = result else {
            return;
        };
        let Some(tally) = workdir::parse_folder_tally_output(text.as_str()) else {
            return;
        };
        remember_selection_tally(&reload, &repo, &rels, &tally);
    });
}

fn show_files_empty(reload: &HistoryReload) {
    cancel_folder_tally(reload);
    present_repository_data(reload);
}

fn repository_page_current(reload: &HistoryReload) -> bool {
    if reload.opened_repo.borrow().is_none() {
        return false;
    }
    let picks_empty = reload.changes.tree_picks.borrow().is_empty();
    if !picks_empty {
        return false;
    }
    if reload.editor.current_rel().is_some() || reload.editor.compare_showing() {
        return false;
    }
    reload.editor.empty_page_title() == editor::EditorPane::REPO_DATA_TITLE
}

fn cancel_repo_tally(reload: &HistoryReload) {
    let child = reload.changes.repo_tally_child.borrow_mut().take();
    if let Some(child) = child {
        child.force_exit();
    }
    reload.changes.repo_tally_repo.borrow_mut().take();
    let gen = reload.changes.repo_tally_gen.get().wrapping_add(1);
    reload.changes.repo_tally_gen.set(gen);
}

fn clear_repository_tally(reload: &HistoryReload) {
    reload.changes.repo_tally_cache.borrow_mut().take();
    reload.changes.repo_deep_hits.replace(None);
    cancel_repo_tally(reload);
    cancel_repo_deep(reload);
    close_repo_load_dialog(reload);
}

fn present_repository_data(reload: &HistoryReload) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        clear_repository_tally(reload);
        let (title, body) = tree_empty_copy();
        reload.editor.show_none(title, body);
        return;
    };
    let cached = reload.changes.repo_tally_cache.borrow().clone();
    if let Some((path, tally)) = cached {
        if path == repo {
            paint_repository_page(reload, Some(&tally), false);
            return;
        }
        reload.changes.repo_tally_cache.borrow_mut().take();
    }
    let same_repo = reload.changes.repo_tally_repo.borrow().as_deref() == Some(repo.as_path());
    let running = reload.changes.repo_tally_child.borrow().is_some() && same_repo;
    if !running {
        cancel_repo_tally(reload);
        spawn_repo_tally(reload, &repo);
    }
    if reload.editor.empty_page_title() != editor::EditorPane::REPO_DATA_TITLE {
        paint_repository_page(reload, None, false);
    }
}

fn repo_find_query(reload: &HistoryReload) -> workdir::RepoFindQuery {
    let name = reload.changes.repo_find_name.borrow().clone();
    let from = reload.changes.repo_find_from.borrow().clone();
    let to = reload.changes.repo_find_to.borrow().clone();
    let deep_hits = reload.changes.repo_deep_hits.borrow().clone();
    let deep_text = reload.changes.repo_find_deep.borrow().clone();
    workdir::RepoFindQuery {
        name,
        line_kind: reload.changes.repo_find_line_kind.get(),
        longest_over: reload.changes.repo_find_longest.get(),
        lines_over: reload.changes.repo_find_lines.get(),
        size_kind: reload.changes.repo_find_size_kind.get(),
        min_bytes: reload.changes.repo_find_min_bytes.get(),
        min_characters: reload.changes.repo_find_min_characters.get(),
        sort: reload.changes.repo_find_sort.get(),
        modified_from: workdir::parse_repo_day_bounds(&from).map(|(start, _)| start),
        modified_to: workdir::parse_repo_day_bounds(&to).map(|(_, end)| end),
        deep_hits,
        deep_text,
    }
}

fn paint_repository_page(
    reload: &HistoryReload,
    tally: Option<&workdir::RepoTally>,
    keep_search: bool,
) {
    let _ = keep_search;
    let stay = reload.editor.repo_search_showing();
    match tally {
        Some(tally) => reload.editor.show_repo_counts(tally),
        None => reload.editor.show_repo_loading(),
    }
    ensure_repo_search_button(reload);
    ensure_repo_copy_action(reload);
    if stay {
        ensure_repo_search(reload);
        reload.editor.show_repo_search();
        reload.editor.set_repo_copy_ready(true, tally.is_some());
        refill_repo_find(reload);
    }
}

fn ensure_repo_search_button(reload: &HistoryReload) {
    let button = reload.editor.repo_search_open_button();
    if button.has_css_class("repo-search-armed") {
        return;
    }
    button.add_css_class("repo-search-armed");
    let reload_open = reload.clone();
    button.connect_clicked(move |_| open_repo_search(&reload_open));
}

fn ensure_repo_copy_action(reload: &HistoryReload) {
    let Some(button) = reload.editor.repo_copy_button_opt() else {
        return;
    };
    if button.has_css_class("repo-copy-armed") {
        return;
    }
    button.add_css_class("repo-copy-armed");
    let reload_copy = reload.clone();
    button.connect_clicked(move |_| copy_repo_report(&reload_copy));
}

fn copy_repo_report(reload: &HistoryReload) {
    let cached = reload.changes.repo_tally_cache.borrow().clone();
    let Some((root, tally)) = cached else {
        return;
    };
    let searching = reload.editor.repo_search_showing();
    let (text, toast) = if searching {
        let query = repo_find_query(reload);
        let shown = workdir::filter_repo_files(&tally.rows, &query).len();
        let rows = if shown == 1 { "row" } else { "rows" };
        (
            workdir::repo_search_markdown(&root, &tally, &query),
            format!("Copied {shown} {rows} as Markdown"),
        )
    } else {
        (
            workdir::repo_data_markdown(&tally),
            "Copied repository data as Markdown".to_string(),
        )
    };
    paste_markdown(reload, &text, &toast);
}

fn paste_markdown(reload: &HistoryReload, text: &str, toast: &str) {
    if let Some(display) = gtk::gdk::Display::default() {
        display.clipboard().set_text(text);
    }
    let toast = adw::Toast::new(toast);
    toast.set_timeout(2);
    reload.overlay.add_toast(toast);
}

/// Hide Tools for search without recording a user close.
/// The document inset is set aside until search leaves.
pub(crate) fn conceal_tools_for_repo_search(reload: &HistoryReload) {
    if reload.tools_split.shows_sidebar() {
        reload.ignore_tools.set(true);
        reload.tools_split.set_show_sidebar(false);
        reload.ignore_tools.set(false);
    }
    let document = {
        let slot = reload.preview.editor_slide.borrow();
        slot.clone()
    };
    reload.editor.park_tools_inset_for_search(document);
}

/// Remember Tools, then close it outside an ultra-wide room.
fn hold_tools_for_repo_search(reload: &HistoryReload) {
    if reload.repo_search_tools.borrow().is_some() {
        return;
    }
    let hold = RepoSearchToolsHold {
        mode: reload.tools_mode.get(),
        progress: reload.preview.slide_progress.get(),
        latch: reload.tools_wide_closed_latch.get(),
        sidebar: reload.tools_split.shows_sidebar(),
    };
    reload.repo_search_tools.replace(Some(hold));
    if !reload.tools_wide_room.get() {
        conceal_tools_for_repo_search(reload);
    }
}

/// Put back the Tools snapshot taken when search opened.
fn release_tools_for_repo_search(reload: &HistoryReload) {
    let Some(hold) = reload.repo_search_tools.take() else {
        return;
    };
    reload.tools_mode.set(hold.mode);
    reload.tools_wide_closed_latch.set(hold.latch);
    reload.preview.slide_progress.set(hold.progress);
    if reload.tools_split.shows_sidebar() != hold.sidebar {
        reload.ignore_tools.set(true);
        reload.tools_split.set_show_sidebar(hold.sidebar);
        reload.ignore_tools.set(false);
    }
    let document = {
        let slot = reload.preview.editor_slide.borrow();
        slot.clone()
    };
    reload
        .editor
        .restore_tools_inset_after_search(document, hold.progress);
}

fn repo_search_window(reload: &HistoryReload) -> Option<adw::ApplicationWindow> {
    reload
        .overlay
        .root()
        .and_then(|root| root.downcast::<adw::ApplicationWindow>().ok())
}

/// Escape on Filter files while the parameter cover is open.
fn repo_search_filter_escape(reload: &HistoryReload) -> glib::Propagation {
    let page = reload
        .changes
        .repo_search_cover
        .visible_child_name()
        .map(|name| name.to_string());
    if page.as_deref() != Some("parameters") {
        return glib::Propagation::Proceed;
    }
    let text = reload.changes.tree_filter.text().to_string();
    if text.is_empty() {
        close_repo_search(reload);
    } else {
        reload.changes.tree_filter.set_text("");
    }
    glib::Propagation::Stop
}

/// The Files switch follows the search page. Parameters cover the tree while it is open.
fn follow_repo_search(reload: &HistoryReload, showing: bool) {
    reload.changes.repo_tree_linked.set(false);
    reload
        .changes
        .tree_filter
        .remove_css_class("repo-tree-linked");
    if reload.changes.repo_tree_sync.is_active() != showing {
        reload.changes.repo_sync_hold.set(true);
        reload.changes.repo_tree_sync.set_active(showing);
        reload.changes.repo_sync_hold.set(false);
    }
    let animate = reload
        .changes
        .repo_search_cover
        .settings()
        .is_gtk_enable_animations();
    reload
        .changes
        .repo_search_cover
        .set_transition_type(github_account_stack_transition(animate));
    if showing {
        hold_tools_for_repo_search(reload);
        if let Some(window) = repo_search_window(reload) {
            if let Some(app) = window.application() {
                app.set_accels_for_action("win.md-nav-back", &[]);
                app.set_accels_for_action("win.version-older", &[]);
            }
        }
        let text = reload.changes.tree_filter.text().to_string();
        let current = reload.changes.repo_find_name.borrow().clone();
        if current != text {
            reload.changes.repo_find_name.replace(text);
        }
        reload
            .changes
            .repo_search_cover
            .set_visible_child_name("parameters");
    } else {
        reload
            .changes
            .repo_search_cover
            .set_visible_child_name("files");
        schedule_tree_filter(reload);
        if let Some(window) = repo_search_window(reload) {
            sync_version_step_accels(&window, reload.editor.versions.is_active());
        }
        release_tools_for_repo_search(reload);
    }
}

/// Cover the current preview. A dirty file stays open underneath.
fn reveal_linked_search(reload: &HistoryReload) -> bool {
    open_repo_search(reload);
    true
}

fn open_repo_search(reload: &HistoryReload) {
    ensure_repo_search(reload);
    let showing = reload.editor.repo_search_showing();
    let ready = reload.changes.repo_tally_cache.borrow().is_some();
    // Search is already up and the census is cached. The preview signal does
    // not fire again, so the wait page would stay in front of the table.
    if !(showing && ready) {
        show_repo_search_wait(reload);
    }
    reload.editor.show_repo_search();
    reload.editor.set_repo_copy_ready(true, ready);
    if ready {
        return;
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let already = {
        let child = reload.changes.repo_tally_child.borrow();
        let tally_repo = reload.changes.repo_tally_repo.borrow();
        child.is_some() && tally_repo.as_deref() == Some(repo.as_path())
    };
    if !already {
        spawn_repo_tally(reload, &repo);
    }
}

fn close_repo_search(reload: &HistoryReload) {
    reload.editor.park_repo_on_data();
    reload.editor.focus_covered_preview();
}

fn show_repo_search_wait(reload: &HistoryReload) {
    let Some(widgets) = reload.changes.repo_search_widgets.borrow().clone() else {
        return;
    };
    widgets.results.set_visible_child_name("wait");
}

/// The preview has switched. Fill the table on the next idle.
fn schedule_repo_search_fill(reload: &HistoryReload) {
    let reload = reload.clone();
    glib::idle_add_local_once(move || {
        if reload.editor.repo_search_showing() {
            refill_repo_find(&reload);
        }
    });
}

/// Search has left. Restore the Files list on the next idle.
fn schedule_repo_search_restore(reload: &HistoryReload) {
    let reload = reload.clone();
    glib::idle_add_local_once(move || {
        if reload.editor.repo_search_showing() {
            return;
        }
        let filtering = reload.changes.files_link_keep.borrow().is_some();
        if filtering {
            apply_tree_rows(&reload);
        }
    });
}

/// Build the hidden sheet once the census is cached, off the open click.
fn schedule_repo_search_build(reload: &HistoryReload) {
    if reload.editor.repo_search_host().first_child().is_some() {
        return;
    }
    let reload = reload.clone();
    glib::idle_add_local_once(move || {
        let open = reload.opened_repo.borrow().is_some();
        if open {
            ensure_repo_search(&reload);
        }
    });
}

/// 78rem at the document 11pt size. The Files markdown column is 46rem.
const REPO_SEARCH_EVEN_SPLIT_PT: i32 = 78 * 11;
const REPO_SEARCH_LIST_SHARE: f64 = 2.0 / 3.0;
const REPO_SEARCH_PREVIEW_SHARE: f64 = 1.0 / 3.0;
const REPO_SEARCH_EVEN_SHARE: f64 = 0.5;
const REPO_SEARCH_SPLIT_SLIDE_MS: u32 = 220;
/// The pointer rests this long before its side becomes the wide one.
const REPO_SEARCH_REST_MS: u64 = 100;
/// After a selection changes the side, rest and the selection's own scroll wait this long.
const REPO_SEARCH_REST_HOLD_MS: u64 = 2_000;

fn repo_search_even_px(widget: &gtk::Widget) -> i32 {
    let settings = widget.settings();
    adw::LengthUnit::Pt
        .to_px(f64::from(REPO_SEARCH_EVEN_SPLIT_PT), Some(&settings))
        .round()
        .max(1.0) as i32
}

/// Even half at `even_px` and above. Leaving stays even through the
/// [`pane::TOOLS_WIDE_LEAVE_PX`] band so a resize on the boundary does not flip.
fn repo_search_split_even(column_px: i32, even_px: i32, currently_even: bool) -> bool {
    if column_px <= 0 || even_px <= 0 {
        return false;
    }
    if currently_even {
        column_px >= even_px.saturating_sub(pane::TOOLS_WIDE_LEAVE_PX)
    } else {
        column_px >= even_px
    }
}

fn repo_search_list_share(even: bool, preview: bool) -> f64 {
    if even {
        REPO_SEARCH_EVEN_SHARE
    } else if preview {
        REPO_SEARCH_PREVIEW_SHARE
    } else {
        REPO_SEARCH_LIST_SHARE
    }
}

/// One slide between the two weighted widths. Crossing the even half snaps.
fn repo_search_split_slides(was_even: bool, even: bool, from: f64, to: f64) -> bool {
    !was_even && !even && (from - to).abs() > 0.001
}

/// Figure columns stay while the list is wide or the split is an even half.
fn repo_search_figures_shown(even: bool, preview: bool) -> bool {
    even || !preview
}

mod repo_search_split_layout {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use adw::prelude::*;
    use gtk::glib;
    use gtk::subclass::prelude::*;

    #[derive(Default)]
    pub struct RepoSearchSplitLayout {
        pub share: RefCell<Option<Rc<Cell<f64>>>>,
        pub bar: gtk::glib::WeakRef<gtk::Widget>,
        pub even: Cell<bool>,
        pub preview: Cell<bool>,
        pub anim_gen: Cell<u64>,
        pub anim: RefCell<Option<adw::TimedAnimation>>,
        pub rest_gen: Cell<u64>,
        pub rest_preview: Cell<bool>,
        pub rest_source: RefCell<Option<glib::SourceId>>,
        pub scroll_quiet: Cell<bool>,
        pub pointer_at: Cell<Option<(f64, f64)>>,
        pub pointer_moved: Cell<bool>,
        pub pointer_inside: Cell<Option<bool>>,
        pub rest_hold: Cell<bool>,
        pub rest_hold_gen: Cell<u64>,
        pub rest_hold_source: RefCell<Option<glib::SourceId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for RepoSearchSplitLayout {
        const NAME: &'static str = "GitManagerRepoSearchSplitLayout";
        type Type = super::RepoSearchSplitLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for RepoSearchSplitLayout {}

    impl LayoutManagerImpl for RepoSearchSplitLayout {
        fn measure(
            &self,
            widget: &gtk::Widget,
            orientation: gtk::Orientation,
            for_size: i32,
        ) -> (i32, i32, i32, i32) {
            // A long source line requests its full width inside the scroller.
            // Publishing that here would grow the window.
            if orientation == gtk::Orientation::Horizontal {
                return (0, 0, -1, -1);
            }
            let mut min = 0;
            let mut nat = 0;
            let mut child = widget.first_child();
            while let Some(node) = child {
                let next = node.next_sibling();
                if node.should_layout() {
                    let (child_min, child_nat, _, _) = node.measure(orientation, for_size);
                    min = min.max(child_min);
                    nat = nat.max(child_nat);
                }
                child = next;
            }
            (min, nat.max(min), -1, -1)
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, baseline: i32) {
            if width > 1 {
                let even_px = super::repo_search_even_px(widget);
                let was = self.even.get();
                let even = super::repo_search_split_even(width, even_px, was);
                if even != was {
                    self.even.set(even);
                    self.anim_gen.set(self.anim_gen.get().wrapping_add(1));
                    if let Some(anim) = self.anim.borrow_mut().take() {
                        anim.pause();
                    }
                    let target = super::repo_search_list_share(even, self.preview.get());
                    let layout = self.obj();
                    layout.clear_frozen(widget);
                    layout.publish_fraction(target);
                    layout.sync_figures(widget);
                }
            }
            let fraction = self
                .share
                .borrow()
                .as_ref()
                .map(|share| share.get())
                .unwrap_or(super::REPO_SEARCH_LIST_SHARE)
                .clamp(0.0, 1.0);
            let layout = self.obj();
            layout.place_children(widget, width, height, baseline, fraction);
            layout.publish_fraction(fraction);
        }
    }
}

glib::wrapper! {
    pub struct RepoSearchSplitLayout(ObjectSubclass<repo_search_split_layout::RepoSearchSplitLayout>)
        @extends gtk::LayoutManager;
}

mod repo_search_split_widget {
    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    #[derive(Default)]
    pub struct RepoSearchSplit;

    #[glib::object_subclass]
    impl ObjectSubclass for RepoSearchSplit {
        const NAME: &'static str = "GitManagerRepoSearchSplit";
        type Type = super::RepoSearchSplit;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for RepoSearchSplit {
        fn dispose(&self) {
            let obj = self.obj();
            while let Some(child) = obj.first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for RepoSearchSplit {}
}

glib::wrapper! {
    pub struct RepoSearchSplit(ObjectSubclass<repo_search_split_widget::RepoSearchSplit>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

mod repo_search_clip {
    use std::cell::Cell;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    #[derive(Default)]
    pub struct RepoSearchClip {
        /// Content width held for the slide. Zero follows the clip.
        pub frozen: Cell<i32>,
        /// The preview sticks to the outer edge while the clip grows.
        pub end: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for RepoSearchClip {
        const NAME: &'static str = "GitManagerRepoSearchClip";
        type Type = super::RepoSearchClip;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for RepoSearchClip {
        fn dispose(&self) {
            let obj = self.obj();
            while let Some(child) = obj.first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for RepoSearchClip {
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            if orientation == gtk::Orientation::Horizontal {
                return (0, 0, -1, -1);
            }
            let widget = self.obj();
            let Some(child) = widget.first_child() else {
                return (0, 0, -1, -1);
            };
            let frozen = self.frozen.get();
            if frozen > 1 {
                let height = child.height().max(0);
                if height > 0 {
                    return (height, height, -1, -1);
                }
            }
            child.measure(orientation, for_size)
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            let widget = self.obj();
            let Some(child) = widget.first_child() else {
                return;
            };
            let frozen = self.frozen.get();
            let child_w = if frozen > 1 { frozen } else { width };
            let x = if self.end.get() { width - child_w } else { 0 };
            let transform = if x == 0 {
                None
            } else {
                Some(
                    gtk::gsk::Transform::new().translate(&gtk::graphene::Point::new(x as f32, 0.0)),
                )
            };
            child.allocate(child_w.max(0), height, baseline, transform);
        }
    }
}

glib::wrapper! {
    pub struct RepoSearchClip(ObjectSubclass<repo_search_clip::RepoSearchClip>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl RepoSearchClip {
    fn new(end: bool) -> Self {
        let clip: Self = glib::Object::new();
        clip.set_hexpand(true);
        clip.set_vexpand(true);
        clip.set_overflow(gtk::Overflow::Hidden);
        clip.imp().end.set(end);
        clip
    }

    fn set_child(&self, child: &impl IsA<gtk::Widget>) {
        child.set_parent(self);
    }

    fn frozen(&self) -> i32 {
        self.imp().frozen.get()
    }

    fn set_frozen(&self, width: i32) {
        self.imp().frozen.set(width);
    }
}

impl RepoSearchSplit {
    fn new(layout: RepoSearchSplitLayout) -> Self {
        let split: Self = glib::Object::new();
        split.set_layout_manager(Some(layout));
        split.set_hexpand(true);
        split.set_vexpand(true);
        split.set_overflow(gtk::Overflow::Hidden);
        split
    }

    fn append(&self, child: &impl IsA<gtk::Widget>) {
        child.set_parent(self);
    }
}

impl RepoSearchSplitLayout {
    fn new(share: Rc<Cell<f64>>, bar: &gtk::Widget) -> Self {
        let layout: Self = glib::Object::new();
        let imp = layout.imp();
        imp.share.replace(Some(share));
        imp.bar.set(Some(bar));
        layout
    }

    fn publish_fraction(&self, value: f64) {
        let imp = self.imp();
        let share = imp.share.borrow().clone();
        if let Some(share) = share {
            share.set(value);
        }
        let bar = imp.bar.upgrade();
        if let Some(bar) = bar {
            if let Some(layout) = bar
                .layout_manager()
                .and_then(|manager| manager.downcast::<RepoSearchBarLayout>().ok())
            {
                layout.set_fraction(value);
                // The overlay keeps the bar's rectangle, so GTK skips a new
                // allocate. Place the two halves from the fraction directly.
                layout.apply(&bar);
            } else {
                bar.queue_allocate();
            }
        }
    }

    fn sync_figures(&self, split: &gtk::Widget) {
        let shown = repo_search_figures_shown(self.imp().even.get(), self.imp().preview.get());
        sync_repo_search_figures(split, shown);
    }

    fn set_preview_side(&self, clock: &gtk::Widget, preview: bool) {
        if self.imp().preview.replace(preview) == preview {
            return;
        }
        self.sync_figures(clock);
        self.retarget(clock);
    }

    fn retarget(&self, clock: &gtk::Widget) {
        let imp = self.imp();
        let even = imp.even.get();
        let target = repo_search_list_share(even, imp.preview.get());
        let from = imp
            .share
            .borrow()
            .as_ref()
            .map(|share| share.get())
            .unwrap_or(REPO_SEARCH_LIST_SHARE);
        let slides = repo_search_split_slides(even, even, from, target);
        let gen = imp.anim_gen.get().wrapping_add(1);
        imp.anim_gen.set(gen);
        if let Some(anim) = imp.anim.borrow_mut().take() {
            anim.pause();
        }
        if !slides || !clock.is_mapped() {
            self.clear_frozen(clock);
            self.publish_fraction(target);
            let width = clock.width();
            let height = clock.height();
            if width > 1 && height > 0 {
                self.place_children(clock, width, height, -1, target);
            }
            self.layout_changed();
            return;
        }
        let layout = self.clone();
        let clock_tick = clock.clone();
        let callback = adw::CallbackAnimationTarget::new(move |value| {
            if layout.imp().anim_gen.get() != gen {
                return;
            }
            layout.slide_tick(&clock_tick, value);
        });
        let anim =
            adw::TimedAnimation::new(clock, from, target, REPO_SEARCH_SPLIT_SLIDE_MS, callback);
        let layout_done = self.clone();
        let clock_done = clock.clone();
        anim.connect_done(move |_| {
            if layout_done.imp().anim_gen.get() != gen {
                return;
            }
            layout_done.slide_done(&clock_done);
        });
        anim.play();
        imp.anim.replace(Some(anim));
    }

    fn disarm_rest(&self) {
        let imp = self.imp();
        imp.rest_gen.set(imp.rest_gen.get().wrapping_add(1));
        if let Some(id) = imp.rest_source.borrow_mut().take() {
            id.remove();
        }
    }

    fn arm_rest(&self, split: &gtk::Widget, preview: bool) {
        self.disarm_rest();
        let gen = self.imp().rest_gen.get();
        self.imp().rest_preview.set(preview);
        let layout = self.clone();
        let split = split.clone();
        let id =
            glib::timeout_add_local_once(Duration::from_millis(REPO_SEARCH_REST_MS), move || {
                if layout.imp().rest_gen.get() != gen {
                    return;
                }
                layout.imp().rest_source.borrow_mut().take();
                if repo_search_preview_waiting(&split) || layout.imp().rest_hold.get() {
                    return;
                }
                let preview = layout.imp().rest_preview.get();
                layout.set_preview_side(&split, preview);
            });
        self.imp().rest_source.replace(Some(id));
    }

    /// Move the two halves. Their contents keep the width they had when the
    /// slide began, so a tick does not measure or reflow them.
    fn slide_tick(&self, split: &gtk::Widget, value: f64) {
        self.freeze_sides(split);
        self.publish_fraction(value);
        let width = split.width();
        let height = split.height();
        if width > 1 && height > 0 {
            self.place_children(split, width, height, -1, value);
        }
    }

    /// Allocate both halves at the final width. This is the one reflow.
    ///
    /// The last tick already moved the clips to this rectangle. GTK skips
    /// `allocate` when the rectangle is unchanged, so the clips are marked
    /// first and then placed again. Their contents take the final width once.
    fn slide_done(&self, split: &gtk::Widget) {
        self.clear_frozen(split);
        let target = repo_search_list_share(self.imp().even.get(), self.imp().preview.get());
        self.publish_fraction(target);
        let width = split.width();
        let height = split.height();
        if width > 1 && height > 0 {
            let mut child = split.first_child();
            while let Some(node) = child {
                let next = node.next_sibling();
                node.queue_allocate();
                child = next;
            }
            self.place_children(split, width, height, -1, target);
        }
    }

    fn place_children(
        &self,
        widget: &gtk::Widget,
        width: i32,
        height: i32,
        baseline: i32,
        fraction: f64,
    ) {
        let fraction = fraction.clamp(0.0, 1.0);
        let list_w = (f64::from(width.max(0)) * fraction).round() as i32;
        let list_w = list_w.clamp(0, width.max(0));
        let preview_w = width.saturating_sub(list_w);
        let mut list = None;
        let mut preview = None;
        let mut child = widget.first_child();
        while let Some(node) = child {
            let next = node.next_sibling();
            if node.should_layout() {
                if list.is_none() {
                    list = Some(node);
                } else if preview.is_none() {
                    preview = Some(node);
                }
            }
            child = next;
        }
        let Some(list) = list else {
            return;
        };
        let rtl = widget.direction() == gtk::TextDirection::Rtl;
        let (list_x, preview_x) = if rtl { (preview_w, 0) } else { (0, list_w) };
        let place = |node: &gtk::Widget, x: i32, node_w: i32| {
            let transform = if x == 0 {
                None
            } else {
                Some(
                    gtk::gsk::Transform::new().translate(&gtk::graphene::Point::new(x as f32, 0.0)),
                )
            };
            node.allocate(node_w, height, baseline, transform);
        };
        place(&list, list_x, list_w);
        if let Some(preview) = preview {
            place(&preview, preview_x, preview_w);
        }
    }

    fn freeze_sides(&self, split: &gtk::Widget) {
        let mut child = split.first_child();
        while let Some(node) = child {
            let next = node.next_sibling();
            if let Some(clip) = node.downcast_ref::<RepoSearchClip>() {
                if clip.frozen() <= 1 {
                    if let Some(inner) = node.first_child() {
                        let width = inner.width();
                        if width > 1 {
                            clip.set_frozen(width);
                        }
                    }
                }
            }
            child = next;
        }
    }

    fn clear_frozen(&self, split: &gtk::Widget) {
        let mut child = split.first_child();
        while let Some(node) = child {
            let next = node.next_sibling();
            if let Some(clip) = node.downcast_ref::<RepoSearchClip>() {
                clip.set_frozen(0);
            }
            child = next;
        }
    }

    #[cfg(test)]
    fn finish_rest(&self, split: &gtk::Widget) -> bool {
        let id = self.imp().rest_source.borrow_mut().take();
        let Some(id) = id else {
            return false;
        };
        id.remove();
        self.imp()
            .rest_gen
            .set(self.imp().rest_gen.get().wrapping_add(1));
        if repo_search_preview_waiting(split) || self.imp().rest_hold.get() {
            return true;
        }
        let preview = self.imp().rest_preview.get();
        self.set_preview_side(split, preview);
        true
    }

    fn disarm_hold(&self) {
        let imp = self.imp();
        imp.rest_hold_gen
            .set(imp.rest_hold_gen.get().wrapping_add(1));
        if let Some(id) = imp.rest_hold_source.borrow_mut().take() {
            id.remove();
        }
    }

    /// A selection just chose this side. Rest does not move the split until the
    /// hold ends, and a pointer move during it is only remembered.
    fn begin_rest_hold(&self, split: &gtk::Widget) {
        self.disarm_hold();
        let imp = self.imp();
        imp.rest_hold.set(true);
        imp.pointer_moved.set(false);
        let gen = imp.rest_hold_gen.get();
        let layout = self.clone();
        let split = split.clone();
        let id = glib::timeout_add_local_once(
            Duration::from_millis(REPO_SEARCH_REST_HOLD_MS),
            move || {
                if layout.imp().rest_hold_gen.get() != gen {
                    return;
                }
                layout.imp().rest_hold_source.borrow_mut().take();
                layout.complete_rest_hold(&split);
            },
        );
        imp.rest_hold_source.replace(Some(id));
    }

    fn complete_rest_hold(&self, split: &gtk::Widget) {
        let moved = self.imp().pointer_moved.get();
        let inside = self.imp().pointer_inside.get();
        self.imp().rest_hold.set(false);
        self.disarm_rest();
        if let Some(preview) = inside.filter(|_| moved) {
            self.arm_rest(split, preview);
        }
    }

    #[cfg(test)]
    fn finish_hold(&self, split: &gtk::Widget) -> bool {
        let id = self.imp().rest_hold_source.borrow_mut().take();
        let Some(id) = id else {
            return false;
        };
        id.remove();
        self.imp()
            .rest_hold_gen
            .set(self.imp().rest_hold_gen.get().wrapping_add(1));
        self.complete_rest_hold(split);
        true
    }
}

fn repo_search_layout(from: &gtk::Widget) -> Option<(gtk::Widget, RepoSearchSplitLayout)> {
    let mut current = Some(from.clone());
    while let Some(widget) = current {
        let layout = widget
            .layout_manager()
            .and_then(|manager| manager.downcast::<RepoSearchSplitLayout>().ok());
        if let Some(layout) = layout {
            return Some((widget, layout));
        }
        current = widget.parent();
    }
    None
}

fn repo_search_weight(from: &gtk::Widget, preview: bool) {
    let Some((widget, layout)) = repo_search_layout(from) else {
        return;
    };
    layout.disarm_rest();
    layout.set_preview_side(&widget, preview);
}

fn repo_search_preview_waiting(from: &gtk::Widget) -> bool {
    let Some((split, _)) = repo_search_layout(from) else {
        return false;
    };
    find_child_named(&split, "repo-search-preview")
        .and_then(|widget| widget.downcast::<gtk::Stack>().ok())
        .is_some_and(|stack| stack.visible_child_name().as_deref() == Some("empty"))
}

/// One source-view search, the same kind the editor Find bar uses, plus the
/// markdown host those words refresh. The context stays off the buffer.
fn sync_repo_search_term_marks(text: &str) {
    let words = workdir::repo_search_terms(text);
    let pulled = REPO_SEARCH_TERM_MARK.with(|slot| {
        let slot = slot.borrow();
        slot.as_ref().map(|mark| {
            (
                mark.settings.clone(),
                mark.context.clone(),
                mark.nav.clone(),
            )
        })
    });
    let Some((settings, context, nav)) = pulled else {
        return;
    };
    apply_repo_term_highlight(&settings, &context, &words);
    let paint = markdown_search_paint(&context.buffer());
    refresh_markdown_search(
        &nav.md_box,
        &words,
        paint.as_ref().map(|paint| paint.background.as_str()),
        paint.as_ref().map(|paint| paint.foreground.as_str()),
    );
}

fn repo_search_scroll_quiet(from: &gtk::Widget) -> bool {
    repo_search_layout(from).is_some_and(|(_, layout)| layout.imp().scroll_quiet.get())
}

#[cfg(test)]
fn repo_search_term_highlight_on() -> bool {
    REPO_SEARCH_TERM_MARK.with(|slot| {
        let slot = slot.borrow();
        slot.as_ref()
            .is_some_and(|mark| mark.context.is_highlight())
    })
}

#[cfg(test)]
fn repo_search_term_matches() -> Vec<String> {
    let context = REPO_SEARCH_TERM_MARK.with(|slot| {
        let slot = slot.borrow();
        slot.as_ref().map(|mark| mark.context.clone())
    });
    let Some(context) = context else {
        return Vec::new();
    };
    for _ in 0..40 {
        if context.occurrences_count() >= 0 {
            break;
        }
        if !glib::MainContext::default().iteration(false) {
            break;
        }
    }
    let buffer = context.buffer();
    let mut start = buffer.start_iter();
    let mut found = Vec::new();
    for _ in 0..32 {
        let Some((match_start, match_end, _)) = context.forward(&start) else {
            break;
        };
        if match_end.offset() <= start.offset() {
            break;
        }
        found.push(buffer.text(&match_start, &match_end, false).to_string());
        start = match_end;
        if start.is_end() {
            break;
        }
    }
    found
}

#[cfg(test)]
fn repo_search_finish_rest(from: &gtk::Widget) -> bool {
    repo_search_layout(from).is_some_and(|(widget, layout)| layout.finish_rest(&widget))
}

#[cfg(test)]
fn repo_search_finish_hold(from: &gtk::Widget) -> bool {
    repo_search_layout(from).is_some_and(|(widget, layout)| layout.finish_hold(&widget))
}

#[cfg(test)]
fn repo_search_arm_slide(split: &gtk::Widget, preview: bool) {
    if let Some((_, layout)) = repo_search_layout(split) {
        layout.imp().preview.set(preview);
    }
}

#[cfg(test)]
fn repo_search_slide_frame(split: &gtk::Widget, fraction: f64) -> bool {
    let Some((_, layout)) = repo_search_layout(split) else {
        return false;
    };
    layout.slide_tick(split, fraction);
    let width = split.width();
    let height = split.height();
    if width > 1 && height > 0 {
        split.allocate(width, height, -1, None);
    }
    true
}

#[cfg(test)]
fn repo_search_slide_settle(split: &gtk::Widget) -> bool {
    let Some((_, layout)) = repo_search_layout(split) else {
        return false;
    };
    layout.slide_done(split);
    let width = split.width();
    let height = split.height();
    if width > 1 && height > 0 {
        split.allocate(width, height, -1, None);
    }
    true
}

/// Screen position of the pointer. Widget coordinates change when a side slides
/// under a pointer that has not moved.
fn repo_search_screen_point(widget: &gtk::Widget, x: f64, y: f64) -> (f64, f64) {
    let local = gtk::graphene::Point::new(x as f32, y as f32);
    if let Some(root) = widget.root() {
        if let Some(point) = widget.compute_point(&root, &local) {
            return (f64::from(point.x()), f64::from(point.y()));
        }
    }
    (x, y)
}

/// A rest arms only after the screen position changes. The same position does not.
fn note_repo_search_pointer(widget: &gtk::Widget, preview: bool, x: f64, y: f64) {
    let Some((split, layout)) = repo_search_layout(widget) else {
        return;
    };
    let point = repo_search_screen_point(widget, x, y);
    let (first, same) = {
        let imp = layout.imp();
        imp.pointer_inside.set(Some(preview));
        let previous = imp.pointer_at.replace(Some(point));
        let same = previous.is_some_and(|previous| {
            (previous.0 - point.0).abs() <= 0.5 && (previous.1 - point.1).abs() <= 0.5
        });
        (previous.is_none(), same)
    };
    if first || same {
        return;
    }
    layout.imp().pointer_moved.set(true);
    layout.arm_rest(&split, preview);
}

fn leave_repo_search_pointer(widget: &gtk::Widget) {
    let Some((_, layout)) = repo_search_layout(widget) else {
        return;
    };
    layout.imp().pointer_inside.set(None);
    layout.disarm_rest();
}

fn note_repo_search_selection(from: &gtk::Widget) {
    if let Some((widget, layout)) = repo_search_layout(from) {
        layout.begin_rest_hold(&widget);
    }
}

/// A motion controller reports whether the pointer is inside that scrollbar.
fn repo_scrollbar_pointer(bar: &gtk::Widget) -> bool {
    let model = bar.observe_controllers();
    for index in 0..model.n_items() {
        let Some(motion) = model
            .item(index)
            .and_downcast::<gtk::EventControllerMotion>()
        else {
            continue;
        };
        if motion.contains_pointer() {
            return true;
        }
    }
    false
}

/// The selection's scroll-into-view is not a scrollbar drag.
fn repo_search_selection_scroll(from: &gtk::Widget, scroll: &gtk::ScrolledWindow) -> bool {
    if repo_scrollbar_pointer(&scroll.vscrollbar()) || repo_scrollbar_pointer(&scroll.hscrollbar())
    {
        return false;
    }
    repo_search_layout(from).is_some_and(|(_, layout)| layout.imp().rest_hold.get())
}

/// One rest timer for a side. Motion only restarts the wait. It does not allocate.
fn track_repo_search_rest(side: &impl IsA<gtk::Widget>, preview: bool) {
    let motion = gtk::EventControllerMotion::new();
    motion.set_propagation_phase(gtk::PropagationPhase::Capture);
    motion.connect_enter(move |controller, x, y| {
        let Some(widget) = controller.widget() else {
            return;
        };
        note_repo_search_pointer(&widget, preview, x, y);
    });
    motion.connect_motion(move |controller, x, y| {
        let Some(widget) = controller.widget() else {
            return;
        };
        note_repo_search_pointer(&widget, preview, x, y);
    });
    motion.connect_leave(move |controller| {
        let Some(widget) = controller.widget() else {
            return;
        };
        leave_repo_search_pointer(&widget);
    });
    side.upcast_ref::<gtk::Widget>().add_controller(motion);
}

fn bind_repo_search_wheel(side: &impl IsA<gtk::Widget>, preview: bool) {
    let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
    wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
    let target = side.clone().upcast::<gtk::Widget>();
    wheel.connect_scroll(move |_, _, _| {
        if !repo_search_preview_waiting(&target) {
            repo_search_weight(&target, preview);
        }
        glib::Propagation::Proceed
    });
    side.upcast_ref::<gtk::Widget>().add_controller(wheel);
}

mod repo_search_bar_layout {
    use std::cell::Cell;

    use gtk::glib;
    use gtk::graphene;
    use gtk::gsk;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    #[derive(Default)]
    pub struct RepoSearchBarLayout {
        pub fraction: Cell<f64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for RepoSearchBarLayout {
        const NAME: &'static str = "GitManagerRepoSearchBarLayout";
        type Type = super::RepoSearchBarLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for RepoSearchBarLayout {}

    impl LayoutManagerImpl for RepoSearchBarLayout {
        fn measure(
            &self,
            widget: &gtk::Widget,
            orientation: gtk::Orientation,
            for_size: i32,
        ) -> (i32, i32, i32, i32) {
            if orientation == gtk::Orientation::Horizontal {
                return (0, 0, -1, -1);
            }
            let mut min = 0;
            let mut nat = 0;
            let mut child = widget.first_child();
            while let Some(node) = child {
                let next = node.next_sibling();
                if node.should_layout() {
                    let (child_min, child_nat, _, _) = node.measure(orientation, for_size);
                    min = min.max(child_min);
                    nat = nat.max(child_nat);
                }
                child = next;
            }
            let pad = crate::editor::FILE_CHROME_TOP_PAD
                .saturating_add(crate::editor::FILE_CHROME_BOTTOM_PAD);
            let min = min.saturating_add(pad);
            let nat = nat.saturating_add(pad).max(min);
            (min, nat, -1, -1)
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, baseline: i32) {
            self.place(widget, width, height, baseline);
        }
    }

    impl RepoSearchBarLayout {
        pub(super) fn place(&self, widget: &gtk::Widget, width: i32, height: i32, baseline: i32) {
            let stored = self.fraction.get();
            let fraction = if stored <= 0.0 {
                super::REPO_SEARCH_LIST_SHARE
            } else {
                stored
            }
            .clamp(0.0, 1.0);
            let list_w = (f64::from(width.max(0)) * fraction).round() as i32;
            let list_w = list_w.clamp(0, width.max(0));
            let preview_w = width.saturating_sub(list_w);
            let mut lead = None;
            let mut open = None;
            let mut child = widget.first_child();
            while let Some(node) = child {
                let next = node.next_sibling();
                if node.should_layout() {
                    if lead.is_none() {
                        lead = Some(node);
                    } else if open.is_none() {
                        open = Some(node);
                    }
                }
                child = next;
            }
            let Some(lead) = lead else {
                return;
            };
            let rtl = widget.direction() == gtk::TextDirection::Rtl;
            let (lead_x, open_x) = if rtl { (preview_w, 0) } else { (0, list_w) };
            let place = |node: &gtk::Widget, x: i32, node_w: i32| {
                let (_, natural, _, _) = node.measure(gtk::Orientation::Vertical, node_w.max(0));
                let child_h = natural.max(0);
                let y = if height >= child_h {
                    (height - child_h) / 2
                } else {
                    0
                };
                let transform = if x == 0 && y == 0 {
                    None
                } else {
                    Some(gsk::Transform::new().translate(&graphene::Point::new(x as f32, y as f32)))
                };
                node.allocate(node_w, child_h, baseline, transform);
            };
            place(&lead, lead_x, list_w);
            if let Some(open) = open {
                place(&open, open_x, preview_w);
            }
        }
    }
}

glib::wrapper! {
    pub struct RepoSearchBarLayout(ObjectSubclass<repo_search_bar_layout::RepoSearchBarLayout>)
        @extends gtk::LayoutManager;
}

impl RepoSearchBarLayout {
    fn new(share: f64) -> Self {
        let layout: Self = glib::Object::new();
        layout.imp().fraction.set(share);
        layout
    }

    fn set_fraction(&self, fraction: f64) {
        self.imp().fraction.set(fraction);
    }

    fn apply(&self, bar: &gtk::Widget) {
        let width = bar.width();
        let height = bar.height();
        if width > 1 && height > 0 {
            self.imp().place(bar, width, height, -1);
        } else {
            bar.queue_allocate();
        }
    }
}

mod repo_search_bar_widget {
    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    #[derive(Default)]
    pub struct RepoSearchBar;

    #[glib::object_subclass]
    impl ObjectSubclass for RepoSearchBar {
        const NAME: &'static str = "GitManagerRepoSearchBar";
        type Type = super::RepoSearchBar;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for RepoSearchBar {
        fn dispose(&self) {
            let obj = self.obj();
            while let Some(child) = obj.first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for RepoSearchBar {}
}

glib::wrapper! {
    pub struct RepoSearchBar(ObjectSubclass<repo_search_bar_widget::RepoSearchBar>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl RepoSearchBar {
    fn new(layout: RepoSearchBarLayout) -> Self {
        let bar: Self = glib::Object::new();
        bar.set_layout_manager(Some(layout));
        bar.set_overflow(gtk::Overflow::Hidden);
        bar
    }

    fn append(&self, child: &impl IsA<gtk::Widget>) {
        child.set_parent(self);
    }
}

/// The file bar follows the search fraction. Copy and Close end the results side.
pub(crate) fn new_repo_search_file_bar(
    lead: &impl IsA<gtk::Widget>,
    open: &impl IsA<gtk::Widget>,
) -> (gtk::Widget, Rc<Cell<f64>>) {
    let share = Rc::new(Cell::new(REPO_SEARCH_LIST_SHARE));
    let bar = RepoSearchBar::new(RepoSearchBarLayout::new(share.get()));
    bar.append(lead);
    bar.append(open);
    bar.add_css_class("repo-search-file-bar");
    bar.set_hexpand(true);
    bar.set_valign(gtk::Align::Fill);
    bar.set_visible(false);
    (bar.upcast(), share)
}

fn set_repo_search_metrics_visible(line: &impl IsA<gtk::Widget>, shown: bool) {
    let line = line.upcast_ref::<gtk::Widget>();
    let mut child = line.first_child();
    let mut index = 0i32;
    while let Some(node) = child {
        let next = node.next_sibling();
        if index > 0 {
            node.set_visible(shown);
        }
        index += 1;
        child = next;
    }
}

/// Show or hide Characters, Lines, Longest, Size, and Modified.
/// The stored figure widths stay put.
fn sync_repo_search_figures(split: &gtk::Widget, shown: bool) {
    let Some(header) = find_child_named(split, "repo-search-header") else {
        return;
    };
    let share = header_column_share(&header);
    if share.figures_shown() == shown {
        return;
    }
    if let Some((_, layout)) = repo_search_layout(split) {
        layout.imp().scroll_quiet.set(true);
    }
    share.set_figures_shown(shown);
    set_repo_search_metrics_visible(&header, shown);
    if let Some(list) = find_child_named(split, "repo-search-list") {
        let mut row = list.first_child();
        while let Some(node) = row {
            let next = node.next_sibling();
            if let Some(line) = node.first_child() {
                set_repo_search_metrics_visible(&line, shown);
            }
            row = next;
        }
    }
    if let Some((_, layout)) = repo_search_layout(split) {
        layout.imp().scroll_quiet.set(false);
    }
    header.queue_resize();
}

fn find_child_named(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if root.widget_name() == name {
        return Some(root.clone());
    }
    let mut next = root.first_child();
    while let Some(child) = next {
        if let Some(found) = find_child_named(&child, name) {
            return Some(found);
        }
        next = child.next_sibling();
    }
    None
}

fn ensure_repo_search(reload: &HistoryReload) {
    let host = reload.editor.repo_search_host();
    if host.first_child().is_some() {
        return;
    }
    host.add_css_class("repo-data-find");
    let copy = gtk::Button::from_icon_name("edit-copy-symbolic");
    copy.add_css_class("flat");
    copy.add_css_class("repo-report-copy");
    copy.set_tooltip_text(Some("Copy as Markdown"));
    copy.set_halign(gtk::Align::End);
    copy.set_valign(gtk::Align::Center);
    copy.set_visible(false);
    copy.set_sensitive(false);
    reload.editor.remember_repo_copy_button(&copy);
    let line_kind_now = reload.changes.repo_find_line_kind.get();
    let longest = repo_find_spin(repo_line_number(reload, line_kind_now));
    longest.set_widget_name("repo-search-line");
    longest.set_halign(gtk::Align::End);
    let size_kind_now = reload.changes.repo_find_size_kind.get();
    let size = repo_find_spin(repo_size_number(reload, size_kind_now));
    size.set_widget_name("repo-search-size");
    size.set_halign(gtk::Align::End);
    let reset = gtk::Button::with_label("Reset");
    reset.add_css_class("flat");
    reset.set_widget_name("repo-search-reset");
    reset.set_halign(gtk::Align::Start);
    reset.set_visible(false);
    let sort = gtk::DropDown::from_strings(&[
        "Line length",
        "Lines",
        "File size",
        "Characters",
        "Name",
        "Modified Date",
        "Matches",
    ]);
    sort.set_widget_name("repo-search-sort");
    sort.set_hexpand(true);
    sort.set_selected(repo_find_sort_index(reload.changes.repo_find_sort.get()));
    let auto_sort = gtk::ToggleButton::builder()
        .icon_name("object-select-symbolic")
        .active(true)
        .tooltip_text("Sort automatically")
        .hexpand(false)
        .halign(gtk::Align::End)
        .valign(gtk::Align::Center)
        .build();
    auto_sort.add_css_class("flat");
    auto_sort.set_widget_name("repo-search-auto-sort");
    let reload_auto = reload.clone();
    auto_sort.connect_active_notify(move |button| {
        if !button.is_active() {
            clear_repo_find_sort_memory(&reload_auto);
        }
    });
    if let Some(settings) = reload.settings.as_ref() {
        let _bound = crate::settings::bind_active(
            settings,
            crate::settings::KEY_REPO_SEARCH_AUTO_SORT,
            &auto_sort,
            "active",
            false,
        );
    }
    let line_kind = gtk::DropDown::from_strings(&["Line length", "Lines"]);
    line_kind.set_widget_name("repo-search-line-kind");
    line_kind.set_hexpand(true);
    line_kind.set_selected(repo_line_kind_index(line_kind_now));
    let line_hint = repo_find_hint("repo-search-line-hint", repo_line_hint(line_kind_now));
    let size_kind = gtk::DropDown::from_strings(&["File size", "Characters"]);
    size_kind.set_widget_name("repo-search-size-kind");
    size_kind.set_hexpand(true);
    size_kind.set_selected(repo_size_kind_index(size_kind_now));
    let size_hint = repo_find_hint("repo-search-size-hint", repo_size_hint(size_kind_now));
    let count = gtk::Label::new(Some("0 of 0 files"));
    count.add_css_class("dim-label");
    count.add_css_class("caption");
    count.set_widget_name("repo-search-count");
    count.set_halign(gtk::Align::Start);
    let from = gtk::Entry::builder().placeholder_text("YYYY-MM-DD").build();
    from.set_widget_name("repo-search-from");
    from.set_hexpand(true);
    from.set_tooltip_text(Some(workdir::REPO_FIND_DAY_HINT));
    from.set_text(reload.changes.repo_find_from.borrow().as_str());
    let to = gtk::Entry::builder().placeholder_text("YYYY-MM-DD").build();
    to.set_widget_name("repo-search-to");
    to.set_hexpand(true);
    to.set_tooltip_text(Some(workdir::REPO_FIND_DAY_HINT));
    to.set_text(reload.changes.repo_find_to.borrow().as_str());
    let deep = gtk::Entry::builder()
        .placeholder_text(workdir::REPO_FIND_DEEP_SAMPLE)
        .build();
    deep.set_widget_name("repo-search-deep");
    deep.set_hexpand(true);
    let deep_now = reload.changes.repo_find_deep.borrow().clone();
    deep.set_text(&deep_now);
    sync_repo_search_clear_icon(&deep);
    sync_repo_find_line_spin(&longest, &deep_now);
    mark_repo_find_day(&from);
    mark_repo_find_day(&to);
    reload.editor.place_repo_search_file_bar(&count, &copy);
    let params = gtk::Box::new(gtk::Orientation::Vertical, 12);
    params.set_margin_top(12);
    params.set_margin_bottom(12);
    params.set_margin_start(12);
    params.set_margin_end(12);
    let sort_line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    sort_line.set_hexpand(true);
    sort.set_hexpand(true);
    auto_sort.set_hexpand(false);
    sort_line.append(&sort);
    sort_line.append(&auto_sort);
    params.append(&repo_find_caption("Sort", &sort_line));
    params.append(&repo_find_caption(workdir::REPO_FIND_DEEP_LABEL, &deep));
    params.append(&repo_find_pair(
        &repo_find_caption("From", &from),
        &repo_find_caption("To", &to),
    ));
    params.append(&repo_find_measure(&line_kind, &line_hint, &longest));
    params.append(&repo_find_measure(&size_kind, &size_hint, &size));
    params.append(&reset);
    let parameter_scroll = reload
        .changes
        .repo_search_cover
        .child_by_name("parameters")
        .and_then(|widget| widget.downcast::<gtk::ScrolledWindow>().ok())
        .expect("repo search parameters");
    parameter_scroll.set_child(Some(&params));

    let list = gtk::ListBox::new();
    list.set_widget_name("repo-search-list");
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.set_activate_on_single_click(false);
    list.add_css_class("repo-search-table");
    list.set_hexpand(true);
    let columns = RepoColumnShare::new();
    let (header, name_header, line_header, size_header, modified_header) =
        repo_find_header(&columns);
    sync_repo_find_line_header(&line_header, reload, &deep_now);
    set_repo_column_title(&size_header, repo_size_header(size_kind_now));
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    scroll.set_propagate_natural_width(false);
    scroll.set_propagate_natural_height(false);
    scroll.set_overlay_scrolling(true);
    scroll.set_hexpand(true);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&list));
    let header_scroll = gtk::ScrolledWindow::new();
    header_scroll.add_css_class("repo-search-header-scroll");
    header_scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
    header_scroll.set_propagate_natural_width(false);
    header_scroll.set_propagate_natural_height(false);
    header_scroll.set_overlay_scrolling(true);
    header_scroll.set_hexpand(true);
    header_scroll.set_vexpand(false);
    header_scroll.set_child(Some(&header));
    header_scroll.set_hadjustment(Some(&scroll.hadjustment()));
    header_scroll.hscrollbar().set_visible(false);
    let rows_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    rows_page.set_hexpand(true);
    rows_page.set_vexpand(true);
    rows_page.append(&header_scroll);
    rows_page.append(&scroll);
    let empty = gtk::Label::new(Some("No matching files"));
    empty.add_css_class("dim-label");
    empty.set_vexpand(true);
    let wait = gtk::Box::new(gtk::Orientation::Vertical, 0);
    wait.set_widget_name("repo-search-wait");
    wait.set_halign(gtk::Align::Center);
    wait.set_valign(gtk::Align::Center);
    wait.set_vexpand(true);
    let spinner = gtk::Spinner::new();
    spinner.start();
    wait.append(&spinner);
    let results = gtk::Stack::new();
    results.add_css_class("repo-search-results");
    results.set_transition_type(gtk::StackTransitionType::None);
    results.set_hexpand(true);
    results.set_vexpand(true);
    results.add_named(&rows_page, Some("rows"));
    results.add_named(&empty, Some("none"));
    results.add_named(&wait, Some("wait"));
    results.set_visible_child_name("wait");
    let preview_text = gtk::Label::new(Some("Select to preview"));
    preview_text.add_css_class("dim-label");
    preview_text.set_halign(gtk::Align::Center);
    preview_text.set_valign(gtk::Align::Center);
    preview_text.set_hexpand(true);
    preview_text.set_vexpand(true);
    preview_text.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    let preview_stack = gtk::Stack::new();
    preview_stack.set_widget_name("repo-search-preview");
    preview_stack.set_transition_type(gtk::StackTransitionType::None);
    preview_stack.set_hexpand(true);
    preview_stack.set_vexpand(true);
    preview_stack.add_named(&preview_text, Some("empty"));
    let preview_buf = sourceview5::Buffer::builder().build();
    crate::theme::bind_sourceview_scheme(&preview_buf);
    let preview_body = sourceview5::View::builder()
        .buffer(&preview_buf)
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .show_line_numbers(crate::settings::show_line_numbers(reload.settings.as_ref()))
        .highlight_current_line(false)
        .wrap_mode(gtk::WrapMode::None)
        .enable_snippets(false)
        .left_margin(REPO_SEARCH_PREVIEW_INSET)
        .right_margin(REPO_SEARCH_PREVIEW_INSET)
        .top_margin(REPO_SEARCH_PREVIEW_INSET)
        .bottom_margin(REPO_SEARCH_PREVIEW_INSET)
        .hexpand(true)
        .vexpand(true)
        .build();
    if let Some(settings) = reload.settings.clone() {
        if crate::settings::key_ready(&settings, crate::settings::KEY_SHOW_LINE_NUMBERS) {
            let numbers = preview_body.clone();
            settings.connect_changed(
                Some(crate::settings::KEY_SHOW_LINE_NUMBERS),
                move |settings, _| {
                    numbers
                        .set_show_line_numbers(crate::settings::show_line_numbers(Some(settings)));
                },
            );
        }
    }
    let text_scroll = gtk::ScrolledWindow::new();
    text_scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    text_scroll.set_propagate_natural_width(false);
    text_scroll.set_propagate_natural_height(false);
    text_scroll.set_hexpand(true);
    text_scroll.set_vexpand(true);
    text_scroll.set_child(Some(&preview_body));
    preview_stack.add_named(&text_scroll, Some("text"));
    let md_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    md_box.set_widget_name("repo-search-md");
    md_box.add_css_class("repo-md");
    md_box.set_hexpand(true);
    md_box.set_valign(gtk::Align::Start);
    let md_clamp = adw::Clamp::builder()
        .maximum_size(crate::editor::MD_PREVIEW_CLAMP_PT)
        .tightening_threshold(crate::editor::MD_PREVIEW_CLAMP_PT)
        .unit(adw::LengthUnit::Pt)
        .hexpand(true)
        .child(&md_box)
        .build();
    let md_scroll = gtk::ScrolledWindow::new();
    md_scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    md_scroll.set_propagate_natural_width(false);
    md_scroll.set_propagate_natural_height(false);
    md_scroll.set_hexpand(true);
    md_scroll.set_vexpand(true);
    md_scroll.set_child(Some(&md_clamp));
    preview_stack.add_named(&md_scroll, Some("markdown"));
    let markdown_nav = repo_search_markdown_nav(&md_box, &md_scroll);
    let term_settings = sourceview5::SearchSettings::new();
    let term_context = sourceview5::SearchContext::new(&preview_buf, Some(&term_settings));
    term_context.set_highlight(false);
    REPO_SEARCH_TERM_MARK.with(|slot| {
        slot.replace(Some(RepoSearchTermMark {
            settings: term_settings,
            context: term_context,
            nav: markdown_nav.clone(),
        }));
    });
    let search_media = crate::preview::media_view::MediaView::new();
    search_media.quiet_natural_size();
    let media_host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    media_host.set_hexpand(true);
    media_host.set_vexpand(true);
    preview_stack.add_named(&media_host, Some("media"));
    let binary_label = gtk::Label::new(None);
    binary_label.set_wrap(true);
    binary_label.set_halign(gtk::Align::Center);
    binary_label.set_valign(gtk::Align::Center);
    binary_label.set_hexpand(true);
    binary_label.set_vexpand(true);
    preview_stack.add_named(&binary_label, Some("fallback"));
    preview_stack.set_visible_child_name("empty");
    let open_row = gtk::Button::with_label("Open");
    open_row.set_widget_name("repo-search-open-row");
    open_row.set_tooltip_text(Some("Open"));
    open_row.set_sensitive(false);
    open_row.set_halign(gtk::Align::End);
    open_row.set_hexpand(true);
    open_row.set_valign(gtk::Align::Center);
    open_row.set_margin_end(crate::editor::FILE_CHROME_END_PAD);
    reload.editor.place_repo_search_open(&open_row);
    let preview = gtk::Box::new(gtk::Orientation::Vertical, 0);
    preview.set_hexpand(true);
    preview.set_vexpand(true);
    preview.append(&preview_stack);
    let split = RepoSearchSplit::new(RepoSearchSplitLayout::new(
        reload.editor.repo_search_share(),
        &reload.editor.repo_search_bar_widget(),
    ));
    let list_clip = RepoSearchClip::new(false);
    list_clip.add_css_class("pane-rule-start");
    list_clip.set_child(&results);
    let preview_clip = RepoSearchClip::new(true);
    preview_clip.set_child(&preview);
    split.append(&list_clip);
    split.append(&preview_clip);
    track_repo_search_rest(&list_clip, false);
    track_repo_search_rest(&preview_clip, true);
    bind_repo_search_wheel(&list_clip, false);
    bind_repo_search_wheel(&preview_clip, true);
    bind_repo_search_preview_scroll(&md_scroll, None);
    host.append(&split);
    ensure_repo_copy_action(reload);

    let repo_find_hold = Rc::new(Cell::new(false));
    let reload_from = reload.clone();
    let hold_from = repo_find_hold.clone();
    let sort_from = sort.clone();
    let auto_from = auto_sort.clone();
    from.connect_changed(move |entry| {
        mark_repo_find_day(entry);
        if hold_from.get() {
            return;
        }
        let text = entry.text().to_string();
        let old_this = reload_from.changes.repo_find_from.borrow().clone();
        let other = reload_from.changes.repo_find_to.borrow().clone();
        apply_repo_find_date(
            &reload_from,
            &sort_from,
            &hold_from,
            &auto_from,
            &old_this,
            &other,
            &text,
        );
        reload_from.changes.repo_find_from.replace(text);
        schedule_repo_find_text(&reload_from, false, &sort_from, &hold_from, &auto_from);
    });
    let reload_to = reload.clone();
    let hold_to = repo_find_hold.clone();
    let sort_to = sort.clone();
    let auto_to = auto_sort.clone();
    to.connect_changed(move |entry| {
        mark_repo_find_day(entry);
        if hold_to.get() {
            return;
        }
        let text = entry.text().to_string();
        let old_this = reload_to.changes.repo_find_to.borrow().clone();
        let other = reload_to.changes.repo_find_from.borrow().clone();
        apply_repo_find_date(
            &reload_to, &sort_to, &hold_to, &auto_to, &old_this, &other, &text,
        );
        reload_to.changes.repo_find_to.replace(text);
        schedule_repo_find_text(&reload_to, false, &sort_to, &hold_to, &auto_to);
    });
    let reload_deep = reload.clone();
    let hold_deep = repo_find_hold.clone();
    let longest_deep = longest.clone();
    let line_header_deep = line_header.clone();
    let sort_deep = sort.clone();
    let auto_deep = auto_sort.clone();
    deep.connect_changed(move |entry| {
        let text = entry.text().to_string();
        sync_repo_search_clear_icon(entry);
        sync_repo_find_line_spin(&longest_deep, &text);
        sync_repo_find_line_header(&line_header_deep, &reload_deep, &text);
        if hold_deep.get() {
            return;
        }
        reload_deep.changes.repo_find_deep.replace(text.clone());
        sync_repo_search_term_marks(&text);
        schedule_repo_find_text(&reload_deep, true, &sort_deep, &hold_deep, &auto_deep);
    });
    let reload_clear = reload.clone();
    let hold_clear = repo_find_hold.clone();
    let sort_clear = sort.clone();
    let auto_clear = auto_sort.clone();
    deep.connect_icon_press(move |entry, position| {
        if position != gtk::EntryIconPosition::Secondary {
            return;
        }
        entry.set_text("");
        let gen = reload_clear
            .changes
            .repo_find_type_gen
            .get()
            .wrapping_add(1);
        reload_clear.changes.repo_find_type_gen.set(gen);
        let deep_text = reload_clear.changes.repo_find_deep.borrow().clone();
        apply_repo_find_typed(
            &reload_clear,
            true,
            &sort_clear,
            &hold_clear,
            &auto_clear,
            &deep_text,
        );
    });
    let reload_long = reload.clone();
    let hold_long = repo_find_hold.clone();
    longest.connect_value_changed(move |spin| {
        if hold_long.get() {
            return;
        }
        let value = spin.value().round().max(0.0) as u64;
        match reload_long.changes.repo_find_line_kind.get() {
            workdir::RepoLineKind::Length => reload_long.changes.repo_find_longest.set(value),
            workdir::RepoLineKind::Lines => reload_long.changes.repo_find_lines.set(value),
        }
        refill_repo_find(&reload_long);
    });
    let reload_size = reload.clone();
    let hold_size = repo_find_hold.clone();
    size.connect_value_changed(move |spin| {
        if hold_size.get() {
            return;
        }
        let value = spin.value().round().max(0.0) as u64;
        match reload_size.changes.repo_find_size_kind.get() {
            workdir::RepoSizeKind::Bytes => reload_size.changes.repo_find_min_bytes.set(value),
            workdir::RepoSizeKind::Characters => {
                reload_size.changes.repo_find_min_characters.set(value);
            }
        }
        refill_repo_find(&reload_size);
    });
    let reload_line_kind = reload.clone();
    let hold_line_kind = repo_find_hold.clone();
    let longest_kind = longest.clone();
    let line_hint_kind = line_hint.clone();
    let sort_line_kind = sort.clone();
    let auto_line_kind = auto_sort.clone();
    line_kind.connect_selected_notify(move |drop| {
        if hold_line_kind.get() {
            return;
        }
        let kind = repo_line_kind_from_index(drop.selected());
        let shown = repo_line_number(&reload_line_kind, kind);
        hold_line_kind.set(true);
        longest_kind.set_value(shown as f64);
        line_hint_kind.set_tooltip_text(Some(repo_line_hint(kind)));
        let deep_text = reload_line_kind.changes.repo_find_deep.borrow().clone();
        let take_sort =
            workdir::repo_search_terms(&deep_text).is_empty() && auto_line_kind.is_active();
        if take_sort {
            let sort_kind = match kind {
                workdir::RepoLineKind::Length => workdir::RepoFindSort::Longest,
                workdir::RepoLineKind::Lines => workdir::RepoFindSort::Lines,
            };
            sort_line_kind.set_selected(repo_find_sort_index(sort_kind));
            reload_line_kind.changes.repo_find_sort.set(sort_kind);
        }
        hold_line_kind.set(false);
        reload_line_kind.changes.repo_find_line_kind.set(kind);
        refill_repo_find(&reload_line_kind);
    });
    let reload_size_kind = reload.clone();
    let hold_size_kind = repo_find_hold.clone();
    let size_for_kind = size.clone();
    let size_hint_kind = size_hint.clone();
    let sort_size_kind = sort.clone();
    let auto_size_kind = auto_sort.clone();
    size_kind.connect_selected_notify(move |drop| {
        if hold_size_kind.get() {
            return;
        }
        let kind = repo_size_kind_from_index(drop.selected());
        let shown = repo_size_number(&reload_size_kind, kind);
        let sort_kind = match kind {
            workdir::RepoSizeKind::Bytes => workdir::RepoFindSort::Size,
            workdir::RepoSizeKind::Characters => workdir::RepoFindSort::Characters,
        };
        hold_size_kind.set(true);
        size_for_kind.set_value(shown as f64);
        size_hint_kind.set_tooltip_text(Some(repo_size_hint(kind)));
        if auto_size_kind.is_active() {
            sort_size_kind.set_selected(repo_find_sort_index(sort_kind));
        }
        hold_size_kind.set(false);
        reload_size_kind.changes.repo_find_size_kind.set(kind);
        if auto_size_kind.is_active() {
            reload_size_kind.changes.repo_find_sort.set(sort_kind);
        }
        refill_repo_find(&reload_size_kind);
    });
    let reload_reset = reload.clone();
    let hold_reset = repo_find_hold.clone();
    let longest_reset = longest.clone();
    let size_reset = size.clone();
    let from_reset = from.clone();
    let to_reset = to.clone();
    let deep_reset = deep.clone();
    let sort_reset = sort.clone();
    let line_kind_reset = line_kind.clone();
    let size_kind_reset = size_kind.clone();
    let line_hint_reset = line_hint.clone();
    let size_hint_reset = size_hint.clone();
    reset.connect_clicked(move |_| {
        hold_reset.set(true);
        line_kind_reset.set_selected(repo_line_kind_index(workdir::RepoLineKind::Length));
        size_kind_reset.set_selected(repo_size_kind_index(workdir::RepoSizeKind::Bytes));
        longest_reset.set_value(0.0);
        size_reset.set_value(0.0);
        line_hint_reset.set_tooltip_text(Some(repo_line_hint(workdir::RepoLineKind::Length)));
        size_hint_reset.set_tooltip_text(Some(repo_size_hint(workdir::RepoSizeKind::Bytes)));
        from_reset.set_text("");
        to_reset.set_text("");
        deep_reset.set_text("");
        sort_reset.set_selected(repo_find_sort_index(workdir::RepoFindSort::Modified));
        hold_reset.set(false);
        reload_reset
            .changes
            .repo_find_line_kind
            .set(workdir::RepoLineKind::Length);
        reload_reset.changes.repo_find_longest.set(0);
        reload_reset.changes.repo_find_lines.set(0);
        reload_reset
            .changes
            .repo_find_size_kind
            .set(workdir::RepoSizeKind::Bytes);
        reload_reset.changes.repo_find_min_bytes.set(0);
        reload_reset.changes.repo_find_min_characters.set(0);
        reload_reset.changes.repo_find_from.replace(String::new());
        reload_reset.changes.repo_find_to.replace(String::new());
        reload_reset.changes.repo_find_deep.replace(String::new());
        sync_repo_search_term_marks("");
        reload_reset
            .changes
            .repo_find_sort
            .set(workdir::RepoFindSort::Modified);
        clear_repo_find_sort_memory(&reload_reset);
        reload_reset.changes.repo_find_deep_latched.set(false);
        reload_reset.changes.repo_deep_hits.replace(None);
        cancel_repo_deep(&reload_reset);
        let gen = reload_reset
            .changes
            .repo_find_type_gen
            .get()
            .wrapping_add(1);
        reload_reset.changes.repo_find_type_gen.set(gen);
        refill_repo_find(&reload_reset);
    });
    let reload_sort = reload.clone();
    let hold_sort = repo_find_hold.clone();
    sort.connect_selected_notify(move |sort| {
        if hold_sort.get() {
            return;
        }
        let kind = repo_find_sort_from_index(sort.selected());
        if reload_sort.changes.repo_find_sort.get() == kind {
            return;
        }
        clear_repo_find_sort_memory(&reload_sort);
        reload_sort.changes.repo_find_sort.set(kind);
        refill_repo_find(&reload_sort);
    });
    wire_repo_column_title(
        &name_header,
        &sort,
        &repo_find_hold,
        reload,
        &auto_sort,
        |_| workdir::RepoFindSort::Name,
    );
    wire_repo_column_title(
        &line_header,
        &sort,
        &repo_find_hold,
        reload,
        &auto_sort,
        |button| match repo_column_title_text(button).as_deref() {
            Some("Lines") => workdir::RepoFindSort::Lines,
            Some("Matches") => workdir::RepoFindSort::Matches,
            _ => workdir::RepoFindSort::Longest,
        },
    );
    wire_repo_column_title(
        &size_header,
        &sort,
        &repo_find_hold,
        reload,
        &auto_sort,
        |button| match repo_column_title_text(button).as_deref() {
            Some("Characters") => workdir::RepoFindSort::Characters,
            _ => workdir::RepoFindSort::Size,
        },
    );
    wire_repo_column_title(
        &modified_header,
        &sort,
        &repo_find_hold,
        reload,
        &auto_sort,
        |_| workdir::RepoFindSort::Modified,
    );
    reload
        .changes
        .repo_search_widgets
        .replace(Some(RepoSearchWidgets {
            list: list.clone(),
            count: count.clone(),
            reset: reset.clone(),
            results: results.clone(),
            line_header: line_header.clone(),
            size_header: size_header.clone(),
            header: header.clone(),
        }));
    paint_repo_sort_arrows(reload);
    let preview_for_select = preview_text.clone();
    let open_for_select = open_row.clone();
    let stack_for_select = preview_stack.clone();
    let reload_preview = reload.clone();
    let preview_gen = Rc::new(Cell::new(0u64));
    let token = REPO_SEARCH_PREVIEW_TOKEN.fetch_add(1, Ordering::Relaxed);
    let ticket_apply = preview_gen.clone();
    let empty_apply = preview_text.clone();
    let stack_apply = preview_stack.clone();
    let body_apply = preview_body.clone();
    let nav_apply = markdown_nav.clone();
    let reload_apply = reload.clone();
    let binary_apply = binary_label.clone();
    let media_apply = search_media.clone();
    let clear_ticket = preview_gen.clone();
    let clear_label = preview_text.clone();
    let clear_stack = preview_stack.clone();
    let clear_open = open_row.clone();
    let preview_text_state = Rc::new(RefCell::new(RepoSearchPreviewText {
        source: None,
        column: usize::MAX,
        advance: 1,
        longest: 0,
    }));
    let preview_text_guard = Rc::new(Cell::new(false));
    {
        let body = preview_body.clone();
        let scroll = text_scroll.clone();
        let state = preview_text_state.clone();
        let guard = preview_text_guard.clone();
        let guard_scroll = guard.clone();
        text_scroll.hadjustment().connect_value_changed(move |adj| {
            let value = adj.value();
            show_repo_search_text_window(body.upcast_ref(), &scroll, &state, &guard, value);
        });
        bind_repo_search_preview_scroll(&text_scroll, Some(guard_scroll));
    }
    let text_apply = preview_text_state.clone();
    let guard_apply = preview_text_guard.clone();
    let scroll_apply = text_scroll.clone();
    let text_clear = preview_text_state.clone();
    let guard_clear = preview_text_guard.clone();
    let body_clear = preview_body.clone();
    let nav_clear = markdown_nav.clone();
    REPO_SEARCH_PREVIEW.with(|slot| {
        slot.replace(Some(RepoSearchPreviewSlot {
            token,
            apply: Rc::new(move |gen, path, prepared| {
                if ticket_apply.get() != gen {
                    return;
                }
                let root = {
                    let opened = reload_apply.opened_repo.borrow();
                    opened.clone()
                };
                let deep = {
                    let deep = reload_apply.changes.repo_find_deep.borrow();
                    deep.clone()
                };
                sync_repo_search_term_marks(&deep);
                paint_repo_search_prepared(
                    &path,
                    prepared,
                    root.as_deref(),
                    &stack_apply,
                    &body_apply,
                    &scroll_apply,
                    &nav_apply,
                    &binary_apply,
                    &media_apply,
                    &empty_apply,
                    &text_apply,
                    &guard_apply,
                );
            }),
            clear: Rc::new(move || {
                let gen = clear_ticket.get().wrapping_add(1);
                clear_ticket.set(gen);
                clear_label.set_text("Select to preview");
                clear_stack.set_visible_child_name("empty");
                clear_open.set_sensitive(false);
                forget_repo_search_text(body_clear.upcast_ref(), &text_clear, &guard_clear);
                clear_repo_search_markdown(&nav_clear);
            }),
        }));
    });
    let pointer_chose = Rc::new(Cell::new(false));
    let pointer_press = pointer_chose.clone();
    let choose = gtk::GestureClick::new();
    choose.set_button(gtk::gdk::BUTTON_PRIMARY);
    choose.set_propagation_phase(gtk::PropagationPhase::Capture);
    choose.connect_begin(move |gesture, _| {
        pointer_press.set(true);
        let _ = gesture.set_state(gtk::EventSequenceState::Denied);
    });
    let pointer_click = pointer_chose.clone();
    let reclick: Rc<RefCell<Option<(glib::SourceId, String)>>> = Rc::new(RefCell::new(None));
    let reclick_press = reclick.clone();
    let list_press = list.clone();
    choose.connect_pressed(move |gesture, n_press, _x, y| {
        pointer_click.set(true);
        let _ = gesture.set_state(gtk::EventSequenceState::Denied);
        let list = list_press.clone();
        if n_press > 1 {
            cancel_repo_search_reclick(&reclick_press);
            return;
        }
        let Some(selected) = list.selected_row() else {
            return;
        };
        let Some(hit) = list.row_at_y(y as i32) else {
            return;
        };
        if hit.widget_name() != selected.widget_name() {
            return;
        }
        cancel_repo_search_reclick(&reclick_press);
        let path = hit.widget_name().to_string();
        let slot = reclick_press.clone();
        let list_clear = list.clone();
        let path_clear = path.clone();
        let id = glib::timeout_add_local_once(double_click_limit(), move || {
            let pending = slot.borrow_mut().take();
            drop(pending);
            let still = list_clear
                .selected_row()
                .is_some_and(|row| row.widget_name().as_str() == path_clear);
            if still {
                repo_search_return_to_list(&list_clear);
            }
        });
        *reclick_press.borrow_mut() = Some((id, path));
    });
    list.add_controller(choose);
    let pointer_keys = pointer_chose.clone();
    list.connect_move_cursor(move |list, _, _, _, _| {
        pointer_keys.set(false);
        repo_search_weight(list.upcast_ref(), false);
        note_repo_search_selection(list.upcast_ref());
    });
    let pointer_select = pointer_chose.clone();
    let reclick_select = reclick.clone();
    list.connect_selected_rows_changed(move |list| {
        if reload_preview.changes.repo_find_window_lock.get() {
            return;
        }
        let row = list.selected_row();
        let path = row
            .map(|row| row.widget_name().to_string())
            .unwrap_or_default();
        if !path.is_empty() {
            cancel_repo_search_reclick(&reclick_select);
        }
        let from_pointer = pointer_select.replace(false);
        reload_preview
            .changes
            .repo_find_selected
            .replace(path.clone());
        let gen = preview_gen.get().wrapping_add(1);
        preview_gen.set(gen);
        preview_for_select.set_text("Select to preview");
        stack_for_select.set_visible_child_name("empty");
        if path.is_empty() {
            open_for_select.set_sensitive(false);
            return;
        }
        repo_search_weight(list.upcast_ref(), from_pointer);
        note_repo_search_selection(list.upcast_ref());
        open_for_select.set_sensitive(true);
        let reload = reload_preview.clone();
        let ticket = preview_gen.clone();
        let selected = path;
        glib::idle_add_local_once(move || {
            begin_repo_search_read(&reload, &selected, gen, &ticket);
        });
    });
    let list_open = list.clone();
    open_row.connect_clicked(move |_| {
        let row = list_open.selected_row();
        if let Some(row) = row {
            row.activate();
        }
    });
    let reload_open = reload.clone();
    let reclick_open = reclick.clone();
    list.connect_row_activated(move |_, row| {
        cancel_repo_search_reclick(&reclick_open);
        let path = row.widget_name().to_string();
        if path.is_empty() {
            return;
        }
        open_repo_find_row(&reload_open, &path);
    });
    let keys = gtk::EventControllerKey::new();
    let reload_keys = reload.clone();
    let list_keys = list.clone();
    let reclick_keys = reclick.clone();
    let focus_host = host.clone();
    keys.connect_key_pressed(move |_, key, _, mods| {
        let alt = mods.contains(gtk::gdk::ModifierType::ALT_MASK);
        if alt && key == gtk::gdk::Key::Left {
            close_repo_search(&reload_keys);
            return glib::Propagation::Stop;
        }
        if key == gtk::gdk::Key::Escape {
            let keeps = repo_search_focus_keeps_escape(&focus_host);
            if keeps {
                return glib::Propagation::Proceed;
            }
            cancel_repo_search_reclick(&reclick_keys);
            if list_keys.selected_row().is_some() {
                repo_search_return_to_list(&list_keys);
            } else {
                close_repo_search(&reload_keys);
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    host.add_controller(keys);
}

/// Clear the selected row, then give the list focus and the wide compact half.
/// The empty preview page is already showing before the split moves, so a pointer
/// still on the preview cannot widen it again.
fn repo_search_return_to_list(list: &gtk::ListBox) {
    list.unselect_all();
    list.grab_focus();
    repo_search_weight(list.upcast_ref(), false);
}

fn repo_search_focus_keeps_escape(widget: &impl IsA<gtk::Widget>) -> bool {
    let widget = widget.upcast_ref::<gtk::Widget>();
    let Some(root) = widget.root() else {
        return false;
    };
    let Some(focus) = gtk::prelude::RootExt::focus(&root) else {
        return false;
    };
    let mut current = Some(focus);
    while let Some(node) = current {
        if node.downcast_ref::<gtk::Entry>().is_some()
            || node.downcast_ref::<gtk::SearchEntry>().is_some()
            || node.downcast_ref::<gtk::SpinButton>().is_some()
            || node.downcast_ref::<gtk::Text>().is_some()
        {
            return true;
        }
        current = node.parent();
    }
    false
}

fn sync_repo_search_clear_icon(entry: &gtk::Entry) {
    if entry.text().is_empty() {
        entry.set_icon_from_icon_name(gtk::EntryIconPosition::Secondary, None);
        entry.set_icon_tooltip_text(gtk::EntryIconPosition::Secondary, None);
    } else {
        entry.set_icon_from_icon_name(
            gtk::EntryIconPosition::Secondary,
            Some("edit-clear-all-symbolic"),
        );
        entry.set_icon_tooltip_text(gtk::EntryIconPosition::Secondary, Some("Clear"));
    }
}

fn sync_repo_find_line_spin(line: &gtk::SpinButton, deep: &str) {
    line.set_sensitive(workdir::repo_search_terms(deep).is_empty());
}

fn sync_repo_find_line_header(header: &gtk::Button, reload: &HistoryReload, deep: &str) {
    if workdir::repo_search_terms(deep).is_empty() {
        let kind = reload.changes.repo_find_line_kind.get();
        set_repo_column_title(header, repo_line_header(kind));
        header.set_tooltip_text(None);
    } else {
        set_repo_column_title(header, "Matches");
        header.set_tooltip_text(Some(workdir::REPO_FIND_CHARACTERS_HINT));
    }
    paint_repo_sort_arrows(reload);
}

fn repo_line_number(reload: &HistoryReload, kind: workdir::RepoLineKind) -> u64 {
    match kind {
        workdir::RepoLineKind::Length => reload.changes.repo_find_longest.get(),
        workdir::RepoLineKind::Lines => reload.changes.repo_find_lines.get(),
    }
}

fn repo_size_number(reload: &HistoryReload, kind: workdir::RepoSizeKind) -> u64 {
    match kind {
        workdir::RepoSizeKind::Bytes => reload.changes.repo_find_min_bytes.get(),
        workdir::RepoSizeKind::Characters => reload.changes.repo_find_min_characters.get(),
    }
}

fn repo_line_hint(kind: workdir::RepoLineKind) -> &'static str {
    match kind {
        workdir::RepoLineKind::Length => workdir::REPO_FIND_LONGEST_HINT,
        workdir::RepoLineKind::Lines => workdir::REPO_FIND_LINES_HINT,
    }
}

fn repo_size_hint(kind: workdir::RepoSizeKind) -> &'static str {
    match kind {
        workdir::RepoSizeKind::Bytes => workdir::REPO_FIND_SIZE_HINT,
        workdir::RepoSizeKind::Characters => workdir::REPO_FIND_CHARACTER_HINT,
    }
}

fn repo_line_header(kind: workdir::RepoLineKind) -> &'static str {
    match kind {
        workdir::RepoLineKind::Length => "Line length",
        workdir::RepoLineKind::Lines => "Lines",
    }
}

fn repo_size_header(kind: workdir::RepoSizeKind) -> &'static str {
    match kind {
        workdir::RepoSizeKind::Bytes => "Size",
        workdir::RepoSizeKind::Characters => "Characters",
    }
}

fn repo_line_kind_index(kind: workdir::RepoLineKind) -> u32 {
    match kind {
        workdir::RepoLineKind::Length => 0,
        workdir::RepoLineKind::Lines => 1,
    }
}

fn repo_line_kind_from_index(index: u32) -> workdir::RepoLineKind {
    match index {
        1 => workdir::RepoLineKind::Lines,
        _ => workdir::RepoLineKind::Length,
    }
}

fn repo_size_kind_index(kind: workdir::RepoSizeKind) -> u32 {
    match kind {
        workdir::RepoSizeKind::Bytes => 0,
        workdir::RepoSizeKind::Characters => 1,
    }
}

fn repo_size_kind_from_index(index: u32) -> workdir::RepoSizeKind {
    match index {
        1 => workdir::RepoSizeKind::Characters,
        _ => workdir::RepoSizeKind::Bytes,
    }
}

fn assign_repo_find_sort(
    sort: &gtk::DropDown,
    hold: &Cell<bool>,
    reload: &HistoryReload,
    kind: workdir::RepoFindSort,
) {
    hold.set(true);
    sort.set_selected(repo_find_sort_index(kind));
    hold.set(false);
    reload.changes.repo_find_sort.set(kind);
    paint_repo_sort_arrows(reload);
}

fn clear_repo_find_sort_memory(reload: &HistoryReload) {
    reload.changes.repo_find_deep_sort.set(None);
    reload.changes.repo_find_date_sort.set(None);
}

/// Remember the sort a complete From or To replaces, and put it back when neither remains.
fn apply_repo_find_date(
    reload: &HistoryReload,
    sort: &gtk::DropDown,
    hold: &Cell<bool>,
    auto: &gtk::ToggleButton,
    old_this: &str,
    other: &str,
    text: &str,
) {
    if !auto.is_active() {
        return;
    }
    let was = workdir::parse_repo_day_bounds(old_this).is_some()
        || workdir::parse_repo_day_bounds(other).is_some();
    let now = workdir::parse_repo_day_bounds(text).is_some()
        || workdir::parse_repo_day_bounds(other).is_some();
    if !was && now {
        if reload.changes.repo_find_date_sort.get().is_none() {
            let current = reload.changes.repo_find_sort.get();
            reload.changes.repo_find_date_sort.set(Some(current));
        }
        assign_repo_find_sort(sort, hold, reload, workdir::RepoFindSort::Modified);
    } else if !now && reload.changes.repo_find_sort.get() == workdir::RepoFindSort::Modified {
        if let Some(previous) = reload.changes.repo_find_date_sort.take() {
            assign_repo_find_sort(sort, hold, reload, previous);
        }
    }
}

/// When Deep search ends on Matches, restore the sort it replaced.
fn finish_repo_find_deep(
    reload: &HistoryReload,
    sort: &gtk::DropDown,
    hold: &Cell<bool>,
    auto: &gtk::ToggleButton,
) {
    let armed = reload.changes.repo_find_deep_latched.replace(false);
    let remembered = reload.changes.repo_find_deep_sort.take();
    if !armed || !auto.is_active() {
        return;
    }
    if reload.changes.repo_find_sort.get() != workdir::RepoFindSort::Matches {
        return;
    }
    let Some(previous) = remembered else {
        return;
    };
    let from = reload.changes.repo_find_from.borrow().clone();
    let to = reload.changes.repo_find_to.borrow().clone();
    let date_complete = workdir::parse_repo_day_bounds(&from).is_some()
        || workdir::parse_repo_day_bounds(&to).is_some();
    if previous == workdir::RepoFindSort::Modified && !date_complete {
        if let Some(earlier) = reload.changes.repo_find_date_sort.take() {
            assign_repo_find_sort(sort, hold, reload, earlier);
            return;
        }
    } else if previous != workdir::RepoFindSort::Modified {
        reload.changes.repo_find_date_sort.set(None);
    }
    assign_repo_find_sort(sort, hold, reload, previous);
}

fn repo_find_hint(name: &str, hint: &str) -> gtk::Label {
    let mark = gtk::Label::new(Some("i"));
    mark.set_widget_name(name);
    mark.add_css_class("caption");
    mark.add_css_class("dim-label");
    mark.add_css_class("repo-search-hint");
    mark.set_tooltip_text(Some(hint));
    mark.set_valign(gtk::Align::Center);
    mark
}

fn repo_find_measure(
    kind: &impl IsA<gtk::Widget>,
    hint: &impl IsA<gtk::Widget>,
    spin: &impl IsA<gtk::Widget>,
) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.set_homogeneous(false);
    row.set_hexpand(true);
    kind.set_hexpand(true);
    spin.set_hexpand(false);
    spin.set_halign(gtk::Align::End);
    row.append(kind);
    row.append(hint);
    row.append(spin);
    row
}

fn mark_repo_find_day(entry: &gtk::Entry) {
    let text = entry.text();
    if workdir::repo_day_has_error(text.as_str()) {
        entry.add_css_class("error");
    } else {
        entry.remove_css_class("error");
    }
}

fn repo_find_spin(value: u64) -> gtk::SpinButton {
    let spin = gtk::SpinButton::with_range(0.0, 1_000_000_000.0, 1.0);
    spin.set_digits(0);
    spin.set_numeric(true);
    spin.set_width_chars(6);
    spin.set_hexpand(false);
    spin.set_halign(gtk::Align::Start);
    spin.set_value(value as f64);
    spin
}

fn repo_find_pair(left: &impl IsA<gtk::Widget>, right: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.set_homogeneous(true);
    row.set_hexpand(true);
    left.set_hexpand(true);
    right.set_hexpand(true);
    row.append(left);
    row.append(right);
    row
}

fn repo_find_caption(caption: &str, child: &impl IsA<gtk::Widget>) -> gtk::Box {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let label = gtk::Label::new(Some(caption));
    label.add_css_class("caption");
    label.add_css_class("dim-label");
    label.set_halign(gtk::Align::Start);
    column.append(&label);
    column.append(child);
    column
}

fn repo_find_sort_index(sort: workdir::RepoFindSort) -> u32 {
    match sort {
        workdir::RepoFindSort::Longest => 0,
        workdir::RepoFindSort::Lines => 1,
        workdir::RepoFindSort::Size => 2,
        workdir::RepoFindSort::Characters => 3,
        workdir::RepoFindSort::Name => 4,
        workdir::RepoFindSort::Modified => 5,
        workdir::RepoFindSort::Matches => 6,
    }
}

fn repo_find_sort_from_index(index: u32) -> workdir::RepoFindSort {
    match index {
        0 => workdir::RepoFindSort::Longest,
        1 => workdir::RepoFindSort::Lines,
        2 => workdir::RepoFindSort::Size,
        3 => workdir::RepoFindSort::Characters,
        4 => workdir::RepoFindSort::Name,
        5 => workdir::RepoFindSort::Modified,
        6 => workdir::RepoFindSort::Matches,
        _ => workdir::RepoFindSort::Modified,
    }
}

fn schedule_repo_find_text(
    reload: &HistoryReload,
    deep_changed: bool,
    sort: &gtk::DropDown,
    hold: &Rc<Cell<bool>>,
    auto: &gtk::ToggleButton,
) {
    let gen = reload.changes.repo_find_type_gen.get().wrapping_add(1);
    reload.changes.repo_find_type_gen.set(gen);
    let reload = reload.clone();
    let sort = sort.clone();
    let hold = hold.clone();
    let auto = auto.clone();
    glib::timeout_add_local_once(
        Duration::from_millis(workdir::REPO_FIND_TYPE_LAG_MS),
        move || {
            if !workdir::repo_type_lag_applies(gen, reload.changes.repo_find_type_gen.get()) {
                return;
            }
            let deep = reload.changes.repo_find_deep.borrow().clone();
            apply_repo_find_typed(&reload, deep_changed, &sort, &hold, &auto, &deep);
        },
    );
}

fn apply_repo_find_typed(
    reload: &HistoryReload,
    deep_changed: bool,
    sort: &gtk::DropDown,
    hold: &Cell<bool>,
    auto: &gtk::ToggleButton,
    deep: &str,
) {
    let terms = workdir::repo_search_terms(deep);
    if terms.is_empty() {
        reload.changes.repo_deep_hits.replace(None);
        cancel_repo_deep(reload);
        finish_repo_find_deep(reload, sort, hold, auto);
        refill_repo_find(reload);
    } else if deep_changed {
        if !reload.changes.repo_find_deep_latched.get() {
            reload.changes.repo_find_deep_latched.set(true);
            if auto.is_active() {
                let current = reload.changes.repo_find_sort.get();
                reload.changes.repo_find_deep_sort.set(Some(current));
                assign_repo_find_sort(sort, hold, reload, workdir::RepoFindSort::Matches);
            }
        }
        spawn_repo_deep(reload, &terms);
    } else {
        refill_repo_find(reload);
    }
}

fn release_repo_search_auto_sort(reload: &HistoryReload, toggle: &gtk::ToggleButton) {
    let stored = reload.settings.as_ref().is_some_and(|settings| {
        crate::settings::set_repo_search_auto_sort(settings, false).is_ok()
    });
    if !stored {
        toggle.set_active(false);
    }
}

fn wire_repo_column_title(
    button: &gtk::Button,
    sort: &gtk::DropDown,
    hold: &Rc<Cell<bool>>,
    reload: &HistoryReload,
    auto: &gtk::ToggleButton,
    kind_of: impl Fn(&gtk::Button) -> workdir::RepoFindSort + 'static,
) {
    let sort = sort.clone();
    let hold = hold.clone();
    let reload = reload.clone();
    let auto = auto.clone();
    button.connect_clicked(move |button| {
        let kind = kind_of(button);
        release_repo_search_auto_sort(&reload, &auto);
        if reload.changes.repo_find_sort.get() == kind {
            return;
        }
        assign_repo_find_sort(&sort, &hold, &reload, kind);
        refill_repo_find(&reload);
    });
}

fn repo_column_line(share: &Rc<RepoColumnShare>, header: Option<gtk::Widget>) -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.set_hexpand(true);
    line.set_layout_manager(Some(RepoColumnLayout::new(
        share.clone(),
        workdir::REPO_FIND_COLUMN_GAP,
        header,
    )));
    line
}

fn repo_find_header(
    share: &Rc<RepoColumnShare>,
) -> (gtk::Box, gtk::Button, gtk::Button, gtk::Button, gtk::Button) {
    let header = repo_column_line(share, None);
    header.set_widget_name("repo-search-header");
    header.add_css_class("repo-search-header");
    header.set_margin_top(6);
    header.set_margin_bottom(6);
    header.set_margin_start(12);
    header.set_margin_end(12);
    let name = repo_find_title("Filename", "repo-search-filename", false);
    let line = repo_find_title("Line length", "repo-search-characters", true);
    let size = repo_find_title("Size", "repo-search-size-header", true);
    let modified = repo_find_title("Modified", "repo-search-modified", true);
    header.append(&name);
    header.append(&line);
    header.append(&size);
    header.append(&modified);
    (header, name, line, size, modified)
}

fn repo_find_title(title: &str, name: &str, metric: bool) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_widget_name(name);
    button.add_css_class("flat");
    button.add_css_class("repo-search-column-title");
    button.set_has_frame(false);
    button.set_halign(gtk::Align::Start);
    if metric {
        button.add_css_class("repo-search-metric");
        button.set_hexpand(false);
    } else {
        button.set_hexpand(true);
    }
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.set_halign(gtk::Align::Start);
    row.set_hexpand(true);
    let label = gtk::Label::new(Some(title));
    label.set_halign(gtk::Align::Start);
    label.set_xalign(0.0);
    label.set_hexpand(false);
    label.set_ellipsize(if metric {
        gtk::pango::EllipsizeMode::None
    } else {
        gtk::pango::EllipsizeMode::End
    });
    let slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    slot.set_widget_name("repo-search-sort-arrow");
    slot.set_size_request(16, 16);
    slot.set_hexpand(false);
    slot.set_halign(gtk::Align::Start);
    slot.set_valign(gtk::Align::Center);
    let image = gtk::Image::from_icon_name("pan-down-symbolic");
    image.set_pixel_size(16);
    image.set_visible(false);
    slot.append(&image);
    row.append(&label);
    row.append(&slot);
    button.set_child(Some(&row));
    button
}

fn repo_column_title_label(button: &gtk::Button) -> Option<gtk::Label> {
    fn walk(widget: &gtk::Widget) -> Option<gtk::Label> {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            return Some(label.clone());
        }
        let mut next = widget.first_child();
        while let Some(child) = next {
            if let Some(found) = walk(&child) {
                return Some(found);
            }
            next = child.next_sibling();
        }
        None
    }
    button.child().and_then(|child| walk(&child))
}

fn repo_column_title_text(button: &gtk::Button) -> Option<String> {
    repo_column_title_label(button).map(|label| label.text().to_string())
}

fn set_repo_column_title(button: &gtk::Button, text: &str) {
    if let Some(label) = repo_column_title_label(button) {
        if label.text().as_str() != text {
            label.set_text(text);
        }
    }
}

fn repo_sort_arrow_image(button: &gtk::Button) -> Option<gtk::Image> {
    fn walk(widget: &gtk::Widget) -> Option<gtk::Image> {
        if widget.widget_name() == "repo-search-sort-arrow" {
            let mut next = widget.first_child();
            while let Some(child) = next {
                if let Some(image) = child.downcast_ref::<gtk::Image>() {
                    return Some(image.clone());
                }
                next = child.next_sibling();
            }
            return None;
        }
        let mut next = widget.first_child();
        while let Some(child) = next {
            if let Some(found) = walk(&child) {
                return Some(found);
            }
            next = child.next_sibling();
        }
        None
    }
    button.child().and_then(|child| walk(&child))
}

fn paint_repo_sort_arrows(reload: &HistoryReload) {
    let widgets = reload.changes.repo_search_widgets.borrow().clone();
    let Some(widgets) = widgets else {
        return;
    };
    let sort = reload.changes.repo_find_sort.get();
    let mut child = widgets.header.first_child();
    let mut index = 0i32;
    while let Some(node) = child {
        let next = node.next_sibling();
        if let Some(button) = node.downcast_ref::<gtk::Button>() {
            let show = match index {
                0 => sort == workdir::RepoFindSort::Name,
                1 => matches!(
                    sort,
                    workdir::RepoFindSort::Longest
                        | workdir::RepoFindSort::Lines
                        | workdir::RepoFindSort::Matches
                ),
                2 => matches!(
                    sort,
                    workdir::RepoFindSort::Size | workdir::RepoFindSort::Characters
                ),
                3 => sort == workdir::RepoFindSort::Modified,
                _ => false,
            };
            if let Some(image) = repo_sort_arrow_image(button) {
                let icon = if index == 0 {
                    "pan-up-symbolic"
                } else {
                    "pan-down-symbolic"
                };
                image.set_icon_name(Some(icon));
                image.set_visible(show);
            }
            index += 1;
        }
        child = next;
    }
}

fn repo_find_value(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("repo-search-metric");
    label.set_halign(gtk::Align::End);
    label.set_xalign(1.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::None);
    label
}

fn repo_find_row(
    file: &workdir::RepoFileRow,
    query: &workdir::RepoFindQuery,
    share: &Rc<RepoColumnShare>,
    header: &gtk::Widget,
) -> gtk::ListBoxRow {
    let cells = workdir::repo_find_row_cells(file, query);
    let row = gtk::ListBoxRow::new();
    row.set_widget_name(&file.path);
    row.set_tooltip_text(Some(&file.path));
    let line = repo_column_line(share, Some(header.clone()));
    line.set_margin_top(6);
    line.set_margin_bottom(6);
    line.set_margin_start(12);
    line.set_margin_end(12);
    let name_col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    name_col.set_hexpand(true);
    let name = gtk::Label::new(Some(&cells.file));
    name.add_css_class("repo-search-file");
    name.set_halign(gtk::Align::Start);
    name.set_hexpand(true);
    name.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let path = gtk::Label::new(Some(&cells.path));
    path.add_css_class("dim-label");
    path.add_css_class("caption");
    path.set_halign(gtk::Align::Start);
    path.set_hexpand(true);
    path.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    name_col.append(&name);
    name_col.append(&path);
    let file_cell = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    file_cell.set_hexpand(true);
    let icon = tree_sized_icon(file_mime_icon(&file.path));
    icon.set_valign(gtk::Align::Center);
    file_cell.append(&icon);
    file_cell.append(&name_col);
    line.append(&file_cell);
    for text in [cells.line, cells.size, cells.modified] {
        line.append(&repo_find_value(&text));
    }
    if !share.figures_shown() {
        set_repo_search_metrics_visible(&line, false);
    }
    row.set_child(Some(&line));
    row
}

fn refill_repo_find(reload: &HistoryReload) {
    let Some(widgets) = reload.changes.repo_search_widgets.borrow().clone() else {
        if reload.changes.repo_tree_linked.get() {
            apply_tree_rows(reload);
        }
        return;
    };
    let list = widgets.list;
    let count = widgets.count;
    let reset = widgets.reset;
    let results = widgets.results;
    let line_header = widgets.line_header;
    let size_header = widgets.size_header;
    let query = repo_find_query(reload);
    let from_text = reload.changes.repo_find_from.borrow().clone();
    let to_text = reload.changes.repo_find_to.borrow().clone();
    let deep_text = reload.changes.repo_find_deep.borrow().clone();
    let custom = workdir::repo_find_custom(
        query.line_kind,
        query.longest_over,
        query.lines_over,
        query.size_kind,
        query.min_bytes,
        query.min_characters,
        &from_text,
        &to_text,
        &deep_text,
        query.sort,
    );
    reset.set_visible(custom);
    let next_line =
        if query.deep_hits.is_some() || !workdir::repo_search_terms(&deep_text).is_empty() {
            "Matches"
        } else {
            repo_line_header(query.line_kind)
        };
    let next_size = repo_size_header(query.size_kind);
    let headers_changed = repo_column_title_text(&line_header).as_deref() != Some(next_line)
        || repo_column_title_text(&size_header).as_deref() != Some(next_size);
    set_repo_column_title(&line_header, next_line);
    set_repo_column_title(&size_header, next_size);
    if next_line == "Matches" {
        line_header.set_tooltip_text(Some(workdir::REPO_FIND_CHARACTERS_HINT));
    } else {
        line_header.set_tooltip_text(None);
    }
    paint_repo_sort_arrows(reload);
    let (shown, listed, ready) = {
        let cache = reload.changes.repo_tally_cache.borrow();
        if let Some((_, tally)) = cache.as_ref() {
            let shown = workdir::filter_repo_files(&tally.rows, &query)
                .into_iter()
                .cloned()
                .collect::<Vec<_>>();
            (shown, tally.rows.len() as u64, true)
        } else {
            (Vec::new(), 0u64, false)
        }
    };
    if !ready {
        results.set_visible_child_name("wait");
        let mut hits = reload.changes.repo_find_hits.borrow_mut();
        hits.clear();
        return;
    }
    count.set_label(&workdir::repo_find_count_label(shown.len() as u64, listed));
    let page = if shown.is_empty() { "none" } else { "rows" };
    results.set_visible_child_name(page);
    let deep = query.deep_hits.is_some();
    let painted = list.row_at_index(0).is_some();
    let same = !headers_changed
        && !deep
        && painted == !shown.is_empty()
        && repo_find_rows_match(&reload.changes.repo_find_hits.borrow(), &shown);
    reload.changes.repo_find_hits.replace(shown);
    if same {
        if reload.changes.repo_tree_linked.get() {
            apply_tree_rows(reload);
        }
        return;
    }
    reload.changes.repo_find_window.set((usize::MAX, 0));
    bind_repo_find_scroll(reload, &list);
    paint_repo_find_window(reload, 0, true);
    if reload.changes.repo_tree_linked.get() {
        apply_tree_rows(reload);
    }
}

fn repo_find_rows_match(left: &[workdir::RepoFileRow], right: &[workdir::RepoFileRow]) -> bool {
    left.len() == right.len()
        && left.iter().zip(right).all(|(left, right)| {
            left.path == right.path
                && left.characters == right.characters
                && left.lines == right.lines
                && left.longest_line == right.longest_line
                && left.bytes == right.bytes
                && left.modified == right.modified
        })
}

fn bind_repo_search_preview_scroll(scroll: &gtk::ScrolledWindow, guard: Option<Rc<Cell<bool>>>) {
    for adj in [scroll.vadjustment(), scroll.hadjustment()] {
        let seen = Rc::new(Cell::new(adj.value()));
        let widget = scroll.clone();
        let guard = guard.clone();
        adj.connect_value_changed(move |adj| {
            if guard.as_ref().is_some_and(|guard| guard.get())
                || repo_search_scroll_quiet(widget.upcast_ref())
                || repo_search_preview_waiting(widget.upcast_ref())
            {
                seen.set(adj.value());
                return;
            }
            let value = adj.value();
            if (value - seen.replace(value)).abs() > 0.5 {
                repo_search_weight(widget.upcast_ref(), true);
            }
        });
    }
}

fn bind_repo_find_scroll(reload: &HistoryReload, list: &gtk::ListBox) {
    if reload.changes.repo_find_scroll_bound.get() {
        return;
    }
    let Some(scroll) = list
        .ancestor(gtk::ScrolledWindow::static_type())
        .and_then(|widget| widget.downcast::<gtk::ScrolledWindow>().ok())
    else {
        return;
    };
    reload.changes.repo_find_scroll_bound.set(true);
    scroll
        .vscrollbar()
        .add_controller(gtk::EventControllerMotion::new());
    scroll
        .hscrollbar()
        .add_controller(gtk::EventControllerMotion::new());
    let reload_scroll = reload.clone();
    let list_scroll = list.clone();
    let scroll_hold = scroll.clone();
    let seen_scroll = Rc::new(Cell::new(scroll.vadjustment().value()));
    scroll.vadjustment().connect_value_changed(move |adj| {
        let value = adj.value();
        let moved = (value - seen_scroll.replace(value)).abs() > 0.5;
        if reload_scroll.changes.repo_find_window_lock.get()
            || repo_search_scroll_quiet(list_scroll.upcast_ref())
        {
            return;
        }
        if moved
            && !repo_search_preview_waiting(list_scroll.upcast_ref())
            && !repo_search_selection_scroll(list_scroll.upcast_ref(), &scroll_hold)
        {
            repo_search_weight(list_scroll.upcast_ref(), false);
        }
        let row = reload_scroll.changes.repo_find_row_px.get().max(1) as f64;
        let first = (adj.value() / row).floor().max(0.0) as usize;
        paint_repo_find_window(&reload_scroll, first, false);
    });
}

fn repo_find_visible_count(list: &gtk::ListBox, row_px: i32) -> usize {
    let row = row_px.max(1) as f64;
    let Some(scroll) = list
        .ancestor(gtk::ScrolledWindow::static_type())
        .and_then(|widget| widget.downcast::<gtk::ScrolledWindow>().ok())
    else {
        return HISTORY_VISIBLE_FALLBACK;
    };
    let page = scroll.vadjustment().page_size();
    if page <= 1.0 {
        return HISTORY_VISIBLE_FALLBACK;
    }
    (page / row).ceil().max(1.0) as usize
}

fn repo_find_spacer(px: i32) -> gtk::ListBoxRow {
    let filler = gtk::Box::new(gtk::Orientation::Vertical, 0);
    filler.set_height_request(px);
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    row.set_selectable(false);
    row.set_focusable(false);
    row.add_css_class("repo-search-spacer");
    row.set_height_request(px);
    row.set_child(Some(&filler));
    row
}

fn set_repo_find_spacer_px(row: &gtk::ListBoxRow, px: i32) {
    if row.height_request() != px {
        row.set_height_request(px);
    }
    if let Some(child) = row.child() {
        if child.height_request() != px {
            child.set_height_request(px);
        }
    }
}

fn repo_find_child_rows(list: &gtk::ListBox) -> Vec<gtk::ListBoxRow> {
    let mut rows = Vec::new();
    let mut next = list.first_child();
    while let Some(child) = next {
        next = child.next_sibling();
        if let Ok(row) = child.downcast::<gtk::ListBoxRow>() {
            rows.push(row);
        }
    }
    rows
}

fn repo_find_split_rows(
    mut rows: Vec<gtk::ListBoxRow>,
) -> (
    Option<gtk::ListBoxRow>,
    Vec<gtk::ListBoxRow>,
    Option<gtk::ListBoxRow>,
) {
    let lead = if rows
        .first()
        .is_some_and(|row| row.has_css_class("repo-search-spacer"))
    {
        Some(rows.remove(0))
    } else {
        None
    };
    let tail = if rows
        .last()
        .is_some_and(|row| row.has_css_class("repo-search-spacer"))
    {
        rows.pop()
    } else {
        None
    };
    (lead, rows, tail)
}

fn place_repo_find_spacer(
    list: &gtk::ListBox,
    row: Option<gtk::ListBoxRow>,
    px: i32,
    at_start: bool,
) {
    if px <= 0 {
        if let Some(row) = row {
            list.remove(&row);
        }
        return;
    }
    if let Some(row) = row {
        set_repo_find_spacer_px(&row, px);
        return;
    }
    let spacer = repo_find_spacer(px);
    if at_start {
        list.insert(&spacer, 0);
    } else {
        list.append(&spacer);
    }
}

fn repo_find_row_index(list: &gtk::ListBox, row: &gtk::ListBoxRow) -> i32 {
    let mut index = 0i32;
    let mut next = list.first_child();
    while let Some(child) = next {
        if child.downcast_ref::<gtk::ListBoxRow>() == Some(row) {
            return index;
        }
        index += 1;
        next = child.next_sibling();
    }
    -1
}

fn sync_repo_find_icon(icon: &gtk::Image, path: &str) {
    let next = file_mime_icon(path);
    let replace = icon
        .gicon()
        .is_none_or(|got| !got.equal(next.gicon().as_ref()));
    if replace {
        if let Some(gicon) = next.gicon() {
            icon.set_from_gicon(&gicon);
        }
    }
    icon.set_pixel_size(TREE_ICON_PX);
}

fn write_repo_find_row(
    row: &gtk::ListBoxRow,
    file: &workdir::RepoFileRow,
    query: &workdir::RepoFindQuery,
) {
    let cells = workdir::repo_find_row_cells(file, query);
    row.set_widget_name(&file.path);
    row.set_tooltip_text(Some(&file.path));
    let Some(line) = row.child() else {
        return;
    };
    let Some(file_cell) = line.first_child() else {
        return;
    };
    if let Some(icon) = file_cell
        .first_child()
        .and_then(|widget| widget.downcast::<gtk::Image>().ok())
    {
        sync_repo_find_icon(&icon, &file.path);
    }
    let Some(name_col) = file_cell
        .first_child()
        .and_then(|widget| widget.next_sibling())
    else {
        return;
    };
    if let Some(name) = name_col
        .first_child()
        .and_then(|widget| widget.downcast::<gtk::Label>().ok())
    {
        name.set_label(&cells.file);
    }
    if let Some(path) = name_col
        .first_child()
        .and_then(|widget| widget.next_sibling())
        .and_then(|widget| widget.downcast::<gtk::Label>().ok())
    {
        path.set_label(&cells.path);
    }
    let values = [
        cells.line.as_str(),
        cells.size.as_str(),
        cells.modified.as_str(),
    ];
    let mut metric = file_cell.next_sibling();
    for text in values {
        let Some(widget) = metric else {
            break;
        };
        metric = widget.next_sibling();
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            label.set_label(text);
        }
    }
}

fn reuse_repo_find_window(
    reload: &HistoryReload,
    list: &gtk::ListBox,
    share: &Rc<RepoColumnShare>,
    header: &gtk::Widget,
    range: std::ops::Range<usize>,
    old: (usize, usize),
    row_px: i32,
) {
    let stored = reload.changes.repo_find_hits.borrow().len();
    let lead_px = (range.start as i32).saturating_mul(row_px);
    let tail_px = (stored.saturating_sub(range.end) as i32).saturating_mul(row_px);
    let (mut lead, data, mut tail) = repo_find_split_rows(repo_find_child_rows(list));
    if lead.is_some() && tail.is_none() && data.is_empty() && lead_px == 0 {
        tail = lead.take();
    }
    place_repo_find_spacer(list, lead, lead_px, true);
    let old_valid = old.0 < old.1;
    let old_count = if old_valid { old.1 - old.0 } else { 0 };
    let overlap_lo = if old_valid {
        old.0.max(range.start)
    } else {
        range.start
    };
    let overlap_hi = if old_valid {
        old.1.min(range.end)
    } else {
        range.start
    };
    let mapped = old_valid && data.len() == old_count;
    let mut pool = Vec::new();
    if mapped {
        for (offset, row) in data.into_iter().enumerate() {
            let index = old.0 + offset;
            if index >= overlap_lo && index < overlap_hi {
                continue;
            }
            list.remove(&row);
            pool.push(row);
        }
    } else {
        for row in data {
            list.remove(&row);
            pool.push(row);
        }
    }
    let entering = {
        let hits = reload.changes.repo_find_hits.borrow();
        let mut files = Vec::new();
        for index in range.clone() {
            if mapped && index >= overlap_lo && index < overlap_hi {
                continue;
            }
            if let Some(file) = hits.get(index) {
                files.push((index, file.clone()));
            }
        }
        files
    };
    let query = repo_find_query(reload);
    let overlap_live = mapped && overlap_lo < overlap_hi;
    let mut before = Vec::new();
    let mut after = Vec::new();
    for (index, file) in entering {
        let row = if let Some(row) = pool.pop() {
            write_repo_find_row(&row, &file, &query);
            row
        } else {
            repo_find_row(&file, &query, share, header)
        };
        if overlap_live && index < overlap_lo {
            before.push(row);
        } else {
            after.push(row);
        }
    }
    drop(pool);
    for (offset, row) in before.iter().enumerate() {
        let pos = i32::from(lead_px > 0) + i32::try_from(offset).unwrap_or(i32::MAX);
        list.insert(row, pos);
    }
    for row in &after {
        if let Some(tail) = tail.as_ref() {
            list.insert(row, repo_find_row_index(list, tail));
        } else {
            list.append(row);
        }
    }
    place_repo_find_spacer(list, tail, tail_px, false);
}

fn paint_repo_find_window(reload: &HistoryReload, first_visible: usize, force: bool) {
    let Some(widgets) = reload.changes.repo_search_widgets.borrow().clone() else {
        return;
    };
    let row_px = reload.changes.repo_find_row_px.get().max(1);
    let visible = repo_find_visible_count(&widgets.list, row_px);
    let stored = reload.changes.repo_find_hits.borrow().len();
    let range = history_window_range(first_visible, visible, HISTORY_OVERSCAN, stored);
    let next = (range.start, range.end);
    let current = reload.changes.repo_find_window.get();
    if !force && history_viewport_covers(first_visible, visible, current) {
        return;
    }
    if !force && current == next {
        return;
    }
    reload.changes.repo_find_window_lock.set(true);
    let share = header_column_share(&widgets.header);
    if force {
        share.reset();
        widgets.header.queue_resize();
        widgets.list.remove_all();
        if range.start > 0 {
            widgets
                .list
                .append(&repo_find_spacer(range.start as i32 * row_px));
        }
        {
            let query = repo_find_query(reload);
            let hits = reload.changes.repo_find_hits.borrow();
            let header = widgets.header.clone().upcast::<gtk::Widget>();
            for file in &hits[range.start..range.end] {
                widgets
                    .list
                    .append(&repo_find_row(file, &query, &share, &header));
            }
        }
        let tail = stored.saturating_sub(range.end);
        if tail > 0 {
            widgets.list.append(&repo_find_spacer(tail as i32 * row_px));
        }
    } else {
        let header = widgets.header.clone().upcast::<gtk::Widget>();
        reuse_repo_find_window(
            reload,
            &widgets.list,
            &share,
            &header,
            range,
            current,
            row_px,
        );
    }
    reload.changes.repo_find_window.set(next);
    let keep = reload.changes.repo_find_selected.borrow().clone();
    let found = select_repo_find_path(&widgets.list, &keep);
    if !found {
        widgets.list.select_row(None::<&gtk::ListBoxRow>);
    }
    reload.changes.repo_find_window_lock.set(false);
    if force && !keep.is_empty() && !found {
        let listed = {
            let hits = reload.changes.repo_find_hits.borrow();
            hits.iter().any(|row| row.path == keep)
        };
        if !listed {
            reload.changes.repo_find_selected.replace(String::new());
            clear_repo_search_preview();
        }
    }
}

fn select_repo_find_path(list: &gtk::ListBox, path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    let mut next = list.first_child();
    while let Some(child) = next {
        if child.widget_name().as_str() == path {
            if let Some(row) = child.downcast_ref::<gtk::ListBoxRow>() {
                list.select_row(Some(row));
                return true;
            }
        }
        next = child.next_sibling();
    }
    false
}

fn header_column_share(header: &impl IsA<gtk::Widget>) -> Rc<RepoColumnShare> {
    header
        .as_ref()
        .layout_manager()
        .and_then(|manager| manager.downcast::<RepoColumnLayout>().ok())
        .map(|layout| layout.share())
        .unwrap_or_else(RepoColumnShare::new)
}

fn linked_rows_from_hits(reload: &HistoryReload) -> Vec<workdir::VisibleRow> {
    let paths: Vec<PathBuf> = reload
        .changes
        .repo_find_hits
        .borrow()
        .iter()
        .map(|row| PathBuf::from(&row.path))
        .collect();
    let refs: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
    let expanded = reload.changes.expanded.borrow();
    workdir::rows_for_hits(&refs, &expanded)
}

#[cfg(test)]
fn repo_named_widget<T: IsA<gtk::Widget>>(reload: &HistoryReload, name: &str) -> Option<T> {
    let host = reload.editor.repo_search_host();
    if let Some(found) = find_named_widget::<T>(host.upcast_ref(), name) {
        return Some(found);
    }
    if let Some(found) = find_named_widget::<T>(reload.changes.files_page.upcast_ref(), name) {
        return Some(found);
    }
    find_named_widget::<T>(reload.editor.header_row.upcast_ref(), name)
}

#[cfg(test)]
fn find_named_widget<T: IsA<gtk::Widget>>(widget: &gtk::Widget, name: &str) -> Option<T> {
    if widget.widget_name() == name {
        if let Ok(found) = widget.clone().downcast::<T>() {
            return Some(found);
        }
    }
    let mut next = widget.first_child();
    while let Some(child) = next {
        if let Some(found) = find_named_widget::<T>(&child, name) {
            return Some(found);
        }
        next = child.next_sibling();
    }
    None
}

struct RepoSearchPreviewSlot {
    token: u64,
    apply: Rc<dyn Fn(u64, String, RepoSearchPrepared)>,
    clear: Rc<dyn Fn()>,
}

struct RepoSearchTermMark {
    settings: sourceview5::SearchSettings,
    context: sourceview5::SearchContext,
    nav: MdPreviewNav,
}

thread_local! {
    static REPO_SEARCH_PREVIEW: RefCell<Option<RepoSearchPreviewSlot>> = const { RefCell::new(None) };
    static REPO_SEARCH_TERM_MARK: RefCell<Option<RepoSearchTermMark>> = const { RefCell::new(None) };
}

static REPO_SEARCH_PREVIEW_TOKEN: AtomicU64 = AtomicU64::new(1);

fn clear_repo_search_preview() {
    let clear = REPO_SEARCH_PREVIEW
        .with(|slot| slot.borrow().as_ref().map(|preview| preview.clear.clone()));
    if let Some(clear) = clear {
        clear();
    }
}

fn repo_search_preview_token() -> Option<u64> {
    REPO_SEARCH_PREVIEW.with(|slot| slot.borrow().as_ref().map(|preview| preview.token))
}

fn repo_search_unreadable(path: &str) -> String {
    format!("{path} could not be read.")
}

struct RepoSearchPreviewJob {
    token: u64,
    gen: u64,
    path: String,
    full: PathBuf,
}

struct RepoSearchPreviewInbox {
    job: Mutex<Option<RepoSearchPreviewJob>>,
    wake: Condvar,
}

fn repo_search_preview_inbox() -> &'static RepoSearchPreviewInbox {
    static INBOX: OnceLock<RepoSearchPreviewInbox> = OnceLock::new();
    INBOX.get_or_init(|| RepoSearchPreviewInbox {
        job: Mutex::new(None),
        wake: Condvar::new(),
    })
}

fn submit_repo_search_preview(job: RepoSearchPreviewJob) {
    static START: Once = Once::new();
    START.call_once(|| {
        let _ = repo_search_preview_inbox();
        std::thread::Builder::new()
            .name("repo-search-preview".into())
            .spawn(repo_search_preview_loop)
            .expect("repo search preview worker");
    });
    let inbox = repo_search_preview_inbox();
    {
        let mut slot = inbox.job.lock().unwrap_or_else(|err| err.into_inner());
        *slot = Some(job);
    }
    inbox.wake.notify_one();
}

fn repo_search_preview_loop() {
    let inbox = repo_search_preview_inbox();
    loop {
        let job = {
            let mut slot = inbox.job.lock().unwrap_or_else(|err| err.into_inner());
            while slot.is_none() {
                slot = inbox.wake.wait(slot).unwrap_or_else(|err| err.into_inner());
            }
            slot.take().expect("preview job")
        };
        let prepared = match std::fs::read(&job.full) {
            Ok(bytes) => classify_repo_search_bytes(&job.path, bytes),
            Err(_) => RepoSearchPrepared::Unreadable,
        };
        let newer = inbox
            .job
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .is_some();
        if newer {
            continue;
        }
        let token = job.token;
        let gen = job.gen;
        let path = job.path;
        glib::idle_add_once(move || deliver_repo_search_preview(token, gen, path, prepared));
    }
}

fn begin_repo_search_read(reload: &HistoryReload, path: &str, gen: u64, ticket: &Rc<Cell<u64>>) {
    if ticket.get() != gen {
        return;
    }
    let root = {
        let opened = reload.opened_repo.borrow();
        opened.clone()
    };
    let Some(root) = root else {
        deliver_repo_search_preview(
            repo_search_preview_token().unwrap_or(0),
            gen,
            path.to_string(),
            RepoSearchPrepared::Unreadable,
        );
        return;
    };
    let Some(token) = repo_search_preview_token() else {
        return;
    };
    submit_repo_search_preview(RepoSearchPreviewJob {
        token,
        gen,
        path: path.to_string(),
        full: root.join(path),
    });
}

fn deliver_repo_search_preview(token: u64, gen: u64, path: String, prepared: RepoSearchPrepared) {
    let apply = REPO_SEARCH_PREVIEW.with(|slot| {
        let slot = slot.borrow();
        slot.as_ref()
            .and_then(|preview| (preview.token == token).then(|| preview.apply.clone()))
    });
    if let Some(apply) = apply {
        apply(gen, path, prepared);
    }
}

/// Characters of one unwrapped line shaped on the UI thread.
const REPO_SEARCH_PREVIEW_SPAN: usize = 512;
/// Same inset as the Files source view. The long-line slide adds to the left edge.
const REPO_SEARCH_PREVIEW_INSET: i32 = 8;

struct RepoSearchLine {
    start: usize,
    end: usize,
    /// Byte offset of each character relative to `start`. Absent when the line is ASCII.
    chars: Option<Box<[usize]>>,
}

struct RepoSearchSource {
    text: Arc<str>,
    lines: Box<[RepoSearchLine]>,
    longest: usize,
    chars: usize,
}

enum RepoSearchPrepared {
    Unreadable,
    Media {
        kind: media::PreviewKind,
        bytes: Vec<u8>,
        fallback: Box<RepoSearchPrepared>,
    },
    Markdown(Arc<str>),
    Source(Arc<RepoSearchSource>),
    Binary,
}

struct RepoSearchPreviewText {
    source: Option<Arc<RepoSearchSource>>,
    column: usize,
    advance: i32,
    longest: usize,
}

fn classify_repo_search_bytes(path: &str, bytes: Vec<u8>) -> RepoSearchPrepared {
    if let Some(kind) = media::preview_kind(Path::new(path), Some(bytes.as_slice())) {
        let fallback = classify_repo_search_text(path, &bytes);
        return RepoSearchPrepared::Media {
            kind,
            bytes,
            fallback: Box::new(fallback),
        };
    }
    classify_repo_search_text(path, &bytes)
}

fn classify_repo_search_text(path: &str, bytes: &[u8]) -> RepoSearchPrepared {
    if !bytes.contains(&0) {
        if let Ok(text) = std::str::from_utf8(bytes) {
            if crate::markdown::paths::is_markdown_path(Path::new(path)) {
                return RepoSearchPrepared::Markdown(Arc::from(text));
            }
            return RepoSearchPrepared::Source(Arc::new(index_repo_search_source(text)));
        }
    }
    RepoSearchPrepared::Binary
}

fn index_repo_search_source(text: &str) -> RepoSearchSource {
    let bytes = text.as_bytes();
    let mut lines = Vec::new();
    let mut longest = 0usize;
    let mut cursor = 0usize;
    loop {
        let newline = bytes[cursor..]
            .iter()
            .position(|byte| *byte == b'\n')
            .map(|offset| cursor + offset);
        let (content_end, next, finished) = if let Some(newline) = newline {
            let content_end = if newline > cursor && bytes[newline - 1] == b'\r' {
                newline - 1
            } else {
                newline
            };
            (content_end, newline + 1, false)
        } else {
            let end = bytes.len();
            let content_end = if end > cursor && bytes[end - 1] == b'\r' {
                end - 1
            } else {
                end
            };
            (content_end, end, true)
        };
        push_repo_search_line(&mut lines, text, cursor, content_end, &mut longest);
        if finished {
            break;
        }
        cursor = next;
        if cursor == bytes.len() {
            push_repo_search_line(&mut lines, text, cursor, cursor, &mut longest);
            break;
        }
    }
    RepoSearchSource {
        text: Arc::from(text),
        lines: lines.into_boxed_slice(),
        longest,
        chars: text.chars().count(),
    }
}

fn push_repo_search_line(
    lines: &mut Vec<RepoSearchLine>,
    text: &str,
    start: usize,
    end: usize,
    longest: &mut usize,
) {
    let slice = &text[start..end];
    let ascii = slice.is_ascii();
    let count = if ascii {
        slice.len()
    } else {
        slice.chars().count()
    };
    *longest = (*longest).max(count);
    let chars = if ascii {
        None
    } else {
        Some(
            slice
                .char_indices()
                .map(|(offset, _)| offset)
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        )
    };
    lines.push(RepoSearchLine { start, end, chars });
}

fn repo_search_line_slice<'a>(
    text: &'a str,
    line: &RepoSearchLine,
    origin: usize,
    span: usize,
) -> &'a str {
    let len = line
        .chars
        .as_ref()
        .map_or(line.end - line.start, |map| map.len());
    if origin >= len || span == 0 {
        return "";
    }
    let take = span.min(len - origin);
    let (from, to) = if let Some(map) = line.chars.as_ref() {
        let from = line.start + map[origin];
        let to = if origin + take == len {
            line.end
        } else {
            line.start + map[origin + take]
        };
        (from, to)
    } else {
        (line.start + origin, line.start + origin + take)
    };
    &text[from..to]
}

fn repo_search_char_advance(view: &gtk::TextView) -> i32 {
    let ctx = view.pango_context();
    let metrics = ctx.metrics(ctx.font_description().as_ref(), None);
    let char_pango = metrics
        .approximate_char_width()
        .max(metrics.approximate_digit_width())
        .max(1);
    ((char_pango + gtk::pango::SCALE - 1) / gtk::pango::SCALE).max(1)
}

fn repo_search_preview_window(source: &RepoSearchSource, column: usize, span: usize) -> String {
    let mut out = String::new();
    for (index, line) in source.lines.iter().enumerate() {
        if index > 0 {
            out.push('\n');
        }
        out.push_str(repo_search_line_slice(&source.text, line, column, span));
    }
    out
}

fn forget_repo_search_text(
    body: &gtk::TextView,
    state: &Rc<RefCell<RepoSearchPreviewText>>,
    guard: &Rc<Cell<bool>>,
) {
    let painting = guard.replace(true);
    {
        let mut st = state.borrow_mut();
        st.source = None;
        st.column = usize::MAX;
        st.longest = 0;
    }
    if !painting {
        body.set_left_margin(REPO_SEARCH_PREVIEW_INSET);
        body.set_size_request(-1, -1);
        body.buffer().set_text("");
        guard.set(false);
    }
}

fn place_repo_search_text_slide(body: &gtk::TextView, origin: usize, advance: i32, longest: usize) {
    let margin = REPO_SEARCH_PREVIEW_INSET.saturating_add((origin as i32).saturating_mul(advance));
    if body.left_margin() != margin {
        body.set_left_margin(margin);
    }
    let width_px = (longest as i32).saturating_mul(advance).max(1);
    if body.width_request() != width_px {
        body.set_size_request(width_px, -1);
    }
}

fn set_repo_search_highlight(body: &gtk::TextView, chars: usize) {
    use sourceview5::prelude::BufferExt;
    let buf = body.buffer();
    let Some(buf) = buf.downcast_ref::<sourceview5::Buffer>() else {
        return;
    };
    buf.set_highlight_syntax(crate::worktree::policy::editor_highlights(chars));
}

fn replace_repo_search_lines(
    buffer: &gtk::TextBuffer,
    source: &RepoSearchSource,
    origin: usize,
    span: usize,
) {
    for (index, line) in source.lines.iter().enumerate() {
        let slice = repo_search_line_slice(&source.text, line, origin, span);
        let Some(start) = buffer.iter_at_line(i32::try_from(index).unwrap_or(i32::MAX)) else {
            break;
        };
        let mut end = start;
        if !end.ends_line() {
            end.forward_to_line_end();
        }
        if buffer.text(&start, &end, false).as_str() == slice {
            continue;
        }
        let mut start = start;
        buffer.delete(&mut start, &mut end);
        if !slice.is_empty() {
            buffer.insert(&mut start, slice);
        }
    }
}

fn show_repo_search_text_window(
    body: &gtk::TextView,
    scroll: &gtk::ScrolledWindow,
    state: &Rc<RefCell<RepoSearchPreviewText>>,
    guard: &Rc<Cell<bool>>,
    value: f64,
) {
    if guard.replace(true) {
        return;
    }
    let (advance, column, longest, empty) = {
        let st = state.borrow();
        (
            st.advance.max(1),
            st.column,
            st.longest,
            st.source.is_none(),
        )
    };
    if empty {
        guard.set(false);
        return;
    }
    let width_now = scroll.width();
    let view_px = if width_now > 1 {
        width_now
    } else {
        advance.saturating_mul(160)
    };
    let view_chars = (view_px / advance).max(1) as usize;
    let want = (value / f64::from(advance)).floor().max(0.0) as usize;
    let covered_end = column.saturating_add(REPO_SEARCH_PREVIEW_SPAN);
    if column != usize::MAX && want >= column && want.saturating_add(view_chars) <= covered_end {
        guard.set(false);
        return;
    }
    let origin = want.min(longest.saturating_sub(REPO_SEARCH_PREVIEW_SPAN));
    let source = state.borrow().source.clone();
    let Some(source) = source else {
        guard.set(false);
        return;
    };
    {
        let mut st = state.borrow_mut();
        st.column = origin;
    }
    place_repo_search_text_slide(body, origin, advance, longest);
    if column == usize::MAX {
        set_repo_search_highlight(body, source.chars);
        let shown = repo_search_preview_window(&source, origin, REPO_SEARCH_PREVIEW_SPAN);
        body.buffer().set_text(&shown);
    } else {
        replace_repo_search_lines(&body.buffer(), &source, origin, REPO_SEARCH_PREVIEW_SPAN);
    }
    let width_px = (longest as i32).saturating_mul(advance).max(1);
    let adj = scroll.hadjustment();
    let upper = f64::from(width_px);
    if adj.upper() < upper {
        adj.set_upper(upper);
    }
    if (adj.value() - value).abs() > 0.5 {
        let max = (upper - adj.page_size()).max(0.0);
        adj.set_value(value.min(max));
    }
    guard.set(false);
}

fn repo_search_markdown_nav(md_box: &gtk::Box, md_scroll: &gtk::ScrolledWindow) -> MdPreviewNav {
    MdPreviewNav {
        workdir: Rc::new(RefCell::new(None)),
        file_rel: Rc::new(RefCell::new(None)),
        md_box: md_box.clone(),
        md_scroll: md_scroll.clone(),
        headings: Rc::new(RefCell::new(std::collections::HashMap::new())),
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
        fill_scroll: Rc::new(Cell::new(crate::editor::PreviewFillScroll::Top)),
        link_popover: Rc::new(RefCell::new(None)),
        source: Rc::new(RefCell::new(String::new())),
        yaml_hidden: Rc::new(Cell::new(false)),
        yaml_file: Rc::new(RefCell::new(None)),
        yaml_tracked: Rc::new(Cell::new(false)),
        source_view: gtk::glib::WeakRef::default(),
    }
}

fn clear_repo_search_markdown(nav: &MdPreviewNav) {
    nav.fill_gen.set(nav.fill_gen.get().wrapping_add(1));
    crate::editor::clear_box(&nav.md_box);
}

fn paint_repo_search_prepared(
    path: &str,
    prepared: RepoSearchPrepared,
    workdir: Option<&Path>,
    stack: &gtk::Stack,
    body: &sourceview5::View,
    scroll: &gtk::ScrolledWindow,
    nav: &MdPreviewNav,
    binary: &gtk::Label,
    media_view: &crate::preview::media_view::MediaView,
    empty: &gtk::Label,
    text: &Rc<RefCell<RepoSearchPreviewText>>,
    guard: &Rc<Cell<bool>>,
) {
    match prepared {
        RepoSearchPrepared::Unreadable => {
            forget_repo_search_text(body.upcast_ref(), text, guard);
            clear_repo_search_markdown(nav);
            empty.set_text(&repo_search_unreadable(path));
            stack.set_visible_child_name("empty");
        }
        RepoSearchPrepared::Media {
            kind,
            bytes,
            fallback,
        } => {
            if media_view.show(kind, &bytes) {
                if media_view.root.parent().is_none() {
                    let host = stack.child_by_name("media");
                    if let Some(host) = host {
                        if let Some(host) = host.downcast_ref::<gtk::Box>() {
                            host.append(&media_view.root);
                        }
                    }
                }
                forget_repo_search_text(body.upcast_ref(), text, guard);
                clear_repo_search_markdown(nav);
                stack.set_visible_child_name("media");
            } else {
                paint_repo_search_prepared(
                    path, *fallback, workdir, stack, body, scroll, nav, binary, media_view, empty,
                    text, guard,
                );
            }
        }
        RepoSearchPrepared::Markdown(markdown) => {
            forget_repo_search_text(body.upcast_ref(), text, guard);
            {
                let mut root = nav.workdir.borrow_mut();
                *root = workdir.map(Path::to_path_buf);
            }
            {
                let mut rel = nav.file_rel.borrow_mut();
                *rel = Some(PathBuf::from(path));
            }
            nav.fill_scroll.set(crate::editor::PreviewFillScroll::Top);
            fill_markdown_preview(&nav.md_box, &markdown, nav);
            stack.set_visible_child_name("markdown");
        }
        RepoSearchPrepared::Source(source) => {
            clear_repo_search_markdown(nav);
            let language =
                sourceview5::LanguageManager::default().guess_language(Some(Path::new(path)), None);
            {
                use sourceview5::prelude::BufferExt;
                let buf = body.buffer();
                if let Some(buf) = buf.downcast_ref::<sourceview5::Buffer>() {
                    buf.set_language(language.as_ref());
                }
            }
            let advance = repo_search_char_advance(body.upcast_ref());
            let longest = source.longest;
            {
                let mut st = text.borrow_mut();
                st.source = Some(source);
                st.column = usize::MAX;
                st.advance = advance;
                st.longest = longest;
            }
            stack.set_visible_child_name("text");
            show_repo_search_text_window(body.upcast_ref(), scroll, text, guard, 0.0);
        }
        RepoSearchPrepared::Binary => {
            forget_repo_search_text(body.upcast_ref(), text, guard);
            clear_repo_search_markdown(nav);
            binary.set_text(&binary_message(path));
            stack.set_visible_child_name("fallback");
        }
    }
}

fn open_repo_find_row(reload: &HistoryReload, path: &str) {
    if !save_editor_file(reload) {
        return;
    }
    reload.editor.park_repo_on_data();
    if reload.changes.tab.get() != workdir::RepoTab::Repository {
        show_repo_tab(reload, workdir::RepoTab::Repository, true);
    }
    reload.content_host.set_visible_child_name("editor");
    let rel = Path::new(path);
    let line = repo_search_open_line(reload);
    let current = reload.changes.tree_current.borrow().clone();
    let already = current.as_deref() == Some(rel) && reload.editor.shows(rel);
    reload.editor.queue_repo_open_line(line);
    reveal_tree_path(reload, rel);
    if already {
        let line = reload.editor.take_repo_open_line();
        reload.editor.place_repo_open_line(line);
    } else if reload.editor.repo_open_line_pending() && !reload.editor.repo_compare_close_pending()
    {
        reload.editor.take_repo_open_line();
    }
}

fn repo_search_open_line(reload: &HistoryReload) -> i32 {
    let host = reload.editor.repo_search_host();
    let Some(stack) = find_child_named(host.upcast_ref(), "repo-search-preview")
        .and_then(|widget| widget.downcast::<gtk::Stack>().ok())
    else {
        return 0;
    };
    if stack.visible_child_name().as_deref() != Some("text") {
        return 0;
    }
    let Some(view) = repo_search_source_view(stack.upcast_ref()) else {
        return 0;
    };
    let rect = view.visible_rect();
    let (iter, _) = view.line_at_y(rect.y());
    iter.line().max(0)
}

fn repo_search_source_view(widget: &gtk::Widget) -> Option<sourceview5::View> {
    if let Some(view) = widget.downcast_ref::<sourceview5::View>() {
        return Some(view.clone());
    }
    let mut next = widget.first_child();
    while let Some(child) = next {
        if let Some(found) = repo_search_source_view(&child) {
            return Some(found);
        }
        next = child.next_sibling();
    }
    None
}

fn spawn_repo_tally(reload: &HistoryReload, repo: &Path) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let owned = [
        exe.into_os_string(),
        std::ffi::OsString::from(workdir::REPO_TALLY_ARG),
        repo.as_os_str().to_os_string(),
    ];
    let argv: Vec<&std::ffi::OsStr> = owned.iter().map(std::ffi::OsString::as_os_str).collect();
    let Ok(child) = gio::Subprocess::newv(
        &argv,
        gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE,
    ) else {
        return;
    };
    let gen = reload.changes.repo_tally_gen.get().wrapping_add(1);
    reload.changes.repo_tally_gen.set(gen);
    reload.changes.repo_tally_child.replace(Some(child.clone()));
    reload
        .changes
        .repo_tally_repo
        .replace(Some(repo.to_path_buf()));
    arm_repo_load_dialog(reload, gen, true);
    let reload = reload.clone();
    let repo = repo.to_path_buf();
    child.communicate_utf8_async(None, None::<&gio::Cancellable>, move |result| {
        if reload.changes.repo_tally_gen.get() != gen {
            return;
        }
        reload.changes.repo_tally_child.borrow_mut().take();
        close_repo_load_dialog(&reload);
        let Ok((Some(text), _)) = result else {
            return;
        };
        let Some(tally) = workdir::parse_repo_tally_output(text.as_str()) else {
            return;
        };
        apply_repo_tally(&reload, gen, &repo, tally);
    });
}

pub(crate) fn apply_repo_tally(
    reload: &HistoryReload,
    gen: u64,
    repo: &Path,
    tally: workdir::RepoTally,
) {
    if reload.changes.repo_tally_gen.get() != gen {
        return;
    }
    let open = reload.opened_repo.borrow().clone();
    if open.as_deref() != Some(repo) {
        return;
    }
    let report = tally.clone();
    reload
        .changes
        .repo_tally_cache
        .replace(Some((repo.to_path_buf(), tally)));
    schedule_repo_search_build(reload);
    if repository_page_current(reload) {
        paint_repository_page(reload, Some(&report), true);
    }
    if reload.editor.repo_search_showing() {
        refill_repo_find(reload);
    }
}

fn arm_repo_load_dialog(reload: &HistoryReload, gen: u64, tally: bool) {
    let reload = reload.clone();
    glib::timeout_add_local_once(
        Duration::from_millis(workdir::REPO_LOAD_DIALOG_AFTER_MS),
        move || {
            let running = if tally {
                let child = reload.changes.repo_tally_child.borrow();
                reload.changes.repo_tally_gen.get() == gen && child.is_some()
            } else {
                let child = reload.changes.repo_deep_child.borrow();
                reload.changes.repo_deep_gen.get() == gen && child.is_some()
            };
            if !workdir::repo_load_dialog_due(workdir::REPO_LOAD_DIALOG_AFTER_MS, running) {
                return;
            }
            let title = if tally {
                "Loading repository data"
            } else {
                "Searching file contents"
            };
            present_repo_load_dialog(&reload, title);
        },
    );
}

fn present_repo_load_dialog(reload: &HistoryReload, title: &str) {
    let existing = reload.changes.repo_load_dialog.borrow().clone();
    if let Some(dialog) = existing {
        dialog.set_title(title);
        return;
    }
    let label = gtk::Label::new(Some(title));
    label.add_css_class("title-4");
    label.set_margin_top(18);
    label.set_margin_start(18);
    label.set_margin_end(18);
    let spin = gtk::Spinner::new();
    spin.set_size_request(24, 24);
    spin.set_halign(gtk::Align::Center);
    spin.set_margin_top(12);
    spin.start();
    let cancel = gtk::Button::with_label("Cancel");
    cancel.set_halign(gtk::Align::Center);
    cancel.set_margin_top(12);
    cancel.set_margin_bottom(18);
    let reload_cancel = reload.clone();
    cancel.connect_clicked(move |_| {
        cancel_repo_tally(&reload_cancel);
        cancel_repo_deep(&reload_cancel);
        close_repo_load_dialog(&reload_cancel);
    });
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.append(&label);
    body.append(&spin);
    body.append(&cancel);
    let dialog = adw::Dialog::builder()
        .title(title)
        .content_width(320)
        .child(&body)
        .build();
    reload
        .changes
        .repo_load_dialog
        .replace(Some(dialog.clone()));
    dialog.present(Some(&reload.overlay));
}

fn close_repo_load_dialog(reload: &HistoryReload) {
    let dialog = reload.changes.repo_load_dialog.borrow_mut().take();
    if let Some(dialog) = dialog {
        dialog.close();
    }
}

fn cancel_repo_deep(reload: &HistoryReload) {
    let child = reload.changes.repo_deep_child.borrow_mut().take();
    if let Some(child) = child {
        child.force_exit();
    }
    let gen = reload.changes.repo_deep_gen.get().wrapping_add(1);
    reload.changes.repo_deep_gen.set(gen);
}

fn spawn_repo_deep(reload: &HistoryReload, terms: &[String]) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    cancel_repo_deep(reload);
    let mut owned = vec![
        exe.into_os_string(),
        std::ffi::OsString::from(workdir::REPO_DEEP_ARG),
        repo.as_os_str().to_os_string(),
    ];
    owned.extend(terms.iter().map(std::ffi::OsString::from));
    let argv: Vec<&std::ffi::OsStr> = owned.iter().map(std::ffi::OsString::as_os_str).collect();
    let Ok(child) = gio::Subprocess::newv(
        &argv,
        gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE,
    ) else {
        return;
    };
    let gen = reload.changes.repo_deep_gen.get();
    reload.changes.repo_deep_child.replace(Some(child.clone()));
    arm_repo_load_dialog(reload, gen, false);
    let reload = reload.clone();
    child.communicate_utf8_async(None, None::<&gio::Cancellable>, move |result| {
        if reload.changes.repo_deep_gen.get() != gen {
            return;
        }
        reload.changes.repo_deep_child.borrow_mut().take();
        close_repo_load_dialog(&reload);
        let Ok((Some(text), _)) = result else {
            return;
        };
        let Some(hits) = workdir::parse_repo_deep_output(text.as_str()) else {
            return;
        };
        reload.changes.repo_deep_hits.replace(Some(hits));
        refill_repo_find(&reload);
    });
}

fn refresh_repository_tally(reload: &HistoryReload) {
    // An open search page keeps the rows it is showing. The new walk replaces
    // them when it arrives. Blanking the cache here empties the table and Copy.
    let search_open = reload.editor.repo_search_showing();
    if !search_open {
        reload.changes.repo_tally_cache.borrow_mut().take();
    }
    reload.changes.repo_deep_hits.replace(None);
    cancel_repo_deep(reload);
    close_repo_load_dialog(reload);
    let page = repository_page_current(reload);
    if !page && !search_open {
        cancel_repo_tally(reload);
        return;
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        cancel_repo_tally(reload);
        return;
    };
    cancel_repo_tally(reload);
    if page && !search_open {
        paint_repository_page(reload, None, true);
    }
    spawn_repo_tally(reload, &repo);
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
        let stale = editor_disk_mtime(&repo, rel)
            .is_some_and(|mtime| reload.editor.clean_path_mtime_moved(rel, mtime));
        if !stale {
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
            reload.preview.use_preview_line_counts(true);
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
    let dirty_blocked = !editor::reload_allowed(reload.editor.is_dirty());
    let picks = reload.changes.tree_picks.borrow().clone();
    if picks.len() >= 2 {
        if let [left, right] = picks.as_slice() {
            if !tree_current_is_dir(reload, left) && !tree_current_is_dir(reload, right) {
                let parked = reload.compare_collapsed.borrow().is_some();
                if parked {
                    return;
                }
                if reload.editor.shows_compare(left, right) {
                    refresh_open_file_from_disk(reload);
                    return;
                }
                if dirty_blocked {
                    return;
                }
                show_tree_compare_files(reload, left, right);
                return;
            }
        }
        if dirty_blocked {
            return;
        }
        cancel_folder_tally(reload);
        reload.editor.show_none(
            &tree_picks_empty_title(picks.len()),
            tree_picks_empty_body(picks.len()),
        );
        return;
    }
    let Some(rel) = reload.changes.tree_current.borrow().clone() else {
        if dirty_blocked {
            return;
        }
        show_files_empty(reload);
        return;
    };
    if tree_current_is_dir(reload, &rel) {
        if dirty_blocked {
            return;
        }
        present_folder_tally(reload, &rel);
        return;
    }
    cancel_folder_tally(reload);
    if super::compress_job::is_dest(reload, &rel) {
        super::compress_job::show_card(reload);
        return;
    }
    if reload.editor.shows(&rel) && !reload.editor.compare_showing() {
        refresh_open_file_from_disk(reload);
        return;
    }
    if dirty_blocked {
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
    if !reload.editor.compare_showing() {
        if let Some(rel) = reload.editor.current_rel() {
            reload.editor.close_missing_open_file(&rel);
        }
    }
    present_repository_data(reload);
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
    if matches!(edit, workdir::TreeEdit::Delete | workdir::TreeEdit::Rename)
        && current_tree_rel(reload).is_some_and(|rel| super::compress_job::is_dest(reload, &rel))
    {
        return;
    }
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

/// Restores the newest trashed Files delete.
/// The window calls this only while the Files list has the keyboard.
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

/// Write the typed buffer or replace it from disk. Cancel leaves the text.
fn offer_changed_on_disk(reload: &HistoryReload) {
    offer_changed_on_disk_for(reload, None);
}

/// `compare_right` is `Some` when the choice is one pane of two open files.
fn offer_changed_on_disk_for(reload: &HistoryReload, compare_right: Option<bool>) {
    let parent = &reload.changes.files;
    if parent
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok())
        .is_none()
    {
        return;
    }
    if let Some(right) = compare_right {
        reload.editor.arm_disk_choice_compare(right);
    } else {
        reload.editor.clear_disk_choice_compare();
    }
    let dialog = adw::AlertDialog::builder()
        .heading("This file changed on disk")
        .body("Write your copy over the file, or reload the copy on disk. Cancel keeps what you typed.")
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("reload", "Reload");
    dialog.add_response("write", "Write");
    dialog.set_response_appearance("write", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                let compare = reload.editor.take_disk_choice_compare();
                if response == "write" {
                    if let Some(right) = compare {
                        reload.editor.allow_compare_stale(right);
                    } else {
                        reload.editor.allow_stale_overwrite();
                    }
                    let _saved = save_editor_file(&reload);
                } else if response == "reload" {
                    if let Some(right) = compare {
                        replace_compare_side_from_disk(&reload, right);
                    } else {
                        replace_open_buffer_from_disk(&reload);
                    }
                }
            }
        ),
    );
    dialog.present(Some(&reload.changes.files));
}

fn replace_compare_side_from_disk(reload: &HistoryReload, right: bool) {
    let repo = reload.opened_repo.borrow().clone();
    let Some(repo) = repo else {
        return;
    };
    let Some(rel) = reload.editor.compare_bar_rel(right) else {
        return;
    };
    let Ok(file) = workdir::load_file(&repo, &rel) else {
        return;
    };
    let Some(text) = file.text else {
        return;
    };
    let mtime = editor_disk_mtime(&repo, &rel);
    reload.editor.adopt_compare_disk(right, &text, mtime);
}

fn replace_open_buffer_from_disk(reload: &HistoryReload) {
    let repo = reload.opened_repo.borrow().clone();
    let Some(repo) = repo else {
        return;
    };
    let Some(rel) = reload.editor.current_rel() else {
        return;
    };
    let Ok(file) = workdir::load_file(&repo, &rel) else {
        return;
    };
    let Some(text) = file.text else {
        return;
    };
    reload.editor.adopt_external_text(&text);
    if let Some(mtime) = editor_disk_mtime(&repo, &rel) {
        reload.editor.set_file_mtime(mtime, true);
    }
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
    use gtk::gio::prelude::{ActionExt, IconExt};
    use gtk::prelude::{
        AdjustmentExt, ButtonExt, Cast, EditableExt, EntryExt, GtkWindowExt, TextBufferExt,
        TextChildAnchorExt, TextViewExt, WidgetExt,
    };
    use sourceview5::prelude::{BufferExt, ViewExt};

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

    #[gtk::test]
    fn open_paints_a_local_file_green() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().unwrap();
        let repo = init_repo(&tmp.path().join("work"));
        commit_keep(&repo);
        let work = repo.workdir().unwrap().to_path_buf();
        drop(repo);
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
        load_history(&work, &reload);
        stop_status_poll(&reload);
        let row = (0..listbox_file_count(&reload.changes.files))
            .filter_map(|i| reload.changes.files.row_at_index(i as i32))
            .find(|row| change_row_path(row).as_deref() == Some("local.txt"))
            .expect("local.txt row");
        let name = tree_name_label(&row).expect("name");
        assert!(
            name.has_css_class("files-local-only"),
            "a file absent from the source snapshot stays green"
        );
        assert!(
            !name.has_css_class("files-uncommitted"),
            "a local-only file is not an uncommitted change"
        );
        let dot = tree_css_child(&row, "files-row-change-dot").expect("dot");
        assert_eq!(dot.opacity(), 0.0);
    }

    #[gtk::test]
    fn files_paint_keeps_the_source_snapshot_for_the_same_base() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().unwrap();
        let repo = init_repo(&tmp.path().join("work"));
        commit_keep(&repo);
        let work = repo.workdir().unwrap().to_path_buf();
        drop(repo);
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
        let base = reload.changes.tree_source_base.borrow().clone();
        assert!(base.is_some(), "the snapshot remembers the link base");
        {
            let mut paths = reload.changes.tree_source_paths.borrow().clone().unwrap();
            paths.insert("sentinel-not-on-disk".to_string());
            reload.changes.tree_source_paths.replace(Some(paths));
        }
        apply_tree_rows(&reload);
        let kept = reload.changes.tree_source_paths.borrow().clone().unwrap();
        assert!(
            kept.contains("sentinel-not-on-disk"),
            "a Files repaint must not walk the source tree again"
        );
        assert_eq!(
            reload.changes.tree_source_base.borrow().as_ref(),
            base.as_ref()
        );
        reload
            .changes
            .tree_source_base
            .replace(Some(git2::Oid::zero()));
        apply_tree_rows(&reload);
        let refreshed = reload.changes.tree_source_paths.borrow().clone().unwrap();
        assert!(
            !refreshed.contains("sentinel-not-on-disk"),
            "a new link base reads the source tree again"
        );
        assert_eq!(
            reload.changes.tree_source_base.borrow().as_ref(),
            base.as_ref()
        );
    }

    #[gtk::test]
    fn local_icon_leads_to_the_file_and_leaves_open_parents() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().unwrap();
        let repo = init_repo(&tmp.path().join("work"));
        commit_keep(&repo);
        let work = repo.workdir().unwrap().to_path_buf();
        drop(repo);
        std::fs::create_dir_all(work.join("nested").join("deep")).unwrap();
        std::fs::write(
            work.join("nested").join("deep").join("local.txt"),
            "local\n",
        )
        .unwrap();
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
        load_history(&work, &reload);
        stop_status_poll(&reload);
        apply_tree_rows(&reload);
        let nested = (0..listbox_file_count(&reload.changes.files))
            .filter_map(|i| reload.changes.files.row_at_index(i as i32))
            .find(|row| change_row_path(row).as_deref() == Some("nested"))
            .expect("nested folder");
        let guide = tree_css_child(&nested, "files-local-only-icon").expect("guide");
        assert!(
            guide.property::<bool>("visible"),
            "a collapsed parent shows the local icon"
        );
        assert_eq!(guide.tooltip_text().as_deref(), Some("Show the local file"));
        follow_local_icon(&reload, Path::new("nested"));
        let file = (0..listbox_file_count(&reload.changes.files))
            .filter_map(|i| reload.changes.files.row_at_index(i as i32))
            .find(|row| change_row_path(row).as_deref() == Some("nested/deep/local.txt"))
            .expect("local file");
        let file_icon = tree_css_child(&file, "files-local-only-icon").expect("file icon");
        assert!(file_icon.property::<bool>("visible"));
        assert_eq!(file_icon.tooltip_text().as_deref(), Some("Local only"));
        let parent = (0..listbox_file_count(&reload.changes.files))
            .filter_map(|i| reload.changes.files.row_at_index(i as i32))
            .find(|row| change_row_path(row).as_deref() == Some("nested"))
            .expect("open parent");
        let parent_icon = tree_css_child(&parent, "files-local-only-icon").expect("parent icon");
        assert!(
            !parent_icon.property::<bool>("visible"),
            "an opened parent drops the icon once the file is shown"
        );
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
        assert!(
            reload.ignore_set.borrow().is_none(),
            "reset clears the ignore set"
        );
        rebuild_ignore_set(&reload);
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
        assert!(
            reload.ignore_set.borrow().is_none(),
            "reset clears the ignore set"
        );
        rebuild_ignore_set(&reload);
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

    fn menu_sections(menu: &gio::Menu) -> Vec<Vec<String>> {
        use gtk::gio::prelude::MenuModelExt;
        use gtk::prelude::Cast;

        let model = menu.upcast_ref::<gio::MenuModel>();
        let mut sections = Vec::new();
        for index in 0..model.n_items() {
            let Some(section) = model.item_link(index, gio::MENU_LINK_SECTION) else {
                continue;
            };
            let mut labels = Vec::new();
            for item in 0..section.n_items() {
                let Some(value) =
                    section.item_attribute_value(item, gio::MENU_ATTRIBUTE_LABEL, None)
                else {
                    continue;
                };
                if let Some(label) = value.get::<String>() {
                    labels.push(label);
                }
            }
            sections.push(labels);
        }
        sections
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
        let labels = |target, children| {
            menu_labels(&tree_menu_model(
                target, false, false, children, false, false, false, None,
            ))
        };
        let folder = labels(workdir::TreeMenuTarget::Folder, true);
        assert!(folder.iter().any(|label| label == "Expand"));
        assert!(folder.iter().any(|label| label == "Collapse"));
        assert!(!folder.iter().any(|label| label.contains("All")));
        let at = |label: &str| {
            folder
                .iter()
                .position(|item| item == label)
                .unwrap_or_else(|| panic!("{label} missing"))
        };
        assert!(at("Collapse") < at("Open in Files"));
        assert_eq!(at("Open in Files") + 1, at("Open in Terminal"));
        assert_eq!(at("Open in Terminal") + 1, at("Properties"));
        let sections = menu_sections(&tree_menu_model(
            workdir::TreeMenuTarget::Folder,
            false,
            false,
            true,
            false,
            false,
            false,
            None,
        ));
        let open_at = sections
            .iter()
            .position(|section| section.iter().any(|label| label == "Open in Files"))
            .expect("Open in Files section");
        assert_eq!(
            sections[open_at],
            ["Open in Files".to_string(), "Open in Terminal".to_string()]
        );
        assert_eq!(
            sections[open_at + 1],
            ["Properties".to_string()],
            "Properties stays in the next section"
        );
        let live = menu_sections(&tree_menu_model(
            workdir::TreeMenuTarget::Folder,
            false,
            false,
            true,
            false,
            false,
            true,
            None,
        ));
        assert_eq!(
            live[open_at],
            [
                "Open in Files".to_string(),
                "Open in Terminal".to_string(),
                "└─ /activate".to_string()
            ]
        );
        let empty_sections = menu_sections(&tree_menu_model(
            workdir::TreeMenuTarget::Empty,
            false,
            false,
            false,
            false,
            false,
            false,
            None,
        ));
        assert_eq!(
            empty_sections.last().map(Vec::as_slice),
            Some(["Open in Files".to_string(), "Open in Terminal".to_string()].as_slice())
        );
        let empty = labels(workdir::TreeMenuTarget::Empty, false);
        assert_eq!(empty.last().map(String::as_str), Some("Open in Terminal"));
        assert_eq!(
            empty.get(empty.len().wrapping_sub(2)).map(String::as_str),
            Some("Open in Files")
        );
        let file = labels(workdir::TreeMenuTarget::File, false);
        let many = labels(workdir::TreeMenuTarget::Many, true);
        assert!(!file.iter().any(|label| label == "Open in Files"));
        assert!(!many.iter().any(|label| label == "Open in Files"));
        assert!(file.iter().any(|label| label == "Open"));
        assert_eq!(file.get(2).map(String::as_str), Some("Compress"));
        assert_eq!(folder.get(2).map(String::as_str), Some("Compress"));
        assert!(!empty.iter().any(|label| label == "Compress"));
        assert!(!many.iter().any(|label| label == "Compress"));
        assert!(!many.iter().any(|label| label == "Open"));
        assert!(!folder.iter().any(|label| label == "Open"));
        let file_sections = menu_sections(&tree_menu_model(
            workdir::TreeMenuTarget::File,
            false,
            false,
            false,
            false,
            false,
            false,
            None,
        ));
        let zip_sections = menu_sections(&tree_menu_model(
            workdir::TreeMenuTarget::File,
            false,
            false,
            false,
            false,
            true,
            false,
            None,
        ));
        assert_eq!(
            zip_sections.first().map(Vec::as_slice),
            Some(
                [
                    "New file".to_string(),
                    "New folder".to_string(),
                    "Extract".to_string()
                ]
                .as_slice()
            )
        );
        let tracked_menu = tree_menu_model(
            workdir::TreeMenuTarget::Folder,
            false,
            true,
            false,
            false,
            false,
            false,
            Some(false),
        );
        let tracked = menu_labels(&tracked_menu);
        assert_eq!(
            tracked.first().map(String::as_str),
            Some(crate::worktree::mgr_track::tracking_menu_markup(false).as_str())
        );
        {
            use gtk::gio::prelude::MenuModelExt;
            use gtk::prelude::Cast;
            let section = tracked_menu
                .upcast_ref::<gio::MenuModel>()
                .item_link(0, gio::MENU_LINK_SECTION)
                .expect("tracking section");
            assert_eq!(
                section
                    .item_attribute_value(0, "use-markup", None)
                    .and_then(|value| value.str().map(str::to_string)),
                Some("yes".to_string())
            );
        }
        assert!(!tracked.iter().any(|label| label == "New file"));
        assert!(!tracked.iter().any(|label| label == "New folder"));
        assert!(!tracked.iter().any(|label| label == "Paste"));
        assert!(!folder.iter().any(|label| label == "Tracking: on | off"));
        let open_file_at = file_sections
            .iter()
            .position(|section| section.iter().any(|label| label == "Open"))
            .expect("Open section");
        assert_eq!(
            file_sections[open_file_at],
            ["Open".to_string(), "Versions".to_string()]
        );
        assert_eq!(file_sections[open_file_at + 1], ["Properties".to_string()]);
        assert_eq!(
            file_sections.first().map(Vec::as_slice),
            Some(
                [
                    "New file".to_string(),
                    "New folder".to_string(),
                    "Compress".to_string()
                ]
                .as_slice()
            )
        );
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
        assert!(
            tally_figures_holding(&reload),
            "selecting one folder reserves the two bands before the numbers"
        );
        assert_eq!(reload.editor.empty_page_title(), "alpha");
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
        assert!(tally_figures_holding(&reload));
        apply_folder_tally(&reload, gen_alpha, &opened, Path::new("alpha"), alpha);
        assert!(
            tally_figures_holding(&reload),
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
            reload.editor.empty_page_figure_labels(),
            tally_figure_labels(&beta, true),
            "the preview shows beta's size, then its text"
        );
        assert!(
            !reload.editor.empty_page_child_unset(),
            "the two bands are the status-page child"
        );

        press_tree_row(&tree_row_for(&reload, "alpha"), 1);
        let gen_alpha_again = reload.changes.folder_tally_gen.get();
        assert_ne!(
            gen_alpha, gen_alpha_again,
            "selecting alpha again starts a new count"
        );
        assert!(
            tally_figures_holding(&reload),
            "selecting alpha again reserves the bands before the new numbers"
        );
        apply_folder_tally(&reload, gen_alpha, &opened, Path::new("alpha"), alpha);
        assert!(
            tally_figures_holding(&reload),
            "a late count from the first selection does not replace the new one"
        );
        apply_folder_tally(&reload, gen_alpha_again, &opened, Path::new("alpha"), alpha);
        assert!(
            !reload.editor.empty_page_is_spinner(),
            "the spinner stays off when the count arrives before the delay"
        );
        let figures = reload.editor.empty_page_figure_labels();
        assert_eq!(
            figures,
            tally_figure_labels(&alpha, true),
            "the preview shows alpha's size, then its text"
        );
        assert!(
            figures
                .iter()
                .any(|text| text == &workdir::format_byte_size(alpha.bytes)),
            "the size uses format_byte_size"
        );
        assert!(!reload.editor.empty_page_child_unset());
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

    fn collect_label_text(widget: &gtk::Widget, out: &mut Vec<String>) {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            out.push(label.label().to_string());
        }
        let mut next = widget.first_child();
        while let Some(child) = next {
            collect_label_text(&child, out);
            next = child.next_sibling();
        }
    }

    #[gtk::test]
    fn files_tab_three_files_show_total_size() {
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
        std::fs::write(work.join("c.txt"), "ccc").expect("c");
        std::fs::create_dir(work.join("box")).expect("box");
        std::fs::write(work.join("box").join("big.bin"), vec![b'x'; 5_000]).expect("nested");
        let expected = 4 + 2 + 3;
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        let opened = reload.opened_repo.borrow().clone().expect("repo");

        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        select_tree_path(&reload, Path::new("a.txt"), false);
        on_tree_row_click(&reload, Path::new("b.txt"), false, ctrl);
        assert!(reload.editor.compare_showing(), "two files still compare");
        on_tree_row_click(&reload, Path::new("c.txt"), false, ctrl);
        assert!(
            !reload.editor.compare_showing(),
            "three files do not open the two-file compare"
        );
        assert_eq!(reload.editor.empty_page_title(), tree_picks_empty_title(3));
        let showed_loading = tally_figures_holding(&reload);
        let gen = reload.changes.folder_tally_gen.get();
        let paths = vec![
            PathBuf::from("a.txt"),
            PathBuf::from("b.txt"),
            PathBuf::from("c.txt"),
        ];
        let shown = workdir::FolderTally {
            files: 3,
            folders: 0,
            bytes: expected,
            lines: 5,
            characters: 35,
            longest_line: 12,
        };
        apply_file_size_tally(&reload, gen, &opened, &paths, shown);
        assert_eq!(
            reload.editor.empty_page_icon_name().as_deref(),
            Some("document-open-symbolic"),
            "three files keep the document icon"
        );
        let figures = reload.editor.empty_page_figure_labels();
        assert_eq!(
            figures,
            vec![
                "Folders".to_string(),
                "0".to_string(),
                "Size".to_string(),
                workdir::format_byte_size(shown.bytes),
                "Lines".to_string(),
                "5".to_string(),
                "Characters".to_string(),
                "35".to_string(),
                "Longest line".to_string(),
                "12".to_string(),
            ],
            "three files show size, then text, and do not repeat the file count"
        );
        assert!(
            !figures.iter().any(|text| text == "Files"),
            "the heading already says how many files are selected"
        );
        show_tree_properties(&reload);
        let mut labels = Vec::new();
        for widget in gtk::Window::list_toplevels() {
            collect_label_text(widget.upcast_ref(), &mut labels);
        }
        assert!(
            labels.iter().any(|text| text == "35"),
            "Properties shows the character total from the same tally, labels={labels:?}"
        );
        assert!(
            !reload.editor.empty_page_child_unset(),
            "the two bands are the status-page child"
        );
        assert!(
            showed_loading,
            "the two bands are reserved until the counts replace the blanks"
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
                ..workdir::FolderTally::default()
            },
        );
        assert_eq!(
            reload.editor.empty_page_figure_labels(),
            tally_figure_labels(&shown, false),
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
            ..workdir::FolderTally::default()
        };
        let mixed_gen = reload.changes.folder_tally_gen.get();
        let mixed_picks = reload.changes.tree_picks.borrow().clone();
        apply_file_size_tally(&reload, mixed_gen, &opened, &mixed_picks, mixed);
        assert_eq!(
            (
                reload.editor.empty_page_figure_labels(),
                reload.editor.empty_page_icon_name(),
            ),
            (
                tally_figure_labels(&mixed, true),
                Some("folder-symbolic".to_string()),
            ),
            "a folder plus files shows both bands, including the file count"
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
            ..workdir::FolderTally::default()
        };
        let gen = reload.changes.folder_tally_gen.get();
        let picks = reload.changes.tree_picks.borrow().clone();
        apply_file_size_tally(&reload, gen, &opened, &picks, mixed);
        assert_eq!(
            (
                reload.editor.empty_page_figure_labels(),
                reload.editor.empty_page_icon_name(),
            ),
            (
                tally_figure_labels(&mixed, true),
                Some("folder-symbolic".to_string()),
            ),
            "a folder plus a file shows both bands, including the file count"
        );
    }

    #[gtk::test]
    fn files_tab_empty_selection_shows_repository_data() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::write(work.join("a.txt"), "hello\n").expect("a");
        std::fs::write(work.join("b.txt"), "there\n").expect("b");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        reload.changes.repo_tally_cache.borrow_mut().take();
        let child = reload.changes.repo_tally_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        reload
            .changes
            .repo_tally_gen
            .set(reload.changes.repo_tally_gen.get().wrapping_add(1));
        deselect_tree_editor(&reload);
        assert_eq!(
            reload.editor.empty_page_title(),
            "Repository data",
            "nothing selected is the repository report"
        );
        assert_eq!(
            reload.editor.empty_page_icon_name().as_deref(),
            Some("folder-symbolic")
        );
        assert!(
            tally_figures_holding(&reload),
            "the two bands are reserved before the repository count"
        );
        let showed_loading = tally_figures_holding(&reload);
        let gen = reload.changes.repo_tally_gen.get();
        let opened = reload.opened_repo.borrow().clone().expect("repo");
        let tally = workdir::RepoTally {
            repository: 40,
            tracked: 6,
            total: 20,
            lines: 2,
            characters: 12,
            longest_line: 0,
            rows: Vec::new(),
        };
        apply_repo_tally(&reload, gen, &opened, tally.clone());
        let child = reload.changes.repo_tally_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        reload.changes.repo_tally_gen.set(gen.wrapping_add(1));
        assert_eq!(
            reload.editor.empty_page_figure_labels(),
            repo_figure_labels(&tally),
            "the repository page shows size, then text, and keeps a zero"
        );
        assert!(showed_loading);
    }

    #[gtk::test]
    fn repository_find_opens_the_listed_file() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::write(work.join("a.txt"), "hello\n").expect("a");
        std::fs::write(work.join("b.txt"), "there\n").expect("b");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        reload.changes.repo_tally_cache.borrow_mut().take();
        let child = reload.changes.repo_tally_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        reload
            .changes
            .repo_tally_gen
            .set(reload.changes.repo_tally_gen.get().wrapping_add(1));
        deselect_tree_editor(&reload);
        let gen = reload.changes.repo_tally_gen.get();
        let opened = reload.opened_repo.borrow().clone().expect("repo");
        let tally = workdir::RepoTally {
            repository: 40,
            tracked: 6,
            total: 20,
            lines: 2,
            characters: 12,
            longest_line: 121,
            rows: vec![
                workdir::RepoFileRow {
                    path: "a.txt".to_string(),
                    bytes: 122,
                    lines: 1,
                    characters: 6,
                    longest_line: 121,
                    tracked: true,
                    text: true,
                    modified: 0,
                },
                workdir::RepoFileRow {
                    path: "b.txt".to_string(),
                    bytes: 6,
                    lines: 1,
                    characters: 6,
                    longest_line: 5,
                    tracked: false,
                    text: true,
                    modified: 0,
                },
            ],
        };
        apply_repo_tally(&reload, gen, &opened, tally.clone());
        let child = reload.changes.repo_tally_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        reload.changes.repo_tally_gen.set(gen.wrapping_add(1));
        assert!(
            repo_find_row_names(&reload).is_empty(),
            "the report keeps the figures and does not list files until search opens"
        );
        let copy_on_figures = reload.editor.repo_copy_button_opt();
        assert!(
            copy_on_figures
                .as_ref()
                .is_none_or(|button| !button.get_visible()),
            "copy stays off the figures page"
        );
        let open_search = repo_search_open_button(&reload);
        assert_eq!(button_caption(&open_search), "Repository search");
        assert_eq!(open_search.halign(), gtk::Align::Center);
        assert_eq!(
            open_search.valign(),
            gtk::Align::End,
            "search sits at the bottom of the view"
        );
        assert!(
            find_class_button(
                &reload.editor.empty_page_child().expect("figures"),
                "repo-search-open"
            )
            .is_none(),
            "the search pill is not attached under the figures"
        );
        let _report_css = crate::test_support::ScopedCssProvider::new(crate::theme::THEME_CSS);
        let report_window = app_window(&reload);
        report_window.set_default_size(900, 700);
        crate::test_support::layout_now(report_window.upcast_ref());
        let mut report = reload.editor.empty_page_child().expect("repository report");
        while !report.has_css_class("repo-data-hero") {
            report = report.parent().expect("repository report");
        }
        let report_parent = report.parent().expect("repository report page");
        let report_gap = report_parent.height().saturating_sub(report.height());
        assert_eq!(
            report.margin_bottom(),
            0,
            "the repository report has no bottom margin"
        );
        assert_eq!(
            report_gap,
            0,
            "the repository report has no bottom margin (gap {report_gap}, page {}, report {})",
            report_parent.height(),
            report.height()
        );
        let hero_margin = {
            let css = crate::theme::THEME_CSS;
            let marker = "statuspage.repo-data-hero {";
            css.find(marker).is_some_and(|start| {
                let rest = &css[start + marker.len()..];
                rest.find('}')
                    .is_some_and(|end| rest[..end].contains("margin"))
            })
        };
        assert!(!hero_margin, "the repository report has no bottom margin");
        assert!(
            crate::theme::THEME_CSS.contains("statuspage.repo-data-hero .icon")
                && crate::theme::THEME_CSS.contains("opacity: 0.72"),
            "the repository report icon keeps its opacity"
        );
        assert_eq!(
            reload.editor.preview_page_name().as_deref(),
            Some("none"),
            "search stays off the preview until it opens"
        );
        open_search.emit_clicked();
        assert_eq!(
            reload.editor.preview_page_name().as_deref(),
            Some("search"),
            "search takes the preview"
        );
        settle_repo_search_idle();
        let header = reload.editor.header_row.clone().upcast::<gtk::Widget>();
        assert!(
            reload.editor.header_row.get_visible()
                && label_texts(&header)
                    .iter()
                    .any(|text| text == "Repository search"),
            "the file bar titles the search"
        );
        assert!(
            !label_texts(reload.editor.repo_search_host().upcast_ref())
                .iter()
                .any(|text| text == "Repository data"),
            "search has no Repository data control"
        );
        let copy = reload.editor.repo_copy_button();
        assert!(copy.is_ancestor(&header), "copy sits on the file bar");
        assert_eq!(copy.halign(), gtk::Align::End);
        assert!(copy.get_visible(), "copy sits on the search page");
        assert!(copy.is_sensitive(), "copy is ready once the count is in");
        assert_eq!(
            repo_find_row_names(&reload),
            vec!["a.txt".to_string(), "b.txt".to_string()],
            "a fresh search lists the short files the old floors removed"
        );
        let header = repo_named_widget::<gtk::Widget>(&reload, "repo-search-header");
        assert!(
            header.is_some(),
            "the column names stay above the scrolling rows"
        );
        let header = header.expect("header");
        let widgets = reload
            .changes
            .repo_search_widgets
            .borrow()
            .clone()
            .expect("search");
        let header_scroll = ancestor_scrolled(&header).expect("header scroll");
        let list_scroll = ancestor_scrolled(widgets.list.upcast_ref()).expect("list scroll");
        assert_ne!(
            header_scroll, list_scroll,
            "vertical scrolling keeps the header in place"
        );
        assert_eq!(header_scroll.hadjustment(), list_scroll.hadjustment());
        assert_eq!(
            list_scroll.hscrollbar_policy(),
            gtk::PolicyType::Automatic,
            "a narrow table scrolls sideways"
        );
        assert_eq!(
            header_scroll.hscrollbar_policy(),
            gtk::PolicyType::Automatic
        );
        assert_eq!(header_scroll.vscrollbar_policy(), gtk::PolicyType::Never);
        assert!(!list_scroll.propagates_natural_width());
        assert!(!header_scroll.propagates_natural_width());
        assert_eq!(
            super::repo_named_widget::<gtk::SpinButton>(&reload, "repo-search-line")
                .expect("line spin")
                .width_chars(),
            6
        );
        assert_eq!(
            label_texts(&header),
            vec![
                "Filename".to_string(),
                "Line length".to_string(),
                "Size".to_string(),
                "Modified".to_string(),
            ]
        );
        let row = repo_find_list_row(&reload, "a.txt");
        let texts = label_texts(row.upcast_ref());
        assert_eq!(
            texts,
            vec![
                "a.txt".to_string(),
                "a.txt".to_string(),
                "121".to_string(),
                "122 bytes".to_string(),
                "1970-01-01".to_string(),
            ],
            "the row shows one line figure and one size figure"
        );
        let parameters = repo_named_widget::<gtk::Widget>(&reload, "repo-search-parameters")
            .expect("parameters");
        let controls = label_texts(&parameters);
        fn row_captions(widget: &gtk::Widget) -> Vec<String> {
            let mut params = widget
                .downcast_ref::<gtk::ScrolledWindow>()
                .and_then(|scroll| scroll.child())
                .expect("parameter rows");
            loop {
                let first = params.first_child();
                let only = first
                    .as_ref()
                    .is_some_and(|child| child.next_sibling().is_none());
                if only {
                    if let Some(inner) =
                        first.filter(|child| child.downcast_ref::<gtk::Box>().is_some())
                    {
                        params = inner;
                        continue;
                    }
                }
                break;
            }
            fn first_label(widget: &gtk::Widget) -> Option<String> {
                if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                    return Some(label.text().to_string());
                }
                let mut next = widget.first_child();
                while let Some(child) = next {
                    if let Some(text) = first_label(&child) {
                        return Some(text);
                    }
                    next = child.next_sibling();
                }
                None
            }
            let mut order = Vec::new();
            let mut next = params.first_child();
            while let Some(child) = next {
                if let Some(text) = first_label(&child) {
                    order.push(text);
                }
                next = child.next_sibling();
            }
            order
        }
        let order = row_captions(&parameters);
        assert_eq!(
            order.first().map(String::as_str),
            Some("Sort"),
            "Sort stays first"
        );
        assert_eq!(
            &order[..3],
            [
                "Sort".to_string(),
                "Deep search".to_string(),
                "From".to_string(),
            ]
        );
        assert_eq!(
            order.last().map(String::as_str),
            Some("Reset"),
            "Reset stays last"
        );
        assert_eq!(
            order.len(),
            6,
            "the line row and the size row stay in the cover"
        );
        assert!(
            controls.iter().any(|text| text == "Deep search"),
            "the content field reads Deep search"
        );
        assert!(
            !controls.iter().any(|text| text == "Text search"),
            "the running form does not say Text search"
        );
        let content = repo_named_widget::<gtk::Entry>(&reload, "repo-search-deep").expect("text");
        assert_eq!(
            content.placeholder_text().as_deref(),
            Some("Characters or strings")
        );
        assert!(
            content.tooltip_text().is_none(),
            "Deep search has no tooltip"
        );
        fn spins_under(widget: &gtk::Widget, found: &mut Vec<gtk::SpinButton>) {
            if let Some(spin) = widget.downcast_ref::<gtk::SpinButton>() {
                found.push(spin.clone());
            }
            let mut next = widget.first_child();
            while let Some(child) = next {
                spins_under(&child, found);
                next = child.next_sibling();
            }
        }
        let mut spins = Vec::new();
        spins_under(&parameters, &mut spins);
        assert_eq!(
            spins.len(),
            2,
            "the line row and the size row each have one spin"
        );
        for spin in &spins {
            assert_eq!(spin.width_chars(), 6);
            assert!(!spin.hexpands(), "a spin does not stretch to the row end");
            assert_eq!(spin.halign(), gtk::Align::End);
            assert_eq!(spin.value(), 0.0, "a fresh search shows 0");
        }
        let line_row = spins[0]
            .parent()
            .and_then(|row| row.downcast::<gtk::Box>().ok())
            .expect("line row");
        let size_row = spins[1]
            .parent()
            .and_then(|row| row.downcast::<gtk::Box>().ok())
            .expect("size row");
        assert_ne!(line_row, size_row);
        assert_eq!(line_row.orientation(), gtk::Orientation::Horizontal);
        assert!(!line_row.is_homogeneous());
        assert_eq!(line_row.spacing(), 6);
        assert_eq!(size_row.orientation(), gtk::Orientation::Horizontal);
        assert!(!size_row.is_homogeneous());
        assert_eq!(size_row.spacing(), 6);
        assert!(
            line_row.next_sibling().as_ref() == Some(size_row.upcast_ref()),
            "the size row follows the line row"
        );
        let from = repo_named_widget::<gtk::Entry>(&reload, "repo-search-from").expect("from");
        let to = repo_named_widget::<gtk::Entry>(&reload, "repo-search-to").expect("to");
        let from_row = from
            .parent()
            .and_then(|column| column.parent())
            .and_then(|row| row.downcast::<gtk::Box>().ok())
            .expect("from row");
        let to_row = to
            .parent()
            .and_then(|column| column.parent())
            .and_then(|row| row.downcast::<gtk::Box>().ok())
            .expect("to row");
        assert_eq!(from_row, to_row);
        assert_ne!(from_row, line_row);
        assert_eq!(from_row.orientation(), gtk::Orientation::Horizontal);
        assert!(from_row.is_homogeneous());
        assert_eq!(from_row.spacing(), 6);
        assert!(from.hexpands() && to.hexpands() && content.hexpands());
        assert_eq!(from.placeholder_text().as_deref(), Some("YYYY-MM-DD"));
        assert_eq!(to.placeholder_text().as_deref(), Some("YYYY-MM-DD"));
        assert_eq!(
            from.tooltip_text().as_deref(),
            Some("A year, a month, or a day. Use - or /.")
        );
        assert_eq!(
            to.tooltip_text().as_deref(),
            Some("A year, a month, or a day. Use - or /.")
        );
        assert_eq!(
            repo_find_sort_from_index(u32::MAX),
            workdir::RepoFindSort::Modified,
            "an unknown sort index resolves to Modified"
        );
        let sort = repo_named_widget::<gtk::DropDown>(&reload, "repo-search-sort").expect("sort");
        let line_kind =
            repo_named_widget::<gtk::DropDown>(&reload, "repo-search-line-kind").expect("line");
        let size_kind =
            repo_named_widget::<gtk::DropDown>(&reload, "repo-search-size-kind").expect("size");
        assert!(line_kind.hexpands() && size_kind.hexpands());
        let reset = repo_named_widget::<gtk::Button>(&reload, "repo-search-reset").expect("reset");
        assert_eq!(sort.selected(), 5, "a fresh search selects Modified");
        let auto = repo_named_widget::<gtk::ToggleButton>(&reload, "repo-search-auto-sort");
        assert!(
            auto.as_ref().is_some_and(|toggle| {
                toggle.is_active()
                    && !toggle.hexpands()
                    && toggle.has_css_class("flat")
                    && toggle.icon_name().as_deref() == Some("object-select-symbolic")
                    && toggle.tooltip_text().as_deref() == Some("Sort automatically")
                    && sort.hexpands()
            }),
            "a fresh search presses Sort automatically"
        );
        let auto = auto.expect("sort automatically");
        let parent = app_window(&reload);
        let dialog = crate::preferences::assemble(
            &parent,
            reload.settings.as_ref(),
            std::rc::Rc::new(|| {}),
        );
        let search_switch = {
            let found = std::rc::Rc::new(std::cell::RefCell::new(None));
            fn walk(
                widget: &gtk::Widget,
                found: &std::rc::Rc<std::cell::RefCell<Option<adw::SwitchRow>>>,
            ) {
                if let Some(row) = widget.downcast_ref::<adw::SwitchRow>() {
                    if row.title().as_str() == "Sort automatically" {
                        *found.borrow_mut() = Some(row.clone());
                    }
                }
                let mut next = widget.first_child();
                while let Some(child) = next {
                    walk(&child, found);
                    next = child.next_sibling();
                }
            }
            let page = dialog
                .visible_page()
                .map(|page| page.upcast::<gtk::Widget>())
                .unwrap_or_else(|| dialog.clone().upcast());
            walk(&page, &found);
            let switch = found.borrow().clone();
            switch
        };
        let search_switch = search_switch.expect("preferences switch");
        search_switch.set_active(false);
        assert!(
            !auto.is_active(),
            "the preferences switch releases the search toggle"
        );
        search_switch.set_active(true);
        assert!(
            auto.is_active(),
            "the preferences switch presses the search toggle"
        );
        line_kind.set_selected(1);
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Lines),
            "choosing Lines sets Sort"
        );
        auto.set_active(false);
        size_kind.set_selected(1);
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Lines),
            "turning Sort automatically off leaves Sort"
        );
        auto.set_active(true);
        line_kind.set_selected(0);
        size_kind.set_selected(0);
        sort.set_selected(5);
        let titles = {
            let mut titles = Vec::new();
            let mut child = header.first_child();
            while let Some(node) = child {
                titles.push(node.clone());
                child = node.next_sibling();
            }
            titles
        };
        assert!(
            titles.len() == 4
                && titles.iter().all(|title| {
                    title.is::<gtk::Button>()
                        && !title.has_css_class("caption")
                        && !title.has_css_class("dim-label")
                }),
            "the four titles are plain buttons"
        );
        fn title_xalign(title: &gtk::Widget) -> f32 {
            fn walk(widget: &gtk::Widget) -> Option<f32> {
                if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                    return Some(label.xalign());
                }
                let mut next = widget.first_child();
                while let Some(child) = next {
                    if let Some(found) = walk(&child) {
                        return Some(found);
                    }
                    next = child.next_sibling();
                }
                None
            }
            walk(title).unwrap_or(1.0)
        }
        fn sort_slot(title: &gtk::Widget) -> Option<gtk::Widget> {
            fn walk(widget: &gtk::Widget) -> Option<gtk::Widget> {
                if widget.widget_name() == "repo-search-sort-arrow" {
                    return Some(widget.clone());
                }
                let mut next = widget.first_child();
                while let Some(child) = next {
                    if let Some(found) = walk(&child) {
                        return Some(found);
                    }
                    next = child.next_sibling();
                }
                None
            }
            walk(title)
        }
        fn arrow_image(slot: &gtk::Widget) -> Option<gtk::Image> {
            let mut next = slot.first_child();
            while let Some(child) = next {
                if let Some(image) = child.downcast_ref::<gtk::Image>() {
                    return Some(image.clone());
                }
                next = child.next_sibling();
            }
            None
        }
        assert!(
            titles
                .iter()
                .all(|title| { title.halign() == gtk::Align::Start && title_xalign(title) == 0.0 }),
            "the four titles are start-aligned"
        );
        let value_row = repo_find_list_row(&reload, "a.txt");
        fn metric_values(widget: &gtk::Widget, found: &mut Vec<gtk::Label>) {
            if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                if label.has_css_class("repo-search-metric") {
                    found.push(label.clone());
                }
            }
            let mut next = widget.first_child();
            while let Some(child) = next {
                metric_values(&child, found);
                next = child.next_sibling();
            }
        }
        let mut values = Vec::new();
        metric_values(value_row.upcast_ref(), &mut values);
        assert!(
            values.len() == 3
                && values
                    .iter()
                    .all(|label| { label.halign() == gtk::Align::End && label.xalign() == 1.0 }),
            "the figure values stay end-aligned"
        );
        assert!(
            titles
                .iter()
                .all(|title| { sort_slot(title).is_some_and(|slot| slot.width_request() == 16) }),
            "every column title keeps a 16px arrow slot"
        );
        let date_arrow = titles
            .get(3)
            .and_then(sort_slot)
            .and_then(|slot| arrow_image(&slot));
        assert!(
            date_arrow.as_ref().is_some_and(|image| {
                image.get_visible() && image.icon_name().as_deref() == Some("pan-down-symbolic")
            }),
            "Modified shows the down arrow"
        );
        assert!(
            titles.iter().take(3).all(|title| {
                sort_slot(title)
                    .and_then(|slot| arrow_image(&slot))
                    .is_some_and(|image| !image.get_visible())
            }),
            "the other three arrows stay hidden"
        );
        sort.set_selected(repo_find_sort_index(workdir::RepoFindSort::Name));
        let name_arrow = titles
            .first()
            .and_then(sort_slot)
            .and_then(|slot| arrow_image(&slot));
        assert!(
            name_arrow.is_some_and(|image| {
                image.get_visible() && image.icon_name().as_deref() == Some("pan-up-symbolic")
            }),
            "Name shows the up arrow on Filename"
        );
        sort.set_selected(repo_find_sort_index(workdir::RepoFindSort::Modified));
        assert_eq!(
            line_kind.selected(),
            0,
            "a fresh search selects Line length"
        );
        assert_eq!(size_kind.selected(), 0, "a fresh search selects File size");
        assert!(!reset.get_visible(), "a fresh form hides Reset");
        reload.changes.tree_filter.set_text("keep-name");
        settle_repo_search_idle();
        sort.set_selected(4);
        assert!(reset.get_visible(), "choosing Name shows Reset");
        reset.emit_clicked();
        assert_eq!(
            sort.selected(),
            5,
            "Reset returns the dropdown to Modified Date"
        );
        let sort_items = sort
            .model()
            .and_then(|model| model.downcast::<gtk::StringList>().ok())
            .expect("sort items");
        assert_eq!(
            sort_items.string(5).as_deref(),
            Some("Modified Date"),
            "the Sort item reads Modified Date"
        );
        assert_eq!(line_kind.selected(), 0);
        assert_eq!(size_kind.selected(), 0);
        assert_eq!(spins[0].value(), 0.0);
        assert_eq!(spins[1].value(), 0.0);
        assert_eq!(
            reload.changes.tree_filter.text().as_str(),
            "keep-name",
            "Reset leaves Filter files alone"
        );
        reload.changes.tree_filter.set_text("");
        settle_repo_search_idle();
        line_kind.set_selected(1);
        size_kind.set_selected(1);
        assert_eq!(
            label_texts(&header),
            vec![
                "Filename".to_string(),
                "Lines".to_string(),
                "Characters".to_string(),
                "Modified".to_string(),
            ]
        );
        assert_eq!(
            label_texts(repo_find_list_row(&reload, "a.txt").upcast_ref()),
            vec![
                "a.txt".to_string(),
                "a.txt".to_string(),
                "1".to_string(),
                "6".to_string(),
                "1970-01-01".to_string(),
            ],
            "Lines and Characters change the headers and the cells"
        );
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Characters),
            "choosing Characters sets Sort"
        );
        spins[0].set_value(50.0);
        line_kind.set_selected(0);
        assert_eq!(spins[0].value(), 0.0, "Line length keeps its own number");
        assert_eq!(reload.changes.repo_find_lines.get(), 50);
        line_kind.set_selected(1);
        assert_eq!(
            spins[0].value(),
            50.0,
            "Lines shows the number it remembered"
        );
        let line_hint =
            repo_named_widget::<gtk::Label>(&reload, "repo-search-line-hint").expect("line hint");
        assert_eq!(line_hint.text().as_str(), "i");
        assert_eq!(
            line_hint.tooltip_text().as_deref(),
            Some(workdir::REPO_FIND_LINES_HINT)
        );
        line_kind.set_selected(0);
        assert_eq!(
            line_hint.tooltip_text().as_deref(),
            Some(workdir::REPO_FIND_LONGEST_HINT)
        );
        assert!(
            spins[1].tooltip_text().is_none(),
            "the size spin has no tooltip of its own"
        );
        assert!(
            auto.is_active(),
            "Deep search follows Sort while the switch is on"
        );
        content.set_text("alpha");
        assert!(!spins[0].is_sensitive(), "Deep search leaves the line spin");
        assert!(line_kind.is_sensitive() && spins[1].is_sensitive());
        assert_eq!(spins[0].value(), 0.0);
        assert_eq!(reload.changes.repo_find_lines.get(), 50);
        let waited = std::time::Instant::now();
        while reload.changes.repo_find_sort.get() != workdir::RepoFindSort::Matches
            && waited.elapsed() < std::time::Duration::from_secs(2)
        {
            let _ = gtk::glib::MainContext::default().iteration(true);
        }
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Matches),
            "Deep search sets Sort to Matches"
        );
        let characters =
            repo_named_widget::<gtk::Button>(&reload, "repo-search-characters").expect("line");
        assert_eq!(button_caption(&characters), "Matches");
        assert!(
            sort_slot(characters.upcast_ref())
                .and_then(|slot| arrow_image(&slot))
                .is_some_and(|image| {
                    image.get_visible() && image.icon_name().as_deref() == Some("pan-down-symbolic")
                }),
            "Matches shows the down arrow"
        );
        assert_eq!(
            characters.tooltip_text().as_deref(),
            Some(workdir::REPO_FIND_CHARACTERS_HINT)
        );
        let child = reload.changes.repo_deep_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        reload
            .changes
            .repo_deep_gen
            .set(reload.changes.repo_deep_gen.get().wrapping_add(1));
        let mut hits = std::collections::HashMap::new();
        hits.insert("a.txt".to_string(), 2);
        hits.insert("b.txt".to_string(), 3);
        reload.changes.repo_deep_hits.replace(Some(hits));
        refill_repo_find(&reload);
        size_kind.set_selected(0);
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Size),
            "choosing File size during Deep search sets Sort"
        );
        spins[1].set_value(10.0);
        assert_eq!(
            repo_find_row_names(&reload),
            vec!["a.txt".to_string()],
            "a size minimum still applies"
        );
        assert_eq!(
            label_texts(repo_find_list_row(&reload, "a.txt").upcast_ref())
                .get(2)
                .map(String::as_str),
            Some("2"),
            "the line cell is the match count"
        );
        line_kind.set_selected(1);
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Size),
            "choosing Lines during Deep search leaves Sort"
        );
        assert!(!spins[0].is_sensitive());
        content.set_text("");
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Size),
            "clearing the terms leaves Sort"
        );
        assert_eq!(button_caption(&characters), "Lines");
        assert!(characters.tooltip_text().is_none());
        assert!(spins[0].is_sensitive());
        let kept_sort = sort.selected();
        spins[0].set_value(spins[0].value() + 1.0);
        assert_eq!(sort.selected(), kept_sort, "stepping a spin leaves Sort");
        spins[0].set_value(0.0);
        sort.set_selected(repo_find_sort_index(workdir::RepoFindSort::Name));
        from.set_text("not-a-day");
        assert!(
            from.has_css_class("error"),
            "a value that is not a day marks From"
        );
        assert!(repo_find_query(&reload).modified_from.is_none());
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Name),
            "an invalid day leaves Sort"
        );
        from.set_text("");
        assert!(!from.has_css_class("error"));
        from.set_text("1970-01-02");
        assert!(!from.has_css_class("error"));
        assert_eq!(repo_find_query(&reload).modified_from, Some(86_400));
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Modified),
            "entering 1970-01-02 sets Sort to Modified"
        );
        sort.set_selected(repo_find_sort_index(workdir::RepoFindSort::Name));
        from.set_text("1970-13");
        assert!(
            from.has_css_class("error"),
            "the entry 1970-13 has the error class"
        );
        assert!(repo_find_query(&reload).modified_from.is_none());
        from.set_text("1970-");
        assert!(!from.has_css_class("error"), "1970- shows no error");
        assert!(repo_find_query(&reload).modified_from.is_none());
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Name),
            "an unfinished value does not set Sort"
        );
        from.set_text("1970");
        assert!(!from.has_css_class("error"), "1970 shows no error");
        assert_eq!(repo_find_query(&reload).modified_from, Some(0));
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Modified),
            "a year sets Sort to Modified"
        );
        spins[1].set_value(spins[1].value() + 1.0);
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Modified),
            "stepping a spin leaves Sort"
        );
        from.set_text("");
        let typed = reload.changes.repo_find_type_gen.get().wrapping_add(1);
        reload.changes.repo_find_type_gen.set(typed);
        reset.emit_clicked();
        assert_eq!(sort.selected(), 5);
        assert_eq!(line_kind.selected(), 0);
        assert_eq!(size_kind.selected(), 0);
        assert_eq!(spins[0].value(), 0.0);
        assert_eq!(spins[1].value(), 0.0);
        assert!(!reset.get_visible());
        assert_eq!(
            repo_find_row_names(&reload),
            vec!["a.txt".to_string(), "b.txt".to_string()]
        );
        assert_eq!(
            repo_search_count_text(&reload),
            "2 of 2 files",
            "the count shows the matches and the listed files, including zero later"
        );
        let modified = titles
            .get(3)
            .cloned()
            .and_then(|widget| widget.downcast::<gtk::Button>().ok())
            .expect("date title");
        modified.emit_clicked();
        assert_eq!(sort.selected(), 5, "Modified sets Modified");
        assert!(
            !auto.is_active(),
            "a column title releases Sort automatically"
        );
        modified.emit_clicked();
        assert_eq!(sort.selected(), 5, "the selected title leaves Sort");
        assert!(!auto.is_active());
        auto.set_active(true);
        content.set_text("beta");
        let waited = std::time::Instant::now();
        while reload.changes.repo_find_sort.get() != workdir::RepoFindSort::Matches
            && waited.elapsed() < std::time::Duration::from_secs(2)
        {
            let _ = gtk::glib::MainContext::default().iteration(true);
        }
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Matches),
            "Deep search sets Matches while Sort automatically is on"
        );
        let child = reload.changes.repo_deep_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        reload
            .changes
            .repo_deep_gen
            .set(reload.changes.repo_deep_gen.get().wrapping_add(1));
        content.set_text("");
        let typed = reload.changes.repo_find_type_gen.get().wrapping_add(1);
        reload.changes.repo_find_type_gen.set(typed);
        sort.set_selected(repo_find_sort_index(workdir::RepoFindSort::Name));
        auto.set_active(false);
        content.set_text("gamma");
        let waited = std::time::Instant::now();
        while reload.changes.repo_deep_child.borrow().is_none()
            && sort.selected() == repo_find_sort_index(workdir::RepoFindSort::Name)
            && waited.elapsed() < std::time::Duration::from_secs(2)
        {
            let _ = gtk::glib::MainContext::default().iteration(true);
        }
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Name),
            "Deep search leaves Sort while Sort automatically is off"
        );
        let line_title = titles
            .get(1)
            .cloned()
            .and_then(|widget| widget.downcast::<gtk::Button>().ok())
            .expect("line title");
        assert_eq!(button_caption(&line_title), "Matches");
        line_title.emit_clicked();
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Matches),
            "the Matches title sets Matches"
        );
        assert!(!auto.is_active());
        content.set_text("");
        let child = reload.changes.repo_deep_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        reload
            .changes
            .repo_deep_gen
            .set(reload.changes.repo_deep_gen.get().wrapping_add(1));
        let typed = reload.changes.repo_find_type_gen.get().wrapping_add(1);
        reload.changes.repo_find_type_gen.set(typed);
        reset.emit_clicked();
        assert_eq!(sort.selected(), 5, "Reset returns Modified Date");
        assert!(!auto.is_active(), "Reset leaves Sort automatically off");
        auto.set_active(true);
        let wait_sort = |kind: workdir::RepoFindSort, message: &str| {
            let waited = std::time::Instant::now();
            while reload.changes.repo_find_sort.get() != kind
                && waited.elapsed() < std::time::Duration::from_secs(2)
            {
                let _ = gtk::glib::MainContext::default().iteration(true);
            }
            assert_eq!(sort.selected(), repo_find_sort_index(kind), "{message}");
        };
        let stop_deep = || {
            let child = reload.changes.repo_deep_child.borrow_mut().take();
            if let Some(child) = child {
                child.force_exit();
            }
            reload
                .changes
                .repo_deep_gen
                .set(reload.changes.repo_deep_gen.get().wrapping_add(1));
        };
        sort.set_selected(repo_find_sort_index(workdir::RepoFindSort::Longest));
        from.set_text("1970-01-02");
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Modified),
            "a complete From switches to Modified"
        );
        from.set_text("");
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Longest),
            "clearing From returns to Line length"
        );
        from.set_text("1970-");
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Longest),
            "an unfinished From does not switch"
        );
        from.set_text("");
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Longest),
            "an unfinished From does not restore"
        );
        sort.set_selected(repo_find_sort_index(workdir::RepoFindSort::Name));
        content.set_text("restore-name");
        wait_sort(
            workdir::RepoFindSort::Matches,
            "Deep search from Name switches to Matches",
        );
        stop_deep();
        content.set_text("");
        assert_eq!(
            button_caption(&characters),
            "Line length",
            "clearing Deep search restores the line header"
        );
        wait_sort(
            workdir::RepoFindSort::Name,
            "clearing Deep search returns to Name",
        );
        sort.set_selected(repo_find_sort_index(workdir::RepoFindSort::Longest));
        from.set_text("1970");
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Modified),
            "a complete date switches to Modified"
        );
        content.set_text("restore-chain");
        wait_sort(
            workdir::RepoFindSort::Matches,
            "Deep search after a date switches to Matches",
        );
        stop_deep();
        from.set_text("");
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Matches),
            "clearing the date while Matches leaves Matches"
        );
        content.set_text("");
        wait_sort(
            workdir::RepoFindSort::Longest,
            "clearing Deep search returns to Line length",
        );
        content.set_text("restore-size");
        wait_sort(
            workdir::RepoFindSort::Matches,
            "Deep search switches to Matches again",
        );
        stop_deep();
        size_kind.set_selected(1);
        size_kind.set_selected(0);
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Size),
            "File size during Deep search sets Sort"
        );
        content.set_text("");
        let size_wait = std::time::Instant::now();
        while sort.selected() == repo_find_sort_index(workdir::RepoFindSort::Size)
            && size_wait.elapsed() < std::time::Duration::from_secs(2)
        {
            let _ = gtk::glib::MainContext::default().iteration(true);
        }
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Size),
            "clearing Deep search after File size stays on File size"
        );
        auto.set_active(false);
        sort.set_selected(repo_find_sort_index(workdir::RepoFindSort::Name));
        from.set_text("1970-01-02");
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Name),
            "a complete From leaves Sort while automatic sort is off"
        );
        from.set_text("");
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Name),
            "clearing From leaves Sort while automatic sort is off"
        );
        content.set_text("restore-off");
        let off_wait = std::time::Instant::now();
        while reload.changes.repo_deep_child.borrow().is_none()
            && sort.selected() == repo_find_sort_index(workdir::RepoFindSort::Name)
            && off_wait.elapsed() < std::time::Duration::from_secs(2)
        {
            let _ = gtk::glib::MainContext::default().iteration(true);
        }
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Name),
            "Deep search leaves Sort while automatic sort is off"
        );
        stop_deep();
        content.set_text("");
        let off_clear = std::time::Instant::now();
        while sort.selected() == repo_find_sort_index(workdir::RepoFindSort::Name)
            && off_clear.elapsed() < std::time::Duration::from_secs(2)
        {
            let _ = gtk::glib::MainContext::default().iteration(true);
        }
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Name),
            "clearing Deep search leaves Sort while automatic sort is off"
        );
        auto.set_active(true);
        sort.set_selected(repo_find_sort_index(workdir::RepoFindSort::Name));
        from.set_text("1970-01-02");
        reset.emit_clicked();
        assert_eq!(sort.selected(), 5, "Reset returns Modified Date");
        assert_eq!(
            sort_items.string(5).as_deref(),
            Some("Modified Date"),
            "Reset keeps the Modified Date item"
        );
        from.set_text("1970-01-02");
        from.set_text("");
        assert_eq!(
            sort.selected(),
            repo_find_sort_index(workdir::RepoFindSort::Modified),
            "Reset clears the remembered sort"
        );
        let gen_after = reload.changes.repo_tally_gen.get();
        let spin = repo_find_spin_button(&reload);
        spin.set_value(100_000.0);
        assert!(
            repo_find_row_names(&reload).is_empty(),
            "raising the limit drops the file without a new walk"
        );
        assert_eq!(repo_search_count_text(&reload), "0 of 2 files");
        assert_eq!(reload.changes.repo_tally_gen.get(), gen_after);
        copy.emit_clicked();
        let search_query = repo_find_query(&reload);
        assert_eq!(
            repo_clipboard_text(),
            workdir::repo_search_markdown(&opened, &tally, &search_query),
            "copy on the search page pastes the current list"
        );
        reload
            .changes
            .repo_tally_cache
            .replace(Some((opened.clone(), tally.clone())));
        let child = reload.changes.repo_tally_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        reload
            .changes
            .repo_tally_gen
            .set(reload.changes.repo_tally_gen.get().wrapping_add(1));
        spin.set_value(workdir::REPO_FIND_LONGEST_DEFAULT as f64);
        let row = repo_find_list_row(&reload, "a.txt");
        reload.changes.repo_name_echo.set(true);
        reload.changes.tree_filter.set_text("zzz");
        reload.changes.repo_name_echo.set(false);
        row.activate();
        assert_eq!(
            reload.editor.current_rel().as_deref(),
            Some(Path::new("a.txt")),
            "choosing the row opens that file"
        );
        assert!(
            reload.editor.preview_page_name().as_deref() != Some("search"),
            "opening the row leaves search"
        );
        assert!(
            reload.changes.tree_filter.text().is_empty(),
            "opening clears a filter that would hide the file"
        );
    }

    #[gtk::test]
    fn repository_search_open_stays_when_the_save_is_refused() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        let long = "x".repeat(121);
        std::fs::write(work.join("a.txt"), format!("hello\n{long}\n")).expect("a");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        stop_repo_census(&reload);
        select_tree_path(&reload, Path::new("keep.txt"), true);
        assert_eq!(
            reload.editor.current_rel().as_deref(),
            Some(Path::new("keep.txt"))
        );
        let buffer = reload.editor.view.buffer();
        let mut end = buffer.end_iter();
        buffer.insert(&mut end, " dirty");
        std::fs::write(work.join("keep.txt"), "outside\n").expect("outside");
        reload.changes.repo_tree_sync.set_active(true);
        settle_repo_search_idle();
        let opened = reload.opened_repo.borrow().clone().expect("repo");
        let gen = reload.changes.repo_tally_gen.get();
        apply_repo_tally(
            &reload,
            gen,
            &opened,
            workdir::RepoTally {
                rows: vec![workdir::RepoFileRow {
                    path: "a.txt".to_string(),
                    bytes: 130,
                    lines: 2,
                    characters: 127,
                    longest_line: 121,
                    tracked: true,
                    text: true,
                    modified: 0,
                }],
                ..workdir::RepoTally::default()
            },
        );
        let row = repo_find_list_row(&reload, "a.txt");
        row.activate();
        assert_eq!(
            reload.editor.preview_page_name().as_deref(),
            Some("search"),
            "a refused save stays on search"
        );
        assert_eq!(
            reload.editor.current_rel().as_deref(),
            Some(Path::new("keep.txt")),
            "a refused save keeps the open file"
        );
        assert!(reload.editor.is_dirty(), "the refused edit stays dirty");
    }

    #[gtk::test]
    fn repository_search_open_reveals_the_nested_file() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::create_dir_all(work.join("src")).expect("src");
        let nested = (0..80)
            .map(|index| format!("nested line {index} {}", "w".repeat(800)))
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(work.join("src").join("nested.txt"), &nested).expect("nested");
        let markdown = (0..80)
            .map(|index| format!("markdown line {index}"))
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(work.join("readme.md"), &markdown).expect("readme");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        stop_repo_census(&reload);
        deselect_tree_editor(&reload);
        let _folder = tree_row_for(&reload, "src");
        assert!(
            !folder_is_open(&reload, "src"),
            "the folder starts collapsed"
        );
        let mut index = 0;
        let mut nested_visible = false;
        while let Some(row) = reload.changes.files.row_at_index(index) {
            if change_row_path(&row).as_deref() == Some("src/nested.txt") {
                nested_visible = true;
            }
            index += 1;
        }
        assert!(
            !nested_visible,
            "the nested file stays hidden until its folder opens"
        );
        reload.changes.repo_tree_sync.set_active(true);
        settle_repo_search_idle();
        let opened = reload.opened_repo.borrow().clone().expect("repo");
        let gen = reload.changes.repo_tally_gen.get();
        apply_repo_tally(
            &reload,
            gen,
            &opened,
            workdir::RepoTally {
                rows: vec![workdir::RepoFileRow {
                    path: "src/nested.txt".to_string(),
                    bytes: 7,
                    lines: 1,
                    characters: 6,
                    longest_line: 121,
                    tracked: false,
                    text: true,
                    modified: 0,
                }],
                ..workdir::RepoTally::default()
            },
        );
        let row = repo_find_list_row(&reload, "src/nested.txt");
        let list = repo_named_widget::<gtk::ListBox>(&reload, "repo-search-list").expect("list");
        list.select_row(Some(&row));
        fn preview_text(widget: &gtk::Widget) -> String {
            if let Some(view) = widget.downcast_ref::<gtk::TextView>() {
                let buffer = view.buffer();
                return buffer
                    .text(&buffer.start_iter(), &buffer.end_iter(), false)
                    .to_string();
            }
            let mut next = widget.first_child();
            while let Some(child) = next {
                let text = preview_text(&child);
                if !text.is_empty() {
                    return text;
                }
                next = child.next_sibling();
            }
            String::new()
        }
        fn source_view(widget: &gtk::Widget) -> Option<sourceview5::View> {
            if let Some(view) = widget.downcast_ref::<sourceview5::View>() {
                return Some(view.clone());
            }
            let mut next = widget.first_child();
            while let Some(child) = next {
                if let Some(found) = source_view(&child) {
                    return Some(found);
                }
                next = child.next_sibling();
            }
            None
        }
        let search_host = reload.editor.repo_search_host().upcast::<gtk::Widget>();
        wait_until(|| preview_text(&search_host).contains("nested line 0"));
        let window = app_window(&reload);
        window.set_default_size(1200, 800);
        activate_test_window(window.upcast_ref());
        crate::test_support::layout_now(window.upcast_ref());
        let view = source_view(&search_host).expect("source preview");
        let preview_scroll = view
            .parent()
            .and_then(|parent| parent.downcast::<gtk::ScrolledWindow>().ok())
            .expect("preview scroll");
        let preview_adj = preview_scroll.vadjustment();
        fn top_line(view: &sourceview5::View) -> i32 {
            let rect = view.visible_rect();
            let (iter, _) = view.line_at_y(rect.y());
            iter.line()
        }
        let preview_ready = crate::test_support::try_pump_until_for(1_000, || {
            if let Some(mut line_iter) = view.buffer().iter_at_line(40) {
                let _ = view.scroll_to_iter(&mut line_iter, 0.0, true, 0.0, 0.0);
            }
            if preview_adj.upper() > preview_adj.page_size() + 20.0 && preview_adj.value() < 1.0 {
                preview_adj
                    .set_value(((preview_adj.upper() - preview_adj.page_size()) * 0.5).max(1.0));
            }
            top_line(&view) > 0
        });
        let want = top_line(&view);
        assert!(
            preview_ready && want > 0,
            "the source preview is past the top (line {want})"
        );
        let model = list.observe_controllers();
        for index in 0..model.n_items() {
            let Some(gesture) = model.item(index).and_downcast::<gtk::GestureClick>() else {
                continue;
            };
            if gesture.propagation_phase() == gtk::PropagationPhase::Capture {
                gesture.emit_by_name::<()>("pressed", &[&1i32, &1.0f64, &1.0f64]);
                break;
            }
        }
        row.activate();
        assert_eq!(
            reload.editor.current_rel().as_deref(),
            Some(Path::new("src/nested.txt")),
            "a double-click still opens the file"
        );
        let opened_line = crate::test_support::try_pump_until_for(3_000, || {
            top_line(&reload.editor.view) == want
        });
        let editor = &reload.editor.view;
        let wrapped = editor.buffer().iter_at_line(want).is_some_and(|start| {
            editor.buffer().iter_at_line(want + 1).is_some_and(|next| {
                editor.iter_location(&next).y() - editor.iter_location(&start).y() > 32
            })
        });
        assert!(
            reload.editor.view.wrap_mode() == gtk::WrapMode::WordChar
                && opened_line
                && wrapped
                && top_line(&reload.editor.view) == want,
            "opening from a source preview whose first visible line is {want} places that file line at the top after it wraps (editor {})",
            top_line(&reload.editor.view)
        );
        let width = editor.width().max(200);
        let before = editor
            .buffer()
            .iter_at_line(want)
            .map(|start| editor.iter_location(&start).y());
        editor.set_right_margin((width - 120).max(0));
        let moved = crate::test_support::try_pump_until_for(1_000, || {
            editor
                .buffer()
                .iter_at_line(want)
                .is_some_and(|start| Some(editor.iter_location(&start).y()) != before)
        });
        assert!(
            moved,
            "the editor wrap laid out again (line {want} y {before:?})"
        );
        let top = top_line(editor);
        let aligned = editor.buffer().iter_at_line(want).is_some_and(|start| {
            (editor.visible_rect().y() - editor.iter_location(&start).y()).abs() <= 4
        });
        assert!(
            top == want && aligned,
            "after the editor wraps again, file line {want} is back at the top (editor {top})"
        );
        editor.set_right_margin(8);
        reload.changes.repo_tree_sync.set_active(true);
        settle_repo_search_idle();
        let readme_rows = workdir::RepoFileRow {
            path: "readme.md".to_string(),
            bytes: markdown.len() as u64,
            lines: 80,
            characters: markdown.chars().count() as u64,
            longest_line: 20,
            tracked: false,
            text: true,
            modified: 0,
        };
        let gen = reload.changes.repo_tally_gen.get();
        apply_repo_tally(
            &reload,
            gen,
            &opened,
            workdir::RepoTally {
                rows: vec![
                    workdir::RepoFileRow {
                        path: "src/nested.txt".to_string(),
                        bytes: nested.len() as u64,
                        lines: 80,
                        characters: nested.chars().count() as u64,
                        longest_line: 20,
                        tracked: false,
                        text: true,
                        modified: 0,
                    },
                    readme_rows,
                ],
                ..workdir::RepoTally::default()
            },
        );
        settle_repo_search_idle();
        let readme = repo_find_list_row(&reload, "readme.md");
        list.select_row(Some(&readme));
        wait_until(|| {
            repo_named_widget::<gtk::Stack>(&reload, "repo-search-preview")
                .is_some_and(|stack| stack.visible_child_name().as_deref() == Some("markdown"))
        });
        readme.activate();
        let markdown_top = crate::test_support::try_pump_until_for(3_000, || {
            reload.editor.current_rel().as_deref() == Some(Path::new("readme.md"))
                && top_line(&reload.editor.view) == 0
        });
        assert!(
            markdown_top && top_line(&reload.editor.view) == 0,
            "opening a markdown file still starts at the top (editor {})",
            top_line(&reload.editor.view)
        );
        let reveal = repo_find_list_row(&reload, "src/nested.txt");
        reveal.activate();
        let mut index = 0;
        let mut selected = false;
        while let Some(row) = reload.changes.files.row_at_index(index) {
            if change_row_path(&row).as_deref() == Some("src/nested.txt")
                && row.has_css_class("selected")
            {
                selected = true;
            }
            index += 1;
        }
        assert!(
            folder_is_open(&reload, "src")
                && selected
                && reload.editor.current_rel().as_deref() == Some(Path::new("src/nested.txt"))
                && reload.editor.preview_page_name().as_deref() != Some("search"),
            "opening a result reveals it in Files"
        );
    }

    #[gtk::test]
    fn repository_search_holds_tools_and_leaves_with_keys() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        reload.opened_repo.replace(Some(tmp.path().to_path_buf()));
        reload.tools_mode.set(ToolsPaneMode::Temporary);
        reload.tools_wide_closed_latch.set(false);
        reload.tools_wide_room.set(false);
        reload.open_tools_when_wide.set(true);
        reload
            .preview
            .slide_progress
            .set(crate::pane::TOOLS_SLIDE_FULL);
        let document_slide = {
            let slot = reload.preview.editor_slide.borrow();
            slot.clone()
        }
        .expect("editor slide");
        document_slide.set_progress(crate::pane::TOOLS_SLIDE_FULL);
        reload.ignore_tools.set(true);
        reload.tools_split.set_show_sidebar(true);
        reload.ignore_tools.set(false);
        let window = app_window(&reload);
        let app = window.application().expect("application");
        app.set_accels_for_action("win.md-nav-back", &["<Alt>Left"]);
        app.set_accels_for_action("win.md-nav-forward", &["<Alt>Right"]);
        app.set_accels_for_action("win.version-older", &["<Alt>Left"]);
        reload.changes.repo_tree_sync.set_active(true);
        settle_repo_search_idle();
        stop_repo_census(&reload);
        assert!(reload.editor.repo_search_showing());
        assert!(
            !reload.tools_split.shows_sidebar(),
            "a standard room closes Tools for the search"
        );
        assert!(
            !reload.tools_wide_closed_latch.get(),
            "hiding Tools for search does not record a user close"
        );
        assert_eq!(reload.tools_mode.get(), ToolsPaneMode::Temporary);
        assert_eq!(
            reload.preview.slide_progress.get(),
            crate::pane::TOOLS_SLIDE_FULL
        );
        assert_eq!(
            document_slide.progress(),
            0.0,
            "search sets the Tools inset aside"
        );
        assert_eq!(
            document_slide.document_remain_px(960, document_slide.progress()),
            960,
            "the document uses the full width while search is up"
        );
        activate_toggle_tools_expanded(&reload);
        assert!(
            !reload.tools_split.shows_sidebar()
                && reload.tools_mode.get() == ToolsPaneMode::Temporary
                && !reload.tools_wide_closed_latch.get()
                && reload.preview.slide_progress.get() == crate::pane::TOOLS_SLIDE_FULL,
            "Ctrl+Shift+] stays closed in the standard room"
        );
        reload.ignore_tools.set(true);
        reload.tools_toggle.set_active(true);
        reload.ignore_tools.set(false);
        reload.tools_toggle.set_active(false);
        assert!(
            reload.tools_toggle.is_active()
                && !reload.tools_split.shows_sidebar()
                && reload.tools_mode.get() == ToolsPaneMode::Temporary
                && !reload.tools_wide_closed_latch.get()
                && reload.preview.slide_progress.get() == crate::pane::TOOLS_SLIDE_FULL,
            "the Tools button stays on the snapshot while search is up"
        );
        assert!(app.accels_for_action("win.md-nav-back").is_empty());
        assert!(app.accels_for_action("win.version-older").is_empty());
        assert_eq!(
            app.accels_for_action("win.md-nav-forward")
                .iter()
                .map(|accel| accel.to_string())
                .collect::<Vec<_>>(),
            vec!["<Alt>Right".to_string()]
        );
        reload.preview.slide_progress.set(0.0);
        reload.toggle_tools.activate(None);
        assert_eq!(reload.tools_mode.get(), ToolsPaneMode::Temporary);
        assert!(!reload.tools_wide_closed_latch.get());
        assert!(!reload.tools_split.shows_sidebar());
        reload.tools_mode.set(ToolsPaneMode::Hidden);
        reload.tools_wide_room.set(true);
        maybe_auto_open_tools_when_wide(&reload);
        assert_eq!(
            reload.tools_mode.get(),
            ToolsPaneMode::Hidden,
            "growing into a wide room does not open Tools"
        );
        assert!(!reload.tools_split.shows_sidebar());
        reload.tools_mode.set(ToolsPaneMode::Temporary);
        reload.tools_wide_room.set(false);
        conceal_tools_for_repo_search(&reload);
        assert!(!reload.tools_split.shows_sidebar());
        assert!(!reload.tools_wide_closed_latch.get());
        assert_eq!(reload.tools_mode.get(), ToolsPaneMode::Temporary);
        reload.changes.tree_filter.set_text("notes");
        assert_eq!(
            repo_search_filter_escape(&reload),
            glib::Propagation::Stop,
            "Escape on Filter files clears the cover text"
        );
        assert!(reload.changes.tree_filter.text().is_empty());
        assert!(reload.editor.repo_search_showing());
        assert_eq!(
            repo_search_filter_escape(&reload),
            glib::Propagation::Stop,
            "Escape on an empty Filter files closes the search"
        );
        assert!(!reload.editor.repo_search_showing());
        assert!(reload.tools_split.shows_sidebar());
        assert!(!reload.tools_wide_closed_latch.get());
        assert_eq!(reload.tools_mode.get(), ToolsPaneMode::Temporary);
        assert_eq!(
            reload.preview.slide_progress.get(),
            crate::pane::TOOLS_SLIDE_FULL
        );
        assert_eq!(
            document_slide.progress(),
            crate::pane::TOOLS_SLIDE_FULL,
            "leaving search restores the Tools inset"
        );
        assert_eq!(
            app.accels_for_action("win.md-nav-back")
                .iter()
                .map(|accel| accel.to_string())
                .collect::<Vec<_>>(),
            vec!["<Alt>Left".to_string()]
        );
        assert!(app.accels_for_action("win.version-older").is_empty());
        reload.changes.tree_filter.set_text("kept");
        assert_eq!(
            repo_search_filter_escape(&reload),
            glib::Propagation::Proceed,
            "Escape on Filter files stays a Files key when the cover is closed"
        );
        assert_eq!(reload.changes.tree_filter.text().as_str(), "kept");
        reload.tools_wide_room.set(true);
        reload.ignore_tools.set(true);
        reload.tools_split.set_show_sidebar(true);
        reload.ignore_tools.set(false);
        reload.changes.repo_tree_sync.set_active(true);
        settle_repo_search_idle();
        stop_repo_census(&reload);
        assert!(
            reload.tools_split.shows_sidebar(),
            "a wide room leaves Tools up"
        );
        assert_eq!(
            document_slide.progress(),
            crate::pane::TOOLS_SLIDE_FULL,
            "a wide room keeps the Tools inset"
        );
        assert!(!reload.tools_wide_closed_latch.get());
        reload.tools_wide_room.set(false);
        conceal_tools_for_repo_search(&reload);
        assert!(
            !reload.tools_split.shows_sidebar(),
            "leaving the wide room closes Tools and keeps the snapshot"
        );
        assert!(!reload.tools_wide_closed_latch.get());
        assert_eq!(reload.tools_mode.get(), ToolsPaneMode::Temporary);
        reload.changes.repo_tree_sync.set_active(false);
        settle_repo_search_idle();
        assert!(reload.tools_split.shows_sidebar());
        assert_eq!(
            reload.preview.slide_progress.get(),
            crate::pane::TOOLS_SLIDE_FULL
        );
    }

    #[gtk::test]
    fn repository_search_links_the_files_tree() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        assert!(
            reload.editor.preview_page_name().as_deref() != Some("search"),
            "a closed search stays off the preview"
        );
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        let child = reload.changes.repo_tally_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        reload
            .changes
            .repo_tally_gen
            .set(reload.changes.repo_tally_gen.get().wrapping_add(1));
        let opened = reload.opened_repo.borrow().clone().expect("repo");
        let tally = workdir::RepoTally {
            rows: vec![
                workdir::RepoFileRow {
                    path: "a.txt".to_string(),
                    bytes: 200,
                    lines: 2,
                    characters: 40,
                    longest_line: 200,
                    tracked: true,
                    text: true,
                    modified: 0,
                },
                workdir::RepoFileRow {
                    path: "b.txt".to_string(),
                    bytes: 4,
                    lines: 1,
                    characters: 4,
                    longest_line: 4,
                    tracked: true,
                    text: true,
                    modified: 0,
                },
            ],
            ..workdir::RepoTally::default()
        };
        reload
            .changes
            .repo_tally_cache
            .replace(Some((opened.clone(), tally)));
        deselect_tree_editor(&reload);
        repo_search_open_button(&reload).emit_clicked();
        settle_repo_search_idle();
        assert!(
            !reload.changes.tree_filter.has_css_class("repo-tree-linked"),
            "opening Repository search does not link the Files box"
        );
        assert!(
            reload.changes.repo_tree_sync.is_active(),
            "the Files control follows Repository search"
        );
        let paths: Vec<String> = reload
            .changes
            .tree_rows
            .borrow()
            .iter()
            .map(|row| row.node.rel.display().to_string())
            .collect();
        assert!(
            paths.iter().any(|path| path == "keep.txt") && paths != ["a.txt"],
            "opening Repository search does not shrink the tree to the tally hits"
        );
        let keep = reload.changes.files_link_keep.borrow();
        assert!(keep.is_none());
        drop(keep);
        reload.changes.repo_tree_sync.set_active(false);
        settle_repo_search_idle();
        assert!(
            !reload.changes.tree_filter.has_css_class("repo-tree-linked")
                && !reload.changes.repo_tree_sync.is_active()
                && !reload.editor.repo_search_showing(),
            "leaving Repository search restores the Files filter"
        );
        let button = reload.changes.repo_tree_sync.clone();
        button.set_active(true);
        settle_repo_search_idle();
        assert!(
            !reload.changes.tree_filter.has_css_class("repo-tree-linked"),
            "the Files box stays a normal filter"
        );
        assert!(
            reload.changes.tree_filter.is_sensitive(),
            "the Files box stays editable"
        );
        assert!(
            reload.editor.repo_search_showing(),
            "repository search takes the preview"
        );
        let paths: Vec<String> = reload
            .changes
            .tree_rows
            .borrow()
            .iter()
            .map(|row| row.node.rel.display().to_string())
            .collect();
        assert!(
            paths.iter().any(|path| path == "keep.txt") && paths != ["a.txt"],
            "the tree stays whole while search is open"
        );
        assert!(repo_named_widget::<gtk::SearchEntry>(&reload, "repo-search-name").is_none());
        reload.changes.tree_filter.set_text("b");
        let found = reload.changes.repo_find_name.borrow().clone();
        assert_eq!(found, "b");
        button.set_active(false);
        settle_repo_search_idle();
        assert!(!reload.changes.tree_filter.has_css_class("repo-tree-linked"));
        assert!(
            reload.changes.tree_filter.is_sensitive() && !reload.editor.repo_search_showing(),
            "the Files control leaves Repository search"
        );
        select_tree_path(&reload, Path::new("keep.txt"), true);
        assert_eq!(
            reload.editor.current_rel().as_deref(),
            Some(Path::new("keep.txt"))
        );
        assert_eq!(
            reload.editor.preview_page_name().as_deref(),
            Some("work"),
            "the file page is up before search"
        );
        button.set_active(true);
        settle_repo_search_idle();
        assert!(
            reload.editor.repo_search_showing()
                && reload.editor.preview_page_name().as_deref() == Some("search")
                && reload.editor.current_rel().as_deref() == Some(Path::new("keep.txt")),
            "search takes the preview and keeps the open file"
        );
        select_tree_path(&reload, Path::new("keep.txt"), true);
        assert_eq!(
            reload.editor.preview_page_name().as_deref(),
            Some("search"),
            "opening the file underneath leaves search up"
        );
        button.set_active(false);
        settle_repo_search_idle();
        assert!(
            !reload.editor.repo_search_showing()
                && reload.editor.preview_page_name().as_deref() == Some("work")
                && reload.editor.current_rel().as_deref() == Some(Path::new("keep.txt")),
            "closing search leaves the open file"
        );
        let child = reload.changes.repo_tally_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        reload
            .changes
            .repo_tally_gen
            .set(reload.changes.repo_tally_gen.get().wrapping_add(1));
    }

    #[gtk::test]
    fn repository_search_chord_toggles_and_focuses_filter() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        assert!(
            !reload.repo_search.is_enabled(),
            "Repository search stays off until a repository is open"
        );
        reload.repo_search.activate(None);
        assert!(
            !reload.editor.repo_search_showing(),
            "the chord does nothing with no repository"
        );
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        let child = reload.changes.repo_tally_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        if !reload.repo_search.is_enabled() {
            crate::window::sidebar::sync_repo_chrome(&reload);
        }
        assert!(reload.repo_search.is_enabled());
        show_repo_tab(&reload, workdir::RepoTab::History, false);
        reload.repo_search.activate(None);
        settle_repo_search_idle();
        assert!(reload.editor.repo_search_showing());
        assert!(reload.changes.repo_tree_sync.is_active());
        assert_eq!(reload.changes.tab.get(), workdir::RepoTab::Repository);
        assert!(
            filter_has_keyboard(&reload.changes.tree_filter),
            "Filter files has focus after Ctrl+Alt+F"
        );
        reload.repo_search.activate(None);
        settle_repo_search_idle();
        assert!(!reload.editor.repo_search_showing());
        assert!(!reload.changes.repo_tree_sync.is_active());
        assert!(
            filter_has_keyboard(&reload.changes.tree_filter),
            "Filter files keeps focus after the search closes"
        );
    }

    #[test]
    fn repository_search_parameter_cover_is_opaque() {
        const CSS: &str = include_str!("../../../../../data/theme-selector.css");
        const FILES: &str = include_str!("../../../../app/window/files_changes.rs");
        let marker = "scrolledwindow.repo-search-parameters,";
        let start = CSS.find(marker);
        assert!(
            start.is_some(),
            "the parameter cover paints the sidebar color during OverDownUp"
        );
        let rest = &CSS[start.expect("rule")..];
        let end = rest.find('}').expect("rule end");
        let block = &rest[..=end];
        assert!(
            block.contains("scrolledwindow.repo-search-parameters overlay,"),
            "the parameter cover paints the sidebar color during OverDownUp"
        );
        assert!(
            block.contains("scrolledwindow.repo-search-parameters viewport"),
            "the parameter cover paints the sidebar color during OverDownUp"
        );
        assert!(
            block.contains("@sidebar_bg_color"),
            "the parameter cover paints the sidebar color during OverDownUp"
        );
        assert!(
            FILES.contains("add_css_class(\"repo-search-parameters\")"),
            "the parameter scroll uses the sidebar fill class"
        );
    }

    #[gtk::test]
    fn repository_search_covers_the_file_tree() {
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
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        let child = reload.changes.repo_tally_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        reload.changes.repo_tree_sync.set_active(true);
        settle_repo_search_idle();
        let cover = repo_named_widget::<gtk::Stack>(&reload, "repo-search-cover");
        assert!(cover.is_some(), "Repository search covers the file tree");
        let cover = cover.expect("Repository search covers the file tree");
        assert_eq!(cover.visible_child_name().as_deref(), Some("parameters"));
        assert!(!cover.is_hhomogeneous());
        assert!(!cover.is_vhomogeneous());
        let parameters =
            repo_named_widget::<gtk::ScrolledWindow>(&reload, "repo-search-parameters");
        assert!(parameters
            .as_ref()
            .is_some_and(|scroll| { !scroll.propagates_natural_height() }));
        assert!(repo_named_widget::<gtk::SearchEntry>(&reload, "repo-search-name").is_none());
        let keep = reload.changes.files_link_keep.borrow();
        assert!(keep.is_none());
        drop(keep);
        assert!(!reload.changes.tree_filter.has_css_class("repo-tree-linked"));
        let mut visible = 0i32;
        let mut index = 0;
        while let Some(row) = reload.changes.files.row_at_index(index) {
            if row.is_child_visible() {
                visible += 1;
            }
            index += 1;
        }
        reload.changes.tree_filter.set_text("zzz-no-such-file");
        settle_repo_search_idle();
        let found = reload.changes.repo_find_name.borrow().clone();
        assert_eq!(found, "zzz-no-such-file");
        let mut visible_after = 0i32;
        index = 0;
        while let Some(row) = reload.changes.files.row_at_index(index) {
            if row.is_child_visible() {
                visible_after += 1;
            }
            index += 1;
        }
        assert_eq!(visible_after, visible);
        let spin = repo_find_spin_button(&reload);
        spin.set_value(5.0);
        let reset = repo_named_widget::<gtk::Button>(&reload, "repo-search-reset").expect("reset");
        reset.emit_clicked();
        settle_repo_search_idle();
        assert_eq!(spin.value(), workdir::REPO_FIND_LONGEST_DEFAULT as f64);
        assert_eq!(
            reload.changes.tree_filter.text().as_str(),
            "zzz-no-such-file"
        );
        reload.changes.repo_tree_sync.set_active(false);
        settle_repo_search_idle();
        assert_eq!(cover.visible_child_name().as_deref(), Some("files"));
        assert!(!reload.editor.repo_search_showing());
    }

    #[gtk::test]
    fn repository_search_table_fills_the_page() {
        fn has_overlay_split(widget: &gtk::Widget) -> bool {
            if widget.downcast_ref::<adw::OverlaySplitView>().is_some() {
                return true;
            }
            let mut next = widget.first_child();
            while let Some(child) = next {
                if has_overlay_split(&child) {
                    return true;
                }
                next = child.next_sibling();
            }
            false
        }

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
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        let child = reload.changes.repo_tally_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        reload.changes.repo_tree_sync.set_active(true);
        settle_repo_search_idle();
        let host = reload.editor.repo_search_host();
        assert!(
            !has_overlay_split(host.upcast_ref()),
            "the parameter column is gone from the preview"
        );
        let list = repo_named_widget::<gtk::Widget>(&reload, "repo-search-list")
            .expect("repo-search-list");
        let list_scroll = ancestor_scrolled(&list).expect("list scroll");
        assert!(
            !list_scroll.propagates_natural_height() && !list_scroll.propagates_natural_width(),
            "the table scroll does not publish its natural size"
        );
        assert!(repo_named_widget::<gtk::Widget>(&reload, "repo-search-count").is_some());
        assert_eq!(list_scroll.hscrollbar_policy(), gtk::PolicyType::Automatic);
    }

    #[gtk::test]
    fn repository_search_file_bar_holds_title_count_copy_and_close() {
        fn descends(widget: &gtk::Widget, ancestor: &gtk::Widget) -> bool {
            widget.is_ancestor(ancestor)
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
        fn shown_label_texts(widget: &gtk::Widget) -> Vec<String> {
            let mut out = Vec::new();
            fn walk(widget: &gtk::Widget, out: &mut Vec<String>) {
                if !widget.get_visible() {
                    return;
                }
                if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                    out.push(label.text().to_string());
                }
                let mut next = widget.first_child();
                while let Some(child) = next {
                    walk(&child, out);
                    next = child.next_sibling();
                }
            }
            walk(widget, &mut out);
            out
        }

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
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        let child = reload.changes.repo_tally_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        select_tree_path(&reload, Path::new("keep.txt"), true);
        reload.editor.undo.set_visible(true);
        reload.editor.redo.set_visible(true);
        reload.editor.md_mode.set_visible(true);
        reload.editor.index_btn.set_visible(true);
        reload.editor.pdf_settings_sizer.set_visible(true);
        reload.editor.gitignore.button.set_visible(true);
        const CSS: &str = include_str!("../../../../../data/theme-selector.css");
        let bar_rule = CSS
            .find(".repo-search-file-bar {")
            .map(|start| {
                let rest = &CSS[start..];
                let end = rest.find('}').expect("rule end");
                rest[..=end].to_string()
            })
            .unwrap_or_default();
        assert!(
            bar_rule.contains("@headerbar_bg_color"),
            "the search file bar uses the document header fill"
        );
        reload.changes.repo_tree_sync.set_active(true);
        settle_repo_search_idle();
        let header = reload.editor.header_row.clone().upcast::<gtk::Widget>();
        let host = reload.editor.repo_search_host().upcast::<gtk::Widget>();
        assert!(
            reload.editor.header_row.get_visible()
                && label_texts(&header)
                    .iter()
                    .any(|text| text == "Repository search"),
            "the file bar titles the search"
        );
        let count = find_named_widget::<gtk::Widget>(&header, "repo-search-count");
        assert!(
            count
                .as_ref()
                .is_some_and(|widget| descends(widget, &header) && !descends(widget, &host)),
            "the count sits on the file bar"
        );
        let copy = reload.editor.repo_copy_button();
        assert!(
            descends(copy.upcast_ref(), &header)
                && copy.get_visible()
                && copy.tooltip_text().as_deref() == Some("Copy as Markdown"),
            "copy sits on the file bar"
        );
        let close = find_named_widget::<gtk::Button>(&header, "repo-search-close");
        assert!(
            close.as_ref().is_some_and(|button| {
                descends(button.upcast_ref(), &header) && button.get_visible()
            }),
            "close sits at the end of the file bar"
        );
        let pin = find_class_button(&header, "file-edited-header-pin");
        assert!(
            !reload.editor.nav_back.get_visible()
                && !reload.editor.nav_forward.get_visible()
                && !reload.editor.path_stack.get_visible()
                && pin.as_ref().is_none_or(|button| !button.get_visible())
                && !reload.editor.versions.get_visible()
                && !reload.editor.undo.get_visible()
                && !reload.editor.redo.get_visible()
                && !reload.editor.md_mode.get_visible()
                && !reload.editor.index_btn.get_visible()
                && !reload.editor.pdf_settings_sizer.get_visible()
                && !reload.editor.gitignore.button.get_visible(),
            "search hides the document controls"
        );
        let bar = find_css_class(&header, "repo-search-file-bar").expect("search file bar");
        let (_, header_min, _, _) = reload
            .editor
            .header_row
            .measure(gtk::Orientation::Vertical, -1);
        assert!(
            reload.editor.header_row.is_measure_overlay(&bar) && !bar_rule.contains("min-height"),
            "the search bar no longer sets min-height 34px ({header_min}): {bar_rule}"
        );
        let lead = bar.first_child().expect("results half");
        let preview_half = lead.next_sibling().expect("preview half");
        let open = find_named_widget::<gtk::Button>(&header, "repo-search-open-row");
        assert!(
            reload.editor.header_row.margin_start() == 0
                && reload.editor.header_row.margin_end() == 0
                && reload.editor.header_row.margin_top() == 0
                && reload.editor.header_row.margin_bottom() == 0
                && preview_half.next_sibling().is_none()
                && descends(&count.expect("count"), &lead)
                && descends(copy.upcast_ref(), &lead)
                && close
                    .as_ref()
                    .is_some_and(|button| descends(button.upcast_ref(), &lead))
                && open.as_ref().is_some_and(|button| {
                    descends(button.upcast_ref(), &preview_half)
                        && !descends(button.upcast_ref(), &host)
                        && !button.is_sensitive()
                }),
            "the search bar fills the header and splits with the document"
        );
        let close_button = close.clone().expect("close");
        let open_button = open.clone().expect("open");
        let mut button_min = 0;
        for button in [&copy, &close_button, &open_button] {
            let (_, natural, _, _) = button.measure(gtk::Orientation::Vertical, -1);
            button_min = button_min.max(natural);
        }
        let (_, bar_min, _, _) = bar.measure(gtk::Orientation::Vertical, -1);
        assert_eq!(
            bar_min,
            button_min + 2 + 4,
            "the search bar adds the file header pads"
        );
        bar.allocate(640, bar_min, -1, None);
        for half in [&lead, &preview_half] {
            let placed = half.compute_bounds(&bar).expect("half bounds");
            let half_h = half.height();
            assert_eq!(
                placed.y().round() as i32,
                (bar_min - half_h) / 2,
                "each half is centered in the search bar"
            );
        }
        close_button.emit_clicked();
        assert!(
            reload.editor.preview_page_name().as_deref() != Some("search")
                && !shown_label_texts(&header)
                    .iter()
                    .any(|text| text == "Repository search"),
            "close leaves the search page"
        );
        assert!(
            reload.editor.md_mode.get_visible(),
            "close restores the view modes"
        );
        assert!(
            !reload.editor.index_btn.get_visible()
                && !reload.editor.pdf_settings_sizer.get_visible()
                && !reload.editor.gitignore.button.get_visible(),
            "close leaves index={} pdf={} ignore={}",
            reload.editor.index_btn.get_visible(),
            reload.editor.pdf_settings_sizer.get_visible(),
            reload.editor.gitignore.button.get_visible(),
        );
        assert_eq!(reload.editor.header_row.margin_start(), 8);
        assert_eq!(
            reload.editor.header_row.margin_end(),
            crate::editor::FILE_CHROME_END_PAD
        );
        assert_eq!(reload.editor.header_row.margin_top(), 2);
        assert_eq!(reload.editor.header_row.margin_bottom(), 4);
    }

    #[gtk::test]
    fn repository_search_splits_and_selects_without_opening() {
        fn find_half_split(widget: &gtk::Widget) -> Option<gtk::Widget> {
            if widget
                .layout_manager()
                .and_then(|manager| manager.downcast::<RepoSearchSplitLayout>().ok())
                .is_some()
            {
                return Some(widget.clone());
            }
            let mut next = widget.first_child();
            while let Some(child) = next {
                if let Some(found) = find_half_split(&child) {
                    return Some(found);
                }
                next = child.next_sibling();
            }
            None
        }
        fn contains_named(widget: &gtk::Widget, name: &str) -> bool {
            if widget.widget_name() == name {
                return true;
            }
            let mut next = widget.first_child();
            while let Some(child) = next {
                if contains_named(&child, name) {
                    return true;
                }
                next = child.next_sibling();
            }
            false
        }
        fn scrolls_keep_natural_size(widget: &gtk::Widget) -> bool {
            let mut found = false;
            let mut quiet = true;
            fn walk(widget: &gtk::Widget, found: &mut bool, quiet: &mut bool) {
                if let Some(scroll) = widget.downcast_ref::<gtk::ScrolledWindow>() {
                    *found = true;
                    if scroll.propagates_natural_height() || scroll.propagates_natural_width() {
                        *quiet = false;
                    }
                }
                let mut next = widget.first_child();
                while let Some(child) = next {
                    walk(&child, found, quiet);
                    next = child.next_sibling();
                }
            }
            walk(widget, &mut found, &mut quiet);
            found && quiet
        }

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
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        deselect_tree_editor(&reload);
        let child = reload.changes.repo_tally_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        reload.changes.repo_tree_sync.set_active(true);
        settle_repo_search_idle();
        stop_repo_census(&reload);
        let opened = reload.opened_repo.borrow().clone().expect("repo");
        let gen = reload.changes.repo_tally_gen.get();
        apply_repo_tally(
            &reload,
            gen,
            &opened,
            workdir::RepoTally {
                rows: over_and_short_rows(),
                ..workdir::RepoTally::default()
            },
        );
        assert!(reload.editor.current_rel().is_none());
        let host = reload.editor.repo_search_host();
        let split = find_half_split(host.upcast_ref());
        let split = split.expect("the search split is half and half");
        let left = split
            .first_child()
            .expect("the search split is half and half");
        let right = left
            .next_sibling()
            .expect("the search split is half and half");
        assert!(
            right.next_sibling().is_none()
                && contains_named(&left, "repo-search-list")
                && !contains_named(&right, "repo-search-open-row")
                && scrolls_keep_natural_size(&left)
                && scrolls_keep_natural_size(&right),
            "the search split is half and half"
        );
        assert!(
            left.has_css_class("pane-rule-start") && !right.has_css_class("pane-rule-start"),
            "the results half carries the pane rule"
        );
        let markdown = find_named_widget::<gtk::Widget>(&right, "repo-search-md").expect("md");
        let clamp = markdown
            .parent()
            .and_then(|parent| parent.downcast::<adw::Clamp>().ok());
        let column = clamp.as_ref().is_some_and(|clamp| {
            clamp.maximum_size() == crate::editor::MD_PREVIEW_CLAMP_PT
                && clamp.tightening_threshold() == crate::editor::MD_PREVIEW_CLAMP_PT
                && clamp.unit() == adw::LengthUnit::Pt
                && clamp.hexpands()
                && clamp.halign() == gtk::Align::Fill
                && markdown.valign() == gtk::Align::Start
                && !markdown.vexpands()
                && ancestor_scrolled(&markdown).is_some_and(|scroll| {
                    scroll.hscrollbar_policy() == gtk::PolicyType::Never
                        && scroll.vscrollbar_policy() == gtk::PolicyType::Automatic
                        && !scroll.propagates_natural_width()
                        && !scroll.propagates_natural_height()
                })
        });
        assert!(column, "markdown sits in the same 46rem column");
        let open = find_named_widget::<gtk::Button>(
            reload.editor.header_row.upcast_ref(),
            "repo-search-open-row",
        );
        assert!(
            label_texts(&right)
                .iter()
                .any(|text| text == "Select to preview")
                && open.as_ref().is_some_and(|button| !button.is_sensitive()),
            "the right half starts on select to preview"
        );
        let open = open.expect("repo-search-open-row");
        let list = repo_named_widget::<gtk::ListBox>(&reload, "repo-search-list")
            .expect("repo-search-list");
        let row = list.row_at_index(0).expect("first search row");
        let path = row.widget_name().to_string();
        list.select_row(Some(&row));
        assert!(
            reload.editor.preview_page_name().as_deref() == Some("search")
                && reload.editor.current_rel().is_none()
                && open.is_sensitive()
                && label_texts(&right)
                    .iter()
                    .any(|text| text == "Select to preview"),
            "a click selects and stays on search"
        );
        let missed = format!("{path} could not be read.");
        wait_until(|| label_texts(&right).iter().any(|text| text == &missed));
        assert!(
            label_texts(&right).iter().any(|text| text == &missed)
                && !label_texts(&right)
                    .iter()
                    .any(|text| text == "Select to preview"),
            "a missing file says it could not be read"
        );
        let spin = repo_find_spin_button(&reload);
        spin.set_value(0.0);
        let other = repo_find_list_row(&reload, "b.txt");
        list.select_row(Some(&other));
        assert!(
            reload.editor.preview_page_name().as_deref() == Some("search")
                && reload.editor.current_rel().is_none()
                && open.is_sensitive()
                && label_texts(&right)
                    .iter()
                    .any(|text| text == "Select to preview"),
            "a click selects and stays on search"
        );
        wait_until(|| {
            label_texts(&right)
                .iter()
                .any(|text| text == "b.txt could not be read.")
        });
        assert!(
            label_texts(&right)
                .iter()
                .any(|text| text == "b.txt could not be read."),
            "a missing file says it could not be read"
        );
        list.select_row(None::<&gtk::ListBoxRow>);
        assert!(
            reload.editor.preview_page_name().as_deref() == Some("search")
                && reload.editor.current_rel().is_none()
                && !open.is_sensitive()
                && label_texts(&right)
                    .iter()
                    .any(|text| text == "Select to preview"),
            "a click selects and stays on search"
        );
        assert!(
            !list.activates_on_single_click()
                && list.selection_mode() == gtk::SelectionMode::Single,
            "the list does not activate on a single click"
        );
    }

    #[gtk::test]
    fn repository_search_weights_the_active_side() {
        fn find_split(widget: &gtk::Widget) -> Option<gtk::Widget> {
            if widget
                .layout_manager()
                .and_then(|manager| manager.downcast::<RepoSearchSplitLayout>().ok())
                .is_some()
            {
                return Some(widget.clone());
            }
            let mut next = widget.first_child();
            while let Some(child) = next {
                if let Some(found) = find_split(&child) {
                    return Some(found);
                }
                next = child.next_sibling();
            }
            None
        }
        fn pt_px(widget: &gtk::Widget, pt: i32) -> i32 {
            adw::LengthUnit::Pt
                .to_px(f64::from(pt), Some(&widget.settings()))
                .round()
                .max(1.0) as i32
        }
        fn near(actual: i32, total: i32, share: f64) -> bool {
            let want = (f64::from(total) * share).round() as i32;
            (actual - want).abs() <= 1
        }
        fn sides(split: &gtk::Widget) -> (i32, i32, i32) {
            let left = split.first_child().expect("results");
            let right = left.next_sibling().expect("preview");
            (split.width(), left.width(), right.width())
        }
        fn choose(list: &gtk::ListBox, row: &gtk::ListBoxRow) {
            let model = list.observe_controllers();
            let mut found = false;
            for index in 0..model.n_items() {
                let Some(gesture) = model.item(index).and_downcast::<gtk::GestureClick>() else {
                    continue;
                };
                if gesture.propagation_phase() != gtk::PropagationPhase::Capture {
                    continue;
                }
                gesture.emit_by_name::<()>("pressed", &[&1i32, &1.0f64, &1.0f64]);
                found = true;
                break;
            }
            assert!(found, "a row choice is a pointer press");
            list.select_row(Some(row));
        }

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
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        deselect_tree_editor(&reload);
        let child = reload.changes.repo_tally_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        reload.changes.repo_tree_sync.set_active(true);
        settle_repo_search_idle();
        stop_repo_census(&reload);
        let opened = reload.opened_repo.borrow().clone().expect("repo");
        let gen = reload.changes.repo_tally_gen.get();
        apply_repo_tally(
            &reload,
            gen,
            &opened,
            workdir::RepoTally {
                rows: over_and_short_rows(),
                ..workdir::RepoTally::default()
            },
        );
        settle_repo_search_idle();
        repo_search_open_button(&reload).emit_clicked();
        settle_repo_search_idle();
        let window = app_window(&reload);
        crate::test_support::layout_now(window.upcast_ref());
        let split = find_split(reload.editor.repo_search_host().upcast_ref()).expect("split");
        let even_px = pt_px(split.upcast_ref(), 78 * 11);
        let (narrow, list_w, preview_w) = sides(&split);
        let rem = pt_px(split.upcast_ref(), 11).max(1);
        assert!(
            narrow > 400
                && narrow < even_px
                && (narrow / rem).abs_diff(56) <= 2
                && near(list_w, narrow, 2.0 / 3.0)
                && near(preview_w, narrow, 1.0 / 3.0),
            "the default window gives the list two thirds ({narrow}px, list {list_w}, preview {preview_w}, 78rem {even_px})"
        );
        repo_find_spin_button(&reload).set_value(0.0);
        crate::test_support::layout_now(window.upcast_ref());
        let list = repo_named_widget::<gtk::ListBox>(&reload, "repo-search-list").expect("list");
        let first = repo_find_list_row(&reload, "a.txt");
        let second = repo_find_list_row(&reload, "b.txt");
        let characters = repo_named_widget::<gtk::Button>(&reload, "repo-search-characters")
            .expect("characters");
        let kept = characters.width();
        choose(&list, &first);
        crate::test_support::layout_now(window.upcast_ref());
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            near(preview_w, total, 2.0 / 3.0) && near(list_w, total, 1.0 / 3.0),
            "choosing a row gives the preview two thirds (list {list_w}, preview {preview_w})"
        );
        fn find_bar(widget: &gtk::Widget) -> Option<gtk::Widget> {
            if widget.has_css_class("repo-search-file-bar") {
                return Some(widget.clone());
            }
            let mut next = widget.first_child();
            while let Some(child) = next {
                if let Some(found) = find_bar(&child) {
                    return Some(found);
                }
                next = child.next_sibling();
            }
            None
        }
        fn metric_visible(root: &gtk::Widget) -> bool {
            if root.has_css_class("repo-search-metric") && root.get_visible() {
                return true;
            }
            let mut next = root.first_child();
            while let Some(child) = next {
                if metric_visible(&child) {
                    return true;
                }
                next = child.next_sibling();
            }
            false
        }
        let bar = find_bar(reload.editor.header_row.upcast_ref()).expect("file bar");
        let lead = bar.first_child().expect("results side");
        let open_side = lead.next_sibling().expect("preview side");
        let bar_w = bar.width();
        assert!(
            near(lead.width(), bar_w, 1.0 / 3.0) && near(open_side.width(), bar_w, 2.0 / 3.0),
            "Copy and Close sit on the moving divider (lead {} of {bar_w})",
            lead.width()
        );
        fn open_at_end(open: &gtk::Button, side: &gtk::Widget) -> bool {
            let Some(bounds) = open.compute_bounds(side) else {
                return false;
            };
            let edge = bounds.x() + bounds.width() + open.margin_end() as f32;
            side.width() > 40
                && bounds.x() > side.width() as f32 / 2.0
                && (edge - side.width() as f32).abs() <= 2.0
        }
        let open = find_named_widget::<gtk::Button>(&bar, "repo-search-open-row").expect("Open");
        let open_bounds = open.compute_bounds(&open_side);
        assert!(
            open_at_end(&open, &open_side),
            "Open sits on the right edge of the preview half (bounds {open_bounds:?}, side {})",
            open_side.width()
        );
        let row = repo_find_list_row(&reload, "a.txt");
        assert!(
            !characters.get_visible() && !metric_visible(row.upcast_ref()),
            "the narrow list shows only the file"
        );
        let line = row.child().expect("row line");
        let name_col = line.first_child().expect("filename");
        assert!(
            name_col.width() > workdir::REPO_FIND_FILENAME_FLOOR
                && name_col.width().abs_diff(line.width()) <= 1,
            "the narrow filename takes the row (name {} of {}, floor {})",
            name_col.width(),
            line.width(),
            workdir::REPO_FIND_FILENAME_FLOOR
        );
        let (held_total, held_list, held_preview) = sides(&split);
        let held_results = split.first_child().expect("results");
        let held_preview_side = held_results.next_sibling().expect("preview");
        fn side_wheel(side: &gtk::Widget) {
            let model = side.observe_controllers();
            for index in 0..model.n_items() {
                let Some(wheel) = model
                    .item(index)
                    .and_downcast::<gtk::EventControllerScroll>()
                else {
                    continue;
                };
                let _scroll = wheel.emit_by_name::<bool>("scroll", &[&0.0f64, &1.0f64]);
            }
        }
        side_wheel(&held_results);
        side_wheel(&held_preview_side);
        crate::test_support::layout_now(window.upcast_ref());
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            total == held_total && list_w == held_list && preview_w == held_preview,
            "while Select to preview is showing, the wheel leaves the split (list {list_w}, preview {preview_w})"
        );
        let held_list_scroll = list
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_then(|widget| widget.downcast::<gtk::ScrolledWindow>().ok())
            .expect("list scroll");
        let held_adj = held_list_scroll.vadjustment();
        held_adj.set_upper(held_adj.upper().max(800.0));
        held_adj.set_page_size(40.0);
        held_adj.set_value(80.0);
        crate::test_support::layout_now(window.upcast_ref());
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            total == held_total && list_w == held_list && preview_w == held_preview,
            "while Select to preview is showing, scrolling the list leaves the split (list {list_w}, preview {preview_w})"
        );
        let held_stack = find_named_widget::<gtk::Stack>(split.upcast_ref(), "repo-search-preview")
            .expect("preview");
        assert_eq!(
            held_stack.visible_child_name().as_deref(),
            Some("empty"),
            "the preview page is still empty"
        );
        let held_preview_scroll = held_stack
            .child_by_name("text")
            .and_then(|child| child.downcast::<gtk::ScrolledWindow>().ok())
            .expect("preview scroll");
        let held_preview_adj = held_preview_scroll.vadjustment();
        held_preview_adj.set_upper(held_preview_adj.upper().max(800.0));
        held_preview_adj.set_page_size(40.0);
        held_preview_adj.set_value(40.0);
        crate::test_support::layout_now(window.upcast_ref());
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            total == held_total && list_w == held_list && preview_w == held_preview,
            "while Select to preview is showing, scrolling the preview leaves the split (list {list_w}, preview {preview_w})"
        );
        let held_motion = rest_motion(&held_preview_side);
        held_motion.emit_by_name::<()>("enter", &[&1.0f64, &1.0f64]);
        held_motion.emit_by_name::<()>("motion", &[&24.0f64, &6.0f64]);
        assert!(
            super::repo_search_finish_rest(split.upcast_ref()),
            "resting on the preview is one wait"
        );
        crate::test_support::layout_now(window.upcast_ref());
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            total == held_total && list_w == held_list && preview_w == held_preview,
            "while Select to preview is showing, rest and scroll leave the split (list {list_w}, preview {preview_w})"
        );
        list.select_row(None::<&gtk::ListBoxRow>);
        crate::test_support::layout_now(window.upcast_ref());
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            total == held_total
                && list_w == held_list
                && preview_w == held_preview
                && !open.is_sensitive()
                && label_texts(&held_preview_side)
                    .iter()
                    .any(|text| text == "Select to preview"),
            "clearing the selection leaves the split (list {list_w}, preview {preview_w})"
        );
        choose(&list, &first);
        crate::test_support::layout_now(window.upcast_ref());
        list.select_row(Some(&second));
        crate::test_support::layout_now(window.upcast_ref());
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            near(list_w, total, 2.0 / 3.0) && near(preview_w, total, 1.0 / 3.0),
            "changing the selection gives the list two thirds (list {list_w}, preview {preview_w})"
        );
        assert!(
            characters.get_visible()
                && metric_visible(row.upcast_ref())
                && kept > 0
                && characters.width().abs_diff(kept) <= 1
                && near(lead.width(), bar.width(), 2.0 / 3.0)
                && open_at_end(&open, &open_side),
            "the wide list brings the columns back at the same width ({kept})"
        );
        choose(&list, &first);
        crate::test_support::layout_now(window.upcast_ref());
        list.emit_move_cursor(gtk::MovementStep::DisplayLines, 1, false, false);
        crate::test_support::layout_now(window.upcast_ref());
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            near(list_w, total, 2.0 / 3.0) && near(preview_w, total, 1.0 / 3.0),
            "the keyboard gives the list two thirds (list {list_w}, preview {preview_w})"
        );
        choose(&list, &first);
        crate::test_support::layout_now(window.upcast_ref());
        let scroll = list
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_then(|widget| widget.downcast::<gtk::ScrolledWindow>().ok())
            .expect("list scroll");
        let adj = scroll.vadjustment();
        adj.set_upper(adj.upper().max(800.0));
        adj.set_page_size(40.0);
        adj.set_value(120.0);
        crate::test_support::layout_now(window.upcast_ref());
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            near(list_w, total, 2.0 / 3.0) && near(preview_w, total, 1.0 / 3.0),
            "scrolling the list gives the list two thirds (list {list_w}, preview {preview_w})"
        );
        let preview_stack =
            repo_named_widget::<gtk::Stack>(&reload, "repo-search-preview").expect("preview");
        let preview_before = preview_stack.width();
        let list_before = list.width();
        super::repo_search_arm_slide(split.upcast_ref(), true);
        assert!(
            preview_before > 1
                && list_before > 1
                && super::repo_search_slide_frame(split.upcast_ref(), 0.5),
            "the slide has a frame"
        );
        assert!(
            preview_stack.width() == preview_before && list.width() == list_before,
            "a slide frame does not reflow the preview or the rows (preview {preview_before} -> {}, list {list_before} -> {})",
            preview_stack.width(),
            list.width()
        );
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            near(list_w, total, 0.5) && near(preview_w, total, 0.5),
            "the halves move during the slide (list {list_w}, preview {preview_w})"
        );
        assert!(
            super::repo_search_slide_frame(split.upcast_ref(), 1.0 / 3.0)
                && preview_stack.width() == preview_before
                && list.width() == list_before,
            "another slide frame still does not reflow"
        );
        assert!(
            super::repo_search_slide_settle(split.upcast_ref()),
            "the slide ends"
        );
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            near(preview_w, total, 2.0 / 3.0)
                && near(list_w, total, 1.0 / 3.0)
                && preview_stack.width() != preview_before
                && list.width() != list_before,
            "the slide lays the halves out once at the end (preview {preview_before} -> {}, list {list_before} -> {})",
            preview_stack.width(),
            list.width()
        );
        super::repo_search_weight(list.upcast_ref(), false);
        crate::test_support::layout_now(window.upcast_ref());
        fn rest_motion(side: &gtk::Widget) -> gtk::EventControllerMotion {
            let model = side.observe_controllers();
            for index in 0..model.n_items() {
                let Some(motion) = model
                    .item(index)
                    .and_downcast::<gtk::EventControllerMotion>()
                else {
                    continue;
                };
                if motion.propagation_phase() == gtk::PropagationPhase::Capture {
                    return motion;
                }
            }
            panic!("rest motion");
        }
        let results_side = split.first_child().expect("results");
        let preview_side = results_side.next_sibling().expect("preview");
        let preview_motion = rest_motion(&preview_side);
        preview_motion.emit_by_name::<()>("enter", &[&1.0f64, &1.0f64]);
        crate::test_support::layout_now(window.upcast_ref());
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            near(list_w, total, 2.0 / 3.0) && near(preview_w, total, 1.0 / 3.0),
            "the rest does not move the divider early (list {list_w}, preview {preview_w})"
        );
        assert!(
            super::repo_search_finish_rest(split.upcast_ref()),
            "resting on the preview is one wait"
        );
        crate::test_support::layout_now(window.upcast_ref());
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            near(list_w, total, 2.0 / 3.0) && near(preview_w, total, 1.0 / 3.0),
            "while Select to preview is showing, the rest timer leaves the split (list {list_w}, preview {preview_w})"
        );
        std::fs::write(work.join("a.txt"), "hello search\n").expect("a.txt");
        list.select_row(Some(&second));
        choose(&list, &first);
        wait_until(|| {
            find_named_widget::<gtk::Stack>(split.upcast_ref(), "repo-search-preview")
                .is_some_and(|stack| stack.visible_child_name().as_deref() == Some("text"))
        });
        crate::test_support::layout_now(window.upcast_ref());
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            near(preview_w, total, 2.0 / 3.0) && near(list_w, total, 1.0 / 3.0),
            "choosing the file gives the preview two thirds (list {list_w}, preview {preview_w})"
        );
        fn emit_motion(side: &gtk::Widget, x: f64, y: f64) {
            rest_motion(side).emit_by_name::<()>("motion", &[&x, &y]);
        }
        emit_motion(&results_side, 12.0, 9.0);
        let _ = super::repo_search_finish_rest(split.upcast_ref());
        emit_motion(&results_side, 12.0, 9.0);
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            !super::repo_search_finish_rest(split.upcast_ref())
                && near(preview_w, total, 2.0 / 3.0)
                && near(list_w, total, 1.0 / 3.0),
            "a motion whose screen position is unchanged leaves the split (list {list_w}, preview {preview_w})"
        );
        adj.set_upper(adj.upper().max(800.0));
        adj.set_page_size(40.0);
        adj.set_value(160.0);
        crate::test_support::layout_now(window.upcast_ref());
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            near(preview_w, total, 2.0 / 3.0) && near(list_w, total, 1.0 / 3.0),
            "the selection's own scroll-into-view leaves the share (list {list_w}, preview {preview_w})"
        );
        emit_motion(&results_side, 48.0, 18.0);
        assert!(
            super::repo_search_finish_rest(split.upcast_ref()),
            "a real move during the hold is one wait"
        );
        crate::test_support::layout_now(window.upcast_ref());
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            near(preview_w, total, 2.0 / 3.0) && near(list_w, total, 1.0 / 3.0),
            "for the 2 second hold after a selection, finishing the rest timer leaves the share (list {list_w}, preview {preview_w})"
        );
        assert!(
            super::repo_search_finish_hold(split.upcast_ref()),
            "the selection hold ends"
        );
        assert!(
            super::repo_search_finish_rest(split.upcast_ref()),
            "when the hold has ended and the pointer has moved, the rest timer can change the share"
        );
        crate::test_support::layout_now(window.upcast_ref());
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            near(list_w, total, 2.0 / 3.0)
                && near(preview_w, total, 1.0 / 3.0)
                && characters.get_visible(),
            "when the hold has ended and the pointer has moved, the rest timer can change the share (list {list_w}, preview {preview_w})"
        );
        adj.set_upper(adj.upper().max(800.0));
        adj.set_page_size(40.0);
        adj.set_value(200.0);
        crate::test_support::layout_now(window.upcast_ref());
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            near(list_w, total, 2.0 / 3.0) && near(preview_w, total, 1.0 / 3.0),
            "scrolling the list after a rest gives the list two thirds (list {list_w}, preview {preview_w})"
        );
        preview_motion.emit_by_name::<()>("enter", &[&1.0f64, &1.0f64]);
        preview_motion.emit_by_name::<()>("leave", &[]);
        assert!(
            !super::repo_search_finish_rest(split.upcast_ref()),
            "leaving the preview cancels the wait"
        );
        let preview_stack =
            repo_named_widget::<gtk::Stack>(&reload, "repo-search-preview").expect("preview");
        let preview_scroll = preview_stack
            .child_by_name("text")
            .and_then(|child| child.downcast::<gtk::ScrolledWindow>().ok())
            .expect("preview scroll");
        let preview_adj = preview_scroll.vadjustment();
        preview_adj.set_upper(preview_adj.upper().max(800.0));
        preview_adj.set_page_size(40.0);
        preview_adj.set_value(80.0);
        crate::test_support::layout_now(window.upcast_ref());
        let (total, list_w, preview_w) = sides(&split);
        assert!(
            near(preview_w, total, 2.0 / 3.0)
                && near(list_w, total, 1.0 / 3.0)
                && near(lead.width(), bar.width(), 1.0 / 3.0),
            "a later scroll still uses its current widen (list {list_w}, preview {preview_w})"
        );
        let wide_column = pt_px(split.upcast_ref(), 79 * 11);
        let window_px = wide_column + (1120 - narrow);
        window.allocate(window_px, 640, -1, None);
        let (wide, list_w, preview_w) = sides(&split);
        assert!(
            wide >= even_px
                && (wide / rem).abs_diff(79) <= 2
                && near(list_w, wide, 0.5)
                && near(preview_w, wide, 0.5)
                && near(lead.width(), bar.width(), 0.5)
                && characters.get_visible(),
            "a search column of about 79rem keeps an even half ({wide}px, list {list_w}, preview {preview_w})"
        );
        choose(&list, &second);
        window.allocate(window_px, 640, -1, None);
        let (wide, list_w, preview_w) = sides(&split);
        assert!(
            near(list_w, wide, 0.5) && near(preview_w, wide, 0.5),
            "the even half does not move when a row is chosen (list {list_w}, preview {preview_w})"
        );
        let leave = crate::pane::TOOLS_WIDE_LEAVE_PX;
        split.allocate(even_px - leave, 480, -1, None);
        let (band, list_w, preview_w) = sides(&split);
        assert!(
            near(list_w, band, 0.5) && near(preview_w, band, 0.5),
            "the 48px leave band keeps the even half (list {list_w}, preview {preview_w})"
        );
        split.allocate(even_px - leave - 1, 480, -1, None);
        let (below, list_w, preview_w) = sides(&split);
        assert!(
            near(preview_w, below, 2.0 / 3.0) && near(list_w, below, 1.0 / 3.0),
            "below the leave band the chosen side takes two thirds (list {list_w}, preview {preview_w})"
        );
    }

    #[test]
    fn repository_search_split_uses_the_leave_band() {
        let even_px = 1144;
        let leave = crate::pane::TOOLS_WIDE_LEAVE_PX;
        assert!(!super::repo_search_split_even(even_px - 1, even_px, false));
        assert!(super::repo_search_split_even(even_px, even_px, false));
        assert!(super::repo_search_split_even(
            even_px - leave,
            even_px,
            true
        ));
        assert!(!super::repo_search_split_even(
            even_px - leave - 1,
            even_px,
            true
        ));
        assert!(!super::repo_search_split_even(0, even_px, true));
        assert_eq!(super::repo_search_list_share(true, true), 0.5);
        assert_eq!(super::repo_search_list_share(false, false), 2.0 / 3.0);
        assert_eq!(super::repo_search_list_share(false, true), 1.0 / 3.0);
        assert_eq!(super::REPO_SEARCH_REST_MS, 100);
        assert_eq!(super::REPO_SEARCH_REST_HOLD_MS, 2_000);
        assert!(!super::repo_search_figures_shown(false, true));
        assert!(super::repo_search_figures_shown(false, false));
        assert!(super::repo_search_figures_shown(true, true));
        assert!(!super::repo_search_split_slides(
            false,
            true,
            2.0 / 3.0,
            0.5
        ));
        assert!(!super::repo_search_split_slides(
            true,
            false,
            0.5,
            2.0 / 3.0
        ));
        assert!(!super::repo_search_split_slides(true, true, 0.5, 0.5));
        assert!(super::repo_search_split_slides(
            false,
            false,
            2.0 / 3.0,
            1.0 / 3.0
        ));
        assert!(!super::repo_search_split_slides(
            false,
            false,
            2.0 / 3.0,
            2.0 / 3.0
        ));
    }

    #[gtk::test]
    fn repository_search_previews_the_selected_file() {
        const PNG_1X1: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
            0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0xC9, 0xFE, 0x92,
            0xEF, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        fn preview_stack(right: &gtk::Widget) -> Option<gtk::Stack> {
            find_named_widget::<gtk::Stack>(right, "repo-search-preview")
        }
        fn text_view_body(widget: &gtk::Widget) -> Option<(gtk::TextView, String)> {
            if let Some(view) = widget.downcast_ref::<gtk::TextView>() {
                let buffer = view.buffer();
                let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
                return Some((view.clone(), text.to_string()));
            }
            let mut next = widget.first_child();
            while let Some(child) = next {
                if let Some(found) = text_view_body(&child) {
                    return Some(found);
                }
                next = child.next_sibling();
            }
            None
        }
        fn label_markups(widget: &gtk::Widget) -> Vec<String> {
            let mut out = Vec::new();
            if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                out.push(label.label().to_string());
            }
            let mut next = widget.first_child();
            while let Some(child) = next {
                out.extend(label_markups(&child));
                next = child.next_sibling();
            }
            out
        }
        fn shown_label(widget: &gtk::Widget) -> Option<String> {
            if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                if label.get_visible() {
                    return Some(label.text().to_string());
                }
            }
            let mut next = widget.first_child();
            while let Some(child) = next {
                if let Some(found) = shown_label(&child) {
                    return Some(found);
                }
                next = child.next_sibling();
            }
            None
        }

        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        let long = "x".repeat(121);
        let wide = format!("{}TAIL", "y".repeat(4_000));
        let pad = "p".repeat(REPO_SEARCH_PREVIEW_SPAN);
        let pads = std::iter::repeat_n(pad.as_str(), 520)
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(
            work.join("note.txt"),
            format!("hello search catalog.\n\n{long}\n{wide}\n{pads}\n"),
        )
        .expect("note");
        let md_tail = format!("{}TAIL", "z".repeat(600));
        std::fs::write(
            work.join("readme.md"),
            format!("# Hello preview\n\n[catalog](onlysecret)\n\n{md_tail}\n"),
        )
        .expect("readme");
        std::fs::write(work.join("blob.bin"), [0u8]).expect("blob");
        std::fs::write(work.join("pic.png"), PNG_1X1).expect("png");
        let mut index = repo.index().expect("index");
        index
            .add_path(std::path::Path::new("note.txt"))
            .expect("add note");
        index
            .add_path(std::path::Path::new("blob.bin"))
            .expect("add blob");
        index
            .add_path(std::path::Path::new("pic.png"))
            .expect("add pic");
        index.write().expect("index write");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = git2::Signature::now("Tester", "tester@example.com").expect("sig");
        let parent = repo.head().expect("head").peel_to_commit().expect("parent");
        repo.commit(Some("HEAD"), &sig, &sig, "preview files", &tree, &[&parent])
            .expect("commit");
        drop(tree);
        drop(parent);
        drop(repo);
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        deselect_tree_editor(&reload);
        assert!(reload.editor.current_rel().is_none());
        reload.changes.repo_tree_sync.set_active(true);
        settle_repo_search_idle();
        stop_repo_census(&reload);
        let mut tally = workdir::tally_repository(&work).expect("census");
        if !tally.rows.iter().any(|row| row.path == "blob.bin") {
            tally.rows.push(workdir::RepoFileRow {
                path: "blob.bin".to_string(),
                bytes: 1,
                lines: 0,
                characters: 0,
                longest_line: 1,
                tracked: true,
                text: false,
                modified: 0,
            });
        }
        if !tally.rows.iter().any(|row| row.path == "pic.png") {
            tally.rows.push(workdir::RepoFileRow {
                path: "pic.png".to_string(),
                bytes: PNG_1X1.len() as u64,
                lines: 0,
                characters: 0,
                longest_line: 1,
                tracked: true,
                text: false,
                modified: 0,
            });
        }
        for row in &mut tally.rows {
            if row.path == "blob.bin" || row.path == "pic.png" {
                row.longest_line = 1;
            }
        }
        reload.changes.repo_find_longest.set(0);
        reload.changes.repo_find_lines.set(0);
        let opened = reload.opened_repo.borrow().clone().expect("repo");
        let gen = reload.changes.repo_tally_gen.get();
        apply_repo_tally(&reload, gen, &opened, tally);
        settle_repo_search_idle();
        let host = reload.editor.repo_search_host();
        let right = {
            fn find_half_split(widget: &gtk::Widget) -> Option<gtk::Widget> {
                if widget
                    .layout_manager()
                    .and_then(|manager| manager.downcast::<RepoSearchSplitLayout>().ok())
                    .is_some()
                {
                    return Some(widget.clone());
                }
                let mut next = widget.first_child();
                while let Some(child) = next {
                    if let Some(found) = find_half_split(&child) {
                        return Some(found);
                    }
                    next = child.next_sibling();
                }
                None
            }
            let split = find_half_split(host.upcast_ref()).expect("search split");
            let left = split.first_child().expect("left");
            left.next_sibling().expect("right")
        };
        let list = repo_named_widget::<gtk::ListBox>(&reload, "repo-search-list")
            .expect("repo-search-list");
        let note = repo_find_list_row(&reload, "note.txt");
        fn row_type_icon(row: &gtk::ListBoxRow) -> Option<gtk::Image> {
            let cell = row.child()?.first_child()?;
            fn walk(widget: &gtk::Widget) -> Option<gtk::Image> {
                if let Some(image) = widget.downcast_ref::<gtk::Image>() {
                    return Some(image.clone());
                }
                let mut next = widget.first_child();
                while let Some(child) = next {
                    if let Some(found) = walk(&child) {
                        return Some(found);
                    }
                    next = child.next_sibling();
                }
                None
            }
            walk(&cell)
        }
        fn same_type_icon(row: &gtk::ListBoxRow, path: &str) -> bool {
            let Some(icon) = row_type_icon(row) else {
                return false;
            };
            let want = super::tree_sized_icon(file_mime_icon(path));
            icon.pixel_size() == want.pixel_size()
                && icon.pixel_size() == 16
                && icon
                    .gicon()
                    .is_some_and(|got| got.equal(want.gicon().as_ref()))
        }
        assert!(
            same_type_icon(&note, "note.txt"),
            "a result row shows the same icon as the Files row for that path"
        );
        let picture = repo_find_list_row(&reload, "pic.png");
        let rewritten = workdir::RepoFileRow {
            path: "note.txt".to_string(),
            bytes: 1,
            lines: 1,
            characters: 1,
            longest_line: 1,
            tracked: true,
            text: true,
            modified: 0,
        };
        super::write_repo_find_row(&picture, &rewritten, &super::repo_find_query(&reload));
        assert!(
            same_type_icon(&picture, "note.txt") && picture.widget_name() == "note.txt",
            "a rewritten row keeps the Files icon for its new path"
        );
        let picture_back = workdir::RepoFileRow {
            path: "pic.png".to_string(),
            bytes: PNG_1X1.len() as u64,
            lines: 0,
            characters: 0,
            longest_line: 1,
            tracked: true,
            text: false,
            modified: 0,
        };
        super::write_repo_find_row(&picture, &picture_back, &super::repo_find_query(&reload));
        list.select_row(Some(&note));
        settle_repo_search_idle();
        let early = text_view_body(&right);
        assert!(
            early
                .as_ref()
                .is_some_and(|(view, text)| view.wrap_mode() == gtk::WrapMode::None
                    && !text.contains("hello search"))
                && label_texts(&right)
                    .iter()
                    .any(|text| text == "Select to preview"),
            "the preview waits off the main loop and does not wrap"
        );
        let stack_widget = preview_stack(&right).expect("repo-search-preview");
        assert!(
            stack_widget
                .parent()
                .is_some_and(|parent| parent.downcast_ref::<gtk::ScrolledWindow>().is_none()),
            "the preview uses one scroller"
        );
        wait_until(|| {
            text_view_body(&right).is_some_and(|(_, text)| text.contains("hello search"))
        });
        let stack = preview_stack(&right);
        let body = text_view_body(&right);
        let read_only = body.as_ref().is_some_and(|(view, text)| {
            !view.is_editable()
                && !view.is_cursor_visible()
                && view.wrap_mode() == gtk::WrapMode::None
                && text.contains("hello search")
                && text.contains(&long)
                && view
                    .parent()
                    .is_some_and(|parent| parent.downcast_ref::<gtk::ScrolledWindow>().is_some())
                && view.parent().is_some_and(|parent| {
                    parent
                        .parent()
                        .is_some_and(|above| above.downcast_ref::<gtk::ScrolledWindow>().is_none())
                })
        });
        let editor = reload.editor.view.buffer();
        let editor_text = editor.text(&editor.start_iter(), &editor.end_iter(), false);
        assert!(
            read_only
                && !editor_text.contains("hello search")
                && stack
                    .as_ref()
                    .is_some_and(|stack| stack.visible_child_name().as_deref() == Some("text"))
                && reload.editor.preview_page_name().as_deref() == Some("search")
                && reload.editor.current_rel().is_none(),
            "the text row is read only"
        );
        let source_view = body
            .as_ref()
            .and_then(|(view, _)| view.clone().downcast::<sourceview5::View>().ok())
            .expect("source preview");
        assert!(
            source_view.shows_line_numbers(),
            "with line numbers on, the source preview shows them"
        );
        assert!(
            !reload.editor.view.shows_line_numbers(),
            "the Files editor view still does not turn its own line numbers on"
        );
        let line_settings = reload.settings.clone().expect("settings");
        crate::settings::set_show_line_numbers(&line_settings, false).expect("hide line numbers");
        assert!(
            !source_view.shows_line_numbers() && !reload.editor.view.shows_line_numbers(),
            "with the preference off, the source preview hides line numbers"
        );
        crate::settings::set_show_line_numbers(&line_settings, true).expect("show line numbers");
        assert!(
            source_view.shows_line_numbers(),
            "turning line numbers on shows them in the source preview"
        );
        let shown_top = body
            .as_ref()
            .map(|(_, text)| text.clone())
            .unwrap_or_default();
        let deep = repo_named_widget::<gtk::Entry>(&reload, "repo-search-deep").expect("deep");
        deep.set_text("Cat .");
        assert_eq!(
            deep.icon_name(gtk::EntryIconPosition::Secondary).as_deref(),
            Some("edit-clear-all-symbolic"),
            "Deep search shows Clear while it has text"
        );
        assert_eq!(
            deep.icon_tooltip_text(gtk::EntryIconPosition::Secondary)
                .as_deref(),
            Some("Clear")
        );
        let term_marks = super::repo_search_term_matches();
        assert!(
            super::repo_search_term_highlight_on()
                && term_marks
                    .iter()
                    .any(|mark| mark.eq_ignore_ascii_case("cat"))
                && term_marks.iter().any(|mark| mark == ".")
                && shown_top.starts_with("hello search"),
            "the source preview highlights the words from the top of the file ({term_marks:?})"
        );
        deep.set_text("");
        assert!(
            !super::repo_search_term_highlight_on()
                && shown_top.starts_with("hello search")
                && deep.icon_name(gtk::EntryIconPosition::Secondary).is_none(),
            "clearing the words turns the highlight off and hides Clear"
        );
        deep.set_text("Cat .");
        deep.emit_by_name::<()>("icon-press", &[&gtk::EntryIconPosition::Secondary]);
        assert!(
            deep.text().is_empty()
                && deep.icon_name(gtk::EntryIconPosition::Secondary).is_none()
                && !super::repo_search_term_highlight_on(),
            "pressing the clear icon empties the field and shows no icon"
        );
        reload
            .changes
            .repo_find_type_gen
            .set(reload.changes.repo_find_type_gen.get().wrapping_add(1));
        let source = body
            .as_ref()
            .and_then(|(view, _)| view.clone().downcast::<sourceview5::View>().ok());
        let language_matches = source.as_ref().is_some_and(|view| {
            use sourceview5::prelude::BufferExt;
            let Some(buf) = view.buffer().downcast::<sourceview5::Buffer>().ok() else {
                return false;
            };
            let guessed = sourceview5::LanguageManager::default()
                .guess_language(Some(std::path::Path::new("note.txt")), None);
            let same_language = buf.language().as_ref().map(|lang| lang.id())
                == guessed.as_ref().map(|lang| lang.id());
            let editor_buf = reload
                .editor
                .view
                .buffer()
                .downcast::<sourceview5::Buffer>()
                .expect("editor buffer");
            let same_scheme = buf.style_scheme().as_ref().map(|scheme| scheme.id())
                == editor_buf.style_scheme().as_ref().map(|scheme| scheme.id());
            same_language && same_scheme
        });
        assert!(
            language_matches,
            "a source result uses the application source view"
        );
        let inset = body.as_ref().expect("preview text").0.clone();
        assert!(
            inset.left_margin() == 8
                && inset.right_margin() == 8
                && inset.top_margin() == 8
                && inset.bottom_margin() == 8,
            "source text has the Files 8px inset"
        );
        let shown = body
            .as_ref()
            .map(|(_, text)| text.clone())
            .unwrap_or_default();
        assert!(
            shown
                .lines()
                .all(|line| line.chars().count() <= REPO_SEARCH_PREVIEW_SPAN)
                && !shown.contains("TAIL"),
            "the preview does not shape the whole unwrapped line"
        );
        let view = body.as_ref().expect("preview text").0.clone();
        let scroll = view
            .parent()
            .and_then(|parent| parent.downcast::<gtk::ScrolledWindow>().ok())
            .expect("text scroller");
        let adj = scroll.hadjustment();
        let longest_chars = 4_004i32;
        let advance = (view.width_request() / longest_chars).max(1);
        let width_now = scroll.width();
        let view_px = if width_now > 1 {
            width_now
        } else {
            advance.saturating_mul(160)
        };
        let view_chars = (view_px / advance).max(1) as usize;
        assert!(
            view_chars + 4 <= REPO_SEARCH_PREVIEW_SPAN,
            "the nudge stays inside the current window"
        );
        let margin = view.left_margin();
        adj.set_value(f64::from(advance.saturating_mul(4)));
        let nudged = text_view_body(&right)
            .map(|(_, text)| text)
            .unwrap_or_default();
        assert!(
            nudged == shown && view.left_margin() == margin,
            "a horizontal move inside the current window leaves the buffer text and the left margin"
        );
        let source_buf = view
            .buffer()
            .downcast::<sourceview5::Buffer>()
            .expect("source buffer");
        let mut blank = source_buf.iter_at_line(1).expect("blank line");
        let stayed = source_buf.create_child_anchor(&mut blank);
        adj.set_upper(f64::from(view.width_request().max(1)));
        adj.set_page_size(1.0);
        adj.set_value(f64::from(view.width_request().saturating_sub(1).max(0)));
        let scrolled = text_view_body(&right)
            .map(|(_, text)| text)
            .unwrap_or_default();
        assert!(
            scrolled.contains("TAIL")
                && scrolled
                    .lines()
                    .all(|line| line.chars().count() <= REPO_SEARCH_PREVIEW_SPAN)
                && view.width_request() > REPO_SEARCH_PREVIEW_SPAN as i32
                && !editor_text.contains("TAIL")
                && view.left_margin() > 8
                && view.right_margin() == 8
                && view.top_margin() == 8
                && view.bottom_margin() == 8,
            "the long line stays unwrapped and scrolls into view"
        );
        assert!(
            !stayed.is_deleted() && source_buf.iter_at_child_anchor(&stayed).line() == 1,
            "a window move leaves an unchanged line in place"
        );
        assert!(
            !source_buf.is_highlight_syntax(),
            "a file past the editor limit stays plain"
        );
        let picture = repo_find_list_row(&reload, "pic.png");
        list.select_row(Some(&picture));
        wait_until(|| {
            preview_stack(&right)
                .is_some_and(|stack| stack.visible_child_name().as_deref() == Some("media"))
        });
        let stack = preview_stack(&right);
        assert!(
            stack
                .as_ref()
                .is_some_and(|stack| stack.visible_child_name().as_deref() == Some("media"))
                && reload.editor.preview_page_name().as_deref() == Some("search")
                && reload.editor.current_rel().is_none(),
            "the picture uses the search media view"
        );
        let blob = repo_find_list_row(&reload, "blob.bin");
        list.select_row(Some(&blob));
        wait_until(|| {
            preview_stack(&right)
                .is_some_and(|stack| stack.visible_child_name().as_deref() == Some("fallback"))
        });
        let stack = preview_stack(&right).expect("repo-search-preview");
        let page = stack.visible_child().expect("binary page");
        assert!(
            stack.visible_child_name().as_deref() == Some("fallback")
                && shown_label(page.upcast_ref()).as_deref()
                    == Some("blob.bin is binary and is not shown as text.")
                && reload.editor.preview_page_name().as_deref() == Some("search")
                && reload.editor.current_rel().is_none(),
            "the binary row uses the fallback sentence"
        );
        let readme = repo_find_list_row(&reload, "readme.md");
        list.select_row(Some(&readme));
        fn has_class(widget: &gtk::Widget, class: &str) -> bool {
            if widget.has_css_class(class) {
                return true;
            }
            let mut next = widget.first_child();
            while let Some(child) = next {
                if has_class(&child, class) {
                    return true;
                }
                next = child.next_sibling();
            }
            false
        }
        fn under_named(widget: &gtk::Widget, name: &str) -> bool {
            let mut current = Some(widget.clone());
            while let Some(node) = current {
                if node.widget_name() == name {
                    return true;
                }
                current = node.parent();
            }
            false
        }
        wait_until(|| {
            preview_stack(&right)
                .is_some_and(|stack| stack.visible_child_name().as_deref() == Some("markdown"))
                && has_class(&right, "repo-md-h1")
                && label_texts(&right).iter().any(|text| text.contains("TAIL"))
        });
        let editor = reload.editor.view.buffer();
        let editor_text = editor.text(&editor.start_iter(), &editor.end_iter(), false);
        let heading = {
            fn find_class<'a>(widget: &'a gtk::Widget, class: &str) -> Option<gtk::Widget> {
                if widget.has_css_class(class) {
                    return Some(widget.clone());
                }
                let mut next = widget.first_child();
                while let Some(child) = next {
                    if let Some(found) = find_class(&child, class) {
                        return Some(found);
                    }
                    next = child.next_sibling();
                }
                None
            }
            find_class(&right, "repo-md-h1")
        };
        assert!(
            preview_stack(&right)
                .is_some_and(|stack| stack.visible_child_name().as_deref() == Some("markdown"))
                && heading
                    .as_ref()
                    .is_some_and(|widget| under_named(widget, "repo-search-md"))
                && label_texts(&right).iter().any(|text| text.contains("TAIL"))
                && !editor_text.contains("TAIL")
                && !editor_text.contains("Hello preview")
                && reload.editor.current_rel().is_none()
                && reload.editor.preview_page_name().as_deref() == Some("search"),
            "a markdown result renders as the application preview"
        );
        let deep = repo_named_widget::<gtk::Entry>(&reload, "repo-search-deep").expect("deep");
        deep.set_text("catalog onlysecret");
        let search_markup = label_markups(&right).join("\n");
        let manager = sourceview5::StyleSchemeManager::default();
        let light = manager.scheme("Adwaita").expect("Adwaita");
        let light_buf = sourceview5::Buffer::builder().build();
        light_buf.set_style_scheme(Some(&light));
        let light_paint = super::markdown_search_paint(&light_buf).expect("light search paint");
        assert_eq!(
            light_paint.background, "#f8e45c",
            "the light search-match color used in the markdown span is #f8e45c ({})",
            light_paint.foreground
        );
        let scheme_buf = sourceview5::Buffer::builder().build();
        if let Some(scheme) = reload
            .editor
            .view
            .buffer()
            .downcast::<sourceview5::Buffer>()
            .ok()
            .and_then(|buffer| buffer.style_scheme())
        {
            scheme_buf.set_style_scheme(Some(&scheme));
        }
        let live_paint = super::markdown_search_paint(&scheme_buf);
        assert!(
            search_markup.contains("<span background=")
                && search_markup.contains("foreground=")
                && !search_markup.contains("background=\"#f6d32d\"")
                && live_paint.as_ref().is_some_and(|paint| {
                    search_markup.contains(&format!("background=\"{}\"", paint.background))
                        && search_markup.contains(&format!("foreground=\"{}\"", paint.foreground))
                })
                && search_markup.contains(">catalog</span>")
                && search_markup.contains("onlysecret")
                && !search_markup.contains(">onlysecret</span>"),
            "the span sets that background and the search-match foreground: {search_markup}"
        );
        deep.set_text("");
        reload
            .changes
            .repo_find_type_gen
            .set(reload.changes.repo_find_type_gen.get().wrapping_add(1));
        let token = repo_search_preview_token().expect("preview token");
        deliver_repo_search_preview(
            token,
            0,
            "note.txt".to_string(),
            RepoSearchPrepared::Source(Arc::new(index_repo_search_source("STALE PREVIEW\n"))),
        );
        assert!(
            preview_stack(&right)
                .is_some_and(|stack| { stack.visible_child_name().as_deref() == Some("markdown") })
                && !label_texts(&right)
                    .iter()
                    .any(|text| text.contains("STALE PREVIEW")),
            "an older preview generation stays on the newer file"
        );
    }

    #[gtk::test]
    fn repository_search_keeps_the_selected_row() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        reload.opened_repo.replace(Some(tmp.path().to_path_buf()));
        reload.changes.repo_tree_sync.set_active(true);
        settle_repo_search_idle();
        stop_repo_census(&reload);
        let rows: Vec<workdir::RepoFileRow> = (0..80)
            .map(|index| workdir::RepoFileRow {
                path: format!("f{index:02}"),
                bytes: 200,
                lines: 1,
                characters: 200,
                longest_line: 200,
                tracked: true,
                text: true,
                modified: 0,
            })
            .collect();
        let opened = reload.opened_repo.borrow().clone().expect("repo");
        let gen = reload.changes.repo_tally_gen.get();
        apply_repo_tally(
            &reload,
            gen,
            &opened,
            workdir::RepoTally {
                rows,
                ..workdir::RepoTally::default()
            },
        );
        let list = repo_named_widget::<gtk::ListBox>(&reload, "repo-search-list")
            .expect("repo-search-list");
        let open = repo_named_widget::<gtk::Button>(&reload, "repo-search-open-row")
            .expect("repo-search-open-row");
        let host = reload.editor.repo_search_host().upcast::<gtk::Widget>();
        let first = repo_find_list_row(&reload, "f00");
        list.select_row(Some(&first));
        wait_until(|| {
            label_texts(&host)
                .iter()
                .any(|text| text == "f00 could not be read.")
        });
        assert!(
            open.is_sensitive()
                && label_texts(&host)
                    .iter()
                    .any(|text| text == "f00 could not be read."),
            "the selected row previews"
        );
        paint_repo_find_window(&reload, 70, false);
        assert!(
            list.selected_row().is_none()
                && open.is_sensitive()
                && label_texts(&host)
                    .iter()
                    .any(|text| text == "f00 could not be read."),
            "scrolling off the slice keeps the preview"
        );
        paint_repo_find_window(&reload, 0, false);
        assert_eq!(
            list.selected_row().map(|row| row.widget_name().to_string()),
            Some("f00".to_string()),
            "scrolling back selects the same path"
        );
        assert!(open.is_sensitive());
        reload.content_host.set_visible_child_name("editor");
        let window = app_window(&reload);
        window.set_default_size(1200, 800);
        crate::test_support::layout_now(window.upcast_ref());
        if host.width() <= 1 {
            host.allocate(1200, 700, -1, None);
        }
        let (list_before, preview_before) = {
            fn find_split(widget: &gtk::Widget) -> Option<gtk::Widget> {
                if widget
                    .layout_manager()
                    .and_then(|manager| manager.downcast::<RepoSearchSplitLayout>().ok())
                    .is_some()
                {
                    return Some(widget.clone());
                }
                let mut next = widget.first_child();
                while let Some(child) = next {
                    if let Some(found) = find_split(&child) {
                        return Some(found);
                    }
                    next = child.next_sibling();
                }
                None
            }
            let split = find_split(&host).expect("search split");
            let left = split.first_child().expect("results");
            let right = left.next_sibling().expect("preview");
            (left.width(), right.width())
        };
        assert!(
            list_before > 1 && preview_before > 1,
            "the split is on screen (list {list_before}, preview {preview_before})"
        );
        fn search_keys(host: &gtk::Widget) -> gtk::EventControllerKey {
            let model = host.observe_controllers();
            for index in 0..model.n_items() {
                if let Some(keys) = model.item(index).and_downcast::<gtk::EventControllerKey>() {
                    return keys;
                }
            }
            panic!("search keys");
        }
        fn press_escape(host: &gtk::Widget) {
            let _ = search_keys(host).emit_by_name::<bool>(
                "key-pressed",
                &[
                    &gtk::gdk::Key::Escape,
                    &0u32,
                    &gtk::gdk::ModifierType::empty(),
                ],
            );
        }
        fn press_selected_row(list: &gtk::ListBox) {
            let model = list.observe_controllers();
            let mut found = false;
            for index in 0..model.n_items() {
                let Some(gesture) = model.item(index).and_downcast::<gtk::GestureClick>() else {
                    continue;
                };
                if gesture.propagation_phase() != gtk::PropagationPhase::Capture {
                    continue;
                }
                gesture.emit_by_name::<()>("pressed", &[&1i32, &1.0f64, &1.0f64]);
                found = true;
                break;
            }
            assert!(found, "a row choice is a pointer press");
        }
        fn find_split(widget: &gtk::Widget) -> Option<gtk::Widget> {
            if widget
                .layout_manager()
                .and_then(|manager| manager.downcast::<RepoSearchSplitLayout>().ok())
                .is_some()
            {
                return Some(widget.clone());
            }
            let mut next = widget.first_child();
            while let Some(child) = next {
                if let Some(found) = find_split(&child) {
                    return Some(found);
                }
                next = child.next_sibling();
            }
            None
        }
        fn split_widths(split: &gtk::Widget) -> (i32, i32) {
            let left = split.first_child().expect("results");
            let right = left.next_sibling().expect("preview");
            (left.width(), right.width())
        }
        fn focus_is_list(host: &gtk::Widget, list: &gtk::ListBox) -> bool {
            let Some(root) = host.root() else {
                return false;
            };
            let Some(focus) = gtk::prelude::RootExt::focus(&root) else {
                return false;
            };
            let mut current = Some(focus);
            while let Some(node) = current {
                if node == list.clone().upcast::<gtk::Widget>() {
                    return true;
                }
                current = node.parent();
            }
            false
        }
        activate_test_window(window.upcast_ref());
        let chosen = repo_find_list_row(&reload, "f00");
        list.unselect_all();
        press_selected_row(&list);
        list.select_row(Some(&chosen));
        let split = find_split(&host).expect("search split");
        let even_px = super::repo_search_even_px(&split);
        let compact = even_px - crate::pane::TOOLS_WIDE_LEAVE_PX - 1;
        split.allocate(compact, 480, -1, None);
        let (chosen_list, chosen_preview) = split_widths(&split);
        assert!(
            chosen_preview > chosen_list && chosen_list > 1,
            "a chosen row keeps the preview wide in the compact split (list {chosen_list}, preview {chosen_preview})"
        );
        press_escape(&host);
        let listed = crate::test_support::try_pump_until_for(1_000, || {
            let (list_w, preview_w) = split_widths(&split);
            list_w > preview_w && focus_is_list(&host, &list)
        });
        let (list_after, preview_after) = split_widths(&split);
        assert!(
            listed
                && list.selected_row().is_none()
                && !open.is_sensitive()
                && label_texts(&host)
                    .iter()
                    .any(|text| text == "Select to preview")
                && reload.editor.repo_search_showing()
                && focus_is_list(&host, &list)
                && list_after > preview_after,
            "Escape with a selected row shows Select to preview, focuses the list, and makes it wide (list {list_after}, preview {preview_after})"
        );
        split.allocate(even_px, 480, -1, None);
        let (even_list, even_preview) = split_widths(&split);
        assert!(
            (even_list - even_preview).abs() <= 1 && reload.editor.repo_search_showing(),
            "the halves stay even at 78rem and above (list {even_list}, preview {even_preview})"
        );
        split.allocate(compact, 480, -1, None);
        let (shrunk_list, shrunk_preview) = split_widths(&split);
        assert!(
            shrunk_list > shrunk_preview,
            "a later shrink keeps the list wide (list {shrunk_list}, preview {shrunk_preview})"
        );
        activate_test_window(window.upcast_ref());
        let kept = repo_find_list_row(&reload, "f00");
        list.select_row(Some(&kept));
        reload.changes.tree_filter.set_text("f0");
        assert!(
            reload.changes.tree_filter.grab_focus(),
            "Filter files takes focus"
        );
        press_escape(&host);
        assert_eq!(
            list.selected_row()
                .map(|row| row.widget_name().to_string())
                .as_deref(),
            Some("f00"),
            "Escape in Filter files does not clear the row"
        );
        assert_eq!(reload.changes.tree_filter.text().as_str(), "f0");
        reload.changes.tree_filter.set_text("");
        let shown = repo_find_list_row(&reload, "f00");
        list.unselect_all();
        press_selected_row(&list);
        list.select_row(Some(&shown));
        split.allocate(compact, 480, -1, None);
        let (before_click_list, before_click_preview) = split_widths(&split);
        assert!(
            before_click_preview > before_click_list,
            "the row click leaves the preview wide before the second click (list {before_click_list}, preview {before_click_preview})"
        );
        let (_, natural, _, _) = list.measure(gtk::Orientation::Vertical, 400);
        list.allocate(400, natural.max(1), -1, None);
        assert_eq!(
            list.row_at_y(1)
                .map(|row| row.widget_name().to_string())
                .as_deref(),
            Some("f00"),
            "the click lands on the selected row"
        );
        press_selected_row(&list);
        assert!(
            list.selected_row().is_some(),
            "a second click waits before it clears the row"
        );
        let limit = gtk::Settings::default()
            .map(|settings| settings.gtk_double_click_time())
            .unwrap_or(400);
        let limit = u64::try_from(limit).unwrap_or(400);
        let cleared = crate::test_support::try_pump_until_for(limit.saturating_add(250), || {
            let (list_w, preview_w) = split_widths(&split);
            list.selected_row().is_none() && list_w > preview_w && focus_is_list(&host, &list)
        });
        let (list_click, preview_click) = split_widths(&split);
        assert!(
            cleared
                && !open.is_sensitive()
                && label_texts(&host)
                    .iter()
                    .any(|text| text == "Select to preview")
                && reload.editor.repo_search_showing()
                && reload.editor.current_rel().is_none()
                && focus_is_list(&host, &list)
                && list_click > preview_click,
            "a second click focuses the list and leaves the search open (list {list_click}, preview {preview_click})"
        );
        let shown = repo_find_list_row(&reload, "f00");
        list.select_row(Some(&shown));
        reload.changes.tree_filter.set_text("f0");
        assert_eq!(
            list.selected_row().map(|row| row.widget_name().to_string()),
            Some("f00".to_string()),
            "a filter that keeps the path keeps the row"
        );
        wait_until(|| {
            open.is_sensitive()
                && label_texts(&host)
                    .iter()
                    .any(|text| text == "f00 could not be read.")
        });
        assert!(
            open.is_sensitive()
                && label_texts(&host)
                    .iter()
                    .any(|text| text == "f00 could not be read."),
            "a filter that keeps the path keeps the preview"
        );
        reload.changes.tree_filter.set_text("zzz");
        assert!(
            !open.is_sensitive()
                && label_texts(&host)
                    .iter()
                    .any(|text| text == "Select to preview")
                && !label_texts(&host)
                    .iter()
                    .any(|text| text == "f00 could not be read."),
            "a filter that drops the path clears the preview"
        );
        assert!(list.grab_focus(), "the results list takes focus");
        press_escape(&host);
        assert!(
            !reload.editor.repo_search_showing(),
            "Escape with no row selected closes the search"
        );
    }

    #[gtk::test]
    fn repository_search_scroll_keeps_the_selected_file() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        reload.opened_repo.replace(Some(tmp.path().to_path_buf()));
        reload.changes.repo_tree_sync.set_active(true);
        settle_repo_search_idle();
        stop_repo_census(&reload);
        let rows: Vec<workdir::RepoFileRow> = (0..120)
            .map(|index| workdir::RepoFileRow {
                path: format!("f{index:02}"),
                bytes: 200,
                lines: 1,
                characters: 200,
                longest_line: 200,
                tracked: true,
                text: true,
                modified: 0,
            })
            .collect();
        let opened = reload.opened_repo.borrow().clone().expect("repo");
        let gen = reload.changes.repo_tally_gen.get();
        apply_repo_tally(
            &reload,
            gen,
            &opened,
            workdir::RepoTally {
                rows,
                ..workdir::RepoTally::default()
            },
        );
        let list = repo_named_widget::<gtk::ListBox>(&reload, "repo-search-list")
            .expect("repo-search-list");
        let open = repo_named_widget::<gtk::Button>(&reload, "repo-search-open-row")
            .expect("repo-search-open-row");
        let host = reload.editor.repo_search_host().upcast::<gtk::Widget>();
        let row_px = reload.changes.repo_find_row_px.get().max(1);
        let visible = repo_find_visible_count(&list, row_px);
        let stored = reload.changes.repo_find_hits.borrow().len();
        paint_repo_find_window(&reload, 30, true);
        let (start, end) = reload.changes.repo_find_window.get();
        let mut step = 31;
        while step < stored && history_viewport_covers(step, visible, (start, end)) {
            step += 1;
        }
        let next = history_window_range(step, visible, HISTORY_OVERSCAN, stored);
        assert_eq!(
            next.end.saturating_sub(next.start),
            end.saturating_sub(start),
            "one row past the pad keeps the same row count"
        );
        assert!(next.start > start && next.start < end.min(next.end));
        let index = next.start;
        let path = format!("f{index:02}");
        let chosen = repo_find_list_row(&reload, &path);
        let stay_name = chosen
            .child()
            .and_then(|line| line.first_child())
            .and_then(|cell| cell.first_child())
            .and_then(|icon| icon.next_sibling())
            .and_then(|column| column.first_child())
            .and_then(|widget| widget.downcast::<gtk::Label>().ok())
            .expect("filename label");
        stay_name.set_label("stay-mark");
        list.select_row(Some(&chosen));
        let missed = format!("{path} could not be read.");
        wait_until(|| label_texts(&host).iter().any(|text| text == &missed));
        let mut kept = Vec::new();
        let mut next_row = list.first_child();
        while let Some(child) = next_row {
            next_row = child.next_sibling();
            let Ok(row) = child.downcast::<gtk::ListBoxRow>() else {
                continue;
            };
            if !row.has_css_class("repo-search-spacer") {
                kept.push(row);
            }
        }
        paint_repo_find_window(&reload, step, false);
        let selected = list.selected_row();
        assert!(
            selected
                .as_ref()
                .is_some_and(|row| row.widget_name() == path)
                && open.is_sensitive()
                && label_texts(&host).iter().any(|text| text == &missed),
            "a one-row scroll keeps the selected path and leaves the preview on that file"
        );
        assert!(
            kept.iter().all(|row| row.parent().is_some())
                && kept
                    .iter()
                    .any(|row| selected.as_ref().is_some_and(|current| current == row)),
            "a one-row scroll keeps the rows already on screen"
        );
        let (painted_start, painted_end) = reload.changes.repo_find_window.get();
        let entered = {
            let hits = reload.changes.repo_find_hits.borrow();
            hits.get(painted_end.saturating_sub(1))
                .map(|row| row.path.clone())
                .unwrap_or_default()
        };
        let entered_label = find_named_row(list.upcast_ref(), &entered)
            .and_then(|row| row.child())
            .and_then(|line| line.first_child())
            .and_then(|cell| cell.first_child())
            .and_then(|icon| icon.next_sibling())
            .and_then(|column| column.first_child())
            .and_then(|widget| widget.downcast::<gtk::Label>().ok())
            .map(|label| label.label().to_string())
            .unwrap_or_default();
        assert!(
            painted_start < end
                && painted_end > end
                && stay_name.label().as_str() == "stay-mark"
                && entered_label == entered,
            "a one-row scroll leaves the overlap mark and writes the path only on the row that entered the edge"
        );
    }

    fn stop_repo_census(reload: &HistoryReload) {
        let child = reload.changes.repo_tally_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        reload
            .changes
            .repo_tally_gen
            .set(reload.changes.repo_tally_gen.get().wrapping_add(1));
    }

    fn over_and_short_rows() -> Vec<workdir::RepoFileRow> {
        vec![
            workdir::RepoFileRow {
                path: "a.txt".to_string(),
                bytes: 122,
                lines: 1,
                characters: 121,
                longest_line: 121,
                tracked: true,
                text: true,
                modified: 0,
            },
            workdir::RepoFileRow {
                path: "b.txt".to_string(),
                bytes: 6,
                lines: 1,
                characters: 5,
                longest_line: 5,
                tracked: true,
                text: true,
                modified: 0,
            },
        ]
    }

    fn repo_with_keep_open() -> (
        crate::test_support::WindowPermit,
        HistoryReload,
        tempfile::TempDir,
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
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        stop_repo_census(&reload);
        select_tree_path(&reload, std::path::Path::new("keep.txt"), true);
        assert!(reload.editor.current_rel().is_some(), "keep.txt stays open");
        assert!(
            !repository_page_current(&reload),
            "an open file is not the repository report"
        );
        (windows, reload, tmp)
    }

    #[gtk::test]
    fn repository_search_waits_while_the_census_is_empty() {
        let (_windows, reload, _tmp) = repo_with_keep_open();
        reload.changes.repo_tally_cache.borrow_mut().take();
        reload.editor.repo_search_open_button().emit_clicked();
        stop_repo_census(&reload);
        settle_repo_search_idle();
        let widgets = reload
            .changes
            .repo_search_widgets
            .borrow()
            .clone()
            .expect("search");
        assert_eq!(
            widgets.results.visible_child_name().as_deref(),
            Some("wait"),
            "an empty census stays on the wait page"
        );
        assert!(widgets.list.row_at_index(0).is_none());
        assert!(!reload.changes.repo_tree_linked.get());
    }

    #[gtk::test]
    fn repository_search_paints_when_the_census_arrives() {
        let (_windows, reload, _tmp) = repo_with_keep_open();
        reload.changes.repo_tally_cache.borrow_mut().take();
        reload.editor.repo_search_open_button().emit_clicked();
        stop_repo_census(&reload);
        let opened = reload.opened_repo.borrow().clone().expect("repo");
        let gen = reload.changes.repo_tally_gen.get();
        apply_repo_tally(
            &reload,
            gen,
            &opened,
            workdir::RepoTally {
                rows: over_and_short_rows(),
                ..workdir::RepoTally::default()
            },
        );
        let names = repo_find_row_names(&reload);
        assert!(
            names.iter().any(|name| name == "a.txt") && names.iter().any(|name| name == "b.txt"),
            "the census paints the table while search is showing"
        );
        let widgets = reload
            .changes
            .repo_search_widgets
            .borrow()
            .clone()
            .expect("search");
        assert_eq!(
            widgets.results.visible_child_name().as_deref(),
            Some("rows")
        );
        assert_eq!(repo_search_count_text(&reload), "2 of 2 files");
        assert!(!reload.changes.repo_tree_linked.get());
        apply_repo_tally(
            &reload,
            gen,
            &opened,
            workdir::RepoTally {
                rows: vec![workdir::RepoFileRow {
                    path: "b.txt".to_string(),
                    bytes: 6,
                    lines: 1,
                    characters: 5,
                    longest_line: 5,
                    tracked: true,
                    text: true,
                    modified: 0,
                }],
                ..workdir::RepoTally::default()
            },
        );
        let widgets = reload
            .changes
            .repo_search_widgets
            .borrow()
            .clone()
            .expect("search");
        assert_eq!(
            widgets.results.visible_child_name().as_deref(),
            Some("rows")
        );
        assert_eq!(repo_search_count_text(&reload), "1 of 1 file");
    }

    #[gtk::test]
    fn repository_search_filter_refills_without_the_text_lag() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::write(work.join("a.txt"), format!("{}\n", "x".repeat(121))).expect("a");
        std::fs::write(work.join("b.txt"), "short\n").expect("b");
        std::fs::create_dir(work.join(".git-mgr")).expect("mgr");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        stop_repo_census(&reload);
        let opened = reload.opened_repo.borrow().clone().expect("repo");
        reload.changes.repo_tally_cache.replace(Some((
            opened,
            workdir::RepoTally {
                rows: over_and_short_rows(),
                ..workdir::RepoTally::default()
            },
        )));
        let short_row = tree_row_for(&reload, "b.txt");
        assert!(short_row.is_child_visible());
        reload.editor.repo_search_open_button().emit_clicked();
        settle_repo_search_idle();
        assert!(
            repo_find_row_names(&reload)
                .iter()
                .any(|name| name == "a.txt"),
            "the table lists the over-limit file"
        );
        assert!(short_row.is_child_visible());
        reload.changes.tree_filter.set_text("zzz-no-such");
        let names = repo_find_row_names(&reload);
        let page = reload
            .changes
            .repo_search_widgets
            .borrow()
            .clone()
            .expect("search")
            .results
            .visible_child_name()
            .map(|name| name.to_string());
        assert!(
            page.as_deref() == Some("none") && !names.iter().any(|name| name == "a.txt"),
            "Filter files refills from the census already held"
        );
        reload.changes.tree_filter.set_text("");
        let names = repo_find_row_names(&reload);
        assert!(
            names.iter().any(|name| name == "a.txt") && names.iter().any(|name| name == "b.txt"),
            "clearing Filter files lists the census files again"
        );
        assert!(short_row.is_child_visible());
        assert!(!reload.changes.repo_tree_linked.get());
    }

    #[gtk::test]
    fn repository_search_starts_a_walk_when_the_census_is_empty() {
        let (_windows, reload, _tmp) = repo_with_keep_open();
        reload.changes.repo_tally_cache.borrow_mut().take();
        reload.editor.repo_search_open_button().emit_clicked();
        let running = reload.changes.repo_tally_child.borrow().is_some();
        assert!(
            running,
            "opening search with an empty census starts the walk"
        );
        stop_repo_census(&reload);
    }

    #[gtk::test]
    fn repository_search_refresh_keeps_the_walk_while_search_is_showing() {
        let (_windows, reload, _tmp) = repo_with_keep_open();
        reload.changes.repo_tally_cache.borrow_mut().take();
        reload.editor.repo_search_open_button().emit_clicked();
        stop_repo_census(&reload);
        assert!(reload.editor.repo_search_showing());
        refresh_repository_tally(&reload);
        let running = reload.changes.repo_tally_child.borrow().is_some();
        assert!(
            running,
            "a refresh while search is showing keeps the census walk"
        );
        stop_repo_census(&reload);
    }

    /// SearchEntry.grab_focus moves the key focus to the inner text on a hidden window.
    fn filter_has_keyboard(filter: &gtk::SearchEntry) -> bool {
        if filter.has_focus() || filter.is_focus() {
            return true;
        }
        let Some(root) = filter.root() else {
            return false;
        };
        use gtk::prelude::RootExt;
        root.focus()
            .is_some_and(|widget| widget.is_ancestor(filter))
    }

    #[gtk::test]
    fn repository_search_keeps_the_open_files_rows() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::write(work.join("a.txt"), format!("{}\n", "x".repeat(121))).expect("a");
        std::fs::write(work.join("b.txt"), "short\n").expect("b");
        std::fs::create_dir(work.join(".git-mgr")).expect("mgr");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        let child = reload.changes.repo_tally_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        reload
            .changes
            .repo_tally_gen
            .set(reload.changes.repo_tally_gen.get().wrapping_add(1));
        let opened = reload.opened_repo.borrow().clone().expect("repo");
        let tally = workdir::RepoTally {
            rows: vec![
                workdir::RepoFileRow {
                    path: "a.txt".to_string(),
                    bytes: 122,
                    lines: 1,
                    characters: 121,
                    longest_line: 121,
                    tracked: true,
                    text: true,
                    modified: 0,
                },
                workdir::RepoFileRow {
                    path: "b.txt".to_string(),
                    bytes: 6,
                    lines: 1,
                    characters: 5,
                    longest_line: 5,
                    tracked: true,
                    text: true,
                    modified: 0,
                },
            ],
            ..workdir::RepoTally::default()
        };
        let gen = reload.changes.repo_tally_gen.get();
        apply_repo_tally(&reload, gen, &opened, tally.clone());
        let built = Rc::new(Cell::new(false));
        let flag = built.clone();
        glib::idle_add_local_once(move || flag.set(true));
        while !built.get() {
            let _ = glib::MainContext::default().iteration(true);
        }
        assert!(
            reload.editor.repo_search_host().first_child().is_some(),
            "the search sheet is built before it opens"
        );
        assert!(
            !reload.editor.repo_search_showing()
                && reload.editor.preview_page_name().as_deref() != Some("search"),
            "the search page stays closed until it opens"
        );
        let child = reload.changes.repo_tally_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        reload
            .changes
            .repo_tally_gen
            .set(reload.changes.repo_tally_gen.get().wrapping_add(1));
        reload
            .changes
            .repo_tally_cache
            .replace(Some((opened, tally)));
        deselect_tree_editor(&reload);
        let long_row = tree_row_for(&reload, "a.txt");
        let short_row = tree_row_for(&reload, "b.txt");
        repo_search_open_button(&reload).emit_clicked();
        settle_repo_search_idle();
        assert!(
            long_row.parent().is_some(),
            "the matching Files row stays in the list"
        );
        assert!(
            short_row.parent().is_some(),
            "the short Files row stays in the list"
        );
        assert!(
            long_row.is_child_visible(),
            "the matching file stays visible"
        );
        assert!(
            short_row.is_child_visible(),
            "opening search leaves the short file in the tree"
        );
        let paths: Vec<String> = reload
            .changes
            .tree_rows
            .borrow()
            .iter()
            .map(|row| row.node.rel.display().to_string())
            .collect();
        assert!(
            paths.iter().any(|path| path == "a.txt") && paths.iter().any(|path| path == "b.txt"),
            "opening search does not shrink the tree to the tally hits"
        );
        reload.changes.repo_tree_sync.set_active(false);
        settle_repo_search_idle();
        assert!(
            short_row.parent().is_some(),
            "closing search keeps the short Files row"
        );
        assert!(
            short_row.is_child_visible() && long_row.is_child_visible(),
            "closing search shows the same Files rows again"
        );
    }

    #[gtk::test]
    fn repository_search_is_a_preview_page() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = init_repo(&main);
        commit_keep(&repo);
        let work = repo.workdir().expect("work").to_path_buf();
        drop(repo);
        std::fs::write(work.join("a.txt"), format!("{}\n", "x".repeat(121))).expect("a");
        std::fs::write(work.join("b.txt"), "short\n").expect("b");
        std::fs::create_dir(work.join(".git-mgr")).expect("mgr");
        load_history(&work, &reload);
        stop_status_poll(&reload);
        show_repo_tab(&reload, workdir::RepoTab::Repository, false);
        let child = reload.changes.repo_tally_child.borrow_mut().take();
        if let Some(child) = child {
            child.force_exit();
        }
        reload
            .changes
            .repo_tally_gen
            .set(reload.changes.repo_tally_gen.get().wrapping_add(1));
        let opened = reload.opened_repo.borrow().clone().expect("repo");
        reload.changes.repo_tally_cache.replace(Some((
            opened,
            workdir::RepoTally {
                rows: vec![
                    workdir::RepoFileRow {
                        path: "a.txt".to_string(),
                        bytes: 122,
                        lines: 1,
                        characters: 121,
                        longest_line: 121,
                        tracked: true,
                        text: true,
                        modified: 0,
                    },
                    workdir::RepoFileRow {
                        path: "b.txt".to_string(),
                        bytes: 6,
                        lines: 1,
                        characters: 5,
                        longest_line: 5,
                        tracked: true,
                        text: true,
                        modified: 0,
                    },
                ],
                ..workdir::RepoTally::default()
            },
        )));
        deselect_tree_editor(&reload);
        let short_row = tree_row_for(&reload, "b.txt");
        let before = reload.editor.preview_page_name();
        repo_search_open_button(&reload).emit_clicked();
        assert_eq!(
            reload.editor.preview_page_name().as_deref(),
            Some("search"),
            "repository search is a preview page"
        );
        assert!(
            !repo_find_row_names(&reload)
                .iter()
                .any(|name| name == "a.txt"),
            "the table waits until search is the preview"
        );
        settle_repo_search_idle();
        assert!(
            repo_find_row_names(&reload)
                .iter()
                .any(|name| name == "a.txt"),
            "the table fills once search is showing"
        );
        assert!(
            short_row.is_child_visible(),
            "the short file stays visible while search is open"
        );
        let keep = reload.changes.files_link_keep.borrow();
        assert!(
            keep.is_none(),
            "repository search does not link the Files list"
        );
        drop(keep);
        reload.changes.repo_tree_sync.set_active(false);
        assert_eq!(
            reload.editor.preview_page_name(),
            before,
            "closing search returns to the preview underneath"
        );
        assert!(
            short_row.is_child_visible(),
            "the short file stays visible as soon as search turns off"
        );
        settle_repo_search_idle();
        assert!(
            short_row.is_child_visible(),
            "the short file stays visible after search has left"
        );
    }
}

#[cfg(test)]
fn settle_repo_search_idle() {
    let done = Rc::new(Cell::new(false));
    let flag = done.clone();
    glib::idle_add_local_once(move || flag.set(true));
    while !done.get() {
        let _ = glib::MainContext::default().iteration(true);
    }
}

#[cfg(test)]
fn wait_until(ready: impl Fn() -> bool) {
    if ready() {
        return;
    }
    let expired = Rc::new(Cell::new(false));
    let flag = expired.clone();
    glib::timeout_add_local_once(Duration::from_secs(3), move || flag.set(true));
    while !ready() && !expired.get() {
        let _ = glib::MainContext::default().iteration(true);
    }
}

#[cfg(test)]
fn ancestor_scrolled(widget: &gtk::Widget) -> Option<gtk::ScrolledWindow> {
    let mut current = widget.clone();
    while let Some(parent) = current.parent() {
        if let Ok(scroll) = parent.clone().downcast::<gtk::ScrolledWindow>() {
            return Some(scroll);
        }
        current = parent;
    }
    None
}

#[cfg(test)]
fn label_texts(widget: &gtk::Widget) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(widget: &gtk::Widget, out: &mut Vec<String>) {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            out.push(label.text().to_string());
        }
        let mut next = widget.first_child();
        while let Some(child) = next {
            walk(&child, out);
            next = child.next_sibling();
        }
    }
    walk(widget, &mut out);
    out
}

#[cfg(test)]
pub(crate) fn repo_find_row_names(reload: &HistoryReload) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(root) = reload.editor.empty_page_child() {
        walk_find_rows(&root, &mut names);
    }
    if reload.editor.repo_search_showing() {
        let widgets = reload.changes.repo_search_widgets.borrow().clone();
        if let Some(widgets) = widgets {
            walk_find_rows(widgets.list.upcast_ref(), &mut names);
        }
    }
    names
}

#[cfg(test)]
pub(crate) fn repo_clipboard_text() -> String {
    use gtk::gdk::prelude::ContentProviderExtManual;
    use gtk::prelude::DisplayExt;

    // `set_text` stores a local provider. Pumping `read_text` lets Wayland
    // cancel that claim, and the clipboard formats are then empty.
    let display = gtk::gdk::Display::default().expect("display");
    let Some(content) = display.clipboard().content() else {
        return "clipboard-error:no local content".to_string();
    };
    match content.value(gtk::glib::Type::STRING) {
        Ok(value) => value
            .get::<String>()
            .unwrap_or_else(|_| "clipboard-error:local content is not text".to_string()),
        Err(err) => format!("clipboard-error:{err}"),
    }
}

#[cfg(test)]
pub(crate) fn button_caption(button: &gtk::Button) -> String {
    fn walk(widget: &gtk::Widget, out: &mut String) {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            out.push_str(&label.label());
        }
        let mut next = widget.first_child();
        while let Some(child) = next {
            walk(&child, out);
            next = child.next_sibling();
        }
    }
    let mut out = String::new();
    walk(button.upcast_ref(), &mut out);
    out
}

#[cfg(test)]
pub(crate) fn repo_search_open_button(reload: &HistoryReload) -> gtk::Button {
    let mut widget = reload.editor.empty_page_child().expect("report");
    loop {
        if let Some(button) = find_class_button(&widget, "repo-search-open") {
            return button;
        }
        match widget.parent() {
            Some(parent) => {
                if let Some(button) = find_class_button(&parent, "repo-search-open") {
                    return button;
                }
                widget = parent;
            }
            None => break,
        }
    }
    panic!("search");
}

#[cfg(test)]
fn find_class_button(widget: &gtk::Widget, class: &str) -> Option<gtk::Button> {
    if let Some(button) = widget.downcast_ref::<gtk::Button>() {
        if button.has_css_class(class) {
            return Some(button.clone());
        }
    }
    let mut next = widget.first_child();
    while let Some(child) = next {
        if let Some(found) = find_class_button(&child, class) {
            return Some(found);
        }
        next = child.next_sibling();
    }
    None
}

#[cfg(test)]
pub(crate) fn repo_search_count_text(reload: &HistoryReload) -> String {
    let widgets = reload.changes.repo_search_widgets.borrow().clone();
    widgets.expect("search").count.label().to_string()
}

#[cfg(test)]
pub(crate) fn walk_find_rows(widget: &gtk::Widget, names: &mut Vec<String>) {
    if let Some(row) = widget.downcast_ref::<gtk::ListBoxRow>() {
        let name = row.widget_name().to_string();
        if !name.is_empty() {
            names.push(name);
        }
    }
    let mut next = widget.first_child();
    while let Some(child) = next {
        walk_find_rows(&child, names);
        next = child.next_sibling();
    }
}

#[cfg(test)]
pub(crate) fn repo_find_spin_button(reload: &HistoryReload) -> gtk::SpinButton {
    repo_named_widget(reload, "repo-search-line").expect("line spin")
}

#[cfg(test)]
pub(crate) fn repo_find_list_row(reload: &HistoryReload, path: &str) -> gtk::ListBoxRow {
    let widgets = reload.changes.repo_search_widgets.borrow().clone();
    let widgets = widgets.expect("search");
    find_named_row(widgets.list.upcast_ref(), path).expect(path)
}

#[cfg(test)]
pub(crate) fn find_named_row(widget: &gtk::Widget, path: &str) -> Option<gtk::ListBoxRow> {
    if let Some(row) = widget.downcast_ref::<gtk::ListBoxRow>() {
        if row.widget_name() == path {
            return Some(row.clone());
        }
    }
    let mut next = widget.first_child();
    while let Some(child) = next {
        if let Some(found) = find_named_row(&child, path) {
            return Some(found);
        }
        next = child.next_sibling();
    }
    None
}

#[cfg(test)]
fn repo_figure_labels(tally: &workdir::RepoTally) -> Vec<String> {
    let [size, text] = workdir::repository_tally_bands(tally);
    size.into_iter()
        .chain(text)
        .flat_map(|figure| [figure.label.to_string(), figure.value])
        .collect()
}

#[cfg(test)]
fn tally_figure_labels(tally: &workdir::FolderTally, include_files: bool) -> Vec<String> {
    let [size, text] = workdir::selection_tally_bands(tally, include_files);
    size.into_iter()
        .chain(text)
        .flat_map(|figure| [figure.label.to_string(), figure.value])
        .collect()
}

#[cfg(test)]
fn tally_figures_holding(reload: &HistoryReload) -> bool {
    let labels = reload.editor.empty_page_figure_labels();
    !reload.editor.empty_page_child_unset()
        && reload.editor.empty_page_description().is_empty()
        && !labels.is_empty()
        && labels.iter().enumerate().all(|(index, text)| {
            if index % 2 == 1 {
                text == crate::editor::EditorPane::TALLY_VALUE_HOLD
            } else {
                !text.is_empty()
            }
        })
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
