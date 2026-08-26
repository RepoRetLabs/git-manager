//! Extracted from markdown-editor crates/md-app/src/about.rs (credits stripped).

use adw::prelude::*;
use gtk::glib::object::IsA;

use crate::identity::{about_comments, about_debug_info, APP_ID, APP_NAME};

/// Present the About dialog. Display name and application ID are visible.
pub fn present(parent: &impl IsA<gtk::Widget>) {
    let dialog = adw::AboutDialog::builder()
        .application_name(APP_NAME)
        .application_icon(APP_ID)
        .developer_name("Git Manager contributors")
        .version(env!("CARGO_PKG_VERSION"))
        .comments(about_comments())
        .debug_info(about_debug_info())
        .license_type(gtk::License::Gpl30)
        .build();
    dialog.add_acknowledgement_section(
        Some("Linked at runtime, not bundled"),
        &["GTK 4", "Libadwaita", "libgit2"],
    );
    dialog.add_legal_section(
        "GTK 4, Libadwaita, libgit2",
        None,
        gtk::License::Custom,
        Some("Linked at runtime from the distro, not bundled (GNU LGPL 2.1+)."),
    );
    dialog.present(Some(parent));
}
