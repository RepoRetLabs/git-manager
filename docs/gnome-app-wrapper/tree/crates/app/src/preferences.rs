//! `AdwPreferencesDialog` stub.
//!
//! Extracted from markdown-editor crates/md-app/src/preferences.rs.
//! Add groups bound to GSettings keys in the same change as the schema.

use adw::prelude::*;
use gtk::gio;
use gtk::glib::object::IsA;

/// Present preferences. Theme light/dark/follow lives on the primary menu.
pub fn present(parent: &impl IsA<gtk::Widget>, _settings: &gio::Settings) {
    let dialog = adw::PreferencesDialog::new();
    dialog.add_css_class("preferences");

    let page = adw::PreferencesPage::builder()
        .title("General")
        .icon_name("preferences-system-symbolic")
        .build();

    let group = adw::PreferencesGroup::builder()
        .title("Appearance")
        .description("Light, Dark, and Follow System are in the primary menu.")
        .build();
    page.add(&group);

    dialog.add(&page);
    dialog.present(Some(parent));
}
