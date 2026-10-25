//! window actions (open, toast, fullscreen).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::{Cast, WidgetExt};

use super::*;
use crate::chrome;
use crate::github::{self};
use crate::pack::{self, ExportSource, OversizeFinish, PackScope};
use crate::settings::{self};

pub(crate) fn widget_has_css_ancestor(widget: &gtk::Widget, class: &str) -> bool {
    let mut current = Some(widget.clone());
    while let Some(node) = current {
        if node.has_css_class(class) {
            return true;
        }
        current = node.parent();
    }
    false
}

pub(crate) fn clear_file_selection(
    selected_file: &RefCell<Option<gtk::ListBoxRow>>,
    preview: &PreviewPane,
) {
    if let Some(row) = selected_file.borrow_mut().take() {
        row.remove_css_class("selected");
    }
    preview.show_none();
}

pub(crate) fn open_files(window: &adw::ApplicationWindow, files: &[gio::File]) {
    let Some(path) = first_local_path(files) else {
        add_window_toast(window, "Open a local Git repository folder or gitdir.");
        return;
    };
    if let Some(action) = window.lookup_action("open-repository-path") {
        action.activate(Some(&path.to_string_lossy().as_ref().to_variant()));
    }
}

pub(crate) fn first_local_path(files: &[gio::File]) -> Option<PathBuf> {
    files.iter().find_map(gio::File::path)
}

pub(crate) fn pick_repository(window: &adw::ApplicationWindow, reload: &HistoryReload) {
    let dialog = gtk::FileDialog::builder()
        .title("Open Repository")
        .modal(true)
        .accept_label("Open")
        .build();
    if let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) {
        dialog.set_initial_folder(Some(&gio::File::for_path(grant)));
    }
    dialog.select_folder(
        Some(window),
        gio::Cancellable::NONE,
        clone!(
            #[strong]
            reload,
            move |result| {
                match result {
                    Ok(file) => match file.path() {
                        Some(path) => load_history(&path, &reload),
                        None => {
                            reload.post_toast(adw::Toast::new("Only local folders can be opened."))
                        }
                    },
                    Err(err) if is_dialog_dismissed(&err) => {}
                    Err(err) => reload.post_toast(adw::Toast::new(&err.to_string())),
                }
            }
        ),
    );
}

pub(crate) fn is_dialog_dismissed(err: &glib::Error) -> bool {
    err.matches(gtk::DialogError::Dismissed) || err.matches(gtk::DialogError::Cancelled)
}

pub(crate) fn fill_account_menu(
    menu: &gio::Menu,
    settings: Option<&gio::Settings>,
    has_token: bool,
) {
    menu.remove_all();
    menu.append_item(&chrome::accel_item(
        &format!("_{}", github::AccountChrome::CATALOG_LABEL),
        "win.github-catalog",
        "<Control><Shift>o",
    ));
    if !crate::settings::github_account_enabled(settings) {
        return;
    }
    let login = settings::load_github_login(settings);
    let chrome = if github::github_signed_in(has_token, &login) {
        github::account_chrome(&login)
    } else {
        github::AccountChrome::SignedOut
    };
    match chrome {
        github::AccountChrome::SignedOut => {
            menu.append(
                Some(&format!("_{}", github::AccountChrome::SIGN_IN_LABEL)),
                Some("win.github-sign-in"),
            );
        }
        github::AccountChrome::SignedIn { .. } => {
            menu.append(
                Some(&format!("_{}", github::AccountChrome::SIGN_OUT_LABEL)),
                Some("win.github-sign-out"),
            );
        }
    }
}

pub(crate) fn overlay_window(overlay: &adw::ToastOverlay) -> Option<gtk::Window> {
    overlay
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok())
}

pub(crate) fn add_window_toast(window: &adw::ApplicationWindow, message: &str) {
    fn find_toast_overlay(widget: &gtk::Widget) -> Option<adw::ToastOverlay> {
        if let Ok(overlay) = widget.clone().downcast::<adw::ToastOverlay>() {
            return Some(overlay);
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            if let Some(found) = find_toast_overlay(&node) {
                return Some(found);
            }
            child = node.next_sibling();
        }
        None
    }
    if let Some(child) = window.content() {
        if let Some(overlay) = find_toast_overlay(&child) {
            crate::host::linux::common::worktree::gitignore_sync::deliver_overlay_toast(
                &overlay,
                adw::Toast::new(message),
            );
        }
    }
}

