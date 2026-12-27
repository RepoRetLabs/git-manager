//! Signal bind after `HistoryReload` is built.

use std::path::Path;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gdk::prelude::{SurfaceExt, ToplevelExt};
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::{
    ButtonExt, Cast, EventControllerExt, EventControllerExtManual, GestureExt, ObjectExt,
    SettingsExt, TextBufferExt, TextViewExt, ToggleButtonExt, WidgetExt,
};

use super::*;
use crate::chrome;
use crate::editor;
use crate::git::{self};
use crate::github::{self};
use crate::host::linux::common::worktree::gitignore_sync::TrackingSyncEvent;
use crate::pane::{self, ToolsPaneMode};
use crate::settings::KEY_PROJECTS_FOLDER;
use crate::workdir;

/// The Files list itself has the keyboard. A row, a pin, or the list counts.
/// The filter and the open document do not.
fn files_list_focused(reload: &HistoryReload) -> bool {
    let Some(root) = reload.overlay.root() else {
        return false;
    };
    let Some(focus) = gtk::prelude::RootExt::focus(&root) else {
        return false;
    };
    let list = reload.changes.files.upcast_ref::<gtk::Widget>();
    let mut current = Some(focus);
    while let Some(node) = current {
        if node == *list {
            return true;
        }
        current = node.parent();
    }
    false
}

/// Ctrl+Shift+. on the Files tab pins the open file. The terminal keeps the chord.
fn files_pin_chord(
    window: &adw::ApplicationWindow,
    reload: &HistoryReload,
    key: gtk::gdk::Key,
    mods: gtk::gdk::ModifierType,
) -> bool {
    if reload.changes.tab.get() != crate::workdir::RepoTab::Repository {
        return false;
    }
    let in_tools =
        gtk::prelude::RootExt::focus(window).is_some_and(|widget| focus_is_tools_widget(&widget));
    if in_tools {
        return false;
    }
    editor::worklist_pin_chord(
        key == gtk::gdk::Key::period,
        key == gtk::gdk::Key::greater,
        mods.contains(gtk::gdk::ModifierType::CONTROL_MASK),
        mods.contains(gtk::gdk::ModifierType::SHIFT_MASK),
        mods.contains(gtk::gdk::ModifierType::ALT_MASK),
        mods.contains(gtk::gdk::ModifierType::SUPER_MASK),
    )
}

/// Close Worklist when the chord is a live accelerator for a navigation action.
fn worklist_nav_key(
    window: &adw::ApplicationWindow,
    key: gtk::gdk::Key,
    mods: gtk::gdk::ModifierType,
) -> bool {
    let Some(app) = window.application() else {
        return false;
    };
    let state = mods
        & (gtk::gdk::ModifierType::CONTROL_MASK
            | gtk::gdk::ModifierType::SHIFT_MASK
            | gtk::gdk::ModifierType::ALT_MASK
            | gtk::gdk::ModifierType::SUPER_MASK);
    editor::worklist_nav_actions().iter().any(|action| {
        editor::worklist_closes_on_action(action)
            && app.accels_for_action(action).iter().any(|accel| {
                gtk::accelerator_parse(accel)
                    .is_some_and(|(parsed, parsed_mods)| parsed == key && parsed_mods == state)
            })
    })
}

