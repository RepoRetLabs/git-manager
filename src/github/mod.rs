//! OAuth App **device flow** (RFC 8628) and `GET /user`.
//! The device-code request sends `scope=repo`.
//!
//! Public client only: a `client_id` may be empty or the test id [`TEST_CLIENT_ID`].
//! There is no `client_secret` field or constant. Production HTTP is the Linux
//! host soup transport (distro libsoup 3 + glib-networking, not rustls). This
//! module still does not open sockets except through the injected
//! [`GitHubTransport`]. Production tokens go to the Linux host libsecret store;
//! [`MemoryTokenStore`] is for tests. Access and refresh values are redacted
//! in `Debug` / `Display`. Sign in chrome helpers ([`account_chrome`],
//! [`verification_uri_to_open`], [`github_home_copy`],
//! [`github_repo_page_url`], [`github_compare_url`],
//! [`github_new_pull_request_url`], [`github_browser_uri_to_open`],
//! [`parse_user_repos`])
//! do not open a browser. Entering GitHub mode does not use
//! [`GitHubTransport`] ([`github_mode_enter_uses_transport`]).
//! Listing, cloning, creating, listing pull requests and issues, and the
//! signed-in account **About** (`GET` / `PATCH /repos/…` description plus
//! Stars / Watching / Forks) are explicit (T8–T15, about T20–T25). About JSON
//! may be cached under `{workdir}/.git-mgr/github/about.json` (never tokens).
//! The Ctrl+O catalog list may be cached under
//! `{workdir}/.git-mgr/github/repos.json` (never tokens). Catalog About may be
//! cached under `{workdir}/.git-mgr/github/catalog-about.json` (never tokens).
//! Repository list merges `GET /user/repos` (all and
//! private) with installation repositories and GraphQL
//! `viewer.repositories(privacy:PRIVATE)` so GitHub App user tokens still
//! surface private repos; extra list endpoints fail open. Fetch/Push may use
//! the libsecret access token for
//! HTTPS github.com remotes only ([`github_https_git_auth`]; T16–T17).
//! An explicit GitHub action may POST `grant_type=refresh_token` when that
//! access token is expired or rejected, then retry the action once
//! ([`prepare_github_session`]). Open, timers, tab enter, and FileMonitor do not.
//! Clone still does not use the token. Opening Ctrl+O does not use
//! [`GitHubTransport`] ([`github_picker_open_uses_transport`]). First open of
//! the Ctrl+O GitHub catalog may list (`FirstEnter`). Viewing one cloned
//! repository in that catalog may `ls-remote` once (`UserAction` / `FirstEnter`;
//! not the whole list, not picker open); catalog Pull fetches then merges.
//! Refresh and the first catalog open may `GET /repos/{owner}/{name}` for a
//! local github.com remote missing from that list. A 404 is not found.
//! An eligible explicit linked Pull may also make one anonymous,
//! redirect-disabled `GET /repos/{owner}/{name}/git/ref/heads/{branch}` to
//! corroborate its same-fetch advertised OID. Unavailable evidence does not
//! block Pull; plain and ineligible Pull routes do not make this request.
//! Tab enter does not. Picker match
//! helpers ([`github_picker_badge`], [`github_picker_uncloned`]) are local
//! slug compares (T1–T8). Push classify ([`github_publish_plan`]) uses local
//! remotes, login, and HEAD-born only (publish T1–T6). Combined account
//! Pull/Push classify ([`github_sync_plan`]) uses local publish, conflicts,
//! dirty, ahead/behind, and optional catalog need only (github-sync-v1 T1–T8).
//! Device-flow parsers and the memory store are used from tests; the bin
//! target has no extra callers.

use std::fmt;

mod about;
mod cache;
mod chrome;
mod clone;
mod clone_url;
mod issue;
mod license;
mod oauth;
mod panel;
mod pull;
mod repo;
pub(crate) mod repo_path;
mod secret;
mod session;
pub(crate) mod sync_graph;
pub(crate) mod sync_plan;

pub use about::*;
pub use cache::*;
pub use chrome::*;
pub use clone::*;
pub use clone_url::*;
pub use issue::*;
pub use license::*;
pub use oauth::*;
pub use panel::*;
pub use pull::*;
pub use repo::*;
pub use secret::*;
pub use session::*;

