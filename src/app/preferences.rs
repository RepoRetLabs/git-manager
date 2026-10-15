//! `AdwPreferencesDialog`. Display holds line numbers, Index, and line wrap.
//! Repository holds the projects folder, the root README pin, and **Update archives automatically**.
//! GitHub Account can block sign-in. The client ID is not shown.

use std::cell::Cell;
use std::fmt;
use std::path::Path;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::glib::object::IsA;
use gtk::prelude::{Cast, WidgetExt};

use super::window::{apply_confirm_keys, ConfirmDefault};
use crate::recents;
use crate::settings::{
    self, KEY_GITHUB_ACCOUNT, KEY_OPEN_TOOLS_WHEN_WIDE, KEY_PIN_ROOT_README, KEY_SHOW_INDEX,
    KEY_SHOW_LINE_NUMBERS, KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES, KEY_WRAP_TEXT,
};

/// Present preferences. Theme light/dark/follow lives on the primary menu.
/// `on_sign_out` clears a GitHub session when GitHub Account is turned off.
pub fn present(
    parent: &impl IsA<gtk::Widget>,
    settings: Option<&gio::Settings>,
    on_sign_out: Rc<dyn Fn()>,
) {
    let dialog = adw::PreferencesDialog::new();
    dialog.add_css_class("preferences");

    let page = adw::PreferencesPage::builder()
        .title("Appearance")
        .icon_name("preferences-desktop-display-symbolic")
        .build();

    let theme = adw::PreferencesGroup::builder()
        .title("Appearance")
        .description("Light, Dark, and Follow System are in the primary menu.")
        .build();
    page.add(&theme);

    let display = adw::PreferencesGroup::builder().title("Display").build();
    let line_numbers = adw::SwitchRow::builder()
        .title("Display Line Numbers")
        .subtitle("Show line numbers next to each line")
        .build();
    bind_switch_row(settings, KEY_SHOW_LINE_NUMBERS, &line_numbers, false);
    display.add(&line_numbers);
    let show_index = adw::SwitchRow::builder()
        .title("Show Index")
        .subtitle("Heading list beside markdown Viewer and Split (header button or Ctrl+I)")
        .build();
    bind_switch_row(settings, KEY_SHOW_INDEX, &show_index, false);
    display.add(&show_index);
    let wrap_lines = adw::SwitchRow::builder()
        .title("Wrap Lines Automatically")
        .build();
    bind_switch_row(settings, KEY_WRAP_TEXT, &wrap_lines, false);
    display.add(&wrap_lines);
    let open_tools_wide = adw::SwitchRow::builder()
        .title("Open Tools on a wide window")
        .subtitle(
            "When the file area fits the document column three times, open Tools beside the document.",
        )
        .build();
    bind_switch_row(settings, KEY_OPEN_TOOLS_WHEN_WIDE, &open_tools_wide, false);
    display.add(&open_tools_wide);
    page.add(&display);

    let repository = adw::PreferencesGroup::builder().title("Repository").build();
    let pin_readme = adw::SwitchRow::builder()
        .title("Pin root README.md")
        .subtitle("Pin README.md at the repository root in Worklist when a repository opens")
        .build();
    bind_switch_row(settings, KEY_PIN_ROOT_README, &pin_readme, false);
    let stop_auto = adw::SwitchRow::builder()
        .title("Update archives automatically")
        .subtitle("The default for every repository. A repository's menu can override it. An existing archive updates 10 seconds after a commit or push, and after two quiet minutes when it is out of date.")
        .build();
    bind_switch_row(
        settings,
        KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES,
        &stop_auto,
        true,
    );
    if let Some(settings) = settings {
        if settings::key_ready(settings, settings::KEY_PROJECTS_FOLDER) {
            add_projects_folder(&repository, parent.as_ref(), settings, &dialog);
        }
    }
    repository.add(&pin_readme);
    repository.add(&stop_auto);
    page.add(&repository);

    let github = adw::PreferencesGroup::builder().title("GitHub").build();
    let account = adw::SwitchRow::builder()
        .title("GitHub Account")
        .subtitle("Turn off to sign out and block sign-in.")
        .active(settings::github_account_enabled(settings))
        .build();
    if let Some(settings) =
        settings.filter(|settings| settings::key_ready(settings, KEY_GITHUB_ACCOUNT))
    {
        wire_github_account(&account, parent.as_ref(), settings, &dialog, &on_sign_out);
    } else {
        account.set_visible(false);
    }
    github.add(&account);
    page.add(&github);

    dialog.add(&page);
    dialog.present(Some(parent));
}

fn bind_switch_row(
    settings: Option<&gio::Settings>,
    key: &str,
    row: &adw::SwitchRow,
    invert: bool,
) {
    let bound = settings
        .is_some_and(|settings| settings::bind_active(settings, key, row, "active", invert));
    if !bound {
        row.set_visible(false);
    }
}

fn report_save(dialog: &adw::PreferencesDialog, err: &impl fmt::Display) {
    dialog.add_toast(adw::Toast::new(&err.to_string()));
}

