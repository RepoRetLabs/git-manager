//! Delete Repository… from the card menu.
//!
//! The folder goes to the system trash. GitHub is never contacted.
//! Archive & Close, when chosen, is the existing archive flow.

use std::path::{Path, PathBuf};

use adw::prelude::*;

use super::session::HistoryReload;
use super::{apply_confirm_keys, focus_dialog_entry, ConfirmDefault};
use crate::git::{self};
use crate::library::delete_copy::{self, DeleteStep, RepoCopies, TypeNameReason};
use crate::library::{self, NeedsWorkHint};
use crate::pack::manifest::ArchiveFreshness;
use gtk::prelude::IsA;

/// What the Delete button does after the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeleteChoice {
    /// Run Archive & Close, including its commit-first check.
    ArchiveAndClose,
    /// Move the folder to the system trash.
    Trash,
    /// The typed name did not match. Nothing is removed.
    Refuse,
}

/// Checked always archives. A last copy needs the exact name.
#[must_use]
pub(crate) fn delete_choice(
    checked: bool,
    step: DeleteStep,
    typed: &str,
    name: &str,
) -> DeleteChoice {
    if checked {
        DeleteChoice::ArchiveAndClose
    } else if step == DeleteStep::TypeName && !delete_copy::typed_name_allows_trash(typed, name) {
        DeleteChoice::Refuse
    } else {
        DeleteChoice::Trash
    }
}

/// Busy repository or a pack still writing.
#[must_use]
pub(crate) fn delete_refusal(repo_busy: bool, export_busy: bool) -> bool {
    repo_busy || delete_copy::delete_blocked_while_archiving(export_busy)
}

/// The card action is on only for a worktree that is not packing.
#[must_use]
pub(crate) fn delete_repository_enabled(has_target: bool, export_busy: bool) -> bool {
    has_target && !export_busy
}

/// Move a worktree to the trash through `trash`. A plain folder is refused.
pub(crate) fn trash_worktree_with(
    path: &Path,
    trash: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    if !delete_copy::deletion_trashes() || delete_copy::deletion_calls_github() {
        return Err("Delete is refused.".to_string());
    }
    if !library::is_worktree_dir(path) {
        return Err("Not a repository folder.".to_string());
    }
    let guard = crate::git::WorktreeOperationGuard::acquire(path, "trash worktree")
        .map_err(|err| err.to_string())?;
    if let Some(guard) = &guard {
        guard
            .verify("worktree changed before trash; inspect it before retrying")
            .map_err(|err| err.to_string())?;
    }
    let result = trash(path);
    if let (Err(trash_error), Some(guard)) = (&result, &guard) {
        if let Err(verify_error) =
            guard.verify("worktree may have changed during a failed trash operation")
        {
            return Err(format!("{trash_error}; {verify_error}"));
        }
    }
    result
}

/// Confirm, then trash the targeted worktree. Nothing is removed from GitHub.
pub(crate) fn present_delete_repository(reload: &HistoryReload) {
    let path = super::library_picker::repo_action_target(reload);
    let Some(path) = path else {
        return;
    };
    let repo_busy = super::repo_busy::refuse_if_busy(reload, &path);
    let export_busy = reload.export_busy.get();
    if delete_refusal(repo_busy, export_busy) {
        if !repo_busy && delete_copy::delete_blocked_while_archiving(export_busy) {
            reload.post_toast(adw::Toast::new(
                "An archive is still being written. Delete can run when it finishes.",
            ));
        }
        return;
    }
    let catalog = catalog_slugs(reload);
    let archive = stored_archive_for(reload, &path);
    let (copies, name) = delete_copy::worktree_delete_facts(&path, &catalog, archive);
    let uncommitted = worktree_uncommitted(&path);
    let step = delete_copy::worktree_delete_step(copies, uncommitted);
    let github = delete_copy::worktree_github_facts(&path, &catalog);
    let on_github = github.on_github;
    let reason = delete_copy::type_name_reason(copies, on_github, uncommitted);
    let view = DeleteBodyFacts {
        step,
        name,
        uncommitted,
        reason,
        copies,
        on_github,
    };
    present_delete_dialog(reload, path, view);
}

