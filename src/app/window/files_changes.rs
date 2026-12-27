//! files changes helpers for the window shell.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[cfg(test)]
use std::sync::atomic::Ordering;

use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::glib::prelude::IsA;
use gtk::prelude::{
    ButtonExt, Cast, EventControllerExt, GestureExt, GtkWindowExt, TextBufferExt, TextViewExt,
    ToggleButtonExt, WidgetExt,
};

use super::*;
use crate::chrome;
use crate::git::{self};
use crate::github::{self, TokenStore};
use crate::settings;
use crate::workdir;

use super::session::{ChangesPane, ConflictsPane, HistoryReload, StashReview, TreeScrollHold};

pub(crate) use crate::github::sync_graph::{
    change_section_margins, change_section_shows, composer_inputs_enabled, composer_shows,
    discard_all_body, discard_all_heading, discard_unstaged_body, discard_unstaged_heading,
    discard_unstaged_tooltip, format_stash_file_size, github_changes_show_work, github_sync_graph,
    github_uncommitted_mark, stash_batch_conflict_question, stash_drop_heading,
    stash_drop_path_body, stash_file_conflict_question,
};
#[cfg(test)]
pub(crate) use crate::github::sync_graph::{
    stash_drop_body, stash_pop_body, stash_pop_heading, unstash_all_body, unstash_all_heading,
    ChangeSectionShows, CHANGE_SECTION_GAP,
};

const COMMIT_SUBJECT_FIELD: &str = "Commit subject";
const COMMIT_COMMENT_FIELD: &str = "Commit comment";
/// Yellow caution mark on the Conflicts heading.
pub(crate) const CONFLICT_CAUTION_ICON: &str = "dialog-warning-symbolic";
/// Shown in the disabled commit box while any file is conflicted.
pub(crate) const CONFLICT_COMMIT_NOTICE: &str = "Resolve conflicts to commit.";

/// One line in place of Unstaged and Staged while conflicts are open.
#[must_use]
pub(crate) fn pending_commit_label(count: usize) -> String {
    format!("Files Pending Commit ({count})")
}

/// Non-conflict paths that still have an unstaged or staged change.
#[must_use]
pub(crate) fn files_pending_commit(entries: &[git::StatusEntry]) -> usize {
    entries
        .iter()
        .filter(|entry| {
            !change_entry_is_conflict(entry) && (entry.unstaged.is_some() || entry.staged.is_some())
        })
        .count()
}

fn change_entry_is_conflict(entry: &git::StatusEntry) -> bool {
    entry.staged == Some(git::StatusKind::Conflicted)
        || entry.unstaged == Some(git::StatusKind::Conflicted)
}

/// Rows kept above and below the viewport. Matches History's overscan.
pub(crate) const CHANGE_OVERSCAN: usize = 24;
/// Painted rows when the list has not been allocated yet.
pub(crate) const CHANGE_VISIBLE_FALLBACK: usize = 16;
/// Stand-in row height until a real file row is measured.
pub(crate) const CHANGE_ROW_FALLBACK: i32 = 32;
/// Section header until the widget has a height.
const CHANGE_HEADER_FALLBACK: i32 = 36;
/// Discard-all / Stash-all bar until the widget has a height.
const CHANGE_BAR_FALLBACK: i32 = 34;

/// Half-open indexes to instantiate. `visible_count == 0` paints nothing.
#[must_use]
pub(crate) fn change_file_window(
    first_visible: usize,
    visible_count: usize,
    overscan: usize,
    stored_len: usize,
) -> std::ops::Range<usize> {
    if stored_len == 0 || visible_count == 0 {
        return 0..0;
    }
    super::history_list::history_window_range(first_visible, visible_count, overscan, stored_len)
}

/// File-row indexes that intersect the viewport, plus overscan.
/// A list that sits more than `overscan` rows outside the viewport paints nothing.
#[must_use]
pub(crate) fn change_list_span(
    origin: f64,
    scroll_y: f64,
    page: f64,
    row_px: f64,
    len: usize,
) -> std::ops::Range<usize> {
    match list_anchor(origin, scroll_y, page, row_px, len) {
        None => 0..0,
        Some((first, visible)) => change_file_window(first, visible, CHANGE_OVERSCAN, len),
    }
}

fn github_account_button() -> (gtk::Button, gtk::Image) {
    let label = gtk::Label::builder()
        .label(github::AccountChrome::REPOSITORY_MANAGEMENT)
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["heading"])
        .build();
    let arrow = gtk::Image::from_icon_name(github_account_arrow_icon(false));
    arrow.set_pixel_size(12);
    arrow.set_valign(gtk::Align::Center);
    arrow.add_css_class("change-github-account-arrow");
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    inner.set_valign(gtk::Align::Center);
    inner.append(&label);
    inner.append(&arrow);
    let button = gtk::Button::builder()
        .child(&inner)
        .has_frame(false)
        .halign(gtk::Align::Start)
        .action_name("win.show-github-account")
        .tooltip_text("Repository Management (Ctrl+Shift+G)")
        .css_classes(["flat", "heading", "change-github-account"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(
        github::AccountChrome::REPOSITORY_MANAGEMENT,
    )]);
    (button, arrow)
}

/// Refresh icon at the far right of the **Repository Management** header.
/// Shown only while that page is open.
#[must_use]
pub(crate) fn github_account_refresh_visible(open: bool) -> bool {
    open
}

/// Disclosure arrow. Down while the account page is closed; up while it is open.
#[must_use]
pub(crate) fn github_account_arrow_icon(open: bool) -> &'static str {
    if open {
        "pan-up-symbolic"
    } else {
        "pan-down-symbolic"
    }
}

/// The account page can close when it is open and the worktree has files to commit.
#[must_use]
pub(crate) fn github_account_retracts(open: bool, has_commit_items: bool) -> bool {
    open && has_commit_items
}

/// Uncommitted paths are items to commit. A linked clone has none.
#[must_use]
pub(crate) fn github_account_has_commit_items(reload: &HistoryReload) -> bool {
    let dirty = reload
        .changes
        .last
        .borrow()
        .clone()
        .is_some_and(|status| !status_commit_clean(reload, &status));
    github::github_commit_items_present(dirty, commits_allowed(reload))
}

fn stash_files_toggle() -> (gtk::ToggleButton, gtk::Label) {
    let count = gtk::Label::builder()
        .label("0")
        .css_classes(["stash-files-count"])
        .visible(false)
        .build();
    let title = gtk::Label::builder()
        .label("Stashed")
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    inner.set_valign(gtk::Align::Center);
    inner.append(&title);
    inner.append(&count);
    let button = gtk::ToggleButton::builder()
        .child(&inner)
        .has_frame(false)
        .tooltip_text("Stashed files")
        .css_classes(["flat", "heading", "change-stash-files"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label("Stashed files")]);
    (button, count)
}

pub(crate) fn build_changes_pane(
    history_scroll: &gtk::ScrolledWindow,
    changes_pending: &gtk::Image,
) -> ChangesPane {
    let none_open = gtk::Button::builder()
        .label("Open Repository…")
        .halign(gtk::Align::Center)
        .action_name("win.open-repository")
        .css_classes(["pill", "suggested-action"])
        .build();
    let none = adw::StatusPage::builder()
        .title("Changes")
        .description("Open a local Git repository to stage files and commit.")
        .icon_name("document-edit-symbolic")
        .child(&none_open)
        .build();
    let undo_commit_clean = gtk::Button::builder()
        .label("Undo last commit")
        .halign(gtk::Align::Center)
        .css_classes(["pill", "change-undo-commit"])
        .build();
    undo_commit_clean.update_property(&[gtk::accessible::Property::Label("Undo last commit")]);
    let (stash_files_clean, stash_files_count_clean) = stash_files_toggle();
    stash_files_clean.set_halign(gtk::Align::Center);
    let clean_actions = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    clean_actions.set_halign(gtk::Align::Center);
    clean_actions.append(&undo_commit_clean);
    clean_actions.append(&stash_files_clean);
    let clean = adw::StatusPage::builder()
        .title("No local changes")
        .description("The working tree matches the current commit.")
        .icon_name("emblem-ok-symbolic")
        .child(&clean_actions)
        .build();

    let unstaged = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .show_separators(false)
        .css_classes(["history-list", "repo-tree", "changes-files"])
        .build();
    unstaged.set_hexpand(true);
    let staged = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .show_separators(false)
        .css_classes(["history-list", "repo-tree", "changes-files"])
        .build();
    staged.set_hexpand(true);
    let conflicts = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .show_separators(false)
        .css_classes(["history-list", "repo-tree", "changes-files"])
        .build();
    conflicts.set_hexpand(true);
    let stashes = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .show_separators(false)
        .css_classes(["history-list", "repo-tree", "changes-files"])
        .build();
    stashes.set_hexpand(true);
    let stash_icon = gtk::Image::from_icon_name("document-revert-rtl-symbolic");
    stash_icon.set_pixel_size(16);
    stash_icon.add_css_class("change-stash-icon");
    let stash_label = gtk::Label::new(Some("Stash all"));
    let stash_inner = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    stash_inner.set_halign(gtk::Align::End);
    stash_inner.append(&stash_icon);
    stash_inner.append(&stash_label);
    let stash_save = gtk::Button::builder()
        .child(&stash_inner)
        .valign(gtk::Align::Center)
        .halign(gtk::Align::End)
        .has_frame(false)
        .tooltip_text("Stash all staged files")
        .css_classes(["flat", "heading", "change-stash"])
        .build();
    stash_save.update_property(&[gtk::accessible::Property::Label("Stash all staged files")]);
    let stage_all = gtk::Button::builder()
        .label("Stage all")
        .valign(gtk::Align::Center)
        .has_frame(false)
        .action_name("win.stage-all")
        .tooltip_text(chrome::tooltip_with_shortcut(
            "Stage all unstaged files",
            "<Control>plus",
        ))
        .css_classes(["flat", "heading", "change-stage-all"])
        .build();
    stage_all.update_property(&[gtk::accessible::Property::Label("Stage all")]);
    let unstage_all = gtk::Button::builder()
        .label("Unstage all")
        .valign(gtk::Align::Center)
        .has_frame(false)
        .action_name("win.unstage-all")
        .tooltip_text(chrome::tooltip_with_shortcut(
            "Unstage all staged files",
            "<Control>minus",
        ))
        .css_classes(["flat", "heading", "change-stage-all"])
        .build();
    unstage_all.update_property(&[gtk::accessible::Property::Label("Unstage all")]);
    let unstaged_wrap = changes_section(
        "Unstaged",
        &unstaged,
        Some(stage_all.upcast_ref()),
        Some("changes-unstaged"),
        None,
    );
    let discard_icon = gtk::Image::from_icon_name("edit-clear-all-symbolic");
    discard_icon.set_pixel_size(16);
    discard_icon.add_css_class("change-stash-icon");
    let discard_label = gtk::Label::builder()
        .label("Discard all")
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    let discard_inner = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    discard_inner.set_halign(gtk::Align::End);
    discard_inner.append(&discard_icon);
    discard_inner.append(&discard_label);
    let discard_all = gtk::Button::builder()
        .child(&discard_inner)
        .valign(gtk::Align::Center)
        .halign(gtk::Align::End)
        .has_frame(false)
        .tooltip_text("Discard all unstaged files")
        .css_classes(["flat", "heading", "change-discard-all"])
        .build();
    discard_all.update_property(&[gtk::accessible::Property::Label(
        "Discard all unstaged files",
    )]);
    let discard_bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    discard_bar.add_css_class("change-stash-bar");
    discard_bar.set_hexpand(true);
    let discard_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    discard_spacer.set_hexpand(true);
    discard_bar.append(&discard_spacer);
    discard_bar.append(&discard_all);
    unstaged_wrap.append(&discard_bar);
    let staged_wrap = changes_section(
        "Staged",
        &staged,
        Some(unstage_all.upcast_ref()),
        Some("changes-staged"),
        None,
    );
    let stash_bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    stash_bar.add_css_class("change-stash-bar");
    stash_bar.set_hexpand(true);
    let stash_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    stash_spacer.set_hexpand(true);
    stash_bar.append(&stash_spacer);
    stash_bar.append(&stash_save);
    staged_wrap.append(&stash_bar);
    let caution = conflict_caution_icon();
    let conflicts_wrap = changes_section(
        "Conflicts",
        &conflicts,
        None,
        Some("changes-conflicts"),
        Some(caution.upcast_ref()),
    );
    let unstash_icon = gtk::Image::from_icon_name("document-revert-symbolic");
    unstash_icon.set_pixel_size(16);
    unstash_icon.add_css_class("change-stash-icon");
    let unstash_label = gtk::Label::builder()
        .label("Unstash all")
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    let unstash_inner = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    unstash_inner.set_halign(gtk::Align::End);
    unstash_inner.append(&unstash_icon);
    unstash_inner.append(&unstash_label);
    let stash_pop_all = gtk::Button::builder()
        .child(&unstash_inner)
        .valign(gtk::Align::Center)
        .halign(gtk::Align::End)
        .has_frame(false)
        .tooltip_text("Unstash all saved files")
        .css_classes(["flat", "heading", "change-stash-unstash-all"])
        .build();
    stash_pop_all.update_property(&[gtk::accessible::Property::Label("Unstash all saved files")]);
    let stash_wrap = changes_section("Stashed files", &stashes, None, Some("changes-stash"), None);
    let unstash_bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    unstash_bar.add_css_class("change-stash-bar");
    unstash_bar.set_hexpand(true);
    let unstash_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    unstash_spacer.set_hexpand(true);
    unstash_bar.append(&unstash_spacer);
    unstash_bar.append(&stash_pop_all);
    stash_wrap.append(&unstash_bar);

    let lists = gtk::Box::new(gtk::Orientation::Vertical, 0);
    lists.add_css_class("changes-lists");
    lists.set_hexpand(true);
    lists.set_vexpand(true);
    let pending_label = gtk::Label::builder()
        .label(pending_commit_label(0))
        .halign(gtk::Align::Start)
        .hexpand(true)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["heading"])
        .build();
    let pending_header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    pending_header.add_css_class("changes-section-header");
    pending_header.set_hexpand(true);
    pending_header.append(&pending_label);
    let pending_wrap = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pending_wrap.add_css_class("changes-pending");
    pending_wrap.set_hexpand(true);
    pending_wrap.set_visible(false);
    pending_wrap.append(&pending_header);
    lists.append(&conflicts_wrap);
    lists.append(&pending_wrap);
    lists.append(&unstaged_wrap);
    lists.append(&staged_wrap);
    let lists_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .css_classes(["history-scroll"])
        .child(&lists)
        .build();
    let files = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .show_separators(false)
        .css_classes(["history-list", "repo-tree"])
        .build();
    files.set_hexpand(true);
    let files_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .css_classes(["history-scroll"])
        .child(&files)
        .build();
    let files_empty_title = gtk::Label::builder()
        .label(workdir::FILES_EMPTY_TITLE)
        .css_classes(["title-4"])
        .wrap(true)
        .justify(gtk::Justification::Center)
        .halign(gtk::Align::Center)
        .can_target(false)
        .build();
    let files_empty_body = gtk::Label::builder()
        .label(workdir::FILES_EMPTY_BODY)
        .css_classes(["dim-label"])
        .wrap(true)
        .justify(gtk::Justification::Center)
        .halign(gtk::Align::Center)
        .can_target(false)
        .build();
    let files_empty = gtk::Box::new(gtk::Orientation::Vertical, 8);
    files_empty.add_css_class("files-empty");
    files_empty.set_halign(gtk::Align::Center);
    files_empty.set_valign(gtk::Align::Center);
    files_empty.set_margin_start(16);
    files_empty.set_margin_end(16);
    files_empty.set_can_target(false);
    files_empty.set_visible(false);
    files_empty.append(&files_empty_title);
    files_empty.append(&files_empty_body);
    files_empty.update_property(&[gtk::accessible::Property::Label(&format!(
        "{}. {}",
        workdir::FILES_EMPTY_TITLE,
        workdir::FILES_EMPTY_BODY
    ))]);
    let files_host = gtk::Overlay::new();
    files_host.set_vexpand(true);
    files_host.set_hexpand(true);
    files_host.set_child(Some(&files_scroll));
    files_host.add_overlay(&files_empty);
    let tab_files = gtk::ToggleButton::builder()
        .label(workdir::TAB_FILES)
        .hexpand(true)
        .css_classes(["flat"])
        .build();
    tab_files.set_active(true);
    tab_files.set_tooltip_text(Some(&chrome::tooltip_with_shortcut(
        workdir::TAB_FILES,
        "<Control>1",
    )));
    tab_files.update_property(&[gtk::accessible::Property::Label(workdir::TAB_FILES)]);
    let github_tab_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    github_tab_row.set_halign(gtk::Align::Center);
    github_tab_row.set_hexpand(true);
    github_tab_row.append(changes_pending);
    github_tab_row.append(&gtk::Label::new(Some(workdir::TAB_GITHUB)));
    let tab_commits = gtk::ToggleButton::builder()
        .child(&github_tab_row)
        .hexpand(true)
        .css_classes(["flat"])
        .build();
    tab_commits.set_group(Some(&tab_files));
    tab_commits.set_tooltip_text(Some(&chrome::tooltip_with_shortcut(
        workdir::TAB_GITHUB,
        "<Control>2",
    )));
    tab_commits.update_property(&[gtk::accessible::Property::Label(workdir::TAB_GITHUB)]);
    let tab_history = gtk::ToggleButton::builder()
        .label(workdir::TAB_HISTORY)
        .hexpand(true)
        .css_classes(["flat"])
        .build();
    tab_history.set_group(Some(&tab_files));
    tab_history.set_tooltip_text(Some(&chrome::tooltip_with_shortcut(
        workdir::TAB_HISTORY,
        "<Control>3",
    )));
    tab_history.update_property(&[gtk::accessible::Property::Label(workdir::TAB_HISTORY)]);
    let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tabs.add_css_class("linked");
    tabs.add_css_class("repo-tabs");
    tabs.set_hexpand(true);
    tabs.set_homogeneous(true);
    tabs.append(&tab_files);
    tabs.append(&tab_commits);
    tabs.append(&tab_history);
    let new_file = gtk::Button::builder()
        .icon_name("document-new-symbolic")
        .has_frame(false)
        .tooltip_text(chrome::tooltip_with_shortcut("New file", "<Control>n"))
        .css_classes(["flat", "circular"])
        .build();
    new_file.update_property(&[gtk::accessible::Property::Label("New file")]);
    let new_folder = gtk::Button::builder()
        .icon_name("folder-new-symbolic")
        .has_frame(false)
        .tooltip_text(chrome::tooltip_with_shortcut(
            "New folder",
            "<Control><Shift>n",
        ))
        .css_classes(["flat", "circular"])
        .build();
    new_folder.update_property(&[gtk::accessible::Property::Label("New folder")]);
    let delete_file = gtk::Button::builder()
        .icon_name("user-trash-symbolic")
        .has_frame(false)
        .tooltip_text(chrome::tooltip_with_shortcut("Delete", "Delete"))
        .css_classes(["flat", "circular"])
        .build();
    delete_file.update_property(&[gtk::accessible::Property::Label("Delete")]);
    let repo_tree_sync = gtk::ToggleButton::builder()
        .icon_name("system-search-symbolic")
        .has_frame(false)
        .tooltip_text(chrome::tooltip_with_shortcut(
            "Repository search",
            "<Control><Alt>f",
        ))
        .css_classes(["flat", "circular"])
        .build();
    repo_tree_sync.set_widget_name("repo-tree-sync");
    repo_tree_sync.update_property(&[gtk::accessible::Property::Label("Repository search")]);
    let tree_paste = gio::SimpleAction::new("paste", None);
    let tree_menu_new_file = gio::SimpleAction::new("new-file", None);
    let tree_menu_new_folder = gio::SimpleAction::new("new-folder", None);
    let tree_menu_tracking = gio::SimpleAction::new("tracking", None);
    let tree_filter = gtk::SearchEntry::builder()
        .placeholder_text("Filter files")
        .hexpand(true)
        .css_classes(["repo-tree-filter"])
        .build();
    tree_filter.update_property(&[gtk::accessible::Property::Label("Filter files")]);
    tree_filter.set_tooltip_text(Some(&chrome::tooltip_with_shortcut(
        "Filter by path words or globs such as *.md",
        "<Control><Shift>f",
    )));
    let tree_icons = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tree_icons.set_halign(gtk::Align::End);
    tree_icons.append(&repo_tree_sync);
    tree_icons.append(&new_file);
    tree_icons.append(&new_folder);
    let tree_actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    tree_actions.add_css_class("repo-tree-actions");
    tree_actions.set_hexpand(true);
    tree_actions.append(&tree_filter);
    tree_actions.append(&tree_icons);
    let tab_bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    tab_bar.add_css_class("repo-tab-bar");
    tab_bar.set_hexpand(true);
    tab_bar.append(&tabs);

    let subject = gtk::TextView::builder()
        .wrap_mode(gtk::WrapMode::WordChar)
        .accepts_tab(false)
        .hexpand(true)
        .top_margin(COMPOSER_SUBJECT_INSET_TOP)
        .bottom_margin(COMPOSER_SUBJECT_INSET_BOTTOM)
        .left_margin(COMPOSER_INSET_START)
        .right_margin(COMPOSER_INSET_END)
        .css_classes(["changes-composer-field"])
        .build();
    subject.update_property(&[gtk::accessible::Property::Label(COMMIT_SUBJECT_FIELD)]);
    crate::spell::attach(&subject);
    install_subject_overflow_tag(&subject.buffer());
    let subject_ph = composer_placeholder(
        COMMIT_SUBJECT_FIELD,
        false,
        COMPOSER_SUBJECT_INSET_TOP,
        COMPOSER_SUBJECT_INSET_BOTTOM,
    );
    let subject_host = composer_field_overlay(&subject, &subject_ph);
    let subject_edit = composer_suggest_button();
    subject_host.set_hexpand(true);
    subject_host.add_overlay(&subject_edit);
    bind_composer_placeholder(&subject, &subject_ph);
    bind_suggestion_button(
        &subject_edit,
        &subject,
        &subject_ph,
        COMMIT_SUBJECT_FIELD,
        "subject",
    );

    let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
    sep.add_css_class("changes-composer-sep");

    let body = gtk::TextView::builder()
        .wrap_mode(gtk::WrapMode::WordChar)
        .accepts_tab(false)
        .hexpand(true)
        .top_margin(COMPOSER_COMMENT_INSET_TOP)
        .bottom_margin(COMPOSER_COMMENT_INSET_BOTTOM)
        .left_margin(COMPOSER_INSET_START)
        .right_margin(COMPOSER_INSET_END)
        .css_classes(["changes-composer-field", "changes-commit-body"])
        .build();
    body.update_property(&[gtk::accessible::Property::Label(COMMIT_COMMENT_FIELD)]);
    crate::spell::attach(&body);
    let body_ph = composer_placeholder(
        COMMIT_COMMENT_FIELD,
        true,
        COMPOSER_COMMENT_INSET_TOP,
        COMPOSER_COMMENT_INSET_BOTTOM,
    );
    let body_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .propagate_natural_height(true)
        .min_content_height(COMPOSER_BODY_MIN_PX)
        .max_content_height(COMPOSER_BODY_MAX_PX)
        .hexpand(true)
        .child(&body)
        .build();
    let commit = gtk::Button::builder()
        .label("Commit")
        .action_name("win.commit")
        .css_classes(["suggested-action", "changes-composer-commit"])
        .halign(gtk::Align::End)
        .valign(gtk::Align::End)
        .sensitive(false)
        .tooltip_text(chrome::tooltip_with_shortcut(
            "Commit staged files",
            "<Control>Return",
        ))
        .build();
    let body_host = gtk::Overlay::new();
    let body_edit = composer_suggest_button();
    body_host.set_hexpand(true);
    body_host.set_child(Some(&body_scroll));
    body_host.add_overlay(&body_ph);
    body_host.add_overlay(&commit);
    body_host.add_overlay(&body_edit);
    bind_composer_placeholder(&body, &body_ph);
    bind_suggestion_button(&body_edit, &body, &body_ph, COMMIT_COMMENT_FIELD, "comment");

    wire_composer_focus(&subject, &body);

    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("changes-composer-card");
    card.append(&subject_host);
    card.append(&sep);
    card.append(&body_host);

    let notice_icon = gtk::Image::from_icon_name(CONFLICT_CAUTION_ICON);
    notice_icon.set_pixel_size(16);
    notice_icon.set_valign(gtk::Align::Center);
    notice_icon.add_css_class("changes-conflict-caution");
    let notice_label = gtk::Label::builder()
        .label(CONFLICT_COMMIT_NOTICE)
        .halign(gtk::Align::Start)
        .hexpand(true)
        .wrap(true)
        .xalign(0.0)
        .css_classes(["changes-composer-conflict"])
        .build();
    let composer_notice = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    composer_notice.add_css_class("changes-composer-conflict");
    composer_notice.set_visible(false);
    composer_notice.append(&notice_icon);
    composer_notice.append(&notice_label);

    let composer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    composer.add_css_class("changes-composer");
    composer.set_margin_start(12);
    composer.set_margin_end(12);
    composer.set_margin_top(4);
    composer.set_margin_bottom(8);
    composer.append(&composer_notice);
    composer.append(&card);

    let undo_commit = gtk::Button::builder()
        .label("Undo last commit")
        .halign(gtk::Align::Start)
        .has_frame(false)
        .tooltip_text("Undo the last unpublished commit")
        .css_classes(["flat", "heading", "change-undo-commit"])
        .build();
    undo_commit.update_property(&[gtk::accessible::Property::Label("Undo last commit")]);
    let (stash_files, stash_files_count) = stash_files_toggle();
    stash_files.set_halign(gtk::Align::End);
    let undo_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    undo_bar.set_margin_start(12);
    undo_bar.set_margin_end(12);
    undo_bar.set_margin_top(4);
    undo_bar.set_hexpand(true);
    undo_bar.append(&undo_commit);
    let undo_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    undo_spacer.set_hexpand(true);
    undo_bar.append(&undo_spacer);
    undo_bar.append(&stash_files);

    let files_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    files_page.set_vexpand(true);
    files_page.set_hexpand(true);
    files_page.append(&tree_actions);
    let repo_search_parameters = gtk::ScrolledWindow::new();
    repo_search_parameters.set_widget_name("repo-search-parameters");
    repo_search_parameters.add_css_class("repo-search-parameters");
    repo_search_parameters.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    repo_search_parameters.set_propagate_natural_height(false);
    repo_search_parameters.set_propagate_natural_width(false);
    repo_search_parameters.set_vexpand(true);
    repo_search_parameters.set_hexpand(true);
    let repo_search_cover = gtk::Stack::new();
    repo_search_cover.set_widget_name("repo-search-cover");
    repo_search_cover.set_hhomogeneous(false);
    repo_search_cover.set_vhomogeneous(false);
    repo_search_cover.set_vexpand(true);
    repo_search_cover.set_hexpand(true);
    repo_search_cover.set_transition_duration(STASH_FILES_TRANSITION_MS);
    repo_search_cover.add_named(&files_host, Some("files"));
    repo_search_cover.add_named(&repo_search_parameters, Some("parameters"));
    repo_search_cover.set_visible_child_name("files");
    files_page.append(&repo_search_cover);
    let tree_menu = gtk::PopoverMenu::from_model(Some(&gio::Menu::new()));
    tree_menu.set_autohide(workdir::tree_menu_autohide());
    tree_menu.set_has_arrow(true);
    match workdir::tree_menu_position() {
        workdir::TreeMenuSide::Right => tree_menu.set_position(gtk::PositionType::Right),
    }
    tree_menu.set_parent(&files_page);
    let change_menu = gtk::PopoverMenu::from_model(Some(&gio::Menu::new()));
    change_menu.set_autohide(false);
    change_menu.set_has_arrow(true);
    change_menu.set_position(gtk::PositionType::Right);

    let stash_files_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .css_classes(["history-scroll"])
        .child(&stash_wrap)
        .build();
    let changes_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    changes_page.set_vexpand(true);
    changes_page.set_hexpand(true);
    changes_page.append(&lists_scroll);
    changes_page.append(&composer);
    let stash_files_stack = gtk::Stack::new();
    stash_files_stack.set_vexpand(true);
    stash_files_stack.set_hexpand(true);
    stash_files_stack.set_hhomogeneous(false);
    stash_files_stack.set_vhomogeneous(true);
    stash_files_stack.set_transition_duration(STASH_FILES_TRANSITION_MS);
    stash_files_stack.set_transition_type(stash_files_stack_transition(true));
    stash_files_stack.add_named(&changes_page, Some("changes"));
    stash_files_stack.add_named(&stash_files_scroll, Some("stashed"));
    change_menu.set_parent(&stash_files_stack);
    stash_files_stack.set_visible_child_name("changes");
    let (github_account, github_account_arrow) = github_account_button();
    let publish_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    publish_bar.set_margin_start(12);
    publish_bar.set_margin_end(12);
    publish_bar.set_margin_top(4);
    publish_bar.set_hexpand(true);
    publish_bar.set_valign(gtk::Align::Center);
    publish_bar.set_visible(false);
    let github_account_refresh = gtk::Button::builder()
        .icon_name(github::GITHUB_CATALOG_REFRESH_ICON)
        .has_frame(false)
        .halign(gtk::Align::End)
        .valign(gtk::Align::Center)
        .action_name("win.github-refresh")
        .tooltip_text(crate::chrome::tooltip_with_shortcuts(
            "Refresh",
            &["<Control>r", "F5"],
        ))
        .css_classes(["flat", "change-github-account-refresh"])
        .visible(false)
        .build();
    github_account_refresh.update_property(&[gtk::accessible::Property::Label("Refresh")]);
    // The gap takes the free width so the icon stays at the far right.
    let github_account_gap = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    github_account_gap.set_hexpand(true);
    publish_bar.append(&github_account);
    publish_bar.append(&github_account_gap);
    publish_bar.append(&github_account_refresh);
    // Cover only the file lists. Undo last commit and Stashed stay below it.
    let github_body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    github_body.set_vexpand(true);
    github_body.set_hexpand(true);
    github_body.append(&stash_files_stack);
    let github_cover_stack = gtk::Stack::new();
    github_cover_stack.add_css_class("github-account-cover");
    github_cover_stack.set_vexpand(true);
    github_cover_stack.set_hexpand(true);
    github_cover_stack.set_hhomogeneous(false);
    github_cover_stack.set_vhomogeneous(true);
    github_cover_stack.set_transition_duration(STASH_FILES_TRANSITION_MS);
    github_cover_stack.set_transition_type(github_account_stack_transition(true));
    github_cover_stack.add_named(&github_body, Some("body"));
    github_cover_stack.set_visible_child_name("body");
    let commits_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    commits_page.set_vexpand(true);
    commits_page.set_hexpand(true);
    commits_page.append(&publish_bar);
    commits_page.append(&github_cover_stack);
    commits_page.append(&undo_bar);

    let history_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    history_page.set_vexpand(true);
    history_page.set_hexpand(true);
    history_page.append(history_scroll);

    let inner = gtk::Stack::new();
    inner.add_named(&files_page, Some("files"));
    inner.add_named(&commits_page, Some("commits"));
    inner.add_named(&history_page, Some("history"));
    inner.set_visible_child_name("files");

    let pane = adw::ToolbarView::new();
    pane.set_content(Some(&inner));
    debug_assert!(workdir::tabs_row_is_switcher_only());
    pane.add_top_bar(&tab_bar);

    let pick = adw::StatusPage::builder()
        .title("Stage files")
        .description("Stage or unstage paths in the sidebar, then commit.")
        .icon_name("document-edit-symbolic")
        .build();
    let work = adw::ToolbarView::new();
    work.add_css_class("changes-panel");
    work.set_content(Some(&pick));

    let stack = gtk::Stack::new();
    stack.add_named(&none, Some("none"));
    stack.add_named(&clean, Some("clean"));
    stack.add_named(&work, Some("work"));
    stack.set_visible_child_name("none");

    ChangesPane {
        stack,
        lists: pane,
        unstaged,
        staged,
        conflicts,
        stashes,
        unstaged_wrap,
        staged_wrap,
        conflicts_wrap,
        pending_wrap,
        pending_label,
        stash_wrap,
        stash_save,
        stash_pop_all,
        discard_all,
        stash_bound: Rc::new(Cell::new(false)),
        stash_files,
        stash_files_clean,
        stash_files_count,
        stash_files_count_clean,
        stash_files_stack,
        github_cover_stack,
        stash_files_open: Rc::new(Cell::new(false)),
        stash_files_bound: Rc::new(Cell::new(false)),
        stash_files_syncing: Rc::new(Cell::new(false)),
        stash_current: Rc::new(RefCell::new(None)),
        stash_listing: Rc::new(RefCell::new(Vec::new())),
        stash_review: Rc::new(RefCell::new(None)),
        stash_review_continue: Rc::new(Cell::new(false)),
        stash_compare_bound: Rc::new(Cell::new(false)),
        undo_commit,
        undo_commit_clean,
        github_account_auto: Rc::new(Cell::new(false)),
        undo_bar,
        publish_bar,
        github_account,
        github_account_arrow,
        github_account_refresh,
        github_account_open: Rc::new(Cell::new(false)),
        github_account_bound: Rc::new(Cell::new(false)),
        undo_bound: Rc::new(Cell::new(false)),
        composer,
        composer_notice,
        subject,
        subject_placeholder: subject_ph,
        subject_suggest: subject_edit,
        body,
        comment_placeholder: body_ph,
        comment_suggest: body_edit,
        comment_scroll: body_scroll,
        commit,
        last: Rc::new(RefCell::new(None)),
        current: Rc::new(RefCell::new(None)),
        change_picks: Rc::new(RefCell::new(Vec::new())),
        change_menu,
        change_menu_bound: Rc::new(Cell::new(false)),
        cursor: Rc::new(RefCell::new(None)),
        tab: Rc::new(Cell::new(workdir::RepoTab::Repository)),
        tab_user: Rc::new(Cell::new(false)),
        ignore_tab: Rc::new(Cell::new(false)),
        inner,
        files,
        files_empty,
        tab_files,
        tab_commits,
        tab_history,
        tab_bar,
        files_page,
        repo_search_cover,
        new_file,
        new_folder,
        delete_file,
        repo_tree_sync,
        tree_paste,
        tree_menu_new_file,
        tree_menu_new_folder,
        tree_menu_tracking,
        tree_menu,
        tree_menu_rel: Rc::new(RefCell::new(None)),
        expanded: Rc::new(RefCell::new(HashSet::new())),
        tree_cursor: Rc::new(RefCell::new(None)),
        tree_current: Rc::new(RefCell::new(None)),
        tree_open_click: Rc::new(RefCell::new(None)),
        tree_picks: Rc::new(RefCell::new(Vec::new())),
        venv_cache: Rc::new(RefCell::new(workdir::VenvCache::default())),
        tucked_dim: Rc::new(RefCell::new(None)),
        tree_rows: Rc::new(RefCell::new(Vec::new())),
        tree_source_paths: Rc::new(RefCell::new(None)),
        tree_source_base: Rc::new(RefCell::new(None)),
        tree_typeahead: Rc::new(RefCell::new(String::new())),
        tree_typeahead_at: Rc::new(Cell::new(None)),
        tree_scroll: Rc::new(TreeScrollHold::new()),
        tree_filter,
        tree_index: Rc::new(RefCell::new(Vec::new())),
        tree_index_ready: Rc::new(Cell::new(false)),
        tree_index_inflight: Rc::new(Cell::new(false)),
        tree_index_gen: Rc::new(Cell::new(0)),
        tree_filter_queued: Rc::new(Cell::new(false)),
        repo_tree_linked: Rc::new(Cell::new(false)),
        files_link_keep: Rc::new(RefCell::new(None)),
        files_link_filter_on: Rc::new(Cell::new(false)),
        repo_name_echo: Rc::new(Cell::new(false)),
        repo_sync_hold: Rc::new(Cell::new(false)),
        clipboard: Rc::new(RefCell::new(Vec::new())),
        clip_from_app: Rc::new(Cell::new(false)),
        files_delete_undo: Rc::new(RefCell::new(Vec::new())),
        tree_drag_source: Rc::new(RefCell::new(None)),
        tree_drag_cancelled: Rc::new(Cell::new(false)),
        folder_tally_gen: Rc::new(Cell::new(0)),
        folder_tally_rel: Rc::new(RefCell::new(None)),
        folder_tally_repo: Rc::new(RefCell::new(None)),
        folder_tally_child: Rc::new(RefCell::new(None)),
        file_size_rels: Rc::new(RefCell::new(Vec::new())),
        selection_tally: Rc::new(RefCell::new(None)),
        properties_tally_gen: Rc::new(Cell::new(0)),
        properties_text: Rc::new(RefCell::new(None)),
        repo_tally_gen: Rc::new(Cell::new(0)),
        repo_tally_repo: Rc::new(RefCell::new(None)),
        repo_tally_child: Rc::new(RefCell::new(None)),
        repo_tally_cache: Rc::new(RefCell::new(None)),
        repo_find_name: Rc::new(RefCell::new(String::new())),
        repo_find_line_kind: Rc::new(Cell::new(crate::workdir::RepoLineKind::Length)),
        repo_find_longest: Rc::new(Cell::new(crate::workdir::REPO_FIND_LONGEST_DEFAULT)),
        repo_find_lines: Rc::new(Cell::new(crate::workdir::REPO_FIND_LINES_DEFAULT)),
        repo_find_size_kind: Rc::new(Cell::new(crate::workdir::RepoSizeKind::Bytes)),
        repo_find_min_bytes: Rc::new(Cell::new(0)),
        repo_find_min_characters: Rc::new(Cell::new(0)),
        repo_find_sort: Rc::new(Cell::new(crate::workdir::RepoFindSort::Modified)),
        repo_find_deep_sort: Rc::new(Cell::new(None)),
        repo_find_deep_latched: Rc::new(Cell::new(false)),
        repo_find_date_sort: Rc::new(Cell::new(None)),
        repo_search_widgets: Rc::new(RefCell::new(None)),
        repo_find_hits: Rc::new(RefCell::new(Vec::new())),
        repo_find_window: Rc::new(Cell::new((0, 0))),
        repo_find_window_lock: Rc::new(Cell::new(false)),
        repo_find_selected: Rc::new(RefCell::new(String::new())),
        repo_find_scroll_bound: Rc::new(Cell::new(false)),
        repo_find_row_px: Rc::new(Cell::new(52)),
        repo_find_from: Rc::new(RefCell::new(String::new())),
        repo_find_to: Rc::new(RefCell::new(String::new())),
        repo_find_deep: Rc::new(RefCell::new(String::new())),
        repo_find_type_gen: Rc::new(Cell::new(0)),
        repo_deep_gen: Rc::new(Cell::new(0)),
        repo_deep_child: Rc::new(RefCell::new(None)),
        repo_deep_hits: Rc::new(RefCell::new(None)),
        repo_load_dialog: Rc::new(RefCell::new(None)),
        change_rows: Rc::new(RefCell::new(session::ChangeRowModels::default())),
        change_window_lock: Rc::new(Cell::new(false)),
        change_scroll_bound: Rc::new(Cell::new(false)),
        change_row_px: Rc::new(Cell::new(CHANGE_ROW_FALLBACK)),
        change_scroll_gen: Rc::new(Cell::new(0)),
        line_stats: Rc::new(RefCell::new(HashMap::new())),
        line_stat_gen: Rc::new(Cell::new(0)),
        line_stat_poll: Rc::new(RefCell::new(None)),
        compress: Rc::new(RefCell::new(None)),
    }
}