pub(crate) use chrome::{
    github_numbered_item_ok, github_path_segment, github_query_page_url, looks_like_oauth_token,
};
pub(crate) use oauth::{
    encode_form_urlencoded, github_user_agent, json_array, json_object, optional_string,
    parse_token_set, require_bool, require_string, require_u64, sanitize_error_text,
};
#[cfg(test)]
pub(crate) use repo::github_viewer_private_repos_body;
pub(crate) use repo::parse_user_repo_value;
pub(crate) use secret::{parse_stored_token_set, token_set_secret_json};

/// Exact `verification_uri` GitHub must return. Any other URI is a protocol error.
pub const ALLOWED_VERIFICATION_URI: &str = "https://github.com/login/device";

/// Device-code request URL (transport POST target).
pub const DEVICE_CODE_URL: &str = "https://github.com/login/device/code";

/// Token poll and refresh URL (transport POST target).
pub const TOKEN_URL: &str = "https://github.com/login/oauth/access_token";

/// Identity verify URL (transport GET target).
pub const USER_URL: &str = "https://api.github.com/user";

/// List repositories for the signed-in user (transport GET target).
/// `visibility=all` is required for GitHub App user tokens to include private
/// repos. Do not send `type=` together with `visibility` (API 422).
pub const USER_REPOS_URL: &str = "https://api.github.com/user/repos?per_page=100&sort=full_name&visibility=all&affiliation=owner,collaborator,organization_member";

/// Same as [`USER_REPOS_URL`] with `visibility=private`. GitHub App user tokens
/// often omit private repos from `visibility=all`; this second list is merged.
pub const USER_REPOS_PRIVATE_URL: &str = "https://api.github.com/user/repos?per_page=100&sort=full_name&visibility=private&affiliation=owner,collaborator,organization_member";

/// Page size for [`USER_REPOS_URL`].
pub const USER_REPOS_PER_PAGE: usize = 100;

/// Stop after this many `GET /user/repos` pages (500 repos).
pub const USER_REPOS_MAX_PAGES: u32 = 5;

/// List GitHub App installations the user access token can see.
pub const USER_INSTALLATIONS_URL: &str = "https://api.github.com/user/installations?per_page=100";

/// GraphQL endpoint. Refresh merges `viewer.repositories(privacy:PRIVATE)`
/// because GitHub App user tokens often omit private rows from REST lists.
pub const GRAPHQL_URL: &str = "https://api.github.com/graphql";

/// Exact GitHub.com page to configure / install this user’s GitHub Apps.
pub const GITHUB_SETTINGS_APPS_URL: &str = "https://github.com/settings/apps";

/// Exact GitHub.com page of apps installed on the signed-in account.
pub const GITHUB_SETTINGS_INSTALLATIONS_URL: &str = "https://github.com/settings/installations";

/// Copy when Sign in succeeded but the App is not installed on the account.
pub const PRIVATE_REPOS_INSTALL_HINT: &str = "Private repositories need the GitHub App installed on this account with All repositories, and Repository Metadata (read). Then Sign out and Sign in.";

/// Copy when the App is installed but the list still has no private rows.
pub const PRIVATE_REPOS_GRANT_HINT: &str = "The GitHub App is installed but no private repositories were listed. Edit the installation, choose All repositories, then Sign out and Sign in.";

/// `viewer.repositories` with owner and collaborator org affiliations.
/// `privacy:PRIVATE` is the missing REST set for GitHub App user tokens.
const VIEWER_PRIVATE_REPOS_QUERY: &str = concat!(
    "query($first:Int!,$after:String){viewer{repositories(first:$first,after:$after,",
    "privacy:PRIVATE,affiliations:[OWNER,COLLABORATOR,ORGANIZATION_MEMBER],",
    "ownerAffiliations:[OWNER,COLLABORATOR,ORGANIZATION_MEMBER]){",
    "pageInfo{hasNextPage endCursor}nodes{name isPrivate owner{login} viewerPermission}}}}}"
);

/// Stop after this many `GET /user/installations` pages.
pub const USER_INSTALLATIONS_MAX_PAGES: u32 = 5;

/// Create a repository for the signed-in user (transport POST JSON target).
pub const USER_REPOS_CREATE_URL: &str = "https://api.github.com/user/repos";

