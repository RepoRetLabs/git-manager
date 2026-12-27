//! Confirm dialog defaults.
//!
//! Enter runs the safe action, or stays on Cancel. Escape always cancels.
//! Arrow keys and Tab are the toolkit's own focus movement. A narrow window
//! stacks the buttons, so Up and Down move between them. Tab works in both
//! layouts. There is no custom key handler.

use adw::prelude::*;
use gtk::glib;
use gtk::prelude::{EditableExt, IsA, WidgetExt};

/// Which response Enter runs.
pub(crate) enum ConfirmDefault {
    /// The safe action. `id` matches `add_response`.
    Main(&'static str),
    /// Leave the destructive action off Enter.
    Cancel,
}

/// Enter runs `Main`, or stays on Cancel. Escape always cancels.
pub(crate) fn apply_confirm_keys(dialog: &adw::AlertDialog, default: ConfirmDefault) {
    let id = match default {
        ConfirmDefault::Main(id) => id,
        ConfirmDefault::Cancel => "cancel",
    };
    dialog.set_default_response(Some(id));
    dialog.set_close_response("cancel");
}

/// No text is selected when the dialog opens. A later focus still selects.
pub(crate) fn clear_selection_on_open(widget: &impl IsA<gtk::Widget>) {
    let widget = widget.clone().upcast::<gtk::Widget>();
    widget.connect_map(move |widget| {
        let widget = widget.clone();
        glib::idle_add_local_once(move || clear_mapped_selection(&widget));
    });
}

fn clear_mapped_selection(widget: &gtk::Widget) {
    if let Some(entry) = widget.downcast_ref::<gtk::Entry>() {
        let end = i32::try_from(entry.text().chars().count()).unwrap_or(0);
        entry.select_region(end, end);
        return;
    }
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        label.select_region(0, 0);
    }
}

/// Put the caret in the field when the dialog opens.
pub(crate) fn focus_dialog_entry(dialog: &adw::AlertDialog, entry: &gtk::Entry) {
    dialog.set_focus(Some(entry));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(default: ConfirmDefault) -> adw::AlertDialog {
        let dialog = adw::AlertDialog::builder()
            .heading("Heading")
            .body("Body")
            .build();
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("save", "Save anyway");
        apply_confirm_keys(&dialog, default);
        dialog
    }

    #[gtk::test]
    fn main_default_sets_the_main_button() {
        let _ = adw::init();
        let dialog = sample(ConfirmDefault::Main("save"));
        assert_eq!(dialog.default_response().as_deref(), Some("save"));
        assert_eq!(dialog.close_response().as_str(), "cancel");
    }

    #[gtk::test]
    fn cancel_default_sets_cancel() {
        let _ = adw::init();
        let dialog = sample(ConfirmDefault::Cancel);
        assert_eq!(dialog.default_response().as_deref(), Some("cancel"));
        assert_eq!(dialog.close_response().as_str(), "cancel");
    }
}

#[cfg(test)]
mod dialogs {
    use adw::prelude::*;
    use gtk::prelude::EntryExt;

    use super::super::{
        actions, changes_menu, files_changes, history_list, hunk_nav, library_picker, repo_delete,
        repo_watch, snapshot_calendar, tools_host,
    };

    fn assert_keys(dialog: &adw::AlertDialog, default_id: &str) {
        assert_eq!(dialog.default_response().as_deref(), Some(default_id));
        assert_eq!(dialog.close_response().as_str(), "cancel");
    }

