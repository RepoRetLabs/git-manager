//! Anonymous libsoup lookup for public GitHub repositories. No credentials.

use gtk::gio;
use soup::prelude::*;

use crate::github::{
    github_user_agent, sanitize_error_text, AnonResponse, AnonymousLookup, GitHubError,
    ACCEPT_GITHUB_JSON, GITHUB_API_VERSION,
};

/// Production lookup (clone step 7c). Each call makes its own libsoup
/// session on the calling thread: no token store, no Authorization.
pub struct AnonymousSoup3Lookup;

/// The anonymous `GET`: GitHub JSON headers and never credentials.
pub fn anonymous_request(url: &str) -> Result<soup::Message, GitHubError> {
    let msg = soup::Message::new("GET", url)
        .map_err(|_| GitHubError::Transport("invalid request URL".into()))?;
    let Some(headers) = msg.request_headers() else {
        return Err(GitHubError::Transport("missing request headers".into()));
    };
    headers.replace("Accept", ACCEPT_GITHUB_JSON);
    headers.replace("X-GitHub-Api-Version", GITHUB_API_VERSION);
    Ok(msg)
}

/// Seconds before an anonymous lookup gives up. A
/// timeout is a transport error, so a Pull refresh counts it as Skipped.
pub const ANON_LOOKUP_TIMEOUT_SECS: u32 = 5;

impl AnonymousLookup for AnonymousSoup3Lookup {
    fn get_anonymous(&self, url: &str) -> Result<AnonResponse, GitHubError> {
        get_anonymous_within(url, ANON_LOOKUP_TIMEOUT_SECS)
    }

    fn get_anonymous_no_redirect(&self, url: &str) -> Result<AnonResponse, GitHubError> {
        get_anonymous_no_redirect_within(url, ANON_LOOKUP_TIMEOUT_SECS)
    }
}

/// The anonymous `GET` with an I/O timeout of `secs` seconds.
pub(super) fn get_anonymous_within(url: &str, secs: u32) -> Result<AnonResponse, GitHubError> {
    get_anonymous_within_policy(url, secs, false)
}

pub(super) fn get_anonymous_no_redirect_within(
    url: &str,
    secs: u32,
) -> Result<AnonResponse, GitHubError> {
    get_anonymous_within_policy(url, secs, true)
}

fn get_anonymous_within_policy(
    url: &str,
    secs: u32,
    no_redirect: bool,
) -> Result<AnonResponse, GitHubError> {
    let msg = anonymous_request(url)?;
    if no_redirect {
        msg.set_flags(soup::MessageFlags::NO_REDIRECT);
    }
    let session = soup::Session::new();
    session.set_user_agent(&github_user_agent());
    session.set_timeout(secs);
    let bytes = session
        .send_and_read(&msg, gio::Cancellable::NONE)
        .map_err(|err| GitHubError::Transport(sanitize_error_text(&err.to_string())))?;
    let rate_limit_remaining = msg
        .response_headers()
        .and_then(|headers| headers.one("X-RateLimit-Remaining"))
        .and_then(|value| value.trim().parse().ok());
    Ok(AnonResponse {
        status: u16::try_from(msg.status_code()).unwrap_or(0),
        rate_limit_remaining,
        body: String::from_utf8_lossy(bytes.as_ref()).into_owned(),
    })
}