/// Organizations the signed-in user belongs to (transport GET target).
pub const USER_ORGS_URL: &str = "https://api.github.com/user/orgs?per_page=100";

/// Prefix for `POST /orgs/{org}/repos` when the publish owner is an organization.
pub const ORG_REPOS_CREATE_PREFIX: &str = "https://api.github.com/orgs/";

/// Suffix for [`ORG_REPOS_CREATE_PREFIX`].
pub const ORG_REPOS_CREATE_SUFFIX: &str = "/repos";

/// GitHub repository description character limit (`PATCH /repos/…`).
pub const REPO_DESCRIPTION_MAX: usize = 350;

/// Public test client id. Not a secret.
#[cfg(test)]
pub const TEST_CLIENT_ID: &str = "Iv1.test";

/// RFC 8628 device-code grant. Posted as `grant_type` on poll.
pub const DEVICE_CODE_GRANT_TYPE: &str = "urn:ietf:params:oauth:grant-type:device_code";

/// Refresh grant. Posted as `grant_type` on refresh. No `client_secret`.
pub const REFRESH_GRANT_TYPE: &str = "refresh_token";

/// `Accept` on OAuth device-code and token URLs.
pub const ACCEPT_JSON: &str = "application/json";

/// `Accept` on `GET /user`.
pub const ACCEPT_GITHUB_JSON: &str = "application/vnd.github+json";

/// `X-GitHub-Api-Version` on `GET /user` (current documented calendar version).
pub const GITHUB_API_VERSION: &str = "2026-03-10";

/// libsecret schema name (lockstep with [`crate::identity::APP_ID`]).
pub const SECRET_SCHEMA_NAME: &str = "io.github.gitmanager.GitManager";

/// libsecret attribute key for the service name.
pub const SECRET_ATTR_SERVICE: &str = "service";

/// libsecret attribute key for the host.
pub const SECRET_ATTR_HOST: &str = "host";

/// libsecret attribute key for the secret kind.
pub const SECRET_ATTR_KIND: &str = "kind";

/// libsecret `service` attribute for GitHub OAuth.
pub const SECRET_SERVICE_GITHUB: &str = "github";

/// libsecret `host` attribute (github.com only).
pub const SECRET_HOST_GITHUB: &str = "github.com";

/// libsecret `kind` attribute for the OAuth item.
pub const SECRET_KIND_OAUTH: &str = "oauth";

/// libsecret item label. Not a secret.
pub const SECRET_LABEL_GITHUB_OAUTH: &str = "Git Manager GitHub OAuth";

const SLOW_DOWN_DEFAULT_EXTRA_SECONDS: u64 = 5;

/// Why a GitHub protocol call failed. Must not hold token bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitHubError {
    /// `client_id` was empty on a request that needs one.
    EmptyClientId,
    /// Required JSON field missing, empty, or the wrong JSON type.
    MissingField(&'static str),
    /// `verification_uri` was not the allowlisted device page (value is the URI).
    InvalidVerificationUri(String),
    /// Browser URL was not an allowlisted github.com page for this repository.
    InvalidBrowserUri(String),
    /// `GET /user` returned 401.
    SessionInvalid,
    /// HTTP status that is not otherwise classified.
    HttpStatus(u16),
    /// Body was not the expected JSON object.
    Json(String),
    /// `error: bad_refresh_token` on refresh.
    BadRefreshToken,
    /// Other OAuth `error` code from GitHub.
    OAuthError(String),
    /// Transport failed before a body was available.
    Transport(String),
    /// Secret Service / libsecret failed. Must not hold token bytes.
    Store(String),
    /// GitHub API error JSON `message` (not a token).
    ApiMessage(String),
}

impl fmt::Display for GitHubError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyClientId => f.write_str("GitHub client ID is empty"),
            Self::MissingField(name) => write!(f, "GitHub response missing field {name}"),
            Self::InvalidVerificationUri(_) => {
                f.write_str("GitHub verification URI is not the allowlisted device page")
            }
            Self::InvalidBrowserUri(_) => {
                f.write_str("GitHub URL is not an allowlisted page for this repository")
            }
            Self::SessionInvalid => f.write_str("GitHub session is invalid"),
            Self::HttpStatus(status) => write!(f, "GitHub HTTP status {status}"),
            Self::Json(msg) => write!(f, "GitHub JSON: {msg}"),
            Self::BadRefreshToken => f.write_str("GitHub refresh token is invalid"),
            Self::OAuthError(code) => write!(f, "GitHub OAuth error: {code}"),
            Self::Transport(msg) => write!(f, "GitHub transport: {msg}"),
            Self::Store(msg) => write!(f, "GitHub token store: {msg}"),
            Self::ApiMessage(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for GitHubError {}

/// HTTP result as seen by the protocol layer. The transport owns TLS and headers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportResponse {
    pub status: u16,
    pub body: String,
}

