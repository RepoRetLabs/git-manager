//! Opening a repository from a Repository Center row.
//!
//! The named button, a double-click, Enter on the highlighted row, and Ctrl+O
//! while the list has focus all use the same open. Elsewhere Ctrl+O still
//! opens the repository list.

#[cfg(test)]
use std::cell::RefCell;
use std::path::{Path, PathBuf};

use adw::prelude::{AdwDialogExt, PreferencesRowExt};
use gtk::glib;
use gtk::prelude::*;

use super::session::HistoryReload;
use crate::recents;

/// Where Ctrl+O goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CtrlO {
    /// The Center list has focus, so open the selected row.
    OpenSelected,
    /// Toggle the repository list, as the menu and the accelerator do.
    Default,
}

/// "Open {name}", or "Return to {name}" when that repository is already open.
#[must_use]
pub(crate) fn row_open_tooltip(name: &str, is_open: bool) -> String {
    if is_open {
        format!("Return to {name}")
    } else {
        format!("Open {name}")
    }
}

/// Ctrl+O opens the selected Center row only while that list has focus.
#[must_use]
pub(crate) fn ctrl_o_route(center_open: bool, list_focused: bool) -> CtrlO {
    if center_open && list_focused {
        CtrlO::OpenSelected
    } else {
        CtrlO::Default
    }
}

/// Focusable open button for one repository on this computer.
pub(crate) fn row_open_button(reload: &HistoryReload, path: &Path, is_open: bool) -> gtk::Button {
    let tip = row_open_tooltip(&recents::basename_label(path), is_open);
    let button = gtk::Button::builder()
        .icon_name(crate::github::GITHUB_CATALOG_OPEN_ICON)
        .has_frame(false)
        .valign(gtk::Align::Center)
        .focusable(true)
        .can_target(true)
        .css_classes(["flat", "circular", "repo-row-open"])
        .tooltip_text(&tip)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(&tip)]);
    let path = path.to_path_buf();
    let reload = reload.clone();
    button.connect_clicked(move |_| open_row_path(&reload, &path));
    button
}

/// Close the Center when `path` is already open. Otherwise open it.
///
/// [`super::library_picker::open_catalog_worktree`] closes the Center and goes
/// through `load_history`, so the unsaved-edits prompt still applies.
pub(crate) fn open_row_path(reload: &HistoryReload, path: &Path) {
    open_row_path_then(reload, path, None);
}

/// Open `path`, then run `then` when that open took.
///
/// Already-open paths close the Center and run `then` immediately. Any other
/// path uses [`super::library_picker::open_catalog_worktree`], so the
/// unsaved-edits prompt still applies.
pub(crate) fn open_row_path_then(
    reload: &HistoryReload,
    path: &Path,
    then: Option<super::open_followup::OpenFollowup>,
) {
    let opened = reload.opened_repo.borrow().clone();
    let same = opened
        .as_ref()
        .is_some_and(|open| super::library_picker::catalog_same_path(open, path));
    if same {
        super::library_picker::close_github_catalog(reload);
        if then.is_some() {
            super::open_followup::after_pending_open(reload, path, then);
        }
        return;
    }
    match then {
        None => super::library_picker::open_catalog_worktree(reload, path),
        Some(followup) => {
            super::library_picker::open_catalog_worktree_then(reload, path, Some(followup));
        }
    }
}

/// Path of the selected row in Open now, On GitHub, or Local Repositories.
///
/// A cloud row has no path. Every RefCell value is copied out before return.
#[must_use]
pub(crate) fn selected_row_path(reload: &HistoryReload) -> Option<PathBuf> {
    let row = selected_row(reload)?;
    path_for_row(reload, &row)
}

