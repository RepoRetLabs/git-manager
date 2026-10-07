//! GitHub protocol leaf. Types and errors live in `mod.rs`.

use super::*;
use gtk::gio;
use gtk::glib;
use serde_json::{Map, Value};
use soup::prelude::*;

/// Public GitHub App client id. Empty is valid; requests then error.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitHubClient {
    client_id: String,
}

impl GitHubClient {
    /// Empty `client_id` is allowed (packagers may omit it).
    #[must_use]
    pub fn new(client_id: impl Into<String>) -> Self {
        Self {
            client_id: client_id.into(),
        }
    }

    #[must_use]
    #[allow(dead_code)] // token refresh API
    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    /// `false` when Sign in must stay hidden.
    #[must_use]
    #[allow(dead_code)] // token refresh API
    pub fn is_configured(&self) -> bool {
        !self.client_id.is_empty()
    }

    pub fn request_device_code(
        &self,
        transport: &impl GitHubTransport,
    ) -> Result<DeviceCode, GitHubError> {
        request_device_code(transport, &self.client_id)
    }

    pub fn exchange_device_code(
        &self,
        transport: &impl GitHubTransport,
        device_code: &str,
    ) -> Result<PollStatus, GitHubError> {
        exchange_device_code(transport, &self.client_id, device_code)
    }

    pub fn refresh_tokens(
        &self,
        transport: &impl GitHubTransport,
        refresh_token: &str,
    ) -> Result<TokenSet, GitHubError> {
        refresh_tokens(transport, &self.client_id, refresh_token)
    }

    pub fn get_user(
        &self,
        transport: &impl GitHubTransport,
        access_token: &str,
    ) -> Result<GitHubUser, GitHubError> {
        get_user(transport, access_token)
    }

    pub fn list_user_repos(
        &self,
        transport: &impl GitHubTransport,
        access_token: &str,
    ) -> Result<GithubRepoList, GitHubError> {
        list_user_repos(transport, access_token)
    }

    #[allow(dead_code)] // free function is the test seam; this wrapper stays on the client
    pub fn create_user_repo(
        &self,
        transport: &impl GitHubTransport,
        access_token: &str,
        name: &str,
        private: bool,
        description: Option<&str>,
    ) -> Result<GithubRemoteRepo, GitHubError> {
        create_user_repo(transport, access_token, name, private, description)
    }

    pub fn create_github_repo(
        &self,
        transport: &impl GitHubTransport,
        access_token: &str,
        owner: &str,
        login: &str,
        name: &str,
        private: bool,
        description: Option<&str>,
        license_template: Option<&str>,
    ) -> Result<GithubRemoteRepo, GitHubError> {
        create_github_repo(
            transport,
            access_token,
            owner,
            login,
            name,
            private,
            description,
            license_template,
        )
    }

    pub fn list_user_orgs(
        &self,
        transport: &impl GitHubTransport,
        access_token: &str,
    ) -> Result<Vec<String>, GitHubError> {
        list_user_orgs(transport, access_token)
    }

    pub fn list_repo_pulls(
        &self,
        transport: &impl GitHubTransport,
        access_token: &str,
        repo: &GithubRepoRef,
    ) -> Result<Vec<GithubPull>, GitHubError> {
        list_repo_pulls(transport, access_token, repo)
    }

    pub fn list_repo_issues(
        &self,
        transport: &impl GitHubTransport,
        access_token: &str,
        repo: &GithubRepoRef,
    ) -> Result<Vec<GithubIssue>, GitHubError> {
        list_repo_issues(transport, access_token, repo)
    }

    pub fn get_repo_about(
        &self,
        transport: &impl GitHubTransport,
        access_token: &str,
        repo: &GithubRepoRef,
    ) -> Result<GithubRepoAbout, GitHubError> {
        get_repo_about(transport, access_token, repo)
    }

    pub fn repo_name_exists(
        &self,
        transport: &impl GitHubTransport,
        access_token: &str,
        repo: &GithubRepoRef,
    ) -> Result<bool, GitHubError> {
        github_repo_name_exists(transport, access_token, repo)
    }

    pub fn update_repo_about(
        &self,
        transport: &impl GitHubTransport,
        access_token: &str,
        repo: &GithubRepoRef,
        description: &str,
    ) -> Result<GithubRepoAbout, GitHubError> {
        update_repo_about(transport, access_token, repo, description)
    }
}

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

pub(crate) fn github_user_agent() -> String {
    format!(
        "{}/{} (+{})",
        crate::identity::BINARY,
        env!("CARGO_PKG_VERSION"),
        crate::identity::APP_ID
    )
}

fn encode_form_urlencoded(fields: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for (i, (key, value)) in fields.iter().enumerate() {
        if i > 0 {
            out.push('&');
        }
        append_form_component(&mut out, key);
        out.push('=');
        append_form_component(&mut out, value);
    }
    out
}

fn append_form_component(out: &mut String, value: &str) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for byte in value.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(char::from(*byte));
            }
            b' ' => out.push('+'),
            other => {
                out.push('%');
                out.push(char::from(HEX[(other >> 4) as usize]));
                out.push(char::from(HEX[(other & 0x0f) as usize]));
            }
        }
    }
}

