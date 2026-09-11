//! `AdwPreferencesDialog` following GNOME Text Editor’s Display / Line Wrap groups.

use std::path::Path;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::glib::object::IsA;
use gtk::prelude::{Cast, SettingsExtManual, WidgetExt};

use crate::recents;
use crate::settings::{
    self, KEY_GITHUB_CLIENT_ID, KEY_LINE_CHANGE_ONLY, KEY_SCROLL_SYNC, KEY_SHOW_INDEX,
    KEY_SHOW_LINE_NUMBERS, KEY_WRAP_TEXT,
};

/// Present preferences. Theme light/dark/follow lives on the primary menu.
pub fn present(parent: &impl IsA<gtk::Widget>, settings: &gio::Settings) {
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
    settings
        .bind(KEY_SHOW_LINE_NUMBERS, &line_numbers, "active")
        .build();
    display.add(&line_numbers);
    let change_only = adw::SwitchRow::builder()
        .title("Line change only")
        .subtitle("Hide unchanged lines in the before/after preview")
        .build();
    settings
        .bind(KEY_LINE_CHANGE_ONLY, &change_only, "active")
        .build();
    display.add(&change_only);
    let scroll_sync = adw::SwitchRow::builder()
        .title("Synchronize scrolling")
        .subtitle("Keep Editor and Viewer aligned in markdown split view")
        .build();
    settings
        .bind(KEY_SCROLL_SYNC, &scroll_sync, "active")
        .build();
    display.add(&scroll_sync);
    let show_index = adw::SwitchRow::builder()
        .title("Show Index")
        .subtitle("Heading list beside markdown Viewer and Split (header button or Ctrl+I)")
        .build();
    settings.bind(KEY_SHOW_INDEX, &show_index, "active").build();
    display.add(&show_index);
    page.add(&display);

    let wrap = adw::PreferencesGroup::builder().title("Line Wrap").build();
    let wrap_lines = adw::SwitchRow::builder()
        .title("Wrap Lines Automatically")
        .build();
    settings.bind(KEY_WRAP_TEXT, &wrap_lines, "active").build();
    wrap.add(&wrap_lines);
    page.add(&wrap);

    dialog.add(&page);
    dialog.add(&library_page(parent.as_ref(), settings, &dialog));
    dialog.present(Some(parent));
}

fn library_page(
    parent: &gtk::Widget,
    settings: &gio::Settings,
    dialog: &adw::PreferencesDialog,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .title("Library")
        .icon_name("folder-symbolic")
        .build();
    let group = adw::PreferencesGroup::builder()
        .title("Projects folder")
        .description(
            "Git Manager will list repositories under this folder. This is a user grant, not a sandbox. Open and Files can still open a repository outside this folder.",
        )
        .build();

    let row = adw::ActionRow::builder()
        .title("Folder")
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
        move |_| {
            settings::store_projects_folder(Some(&settings), None);
            refresh();
        }
    ));

    group.add(&row);
    page.add(&group);

    let github = adw::PreferencesGroup::builder()
        .title("GitHub")
        .description(
            "Public GitHub App client ID (Iv1.…). Enable Device Flow. Repository permission Metadata must be Read. Install the App on the account with All repositories (Sign in alone lists public repos). Not a token or password. Sign in is in the primary menu.",
        )
        .build();
    let client_id = adw::EntryRow::builder().title("Client ID").build();
    settings
        .bind(KEY_GITHUB_CLIENT_ID, &client_id, "text")
        .build();
    github.add(&client_id);
    page.add(&github);
    page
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
    settings::store_projects_folder(Some(settings), Some(path));
    refresh();
}

fn is_dialog_dismissed(err: &glib::Error) -> bool {
    err.matches(gtk::DialogError::Dismissed) || err.matches(gtk::DialogError::Cancelled)
}