fn conflict_caution_icon() -> gtk::Image {
    let icon = gtk::Image::from_icon_name(CONFLICT_CAUTION_ICON);
    icon.set_pixel_size(16);
    icon.set_valign(gtk::Align::Center);
    icon.set_tooltip_text(Some(CONFLICT_COMMIT_NOTICE));
    icon.add_css_class("changes-conflict-caution");
    icon.update_property(&[gtk::accessible::Property::Label(CONFLICT_COMMIT_NOTICE)]);
    icon
}

pub(crate) fn changes_section(
    title: &str,
    list: &gtk::ListBox,
    trailing: Option<&gtk::Widget>,
    css_class: Option<&str>,
    mark: Option<&gtk::Widget>,
) -> gtk::Box {
    let heading = gtk::Label::builder()
        .label(title)
        .halign(gtk::Align::Start)
        .hexpand(mark.is_none())
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["heading"])
        .build();
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    header.add_css_class("changes-section-header");
    header.set_valign(gtk::Align::Center);
    header.set_hexpand(true);
    header.append(&heading);
    if let Some(mark) = mark {
        header.append(mark);
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        header.append(&spacer);
    }
    if let Some(trailing) = trailing {
        header.append(trailing);
    }
    let wrap = gtk::Box::new(gtk::Orientation::Vertical, 0);
    wrap.set_hexpand(true);
    wrap.set_overflow(gtk::Overflow::Hidden);
    if let Some(class) = css_class {
        wrap.add_css_class(class);
    }
    wrap.append(&header);
    wrap.append(list);
    wrap
}

pub(crate) fn show_tree_context(
    reload: &HistoryReload,
    rel: Option<&Path>,
    is_dir: bool,
    parent: &impl IsA<gtk::Widget>,
    x: f64,
    y: f64,
) {
    reload
        .changes
        .tree_menu_rel
        .replace(rel.map(Path::to_path_buf));
    super::files_tree::highlight_tree_place(reload);
    let in_picks = rel.is_some_and(|path| {
        reload
            .changes
            .tree_picks
            .borrow()
            .iter()
            .any(|pick| pick == path)
    });
    let selected = if in_picks {
        reload.changes.tree_picks.borrow().len()
    } else {
        usize::from(rel.is_some())
    };
    let target = workdir::tree_menu_target(rel.is_some(), is_dir, selected);
    sync_tree_paste_enabled(reload);
    let pinned = rel.is_some_and(|path| !is_dir && reload.editor.worklist_has_pin(path));
    let locked_dir = if selected >= 2 {
        let picks = reload.changes.tree_picks.borrow();
        !picks.is_empty()
            && picks
                .iter()
                .all(|path| crate::worktree::mgr::files_dir_locked(path))
    } else {
        rel.is_some_and(crate::worktree::mgr::files_dir_locked)
    };
    let folder_has_children = match (rel, is_dir) {
        (Some(path), true) => {
            let opened = reload.opened_repo.borrow().clone();
            opened.is_some_and(|opened| workdir::folder_has_children(&opened, path))
        }
        _ => false,
    };
    let create_only =
        rel.is_some_and(|path| crate::host::linux::common::ui::compress_job::is_dest(reload, path));
    let zip_file = rel.is_some_and(|path| !is_dir && crate::worktree::compress::is_zip_name(path));
    let activate =
        rel.is_some_and(|path| is_dir && reload.changes.venv_cache.borrow().activates(path));
    let tracking = (selected < 2)
        .then_some(rel)
        .flatten()
        .filter(|path| *path == Path::new(crate::worktree::mgr::GIT_MGR_DIR))
        .map(|_| {
            reload
                .opened_repo
                .borrow()
                .as_ref()
                .is_some_and(|root| crate::worktree::mgr_track::enabled(root))
        });
    let model = tree_menu_model(
        target,
        pinned,
        locked_dir,
        folder_has_children,
        create_only,
        zip_file,
        activate,
        tracking,
    );
    let popover = &reload.changes.tree_menu;
    let click = parent.upcast_ref::<gtk::Widget>();
    let host = tree_menu_host_widget(click);
    let pt = click
        .compute_point(&host, &gtk::graphene::Point::new(x as f32, y as f32))
        .unwrap_or_else(|| gtk::graphene::Point::new(x as f32, y as f32));
    debug_assert!(!workdir::tree_menu_autohide());
    popover.set_menu_model(Some(&model));
    popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(
        pt.x().round() as i32,
        pt.y().round() as i32,
        1,
        1,
    )));
    popover.popup();
}

pub(crate) fn current_tree_rel(reload: &HistoryReload) -> Option<PathBuf> {
    reload
        .changes
        .tree_menu_rel
        .borrow()
        .clone()
        .or_else(|| reload.changes.tree_current.borrow().clone())
        .or_else(|| reload.changes.tree_cursor.borrow().clone())
}

pub(crate) fn current_tree_is_dir(reload: &HistoryReload, rel: &Path) -> bool {
    reload
        .changes
        .tree_rows
        .borrow()
        .iter()
        .find(|row| row.node.rel == rel)
        .is_some_and(|row| row.node.is_dir)
}

pub(crate) fn build_conflicts_state() -> ConflictsPane {
    ConflictsPane {
        current: Rc::new(RefCell::new(None)),
        region: Rc::new(Cell::new(0)),
        binary: Rc::new(Cell::new(false)),
        local: Rc::new(RefCell::new(String::new())),
        pull: Rc::new(RefCell::new(String::new())),
        source: Rc::new(RefCell::new(String::new())),
        choices: Rc::new(RefCell::new(Vec::new())),
        use_both_paths: Rc::new(RefCell::new(HashSet::new())),
    }
}

/// Worktree modification time in milliseconds since the Unix epoch.
/// A missing, refused, or unreadable path is 0 so it sorts last.
fn worktree_modified_ms(root: &Path, rel: &str) -> i64 {
    let Ok(abs) = workdir::jail_abs(root, Path::new(rel)) else {
        return 0;
    };
    let Ok(meta) = std::fs::metadata(&abs) else {
        return 0;
    };
    let Ok(modified) = meta.modified() else {
        return 0;
    };
    let Ok(elapsed) = modified.duration_since(std::time::UNIX_EPOCH) else {
        return 0;
    };
    i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
}

fn edited_kind(kind: Option<git::StatusKind>) -> Option<crate::editor::EditedFileKind> {
    kind.map(|kind| match kind {
        git::StatusKind::Untracked => crate::editor::EditedFileKind::Untracked,
        git::StatusKind::Added => crate::editor::EditedFileKind::Added,
        git::StatusKind::Modified | git::StatusKind::Renamed => {
            crate::editor::EditedFileKind::Modified
        }
        git::StatusKind::Deleted => crate::editor::EditedFileKind::Deleted,
        git::StatusKind::Conflicted => crate::editor::EditedFileKind::Conflicted,
    })
}

fn sync_edited_file_menu(reload: &HistoryReload) {
    let root = reload.opened_repo.borrow().clone();
    let rows = reload
        .changes
        .last
        .borrow()
        .as_ref()
        .map(|status| {
            status
                .entries
                .iter()
                .map(|entry| crate::editor::EditedCandidate {
                    rel: entry.path.clone(),
                    staged: edited_kind(entry.staged),
                    unstaged: edited_kind(entry.unstaged),
                    modified_ms: root
                        .as_deref()
                        .map(|root| worktree_modified_ms(root, &entry.path))
                        .unwrap_or(0),
                })
                .collect()
        })
        .unwrap_or_default();
    reload.editor.set_edited_candidates(root.as_deref(), rows);
}

struct RefreshTiming {
    path: Option<PathBuf>,
    started: std::time::Instant,
}

impl RefreshTiming {
    fn start(path: Option<PathBuf>) -> Self {
        Self {
            path,
            started: std::time::Instant::now(),
        }
    }
}

impl Drop for RefreshTiming {
    fn drop(&mut self) {
        let elapsed = self.started.elapsed();
        #[cfg(debug_assertions)]
        if elapsed >= std::time::Duration::from_millis(50) {
            if let Some(path) = &self.path {
                eprintln!(
                    "refresh_changes took {}ms for {}",
                    elapsed.as_millis(),
                    path.display()
                );
            }
        }
        #[cfg(not(debug_assertions))]
        let _ = (elapsed, &self.path);
    }
}

pub(crate) fn refresh_changes(reload: &HistoryReload) {
    invalidate_live_status(reload);
    sync_ignore_index(reload);
    let opened = reload.opened_repo.borrow().clone();
    let _timing = RefreshTiming::start(opened.clone());
    let Some(path) = opened else {
        clear_changes_fingerprint(reload);
        reload.changes.stack.set_visible_child_name("none");
        reload.changes.commit.set_sensitive(false);
        reload.commit_action.set_enabled(false);
        reload.changes.last.replace(None);
        sync_edited_file_menu(reload);
        reload.changes.current.replace(None);
        reload.changes.cursor.replace(None);
        reload.changes.tree_cursor.replace(None);
        reload.changes.tree_current.replace(None);
        reload.changes.tree_rows.replace(Vec::new());
        reload.changes.tree_picks.replace(Vec::new());
        reload.changes.expanded.borrow_mut().clear();
        reload.changes.composer.set_visible(false);
        sync_undo_commit_visible(reload, None);
        sync_github_publish_bar(reload, None);
        reload.changes.change_rows.take();
        clear_listbox(&reload.changes.unstaged);
        clear_listbox(&reload.changes.staged);
        clear_listbox(&reload.changes.conflicts);
        clear_listbox(&reload.changes.files);
        reload.changes.files_empty.set_visible(false);
        clear_listbox(&reload.changes.stashes);
        reload.changes.stash_current.replace(None);
        reload.changes.stash_listing.replace(Vec::new());
        reload.changes.change_picks.replace(Vec::new());
        set_stash_files_open(reload, false);
        set_github_account_open(reload, false);
        update_stash_files_count(reload, 0);
        sync_changes_pending_dot(reload, false);
        paint_commit_placeholders(reload, None, None);
        drop_line_counts(reload);
        return;
    };
    if let Some(status) = reload.pending_status.borrow_mut().take() {
        fill_changes(&status, reload);
        return;
    }
    match git::load_status(&path) {
        Ok(mut status) => {
            stamp_status_disk(&path, &mut status);
            fill_changes(&status, reload);
        }
        Err(err) => {
            clear_changes_fingerprint(reload);
            reload.post_toast(adw::Toast::new(&format!("Could not list changes: {err}")));
            reload.changes.stack.set_visible_child_name("none");
            reload.changes.commit.set_sensitive(false);
            reload.commit_action.set_enabled(false);
            reload.changes.last.replace(None);
            sync_edited_file_menu(reload);
            reload.changes.current.replace(None);
            reload.changes.cursor.replace(None);
            reload.changes.composer.set_visible(false);
            sync_undo_commit_visible(reload, None);
            sync_github_publish_bar(reload, None);
            clear_listbox(&reload.changes.stashes);
            reload.changes.stash_current.replace(None);
            reload.changes.change_picks.replace(Vec::new());
            reload.changes.stash_listing.replace(Vec::new());
            set_stash_files_open(reload, false);
            set_github_account_open(reload, false);
            update_stash_files_count(reload, 0);
            sync_changes_pending_dot(reload, false);
            paint_commit_placeholders(reload, None, None);
        }
    }
}

fn rows_px(len: usize, row_px: i32) -> i32 {
    i32::try_from(len)
        .unwrap_or(i32::MAX)
        .saturating_mul(row_px.max(0))
}

fn widget_px(widget: &impl IsA<gtk::Widget>, fallback: i32) -> i32 {
    let height = widget.as_ref().height();
    if height > 1 {
        height
    } else {
        fallback
    }
}

fn header_px(wrap: &gtk::Box) -> i32 {
    wrap.first_child()
        .map(|child| widget_px(&child, CHANGE_HEADER_FALLBACK))
        .unwrap_or(CHANGE_HEADER_FALLBACK)
}

fn trailing_bar_px(wrap: &gtk::Box) -> i32 {
    let Some(last) = wrap.last_child() else {
        return 0;
    };
    if last.downcast_ref::<gtk::ListBox>().is_some() {
        0
    } else {
        widget_px(&last, CHANGE_BAR_FALLBACK)
    }
}

/// Y of each file list inside the Changes scroller, in pixels.
fn change_origins(reload: &HistoryReload, row_px: i32) -> (f64, f64, f64) {
    let (conflicts_len, unstaged_len) = {
        let models = reload.changes.change_rows.borrow();
        (models.conflicts.len(), models.unstaged.len())
    };
    let mut y = 0i32;
    let mut conflicts = 0i32;
    let mut unstaged = 0i32;
    let mut staged = 0i32;
    if reload.changes.conflicts_wrap.is_visible() {
        y = y.saturating_add(reload.changes.conflicts_wrap.margin_top());
        y = y.saturating_add(header_px(&reload.changes.conflicts_wrap));
        conflicts = y;
        y = y.saturating_add(rows_px(conflicts_len, row_px));
    }
    if reload.changes.pending_wrap.is_visible() {
        y = y.saturating_add(reload.changes.pending_wrap.margin_top());
        y = y.saturating_add(widget_px(
            &reload.changes.pending_wrap,
            CHANGE_HEADER_FALLBACK,
        ));
    }
    if reload.changes.unstaged_wrap.is_visible() {
        y = y.saturating_add(reload.changes.unstaged_wrap.margin_top());
        y = y.saturating_add(header_px(&reload.changes.unstaged_wrap));
        unstaged = y;
        y = y.saturating_add(rows_px(unstaged_len, row_px));
        y = y.saturating_add(trailing_bar_px(&reload.changes.unstaged_wrap));
    }
    if reload.changes.staged_wrap.is_visible() {
        y = y.saturating_add(reload.changes.staged_wrap.margin_top());
        y = y.saturating_add(header_px(&reload.changes.staged_wrap));
        staged = y;
    }
    (f64::from(conflicts), f64::from(unstaged), f64::from(staged))
}

fn changes_scrolled(reload: &HistoryReload) -> Option<gtk::ScrolledWindow> {
    reload
        .changes
        .unstaged
        .ancestor(gtk::ScrolledWindow::static_type())
        .and_then(|widget| widget.downcast().ok())
}

/// `ScrolledWindow::child()` is the viewport on GTK 4. Its parent is the
/// scrolled window, so a parent walk never finds the viewport.
fn changes_viewport(scroll: &gtk::ScrolledWindow) -> Option<gtk::Viewport> {
    let mut child = scroll.first_child();
    while let Some(widget) = child {
        if let Ok(viewport) = widget.clone().downcast::<gtk::Viewport>() {
            return Some(viewport);
        }
        child = widget.first_child();
    }
    None
}

fn change_scroll_place(reload: &HistoryReload) -> (f64, f64) {
    changes_scrolled(reload)
        .map(|scroll| {
            let adj = scroll.vadjustment();
            (adj.value(), adj.page_size())
        })
        .unwrap_or((0.0, 0.0))
}

fn change_spacer_row(px: i32) -> gtk::ListBoxRow {
    let px = px.max(0);
    let filler = gtk::Box::new(gtk::Orientation::Vertical, 0);
    filler.set_height_request(px);
    filler.set_can_target(false);
    let row = gtk::ListBoxRow::builder()
        .activatable(false)
        .selectable(false)
        .can_target(false)
        .css_classes(["history-spacer"])
        .child(&filler)
        .build();
    row.set_focusable(false);
    row.set_height_request(px);
    row
}

fn paint_windowed_files(
    list: &gtk::ListBox,
    rows: &[session::ChangeFileRow],
    range: std::ops::Range<usize>,
    stage: Option<bool>,
    reload: &HistoryReload,
    row_px: i32,
) {
    clear_listbox(list);
    let len = rows.len();
    if range.start > 0 {
        list.append(&change_spacer_row(rows_px(range.start, row_px)));
    }
    let end = range.end.min(len);
    let start = range.start.min(end);
    for row in &rows[start..end] {
        if stage.is_none() {
            append_conflict_row(list, &row.path, reload);
        } else {
            append_change_row(list, &row.path, row.kind, stage, reload);
        }
    }
    let below = len.saturating_sub(end);
    if below > 0 {
        list.append(&change_spacer_row(rows_px(below, row_px)));
    }
}

fn store_change_models(reload: &HistoryReload, status: &git::WorktreeStatus) {
    let mut unstaged = Vec::new();
    let mut staged = Vec::new();
    let mut conflicts = Vec::new();
    for entry in &status.entries {
        if change_entry_is_conflict(entry) {
            conflicts.push(session::ChangeFileRow {
                path: entry.path.clone(),
                kind: git::StatusKind::Conflicted,
            });
            continue;
        }
        if let Some(kind) = entry.unstaged {
            unstaged.push(session::ChangeFileRow {
                path: entry.path.clone(),
                kind,
            });
        }
        if let Some(kind) = entry.staged {
            staged.push(session::ChangeFileRow {
                path: entry.path.clone(),
                kind,
            });
        }
    }
    let mut models = reload.changes.change_rows.borrow_mut();
    models.unstaged = unstaged;
    models.staged = staged;
    models.conflicts = conflicts;
    models.unstaged_range = (usize::MAX, 0);
    models.staged_range = (usize::MAX, 0);
    models.conflict_range = (usize::MAX, 0);
}

/// Viewport anchor `(first visible row, visible row count)`.
/// `None` when the list is empty or sits beyond the overscan.
fn list_anchor(
    origin: f64,
    scroll_y: f64,
    page: f64,
    row_px: f64,
    len: usize,
) -> Option<(usize, usize)> {
    if len == 0 || row_px <= 0.0 {
        return None;
    }
    if page <= 0.0 {
        return Some((0, CHANGE_VISIBLE_FALLBACK));
    }
    let list_top = origin;
    let list_bot = origin + len as f64 * row_px;
    let margin = CHANGE_OVERSCAN as f64 * row_px;
    if scroll_y + page + margin < list_top || scroll_y > list_bot + margin {
        return None;
    }
    let local_top = (scroll_y - list_top).max(0.0);
    let local_bot = (scroll_y + page - list_top).min(list_bot);
    if local_bot <= local_top {
        let first = if scroll_y + page < list_top {
            0
        } else {
            len.saturating_sub(1)
        };
        return Some((first, 1));
    }
    let first = (local_top / row_px).floor().max(0.0) as usize;
    let visible = ((local_bot - local_top) / row_px).ceil().max(1.0) as usize;
    Some((first.min(len.saturating_sub(1)), visible))
}

fn window_covers(anchor: Option<(usize, usize)>, stored: (usize, usize)) -> bool {
    let Some((first, visible)) = anchor else {
        return stored.0 == 0 && stored.1 == 0;
    };
    super::history_list::history_viewport_covers(first, visible, stored)
}

fn apply_change_windows(reload: &HistoryReload) {
    if reload.changes.change_window_lock.get() {
        return;
    }
    let row_px = reload.changes.change_row_px.get().max(1);
    let (scroll_y, page) = change_scroll_place(reload);
    let (conflict_y, unstaged_y, staged_y) = change_origins(reload, row_px);
    let row_f = f64::from(row_px);
    let jobs = {
        let models = reload.changes.change_rows.borrow();
        let conflict_anchor =
            list_anchor(conflict_y, scroll_y, page, row_f, models.conflicts.len());
        let unstaged_anchor = list_anchor(unstaged_y, scroll_y, page, row_f, models.unstaged.len());
        let staged_anchor = list_anchor(staged_y, scroll_y, page, row_f, models.staged.len());
        if window_covers(conflict_anchor, models.conflict_range)
            && window_covers(unstaged_anchor, models.unstaged_range)
            && window_covers(staged_anchor, models.staged_range)
        {
            return;
        }
        let conflict_range =
            change_list_span(conflict_y, scroll_y, page, row_f, models.conflicts.len());
        let unstaged_range =
            change_list_span(unstaged_y, scroll_y, page, row_f, models.unstaged.len());
        let staged_range = change_list_span(staged_y, scroll_y, page, row_f, models.staged.len());
        (
            models.conflicts.clone(),
            models.unstaged.clone(),
            models.staged.clone(),
            conflict_range,
            unstaged_range,
            staged_range,
        )
    };
    let (conflicts, unstaged, staged, conflict_range, unstaged_range, staged_range) = jobs;
    reload.changes.change_window_lock.set(true);
    paint_windowed_files(
        &reload.changes.conflicts,
        &conflicts,
        conflict_range.clone(),
        None,
        reload,
        row_px,
    );
    paint_windowed_files(
        &reload.changes.unstaged,
        &unstaged,
        unstaged_range.clone(),
        Some(true),
        reload,
        row_px,
    );
    paint_windowed_files(
        &reload.changes.staged,
        &staged,
        staged_range.clone(),
        Some(false),
        reload,
        row_px,
    );
    {
        let mut models = reload.changes.change_rows.borrow_mut();
        models.conflict_range = (conflict_range.start, conflict_range.end);
        models.unstaged_range = (unstaged_range.start, unstaged_range.end);
        models.staged_range = (staged_range.start, staged_range.end);
    }
    if let Some(scroll) = changes_scrolled(reload) {
        let adj = scroll.vadjustment();
        let max = (adj.upper() - adj.page_size()).max(0.0);
        adj.set_value(scroll_y.clamp(0.0, max));
    }
    reload.changes.change_window_lock.set(false);
    paint_change_picks(reload);
    let gen = reload.changes.change_scroll_gen.get().wrapping_add(1);
    reload.changes.change_scroll_gen.set(gen);
    let reload_idle = reload.clone();
    let restore = scroll_y;
    glib::idle_add_local_once(move || {
        if reload_idle.changes.change_scroll_gen.get() != gen {
            return;
        }
        if reload_idle.changes.change_window_lock.get() {
            return;
        }
        reload_idle.changes.change_window_lock.set(true);
        if let Some(scroll) = changes_scrolled(&reload_idle) {
            let adj = scroll.vadjustment();
            let max = (adj.upper() - adj.page_size()).max(0.0);
            adj.set_value(restore.clamp(0.0, max));
        }
        reload_idle.changes.change_window_lock.set(false);
        note_measured_row(&reload_idle);
    });
}

fn note_measured_row(reload: &HistoryReload) {
    let Some(px) = sample_change_row_px(reload) else {
        return;
    };
    if (px - reload.changes.change_row_px.get()).abs() <= 1 {
        return;
    }
    reload.changes.change_row_px.set(px);
    {
        let mut models = reload.changes.change_rows.borrow_mut();
        models.unstaged_range = (usize::MAX, 0);
        models.staged_range = (usize::MAX, 0);
        models.conflict_range = (usize::MAX, 0);
    }
    apply_change_windows(reload);
}

fn sample_change_row_px(reload: &HistoryReload) -> Option<i32> {
    for list in [
        &reload.changes.unstaged,
        &reload.changes.staged,
        &reload.changes.conflicts,
    ] {
        let mut index = 0;
        while let Some(row) = list.row_at_index(index) {
            if row.has_css_class("commit-file") && row.height() > 8 {
                return Some(row.height());
            }
            index += 1;
        }
    }
    None
}

fn bind_change_scroll(reload: &HistoryReload) {
    if reload.changes.change_scroll_bound.replace(true) {
        return;
    }
    let Some(scroll) = changes_scrolled(reload) else {
        reload.changes.change_scroll_bound.set(false);
        return;
    };
    if let Some(viewport) = changes_viewport(&scroll) {
        // A focused row would otherwise align to the viewport top, which
        // sits under Repository Management.
        viewport.set_scroll_to_focus(false);
    }
    let reload_value = reload.clone();
    scroll.vadjustment().connect_value_changed(move |_| {
        if reload_value.changes.change_window_lock.get() {
            return;
        }
        apply_change_windows(&reload_value);
    });
    let reload_page = reload.clone();
    scroll.vadjustment().connect_page_size_notify(move |_| {
        if reload_page.changes.change_window_lock.get() {
            return;
        }
        apply_change_windows(&reload_page);
    });
}

fn find_change_row(list: &gtk::ListBox, path: &str) -> Option<gtk::ListBoxRow> {
    let mut index = 0;
    while let Some(row) = list.row_at_index(index) {
        if change_row_path(&row).as_deref() == Some(path) {
            return Some(row);
        }
        index += 1;
    }
    None
}

fn scroll_change_top(reload: &HistoryReload, top: f64, row_px: i32) {
    let Some(scroll) = changes_scrolled(reload) else {
        return;
    };
    let adj = scroll.vadjustment();
    let page = adj.page_size();
    // No viewport yet. Setting the value here aligns the row to the top and
    // hides the section header under Repository Management once the tab shows.
    if page <= 0.0 {
        return;
    }
    let row = f64::from(row_px.max(1));
    let value = adj.value();
    let next = if top < value {
        top
    } else if top + row > value + page {
        (top + row - page).max(0.0)
    } else {
        return;
    };
    reload.changes.change_window_lock.set(true);
    let max = (adj.upper() - page).max(0.0);
    adj.set_value(next.clamp(0.0, max));
    reload.changes.change_window_lock.set(false);
}

fn force_change_span(
    reload: &HistoryReload,
    list: &gtk::ListBox,
    rows: &[session::ChangeFileRow],
    index: usize,
    stage: Option<bool>,
    origin: f64,
) {
    let row_px = reload.changes.change_row_px.get().max(1);
    let (_, page) = change_scroll_place(reload);
    let visible = if page <= 0.0 {
        CHANGE_VISIBLE_FALLBACK
    } else {
        (page / f64::from(row_px)).ceil().max(1.0) as usize
    };
    let range = change_file_window(index, visible, CHANGE_OVERSCAN, rows.len());
    reload.changes.change_window_lock.set(true);
    paint_windowed_files(list, rows, range.clone(), stage, reload, row_px);
    reload.changes.change_window_lock.set(false);
    let top = origin + index as f64 * f64::from(row_px);
    scroll_change_top(reload, top, row_px);
    let stored = (range.start, range.end);
    let mut models = reload.changes.change_rows.borrow_mut();
    match stage {
        None => models.conflict_range = stored,
        Some(true) => models.unstaged_range = stored,
        Some(false) => models.staged_range = stored,
    }
}

/// Paint `path` if it is outside the current window, and scroll it into view.
pub(crate) fn reveal_change_row(
    reload: &HistoryReload,
    path: &str,
    side: git::StatusSide,
) -> Option<gtk::ListBoxRow> {
    let (list, stage) = match side {
        git::StatusSide::Unstaged => (&reload.changes.unstaged, Some(true)),
        git::StatusSide::Staged => (&reload.changes.staged, Some(false)),
    };
    let rows = {
        let models = reload.changes.change_rows.borrow();
        match side {
            git::StatusSide::Unstaged => models.unstaged.clone(),
            git::StatusSide::Staged => models.staged.clone(),
        }
    };
    let index = rows.iter().position(|row| row.path == path)?;
    let row_px = reload.changes.change_row_px.get().max(1);
    let (_, unstaged_y, staged_y) = change_origins(reload, row_px);
    let origin = match side {
        git::StatusSide::Unstaged => unstaged_y,
        git::StatusSide::Staged => staged_y,
    };
    let range = {
        let models = reload.changes.change_rows.borrow();
        match side {
            git::StatusSide::Unstaged => models.unstaged_range,
            git::StatusSide::Staged => models.staged_range,
        }
    };
    if index < range.0 || index >= range.1 || find_change_row(list, path).is_none() {
        force_change_span(reload, list, &rows, index, stage, origin);
    } else {
        let row_px = reload.changes.change_row_px.get().max(1);
        scroll_change_top(reload, origin + index as f64 * f64::from(row_px), row_px);
        apply_change_windows(reload);
    }
    find_change_row(list, path)
}