fn catalog_slugs(reload: &HistoryReload) -> Vec<String> {
    let repos = reload.github_repos.borrow();
    repos.iter().map(|repo| repo.slug()).collect()
}

fn stored_archive_for(reload: &HistoryReload, path: &Path) -> Option<ArchiveFreshness> {
    let center_open = reload.github_catalog_dialog.borrow().is_some();
    let stored = if center_open {
        let pane = reload.github_catalog_pane.borrow().clone();
        match pane {
            Some(pane) => pane.stored_freshness.borrow().clone(),
            None => None,
        }
    } else {
        reload.github_home.stored_freshness.borrow().clone()
    };
    stored
        .filter(|(have, _)| have == path)
        .map(|(_, state)| state)
}

fn worktree_uncommitted(path: &Path) -> bool {
    match git::load_status(path) {
        Ok(status) => matches!(
            NeedsWorkHint::from_status(&status),
            NeedsWorkHint::Dirty | NeedsWorkHint::Conflicted | NeedsWorkHint::Unborn
        ),
        Err(_) => true,
    }
}

/// Facts the Delete body is allowed to mention. Pure text; no GitHub call.
struct DeleteBodyFacts {
    step: DeleteStep,
    name: String,
    uncommitted: bool,
    reason: TypeNameReason,
    copies: RepoCopies,
    on_github: bool,
}

fn delete_body(view: &DeleteBodyFacts) -> String {
    let mut parts = Vec::new();
    if view.uncommitted {
        parts.push(
            "This repository has uncommitted changes. They go to the trash with the folder."
                .to_string(),
        );
    }
    match view.step {
        DeleteStep::ConfirmTrash => {
            let remain = match (view.copies.github, view.copies.archive) {
                (true, true) => "Copies remain on GitHub and in a current archive.",
                (true, false) => "A copy remains on GitHub.",
                (false, true) => "A current archive remains.",
                (false, false) => "",
            };
            if !remain.is_empty() {
                parts.push(remain.to_string());
            }
            parts.push("This moves the folder to the trash.".to_string());
        }
        DeleteStep::TypeName => {
            let name = &view.name;
            let line = match view.reason {
                TypeNameReason::OnlyCopy => {
                    format!("This is the only copy. Type {name} to move the folder to the trash.")
                }
                TypeNameReason::Uncommitted => format!(
                    "Those changes exist nowhere else. Type {name} to move the folder to the trash."
                ),
                TypeNameReason::Unpushed => format!(
                    "Some commits are not on GitHub yet. Type {name} to move the folder to the trash."
                ),
            };
            parts.push(line);
        }
    }
    if view.on_github {
        parts.push(
            "Nothing is removed from GitHub. You can clone it again from Repository Center, or delete it on GitHub yourself."
                .to_string(),
        );
    }
    parts.join(" ")
}

pub(crate) fn build_delete_repo_dialog(
    name: &str,
    body: &str,
    extra: &impl IsA<gtk::Widget>,
) -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading(format!("Delete {name}?"))
        .body(body)
        .extra_child(extra)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("delete", "Delete");
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog
}

/// The Delete dialog's extra child: the archive check and, on the
/// type-to-confirm step, the name field.
pub(crate) struct DeleteRepoFields {
    pub(crate) extra: gtk::Box,
    pub(crate) check: gtk::CheckButton,
    pub(crate) entry: Option<gtk::Entry>,
}

pub(crate) fn build_delete_repo_fields(name: &str, step: DeleteStep) -> DeleteRepoFields {
    let extra = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let check = gtk::CheckButton::builder()
        .label("Archive & Close before deleting")
        .active(false)
        .build();
    extra.append(&check);
    let typed_entry = if step == DeleteStep::TypeName {
        let entry = gtk::Entry::builder()
            .placeholder_text(name)
            .hexpand(true)
            .build();
        extra.append(&entry);
        let toggled = entry.clone();
        check.connect_toggled(move |check| {
            toggled.set_sensitive(!check.is_active());
        });
        Some(entry)
    } else {
        None
    };
    DeleteRepoFields {
        extra,
        check,
        entry: typed_entry,
    }
}