pub(crate) fn sanitize_error_text(text: &str) -> String {
    if text.contains("ghu_")
        || text.contains("ghr_")
        || text.contains("Bearer ")
        || text.contains("access_token")
        || text.contains("refresh_token")
        || text.contains("Authorization")
    {
        "request failed".into()
    } else {
        text.to_string()
    }
}

pub fn is_allowed_verification_uri(uri: &str) -> bool {
    uri == ALLOWED_VERIFICATION_URI
}

/// `Ok` only for the allowlisted device page. Does not invoke `UriLauncher` (T14).
pub fn verification_uri_to_open(uri: &str) -> Result<&str, GitHubError> {
    if is_allowed_verification_uri(uri) {
        Ok(ALLOWED_VERIFICATION_URI)
    } else {
        Err(GitHubError::InvalidVerificationUri(uri.to_string()))
    }
}

/// `POST` `client_id` only (no secret, no scopes).
pub fn request_device_code(
    transport: &impl GitHubTransport,
    client_id: &str,
) -> Result<DeviceCode, GitHubError> {
    if client_id.is_empty() {
        return Err(GitHubError::EmptyClientId);
    }
    let response = transport.post_form(DEVICE_CODE_URL, &[("client_id", client_id)])?;
    let map = json_object_or_status(response.status, &response.body)?;
    if let Some(code) = oauth_error_name(&map) {
        return Err(GitHubError::OAuthError(code.to_string()));
    }
    parse_device_code_map(&map)
}

/// Parse a device-code JSON object. Missing fields and a bad URI are errors.
#[cfg(test)]
pub fn parse_device_code_response(body: &str) -> Result<DeviceCode, GitHubError> {
    let map = json_object(body)?;
    if let Some(code) = oauth_error_name(&map) {
        return Err(GitHubError::OAuthError(code.to_string()));
    }
    parse_device_code_map(&map)
}

/// `POST` `client_id`, `device_code`, and the device-code grant. No secret.
pub fn exchange_device_code(
    transport: &impl GitHubTransport,
    client_id: &str,
    device_code: &str,
) -> Result<PollStatus, GitHubError> {
    if client_id.is_empty() {
        return Err(GitHubError::EmptyClientId);
    }
    if device_code.is_empty() {
        return Err(GitHubError::MissingField("device_code"));
    }
    let response = transport.post_form(
        TOKEN_URL,
        &[
            ("client_id", client_id),
            ("device_code", device_code),
            ("grant_type", DEVICE_CODE_GRANT_TYPE),
        ],
    )?;
    parse_poll_status_or_http(response.status, &response.body)
}

/// Parse one token-endpoint poll body (`error` or `access_token`).
#[cfg(test)]
pub fn parse_poll_response(body: &str) -> Result<PollStatus, GitHubError> {
    parse_poll_map(&json_object(body)?)
}

/// `POST` `grant_type=refresh_token`, `client_id`, `refresh_token`. No secret.
pub fn refresh_tokens(
    transport: &impl GitHubTransport,
    client_id: &str,
    refresh_token: &str,
) -> Result<TokenSet, GitHubError> {
    if client_id.is_empty() {
        return Err(GitHubError::EmptyClientId);
    }
    if refresh_token.is_empty() {
        return Err(GitHubError::MissingField("refresh_token"));
    }
    let response = transport.post_form(
        TOKEN_URL,
        &[
            ("grant_type", REFRESH_GRANT_TYPE),
            ("client_id", client_id),
            ("refresh_token", refresh_token),
        ],
    )?;
    parse_refresh_status_or_http(response.status, &response.body)
}

/// Parse a refresh-token JSON body. Tests call this directly.
#[cfg(test)]
pub fn parse_refresh_response(body: &str) -> Result<TokenSet, GitHubError> {
    parse_refresh_map(&json_object(body)?)
}

/// `GET /user` with a bearer access token.
pub fn get_user(
    transport: &impl GitHubTransport,
    access_token: &str,
) -> Result<GitHubUser, GitHubError> {
    if access_token.is_empty() {
        return Err(GitHubError::MissingField("access_token"));
    }
    let response = transport.get_bearer(USER_URL, access_token)?;
    match response.status {
        200 => parse_user(&response.body),
        401 => Err(GitHubError::SessionInvalid),
        other => Err(GitHubError::HttpStatus(other)),
    }
}

/// Parse `GET /user` JSON (`login` required).
pub fn parse_user(body: &str) -> Result<GitHubUser, GitHubError> {
    let map = json_object(body)?;
    Ok(GitHubUser {
        login: require_string(&map, "login")?,
    })
}

fn parse_device_code_map(map: &Map<String, Value>) -> Result<DeviceCode, GitHubError> {
    let user_code = require_string(map, "user_code")?;
    let device_code = require_string(map, "device_code")?;
    let interval = require_u64(map, "interval")?;
    let expires_in = require_u64(map, "expires_in")?;
    let verification_uri = require_string(map, "verification_uri")?;
    if !is_allowed_verification_uri(&verification_uri) {
        return Err(GitHubError::InvalidVerificationUri(verification_uri));
    }
    Ok(DeviceCode {
        user_code,
        device_code,
        interval,
        expires_in,
        verification_uri,
    })
}

