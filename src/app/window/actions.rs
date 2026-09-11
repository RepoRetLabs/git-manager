//! window actions (open, toast, fullscreen).

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::{Once, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use adw::prelude::*;
use gtk::gdk::prelude::SurfaceExt;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::glib::prelude::{IsA, StaticType, ToValue};
use gtk::prelude::{
    AdjustmentExt, ButtonExt, Cast, EditableExt, EventControllerExt, GestureExt, ObjectExt,
    SettingsExt, TextBufferExt, TextTagExt, TextViewExt, WidgetExt,
};
use sourceview5::prelude::BufferExt;
use vte4::prelude::TerminalExt;

use super::*;
use crate::chrome;
use crate::editor;
use crate::git::{self, AlignKind, BranchInfo, CommitFile, CommitInfo, FileSides};
use crate::github::{self, TokenStore};
use crate::identity::{APP_ID, APP_NAME};
use crate::library;
use crate::pane::{self, ToolsPaneMode};
use crate::preview_view::{PreviewDiffView, HUNK_RULE_PX};
use crate::recents;
use crate::settings::{
    self, KEY_LINE_CHANGE_ONLY, KEY_PROJECTS_FOLDER, KEY_SHOW_LINE_NUMBERS, KEY_STYLE_VARIANT,
    KEY_WRAP_TEXT,
};
use crate::slide::{wrap_preview_idle, PreviewSlideLayout};
use crate::terminal;
use crate::theme;
use crate::workdir;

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
                        None => reload
                            .overlay
                            .add_toast(adw::Toast::new("Only local folders can be opened.")),
                    },
                    Err(err) if is_dialog_dismissed(&err) => {}
                    Err(err) => reload.overlay.add_toast(adw::Toast::new(&err.to_string())),
                }
            }
        ),
    );
}

pub(crate) fn is_dialog_dismissed(err: &glib::Error) -> bool {
    err.matches(gtk::DialogError::Dismissed) || err.matches(gtk::DialogError::Cancelled)
}

pub(crate) fn fill_recent_menu(menu: &gio::Menu, settings: Option<&gio::Settings>) {
    menu.remove_all();
    for path in recents::load(settings) {
        let label = recents::display_path(Path::new(&path)).replace('_', "__");
        let item = gio::MenuItem::new(Some(&label), None);
        item.set_action_and_target_value(
            Some("win.open-repository-path"),
            Some(&path.to_variant()),
        );
        menu.append_item(&item);
    }
}

pub(crate) fn fill_account_menu(menu: &gio::Menu, settings: Option<&gio::Settings>) {
    menu.remove_all();
    match github::account_chrome(&settings::load_github_login(settings)) {
        github::AccountChrome::SignedOut => {
            menu.append(
                Some(&format!("_{}", github::AccountChrome::SIGN_IN_LABEL)),
                Some("win.github-sign-in"),
            );
        }
        github::AccountChrome::SignedIn { login } => {
            let label = github::AccountChrome::signed_in_label(&login).replace('_', "__");
            menu.append_item(&gio::MenuItem::new(Some(&label), None));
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
    if let Some(child) = window.content() {
        if let Ok(overlay) = child.downcast::<adw::ToastOverlay>() {
            overlay.add_toast(adw::Toast::new(message));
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
