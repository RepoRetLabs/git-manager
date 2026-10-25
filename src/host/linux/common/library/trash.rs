//! Move a path to the desktop trash. No shell.

use std::path::Path;

use gtk::gio::prelude::FileExt;

/// Move `path` to the desktop trash. No shell.
pub(crate) fn trash_path(path: &Path) -> Result<(), String> {
    gtk::gio::File::for_path(path)
        .trash(gtk::gio::Cancellable::NONE)
        .map_err(|err| err.to_string())
}
