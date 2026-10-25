//! Editor window shell: raised toolbar, primary menu, toasts, fullscreen.

pub(crate) mod actions;
pub(crate) mod archive_auto;
pub(crate) mod archive_center;
pub(crate) mod archive_freshness;
pub(crate) mod archive_popover;
pub(crate) mod card_archive_menu;
pub(crate) mod card_menu_gate;
pub(crate) mod card_open_links;
#[cfg(test)]
pub(crate) mod card_shots;
pub(crate) mod center_keys;
pub(crate) mod center_open;
pub(crate) mod center_panel;
pub(crate) mod center_row_status;
pub(crate) mod center_search;
pub(crate) mod changes_menu;
pub(crate) mod clone_open;
pub(crate) mod clone_panel;
pub(crate) mod close_guard;
pub(crate) mod composer;
pub(crate) mod confirm_keys;
pub(crate) mod files_changes;
pub(crate) mod files_reveal;
pub(crate) mod github_auth;
pub(crate) mod github_home;
pub(crate) mod history_list;
pub(crate) mod hunk_nav;
#[cfg(test)]
pub(crate) mod island_tests;
pub(crate) mod library_picker;
pub(crate) mod open_followup;
pub(crate) mod picker;
#[cfg(test)]
pub(crate) mod picker_size;
pub(crate) mod preview_host;
pub(crate) mod publish_dialog;
pub(crate) mod repo_busy;
pub(crate) mod repo_card;
pub(crate) mod repo_delete;
pub(crate) mod repo_facts;
pub(crate) mod repo_panel;
pub(crate) mod repo_watch;
pub(crate) mod session;
pub(crate) mod session_bind;
#[cfg(test)]
pub(crate) use session_bind::menu_host_child_position;
pub(crate) mod island;
pub(crate) mod sidebar;
pub(crate) mod staged_chooser;
pub(crate) mod sync_chain;
pub(crate) mod tools_host;
pub(crate) mod version_menu;

#[cfg(test)]
pub(crate) use card_archive_menu::archive_menu_view;
pub(crate) use files_tree::tree_empty_copy;
pub(crate) use preview_host::set_empty_copy;
pub(crate) use sidebar::sync_print_markdown_accel;

#[cfg(test)]
pub(crate) const WINDOW_ORACLE: &str = concat!(
    include_str!("mod.rs"),
    include_str!("session.rs"),
    include_str!("preview_host.rs"),
    include_str!("version_menu.rs"),
    include_str!("hunk_nav.rs"),
    include_str!("picker.rs"),
    include_str!("library_picker.rs"),
    include_str!("repo_delete.rs"),
    include_str!("repo_card.rs"),
    include_str!("card_open_links.rs"),
    include_str!("card_menu_gate.rs"),
    include_str!("files_reveal.rs"),
    include_str!("repo_facts.rs"),
    include_str!("repo_busy.rs"),
    include_str!("repo_panel.rs"),
    include_str!("center_panel.rs"),
    include_str!("center_keys.rs"),
    include_str!("center_open.rs"),
    include_str!("center_row_status.rs"),
    include_str!("center_search.rs"),
    include_str!("composer.rs"),
    include_str!("sidebar.rs"),
    include_str!("github_home.rs"),
    include_str!("clone_open.rs"),
    include_str!("clone_panel.rs"),
    include_str!("github_auth.rs"),
    include_str!("../../host/linux/common/ui/files_tree.rs"),
    include_str!("files_changes.rs"),
    include_str!("changes_menu.rs"),
    include_str!("tools_host.rs"),
    include_str!("island.rs"),
    include_str!("history_list.rs"),
    include_str!("repo_watch.rs"),
    include_str!("staged_chooser.rs"),
    include_str!("sync_chain.rs"),
    include_str!("open_followup.rs"),
    include_str!("session_bind.rs"),
    include_str!("actions.rs"),
    include_str!("archive_center.rs"),
    include_str!("archive_freshness.rs"),
    include_str!("archive_popover.rs"),
    include_str!("card_archive_menu.rs"),
    include_str!("archive_auto.rs"),
    include_str!("publish_dialog.rs"),
    include_str!("confirm_keys.rs"),
    include_str!("close_guard.rs"),
);

use crate::host::linux::common::ui::files_tree;
use actions::*;
use changes_menu::*;
use composer::*;
pub(crate) use confirm_keys::{
    apply_confirm_keys, clear_selection_on_open, focus_dialog_entry, ConfirmDefault,
};
use files_changes::*;
use files_tree::*;
use github_auth::*;
use github_home::*;
use history_list::*;
use hunk_nav::*;
use library_picker::*;
use picker::*;
use preview_host::*;
use publish_dialog::*;
use repo_watch::*;
use session::*;
use session_bind::*;
use sidebar::*;
use tools_host::*;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::{AccessibleExt, Cast, WidgetExt};

use crate::chrome;
use crate::editor;
use crate::git::{self, CommitInfo};
use crate::identity::{APP_ICON_SYMBOLIC, APP_NAME};
use crate::pane::{self, ToolsPaneMode};
use crate::settings::{self};
use crate::slide::{wrap_preview_idle, PreviewSlideLayout};
use crate::task_notice;
use crate::theme;

pub(crate) const VIEW_ALL_LABEL: &str = "View all";

/// Primary-menu archive section. Archived Repositories and Export Repository only.
#[must_use]
pub(crate) fn main_menu_archive_section() -> gio::Menu {
    let section = gio::Menu::new();
    section.append(Some("_Archived Repositories…"), Some("win.archives"));
    section.append(Some("_Export Repository…"), Some("win.export-repository"));
    section
}

/// Show the application window (reuse the active window when one exists).
pub fn present(app: &adw::Application, files: &[gio::File]) {
    if let Some(existing) = app.active_window() {
        if let Ok(window) = existing.downcast::<adw::ApplicationWindow>() {
            if !files.is_empty() {
                open_files(&window, files);
            }
            window.present();
            return;
        }
    }
    spawn_window(app, files);
}

/// Extra window (`app.new-window`; no menu item or Ctrl+N).
pub fn open_new_window(app: &adw::Application) {
    spawn_window(app, &[]);
}

fn github_token_saved_at_launch() -> bool {
    if cfg!(test) {
        return false;
    }
    matches!(
        crate::github::TokenStore::load(
            &crate::host::linux::common::github::LibsecretTokenStore::new()
        ),
        Ok(Some(_))
    )
}