    #[gtk::test]
    fn each_confirm_sets_its_default() {
        let _ = adw::init();
        assert_keys(
            &super::super::close_guard::build_close_problems_dialog(
                super::super::close_guard::CloseScope::LastWindowOrQuit,
                &[super::super::close_guard::CloseProblem::SaveFailed {
                    repo: std::path::PathBuf::from("/tmp/demo"),
                }],
                None,
            ),
            "cancel",
        );
        assert_keys(&actions::build_size_gate_dialog(), "save");
        assert_keys(
            &repo_watch::build_push_confirm_dialog("main", "origin"),
            "push",
        );
        assert_keys(&repo_watch::build_push_pause_dialog("Pull first."), "pull");
        assert_keys(&crate::preferences::build_sign_out_dialog(), "cancel");
        assert_keys(&tools_host::build_close_busy_tools_dialog(), "cancel");
        assert_keys(
            &changes_menu::build_discard_picks_dialog("Discard one file?", "Body"),
            "cancel",
        );
        assert_keys(
            &changes_menu::build_delete_picks_dialog("Delete one file?", "Body"),
            "cancel",
        );
        assert_keys(
            &files_changes::build_discard_unstaged_dialog(false, "notes.txt"),
            "cancel",
        );
        assert_keys(&files_changes::build_discard_all_dialog(), "cancel");
        assert_keys(
            &files_changes::build_undo_last_commit_dialog("Undo last commit?", "Body", 480),
            "cancel",
        );
        assert_keys(
            &files_changes::build_stash_drop_dialog("notes.txt"),
            "cancel",
        );
        assert_keys(
            &files_changes::build_conflict_pick_dialog("Stage the worktree copy."),
            "cancel",
        );
        assert_keys(&hunk_nav::build_discard_hunk_dialog("notes.txt"), "cancel");
        assert_keys(
            &history_list::build_restore_commit_dialog(
                "Restore this commit?",
                "Later commits are discarded.",
            ),
            "cancel",
        );
        let extra = gtk::Box::new(gtk::Orientation::Vertical, 0);
        assert_keys(
            &repo_delete::build_delete_repo_dialog("demo", "Move it to the trash.", &extra),
            "cancel",
        );
        let (restore, _) = library_picker::build_restore_name_dialog("notes-restored");
        assert_keys(&restore, "restore");
        assert_keys(&library_picker::build_relink_dialog(), "cancel");
        assert_keys(&library_picker::build_archive_trash_dialog(), "cancel");
        let (last, entry) = library_picker::build_last_archive_copy_dialog("demo");
        assert_keys(&last, "cancel");
        assert!(!entry.activates_default());
        assert_keys(&library_picker::build_commit_first_dialog(), "commit");
        assert_keys(&library_picker::build_detach_source_dialog(), "detach");
        assert_keys(&history_list::build_shorten_history_dialog(0), "cancel");
        let snapshot = snapshot_calendar::build_snapshot_date_dialog();
        let default = snapshot.default_widget().expect("cancel");
        assert_eq!(default.widget_name().as_str(), "snapshot-cancel");
        let source = crate::github::GithubRepoRef {
            owner: "rust-lang".to_string(),
            name: "cargo".to_string(),
        };
        assert_keys(
            &library_picker::build_restore_link_dialog(&source),
            "cancel",
        );
        let repo = std::path::PathBuf::from("/tmp/demo");
        assert_keys(
            &super::super::close_guard::build_close_problems_dialog(
                super::super::close_guard::CloseScope::Window,
                &[super::super::close_guard::CloseProblem::TaskRunning { repo }],
                None,
            ),
            "cancel",
        );
    }

    fn assert_main(
        dialog: &adw::AlertDialog,
        id: &str,
        label: &str,
        look: adw::ResponseAppearance,
    ) {
        assert_eq!(dialog.response_label("cancel").as_str(), "Cancel");
        assert_eq!(dialog.response_label(id).as_str(), label);
        assert_eq!(dialog.response_appearance(id), look);
    }