pub(crate) fn reveal_conflict_row(reload: &HistoryReload, path: &str) -> Option<gtk::ListBoxRow> {
    let rows = reload.changes.change_rows.borrow().conflicts.clone();
    let index = rows.iter().position(|row| row.path == path)?;
    let row_px = reload.changes.change_row_px.get().max(1);
    let (origin, _, _) = change_origins(reload, row_px);
    let range = reload.changes.change_rows.borrow().conflict_range;
    if index < range.0
        || index >= range.1
        || find_change_row(&reload.changes.conflicts, path).is_none()
    {
        force_change_span(
            reload,
            &reload.changes.conflicts,
            &rows,
            index,
            None,
            origin,
        );
    }
    find_change_row(&reload.changes.conflicts, path)
}

pub(crate) fn fill_changes(status: &git::WorktreeStatus, reload: &HistoryReload) {
    remember_changes_fingerprint(reload, status);
    let opened = reload.opened_repo.borrow().clone();
    paint_commit_placeholders(reload, opened.as_deref(), Some(status));
    let stash_n = fill_stashes(reload, status);
    bind_stash_save(reload);
    bind_undo_last_commit(reload);
    bind_stash_files(reload);
    bind_github_account(reload);
    bind_stash_compare(reload);
    wire_changes_menu(reload);
    let in_changes = reload.sidebar_mode.get() == git::SidebarMode::Changes;
    let first = reload.changes.last.borrow().is_none();
    request_change_line_stats(reload, status);
    if reload.changes.last.borrow().as_ref() == Some(status) {
        update_commit_sensitive(reload, status);
        sync_changes_pending_dot(
            reload,
            github_uncommitted_mark(status.is_clean(), commits_allowed(reload)),
        );
        show_changes_stack(reload, status, stash_n);
        if in_changes {
            sync_changes_layout(reload, status);
            if reload.changes.tab.get() == workdir::RepoTab::Repository {
                refresh_tree(reload);
            }
        }
        sync_change_sections(reload, status);
        prune_change_picks(reload);
        sync_edited_file_menu(reload);
        return;
    }
    #[cfg(test)]
    note_changes_repaint(reload);
    store_change_models(reload, status);
    sync_change_sections(reload, status);
    bind_change_scroll(reload);
    apply_change_windows(reload);
    show_changes_stack(reload, status, stash_n);
    update_commit_sensitive(reload, status);
    sync_changes_pending_dot(
        reload,
        github_uncommitted_mark(status.is_clean(), commits_allowed(reload)),
    );
    if !in_changes {
        sync_composer_visible(reload, Some(status));
        reload.changes.last.replace(Some(status.clone()));
        sync_edited_file_menu(reload);
        maybe_live_sidebar_switch(reload);
        prune_change_picks(reload);
        return;
    }
    sync_repo_tab(reload, status, first);
    reload.changes.last.replace(Some(status.clone()));
    sync_edited_file_menu(reload);
    // Tree rows built above still saw the previous status.
    highlight_tree_place(reload);
    sync_changes_layout(reload, status);
    maybe_live_sidebar_switch(reload);
    prune_change_picks(reload);
}

fn commits_allowed(reload: &HistoryReload) -> bool {
    let path = reload.opened_repo.borrow().clone();
    path.as_deref()
        .is_none_or(|path| crate::worktree::clone_record::require_independent_commits(path).is_ok())
}

/// Source paths for commit chrome. `None` means every status path counts.
/// A linked clone reuses the Files snapshot for the current base commit.
fn commit_source_paths(reload: &HistoryReload) -> Option<BTreeSet<String>> {
    let path = reload.opened_repo.borrow().clone()?;
    refresh_tree_source_cache(reload, &path);
    reload.changes.tree_source_paths.borrow().clone()
}

fn status_commit_clean(reload: &HistoryReload, status: &git::WorktreeStatus) -> bool {
    let owned = commit_source_paths(reload);
    !status.has_conflicts()
        && !status.entries.iter().any(|entry| {
            crate::library::entry_counts_as_commit(
                &entry.path,
                entry.renamed_from.as_deref(),
                owned.as_ref(),
            )
        })
}

/// Status rows that can be committed. Local-only files on a linked clone are left out,
/// so the title total and the GitHub page do not treat them as pending commits.
pub(crate) fn commit_change_count(reload: &HistoryReload, status: &git::WorktreeStatus) -> usize {
    commit_work_entries(reload, status).len()
}

fn commit_work_entries(
    reload: &HistoryReload,
    status: &git::WorktreeStatus,
) -> Vec<git::StatusEntry> {
    let owned = commit_source_paths(reload);
    status
        .entries
        .iter()
        .filter(|entry| {
            crate::library::entry_counts_as_commit(
                &entry.path,
                entry.renamed_from.as_deref(),
                owned.as_ref(),
            )
        })
        .cloned()
        .collect()
}

fn show_changes_stack(reload: &HistoryReload, status: &git::WorktreeStatus, stash_n: usize) {
    sync_undo_commit_visible(reload, Some(status));
    sync_github_publish_bar(reload, Some(status));
    let commit_clean = status_commit_clean(reload, status);
    let work = github_changes_show_work(
        commit_clean,
        status.has_conflicts(),
        stash_n,
        commits_allowed(reload),
    );
    if work {
        reload.changes.stack.set_visible_child_name("work");
    } else {
        reload.changes.stack.set_visible_child_name("clean");
    }
    sync_github_clean_chrome(reload, Some(status));
}

fn account_opens_for(reload: &HistoryReload, status: &git::WorktreeStatus) -> bool {
    let clean = github::github_clean_account_visible(status_commit_clean(reload, status));
    github::github_management_stays_open(clean, commits_allowed(reload), status.has_conflicts())
}

pub(crate) fn github_clean_account_holds(reload: &HistoryReload) -> bool {
    let last = reload.changes.last.borrow();
    last.as_ref()
        .is_some_and(|status| account_opens_for(reload, status))
}

pub(crate) fn sync_github_clean_chrome(
    reload: &HistoryReload,
    status: Option<&git::WorktreeStatus>,
) {
    let show = status.is_some_and(|status| account_opens_for(reload, status));
    if show && !stash_files_view_open(reload) {
        reload.changes.github_account_auto.set(true);
        if !github_account_view_open(reload) {
            set_github_account_open(reload, true);
        }
    } else if reload.changes.github_account_auto.get() && !stash_files_view_open(reload) {
        reload.changes.github_account_auto.set(false);
        if github_account_view_open(reload) {
            set_github_account_open(reload, false);
        }
    }
}

pub(crate) fn stage_all_unstaged(reload: &HistoryReload) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    match git::stage_unstaged(&repo) {
        Ok(0) => {}
        Ok(_) => refresh_changes(reload),
        Err(err) => reload.post_toast(adw::Toast::new(&format!("Could not update index: {err}"))),
    }
}

pub(crate) fn unstage_all_staged(reload: &HistoryReload) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    match git::unstage_staged(&repo) {
        Ok(0) => {}
        Ok(_) => refresh_changes(reload),
        Err(err) => reload.post_toast(adw::Toast::new(&format!("Could not update index: {err}"))),
    }
}

fn mix_fingerprint(hash: &mut u64, bytes: &[u8]) {
    for byte in bytes {
        *hash ^= u64::from(*byte);
        *hash = hash.wrapping_mul(0x100000001b3);
    }
}

fn mix_fingerprint_str(hash: &mut u64, text: &str) {
    mix_fingerprint(hash, text.as_bytes());
    mix_fingerprint(hash, &[0xff]);
}

/// Cheap identity of one status snapshot. Equal snapshots skip the list rebuild.
/// Modified, added, and untracked rows mix a time and size the status worker
/// stored on the snapshot, so a later edit refreshes the open diff. This does
/// not stat those files.
fn status_fingerprint(status: &git::WorktreeStatus) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    mix_fingerprint_str(&mut hash, status.branch.as_deref().unwrap_or(""));
    mix_fingerprint(
        &mut hash,
        &[u8::from(status.detached), u8::from(status.unborn)],
    );
    for entry in &status.entries {
        mix_fingerprint_str(&mut hash, &entry.path);
        mix_fingerprint(
            &mut hash,
            &[kind_tag(entry.staged), kind_tag(entry.unstaged)],
        );
        mix_fingerprint_str(&mut hash, entry.renamed_from.as_deref().unwrap_or(""));
    }
    for stamp in &status.disk_stamps {
        mix_fingerprint_str(&mut hash, &stamp.path);
        mix_fingerprint(&mut hash, &stamp.mtime_hi.to_le_bytes());
        mix_fingerprint(&mut hash, &stamp.mtime_lo.to_le_bytes());
        mix_fingerprint(&mut hash, &stamp.size.to_le_bytes());
    }
    hash
}

fn entry_needs_disk_stamp(entry: &git::StatusEntry) -> bool {
    kind_needs_disk_stamp(entry.staged) || kind_needs_disk_stamp(entry.unstaged)
}

fn kind_needs_disk_stamp(kind: Option<git::StatusKind>) -> bool {
    matches!(
        kind,
        Some(git::StatusKind::Modified | git::StatusKind::Added | git::StatusKind::Untracked)
    )
}

/// Read the time and size of each modified, added, or untracked row.
/// The status worker calls this. The window thread only mixes the stored numbers.
pub(crate) fn stamp_status_disk(root: &Path, status: &mut git::WorktreeStatus) {
    status.disk_stamps.clear();
    for entry in &status.entries {
        if !entry_needs_disk_stamp(entry) {
            continue;
        }
        let (mtime_hi, mtime_lo, size) = disk_stamp(root, &entry.path);
        status.disk_stamps.push(git::DiskStamp {
            path: entry.path.clone(),
            mtime_hi,
            mtime_lo,
            size,
        });
    }
}

fn disk_stamp(root: &Path, rel: &str) -> (u64, u64, u64) {
    let Ok(abs) = workdir::jail_abs(root, Path::new(rel)) else {
        return (0, 0, 0);
    };
    let Ok(meta) = std::fs::metadata(&abs) else {
        return (0, 0, 0);
    };
    let nanos = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let hi = u64::try_from(nanos >> 64).unwrap_or(u64::MAX);
    (hi, nanos as u64, meta.len())
}

fn kind_tag(kind: Option<git::StatusKind>) -> u8 {
    match kind {
        None => 0,
        Some(git::StatusKind::Untracked) => 1,
        Some(git::StatusKind::Added) => 2,
        Some(git::StatusKind::Modified) => 3,
        Some(git::StatusKind::Renamed) => 4,
        Some(git::StatusKind::Deleted) => 5,
        Some(git::StatusKind::Conflicted) => 6,
    }
}

pub(crate) fn changes_status_unchanged(
    reload: &HistoryReload,
    status: &git::WorktreeStatus,
) -> bool {
    let next = status_fingerprint(status);
    reload.status_fingerprint_set.get() && reload.status_fingerprint.get() == next
}

pub(crate) fn remember_changes_fingerprint(reload: &HistoryReload, status: &git::WorktreeStatus) {
    reload.status_fingerprint.set(status_fingerprint(status));
    reload.status_fingerprint_set.set(true);
}

pub(crate) fn clear_changes_fingerprint(reload: &HistoryReload) {
    reload.status_fingerprint_set.set(false);
}

#[cfg(test)]
mod fingerprint_tests {
    use std::fs;
    use std::time::Duration;

    use super::{stamp_status_disk, status_fingerprint};
    use crate::git::{StatusEntry, StatusKind, WorktreeStatus};

    fn row(path: &str, staged: Option<StatusKind>, unstaged: Option<StatusKind>) -> StatusEntry {
        StatusEntry {
            path: path.to_string(),
            staged,
            unstaged,
            renamed_from: None,
        }
    }

    fn status_of(entries: Vec<StatusEntry>) -> WorktreeStatus {
        WorktreeStatus {
            entries,
            branch: Some("main".to_string()),
            detached: false,
            unborn: false,
            disk_stamps: Vec::new(),
        }
    }

    fn bump_mtime(path: &std::path::Path) {
        let opened = fs::File::open(path).expect("open");
        let later =
            opened.metadata().expect("meta").modified().expect("mtime") + Duration::from_secs(2);
        opened.set_modified(later).expect("mtime");
    }

    #[test]
    fn the_fingerprint_uses_stamps_and_does_not_stat() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let file = tmp.path().join("note.txt");
        fs::write(&file, "one\n").expect("write");
        let mut status = status_of(vec![row("note.txt", None, Some(StatusKind::Modified))]);
        let bare = status_fingerprint(&status);
        stamp_status_disk(tmp.path(), &mut status);
        let stamped = status_fingerprint(&status);
        assert_ne!(bare, stamped, "a stored stamp is part of the fingerprint");
        fs::write(&file, "one two\n").expect("rewrite");
        bump_mtime(&file);
        assert_eq!(
            stamped,
            status_fingerprint(&status),
            "the fingerprint does not stat the file"
        );
        stamp_status_disk(tmp.path(), &mut status);
        assert_ne!(
            stamped,
            status_fingerprint(&status),
            "a later stamp sees the edit"
        );
        assert_eq!(status.disk_stamps.len(), 1);
    }

    #[test]
    fn added_and_untracked_rows_are_stamped_and_deleted_rows_are_not() {
        let tmp = tempfile::tempdir().expect("tempdir");
        fs::write(tmp.path().join("added.txt"), "add\n").expect("added");
        fs::write(tmp.path().join("new.txt"), "new\n").expect("new");
        let mut status = status_of(vec![
            row("added.txt", Some(StatusKind::Added), None),
            row("gone.txt", None, Some(StatusKind::Deleted)),
            row("new.txt", None, Some(StatusKind::Untracked)),
        ]);
        stamp_status_disk(tmp.path(), &mut status);
        let paths: Vec<&str> = status
            .disk_stamps
            .iter()
            .map(|stamp| stamp.path.as_str())
            .collect();
        assert_eq!(paths, ["added.txt", "new.txt"]);
        let first = status_fingerprint(&status);
        fs::write(tmp.path().join("added.txt"), "add more\n").expect("rewrite added");
        fs::write(tmp.path().join("new.txt"), "new more\n").expect("rewrite new");
        bump_mtime(&tmp.path().join("added.txt"));
        bump_mtime(&tmp.path().join("new.txt"));
        assert_eq!(
            first,
            status_fingerprint(&status),
            "editing the files does not change a stamp already stored"
        );
        stamp_status_disk(tmp.path(), &mut status);
        assert_ne!(
            first,
            status_fingerprint(&status),
            "added and untracked edits change the fingerprint"
        );
    }
}

/// Counts on this window only, so another test's repository cannot move it.
#[cfg(test)]
fn note_changes_repaint(reload: &HistoryReload) {
    reload.status_gate.repaints.fetch_add(1, Ordering::Relaxed);
}

#[cfg(test)]
pub(crate) fn changes_repaint_count(reload: &HistoryReload) -> u32 {
    reload.status_gate.repaints.load(Ordering::Relaxed)
}

#[cfg(test)]
pub(crate) fn reset_changes_repaint_count(reload: &HistoryReload) {
    reload.status_gate.repaints.store(0, Ordering::Relaxed);
}

pub(crate) fn clear_listbox(list: &gtk::ListBox) {
    while let Some(row) = list.row_at_index(0) {
        list.remove(&row);
    }
}

#[must_use]
fn listbox_len(list: &gtk::ListBox) -> usize {
    let mut n = 0;
    while list.row_at_index(n as i32).is_some() {
        n += 1;
    }
    n
}

pub(crate) fn build_discard_unstaged_dialog(untracked: bool, path: &str) -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading(discard_unstaged_heading(untracked))
        .body(discard_unstaged_body(path, untracked))
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("discard", "Discard");
    dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog
}

pub(crate) fn confirm_discard_unstaged(
    reload: &HistoryReload,
    path: &str,
    kind: git::StatusKind,
    trigger: &impl IsA<gtk::Widget>,
) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let untracked = kind == git::StatusKind::Untracked;
    let file = path.to_string();
    let dialog = build_discard_unstaged_dialog(untracked, path);
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "discard" {
                    return;
                }
                match git::discard_unstaged(&repo, Path::new(&file)) {
                    Ok(()) => refresh_changes(&reload),
                    Err(err) => reload.post_toast(adw::Toast::new(&format!(
                        "Could not discard unstaged changes: {err}"
                    ))),
                }
            }
        ),
    );
    dialog.present(Some(trigger));
}

pub(crate) fn build_discard_all_dialog() -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading(discard_all_heading())
        .body(discard_all_body())
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("discard", "Discard");
    dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog
}

pub(crate) fn confirm_discard_all(reload: &HistoryReload, trigger: &impl IsA<gtk::Widget>) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let dialog = build_discard_all_dialog();
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "discard" {
                    return;
                }
                match git::discard_unstaged_all(&repo) {
                    Ok(0) => {}
                    Ok(_) => refresh_changes(&reload),
                    Err(err) => reload.post_toast(adw::Toast::new(&format!(
                        "Could not discard unstaged changes: {err}"
                    ))),
                }
            }
        ),
    );
    dialog.present(Some(trigger));
}

#[must_use]
pub(crate) fn stash_files_view_open(reload: &HistoryReload) -> bool {
    reload.changes.stash_files_open.get()
}

#[must_use]
pub(crate) fn github_account_view_open(reload: &HistoryReload) -> bool {
    reload.changes.github_account_open.get()
}

const STASH_FILES_TRANSITION_MS: u32 = 200;

/// Cover from the bottom when opening Stashed files; uncover downward on return.
#[must_use]
pub(crate) fn stash_files_stack_transition(animate: bool) -> gtk::StackTransitionType {
    if animate {
        gtk::StackTransitionType::OverUpDown
    } else {
        gtk::StackTransitionType::None
    }
}

/// Cover from the top when opening GitHub sign-in features.
#[must_use]
pub(crate) fn github_account_stack_transition(animate: bool) -> gtk::StackTransitionType {
    if animate {
        gtk::StackTransitionType::OverDownUp
    } else {
        gtk::StackTransitionType::None
    }
}

#[must_use]
pub(crate) fn stash_files_cover_child(stash_open: bool) -> &'static str {
    if stash_open {
        "stashed"
    } else {
        "changes"
    }
}

#[must_use]
pub(crate) fn github_account_cover_child(account_open: bool) -> &'static str {
    if account_open {
        "github"
    } else {
        "body"
    }
}

fn paint_stash_files_cover(reload: &HistoryReload, animate: bool) {
    reload
        .changes
        .stash_files_stack
        .set_transition_type(stash_files_stack_transition(animate));
    reload
        .changes
        .stash_files_stack
        .set_visible_child_name(stash_files_cover_child(stash_files_view_open(reload)));
}

fn paint_github_account_arrow(reload: &HistoryReload) {
    reload
        .changes
        .github_account_arrow
        .set_icon_name(Some(github_account_arrow_icon(github_account_view_open(
            reload,
        ))));
}

fn paint_github_account_cover(reload: &HistoryReload, animate: bool) {
    reload
        .changes
        .github_cover_stack
        .set_transition_type(github_account_stack_transition(animate));
    reload
        .changes
        .github_cover_stack
        .set_visible_child_name(github_account_cover_child(github_account_view_open(reload)));
    paint_github_account_arrow(reload);
    paint_github_account_refresh(reload);
}

fn paint_github_account_refresh(reload: &HistoryReload) {
    let open = github_account_view_open(reload);
    let button = &reload.changes.github_account_refresh;
    button.set_visible(github_account_refresh_visible(open));
    button.set_sensitive(!reload.github_home.sync_check_inflight.get());
}

#[must_use]
pub(crate) fn undo_commit_visible(
    stash_open: bool,
    conflicted: bool,
    has_status: bool,
    tip_unpublished: bool,
) -> bool {
    has_status && !stash_open && !conflicted && tip_unpublished
}

/// GitHub-tab **Repository Management**. Shown with a repository open, signed in or not.
#[must_use]
pub(crate) fn github_account_bar_visible(repo_open: bool) -> bool {
    repo_open
}

/// Push inside the username slide-down. Signed in only.
#[cfg(test)]
#[must_use]
pub(crate) fn github_publish_push_visible(signed_in: bool) -> bool {
    signed_in
}

/// GitHub-tab **Repository Management** bar. Visible when a repository is open.
#[cfg(test)]
#[must_use]
pub(crate) fn github_publish_bar_visible(
    repo_open: bool,
    _clean: bool,
    _stash_open: bool,
    _ahead: usize,
) -> bool {
    github_account_bar_visible(repo_open)
}

#[must_use]
#[cfg(test)]
pub(crate) fn github_publish_bar_copy(ahead: usize) -> String {
    match ahead {
        0 => "All commits Pushed".to_string(),
        1 => "Push 1 Commit".to_string(),
        n if n > git::UNPUBLISHED_AHEAD_CAP => {
            format!("Push {}+ Commits", git::UNPUBLISHED_AHEAD_CAP)
        }
        n => format!("Push {n} Commits"),
    }
}

#[cfg(test)]
#[must_use]
pub(crate) fn github_sync_primary_suggested(need: github::GithubSyncNeed) -> bool {
    matches!(
        need,
        github::GithubSyncNeed::CreateAndPush
            | github::GithubSyncNeed::Conflicts
            | github::GithubSyncNeed::PullDirty
            | github::GithubSyncNeed::Pull
            | github::GithubSyncNeed::Push { .. }
    )
}

/// Catalog need for `path` from that path's stored facts.
///
/// `local_ahead` and `local_behind` are the worktree graph. Another path's
/// facts are ignored.
#[must_use]
pub(crate) fn catalog_need_for_stored(
    facts: &HashMap<PathBuf, git::CatalogSyncFacts>,
    path: &Path,
    local_ahead: usize,
    local_behind: usize,
) -> Option<git::CatalogUpdateNeed> {
    github_sync_graph(facts.get(path).copied(), local_ahead, local_behind).2
}

/// Catalog need for `path`, including a repository that is not open.
#[must_use]
pub(crate) fn github_sync_catalog_need_for(
    reload: &HistoryReload,
    path: &Path,
) -> Option<git::CatalogUpdateNeed> {
    let (local_ahead, local_behind) = git::unpublished_ahead_behind(path).unwrap_or((0, 0));
    let facts = reload.github_catalog_sync_facts.borrow();
    catalog_need_for_stored(&facts, path, local_ahead, local_behind)
}

/// Ahead, behind, and catalog need after a finished pull or push.
///
/// Counts come from the caller. The catalog need uses [`github_sync_graph`].
#[must_use]
pub(crate) fn settled_sync_facts(local_ahead: usize, local_behind: usize) -> SettledSyncFacts {
    let draft = git::CatalogSyncFacts {
        need: if local_behind > 0 {
            git::CatalogUpdateNeed::Pull
        } else {
            git::CatalogUpdateNeed::Current
        },
        ahead: local_ahead,
        behind: local_behind,
        counts_known: true,
    };
    let (ahead, behind, catalog_need) = github_sync_graph(Some(draft), local_ahead, local_behind);
    let need = catalog_need.unwrap_or(git::CatalogUpdateNeed::Current);
    SettledSyncFacts {
        facts: git::CatalogSyncFacts {
            need,
            ahead,
            behind,
            counts_known: true,
        },
        ahead,
        behind,
        catalog_need,
    }
}

/// One path's panel counts written by [`apply_settled_sync`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PanelSyncCounts {
    pub ahead: usize,
    pub behind: usize,
    pub catalog_need: Option<git::CatalogUpdateNeed>,
}

/// Facts stored for one path after [`settled_sync_facts`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SettledSyncFacts {
    pub facts: git::CatalogSyncFacts,
    pub ahead: usize,
    pub behind: usize,
    pub catalog_need: Option<git::CatalogUpdateNeed>,
}

/// In-memory sync rows a pull or push updates. Home fields belong to `open`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SyncSettleMemory {
    pub facts: HashMap<PathBuf, git::CatalogSyncFacts>,
    pub panels: HashMap<PathBuf, PanelSyncCounts>,
    pub open: Option<PathBuf>,
    pub home_need: Option<(PathBuf, git::CatalogUpdateNeed)>,
    pub home_checked: Option<PathBuf>,
}

/// Store a finished pull or push on `path`. Home fields change only when `path` is open.
pub(crate) fn apply_settled_sync(
    memory: &mut SyncSettleMemory,
    path: &Path,
    local_ahead: usize,
    local_behind: usize,
) {
    let settled = settled_sync_facts(local_ahead, local_behind);
    memory.facts.insert(path.to_path_buf(), settled.facts);
    if let Some(panel) = memory.panels.get_mut(path) {
        panel.ahead = settled.ahead;
        panel.behind = settled.behind;
        panel.catalog_need = settled.catalog_need;
    }
    if memory.open.as_deref() == Some(path) {
        let need = settled.catalog_need.unwrap_or(settled.facts.need);
        memory.home_need = Some((path.to_path_buf(), need));
        memory.home_checked = Some(path.to_path_buf());
    }
}

/// Recompute `path` after a successful pull or push and store that result.
pub(crate) fn settle_sync_facts(reload: &HistoryReload, path: &Path) {
    let (local_ahead, local_behind) = git::unpublished_ahead_behind(path).unwrap_or((0, 0));
    let panel = reload
        .github_catalog_panel_cache
        .borrow()
        .get(path)
        .map(|snapshot| PanelSyncCounts {
            ahead: snapshot.ahead,
            behind: snapshot.behind,
            catalog_need: snapshot.catalog_need,
        });
    let mut memory = SyncSettleMemory {
        facts: reload.github_catalog_sync_facts.borrow().clone(),
        panels: HashMap::new(),
        open: reload.opened_repo.borrow().clone(),
        home_need: reload.github_home.sync_catalog_need.borrow().clone(),
        home_checked: reload.github_home.sync_checked_path.borrow().clone(),
    };
    if let Some(panel) = panel {
        memory.panels.insert(path.to_path_buf(), panel);
    }
    apply_settled_sync(&mut memory, path, local_ahead, local_behind);
    *reload.github_catalog_sync_facts.borrow_mut() = memory.facts;
    if let Some(counts) = memory.panels.get(path) {
        if let Some(snapshot) = reload.github_catalog_panel_cache.borrow_mut().get_mut(path) {
            snapshot.ahead = counts.ahead;
            snapshot.behind = counts.behind;
            snapshot.catalog_need = counts.catalog_need;
        }
    }
    *reload.github_home.sync_catalog_need.borrow_mut() = memory.home_need;
    *reload.github_home.sync_checked_path.borrow_mut() = memory.home_checked;
}

/// Record a finished pull or push using that path's own ahead and behind.
pub(crate) fn note_github_sync_settled(reload: &HistoryReload, path: &Path) {
    settle_sync_facts(reload, path);
}

/// History reloads after Pull only for the repository that is open.
#[must_use]
pub(crate) fn pull_finish_reloads_history(path_is_open: bool) -> bool {
    path_is_open
}

#[must_use]
pub(crate) fn github_account_sync_facts(
    reload: &HistoryReload,
    status: Option<&git::WorktreeStatus>,
) -> (github::PublishNeed, github::GithubSyncNeed, usize, usize) {
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return (
            github::PublishNeed::SignInFirst,
            github::GithubSyncNeed::Idle,
            0,
            0,
        );
    };
    let login = settings::load_github_login(reload.settings.as_ref());
    let cache = reload.github_repos.borrow().clone();
    let catalog = reload
        .github_catalog_sync_facts
        .borrow()
        .get(&path)
        .copied();
    let head = status.map(super::repo_facts::RepoHeadFacts::from_status);
    match super::repo_facts::classify_repo_sync(&path, head, &login, &cache, catalog, None) {
        Ok(class) => (class.publish, class.need, class.ahead, class.behind),
        Err(_) => (
            github::PublishNeed::SignInFirst,
            github::GithubSyncNeed::Idle,
            0,
            0,
        ),
    }
}

pub(crate) fn sync_github_publish_bar(
    reload: &HistoryReload,
    status: Option<&git::WorktreeStatus>,
) {
    let login = settings::load_github_login(reload.settings.as_ref());
    let signed_in = super::library_picker::catalog_signed_in(reload);
    let opened = reload.opened_repo.borrow().clone();
    let repo_open = opened.is_some();
    let show_bar = github_account_bar_visible(repo_open);
    reload.changes.publish_bar.set_visible(show_bar);
    paint_github_account_refresh(reload);
    if !show_bar {
        reload.github_home.panel.push_status.set_visible(false);
        reload.github_home.about_source_info.set_visible(false);
        if github_account_view_open(reload) {
            set_github_account_open(reload, false);
        }
        return;
    }
    let Some(path) = opened else {
        return;
    };
    let account_on = settings::github_account_enabled(reload.settings.as_ref());
    let cache = reload.github_repos.borrow().clone();
    let catalog = reload
        .github_catalog_sync_facts
        .borrow()
        .get(&path)
        .copied();
    let head = status.map(super::repo_facts::RepoHeadFacts::from_status);
    let work = status.map(|status| crate::library::library_work_hint(&path, status));
    let class =
        super::repo_facts::classify_repo_sync(&path, head, &login, &cache, catalog, None).ok();
    let target = super::library_picker::repo_action_target(reload);
    let stored = reload.github_home.stored_freshness.borrow();
    let same = target.as_deref() == Some(path.as_path());
    let archive = if same {
        stored
            .as_ref()
            .filter(|(have, _)| have == &path)
            .map(|(_, state)| *state)
    } else {
        None
    };
    let archive_offer = if same {
        super::repo_facts::repo_archive_offer(&path, stored.as_ref())
    } else {
        None
    };
    drop(stored);
    let clone_state = crate::worktree::clone_record::read_clone_state(&path);
    super::github_home::sync_clone_source_info(
        &reload.github_home.about_source_info,
        clone_state.as_ref(),
    );
    let is_linked_clone = clone_state.as_ref().is_some_and(|state| state.linked);
    let linked = super::github_home::github_home_repo(reload).is_some();
    let checking = reload.github_home.sync_check_inflight.get() && github_account_view_open(reload);
    let busy_kind = reload.repo_busy.kind(&path);
    let inflight = super::repo_busy::panel_inflight(busy_kind, checking);
    let facts = github::RepoPanelFacts {
        has_worktree: true,
        is_open: true,
        offer: class
            .as_ref()
            .map(|class| class.offer)
            .unwrap_or(github::RepositoryRemoteOffer::SignInFirst),
        linked,
        cloud_only: false,
        head_born: class.as_ref().is_none_or(|class| class.head_born),
        sync: class.as_ref().map(|class| class.need),
        ahead: class.as_ref().map(|class| class.ahead).unwrap_or(0),
        behind: class.as_ref().map(|class| class.behind).unwrap_or(0),
        // Account off hides Sign in. The primary stays the sync or archive action.
        signed_in: signed_in || !account_on || is_linked_clone,
        inflight,
        archive,
        archive_offer,
        about_fetching: reload.github_about_inflight.get(),
        work,
    };
    let view = github::repo_panel_view(&facts);
    let hold = super::repo_busy::holds_button_label(busy_kind);
    let target = super::repo_panel::RepoPanelTarget::Path(path.clone());
    super::repo_panel::paint_repo_panel(
        &reload.github_home.panel,
        &view,
        Some(&target),
        &reload.github_home.about_edit,
        &reload.github_home.about_spin,
        hold,
    );
    super::repo_panel::apply_linked_clone_push(&reload.github_home.panel, &path);
    let unreachable = reload.github_unreachable_clones.borrow().contains(&path);
    super::repo_panel::apply_unreachable_clone_source(
        &reload.github_home.panel,
        &path,
        unreachable,
    );
    if clone_state.is_some() {
        reload.github_home.about_edit.set_visible(false);
        reload.github_home.about_edit.set_sensitive(false);
    }
    if !account_on {
        reload.github_home.panel.sign_in.set_visible(false);
    }
}

fn sync_change_sections(reload: &HistoryReload, status: &git::WorktreeStatus) {
    let mut unstaged = 0usize;
    let mut staged = 0usize;
    let mut conflicts = 0usize;
    for entry in &status.entries {
        if change_entry_is_conflict(entry) {
            conflicts += 1;
            continue;
        }
        if entry.unstaged.is_some() {
            unstaged += 1;
        }
        if entry.staged.is_some() {
            staged += 1;
        }
    }
    let pending = files_pending_commit(&status.entries);
    let show = change_section_shows(
        conflicts > 0,
        unstaged,
        staged,
        pending,
        commits_allowed(reload),
    );
    reload.changes.conflicts_wrap.set_visible(conflicts > 0);
    reload.changes.unstaged_wrap.set_visible(show.unstaged);
    reload.changes.staged_wrap.set_visible(show.staged);
    reload
        .changes
        .pending_label
        .set_label(&pending_commit_label(pending));
    reload.changes.pending_wrap.set_visible(show.pending);
    apply_change_section_gaps(reload);
}

fn apply_change_section_gaps(reload: &HistoryReload) {
    let sections = [
        &reload.changes.conflicts_wrap,
        &reload.changes.pending_wrap,
        &reload.changes.unstaged_wrap,
        &reload.changes.staged_wrap,
    ];
    let visible: Vec<bool> = sections
        .iter()
        .map(|section| section.is_visible())
        .collect();
    for (section, gap) in sections.iter().zip(change_section_margins(&visible)) {
        if section.margin_top() != gap {
            section.set_margin_top(gap);
        }
    }
}

