//! GitHub protocol leaf. Explicit-action refresh of a GitHub App user token.
//!
//! User access tokens expire after eight hours (`expires_in` 28800). The
//! refresh token lasts about six months. `expires_in` on a saved secret is the
//! lifetime at issue time, not a remaining countdown. The deadline is
//! `access_expires_at` (Unix seconds). A secret written before that field
//! existed has no deadline; the next rejected call refreshes once.
//!
//! Refresh POSTs only for an explicit GitHub action. Open, timers, tab enter,
//! and FileMonitor do not. One refresh runs at a time so a second caller
//! cannot burn the rotated refresh token.

use super::*;
use std::fmt;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Non-empty stand-in so a remote URL can be checked without sending a token.
const HTTPS_URL_PROBE: &str = "ghu_url_probe_not_sent_xx";

/// Refresh this many seconds before the access-token deadline.
const ACCESS_SKEW_SECS: i64 = 120;

static REFRESH_LOCK: Mutex<()> = Mutex::new(());

/// Unix seconds. `0` when the clock is before the epoch.
#[must_use]
pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|dur| i64::try_from(dur.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// Record absolute deadlines from a just-issued `expires_in`.
///
/// Does not move a deadline that is already set. Does not treat a stored
/// `expires_in` as time remaining.
pub fn stamp_token_deadlines(tokens: &mut TokenSet, now_unix: i64) {
    if tokens.access_expires_at.is_none() {
        tokens.access_expires_at = tokens
            .expires_in
            .and_then(|secs| i64::try_from(secs).ok())
            .and_then(|secs| now_unix.checked_add(secs));
    }
    if tokens.refresh_expires_at.is_none() {
        tokens.refresh_expires_at = tokens
            .refresh_token_expires_in
            .and_then(|secs| i64::try_from(secs).ok())
            .and_then(|secs| now_unix.checked_add(secs));
    }
}

/// `true` when the access token should be replaced before it is sent.
#[must_use]
pub fn github_access_is_expired(tokens: &TokenSet, now_unix: i64) -> bool {
    tokens
        .access_expires_at
        .is_some_and(|deadline| now_unix.saturating_add(ACCESS_SKEW_SECS) >= deadline)
}

/// `true` when the refresh token can no longer be posted.
#[must_use]
pub fn github_refresh_is_expired(tokens: &TokenSet, now_unix: i64) -> bool {
    tokens
        .refresh_expires_at
        .is_some_and(|deadline| now_unix >= deadline)
}

/// GitHub App refresh tokens use the `ghr_` prefix.
#[must_use]
pub fn github_refresh_token_is_usable(token: &str) -> bool {
    let token = token.trim();
    token.len() >= 20
        && token.is_ascii()
        && token
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        && token.starts_with("ghr_")
}

/// Saved access token cannot be sent and cannot be renewed.
#[must_use]
pub fn github_saved_session_is_unrecoverable(tokens: &TokenSet) -> bool {
    github_saved_token_is_corrupt(&tokens.access_token)
        && tokens.refresh_token.as_deref().is_none_or(|token| {
            !github_refresh_token_is_usable(token) || github_refresh_is_expired(tokens, unix_now())
        })
}

/// Load the saved session, refreshing first when the access token is due.
///
/// `Ok(None)` is signed out. [`GitHubError::SessionInvalid`] means the refresh
/// token cannot repair the session. A transport or keyring failure returns
/// the saved access token when that token still has a usable shape, so the
/// caller can try it. Does not POST when `reason` is not an explicit action.
pub fn prepare_github_session(
    store: &mut impl TokenStore,
    transport: &impl GitHubTransport,
    client_id: &str,
    reason: GithubNetworkReason,
    now_unix: i64,
) -> Result<Option<TokenSet>, GitHubError> {
    let Some(tokens) = store.load()? else {
        return Ok(None);
    };
    let due = github_access_is_expired(&tokens, now_unix)
        || github_saved_token_is_corrupt(&tokens.access_token);
    if !due {
        return Ok(Some(tokens));
    }
    if !github_refresh_is_allowed(reason) {
        return Ok(Some(tokens));
    }
    let refresh_ok = tokens
        .refresh_token
        .as_deref()
        .is_some_and(github_refresh_token_is_usable)
        && !github_refresh_is_expired(&tokens, now_unix);
    if !refresh_ok {
        return Err(GitHubError::SessionInvalid);
    }
    match renew_github_session(
        store,
        transport,
        client_id,
        now_unix,
        Some(tokens.access_token.as_str()),
    ) {
        Ok(fresh) => Ok(Some(fresh)),
        Err(GitHubError::BadRefreshToken) | Err(GitHubError::SessionInvalid) => {
            Err(GitHubError::SessionInvalid)
        }
        Err(GitHubError::Transport(_) | GitHubError::Store(_))
            if !github_saved_token_is_corrupt(&tokens.access_token) =>
        {
            Ok(Some(tokens))
        }
        Err(err) => Err(err),
    }
}

/// Exchange the saved refresh token once. A caller that already stored a newer
/// access token is reused and not posted again.
pub fn renew_github_session(
    store: &mut impl TokenStore,
    transport: &impl GitHubTransport,
    client_id: &str,
    now_unix: i64,
    rejected_access: Option<&str>,
) -> Result<TokenSet, GitHubError> {
    let _guard = REFRESH_LOCK
        .lock()
        .map_err(|_| GitHubError::Store("GitHub token refresh was interrupted".into()))?;
    let Some(current) = store.load()? else {
        return Err(GitHubError::SessionInvalid);
    };
    if session_already_replaced(&current, rejected_access, now_unix) {
        return Ok(current);
    }
    let Some(refresh) = current
        .refresh_token
        .clone()
        .filter(|token| github_refresh_token_is_usable(token))
    else {
        return Err(GitHubError::SessionInvalid);
    };
    if github_refresh_is_expired(&current, now_unix) {
        return Err(GitHubError::BadRefreshToken);
    }
    let fresh = match GitHubClient::new(client_id).refresh_tokens(transport, &refresh) {
        Ok(mut fresh) => {
            stamp_token_deadlines(&mut fresh, now_unix);
            store.save(&fresh)?;
            fresh
        }
        Err(GitHubError::BadRefreshToken) => {
            if let Ok(Some(reloaded)) = store.load() {
                if reloaded.access_token != current.access_token
                    && !github_saved_token_is_corrupt(&reloaded.access_token)
                {
                    return Ok(reloaded);
                }
            }
            return Err(GitHubError::BadRefreshToken);
        }
        Err(err) => return Err(err),
    };
    Ok(fresh)
}

fn session_already_replaced(
    current: &TokenSet,
    rejected_access: Option<&str>,
    now_unix: i64,
) -> bool {
    if github_saved_token_is_corrupt(&current.access_token)
        || github_access_is_expired(current, now_unix)
    {
        return false;
    }
    match rejected_access {
        Some(rejected) => current.access_token != rejected,
        None => true,
    }
}

/// Git HTTPS failure after at most one refresh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GithubHttpsGitError {
    /// Refresh token was rejected, or the renewed access token was rejected.
    SessionInvalid,
    /// Git, keyring, or transport failure. Not a dead sign-in.
    Other(String),
}

