//! Platform cache directory for archive identity JSON.

use std::path::PathBuf;

/// `{user cache}/git-manager/archive-identity`.
#[must_use]
pub(crate) fn platform_identity_cache_dir() -> PathBuf {
    glib::user_cache_dir()
        .join("git-manager")
        .join("archive-identity")
}