pub(crate) fn sync_undo_commit_visible(
    reload: &HistoryReload,
    status: Option<&git::WorktreeStatus>,
) {
    let conflicted = status.is_some_and(git::WorktreeStatus::has_conflicts);
    let has_status = status.is_some();
    let tip_unpublished = reload
        .opened_repo
        .borrow()
        .as_deref()
        .and_then(|path| git::classify_push_readiness(path).ok())
        .is_some_and(|readiness| git::tip_unpublished_from_readiness(&readiness));
    let show_undo = undo_commit_visible(
        stash_files_view_open(reload),
        conflicted,
        has_status,
        tip_unpublished,
    );
    reload.changes.undo_bar.set_visible(has_status);
    reload.changes.undo_commit.set_visible(show_undo);
    reload.changes.undo_commit_clean.set_visible(show_undo);
}

pub(crate) fn sync_composer_visible(reload: &HistoryReload, status: Option<&git::WorktreeStatus>) {
    let on_github = reload.sidebar_mode.get() == git::SidebarMode::Changes
        && reload.changes.tab.get() == workdir::RepoTab::Commits;
    let clean = status.is_some_and(git::WorktreeStatus::is_clean);
    let conflicted = status.is_some_and(git::WorktreeStatus::has_conflicts);
    let show = composer_shows(
        on_github,
        stash_files_view_open(reload),
        clean,
        commits_allowed(reload),
    );
    reload.changes.composer.set_visible(show);
    apply_composer_conflict_lock(reload, show && conflicted);
}

fn apply_composer_conflict_lock(reload: &HistoryReload, lock: bool) {
    let on = composer_inputs_enabled(lock);
    reload.changes.subject.set_editable(on);
    reload.changes.subject.set_sensitive(on);
    reload.changes.body.set_editable(on);
    reload.changes.body.set_sensitive(on);
    reload.changes.subject_suggest.set_sensitive(on);
    reload.changes.comment_suggest.set_sensitive(on);
    reload.changes.composer_notice.set_visible(lock);
    if lock {
        reload.changes.commit.set_sensitive(false);
        reload.commit_action.set_enabled(false);
        reload
            .changes
            .commit
            .set_tooltip_text(Some(CONFLICT_COMMIT_NOTICE));
    }
}

fn fill_stashes(reload: &HistoryReload, status: &git::WorktreeStatus) -> usize {
    if reload.changes.stash_review.borrow().is_some() {
        let n = listbox_len(&reload.changes.stashes);
        update_stash_files_count(reload, n);
        return n;
    }
    let prepared = take_open_stashes(reload);
    let entries = if let Some((entries, error)) = prepared {
        if let Some(err) = error {
            reload.post_toast(adw::Toast::new(&format!("Could not list stashes: {err}")));
        }
        entries
    } else {
        let repo = reload.opened_repo.borrow().clone();
        match repo.as_deref() {
            Some(path) => match git::list_stashes(path) {
                Ok(entries) => entries,
                Err(err) => {
                    reload.post_toast(adw::Toast::new(&format!("Could not list stashes: {err}")));
                    Vec::new()
                }
            },
            None => Vec::new(),
        }
    };
    let listed = stash_listing_from_entries(&entries);
    let shown = reload.changes.stash_listing.borrow().clone();
    if !stash_list_rebuild_needed(false, &listed, &shown) {
        let files = listed.len();
        let can_stash = status.staged_count() > 0 && !status.has_conflicts();
        reload.changes.stash_save.set_visible(can_stash);
        update_stash_files_count(reload, files);
        if files == 0 {
            leave_stash_files_view(reload);
        }
        return files;
    }
    let keep = reload.changes.stash_current.borrow().clone();
    clear_listbox(&reload.changes.stashes);
    reload.changes.stash_current.replace(None);
    let mut files = 0usize;
    for entry in &entries {
        for path in &entry.paths {
            append_stash_file_listing_row(
                &reload.changes.stashes,
                entry.index,
                path,
                &entry.message,
                reload,
            );
            files += 1;
        }
    }
    if let Some((index, path)) = keep {
        if stash_list_has_path(&reload.changes.stashes, &path) {
            reload
                .changes
                .stash_current
                .replace(Some((index, path.clone())));
            highlight_stash_file(&reload.changes.stashes, &path);
        }
    }
    reload.changes.stash_listing.replace(listed);
    let can_stash = status.staged_count() > 0 && !status.has_conflicts();
    reload.changes.stash_save.set_visible(can_stash);
    update_stash_files_count(reload, files);
    if files == 0 {
        leave_stash_files_view(reload);
    }
    files
}

#[must_use]
fn stash_listing_from_entries(entries: &[git::StashEntry]) -> Vec<(usize, String, String)> {
    let mut listed = Vec::new();
    for entry in entries {
        for path in &entry.paths {
            listed.push((entry.index, path.clone(), entry.message.clone()));
        }
    }
    listed
}

/// Rebuild stash rows only when Review each is idle and the listing changed.
#[must_use]
fn stash_list_rebuild_needed(
    reviewing: bool,
    listed: &[(usize, String, String)],
    shown: &[(usize, String, String)],
) -> bool {
    !reviewing && listed != shown
}

fn stash_list_has_path(list: &gtk::ListBox, path: &str) -> bool {
    let mut i = 0;
    while let Some(row) = list.row_at_index(i) {
        if stash_row_matches_path(&row, path) {
            return true;
        }
        i += 1;
    }
    false
}

fn leave_stash_files_view(reload: &HistoryReload) {
    let open = stash_files_view_open(reload);
    let reviewing = reload.changes.stash_review.borrow().is_some();
    if !open && !reviewing {
        return;
    }
    reload.changes.stash_review.replace(None);
    reload.changes.stash_review_continue.set(false);
    reload.preview.clear_stash_compare_chrome();
    if open {
        set_stash_files_open(reload, false);
    }
    if let Some(status) = reload.changes.last.borrow().clone() {
        sync_changes_layout(reload, &status);
    }
}

fn update_stash_files_count(reload: &HistoryReload, n: usize) {
    let label = if n == 0 {
        "0".to_string()
    } else {
        n.to_string()
    };
    reload.changes.stash_files_count.set_label(&label);
    reload.changes.stash_files_count_clean.set_label(&label);
    let show = n > 0;
    reload.changes.stash_files_count.set_visible(show);
    reload.changes.stash_files_count_clean.set_visible(show);
    reload.changes.stash_files.set_sensitive(show);
    reload.changes.stash_files_clean.set_sensitive(show);
}

pub(crate) fn set_stash_files_open(reload: &HistoryReload, on: bool) {
    if reload.changes.stash_files_syncing.get() {
        return;
    }
    reload.changes.stash_files_open.set(on);
    reload.changes.stash_files_syncing.set(true);
    reload.changes.stash_files.set_active(on);
    reload.changes.stash_files_clean.set_active(on);
    reload.changes.stash_files_syncing.set(false);
    if on {
        reload.changes.github_account_open.set(false);
    }
    let animate = reload.opened_repo.borrow().is_some();
    paint_stash_files_cover(reload, animate);
    paint_github_account_cover(reload, animate);
    if on {
        reload.preview.clear_hunk_chrome();
    } else {
        reload.changes.stash_current.replace(None);
    }
    let status = reload.changes.last.borrow().clone();
    sync_composer_visible(reload, status.as_ref());
    sync_undo_commit_visible(reload, status.as_ref());
    sync_github_publish_bar(reload, status.as_ref());
    sync_github_clean_chrome(reload, status.as_ref());
}

fn bind_stash_files(reload: &HistoryReload) {
    if reload.changes.stash_files_bound.get() {
        return;
    }
    reload.changes.stash_files_bound.set(true);
    let toggle = clone!(
        #[strong]
        reload,
        move |button: &gtk::ToggleButton| {
            if reload.changes.stash_files_syncing.get() {
                return;
            }
            let on = button.is_active();
            set_stash_files_open(&reload, on);
            if !on {
                if let Some(status) = reload.changes.last.borrow().as_ref() {
                    sync_changes_layout(&reload, status);
                }
            }
        }
    );
    reload.changes.stash_files.connect_toggled(clone!(
        #[strong]
        toggle,
        move |button| toggle(button)
    ));
    reload.changes.stash_files_clean.connect_toggled(clone!(
        #[strong]
        toggle,
        move |button| toggle(button)
    ));
}

pub(crate) fn set_github_account_open(reload: &HistoryReload, on: bool) {
    reload.changes.github_account_open.set(on);
    if on {
        reload.changes.stash_files_open.set(false);
        reload.changes.stash_files_syncing.set(true);
        reload.changes.stash_files.set_active(false);
        reload.changes.stash_files_clean.set_active(false);
        reload.changes.stash_files_syncing.set(false);
    }
    let animate = reload.opened_repo.borrow().is_some();
    paint_stash_files_cover(reload, animate);
    paint_github_account_cover(reload, animate);
    if on {
        deselect_change_file_preview(reload);
        sync_github_home(reload);
    }
    let status = reload.changes.last.borrow();
    sync_composer_visible(reload, status.as_ref());
    sync_undo_commit_visible(reload, status.as_ref());
    sync_github_publish_bar(reload, status.as_ref());
    drop(status);
    if on {
        refresh_github_sync_check(reload);
        if reload.changes.tab.get() == workdir::RepoTab::Commits {
            arm_account_push_default(reload, true);
        }
    } else {
        clear_account_push_default(reload);
        if let Some(status) = reload.changes.last.borrow().as_ref() {
            sync_changes_layout(reload, status);
        }
    }
}

/// Enter runs **Push** while Repository Management is open.
/// `focus` moves the focus ring onto **Push** after the page finishes opening.
/// **Edit** otherwise takes that ring when the cover appears.
pub(crate) fn arm_account_push_default(reload: &HistoryReload, focus: bool) {
    if reload.github_catalog_dialog.borrow().is_some() {
        return;
    }
    let button = reload.github_home.publish_push.clone();
    if !button.is_visible() {
        return;
    }
    if let Some(window) = account_push_window(&button) {
        window.set_default_widget(Some(&button));
    }
    if !focus {
        return;
    }
    let reload = reload.clone();
    glib::idle_add_local_full(glib::Priority::LOW, move || {
        let still = reload.changes.tab.get() == workdir::RepoTab::Commits
            && github_account_view_open(&reload)
            && button.is_visible();
        if still {
            let _ = button.grab_focus();
        }
        glib::ControlFlow::Break
    });
}

pub(crate) fn clear_account_push_default(reload: &HistoryReload) {
    let button = &reload.github_home.publish_push;
    let Some(window) = account_push_window(button) else {
        return;
    };
    let armed = window
        .default_widget()
        .is_some_and(|widget| widget == button.clone().upcast::<gtk::Widget>());
    if armed {
        window.set_default_widget(None::<&gtk::Widget>);
    }
}

fn account_push_window(button: &gtk::Button) -> Option<gtk::Window> {
    button
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok())
}

fn bind_github_account(reload: &HistoryReload) {
    if reload.changes.github_account_bound.get() {
        return;
    }
    reload.changes.github_account_bound.set(true);
}

fn bind_stash_save(reload: &HistoryReload) {
    if reload.changes.stash_bound.get() {
        return;
    }
    reload.changes.stash_bound.set(true);
    reload.changes.stash_save.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            stash_save_staged(&reload);
        }
    ));
    reload.changes.stash_pop_all.connect_clicked(clone!(
        #[strong]
        reload,
        move |button| {
            confirm_unstash_all(&reload, button);
        }
    ));
    reload.changes.discard_all.connect_clicked(clone!(
        #[strong]
        reload,
        move |button| {
            confirm_discard_all(&reload, button);
        }
    ));
}

fn bind_undo_last_commit(reload: &HistoryReload) {
    if reload.changes.undo_bound.get() {
        return;
    }
    reload.changes.undo_bound.set(true);
    reload.changes.undo_commit.connect_clicked(clone!(
        #[strong]
        reload,
        move |button| {
            confirm_undo_last_commit(&reload, button);
        }
    ));
    reload.changes.undo_commit_clean.connect_clicked(clone!(
        #[strong]
        reload,
        move |button| {
            confirm_undo_last_commit(&reload, button);
        }
    ));
}

#[must_use]
pub(crate) fn undo_last_commit_heading() -> &'static str {
    "Undo the last commit?"
}

const UNDO_DIALOG_PREF_WIDTH: i32 = 590;
const UNDO_DIALOG_PREF_WIDTH_SPLIT: i32 = 700;
const UNDO_DIALOG_PREF_HEIGHT: i32 = 420;
const UNDO_DIALOG_MARGIN: i32 = 48;
const UNDO_DIALOG_FALLBACK_WIDTH: i32 = 1120;
const UNDO_DIALOG_FALLBACK_HEIGHT: i32 = 640;
const UNDO_MESSAGE_WIDTH: i32 = 280;
const UNDO_LIST_MIN_WIDTH: i32 = 200;

/// Preferred dialog width, never larger than the window minus a margin.
/// Message + Files, or message + Files | Stash, uses the matching preference.
#[must_use]
pub(crate) fn undo_dialog_width(window_width: i32, split_lists: bool) -> i32 {
    let inner = window_width.saturating_sub(UNDO_DIALOG_MARGIN).max(1);
    let pref = if split_lists {
        UNDO_DIALOG_PREF_WIDTH_SPLIT
    } else {
        UNDO_DIALOG_PREF_WIDTH
    };
    pref.min(inner)
}

#[cfg(test)]
#[must_use]
pub(crate) fn undo_list_min_width() -> i32 {
    UNDO_LIST_MIN_WIDTH
}

/// Preferred dialog height, never larger than the window minus a margin.
#[must_use]
pub(crate) fn undo_dialog_height(window_height: i32) -> i32 {
    let inner = window_height.saturating_sub(UNDO_DIALOG_MARGIN).max(1);
    UNDO_DIALOG_PREF_HEIGHT.min(inner)
}

/// Scroll cap for the file list so the extra child cannot fill the window.
#[must_use]
pub(crate) fn undo_file_list_max_height(dialog_height: i32) -> i32 {
    dialog_height.saturating_sub(200).clamp(96, 240)
}

#[must_use]
pub(crate) fn undo_path_basename(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
        .to_string()
}

#[cfg(test)]
#[must_use]
pub(crate) fn undo_path_subtitle(path: &str) -> String {
    Path::new(path)
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty() && *parent != Path::new("."))
        .and_then(|parent| parent.to_str())
        .unwrap_or("")
        .to_string()
}

#[must_use]
pub(crate) fn undo_last_commit_body(preview: Option<&git::SoftUndoPreview>) -> String {
    let mut body = String::from(
        "Files stay staged and the message returns to the composer. Only unpublished commits.",
    );
    if preview.is_some_and(|preview| !preview.conflicting_paths.is_empty()) {
        body.push_str(" Overlapping uncommitted edits will be stashed.");
    }
    body
}

fn undo_dialog_host_size(widget: &impl IsA<gtk::Widget>) -> (i32, i32) {
    let Some(root) = widget.root() else {
        return (UNDO_DIALOG_FALLBACK_WIDTH, UNDO_DIALOG_FALLBACK_HEIGHT);
    };
    let Ok(win) = root.downcast::<gtk::Window>() else {
        return (UNDO_DIALOG_FALLBACK_WIDTH, UNDO_DIALOG_FALLBACK_HEIGHT);
    };
    let width = win.width();
    let height = win.height();
    (
        if width > 0 {
            width
        } else {
            UNDO_DIALOG_FALLBACK_WIDTH
        },
        if height > 0 {
            height
        } else {
            UNDO_DIALOG_FALLBACK_HEIGHT
        },
    )
}

fn undo_row_box() -> gtk::Box {
    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    box_.set_margin_start(0);
    box_.set_margin_end(CHANGE_ROW_X_END);
    box_.set_margin_top(CHANGE_ROW_Y_PAD);
    box_.set_margin_bottom(CHANGE_ROW_Y_PAD);
    box_
}

fn undo_path_row(path: &str) -> gtk::ListBoxRow {
    let name = gtk::Label::builder()
        .label(undo_path_basename(path))
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .xalign(0.0)
        .hexpand(true)
        .tooltip_text(path)
        .css_classes(["commit-file-name"])
        .build();
    let box_ = undo_row_box();
    box_.append(&change_file_icon(path));
    box_.append(&name);
    gtk::ListBoxRow::builder()
        .child(&box_)
        .activatable(false)
        .selectable(false)
        .tooltip_text(path)
        .css_classes(["commit-file"])
        .build()
}

pub(crate) fn undo_path_list(title: &str, paths: &[String], max_height: i32) -> gtk::Box {
    let wrap = gtk::Box::new(gtk::Orientation::Vertical, 6);
    wrap.set_hexpand(true);
    wrap.set_size_request(UNDO_LIST_MIN_WIDTH, -1);
    let heading = gtk::Label::builder()
        .label(title)
        .halign(gtk::Align::Start)
        .css_classes(["heading"])
        .build();
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .show_separators(false)
        .css_classes(["history-list", "repo-tree", "changes-files"])
        .build();
    if paths.is_empty() {
        let empty = gtk::Label::builder()
            .label("No files")
            .xalign(0.0)
            .css_classes(["dim-label", "caption"])
            .build();
        let box_ = undo_row_box();
        box_.append(&empty);
        list.append(
            &gtk::ListBoxRow::builder()
                .child(&box_)
                .activatable(false)
                .selectable(false)
                .css_classes(["commit-file"])
                .build(),
        );
    } else {
        for path in paths {
            list.append(&undo_path_row(path));
        }
    }
    let row_h = CHANGE_ICON_PX + CHANGE_ROW_Y_PAD * 2;
    let min_height = (paths.len().max(1) as i32 * row_h).clamp(row_h, row_h * 4);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .propagate_natural_height(true)
        .min_content_width(UNDO_LIST_MIN_WIDTH)
        .min_content_height(min_height.min(max_height))
        .max_content_height(max_height)
        .hexpand(true)
        .vexpand(true)
        .css_classes(["history-scroll"])
        .child(&list)
        .build();
    wrap.append(&heading);
    wrap.append(&scroll);
    wrap
}

pub(crate) fn undo_message_snapshot(preview: &git::SoftUndoPreview) -> gtk::Box {
    let wrap = gtk::Box::new(gtk::Orientation::Vertical, 6);
    wrap.set_hexpand(false);
    wrap.set_size_request(UNDO_MESSAGE_WIDTH, -1);
    let id = gtk::Label::builder()
        .label(&preview.short_id)
        .selectable(true)
        .halign(gtk::Align::Start)
        .css_classes(["caption", "dim-label", "monospace"])
        .build();
    clear_selection_on_open(&id);
    wrap.append(&id);
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("changes-composer-card");
    let subject = gtk::Label::builder()
        .label(&preview.subject)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .selectable(true)
        .margin_start(4)
        .margin_end(4)
        .margin_top(4)
        .margin_bottom(2)
        .css_classes(["changes-composer-field"])
        .build();
    clear_selection_on_open(&subject);
    card.append(&subject);
    if !preview.body.is_empty() {
        let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
        sep.add_css_class("changes-composer-sep");
        card.append(&sep);
        let body = gtk::Label::builder()
            .label(&preview.body)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .xalign(0.0)
            .selectable(true)
            .margin_start(4)
            .margin_end(4)
            .margin_top(2)
            .margin_bottom(4)
            .css_classes(["changes-composer-field"])
            .build();
        clear_selection_on_open(&body);
        card.append(&body);
    }
    wrap.append(&card);
    wrap
}

fn undo_last_commit_extra(
    preview: &git::SoftUndoPreview,
    list_max_height: i32,
    dialog_width: i32,
) -> gtk::Box {
    let extra = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    extra.set_hexpand(true);
    extra.set_size_request(dialog_width, -1);
    extra.append(&undo_message_snapshot(preview));
    let files = undo_path_list("Files", &preview.paths, list_max_height);
    if preview.conflicting_paths.is_empty() {
        extra.append(&files);
    } else {
        let columns = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        columns.set_hexpand(true);
        columns.set_homogeneous(true);
        columns.append(&files);
        columns.append(&undo_path_list(
            "Stash",
            &preview.conflicting_paths,
            list_max_height,
        ));
        extra.append(&columns);
    }
    extra
}

pub(crate) fn build_undo_last_commit_dialog(
    heading: &str,
    body: &str,
    width: i32,
) -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .body(body)
        .content_width(width)
        .follows_content_size(true)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("undo", "Undo");
    dialog.set_response_appearance("undo", adw::ResponseAppearance::Suggested);
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog
}

pub(crate) fn confirm_undo_last_commit(reload: &HistoryReload, trigger: &impl IsA<gtk::Widget>) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let preview = git::load_soft_undo_preview(&repo).ok();
    let (host_w, host_h) = undo_dialog_host_size(trigger);
    let split_lists = preview
        .as_ref()
        .is_some_and(|preview| !preview.conflicting_paths.is_empty());
    let width = undo_dialog_width(host_w, split_lists);
    let list_max = undo_file_list_max_height(undo_dialog_height(host_h));
    let dialog = build_undo_last_commit_dialog(
        undo_last_commit_heading(),
        &undo_last_commit_body(preview.as_ref()),
        width,
    );
    if let Some(preview) = preview.as_ref() {
        dialog.set_extra_child(Some(&undo_last_commit_extra(preview, list_max, width)));
    }
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "undo" {
                    return;
                }
                with_worktree_git_identity(
                    &reload,
                    &repo,
                    "Could not undo last commit",
                    clone!(
                        #[strong]
                        reload,
                        #[strong]
                        repo,
                        move || {
                            match git::soft_undo_last_commit(&repo) {
                                Ok(preview) => {
                                    set_composer_message(
                                        &reload.changes.subject,
                                        &reload.changes.body,
                                        &preview.subject,
                                        &preview.body,
                                    );
                                    if !preview.conflicting_paths.is_empty() {
                                        let n = preview.conflicting_paths.len();
                                        reload.post_toast(adw::Toast::new(&format!(
                                            "Stashed {n} overlapping file(s)."
                                        )));
                                    }
                                    refresh_changes(&reload);
                                    reload_history_scope(&repo, &reload);
                                }
                                Err(err) => reload.post_toast(adw::Toast::new(&format!(
                                    "Could not undo last commit: {err}"
                                ))),
                            }
                        }
                    ),
                );
            }
        ),
    );
    dialog.present(Some(trigger));
}

fn append_stash_file_listing_row(
    list: &gtk::ListBox,
    index: usize,
    path: &str,
    message: &str,
    reload: &HistoryReload,
) {
    let row = stash_file_row(index, path, message, reload);
    list.append(&row);
}

fn stash_file_row(
    index: usize,
    path: &str,
    message: &str,
    reload: &HistoryReload,
) -> gtk::ListBoxRow {
    let display = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path);
    let name = gtk::Label::builder()
        .label(display)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .xalign(0.0)
        .hexpand(true)
        .tooltip_text(path)
        .css_classes(["commit-file-name"])
        .build();
    let box_ = change_row_box();
    box_.append(&change_file_icon(path));
    box_.append(&name);
    let restore = compact_change_button(
        gtk::Button::builder()
            .icon_name("document-revert-symbolic")
            .valign(gtk::Align::Center)
            .has_frame(false)
            .tooltip_text("Unstash")
            .css_classes(["flat", "change-stash-unstash"])
            .build(),
    );
    restore.update_property(&[gtk::accessible::Property::Label("Unstash")]);
    let unstash_path = path.to_string();
    let drop_path = path.to_string();
    let delete = compact_change_button(
        gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .valign(gtk::Align::Center)
            .has_frame(false)
            .tooltip_text("Delete this file")
            .css_classes(["flat", "change-stash-drop"])
            .build(),
    );
    delete.update_property(&[gtk::accessible::Property::Label("Delete this file")]);
    restore.connect_clicked(clone!(
        #[strong]
        reload,
        move |button| {
            if reload.changes.stash_review.borrow().is_some() {
                return;
            }
            confirm_stash_pop(&reload, index, &unstash_path, button);
        }
    ));
    let restore_click = gtk::GestureClick::new();
    restore_click.set_button(1);
    restore_click.set_propagation_phase(gtk::PropagationPhase::Capture);
    restore_click.connect_pressed(|gesture, _, _, _| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
    });
    restore.add_controller(restore_click);
    delete.connect_clicked(clone!(
        #[strong]
        reload,
        move |button| {
            if reload.changes.stash_review.borrow().is_some() {
                return;
            }
            confirm_stash_drop(&reload, index, &drop_path, button);
        }
    ));
    let delete_click = gtk::GestureClick::new();
    delete_click.set_button(1);
    delete_click.set_propagation_phase(gtk::PropagationPhase::Capture);
    delete_click.connect_pressed(|gesture, _, _, _| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
    });
    delete.add_controller(delete_click);
    box_.append(&restore);
    box_.append(&delete);
    let tip = if message.is_empty() {
        path.to_string()
    } else {
        format!("{path}\n{message}")
    };
    let row = gtk::ListBoxRow::builder()
        .child(&box_)
        .activatable(true)
        .selectable(true)
        .tooltip_text(&tip)
        .css_classes(["commit-file", "change-stash-file"])
        .build();
    let file = path.to_string();
    let click = gtk::GestureClick::new();
    click.set_button(1);
    click.connect_released(clone!(
        #[strong]
        reload,
        #[weak]
        row,
        #[strong]
        file,
        move |gesture, _, _, _| {
            on_stash_file_click(&reload, index, &file, &row, gesture.current_event_state());
        }
    ));
    row.add_controller(click);
    let right = gtk::GestureClick::new();
    right.set_button(workdir::tree_context_button());
    right.set_propagation_phase(gtk::PropagationPhase::Capture);
    right.connect_pressed(clone!(
        #[strong]
        reload,
        #[weak]
        row,
        #[strong]
        file,
        move |gesture, n_press, x, y| {
            if n_press != 1 {
                return;
            }
            let Some(origin) = gesture.widget() else {
                return;
            };
            if on_stash_file_right_click(&reload, index, &file, &row, &origin, x, y) {
                gesture.set_state(gtk::EventSequenceState::Claimed);
            }
        }
    ));
    row.add_controller(right);
    row
}

pub(crate) fn show_stash_file_sides(
    reload: &HistoryReload,
    index: usize,
    path: &str,
    row: &gtk::ListBoxRow,
) {
    if !stash_row_is_live(&reload.changes.stashes, row) {
        return;
    }
    restore_tools_half_for_file_preview(reload);
    {
        let mut session = reload.changes.stash_review.borrow_mut();
        if session
            .as_ref()
            .is_some_and(|session| session.remaining.is_empty() && session.done.is_empty())
        {
            *session = None;
        }
    }
    if select_stash_review_file(reload, index, path) {
        return;
    }
    let key = (index, path.to_string());
    if reload.changes.stash_current.borrow().as_ref() == Some(&key)
        && reload.preview.stash_compare.get()
        && reload.preview.stack.visible_child_name().as_deref() != Some("none")
    {
        ensure_stash_file_pick(reload, index, path);
        paint_change_picks(reload);
        return;
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    ensure_stash_file_pick(reload, index, path);
    reload.changes.stash_current.replace(Some(key.clone()));
    paint_change_picks(reload);
    reload.preview.clear_hunk_chrome();
    reload.preview.present_hunk_toggle(false, true);
    reload.preview.use_preview_line_counts(false);
    reload.preview.stash_compare.set(true);
    let kind = git::inspect_stash_path(&repo, index, path).ok();
    if !stash_row_is_live(&reload.changes.stashes, row) {
        return;
    }
    if !stash_preview_apply_allowed(&key, reload.changes.stash_current.borrow().as_ref()) {
        return;
    }
    match kind {
        Some(git::StashPathKind::Diverge {
            suggested,
            stash_unix,
            worktree_unix,
            ..
        }) => match git::load_stash_vs_worktree_sides(&repo, index, path) {
            Ok(sides) => {
                if !stash_preview_apply_allowed(
                    &key,
                    reload.changes.stash_current.borrow().as_ref(),
                ) {
                    return;
                }
                reload.preview.set_after_only(false);
                reload.preview.show_sides(&sides);
                reload.preview.set_stash_compare_chrome(
                    &format_commit_time(stash_unix),
                    &format_commit_time(worktree_unix),
                    suggested,
                );
                reload.preview.set_stash_keep_visible(true, suggested);
            }
            Err(err) => {
                reload.preview.stash_compare.set(false);
                reload.post_toast(adw::Toast::new(&format!(
                    "Could not load stash file: {err}"
                )));
            }
        },
        _ => match git::load_stash_only_sides(&repo, index, path) {
            Ok(sides) => {
                if !stash_preview_apply_allowed(
                    &key,
                    reload.changes.stash_current.borrow().as_ref(),
                ) {
                    return;
                }
                reload.preview.show_sides(&sides);
                reload.preview.set_stash_only_chrome();
            }
            Err(err) => {
                reload.preview.stash_compare.set(false);
                reload.post_toast(adw::Toast::new(&format!(
                    "Could not load stash file: {err}"
                )));
            }
        },
    }
}

#[must_use]
fn stash_row_is_live(list: &gtk::ListBox, row: &gtk::ListBoxRow) -> bool {
    let mut i = 0;
    while let Some(child) = list.row_at_index(i) {
        if child == *row {
            return true;
        }
        i += 1;
    }
    false
}

/// After inspect/load, paint only if this path is still the selected stash file.
#[must_use]
fn stash_preview_apply_allowed(
    started: &(usize, String),
    current: Option<&(usize, String)>,
) -> bool {
    current == Some(started)
}

pub(crate) fn confirm_unstash_all(reload: &HistoryReload, trigger: &impl IsA<gtk::Widget>) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    reload.changes.stash_review.replace(None);
    reload.changes.stash_review_continue.set(false);
    reload.preview.clear_stash_compare_chrome();
    let entries = match git::list_stashes(&repo) {
        Ok(entries) => entries,
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!("Could not list stashes: {err}")));
            return;
        }
    };
    if entries.is_empty() {
        return;
    }
    let mut previews = Vec::new();
    let mut resolve = false;
    for entry in &entries {
        match git::inspect_stash_pop(&repo, entry.index) {
            Ok(preview) => {
                resolve |= !preview.diverges().is_empty();
                previews.push(preview);
            }
            Err(err) => {
                reload.post_toast(adw::Toast::new(&format!("Could not inspect stash: {err}")));
                return;
            }
        }
    }
    if !resolve {
        apply_unstash_all(reload, &repo, git::StashKeepAll::Stashed);
        return;
    }
    present_stash_batch_conflict_dialog(reload, previews, true, trigger);
}

fn apply_unstash_all(reload: &HistoryReload, repo: &Path, rule: git::StashKeepAll) {
    reload.changes.stash_review_continue.set(false);
    match git::unstash_all(repo, rule) {
        Ok(_) => refresh_changes(reload),
        Err(err) => reload.post_toast(adw::Toast::new(&format!("Could not unstash all: {err}"))),
    }
}

fn apply_unstash_previews(
    reload: &HistoryReload,
    repo: &Path,
    previews: &[git::StashPopPreview],
    rule: git::StashKeepAll,
) {
    let mut jobs: Vec<(usize, String, git::KeepSide)> = Vec::new();
    for preview in previews {
        for entry in &preview.paths {
            jobs.push((
                preview.index,
                entry.path.clone(),
                git::keep_side_for_path(&entry.kind, rule),
            ));
        }
    }
    jobs.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut err = None;
    for (index, path, keep) in &jobs {
        if let Err(e) = git::unstash_path(repo, *index, path, *keep) {
            err = Some(e);
            break;
        }
    }
    match err {
        None => refresh_changes(reload),
        Some(err) => reload.post_toast(adw::Toast::new(&format!("Could not restore stash: {err}"))),
    }
}

