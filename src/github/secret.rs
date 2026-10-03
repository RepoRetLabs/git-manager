//! GitHub protocol leaf. Types and errors live in `mod.rs`.

use super::*;
use gtk::gio;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::fmt;

/// In-memory [`TokenStore`]. Does not touch the session bus or disk.
#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryTokenStore {
    inner: Option<TokenSet>,
}

#[cfg(test)]
impl MemoryTokenStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

#[cfg(test)]
impl TokenStore for MemoryTokenStore {
    fn save(&mut self, tokens: &TokenSet) -> Result<(), GitHubError> {
        self.inner = Some(tokens.clone());
        Ok(())
    }

    fn load(&self) -> Result<Option<TokenSet>, GitHubError> {
        Ok(self.inner.clone())
    }

    fn delete(&mut self) -> Result<(), GitHubError> {
        self.inner = None;
        Ok(())
    }
}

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

/// Locked libsecret attributes for the GitHub OAuth item (T9).
#[must_use]
pub fn github_oauth_secret_attributes() -> HashMap<&'static str, &'static str> {
    HashMap::from([
        (SECRET_ATTR_SERVICE, SECRET_SERVICE_GITHUB),
        (SECRET_ATTR_HOST, SECRET_HOST_GITHUB),
        (SECRET_ATTR_KIND, SECRET_KIND_OAUTH),
    ])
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

pub(crate) fn token_set_secret_json(tokens: &TokenSet) -> Result<String, GitHubError> {
    let mut map = Map::new();
    map.insert(
        "access_token".into(),
        Value::String(tokens.access_token.clone()),
    );
    if let Some(refresh) = &tokens.refresh_token {
        map.insert("refresh_token".into(), Value::String(refresh.clone()));
    }
    if let Some(expires_in) = tokens.expires_in {
        map.insert("expires_in".into(), Value::Number(expires_in.into()));
    }
    if let Some(refresh_expires) = tokens.refresh_token_expires_in {
        map.insert(
            "refresh_token_expires_in".into(),
            Value::Number(refresh_expires.into()),
        );
    }
    if let Some(access_expires_at) = tokens.access_expires_at {
        map.insert(
            "access_expires_at".into(),
            Value::Number(access_expires_at.into()),
        );
    }
    if let Some(refresh_expires_at) = tokens.refresh_expires_at {
        map.insert(
            "refresh_expires_at".into(),
            Value::Number(refresh_expires_at.into()),
        );
    }
    if let Some(token_type) = &tokens.token_type {
        map.insert("token_type".into(), Value::String(token_type.clone()));
    }
    serde_json::to_string(&Value::Object(map))
        .map_err(|_| GitHubError::Json("could not encode token payload".into()))
}

pub(crate) fn parse_stored_token_set(secret: &str) -> Result<TokenSet, GitHubError> {
    let value: Value = serde_json::from_str(secret)
        .map_err(|_| GitHubError::Json("stored token payload is not JSON".into()))?;
    let Value::Object(map) = value else {
        return Err(GitHubError::Json(
            "stored token payload is not a JSON object".into(),
        ));
    };
    parse_token_set(&map)
}
