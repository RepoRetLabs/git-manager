//! Load and remember recent repository paths in GSettings.
//!
//! Absolute local filesystem paths only. Never contents, diffs, or credentials.
//! Merge order and display labels stay in [`crate::library::recents`].

use std::path::Path;

use gtk::gio;

use crate::library::recents::{merge_recent, KEY_RECENT_REPOSITORIES, RECENT_CAP};

#[must_use]
pub(crate) fn load(settings: Option<&gio::Settings>) -> Vec<String> {
    crate::settings::string_list(settings, KEY_RECENT_REPOSITORIES)
        .into_iter()
        .filter(|path| !path.is_empty())
        .collect()
}

/// Remember a successfully opened repo. No-op if settings is None.
/// Store the path as UTF-8 (`to_string_lossy`). Prefer canonicalize when it
/// succeeds, else the absolute path as given. Skip if not absolute after that.
pub(crate) fn remember(
    settings: Option<&gio::Settings>,
    path: &Path,
) -> Result<(), crate::settings::SettingsWriteError> {
    let Some(settings) = settings else {
        return Err(crate::settings::SettingsWriteError::NotStored);
    };
    let stored = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if !stored.is_absolute() {
        return Ok(());
    }
    let opened = stored.to_string_lossy();
    let merged = merge_recent(&load(Some(settings)), opened.as_ref(), RECENT_CAP);
    crate::settings::set_string_list(settings, KEY_RECENT_REPOSITORIES, &merged)
}