/// Unstash the listed stash paths. Two or more use Unstash all’s Stashed /
/// Latest dialog on those files only.
pub(crate) fn unstash_selected_files(
    reload: &HistoryReload,
    picks: &[(usize, String)],
    trigger: &impl IsA<gtk::Widget>,
) {
    if picks.is_empty() {
        return;
    }
    if picks.len() == 1 {
        confirm_stash_pop(reload, picks[0].0, &picks[0].1, trigger);
        return;
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let mut grouped: std::collections::BTreeMap<usize, Vec<git::StashPathPreview>> =
        std::collections::BTreeMap::new();
    let mut resolve = false;
    for (index, path) in picks {
        match git::inspect_stash_path(&repo, *index, path) {
            Ok(kind) => {
                resolve |= matches!(kind, git::StashPathKind::Diverge { .. });
                grouped
                    .entry(*index)
                    .or_default()
                    .push(git::StashPathPreview {
                        path: path.clone(),
                        kind,
                    });
            }
            Err(err) => {
                reload.post_toast(adw::Toast::new(&format!("Could not inspect stash: {err}")));
                return;
            }
        }
    }
    let previews: Vec<git::StashPopPreview> = grouped
        .into_iter()
        .map(|(index, paths)| git::StashPopPreview { index, paths })
        .collect();
    if !resolve {
        apply_unstash_previews(reload, &repo, &previews, git::StashKeepAll::Stashed);
        return;
    }
    present_stash_batch_conflict_dialog(reload, previews, false, trigger);
}

/// Apply remembered identity when `repo.signature()` is missing.
///
/// `Ok(true)`: ready. `Ok(false)`: nothing on file (prompt Name and Email).
pub(crate) fn try_ensure_worktree_git_identity(
    reload: &HistoryReload,
    path: &Path,
) -> Result<bool, String> {
    let repo = git::open_repository(path).map_err(|err| err.to_string())?;
    if repo.signature().is_ok() {
        return Ok(true);
    }
    let (gs_name, gs_email) = settings::load_git_identity(reload.settings.as_ref());
    if git::git_identity_ready(&gs_name, &gs_email) {
        git::ensure_local_git_identity(path, &gs_name, &gs_email).map_err(|err| err.to_string())?;
        return Ok(true);
    }
    let (def_name, def_email) = git::default_git_identity();
    if git::git_identity_ready(&def_name, &def_email) {
        git::ensure_local_git_identity(path, &def_name, &def_email)
            .map_err(|err| err.to_string())?;
        return Ok(true);
    }
    Ok(false)
}

pub(crate) fn with_pull_git_identity(
    reload: &HistoryReload,
    path: &Path,
    on_ready: impl Fn() + 'static,
) {
    match crate::worktree::clone_record::read_clone_state_checked(path) {
        Ok(Some(state)) if state.linked => on_ready(),
        Ok(Some(_)) => reload.post_toast(adw::Toast::new(
            "This clone is detached. Source updates are disabled.",
        )),
        Ok(None) => with_worktree_git_identity(reload, path, "Could not pull", on_ready),
        Err(err) => reload.post_toast(adw::Toast::new(&format!("Could not pull: {err}"))),
    }
}

/// Ready now, or the Initiate Git Name/Email form then `on_ready`.
pub(crate) fn with_worktree_git_identity(
    reload: &HistoryReload,
    path: &Path,
    fail_prefix: &str,
    on_ready: impl Fn() + 'static,
) {
    match try_ensure_worktree_git_identity(reload, path) {
        Ok(true) => on_ready(),
        Ok(false) => {
            let path = path.to_path_buf();
            let fail_prefix = fail_prefix.to_string();
            present_git_identity_dialog(
                reload,
                "Name and Email",
                GIT_IDENTITY_REPO_BODY,
                "save",
                "Save",
                clone!(
                    #[strong]
                    reload,
                    move |name, email| {
                        if let Err(err) =
                            settings::store_git_identity(reload.settings.as_ref(), &name, &email)
                        {
                            reload.post_toast(adw::Toast::new(&err.to_string()));
                        }
                        if let Err(err) = git::ensure_local_git_identity(&path, &name, &email) {
                            reload.post_toast(adw::Toast::new(&format!("{fail_prefix}: {err}")));
                            return;
                        }
                        on_ready();
                    }
                ),
            );
        }
        Err(err) => reload.post_toast(adw::Toast::new(&format!("{fail_prefix}: {err}"))),
    }
}

fn stash_save_staged(reload: &HistoryReload) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let work = repo.clone();
    with_worktree_git_identity(
        reload,
        &repo,
        "Could not stash changes",
        clone!(
            #[strong]
            reload,
            move || {
                match git::stash_save(&work, "") {
                    Ok(_) => refresh_changes(&reload),
                    Err(err) => reload
                        .post_toast(adw::Toast::new(&format!("Could not stash changes: {err}"))),
                }
            }
        ),
    );
}

fn stash_save_one_path(reload: &HistoryReload, path: &str) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let file = path.to_string();
    let work = repo.clone();
    with_worktree_git_identity(
        reload,
        &repo,
        "Could not stash file",
        clone!(
            #[strong]
            reload,
            move || {
                match git::stash_save_path(&work, Path::new(&file), "") {
                    Ok(_) => refresh_changes(&reload),
                    Err(err) => {
                        reload.post_toast(adw::Toast::new(&format!("Could not stash file: {err}")))
                    }
                }
            }
        ),
    );
}

pub(crate) fn confirm_stash_pop(
    reload: &HistoryReload,
    index: usize,
    path: &str,
    trigger: &impl IsA<gtk::Widget>,
) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let kind = match git::inspect_stash_path(&repo, index, path) {
        Ok(kind) => kind,
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!("Could not inspect stash: {err}")));
            return;
        }
    };
    reload.changes.stash_review_continue.set(false);
    if matches!(kind, git::StashPathKind::Diverge { .. }) {
        let entry = git::StashPathPreview {
            path: path.to_string(),
            kind,
        };
        let preview = git::StashPopPreview {
            index,
            paths: vec![entry.clone()],
        };
        present_stash_file_conflict_dialog(reload, vec![preview], false, &entry, trigger);
        return;
    }
    apply_unstash_path(reload, &repo, index, path, git::KeepSide::Stashed);
}

fn stash_conflict_side_column(title: &str, when: &str, size: &str) -> gtk::Box {
    let col = gtk::Box::new(gtk::Orientation::Vertical, 4);
    col.set_hexpand(false);
    let heading = gtk::Label::builder()
        .label(title)
        .css_classes(["heading"])
        .halign(gtk::Align::Start)
        .build();
    let date = gtk::Label::builder()
        .label(when)
        .css_classes(["caption", "dim-label"])
        .halign(gtk::Align::Start)
        .selectable(true)
        .build();
    let bytes = gtk::Label::builder()
        .label(size)
        .css_classes(["caption", "dim-label"])
        .halign(gtk::Align::Start)
        .selectable(true)
        .build();
    col.append(&heading);
    col.append(&date);
    col.append(&bytes);
    col
}

fn present_stash_file_conflict_dialog(
    reload: &HistoryReload,
    previews: Vec<git::StashPopPreview>,
    unstash_all: bool,
    entry: &git::StashPathPreview,
    trigger: &impl IsA<gtk::Widget>,
) {
    let git::StashPathKind::Diverge {
        stash_unix,
        worktree_unix,
        stash_size,
        worktree_size,
        ..
    } = entry.kind
    else {
        present_stash_batch_conflict_dialog(reload, previews, unstash_all, trigger);
        return;
    };
    let path = gtk::Label::builder()
        .label(&entry.path)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .justify(gtk::Justification::Center)
        .max_width_chars(stash_file_conflict_path_max_chars())
        .selectable(true)
        .css_classes(["heading"])
        .build();
    let sides = gtk::Box::new(gtk::Orientation::Horizontal, 24);
    sides.set_hexpand(false);
    sides.set_halign(gtk::Align::Center);
    sides.set_margin_top(6);
    sides.set_margin_bottom(6);
    sides.append(&stash_conflict_side_column(
        "Stashed",
        &format_commit_time(stash_unix),
        &format_stash_file_size(stash_size),
    ));
    sides.append(&stash_conflict_side_column(
        "Latest",
        &format_commit_time(worktree_unix),
        &format_stash_file_size(worktree_size),
    ));
    let extra = gtk::Box::new(gtk::Orientation::Vertical, 12);
    extra.set_hexpand(false);
    extra.append(&path);
    extra.append(&sides);
    let dialog = adw::AlertDialog::builder()
        .heading(stash_file_conflict_question())
        .prefer_wide_layout(false)
        .presentation_mode(adw::DialogPresentationMode::Floating)
        .content_width(stash_file_conflict_dialog_width())
        .build();
    dialog.set_extra_child(Some(&extra));
    present_stash_keep_responses(reload, previews, unstash_all, dialog, trigger);
}

/// Adwaita `DIALOG_PREFERRED_WIDTH` (300sp at 1×). Narrower than three
/// response buttons in a row so compact layout stays stacked.
#[must_use]
pub(crate) fn stash_file_conflict_dialog_width() -> i32 {
    300
}

/// Cap the wrapped path so it cannot widen the dialog past three-button `wide_nat`.
#[must_use]
pub(crate) fn stash_file_conflict_path_max_chars() -> i32 {
    32
}

fn present_stash_batch_conflict_dialog(
    reload: &HistoryReload,
    previews: Vec<git::StashPopPreview>,
    unstash_all: bool,
    trigger: &impl IsA<gtk::Widget>,
) {
    let dialog = adw::AlertDialog::builder()
        .heading(stash_batch_conflict_question())
        .build();
    present_stash_keep_responses(reload, previews, unstash_all, dialog, trigger);
}

fn present_stash_keep_responses(
    reload: &HistoryReload,
    previews: Vec<git::StashPopPreview>,
    unstash_all: bool,
    dialog: adw::AlertDialog,
    trigger: &impl IsA<gtk::Widget>,
) {
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("stashed", "Stashed");
    dialog.add_response("latest", "Latest");
    dialog.set_response_appearance("latest", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("latest"));
    dialog.set_close_response("cancel");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                let rule = match response {
                    "stashed" => git::StashKeepAll::Stashed,
                    "latest" => git::StashKeepAll::Current,
                    _ => return,
                };
                let Some(repo) = reload.opened_repo.borrow().clone() else {
                    return;
                };
                if unstash_all {
                    apply_unstash_all(&reload, &repo, rule);
                } else {
                    apply_unstash_previews(&reload, &repo, &previews, rule);
                }
            }
        ),
    );
    dialog.present(Some(trigger));
}

fn bind_stash_compare(reload: &HistoryReload) {
    if reload.changes.stash_compare_bound.get() {
        return;
    }
    reload.changes.stash_compare_bound.set(true);
    reload.preview.keep_stashed.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| decide_stash_compare(&reload, git::KeepSide::Stashed)
    ));
    reload.preview.unstash_only.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| decide_stash_compare(&reload, git::KeepSide::Stashed)
    ));
    reload.preview.keep_latest.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| decide_stash_compare(&reload, git::KeepSide::Current)
    ));
}

fn start_stash_ab_review(
    reload: &HistoryReload,
    index: usize,
    remaining: Vec<git::StashPathPreview>,
    current: Option<git::StashPathPreview>,
    armed: bool,
) {
    if remaining.is_empty() && current.is_none() {
        return;
    }
    bind_stash_compare(reload);
    reload.preview.stash_compare.set(true);
    let paint = current.clone();
    *reload.changes.stash_review.borrow_mut() = Some(StashReview {
        index,
        current,
        remaining,
        done: std::collections::HashMap::new(),
        armed,
    });
    set_stash_files_open(reload, true);
    if let Some(entry) = paint {
        let Some(repo) = reload.opened_repo.borrow().clone() else {
            return;
        };
        paint_stash_review_entry(reload, &repo, index, &entry, armed);
    } else {
        show_next_stash_compare(reload);
    }
    if armed {
        return;
    }
    glib::timeout_add_local_once(
        std::time::Duration::from_millis(200),
        clone!(
            #[strong]
            reload,
            move || {
                if let Some(session) = reload.changes.stash_review.borrow_mut().as_mut() {
                    session.armed = true;
                }
                if let Some(session) = reload.changes.stash_review.borrow().as_ref() {
                    if let Some(current) = session.current.as_ref() {
                        if let git::StashPathKind::Diverge { suggested, .. } = current.kind {
                            reload.preview.set_stash_keep_visible(true, suggested);
                        }
                    }
                }
            }
        ),
    );
}

fn show_next_stash_compare(reload: &HistoryReload) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let finished = {
        let mut guard = reload.changes.stash_review.borrow_mut();
        match guard.as_mut() {
            Some(session)
                if stash_review_should_apply(
                    session.current.is_some(),
                    session.remaining.len(),
                    session.done.len(),
                ) =>
            {
                let index = session.index;
                let map = std::mem::take(&mut session.done);
                *guard = None;
                Some((index, map))
            }
            _ => None,
        }
    };
    if let Some((index, map)) = finished {
        reload.preview.clear_stash_compare_chrome();
        apply_stash_pop_resolved(reload, &repo, index, map);
        return;
    }
    let (stash_index, next, armed) = {
        let mut guard = reload.changes.stash_review.borrow_mut();
        let Some(session) = guard.as_mut() else {
            return;
        };
        if session.current.is_some() {
            return;
        }
        if session.remaining.is_empty() {
            return;
        }
        let next = session.remaining.remove(0);
        session.current = Some(next.clone());
        (session.index, next, session.armed)
    };
    if !matches!(next.kind, git::StashPathKind::Diverge { .. }) {
        {
            let mut guard = reload.changes.stash_review.borrow_mut();
            if let Some(session) = guard.as_mut() {
                session.current = None;
            }
        }
        show_next_stash_compare(reload);
        return;
    }
    paint_stash_review_entry(reload, &repo, stash_index, &next, armed);
}

pub(crate) fn cancel_stash_review(reload: &HistoryReload) {
    reload.changes.stash_review.replace(None);
    reload.changes.stash_review_continue.set(false);
    reload.preview.clear_stash_compare_chrome();
    if let Some(status) = reload.changes.last.borrow().clone() {
        let _ = fill_stashes(reload, &status);
    }
}

fn decide_stash_compare(reload: &HistoryReload, keep: git::KeepSide) {
    if reload.changes.stash_review.borrow().is_some() {
        finish_stash_compare(reload, keep);
        return;
    }
    let Some((index, path)) = reload.changes.stash_current.borrow().clone() else {
        return;
    };
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    apply_unstash_path(reload, &repo, index, &path, keep);
}

fn finish_stash_compare(reload: &HistoryReload, keep: git::KeepSide) {
    let path = {
        let mut session = reload.changes.stash_review.borrow_mut();
        let Some(session) = session.as_mut() else {
            return;
        };
        if !stash_review_keep_allowed(session.armed, session.current.is_some()) {
            return;
        }
        let Some(current) = session.current.take() else {
            return;
        };
        let path = current.path.clone();
        session.done.insert(current.path, keep);
        path
    };
    remove_stash_file_row(&reload.changes.stashes, &path);
    show_next_stash_compare(reload);
}

fn select_stash_review_file(reload: &HistoryReload, index: usize, path: &str) -> bool {
    let (stash_index, entry, armed) = {
        let mut guard = reload.changes.stash_review.borrow_mut();
        let Some(session) = guard.as_mut() else {
            return false;
        };
        if session.index != index {
            return false;
        }
        if session
            .current
            .as_ref()
            .is_some_and(|current| current.path == path)
        {
            let (stash_index, entry, armed) = (
                session.index,
                session.current.clone().expect("current"),
                session.armed,
            );
            drop(guard);
            let Some(repo) = reload.opened_repo.borrow().clone() else {
                return true;
            };
            paint_stash_review_entry(reload, &repo, stash_index, &entry, armed);
            return true;
        }
        let Some(pos) = session
            .remaining
            .iter()
            .position(|entry| entry.path == path)
        else {
            return false;
        };
        let next = session.remaining.remove(pos);
        if let Some(current) = session.current.take() {
            session.remaining.insert(0, current);
        }
        session.current = Some(next.clone());
        (session.index, next, session.armed)
    };
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return true;
    };
    paint_stash_review_entry(reload, &repo, stash_index, &entry, armed);
    true
}

fn paint_stash_review_entry(
    reload: &HistoryReload,
    repo: &Path,
    stash_index: usize,
    next: &git::StashPathPreview,
    armed: bool,
) {
    let git::StashPathKind::Diverge {
        suggested,
        stash_unix,
        worktree_unix,
        ..
    } = next.kind
    else {
        return;
    };
    match git::load_stash_vs_worktree_sides(repo, stash_index, &next.path) {
        Ok(sides) => {
            reload.preview.use_preview_line_counts(false);
            reload.preview.stash_compare.set(true);
            reload.preview.set_after_only(false);
            reload.preview.show_sides(&sides);
            reload.preview.set_stash_compare_chrome(
                &format_commit_time(stash_unix),
                &format_commit_time(worktree_unix),
                suggested,
            );
            reload.preview.set_stash_keep_visible(armed, suggested);
            highlight_stash_file(&reload.changes.stashes, &next.path);
            reload
                .changes
                .stash_current
                .replace(Some((stash_index, next.path.clone())));
            reload.content_host.set_visible_child_name("preview");
        }
        Err(err) => reload.post_toast(adw::Toast::new(&format!(
            "Could not compare stash file: {err}"
        ))),
    }
}

fn remove_stash_file_row(list: &gtk::ListBox, path: &str) {
    let mut i = 0;
    while let Some(row) = list.row_at_index(i) {
        if stash_row_matches_path(&row, path) {
            list.remove(&row);
            return;
        }
        i += 1;
    }
}

#[must_use]
fn stash_row_matches_path(row: &gtk::ListBoxRow, path: &str) -> bool {
    change_row_path(row)
        .map(|tip| tip == path || tip.starts_with(&format!("{path}\n")))
        .unwrap_or(false)
}

/// Apply the stash only after every on-screen file has an explicit Keep.
#[must_use]
fn stash_review_should_apply(has_current: bool, remaining: usize, decided: usize) -> bool {
    !has_current && remaining == 0 && decided > 0
}

#[must_use]
fn stash_review_keep_allowed(armed: bool, has_current: bool) -> bool {
    armed && has_current
}

/// Live Git refresh must not dismiss Stashed vs Latest.
#[must_use]
pub(crate) fn stash_review_holds_from_flags(stash_compare: bool, has_session: bool) -> bool {
    stash_compare || has_session
}

#[must_use]
pub(crate) fn stash_review_holds_preview(reload: &HistoryReload) -> bool {
    stash_review_holds_from_flags(
        reload.preview.stash_compare.get(),
        reload.changes.stash_review.borrow().is_some(),
    )
}

fn highlight_stash_file(list: &gtk::ListBox, path: &str) {
    let mut i = 0;
    while let Some(row) = list.row_at_index(i) {
        row.remove_css_class("selected");
        if stash_row_matches_path(&row, path) {
            row.add_css_class("selected");
        }
        i += 1;
    }
}

/// After removing row `at` from a listing of `len`, which row to show next.
#[must_use]
fn stash_listing_focus_after_remove(len: usize, at: usize) -> Option<usize> {
    if len <= 1 || at >= len {
        return None;
    }
    if at + 1 < len {
        Some(at)
    } else {
        Some(at.saturating_sub(1))
    }
}

#[must_use]
fn stash_listing_row_index(
    shown: &[(usize, String, String)],
    index: usize,
    path: &str,
) -> Option<usize> {
    shown
        .iter()
        .position(|(stash, name, _)| *stash == index && name == path)
}

fn focus_stash_listing_row(reload: &HistoryReload, at: usize) {
    let listing = reload.changes.stash_listing.borrow().clone();
    let Some((stash_index, path, _)) = listing.get(at).cloned() else {
        return;
    };
    let Some(row) = reload.changes.stashes.row_at_index(at as i32) else {
        return;
    };
    exclusive_stash_file(reload, stash_index, &path);
    show_stash_file_sides(reload, stash_index, &path, &row);
}

fn focus_next_stash_after_apply(reload: &HistoryReload, next: Option<usize>) {
    if !stash_files_view_open(reload) {
        return;
    }
    let n = listbox_len(&reload.changes.stashes);
    if n == 0 {
        return;
    }
    let at = next.filter(|index| *index < n).unwrap_or(0);
    focus_stash_listing_row(reload, at);
}

fn apply_unstash_path(
    reload: &HistoryReload,
    repo: &Path,
    index: usize,
    path: &str,
    keep: git::KeepSide,
) {
    match git::unstash_path(repo, index, path, keep) {
        Ok(()) => {
            let chain = reload.changes.stash_review_continue.get();
            let next = if chain {
                None
            } else {
                let shown = reload.changes.stash_listing.borrow().clone();
                stash_listing_row_index(&shown, index, path)
                    .and_then(|at| stash_listing_focus_after_remove(shown.len(), at))
            };
            refresh_changes(reload);
            if chain {
                continue_unstash_all_review(reload);
            } else {
                focus_next_stash_after_apply(reload, next);
            }
        }
        Err(err) => {
            reload.changes.stash_review_continue.set(false);
            reload.post_toast(adw::Toast::new(&format!("Could not restore stash: {err}")));
        }
    }
}

fn apply_stash_pop_resolved(
    reload: &HistoryReload,
    repo: &Path,
    index: usize,
    map: std::collections::HashMap<String, git::KeepSide>,
) {
    match git::stash_pop_resolved(repo, index, &map) {
        Ok(()) => {
            let chain = reload.changes.stash_review_continue.get();
            refresh_changes(reload);
            if chain {
                continue_unstash_all_review(reload);
            }
        }
        Err(err) => {
            reload.changes.stash_review_continue.set(false);
            reload.post_toast(adw::Toast::new(&format!("Could not restore stash: {err}")));
        }
    }
}

fn continue_unstash_all_review(reload: &HistoryReload) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        reload.changes.stash_review_continue.set(false);
        return;
    };
    loop {
        let entries = match git::list_stashes(&repo) {
            Ok(entries) => entries,
            Err(err) => {
                reload.changes.stash_review_continue.set(false);
                reload.post_toast(adw::Toast::new(&format!("Could not list stashes: {err}")));
                return;
            }
        };
        if entries.is_empty() {
            leave_stash_files_view(reload);
            return;
        }
        let preview = match git::inspect_stash_pop(&repo, 0) {
            Ok(preview) => preview,
            Err(err) => {
                reload.changes.stash_review_continue.set(false);
                reload.post_toast(adw::Toast::new(&format!("Could not inspect stash: {err}")));
                return;
            }
        };
        let remaining: Vec<git::StashPathPreview> =
            preview.diverges().into_iter().cloned().collect();
        if remaining.is_empty() {
            match git::stash_pop_resolved(&repo, 0, &std::collections::HashMap::new()) {
                Ok(()) => refresh_changes(reload),
                Err(err) => {
                    reload.changes.stash_review_continue.set(false);
                    reload.post_toast(adw::Toast::new(&format!("Could not restore stash: {err}")));
                    return;
                }
            }
            continue;
        }
        start_stash_ab_review(reload, 0, remaining, None, false);
        return;
    }
}

pub(crate) fn build_stash_drop_dialog(path: &str) -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading(stash_drop_heading())
        .body(stash_drop_path_body(path))
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("drop", "Delete");
    dialog.set_response_appearance("drop", adw::ResponseAppearance::Destructive);
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog
}

pub(crate) fn confirm_stash_drop(
    reload: &HistoryReload,
    index: usize,
    path: &str,
    trigger: &impl IsA<gtk::Widget>,
) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let file = path.to_string();
    let dialog = build_stash_drop_dialog(&file);
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "drop" {
                    return;
                }
                apply_stash_drop_path(&reload, &repo, index, &file);
            }
        ),
    );
    dialog.present(Some(trigger));
}

fn apply_stash_drop_path(reload: &HistoryReload, repo: &Path, index: usize, path: &str) {
    match git::stash_drop_path(repo, index, path) {
        Ok(()) => {
            let shown = reload.changes.stash_listing.borrow().clone();
            let next = stash_listing_row_index(&shown, index, path)
                .and_then(|at| stash_listing_focus_after_remove(shown.len(), at));
            refresh_changes(reload);
            focus_next_stash_after_apply(reload, next);
        }
        Err(err) => reload.post_toast(adw::Toast::new(&format!("Could not delete file: {err}"))),
    }
}

pub(crate) fn open_change_path_in_files(reload: &HistoryReload, rel: &Path) {
    if open_in_files_needs_leave(
        editor_needs_leave(reload),
        reload.changes.tree_current.borrow().as_deref(),
        rel,
    ) {
        request_leave_editor(
            reload,
            PendingLeave::OpenInFiles {
                rel: rel.to_path_buf(),
            },
        );
        return;
    }
    run_pending_leave(
        reload,
        PendingLeave::OpenInFiles {
            rel: rel.to_path_buf(),
        },
    );
}

/// Match Files-tree list-view small (16px icons, 3px row pad).
/// Start/end match `append_tree_row` at depth 0 (4px + expander column, 8px).
const CHANGE_ICON_PX: i32 = 16;
const CHANGE_ROW_Y_PAD: i32 = 3;
const CHANGE_ROW_X_START: i32 = 4;
const CHANGE_ROW_X_END: i32 = 8;

pub(crate) fn change_file_icon(path: &str) -> gtk::Image {
    let icon = file_mime_icon(path);
    icon.set_pixel_size(CHANGE_ICON_PX);
    icon
}

fn change_row_box() -> gtk::Box {
    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    box_.set_margin_start(CHANGE_ROW_X_START);
    box_.set_margin_end(CHANGE_ROW_X_END);
    box_.set_margin_top(CHANGE_ROW_Y_PAD);
    box_.set_margin_bottom(CHANGE_ROW_Y_PAD);
    let spacer = gtk::Image::from_icon_name("pan-end-symbolic");
    spacer.set_pixel_size(CHANGE_ICON_PX);
    spacer.set_opacity(0.0);
    box_.append(&spacer);
    box_
}

fn compact_change_button(button: gtk::Button) -> gtk::Button {
    if let Some(image) = button
        .first_child()
        .and_then(|child| child.downcast::<gtk::Image>().ok())
    {
        image.set_pixel_size(CHANGE_ICON_PX);
    }
    button
}

pub(crate) fn branch_line_total_box() -> gtk::Box {
    let box_ = change_line_stats_box(None, 2, 2);
    box_.add_css_class("branch-line-total");
    box_.set_valign(gtk::Align::Center);
    box_.set_hexpand(false);
    box_.set_can_target(true);
    box_.set_visible(false);
    box_.set_tooltip_text(Some("Recent changes"));
    box_.update_property(&[gtk::accessible::Property::Label("Recent changes")]);
    let icon = gtk::Image::from_icon_name("object-select-symbolic");
    icon.set_pixel_size(16);
    icon.add_css_class("branch-line-clean-icon");
    icon.set_can_target(false);
    icon.set_visible(false);
    icon.set_margin_end(6);
    let clean = gtk::Label::new(Some("Clean"));
    clean.add_css_class("branch-line-clean");
    clean.set_can_target(false);
    clean.set_visible(false);
    let lock = gtk::Image::from_icon_name("padlock-closed-symbolic");
    lock.set_pixel_size(16);
    lock.add_css_class("branch-line-lock");
    lock.set_can_target(false);
    lock.set_visible(false);
    lock.set_margin_start(4);
    box_.append(&icon);
    box_.append(&clean);
    box_.append(&lock);
    box_
}

/// `YYYY-MM-DD` from a recorded snapshot stamp. The time of day stays off the title.
pub(crate) fn clone_commit_day(snapshot_at: Option<&str>) -> Option<&str> {
    let text = snapshot_at?;
    let day = text.get(..10)?;
    let bytes = day.as_bytes();
    if bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_digit() || *byte == b'-')
    {
        Some(day)
    } else {
        None
    }
}

pub(crate) fn linked_clean_caption(linked: bool, day: Option<&str>) -> &str {
    match (linked, day) {
        (true, Some(day)) if !day.is_empty() => day,
        _ => "Clean",
    }
}

pub(crate) fn show_branch_line_total(reload: &HistoryReload, counts: Option<(u32, u32)>) {
    let open = reload.opened_repo.borrow().is_some();
    let counts = counts.filter(|(added, deleted)| *added > 0 || *deleted > 0);
    let (add_width, del_width) = match counts {
        Some(pair) => line_count_column_widths(std::iter::once(pair)),
        None => (2, 2),
    };
    let box_ = &reload.branch_diff;
    let Some(add) = toolbar_line_label(box_, "change-line-add") else {
        return;
    };
    let Some(del) = toolbar_line_label(box_, "change-line-del") else {
        return;
    };
    let Some(slash) = toolbar_line_label(box_, "change-line-slash") else {
        return;
    };
    apply_line_count_labels(&add, &slash, &del, counts, add_width, del_width);
    let clean = counts.is_none() && open;
    let (caption, locked) = if clean {
        linked_title_mark(reload)
    } else {
        ("Clean".to_string(), false)
    };
    show_branch_clean_mark(box_, clean, &caption, locked);
    if let Some((added, deleted)) = counts {
        box_.set_visible(true);
        box_.set_tooltip_text(Some("Recent changes"));
        let a11y = format!("Recent changes, +{added} / -{deleted}");
        box_.update_property(&[gtk::accessible::Property::Label(&a11y)]);
    } else if clean {
        box_.set_visible(true);
        if locked {
            box_.set_tooltip_text(Some("Files are locked to this commit"));
            let a11y = format!("Locked to {caption}");
            box_.update_property(&[gtk::accessible::Property::Label(&a11y)]);
        } else if caption == "Clean" {
            box_.set_tooltip_text(Some("Worktree matches the last commit"));
            box_.update_property(&[gtk::accessible::Property::Label(
                "Worktree matches the last commit",
            )]);
        } else {
            box_.set_tooltip_text(Some("Worktree matches the last commit"));
            let a11y = format!("Last commit {caption}");
            box_.update_property(&[gtk::accessible::Property::Label(&a11y)]);
        }
    } else {
        box_.set_visible(false);
    }
}

fn linked_title_mark(reload: &HistoryReload) -> (String, bool) {
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return ("Clean".to_string(), false);
    };
    let Some(state) = crate::worktree::clone_record::read_clone_state(&path) else {
        return ("Clean".to_string(), false);
    };
    if !state.linked {
        return ("Clean".to_string(), false);
    }
    let from_review = reload
        .branch_review
        .borrow()
        .as_ref()
        .and_then(|review| review.time_seconds.and_then(review_commit_day));
    let day = from_review.or_else(|| {
        state
            .snapshot_at
            .as_deref()
            .and_then(|text| clone_commit_day(Some(text)))
            .map(str::to_string)
    });
    let caption = linked_clean_caption(true, day.as_deref()).to_string();
    let locked = state.pinned && caption != "Clean";
    (caption, locked)
}

fn review_commit_day(seconds: i64) -> Option<String> {
    glib::DateTime::from_unix_local(seconds)
        .ok()
        .and_then(|when| when.format("%Y-%m-%d").ok())
        .map(|text| text.to_string())
}

fn show_branch_clean_mark(box_: &gtk::Box, shown: bool, caption: &str, locked: bool) {
    if let Some(icon) = widget_by_class(box_, "branch-line-clean-icon") {
        icon.set_visible(shown);
    }
    if let Some(label) = widget_by_class(box_, "branch-line-clean")
        .and_then(|widget| widget.downcast::<gtk::Label>().ok())
    {
        label.set_text(caption);
        label.set_visible(shown);
    }
    if let Some(lock) = widget_by_class(box_, "branch-line-lock") {
        lock.set_visible(shown && locked);
    }
}

fn drop_line_counts(reload: &HistoryReload) {
    let gen = reload.changes.line_stat_gen.get().wrapping_add(1);
    reload.changes.line_stat_gen.set(gen);
    let poll = reload.changes.line_stat_poll.borrow_mut().take();
    if let Some(id) = poll {
        id.remove();
    }
    reload.changes.line_stats.borrow_mut().clear();
    refresh_painted_line_counts(reload);
    show_branch_line_total(reload, None);
    super::branch_review::clear_branch_review(reload);
}

pub(crate) fn install_change_line_stats(reload: &HistoryReload, stats: &[git::ChangeLineStat]) {
    let mut map = HashMap::new();
    for stat in stats {
        if stat.binary {
            continue;
        }
        map.insert((stat.path.clone(), stat.side), (stat.added, stat.deleted));
    }
    *reload.changes.line_stats.borrow_mut() = map;
    refresh_painted_line_counts(reload);
}

pub(crate) fn set_change_row_actions(row: &gtk::ListBoxRow, shown: bool) {
    let Some(stack) = widget_by_class(row, "change-row-tail")
        .and_then(|widget| widget.downcast::<gtk::Stack>().ok())
    else {
        return;
    };
    stack.set_visible_child_name(if shown { "actions" } else { "stats" });
}

fn request_change_line_stats(reload: &HistoryReload, status: &git::WorktreeStatus) {
    let Some(path) = reload.opened_repo.borrow().clone() else {
        drop_line_counts(reload);
        return;
    };
    let commit_entries = commit_work_entries(reload, status);
    let countable = commit_entries
        .iter()
        .any(|entry| line_count_kind(entry.unstaged) || line_count_kind(entry.staged));
    let gen = reload.changes.line_stat_gen.get().wrapping_add(1);
    reload.changes.line_stat_gen.set(gen);
    if let Some(id) = reload.changes.line_stat_poll.borrow_mut().take() {
        id.remove();
    }
    if !countable {
        reload.changes.line_stats.borrow_mut().clear();
        refresh_painted_line_counts(reload);
        show_branch_line_total(reload, None);
        super::branch_review::clear_branch_review(reload);
    }
    let entries = if countable {
        commit_entries
    } else {
        Vec::new()
    };
    let branch = status.branch.clone();
    let detached = status.detached;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let stats = if countable {
            git::change_line_stats(&path, &entries).unwrap_or_default()
        } else {
            Vec::new()
        };
        // Nothing to commit: keep the last-commit label and do not diff.
        // An empty path list would diff the whole tree and collide with the
        // source reachability check on a linked clone.
        let review = if countable {
            git::worktree_review(&path, &entries).ok()
        } else {
            git::worktree_head_review(&path).ok()
        };
        let _ = tx.send((stats, review));
    });
    let queued = reload.clone();
    let id = glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
        match rx.try_recv() {
            Ok((stats, review)) => {
                let _slot = queued.changes.line_stat_poll.borrow_mut().take();
                if queued.changes.line_stat_gen.get() == gen {
                    install_change_line_stats(&queued, &stats);
                    if let Some(review) = review {
                        super::branch_review::install_branch_review(
                            &queued,
                            review,
                            branch.clone(),
                            detached,
                        );
                    } else {
                        show_branch_line_total(&queued, None);
                        super::branch_review::clear_branch_review(&queued);
                    }
                }
                glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                let _slot = queued.changes.line_stat_poll.borrow_mut().take();
                glib::ControlFlow::Break
            }
        }
    });
    *reload.changes.line_stat_poll.borrow_mut() = Some(id);
}