impl fmt::Display for GithubHttpsGitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SessionInvalid => f.write_str("GitHub session is invalid"),
            Self::Other(msg) => f.write_str(msg),
        }
    }
}

/// Run one github.com HTTPS git call. Refreshes a due or rejected access token
/// once when `reason` allows it, then retries. No token is written into the
/// error.
pub fn github_run_https_git<T>(
    remote_url: &str,
    reason: GithubNetworkReason,
    client_id: &str,
    now_unix: i64,
    store: &mut impl TokenStore,
    transport: &impl GitHubTransport,
    mut op: impl FnMut(Option<&crate::git::HttpsPlaintextAuth>) -> Result<T, String>,
) -> Result<T, GithubHttpsGitError> {
    if github_mode_enter_uses_transport() || !github_oauth_git_https_is_allowed(reason) {
        return op(None).map_err(GithubHttpsGitError::Other);
    }
    // SSH and other hosts must not rotate the refresh token.
    if github_https_git_auth(remote_url, Some(HTTPS_URL_PROBE)).is_none() {
        return op(None).map_err(GithubHttpsGitError::Other);
    }
    let prepared = prepare_github_session(store, transport, client_id, reason, now_unix);
    let tokens = match prepared {
        Ok(Some(tokens)) => Some(tokens),
        Ok(None) => None,
        Err(GitHubError::SessionInvalid) | Err(GitHubError::BadRefreshToken) => {
            return Err(GithubHttpsGitError::SessionInvalid);
        }
        Err(_) => store.load().ok().flatten(),
    };
    let auth = tokens.as_ref().and_then(|tokens| {
        if github_saved_token_is_corrupt(&tokens.access_token) {
            None
        } else {
            github_https_git_auth(remote_url, Some(tokens.access_token.as_str()))
        }
    });
    if tokens
        .as_ref()
        .is_some_and(github_saved_session_is_unrecoverable)
        && auth.is_none()
    {
        return Err(GithubHttpsGitError::SessionInvalid);
    }
    let presented = auth.as_ref().map(|auth| auth.password().to_string());
    match op(auth.as_ref()) {
        Ok(value) => Ok(value),
        Err(err) if github_presented_token_was_rejected(presented.as_deref(), &err, reason) => {
            let rejected = presented.unwrap_or_default();
            match renew_github_session(store, transport, client_id, now_unix, Some(&rejected)) {
                Ok(fresh) => {
                    let retry =
                        github_https_git_auth(remote_url, Some(fresh.access_token.as_str()));
                    match op(retry.as_ref()) {
                        Ok(value) => Ok(value),
                        Err(err) if github_git_error_is_bad_credentials(&err) => {
                            Err(GithubHttpsGitError::SessionInvalid)
                        }
                        Err(err) => Err(GithubHttpsGitError::Other(err)),
                    }
                }
                Err(GitHubError::SessionInvalid) | Err(GitHubError::BadRefreshToken) => {
                    Err(GithubHttpsGitError::SessionInvalid)
                }
                Err(err) => Err(GithubHttpsGitError::Other(err.to_string())),
            }
        }
        Err(err) => Err(GithubHttpsGitError::Other(err)),
    }
}

fn github_presented_token_was_rejected(
    presented: Option<&str>,
    err: &str,
    reason: GithubNetworkReason,
) -> bool {
    presented.is_some_and(|token| !token.is_empty())
        && github_refresh_is_allowed(reason)
        && github_git_error_is_bad_credentials(err)
}