/// Injectable HTTP. Tests supply a mock; production is the Linux host soup transport.
pub trait GitHubTransport {
    fn post_form(
        &self,
        url: &str,
        fields: &[(&str, &str)],
    ) -> Result<TransportResponse, GitHubError>;

    fn get_bearer(&self, url: &str, access_token: &str) -> Result<TransportResponse, GitHubError>;

    fn post_json_bearer(
        &self,
        url: &str,
        access_token: &str,
        body: &str,
    ) -> Result<TransportResponse, GitHubError>;

    fn patch_json_bearer(
        &self,
        url: &str,
        access_token: &str,
        body: &str,
    ) -> Result<TransportResponse, GitHubError>;
}

/// Persist a [`TokenSet`]. Production is the Linux host libsecret store.
pub trait TokenStore {
    fn save(&mut self, tokens: &TokenSet) -> Result<(), GitHubError>;
    fn load(&self) -> Result<Option<TokenSet>, GitHubError>;
    fn delete(&mut self) -> Result<(), GitHubError>;
}

/// Device-code payload shown / polled after `POST /login/device/code`.
#[derive(Clone, PartialEq, Eq)]
pub struct DeviceCode {
    /// Shown in the UI (form `WDJB-MJHT`).
    pub user_code: String,
    /// Poll verifier. Not shown in the UI.
    pub device_code: String,
    pub interval: u64,
    pub expires_in: u64,
    pub verification_uri: String,
}

impl fmt::Debug for DeviceCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceCode")
            .field("user_code", &self.user_code)
            .field("device_code", &Redacted)
            .field("interval", &self.interval)
            .field("expires_in", &self.expires_in)
            .field("verification_uri", &self.verification_uri)
            .finish()
    }
}

/// Access (and optional refresh) tokens from poll or refresh.
#[derive(Clone, PartialEq, Eq)]
pub struct TokenSet {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// Lifetime in seconds at the moment GitHub issued the access token.
    /// Not a remaining countdown. The deadline is [`Self::access_expires_at`].
    pub expires_in: Option<u64>,
    pub refresh_token_expires_in: Option<u64>,
    pub token_type: Option<String>,
    /// Unix seconds when the access token expires. Absent on secrets saved
    /// before this field existed.
    pub access_expires_at: Option<i64>,
    /// Unix seconds when the refresh token expires.
    pub refresh_expires_at: Option<i64>,
}

impl fmt::Debug for TokenSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TokenSet")
            .field("access_token", &Redacted)
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| Redacted),
            )
            .field("expires_in", &self.expires_in)
            .field("refresh_token_expires_in", &self.refresh_token_expires_in)
            .field("token_type", &self.token_type)
            .field("access_expires_at", &self.access_expires_at)
            .field("refresh_expires_at", &self.refresh_expires_at)
            .finish()
    }
}

impl fmt::Display for TokenSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TokenSet { access_token: [redacted]")?;
        if self.refresh_token.is_some() {
            f.write_str(", refresh_token: [redacted]")?;
        }
        f.write_str(" }")
    }
}

struct Redacted;

impl fmt::Debug for Redacted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

/// Result of one token-endpoint poll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PollStatus {
    /// `authorization_pending` — caller waits `interval` and continues.
    Pending,
    /// `slow_down` — caller adds `extra_seconds` before the next poll.
    SlowDown { extra_seconds: u64 },
    /// `access_denied` — stop.
    Denied,
    /// `expired_token` / `token_expired` — stop.
    Expired,
    /// `device_flow_disabled` — stop.
    DeviceFlowDisabled,
    /// `incorrect_device_code` / `bad_verification_code` — stop.
    IncorrectDeviceCode,
    /// Issued tokens. Stop polling.
    Success(TokenSet),
}

/// Public GitHub login from `GET /user`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitHubUser {
    pub login: String,
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