pub(crate) fn spawn_window(app: &adw::Application, files: &[gio::File]) {
    close_guard::install_quit_action(app);
    install_picker_css();
    let settings = settings::load();
    let github_token_saved = github_token_saved_at_launch();

    let library_heading = gtk::Label::builder()
        .label("Repositories")
        .halign(gtk::Align::Start)
        .hexpand(true)
        .css_classes(["heading"])
        .build();
    let library_create_content = adw::ButtonContent::builder()
        .icon_name("folder-new-symbolic")
        .label("Create New")
        .build();
    let library_create_button = gtk::Button::builder()
        .halign(gtk::Align::End)
        .valign(gtk::Align::Center)
        .css_classes([
            "file-versions-text",
            "library-github-catalog",
            "library-create-repository",
        ])
        .build();
    library_create_button.set_child(Some(&library_create_content));
    library_create_button.set_tooltip_text(Some("Create New (Ctrl+Shift+N)"));
    library_create_button.update_property(&[gtk::accessible::Property::Label("Create New")]);
    let library_github_content = adw::ButtonContent::builder()
        .icon_name("github-symbolic")
        .label(crate::github::AccountChrome::CENTER_LABEL)
        .build();
    if !crate::github::github_signed_in(
        github_token_saved,
        &settings::load_github_login(settings.as_ref()),
    ) {
        library_github_content.set_icon_name("");
    }
    let library_github_button = gtk::Button::builder()
        .halign(gtk::Align::End)
        .valign(gtk::Align::Center)
        .action_name("win.github-catalog")
        .css_classes(["file-versions-text", "library-github-catalog"])
        .build();
    library_github_button.set_child(Some(&library_github_content));
    library_github_button.set_tooltip_text(Some("Repository Center (Ctrl+Shift+O)"));
    library_github_button.update_property(&[gtk::accessible::Property::Label(
        crate::github::AccountChrome::GITHUB_CENTER,
    )]);
    let library_heading_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    library_heading_row.set_hexpand(true);
    library_heading_row.append(&library_heading);
    library_heading_row.append(&library_create_button);
    library_heading_row.append(&library_github_button);
    let library_choose = gtk::Button::builder()
        .label("Change Repo Folder")
        .halign(gtk::Align::Center)
        .css_classes(["pill"])
        .build();
    let library_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    library_list.set_can_focus(true);
    let library_empty = gtk::Label::builder()
        .label("No Git repositories under this folder.")
        .wrap(true)
        .css_classes(["dim-label"])
        .build();
    let library_folders_heading = gtk::Label::builder()
        .label("Folders")
        .halign(gtk::Align::Start)
        .css_classes(["heading"])
        .build();
    library_folders_heading.set_visible(false);
    let library_folders = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    library_folders.set_can_focus(true);
    library_folders.set_visible(false);
    let library_section = gtk::Box::new(gtk::Orientation::Vertical, 6);
    library_section.set_hexpand(true);
    library_section.append(&library_heading_row);
    library_section.append(&library_list);
    library_section.append(&library_empty);
    library_section.append(&library_folders_heading);
    library_section.append(&library_folders);
    library_section.append(&library_choose);

    let picker_col = gtk::Box::new(gtk::Orientation::Vertical, 18);
    picker_col.set_margin_start(12);
    picker_col.set_margin_end(12);
    picker_col.set_margin_top(12);
    picker_col.set_margin_bottom(12);
    picker_col.append(&library_section);
    let picker_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .hexpand(true)
        .vexpand(true)
        .propagate_natural_width(false)
        .propagate_natural_height(true)
        .child(&picker_col)
        .build();
    let picker_panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    picker_panel.add_css_class("picker-dropdown");
    picker_panel.set_halign(gtk::Align::Start);
    picker_panel.set_valign(gtk::Align::Start);
    picker_panel.set_hexpand(false);
    picker_panel.set_vexpand(false);
    picker_panel.set_overflow(gtk::Overflow::Hidden);
    picker_panel.set_can_target(false);
    picker_panel.set_visible(false);
    picker_panel.set_can_focus(false);
    picker_panel.set_accessible_role(gtk::AccessibleRole::Group);
    picker_panel.update_relation(&[gtk::accessible::Relation::LabelledBy(&[
        library_heading.upcast_ref(),
        library_folders_heading.upcast_ref(),
    ])]);
    picker_panel.append(&picker_scroll);
    library_heading.set_accessible_role(gtk::AccessibleRole::Heading);
    library_heading.update_property(&[gtk::accessible::Property::Level(2)]);
    library_folders_heading.set_accessible_role(gtk::AccessibleRole::Heading);
    library_folders_heading.update_property(&[gtk::accessible::Property::Level(2)]);
    let empty = adw::StatusPage::builder()
        .title(APP_NAME)
        .description("Use the path button or Ctrl+O to choose a repository.")
        .icon_name(APP_ICON_SYMBOLIC)
        .build();

    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .show_separators(false)
        .css_classes(["boxed-list", "history-list"])
        .build();
    list.set_hexpand(true);
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .css_classes(["history-scroll"])
        .child(&list)
        .build();
    let changes_pending = gtk::Image::from_icon_name("media-record-symbolic");
    changes_pending.add_css_class("changes-pending-dot");
    changes_pending.set_pixel_size(8);
    changes_pending.set_visible(false);
    changes_pending.set_tooltip_text(Some("Uncommitted changes"));
    changes_pending.update_property(&[gtk::accessible::Property::Label("Uncommitted changes")]);
    let branch_dropdown = gtk::DropDown::builder()
        .model(&gtk::StringList::new(&[]))
        .enable_search(true)
        .valign(gtk::Align::Center)
        .hexpand(false)
        .visible(false)
        .tooltip_text("Local branches")
        .css_classes(["history-branch"])
        .build();
    branch_dropdown.update_property(&[gtk::accessible::Property::Label("Local branches")]);

    let github_home = build_github_home_pane();
    let changes = build_changes_pane(&scrolled, &changes_pending);
    changes
        .github_cover_stack
        .add_named(&github_home.account_scroll, Some("github"));
    let conflicts = build_conflicts_state();
    let sidebar_stack = gtk::Stack::new();
    sidebar_stack.add_named(&changes.lists, Some("changes"));
    sidebar_stack.set_visible_child_name("changes");
    let history_pane = adw::ToolbarView::new();
    history_pane.add_css_class("history-panel");
    history_pane.add_css_class("pane-rule-start");
    history_pane.set_content(Some(&sidebar_stack));

    let (history_title, history_body) = history_empty_copy();
    let preview_empty = adw::StatusPage::builder()
        .title(history_title)
        .description(history_body)
        .icon_name("view-paged-symbolic")
        .build();
    let opened_repo = Rc::new(RefCell::new(None::<PathBuf>));
    let preview = build_preview_pane(preview_empty, settings.as_ref(), opened_repo.clone());
    let editor = editor::EditorPane::new(settings.as_ref());
    changes.composer.set_visible(false);
    let content_host = gtk::Stack::new();
    content_host.add_named(&preview.stack, Some("preview"));
    let editor_slide = PreviewSlideLayout::inset();
    preview.set_editor_slide(editor_slide.clone());
    let editor_clip = wrap_preview_idle(&editor.stack, &editor_slide);
    content_host.add_named(&editor_clip, Some("editor"));
    let github_slide = PreviewSlideLayout::inset();
    let github_clip = wrap_preview_idle(&github_home.content, &github_slide);
    preview.add_content_slide(github_slide);
    content_host.add_named(&github_clip, Some("github"));
    content_host.set_visible_child_name("preview");
    let (
        tools_page,
        tools_tabs,
        tools_new_tab,
        tools_full,
        tools_sessions,
        tools_sessions_menu,
        tools_sessions_stack,
        tools_sessions_list,
    ) = build_tools_pane();
    let (tools_min, tools_max, tools_frac) = pane::tools_width_preset();
    let tools_split = adw::OverlaySplitView::builder()
        .sidebar(&tools_page)
        .content(&content_host)
        .sidebar_position(gtk::PackType::End)
        .collapsed(true)
        .show_sidebar(false)
        .enable_hide_gesture(false)
        .min_sidebar_width(tools_min)
        .max_sidebar_width(tools_max)
        .sidebar_width_fraction(tools_frac)
        .sidebar_width_unit(adw::LengthUnit::Px)
        .vexpand(true)
        .hexpand(true)
        .build();
    tools_split.add_css_class("tools-split");
    tools_split.add_css_class("pane-split");
    preview.set_slide_clock(tools_split.clone().upcast());
    preview.set_slide_wrap_hold(Rc::new({
        let editor = editor.clone();
        move |hold| editor.freeze_wrap_for_slide(hold)
    }));
    preview.set_slide_progress_hook(Rc::new({
        let editor = editor.clone();
        let editor_slide = editor_slide;
        move |progress| {
            // Native Split keeps the host full width so Preview can hold still
            // while Editor slides out with Tools. A narrow duo pins in
            // set_tools_progress after this inset write. Writing 0 here, before
            // that inset, restarts the Tools spring on the same clock.
            if editor.holds_preview_static() {
                editor_slide.set_progress(0.0);
            } else {
                editor_slide.set_progress(progress);
            }
            editor.set_tools_progress(progress);
        }
    }));
    editor.bind_tools_column({
        let preview = preview.clone();
        Rc::new(move || {
            let progress = preview.slide_progress.get();
            preview.apply_preview_slide(progress);
        })
    });
    tools_split_passthrough_preview(&tools_split);
    let (hist_min, hist_max, hist_frac) = sidebar_width_preset(git::SidebarMode::History);
    let split = adw::OverlaySplitView::builder()
        .sidebar(&history_pane)
        .content(&tools_split)
        .min_sidebar_width(hist_min)
        .max_sidebar_width(hist_max)
        .sidebar_width_fraction(hist_frac)
        .sidebar_width_unit(adw::LengthUnit::Px)
        .show_sidebar(true)
        .vexpand(true)
        .hexpand(true)
        .build();
    split.add_css_class("pane-split");

    let stack = gtk::Stack::new();
    stack.add_named(&empty, Some("empty"));
    stack.add_named(&split, Some("open"));
    stack.set_visible_child_name("empty");

    let commits = Rc::new(RefCell::new(Vec::<CommitInfo>::new()));
    let expanders = Rc::new(RefCell::new(Vec::<adw::ExpanderRow>::new()));
    let (history_tx, history_rx) = std::sync::mpsc::channel();
    let history_rx = Rc::new(RefCell::new(history_rx));
    let selected_file = Rc::new(RefCell::new(None::<gtk::ListBoxRow>));

    let path_label = gtk::Label::builder()
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .single_line_mode(true)
        .hexpand(!task_notice::path_done_dot_hugs_path_text())
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .css_classes(["heading", "header-repo-path"])
        .build();
    let path_done_dot = gtk::Image::from_icon_name("media-record-symbolic");
    path_done_dot.add_css_class("changes-pending-dot");
    path_done_dot.add_css_class("path-done-dot");
    path_done_dot.set_pixel_size(task_notice::PATH_DONE_DOT_PX);
    path_done_dot.set_halign(if task_notice::path_done_dot_align_end() {
        gtk::Align::End
    } else {
        gtk::Align::Center
    });
    path_done_dot.set_valign(if task_notice::path_done_dot_valign_center() {
        gtk::Align::Center
    } else {
        gtk::Align::Fill
    });
    path_done_dot.set_can_target(false);
    path_done_dot.set_visible(false);
    path_done_dot.set_tooltip_text(Some("Unviewed completed task"));
    path_done_dot.update_property(&[gtk::accessible::Property::Label("Unviewed completed task")]);
    let path_cluster = gtk::Box::new(
        gtk::Orientation::Horizontal,
        task_notice::PATH_DONE_DOT_GAP_PX,
    );
    path_cluster.set_hexpand(!task_notice::path_done_dot_hugs_path_text());
    path_cluster.set_halign(gtk::Align::Center);
    path_cluster.set_valign(gtk::Align::Center);
    path_cluster.append(&path_label);
    path_cluster.append(&path_done_dot);
    let island_repo = gtk::Label::builder()
        .css_classes(["heading"])
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .max_width_chars(24)
        .single_line_mode(true)
        .wrap(false)
        .halign(gtk::Align::Start)
        .build();
    let island_sep_a = gtk::Label::builder()
        .label("·")
        .css_classes(["dim-label"])
        .single_line_mode(true)
        .wrap(false)
        .build();
    let island_command = gtk::Label::builder()
        .css_classes(["monospace"])
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .hexpand(false)
        .single_line_mode(true)
        .wrap(false)
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .build();
    let island_sep_b = gtk::Label::builder()
        .label("·")
        .css_classes(["dim-label"])
        .single_line_mode(true)
        .wrap(false)
        .build();
    let island_duration = gtk::Label::builder()
        .css_classes(["numeric"])
        .ellipsize(gtk::pango::EllipsizeMode::None)
        .single_line_mode(true)
        .wrap(false)
        .halign(gtk::Align::Start)
        .build();
    let island_badge = gtk::Label::builder()
        .css_classes(["stash-files-count", "numeric"])
        .single_line_mode(true)
        .wrap(false)
        .visible(false)
        .build();
    let island_message = gtk::Label::builder()
        .css_classes(["heading"])
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .single_line_mode(true)
        .wrap(false)
        .hexpand(false)
        .halign(gtk::Align::Center)
        .visible(false)
        .build();
    let island_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    island_row.set_hexpand(false);
    island_row.set_halign(gtk::Align::Center);
    island_row.set_valign(gtk::Align::Center);
    island_row.append(&island_repo);
    island_row.append(&island_sep_a);
    island_row.append(&island_command);
    island_row.append(&island_sep_b);
    island_row.append(&island_duration);
    island_row.append(&island_message);
    island_row.append(&island_badge);
    let island_card_label = gtk::Label::builder()
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .halign(gtk::Align::Fill)
        .hexpand(true)
        .build();
    let island_card_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .propagate_natural_width(true)
        .propagate_natural_height(true)
        .child(&island_card_label)
        .build();
    let island_card_action = gtk::Button::new();
    island_card_action.set_visible(false);
    island_card_action.set_halign(gtk::Align::Start);
    let island_card_custom = gtk::Box::new(gtk::Orientation::Vertical, 0);
    island_card_custom.set_visible(false);
    let island_card_column = gtk::Box::new(gtk::Orientation::Vertical, 8);
    island_card_column.set_margin_top(12);
    island_card_column.set_margin_bottom(12);
    island_card_column.set_margin_start(12);
    island_card_column.set_margin_end(12);
    island_card_column.append(&island_card_scroll);
    island_card_column.append(&island_card_custom);
    island_card_column.append(&island_card_action);
    let island_card_ring = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    island_card_ring.add_css_class(PATH_BUTTON_HINT_CLASS);
    island_card_ring.add_css_class("header-island");
    island_card_ring.set_can_target(false);
    island_card_ring.set_hexpand(true);
    island_card_ring.set_vexpand(true);
    let island_card = gtk::Overlay::new();
    island_card.add_css_class("header-island-card");
    island_card.add_css_class("header-island");
    island_card.set_child(Some(&island_card_column));
    island_card.add_overlay(&island_card_ring);
    island_card.set_overflow(gtk::Overflow::Hidden);
    island_card.set_visible(false);
    island_card.set_can_target(false);
    island_card.set_halign(gtk::Align::Start);
    island_card.set_valign(gtk::Align::Start);
    let island_stack = gtk::Stack::new();
    island_stack.set_hhomogeneous(false);
    island_stack.set_vhomogeneous(true);
    island_stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    island_stack.set_transition_duration(200);
    island_stack.add_named(&path_cluster, Some("path"));
    island_stack.add_named(&island_row, Some("notice"));
    island_stack.set_visible_child_name("path");
    let path_button = gtk::ToggleButton::builder()
        .has_frame(false)
        .hexpand(false)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .can_shrink(false)
        .width_request(PATH_BUTTON_WIDTH_PX)
        .css_classes(["flat", "header-repo-path"])
        .focus_on_click(false)
        .child(&island_stack)
        .build();
    let path_hint = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    path_hint.add_css_class(PATH_BUTTON_HINT_CLASS);
    path_hint.set_can_target(false);
    path_hint.set_hexpand(true);
    path_hint.set_vexpand(true);
    path_hint.set_halign(gtk::Align::Fill);
    path_hint.set_valign(gtk::Align::Fill);
    path_hint.set_opacity(0.0);
    path_hint.set_visible(false);
    let path_host = gtk::Overlay::new();
    path_host.set_overflow(gtk::Overflow::Visible);
    path_host.set_hexpand(false);
    path_host.set_halign(gtk::Align::Center);
    path_host.set_child(Some(&path_button));
    path_host.add_overlay(&path_hint);
    let path_hint_anim = {
        let ring = path_hint.clone();
        let target = adw::CallbackAnimationTarget::new(move |value| {
            ring.set_opacity(value);
        });
        let anim = adw::TimedAnimation::new(
            &path_hint,
            PATH_HINT_OPACITY_DIM,
            PATH_HINT_OPACITY_BRIGHT,
            PATH_HINT_PULSE_MS,
            target,
        );
        anim.set_repeat_count(0);
        anim.set_alternate(true);
        anim.set_easing(adw::Easing::EaseInOutCubic);
        anim
    };
    path_button.update_property(&[
        gtk::accessible::Property::Label("Repository"),
        gtk::accessible::Property::HasPopup(true),
    ]);
    path_button.update_state(&[gtk::accessible::State::Expanded(Some(false))]);
    path_button.update_relation(&[gtk::accessible::Relation::Controls(&[
        picker_panel.upcast_ref()
    ])]);
    // CenterBox keeps the path button in the title slot without
    // stretching it (a GtkBox packed the button to the start).
    let title_wrap = gtk::CenterBox::new();
    title_wrap.set_hexpand(true);
    title_wrap.set_center_widget(Some(&path_host));
    let header = adw::HeaderBar::builder().title_widget(&title_wrap).build();
    bind_click_leaves_terminal(content_host.upcast_ref());
    bind_click_leaves_terminal(history_pane.upcast_ref());
    bind_click_leaves_terminal(header.upcast_ref());

    let menu = gio::Menu::new();
    let theme_section = gio::Menu::new();
    let theme_item = gio::MenuItem::new(None, None);
    theme_item.set_attribute_value("custom", Some(&"theme".to_variant()));
    theme_section.append_item(&theme_item);
    menu.append_section(None, &theme_section);

    let file_section = gio::Menu::new();
    file_section.append_item(&chrome::accel_item(
        "_Open Repository",
        "win.open-repository-list",
        "<Control>o",
    ));
    file_section.append(Some("_Close Repository"), Some("win.close-repository"));
    let print = chrome::accel_item("_Print", "win.print-markdown", "<Control>p");
    print.set_icon(&gtk::gio::ThemedIcon::new("document-print-symbolic"));
    file_section.append_item(&print);
    menu.append_section(None, &file_section);

    let account_menu = gio::Menu::new();
    fill_account_menu(&account_menu, settings.as_ref(), github_token_saved);
    menu.append_section(None, &account_menu);

    let archive_section = main_menu_archive_section();
    menu.append_section(None, &archive_section);

    let window_section = gio::Menu::new();
    let fullscreen_item = chrome::accel_item("_Fullscreen", "win.fullscreen", "F11");
    fullscreen_item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
    window_section.append_item(&fullscreen_item);
    let leave_fs_item = chrome::accel_item("_Leave Fullscreen", "win.unfullscreen", "F11");
    leave_fs_item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
    window_section.append_item(&leave_fs_item);
    menu.append_section(None, &window_section);

    let prefs_section = gio::Menu::new();
    prefs_section.append_item(&chrome::accel_item(
        "_Preferences",
        "win.preferences",
        "<Control>comma",
    ));
    prefs_section.append(Some("_Keyboard Shortcuts"), Some("win.show-help-overlay"));
    prefs_section.append(Some(&format!("_About {APP_NAME}")), Some("app.about"));
    menu.append_section(None, &prefs_section);

    let menu_button = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .menu_model(&menu)
        .primary(true)
        .tooltip_text(chrome::tooltip_with_shortcut("Main Menu", "F10"))
        .build();
    if let Some(popover) = menu_button.popover() {
        if let Ok(popover) = popover.downcast::<gtk::PopoverMenu>() {
            popover.add_child(&theme::selector(), "theme");
        }
    }
    let restore = gtk::Button::builder()
        .icon_name("view-restore-symbolic")
        .tooltip_text(chrome::tooltip_with_shortcut("Leave Fullscreen", "F11"))
        .action_name("win.unfullscreen")
        .has_frame(false)
        .visible(false)
        .build();
    let history_toggle = gtk::ToggleButton::builder()
        .icon_name("sidebar-show-symbolic")
        .tooltip_text(chrome::tooltip_with_shortcuts(
            "Sidebar",
            &["<Control>bracketleft", "F9"],
        ))
        .active(true)
        .visible(false)
        .build();
    history_toggle.connect_toggled(clone!(
        #[strong]
        split,
        move |button| {
            if split.shows_sidebar() != button.is_active() {
                split.set_show_sidebar(button.is_active());
            }
        }
    ));
    split.connect_show_sidebar_notify(clone!(
        #[weak]
        history_toggle,
        move |split| {
            if history_toggle.is_active() != split.shows_sidebar() {
                history_toggle.set_active(split.shows_sidebar());
            }
        }
    ));
    let fetch = gio::SimpleAction::new("fetch", None);
    fetch.set_enabled(false);
    let push = gio::SimpleAction::new("push", None);
    push.set_enabled(false);
    let close_repository = gio::SimpleAction::new("close-repository", None);
    close_repository.set_enabled(false);
    let export_repository = gio::SimpleAction::new("export-repository", None);
    export_repository.set_enabled(false);
    let archives_action = gio::SimpleAction::new("archives", None);
    let archive_action = gio::SimpleAction::new("archive", None);
    archive_action.set_enabled(false);
    let archive_close_action = gio::SimpleAction::new("archive-close", None);
    archive_close_action.set_enabled(false);
    let delete_repository = gio::SimpleAction::new("delete-repository", None);
    delete_repository.set_enabled(false);
    let save_file = gio::SimpleAction::new("save-file", None);
    save_file.set_enabled(false);
    let undo = gio::SimpleAction::new("undo", None);
    undo.set_enabled(false);
    let redo = gio::SimpleAction::new("redo", None);
    redo.set_enabled(false);
    let toggle_history = gio::SimpleAction::new("toggle-history", None);
    toggle_history.set_enabled(false);
    toggle_history.connect_activate(clone!(
        #[strong]
        split,
        move |_, _| split.set_show_sidebar(!split.shows_sidebar())
    ));
    let show_changes = gio::SimpleAction::new("show-changes", None);
    show_changes.set_enabled(false);
    let show_history = gio::SimpleAction::new("show-history", None);
    show_history.set_enabled(false);
    let show_github = gio::SimpleAction::new("show-github", None);
    show_github.set_enabled(false);
    // Parked GitHub-section action (nav-v1). Kept so GitHubHomePane buttons stay wired.
    let github_catalog = gio::SimpleAction::new("github-catalog", None);
    github_catalog.set_enabled(true);
    let github_open_repo = gio::SimpleAction::new("github-open-repo", None);
    github_open_repo.set_enabled(false);
    let github_compare = gio::SimpleAction::new("github-compare", None);
    github_compare.set_enabled(false);
    let github_new_pr = gio::SimpleAction::new("github-new-pr", None);
    github_new_pr.set_enabled(false);
    let github_refresh_repos = gio::SimpleAction::new("github-refresh-repos", None);
    github_refresh_repos.set_enabled(false);
    let github_refresh = gio::SimpleAction::new("github-refresh", None);
    github_refresh.set_enabled(true);
    let github_create_repo = gio::SimpleAction::new("github-create-repo", None);
    github_create_repo.set_enabled(false);
    let github_refresh_pulls = gio::SimpleAction::new("github-refresh-pulls", None);
    github_refresh_pulls.set_enabled(false);
    let github_refresh_issues = gio::SimpleAction::new("github-refresh-issues", None);
    github_refresh_issues.set_enabled(false);
    let github_open_pull = gio::SimpleAction::new("github-open-pull", None);
    github_open_pull.set_enabled(false);

    let commit_action = gio::SimpleAction::new("commit", None);
    commit_action.set_enabled(false);
    let stage_all_action = gio::SimpleAction::new("stage-all", None);
    stage_all_action.set_enabled(false);
    let unstage_all_action = gio::SimpleAction::new("unstage-all", None);
    unstage_all_action.set_enabled(false);
    header.pack_start(&history_toggle);
    header.pack_start(&branch_dropdown);
    header.pack_end(&restore);
    header.pack_end(&menu_button);
    let tools_toggle = gtk::ToggleButton::builder()
        .icon_name("sidebar-show-right-symbolic")
        .tooltip_text(chrome::tooltip_with_shortcuts(
            "Tools pane",
            &["<Control>bracketright", "F4"],
        ))
        .active(false)
        .visible(false)
        .build();
    let toggle_tools = gio::SimpleAction::new("toggle-tools", None);
    toggle_tools.set_enabled(false);
    let new_tools_tab = gio::SimpleAction::new("new-tools-tab", None);
    new_tools_tab.set_enabled(false);
    let close_tools_tab = gio::SimpleAction::new("close-tools-tab", None);
    close_tools_tab.set_enabled(false);
    let cycle_tools_session = gio::SimpleAction::new("cycle-tools-session", None);
    cycle_tools_session.set_enabled(false);
    header.pack_end(&tools_toggle);

    let toolbar = adw::ToolbarView::new();
    toolbar.set_top_bar_style(adw::ToolbarStyle::Raised);
    let load_bar = gtk::ProgressBar::new();
    load_bar.set_valign(gtk::Align::End);
    load_bar.set_halign(gtk::Align::Fill);
    load_bar.set_vexpand(false);
    load_bar.set_hexpand(true);
    load_bar.set_height_request(3);
    load_bar.set_can_target(false);
    load_bar.set_show_text(false);
    load_bar.add_css_class("file-load-bar");
    load_bar.set_opacity(0.0);
    load_bar.set_visible(false);
    load_bar.update_property(&[gtk::accessible::Property::Label("Loading file")]);
    let header_host = gtk::Overlay::new();
    header_host.set_child(Some(&header));
    header_host.add_overlay(&load_bar);
    toolbar.add_top_bar(&header_host);
    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&stack));
    toolbar.set_content(Some(&toast_overlay));

    let picker_host = gtk::Overlay::new();
    picker_host.set_child(Some(&toolbar));
    editor.bind_menu_host(&picker_host);
    preview.version_menu.bind_host(&picker_host);
    picker_host.add_overlay(&picker_panel);

    let selected_branch = Rc::new(RefCell::new(None::<String>));
    let ignore_branch = Rc::new(Cell::new(false));
    let reload = HistoryReload {
        list: list.clone(),
        stack: stack.clone(),
        overlay: toast_overlay.clone(),
        header: header.clone(),
        header_host: header_host.clone(),
        load_bar: load_bar.clone(),
        refusal_toast: Rc::new(RefCell::new(None)),
        #[cfg(test)]
        last_load_toast: Rc::new(RefCell::new(None)),
        path_label: path_label.clone(),
        path_button: path_button.clone(),
        path_hint: path_hint.clone(),
        path_hint_anim: path_hint_anim.clone(),
        path_done_dot: path_done_dot.clone(),
        picker_host: picker_host.clone(),
        picker_panel: picker_panel.clone(),
        picker_scroll: picker_scroll.clone(),
        picker_open: Rc::new(Cell::new(false)),
        picker_nav_cursor: Rc::new(Cell::new(None)),
        picker_typeahead: Rc::new(RefCell::new(String::new())),
        picker_typeahead_at: Rc::new(Cell::new(None)),
        picker_alloc: Rc::new(Cell::new(None)),
        picker_target_h: Rc::new(Cell::new(1)),
        picker_anim: Rc::new(RefCell::new(None)),
        picker_anim_gen: Rc::new(Cell::new(0)),
        account_menu: account_menu.clone(),
        github_sign_in_busy: Rc::new(Cell::new(false)),
        github_sign_in_repair: Rc::new(Cell::new(false)),
        github_token_saved: Rc::new(Cell::new(github_token_saved)),
        library_list: library_list.clone(),
        library_create_button: library_create_button.clone(),
        library_github_button: library_github_button.clone(),
        library_folders: library_folders.clone(),
        library_folders_heading: library_folders_heading.clone(),
        library_choose: library_choose.clone(),
        library_empty: library_empty.clone(),
        library_monitors: Rc::new(RefCell::new(Vec::new())),
        library_hint_debounce: Rc::new(RefCell::new(None)),
        library_cache_gen: Rc::new(Cell::new(0)),
        library_cache_poll: Rc::new(RefCell::new(None)),
        library_hints: Rc::new(RefCell::new(Vec::new())),
        library_session_dots: Rc::new(RefCell::new(Vec::new())),
        library_github_marks: Rc::new(RefCell::new(Vec::new())),
        settings: settings.clone(),
        opened_repo: opened_repo.clone(),
        repo_views: Rc::new(RefCell::new(HashMap::new())),
        stored: commits.clone(),
        history_ready: Rc::new(Cell::new(false)),
        pending_status: Rc::new(RefCell::new(None)),
        expanders: expanders.clone(),
        history_filled: Rc::new(RefCell::new(HashSet::new())),
        history_window: Rc::new(Cell::new((0, 0))),
        history_open: Rc::new(Cell::new(None)),
        history_open_extra: Rc::new(Cell::new(0)),
        history_row_height: Rc::new(Cell::new(0)),
        history_scroll_bound: Rc::new(Cell::new(false)),
        history_window_lock: Rc::new(Cell::new(false)),
        history_tx: history_tx.clone(),
        history_gen: Rc::new(Cell::new(0)),
        history_exhausted: Rc::new(Cell::new(true)),
        history_inflight: Rc::new(Cell::new(false)),
        history_reveal_id: Rc::new(RefCell::new(None)),
        history_reveal_retried: Rc::new(Cell::new(false)),
        history_scroll_pin: Rc::new(Cell::new(None)),
        preview: preview.clone(),
        editor: editor.clone(),
        selected_file: selected_file.clone(),
        history_cursor: Rc::new(Cell::new(None)),
        branches: branch_dropdown.clone(),
        selected_branch: selected_branch.clone(),
        ignore_branch: ignore_branch.clone(),
        changes: changes.clone(),
        conflicts: conflicts.clone(),
        split: split.clone(),
        tools_split: tools_split.clone(),
        tools_mode: Rc::new(Cell::new(ToolsPaneMode::Hidden)),
        tools_tabs: tools_tabs.clone(),
        tools_park: adw::TabView::new(),
        tools_tab_serial: Rc::new(Cell::new(0)),
        tools_repo_last: Rc::new(RefCell::new(HashMap::new())),
        tools_ignore_tabs: Rc::new(Cell::new(false)),
        tools_live_pty: Rc::new(Cell::new(0)),
        new_tools_tab: new_tools_tab.clone(),
        close_tools_tab: close_tools_tab.clone(),
        tools_sessions: tools_sessions.clone(),
        tools_sessions_menu: tools_sessions_menu.clone(),
        tools_sessions_stack: tools_sessions_stack.clone(),
        tools_sessions_list: tools_sessions_list.clone(),
        cycle_tools_session: cycle_tools_session.clone(),
        tools_session_hold: Rc::new(Cell::new(false)),
        tools_session_mru: Rc::new(RefCell::new(Vec::new())),
        tools_active: Rc::new(RefCell::new(HashSet::new())),
        tools_shell_pid: Rc::new(RefCell::new(HashMap::new())),
        tools_busy: Rc::new(RefCell::new(HashSet::new())),
        tools_busy_tick: Rc::new(RefCell::new(None)),
        tools_busy_content: Rc::new(RefCell::new(None)),
        tools_output_at: Rc::new(RefCell::new(HashMap::new())),
        tools_fg_sample: Rc::new(RefCell::new(HashMap::new())),
        tools_busy_since: Rc::new(RefCell::new(HashMap::new())),
        tools_busy_cmd: Rc::new(RefCell::new(HashMap::new())),
        tools_complete_media: Rc::new(RefCell::new(None)),
        tools_unseen_complete: Rc::new(RefCell::new(HashSet::new())),
        island_stack: island_stack.clone(),
        island_row: island_row.clone(),
        island_repo: island_repo.clone(),
        island_command: island_command.clone(),
        island_duration: island_duration.clone(),
        island_badge: island_badge.clone(),
        island_sep_a: island_sep_a.clone(),
        island_sep_b: island_sep_b.clone(),
        island_message: island_message.clone(),
        island_card: island_card.clone(),
        island_card_ring: island_card_ring.clone(),
        island_card_label: island_card_label.clone(),
        island_card_action: island_card_action.clone(),
        island_card_scroll: island_card_scroll.clone(),
        island_card_custom: island_card_custom.clone(),
        island_card_anim: Rc::new(RefCell::new(None)),
        island_card_gen: Rc::new(Cell::new(0)),
        island_card_delay: Rc::new(RefCell::new(None)),
        island_card_interest: Rc::new(RefCell::new(None)),
        island_over_button: Rc::new(Cell::new(false)),
        island_over_card: Rc::new(Cell::new(false)),
        island_focus_button: Rc::new(Cell::new(false)),
        island_focus_card: Rc::new(Cell::new(false)),
        island_timeout_secs: Rc::new(Cell::new(4)),
        island_target_w: Rc::new(Cell::new(PATH_BUTTON_WIDTH_PX)),
        island_queue: Rc::new(RefCell::new(Vec::new())),
        island_toast_sink: adw::ToastOverlay::new(),
        island_anim: Rc::new(RefCell::new(None)),
        island_anim_gen: Rc::new(Cell::new(0)),
        island_collapse: Rc::new(RefCell::new(None)),
        island_guard: Rc::new(Cell::new(false)),
        tools_toggle: tools_toggle.clone(),
        tools_full: tools_full.clone(),
        tools_expanded: Rc::new(Cell::new(false)),
        toggle_tools: toggle_tools.clone(),
        toggle_tools_expanded: session::new_disabled_action("toggle-tools-expanded"),
        ignore_tools: Rc::new(Cell::new(false)),
        tools_extent_sig: Rc::new(Cell::new(0)),
        tools_width_tick: Rc::new(Cell::new(false)),
        tools_defer_open_rest: Rc::new(Cell::new(false)),
        tools_clamp_px: Rc::new(Cell::new(measure_tools_clamp_px(tools_split.upcast_ref()))),
        tools_wide_room: Rc::new(Cell::new(false)),
        tools_deployed_width: Rc::new(Cell::new(0)),
        compare_collapsed: Rc::new(RefCell::new(None)),
        open_tools_when_wide: Rc::new(Cell::new(settings::open_tools_when_wide(settings.as_ref()))),
        tools_wide_closed_latch: Rc::new(Cell::new(false)),
        sidebar_stack: sidebar_stack.clone(),
        content_host: content_host.clone(),
        sidebar_mode: Rc::new(Cell::new(git::SidebarMode::History)),
        changes_pending: changes_pending.clone(),
        history_toggle: history_toggle.clone(),
        toggle_history: toggle_history.clone(),
        show_changes: show_changes.clone(),
        show_history: show_history.clone(),
        show_github: show_github.clone(),
        show_files_tab: session::new_disabled_action("show-files-tab"),
        filter_files: session::new_disabled_action("filter-files"),
        show_github_tab: session::new_disabled_action("show-github-tab"),
        show_history_tab: session::new_disabled_action("show-history-tab"),
        show_github_account: session::new_disabled_action("show-github-account"),
        github_catalog: github_catalog.clone(),
        github_open_repo: github_open_repo.clone(),
        github_compare: github_compare.clone(),
        github_new_pr: github_new_pr.clone(),
        github_refresh_repos: github_refresh_repos.clone(),
        github_refresh: github_refresh.clone(),
        github_create_repo: github_create_repo.clone(),
        github_refresh_pulls: github_refresh_pulls.clone(),
        github_refresh_issues: github_refresh_issues.clone(),
        github_open_pull: github_open_pull.clone(),
        github_repos: Rc::new(RefCell::new(Vec::new())),
        github_installation_count: Rc::new(Cell::new(0)),
        github_repos_inflight: Rc::new(Cell::new(false)),
        github_repos_fetch_gen: Rc::new(Cell::new(0)),
        github_repos_network_ok: Rc::new(Cell::new(false)),
        clone_owner: Rc::new(RefCell::new(None)),
        clone_progress_open: Rc::new(Cell::new(false)),
        clone_queue: Rc::new(RefCell::new(
            crate::library::clone_queue::CloneQueue::default(),
        )),
        clone_record_busy: std::sync::Arc::new(std::sync::Mutex::new(
            std::collections::HashSet::new(),
        )),
        github_catalog_list: Rc::new(RefCell::new(None)),
        github_catalog_empty: Rc::new(RefCell::new(None)),
        github_catalog_pane: Rc::new(RefCell::new(None)),
        github_catalog_dialog: Rc::new(RefCell::new(None)),
        github_catalog_stack: Rc::new(RefCell::new(None)),
        github_catalog_footer: Rc::new(RefCell::new(None)),
        github_archive_center: Rc::new(RefCell::new(None)),
        github_reveal_catalog_after_warmup: Rc::new(Cell::new(false)),
        github_catalog_locals: Rc::new(RefCell::new(HashMap::new())),
        github_catalog_selected: Rc::new(RefCell::new(None)),
        github_catalog_row_quiet: Rc::new(Cell::new(false)),
        github_catalog_create_name: Rc::new(RefCell::new(None)),
        github_catalog_create_keep_origin: Rc::new(Cell::new(false)),
        publish_dialog_open: Rc::new(Cell::new(false)),
        github_catalog_about_edit_key: Rc::new(RefCell::new(None)),
        github_catalog_about: Rc::new(RefCell::new(HashMap::new())),
        github_catalog_about_fetched: Rc::new(RefCell::new(HashSet::new())),
        github_catalog_about_gen: Rc::new(Cell::new(0)),
        github_catalog_about_inflight: Rc::new(Cell::new(false)),
        github_catalog_about_inflight_slug: Rc::new(RefCell::new(None)),
        github_catalog_update_gen: Rc::new(Cell::new(0)),
        github_catalog_sync_checked: Rc::new(RefCell::new(HashSet::new())),
        github_unreachable_clones: Rc::new(RefCell::new(HashSet::new())),
        github_catalog_sync_gen: Rc::new(Cell::new(0)),
        github_catalog_sync_inflight: Rc::new(RefCell::new(None)),
        github_catalog_sync_pending: Rc::new(RefCell::new(None)),
        github_catalog_sync_facts: Rc::new(RefCell::new(HashMap::new())),
        center_row_status: Rc::new(RefCell::new(Vec::new())),
        center_row_status_gen: Rc::new(Cell::new(0)),
        center_row_status_poll: Rc::new(RefCell::new(None)),
        github_catalog_focus_idle: Rc::new(RefCell::new(None)),
        github_catalog_panel_cache: Rc::new(RefCell::new(HashMap::new())),
        github_catalog_primary: Rc::new(RefCell::new(crate::github::GithubCatalogPrimary::None)),
        github_catalog_refresh_pulse: Rc::new(RefCell::new(None)),
        github_pulls: Rc::new(RefCell::new(Vec::new())),
        github_pulls_loaded: Rc::new(Cell::new(false)),
        github_pulls_repo: Rc::new(RefCell::new(None)),
        github_selected_pull: Rc::new(RefCell::new(None)),
        github_issues: Rc::new(RefCell::new(Vec::new())),
        github_issues_loaded: Rc::new(Cell::new(false)),
        github_issues_repo: Rc::new(RefCell::new(None)),
        github_selected_issue: Rc::new(RefCell::new(None)),
        github_about: Rc::new(RefCell::new(None)),
        github_about_loaded: Rc::new(Cell::new(false)),
        github_about_fetched: Rc::new(Cell::new(false)),
        github_about_inflight: Rc::new(Cell::new(false)),
        github_about_fetch_gen: Rc::new(Cell::new(0)),
        github_about_repo: Rc::new(RefCell::new(None)),
        github_about_bound: Rc::new(Cell::new(false)),
        github_home: github_home.clone(),
        history_nav_fresh: Rc::new(Cell::new(false)),
        commit_action: commit_action.clone(),
        stage_all_action: stage_all_action.clone(),
        unstage_all_action: unstage_all_action.clone(),
        fetch: fetch.clone(),
        push: push.clone(),
        push_pulse: Rc::new(RefCell::new(None)),
        repo_busy: repo_busy::RepoBusy::default(),
        create_push_popup: Rc::new(RefCell::new(None)),
        close_repository: close_repository.clone(),
        export_repository: export_repository.clone(),
        export_busy: Rc::new(Cell::new(false)),
        restore_busy: Rc::new(Cell::new(false)),
        restored_folder: Rc::new(RefCell::new(None)),
        archives_action: archives_action.clone(),
        archive_action: archive_action.clone(),
        archive_close_action: archive_close_action.clone(),
        delete_repository: delete_repository.clone(),
        archive_state: archive_freshness::archive_state_cell(),
        archive_freshness_gen: Rc::new(Cell::new(0)),
        archive_freshness_inflight: Rc::new(Cell::new(false)),
        archive_freshness_pending: Rc::new(Cell::new(false)),
        archive_writing: Rc::new(Cell::new(false)),
        archive_quit: Arc::new(AtomicBool::new(false)),
        close_approved: Rc::new(Cell::new(false)),
        close_pending: Rc::new(Cell::new(false)),
        archive_push_due: Rc::new(RefCell::new(BTreeMap::new())),
        archive_push_timer: Rc::new(RefCell::new(None)),
        archive_idle_timer: Rc::new(RefCell::new(None)),
        archive_push_held: Rc::new(Cell::new(false)),
        archive_idle_held: Rc::new(Cell::new(false)),
        save_file: save_file.clone(),
        undo: undo.clone(),
        redo: redo.clone(),
        monitors: Rc::new(RefCell::new(Vec::new())),
        worktree_watches: Rc::new(RefCell::new(HashMap::new())),
        worktree_watch_capped: Rc::new(Cell::new(false)),
        debounce: Rc::new(RefCell::new(None)),
        files_debounce: Rc::new(RefCell::new(None)),
        files_pending: Rc::new(RefCell::new(Vec::new())),
        excludes_watch: Rc::new(RefCell::new(None)),
        excludes_rules_pending: Rc::new(Cell::new(false)),
        refreshing: Rc::new(Cell::new(false)),
        refresh_pending: Rc::new(Cell::new(false)),
        status_inflight: Rc::new(Cell::new(false)),
        status_inflight_gen: Rc::new(Cell::new(0)),
        status_pending: Rc::new(Cell::new(false)),
        status_gen: Rc::new(Cell::new(0)),
        status_fingerprint: Rc::new(Cell::new(0)),
        status_fingerprint_set: Rc::new(Cell::new(false)),
        status_poll: Rc::new(RefCell::new(None)),
        status_apply_poll: Rc::new(RefCell::new(None)),
        #[cfg(test)]
        status_gate: Arc::new(StatusGate::new()),
        ignore_set: Rc::new(RefCell::new(None)),
        git_dirs: Rc::new(RefCell::new(None)),
        git_excludes_gen: Rc::new(Cell::new(0)),
        git_excludes: Rc::new(RefCell::new(None)),
        git_excludes_poll: Rc::new(RefCell::new(None)),
        git_config_debounce: Rc::new(RefCell::new(None)),
    };
    #[cfg(test)]
    center_open::stash_test_reload(&reload);
    repo_panel::connect_repo_panel(
        &reload.github_home.panel,
        clone!(
            #[strong]
            reload,
            move |action, path| {
                repo_panel::dispatch_repo_panel(&reload, action, path);
            }
        ),
    );
    repo_panel::connect_card_menu(&reload.github_home.panel, &reload);
    let account_mark = reload.github_home.account_freshness.clone();
    let account_click = account_mark.clone();
    archive_freshness::connect_archive_state_button(&account_mark, move |action, _path| {
        if action != archive_freshness::ArchiveIconAction::Options {
            return;
        }
        let account_click = account_click.clone();
        glib::idle_add_local_once(move || {
            archive_popover::popup(&account_click);
        });
    });
    card_archive_menu::connect_open_archive(
        &reload.github_home.account_archive_menu,
        reload.github_home.account_freshness.worktree.clone(),
        &reload,
    );
    card_archive_menu::connect_auto_update(
        &reload.github_home.account_archive_menu,
        &reload.github_home.account_freshness.popover,
        reload.github_home.account_freshness.worktree.clone(),
        &reload,
    );
    wire_reload(&reload, &tools_new_tab);
    reload.preview.bind_edit_in_files(&reload);
    glib::timeout_add_local(
        std::time::Duration::from_millis(20),
        clone!(
            #[strong]
            reload,
            #[strong]
            history_rx,
            move || {
                loop {
                    match history_rx.borrow_mut().try_recv() {
                        Ok(event) => apply_history_page_event(&reload, event),
                        Err(std::sync::mpsc::TryRecvError::Empty) => break,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            return glib::ControlFlow::Break;
                        }
                    }
                }
                glib::ControlFlow::Continue
            }
        ),
    );

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(crate::identity::running_app_name(
            crate::identity::devel_requested(),
        ))
        .content(&picker_host)
        .default_width(1120)
        .default_height(640)
        .build();
    wire_window(&reload, &window, &menu_button, &header, &restore, files);

    window.present();
}

#[cfg(test)]
pub(crate) mod git_excludes_route {
    pub(crate) use super::center_open::test_reload;
    pub(crate) use super::repo_watch::{
        apply_git_excludes_answer, cached_git_excludes_path, load_history, stop_status_poll,
    };
}
