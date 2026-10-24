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

/// Application id for `./src/build/run-dev.sh`. The installed id stays
/// [`APP_ID`]. Settings, the icon, and the secret schema stay on [`APP_ID`].
pub const DEV_APP_ID: &str = "io.github.gitmanager.GitManager.Devel";

/// Window title for the developer id.
pub const DEV_APP_NAME: &str = "Git Manager (dev)";

/// `run-dev.sh` sets this to `1`. The installed `git-mgr` does not.
pub const DEV_ENV: &str = "GIT_MGR_DEVEL";

/// Installed binary name.
pub const BINARY: &str = "git-mgr";

/// True when this process was launched by `run-dev.sh`.
#[must_use]
pub fn devel_requested() -> bool {
    std::env::var(DEV_ENV).ok().as_deref() == Some("1")
}

/// Session-bus name for this process. The developer name does not own the
/// installed name, so both can stay open.
#[must_use]
pub fn running_app_id(devel: bool) -> &'static str {
    if devel {
        DEV_APP_ID
    } else {
        APP_ID
    }
}

/// Window title for this process.
#[must_use]
pub fn running_app_name(devel: bool) -> &'static str {
    if devel {
        DEV_APP_NAME
    } else {
        APP_NAME
    }
}

/// Visible About comments; includes the application ID.
#[must_use]
pub fn about_comments() -> String {
    format!("Native GNOME application. Application ID: {APP_ID}")
}

/// About troubleshooting / debug-info; includes the application ID.
#[must_use]
pub fn about_debug_info() -> String {
    let id = running_app_id(devel_requested());
    format!("application-id={id}\nbinary={BINARY}\n")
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
        assert_eq!(running_app_id(false), APP_ID);
        assert_eq!(running_app_id(true), DEV_APP_ID);
        assert!(DEV_APP_ID.starts_with(APP_ID));
        assert_ne!(DEV_APP_ID, APP_ID);
        assert_eq!(running_app_name(false), APP_NAME);
        assert_eq!(running_app_name(true), DEV_APP_NAME);
    }
}