/// The Center dialog's focus is one of the three lists, or a widget inside it.
#[must_use]
pub(crate) fn list_has_focus(reload: &HistoryReload) -> bool {
    let dialog = reload.github_catalog_dialog.borrow().clone();
    let Some(dialog) = dialog else {
        return false;
    };
    let Some(focus) = dialog.focus() else {
        return false;
    };
    let pane = reload.github_catalog_pane.borrow().clone();
    let github_list = reload.github_catalog_list.borrow().clone();
    let Some(pane) = pane else {
        return false;
    };
    widget_in_list(&focus, &pane.open_list)
        || github_list.is_some_and(|list| widget_in_list(&focus, &list))
        || widget_in_list(&focus, &pane.clone_list)
        || widget_in_list(&focus, &pane.local_list)
        || widget_in_list(&focus, &pane.archive_list)
}

/// Open the selected row when the Center list has focus.
///
/// A cloud row is handled here and does not open. Returns false when Ctrl+O
/// should keep its usual repository-list binding. The open is deferred so a
/// key handler is not still on the stack when the dialog closes.
#[must_use]
pub(crate) fn ctrl_o(reload: &HistoryReload) -> bool {
    let center_open = reload.github_catalog_dialog.borrow().is_some();
    if ctrl_o_route(center_open, list_has_focus(reload)) != CtrlO::OpenSelected {
        return false;
    }
    if let Some(path) = selected_row_path(reload) {
        let reload = reload.clone();
        glib::idle_add_local_once(move || open_row_path(&reload, &path));
        return true;
    }
    selected_is_cloud(reload)
}

/// Double-click opens the row under the pointer after the gesture ends.
pub(crate) fn connect_row_double_click(reload: &HistoryReload, list: &gtk::ListBox) {
    let gesture = gtk::GestureClick::new();
    gesture.set_button(gtk::gdk::BUTTON_PRIMARY);
    gesture.set_propagation_phase(gtk::PropagationPhase::Bubble);
    let rows = list.clone();
    let reload = reload.clone();
    gesture.connect_pressed(move |gesture, n_press, _x, y| {
        if n_press != 2 {
            return;
        }
        if gesture.current_sequence().is_some_and(|sequence| {
            gesture.sequence_state(&sequence) == gtk::EventSequenceState::Claimed
        }) {
            return;
        }
        let Some(row) = rows.row_at_y(y as i32) else {
            return;
        };
        let Some(path) = path_for_row(&reload, &row) else {
            return;
        };
        let reload = reload.clone();
        glib::idle_add_local_once(move || open_row_path(&reload, &path));
    });
    list.add_controller(gesture);
}

fn widget_in_list(focus: &gtk::Widget, list: &gtk::ListBox) -> bool {
    focus == list.upcast_ref::<gtk::Widget>() || focus.is_ancestor(list)
}

pub(crate) fn selected_row(reload: &HistoryReload) -> Option<gtk::ListBoxRow> {
    let pane = reload.github_catalog_pane.borrow().clone()?;
    let github_list = reload.github_catalog_list.borrow().clone();
    shown_selected(&pane.open_list)
        .or_else(|| github_list.as_ref().and_then(shown_selected))
        .or_else(|| shown_selected(&pane.clone_list))
        .or_else(|| shown_selected(&pane.local_list))
}

fn shown_selected(list: &gtk::ListBox) -> Option<gtk::ListBoxRow> {
    list.selected_row()
        .filter(super::center_search::row_is_shown)
}

pub(crate) fn path_for_row(reload: &HistoryReload, row: &gtk::ListBoxRow) -> Option<PathBuf> {
    if row.has_css_class("library-github-local") {
        return super::library_picker::catalog_row_path(row);
    }
    let title = row.downcast_ref::<adw::ActionRow>()?.title().to_string();
    let key = title.to_ascii_lowercase();
    let locals = reload.github_catalog_locals.borrow();
    locals.get(&key).cloned()
}