    #[gtk::test]
    fn shared_builders_keep_labels_and_looks() {
        let _ = adw::init();
        let undo = files_changes::build_undo_last_commit_dialog("Undo last commit?", "Body", 480);
        assert_eq!(undo.heading().as_deref(), Some("Undo last commit?"));
        assert_eq!(undo.content_width(), 480);
        assert!(undo.follows_content_size());
        assert_main(&undo, "undo", "Undo", adw::ResponseAppearance::Suggested);
        let drop = files_changes::build_stash_drop_dialog("notes.txt");
        assert_eq!(
            drop.heading().as_deref(),
            Some(files_changes::stash_drop_heading())
        );
        assert_main(
            &drop,
            "drop",
            "Delete",
            adw::ResponseAppearance::Destructive,
        );
        let hunk = hunk_nav::build_discard_hunk_dialog("notes.txt");
        assert_eq!(
            hunk.heading().as_deref(),
            Some(hunk_nav::discard_hunk_heading())
        );
        assert_main(
            &hunk,
            "discard",
            "Discard",
            adw::ResponseAppearance::Destructive,
        );
    }
}

#[cfg(test)]
mod keyboard {
    use std::cell::RefCell;
    use std::rc::Rc;

    use adw::prelude::*;
    use gtk::prelude::{
        ButtonExt, Cast, EditableExt, EntryExt, GtkWindowExt, IsA, ObjectExt, RootExt, WidgetExt,
    };

    use super::super::{files_changes, library_picker, repo_delete};
    use super::focus_dialog_entry;

    fn present_dialog(dialog: &adw::AlertDialog) -> crate::test_support::TestWindow {
        let _ = adw::init();
        let window = gtk::Window::new();
        window.set_default_size(960, 640);
        let window = crate::test_support::TestWindow::adopt(window);
        window.present();
        let active = window.clone();
        crate::test_support::pump_until("host window is active", move || active.is_active());
        dialog.set_prefer_wide_layout(true);
        dialog.set_content_width(720);
        dialog.present(Some(window.upcast_ref::<gtk::Widget>()));
        window
    }

    fn settle(dialog: &adw::AlertDialog, window: &gtk::Window) {
        let shown = dialog.clone();
        crate::test_support::pump_until("confirm dialog is mapped", move || shown.is_mapped());
        let host = window.clone();
        let shown = dialog.clone();
        crate::test_support::pump_until("confirm dialog is active", move || {
            host.is_active()
                || shown.root().is_some_and(|root| {
                    root.downcast::<gtk::Window>()
                        .ok()
                        .is_some_and(|win| win.is_active())
                })
        });
        crate::test_support::drain_pending();
    }

    fn close_confirm(dialog: &adw::AlertDialog) {
        if dialog.is_mapped() {
            dialog.close();
            let shown = dialog.clone();
            crate::test_support::pump_until("confirm dialog is unmapped", move || {
                !shown.is_mapped()
            });
        }
        crate::test_support::drain_pending();
    }

    fn focused_widget(dialog: &adw::AlertDialog) -> Option<gtk::Widget> {
        let root = dialog.root()?;
        let window = root.downcast::<gtk::Window>().ok()?;
        RootExt::focus(&window)
    }

    fn focused_button_label(dialog: &adw::AlertDialog) -> String {
        let mut current = focused_widget(dialog);
        while let Some(widget) = current {
            if let Ok(button) = widget.clone().downcast::<gtk::Button>() {
                return button.label().unwrap_or_default().to_string();
            }
            current = widget.parent();
        }
        String::new()
    }

    fn focus_inside(dialog: &adw::AlertDialog, target: &impl IsA<gtk::Widget>) -> bool {
        let target = target.clone().upcast::<gtk::Widget>();
        let mut current = focused_widget(dialog);
        while let Some(widget) = current {
            if widget == target {
                return true;
            }
            current = widget.parent();
        }
        false
    }

    fn move_focus(dialog: &adw::AlertDialog, dir: gtk::DirectionType) {
        let root = dialog.root().expect("confirm dialog has a root");
        root.emit_by_name::<()>("move-focus", &[&dir]);
        crate::test_support::drain_pending();
    }

    /// Enter is handled by the field's text widget, not the entry shell.
    fn press_enter(entry: &gtk::Entry) {
        let text = entry
            .delegate()
            .and_then(|widget| widget.downcast::<gtk::Text>().ok())
            .expect("entry text");
        text.emit_by_name::<()>("activate", &[]);
    }