fn wire_github_account(
    row: &adw::SwitchRow,
    parent: &gtk::Widget,
    settings: &gio::Settings,
    dialog: &adw::PreferencesDialog,
    on_sign_out: &Rc<dyn Fn()>,
) {
    let guard = Rc::new(Cell::new(false));
    row.connect_active_notify(clone!(
        #[strong]
        parent,
        #[strong]
        settings,
        #[strong]
        dialog,
        #[strong]
        on_sign_out,
        #[strong]
        guard,
        move |row| {
            if guard.get() {
                return;
            }
            if row.is_active() {
                if let Err(err) = settings::set_github_account(&settings, true) {
                    report_save(&dialog, &err);
                    guard.set(true);
                    row.set_active(false);
                    guard.set(false);
                }
                return;
            }
            if settings::load_github_login(Some(&settings)).is_empty() {
                if let Err(err) = settings::set_github_account(&settings, false) {
                    report_save(&dialog, &err);
                    guard.set(true);
                    row.set_active(true);
                    guard.set(false);
                }
                return;
            }
            confirm_github_account_off(&parent, &settings, &dialog, row, &guard, &on_sign_out);
        }
    ));
}

pub(crate) fn build_sign_out_dialog() -> adw::AlertDialog {
    let ask = adw::AlertDialog::builder()
        .heading("Sign out of GitHub?")
        .body("Turning off GitHub Account signs you out.")
        .build();
    ask.add_response("cancel", "Cancel");
    ask.add_response("sign-out", "Sign out");
    ask.set_response_appearance("sign-out", adw::ResponseAppearance::Destructive);
    apply_confirm_keys(&ask, ConfirmDefault::Cancel);
    ask
}

fn confirm_github_account_off(
    parent: &gtk::Widget,
    settings: &gio::Settings,
    dialog: &adw::PreferencesDialog,
    row: &adw::SwitchRow,
    guard: &Rc<Cell<bool>>,
    on_sign_out: &Rc<dyn Fn()>,
) {
    let ask = build_sign_out_dialog();
    let window = parent
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok());
    ask.connect_response(
        None,
        clone!(
            #[strong]
            settings,
            #[strong]
            dialog,
            #[strong]
            row,
            #[strong]
            guard,
            #[strong]
            on_sign_out,
            move |_, response| {
                if response == "sign-out" {
                    on_sign_out();
                    if let Err(err) = settings::set_github_account(&settings, false) {
                        report_save(&dialog, &err);
                        guard.set(true);
                        row.set_active(true);
                        guard.set(false);
                    }
                    return;
                }
                guard.set(true);
                row.set_active(true);
                guard.set(false);
            }
        ),
    );
    ask.present(window.as_ref());
}

fn add_projects_folder(
    group: &adw::PreferencesGroup,
    parent: &gtk::Widget,
    settings: &gio::Settings,
    dialog: &adw::PreferencesDialog,
) {
    let row = adw::ActionRow::builder()
        .title("Projects folder")
        .activatable(false)
        .build();
    let choose = gtk::Button::builder()
        .label("Choose")
        .valign(gtk::Align::Center)
        .build();
    let clear = gtk::Button::builder()
        .label("Clear")
        .valign(gtk::Align::Center)
        .build();
    row.add_suffix(&choose);
    row.add_suffix(&clear);

    let refresh: Rc<dyn Fn()> = Rc::new({
        let row = row.clone();
        let clear = clear.clone();
        let settings = settings.clone();
        move || match settings::load_projects_folder(Some(&settings)) {
            Some(path) => {
                row.set_subtitle(&recents::display_path(&path));
                clear.set_sensitive(true);
            }
            None => {
                row.set_subtitle("Not set");
                clear.set_sensitive(false);
            }
        }
    });
    refresh();

    let parent = parent.clone();
    choose.connect_clicked(clone!(
        #[strong]
        parent,
        #[strong]
        settings,
        #[strong]
        dialog,
        #[strong]
        refresh,
        move |_| pick_projects_folder(&parent, &settings, &dialog, &refresh)
    ));
    clear.connect_clicked(clone!(
        #[strong]
        settings,
        #[strong]
        refresh,
        #[strong]
        dialog,
        move |_| {
            if let Err(err) = settings::store_projects_folder(Some(&settings), None) {
                report_save(&dialog, &err);
                return;
            }
            refresh();
        }
    ));

    group.add(&row);
}

fn pick_projects_folder(
    parent: &gtk::Widget,
    settings: &gio::Settings,
    dialog: &adw::PreferencesDialog,
    refresh: &Rc<dyn Fn()>,
) {
    let chooser = gtk::FileDialog::builder()
        .title("Projects Folder")
        .modal(true)
        .accept_label("Choose")
        .build();
    let window = parent
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok());
    chooser.select_folder(
        window.as_ref(),
        gio::Cancellable::NONE,
        clone!(
            #[strong]
            settings,
            #[strong]
            dialog,
            #[strong]
            refresh,
            move |result| {
                match result {
                    Ok(file) => match file.path() {
                        Some(path) => apply_projects_folder(&path, &settings, &dialog, &refresh),
                        None => {
                            dialog.add_toast(adw::Toast::new("Choose an existing local folder."))
                        }
                    },
                    Err(err) if is_dialog_dismissed(&err) => {}
                    Err(err) => dialog.add_toast(adw::Toast::new(&err.to_string())),
                }
            }
        ),
    );
}

fn apply_projects_folder(
    path: &Path,
    settings: &gio::Settings,
    dialog: &adw::PreferencesDialog,
    refresh: &Rc<dyn Fn()>,
) {
    if settings::normalize_projects_folder(&path.to_string_lossy()).is_none() {
        dialog.add_toast(adw::Toast::new("Choose an existing local folder."));
        return;
    }
    if let Err(err) = settings::store_projects_folder(Some(settings), Some(path)) {
        report_save(dialog, &err);
        return;
    }
    refresh();
}

fn is_dialog_dismissed(err: &glib::Error) -> bool {
    err.matches(gtk::DialogError::Dismissed) || err.matches(gtk::DialogError::Cancelled)
}
