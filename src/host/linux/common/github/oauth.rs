//! libsoup 3 transport for GitHub protocol calls.

use gtk::gio;
use gtk::glib;
use soup::prelude::*;

use super::chrome::effective_client_id;
use super::secret::LibsecretTokenStore;
use crate::github::{
    encode_form_urlencoded, github_refresh_is_allowed, github_user_agent, prepare_github_session,
    renew_github_session, sanitize_error_text, unix_now, GitHubError, GitHubTransport,
    GithubNetworkReason, TransportResponse, ACCEPT_GITHUB_JSON, ACCEPT_JSON, GITHUB_API_VERSION,
};

pub struct Soup3Transport {
    session: soup::Session,
}

impl Soup3Transport {
    /// Constructs a session. Does not send.
    #[must_use]
    pub fn new() -> Self {
        let session = soup::Session::new();
        session.set_user_agent(&github_user_agent());
        Self { session }
    }

    fn send_message(&self, msg: &soup::Message) -> Result<TransportResponse, GitHubError> {
        let bytes = self
            .session
            .send_and_read(msg, gio::Cancellable::NONE)
            .map_err(|err| GitHubError::Transport(sanitize_error_text(&err.to_string())))?;
        let status = u16::try_from(msg.status_code()).unwrap_or(0);
        let body = String::from_utf8_lossy(bytes.as_ref()).into_owned();
        Ok(TransportResponse { status, body })
    }
}

impl Default for Soup3Transport {
    fn default() -> Self {
        Self::new()
    }
}

impl GitHubTransport for Soup3Transport {
    fn post_form(
        &self,
        url: &str,
        fields: &[(&str, &str)],
    ) -> Result<TransportResponse, GitHubError> {
        let body = encode_form_urlencoded(fields);
        let msg = soup::Message::new("POST", url)
            .map_err(|_| GitHubError::Transport("invalid request URL".into()))?;
        let Some(headers) = msg.request_headers() else {
            return Err(GitHubError::Transport("missing request headers".into()));
        };
        headers.replace("Accept", ACCEPT_JSON);
        msg.set_request_body_from_bytes(
            Some("application/x-www-form-urlencoded"),
            Some(&glib::Bytes::from(body.as_bytes())),
        );
        self.send_message(&msg)
    }

    fn get_bearer(&self, url: &str, access_token: &str) -> Result<TransportResponse, GitHubError> {
        self.bearer_with_session("GET", url, access_token, None)
    }

    fn post_json_bearer(
        &self,
        url: &str,
        access_token: &str,
        body: &str,
    ) -> Result<TransportResponse, GitHubError> {
        self.bearer_with_session("POST", url, access_token, Some(body))
    }

    fn patch_json_bearer(
        &self,
        url: &str,
        access_token: &str,
        body: &str,
    ) -> Result<TransportResponse, GitHubError> {
        self.bearer_with_session("PATCH", url, access_token, Some(body))
    }
}

impl Soup3Transport {
    /// Bearer call for an explicit GitHub action. Renews an expired or rejected
    /// user access token once, then retries. Device-flow `POST` form does not
    /// come through here. Does not POST when the reason is not an explicit action.
    fn bearer_with_session(
        &self,
        method: &str,
        url: &str,
        access_token: &str,
        body: Option<&str>,
    ) -> Result<TransportResponse, GitHubError> {
        let reason = GithubNetworkReason::UserAction;
        let mut store = LibsecretTokenStore::new();
        let now = unix_now();
        let client_id = effective_client_id(None);
        let token = match prepare_github_session(&mut store, self, &client_id, reason, now) {
            Ok(Some(tokens)) => tokens.access_token,
            Ok(None) => access_token.to_string(),
            Err(GitHubError::SessionInvalid) => {
                return Ok(TransportResponse {
                    status: 401,
                    body: r#"{"message":"Bad credentials"}"#.to_string(),
                });
            }
            Err(_) => access_token.to_string(),
        };
        let response = self.dispatch_bearer(method, url, &token, body)?;
        if response.status != 401 || !github_refresh_is_allowed(reason) {
            return Ok(response);
        }
        match renew_github_session(&mut store, self, &client_id, now, Some(token.as_str())) {
            Ok(fresh) => self.dispatch_bearer(method, url, &fresh.access_token, body),
            Err(_) => Ok(response),
        }
    }

    fn dispatch_bearer(
        &self,
        method: &str,
        url: &str,
        access_token: &str,
        body: Option<&str>,
    ) -> Result<TransportResponse, GitHubError> {
        let msg = soup::Message::new(method, url)
            .map_err(|_| GitHubError::Transport("invalid request URL".into()))?;
        let Some(headers) = msg.request_headers() else {
            return Err(GitHubError::Transport("missing request headers".into()));
        };
        headers.replace("Accept", ACCEPT_GITHUB_JSON);
        headers.replace("X-GitHub-Api-Version", GITHUB_API_VERSION);
        let authorization = format!("Bearer {access_token}");
        headers.replace("Authorization", &authorization);
        if let Some(body) = body {
            msg.set_request_body_from_bytes(
                Some("application/json"),
                Some(&glib::Bytes::from(body.as_bytes())),
            );
        }
        self.send_message(&msg)
    }
}