fn present_delete_dialog(reload: &HistoryReload, path: PathBuf, view: DeleteBodyFacts) {
    let step = view.step;
    let name = view.name.clone();
    let body = delete_body(&view);
    let DeleteRepoFields {
        extra,
        check,
        entry: typed_entry,
    } = build_delete_repo_fields(&name, step);
    let dialog = build_delete_repo_dialog(&name, &body, &extra);
    let focus_entry = typed_entry.clone();
    let reload_for_response = reload.clone();
    dialog.connect_response(None, move |_, response| {
        if response != "delete" {
            return;
        }
        let typed = typed_entry
            .as_ref()
            .map(|entry| entry.text().to_string())
            .unwrap_or_default();
        let checked = check.is_active();
        match delete_choice(checked, step, &typed, &name) {
            DeleteChoice::ArchiveAndClose => {
                super::library_picker::present_archive_for_path(
                    &reload_for_response,
                    path.clone(),
                    true,
                );
            }
            DeleteChoice::Refuse => {
                reload_for_response.post_toast(adw::Toast::new(
                    "Type the repository name to delete the last copy.",
                ));
            }
            DeleteChoice::Trash => {
                trash_chosen_repository(&reload_for_response, &path, &name);
            }
        }
    });
    dialog.present(Some(&reload.overlay));
    if let Some(entry) = focus_entry.as_ref() {
        focus_dialog_entry(&dialog, entry);
    }
}