pub(crate) fn install_fullscreen_actions(window: &adw::ApplicationWindow) {
    let fullscreen = gio::SimpleAction::new("fullscreen", None);
    fullscreen.connect_activate(clone!(
        #[weak]
        window,
        move |_, _| window.fullscreen()
    ));
    window.add_action(&fullscreen);

    let unfullscreen = gio::SimpleAction::new("unfullscreen", None);
    unfullscreen.connect_activate(clone!(
        #[weak]
        window,
        move |_, _| window.unfullscreen()
    ));
    window.add_action(&unfullscreen);

    let toggle = gio::SimpleAction::new("toggle-fullscreen", None);
    toggle.connect_activate(clone!(
        #[weak]
        window,
        move |_, _| {
            if window.is_fullscreen() {
                window.unfullscreen();
            } else {
                window.fullscreen();
            }
        }
    ));
    window.add_action(&toggle);

    fullscreen.set_enabled(!window.is_fullscreen());
    unfullscreen.set_enabled(window.is_fullscreen());
    window.connect_fullscreened_notify(clone!(
        #[strong]
        fullscreen,
        #[strong]
        unfullscreen,
        move |window| {
            let fs = window.is_fullscreen();
            fullscreen.set_enabled(!fs);
            unfullscreen.set_enabled(fs);
        }
    ));
}

pub(crate) fn wire_fullscreen_chrome(
    window: &adw::ApplicationWindow,
    header: &adw::HeaderBar,
    restore: &gtk::Button,
) {
    // Header stays revealed (Debian Text Editor 48.3). Only CSD buttons hide;
    // the restore control appears in their place.
    let apply_state = {
        let header = header.clone();
        let restore = restore.clone();
        move |window: &adw::ApplicationWindow| {
            let fs = window.is_fullscreen();
            restore.set_visible(fs);
            header.set_show_start_title_buttons(!fs);
            header.set_show_end_title_buttons(!fs);
        }
    };

    apply_state(window);
    window.connect_fullscreened_notify(clone!(
        #[strong]
        apply_state,
        move |window| apply_state(window)
    ));
}

/// Main-menu Export. Needs the open worktree.
pub(crate) fn present_export_repository(reload: &HistoryReload) {
    let Some(path) = super::library_picker::repo_action_target(reload) else {
        reload.post_toast(adw::Toast::new("Open a repository before exporting."));
        return;
    };
    present_export_for_path(reload, &path);
}

/// Save dialog, then an off-thread pack.
///
/// Repository Center row Export (B3) calls this with a worktree or a closed `.zip`.
pub(crate) fn present_export_for_path(reload: &HistoryReload, path: &Path) {
    if super::repo_busy::refuse_if_busy(reload, path) {
        return;
    }
    if reload.export_busy.get() {
        return;
    }
    let Some(window) = overlay_window(&reload.overlay) else {
        return;
    };
    let name = pack::export_archive_name(path);
    let dialog = gtk::FileDialog::builder()
        .title("Export Repository")
        .modal(true)
        .accept_label("Save")
        .initial_name(&name)
        .build();
    if let Some(parent) = path.parent() {
        if parent.is_dir() {
            dialog.set_initial_folder(Some(&gio::File::for_path(parent)));
        }
    }
    let source_path = path.to_path_buf();
    let reload = reload.clone();
    dialog.save(
        Some(&window),
        gio::Cancellable::NONE,
        move |result| match result {
            Ok(file) => {
                let Some(dest) = file.path() else {
                    reload.post_toast(adw::Toast::new("Only a local path can be saved."));
                    return;
                };
                spawn_export(
                    &reload,
                    pack::export_source(&source_path),
                    pack::export_dest_path(&dest),
                    PackScope::Full,
                    true,
                );
            }
            Err(err) if is_dialog_dismissed(&err) => {
                reload.post_toast(adw::Toast::new("Export cancelled."));
            }
            Err(err) => {
                reload.post_toast(adw::Toast::new(&export_ui_error(&err.to_string())));
            }
        },
    );
}

fn spawn_export(
    reload: &HistoryReload,
    source: ExportSource,
    dest: PathBuf,
    scope: PackScope,
    ask_gate: bool,
) {
    reload.export_busy.set(true);
    let source_path = match &source {
        ExportSource::Worktree(path) | ExportSource::ClosedArchive(path) => path.clone(),
    };
    let guard = match reload
        .repo_busy
        .begin(&source_path, super::repo_busy::BusyKind::Archiving)
    {
        Ok(guard) => guard,
        Err(kind) => {
            reload.export_busy.set(false);
            sync_repo_chrome(reload);
            let name = crate::recents::basename_label(&source_path);
            reload.post_toast(adw::Toast::new(&super::repo_busy::busy_refusal(
                &name, kind,
            )));
            return;
        }
    };
    let hold = Rc::new(RefCell::new(Some(guard)));
    sync_repo_chrome(reload);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let result = pack::stage_export(&source, &dest, scope);
        let _ = tx.send((result, dest, source));
    });
    let rx = Rc::new(RefCell::new(rx));
    let reload = reload.clone();
    let hold = Rc::clone(&hold);
    glib::timeout_add_local(Duration::from_millis(50), move || {
        match rx.borrow_mut().try_recv() {
            Ok((result, dest, source)) => {
                match result {
                    Ok(staged) => {
                        finish_export_stage(&reload, staged, source, dest, ask_gate, &hold);
                    }
                    Err(err) => {
                        end_export(&reload, &hold);
                        reload.post_toast(adw::Toast::new(&pack::export_failure_text(&err)));
                    }
                }
                glib::ControlFlow::Break
            }
            Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(mpsc::TryRecvError::Disconnected) => {
                end_export(&reload, &hold);
                reload.post_toast(adw::Toast::new("Export failed."));
                glib::ControlFlow::Break
            }
        }
    });
}

