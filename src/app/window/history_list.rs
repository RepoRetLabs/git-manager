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
use gtk::prelude::{ButtonExt, Cast, WidgetExt};

use super::*;
use crate::git::{self, BranchInfo, CommitFile, CommitInfo};

use super::session::{HistoryCursor, HistoryReload};
pub(crate) fn restore_change_preview(reload: &HistoryReload, status: &git::WorktreeStatus) {
    if reload.editor.versions.is_active() {
        return;
    }
    if stash_review_holds_preview(reload) || stash_files_view_open(reload) {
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
        Ok(sides) => reload.preview.show_sides_if_changed(&sides),
        Err(_) => reload.preview.show_none(),
    }
}

pub(crate) fn apply_branch_filter(reload: &HistoryReload, name: &str) {
    if reload.selected_branch.borrow().as_deref() == Some(name) {
        return;
    }
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let commits = if name == VIEW_ALL_LABEL {
        git::load_all_branch_commits(&path)
    } else {
        git::load_commits_for_branch(&path, name)
    };
    match commits {
        Ok(commits) => {
            *reload.selected_branch.borrow_mut() = Some(name.to_string());
            replace_rows(&commits, reload);
            reload.history_ready.set(true);
        }
        Err(err) => reload
            .overlay
            .add_toast(adw::Toast::new(&format!("Could not list branch: {err}"))),
    }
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
    if reload.history_ready.get() {
        return;
    }
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let name = reload.selected_branch.borrow().clone();
    let commits = match name.as_deref() {
        Some(VIEW_ALL_LABEL) => git::load_all_branch_commits(&path),
        Some(branch) => git::load_commits_for_branch(&path, branch),
        None => git::load_commits(&path),
    };
    match commits {
        Ok(commits) => {
            replace_rows(&commits, reload);
            reload.history_ready.set(true);
        }
        Err(err) => reload
            .overlay
            .add_toast(adw::Toast::new(&format!("Could not list history: {err}"))),
    }
}

pub(crate) fn replace_rows(commits: &[CommitInfo], reload: &HistoryReload) {
    if reload.selected_branch.borrow().as_deref() == Some(VIEW_ALL_LABEL) {
        reload.list.add_css_class("view-all");
    } else {
        reload.list.remove_css_class("view-all");
    }
    reload.list.remove_all();
    *reload.stored.borrow_mut() = commits.to_vec();
    reload.expanders.borrow_mut().clear();
    reload.history_cursor.set(None);
    if let Some(row) = reload.selected_file.borrow_mut().take() {
        row.remove_css_class("selected");
    }
    let filled = Rc::new(RefCell::new(HashSet::<String>::new()));
    for commit in commits {
        let row = commit_expander(commit, &filled, reload);
        reload.list.append(&row);
        reload.expanders.borrow_mut().push(row);
    }
}

/// History expander copy is plain text (`use-markup` off). Do not Pango-escape:
/// with markup off, `&amp;` shows as a literal.
pub(crate) fn history_expander_subtitle(subject: &str) -> &str {
    subject
}

pub(crate) fn commit_expander(
    commit: &CommitInfo,
    filled: &Rc<RefCell<HashSet<String>>>,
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
        filled,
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
                reload.preview.show_none();
                maybe_live_sidebar_switch(&reload);
                return;
            }
            row.add_css_class("commit-open");
            for other in reload.expanders.borrow().iter() {
                if other != row {
                    other.set_expanded(false);
                }
            }
            fill_expander(row, &commit_id, &short_id, &author_name, &filled, &reload);
            if let Some(commit) = reload
                .expanders
                .borrow()
                .iter()
                .position(|other| other == row)
            {
                let keep_file = reload
                    .history_cursor
                    .get()
                    .is_some_and(|cursor| cursor.commit == commit && cursor.file.is_some());
                if !keep_file {
                    reload
                        .history_cursor
                        .set(Some(HistoryCursor { commit, file: None }));
                }
            }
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
        reload
            .overlay
            .add_toast(adw::Toast::new("No repository is open."));
        return;
    };
    let files = match git::load_commit_files(&repo_path, commit_id) {
        Ok(files) => files,
        Err(err) => {
            reload.overlay.add_toast(adw::Toast::new(&format!(
                "Could not list commit files: {err}"
            )));
            return;
        }
    };
    let message = match git::load_commit_preview(&repo_path, commit_id) {
        Ok(preview) => preview.message,
        Err(err) => {
            reload.overlay.add_toast(adw::Toast::new(&format!(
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
                    reload.preview.show_sides(&sides);
                    reload.preview.present_hunk_toggle(false, sides.binary);
                }
                Err(err) => reload
                    .overlay
                    .add_toast(adw::Toast::new(&format!("Could not load file: {err}"))),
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

pub(crate) fn confirm_restore(
    trigger: &gtk::Button,
    repo_path: &Path,
    commit_id: &str,
    branch: Option<&str>,
    reload: &HistoryReload,
) {
    let Some(branch) = branch.map(str::to_owned) else {
        reload
            .overlay
            .add_toast(adw::Toast::new("No branch to restore."));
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
    let dialog = adw::AlertDialog::builder()
        .heading("Restore this commit?")
        .body(body)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("restore", "Restore");
    dialog.set_response_appearance("restore", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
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
                        reload.overlay.add_toast(adw::Toast::new(&toast));
                        reload_history_scope(&repo_path, &reload);
                    }
                    Err(err) => reload
                        .overlay
                        .add_toast(adw::Toast::new(&format!("Could not restore: {err}"))),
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
    use super::history_expander_subtitle;

    #[test]
    fn t9_ampersand_subject_stays_plain() {
        assert_eq!(history_expander_subtitle("APIs & AI"), "APIs & AI");
        assert_eq!(
            history_expander_subtitle("Roles & Responsibilities"),
            "Roles & Responsibilities"
        );
        assert_eq!(history_expander_subtitle("a < b"), "a < b");
        assert!(!history_expander_subtitle("APIs & AI").contains("&amp;"));
    }
}
