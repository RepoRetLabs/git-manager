//! libsecret token store for GitHub OAuth. Does not hold token bytes.

use std::collections::HashMap;
use std::fmt;

use gtk::gio;

use crate::github::{
    github_oauth_secret_attributes, parse_stored_token_set, sanitize_error_text,
    token_set_secret_json, GitHubError, TokenSet, TokenStore, SECRET_ATTR_HOST, SECRET_ATTR_KIND,
    SECRET_ATTR_SERVICE, SECRET_LABEL_GITHUB_OAUTH, SECRET_SCHEMA_NAME,
};

/// libsecret [`TokenStore`] for GitHub OAuth. Does not hold token bytes.
#[derive(Clone, Default)]
pub struct LibsecretTokenStore;

impl fmt::Debug for LibsecretTokenStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LibsecretTokenStore").finish()
    }
}

impl LibsecretTokenStore {
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl TokenStore for LibsecretTokenStore {
    fn save(&mut self, tokens: &TokenSet) -> Result<(), GitHubError> {
        let payload = token_set_secret_json(tokens)?;
        libsecret::password_store_sync(
            Some(&github_oauth_schema()),
            github_oauth_secret_attributes(),
            None,
            SECRET_LABEL_GITHUB_OAUTH,
            &payload,
            gio::Cancellable::NONE,
        )
        .map_err(|err| GitHubError::Store(sanitize_error_text(&err.to_string())))
    }

    fn load(&self) -> Result<Option<TokenSet>, GitHubError> {
        match libsecret::password_lookup_sync(
            Some(&github_oauth_schema()),
            github_oauth_secret_attributes(),
            gio::Cancellable::NONE,
        ) {
            Ok(Some(secret)) => parse_stored_token_set(&secret).map(Some),
            Ok(None) => Ok(None),
            Err(err) => Err(GitHubError::Store(sanitize_error_text(&err.to_string()))),
        }
    }

    fn delete(&mut self) -> Result<(), GitHubError> {
        libsecret::password_clear_sync(
            Some(&github_oauth_schema()),
            github_oauth_secret_attributes(),
            gio::Cancellable::NONE,
        )
        .map_err(|err| GitHubError::Store(sanitize_error_text(&err.to_string())))
    }
}

fn github_oauth_schema() -> libsecret::Schema {
    libsecret::Schema::new(
        SECRET_SCHEMA_NAME,
        libsecret::SchemaFlags::NONE,
        HashMap::from([
            (SECRET_ATTR_SERVICE, libsecret::SchemaAttributeType::String),
            (SECRET_ATTR_HOST, libsecret::SchemaAttributeType::String),
            (SECRET_ATTR_KIND, libsecret::SchemaAttributeType::String),
        ]),
    )
}