fn line_count_kind(kind: Option<git::StatusKind>) -> bool {
    matches!(
        kind,
        Some(
            git::StatusKind::Untracked
                | git::StatusKind::Added
                | git::StatusKind::Modified
                | git::StatusKind::Renamed
                | git::StatusKind::Deleted
        )
    )
}

fn refresh_painted_line_counts(reload: &HistoryReload) {
    let map = reload.changes.line_stats.borrow().clone();
    paint_line_counts(&reload.changes.unstaged, git::StatusSide::Unstaged, &map);
    paint_line_counts(&reload.changes.staged, git::StatusSide::Staged, &map);
}

fn paint_line_counts(
    list: &gtk::ListBox,
    side: git::StatusSide,
    map: &HashMap<(String, git::StatusSide), (u32, u32)>,
) {
    let (add_width, del_width) = line_count_column_widths(map.values().copied());
    let mut index = 0;
    while let Some(row) = list.row_at_index(index) {
        if let Some(path) = change_row_path(&row) {
            set_row_line_counts(&row, map.get(&(path, side)).copied(), add_width, del_width);
        }
        index += 1;
    }
}

fn set_row_line_counts(
    row: &gtk::ListBoxRow,
    counts: Option<(u32, u32)>,
    add_width: i32,
    del_width: i32,
) {
    let Some(add) = widget_by_class(row, "change-line-add")
        .and_then(|widget| widget.downcast::<gtk::Label>().ok())
    else {
        return;
    };
    let Some(del) = widget_by_class(row, "change-line-del")
        .and_then(|widget| widget.downcast::<gtk::Label>().ok())
    else {
        return;
    };
    let Some(slash) = widget_by_class(row, "change-line-slash")
        .and_then(|widget| widget.downcast::<gtk::Label>().ok())
    else {
        return;
    };
    apply_line_count_labels(&add, &slash, &del, counts, add_width, del_width);
    let kind = widget_by_class(row, "change-line-stats")
        .and_then(|widget| widget.tooltip_text())
        .map(|text| text.to_string())
        .unwrap_or_default();
    let name = widget_by_class(row, "commit-file-name")
        .and_then(|widget| widget.downcast::<gtk::Label>().ok())
        .map(|label| label.text().to_string())
        .unwrap_or_default();
    let a11y = match counts {
        Some((added, deleted)) => format!("{name}, {kind}, +{added} / -{deleted}"),
        None => format!("{name}, {kind}"),
    };
    row.update_property(&[gtk::accessible::Property::Label(&a11y)]);
}

/// Character columns for the `+` and `-` figures, including the sign.
/// Every row uses the same widths so the `/` lines up and the block sits on the right.
pub(crate) fn line_count_column_widths(counts: impl IntoIterator<Item = (u32, u32)>) -> (i32, i32) {
    let mut added_digits = 1i32;
    let mut deleted_digits = 1i32;
    for (added, deleted) in counts {
        added_digits = added_digits.max(count_digits(added));
        deleted_digits = deleted_digits.max(count_digits(deleted));
    }
    (added_digits + 1, deleted_digits + 1)
}

fn count_digits(value: u32) -> i32 {
    if value < 10 {
        1
    } else {
        i32::try_from(value.ilog10()).unwrap_or(1) + 1
    }
}

fn change_line_stats_box(counts: Option<(u32, u32)>, add_width: i32, del_width: i32) -> gtk::Box {
    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    box_.add_css_class("change-line-stats");
    box_.set_can_target(false);
    box_.set_halign(gtk::Align::End);
    let add = gtk::Label::builder()
        .css_classes(["change-line-add"])
        .build();
    let slash = gtk::Label::builder()
        .label("/")
        .css_classes(["change-line-slash"])
        .build();
    let del = gtk::Label::builder()
        .css_classes(["change-line-del"])
        .build();
    for label in [&add, &slash, &del] {
        label.set_can_target(false);
    }
    apply_line_count_labels(&add, &slash, &del, counts, add_width, del_width);
    box_.append(&add);
    box_.append(&slash);
    box_.append(&del);
    box_
}

/// One preview figure, `+N` or `−M`. Hidden until that side is filled.
pub(crate) fn preview_side_count_box(class: &str) -> gtk::Box {
    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    box_.add_css_class("change-line-stats");
    box_.add_css_class("preview-diff-counts");
    box_.set_can_target(false);
    box_.set_halign(gtk::Align::End);
    box_.set_valign(gtk::Align::Center);
    let label = gtk::Label::builder().css_classes([class]).build();
    label.set_can_target(false);
    label.set_xalign(1.0);
    box_.append(&label);
    box_.set_visible(false);
    box_
}

/// `Some("+2")` or `Some("-1")` shows that figure. `None` clears it.
pub(crate) fn show_preview_side_count(box_: &gtk::Box, class: &str, text: Option<&str>) {
    let Some(label) =
        widget_by_class(box_, class).and_then(|widget| widget.downcast::<gtk::Label>().ok())
    else {
        return;
    };
    let Some(text) = text else {
        label.set_label("");
        box_.set_visible(false);
        return;
    };
    label.set_width_chars(i32::try_from(text.chars().count()).unwrap_or(2));
    label.set_xalign(1.0);
    label.set_label(text);
    label.set_visible(true);
    box_.set_visible(true);
}

fn apply_line_count_labels(
    add: &gtk::Label,
    slash: &gtk::Label,
    del: &gtk::Label,
    counts: Option<(u32, u32)>,
    add_width: i32,
    del_width: i32,
) {
    add.set_width_chars(add_width);
    add.set_xalign(1.0);
    del.set_width_chars(del_width);
    del.set_xalign(1.0);
    slash.set_label("/");
    match counts {
        Some((added, deleted)) => {
            add.set_label(&format!("+{added}"));
            del.set_label(&format!("-{deleted}"));
            add.set_visible(true);
            slash.set_visible(true);
            del.set_visible(true);
        }
        None => {
            add.set_label("");
            del.set_label("");
            add.set_visible(false);
            slash.set_visible(false);
            del.set_visible(false);
        }
    }
}

/// Toolbar totals sit on `branch_diff`. The review popover is parented there
/// and repeats the same classes, so a full descent would keep the first total.
fn toolbar_line_label(root: &impl IsA<gtk::Widget>, class: &str) -> Option<gtk::Label> {
    fn walk(widget: &gtk::Widget, class: &str) -> Option<gtk::Label> {
        if widget.downcast_ref::<gtk::Popover>().is_some() {
            return None;
        }
        if widget.has_css_class(class) {
            return widget.clone().downcast().ok();
        }
        let mut child = widget.first_child();
        while let Some(found) = child {
            if let Some(label) = walk(&found, class) {
                return Some(label);
            }
            child = found.next_sibling();
        }
        None
    }
    walk(root.upcast_ref(), class)
}

fn widget_by_class(root: &impl IsA<gtk::Widget>, class: &str) -> Option<gtk::Widget> {
    let mut next = vec![root.clone().upcast::<gtk::Widget>()];
    while let Some(widget) = next.pop() {
        if widget.has_css_class(class) {
            return Some(widget);
        }
        let mut child = widget.first_child();
        while let Some(found) = child {
            next.push(found.clone());
            child = found.next_sibling();
        }
    }
    None
}

fn bind_change_row_tail(row: &gtk::ListBoxRow) {
    if widget_by_class(row, "change-row-tail").is_none() {
        return;
    }
    let inside = Rc::new(Cell::new(false));
    let focused = Rc::new(Cell::new(false));
    let motion = gtk::EventControllerMotion::new();
    motion.connect_enter(clone!(
        #[weak]
        row,
        #[strong]
        inside,
        #[strong]
        focused,
        move |_, _, _| {
            inside.set(true);
            set_change_row_actions(&row, inside.get() || focused.get());
        }
    ));
    motion.connect_leave(clone!(
        #[weak]
        row,
        #[strong]
        inside,
        #[strong]
        focused,
        move |_| {
            inside.set(false);
            set_change_row_actions(&row, inside.get() || focused.get());
        }
    ));
    let focus = gtk::EventControllerFocus::new();
    focus.connect_enter(clone!(
        #[weak]
        row,
        #[strong]
        inside,
        #[strong]
        focused,
        move |_| {
            focused.set(true);
            set_change_row_actions(&row, inside.get() || focused.get());
        }
    ));
    focus.connect_leave(clone!(
        #[weak]
        row,
        #[strong]
        inside,
        #[strong]
        focused,
        move |_| {
            focused.set(false);
            set_change_row_actions(&row, inside.get() || focused.get());
        }
    ));
    row.add_controller(motion);
    row.add_controller(focus);
}

pub(crate) fn append_change_row(
    list: &gtk::ListBox,
    path: &str,
    kind: git::StatusKind,
    stage: Option<bool>,
    reload: &HistoryReload,
) {
    let display = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path);
    let name = gtk::Label::builder()
        .label(display)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .xalign(0.0)
        .hexpand(true)
        .tooltip_text(path)
        .css_classes(["commit-file-name"])
        .build();
    let box_ = change_row_box();
    box_.append(&change_file_icon(path));
    box_.append(&name);
    let side = stage.map(|unstaged| {
        if unstaged {
            git::StatusSide::Unstaged
        } else {
            git::StatusSide::Staged
        }
    });
    let (counts, add_width, del_width) = {
        let map = reload.changes.line_stats.borrow();
        let (add_width, del_width) = line_count_column_widths(map.values().copied());
        let counts = side.and_then(|side| map.get(&(path.to_string(), side)).copied());
        (counts, add_width, del_width)
    };
    let stats = change_line_stats_box(counts, add_width, del_width);
    stats.set_tooltip_text(Some(status_kind_label(kind)));
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    actions.add_css_class("change-row-actions");
    actions.set_halign(gtk::Align::End);
    if let Some(stage) = stage {
        let edit = compact_change_button(
            gtk::Button::builder()
                .icon_name("document-edit-symbolic")
                .valign(gtk::Align::Center)
                .has_frame(false)
                .tooltip_text("Edit in Files")
                .css_classes(["flat", "change-edit-files"])
                .build(),
        );
        edit.update_property(&[gtk::accessible::Property::Label("Edit in Files")]);
        let file = path.to_string();
        edit.connect_clicked(clone!(
            #[strong]
            reload,
            move |_| {
                open_change_path_in_files(&reload, Path::new(&file));
            }
        ));
        actions.append(&edit);
        let button = compact_change_button(if stage {
            let button = gtk::Button::builder()
                .icon_name("list-add-symbolic")
                .valign(gtk::Align::Center)
                .has_frame(false)
                .tooltip_text(chrome::tooltip_with_shortcut("Add to stage", "plus"))
                .css_classes(["flat", "change-stage"])
                .build();
            button.update_property(&[gtk::accessible::Property::Label("Add to stage")]);
            button
        } else {
            let button = gtk::Button::builder()
                .icon_name("list-remove-symbolic")
                .valign(gtk::Align::Center)
                .has_frame(false)
                .tooltip_text(chrome::tooltip_with_shortcut("Remove from stage", "minus"))
                .css_classes(["flat", "change-stage"])
                .build();
            button.update_property(&[gtk::accessible::Property::Label("Remove from stage")]);
            button
        });
        let file = path.to_string();
        button.connect_clicked(clone!(
            #[strong]
            reload,
            move |_| {
                let Some(repo) = reload.opened_repo.borrow().clone() else {
                    return;
                };
                let result = if stage {
                    git::stage_path(&repo, Path::new(&file))
                } else {
                    git::unstage_path(&repo, Path::new(&file))
                };
                match result {
                    Ok(()) => refresh_changes(&reload),
                    Err(err) => reload
                        .post_toast(adw::Toast::new(&format!("Could not update index: {err}"))),
                }
            }
        ));
        actions.append(&button);
        if stage {
            let discard = compact_change_button(
                gtk::Button::builder()
                    .icon_name("edit-clear-all-symbolic")
                    .valign(gtk::Align::Center)
                    .has_frame(false)
                    .tooltip_text(discard_unstaged_tooltip(kind))
                    .css_classes(["flat", "change-discard"])
                    .build(),
            );
            discard.update_property(&[gtk::accessible::Property::Label(discard_unstaged_tooltip(
                kind,
            ))]);
            let file = path.to_string();
            discard.connect_clicked(clone!(
                #[strong]
                reload,
                move |button| {
                    confirm_discard_unstaged(&reload, &file, kind, button);
                }
            ));
            actions.append(&discard);
        } else {
            let stash = compact_change_button(
                gtk::Button::builder()
                    .icon_name("document-revert-rtl-symbolic")
                    .valign(gtk::Align::Center)
                    .has_frame(false)
                    .tooltip_text("Stash this file")
                    .css_classes(["flat", "change-stash-path"])
                    .build(),
            );
            stash.update_property(&[gtk::accessible::Property::Label("Stash this file")]);
            let file = path.to_string();
            stash.connect_clicked(clone!(
                #[strong]
                reload,
                move |_| {
                    stash_save_one_path(&reload, &file);
                }
            ));
            actions.append(&stash);
        }
    }
    let stack = gtk::Stack::new();
    stack.add_css_class("change-row-tail");
    stack.set_hhomogeneous(true);
    stack.set_vhomogeneous(true);
    stack.set_valign(gtk::Align::Center);
    stack.set_halign(gtk::Align::End);
    stack.add_named(&stats, Some("stats"));
    stack.add_named(&actions, Some("actions"));
    stack.set_visible_child_name("stats");
    box_.append(&stack);
    let row = gtk::ListBoxRow::builder()
        .child(&box_)
        .activatable(stage.is_some())
        .selectable(true)
        .tooltip_text(path)
        .css_classes(["commit-file"])
        .build();
    let a11y = match counts {
        Some((added, deleted)) => {
            format!(
                "{display}, {}, +{added} / -{deleted}",
                status_kind_label(kind)
            )
        }
        None => format!("{display}, {}", status_kind_label(kind)),
    };
    row.update_property(&[gtk::accessible::Property::Label(&a11y)]);
    if let Some(unstaged) = stage {
        let side = if unstaged {
            git::StatusSide::Unstaged
        } else {
            git::StatusSide::Staged
        };
        let file = path.to_string();
        let click = gtk::GestureClick::new();
        click.connect_released(clone!(
            #[strong]
            reload,
            #[weak]
            row,
            move |gesture, _, _, _| {
                on_change_file_click(&reload, &file, side, &row, gesture.current_event_state());
            }
        ));
        row.add_controller(click);
    }
    bind_change_row_tail(&row);
    list.append(&row);
}

fn append_conflict_row(list: &gtk::ListBox, path: &str, reload: &HistoryReload) {
    let display = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path);
    let name = gtk::Label::builder()
        .label(display)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .xalign(0.0)
        .hexpand(true)
        .tooltip_text(path)
        .css_classes(["commit-file-name"])
        .build();
    let box_ = change_row_box();
    box_.append(&change_file_icon(path));
    box_.append(&name);
    let row = gtk::ListBoxRow::builder()
        .child(&box_)
        .activatable(true)
        .selectable(true)
        .tooltip_text(path)
        .css_classes(["commit-file"])
        .build();
    let a11y = format!("{display}, Conflicted");
    row.update_property(&[gtk::accessible::Property::Label(&a11y)]);
    let file = path.to_string();
    let click = gtk::GestureClick::new();
    click.connect_released(clone!(
        #[strong]
        reload,
        move |_, _, _, _| {
            show_conflict_file(&reload, &file);
        }
    ));
    row.add_controller(click);
    list.append(&row);
}

/// Which A/B pair to load after a Changes list rebuild.
#[must_use]
pub(crate) fn change_preview_side(
    entry: &git::StatusEntry,
    last: git::StatusSide,
) -> Option<git::StatusSide> {
    if entry.staged == Some(git::StatusKind::Conflicted)
        || entry.unstaged == Some(git::StatusKind::Conflicted)
    {
        return None;
    }
    match last {
        git::StatusSide::Unstaged if entry.unstaged.is_some() => Some(git::StatusSide::Unstaged),
        git::StatusSide::Staged if entry.staged.is_some() => Some(git::StatusSide::Staged),
        _ if entry.unstaged.is_some() => Some(git::StatusSide::Unstaged),
        _ if entry.staged.is_some() => Some(git::StatusSide::Staged),
        _ => None,
    }
}

pub(crate) fn clear_change_row_highlights(reload: &HistoryReload) {
    for list in [
        &reload.changes.unstaged,
        &reload.changes.staged,
        &reload.changes.conflicts,
        &reload.changes.stashes,
    ] {
        let mut i = 0;
        while let Some(row) = list.row_at_index(i) {
            row.remove_css_class("selected");
            row.remove_css_class("nav-cursor");
            i += 1;
        }
    }
}

pub(crate) fn highlight_change_row(list: &gtk::ListBox, path: &str) {
    highlight_change_row_class(list, path, "selected");
}

pub(crate) fn highlight_change_row_class(list: &gtk::ListBox, path: &str, class: &str) {
    let mut i = 0;
    while let Some(row) = list.row_at_index(i) {
        if change_row_path(&row).as_deref() == Some(path) {
            row.add_css_class(class);
            return;
        }
        i += 1;
    }
}

pub(crate) fn change_row_path(row: &gtk::ListBoxRow) -> Option<String> {
    row.tooltip_text().map(|tip| tip.to_string())
}

pub(crate) fn show_change_sides(
    reload: &HistoryReload,
    path: &str,
    side: git::StatusSide,
    _row: &gtk::ListBoxRow,
) {
    if stash_review_holds_preview(reload) {
        return;
    }
    if reload.preview.conflict_compare.get() {
        reload.conflicts.current.replace(None);
        reload.preview.reset_diff_titles();
    }
    restore_tools_half_for_file_preview(reload);
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    ensure_change_file_pick(reload, path, side);
    reload
        .changes
        .current
        .replace(Some((path.to_string(), side)));
    reload
        .changes
        .cursor
        .replace(Some((path.to_string(), side)));
    paint_change_picks(reload);
    match git::load_worktree_sides(&repo, Path::new(path), side) {
        Ok(sides) => {
            reload.preview.use_preview_line_counts(true);
            reload.preview.show_sides(&sides);
            reload.preview.hunk.side.set(Some(side));
            reload.preview.bind_hunk_actions(reload);
            reload.preview.present_hunk_toggle(true, sides.binary);
            if reload.preview.hunk.mode.get() {
                reload.preview.enter_hunk_mode(reload, side);
            }
        }
        Err(err) => {
            deselect_change_file_preview(reload);
            reload.post_toast(adw::Toast::new(&format!("Could not load file: {err}")));
        }
    }
}

pub(crate) fn reselect_change_preview(reload: &HistoryReload) {
    let Some((path, side)) = reload.changes.current.borrow().clone() else {
        return;
    };
    let list = match side {
        git::StatusSide::Unstaged => &reload.changes.unstaged,
        git::StatusSide::Staged => &reload.changes.staged,
    };
    if let Some(row) = find_change_row(list, &path) {
        show_change_sides(reload, &path, side, &row);
        return;
    }
    let row = gtk::ListBoxRow::new();
    show_change_sides(reload, &path, side, &row);
}

pub(crate) fn clamp_changes_cursor(reload: &HistoryReload) {
    let items = changes_nav_items(reload);
    let keep = reload
        .changes
        .cursor
        .borrow()
        .as_ref()
        .is_some_and(|(path, side)| items.iter().any(|(p, s)| p == path && s == side));
    if !keep {
        reload.changes.cursor.replace(None);
    }
}

pub(crate) fn status_kind_label(kind: git::StatusKind) -> &'static str {
    match kind {
        git::StatusKind::Untracked => "Untracked",
        git::StatusKind::Added => "Added",
        git::StatusKind::Modified => "Modified",
        git::StatusKind::Renamed => "Renamed",
        git::StatusKind::Deleted => "Deleted",
        git::StatusKind::Conflicted => "Conflicted",
    }
}

/// Staged paths only. Conflicted rows are skipped, so other staged files
/// still get a suggestion. The merge line is added when a **Use both**
/// path is one of those staged files.
fn commit_draft_for(
    path: Option<&Path>,
    status: Option<&git::WorktreeStatus>,
    use_both: bool,
) -> git::CommitDraft {
    let Some(path) = path else {
        return no_commit_draft();
    };
    let Some(status) = status else {
        return no_commit_draft();
    };
    if status.staged_count() == 0 {
        return no_commit_draft();
    }
    let draft = git::commit_draft(&status.entries);
    if !use_both || draft.is_empty() {
        return draft;
    }
    let Ok(Some((local_id, pull_id))) = git::merge_parent_ids(path) else {
        return draft;
    };
    git::append_merge_commit_detail(draft, &local_id, &pull_id)
}

fn use_both_still_staged(reload: &HistoryReload, status: Option<&git::WorktreeStatus>) -> bool {
    let Some(status) = status else {
        return false;
    };
    let paths = reload.conflicts.use_both_paths.borrow();
    let list: Vec<&str> = paths.iter().map(String::as_str).collect();
    git::staged_includes_merge_path(&status.entries, &list)
}

fn no_commit_draft() -> git::CommitDraft {
    git::CommitDraft {
        subject: String::new(),
        comment: String::new(),
    }
}

/// Field names when there is no suggestion. Does not write the composer buffers.
fn paint_commit_placeholders(
    reload: &HistoryReload,
    path: Option<&Path>,
    status: Option<&git::WorktreeStatus>,
) {
    let merging = path
        .and_then(|path| git::merge_in_progress(path).ok())
        .unwrap_or(false);
    if !merging {
        reload.conflicts.use_both_paths.borrow_mut().clear();
    }
    let draft = commit_draft_for(path, status, use_both_still_staged(reload, status));
    let subject = if draft.is_empty() {
        COMMIT_SUBJECT_FIELD
    } else {
        draft.subject.as_str()
    };
    let comment = if draft.comment.trim().is_empty() {
        COMMIT_COMMENT_FIELD
    } else {
        draft.comment.as_str()
    };
    reload.changes.subject_placeholder.set_label(subject);
    reload.changes.comment_placeholder.set_label(comment);
    apply_suggestion_button(
        &reload.changes.subject_suggest,
        &reload.changes.subject,
        subject,
        COMMIT_SUBJECT_FIELD,
        "subject",
    );
    apply_suggestion_button(
        &reload.changes.comment_suggest,
        &reload.changes.body,
        comment,
        COMMIT_COMMENT_FIELD,
        "comment",
    );
    sync_comment_scroll_min(reload);
}

fn composer_suggest_button() -> gtk::Button {
    gtk::Button::builder()
        .icon_name(composer_suggest_icon(ComposerSuggest::Add))
        .has_frame(false)
        .halign(gtk::Align::End)
        .valign(gtk::Align::Start)
        .can_focus(false)
        .focus_on_click(false)
        .css_classes(["flat", "changes-composer-suggest"])
        .build()
}

fn bind_suggestion_button(
    button: &gtk::Button,
    view: &gtk::TextView,
    placeholder: &gtk::Label,
    field_name: &'static str,
    section: &'static str,
) {
    let label = placeholder.label();
    apply_suggestion_button(button, view, label.as_str(), field_name, section);
    button.connect_clicked(clone!(
        #[strong]
        view,
        #[strong]
        placeholder,
        move |_| adopt_composer_field(&view, &placeholder, field_name)
    ));
    // After the key, so a resize does not swallow the character being typed.
    view.buffer().connect_changed(clone!(
        #[strong]
        button,
        #[strong]
        view,
        #[strong]
        placeholder,
        move |_| {
            glib::idle_add_local_once(clone!(
                #[strong]
                button,
                #[strong]
                view,
                #[strong]
                placeholder,
                move || {
                    let label = placeholder.label();
                    apply_suggestion_button(&button, &view, label.as_str(), field_name, section);
                }
            ));
        }
    ));
}

fn apply_suggestion_button(
    button: &gtk::Button,
    view: &gtk::TextView,
    label: &str,
    field_name: &str,
    section: &str,
) {
    let empty = composer_placeholder_visible(&composer_buffer_text(view));
    let kind = composer_suggest(field_name, label, empty);
    if !button.is_visible() {
        button.set_visible(true);
    }
    let icon = composer_suggest_icon(kind);
    if button.icon_name().as_deref() != Some(icon) {
        button.set_icon_name(icon);
    }
    let tip = composer_suggest_tooltip(kind, section);
    if button.tooltip_text().as_deref() != Some(tip.as_str()) {
        button.set_tooltip_text(Some(&tip));
        button.update_property(&[gtk::accessible::Property::Label(&tip)]);
    }
}

/// Edit copies the suggestion in. Reset clears the field so the gray text returns.
fn adopt_composer_field(view: &gtk::TextView, placeholder: &gtk::Label, field_name: &str) {
    let label = placeholder.label();
    let empty = composer_placeholder_visible(&composer_buffer_text(view));
    let buf = view.buffer();
    match composer_suggest(field_name, label.as_str(), empty) {
        ComposerSuggest::Reset => buf.set_text(""),
        ComposerSuggest::Edit => {
            if let Some(text) = composer_suggest_text(field_name, label.as_str()) {
                buf.set_text(&text);
                let end = buf.end_iter();
                buf.place_cursor(&end);
            }
        }
        ComposerSuggest::Add => {}
    }
    glib::idle_add_local_once(clone!(
        #[weak]
        view,
        move || {
            view.grab_focus();
        }
    ));
}

fn sync_comment_scroll_min(reload: &HistoryReload) {
    let label = reload.changes.comment_placeholder.label();
    reload
        .changes
        .comment_scroll
        .set_min_content_height(comment_scroll_min_px(label.as_str()));
}

/// The suggestion sets the comment height. Typing does not shrink it.
#[must_use]
pub(crate) fn comment_scroll_min_px(label: &str) -> i32 {
    if label.trim().is_empty() || label == COMMIT_COMMENT_FIELD {
        return COMPOSER_BODY_MIN_PX;
    }
    let lines = label.lines().filter(|line| !line.is_empty()).count().max(1) as i32;
    let px = 4 + lines * 22 + COMPOSER_COMMENT_INSET_BOTTOM;
    px.clamp(COMPOSER_BODY_MIN_PX, COMPOSER_BODY_MAX_PX)
}

#[must_use]
pub(crate) fn commit_action_ready(
    conflicts: bool,
    detached: bool,
    staged: usize,
    merging: bool,
    typed_subject: &str,
    draft_subject: &str,
) -> bool {
    let has_commit = staged > 0 || merging;
    !conflicts
        && !detached
        && has_commit
        && !git::commit_field_text(typed_subject, draft_subject).is_empty()
}

pub(crate) fn update_commit_sensitive(reload: &HistoryReload, status: &git::WorktreeStatus) {
    let typed = composer_buffer_text(&reload.changes.subject);
    let path = reload.opened_repo.borrow().clone();
    let draft = commit_draft_for(
        path.as_deref(),
        Some(status),
        use_both_still_staged(reload, Some(status)),
    );
    let merging = path
        .as_deref()
        .and_then(|repo| git::merge_in_progress(repo).ok())
        .unwrap_or(false);
    let independent = path.as_deref().is_none_or(|path| {
        crate::worktree::clone_record::require_independent_commits(path).is_ok()
    });
    let ready = independent
        && commit_action_ready(
            status.has_conflicts(),
            status.detached,
            status.staged_count(),
            merging,
            &typed,
            &draft.subject,
        );
    reload.changes.commit.set_sensitive(ready);
    reload.commit_action.set_enabled(ready);
    let tip = if !independent {
        "Linked clones cannot commit. Detach from the source to develop independently.".to_string()
    } else if status.detached {
        "Commit is not available on a detached HEAD.".to_string()
    } else if status.has_conflicts() {
        CONFLICT_COMMIT_NOTICE.to_string()
    } else if status.staged_count() == 0 && !merging {
        "Stage files to commit or stash.".to_string()
    } else if git::commit_field_text(&typed, &draft.subject).is_empty() {
        "Enter a commit subject.".to_string()
    } else if merging && status.staged_count() == 0 {
        chrome::tooltip_with_shortcut("Commit the merge", "<Control>Return")
    } else {
        chrome::tooltip_with_shortcut("Commit staged files", "<Control>Return")
    };
    reload.changes.commit.set_tooltip_text(Some(tip.as_str()));
}

/// Typed text wins per field. An empty field uses a draft recomputed from the index.
#[must_use]
pub(crate) fn commit_message_text(
    typed_subject: &str,
    typed_comment: &str,
    draft: &git::CommitDraft,
) -> String {
    git::format_commit_message(
        &git::commit_field_text(typed_subject, &draft.subject),
        &git::commit_field_text(typed_comment, &draft.comment),
    )
}

pub(crate) fn commit_message(reload: &HistoryReload) -> String {
    let path = reload.opened_repo.borrow().clone();
    let status = path.as_ref().and_then(|p| git::load_status(p).ok());
    let draft = commit_draft_for(
        path.as_deref(),
        status.as_ref(),
        use_both_still_staged(reload, status.as_ref()),
    );
    commit_message_text(
        &composer_buffer_text(&reload.changes.subject),
        &composer_buffer_text(&reload.changes.body),
        &draft,
    )
}

/// Drop conflict chrome when the repository is closed.
/// An open conflict stays put. A click or a tab change loads it.
pub(crate) fn refresh_conflicts(reload: &HistoryReload) {
    if reload.opened_repo.borrow().is_none() {
        clear_conflict_preview(reload);
    }
}

#[must_use]
pub(crate) fn next_conflict_path<'a>(
    files: &'a [git::ConflictFile],
    current: Option<&str>,
) -> Option<&'a str> {
    if let Some(cur) = current {
        if let Some(file) = files.iter().find(|file| file.path == cur) {
            return Some(file.path.as_str());
        }
    }
    files.first().map(|file| file.path.as_str())
}

/// Show the open conflict in the file preview. Keeps the current path when it
/// is still conflicted.
pub(crate) fn show_open_conflict(reload: &HistoryReload) {
    if reload.changes.tab.get() != workdir::RepoTab::Commits {
        return;
    }
    if stash_files_view_open(reload) {
        set_stash_files_open(reload, false);
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        clear_conflict_preview(reload);
        return;
    };
    let files = match git::load_conflicts(&repo) {
        Ok(files) => files,
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!("Could not list conflicts: {err}")));
            clear_conflict_preview(reload);
            return;
        }
    };
    let current = reload.conflicts.current.borrow().clone();
    match next_conflict_path(&files, current.as_deref()) {
        Some(path) => show_conflict_file(reload, path),
        None => clear_conflict_preview(reload),
    }
}

pub(crate) fn clear_conflict_preview(reload: &HistoryReload) {
    reload.conflicts.current.replace(None);
    reload.conflicts.region.set(0);
    reload.conflicts.binary.set(false);
    reload.conflicts.choices.borrow_mut().clear();
    reload.conflicts.source.borrow_mut().clear();
    reload.preview.conflict_hunks.borrow_mut().clear();
    reload.preview.conflict_hunk_choices.borrow_mut().clear();
    reload.preview.conflict_hunk_index.set(0);
    if reload.preview.conflict_compare.get() {
        reload.preview.reset_diff_titles();
    }
}

/// Paint the Result header from the text in that pane.
pub(crate) fn sync_conflict_result_chrome(reload: &HistoryReload, scroll: bool) {
    if !reload.preview.conflict_compare.get() {
        return;
    }
    let binary = reload.conflicts.binary.get();
    let source = reload.conflicts.source.borrow().clone();
    let markers = if binary {
        0
    } else {
        git::conflict_regions(&source).len()
    };
    let count = if binary {
        0
    } else {
        reload.conflicts.choices.borrow().len().max(1)
    };
    let mut index = reload.conflicts.region.get();
    if count == 0 {
        index = 0;
    } else if index >= count {
        index = count - 1;
    }
    reload.conflicts.region.set(index);
    let label = if markers == 0 {
        "Whole file".to_string()
    } else {
        git::conflict_region_label(index, markers)
    };
    reload.preview.conflict_region_label.set_label(&label);
    reload.preview.conflict_region_label.set_visible(!binary);
    let stepped = markers > 1;
    reload.preview.conflict_prev.set_visible(stepped);
    reload.preview.conflict_next.set_visible(stepped);
    reload.preview.conflict_prev.set_sensitive(index > 0);
    reload
        .preview
        .conflict_next
        .set_sensitive(count > 0 && index + 1 < count);
    reload.preview.use_both.set_visible(!binary);
    reload.preview.result_view.set_editable(!binary);
    reload.preview.result_view.set_cursor_visible(!binary);
    let selected = if reload.preview.conflict_hunk.is_active() {
        let hunk_index = reload.preview.conflict_hunk_index.get();
        let count = reload.preview.conflict_hunks.borrow().len();
        let hunk_index = if count == 0 {
            0
        } else {
            hunk_index.min(count - 1)
        };
        reload.preview.conflict_hunk_index.set(hunk_index);
        reload
            .preview
            .conflict_region_label
            .set_label(&git::conflict_hunk_label(hunk_index, count));
        let stepped = count > 1;
        reload.preview.conflict_prev.set_visible(stepped);
        reload.preview.conflict_next.set_visible(stepped);
        reload.preview.conflict_prev.set_sensitive(hunk_index > 0);
        reload
            .preview
            .conflict_next
            .set_sensitive(count > 0 && hunk_index + 1 < count);
        reload
            .preview
            .conflict_hunk_choices
            .borrow()
            .get(hunk_index)
            .copied()
            .flatten()
    } else {
        reload
            .conflicts
            .choices
            .borrow()
            .get(index)
            .copied()
            .flatten()
    };
    reload
        .preview
        .paint_conflict_choice(if binary { None } else { selected });
    paint_both_button_from_choice(reload, if binary { None } else { selected });
    let text = reload.preview.conflict_result_text();
    let ready = binary || !git::conflict_markers_remain(&text);
    reload.preview.stage_resolution.set_sensitive(ready);
    if scroll && !binary {
        let choices = reload.conflicts.choices.borrow().clone();
        let rendered = render_conflict_result(reload, None);
        let byte = if git::uniform_both_choice(&choices).is_some() {
            rendered.starts.first().copied().unwrap_or(0)
        } else {
            rendered.starts.get(index).copied().unwrap_or(0)
        };
        reload.preview.scroll_conflict_result(byte);
    }
}

