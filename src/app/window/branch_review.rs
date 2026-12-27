//! Title-bar worktree total: last commit, recent files, and the preview of every change.

use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;

use super::session::HistoryReload;
use super::{files_changes, history_list};
use crate::git::{self, WorktreeFileDiff, WorktreeReview};

/// One width for the title-bar panel. Paths truncate inside it.
pub(crate) const BRANCH_REVIEW_WIDTH: i32 = 420;
/// Age column, wide enough for “Yesterday” and “N days ago”.
const AGE_CHARS: i32 = 12;

pub(crate) fn bind_branch_review(reload: &HistoryReload) {
    let click = gtk::GestureClick::new();
    click.set_button(1);
    let open = reload.clone();
    click.connect_released(move |_, n_press, _, _| {
        if n_press != 1 {
            return;
        }
        open_branch_review(&open);
    });
    reload.branch_diff.add_controller(click);
    reload.branch_diff.set_focusable(true);
    let key = gtk::EventControllerKey::new();
    let open = reload.clone();
    key.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::Return
            || key == gtk::gdk::Key::KP_Enter
            || key == gtk::gdk::Key::space
        {
            open_branch_review(&open);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    reload.branch_diff.add_controller(key);
}

pub(crate) fn install_branch_review(
    reload: &HistoryReload,
    review: WorktreeReview,
    branch: Option<String>,
    detached: bool,
) {
    let total = (review.added, review.deleted);
    *reload.branch_review.borrow_mut() = Some(review);
    *reload.review_branch.borrow_mut() = branch;
    reload.review_detached.set(detached);
    files_changes::show_branch_line_total(reload, Some(total));
    refill_branch_review(reload);
    if worktree_review_open(reload) {
        present_all_changes(reload);
    }
}

pub(crate) fn clear_branch_review(reload: &HistoryReload) {
    reload.branch_popover.popdown();
    reload.branch_review.borrow_mut().take();
    reload.review_branch.borrow_mut().take();
    reload.review_detached.set(false);
    refill_branch_review(reload);
    if worktree_review_open(reload) {
        reload.preview.show_none();
    }
}

pub(crate) fn worktree_review_open(reload: &HistoryReload) -> bool {
    reload.preview.stack.visible_child_name().as_deref() == Some("review")
}

pub(crate) fn present_all_changes(reload: &HistoryReload) {
    let review = reload.branch_review.borrow().clone();
    let Some(review) = review else {
        return;
    };
    reload.branch_popover.popdown();
    reload.content_host.set_visible_child_name("preview");
    reload
        .preview
        .show_worktree_review(&review_page(reload, &review));
}

fn open_branch_review(reload: &HistoryReload) {
    if !reload.branch_diff.get_visible() {
        return;
    }
    refill_branch_review(reload);
    reload.branch_popover.popup();
}

fn refill_branch_review(reload: &HistoryReload) {
    let host = &reload.branch_review_host;
    while let Some(child) = host.first_child() {
        host.remove(&child);
    }
    host.set_width_request(BRANCH_REVIEW_WIDTH);
    let review = reload.branch_review.borrow().clone();
    let Some(review) = review else {
        return;
    };
    let (add_width, del_width) = files_changes::line_count_column_widths(
        std::iter::once((review.added, review.deleted)).chain(
            review
                .files
                .iter()
                .filter(|file| !file.binary)
                .map(|file| (file.added, file.deleted)),
        ),
    );
    host.append(&commit_head(reload, &review));
    if review_has_no_changes(&review) {
        host.append(&clean_note());
        return;
    }
    host.append(&all_changes_row(reload, &review, add_width, del_width));
    let files = gtk::Box::new(gtk::Orientation::Vertical, 0);
    for file in &review.files {
        files.append(&file_row(reload, file, add_width, del_width));
    }
    let scroll = gtk::ScrolledWindow::builder()
        .child(&files)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .propagate_natural_width(false)
        .max_content_height(320)
        .min_content_width(BRANCH_REVIEW_WIDTH)
        .build();
    scroll.set_width_request(BRANCH_REVIEW_WIDTH);
    host.append(&scroll);
    if review.conflicts > 0 {
        host.append(&conflict_note(review.conflicts));
    }
}

fn review_has_no_changes(review: &WorktreeReview) -> bool {
    review.added == 0 && review.deleted == 0 && review.files.is_empty()
}

fn last_commit_line(review: &WorktreeReview) -> String {
    match review.time_seconds {
        Some(seconds) => format!("Last commit: {}", history_list::format_commit_time(seconds)),
        None => "Last commit: No commits yet".to_string(),
    }
}

/// Clipboard text for a worktree that matches the last commit.
/// An empty commit id or subject is left out. Does not read git.
pub(crate) fn repository_summary(
    repo: &std::path::Path,
    home: Option<&std::path::Path>,
    branch: Option<&str>,
    detached: bool,
    review: &WorktreeReview,
) -> String {
    let mut lines = vec![format!(
        "Repository: {}",
        crate::workdir::home_dot_path(repo, home)
    )];
    if detached {
        lines.push("Branch: Detached".to_string());
    } else if let Some(name) = branch.filter(|name| !name.is_empty()) {
        lines.push(format!("Branch: {name}"));
    } else {
        lines.push("Branch: No branch".to_string());
    }
    lines.push(last_commit_line(review));
    if !review.commit_id.is_empty() {
        lines.push(review.commit_id.clone());
    }
    if !review.subject.is_empty() {
        lines.push(review.subject.clone());
    }
    lines.push("Clean".to_string());
    lines.join("\n")
}

fn commit_head(reload: &HistoryReload, review: &WorktreeReview) -> gtk::Box {
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    head.set_margin_top(10);
    head.set_margin_start(12);
    head.set_margin_end(8);
    head.set_margin_bottom(8);
    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text.set_hexpand(true);
    text.set_halign(gtk::Align::Start);
    let when_text = last_commit_line(review);
    let when = gtk::Label::builder()
        .label(&when_text)
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .max_width_chars(32)
        .css_classes(["branch-review-when"])
        .build();
    let subject = gtk::Label::builder()
        .label(&review.subject)
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .max_width_chars(32)
        .css_classes(["caption", "dim-label", "branch-review-subject"])
        .build();
    subject.set_visible(!review.subject.is_empty());
    let facts = gtk::Box::new(gtk::Orientation::Vertical, 0);
    facts.append(&when);
    facts.append(&subject);
    let open = row_button("branch-review-commit");
    open.set_hexpand(true);
    open.set_halign(gtk::Align::Start);
    open.set_tooltip_text(Some("Show in History"));
    open.set_sensitive(!review.commit_id.is_empty());
    open.set_child(Some(&facts));
    let reload_open = reload.clone();
    open.connect_clicked(move |_| open_last_commit(&reload_open));
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    line.append(&open);
    if !review.short_id.is_empty() {
        line.append(&commit_id_button(&review.commit_id, &review.short_id));
    }
    text.append(&line);
    head.append(&text);
    head.append(&copy_button(reload));
    head
}

fn open_last_commit(reload: &HistoryReload) {
    let id = reload
        .branch_review
        .borrow()
        .as_ref()
        .map(|review| review.commit_id.clone())
        .unwrap_or_default();
    if id.is_empty() {
        return;
    }
    reload.branch_popover.popdown();
    history_list::open_history_commit(reload, &id);
}

fn commit_id_button(commit_id: &str, short_id: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .label(short_id)
        .has_frame(false)
        .css_classes(["flat", "commit-hash", "monospace"])
        .tooltip_text("Copy commit id")
        .build();
    let full_id = commit_id.to_string();
    let short = short_id.to_string();
    button.connect_clicked(move |button| {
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
    button
}

fn copy_button(reload: &HistoryReload) -> gtk::Button {
    let summary = reload
        .branch_review
        .borrow()
        .as_ref()
        .is_some_and(review_has_no_changes);
    let button = gtk::Button::new();
    button.set_has_frame(false);
    button.add_css_class("flat");
    button.add_css_class("branch-review-copy");
    button.set_tooltip_text(Some(if summary {
        "Copy repository summary"
    } else {
        "Copy the diff"
    }));
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.append(&gtk::Image::from_icon_name("edit-copy-symbolic"));
    let label = gtk::Label::new(Some(if summary { "Copy summary" } else { "Copy" }));
    label.add_css_class("branch-review-copy-label");
    row.append(&label);
    button.set_child(Some(&row));
    let reload = reload.clone();
    button.connect_clicked(move |button| {
        let review = reload.branch_review.borrow().clone();
        let text = match &review {
            Some(review) if review_has_no_changes(review) => clipboard_summary(&reload, review),
            Some(review) => review.diff_text.clone(),
            None => String::new(),
        };
        if let Some(display) = gtk::gdk::Display::default() {
            display.clipboard().set_text(&text);
        }
        if let Some(copy_label) = button
            .first_child()
            .and_then(|child| child.last_child())
            .and_then(|widget| widget.downcast::<gtk::Label>().ok())
        {
            copy_label.set_label("Copied");
        }
    });
    button
}

fn all_changes_row(
    reload: &HistoryReload,
    review: &WorktreeReview,
    add_width: i32,
    del_width: i32,
) -> gtk::Button {
    let button = row_button("branch-review-all");
    let (row, name) = metric_row(
        "All changes",
        "branch-review-all",
        "",
        Some((review.added, review.deleted)),
        add_width,
        del_width,
    );
    row.prepend(&review_icon_gap());
    show_full_text_when_cut(&button, &name, "All changes");
    button.set_child(Some(&row));
    let reload = reload.clone();
    button.connect_clicked(move |_| present_all_changes(&reload));
    button
}

fn file_row(
    reload: &HistoryReload,
    file: &WorktreeFileDiff,
    add_width: i32,
    del_width: i32,
) -> gtk::Button {
    let button = row_button("branch-review-file");
    let counts = (!file.binary).then_some((file.added, file.deleted));
    let (row, name) = metric_row(
        &file.path,
        "branch-review-path",
        &edit_age_now(file.edited),
        counts,
        add_width,
        del_width,
    );
    row.prepend(&files_changes::change_file_icon(&file.path));
    show_full_text_when_cut(&button, &name, &file.path);
    button.set_child(Some(&row));
    let path = file.path.clone();
    let reload = reload.clone();
    button.connect_clicked(move |_| open_review_path(&reload, &path));
    button
}

fn metric_row(
    title: &str,
    class: &str,
    age_text: &str,
    counts: Option<(u32, u32)>,
    add_width: i32,
    del_width: i32,
) -> (gtk::Box, gtk::Label) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let name = gtk::Label::builder()
        .label(title)
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .max_width_chars(24)
        .css_classes([class])
        .build();
    let age = gtk::Label::builder()
        .label(age_text)
        .xalign(1.0)
        .width_chars(AGE_CHARS)
        .css_classes(["caption", "dim-label", "branch-review-age"])
        .build();
    age.set_width_chars(AGE_CHARS);
    row.append(&name);
    row.append(&age);
    row.append(&count_marks(counts, add_width, del_width));
    (row, name)
}

fn show_full_text_when_cut(button: &gtk::Button, label: &gtk::Label, full: &str) {
    let label = label.clone();
    let full = full.to_string();
    button.set_has_tooltip(true);
    button.connect_query_tooltip(move |_, _, _, _, tooltip| {
        if !label.layout().is_ellipsized() {
            return false;
        }
        tooltip.set_text(Some(&full));
        true
    });
}

fn row_button(class: &str) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_has_frame(false);
    button.add_css_class("flat");
    button.add_css_class(class);
    button
}

fn count_marks(counts: Option<(u32, u32)>, add_width: i32, del_width: i32) -> gtk::Box {
    let marks = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    marks.add_css_class("change-line-stats");
    let (add_text, del_text) = match counts {
        Some((added, deleted)) => (format!("+{added}"), format!("-{deleted}")),
        None => (String::new(), String::new()),
    };
    let add = gtk::Label::new(Some(&add_text));
    add.add_css_class("change-line-add");
    add.set_width_chars(add_width);
    add.set_xalign(1.0);
    let slash = gtk::Label::new(Some("/"));
    slash.add_css_class("change-line-slash");
    if counts.is_none() {
        marks.set_opacity(0.0);
    }
    let del = gtk::Label::new(Some(&del_text));
    del.add_css_class("change-line-del");
    del.set_width_chars(del_width);
    del.set_xalign(1.0);
    for label in [&add, &slash, &del] {
        label.set_can_target(false);
    }
    marks.append(&add);
    marks.append(&slash);
    marks.append(&del);
    marks
}

fn clipboard_summary(reload: &HistoryReload, review: &WorktreeReview) -> String {
    let path = reload.opened_repo.borrow().clone();
    let branch = reload.review_branch.borrow().clone();
    let detached = reload.review_detached.get();
    let home = std::env::var_os("HOME");
    let path = path.unwrap_or_default();
    repository_summary(
        &path,
        home.as_deref().map(std::path::Path::new),
        branch.as_deref(),
        detached,
        review,
    )
}

fn clean_note() -> gtk::Label {
    let label = gtk::Label::builder()
        .label("No uncommitted changes.")
        .xalign(0.0)
        .css_classes(["branch-review-empty"])
        .build();
    label.set_margin_start(12);
    label.set_margin_end(12);
    label.set_margin_top(6);
    label.set_margin_bottom(10);
    label
}

fn conflict_note(conflicts: usize) -> gtk::Label {
    let word = if conflicts == 1 {
        "conflict is"
    } else {
        "conflicts are"
    };
    let label = gtk::Label::builder()
        .label(format!("{conflicts} {word} left out of this total"))
        .xalign(0.0)
        .css_classes(["caption", "dim-label", "branch-review-conflicts"])
        .build();
    label.set_margin_start(12);
    label.set_margin_end(12);
    label.set_margin_top(6);
    label.set_margin_bottom(10);
    label
}

fn edit_age_now(edited: i64) -> String {
    let now = glib::DateTime::now_local()
        .ok()
        .map(|time| time.to_unix())
        .unwrap_or(0);
    git::edit_age(now, edited)
}

fn review_icon_gap() -> gtk::Image {
    let icon = gtk::Image::from_icon_name("text-x-generic-symbolic");
    icon.set_pixel_size(16);
    icon.set_opacity(0.0);
    icon
}

/// Which GitHub row a panel path opens. Unstaged wins when both sides changed.
/// A conflicted side is not a row in this panel.
pub(crate) fn review_open_side(entry: &git::StatusEntry) -> Option<git::StatusSide> {
    let unstaged = entry
        .unstaged
        .filter(|kind| *kind != git::StatusKind::Conflicted);
    let staged = entry
        .staged
        .filter(|kind| *kind != git::StatusKind::Conflicted);
    if unstaged.is_some() {
        Some(git::StatusSide::Unstaged)
    } else if staged.is_some() {
        Some(git::StatusSide::Staged)
    } else {
        None
    }
}

fn github_change_for_path(reload: &HistoryReload, path: &str) -> Option<(String, git::StatusSide)> {
    let status = {
        let held = reload.changes.last.borrow();
        held.clone()
    }?;
    if let Some(entry) = status.entries.iter().find(|entry| entry.path == path) {
        return review_open_side(entry).map(|side| (entry.path.clone(), side));
    }
    let entry = status
        .entries
        .iter()
        .find(|entry| entry.renamed_from.as_deref() == Some(path))?;
    review_open_side(entry).map(|side| (entry.path.clone(), side))
}

pub(crate) fn finish_review_file(reload: &HistoryReload, path: &str) {
    let Some((path, side)) = github_change_for_path(reload, path) else {
        return;
    };
    reload.preview.arm_show_line_changes();
    super::activate_changes_file(reload, &path, side);
}

fn open_review_path(reload: &HistoryReload, path: &str) {
    reload.branch_popover.popdown();
    let path = path.to_string();
    if super::editor_needs_leave(reload) {
        super::request_leave_editor(reload, super::PendingLeave::ShowGithubChange { path });
        return;
    }
    super::show_github_change(reload, &path);
}

fn review_page(reload: &HistoryReload, review: &WorktreeReview) -> gtk::Box {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 12);
    page.add_css_class("branch-review");
    page.set_margin_top(12);
    page.set_margin_bottom(12);
    page.set_margin_start(12);
    page.set_margin_end(12);
    for file in &review.files {
        page.append(&review_section(reload, file));
    }
    if review.conflicts > 0 {
        page.append(&conflict_note(review.conflicts));
    }
    page
}

