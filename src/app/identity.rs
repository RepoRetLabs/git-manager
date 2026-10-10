//! Lockstep application identity. Display name and application ID are also
//! shown on the About dialog.
//!
//! Extracted from markdown-editor crates/md-app/src/identity.rs.
//! Rename APP_ID, APP_ICON, APP_ICON_SYMBOLIC, APP_ICON_BUSY_SYMBOLIC,
//! APP_NAME, and BINARY together with desktop, schema, and icon.

/// Working application ID. Keep in lockstep with the desktop file, GSettings
/// schema id, and icon name.
pub const APP_ID: &str = "io.github.gitmanager.GitManager";

/// Full-colour application icon. The icon name is the application ID.
pub const APP_ICON: &str = APP_ID;

/// Symbolic application icon (`{APP_ID}-symbolic`). Recolors with `currentColor`.
pub const APP_ICON_SYMBOLIC: &str = "io.github.gitmanager.GitManager-symbolic";

/// Busy dial (`{APP_ID}-busy-symbolic`): same ring with a notch, CSS-rotated.
pub const APP_ICON_BUSY_SYMBOLIC: &str = "io.github.gitmanager.GitManager-busy-symbolic";

/// Product display name (About dialog and window title).
pub const APP_NAME: &str = "Git Manager";

/// Installed binary name.
pub const BINARY: &str = "git-mgr";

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbolic_icon_name_matches_app_id() {
        assert_eq!(APP_ICON, APP_ID);
        assert!(!APP_ICON.ends_with("-symbolic"));
        assert_eq!(APP_ICON_SYMBOLIC, format!("{APP_ID}-symbolic"));
        assert_eq!(APP_ICON_BUSY_SYMBOLIC, format!("{APP_ID}-busy-symbolic"));
    }
}