pub(crate) fn step_conflict_region(reload: &HistoryReload, delta: i32) {
    if reload.preview.conflict_hunk.is_active() {
        let count = reload.preview.conflict_hunks.borrow().len() as i32;
        if count == 0 {
            return;
        }
        let next = (reload.preview.conflict_hunk_index.get() as i32 + delta).clamp(0, count - 1);
        reload.preview.conflict_hunk_index.set(next as usize);
        reload.preview.paint_conflict_hunk_selection(true);
        scroll_hunk_result(reload, next as usize);
        sync_conflict_result_chrome(reload, false);
        return;
    }
    let count = reload.conflicts.choices.borrow().len() as i32;
    if count == 0 {
        return;
    }
    let next = (reload.conflicts.region.get() as i32 + delta).clamp(0, count - 1);
    reload.conflicts.region.set(next as usize);
    sync_conflict_result_chrome(reload, true);
}

/// **Use Both** asks whether the newer or older commit is written first.
pub(crate) fn present_both_order(reload: &HistoryReload) {
    let choice = current_conflict_choice(reload);
    let (local_time, pull_time) = open_merge_times(reload);
    paint_both_order_button(
        &reload.preview.both_newest,
        choice.is_some_and(|choice| {
            git::both_order_selected(choice, git::MergeOrder::Newest, local_time, pull_time)
        }),
    );
    paint_both_order_button(
        &reload.preview.both_oldest,
        choice.is_some_and(|choice| {
            git::both_order_selected(choice, git::MergeOrder::Oldest, local_time, pull_time)
        }),
    );
    paint_conflict_date_highlight(reload, choice);
    reload.preview.both_order.popup();
}

pub(crate) fn apply_both_merge_order(
    reload: &HistoryReload,
    newest: bool,
    parent: &impl IsA<gtk::Widget>,
) {
    let (local_time, pull_time) = open_merge_times(reload);
    let order = if newest {
        git::MergeOrder::Newest
    } else {
        git::MergeOrder::Oldest
    };
    let choice = git::both_choice_for_dates(order, local_time, pull_time);
    apply_conflict_region_choice(reload, choice, parent);
    if !reload.conflicts.binary.get() {
        paint_conflict_date_highlight(reload, Some(choice));
    }
    reload.preview.both_order.popdown();
}

fn open_merge_times(reload: &HistoryReload) -> (i64, i64) {
    reload
        .opened_repo
        .borrow()
        .as_deref()
        .and_then(|path| git::merge_commit_times(path).ok().flatten())
        .unwrap_or((0, 0))
}

fn paint_conflict_date_highlight(
    reload: &HistoryReload,
    choice: Option<git::ConflictRegionChoice>,
) {
    let (local_time, pull_time) = open_merge_times(reload);
    let side = choice.and_then(|choice| git::both_highlighted_date(choice, local_time, pull_time));
    paint_conflict_date(
        &reload.preview.conflict_local_date,
        matches!(side, Some(git::CommitDateSide::Local)),
    );
    paint_conflict_date(
        &reload.preview.conflict_pull_date,
        matches!(side, Some(git::CommitDateSide::Pull)),
    );
    paint_both_button_from_choice(reload, choice);
}

fn paint_both_button_from_choice(
    reload: &HistoryReload,
    choice: Option<git::ConflictRegionChoice>,
) {
    let (local_time, pull_time) = open_merge_times(reload);
    let newest = choice.is_some_and(|choice| {
        git::both_order_selected(choice, git::MergeOrder::Newest, local_time, pull_time)
    });
    let oldest = choice.is_some_and(|choice| {
        git::both_order_selected(choice, git::MergeOrder::Oldest, local_time, pull_time)
    });
    reload
        .preview
        .set_both_order_icon(crate::github::both_order_icon(newest, oldest));
}

fn paint_conflict_date(label: &gtk::Label, on: bool) {
    if on {
        label.add_css_class("conflict-date-selected");
    } else {
        label.remove_css_class("conflict-date-selected");
    }
}

fn paint_both_order_button(button: &gtk::Button, on: bool) {
    if on {
        button.add_css_class("conflict-choice-selected");
    } else {
        button.remove_css_class("conflict-choice-selected");
    }
}

fn current_conflict_choice(reload: &HistoryReload) -> Option<git::ConflictRegionChoice> {
    if reload.preview.conflict_hunk.is_active()
        && !reload.preview.conflict_hunks.borrow().is_empty()
    {
        let index = reload.preview.conflict_hunk_index.get();
        return reload
            .preview
            .conflict_hunk_choices
            .borrow()
            .get(index)
            .copied()
            .flatten();
    }
    let index = reload.conflicts.region.get();
    reload
        .conflicts
        .choices
        .borrow()
        .get(index)
        .copied()
        .flatten()
}

/// Rewrite the current marker block in Result. A binary file confirms a whole-file write.
pub(crate) fn set_conflict_hunk_mode(reload: &HistoryReload, on: bool) {
    if reload.preview.conflict_hunk_syncing.get() || !reload.preview.conflict_compare.get() {
        return;
    }
    if !on || reload.conflicts.binary.get() {
        reload.preview.conflict_hunks.borrow_mut().clear();
        reload.preview.conflict_hunk_choices.borrow_mut().clear();
        reload.preview.conflict_hunk_index.set(0);
        reload.preview.paint_conflict_hunk_selection(false);
        let rendered = render_conflict_result(reload, None);
        reload.preview.set_conflict_result_text(&rendered.text);
        reload.preview.paint_result_added(&rendered.added);
        sync_conflict_result_chrome(reload, false);
        return;
    }
    let base = reload.preview.conflict_base.borrow().clone();
    let local = reload.conflicts.local.borrow().clone();
    let pull = reload.conflicts.pull.borrow().clone();
    let hunks = git::conflict_keep_hunks(base.as_deref(), Some(&local), Some(&pull));
    let count = hunks.len();
    *reload.preview.conflict_hunks.borrow_mut() = hunks;
    *reload.preview.conflict_hunk_choices.borrow_mut() = vec![None; count];
    reload.preview.conflict_hunk_index.set(0);
    write_conflict_hunk_result(reload);
    scroll_hunk_result(reload, 0);
    reload.preview.paint_conflict_hunk_selection(true);
    sync_conflict_result_chrome(reload, false);
}

fn write_conflict_hunk_result(reload: &HistoryReload) -> git::ConflictRender {
    let base = reload.preview.conflict_base.borrow().clone();
    let hunks = reload.preview.conflict_hunks.borrow().clone();
    let choices = reload.preview.conflict_hunk_choices.borrow().clone();
    let rendered = git::render_kept_hunks(base.as_deref(), &hunks, &choices);
    reload.preview.set_conflict_result_text(&rendered.text);
    reload.preview.paint_result_added(&rendered.added);
    rendered
}

fn scroll_hunk_result(reload: &HistoryReload, index: usize) {
    let base = reload.preview.conflict_base.borrow().clone();
    let hunks = reload.preview.conflict_hunks.borrow().clone();
    let choices = reload.preview.conflict_hunk_choices.borrow().clone();
    let rendered = git::render_kept_hunks(base.as_deref(), &hunks, &choices);
    let byte = rendered.starts.get(index).copied().unwrap_or(0);
    reload.preview.scroll_conflict_result(byte);
}

/// Result while hunk selection is off.
/// **Use Both** rebuilds from the merge base. Local and Pull replace one marker block.
fn render_conflict_result(
    reload: &HistoryReload,
    applied: Option<git::ConflictRegionChoice>,
) -> git::ConflictRender {
    let choices = reload.conflicts.choices.borrow().clone();
    let both = match applied {
        Some(choice) if git::choice_is_both(choice) => Some(choice),
        Some(_) => None,
        None => git::uniform_both_choice(&choices),
    };
    if let Some(choice) = both {
        let base = reload.preview.conflict_base.borrow().clone();
        let local = reload.conflicts.local.borrow().clone();
        let pull = reload.conflicts.pull.borrow().clone();
        return git::render_use_both(base.as_deref(), &local, &pull, choice);
    }
    let source = reload.conflicts.source.borrow().clone();
    if let Some(choice) = applied {
        if git::conflict_regions(&source).is_empty() {
            let text = git::combine_conflict_sides(
                &reload.conflicts.local.borrow(),
                &reload.conflicts.pull.borrow(),
                choice,
            );
            let added = if text.is_empty() {
                Vec::new()
            } else {
                vec![(0, text.len())]
            };
            return git::ConflictRender {
                text,
                starts: vec![0],
                added,
            };
        }
    }
    git::render_conflict_choices(&source, &choices)
}

pub(crate) fn apply_conflict_region_choice(
    reload: &HistoryReload,
    choice: git::ConflictRegionChoice,
    parent: &impl IsA<gtk::Widget>,
) {
    if reload.preview.conflict_hunk.is_active()
        && !reload.preview.conflict_hunks.borrow().is_empty()
    {
        let index = reload.preview.conflict_hunk_index.get();
        {
            let mut choices = reload.preview.conflict_hunk_choices.borrow_mut();
            if index >= choices.len() {
                return;
            }
            choices[index] = Some(choice);
        }
        let count = reload.preview.conflict_hunks.borrow().len();
        let next = git::next_hunk_index(index, count);
        let advanced = next != index;
        reload.preview.conflict_hunk_index.set(next);
        write_conflict_hunk_result(reload);
        scroll_hunk_result(reload, index);
        reload.preview.paint_conflict_hunk_selection(advanced);
        sync_conflict_result_chrome(reload, false);
        paint_conflict_date_highlight(reload, Some(choice));
        return;
    }
    if reload.conflicts.binary.get() {
        let pick = match choice {
            git::ConflictRegionChoice::Local => git::ConflictPick::Local,
            git::ConflictRegionChoice::Pull => git::ConflictPick::Pull,
            git::ConflictRegionChoice::Both | git::ConflictRegionChoice::BothPullFirst => return,
        };
        confirm_conflict_pick(reload, pick, parent);
        return;
    }
    let index = reload.conflicts.region.get();
    {
        let mut choices = reload.conflicts.choices.borrow_mut();
        if choices.is_empty() {
            choices.push(None);
        }
        if index >= choices.len() {
            return;
        }
        choices[index] = Some(choice);
    }
    let rendered = render_conflict_result(reload, Some(choice));
    let focus = if git::choice_is_both(choice) {
        rendered.starts.first().copied().unwrap_or(0)
    } else {
        rendered.starts.get(index).copied().unwrap_or(0)
    };
    reload.preview.set_conflict_result_text(&rendered.text);
    reload.preview.paint_result_added(&rendered.added);
    reload.preview.scroll_conflict_result(focus);
    sync_conflict_result_chrome(reload, false);
    paint_conflict_date_highlight(reload, Some(choice));
}

/// Stage the Result now. No confirm dialog.
pub(crate) fn stage_conflict_result(reload: &HistoryReload) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let Some(rel) = reload.conflicts.current.borrow().clone() else {
        return;
    };
    let used_both = reload
        .conflicts
        .choices
        .borrow()
        .iter()
        .any(|choice| choice.is_some_and(git::choice_is_both))
        || reload
            .preview
            .conflict_hunk_choices
            .borrow()
            .iter()
            .any(|choice| choice.is_some_and(git::choice_is_both));
    let wrote = if reload.conflicts.binary.get() {
        git::write_conflict_pick(&repo, Path::new(&rel), git::ConflictPick::Worktree)
    } else {
        let text = reload.preview.conflict_result_text();
        if git::conflict_markers_remain(&text) {
            return;
        }
        git::write_resolution(&repo, Path::new(&rel), text.as_bytes())
    };
    match wrote {
        Ok(()) => {
            if used_both {
                reload.conflicts.use_both_paths.borrow_mut().insert(rel);
            }
            refresh_changes(reload);
            let remaining = git::load_conflicts(&repo)
                .map(|files| files.len())
                .unwrap_or(1);
            let toast = if remaining == 0 {
                if git::merge_in_progress(&repo).unwrap_or(false) {
                    "Conflicts resolved. Commit the merge."
                } else {
                    "Conflicts resolved."
                }
            } else {
                "Wrote and staged the resolution."
            };
            reload.post_toast(adw::Toast::new(toast));
        }
        Err(err) => reload.post_toast(adw::Toast::new(&format!(
            "Could not write resolution: {err}"
        ))),
    }
}

pub(crate) fn show_conflict_file(reload: &HistoryReload, rel: &str) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let lease = match reload.preview.acquire_conflict_lease(&repo) {
        Ok(lease) => lease,
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!(
                "Cannot safely coordinate conflict editing with repair: {err}"
            )));
            return;
        }
    };
    if conflict_already_open(
        reload.preview.conflict_compare.get(),
        reload.conflicts.current.borrow().as_deref(),
        rel,
    ) {
        if let Some(lease) = lease {
            reload.preview.conflict_leases.borrow_mut().push(lease);
        }
        reload.content_host.set_visible_child_name("preview");
        reload.changes.current.replace(None);
        clear_change_picks(reload);
        clear_change_row_highlights(reload);
        highlight_change_row(&reload.changes.conflicts, rel);
        return;
    }
    reload.content_host.set_visible_child_name("preview");
    match git::load_conflict_sides(&repo, Path::new(rel)) {
        Ok(sides) => {
            if let Some(lease) = lease {
                reload.preview.conflict_leases.borrow_mut().push(lease);
            }
            reload.conflicts.current.replace(Some(rel.to_string()));
            reload.conflicts.region.set(0);
            reload.conflicts.binary.set(sides.binary);
            *reload.conflicts.local.borrow_mut() = sides.ours.clone().unwrap_or_default();
            *reload.conflicts.pull.borrow_mut() = sides.theirs.clone().unwrap_or_default();
            let source = if sides.binary {
                String::new()
            } else {
                sides.result.clone().unwrap_or_default()
            };
            *reload.conflicts.source.borrow_mut() = source.clone();
            let slots = if sides.binary {
                0
            } else {
                git::conflict_regions(&source).len().max(1)
            };
            *reload.conflicts.choices.borrow_mut() = vec![None; slots];
            reload.changes.current.replace(None);
            clear_change_picks(reload);
            clear_change_row_highlights(reload);
            highlight_change_row(&reload.changes.conflicts, rel);
            reload.preview.use_preview_line_counts(false);
            reload.preview.set_conflict_compare_chrome();
            let (local_time, pull_time) = git::conflict_side_times(&repo).unwrap_or((None, None));
            reload.preview.set_conflict_dates(
                &local_time.map(format_commit_time).unwrap_or_default(),
                &pull_time.map(format_commit_time).unwrap_or_default(),
            );
            reload.preview.conflict_hunk_syncing.set(true);
            reload.preview.conflict_hunk.set_active(false);
            reload.preview.conflict_hunk_syncing.set(false);
            reload.preview.conflict_hunks.borrow_mut().clear();
            reload.preview.conflict_hunk_choices.borrow_mut().clear();
            reload.preview.conflict_hunk.set_visible(!sides.binary);
            reload.preview.conflict_hunk.set_sensitive(!sides.binary);
            *reload.preview.conflict_base.borrow_mut() = if sides.binary {
                None
            } else {
                sides.ancestor.clone()
            };
            let initial = if sides.binary {
                "This file is binary and is not shown as text.".to_string()
            } else {
                sides.result.clone().unwrap_or_default()
            };
            reload.preview.set_conflict_result_text(&initial);
            apply_guessed_language(&reload.preview.result_buf, &reload.preview.result_buf, rel);
            let preview = if sides.binary {
                let note = Some(
                    "This side is binary and is not shown as text. Local, Pull, or Stage resolution."
                        .to_string(),
                );
                git::FileSides {
                    path: sides.path.clone(),
                    old_text: note.clone(),
                    new_text: note,
                    binary: false,
                }
            } else {
                git::FileSides {
                    path: sides.path.clone(),
                    old_text: sides.ours.clone(),
                    new_text: sides.theirs.clone(),
                    binary: false,
                }
            };
            reload.preview.show_sides(&preview);
            sync_conflict_result_chrome(reload, true);
        }
        Err(err) => reload.post_toast(adw::Toast::new(&format!("Could not load conflict: {err}"))),
    }
}

pub(crate) fn build_conflict_pick_dialog(body: &str) -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading("Write this resolution?")
        .body(body)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("write", "Write and stage");
    dialog.set_response_appearance("write", adw::ResponseAppearance::Suggested);
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog
}

pub(crate) fn confirm_conflict_pick(
    reload: &HistoryReload,
    pick: git::ConflictPick,
    parent: &impl IsA<gtk::Widget>,
) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let Some(rel) = reload.conflicts.current.borrow().clone() else {
        return;
    };
    let body = match pick {
        git::ConflictPick::Local => format!(
            "Replace {rel} with {} and stage it. This cannot be undone from Git Manager.",
            github::CONFLICT_LOCAL_TITLE
        ),
        git::ConflictPick::Pull => format!(
            "Replace {rel} with {} and stage it. This cannot be undone from Git Manager.",
            github::CONFLICT_PULL_TITLE
        ),
        git::ConflictPick::Worktree => {
            format!("Stage the worktree copy of {rel}. This cannot be undone from Git Manager.")
        }
    };
    let dialog = build_conflict_pick_dialog(&body);
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "write" {
                    return;
                }
                match git::write_conflict_pick(&repo, Path::new(&rel), pick) {
                    Ok(()) => {
                        refresh_changes(&reload);
                        let remaining = git::load_conflicts(&repo)
                            .map(|files| files.len())
                            .unwrap_or(1);
                        let toast = if remaining == 0 {
                            if git::merge_in_progress(&repo).unwrap_or(false) {
                                "Conflicts resolved. Commit the merge."
                            } else {
                                "Conflicts resolved."
                            }
                        } else {
                            "Wrote and staged the resolution."
                        };
                        reload.post_toast(adw::Toast::new(toast));
                    }
                    Err(err) => reload.post_toast(adw::Toast::new(&format!(
                        "Could not write resolution: {err}"
                    ))),
                }
            }
        ),
    );
    dialog.present(Some(parent));
}

/// One github.com HTTPS git call. Renews an expired or rejected access token
/// once when the action is explicit, then retries. SSH and signed-out HTTPS
/// stay on the credential helper.
pub(crate) fn run_with_github_https_auth<T>(
    remote_url: &str,
    reason: github::GithubNetworkReason,
    op: impl FnMut(Option<&git::HttpsPlaintextAuth>) -> Result<T, String>,
) -> Result<T, github::GithubHttpsGitError> {
    let mut store = crate::host::linux::common::github::LibsecretTokenStore::new();
    let transport = crate::host::linux::common::github::Soup3Transport::new();
    github::github_run_https_git(
        remote_url,
        reason,
        &crate::host::linux::common::github::effective_client_id(None),
        github::unix_now(),
        &mut store,
        &transport,
        op,
    )
}

/// Session-invalid toast, or the git/transport message.
pub(crate) fn github_https_failure_text(err: &github::GithubHttpsGitError) -> String {
    match err {
        github::GithubHttpsGitError::SessionInvalid => {
            github::AccountChrome::GITHUB_SESSION_INVALID_TOAST.to_string()
        }
        github::GithubHttpsGitError::Other(message) => message.clone(),
    }
}

/// Clickable repair toast when refresh could not save the session.
pub(crate) fn present_if_github_session_error(reload: &HistoryReload, err: &str) -> bool {
    if err == github::AccountChrome::GITHUB_SESSION_INVALID_TOAST {
        present_github_session_invalid(reload, err);
        true
    } else {
        false
    }
}

/// OAuth git HTTPS for explicit Fetch/Push only (T16–T17). SSH and signed-out
/// HTTPS stay on the credential helper. Token load failure is `None`.
/// Git calls use [`run_with_github_https_auth`] so a rejected token can refresh.
#[allow(dead_code)]
pub(crate) fn github_https_auth_for_fetch_push(
    url: &str,
    reason: github::GithubNetworkReason,
) -> Option<git::HttpsPlaintextAuth> {
    if github::github_mode_enter_uses_transport() {
        return None;
    }
    if !github::github_oauth_git_https_is_allowed(reason) {
        return None;
    }
    let store = crate::host::linux::common::github::LibsecretTokenStore::new();
    let tokens = match store.load() {
        Ok(Some(tokens)) => tokens,
        Ok(None) | Err(_) => return None,
    };
    github::github_https_git_auth(url, Some(tokens.access_token.as_str()))
}

#[cfg(test)]
mod discard_copy_tests {
    use super::*;

    #[gtk::test]
    fn open_conflict_result_excludes_repair_while_retained() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        let repo = git2::Repository::init(root).expect("repo");
        let ids = [
            repo.blob(b"base\n").unwrap(),
            repo.blob(b"local\n").unwrap(),
            repo.blob(b"pull\n").unwrap(),
        ];
        let mut index = repo.index().unwrap();
        for (i, id) in ids.into_iter().enumerate() {
            let entry = git2::IndexEntry {
                ctime: git2::IndexTime::new(0, 0),
                mtime: git2::IndexTime::new(0, 0),
                dev: 0,
                ino: 0,
                mode: 0o100644,
                uid: 0,
                gid: 0,
                file_size: 0,
                id,
                flags: ((i as u16) + 1) << 12,
                flags_extended: 0,
                path: b"conflict.txt".to_vec(),
            };
            index.add(&entry).unwrap();
        }
        index.write().unwrap();
        std::fs::write(
            root.join("conflict.txt"),
            "<<<<<<< local\nlocal\n=======\npull\n>>>>>>> pull\n",
        )
        .unwrap();
        reload.opened_repo.replace(Some(root.to_path_buf()));
        show_conflict_file(&reload, "missing.txt");
        assert!(
            git::test_repair_lock_can_be_acquired(root),
            "a failed conflict load must not retain a lease"
        );
        git::with_repair_lock_for_test(root, || {
            show_conflict_file(&reload, "conflict.txt");
            assert!(
                !reload.preview.conflict_compare.get(),
                "conflict Result must not open while repair is active"
            );
        });
        show_conflict_file(&reload, "conflict.txt");
        assert!(
            reload.preview.conflict_compare.get(),
            "conflict fixture must open"
        );
        reload.preview.set_conflict_result_text("unsaved result\n");
        assert!(
            !git::test_repair_lock_can_be_acquired(root),
            "repair must not overlap an open conflict result"
        );
        reload.preview.clear_conflict_compare_chrome();
        assert_eq!(reload.preview.conflict_result_text(), "unsaved result\n");
        assert!(
            !git::test_repair_lock_can_be_acquired(root),
            "hiding retained unsaved result must not release its lease"
        );
    }

    #[test]
    fn discard_unstaged_copy_tracked_vs_untracked() {
        assert_eq!(discard_unstaged_heading(false), "Discard unstaged changes?");
        assert_eq!(discard_unstaged_heading(true), "Delete untracked file?");
        assert_eq!(
            discard_unstaged_tooltip(git::StatusKind::Modified),
            "Discard unstaged changes"
        );
        assert_eq!(
            discard_unstaged_tooltip(git::StatusKind::Untracked),
            "Delete untracked file"
        );
        let tracked = discard_unstaged_body("note.txt", false);
        assert!(tracked.contains("note.txt"));
        assert!(tracked.contains("last saved state"));
        assert!(!tracked.contains("index"));
        let untracked = discard_unstaged_body("extra.txt", true);
        assert!(untracked.contains("extra.txt"));
        assert!(untracked.contains("permanently deletes"));
        assert!(!untracked.contains("index"));
        assert_eq!(discard_all_heading(), "Discard all unstaged changes?");
        assert!(discard_all_body().contains("every unstaged file"));
        assert!(discard_all_body().contains("Staged files stay"));
        assert!(!discard_all_body().contains("index"));
    }

    #[test]
    fn stash_copy_headings_and_bodies() {
        assert_eq!(stash_pop_heading(), "Unstash these files?");
        assert_eq!(stash_drop_heading(), "Delete this file?");
        assert_eq!(unstash_all_heading(), "Unstash all saved files?");
        assert!(stash_pop_body().contains("working tree"));
        assert!(unstash_all_body().contains("Every stashed file"));
        assert!(!unstash_all_body().contains("index"));
        let drop_one = stash_drop_path_body("note.txt");
        assert!(drop_one.contains("note.txt"));
        assert!(drop_one.contains("Other files stay"));
        assert!(drop_one.contains("cannot be undone"));
        assert!(!drop_one.contains("index"));
        assert_eq!(stash_file_conflict_question(), "Which file to keep?");
        assert_eq!(stash_file_conflict_dialog_width(), 300);
        assert_eq!(stash_file_conflict_path_max_chars(), 32);
        assert_eq!(stash_batch_conflict_question(), "Which files to keep?");
        assert_eq!(format_stash_file_size(512), "512 B");
        assert!(format_stash_file_size(2048).contains("KB"));
        assert!(stash_drop_body().contains("cannot be undone"));
    }

    #[test]
    fn stash_review_apply_and_keep_predicates() {
        assert!(!stash_review_should_apply(false, 0, 0));
        assert!(!stash_review_should_apply(true, 0, 1));
        assert!(!stash_review_should_apply(false, 1, 1));
        assert!(stash_review_should_apply(false, 0, 1));
        assert!(!stash_review_keep_allowed(false, true));
        assert!(!stash_review_keep_allowed(true, false));
        assert!(stash_review_keep_allowed(true, true));
        assert!(!stash_review_holds_from_flags(false, false));
        assert!(stash_review_holds_from_flags(true, false));
        assert!(stash_review_holds_from_flags(false, true));
        assert!(stash_review_holds_from_flags(true, true));
    }

    #[test]
    fn stash_listing_from_entries_flattens_index_path_message() {
        let entries = [git::StashEntry {
            index: 0,
            message: "WIP".into(),
            id: "abc".into(),
            paths: vec!["a.rs".into(), "b.rs".into()],
        }];
        assert_eq!(
            stash_listing_from_entries(&entries),
            vec![
                (0, "a.rs".into(), "WIP".into()),
                (0, "b.rs".into(), "WIP".into()),
            ]
        );
        assert!(stash_listing_from_entries(&[]).is_empty());
    }

    #[test]
    fn stash_list_rebuild_needed_identity_and_review() {
        let listed = vec![(0usize, "a.rs".into(), "WIP".into())];
        assert!(!stash_list_rebuild_needed(false, &listed, &listed));
        assert!(stash_list_rebuild_needed(false, &listed, &[]));
        assert!(stash_list_rebuild_needed(
            false,
            &listed,
            &[(0, "a.rs".into(), "other".into())]
        ));
        assert!(!stash_list_rebuild_needed(true, &listed, &[]));
        assert!(!stash_list_rebuild_needed(false, &[], &[]));
    }

    #[test]
    fn stash_listing_focus_after_remove_picks_next_or_prev() {
        assert_eq!(stash_listing_focus_after_remove(0, 0), None);
        assert_eq!(stash_listing_focus_after_remove(1, 0), None);
        assert_eq!(stash_listing_focus_after_remove(3, 0), Some(0));
        assert_eq!(stash_listing_focus_after_remove(3, 1), Some(1));
        assert_eq!(stash_listing_focus_after_remove(3, 2), Some(1));
        assert_eq!(stash_listing_focus_after_remove(2, 0), Some(0));
        assert_eq!(stash_listing_focus_after_remove(2, 1), Some(0));
        assert_eq!(stash_listing_focus_after_remove(3, 9), None);
        let shown = vec![
            (0usize, "a.rs".into(), "WIP".into()),
            (0, "b.rs".into(), "WIP".into()),
            (1, "c.rs".into(), "later".into()),
        ];
        assert_eq!(stash_listing_row_index(&shown, 0, "b.rs"), Some(1));
        assert_eq!(stash_listing_row_index(&shown, 1, "c.rs"), Some(2));
        assert_eq!(stash_listing_row_index(&shown, 0, "missing"), None);
    }

    #[test]
    fn stash_preview_apply_allowed_drops_stale_path() {
        let started = (0usize, "a.rs".to_string());
        let later = (0usize, "b.rs".to_string());
        assert!(stash_preview_apply_allowed(&started, Some(&started)));
        assert!(!stash_preview_apply_allowed(&started, Some(&later)));
        assert!(!stash_preview_apply_allowed(&started, None));
    }

    #[test]
    fn stash_files_slide_covers_up_and_hides_undo() {
        assert_eq!(STASH_FILES_TRANSITION_MS, 200);
        assert_eq!(
            stash_files_stack_transition(true),
            gtk::StackTransitionType::OverUpDown
        );
        assert_eq!(
            stash_files_stack_transition(false),
            gtk::StackTransitionType::None
        );
        assert!(undo_commit_visible(false, false, true, true));
        assert!(!undo_commit_visible(true, false, true, true));
        assert!(!undo_commit_visible(false, true, true, true));
        assert!(!undo_commit_visible(false, false, false, true));
        assert!(!undo_commit_visible(false, false, true, false));
        assert!(github_account_bar_visible(true));
        assert!(!github_account_bar_visible(false));
        assert!(github_publish_bar_visible(true, false, true, 0));
        assert!(!github_publish_bar_visible(false, true, false, 3));
        assert!(github_publish_push_visible(true));
        assert!(!github_publish_push_visible(false));
        assert_eq!(
            github::AccountChrome::REPOSITORY_MANAGEMENT,
            "Repository Management"
        );
        assert_eq!(github_account_arrow_icon(false), "pan-down-symbolic");
        assert_eq!(github_account_arrow_icon(true), "pan-up-symbolic");
        assert!(!github_account_refresh_visible(false));
        assert!(github_account_refresh_visible(true));
        assert_eq!(github_sync_graph(None, 2, 0), (2, 0, None));
        assert_eq!(
            github_sync_graph(
                Some(git::CatalogSyncFacts {
                    need: git::CatalogUpdateNeed::Fetch,
                    ahead: 0,
                    behind: 4,
                    counts_known: true,
                }),
                1,
                0,
            ),
            (1, 4, Some(git::CatalogUpdateNeed::Pull))
        );
        assert!(!github_account_retracts(false, true));
        assert!(github_account_retracts(true, true));
        assert!(!github_account_retracts(true, false));
        assert!(!github_account_retracts(false, false));
        assert!(github_sync_primary_suggested(github::GithubSyncNeed::Pull));
        assert!(github_sync_primary_suggested(
            github::GithubSyncNeed::Push { ahead: 2 }
        ));
        assert!(!github_sync_primary_suggested(github::GithubSyncNeed::Idle));
        let idle = github::repo_panel_view(&github::RepoPanelFacts {
            has_worktree: true,
            is_open: true,
            offer: github::RepositoryRemoteOffer::PullPush,
            linked: true,
            cloud_only: false,
            head_born: true,
            sync: Some(github::GithubSyncNeed::Idle),
            ahead: 0,
            behind: 0,
            signed_in: true,
            inflight: github::RepoInflight::Idle,
            archive: Some(crate::pack::manifest::ArchiveFreshness::Current),
            archive_offer: None,
            about_fetching: false,
            work: None,
        });
        assert_eq!(idle.primary.label, "All commits Pushed");
        assert!(!idle.primary.sensitive);
        assert_ne!(idle.primary.label, github::AccountChrome::GITHUB_CENTER);
        assert_eq!(github_publish_bar_copy(0), "All commits Pushed");
        assert!(!undo_commit_visible(true, false, true, true));
        assert_eq!(stash_files_cover_child(true), "stashed");
        assert_eq!(stash_files_cover_child(false), "changes");
        assert_eq!(github_account_cover_child(true), "github");
        assert_eq!(github_account_cover_child(false), "body");
        assert_eq!(
            github_account_stack_transition(true),
            gtk::StackTransitionType::OverDownUp
        );
        assert_eq!(github_publish_bar_copy(1), "Push 1 Commit");
        assert_eq!(github_publish_bar_copy(3), "Push 3 Commits");
        assert_eq!(
            github_publish_bar_copy(git::UNPUBLISHED_AHEAD_CAP + 1),
            format!("Push {}+ Commits", git::UNPUBLISHED_AHEAD_CAP)
        );
    }

    #[test]
    fn undo_last_commit_copy() {
        assert_eq!(undo_last_commit_heading(), "Undo the last commit?");
        let generic = undo_last_commit_body(None);
        assert!(generic.contains("staged"));
        assert!(generic.contains("composer"));
        assert!(generic.contains("unpublished"));
        assert!(!generic.contains("stashed"));
        assert!(!generic.contains("After Undo"));
        assert!(!generic.contains("index"));
        assert!(!generic.contains('\n'));
        let preview = git::SoftUndoPreview {
            short_id: "abc1234".into(),
            subject: "add extra".into(),
            body: "why we added it".into(),
            paths: vec!["extra.txt".into(), "src/main.rs".into()],
            conflicting_paths: vec!["extra.txt".into()],
        };
        let named = undo_last_commit_body(Some(&preview));
        assert!(named.contains("staged"));
        assert!(named.contains("composer"));
        assert!(named.contains("will be stashed"));
        assert!(!named.contains("abc1234"));
        assert!(!named.contains("extra.txt"));
        assert!(!named.contains("After Undo"));
        assert!(!named.contains("index"));
        assert_eq!(undo_path_basename("src/main.rs"), "main.rs");
        assert_eq!(undo_path_subtitle("src/main.rs"), "src");
        assert_eq!(undo_path_basename("extra.txt"), "extra.txt");
        assert_eq!(undo_path_subtitle("extra.txt"), "");
        assert_eq!(undo_path_subtitle("a/b/c.rs"), "a/b");
        assert_eq!(undo_dialog_width(1120, false), 590);
        assert_eq!(undo_dialog_width(1120, true), 700);
        assert_eq!(undo_list_min_width(), 200);
        assert!(undo_dialog_width(400, true) < 400);
        assert!(undo_dialog_width(200, false) <= 200);
        assert_eq!(undo_dialog_width(200, false), 152);
        assert_eq!(undo_dialog_height(640), 420);
        assert!(undo_dialog_height(300) < 300);
        assert!(undo_file_list_max_height(420) <= 240);
        assert!(undo_file_list_max_height(220) >= 96);
    }
}