fn selected_is_cloud(reload: &HistoryReload) -> bool {
    let Some(row) = selected_row(reload) else {
        return false;
    };
    if row.has_css_class("library-github-local") {
        return false;
    }
    row.downcast_ref::<adw::ActionRow>().is_some() && path_for_row(reload, &row).is_none()
}

#[cfg(test)]
thread_local! {
    static TEST_RELOAD: RefCell<Option<HistoryReload>> = const { RefCell::new(None) };
}

/// Remember the window built by [`super::spawn_window`] for widget tests.
#[cfg(test)]
pub(crate) fn stash_test_reload(reload: &HistoryReload) {
    TEST_RELOAD.with(|slot| *slot.borrow_mut() = Some(reload.clone()));
}

/// The session from the latest [`super::spawn_window`] in this thread.
#[cfg(test)]
pub(crate) fn take_stashed_reload() -> HistoryReload {
    TEST_RELOAD
        .with(|slot| slot.borrow_mut().take())
        .expect("spawn stashed a reload")
}

#[cfg(test)]
pub(crate) fn test_reload() -> HistoryReload {
    use std::sync::atomic::{AtomicU64, Ordering};
    static APP_SEQ: AtomicU64 = AtomicU64::new(0);
    crate::settings::prepare_schema();
    let _ = adw::init();
    let id = format!(
        "io.github.gitmanager.GitManager.RowOpen{}",
        APP_SEQ.fetch_add(1, Ordering::Relaxed)
    );
    let app = adw::Application::builder()
        .application_id(&id)
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(None::<&gtk::gio::Cancellable>)
        .expect("register test app");
    super::spawn_window(&app, &[]);
    let reload = take_stashed_reload();
    for window in app.windows() {
        window.set_visible(false);
        crate::test_support::track_window(&window);
    }
    for window in app.windows() {
        window.set_visible(false);
    }
    reload
}

#[cfg(test)]
fn accessible_label_matches(widget: &gtk::Button, expected: &str) -> bool {
    use gtk::glib::translate::ToGlibPtr;
    let expected = std::ffi::CString::new(expected).expect("label");
    let widget_ref: &gtk::Widget = widget.upcast_ref();
    let stash = ToGlibPtr::<*mut gtk::ffi::GtkWidget>::to_glib_none(widget_ref);
    // GTK publishes the check, not a getter. NULL means the label matches.
    unsafe {
        let msg = gtk::ffi::gtk_test_accessible_check_property(
            stash.0.cast(),
            gtk::ffi::GTK_ACCESSIBLE_PROPERTY_LABEL,
            expected.as_ptr(),
        );
        let matched = msg.is_null();
        if !matched {
            gtk::glib::ffi::g_free(msg.cast());
        }
        matched
    }
}

#[cfg(test)]
mod tests {
    use adw::prelude::*;

    use super::*;

    #[test]
    fn row_open_tooltip_names_the_repo() {
        assert_eq!(row_open_tooltip("notes", false), "Open notes");
        assert_eq!(row_open_tooltip("notes", true), "Return to notes");
    }

    #[test]
    fn ctrl_o_opens_only_from_the_center_list() {
        assert_eq!(ctrl_o_route(false, false), CtrlO::Default);
        assert_eq!(ctrl_o_route(false, true), CtrlO::Default);
        assert_eq!(ctrl_o_route(true, false), CtrlO::Default);
        assert_eq!(ctrl_o_route(true, true), CtrlO::OpenSelected);
    }

    #[gtk::test]
    fn row_open_button_is_reachable() {
        let _windows = crate::test_support::window_permit();
        let reload = test_reload();
        let dir = tempfile::tempdir().expect("tempdir");
        let repo = dir.path().join("notes");
        std::fs::create_dir(&repo).expect("notes");
        let button = row_open_button(&reload, &repo, false);
        assert!(button.is_focusable());
        assert!(button.can_target());
        assert_eq!(button.tooltip_text().as_deref(), Some("Open notes"));
        assert!(
            accessible_label_matches(&button, "Open notes"),
            "accessible label names the repository"
        );
        assert!(button.has_css_class("repo-row-open"));
    }