fn trash_chosen_repository(reload: &HistoryReload, path: &Path, name: &str) {
    let repo_busy = super::repo_busy::refuse_if_busy(reload, path);
    let export_busy = reload.export_busy.get();
    if delete_refusal(repo_busy, export_busy) {
        if !repo_busy && delete_copy::delete_blocked_while_archiving(export_busy) {
            reload.post_toast(adw::Toast::new(
                "An archive is still being written. Delete can run when it finishes.",
            ));
        }
        return;
    }
    let opened = reload.opened_repo.borrow().clone();
    let closing_open = opened.as_deref() == Some(path);
    let editor_dirty = reload.editor.is_dirty();
    let decision = if closing_open {
        library::archive_write::verified_close(true, editor_dirty)
    } else {
        library::archive_write::verified_close(false, false)
    };
    match decision {
        library::archive_write::VerifiedClose::KeepOpen => {
            reload.post_toast(adw::Toast::new(
                "Save or undo your edits before deleting this repository.",
            ));
            return;
        }
        library::archive_write::VerifiedClose::UnloadThenTrash => {}
        library::archive_write::VerifiedClose::TrashOnly => {}
    }
    if !delete_copy::deletion_trashes() || delete_copy::deletion_calls_github() {
        return;
    }
    match trash_worktree_with(path, |path| {
        if decision == library::archive_write::VerifiedClose::UnloadThenTrash {
            super::files_tree::unload_repository(reload);
        }
        crate::host::linux::common::library::trash_path(path)
    }) {
        Ok(()) => {
            super::library_picker::fill_library(reload);
            super::library_picker::refresh_catalog_after_archive(reload);
            reload.post_toast(adw::Toast::new(&format!("Moved {name} to the trash.")));
        }
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!(
                "Could not move {name} to the trash: {err}"
            )));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body_of(view: DeleteBodyFacts) -> String {
        delete_body(&view)
    }

    fn view(
        step: DeleteStep,
        reason: TypeNameReason,
        github_copy: bool,
        archive: bool,
        on_github: bool,
        uncommitted: bool,
    ) -> DeleteBodyFacts {
        DeleteBodyFacts {
            step,
            name: "demo".to_string(),
            uncommitted,
            reason,
            copies: RepoCopies {
                github: github_copy,
                worktree: true,
                archive,
            },
            on_github,
        }
    }

    #[test]
    fn delete_body_names_the_reason() {
        let dirty = body_of(view(
            DeleteStep::TypeName,
            TypeNameReason::Uncommitted,
            false,
            false,
            true,
            true,
        ));
        assert!(dirty.contains(
            "This repository has uncommitted changes. They go to the trash with the folder."
        ));
        assert!(dirty.contains("Those changes exist nowhere else."));
        assert!(dirty.contains(
            "Nothing is removed from GitHub. You can clone it again from Repository Center, or delete it on GitHub yourself."
        ));
        assert!(!dirty.contains("only copy"));

        let github_clean = body_of(view(
            DeleteStep::ConfirmTrash,
            TypeNameReason::Unpushed,
            true,
            false,
            true,
            false,
        ));
        assert!(github_clean.contains("A copy remains on GitHub."));
        assert!(github_clean.contains(
            "You can clone it again from Repository Center, or delete it on GitHub yourself."
        ));

        let archive_only = body_of(view(
            DeleteStep::ConfirmTrash,
            TypeNameReason::Unpushed,
            false,
            true,
            false,
            false,
        ));
        assert!(archive_only.contains("A current archive remains."));
        assert!(!archive_only.to_ascii_lowercase().contains("github"));

        let only = body_of(view(
            DeleteStep::TypeName,
            TypeNameReason::OnlyCopy,
            false,
            false,
            false,
            false,
        ));
        assert!(only.contains("This is the only copy."));
        assert!(!only.to_ascii_lowercase().contains("github"));

        let unpushed = body_of(view(
            DeleteStep::TypeName,
            TypeNameReason::Unpushed,
            false,
            false,
            true,
            false,
        ));
        assert!(unpushed.contains("Some commits are not on GitHub yet."));
        assert!(!unpushed.contains("only copy"));

        for body in [dirty, github_clean, archive_only, only, unpushed] {
            let lower = body.to_ascii_lowercase();
            assert!(!lower.contains("http"), "{body}");
            assert!(!lower.contains("www."), "{body}");
            assert!(!lower.contains("github.com"), "{body}");
            assert!(!body.contains("://"), "{body}");
        }
    }

    #[test]
    fn typed_name_mismatch_does_not_trash() {
        assert_eq!(
            delete_choice(false, DeleteStep::TypeName, "Demo", "demo"),
            DeleteChoice::Refuse
        );
        assert_eq!(
            delete_choice(false, DeleteStep::TypeName, "demo", "demo"),
            DeleteChoice::Trash
        );
        assert_eq!(
            delete_choice(false, DeleteStep::ConfirmTrash, "", "demo"),
            DeleteChoice::Trash
        );
    }

    #[test]
    fn checked_runs_archive_and_close() {
        assert_eq!(
            delete_choice(true, DeleteStep::TypeName, "", "demo"),
            DeleteChoice::ArchiveAndClose
        );
        let src = include_str!("repo_delete.rs");
        let arm = src.find("DeleteChoice::ArchiveAndClose =>").expect("arm");
        let window = &src[arm..arm + 240];
        assert!(
            window.contains("present_archive_for_path("),
            "Archive & Close must reuse the existing flow"
        );
        assert!(
            window.contains("true"),
            "the archive call closes after the zip"
        );
    }

    #[test]
    fn busy_refuses_delete() {
        assert!(delete_refusal(true, false));
        assert!(delete_refusal(false, true));
        assert!(!delete_refusal(false, false));
        let src = include_str!("repo_delete.rs");
        for name in ["fn present_delete_repository", "fn trash_chosen_repository"] {
            let start = src.find(name).expect(name);
            let rest = &src[start + name.len()..];
            let end = rest.find("\nfn ").map(|at| start + name.len() + at);
            let body = &src[start..end.unwrap_or(src.len())];
            let busy_at = body.find("refuse_if_busy").expect(name);
            let export_at = body.find("export_busy").expect(name);
            if let Some(trash_at) = body.find("trash_worktree_with") {
                assert!(busy_at < trash_at && export_at < trash_at, "{name}");
            }
        }
        let present = src.find("fn present_delete_repository").expect("present");
        let trash_call = src.find("trash_worktree_with(path").expect("trash call");
        assert!(present < trash_call);
        let between = &src[present..trash_call];
        assert!(between.contains("refuse_if_busy"));
        assert!(between.contains("export_busy"));
    }

    #[test]
    fn trash_goes_through_the_trash_call() {
        let root = tempfile::tempdir().expect("temp");
        let work = root.path().join("demo");
        std::fs::create_dir(&work).expect("dir");
        git2::Repository::init(&work).expect("init");
        let mut seen = Vec::new();
        let result = trash_worktree_with(&work, |path| {
            seen.push(path.to_path_buf());
            Ok(())
        });
        assert!(result.is_ok());
        assert_eq!(seen, vec![work.clone()]);
        assert!(work.is_dir(), "the test closure must not remove the folder");

        let plain = root.path().join("plain");
        std::fs::create_dir(&plain).expect("plain");
        let mut called = false;
        let refused = trash_worktree_with(&plain, |_| {
            called = true;
            Ok(())
        });
        assert!(refused.is_err());
        assert!(!called);
        assert!(plain.is_dir());

        let src = include_str!("repo_delete.rs");
        assert!(src.contains("host::linux::common::library::trash_path"));
        assert_absent(src, &["remove_", "dir"]);
        assert_absent(src, &["remove_", "file"]);
        assert_absent(src, &["https:", "//"]);
    }

    fn assert_absent(src: &str, parts: &[&str]) {
        let needle = parts.concat();
        assert!(!src.contains(&needle), "{needle} must not appear");
    }

    #[test]
    fn no_delete_row_without_a_worktree() {
        let cloud = facts(false, true);
        let empty = facts(false, false);
        assert!(!crate::github::repo_panel_view(&cloud).overflow_visible);
        assert!(!crate::github::repo_panel_view(&empty).overflow_visible);
        assert!(!delete_repository_enabled(false, false));
        assert!(!delete_repository_enabled(false, true));
        assert!(delete_repository_enabled(true, false));
        let sidebar = include_str!("sidebar.rs");
        let freshness = include_str!("archive_freshness.rs");
        assert!(sidebar.contains("delete_repository_enabled"));
        assert!(freshness.contains("delete_repository_enabled"));
        assert!(sidebar.contains(".delete_repository"));
        assert!(freshness.contains(".delete_repository"));
    }

    fn facts(worktree: bool, cloud: bool) -> crate::github::RepoPanelFacts {
        crate::github::RepoPanelFacts {
            has_worktree: worktree,
            is_open: false,
            offer: crate::github::RepositoryRemoteOffer::CreateAndPush,
            linked: cloud,
            cloud_only: cloud,
            head_born: false,
            sync: None,
            ahead: 0,
            behind: 0,
            signed_in: cloud,
            inflight: crate::github::RepoInflight::Idle,
            archive: None,
            archive_offer: None,
            about_fetching: false,
            work: None,
        }
    }

    #[gtk::test]
    fn delete_row_is_last_and_red() {
        let menu = super::super::library_picker::repo_icon_overflow();
        let popover = menu.popover().expect("popover");
        let rows = popover.child().expect("rows");
        let last = last_child(&rows);
        let button = last.downcast::<gtk::Button>().expect("delete button");
        assert_eq!(
            button.action_name().as_deref(),
            Some("win.delete-repository")
        );
        assert_eq!(row_label(&button), "Delete Repository…");
        assert!(button.has_css_class("destructive-action"));
        assert_eq!(
            button.tooltip_text().as_deref(),
            Some("Move this repository's folder to the trash. Nothing is removed from GitHub.")
        );
        let clean = button
            .prev_sibling()
            .expect("clean")
            .downcast::<gtk::Button>()
            .expect("clean button");
        assert_eq!(row_label(&clean), "Clean…");
        let show = clean
            .prev_sibling()
            .expect("show")
            .downcast::<gtk::Button>()
            .expect("show button");
        assert_eq!(row_label(&show), "Show in Files");
        assert_eq!(
            show.action_name().as_deref(),
            Some("win.show-repo-in-files")
        );
        let export = show
            .prev_sibling()
            .expect("export")
            .downcast::<gtk::Button>()
            .expect("export button");
        assert_eq!(row_label(&export), "Export…");
        assert_eq!(
            menu.tooltip_text().as_deref(),
            Some("Icon, export, and delete options")
        );
    }

    fn last_child(widget: &gtk::Widget) -> gtk::Widget {
        let mut child = widget.first_child().expect("child");
        while let Some(next) = child.next_sibling() {
            child = next;
        }
        child
    }

    fn row_label(button: &gtk::Button) -> String {
        let row = button.child().expect("row");
        let mut child = row.first_child();
        while let Some(widget) = child {
            if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                return label.label().to_string();
            }
            child = widget.next_sibling();
        }
        String::new()
    }
}