fn parse_poll_status_or_http(status: u16, body: &str) -> Result<PollStatus, GitHubError> {
    let map = json_object_or_status(status, body)?;
    parse_poll_map(&map)
}

fn parse_poll_map(map: &Map<String, Value>) -> Result<PollStatus, GitHubError> {
    if let Some(code) = oauth_error_name(map) {
        return match code {
            "authorization_pending" => Ok(PollStatus::Pending),
            "slow_down" => Ok(PollStatus::SlowDown {
                extra_seconds: optional_u64(map, "interval")
                    .unwrap_or(SLOW_DOWN_DEFAULT_EXTRA_SECONDS),
            }),
            "access_denied" => Ok(PollStatus::Denied),
            "expired_token" | "token_expired" => Ok(PollStatus::Expired),
            "device_flow_disabled" => Ok(PollStatus::DeviceFlowDisabled),
            "incorrect_device_code" | "bad_verification_code" => {
                Ok(PollStatus::IncorrectDeviceCode)
            }
            other => Err(GitHubError::OAuthError(other.to_string())),
        };
    }
    Ok(PollStatus::Success(parse_token_set(map)?))
}

fn parse_refresh_status_or_http(status: u16, body: &str) -> Result<TokenSet, GitHubError> {
    let map = json_object_or_status(status, body)?;
    parse_refresh_map(&map)
}

fn parse_refresh_map(map: &Map<String, Value>) -> Result<TokenSet, GitHubError> {
    if let Some(code) = oauth_error_name(map) {
        return match code {
            "bad_refresh_token" => Err(GitHubError::BadRefreshToken),
            other => Err(GitHubError::OAuthError(other.to_string())),
        };
    }
    parse_token_set(map)
}

pub(crate) fn parse_token_set(map: &Map<String, Value>) -> Result<TokenSet, GitHubError> {
    Ok(TokenSet {
        access_token: require_string(map, "access_token")?,
        refresh_token: optional_string(map, "refresh_token"),
        expires_in: optional_u64(map, "expires_in"),
        refresh_token_expires_in: optional_u64(map, "refresh_token_expires_in"),
        token_type: optional_string(map, "token_type"),
        access_expires_at: optional_i64(map, "access_expires_at"),
        refresh_expires_at: optional_i64(map, "refresh_expires_at"),
    })
}

pub(crate) fn json_array(body: &str) -> Result<Vec<Value>, GitHubError> {
    let value: Value =
        serde_json::from_str(body).map_err(|err| GitHubError::Json(err.to_string()))?;
    match value {
        Value::Array(items) => Ok(items),
        _ => Err(GitHubError::Json("response is not a JSON array".into())),
    }
}

pub(crate) fn require_bool(
    map: &Map<String, Value>,
    key: &'static str,
) -> Result<bool, GitHubError> {
    match map.get(key) {
        Some(Value::Bool(value)) => Ok(*value),
        _ => Err(GitHubError::MissingField(key)),
    }
}

pub(crate) fn json_object(body: &str) -> Result<Map<String, Value>, GitHubError> {
    let value: Value =
        serde_json::from_str(body).map_err(|err| GitHubError::Json(err.to_string()))?;
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(GitHubError::Json("response is not a JSON object".into())),
    }
}

fn json_object_or_status(status: u16, body: &str) -> Result<Map<String, Value>, GitHubError> {
    match json_object(body) {
        Ok(map) => Ok(map),
        Err(err) => {
            if (200..300).contains(&status) {
                Err(err)
            } else {
                Err(GitHubError::HttpStatus(status))
            }
        }
    }
}

fn oauth_error_name(map: &Map<String, Value>) -> Option<&str> {
    map.get("error")
        .and_then(Value::as_str)
        .filter(|code| !code.is_empty())
}

pub(crate) fn require_string(
    map: &Map<String, Value>,
    key: &'static str,
) -> Result<String, GitHubError> {
    match map.get(key) {
        Some(Value::String(value)) if !value.is_empty() => Ok(value.clone()),
        _ => Err(GitHubError::MissingField(key)),
    }
}

pub(crate) fn optional_string(map: &Map<String, Value>, key: &str) -> Option<String> {
    map.get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

pub(crate) fn require_u64(map: &Map<String, Value>, key: &'static str) -> Result<u64, GitHubError> {
    optional_u64(map, key).ok_or(GitHubError::MissingField(key))
}

fn optional_u64(map: &Map<String, Value>, key: &str) -> Option<u64> {
    map.get(key).and_then(Value::as_u64)
}

pub(crate) fn optional_i64(map: &Map<String, Value>, key: &str) -> Option<i64> {
    match map.get(key)? {
        Value::Number(number) => number
            .as_i64()
            .or_else(|| number.as_u64().and_then(|value| i64::try_from(value).ok())),
        _ => None,
    }
}