    fn response_slot(dialog: &adw::AlertDialog) -> Rc<RefCell<String>> {
        let hit = Rc::new(RefCell::new(String::new()));
        let slot = hit.clone();
        dialog.connect_response(None, move |_, response| {
            let current = slot.borrow();
            if !current.is_empty() {
                return;
            }
            drop(current);
            *slot.borrow_mut() = response.to_string();
        });
        hit
    }

    fn selectable_labels(widget: &gtk::Widget, out: &mut Vec<gtk::Label>) {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            if label.is_selectable() && !label.text().is_empty() {
                out.push(label.clone());
            }
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            selectable_labels(&next, out);
            child = next.next_sibling();
        }
    }

    #[gtk::test]
    fn cancel_opens_on_cancel_and_arrows_and_tab_reach_delete() {
        let _windows = crate::test_support::window_permit();
        let dialog = library_picker::build_archive_trash_dialog();
        let window = present_dialog(&dialog);
        settle(&dialog, &window);
        assert_eq!(focused_button_label(&dialog), "Cancel");
        move_focus(&dialog, gtk::DirectionType::Right);
        assert_eq!(focused_button_label(&dialog), "Delete Archive");
        move_focus(&dialog, gtk::DirectionType::Left);
        assert_eq!(focused_button_label(&dialog), "Cancel");
        move_focus(&dialog, gtk::DirectionType::TabForward);
        assert_eq!(focused_button_label(&dialog), "Delete Archive");
        close_confirm(&dialog);
    }

    #[gtk::test]
    fn safe_dialog_opens_on_the_main_button() {
        let _windows = crate::test_support::window_permit();
        let dialog = super::super::actions::build_size_gate_dialog();
        let window = present_dialog(&dialog);
        settle(&dialog, &window);
        assert_eq!(focused_button_label(&dialog), "Save anyway");
        close_confirm(&dialog);
    }

    #[gtk::test]
    fn tab_from_the_type_to_confirm_entry_reaches_delete() {
        let _windows = crate::test_support::window_permit();
        let (dialog, entry) = library_picker::build_last_archive_copy_dialog("demo");
        let window = present_dialog(&dialog);
        focus_dialog_entry(&dialog, &entry);
        settle(&dialog, &window);
        assert!(
            focus_inside(&dialog, &entry),
            "the type-to-confirm field is focused"
        );
        let mut label = String::new();
        for _ in 0..6 {
            move_focus(&dialog, gtk::DirectionType::TabForward);
            label = focused_button_label(&dialog);
            if label == "Delete Archive" {
                break;
            }
        }
        assert_eq!(label, "Delete Archive");
        close_confirm(&dialog);
    }

    #[gtk::test]
    fn enter_in_the_restore_field_runs_restore() {
        let _windows = crate::test_support::window_permit();
        let (dialog, entry) = library_picker::build_restore_name_dialog("notes-restored");
        let hit = response_slot(&dialog);
        let window = present_dialog(&dialog);
        focus_dialog_entry(&dialog, &entry);
        settle(&dialog, &window);
        assert!(
            focus_inside(&dialog, &entry),
            "the restore field is focused"
        );
        press_enter(&entry);
        let wait = hit.clone();
        crate::test_support::pump_until("restore responded", move || !wait.borrow().is_empty());
        assert_eq!(hit.borrow().as_str(), "restore");
        close_confirm(&dialog);
    }

    #[gtk::test]
    fn enter_in_the_type_to_confirm_field_does_not_delete() {
        let _windows = crate::test_support::window_permit();
        let (dialog, entry) = library_picker::build_last_archive_copy_dialog("demo");
        let hit = response_slot(&dialog);
        let window = present_dialog(&dialog);
        focus_dialog_entry(&dialog, &entry);
        settle(&dialog, &window);
        assert!(
            focus_inside(&dialog, &entry),
            "the type-to-confirm field is focused"
        );
        assert!(!entry.activates_default());
        press_enter(&entry);
        crate::test_support::drain_pending();
        assert!(hit.borrow().is_empty(), "Enter must not run Delete");
        assert!(dialog.is_mapped());
        close_confirm(&dialog);
    }

    #[gtk::test]
    fn enter_in_the_delete_repo_name_field_does_not_delete() {
        let _windows = crate::test_support::window_permit();
        let fields = repo_delete::build_delete_repo_fields(
            "demo",
            crate::library::delete_copy::DeleteStep::TypeName,
        );
        let entry = fields.entry.clone().expect("type-to-confirm field");
        let dialog =
            repo_delete::build_delete_repo_dialog("demo", "Type demo to delete.", &fields.extra);
        let hit = response_slot(&dialog);
        let window = present_dialog(&dialog);
        focus_dialog_entry(&dialog, &entry);
        settle(&dialog, &window);
        assert!(focus_inside(&dialog, &entry), "the name field is focused");
        assert!(!entry.activates_default());
        entry.set_text("demo");
        press_enter(&entry);
        crate::test_support::drain_pending();
        assert!(hit.borrow().is_empty(), "Enter must not run Delete");
        assert!(dialog.is_mapped());
        close_confirm(&dialog);
    }

    #[gtk::test]
    fn restore_name_opens_with_no_selection() {
        let _windows = crate::test_support::window_permit();
        let (dialog, entry) = library_picker::build_restore_name_dialog("notes-restored");
        let window = present_dialog(&dialog);
        focus_dialog_entry(&dialog, &entry);
        settle(&dialog, &window);
        let end = i32::try_from(entry.text().chars().count()).expect("name length");
        assert_eq!(entry.selection_bounds(), None);
        assert_eq!(entry.position(), end);
        close_confirm(&dialog);
    }

    #[gtk::test]
    fn undo_snapshot_labels_open_with_no_selection() {
        let _windows = crate::test_support::window_permit();
        let preview = crate::git::SoftUndoPreview {
            short_id: "abcdef0".to_string(),
            subject: "Fix the gate".to_string(),
            body: "Longer body text".to_string(),
            paths: Vec::new(),
            conflicting_paths: Vec::new(),
        };
        let snapshot = files_changes::undo_message_snapshot(&preview);
        let dialog = files_changes::build_undo_last_commit_dialog("Undo last commit?", "Body", 720);
        dialog.set_extra_child(Some(&snapshot));
        let window = present_dialog(&dialog);
        settle(&dialog, &window);
        let mut labels = Vec::new();
        selectable_labels(snapshot.upcast_ref(), &mut labels);
        assert_eq!(labels.len(), 3);
        for label in &labels {
            assert_eq!(label.selection_bounds(), None);
        }
        close_confirm(&dialog);
    }

    #[gtk::test]
    fn close_problems_body_opens_with_no_selection() {
        let _windows = crate::test_support::window_permit();
        let dialog = super::super::close_guard::build_close_problems_dialog(
            super::super::close_guard::CloseScope::LastWindowOrQuit,
            &[super::super::close_guard::CloseProblem::SaveFailed {
                repo: std::path::PathBuf::from("/tmp/demo"),
            }],
            None,
        );
        let extra = gtk::Label::new(Some("selected body"));
        extra.set_selectable(true);
        extra.select_region(0, 8);
        dialog.set_extra_child(Some(&extra));
        let window = present_dialog(&dialog);
        settle(&dialog, &window);
        let mut labels = Vec::new();
        every_label(dialog.upcast_ref(), &mut labels);
        assert!(!labels.is_empty(), "the body is on screen");
        for label in &labels {
            assert!(label.selection_bounds().is_none(), "{}", label.text());
            assert!(!label.is_selectable(), "{}", label.text());
        }
        assert!(!extra.is_selectable(), "body label stayed selectable");
        close_confirm(&dialog);
    }

    fn every_label(widget: &gtk::Widget, out: &mut Vec<gtk::Label>) {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            if !label.text().is_empty() {
                out.push(label.clone());
            }
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            every_label(&next, out);
            child = next.next_sibling();
        }
    }
}