    #[gtk::test]
    fn cloned_row_swaps_clone_for_open() {
        let _windows = crate::test_support::window_permit();
        let reload = test_reload();
        let dir = tempfile::tempdir().expect("tempdir");
        let repo = dir.path().join("notes");
        std::fs::create_dir(&repo).expect("notes");
        reload
            .github_catalog_locals
            .borrow_mut()
            .insert("acme/notes".to_string(), repo);
        let list = gtk::ListBox::new();
        let row = adw::ActionRow::builder().title("acme/notes").build();
        let clone = gtk::Button::builder()
            .css_classes(["flat", "circular", "repo-row-clone"])
            .build();
        row.add_suffix(&clone);
        list.append(&row);
        crate::window::library_picker::paint_github_catalog_row_cloned(
            &reload,
            &list,
            "acme/notes",
        );
        let buttons = buttons_in(&row);
        assert_eq!(buttons.len(), 1, "one suffix button");
        assert!(buttons[0].has_css_class("repo-row-open"));
        assert!(!buttons[0].has_css_class("repo-row-clone"));
    }

    fn buttons_in(row: &adw::ActionRow) -> Vec<gtk::Button> {
        let mut found = Vec::new();
        fn walk(widget: &gtk::Widget, found: &mut Vec<gtk::Button>) {
            if let Ok(button) = widget.clone().downcast::<gtk::Button>() {
                found.push(button);
            }
            let mut child = widget.first_child();
            while let Some(node) = child {
                walk(&node, found);
                child = node.next_sibling();
            }
        }
        walk(row.upcast_ref(), &mut found);
        found
    }

    #[test]
    fn center_keys_route_ctrl_o_and_enter() {
        const BIND: &str = include_str!("session_bind.rs");
        const PICKER: &str = include_str!("library_picker.rs");
        const MAIN: &str = include_str!("../../main.rs");
        let action = BIND
            .find("\"open-repository-list\"")
            .expect("open-repository-list");
        let action_body = &BIND[action..action + 600];
        let ctrl = action_body
            .find("center_open::ctrl_o")
            .expect("ctrl_o before toggle");
        let toggle = action_body.find("toggle_repository_list").expect("toggle");
        assert!(ctrl < toggle);
        let keys = PICKER
            .find("keys.connect_key_pressed")
            .expect("center keys");
        let keys_end = PICKER[keys..]
            .find("dialog.add_controller(keys)")
            .expect("controller attached");
        let keys_body = &PICKER[keys..keys + keys_end];
        assert!(
            keys_body.contains("center_open::ctrl_o"),
            "Ctrl+O in the Center uses the same route"
        );
        assert!(keys_body.contains("Key::o"));
        assert!(
            keys_body.contains("run_enter(&reload, false)"),
            "plain Enter opens the row"
        );
        assert!(
            keys_body.contains("run_enter(&reload, true)"),
            "Ctrl+Enter runs the button"
        );
        assert!(
            !keys_body.contains("repo-row-open"),
            "plain Enter does not defer to the row button"
        );
        assert!(!keys_body.contains("dispatch_center_enter"));
        assert!(MAIN.contains("\"<Control>o\""));
        assert!(MAIN.contains("\"<Control><Shift>o\""));
    }

    #[test]
    fn double_click_defers_the_open() {
        const SRC: &str = include_str!("center_open.rs");
        let start = SRC.find("fn connect_row_double_click").expect("gesture");
        let rest = &SRC[start..];
        let end = rest.find("\nfn widget_in_list").expect("after gesture");
        let body = &rest[..end];
        assert!(body.contains("n_press != 2") || body.contains("n_press == 2"));
        assert!(body.contains("row_at_y"));
        assert!(body.contains("idle_add_local_once"));
    }
}
