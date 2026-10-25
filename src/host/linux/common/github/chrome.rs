//! GitHub client id and sign-out against `gio::Settings`.

use gtk::gio;

use crate::github::{compile_time_client_id, resolve_client_id, GitHubError, TokenStore};

/// [`resolve_client_id`] of the compile-time ID and any saved public ID.
#[must_use]
pub fn effective_client_id(settings: Option<&gio::Settings>) -> String {
    resolve_client_id(
        compile_time_client_id(),
        &crate::settings::load_github_client_id(settings),
    )
}

/// Delete the token store and clear `github-login` (T13).
pub fn sign_out_session(
    store: &mut impl TokenStore,
    settings: Option<&gio::Settings>,
) -> Result<(), GitHubError> {
    let deleted = store.delete();
    let cleared = crate::settings::store_github_login(settings, "");
    if settings.is_none() {
        return deleted;
    }
    cleared.map_err(|err| GitHubError::Store(err.to_string()))?;
    deleted
}
