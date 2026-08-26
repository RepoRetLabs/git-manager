//! `AdwPreferencesDialog` following GNOME Text Editor’s Display / Line Wrap groups.

use adw::prelude::*;
use gtk::gio;
use gtk::glib::object::IsA;
use gtk::prelude::SettingsExtManual;

use crate::settings::{KEY_LINE_CHANGE_ONLY, KEY_SHOW_LINE_NUMBERS, KEY_WRAP_TEXT};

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
    page.add(&display);

    let wrap = adw::PreferencesGroup::builder().title("Line Wrap").build();
    let wrap_lines = adw::SwitchRow::builder()
        .title("Wrap Lines Automatically")
        .build();
    settings.bind(KEY_WRAP_TEXT, &wrap_lines, "active").build();
    wrap.add(&wrap_lines);
    page.add(&wrap);

    dialog.add(&page);
    dialog.present(Some(parent));
}