#[cfg(test)]
mod github_https_failure_tests {
    use super::github_https_failure_text;
    use crate::github::{self, GithubHttpsGitError};

    #[test]
    fn session_toast_is_not_a_raw_credential_phrase() {
        assert!(github::github_git_error_is_bad_credentials(
            "unexpected HTTP status code: 401"
        ));
        assert!(!github::github_git_error_is_bad_credentials(
            "connection timed out after 4010 ms"
        ));
        assert!(!github::github_git_error_is_bad_credentials("1401"));
        assert_eq!(
            github_https_failure_text(&GithubHttpsGitError::SessionInvalid),
            github::AccountChrome::GITHUB_SESSION_INVALID_TOAST
        );
        let missed = github_https_failure_text(&GithubHttpsGitError::Other(
            "remote authentication required but no callback set".into(),
        ));
        assert_ne!(missed, github::AccountChrome::GITHUB_SESSION_INVALID_TOAST);
        assert!(github::github_git_error_is_bad_credentials(&missed));
    }
}

#[cfg(test)]
mod commit_suggestion_tests {
    use super::*;

    fn source_fn<'a>(src: &'a str, name: &str) -> &'a str {
        let marker = format!("fn {name}");
        let start = src
            .find(&marker)
            .unwrap_or_else(|| panic!("missing {name}"));
        let rest = &src[start..];
        let end = rest[marker.len()..]
            .find("\nfn ")
            .or_else(|| rest[marker.len()..].find("\npub("))
            .map(|at| at + marker.len())
            .unwrap_or(rest.len());
        &rest[..end]
    }

    #[test]
    fn commit_message_substitutes_the_draft() {
        let draft = git::CommitDraft {
            subject: "docs: add note.md".into(),
            comment: "add docs/note.md".into(),
        };
        let both = commit_message_text("", "  ", &draft);
        assert!(both.starts_with("docs: add note.md"));
        assert!(both.contains("add docs/note.md"));
        let mixed = commit_message_text("my subject", "", &draft);
        assert!(mixed.starts_with("my subject\n\n"));
        assert!(mixed.contains("add docs/note.md"));
        assert!(!mixed.contains("docs: add note.md"));
        let typed_comment = commit_message_text("", "because", &draft);
        assert!(typed_comment.starts_with("docs: add note.md\n\n"));
        assert!(typed_comment.contains("because"));
        assert!(!typed_comment.contains("add docs/note.md"));
        let empty = git::CommitDraft {
            subject: String::new(),
            comment: String::new(),
        };
        assert_eq!(commit_message_text("", "   ", &empty), "");
        assert!(!commit_message_text("   ", "", &empty).contains("Commit subject"));
        assert!(!commit_message_text("", "", &draft).contains("Commit comment"));
    }

    #[test]
    fn use_both_uses_the_hunk_writer_when_selection_is_off() {
        let src = include_str!("files_changes.rs");
        let apply = source_fn(src, "apply_conflict_region_choice");
        assert!(apply.contains("render_conflict_result"));
        let off = source_fn(src, "set_conflict_hunk_mode");
        assert!(off.contains("render_conflict_result"));
        let render = source_fn(src, "render_conflict_result");
        assert!(render.contains("render_use_both"));
        assert!(render.contains("choice_is_both"));
        assert!(render.contains("render_conflict_choices"));
        assert!(render.contains("combine_conflict_sides"));
        let combine = source_fn(
            include_str!("../../git/conflict.rs"),
            "combine_conflict_sides",
        );
        assert!(combine.contains("ConflictRegionChoice::Local => local.to_string()"));
        assert!(combine.contains("join_ordered_sides(local, pull, false)"));
        assert!(combine.contains("join_ordered_sides(local, pull, true)"));
    }

    #[test]
    fn conflict_keeps_the_commit_box_disabled() {
        assert!(composer_shows(true, false, false, true));
        assert!(!composer_shows(true, false, true, true));
        assert!(!composer_shows(true, true, false, true));
        assert!(!composer_shows(false, false, false, true));
        assert!(!composer_inputs_enabled(true));
        assert!(composer_inputs_enabled(false));
        assert!(!commit_action_ready(
            true, false, 1, true, "subject", "subject"
        ));
        assert_eq!(CONFLICT_COMMIT_NOTICE, "Resolve conflicts to commit.");
        assert_eq!(CONFLICT_CAUTION_ICON, "dialog-warning-symbolic");
    }

    #[test]
    fn conflicts_collapse_unstaged_and_staged_into_one_count() {
        let entries = [
            entry("keep.txt", None, Some(git::StatusKind::Modified)),
            entry(
                "both.txt",
                Some(git::StatusKind::Modified),
                Some(git::StatusKind::Modified),
            ),
            entry("ready.txt", Some(git::StatusKind::Added), None),
            entry(
                "fight.txt",
                Some(git::StatusKind::Conflicted),
                Some(git::StatusKind::Conflicted),
            ),
        ];
        assert_eq!(files_pending_commit(&entries), 3);
        assert_eq!(pending_commit_label(3), "Files Pending Commit (3)");
        assert_eq!(
            change_section_margins(&[true, false, true, true]),
            vec![0, 0, CHANGE_SECTION_GAP, CHANGE_SECTION_GAP]
        );
        assert_eq!(
            change_section_margins(&[false, false, true, true]),
            vec![0, 0, 0, CHANGE_SECTION_GAP]
        );
        assert_eq!(change_section_margins(&[true]), vec![0]);
        assert_eq!(
            change_section_shows(true, 2, 2, 3, true),
            ChangeSectionShows {
                unstaged: false,
                staged: false,
                pending: true,
            }
        );
        assert_eq!(
            change_section_shows(true, 0, 0, 0, true),
            ChangeSectionShows {
                unstaged: false,
                staged: false,
                pending: false,
            }
        );
        assert_eq!(
            change_section_shows(false, 1, 0, 1, true),
            ChangeSectionShows {
                unstaged: true,
                staged: false,
                pending: false,
            }
        );
    }

    fn entry(
        path: &str,
        staged: Option<git::StatusKind>,
        unstaged: Option<git::StatusKind>,
    ) -> git::StatusEntry {
        git::StatusEntry {
            path: path.to_string(),
            staged,
            unstaged,
            renamed_from: None,
        }
    }

    #[test]
    fn commit_action_ready_allows_empty_buffer_when_draft_subject_is_set() {
        assert!(commit_action_ready(
            false,
            false,
            1,
            false,
            "",
            "docs: add note.md"
        ));
        assert!(commit_action_ready(
            false,
            false,
            1,
            false,
            "   ",
            "docs: add note.md"
        ));
        assert!(commit_action_ready(false, false, 2, false, "typed", ""));
        assert!(!commit_action_ready(false, false, 1, false, "", ""));
        assert!(!commit_action_ready(false, false, 1, false, "   ", "   "));
        assert!(!commit_action_ready(
            true,
            false,
            1,
            false,
            "",
            "docs: add note.md"
        ));
        assert!(!commit_action_ready(
            false,
            true,
            1,
            false,
            "",
            "docs: add note.md"
        ));
        assert!(!commit_action_ready(
            false,
            false,
            0,
            false,
            "",
            "docs: add note.md"
        ));
        assert!(commit_action_ready(false, false, 0, true, "merge", ""));
        assert!(!commit_action_ready(false, false, 0, true, "", ""));
        assert!(!commit_action_ready(true, false, 0, true, "merge", ""));
    }

    #[test]
    fn comment_box_keeps_the_suggestion_height() {
        assert_eq!(
            comment_scroll_min_px("Commit comment"),
            COMPOSER_BODY_MIN_PX
        );
        assert_eq!(comment_scroll_min_px("   "), COMPOSER_BODY_MIN_PX);
        let grown = comment_scroll_min_px("add a.rs\nadd b.rs");
        assert!(grown > COMPOSER_BODY_MIN_PX);
        assert!(grown <= COMPOSER_BODY_MAX_PX);
        assert_eq!(comment_scroll_min_px("add a.rs\nadd b.rs"), grown);
    }

    #[test]
    fn confirm_dialog_asks_to_commit_to_the_branch() {
        let body = confirm_commit_body();
        assert!(body.contains("cannot be undone"));
        assert!(!body.contains("staged"));
        assert!(!body.contains("Finish the open merge"));
        assert!(!body.contains("No files are staged"));
        let src = include_str!("repo_watch.rs");
        let confirm = source_fn(src, "confirm_commit(");
        assert!(confirm.contains("Commit to {branch}?"));
        assert!(confirm.contains("Create the first commit?"));
        assert!(confirm.contains("confirm_commit_body()"));
        assert!(!confirm.contains("staged file"));
        assert!(!confirm.contains("quoted_commit_message"));
        assert!(!confirm.contains("confirm_merge_finish_body"));
    }

    #[test]
    fn refresh_paints_labels_and_does_not_write_buffers() {
        const SRC: &str = include_str!("files_changes.rs");
        let paint = source_fn(SRC, "paint_commit_placeholders");
        assert!(paint.contains("set_label"));
        assert!(paint.contains("commit_draft"));
        assert!(paint.contains("apply_suggestion_button"));
        assert!(!paint.contains("set_text"), "{paint}");
        assert!(!paint.contains("set_composer_message"));
        let refresh = source_fn(SRC, "refresh_changes");
        assert!(refresh.contains("paint_commit_placeholders"));
        assert!(!refresh.contains("set_text"));
        assert!(!refresh.contains("set_composer_message"));
        let fill = source_fn(SRC, "fill_changes");
        assert!(fill.contains("paint_commit_placeholders"));
        assert!(!fill.contains("set_text"));
        let message = source_fn(SRC, "commit_message(");
        assert!(message.contains("load_status"));
        assert!(message.contains("commit_draft_for"));
        assert!(message.contains("commit_message_text"));
        assert!(!message.contains("set_text"));
        let adopt = source_fn(SRC, "adopt_composer_field");
        assert!(adopt.contains("composer_suggest_text"));
        assert!(adopt.contains("set_text"));
        assert!(adopt.contains("grab_focus"));
        assert!(adopt.contains("idle_add_local_once"));
        let bind = source_fn(SRC, "bind_suggestion_button");
        assert!(bind.contains("idle_add_local_once"));
        assert!(!bind.contains("subject_host.add_overlay"));
        let undo = SRC
            .find("set_composer_message(")
            .expect("undo writes buffers");
        let after = &SRC[undo..];
        let refresh_at = after
            .find("refresh_changes")
            .expect("undo still writes the buffers, then refreshes");
        assert!(refresh_at < 1200, "refresh follows the buffer write");
        assert!(!after[..refresh_at].contains("set_text"));
    }
}

#[cfg(test)]
mod closed_repo_sync_tests {
    use std::path::{Path, PathBuf};

    use super::{
        apply_settled_sync, catalog_need_for_stored, pull_finish_reloads_history, PanelSyncCounts,
        SyncSettleMemory,
    };
    use crate::git::{self, CatalogSyncFacts, CatalogUpdateNeed};
    use crate::github::{self, GithubSyncNeed, PublishNeed};

    fn facts(need: CatalogUpdateNeed, ahead: usize, behind: usize) -> CatalogSyncFacts {
        CatalogSyncFacts {
            need,
            ahead,
            behind,
            counts_known: true,
        }
    }

    fn disable_hooks(repo: &git2::Repository, hooks: &Path) {
        std::fs::create_dir_all(hooks).expect("hooks dir");
        let mut config = repo.config().expect("config");
        let hooks_path = hooks.to_str().expect("hooks path");
        config.set_str("core.hooksPath", hooks_path).expect("hooks");
    }

    fn write_note(repo: &git2::Repository, body: &str, message: &str) {
        let workdir = repo.workdir().expect("workdir");
        std::fs::write(workdir.join("note.txt"), body).expect("note");
        let mut index = repo.index().expect("index");
        index.add_path(Path::new("note.txt")).expect("stage");
        index.write().expect("index write");
        let tree_id = index.write_tree().expect("tree");
        let tree = repo.find_tree(tree_id).expect("find tree");
        let sig = repo.signature().expect("signature");
        let parent = repo.head().ok().and_then(|head| head.peel_to_commit().ok());
        let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parents)
            .expect("write note");
    }

    /// Bare remote addressed by its directory path, plus one local commit.
    fn bare_remote_one_local_commit() -> (tempfile::TempDir, tempfile::TempDir) {
        let bare = tempfile::tempdir().expect("bare");
        let work = tempfile::tempdir().expect("work");
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false)
            .bare(true)
            .initial_head("main");
        let bare_repo = git2::Repository::init_opts(bare.path(), &opts).expect("bare init");
        disable_hooks(&bare_repo, &bare.path().join("hooks-disabled"));
        drop(bare_repo);
        git::init_repository(work.path(), "P12 Tester", "p12@example.test").expect("init");
        let repo = git::open_repository(work.path()).expect("open work");
        disable_hooks(&repo, &work.path().join(".git").join("hooks-disabled"));
        write_note(&repo, "one\n", "first");
        let remote = bare.path().canonicalize().expect("bare path");
        git::set_origin_and_upstream(work.path(), &remote.display().to_string()).expect("origin");
        git::push_current_branch(work.path(), None).expect("push base");
        write_note(&repo, "two\n", "local only");
        drop(repo);
        (bare, work)
    }

    #[test]
    fn confirm_push_catalog_need_uses_the_closed_path() {
        let open = PathBuf::from("/repos/open");
        let closed = PathBuf::from("/repos/closed");
        let mut stored = std::collections::HashMap::new();
        stored.insert(open.clone(), facts(CatalogUpdateNeed::Current, 0, 0));
        stored.insert(closed.clone(), facts(CatalogUpdateNeed::Pull, 0, 3));
        assert_eq!(
            catalog_need_for_stored(&stored, &closed, 0, 0),
            Some(CatalogUpdateNeed::Pull)
        );
        assert_eq!(
            catalog_need_for_stored(&stored, &open, 2, 0),
            Some(CatalogUpdateNeed::Current)
        );
    }

    #[test]
    fn push_settle_clears_ahead_on_a_closed_path_only() {
        let (_bare, work) = bare_remote_one_local_commit();
        git::push_current_branch(work.path(), None).expect("push local");
        let (ahead, behind) = git::unpublished_ahead_behind(work.path()).expect("graph");
        assert_eq!((ahead, behind), (0, 0));
        let open = PathBuf::from("/repos/open");
        let mut memory = SyncSettleMemory {
            facts: std::collections::HashMap::from([(
                work.path().to_path_buf(),
                facts(CatalogUpdateNeed::Pull, 4, 0),
            )]),
            panels: std::collections::HashMap::from([(
                work.path().to_path_buf(),
                PanelSyncCounts {
                    ahead: 4,
                    behind: 1,
                    catalog_need: Some(CatalogUpdateNeed::Pull),
                },
            )]),
            open: Some(open.clone()),
            home_need: Some((open.clone(), CatalogUpdateNeed::Pull)),
            home_checked: Some(open.clone()),
        };
        apply_settled_sync(&mut memory, work.path(), ahead, behind);
        let stored = memory.facts.get(work.path()).expect("closed facts");
        assert_eq!(stored.ahead, 0);
        assert_eq!(stored.behind, 0);
        assert_eq!(stored.need, CatalogUpdateNeed::Current);
        assert_eq!(
            memory.panels.get(work.path()),
            Some(&PanelSyncCounts {
                ahead: 0,
                behind: 0,
                catalog_need: Some(CatalogUpdateNeed::Current),
            })
        );
        assert_eq!(
            memory.home_need,
            Some((open.clone(), CatalogUpdateNeed::Pull))
        );
        assert_eq!(memory.home_checked, Some(open));
    }

    #[test]
    fn pull_settle_keeps_local_commits_ahead() {
        let (_bare, work) = bare_remote_one_local_commit();
        let (ahead, behind) = git::unpublished_ahead_behind(work.path()).expect("graph");
        assert!(ahead > 0);
        assert_eq!(behind, 0);
        let open = PathBuf::from("/repos/open");
        let mut memory = SyncSettleMemory {
            facts: std::collections::HashMap::from([(
                work.path().to_path_buf(),
                facts(CatalogUpdateNeed::Current, 0, 0),
            )]),
            panels: std::collections::HashMap::from([(
                work.path().to_path_buf(),
                PanelSyncCounts {
                    ahead: 0,
                    behind: 2,
                    catalog_need: Some(CatalogUpdateNeed::Pull),
                },
            )]),
            open: Some(open.clone()),
            home_need: Some((open.clone(), CatalogUpdateNeed::Current)),
            home_checked: Some(open.clone()),
        };
        apply_settled_sync(&mut memory, work.path(), ahead, behind);
        let stored = memory.facts.get(work.path()).expect("path facts");
        assert!(stored.ahead > 0);
        assert_eq!(stored.behind, 0);
        let card = github::github_sync_plan(
            PublishNeed::PushExisting,
            false,
            false,
            stored.ahead,
            stored.behind,
            Some(stored.need),
        );
        assert!(matches!(card, GithubSyncNeed::Push { ahead } if ahead > 0));
        assert_eq!(
            memory.home_need,
            Some((open.clone(), CatalogUpdateNeed::Current))
        );
        assert_eq!(memory.home_checked, Some(open));
    }

    #[test]
    fn pull_finish_skips_history_when_the_path_is_closed() {
        assert!(!pull_finish_reloads_history(false));
        assert!(pull_finish_reloads_history(true));
    }

    #[test]
    fn pull_refuses_while_an_archive_write_is_running() {
        let root = tempfile::tempdir().expect("temp");
        let alpha = root.path().join("alpha");
        let beta = root.path().join("beta");
        std::fs::create_dir(&alpha).expect("alpha");
        std::fs::create_dir(&beta).expect("beta");
        let busy = crate::window::repo_busy::RepoBusy::default();
        let _hold = busy
            .begin(&alpha, crate::window::repo_busy::BusyKind::Archiving)
            .expect("archive");
        let expected = format!(
            "{} is still being archived. Try again when it finishes.",
            crate::recents::basename_label(&alpha)
        );
        assert_eq!(
            crate::window::repo_busy::refusal_for(&busy, &alpha).as_deref(),
            Some(expected.as_str())
        );
        assert!(crate::window::repo_busy::refusal_for(&busy, &beta).is_none());
        assert!(matches!(
            busy.begin(&alpha, crate::window::repo_busy::BusyKind::Pulling),
            Err(crate::window::repo_busy::BusyKind::Archiving)
        ));
        assert!(busy
            .begin(&beta, crate::window::repo_busy::BusyKind::Pulling)
            .is_ok());
    }
}

#[cfg(test)]
mod change_window_tests {
    use gtk::glib::prelude::StaticType;
    use gtk::prelude::*;

    use super::{
        change_file_window, change_list_span, change_row_path, fill_changes, CHANGE_OVERSCAN,
        CHANGE_ROW_FALLBACK, CHANGE_VISIBLE_FALLBACK,
    };
    use crate::git::{StatusEntry, StatusKind, WorktreeStatus};

    fn untracked(path: &str) -> StatusEntry {
        StatusEntry {
            path: path.to_string(),
            staged: None,
            unstaged: Some(StatusKind::Untracked),
            renamed_from: None,
        }
    }

    fn many_untracked(count: usize) -> WorktreeStatus {
        let entries = (0..count)
            .map(|index| untracked(&format!("file-{index}.txt")))
            .collect();
        WorktreeStatus {
            entries,
            branch: Some("main".to_string()),
            detached: false,
            unborn: false,
            disk_stamps: Vec::new(),
        }
    }

    fn painted_files(list: &gtk::ListBox) -> usize {
        let mut count = 0;
        let mut index = 0;
        while let Some(row) = list.row_at_index(index) {
            if change_row_path(&row).is_some() {
                count += 1;
            }
            index += 1;
        }
        count
    }

    #[test]
    fn a_long_list_keeps_a_short_window() {
        let window = change_list_span(0.0, 0.0, 0.0, f64::from(CHANGE_ROW_FALLBACK), 300);
        assert_eq!(
            window,
            change_file_window(0, CHANGE_VISIBLE_FALLBACK, CHANGE_OVERSCAN, 300)
        );
        assert!(window.end < 300);
        let below = change_list_span(0.0, 50_000.0, 400.0, 32.0, 300);
        assert!(
            below.is_empty(),
            "a list far above the viewport is not painted"
        );
    }

    #[gtk::test]
    fn changes_list_paints_only_the_visible_window() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let status = many_untracked(300);
        fill_changes(&status, &reload);
        let page = reload
            .changes
            .unstaged
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_then(|widget| widget.downcast::<gtk::ScrolledWindow>().ok())
            .map(|scroll| scroll.vadjustment().page_size())
            .unwrap_or(0.0);
        let visible = if page <= 0.0 {
            CHANGE_VISIBLE_FALLBACK
        } else {
            (page / f64::from(CHANGE_ROW_FALLBACK)).ceil().max(1.0) as usize
        };
        let limit = change_file_window(0, visible, CHANGE_OVERSCAN, 300).len();
        let painted = painted_files(&reload.changes.unstaged);
        assert!(
            painted <= limit,
            "painted {painted} file rows, window holds at most {limit}"
        );
        assert!(painted > 0, "the top of the list is still drawn");
        assert_eq!(
            super::super::sidebar::changes_nav_items(&reload).len(),
            300,
            "arrow keys still walk every stored file"
        );
        super::super::sidebar::navigate_changes_edge(&reload, false);
        let mut saw_last = false;
        let mut index = 0;
        while let Some(row) = reload.changes.unstaged.row_at_index(index) {
            if change_row_path(&row).as_deref() == Some("file-299.txt") {
                saw_last = true;
            }
            index += 1;
        }
        assert!(saw_last, "End paints the last stored file");
        assert!(
            painted_files(&reload.changes.unstaged) < 300,
            "End does not build a row for every file"
        );
    }

    fn row_named(list: &gtk::ListBox, path: &str) -> gtk::ListBoxRow {
        let mut index = 0;
        while let Some(row) = list.row_at_index(index) {
            if change_row_path(&row).as_deref() == Some(path) {
                return row;
            }
            index += 1;
        }
        panic!("missing row {path}");
    }

    fn label_text(row: &gtk::ListBoxRow, class: &str) -> String {
        fn walk(widget: &gtk::Widget, class: &str) -> Option<String> {
            if widget.has_css_class(class) {
                return widget
                    .downcast_ref::<gtk::Label>()
                    .map(|label| label.text().to_string());
            }
            let mut child = widget.first_child();
            while let Some(found) = child {
                if let Some(text) = walk(&found, class) {
                    return Some(text);
                }
                child = found.next_sibling();
            }
            None
        }
        walk(row.upcast_ref(), class).unwrap_or_default()
    }

    fn tail_page(row: &gtk::ListBoxRow) -> String {
        fn walk(widget: &gtk::Widget) -> Option<String> {
            if widget.has_css_class("change-row-tail") {
                return widget
                    .downcast_ref::<gtk::Stack>()
                    .and_then(|stack| stack.visible_child_name())
                    .map(|name| name.to_string());
            }
            let mut child = widget.first_child();
            while let Some(found) = child {
                if let Some(name) = walk(&found) {
                    return Some(name);
                }
                child = found.next_sibling();
            }
            None
        }
        walk(row.upcast_ref()).unwrap_or_default()
    }

    #[test]
    fn line_count_columns_share_the_widest_figure() {
        assert_eq!(
            super::line_count_column_widths([(2, 1), (1036, 57)]),
            (5, 3)
        );
    }

    #[gtk::test]
    fn close_repository_drops_change_lists() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let root = tempfile::tempdir().unwrap();
        git2::Repository::init(root.path()).unwrap();
        std::fs::write(root.path().join("README.md"), "# File").unwrap();
        reload.opened_repo.replace(Some(root.path().to_path_buf()));
        super::refresh_changes(&reload);
        let row = row_named(&reload.changes.unstaged, "README.md").downgrade();
        crate::host::linux::common::ui::files_tree::unload_repository(&reload);
        assert!(row.upgrade().is_none(), "closed repository retained a row");
        assert!(reload.changes.change_rows.borrow().unstaged.is_empty());
    }

    #[gtk::test]
    fn removed_stash_row_releases_its_handlers() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let row = super::stash_file_row(0, "README.md", "stash", &reload);
        let weak = row.downgrade();
        drop(row);
        assert!(
            weak.upgrade().is_none(),
            "discarded stash row is still alive"
        );
    }

    #[gtk::test]
    fn removed_change_rows_release_their_handlers() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        for (list, stage) in [
            (&reload.changes.unstaged, true),
            (&reload.changes.staged, false),
        ] {
            super::append_change_row(
                list,
                "README.md",
                crate::git::StatusKind::Modified,
                Some(stage),
                &reload,
            );
            let row = row_named(list, "README.md").downgrade();
            super::clear_listbox(list);
            assert!(row.upgrade().is_none(), "removed change row is still alive");
        }
    }

    #[gtk::test]
    fn changes_row_shows_line_counts_until_hover() {
        let _windows = crate::test_support::window_permit();
        let tmp = tempfile::tempdir().expect("temp");
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        let repo = git2::Repository::init_opts(tmp.path(), &opts).expect("init");
        repo.config()
            .expect("config")
            .set_bool("core.autocrlf", false)
            .expect("autocrlf");
        let workdir = repo.workdir().expect("workdir");
        std::fs::write(workdir.join("note.txt"), "a\nb\nc\n").expect("write");
        let mut index = repo.index().expect("index");
        index
            .add_path(std::path::Path::new("note.txt"))
            .expect("stage");
        index.write().expect("index write");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = git2::Signature::now("Test", "test@example.com").expect("sig");
        repo.commit(Some("HEAD"), &sig, &sig, "fixture", &tree, &[])
            .expect("commit");
        std::fs::write(workdir.join("note.txt"), "a\nB\nc\nD\n").expect("edit");

        let status = crate::git::load_status(tmp.path()).expect("status");
        let stats = crate::git::change_line_stats(tmp.path(), &status.entries).expect("stats");
        let reload = crate::window::center_open::test_reload();
        *reload.opened_repo.borrow_mut() = Some(tmp.path().to_path_buf());
        super::install_change_line_stats(&reload, &stats);
        fill_changes(&status, &reload);
        let row = row_named(&reload.changes.unstaged, "note.txt");
        assert_eq!(label_text(&row, "change-line-add"), "+2");
        assert_eq!(label_text(&row, "change-line-slash"), "/");
        assert_eq!(label_text(&row, "change-line-del"), "-1");
        let add = super::widget_by_class(&row, "change-line-add")
            .and_then(|widget| widget.downcast::<gtk::Label>().ok())
            .expect("add label");
        assert_eq!(add.xalign(), 1.0, "added lines align to the right");
        let actions = super::widget_by_class(&row, "change-row-actions")
            .and_then(|widget| widget.downcast::<gtk::Box>().ok())
            .expect("actions");
        assert_eq!(actions.spacing(), 6, "hover icons keep a gap");
        assert_eq!(tail_page(&row), "stats");
        super::set_change_row_actions(&row, true);
        assert_eq!(tail_page(&row), "actions");
        super::set_change_row_actions(&row, false);
        assert_eq!(tail_page(&row), "stats");
        if let Some(id) = reload.changes.line_stat_poll.borrow_mut().take() {
            id.remove();
        }
        reload
            .changes
            .line_stat_gen
            .set(reload.changes.line_stat_gen.get().wrapping_add(1));
    }

    fn widget_label(widget: &gtk::Widget, class: &str) -> String {
        fn walk(widget: &gtk::Widget, class: &str) -> Option<String> {
            if widget.has_css_class(class) {
                return widget
                    .downcast_ref::<gtk::Label>()
                    .map(|label| label.text().to_string());
            }
            let mut child = widget.first_child();
            while let Some(found) = child {
                if let Some(text) = walk(&found, class) {
                    return Some(text);
                }
                child = found.next_sibling();
            }
            None
        }
        walk(widget, class).unwrap_or_default()
    }

    #[gtk::test]
    fn branch_total_sits_right_of_local_branches() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let beside = reload.branches.next_sibling();
        let total = beside
            .clone()
            .filter(|widget| widget.has_css_class("branch-line-total"))
            .expect("Local branches has no worktree total beside it");
        assert!(
            !total.get_visible(),
            "the total stays hidden until there are lines to count"
        );
        super::show_branch_line_total(&reload, Some((4, 1)));
        assert!(total.get_visible());
        assert_eq!(widget_label(&total, "change-line-add"), "+4");
        assert_eq!(widget_label(&total, "change-line-slash"), "/");
        assert_eq!(widget_label(&total, "change-line-del"), "-1");
        crate::window::branch_review::install_branch_review(
            &reload,
            crate::git::WorktreeReview {
                added: 4,
                deleted: 1,
                conflicts: 0,
                time_seconds: None,
                commit_id: String::new(),
                short_id: String::new(),
                subject: String::new(),
                files: vec![crate::git::WorktreeFileDiff {
                    path: "note.txt".to_string(),
                    added: 2,
                    deleted: 1,
                    binary: false,
                    edited: 0,
                    patch: String::new(),
                }],
                diff_text: String::new(),
            },
            None,
            false,
        );
        super::show_branch_line_total(&reload, Some((9, 3)));
        assert_eq!(
            widget_label(&total, "change-line-add"),
            "+9",
            "after the review panel has rows, a later total changes the toolbar"
        );
        assert_eq!(widget_label(&total, "change-line-del"), "-3");
        let add = total
            .first_child()
            .and_then(|widget| widget.downcast::<gtk::Label>().ok())
            .expect("added lines");
        assert_eq!(add.xalign(), 1.0);
        super::show_branch_line_total(&reload, Some((0, 0)));
        assert!(!total.get_visible(), "a clean worktree hides the total");
        super::show_branch_line_total(&reload, None);
        assert!(!total.get_visible());
    }

    fn changes_viewport(scroll: &gtk::ScrolledWindow) -> gtk::Viewport {
        scroll
            .child()
            .and_then(|child| child.downcast().ok())
            .expect("changes viewport")
    }

    /// Opening GitHub must not slide Unstaged under Repository Management.
    /// The viewport is the scrolled window's child. Following focus aligns a
    /// row to that top edge, which sits under the bar.
    #[gtk::test]
    fn github_tab_does_not_scroll_the_list_under_repository_management() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let window = reload
            .overlay
            .root()
            .expect("root")
            .downcast::<gtk::Window>()
            .expect("window");
        window.set_default_size(1120, 720);
        window.present();
        let laid_out = window.clone();
        let _shown = crate::test_support::TestWindow::adopt(window);
        reload.stack.set_visible_child_name("open");
        reload.changes.publish_bar.set_visible(true);
        fill_changes(&many_untracked(40), &reload);
        crate::window::show_repo_tab(&reload, crate::workdir::RepoTab::Commits, true);
        crate::test_support::layout_now(&laid_out);
        let scroll = reload
            .changes
            .unstaged
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_then(|widget| widget.downcast::<gtk::ScrolledWindow>().ok())
            .expect("changes scroll");
        let viewport = changes_viewport(&scroll);
        assert!(
            !viewport.is_scroll_to_focus(),
            "the changes viewport still follows focus"
        );
        let row = reload.changes.unstaged.row_at_index(0).expect("first row");
        let _ = row.grab_focus();
        scroll.vadjustment().set_value(0.0);
        crate::window::show_repo_tab(&reload, crate::workdir::RepoTab::Repository, true);
        crate::window::show_repo_tab(&reload, crate::workdir::RepoTab::Commits, true);
        crate::test_support::layout_now(&laid_out);
        while gtk::glib::MainContext::default().iteration(false) {}
        let value = scroll.vadjustment().value();
        let header_y = reload
            .changes
            .unstaged_wrap
            .first_child()
            .and_then(|header| header.compute_bounds(&scroll))
            .map(|bounds| bounds.y())
            .unwrap_or(-999.0);
        assert!(
            value < 1.0 && header_y >= -1.0,
            "GitHub tab left the list at {value} (Unstaged header {header_y})"
        );
    }
}