fn finish_export_stage(
    reload: &HistoryReload,
    staged: pack::StagedPack,
    source: ExportSource,
    dest: PathBuf,
    ask_gate: bool,
    hold: &Rc<RefCell<Option<super::repo_busy::BusyGuard>>>,
) {
    if ask_gate && pack::zip_exceeds_size_gate(staged.bytes()) {
        present_size_gate(reload, staged, source, dest, hold);
        return;
    }
    publish_staged(reload, staged, &dest, hold);
}

pub(crate) fn build_size_gate_dialog() -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading("Export is larger than 24.9 MB")
        .body("Save this zip, export without Git history, or cancel. Cancel does not leave a partial file.")
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("save", "Save anyway");
    dialog.add_response("without-git", "Export without Git history");
    apply_confirm_keys(&dialog, ConfirmDefault::Main("save"));
    dialog
}

fn present_size_gate(
    reload: &HistoryReload,
    staged: pack::StagedPack,
    source: ExportSource,
    dest: PathBuf,
    hold: &Rc<RefCell<Option<super::repo_busy::BusyGuard>>>,
) {
    let Some(window) = overlay_window(&reload.overlay) else {
        staged.discard();
        end_export(reload, hold);
        reload.post_toast(adw::Toast::new("Export cancelled."));
        return;
    };
    let dialog = build_size_gate_dialog();
    let slot = Rc::new(RefCell::new(Some(staged)));
    let reload = reload.clone();
    let hold = Rc::clone(hold);
    dialog.connect_response(None, move |_, response| {
        let Some(staged) = slot.borrow_mut().take() else {
            return;
        };
        match pack::finish_for_gate(staged.bytes(), pack::size_gate_choice(response)) {
            OversizeFinish::Publish => publish_staged(&reload, staged, &dest, &hold),
            OversizeFinish::Discard => {
                staged.discard();
                end_export(&reload, &hold);
                reload.post_toast(adw::Toast::new("Export cancelled."));
            }
            OversizeFinish::RepackWithoutGit => {
                staged.discard();
                if let Some(guard) = hold.borrow_mut().take() {
                    guard.end();
                }
                spawn_export(
                    &reload,
                    source.clone(),
                    dest.clone(),
                    PackScope::WithoutGit,
                    false,
                );
            }
        }
    });
    dialog.present(Some(&window));
}

fn publish_staged(
    reload: &HistoryReload,
    staged: pack::StagedPack,
    dest: &Path,
    hold: &Rc<RefCell<Option<super::repo_busy::BusyGuard>>>,
) {
    let skipped = staged.skipped_links().to_vec();
    let toast = pack::export_success_toast(dest, skipped.len());
    match staged.publish() {
        Ok(()) => {
            pack::log_skipped_export_links(&skipped);
            reload.post_toast(adw::Toast::new(&toast));
        }
        Err(err) => reload.post_toast(adw::Toast::new(&pack::export_failure_text(&err))),
    }
    end_export(reload, hold);
}

fn end_export(reload: &HistoryReload, hold: &Rc<RefCell<Option<super::repo_busy::BusyGuard>>>) {
    if let Some(guard) = hold.borrow_mut().take() {
        guard.end();
    }
    reload.export_busy.set(false);
    sync_repo_chrome(reload);
    super::archive_auto::note_archive_hold_cleared(reload);
}

fn export_ui_error(text: &str) -> String {
    if text.to_ascii_lowercase().contains("bearer")
        || text.contains("gho_")
        || text.contains("ghp_")
        || text.contains("github_pat_")
    {
        "Export failed.".to_string()
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod export_ui_tests {
    #[test]
    fn export_menu_action_is_wired() {
        let menu = concat!(include_str!("mod.rs"), include_str!("archive_freshness.rs"));
        let bind = include_str!("session_bind.rs");
        let side = include_str!("sidebar.rs");
        assert!(menu.contains("win.export-repository"));
        assert!(menu.contains("Export Repository"));
        assert!(bind.contains("present_export_repository"));
        assert!(side.contains("export_action_enabled"));
        assert!(include_str!("actions.rs").contains("FileDialog"));
        assert!(include_str!("actions.rs").contains("initial_name"));
        assert!(include_str!("actions.rs").contains("Export without Git history"));
        assert!(include_str!("actions.rs").contains("Save anyway"));
    }
}