/// Repository list and Worklist keys. A dialog or a text field keeps the key.
/// The window is held weakly by the controller that calls this.
pub(crate) fn handle_picker_key(
    window: &adw::ApplicationWindow,
    reload: &HistoryReload,
    key: gtk::gdk::Key,
    mods: gtk::gdk::ModifierType,
) -> glib::Propagation {
    let focus = gtk::prelude::RootExt::focus(window);
    if focus.as_ref().is_some_and(sidebar_focus_yields) {
        return glib::Propagation::Proceed;
    }
    if focus.as_ref().is_some_and(focus_is_tools_terminal) {
        return glib::Propagation::Proceed;
    }
    if picker_escape_should_close(reload.picker_open.get(), key == gtk::gdk::Key::Escape) {
        picker_debug(|| "escape closes picker".to_string());
        reload.path_button.set_active(false);
        return glib::Propagation::Stop;
    }
    if !reload.picker_open.get() {
        if reload.preview.version_menu.is_open() {
            if let Some(action) = editor::EditorPane::edited_menu_key_action(key, mods) {
                match action {
                    editor::EditedMenuNav::Prev => reload.preview.version_menu.move_nav(-1),
                    editor::EditedMenuNav::Next => reload.preview.version_menu.move_nav(1),
                    editor::EditedMenuNav::Activate => reload.preview.version_menu.activate(),
                    editor::EditedMenuNav::Close => reload.preview.version_menu.dismiss(),
                    editor::EditedMenuNav::Unpin => {}
                }
                return glib::Propagation::Stop;
            }
        }
        if reload.editor.edited_menu_is_open() {
            if let Some(action) = editor::EditorPane::edited_menu_key_action(key, mods) {
                match action {
                    editor::EditedMenuNav::Prev => reload.editor.edited_menu_move(-1),
                    editor::EditedMenuNav::Next => reload.editor.edited_menu_move(1),
                    editor::EditedMenuNav::Activate => reload.editor.edited_menu_activate(),
                    editor::EditedMenuNav::Close => reload.editor.dismiss_edited_menu(),
                    editor::EditedMenuNav::Unpin => reload.editor.unpin_worklist_target(),
                }
                return glib::Propagation::Stop;
            }
            if worklist_nav_key(window, key, mods) {
                reload.editor.dismiss_edited_menu();
            }
        }
        if files_pin_chord(window, reload, key, mods) {
            reload.editor.toggle_worklist_pin();
            return glib::Propagation::Stop;
        }
        return glib::Propagation::Proceed;
    }
    let restricting = picker_nav_restricting_mod(mods);
    match picker_key_action(key, restricting) {
        Some(PickerKeyAction::Nav(step)) => {
            picker_debug(|| format!("picker nav {step:?}"));
            picker_move_focus(reload, step);
            glib::Propagation::Stop
        }
        Some(PickerKeyAction::Activate) => {
            picker_debug(|| "picker activate".to_string());
            picker_activate_cursor(reload);
            glib::Propagation::Stop
        }
        None => {
            if let Some(ch) = picker_typeahead_char(key, restricting) {
                picker_run_typeahead(reload, ch);
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        }
    }
}

/// Overlay child of the menu host. `None` keeps GTK's own placer.
#[must_use]
pub(crate) fn menu_host_child_position(
    child: &gtk::Widget,
    picker_cached: Option<(i32, i32, i32, i32)>,
    versions: (i32, i32, i32, i32),
    edited_list: (i32, i32, i32, i32),
    edited_bar: (i32, i32, i32, i32),
) -> Option<gtk::gdk::Rectangle> {
    if child.has_css_class("picker-dropdown") {
        let (x, y, w, h) = picker_overlay_rect(picker_cached);
        return Some(gtk::gdk::Rectangle::new(x, y, w, h));
    }
    if child.has_css_class("file-versions-list") {
        let (x, y, w, h) = versions;
        return Some(gtk::gdk::Rectangle::new(x, y, w, h));
    }
    if child.has_css_class("file-edited-dropdown") {
        let (x, y, w, h) = edited_list;
        return Some(gtk::gdk::Rectangle::new(x, y, w, h));
    }
    if child.has_css_class("file-edited-bar") {
        let (x, y, w, h) = edited_bar;
        return Some(gtk::gdk::Rectangle::new(x, y, w, h));
    }
    None
}

pub(crate) fn wire_reload(reload: &HistoryReload, tools_new_tab: &gtk::Button) {
    crate::host::linux::common::worktree::gitignore_sync::install_toast_poster(&reload.overlay, {
        let reload = reload.clone();
        move |toast| reload.post_toast(toast)
    });
    reload.toggle_tools.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| {
            if reload.editor.repo_search_showing() && !reload.tools_wide_room.get() {
                return;
            }
            let next = pane::tools_toggle(reload.tools_mode.get());
            if next == ToolsPaneMode::Hidden {
                reload.tools_wide_closed_latch.set(true);
            }
            apply_tools_pane_mode(&reload, next);
        }
    ));
    reload.tools_toggle.connect_toggled(clone!(
        #[strong]
        reload,
        move |button| {
            if reload.ignore_tools.get() {
                return;
            }
            if reload.editor.repo_search_showing() && !reload.tools_wide_room.get() {
                let snapshot = {
                    let hold = reload.repo_search_tools.borrow();
                    hold.as_ref().map(|hold| hold.sidebar)
                };
                let want = snapshot.unwrap_or_else(|| reload.tools_split.shows_sidebar());
                if button.is_active() != want {
                    reload.ignore_tools.set(true);
                    button.set_active(want);
                    reload.ignore_tools.set(false);
                }
                return;
            }
            let next = if button.is_active() {
                pane::tools_open(reload.tools_mode.get())
            } else {
                reload.tools_wide_closed_latch.set(true);
                pane::tools_hide(reload.tools_mode.get())
            };
            apply_tools_pane_mode(&reload, next);
        }
    ));
    reload.tools_full.connect_toggled(clone!(
        #[strong]
        reload,
        move |button| {
            if reload.ignore_tools.get() {
                return;
            }
            apply_tools_expanded(&reload, button.is_active());
        }
    ));
    reload.tools_split.connect_show_sidebar_notify(clone!(
        #[strong]
        reload,
        move |split| {
            if split.shows_sidebar() {
                tools_split_enable_content(split, reload.tools_mode.get());
            }
            if reload.ignore_tools.get() {
                return;
            }
            if !split.shows_sidebar() && reload.tools_mode.get() != ToolsPaneMode::Hidden {
                apply_tools_pane_mode(&reload, ToolsPaneMode::Hidden);
            }
        }
    ));
    reload.tools_split.connect_notify_local(
        Some("width"),
        clone!(
            #[strong]
            reload,
            move |_, _| {
                if pane::tools_slide_at_rest(reload.preview.slide_progress.get()) {
                    sync_tools_wide_room(&reload);
                    maybe_auto_open_tools_when_wide(&reload);
                }
                if pane::tools_pane_show_sidebar(reload.tools_mode.get()) {
                    sync_tools_pane_width(&reload);
                }
            }
        ),
    );
    reload.split.connect_notify_local(
        Some("width"),
        clone!(
            #[strong]
            reload,
            move |_, _| {
                if pane::tools_slide_at_rest(reload.preview.slide_progress.get()) {
                    sync_tools_wide_room(&reload);
                    maybe_auto_open_tools_when_wide(&reload);
                }
                if pane::tools_pane_show_sidebar(reload.tools_mode.get()) {
                    sync_tools_pane_width(&reload);
                }
            }
        ),
    );
    reload.tools_split.connect_scale_factor_notify(clone!(
        #[strong]
        reload,
        move |_| {
            refresh_tools_clamp_px(&reload);
            maybe_auto_open_tools_when_wide(&reload);
        }
    ));
    reload.tools_split.settings().connect_notify_local(
        Some("gtk-xft-dpi"),
        clone!(
            #[strong]
            reload,
            move |_, _| {
                refresh_tools_clamp_px(&reload);
                maybe_auto_open_tools_when_wide(&reload);
            }
        ),
    );
    if let Some(settings) = reload.settings.clone() {
        if settings::key_ready(&settings, settings::KEY_OPEN_TOOLS_WHEN_WIDE) {
            settings.connect_changed(
                Some(settings::KEY_OPEN_TOOLS_WHEN_WIDE),
                clone!(
                    #[strong]
                    reload,
                    move |settings, _| {
                        let now_on = settings::open_tools_when_wide(Some(settings));
                        let was_on = reload.open_tools_when_wide.replace(now_on);
                        if pane::tools_wide_pref_clears_latch(was_on, now_on) {
                            reload.tools_wide_closed_latch.set(false);
                            maybe_auto_open_tools_when_wide(&reload);
                        }
                    }
                ),
            );
        }
    }
    tools_new_tab.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| activate_new_tools_tab(&reload)
    ));
    reload.new_tools_tab.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| activate_new_tools_tab(&reload)
    ));
    reload.close_tools_tab.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| activate_close_tools_tab(&reload)
    ));
    reload.toggle_tools_expanded.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| activate_toggle_tools_expanded(&reload)
    ));
    reload.cycle_tools_session.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| activate_cycle_tools_session(&reload)
    ));
    reload.tools_sessions.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| activate_cycle_tools_session(&reload)
    ));
    reload.tools_sessions_list.connect_row_activated(clone!(
        #[strong]
        reload,
        move |_, row| {
            let index = row.index();
            if index < 0 {
                return;
            }
            let repos = collect_tools_session_repos(&reload);
            let Some(path) = repos.get(index as usize) else {
                return;
            };
            let path = path.clone();
            cancel_tools_session_hold(&reload);
            reload.tools_sessions_menu.popdown();
            switch_tools_session(&reload, &path);
        }
    ));
    reload.tools_tabs.connect_selected_page_notify(clone!(
        #[strong]
        reload,
        move |_| {
            if reload.tools_ignore_tabs.get() {
                return;
            }
            remember_tools_selected_tab(&reload);
            grab_tools_terminal_focus(&reload);
        }
    ));
    reload.tools_tabs.connect_close_page(clone!(
        #[strong]
        reload,
        move |_, page| {
            let (busy, live) = tools_page_close_busy(&reload, page);
            if !reload.tools_ignore_tabs.get() && pane::tools_close_tab_needs_confirm(busy, live) {
                confirm_close_busy_tools_tab(&reload, page.clone());
                return glib::Propagation::Stop;
            }
            finish_tools_page_close(&reload, page, true);
            glib::Propagation::Stop
        }
    ));
    reload.tools_park.connect_close_page(|view, page| {
        view.close_page_finish(page, true);
        glib::Propagation::Stop
    });
    reload.library_choose.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| pick_projects_folder_home(&reload)
    ));
    reload.library_create_button.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| prompt_library_create_repository(&reload)
    ));
    update_path_button(reload);
    reload.path_hint.connect_map(clone!(
        #[strong]
        reload,
        move |_| sync_path_button_hint(&reload)
    ));
    reload.path_button.connect_toggled(clone!(
        #[strong]
        reload,
        move |button| {
            let open = button.is_active();
            reload.picker_open.set(open);
            reload.picker_panel.set_can_target(open);
            sync_picker_a11y(&reload, open);
            sync_path_button_hint(&reload);
            if open {
                picker_debug(|| "toggle open".to_string());
                reload.editor.dismiss_edited_menu();
                reload.preview.version_menu.dismiss();
                fill_library(&reload);
                if !open_picker_dropdown(&reload) {
                    picker_debug(|| "toggle open: placement failed, revert".to_string());
                    button.set_active(false);
                    return;
                }
                start_library_watches(&reload);
                glib::idle_add_local_once(clone!(
                    #[strong]
                    reload,
                    move || {
                        if reload.picker_open.get() {
                            size_picker_dropdown(&reload);
                            start_library_watches(&reload);
                            focus_picker_contents(&reload);
                        }
                    }
                ));
            } else {
                picker_debug(|| "toggle close".to_string());
                picker_clear_cursor(&reload);
                close_picker_dropdown(&reload);
                reload.path_button.grab_focus();
                reload.library_monitors.borrow_mut().clear();
                if let Some(id) = reload.library_hint_debounce.borrow_mut().take() {
                    id.remove();
                }
            }
        }
    ));
    let dismiss = gtk::GestureClick::new();
    dismiss.set_propagation_phase(gtk::PropagationPhase::Capture);
    dismiss.connect_pressed(clone!(
        #[strong]
        reload,
        move |gesture, _, x, y| {
            if !reload.picker_open.get() {
                return;
            }
            let button = reload
                .path_button
                .compute_bounds(&reload.picker_host)
                .map(|bounds| (bounds.x(), bounds.y(), bounds.width(), bounds.height()));
            let list = reload
                .picker_panel
                .compute_bounds(&reload.picker_host)
                .map(|bounds| (bounds.x(), bounds.y(), bounds.width(), bounds.height()));
            if !click_closes_picker(x, y, button, list) {
                return;
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
            reload.path_button.set_active(false);
        }
    ));
    reload.picker_host.add_controller(dismiss);
    reload.editor.bind_menu_host(&reload.picker_host);
    reload.preview.version_menu.bind_host(&reload.picker_host);
    let edited_dismiss = gtk::GestureClick::new();
    edited_dismiss.set_propagation_phase(gtk::PropagationPhase::Capture);
    edited_dismiss.connect_pressed(clone!(
        #[strong]
        reload,
        move |gesture, _, x, y| {
            if reload.preview.version_menu.is_open() {
                let (button, list) = reload
                    .preview
                    .version_menu
                    .dismiss_bounds(&reload.picker_host);
                let (Some(button), Some(list)) = (button, list) else {
                    return;
                };
                let on_button = point_in_rect(x, y, button.0, button.1, button.2, button.3);
                let on_panel = point_in_rect(x, y, list.0, list.1, list.2, list.3);
                if editor::edited_menu_press_closes(true, on_button, on_panel) {
                    gesture.set_state(gtk::EventSequenceState::Claimed);
                    reload.preview.version_menu.dismiss();
                }
                return;
            }
            if !reload.editor.edited_menu_is_open() {
                return;
            }
            let (button, list) = reload.editor.edited_dismiss_bounds(&reload.picker_host);
            let (Some(button), Some(list)) = (button, list) else {
                return;
            };
            let on_button = point_in_rect(x, y, button.0, button.1, button.2, button.3);
            let on_panel = point_in_rect(x, y, list.0, list.1, list.2, list.3);
            if !editor::edited_menu_press_closes(true, on_button, on_panel) {
                return;
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
            reload.editor.dismiss_edited_menu();
        }
    ));
    reload.picker_host.add_controller(edited_dismiss);
    reload.picker_host.connect_get_child_position(clone!(
        #[strong]
        reload,
        move |_, child| {
            if child.has_css_class("picker-dropdown") && reload.picker_alloc.get().is_none() {
                picker_debug(|| {
                    "get-child-position: empty cache, 1x1 fallback (do not use default placer)"
                        .to_string()
                });
            }
            menu_host_child_position(
                child,
                reload.picker_alloc.get(),
                reload.preview.version_menu.rect(),
                reload.editor.edited_menu_rect(),
                reload.editor.edited_bar_rect(),
            )
        }
    ));
    if let Some(settings) = reload.settings.as_ref() {
        if crate::settings::key_ready(settings, KEY_PROJECTS_FOLDER) {
            settings.connect_changed(
                Some(KEY_PROJECTS_FOLDER),
                clone!(
                    #[strong]
                    reload,
                    move |_, _| {
                        fill_library(&reload);
                        update_path_button(&reload);
                    }
                ),
            );
        }
    }
    wire_repo_tree(reload);
    super::branch_review::bind_branch_review(reload);
    super::history_list::bind_history_depth(reload);
    {
        let clock = reload.clone();
        reload.history_snapshot.connect_clicked(move |_| {
            let Some(path) = clock.opened_repo.borrow().clone() else {
                return;
            };
            super::snapshot_calendar::present_snapshot_calendar(&clock, &path);
        });
    }
    reload.show_changes.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| {
            apply_sidebar_mode(
                &reload,
                git::SidebarMode::Changes,
                SidebarModeReason::UserClick,
            );
        }
    ));
    reload.show_history.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| {
            apply_sidebar_mode(
                &reload,
                git::SidebarMode::History,
                SidebarModeReason::UserClick,
            );
        }
    ));
    reload.show_github.connect_activate(|_, _| {});
    debug_assert_eq!(
        workdir::repo_tab_for_ctrl_digit(1),
        Some(workdir::RepoTab::Repository)
    );
    debug_assert_eq!(
        workdir::repo_tab_for_ctrl_digit(2),
        Some(workdir::RepoTab::Commits)
    );
    debug_assert_eq!(
        workdir::repo_tab_for_ctrl_digit(3),
        Some(workdir::RepoTab::History)
    );
    reload.show_files_tab.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| activate_files_tab(&reload)
    ));
    reload.filter_files.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| focus_files_filter(&reload)
    ));
    reload.repo_search.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| activate_repo_search(&reload)
    ));
    reload.show_github_tab.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| activate_github_tab(&reload)
    ));
    reload.show_history_tab.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| activate_history_tab(&reload)
    ));
    reload.show_github_account.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| activate_github_account(&reload)
    ));
    reload.github_refresh.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| activate_github_refresh(&reload)
    ));
    reload.github_open_repo.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| launch_github_browser_action(&reload, GithubBrowserKind::Open)
    ));
    reload.github_compare.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| launch_github_browser_action(&reload, GithubBrowserKind::Compare)
    ));
    reload.github_new_pr.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| launch_github_browser_action(&reload, GithubBrowserKind::NewPullRequest)
    ));
    reload.github_refresh_repos.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| {
            refresh_github_remote_status(&reload);
            refresh_github_repos(&reload, github::GithubNetworkReason::UserRefresh, true);
        }
    ));
    reload.github_create_repo.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| confirm_github_create(&reload)
    ));
    reload.github_refresh_pulls.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| refresh_github_pulls(&reload, github::GithubNetworkReason::UserRefresh)
    ));
    reload.github_refresh_issues.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| refresh_github_issues(&reload, github::GithubNetworkReason::UserRefresh)
    ));
    reload.github_open_pull.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| launch_github_pull(&reload)
    ));
    reload.github_home.pulls_heading.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            if !reload.github_pulls_loaded.get() {
                refresh_github_pulls(&reload, github::GithubNetworkReason::FirstEnter);
            }
        }
    ));
    reload.github_home.pulls_list.connect_row_activated(clone!(
        #[strong]
        reload,
        move |_, row| {
            let Some(action) = row.downcast_ref::<adw::ActionRow>() else {
                return;
            };
            select_github_pull(&reload, action.title().as_str());
        }
    ));
    reload.github_home.issues_heading.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            if !reload.github_issues_loaded.get() {
                refresh_github_issues(&reload, github::GithubNetworkReason::FirstEnter);
            }
        }
    ));
    reload.github_home.issues_list.connect_row_activated(clone!(
        #[strong]
        reload,
        move |_, row| {
            let Some(action) = row.downcast_ref::<adw::ActionRow>() else {
                return;
            };
            select_github_issue(&reload, action.title().as_str());
        }
    ));
    reload.github_home.repos_list.connect_row_activated(clone!(
        #[strong]
        reload,
        move |_, row| {
            let Some(action) = row.downcast_ref::<adw::ActionRow>() else {
                return;
            };
            confirm_github_clone(
                &reload,
                action.title().as_str(),
                super::clone_open::CloneThen::Stay,
            );
        }
    ));
    reload.github_catalog.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| toggle_github_catalog(&reload)
    ));
    reload.changes.subject.buffer().connect_changed(clone!(
        #[strong]
        reload,
        move |_| {
            if let Some(status) = reload.changes.last.borrow().as_ref() {
                update_commit_sensitive(&reload, status);
            }
        }
    ));
    reload.commit_action.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| confirm_commit(&reload)
    ));
    reload.stage_all_action.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| stage_all_unstaged(&reload)
    ));
    reload.unstage_all_action.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| unstage_all_staged(&reload)
    ));
    let commit_keys = gtk::EventControllerKey::new();
    commit_keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    commit_keys.connect_key_pressed(clone!(
        #[strong]
        reload,
        move |_, key, _, mods| {
            if composer_ctrl_enter(key, mods) {
                reload.commit_action.activate(None);
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        }
    ));
    reload.changes.composer.add_controller(commit_keys);
    reload.preview.conflict_hunk.connect_toggled(clone!(
        #[strong]
        reload,
        move |toggle| {
            set_conflict_hunk_mode(&reload, toggle.is_active());
        }
    ));
    reload.preview.use_local.connect_clicked(clone!(
        #[strong]
        reload,
        move |button| {
            apply_conflict_region_choice(&reload, git::ConflictRegionChoice::Local, button);
        }
    ));
    reload.preview.use_pull.connect_clicked(clone!(
        #[strong]
        reload,
        move |button| {
            apply_conflict_region_choice(&reload, git::ConflictRegionChoice::Pull, button);
        }
    ));
    reload.preview.use_both.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| present_both_order(&reload)
    ));
    reload.preview.both_newest.connect_clicked(clone!(
        #[strong]
        reload,
        move |button| apply_both_merge_order(&reload, true, button)
    ));
    reload.preview.both_oldest.connect_clicked(clone!(
        #[strong]
        reload,
        move |button| apply_both_merge_order(&reload, false, button)
    ));
    reload.preview.stage_resolution.connect_clicked(clone!(
        #[strong]
        reload,
        move |_button| stage_conflict_result(&reload)
    ));
    reload.preview.conflict_prev.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| step_conflict_region(&reload, -1)
    ));
    reload.preview.conflict_next.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| step_conflict_region(&reload, 1)
    ));
    reload.preview.result_buf.connect_changed(clone!(
        #[strong]
        reload,
        move |_| {
            if reload.preview.conflict_compare.get() {
                sync_conflict_result_chrome(&reload, false);
            }
        }
    ));
    reload.fetch.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| do_fetch(&reload)
    ));
    reload.push.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| github_tab_push(&reload)
    ));
    reload.close_repository.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| request_leave_editor(&reload, PendingLeave::CloseRepo)
    ));
    reload.export_repository.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| present_export_repository(&reload)
    ));
    reload.archives_action.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| present_archived_repositories(&reload)
    ));
    reload.archive_action.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| present_archive_repository(&reload, false)
    ));
    reload.archive_close_action.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| present_archive_repository(&reload, true)
    ));
    reload.delete_repository.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| super::repo_delete::present_delete_repository(&reload)
    ));
    reload.clean_repository.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| super::repo_clean::present_clean_repository(&reload)
    ));
    reload.save_file.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| {
            save_editor_file(&reload);
        }
    ));
    reload.undo.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| match crate::worktree::policy::undo_chord(files_list_focused(&reload)) {
            crate::worktree::policy::UndoChord::FilesDelete => {
                let _ = super::files_tree::undo_files_delete(&reload);
            }
            crate::worktree::policy::UndoChord::Document => {
                reload.editor.edit_undo();
            }
        }
    ));
    reload.redo.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| {
            reload.editor.edit_redo();
        }
    ));
    reload.editor.undo.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            reload.editor.edit_undo();
        }
    ));
    reload.editor.redo.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            reload.editor.edit_redo();
        }
    ));
    reload.editor.save.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            save_editor_file(&reload);
        }
    ));
    reload.editor.connect_autosave(clone!(
        #[strong]
        reload,
        move || {
            let _ = save_editor_file_auto(&reload);
        }
    ));
    reload.editor.connect_edited_file(clone!(
        #[strong]
        reload,
        move |rel| {
            reveal_tree_path(&reload, rel);
        }
    ));
    reload.editor.connect_duo_pick(clone!(
        #[strong]
        reload,
        move |right, rel| {
            super::files_tree::replace_compare_side(&reload, right, rel);
        }
    ));
    reload.editor.connect_compare_swapped(clone!(
        #[strong]
        reload,
        move |left, right| {
            super::files_tree::note_duo_swap(&reload, &left, &right);
        }
    ));
    reload.editor.connect_compare_nav(clone!(
        #[strong]
        reload,
        move |right, forward| {
            super::files_tree::hop_compare_side(&reload, right, forward);
        }
    ));
    reload.editor.versions.connect_toggled(clone!(
        #[strong]
        reload,
        move |_| {
            open_file_versions(&reload);
        }
    ));
    {
        let reload_excludes = reload.clone();
        reload.editor.set_git_excludes_reader(Rc::new(move || {
            super::repo_watch::cached_git_excludes_path(&reload_excludes)
        }));
        let reload_sync = reload.clone();
        reload
            .editor
            .connect_tracking_sync(Rc::new(move |event| match event {
                TrackingSyncEvent::Applied(outcome) => {
                    let _ = (outcome.untracked, outcome.added);
                    refresh_changes(&reload_sync);
                    super::files_tree::refresh_tree(&reload_sync);
                    super::files_tree::sync_ignore_index(&reload_sync);
                }
                TrackingSyncEvent::Undone => {
                    refresh_changes(&reload_sync);
                    super::files_tree::refresh_tree(&reload_sync);
                    super::files_tree::sync_ignore_index(&reload_sync);
                }
                TrackingSyncEvent::Locked => {
                    reload_sync.post_toast(adw::Toast::new(crate::git::TRACKING_SYNC_LOCKED));
                }
                TrackingSyncEvent::Failed(message) => {
                    reload_sync.post_toast(adw::Toast::new(&format!(
                        "Could not update index: {message}"
                    )));
                }
                TrackingSyncEvent::Compared => {}
            }));
    }
    {
        let save_file = reload.save_file.clone();
        reload.editor.connect_dirty_changed(clone!(
            #[strong]
            reload,
            move |dirty| {
                save_file.set_enabled(dirty);
                super::archive_auto::note_archive_activity(&reload);
            }
        ));
    }
    {
        let undo = reload.undo.clone();
        let redo = reload.redo.clone();
        reload.editor.connect_undo_changed(clone!(
            #[strong]
            reload,
            #[strong]
            undo,
            #[strong]
            redo,
            move |can_undo, can_redo| {
                let files = !reload.changes.files_delete_undo.borrow().is_empty();
                let open = reload.opened_repo.borrow().is_some();
                undo.set_enabled(open && (can_undo || files));
                redo.set_enabled(can_redo);
            }
        ));
    }
    super::files_tree::bind_file_stream(reload);
    reload.editor.connect_open_path(clone!(
        #[strong]
        reload,
        move |rel, fragment| {
            open_md_link(&reload, rel, fragment);
        }
    ));
    reload.editor.connect_open_other(clone!(
        #[strong]
        reload,
        move |clicked_right, rel, fragment| {
            super::files_tree::open_md_link_other(&reload, clicked_right, rel, fragment);
        }
    ));
    reload.editor.connect_expand_dir(clone!(
        #[strong]
        reload,
        move |rel| {
            super::files_tree::expand_md_folder(&reload, rel);
        }
    ));
    reload.editor.nav_back.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            request_file_nav_back(&reload);
        }
    ));
    reload.editor.nav_forward.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            request_file_nav_forward(&reload);
        }
    ));
    reload.branches.connect_selected_notify(clone!(
        #[strong]
        reload,
        move |dropdown| {
            if reload.ignore_branch.get() {
                return;
            }
            let Some(name) = dropdown_branch_name(dropdown) else {
                return;
            };
            apply_branch_filter(&reload, &name);
        }
    ));
}