fn review_section(reload: &HistoryReload, file: &WorktreeFileDiff) -> gtk::Box {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let fold = gtk::ToggleButton::builder()
        .icon_name("pan-down-symbolic")
        .has_frame(false)
        .css_classes(["flat", "branch-review-fold"])
        .tooltip_text("Collapse")
        .build();
    let path = file.path.clone();
    let name = gtk::Label::builder()
        .label(&file.path)
        .xalign(0.0)
        .css_classes(["branch-review-path"])
        .build();
    let open = gtk::Button::new();
    open.set_has_frame(false);
    open.add_css_class("flat");
    open.set_hexpand(true);
    open.set_halign(gtk::Align::Start);
    open.set_child(Some(&name));
    let reload_open = reload.clone();
    open.connect_clicked(move |_| open_review_path(&reload_open, &path));
    head.append(&fold);
    head.append(&open);
    if !file.binary {
        let (add_width, del_width) =
            files_changes::line_count_column_widths(std::iter::once((file.added, file.deleted)));
        head.append(&count_marks(
            Some((file.added, file.deleted)),
            add_width,
            del_width,
        ));
    }
    let body = if file.binary {
        let binary = gtk::Label::builder()
            .label("Binary file")
            .xalign(0.0)
            .css_classes(["caption", "dim-label"])
            .build();
        binary.upcast::<gtk::Widget>()
    } else {
        let text = capped_patch(&file.patch);
        let patch = gtk::Label::builder()
            .label(&text)
            .xalign(0.0)
            .yalign(0.0)
            .selectable(true)
            .css_classes(["monospace", "branch-review-patch"])
            .build();
        patch.set_wrap(false);
        patch.upcast::<gtk::Widget>()
    };
    let body_hide = body.clone();
    fold.connect_toggled(move |button| {
        let closed = button.is_active();
        body_hide.set_visible(!closed);
        button.set_icon_name(if closed {
            "pan-end-symbolic"
        } else {
            "pan-down-symbolic"
        });
        button.set_tooltip_text(Some(if closed { "Expand" } else { "Collapse" }));
    });
    section.append(&head);
    section.append(&body);
    section
}

