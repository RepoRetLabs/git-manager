//! Lockstep application identity. Display name and application ID are also
//! shown on the About dialog.
//!
//! Extracted from markdown-editor crates/md-app/src/identity.rs.
//! Rename APP_ID, APP_NAME, and BINARY together with desktop, schema, and icon.

/// Working application ID. Keep in lockstep with the desktop file, GSettings
/// schema id, and icon name.
pub const APP_ID: &str = "io.github.gitmanager.GitManager";

/// Product display name (About dialog and window title).
pub const APP_NAME: &str = "Git Manager";

/// Installed binary name.
pub const BINARY: &str = "git-manager";

/// Visible About comments; includes the application ID.
#[must_use]
pub fn about_comments() -> String {
    format!("Native GNOME application. Application ID: {APP_ID}")
}

/// About troubleshooting / debug-info; includes the application ID.
#[must_use]
pub fn about_debug_info() -> String {
    format!("application-id={APP_ID}\nbinary={BINARY}\n")
}