pub(crate) fn wire_window(
    reload: &HistoryReload,
    window: &adw::ApplicationWindow,
    menu_button: &gtk::MenuButton,
    header: &adw::HeaderBar,
    restore: &gtk::Button,
    files: &[gio::File],
) {
    if let Some(settings) = reload.settings.clone() {
        if crate::settings::key_ready(
            &settings,
            crate::settings::KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES,
        ) {
            settings.connect_changed(
                Some(crate::settings::KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES),
                clone!(
                    #[strong]
                    reload,
                    move |settings, _| {
                        let default_on = crate::settings::archive_auto_default_on(Some(settings));
                        super::archive_auto::clear_automatic_archive_timers(&reload, default_on);
                    }
                ),
            );
        }
        if crate::settings::key_ready(&settings, crate::settings::KEY_GLOBAL_IGNORE_RULES) {
            let handler = Rc::new(std::cell::RefCell::new(Some(
                crate::settings::connect_global_ignore_rules_changed(
                    &settings,
                    clone!(
                        #[strong]
                        reload,
                        move |settings| {
                            crate::settings::publish_ignore_snapshot(Some(settings));
                            super::refresh_ignore_surfaces(&reload);
                        }
                    ),
                ),
            )));
            let watched = settings.clone();
            window.connect_destroy(move |_| {
                if let Some(id) = handler.borrow_mut().take() {
                    watched.disconnect(id);
                }
            });
        }
    }
    super::close_guard::bind_window(window, reload);
    let close_window = window.downgrade();
    window.connect_close_request(clone!(
        #[strong]
        reload,
        move |_| {
            let Some(window) = close_window.upgrade() else {
                return glib::Propagation::Proceed;
            };
            super::close_guard::on_close_request(&reload, &window)
        }
    ));
    wire_tree_menu_app_inactive(reload, window);
    wire_changes_menu_app_inactive(reload, window);
    let picker_keys = gtk::EventControllerKey::new();
    picker_keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let picker_window = window.downgrade();
    picker_keys.connect_key_pressed(clone!(
        #[strong]
        reload,
        move |_, key, _, mods| {
            let Some(window) = picker_window.upgrade() else {
                return glib::Propagation::Proceed;
            };
            handle_picker_key(&window, &reload, key, mods)
        }
    ));
    window.add_controller(picker_keys);
    // Added before the window is shown. The commit accelerator's capture
    // controller is created on first show, so this one runs first.
    let center_keys = gtk::EventControllerKey::new();
    center_keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    center_keys.set_static_name(Some(gtk::glib::gstr!("center-ctrl-enter")));
    center_keys.connect_key_pressed(clone!(
        #[strong]
        reload,
        move |_, key, _, mods| {
            if super::center_keys::claim_ctrl_enter(&reload, key, mods) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        }
    ));
    window.add_controller(center_keys);
    #[allow(deprecated)]
    window.set_help_overlay(Some(&chrome::shortcuts_window()));
    if let Some(settings) = reload.settings.as_ref() {
        let group = gio::SimpleActionGroup::new();
        crate::settings::add_style_variant_action(&group, settings);
        window.insert_action_group("settings", Some(&group));
    }

    {
        let show_menu = gio::SimpleAction::new("show-primary-menu", None);
        show_menu.connect_activate(clone!(
            #[strong]
            menu_button,
            move |_, _| menu_button.popup()
        ));
        window.add_action(&show_menu);
    }
    {
        let preferences = gio::SimpleAction::new("preferences", None);
        let settings = reload.settings.clone();
        preferences.connect_activate(clone!(
            #[strong]
            window,
            #[strong]
            settings,
            #[strong]
            reload,
            move |_, _| {
                let reload_out = reload.clone();
                let on_sign_out: Rc<dyn Fn()> = Rc::new(move || do_github_sign_out(&reload_out));
                crate::preferences::present(&window, settings.as_ref(), on_sign_out);
            }
        ));
        window.add_action(&preferences);
        if let Some(settings) = reload.settings.clone() {
            if crate::settings::key_ready(&settings, crate::settings::KEY_GITHUB_ACCOUNT) {
                settings.connect_changed(
                    Some(crate::settings::KEY_GITHUB_ACCOUNT),
                    clone!(
                        #[strong]
                        reload,
                        move |settings, _| {
                            let signed_in = super::library_picker::catalog_signed_in(&reload);
                            sync_github_catalog_chrome(&reload, signed_in);
                            fill_account_menu(
                                &reload.account_menu,
                                Some(settings),
                                reload.github_token_saved.get(),
                            );
                            sync_github_home(&reload);
                        }
                    ),
                );
            }
            if crate::settings::key_ready(&settings, crate::settings::KEY_PIN_ROOT_README) {
                settings.connect_changed(
                    Some(crate::settings::KEY_PIN_ROOT_README),
                    clone!(
                        #[strong]
                        reload,
                        move |settings, _| {
                            if !crate::settings::pin_root_readme(Some(settings)) {
                                return;
                            }
                            let Some(root) = reload.opened_repo.borrow().clone() else {
                                return;
                            };
                            if editor::ensure_root_readme_pin(&root) {
                                refresh_changes(&reload);
                            }
                        }
                    ),
                );
            }
        }
    }
    {
        let open_repository = gio::SimpleAction::new("open-repository", None);
        open_repository.connect_activate(clone!(
            #[strong]
            window,
            #[strong]
            reload,
            move |_, _| pick_repository(&window, &reload)
        ));
        window.add_action(&open_repository);
    }
    {
        let open_list = gio::SimpleAction::new("open-repository-list", None);
        open_list.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                if !super::center_open::ctrl_o(&reload) {
                    toggle_repository_list(&reload);
                }
            }
        ));
        window.add_action(&open_list);
    }
    {
        let open_path =
            gio::SimpleAction::new("open-repository-path", Some(&String::static_variant_type()));
        open_path.connect_activate(clone!(
            #[strong]
            reload,
            move |_, param| {
                let Some(path) = param.and_then(|value| value.str().map(str::to_string)) else {
                    return;
                };
                load_history(Path::new(&path), &reload);
            }
        ));
        window.add_action(&open_path);
    }
    {
        let github_sign_in = gio::SimpleAction::new("github-sign-in", None);
        github_sign_in.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| start_github_sign_in(&reload)
        ));
        window.add_action(&github_sign_in);
    }
    {
        let github_sign_out = gio::SimpleAction::new("github-sign-out", None);
        github_sign_out.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| do_github_sign_out(&reload)
        ));
        window.add_action(&github_sign_out);
    }
    {
        let choose_repo_icon = gio::SimpleAction::new("choose-repo-icon", None);
        choose_repo_icon.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| present_choose_repo_icon(&reload)
        ));
        window.add_action(&choose_repo_icon);
    }
    {
        let repo_icon_info = gio::SimpleAction::new("repo-icon-info", None);
        repo_icon_info.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| present_repo_icon_info(&reload)
        ));
        window.add_action(&repo_icon_info);
    }
    {
        let show_repo_in_files = gio::SimpleAction::new("show-repo-in-files", None);
        show_repo_in_files.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                let Some(path) = repo_action_target(&reload) else {
                    return;
                };
                super::files_reveal::show_path_in_files(&reload, &path);
            }
        ));
        window.add_action(&show_repo_in_files);
    }
    {
        let repo_icon_prompt = gio::SimpleAction::new("repo-icon-prompt", None);
        repo_icon_prompt.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| present_repo_icon_prompt(&reload)
        ));
        window.add_action(&repo_icon_prompt);
    }
    {
        let detach_source = gio::SimpleAction::new("detach-github-source", None);
        detach_source.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                let Some(path) = repo_action_target(&reload) else {
                    return;
                };
                super::library_picker::present_detach_source_dialog(&reload, &path);
            }
        ));
        window.add_action(&detach_source);
    }
    {
        let choose_snapshot = gio::SimpleAction::new("choose-snapshot-date", None);
        choose_snapshot.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                let Some(path) = repo_action_target(&reload) else {
                    return;
                };
                super::snapshot_calendar::present_snapshot_calendar(&reload, &path);
            }
        ));
        window.add_action(&choose_snapshot);
    }
    {
        let restore_link = gio::SimpleAction::new("restore-github-link", None);
        restore_link.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                let Some(path) = repo_action_target(&reload) else {
                    return;
                };
                super::library_picker::present_or_run_restore_link(&reload, &path);
            }
        ));
        window.add_action(&restore_link);
    }
    window.add_action(&reload.fetch);
    window.add_action(&reload.export_repository);
    window.add_action(&reload.archives_action);
    window.add_action(&reload.archive_action);
    window.add_action(&reload.archive_close_action);
    window.add_action(&reload.delete_repository);
    window.add_action(&reload.clean_repository);
    window.add_action(&reload.push);
    window.add_action(&reload.close_repository);
    window.add_action(&reload.save_file);
    window.add_action(&reload.undo);
    window.add_action(&reload.redo);
    {
        let md_view_preview = gio::SimpleAction::new("md-view-preview", None);
        md_view_preview.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| reload.editor.choose_md_view(editor::MdViewMode::Preview)
        ));
        window.add_action(&md_view_preview);
        let md_view_split = gio::SimpleAction::new("md-view-split", None);
        md_view_split.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| reload.editor.choose_md_view(editor::MdViewMode::Split)
        ));
        reload
            .editor
            .split_btn
            .bind_property("sensitive", &md_view_split, "enabled")
            .sync_create()
            .build();
        window.add_action(&md_view_split);
        let md_view_editor = gio::SimpleAction::new("md-view-editor", None);
        md_view_editor.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| reload.editor.choose_md_view(editor::MdViewMode::Editor)
        ));
        window.add_action(&md_view_editor);
        let toggle_versions = gio::SimpleAction::new("toggle-versions", None);
        toggle_versions.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                let versions = &reload.editor.versions;
                if !versions.is_visible() || !versions.is_sensitive() {
                    return;
                }
                versions.set_active(!versions.is_active());
            }
        ));
        window.add_action(&toggle_versions);
        let toggle_line_changes = gio::SimpleAction::new("toggle-line-changes", None);
        toggle_line_changes.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                let check = &reload.preview.change_only;
                if !check.is_visible() || !check.is_sensitive() {
                    return;
                }
                check.set_active(!check.is_active());
            }
        ));
        window.add_action(&toggle_line_changes);
        let toggle_index = gio::SimpleAction::new("toggle-index", None);
        toggle_index.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| reload.editor.toggle_index()
        ));
        window.add_action(&toggle_index);
        let print_markdown = gio::SimpleAction::new("print-markdown", None);
        print_markdown.set_enabled(false);
        print_markdown.connect_activate(clone!(
            #[strong]
            reload,
            #[strong]
            window,
            move |_, _| {
                if !reload.editor.markdown_file_on_screen() {
                    return;
                }
                reload.editor.print_markdown(&window);
            }
        ));
        window.add_action(&print_markdown);
        sync_print_markdown_accel(window, reload.editor.markdown_file_on_screen());
        let edited_files = gio::SimpleAction::new("edited-files", None);
        edited_files.set_enabled(false);
        reload.editor.connect_edited_menu_active(clone!(
            #[strong]
            edited_files,
            #[strong]
            reload,
            move |on| {
                edited_files.set_enabled(on || reload.preview.version_bar.is_visible());
            }
        ));
        edited_files.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                if reload.picker_open.get() {
                    return;
                }
                if reload.preview.version_bar.is_visible() {
                    reload.preview.dismiss_version_message();
                    reload.editor.dismiss_edited_menu();
                    reload.preview.version_menu.toggle();
                } else {
                    reload.preview.version_menu.dismiss();
                    reload.editor.toggle_edited_menu();
                }
            }
        ));
        reload.preview.version_bar.connect_notify_local(
            Some("visible"),
            clone!(
                #[strong]
                edited_files,
                #[strong]
                reload,
                #[strong]
                window,
                move |bar, _| {
                    edited_files
                        .set_enabled(bar.is_visible() || reload.editor.edited_files_accel_on());
                    if !bar.is_visible() {
                        reload.preview.dismiss_version_message();
                    }
                    sync_version_step_accels(&window, bar.is_visible());
                }
            ),
        );
        window.add_action(&edited_files);
        let copy_worklist = gio::SimpleAction::new("copy-worklist-path", None);
        copy_worklist.set_enabled(false);
        copy_worklist.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                if reload.editor.edited_menu_is_open() {
                    reload.editor.copy_worklist_path();
                }
            }
        ));
        window.add_action(&copy_worklist);
        reload.editor.connect_worklist_open(clone!(
            #[strong]
            reload,
            #[strong]
            window,
            move |open| {
                if open && reload.picker_open.get() {
                    reload.path_button.set_active(false);
                }
                sync_worklist_copy_accel(&window, open);
            }
        ));
        reload.editor.connect_worklist_github(clone!(
            #[strong]
            reload,
            move |_rel| super::files_tree::activate_github_tab(&reload)
        ));
        reload.editor.connect_worklist_split(clone!(
            #[strong]
            reload,
            move |rel| super::files_tree::open_worklist_in_split(&reload, Path::new(rel))
        ));
        reload.editor.connect_pins_changed(clone!(
            #[strong]
            reload,
            move || highlight_tree_place(&reload)
        ));
        let worklist_pin = gio::SimpleAction::new("worklist-pin", None);
        worklist_pin.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| reload.editor.toggle_worklist_pin()
        ));
        window.add_action(&worklist_pin);
        let md_nav_back = gio::SimpleAction::new("md-nav-back", None);
        md_nav_back.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| request_file_nav_back(&reload)
        ));
        window.add_action(&md_nav_back);
        let md_nav_forward = gio::SimpleAction::new("md-nav-forward", None);
        md_nav_forward.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| request_file_nav_forward(&reload)
        ));
        window.add_action(&md_nav_forward);
        {
            let back = md_nav_back.clone();
            let forward = md_nav_forward.clone();
            back.set_enabled(false);
            forward.set_enabled(false);
            reload
                .editor
                .connect_nav_dirs(move |can_back, can_forward| {
                    back.set_enabled(can_back);
                    forward.set_enabled(can_forward);
                });
        }
        let version_older = gio::SimpleAction::new("version-older", None);
        version_older.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| step_file_version(&reload, 1)
        ));
        window.add_action(&version_older);
        let version_newer = gio::SimpleAction::new("version-newer", None);
        version_newer.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| step_file_version(&reload, -1)
        ));
        window.add_action(&version_newer);
        let version_message = gio::SimpleAction::new("version-message", None);
        version_message.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| reload.preview.toggle_version_message()
        ));
        window.add_action(&version_message);
        reload.editor.versions.connect_notify_local(
            Some("sensitive"),
            clone!(
                #[strong]
                window,
                move |versions, _| {
                    let versions_sensitive = versions.is_sensitive();
                    let focus = gtk::prelude::RootExt::focus(&window);
                    let in_tools = focus.as_ref().is_some_and(focus_is_tools_widget);
                    sync_sidebar_accels_for_tools_focus(&window, in_tools, versions_sensitive);
                }
            ),
        );
        let versions_sensitive = reload.editor.versions.is_sensitive();
        let focus = gtk::prelude::RootExt::focus(window);
        let in_tools = focus.as_ref().is_some_and(focus_is_tools_widget);
        sync_sidebar_accels_for_tools_focus(window, in_tools, versions_sensitive);
    }
    {
        debug_assert_eq!(
            workdir::tree_create_key(true, false, false, false, true),
            Some(workdir::TreeCreate::File)
        );
        debug_assert_eq!(
            workdir::tree_create_key(true, true, false, false, true),
            Some(workdir::TreeCreate::Folder)
        );
        let tree_new_file = gio::SimpleAction::new("tree-new-file", None);
        tree_new_file.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                if reload.opened_repo.borrow().is_none() {
                    return;
                }
                reload.changes.tree_menu_rel.replace(None);
                prompt_tree_create(&reload, false);
            }
        ));
        window.add_action(&tree_new_file);
        let tree_new_folder = gio::SimpleAction::new("tree-new-folder", None);
        tree_new_folder.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                let files_tab = tree_files_active(&reload);
                let repo_open = reload.opened_repo.borrow().is_some();
                match ctrl_shift_n_target(reload.picker_open.get(), files_tab, repo_open) {
                    Some(CtrlShiftN::CreateRepository) => {
                        prompt_library_create_repository(&reload);
                    }
                    Some(CtrlShiftN::NewFolder) => {
                        reload.changes.tree_menu_rel.replace(None);
                        prompt_tree_create(&reload, true);
                    }
                    None => {}
                }
            }
        ));
        window.add_action(&tree_new_folder);
    }
    {
        let find = gio::SimpleAction::new("find", None);
        find.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                if editor_search_available(&reload) {
                    reload.editor.open_find();
                }
            }
        ));
        window.add_action(&find);
    }
    {
        let replace = gio::SimpleAction::new("replace", None);
        replace.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                if editor_search_available(&reload) {
                    reload.editor.open_replace();
                }
            }
        ));
        window.add_action(&replace);
    }
    {
        let find_next = gio::SimpleAction::new("find-next", None);
        find_next.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                if editor_search_available(&reload) {
                    reload.editor.find_next();
                }
            }
        ));
        window.add_action(&find_next);
    }
    {
        let find_prev = gio::SimpleAction::new("find-prev", None);
        find_prev.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                if editor_search_available(&reload) {
                    reload.editor.find_prev();
                }
            }
        ));
        window.add_action(&find_prev);
    }
    window.add_action(&reload.toggle_history);
    window.add_action(&reload.toggle_tools);
    window.add_action(&reload.toggle_tools_expanded);
    window.add_action(&reload.new_tools_tab);
    window.add_action(&reload.close_tools_tab);
    window.add_action(&reload.cycle_tools_session);
    wire_tools_session_hold(reload, window);
    window.add_action(&reload.show_changes);
    window.add_action(&reload.show_history);
    window.add_action(&reload.show_github);
    window.add_action(&reload.show_files_tab);
    window.add_action(&reload.filter_files);
    window.add_action(&reload.repo_search);
    window.add_action(&reload.show_github_tab);
    window.add_action(&reload.show_history_tab);
    window.add_action(&reload.show_github_account);
    window.add_action(&reload.github_catalog);
    window.add_action(&reload.github_open_repo);
    window.add_action(&reload.github_compare);
    window.add_action(&reload.github_new_pr);
    window.add_action(&reload.github_refresh_repos);
    window.add_action(&reload.github_refresh);
    window.add_action(&reload.github_create_repo);
    window.add_action(&reload.github_refresh_pulls);
    window.add_action(&reload.github_refresh_issues);
    window.add_action(&reload.github_open_pull);
    window.add_action(&reload.commit_action);
    window.add_action(&reload.stage_all_action);
    window.add_action(&reload.unstage_all_action);
    let changes_keys = gtk::EventControllerKey::new();
    changes_keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    changes_keys.connect_key_pressed(clone!(
        #[strong]
        window,
        #[strong]
        reload,
        move |_, key, _, mods| handle_sidebar_key(&window, &reload, key, mods)
    ));
    window.add_controller(changes_keys);
    window.connect_notify_local(
        Some("focus-widget"),
        clone!(
            #[strong]
            reload,
            move |window, _| {
                let focus = gtk::prelude::RootExt::focus(window);
                let terminal = focus.as_ref().is_some_and(focus_is_tools_terminal);
                let in_tools = focus.as_ref().is_some_and(focus_is_tools_widget);
                let versions_sensitive = reload.editor.versions.is_sensitive();
                sync_terminal_capture_accels(window, terminal);
                sync_sidebar_accels_for_tools_focus(window, in_tools, versions_sensitive);
                sync_version_step_accels(window, reload.preview.version_bar.is_visible());
                sync_worklist_copy_accel(window, reload.editor.edited_menu_is_open());
                sync_print_markdown_accel(window, reload.editor.markdown_file_on_screen());
            }
        ),
    );
    install_fullscreen_actions(window);
    wire_fullscreen_chrome(window, header, restore);
    window.connect_fullscreened_notify(clone!(
        #[strong]
        reload,
        move |_| reapply_open_catalog_size(&reload)
    ));

    let deselect = gtk::GestureClick::new();
    deselect.set_propagation_phase(gtk::PropagationPhase::Capture);
    let stack = reload.stack.clone();
    deselect.connect_pressed(clone!(
        #[strong]
        stack,
        #[strong]
        reload,
        move |_, _, x, y| {
            let Some(picked) = stack.pick(x, y, gtk::PickFlags::DEFAULT) else {
                return;
            };
            if widget_has_css_ancestor(&picked, "commit-file") {
                return;
            }
            if widget_has_css_ancestor(&picked, "expander") {
                return;
            }
            if widget_has_css_ancestor(&picked, "history-list") {
                return;
            }
            if widget_has_css_ancestor(&picked, "changes-composer") {
                return;
            }
            if widget_has_css_ancestor(&picked, "change-stage-all") {
                return;
            }
            if !widget_has_css_ancestor(&picked, "history-panel") {
                return;
            }
            clear_sidebar_file_preview(&reload);
        }
    ));
    reload.stack.add_controller(deselect);

    if !files.is_empty() {
        open_files(window, files);
    }

    window.connect_map(clone!(
        #[strong]
        reload,
        move |_| {
            fill_library(&reload);
            sync_path_button_hint(&reload);
        }
    ));

    window.connect_is_active_notify(clone!(
        #[strong]
        reload,
        move |window| {
            sync_path_button_hint(&reload);
            let active = window.is_active();
            let open = reload.opened_repo.borrow().clone();
            arm_status_poll(&reload);
            if active {
                ensure_tools_busy_poll(&reload);
                let page = reload
                    .content_host
                    .visible_child_name()
                    .map(|name| name.to_string());
                if page.as_deref() == Some("editor") {
                    reload.editor.restore_offscreen_markdown();
                }
            } else {
                let tick = reload.tools_busy_tick.borrow_mut().take();
                if let Some(id) = tick {
                    id.remove();
                }
                let page = reload
                    .content_host
                    .visible_child_name()
                    .map(|name| name.to_string());
                reload.editor.release_unfocused_undo();
                reload
                    .editor
                    .drop_offscreen_markdown_paint(page.as_deref() == Some("editor"));
                reload
                    .preview
                    .drop_offscreen_preview_text(page.as_deref() == Some("preview"));
                drop_idle_search_hits(&reload);
            }
            if active && open.is_some() && !status_window_paused(window.upcast_ref()) {
                request_live_status(&reload);
            }
        }
    ));
    window.connect_show(clone!(
        #[strong]
        reload,
        move |_| {
            arm_status_poll(&reload);
        }
    ));
    window.connect_hide(clone!(
        #[strong]
        reload,
        move |_| {
            arm_status_poll(&reload);
        }
    ));
    window.connect_fullscreened_notify(clone!(
        #[strong]
        reload,
        move |_| {
            if reload.picker_open.get() {
                size_picker_dropdown(&reload);
            }
        }
    ));
    window.connect_realize(clone!(
        #[strong]
        reload,
        move |window| {
            let Some(surface) = window.surface() else {
                return;
            };
            surface.connect_layout(clone!(
                #[strong]
                reload,
                move |_, _, _| {
                    if reload.picker_open.get() {
                        size_picker_dropdown(&reload);
                    }
                }
            ));
            let toplevel = surface.clone().downcast::<gtk::gdk::Toplevel>().ok();
            if let Some(toplevel) = toplevel {
                toplevel.connect_state_notify(clone!(
                    #[strong]
                    reload,
                    move |_| {
                        arm_status_poll(&reload);
                    }
                ));
            }
        }
    ));
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::Path;
    use std::rc::Rc;

    use std::collections::HashMap;
    use std::path::PathBuf;

    use gtk::gio;
    use gtk::gio::prelude::{ActionExt, ActionMapExt};
    use gtk::prelude::{
        ActionGroupExt, Cast, GtkApplicationExt, GtkWindowExt, ToggleButtonExt, WidgetExt,
    };

    #[gtk::test]
    fn header_has_no_repository_data_button() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        assert!(
            !widget_tree_has_tooltip(&reload.header, "Repository data"),
            "header still has a Repository data button"
        );
    }

    fn widget_tree_has_tooltip(widget: &impl gtk::prelude::IsA<gtk::Widget>, tip: &str) -> bool {
        let widget = widget.upcast_ref::<gtk::Widget>();
        if widget.tooltip_text().as_deref() == Some(tip) {
            return true;
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            if widget_tree_has_tooltip(&node, tip) {
                return true;
            }
            child = node.next_sibling();
        }
        false
    }

    #[gtk::test]
    fn idle_search_drop_resets_index_flags() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        reload
            .changes
            .tree_index
            .replace(vec![PathBuf::from("keep.txt")]);
        reload.changes.tree_index_ready.set(true);
        reload.changes.tree_index_inflight.set(true);
        reload
            .changes
            .repo_deep_hits
            .replace(Some(HashMap::from([("keep.txt".to_string(), 1u64)])));
        reload
            .changes
            .repo_find_hits
            .replace(vec![crate::workdir::RepoFileRow {
                path: "keep.txt".to_string(),
                bytes: 1,
                lines: 1,
                characters: 1,
                longest_line: 1,
                tracked: true,
                text: true,
                modified: 0,
            }]);
        let gen = reload.changes.tree_index_gen.get();
        super::super::drop_idle_search_hits(&reload);
        assert!(
            reload.changes.tree_index.borrow().is_empty(),
            "tree index stayed"
        );
        assert!(
            reload.changes.repo_deep_hits.borrow().is_none(),
            "deep hits stayed"
        );
        assert!(
            reload.changes.repo_find_hits.borrow().is_empty(),
            "find hits stayed"
        );
        assert_eq!(
            reload.changes.tree_index_gen.get(),
            gen.wrapping_add(1),
            "tree index generation did not move"
        );
        assert!(
            !reload.changes.tree_index_ready.get() && !reload.changes.tree_index_inflight.get(),
            "tree index flags stayed ready={} inflight={}",
            reload.changes.tree_index_ready.get(),
            reload.changes.tree_index_inflight.get()
        );
    }

    #[gtk::test]
    fn ctrl_shift_v_does_nothing_while_a_pdf_is_open() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let window = reload
            .overlay
            .root()
            .and_then(|root| root.downcast::<adw::ApplicationWindow>().ok())
            .expect("window");
        window.present();
        let app = window.application().expect("app");
        app.set_accels_for_action("win.toggle-versions", &["<Control><Shift>v"]);

        reload.editor.show_file(
            Path::new("notes/readme.txt"),
            "notes/readme.txt",
            None,
            "hello\n",
            Path::new("notes/readme.txt"),
            None,
        );
        crate::test_support::pump_until_for(
            || "versions is live".to_string(),
            10_000,
            || reload.editor.versions.is_visible() && reload.editor.versions.is_sensitive(),
        );
        let live: Vec<String> = app
            .accels_for_action("win.toggle-versions")
            .iter()
            .map(|accel| accel.to_string())
            .collect();
        assert!(
            live.iter().any(|accel| ctrl_shift_v(accel)),
            "Ctrl+Shift+V was not bound for a text file: {live:?}"
        );
        let action = window
            .lookup_action("toggle-versions")
            .expect("toggle-versions")
            .downcast::<gio::SimpleAction>()
            .expect("simple action");
        assert!(action.is_enabled());

        let pdf = crate::preview::pdf::tiny_red_pdf();
        assert!(reload.editor.show_media(
            Path::new("notes/page.pdf"),
            "notes/page.pdf",
            None,
            crate::preview::media::PreviewKind::Pdf,
            &pdf,
        ));
        crate::test_support::pump_until_for(
            || "versions is off for the pdf".to_string(),
            10_000,
            || {
                reload.editor.versions.is_visible()
                    && !reload.editor.versions.is_sensitive()
                    && !reload.editor.versions.is_active()
            },
        );
        let bound: Vec<String> = app
            .accels_for_action("win.toggle-versions")
            .iter()
            .map(|accel| accel.to_string())
            .collect();
        assert!(
            bound.is_empty(),
            "Ctrl+Shift+V stayed bound while a PDF is open: {bound:?}"
        );
        assert!(!action.is_enabled());
        let toggles = Rc::new(Cell::new(0u32));
        let seen = toggles.clone();
        reload
            .editor
            .versions
            .connect_toggled(move |_| seen.set(seen.get() + 1));
        ActionGroupExt::activate_action(&window, "toggle-versions", None);
        assert_eq!(toggles.get(), 0, "Ctrl+Shift+V toggled Versions");
        assert!(!reload.editor.versions.is_active());
        window.set_visible(false);
    }

    /// Enter while the repository list would take it. A dialog and a plain
    /// text field keep the key. The repository list is open so a missing
    /// yield returns Stop.
    #[gtk::test]
    fn picker_keys_leave_enter_for_a_dialog_and_a_text_field() {
        use adw::prelude::AdwDialogExt;

        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let window = reload
            .overlay
            .root()
            .and_then(|root| root.downcast::<adw::ApplicationWindow>().ok())
            .expect("window");
        window.present();
        reload.picker_open.set(true);
        let enter = gtk::gdk::Key::Return;
        let mods = gtk::gdk::ModifierType::empty();

        let entry = gtk::Entry::new();
        let dialog = adw::Dialog::builder().child(&entry).build();
        dialog.present(Some(&window));
        let dialog_entry = entry.clone();
        crate::test_support::pump_until("the dialog entry has focus", || {
            let _ = dialog_entry.grab_focus();
            focus_holds(&window, dialog_entry.upcast_ref())
        });
        assert_eq!(
            super::handle_picker_key(&window, &reload, enter, mods),
            gtk::glib::Propagation::Proceed
        );
        dialog.close();

        let field = gtk::Entry::new();
        reload.picker_host.add_overlay(&field);
        let bare = field.clone();
        crate::test_support::pump_until("the text field has focus", || {
            let _ = bare.grab_focus();
            focus_holds(&window, bare.upcast_ref())
        });
        assert_eq!(
            super::handle_picker_key(&window, &reload, enter, mods),
            gtk::glib::Propagation::Proceed
        );
        reload.picker_host.remove_overlay(&field);
        window.set_visible(false);
    }

    fn focus_holds(window: &adw::ApplicationWindow, widget: &gtk::Widget) -> bool {
        let mut current = gtk::prelude::RootExt::focus(window);
        while let Some(node) = current {
            if node == *widget {
                return true;
            }
            current = node.parent();
        }
        false
    }

    fn ctrl_shift_v(accel: &str) -> bool {
        gtk::accelerator_parse(accel).is_some_and(|(key, mods)| {
            key == gtk::gdk::Key::v
                && mods.contains(gtk::gdk::ModifierType::CONTROL_MASK)
                && mods.contains(gtk::gdk::ModifierType::SHIFT_MASK)
                && !mods.contains(gtk::gdk::ModifierType::ALT_MASK)
                && !mods.contains(gtk::gdk::ModifierType::SUPER_MASK)
        })
    }
}