fn capped_patch(patch: &str) -> String {
    const CAP: usize = 200_000;
    if patch.len() <= CAP {
        return patch.to_string();
    }
    let mut end = CAP;
    while !patch.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n… The rest is in Copy.", &patch[..end])
}

#[cfg(test)]
mod tests {
    use super::super::sidebar::paint_github_tab_preview;
    use super::*;

    fn sample() -> WorktreeReview {
        WorktreeReview {
            added: 3,
            deleted: 1,
            conflicts: 2,
            time_seconds: Some(1_700_000_000),
            commit_id: "a4c91e2aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            short_id: "a4c91e2".into(),
            subject: "Window the changes list".into(),
            diff_text: "diff --git a/other.txt\n+x\n".into(),
            files: vec![
                WorktreeFileDiff {
                    path: "other.txt".into(),
                    added: 2,
                    deleted: 0,
                    binary: false,
                    edited: 1_700_003_600,
                    patch: "diff --git a/other.txt\n+x\n".into(),
                },
                WorktreeFileDiff {
                    path: "note.txt".into(),
                    added: 1,
                    deleted: 1,
                    binary: false,
                    edited: 1_700_000_000,
                    patch: "diff --git a/note.txt\n+C\n".into(),
                },
            ],
        }
    }

    fn host_label_texts(root: &impl IsA<gtk::Widget>) -> Vec<String> {
        let mut out = Vec::new();
        fn walk(widget: &gtk::Widget, out: &mut Vec<String>) {
            if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                out.push(label.text().to_string());
            }
            let mut child = widget.first_child();
            while let Some(node) = child {
                walk(&node, out);
                child = node.next_sibling();
            }
        }
        walk(root.upcast_ref(), &mut out);
        out
    }

    fn label_width_chars(root: &impl IsA<gtk::Widget>, class: &str) -> Vec<i32> {
        let mut out = Vec::new();
        fn walk(widget: &gtk::Widget, class: &str, out: &mut Vec<i32>) {
            if widget.has_css_class(class) {
                if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                    out.push(label.width_chars());
                }
            }
            let mut child = widget.first_child();
            while let Some(node) = child {
                walk(&node, class, out);
                child = node.next_sibling();
            }
        }
        walk(root.upcast_ref(), class, &mut out);
        out
    }

    fn button_with_class(root: &impl IsA<gtk::Widget>, class: &str) -> Option<gtk::Button> {
        fn walk(widget: &gtk::Widget, class: &str) -> Option<gtk::Button> {
            if widget.has_css_class(class) {
                if let Some(button) = widget.downcast_ref::<gtk::Button>() {
                    return Some(button.clone());
                }
            }
            let mut child = widget.first_child();
            while let Some(node) = child {
                if let Some(found) = walk(&node, class) {
                    return Some(found);
                }
                child = node.next_sibling();
            }
            None
        }
        walk(root.upcast_ref(), class)
    }

    fn labels(root: &gtk::Widget, class: &str) -> Vec<String> {
        let mut out = Vec::new();
        fn walk(widget: &gtk::Widget, class: &str, out: &mut Vec<String>) {
            if widget.has_css_class(class) {
                if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                    out.push(label.text().to_string());
                }
            }
            let mut child = widget.first_child();
            while let Some(node) = child {
                walk(&node, class, out);
                child = node.next_sibling();
            }
        }
        walk(root, class, &mut out);
        out
    }

    #[test]
    fn review_open_side_prefers_the_worktree_copy() {
        fn entry(
            unstaged: Option<crate::git::StatusKind>,
            staged: Option<crate::git::StatusKind>,
        ) -> crate::git::StatusEntry {
            crate::git::StatusEntry {
                path: "note.txt".into(),
                unstaged,
                staged,
                renamed_from: None,
            }
        }
        assert_eq!(
            review_open_side(&entry(
                Some(crate::git::StatusKind::Modified),
                Some(crate::git::StatusKind::Modified)
            )),
            Some(crate::git::StatusSide::Unstaged),
            "a file changed on both sides opens the worktree copy"
        );
        assert_eq!(
            review_open_side(&entry(None, Some(crate::git::StatusKind::Added))),
            Some(crate::git::StatusSide::Staged)
        );
        assert_eq!(
            review_open_side(&entry(Some(crate::git::StatusKind::Conflicted), None)),
            None
        );
    }

    #[test]
    fn review_file_opens_on_github_with_line_changes() {
        const SRC: &str = include_str!("branch_review.rs");
        let open = SRC.find("fn open_review_path").expect("open");
        let next = SRC[open + 1..]
            .find("\nfn ")
            .map(|at| open + 1 + at)
            .unwrap_or(SRC.len());
        let body = &SRC[open..next];
        assert!(
            body.contains("ShowGithubChange"),
            "a path from the panel must open on GitHub"
        );
        assert!(
            SRC.contains("arm_show_line_changes("),
            "opening a path must turn Show line changes on"
        );
        assert!(
            !body.contains("reveal_tree_path"),
            "a path must not open on Files"
        );
        assert!(
            SRC.contains("change_file_icon("),
            "each file row must use the shared file icon"
        );
    }

    #[gtk::test]
    fn branch_review_file_row_shows_the_file_icon() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        install_branch_review(&reload, sample(), None, false);
        let button =
            button_with_class(&reload.branch_review_host, "branch-review-file").expect("file row");
        assert!(
            has_image(&button),
            "the file row shows the same kind of icon as the rest of the app"
        );
    }

    fn has_image(root: &impl IsA<gtk::Widget>) -> bool {
        fn walk(widget: &gtk::Widget) -> bool {
            if widget.downcast_ref::<gtk::Image>().is_some() {
                return true;
            }
            let mut child = widget.first_child();
            while let Some(node) = child {
                if walk(&node) {
                    return true;
                }
                child = node.next_sibling();
            }
            false
        }
        walk(root.upcast_ref())
    }

    #[gtk::test]
    fn branch_review_shows_all_changes_and_the_newest_file_first() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        install_branch_review(&reload, sample(), None, false);
        assert!(
            labels(reload.branch_review_host.upcast_ref(), "branch-review-all")
                .iter()
                .any(|text| text == "All changes")
        );
        assert!(labels(
            reload.branch_review_host.upcast_ref(),
            "branch-review-copy-label"
        )
        .iter()
        .any(|text| text == "Copy"));
        assert_eq!(
            labels(reload.branch_review_host.upcast_ref(), "branch-review-path"),
            vec!["other.txt".to_string(), "note.txt".to_string()]
        );
        assert!(labels(
            reload.branch_review_host.upcast_ref(),
            "branch-review-conflicts"
        )
        .iter()
        .any(|text| text == "2 conflicts are left out of this total"));
        let when = labels(reload.branch_review_host.upcast_ref(), "branch-review-when");
        assert!(
            when.iter().any(|text| text.starts_with("Last commit:")),
            "the date is labeled, got {when:?}"
        );
        assert!(
            when.iter().all(|text| !text.contains("a4c91e2")),
            "the short id is its own control, got {when:?}"
        );
        let hash = button_with_class(&reload.branch_review_host, "commit-hash")
            .expect("the short id copies like History");
        assert_eq!(hash.label().as_deref(), Some("a4c91e2"));
        hash.emit_clicked();
        assert_eq!(hash.label().as_deref(), Some("Copied"));
        let open = button_with_class(&reload.branch_review_host, "branch-review-commit")
            .expect("the last commit opens History");
        open.emit_clicked();
        assert_eq!(
            reload.changes.tab.get(),
            crate::workdir::RepoTab::History,
            "choosing the last commit opens History"
        );
        assert_eq!(
            reload.history_reveal_id.borrow().as_deref(),
            Some("a4c91e2aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        let headings = labels(reload.branch_review_host.upcast_ref(), "branch-review-all");
        assert_eq!(
            headings
                .iter()
                .filter(|text| *text == "All changes")
                .count(),
            1,
            "All changes is the one list heading, got {headings:?}"
        );
        assert!(
            !host_label_texts(&reload.branch_review_host)
                .iter()
                .any(|text| text == "Recent changes"),
            "Recent changes is not a second copy of All changes"
        );
        assert_eq!(
            reload.branch_review_host.width_request(),
            BRANCH_REVIEW_WIDTH,
            "the panel keeps one width"
        );
        let add_widths = label_width_chars(&reload.branch_review_host, "change-line-add");
        let del_widths = label_width_chars(&reload.branch_review_host, "change-line-del");
        assert!(
            add_widths.len() >= 3 && add_widths.windows(2).all(|pair| pair[0] == pair[1]),
            "added figures share one column, got {add_widths:?}"
        );
        assert!(
            del_widths.len() >= 3 && del_widths.windows(2).all(|pair| pair[0] == pair[1]),
            "removed figures share one column, got {del_widths:?}"
        );
        present_all_changes(&reload);
        assert_eq!(
            reload.content_host.visible_child_name().as_deref(),
            Some("preview")
        );
        assert_eq!(
            reload.preview.stack.visible_child_name().as_deref(),
            Some("review")
        );
        assert_eq!(
            labels(
                reload.preview.review_host.upcast_ref(),
                "branch-review-path"
            ),
            vec!["other.txt".to_string(), "note.txt".to_string()]
        );
        let status = git::WorktreeStatus {
            entries: vec![git::StatusEntry {
                path: "note.txt".into(),
                staged: None,
                unstaged: Some(git::StatusKind::Modified),
                renamed_from: None,
            }],
            branch: Some("main".into()),
            detached: false,
            unborn: false,
            disk_stamps: Vec::new(),
        };
        paint_github_tab_preview(&reload, &status);
        assert_eq!(
            reload.preview.stack.visible_child_name().as_deref(),
            Some("review"),
            "a status refresh leaves All changes in the preview"
        );
    }

    #[test]
    fn clone_title_uses_the_commit_day() {
        assert_eq!(
            files_changes::clone_commit_day(Some("2026-12-26T21:11:28+00:00")),
            Some("2026-12-26")
        );
        assert_eq!(files_changes::clone_commit_day(Some("yesterday")), None);
        assert_eq!(
            files_changes::linked_clean_caption(true, Some("2026-12-26")),
            "2026-12-26"
        );
        assert_eq!(
            files_changes::linked_clean_caption(false, Some("2026-12-26")),
            "Clean"
        );
        assert_eq!(files_changes::linked_clean_caption(true, None), "Clean");
    }

    #[gtk::test]
    fn clean_worktree_keeps_the_title_bar_slot() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        *reload.opened_repo.borrow_mut() = Some(std::path::PathBuf::from("/tmp/repo"));
        files_changes::show_branch_line_total(&reload, Some((0, 0)));
        let slot = host_label_texts(&reload.branch_diff);
        assert!(
            reload.branch_diff.get_visible()
                && reload.branch_diff.tooltip_text().as_deref()
                    == Some("Worktree matches the last commit")
                && slot.iter().any(|text| text == "Clean"),
            "a clean worktree hides the title-bar total"
        );
        install_branch_review(
            &reload,
            WorktreeReview {
                added: 0,
                deleted: 0,
                conflicts: 0,
                time_seconds: Some(1_700_000_000),
                commit_id: "a4c91e2aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                short_id: "a4c91e2".into(),
                subject: "Window the changes list".into(),
                files: Vec::new(),
                diff_text: String::new(),
            },
            Some("main".into()),
            false,
        );
        assert_eq!(
            labels(
                reload.branch_review_host.upcast_ref(),
                "branch-review-copy-label"
            ),
            vec!["Copy summary".to_string()]
        );
        let panel = host_label_texts(&reload.branch_review_host);
        assert!(
            panel.iter().any(|text| text == "No uncommitted changes."),
            "a clean panel names the empty worktree, got {panel:?}"
        );
        assert!(
            !panel.iter().any(|text| text == "All changes"),
            "a clean panel must not list All changes, got {panel:?}"
        );
    }

    #[test]
    fn clean_worktree_keeps_the_title_bar_slot_summary() {
        let home = std::path::Path::new("/home/stubb");
        let repo = std::path::Path::new("/home/stubb/repo");
        let review = WorktreeReview {
            added: 0,
            deleted: 0,
            conflicts: 0,
            time_seconds: Some(1_700_000_000),
            commit_id: "a4c91e2aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            short_id: "a4c91e2".into(),
            subject: "Window the changes list".into(),
            files: Vec::new(),
            diff_text: String::new(),
        };
        let when = last_commit_line(&review);
        let text = repository_summary(repo, Some(home), Some("main"), false, &review);
        assert_eq!(
            text,
            format!(
                "Repository: ./repo\nBranch: main\n{when}\n{}\n{}\nClean",
                review.commit_id, review.subject
            )
        );
        let mut empty = review.clone();
        empty.commit_id.clear();
        empty.subject.clear();
        assert_eq!(
            repository_summary(repo, Some(home), Some("main"), false, &empty),
            format!(
                "Repository: ./repo\nBranch: main\n{}\nClean",
                last_commit_line(&empty)
            )
        );
        let detached = repository_summary(repo, Some(home), None, true, &review);
        assert!(
            detached.lines().any(|line| line == "Branch: Detached"),
            "detached is its own word, got {detached}"
        );
        assert!(!detached.contains("No branch"));
        let missing = repository_summary(repo, Some(home), None, false, &review);
        assert!(
            missing.lines().any(|line| line == "Branch: No branch"),
            "a missing branch reads No branch, got {missing}"
        );
    }
}
